//! `cino-puzzle`: kiểm kho thế, dựng lời giải và đánh giá một lượt giải.
//!
//! ```text
//! cino-puzzle check  <thư mục kho>              kiểm nguồn, thế, bằng chứng, vét lại số nước ít nhất
//! cino-puzzle build  <thư mục kho>              giải lại mọi thế, ghi solutions.json (giữ biến trong sách)
//! cino-puzzle public <thư mục kho>              in phần công khai theo giao ước puzzle-v1
//! cino-puzzle report <thư mục kho> <tệp việc>   đánh giá một AnalysisJob
//! cino-puzzle samples <thư mục kho>             ghi samples.json: việc và báo cáo mẫu
//! cino-puzzle win    <FEN> <số nước>            tìm đường Đỏ thắng ngắn nhất, in cả cây như solve
//! cino-puzzle draw   <FEN>                      giải đúng một thế ít quân
//! cino-puzzle solve  <tệp FEN>                  engine tự giải từng thế, in thế có đường thắng đã chứng minh
//! cino-puzzle book   <tệp thế>                  như solve, cho thế trong sách; thử thêm hai cách cho thế dài
//! cino-puzzle back   <tệp thế> <giây>           như book, nhưng chỉ giải ngược, mỗi thế chừng ấy giây
//! cino-puzzle rules  <thư mục kho>              thế thắng trong kho có còn thắng theo hai bộ luật thi đấu không
//! cino-puzzle gather <tệp thế> <tệp ra của back> các thế chỉ thắng theo luật thi đấu, dạng của book-rules.txt
//! cino-puzzle rate   <tệp gọn>                 in lại tệp với độ khó đo lại
//! cino-puzzle mine   <ván đầu> <số ván>         như solve, với thế nảy ra khi engine tự đấu
//! ```

use std::{
    error::Error,
    fs,
    path::Path,
    process::ExitCode,
    sync::{
        OnceLock,
        atomic::{AtomicUsize, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

use dt_engine::{
    CancelToken, Finish, Limits, Model, Options, REVIEW_VERSION, Searcher, evaluate,
    learn::opening,
    mate_distance,
    puzzle::{
        BookPuzzle, Catalog, Claim, Entry, Force, Forcer, Graph, Guide, Packed, Proof,
        PuzzleSolution, Sample, Solutions, WinNode, Work, assess, digest, grade, needs_ruling,
        rate, verify, verify_by_playing, verify_shortest, verify_win,
    },
    scoring::SCORING_VERSION,
};
use dt_protocol::{
    Id, Ruleset, Snapshot, V1,
    analysis::{AnalysisJob, AnalysisReport, AnalysisSource},
    puzzle::{AttemptView, Difficulty, PuzzleGoal, PuzzleKey, PuzzlePublic},
};
use dt_rules::{Color, Pace, Position, Terms};
use serde::{Serialize, de::DeserializeOwned};
use serde_json::json;

type Result<T> = std::result::Result<T, Box<dyn Error>>;

/// Đủ cho mọi thế trong kho. Chỉ dùng khi soạn và kiểm, không dùng lúc chơi.
const NODES: u64 = 100_000_000;
/// Trọng tài đánh lại một cây thắng nhờ luật trong nhiều nhất chừng này nước.
const PLAYED: usize = 50_000_000;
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
        ["book", list] => book(Path::new(list), None),
        ["back", list, seconds] => match seconds.parse() {
            Ok(seconds) => book(Path::new(list), Some(Duration::from_secs(seconds))),
            Err(_) => Err("số giây sai".into()),
        },
        ["rules", dir] => rules(Path::new(dir)),
        ["gather", list, found] => gather(Path::new(list), Path::new(found)),
        ["rate", list] => rate_file(Path::new(list)),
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
    let like = catalog.puzzles.first().ok_or("kho trống")?;
    let source = &like.source_id;
    check_packed("sách", &dir.join("book-solved.txt"), |_, line| {
        let puzzle = BookPuzzle::parse(line)?;
        Some((puzzle.entry(source, like), puzzle.packed))
    })?;
    check_packed("tự đấu", &dir.join("self-play.txt"), |i, line| {
        let packed = Packed::parse(line)?;
        Some((packed.entry(i + 1, source, like), packed))
    })
}

/// Mọi cây thắng trong kho, đánh lại theo từng bộ luật thi đấu.
fn rules(dir: &Path) -> Result<()> {
    let catalog = catalog(dir)?;
    let solutions: Solutions = read(&dir.join("solutions.json"))?;
    let like = catalog.puzzles.first().ok_or("kho trống")?;
    let mut all: Vec<(Entry, PuzzleSolution)> = Vec::new();
    for puzzle in &catalog.puzzles {
        all.push((puzzle.clone(), solution(&solutions, puzzle)?.clone()));
    }
    let source = &like.source_id;
    for name in ["book-solved.txt", "self-play.txt"] {
        let text = fs::read_to_string(dir.join(name))?;
        for (i, line) in text.lines().enumerate() {
            let (entry, packed) = if name == "self-play.txt" {
                let packed = Packed::parse(line).ok_or("dòng sai dạng")?;
                (packed.entry(i + 1, source, like), packed)
            } else {
                let puzzle = BookPuzzle::parse(line).ok_or("dòng sai dạng")?;
                (puzzle.entry(source, like), puzzle.packed)
            };
            let found = packed.solution(&entry.puzzle_id, &entry.puzzle_id);
            all.push((entry, found.ok_or("dòng sai dạng")?));
        }
    }
    for ruleset in [dt_rules::Ruleset::Wxf2018, dt_rules::Ruleset::Cxa2020] {
        let terms = Terms::new(ruleset, Pace::Standard);
        let (mut good, mut wins) = (0, 0);
        for (entry, solution) in &all {
            let Proof::Win { lines, .. } = &solution.proof else {
                continue;
            };
            wins += 1;
            let pos = entry.position()?;
            let first = lines
                .iter()
                .find_map(|line| verify_win(&pos, terms, line).err());
            match first {
                None => good += 1,
                Some(error) => println!("{}: {error}", entry.puzzle_id.as_str()),
            }
        }
        println!("{}: {good}/{wins} thế vẫn thắng", ruleset.as_str());
    }
    only_by_rule(dir)
}

/// Các thế ở `book-rules.txt`: thắng theo mỗi luật thi đấu, và không bao giờ được là thắng theo luật thường.
fn only_by_rule(dir: &Path) -> Result<()> {
    let text = fs::read_to_string(dir.join("book-rules.txt"))?;
    let lines: Vec<&str> = text.lines().collect();
    each(lines.len(), |i, _| {
        let Some(puzzle) = BookPuzzle::parse(lines[i]) else {
            return println!("dòng {}: sai dạng", i + 1);
        };
        let number = lines[i].split('\t').next().unwrap_or_default();
        let fen = format!("{} w - - 0 1", puzzle.packed.board);
        let (Ok(pos), Some(trees)) = (Position::from_fen(&fen), puzzle.packed.win_trees()) else {
            return println!("thế {number}: đọc không được");
        };
        let wins = |ruleset| {
            let terms = Terms::new(ruleset, Pace::Standard);
            let mut trees = trees.iter();
            trees.all(|tree| {
                needs_ruling(tree)
                    && matches!(verify_by_playing(&pos, terms, tree, PLAYED), Ok(Some(_)))
            })
        };
        let [casual, wxf, cxa] = [
            dt_rules::Ruleset::CasualV1,
            dt_rules::Ruleset::Wxf2018,
            dt_rules::Ruleset::Cxa2020,
        ]
        .map(wins);
        println!("thế {number}: thắng theo wxf {wxf}, cxa {cxa}, luật thường {casual}");
    });
    Ok(())
}

/// Đổi các dòng thắng nhờ luật mà `back` in ra thành dòng của `book-rules.txt`.
fn gather(list: &Path, found: &Path) -> Result<()> {
    let list = fs::read_to_string(list)?;
    for line in fs::read_to_string(found)?.lines() {
        let [number, title, "LUẬT", moves, checked, tree] =
            line.split('\t').collect::<Vec<_>>()[..]
        else {
            continue;
        };
        if !checked.starts_with("Ok(Some(") {
            continue;
        }
        let tree: WinNode = serde_json::from_str(tree)?;
        let moves = moves.parse()?;
        let place = list
            .lines()
            .find(|line| line.rsplit('\t').next() == Some(number));
        let board = place.and_then(|line| line.split(' ').next());
        let board = board.ok_or("thế không có trong danh sách")?;
        let packed = Packed::line(moves, Claim::Wins, Difficulty::Hard, board, &[tree]);
        println!("{number}\t{title}\t{title}\t{packed}");
    }
    Ok(())
}

fn check_packed(
    name: &str,
    path: &Path,
    read: impl Fn(usize, &str) -> Option<(Entry, Packed)> + Sync,
) -> Result<()> {
    let text = fs::read_to_string(path)?;
    let lines: Vec<&str> = text.lines().collect();
    let good = AtomicUsize::new(0);
    each(lines.len(), |i, _| {
        let right = || {
            let (entry, packed) = read(i, lines[i])?;
            let solution = packed.solution(&entry.puzzle_id, &entry.puzzle_id)?;
            verify(&entry, &solution).ok()?;
            verify_shortest(&entry, &solution, &mut work())
        };
        match right() {
            Some(true) => _ = good.fetch_add(1, Ordering::Relaxed),
            _ => eprintln!("thế {name} dòng {}: không đạt", i + 1),
        }
    });
    let good = good.into_inner();
    println!("thế {name}: đạt {good}/{}", lines.len());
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
                claim: Claim::Shortest,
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
    match prove_win(Forcer::new(Color::Red, &mut work), &pos, limit) {
        Some((moves, trees)) => println!("{}", line(&pos, moves, &trees)),
        None => println!("chưa chứng minh được trong {limit} nước"),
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

/// Đường chiếu liên tục dài nhất còn tìm, và cỡ bằng chứng lớn nhất còn nhận.
const MAX_CHECKS: u32 = 40;
const MAX_PROOF: usize = 100_000;
/// Số nước của Đỏ trong cả cây, tính cả các nhánh trùng nhau.
const MAX_TREE: usize = 300_000;
/// Số nút để vét cạn thêm khi đã có đường thắng. Thế dài hơn [`MAX_MOVES`] thì không thử.
const WHOLE: u64 = 1_000_000;
/// Số nút để engine tìm đường thắng ở thế gốc, rồi ở mỗi thế sau đó, xem [`Guide`]. Lần này không
/// ra, hay ra bằng chứng quá dài, thì thử lần sau.
const GUIDED: [(u64, u64); 3] = [
    (6_000_000, 300_000),
    (22_000_000, 1_000_000),
    (2_000_000, 200_000),
];
/// Số nút mỗi lần hỏi engine khi giải ngược, tăng dần khi kẹt.
const BACK: u64 = 20_000;

/// Mỗi dòng vào là FEN, tên tiếng Việt, tên gốc, số ván, cách nhau bằng dấu tab. Dòng ra theo
/// dạng của [`BookPuzzle`]. Tìm đường chiếu liên tục trước, không có thì đi theo engine. Có đường
/// thắng rồi vẫn vét cạn thêm, để nếu được thì chứng minh luôn số nước ít nhất.
fn book(list: &Path, back: Option<Duration>) -> Result<()> {
    let text = fs::read_to_string(list)?;
    let lines: Vec<&str> = text.lines().collect();
    each(lines.len(), |i, searcher| {
        let parts: Vec<&str> = lines[i].split('\t').collect();
        let [fen, title, original_title, number] = parts[..] else {
            return eprintln!("dòng {}: sai dạng", i + 1);
        };
        let Ok(pos) = Position::from_fen(fen) else {
            return eprintln!("dòng {}: FEN sai", i + 1);
        };
        let started = Instant::now();
        let mut work = Work::new(PROVE, CancelToken::default());
        let backward = |searcher: &mut Searcher, time| {
            let mut guide = Guide::new(searcher, terms(), BACK, MAX_TREE);
            guide.chases = std::env::var_os("DUOI").is_some();
            guide.watch = std::env::var_os("XEM").is_some();
            let (moves, tree) = guide.prove_backward(&pos, time)?;
            if needs_ruling(&tree) {
                // Chỉ thắng theo luật thi đấu, nên in riêng và không bao giờ vào dòng của kho thường.
                let checked = verify_by_playing(&pos, terms(), &tree, PLAYED);
                let tree = serde_json::to_string(&tree).unwrap_or_default();
                println!("{number}\t{title}\tLUẬT\t{moves}\t{checked:?}\t{tree}");
                eprintln!("{title}: thắng nhờ luật, trọng tài: {checked:?}");
                return None;
            }
            let trees = vec![tree];
            let short = Packed::line(moves, Claim::Wins, rate(&pos, moves), "", &trees);
            (short.len() <= MAX_PROOF).then_some((Claim::Wins, moves, trees))
        };
        let forward = |searcher: &mut Searcher, work: &mut Work| {
            prove_win(Forcer::checking(pos.turn(), work), &pos, MAX_CHECKS)
                .map(|(moves, trees)| (Claim::ShortestChecks, moves, trees))
                .or_else(|| {
                    GUIDED.into_iter().find_map(|(first, follow)| {
                        let mut guide = Guide::new(searcher, terms(), follow, MAX_TREE);
                        let (moves, tree) = guide.prove(&pos, first)?;
                        let trees = vec![tree];
                        let short = Packed::line(moves, Claim::Wins, rate(&pos, moves), "", &trees);
                        (short.len() <= MAX_PROOF).then_some((Claim::Wins, moves, trees))
                    })
                })
        };
        let found = match back {
            Some(time) => backward(searcher, time),
            None => forward(searcher, &mut work),
        };
        if found.is_some() {
            eprintln!("{title}: xong sau {:.0?}", started.elapsed());
        }
        let Some((mut claim, mut moves, mut trees)) = found else {
            return eprintln!("{title}: chưa chứng minh được");
        };
        let mut work = Work::new(WHOLE, CancelToken::default());
        if moves <= MAX_MOVES
            && let Some(best) = prove_win(Forcer::new(pos.turn(), &mut work), &pos, moves)
        {
            claim = Claim::Shortest;
            (moves, trees) = best;
        }
        let board = fen.split(' ').next().unwrap_or_default();
        let packed = Packed::line(moves, claim, rate(&pos, moves), board, &trees);
        if packed.len() <= MAX_PROOF {
            println!("{number}\t{title}\t{original_title}\t{packed}");
        } else {
            eprintln!("{title}: bằng chứng dài {} byte, bỏ qua", packed.len());
        }
    });
    Ok(())
}

/// Đo lại độ khó của từng thế trong tệp gọn, giữ nguyên mọi phần khác và thứ tự dòng.
fn rate_file(list: &Path) -> Result<()> {
    let text = fs::read_to_string(list)?;
    let lines: Vec<&str> = text.lines().collect();
    let rated: Vec<OnceLock<String>> = lines.iter().map(|_| OnceLock::new()).collect();
    each(lines.len(), |i, _| {
        let (book, line) = lines[i].rsplit_once('\t').unwrap_or(("", lines[i]));
        let Some(packed) = Packed::parse(line) else {
            return eprintln!("dòng {}: sai dạng", i + 1);
        };
        let Ok(pos) = Position::from_fen(&format!("{} w - - 0 1", packed.board)) else {
            return eprintln!("dòng {}: FEN sai", i + 1);
        };
        let tab = if book.is_empty() { "" } else { "\t" };
        let packed = packed.rated(rate(&pos, packed.shortest));
        _ = rated[i].set(format!("{book}{tab}{packed}"));
    });
    for line in &rated {
        println!("{}", line.get().ok_or("có dòng không đọc được")?);
    }
    Ok(())
}

/// Chạy `job` cho từng số dưới `count` trên mọi nhân, mỗi luồng một engine.
fn each(count: usize, job: impl Fn(usize, &mut Searcher) + Sync) {
    let next = AtomicUsize::new(0);
    let threads = thread::available_parallelism().map_or(1, usize::from);
    thread::scope(|scope| {
        for _ in 0..threads {
            scope.spawn(|| {
                let mut searcher = Model::bundled().searcher(256 << 20);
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
    let difficulty = rate(pos, moves);
    Packed::line(moves, Claim::Shortest, difficulty, board, trees)
}

/// Cùng thế cờ, đổi màu và lật bàn nếu cần để Đỏ là bên đến lượt.
fn as_red(pos: &Position) -> Position {
    let board = match pos.turn() {
        Color::Red => *pos.board(),
        Color::Black => std::array::from_fn(|sq| -pos.board()[(9 - sq / 9) * 9 + sq % 9]),
    };
    Position::from_board(board, Color::Red).expect("lật bàn không làm thế cờ sai luật")
}

/// Luật thường, hoặc luật thi đấu khi có `LUAT=wxf`.
fn terms() -> Terms {
    let ruleset = match std::env::var("LUAT").as_deref() {
        Ok("wxf") => dt_rules::Ruleset::Wxf2018,
        _ => dt_rules::Ruleset::CasualV1,
    };
    Terms::new(ruleset, Pace::Standard)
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
    prove_win(Forcer::new(pos.turn(), &mut work), pos, plies.div_ceil(2))
}

/// Số nước ít nhất và cây thắng của mọi nước đầu đạt được nó.
fn prove_win(mut forcer: Forcer, pos: &Position, limit: u32) -> Option<(u32, Vec<WinNode>)> {
    let Force::Win(moves) = forcer.solve(pos, limit) else {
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
