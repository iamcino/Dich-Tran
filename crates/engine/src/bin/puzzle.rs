//! `cino-puzzle`: kiểm kho thế, dựng lời giải và đánh giá một lượt giải.
//!
//! ```text
//! cino-puzzle check  <thư mục kho>              kiểm nguồn, thế, bằng chứng, vét lại số nước ít nhất
//! cino-puzzle build  <thư mục kho>              giải lại mọi thế, ghi solutions.json (giữ biến trong sách)
//! cino-puzzle public <thư mục kho>              in phần công khai theo giao ước puzzle-v1
//! cino-puzzle report <thư mục kho> <tệp việc>   đánh giá một AnalysisJob
//! cino-puzzle samples <thư mục kho>             ghi samples.json: việc và báo cáo mẫu
//! cino-puzzle win    <FEN> <số nước>            tìm đường Đỏ thắng ngắn nhất
//! cino-puzzle draw   <FEN>                      giải đúng một thế ít quân
//! cino-puzzle solve  <tệp FEN>                  engine tự giải từng thế, in thế có đường thắng đã chứng minh
//! cino-puzzle mine   <ván đầu> <số ván>         như solve, với thế nảy ra khi engine tự đấu
//! ```

use std::{
    error::Error,
    fs,
    path::Path,
    process::ExitCode,
    sync::atomic::{AtomicUsize, Ordering},
    thread,
};

use dt_engine::{
    CancelToken, Finish, Limits, Model, Options, REVIEW_VERSION, Searcher, evaluate,
    learn::opening,
    mate_distance,
    puzzle::{
        Catalog, Entry, Force, Forcer, Graph, Packed, Proof, PuzzleSolution, Sample, Solutions,
        WinNode, Work, assess, digest, grade, verify, verify_shortest,
    },
    scoring::SCORING_VERSION,
};
use dt_protocol::{
    Id, Ruleset, Snapshot, V1,
    analysis::{AnalysisJob, AnalysisReport, AnalysisSource},
    puzzle::{AttemptView, PuzzleGoal, PuzzleKey, PuzzlePublic},
};
use dt_rules::{Color, Pace, Position, Terms};
use serde::{Serialize, de::DeserializeOwned};
use serde_json::json;

type Result<T> = std::result::Result<T, Box<dyn Error>>;

/// Đủ cho mọi thế trong kho. Chỉ dùng khi soạn và kiểm, không dùng lúc chơi.
const NODES: u64 = 100_000_000;
const MAX_POSITIONS: usize = 5_000_000;
const MAX_MOVES: u32 = 8;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let result = match args.as_slice() {
        ["check", dir] => check(Path::new(dir)),
        ["build", dir] => build(Path::new(dir)),
        ["public", dir] => public(Path::new(dir)),
        ["report", dir, job] => report_file(Path::new(dir), Path::new(job)),
        ["samples", dir] => samples(Path::new(dir)),
        ["win", fen, moves] => win(fen, moves),
        ["draw", fen] => draw(fen),
        ["solve", list] => solve(Path::new(list)),
        ["mine", first, games] => mine(first, games),
        _ => Err("cách dùng ở đầu src/bin/puzzle.rs".into()),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("lỗi: {error}");
            ExitCode::FAILURE
        }
    }
}

fn read<T: DeserializeOwned>(path: &Path) -> Result<T> {
    let text = fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(serde_json::from_slice(&text).map_err(|e| format!("{}: {e}", path.display()))?)
}

fn write(path: &Path, value: &impl Serialize) -> Result<()> {
    Ok(fs::write(
        path,
        serde_json::to_string_pretty(value)? + "\n",
    )?)
}

fn work() -> Work {
    Work::new(NODES, CancelToken::default())
}

fn catalog(dir: &Path) -> Result<Catalog> {
    let catalog: Catalog = read(&dir.join("catalog.json"))?;
    catalog.validate()?;
    Ok(catalog)
}

fn solution<'a>(solutions: &'a Solutions, puzzle: &Entry) -> Result<&'a PuzzleSolution> {
    let mut found = solutions
        .solutions
        .iter()
        .filter(|solution| solution.puzzle_id == puzzle.puzzle_id);
    match (found.next(), found.next()) {
        (Some(one), None) => Ok(one),
        _ => Err(format!("{}: phải có đúng một lời giải", puzzle.puzzle_id.as_str()).into()),
    }
}

fn check(dir: &Path) -> Result<()> {
    let catalog = catalog(dir)?;
    let solutions: Solutions = read(&dir.join("solutions.json"))?;
    if solutions.catalog_version != catalog.catalog_version {
        return Err("lời giải của bản kho khác".into());
    }
    for puzzle in &catalog.puzzles {
        let id = puzzle.puzzle_id.as_str();
        let solution = solution(&solutions, puzzle)?;
        verify(puzzle, solution)?;
        let mut work = work();
        match verify_shortest(puzzle, solution, &mut work) {
            Some(true) => println!("{}: đạt, {} nút", id, work.used()),
            Some(false) => return Err(format!("{}: sai số nước ít nhất", id).into()),
            None => return Err(format!("{}: hết ngân sách", id).into()),
        }
    }
    check_packed(&dir.join("self-play.txt"), &catalog)
}

fn check_packed(path: &Path, catalog: &Catalog) -> Result<()> {
    let text = fs::read_to_string(path)?;
    let lines: Vec<&str> = text.lines().collect();
    let like = catalog.puzzles.first().ok_or("kho trống")?;
    let good = AtomicUsize::new(0);
    each(lines.len(), |i, _| {
        let right = || {
            let packed = Packed::parse(lines[i])?;
            let entry = packed.entry(i + 1, &like.source_id, like);
            let solution = packed.solution(&like.puzzle_id)?;
            verify(&entry, &solution).ok()?;
            verify_shortest(&entry, &solution, &mut work())
        };
        match right() {
            Some(true) => _ = good.fetch_add(1, Ordering::Relaxed),
            _ => eprintln!("thế tự đấu {}: không đạt", i + 1),
        }
    });
    let good = good.into_inner();
    println!("thế tự đấu: đạt {good}/{}", lines.len());
    if good == lines.len() {
        Ok(())
    } else {
        Err("có thế không đạt".into())
    }
}

fn build(dir: &Path) -> Result<()> {
    let catalog = catalog(dir)?;
    let path = dir.join("solutions.json");
    let mut solutions: Solutions = read(&path)?;
    solutions.catalog_version = catalog.catalog_version.clone();
    for solution in &mut solutions.solutions {
        let puzzle = catalog
            .entry(&solution.puzzle_id)
            .ok_or_else(|| format!("{}: không có trong kho", solution.puzzle_id.as_str()))?;
        solution.proof = prove(puzzle)?;
        verify(puzzle, solution)?;
    }
    write(&path, &solutions)
}

fn prove(puzzle: &Entry) -> Result<Proof> {
    let pos = puzzle.position()?;
    let id = puzzle.puzzle_id.as_str();
    let mut work = work();
    match puzzle.goal {
        PuzzleGoal::RedWin => {
            let mut forcer = Forcer::new(Color::Red, &mut work);
            let Force::Win(shortest) = forcer.solve(&pos, MAX_MOVES) else {
                return Err(format!("{id}: không tìm được đường thắng").into());
            };
            let lines = forcer
                .moves(&pos, shortest)
                .into_iter()
                .filter(|(_, force)| *force == Force::Win(shortest))
                .map(|(mv, _)| forcer.tree(&pos, mv, shortest))
                .collect::<Option<_>>()
                .ok_or("không dựng được cây thắng")?;
            Ok(Proof::Win {
                shortest,
                lines,
                rulesets: Ruleset::ALL.to_vec(),
            })
        }
        PuzzleGoal::Draw => {
            let graph = Graph::build(&pos, MAX_POSITIONS, &mut work)
                .ok_or_else(|| format!("{id}: quá nhiều thế"))?;
            let hold = |side| graph.hold(side);
            match (hold(Color::Red), hold(Color::Black)) {
                (Some(red), Some(black)) => Ok(Proof::Draw { red, black }),
                (None, _) => Err(format!("{id}: Đỏ không giữ được hòa").into()),
                (_, None) => Err(format!("{id}: Đỏ thắng được, mục tiêu hòa là sai").into()),
            }
        }
    }
}

fn public(dir: &Path) -> Result<()> {
    let catalog = catalog(dir)?;
    let all: Vec<PuzzlePublic> = catalog
        .puzzles
        .iter()
        .map(|entry| catalog.public(entry))
        .collect::<std::result::Result<_, _>>()?;
    println!("{}", serde_json::to_string(&all)?);
    Ok(())
}

fn report(catalog: &Catalog, solutions: &Solutions, job: &AnalysisJob) -> Result<AnalysisReport> {
    let AnalysisSource::Puzzle { attempt } = &job.source else {
        return Err("việc này không phải của một lượt giải".into());
    };
    let entry = catalog.entry(&attempt.puzzle.puzzle_id).ok_or("thế lạ")?;
    let findings = assess(job, &CancelToken::default())?;
    let solution = solution(solutions, entry)?;
    Ok(grade(job, findings.as_ref(), entry.difficulty, solution)?)
}

fn report_file(dir: &Path, path: &Path) -> Result<()> {
    let solutions: Solutions = read(&dir.join("solutions.json"))?;
    let result = report(&catalog(dir)?, &solutions, &read(path)?)?;
    println!("{}", serde_json::to_string_pretty(&result)?);
    Ok(())
}

/// Ngân sách của mẫu: đủ cho cả ba thế trên máy chậm.
const SAMPLE_NODES: u64 = 2_000_000;

#[rustfmt::skip]
const SAMPLES: [(&str, &str, &str, &str, u64); 10] = [
    ("Thắng theo biến trong sách", "song-lo-khuy-ngu",
        "f8f9 e9f9 i7f7 e8f7 i6h8 f9f8 i9h7", "", SAMPLE_NODES),
    ("Thắng bằng cách ghi trong sách", "hong-mon-toai-dau",
        "f6d7 a5d5 f8f9 e8f9 d7f8 d9e9 f8d9", "", SAMPLE_NODES),
    ("Thắng bằng nước đầu khác, nhanh ngang nhau", "hong-mon-toai-dau",
        "f8f9 e8f9 f6d7 a5d5 d7f8 d9e9 f8d9", "", SAMPLE_NODES),
    ("Giữ hòa tới khi lặp thế", "thu-binh-bai-chien",
        "e2g4 e9e8 g4e2 e8e9 e2g4 e9e8 g4e2 e8e9", "", SAMPLE_NODES),
    ("Giữ hòa bằng cách khác với bảng của kho", "thu-binh-bai-chien",
        "e2c0 e9e8 c0e2 e8e9 e2c0 e9e8 c0e2 e8e9", "", SAMPLE_NODES),
    ("Bỏ lỡ đường thắng rồi bị chiếu hết", "song-lo-khuy-ngu",
        "i9g8 c6c0", "", SAMPLE_NODES),
    ("Đen hết giờ, chưa tính là đã giải", "hong-mon-toai-dau",
        "f6d7 a5d5", "timeout red", SAMPLE_NODES),
    ("Đỏ đi nước thua rồi xin thua", "thu-binh-bai-chien",
        "f1e1 g2f2", "resign black", SAMPLE_NODES),
    ("Nộp ngay từ thế gốc, chưa đi nước nào", "song-lo-khuy-ngu",
        "", "submitted", SAMPLE_NODES),
    ("Ngân sách quá nhỏ, chưa kết luận hết các nước", "song-lo-khuy-ngu",
        "f8f9 e9f9 i7f7 e8f7 i6h8 f9f8 i9h7", "", 50),
];

fn samples(dir: &Path) -> Result<()> {
    let catalog = catalog(dir)?;
    let solutions: Solutions = read(&dir.join("solutions.json"))?;
    let mut samples = Vec::new();
    for (i, (name, puzzle, moves, end, nodes)) in SAMPLES.into_iter().enumerate() {
        let entry = catalog
            .entry(&Id::try_from(puzzle.to_owned())?)
            .ok_or("thế lạ")?;
        let attempt = attempt(&catalog, entry, i + 1, moves, end)?;
        let source = AnalysisSource::Puzzle {
            attempt: Box::new(attempt),
        };
        let job: AnalysisJob = serde_json::from_value(json!({
            "v": 1,
            "analysis_id": format!("mau-phan-tich-{}", i + 1),
            "source": source,
            "source_sha256": digest(&source),
            "model": dt_engine::MODEL,
            "eval_version": REVIEW_VERSION,
            "scoring_version": SCORING_VERSION,
            "limits": { "time_ms": 600_000, "nodes": nodes, "threads": 1 },
        }))?;
        samples.push(Sample {
            name: name.into(),
            report: report(&catalog, &solutions, &job)?,
        });
    }
    // Một dòng mỗi mẫu, vì bàn cờ 90 ô xuống dòng thì không đọc được.
    let lines: Vec<String> = samples
        .iter()
        .map(serde_json::to_string)
        .collect::<serde_json::Result<_>>()?;
    Ok(fs::write(
        dir.join("samples.json"),
        format!("[\n{}\n]\n", lines.join(",\n")),
    )?)
}

/// Lượt giải như Host sẽ ghi: mỗi nước tăng `rev` một lần, kết thúc ngoài bàn cờ tăng thêm một.
fn attempt(
    catalog: &Catalog,
    entry: &Entry,
    number: usize,
    moves: &str,
    end: &str,
) -> Result<AttemptView> {
    let start = entry.position()?;
    let mut pos = start.clone();
    let history: Vec<&str> = moves.split_whitespace().collect();
    for mv in &history {
        pos.try_make(mv.parse()?)?;
    }
    let ruled = pos.outcome_under(entry.terms()?);
    let ended = match (ruled, end.split_once(' ')) {
        (Some(end), None) => Some((end.reason.as_str(), end.winner.as_str())),
        (None, Some(end)) => Some(end),
        _ => None,
    };
    if ended.is_none() && end != "submitted" {
        return Err("mẫu chưa hết ván".into());
    }
    let mut state = json!({
        "v": 1,
        "match_id": format!("mau-van-{number}"),
        "rev": history.len() + usize::from(!end.is_empty()),
        "ply": history.len(),
        "status": if ended.is_some() { "finished" } else { "paused" },
        "turn": pos.turn().as_str(),
        "board": pos.board().to_vec(),
        "history": history,
        "legal": [],
        "check": pos.in_check(),
        "ruleset": entry.terms.ruleset,
        "initial_board": start.board().to_vec(),
        "initial_turn": "red",
    });
    if let Some((reason, winner)) = ended {
        state["reason"] = reason.into();
        state["winner"] = winner.into();
    }
    let public = catalog.public(entry)?;
    let attempt: AttemptView = serde_json::from_value(json!({
        "v": V1,
        "attempt_id": format!("mau-luot-{number}"),
        "attempt_rev": 1,
        "profile_id": "mau-nguoi-choi",
        "puzzle": PuzzleKey::clone(&public.key),
        "mode": "self_solve",
        "phase": if ended.is_some() { "finished" } else { "submitted" },
        "goal": public.goal,
        "solver_side": public.solver_side,
        "terms": public.terms,
        "state": serde_json::from_value::<Snapshot>(state)?,
        "highest_hint": "none",
        "solution_seen": false,
    }))?;
    if !attempt.matches_puzzle(&public) || !attempt.ready_for_assessment() {
        return Err("mẫu không khớp giao ước".into());
    }
    Ok(attempt)
}

fn win(fen: &str, moves: &str) -> Result<()> {
    let pos = Position::from_fen(fen)?;
    if pos.turn() != Color::Red {
        return Err("phải là lượt Đỏ".into());
    }
    let limit = moves.parse()?;
    let mut work = work();
    let mut forcer = Forcer::new(Color::Red, &mut work);
    let found = forcer.solve(&pos, limit);
    println!("{found:?}");
    if let Force::Win(n) = found {
        for (mv, force) in forcer.moves(&pos, n) {
            if force == found {
                println!("{mv}");
            }
        }
    }
    println!("{} nút", work.used());
    Ok(())
}

/// Số nút để engine tự thấy đòn, rồi để vét cạn chứng minh đòn đó. Thế quá sức thì bỏ qua.
const LOOK: u64 = 1_000_000;
const PROVE: u64 = 20_000_000;

/// Mỗi dòng in ra là một thế đã chứng minh, theo dạng của [`Packed`].
fn solve(list: &Path) -> Result<()> {
    let text = fs::read_to_string(list)?;
    let fens: Vec<&str> = text.lines().collect();
    each(fens.len(), |i, searcher| {
        if let Ok(pos) = Position::from_fen(fens[i])
            && let Some((moves, trees)) = solve_one(searcher, &pos)
        {
            println!("{}", line(&pos, moves, &trees));
        }
    });
    Ok(())
}

/// Chạy `job` cho từng số dưới `count` trên mọi nhân, mỗi luồng một engine.
fn each(count: usize, job: impl Fn(usize, &mut Searcher) + Sync) {
    let next = AtomicUsize::new(0);
    let threads = thread::available_parallelism().map_or(1, usize::from);
    thread::scope(|scope| {
        for _ in 0..threads {
            scope.spawn(|| {
                let mut searcher = Model::bundled().searcher(32 << 20);
                loop {
                    let i = next.fetch_add(1, Ordering::Relaxed);
                    if i >= count {
                        return;
                    }
                    job(i, &mut searcher);
                }
            });
        }
    });
}

/// Số nút mỗi nước khi tự đấu để tìm thế.
const PLAY: u64 = 3_000;
/// Đỏ đã hơn hẳn chừng này thì thắng là đương nhiên, không thành câu đố.
const LEAD: i32 = 400;

/// Thế nảy ra khi tự đấu: bên đến lượt có đúng một nước đầu nhanh nhất, từ hai nước trở lên, và
/// chưa hơn hẳn quân. Mỗi ván lấy nhiều nhất một thế, đường thắng dài nhất.
fn mine(first: &str, games: &str) -> Result<()> {
    let first: u64 = first.parse()?;
    let terms = terms();
    each(games.parse()?, |i, searcher| {
        let mut pos = opening(first + i as u64, 8, terms);
        let mut best: Option<(u32, String)> = None;
        while pos.ply() < 200 && pos.outcome_under(terms).is_none() {
            let Some((mv, value)) = look(searcher, &pos, PLAY) else {
                return;
            };
            if value > 0 && mate_distance(value).is_some_and(|plies| plies >= 3) {
                let red = as_red(&pos);
                if evaluate(&red) < LEAD
                    && let Some((moves, trees)) = solve_one(searcher, &red)
                    && trees.len() == 1
                    && moves >= 2
                    && best.as_ref().is_none_or(|(most, _)| moves > *most)
                {
                    best = Some((moves, line(&red, moves, &trees)));
                }
            }
            pos.make(mv);
        }
        if let Some((_, line)) = best {
            println!("{line}");
        }
    });
    Ok(())
}

fn line(pos: &Position, moves: u32, trees: &[WinNode]) -> String {
    let fen = pos.fen();
    let board = fen.split(' ').next().unwrap_or_default();
    Packed::line(moves, board, trees)
}

/// Cùng thế cờ, đổi màu và lật bàn nếu cần để Đỏ là bên đến lượt.
fn as_red(pos: &Position) -> Position {
    let board = match pos.turn() {
        Color::Red => *pos.board(),
        Color::Black => std::array::from_fn(|sq| -pos.board()[(9 - sq / 9) * 9 + sq % 9]),
    };
    Position::from_board(board, Color::Red).expect("lật bàn không làm thế cờ sai luật")
}

fn terms() -> Terms {
    Terms::new(dt_rules::Ruleset::CasualV1, Pace::Standard)
}

fn look(searcher: &mut Searcher, pos: &Position, nodes: u64) -> Option<(dt_rules::Move, i32)> {
    let limits = Limits {
        nodes,
        ..Limits::default()
    };
    let cancel = CancelToken::default();
    match searcher.search(pos, terms(), limits, Options::default(), &cancel, |_| {}) {
        Finish::Best { mv, report } => Some((mv, report.value)),
        _ => None,
    }
}

fn solve_one(searcher: &mut Searcher, pos: &Position) -> Option<(u32, Vec<WinNode>)> {
    let (_, value) = look(searcher, pos, LOOK)?;
    let plies = mate_distance(value).filter(|_| value > 0)?;
    let mut work = Work::new(PROVE, CancelToken::default());
    let mut forcer = Forcer::new(pos.turn(), &mut work);
    let Force::Win(moves) = forcer.solve(pos, plies.div_ceil(2)) else {
        return None;
    };
    let keys = forcer.moves(pos, moves);
    // Hết ngân sách giữa chừng thì chưa biết còn nước đầu nào khác.
    if keys
        .iter()
        .any(|(_, force)| matches!(force, Force::Unknown { .. }))
    {
        return None;
    }
    let best = keys.iter().filter(|(_, force)| *force == Force::Win(moves));
    let trees = best.map(|&(mv, _)| forcer.tree(pos, mv, moves));
    Some((moves, trees.collect::<Option<_>>()?))
}

fn draw(fen: &str) -> Result<()> {
    let pos = Position::from_fen(fen)?;
    let graph = Graph::build(&pos, MAX_POSITIONS, &mut work()).ok_or("quá nhiều thế")?;
    println!("{:?}, {} thế", graph.worth(&pos), graph.len());
    for mv in pos.legal_moves() {
        let mut next = pos.clone();
        next.make(mv);
        println!("{mv} {:?}", graph.worth(&next));
    }
    Ok(())
}
