//! `cino-host <tệp ván> <danh tính>`: chạy Host không giao diện, mỗi dòng một JSON.
//!
//! Đọc lệnh từ stdin, trả lời ra stdout. Tiến trình cha quyết định danh tính, nên
//! nội dung lệnh không đổi được người chơi. Kết thúc khi stdin đóng.

use std::{
    io::{self, BufRead, Write},
    process::ExitCode,
    thread,
};

use dt_host::{CoUpSetup, Host, Setup, Start};
use dt_protocol::{co_up::CoUpQuery, Command, Id, Query};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

type Error = Box<dyn std::error::Error>;

/// Các yêu cầu chưa có trong giao ước, chỉ dùng tại máy.
#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
enum Local {
    Create {
        match_id: Id,
        setup: Setup,
        /// Cờ chấp hoặc cờ thế, thay cho `initial_board` và `initial_turn`.
        start: Option<Start>,
    },
    CreateCoUp {
        match_id: Id,
        setup: CoUpSetup,
    },
    List {},
    ListCoUp {},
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
    // Đọc theo byte: một dòng không phải UTF-8 chỉ là lệnh sai, không được làm dừng ván.
    for line in io::stdin().lock().split(b'\n') {
        let line = line?;
        if line.trim_ascii().is_empty() {
            continue;
        }
        let reply =
            answer(&host, &who, &line).unwrap_or_else(|e| json!({ "failed": e.to_string() }));
        print(&reply)?;
    }
    Ok(())
}

fn answer(host: &Host, who: &Id, line: &[u8]) -> Result<Value, Error> {
    let request: Value = serde_json::from_slice(line)?;
    let reply = match request["op"].as_str() {
        Some("create" | "create_co_up" | "list" | "list_co_up") => {
            match serde_json::from_value(request)? {
                Local::Create {
                    match_id,
                    setup,
                    start,
                } => {
                    let setup = match start {
                        Some(start) => setup.starting_from(&start)?,
                        None => setup,
                    };
                    json!(host.create(&match_id, setup)?)
                }
                Local::CreateCoUp { match_id, setup } => {
                    json!(host.create_co_up(&match_id, setup)?)
                }
                Local::List {} => json!(host.list()?),
                Local::ListCoUp {} => json!(host.list_co_up()?),
            }
        }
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

/// Ghi trọn một dòng dưới khóa stdout, để sự kiện không chen vào giữa câu trả lời.
fn print(value: &impl Serialize) -> io::Result<()> {
    let mut line = serde_json::to_vec(value)?;
    line.push(b'\n');
    let mut out = io::stdout().lock();
    out.write_all(&line)?;
    out.flush()
}
