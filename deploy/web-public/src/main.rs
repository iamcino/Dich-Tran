//! Dịch Trận web-public: nhận kỳ phổ đóng góp tự nguyện, phát lại bằng
//! dt-rules cùng commit, lưu SQLite riêng ở trạng thái quarantine.
//!
//! Không framework, không cookie, không CORS. Không ghi IP, User-Agent,
//! referrer hay giờ chính xác vào DB hoặc log; chỉ ngày UTC.

use dt_rules::{Move, Pace, Position, Ruleset, Terms, Winner};
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const SCHEMA: &str = "dt-public-game-v1";
const CONSENT_VERSION: &str = "2026-12-v1";
const SCHEMA_V2: &str = "dt-public-game-v2";
const CONSENT_VERSION_V2: &str = "2026-12-v2";
const VALIDATOR_VERSION: &str = "dt-public-validator-v1";
const MAX_BODY: usize = 32 * 1024;
const MAX_HEADER: usize = 8 * 1024;
const MAX_PLY: usize = 512;
const MAX_CONNECTIONS: usize = 64;
const REPLAY_PARALLEL: usize = 2;
const REPLAY_QUEUE: usize = 16;
const RATE_PER_MINUTE: f64 = 60.0;
const RATE_BURST: f64 = 20.0;
const DAILY_CAP: i64 = 5_000;
const DB_CAP_BYTES: u64 = 250 * 1024 * 1024;
const RETENTION_DAYS: i64 = 90;

// ---------------------------------------------------------------- payload

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
struct ClientBuild {
    head: String,
    wasm_sha256: String,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
struct GameResult {
    winner: String,
}

/// Nguồn tự khai của từng ghế. Không xác minh danh tính hay suy đoán từ HTTP.
#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
enum Actor {
    Human,
    Agent,
    Assisted,
    NativeEngine,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
struct Actors {
    red: Actor,
    black: Actor,
}

// Khác Option<T> mặc định: trường hiện diện với null không hợp lệ.
// Giữ đúng v1 (hai trường hoàn toàn vắng mặt), kể cả hash canonical/retry cũ.
fn present_non_null<'de, D, T>(de: D) -> Result<Option<T>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: Deserialize<'de>,
{
    T::deserialize(de).map(Some)
}

/// Giao ước dt-public-game-v1/v2. Thứ tự trường cố định để hash canonical ổn định.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
struct Submission {
    schema: String,
    consent_version: String,
    client_build: ClientBuild,
    ruleset: String,
    rules_edition: u32,
    pace: String,
    start: String,
    mode: String,
    human_side: Option<String>,
    machine_level: Option<String>,
    undo_count: u32,
    moves: Vec<String>,
    result: GameResult,
    #[serde(
        default,
        deserialize_with = "present_non_null",
        skip_serializing_if = "Option::is_none"
    )]
    consent: Option<bool>,
    #[serde(
        default,
        deserialize_with = "present_non_null",
        skip_serializing_if = "Option::is_none"
    )]
    actors: Option<Actors>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Withdraw {
    receipt: String,
}

/// SHA-256 (FIPS 180-4) tự cài để crate ít phụ thuộc; test vector ở cuối file.
fn sha256(bytes: &[u8]) -> [u8; 32] {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
        0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
        0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
        0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
        0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
        0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
        0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];
    let bit_len = (bytes.len() as u64) * 8;
    let mut msg = bytes.to_vec();
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_be_bytes());
    for block in msg.chunks_exact(64) {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([
                block[i * 4],
                block[i * 4 + 1],
                block[i * 4 + 2],
                block[i * 4 + 3],
            ]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let (mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh) =
            (h[0], h[1], h[2], h[3], h[4], h[5], h[6], h[7]);
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let t1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);
            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(t1);
            d = c;
            c = b;
            b = a;
            a = t1.wrapping_add(t2);
        }
        for (slot, v) in h.iter_mut().zip([a, b, c, d, e, f, g, hh]) {
            *slot = slot.wrapping_add(v);
        }
    }
    let mut out = [0u8; 32];
    for (i, v) in h.iter().enumerate() {
        out[i * 4..i * 4 + 4].copy_from_slice(&v.to_be_bytes());
    }
    out
}

fn sha256_hex(bytes: &[u8]) -> String {
    sha256(bytes).iter().map(|b| format!("{b:02x}")).collect()
}

fn is_hex(s: &str, len: usize) -> bool {
    s.len() == len
        && s.bytes()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
}

/// Kiểm cấu trúc (400) và chính sách (403). Trả mã lỗi HTTP.
fn validate_shape(s: &Submission, cfg: &Config) -> Result<Ruleset, u16> {
    match (s.schema.as_str(), s.consent_version.as_str()) {
        (SCHEMA, CONSENT_VERSION) => {
            if s.consent.is_some() || s.actors.is_some() {
                return Err(400);
            }
        }
        (SCHEMA_V2, CONSENT_VERSION_V2) => {
            if s.consent != Some(true) {
                return Err(403);
            }
            if s.actors.is_none() {
                return Err(400);
            }
        }
        _ => return Err(403),
    }
    if s.pace != "standard" || s.start != "standard" {
        return Err(403);
    }
    let ruleset: Ruleset = s.ruleset.parse().map_err(|_| 400u16)?;
    match s.mode.as_str() {
        "machine" => {
            if !matches!(s.human_side.as_deref(), Some("red" | "black"))
                || !matches!(s.machine_level.as_deref(), Some("easy" | "medium" | "hard"))
            {
                return Err(400);
            }
        }
        "local" => {
            if s.human_side.is_some() || s.machine_level.is_some() {
                return Err(400);
            }
        }
        _ => return Err(400),
    }
    if let Some(actors) = &s.actors {
        // human_side là tên wire cũ: ghế đối diện engine tích hợp,
        // có thể là người, agent hoặc người được hỗ trợ.
        let consistent = match (s.mode.as_str(), s.human_side.as_deref()) {
            ("machine", Some("red")) => {
                actors.red != Actor::NativeEngine && actors.black == Actor::NativeEngine
            }
            ("machine", Some("black")) => {
                actors.black != Actor::NativeEngine && actors.red == Actor::NativeEngine
            }
            ("local", None) => {
                actors.red != Actor::NativeEngine && actors.black != Actor::NativeEngine
            }
            _ => false,
        };
        if !consistent {
            return Err(400);
        }
    }
    if s.moves.is_empty() || s.moves.len() > MAX_PLY {
        return Err(400);
    }
    for m in &s.moves {
        if m.parse::<Move>().is_err() {
            return Err(400);
        }
    }
    if !matches!(s.result.winner.as_str(), "red" | "black" | "draw") {
        return Err(400);
    }
    if !is_hex(&s.client_build.head, 40) || !is_hex(&s.client_build.wasm_sha256, 64) {
        return Err(400);
    }
    // Allowlist tuple head + wasm_sha256 + rules_edition.
    let tuple = (
        s.client_build.head.clone(),
        s.client_build.wasm_sha256.clone(),
        s.rules_edition,
    );
    if !cfg.allowlist.contains(&tuple) {
        return Err(403);
    }
    Ok(ruleset)
}

/// Phát lại ván từ thế đầu. Ok(reason) khi ván kết thúc hợp lệ và winner khớp.
fn replay(s: &Submission, ruleset: Ruleset) -> Result<&'static str, u16> {
    let terms = Terms {
        ruleset,
        pace: Pace::Standard,
        edition: s.rules_edition,
    };
    if !terms.is_supported() {
        return Err(422);
    }
    let mut pos = Position::initial();
    for text in &s.moves {
        if pos.outcome_under(terms).is_some() {
            return Err(422); // đi tiếp sau khi ván đã kết thúc
        }
        let mv: Move = text.parse().map_err(|_| 400u16)?;
        pos.try_make(mv).map_err(|_| 422u16)?;
    }
    let outcome = pos.outcome_under(terms).ok_or(422u16)?; // chưa kết thúc
    let winner = match outcome.winner {
        Winner::Red => "red",
        Winner::Black => "black",
        Winner::Draw => "draw",
    };
    if winner != s.result.winner {
        return Err(422);
    }
    Ok(outcome.reason.as_str())
}

fn game_hash(s: &Submission) -> String {
    let canonical = format!(
        "{}\0{}\0{}\0{}",
        s.ruleset,
        s.rules_edition,
        s.start,
        s.moves.join(" ")
    );
    sha256_hex(canonical.as_bytes())
}

// ---------------------------------------------------------------- config

#[derive(Clone)]
struct Config {
    bind: String,
    db: PathBuf,
    origin: String,
    allowlist: HashSet<(String, String, u32)>,
}

impl Config {
    fn from_env() -> Result<Self, String> {
        let allow_raw = std::env::var("DT_PUBLIC_BUILDS").unwrap_or_default();
        let mut allowlist = HashSet::new();
        for entry in allow_raw.split(';').filter(|e| !e.trim().is_empty()) {
            let parts: Vec<&str> = entry.trim().split(',').collect();
            if parts.len() != 3 {
                return Err("DT_PUBLIC_BUILDS sai dạng head,wasm_sha256,edition;...".into());
            }
            let edition: u32 = parts[2]
                .trim()
                .parse()
                .map_err(|_| "DT_PUBLIC_BUILDS edition không phải số")?;
            allowlist.insert((
                parts[0].trim().to_owned(),
                parts[1].trim().to_owned(),
                edition,
            ));
        }
        Ok(Self {
            bind: std::env::var("DT_PUBLIC_BIND").unwrap_or_else(|_| "127.0.0.1:8787".into()),
            db: std::env::var("DT_PUBLIC_DB")
                .unwrap_or_else(|_| "dt-public.sqlite".into())
                .into(),
            origin: std::env::var("DT_PUBLIC_ORIGIN")
                .unwrap_or_else(|_| "https://cotuong.cino.work".into()),
            allowlist,
        })
    }
}

// ---------------------------------------------------------------- ngày UTC

fn today_utc() -> (i64, String) {
    let days = (SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
        / 86_400) as i64;
    (days, day_string(days))
}

/// Ngày từ số ngày kể từ 1970-01-01 (thuật toán civil của Howard Hinnant).
fn day_string(days: i64) -> String {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    format!("{y:04}-{m:02}-{d:02}")
}

// ---------------------------------------------------------------- DB

fn open_db(path: &Path) -> rusqlite::Result<Connection> {
    let mut conn = Connection::open(path)?;
    conn.pragma_update(None, "journal_mode", "WAL")?;
    conn.pragma_update(None, "synchronous", "FULL")?;
    conn.pragma_update(None, "busy_timeout", 5_000)?;
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS records(
            id INTEGER PRIMARY KEY,
            game_hash TEXT NOT NULL UNIQUE,
            payload_hash TEXT NOT NULL,
            receipt_hash TEXT NOT NULL UNIQUE,
            payload_json TEXT NOT NULL,
            reason TEXT NOT NULL,
            validator_version TEXT NOT NULL,
            received_day TEXT NOT NULL,
            exported INTEGER NOT NULL DEFAULT 0,
            status TEXT NOT NULL DEFAULT 'quarantine',
            replay_validated INTEGER NOT NULL DEFAULT 1);
         CREATE TABLE IF NOT EXISTS revocations(
            receipt_hash TEXT PRIMARY KEY,
            revoked_day TEXT NOT NULL,
            game_hash TEXT);
         CREATE TABLE IF NOT EXISTS counters(
            day TEXT NOT NULL,
            kind TEXT NOT NULL,
            n INTEGER NOT NULL DEFAULT 0,
            PRIMARY KEY(day, kind));",
    )?;
    // V1 already exported receipt-only revocations. Their game hashes cannot be
    // reconstructed after the record is deleted; preserve them as NULL, flag count.
    // Serialize migrations so serve/export/purge can safely open the same old DB.
    let tx = conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
    let has_game_hash = {
        let mut stmt = tx.prepare("PRAGMA table_info(revocations)")?;
        let columns = stmt.query_map([], |r| r.get::<_, String>(1))?;
        columns
            .collect::<Result<Vec<_>, _>>()?
            .iter()
            .any(|n| n == "game_hash")
    };
    if !has_game_hash {
        tx.execute_batch("ALTER TABLE revocations ADD COLUMN game_hash TEXT")?;
    }
    tx.execute_batch("CREATE INDEX IF NOT EXISTS revocations_game_hash ON revocations(game_hash)")?;
    tx.commit()?;
    Ok(conn)
}

fn db_bytes(path: &Path) -> u64 {
    let mut total = 0;
    for suffix in ["", "-wal", "-shm"] {
        let p = PathBuf::from(format!("{}{suffix}", path.display()));
        total += std::fs::metadata(p).map(|m| m.len()).unwrap_or(0);
    }
    total
}

fn bump_counter(conn: &Connection, day: &str, kind: &str) {
    let _ = conn.execute(
        "INSERT INTO counters(day,kind,n) VALUES(?1,?2,1)
         ON CONFLICT(day,kind) DO UPDATE SET n=n+1",
        params![day, kind],
    );
}

fn counter(conn: &Connection, day: &str, kind: &str) -> i64 {
    conn.query_row(
        "SELECT n FROM counters WHERE day=?1 AND kind=?2",
        params![day, kind],
        |r| r.get(0),
    )
    .optional()
    .ok()
    .flatten()
    .unwrap_or(0)
}

// ---------------------------------------------------------------- giới hạn

struct TokenBucket {
    tokens: f64,
    last: Instant,
}

impl TokenBucket {
    fn take(&mut self) -> bool {
        let now = Instant::now();
        let refill = now.duration_since(self.last).as_secs_f64() * RATE_PER_MINUTE / 60.0;
        self.tokens = (self.tokens + refill).min(RATE_BURST);
        self.last = now;
        if self.tokens >= 1.0 {
            self.tokens -= 1.0;
            true
        } else {
            false
        }
    }
}

/// Tối đa 2 replay song song, hàng chờ 16, đầy thì từ chối ngay.
struct ReplayGate {
    state: Mutex<(usize, usize)>, // (đang chạy, đang chờ)
    free: Condvar,
}

struct ReplayPermit<'a> {
    gate: &'a ReplayGate,
}

impl ReplayGate {
    fn acquire(&self) -> Option<ReplayPermit<'_>> {
        let mut st = self.state.lock().unwrap();
        if st.0 < REPLAY_PARALLEL {
            st.0 += 1;
            return Some(ReplayPermit { gate: self });
        }
        if st.1 >= REPLAY_QUEUE {
            return None;
        }
        st.1 += 1;
        loop {
            let (guard, timeout) = self.free.wait_timeout(st, Duration::from_secs(10)).unwrap();
            st = guard;
            if st.0 < REPLAY_PARALLEL {
                st.1 -= 1;
                st.0 += 1;
                return Some(ReplayPermit { gate: self });
            }
            if timeout.timed_out() {
                st.1 -= 1;
                return None;
            }
        }
    }
}

impl Drop for ReplayPermit<'_> {
    fn drop(&mut self) {
        let mut st = self.gate.state.lock().unwrap();
        st.0 -= 1;
        self.gate.free.notify_one();
    }
}

// ---------------------------------------------------------------- HTTP

struct State {
    cfg: Config,
    db: Mutex<Connection>,
    bucket: Mutex<TokenBucket>,
    gate: ReplayGate,
}

struct Request {
    method: String,
    path: String,
    origin: Option<String>,
    content_type: Option<String>,
    content_encoding: Option<String>,
    idempotency_key: Option<String>,
    body: Vec<u8>,
    peer_loopback: bool,
}

fn reply(code: u16, status: &str) -> (u16, String) {
    (code, format!("{{\"status\":\"{status}\"}}"))
}

fn reject(state: &State, code: u16) -> (u16, String) {
    // Chỉ counter theo mã, không lưu payload, không log dữ liệu.
    let (_, day) = today_utc();
    // try_lock: đường lỗi DB có thể đang giữ khóa, không được tự khóa chết.
    if let Ok(conn) = state.db.try_lock() {
        bump_counter(&conn, &day, &format!("reject_{code}"));
    }
    eprintln!("event=reject code={code}");
    reply(code, "rejected")
}

fn valid_receipt_key(key: &str) -> bool {
    // Khóa ngẫu nhiên >= 128 bit do client sinh: 22..=128 ký tự base64url/hex.
    (22..=128).contains(&key.len())
        && key
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

fn handle_submission(state: &State, req: &Request) -> (u16, String) {
    if req.origin.as_deref() != Some(state.cfg.origin.as_str()) {
        return reject(state, 403);
    }
    if req.content_encoding.is_some() {
        return reject(state, 400);
    }
    if !req
        .content_type
        .as_deref()
        .is_some_and(|t| t.starts_with("application/json"))
    {
        return reject(state, 400);
    }
    let Some(key) = req
        .idempotency_key
        .as_deref()
        .filter(|k| valid_receipt_key(k))
    else {
        return reject(state, 400);
    };
    let sub: Submission = match serde_json::from_slice::<Submission>(&req.body) {
        Ok(s) => s,
        Err(_) => return reject(state, 400),
    };
    let ruleset = match validate_shape(&sub, &state.cfg) {
        Ok(r) => r,
        Err(code) => return reject(state, code),
    };
    if !state.bucket.lock().unwrap().take() {
        return reject(state, 429);
    }
    let (_, day) = today_utc();
    let (daily_full, db_full) = {
        let conn = state.db.lock().unwrap();
        (
            counter(&conn, &day, "accepted") >= DAILY_CAP,
            db_bytes(&state.cfg.db) >= DB_CAP_BYTES,
        )
    };
    if daily_full {
        return reject(state, 429);
    }
    if db_full {
        return reject(state, 503);
    }
    let Some(_permit) = state.gate.acquire() else {
        return reject(state, 503);
    };
    let reason = match replay(&sub, ruleset) {
        Ok(r) => r,
        Err(code) => return reject(state, code),
    };
    let canonical = serde_json::to_string(&sub).unwrap();
    let payload_hash = sha256_hex(canonical.as_bytes());
    let receipt_hash = sha256_hex(key.as_bytes());
    let g_hash = game_hash(&sub);

    let mut conn = state.db.lock().unwrap();
    // Khối riêng để transaction kết thúc trước khi dùng lại conn.
    let outcome: Option<(u16, String)> = (|| {
        let tx = conn.transaction().ok()?;
        // Retry cùng khóa: cùng payload trả biên nhận cũ, khác payload 409.
        let by_receipt: Option<String> = tx
            .query_row(
                "SELECT payload_hash FROM records WHERE receipt_hash=?1",
                params![receipt_hash],
                |r| r.get(0),
            )
            .optional()
            .ok()
            .flatten();
        if let Some(existing) = by_receipt {
            return Some(if existing == payload_hash {
                reply(200, "accepted")
            } else {
                reply(409, "conflict")
            });
        }
        // Không vô tình khôi phục đóng góp đã rút khi client retry.
        let revoked_key: bool = tx
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM revocations WHERE receipt_hash=?1)",
                params![receipt_hash],
                |r| r.get(0),
            )
            .ok()?;
        if revoked_key {
            return Some(reply(409, "withdrawn"));
        }
        let revoked_game: bool = tx
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM revocations WHERE game_hash=?1)",
                params![g_hash],
                |r| r.get(0),
            )
            .ok()?;
        if revoked_game {
            // Same generic response as duplicate: no disclosure of withdrawal.
            return Some(reply(200, "already_exists"));
        }
        // Trùng ván khác khóa: không lộ biên nhận của người trước.
        let by_game: Option<i64> = tx
            .query_row(
                "SELECT id FROM records WHERE game_hash=?1",
                params![g_hash],
                |r| r.get(0),
            )
            .optional()
            .ok()
            .flatten();
        if by_game.is_some() {
            return Some(reply(200, "already_exists"));
        }
        tx.execute(
            "INSERT INTO records(game_hash,payload_hash,receipt_hash,payload_json,reason,
                                 validator_version,received_day,status,replay_validated)
             VALUES(?1,?2,?3,?4,?5,?6,?7,'quarantine',1)",
            params![
                g_hash,
                payload_hash,
                receipt_hash,
                canonical,
                reason,
                VALIDATOR_VERSION,
                day
            ],
        )
        .ok()?;
        tx.commit().ok()?;
        Some(reply(201, "accepted"))
    })();
    match outcome {
        Some((201, body)) => {
            bump_counter(&conn, &day, "accepted");
            eprintln!("event=accepted");
            (201, body)
        }
        Some(other) => other,
        None => {
            drop(conn);
            reject(state, 503)
        }
    }
}

fn handle_withdraw(state: &State, req: &Request) -> (u16, String) {
    if req.origin.as_deref() != Some(state.cfg.origin.as_str()) {
        return reject(state, 403);
    }
    if req.content_encoding.is_some()
        || !req
            .content_type
            .as_deref()
            .is_some_and(|t| t.starts_with("application/json"))
    {
        return reject(state, 400);
    }
    if !state.bucket.lock().unwrap().take() {
        return reject(state, 429);
    }
    let body: Withdraw = match serde_json::from_slice::<Withdraw>(&req.body) {
        Ok(b) if valid_receipt_key(&b.receipt) => b,
        _ => return reject(state, 400),
    };
    let receipt_hash = sha256_hex(body.receipt.as_bytes());
    let (_, day) = today_utc();
    let mut conn = state.db.lock().unwrap();
    let tx = match conn.transaction() {
        Ok(t) => t,
        Err(_) => return reject(state, 503),
    };
    let found: Option<(String, i64)> = match tx
        .query_row(
            "SELECT game_hash,exported FROM records WHERE receipt_hash=?1",
            params![receipt_hash],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()
    {
        Ok(found) => found,
        Err(_) => return reject(state, 503),
    };
    match found {
        Some((game_hash, _was_exported)) => {
            if tx
                .execute(
                    "DELETE FROM records WHERE receipt_hash=?1",
                    params![receipt_hash],
                )
                .is_err()
            {
                return reject(state, 503);
            }
            // Tombstone even before export: same game must not return via retry.
            if tx
                .execute(
                    "INSERT INTO revocations(receipt_hash,revoked_day,game_hash) VALUES(?1,?2,?3)",
                    params![receipt_hash, day, game_hash],
                )
                .is_err()
            {
                return reject(state, 503);
            }
            if tx.commit().is_err() {
                return reject(state, 503);
            }
            eprintln!("event=withdrawn");
            reply(200, "withdrawn")
        }
        // Mã không tồn tại cũng trả như đã xóa, không lộ thông tin.
        None => reply(200, "withdrawn"),
    }
}

fn handle(state: &State, req: &Request) -> (u16, String) {
    match (req.method.as_str(), req.path.as_str()) {
        ("GET", "/healthz") if req.peer_loopback => reply(200, "ok"),
        ("POST", "/api/v1/submissions") => handle_submission(state, req),
        ("POST", "/api/v1/withdraw") => handle_withdraw(state, req),
        _ => reply(404, "not_found"),
    }
}

fn read_request(stream: &TcpStream) -> Option<Result<Request, u16>> {
    let peer_loopback = stream
        .peer_addr()
        .map(|a| a.ip().is_loopback())
        .unwrap_or(false);
    let mut reader = BufReader::new(stream.try_clone().ok()?);
    let mut line = String::new();
    if reader.read_line(&mut line).ok()? == 0 {
        return None;
    }
    let mut parts = line.split_whitespace();
    let method = parts.next()?.to_owned();
    let path = parts.next()?.split('?').next()?.to_owned();
    let mut req = Request {
        method,
        path,
        origin: None,
        content_type: None,
        content_encoding: None,
        idempotency_key: None,
        body: Vec::new(),
        peer_loopback,
    };
    let mut content_length: Option<usize> = None;
    let mut header_bytes = line.len();
    loop {
        let mut h = String::new();
        if reader.read_line(&mut h).ok()? == 0 {
            return Some(Err(400));
        }
        header_bytes += h.len();
        if header_bytes > MAX_HEADER {
            return Some(Err(400));
        }
        let h = h.trim_end();
        if h.is_empty() {
            break;
        }
        let Some((name, value)) = h.split_once(':') else {
            return Some(Err(400));
        };
        let value = value.trim().to_owned();
        match name.trim().to_ascii_lowercase().as_str() {
            "origin" => req.origin = Some(value),
            "content-type" => req.content_type = Some(value),
            "content-encoding" => req.content_encoding = Some(value),
            "idempotency-key" => req.idempotency_key = Some(value),
            "content-length" => content_length = value.parse().ok(),
            "transfer-encoding" => return Some(Err(400)),
            _ => {}
        }
    }
    if req.method == "POST" {
        let Some(len) = content_length else {
            return Some(Err(400));
        };
        if len > MAX_BODY {
            return Some(Err(413));
        }
        req.body = vec![0u8; len];
        if reader.read_exact(&mut req.body).is_err() {
            return Some(Err(400));
        }
    }
    Some(Ok(req))
}

fn write_response(stream: &mut TcpStream, code: u16, body: &str) {
    let reason = match code {
        200 => "OK",
        201 => "Created",
        400 => "Bad Request",
        403 => "Forbidden",
        404 => "Not Found",
        409 => "Conflict",
        413 => "Payload Too Large",
        422 => "Unprocessable Entity",
        429 => "Too Many Requests",
        _ => "Service Unavailable",
    };
    let _ = write!(
        stream,
        "HTTP/1.1 {code} {reason}\r\nContent-Type: application/json\r\n\
         Content-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
}

fn serve(cfg: Config) -> Result<(), String> {
    let conn = open_db(&cfg.db).map_err(|e| format!("mở DB: {e}"))?;
    let listener = TcpListener::bind(&cfg.bind).map_err(|e| format!("bind {}: {e}", cfg.bind))?;
    eprintln!("event=listening");
    let state = Arc::new(State {
        cfg,
        db: Mutex::new(conn),
        bucket: Mutex::new(TokenBucket {
            tokens: RATE_BURST,
            last: Instant::now(),
        }),
        gate: ReplayGate {
            state: Mutex::new((0, 0)),
            free: Condvar::new(),
        },
    });
    let live = Arc::new(AtomicUsize::new(0));
    for stream in listener.incoming() {
        let Ok(mut stream) = stream else { continue };
        if live.fetch_add(1, Ordering::SeqCst) >= MAX_CONNECTIONS {
            live.fetch_sub(1, Ordering::SeqCst);
            write_response(&mut stream, 503, "{\"status\":\"rejected\"}");
            continue;
        }
        let state = Arc::clone(&state);
        let live = Arc::clone(&live);
        std::thread::spawn(move || {
            let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
            let _ = stream.set_write_timeout(Some(Duration::from_secs(5)));
            match read_request(&stream) {
                Some(Ok(req)) => {
                    let (code, body) = handle(&state, &req);
                    write_response(&mut stream, code, &body);
                }
                Some(Err(code)) => {
                    let (code, body) = reject(&state, code);
                    write_response(&mut stream, code, &body);
                }
                None => {}
            }
            live.fetch_sub(1, Ordering::SeqCst);
        });
    }
    Ok(())
}

// ---------------------------------------------------------------- export/purge

fn export(db: &Path, out: &Path) -> Result<(), String> {
    let mut conn = open_db(db).map_err(|e| e.to_string())?;
    let tx = conn.transaction().map_err(|e| e.to_string())?;
    let mut lines = String::new();
    let mut count = 0usize;
    {
        let mut stmt = tx
            .prepare(
                "SELECT payload_json,reason,validator_version,received_day,status,game_hash
                 FROM records ORDER BY id",
            )
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, String>(3)?,
                    r.get::<_, String>(4)?,
                    r.get::<_, String>(5)?,
                ))
            })
            .map_err(|e| e.to_string())?;
        for row in rows {
            let (payload, reason, validator, day, status, dataset_game_hash) =
                row.map_err(|e| e.to_string())?;
            let mut value: serde_json::Value =
                serde_json::from_str(&payload).map_err(|e| e.to_string())?;
            // Không suy diễn tác nhân v1 từ human_side, IP hay UA. v2 chỉ tự khai.
            // Parse theo kiểu để không đưa provenance từ payload tay chèn vào DB.
            let parsed: Submission = serde_json::from_str(&payload).map_err(|e| e.to_string())?;
            let actor_provenance = match parsed.schema.as_str() {
                SCHEMA_V2
                    if parsed.actors.is_some()
                        && parsed.consent == Some(true)
                        && parsed.consent_version == CONSENT_VERSION_V2 =>
                {
                    "self_declared"
                }
                SCHEMA
                    if parsed.actors.is_none()
                        && parsed.consent.is_none()
                        && parsed.consent_version == CONSENT_VERSION =>
                {
                    "unknown"
                }
                _ => return Err("unsupported stored submission version".into()),
            };
            // Không receipt/IP/UA/giờ chính xác; actor chỉ là enum hữu hạn.
            if dataset_game_hash != game_hash(&parsed) {
                return Err("stored game hash mismatch".into());
            }
            value["meta"] = serde_json::json!({
                "game_hash": dataset_game_hash,
                "actor_provenance": actor_provenance,
                "reason": reason,
                "validator_version": validator,
                "received_day": day,
                "status": status,
                "replay_validated": true,
            });
            lines.push_str(&serde_json::to_string(&value).unwrap());
            lines.push('\n');
            count += 1;
        }
    }
    let revoked: Vec<String> = {
        let mut stmt = tx
            .prepare("SELECT DISTINCT game_hash FROM revocations WHERE game_hash IS NOT NULL ORDER BY game_hash")
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |r| r.get::<_, String>(0))
            .map_err(|e| e.to_string())?;
        rows.collect::<Result<_, _>>().map_err(|e| e.to_string())?
    };
    let legacy_unmappable: i64 = tx
        .query_row(
            "SELECT COUNT(*) FROM revocations WHERE game_hash IS NULL",
            [],
            |r| r.get(0),
        )
        .map_err(|e| e.to_string())?;
    tx.execute("UPDATE records SET exported=1", [])
        .map_err(|e| e.to_string())?;
    std::fs::write(out, &lines).map_err(|e| e.to_string())?;
    let (_, day) = today_utc();
    let manifest = serde_json::json!({
        "schema": "dt-public-export-v2",
        "submission_schemas": [SCHEMA, SCHEMA_V2],
        "generated_day": day,
        "records": count,
        "ndjson_sha256": sha256_hex(lines.as_bytes()),
        "revoked_game_hashes": revoked,
        "legacy_unmappable_revocations": legacy_unmappable,
    });
    let manifest_path = out.with_extension("manifest.json");
    std::fs::write(
        &manifest_path,
        serde_json::to_string_pretty(&manifest).unwrap() + "\n",
    )
    .map_err(|e| e.to_string())?;
    tx.commit().map_err(|e| e.to_string())?;
    println!("exported={count} manifest={}", manifest_path.display());
    Ok(())
}

fn purge(db: &Path) -> Result<(), String> {
    let conn = open_db(db).map_err(|e| e.to_string())?;
    let (days, _) = today_utc();
    let cutoff = day_string(days - RETENTION_DAYS);
    let records = conn
        .execute(
            "DELETE FROM records WHERE received_day < ?1",
            params![cutoff],
        )
        .map_err(|e| e.to_string())?;
    let revocations = conn
        .execute(
            "DELETE FROM revocations WHERE revoked_day < ?1",
            params![cutoff],
        )
        .map_err(|e| e.to_string())?;
    conn.execute_batch("PRAGMA wal_checkpoint(TRUNCATE); VACUUM;")
        .map_err(|e| e.to_string())?;
    println!("purged_records={records} purged_revocations={revocations} cutoff={cutoff}");
    Ok(())
}

fn arg_value(args: &[String], flag: &str) -> Option<PathBuf> {
    args.windows(2)
        .find(|w| w[0] == flag)
        .map(|w| PathBuf::from(&w[1]))
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let result = match args.get(1).map(String::as_str) {
        None | Some("serve") => Config::from_env().and_then(serve),
        Some("export") => {
            let cfg = Config::from_env();
            match cfg {
                Ok(cfg) => {
                    let db = arg_value(&args, "--db").unwrap_or(cfg.db);
                    let out = arg_value(&args, "--out")
                        .unwrap_or_else(|| PathBuf::from("dt-public-export.ndjson"));
                    export(&db, &out)
                }
                Err(e) => Err(e),
            }
        }
        Some("purge") => match Config::from_env() {
            Ok(cfg) => purge(&arg_value(&args, "--db").unwrap_or(cfg.db)),
            Err(e) => Err(e),
        },
        Some(other) => Err(format!(
            "lệnh lạ {other:?}; dùng serve | export --out <file> | purge"
        )),
    };
    if let Err(e) = result {
        eprintln!("event=fatal");
        eprintln!("{e}");
        std::process::exit(1);
    }
}

// ---------------------------------------------------------------- test

#[cfg(test)]
mod tests {
    use super::*;

    const HEAD: &str = "0123456789abcdef0123456789abcdef01234567";
    const WASM: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";

    /// Mã đi lại lặp thế: casual hòa ở 8 ply (lặp 3), WXF hòa ở 12 ply
    /// (lặp 4), CXA 2020 Đỏ thua vì lặp sớm ở 12 ply (edition 2).
    fn shuttle(cycles: usize) -> Vec<String> {
        let one = ["b0c2", "b9c7", "c2b0", "c7b9"];
        (0..cycles)
            .flat_map(|_| one.iter().map(|s| s.to_string()))
            .collect()
    }

    fn submission(ruleset: &str, moves: Vec<String>, winner: &str) -> Submission {
        Submission {
            schema: SCHEMA.into(),
            consent_version: CONSENT_VERSION.into(),
            client_build: ClientBuild {
                head: HEAD.into(),
                wasm_sha256: WASM.into(),
            },
            ruleset: ruleset.into(),
            rules_edition: Terms::EDITION,
            pace: "standard".into(),
            start: "standard".into(),
            mode: "machine".into(),
            human_side: Some("red".into()),
            machine_level: Some("medium".into()),
            undo_count: 0,
            moves,
            result: GameResult {
                winner: winner.into(),
            },
            consent: None,
            actors: None,
        }
    }

    fn state() -> (State, PathBuf) {
        static SEQ: AtomicUsize = AtomicUsize::new(0);
        let dir = std::env::temp_dir().join(format!(
            "dt-public-test-{}-{}",
            std::process::id(),
            SEQ.fetch_add(1, Ordering::SeqCst)
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let db = dir.join("test.sqlite");
        let cfg = Config {
            bind: "127.0.0.1:0".into(),
            db: db.clone(),
            origin: "https://cotuong.cino.work".into(),
            allowlist: HashSet::from([(HEAD.into(), WASM.into(), Terms::EDITION)]),
        };
        let conn = open_db(&db).unwrap();
        (
            State {
                cfg,
                db: Mutex::new(conn),
                bucket: Mutex::new(TokenBucket {
                    tokens: RATE_BURST,
                    last: Instant::now(),
                }),
                gate: ReplayGate {
                    state: Mutex::new((0, 0)),
                    free: Condvar::new(),
                },
            },
            dir,
        )
    }

    fn post(state: &State, sub: &Submission, key: &str) -> (u16, String) {
        let req = Request {
            method: "POST".into(),
            path: "/api/v1/submissions".into(),
            origin: Some(state.cfg.origin.clone()),
            content_type: Some("application/json".into()),
            content_encoding: None,
            idempotency_key: Some(key.into()),
            body: serde_json::to_vec(sub).unwrap(),
            peer_loopback: false,
        };
        handle(state, &req)
    }

    fn record_count(state: &State) -> i64 {
        state
            .db
            .lock()
            .unwrap()
            .query_row("SELECT COUNT(*) FROM records", [], |r| r.get(0))
            .unwrap()
    }

    fn v2(mut sub: Submission, red: Actor, black: Actor) -> Submission {
        sub.schema = SCHEMA_V2.into();
        sub.consent_version = CONSENT_VERSION_V2.into();
        sub.consent = Some(true);
        sub.actors = Some(Actors { red, black });
        sub
    }

    fn raw_post(state: &State, value: &serde_json::Value, key: &str) -> u16 {
        let req = Request {
            method: "POST".into(),
            path: "/api/v1/submissions".into(),
            origin: Some(state.cfg.origin.clone()),
            content_type: Some("application/json".into()),
            content_encoding: None,
            idempotency_key: Some(key.into()),
            body: serde_json::to_vec(value).unwrap(),
            peer_loopback: false,
        };
        handle(state, &req).0
    }

    #[test]
    fn v2_accepts_declared_participants_and_validates_roles() {
        let (st, _dir) = state();
        let mut machine = v2(
            submission("casual-v1", shuttle(2), "draw"),
            Actor::Agent,
            Actor::NativeEngine,
        );
        assert_eq!(post(&st, &machine, "key-agent-0123456789ab").0, 201);
        machine.human_side = Some("black".into());
        assert_eq!(post(&st, &machine, "key-bad-0123456789abc").0, 400);
        machine.actors = Some(Actors {
            red: Actor::NativeEngine,
            black: Actor::Assisted,
        });
        assert_eq!(validate_shape(&machine, &st.cfg), Ok(Ruleset::CasualV1));
        machine.actors = Some(Actors {
            red: Actor::Human,
            black: Actor::Agent,
        });
        assert_eq!(validate_shape(&machine, &st.cfg), Err(400));

        let mut local = v2(
            submission("wxf-2018", shuttle(3), "draw"),
            Actor::Human,
            Actor::Agent,
        );
        local.mode = "local".into();
        local.human_side = None;
        local.machine_level = None;
        assert_eq!(post(&st, &local, "key-local-0123456789ab").0, 201);
        local.actors = Some(Actors {
            red: Actor::Agent,
            black: Actor::Agent,
        });
        assert_eq!(validate_shape(&local, &st.cfg), Ok(Ruleset::Wxf2018));
        local.actors = Some(Actors {
            red: Actor::NativeEngine,
            black: Actor::Human,
        });
        assert_eq!(validate_shape(&local, &st.cfg), Err(400));
        local.actors = Some(Actors {
            red: Actor::Agent,
            black: Actor::Agent,
        });
        local.human_side = Some("black".into());
        assert_eq!(validate_shape(&local, &st.cfg), Err(400));
        assert_eq!(record_count(&st), 2);
    }

    #[test]
    fn v2_explicit_consent_and_strict_enums() {
        let (st, _dir) = state();
        let sub = v2(
            submission("casual-v1", shuttle(2), "draw"),
            Actor::Human,
            Actor::NativeEngine,
        );
        let good = serde_json::to_value(&sub).unwrap();
        let key = "key-consent-0123456789";
        let mut wrong = good.clone();
        wrong["consent"] = false.into();
        assert_eq!(raw_post(&st, &wrong, key), 403);
        wrong = good.clone();
        wrong.as_object_mut().unwrap().remove("consent");
        assert_eq!(raw_post(&st, &wrong, key), 403);
        wrong = good.clone();
        wrong["consent"] = serde_json::Value::Null;
        assert_eq!(raw_post(&st, &wrong, key), 400);
        wrong = good.clone();
        wrong["consent_version"] = CONSENT_VERSION.into();
        assert_eq!(raw_post(&st, &wrong, key), 403);
        wrong = good.clone();
        wrong.as_object_mut().unwrap().remove("actors");
        assert_eq!(raw_post(&st, &wrong, key), 400);
        wrong = good.clone();
        wrong["actors"]["red"] = "unknown".into();
        assert_eq!(raw_post(&st, &wrong, key), 400);
        wrong = good.clone();
        wrong["actors"]["agent_name"] = "A-user@example.test".into();
        assert_eq!(raw_post(&st, &wrong, key), 400);
        wrong = good.clone();
        wrong["schema"] = SCHEMA.into();
        wrong["consent_version"] = CONSENT_VERSION.into();
        assert_eq!(raw_post(&st, &wrong, key), 400);
        wrong = serde_json::to_value(submission("casual-v1", shuttle(2), "draw")).unwrap();
        wrong["actors"] = serde_json::Value::Null;
        assert_eq!(raw_post(&st, &wrong, key), 400);
        assert_eq!(record_count(&st), 0);
    }

    #[test]
    fn v1_legacy_retry_hash_and_v2_export_replay_dedup_withdraw() {
        let (st, dir) = state();
        let old = submission("casual-v1", shuttle(2), "draw");
        // Canonical string produced by the legacy v1 encoder.
        let legacy = format!(
            r#"{{"schema":"dt-public-game-v1","consent_version":"2026-12-v1","client_build":{{"head":"{HEAD}","wasm_sha256":"{WASM}"}},"ruleset":"casual-v1","rules_edition":{},"pace":"standard","start":"standard","mode":"machine","human_side":"red","machine_level":"medium","undo_count":0,"moves":{},"result":{{"winner":"draw"}}}}"#,
            Terms::EDITION,
            serde_json::to_string(&shuttle(2)).unwrap()
        );
        assert_eq!(serde_json::to_string(&old).unwrap(), legacy);
        let old_key = "key-old-0123456789abcd";
        let db = st.cfg.db.clone();
        {
            let conn = st.db.lock().unwrap();
            conn.execute(
                "INSERT INTO records(game_hash,payload_hash,receipt_hash,payload_json,reason,validator_version,received_day)
                 VALUES(?1,?2,?3,?4,'repetition',?5,?6)",
                params![game_hash(&old),sha256_hex(legacy.as_bytes()),sha256_hex(old_key.as_bytes()),legacy,VALIDATOR_VERSION,today_utc().1],
            ).unwrap();
        }
        assert_eq!(post(&st, &old, old_key).0, 200);
        let duplicate = v2(old, Actor::Agent, Actor::NativeEngine);
        let (code, body) = post(&st, &duplicate, "key-dupe-0123456789abc");
        assert_eq!(code, 200);
        assert!(body.contains("already_exists"));
        assert_eq!(post(&st, &duplicate, old_key).0, 409);

        let mut new = v2(
            submission("cxa-2020", shuttle(3), "black"),
            Actor::Agent,
            Actor::NativeEngine,
        );
        let new_key = "key-new-0123456789abcd";
        assert_eq!(post(&st, &new, new_key).0, 201);
        assert_eq!(post(&st, &new, new_key).0, 200);
        new.result.winner = "red".into();
        assert_eq!(post(&st, &new, "key-forged-0123456789a").0, 422);
        assert_eq!(record_count(&st), 2);
        let out = dir.join("actors.ndjson");
        export(&db, &out).unwrap();
        let text = std::fs::read_to_string(&out).unwrap();
        let rows: Vec<serde_json::Value> = text
            .lines()
            .map(|s| serde_json::from_str(s).unwrap())
            .collect();
        assert_eq!(rows[0]["meta"]["actor_provenance"], "unknown");
        assert!(rows[0].get("actors").is_none());
        assert_eq!(rows[1]["meta"]["actor_provenance"], "self_declared");
        assert_eq!(rows[1]["actors"]["red"], "agent");
        assert_eq!(rows[1]["actors"]["black"], "native_engine");
        assert_eq!(rows[1]["meta"]["reason"], "early_repetition");
        assert_eq!(rows[1]["meta"]["status"], "quarantine");
        assert_eq!(rows[1]["meta"]["replay_validated"], true);
        let revoked_game_hash = rows[1]["meta"]["game_hash"].as_str().unwrap().to_owned();
        assert_eq!(revoked_game_hash, game_hash(&new));
        assert!(!text.contains(new_key));
        assert!(!text.contains(old_key));
        let manifest: serde_json::Value = serde_json::from_str(
            &std::fs::read_to_string(dir.join("actors.manifest.json")).unwrap(),
        )
        .unwrap();
        assert_eq!(manifest["schema"], "dt-public-export-v2");
        assert_eq!(manifest["ndjson_sha256"], sha256_hex(text.as_bytes()));
        let req = Request {
            method: "POST".into(),
            path: "/api/v1/withdraw".into(),
            origin: Some(st.cfg.origin.clone()),
            content_type: Some("application/json".into()),
            content_encoding: None,
            idempotency_key: None,
            body: serde_json::to_vec(&serde_json::json!({"receipt":new_key})).unwrap(),
            peer_loopback: false,
        };
        assert_eq!(handle(&st, &req).0, 200);
        assert_eq!(record_count(&st), 1);
        let conn = st.db.lock().unwrap();
        let revoked: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM revocations WHERE receipt_hash=?1",
                params![sha256_hex(new_key.as_bytes())],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(revoked, 1);
        drop(conn);
        new.result.winner = "black".into();
        assert_eq!(post(&st, &new, new_key).0, 409);
        let (code, body) = post(&st, &new, "key-new-dupe-0123456789ab");
        assert_eq!(code, 200);
        assert!(body.contains("already_exists"));
        assert_eq!(record_count(&st), 1);

        let out2 = dir.join("after.ndjson");
        export(&db, &out2).unwrap();
        let after = std::fs::read_to_string(&out2).unwrap();
        assert!(!after.contains(&revoked_game_hash));
        let manifest2: serde_json::Value = serde_json::from_str(
            &std::fs::read_to_string(dir.join("after.manifest.json")).unwrap(),
        )
        .unwrap();
        assert_eq!(
            manifest2["revoked_game_hashes"],
            serde_json::json!([revoked_game_hash])
        );
        assert_eq!(manifest2["legacy_unmappable_revocations"], 0);
        assert!(manifest2.get("revoked_receipt_hashes").is_none());
        assert!(
            !manifest2
                .to_string()
                .contains(&sha256_hex(new_key.as_bytes()))
        );
    }

    #[test]
    fn legacy_receipt_revocations_migrate_and_flag_without_exporting_secret_hash() {
        let (st, dir) = state();
        let db = st.cfg.db.clone();
        drop(st);
        let legacy_hash = sha256_hex(b"key-legacy-0123456789abcd");
        {
            let conn = Connection::open(&db).unwrap();
            conn.execute_batch(
                "DROP TABLE revocations;
                CREATE TABLE revocations(receipt_hash TEXT PRIMARY KEY,revoked_day TEXT NOT NULL)",
            )
            .unwrap();
            conn.execute(
                "INSERT INTO revocations(receipt_hash,revoked_day) VALUES(?1,?2)",
                params![legacy_hash, today_utc().1],
            )
            .unwrap();
        }
        // Real legacy SQLite schema, then migrate via export and reopen.
        let out = dir.join("legacy.ndjson");
        export(&db, &out).unwrap();
        let manifest = std::fs::read_to_string(dir.join("legacy.manifest.json")).unwrap();
        let value: serde_json::Value = serde_json::from_str(&manifest).unwrap();
        assert_eq!(value["legacy_unmappable_revocations"], 1);
        assert_eq!(value["revoked_game_hashes"], serde_json::json!([]));
        assert!(!manifest.contains(&legacy_hash));
        assert!(value.get("revoked_receipt_hashes").is_none());
        let conn = open_db(&db).unwrap();
        let found: (String, Option<String>) = conn
            .query_row("SELECT receipt_hash,game_hash FROM revocations", [], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })
            .unwrap();
        assert_eq!(found, (legacy_hash, None));
    }

    #[test]
    fn real_finished_games_all_rulesets() {
        let (st, _dir) = state();
        let casual = submission("casual-v1", shuttle(2), "draw");
        assert_eq!(post(&st, &casual, "key-casual-0123456789ab").0, 201);
        let wxf = submission("wxf-2018", shuttle(3), "draw");
        assert_eq!(post(&st, &wxf, "key-wxf-0123456789abcd").0, 201);
        let cxa = submission("cxa-2020", shuttle(3), "black");
        assert_eq!(post(&st, &cxa, "key-cxa-0123456789abcd").0, 201);
        assert_eq!(record_count(&st), 3);
    }

    #[test]
    fn replay_rejections() {
        let (st, _dir) = state();
        // Sai winner.
        let wrong = submission("casual-v1", shuttle(2), "red");
        assert_eq!(post(&st, &wrong, "key-wrong-0123456789ab").0, 422);
        // Chưa terminal.
        let open = submission("casual-v1", shuttle(1), "draw");
        assert_eq!(post(&st, &open, "key-open-0123456789abc").0, 422);
        // Illegal.
        let illegal = submission("casual-v1", vec!["a0a9".into()], "red");
        assert_eq!(post(&st, &illegal, "key-ill-0123456789abcd").0, 422);
        // Đi tiếp sau terminal.
        let mut after = shuttle(2);
        after.push("b0c2".into());
        let after = submission("casual-v1", after, "draw");
        assert_eq!(post(&st, &after, "key-after-0123456789ab").0, 422);
        // Edition lạ (ngoài allowlist tuple).
        let mut edition = submission("casual-v1", shuttle(2), "draw");
        edition.rules_edition = 99;
        assert_eq!(post(&st, &edition, "key-ed-0123456789abcde").0, 403);
        // Build ngoài allowlist.
        let mut build = submission("casual-v1", shuttle(2), "draw");
        build.client_build.head = "f".repeat(40);
        assert_eq!(post(&st, &build, "key-build-0123456789ab").0, 403);
        assert_eq!(record_count(&st), 0);
    }

    #[test]
    fn structure_rejections() {
        let (st, _dir) = state();
        let good = serde_json::to_string(&submission("casual-v1", shuttle(2), "draw")).unwrap();
        let raw = |body: String| {
            let req = Request {
                method: "POST".into(),
                path: "/api/v1/submissions".into(),
                origin: Some(st.cfg.origin.clone()),
                content_type: Some("application/json".into()),
                content_encoding: None,
                idempotency_key: Some("key-raw-0123456789abcd".into()),
                body: body.into_bytes(),
                peer_loopback: false,
            };
            handle(&st, &req).0
        };
        // Unknown key.
        assert_eq!(raw(good.replacen('{', "{\"extra\":1,", 1)), 400);
        // Duplicate key.
        assert_eq!(
            raw(good.replacen('{', "{\"schema\":\"dt-public-game-v1\",", 1)),
            400
        );
        // Payload dài quá 512 ply.
        let long = submission("casual-v1", vec!["b0c2".to_string(); 513], "draw");
        assert_eq!(post(&st, &long, "key-long-0123456789abc").0, 400);
        // Origin sai.
        let mut req = Request {
            method: "POST".into(),
            path: "/api/v1/submissions".into(),
            origin: Some("https://evil.example".into()),
            content_type: Some("application/json".into()),
            content_encoding: None,
            idempotency_key: Some("key-org-0123456789abcd".into()),
            body: good.into_bytes(),
            peer_loopback: false,
        };
        assert_eq!(handle(&st, &req).0, 403);
        req.origin = None;
        assert_eq!(handle(&st, &req).0, 403);
    }

    #[test]
    fn idempotency_and_duplicate() {
        let (st, _dir) = state();
        let sub = submission("casual-v1", shuttle(2), "draw");
        assert_eq!(post(&st, &sub, "key-one-0123456789abcd").0, 201);
        // Retry cùng khóa cùng payload: 200, không nhân đôi.
        assert_eq!(post(&st, &sub, "key-one-0123456789abcd").0, 200);
        assert_eq!(record_count(&st), 1);
        // Cùng khóa khác payload: 409.
        let mut other = sub.clone();
        other.undo_count = 3;
        assert_eq!(post(&st, &other, "key-one-0123456789abcd").0, 409);
        // Trùng ván khác khóa: 200 already_exists, không nhân đôi.
        let (code, body) = post(&st, &sub, "key-two-0123456789abcd");
        assert_eq!(code, 200);
        assert!(body.contains("already_exists"));
        assert_eq!(record_count(&st), 1);
    }

    #[test]
    fn withdraw_and_purge_and_no_pii() {
        let (st, dir) = state();
        let sub = submission("casual-v1", shuttle(2), "draw");
        assert_eq!(post(&st, &sub, "key-del-0123456789abcd").0, 201);
        // Export trước, rồi withdraw phải ghi revoke hash.
        let db = st.cfg.db.clone();
        drop(st);
        export(&db, &dir.join("out.ndjson")).unwrap();
        let ndjson = std::fs::read_to_string(dir.join("out.ndjson")).unwrap();
        assert!(!ndjson.contains("key-del"));
        let manifest = std::fs::read_to_string(dir.join("out.manifest.json")).unwrap();
        assert!(manifest.contains("ndjson_sha256"));

        let (st2, _dir2) = state();
        // Dùng lại DB cũ cho withdraw: dựng State trỏ cùng file.
        let conn = open_db(&db).unwrap();
        let st2 = State {
            cfg: Config {
                db: db.clone(),
                ..st2.cfg.clone()
            },
            db: Mutex::new(conn),
            bucket: st2.bucket,
            gate: st2.gate,
        };
        let req = Request {
            method: "POST".into(),
            path: "/api/v1/withdraw".into(),
            origin: Some(st2.cfg.origin.clone()),
            content_type: Some("application/json".into()),
            content_encoding: None,
            idempotency_key: None,
            body: br#"{"receipt":"key-del-0123456789abcd"}"#.to_vec(),
            peer_loopback: false,
        };
        assert_eq!(handle(&st2, &req).0, 200);
        assert_eq!(record_count(&st2), 0);
        let revocations: i64 = st2
            .db
            .lock()
            .unwrap()
            .query_row("SELECT COUNT(*) FROM revocations", [], |r| r.get(0))
            .unwrap();
        assert_eq!(revocations, 1);

        // Purge quá hạn: chèn record cũ 91 ngày.
        let (days, _) = today_utc();
        {
            let conn = st2.db.lock().unwrap();
            conn.execute(
                "INSERT INTO records(game_hash,payload_hash,receipt_hash,payload_json,reason,
                                     validator_version,received_day)
                 VALUES('g','p','r','{}','repetition','v',?1)",
                params![day_string(days - 91)],
            )
            .unwrap();
        }
        drop(st2);
        purge(&db).unwrap();
        let conn = open_db(&db).unwrap();
        let left: i64 = conn
            .query_row("SELECT COUNT(*) FROM records", [], |r| r.get(0))
            .unwrap();
        assert_eq!(left, 0);

        // Dump DB không chứa IP/UA/receipt thô.
        let bytes = std::fs::read(&db).unwrap();
        let text = String::from_utf8_lossy(&bytes);
        for needle in ["key-del", "User-Agent", "127.0.0.1", "Mozilla"] {
            assert!(!text.contains(needle), "DB chứa {needle}");
        }
    }

    #[test]
    fn sha256_vectors() {
        assert_eq!(
            sha256_hex(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(
            sha256_hex(&vec![b'a'; 1_000_000]),
            "cdc76e5c9914fb9281a1c7e284d73e67f1809a48a497200e046d39ccc7112cd0"
        );
    }

    #[test]
    fn day_string_known_dates() {
        assert_eq!(day_string(0), "1970-01-01");
        assert_eq!(day_string(20_454), "2026-01-01");
    }
}
