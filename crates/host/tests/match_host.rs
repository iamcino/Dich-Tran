use std::time::{Duration, Instant};

use dt_host::{MatchHost, MemoryJournal, TimeControl};
use dt_protocol::{Command, Side, Status};
use serde_json::{from_str, json, to_value};

#[test]
fn first_move_h2e2_is_idempotent() {
    let now = Instant::now();
    let mut host = MatchHost::new(
        "DT01".to_owned().try_into().unwrap(),
        TimeControl::RAPID,
        true,
        MemoryJournal::default(),
        now,
    )
    .unwrap();
    let red = host.local_seat(Side::Red);
    let command: Command = from_str(
        r#"{"v":1,"op":"move","match_id":"DT01","expected_rev":0,"request_id":"sample-01","move":"h2e2"}"#,
    )
    .unwrap();
    let first = host
        .execute(&red, &command, now + Duration::from_secs(2))
        .unwrap();
    assert_eq!(
        to_value(&first).unwrap(),
        json!({"ok":true,"applied_rev":1,"request_id":"sample-01"})
    );
    let state = host.snapshot();
    assert_eq!(state.rev, 1);
    assert_eq!(state.ply, 1);
    assert_eq!(state.turn, Side::Black);
    assert_eq!(state.status, Status::Active);
    assert_eq!(state.legal.len(), 45);
    let saved = host.clock().save(now + Duration::from_secs(2));
    assert_eq!(saved.red_ms, 603_000);
    let duplicate = host
        .execute(&red, &command, now + Duration::from_secs(3))
        .unwrap();
    assert_eq!(duplicate, first);
    assert_eq!(host.snapshot().rev, 1);
    assert_eq!(
        host.clock().save(now + Duration::from_secs(3)).red_ms,
        603_000
    );
}

fn command(id: &str, rev: u64, op: &str, mv: Option<&str>) -> Command {
    let mut value = json!({"v":1,"op":op,"match_id":"DT01","expected_rev":rev,"request_id":id});
    if let Some(mv) = mv {
        value["move"] = json!(mv);
    }
    serde_json::from_value(value).unwrap()
}

#[test]
fn dt01_matches_every_contract_state() {
    let now = Instant::now();
    let mut host = MatchHost::new(
        "DT01".to_owned().try_into().unwrap(),
        TimeControl::RAPID,
        true,
        MemoryJournal::default(),
        now,
    )
    .unwrap();
    let fixtures: Vec<dt_protocol::Snapshot> =
        from_str(include_str!("../../../contracts/states.json")).unwrap();
    let actions = [
        (Side::Red, "move", Some("h2e2")),
        (Side::Black, "move", Some("h7e7")),
        (Side::Red, "move", Some("b0c2")),
        (Side::Black, "move", Some("b9c7")),
        (Side::Red, "pause", None),
        (Side::Red, "resume", None),
    ];
    assert_eq!(host.snapshot(), &fixtures[0]);
    for (i, (side, op, mv)) in actions.into_iter().enumerate() {
        let c = command(&format!("sample-{:02}", i + 1), i as u64, op, mv);
        let receipt = host
            .execute(
                &host.local_seat(side),
                &c,
                now + Duration::from_secs(i as u64 + 1),
            )
            .unwrap();
        assert_eq!(receipt.applied_rev, Some(i as u64 + 1));
        // The fixture pauses for agent_offline; M1 uses a manual local pause.
        // Compare every board/turn/history/status/check/legal field without
        // claiming a nonexistent agent has disconnected.
        let mut expected = fixtures[i + 1].clone();
        if expected.status == Status::Paused {
            assert_eq!(expected.reason.as_deref(), Some("agent_offline"));
            expected.reason = None;
        }
        assert_eq!(host.snapshot(), &expected);
    }
}

#[test]
fn invalid_actions_preserve_state_and_receipts_are_scoped_by_identity() {
    use dt_protocol::ErrorCode::*;
    let now = Instant::now();
    let mut host = MatchHost::new(
        "DT01".to_owned().try_into().unwrap(),
        TimeControl::RAPID,
        true,
        MemoryJournal::default(),
        now,
    )
    .unwrap();
    let red = host.local_seat(Side::Red);
    let black = host.local_seat(Side::Black);
    let viewer = host.spectator();
    let first = command("r1", 0, "move", Some("h2e2"));
    let initial = host.snapshot().clone();
    assert_eq!(
        host.execute(&viewer, &first, now).unwrap().error,
        Some(Forbidden)
    );
    assert_eq!(
        host.execute(&black, &first, now).unwrap().error,
        Some(WrongTurn)
    );
    let illegal = command("bad", 0, "move", Some("a0i9"));
    assert_eq!(
        host.execute(&red, &illegal, now).unwrap().error,
        Some(IllegalMove)
    );
    assert_eq!(host.snapshot(), &initial);
    assert_eq!(
        host.execute(&red, &first, now).unwrap().applied_rev,
        Some(1)
    );
    assert_eq!(
        host.execute(&black, &first, now).unwrap().error,
        Some(WrongTurn)
    );
    let changed = command("r1", 1, "pause", None);
    assert_eq!(
        host.execute(&red, &changed, now).unwrap().error,
        Some(IdConflict)
    );
    let stale = command("stale", 0, "move", Some("h7e7"));
    assert_eq!(
        host.execute(&black, &stale, now).unwrap().error,
        Some(StaleRev)
    );
    assert!(
        host.execute(&red, &command("pause", 1, "pause", None), now)
            .unwrap()
            .ok
    );
    assert_eq!(
        host.execute(&black, &command("paused", 2, "move", Some("h7e7")), now)
            .unwrap()
            .error,
        Some(Paused)
    );
    assert!(
        host.execute(&black, &command("resign", 2, "resign", None), now)
            .unwrap()
            .ok
    );
    assert_eq!(host.snapshot().winner, Some(dt_protocol::Winner::Red));
    assert_eq!(
        host.execute(&red, &command("finished", 3, "resume", None), now)
            .unwrap()
            .error,
        Some(Finished)
    );
}

#[test]
fn deadline_race_and_undo_do_not_refund_time() {
    use dt_protocol::ErrorCode::Finished;
    let now = Instant::now();
    let id = || "DT01".to_owned().try_into().unwrap();
    let mut host = MatchHost::new(
        id(),
        TimeControl::BLITZ,
        true,
        MemoryJournal::default(),
        now,
    )
    .unwrap();
    let red = host.local_seat(Side::Red);
    let deadline = host.deadline().unwrap();
    let c = command("late", 0, "move", Some("h2e2"));
    assert_eq!(
        host.execute(&red, &c, deadline).unwrap().error,
        Some(Finished)
    );
    assert_eq!(host.snapshot().rev, 1);
    assert_eq!(host.snapshot().ply, 0);
    assert_eq!(host.snapshot().reason.as_deref(), Some("timeout"));
    assert_eq!(host.snapshot().winner, Some(dt_protocol::Winner::Black));
    assert!(!host.expire(deadline + Duration::from_secs(10)).unwrap());
    assert_eq!(
        host.journal()
            .entries()
            .iter()
            .filter(|e| matches!(e.event, Some(dt_host::Event::Timeout { .. })))
            .count(),
        1
    );
    assert_eq!(host.clock().save(deadline).red_ms, 0);

    let mut on_time = MatchHost::new(
        id(),
        TimeControl::BLITZ,
        true,
        MemoryJournal::default(),
        now,
    )
    .unwrap();
    let c = command("early", 0, "move", Some("h2e2"));
    assert!(
        on_time
            .execute(
                &on_time.local_seat(Side::Red),
                &c,
                deadline - Duration::from_millis(1)
            )
            .unwrap()
            .ok
    );
    assert!(!on_time.expire(deadline).unwrap());
    assert_eq!(on_time.snapshot().rev, 1);

    let mut undo = MatchHost::new(
        id(),
        TimeControl::BLITZ,
        true,
        MemoryJournal::default(),
        now,
    )
    .unwrap();
    let red = undo.local_seat(Side::Red);
    let t1 = now + Duration::from_secs(20);
    assert!(
        undo.execute(&red, &command("move", 0, "move", Some("h2e2")), t1)
            .unwrap()
            .ok
    );
    let t2 = t1 + Duration::from_secs(5);
    assert!(
        undo.execute(&red, &command("undo", 1, "undo", None), t2)
            .unwrap()
            .ok
    );
    assert_eq!(undo.snapshot().rev, 2);
    assert_eq!(undo.snapshot().ply, 0);
    assert_eq!(undo.snapshot().turn, Side::Red);
    let clock = undo.clock().save(t2);
    assert_eq!((clock.red_ms, clock.black_ms), (283_000, 295_000));
}

#[test]
fn restore_replays_log_preserves_receipt_and_pauses_without_charging_closed_time() {
    let now = Instant::now();
    let mut host = MatchHost::new(
        "DT01".to_owned().try_into().unwrap(),
        TimeControl::RAPID,
        true,
        MemoryJournal::default(),
        now,
    )
    .unwrap();
    let c = command("persist", 0, "move", Some("h2e2"));
    let t1 = now + Duration::from_millis(2345);
    let receipt = host.execute(&host.local_seat(Side::Red), &c, t1).unwrap();
    let committed = host.snapshot().clone();
    let saved = host.clock().save(t1);
    let entries = host.journal().entries().to_vec();
    let much_later = now + Duration::from_secs(60 * 60);
    let mut restored = MatchHost::restore(
        MemoryJournal::from_entries(entries.clone()),
        &entries,
        much_later,
    )
    .unwrap();
    assert_eq!(restored.snapshot().rev, 2);
    assert_eq!(restored.snapshot().status, Status::Paused);
    assert_eq!(restored.snapshot().board, committed.board);
    assert_eq!(restored.snapshot().history, committed.history);
    assert_eq!(restored.clock().save(much_later), saved);
    assert!(!restored.clock().is_running());
    assert_eq!(
        restored
            .execute(&restored.local_seat(Side::Red), &c, much_later)
            .unwrap(),
        receipt
    );
    assert_eq!(restored.snapshot().rev, 2);
    let mut broken = entries.clone();
    broken[1].snapshot.history.clear();
    assert!(MatchHost::restore(
        MemoryJournal::from_entries(broken.clone()),
        &broken,
        much_later
    )
    .is_err());
    let mut bad_clock = entries;
    bad_clock[1].clock.black_ms += 1;
    assert!(MatchHost::restore(
        MemoryJournal::from_entries(bad_clock.clone()),
        &bad_clock,
        much_later
    )
    .is_err());
    assert!(
        restored
            .execute(
                &restored.local_seat(Side::Black),
                &command("resume", 2, "resume", None),
                much_later
            )
            .unwrap()
            .ok
    );
    assert!(
        restored
            .execute(
                &restored.local_seat(Side::Black),
                &command("resign", 3, "resign", None),
                much_later + Duration::from_secs(1)
            )
            .unwrap()
            .ok
    );
    let entries = restored.journal().entries().to_vec();
    let ended = MatchHost::restore(
        MemoryJournal::from_entries(entries.clone()),
        &entries,
        much_later,
    )
    .unwrap();
    assert_eq!(ended.snapshot(), restored.snapshot());
    assert_eq!(ended.snapshot().rev, 4);
    assert!(!ended.clock().is_running());
}

#[test]
fn actual_queue_serializes_conflicting_revisions_and_times_out_without_input() {
    use std::num::NonZeroU32;
    let now = Instant::now();
    let control = TimeControl {
        base_s: NonZeroU32::new(1).unwrap(),
        increment_s: 0,
    };
    let host = MatchHost::new(
        "DT01".to_owned().try_into().unwrap(),
        control,
        true,
        MemoryJournal::default(),
        now,
    )
    .unwrap();
    let actor = dt_host::MatchActor::spawn(host);
    let red = actor.seat(Side::Red);
    let a = actor.submit(red.clone(), command("a", 0, "move", Some("h2e2")));
    let b = actor.submit(red, command("b", 0, "move", Some("b0c2")));
    assert!(a.recv_timeout(Duration::from_secs(2)).unwrap().unwrap().ok);
    assert_eq!(
        b.recv_timeout(Duration::from_secs(2))
            .unwrap()
            .unwrap()
            .error,
        Some(dt_protocol::ErrorCode::StaleRev)
    );
    let initial = actor
        .updates()
        .recv_timeout(Duration::from_secs(2))
        .unwrap();
    let first = actor
        .updates()
        .recv_timeout(Duration::from_secs(2))
        .unwrap();
    let timeout = actor
        .updates()
        .recv_timeout(Duration::from_secs(3))
        .unwrap();
    assert_eq!((initial.rev, first.rev, timeout.rev), (0, 1, 2));
    assert_eq!(timeout.reason.as_deref(), Some("timeout"));
    assert_eq!(timeout.winner, Some(dt_protocol::Winner::Red));
    assert_eq!(timeout.ply, 1);
    assert!(actor.updates().try_recv().is_err());
}

#[derive(Default)]
struct FailJournal {
    entries: Vec<dt_host::JournalEntry>,
}
impl dt_host::Journal for FailJournal {
    type Error = std::io::Error;
    fn append(&mut self, _: Option<u64>, entry: &dt_host::JournalEntry) -> Result<(), Self::Error> {
        if entry.snapshot.rev > 0 {
            return Err(std::io::Error::other("simulated write failure"));
        }
        self.entries.push(entry.clone());
        Ok(())
    }
}

#[test]
fn failed_write_does_not_change_clock_board_or_publish_new_state() {
    let now = Instant::now();
    let mut host = MatchHost::new(
        "DT01".to_owned().try_into().unwrap(),
        TimeControl::RAPID,
        true,
        FailJournal::default(),
        now,
    )
    .unwrap();
    let before = host.snapshot().clone();
    let clock = *host.clock();
    let c = command("fail", 0, "move", Some("h2e2"));
    assert!(host
        .execute(
            &host.local_seat(Side::Red),
            &c,
            now + Duration::from_secs(1)
        )
        .is_err());
    assert_eq!(host.snapshot(), &before);
    assert_eq!(host.clock(), &clock);
    assert_eq!(host.journal().entries.len(), 1);
    let actor = dt_host::MatchActor::spawn(host);
    assert!(actor
        .submit(actor.seat(Side::Red), c)
        .recv_timeout(Duration::from_secs(2))
        .unwrap()
        .is_err());
    assert_eq!(
        actor
            .updates()
            .recv_timeout(Duration::from_secs(2))
            .unwrap(),
        before
    );
    assert!(actor.updates().try_recv().is_err());
}
