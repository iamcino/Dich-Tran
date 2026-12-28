//! `cino-trainer`: cho engine tự học trên máy này, không mạng.
//!
//! ```sh
//! cino-trainer run <thư mục> [số đợt] [số luồng] [số nút mỗi thế]    # dừng lúc nào cũng được, chạy lại là tiếp
//! cino-trainer status <thư mục>
//! cino-trainer solved <thư mục>                    # các thế đã tự giải được, theo dạng gọn
//! cino-trainer rollback <thư mục>
//! cino-trainer match <mạng | baseline> <mạng | baseline> [số cặp] [số nút] [first: bên sau tìm theo cách cũ]
//! ```
//!
//! `<thư mục>/models` là kho mạng để ứng dụng dùng, `<thư mục>/data` là dữ liệu tự đấu.

use std::{
    error::Error,
    fs,
    path::Path,
    process::ExitCode,
    sync::{Arc, Mutex, PoisonError},
    thread,
    time::Instant,
};

use dt_engine::{
    CancelToken, Limits, MODEL, Net, Options,
    learn::{Learner, Match, ModelStore, Outcome, Plan, Step, compare},
};
use dt_rules::{Pace, Ruleset, Terms};
use serde_json::json;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let done = match args.as_slice() {
        ["run", dir, rest @ ..] => run(Path::new(dir), rest),
        ["solved", dir] => solved(Path::new(dir)),
        ["status", dir] => status(Path::new(dir)),
        ["rollback", dir] => roll_back(Path::new(dir)),
        ["match", new, old, rest @ ..] => duel(new, old, rest),
        _ => {
            eprintln!("cách dùng: cino-trainer run|status|rollback <thư mục>, hoặc match <a> <b>");
            return ExitCode::from(2);
        }
    };
    match done {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("cino-trainer: {e}");
            ExitCode::FAILURE
        }
    }
}

fn terms() -> Terms {
    Terms::new(Ruleset::CasualV1, Pace::Standard)
}

fn cores() -> usize {
    thread::available_parallelism().map_or(1, usize::from)
}

fn store(dir: &Path) -> std::io::Result<ModelStore> {
    ModelStore::open(dir.join("models"))
}

fn run(dir: &Path, rest: &[&str]) -> Result<(), Box<dyn Error>> {
    let rounds: usize = rest.first().map_or(Ok(1), |n| n.parse())?;
    let threads: usize = rest.get(1).map_or(Ok(cores()), |n| n.parse())?;
    let puzzle_nodes: u64 = rest.get(2).map_or(Ok(12_000_000), |n| n.parse())?;
    let learner = Learner::open(dir.join("data"), store(dir)?)?;
    for _ in 0..rounds {
        let started = Instant::now();
        let shown = Mutex::new(None);
        // Máy này rảnh, nên bản nào cũng thử hết các thế còn mở, và tìm sâu hơn ứng dụng.
        let plan = Plan {
            puzzles: usize::MAX,
            puzzle_nodes,
            ..Plan::new(terms(), threads)
        };
        let before = learner.solved()?.len();
        let outcome = learner.upgrade(plan, &[], &CancelToken::default(), |step| {
            let (name, done, of) = match step {
                Step::Reviewing { done, of } => ("xem lại ván", done, of),
                Step::Solving { done, of } => ("giải thế", done, of),
                Step::Playing { done, of } => ("tự đấu", done, of),
                Step::Fitting { done, of } => ("luyện", done, of),
                Step::Gating { done, of } => ("kiểm định", done, of),
            };
            // Mỗi phần mười một dòng là đủ để theo dõi.
            let now = Some((name, done * 10 / of));
            let mut shown = shown.lock().unwrap_or_else(PoisonError::into_inner);
            if *shown != now {
                *shown = now;
                eprintln!("{name} {done}/{of}");
            }
        })?;
        let seconds = started.elapsed().as_secs();
        let result = match outcome {
            Outcome::Promoted(manifest) => json!({ "result": "promoted", "manifest": manifest }),
            Outcome::Kept { verdict } => json!({ "result": "kept", "verdict": verdict }),
            Outcome::Blunders { found, needed } => {
                json!({ "result": "blunders", "found": found, "needed": needed })
            }
        };
        println!(
            "{}",
            json!({ "seconds": seconds, "solved": learner.solved()?.len() - before, "outcome": result })
        );
    }
    Ok(())
}

fn solved(dir: &Path) -> Result<(), Box<dyn Error>> {
    let learner = Learner::open(dir.join("data"), store(dir)?)?;
    for line in learner.solved()? {
        println!("{line}");
    }
    Ok(())
}

fn status(dir: &Path) -> Result<(), Box<dyn Error>> {
    let store = store(dir)?;
    let status = json!({ "model": store.load().id(), "manifest": store.manifest() });
    println!("{}", serde_json::to_string_pretty(&status)?);
    Ok(())
}

fn roll_back(dir: &Path) -> Result<(), Box<dyn Error>> {
    println!("{}", json!({ "model": store(dir)?.roll_back()?.id() }));
    Ok(())
}

fn duel(new: &str, old: &str, rest: &[&str]) -> Result<(), Box<dyn Error>> {
    let read = |path: &str| -> Result<Option<Arc<Net>>, Box<dyn Error>> {
        Ok(match path {
            MODEL => None,
            path => Some(Arc::new(Net::from_bytes(&fs::read(path)?)?)),
        })
    };
    let old_search = match rest.get(2) {
        Some(&"first") => Options::FIRST,
        _ => Options::default(),
    };
    let rules = Match {
        pairs: rest.first().map_or(Ok(200), |n| n.parse())?,
        round: 0,
        limits: Limits {
            nodes: rest.get(1).map_or(Ok(20_000), |n| n.parse())?,
            ..Limits::default()
        },
        options: [Options::default(), old_search],
        threads: cores(),
        terms: terms(),
    };
    let (new, old) = (read(new)?, read(old)?);
    let verdict = compare(
        new.as_ref(),
        old.as_ref(),
        rules,
        &CancelToken::default(),
        |_| {},
    );
    println!("{}", serde_json::to_string_pretty(&verdict)?);
    Ok(())
}
