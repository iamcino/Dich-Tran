use std::{
    fmt,
    num::NonZeroU32,
    time::{Duration, Instant},
};

use dt_protocol::Side;
use serde::{Deserialize, Serialize};

/// Giá trị của trường `reason` khi thua vì hết giờ.
pub const REASON_TIMEOUT: &str = "timeout";

/// Thời gian gốc của mỗi bên và số giây cộng sau mỗi nước đi.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TimeControl {
    pub base_s: NonZeroU32,
    pub increment_s: u32,
}

impl TimeControl {
    /// Cờ tiêu chuẩn: 60 phút, cộng 30 giây.
    pub const STANDARD: Self = Self::minutes(60, 30);
    /// Cờ nhanh: 10 phút, cộng 5 giây.
    pub const RAPID: Self = Self::minutes(10, 5);
    /// Cờ chớp: 5 phút, cộng 3 giây.
    pub const BLITZ: Self = Self::minutes(5, 3);

    const fn minutes(base: u32, increment_s: u32) -> Self {
        Self {
            base_s: NonZeroU32::new(base * 60).unwrap(),
            increment_s,
        }
    }

    /// Cờ nhanh theo CXA 27.2: mỗi bên không quá 15 phút, gồm cả cờ chớp.
    pub fn is_rapid(self) -> bool {
        self.base_s.get() <= 15 * 60
    }

    fn base(self) -> Duration {
        Duration::from_secs(self.base_s.get().into())
    }

    fn increment(self) -> Duration {
        Duration::from_secs(self.increment_s.into())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClockError {
    /// Đồng hồ đang dừng nên không nhận nước đi.
    Stopped,
    /// Bên này đã hết giờ.
    TimedOut(Side),
}

impl fmt::Display for ClockError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            ClockError::Stopped => "đồng hồ đang dừng",
            ClockError::TimedOut(Side::Red) => "Đỏ đã hết giờ",
            ClockError::TimedOut(Side::Black) => "Đen đã hết giờ",
        })
    }
}

impl std::error::Error for ClockError {}

/// Trạng thái ghi xuống đĩa. Không giữ mốc đang chạy, nên đọc lên luôn là đồng hồ dừng.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SavedClock {
    pub control: TimeControl,
    pub red_ms: u64,
    pub black_ms: u64,
    pub turn: Side,
}

/// Đồng hồ hai bên. Không tự đọc giờ hệ thống: nơi gọi truyền `now`.
///
/// Mọi thao tác trả lỗi đều giữ nguyên đồng hồ. Kiểu này là `Copy`, nên Host có thể
/// sửa trên bản sao, ghi giao dịch xong mới thay bản đang dùng.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Clock {
    control: TimeControl,
    /// Thời gian còn lại tính tới `running_since`, Đỏ trước Đen sau.
    left: [Duration; 2],
    turn: Side,
    running_since: Option<Instant>,
}

impl Clock {
    /// Đồng hồ đầy giờ và đang dừng. Gọi [`Clock::start`] khi ván bắt đầu.
    pub fn new(control: TimeControl, turn: Side) -> Self {
        Self {
            control,
            left: [control.base(); 2],
            turn,
            running_since: None,
        }
    }

    pub fn control(&self) -> TimeControl {
        self.control
    }

    /// Bên đang bị tính giờ, hoặc sẽ bị tính giờ khi đồng hồ chạy lại.
    pub fn turn(&self) -> Side {
        self.turn
    }

    pub fn is_running(&self) -> bool {
        self.running_since.is_some()
    }

    pub fn remaining(&self, side: Side, now: Instant) -> Duration {
        let left = self.left[index(side)];
        match self.running_since {
            Some(since) if side == self.turn => {
                left.saturating_sub(now.saturating_duration_since(since))
            }
            _ => left,
        }
    }

    /// Bên đã hết giờ, `None` khi cả hai còn giờ.
    pub fn timed_out(&self, now: Instant) -> Option<Side> {
        [self.turn, opposite(self.turn)]
            .into_iter()
            .find(|&side| self.remaining(side, now).is_zero())
    }

    /// Lúc bên đang đi sẽ hết giờ, để Host hẹn giờ. `None` khi đồng hồ dừng.
    pub fn deadline(&self) -> Option<Instant> {
        self.running_since?.checked_add(self.left[index(self.turn)])
    }

    /// Cho đồng hồ chạy, cả lúc bắt đầu lẫn sau khi tạm dừng. Đang chạy thì không đổi gì.
    pub fn start(&mut self, now: Instant) -> Result<(), ClockError> {
        self.check_time(now)?;
        self.running_since.get_or_insert(now);
        Ok(())
    }

    /// Dừng cả hai đồng hồ, dùng khi tạm dừng hoặc hết ván. Không cộng giây.
    pub fn stop(&mut self, now: Instant) -> Result<(), ClockError> {
        self.check_time(now)?;
        self.settle(now);
        self.running_since = None;
        Ok(())
    }

    /// Bên đang đi vừa đi xong: trừ giờ, cộng giây rồi chuyển lượt.
    pub fn press(&mut self, now: Instant) -> Result<(), ClockError> {
        if !self.is_running() {
            return Err(ClockError::Stopped);
        }
        self.check_time(now)?;
        self.settle(now);
        let left = &mut self.left[index(self.turn)];
        *left = left.saturating_add(self.control.increment());
        self.turn = opposite(self.turn);
        Ok(())
    }

    /// Đặt lại lượt sau khi hoãn nước. Giờ đã dùng không được trả lại và không cộng giây.
    pub fn set_turn(&mut self, turn: Side, now: Instant) -> Result<(), ClockError> {
        self.check_time(now)?;
        self.settle(now);
        self.turn = turn;
        Ok(())
    }

    /// Ảnh chụp tại `now` để ghi cùng giao dịch của ván. Phần lẻ dưới 1 ms được làm tròn lên.
    pub fn save(&self, now: Instant) -> SavedClock {
        let ms = |side| {
            let nanos = self.remaining(side, now).as_nanos();
            u64::try_from(nanos.div_ceil(1_000_000)).unwrap_or(u64::MAX)
        };
        SavedClock {
            control: self.control,
            red_ms: ms(Side::Red),
            black_ms: ms(Side::Black),
            turn: self.turn,
        }
    }

    fn check_time(&self, now: Instant) -> Result<(), ClockError> {
        self.timed_out(now)
            .map_or(Ok(()), |side| Err(ClockError::TimedOut(side)))
    }

    /// Trừ phần giờ đã chạy và lấy `now` làm mốc mới.
    fn settle(&mut self, now: Instant) {
        self.left[index(self.turn)] = self.remaining(self.turn, now);
        // Giữ mốc cũ nếu `now` đi lùi, để không trừ hai lần cùng một khoảng.
        self.running_since = self.running_since.map(|since| since.max(now));
    }
}

impl From<SavedClock> for Clock {
    fn from(saved: SavedClock) -> Self {
        Self {
            control: saved.control,
            left: [saved.red_ms, saved.black_ms].map(Duration::from_millis),
            turn: saved.turn,
            running_since: None,
        }
    }
}

fn index(side: Side) -> usize {
    match side {
        Side::Red => 0,
        Side::Black => 1,
    }
}

pub(crate) fn opposite(side: Side) -> Side {
    match side {
        Side::Red => Side::Black,
        Side::Black => Side::Red,
    }
}
