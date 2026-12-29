//! `cino-host <tệp ván> <danh tính>`: chạy Host không giao diện, mỗi dòng một JSON.
//!
//! Đọc lệnh từ stdin, trả lời ra stdout. Tiến trình cha quyết định danh tính, nên
//! nội dung lệnh không đổi được người chơi. Kết thúc khi stdin đóng.

use std::{
    io::{self, BufRead, Write},
    process::ExitCode,
    sync::mpsc,
    thread,
};

use dt_engine::{
    puzzle::{assess, Library},
    Engine, EngineJob, Level, Model,
};
use dt_host::{CoUpSetup, EngineSeat, Host, Setup, Start};
use dt_protocol::{
    co_up::CoUpQuery,
    puzzle::{AttemptCommand, StartAttempt},
    Command, EngineEvent, Id, Query, Side,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

type Error = Box<dyn std::error::Error>;

/// Trần RAM của bảng chuyển vị.
const TABLE_BYTES: usize = 64 << 20;

/// Các yêu cầu chưa có trong giao ước, chỉ dùng tại máy.
#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
enum Local {
    Create {
        match_id: Id,
        setup: Setup,
        /// Cờ chấp hoặc cờ thế, thay cho `initial_board` và `initial_turn`.
        start: Option<Start>,
        /// Ghế do máy cầm.
        engine: Option<EngineSeat>,
    },
    /// Máy tìm rồi đi nước của mình. Trả lời khi đã ghi xong.
    EngineMove {
        match_id: Id,
    },
    /// Cờ úp: máy chỉ nhận view của ghế nó; HTTP chỉ nhận biên nhận.
    CoUpEngineMove {
        match_id: Id,
        expected_rev: u64,
    },
    Hint {
        match_id: Id,
        level: Level,
    },
    CreateCoUp {
        match_id: Id,
        setup: CoUpSetup,
        engine: Option<EngineSeat>,
    },
    List {},
    ListCoUp {},
}

/// Giải thế, phân tích ván và hồ sơ. `start` và `command` đúng kiểu của giao ước `puzzle-v1`.
#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
enum Training {
    Capabilities {},
    Puzzles {},
    Attempts {},
    StartAttempt {
        start: StartAttempt,
    },
    Attempt {
        attempt_id: Id,
    },
    CommandAttempt {
        command: AttemptCommand,
    },
    /// Máy tìm gợi ý, sau khi lệnh `hint` đã được nhận.
    AttemptHint {
        attempt_id: Id,
    },
    Study {
        attempt_id: Id,
    },
    /// Đánh giá lượt đã nộp hoặc đã xong. Trả lời khi đã lưu báo cáo.
    Assess {
        attempt_id: Id,
    },
    AttemptReport {
        attempt_id: Id,
    },
    /// Phân tích một bên của ván thường đã xong. Trả lời khi đã lưu báo cáo.
    ReviewGame {
        match_id: Id,
        subject: Side,
    },
    GameReport {
        match_id: Id,
        subject: Side,
    },
    Profile {},
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [path, who] = args.as_slice() else {
        eprintln!("cách dùng: cino-host <tệp ván> <danh tính>");
        return ExitCode::from(2);
    };
    match serve(path, who) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("cino-host: {e}");
            ExitCode::FAILURE
        }
    }
}

fn serve(path: &str, who: &str) -> Result<(), Error> {
    let who = Id::try_from(who.to_owned())?;
    let host = Host::open(path)?;
    // Web Full starts this CLI for each guest. Use the shipped evaluation
    // network, not the baseline; unlike desktop, guests do not auto-train.
    host.use_model(Model::bundled())?;
    host.attach_puzzles(Library::bundled()?)?;
    let engine = Engine::start(TABLE_BYTES)?;
    // Đọc theo byte: một dòng không phải UTF-8 chỉ là lệnh sai, không được làm dừng ván.
    for line in io::stdin().lock().split(b'\n') {
        let line = line?;
        if line.trim_ascii().is_empty() {
            continue;
        }
        let reply = answer(&host, &engine, &who, &line)
            .unwrap_or_else(|e| json!({ "failed": e.to_string() }));
        print(&reply)?;
    }
    Ok(())
}

fn answer(host: &Host, engine: &Engine, who: &Id, line: &[u8]) -> Result<Value, Error> {
    let request: Value = serde_json::from_slice(line)?;
    let reply = match request["op"].as_str() {
        Some(
            "create" | "engine_move" | "co_up_engine_move" | "hint" | "create_co_up" | "list"
            | "list_co_up",
        ) => {
            match serde_json::from_value(request)? {
                Local::Create {
                    match_id,
                    setup,
                    start,
                    engine,
                } => {
                    let setup = match start {
                        Some(start) => setup.starting_from(&start)?,
                        None => setup,
                    };
                    json!(match engine {
                        Some(seat) => host.create_vs_engine(&match_id, setup, seat)?,
                        None => host.create(&match_id, setup)?,
                    })
                }
                Local::EngineMove { match_id } => {
                    let best = think(engine, host.engine_turn(who, &match_id)?)?;
                    let receipt = host.submit_best(best.clone())?;
                    json!({ "best": best, "receipt": receipt })
                }
                Local::CoUpEngineMove {
                    match_id,
                    expected_rev,
                } => {
                    // Do not trust a browser-provided side or board; the Host assigns
                    // the machine seat and projects its private job independently.
                    let state = host.view(who, &match_id, None)?;
                    if state.snapshot.rev != expected_rev {
                        return Err("trạng thái ván cờ úp đã đổi".into());
                    }
                    let job = host.co_up_engine_turn(who, &match_id)?;
                    if job.rev != expected_rev {
                        job.cancel.cancel();
                        return Err("trạng thái ván cờ úp đã đổi".into());
                    }
                    let (events, inbox) = mpsc::channel();
                    engine.search_co_up(job, move |event| {
                        let _ = events.send(event);
                    })?;
                    let best = inbox.iter().last().ok_or("engine không trả lời")?;
                    // No Best/PV/job payload crosses this boundary.
                    json!({ "receipt": host.submit_best(best)? })
                }
                Local::Hint { match_id, level } => {
                    json!({ "hint": think(engine, host.hint(who, &match_id, level)?)? })
                }
                Local::CreateCoUp {
                    match_id,
                    setup,
                    engine,
                } => match engine {
                    Some(seat) => {
                        host.create_co_up_vs_engine(&match_id, setup, seat)?;
                        json!(host.view(who, &match_id, None)?)
                    }
                    None => json!(host.create_co_up(&match_id, setup)?),
                },
                Local::List {} => json!(host.list()?),
                Local::ListCoUp {} => json!(host.list_co_up()?),
            }
        }
        Some(
            "capabilities" | "puzzles" | "attempts" | "start_attempt" | "attempt"
            | "command_attempt" | "attempt_hint" | "study" | "assess" | "attempt_report"
            | "review_game" | "game_report" | "profile",
        ) => answer_training(host, engine, who, serde_json::from_value(request)?)?,
        Some("view" | "view_history" | "view_subscribe") => {
            match serde_json::from_value(request)? {
                CoUpQuery::View { match_id, viewer } => json!(host.view(who, &match_id, viewer)?),
                CoUpQuery::ViewHistory { match_id, viewer } => {
                    json!(host.view_history(who, &match_id, viewer)?)
                }
                CoUpQuery::ViewSubscribe {
                    match_id,
                    after_rev,
                    viewer,
                } => {
                    let states = host.view_subscribe(who, &match_id, after_rev, viewer)?;
                    let id = match_id.clone();
                    thread::spawn(move || {
                        for state in states {
                            if print(&json!({ "match_id": id, "view": state })).is_err() {
                                break;
                            }
                        }
                    });
                    json!({ "subscribed": match_id })
                }
            }
        }
        Some("get_state" | "history" | "subscribe") => match serde_json::from_value(request)? {
            Query::GetState { match_id } => json!(host.state(&match_id)?),
            Query::History { match_id } => json!(host.history(&match_id)?),
            Query::Subscribe {
                match_id,
                after_rev,
            } => {
                let events = host.subscribe(&match_id, after_rev)?;
                let id = match_id.clone();
                thread::spawn(move || {
                    for event in events {
                        if print(&json!({ "match_id": id, "event": event })).is_err() {
                            break;
                        }
                    }
                });
                json!({ "subscribed": match_id })
            }
        },
        Some("offer_draw" | "answer_draw") => {
            let command = dt_protocol::WireCommand::Draw(serde_json::from_value(request)?);
            json!(host.submit_wire(who, command)?)
        }
        _ => json!(host.submit(who, serde_json::from_value::<Command>(request)?)?),
    };
    Ok(reply)
}

fn answer_training(
    host: &Host,
    engine: &Engine,
    who: &Id,
    request: Training,
) -> Result<Value, Error> {
    Ok(match request {
        Training::Capabilities {} => json!(host.capabilities()?),
        Training::Puzzles {} => json!(host.puzzles()?),
        Training::Attempts {} => json!(host.attempts(who)?),
        Training::StartAttempt { start } => json!(host.start_attempt(who, start)?),
        Training::Attempt { attempt_id } => json!(host.attempt(who, &attempt_id)?),
        Training::CommandAttempt { command } => json!(host.command_attempt(who, command)?),
        Training::AttemptHint { attempt_id } => {
            json!({ "hint": think(engine, host.attempt_hint(who, &attempt_id)?)? })
        }
        Training::Study { attempt_id } => json!(host.study(who, &attempt_id)?),
        Training::Assess { attempt_id } => {
            let waiting = host.assess(who, &attempt_id)?;
            let findings = assess(&waiting.job, &waiting.cancel)?;
            json!(host.finish_assessment(&waiting.job.analysis_id, findings)?)
        }
        Training::AttemptReport { attempt_id } => json!(host.attempt_report(who, &attempt_id)?),
        Training::ReviewGame { match_id, subject } => {
            let waiting = host.review_game(who, &match_id, subject)?;
            let done = dt_engine::review(&waiting.job, &waiting.cancel, |_, _| {})?;
            json!(host.finish_review(done)?)
        }
        Training::GameReport { match_id, subject } => {
            json!(host.game_report(who, &match_id, subject)?)
        }
        Training::Profile {} => json!(host.profile(who)?),
    })
}

/// Chờ sự kiện cuối của một lần tìm.
fn think(engine: &Engine, job: EngineJob) -> Result<EngineEvent, Error> {
    let (events, inbox) = mpsc::channel();
    engine.search(job, move |event| {
        let _ = events.send(event);
    })?;
    Ok(inbox.iter().last().ok_or("engine không trả lời")?)
}

/// Ghi trọn một dòng dưới khóa stdout, để sự kiện không chen vào giữa câu trả lời.
fn print(value: &impl Serialize) -> io::Result<()> {
    let mut line = serde_json::to_vec(value)?;
    line.push(b'\n');
    let mut out = io::stdout().lock();
    out.write_all(&line)?;
    out.flush()
}
