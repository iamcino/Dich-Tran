//! Đối chiếu với minimax viết riêng: cùng hàm đánh giá, cùng độ sâu thì phải bằng điểm.

mod common;

use common::{game, small_positions};
use dt_engine::{CancelToken, Finish, Limits, MATE, Options, Searcher, evaluate};
use dt_rules::{Pace, Position, Ruleset, Terms, Winner};

/// Thử hết mọi nước, hỏi luật ở mọi nút, không cắt tỉa.
fn minimax(pos: &mut Position, terms: Terms, depth: u32, ply: i32) -> i32 {
    if ply > 0
        && let Some(end) = pos.outcome_under(terms)
    {
        let us = pos.turn().as_str();
        return match end.winner {
            Winner::Draw => 0,
            side if side.as_str() == us => MATE - ply,
            _ => ply - MATE,
        };
    }
    if depth == 0 {
        return evaluate(pos);
    }
    let mut best = i32::MIN;
    for mv in pos.legal_moves() {
        pos.make(mv);
        best = best.max(-minimax(pos, terms, depth - 1, ply + 1));
        pos.unmake();
    }
    best
}

fn compare(name: &str, pos: &Position, terms: Terms, depth: u32) {
    let expected = minimax(&mut pos.clone(), terms, depth, 0);
    let exact = Options::EXACT;
    let plain = Options {
        ordering: false,
        table: false,
        pvs: false,
        ..exact
    };
    for (what, options) in [
        ("alpha-beta", plain),
        (
            "sắp nước",
            Options {
                ordering: true,
                ..plain
            },
        ),
        (
            "bảng",
            Options {
                table: true,
                ..plain
            },
        ),
        ("PVS", Options { pvs: true, ..plain }),
        ("tất cả", exact),
    ] {
        let limits = Limits {
            depth,
            ..Limits::default()
        };
        let cancel = CancelToken::default();
        let finish = Searcher::new(1 << 20).search(pos, terms, limits, options, &cancel, |_| {});
        let Finish::Best { mv, report } = finish else {
            panic!("{name}: {finish:?}");
        };
        // Được dừng sớm khi đã tìm ra đường thắng ngắn hơn hoặc chỉ có một nước.
        let single = pos.legal_moves().len() == 1;
        let expected = if report.depth < depth {
            assert!(
                single || dt_engine::mate_distance(report.value).is_some(),
                "{name}"
            );
            minimax(&mut pos.clone(), terms, report.depth, 0)
        } else {
            expected
        };
        assert_eq!(report.value, expected, "{name}, {what}, độ sâu {depth}");
        assert_eq!(report.pv.first(), Some(&mv));
    }
}

#[test]
fn small_positions_match_minimax_to_depth_three() {
    let positions = small_positions();
    assert!(positions.len() >= 30);
    for (name, pos) in &positions {
        for depth in 1..=3 {
            compare(
                name,
                pos,
                Terms::new(Ruleset::CasualV1, Pace::Standard),
                depth,
            );
        }
    }
}

/// Lặp thế và giới hạn không bắt quân nằm ngay trong tầm tìm. Bảng chuyển vị không
/// được trộn hai bối cảnh khác nhau.
#[test]
fn history_near_a_draw_matches_minimax() {
    let start = "3ak4/9/9/9/4p4/9/4P4/9/4K4/7R1 w";
    let shuffle = ["h0h1", "e9e8", "h1h0", "e8e9"];
    let mut cases = Vec::new();
    for plies in [4, 5, 6, 7] {
        let moves: Vec<_> = shuffle.into_iter().cycle().take(plies).collect();
        cases.push((format!("lặp {plies}"), game(start, &moves)));
    }
    for plies in [96, 97, 98, 99, 117, 118, 119] {
        cases.push((format!("yên {plies}"), common::quiet_game(plies)));
    }
    for (name, pos) in &cases {
        for ruleset in [Ruleset::CasualV1, Ruleset::Wxf2018, Ruleset::Cxa2020] {
            for (pace, edition) in [(Pace::Standard, 2), (Pace::Rapid, 1)] {
                let terms = Terms {
                    ruleset,
                    pace,
                    edition,
                };
                if pos.outcome_under(terms).is_none() {
                    compare(&format!("{name} {ruleset:?}"), pos, terms, 3);
                }
            }
        }
    }
}

/// Hai bên chỉ còn quân phòng thủ: hòa trong luật thi đấu bản 2, chơi tiếp ở bản 1.
#[test]
fn the_edition_decides_a_bare_ending() {
    let pos = game("3k5/9/9/9/9/9/9/9/5p3/5K3 w", &[]);
    let mut values = Vec::new();
    for edition in [1, 2] {
        let terms = Terms {
            ruleset: Ruleset::Wxf2018,
            pace: Pace::Standard,
            edition,
        };
        compare("tàn", &pos, terms, 2);
        values.push(minimax(&mut pos.clone(), terms, 1, 0));
    }
    assert_ne!(values[0], values[1]);
}
