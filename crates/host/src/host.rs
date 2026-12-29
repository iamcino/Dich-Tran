use std::{
    collections::HashMap,
    fmt,
    num::NonZeroU16,
    path::Path,
    sync::{
        mpsc::{self, Receiver, RecvTimeoutError, SyncSender},
        Arc, Mutex, MutexGuard, PoisonError,
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use dt_engine::{
    gentle::{Rating, Scale},
    puzzle::Library,
    EngineJob, Level, Model,
};
use dt_protocol::{
    co_up::{CoUpHistory, CoUpSnapshot, Viewer},
    Action, Command, DrawOffer, EngineEvent, ErrorCode, Id, Receipt, Side, Snapshot, Status,
    Winner, WireCommand, V1,
};
use dt_storage::{Answered, Attempt, Commit, NewMatch, Row, Saved, Store};
use serde::Serialize;

use crate::{
    clock::{opposite, SavedClock},
    co_up::{self, system_dice, CoUpSetup, CoUpState, CoUpSummary, Dice},
    engine::{self, Chair, EngineSeat, RuleContext, Searches},
    game::{Change, Event, Game, Setup, EDITION},
    puzzle::{self, Assessments},
};

/// Số sự kiện mới mà một người theo dõi được chậm lại, trước khi bị ngắt.
pub(crate) const SUBSCRIBER_BACKLOG: usize = 256;

/// Khoảng chờ trước khi thử ghi lại kết quả hết giờ, sau khi ghi đĩa lỗi.
const RETRY: Duration = Duration::from_secs(1);

/// Ván ngắn hơn chừng này lượt thì chưa nói lên sức của ai, nên không tính điểm.
const LEAST_PLIES: u32 = 10;

#[derive(Debug)]
pub enum HostError {
    UnknownMatch,
    /// Chưa gắn kho thế, hoặc kho đang gắn không có thế này ở đúng phiên bản.
    UnknownPuzzle,
    UnknownAttempt,
    BadSetup(String),
    /// Nhật ký của ván không dựng lại được.
    Corrupt(String),
    /// Cờ úp chỉ đọc qua `view*`, ván thường chỉ đọc qua `state`, `history`, `subscribe`.
    WrongView,
    /// Không được làm việc này lúc này, vì lý do ghi kèm.
    Refused(ErrorCode),
    /// Hệ điều hành không cho số ngẫu nhiên. Chưa có gì được ghi.
    Random(String),
    /// Chưa có gì được ghi. Gửi lại đúng lệnh cũ là an toàn.
    Storage(dt_storage::Error),
    /// Không mở được nơi engine tự học. Ván cờ không bị ảnh hưởng.
    Learning(String),
    /// Host đã dừng.
    Stopped,
}

impl fmt::Display for HostError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            HostError::UnknownMatch => f.write_str("không có ván này"),
            HostError::UnknownPuzzle => f.write_str("không có thế này trong kho"),
            HostError::UnknownAttempt => f.write_str("không có lượt giải này"),
            HostError::BadSetup(e) => write!(f, "không tạo được ván: {e}"),
            HostError::Corrupt(e) => write!(f, "nhật ký ván bị hỏng: {e}"),
            HostError::WrongView => f.write_str("loại ván này phải đọc bằng lệnh khác"),
            HostError::Refused(e) => write!(f, "không thể làm việc này lúc này: {e:?}"),
            HostError::Random(e) => write!(f, "không lấy được số ngẫu nhiên: {e}"),
            HostError::Storage(e) => write!(f, "không lưu được: {e}"),
            HostError::Learning(e) => write!(f, "engine không tự học được: {e}"),
            HostError::Stopped => f.write_str("Host đã dừng"),
        }
    }
}

impl std::error::Error for HostError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            HostError::Storage(e) => Some(e),
            _ => None,
        }
    }
}

impl From<dt_storage::Error> for HostError {
    fn from(e: dt_storage::Error) -> Self {
        HostError::Storage(e)
    }
}

pub(crate) type Result<T, E = HostError> = std::result::Result<T, E>;

/// Ván tại lúc hỏi. Đồng hồ chạy khi và chỉ khi `snapshot.status` là `active`.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct MatchState {
    pub snapshot: Snapshot,
    pub setup: Setup,
    /// Ghế máy, nếu ván có máy.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub engine: Option<EngineSeat>,
    /// Phần bối cảnh luật mà snapshot v1 chưa mang.
    pub rules: RuleContext,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub clock: Option<SavedClock>,
    /// Lời đề nghị hòa đang chờ trả lời, còn nguyên khi ván tạm dừng.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub draw_offer: Option<DrawOffer>,
}

/// Một dòng trong danh sách ván đã lưu.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Summary {
    pub match_id: Id,
    pub setup: Setup,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub engine: Option<EngineSeat>,
    pub status: Status,
    pub ply: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub winner: Option<Winner>,
    pub created_ms: i64,
    pub updated_ms: i64,
}

type Job = Box<dyn FnOnce(&mut Worker, Instant) + Send>;

/// Nơi duy nhất ghi ván. Mọi lệnh vào một hàng đợi và chạy lần lượt trên một luồng.
///
/// Gọi được từ nhiều luồng. Khi `Host` bị hủy, các lệnh đã nhận chạy xong
/// rồi ván đang chơi được tạm dừng với số giờ chính xác.
pub struct Host {
    jobs: Option<mpsc::Sender<(Instant, Job)>>,
    /// Giữ khi lấy giờ và xếp hàng, để thứ tự hàng đợi luôn theo thứ tự thời gian.
    gate: Arc<Mutex<()>>,
    worker: Option<JoinHandle<()>>,
}

impl Host {
    /// Mở tệp ván. Ván còn dở từ lần chạy trước được tạm dừng.
    pub fn open(path: impl AsRef<Path>) -> Result<Self> {
        Self::start(Store::open(path)?)
    }

    pub fn start(store: Store) -> Result<Self> {
        Self::start_with(store, system_dice())
    }

    /// `dice` thay được để test chọn trước quân bốc ra.
    pub(crate) fn start_with(store: Store, dice: Dice) -> Result<Self> {
        let gate = Arc::new(Mutex::new(()));
        let mut worker = Worker::new(store, dice);
        worker.pause_unfinished()?;
        let (jobs, queue) = mpsc::channel();
        let worker_gate = gate.clone();
        let worker = thread::Builder::new()
            .name("cino-host".into())
            .spawn(move || worker.run(queue, &worker_gate))
            .map_err(|_| HostError::Stopped)?;
        Ok(Self {
            jobs: Some(jobs),
            gate,
            worker: Some(worker),
        })
    }

    /// Tạo ván tại rev 0. Đồng hồ của bên đi trước chạy ngay.
    pub fn create(&self, match_id: &Id, setup: Setup) -> Result<MatchState> {
        let id = match_id.clone();
        self.call(move |w, now| w.create(id, setup, None, now))
    }

    /// Như [`Host::create`], với một ghế do máy cầm.
    ///
    /// Host tự đặt danh tính [`ENGINE_ID`](crate::ENGINE_ID) vào ghế đó, thay cho danh
    /// tính ghi trong `setup`. Không ai gửi lệnh bằng danh tính này được, nước của máy
    /// chỉ vào ván qua [`Host::submit_best`].
    pub fn create_vs_engine(
        &self,
        match_id: &Id,
        setup: Setup,
        seat: EngineSeat,
    ) -> Result<MatchState> {
        let id = match_id.clone();
        self.call(move |w, now| w.create(id, setup, Some(seat), now))
    }

    /// Điểm luyện tập của `who` tại máy này, tính từ các ván cờ thường đã xong với máy. Đây không
    /// phải Elo thi đấu.
    pub fn rating(&self, who: &Id) -> Result<Rating> {
        let who = who.clone();
        self.call(move |w, _| w.rating(&who))
    }

    /// Như [`Host::rating`], tính riêng từ các ván cờ úp với máy.
    pub fn co_up_rating(&self, who: &Id) -> Result<Rating> {
        let who = who.clone();
        self.call(move |w, _| w.co_up_rating(&who))
    }

    /// Việc tìm nước cho lượt của máy, để đưa cho `dt_engine::Engine`.
    ///
    /// Lần tìm trước của ván này bị hủy. Khi `rev` đổi vì bất cứ lý do gì, Host cũng tự
    /// hủy, và nơi gọi phải xin lại. `who` là người đang giữ ghế trong ván.
    pub fn engine_turn(&self, who: &Id, match_id: &Id) -> Result<EngineJob> {
        let (who, id) = (who.clone(), match_id.clone());
        self.call(move |w, now| w.engine_turn(&who, &id, now))
    }

    /// Bộ đánh giá cho các ván tạo hoặc mở lại từ nay. Ván đang mở giữ bản của nó tới khi đóng
    /// ứng dụng, nên máy không đổi cách chơi giữa ván.
    pub fn use_model(&self, model: Model) -> Result<()> {
        self.call(move |w, _| {
            w.model = model;
            Ok(())
        })
    }

    /// Việc tìm gợi ý cho `who` ở lượt của chính người đó. Kết quả không ghi vào ván được.
    ///
    /// Không có gợi ý khi đối phương là một người khác. Ván của lượt giải thế phải xin qua
    /// [`Host::command_attempt`], để mức trợ giúp được ghi lại.
    pub fn hint(&self, who: &Id, match_id: &Id, level: Level) -> Result<EngineJob> {
        let (who, id) = (who.clone(), match_id.clone());
        self.call(move |w, now| w.hint(&who, &id, level, now))
    }

    /// Ghi nước của máy. Đưa thẳng mọi sự kiện của engine vào đây cũng được.
    ///
    /// `None` là sự kiện không trả lời cho lần tìm đang chờ và đã bị bỏ qua: `info`,
    /// `cancelled`, gợi ý, kết quả cũ, hoặc kết quả đã dùng. Khi trả `Err(Storage)`,
    /// gửi lại đúng sự kiện đó là an toàn.
    pub fn submit_best(&self, event: EngineEvent) -> Result<Option<Receipt>> {
        self.call(move |w, now| w.submit_best(&event, now))
    }

    /// Chạy một lệnh. `who` phải lấy từ phiên đã xác thực, không lấy từ nội dung lệnh.
    ///
    /// Lệnh bị luật hoặc trạng thái ván từ chối trả biên nhận có `error`, ván không đổi.
    /// Gửi lại cùng lệnh thì nhận đúng biên nhận cũ, kể cả khi lần trước bị từ chối.
    pub fn submit(&self, who: &Id, command: Command) -> Result<Receipt> {
        self.submit_wire(who, WireCommand::Game(command))
    }

    /// Như [`Host::submit`], nhận thêm lệnh đề nghị hòa và trả lời đề nghị hòa.
    pub fn submit_wire(&self, who: &Id, command: WireCommand) -> Result<Receipt> {
        let who = who.clone();
        self.call(move |w, now| {
            if who.as_str() == engine::ENGINE_ID {
                return Ok(refusal(&command, ErrorCode::Forbidden));
            }
            w.submit(&who, command, now)
        })
    }

    pub fn state(&self, match_id: &Id) -> Result<MatchState> {
        let id = match_id.clone();
        self.call(move |w, now| Ok(w.open_common(&id)?.state(now)))
    }

    /// Toàn bộ nhật ký của ván, theo `rev` tăng dần từ 1.
    pub fn history(&self, match_id: &Id) -> Result<Vec<Event>> {
        let id = match_id.clone();
        self.call(move |w, _| Ok(w.open_common(&id)?.events.clone()))
    }

    /// Nhận các sự kiện có `rev` lớn hơn `after_rev`, cả cũ lẫn mới, không sót và không lặp.
    ///
    /// Kênh đóng khi người nhận quá chậm hoặc Host dừng. Đọc hết phần còn lại rồi
    /// đăng ký lại từ rev cuối đã nhận.
    pub fn subscribe(&self, match_id: &Id, after_rev: u64) -> Result<Receiver<Event>> {
        let id = match_id.clone();
        self.call(move |w, _| Ok(w.open_common(&id)?.subscribe(after_rev)))
    }

    /// Tạo ván cờ úp tại rev 0. Lệnh chơi vẫn gửi qua [`Host::submit`].
    pub fn create_co_up(&self, match_id: &Id, setup: CoUpSetup) -> Result<CoUpState> {
        let id = match_id.clone();
        self.call(move |w, now| w.create_co_up(id, setup, None, now))
    }

    /// Như [`Host::create_co_up`], với một ghế do máy cầm, theo cách của
    /// [`Host::create_vs_engine`].
    pub fn create_co_up_vs_engine(
        &self,
        match_id: &Id,
        setup: CoUpSetup,
        seat: EngineSeat,
    ) -> Result<CoUpState> {
        let id = match_id.clone();
        self.call(move |w, now| w.create_co_up(id, setup, Some(seat), now))
    }

    /// Như [`Host::engine_turn`], cho ván cờ úp. Việc nhận về chỉ có những gì ghế máy được thấy,
    /// để đưa cho `dt_engine::Engine::search_co_up`. Nước của máy vào ván qua
    /// [`Host::submit_best`].
    pub fn co_up_engine_turn(&self, who: &Id, match_id: &Id) -> Result<dt_engine::co_up::Job> {
        let (who, id) = (who.clone(), match_id.clone());
        self.call(move |w, now| {
            w.expire_match(&id, now)?;
            w.open_co_up(&id)?.think(&who, now)
        })
    }

    /// Ván cờ úp như `who` được thấy. `who` phải lấy từ phiên đã xác thực.
    ///
    /// `asked` chỉ là yêu cầu. Người giữ một ghế mặc định nhận góc nhìn của ghế đó,
    /// người giữ cả hai ghế mặc định nhận bản công khai. Xin góc nhìn của ghế mình
    /// không giữ cũng nhận bản công khai. `snapshot.viewer` cho biết bản nào.
    pub fn view(&self, who: &Id, match_id: &Id, asked: Option<Viewer>) -> Result<CoUpState> {
        let (who, id) = (who.clone(), match_id.clone());
        self.call(move |w, now| {
            let table = w.open_co_up(&id)?;
            table
                .state(table.viewer(&who, asked), now)
                .map_err(HostError::Corrupt)
        })
    }

    /// Các nước của nhánh hiện tại, lọc như [`Host::view`].
    pub fn view_history(
        &self,
        who: &Id,
        match_id: &Id,
        asked: Option<Viewer>,
    ) -> Result<CoUpHistory> {
        let state = self.view(who, match_id, asked)?;
        state
            .snapshot
            .history_view()
            .map_err(|e| HostError::Corrupt(e.into()))
    }

    /// Nhận ảnh trạng thái đã lọc mỗi khi ván đổi. Nếu ván đã qua `after_rev` thì nhận
    /// ngay ảnh hiện tại. Mỗi ảnh đủ cả ván nên không gửi bù từng rev.
    ///
    /// Kênh đóng khi người nhận quá chậm hoặc Host dừng, như [`Host::subscribe`].
    pub fn view_subscribe(
        &self,
        who: &Id,
        match_id: &Id,
        after_rev: u64,
        asked: Option<Viewer>,
    ) -> Result<Receiver<CoUpState>> {
        let (who, id) = (who.clone(), match_id.clone());
        self.call(move |w, now| {
            let table = w.open_co_up(&id)?;
            table
                .subscribe(table.viewer(&who, asked), after_rev, now)
                .map_err(HostError::Corrupt)
        })
    }

    /// Mọi ván cờ úp đã lưu. [`Host::list`] chỉ có ván thường.
    pub fn list_co_up(&self) -> Result<Vec<CoUpSummary>> {
        self.call(|w, _| w.list_co_up())
    }

    /// Mọi ván thường đã lưu, ván vừa đổi đứng trước. Bỏ qua hàng không đọc được, và không gồm
    /// ván của lượt giải thế, xem [`Host::attempts`].
    pub fn list(&self) -> Result<Vec<Summary>> {
        self.call(|w, _| w.list())
    }

    pub(crate) fn call<T: Send + 'static>(
        &self,
        f: impl FnOnce(&mut Worker, Instant) -> Result<T> + Send + 'static,
    ) -> Result<T> {
        let (reply, answer) = mpsc::sync_channel(1);
        let job: Job = Box::new(move |worker, now| {
            // Người gọi có thể đã bỏ đi, khi đó không cần trả lời.
            let _ = reply.send(f(worker, now));
        });
        {
            let _gate = lock(&self.gate);
            let jobs = self.jobs.as_ref().ok_or(HostError::Stopped)?;
            jobs.send((Instant::now(), job))
                .map_err(|_| HostError::Stopped)?;
        }
        answer.recv().map_err(|_| HostError::Stopped)?
    }
}

impl Drop for Host {
    fn drop(&mut self) {
        self.jobs = None;
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

/// Khóa này không bảo vệ dữ liệu nào, nên bỏ qua việc luồng khác từng panic.
fn lock(gate: &Mutex<()>) -> MutexGuard<'_, ()> {
    gate.lock().unwrap_or_else(PoisonError::into_inner)
}

pub(crate) struct Common {
    pub game: Game,
    pub engine: Option<Chair>,
    /// Bộ đánh giá của ván này, không đổi khi Host nhận bản mới.
    pub model: Model,
    pub searches: Searches,
    events: Vec<Event>,
    subscribers: Vec<SyncSender<Event>>,
    /// Ván này thuộc một lượt giải thế.
    pub puzzle: bool,
}

impl Common {
    /// Ván vừa tạo. Đồng hồ do nơi gọi cho chạy.
    pub fn new(game: Game, engine: Option<Chair>, puzzle: bool) -> Self {
        Self {
            game,
            engine,
            model: Model::default(),
            searches: Searches::default(),
            events: Vec::new(),
            subscribers: Vec::new(),
            puzzle,
        }
    }

    /// Lượt giải thế luôn dùng engine gốc, để các lượt của cùng một thế gặp cùng đối thủ.
    fn with_model(self, model: &Model) -> Self {
        match self.puzzle {
            true => self,
            false => Self {
                model: model.clone(),
                ..self
            },
        }
    }

    /// Ván sau `change` và sự kiện để ghi. Ván đang giữ chưa đổi, xem [`Common::accept`].
    pub fn next(
        &self,
        change: Change,
        by: Option<Id>,
        now: Instant,
        at_ms: i64,
    ) -> Result<(Game, Event)> {
        let mut game = self.game.clone();
        game.apply(change, now).map_err(HostError::Corrupt)?;
        let event = Event {
            rev: game.snapshot().rev,
            by,
            change,
            clock: game.saved_clock(now),
            at_ms,
        };
        Ok((game, event))
    }

    /// Nhận kết quả của [`Common::next`] sau khi đã ghi xong, và báo cho người theo dõi.
    pub fn accept(&mut self, game: Game, event: Event) {
        self.game = game;
        self.searches = Searches::default();
        self.publish(event);
    }

    fn state(&self, now: Instant) -> MatchState {
        MatchState {
            snapshot: self.game.snapshot(),
            setup: self.game.setup().clone(),
            engine: self.engine.map(Chair::seat),
            rules: self.game.terms().into(),
            clock: self.game.saved_clock(now),
            draw_offer: self.game.draw_offer(),
        }
    }

    fn subscribe(&mut self, after_rev: u64) -> Receiver<Event> {
        // Sự kiện thứ i có rev i + 1.
        let seen = usize::try_from(after_rev).unwrap_or(usize::MAX);
        let missed = self.events.get(seen..).unwrap_or_default();
        let (tx, rx) = mpsc::sync_channel(missed.len() + SUBSCRIBER_BACKLOG);
        for event in missed {
            let _ = tx.try_send(event.clone());
        }
        self.subscribers.push(tx);
        rx
    }

    fn publish(&mut self, event: Event) {
        self.subscribers
            .retain(|tx| tx.try_send(event.clone()).is_ok());
        self.events.push(event);
    }
}

pub(crate) enum Entry {
    Common(Box<Common>),
    CoUp(Box<co_up::Table>),
}

impl Entry {
    pub fn rev(&self) -> u64 {
        match self {
            Entry::Common(entry) => entry.events.len() as u64,
            Entry::CoUp(table) => table.rev(),
        }
    }

    fn status(&self) -> Status {
        match self {
            Entry::Common(entry) => entry.game.status(),
            Entry::CoUp(table) => table.game.status(),
        }
    }

    fn deadline(&self) -> Option<Instant> {
        match self {
            Entry::Common(entry) => entry.game.deadline(),
            Entry::CoUp(table) => table.game.deadline(),
        }
    }

    fn timed_out(&self, now: Instant) -> Option<Side> {
        match self {
            Entry::Common(entry) => entry.game.timed_out(now),
            Entry::CoUp(table) => table.game.timed_out(now),
        }
    }

    fn permits(&self, who: &Id, command: &WireCommand) -> bool {
        match (self, command) {
            (Entry::Common(entry), WireCommand::Game(c)) => entry.game.permits(who, &c.action),
            (Entry::Common(entry), WireCommand::Draw(_)) => entry.game.seated(who),
            (Entry::CoUp(table), WireCommand::Game(c)) => table.game.permits(who, &c.action),
            // Giao ước chưa mở thỏa thuận hòa cho cờ úp.
            (Entry::CoUp(_), WireCommand::Draw(_)) => false,
        }
    }

    fn decide(&self, who: &Id, command: &WireCommand) -> Result<Change, ErrorCode> {
        match (self, command) {
            (Entry::Common(entry), WireCommand::Game(c)) => entry.game.decide(who, &c.action),
            (Entry::Common(entry), WireCommand::Draw(c)) => entry.game.decide_draw(who, &c.action),
            (Entry::CoUp(table), WireCommand::Game(c)) => table.game.decide(who, &c.action),
            (Entry::CoUp(_), WireCommand::Draw(_)) => Err(ErrorCode::Forbidden),
        }
    }
}

pub(crate) struct Worker {
    pub store: Store,
    dice: Dice,
    /// Cho các ván mở từ nay.
    model: Model,
    pub matches: HashMap<Id, Entry>,
    /// Chưa thử ghi lại kết quả hết giờ trước lúc này.
    retry_at: Option<Instant>,
    /// Kho thế, khi ứng dụng đã gắn.
    pub library: Option<Library>,
    pub assessments: Assessments,
}

impl Worker {
    pub fn new(store: Store, dice: Dice) -> Self {
        Self {
            store,
            dice,
            model: Model::default(),
            matches: HashMap::new(),
            retry_at: None,
            library: None,
            assessments: Assessments::default(),
        }
    }

    fn run(mut self, queue: Receiver<(Instant, Job)>, gate: &Mutex<()>) {
        loop {
            let next = match self.next_deadline() {
                None => queue.recv().map_err(|_| RecvTimeoutError::Disconnected),
                Some(at) => queue.recv_timeout(at.saturating_duration_since(Instant::now())),
            };
            match next {
                Ok((now, job)) => {
                    self.expire(now);
                    job(&mut self, now);
                }
                Err(RecvTimeoutError::Timeout) => {
                    // Lệnh lấy giờ trước hạn có thể còn đang xếp hàng. Giữ cổng để chắc
                    // chắn không bỏ sót lệnh đó rồi mới xử thua.
                    let gate = lock(gate);
                    let waiting = queue.try_recv();
                    let now = Instant::now();
                    drop(gate);
                    match waiting {
                        Ok((now, job)) => {
                            self.expire(now);
                            job(&mut self, now);
                        }
                        Err(_) => self.expire(now),
                    }
                }
                Err(RecvTimeoutError::Disconnected) => break,
            }
        }
        self.shut_down(Instant::now());
    }

    fn next_deadline(&self) -> Option<Instant> {
        let first = self.matches.values().filter_map(Entry::deadline).min()?;
        Some(self.retry_at.map_or(first, |retry| first.max(retry)))
    }

    /// Xử thua mọi ván đã hết giờ tại `now`.
    fn expire(&mut self, now: Instant) {
        if self.retry_at.is_some_and(|retry| now < retry) {
            return;
        }
        self.retry_at = None;
        let late: Vec<Id> = self
            .matches
            .iter()
            .filter(|(_, entry)| entry.timed_out(now).is_some())
            .map(|(id, _)| id.clone())
            .collect();
        for id in late {
            if self.expire_match(&id, now).is_err() {
                self.retry_at = Some(now + RETRY);
            }
        }
    }

    fn expire_match(&mut self, id: &Id, now: Instant) -> Result<()> {
        match self.open_match(id)?.timed_out(now) {
            Some(side) => self
                .commit(id, Change::Timeout { side }, None, now)
                .map(drop),
            None => Ok(()),
        }
    }

    fn create(
        &mut self,
        id: Id,
        setup: Setup,
        engine: Option<EngineSeat>,
        now: Instant,
    ) -> Result<MatchState> {
        let setup = engine::seat(setup, engine).map_err(HostError::BadSetup)?;
        let mut game = Game::new(id.clone(), setup).map_err(HostError::BadSetup)?;
        let setup = to_json(game.setup())?;
        let engine = match engine {
            Some(seat) => {
                let human = engine::holder(game.setup(), opposite(seat.side));
                Some(Chair::new(Scale::COMMON, seat, self.rating(human)?))
            }
            None => None,
        };
        let seat = engine.as_ref().map(to_json).transpose()?;
        let new = NewMatch {
            setup: &setup,
            engine: seat.as_deref(),
            edition: EDITION,
            snapshot: &game.snapshot(),
        };
        self.store.create(&new, wall_ms())?;
        game.start_clock(now);
        let entry = Common::new(game, engine, false).with_model(&self.model);
        let state = entry.state(now);
        self.matches.insert(id, Entry::Common(Box::new(entry)));
        Ok(state)
    }

    fn create_co_up(
        &mut self,
        id: Id,
        mut setup: CoUpSetup,
        engine: Option<EngineSeat>,
        now: Instant,
    ) -> Result<CoUpState> {
        engine::take_seat([&mut setup.red, &mut setup.black], engine)
            .map_err(HostError::BadSetup)?;
        let engine = match engine {
            Some(seat) => {
                let human = match opposite(seat.side) {
                    Side::Red => &setup.red,
                    Side::Black => &setup.black,
                };
                Some(Chair::new(Scale::CO_UP, seat, self.co_up_rating(human)?))
            }
            None => None,
        };
        let seat = engine.as_ref().map(to_json).transpose()?;
        let saved = to_json(&setup)?;
        let mut game = co_up::Game::new(id.clone(), setup);
        let image = game.snapshot(Viewer::Public).map_err(HostError::Corrupt)?;
        let new = NewMatch {
            setup: &saved,
            engine: seat.as_deref(),
            edition: co_up::EDITION,
            snapshot: &image,
        };
        self.store.create(&new, wall_ms())?;
        game.start_clock(now);
        let table = co_up::Table::new(game, engine, Vec::new());
        let state = table
            .state(Viewer::Public, now)
            .map_err(HostError::Corrupt)?;
        self.matches.insert(id, Entry::CoUp(Box::new(table)));
        Ok(state)
    }

    /// Thứ tự kiểm tra theo giao ước: quyền, lệnh trùng, rev, rồi mới đến trạng thái và luật.
    fn submit(&mut self, who: &Id, command: WireCommand, now: Instant) -> Result<Receipt> {
        let (id, request_id, expected_rev) = match &command {
            WireCommand::Game(c) => (&c.match_id, &c.request_id, c.expected_rev),
            WireCommand::Draw(c) => (&c.match_id, &c.request_id, c.expected_rev),
        };
        let reject = |error| refusal(&command, error);
        if !self.open_match(id)?.permits(who, &command) {
            return Ok(reject(ErrorCode::Forbidden));
        }
        if let Some((old, receipt)) = self.store.receipt(id, who, request_id)? {
            return Ok(if old == command {
                receipt
            } else {
                reject(ErrorCode::IdConflict)
            });
        }
        // Lần ghi hết giờ trước đó có thể đã lỗi. Chưa ghi được thì không nhận nước trễ.
        self.expire_match(id, now)?;
        let entry = self.open_match(id)?;
        let rev = entry.rev();
        let mut decision = if expected_rev != rev {
            Err(ErrorCode::StaleRev)
        } else {
            entry.decide(who, &command)
        };
        // Lượt giải đã nộp, đã hủy hoặc đang học thì ván của nó đứng yên.
        if decision.is_ok()
            && self
                .attempt_of(id)?
                .is_some_and(|attempt| !puzzle::open(&attempt))
        {
            decision = Err(ErrorCode::Forbidden);
        }
        let receipt = match decision {
            Ok(_) => Receipt {
                ok: true,
                request_id: request_id.clone(),
                applied_rev: Some(rev + 1),
                error: None,
            },
            Err(error) => reject(error),
        };
        let answered = Answered {
            identity: who,
            command: &command,
            receipt: &receipt,
        };
        match decision {
            Ok(change) => self.commit(id, change, Some(answered), now)?,
            Err(_) => self.store.reject(&answered)?,
        }
        Ok(receipt)
    }

    fn engine_turn(&mut self, who: &Id, id: &Id, now: Instant) -> Result<EngineJob> {
        self.expire_match(id, now)?;
        let entry = self.open_common(id)?;
        let seat = entry
            .engine
            .filter(|_| entry.game.seated(who) && who.as_str() != engine::ENGINE_ID)
            .ok_or(HostError::Refused(ErrorCode::Forbidden))?;
        engine::ready(&entry.game, seat.side)?;
        let model = engine::opponent(seat, &entry.model);
        let scale = Scale::COMMON;
        let full = seat.full(scale);
        let threads = engine::threads(full);
        let mut job = engine::job(&entry.game, seat.pace(scale), &model, threads, now)?;
        job.manner = seat.manner(scale);
        job.cunning = !entry.puzzle && (seat.strength.is_some() || full);
        entry.searches.play(&job);
        Ok(job)
    }

    fn hint(&mut self, who: &Id, id: &Id, level: Level, now: Instant) -> Result<EngineJob> {
        self.expire_match(id, now)?;
        let entry = self.open_common(id)?;
        if entry.puzzle {
            return Err(HostError::Refused(ErrorCode::Forbidden));
        }
        let game = &entry.game;
        let own = engine::own_side(game, who, entry.engine.map(Chair::seat))
            .ok_or(HostError::Refused(ErrorCode::Forbidden))?;
        engine::ready(game, own)?;
        let job = engine::job(game, level, &entry.model, NonZeroU16::MIN, now)?;
        entry.searches.hint(&job);
        Ok(job)
    }

    fn submit_best(&mut self, event: &EngineEvent, now: Instant) -> Result<Option<Receipt>> {
        let EngineEvent::Best {
            match_id,
            search_id,
            rev,
            ..
        } = event
        else {
            return Ok(None);
        };
        let entry = match self.open_match(match_id)? {
            Entry::Common(entry) => entry,
            Entry::CoUp(_) => return self.submit_co_up_best(event, now),
        };
        let snapshot = entry.game.snapshot();
        let active = entry.searches.playing();
        if !event.matches_active_search(&snapshot, active) {
            return Ok(None);
        }
        let Some(mv) = event.candidate_for(&snapshot, active) else {
            // Đúng lần tìm nhưng không có nước dùng được. Không cho thử lại bằng mã cũ.
            entry.searches = Searches::default();
            return Ok(Some(Receipt {
                ok: false,
                request_id: search_id.clone(),
                applied_rev: None,
                error: Some(ErrorCode::IllegalMove),
            }));
        };
        let command = WireCommand::Game(Command {
            v: V1,
            match_id: match_id.clone(),
            expected_rev: *rev,
            request_id: search_id.clone(),
            action: Action::Move { mv },
        });
        // Quyền ghế, rev và luật được kiểm lại như lệnh của người. Ghi xong thì `commit`
        // xóa lần tìm, ghi lỗi thì còn nguyên để gửi lại.
        self.submit(&engine::identity(), command, now).map(Some)
    }

    fn submit_co_up_best(&mut self, event: &EngineEvent, now: Instant) -> Result<Option<Receipt>> {
        let EngineEvent::Best {
            match_id,
            search_id,
            rev,
            mv,
            ..
        } = event
        else {
            return Ok(None);
        };
        let table = self.open_co_up(match_id)?;
        if !table.awaits(search_id, *rev) {
            return Ok(None);
        }
        let Some(mv) = *mv else {
            table.forget_search();
            return Ok(Some(Receipt {
                ok: false,
                request_id: search_id.clone(),
                applied_rev: None,
                error: Some(ErrorCode::IllegalMove),
            }));
        };
        let command = WireCommand::Game(Command {
            v: V1,
            match_id: match_id.clone(),
            expected_rev: *rev,
            request_id: search_id.clone(),
            action: Action::Move { mv },
        });
        self.submit(&engine::identity(), command, now).map(Some)
    }

    /// Ghi một thay đổi rồi mới đổi ván trong bộ nhớ và báo cho người theo dõi.
    fn commit(
        &mut self,
        id: &Id,
        change: Change,
        answered: Option<Answered>,
        now: Instant,
    ) -> Result<()> {
        let attempt = self.attempt_of(id)?;
        let entry = self.matches.get_mut(id).ok_or(HostError::UnknownMatch)?;
        let by = answered.map(|a| a.identity.clone());
        let at_ms = wall_ms();
        match entry {
            Entry::Common(entry) => {
                let (game, event) = entry.next(change, by, now, at_ms)?;
                // Ván của lượt giải hết thì lượt giải cũng xong, trong cùng lần ghi.
                let ended = attempt
                    .filter(|a| puzzle::open(a) && game.status() == Status::Finished)
                    .map(puzzle::finished);
                self.store.commit(
                    &Commit {
                        snapshot: &game.snapshot(),
                        event: &to_json(&event)?,
                        answered,
                        at_ms,
                    },
                    ended.as_ref(),
                )?;
                entry.accept(game, event);
            }
            Entry::CoUp(table) => {
                let drawn = table
                    .game
                    .draw(change, &mut self.dice)
                    .map_err(HostError::Random)?;
                let (game, record) = table
                    .next(change, drawn, by, now, at_ms)
                    .map_err(HostError::Corrupt)?;
                // Ảnh trong hàng của ván là bản công khai, danh tính chỉ nằm trong nhật ký.
                let image = game.snapshot(Viewer::Public).map_err(HostError::Corrupt)?;
                self.store.commit(
                    &Commit {
                        snapshot: &image,
                        event: &to_json(&record)?,
                        answered,
                        at_ms,
                    },
                    None,
                )?;
                table.accept(game, record, now);
            }
        }
        Ok(())
    }

    /// Lượt giải mà ván này thuộc về. Ván thường không phải hỏi tệp.
    fn attempt_of(&self, id: &Id) -> Result<Option<Attempt>> {
        match self.matches.get(id) {
            Some(Entry::Common(entry)) if entry.puzzle => Ok(self.store.attempt_of_match(id)?),
            _ => Ok(None),
        }
    }

    /// Ván trong bộ nhớ, đọc từ tệp nếu chưa có.
    pub fn open_match(&mut self, id: &Id) -> Result<&mut Entry> {
        if !self.matches.contains_key(id) {
            self.load(id)?;
        }
        self.matches.get_mut(id).ok_or(HostError::UnknownMatch)
    }

    pub fn open_common(&mut self, id: &Id) -> Result<&mut Common> {
        match self.open_match(id)? {
            Entry::Common(entry) => Ok(entry),
            Entry::CoUp(_) => Err(HostError::WrongView),
        }
    }

    fn open_co_up(&mut self, id: &Id) -> Result<&mut co_up::Table> {
        match self.open_match(id)? {
            Entry::CoUp(table) => Ok(table),
            Entry::Common(_) => Err(HostError::WrongView),
        }
    }

    /// Dựng lại ván từ nhật ký. Ảnh trạng thái chỉ để đối chiếu, sai thì được thay.
    fn load(&mut self, id: &Id) -> Result<()> {
        let saved = self.store.load(id)?.ok_or(HostError::UnknownMatch)?;
        // Mã luật cờ úp chỉ đọc được bằng CoUpSetup, nên không lẫn với ván thường.
        let entry = match serde_json::from_str::<CoUpSetup>(&saved.setup) {
            Ok(setup) => self.load_co_up(id, setup, &saved)?,
            Err(_) => self.load_common(id, &saved)?,
        };
        let unfinished = entry.status() == Status::Active;
        self.matches.insert(id.clone(), entry);
        if unfinished {
            // Ván còn ghi là đang chạy nghĩa là lần trước Host tắt đột ngột.
            if let Err(e) = self.commit(id, Change::Pause, None, Instant::now()) {
                self.matches.remove(id);
                return Err(e);
            }
        }
        Ok(())
    }

    fn load_common(&mut self, id: &Id, saved: &Saved) -> Result<Entry> {
        let setup: Setup = serde_json::from_str(&saved.setup).map_err(corrupt)?;
        let engine = parse_seat(saved.engine.as_deref()).map_err(corrupt)?;
        if engine.is_some_and(|seat| engine::identity() != *engine::holder(&setup, seat.side)) {
            return Err(HostError::Corrupt("ghế máy không khớp với ván".into()));
        }
        let events: Vec<Event> = parse_events(saved)?;
        let game =
            Game::replay(id.clone(), setup, saved.edition, &events).map_err(HostError::Corrupt)?;
        let snapshot = game.snapshot();
        match Snapshot::decode(saved.snapshot.as_bytes()) {
            Ok(old) if old == snapshot => {}
            Ok(old) if old.rev > snapshot.rev => return Err(missing_tail()),
            _ => self.store.repair(&snapshot)?,
        }
        let puzzle = self.store.attempt_of_match(id)?.is_some();
        Ok(Entry::Common(Box::new(Common {
            events,
            ..Common::new(game, engine, puzzle).with_model(&self.model)
        })))
    }

    fn load_co_up(&mut self, id: &Id, setup: CoUpSetup, saved: &Saved) -> Result<Entry> {
        let engine = parse_seat(saved.engine.as_deref()).map_err(corrupt)?;
        let holds = |side| match side {
            Side::Red => &setup.red,
            Side::Black => &setup.black,
        };
        if engine.is_some_and(|seat| engine::identity() != *holds(seat.side)) {
            return Err(HostError::Corrupt("ghế máy không khớp với ván".into()));
        }
        let records: Vec<co_up::Record> = parse_events(saved)?;
        let game = co_up::Game::replay(id.clone(), setup, saved.edition, &records)
            .map_err(HostError::Corrupt)?;
        let image = game.snapshot(Viewer::Public).map_err(HostError::Corrupt)?;
        match CoUpSnapshot::decode(saved.snapshot.as_bytes()) {
            Ok(old) if old == image => {}
            Ok(old) if old.rev > image.rev => return Err(missing_tail()),
            _ => self.store.repair(&image)?,
        }
        let table = co_up::Table::new(game, engine, records);
        Ok(Entry::CoUp(Box::new(table)))
    }

    fn pause_unfinished(&mut self) -> Result<()> {
        for id in self.store.active()? {
            let Ok(id) = Id::try_from(id) else { continue };
            match self.open_match(&id) {
                // Một ván hỏng không được chặn các ván khác. Mở ván đó sẽ báo lỗi.
                Ok(_) | Err(HostError::Corrupt(_)) => {}
                Err(e) => return Err(e),
            }
        }
        Ok(())
    }

    fn shut_down(&mut self, now: Instant) {
        self.retry_at = None;
        self.expire(now);
        let active: Vec<Id> = self
            .matches
            .iter()
            .filter(|(_, entry)| entry.status() == Status::Active)
            .map(|(id, _)| id.clone())
            .collect();
        for id in active {
            // Ghi lỗi thì lần mở sau sẽ tạm dừng ván, theo số giờ của lần ghi cuối.
            let _ = self.commit(&id, Change::Pause, None, now);
        }
    }

    fn list(&self) -> Result<Vec<Summary>> {
        let rows = self.store.list()?;
        Ok(rows
            .into_iter()
            .filter_map(|row| {
                let snapshot = Snapshot::decode(row.snapshot.as_bytes()).ok()?;
                Some(Summary {
                    match_id: row.match_id.try_into().ok()?,
                    setup: serde_json::from_str(&row.setup).ok()?,
                    engine: parse_seat(row.engine.as_deref()).ok()?.map(Chair::seat),
                    status: snapshot.status,
                    ply: snapshot.ply,
                    winner: snapshot.winner,
                    created_ms: row.created_ms,
                    updated_ms: row.updated_ms,
                })
            })
            .collect())
    }

    /// Điểm luyện tập của `who`, tính lại từ mọi ván cờ thường đã xong với máy.
    ///
    /// Không tính cờ chấp, cờ thế và lượt giải thế, vì ở đó hai bên không ngang quân. Ván bỏ ngay từ
    /// đầu cũng không tính.
    fn rating(&self, who: &Id) -> Result<Rating> {
        self.rate(Scale::COMMON, |row, human| {
            let setup: Setup = serde_json::from_str(&row.setup).ok()?;
            let ours = setup.initial_board.is_none() && engine::holder(&setup, human) == who;
            let end = Snapshot::decode(row.snapshot.as_bytes()).ok()?;
            ours.then_some((end.status, end.winner, end.ply))
        })
    }

    /// Như [`Worker::rating`], cho cờ úp. Hai loại cờ có điểm riêng.
    fn co_up_rating(&self, who: &Id) -> Result<Rating> {
        self.rate(Scale::CO_UP, |row, human| {
            let setup: CoUpSetup = serde_json::from_str(&row.setup).ok()?;
            let holder = match human {
                Side::Red => &setup.red,
                Side::Black => &setup.black,
            };
            let end = CoUpSnapshot::decode(row.snapshot.as_bytes()).ok()?;
            (holder == who).then_some((end.status, end.winner, end.ply))
        })
    }

    /// Cộng điểm qua các ván có máy. `end` cho biết ván kết thúc thế nào, hoặc `None` nếu không phải
    /// ván của người này. Bên thứ hai của `end` là bên người chơi cầm.
    fn rate(
        &self,
        scale: Scale,
        end: impl Fn(&Row, Side) -> Option<(Status, Option<Winner>, u32)>,
    ) -> Result<Rating> {
        let mut rating = scale.newcomer();
        for row in self.store.list()?.into_iter().rev() {
            let Ok(Some(chair)) = parse_seat(row.engine.as_deref()) else {
                continue;
            };
            let human = opposite(chair.side);
            let Some((Status::Finished, Some(winner), plies)) = end(&row, human) else {
                continue;
            };
            let half = match winner {
                Winner::Draw => 1,
                Winner::Red => 2 * u32::from(human == Side::Red),
                Winner::Black => 2 * u32::from(human == Side::Black),
            };
            if plies >= LEAST_PLIES {
                rating = rating.after(chair.strength(scale), half);
            }
        }
        Ok(rating)
    }

    fn list_co_up(&self) -> Result<Vec<CoUpSummary>> {
        let rows = self.store.list()?;
        Ok(rows
            .into_iter()
            .filter_map(|row| {
                let image = CoUpSnapshot::decode(row.snapshot.as_bytes()).ok()?;
                Some(CoUpSummary {
                    match_id: row.match_id.try_into().ok()?,
                    setup: serde_json::from_str(&row.setup).ok()?,
                    engine: parse_seat(row.engine.as_deref()).ok()?.map(Chair::seat),
                    status: image.status,
                    ply: image.ply,
                    winner: image.winner,
                    created_ms: row.created_ms,
                    updated_ms: row.updated_ms,
                })
            })
            .collect())
    }
}

fn parse_seat(json: Option<&str>) -> serde_json::Result<Option<Chair>> {
    json.map(serde_json::from_str).transpose()
}

fn refusal(command: &WireCommand, error: ErrorCode) -> Receipt {
    let request_id = match command {
        WireCommand::Game(c) => &c.request_id,
        WireCommand::Draw(c) => &c.request_id,
    };
    Receipt {
        ok: false,
        request_id: request_id.clone(),
        applied_rev: None,
        error: Some(error),
    }
}

pub(crate) fn corrupt(e: serde_json::Error) -> HostError {
    HostError::Corrupt(e.to_string())
}

fn missing_tail() -> HostError {
    HostError::Corrupt("nhật ký thiếu phần cuối".into())
}

fn parse_events<T: serde::de::DeserializeOwned>(saved: &Saved) -> Result<Vec<T>> {
    saved
        .events
        .iter()
        .map(|event| serde_json::from_str(event).map_err(corrupt))
        .collect()
}

pub(crate) fn to_json(value: &impl Serialize) -> Result<String> {
    serde_json::to_string(value).map_err(|e| HostError::Storage(e.into()))
}

pub(crate) fn wall_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |t| i64::try_from(t.as_millis()).unwrap_or(i64::MAX))
}

#[cfg(test)]
mod tests {
    use dt_protocol::{co_up::CoUpRuleset, Ruleset};

    use super::*;
    use crate::clock::TimeControl;

    /// Hết giờ đúng lúc đĩa không ghi được: không nhận nước trễ, không xử thua khi chưa
    /// lưu, và tự thử lại sau một giây.
    #[test]
    fn a_timeout_that_cannot_be_saved_is_retried() {
        let id = |s: &str| Id::try_from(s.to_owned()).unwrap();
        let mut worker = Worker::new(Store::open(":memory:").unwrap(), system_dice());
        let setup = Setup {
            red: id("r"),
            black: id("b"),
            ruleset: Ruleset::CasualV1,
            control: Some(TimeControl::BLITZ),
            allow_undo: false,
            initial_board: None,
            initial_turn: None,
        };
        let t0 = Instant::now();
        let name = id("DT01");
        worker.create(name.clone(), setup, None, t0).unwrap();
        let end = worker.next_deadline().unwrap();
        assert_eq!(end, t0 + Duration::from_secs(300));

        worker.store.set_read_only(true).unwrap();
        worker.expire(end);
        assert_eq!(worker.next_deadline(), Some(end + RETRY));
        let late = WireCommand::Game(Command {
            v: V1,
            match_id: name.clone(),
            expected_rev: 0,
            request_id: id("late"),
            action: Action::Move {
                mv: "h2e2".parse().unwrap(),
            },
        });
        let sent = worker.submit(&id("r"), late.clone(), end);
        assert!(matches!(sent, Err(HostError::Storage(_))));
        let state = worker.open_common(&name).unwrap().state(end).snapshot;
        assert_eq!((state.rev, state.status), (0, Status::Active));

        worker.store.set_read_only(false).unwrap();
        worker.expire(end + RETRY / 2);
        assert!(worker.open_common(&name).unwrap().events.is_empty());
        worker.expire(end + RETRY);
        let state = worker.open_common(&name).unwrap().state(end).snapshot;
        assert_eq!((state.rev, state.winner), (1, Some(Winner::Black)));
        assert_eq!(worker.next_deadline(), None);
        let sent = worker.submit(&id("r"), late, end + RETRY).unwrap();
        assert_eq!(sent.error, Some(ErrorCode::StaleRev));
    }

    /// Ghi đĩa lỗi giữa nước lật: không ai thấy gì, gửi lại đúng lệnh cũ thì đi được.
    #[test]
    fn a_failed_co_up_write_shows_nothing() {
        let id = |s: &str| Id::try_from(s.to_owned()).unwrap();
        let mut worker = Worker::new(Store::open(":memory:").unwrap(), system_dice());
        let (name, now) = (id("CU01"), Instant::now());
        let setup = CoUpSetup {
            red: id("r"),
            black: id("b"),
            ruleset: CoUpRuleset::CoUpV1,
            control: None,
            allow_undo: false,
        };
        let before = worker.create_co_up(name.clone(), setup, None, now).unwrap();
        let table = worker.open_co_up(&name).unwrap();
        let updates = table.subscribe(Viewer::Public, 0, now).unwrap();
        let command = WireCommand::Game(Command {
            v: V1,
            match_id: name.clone(),
            expected_rev: 0,
            request_id: id("m"),
            action: Action::Move {
                mv: "b2e2".parse().unwrap(),
            },
        });
        worker.store.set_read_only(true).unwrap();
        let sent = worker.submit(&id("r"), command.clone(), now);
        assert!(matches!(sent, Err(HostError::Storage(_))));
        let table = worker.open_co_up(&name).unwrap();
        assert_eq!(table.state(Viewer::Public, now).unwrap(), before);
        assert!(updates.try_recv().is_err());

        worker.store.set_read_only(false).unwrap();
        let receipt = worker.submit(&id("r"), command.clone(), now).unwrap();
        assert_eq!(receipt.applied_rev, Some(1));
        let update = updates.try_recv().unwrap();
        assert_eq!(update.snapshot.rev, 1);
        assert_eq!(worker.submit(&id("r"), command, now).unwrap(), receipt);
        assert!(updates.try_recv().is_err());
    }
}
