//! `scoring-v2`: đổi kết quả phân tích thành điểm nước đi, điểm Giải thế và mức luyện tập.
//!
//! Chỉ có công thức, không tìm kiếm. Đổi bất cứ số nào ở đây thì phải đổi [`SCORING_VERSION`],
//! vì điểm của hai phiên bản không cộng chung được. Cách chọn các số ở `README.md`, mục "Chấm điểm".

use dt_protocol::{
    analysis::MoveClass,
    puzzle::{Difficulty, HintLevel},
};

pub const SCORING_VERSION: &str = "scoring-v2";

/// Mất chừng này điểm thì chất lượng nước đi còn 100/e, khoảng 37.
const TAU: f64 = 100.0;
/// Hơn chừng này là đã thắng rõ. Phần vượt không tính, để không trừ điểm người đang thắng chắc
/// mà chọn cách đơn giản hơn.
const DECIDED: i32 = 1_000;
/// Nước tốt nhất đã hơn hay kém chừng này, khoảng một Xe trừ một Mã nữa, thì ván coi như ngã ngũ.
/// Nước ở thế đó không vào điểm: đã thua đậm thì đi gì cũng không mất thêm, nên người đi bừa
/// lại được điểm cao.
const SETTLED: i32 = 600;

/// Số điểm mất đi khi chọn `played` thay vì `best`, cả hai nhìn từ người chơi.
pub fn loss(best: i32, played: i32) -> i32 {
    let clamp = |value: i32| value.clamp(-DECIDED, DECIDED);
    (clamp(best) - clamp(played)).max(0)
}

/// Thế còn tranh chấp thì nước đi mới nói lên trình độ. `best` nhìn từ người chơi.
pub fn contested(best: i32) -> bool {
    best.abs() < SETTLED
}

/// Chất lượng của một nước, 0 đến 100.
pub fn move_quality(loss: i32) -> u8 {
    quality(f64::from(loss))
}

/// Chất lượng của `moves` nước mất tổng cộng `loss` điểm, `None` khi chưa có nước nào.
///
/// Đây là trung bình nhân của chất lượng từng nước, nên một nước mất Xe không bị các nước dễ
/// che đi như khi lấy trung bình cộng.
pub fn mean_quality(moves: u32, loss: u32) -> Option<u8> {
    (moves > 0).then(|| quality(f64::from(loss) / f64::from(moves)))
}

fn quality(loss: f64) -> u8 {
    (100.0 * (-loss / TAU).exp()).round() as u8
}

/// Xếp loại theo số điểm mất, không âm. Một Tốt chưa qua sông là 90, một Mã là 430.
pub fn move_class(loss: i32) -> MoveClass {
    match loss {
        ..=10 => MoveClass::Best,
        11..=50 => MoveClass::Good,
        51..=120 => MoveClass::Inaccuracy,
        121..=300 => MoveClass::Mistake,
        _ => MoveClass::Blunder,
    }
}

/// Điểm tối đa của một thế.
pub fn max_points(difficulty: Difficulty) -> u32 {
    match difficulty {
        Difficulty::Easy => 100,
        Difficulty::Medium => 200,
        Difficulty::Hard => 300,
    }
}

/// Điểm của một lượt đã giải được mà chưa từng xem lời giải.
///
/// 70% cho việc đạt mục tiêu, 30% cho độ gọn, rồi nhân với hệ số trợ giúp. `shortest` là số nước
/// ít nhất đã chứng minh, `None` khi số nước không có nghĩa, như ở thế hòa.
pub fn puzzle_points(
    difficulty: Difficulty,
    shortest: Option<u32>,
    played: u32,
    hint: HintLevel,
) -> u32 {
    let thrift = shortest.map_or(1.0, |n| (f64::from(n) / f64::from(played.max(1))).min(1.0));
    let help = match hint {
        HintLevel::None => 1.0,
        HintLevel::Idea => 0.85,
        HintLevel::Move => 0.6,
    };
    (f64::from(max_points(difficulty)) * (0.7 + 0.3 * thrift) * help).round() as u32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quality_falls_with_loss() {
        assert_eq!([0, 50, 100, 2_000].map(move_quality), [100, 61, 37, 0]);
        assert_eq!(loss(30, 80), 0);
        assert_eq!(
            loss(4_000, 1_500),
            0,
            "đang thắng rõ thì cách nào cũng được"
        );
        assert_eq!(loss(100, -4_000), 1_100);
    }

    #[test]
    fn one_blunder_is_not_hidden_by_easy_moves() {
        assert_eq!(mean_quality(0, 0), None);
        assert_eq!(mean_quality(1, 50), Some(move_quality(50)));
        // Chín nước hoàn hảo và một nước mất Xe: trung bình cộng sẽ là 90.
        assert_eq!(mean_quality(10, 950), Some(39));
    }

    #[test]
    fn settled_positions_are_left_out() {
        assert!([-599, 0, 599].into_iter().all(contested));
        assert!(![-600, 600].into_iter().any(contested));
    }

    #[test]
    fn points_follow_the_formula() {
        use {Difficulty::*, HintLevel as Hint};
        assert_eq!(puzzle_points(Medium, Some(4), 4, Hint::None), 200);
        assert_eq!(puzzle_points(Medium, Some(4), 8, Hint::None), 170);
        assert_eq!(puzzle_points(Hard, Some(4), 4, Hint::Idea), 255);
        assert_eq!(puzzle_points(Easy, Some(4), 4, Hint::Move), 60);
        assert_eq!(puzzle_points(Hard, None, 40, Hint::None), 300);
        assert_eq!(puzzle_points(Easy, Some(4), 3, Hint::None), 100);
    }
}
