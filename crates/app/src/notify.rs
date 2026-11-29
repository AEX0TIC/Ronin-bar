//! The notification centre's source: the notifications Windows keeps in its Action Center (from
//! Discord, Mail, Teams, browsers…), read through Windows' notification listener. The user allows
//! it once (Windows asks, or Settings → Privacy → Notifications); after that the list is read
//! every few seconds, and at once while the centre is open. Dismissing or clearing here removes
//! the notifications from Windows too.
use crate::media::Art;
use crate::winrt::wait;
use ronin_core::notify::{self as n, Note};
use std::collections::HashMap;
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use windows::core::Interface;
use windows::UI::Notifications::Management::{UserNotificationListener as Listener, UserNotificationListenerAccessStatus as Status};
use windows::UI::Notifications::{KnownNotificationBindings, NotificationKinds, UserNotification};

/// Whether Ronin may read notifications.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Access {
    #[default]
    Checking,
    Allowed,
    /// Not decided yet: Windows asks when the centre is first opened.
    Ask,
    /// Turned off in Settings → Privacy → Notifications.
    Denied,
    /// This Windows has no notification listener for desktop apps.
    Unavailable,
}

#[derive(Clone, Debug, Default)]
pub struct NotifyState {
    pub access: Access,
    pub notes: Vec<Note>,
    /// Each app's icon, by the key `ronin_core::notify::by_app` groups under.
    pub icons: HashMap<String, Art>,
}

pub enum NoteCmd { Refresh, AskAccess, Dismiss(u32), Clear(Vec<u32>), ClearAll }

pub type Shared = Arc<Mutex<NotifyState>>;

pub fn start(wake: eframe::egui::Context) -> (Shared, Sender<NoteCmd>) {
    let state: Shared = Arc::new(Mutex::new(NotifyState::default()));
    let (tx, rx) = channel();
    let s = state.clone();
    std::thread::spawn(move || run(s, rx, wake));
    (state, tx)
}

fn access(listener: &Listener) -> Access {
    match listener.GetAccessStatus() {
        Ok(Status::Allowed) => Access::Allowed,
        Ok(Status::Denied) => Access::Denied,
        Ok(_) => Access::Ask,
        Err(_) => Access::Unavailable,
    }
}

fn run(state: Shared, rx: Receiver<NoteCmd>, wake: eframe::egui::Context) {
    crate::sys::com_init_mta();
    let set = |f: &mut dyn FnMut(&mut NotifyState)| { if let Ok(mut s) = state.lock() { f(&mut s); } wake.request_repaint(); };
    let Ok(listener) = Listener::Current() else { set(&mut |s| s.access = Access::Unavailable); return };
    let mut status = access(&listener);
    set(&mut |s| s.access = status);
    // Icons are read once per app (None: the app has none).
    let mut icons: HashMap<String, Option<Art>> = HashMap::new();
    let mut last: Vec<Note> = Vec::new();
    loop {
        let cmd = match rx.recv_timeout(Duration::from_secs(3)) {
            Ok(c) => Some(c),
            Err(RecvTimeoutError::Timeout) => None,
            Err(RecvTimeoutError::Disconnected) => return,
        };
        let mut cmds: Vec<NoteCmd> = cmd.into_iter().collect();
        while let Ok(more) = rx.try_recv() { cmds.push(more); }
        for c in cmds {
            match c {
                NoteCmd::Refresh => {}
                NoteCmd::AskAccess => if status == Access::Ask {
                    // Windows may show its own question; the answer is read back either way.
                    let _ = wait(listener.RequestAccessAsync(), Duration::from_secs(60));
                }
                NoteCmd::Dismiss(id) => { let _ = listener.RemoveNotification(id); }
                NoteCmd::Clear(ids) => for id in ids { let _ = listener.RemoveNotification(id); },
                NoteCmd::ClearAll => { let _ = listener.ClearNotifications(); }
            }
        }
        let now = access(&listener);
        if now != status { status = now; set(&mut |s| s.access = status); }
        if status != Access::Allowed {
            if !last.is_empty() { last.clear(); set(&mut |s| s.notes.clear()); }
            continue;
        }
        let Ok(list) = wait(listener.GetNotificationsAsync(NotificationKinds::Toast), Duration::from_secs(5)) else { continue };
        let mut notes: Vec<Note> = list.into_iter().filter_map(|u| read(&u, &mut icons)).collect();
        notes.sort_by(|a, b| b.at.cmp(&a.at).then(b.id.cmp(&a.id)));
        notes.truncate(200);
        if notes != last {
            last = notes.clone();
            let shown: HashMap<String, Art> = icons.iter().filter_map(|(k, v)| v.clone().map(|a| (k.clone(), a))).collect();
            set(&mut |s| { s.notes = notes.clone(); s.icons = shown.clone(); });
        }
    }
}

/// One notification: its app, its first line as the title, and the other lines as the body.
fn read(u: &UserNotification, icons: &mut HashMap<String, Option<Art>>) -> Option<Note> {
    let id = u.Id().ok()?;
    let at = u.CreationTime().map(|t| n::unix_from_ticks(t.UniversalTime)).unwrap_or(0);
    let info = u.AppInfo().ok();
    let app_id = info.as_ref().and_then(|i| i.AppUserModelId().ok()).map(|s| s.to_string()).unwrap_or_default();
    let display = info.as_ref().and_then(|i| i.DisplayInfo().ok());
    let app = display.as_ref().and_then(|d| d.DisplayName().ok()).map(|s| s.to_string()).filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| ronin_core::media::app_name(&app_id));
    let texts: Vec<String> = u.Notification().ok()
        .and_then(|n| n.Visual().ok())
        .and_then(|v| v.GetBinding(&KnownNotificationBindings::ToastGeneric().ok()?).ok())
        .and_then(|b| b.GetTextElements().ok())
        .map(|els| els.into_iter().filter_map(|t| t.Text().ok().map(|s| s.to_string())).filter(|s| !s.trim().is_empty()).collect())
        .unwrap_or_default();
    let title = n::tidy(texts.first().map(String::as_str).unwrap_or(""), n::TITLE_MAX);
    let body = n::tidy(&texts.iter().skip(1).cloned().collect::<Vec<_>>().join(" "), n::BODY_MAX);
    if title.is_empty() && body.is_empty() { return None }
    let note = Note { id, app: n::tidy(&app, 60), app_id, title, body, at };
    let key = if note.app_id.is_empty() { note.app.clone() } else { note.app_id.clone() };
    icons.entry(key).or_insert_with(|| display.as_ref().and_then(read_logo));
    Some(note)
}

/// The app's icon, made small (it is shown 20 points wide).
fn read_logo(d: &windows::ApplicationModel::AppDisplayInfo) -> Option<Art> {
    use windows::Storage::Streams::DataReader;
    let r = d.GetLogo(windows::Foundation::Size { Width: 64.0, Height: 64.0 }).ok()?;
    let stream = wait(r.OpenReadAsync(), Duration::from_secs(3)).ok()?;
    let size = stream.Size().ok()?.min(4 * 1024 * 1024) as u32;
    if size == 0 { return None }
    let reader = DataReader::CreateDataReader(&stream).ok()?;
    let load = reader.LoadAsync(size).ok()?.cast::<windows_future::IAsyncOperation<u32>>().ok()?;
    let got = wait(Ok(load), Duration::from_secs(3)).ok()? as usize;
    let mut buf = vec![0u8; got];
    reader.ReadBytes(&mut buf).ok()?;
    let img = image::load_from_memory(&buf).ok()?.thumbnail(48, 48).into_rgba8();
    Some(Arc::new((img.width() as usize, img.height() as usize, img.into_raw())))
}
