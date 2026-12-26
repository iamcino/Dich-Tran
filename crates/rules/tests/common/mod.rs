//! Bộ sinh nước thứ hai, chỉ dùng để đối chiếu. Cố ý không gọi mã của `src/`
//! và dùng cách khác: hỏi từng cặp ô "quân này có đi được tới đó không".
#![allow(dead_code)]

use dt_rules::{Color, Position};

type Grid = [[i8; 9]; 10];

pub struct Oracle {
    grid: Grid,
    red: bool,
}

impl Oracle {
    pub fn new(pos: &Position) -> Self {
        let mut grid = [[0; 9]; 10];
        for (i, &cell) in pos.board().iter().enumerate() {
            grid[i / 9][i % 9] = cell;
        }
        Self {
            grid,
            red: pos.turn() == Color::Red,
        }
    }

    pub fn legal(&self) -> Vec<String> {
        let mut out = Vec::new();
        for (from, to) in pairs(&self.grid, self.red) {
            if !check(&after(&self.grid, from, to), self.red) {
                out.push(format!("{}{}", name(from), name(to)));
            }
        }
        out.sort();
        out
    }

    pub fn in_check(&self) -> bool {
        check(&self.grid, self.red)
    }
}

pub fn perft(pos: &Position, depth: u32) -> u64 {
    let start = Oracle::new(pos);
    count(&start.grid, start.red, depth)
}

fn count(grid: &Grid, red: bool, depth: u32) -> u64 {
    if depth == 0 {
        return 1;
    }
    pairs(grid, red)
        .into_iter()
        .map(|(from, to)| after(grid, from, to))
        .filter(|next| !check(next, red))
        .map(|next| count(&next, !red, depth - 1))
        .sum()
}

type Spot = (i32, i32);

fn name((r, c): Spot) -> String {
    format!("{}{}", (b'a' + c as u8) as char, 9 - r)
}

fn at(grid: &Grid, (r, c): Spot) -> i8 {
    grid[r as usize][c as usize]
}

fn after(grid: &Grid, from: Spot, to: Spot) -> Grid {
    let mut next = *grid;
    next[to.0 as usize][to.1 as usize] = at(grid, from);
    next[from.0 as usize][from.1 as usize] = 0;
    next
}

fn spots() -> impl Iterator<Item = Spot> {
    (0..10).flat_map(|r| (0..9).map(move |c| (r, c)))
}

fn mine(cell: i8, red: bool) -> bool {
    cell != 0 && (cell > 0) == red
}

fn pairs(grid: &Grid, red: bool) -> Vec<(Spot, Spot)> {
    let mut out = Vec::new();
    for from in spots().filter(|&s| mine(at(grid, s), red)) {
        for to in spots() {
            if from != to && !mine(at(grid, to), red) && reaches(grid, from, to) {
                out.push((from, to));
            }
        }
    }
    out
}

/// Số quân nằm giữa hai ô cùng hàng hoặc cùng cột.
fn between(grid: &Grid, a: Spot, b: Spot) -> usize {
    spots()
        .filter(|&s| s != a && s != b && at(grid, s) != 0)
        .filter(|&(r, c)| {
            (a.0.min(b.0)..=a.0.max(b.0)).contains(&r) && (a.1.min(b.1)..=a.1.max(b.1)).contains(&c)
        })
        .count()
}

fn reaches(grid: &Grid, from: Spot, to: Spot) -> bool {
    let cell = at(grid, from);
    let red = cell > 0;
    let (dr, dc) = (to.0 - from.0, to.1 - from.1);
    let (ar, ac) = (dr.abs(), dc.abs());
    let straight = dr == 0 || dc == 0;
    let palace = (3..=5).contains(&to.1) && if red { to.0 >= 7 } else { to.0 <= 2 };
    let middle = ((from.0 + to.0) / 2, (from.1 + to.1) / 2);
    match cell.abs() {
        1 => {
            let flying = dc == 0 && at(grid, to) == -cell && between(grid, from, to) == 0;
            flying || (palace && ar + ac == 1)
        }
        2 => palace && ar == 1 && ac == 1,
        3 => ar == 2 && ac == 2 && (to.0 >= 5) == red && at(grid, middle) == 0,
        4 => {
            let leg = if ar == 2 {
                (middle.0, from.1)
            } else {
                (from.0, middle.1)
            };
            ar * ac == 2 && at(grid, leg) == 0
        }
        5 => straight && between(grid, from, to) == 0,
        6 => straight && between(grid, from, to) == usize::from(at(grid, to) != 0),
        7 => {
            let step = if red { -1 } else { 1 };
            let crossed = (from.0 <= 4) == red;
            (dr == step && dc == 0) || (crossed && dr == 0 && ac == 1)
        }
        _ => unreachable!(),
    }
}

/// Có quân địch nào đi được vào ô Tướng không.
fn check(grid: &Grid, red: bool) -> bool {
    let general = if red { 1 } else { -1 };
    let king = spots()
        .find(|&s| at(grid, s) == general)
        .expect("còn Tướng");
    spots().any(|s| mine(at(grid, s), !red) && reaches(grid, s, king))
}
