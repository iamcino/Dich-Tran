//! Cầu nối giao ước v1: nhận yêu cầu tìm, trả sự kiện, chạy trên một luồng riêng.

use std::{
    fmt,
    panic::{AssertUnwindSafe, catch_unwind},
    sync::{
        Arc, Mutex, PoisonError,
        mpsc::{self, Receiver, Sender},
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

use dt_protocol::{EngineEvent, EngineRequest, Id, Move, Side, Snapshot, Square};
use dt_rules::{Color, Position, Terms};

use crate::{
    Net, co_up,
    gentle::{Manner, choose},
    plan::Plan,
    search::{CancelToken, Finish, Limits, Options, Report, STACK, Searcher},
};

/// Mã `model` của engine gốc: đánh giá viết tay, không cần tệp trọng số.
pub const MODEL: &str = "baseline";
/// Nghĩ nhiều nhất chừng này khi nước đã có trong kho khai cuộc.
const PLANNED: Duration = Duration::from_millis(700);

/// Bộ đánh giá để chơi: engine gốc (mặc định), hoặc engine gốc cộng một mạng đã học.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Model {
    id: String,
    net: Option<Arc<Net>>,
}

impl Default for Model {
    fn default() -> Self {
        Self {
            id: MODEL.to_owned(),
            net: None,
        }
    }
}

impl Model {
    pub fn new(net: Arc<Net>) -> Self {
        Self {
            id: net.id(),
            net: Some(net),
        }
    }

    /// Bản kèm ứng dụng, đã qua kiểm định trước engine gốc. Lý lịch ở `models/bundled.json`.
    pub fn bundled() -> Self {
        Net::from_bytes(include_bytes!("../models/bundled.net"))
            .map_or_else(|_| Self::default(), |net| Self::new(Arc::new(net)))
    }

    /// Ghi vào `model` của yêu cầu tìm và mọi kết quả.
    pub fn id(&self) -> &str {
        &self.id
    }

    pub fn net(&self) -> Option<&Arc<Net>> {
        self.net.as_ref()
    }

    /// Engine gốc tìm theo cách đầu tiên, để hai mức chơi và thang điểm đã đo bằng nó không đổi.
    /// Bản đã học tìm theo cách mạnh nhất.
    pub fn options(&self) -> Options {
        search_options(self.net.as_ref())
    }

    pub fn searcher(&self, table_bytes: usize) -> Searcher {
        Searcher::maybe_with_net(table_bytes, self.net.as_ref())
    }
}

pub(crate) fn search_options(net: Option<&Arc<Net>>) -> Options {
    match net {
        None => Options::FIRST,
        Some(_) => Options::default(),
    }
}

/// Một yêu cầu tìm kèm bối cảnh luật mà Snapshot v1 chưa mang.
#[derive(Clone, Debug)]
pub struct EngineJob {
    /// Luôn là `EngineRequest::Search`.
    pub request: EngineRequest,
    pub terms: Terms,
    /// Phải mang đúng mã `model` trong yêu cầu.
    pub model: Model,
    /// Đang ngồi đánh với người, nên được gài bẫy và đi theo kho khai cuộc riêng. Gợi ý, chấm
    /// điểm và phân tích thì luôn để `false`, vì ở đó cần nước đúng nhất.
    pub cunning: bool,
    /// Đánh vừa sức người chơi. `None` là dùng hết giới hạn của yêu cầu.
    pub manner: Option<Manner>,
    /// Host giữ một bản để dừng tìm ngay khi ván đổi.
    pub cancel: CancelToken,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum JobError {
    /// Yêu cầu không phải `search`, hoặc không khớp với snapshot kèm theo.
    BadRequest(String),
    UnknownModel(String),
    /// Ván theo bản cài luật mà engine này không có.
    UnsupportedRules(Terms),
    /// Luồng tìm đã dừng.
    Stopped,
}

impl fmt::Display for JobError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            JobError::BadRequest(e) => write!(f, "yêu cầu tìm không hợp lệ: {e}"),
            JobError::UnknownModel(model) => write!(f, "không có model {model:?}"),
            JobError::UnsupportedRules(terms) => {
                write!(f, "engine chưa hỗ trợ bản cài luật {}", terms.edition)
            }
            JobError::Stopped => f.write_str("engine đã dừng"),
        }
    }
}

impl std::error::Error for JobError {}

/// Yêu cầu đã kiểm tra, sẵn sàng để tìm.
struct Task {
    search_id: Id,
    match_id: Id,
    rev: u64,
    model: Id,
    player: Model,
    pos: Position,
    terms: Terms,
    limits: Limits,
    cunning: bool,
    manner: Option<Manner>,
    cancel: CancelToken,
}

impl Task {
    fn new(job: EngineJob) -> Result<Self, JobError> {
        let bad = |e: &str| JobError::BadRequest(e.to_owned());
        job.request.validate().map_err(bad)?;
        let EngineRequest::Search {
            search_id,
            match_id,
            rev,
            state,
            limits,
            model,
        } = job.request
        else {
            return Err(bad("không phải lệnh search"));
        };
        if model.as_str() != job.model.id() {
            return Err(JobError::UnknownModel(model.as_str().to_owned()));
        }
        if !job.terms.is_supported() {
            return Err(JobError::UnsupportedRules(job.terms));
        }
        if job.terms.ruleset.as_str() != state.ruleset.as_str() {
            return Err(bad("bộ luật khác với snapshot"));
        }
        Ok(Self {
            search_id,
            match_id,
            rev,
            model,
            player: job.model,
            pos: position(&state).map_err(|e| bad(&e))?,
            terms: job.terms,
            limits: Limits {
                nodes: limits.nodes.get(),
                time: Some(Duration::from_millis(limits.time_ms.get())),
                // Nhiều luồng hơn số nhân chỉ làm chậm.
                threads: usize::from(limits.threads.get())
                    .min(thread::available_parallelism().map_or(1, usize::from)),
                ..Limits::default()
            },
            cunning: job.cunning,
            manner: job.manner,
            cancel: job.cancel,
        })
    }

    /// Nước trong kho khai cuộc. Bốc theo mã ván, nên mỗi ván một khác mà đi lại vẫn ra nước cũ.
    fn planned(&self) -> Option<dt_rules::Move> {
        if !self.pos.from_opening() {
            return None;
        }
        Plan::bundled().pick(&self.pos, luck(&self.match_id, self.pos.ply()))
    }

    fn run(self, searcher: &mut Searcher, emit: &mut dyn FnMut(EngineEvent)) {
        let started = Instant::now();
        let turn = self.pos.turn();
        let info = |report: &Report| EngineEvent::Info {
            search_id: self.search_id.clone(),
            match_id: self.match_id.clone(),
            rev: self.rev,
            score: report.score(turn),
            pv: wire_line(&report.pv),
            depth: report.depth,
            nodes: report.nodes,
            elapsed_ms: millis(report.elapsed),
            model: self.model.clone(),
        };
        let mut options = self.player.options();
        let mut limits = self.limits;
        let planned = self.cunning.then(|| self.planned()).flatten();
        if self.cunning {
            options.tune = options.tune.cunning();
            // Cả ván dùng một số, vì đổi `options` giữa ván là mất những gì đã tính.
            options.tune.luck = (luck(&self.match_id, 0) % 1_000_000) as i32;
        }
        let on_depth = |report: &Report| emit(info(report));
        let (pos, terms, cancel) = (&self.pos, self.terms, &self.cancel);
        let finish = match planned {
            // Nước đã chọn sẵn, chỉ cần tính đủ để biết điểm.
            Some(mv) => {
                limits.time = limits.time.map(|time| time.min(PLANNED));
                searcher.search_move(pos, terms, mv, limits, options, cancel, on_depth)
            }
            None => match self.manner {
                Some(manner) => choose(
                    searcher,
                    &mut self.player.searcher(1 << 20),
                    pos,
                    terms,
                    manner,
                    limits.time,
                    options,
                    luck(&self.match_id, pos.ply()),
                    cancel,
                    on_depth,
                ),
                None => searcher.search(pos, terms, limits, options, cancel, on_depth),
            },
        };
        let (mv, reason, report) = match finish {
            Finish::Cancelled => {
                emit(EngineEvent::Cancelled {
                    search_id: self.search_id,
                });
                return;
            }
            Finish::Best { mv, report } => (Some(wire_move(mv)), None, report),
            Finish::Over(end) => {
                let value = match end.winner {
                    dt_rules::Winner::Draw => 0,
                    // Bên đến lượt không bao giờ vừa tự thắng, trừ khi đối phương phạm luật.
                    dt_rules::Winner::Red => crate::MATE * i32::from(turn.sign()),
                    dt_rules::Winner::Black => -crate::MATE * i32::from(turn.sign()),
                };
                let report = Report {
                    value,
                    pv: Vec::new(),
                    depth: 0,
                    nodes: 0,
                    elapsed: started.elapsed(),
                    trap: 0,
                };
                (None, Some(end.reason.as_str().to_owned()), report)
            }
        };
        emit(EngineEvent::Best {
            score: report.score(turn),
            pv: wire_line(&report.pv),
            depth: report.depth,
            nodes: report.nodes,
            elapsed_ms: millis(report.elapsed),
            search_id: self.search_id,
            match_id: self.match_id,
            rev: self.rev,
            mv,
            reason,
            model: self.model,
        });
    }
}

/// Số ngẫu nhiên của ván `game` ở lượt `ply`. Đi lại thì vẫn ra số cũ.
pub(crate) fn luck(game: &Id, ply: usize) -> u64 {
    let mut seed = 0xcbf2_9ce4_8422_2325u64;
    for byte in game.as_str().bytes() {
        seed = (seed ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3);
    }
    seed = (seed ^ ply as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15);
    seed >> 24
}

/// Việc cho luồng của engine.
enum Work {
    Common(Box<Task>),
    CoUp(Box<co_up::Task>),
}

impl Work {
    fn search_id(&self) -> &Id {
        match self {
            Work::Common(task) => &task.search_id,
            Work::CoUp(task) => &task.job.search_id,
        }
    }

    fn cancel(&self) -> &CancelToken {
        match self {
            Work::Common(task) => &task.cancel,
            Work::CoUp(task) => &task.job.cancel,
        }
    }
}

type Sink = Box<dyn FnMut(EngineEvent) + Send>;

/// Engine chạy nền, mỗi lúc một lần tìm.
///
/// Mỗi yêu cầu được nhận sẽ có đúng một sự kiện cuối: `best` hoặc `cancelled`.
/// Hủy `Engine` thì lần tìm đang chạy cũng bị hủy và luồng dừng hẳn.
pub struct Engine {
    tasks: Option<Sender<(Work, Sink)>>,
    current: Mutex<Option<(Id, CancelToken)>>,
    worker: Option<JoinHandle<()>>,
}

impl Engine {
    /// `table_bytes` là trần RAM của bảng chuyển vị, đề xuất 64 MiB.
    pub fn start(table_bytes: usize) -> std::io::Result<Self> {
        let (tasks, queue) = mpsc::channel();
        let worker = thread::Builder::new()
            .name("cino-engine".into())
            .stack_size(STACK)
            .spawn(move || serve(&queue, table_bytes))?;
        Ok(Self {
            tasks: Some(tasks),
            current: Mutex::new(None),
            worker: Some(worker),
        })
    }

    /// Bắt đầu tìm và trả về ngay. Lần tìm trước, nếu còn, bị hủy.
    ///
    /// `sink` được gọi trên luồng của engine, nên chỉ nên chuyển sự kiện đi nơi khác.
    pub fn search(
        &self,
        job: EngineJob,
        sink: impl FnMut(EngineEvent) + Send + 'static,
    ) -> Result<(), JobError> {
        self.start_work(Work::Common(Box::new(Task::new(job)?)), sink)
    }

    /// Như [`Engine::search`], cho một ghế của ván cờ úp.
    pub fn search_co_up(
        &self,
        job: co_up::Job,
        sink: impl FnMut(EngineEvent) + Send + 'static,
    ) -> Result<(), JobError> {
        self.start_work(Work::CoUp(Box::new(co_up::Task::new(job)?)), sink)
    }

    fn start_work(
        &self,
        work: Work,
        sink: impl FnMut(EngineEvent) + Send + 'static,
    ) -> Result<(), JobError> {
        let mut current = self.current.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some((_, old)) = current.replace((work.search_id().clone(), work.cancel().clone())) {
            old.cancel();
        }
        self.tasks
            .as_ref()
            .ok_or(JobError::Stopped)?
            .send((work, Box::new(sink)))
            .map_err(|_| JobError::Stopped)
    }

    /// Hủy lần tìm mang mã này. Gọi nhiều lần, hoặc khi đã xong, đều vô hại.
    pub fn cancel(&self, search_id: &Id) {
        let current = self.current.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some((id, token)) = &*current
            && id == search_id
        {
            token.cancel();
        }
    }
}

impl Drop for Engine {
    fn drop(&mut self) {
        self.tasks = None;
        let current = self
            .current
            .get_mut()
            .unwrap_or_else(PoisonError::into_inner);
        if let Some((_, token)) = current {
            token.cancel();
        }
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

fn serve(queue: &Receiver<(Work, Sink)>, table_bytes: usize) {
    let mut player = Model::default();
    let mut searcher = player.searcher(table_bytes);
    // Chỉ tốn RAM khi có người chơi cờ úp.
    let mut covered: Option<co_up::Player> = None;
    for (work, mut sink) in queue {
        let search_id = work.search_id().clone();
        let mut ended = false;
        let mut emit = |event: EngineEvent| {
            ended = !matches!(event, EngineEvent::Info { .. });
            sink(event);
        };
        let run = catch_unwind(AssertUnwindSafe(|| match work {
            Work::Common(task) => {
                // Điểm trong bảng thuộc về bộ đánh giá cũ, nên đổi bản là làm bảng mới.
                if task.player != player {
                    player = task.player.clone();
                    searcher = player.searcher(table_bytes);
                }
                task.run(&mut searcher, &mut emit);
            }
            Work::CoUp(task) => {
                let covered = covered.get_or_insert_with(|| co_up::Player::new(table_bytes));
                task.run(covered, &mut emit);
            }
        }));
        // Lỗi trong một lần tìm không được làm mất engine hay để nơi gọi chờ mãi.
        if run.is_err() {
            searcher = player.searcher(table_bytes);
            covered = None;
            if !ended {
                let _ = catch_unwind(AssertUnwindSafe(|| {
                    sink(EngineEvent::Cancelled { search_id });
                }));
            }
        }
    }
}

/// Dựng lại ván từ thế gốc và lịch sử, vì lặp thế và đếm lượt cần cả hai.
pub(crate) fn position(state: &Snapshot) -> Result<Position, String> {
    let (board, turn) = match (&state.initial_board, state.initial_turn) {
        (Some(board), Some(turn)) => {
            let cells = board.cells().try_into().expect("Board luôn có 90 ô");
            (cells, color(turn))
        }
        _ => {
            let start = Position::initial();
            (*start.board(), start.turn())
        }
    };
    let moves: Vec<_> = state
        .history
        .iter()
        .map(|mv| {
            dt_rules::Move::new(mv.from().index() as u8, mv.to().index() as u8)
                .expect("ô của giao ước luôn trong bàn")
        })
        .collect();
    let pos = Position::replay(board, turn, &moves).map_err(|e| e.to_string())?;
    if pos.board().as_slice() != state.board.cells() || pos.turn() != color(state.turn) {
        return Err("bàn cờ không khớp với lịch sử".into());
    }
    Ok(pos)
}

fn color(side: Side) -> Color {
    match side {
        Side::Red => Color::Red,
        Side::Black => Color::Black,
    }
}

pub(crate) fn wire_move(mv: dt_rules::Move) -> Move {
    let square = |sq| Square::from_index(sq).expect("ô của luật luôn trong bàn");
    Move::new(square(mv.from()), square(mv.to())).expect("nước đi luôn đổi ô")
}

pub(crate) fn wire_line(pv: &[dt_rules::Move]) -> Vec<Move> {
    pv.iter().copied().map(wire_move).collect()
}

fn millis(time: Duration) -> u64 {
    u64::try_from(time.as_millis()).unwrap_or(u64::MAX)
}
