//! Chương trình `cino-uci` nói đúng giao thức và dừng đúng lúc.

use std::{
    io::{BufRead, BufReader, Write},
    process::{Command, Stdio},
};

#[test]
fn a_stopped_search_answers_with_its_best_move() {
    let mut child = Command::new(env!("CARGO_BIN_EXE_cino-uci"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("chạy được");
    let mut input = child.stdin.take().expect("có đầu vào");
    let mut lines = BufReader::new(child.stdout.take().expect("có đầu ra"))
        .lines()
        .map(|line| line.expect("đọc được"));
    writeln!(input, "uci").expect("còn chạy");
    assert!(lines.by_ref().any(|line| line == "uciok"));

    writeln!(input, "position startpos\ngo infinite").expect("còn chạy");
    // Nước đầu của biến chính vòng cuối đã xong.
    let first = |line: &str| line.split_once(" pv ").map(|(_, pv)| pv[..4].to_owned());
    let mut last = None;
    for line in lines.by_ref() {
        last = first(&line).or(last);
        if line.starts_with("info depth 6 ") {
            writeln!(input, "stop").expect("còn chạy");
        }
        if let Some(best) = line.strip_prefix("bestmove ") {
            assert_eq!(Some(best), last.as_deref());
            break;
        }
    }
    writeln!(input, "quit").expect("còn chạy");
    assert!(child.wait().expect("thoát được").success());
}
