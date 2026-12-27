//! Ba mốc đếm nút, đối chiếu từng nhánh với bộ sinh nước độc lập, và hoàn tác.

mod common;

use common::Oracle;
use dt_rules::{Position, Ruleset};

fn perft(pos: &mut Position, depth: u32) -> u64 {
    if depth == 0 {
        return 1;
    }
    let mut nodes = 0;
    for mv in pos.legal_moves() {
        pos.make(mv);
        nodes += perft(pos, depth - 1);
        pos.unmake();
    }
    nodes
}

#[test]
fn node_counts_from_the_opening() {
    let mut pos = Position::initial();
    for (depth, nodes) in [(1, 44), (2, 1_920), (3, 79_666)] {
        assert_eq!(perft(&mut pos, depth), nodes, "độ sâu {depth}");
    }
    assert_eq!(pos, Position::initial());
}

#[test]
fn every_first_move_matches_the_oracle() {
    let mut pos = Position::initial();
    let mut total = 0;
    for mv in pos.legal_moves() {
        pos.make(mv);
        let nodes = perft(&mut pos, 2);
        assert_eq!(nodes, common::perft(&pos, 2), "nhánh {mv}");
        total += nodes;
        pos.unmake();
    }
    assert_eq!(total, 79_666);
}

/// Ván ngẫu nhiên có seed: mỗi thế phải khớp bộ đối chiếu, khóa tính dần phải
/// bằng khóa tính lại, và lùi hết ván phải qua đúng từng thế đã gặp.
#[test]
fn random_games_match_the_oracle_and_undo() {
    let mut seed = 0x5eed_u64;
    let mut random = move |n: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed % n as u64) as usize
    };
    let (mut checks, mut finished) = (0, 0);
    for game in 0..60 {
        let mut pos = Position::initial();
        let mut seen = Vec::new();
        for _ in 0..200 {
            let oracle = Oracle::new(&pos);
            let moves = pos.legal_moves();
            let mut names: Vec<String> = moves.iter().map(|m| m.to_string()).collect();
            names.sort();
            assert_eq!(
                names,
                oracle.legal(),
                "ván {game}, đã đi {:?}",
                pos.moves().collect::<Vec<_>>()
            );
            assert_eq!(pos.in_check(), oracle.in_check());
            checks += u32::from(pos.in_check());
            assert_eq!(pos.has_legal_move(), !moves.is_empty());
            let mut takes = moves.clone();
            takes.retain(|mv| pos.board()[usize::from(mv.to())] != 0);
            let mut found = Vec::new();
            pos.captures_into(&mut found);
            assert_eq!(found, takes);

            let rebuilt = Position::from_board(*pos.board(), pos.turn()).unwrap();
            assert_eq!(pos.key(), rebuilt.key());

            if pos.outcome(Ruleset::CasualV1).is_some() {
                finished += 1;
                break;
            }
            seen.push(pos.clone());
            // Ưu tiên bắt quân để ván đi qua nhiều kiểu tàn cuộc.
            let captures: Vec<_> = moves
                .iter()
                .filter(|m| pos.board()[m.to() as usize] != 0)
                .collect();
            let mv = if !captures.is_empty() && random(3) == 0 {
                *captures[random(captures.len())]
            } else {
                moves[random(moves.len())]
            };
            pos.make(mv);
        }
        while let Some(before) = seen.pop() {
            pos.unmake().unwrap();
            assert_eq!(pos, before);
        }
        assert_eq!(pos.unmake(), None);
    }
    assert!(
        checks > 50 && finished > 0,
        "mẫu quá hẹp: {checks} thế chiếu, {finished} ván xong"
    );
}
