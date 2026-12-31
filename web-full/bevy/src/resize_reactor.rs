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

#[cfg(test)]
mod tests {
    use super::*;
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
