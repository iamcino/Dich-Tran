//! Tìm đường: đi thử mỗi nước đáng xét tới tận trung cuộc sau hay tàn cuộc, rồi đứng ở ghế bên hóa ra
//! thua mà lùi về, tìm chỗ cuối cùng họ còn nước giữ được và đi lại từ đó. Bên kia thua thì tới lượt bên
//! kia. Cứ thế hai ghế thay nhau sửa đường, tới khi bên thua không còn chỗ nào để sửa.
//!
//! Cách tìm chính nhìn mọi nhánh nhưng chỉ sâu chừng ấy lượt. Ở đây nhìn một đường mà xa gấp mấy lần, nên
//! thấy được những thế kém dần từng chút mà cách tìm chính chưa thấy.

use dt_rules::Move;

use crate::{
    Report,
    search::{MATE_BOUND, Run},
};

/// Xét kỹ nhiều nhất chừng này nước.
const CHOICES: usize = 4;
/// Bên thua lùi xa nhất chừng này lượt của mình trong một lần sửa.
const LOOKS: usize = 8;
/// Đã hơn kém từng này thì khỏi đi tiếp.
const OVER: i32 = 700;
/// Nước còn giữ được khi kém lúc đầu không quá chừng này.
const HOLD: i32 = 25;

/// Một đường đi thử từ thế trên bàn. Điểm nhìn từ bên đi ở gốc.
struct Path {
    moves: Vec<Move>,
    /// `scores[i]` là điểm trước khi đi `moves[i]`; phần tử cuối là điểm ở cuối đường.
    scores: Vec<i32>,
    /// Hai bên không còn chỗ nào để sửa.
    settled: bool,
}

impl Path {
    /// Nửa là điểm nhìn từ đầu, nửa là điểm ở cuối đường.
    fn worth(&self) -> i32 {
        let end = self.scores.last().copied().unwrap_or(0).clamp(-OVER, OVER);
        (self.scores[1] + end) / 2
    }
}

impl Run<'_> {
    /// Đổi `report` sang nước có đường đi xa tốt hơn hẳn, nếu có.
    pub(crate) fn find_path(&mut self, report: &mut Report) {
        let tune = self.options().tune;
        let (best, value, depth) = (report.pv[0], report.value, report.depth as i32);
        if value.abs() > OVER || depth < 6 {
            return;
        }
        let floor = value - tune.path_margin;
        let mut ranked: Vec<(i32, Move)> = Vec::new();
        for mv in self.position().legal_moves() {
            if mv != best && self.reaches(&[mv], depth - 5, floor) {
                self.play(mv);
                let score = -self.worth((depth - 5).max(1), -value - 100, 1 - floor, 1);
                self.undo();
                ranked.push((score, mv));
            }
        }
        ranked.sort_by_key(|&(score, _)| -score);
        let mut choices = vec![best];
        for (_, mv) in ranked.into_iter().take(2 * CHOICES) {
            if choices.len() < CHOICES && self.reaches(&[mv], depth - 2, floor) {
                choices.push(mv);
            }
        }
        if choices.len() < 2 || self.out_of_time() {
            return;
        }
        let mut paths: Vec<Path> = Vec::new();
        for &mv in &choices {
            let mut path = Path {
                moves: vec![mv],
                scores: vec![value],
                settled: false,
            };
            self.follow_path(&mut path);
            paths.push(path);
        }
        while !self.out_of_time() && paths.iter().any(|path| !path.settled) {
            for path in paths.iter_mut().filter(|path| !path.settled) {
                self.mend(path);
            }
        }
        // Hết giờ khi đang đi dở thì những đường đã xong vẫn dùng được.
        if paths.iter().any(|path| path.scores.len() < 2) {
            return;
        }
        let mark = paths[0].worth();
        let Some((gain, mv)) = paths
            .iter()
            .zip(&choices)
            .skip(1)
            .map(|(path, &mv)| (path.worth() - mark, mv))
            .max_by_key(|&(gain, _)| gain)
        else {
            return;
        };
        if gain >= tune.path_least {
            report.pv = vec![mv];
            report.value = value;
        }
    }

    /// Đi tiếp từ cuối đường, cả hai bên nhìn nông, tới khi đủ xa, ngã ngũ hoặc hết ván.
    fn follow_path(&mut self, path: &mut Path) {
        let tune = self.options().tune;
        for &mv in &path.moves {
            self.play(mv);
        }
        while !self.out_of_time() {
            let ply = path.moves.len();
            let seat = if ply.is_multiple_of(2) { 1 } else { -1 };
            let (score, next) = self.glimpse(tune.path_depth, ply);
            if self.out_of_time() {
                break;
            }
            path.scores.push(seat * score);
            let Some(mv) = next else { break };
            let ended = self.position().repetitions() > 1;
            if ply >= tune.path_far as usize || score.abs() > OVER || ended {
                break;
            }
            path.moves.push(mv);
            self.play(mv);
        }
        // Hết giờ giữa chừng thì bỏ nước chưa có điểm.
        for _ in 0..path.moves.len() {
            self.undo();
        }
        path.moves
            .truncate(path.scores.len().saturating_sub(1).max(1));
    }

    /// Điểm và nước hay nhất của bên đến lượt khi nhìn `depth` lượt.
    fn glimpse(&mut self, depth: i32, ply: usize) -> (i32, Option<Move>) {
        let score = self.worth(depth, -MATE_BOUND * 2, MATE_BOUND * 2, ply);
        let next = self.line_at(ply);
        let legal = |mv: &Move| self.position().legal_moves().contains(mv);
        (score, next.filter(legal))
    }

    /// Bên thua ở cuối đường lùi về, tìm chỗ cuối cùng còn nước giữ được, rồi đi lại từ đó.
    fn mend(&mut self, path: &mut Path) {
        let tune = self.options().tune;
        let (first, last) = (path.scores[1], path.scores[path.scores.len() - 1]);
        let ours = last < first;
        let sign = if ours { 1 } else { -1 };
        // Nước đầu tiên là nước đang xét nên không sửa.
        let seats: Vec<usize> = (1..path.moves.len())
            .rev()
            .filter(|i| i.is_multiple_of(2) == ours)
            .take(LOOKS)
            .collect();
        if (last - first).abs() < HOLD {
            path.settled = true;
            return;
        }
        for &mv in &path.moves {
            self.play(mv);
        }
        let mut at = path.moves.len();
        let mut found = None;
        for i in seats {
            while at > i {
                self.undo();
                at -= 1;
            }
            let (score, mv) = self.glimpse(tune.path_depth + 2, i);
            if self.out_of_time() {
                break;
            }
            let holds = score >= sign * first - HOLD;
            if let Some(mv) = mv.filter(|&mv| mv != path.moves[i] && holds) {
                found = Some((i, mv, sign * score));
                break;
            }
        }
        for _ in 0..at {
            self.undo();
        }
        let Some((i, mv, score)) = found else {
            path.settled = true;
            return;
        };
        let mut other = Path {
            moves: path.moves[..i].to_vec(),
            scores: path.scores[..=i].to_vec(),
            settled: false,
        };
        other.moves.push(mv);
        other.scores[i] = score;
        self.follow_path(&mut other);
        if other.scores.len() > i + 1 {
            *path = other;
        }
    }
}
