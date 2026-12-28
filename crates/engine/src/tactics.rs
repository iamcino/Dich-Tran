//! Các thế có đòn chiếu hết mà engine gốc thấy nhanh. Bản đánh giá mới không được mù trước chúng.

use std::sync::Arc;

use dt_rules::{Pace, Position, Ruleset, Terms};

use crate::{CancelToken, Finish, Limits, Net, Searcher, mate_distance, service::search_options};

/// Mỗi dòng một FEN. Nguồn và cách chọn ở `puzzles/README.md`.
const POSITIONS: &str = include_str!("../puzzles/tactics.txt");

/// Số thế mà bản đánh giá này tìm ra chiếu hết. Engine gốc cần tối đa 5.000 nút mỗi thế, nên cho
/// dư nhiều lần để chỉ bắt lỗi thật.
pub(crate) fn solved(net: Option<&Arc<Net>>, nodes: u64) -> usize {
    let mut searcher = Searcher::maybe_with_net(8 << 20, net);
    let terms = Terms::new(Ruleset::CasualV1, Pace::Standard);
    let limits = Limits {
        nodes,
        ..Limits::default()
    };
    let options = search_options(net);
    let cancel = CancelToken::default();
    let mut finds_mate = |fen: &str| {
        let pos = Position::from_fen(fen).expect("tệp kèm engine luôn đúng");
        let finish = searcher.search(&pos, terms, limits, options, &cancel, |_| {});
        matches!(finish, Finish::Best { report, .. }
            if report.value > 0 && mate_distance(report.value).is_some())
    };
    POSITIONS.lines().filter(|fen| finds_mate(fen)).count()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_hand_written_evaluation_sees_them_all() {
        assert_eq!(solved(None, 5_000), POSITIONS.lines().count());
    }

    #[test]
    fn the_bundled_model_sees_them_all() {
        let model = crate::Model::bundled();
        assert_eq!(solved(model.net(), 40_000), POSITIONS.lines().count());
    }
}
