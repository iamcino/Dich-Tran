//! Dựng bảng nhóm quân từ ván của mình: điểm hứa bao nhiêu, ván thật được bao nhiêu.

use std::{fs, path::Path};

use dt_engine::{
    learn::Sample,
    shapes::{EVEN, Lessons, Shapes, shape},
};

use crate::{BYTES, Result, source, source::Kind, unpack};

/// Điểm chia cho số này rồi qua hàm mũ thì ra phần thắng, khớp với kết quả ván của mình nhất.
const WIDTH: f64 = 350.0;
/// Sức kéo các nhóm ít ván về chỗ không đổi.
const PRIOR: f64 = 2.0;

fn promised(score: i16) -> f64 {
    1.0 / (1.0 + (-f64::from(score) / WIDTH).exp())
}

/// Học từ mọi tệp trừ tệp cuối, đo trên tệp cuối. Ván bị dừng là ván không thắng nổi nên tính hòa.
pub fn build(out: &str, files: &[&str]) -> Result<()> {
    let sources = source::check(files, Kind::Own)?;
    let (test, train) = files.split_last().ok_or("thiếu tệp")?;
    let read = |file: &str| -> Result<Vec<(u32, f64, f64)>> {
        let bytes = fs::read(file)?;
        // Các thế liền nhau trong một ván gần như một, nên lấy cách quãng.
        let some = bytes.chunks_exact(BYTES).step_by(2);
        let sample = some.map(|bytes| {
            let s = unpack(bytes, 1.0);
            let got = match s.result {
                Sample::STOPPED => 0.5,
                result => f64::from(result) / 2.0,
            };
            (shape(&s.board), promised(s.score), got)
        });
        Ok(sample.collect())
    };
    let mut lessons = Lessons::default();
    for file in train {
        for (shape, hope, got) in read(file)? {
            lessons.add(shape, hope, got);
        }
    }
    let bytes = lessons.to_bytes(PRIOR);
    let shapes = Shapes::from_bytes(&bytes).ok_or("bảng hỏng")?;
    let test = read(test)?;
    let miss = |with: bool| {
        let each = test.iter().map(|&(shape, hope, got)| {
            let factor = if with { shapes.factor(shape) } else { EVEN };
            (0.5 + (hope - 0.5) * f64::from(factor) / f64::from(EVEN) - got).powi(2)
        });
        each.sum::<f64>() / test.len() as f64
    };
    println!(
        "{} nhóm quân; trên {} thế chưa học, lệch kết quả {:.5} thành {:.5}",
        bytes.len() / 4 - 2,
        test.len(),
        miss(false),
        miss(true),
    );
    fs::write(out, bytes)?;
    source::record_net(Path::new(out), None, &sources)
}
