use dt_desktop::co_up_model::{board_at, CoUpSession};
use dt_engine::Level;
use dt_host::{EngineSeat, Host, Setup, TimeControl};
use dt_protocol::{
    co_up::{CoUpBoard, Viewer},
    Action, Command, Id, Move, Ruleset, Side, Square, Status, V1,
};
use std::{
    path::PathBuf,
    sync::atomic::{AtomicU32, Ordering},
};

struct Temp(PathBuf);
impl Temp {
    fn new() -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let path =
            std::env::temp_dir().join(format!("dt-desktop-co-up-{}-{n}", std::process::id()));
        std::fs::create_dir_all(&path).unwrap();
        Self(path)
    }
    fn db(&self) -> PathBuf {
        self.0.join("game.sqlite")
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn id(s: &str) -> Id {
    Id::try_from(s.to_owned()).unwrap()
}
fn sq(s: &str) -> Square {
    format!("{s}{}", if s == "a0" { "a1" } else { "a0" })
        .parse::<Move>()
        .unwrap()
        .from()
}

#[test]
fn real_shared_host_moves_review_and_no_private_capture_identity() {
    let temp = Temp::new();
    let host = Host::open(temp.db()).unwrap();
    let who = id("local-player");
    let mut session = CoUpSession::start(&host, who.clone(), Some(TimeControl::RAPID)).unwrap();
    let opening = session.state().snapshot.clone();
    assert_eq!(opening.viewer, Viewer::Public);
    assert_eq!(opening.board, CoUpBoard::initial());
    assert_eq!(opening.turn, Side::Red);
    assert!(session.clock_seconds().is_some());
    assert!(!session.state().setup.allow_undo);
    assert!(session.choose(&host, sq("b2")).unwrap().changed);
    assert_eq!(session.selected(), Some(sq("b2")));
    assert_eq!(session.state().snapshot.rev, 0);
    let first = session.choose(&host, sq("e2")).unwrap().reveal.unwrap();
    assert_eq!(first.square, sq("e2"));
    assert!((2..=7).contains(&first.revealed));
    assert!(first.matches_snapshot(&session.state().snapshot));
    assert!(session.refresh(&host).unwrap().reveal.is_none());
    assert_eq!(session.state().snapshot.turn, Side::Black);
    let board1 = session.board().unwrap();
    let second = session
        .drag_to(&host, sq("h7"), sq("h0"))
        .unwrap()
        .reveal
        .unwrap();
    assert!((-7..=-2).contains(&second.revealed));
    let state = session.state().snapshot.clone();
    assert_eq!(state.ply, 2);
    assert!(state.plies[1].captured.unwrap().was_dark);
    assert!(state.plies[1].captured.unwrap().piece.is_none());
    assert!(host
        .view(&who, &state.match_id, Some(Viewer::Black))
        .unwrap()
        .snapshot
        .plies[1]
        .captured
        .unwrap()
        .piece
        .is_some());
    assert!(session.refresh(&host).unwrap().reveal.is_none());
    session.review_at(0);
    assert_eq!(session.board().unwrap(), CoUpBoard::initial());
    assert!(session.choose(&host, sq("a3")).unwrap().reveal.is_none());
    assert!(session.intent(&host, Action::Pause {}).is_err());
    assert_eq!(session.state().snapshot.rev, state.rev);
    session.review_at(1);
    assert_eq!(session.board().unwrap(), board1);
    session.review_at(2);
    assert_eq!(session.board().unwrap(), state.board);
    assert!(board_at(&state, 3).is_err());
    session.return_live();
    assert!(session.intent(&host, Action::Undo {}).is_err());
    assert_eq!(session.state().snapshot.rev, state.rev);
    assert_eq!(host.list_co_up().unwrap().len(), 1);
    assert!(host.list().unwrap().is_empty());
}

#[test]
fn real_sqlite_reopen_pause_resume_and_resign_no_redraw_identity() {
    let temp = Temp::new();
    let who = id("local-player");
    let (match_id, before) = {
        let host = Host::open(temp.db()).unwrap();
        let mut session = CoUpSession::start(&host, who.clone(), Some(TimeControl::RAPID)).unwrap();
        session.drag_to(&host, sq("b2"), sq("e2")).unwrap();
        let before = session.state().snapshot.clone();
        (before.match_id.clone(), before)
    };
    let host = Host::open(temp.db()).unwrap();
    let mut reopened = CoUpSession::reopen(&host, who.clone(), &match_id).unwrap();
    assert_eq!(reopened.state().snapshot.status, Status::Paused);
    assert_eq!(reopened.state().snapshot.board, before.board);
    assert_eq!(reopened.state().snapshot.plies, before.plies);
    assert!(reopened.refresh(&host).unwrap().reveal.is_none());
    assert!(reopened
        .intent(&host, Action::Resume {})
        .unwrap()
        .reveal
        .is_none());
    assert_eq!(reopened.state().snapshot.status, Status::Active);
    assert!(reopened
        .intent(&host, Action::Resign {})
        .unwrap()
        .reveal
        .is_none());
    assert_eq!(reopened.state().snapshot.status, Status::Finished);
    assert!(CoUpSession::reopen(&host, id("guest"), &match_id).is_err());
}

#[test]
fn ordinary_id_collision_and_stale_intent_dont_mutate_or_replay() {
    let temp = Temp::new();
    let host = Host::open(temp.db()).unwrap();
    let who = id("local-player");
    host.create(
        &id("CU01"),
        Setup {
            red: who.clone(),
            black: who.clone(),
            ruleset: Ruleset::CasualV1,
            control: None,
            allow_undo: true,
            initial_board: None,
            initial_turn: None,
        },
    )
    .unwrap();
    let mut session = CoUpSession::start(&host, who.clone(), None).unwrap();
    assert_eq!(session.state().snapshot.match_id.as_str(), "CU02");
    assert!(session.drag_to(&host, sq("a0"), sq("a9")).is_err());
    assert_eq!(session.state().snapshot.rev, 0);
    let receipt = host
        .submit(
            &who,
            Command {
                v: V1,
                match_id: session.state().snapshot.match_id.clone(),
                expected_rev: 0,
                request_id: id("outside-pause"),
                action: Action::Pause {},
            },
        )
        .unwrap();
    assert!(receipt.ok);
    assert!(session.drag_to(&host, sq("b2"), sq("e2")).is_err());
    assert_eq!(session.state().snapshot.ply, 0);
    assert_eq!(session.state().snapshot.status, Status::Paused);
    assert!(session.refresh(&host).unwrap().reveal.is_none());
    assert_eq!(host.list().unwrap().len(), 1);
    assert_eq!(host.list_co_up().unwrap().len(), 1);
}

#[test]
fn the_machine_holds_its_seat_and_the_screen_shows_only_ours() {
    let temp = Temp::new();
    let host = Host::open(temp.db()).unwrap();
    let who = id("local-player");
    let seat = EngineSeat {
        side: Side::Red,
        level: Level::Easy,
    };
    let mut session = CoUpSession::start_with(&host, who.clone(), None, Some(seat)).unwrap();
    assert_eq!(session.state().snapshot.viewer, Viewer::Black);
    assert_eq!(session.state().engine, Some(seat));
    assert!(session.machine_turn());
    // The person cannot move for the machine.
    assert!(!session.choose(&host, sq("b2")).unwrap().changed);
    let match_id = session.state().snapshot.match_id.clone();
    let job = host.co_up_engine_turn(&who, &match_id).unwrap();
    assert_eq!(job.state.viewer, Viewer::Red);
    session.intent(&host, Action::Pause {}).unwrap();
    assert!(job.cancel.is_cancelled());
    assert!(!session.machine_turn());
    let reopened = CoUpSession::reopen(&host, who, &match_id).unwrap();
    assert_eq!(reopened.state(), session.state());
}
