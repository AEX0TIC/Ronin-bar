//! Downloads all 100 wallpapers (preview and full picture) in the background, so every one is
//! ready to use without asking, and draws the built-in Ronin wallpapers.
use crate::store::{write_atomic, Store};
use ronin_core::{art, wallhaven::{self, Wallpaper, MAX_BYTES}};
use std::sync::{Arc, Mutex};
use std::time::Duration;

#[derive(Clone, Debug, Default)]
pub struct Progress {
    pub running: bool,
    pub done: usize,
    pub total: usize,
    pub error: Option<String>,
}

pub fn agent() -> ureq::Agent {
    base().timeout_global(Some(Duration::from_secs(60))).build().into()
}

/// For the update download: quick to notice a dead connection, but never cuts off a slow one
/// that is still bringing data.
pub fn update_agent() -> ureq::Agent {
    base()
        .timeout_connect(Some(Duration::from_secs(15)))
        .timeout_recv_response(Some(Duration::from_secs(30)))
        .timeout_recv_body(Some(Duration::from_secs(15 * 60)))
        .build()
        .into()
}

fn base() -> ureq::config::ConfigBuilder<ureq::typestate::AgentScope> {
    // Windows' own certificate store (the default, a bundled list, does not work with native-tls on Windows).
    let tls = ureq::tls::TlsConfig::builder().provider(ureq::tls::TlsProvider::NativeTls)
        .root_certs(ureq::tls::RootCerts::PlatformVerifier).build();
    ureq::Agent::config_builder()
        .tls_config(tls)
        .https_only(true)
        .user_agent(concat!("RoninBar/", env!("CARGO_PKG_VERSION"), " (+https://github.com/AEX0TIC/Ronin-bar)"))
}

/// Downloads `url` after waiting `pause` (zero for downloads you asked for), and waits it out
/// (up to 3 times) when the site says "too many requests" or is briefly unavailable.
fn get(agent: &ureq::Agent, url: &str, limit: u64, pause: Duration) -> Result<Vec<u8>, String> {
    let mut wait = Duration::from_secs(5);
    for attempt in 0.. {
        if !pause.is_zero() { std::thread::sleep(pause); }
        match agent.get(url).call() {
            Ok(mut r) => return r.body_mut().with_config().limit(limit).read_to_vec().map_err(|e| format!("{url}: {e}")),
            Err(ureq::Error::StatusCode(code)) if (code == 429 || code >= 500) && attempt < 3 => {
                std::thread::sleep(wait);
                wait *= 2;
            }
            Err(e) => return Err(format!("{url}: {e}")),
        }
    }
    unreachable!()
}

/// Full-picture downloads that ended: the wallpaper id, and an error if it failed.
pub type Fetched = Arc<Mutex<Vec<(String, Result<(), String>)>>>;
/// Ids whose full picture is downloading now.
pub type InFlight = Arc<Mutex<std::collections::HashSet<String>>>;

/// Downloads one wallpaper's full picture in the background, straight away, and wakes the bar
/// the moment it is in. Does nothing if that picture is already on its way.
pub fn full(store: Arc<Store>, w: Wallpaper, done: Fetched, inflight: InFlight, wake: eframe::egui::Context) {
    if !inflight.lock().map(|mut f| f.insert(w.id.clone())).unwrap_or(false) { return }
    std::thread::spawn(move || {
        let r = fetch_full(&agent(), &store, &w);
        finish(&w, r, &done, &inflight, &wake);
    });
}

fn fetch_full(agent: &ureq::Agent, store: &Store, w: &Wallpaper) -> Result<(), String> {
    let bytes = get(agent, &w.url, MAX_BYTES as u64 + 1, Duration::ZERO)?;
    if !wallhaven::is_image(&bytes) { return Err(format!("{}: not a JPEG/PNG image", w.id)) }
    write_atomic(&store.wallpaper_file(w), &bytes).map_err(|e| e.to_string())
}

fn fetch_preview(agent: &ureq::Agent, store: &Store, w: &Wallpaper) -> Result<(), String> {
    let thumb = get(agent, &w.thumb, 2 * 1024 * 1024, Duration::ZERO)?;
    if !wallhaven::is_image(&thumb) { return Err(format!("{}: preview is not an image", w.id)) }
    write_atomic(&store.thumb_file(w), &thumb).map_err(|e| e.to_string())
}

fn finish(w: &Wallpaper, r: Result<(), String>, done: &Fetched, inflight: &InFlight, wake: &eframe::egui::Context) {
    if let Ok(mut f) = inflight.lock() { f.remove(&w.id); }
    if let Ok(mut d) = done.lock() { d.push((w.id.clone(), r)); }
    wake.request_repaint();
}

/// Pictures downloaded at the same time.
const WORKERS: usize = 4;

/// Makes sure all 100 wallpapers are on this PC: the preview of each (it joins `catalog` and shows
/// in the grid the moment it is in), then its full picture, 4 at a time. Pictures an older version
/// downloaded that are no longer in the list are deleted (except `keep`, the wallpaper in use).
pub fn run(store: Arc<Store>, catalog: Arc<Mutex<Vec<Wallpaper>>>, progress: Arc<Mutex<Progress>>, keep: String,
           done: Fetched, inflight: InFlight, wake: eframe::egui::Context) {
    if progress.lock().map(|p| p.running).unwrap_or(true) { return }
    std::thread::spawn(move || {
        let set = |f: &dyn Fn(&mut Progress)| { if let Ok(mut p) = progress.lock() { f(&mut p); } wake.request_repaint(); };
        clean_up(&store, &keep);
        let todo: Vec<Wallpaper> = wallhaven::all().iter()
            .filter(|w| !store.thumb_file(w).is_file() || !store.wallpaper_file(w).is_file()).cloned().collect();
        let total = wallhaven::COUNT;
        set(&|p| { p.running = true; p.error = None; p.total = total; p.done = total - todo.len(); });
        let queue = Arc::new(Mutex::new(todo.into_iter().rev().collect::<Vec<_>>()));
        let errors = Arc::new(Mutex::new(Vec::<String>::new()));
        std::thread::scope(|sc| {
            for _ in 0..WORKERS {
                let (queue, errors, store, catalog, set, done, inflight, wake) = (queue.clone(), errors.clone(), &store, &catalog, &set, &done, &inflight, &wake);
                sc.spawn(move || {
                    let agent = agent();
                    // The lock is let go inside `and_then`, so the four downloads really run side by side.
                    while let Some(w) = queue.lock().ok().and_then(|mut q| q.pop()) {
                        let mut r = if store.thumb_file(&w).is_file() { Ok(()) } else { fetch_preview(&agent, store, &w) };
                        if r.is_ok() {
                            if let Ok(mut l) = catalog.lock() { if !l.iter().any(|x| x.id == w.id) { l.push(w.clone()); sort(&mut l); } }
                            wake.request_repaint();
                            // A picture already on its way (clicked a moment ago) is left to that download.
                            if !store.wallpaper_file(&w).is_file() && inflight.lock().map(|mut f| f.insert(w.id.clone())).unwrap_or(false) {
                                r = fetch_full(&agent, store, &w);
                                finish(&w, r.clone(), done, inflight, wake);
                            }
                        }
                        if let Err(e) = r { if let Ok(mut l) = errors.lock() { l.push(e); } }
                        set(&|p| p.done += 1);
                    }
                });
            }
        });
        let errors = errors.lock().map(|e| e.clone()).unwrap_or_default();
        let err = (!errors.is_empty()).then(|| format!("{} could not be downloaded (first: {})", errors.len(), errors[0]));
        set(&|p| { p.running = false; p.error = err.clone(); });
    });
}

/// The catalogue in the order the wallpapers are listed.
fn sort(l: &mut [Wallpaper]) {
    let all = wallhaven::all();
    l.sort_by_key(|w| all.iter().position(|x| x.id == w.id).unwrap_or(usize::MAX));
}

/// Deletes pictures and previews an older version downloaded (its 1,500+ wallpapers) that are not
/// among the 100 now, keeping the Ronin originals and the wallpaper in use, and the old catalogue file.
fn clean_up(store: &Store, keep: &str) {
    let _ = std::fs::remove_file(store.data.join("catalog.json"));
    for dir in ["wallpapers", "thumbs"] {
        let Ok(entries) = std::fs::read_dir(store.data.join(dir)) else { continue };
        for e in entries.flatten() {
            let path = e.path();
            let (Some(stem), Some(ext)) = (path.file_stem().and_then(|s| s.to_str()), path.extension().and_then(|s| s.to_str())) else { continue };
            if !["jpg", "png", "tmp"].contains(&ext) || !wallhaven::is_id(stem) { continue }
            if stem == keep || wallhaven::is_listed(stem) || art::original_theme(stem).is_some() { continue }
            let _ = std::fs::remove_file(&path);
        }
    }
}

/// The built-in Ronin wallpapers (one per theme), ready in `ready` as they are drawn (the current theme's first).
/// They are drawn at the screen's resolution once, then reused.
pub fn originals(store: Arc<Store>, screen: (u32, u32), first_theme: String, ready: Arc<Mutex<Vec<Wallpaper>>>, wake: eframe::egui::Context) {
    use ronin_core::theme::THEMES;
    std::thread::spawn(move || {
        // Wallpapers drawn by an older version of the drawing code are drawn again.
        let marker = store.data.join("wallpapers").join("ronin-art.txt");
        let fresh = std::fs::read_to_string(&marker).ok().map(|v| v.trim() == art::ART_VERSION.to_string()).unwrap_or(false);
        let mut order: Vec<usize> = (0..THEMES.len()).collect();
        order.sort_by_key(|&i| THEMES[i].id != first_theme);
        for i in order {
            let t = &THEMES[i];
            let id = art::ORIGINAL_IDS[i];
            let w = Wallpaper {
                id: id.to_string(), collection: art::ORIGINALS_NAME.to_string(), url: format!("{id}.png"), thumb: String::new(),
                page: String::new(), resolution: format!("{}x{}", screen.0, screen.1),
            };
            let have = fresh && store.wallpaper_file(&w).is_file() && store.thumb_file(&w).is_file();
            if !have {
                let save = |path: std::path::PathBuf, wd: u32, ht: u32, fmt: image::ImageFormat| -> Option<()> {
                    let img = image::RgbImage::from_raw(wd, ht, art::wallpaper(t, wd, ht))?;
                    let tmp = path.with_extension("tmp");
                    std::fs::create_dir_all(path.parent()?).ok()?;
                    img.save_with_format(&tmp, fmt).ok()?;
                    std::fs::rename(&tmp, &path).ok()
                };
                if save(store.thumb_file(&w), 244, 138, image::ImageFormat::Jpeg).is_none()
                    || save(store.wallpaper_file(&w), screen.0, screen.1, image::ImageFormat::Png).is_none() { continue }
            }
            if let Ok(mut l) = ready.lock() { if !l.iter().any(|x| x.id == w.id) { l.push(w); l.sort_by(|a, b| a.id.cmp(&b.id)); } }
            wake.request_repaint();
        }
        if !fresh { let _ = write_atomic(&marker, art::ART_VERSION.to_string().as_bytes()); }
    });
}
