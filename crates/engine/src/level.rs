use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::search::Limits;

/// Mức chơi. Khác nhau ở ngân sách nút, nên cùng thế cờ thì máy nào cũng ra cùng nước,
/// trừ khi hết thời gian trước.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Level {
    Easy,
    Medium,
    Hard,
}

impl Level {
    pub const ALL: [Self; 3] = [Self::Easy, Self::Medium, Self::Hard];

    pub fn as_str(self) -> &'static str {
        match self {
            Level::Easy => "easy",
            Level::Medium => "medium",
            Level::Hard => "hard",
        }
    }

    pub fn limits(self) -> Limits {
        let (nodes, ms) = match self {
            Level::Easy => (1_500, 1_000),
            Level::Medium => (20_000, 2_000),
            Level::Hard => (2_000_000, 5_000),
        };
        Limits {
            nodes,
            time: Some(Duration::from_millis(ms)),
            ..Limits::default()
        }
    }
}
