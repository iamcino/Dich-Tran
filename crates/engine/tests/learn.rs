//! Engine tự học: cập nhật dần phải khớp với tính lại, và thay bản phải an toàn.

use std::{
    fs,
    path::{Path, PathBuf},
    sync::{
        Arc, OnceLock,
        atomic::{AtomicUsize, Ordering},
    },
};

use dt_engine::{
    CancelToken, EVAL_VERSION, Finish, Limits, MODEL, Model, Net, Options, Searcher, evaluate,
    learn::{
        LearnError, Learner, Manifest, ModelStore, Outcome, Plan, Played, Recipe, Sample, Step,
        Verdict, fit, opening, random, self_play, start,
    },
    puzzle::{Packed, Proof, verify_win},
};
use dt_rules::{Pace, Ruleset, Terms};

fn terms() -> Terms {
    Terms::new(Ruleset::CasualV1, Pace::Standard)
}

struct Dir(PathBuf);

impl Dir {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("dt-learn-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }
}

impl std::ops::Deref for Dir {
    type Target = Path;
    fn deref(&self) -> &Path {
        &self.0
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn tiny(seed: u64) -> Recipe {
    Recipe {
        epochs: 2,
        batch: 128,
        rate: 0.003,
        // Ít ván thì điểm tìm gần như trùng điểm gốc, phải có kết quả ván mới thấy là học được.
        trust: 0.7,
        seed,
        threads: 2,
        ..Recipe::default()
    }
}

/// Thế từ các ván đi ngẫu nhiên, với điểm gấp đôi điểm gốc để mạng có điều phải học. Không cần
/// tìm kiếm nên nhanh ở bản debug.
fn games() -> &'static [Sample] {
    static GAMES: OnceLock<Vec<Sample>> = OnceLock::new();
    GAMES.get_or_init(|| {
        let mut below = random(11);
        let mut samples = Vec::new();
        for _ in 0..40 {
            let mut pos = dt_rules::Position::initial();
            for _ in 0..60 {
                let moves = pos.legal_moves();
                if moves.is_empty() {
                    break;
                }
                pos.make(moves[below(moves.len())]);
                let score = (2 * evaluate(&pos)).clamp(-3_000, 3_000) as i16;
                samples.push(Sample {
                    board: *pos.board(),
                    red_to_move: pos.turn() == dt_rules::Color::Red,
                    score,
                    result: (score.signum() + 1) as u8,
                });
            }
        }
        samples
    })
}

/// Mạng thật, học vội, khác nhau theo `seed`.
fn net(seed: u64) -> Arc<Net> {
    Arc::new(fit(None, games(), tiny(seed), |_, _| true).net)
}

fn manifest(net: &Net, low: f64) -> Manifest {
    Manifest {
        id: net.id(),
        eval_version: EVAL_VERSION,
        engine_version: "test".into(),
        ruleset: "casual-v1".into(),
        parent: MODEL.into(),
        samples: 1,
        recipe: tiny(1),
        gate_nodes: 1,
        verdict: Verdict {
            pairs: 200,
            wins: 0,
            draws: 0,
            losses: 0,
            score: low,
            low,
            high: low,
        },
    }
}

fn best(mut searcher: Searcher, seed: u64) -> Finish {
    let limits = Limits {
        nodes: 2_000,
        ..Limits::default()
    };
    let cancel = CancelToken::default();
    let pos = opening(seed, 12, terms());
    let mut finish = searcher.search(&pos, terms(), limits, Options::default(), &cancel, |_| {});
    if let Finish::Best { report, .. } = &mut finish {
        report.elapsed = Default::default();
    }
    finish
}

#[test]
fn an_empty_net_plays_exactly_like_the_baseline() {
    for seed in 0..4 {
        let zero = Searcher::with_net(1 << 20, Arc::new(Net::zero()));
        assert_eq!(best(zero, seed), best(Searcher::new(1 << 20), seed));
    }
}

#[test]
fn a_net_file_is_exact_and_rejects_damage() {
    let net = net(1);
    let bytes = net.to_bytes();
    assert_eq!(Net::from_bytes(&bytes).unwrap(), *net);
    for bad in [
        &bytes[1..],
        &bytes[..bytes.len() - 1],
        b"",
        &[bytes.as_slice(), b"x"].concat(),
    ] {
        assert!(Net::from_bytes(bad).is_err());
    }
    let mut huge = bytes.clone();
    huge[8..10].copy_from_slice(&i16::MAX.to_le_bytes());
    assert!(Net::from_bytes(&huge).is_err());
}

/// Đổi màu và lật bàn thì điểm của bên đến lượt không đổi.
#[test]
fn the_net_treats_both_colours_alike() {
    let net = net(1);
    for seed in 0..10 {
        let pos = opening(seed, 9, terms());
        let board = pos.board();
        let flipped = std::array::from_fn(|sq| -board[(9 - sq / 9) * 9 + sq % 9]);
        let flipped = dt_rules::Position::from_board(flipped, pos.turn().opposite()).unwrap();
        assert_eq!(net.evaluate(&pos), net.evaluate(&flipped));
        assert_ne!(net.evaluate(&pos), evaluate(&pos), "mạng chưa học được gì");
    }
}

#[test]
fn samples_survive_a_round_trip() {
    assert!(games().len() > 100);
    for sample in games() {
        assert_eq!(Sample::from_bytes(&sample.to_bytes()), Some(*sample));
    }
    assert_eq!(Sample::from_bytes(&[255; Sample::BYTES]), None);
}

#[test]
fn learning_repeats_exactly_and_lowers_the_error() {
    let learn = || fit(None, games(), tiny(7), |_, _| true);
    let (a, b) = (learn(), learn());
    assert_eq!(a.net, b.net);
    let best = a.held_out.iter().copied().fold(f64::MAX, f64::min);
    assert!(best < a.held_out[0], "{:?}", a.held_out);
}

/// Bản kèm ứng dụng khớp với lý lịch của nó, nên không thể lỡ tay đưa vào bản chưa kiểm định.
#[test]
fn the_bundled_model_passed_the_gate() {
    let manifest = include_str!("../models/bundled.json");
    let manifest: Manifest = serde_json::from_str(manifest).unwrap();
    assert_eq!(Model::bundled().id(), manifest.id);
    assert_eq!(manifest.eval_version, EVAL_VERSION);
    assert!(manifest.verdict.better() && manifest.verdict.pairs >= 200);
}

#[test]
fn the_store_swaps_whole_models_and_goes_back() {
    let dir = Dir::new("store");
    let store = ModelStore::open(&*dir).unwrap();
    assert_eq!(store.load(), Model::bundled());

    let (first, second) = (net(1), net(2));
    assert!(
        store.promote(&first, &manifest(&first, 0.5)).is_err(),
        "ngang sức"
    );
    assert!(
        store.promote(&first, &manifest(&second, 0.6)).is_err(),
        "nhầm lý lịch"
    );
    assert_eq!(store.load(), Model::bundled());

    store.promote(&first, &manifest(&first, 0.6)).unwrap();
    store.promote(&second, &manifest(&second, 0.6)).unwrap();
    let reopened = ModelStore::open(&*dir).unwrap();
    assert_eq!(reopened.load().id(), second.id());
    assert_eq!(reopened.manifest().unwrap().id, second.id());

    assert_eq!(store.roll_back().unwrap().id(), first.id());
    assert_eq!(store.roll_back().unwrap(), Model::bundled());
}

#[test]
fn a_new_bundled_model_replaces_what_the_device_learned() {
    let dir = Dir::new("bundled");
    let store = ModelStore::open(&*dir).unwrap();
    let learned = net(1);
    store.promote(&learned, &manifest(&learned, 0.6)).unwrap();
    assert_eq!(store.load().id(), learned.id());

    // Như khi bản tự học được ghi bằng ứng dụng kèm mạng khác.
    let path = dir.join("active.json");
    let text = fs::read_to_string(&path).unwrap();
    fs::write(&path, text.replace(Model::bundled().id(), "net-cũ")).unwrap();
    assert_eq!(store.load(), Model::bundled());
}

#[test]
fn a_damaged_model_falls_back_to_the_previous_one() {
    let dir = Dir::new("damage");
    let store = ModelStore::open(&*dir).unwrap();
    let (first, second) = (net(1), net(2));
    store.promote(&first, &manifest(&first, 0.6)).unwrap();
    store.promote(&second, &manifest(&second, 0.6)).unwrap();

    let path = dir.join(format!("{}.net", second.id()));
    let mut bytes = fs::read(&path).unwrap();
    bytes[5_000] ^= 1;
    fs::write(&path, bytes).unwrap();
    assert_eq!(store.load().id(), first.id());

    fs::remove_file(dir.join(format!("{}.net", first.id()))).unwrap();
    assert_eq!(store.load(), Model::bundled());
    fs::write(dir.join("active.json"), "{").unwrap();
    assert_eq!(store.load(), Model::bundled());
}

fn small_plan() -> Plan {
    Plan {
        puzzles: 2,
        puzzle_nodes: 5_000,
        games: 20,
        nodes: 50,
        keep_games: 30,
        recipe: tiny(1),
        pairs: 2,
        gate_nodes: 100,
        tactic_nodes: 0,
        ..Plan::new(terms(), 2)
    }
}

/// Hai thế thắng được ngay và một thế chỉ có Tướng với Tốt, không ai thắng nổi.
const PUZZLES: &str = "3k5/9/9/9/9/9/9/R8/1R7/4K4 w - - 0 1
4k4/9/R8/9/9/9/9/9/1R7/3K5 w - - 0 1
4k4/9/9/9/9/2B6/9/1p2B1p2/5K3/9 w - - 0 1
";

/// Vòng giải rồi học: thế giải được thì thôi, thế chưa giải được thì mỗi bản chỉ thử một lần.
#[test]
fn the_current_model_solves_puzzles_before_it_learns() {
    let dir = Dir::new("solve");
    let store = ModelStore::open(dir.join("models")).unwrap();
    let learner = Learner::open(dir.join("data"), store).unwrap();
    let learner = learner.with_puzzles(PUZZLES);
    let round = |plan: Plan| {
        let tries = AtomicUsize::new(0);
        let count = |step| {
            let solving = usize::from(matches!(step, Step::Solving { .. }));
            tries.fetch_add(solving, Ordering::Relaxed);
        };
        let cancel = CancelToken::default();
        let outcome = learner.upgrade(plan, &[], &cancel, count).unwrap();
        (tries.into_inner(), matches!(outcome, Outcome::Promoted(_)))
    };
    let plan = Plan {
        puzzles: 9,
        ..small_plan()
    };
    let (tries, promoted) = round(plan);
    assert_eq!(tries, 3);
    let solved = learner.solved().unwrap();
    assert_eq!(solved.len(), 2);
    for line in &solved {
        let packed = Packed::parse(line).unwrap();
        assert!(PUZZLES.contains(packed.board));
        let id: dt_protocol::Id = "the".to_owned().try_into().unwrap();
        let Proof::Win { lines, .. } = packed.solution(&id, &id).unwrap().proof else {
            panic!();
        };
        let fen = format!("{} w - - 0 1", packed.board);
        let start = dt_rules::Position::from_fen(&fen).unwrap();
        verify_win(&start, terms(), &lines[0]).unwrap();
    }
    assert_eq!(round(plan).0, usize::from(promoted));
    assert_eq!(learner.solved().unwrap(), solved);
}

/// Dừng ở từng bước rồi chạy tiếp phải ra đúng kết quả như chạy một mạch.
#[test]
fn a_stopped_round_resumes_where_it_was() {
    let (whole, cut) = (Dir::new("whole"), Dir::new("cut"));
    let learner = |dir: &Dir| {
        let store = ModelStore::open(dir.join("models")).unwrap();
        let learner = Learner::open(dir.join("data"), store).unwrap();
        learner.with_puzzles(PUZZLES)
    };
    let plan = small_plan();
    let cancel = CancelToken::default();
    let expected = learner(&whole).upgrade(plan, &[], &cancel, |_| {}).unwrap();

    for stop in [
        |step| matches!(step, Step::Solving { done: 1, .. }),
        |step| matches!(step, Step::Playing { done: 1, .. }),
        |step| matches!(step, Step::Fitting { .. }),
        |step| matches!(step, Step::Gating { .. }),
    ] {
        let cancel = CancelToken::default();
        let result = learner(&cut).upgrade(plan, &[], &cancel, |step| {
            if stop(step) {
                cancel.cancel();
            }
        });
        // Hai cặp ván quá ngắn có thể xong trước khi lệnh dừng tới.
        assert!(!matches!(result, Err(LearnError::Io(_))));
        if result.is_ok() {
            return;
        }
    }
    let fitted = AtomicUsize::new(0);
    let resumed = learner(&cut)
        .upgrade(plan, &[], &cancel, |step| {
            fitted.fetch_add(
                usize::from(matches!(step, Step::Fitting { .. })),
                Ordering::Relaxed,
            );
        })
        .unwrap();
    assert_eq!(fitted.into_inner(), 0, "đã có ứng viên thì không luyện lại");
    assert_eq!(format!("{resumed:?}"), format!("{expected:?}"));
}

#[test]
fn later_rounds_keep_only_recent_games() {
    let dir = Dir::new("rounds");
    let store = ModelStore::open(dir.join("models")).unwrap();
    let learner = Learner::open(dir.join("data"), store).unwrap();
    let learner = learner.with_puzzles("");
    for _ in 0..2 {
        let outcome = learner.upgrade(small_plan(), &[], &CancelToken::default(), |_| {});
        if let Outcome::Kept { verdict } = outcome.unwrap() {
            assert!(!verdict.better());
        }
    }
    let files = fs::read_dir(dir.join("data")).unwrap().filter(|entry| {
        let name = entry.as_ref().unwrap().file_name();
        name.to_string_lossy().starts_with("games-")
    });
    assert_eq!(files.count(), 30 / 10);
}

fn played(moves: &str, winner: &str, reason: &str) -> Option<Played> {
    let mut pos = dt_rules::Position::initial();
    let mut history = Vec::new();
    for mv in moves.split_whitespace() {
        let wire: dt_protocol::Move = serde_json::from_value(serde_json::json!(mv)).unwrap();
        let (from, to) = (wire.from().index() as u8, wire.to().index() as u8);
        pos.make(dt_rules::Move::new(from, to).unwrap());
        history.push(mv);
    }
    let side = |color| match color {
        dt_rules::Color::Red => "red",
        dt_rules::Color::Black => "black",
    };
    let state = serde_json::json!({
        "v": 1, "match_id": "van", "rev": history.len() + 1, "ply": history.len(),
        "status": "finished", "turn": side(pos.turn()), "board": pos.board().to_vec(),
        "history": history, "legal": [], "check": false, "ruleset": "casual-v1",
        "reason": reason, "winner": winner,
    });
    Played::new(&serde_json::from_value(state).unwrap())
}

/// Một ván thật chỉ được học một lần, và bị quên khi không còn trong danh sách.
#[test]
fn finished_games_are_learned_once_and_forgotten_on_request() {
    let dir = Dir::new("played");
    let store = ModelStore::open(dir.join("models")).unwrap();
    let learner = Learner::open(dir.join("data"), store).unwrap();
    let learner = learner.with_puzzles("");
    let count = || {
        let files = fs::read_dir(dir.join("data")).unwrap().filter(|entry| {
            let name = entry.as_ref().unwrap().file_name();
            name.to_string_lossy().starts_with("played-")
        });
        files.count()
    };
    let opening = "h2e2 h9g7 h0g2 i9h9 i0h0 b9c7";
    let games: Vec<Played> = [
        played(opening, "red", "resign"),
        played(opening, "red", "resign"),
        played(opening, "black", "timeout"),
        played("", "red", "resign"),
    ]
    .into_iter()
    .flatten()
    .collect();
    assert_eq!(games.len(), 3, "ván chưa đi nước nào không có gì để học");
    let cancel = CancelToken::default();
    learner
        .upgrade(small_plan(), &games, &cancel, |_| {})
        .unwrap();
    assert_eq!(count(), 2);
    learner.upgrade(small_plan(), &[], &cancel, |_| {}).unwrap();
    assert_eq!(count(), 0);
}

#[test]
fn openings_repeat_by_seed() {
    let mut below = random(9);
    assert!((0..100).all(|_| below(7) < 7));
    let fen = |seed| opening(seed, 10, terms()).fen();
    assert_eq!(fen(5), fen(5));
    assert_ne!(fen(5), fen(6));
}

#[test]
fn self_play_yields_only_calm_positions() {
    let start = opening(1, 10, terms());
    let samples = self_play(None, start, 1_500, terms(), &CancelToken::default());
    assert!(!samples.is_empty());
    for sample in &samples {
        let turn = match sample.red_to_move {
            true => dt_rules::Color::Red,
            false => dt_rules::Color::Black,
        };
        let pos = dt_rules::Position::from_board(sample.board, turn).unwrap();
        assert!(!pos.in_check());
    }
    let stopped = CancelToken::default();
    stopped.cancel();
    let start = opening(1, 10, terms());
    assert!(self_play(None, start, 1_500, terms(), &stopped).is_empty());
}

/// Mọi thế trong sách đều đọc được và chơi được, kể cả sau vài lượt lệch.
#[test]
fn self_play_also_starts_from_book_positions() {
    let mut seen = std::collections::HashSet::new();
    for seed in (0..5 * 2_000).step_by(5) {
        seen.insert(start(seed, terms()).fen());
    }
    assert!(seen.len() > 1_000, "{}", seen.len());
}
