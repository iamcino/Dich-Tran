//! Engine tự nâng cấp ở nền, từ mọi ván đã xong trên máy này và từ ván tự đấu.

use std::{
    io,
    path::Path,
    sync::{mpsc, Arc, Weak},
    thread::{self, JoinHandle},
    time::Duration,
};

use dt_engine::{
    learn::{LearnError, Learner, ModelStore, Outcome, Plan, Played, Step},
    CancelToken, Model,
};
use dt_protocol::Snapshot;
use dt_rules::{Pace, Ruleset, Terms};

use crate::host::{Host, Result};

/// Học từ chừng này ván gần nhất là nhiều.
const MOST_GAMES: u32 = 2_000;
/// Nghỉ sau một đợt không hơn được bản cũ. Mỗi lần nữa thì nghỉ gấp đôi, tới `LONGEST_REST`.
const REST: Duration = Duration::from_secs(10 * 60);
const LONGEST_REST: Duration = Duration::from_secs(6 * 60 * 60);

impl Host {
    /// Các ván cờ tướng thường đã xong gần đây, bất kể hai bên là người hay máy, gồm cả ván của
    /// lượt giải thế. Không gồm cờ úp, vì engine chưa chơi cờ úp.
    pub fn played(&self) -> Result<Vec<Played>> {
        let saved = self.call(|w, _| Ok(w.store.finished(MOST_GAMES)?))?;
        let games = saved.iter().filter_map(|json| {
            let state = Snapshot::decode(json.as_bytes()).ok()?;
            Played::new(&state)
        });
        Ok(games.collect())
    }
}

/// Việc đang làm, để giao diện hiện cho người chơi nếu muốn.
#[derive(Clone, Debug)]
pub enum UpgradeEvent {
    Step(Step),
    /// Một đợt đã xong. `Promoted` thì Host đã dùng bản mới cho các ván mở sau đó.
    Round(Outcome),
    /// Không đọc hay ghi được dữ liệu. Sẽ tự thử lại sau.
    Failed(String),
}

/// Engine tự nâng cấp suốt thời gian ứng dụng mở, bằng một luồng.
///
/// Bỏ giá trị này là dừng. Lần sau mở lại thì học tiếp từ chỗ dở.
pub struct AutoUpgrade {
    cancel: CancelToken,
    stop: Option<mpsc::Sender<()>>,
    worker: Option<JoinHandle<()>>,
}

impl AutoUpgrade {
    /// Cho Host dùng bản engine tốt nhất trong `dir`, rồi bắt đầu học.
    ///
    /// Mỗi thư mục chỉ được một tiến trình dùng một lúc.
    pub fn start(
        host: &Arc<Host>,
        dir: &Path,
        on_event: impl Fn(UpgradeEvent) + Send + Sync + 'static,
    ) -> Result<Self> {
        let plan = Plan::new(Terms::new(Ruleset::CasualV1, Pace::Standard), 1);
        Self::start_with(host, dir, plan, on_event)
    }

    /// Như [`AutoUpgrade::start`], với khối lượng mỗi đợt do nơi gọi chọn.
    pub fn start_with(
        host: &Arc<Host>,
        dir: &Path,
        plan: Plan,
        on_event: impl Fn(UpgradeEvent) + Send + Sync + 'static,
    ) -> Result<Self> {
        let store = ModelStore::open(dir.join("models")).map_err(io_error)?;
        host.use_model(store.load())?;
        let learner = Learner::open(dir.join("data"), store).map_err(io_error)?;
        let cancel = CancelToken::default();
        let (stop, stopped) = mpsc::channel();
        let runner = Runner {
            // Giữ yếu, để việc học không kéo dài đời của Host khi ứng dụng đóng.
            host: Arc::downgrade(host),
            learner,
            plan,
            cancel: cancel.clone(),
            stopped,
        };
        let worker = thread::Builder::new()
            .name("cino-learn".into())
            .stack_size(8 << 20)
            .spawn(move || runner.run(&on_event))
            .map_err(io_error)?;
        Ok(Self {
            cancel,
            stop: Some(stop),
            worker: Some(worker),
        })
    }
}

impl Drop for AutoUpgrade {
    fn drop(&mut self) {
        self.cancel.cancel();
        self.stop = None;
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

struct Runner {
    host: Weak<Host>,
    learner: Learner,
    plan: Plan,
    cancel: CancelToken,
    stopped: mpsc::Receiver<()>,
}

impl Runner {
    fn run(self, on_event: &(impl Fn(UpgradeEvent) + Sync)) {
        let mut rest = REST;
        while !self.cancel.is_cancelled() {
            match self.round(on_event) {
                Ok(None) => return,
                Ok(Some(outcome)) => {
                    let better = matches!(outcome, Outcome::Promoted(_));
                    on_event(UpgradeEvent::Round(outcome));
                    if better {
                        rest = REST;
                        continue;
                    }
                }
                Err(e) => on_event(UpgradeEvent::Failed(e)),
            }
            // Nơi gửi chỉ đóng khi bị bảo dừng.
            if self.stopped.recv_timeout(rest) != Err(mpsc::RecvTimeoutError::Timeout) {
                return;
            }
            rest = (rest * 2).min(LONGEST_REST);
        }
    }

    /// `None` khi bị bảo dừng hoặc Host đã đóng.
    fn round(
        &self,
        on_event: &(impl Fn(UpgradeEvent) + Sync),
    ) -> std::result::Result<Option<Outcome>, String> {
        let Some(played) = self.host.upgrade().map(|host| host.played()) else {
            return Ok(None);
        };
        let played = played.map_err(|e| e.to_string())?;
        let on_step = |step| on_event(UpgradeEvent::Step(step));
        let outcome = match self
            .learner
            .upgrade(self.plan, &played, &self.cancel, on_step)
        {
            Ok(outcome) => outcome,
            Err(LearnError::Cancelled) => return Ok(None),
            Err(e) => return Err(e.to_string()),
        };
        if matches!(outcome, Outcome::Promoted(_)) {
            let Some(host) = self.host.upgrade() else {
                return Ok(None);
            };
            let model: Model = self.learner.store().load();
            host.use_model(model).map_err(|e| e.to_string())?;
        }
        Ok(Some(outcome))
    }
}

fn io_error(e: io::Error) -> crate::HostError {
    crate::HostError::Learning(e.to_string())
}
