use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::search::Limits;

/// Mức chơi. Với ván mới, bốn mức đầu chỉ nói người chơi được giữ ở chừng bao nhiêu phần số điểm,
/// còn máy tự chọn sức theo họ, xem [`Level::wanted`]. Kiện tướng luôn dùng hết sức.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Level {
    Easy,
    Medium,
    Hard,
    /// Theo người chơi: nương tay nhiều với người mới, ít dần khi họ lên tay.
    Auto,
    Master,
}

/// Số nút không máy nào tìm hết trong thời gian của một nước.
const UNREACHABLE: u64 = 1_000_000_000;

impl Level {
    pub const ALL: [Self; 5] = [
        Self::Easy,
        Self::Medium,
        Self::Hard,
        Self::Auto,
        Self::Master,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Level::Easy => "easy",
            Level::Medium => "medium",
            Level::Hard => "hard",
            Level::Auto => "auto",
            Level::Master => "master",
        }
    }

    /// Người chơi có `points` điểm thì nên được chừng bao nhiêu phần trăm số điểm trước máy. Kiện
    /// tướng không giữ tỉ lệ nào.
    ///
    /// Cao hơn 50 thì máy ngồi dưới sức người chơi một chút, để họ thắng nhiều hơn thua mà ván vẫn
    /// giằng co.
    pub fn wanted(self, points: i32) -> Option<u32> {
        match self {
            Level::Easy => Some(70),
            Level::Medium => Some(58),
            Level::Hard => Some(48),
            // Từ 66 ở người mới xuống 52 ở người có 1.800 điểm.
            Level::Auto => Some((66 - points.clamp(400, 1_800) / 100 + 4).clamp(52, 66) as u32),
            Level::Master => None,
        }
    }

    /// Ngân sách khi không chỉnh theo người chơi: gợi ý, giải thế, đo độ khó của kho thế, và những
    /// ván đã tạo từ trước khi có cách chỉnh. Đừng đổi, vì thang điểm đo bằng các số này.
    pub fn limits(self) -> Limits {
        let (nodes, ms) = match self {
            Level::Easy => (600, 1_000),
            Level::Medium | Level::Auto => (20_000, 2_000),
            Level::Hard | Level::Master => (UNREACHABLE, 5_000),
        };
        Limits {
            nodes,
            time: Some(Duration::from_millis(ms)),
            ..Limits::default()
        }
    }
}
