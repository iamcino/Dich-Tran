//! Luyện mạng bằng số thực trên CPU, rồi đổi sang số nguyên để chơi.

use std::{ops::Range, thread};

use super::games::{Sample, random};
use crate::{
    Net,
    eval::cell_score,
    marks::{MARKS, SPAN, States, inputs, sides, watch},
    net::{GROUPS, HIDDEN, INPUTS, OUTPUT_MOST, QA, QB, SCALE, STAGES, features, groups, stage},
};

/// Giới hạn trọng số, để tổng 32 quân luôn vừa số 16 bit sau khi đổi.
const MOST: f32 = 3.8;
/// Như trên, cho lớp ra.
const OUTPUT_LIMIT: f32 = OUTPUT_MOST as f32 / QB as f32;
/// Như trên, cho các hàng của `marks.rs`, vừa số 8 bit.
const MARK_LIMIT: f32 = 127.0 / QA as f32;
const WEIGHTS: usize = LAST + STAGES;
const BIAS: usize = GROUPS * INPUTS * HIDDEN;
const OUTPUT: usize = BIAS + HIDDEN;
const LAST: usize = OUTPUT + STAGES * 2 * HIDDEN;
/// Các hàng của `marks.rs` nằm sau mọi thứ khác, chỉ có khi luyện chúng.
const MARKED: usize = WEIGHTS + MARKS * SPAN;

/// Cách luyện. Ghi cùng mạng để làm lại được.
#[derive(Clone, Copy, Debug, serde::Serialize, serde::Deserialize)]
pub struct Recipe {
    pub epochs: usize,
    pub batch: usize,
    /// Bước học lớn nhất khi học từ đầu. Học tiếp một bản có sẵn thì dùng một phần mười.
    pub rate: f32,
    /// Phần học theo điểm tìm được, còn lại theo kết quả ván.
    pub trust: f32,
    /// Chừng này điểm ứng với khoảng 73% thắng.
    pub width: f32,
    pub seed: u64,
    pub threads: usize,
    /// Luyện cả các đầu vào của `marks.rs`. Mạng gốc có sẵn chúng thì luôn luyện.
    #[serde(default)]
    pub marks: bool,
}

impl Default for Recipe {
    fn default() -> Self {
        Self {
            epochs: 12,
            batch: 2_048,
            rate: 0.001,
            trust: 1.0,
            width: 300.0,
            seed: 1,
            threads: thread::available_parallelism().map_or(1, usize::from),
            marks: false,
        }
    }
}

/// Mạng luyện xong, kèm sai số trên phần dữ liệu để riêng.
#[derive(Clone, Debug)]
pub struct Fit {
    pub net: Net,
    /// Mạng ở cuối vòng cuối, dù sai số của nó không phải thấp nhất.
    pub last: Net,
    /// Sai số của engine khi chưa luyện, rồi sau mỗi vòng.
    pub held_out: Vec<f64>,
}

struct Row {
    /// Đầu vào của bên đến lượt rồi bên kia.
    on: [[u16; 32]; 2],
    count: u8,
    /// Như `on`, cho các đầu vào của `marks.rs`.
    marks: [[u16; 32]; 2],
    marked: u8,
    plain: f32,
    target: f32,
}

impl Row {
    /// Khoảng trọng số của từng đầu vào đang bật, nhìn từ `side`.
    fn rows(&self, side: usize) -> impl Iterator<Item = Range<usize>> {
        let plain = self.on[side][..usize::from(self.count)].iter();
        let marks = self.marks[side][..usize::from(self.marked)].iter();
        plain
            .map(|&i| (usize::from(i) * HIDDEN, HIDDEN))
            .chain(marks.map(|&i| (WEIGHTS + usize::from(i) * SPAN, SPAN)))
            .map(|(at, size)| at..at + size)
    }
}

fn sigmoid(x: f32) -> f32 {
    1.0 / (1.0 + (-x).exp())
}

fn row(sample: &Sample, recipe: &Recipe, mirror: bool) -> Row {
    let (mut on, mut marks, mut marked) = ([[0; 32]; 2], [[0; 32]; 2], 0);
    let states = if recipe.marks {
        let sides = sides(&sample.board);
        States::new(sides, &watch(&sample.board, sides))
    } else {
        States::default()
    };
    let (mut count, mut red) = (0, 0);
    let us = usize::from(!sample.red_to_move);
    let first = groups(&sample.board).map(|group| group * INPUTS);
    for (sq, &cell) in sample.board.iter().enumerate() {
        if cell != 0 && count < 32 {
            let state = states.at(sq);
            let sq = if mirror { sq / 9 * 9 + 8 - sq % 9 } else { sq };
            let both = features(cell, sq);
            on[0][count] = (first[us] + both[us]) as u16;
            on[1][count] = (first[1 - us] + both[1 - us]) as u16;
            if let Some(state) = state {
                let both = inputs(cell, sq, state);
                marks[0][marked] = both[us] as u16;
                marks[1][marked] = both[1 - us] as u16;
                marked += 1;
            }
            red += cell_score(cell, sq);
            count += 1;
        }
    }
    let searched = sigmoid(f32::from(sample.score) / recipe.width);
    let target = match sample.result {
        Sample::STOPPED => searched,
        result => recipe.trust * searched + (1.0 - recipe.trust) * f32::from(result) / 2.0,
    };
    Row {
        on,
        count: count as u8,
        marks,
        marked: marked as u8,
        plain: if sample.red_to_move { red } else { -red } as f32,
        target,
    }
}

/// Điểm của mạng và lớp ẩn, chưa đổi sang số nguyên.
fn forward(weights: &[f32], row: &Row) -> ([[f32; HIDDEN]; 2], f32) {
    let mut sums = [[0.0; HIDDEN]; 2];
    let stage = stage(row.count);
    let mut out = weights[LAST + stage];
    for (side, sums) in sums.iter_mut().enumerate() {
        sums.copy_from_slice(&weights[BIAS..OUTPUT]);
        for at in row.rows(side) {
            let input = &weights[at];
            sums.iter_mut().zip(input).for_each(|(s, w)| *s += w);
        }
        let output = &weights[OUTPUT + (stage * 2 + side) * HIDDEN..][..HIDDEN];
        // Cộng theo từng nhóm để trình biên dịch dùng được lệnh tính nhiều số một lúc.
        let mut parts = [0.0; 8];
        for (sums, output) in sums.chunks_exact(8).zip(output.chunks_exact(8)) {
            for i in 0..8 {
                let on = sums[i].clamp(0.0, 1.0);
                parts[i] += on * on * output[i];
            }
        }
        out += parts.iter().sum::<f32>();
    }
    (sums, row.plain + out * SCALE as f32)
}

/// Cộng đạo hàm của một thế vào `slope`.
fn backward(weights: &[f32], row: &Row, recipe: &Recipe, slope: &mut [f32]) {
    let (sums, value) = forward(weights, row);
    let guess = sigmoid(value / recipe.width);
    let pull = 2.0 * (guess - row.target) * guess * (1.0 - guess) * SCALE as f32 / recipe.width;
    let stage = stage(row.count);
    slope[LAST + stage] += pull;
    for (side, sums) in sums.iter().enumerate() {
        let at = OUTPUT + (stage * 2 + side) * HIDDEN;
        let mut back = [0.0; HIDDEN];
        let output = &weights[at..][..HIDDEN];
        for (((slope, back), sum), weight) in slope[at..][..HIDDEN]
            .iter_mut()
            .zip(&mut back)
            .zip(sums)
            .zip(output)
        {
            let on = sum.clamp(0.0, 1.0);
            *slope += pull * on * on;
            *back = if *sum < 1.0 {
                pull * weight * 2.0 * on
            } else {
                0.0
            };
        }
        let into = |slope: &mut [f32]| slope.iter_mut().zip(&back).for_each(|(s, b)| *s += b);
        into(&mut slope[BIAS..OUTPUT]);
        for at in row.rows(side) {
            into(&mut slope[at]);
        }
    }
}

fn start(from: Option<&Net>, recipe: &Recipe) -> Vec<f32> {
    let size = if recipe.marks { MARKED } else { WEIGHTS };
    let (qa, qb) = (QA as f32, QB as f32);
    if let Some(net) = from {
        let hidden = net
            .input
            .iter()
            .chain(&net.bias)
            .map(|&w| f32::from(w) / qa);
        let output = net.output.iter().map(|&w| f32::from(w) / qb);
        let last = net.output_bias.iter().map(|&b| b as f32 / (qa * qb));
        let marks = net.marks.iter().map(|&w| f32::from(w) / qa);
        let mut weights: Vec<f32> = hidden.chain(output).chain(last).chain(marks).collect();
        weights.resize(size, 0.0);
        return weights;
    }
    // Lớp ra bằng 0 nên mạng bắt đầu đúng ở điểm gốc.
    let mut below = random(recipe.seed);
    let mut weights: Vec<f32> = (0..WEIGHTS)
        .map(|_| (below(2_001) as f32 / 1_000.0 - 1.0) * 0.1)
        .collect();
    weights[BIAS..OUTPUT].fill(0.3);
    weights[OUTPUT..].fill(0.0);
    weights.resize(size, 0.0);
    weights
}

fn round(weights: &[f32]) -> Net {
    let whole = |w: &f32, unit: i32, most: f32| (w * unit as f32).round().clamp(-most, most) as i16;
    let hidden = |part: &[f32]| -> Vec<i16> { part.iter().map(|w| whole(w, QA, 980.0)).collect() };
    let output: Vec<i16> = weights[OUTPUT..LAST]
        .iter()
        .map(|w| whole(w, QB, OUTPUT_MOST.into()))
        .collect();
    Net {
        input: hidden(&weights[..BIAS]),
        bias: hidden(&weights[BIAS..OUTPUT]).try_into().expect("đủ số"),
        output,
        output_bias: std::array::from_fn(|i| (weights[LAST + i] * (QA * QB) as f32).round() as i32),
        marks: weights[WEIGHTS..]
            .iter()
            .map(|w| whole(w, QA, 127.0) as i8)
            .collect(),
    }
}

/// Luyện từ `from`, hoặc từ engine gốc. Phần cuối của `samples`, một phần hai mươi, để riêng đo
/// sai số; nơi gọi xếp theo ván để hai phần không chung ván nào.
///
/// `on_epoch` nhận sai số sau mỗi vòng và trả `false` để dừng sớm. Giữ vòng có sai số thấp nhất.
pub fn fit(
    from: Option<&Net>,
    samples: &[Sample],
    mut recipe: Recipe,
    mut on_epoch: impl FnMut(usize, f64) -> bool,
) -> Fit {
    recipe.marks |= from.is_some_and(|net| !net.marks.is_empty());
    let (train, held) = samples.split_at(samples.len() - samples.len() / 20);
    let held: Vec<Row> = held.iter().map(|s| row(s, &recipe, false)).collect();
    let threads = recipe.threads.max(1);
    let loss = |weights: &[f32]| {
        let error = |r: &Row| {
            let guess = sigmoid(forward(weights, r).1 / recipe.width);
            f64::from((guess - r.target).powi(2))
        };
        let size = held.len().div_ceil(threads).max(1);
        let total: f64 = thread::scope(|scope| {
            let parts: Vec<_> = held
                .chunks(size)
                .map(|part| scope.spawn(move || part.iter().map(error).sum::<f64>()))
                .collect();
            parts
                .into_iter()
                .map(|p| p.join().expect("không lỗi"))
                .sum()
        });
        total / held.len().max(1) as f64
    };

    // Học tiếp một bản đã tốt thì bước phải nhỏ, bước lớn làm nó quên những gì đã biết.
    let top = match from {
        Some(_) => recipe.rate / 10.0,
        None => recipe.rate,
    };
    let mut weights = start(from, &recipe);
    let (mut speed, mut size) = (vec![0.0f32; weights.len()], vec![0.0f32; weights.len()]);
    let mut best = (loss(&weights), weights.clone());
    let mut held_out = vec![best.0];
    let mut order: Vec<u32> = (0..train.len() as u32).collect();
    let mut below = random(recipe.seed ^ 0xa11ce);
    let mut slopes = vec![vec![0.0f32; weights.len()]; threads];
    let mut step = 0i32;
    let steps = (train.len().div_ceil(recipe.batch) * recipe.epochs).max(1);
    for epoch in 0..recipe.epochs {
        for i in (1..order.len()).rev() {
            order.swap(i, below(i + 1));
        }
        for batch in order.chunks(recipe.batch) {
            step += 1;
            let flips = below(usize::MAX) as u64;
            let share = batch.len().div_ceil(threads);
            thread::scope(|scope| {
                for (part, slope) in batch.chunks(share).zip(&mut slopes) {
                    let (weights, recipe) = (&weights, &recipe);
                    scope.spawn(move || {
                        slope.fill(0.0);
                        for &i in part {
                            let mirror = (flips >> (i % 64)) & 1 == 1;
                            let row = row(&train[i as usize], recipe, mirror);
                            backward(weights, &row, recipe, slope);
                        }
                    });
                }
            });
            let used = batch.len().div_ceil(share);
            // Adam, tốc độ giảm dần theo hình cosin.
            let done = step as f32 / steps as f32;
            let rate = top * (0.05 + 0.475 * (1.0 + (done * std::f32::consts::PI).cos()));
            let rate = rate * (1.0 - 0.999f32.powi(step)).sqrt() / (1.0 - 0.9f32.powi(step));
            let count = batch.len() as f32;
            // Mỗi luồng lo một đoạn trọng số. Cộng theo đúng thứ tự cũ nên kết quả không tùy số luồng.
            let size_of = weights.len().div_ceil(threads);
            thread::scope(|scope| {
                let slopes = &slopes[..used];
                let parts = weights
                    .chunks_mut(size_of)
                    .zip(speed.chunks_mut(size_of))
                    .zip(size.chunks_mut(size_of));
                for (at, ((weights, speed), size)) in parts.enumerate() {
                    scope.spawn(move || {
                        let from = at * size_of;
                        update(weights, speed, size, from, slopes, count, rate);
                    });
                }
            });
        }
        let now = loss(&weights);
        held_out.push(now);
        if now < best.0 {
            best = (now, weights.clone());
        }
        if !on_epoch(epoch, now) {
            break;
        }
    }
    Fit {
        net: round(&best.1),
        last: round(&weights),
        held_out,
    }
}

/// Một bước Adam cho đoạn trọng số bắt đầu ở `from`.
fn update(
    weights: &mut [f32],
    speed: &mut [f32],
    size: &mut [f32],
    from: usize,
    slopes: &[Vec<f32>],
    count: f32,
    rate: f32,
) {
    const PART: usize = 1_024;
    let mut sums = [0.0f32; PART];
    let parts = weights.chunks_mut(PART).zip(speed.chunks_mut(PART));
    for (i, ((weights, speed), size)) in parts.zip(size.chunks_mut(PART)).enumerate() {
        let at = from + i * PART;
        let sums = &mut sums[..weights.len()];
        let (first, rest) = slopes.split_first().expect("có ít nhất một phần");
        sums.copy_from_slice(&first[at..][..weights.len()]);
        for other in rest {
            sums.iter_mut().zip(&other[at..]).for_each(|(a, b)| *a += b);
        }
        for (((w, g), v), s) in weights.iter_mut().zip(&*sums).zip(speed).zip(size) {
            let g = *g / count;
            *v = 0.9 * *v + 0.1 * g;
            *s = 0.999 * *s + 0.001 * g * g;
            *w -= rate * *v / (s.sqrt() + 1e-8);
        }
        for (part, most) in [
            (0..OUTPUT, MOST),
            (OUTPUT..LAST, OUTPUT_LIMIT),
            (WEIGHTS..usize::MAX, MARK_LIMIT),
        ] {
            let first = part.start.max(at) - at;
            let last = part.end.min(at + weights.len()).saturating_sub(at);
            if first < last {
                for w in &mut weights[first..last] {
                    *w = w.clamp(-most, most);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use dt_rules::Position;

    use super::*;

    #[test]
    fn a_network_learns_from_marks_and_plays_the_same_in_whole_numbers() {
        // Cùng một bàn nhưng điểm theo việc Xe Đỏ có đang bị ngó hay không.
        let samples: Vec<Sample> = (0..400)
            .map(|i| {
                let fen = if i % 2 == 0 {
                    "3k5/9/9/9/9/9/4R4/9/r8/5K3 w - - 0 1"
                } else {
                    "3k5/9/9/9/9/9/4R4/4r4/9/5K3 w - - 0 1"
                };
                let pos = Position::from_fen(fen).expect("thế đúng luật");
                Sample {
                    board: *pos.board(),
                    red_to_move: true,
                    score: if i % 2 == 0 { 300 } else { -300 },
                    result: 1,
                }
            })
            .collect();
        let recipe = Recipe {
            epochs: 40,
            batch: 64,
            threads: 1,
            marks: true,
            ..Recipe::default()
        };
        let done = fit(None, &samples, recipe, |_, _| true);
        assert!(done.net.marks.iter().any(|&w| w != 0));
        assert!(done.held_out[40] < done.held_out[0] / 4.0);
        let weights = start(Some(&done.net), &recipe);
        for sample in &samples[..2] {
            let row = row(sample, &recipe, false);
            let pos = Position::from_board(sample.board, dt_rules::Color::Red);
            let whole = done.net.evaluate(&pos.expect("thế đúng luật")) as f32;
            assert!((forward(&weights, &row).1 - whole).abs() < 3.0);
        }
    }
}
