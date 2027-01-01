//! Bounded reactor bridge for inactive, mismatched physical surface sizes.
//! Does not render, acknowledge, resize or read any game state.
use std::time::Duration;

#[derive(Default)]
pub struct ResizePoll {
    target: Option<(u32, u32)>,
    started: Duration,
}

impl ResizePoll {
    pub fn waiting(
        &mut self,
        requested: Option<(u32, u32)>,
        physical: Option<(u32, u32)>,
        now: Duration,
    ) -> bool {
        if self.target != requested {
            self.target = requested;
            self.started = now;
        }
        requested.is_some()
            && physical != requested
            && now.saturating_sub(self.started) < Duration::from_secs(2)
    }
}

/// Real redraw chain only while an active frame/cache is pending. Inactive
/// resizing relies on bounded JS probes and actual window events.
pub fn reactor_plan(pending: bool, resizing: bool) -> (Duration, bool, bool) {
    (Duration::MAX, pending || resizing, pending)
}
/// One outstanding proxy wake until the actual app update consumes the latest
/// pending scene. Browser probes may replace the data but cannot repeatedly
/// cancel its queued redraw. A failed proxy request is never latched.
#[derive(Default)]
pub struct WakeLatch {
    outstanding: bool,
    requests: u32,
    coalesced: u32,
    consumed: u32,
}
impl WakeLatch {
    pub fn request(&mut self, wake: impl FnOnce() -> bool) -> bool {
        if self.outstanding {
            self.coalesced = self.coalesced.saturating_add(1);
            return true;
        }
        self.requests = self.requests.saturating_add(1);
        self.outstanding = wake();
        self.outstanding
    }
    pub fn consumed(&mut self) {
        self.outstanding = false;
        self.consumed = self.consumed.saturating_add(1);
    }
    pub fn diagnostics(&self) -> [u32; 4] {
        [
            self.outstanding as u32,
            self.requests,
            self.coalesced,
            self.consumed,
        ]
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn latest_scene_overwrites_without_replacing_outstanding_wake() {
        let mut l = WakeLatch::default();
        assert!(l.request(|| true));
        for _ in 0..8 {
            assert!(l.request(|| panic!("duplicate wake")));
        }
        assert_eq!(l.diagnostics(), [1, 1, 8, 0]);
        l.consumed();
        assert!(!l.request(|| false));
        assert!(l.request(|| true));
        assert_eq!(l.diagnostics(), [1, 3, 8, 1]);
    }
    fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }
    #[test]
    fn no_idle_poll_and_same_target_budget_cannot_restart() {
        let mut p = ResizePoll::default();
        let old = Some((491, 520));
        let new = Some((636, 674));
        assert!(!p.waiting(None, old, ms(0)));
        assert!(!p.waiting(old, old, ms(1)));
        assert!(p.waiting(new, old, ms(100)));
        assert!(p.waiting(new, old, ms(2099)));
        assert!(!p.waiting(new, old, ms(2100)));
        assert!(!p.waiting(new, new, ms(2200)));
        assert!(!p.waiting(new, old, ms(2300)));
        assert!(!p.waiting(new, old, ms(32000)));
    }
    #[test]
    fn no_self_timer_or_unconditional_window_events() {
        assert_eq!(reactor_plan(true, false), (Duration::MAX, true, true));
        assert_eq!(reactor_plan(false, true), (Duration::MAX, true, false));
        assert_eq!(reactor_plan(false, false), (Duration::MAX, false, false));
        assert_eq!(reactor_plan(true, true), (Duration::MAX, true, true));
    }
    #[test]
    fn matching_geometry_and_active_epoch_stop_polling() {
        let mut p = ResizePoll::default();
        let a = Some((491, 520));
        let b = Some((636, 674));
        assert!(p.waiting(b, a, ms(0)));
        assert!(!p.waiting(b, b, ms(1000)));
        assert!(!p.waiting(None, b, ms(1001)));
        assert!(p.waiting(a, b, ms(1002)));
        assert!(!p.waiting(a, a, ms(1100)));
        assert!(!p.waiting(a, a, ms(32000)));
    }
}
