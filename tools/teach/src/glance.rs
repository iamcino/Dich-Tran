//! Lấy điểm tĩnh của thầy cho thật nhiều thế, để mạng bắt chước cách nhìn một thoáng của thầy.
//!
//! Lệnh `eval` có sẵn của Fairy-Stockfish in cả bảng dài và dựng lại bộ nhớ mỗi lần, quá chậm cho hàng
//! chục triệu thế. Bản dựng trên máy luyện được thêm vài dòng: đặt biến `NHANH` thì `eval` chỉ in
//! `ev <điểm>`, nhìn từ bên đến lượt, và không in gì hữu ích khi bên đó đang bị chiếu.

use std::{
    fs::{self, File},
    io::{BufRead, BufReader, BufWriter, Read, Write},
    path::Path,
    process::{Command, Stdio},
    sync::atomic::{AtomicU64, Ordering},
};

use dt_engine::learn::Sample;

use crate::{BYTES, Result, everywhere, fairy, fen, pack, source, uci, unpack};

/// Hỏi chừng này thế một lượt, vừa đủ để không bên nào phải chờ ống đầy.
const ASK: usize = 400;

pub fn run(engine: &str, seed: &str, dir: &str, files: &[&str]) -> Result<()> {
    let first: u64 = seed.parse()?;
    let from = source::known(files)?.into_iter().map(|m| m.sha256);
    let label = fairy(engine, "0", first, from.collect())?;
    let engine = Path::new(engine).canonicalize()?;
    let home = engine.parent().ok_or("thiếu thư mục engine")?;
    let net = uci::network(home).map_err(|e| e.to_string())?;
    fs::create_dir_all(dir)?;
    let total = AtomicU64::new(0);
    let threads = crate::cores() as usize;
    everywhere(|worker| {
        let mut child = Command::new(&engine)
            .current_dir(home)
            .env("NHANH", "1")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()?;
        let mut ask = child.stdin.take().ok_or("không mở được ống")?;
        let mut hear = BufReader::new(child.stdout.take().ok_or("không mở được ống")?);
        writeln!(
            ask,
            "uci\nsetoption name EvalFile value {net}\nsetoption name UCI_Variant value xiangqi\nsetoption name Use NNUE value true"
        )?;
        let path = Path::new(dir).join(format!("fairy-0-{first}-{worker}"));
        let mut out = BufWriter::new(File::create_new(&path)?);
        for file in files.iter().skip(worker).step_by(threads) {
            let mut input = BufReader::new(File::open(file)?);
            let mut bytes = vec![0; ASK * BYTES];
            loop {
                let mut got = 0;
                while got < bytes.len() {
                    match input.read(&mut bytes[got..])? {
                        0 => break,
                        more => got += more,
                    }
                }
                if got == 0 {
                    break;
                }
                let part: Vec<Sample> = bytes[..got]
                    .chunks_exact(BYTES)
                    .map(|b| unpack(b, 1.0))
                    .collect();
                let mut text = String::new();
                for sample in &part {
                    text += &format!("position fen {}\neval\n", fen(sample));
                }
                ask.write_all(text.as_bytes())?;
                let mut line = String::new();
                for sample in part {
                    let score: i32 = loop {
                        line.clear();
                        if hear.read_line(&mut line)? == 0 {
                            return Err("thầy tắt giữa chừng".into());
                        }
                        if let Some(score) = line.strip_prefix("ev ") {
                            break score.trim().parse()?;
                        }
                    };
                    let score = score.clamp(-3_000, 3_000) as i16;
                    let result = Sample::STOPPED;
                    out.write_all(&pack(&Sample {
                        score,
                        result,
                        ..sample
                    }))?;
                    total.fetch_add(1, Ordering::Relaxed);
                }
            }
        }
        out.flush()?;
        drop(ask);
        child.wait()?;
        source::record(&path, &label).map(drop)
    })?;
    println!("{} thế", total.into_inner());
    Ok(())
}
