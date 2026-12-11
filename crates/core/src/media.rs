//! Media playing anywhere on the PC (music, videos, films): the maths behind a smooth, in-sync
//! progress bar, time labels, and a readable name for the app that plays it. No Windows code
//! here, so it is tested on any machine.
use std::time::Duration;

/// Where playback is now, from where the app last said it was and how long ago it said so.
/// While playing, the position moves on with the clock (so the bar glides instead of jumping
/// between the app's reports); it never goes past the end.
pub fn position_now(reported: Duration, since_report: Duration, playing: bool, end: Duration) -> Duration {
    let p = if playing { reported.saturating_add(since_report) } else { reported };
    if end.is_zero() { p } else { p.min(end) }
}

/// Windows writes moments as 100-nanosecond steps since 1 Jan 1601; this is how long ago that
/// moment was, given now in the same steps (0 if the clocks disagree).
pub fn ago(then_ticks: i64, now_ticks: i64) -> Duration {
    let d = now_ticks.saturating_sub(then_ticks);
    if d <= 0 { Duration::ZERO } else { Duration::from_nanos((d as u64).saturating_mul(100)) }
}

/// Now, in Windows' 100-nanosecond steps since 1601, from seconds since 1970.
pub fn ticks_from_unix(since_1970: Duration) -> i64 {
    const EPOCH_DIFF: i64 = 116_444_736_000_000_000; // 1601 → 1970
    let elapsed = since_1970.as_nanos() / 100;
    let max_elapsed = (i64::MAX - EPOCH_DIFF) as u128;
    EPOCH_DIFF + elapsed.min(max_elapsed) as i64
}

/// "3:07", or "1:02:09" for an hour or more.
pub fn time_label(d: Duration) -> String {
    let s = d.as_secs();
    if s >= 3600 { format!("{}:{:02}:{:02}", s / 3600, s % 3600 / 60, s % 60) } else { format!("{}:{:02}", s / 60, s % 60) }
}

/// A readable name for the app playing, from Windows' app id:
/// "SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify" → "Spotify", "Brave" → "Brave",
/// "Chrome" / "MSEdge" → "Chrome" / "Edge", "C:\…\vlc.exe" → "VLC".
pub fn app_name(app_id: &str) -> String {
    let id = app_id.trim();
    let low = id.to_ascii_lowercase();
    for (key, name) in [("spotify", "Spotify"), ("msedge", "Edge"), ("chrome", "Chrome"), ("brave", "Brave"), ("firefox", "Firefox"),
                        ("vlc", "VLC"), ("zunemusic", "Media Player"), ("zunevideo", "Films & TV"), ("applemusic", "Apple Music"),
                        ("netflix", "Netflix"), ("opera", "Opera"), ("youtube", "YouTube")] {
        if low.contains(key) { return name.to_string() }
    }
    let last = id.rsplit(['\\', '/', '!']).next().unwrap_or(id);
    let last = last.strip_suffix(".exe").or_else(|| last.strip_suffix(".EXE")).unwrap_or(last);
    let last = last.rsplit('.').next().unwrap_or(last);
    let clean: String = last.chars().filter(|c| !c.is_control()).take(24).collect();
    if clean.is_empty() { "Media".to_string() } else { clean }
}

/// Where the clock's pill and the media notch go on a top or bottom bar.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Notch {
    /// Left edge of the pill.
    pub left: f32,
    /// Width of the clock part (it eases down to the time alone on a tight bar).
    pub clock_w: f32,
    /// Full width of the media part (0 when there is no room for it at all).
    pub media_w: f32,
    /// The clock shows only the time, without the date.
    pub compact: bool,
}

pub const CLOCK_W: f32 = 170.0;
pub const CLOCK_COMPACT_W: f32 = 72.0;
pub const MEDIA_W: f32 = 260.0;
/// The smallest media part worth showing (the picture and the moving bars).
pub const MEDIA_MIN: f32 = 56.0;
/// Below this much room for the title the clock drops its date.
pub const MEDIA_MIN_FULL: f32 = 150.0;
/// The notch never moves left of the Ronin mark and one dock slot.
pub const NOTCH_LEFT_MIN: f32 = 110.0;

/// Places the pill on a bar running from `bar_left` to `bar_right`, with the controls starting at
/// `ctrl_left` (infinite before they have been laid out), while the notch is `grow` (0 to 1) open.
/// The pill stays centred when it fits; otherwise it moves left, as the dock gives way, and never
/// reaches the controls.
pub fn place_notch(bar_left: f32, bar_right: f32, ctrl_left: f32, grow: f32) -> Notch {
    let right = if ctrl_left.is_finite() { (ctrl_left - 10.0).min(bar_right) } else { bar_right };
    let left_limit = bar_left + NOTCH_LEFT_MIN;
    let space = (right - left_limit).max(0.0);
    let tight = space < CLOCK_W + MEDIA_MIN_FULL;
    let media_w = (space - if tight { CLOCK_COMPACT_W } else { CLOCK_W }).clamp(0.0, MEDIA_W);
    let media_w = if media_w < MEDIA_MIN { 0.0 } else { media_w };
    let grow = if media_w > 0.0 { grow.clamp(0.0, 1.0) } else { 0.0 };
    let clock_w = if tight { CLOCK_W + (CLOCK_COMPACT_W - CLOCK_W) * grow } else { CLOCK_W };
    let w = clock_w + media_w * grow;
    let mut left = (bar_left + bar_right) / 2.0 - w / 2.0;
    if grow > 0.0 { left = left.min(right - w).max(left_limit); }
    Notch { left, clock_w, media_w, compact: tight && grow > 0.5 }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn position_moves_while_playing_only() {
        let s = Duration::from_secs;
        assert_eq!(position_now(s(30), s(2), true, s(200)), s(32));
        assert_eq!(position_now(s(30), s(2), false, s(200)), s(30));
        assert_eq!(position_now(s(199), s(5), true, s(200)), s(200));   // never past the end
        assert_eq!(position_now(s(10), s(5), true, Duration::ZERO), s(15)); // live stream: no end known
        assert_eq!(position_now(Duration::MAX, Duration::MAX, true, Duration::ZERO), Duration::MAX);
    }

    #[test]
    fn windows_time() {
        assert_eq!(ago(100, 100 + 10_000_000), Duration::from_secs(1));
        assert_eq!(ago(200, 100), Duration::ZERO);
        assert_eq!(ticks_from_unix(Duration::ZERO), 116_444_736_000_000_000);

        // A future timestamp is inconsistent with "now", so it must produce no elapsed time.
        assert_eq!(ago(i64::MAX, 0), Duration::ZERO);
        // The largest positive tick delta must saturate instead of overflowing nanoseconds.
        assert_eq!(ago(i64::MIN, i64::MAX), Duration::from_nanos(u64::MAX));
        assert_eq!(ticks_from_unix(Duration::MAX), i64::MAX);
    }

    #[test]
    fn labels() {
        assert_eq!(time_label(Duration::from_secs(187)), "3:07");
        assert_eq!(time_label(Duration::from_secs(3729)), "1:02:09");
        assert_eq!(time_label(Duration::ZERO), "0:00");
    }

    #[test]
    fn app_names() {
        assert_eq!(app_name("SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify"), "Spotify");
        assert_eq!(app_name("MSEdge"), "Edge");
        assert_eq!(app_name(r"C:\Program Files\VideoLAN\VLC\vlc.exe"), "VLC");
        assert_eq!(app_name("Microsoft.ZuneMusic_8wekyb3d8bbwe!Microsoft.ZuneMusic"), "Media Player");
        assert_eq!(app_name("SomeVendor.CoolPlayer"), "CoolPlayer");
        assert_eq!(app_name(""), "Media");
    }

    #[test]
    fn notch_fits_every_common_screen() {
        // (logical width, width of the controls at the end of the bar)
        for (w, ctrl) in [(1280.0, 490.0), (1366.0, 490.0), (1440.0, 560.0), (1536.0, 490.0), (1920.0, 490.0), (2560.0, 560.0), (1024.0, 490.0)] {
            let ctrl_left = w - ctrl;
            let n = place_notch(0.0, w, ctrl_left, 1.0);
            assert!(n.media_w >= MEDIA_MIN, "no notch at {w}px");
            let right = n.left + n.clock_w + n.media_w;
            assert!(right <= ctrl_left - 10.0 + 0.01, "notch runs into the controls at {w}px");
            assert!(n.left >= NOTCH_LEFT_MIN, "notch covers the Ronin mark at {w}px");
        }
    }

    #[test]
    fn notch_stays_centred_when_it_fits() {
        let n = place_notch(0.0, 1920.0, 1430.0, 1.0);
        assert_eq!((n.clock_w, n.media_w, n.compact), (CLOCK_W, MEDIA_W, false));
        assert_eq!(n.left + (CLOCK_W + MEDIA_W) / 2.0, 960.0);
        // Closed, or before the controls are known: the clock alone, centred.
        assert_eq!(place_notch(0.0, 1920.0, f32::INFINITY, 0.0).left, 960.0 - CLOCK_W / 2.0);
    }

    #[test]
    fn notch_moves_left_and_drops_the_date_when_tight() {
        let n = place_notch(0.0, 1280.0, 790.0, 1.0);
        assert!(n.left < 640.0 - (n.clock_w + n.media_w) / 2.0);
        let n = place_notch(0.0, 700.0, 400.0, 1.0);
        assert!(n.compact && n.clock_w == CLOCK_COMPACT_W && n.media_w >= MEDIA_MIN);
        // No room at all: no notch, the clock stays as it is.
        let n = place_notch(0.0, 300.0, 200.0, 1.0);
        assert_eq!((n.media_w, n.compact), (0.0, false));
    }
}
