use dt_protocol::{analysis::*, puzzle::*, Id, Move, Side, Snapshot, Status, Winner};
use serde_json::{from_value, json, to_value, Value};

fn catalog() -> Value {
    serde_json::from_slice(include_bytes!("../../../contracts/puzzle-v1.json")).unwrap()
}
fn analysis() -> Value {
    serde_json::from_slice(include_bytes!("../../../contracts/analysis-v1.json")).unwrap()
}
fn puzzle(i: usize) -> PuzzlePublic {
    PuzzlePublic::decode(&serde_json::to_vec(&catalog()["public"][i]).unwrap()).unwrap()
}
fn attempt(i: usize) -> AttemptView {
    AttemptView::decode(&serde_json::to_vec(&catalog()["attempts"][i]).unwrap()).unwrap()
}
fn grade(i: usize) -> AttemptAssessment {
    from_value(catalog()["assessments"][i].clone()).unwrap()
}
fn report(i: usize) -> AnalysisReport {
    AnalysisReport::decode(&serde_json::to_vec(&analysis()["reports"][i]).unwrap()).unwrap()
}
fn id(s: &str) -> Id {
    s.to_string().try_into().unwrap()
}
fn decode_public(v: &Value) -> bool {
    PuzzlePublic::decode(&serde_json::to_vec(v).unwrap()).is_ok()
}
fn decode_report(v: &Value) -> bool {
    AnalysisReport::decode(&serde_json::to_vec(v).unwrap()).is_ok()
}

#[test]
fn public_catalog_and_attempt_roundtrip_without_solution() {
    let f = catalog();
    assert_eq!(f["fixture_only"], true);
    let caps: Capabilities = from_value(f["capabilities"].clone()).unwrap();
    assert!(caps.can_start(&puzzle(0)));
    let mut unavailable = caps.clone();
    unavailable.puzzles_v1 = None;
    assert!(!unavailable.can_start(&puzzle(0)));
    unavailable.puzzles_v1 = Some(id("stale-catalog"));
    assert!(!unavailable.can_start(&puzzle(0)));
    for i in 0..2 {
        let p = puzzle(i);
        let a = attempt(i);
        assert_eq!(to_value(&p).unwrap(), f["public"][i]);
        assert_eq!(to_value(&a).unwrap(), f["attempts"][i]);
        assert!(p.can_start_mvp());
        assert!(a.matches_puzzle(&p));
        assert!(a.independent());
        assert!(a.ready_for_assessment());
        assert!(grade(i).validate_for(&a).is_ok());
        for k in [
            "solution",
            "solution_version",
            "solution_sha256",
            "lines",
            "reference_move",
            "proof_tree",
        ] {
            let mut v = f["public"][i].clone();
            v[k] = json!("secret-fixture");
            assert!(!decode_public(&v), "public accepted {k}");
            let mut view = f["attempts"][i].clone();
            view[k] = json!("secret-fixture");
            assert!(
                AttemptView::decode(&serde_json::to_vec(&view).unwrap()).is_err(),
                "attempt accepted {k}"
            );
        }
    }
    let start: StartAttempt = from_value(f["start"].clone()).unwrap();
    let reveal: AttemptCommand = from_value(f["reveal"].clone()).unwrap();
    assert_eq!(to_value(start).unwrap(), f["start"]);
    assert_eq!(to_value(&reveal).unwrap(), f["reveal"]);
    assert!(reveal.matches(&attempt(0)));
    let mut v = attempt(0);
    v.attempt_rev += 1;
    assert!(!reveal.matches(&v));
    v = attempt(0);
    v.state.rev += 1;
    assert!(!reveal.matches(&v));
    v = attempt(0);
    v.puzzle.catalog_version = id("different");
    assert!(!v.matches_puzzle(&puzzle(0)));
}

#[test]
fn source_and_mvp_capability_fail_closed() {
    let mut data = catalog()["public"][0].clone();
    for (k, value) in [
        ("v", json!(2)),
        ("title", json!(" ")),
        ("solver_side", json!("purple")),
        ("goal", json!("black_win")),
    ] {
        let mut bad = data.clone();
        bad[k] = value;
        assert!(!decode_public(&bad), "{k}");
    }
    data["start"]["solution"] = json!(["b7b9"]);
    assert!(!decode_public(&data));
    let mut p = puzzle(0);
    p.verification = CatalogVerification::Provisional;
    assert!(p.validate().is_ok());
    assert!(!p.can_start_mvp());
    p = puzzle(0);
    p.solver_side = Side::Black;
    assert!(!p.can_start_mvp());
    let dt: Vec<Snapshot> =
        serde_json::from_slice(include_bytes!("../../../contracts/states.json")).unwrap();
    p = puzzle(0);
    p.start = PuzzleStart::Replay {
        initial_board: dt[0].board.clone(),
        initial_turn: dt[0].turn,
        history: dt[2].history.clone(),
        board: dt[2].board.clone(),
        turn: dt[2].turn,
    };
    assert!(p.validate().is_ok());
    assert!(
        !p.can_start_mvp(),
        "historical start reserved for Host support"
    );
    if let PuzzleStart::Replay { board, .. } = &mut p.start {
        *board = dt[0].board.clone();
    }
    assert!(p.validate().is_err());
}

#[test]
fn study_is_explicit_revision_bound_and_previously_seen_is_not_independent() {
    let f = catalog();
    let study: StudyView = from_value(f["study"].clone()).unwrap();
    let view: AttemptView = from_value(f["study_attempt"].clone()).unwrap();
    assert_eq!(to_value(&study).unwrap(), f["study"]);
    assert!(study.validate_for(&view).is_ok());
    assert!(!view.ready_for_assessment());
    assert!(!view.independent());
    assert!(view.updates(&attempt(0)));
    assert!(!attempt(0).updates(&view));
    let mut forgot = view.clone();
    forgot.attempt_rev += 1;
    forgot.mode = AttemptMode::SelfSolve;
    forgot.solution_seen = false;
    assert!(!forgot.updates(&view));
    assert!(study.validate_for(&attempt(0)).is_err());
    let mut stale = view.clone();
    stale.attempt_rev += 1;
    assert!(study.validate_for(&stale).is_err());
    stale = view.clone();
    stale.puzzle.catalog_version = id("wrong");
    assert!(study.validate_for(&stale).is_err());
    let mut invalid = view.clone();
    invalid.solution_seen = false;
    assert!(invalid.validate().is_err());
    invalid = attempt(0);
    invalid.solution_seen = true;
    assert!(!invalid.independent());
    assert!(grade(0).validate_for(&invalid).is_err());
    let mut g = grade(0);
    g.independent_eligible = false;
    assert!(
        g.validate_for(&invalid).is_err(),
        "seen solution cannot earn points"
    );
    g.points = Some(0);
    assert!(g.validate_for(&invalid).is_ok());

    let mut hinted = attempt(0);
    hinted.highest_hint = HintLevel::Move;
    assert!(grade(0).validate_for(&hinted).is_err());
    let mut assisted = grade(0);
    assisted.independent_eligible = false;
    assisted.points = Some(60);
    assert!(assisted.validate_for(&hinted).is_ok());

    let mut unsafe_submit = attempt(0);
    unsafe_submit.phase = AttemptPhase::Submitted;
    unsafe_submit.state.status = Status::Active;
    unsafe_submit.state.winner = None;
    unsafe_submit.state.reason = None;
    assert!(unsafe_submit.validate().is_err());
}

#[test]
fn verified_red_win_alternative_and_rule_draw_replay() {
    use dt_rules::{Color, Pace as RPace, Position, Reason, Ruleset, Terms, Winner as RWinner};
    let win = puzzle(0);
    let mut p =
        Position::from_board(win.start.board().cells().try_into().unwrap(), Color::Red).unwrap();
    let terms = Terms {
        ruleset: Ruleset::CasualV1,
        pace: RPace::Standard,
        edition: 2,
    };
    assert!(p.outcome_under(terms).is_none());
    let reference = "b7b9".parse().unwrap();
    let played = "a8f8".parse().unwrap();
    p.try_make(reference).unwrap();
    assert_eq!(p.outcome_under(terms).unwrap().winner, RWinner::Red);
    p.unmake();
    p.try_make(played).unwrap();
    let end = p.outcome_under(terms).unwrap();
    assert_eq!(end.winner, RWinner::Red);
    assert_eq!(end.reason, Reason::NoMoves);
    assert_eq!(p.board().as_slice(), attempt(0).state.board.cells());
    assert_ne!(catalog()["study"]["lines"][0]["moves"][0], json!("a8f8"));
    assert_eq!(grade(0).comparison, Comparison::Equivalent);
    assert!(grade(0).validate_for(&attempt(0)).is_ok());

    let draw = puzzle(1);
    let mut p =
        Position::from_board(draw.start.board().cells().try_into().unwrap(), Color::Red).unwrap();
    let terms = Terms {
        ruleset: Ruleset::Wxf2018,
        pace: RPace::Standard,
        edition: 2,
    };
    assert!(p.outcome_under(terms).is_none());
    p.try_make("e0e1".parse().unwrap()).unwrap();
    assert_eq!(
        p.outcome_under(terms).unwrap().reason,
        Reason::NoWinningChance
    );
    assert_eq!(p.outcome_under(terms).unwrap().winner, RWinner::Draw);
    assert_eq!(p.board().as_slice(), attempt(1).state.board.cells());
    assert!(grade(1).validate_for(&attempt(1)).is_ok());
}

#[test]
fn goal_grade_is_not_official_winner_and_provisional_never_earns_credit() {
    for reason in [
        "timeout",
        "resign",
        "agreement",
        "perpetual_check",
        "perpetual_chase",
        "unknown",
    ] {
        let mut a = attempt(0);
        a.state.reason = Some(reason.into());
        assert!(grade(0).validate_for(&a).is_err(), "{reason}");
    }
    let mut a = attempt(0);
    a.state.winner = Some(Winner::Black);
    assert!(grade(0).validate_for(&a).is_err());
    let mut g = grade(0);
    g.evidence = GoalEvidence::Estimated;
    assert!(g.validate_for(&attempt(0)).is_err());
    g.status = GoalStatus::Provisional;
    assert!(g.validate_for(&attempt(0)).is_err());
    g.points = None;
    g.independent_eligible = false;
    g.comparison = Comparison::Unproven;
    assert!(g.validate_for(&attempt(0)).is_ok());
    g.comparison = Comparison::Better;
    assert!(g.validate_for(&attempt(0)).is_err());
    let mut wrong = grade(0);
    wrong.points = Some(101);
    assert!(wrong.validate_for(&attempt(0)).is_err());
    wrong = grade(0);
    wrong.actual_solver_moves = 2;
    assert!(wrong.validate_for(&attempt(0)).is_err());
    let observed: AttemptAssessment = from_value(catalog()["observed_completion"].clone()).unwrap();
    assert_eq!(observed.evidence, GoalEvidence::ObservedTerminal);
    assert!(observed.validate_for(&attempt(0)).is_ok());
    let mut not_proven = observed;
    not_proven.comparison = Comparison::Equivalent;
    assert!(not_proven.validate_for(&attempt(0)).is_err());
}

#[test]
fn analysis_roundtrip_binds_full_source_and_never_enters_move_contract() {
    let f = analysis();
    for i in 0..f["reports"].as_array().unwrap().len() {
        assert_eq!(to_value(report(i)).unwrap(), f["reports"][i]);
    }
    let r = report(0);
    assert!(r.matches_active(&r.job.source, Some(&r.job)));
    assert!(!r.matches_active(&r.job.source, None));
    let mut other = r.job.clone();
    other.analysis_id = id("next");
    assert!(!r.matches_active(&other.source, Some(&other)));
    other = r.job.clone();
    other.model = id("changed");
    assert!(!r.matches_active(&other.source, Some(&other)));
    other = r.job.clone();
    other.eval_version = id("changed");
    assert!(!r.matches_active(&other.source, Some(&other)));
    other = r.job.clone();
    other.scoring_version = id("changed");
    assert!(!r.matches_active(&other.source, Some(&other)));
    other = r.job.clone();
    if let AnalysisSource::Puzzle { attempt } = &mut other.source {
        attempt.attempt_rev += 1;
    }
    assert!(!r.matches_active(&other.source, Some(&r.job)));
    other = r.job.clone();
    if let AnalysisSource::Puzzle { attempt } = &mut other.source {
        attempt.terms.rule_edition = 1.try_into().unwrap();
    }
    assert!(!r.matches_active(&other.source, Some(&other)));
    assert!(!report(2).matches_active(&r.job.source, Some(&r.job)));
    assert!(serde_json::from_value::<dt_protocol::EngineEvent>(to_value(&r).unwrap()).is_err());
    assert!(serde_json::from_value::<dt_protocol::Command>(to_value(&r).unwrap()).is_err());

    for field in ["solution", "reference_line", "answer", "proof_tree"] {
        let mut value = f["reports"][0].clone();
        value["job"][field] = json!(["b7b9"]);
        assert!(!decode_report(&value));
        let mut value = f["reports"][0].clone();
        value["job"]["source"]["attempt"][field] = json!(["b7b9"]);
        assert!(!decode_report(&value));
    }
}

#[test]
fn score_quality_rejects_stale_invalid_or_incomparable_values() {
    let f = analysis();
    let valid = f["reports"][0].clone();
    for (name, edit) in [
        ("version", json!(2)),
        ("assessed_moves", json!(2)),
        ("eligible_moves", json!(0)),
        ("game_quality", json!(101)),
    ] {
        let mut v = valid.clone();
        let key = if name == "version" { "v" } else { name };
        v[key] = edit;
        assert!(!decode_report(&v), "{name}");
    }
    let mut v = valid.clone();
    v["moves"][0]["played"] = json!("b7b9");
    assert!(!decode_report(&v));
    v = valid.clone();
    v["moves"][0]["side"] = json!("black");
    assert!(!decode_report(&v));
    v = valid.clone();
    v["moves"][0]["quality"] = json!(101);
    assert!(!decode_report(&v));
    v = valid.clone();
    v["moves"][0]["class"] = json!("forced");
    assert!(!decode_report(&v));
    v = valid.clone();
    v["moves"][0]["best"]["depth"] = json!(0);
    assert!(!decode_report(&v));
    v = valid.clone();
    v["moves"][0]["best"]["depth"] = json!(2);
    assert!(!decode_report(&v));
    v = valid.clone();
    v["moves"][0]["best"]["bound"] = json!("upper");
    assert!(!decode_report(&v));
    v = valid.clone();
    v["moves"][0]["best"]["score"] = json!({"kind":"cp","value":42});
    assert!(!decode_report(&v));
    v = valid.clone();
    v["moves"][0]["best"]["nodes"] = json!(2001);
    assert!(!decode_report(&v));
    v = valid.clone();
    v["moves"][0]["played_eval"]["pv"] = json!(["b7b9"]);
    assert!(!decode_report(&v));
    v = valid.clone();
    let duplicate = v["moves"][0].clone();
    v["moves"].as_array_mut().unwrap().push(duplicate);
    assert!(!decode_report(&v));
    v = valid.clone();
    v["status"] = json!("cancelled");
    assert!(!decode_report(&v));
    v = valid;
    v["job"]["source_sha256"] = json!("invalid");
    assert!(!decode_report(&v));
}

#[test]
fn review_live_game_rejected_and_coverage_is_not_a_fake_grade() {
    let r = report(1);
    assert_eq!(r.game_quality, None);
    assert_eq!(r.eligible_moves, 2);
    assert_eq!(r.assessed_moves, 0);
    let mut job = r.job.clone();
    if let AnalysisSource::Game { state, .. } = &mut job.source {
        state.status = Status::Active;
        state.reason = None;
        state.winner = None;
    }
    assert!(job.validate().is_err());
    let mut g = r;
    g.status = ReportState::Complete;
    assert!(g.validate().is_err());
    g = report(1);
    g.game_quality = Some(0);
    assert!(
        g.validate().is_err(),
        "missing assessment cannot be presented as a zero grade"
    );
    g = report(1);
    g.moves[0].played = "a0a1".parse::<Move>().unwrap();
    assert!(g.validate().is_err());
}

#[test]
fn profile_version_and_counts_are_explicit_not_elo() {
    let f = analysis()["profile"].clone();
    let p: ProfileSummary = from_value(f.clone()).unwrap();
    assert_eq!(to_value(&p).unwrap(), f);
    assert!(p.validate().is_ok());
    assert!(p.estimate.is_none());
    let mut invalid = p.clone();
    invalid.scored_moves = 0;
    assert!(invalid.validate().is_err());
    invalid = p.clone();
    invalid.facets[1].quality = Some(100);
    assert!(invalid.validate().is_err());
    invalid = p.clone();
    invalid.facets.push(invalid.facets[0].clone());
    assert!(invalid.validate().is_err());
    invalid = p.clone();
    invalid.trend.reverse();
    assert!(invalid.validate().is_err());
    invalid = p;
    invalid
        .recommendations
        .push(invalid.recommendations[0].clone());
    assert!(invalid.validate().is_err());
    let mut json = f;
    json["elo"] = json!(1900);
    assert!(from_value::<ProfileSummary>(json).is_err());
}

#[test]
fn completion_requires_played_terminal_and_draw_accepts_a_real_win() {
    let mut a = attempt(0);
    let mut g = grade(0);
    // A proved position, even after a good move, is not completion.
    a.phase = AttemptPhase::Submitted;
    a.state.status = Status::Paused;
    a.state.winner = None;
    a.state.reason = None;
    assert!(a.ready_for_assessment());
    assert!(g.validate_for(&a).is_err());
    a.state.board = a.state.initial_board.clone().unwrap();
    a.state.turn = a.state.initial_turn.unwrap();
    a.state.history.clear();
    a.state.ply = 0;
    g.actual_solver_moves = 0;
    assert!(g.validate_for(&a).is_err());
    g.status = GoalStatus::Provisional;
    g.evidence = GoalEvidence::Unknown;
    g.comparison = Comparison::Unproven;
    g.points = None;
    g.independent_eligible = false;
    assert!(g.validate_for(&a).is_ok());

    // Reuse the real Rules-tested no-moves win, but with a draw objective.
    let mut a = attempt(0);
    a.goal = PuzzleGoal::Draw;
    let mut g = grade(0);
    g.comparison = Comparison::Better;
    assert!(g.validate_for(&a).is_ok());
    g.evidence = GoalEvidence::ObservedTerminal;
    assert!(g.validate_for(&a).is_err());
    g.comparison = Comparison::Unproven;
    assert!(g.validate_for(&a).is_ok());
    a.state.reason = Some("timeout".into());
    assert!(g.validate_for(&a).is_err());
    a.state.reason = Some("no_moves".into());
    a.state.history.clear();
    a.state.ply = 0;
    g.actual_solver_moves = 0;
    assert!(g.validate_for(&a).is_err());
}
