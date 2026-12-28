//! Các ca biên của luật khi engine chơi thật: chiếu dai, đuổi dai, lặp sớm, hết nước,
//! hết khả năng thắng, giới hạn không bắt quân.
//!
//! Đặt `DT_SOAK=n` để chơi gấp `n` lần số ván mặc định.

mod common;

use std::collections::BTreeMap;

use common::{Rng, game};
use dt_engine::{CancelToken, Finish, Limits, Model, Options, Searcher};
use dt_rules::{Color, Move, Outcome, Pace, Position, Reason, Ruleset, Terms, Winner};

/// Engine gốc, và bản mức Khó đang dùng.
fn searchers() -> [Searcher; 2] {
    [Model::default(), Model::bundled()].map(|model| model.searcher(1 << 20))
}

fn think(searcher: &mut Searcher, pos: &Position, terms: Terms, nodes: u64) -> Move {
    let limits = Limits {
        nodes,
        ..Limits::default()
    };
    let cancel = CancelToken::default();
    match searcher.search(pos, terms, limits, Options::default(), &cancel, |_| {}) {
        Finish::Best { mv, .. } => mv,
        finish => panic!("{}: {finish:?}", pos.fen()),
    }
}

fn after(pos: &Position, mv: Move, terms: Terms) -> Option<Outcome> {
    let mut next = pos.clone();
    next.try_make(mv).expect("engine đi đúng luật");
    next.outcome_under(terms)
}

fn winner(color: Color) -> Winner {
    match color {
        Color::Red => Winner::Red,
        Color::Black => Winner::Black,
    }
}

/// Đối thủ hay đi qua đi lại, để ván thật sự gặp luật lặp.
fn shuffle(pos: &Position, rng: &mut Rng) -> Move {
    let moves = pos.legal_moves();
    let played: Vec<Move> = pos.moves().collect();
    if played.len() >= 2 && rng.below(8) != 0 {
        let last = played[played.len() - 2];
        let back = Move::new(last.to(), last.from()).expect("ô trong bàn");
        if moves.contains(&back) {
            return back;
        }
    }
    moves[rng.below(moves.len())]
}

/// Thế rải ngẫu nhiên, đủ quân nặng để chiếu dai và đuổi dai được.
fn scattered(rng: &mut Rng) -> Position {
    loop {
        let mut board = [0i8; 90];
        let palace = [3, 4, 5, 12, 13, 14, 21, 22, 23];
        board[palace[rng.below(9)]] = -1;
        board[89 - palace[rng.below(9)]] = 1;
        for _ in 0..2 + rng.below(7) {
            let sq = rng.below(90);
            if board[sq] == 0 {
                let cell = 2 + rng.below(6) as i8;
                board[sq] = if rng.below(2) == 0 { cell } else { -cell };
            }
        }
        let turn = [Color::Red, Color::Black][rng.below(2)];
        if let Ok(pos) = Position::from_board(board, turn)
            && pos.has_legal_move()
        {
            return pos;
        }
    }
}

/// Ở mọi lượt, engine không được tự thua ngay khi còn nước khác, và phải lấy phần
/// thắng ngay khi có. Cả hai do luật quyết định sau nước đi, nên gồm mọi lý do hết ván.
#[test]
fn never_throws_a_game_away_by_rule() {
    searchers().into_iter().for_each(plays_by_the_rules);
}

fn plays_by_the_rules(mut searcher: Searcher) {
    let games = 30 * std::env::var("DT_SOAK").map_or(1, |n| n.parse::<usize>().unwrap());
    let mut reasons = BTreeMap::new();
    let rulesets = [Ruleset::Wxf2018, Ruleset::Cxa2020, Ruleset::CasualV1];
    for seed in 0..games {
        let mut rng = Rng(0x9e37_79b9 + seed as u64);
        let terms = Terms {
            ruleset: rulesets[seed % 3],
            pace: [Pace::Standard, Pace::Rapid][seed / 3 % 2],
            edition: if seed % 7 == 6 { 1 } else { 2 },
        };
        let mut pos = if seed % 5 == 0 {
            Position::initial()
        } else {
            scattered(&mut rng)
        };
        let ours = [Color::Red, Color::Black][seed / 2 % 2];
        let both = seed % 4 == 3;
        let end = loop {
            if let Some(end) = pos.outcome_under(terms) {
                break Some(end);
            }
            if pos.ply() > 260 {
                break None;
            }
            let mv = if both || pos.turn() == ours {
                let mv = think(&mut searcher, &pos, terms, 1_500);
                let us = winner(pos.turn());
                let them = winner(pos.turn().opposite());
                let result = after(&pos, mv, terms).map(|end| end.winner);
                let any = |good: &dyn Fn(Option<Winner>) -> bool| {
                    pos.legal_moves()
                        .into_iter()
                        .find(|&mv| good(after(&pos, mv, terms).map(|end| end.winner)))
                };
                if result == Some(them) {
                    let better = any(&|w| w != Some(them));
                    assert_eq!(better, None, "hạt {seed}: {mv} thua ngay, {}", pos.fen());
                }
                if result != Some(us) {
                    let win = any(&|w| w == Some(us));
                    assert_eq!(win, None, "hạt {seed}: bỏ lỡ vì {mv}, {}", pos.fen());
                }
                mv
            } else {
                shuffle(&pos, &mut rng)
            };
            pos.make(mv);
        };
        *reasons
            .entry(end.map_or("chưa xong", |end| end.reason.as_str()))
            .or_insert(0) += 1;
    }
    println!("{reasons:?}");
}

/// Hết nước đi là thua dù không bị chiếu, nên vây hết nước là thắng.
#[test]
fn takes_a_win_by_leaving_no_moves() {
    let pos = game("3k5/9/3P5/9/9/9/9/9/9/4K4 w", &[]);
    for ruleset in [Ruleset::CasualV1, Ruleset::Wxf2018, Ruleset::Cxa2020] {
        let terms = Terms::new(ruleset, Pace::Standard);
        let mv = think(&mut Searcher::new(1 << 20), &pos, terms, 5_000);
        let end = after(&pos, mv, terms).expect("Đen hết nước");
        assert_eq!((end.winner, end.reason), (Winner::Red, Reason::NoMoves));
    }
}

/// Các hình trong hai cuốn luật, đi tiếp vòng lặp cho đến khi luật xử.
fn diagrams(text: &str) -> Vec<(String, Position, Vec<Move>, usize, String)> {
    let all: Vec<serde_json::Value> = serde_json::from_str(text).unwrap();
    all.iter()
        .filter_map(|data| {
            let mut board = [0i8; 90];
            for (rank, row) in data["board"].as_array()?.iter().enumerate() {
                for (file, cell) in row.as_str()?.chars().enumerate() {
                    if let Some(kind) = "KABNRCP".find(cell.to_ascii_uppercase()) {
                        let sign = if cell.is_uppercase() { 1 } else { -1 };
                        board[rank * 9 + file] = (kind as i8 + 1) * sign;
                    }
                }
            }
            let end = data["cycle"][1].as_u64()? as usize;
            let moves = data["moves"].as_str()?.split(' ').take(end);
            let moves: Vec<Move> = moves.map(|mv| mv.parse().unwrap()).collect();
            // Có hình trong sách vẽ thế không thể có trong ván thật.
            let pos = Position::from_board(board, Color::Red).ok()?;
            let start = data["cycle"][0].as_u64()? as usize;
            let verdict = data["verdict"].as_str()?.to_owned();
            Some((data["id"].to_string(), pos, moves, start, verdict))
        })
        .collect()
}

/// Ngay trước nước làm luật xử, engine cầm bên đó phải đổi nước nếu sắp thua, và phải
/// đi nếu sắp thắng.
#[test]
fn acts_on_every_ruling_in_the_books() {
    searchers().into_iter().for_each(acts_on_the_books);
}

fn acts_on_the_books(mut searcher: Searcher) {
    let books = [
        (
            Ruleset::Wxf2018,
            include_str!("../../rules/fixtures/wxf-diagrams.json"),
        ),
        (
            Ruleset::Cxa2020,
            include_str!("../../rules/fixtures/cxa-diagrams.json"),
        ),
    ];
    let (mut ruled, mut avoided, mut claimed, mut forced) = (0, 0, 0, 0);
    for (ruleset, text) in books {
        let terms = Terms::new(ruleset, Pace::Standard);
        let all = diagrams(text);
        assert!(all.len() >= 70, "{}", all.len());
        for (id, mut pos, moves, start, verdict) in all {
            let line = moves.iter().chain(moves[start..].iter().cycle());
            for &mv in line.take(80) {
                let Some(end) = after(&pos, mv, terms) else {
                    pos.make(mv);
                    continue;
                };
                ruled += 1;
                let expected = match verdict.as_str() {
                    "red_loses" => Winner::Black,
                    "black_loses" => Winner::Red,
                    _ => Winner::Draw,
                };
                assert_eq!(end.winner, expected, "{ruleset:?} hình {id}");
                let us = winner(pos.turn());
                let ours = think(&mut searcher, &pos, terms, 3_000);
                let result = after(&pos, ours, terms).map(|end| end.winner);
                if end.winner == us {
                    assert_eq!(result, Some(us), "{ruleset:?} hình {id}: {ours}");
                    claimed += 1;
                } else if end.winner != Winner::Draw {
                    let them = Some(end.winner);
                    let only = pos
                        .legal_moves()
                        .into_iter()
                        .all(|mv| after(&pos, mv, terms).map(|end| end.winner) == them);
                    assert!(only || result != them, "{ruleset:?} hình {id}: {ours}");
                    avoided += u32::from(!only);
                    forced += u32::from(only);
                }
                break;
            }
        }
    }
    println!("xử {ruled}, đổi nước {avoided}, lấy phần thắng {claimed}, hết cách {forced}");
    assert!(ruled > 150 && avoided > 20 && claimed > 20);
}
