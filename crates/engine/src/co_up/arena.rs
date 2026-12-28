//! Đấu thử hai bên cờ úp. Trọng tài bốc quân và giữ bí mật; mỗi bên chỉ được báo phần mình được biết.

use dt_rules::{CoUpPosition, Color, Drawn, Move, Winner};

use super::View;
use crate::learn::random;

/// Ván dài hơn thì coi là hòa.
const LONGEST: usize = 400;

/// Kết quả của Đỏ: 0 thua, 1 hòa, 2 thắng, và số lượt.
pub struct Played {
    pub points: u8,
    pub plies: usize,
}

/// Đánh một ván. `seed` quyết định mọi lần bốc quân và `random_plies` nước đầu đi bừa, nên hai ván
/// cùng `seed` có cùng vận may. `think` nhận bên đi và ván như bên đó thấy.
pub fn play(
    seed: u64,
    random_plies: usize,
    mut think: impl FnMut(Color, &View) -> Option<Move>,
) -> Played {
    let mut below = random(seed);
    // Thứ tự lật của mỗi bên được xáo sẵn, để vận may không phụ thuộc nước đi.
    let mut deck = || {
        let mut deck = [2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 7, 7, 7];
        for i in (1..deck.len()).rev() {
            deck.swap(i, below(i + 1));
        }
        deck.to_vec()
    };
    let mut decks = [deck(), deck()];
    let mut below = random(seed ^ 0x0b57_ac1e);
    let mut pos = CoUpPosition::initial();
    let mut views = [View::initial(), View::initial()];
    loop {
        let end = pos.outcome();
        if end.is_some() || pos.ply() >= LONGEST {
            let points = match end.map(|end| end.winner) {
                Some(Winner::Red) => 2,
                Some(Winner::Black) => 0,
                _ => 1,
            };
            return Played {
                points,
                plies: pos.ply(),
            };
        }
        let turn = pos.turn();
        let mv = if pos.ply() < random_plies {
            let moves = pos.legal_moves();
            Some(moves[below(moves.len())])
        } else {
            think(turn, &views[turn as usize])
        };
        let mv = mv.expect("ván chưa hết thì còn nước đi");
        let (reveals, captures) = pos.uncovers(mv);
        let mut draw = |wanted: bool, color: Color| {
            wanted.then(|| {
                decks[color as usize]
                    .pop()
                    .expect("còn quân úp thì còn trong túi")
                    * color.sign()
            })
        };
        let drawn = Drawn {
            revealed: draw(reveals, turn),
            captured: draw(captures, turn.opposite()),
        };
        pos.try_make(mv, drawn).expect("engine đi đúng luật");
        for (view, color) in views.iter_mut().zip([Color::Red, Color::Black]) {
            // Quân úp bị ăn chỉ bên ăn được biết.
            let captured = drawn.captured.filter(|_| color == turn);
            view.advance(mv, drawn.revealed, captured)
                .expect("nước đã được trọng tài nhận");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{CancelToken, Limits, co_up::Searcher};

    #[test]
    fn a_seat_sees_the_same_board_moves_and_checks_as_the_referee() {
        for seed in 0..60 {
            let mut below = random(seed + 900);
            let mut pos = CoUpPosition::initial();
            let mut view = View::initial();
            while pos.outcome().is_none() && pos.ply() < 200 {
                let mut moves = pos.legal_moves();
                let mut seen = view.legal_moves();
                moves.sort_by_key(|mv| (mv.from(), mv.to()));
                seen.sort_by_key(|mv| (mv.from(), mv.to()));
                assert_eq!(moves, seen);
                assert_eq!(pos.in_check(), view.in_check());
                let mv = moves[below(moves.len())];
                let (reveals, captures) = pos.uncovers(mv);
                let turn = pos.turn();
                let mut draw = |wanted: bool, color: Color| {
                    wanted.then(|| {
                        loop {
                            let kind = below(6);
                            if pos.pool(color)[kind] > 0 {
                                break (kind as i8 + 2) * color.sign();
                            }
                        }
                    })
                };
                let drawn = Drawn {
                    revealed: draw(reveals, turn),
                    captured: draw(captures, turn.opposite()),
                };
                pos.try_make(mv, drawn).unwrap();
                view.advance(mv, drawn.revealed, None).unwrap();
                assert_eq!(pos.board(), view.board());
            }
        }
    }

    #[test]
    fn searching_leaves_the_view_alone_and_beats_random_moves() {
        let limits = Limits {
            nodes: 3_000,
            ..Limits::default()
        };
        let mut score = 0;
        for seed in 0..6 {
            let mut below = random(seed);
            let mut searcher = Searcher::new(1 << 20);
            let ours = if seed % 2 == 0 {
                Color::Red
            } else {
                Color::Black
            };
            let end = play(seed, 0, |turn, view| {
                if turn != ours {
                    let moves = view.legal_moves();
                    return Some(moves[below(moves.len())]);
                }
                let best = searcher.search(view, limits, &CancelToken::default(), |_| {});
                best.map(|best| best.mv)
            });
            score += if ours == Color::Red {
                end.points
            } else {
                2 - end.points
            };
        }
        assert!(score >= 11, "được {score} trên 12");
    }
}
