//! Hears the moment the window in front changes, moves, resizes or goes fullscreen (a video or
//! game going fullscreen, a window maximised or dragged under the bar), so the bar steps aside at
//! once instead of on its next look. The worker's once-a-second reading stays as a safety net.
use crate::wake::Wake;
use crate::{sys, worker::Stats};
use std::sync::{Arc, Mutex, OnceLock};
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Accessibility::{SetWinEventHook, HWINEVENTHOOK};
use windows::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, GetForegroundWindow, GetMessageW, EVENT_OBJECT_LOCATIONCHANGE, EVENT_SYSTEM_FOREGROUND,
    EVENT_SYSTEM_MINIMIZEEND, EVENT_SYSTEM_MINIMIZESTART, EVENT_SYSTEM_MOVESIZEEND, MSG, OBJID_WINDOW,
    WINEVENT_OUTOFCONTEXT, WINEVENT_SKIPOWNPROCESS,
};

type Notify = Box<dyn Fn() + Send + Sync>;
static NOTIFY: OnceLock<Notify> = OnceLock::new();

/// Starts the listening thread. On every change it reads whether a fullscreen app is in front,
/// records it in `stats`, and wakes the bar so it hides (or comes back) in the same frame.
pub fn start(stats: Arc<Mutex<Stats>>, wake: impl Wake) {
    let wake = Mutex::new(wake);
    let _ = NOTIFY.set(Box::new(move || {
        let full = sys::fullscreen_app_active();
        if let Ok(mut s) = stats.lock() { s.fullscreen = full; }
        if let Ok(w) = wake.lock() { w.wake(); }
    }));
    std::thread::spawn(|| unsafe {
        sys::com_init();
        // Events from other programs only, delivered to this thread's message loop.
        let flags = WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS;
        for (from, to) in [
            (EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND),
            (EVENT_SYSTEM_MOVESIZEEND, EVENT_SYSTEM_MOVESIZEEND),
            (EVENT_SYSTEM_MINIMIZESTART, EVENT_SYSTEM_MINIMIZEEND),
            (EVENT_OBJECT_LOCATIONCHANGE, EVENT_OBJECT_LOCATIONCHANGE),
        ] {
            let _ = SetWinEventHook(from, to, None, Some(on_event), 0, 0, flags);
        }
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() { DispatchMessageW(&msg); }
    });
}

unsafe extern "system" fn on_event(_: HWINEVENTHOOK, event: u32, hwnd: HWND, object: i32, child: i32, _: u32, _: u32) {
    // Moves and resizes come from every window (and caret) on the PC: only the window in front counts.
    if event == EVENT_OBJECT_LOCATIONCHANGE && (object != OBJID_WINDOW.0 || child != 0 || hwnd != unsafe { GetForegroundWindow() }) { return }
    if let Some(f) = NOTIFY.get() { f() }
}
