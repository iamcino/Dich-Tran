//! Thử các kiểu mạng: chỉ so sai số trên phần dữ liệu để riêng, chưa đổi sang số nguyên.

#![allow(clippy::needless_range_loop)]

use std::{fs, thread, time::Instant};

use dt_engine::learn::random;

use crate::{BYTES, Result, cores};

const SCALE: f32 = 400.0;
const WIDTH: f32 = 300.0;
const MOST: f32 = 3.8;
const STAGES: usize = 8;
const N1: usize = 16;
const N2: usize = 32;
const H: usize = 512;

#[derive(Clone, Copy)]
struct Shape {
    /// Số nhóm theo ô Tướng nhà. 1 là không phân.
    kings: usize,
    /// 0: một lớp như đang dùng. 1: nhân đôi rồi hai lớp nhỏ.
    deep: bool,
    /// Lớp ra theo quân mạnh thay vì số quân.
    heavy: bool,
}

impl Shape {
    fn planes(self) -> usize {
        if self.kings == 1 { 1 } else { self.kings + 1 }
    }
    fn ft(self) -> usize {
        self.planes() * 1260 * H
    }
    fn bias(self) -> usize {
        self.ft()
    }
    fn l1(self) -> usize {
        self.ft() + H
    }
    fn size(self) -> usize {
        self.l1() + STAGES * self.head()
    }
    fn head(self) -> usize {
        if self.deep {
            H * N1 + N1 + 2 * N1 * N2 + N2 + N2 + 1
        } else {
            2 * H + 1
        }
    }
}

struct Row {
    on: [[u16; 32]; 2],
    /// Nhóm Tướng của mỗi góc nhìn.
    king: [u8; 2],
    count: u8,
    stage: u8,
    plain: f32,
    target: f32,
}

fn sigmoid(x: f32) -> f32 {
    1.0 / (1.0 + (-x).exp())
}

fn group(kings: usize, row: usize, col: usize) -> usize {
    match kings {
        1 => 0,
        // Tướng ở nhà giữa, giữa cung, hay lệch sang bên.
        3 => match (row, col) {
            (9, 4) => 0,
            (_, 4) => 1,
            _ => 2,
        },
        _ => match (row, col) {
            (9, 4) => 0,
            (8, 4) => 1,
            (_, 4) => 2,
            (9, _) => 3,
            (8, _) => 4,
            _ => 5,
        },
    }
}

fn row(bytes: &[u8], shape: Shape, flip: bool) -> Row {
    let us = usize::from(bytes[90] != 1);
    let mut kings = [0usize; 2];
    let mut plain = 0;
    let mut pieces = [(0i8, 0usize); 32];
    let mut count = 0;
    let mut heavy = 0;
    for sq in 0..90 {
        let cell = bytes[sq] as i8;
        if cell == 0 || count == 32 {
            continue;
        }
        let sq = if flip { sq / 9 * 9 + 8 - sq % 9 } else { sq };
        pieces[count] = (cell, sq);
        count += 1;
        plain += dt_engine::learn::cell_value(cell, sq);
        match cell {
            1 => kings[0] = sq,
            -1 => kings[1] = (9 - sq / 9) * 9 + sq % 9,
            5 | -5 => heavy += 2,
            4 | 6 | -4 | -6 => heavy += 1,
            _ => {}
        }
    }
    let mirror = shape.kings > 1;
    let mut on = [[0; 32]; 2];
    for (i, &(cell, sq)) in pieces[..count].iter().enumerate() {
        let kind = usize::from(cell.unsigned_abs()) - 1;
        for side in 0..2 {
            let theirs = (cell < 0) == (side == 0);
            let mut at = if side == 0 {
                sq
            } else {
                (9 - sq / 9) * 9 + sq % 9
            };
            if mirror && kings[side] % 9 == 5 {
                at = at / 9 * 9 + 8 - at % 9;
            }
            let who = usize::from(side != us);
            on[who][i] = ((usize::from(theirs) * 7 + kind) * 90 + at) as u16;
        }
    }
    let king = [us, 1 - us].map(|side| {
        let col = kings[side] % 9;
        group(shape.kings, kings[side] / 9, if col == 5 { 3 } else { col }) as u8
    });
    let stage = if shape.heavy {
        (heavy / 2).min(STAGES - 1)
    } else {
        (count.max(1) - 1) / 4
    };
    let score = f32::from(i16::from_le_bytes([bytes[91], bytes[92]]));
    Row {
        on,
        king,
        count: count as u8,
        stage: stage as u8,
        plain: if us == 0 { plain } else { -plain } as f32,
        target: sigmoid(score / WIDTH),
    }
}

struct Pass {
    sums: [[f32; H]; 2],
    p: [f32; H],
    z: [f32; N1],
    y: [f32; 2 * N1],
    u: [f32; N2],
}

fn planes(shape: Shape, king: u8) -> ([usize; 2], usize) {
    if shape.kings == 1 {
        ([0, 0], 1)
    } else {
        ([0, 1 + usize::from(king)], 2)
    }
}

fn forward(w: &[f32], shape: Shape, row: &Row, pass: &mut Pass) -> f32 {
    let bias = &w[shape.bias()..][..H];
    for side in 0..2 {
        let sums = &mut pass.sums[side];
        sums.copy_from_slice(bias);
        let (at, n) = planes(shape, row.king[side]);
        for &f in &row.on[side][..usize::from(row.count)] {
            for plane in &at[..n] {
                let input = &w[(plane * 1260 + usize::from(f)) * H..][..H];
                sums.iter_mut().zip(input).for_each(|(s, w)| *s += w);
            }
        }
    }
    let head = &w[shape.l1() + usize::from(row.stage) * shape.head()..][..shape.head()];
    let mut out;
    if shape.deep {
        for side in 0..2 {
            let (a, b) = pass.sums[side].split_at(H / 2);
            let p = &mut pass.p[side * H / 2..][..H / 2];
            for i in 0..H / 2 {
                p[i] = a[i].clamp(0.0, 1.0) * b[i].clamp(0.0, 1.0);
            }
        }
        let (l1, rest) = head.split_at(H * N1);
        let (b1, rest) = rest.split_at(N1);
        let (l2, rest) = rest.split_at(2 * N1 * N2);
        let (b2, rest) = rest.split_at(N2);
        let (l3, b3) = rest.split_at(N2);
        pass.z.copy_from_slice(b1);
        for (&p, l1) in pass.p.iter().zip(l1.chunks_exact(N1)) {
            if p != 0.0 {
                pass.z.iter_mut().zip(l1).for_each(|(z, w)| *z += p * w);
            }
        }
        for i in 0..N1 {
            pass.y[i] = pass.z[i].clamp(0.0, 1.0);
            pass.y[N1 + i] = (pass.z[i] * pass.z[i]).min(1.0);
        }
        pass.u.copy_from_slice(b2);
        for (&y, l2) in pass.y.iter().zip(l2.chunks_exact(N2)) {
            pass.u.iter_mut().zip(l2).for_each(|(u, w)| *u += y * w);
        }
        out = b3[0];
        for (u, w) in pass.u.iter().zip(l3) {
            out += u.clamp(0.0, 1.0) * w;
        }
    } else {
        out = head[2 * H];
        for side in 0..2 {
            let mut parts = [0.0; 16];
            let weights = &head[side * H..][..H];
            for (s, w) in pass.sums[side]
                .chunks_exact(16)
                .zip(weights.chunks_exact(16))
            {
                for i in 0..16 {
                    let on = s[i].clamp(0.0, 1.0);
                    parts[i] += on * on * w[i];
                }
            }
            out += parts.iter().sum::<f32>();
        }
    }
    row.plain + out * SCALE
}

fn backward(w: &[f32], shape: Shape, row: &Row, pass: &mut Pass, slope: &mut [f32]) {
    let value = forward(w, shape, row, pass);
    let guess = sigmoid(value / WIDTH);
    let pull = 2.0 * (guess - row.target) * guess * (1.0 - guess) * SCALE / WIDTH;
    let at = shape.l1() + usize::from(row.stage) * shape.head();
    let head = &w[at..][..shape.head()];
    let mut back = [[0.0f32; H]; 2];
    {
        let g = &mut slope[at..][..shape.head()];
        if shape.deep {
            let (l1, rest) = head.split_at(H * N1);
            let (_, rest) = rest.split_at(N1);
            let (l2, rest) = rest.split_at(2 * N1 * N2);
            let (_, rest) = rest.split_at(N2);
            let (l3, _) = rest.split_at(N2);
            let (g1, rest) = g.split_at_mut(H * N1);
            let (gb1, rest) = rest.split_at_mut(N1);
            let (g2, rest) = rest.split_at_mut(2 * N1 * N2);
            let (gb2, rest) = rest.split_at_mut(N2);
            let (g3, gb3) = rest.split_at_mut(N2);
            gb3[0] += pull;
            let mut du = [0.0; N2];
            for i in 0..N2 {
                g3[i] += pull * pass.u[i].clamp(0.0, 1.0);
                if pass.u[i] > 0.0 && pass.u[i] < 1.0 {
                    du[i] = pull * l3[i];
                }
                gb2[i] += du[i];
            }
            let mut dy = [0.0; 2 * N1];
            for j in 0..2 * N1 {
                let (l2, g2) = (&l2[j * N2..][..N2], &mut g2[j * N2..][..N2]);
                let mut sum = 0.0;
                for i in 0..N2 {
                    g2[i] += du[i] * pass.y[j];
                    sum += du[i] * l2[i];
                }
                dy[j] = sum;
            }
            let mut dz = [0.0; N1];
            for i in 0..N1 {
                let z = pass.z[i];
                if z > 0.0 && z < 1.0 {
                    dz[i] += dy[i];
                }
                if z * z < 1.0 {
                    dz[i] += dy[N1 + i] * 2.0 * z;
                }
                gb1[i] += dz[i];
            }
            for side in 0..2 {
                let (a, b) = pass.sums[side].split_at(H / 2);
                for i in 0..H / 2 {
                    let j = side * H / 2 + i;
                    let p = pass.p[j];
                    let alive = |x: f32| x > 0.0 && x < 1.0;
                    let (ca, cb) = (a[i].clamp(0.0, 1.0), b[i].clamp(0.0, 1.0));
                    if ca == 0.0 && cb == 0.0 {
                        continue;
                    }
                    let l1 = &l1[j * N1..][..N1];
                    let mut dp = 0.0;
                    if p != 0.0 {
                        let g1 = &mut g1[j * N1..][..N1];
                        for k in 0..N1 {
                            g1[k] += dz[k] * p;
                            dp += dz[k] * l1[k];
                        }
                    } else {
                        for k in 0..N1 {
                            dp += dz[k] * l1[k];
                        }
                    }
                    if alive(a[i]) {
                        back[side][i] = dp * cb;
                    }
                    if alive(b[i]) {
                        back[side][H / 2 + i] = dp * ca;
                    }
                }
            }
        } else {
            g[2 * H] += pull;
            for side in 0..2 {
                let g = &mut g[side * H..][..H];
                let head = &head[side * H..][..H];
                for i in 0..H {
                    let sum = pass.sums[side][i];
                    let on = sum.clamp(0.0, 1.0);
                    g[i] += pull * on * on;
                    back[side][i] = if sum < 1.0 {
                        pull * head[i] * 2.0 * on
                    } else {
                        0.0
                    };
                }
            }
        }
    }
    for side in 0..2 {
        let back = &back[side];
        let into = |slope: &mut [f32]| slope.iter_mut().zip(back).for_each(|(s, b)| *s += b);
        into(&mut slope[shape.bias()..][..H]);
        let (at, n) = planes(shape, row.king[side]);
        for &f in &row.on[side][..usize::from(row.count)] {
            for plane in &at[..n] {
                into(&mut slope[(plane * 1260 + usize::from(f)) * H..][..H]);
            }
        }
    }
}

/// `lab <số nhóm Tướng> <0|1 sâu> <0|1 quân mạnh> <vòng> <bước học> <lô> <phần dữ liệu> <tệp...>`
pub fn run(args: &[&str]) -> Result<()> {
    let [kings, deep, heavy, epochs, rate, batch, every, files @ ..] = args else {
        return Err("thiếu số".into());
    };
    let shape = Shape {
        kings: kings.parse()?,
        deep: *deep == "1",
        heavy: *heavy == "1",
    };
    let (epochs, top, batch): (usize, f32, usize) =
        (epochs.parse()?, rate.parse()?, batch.parse()?);
    let every: usize = every.parse()?;
    let mut data = Vec::new();
    let mut held = Vec::new();
    for (i, file) in files.iter().enumerate() {
        let bytes = fs::read(file)?;
        // Tệp cuối để riêng.
        if i + 1 == files.len() {
            held = bytes;
        } else {
            data.extend(bytes);
        }
    }
    let total = data.len() / BYTES / every;
    let held: Vec<Row> = held
        .chunks_exact(BYTES)
        .map(|b| row(b, shape, false))
        .collect();
    println!("{total} thế, để riêng {}", held.len());
    let threads = cores();
    let size = shape.size();
    let mut below = random(7);
    let mut some = |most: f32| (below(2_001) as f32 / 1_000.0 - 1.0) * most;
    let mut w: Vec<f32> = (0..size).map(|_| some(0.1)).collect();
    if shape.kings > 1 {
        w[1260 * H..shape.ft()].fill(0.0);
    }
    w[shape.bias()..][..H].fill(if shape.deep { 0.5 } else { 0.3 });
    for stage in 0..STAGES {
        let head = &mut w[shape.l1() + stage * shape.head()..][..shape.head()];
        if shape.deep {
            // Mọi giai đoạn bắt đầu giống nhau.
            let mut below = random(11);
            let mut some = |most: f32| (below(2_001) as f32 / 1_000.0 - 1.0) * most;
            let (l1, rest) = head.split_at_mut(H * N1);
            let (b1, rest) = rest.split_at_mut(N1);
            let (l2, rest) = rest.split_at_mut(2 * N1 * N2);
            let (b2, rest) = rest.split_at_mut(N2);
            l1.iter_mut().for_each(|w| *w = some(0.15));
            b1.iter_mut().for_each(|w| *w = 0.1);
            l2.iter_mut().for_each(|w| *w = some(0.3));
            b2.iter_mut().for_each(|w| *w = 0.1);
            rest.fill(0.0);
            for w in &mut rest[..N2] {
                *w = some(0.1);
            }
        } else {
            head.fill(0.0);
        }
    }
    let loss = |w: &[f32]| -> f64 {
        let part = held.len().div_ceil(threads);
        let total: f64 = thread::scope(|scope| {
            let parts: Vec<_> = held
                .chunks(part)
                .map(|rows| {
                    scope.spawn(move || {
                        let mut pass = new_pass();
                        rows.iter()
                            .map(|r| {
                                let guess = sigmoid(forward(w, shape, r, &mut pass) / WIDTH);
                                f64::from((guess - r.target).powi(2))
                            })
                            .sum::<f64>()
                    })
                })
                .collect();
            parts
                .into_iter()
                .map(|p| p.join().unwrap_or(f64::NAN))
                .sum()
        });
        total / held.len() as f64
    };
    println!("đầu: {:.6}", loss(&w));
    let started = Instant::now();
    let (mut speed, mut var) = (vec![0.0f32; size], vec![0.0f32; size]);
    let mut slopes = vec![vec![0.0f32; size]; threads];
    let steps = (total / batch * epochs).max(1);
    let mut pick = random(99);
    for step in 0..steps {
        let seeds: Vec<u64> = (0..threads).map(|_| pick(usize::MAX) as u64).collect();
        let share = batch / threads;
        thread::scope(|scope| {
            for (seed, slope) in seeds.into_iter().zip(&mut slopes) {
                let (w, data) = (&w, &data);
                scope.spawn(move || {
                    slope.fill(0.0);
                    let mut below = random(seed);
                    let mut pass = new_pass();
                    for _ in 0..share {
                        let at = below(total) * every;
                        let flip = below(1 << 20) >= 1 << 19;
                        let row = row(&data[at * BYTES..][..BYTES], shape, flip);
                        backward(w, shape, &row, &mut pass, slope);
                    }
                });
            }
        });
        let done = step as f32 / steps as f32;
        let t = step as i32 + 1;
        let rate = top * (0.02 + 0.49 * (1.0 + (done * std::f32::consts::PI).cos()));
        let rate = rate * (1.0 - 0.999f32.powi(t)).sqrt() / (1.0 - 0.9f32.powi(t));
        let count = (share * threads) as f32;
        let part = size.div_ceil(threads);
        let slopes = &slopes;
        let ft = shape.ft() + H;
        thread::scope(|scope| {
            let chunks = w
                .chunks_mut(part)
                .zip(speed.chunks_mut(part))
                .zip(var.chunks_mut(part))
                .enumerate();
            for (i, ((w, v), s)) in chunks {
                scope.spawn(move || {
                    let from = i * part;
                    let mut sum = vec![0.0f32; w.len()];
                    for slope in slopes {
                        let slope = &slope[from..][..w.len()];
                        sum.iter_mut().zip(slope).for_each(|(a, b)| *a += b);
                    }
                    for (((w, g), v), s) in w.iter_mut().zip(&sum).zip(v).zip(s) {
                        let g = *g / count;
                        *v = 0.9 * *v + 0.1 * g;
                        *s = 0.999 * *s + 0.001 * g * g;
                        *w -= rate * *v / (s.sqrt() + 1e-8);
                    }
                    let inner = ft.saturating_sub(from).min(w.len());
                    w[..inner]
                        .iter_mut()
                        .for_each(|w| *w = w.clamp(-MOST, MOST));
                });
            }
        });
        if (step + 1) % (steps / (2 * epochs)).max(1) == 0 {
            println!(
                "vòng {:.1}: {:.6}, {:.0?}",
                (step + 1) as f32 * batch as f32 / total as f32,
                loss(&w),
                started.elapsed()
            );
        }
    }
    Ok(())
}

fn new_pass() -> Pass {
    Pass {
        sums: [[0.0; H]; 2],
        p: [0.0; H],
        z: [0.0; N1],
        y: [0.0; 2 * N1],
        u: [0.0; N2],
    }
}
