//! Ván tự đấu và các thế rút ra để học.

use std::sync::Arc;

use dt_protocol::Snapshot;
use dt_rules::{Color, Move, Position, Terms, Winner};

use crate::{
    CancelToken, Finish, Limits, Net, Options, Report, Searcher, evaluate, mate_distance,
    puzzle::{Packed, sha256_hex},
    service::position,
};

/// Ván dài hơn số lượt này thì tính hòa.
pub(crate) const LONGEST: usize = 240;
/// Một bên hơn chừng này trong `SURE_PLIES` lượt liền thì tính là thắng, khỏi đánh hết.
const SURE: i32 = 1_800;
const SURE_PLIES: i32 = 6;

/// Một thế đã học được: bàn cờ, điểm tìm được và kết quả cuối ván, đều nhìn từ bên đến lượt.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sample {
    pub board: [i8; 90],
    pub red_to_move: bool,
    pub score: i16,
    /// 2 là thắng, 1 là hòa, 0 là thua, [`Self::STOPPED`] là ván bị dừng nên không có kết quả.
    pub result: u8,
}

impl Sample {
    pub const BYTES: usize = 49;
    /// Ván đi tới [`LONGEST`] lượt mà chưa xong. Đó không phải là hòa, nên chỉ học theo điểm.
    pub const STOPPED: u8 = 3;

    /// 45 byte bàn cờ, mỗi ô bốn bit, rồi lượt, điểm, kết quả.
    pub fn to_bytes(&self) -> [u8; Self::BYTES] {
        let mut bytes = [0; Self::BYTES];
        for (byte, pair) in bytes.iter_mut().zip(self.board.chunks_exact(2)) {
            *byte = ((pair[0] + 7) as u8) << 4 | (pair[1] + 7) as u8;
        }
        bytes[45] = u8::from(self.red_to_move);
        bytes[46..48].copy_from_slice(&self.score.to_le_bytes());
        bytes[48] = self.result;
        bytes
    }

    /// `None` khi dữ liệu hỏng.
    pub fn from_bytes(bytes: &[u8; Self::BYTES]) -> Option<Self> {
        let mut board = [0; 90];
        for (pair, &byte) in board.chunks_exact_mut(2).zip(bytes) {
            pair[0] = (byte >> 4) as i8 - 7;
            pair[1] = (byte & 15) as i8 - 7;
        }
        let good =
            board.iter().all(|&cell| cell <= 7) && bytes[45] <= 1 && bytes[48] <= Self::STOPPED;
        good.then(|| Self {
            board,
            red_to_move: bytes[45] == 1,
            score: i16::from_le_bytes([bytes[46], bytes[47]]),
            result: bytes[48],
        })
    }
}

/// Số ngẫu nhiên nhỏ hơn `n`, lặp lại được theo `seed`.
pub fn random(seed: u64) -> impl FnMut(usize) -> usize {
    let mut state = seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1;
    move |n| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        (state % n as u64) as usize
    }
}

/// `plies` lượt ngẫu nhiên mà không bên nào mất quân trắng.
pub fn opening(seed: u64, plies: usize, terms: Terms) -> Position {
    let mut below = random(seed);
    let mut judge = Searcher::new(1 << 20);
    loop {
        let mut pos = Position::initial();
        for _ in 0..plies {
            let moves = pos.legal_moves();
            if moves.is_empty() {
                break;
            }
            pos.make(moves[below(moves.len())]);
        }
        let limits = Limits {
            depth: 3,
            ..Limits::default()
        };
        let cancel = CancelToken::default();
        let finish = judge.search(&pos, terms, limits, Options::FIRST, &cancel, |_| {});
        // Thế đã hết cờ thì không có nước nào, nên cũng bị bỏ ở đây.
        if let Finish::Best { report, .. } = finish
            && report.value.abs() < 80
            && evaluate(&pos).abs() < 80
        {
            return pos;
        }
    }
}

/// Thế cờ trong sách, mỗi dòng một FEN. Nguồn ở `puzzles/README.md`. Engine chỉ thấy thế cờ,
/// không có lời giải, và phải tự tìm.
const BOOK: &str = include_str!("../../puzzles/book.txt");
/// Thế engine từng tự đấu ra, kèm bằng chứng. Ở đây chỉ đọc bàn cờ, không đọc cây thắng.
const MINED: &str = include_str!("../../puzzles/self-play.txt");
/// Cứ chừng này ván thì một ván bắt đầu từ thế trong sách.
const BOOK_EVERY: u64 = 5;

/// Thế bắt đầu của ván tự đấu `seed`: khai cuộc ngẫu nhiên, hoặc một thế cờ có sẵn. Lần đầu gặp
/// thì đúng thế đó, các lần sau đi lệch một hai lượt để không lặp lại ván cũ.
pub fn start(seed: u64, terms: Terms) -> Position {
    if !seed.is_multiple_of(BOOK_EVERY) {
        return opening(seed, 6 + (seed % 7) as usize, terms);
    }
    let turn = seed / BOOK_EVERY;
    let mined = MINED
        .lines()
        .filter_map(|line| Some(Packed::parse(line)?.board));
    let boards = BOOK.lines().filter_map(|fen| fen.split(' ').next());
    let boards: Vec<&str> = boards.chain(mined).collect();
    let count = boards.len() as u64;
    let fen = format!("{} w - - 0 1", boards[(turn % count) as usize]);
    let mut pos = Position::from_fen(&fen).expect("tệp luôn đúng");
    let mut below = random(seed);
    for _ in 0..turn / count % 3 {
        let moves = pos.legal_moves();
        if !moves.is_empty() {
            pos.make(moves[below(moves.len())]);
        }
    }
    pos
}

/// Một ván đã xong giữa hai bên bất kỳ: người với người, người với máy, hay máy với máy.
#[derive(Clone, Debug)]
pub struct Played {
    end: Position,
    /// Không có khi ván dừng vì điều ngoài bàn cờ, như hết giờ.
    winner: Option<Winner>,
}

impl Played {
    /// `None` khi ván chưa xong, không đọc được, hoặc chưa đi nước nào.
    pub fn new(state: &Snapshot) -> Option<Self> {
        let winner = match state.winner? {
            dt_protocol::Winner::Red => Winner::Red,
            dt_protocol::Winner::Black => Winner::Black,
            dt_protocol::Winner::Draw => Winner::Draw,
        };
        let on_board = state.reason.as_deref() != Some("timeout");
        Some(Self {
            end: position(state).ok().filter(|end| end.ply() > 0)?,
            winner: on_board.then_some(winner),
        })
    }

    /// Mã theo nội dung ván, không mang tên hay mã của ai.
    pub(crate) fn id(&self) -> String {
        let moves: Vec<_> = self.end.moves().map(|mv| [mv.from(), mv.to()]).collect();
        let text = format!("{} {moves:?} {:?}", self.end.fen(), self.winner);
        sha256_hex(text.as_bytes())[..32].to_owned()
    }

    /// Mọi thế trước mỗi nước, từ thế gốc.
    fn positions(&self) -> Vec<Position> {
        let mut pos = self.end.clone();
        let mut all = Vec::new();
        while pos.unmake().is_some() {
            all.push(pos.clone());
        }
        all.reverse();
        all
    }

    /// Các thế để học: engine tự chấm từng thế, kết quả lấy từ ván thật.
    ///
    /// Điểm chỉ dựa trên bàn cờ, nên lịch sử ván và bộ luật của ván không ảnh hưởng.
    pub(crate) fn samples(
        &self,
        net: Option<&Arc<Net>>,
        nodes: u64,
        terms: Terms,
        cancel: &CancelToken,
    ) -> Vec<Sample> {
        let mut searcher = Searcher::maybe_with_net(4 << 20, net);
        let mut samples = Vec::new();
        for pos in self.positions() {
            let Some(pos) = fresh(&pos) else { continue };
            let Some((mv, report)) = think(&mut searcher, &pos, nodes, terms, cancel) else {
                continue;
            };
            let Some(sample) = quiet(&pos, mv, &report) else {
                continue;
            };
            let result = match self.winner {
                Some(winner) => result(winner, pos.turn()),
                None if sample.score > 300 => 2,
                None if sample.score < -300 => 0,
                None => 1,
            };
            samples.push(Sample { result, ..sample });
        }
        samples
    }
}

/// Cùng bàn cờ, không có lịch sử.
fn fresh(pos: &Position) -> Option<Position> {
    Position::from_board(*pos.board(), pos.turn()).ok()
}

/// Thế bắt đầu của ván tự đấu `seed` khi có ván thật để học: cứ năm ván thì một ván đi tiếp từ
/// giữa một ván thật, để engine gặp đúng những thế người chơi hay gặp.
pub(crate) fn start_among(seed: u64, played: &[Played], terms: Terms) -> Position {
    if seed % BOOK_EVERY == 1 && !played.is_empty() {
        let mut below = random(seed);
        let mut pos = played[below(played.len())].end.clone();
        for _ in 0..=below(pos.ply()) {
            pos.unmake();
        }
        if let Some(pos) = fresh(&pos) {
            return pos;
        }
    }
    start(seed, terms)
}

fn think(
    searcher: &mut Searcher,
    pos: &Position,
    nodes: u64,
    terms: Terms,
    cancel: &CancelToken,
) -> Option<(Move, Report)> {
    let limits = Limits {
        nodes,
        ..Limits::default()
    };
    match searcher.search(pos, terms, limits, Options::default(), cancel, |_| {}) {
        Finish::Best { mv, report } => Some((mv, report)),
        _ => None,
    }
}

/// Chỉ thế yên tĩnh mới đáng học: đang chiếu hay sắp bắt quân thì điểm tĩnh không nói lên gì.
fn quiet(pos: &Position, mv: Move, report: &Report) -> Option<Sample> {
    let calm = pos.board()[usize::from(mv.to())] == 0 && !pos.in_check();
    (calm && mate_distance(report.value).is_none() && report.depth >= 2).then(|| Sample {
        board: *pos.board(),
        red_to_move: pos.turn() == Color::Red,
        score: report.value.clamp(-3_000, 3_000) as i16,
        result: 1,
    })
}

fn result(winner: Winner, turn: Color) -> u8 {
    match (winner, turn) {
        (Winner::Draw, _) => 1,
        (Winner::Red, Color::Red) | (Winner::Black, Color::Black) => 2,
        _ => 0,
    }
}

/// Một ván tự đấu từ `pos`. Trống khi bị hủy, vì chưa biết kết quả.
pub fn self_play(
    net: Option<&Arc<Net>>,
    mut pos: Position,
    nodes: u64,
    terms: Terms,
    cancel: &CancelToken,
) -> Vec<Sample> {
    let mut searcher = Searcher::maybe_with_net(4 << 20, net);
    let mut kept: Vec<(Sample, Color)> = Vec::new();
    let mut sure = 0;
    let winner = loop {
        if let Some(end) = pos.outcome_under(terms) {
            break Some(end.winner);
        }
        if pos.ply() >= LONGEST {
            break None;
        }
        let Some((mv, report)) = think(&mut searcher, &pos, nodes, terms, cancel) else {
            return Vec::new();
        };
        let turn = pos.turn();
        let ahead = report.value * i32::from(turn.sign());
        sure = match ahead {
            SURE.. => sure.max(0) + 1,
            _ if ahead <= -SURE => sure.min(0) - 1,
            _ => 0,
        };
        if sure >= SURE_PLIES {
            break Some(Winner::Red);
        }
        if sure <= -SURE_PLIES {
            break Some(Winner::Black);
        }
        if let Some(sample) = quiet(&pos, mv, &report) {
            kept.push((sample, turn));
        }
        pos.make(mv);
    };
    kept.into_iter()
        .map(|(sample, turn)| Sample {
            result: winner.map_or(Sample::STOPPED, |winner| result(winner, turn)),
            ..sample
        })
        .collect()
}
