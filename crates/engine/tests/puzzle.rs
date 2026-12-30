//! Kho thế, bộ giải, bằng chứng và phần đánh giá lượt giải.

mod common;

use std::{fs, path::PathBuf};

use common::small_positions;
use dt_engine::{
    CancelToken, Model, REVIEW_VERSION, Searcher, puzzle::*, scoring::SCORING_VERSION,
};
use dt_protocol::{
    Id, Ruleset, Winner,
    analysis::{AnalysisJob, AnalysisReport, AnalysisSource, ReportState},
    puzzle::{
        AttemptPhase, AttemptView, Comparison, GoalEvidence, GoalStatus, HintLevel, PuzzlePublic,
    },
};
use dt_rules::{Color, Position, Terms};
use serde::de::DeserializeOwned;
use serde_json::json;

const CASUAL: Terms = Terms {
    ruleset: dt_rules::Ruleset::CasualV1,
    pace: dt_rules::Pace::Standard,
    edition: 2,
};

fn read<T: DeserializeOwned>(name: &str) -> T {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("puzzles")
        .join(name);
    serde_json::from_slice(&fs::read(&path).unwrap()).unwrap()
}

fn catalog() -> Catalog {
    read("catalog.json")
}

fn solution_of(id: &str) -> PuzzleSolution {
    let all: Solutions = read("solutions.json");
    all.solutions
        .into_iter()
        .find(|solution| solution.puzzle_id.as_str() == id)
        .unwrap()
}

fn work() -> Work {
    Work::new(u64::MAX, CancelToken::default())
}

fn id(text: &str) -> Id {
    text.to_owned().try_into().unwrap()
}

fn entry(name: &str) -> Entry {
    catalog().entry(&id(name)).unwrap().clone()
}

/// Lượt giải như Host sẽ ghi. `end` là kết thúc ngoài bàn cờ, nếu có.
fn attempt(name: &str, history: &[String], end: Option<(&str, &str)>) -> AttemptView {
    attempt_at(&entry(name), history, end)
}

fn attempt_at(entry: &Entry, history: &[String], end: Option<(&str, &str)>) -> AttemptView {
    let public = catalog().public(entry).unwrap();
    let start = entry.position().unwrap();
    let mut pos = start.clone();
    for mv in history {
        pos.try_make(mv.parse().unwrap()).unwrap();
    }
    let ruled = pos.outcome_under(entry.terms().unwrap());
    let end = end.or(ruled.map(|end| (end.winner.as_str(), end.reason.as_str())));
    let mut state = json!({
        "v": 1, "match_id": "van", "rev": history.len() + 1, "ply": history.len(),
        "status": if end.is_some() { "finished" } else { "paused" },
        "turn": pos.turn().as_str(), "board": pos.board().to_vec(), "history": history,
        "legal": [], "check": pos.in_check(), "ruleset": entry.terms.ruleset,
        "initial_board": start.board().to_vec(), "initial_turn": "red",
    });
    if let Some((winner, reason)) = end {
        state["winner"] = winner.into();
        state["reason"] = reason.into();
    }
    serde_json::from_value(json!({
        "v": 1, "attempt_id": "luot", "attempt_rev": 1, "profile_id": "nguoi-choi",
        "puzzle": public.key, "mode": "self_solve",
        "phase": if end.is_some() { "finished" } else { "submitted" },
        "goal": public.goal, "solver_side": "red", "terms": public.terms, "state": state,
        "highest_hint": "none", "solution_seen": false,
    }))
    .unwrap()
}

/// Thế tự đặt và lời giải có đúng các nước đầu đã cho, mỗi nước một cây dài `moves` nước.
fn simple(fen: &str, first: &[&str], moves: u32) -> (Entry, PuzzleSolution) {
    let mut easy = entry("song-lo-khuy-ngu");
    easy.puzzle_id = id("the-tu-dat");
    easy.fen = fen.into();
    let start = easy.position().unwrap();
    let mut work = work();
    let mut forcer = Forcer::new(Color::Red, &mut work);
    let solution = PuzzleSolution {
        puzzle_id: easy.puzzle_id.clone(),
        solution_version: id("solution-1"),
        proof: Proof::Win {
            shortest: moves,
            claim: Claim::Shortest,
            lines: first
                .iter()
                .map(|mv| forcer.tree(&start, mv.parse().unwrap(), moves).unwrap())
                .collect(),
            rulesets: vec![Ruleset::CasualV1],
        },
        book_line: vec![],
    };
    (easy, solution)
}

fn job(attempt: AttemptView) -> AnalysisJob {
    let source = AnalysisSource::Puzzle {
        attempt: Box::new(attempt),
    };
    serde_json::from_value(json!({
        "v": 1, "analysis_id": "viec", "source_sha256": digest(&source), "source": source,
        "model": "baseline", "eval_version": REVIEW_VERSION, "scoring_version": SCORING_VERSION,
        "limits": { "time_ms": 600_000, "nodes": 2_000_000, "threads": 1 },
    }))
    .unwrap()
}

fn judge(attempt: AttemptView) -> AnalysisReport {
    let puzzle = attempt.puzzle.puzzle_id.clone();
    let job = job(attempt);
    let findings = assess(&job, &CancelToken::default()).unwrap().unwrap();
    let entry = catalog().entry(&puzzle).unwrap().clone();
    grade(
        &job,
        Some(&findings),
        entry.difficulty,
        &solution_of(puzzle.as_str()),
    )
    .unwrap()
}

/// Bản dễ hiểu này rất chậm. Bản debug chỉ vét tới đây, `--release` thì vét hết.
const PLAIN_DEPTH: u32 = if cfg!(debug_assertions) { 2 } else { 3 };

/// Vét cạn thẳng theo định nghĩa: không bảng nhớ, không sắp nước.
fn naive_win(pos: &mut Position, n: u32) -> bool {
    n > 0
        && pos.legal_moves().into_iter().any(|mv| {
            pos.make(mv);
            let won = pos.legal_moves().into_iter().all(|reply| {
                pos.make(reply);
                let won = naive_win(pos, n - 1);
                pos.unmake();
                won
            });
            pos.unmake();
            won
        })
}

#[test]
fn every_puzzle_has_a_source_and_a_proof() {
    let catalog = catalog();
    let solutions: Solutions = read("solutions.json");
    catalog.validate().unwrap();
    assert_eq!(catalog.catalog_version, solutions.catalog_version);
    assert_eq!(catalog.puzzles.len(), solutions.solutions.len());
    for puzzle in &catalog.puzzles {
        let name = puzzle.puzzle_id.as_str();
        let solution = solution_of(name);
        verify(puzzle, &solution).unwrap();
        assert_eq!(
            verify_shortest(puzzle, &solution, &mut work()),
            Some(true),
            "{name}"
        );
    }
}

/// "Không thể nhanh hơn" không có cây để kiểm, nên vét lại bằng mã viết riêng.
#[test]
fn no_shorter_win_by_plain_search() {
    for puzzle in catalog().puzzles {
        let name = puzzle.puzzle_id.as_str();
        if let Proof::Win { shortest, .. } = solution_of(name).proof {
            let depth = (shortest - 1).min(PLAIN_DEPTH);
            let mut pos = puzzle.position().unwrap();
            assert!(!naive_win(&mut pos, depth), "{name}");
        }
    }
}

#[test]
fn force_search_matches_plain_search() {
    let mut wins = 0;
    for (name, pos) in small_positions() {
        let mut work = work();
        let found = Forcer::new(pos.turn(), &mut work).solve(&pos, 2);
        let expected = (1..=2)
            .find(|&n| naive_win(&mut pos.clone(), n))
            .map_or(Force::NoneWithin(2), Force::Win);
        assert_eq!(found, expected, "{name}");
        wins += u32::from(matches!(found, Force::Win(_)));
    }
    assert!(wins > 0, "bộ thế phải có thế thắng ngay");
}

/// Hai bộ giải viết khác hẳn nhau phải cho cùng số nước.
#[test]
fn force_search_matches_the_full_graph() {
    let mut wins = 0;
    for fen in [
        "3k5/9/9/9/9/9/9/9/4R4/4K4 w",
        "4k4/9/4P4/9/9/9/9/9/9/3K5 w",
        "3k5/9/3P5/9/9/9/9/9/9/4K4 w",
        "3k5/4P4/9/9/9/9/9/9/9/4K4 w",
        "3k5/9/9/4N4/9/9/9/9/9/4K4 w",
    ] {
        let pos = Position::from_fen(fen).unwrap();
        let graph = Graph::build(&pos, 200_000, &mut work()).unwrap();
        let mut work = work();
        let found = Forcer::new(Color::Red, &mut work).solve(&pos, 4);
        match graph.worth(&pos).unwrap() {
            Worth::Won(Color::Red, plies) if plies.div_ceil(2) <= 4 => {
                assert_eq!(found, Force::Win(plies.div_ceil(2)), "{fen}");
                wins += 1;
            }
            _ => assert_eq!(found, Force::NoneWithin(4), "{fen}"),
        }
        // Bên không thua thì có bảng giữ, và bảng đó phải qua được phần kiểm.
        for side in [Color::Red, Color::Black] {
            let lost = matches!(graph.worth(&pos), Some(Worth::Won(w, _)) if w != side);
            let table = graph.hold(side);
            assert_eq!(table.is_none(), lost, "{fen}");
            if let Some(table) = table {
                assert_eq!(verify_hold(&pos, CASUAL, side, &table), Ok(table.len()));
            }
        }
    }
    assert!(wins > 0);
}

#[test]
fn damaged_proofs_are_rejected() {
    let catalog = catalog();
    let puzzle = |id: &str| catalog.entry(&self::id(id)).unwrap();
    let proof_error = |id: &str, solution: &PuzzleSolution| {
        let Err(CatalogError::Proof { error, .. }) = verify(puzzle(id), solution) else {
            panic!("{id}: phải bị từ chối vì bằng chứng");
        };
        error
    };

    let win = "song-lo-khuy-ngu";
    let edit = |change: fn(&mut WinNode)| {
        let mut solution = solution_of(win);
        let Proof::Win { lines, .. } = &mut solution.proof else {
            unreachable!()
        };
        change(&mut lines[0]);
        solution
    };
    // Bỏ sót một cách đỡ: một biến chính không phải bằng chứng.
    let missing = edit(|line| {
        let after = line.replies.values_mut().next().unwrap();
        after.replies.pop_first();
    });
    assert!(matches!(
        proof_error(win, &missing),
        ProofError::Replies { .. }
    ));
    let illegal = edit(|line| line.mv = "a0a1".into());
    assert!(matches!(
        proof_error(win, &illegal),
        ProofError::Illegal { .. }
    ));
    let garbled = edit(|line| line.mv = "e2".into());
    assert_eq!(proof_error(win, &garbled), ProofError::BadMove("e2".into()));

    let mut short = solution_of(win);
    let Proof::Win { shortest, .. } = &mut short.proof else {
        unreachable!()
    };
    *shortest = 3;
    assert!(verify(puzzle(win), &short).is_err());

    let mut book = solution_of(win);
    book.book_line.pop();
    assert!(verify(puzzle(win), &book).is_err());

    let hold = "thu-binh-bai-chien";
    let mut open = solution_of(hold);
    let Proof::Draw { red, .. } = &mut open.proof else {
        unreachable!()
    };
    red.pop_last();
    assert!(matches!(
        proof_error(hold, &open),
        ProofError::Missing { .. }
    ));
    assert!(verify(puzzle(hold), &solution_of(win)).is_err());
}

/// Kể thiếu một nước đầu cũng ngắn nhất thì người đi nước đó sẽ bị đánh giá oan.
#[test]
fn all_shortest_first_moves_must_be_listed() {
    // Xe nào xuống đáy cũng chiếu hết, sang cột f thì Đen hết nước.
    let (easy, solution) = simple(
        "4k4/R7R/9/9/9/9/9/9/9/3K5 w",
        &["a8a9", "a8f8", "i8i9", "i8f8"],
        1,
    );
    let check = |solution: &PuzzleSolution, nodes: u64| {
        let mut work = Work::new(nodes, CancelToken::default());
        verify_shortest(&easy, solution, &mut work)
    };
    assert_eq!(check(&solution, u64::MAX), Some(true));

    let mut partial = solution.clone();
    let Proof::Win { lines, .. } = &mut partial.proof else {
        unreachable!()
    };
    lines.pop();
    verify(&easy, &partial).unwrap();
    assert_eq!(check(&partial, u64::MAX), Some(false));

    // Cây hai nước vẫn là cây đúng, nhưng không phải ngắn nhất.
    let (_, long) = simple(&easy.fen, &["a8a7"], 2);
    verify(&easy, &long).unwrap();
    assert_eq!(check(&long, u64::MAX), Some(false));

    // Hết ngân sách thì chưa biết, không phải là sai.
    let name = "hong-mon-toai-dau";
    let mut small = Work::new(10, CancelToken::default());
    assert_eq!(
        verify_shortest(&entry(name), &solution_of(name), &mut small),
        None
    );
}

/// Giữ hòa bằng cách lặp mãi có thể là phạm luật ở hai bộ luật thi đấu.
#[test]
fn holding_is_only_proven_for_casual_rules() {
    let mut puzzle = entry("thu-binh-bai-chien");
    puzzle.terms.ruleset = Ruleset::Wxf2018;
    assert!(matches!(
        verify(&puzzle, &solution_of("thu-binh-bai-chien")),
        Err(CatalogError::Proof {
            error: ProofError::UnsupportedRules(_),
            ..
        })
    ));
}

#[test]
fn bad_catalog_entries_are_rejected() {
    let reject = |what: &str, change: &dyn Fn(&mut Catalog)| {
        let mut catalog = catalog();
        change(&mut catalog);
        assert!(catalog.validate().is_err(), "{what}");
    };
    let puzzle = |what: &str, change: &dyn Fn(&mut Entry)| {
        reject(what, &|catalog| change(&mut catalog.puzzles[0]));
    };
    puzzle("FEN sai", &|p| p.fen = "9/9 w".into());
    puzzle("thiếu Tướng", &|p| {
        p.fen = "9/9/9/9/9/9/9/9/9/4K4 w".into();
    });
    puzzle("FEN giữa ván", &|p| {
        p.fen = p.fen.replace(" 0 1", " 12 7");
    });
    puzzle("cần lịch sử", &|p| p.requires_history = true);
    puzzle("Đen đi trước", &|p| {
        p.fen = p.fen.replace(" w ", " b ")
    });
    puzzle("bản luật lạ", &|p| {
        p.terms.rule_edition = 99.try_into().unwrap()
    });
    puzzle("nguồn lạ", &|p| p.source_id = id("khac"));
    puzzle("mã sai", &|p| p.puzzle_id = id("Song Lộ"));
    puzzle("đã hết ván", &|p| {
        p.fen = "4k4/4P4/4P4/9/9/9/9/3p1p3/4p4/4K4 w".into();
    });
    reject("thiếu căn cứ quyền", &|c| {
        c.sources[0].rights_basis.clear();
    });
    reject("dạng tệp khác", &|c| c.format = "khac".into());
    reject("trùng mã", &|c| {
        c.puzzles[1].puzzle_id = c.puzzles[0].puzzle_id.clone();
    });
    reject("cùng thế soi gương", &|c| {
        let mut twin = c.puzzles[0].clone();
        twin.puzzle_id = id("soi-guong");
        let (board, rest) = twin.fen.split_once(' ').unwrap();
        let rows: Vec<String> = board
            .split('/')
            .map(|row| row.chars().rev().collect())
            .collect();
        twin.fen = format!("{} {rest}", rows.join("/"));
        twin.position().unwrap();
        c.puzzles.push(twin);
    });
}

/// Phần công khai đúng giao ước, và không có chỗ nào để nhét lời giải, kể cả do lỡ tay.
#[test]
fn public_data_never_carries_the_answer() {
    let catalog = catalog();
    for entry in &catalog.puzzles {
        let public = catalog.public(entry).unwrap();
        assert!(public.can_start_mvp());
        let mut wire = serde_json::to_value(&public).unwrap();
        let texts = [wire.to_string(), serde_json::to_string(entry).unwrap()];
        for &mv in &solution_of(entry.puzzle_id.as_str()).book_line {
            let mv = String::from(mv);
            assert!(texts.iter().all(|text| !text.contains(&mv)), "{mv}");
        }
        wire["shortest"] = 4.into();
        assert!(serde_json::from_value::<dt_protocol::puzzle::PuzzlePublic>(wire).is_err());
        let mut own = serde_json::to_value(entry).unwrap();
        own["shortest"] = 4.into();
        assert!(serde_json::from_value::<Entry>(own).is_err());
    }
}

/// Cách ghi JSON để lấy mã phải trùng với mẫu của đội A.
#[test]
fn digests_match_the_contract_fixture() {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../contracts/analysis-v1.json");
    let fixture: serde_json::Value = serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
    for report in fixture["reports"].as_array().unwrap() {
        let job: AnalysisJob = serde_json::from_value(report["job"].clone()).unwrap();
        assert_eq!(digest(&job.source), job.source_sha256);
    }
}

/// Mẫu giao cho đội A phải đúng là thứ mã này trả ra.
#[test]
fn samples_are_current() {
    let samples: Vec<Sample> = read("samples.json");
    let again = |report: &AnalysisReport| {
        let AnalysisSource::Puzzle { attempt } = &report.job.source else {
            unreachable!()
        };
        let entry = entry(attempt.puzzle.puzzle_id.as_str());
        let findings = assess(&report.job, &CancelToken::default()).unwrap();
        let solution = solution_of(entry.puzzle_id.as_str());
        grade(&report.job, findings.as_ref(), entry.difficulty, &solution).unwrap()
    };
    // Mỗi mẫu một luồng, vì giải hết thế hòa ở bản debug mất nhiều giây.
    std::thread::scope(|scope| {
        for Sample { name, report } in &samples {
            scope.spawn(move || {
                report.validate().unwrap();
                assert_eq!(digest(&report.job.source), report.job.source_sha256);
                assert_eq!(again(report), *report, "{name}");
            });
        }
    });
    let seen: Vec<Comparison> = samples
        .into_iter()
        .map(|sample| sample.report.attempt_assessment.unwrap().comparison)
        .collect();
    for kind in [
        Comparison::Matched,
        Comparison::Equivalent,
        Comparison::Different,
        Comparison::Unproven,
    ] {
        assert!(seen.contains(&kind), "thiếu mẫu {kind:?}");
    }
}

#[test]
fn ends_outside_the_board_do_not_solve_a_puzzle() {
    let status = |name: &str, winner: &str, reason: &str| {
        let report = judge(attempt(name, &[], Some((winner, reason))));
        report.attempt_assessment.unwrap().status
    };
    let win = "song-lo-khuy-ngu";
    for reason in ["timeout", "resign"] {
        assert_eq!(status(win, "red", reason), GoalStatus::Provisional);
        assert_eq!(status(win, "black", reason), GoalStatus::NotSolved);
    }
    assert_eq!(status(win, "draw", "agreement"), GoalStatus::NotSolved);
}

/// Thế hòa mà Đen đi sai rồi thua: Đỏ đạt mục tiêu, nhưng không phải là hơn lời giải.
#[test]
fn a_win_also_meets_a_draw_goal() {
    use dt_protocol::puzzle::PuzzleGoal;
    let mut even = entry("thu-binh-bai-chien");
    even.puzzle_id = id("the-tu-dat");
    even.fen = "4k4/4a4/3P5/9/9/9/9/9/9/3K5 w".into();
    let start = even.position().unwrap();
    let graph = Graph::build(&start, 20_000, &mut work()).unwrap();
    assert_eq!(graph.worth(&start), Some(Worth::Drawn));
    let solution = PuzzleSolution {
        puzzle_id: even.puzzle_id.clone(),
        solution_version: id("solution-1"),
        proof: Proof::Draw {
            red: graph.hold(Color::Red).unwrap(),
            black: graph.hold(Color::Black).unwrap(),
        },
        book_line: vec![],
    };
    verify(&even, &solution).unwrap();
    assert_eq!(even.goal, PuzzleGoal::Draw);

    let history = ["d7d8", "e9f9", "d8e8"].map(String::from);
    let attempt = attempt_at(&even, &history, None);
    assert_eq!(attempt.state.winner, Some(Winner::Red));
    let job = job(attempt);
    let findings = assess(&job, &CancelToken::default()).unwrap().unwrap();
    let report = grade(&job, Some(&findings), even.difficulty, &solution).unwrap();
    let result = report.attempt_assessment.unwrap();
    assert_eq!(result.status, GoalStatus::SolvedVerified);
    assert_eq!(result.evidence, GoalEvidence::Proven);
    assert_ne!(result.comparison, Comparison::Better);
    assert!(result.independent_eligible);
}

/// Thế gốc nào cũng thắng chắc, nên nộp mà chưa đi hết thì không phải là đã giải.
#[test]
fn submitting_early_is_not_solving() {
    let name = "song-lo-khuy-ngu";
    for played in [0, 6] {
        let book = &solution_of(name).book_line[..played];
        let history: Vec<String> = book.iter().map(|&mv| mv.into()).collect();
        let result = judge(attempt(name, &history, None))
            .attempt_assessment
            .unwrap();
        assert_eq!(result.status, GoalStatus::Provisional);
        assert!(!result.independent_eligible);
    }
}

#[test]
fn assistance_is_never_an_independent_solve() {
    let name = "song-lo-khuy-ngu";
    let history: Vec<String> = solution_of(name)
        .book_line
        .iter()
        .map(|&mv| mv.into())
        .collect();
    let seen = attempt(name, &history, None);
    assert_eq!(seen.phase, AttemptPhase::Finished);
    for (hint, solution_seen, points) in [
        (HintLevel::None, false, Some(200)),
        (HintLevel::Idea, false, Some(170)),
        (HintLevel::Move, false, Some(120)),
        (HintLevel::None, true, None),
    ] {
        let result = judge(AttemptView {
            highest_hint: hint,
            solution_seen,
            ..seen.clone()
        })
        .attempt_assessment
        .unwrap();
        assert_eq!(result.status, GoalStatus::SolvedVerified);
        assert_eq!(result.points, points);
        let alone = hint == HintLevel::None && !solution_seen;
        assert_eq!(result.independent_eligible, alone);
    }
}

#[test]
fn records_that_break_the_rules_are_errors() {
    let name = "song-lo-khuy-ngu";
    let good = attempt(name, &["f8f9".into()], Some(("black", "resign")));
    let error = |change: &dyn Fn(&mut AttemptView)| {
        let mut broken = good.clone();
        change(&mut broken);
        assess(&job(broken), &CancelToken::default()).unwrap_err()
    };
    error(&|a| a.state.history[0] = "f8f7".parse().unwrap());
    error(&|a| {
        a.state.reason = Some("checkmate".into());
        a.state.winner = Some(Winner::Red);
    });
    error(&|a| a.state.board = a.state.initial_board.clone().unwrap());
    error(&|a| a.terms.rule_edition = 99.try_into().unwrap());
}

#[test]
fn cancelling_leaves_no_half_verdict() {
    let name = "song-lo-khuy-ngu";
    let job = job(attempt(name, &["f8f9".into()], Some(("black", "resign"))));
    let cancel = CancelToken::default();
    cancel.cancel();
    let findings = assess(&job, &cancel).unwrap();
    assert_eq!(findings, None);
    let report = grade(&job, None, entry(name).difficulty, &solution_of(name)).unwrap();
    assert_eq!(report.status, ReportState::Cancelled);
    report.validate().unwrap();
}

/// Đường chậm hơn, nằm ngoài lời giải của kho, vẫn là đã giải khi bộ giải chứng minh được.
/// Ba thế trong kho đều phải chiếu liên tục nên không có đường như vậy, phải dùng thế riêng.
#[test]
fn a_slower_proven_win_is_still_solved() {
    let (easy, solution) = simple("4k4/R8/9/9/9/9/9/9/1R7/3K5 w", &["b1b9"], 1);
    verify(&easy, &solution).unwrap();

    let line = |history: &[&str]| {
        let history: Vec<String> = history.iter().map(|&mv| mv.into()).collect();
        let job = job(attempt_at(&easy, &history, None));
        let findings = assess(&job, &CancelToken::default()).unwrap();
        let report = grade(&job, findings.as_ref(), easy.difficulty, &solution).unwrap();
        (findings.unwrap(), report.attempt_assessment.unwrap())
    };
    let (findings, result) = line(&["b1c1", "e9f9", "c1c9"]);
    assert_eq!(findings.verdicts, [Verdict::Slower, Verdict::Best]);
    assert_eq!(findings.shortest, Some(1));
    assert_eq!(result.status, GoalStatus::SolvedVerified);
    assert_eq!(result.evidence, GoalEvidence::Proven);
    assert_eq!(result.comparison, Comparison::Different);
    assert_eq!(result.actual_solver_moves, 2);
}

/// Kho trong chương trình là kho đã kiểm, và mọi biến để học đều đi được tới hết ván.
#[test]
fn the_bundled_library_matches_the_files() {
    let library = Library::bundled().unwrap();
    let catalog = catalog();
    assert_eq!(library.version(), &catalog.catalog_version);
    assert!(library.puzzles().len() > catalog.puzzles.len());
    for (puzzle, entry) in library.puzzles().iter().zip(&catalog.puzzles) {
        // The bundled UI projects Vietnamese names without changing the source
        // catalog, keys, rule terms, positions, or proof references.
        let mut expected = catalog.public(entry).unwrap();
        expected.title = match (entry.puzzle_id.as_str(), entry.original_title.as_str()) {
            ("song-lo-khuy-ngu", "雙鷺窺魚") => "Song lộ khuy ngư (Hai cò rình cá)".into(),
            ("thu-binh-bai-chien", "收兵罷戰") => {
                "Thu binh bãi chiến (Thu quân, ngừng trận)".into()
            }
            ("hong-mon-toai-dau", "鴻門碎斗") => {
                "Hồng Môn toái đẩu (Đập đấu ở Hồng Môn)".into()
            }
            _ => expected.title,
        };
        assert_eq!(*puzzle, expected, "{}", entry.puzzle_id.as_str());
        assert!(puzzle.can_start_mvp());
        let Study {
            view: study,
            book_lines,
        } = library.study(&puzzle.key, &id("luot"), 3).unwrap();
        let solution = solution_of(entry.puzzle_id.as_str());
        assert_eq!(study.solution_sha256, digest(&solution));
        assert_eq!(library.solution(&puzzle.key), Some(&solution));
        // Sách in một biến cho mỗi thế. Phần còn lại không được ghi là của sách.
        assert_eq!(book_lines, 1);
        assert!(study.lines.len() > book_lines);
        assert_eq!(study.lines[0].moves, solution.book_line);
        for (i, line) in study.lines.iter().enumerate() {
            assert_eq!(line.explanation.contains("ách"), i < book_lines);
        }
        let goal = match entry.goal {
            dt_protocol::puzzle::PuzzleGoal::RedWin => Winner::Red,
            dt_protocol::puzzle::PuzzleGoal::Draw => Winner::Draw,
        };
        for line in &study.lines {
            assert_eq!(line.winner, goal);
        }
        let mut other = puzzle.key.clone();
        other.catalog_version = id("ban-khac");
        assert!(library.puzzle(&other).is_none());
        assert!(library.solution(&other).is_none());
        assert!(library.study(&other, &id("luot"), 3).is_none());
    }
}

/// Thế trong sách: có bằng chứng đủ mọi nước đáp. Khi ghi là chỉ xét nước chiếu thì cả cây phải chỉ gồm
/// nước chiếu.
#[test]
fn every_solved_book_puzzle_has_a_whole_proof() {
    fn all_checks(pos: &mut Position, node: &WinNode) -> bool {
        pos.try_make(node.mv.parse().unwrap()).unwrap();
        let good = pos.in_check()
            && node.replies.iter().all(|(reply, next)| {
                pos.try_make(reply.parse().unwrap()).unwrap();
                let good = all_checks(pos, next);
                pos.unmake();
                good
            });
        pos.unmake();
        good
    }

    let library = Library::bundled().unwrap();
    let like = &catalog().puzzles[0];
    let mut names = std::collections::HashSet::new();
    for line in include_str!("../puzzles/book-solved.txt").lines() {
        let entry = BookPuzzle::parse(line)
            .unwrap()
            .entry(&like.source_id, like);
        let name = entry.title.as_str();
        assert!(names.insert(entry.original_title.clone()), "{name}");
        let puzzle = library
            .puzzles()
            .iter()
            .find(|puzzle| puzzle.key.puzzle_id == entry.puzzle_id)
            .expect(name);
        assert!(puzzle.can_start_mvp(), "{name}");
        // `None` khi bằng chứng không qua được `verify`.
        let solution = library.solution(&puzzle.key).expect(name);
        let Proof::Win { claim, lines, .. } = &solution.proof else {
            panic!("{name}");
        };
        let mut pos = entry.position().unwrap();
        assert!(
            *claim != Claim::ShortestChecks || lines.iter().all(|line| all_checks(&mut pos, line)),
            "{name}"
        );
    }
}

/// Thắng bằng chiếu liên tục là thắng thật, nhưng chưa chắc nhanh nhất. Báo cáo chỉ gọi số nước
/// là tối ưu khi lần chấm này tự vét cạn được.
#[test]
fn a_checking_win_is_not_called_the_shortest() {
    let (easy, mut solution) = simple("4k4/R8/9/9/9/9/9/9/1R7/3K5 w", &["b1b9"], 1);
    let start = easy.position().unwrap();
    let mut few = Work::new(0, CancelToken::default());
    assert!(matches!(
        Forcer::checking(Color::Red, &mut few).solve(&start, 5),
        Force::Unknown { .. }
    ));
    let mut work = work();
    assert_eq!(
        Forcer::checking(Color::Red, &mut work).solve(&start, 5),
        Force::Win(1)
    );
    let Proof::Win { claim, .. } = &mut solution.proof else {
        panic!();
    };
    *claim = Claim::ShortestChecks;
    verify(&easy, &solution).unwrap();
    assert_eq!(verify_shortest(&easy, &solution, &mut work), Some(true));

    let job = job(attempt_at(&easy, &["b1b9".into()], None));
    let mut findings = assess(&job, &CancelToken::default()).unwrap().unwrap();
    let mut optimal = |shortest| {
        findings.shortest = shortest;
        let report = grade(&job, Some(&findings), easy.difficulty, &solution).unwrap();
        let result = report.attempt_assessment.unwrap();
        assert_eq!(result.status, GoalStatus::SolvedVerified);
        assert!(result.points.is_some());
        result.optimal_solver_moves
    };
    assert_eq!(optimal(None), None);
    assert_eq!(optimal(Some(1)).map(u16::from), Some(1));
}

/// Thế phải có nước lặng: engine dẫn đường, mọi nước đáp vẫn được thử đủ. Thế không thắng được
/// thì không có cây nào.
#[test]
fn an_engine_guided_win_is_a_whole_proof() {
    // Hai Xe, chưa có nước chiếu nào thắng ngay.
    let start = Position::from_fen("3k5/9/9/9/9/9/9/R8/1R7/4K4 w").unwrap();
    let mut searcher = Searcher::new(1 << 20);
    let mut guide = Guide::new(&mut searcher, CASUAL, 5_000, 10_000);
    let (moves, tree) = guide.prove(&start, 20_000).unwrap();
    assert_eq!(verify_win(&start, CASUAL, &tree).unwrap().moves, moves);

    let hopeless = entry("thu-binh-bai-chien").position().unwrap();
    assert!(
        Guide::new(&mut searcher, CASUAL, 1_000, 1_000)
            .prove(&hopeless, 5_000)
            .is_none()
    );
}

/// Giữa đường Đỏ bị chiếu và chỉ còn một nước. Engine trả lời ngay mà không đếm tới chiếu hết,
/// nên bộ giải phải đi tiếp nước đó thay vì bỏ cuộc.
#[test]
fn a_forced_move_does_not_end_the_proof() {
    let fen = "3ak1b1r/4a2Pn/4b4/4C4/9/9/cR7/n8/4A1p2/3AKC3 w - - 0 1";
    let start = Position::from_fen(fen).unwrap();
    let mut searcher = Model::bundled().searcher(8 << 20);
    let mut guide = Guide::new(&mut searcher, CASUAL, 50_000, 10_000);
    let (moves, tree) = guide.prove(&start, 1_000_000).unwrap();
    assert_eq!(verify_win(&start, CASUAL, &tree).unwrap().moves, moves);
}

/// Giải ngược cũng phải ra bằng chứng đủ, và quên các thế đã học khi xong.
#[test]
fn working_backward_gives_a_whole_proof() {
    let fen = "3ak1b1r/4a2Pn/4b4/4C4/9/9/cR7/n8/4A1p2/3AKC3 w - - 0 1";
    let start = Position::from_fen(fen).unwrap();
    let mut searcher = Model::bundled().searcher(8 << 20);
    let mut guide = Guide::new(&mut searcher, CASUAL, 20_000, 10_000);
    let time = std::time::Duration::from_secs(120);
    let (moves, tree) = guide.prove_backward(&start, time).unwrap();
    assert_eq!(verify_win(&start, CASUAL, &tree).unwrap().moves, moves);
}

/// Đỏ sắp chiếu hết, Đen chỉ sống được nhờ Xe chiếu mãi: luật thi đấu xử Đen thua, luật thường thì hòa.
#[test]
fn a_defender_who_must_check_for_ever_loses_only_under_tournament_rules() {
    let fen = "3P1k3/4P4/b2Pb4/5P3/9/3p5/9/4r1p2/9/C1C1K4 w - - 0 1";
    let start = Position::from_fen(fen).unwrap();
    let wxf = Terms {
        ruleset: dt_rules::Ruleset::Wxf2018,
        ..CASUAL
    };
    let mut searcher = Model::bundled().searcher(8 << 20);
    let mut guide = Guide::new(&mut searcher, wxf, 5_000, 10_000);
    let (_, tree) = guide.prove(&start, 50_000).unwrap();
    assert!(needs_ruling(&tree));
    let games = verify_by_playing(&start, wxf, &tree, 1_000_000).unwrap();
    assert!(games.is_some_and(|games| games > 50));
    // Cây này không bao giờ được nhận là lời giải của luật thường.
    assert!(verify_win(&start, CASUAL, &tree).is_err());
    assert!(verify_by_playing(&start, CASUAL, &tree, 1_000_000).is_err());
    let mut guide = Guide::new(&mut searcher, CASUAL, 5_000, 10_000);
    assert!(guide.prove(&start, 50_000).is_none());
}

/// Độ khó ghi trong tệp là độ khó `rate` đo được. Đo lại vài thế mỗi tệp, cả ba mức.
#[test]
fn difficulty_follows_the_effort_to_see_the_win() {
    use dt_protocol::puzzle::Difficulty::*;
    let own = include_str!("../puzzles/self-play.txt").lines();
    let book = include_str!("../puzzles/book-solved.txt").lines();
    let all: Vec<Packed> = own
        .chain(book.map(|line| line.rsplit_once('\t').unwrap().1))
        .map(|line| Packed::parse(line).unwrap())
        .collect();
    for level in [Easy, Medium, Hard] {
        let same = || all.iter().filter(|packed| packed.difficulty == level);
        assert!(same().count() >= 100, "{level:?}");
        for packed in same().step_by(60).take(5) {
            let pos = Position::from_fen(&format!("{} w - - 0 1", packed.board)).unwrap();
            assert_eq!(rate(&pos, packed.shortest), level, "{}", packed.board);
        }
    }
}

/// Thế engine tự đấu ra: thế nào cũng có bằng chứng đủ mọi nước đáp, đúng một nước đầu nhanh
/// nhất, và biến để học đi tới Đỏ thắng.
#[test]
fn every_self_play_puzzle_has_a_whole_proof() {
    let library = Library::bundled().unwrap();
    let ours = |p: &&PuzzlePublic| p.key.puzzle_id.as_str().starts_with("tu-dau-");
    let mut count = 0;
    for puzzle in library.puzzles().iter().filter(ours) {
        let name = puzzle.key.puzzle_id.as_str();
        assert!(puzzle.can_start_mvp(), "{name}");
        // `None` khi bằng chứng không qua được `verify`.
        let solution = library.solution(&puzzle.key).expect(name);
        let Proof::Win { lines, .. } = &solution.proof else {
            panic!("{name}");
        };
        assert_eq!(lines.len(), 1, "{name}");
        let study = library.study(&puzzle.key, &id("luot"), 0).unwrap();
        assert_eq!(study.book_lines, 0);
        assert!(study.view.lines.iter().all(|l| l.winner == Winner::Red));
        count += 1;
    }
    assert_eq!(
        count,
        include_str!("../puzzles/self-play.txt").lines().count()
    );
}

#[test]
fn packed_lines_round_trip_and_reject_damage() {
    for line in include_str!("../puzzles/self-play.txt").lines().take(50) {
        let packed = Packed::parse(line).unwrap();
        let solution = packed.solution(&packed.id(), &id("v")).unwrap();
        let Proof::Win {
            shortest, lines, ..
        } = &solution.proof
        else {
            panic!("{line}");
        };
        // Dòng cũ viết đủ mọi nhánh, nay nhánh lặp chỉ ghi một lần, nên so cây chứ không so chữ.
        let again = Packed::line(
            *shortest,
            Claim::Shortest,
            packed.difficulty,
            packed.board,
            lines,
        );
        assert!(again.len() <= line.len());
        let read = Packed::parse(&again).unwrap();
        assert_eq!(read.solution(&packed.id(), &id("v")).unwrap(), solution);
        let cut =
            Packed::parse(&line[..line.len() - 1]).and_then(|p| p.solution(&p.id(), &id("v")));
        assert!(cut.is_none(), "{line}");
    }
    assert!(Packed::parse("3 4k4").is_none());
    for line in include_str!("../puzzles/book-solved.txt").lines().take(50) {
        let packed = BookPuzzle::parse(line).unwrap().packed;
        let solution = packed.solution(&packed.id(), &id("v")).unwrap();
        let Proof::Win {
            shortest,
            claim,
            lines,
            ..
        } = &solution.proof
        else {
            panic!("{line}");
        };
        let again = Packed::line(*shortest, *claim, packed.difficulty, packed.board, lines);
        assert!(line.rsplit('\t').next().unwrap().len() >= again.len());
        let read = Packed::parse(&again).unwrap();
        assert_eq!(read.solution(&packed.id(), &id("v")).unwrap(), solution);
    }
}

#[test]
fn a_library_needs_exactly_one_true_solution_per_puzzle() {
    let solutions = || read::<Solutions>("solutions.json");
    let refused = |solutions| Library::new(catalog(), solutions).is_err();
    assert!(!refused(solutions()));

    let mut missing = solutions();
    missing.solutions.pop();
    assert!(refused(missing));

    let mut twice = solutions();
    twice.solutions.push(twice.solutions[0].clone());
    assert!(refused(twice));

    let mut extra = solutions();
    let mut stray = extra.solutions[0].clone();
    stray.puzzle_id = id("the-la");
    extra.solutions.push(stray);
    assert!(refused(extra));

    let mut old = solutions();
    old.catalog_version = id("ban-khac");
    assert!(refused(old));

    let mut wrong = solutions();
    let Proof::Win { shortest, .. } = &mut wrong.solutions[0].proof else {
        panic!("thế đầu là thế thắng");
    };
    *shortest += 1;
    assert!(refused(wrong));
}
