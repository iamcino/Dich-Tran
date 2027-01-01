//! Ván cờ úp như một bên thấy: bàn, số quân chưa rõ, và các thế đã qua để xét lặp.
//!
//! Engine chỉ nhận kiểu này. Nó không có chỗ nào chứa danh tính quân úp mà bên đó không được biết.

use std::sync::LazyLock;

use dt_protocol::co_up::{CoUpSnapshot, Unseen};
use dt_rules::{Board, CoUpPosition, Color, Move, Piece, Position, co_up_attacked, co_up_moves};

use super::eval::Weights;
use crate::attack::{Reach, reach};

pub(super) const DARK: i8 = 8;
/// Quân vừa lật ở một nhánh chưa đáng xét từng khả năng: biết giá trung bình, không biết là quân gì.
pub(super) const BLUR: i8 = 9;
/// Số mã ô, từ `-BLUR` tới `BLUR`.
pub(super) const CODES: usize = 19;

pub(super) fn code(cell: i8) -> usize {
    (cell + BLUR) as usize
}

/// Quân đứng ở mỗi ô lúc khai cuộc cờ thường: quân úp đi theo quân gốc này.
static HOMES: LazyLock<Board> = LazyLock::new(|| *Position::initial().board());

struct Keys {
    cells: [[u64; 90]; CODES],
    /// Theo bên, loại quân và số quân chưa rõ còn lại.
    unseen: [[[u64; 6]; 6]; 2],
    turn: u64,
}

static KEYS: LazyLock<Keys> = LazyLock::new(|| {
    let mut state = 0x00c0_0075_1de5_eed5_u64;
    let mut next = || {
        state = state.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let x = (state ^ (state >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        let x = (x ^ (x >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        x ^ (x >> 31)
    };
    let mut keys = Keys {
        cells: [[0; 90]; CODES],
        unseen: [[[0; 6]; 6]; 2],
        turn: next(),
    };
    for (i, row) in keys.cells.iter_mut().enumerate() {
        if i != code(0) {
            row.iter_mut().for_each(|key| *key = next());
        }
    }
    for key in keys.unseen.iter_mut().flatten().flatten() {
        *key = next();
    }
    keys
});

/// Điều cần để hoàn tác một nước và để xét lặp.
#[derive(Clone, Copy)]
pub(super) struct Past {
    key: u64,
    parts: [u64; 2],
    pub(super) mv: Move,
    pub(super) moved: i8,
    /// Quân đứng ở ô đến sau nước này.
    pub(super) now: i8,
    pub(super) captured: i8,
    pub(super) unseen: [[u8; 6]; 2],
    generals: [u8; 2],
    quiet: u32,
    /// Số nước liền trước chỉ dời quân đã lật và không ăn, nên có thể đi ngược lại.
    slides: u32,
    score: i32,
    checks: bool,
}

/// Không so sánh được bằng `==`; dùng [`View::key`].
#[derive(Clone)]
pub struct View {
    pub(super) board: Board,
    pub(super) turn: Color,
    pub(super) unseen: [[u8; 6]; 2],
    pub(super) quiet: u32,
    generals: [u8; 2],
    slides: u32,
    /// Điểm các quân đã rõ, dương nghiêng Đỏ.
    pub(super) score: i32,
    key: u64,
    /// Khóa của riêng quân mỗi bên, Đỏ trước.
    pub(super) parts: [u64; 2],
    pub(super) past: Vec<Past>,
    weights: Weights,
}

/// Kết quả của vòng lặp, nhìn từ bên đến lượt.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Cycle {
    Draw,
    Win,
    Loss,
}

impl Default for View {
    fn default() -> Self {
        Self::initial()
    }
}

impl View {
    pub fn initial() -> Self {
        let start = CoUpPosition::initial();
        let board = *start.board();
        let find = |cell: i8| board.iter().position(|&c| c == cell).expect("có Tướng") as u8;
        let mut view = Self {
            board,
            turn: Color::Red,
            unseen: [Unseen::INITIAL.red, Unseen::INITIAL.black],
            quiet: 0,
            generals: [find(1), find(-1)],
            slides: 0,
            score: 0,
            key: 0,
            parts: [0; 2],
            past: Vec::with_capacity(256),
            weights: super::eval::WEIGHTS,
        };
        view.recount();
        view
    }

    /// Dựng từ ảnh trạng thái đã lọc cho một bên. `None` khi các nước trong ảnh không khớp nhau.
    pub fn from_snapshot(snapshot: &CoUpSnapshot) -> Option<Self> {
        let mut view = Self::initial();
        for ply in &snapshot.plies {
            let (from, to) = (ply.mv.from().index() as u8, ply.mv.to().index() as u8);
            let captured = ply.captured.filter(|c| c.was_dark).and_then(|c| c.piece);
            view.advance(Move::new(from, to)?, ply.revealed, captured)?;
        }
        (view.board[..] == snapshot.board.cells()[..]).then_some(view)
    }

    /// Cùng thế này, chấm điểm bằng bộ số khác.
    pub(super) fn weighed(&self, weights: Weights) -> Self {
        let mut view = self.clone();
        view.weights = weights;
        view.recount();
        view
    }

    fn recount(&mut self) {
        let cells = self.board.iter().enumerate();
        let keys = &*KEYS;
        self.key = cells
            .clone()
            .fold(0, |k, (sq, &c)| k ^ keys.cells[code(c)][sq]);
        self.parts = [1, -1].map(|side| {
            let own = cells.clone().filter(|&(_, &c)| c * side > 0);
            own.fold(0, |k, (sq, &c)| k ^ keys.cells[code(c)][sq])
        });
        for (side, pool) in self.unseen.iter().enumerate() {
            for (kind, &count) in pool.iter().enumerate() {
                self.key ^= keys.unseen[side][kind][usize::from(count)];
            }
        }
        if self.turn == Color::Black {
            self.key ^= keys.turn;
        }
        self.score = cells.map(|(sq, &c)| self.weights.cell(c, sq)).sum();
    }

    pub fn board(&self) -> &Board {
        &self.board
    }

    pub fn turn(&self) -> Color {
        self.turn
    }

    /// Các nước đã đi như bên này thấy: nước, quân vừa lật, và quân úp vừa bị ăn nếu bên này biết.
    pub fn story(&self) -> Vec<(Move, Option<i8>, Option<i8>)> {
        let after = self.past.iter().skip(1).map(|past| &past.unseen);
        let after = after.chain([&self.unseen]);
        let shown = |before: &[u8; 6], after: &[u8; 6], sign: i8| {
            let kind = (0..6).find(|&kind| after[kind] < before[kind])?;
            Some((kind as i8 + 2) * sign)
        };
        let seen = self.past.iter().zip(after).map(|(past, after)| {
            let sign = past.moved.signum();
            let sides = if sign > 0 { [0, 1] } else { [1, 0] };
            let [ours, theirs] = sides.map(|side: usize| (&past.unseen[side], &after[side]));
            let side = |(before, after), sign| shown(before, after, sign);
            (past.mv, side(ours, sign), side(theirs, -sign))
        });
        seen.collect()
    }

    /// Đi một nước của ván thật. `revealed` là quân vừa lật, `captured` là quân úp vừa bị ăn nếu bên
    /// này được biết. `None` khi nước không đi được hay quân không khớp số còn lại.
    pub fn advance(&mut self, mv: Move, revealed: Option<i8>, captured: Option<i8>) -> Option<()> {
        let (from, to) = (usize::from(mv.from()), usize::from(mv.to()));
        let sign = self.turn.sign();
        let source = self.board[from] * sign;
        let fits = source > 0 && self.board[to] * sign <= 0 && self.board[to].abs() != 1;
        if !fits || (source == DARK) != revealed.is_some() {
            return None;
        }
        for (piece, side) in [(revealed, sign), (captured, -sign)] {
            if let Some(piece) = piece {
                let kind = usize::try_from(piece * side - Piece::Advisor as i8).ok()?;
                let count = self.unseen[usize::from(side < 0)].get(kind)?;
                if *count == 0 {
                    return None;
                }
            }
        }
        self.make(mv, revealed.unwrap_or(0));
        if let Some(piece) = captured {
            self.draw(usize::from(piece < 0), kind(piece));
        }
        self.settle();
        Some(())
    }

    fn draw(&mut self, side: usize, kind: usize) {
        let keys = &KEYS.unseen[side][kind];
        let count = &mut self.unseen[side][kind];
        self.key ^= keys[usize::from(*count)] ^ keys[usize::from(*count) - 1];
        *count -= 1;
    }

    /// Đi một nước giả định. `shown` là quân lật ra, [`BLUR`] có dấu nếu chưa xét là quân gì, 0 nếu
    /// quân đi đã ngửa. Gọi [`View::settle`] sau khi biết nước này hợp lệ.
    pub(super) fn make(&mut self, mv: Move, shown: i8) {
        let (from, to) = (usize::from(mv.from()), usize::from(mv.to()));
        let (moved, captured) = (self.board[from], self.board[to]);
        let us = self.turn as usize;
        let now = if shown != 0 { shown } else { moved };
        self.past.push(Past {
            key: self.key,
            parts: self.parts,
            mv,
            moved,
            now,
            captured,
            unseen: self.unseen,
            generals: self.generals,
            quiet: self.quiet,
            slides: self.slides,
            score: self.score,
            checks: false,
        });
        if shown != 0 && shown.abs() != BLUR {
            self.draw(us, kind(shown));
        }
        let keys = &*KEYS;
        self.key ^= keys.cells[code(moved)][from]
            ^ keys.cells[code(captured)][to]
            ^ keys.cells[code(now)][to]
            ^ keys.turn;
        self.parts[us] ^= keys.cells[code(moved)][from] ^ keys.cells[code(now)][to];
        if captured != 0 {
            self.parts[1 - us] ^= keys.cells[code(captured)][to];
        }
        self.score += self.weights.cell(now, to)
            - self.weights.cell(moved, from)
            - self.weights.cell(captured, to);
        self.board[to] = now;
        self.board[from] = 0;
        if moved.abs() == 1 {
            self.generals[us] = to as u8;
        }
        self.quiet = if captured != 0 { 0 } else { self.quiet + 1 };
        self.slides = if captured != 0 || shown != 0 {
            0
        } else {
            self.slides + 1
        };
        self.turn = self.turn.opposite();
    }

    /// Ghi lại nước vừa đi có chiếu không, rồi trả điều đó.
    pub(super) fn settle(&mut self) -> bool {
        let checks = self.in_check();
        self.past.last_mut().expect("vừa đi một nước").checks = checks;
        checks
    }

    pub(super) fn unmake(&mut self) {
        let past = self.past.pop().expect("có nước để hoàn tác");
        self.board[usize::from(past.mv.from())] = past.moved;
        self.board[usize::from(past.mv.to())] = past.captured;
        self.turn = self.turn.opposite();
        self.key = past.key;
        self.parts = past.parts;
        self.unseen = past.unseen;
        self.generals = past.generals;
        self.quiet = past.quiet;
        self.slides = past.slides;
        self.score = past.score;
    }

    /// Nhường lượt. Hoàn tác bằng [`View::unpass`].
    pub(super) fn pass(&mut self) -> u32 {
        self.turn = self.turn.opposite();
        self.key ^= KEYS.turn;
        std::mem::take(&mut self.slides)
    }

    pub(super) fn unpass(&mut self, slides: u32) {
        self.turn = self.turn.opposite();
        self.key ^= KEYS.turn;
        self.slides = slides;
    }

    pub fn in_check(&self) -> bool {
        self.attacked(self.turn)
    }

    fn attacked(&self, color: Color) -> bool {
        co_up_attacked(
            &self.board,
            usize::from(self.generals[color as usize]),
            color,
        )
    }

    /// Bên vừa đi có để Tướng mình bị chiếu không.
    pub(super) fn exposed(&self) -> bool {
        self.attacked(self.turn.opposite())
    }

    /// Nước đúng cách đi, chưa loại nước để Tướng bị chiếu.
    pub(super) fn moves(&self, mut emit: impl FnMut(Move)) {
        co_up_moves(&self.board, self.turn, &mut emit);
    }

    pub fn legal_moves(&self) -> Vec<Move> {
        let mut moves = Vec::with_capacity(64);
        self.moves(|mv| moves.push(mv));
        let mut view = self.clone();
        moves.retain(|&mv| {
            let shown = if view.flips(mv) {
                BLUR * view.turn.sign()
            } else {
                0
            };
            view.make(mv, shown);
            let safe = !view.exposed();
            view.unmake();
            safe
        });
        moves
    }

    /// Nước này có lật quân đi không.
    pub(super) fn flips(&self, mv: Move) -> bool {
        self.board[usize::from(mv.from())].abs() == DARK
    }

    /// Nước này có ăn một quân chưa lật không.
    pub(super) fn takes_dark(&self, mv: Move) -> bool {
        self.board[usize::from(mv.to())].abs() == DARK
    }

    /// Số quân chưa lật trên bàn.
    pub(super) fn dark_left(&self) -> usize {
        self.board.iter().filter(|cell| cell.abs() == DARK).count()
    }

    /// Số lượt đã đi.
    pub fn plies(&self) -> usize {
        self.past.len()
    }

    /// Khóa của thế, gồm cả số quân chưa rõ. Gần giới hạn hòa thì số nước không ăn cũng tính.
    pub(super) fn key(&self) -> u64 {
        match self.quiet {
            100.. => self.key ^ u64::from(self.quiet).wrapping_mul(0x9e37_79b9_7f4a_7c15),
            _ => self.key,
        }
    }

    /// Khóa của thế sau `ply` lượt, không kể bên đến lượt.
    pub(super) fn still_key(&self, ply: usize) -> u64 {
        let (key, black) = match self.past.get(ply) {
            Some(past) => (past.key, past.moved < 0),
            None => (self.key, self.turn == Color::Black),
        };
        if black { key ^ KEYS.turn } else { key }
    }

    /// Thế này đã có trong vòng đi lại hiện tại thì ai được lợi khi cứ đi mãi.
    pub(super) fn cycle(&self) -> Option<Cycle> {
        let now = self.past.len();
        let first = (4..=self.slides as usize)
            .step_by(2)
            .map(|back| now - back)
            .find(|&i| self.past[i].key == self.key)?;
        // Nước đầu vòng là của bên đang đến lượt.
        let always = |side: usize| {
            self.past[first + side..]
                .iter()
                .step_by(2)
                .all(|p| p.checks)
        };
        Some(match (always(0), always(1)) {
            (true, false) => Cycle::Loss,
            (false, true) => Cycle::Win,
            _ => Cycle::Draw,
        })
    }

    /// Giá trung bình của quân chưa rõ bên Đỏ hay Đen.
    pub(super) fn mean(&self, red: bool) -> i32 {
        self.weights.mean(&self.unseen[usize::from(!red)])
    }

    /// Ô đến của nước này có được quân khác của đối phương giữ không, xét trên bàn trước khi đi.
    pub(super) fn guarded(&self, mv: Move) -> bool {
        // Đặt một Tướng giả vào ô đó rồi hỏi nó có bị chiếu không: quân đã lật nào ăn được ô đó thì
        // giữ được nó. Quân úp không có trong mã xét chiếu nên bị bỏ sót.
        let mut board = self.board;
        let to = usize::from(mv.to());
        board[usize::from(mv.from())] = 0;
        board[to] = self.turn.sign();
        co_up_attacked(&board, to, self.turn)
    }

    /// Các ô mà quân của bên đến lượt đặt vào thì bị bắt lỗ: có quân rẻ hơn ngó tới, hoặc có quân
    /// ngó tới mà không quân nào của mình giữ.
    pub(super) fn risks(&self) -> Risks {
        // Quân úp đi như quân gốc của ô nó đứng.
        let mut roles = self.board;
        let (mut all, mut dark, mut shown) = (0u128, [0u128; 2], [0u128; 2]);
        for (sq, &cell) in self.board.iter().enumerate() {
            if cell == 0 {
                continue;
            }
            let side = usize::from(cell < 0);
            all |= 1 << sq;
            if cell.abs() == DARK {
                roles[sq] = HOMES[sq];
                dark[side] |= 1 << sq;
            } else if cell.abs() != BLUR {
                shown[side] |= 1 << sq;
            }
        }
        let union = |by: Reach| by.iter().fold(0, |a, b| a | b);
        let us = usize::from(self.turn == Color::Black);
        let (ours, theirs) = (self.turn.sign(), -self.turn.sign());
        let held = union(reach::<true>(&roles, shown[us], all, ours))
            | union(reach::<false>(&roles, dark[us], all, ours));
        let [soldier, minor, middle, chariot, general] =
            reach::<true>(&roles, shown[1 - us], all, theirs);
        let dark = union(reach::<false>(&roles, dark[1 - us], all, theirs));
        let any = soldier | minor | middle | chariot | general | dark;
        let open = any & !held;
        Risks([
            open,
            open | soldier,
            open | soldier | minor,
            open | soldier | minor | dark,
            open | soldier | minor | dark | middle,
        ])
    }

    /// Chỉ còn hai Tướng.
    pub(super) fn bare(&self) -> bool {
        self.board.iter().all(|cell| cell.abs() <= 1)
    }

    /// Điểm tĩnh nhìn từ bên đến lượt.
    pub fn evaluate(&self) -> i32 {
        self.weights.evaluate(self)
    }
}

/// Các ô mà quân đặt ở đó bị bắt lỗ, theo bậc giá của quân: Tốt, Sĩ Tượng, quân úp, Mã Pháo, Xe.
pub(super) struct Risks([u128; 5]);

impl Risks {
    /// Quân `piece` đứng ở `sq` thì có bị bắt lỗ không.
    pub(super) fn holds(&self, piece: i8, sq: usize) -> bool {
        self.0[grade(piece)] >> sq & 1 != 0
    }
}

fn grade(piece: i8) -> usize {
    match piece.abs() {
        7 => 0,
        2 | 3 => 1,
        DARK | BLUR => 2,
        4 | 6 => 3,
        _ => 4,
    }
}

/// Loại quân theo thứ tự Sĩ, Tượng, Mã, Xe, Pháo, Tốt.
fn kind(piece: i8) -> usize {
    usize::from(piece.unsigned_abs()) - Piece::Advisor as usize
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::learn::random;

    #[test]
    fn risks_agree_with_the_moves_of_the_other_side() {
        let (mut risky, mut safe) = (0, 0);
        for seed in 0..40 {
            let mut below = random(seed + 77);
            let mut view = View::initial();
            for _ in 0..120 {
                let moves = view.legal_moves();
                if moves.is_empty() {
                    break;
                }
                let mv = moves[below(moves.len())];
                let shown = view.flips(mv).then(|| {
                    let pool = view.unseen[view.turn as usize];
                    let kinds: Vec<usize> = (0..6).filter(|&kind| pool[kind] > 0).collect();
                    (kinds[below(kinds.len())] as i8 + 2) * view.turn.sign()
                });
                view.advance(mv, shown, None).expect("nước hợp lệ");
                let risks = view.risks();
                let slides = view.pass();
                let mut cheapest = [usize::MAX; 90];
                view.moves(|mv| {
                    let piece = view.board[usize::from(mv.from())];
                    let rank = if piece.abs() == 1 { 5 } else { grade(piece) };
                    let to = usize::from(mv.to());
                    cheapest[to] = cheapest[to].min(rank);
                });
                view.unpass(slides);
                for (sq, &cell) in view.board.iter().enumerate() {
                    if cell * view.turn.sign() <= 0 || cell.abs() == 1 {
                        continue;
                    }
                    let by = cheapest[sq];
                    if by < grade(cell) {
                        assert!(risks.holds(cell, sq), "{sq} bị quân rẻ hơn ngó tới");
                        risky += 1;
                    } else if by == usize::MAX {
                        assert!(!risks.holds(cell, sq), "{sq} không ai ngó tới");
                        safe += 1;
                    }
                }
            }
        }
        assert!(risky > 500 && safe > 5_000, "{risky} {safe}");
    }
}
