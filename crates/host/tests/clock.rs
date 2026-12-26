use std::time::{Duration, Instant};

use dt_host::{Clock, ClockError, SavedClock, TimeControl};
use dt_protocol::Side::{self, Black, Red};
use dt_rules::{Color, Position};
use serde_json::{from_value, json, to_value};

fn ms(n: u64) -> Duration {
    Duration::from_millis(n)
}

fn secs(n: u64) -> Duration {
    Duration::from_secs(n)
}

fn started(control: TimeControl) -> (Clock, Instant) {
    let t0 = Instant::now();
    let mut clock = Clock::new(control, Red);
    clock.start(t0).unwrap();
    (clock, t0)
}

#[test]
fn presets() {
    for (control, base, increment) in [
        (TimeControl::STANDARD, 3600, 30),
        (TimeControl::RAPID, 600, 5),
        (TimeControl::BLITZ, 300, 3),
    ] {
        assert_eq!(
            (control.base_s.get(), control.increment_s),
            (base, increment)
        );
        let clock = Clock::new(control, Red);
        assert!(!clock.is_running());
        for side in [Red, Black] {
            assert_eq!(clock.remaining(side, Instant::now()), secs(base.into()));
        }
    }
}

#[test]
fn only_the_side_to_move_loses_time() {
    let (mut clock, t0) = started(TimeControl::BLITZ);
    clock.press(t0 + secs(10)).unwrap();
    assert_eq!(clock.turn(), Black);
    clock.press(t0 + secs(30)).unwrap();
    assert_eq!(clock.turn(), Red);
    let now = t0 + secs(31);
    assert_eq!(clock.remaining(Red, now), secs(300 - 10 + 3 - 1));
    assert_eq!(clock.remaining(Black, now), secs(300 - 20 + 3));
}

#[test]
fn time_runs_out_exactly_at_the_deadline() {
    let (clock, t0) = started(TimeControl::BLITZ);
    let deadline = clock.deadline().unwrap();
    assert_eq!(deadline, t0 + secs(300));

    let mut in_time = clock;
    let last = deadline - ms(1);
    assert_eq!(in_time.timed_out(last), None);
    in_time.press(last).unwrap();
    assert_eq!(in_time.remaining(Red, last), ms(3001));

    // Nước đến đúng lúc hết giờ bị từ chối, không được cộng giây để sống lại.
    let mut late = clock;
    assert_eq!(late.timed_out(deadline), Some(Red));
    let lost = Err(ClockError::TimedOut(Red));
    assert_eq!(late.press(deadline), lost);
    assert_eq!(late.stop(deadline), lost);
    assert_eq!(late.start(deadline), lost);
    assert_eq!(late.set_turn(Black, deadline), lost);
    assert_eq!(late, clock);
}

#[test]
fn pause_stops_both_clocks() {
    let (mut clock, t0) = started(TimeControl::RAPID);
    clock.stop(t0 + secs(40)).unwrap();
    let later = t0 + secs(40 + 3600);
    assert_eq!(clock.remaining(Red, later), secs(560));
    assert_eq!(clock.remaining(Black, later), secs(600));
    assert_eq!(clock.deadline(), None);
    assert_eq!(clock.press(later), Err(ClockError::Stopped));

    clock.start(later).unwrap();
    clock.start(later + secs(5)).unwrap();
    assert_eq!(clock.remaining(Red, later + secs(10)), secs(550));
}

#[test]
fn undo_does_not_refund_time() {
    let (mut clock, t0) = started(TimeControl::BLITZ);
    clock.press(t0 + secs(20)).unwrap();
    let now = t0 + secs(25);
    clock.set_turn(Red, now).unwrap();
    assert_eq!(clock.remaining(Red, now), secs(283));
    assert_eq!(clock.remaining(Black, now), secs(295));
    assert_eq!(clock.remaining(Red, now + secs(1)), secs(282));
}

#[test]
fn an_earlier_now_never_charges_twice() {
    let (mut clock, t0) = started(TimeControl::BLITZ);
    clock.press(t0 + secs(10)).unwrap();
    clock.press(t0 + secs(8)).unwrap();
    assert_eq!(clock.remaining(Red, t0 + secs(12)), secs(291));
    assert_eq!(clock.remaining(Black, t0 + secs(12)), secs(303));
}

#[test]
fn saved_clock_loads_stopped() {
    let (mut clock, t0) = started(TimeControl::BLITZ);
    clock.press(t0 + secs(10)).unwrap();
    let now = t0 + secs(12) + Duration::from_micros(400);
    let row = json!({
        "control": {"base_s": 300, "increment_s": 3},
        "red_ms": 293000, "black_ms": 298000, "turn": "black"
    });
    assert_eq!(to_value(clock.save(now)).unwrap(), row);

    let loaded = Clock::from(from_value::<SavedClock>(row.clone()).unwrap());
    assert!(!loaded.is_running());
    assert_eq!(to_value(loaded.save(now + secs(999))).unwrap(), row);

    // Còn dưới 1 ms vẫn là còn giờ.
    let (clock, t0) = started(TimeControl::BLITZ);
    let last = t0 + secs(300) - Duration::from_nanos(1);
    assert_eq!(clock.save(last).red_ms, 1);
    assert_eq!(clock.save(t0 + secs(300)).red_ms, 0);

    for bad in [
        json!({"base_s": 0, "increment_s": 3}),
        json!({"base_s": 300, "increment_s": -1}),
        json!({"base_s": 300}),
    ] {
        assert!(from_value::<TimeControl>(bad).is_err());
    }
}

/// Đi một ván cờ chớp bằng luật thật: đồng hồ và luật phải luôn cùng lượt.
#[test]
fn blitz_game_follows_the_rules_crate() {
    let side = |pos: &Position| match pos.turn() {
        Color::Red => Side::Red,
        Color::Black => Side::Black,
    };
    let mut pos = Position::initial();
    let (mut clock, mut now) = started(TimeControl::BLITZ);
    for mv in ["h2e2", "h7e7", "b0c2", "b9c7"] {
        now += secs(2);
        assert_eq!(clock.timed_out(now), None);
        pos.try_make(mv.parse().unwrap()).unwrap();
        clock.press(now).unwrap();
        assert_eq!(clock.turn(), side(&pos));
    }
    // Nghĩ nhanh hơn số giây cộng thì giờ tăng lên.
    assert_eq!(clock.remaining(Red, now), secs(302));
    assert_eq!(clock.remaining(Black, now), secs(302));
    assert_eq!(clock.timed_out(now + secs(302)), Some(side(&pos)));
}
