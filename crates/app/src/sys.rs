//! Everything that talks to Windows. Only Windows' own APIs are used: no helper programs.
use ronin_core::{settings::Original, theme::Theme};
use std::ffi::c_void;
use std::path::Path;
use windows::core::{w, HSTRING, PCWSTR};
use windows::Win32::Foundation::{CloseHandle, HANDLE, HWND, LPARAM, LUID, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTOPRIMARY};
use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
use windows::Win32::Media::Audio::{eConsole, eRender, IMMDeviceEnumerator, MMDeviceEnumerator};
use windows::Win32::Networking::NetworkListManager::{INetworkListManager, NetworkListManager};
use windows::Win32::Security::{AdjustTokenPrivileges, LookupPrivilegeValueW, SE_PRIVILEGE_ENABLED, TOKEN_ADJUST_PRIVILEGES, TOKEN_PRIVILEGES, TOKEN_QUERY};
use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CLSCTX_ALL, COINIT_APARTMENTTHREADED};
use windows::Win32::System::Power::{GetSystemPowerStatus, SetSuspendState, SYSTEM_POWER_STATUS};
use windows::Win32::System::Shutdown::{ExitWindowsEx, LockWorkStation, EWX_LOGOFF, EWX_POWEROFF, EWX_REBOOT, SHTDN_REASON_FLAG_PLANNED, SHTDN_REASON_MAJOR_OTHER};
use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
use windows::Win32::System::Threading::{CreateMutexW, GetCurrentProcess, GetSystemTimes, OpenProcessToken};
use windows::Win32::UI::Shell::{SHAppBarMessage, ABE_TOP, ABM_GETSTATE, ABM_NEW, ABM_REMOVE, ABM_SETPOS, ABM_SETSTATE, ABS_ALWAYSONTOP, ABS_AUTOHIDE, APPBARDATA};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use windows::Win32::UI::WindowsAndMessaging::*;
use winreg::{enums::*, RegKey};

const PERSONALIZE: &str = r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize";
const DWM: &str = r"Software\Microsoft\Windows\DWM";
const ACCENT: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\Accent";

fn wide(s: &str) -> Vec<u16> { s.encode_utf16().chain(std::iter::once(0)).collect() }

// ───── registry ─────
fn hkcu() -> RegKey { RegKey::predef(HKEY_CURRENT_USER) }
pub fn reg_dword(path: &str, name: &str) -> Option<u32> { hkcu().open_subkey(path).ok()?.get_value(name).ok() }
fn set_dword(path: &str, name: &str, v: u32) { if let Ok((k, _)) = hkcu().create_subkey(path) { let _ = k.set_value(name, &v); } }
fn restore_dword(path: &str, name: &str, v: Option<u32>) {
    match v {
        Some(v) => set_dword(path, name, v),
        None => if let Ok(k) = hkcu().open_subkey_with_flags(path, KEY_SET_VALUE) { let _ = k.delete_value(name); },
    }
}

// ───── one instance only ─────
/// True if this is the only Ronin Bar running. The mutex lives as long as the process.
pub fn single_instance() -> bool { only_one(w!("Local\\RoninBar.Bar")) }

/// True if this is the only watchdog running (the small process that keeps the bar running).
pub fn single_watch() -> bool { only_one(w!("Local\\RoninBar.Watch")) }

fn only_one(name: PCWSTR) -> bool {
    unsafe {
        let Ok(h) = CreateMutexW(None, true, name) else { return false };
        if windows::Win32::Foundation::GetLastError() == windows::Win32::Foundation::ERROR_ALREADY_EXISTS {
            // Let go of it, so it disappears when the other copy quits (an update waits for that).
            let _ = CloseHandle(h);
            return false
        }
        true
    }
}

// ───── wallpaper & theme ─────
pub fn current_wallpaper() -> String {
    let mut buf = [0u16; 520];
    unsafe {
        let _ = SystemParametersInfoW(SPI_GETDESKWALLPAPER, buf.len() as u32, Some(buf.as_mut_ptr() as *mut c_void), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0));
    }
    let n = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..n])
}

pub fn set_wallpaper(path: &Path) -> bool {
    if let Ok((k, _)) = hkcu().create_subkey(r"Control Panel\Desktop") {
        let _ = k.set_value("WallpaperStyle", &"10");   // Fill
        let _ = k.set_value("TileWallpaper", &"0");
    }
    let p = wide(&path.display().to_string());
    unsafe { SystemParametersInfoW(SPI_SETDESKWALLPAPER, 0, Some(p.as_ptr() as *mut c_void), SPIF_UPDATEINIFILE | SPIF_SENDCHANGE).is_ok() }
}

/// A thread that sets the desktop wallpaper, so the bar never waits for it: Windows tells every
/// open app about the new wallpaper before it returns, which can take a second or more. When
/// several are asked for quickly, only the newest is set.
pub fn wallpaper_setter() -> std::sync::mpsc::Sender<std::path::PathBuf> {
    let (tx, rx) = std::sync::mpsc::channel::<std::path::PathBuf>();
    std::thread::spawn(move || {
        while let Ok(mut path) = rx.recv() {
            while let Ok(newer) = rx.try_recv() { path = newer; }
            set_wallpaper(&path);
        }
    });
    tx
}

fn broadcast_theme_change() {
    let s = wide("ImmersiveColorSet");
    unsafe { let _ = SendMessageTimeoutW(HWND_BROADCAST, WM_SETTINGCHANGE, WPARAM(0), LPARAM(s.as_ptr() as isize), SMTO_ABORTIFHUNG, 300, None); }
}

/// Windows dark/light mode and accent colour for this theme.
pub fn apply_theme(t: &Theme) {
    let light = u32::from(!t.dark);
    set_dword(PERSONALIZE, "AppsUseLightTheme", light);
    set_dword(PERSONALIZE, "SystemUsesLightTheme", light);
    let [r, g, b] = t.accent;
    let abgr = 0xff00_0000 | (u32::from(b) << 16) | (u32::from(g) << 8) | u32::from(r);
    set_dword(DWM, "AccentColor", abgr);
    set_dword(ACCENT, "AccentColorMenu", abgr);
    broadcast_theme_change();
}

/// What Windows looks like now (taken once, before Ronin Bar changes anything).
pub fn snapshot() -> Original {
    Original {
        wallpaper: current_wallpaper(),
        apps_use_light_theme: reg_dword(PERSONALIZE, "AppsUseLightTheme"),
        system_uses_light_theme: reg_dword(PERSONALIZE, "SystemUsesLightTheme"),
        accent_color: reg_dword(DWM, "AccentColor"),
        accent_color_menu: reg_dword(ACCENT, "AccentColorMenu"),
        taskbar_state: Some(taskbar_state()),
    }
}

/// Puts Windows back exactly as `snapshot` found it.
pub fn restore(o: &Original) {
    restore_dword(PERSONALIZE, "AppsUseLightTheme", o.apps_use_light_theme);
    restore_dword(PERSONALIZE, "SystemUsesLightTheme", o.system_uses_light_theme);
    restore_dword(DWM, "AccentColor", o.accent_color);
    restore_dword(ACCENT, "AccentColorMenu", o.accent_color_menu);
    broadcast_theme_change();
    show_taskbar(o.taskbar_state);
    let p = wide(&o.wallpaper);
    unsafe { let _ = SystemParametersInfoW(SPI_SETDESKWALLPAPER, 0, Some(p.as_ptr() as *mut c_void), SPIF_UPDATEINIFILE | SPIF_SENDCHANGE); }
}

// ───── system stats ─────
fn filetime(f: windows::Win32::Foundation::FILETIME) -> u64 { (u64::from(f.dwHighDateTime) << 32) | u64::from(f.dwLowDateTime) }

/// (idle, kernel, user) CPU time counters; CPU % comes from the difference of two samples.
pub fn cpu_times() -> (u64, u64, u64) {
    let (mut i, mut k, mut u) = Default::default();
    unsafe { let _ = GetSystemTimes(Some(&mut i), Some(&mut k), Some(&mut u)); }
    (filetime(i), filetime(k), filetime(u))
}

/// Memory in use, percent.
pub fn ram_percent() -> u8 {
    let mut m = MEMORYSTATUSEX { dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
    unsafe { let _ = GlobalMemoryStatusEx(&mut m); }
    m.dwMemoryLoad.min(100) as u8
}

/// (percent, charging), or None on PCs without a battery.
pub fn battery() -> Option<(u8, bool)> {
    let mut s = SYSTEM_POWER_STATUS::default();
    unsafe { GetSystemPowerStatus(&mut s).ok()?; }
    if s.BatteryFlag & 128 != 0 || s.BatteryLifePercent > 100 { return None }   // no battery / unknown
    Some((s.BatteryLifePercent, s.ACLineStatus == 1))
}

/// Minutes of battery left (Windows' estimate), and whether battery saver is on.
pub fn battery_detail() -> (Option<u32>, bool) {
    let mut s = SYSTEM_POWER_STATUS::default();
    if unsafe { GetSystemPowerStatus(&mut s) }.is_err() { return (None, false) }
    let mins = (s.BatteryLifeTime != u32::MAX && s.ACLineStatus != 1).then_some(s.BatteryLifeTime / 60);
    (mins, s.SystemStatusFlag == 1)
}

// ───── screen brightness (built-in screens, through Windows' WMI service) ─────
use windows::core::BSTR;
use windows::Win32::System::Variant::{VariantClear, VariantToString, VariantToUInt32, VARENUM, VARIANT, VT_I4, VT_UI1};
use windows::Win32::System::Wmi::{IWbemClassObject, IWbemLocator, IWbemServices, WbemLocator, WBEM_FLAG_FORWARD_ONLY, WBEM_FLAG_RETURN_IMMEDIATELY, WBEM_GENERIC_FLAG_TYPE, WBEM_INFINITE};

/// A connection to WMI's ROOT\WMI namespace (call on the thread that initialised COM).
pub fn wmi() -> Option<IWbemServices> {
    unsafe {
        let loc: IWbemLocator = CoCreateInstance(&WbemLocator, None, windows::Win32::System::Com::CLSCTX_INPROC_SERVER).ok()?;
        let svc = loc.ConnectServer(&BSTR::from("ROOT\\WMI"), &BSTR::new(), &BSTR::new(), &BSTR::new(), 0, &BSTR::new(), None).ok()?;
        let _ = windows::Win32::System::Com::CoSetProxyBlanket(&svc, windows::Win32::System::Rpc::RPC_C_AUTHN_WINNT, windows::Win32::System::Rpc::RPC_C_AUTHZ_NONE,
            PCWSTR::null(), windows::Win32::System::Com::RPC_C_AUTHN_LEVEL_CALL, windows::Win32::System::Com::RPC_C_IMP_LEVEL_IMPERSONATE, None, windows::Win32::System::Com::EOAC_NONE);
        Some(svc)
    }
}

fn wmi_first(svc: &IWbemServices, query: &str) -> Option<IWbemClassObject> {
    unsafe {
        let e = svc.ExecQuery(&BSTR::from("WQL"), &BSTR::from(query), WBEM_FLAG_FORWARD_ONLY | WBEM_FLAG_RETURN_IMMEDIATELY, None).ok()?;
        let mut objs = [None];
        let mut n = 0u32;
        e.Next(WBEM_INFINITE, &mut objs, &mut n).ok().ok()?;
        objs[0].take()
    }
}

fn variant(vt: VARENUM, value: u32) -> VARIANT {
    let mut v = VARIANT::default();
    unsafe {
        let inner = &mut *v.Anonymous.Anonymous;
        inner.vt = vt;
        inner.Anonymous.ulVal = value;
    }
    v
}

/// The built-in screen's brightness in percent; None on PCs whose screen Windows cannot dim
/// (most desktop monitors).
pub fn brightness_get(svc: &IWbemServices) -> Option<u8> {
    let o = wmi_first(svc, "SELECT CurrentBrightness FROM WmiMonitorBrightness WHERE Active=TRUE")?;
    unsafe {
        let mut v = VARIANT::default();
        o.Get(w!("CurrentBrightness"), 0, &mut v, None, None).ok()?;
        let r = VariantToUInt32(&v).ok();
        let _ = VariantClear(&mut v);
        r.map(|x| x.min(100) as u8)
    }
}

pub fn brightness_set(svc: &IWbemServices, pct: u8) {
    let Some(o) = wmi_first(svc, "SELECT * FROM WmiMonitorBrightnessMethods WHERE Active=TRUE") else { return };
    unsafe {
        let mut p = VARIANT::default();
        if o.Get(w!("__PATH"), 0, &mut p, None, None).is_err() { return }
        let mut buf = [0u16; 512];
        let ok = VariantToString(&p, &mut buf).is_ok();
        let _ = VariantClear(&mut p);
        if !ok { return }
        let path = String::from_utf16_lossy(&buf[..buf.iter().position(|&c| c == 0).unwrap_or(buf.len())]);
        let mut class = None;
        if svc.GetObject(&BSTR::from("WmiMonitorBrightnessMethods"), WBEM_GENERIC_FLAG_TYPE(0), None, Some(&mut class), None).is_err() { return }
        let Some(class) = class else { return };
        let (mut inp, mut out) = (None, None);
        if class.GetMethod(w!("WmiSetBrightness"), 0, &mut inp, &mut out).is_err() { return }
        let Some(inst) = inp.and_then(|i| i.SpawnInstance(0).ok()) else { return };
        let _ = inst.Put(w!("Timeout"), 0, &variant(VT_I4, 1), 0);
        let _ = inst.Put(w!("Brightness"), 0, &variant(VT_UI1, u32::from(pct.min(100))), 0);
        let _ = svc.ExecMethod(&BSTR::from(path), &BSTR::from("WmiSetBrightness"), WBEM_GENERIC_FLAG_TYPE(0), None, &inst, None, None);
    }
}

/// Initialises COM on the calling thread (the worker thread owns all COM objects).
/// Initialises COM for a thread that uses Windows' async (WinRT) functions.
pub fn com_init_mta() { unsafe { let _ = CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED); } }

pub fn com_init() { unsafe { let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED); } }

pub fn network_manager() -> Option<INetworkListManager> { unsafe { CoCreateInstance(&NetworkListManager, None, CLSCTX_ALL).ok() } }
/// Connected to a network (Wi-Fi or cable), as Windows' own network icon shows it.
pub fn online(n: &INetworkListManager) -> bool { unsafe { n.IsConnected().map(|b| b.as_bool()).unwrap_or(false) } }

pub type Volume = IAudioEndpointVolume;

pub fn volume_endpoint() -> Option<IAudioEndpointVolume> {
    unsafe {
        let e: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).ok()?;
        let d = e.GetDefaultAudioEndpoint(eRender, eConsole).ok()?;
        d.Activate::<IAudioEndpointVolume>(CLSCTX_ALL, None).ok()
    }
}
pub fn volume_get(v: &IAudioEndpointVolume) -> Option<(f32, bool)> {
    unsafe { Some((v.GetMasterVolumeLevelScalar().ok()?, v.GetMute().ok()?.as_bool())) }
}
pub fn volume_set(v: &IAudioEndpointVolume, level: f32) { unsafe { let _ = v.SetMasterVolumeLevelScalar(level.clamp(0.0, 1.0), std::ptr::null()); } }
pub fn mute_set(v: &IAudioEndpointVolume, mute: bool) { unsafe { let _ = v.SetMute(mute, std::ptr::null()); } }

// ───── power ─────
pub fn lock() { unsafe { let _ = LockWorkStation(); } }
pub fn sleep() { unsafe { let _ = SetSuspendState(false, false, false); } }

fn enable_shutdown_privilege() {
    unsafe {
        let mut token = HANDLE::default();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_ADJUST_PRIVILEGES | TOKEN_QUERY, &mut token).is_err() { return }
        let mut luid = LUID::default();
        if LookupPrivilegeValueW(None, w!("SeShutdownPrivilege"), &mut luid).is_ok() {
            let mut tp = TOKEN_PRIVILEGES { PrivilegeCount: 1, ..Default::default() };
            tp.Privileges[0].Luid = luid;
            tp.Privileges[0].Attributes = SE_PRIVILEGE_ENABLED;
            let _ = AdjustTokenPrivileges(token, false, Some(&tp), 0, None, None);
        }
        let _ = CloseHandle(token);
    }
}
pub fn restart() { enable_shutdown_privilege(); unsafe { let _ = ExitWindowsEx(EWX_REBOOT, SHTDN_REASON_MAJOR_OTHER | SHTDN_REASON_FLAG_PLANNED); } }
pub fn shut_down() { enable_shutdown_privilege(); unsafe { let _ = ExitWindowsEx(EWX_POWEROFF, SHTDN_REASON_MAJOR_OTHER | SHTDN_REASON_FLAG_PLANNED); } }

// ───── the bar window ─────
pub fn find_window(title: &str) -> Option<HWND> {
    let t = HSTRING::from(title);
    unsafe { FindWindowW(PCWSTR::null(), &t).ok().filter(|h| !h.is_invalid()) }
}

/// Windows 11 styling for a popup or the panel: rounded corners, and with `glass` the frosted
/// (acrylic) backdrop behind it, in the theme's light or dark mode. Returns whether the backdrop
/// was accepted, so the caller only lets it show through when Windows really draws it. On
/// Windows 10 both are quietly ignored and the window stays square and solid.
pub fn style_window(hwnd: HWND, glass: bool, dark: bool) -> bool {
    use windows::Win32::Graphics::Dwm::{DwmExtendFrameIntoClientArea, DwmSetWindowAttribute, DWMSBT_TRANSIENTWINDOW, DWMWA_SYSTEMBACKDROP_TYPE, DWMWA_USE_IMMERSIVE_DARK_MODE, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND};
    use windows::Win32::UI::Controls::MARGINS;
    let set = |attr, v: i32| unsafe { DwmSetWindowAttribute(hwnd, attr, &v as *const i32 as *const c_void, 4).is_ok() };
    set(DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND.0);
    if !glass { return false }
    set(DWMWA_USE_IMMERSIVE_DARK_MODE, dark as i32);
    let all = MARGINS { cxLeftWidth: -1, cxRightWidth: -1, cyTopHeight: -1, cyBottomHeight: -1 };
    unsafe { let _ = DwmExtendFrameIntoClientArea(hwnd, &all); }
    set(DWMWA_SYSTEMBACKDROP_TYPE, DWMSBT_TRANSIENTWINDOW.0)
}

/// The primary monitor's size in physical pixels, and its DPI scale.
/// A moment `d` ago, or now if the clock does not go back that far (right after the PC starts or
/// wakes up, "an hour ago" may be before the clock's beginning).
pub fn ago(d: std::time::Duration) -> std::time::Instant {
    let now = std::time::Instant::now();
    now.checked_sub(d).unwrap_or(now)
}

/// Lets Ronin see the screen in real pixels and each monitor's own scale. Called first thing, so
/// the size read at start is the real one.
pub fn dpi_aware() {
    use windows::Win32::UI::HiDpi::{SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2};
    unsafe { let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2); }
}

/// The main screen's size in pixels and its scale right now (Settings → Display → Scale).
/// Windows' "system" scale is fixed at sign-in, so the monitor's own scale is asked instead.
pub fn primary_screen() -> (i32, i32, f32) {
    use windows::Win32::Graphics::Gdi::MonitorFromPoint;
    use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
    use std::sync::atomic::AtomicI32;
    // While the screen wakes up (after sleep, or a monitor being plugged in) Windows can briefly
    // say it is 0 × 0: the last real size is used until it is back.
    static LAST_W: AtomicI32 = AtomicI32::new(1920);
    static LAST_H: AtomicI32 = AtomicI32::new(1080);
    unsafe {
        let (mut w, mut h) = (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN));
        if w >= 320 && h >= 240 { LAST_W.store(w, Ordering::Relaxed); LAST_H.store(h, Ordering::Relaxed); }
        else { w = LAST_W.load(Ordering::Relaxed); h = LAST_H.load(Ordering::Relaxed); }
        let mon = MonitorFromPoint(windows::Win32::Foundation::POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY);
        let (mut dx, mut dy) = (0u32, 0u32);
        let dpi = if GetDpiForMonitor(mon, MDT_EFFECTIVE_DPI, &mut dx, &mut dy).is_ok() && dx >= 48 { dx } else { windows::Win32::UI::HiDpi::GetDpiForSystem() };
        (w, h, dpi as f32 / 96.0)
    }
}

// ───── the bar's place on the screen ─────
use ronin_core::edge::Edge;

fn abe(edge: Edge) -> u32 {
    use windows::Win32::UI::Shell::{ABE_BOTTOM, ABE_LEFT, ABE_RIGHT};
    match edge { Edge::Top => ABE_TOP, Edge::Bottom => ABE_BOTTOM, Edge::Left => ABE_LEFT, Edge::Right => ABE_RIGHT }
}

fn appbar_data(hwnd: HWND, edge: Edge) -> APPBARDATA {
    APPBARDATA { cbSize: std::mem::size_of::<APPBARDATA>() as u32, hWnd: hwnd, uEdge: abe(edge), ..Default::default() }
}

fn strip(edge: Edge, thick: i32, hide: i32) -> RECT {
    let (sw, sh, _) = primary_screen();
    let (x, y, w, h) = edge.strip(sw, sh, thick, hide);
    RECT { left: x, top: y, right: x + w, bottom: y + h }
}

/// Reserves a strip along `edge` of the primary screen for the bar, so maximised windows stay
/// clear of it (like a second taskbar), and moves the bar there. Returns false if Windows refused.
pub fn appbar_register(hwnd: HWND, edge: Edge, thick: i32) -> bool {
    unsafe {
        let mut d = appbar_data(hwnd, edge);
        if SHAppBarMessage(ABM_NEW, &mut d) == 0 { return false }
        // Always right at the screen's edge. (Windows' suggested spot can be further in, e.g. while
        // a bar that was closed without saying goodbye still holds the edge.)
        d.rc = strip(edge, thick, 0);
        SHAppBarMessage(ABM_SETPOS, &mut d);
        let r = d.rc;
        let _ = SetWindowPos(hwnd, Some(HWND_TOPMOST), r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOACTIVATE | SWP_SHOWWINDOW);
    }
    keep_free(edge, thick);
    true
}

/// The bar's strip got thicker or thinner (the screen's scale changed): reserve the new strip.
pub fn appbar_resize(hwnd: HWND, edge: Edge, thick: i32) {
    unsafe {
        let mut d = appbar_data(hwnd, edge);
        d.rc = strip(edge, thick, 0);
        SHAppBarMessage(ABM_SETPOS, &mut d);
    }
    place(hwnd, edge, thick, 0);
    keep_free(edge, thick);
}

fn work_area() -> RECT {
    let mut r = RECT::default();
    unsafe { let _ = SystemParametersInfoW(SPI_GETWORKAREA, 0, Some(&mut r as *mut RECT as *mut c_void), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0)); }
    r
}

/// Moves the bar to its edge, full length, slid `hide` pixels off the screen (0 = shown), if
/// anything else moved it.
pub fn place(hwnd: HWND, edge: Edge, thick: i32, hide: i32) {
    let want = strip(edge, thick, hide);
    let mut r = RECT::default();
    unsafe {
        if GetWindowRect(hwnd, &mut r).is_ok() && r != want {
            let _ = SetWindowPos(hwnd, None, want.left, want.top, want.right - want.left, want.bottom - want.top, SWP_NOACTIVATE | SWP_NOZORDER);
        }
    }
}

/// The work area's side along `edge`, in screen pixels, and what it is when `thick` is kept free.
fn side(r: &mut RECT, edge: Edge) -> &mut i32 {
    match edge { Edge::Top => &mut r.top, Edge::Bottom => &mut r.bottom, Edge::Left => &mut r.left, Edge::Right => &mut r.right }
}
fn side_value(edge: Edge, thick: i32) -> i32 {
    let (sw, sh, _) = primary_screen();
    match edge { Edge::Top => thick, Edge::Bottom => sh - thick, Edge::Left => thick, Edge::Right => sw - thick }
}

fn set_work_area(mut r: RECT) {
    unsafe { let _ = SystemParametersInfoW(SPI_SETWORKAREA, 0, Some(&mut r as *mut RECT as *mut c_void), SPIF_SENDCHANGE); }
}

/// Makes the work area of the main screen end exactly where the bar begins along `edge` (0 =
/// nothing kept free), so maximised windows (title bar and buttons included) sit right next to
/// the bar: not under it, and without a gap. Returns true if it had to change anything.
pub fn keep_free(edge: Edge, thick: i32) -> bool {
    let mut r = work_area();
    let want = side_value(edge, thick);
    if *side(&mut r, edge) == want || r.right <= r.left { return false }
    *side(&mut r, edge) = want;
    set_work_area(r);
    true
}

/// Gives the strip along `edge` back to other windows (the bar quits or moves to another edge).
pub fn release_edge(edge: Edge, thick: i32) {
    let mut r = work_area();
    if *side(&mut r, edge) != side_value(edge, thick) { return }
    *side(&mut r, edge) = side_value(edge, 0);
    set_work_area(r);
}

/// True for a maximised window on the main screen that does not fill the work area exactly along
/// the bar's edge (it was maximised before the bar took its place, so it is under the bar or
/// leaves a gap). Only once the work area itself is right, so fixing it can never loop.
pub fn misfit_maximized(raw: isize, edge: Edge, thick: i32) -> bool {
    let mut wa = work_area();
    if *side(&mut wa, edge) != side_value(edge, thick) { return false }
    unsafe {
        let h = HWND(raw as *mut c_void);
        let primary = MonitorFromWindow(GetDesktopWindow(), MONITOR_DEFAULTTOPRIMARY);
        if !IsZoomed(h).as_bool() || MonitorFromWindow(h, windows::Win32::Graphics::Gdi::MONITOR_DEFAULTTONEAREST) != primary { return false }
        // The visible frame (GetWindowRect includes invisible resize borders).
        let mut r = RECT::default();
        let visible = windows::Win32::Graphics::Dwm::DwmGetWindowAttribute(h, windows::Win32::Graphics::Dwm::DWMWA_EXTENDED_FRAME_BOUNDS,
            &mut r as *mut RECT as *mut c_void, std::mem::size_of::<RECT>() as u32).is_ok();
        if !visible { let _ = GetWindowRect(h, &mut r); r.top += 8; r.left += 8; r.right -= 8; r.bottom -= 8; }
        (*side(&mut r, edge) - side_value(edge, thick)).abs() > 2
    }
}

/// Maximises a window again so it fits the current work area.
pub fn refit(raw: isize) {
    let h = HWND(raw as *mut c_void);
    unsafe {
        let _ = ShowWindow(h, SW_SHOWNOACTIVATE);
        let _ = ShowWindow(h, SW_SHOWMAXIMIZED);
    }
}

/// What a top-level window is, for deciding whether an app sits under the bar.
#[derive(PartialEq)]
enum Kind {
    /// An app's real window: visible, not minimised, not a tool window, popup or overlay.
    App,
    /// The desktop, the Windows taskbar, or one of Ronin Bar's own windows.
    Desktop,
    /// Anything else: a tooltip, menu, tab preview, input window, click-through overlay, a
    /// window on another virtual desktop, or something tiny.
    Other,
}

unsafe fn kind(h: HWND) -> Kind {
    if h.is_invalid() || h == GetDesktopWindow() || h == GetShellWindow() { return Kind::Desktop }
    let mut pid = 0u32;
    GetWindowThreadProcessId(h, Some(&mut pid));
    if pid == windows::Win32::System::Threading::GetCurrentProcessId() { return Kind::Desktop }
    let mut class = [0u16; 64];
    let n = GetClassNameW(h, &mut class) as usize;
    let cls = String::from_utf16_lossy(&class[..n.min(64)]);
    if matches!(cls.as_str(), "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd") { return Kind::Desktop }
    if !IsWindowVisible(h).as_bool() || IsIconic(h).as_bool() { return Kind::Other }
    let ex = GetWindowLongW(h, GWL_EXSTYLE) as u32;
    if ex & (WS_EX_TOOLWINDOW.0 | WS_EX_NOACTIVATE.0 | WS_EX_TRANSPARENT.0) != 0 { return Kind::Other }
    if !GetWindow(h, GW_OWNER).unwrap_or_default().is_invalid() { return Kind::Other }
    let mut cloaked = 0u32;
    let _ = windows::Win32::Graphics::Dwm::DwmGetWindowAttribute(h, windows::Win32::Graphics::Dwm::DWMWA_CLOAKED,
        &mut cloaked as *mut u32 as *mut c_void, std::mem::size_of::<u32>() as u32);
    if cloaked != 0 { return Kind::Other }
    match frame(h) { Some(r) if r.right - r.left >= 120 && r.bottom - r.top >= 80 => Kind::App, _ => Kind::Other }
}

/// A window's visible frame (GetWindowRect includes invisible resize borders).
unsafe fn frame(h: HWND) -> Option<RECT> {
    let mut r = RECT::default();
    let visible = windows::Win32::Graphics::Dwm::DwmGetWindowAttribute(h, windows::Win32::Graphics::Dwm::DWMWA_EXTENDED_FRAME_BOUNDS,
        &mut r as *mut RECT as *mut c_void, std::mem::size_of::<RECT>() as u32).is_ok();
    if !visible && GetWindowRect(h, &mut r).is_err() { return None }
    Some(r)
}

/// The front-most app window that is not always-on-top (an always-on-top mini player or
/// sticky note is not the window you are working in).
unsafe fn front_app_window() -> Option<HWND> {
    unsafe extern "system" fn each(h: HWND, found: LPARAM) -> windows::core::BOOL {
        let ex = GetWindowLongW(h, GWL_EXSTYLE) as u32;
        if ex & WS_EX_TOPMOST.0 == 0 && kind(h) == Kind::App {
            *(found.0 as *mut HWND) = h;
            return false.into()
        }
        true.into()
    }
    let mut found = HWND::default();
    // Windows lists top-level windows from front to back.
    let _ = EnumWindows(Some(each), LPARAM(&mut found as *mut HWND as isize));
    (!found.is_invalid()).then_some(found)
}

/// True when the app you are using reaches into the bar's strip, so the bar would cover part of
/// it: a maximised window, or one dragged against that edge.
///
/// The app is the window in front, or the window that owns it. When what is in front is only a
/// helper (a tooltip, a menu, a tab preview, the window that takes keyboard input), the app is
/// the front-most real window behind it, so a key press or a closing tab never brings the bar
/// down over a maximised window.
pub fn window_under(edge: Edge, thick: i32) -> bool {
    unsafe {
        let fg = GetForegroundWindow();
        let root = GetAncestor(fg, GA_ROOTOWNER);
        let root = if root.is_invalid() { fg } else { root };
        let app = match kind(root) {
            Kind::App => root,
            Kind::Desktop => return false,
            Kind::Other => match front_app_window() { Some(h) => h, None => return false },
        };
        let Some(r) = frame(app) else { return false };
        let s = strip(edge, thick, 0);
        r.left < s.right && r.right > s.left && r.top < s.bottom && r.bottom > s.top
    }
}

/// Where the mouse is, if it touches any edge of the main screen (x, y in pixels).
pub fn cursor_at_edge() -> Option<(i32, i32)> {
    let mut p = windows::Win32::Foundation::POINT::default();
    unsafe { GetCursorPos(&mut p).ok()?; }
    let (w, h, _) = primary_screen();
    let inside = p.x >= 0 && p.x < w && p.y >= 0 && p.y < h;
    (inside && (p.x <= 1 || p.y <= 1 || p.x >= w - 2 || p.y >= h - 2)).then_some((p.x, p.y))
}

// ───── the Windows taskbar ─────
/// Every Windows taskbar (one per screen).
fn taskbars() -> Vec<HWND> {
    let mut v = Vec::new();
    unsafe {
        if let Ok(h) = FindWindowW(w!("Shell_TrayWnd"), PCWSTR::null()) { if !h.is_invalid() { v.push(h); } }
        let mut after: Option<HWND> = None;
        while let Ok(h) = FindWindowExW(None, after, w!("Shell_SecondaryTrayWnd"), PCWSTR::null()) {
            if h.is_invalid() || v.len() > 16 { break }
            v.push(h);
            after = Some(h);
        }
    }
    v
}

fn tray_data() -> Option<APPBARDATA> {
    let tray = unsafe { FindWindowW(w!("Shell_TrayWnd"), PCWSTR::null()).ok()? };
    Some(APPBARDATA { cbSize: std::mem::size_of::<APPBARDATA>() as u32, hWnd: tray, ..Default::default() })
}

/// The taskbar's auto-hide / always-on-top state.
pub fn taskbar_state() -> u32 {
    tray_data().map(|mut d| unsafe { SHAppBarMessage(ABM_GETSTATE, &mut d) as u32 }).unwrap_or(ABS_ALWAYSONTOP)
}

fn set_taskbar_state(state: u32) {
    if let Some(mut d) = tray_data() {
        d.lParam = LPARAM(state as isize);
        unsafe { SHAppBarMessage(ABM_SETSTATE, &mut d); }
    }
}

static TASKBAR_HIDDEN: AtomicBool = AtomicBool::new(false);
static TASKBAR_BEFORE: AtomicU32 = AtomicU32::new(ABS_ALWAYSONTOP);

/// Hides the Windows taskbar while the bar runs: auto-hide frees the bottom of the screen, and
/// the taskbar windows are hidden. Called again now and then, because Explorer can bring it back.
/// `before` is the state to put back afterwards.
pub fn hide_taskbar(before: u32) {
    if !TASKBAR_HIDDEN.swap(true, Ordering::SeqCst) {
        TASKBAR_BEFORE.store(before, Ordering::SeqCst);
        set_taskbar_state(ABS_AUTOHIDE);
    }
    for t in taskbars() { unsafe { if IsWindowVisible(t).as_bool() { let _ = ShowWindow(t, SW_HIDE); } } }
}

/// Brings the Windows taskbar back as it was. Safe to call any number of times.
pub fn show_taskbar(state: Option<u32>) {
    let before = TASKBAR_BEFORE.load(Ordering::SeqCst);
    let was_hidden = TASKBAR_HIDDEN.swap(false, Ordering::SeqCst);
    for t in taskbars() { unsafe { let _ = ShowWindow(t, SW_SHOWNA); } }
    match state {
        Some(s) => set_taskbar_state(s),
        None if was_hidden => set_taskbar_state(before),
        None => {}
    }
}

// ───── Windows pages ─────
/// Opens one of a fixed set of Windows settings pages (the "more settings" links in Ronin's popups).
pub fn open_settings(page: &str) {
    const PAGES: [&str; 12] = ["sound", "network-wifi", "network-status", "bluetooth", "display", "batterysaver", "powersleep", "crossdevice", "easeofaccess", "network-mobilehotspot", "nightlight", "privacy-notifications"];
    if !PAGES.contains(&page) { return }
    let uri = HSTRING::from(format!("ms-settings:{page}"));
    unsafe { let _ = windows::Win32::UI::Shell::ShellExecuteW(None, w!("open"), &uri, None, None, SW_SHOWNORMAL); }
}

/// Signs out of Windows (open apps are asked to close).
pub fn sign_out() { unsafe { let _ = ExitWindowsEx(EWX_LOGOFF, SHTDN_REASON_MAJOR_OTHER | SHTDN_REASON_FLAG_PLANNED); } }

/// Opens Task Manager.
pub fn task_manager() {
    unsafe { let _ = windows::Win32::UI::Shell::ShellExecuteW(None, w!("open"), w!("taskmgr.exe"), None, None, SW_SHOWNORMAL); }
}

pub fn appbar_remove(hwnd: HWND) {
    unsafe { let mut d = appbar_data(hwnd, Edge::Top); SHAppBarMessage(ABM_REMOVE, &mut d); }
}

/// True while what is in front is only a step between windows: Alt+Tab's switcher, Task View,
/// the hand-over Windows does while switching, or no window at all. The bar keeps what it was
/// doing through these, instead of flashing up for an instant between two fullscreen apps.
pub fn transient_foreground() -> bool {
    unsafe {
        let fg = GetForegroundWindow();
        if fg.is_invalid() { return true }
        let mut class = [0u16; 64];
        let n = GetClassNameW(fg, &mut class) as usize;
        let cls = String::from_utf16_lossy(&class[..n.min(64)]);
        matches!(cls.as_str(), "XamlExplorerHostIslandWindow" | "MultitaskingViewFrame" | "TaskSwitcherWnd" | "TaskSwitcherOverlayWnd" | "ForegroundStaging" | "Shell_TrayWnd")
    }
}

/// Whether a fullscreen app is in front, keeping `before` while the foreground is only passing
/// between windows (see [`transient_foreground`]).
pub fn fullscreen_now(before: bool) -> bool {
    if transient_foreground() { before } else { fullscreen_app_active() }
}

/// True while a fullscreen app or game covers the primary screen (the bar then steps back).
pub fn fullscreen_app_active() -> bool {
    use windows::Win32::UI::Shell::{SHQueryUserNotificationState, QUNS_BUSY, QUNS_PRESENTATION_MODE, QUNS_RUNNING_D3D_FULL_SCREEN};
    // Windows' own answer (it uses it to hold back notifications): a fullscreen app, video, game
    // or presentation is in front.
    if let Ok(s) = unsafe { SHQueryUserNotificationState() } {
        if s == QUNS_BUSY || s == QUNS_RUNNING_D3D_FULL_SCREEN || s == QUNS_PRESENTATION_MODE { return true }
    }
    unsafe {
        let fg = GetForegroundWindow();
        if fg.is_invalid() || fg == GetDesktopWindow() || fg == GetShellWindow() { return false }
        // A maximised window is not fullscreen, even when the taskbar is hidden and it fills the screen.
        if IsZoomed(fg).as_bool() { return false }
        let ex = GetWindowLongW(fg, GWL_STYLE) as u32;
        if ex & WS_CAPTION.0 == WS_CAPTION.0 { return false }
        let mut r = RECT::default();
        if GetWindowRect(fg, &mut r).is_err() { return false }
        let mut mi = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
        if !GetMonitorInfoW(MonitorFromWindow(fg, MONITOR_DEFAULTTOPRIMARY), &mut mi).as_bool() { return false }
        let m = mi.rcMonitor;
        r.left <= m.left && r.top <= m.top && r.right >= m.right && r.bottom >= m.bottom
    }
}

/// Puts the bar above or below other windows.
pub fn set_topmost(hwnd: HWND, on: bool) {
    let after = if on { HWND_TOPMOST } else { HWND_NOTOPMOST };
    unsafe { let _ = SetWindowPos(hwnd, Some(after), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE); }
}

pub fn close_window(hwnd: HWND) { unsafe { let _ = PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0)); } }

/// A plain Windows question box. Returns true for Yes/OK.
pub fn ask(title: &str, text: &str) -> bool {
    let (t, m) = (HSTRING::from(title), HSTRING::from(text));
    unsafe { MessageBoxW(None, &m, &t, MB_YESNO | MB_ICONQUESTION | MB_SETFOREGROUND) == IDYES }
}
pub fn tell(title: &str, text: &str) {
    let (t, m) = (HSTRING::from(title), HSTRING::from(text));
    unsafe { MessageBoxW(None, &m, &t, MB_OK | MB_ICONINFORMATION | MB_SETFOREGROUND); }
}

/// Local date and time: (weekday 0=Sunday, day, month 1-12, hour, minute).
/// Today's date: (year, month, day).
pub fn today() -> (i32, u32, u32) {
    let t = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
    (i32::from(t.wYear), u32::from(t.wMonth), u32::from(t.wDay))
}

pub fn local_time() -> (u16, u16, u16, u16, u16) {
    let t = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
    (t.wDayOfWeek, t.wDay, t.wMonth, t.wHour, t.wMinute)
}

// ───── quick settings ─────
/// Ronin's night light: a warmer screen on every display (strength 0 = the plain screen).
/// Returns false if Windows refused the colour change.
pub fn night_light(strength: u8) -> bool {
    use windows::Win32::Graphics::Gdi::{CreateDCW, DeleteDC, EnumDisplayDevicesW, DISPLAY_DEVICEW, DISPLAY_DEVICE_ATTACHED_TO_DESKTOP};
    use windows::Win32::UI::ColorSystem::SetDeviceGammaRamp;
    let ramp = ronin_core::night::ramp(strength);
    let mut ok = false;
    for i in 0..16u32 {
        let mut dd = DISPLAY_DEVICEW { cb: std::mem::size_of::<DISPLAY_DEVICEW>() as u32, ..Default::default() };
        if !unsafe { EnumDisplayDevicesW(PCWSTR::null(), i, &mut dd, 0) }.as_bool() { break }
        if dd.StateFlags.0 & DISPLAY_DEVICE_ATTACHED_TO_DESKTOP.0 == 0 { continue }
        unsafe {
            let dc = CreateDCW(PCWSTR::null(), PCWSTR(dd.DeviceName.as_ptr()), PCWSTR::null(), None);
            if dc.is_invalid() { continue }
            ok |= SetDeviceGammaRamp(dc, ramp.as_ptr() as *const c_void).as_bool();
            let _ = DeleteDC(dc);
        }
    }
    ok
}

/// How the screens are used, like Windows' "Project" choices.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Screens { PcOnly, Duplicate, Extend, SecondOnly }

pub fn set_screens(s: Screens) -> bool {
    use windows::Win32::Devices::Display::{SetDisplayConfig, SDC_APPLY, SDC_TOPOLOGY_CLONE, SDC_TOPOLOGY_EXTEND, SDC_TOPOLOGY_EXTERNAL, SDC_TOPOLOGY_INTERNAL};
    let t = match s { Screens::PcOnly => SDC_TOPOLOGY_INTERNAL, Screens::Duplicate => SDC_TOPOLOGY_CLONE, Screens::Extend => SDC_TOPOLOGY_EXTEND, Screens::SecondOnly => SDC_TOPOLOGY_EXTERNAL };
    unsafe { SetDisplayConfig(None, None, SDC_APPLY | t) == 0 }
}

/// Windows' own accessibility tools, run from System32.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tool { Magnifier, Keyboard, Narrator, Captions }

fn tool_file(t: Tool) -> std::path::PathBuf {
    let mut buf = [0u16; 260];
    let n = unsafe { windows::Win32::System::SystemInformation::GetSystemDirectoryW(Some(&mut buf)) } as usize;
    let dir = std::path::PathBuf::from(String::from_utf16_lossy(&buf[..n.min(buf.len())]));
    dir.join(match t { Tool::Magnifier => "Magnify.exe", Tool::Keyboard => "osk.exe", Tool::Narrator => "Narrator.exe", Tool::Captions => "LiveCaptions.exe" })
}

pub fn has_tool(t: Tool) -> bool { tool_file(t).is_file() }

/// The tool's window, if it is running (only the ones with a known window).
fn tool_window(t: Tool) -> Option<HWND> {
    let class = match t { Tool::Magnifier => w!("MagUIClass"), Tool::Keyboard => w!("OSKMainClass"), _ => return None };
    unsafe { FindWindowW(class, PCWSTR::null()).ok().filter(|h| !h.is_invalid()) }
}

pub fn tool_running(t: Tool) -> bool { tool_window(t).is_some() }

/// Starts a tool, or closes it when it is already running.
pub fn toggle_tool(t: Tool) {
    if let Some(h) = tool_window(t) { close_window(h); return }
    let f = tool_file(t);
    if !f.is_file() { return }
    unsafe { let _ = windows::Win32::UI::Shell::ShellExecuteW(None, w!("open"), &HSTRING::from(f.as_os_str()), None, None, SW_SHOWNORMAL); }
}

pub fn sticky_keys() -> bool {
    use windows::Win32::UI::Accessibility::{SKF_STICKYKEYSON, STICKYKEYS};
    let mut sk = STICKYKEYS { cbSize: std::mem::size_of::<STICKYKEYS>() as u32, ..Default::default() };
    unsafe { let _ = SystemParametersInfoW(SPI_GETSTICKYKEYS, sk.cbSize, Some(&mut sk as *mut STICKYKEYS as *mut c_void), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0)); }
    sk.dwFlags.contains(SKF_STICKYKEYSON)
}

pub fn set_sticky_keys(on: bool) {
    use windows::Win32::UI::Accessibility::{SKF_STICKYKEYSON, STICKYKEYS, STICKYKEYS_FLAGS};
    let mut sk = STICKYKEYS { cbSize: std::mem::size_of::<STICKYKEYS>() as u32, ..Default::default() };
    unsafe {
        let _ = SystemParametersInfoW(SPI_GETSTICKYKEYS, sk.cbSize, Some(&mut sk as *mut STICKYKEYS as *mut c_void), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0));
        sk.dwFlags = if on { STICKYKEYS_FLAGS(sk.dwFlags.0 | SKF_STICKYKEYSON.0) } else { STICKYKEYS_FLAGS(sk.dwFlags.0 & !SKF_STICKYKEYSON.0) };
        let _ = SystemParametersInfoW(SPI_SETSTICKYKEYS, sk.cbSize, Some(&mut sk as *mut STICKYKEYS as *mut c_void), SPIF_UPDATEINIFILE | SPIF_SENDCHANGE);
    }
}

/// Opens Ronin Bar's newest release page in the browser (the only web page the bar opens).
pub fn open_releases_page() {
    let url = HSTRING::from(ronin_core::update::RELEASES_PAGE);
    unsafe { let _ = windows::Win32::UI::Shell::ShellExecuteW(None, w!("open"), &url, None, None, SW_SHOWNORMAL); }
}

/// Windows features that have no public switch: Ronin opens Windows' own screen for them.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Uri { Cast, Snip }

pub fn open_uri(u: Uri) {
    let uri = match u { Uri::Cast => w!("ms-settings-connectabledevices:devicediscovery"), Uri::Snip => w!("ms-screenclip:") };
    unsafe { let _ = windows::Win32::UI::Shell::ShellExecuteW(None, w!("open"), uri, None, None, SW_SHOWNORMAL); }
}
