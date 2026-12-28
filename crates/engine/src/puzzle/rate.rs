use dt_protocol::puzzle::Difficulty;
use dt_rules::{Position, Ruleset, Terms};

use crate::{CancelToken, Finish, Level, Limits, Options, Report, Searcher, mate_distance};

/// Dài hơn chừng này nước thì không bao giờ là dễ, dù engine thấy ngay.
const EASY_MOVES: u32 = 3;

/// Độ khó của một thế thắng, đo bằng công sức để engine tự thấy đường thắng.
///
/// Dễ khi thấy được trong ngân sách của máy mức Dễ, vừa khi trong ngân sách của mức Vừa, còn lại
/// là khó. Đếm bằng nút nên máy nào cũng ra như nhau. Chỉ dùng khi soạn kho, kết quả ghi vào tệp:
/// engine đổi thì độ khó, và điểm người chơi đã có, không đổi theo.
///
/// Dùng hàm đánh giá gốc, vì bộ đánh giá học được còn thay đổi.
pub fn rate(pos: &Position, moves: u32) -> Difficulty {
    let budget = |level: Level| level.limits().nodes;
    let mut seen = None;
    let mut look = |report: &Report| {
        if report.value > 0 && mate_distance(report.value).is_some() {
            seen.get_or_insert(report.nodes);
        }
    };
    let limits = Limits {
        nodes: budget(Level::Medium),
        ..Limits::default()
    };
    let terms = Terms::new(Ruleset::CasualV1, dt_rules::Pace::Standard);
    let cancel = CancelToken::default();
    let options = Options::default();
    let end = Searcher::new(8 << 20).search(pos, terms, limits, options, &cancel, &mut look);
    if let Finish::Best { report, .. } = &end {
        look(report);
    }
    match seen {
        Some(nodes) if nodes <= budget(Level::Easy) && moves <= EASY_MOVES => Difficulty::Easy,
        Some(_) => Difficulty::Medium,
        None => Difficulty::Hard,
    }
}
