//! Luật WXF 2018, điều 19 và 20 cùng 110 hình minh họa.
//!
//! Dọa chiếu hết, đòi đổi, cản và thí đều được phép dai, nên chỉ cần phân biệt
//! chiếu, đuổi và các nước còn lại.

use std::cmp::Ordering;

use crate::{
    judge::{
        Pieces, Ply, captures, home_soldier, in_check, is_pinned, piece_at, plays, recaptures,
    },
    types::{Board, Color, Move, Piece},
};

/// Tính chất một nước đi.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Nature {
    Check,
    Chase {
        /// Quân bị đuổi.
        prey: Pieces,
        /// Quân chỉ bị đuổi bởi một quân đang bị ghim và không phải quân vừa đi.
        /// Hình 39–41 và 105: kiểu đuổi này nhẹ hơn đuổi thường.
        by_pinned: Pieces,
    },
    Idle,
}

pub(crate) fn nature(ply: &Ply) -> Nature {
    if in_check(&ply.after, ply.mover.opposite()) {
        return Nature::Check;
    }
    let before = threats(&ply.before, ply.mover);
    let (mut prey, mut by_pinned) = (0, 0);
    for mv in threats(&ply.after, ply.mover) {
        let hunter = usize::from(mv.from());
        // Đe dọa đã có sẵn từ trước không do nước này tạo ra (hình 106).
        let known =
            |old: &Move| usize::from(old.from()) == ply.origin(hunter) && old.to() == mv.to();
        if before.iter().any(known) {
            continue;
        }
        let piece = ply.piece(mv.to());
        if hunter != usize::from(ply.mv.to()) && is_pinned(&ply.after, ply.mover, hunter) {
            by_pinned |= piece;
        } else {
            prey |= piece;
        }
    }
    if prey | by_pinned == 0 {
        Nature::Idle
    } else {
        Nature::Chase { prey, by_pinned }
    }
}

/// Các nước bắt mà luật coi là đuổi.
fn threats(board: &Board, by: Color) -> Vec<Move> {
    captures(board, by)
        .into_iter()
        .filter(|(mv, next)| is_threat(board, by, *mv, next))
        .map(|(mv, _)| mv)
        .collect()
}

fn is_threat(board: &Board, by: Color, mv: Move, next: &Board) -> bool {
    let (from, to) = (usize::from(mv.from()), usize::from(mv.to()));
    let (hunter, prey) = (piece_at(board, from), piece_at(board, to));
    // 20.9: Tướng và Tốt được đuổi. 20.3: được đuổi Tốt chưa qua sông.
    if matches!(hunter, Piece::General | Piece::Soldier) || home_soldier(board, to) {
        return false;
    }
    let victim = by.opposite();
    // 20.7: hai quân cùng loại bắt được nhau thì là đòi đổi.
    if hunter == prey && plays(board, victim, to, from) {
        return false;
    }
    // 20.6: Mã, Pháo đuổi Xe thì Xe có gốc hay không cũng vậy.
    if prey == Piece::Chariot && matches!(hunter, Piece::Horse | Piece::Cannon) {
        return true;
    }
    // 19.13–19.15: gốc thật là gốc bắt lại được ngay.
    recaptures(next, victim, to).is_empty()
}

/// Mức vi phạm của một bên trong cả vòng lặp, càng cao càng nặng.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Offence {
    None,
    PinnedChase,
    Chase,
    Check,
}

fn offence(cycle: &[Ply], side: Color) -> Offence {
    let natures: Vec<Nature> = cycle
        .iter()
        .filter(|ply| ply.mover == side)
        .map(nature)
        .collect();
    if natures.iter().all(|&n| n == Nature::Check) {
        return Offence::Check;
    }
    // 20.3 và 20.4: chỉ cấm khi mọi nước cùng đuổi một quân.
    let always = |pick: fn(Pieces, Pieces) -> Pieces| {
        natures.iter().fold(Pieces::MAX, |common, n| match *n {
            Nature::Chase { prey, by_pinned } => common & pick(prey, by_pinned),
            _ => 0,
        }) != 0
    };
    if always(|prey, _| prey) {
        Offence::Chase
    } else if always(|prey, by_pinned| prey | by_pinned) {
        Offence::PinnedChase
    } else {
        Offence::None
    }
}

/// Bên phải đổi nước, `None` khi hòa. 3.1.H: chiếu dai nặng hơn đuổi dai.
pub(crate) fn offender(cycle: &[Ply]) -> Option<Color> {
    match offence(cycle, Color::Red).cmp(&offence(cycle, Color::Black)) {
        Ordering::Greater => Some(Color::Red),
        Ordering::Less => Some(Color::Black),
        Ordering::Equal => None,
    }
}
