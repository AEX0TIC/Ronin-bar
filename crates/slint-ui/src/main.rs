//! Ronin Bar's next interface, built with Slint: a preview of the bar and the media player.
//!
//! The look lives in `ui/*.slint` (markup with built-in animation); this file only feeds it live
//! readings and carries out its clicks. The Windows side is the very same code as the egui bar's
//! (`crates/app/src`: system readings, media sessions, settings), shared file for file, so both
//! interfaces always read Windows the same way.
#![cfg_attr(windows, windows_subsystem = "windows")]

#[cfg(windows)] #[allow(dead_code)] #[path = "../../app/src/sys.rs"] mod sys;
#[cfg(windows)] #[allow(dead_code)] #[path = "../../app/src/winrt.rs"] mod winrt;
#[cfg(windows)] #[allow(dead_code)] #[path = "../../app/src/worker.rs"] mod worker;
#[cfg(windows)] #[allow(dead_code)] #[path = "../../app/src/media.rs"] mod media;
#[cfg(windows)] #[allow(dead_code)] #[path = "../../app/src/store.rs"] mod store;
#[cfg(windows)] #[path = "../../app/src/wake.rs"] mod wake;

#[cfg(windows)]
slint::include_modules!();

#[cfg(not(windows))]
fn main() { eprintln!("The Slint preview of Ronin Bar runs on Windows 10 and 11."); }

#[cfg(windows)]
fn main() -> Result<(), slint::PlatformError> { app::run() }

#[cfg(windows)]
mod app {
    use super::{media, store, sys, wake, worker, BarWindow, Palette, PlayerWindow};
    use ronin_core::{edge::Edge, theme::{self, Theme}};
    use slint::{ComponentHandle, Image, Rgba8Pixel, SharedPixelBuffer, Timer, TimerMode};
    use std::cell::RefCell;
    use std::rc::Rc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Arc;
    use std::time::Duration;

    const BAR_TITLE: &str = "Ronin Bar · Slint";
    const PLAYER_TITLE: &str = "Ronin Bar · Slint player";
    /// The egui bar's window title: the two must not hold the top of the screen at once.
    const EGUI_TITLE: &str = "Ronin Bar";
    const BAR_HEIGHT: f32 = 36.0;

    /// Background threads only raise a flag; the interface reads the news on its next tick.
    #[derive(Clone)]
    struct Dirty(Arc<AtomicBool>);
    impl wake::Wake for Dirty {
        fn wake(&self) { self.0.store(true, Ordering::Relaxed); }
    }

    /// Everything the interface keeps between ticks.
    struct State {
        media: media::Shared,
        media_tx: std::sync::mpsc::Sender<media::MediaCmd>,
        stats: Arc<std::sync::Mutex<worker::Stats>>,
        player: Option<PlayerWindow>,
        /// The picture of what is playing, converted once per picture.
        art: Option<(u64, Image)>,
        theme: &'static Theme,
        screen_w: f32,
        hwnd: Option<windows::Win32::Foundation::HWND>,
    }

    /// DirectX 12 through wgpu, on the power-saving graphics card; with `--gl` (or if DirectX 12
    /// cannot be set up here) femtovg on OpenGL instead.
    fn choose_renderer(gl: bool) -> Result<(), slint::PlatformError> {
        use slint::wgpu_30::{wgpu, WGPUConfiguration, WGPUSettings};
        let opengl = || slint::BackendSelector::new().backend_name("winit".into()).renderer_name("femtovg".into()).require_opengl().select();
        if gl { return opengl() }
        let mut dx12 = WGPUSettings::default();
        dx12.backends = wgpu::Backends::DX12;
        dx12.power_preference = wgpu::PowerPreference::LowPower;
        let picked = slint::BackendSelector::new().backend_name("winit".into()).renderer_name("femtovg-wgpu".into())
            .require_wgpu_30(WGPUConfiguration::Automatic(dx12)).select();
        picked.or_else(|_| opengl())
    }

    /// Starts this preview again with OpenGL (DirectX 12 was chosen but could not draw).
    fn restart_with_gl() {
        if let Ok(exe) = std::env::current_exe() { let _ = std::process::Command::new(exe).arg("--gl").spawn(); }
    }

    pub fn run() -> Result<(), slint::PlatformError> {
        sys::dpi_aware();
        let gl = std::env::args().any(|a| a == "--gl");
        choose_renderer(gl)?;
        if sys::find_window(EGUI_TITLE).is_some() {
            sys::tell("Ronin Bar · Slint preview", "Ronin Bar is running. Quit it first (Settings → Quit the bar), then start the preview again.");
            return Ok(());
        }
        let data = std::env::var_os("LOCALAPPDATA").map(std::path::PathBuf::from)
            .unwrap_or_else(|| std::path::PathBuf::from(r"C:\Users\Public")).join("Programs").join("Ronin Bar").join("data");
        let settings = store::Store { data }.load_settings();
        let theme = theme::by_id(&settings.theme);

        let dirty = Dirty(Arc::new(AtomicBool::new(true)));
        let (stats, _cmds) = worker::start(dirty.clone());
        let (media, media_tx) = media::start(dirty.clone());

        let bar = match BarWindow::new() {
            Ok(b) => b,
            Err(_) if !gl => { restart_with_gl(); return Ok(()) }
            Err(e) => return Err(e),
        };
        paint(&bar.global::<Palette>(), theme);
        let (w, _, scale) = sys::primary_screen();
        bar.window().set_position(slint::PhysicalPosition::new(0, 0));
        bar.window().set_size(slint::PhysicalSize::new(w.max(1) as u32, (BAR_HEIGHT * scale).round() as u32));

        let state = Rc::new(RefCell::new(State { media, media_tx, stats, player: None, art: None, theme, screen_w: w as f32 / scale, hwnd: None }));

        // Clicks.
        bar.on_task_manager(sys::task_manager);
        bar.on_sound_settings(|| sys::open_settings("sound"));
        bar.on_battery_settings(|| sys::open_settings("batterysaver"));
        bar.on_mark_clicked(start_menu);
        {
            let st = state.clone();
            bar.on_media_toggle(move || { let _ = st.borrow().media_tx.send(media::MediaCmd::Toggle); });
        }
        {
            let (st, weak) = (state.clone(), bar.as_weak());
            bar.on_toggle_player(move || {
                let Some(bar) = weak.upgrade() else { return };
                toggle_player(&st, &bar);
            });
        }

        // Once the window exists: keep it off the taskbar and Alt+Tab, and reserve the top of the
        // screen so maximised windows stay below it (like the real bar).
        let setup = Timer::default();
        {
            let st = state.clone();
            setup.start(TimerMode::SingleShot, Duration::from_millis(250), move || {
                let Some(hwnd) = sys::find_window(BAR_TITLE) else { return };
                tool_window(hwnd);
                sys::appbar_register(hwnd, Edge::Top, (BAR_HEIGHT * scale).round() as i32);
                st.borrow_mut().hwnd = Some(hwnd);
            });
        }

        // Ten times a second: fresh readings when a thread has news, the clock, and the player's
        // progress (the bar's own animations run in Slint and need nothing from here).
        let tick = Timer::default();
        {
            let (st, weak, flag) = (state.clone(), bar.as_weak(), dirty.0.clone());
            let mut minute = u16::MAX;
            tick.start(TimerMode::Repeated, Duration::from_millis(100), move || {
                let Some(bar) = weak.upgrade() else { return };
                let (wd, d, mo, h, mi) = sys::local_time();
                if mi != minute {
                    minute = mi;
                    const DAYS: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
                    const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
                    bar.set_time(format!("{h:02}:{mi:02}").into());
                    bar.set_date(format!("{} {} {}", DAYS[wd as usize % 7], d, MONTHS[(mo as usize + 11) % 12]).into());
                }
                let news = flag.swap(false, Ordering::Relaxed);
                refresh(&st, &bar, news);
            });
        }

        let ran = bar.run();
        if let Some(hwnd) = state.borrow().hwnd { sys::appbar_remove(hwnd); }
        // DirectX 12 never got the bar on screen: try once more with OpenGL.
        if ran.is_err() && !gl && state.borrow().hwnd.is_none() { restart_with_gl(); return Ok(()) }
        ran
    }

    /// The theme's colours into the Slint palette (each window has its own copy).
    fn paint(p: &Palette, t: &Theme) {
        let c = |x: [u8; 3]| slint::Color::from_rgb_u8(x[0], x[1], x[2]);
        p.set_bg(c(t.bg));
        p.set_surface(c(t.surface));
        p.set_fg(c(t.fg));
        p.set_muted(c(t.muted));
        p.set_accent(c(t.accent));
        p.set_board(c(theme::mix(t.bg, [0, 0, 0], 0.55)));
        p.set_dark(t.dark);
    }

    /// Readings into the bar (when `news`), and the open player's progress (always).
    fn refresh(st: &Rc<RefCell<State>>, bar: &BarWindow, news: bool) {
        let mut s = st.borrow_mut();
        let now = s.media.lock().ok().and_then(|m| m.clone());
        if news {
            let stats = s.stats.lock().map(|s| s.clone()).unwrap_or_default();
            bar.set_cpu(format!("{}%", stats.cpu).into());
            bar.set_ram(format!("{}%", stats.ram).into());
            match stats.volume {
                Some((v, m)) => { bar.set_volume(format!("{:.0}", v * 100.0).into()); bar.set_muted(m); }
                None => bar.set_volume("".into()),
            }
            bar.set_has_battery(stats.battery.is_some());
            if let Some((b, charging)) = stats.battery { bar.set_battery(i32::from(b)); bar.set_charging(charging); }

            bar.set_has_media(now.is_some());
            if let Some(m) = &now {
                let text = if m.artist.is_empty() { m.title.clone() } else { format!("{}  ·  {}", m.title, m.artist) };
                bar.set_media_text(text.into());
                bar.set_playing(m.playing);
                let art = art_image(&mut s, m);
                bar.set_art(art.clone());
                if let Some(p) = &s.player { p.set_art(art); }
            }
        }
        match (&now, &s.player) {
            (Some(m), Some(p)) => {
                if news {
                    p.set_track(m.title.clone().into());
                    p.set_artist(m.artist.clone().into());
                    p.set_app(m.app.clone().into());
                    p.set_playing(m.playing);
                    p.set_can_prev(m.can_prev);
                    p.set_can_next(m.can_next);
                    p.set_can_seek(m.can_seek && !m.end.is_zero());
                }
                let (pos, end) = (m.position(), m.end);
                p.set_progress(if end.is_zero() { 0.0 } else { (pos.as_secs_f32() / end.as_secs_f32()).clamp(0.0, 1.0) });
                p.set_position(ronin_core::media::time_label(pos).into());
                p.set_length(if end.is_zero() { "live".into() } else { ronin_core::media::time_label(end).into() });
            }
            // Playback stopped: the player closes with it.
            (None, Some(_)) => { if let Some(p) = s.player.take() { let _ = p.hide(); } bar.set_player_open(false); }
            _ => {}
        }
    }

    /// The picture of what is playing as a Slint image, converted once per picture.
    fn art_image(s: &mut State, m: &media::Media) -> Image {
        if let Some((id, img)) = &s.art { if *id == m.art_id { return img.clone() } }
        let img = m.art.as_ref().map(|a| {
            let (w, h, px) = (a.0 as u32, a.1 as u32, &a.2);
            Image::from_rgba8(SharedPixelBuffer::<Rgba8Pixel>::clone_from_slice(px, w, h))
        }).unwrap_or_default();
        s.art = Some((m.art_id, img.clone()));
        img
    }

    /// Opens the player under the notch, or closes it.
    fn toggle_player(st: &Rc<RefCell<State>>, bar: &BarWindow) {
        if let Some(p) = st.borrow_mut().player.take() {
            let _ = p.hide();
            bar.set_player_open(false);
            return;
        }
        let Ok(p) = PlayerWindow::new() else { return };
        let (theme, screen_w, tx) = { let s = st.borrow(); (s.theme, s.screen_w, s.media_tx.clone()) };
        paint(&p.global::<Palette>(), theme);
        p.window().set_position(slint::LogicalPosition::new((screen_w - 360.0) / 2.0 + 130.0, BAR_HEIGHT + 8.0));
        {
            let tx = tx.clone();
            p.on_toggle(move || { let _ = tx.send(media::MediaCmd::Toggle); });
        }
        {
            let tx = tx.clone();
            p.on_next(move || { let _ = tx.send(media::MediaCmd::Next); });
        }
        {
            let tx = tx.clone();
            p.on_prev(move || { let _ = tx.send(media::MediaCmd::Prev); });
        }
        {
            let st = st.clone();
            p.on_seek(move |f| {
                let end = st.borrow().media.lock().ok().and_then(|m| m.as_ref().map(|m| m.end)).unwrap_or_default();
                if !end.is_zero() { let _ = tx.send(media::MediaCmd::Seek(end.mul_f32(f.clamp(0.0, 1.0)))); }
            });
        }
        {
            let (st, weak) = (st.clone(), bar.as_weak());
            p.on_close(move || {
                if let Some(p) = st.borrow_mut().player.take() { let _ = p.hide(); }
                if let Some(bar) = weak.upgrade() { bar.set_player_open(false); }
            });
        }
        if p.show().is_err() { return }
        // Rounded corners on Windows 11, once the window is there.
        Timer::single_shot(Duration::from_millis(60), move || {
            if let Some(h) = sys::find_window(PLAYER_TITLE) { tool_window(h); sys::style_window(h, false, theme.dark); }
        });
        st.borrow_mut().player = Some(p);
        bar.set_player_open(true);
        // Fill it straight away rather than on the next reading.
        refresh(st, bar, true);
    }

    /// Keeps a window off the taskbar and out of Alt+Tab.
    fn tool_window(hwnd: windows::Win32::Foundation::HWND) {
        use windows::Win32::UI::WindowsAndMessaging::{GetWindowLongPtrW, SetWindowLongPtrW, GWL_EXSTYLE, WS_EX_APPWINDOW, WS_EX_TOOLWINDOW};
        unsafe {
            let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
            SetWindowLongPtrW(hwnd, GWL_EXSTYLE, (ex | WS_EX_TOOLWINDOW.0 as isize) & !(WS_EX_APPWINDOW.0 as isize));
        }
    }

    /// The Ronin mark opens Windows' Start menu (the Windows key, pressed and let go).
    fn start_menu() {
        use windows::Win32::UI::Input::KeyboardAndMouse::{SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP, VK_LWIN};
        let key = |up: bool| INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: VK_LWIN, dwFlags: if up { KEYEVENTF_KEYUP } else { Default::default() }, ..Default::default() } } };
        unsafe { SendInput(&[key(false), key(true)], std::mem::size_of::<INPUT>() as i32); }
    }
}
