//! Đếm nút từ khai cuộc, tách theo nước đầu.
//! `cargo run --release --example perft -- 4`

use std::time::Instant;

use dt_rules::Position;

fn perft(pos: &mut Position, depth: u32) -> u64 {
    let moves = pos.legal_moves();
    if depth <= 1 {
        return if depth == 0 { 1 } else { moves.len() as u64 };
    }
    let mut nodes = 0;
    for mv in moves {
        pos.make(mv);
        nodes += perft(pos, depth - 1);
        pos.unmake();
    }
    nodes
}

fn main() {
    let depth = std::env::args()
        .nth(1)
        .map_or(3, |arg| arg.parse().expect("độ sâu là số nguyên"));
    let mut pos = Position::initial();
    for d in 1..=depth {
        let start = Instant::now();
        let nodes = perft(&mut pos, d);
        println!("depth {d} nodes {nodes} ms {}", start.elapsed().as_millis());
    }
    if depth > 0 {
        println!("divide {depth}");
        for mv in pos.legal_moves() {
            pos.make(mv);
            println!("{mv} {}", perft(&mut pos, depth - 1));
            pos.unmake();
        }
    }
}
