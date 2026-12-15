//! The dock across the top of the screen and its control panel.
use crate::glyph::{self, Glyph};
use crate::{bt, dock, download, install, media, net, notify, store::Store, sys, update, worker};
use eframe::egui::{self, pos2, vec2, Color32, FontId, Rect, RichText, Sense, Stroke, Vec2};
use ronin_core::settings::{Settings, AUTO_CHANGE_CHOICES};
use ronin_core::theme::{self, tokens as tk, Theme, THEMES};
use ronin_core::wallhaven::{self, Wallpaper};
use ronin_core::{art, dock as pins};
use ronin_core::pomodoro::{Mode, Phase, Pomodoro, PRESETS};
use ronin_core::edge::{Edge, EDGES};
use std::collections::{HashMap, HashSet};
use std::sync::{mpsc::Sender, Arc, Mutex};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::HWND;

pub const TITLE: &str = "Ronin Bar";
/// Set once the bar has drawn its first frame (so a later failure is not taken for a PC without DirectX 12).
pub static FIRST_FRAME: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
const PANEL_TITLE: &str = "Ronin Bar · control";
const POPUP_TITLE: &str = "Ronin Bar · popup";
/// Bar height in logical pixels.
pub const BAR_HEIGHT: f32 = 36.0;
/// Width of the bar when it stands on the left or right of the screen.
pub const BAR_W: f32 = 52.0;
/// Dock icon size and slot width in logical pixels.
const ICON: f32 = 20.0;
const SLOT: f32 = 34.0;
/// How long the way must stay clear before the bar comes back after stepping aside.
const REVEAL_AFTER: Duration = Duration::from_millis(250);

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tab { Wallpapers, Themes, Settings }

/// Ronin's own popups, opened from the bar in place of Windows' flyouts.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Popup { Launcher, Calendar, Sound, Power, Battery, Network, Bluetooth, Quick, Update, Focus, Media, Notes }

/// The pages of the quick settings popup.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum QuickView { Main, Night, Access, Project }

/// What a quick settings tile does when clicked.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum QAct { Airplane, Night, NightPage, Hotspot, HotspotSettings, Access, Project, Cast, Captions, Nearby, Battery, Snip }

/// How often to look for a new version (the first look is 20 s after start).
const UPDATE_EVERY: Duration = Duration::from_secs(6 * 3600);

/// Width of a quick settings tile, and the gap between tiles.
const TILE_W: f32 = 108.0;
const TILE_GAP: f32 = 14.0;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Confirm { Sleep, SignOut, Restart, ShutDown, Uninstall }

/// Installed apps (name, launch id), once read.
type AppList = Arc<Mutex<Option<Vec<(String, String)>>>>;

pub struct Bar {
    store: Arc<Store>,
    settings: Settings,
    catalog: Arc<Mutex<Vec<Wallpaper>>>,
    originals: Arc<Mutex<Vec<Wallpaper>>>,
    /// Downloaded pictures from GitHub, and how the "more wallpapers" download is going.
    progress: Arc<Mutex<download::Progress>>,
    /// The wallpaper whose full picture is downloading to be set, where downloads report back,
    /// and which pictures are on their way (chosen, or fetched early while the pointer rests on them).
    fetching: Option<String>,
    fetched: download::Fetched,
    inflight: download::InFlight,
    /// The wallpaper tile under the pointer, and since when.
    hover_wall: Option<(String, Instant)>,
    /// Where the controls at the end of the bar began last frame, so the notch never runs into them.
    ctrl_left: f32,
    /// Sets the desktop wallpaper on a thread of its own.
    wall_tx: Sender<std::path::PathBuf>,
    fetch_error: Option<String>,
    stats: Arc<Mutex<worker::Stats>>,
    tx: Sender<worker::Cmd>,
    hwnd: Option<HWND>,
    bar_px: i32,
    /// How far the bar is slid off the screen (0 = shown), and when the mouse was last on it (or
    /// a popup was open).
    bar_hide: i32,
    inside_at: Instant,
    /// When and where the mouse started resting at the edge (over a maximised window).
    edge_since: Option<(Instant, (i32, i32))>,
    topmost: bool,
    panel: bool,
    /// The open popup, the bar position it hangs from, when it opened, and the last one closed.
    popup: Option<Popup>,
    popup_x: f32,
    popup_at: Instant,
    popup_closed: Option<(Popup, Instant)>,
    /// The month shown in the calendar.
    cal: (i32, u32),
    /// Wi-Fi and Bluetooth (their own thread), the network whose password is being typed, and the
    /// last scan asked for.
    net: Arc<Mutex<net::NetState>>,
    net_tx: Sender<net::NetCmd>,
    joining: Option<(String, String)>,
    /// Bluetooth devices (their own thread).
    bt: Arc<Mutex<bt::BtState>>,
    bt_tx: Sender<bt::BtCmd>,
    net_scan_at: Instant,
    /// Every installed app (name, launch id), read in the background; when it was read; the
    /// launcher's search text.
    all_apps: AppList,
    all_apps_at: Instant,
    /// App ids of open windows the list was already read again for (once each).
    apps_asked: std::collections::HashSet<String>,
    search: String,
    /// The launcher's chosen row (↑ ↓) and whether hidden apps are shown.
    launcher_sel: usize,
    show_hidden: bool,
    /// The brightness and volume being dragged, until the slider is let go, and when brightness
    /// was last sent (the screen is asked at most a few times a second).
    bright_drag: Option<f32>,
    bright_sent: Instant,
    vol_drag: Option<f32>,
    /// The theme the colours were last set for.
    styled: &'static str,
    /// The popup window is made once and then only shown and hidden, so popups open instantly.
    popup_live: bool,
    popup_size: (f32, f32),
    /// Quick settings: the page shown, whether the open popup was reached from it (it then has a
    /// back button), a short message from the last action, and sticky keys as last read.
    quick_view: QuickView,
    from_quick: bool,
    quick_note: Option<String>,
    sticky: bool,
    /// Updates: what the update thread found, when it last looked, the version whose popup was
    /// already shown, and whether "install now" was asked for.
    upd: update::Shared,
    upd_at: Instant,
    upd_seen: Option<ronin_core::update::Version>,
    upd_install: bool,
    /// For background work that has to wake the bar.
    ctx: egui::Context,
    /// The Pomodoro focus timer (its logic is in ronin_core::pomodoro), and the task being typed
    /// into its popup before Start.
    pomodoro: Pomodoro,
    /// What is playing (its own thread), its picture on the GPU, a drag on the progress bar, and
    /// the last thing played (shown while the notch shrinks away).
    media: media::Shared,
    media_tx: Sender<media::MediaCmd>,
    media_tex: Option<(u64, egui::TextureHandle)>,
    media_seek: Option<f32>,
    media_last: Option<media::Media>,
    /// Windows' notifications (their own thread), the ones already seen in the centre (the bell
    /// counts the rest), and each app's icon on the GPU.
    notes: notify::Shared,
    notes_tx: Sender<notify::NoteCmd>,
    notes_seen: HashSet<u32>,
    note_tex: HashMap<String, (usize, egui::TextureHandle)>,
    /// The popup and panel windows styled for Windows 11 (by title), and whether Windows draws
    /// frosted glass behind each; when the panel last opened (for its entrance).
    win_styled: HashMap<&'static str, bool>,
    panel_at: Option<Instant>,
    focus_draft: String,
    tab: Tab,
    confirm: Option<Confirm>,
    /// When the bar last had to get out of the way (fullscreen, or a window under it).
    away_at: Instant,
    /// Whether a window was under the bar at the last look.
    covering: bool,
    /// The question last brought into view, so it is scrolled to only once.
    confirm_shown: Option<Confirm>,
    last_change: Instant,
    screen_w: f32,
    screen_h: f32,
    /// Open app windows, refreshed a few times a second.
    wins: Vec<dock::Win>,
    wins_at: Instant,
    /// Taskbar and work-area check, about once a second.
    guard_at: Instant,
    /// The app window that was in front before the bar was clicked.
    active: isize,
    /// Maximised windows re-fitted below the bar, and when.
    refitted: HashMap<isize, Instant>,
    /// Icons by file path (`None` = Windows had none).
    icons: HashMap<String, Option<egui::TextureHandle>>,
    /// Wallpaper previews by wallpaper id (`None` = the file could not be read).
    thumbs: HashMap<String, Option<egui::TextureHandle>>,
}

fn popup_size(p: Popup) -> (f32, f32) {
    match p { Popup::Launcher => (440.0, 600.0), Popup::Calendar => (330.0, 392.0), Popup::Sound => (330.0, 178.0), Popup::Power => (300.0, 330.0), Popup::Battery => (330.0, 280.0), Popup::Network => (360.0, 470.0), Popup::Bluetooth => (360.0, 470.0), Popup::Quick => (3.0 * TILE_W + 2.0 * TILE_GAP + 32.0, 520.0), Popup::Update => (400.0, 430.0), Popup::Focus => (340.0, 400.0), Popup::Media => (380.0, 214.0), Popup::Notes => (380.0, 540.0) }
}

/// The focus timer as the settings describe it: a Pomodoro round, or a timer of the saved length.
fn focus_timer(s: &Settings) -> Pomodoro {
    let mut p = Pomodoro::new(25, 5);
    if s.focus_mode == "timer" {
        p.set_timer(Duration::from_secs(u64::from(s.timer_minutes) * 60));
    } else {
        let (f, b) = PRESETS[s.focus_preset.min(PRESETS.len() - 1)];
        p.set_pomodoro(f, b);
    }
    p
}

/// Texture coordinates that cut a square from the middle of a picture (so wide video stills and
/// square album covers both fill a square neatly).
fn cover_uv(size: [usize; 2]) -> Rect {
    let (w, h) = (size[0].max(1) as f32, size[1].max(1) as f32);
    if w > h { let f = h / w; Rect::from_min_max(pos2((1.0 - f) / 2.0, 0.0), pos2((1.0 + f) / 2.0, 1.0)) }
    else { let f = w / h; Rect::from_min_max(pos2(0.0, (1.0 - f) / 2.0), pos2(1.0, (1.0 + f) / 2.0)) }
}

fn c(rgb: [u8; 3]) -> Color32 { Color32::from_rgb(rgb[0], rgb[1], rgb[2]) }

fn visuals(t: &Theme) -> egui::Visuals {
    let mut v = if t.dark { egui::Visuals::dark() } else { egui::Visuals::light() };
    v.panel_fill = c(t.bg);
    v.window_fill = c(t.bg);
    v.extreme_bg_color = c(t.surface);
    v.faint_bg_color = c(t.surface);
    v.override_text_color = Some(c(t.fg));
    v.selection.bg_fill = c(t.accent).gamma_multiply(0.8);
    v.selection.stroke = Stroke::new(1.0, c(t.fg));
    v.hyperlink_color = c(t.accent);
    v.window_stroke = hairline(t);
    for w in [&mut v.widgets.inactive, &mut v.widgets.noninteractive, &mut v.widgets.hovered, &mut v.widgets.active, &mut v.widgets.open] {
        w.corner_radius = (tk::RADIUS_CONTROL as u8).into();
        w.bg_stroke = Stroke::NONE;
        w.expansion = 0.0;
    }
    v.widgets.noninteractive.bg_stroke = hairline(t);
    for w in [&mut v.widgets.inactive, &mut v.widgets.noninteractive] { w.bg_fill = c(t.surface); w.weak_bg_fill = c(t.surface); }
    // Hover and press are quiet steps of the surface; the accent is kept for what is selected or on.
    for w in [&mut v.widgets.hovered, &mut v.widgets.open] { w.bg_fill = c(t.raised()); w.weak_bg_fill = c(t.raised()); w.bg_stroke = hairline(t); }
    v.widgets.active.bg_fill = c(t.sunken());
    v.widgets.active.weak_bg_fill = c(t.sunken());
    v.widgets.active.bg_stroke = hairline(t);
    v.selection.stroke = Stroke::new(1.0, c(t.accent));
    v
}

/// A section label inside a popup: quiet, sentence case, sitting close to what it names.
fn section(ui: &mut egui::Ui, t: &Theme, text: &str) {
    ui.add_space(4.0);
    ui.label(RichText::new(text).color(c(t.muted)).font(crate::fonts::semibold(12.0)));
}

/// A group of settings on one card: the surface, a hairline edge and generous corners, with rows
/// inside separated by hairlines (see [`group_rule`]).
fn group<R>(ui: &mut egui::Ui, t: &Theme, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    egui::Frame::new().fill(c(t.surface)).stroke(hairline(t)).corner_radius(tk::RADIUS_CARD).inner_margin(egui::Margin::symmetric(14, 4))
        .show(ui, |ui| { ui.set_width(ui.available_width()); ui.spacing_mut().item_spacing.y = 0.0; add(ui) }).inner
}

/// The hairline between two rows of a [`group`].
fn group_rule(ui: &mut egui::Ui, t: &Theme) {
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), Sense::hover());
    ui.painter().line_segment([r.left_center(), r.right_center()], hairline(t));
}

/// A quiet 1 px line in the theme's text colour, for borders and separators.
/// Draws `text` on a dark LED board in `rect`: lit in `led`, crossed by a fine dot grid, fading
/// out at both ends, and running from right to left when it is longer than the board (like the
/// sign on a bus). Returns whether it is running, so the caller keeps frames coming.
fn led_board(p: &egui::Painter, rect: Rect, text: &str, time: f32, board: Color32, led: Color32, alpha: f32) -> bool {
    if rect.width() < 24.0 { return false }
    let fade = |col: Color32| col.gamma_multiply(alpha);
    p.rect_filled(rect, 5.0, fade(board));
    let inner = rect.shrink2(vec2(6.0, 0.0));
    let tp = p.with_clip_rect(inner.intersect(p.clip_rect()));
    let gal = tp.layout_no_wrap(text.to_string(), FontId::monospace(12.0), fade(led));
    let y = rect.center().y - gal.size().y / 2.0;
    let runs = gal.size().x > inner.width();
    if runs {
        // 34 px a second, with a gap of a few characters before the text comes round again.
        let lap = gal.size().x + 56.0;
        let off = (time * 34.0) % lap;
        tp.galley(pos2(inner.left() - off, y), gal.clone(), fade(led));
        tp.galley(pos2(inner.left() - off + lap, y), gal, fade(led));
    } else {
        tp.galley(pos2(inner.center().x - gal.size().x / 2.0, y), gal, fade(led));
    }
    // The dot grid: thin dark lines every 3 px each way turn the letters into lamps.
    let grid = fade(board.gamma_multiply(0.55));
    let mut x = inner.left() + 1.5;
    while x < inner.right() { tp.line_segment([pos2(x, rect.top()), pos2(x, rect.bottom())], Stroke::new(1.0, grid)); x += 3.0; }
    let mut yy = rect.top() + 1.5;
    while yy < rect.bottom() { tp.line_segment([pos2(inner.left(), yy), pos2(inner.right(), yy)], Stroke::new(1.0, grid)); yy += 3.0; }
    // Letters slide in and out of darkness at the two ends.
    if runs {
        let w = 14.0_f32.min(inner.width() / 4.0);
        for (edge, dir) in [(inner.left(), 1.0_f32), (inner.right(), -1.0)] {
            let mut mesh = egui::Mesh::default();
            let (x0, x1) = (edge, edge + dir * w);
            let solid = fade(board);
            let clear = Color32::TRANSPARENT;
            let i = mesh.vertices.len() as u32;
            mesh.colored_vertex(pos2(x0, rect.top()), solid);
            mesh.colored_vertex(pos2(x1, rect.top()), clear);
            mesh.colored_vertex(pos2(x1, rect.bottom()), clear);
            mesh.colored_vertex(pos2(x0, rect.bottom()), solid);
            mesh.add_triangle(i, i + 1, i + 2);
            mesh.add_triangle(i, i + 2, i + 3);
            p.add(mesh);
        }
    }
    runs
}

/// What is playing as plain text in `rect`: the title, then the artist in the quieter colour,
/// fading out at the right end when they do not fit.
#[allow(clippy::too_many_arguments)]
fn plain_title(p: &egui::Painter, rect: Rect, title: &str, artist: &str, fg: Color32, muted: Color32, under: Color32, alpha: f32) {
    if rect.width() < 24.0 { return }
    let mut job = egui::text::LayoutJob::default();
    job.append(title, 0.0, egui::TextFormat { font_id: FontId::proportional(12.5), color: fg.gamma_multiply(alpha), ..Default::default() });
    if !artist.is_empty() {
        job.append(artist, 8.0, egui::TextFormat { font_id: FontId::proportional(12.5), color: muted.gamma_multiply(alpha), ..Default::default() });
    }
    let gal = p.layout_job(job);
    let tp = p.with_clip_rect(rect.intersect(p.clip_rect()));
    let fits = gal.size().x <= rect.width();
    tp.galley(pos2(rect.left(), rect.center().y - gal.size().y / 2.0), gal, fg);
    if !fits {
        // Fade the cut end into the pill behind it.
        let w = 22.0_f32.min(rect.width() / 3.0);
        let (x0, x1) = (rect.right() - w, rect.right());
        let mut mesh = egui::Mesh::default();
        let (clear, solid) = (Color32::TRANSPARENT, under.gamma_multiply(0.95 * alpha));
        mesh.colored_vertex(pos2(x0, rect.top()), clear);
        mesh.colored_vertex(pos2(x1, rect.top()), solid);
        mesh.colored_vertex(pos2(x1, rect.bottom()), solid);
        mesh.colored_vertex(pos2(x0, rect.bottom()), clear);
        mesh.add_triangle(0, 1, 2);
        mesh.add_triangle(0, 2, 3);
        p.add(mesh);
    }
}

fn hairline(t: &Theme) -> Stroke { Stroke::new(1.0, c(t.fg).gamma_multiply(tk::HAIRLINE)) }

/// How far a popup that opened `since` ago has appeared (0 → 1), eased.
fn appear(since: Instant, secs: f32) -> f32 { theme::ease_out(since.elapsed().as_secs_f32() / secs) }

impl Bar {
    pub fn new(cc: &eframe::CreationContext<'_>, store: Arc<Store>, settings: Settings) -> Bar {
        egui_extras::install_image_loaders(&cc.egui_ctx);
        crate::fonts::install(&cc.egui_ctx);
        cc.egui_ctx.all_styles_mut(|s| { s.spacing.button_padding = vec2(10.0, 5.0); s.spacing.item_spacing = vec2(8.0, 6.0); });
        let (stats, tx) = worker::start(cc.egui_ctx.clone());
        crate::winwatch::start(stats.clone(), cc.egui_ctx.clone());
        let (net, net_tx) = net::start(cc.egui_ctx.clone());
        let (media, media_tx) = media::start(cc.egui_ctx.clone());
        let (bt, bt_tx) = bt::start(cc.egui_ctx.clone());
        let (notes, notes_tx) = notify::start(cc.egui_ctx.clone());
        let catalog = Arc::new(Mutex::new(store.load_catalog()));
        let originals = Arc::new(Mutex::new(Vec::new()));
        let progress = Arc::new(Mutex::new(download::Progress::default()));
        let (w, h, scale) = sys::primary_screen();
        download::originals(store.clone(), (w.max(16) as u32, h.max(16) as u32), settings.theme.clone(), originals.clone(), cc.egui_ctx.clone());
        if settings.night_light { let _ = tx.send(worker::Cmd::Night(settings.night_strength)); }
        // All 100 wallpapers download by themselves; once they are in, this only tidies up.
        let (fetched, inflight): (download::Fetched, download::InFlight) = Default::default();
        download::run(store.clone(), catalog.clone(), progress.clone(), settings.wallpaper.clone(), fetched.clone(), inflight.clone(), cc.egui_ctx.clone());
        let long_ago = sys::ago(Duration::from_secs(5));
        let pomodoro_init = focus_timer(&settings);
        Bar { store, settings, catalog, originals, progress, fetching: None, fetched, inflight, hover_wall: None, ctrl_left: f32::INFINITY, wall_tx: sys::wallpaper_setter(), fetch_error: None, stats, tx, hwnd: None, bar_px: 0, bar_hide: 0, inside_at: Instant::now(), edge_since: None, topmost: true, panel: false, popup: None, popup_x: 0.0, popup_at: Instant::now(),
              popup_closed: None, cal: { let (y, m, _) = sys::today(); (y, m) }, bright_drag: None, bright_sent: Instant::now(), vol_drag: None, styled: "", popup_live: false, popup_size: (330.0, 392.0), quick_view: QuickView::Main, from_quick: false, quick_note: None, sticky: false, upd: Default::default(), upd_at: sys::ago(UPDATE_EVERY - Duration::from_secs(20)), upd_seen: None, upd_install: false, ctx: cc.egui_ctx.clone(), pomodoro: pomodoro_init, media, media_tx, media_tex: None, media_seek: None, media_last: None, notes, notes_tx, notes_seen: HashSet::new(), note_tex: HashMap::new(), win_styled: HashMap::new(), panel_at: None, focus_draft: String::new(), all_apps: Arc::new(Mutex::new(None)), all_apps_at: sys::ago(Duration::from_secs(3600)), apps_asked: Default::default(), search: String::new(), launcher_sel: 0, show_hidden: false, net, net_tx, bt, bt_tx, joining: None, net_scan_at: sys::ago(Duration::from_secs(60)), tab: Tab::Wallpapers,
              confirm: None, confirm_shown: None, away_at: long_ago, covering: false, last_change: Instant::now(), screen_w: w as f32 / scale, screen_h: h as f32 / scale, wins: Vec::new(), wins_at: long_ago, guard_at: long_ago,
              active: 0, refitted: HashMap::new(), icons: HashMap::new(), thumbs: HashMap::new() }
    }

    fn theme(&self) -> &'static Theme { theme::by_id(&self.settings.theme) }
    fn save(&self) { self.store.save_settings(&self.settings); }
    fn open(&mut self, tab: Tab) {
        self.popup = None;
        if self.panel && self.tab == tab { self.panel = false } else { self.panel = true; self.tab = tab; self.confirm = None; }
    }

    /// Opens a popup under the bar item at `x`, or closes it if it is open. (A click on the bar
    /// first takes focus from an open popup, which closes it; that click must not reopen it.)
    fn toggle_popup(&mut self, p: Popup, x: f32) {
        let just_closed = matches!(self.popup_closed, Some((q, at)) if q == p && at.elapsed() < Duration::from_millis(400));
        if self.popup == Some(p) || just_closed { self.close_popup(); self.popup_closed = None; return }
        self.panel = false;
        self.popup = Some(p);
        self.popup_x = x;
        self.popup_at = Instant::now();
        if p == Popup::Calendar { let (y, m, _) = sys::today(); self.cal = (y, m); }
        self.from_quick = false;
        self.opened(p);
    }

    /// Shows another popup in the same window (from a quick settings tile); it gets a back button.
    fn go(&mut self, p: Popup) {
        self.popup = Some(p);
        self.from_quick = true;
        self.opened(p);
    }

    /// Fresh data for a popup that has just appeared.
    fn opened(&mut self, p: Popup) {
        if matches!(p, Popup::Network | Popup::Quick) { let _ = self.net_tx.send(net::NetCmd::Refresh); }
        if p == Popup::Bluetooth { let _ = self.bt_tx.send(bt::BtCmd::CheckAudio); }
        if p == Popup::Network { self.net_scan_at = sys::ago(Duration::from_secs(60)); }
        if p == Popup::Quick { self.quick_view = QuickView::Main; self.quick_note = None; self.sticky = sys::sticky_keys(); }
        if p == Popup::Launcher { self.search.clear(); self.launcher_sel = 0; self.show_hidden = false; self.load_apps(); }
        if p == Popup::Notes { let _ = self.notes_tx.send(notify::NoteCmd::AskAccess); let _ = self.notes_tx.send(notify::NoteCmd::Refresh); }
    }

    fn close_popup(&mut self) {
        if let Some(p) = self.popup.take() { self.popup_closed = Some((p, Instant::now())); }
        let _ = self.bt_tx.send(bt::BtCmd::StopScan);
    }

    /// Built-in wallpapers first, then the 100 downloaded ones with every theme mixed.
    fn walls(&self) -> Vec<Wallpaper> {
        let mut l = self.originals.lock().map(|l| l.clone()).unwrap_or_default();
        l.extend(wallhaven::interleave(self.catalog.lock().map(|l| l.clone()).unwrap_or_default()));
        l
    }

    /// Sets a wallpaper; one whose full picture is not here yet is downloaded first, then set.
    fn set_wallpaper(&mut self, id: &str) {
        let Some(w) = self.walls().into_iter().find(|w| w.id == id) else { return };
        let file = self.store.wallpaper_file(&w);
        if file.is_file() {
            // Shown as chosen at once; Windows applies it a moment later on its own thread.
            let _ = self.wall_tx.send(file);
            self.settings.wallpaper = w.id;
            self.fetching = None;
            self.last_change = Instant::now();
            self.save();
            // The next one is fetched now, so "next" and the timed change are instant too.
            let list = self.walls();
            if let Some(n) = wallhaven::next_id(&list, &self.settings.wallpaper, 1).and_then(|id| list.iter().find(|w| w.id == id)).cloned() { self.prefetch(n); }
        } else if !w.url.is_empty() && art::original_theme(&w.id).is_none() {
            self.last_change = Instant::now();
            self.fetch_error = None;
            self.fetching = Some(w.id.clone());
            self.prefetch(w);
        }
    }

    /// Starts downloading a wallpaper's full picture if it is not here or on its way already.
    fn prefetch(&self, w: Wallpaper) {
        if w.url.is_empty() || art::original_theme(&w.id).is_some() || self.store.wallpaper_file(&w).is_file() { return }
        download::full(self.store.clone(), w, self.fetched.clone(), self.inflight.clone(), self.ctx.clone());
    }

    fn step_wallpaper(&mut self, step: isize) {
        let list = self.walls();
        if let Some(id) = wallhaven::next_id(&list, &self.settings.wallpaper, step).map(str::to_string) { self.set_wallpaper(&id); }
    }

    fn random_wallpaper(&mut self) {
        let n = self.walls().len();
        if n > 1 {
            let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.subsec_nanos()).unwrap_or(1);
            self.step_wallpaper(1 + (nanos as usize % (n - 1)) as isize);
        }
    }

    fn set_theme(&mut self, t: &'static Theme) {
        self.settings.theme = t.id.to_string();
        sys::apply_theme(t);
        self.save();
        // A built-in wallpaper follows the theme.
        if art::original_theme(&self.settings.wallpaper).is_some() { self.set_wallpaper(art::original_for(t.id)); }
    }

    fn icon(&mut self, ctx: &egui::Context, path: &str) -> Option<egui::TextureHandle> {
        if let Some(t) = self.icons.get(path) { return t.clone() }
        let tex = dock::icon_rgba(path).map(|(w, h, px)| {
            let img = if pins::is_app_id(path) { egui::ColorImage::from_rgba_premultiplied([w, h], &px) } else { egui::ColorImage::from_rgba_unmultiplied([w, h], &px) };
            ctx.load_texture(path, img, egui::TextureOptions::LINEAR)
        });
        if self.icons.len() > 400 { self.icons.clear(); }
        self.icons.insert(path.to_string(), tex.clone());
        tex
    }

    /// One wallpaper in the grid, `width` wide at 16:9. Its preview is only read from disk while it
    /// is on screen, so hundreds of pictures stay light. The one in use wears an accent ring and a
    /// tick; one that is downloading to be set is dimmed under a spinner.
    fn tile(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, w: &Wallpaper, width: f32) -> egui::Response {
        let t = self.theme();
        let size = vec2(width, (width * 9.0 / 16.0).round());
        let (rect, r) = ui.allocate_exact_size(size, Sense::click());
        if ui.is_rect_visible(rect) {
            let current = w.id == self.settings.wallpaper;
            let pending = self.fetching.as_deref() == Some(w.id.as_str());
            let lift = ctx.animate_bool_with_time(ui.scope_id().with(("ronin-tile", &w.id)), r.hovered(), tk::QUICK);
            let img = rect.shrink(2.0 - 2.0 * lift);
            let p = ui.painter();
            match self.thumb(ctx, w) {
                Some(tex) => {
                    let tint = Color32::WHITE.gamma_multiply(if pending { 0.55 } else { 0.86 + 0.14 * lift });
                    p.add(egui::Shape::Rect(egui::epaint::RectShape::filled(img, tk::RADIUS_CONTROL, tint).with_texture(tex.id(), cover_uv(tex.size()))));
                }
                None => {
                    p.rect_filled(img, tk::RADIUS_CONTROL, c(t.surface).gamma_multiply(0.7));
                    p.text(img.center(), egui::Align2::CENTER_CENTER, "loading", FontId::proportional(11.0), c(t.muted));
                }
            }
            let ring = if current || pending { Stroke::new(2.0, c(t.accent)) } else { Stroke::new(1.0, c(t.fg).gamma_multiply(tk::HAIRLINE + 0.25 * lift)) };
            p.rect_stroke(img, tk::RADIUS_CONTROL, ring, egui::StrokeKind::Inside);
            if current {
                let ctr = pos2(img.right() - 13.0, img.bottom() - 13.0);
                p.circle_filled(ctr, 8.0, c(t.accent));
                p.line(vec![ctr + vec2(-3.5, 0.0), ctr + vec2(-1.0, 2.6), ctr + vec2(3.8, -2.6)], Stroke::new(1.6, c(t.bg)));
            }
            if pending {
                let a = ctx.input(|i| i.time) as f32 * 5.0;
                let ctr = img.center();
                let pts: Vec<_> = (0..=20).map(|k| { let f = a + k as f32 / 20.0 * 4.2; ctr + 10.0 * vec2(f.cos(), f.sin()) }).collect();
                p.line(pts, Stroke::new(2.2, c(t.accent)));
                ctx.request_repaint_after(Duration::from_millis(33));
            }
        }
        // Resting on a picture for a moment starts its download, so a click sets it at once.
        if r.hovered() {
            match &self.hover_wall {
                Some((id, since)) if *id == w.id => if since.elapsed() >= Duration::from_millis(220) { self.prefetch(w.clone()); },
                _ => self.hover_wall = Some((w.id.clone(), Instant::now())),
            }
        }
        let tip = if art::original_theme(&w.id).is_some() { "Drawn by Ronin Bar".to_string() }
            else if w.resolution.is_empty() { w.collection.clone() }
            else { format!("{} · {}", w.collection, w.resolution) };
        r.on_hover_text(tip)
    }

    /// A wallpaper's preview, read straight from disk (no background loader that can stall).
    /// Missing files are not remembered, so a preview appears as soon as its download finishes.
    fn thumb(&mut self, ctx: &egui::Context, w: &Wallpaper) -> Option<egui::TextureHandle> {
        if let Some(t) = self.thumbs.get(&w.id) { return t.clone() }
        // Keep memory small: previews scrolled away are read again when they come back.
        if self.thumbs.len() >= 240 { self.thumbs.clear(); }
        let path = self.store.thumb_file(w);
        if !path.is_file() { return None }
        let tex = image::open(&path).ok().map(|img| {
            let img = img.thumbnail(320, 180).into_rgba8();
            let size = [img.width() as usize, img.height() as usize];
            ctx.load_texture(format!("thumb-{}", w.id), egui::ColorImage::from_rgba_unmultiplied(size, img.as_raw()), egui::TextureOptions::LINEAR)
        });
        self.thumbs.insert(w.id.clone(), tex.clone());
        tex
    }

    fn pin(&mut self, path: &str) {
        let mut p = self.settings.pinned.clone();
        p.push(path.to_string());
        self.settings.pinned = pins::clean_pins(p);
        self.save();
    }

    fn unpin(&mut self, i: usize) {
        if i < self.settings.pinned.len() { self.settings.pinned.remove(i); self.save(); }
    }

    fn hide_taskbar(&mut self) {
        let now = sys::taskbar_state();
        let mut before = now;
        if let Some(o) = self.settings.original.as_mut() {
            match o.taskbar_state { Some(s) => before = s, None => { o.taskbar_state = Some(now); self.save(); } }
        }
        sys::hide_taskbar(before);
    }

    fn show_taskbar(&self) { sys::show_taskbar(self.settings.original.as_ref().and_then(|o| o.taskbar_state)); }

    /// First frame: reserve the strip at the top of the screen, and take over from the taskbar.
    fn dock(&mut self, ctx: &egui::Context) {
        if self.hwnd.is_some() { return }
        if let Some(h) = sys::find_window(TITLE) {
            let ppp = ctx.pixels_per_point();
            self.bar_px = (self.thick() * ppp).round() as i32;
            let edge = self.edge();
            // A strip an earlier run kept free on another edge is given back.
            for e in EDGES {
                if e != edge { sys::release_edge(e, ((if e.vertical() { BAR_W } else { BAR_HEIGHT }) * ppp).round() as i32); }
            }
            // A bar that hides itself keeps no strip for itself: windows use the whole screen.
            if self.settings.auto_hide { sys::place(h, edge, self.bar_px, 0); sys::release_edge(edge, self.bar_px); } else { sys::appbar_register(h, edge, self.bar_px); }
            self.hwnd = Some(h);
            self.popup_live = true;   // make the popup window now, hidden, so the first click is instant
            self.load_apps();         // the list of installed apps also names and draws open windows
            if self.settings.hide_taskbar { self.hide_taskbar(); }
        }
    }

    /// Follows the screen's scale and size while the bar runs (Settings → Display → Scale, a
    /// monitor plugged in or out): the bar's height in pixels, its reserved strip, and where the
    /// popups and the panel open.
    fn follow_screen(&mut self, ctx: &egui::Context) {
        let Some(h) = self.hwnd else { return };
        let ppp = ctx.pixels_per_point();
        let (w, hh, _) = sys::primary_screen();
        let sw = w as f32 / ppp;
        if (sw - self.screen_w).abs() > 0.5 { self.screen_w = sw; }
        self.screen_h = hh as f32 / ppp;
        let px = (self.thick() * ppp).round() as i32;
        if px != self.bar_px && px > 0 {
            self.bar_px = px;
            if !self.settings.auto_hide { sys::appbar_resize(h, self.edge(), px); }
        }
    }

    // ───── where the bar is ─────
    fn edge(&self) -> Edge { self.settings.edge() }
    fn vertical(&self) -> bool { self.edge().vertical() }
    /// How deep the bar is, in points: its height on the top or bottom, its width on a side.
    fn thick(&self) -> f32 { if self.vertical() { BAR_W } else { BAR_HEIGHT } }
    /// Where along the bar something is (x on a top or bottom bar, y on a side bar): popups open there.
    fn along(&self, r: Rect) -> f32 { if self.vertical() { r.center().y } else { r.center().x } }
    /// A spot `d` points from the far end of the bar.
    fn anchor_end(&self, d: f32) -> f32 { if self.vertical() { self.screen_h - d } else { self.screen_w - d } }

    /// Where a popup `w` × `h` goes: next to the bar, at `at` along it, kept on the screen.
    fn popup_pos(&self, at: f32, w: f32, h: f32) -> egui::Pos2 {
        let (sw, sh, t) = (self.screen_w, self.screen_h, self.thick());
        let x = (at - w / 2.0).clamp(8.0, (sw - w - 8.0).max(8.0));
        let y = (at - h / 2.0).clamp(8.0, (sh - h - 8.0).max(8.0));
        match self.edge() {
            Edge::Top => egui::pos2(x, t + 6.0),
            Edge::Bottom => egui::pos2(x, (sh - t - 6.0 - h).max(0.0)),
            Edge::Left => egui::pos2(t + 6.0, y),
            Edge::Right => egui::pos2((sw - t - 6.0 - w).max(0.0), y),
        }
    }

    /// Moves the bar to another edge of the screen: gives the old strip back and takes the new one.
    fn set_edge(&mut self, e: Edge) {
        if e == self.edge() { return }
        let old = self.edge();
        if let Some(h) = self.hwnd { sys::appbar_remove(h); sys::release_edge(old, self.bar_px); }
        self.settings.bar_edge = e.id().to_string();
        self.save();
        self.bar_px = (self.thick() * self.ctx.pixels_per_point()).round() as i32;
        if let Some(h) = self.hwnd {
            if !self.settings.auto_hide { sys::appbar_register(h, e, self.bar_px); }
            sys::place(h, e, self.bar_px, 0);
        }
        self.bar_hide = 0;
        self.refitted.clear();
        self.popup = None;
    }

    /// The top strip kept free for the bar: none while it hides itself.
    fn reserved_px(&self) -> i32 { if self.settings.auto_hide { 0 } else { self.bar_px } }

    /// Shows or slides away the bar. It goes completely while a fullscreen video, game or
    /// presentation is in front. With auto-hide, it slides up when the mouse leaves it (leaving a
    /// thin line at the top edge) and comes back when the mouse touches that edge; it stays while
    /// a popup or the panel is open.
    fn place_bar(&mut self, ctx: &egui::Context) {
        let Some(h) = self.hwnd else { return };
        let edge = self.edge();
        let (full, at) = self.stats.lock().map(|s| (s.fullscreen, s.cursor_edge)).unwrap_or((false, None));
        let auto = self.settings.auto_hide;
        let inside = ctx.input(|i| i.pointer.hover_pos().is_some());
        let busy = self.popup.is_some() || self.panel;
        if inside || busy { self.inside_at = Instant::now(); }
        // With auto-hide the bar only gives way when a window needs the space: while nothing is
        // under it (the desktop, windows away from its edge) it stays, covering nothing. When the
        // window in front reaches under it (maximised, or dragged against that edge) it hides
        // completely, so it never sits on that window's title bar or buttons. Resting the mouse at
        // the edge for half a second brings it back on purpose (never the corner where a window's
        // close / minimise / maximise buttons are).
        // While the foreground is only passing between windows (Alt+Tab, Task View), keep the
        // last answer, so switching between two maximised windows never lets the bar flash up.
        let covering = if sys::transient_foreground() { self.covering } else { auto && sys::window_under(edge, self.bar_px) };
        self.covering = covering;
        let ppp = ctx.pixels_per_point();
        let (sw, sh) = ((self.screen_w * ppp) as i32, (self.screen_h * ppp) as i32);
        let corner = (190.0 * ppp) as i32;
        let resting = at.is_some_and(|(x, y)| edge.touches(sw, sh, x, y) && match edge {
            Edge::Top => x < sw - corner,
            Edge::Right => y > corner,
            _ => true,
        });
        // Over a maximised window the bar never comes down by itself; resting at the edge brings
        // it back only if that is switched on in Settings.
        // It must be a deliberate pause: the mouse held still at the edge for a second. Passing
        // over the edge on the way to a browser tab or a menu never counts.
        let still = |a: (i32, i32), b: (i32, i32)| (a.0 - b.0).abs() <= (12.0 * ppp) as i32 && (a.1 - b.1).abs() <= (12.0 * ppp) as i32;
        match (covering && resting && self.settings.reveal_at_edge, at) {
            (true, Some(p)) => {
                let (since, spot) = match self.edge_since { Some((t, s)) if still(s, p) => (t, s), _ => (Instant::now(), p) };
                self.edge_since = Some((since, spot));
                if since.elapsed() >= Duration::from_millis(1000) { self.inside_at = Instant::now(); }
                else { ctx.request_repaint_after(Duration::from_millis(60)); }
            }
            _ => self.edge_since = None,
        }
        let wanted = !full && (!covering || self.inside_at.elapsed() < Duration::from_millis(700));
        // Away at once; back only once the way has stayed clear for a moment, so it never shows
        // for an instant while Windows switches from one fullscreen or maximised window to another.
        if !wanted { self.away_at = Instant::now(); }
        let settled = self.away_at.elapsed() >= REVEAL_AFTER || inside || busy;
        if wanted && !settled { ctx.request_repaint_after(REVEAL_AFTER.saturating_sub(self.away_at.elapsed())); }
        let show = wanted && settled;
        // Out of the way at once (a fullscreen video or a maximised window must never see the bar
        // slide away); back in with a short slide.
        let shown_id = egui::Id::unique("ronin-bar-shown");
        let v = if show { ctx.animate_bool_with_time(shown_id, true, 0.14) } else { ctx.animate_bool_with_time(shown_id, false, 0.0); 0.0 };
        let hide = (self.bar_px as f32 * (1.0 - v)).round() as i32;
        if hide != self.bar_hide { self.bar_hide = hide; sys::place(h, edge, self.bar_px, hide); }
        // Look again a few times a second, to notice a window moving under the bar or away.
        if auto { ctx.request_repaint_after(Duration::from_millis(300)); }
    }

    /// Auto-hide switched on or off: give the top strip back to windows, or take it again.
    fn set_auto_hide(&mut self, on: bool) {
        self.settings.auto_hide = on;
        self.save();
        if let Some(h) = self.hwnd {
            let edge = self.edge();
            if on { sys::appbar_remove(h); sys::release_edge(edge, self.bar_px); } else { sys::appbar_register(h, edge, self.bar_px); }
            self.refitted.clear();
        }
    }

    fn tick(&mut self) {
        let done: Vec<_> = self.fetched.lock().map(|mut d| d.drain(..).collect()).unwrap_or_default();
        for (id, r) in done {
            // Only set it if it is still the one asked for last (early downloads just wait on disk).
            if self.fetching.as_deref() == Some(id.as_str()) {
                self.fetching = None;
                match r { Ok(()) => self.set_wallpaper(&id), Err(e) => self.fetch_error = Some(e) }
            }
        }
        if self.wins_at.elapsed() >= Duration::from_millis(400) {
            self.wins = dock::windows(&self.wins);
            self.wins_at = Instant::now();
        }
        let fg = dock::foreground();
        if self.wins.iter().any(|w| w.hwnd == fg) { self.active = fg; }
        // Step back while a fullscreen app or game is in front.
        // Stays below a fullscreen app, and only comes back on top once the bar is shown again,
        // so it is never lifted over a fullscreen window for an instant while switching.
        let full = self.stats.lock().map(|s| s.fullscreen).unwrap_or(false);
        let below = full || self.away_at.elapsed() < REVEAL_AFTER;
        if let Some(h) = self.hwnd { if below == self.topmost { self.topmost = !below; sys::set_topmost(h, self.topmost); } }
        // Explorer can bring the taskbar back or reset the work area (e.g. after it restarts).
        if self.hwnd.is_some() && self.guard_at.elapsed() >= Duration::from_secs(1) {
            self.guard_at = Instant::now();
            if !full {
                // Only the bar's own strip is kept free or given back (never what Windows' taskbar holds).
                if self.settings.auto_hide { sys::release_edge(self.edge(), self.bar_px); } else { sys::keep_free(self.edge(), self.bar_px); }
                if self.settings.hide_taskbar { self.hide_taskbar(); }
                if let Some(h) = self.hwnd { sys::place(h, self.edge(), self.bar_px, self.bar_hide); }
                // Each window is fixed at most once a minute, so an app that insists on its own
                // position never flickers.
                self.refitted.retain(|_, t| t.elapsed() < Duration::from_secs(60));
                for w in &self.wins {
                    if !self.refitted.contains_key(&w.hwnd) && sys::misfit_maximized(w.hwnd, self.edge(), self.reserved_px()) {
                        sys::refit(w.hwnd);
                        self.refitted.insert(w.hwnd, Instant::now());
                    }
                }
            }
        }
        self.updates(full);
        // The theme's own wallpaper as soon as it is drawn, on first start.
        if self.settings.wallpaper.is_empty() {
            let id = art::original_for(&self.settings.theme);
            if self.walls().iter().any(|w| w.id == id) { self.set_wallpaper(id); }
        }
        let m = self.settings.auto_change_minutes;
        if m > 0 && self.last_change.elapsed() >= Duration::from_secs(u64::from(m) * 60) { self.step_wallpaper(1); }
    }

    // ───── the bar ─────

    /// A clickable bar item: a glyph and optional text, with a soft pill that fades in on hover.
    /// While its popup is open it sits one surface step up, with a faint accent edge.
    fn chip(&self, ui: &mut egui::Ui, text: Option<String>, lit: bool, draw: impl FnOnce(&egui::Painter, Rect)) -> egui::Response {
        let t = self.theme();
        let paint_pill = |ui: &egui::Ui, pill: Rect, r: &egui::Response| {
            let hover = ui.ctx().animate_bool_with_time(r.id.with("hover"), r.hovered() || lit, tk::QUICK);
            if hover > 0.0 {
                let fill = if lit { c(t.raised()) } else { c(t.surface) };
                ui.painter().rect_filled(pill, tk::RADIUS_CONTROL, fill.gamma_multiply(hover));
            }
            if lit { ui.painter().rect_stroke(pill, tk::RADIUS_CONTROL, Stroke::new(1.0, c(t.accent).gamma_multiply(0.45)), egui::StrokeKind::Inside); }
        };
        if self.vertical() {
            // Standing bar: just the icon; any text (a percentage, the timer) shows on hover.
            let (rect, mut r) = ui.allocate_exact_size(vec2(BAR_W, 36.0), Sense::click());
            paint_pill(ui, rect.shrink2(vec2(6.0, 2.0)), &r);
            draw(ui.painter(), Rect::from_center_size(rect.center(), Vec2::splat(16.0)));
            if let Some(s) = text { r = r.on_hover_text(s); }
            return r
        }
        let font = FontId::proportional(12.5);
        // Readings like "7%" and "100%" take the same room, so the bar never shuffles as they change.
        let numeric = text.as_deref().is_some_and(|s| s.len() <= 4 && s.chars().all(|ch| ch.is_ascii_digit() || ch == '%'));
        let min_text = if numeric { ui.painter().layout_no_wrap("100%".into(), font.clone(), c(t.fg)).size().x } else { 0.0 };
        let galley = text.map(|s| ui.painter().layout_no_wrap(s, font, c(t.fg)));
        let (pad, gw, gap) = (8.0, 16.0, 6.0);
        let tw = galley.as_ref().map(|g| g.size().x.max(min_text));
        let w = pad * 2.0 + gw + tw.map(|x| gap + x).unwrap_or(0.0);
        let (rect, r) = ui.allocate_exact_size(vec2(w, BAR_HEIGHT), Sense::click());
        paint_pill(ui, rect.shrink2(vec2(1.0, 6.0)), &r);
        let g = Rect::from_center_size(pos2(rect.left() + pad + gw / 2.0, rect.center().y), Vec2::splat(gw));
        draw(ui.painter(), g);
        if let Some(gal) = galley { ui.painter().galley(pos2(g.right() + gap, rect.center().y - gal.size().y / 2.0), gal, c(t.fg)); }
        r
    }

    fn divider(&self, ui: &mut egui::Ui) {
        let st = Stroke::new(1.0, c(self.theme().fg).gamma_multiply(0.14));
        if self.vertical() {
            let (r, _) = ui.allocate_exact_size(vec2(BAR_W, 12.0), Sense::hover());
            ui.painter().line_segment([pos2(r.left() + 16.0, r.center().y), pos2(r.right() - 16.0, r.center().y)], st);
            return
        }
        let (r, _) = ui.allocate_exact_size(vec2(12.0, BAR_HEIGHT), Sense::hover());
        ui.painter().line_segment([pos2(r.center().x, r.top() + 12.0), pos2(r.center().x, r.bottom() - 12.0)], st);
    }

    /// An open window's icon: its program's, else its installed app's (Store apps), else the icon
    /// the window draws in its own title bar.
    ///
    /// The installed app comes first when Windows lists it: many apps run inside another
    /// program (Netflix and other web apps inside Edge or Chrome, Store apps inside a host), and
    /// only the app id tells them apart.
    fn win_icon(&mut self, ctx: &egui::Context, w: &dock::Win) -> Option<egui::TextureHandle> {
        if let Some(a) = w.app.as_deref().filter(|a| self.listed_app(a).is_some()) {
            if let Some(t) = self.icon(ctx, a) { return Some(t) }
        }
        // An app id Windows' list does not have yet (a web app just installed): read the list
        // again (at most once a minute), and use the program's icon meanwhile.
        let loaded = self.all_apps.lock().map(|l| l.is_some()).unwrap_or(false);
        if let (Some(a), true) = (&w.app, loaded) {
            if self.apps_asked.insert(a.to_ascii_lowercase()) { self.all_apps_at = sys::ago(Duration::from_secs(3600)); self.load_apps(); }
        }
        if let Some(t) = w.own_exe().and_then(|e| self.icon(ctx, e)) { return Some(t) }
        if let Some(t) = w.app.as_deref().and_then(|a| self.icon(ctx, a)) { return Some(t) }
        let key = format!("window:{}", w.hwnd);
        if let Some(t) = self.icons.get(&key) { return t.clone() }
        let tex = dock::window_icon(w.hwnd).map(|(iw, ih, px)| ctx.load_texture(&key, egui::ColorImage::from_rgba_unmultiplied([iw, ih], &px), egui::TextureOptions::LINEAR));
        self.icons.insert(key, tex.clone());
        tex
    }

    /// The name of an installed app, if Windows' list of apps has this id.
    fn listed_app(&self, id: &str) -> Option<String> {
        self.all_apps.lock().ok()?.as_ref()?.iter().find(|(_, a)| a.eq_ignore_ascii_case(id)).map(|(n, _)| n.clone())
    }

    /// What to pin for an open window: its installed app when Windows lists it, else its program.
    fn win_pin(&self, w: &dock::Win) -> Option<String> {
        w.app.clone().filter(|a| self.listed_app(a).is_some()).or_else(|| w.pin_target())
    }

    /// One dock slot: the app's icon (or its first letter) and a marker when it is in front.
    fn slot(&mut self, ui: &mut egui::Ui, tex: Option<egui::TextureHandle>, name: &str, front: bool, dim: bool) -> egui::Response {
        let t = self.theme();
        let vertical = self.vertical();
        let size = if vertical { Vec2::new(BAR_W, SLOT) } else { Vec2::new(SLOT, BAR_HEIGHT) };
        let (rect, r) = ui.allocate_exact_size(size, Sense::click());
        let pad = if vertical { Vec2::new(6.0, 1.0) } else { Vec2::new(2.0, 4.0) };
        if r.hovered() || front { ui.painter().rect_filled(rect.shrink2(pad), 8.0, c(t.accent).gamma_multiply(if front { 0.18 } else { 0.28 })); }
        let icon = Rect::from_center_size(rect.center() - vec2(0.0, 1.0), Vec2::splat(ICON));
        let tint = if dim { Color32::from_white_alpha(110) } else { Color32::WHITE };
        match tex {
            Some(tex) => { egui::Image::new((tex.id(), Vec2::splat(ICON))).tint(tint).paint_at(ui, icon); }
            None => {
                let letter: String = name.chars().next().unwrap_or('?').to_uppercase().collect();
                ui.painter().rect_filled(icon, 6.0, c(t.surface));
                ui.painter().text(icon.center(), egui::Align2::CENTER_CENTER, letter, FontId::proportional(12.0), c(t.fg));
            }
        }
        if front {
            // The marker for the window in front sits on the bar's outer side.
            let m = match self.edge() {
                Edge::Top => Rect::from_center_size(pos2(rect.center().x, rect.bottom() - 4.5), vec2(12.0, 2.5)),
                Edge::Bottom => Rect::from_center_size(pos2(rect.center().x, rect.top() + 4.5), vec2(12.0, 2.5)),
                Edge::Left => Rect::from_center_size(pos2(rect.right() - 5.0, rect.center().y), vec2(2.5, 12.0)),
                Edge::Right => Rect::from_center_size(pos2(rect.left() + 5.0, rect.center().y), vec2(2.5, 12.0)),
            };
            ui.painter().rect_filled(m, 1.5, c(t.accent));
        }
        r
    }

    fn dock_items(&mut self, ui: &mut egui::Ui, room: f32) {
        let t = self.theme();
        let mut slots = (room / SLOT).floor().max(0.0) as usize;
        // Pinned apps: click opens, right-click unpins.
        let pinned = self.settings.pinned.clone();
        let mut unpin: Option<usize> = None;
        for (i, p) in pinned.iter().take(slots).enumerate() {
            let name = self.app_name(p);
            let tex = self.icon(ui.ctx(), p);
            let r = self.slot(ui, tex, &name, false, false).on_hover_text(format!("{name}\nright-click to unpin"));
            if r.clicked() && !dock::launch(p) { self.toggle_popup(Popup::Launcher, 40.0 + self.thick()); }
            if r.secondary_clicked() { unpin = Some(i); }
        }
        if let Some(i) = unpin { self.unpin(i); }
        slots = slots.saturating_sub(pinned.len());
        if pinned.is_empty() {
            let r = self.chip(ui, Some("pin apps".into()), false, |p, g| glyph::draw(p, g, Glyph::Apps, c(t.muted)));
            if r.on_hover_text("Open the Ronin launcher and click Pin next to an app").clicked() { self.toggle_popup(Popup::Launcher, 40.0 + self.thick()); }
            slots = slots.saturating_sub(3);
        }
        if !self.wins.is_empty() && slots > 0 { self.divider(ui); }
        // Open windows: click focuses (or minimises the one in front), middle-click closes, right-click pins.
        let wins = self.wins.clone();
        let shown = if wins.len() <= slots { wins.len() } else { slots.saturating_sub(1) };
        for win in wins.iter().take(shown) {
            let min = dock::is_minimized(win.hwnd);
            let front = win.hwnd == self.active && !min;
            let tex = self.win_icon(&ui.ctx().clone(), win);
            let app = win.app.as_deref().and_then(|a| self.listed_app(a));
            let tip = match &app { Some(n) if !win.title.contains(n.as_str()) => format!("{n}\n{}", win.title), _ => win.title.clone() };
            let r = self.slot(ui, tex, app.as_deref().unwrap_or(&win.title), front, min).on_hover_text(tip);
            if r.clicked() {
                if front { dock::minimize(win.hwnd); self.active = 0; } else { dock::focus(win.hwnd); self.active = win.hwnd; }
            }
            if r.middle_clicked() { dock::close(win.hwnd); }
            if r.secondary_clicked() {
                if let Some(target) = self.win_pin(win) { if !self.settings.pinned.iter().any(|p| p.eq_ignore_ascii_case(&target)) { self.pin(&target); } }
            }
        }
        if wins.len() > shown {
            ui.label(RichText::new(format!("+{}", wins.len() - shown)).size(12.0).color(c(t.muted)));
        }
    }

    fn bar(&mut self, ui: &mut egui::Ui) {
        if self.vertical() { return self.bar_vertical(ui) }
        let t = self.theme();
        let s = self.stats.lock().map(|s| s.clone()).unwrap_or_default();
        let (fg, muted, accent) = (c(t.fg), c(t.muted), c(t.accent));
        let full = ui.max_rect();
        ui.spacing_mut().item_spacing.x = 2.0;

        // Clock in the middle, in a pill that grows smoothly into a media notch while something
        // plays (and shrinks back when it stops). Click the time for the calendar, the media part
        // for the player.
        let playing_now = self.media.lock().ok().and_then(|m| m.clone());
        if playing_now.is_some() { self.media_last = playing_now.clone(); }
        let grow = ui.ctx().animate_bool_with_time(egui::Id::unique("ronin-media-notch"), playing_now.is_some(), 0.28);
        // The notch grows into the room before the controls (as they were last frame), so the
        // title never runs under the battery or the CPU figure. It stays centred when it fits;
        // on a narrow screen it moves left (the dock gives way) and the clock drops the date,
        // so the notch still shows on a laptop at 150 % scale.
        let ronin_core::media::Notch { left, clock_w, media_w, compact } = ronin_core::media::place_notch(full.left(), full.right(), self.ctrl_left, grow);
        let grow = if media_w > 0.0 { grow } else { 0.0 };
        let w = clock_w + media_w * grow;
        let notch = Rect::from_min_size(pos2(left, full.top()), vec2(w, BAR_HEIGHT));
        if grow > 0.01 {
            let pill = notch.shrink2(vec2(4.0, 4.0));
            ui.painter().rect_filled(pill, tk::RADIUS_CONTROL + 2.0, c(t.surface).gamma_multiply(0.95 * grow));
            ui.painter().rect_stroke(pill, tk::RADIUS_CONTROL + 2.0, Stroke::new(1.0, fg.gamma_multiply(tk::HAIRLINE * grow)), egui::StrokeKind::Inside);
        }
        let clock = Rect::from_min_size(notch.min, vec2(clock_w, BAR_HEIGHT));
        if grow > 0.01 {
            if let Some(m) = self.media_last.clone() { self.notch_media(ui, Rect::from_min_max(pos2(clock.right(), notch.top()), notch.max), &m, grow); }
        }
        let cr = ui.interact(clock, ui.scope_id().with("clock"), Sense::click());
        {
            let (wd, d, mo, h, mi) = sys::local_time();
            const DAYS: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
            const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
            let p = ui.painter();
            if cr.hovered() { p.rect_filled(clock.shrink2(vec2(12.0, 6.0)), tk::RADIUS_CONTROL, c(t.surface)); }
            let time = p.layout_no_wrap(format!("{h:02}:{mi:02}"), crate::fonts::semibold(13.5), fg);
            let date = p.layout_no_wrap(format!("{} {} {}", DAYS[wd as usize % 7], d, MONTHS[(mo as usize + 11) % 12]), FontId::proportional(13.0), muted);
            let date = if compact { p.layout_no_wrap(String::new(), FontId::proportional(13.0), muted) } else { date };
            let total = if compact { time.size().x } else { time.size().x + 8.0 + date.size().x };
            let x0 = clock.center().x - total / 2.0;
            let (tw, th, dh) = (time.size().x, time.size().y, date.size().y);
            p.galley(pos2(x0, clock.center().y - th / 2.0), time, fg);
            p.galley(pos2(x0 + tw + 8.0, clock.center().y - dh / 2.0), date, muted);
        }
        if cr.clicked() { self.toggle_popup(Popup::Calendar, self.along(clock)); }

        ui.horizontal_centered(|ui| {
            ui.add_space(6.0);
            // The Ronin mark is the Start button; right-click opens Ronin's own panel.
            let (mr, m) = ui.allocate_exact_size(vec2(40.0, BAR_HEIGHT), Sense::click());
            if m.hovered() { ui.painter().rect_filled(mr.shrink2(vec2(2.0, 4.0)), tk::RADIUS_CONTROL, c(t.surface)); }
            glyph::mark(ui.painter(), Rect::from_center_size(mr.center(), Vec2::splat(30.0)), accent, fg);
            if m.clicked() { self.toggle_popup(Popup::Launcher, self.along(mr)); }
            if m.secondary_clicked() { self.popup = None; self.panel = !self.panel; }
            ui.add_space(4.0);

            // The dock, on a soft island, up to the clock.
            let island = ui.painter().add(egui::Shape::Noop);
            let x0 = ui.cursor().min.x;
            ui.add_space(4.0);
            let room = clock.left() - x0 - 24.0;
            self.dock_items(ui, room);
            ui.add_space(4.0);
            let x1 = ui.cursor().min.x;
            if x1 - x0 > 10.0 {
                let r = Rect::from_min_max(pos2(x0, full.top() + 3.0), pos2(x1, full.bottom() - 3.0));
                ui.painter().set(island, egui::epaint::RectShape::new(r, tk::RADIUS_CONTROL + 2.0, c(t.surface).gamma_multiply(0.55), hairline(t), egui::StrokeKind::Inside));
            }

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.add_space(6.0);
                self.controls(ui, &s);
                self.ctrl_left = ui.min_rect().left();
            });
        });

        // A hairline along the side that faces the windows.
        let y = if self.edge() == Edge::Bottom { full.top() + 0.5 } else { full.bottom() - 0.5 };
        ui.painter().line_segment([pos2(full.left(), y), pos2(full.right(), y)], Stroke::new(1.0, fg.gamma_multiply(0.10)));
    }

    /// The controls at the far end of the bar, from the power button inwards (right to left on a
    /// top or bottom bar, bottom to top on a side bar).
    fn controls(&mut self, ui: &mut egui::Ui, s: &worker::Stats) {
        let t = self.theme();
        let (fg, muted, accent) = (c(t.fg), c(t.muted), c(t.accent));
        let lit = |tab: Tab| self.panel && self.tab == tab;
        let (ls, lt, lw) = (lit(Tab::Settings), lit(Tab::Themes), lit(Tab::Wallpapers));
        let pw = self.chip(ui, None, self.popup == Some(Popup::Power), |p, g| glyph::draw(p, g, Glyph::Power, accent));
        if pw.clicked() { self.confirm = None; self.toggle_popup(Popup::Power, self.along(pw.rect)); }
        self.divider(ui);
        if self.chip(ui, None, ls, |p, g| glyph::draw(p, g, Glyph::Gear, fg)).clicked() { self.open(Tab::Settings); }
        // Shown only while a new version is waiting.
        let newer = self.upd.lock().ok().and_then(|u| u.latest.as_ref().map(|r| r.version));
        if let Some(v) = newer {
            let r = self.chip(ui, None, self.popup == Some(Popup::Update), |p, g| glyph::draw(p, g, Glyph::Update, accent));
            if r.on_hover_text(format!("Ronin Bar {v} is available")).clicked() { self.toggle_popup(Popup::Update, self.anchor_end(210.0)); }
        }
        if self.chip(ui, None, lt, |p, g| glyph::draw(p, g, Glyph::Theme, fg)).clicked() { self.open(Tab::Themes); }
        let wall = self.chip(ui, None, lw, |p, g| glyph::draw(p, g, Glyph::Wallpaper, fg));
        if wall.clicked() { self.open(Tab::Wallpapers); }
        if wall.secondary_clicked() { self.step_wallpaper(1); }
        self.divider(ui);
        // Notifications: a bell, with how many arrived since the centre was last opened.
        let (fresh, allowed) = self.notes.lock().map(|n| (ronin_core::notify::unseen(&n.notes, &self.notes_seen), n.access == notify::Access::Allowed)).unwrap_or((0, false));
        let badge = ronin_core::notify::badge(fresh);
        let tip = match fresh { 0 => "Notifications".to_string(), 1 => "1 new notification".to_string(), n => format!("{n} new notifications") };
        let bell = if fresh > 0 { accent } else if allowed { fg } else { muted };
        let r = self.chip(ui, badge, self.popup == Some(Popup::Notes), |p, g| glyph::draw(p, g, Glyph::Bell, bell)).on_hover_text(tip);
        if r.clicked() { self.toggle_popup(Popup::Notes, self.along(r.rect)); }
        if let Some((v, m)) = s.volume {
            let text = if m { "mute".to_string() } else { format!("{:.0}", v * 100.0) };
            let r = self.chip(ui, Some(text), self.popup == Some(Popup::Sound), |p, g| glyph::volume(p, g, v, m, fg));
            if r.clicked() { self.toggle_popup(Popup::Sound, self.along(r.rect)); }
            if r.secondary_clicked() || r.middle_clicked() { self.set_mute(!m); }
            if r.hovered() {
                // One wheel notch = 5 %.
                let dy: f32 = ui.input(|i| i.raw.events.iter().filter_map(|e| match e {
                    egui::Event::MouseWheel { delta, .. } => Some(delta.y), _ => None }).sum());
                if dy != 0.0 { self.set_volume(v + dy.signum() * 0.05); }
            }
        }
        if let Some((b, charging)) = s.battery {
            let r = self.chip(ui, Some(format!("{b}%")), self.popup == Some(Popup::Battery), |p, g| glyph::battery(p, g, b, charging, fg, accent));
            if r.clicked() { self.toggle_popup(Popup::Battery, self.along(r.rect)); }
        }
        // Quick settings: airplane mode, night light, hotspot and the rest.
        let r = self.chip(ui, None, self.popup == Some(Popup::Quick), |p, g| glyph::draw(p, g, Glyph::Toggles, fg)).on_hover_text("Quick settings");
        if r.clicked() { self.toggle_popup(Popup::Quick, self.along(r.rect)); }
        // Bluetooth and Wi-Fi, each with its own popup.
        let (wifi_on, bt_on, wifi_net) = self.net.lock().map(|n| (n.wifi_on, n.bluetooth_on, n.connected.clone())).unwrap_or((None, None, None));
        if let Some(on) = bt_on {
            let r = self.chip(ui, None, self.popup == Some(Popup::Bluetooth), |p, g| glyph::quick(p, g.shrink(1.0), glyph::Quick::Bluetooth, if on { fg } else { muted })).on_hover_text(if on { "Bluetooth on" } else { "Bluetooth off" });
            if r.clicked() { self.toggle_popup(Popup::Bluetooth, self.along(r.rect)); }
        }
        let tip = match &wifi_net { Some((n, q)) => format!("Wi-Fi: {n} ({q}%)"), None if wifi_on == Some(false) => "Wi-Fi is off".into(), None if s.online => "Connected by cable".into(), None => "Not connected".into() };
        let r = self.chip(ui, None, self.popup == Some(Popup::Network), |p, g| glyph::network(p, g, wifi_net.is_some() || s.online, fg, muted)).on_hover_text(tip);
        if r.clicked() { self.joining = None; self.toggle_popup(Popup::Network, self.along(r.rect)); }
        self.divider(ui);
        // On a side bar there is no room for the notch: what is playing is a small picture here.
        if self.vertical() {
            if let Some(m) = self.media.lock().ok().and_then(|m| m.clone()) {
                let tex = self.art_tex(&ui.ctx().clone(), &m);
                let tip = if m.artist.is_empty() { m.title.clone() } else { format!("{} · {}", m.title, m.artist) };
                let r = self.chip(ui, Some(tip), self.popup == Some(Popup::Media), |p, g| match &tex {
                    Some(tex) => { p.add(egui::Shape::Rect(egui::epaint::RectShape::filled(g.expand(4.0), 5.0, Color32::WHITE).with_texture(tex.id(), cover_uv(tex.size())))); }
                    None => glyph::play(p, g, glyph::Play::Note, accent),
                });
                if r.clicked() { self.toggle_popup(Popup::Media, self.along(r.rect)); }
                if r.middle_clicked() { self.media_toggle(); }
            }
        }
        // Pomodoro: the time left while it runs, just the icon while it is waiting.
        let now = Instant::now();
        let p = &self.pomodoro;
        // While in use: "Write the report · 24:59" (a long task is shortened), or just the time.
        let text = if p.finished() { Some("Done".to_string()) } else { (p.is_running() || p.done > Duration::ZERO).then(|| {
            if p.task.is_empty() { p.label(now) } else {
                let mut short: String = p.task.chars().take(18).collect();
                if p.task.chars().count() > 18 { short.push('…'); }
                format!("{short} · {}", p.label(now))
            }
        }) };
        let col = if p.phase == Phase::Break || p.finished() { accent } else { fg };
        let r = self.chip(ui, text, self.popup == Some(Popup::Focus), |pt, g| glyph::draw(pt, g, Glyph::Timer, col));
        let tip = if p.task.is_empty() { "Focus timer".to_string() } else { format!("Focus timer: {}", p.task) };
        if r.on_hover_text(tip).clicked() { self.toggle_popup(Popup::Focus, self.anchor_end(420.0)); }
        self.divider(ui);
        if self.chip(ui, Some(format!("{}%", s.ram)), false, |p, g| glyph::draw(p, g, Glyph::Ram, muted)).clicked() { sys::task_manager(); }
        if self.chip(ui, Some(format!("{}%", s.cpu)), false, |p, g| glyph::draw(p, g, Glyph::Cpu, muted)).clicked() { sys::task_manager(); }
    }

    /// The bar standing on the left or right of the screen: the Ronin mark and the clock at the
    /// top, then the dock, and the controls from the bottom up.
    fn bar_vertical(&mut self, ui: &mut egui::Ui) {
        let t = self.theme();
        let s = self.stats.lock().map(|s| s.clone()).unwrap_or_default();
        let (fg, muted, accent) = (c(t.fg), c(t.muted), c(t.accent));
        let full = ui.max_rect();
        // Controls first, from the bottom, so the dock knows how much room is left above them.
        let controls_top = ui.scope_builder(egui::UiBuilder::new().max_rect(full.shrink2(vec2(0.0, 6.0))).layout(egui::Layout::bottom_up(egui::Align::Center)), |ui| {
            ui.spacing_mut().item_spacing = vec2(0.0, 2.0);
            self.controls(ui, &s);
            ui.min_rect().top()
        }).inner;
        let upper = Rect::from_min_max(full.min + vec2(0.0, 6.0), pos2(full.max.x, controls_top - 6.0));
        ui.scope_builder(egui::UiBuilder::new().max_rect(upper).layout(egui::Layout::top_down(egui::Align::Center)), |ui| {
            ui.spacing_mut().item_spacing = vec2(0.0, 2.0);
            // The Ronin mark is the Start button; right-click opens Ronin's own panel.
            let (mr, m) = ui.allocate_exact_size(vec2(BAR_W, 40.0), Sense::click());
            if m.hovered() { ui.painter().rect_filled(mr.shrink2(vec2(5.0, 2.0)), tk::RADIUS_CONTROL, c(t.surface)); }
            glyph::mark(ui.painter(), Rect::from_center_size(mr.center(), Vec2::splat(30.0)), accent, fg);
            if m.clicked() { self.toggle_popup(Popup::Launcher, self.along(mr)); }
            if m.secondary_clicked() { self.popup = None; self.panel = !self.panel; }
            // The clock, hours over minutes; click for the calendar.
            let (cr, cresp) = ui.allocate_exact_size(vec2(BAR_W, 42.0), Sense::click());
            let (_, d, mo, h, mi) = sys::local_time();
            if cresp.hovered() { ui.painter().rect_filled(cr.shrink2(vec2(5.0, 1.0)), tk::RADIUS_CONTROL, c(t.surface)); }
            ui.painter().text(cr.center() - vec2(0.0, 9.0), egui::Align2::CENTER_CENTER, format!("{h:02}"), FontId::proportional(15.0), fg);
            ui.painter().text(cr.center() + vec2(0.0, 9.0), egui::Align2::CENTER_CENTER, format!("{mi:02}"), FontId::proportional(15.0), accent);
            if cresp.on_hover_text(format!("{d}/{mo}")).clicked() { self.toggle_popup(Popup::Calendar, self.along(cr)); }
            self.divider(ui);
            // The dock, on a soft island.
            let island = ui.painter().add(egui::Shape::Noop);
            let y0 = ui.cursor().min.y;
            let room = (ui.available_height() - 8.0).max(0.0);
            self.dock_items(ui, room);
            let y1 = ui.cursor().min.y;
            if y1 - y0 > 10.0 {
                let r = Rect::from_min_max(pos2(full.left() + 4.0, y0 - 2.0), pos2(full.right() - 4.0, y1));
                ui.painter().set(island, egui::epaint::RectShape::new(r, tk::RADIUS_CONTROL + 2.0, c(t.surface).gamma_multiply(0.55), hairline(t), egui::StrokeKind::Inside));
            }
        });
        // A fine accent line along the side that faces the windows.
        let x = if self.edge() == Edge::Left { full.right() - 0.5 } else { full.left() + 0.5 };
        ui.painter().line_segment([pos2(x, full.top()), pos2(x, full.bottom())], Stroke::new(1.0, accent.gamma_multiply(0.45)));
        let _ = muted;
    }

    // ───── what is playing ─────

    /// The picture of what is playing, uploaded once per picture.
    fn art_tex(&mut self, ctx: &egui::Context, m: &media::Media) -> Option<egui::TextureHandle> {
        let art = m.art.as_ref()?;
        if let Some((id, tex)) = &self.media_tex { if *id == m.art_id { return Some(tex.clone()) } }
        let tex = ctx.load_texture("ronin-media-art", egui::ColorImage::from_rgba_unmultiplied([art.0, art.1], &art.2), egui::TextureOptions::LINEAR);
        self.media_tex = Some((m.art_id, tex.clone()));
        Some(tex)
    }

    /// Changes what the bar shows at once (the player confirms a moment later).
    fn media_now(&self, f: impl FnOnce(&mut media::Media)) {
        if let Ok(mut s) = self.media.lock() {
            if let Some(m) = s.as_mut() { let p = m.position(); m.position = p; m.at = Some(Instant::now()); f(m); }
        }
    }

    fn media_toggle(&self) {
        self.media_now(|m| m.playing = !m.playing);
        let _ = self.media_tx.send(media::MediaCmd::Toggle);
    }

    /// The media half of the notch: the picture, the title (gliding sideways when it is long),
    /// and small bars that move while it plays.
    fn notch_media(&mut self, ui: &mut egui::Ui, rect: Rect, m: &media::Media, grow: f32) {
        let t = self.theme();
        let ctx = ui.ctx().clone();
        let r = ui.interact(rect, ui.scope_id().with("media-notch"), Sense::click());
        let fade = |col: Color32| col.gamma_multiply(grow);
        let p = ui.painter().with_clip_rect(rect.shrink2(vec2(0.0, 5.0)));
        let cy = rect.center().y;
        // The picture, cut square from the middle.
        let art_r = Rect::from_center_size(pos2(rect.left() + 12.0, cy), Vec2::splat(22.0));
        match self.art_tex(&ctx, m) {
            Some(tex) => {
                let uv = cover_uv(tex.size());
                p.add(egui::Shape::Rect(egui::epaint::RectShape::filled(art_r, 6.0, Color32::WHITE.gamma_multiply(grow)).with_texture(tex.id(), uv)));
            }
            None => { p.rect_filled(art_r, 6.0, fade(c(t.bg))); glyph::play(&p, art_r.shrink(4.0), glyph::Play::Note, fade(c(t.accent))); }
        }
        // Moving bars while it plays, still while paused.
        let time = ctx.input(|i| i.time) as f32;
        let eq_x = rect.right() - 26.0;
        for k in 0..3 {
            let kf = k as f32;
            let h = if m.playing { 4.0 + 9.0 * (0.5 + 0.5 * (time * (5.3 + kf * 1.9) + kf * 1.7).sin()) } else { 3.0 };
            p.rect_filled(Rect::from_center_size(pos2(eq_x + kf * 5.0, cy), vec2(3.0, h)), 1.5, fade(c(t.accent)));
        }
        // The title (and artist) on a small LED board: it runs along like the destination sign
        // on a bus whenever it is longer than the board, playing or paused.
        let board = Rect::from_min_max(pos2(art_r.right() + 8.0, cy - 10.0), pos2(eq_x - 12.0, cy + 10.0));
        let label = if m.artist.is_empty() { m.title.clone() } else { format!("{}  ·  {}", m.title, m.artist) };
        let scrolling = if self.settings.led_title {
            board.width() >= 40.0 && led_board(&p, board, &label, time, c(theme::mix(t.bg, [0, 0, 0], 0.55)), c(t.accent), grow)
        } else {
            plain_title(&p, board, &m.title, &m.artist, c(t.fg), c(t.muted), c(t.surface), grow);
            false
        };
        let tip = format!("{}\n{}{}", m.title, if m.artist.is_empty() { String::new() } else { format!("{}\n", m.artist) }, m.app);
        let r = r.on_hover_text(tip);
        if r.clicked() { self.toggle_popup(Popup::Media, self.along(rect)); }
        if r.middle_clicked() { self.media_toggle(); }
        // Smooth while it plays or the board runs: a frame every 33 ms.
        if (m.playing || scrolling) && self.bar_hide == 0 { ctx.request_repaint_after(Duration::from_millis(33)); }
    }

    /// The player popup, a compact card: the picture and the title, artist and app beside it
    /// (with bars that move while it plays), a thin progress bar between the two times (click or
    /// drag to jump), and previous / play-pause / next underneath.
    fn pop_media(&mut self, ui: &mut egui::Ui) {
        let t = self.theme();
        let ctx = ui.ctx().clone();
        let Some(m) = self.media.lock().ok().and_then(|m| m.clone()) else {
            ui.label(RichText::new("Nothing is playing.").color(c(t.muted)));
            return
        };
        let time = ctx.input(|i| i.time) as f32;
        // Picture and words.
        ui.horizontal(|ui| {
            let (art_r, _) = ui.allocate_exact_size(Vec2::splat(72.0), Sense::hover());
            match self.art_tex(&ctx, &m) {
                Some(tex) => { ui.painter().add(egui::Shape::Rect(egui::epaint::RectShape::filled(art_r, 10.0, Color32::WHITE).with_texture(tex.id(), cover_uv(tex.size())))); }
                None => { ui.painter().rect_filled(art_r, tk::RADIUS_CONTROL, c(t.surface)); glyph::play(ui.painter(), art_r.shrink(20.0), glyph::Play::Note, c(t.accent)); }
            }
            ui.add_space(6.0);
            ui.vertical(|ui| {
                ui.set_width(ui.available_width());
                ui.spacing_mut().item_spacing.y = 2.0;
                ui.add_space(4.0);
                ui.add(egui::Label::new(RichText::new(&m.title).font(crate::fonts::semibold(15.0))).truncate()).on_hover_text(&m.title);
                if !m.artist.is_empty() {
                    ui.add(egui::Label::new(RichText::new(&m.artist).color(c(t.muted)).size(13.0)).truncate()).on_hover_text(&m.artist);
                }
                ui.add_space(5.0);
                ui.horizontal(|ui| {
                    // The app playing it, on a small chip.
                    let gal = ui.painter().layout_no_wrap(m.app.clone(), FontId::proportional(12.0), c(t.muted));
                    let (chip, _) = ui.allocate_exact_size(vec2(gal.size().x + 16.0, 20.0), Sense::hover());
                    ui.painter().rect_filled(chip, 6.0, c(t.surface));
                    ui.painter().rect_stroke(chip, 6.0, hairline(t), egui::StrokeKind::Inside);
                    ui.painter().galley(pos2(chip.left() + 8.0, chip.center().y - gal.size().y / 2.0), gal, c(t.muted));
                    // Little bars that move while it plays.
                    let (r, _) = ui.allocate_exact_size(vec2(16.0, 12.0), Sense::hover());
                    for k in 0..3 {
                        let kf = k as f32;
                        let h = if m.playing { 3.0 + 8.0 * (0.5 + 0.5 * (time * (5.3 + kf * 1.9) + kf * 1.7).sin()) } else { 3.0 };
                        ui.painter().rect_filled(Rect::from_center_size(pos2(r.left() + 3.0 + kf * 5.0, r.center().y), vec2(3.0, h)), 1.5, c(t.accent));
                    }
                });
            });
        });
        ui.add_space(8.0);
        // Times either side of a thin progress bar.
        let end = m.end.as_secs_f32();
        let pos = m.position().as_secs_f32();
        let seekable = m.can_seek && end > 0.0;
        let small = |d: Duration| RichText::new(ronin_core::media::time_label(d)).color(c(t.muted)).size(11.0).monospace();
        let mut frac = self.media_seek.unwrap_or(if end > 0.0 { (pos / end).clamp(0.0, 1.0) } else { 0.0 });
        ui.horizontal(|ui| {
            let shown = if end > 0.0 { Duration::try_from_secs_f32(end * frac).unwrap_or_default() } else { m.position() };
            ui.label(small(shown));
            let right_w = 44.0;
            let (bar, resp) = ui.allocate_exact_size(vec2((ui.available_width() - right_w).max(40.0), 14.0), if seekable { Sense::click_and_drag() } else { Sense::hover() });
            let pointer = resp.interact_pointer_pos().map(|p| ((p.x - bar.left()) / bar.width().max(1.0)).clamp(0.0, 1.0));
            if resp.dragged() { self.media_seek = pointer; frac = pointer.unwrap_or(frac); }
            if (resp.drag_stopped() || resp.clicked()) && seekable {
                if let Some(f) = pointer.or(self.media_seek) {
                    let to = Duration::try_from_secs_f32(end * f).unwrap_or_default();
                    self.media_now(|m| m.position = to);
                    let _ = self.media_tx.send(media::MediaCmd::Seek(to));
                }
                self.media_seek = None;
            }
            let active = resp.hovered() || resp.dragged();
            let track = Rect::from_center_size(bar.center(), vec2(bar.width(), if active { 5.0 } else { 3.0 }));
            ui.painter().rect_filled(track, 3.0, c(t.raised()));
            ui.painter().rect_filled(Rect::from_min_max(track.min, pos2(track.left() + track.width() * frac, track.bottom())), 3.0, c(t.fg));
            if active && seekable { ui.painter().circle_filled(pos2(track.left() + track.width() * frac, track.center().y), 5.5, c(t.fg)); }
            if m.end.is_zero() { ui.label(RichText::new("live").color(c(t.accent)).size(11.0)); } else { ui.label(small(m.end)); }
        });
        ui.add_space(4.0);
        // Previous · play / pause · next, centred.
        let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), 40.0), Sense::hover());
        let cx = row.center().x;
        let button = |ui: &mut egui::Ui, center: egui::Pos2, size: f32, k: glyph::Play, main: bool, on: bool, key: &str| -> bool {
            let r = Rect::from_center_size(center, Vec2::splat(size));
            let resp = ui.interact(r, ui.scope_id().with(key), if on { Sense::click() } else { Sense::hover() });
            if main {
                let grow = if resp.hovered() { 1.5 } else { 0.0 };
                ui.painter().circle_filled(r.center(), size / 2.0 + grow, c(t.fg));
            } else if resp.hovered() && on {
                ui.painter().circle_filled(r.center(), size / 2.0, c(t.surface));
            }
            let ink = if main { c(t.bg) } else if on { c(t.fg) } else { c(t.muted).gamma_multiply(0.5) };
            glyph::play(ui.painter(), r.shrink(size * 0.27), k, ink);
            resp.clicked()
        };
        if button(ui, pos2(cx - 50.0, row.center().y), 30.0, glyph::Play::Prev, false, m.can_prev, "prev") {
            let _ = self.media_tx.send(media::MediaCmd::Prev);
        }
        if button(ui, row.center(), 42.0, if m.playing { glyph::Play::Pause } else { glyph::Play::Start }, true, true, "toggle") { self.media_toggle(); }
        if button(ui, pos2(cx + 50.0, row.center().y), 30.0, glyph::Play::Next, false, m.can_next, "next") {
            let _ = self.media_tx.send(media::MediaCmd::Next);
        }
        // Silky while open and playing: every frame.
        if m.playing { ctx.request_repaint_after(Duration::from_millis(16)); }
    }

    // ───── popups ─────

    fn pop_calendar(&mut self, ui: &mut egui::Ui) {
        use ronin_core::calendar::{grid, shift, weekday, MONTHS, WEEKDAYS};
        let t = self.theme();
        let (ty, tm, td) = sys::today();
        let (_, _, _, h, mi) = sys::local_time();
        ui.label(RichText::new(format!("{h:02}:{mi:02}")).font(crate::fonts::semibold(34.0)));
        ui.label(RichText::new(format!("{}, {} {} {}", WEEKDAYS[weekday(ty, tm, td) as usize], td, MONTHS[(tm as usize + 11) % 12], ty)).color(c(t.muted)));
        ui.add_space(10.0);
        let (y, m) = self.cal;
        ui.horizontal(|ui| {
            ui.label(RichText::new(format!("{} {}", MONTHS[(m as usize + 11) % 12], y)).font(crate::fonts::semibold(15.0)));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.small_button(">").clicked() { self.cal = shift(y, m, 1); }
                if (y, m) != (ty, tm) && ui.small_button("today").clicked() { self.cal = (ty, tm); }
                if ui.small_button("<").clicked() { self.cal = shift(y, m, -1); }
            });
        });
        ui.add_space(6.0);
        let cell = vec2((ui.available_width() / 7.0).floor(), 34.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            for d in ["Su", "Mo", "Tu", "We", "Th", "Fr", "Sa"] {
                let (r, _) = ui.allocate_exact_size(vec2(cell.x, 22.0), Sense::hover());
                ui.painter().text(r.center(), egui::Align2::CENTER_CENTER, d, FontId::proportional(11.5), c(t.muted));
            }
        });
        for week in grid(y, m) {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                for (i, day) in week.iter().enumerate() {
                    let (r, _) = ui.allocate_exact_size(cell, Sense::hover());
                    let Some(d) = day else { continue };
                    let today = (y, m, *d) == (ty, tm, td);
                    if today { ui.painter().circle_filled(r.center(), 14.0, c(t.accent)); }
                    let col = if today { c(t.bg) } else if i == 0 || i == 6 { c(t.muted) } else { c(t.fg) };
                    ui.painter().text(r.center(), egui::Align2::CENTER_CENTER, d.to_string(), FontId::proportional(13.0), col);
                }
            });
        }
    }

    /// A "more in Windows settings" link at the bottom of a popup.
    fn settings_link(&self, ui: &mut egui::Ui, label: &str, page: &str) {
        ui.with_layout(egui::Layout::bottom_up(egui::Align::Min), |ui| {
            if ui.add(egui::Button::new(RichText::new(label).size(12.0).color(c(self.theme().muted))).frame(false)).clicked() { sys::open_settings(page); }
        });
    }

    fn pop_sound(&mut self, ui: &mut egui::Ui) {
        let t = self.theme();
        let s = self.stats.lock().map(|s| s.clone()).unwrap_or_default();
        let Some((v, m)) = s.volume else { ui.label("No sound device found."); return };
        ui.horizontal(|ui| {
            let (r, mute) = ui.allocate_exact_size(Vec2::splat(30.0), Sense::click());
            if mute.hovered() { ui.painter().rect_filled(r, 8.0, c(t.surface)); }
            glyph::volume(ui.painter(), r.shrink(3.0), v, m, c(if m { t.muted } else { t.fg }));
            if mute.clicked() { self.set_mute(!m); }
            ui.label(RichText::new("Sound").font(crate::fonts::semibold(15.0)));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(RichText::new(if m { "muted".to_string() } else { format!("{:.0}%", v * 100.0) }).size(15.0));
            });
        });
        ui.add_space(8.0);
        ui.spacing_mut().slider_width = ui.available_width();
        self.volume_slider(ui, v);
        ui.add_space(6.0);
        let mut mute = m;
        if ui.checkbox(&mut mute, "Mute").changed() { self.set_mute(mute); }
        self.settings_link(ui, "Sound settings", "sound");
    }

    /// Volume and mute, shown at once (the worker thread confirms a moment later).
    fn set_volume(&mut self, v: f32) {
        let v = v.clamp(0.0, 1.0);
        if let Ok(mut s) = self.stats.lock() { s.volume = Some((v, false)); }
        let _ = self.tx.send(worker::Cmd::Volume(v));
    }
    fn set_mute(&mut self, m: bool) {
        if let Ok(mut s) = self.stats.lock() { if let Some((_, mute)) = s.volume.as_mut() { *mute = m; } }
        let _ = self.tx.send(worker::Cmd::Mute(m));
    }
    /// A volume slider that follows the mouse exactly while dragged.
    fn volume_slider(&mut self, ui: &mut egui::Ui, v: f32) -> egui::Response {
        let mut pct = self.vol_drag.unwrap_or((v * 100.0).round());
        let r = ui.add(egui::Slider::new(&mut pct, 0.0..=100.0).show_value(false));
        if r.changed() { self.vol_drag = Some(pct); self.set_volume(pct / 100.0); }
        if !r.dragged() { self.vol_drag = None; }
        r
    }
    /// A brightness slider: follows the mouse, and the screen follows a few times a second.
    fn brightness_slider(&mut self, ui: &mut egui::Ui, br: u8) -> egui::Response {
        let mut v = self.bright_drag.unwrap_or(f32::from(br));
        let r = ui.add(egui::Slider::new(&mut v, 0.0..=100.0).show_value(false));
        if r.changed() { self.bright_drag = Some(v); }
        let send = (r.changed() && (!r.dragged() || self.bright_sent.elapsed() > Duration::from_millis(120))) || r.drag_stopped();
        if send { let _ = self.tx.send(worker::Cmd::Brightness(v.round() as u8)); self.bright_sent = Instant::now(); }
        if !r.dragged() && !r.changed() { self.bright_drag = None; }
        r
    }

    /// Reads the installed apps in the background (again if the list is over a minute old, so new
    /// installs show up).
    fn load_apps(&mut self) {
        if self.all_apps_at.elapsed() < Duration::from_secs(60) { return }
        self.all_apps_at = Instant::now();
        let slot = self.all_apps.clone();
        std::thread::spawn(move || {
            sys::com_init();
            let list = dock::all_apps();
            if let Ok(mut s) = slot.lock() { *s = Some(list); }
        });
    }

    /// A pinned app's name: its real name for installed apps, else from its file name.
    fn app_name(&self, pin: &str) -> String {
        if pins::is_app_id(pin) {
            if let Some(n) = self.all_apps.lock().ok().and_then(|l| l.as_ref().and_then(|l| l.iter().find(|(_, id)| id == pin).map(|(n, _)| n.clone()))) { return n }
        }
        pins::display_name(pin)
    }

    /// Opens an app from the launcher and remembers it for "Most used".
    fn launch_app(&mut self, id: &str) {
        if dock::launch(id) {
            ronin_core::launcher::count_launch(&mut self.settings.launch_counts, id);
            self.save();
        }
        self.close_popup();
    }

    /// A row of big app icons (pinned or most used); returns what was clicked.
    fn icon_row(&mut self, ui: &mut egui::Ui, apps: &[String], can_unpin: bool) -> (Option<String>, Option<String>) {
        let t = self.theme();
        let ctx = ui.ctx().clone();
        let (mut launch, mut unpin) = (None, None);
        ui.horizontal_wrapped(|ui| {
            for p in apps {
                let name = self.app_name(p);
                let (rect, r) = ui.allocate_exact_size(vec2(64.0, 64.0), Sense::click());
                if r.hovered() { ui.painter().rect_filled(rect, 10.0, c(t.surface)); }
                let icon = Rect::from_center_size(rect.center() - vec2(0.0, 8.0), Vec2::splat(30.0));
                match self.icon(&ctx, p) {
                    Some(tex) => { egui::Image::new((tex.id(), Vec2::splat(30.0))).paint_at(ui, icon); }
                    None => { ui.painter().rect_filled(icon, 7.0, c(t.surface)); }
                }
                let short: String = name.chars().take(10).collect();
                ui.painter().text(egui::pos2(rect.center().x, rect.bottom() - 9.0), egui::Align2::CENTER_CENTER, short, FontId::proportional(10.5), c(t.fg));
                if can_unpin {
                    // A small × in the corner unpins (so does a right-click).
                    let x_rect = Rect::from_center_size(rect.right_top() + vec2(-9.0, 9.0), Vec2::splat(16.0));
                    let x = ui.interact(x_rect, ui.scope_id().with("unpin").with(p.as_str()), Sense::click());
                    if r.hovered() || x.hovered() {
                        ui.painter().circle_filled(x_rect.center(), 8.0, if x.hovered() { c(t.accent) } else { c(t.surface) });
                        let k = x_rect.shrink(4.5);
                        let st = Stroke::new(1.4, c(t.fg));
                        ui.painter().line_segment([k.left_top(), k.right_bottom()], st);
                        ui.painter().line_segment([k.right_top(), k.left_bottom()], st);
                    }
                    if x.on_hover_text("Unpin").clicked() || r.secondary_clicked() { unpin = Some(p.clone()); continue }
                }
                if r.on_hover_text(&name).clicked() { launch = Some(p.clone()); }
            }
        });
        (launch, unpin)
    }

    /// The Ronin launcher: pinned and most-used apps, then every app, with search. ↑ ↓ choose,
    /// Enter opens, right-click for pin, hide and show in folder.
    fn pop_launcher(&mut self, ui: &mut egui::Ui) {
        use ronin_core::launcher;
        let t = self.theme();
        let ctx = ui.ctx().clone();
        ui.horizontal(|ui| {
            let (r, _) = ui.allocate_exact_size(Vec2::splat(26.0), Sense::hover());
            glyph::mark(ui.painter(), r, c(t.accent), c(t.fg));
            ui.label(RichText::new("R O N I N").font(crate::fonts::semibold(15.0)));
        });
        ui.add_space(6.0);
        let before = self.search.clone();
        let field = ui.add(egui::TextEdit::singleline(&mut self.search).hint_text("Search apps").desired_width(f32::INFINITY).margin(vec2(10.0, 8.0)));
        if self.popup_at.elapsed() < Duration::from_millis(300) { field.request_focus(); }
        if self.search != before { self.launcher_sel = 0; }
        let (up, down, enter) = ui.input(|i| (i.key_pressed(egui::Key::ArrowUp), i.key_pressed(egui::Key::ArrowDown), i.key_pressed(egui::Key::Enter)));
        ui.add_space(8.0);
        let apps = self.all_apps.lock().ok().and_then(|l| l.clone());
        let mut launch: Option<String> = None;
        let mut pin: Option<String> = None;
        let mut unpin: Option<String> = None;
        let mut hide: Option<(String, bool)> = None;
        let searching = !self.search.trim().is_empty();
        if !searching {
            if !self.settings.pinned.is_empty() {
                section(ui, t, "Pinned");
                let pinned: Vec<String> = self.settings.pinned.iter().take(12).cloned().collect();
                let (l, u) = self.icon_row(ui, &pinned, true);
                launch = launch.or(l); unpin = unpin.or(u);
                ui.add_space(4.0);
            }
            // Most used: apps you open often that are not pinned yet.
            let installed = apps.as_ref().map(|l| l.iter().map(|(_, id)| id.clone()).collect::<Vec<_>>()).unwrap_or_default();
            let used: Vec<String> = launcher::most_used(&self.settings.launch_counts, 24).into_iter()
                .filter(|a| !self.settings.pinned.contains(a) && installed.contains(a) && !self.settings.hidden_apps.contains(a)).take(6).collect();
            if !used.is_empty() {
                section(ui, t, "Most used");
                let (l, _) = self.icon_row(ui, &used, false);
                launch = launch.or(l);
                ui.add_space(4.0);
            }
        }
        let hidden_n = self.settings.hidden_apps.len();
        ui.horizontal(|ui| {
            section(ui, t, if searching { "Results" } else { "All apps" });
            if hidden_n > 0 {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let label = if self.show_hidden { format!("hide {hidden_n} hidden") } else { format!("show {hidden_n} hidden") };
                    if ui.add(egui::Button::new(RichText::new(label).size(11.0).color(c(t.muted))).frame(false)).clicked() { self.show_hidden = !self.show_hidden; }
                });
            }
        });
        match apps {
            None => { ui.label(RichText::new("Reading your apps…").color(c(t.muted))); }
            Some(list) => {
                let mut found: Vec<(u32, &(String, String))> = list.iter()
                    .filter(|(_, id)| self.show_hidden || !self.settings.hidden_apps.contains(id))
                    .filter_map(|a| launcher::rank(&a.0, &self.search).map(|r| (r, a)))
                    .collect();
                if searching { found.sort_by_key(|(r, (n, _))| (*r, n.to_lowercase())); }
                let n = found.len();
                if n > 0 {
                    if down { self.launcher_sel = (self.launcher_sel + 1).min(n - 1); }
                    if up { self.launcher_sel = self.launcher_sel.saturating_sub(1); }
                    self.launcher_sel = self.launcher_sel.min(n - 1);
                    if enter && (searching || self.launcher_sel > 0) { launch = Some(found[self.launcher_sel].1 .1.clone()); }
                }
                let sel = self.launcher_sel;
                let row_h = 30.0;
                let footer = 44.0;
                let mut area = egui::ScrollArea::vertical().max_height((ui.available_height() - footer).max(80.0)).auto_shrink([false, false]);
                // Keep the chosen app in view while ↑ ↓ move through the list.
                if up || down { area = area.vertical_scroll_offset(((sel as f32) - 4.0).max(0.0) * (row_h + ui.spacing().item_spacing.y)); }
                area.show_rows(ui, row_h, n, |ui, range| {
                    for k in range {
                        let (_, (name, id)) = found[k];
                        let is_hidden = self.settings.hidden_apps.contains(id);
                        let (rect, r) = ui.allocate_exact_size(vec2(ui.available_width(), row_h), Sense::click());
                        if k == sel && (searching || up || down || self.launcher_sel > 0) { ui.painter().rect_filled(rect, 8.0, c(t.accent).gamma_multiply(0.22)); }
                        else if r.hovered() { ui.painter().rect_filled(rect, 8.0, c(t.surface)); }
                        let icon = Rect::from_center_size(egui::pos2(rect.left() + 18.0, rect.center().y), Vec2::splat(22.0));
                        if let Some(tex) = self.icon(&ctx, id) { egui::Image::new((tex.id(), Vec2::splat(22.0))).tint(if is_hidden { Color32::from_white_alpha(110) } else { Color32::WHITE }).paint_at(ui, icon); }
                        ui.painter().text(egui::pos2(rect.left() + 38.0, rect.center().y), egui::Align2::LEFT_CENTER, name, FontId::proportional(13.5), if is_hidden { c(t.muted) } else { c(t.fg) });
                        let pinned = self.settings.pinned.iter().any(|p| p == id);
                        // Pin / Unpin button at the end of the row (always shown for pinned apps).
                        let pill = Rect::from_min_max(egui::pos2(rect.right() - 66.0, rect.top() + 4.0), egui::pos2(rect.right() - 4.0, rect.bottom() - 4.0));
                        let b = ui.interact(pill, ui.scope_id().with("pin").with(id.as_str()), Sense::click());
                        if r.hovered() || b.hovered() || pinned {
                            let fill = if b.hovered() { c(t.accent) } else if pinned { c(t.accent).gamma_multiply(0.25) } else { c(t.surface).gamma_multiply(1.6) };
                            ui.painter().rect_filled(pill, 11.0, fill);
                            let ink = if b.hovered() { c(t.bg) } else { c(t.fg) };
                            ui.painter().text(pill.center(), egui::Align2::CENTER_CENTER, if pinned { "Unpin" } else { "Pin" }, FontId::proportional(12.0), ink);
                        }
                        if b.clicked() { if pinned { unpin = Some(id.clone()) } else { pin = Some(id.clone()) } }
                        else if r.clicked() { launch = Some(id.clone()); }
                        // Right-click: everything you can do with the app.
                        r.context_menu(|ui| {
                            if ui.button(if pinned { "Unpin from the bar" } else { "Pin to the bar" }).clicked() {
                                if pinned { unpin = Some(id.clone()) } else { pin = Some(id.clone()) }
                                ui.close();
                            }
                            if ui.button(if is_hidden { "Show in the launcher again" } else { "Hide from the launcher" }).clicked() { hide = Some((id.clone(), !is_hidden)); ui.close(); }
                            if !pins::is_app_id(id) && ui.button("Show in folder").clicked() { dock::show_in_folder(id); ui.close(); }
                        });
                    }
                });
                if n == 0 { ui.label(RichText::new(if searching { "No app matches." } else { "No apps to show." }).color(c(t.muted))); }
            }
        }
        if let Some(p) = pin { self.pin(&p); }
        if let Some(p) = unpin { if let Some(i) = self.settings.pinned.iter().position(|q| *q == p) { self.unpin(i); } }
        if let Some((id, on)) = hide {
            if on { if !self.settings.hidden_apps.contains(&id) { self.settings.hidden_apps.push(id); } } else { self.settings.hidden_apps.retain(|a| *a != id); }
            self.save();
        }
        if let Some(id) = launch { self.launch_app(&id); return }
        ui.with_layout(egui::Layout::bottom_up(egui::Align::Min), |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new("Right-click an app to pin, hide or find it").color(c(t.muted)).size(11.0));
            });
        });
    }

    /// An on/off switch.
    /// An on/off switch whose knob slides and whose track fills with the accent.
    fn switch(&self, ui: &mut egui::Ui, on: bool) -> egui::Response {
        let t = self.theme();
        // A rounded track that fills with the accent, and a white knob that slides across.
        let (r, resp) = ui.allocate_exact_size(vec2(38.0, 22.0), Sense::click());
        let k = theme::ease_out(ui.ctx().animate_bool_with_time(resp.id.with("switch"), on, tk::QUICK));
        let off = c(theme::mix(t.surface, t.fg, if t.dark { 0.16 } else { 0.22 }));
        let track = egui::Color32::from(egui::Rgba::from(off) * (1.0 - k) + egui::Rgba::from(c(t.accent)) * k);
        ui.painter().rect_filled(r, 11.0, track);
        let x = r.left() + 11.0 + (r.width() - 22.0) * k;
        let press = if resp.is_pointer_button_down_on() { 0.88 } else { 1.0 };
        ui.painter().circle_filled(egui::pos2(x, r.center().y + 0.5), 9.0 * press, Color32::from_black_alpha(40));
        ui.painter().circle_filled(egui::pos2(x, r.center().y), 9.0 * press, Color32::WHITE);
        resp
    }

    /// A small "back" arrow at the start of a popup's title row.
    fn back_button(&self, ui: &mut egui::Ui) -> bool {
        let t = self.theme();
        let (r, resp) = ui.allocate_exact_size(Vec2::splat(26.0), Sense::click());
        if resp.hovered() { ui.painter().rect_filled(r, tk::RADIUS_CONTROL, c(t.surface)); }
        glyph::quick(ui.painter(), r.shrink(5.0), glyph::Quick::Back, c(t.fg));
        resp.clicked()
    }

    /// One quick settings tile: a rounded button (lit in the accent colour when on) with its name
    /// underneath. A tile with a page behind it shows an arrow; when it is also a switch, the arrow
    /// is a separate part of the tile. Returns clicks on the tile and on its arrow.
    fn qtile(&self, ui: &mut egui::Ui, g: glyph::Quick, label: &str, on: Option<bool>, more: bool) -> (bool, bool) {
        let t = self.theme();
        let (rect, _) = ui.allocate_exact_size(vec2(TILE_W, 76.0), Sense::hover());
        let bx = Rect::from_min_size(rect.min, vec2(TILE_W, 50.0));
        let lit = on == Some(true);
        let split = more && on.is_some();
        let cut = bx.right() - 34.0;
        let main_r = if split { Rect::from_min_max(bx.min, pos2(cut, bx.bottom())) } else { bx };
        let id = ui.scope_id().with("ronin-tile").with(label);
        let main = ui.interact(main_r, id.with("main"), Sense::click());
        let arrow = split.then(|| ui.interact(Rect::from_min_max(pos2(cut, bx.top()), bx.max), id.with("more"), Sense::click()));
        let p = ui.painter();
        let base = if lit { c(t.accent) } else { c(t.surface) };
        p.rect_filled(bx, tk::RADIUS_CARD, base);
        if !lit { p.rect_stroke(bx, tk::RADIUS_CARD, hairline(t), egui::StrokeKind::Inside); }
        let glow = Color32::from_white_alpha(if t.dark { 14 } else { 36 });
        if main.hovered() { p.rect_filled(main_r, tk::RADIUS_CARD, glow); }
        if let Some(a) = &arrow { if a.hovered() { p.rect_filled(Rect::from_min_max(pos2(cut, bx.top()), bx.max), tk::RADIUS_CARD, glow); } }
        let ink = if lit { c(t.bg) } else { c(t.fg) };
        if split {
            p.line_segment([pos2(cut, bx.top() + 9.0), pos2(cut, bx.bottom() - 9.0)], Stroke::new(1.0, if lit { c(t.bg).gamma_multiply(0.5) } else { c(t.bg) }));
            glyph::quick(p, Rect::from_center_size(main_r.center(), Vec2::splat(20.0)), g, ink);
            glyph::quick(p, Rect::from_center_size(pos2(cut + 17.0, bx.center().y), Vec2::splat(16.0)), glyph::Quick::More, ink);
        } else if more {
            glyph::quick(p, Rect::from_center_size(bx.center() - vec2(8.0, 0.0), Vec2::splat(20.0)), g, ink);
            glyph::quick(p, Rect::from_center_size(pos2(bx.right() - 18.0, bx.center().y), Vec2::splat(14.0)), glyph::Quick::More, ink);
        } else {
            glyph::quick(p, Rect::from_center_size(bx.center(), Vec2::splat(20.0)), g, ink);
        }
        let mut name: String = label.chars().take(17).collect();
        if label.chars().count() > 17 { name.push('…'); }
        p.text(pos2(bx.center().x, bx.bottom() + 14.0), egui::Align2::CENTER_CENTER, name, FontId::proportional(12.0), c(t.fg));
        let main_click = main.on_hover_text(label).clicked();
        (main_click, arrow.map(|a| a.clicked()).unwrap_or(main_click && more && !split))
    }

    /// Ronin's quick settings: Wi-Fi, Bluetooth, airplane mode, night light and more, then
    /// brightness and volume, all without leaving the bar.
    fn pop_quick(&mut self, ui: &mut egui::Ui) {
        match self.quick_view {
            QuickView::Main => self.quick_main(ui),
            QuickView::Night => self.quick_night(ui),
            QuickView::Access => self.quick_access(ui),
            QuickView::Project => self.quick_project(ui),
        }
    }

    fn quick_main(&mut self, ui: &mut egui::Ui) {
        use glyph::Quick as Q;
        let t = self.theme();
        let st = self.net.lock().map(|s| s.clone()).unwrap_or_default();
        let s = self.stats.lock().map(|s| s.clone()).unwrap_or_default();
        let radios_known = st.wifi_on.is_some() || st.bluetooth_on.is_some();
        // (icon, name, on/off if it is a switch, has a page, click, arrow click)
        let mut tiles: Vec<(Q, String, Option<bool>, bool, QAct, QAct)> = vec![
            (Q::Airplane, "Airplane mode".into(), radios_known.then(|| st.airplane()), false, QAct::Airplane, QAct::Airplane),
            (Q::Night, "Night light".into(), Some(self.settings.night_light), true, QAct::Night, QAct::NightPage),
            (Q::Hotspot, "Mobile hotspot".into(), st.hotspot_on, st.hotspot_on.is_some(), if st.hotspot_on.is_some() { QAct::Hotspot } else { QAct::HotspotSettings }, QAct::HotspotSettings),
            (Q::Access, "Accessibility".into(), None, true, QAct::Access, QAct::Access),
            (Q::Project, "Project".into(), None, true, QAct::Project, QAct::Project),
            (Q::Cast, "Cast".into(), None, false, QAct::Cast, QAct::Cast),
        ];
        if sys::has_tool(sys::Tool::Captions) { tiles.push((Q::Captions, "Live captions".into(), None, false, QAct::Captions, QAct::Captions)); }
        tiles.push((Q::Share, "Nearby sharing".into(), None, false, QAct::Nearby, QAct::Nearby));
        tiles.push((Q::Battery, if s.battery.is_some() { "Power & battery".into() } else { "Power".into() }, None, true, QAct::Battery, QAct::Battery));
        tiles.push((Q::Snip, "Screen snip".into(), None, false, QAct::Snip, QAct::Snip));

        ui.horizontal(|ui| {
            let (r, _) = ui.allocate_exact_size(Vec2::splat(22.0), Sense::hover());
            glyph::mark(ui.painter(), r, c(t.accent), c(t.fg));
            ui.label(RichText::new("Quick settings").font(crate::fonts::semibold(15.0)));
        });
        ui.add_space(8.0);
        let mut act: Option<QAct> = None;
        for row in tiles.chunks(3) {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = TILE_GAP;
                for (g, name, on, more, a, b) in row {
                    let (main, arrow) = self.qtile(ui, *g, name, *on, *more);
                    if arrow && *more { act = Some(*b) } else if main { act = Some(*a) }
                }
            });
        }
        if let Some(e) = st.error.as_ref().or(self.quick_note.as_ref()) { ui.label(RichText::new(e).color(c(t.accent)).size(12.0)); }
        ui.add_space(4.0);
        ui.separator();
        ui.add_space(6.0);
        let w = ui.available_width();
        ui.spacing_mut().slider_width = w - 40.0;
        if let Some(br) = s.brightness {
            ui.horizontal(|ui| {
                let (r, _) = ui.allocate_exact_size(Vec2::splat(26.0), Sense::hover());
                glyph::quick(ui.painter(), r.shrink(3.0), Q::Sun, c(t.fg));
                self.brightness_slider(ui, br);
            });
            ui.add_space(4.0);
        }
        if let Some((v, m)) = s.volume {
            ui.horizontal(|ui| {
                let (r, mute) = ui.allocate_exact_size(Vec2::splat(26.0), Sense::click());
                if mute.hovered() { ui.painter().rect_filled(r, tk::RADIUS_CONTROL, c(t.surface)); }
                glyph::volume(ui.painter(), r.shrink(3.0), v, m, c(if m { t.muted } else { t.fg }));
                if mute.on_hover_text(if m { "Sound on" } else { "Mute" }).clicked() { self.set_mute(!m); }
                self.volume_slider(ui, v);
            });
        }
        // Battery on the left, Ronin settings and power on the right.
        ui.with_layout(egui::Layout::bottom_up(egui::Align::Min), |ui| {
            ui.horizontal(|ui| {
                if let Some((b, charging)) = s.battery {
                    let (r, resp) = ui.allocate_exact_size(vec2(80.0, 28.0), Sense::click());
                    if resp.hovered() { ui.painter().rect_filled(r, tk::RADIUS_CONTROL, c(t.surface)); }
                    glyph::battery(ui.painter(), Rect::from_center_size(pos2(r.left() + 16.0, r.center().y), Vec2::splat(22.0)), b, charging, c(t.fg), c(t.accent));
                    ui.painter().text(pos2(r.left() + 32.0, r.center().y), egui::Align2::LEFT_CENTER, format!("{b}%"), FontId::proportional(13.0), c(t.fg));
                    if resp.clicked() { act = Some(QAct::Battery); }
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let (r, pw) = ui.allocate_exact_size(Vec2::splat(28.0), Sense::click());
                    if pw.hovered() { ui.painter().rect_filled(r, tk::RADIUS_CONTROL, c(t.surface)); }
                    glyph::draw(ui.painter(), r.shrink(5.0), Glyph::Power, c(t.accent));
                    if pw.on_hover_text("Power").clicked() { self.confirm = None; self.go(Popup::Power); }
                    let (r, gear) = ui.allocate_exact_size(Vec2::splat(28.0), Sense::click());
                    if gear.hovered() { ui.painter().rect_filled(r, tk::RADIUS_CONTROL, c(t.surface)); }
                    glyph::draw(ui.painter(), r.shrink(5.0), Glyph::Gear, c(t.fg));
                    if gear.on_hover_text("Ronin settings").clicked() { self.open(Tab::Settings); }
                });
            });
        });
        if let Some(a) = act { self.quick_act(a, &st); }
    }

    fn quick_act(&mut self, a: QAct, st: &net::NetState) {
        self.quick_note = None;
        match a {
            QAct::Airplane => {
                let on = !st.airplane();
                if let Ok(mut s) = self.net.lock() {
                    s.hold = Some(Instant::now());
                    if on { s.wifi_on = s.wifi_on.map(|_| false); s.bluetooth_on = s.bluetooth_on.map(|_| false); } else { s.wifi_on = Some(true); }
                }
                let _ = self.net_tx.send(net::NetCmd::Airplane(on));
            }
            QAct::Night => self.set_night(!self.settings.night_light),
            QAct::NightPage => self.quick_view = QuickView::Night,
            QAct::Hotspot => {
                let on = st.hotspot_on != Some(true);
                if let Ok(mut s) = self.net.lock() { s.hotspot_on = Some(on); }
                let _ = self.net_tx.send(net::NetCmd::Hotspot(on));
            }
            QAct::HotspotSettings => sys::open_settings("network-mobilehotspot"),
            QAct::Access => { self.sticky = sys::sticky_keys(); self.quick_view = QuickView::Access; }
            QAct::Project => self.quick_view = QuickView::Project,
            QAct::Cast => { sys::open_uri(sys::Uri::Cast); self.close_popup(); }
            QAct::Captions => { sys::toggle_tool(sys::Tool::Captions); self.close_popup(); }
            QAct::Nearby => sys::open_settings("crossdevice"),
            QAct::Battery => self.go(Popup::Battery),
            QAct::Snip => { self.close_popup(); sys::open_uri(sys::Uri::Snip); }
        }
    }

    fn set_night(&mut self, on: bool) {
        self.settings.night_light = on;
        self.save();
        let _ = self.tx.send(worker::Cmd::Night(if on { self.settings.night_strength } else { 0 }));
    }

    /// The title row of a quick settings page, with a back arrow to the tiles.
    fn quick_header(&mut self, ui: &mut egui::Ui, title: &str) {
        let mut back = false;
        ui.horizontal(|ui| { back = self.back_button(ui); ui.label(RichText::new(title).font(crate::fonts::semibold(15.0))); });
        if back { self.quick_view = QuickView::Main; self.quick_note = None; }
        ui.add_space(10.0);
    }

    /// A row of a settings card: the name (and a quiet line explaining it) on the left, a switch
    /// on the right. Returns whether the switch was clicked.
    fn setting_row(&self, ui: &mut egui::Ui, label: &str, hint: Option<&str>, on: bool) -> bool {
        let t = self.theme();
        let mut clicked = false;
        ui.add_space(11.0);
        ui.horizontal(|ui| {
            let sw = 38.0 + 12.0;
            ui.vertical(|ui| {
                ui.set_width((ui.available_width() - sw).max(60.0));
                ui.spacing_mut().item_spacing.y = 3.0;
                ui.label(RichText::new(label).size(13.5));
                if let Some(h) = hint { ui.label(RichText::new(h).color(c(t.muted)).size(12.0)); }
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| { clicked = self.switch(ui, on).clicked(); });
        });
        ui.add_space(11.0);
        clicked
    }

    /// A segmented control: the choices side by side on a sunken track, the chosen one raised.
    /// Returns the index clicked.
    fn segmented(&self, ui: &mut egui::Ui, choices: &[&str], chosen: usize) -> Option<usize> {
        let t = self.theme();
        let font = FontId::proportional(12.5);
        let gals: Vec<_> = choices.iter().map(|s| ui.painter().layout_no_wrap(s.to_string(), font.clone(), c(t.fg))).collect();
        let pad = 12.0;
        let w: f32 = gals.iter().map(|g| g.size().x + pad * 2.0).sum::<f32>() + 4.0;
        let (track, _) = ui.allocate_exact_size(vec2(w, 28.0), Sense::hover());
        ui.painter().rect_filled(track, tk::RADIUS_CONTROL, c(t.sunken()));
        let mut x = track.left() + 2.0;
        let mut picked = None;
        for (i, g) in gals.into_iter().enumerate() {
            let cell = Rect::from_min_size(pos2(x, track.top() + 2.0), vec2(g.size().x + pad * 2.0, track.height() - 4.0));
            let r = ui.interact(cell, ui.scope_id().with(("seg", choices[0], i)), Sense::click());
            if i == chosen { ui.painter().rect_filled(cell, tk::RADIUS_CONTROL - 2.0, c(t.raised())); }
            else if r.hovered() { ui.painter().rect_filled(cell, tk::RADIUS_CONTROL - 2.0, c(t.surface)); }
            let col = if i == chosen { c(t.fg) } else { c(t.muted) };
            ui.painter().galley(pos2(cell.center().x - g.size().x / 2.0, cell.center().y - g.size().y / 2.0), g, col);
            if r.clicked() { picked = Some(i); }
            x = cell.right();
        }
        picked
    }

    /// A row with a name on the left and a switch on the right.
    fn switch_row(&self, ui: &mut egui::Ui, label: &str, on: bool) -> bool {
        let mut clicked = false;
        ui.horizontal(|ui| {
            ui.label(RichText::new(label).size(14.0));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| { clicked = self.switch(ui, on).clicked(); });
        });
        ui.add_space(6.0);
        clicked
    }

    fn quick_night(&mut self, ui: &mut egui::Ui) {
        let t = self.theme();
        self.quick_header(ui, "Night light");
        ui.label(RichText::new("Warmer colours that are easier on the eyes at night.").color(c(t.muted)));
        ui.add_space(10.0);
        if self.switch_row(ui, "Night light", self.settings.night_light) { self.set_night(!self.settings.night_light); }
        ui.label(RichText::new("Strength").size(14.0));
        let mut v = f32::from(self.settings.night_strength);
        ui.spacing_mut().slider_width = ui.available_width();
        let r = ui.add(egui::Slider::new(&mut v, 10.0..=100.0).show_value(false));
        if r.changed() {
            self.settings.night_strength = v.round() as u8;
            if self.settings.night_light { let _ = self.tx.send(worker::Cmd::Night(self.settings.night_strength)); }
        }
        if r.drag_stopped() || (r.changed() && !r.dragged()) { self.save(); }
        ui.horizontal(|ui| {
            ui.label(RichText::new("cooler").color(c(t.muted)).size(11.0));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| { ui.label(RichText::new("warmer").color(c(t.muted)).size(11.0)); });
        });
    }

    fn quick_access(&mut self, ui: &mut egui::Ui) {
        let t = self.theme();
        self.quick_header(ui, "Accessibility");
        if sys::has_tool(sys::Tool::Magnifier) && self.switch_row(ui, "Magnifier", sys::tool_running(sys::Tool::Magnifier)) { sys::toggle_tool(sys::Tool::Magnifier); }
        if sys::has_tool(sys::Tool::Keyboard) && self.switch_row(ui, "On-screen keyboard", sys::tool_running(sys::Tool::Keyboard)) { sys::toggle_tool(sys::Tool::Keyboard); }
        if self.switch_row(ui, "Sticky keys", self.sticky) { sys::set_sticky_keys(!self.sticky); self.sticky = sys::sticky_keys(); }
        for (tool, name) in [(sys::Tool::Narrator, "Narrator"), (sys::Tool::Captions, "Live captions")] {
            if !sys::has_tool(tool) { continue }
            ui.horizontal(|ui| {
                ui.label(RichText::new(name).size(14.0));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| { if ui.small_button("start").clicked() { sys::toggle_tool(tool); } });
            });
            ui.add_space(6.0);
        }
        ui.label(RichText::new("Narrator stops with Ctrl + Windows + Enter.").color(c(t.muted)).size(11.0));
        self.settings_link(ui, "Accessibility settings", "easeofaccess");
    }

    fn quick_project(&mut self, ui: &mut egui::Ui) {
        let t = self.theme();
        self.quick_header(ui, "Project");
        ui.label(RichText::new("How to use a second screen.").color(c(t.muted)));
        ui.add_space(8.0);
        let w = ui.available_width();
        for (label, mode) in [("PC screen only", sys::Screens::PcOnly), ("Duplicate", sys::Screens::Duplicate), ("Extend", sys::Screens::Extend), ("Second screen only", sys::Screens::SecondOnly)] {
            if ui.add_sized([w, 38.0], egui::Button::new(RichText::new(label).size(14.0))).clicked() {
                self.quick_note = Some(if sys::set_screens(mode) { format!("{label}: done") } else { "Windows could not switch. Is a second screen connected?".into() });
            }
        }
        if let Some(n) = &self.quick_note { ui.add_space(6.0); ui.label(RichText::new(n).color(c(t.accent)).size(12.0)); }
    }

    /// Switches Wi-Fi or Bluetooth, showing the new state at once.
    fn radio(&mut self, bluetooth: bool, on: bool) {
        if let Ok(mut s) = self.net.lock() { s.hold = Some(Instant::now()); if bluetooth { s.bluetooth_on = Some(on) } else { s.wifi_on = Some(on) } }
        if bluetooth && !on { let _ = self.bt_tx.send(bt::BtCmd::StopScan); }
        let _ = self.net_tx.send(net::NetCmd::Radio { bluetooth, on });
    }

    fn pop_network(&mut self, ui: &mut egui::Ui) {
        let t = self.theme();
        let wifi_off = self.net.lock().map(|s| s.wifi_on == Some(false)).unwrap_or(false);
        if self.net_scan_at.elapsed() > Duration::from_secs(10) && !wifi_off {
            let _ = self.net_tx.send(net::NetCmd::Scan);
            self.net_scan_at = Instant::now();
        }
        let st = self.net.lock().map(|s| s.clone()).unwrap_or_default();
        let online = self.stats.lock().map(|s| s.online).unwrap_or(false);
        let mut back = false;
        ui.horizontal(|ui| {
            if self.from_quick { back = self.back_button(ui); }
            ui.label(RichText::new("Wi-Fi").font(crate::fonts::semibold(15.0)));
            if st.scanning && st.networks.len() < 2 && st.wifi_on != Some(false) { ui.label(RichText::new("searching…").color(c(t.muted)).size(12.0)); }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if let Some(on) = st.wifi_on {
                    if self.switch(ui, on).clicked() { self.radio(false, !on); }
                }
            });
        });
        if back { self.popup = Some(Popup::Quick); return }
        if st.no_wifi {
            ui.label(RichText::new(if online { "No Wi-Fi here; connected by cable." } else { "No Wi-Fi adapter, and not connected." }).color(c(t.muted)));
        }
        if let Some(b) = &st.busy { ui.label(RichText::new(b).color(c(t.muted)).size(12.0)); }
        if let Some(e) = &st.error { ui.label(RichText::new(e).color(c(t.accent)).size(12.0)); }
        ui.add_space(4.0);
        let mut action: Option<net::NetCmd> = None;
        let mut open_join: Option<String> = None;
        egui::ScrollArea::vertical().max_height(340.0).auto_shrink([false, true]).show(ui, |ui| {
            if st.wifi_on == Some(false) { ui.label(RichText::new("Wi-Fi is off.").color(c(t.muted))); return }
            for n in &st.networks {
                ui.horizontal(|ui| {
                    // Signal bars.
                    let (r, _) = ui.allocate_exact_size(vec2(18.0, 16.0), Sense::hover());
                    let lit = ronin_core::wifi::bars(n.quality);
                    for i in 0..4u8 {
                        let h = 4.0 + f32::from(i) * 3.5;
                        let bar = Rect::from_min_size(egui::pos2(r.left() + f32::from(i) * 4.5, r.bottom() - h), vec2(3.0, h));
                        ui.painter().rect_filled(bar, 1.0, if i < lit.max(1) { c(t.fg) } else { c(t.surface) });
                    }
                    let name = RichText::new(&n.ssid).font(crate::fonts::semibold(14.0));
                    ui.label(if n.connected { name.color(c(t.accent)) } else { name });
                    if n.security != ronin_core::wifi::Security::Open { ui.label(RichText::new("secured").color(c(t.muted)).size(11.0)); }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if n.connected {
                            if ui.small_button("disconnect").clicked() { action = Some(net::NetCmd::Disconnect); }
                        } else if n.security == ronin_core::wifi::Security::Other && !n.known {
                            if ui.small_button("in Windows").clicked() { sys::open_settings("network-wifi"); }
                        } else if ui.small_button("connect").clicked() {
                            if n.known || n.security == ronin_core::wifi::Security::Open {
                                action = Some(net::NetCmd::Connect { ssid: n.ssid.clone(), password: String::new() });
                            } else {
                                open_join = Some(n.ssid.clone());
                            }
                        }
                    });
                });
                // Password box under a new secured network.
                if self.joining.as_ref().map(|(s, _)| s == &n.ssid).unwrap_or(false) {
                    let mut go = false;
                    ui.horizontal(|ui| {
                        if let Some((_, pw)) = self.joining.as_mut() {
                            let r = ui.add(egui::TextEdit::singleline(pw).password(true).hint_text("Password").desired_width(200.0));
                            r.request_focus();
                            go = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                        }
                        if ui.small_button("join").clicked() { go = true; }
                        if ui.small_button("cancel").clicked() { self.joining = None; }
                    });
                    if go {
                        if let Some((ssid, pw)) = self.joining.take() {
                            if ronin_core::wifi::valid_password(n.security, &pw) { action = Some(net::NetCmd::Connect { ssid, password: pw }); }
                            else { self.joining = Some((ssid, pw)); }
                        }
                    }
                }
                ui.add_space(2.0);
            }
            if st.networks.is_empty() && !st.no_wifi { ui.label(RichText::new("Looking for networks…").color(c(t.muted))); }
        });
        if let Some(ssid) = open_join { self.joining = Some((ssid, String::new())); }
        if let Some(a) = action { let _ = self.net_tx.send(a); }
        self.settings_link(ui, "Network settings", "network-status");
    }

    /// Ronin's Bluetooth popup, laid out like the Wi-Fi one: on/off, your devices with connect /
    /// disconnect, and a search for new ones to pair.
    fn pop_bluetooth(&mut self, ui: &mut egui::Ui) {
        let t = self.theme();
        let radio = self.net.lock().map(|s| s.bluetooth_on).unwrap_or(None);
        let st = self.bt.lock().map(|s| s.clone()).unwrap_or_default();
        ui.horizontal(|ui| {
            ui.label(RichText::new("Bluetooth").font(crate::fonts::semibold(15.0)));
            if st.scanning && radio == Some(true) { ui.label(RichText::new("searching…").color(c(t.muted)).size(12.0)); }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if let Some(on) = radio { if self.switch(ui, on).clicked() { self.radio(true, !on); } }
            });
        });
        if let Some(b) = &st.busy { ui.label(RichText::new(b).color(c(t.muted)).size(12.0)); }
        if let Some(e) = &st.error { ui.label(RichText::new(e).color(c(t.accent)).size(12.0)); }
        ui.add_space(4.0);
        let mut cmd: Option<bt::BtCmd> = None;
        match radio {
            None => { ui.label(RichText::new("This PC has no Bluetooth.").color(c(t.muted))); }
            Some(false) => { ui.label(RichText::new("Bluetooth is off.").color(c(t.muted))); }
            Some(true) => {
                egui::ScrollArea::vertical().max_height(330.0).auto_shrink([false, true]).show(ui, |ui| {
                    section(ui, t, "Your devices");
                    match &st.paired {
                        None => { ui.label(RichText::new("Reading your devices…").color(c(t.muted))); }
                        Some(l) if l.is_empty() => { ui.label(RichText::new("No devices paired yet. Search below to add one.").color(c(t.muted))); }
                        Some(l) => for d in l {
                            ui.horizontal(|ui| {
                                let (r, _) = ui.allocate_exact_size(vec2(18.0, 18.0), Sense::hover());
                                glyph::quick(ui.painter(), r, glyph::Quick::Bluetooth, if d.connected { c(t.accent) } else { c(t.muted) });
                                let name = RichText::new(&d.name).font(crate::fonts::semibold(14.0));
                                ui.label(if d.connected { name.color(c(t.accent)) } else { name });
                                if d.connected { ui.label(RichText::new("connected").color(c(t.muted)).size(11.0)); }
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    if ui.add(egui::Button::new(RichText::new("forget").size(11.0).color(c(t.muted))).frame(false)).on_hover_text("Remove this device from the PC").clicked() { cmd = Some(bt::BtCmd::Forget(d.id.clone())); }
                                    match (&d.addr, d.audio, d.connected) {
                                        (Some(a), true, true) => if ui.small_button("disconnect").clicked() { cmd = Some(bt::BtCmd::Disconnect(a.clone())); },
                                        (Some(a), true, false) => if ui.small_button("connect").clicked() { cmd = Some(bt::BtCmd::Connect(a.clone())); },
                                        // Mice, keyboards and phones connect by themselves when they are switched on.
                                        _ => if !d.connected { ui.label(RichText::new("turn it on to connect").color(c(t.muted)).size(11.0)); },
                                    }
                                });
                            });
                            ui.add_space(2.0);
                        },
                    }
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        section(ui, t, "New devices");
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.add_enabled(!st.scanning, egui::Button::new(if st.nearby.is_some() { "search again" } else { "search" }).small()).clicked() { cmd = Some(bt::BtCmd::Scan); }
                        });
                    });
                    match &st.nearby {
                        None if !st.scanning => { ui.label(RichText::new("Put your device in pairing mode, then search.").color(c(t.muted)).size(12.0)); }
                        None => { ui.label(RichText::new("Looking for devices nearby…").color(c(t.muted)).size(12.0)); }
                        Some(l) if l.is_empty() && !st.scanning => { ui.label(RichText::new("Nothing found. Is the device in pairing mode?").color(c(t.muted)).size(12.0)); }
                        Some(l) => for d in l {
                            ui.horizontal(|ui| {
                                let (r, _) = ui.allocate_exact_size(vec2(18.0, 18.0), Sense::hover());
                                glyph::quick(ui.painter(), r, glyph::Quick::Bluetooth, c(t.muted));
                                ui.label(&d.name);
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    if ui.small_button("pair").clicked() { cmd = Some(bt::BtCmd::Pair(d.id.clone())); }
                                });
                            });
                        },
                    }
                });
            }
        }
        if let Some(c) = cmd {
            // Shown at once; the device confirms a moment later.
            if let Ok(mut s) = self.bt.lock() {
                match &c {
                    bt::BtCmd::Connect(a) | bt::BtCmd::Disconnect(a) => {
                        let on = matches!(c, bt::BtCmd::Connect(_));
                        s.busy = Some(if on { "Connecting…".into() } else { "Disconnecting…".into() });
                        s.error = None;
                        if let Some(d) = s.paired.as_mut().and_then(|l| l.iter_mut().find(|d| d.addr.as_deref() == Some(a.as_str()))) { d.connected = on; }
                    }
                    bt::BtCmd::Scan => s.scanning = true,
                    _ => {}
                }
            }
            let _ = self.bt_tx.send(c);
        }
        self.settings_link(ui, "Bluetooth settings", "bluetooth");
    }

    fn pop_battery(&mut self, ui: &mut egui::Ui) {
        let t = self.theme();
        let s = self.stats.lock().map(|s| s.clone()).unwrap_or_default();
        if self.from_quick {
            let mut back = false;
            ui.horizontal(|ui| { back = self.back_button(ui); ui.label(RichText::new("Power & battery").font(crate::fonts::semibold(15.0))); });
            if back { self.popup = Some(Popup::Quick); return }
            ui.add_space(6.0);
        }
        if let Some((b, charging)) = s.battery {
            ui.horizontal(|ui| {
                let (r, _) = ui.allocate_exact_size(vec2(44.0, 30.0), Sense::hover());
                glyph::battery(ui.painter(), r, b, charging, c(t.fg), c(t.accent));
                ui.label(RichText::new(format!("{b}%")).font(crate::fonts::semibold(30.0)));
            });
            let status = match (charging, s.battery_left) {
                (true, _) if b >= 100 => "Plugged in, fully charged".to_string(),
                (true, _) => "Charging".to_string(),
                (false, Some(m)) if m >= 60 => format!("On battery · about {} h {} min left", m / 60, m % 60),
                (false, Some(m)) => format!("On battery · about {m} min left"),
                (false, None) => "On battery".to_string(),
            };
            ui.label(RichText::new(status).color(c(t.muted)));
            if s.saver { ui.label(RichText::new("Battery saver is on").color(c(t.accent)).size(12.0)); }
        } else {
            ui.label(RichText::new("No battery: this PC runs on mains power.").color(c(t.muted)));
        }
        ui.add_space(12.0);
        match s.brightness {
            Some(br) => {
                ui.label(RichText::new(format!("Screen brightness  {:.0}%", self.bright_drag.unwrap_or(f32::from(br)))).font(crate::fonts::semibold(14.0)));
                ui.spacing_mut().slider_width = ui.available_width();
                self.brightness_slider(ui, br);
            }
            None => { ui.label(RichText::new("Brightness of this screen is set on the monitor itself.").color(c(t.muted)).size(12.0)); }
        }
        self.settings_link(ui, "Power & battery settings", "batterysaver");
    }

    /// An app's icon in the notification centre, uploaded once (again only if it changes).
    fn note_icon(&mut self, ctx: &egui::Context, key: &str, art: Option<&media::Art>) -> Option<egui::TextureHandle> {
        let art = art?;
        let ptr = Arc::as_ptr(art) as usize;
        if let Some((p, tex)) = self.note_tex.get(key) { if *p == ptr { return Some(tex.clone()) } }
        let tex = ctx.load_texture(format!("ronin-note-{key}"), egui::ColorImage::from_rgba_unmultiplied([art.0, art.1], &art.2), egui::TextureOptions::LINEAR);
        self.note_tex.insert(key.to_string(), (ptr, tex.clone()));
        Some(tex)
    }

    /// The notification centre: Windows' notifications, grouped by app, newest first. Click one to
    /// open its app; × dismisses it (from Windows too).
    fn pop_notes(&mut self, ui: &mut egui::Ui) {
        use ronin_core::notify as n;
        let t = self.theme();
        let st = self.notes.lock().map(|s| s.clone()).unwrap_or_default();
        // Everything shown while the centre is open counts as seen.
        self.notes_seen.extend(st.notes.iter().map(|n| n.id));
        ui.horizontal(|ui| {
            ui.label(RichText::new("Notifications").font(crate::fonts::semibold(15.0)));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if !st.notes.is_empty() && ui.add(egui::Button::new(RichText::new("Clear all").size(12.0)).small()).clicked() {
                    let _ = self.notes_tx.send(notify::NoteCmd::ClearAll);
                    if let Ok(mut s) = self.notes.lock() { s.notes.clear(); }
                }
            });
        });
        ui.add_space(6.0);
        let muted = |text: &str| RichText::new(text.to_string()).color(c(t.muted)).size(12.5);
        match st.access {
            notify::Access::Checking => { ui.label(muted("Reading your notifications…")); return }
            notify::Access::Ask => {
                ui.label(muted("Ronin Bar can show the notifications Windows keeps (Discord, Mail, Teams, your browser…) here. Windows asks you once."));
                ui.add_space(6.0);
                if ui.button("Allow").clicked() { let _ = self.notes_tx.send(notify::NoteCmd::AskAccess); }
                self.settings_link(ui, "Notification privacy settings", "privacy-notifications");
                return
            }
            notify::Access::Denied => {
                ui.label(muted("Notification access is turned off. Turn on \"Notification access\" for apps in Windows Settings, then open this again."));
                ui.add_space(6.0);
                if ui.button("Open privacy settings").clicked() { sys::open_settings("privacy-notifications"); }
                return
            }
            notify::Access::Unavailable => {
                ui.label(muted("This version of Windows doesn't let desktop apps read notifications."));
                return
            }
            notify::Access::Allowed => {}
        }
        if st.notes.is_empty() {
            ui.add_space(40.0);
            ui.vertical_centered(|ui| {
                let (r, _) = ui.allocate_exact_size(Vec2::splat(34.0), Sense::hover());
                glyph::draw(ui.painter(), r, Glyph::Bell, c(t.muted));
                ui.add_space(6.0);
                ui.label(muted("No new notifications"));
            });
            return
        }
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
        let ctx = ui.ctx().clone();
        let mut dismiss: Vec<u32> = Vec::new();
        let mut clear: Option<Vec<u32>> = None;
        let mut open: Option<(String, u32)> = None;
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            for (key, list) in n::by_app(&st.notes) {
                let tex = self.note_icon(&ctx, &key, st.icons.get(&key));
                // The app: its icon, its name and × to clear all of its notifications.
                ui.horizontal(|ui| {
                    let (r, _) = ui.allocate_exact_size(Vec2::splat(18.0), Sense::hover());
                    match &tex {
                        Some(tex) => { ui.painter().image(tex.id(), r, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE); }
                        None => glyph::draw(ui.painter(), r, Glyph::Apps, c(t.muted)),
                    }
                    ui.label(RichText::new(&list[0].app).font(crate::fonts::semibold(12.5)).color(c(t.muted)));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.add(egui::Button::new(RichText::new("×").size(14.0).color(c(t.muted))).frame(false)).on_hover_text("Clear this app's notifications").clicked() {
                            clear = Some(list.iter().map(|n| n.id).collect());
                        }
                    });
                });
                for note in &list {
                    // One card: title and time on top, the message below.
                    let card = egui::Frame::new().fill(c(t.surface)).stroke(hairline(t)).corner_radius(tk::RADIUS_CARD).inner_margin(egui::Margin::symmetric(12, 8)).show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        // The time first (from the right, leaving room for ×), then the title in what is left.
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.add_space(18.0);
                            ui.label(RichText::new(n::ago(now, note.at)).size(11.0).color(c(t.muted)));
                            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                                ui.add(egui::Label::new(RichText::new(&note.title).font(crate::fonts::semibold(13.0)).color(c(t.fg))).truncate());
                            });
                        });
                        if !note.body.is_empty() {
                            ui.add(egui::Label::new(RichText::new(&note.body).size(12.0).color(c(t.muted))).wrap());
                        }
                    }).response;
                    let r = ui.interact(card.rect, ui.scope_id().with(("note", note.id)), Sense::click());
                    if r.hovered() { ui.painter().rect_stroke(card.rect, tk::RADIUS_CARD, Stroke::new(1.0, c(t.fg).gamma_multiply(0.2)), egui::StrokeKind::Inside); }
                    if r.clicked() && !note.app_id.is_empty() { open = Some((note.app_id.clone(), note.id)); }
                    // × in the card's corner, above the click area.
                    let x = Rect::from_min_size(pos2(card.rect.right() - 24.0, card.rect.top() + 4.0), Vec2::splat(20.0));
                    if ui.put(x, egui::Button::new(RichText::new("×").size(13.0).color(c(t.muted))).frame(false)).on_hover_text("Dismiss").clicked() { dismiss.push(note.id); }
                    ui.add_space(4.0);
                }
                ui.add_space(8.0);
            }
        });
        // Shown gone at once; the thread removes them from Windows a moment later.
        let mut gone: Vec<u32> = dismiss.clone();
        if let Some(ids) = clear { gone.extend(&ids); let _ = self.notes_tx.send(notify::NoteCmd::Clear(ids)); }
        for id in dismiss { let _ = self.notes_tx.send(notify::NoteCmd::Dismiss(id)); }
        if let Some((app_id, id)) = open {
            gone.push(id);
            let _ = self.notes_tx.send(notify::NoteCmd::Dismiss(id));
            self.launch_app(&format!("{}{}", ronin_core::dock::APP_PREFIX, app_id));
        }
        if !gone.is_empty() { if let Ok(mut s) = self.notes.lock() { s.notes.retain(|n| !gone.contains(&n.id)); } }
    }

    fn pop_power(&mut self, ui: &mut egui::Ui) {
        ui.label(RichText::new("Power").font(crate::fonts::semibold(15.0)));
        ui.add_space(8.0);
        let w = ui.available_width();
        let big = |ui: &mut egui::Ui, label: &str| ui.add_sized([w, 32.0], egui::Button::new(RichText::new(label).size(14.0)));
        if big(ui, "Lock").clicked() { let _ = self.tx.send(worker::Cmd::Lock); self.close_popup(); }
        for (label, what) in [("Sleep", Confirm::Sleep), ("Sign out", Confirm::SignOut), ("Restart", Confirm::Restart), ("Shut down", Confirm::ShutDown)] {
            if big(ui, label).clicked() { self.confirm = Some(what); }
        }
        self.confirm_row(ui);
    }

    // ───── the control panel ─────

    fn panel(&mut self, ui: &mut egui::Ui) {
        let t = self.theme();
        ui.horizontal(|ui| {
            let (r, _) = ui.allocate_exact_size(Vec2::splat(26.0), Sense::hover());
            glyph::mark(ui.painter(), r, c(t.accent), c(t.fg));
            ui.label(RichText::new("R O N I N").font(crate::fonts::semibold(15.0)));
            ui.label(RichText::new(format!("v{}", env!("CARGO_PKG_VERSION"))).color(c(t.muted)).size(11.0));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                // Drawn, not a font character, so it shows on every PC.
                let (r, resp) = ui.allocate_exact_size(Vec2::splat(26.0), Sense::click());
                if resp.hovered() { ui.painter().rect_filled(r, tk::RADIUS_CONTROL, c(t.surface)); }
                let k = r.shrink(8.0);
                let st = Stroke::new(1.6, c(t.fg));
                ui.painter().line_segment([k.left_top(), k.right_bottom()], st);
                ui.painter().line_segment([k.right_top(), k.left_bottom()], st);
                if resp.clicked() { self.panel = false; }
            });
        });
        // Each page has its own button on the bar (picture, half circle, gear), so the panel shows
        // just that page, with its name, instead of a row of tabs repeating those buttons.
        ui.add_space(6.0);
        let title = match self.tab { Tab::Wallpapers => "Wallpapers", Tab::Themes => "Themes", Tab::Settings => "Settings" };
        ui.label(RichText::new(title).font(crate::fonts::semibold(20.0)).color(c(t.fg)));
        ui.add_space(10.0);
        match self.tab {
            Tab::Wallpapers => self.tab_wallpapers(ui),
            Tab::Themes => self.tab_themes(ui),
            Tab::Settings => egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                section(ui, t, "Bar");
                ui.add_space(4.0);
                group(ui, t, |ui| {
                    ui.add_space(9.0);
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Position").size(13.5));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            // The track is one block, so it still reads left to right here.
                            let names: Vec<&str> = EDGES.iter().map(|e| e.name()).collect();
                            let chosen = EDGES.iter().position(|e| *e == self.edge()).unwrap_or(0);
                            if let Some(i) = self.segmented(ui, &names, chosen) { self.set_edge(EDGES[i]); }
                        });
                    });
                    ui.add_space(9.0);
                    group_rule(ui, t);
                    if self.setting_row(ui, "Replace the Windows taskbar", Some("Hidden while Ronin Bar runs; it comes back when you quit or uninstall."), self.settings.hide_taskbar) {
                        let on = !self.settings.hide_taskbar;
                        self.settings.hide_taskbar = on;
                        self.save();
                        if on { self.hide_taskbar(); } else { self.show_taskbar(); }
                    }
                    group_rule(ui, t);
                    if self.setting_row(ui, "Hide when a window needs the space", Some("Steps aside for maximised windows, fullscreen videos and games, so it never covers their buttons."), self.settings.auto_hide) {
                        let on = !self.settings.auto_hide;
                        self.set_auto_hide(on);
                    }
                    if self.settings.auto_hide {
                        group_rule(ui, t);
                        if self.setting_row(ui, "Bring it back at the screen edge", Some("Over a maximised window, hold the mouse still at the edge for a second."), self.settings.reveal_at_edge) {
                            self.settings.reveal_at_edge = !self.settings.reveal_at_edge;
                            self.save();
                        }
                    }
                    group_rule(ui, t);
                    if self.setting_row(ui, "Scrolling LED title", Some("Show what is playing on the LED strip instead of as plain text."), self.settings.led_title) {
                        self.settings.led_title = !self.settings.led_title;
                        self.save();
                    }
                });
                ui.add_space(16.0);
                section(ui, t, "General");
                ui.add_space(4.0);
                group(ui, t, |ui| {
                    if self.setting_row(ui, "Start with Windows", None, self.settings.start_with_windows) {
                        let on = !self.settings.start_with_windows;
                        self.settings.start_with_windows = on;
                        install::set_start_with_windows(on);
                        self.save();
                    }
                    group_rule(ui, t);
                    if self.setting_row(ui, "Frosted glass", Some("Windows 11 blurs your wallpaper behind popups and this panel. Takes effect at the next start."), self.settings.glass) {
                        self.settings.glass = !self.settings.glass;
                        self.save();
                    }
                });
                ui.add_space(16.0);
                section(ui, t, "Updates");
                ui.add_space(4.0);
                group(ui, t, |ui| {
                    ui.add_space(10.0);
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(format!("Ronin Bar {}", env!("CARGO_PKG_VERSION"))).size(13.5));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.button("Check for updates").clicked() { self.upd_at = Instant::now(); update::check(self.upd.clone(), self.ctx.clone()); }
                        });
                    });
                    self.update_status(ui);
                    ui.add_space(10.0);
                    group_rule(ui, t);
                    if self.setting_row(ui, "Tell me when a new version is out", None, self.settings.update_popup) {
                        self.settings.update_popup = !self.settings.update_popup;
                        self.save();
                    }
                    group_rule(ui, t);
                    if self.setting_row(ui, "Install new versions by themselves", None, self.settings.auto_update) {
                        self.settings.auto_update = !self.settings.auto_update;
                        self.save();
                    }
                });
                ui.add_space(10.0);
                ui.label(RichText::new(format!("Installed in {}", install::install_dir().display())).color(c(t.muted)).size(12.0));
                ui.add_space(12.0);
                ui.horizontal(|ui| {
                    if ui.button("Quit the bar").clicked() { self.quit(); }
                    if ui.button("Uninstall Ronin Bar…").clicked() { self.confirm = Some(Confirm::Uninstall); }
                });
                self.confirm_row(ui);
            }).inner,
        }
    }

    fn tab_themes(&mut self, ui: &mut egui::Ui) {
        let t = self.theme();
        ui.label(RichText::new("Colours the bar, sets Windows' dark or light mode and accent colour. A built-in wallpaper changes with it.").color(c(t.muted)).size(12.0));
        ui.add_space(6.0);
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        for th in THEMES.iter() {
            let selected = th.id == t.id;
            let frame = egui::Frame::new().fill(c(th.bg)).corner_radius(12.0).inner_margin(egui::Margin::symmetric(14, 12))
                .stroke(Stroke::new(if selected { 2.0 } else { 1.0 }, if selected { c(th.accent) } else { c(th.surface) }));
            let r = frame.show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    let (mr, _) = ui.allocate_exact_size(Vec2::splat(24.0), Sense::hover());
                    glyph::mark(ui.painter(), mr, c(th.accent), c(th.fg));
                    ui.label(RichText::new(th.name).color(c(th.fg)).font(crate::fonts::semibold(14.0)));
                    ui.label(RichText::new(if th.dark { "dark" } else { "light" }).color(c(th.muted)).size(12.0));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        for col in [th.accent, th.muted, th.fg, th.surface] {
                            let (rect, _) = ui.allocate_exact_size(Vec2::splat(14.0), Sense::hover());
                            ui.painter().circle_filled(rect.center(), 6.0, c(col));
                        }
                    });
                });
            }).response.interact(Sense::click());
            if r.clicked() { self.set_theme(th); }
            ui.add_space(4.0);
        }
        });
    }

    fn confirm_row(&mut self, ui: &mut egui::Ui) {
        let Some(what) = self.confirm else { return };
        let q = match what {
            Confirm::Sleep => "Put the PC to sleep now?",
            Confirm::SignOut => "Sign out of Windows now?",
            Confirm::Restart => "Restart the PC now?",
            Confirm::ShutDown => "Shut down the PC now?",
            Confirm::Uninstall => "Remove Ronin Bar and its wallpapers, bring the taskbar back, and put your old wallpaper and colours back?",
        };
        ui.add_space(8.0);
        let t = self.theme();
        let row = egui::Frame::new().stroke(Stroke::new(1.0, c(t.accent))).corner_radius(10.0).inner_margin(egui::Margin::same(10)).show(ui, |ui| {
        ui.label(RichText::new(q).font(crate::fonts::semibold(14.0)));
        ui.horizontal(|ui| {
            if ui.button("Yes").clicked() {
                self.confirm = None;
                match what {
                    Confirm::Sleep => { let _ = self.tx.send(worker::Cmd::Sleep); }
                    Confirm::SignOut => { let _ = self.tx.send(worker::Cmd::SignOut); }
                    Confirm::Restart => { let _ = self.tx.send(worker::Cmd::Restart); }
                    Confirm::ShutDown => { let _ = self.tx.send(worker::Cmd::ShutDown); }
                    Confirm::Uninstall => {
                        self.release();
                        install::uninstall(&self.settings);
                        install::remove_folder_after_exit();
                        // Not `quit`: settings must not be written back into the folder being removed.
                        std::process::exit(0);
                    }
                }
            }
            if ui.button("No").clicked() { self.confirm = None; }
        });
        });
        // The question sits under the button that asked it, which can be below the bottom of a
        // scrolled page (Uninstall is the last thing in Settings): bring it into view once.
        if self.confirm_shown != Some(what) { row.response.scroll_to_me(Some(egui::Align::Center)); }
        self.confirm_shown = self.confirm;
    }

    fn tab_wallpapers(&mut self, ui: &mut egui::Ui) {
        let t = self.theme();
        let p = self.progress.lock().map(|p| p.clone()).unwrap_or_default();
        let list = self.walls();
        let downloaded = self.catalog.lock().map(|l| l.len()).unwrap_or(0);
        let wanted = wallhaven::COUNT;
        ui.horizontal(|ui| {
            if ui.button("Previous").clicked() { self.step_wallpaper(-1); }
            if ui.button("Next").clicked() { self.step_wallpaper(1); }
            if ui.button("Shuffle").clicked() { self.random_wallpaper(); }
            ui.add_space(8.0);
            ui.label(RichText::new("Change every").color(c(t.muted)));
            let label = |m: u32| if m == 0 { "never".to_string() } else if m < 60 { format!("{m} min") } else { format!("{} h", m / 60) };
            egui::ComboBox::from_id_salt("auto").selected_text(label(self.settings.auto_change_minutes)).show_ui(ui, |ui| {
                for m in AUTO_CHANGE_CHOICES {
                    if ui.selectable_value(&mut self.settings.auto_change_minutes, m, label(m)).changed() { self.last_change = Instant::now(); self.save(); }
                }
            });
        });
        // One quiet status line at most.
        let status = if self.fetching.is_some() { Some(("Downloading the full picture…".to_string(), false)) }
            else if self.fetch_error.is_some() { Some(("That wallpaper could not be downloaded. Try again in a minute.".to_string(), true)) }
            else if p.running { Some((format!("Downloading wallpapers…  {}/{}", p.done, p.total), false)) }
            else if p.error.is_some() && downloaded < wanted { Some((format!("{downloaded} of {wanted} wallpapers ready. Check the internet connection and try again."), true)) }
            else { None };
        if let Some((text, warn)) = status {
            ui.add_space(2.0);
            ui.label(RichText::new(text).color(c(if warn { t.accent } else { t.muted })).size(12.0)).on_hover_text(self.fetch_error.clone().or(p.error.clone()).unwrap_or_default());
        }
        ui.add_space(8.0);
        let ctx = ui.ctx().clone();
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            // Three to a row, filling the page's width.
            const COLS: usize = 3;
            let gap = 10.0;
            let width = ((ui.available_width() - gap * (COLS as f32 - 1.0)) / COLS as f32).floor();
            ui.spacing_mut().item_spacing = vec2(gap, gap);
            for row in list.chunks(COLS) {
                ui.horizontal(|ui| {
                    for w in row {
                        if self.tile(ui, &ctx, w, width).clicked() { let id = w.id.clone(); self.set_wallpaper(&id); }
                    }
                });
            }
            ui.add_space(6.0);
            if !p.running && (p.error.is_some() || downloaded < wanted) && ui.button("Try again").clicked() {
                download::run(self.store.clone(), self.catalog.clone(), self.progress.clone(), self.settings.wallpaper.clone(), self.fetched.clone(), self.inflight.clone(), self.ctx.clone());
            }
            ui.add_space(10.0);
            ui.label(RichText::new("Downloaded wallpapers belong to their artists and stay on this PC for personal use. The Ronin originals are drawn by Ronin Bar itself.").color(c(t.muted)).size(11.0));
        });
    }

    /// The background of a popup or panel window: see-through frosted glass where Windows 11
    /// draws it (Settings → Frosted glass), else the theme's solid background. The window is
    /// styled (rounded corners, and the glass) the first time it is found.
    fn window_fill(&mut self, title: &'static str) -> Color32 {
        let t = self.theme();
        if !self.win_styled.contains_key(title) {
            if let Some(h) = sys::find_window(title) {
                let glass = sys::style_window(h, self.settings.glass, t.dark);
                self.win_styled.insert(title, glass);
            }
        }
        let glass = self.win_styled.get(title).copied().unwrap_or(false);
        if glass { c(t.bg).gamma_multiply(0.72) } else { c(t.bg) }
    }

    /// A popup or panel window's frame: its fill, a hairline edge, and its contents fading in
    /// and rising a few points as it opens.
    fn window_frame(&mut self, ui: &mut egui::Ui, fill: Color32, opened: Instant, add: impl FnOnce(&mut Bar, &mut egui::Ui)) {
        let t = self.theme();
        let k = appear(opened, tk::ENTER);
        if k < 1.0 { ui.ctx().request_repaint(); }
        egui::Frame::new().fill(fill).stroke(hairline(t)).corner_radius(tk::RADIUS_WINDOW).inner_margin(tk::POPUP_PADDING).show(ui, |ui| {
            ui.set_min_size(ui.available_size());
            ui.multiply_opacity(0.25 + 0.75 * k);
            ui.add_space(tk::RISE * (1.0 - k));
            add(self, ui);
        });
    }

    /// The popup window. It is made once (hidden until needed) and reused by every popup, so a
    /// click on the bar shows it at once instead of building a new window each time.
    fn popup_window(&mut self, ctx: &egui::Context) {
        if let Some(p) = self.popup { self.popup_size = popup_size(p); }
        let (w, h) = self.popup_size;
        let pos = self.popup_pos(self.popup_x, w, h);
        let builder = egui::ViewportBuilder::default()
            .with_title(POPUP_TITLE)
            .with_decorations(false).with_taskbar(false).with_always_on_top().with_resizable(false)
            .with_visible(self.popup.is_some())
            .with_transparent(self.settings.glass)
            .with_inner_size([w, h]).with_position(pos);
        let id = egui::ViewportId::from_hash_of("ronin-popup");
        self.popup_live = true;
        let fresh = self.popup.is_some() && self.popup_at.elapsed() < Duration::from_millis(120);
        let close = ctx.show_viewport_immediate(id, builder, |ui, _class| {
            let fill = self.window_fill(POPUP_TITLE);
            let Some(p) = self.popup else {
                ui.painter().rect_filled(ui.max_rect(), tk::RADIUS_WINDOW, fill);
                return false
            };
            let opened = self.popup_at;
            self.window_frame(ui, fill, opened, |bar, ui| {
                match p { Popup::Launcher => bar.pop_launcher(ui), Popup::Calendar => bar.pop_calendar(ui), Popup::Sound => bar.pop_sound(ui), Popup::Power => bar.pop_power(ui), Popup::Battery => bar.pop_battery(ui), Popup::Network => bar.pop_network(ui), Popup::Bluetooth => bar.pop_bluetooth(ui), Popup::Quick => bar.pop_quick(ui), Popup::Update => bar.pop_update(ui), Popup::Focus => bar.pop_focus(ui), Popup::Media => bar.pop_media(ui), Popup::Notes => bar.pop_notes(ui) }
            });
            // Closes on Escape, or when you click anywhere else, like a desktop panel's menus.
            ui.ctx().input(|i| i.viewport().close_requested() || i.key_pressed(egui::Key::Escape)
                || (i.viewport().focused == Some(false) && !fresh && self.popup_at.elapsed() > Duration::from_millis(400)))
        });
        if fresh { ctx.send_viewport_cmd_to(id, egui::ViewportCommand::Focus); }
        if close && self.popup.is_some() { self.close_popup(); }
    }

    /// Looks for new versions now and then; shows the popup once per new version, downloads it,
    /// and installs it when asked to (or by itself, if that is switched on).
    fn updates(&mut self, fullscreen: bool) {
        if self.upd_at.elapsed() >= UPDATE_EVERY {
            self.upd_at = Instant::now();
            update::check(self.upd.clone(), self.ctx.clone());
        }
        let (latest, ready) = match self.upd.lock() { Ok(u) => (u.latest.as_ref().map(|r| r.version), u.ready.clone()), Err(_) => return };
        let Some(v) = latest else { return };
        if self.upd_seen != Some(v) {
            self.upd_seen = Some(v);
            if self.settings.auto_update { self.upd_install = true; update::fetch(self.upd.clone(), self.ctx.clone()); }
            else if self.settings.update_popup && self.popup.is_none() && !self.panel && !fullscreen { self.toggle_popup(Popup::Update, self.anchor_end(210.0)); }
        }
        if let Some(path) = ready {
            if self.upd_install && !fullscreen {
                self.upd_install = false;
                match update::apply(&path) {
                    Ok(()) => self.quit(),
                    Err(e) => if let Ok(mut u) = self.upd.lock() { u.error = Some(e); u.ready = None; },
                }
            }
        }
    }

    fn install_update(&mut self) {
        self.upd_install = true;
        update::fetch(self.upd.clone(), self.ctx.clone());
    }

    /// The update switches, in the update popup and in Settings.
    fn update_switches(&mut self, ui: &mut egui::Ui) {
        let mut pop = self.settings.update_popup;
        if ui.checkbox(&mut pop, "Tell me when a new version is out").changed() { self.settings.update_popup = pop; self.save(); }
        let mut auto = self.settings.auto_update;
        if ui.checkbox(&mut auto, "Install new versions by themselves").changed() { self.settings.auto_update = auto; self.save(); }
    }

    /// Where an update stands, with the button to install it.
    fn update_status(&mut self, ui: &mut egui::Ui) {
        let t = self.theme();
        let u = self.upd.lock().map(|u| u.clone()).unwrap_or_default();
        if let Some((got, total)) = u.downloading {
            let mb = |b: u64| b as f32 / 1_048_576.0;
            let bar = egui::ProgressBar::new(if total > 0 { got as f32 / total as f32 } else { 0.0 }).desired_width(ui.available_width());
            let bar = match (got, total) {
                (0, 0) => bar.animate(true).text("Connecting to GitHub…"),
                (_, 0) => bar.animate(true).text(format!("Downloading… {:.1} MB", mb(got))),
                _ => bar.text(format!("Downloading {:.1} of {:.1} MB ({}%)", mb(got), mb(total), got * 100 / total)),
            };
            ui.add(bar);
        } else if u.ready.is_some() {
            ui.label(RichText::new("Installing…").color(c(t.accent)));
        } else if let Some(r) = &u.latest {
            let label = if u.error.is_some() { "Try again".to_string() } else { format!("Install Ronin Bar {}", r.version) };
            if ui.button(RichText::new(label).font(crate::fonts::semibold(14.0))).clicked() { self.install_update(); }
        } else if u.checking {
            ui.label(RichText::new("Looking for a new version…").color(c(t.muted)));
        } else if u.up_to_date {
            ui.label(RichText::new("You have the newest version.").color(c(t.muted)));
        }
        if let Some(e) = &u.error {
            ui.label(RichText::new(e).color(c(t.accent)).size(12.0));
            if u.downloading.is_none() && u.ready.is_none() && ui.button("Download from GitHub").clicked() { sys::open_releases_page(); }
        }
    }

    /// The focus timer's popup: the time left, and Start / Pause / Reset.
    /// Sets the timer up the way the settings say (Pomodoro round or timer length), keeping the task.
    fn apply_focus_choice(&mut self) {
        let task = std::mem::take(&mut self.pomodoro.task);
        self.pomodoro = focus_timer(&self.settings);
        self.pomodoro.task = task;
    }

    /// The focus timer's popup: Pomodoro or Timer, the time left, and Start / Pause / Reset.
    fn pop_focus(&mut self, ui: &mut egui::Ui) {
        let t = self.theme();
        let now = Instant::now();
        let running = self.pomodoro.is_running();
        let timer = self.pomodoro.mode == Mode::Timer;
        let title = if timer {
            if self.pomodoro.finished() { "Time's up" } else if self.pomodoro.counts_up() { "Stopwatch" } else { "Timer" }
        } else {
            match self.pomodoro.phase { Phase::Focus => "Focus", Phase::Break => "Break" }
        };
        ui.horizontal(|ui| {
            let (r, _) = ui.allocate_exact_size(Vec2::splat(22.0), Sense::hover());
            glyph::draw(ui.painter(), r, Glyph::Timer, c(t.accent));
            ui.label(RichText::new(title).font(crate::fonts::semibold(15.0)));
        });
        ui.add_space(6.0);
        // The choice, while it is not running: Pomodoro (25 + 5 or 50 + 10) or a timer of any length.
        if !running {
            let mut changed = false;
            ui.horizontal(|ui| {
                for (label, id) in [("Pomodoro", "pomodoro"), ("Timer", "timer")] {
                    if ui.selectable_label(self.settings.focus_mode == id, label).clicked() && self.settings.focus_mode != id {
                        self.settings.focus_mode = id.into();
                        changed = true;
                    }
                }
            });
            ui.add_space(2.0);
            if self.settings.focus_mode == "timer" {
                ui.horizontal(|ui| {
                    let mut h = self.settings.timer_minutes / 60;
                    let mut m = self.settings.timer_minutes % 60;
                    let a = ui.add(egui::DragValue::new(&mut h).range(0..=9999).suffix(" h"));
                    let b = ui.add(egui::DragValue::new(&mut m).range(0..=59).suffix(" min"));
                    if a.changed() || b.changed() { self.settings.timer_minutes = h * 60 + m; changed = true; }
                });
                ui.label(RichText::new("Drag or type the hours and minutes. 0 h 0 min counts up with no limit.").color(c(t.muted)).size(11.0));
            } else {
                ui.horizontal(|ui| {
                    for (k, (f, b)) in PRESETS.iter().enumerate() {
                        if ui.selectable_label(self.settings.focus_preset == k, format!("{f} min + {b} break")).clicked() && self.settings.focus_preset != k {
                            self.settings.focus_preset = k;
                            changed = true;
                        }
                    }
                });
            }
            if changed { self.save(); self.apply_focus_choice(); }
            ui.add_space(4.0);
        }
        // What you are working on: typed before Start (Enter starts too); shown while it runs.
        let mut enter = false;
        if running {
            let task = if self.pomodoro.task.is_empty() { "No task named".to_string() } else { self.pomodoro.task.clone() };
            ui.label(RichText::new(task).size(14.0).color(if self.pomodoro.task.is_empty() { c(t.muted) } else { c(t.fg) }));
        } else {
            if self.focus_draft.is_empty() && !self.pomodoro.task.is_empty() { self.focus_draft = self.pomodoro.task.clone(); }
            let field = ui.add(egui::TextEdit::singleline(&mut self.focus_draft).hint_text("What are you working on?").char_limit(ronin_core::pomodoro::MAX_TASK).desired_width(f32::INFINITY).margin(vec2(8.0, 6.0)));
            enter = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        }
        ui.add_space(4.0);
        let big = if self.pomodoro.finished() { c(t.accent) } else { c(t.fg) };
        ui.vertical_centered(|ui| { ui.label(RichText::new(self.pomodoro.label(now)).font(crate::fonts::semibold(44.0)).color(big)); });
        ui.add_space(10.0);
        let w = (ui.available_width() - 8.0) / 2.0;
        ui.horizontal(|ui| {
            if ui.add_sized([w, 34.0], egui::Button::new(RichText::new(if running { "Pause" } else { "Start" }).size(14.0))).clicked() || enter {
                if running { self.pomodoro.pause(now) } else {
                    let draft = self.focus_draft.clone();
                    self.pomodoro.set_task(&draft);
                    self.pomodoro.start(now);
                }
            }
            if ui.add_sized([w, 34.0], egui::Button::new(RichText::new("Reset").size(14.0))).clicked() { self.pomodoro.reset(); }
        });
        ui.add_space(6.0);
        let note = if timer {
            if self.pomodoro.counts_up() { "Counts up for as long as you like.".to_string() } else { "Stops when the time is up.".to_string() }
        } else {
            let (f, b) = (self.pomodoro.focus_len.as_secs() / 60, self.pomodoro.break_len.as_secs() / 60);
            format!("{f} minutes of focus, then a {b}-minute break starts by itself.")
        };
        ui.label(RichText::new(note).color(c(t.muted)).size(12.0));
    }

    fn pop_update(&mut self, ui: &mut egui::Ui) {
        let t = self.theme();
        let rel = self.upd.lock().ok().and_then(|u| u.latest.clone());
        ui.horizontal(|ui| {
            let (r, _) = ui.allocate_exact_size(Vec2::splat(26.0), Sense::hover());
            glyph::mark(ui.painter(), r, c(t.accent), c(t.fg));
            ui.label(RichText::new("New version available").font(crate::fonts::semibold(15.0)));
        });
        ui.add_space(8.0);
        let Some(rel) = rel else {
            ui.label(RichText::new(format!("You have Ronin Bar {}, the newest version.", env!("CARGO_PKG_VERSION"))).color(c(t.muted)));
            return
        };
        ui.label(RichText::new(format!("Ronin Bar {} is out. You have {}.", rel.version, env!("CARGO_PKG_VERSION"))).size(14.0));
        ui.add_space(4.0);
        ui.label(RichText::new("Installing replaces this version and removes it; your settings, pins and wallpapers stay. The bar restarts in a second.").color(c(t.muted)).size(12.0));
        // Release notes, without the download instructions every release repeats.
        let notes: Vec<String> = rel.notes.lines().map(str::trim)
            .filter(|l| !l.is_empty() && !l.starts_with('#') && !l.starts_with("---") && !l.starts_with("Download") && !l.starts_with("Uninstall") && !l.starts_with("SHA-256") && !l.starts_with("Updated build") && !l.starts_with("Already running"))
            .map(|l| match l.strip_prefix("- ") { Some(b) => format!("•  {b}"), None => l.replace("**", "") })
            .collect();
        if !notes.is_empty() {
            ui.add_space(6.0);
            ui.label(RichText::new("WHAT'S NEW").color(c(t.accent)).size(11.0));
            egui::ScrollArea::vertical().max_height(110.0).show(ui, |ui| { for l in notes { ui.label(RichText::new(l).size(12.0)); } });
        }
        ui.add_space(8.0);
        self.update_status(ui);
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            if ui.button("Later").clicked() { self.close_popup(); }
            if ui.add(egui::Button::new(RichText::new("What's new").color(c(t.muted))).frame(false)).clicked() { sys::open_releases_page(); }
        });
        ui.add_space(6.0);
        self.update_switches(ui);
    }

    /// Gives back the top strip and the taskbar.
    fn release(&mut self) {
        if let Some(h) = self.hwnd.take() {
            sys::appbar_remove(h);
            sys::release_edge(self.edge(), self.bar_px);
        }
        self.show_taskbar();
        if self.settings.night_light { sys::night_light(0); }
    }

    /// Ends Ronin Bar right away (also from the panel, which is a window of its own): gives back the
    /// top strip and the taskbar first, so nothing is left behind.
    fn quit(&mut self) -> ! {
        self.release();
        self.save();
        std::process::exit(0)
    }
}

impl eframe::App for Bar {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        FIRST_FRAME.store(true, std::sync::atomic::Ordering::Relaxed);
        let ctx = ui.ctx().clone();
        if self.styled != self.theme().id { ctx.set_visuals(visuals(self.theme())); self.styled = self.theme().id; }
        // Background threads wake the bar when something changes; this only keeps the clock going.
        ctx.request_repaint_after(Duration::from_millis(if self.popup.is_some() { 250 } else { 1000 }));
        self.dock(&ctx);
        if self.guard_at.elapsed() >= Duration::from_secs(1) { self.follow_screen(&ctx); }
        self.place_bar(&ctx);
        // The focus timer moves on by itself: switch focus ↔ break when time is up, and redraw
        // once a second so the countdown on the bar keeps ticking.
        self.pomodoro.tick(Instant::now());
        if self.pomodoro.is_running() { ctx.request_repaint_after(Duration::from_secs(1)); }
        self.tick();
        egui::Frame::new().fill(c(self.theme().bg)).show(ui, |ui| {
            ui.set_min_size(ui.available_size());
            self.bar(ui);
        });
        if self.panel {
            let (w, h) = (580.0, 640.0);
            // Next to the bar, at its far end (where the gear and the other page buttons are).
            let t = self.thick();
            let pos = match self.edge() {
                Edge::Top => egui::pos2((self.screen_w - w - 10.0).max(0.0), t + 8.0),
                Edge::Bottom => egui::pos2((self.screen_w - w - 10.0).max(0.0), (self.screen_h - t - 8.0 - h).max(0.0)),
                Edge::Left => egui::pos2(t + 8.0, (self.screen_h - h - 10.0).max(0.0)),
                Edge::Right => egui::pos2((self.screen_w - t - 8.0 - w).max(0.0), (self.screen_h - h - 10.0).max(0.0)),
            };
            let builder = egui::ViewportBuilder::default()
                .with_title(PANEL_TITLE)
                .with_decorations(false).with_taskbar(false).with_always_on_top().with_resizable(false)
                .with_transparent(self.settings.glass)
                .with_inner_size([w, h]).with_position(pos);
            let opened = *self.panel_at.get_or_insert_with(Instant::now);
            let close = ctx.show_viewport_immediate(egui::ViewportId::from_hash_of("ronin-panel"), builder, |ui, _class| {
                let fill = self.window_fill(PANEL_TITLE);
                self.window_frame(ui, fill, opened, |bar, ui| bar.panel(ui));
                ui.ctx().input(|i| i.viewport().close_requested() || i.key_pressed(egui::Key::Escape))
            });
            if close { self.panel = false; }
        } else {
            self.panel_at = None;
        }
        if self.popup.is_some() || self.popup_live { self.popup_window(&ctx); }
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) { self.release(); }
}
