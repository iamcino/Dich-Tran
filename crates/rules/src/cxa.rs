//! Luật Trung Quốc (CXA) 2020, chương 6: điều 24–26 cùng 79 hình minh họa.
//!
//! Khác WXF, dọa chiếu hết ("sát") cũng bị cấm, đuổi được tính cả khi bắt bằng
//! phối hợp hoặc bằng chuỗi chiếu, và phải xét lời lỗ sau khi đổi quân.
//!
//! Luật viết bằng lời và ví dụ, không có thuật toán. Chỗ nào điều luật chưa đủ
//! rõ thì quy tắc ở đây rút từ hình, ghi số hình bên cạnh: `图` là hình trong
//! bài, `参` là hình tham khảo ở cuối luật.

use std::cmp::Ordering;

use crate::{
    judge::{
        Pieces, Ply, captures, cycle_pieces, home_soldier, in_check, legal, piece_at, play,
        recaptures,
    },
    movegen::pseudo_moves,
    types::{Board, Color, Move, Piece},
};

/// Số nước chiếu liên tiếp tối đa khi tìm chiếu hết.
const MATE_DEPTH: u32 = 4;
/// Số nước chiếu liên tiếp tối đa trước khi bắt quân.
const WIN_DEPTH: u32 = 3;
/// Số lượt tối đa khi tính một cuộc đổi quân.
const EXCHANGE_DEPTH: u32 = 6;

/// Tính chất một nước đi, 24.1–24.8.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Nature {
    Check,
    /// Dọa chiếu hết.
    Kill,
    Chase {
        /// Một quân tự đủ sức đuổi, và nhằm Xe hoặc quân không gốc.
        strong: bool,
    },
    /// Nhàn, gồm cả đổi, thí, cản và bám.
    Idle,
}

pub(crate) fn nature(ply: &Ply, cycle: Pieces) -> Nature {
    let (by, victim) = (ply.mover, ply.mover.opposite());
    let moved = usize::from(ply.mv.to());
    if in_check(&ply.after, victim) {
        return Nature::Check;
    }
    // 26.1.2: Tướng chạy chiếu là nhàn.
    if piece_at(&ply.after, moved) == Piece::General && in_check(&ply.before, by) {
        return Nature::Idle;
    }
    let offer = offered(&ply.after, by, moved);
    if kills(&ply.after, by, MATE_DEPTH, offer) && !kills(&ply.before, by, MATE_DEPTH, None) {
        return Nature::Kill;
    }

    let before = threats(&ply.before, by);
    let after = threats(&ply.after, by);
    let takes = captures(&ply.after, by);
    // Nước này vừa gỡ một đòn dọa chiếu hết, nên đòn bắt cũ nay mới đi được.
    let parried = kills(&ply.before, victim, MATE_DEPTH, None)
        && !kills(&ply.after, victim, MATE_DEPTH, None);

    let (mut chases, mut strong) = (false, false);
    for &mv in &after {
        let (hunter, prey) = ends(mv);
        if is_exchange(&ply.after, by, mv) || is_traded(&ply.after, by, &takes, prey) {
            continue;
        }
        if hunter == moved {
            if before.contains(&Move::from_index(usize::from(ply.mv.from()), prey)) {
                continue;
            }
        } else if !parried && already_won(&ply.before, by, &before, prey)
            || takes_locally(&ply.before, by, hunter, prey) && !revived(ply, cycle, mv, parried)
        {
            continue;
        }
        // 26.2: chỉ còn một quân tấn công thì tiện đường đuổi Sĩ, Tượng là nhàn.
        if attackers(&ply.after, by) == 1
            && matches!(piece_at(&ply.after, prey), Piece::Advisor | Piece::Elephant)
        {
            continue;
        }
        chases = true;
        strong |= stands_alone(&ply.after, by, mv, moved);
    }

    // 24.3: bắt được quân bằng cách chiếu liên tiếp.
    if offer.is_none() {
        for prey in 0..90 {
            let known = |moves: &[Move]| moves.iter().any(|&mv| ends(mv).1 == prey);
            if is_prey(&ply.after, prey, victim)
                && !known(&after)
                && (parried || !known(&before) && !takes.iter().any(|&(mv, _)| ends(mv).1 == prey))
                && wins(&ply.after, by, by, prey, None)
                && !wins(&ply.before, by, by, prey, None)
            {
                chases = true;
                strong |= piece_at(&ply.after, prey) == Piece::Chariot
                    && wins(&ply.after, by, by, prey, Some(moved));
            }
        }
        chases =
            chases || forks(&ply.after, by, 0, WIN_DEPTH) && !forks(&ply.before, by, 0, WIN_DEPTH);
    }
    if chases {
        Nature::Chase { strong }
    } else {
        Nature::Idle
    }
}

/// Mức vi phạm của một bên trong cả vòng lặp, càng cao càng nặng.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Offence {
    None,
    /// Có nước chỉ đuổi được nhờ phối hợp hoặc nhằm quân có gốc.
    Weak,
    Strong,
    Check,
}

fn offence(cycle: &[Ply], side: Color) -> Offence {
    let moved = cycle_pieces(cycle);
    let own: Vec<&Ply> = cycle.iter().filter(|ply| ply.mover == side).collect();
    let mut level = Offence::Check;
    for (i, ply) in own.iter().enumerate() {
        // Các vòng sau thường lặp lại y nguyên vòng đầu.
        if own[..i]
            .iter()
            .any(|old| old.mv == ply.mv && old.before == ply.before)
        {
            continue;
        }
        level = level.min(match nature(ply, moved) {
            Nature::Check => Offence::Check,
            Nature::Kill | Nature::Chase { strong: true } => Offence::Strong,
            Nature::Chase { strong: false } => Offence::Weak,
            Nature::Idle => return Offence::None,
        });
    }
    level
}

/// Bên phải đổi nước, `None` khi hòa. Theo 25.1–25.3 và bảng 26.9.
pub(crate) fn offender(cycle: &[Ply]) -> Option<Color> {
    match offence(cycle, Color::Red).cmp(&offence(cycle, Color::Black)) {
        Ordering::Greater => Some(Color::Red),
        Ordering::Less => Some(Color::Black),
        Ordering::Equal => None,
    }
}

fn ends(mv: Move) -> (usize, usize) {
    (usize::from(mv.from()), usize::from(mv.to()))
}

/// Giá quân ở `square` trong đòn của bên `by`, 1.2: Xe bằng hai quân mạnh, Mã
/// bằng Pháo, Sĩ bằng Tượng. Tốt qua sông có giá tùy thế: bên tấn công mất Tốt
/// tính như mất một quân mạnh, bên bị đuổi mất Tốt chỉ tính như Sĩ.
fn price(board: &Board, square: usize, by: Color) -> i32 {
    match Piece::from_cell(board[square]) {
        None => 0,
        Some((Piece::Chariot, _)) => 200,
        Some((Piece::Horse | Piece::Cannon, _)) => 100,
        Some((Piece::Soldier, color)) if color == by => 101,
        Some(_) => 1,
    }
}

/// Lời lớn nhất `side` thu được khi đổi hết ở riêng ô `square`.
fn recapture(board: &Board, side: Color, square: usize, by: Color) -> i32 {
    recaptures(board, side, square)
        .iter()
        .map(|(_, next)| price(board, square, by) - recapture(next, side.opposite(), square, by))
        .max()
        .unwrap_or(0)
        .max(0)
}

/// Các ô mà `side` đang bắt được có lời.
fn hanging(board: &Board, side: Color, by: Color) -> Vec<usize> {
    captures(board, side)
        .iter()
        .map(|(mv, next)| (ends(*mv).1, next))
        .filter(|&(to, next)| price(board, to, by) > recapture(next, side.opposite(), to, by))
        .map(|(to, _)| to)
        .collect()
}

fn both_hanging(board: &Board, by: Color) -> [Vec<usize>; 2] {
    [Color::Red, Color::Black].map(|side| hanging(board, side, by))
}

/// Lời lớn nhất của `side` sau khi bên kia vừa bắt ở `square`: bắt lại, bắt quân
/// mới hở, hoặc thôi. Quân đã hở từ trước (`old`) không thuộc cuộc đổi này.
fn exchange(
    board: &Board,
    side: Color,
    square: usize,
    by: Color,
    old: &[Vec<usize>; 2],
    depth: u32,
) -> i32 {
    if depth == 0 {
        return 0;
    }
    let mut best = 0;
    for (mv, next) in captures(board, side) {
        let (from, to) = ends(mv);
        // Bắt lại mà bị chiếu hết thì không phải bắt lại.
        if depth == EXCHANGE_DEPTH && side != by && kills(&next, by, 3, None) {
            continue;
        }
        let weak_hunter =
            side == by && matches!(piece_at(board, from), Piece::General | Piece::Soldier);
        if to != square
            && (old[side as usize].contains(&to) || home_soldier(board, to) || weak_hunter)
        {
            continue;
        }
        let reply = exchange(&next, side.opposite(), to, by, old, depth - 1);
        best = best.max(price(board, to, by) - reply);
    }
    best
}

fn is_mated(board: &Board, color: Color) -> bool {
    in_check(board, color) && legal(board, color).is_empty()
}

fn mates_now(board: &Board, by: Color) -> bool {
    legal(board, by)
        .iter()
        .any(|(_, next)| is_mated(next, by.opposite()))
}

/// `by` đi và chiếu hết được bằng cách chiếu liên tiếp. Không tính đường bắt
/// quân ở `avoid`, là quân đang được mời đổi.
fn kills(board: &Board, by: Color, depth: u32, avoid: Option<usize>) -> bool {
    let victim = by.opposite();
    depth > 0
        && legal(board, by).iter().any(|(mv, next)| {
            in_check(next, victim)
                && avoid != Some(ends(*mv).1)
                && legal(next, victim).iter().all(|(reply, after)| {
                    kills(after, by, depth - 1, avoid.map(|sq| follow(sq, *reply)))
                })
        })
}

/// Ô mới của quân đang đứng ở `square` sau nước `mv`.
fn follow(square: usize, mv: Move) -> usize {
    let (from, to) = ends(mv);
    if square == from { to } else { square }
}

/// 24.4, 26.10: `mv` là mời đổi hai quân cùng loại, đối phương bắt trước cũng không lỗ.
fn is_exchange(board: &Board, by: Color, mv: Move) -> bool {
    let (from, to) = ends(mv);
    if board[from] != -board[to] {
        return false;
    }
    let victim = by.opposite();
    let old = both_hanging(board, by);
    // Bắt lại bằng nước chiếu mà lấy thêm được quân mạnh thì đối phương vẫn lỗ (图17).
    let wins_more = |next: &Board| {
        in_check(next, victim)
            && legal(next, victim).iter().all(|(_, after)| {
                hanging(after, by, by)
                    .iter()
                    .any(|&sq| price(after, sq, by) >= 100 && !old[by as usize].contains(&sq))
            })
    };
    recaptures(board, victim, from)
        .iter()
        .filter(|(take, _)| ends(*take).0 == to)
        .any(|(_, next)| {
            price(board, from, by) >= exchange(next, by, from, by, &old, EXCHANGE_DEPTH)
                && !mates_now(next, by)
                && !recaptures(next, by, from)
                    .iter()
                    .any(|(_, after)| wins_more(after))
        })
}

/// Quân đối phương mà quân ở `square` đang mời đổi.
fn offered(board: &Board, by: Color, square: usize) -> Option<usize> {
    captures(board, by)
        .iter()
        .find(|(mv, _)| ends(*mv).0 == square && is_exchange(board, by, *mv))
        .map(|(mv, _)| ends(*mv).1)
}

/// 26.11: quân ở `prey` có gốc và đang được mời đổi, thì các quân khác cùng nhằm
/// vào nó không tính là đuổi, trừ khi một quân không phải Xe tự bắt có lời.
fn is_traded(board: &Board, by: Color, takes: &[(Move, Board)], prey: usize) -> bool {
    let victim = by.opposite();
    let on_prey = || takes.iter().filter(|(mv, _)| ends(*mv).1 == prey);
    on_prey().any(|(mv, next)| {
        is_exchange(board, by, *mv)
            && !recaptures(next, victim, prey).is_empty()
            && !on_prey().any(|(other, after)| {
                other != mv
                    && piece_at(board, ends(*other).0) != Piece::Chariot
                    && price(board, prey, by) > recapture(after, victim, prey, by)
            })
    })
}

/// Các nước bắt có lời ngay, 24.3. Tướng và Tốt được đuổi (26.1), và được đuổi
/// Tốt chưa qua sông.
fn threats(board: &Board, by: Color) -> Vec<Move> {
    let victim = by.opposite();
    captures(board, by)
        .into_iter()
        .filter(|(mv, next)| {
            let (hunter, prey) = ends(*mv);
            if matches!(piece_at(board, hunter), Piece::General | Piece::Soldier)
                || home_soldier(board, prey)
            {
                return false;
            }
            let value = price(board, prey, by);
            let old = both_hanging(board, by);
            let gain = value - exchange(next, victim, prey, by, &old, EXCHANGE_DEPTH);
            // Bắt tại chỗ đã lời thì cả cuộc đổi chỉ cần không lỗ. Tốt được
            // châm chước thêm vì giá thật của nó cao hơn mức 1 (图22, 参46).
            let slack = if piece_at(board, prey) == Piece::Soldier {
                99
            } else {
                0
            };
            let wins_locally = value > recapture(next, victim, prey, by);
            (gain > 0 || wins_locally && gain + slack >= 0)
                && !mates_now(next, victim)
                && !is_countered(board, next, by, gain.max(1))
        })
        .map(|(mv, _)| mv)
        .collect()
}

/// Bắt xong thì đối phương chiếu liên tiếp để lấy lại quân đáng giá ít nhất bằng
/// `gain`, điều mà trước đó chưa làm được (参34).
fn is_countered(board: &Board, next: &Board, by: Color, gain: i32) -> bool {
    let victim = by.opposite();
    let takes = captures(next, victim);
    (0..90).any(|sq| {
        matches!(Piece::from_cell(next[sq]), Some((piece, color)) if color == by && piece != Piece::General)
            && price(next, sq, by) >= gain
            && !takes.iter().any(|&(mv, _)| ends(mv).1 == sq)
            && wins(next, victim, by, sq, None)
            && !wins(board, victim, by, sq, None)
    })
}

/// `side` chiếu liên tiếp rồi bắt được quân ở `prey` có lời. Nếu có `with` thì
/// nước bắt phải do quân đang ở ô đó thực hiện.
fn wins(board: &Board, side: Color, by: Color, prey: usize, with: Option<usize>) -> bool {
    let line = Line {
        prey,
        with,
        balance: 0,
        depth: WIN_DEPTH,
    };
    wins_from(board, side, by, line)
}

#[derive(Clone, Copy)]
struct Line {
    prey: usize,
    with: Option<usize>,
    /// Lời đã thu trên đường chiếu.
    balance: i32,
    depth: u32,
}

fn wins_from(board: &Board, side: Color, by: Color, line: Line) -> bool {
    let other = side.opposite();
    let first = line.depth == WIN_DEPTH;
    legal(board, side).iter().any(|&(mv, ref next)| {
        let (from, to) = ends(mv);
        let balance = line.balance + price(board, to, by);
        if to == line.prey {
            // Bắt thẳng đã được xét ở `threats`.
            if first || line.with.is_some_and(|sq| sq != from) {
                return false;
            }
            // Đối phương đang bắt được gì để bù lại (参2, 参28).
            let back = hanging(next, other, by)
                .into_iter()
                .map(|sq| match piece_at(next, sq) {
                    Piece::Soldier => 1,
                    _ => price(next, sq, by),
                })
                .max()
                .unwrap_or(0);
            return balance > recapture(next, other, to, by)
                && balance >= back.min(100)
                && !mates_now(next, other);
        }
        if line.depth == 0 || !in_check(next, other) || first && is_exchange(board, side, mv) {
            return false;
        }
        legal(next, other).iter().all(|&(reply, ref after)| {
            let lost = ends(reply).1;
            let with = line.with.map(|sq| follow(sq, mv));
            with != Some(lost)
                && wins_from(
                    after,
                    side,
                    by,
                    Line {
                        prey: follow(line.prey, reply),
                        with,
                        balance: balance - price(next, lost, by),
                        depth: line.depth - 1,
                    },
                )
        })
    })
}

/// `by` chiếu liên tiếp và chắc chắn bắt được một quân mạnh, quân nào tùy đối
/// phương chọn cách đỡ (参12).
fn forks(board: &Board, by: Color, balance: i32, depth: u32) -> bool {
    let victim = by.opposite();
    legal(board, by).iter().any(|&(mv, ref next)| {
        let to = ends(mv).1;
        let got = price(board, to, by);
        if depth < WIN_DEPTH
            && got >= 100
            && balance + got > recapture(next, victim, to, by)
            && !mates_now(next, victim)
        {
            return true;
        }
        depth > 0
            && in_check(next, victim)
            && !(depth == WIN_DEPTH && is_exchange(board, by, mv))
            && legal(next, victim).iter().all(|&(reply, ref after)| {
                let lost = price(next, ends(reply).1, by);
                forks(after, by, balance + got - lost, depth - 1)
            })
    })
}

fn is_prey(board: &Board, square: usize, victim: Color) -> bool {
    matches!(Piece::from_cell(board[square]), Some((piece, color)) if color == victim && piece != Piece::General)
        && !home_soldier(board, square)
}

/// Quân ở `from` với tới ô `to`, không xét Tướng mình có bị hở không.
fn reaches(board: &Board, by: Color, from: usize, to: usize) -> bool {
    let mut found = false;
    pseudo_moves(board, by, |mv| found |= ends(mv) == (from, to));
    found
}

/// Như [`reaches`], và bắt ở đó có lời tại chỗ.
fn takes_locally(board: &Board, by: Color, from: usize, to: usize) -> bool {
    let mv = Move::from_index(from, to);
    reaches(board, by, from, to)
        && price(board, to, by) > recapture(&play(board, mv), by.opposite(), to, by)
}

/// Một nước trong `before` vốn đã bắt được quân ở `prey` có lời.
fn already_won(board: &Board, by: Color, before: &[Move], prey: usize) -> bool {
    before
        .iter()
        .filter(|mv| ends(**mv).1 == prey)
        .any(|&mv| price(board, prey, by) > best_gain(&play(board, mv), by.opposite(), by, 5))
}

/// Lời lớn nhất của `side` khi được bắt ở mọi nơi.
fn best_gain(board: &Board, side: Color, by: Color, depth: u32) -> i32 {
    if depth == 0 {
        return 0;
    }
    captures(board, side)
        .iter()
        .map(|(mv, next)| {
            price(board, ends(*mv).1, by) - best_gain(next, side.opposite(), by, depth - 1)
        })
        .max()
        .unwrap_or(0)
        .max(0)
}

/// Quân săn và quân bị săn đều không vừa đi, tầm bắt đã có từ trước. Đòn bắt
/// này có phải nhờ nước vừa đi mới thành thật không?
fn revived(ply: &Ply, cycle: Pieces, mv: Move, parried: bool) -> bool {
    let (by, victim) = (ply.mover, ply.mover.opposite());
    let (from, moved) = ends(ply.mv);
    let prey = ends(mv).1;
    // Bàn khi nhấc quân vừa đi ra. Tướng thì không nhấc được.
    let without = (piece_at(&ply.after, moved) != Piece::General).then(|| {
        let mut board = ply.after;
        board[moved] = 0;
        board
    });
    if without.is_some_and(|board| !in_check(&board, by) && !threats(&board, by).contains(&mv)) {
        return true;
    }
    if in_check(&ply.before, by) {
        return false;
    }
    if cycle & (ply.piece(mv.to()) | ply.piece(mv.from())) != 0 {
        return true;
    }
    // Trước đó bắt thì bị chiếu hết, hoặc mất quân vừa chạy.
    let early = play(&ply.before, mv);
    if parried
        || kills(&early, victim, MATE_DEPTH, None)
        || hanging(&early, victim, by).contains(&from)
            && !hanging(&ply.before, victim, by).contains(&from)
    {
        return true;
    }
    // Nước vừa đi chặn đường chạy của quân bị săn (参49, 参50).
    without.is_some_and(|board| !escapes(&ply.after, by, prey) && escapes(&board, by, prey))
}

/// Quân ở `prey` đang bị `by` săn có chạy được mà không mất gì thêm không.
fn escapes(board: &Board, by: Color, prey: usize) -> bool {
    let old = hanging(board, by, by);
    legal(board, by.opposite())
        .iter()
        .filter(|(mv, _)| ends(*mv).0 == prey)
        .any(|&(mv, ref next)| {
            let to = ends(mv).1;
            let line = Line {
                prey: to,
                with: None,
                balance: 0,
                depth: 1,
            };
            !kills(next, by, 2, None)
                && !wins_from(next, by, by, line)
                && !hanging(next, by, by)
                    .iter()
                    .any(|&sq| sq == to || !old.contains(&sq) && price(next, sq, by) >= 100)
        })
}

/// Số quân tấn công của một bên: Xe, Mã, Pháo và Tốt qua sông.
fn attackers(board: &Board, color: Color) -> usize {
    (0..90)
        .filter(|&sq| {
            !home_soldier(board, sq)
                && matches!(
                    Piece::from_cell(board[sq]),
                    Some((Piece::Chariot | Piece::Horse | Piece::Cannon | Piece::Soldier, c)) if c == color
                )
        })
        .count()
}

/// Đòn đuổi `mv` nhằm Xe hoặc quân không gốc, và do một quân tự làm được: nhấc
/// bất kỳ quân nào khác của mình ra thì vẫn bắt được.
fn stands_alone(board: &Board, by: Color, mv: Move, moved: usize) -> bool {
    let (hunter, prey) = ends(mv);
    let victim = by.opposite();
    let next = play(board, mv);
    let rootless = recaptures(&next, victim, prey).is_empty();
    if piece_at(board, prey) != Piece::Chariot && !rootless {
        return false;
    }
    let guarded = (0..90).any(|sq| reaches(&next, victim, sq, prey));
    let between = |sq: usize| {
        let same_file = sq % 9 == hunter % 9 && hunter % 9 == prey % 9;
        let same_rank = sq / 9 == hunter / 9 && hunter / 9 == prey / 9;
        (same_file || same_rank) && (sq > hunter) != (sq > prey)
    };
    (0..90).filter(|&sq| sq != hunter).all(|sq| {
        let Some((piece, color)) = Piece::from_cell(board[sq]) else {
            return true;
        };
        if color != by || piece == Piece::General {
            return true;
        }
        // Ngòi pháo không tính là quân phối hợp (图21, 图25, 图26, 参35, 参36).
        let passive = matches!(piece, Piece::Advisor | Piece::Elephant | Piece::Cannon);
        if between(sq)
            && (passive || sq != moved && (piece == Piece::Soldier || reaches(board, by, sq, prey)))
        {
            return true;
        }
        let mut without = *board;
        without[sq] = 0;
        if rootless && !guarded {
            reaches(&without, by, hunter, prey)
        } else {
            takes_locally(&without, by, hunter, prey)
        }
    })
}
