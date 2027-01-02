//! Isolated browser-local analysis pilot; never a Host/receipt/score authority.
use dt_engine::{CancelToken, Finish, Level, Limits, Model};
use dt_rules::{Move, Pace, Position, Ruleset, Terms};
use serde::{Deserialize, Serialize};
use std::{cell::RefCell, str::FromStr, time::Duration};

const BUNDLED: &str = include_str!("../../crates/engine/models/bundled.json");
const MAX_REQUEST: usize = 64 * 1024;
const MAX_PLIES: usize = 2048;
const TT_BYTES: usize = 8 << 20;
thread_local! {
    static IO: RefCell<Io> = RefCell::new(Io::default());
    static MODEL: Model = Model::bundled();
}
#[derive(Default)]
struct Io {
    input: Vec<u8>,
    output: Vec<u8>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Request {
    op: Op,
    start_fen: Option<String>,
    moves: Vec<String>,
    ruleset: String,
    pace: String,
    rules_edition: u32,
    expected_fen: Option<String>,
    expected_ply: usize,
    level: Option<String>,
    nodes: Option<u64>,
    time_ms: Option<u64>,
}
#[derive(Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Op {
    Verify,
    Search,
}
#[derive(Serialize)]
struct State {
    board: Vec<i8>,
    check: bool,
    fen: String,
    ply: usize,
    turn: &'static str,
    legal: Vec<String>,
    outcome: Option<Terminal>,
}
#[derive(Serialize)]
struct Terminal {
    winner: &'static str,
    reason: &'static str,
}
#[derive(Serialize)]
struct Answer {
    source: &'static str,
    verified_by_host: bool,
    model: String,
    state: State,
    best_move: Option<String>,
    pv: Vec<String>,
    depth: Option<u32>,
    nodes: Option<u64>,
    elapsed_ms: Option<u128>,
}
fn fail(s: &str) -> String {
    s.to_owned()
}
fn replay(r: &Request) -> Result<(Position, Terms), String> {
    let ruleset = Ruleset::from_str(&r.ruleset).map_err(|e| e.to_string())?;
    let pace = match r.pace.as_str() {
        "standard" => Pace::Standard,
        "rapid" => Pace::Rapid,
        _ => return Err(fail("unknown pace")),
    };
    let terms = Terms {
        ruleset,
        pace,
        edition: r.rules_edition,
    };
    if !terms.is_supported() {
        return Err(fail("unsupported rules edition"));
    }
    if r.moves.len() > MAX_PLIES || r.moves.len() != r.expected_ply {
        return Err(fail("history length mismatch/limit"));
    }
    let mut p = match &r.start_fen {
        None => Position::initial(),
        Some(fen) if fen.len() <= 128 => Position::from_fen(fen).map_err(|e| e.to_string())?,
        Some(_) => return Err(fail("FEN length limit")),
    };
    for (i, m) in r.moves.iter().enumerate() {
        if p.outcome_under(terms).is_some() {
            return Err(format!("move after terminal at {i}"));
        }
        let mv = Move::from_str(m).map_err(|e| format!("move {i}: {e}"))?;
        p.try_make(mv).map_err(|e| format!("move {i}: {e:?}"))?;
    }
    if r.expected_fen.as_ref().is_some_and(|fen| fen != &p.fen()) {
        return Err(fail("position revision mismatch"));
    }
    Ok((p, terms))
}
fn state(p: &Position, terms: Terms) -> State {
    let outcome = p.outcome_under(terms).map(|o| Terminal {
        winner: o.winner.as_str(),
        reason: o.reason.as_str(),
    });
    State {
        board: p.board().to_vec(),
        check: p.in_check(),
        fen: p.fen(),
        ply: p.ply(),
        turn: if p.turn() == dt_rules::Color::Red {
            "red"
        } else {
            "black"
        },
        legal: if outcome.is_none() {
            p.legal_moves().iter().map(ToString::to_string).collect()
        } else {
            vec![]
        },
        outcome,
    }
}
// This pilot uses the actual new bundled net for all local fixed levels. It does not claim the Host's
// profile/adaptive or full style policy. Portable Auto is deliberately refused until profile semantics exist.
fn limits(r: &Request) -> Result<Limits, String> {
    let (level, nodes, ms) = match r.level.as_deref() {
        Some("easy") => (Level::Easy, 600, 1000),
        Some("medium") => (Level::Medium, 20_000, 2000),
        Some("hard") => (Level::Hard, 400_000, 5000),
        Some("master") => (Level::Master, 1_000_000, 5000),
        Some("auto") => {
            return Err(fail(
                "auto requires trusted player profile; unavailable in this pilot",
            ));
        }
        _ => return Err(fail("unknown fixed level")),
    };
    let cap_nodes = r.nodes.unwrap_or(nodes);
    let cap_ms = r.time_ms.unwrap_or(ms);
    if cap_nodes == 0 || cap_nodes > nodes || cap_ms == 0 || cap_ms > ms {
        return Err(fail("requested budget exceeds level limit"));
    }
    Ok(Limits {
        nodes: cap_nodes,
        time: Some(Duration::from_millis(cap_ms)),
        threads: 1,
        ..level.limits()
    })
}
pub fn run_json(input: &[u8]) -> Vec<u8> {
    fn execute(input: &[u8]) -> Result<Answer, String> {
        if input.len() > MAX_REQUEST {
            return Err(fail("request too large"));
        }
        let r: Request =
            serde_json::from_slice(input).map_err(|e| format!("invalid request: {e}"))?;
        let (p, terms) = replay(&r)?;
        MODEL.with(|model| {
            // Fail closed if bundled weight decode fell back to baseline or model ID mismatches manifest.
            let expected =
                serde_json::from_str::<serde_json::Value>(BUNDLED).map_err(|e| e.to_string())?;
            if model.net().is_none()
                || expected.get("id").and_then(|v| v.as_str()) != Some(model.id())
            {
                return Err(fail("bundled model invalid"));
            }
            let mut answer = Answer {
                source: "local_device_unverified",
                verified_by_host: false,
                model: model.id().to_owned(),
                state: state(&p, terms),
                best_move: None,
                pv: vec![],
                depth: None,
                nodes: None,
                elapsed_ms: None,
            };
            if matches!(r.op, Op::Search) {
                let budget = limits(&r)?;
                let mut searcher = model.searcher(TT_BYTES);
                match searcher.search(
                    &p,
                    terms,
                    budget,
                    model.options(),
                    &CancelToken::default(),
                    |_| {},
                ) {
                    Finish::Best { mv, report } => {
                        // Independent legality validation in WASM; caller must re-check current revision before use.
                        if !p.is_legal(mv) || answer.state.outcome.is_some() {
                            return Err(fail("search returned illegal move"));
                        }
                        answer.best_move = Some(mv.to_string());
                        answer.pv = report.pv.iter().map(ToString::to_string).collect();
                        answer.depth = Some(report.depth);
                        answer.nodes = Some(report.nodes);
                        answer.elapsed_ms = Some(report.elapsed.as_millis());
                    }
                    Finish::Over(_) => {}
                    Finish::Cancelled => return Err(fail("search cancelled")),
                }
            }
            Ok(answer)
        })
    }
    match execute(input) {
        Ok(a) => serde_json::to_vec(&a).expect("answer serialization"),
        Err(error) => serde_json::to_vec(&serde_json::json!({"error":error,"source":"local_device_unverified","verified_by_host":false})).expect("error serialization"),
    }
}
// Browser writes into a bounded, Rust-owned Vec and copies output before next call. No raw pointer dereference in Rust.
#[unsafe(no_mangle)]
pub extern "C" fn dt_local_alloc(n: u32) -> *mut u8 {
    if n == 0 || n as usize > MAX_REQUEST {
        return std::ptr::null_mut();
    }
    IO.with_borrow_mut(|io| {
        io.input.resize(n as usize, 0);
        io.input.as_mut_ptr()
    })
}
#[unsafe(no_mangle)]
pub extern "C" fn dt_local_run() -> *const u8 {
    IO.with_borrow_mut(|io| {
        io.output = run_json(&io.input);
        io.output.as_ptr()
    })
}
#[unsafe(no_mangle)]
pub extern "C" fn dt_local_len() -> u32 {
    IO.with_borrow(|io| io.output.len() as u32)
}
