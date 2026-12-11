//! Ronin Bar core: everything that needs no window or Windows API, so it is unit-tested on
//! any machine. No `unsafe` code is allowed in this crate.
#![forbid(unsafe_code)]

pub mod art;
pub mod bluetooth;
pub mod calendar;
pub mod dock;
pub mod edge;
pub mod github;
pub mod launcher;
pub mod media;
pub mod pomodoro;
pub mod night;
pub mod notify;
pub mod settings;
pub mod theme;
pub mod update;
pub mod wallhaven;
pub mod wifi;

/// CPU use in percent between two samples of Windows' (idle, kernel, user) time counters.
/// Kernel time includes idle time.
pub fn cpu_percent(prev: (u64, u64, u64), now: (u64, u64, u64)) -> u8 {
    // Windows' kernel counter includes idle time. Use u128 for the combined deltas and
    // percentage multiplication: valid u64 samples can overflow both operations.
    let idle = now.0.saturating_sub(prev.0) as u128;
    let total = now.1.saturating_sub(prev.1) as u128
        + now.2.saturating_sub(prev.2) as u128;
    if total == 0 { return 0; }
    let idle = idle.min(total);
    ((total - idle) * 100 / total).min(100) as u8
}

#[cfg(test)]
mod tests {
    #[test]
    fn cpu_percent() {
        assert_eq!(super::cpu_percent((0, 0, 0), (75, 80, 20)), 25);   // 100 ticks, 75 idle
        assert_eq!(super::cpu_percent((0, 0, 0), (0, 0, 0)), 0);       // no time passed
        assert_eq!(super::cpu_percent((10, 10, 10), (5, 5, 5)), 0);    // counters went backwards
        assert_eq!(super::cpu_percent((0, 0, 0), (0, 50, 50)), 100);
        // Full-width Windows counters must not overflow while adding or scaling deltas.
        assert_eq!(super::cpu_percent((0, 0, 0), (u64::MAX, u64::MAX, u64::MAX)), 50);
        assert_eq!(super::cpu_percent((0, 0, 0), (u64::MAX, 0, u64::MAX)), 0);
        // A malformed sample cannot report more than 100% idle.
        assert_eq!(super::cpu_percent((0, 0, 0), (100, 50, 50)), 0);
    }
}
