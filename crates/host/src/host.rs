use std::{
    collections::HashMap,
    fmt,
    path::Path,
    sync::{
        mpsc::{self, Receiver, RecvTimeoutError, SyncSender},
        Arc, Mutex, MutexGuard, PoisonError,
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use dt_protocol::{
    Command, DrawOffer, ErrorCode, Id, Receipt, Snapshot, Status, Winner, WireCommand,
};
use dt_storage::{Answered, Commit, Store};
use serde::Serialize;

use crate::{
    clock::SavedClock,
    game::{Change, Event, Game, Setup, EDITION},
};

/// Số sự kiện mới mà một người theo dõi được chậm lại, trước khi bị ngắt.
const SUBSCRIBER_BACKLOG: usize = 256;

/// Khoảng chờ trước khi thử ghi lại kết quả hết giờ, sau khi ghi đĩa lỗi.
const RETRY: Duration = Duration::from_secs(1);

#[derive(Debug)]
pub enum HostError {
    UnknownMatch,
    BadSetup(String),
    /// Nhật ký của ván không dựng lại được.
    Corrupt(String),
    /// Chưa có gì được ghi. Gửi lại đúng lệnh cũ là an toàn.
    Storage(dt_storage::Error),
    /// Host đã dừng.
    Stopped,
}

impl fmt::Display for HostError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            HostError::UnknownMatch => f.write_str("không có ván này"),
            HostError::BadSetup(e) => write!(f, "không tạo được ván: {e}"),
            HostError::Corrupt(e) => write!(f, "nhật ký ván bị hỏng: {e}"),
            HostError::Storage(e) => write!(f, "không lưu được: {e}"),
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

type Result<T, E = HostError> = std::result::Result<T, E>;

/// Ván tại lúc hỏi. Đồng hồ chạy khi và chỉ khi `snapshot.status` là `active`.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct MatchState {
    pub snapshot: Snapshot,
    pub setup: Setup,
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
        let gate = Arc::new(Mutex::new(()));
        let mut worker = Worker {
            store,
            matches: HashMap::new(),
            retry_at: None,
        };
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
        self.call(move |w, now| w.create(id, setup, now))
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
        self.call(move |w, now| w.submit(&who, command, now))
    }

    pub fn state(&self, match_id: &Id) -> Result<MatchState> {
        let id = match_id.clone();
        self.call(move |w, now| Ok(w.open_match(&id)?.state(now)))
    }

    /// Toàn bộ nhật ký của ván, theo `rev` tăng dần từ 1.
    pub fn history(&self, match_id: &Id) -> Result<Vec<Event>> {
        let id = match_id.clone();
        self.call(move |w, _| Ok(w.open_match(&id)?.events.clone()))
    }

    /// Nhận các sự kiện có `rev` lớn hơn `after_rev`, cả cũ lẫn mới, không sót và không lặp.
    ///
    /// Kênh đóng khi người nhận quá chậm hoặc Host dừng. Đọc hết phần còn lại rồi
    /// đăng ký lại từ rev cuối đã nhận.
    pub fn subscribe(&self, match_id: &Id, after_rev: u64) -> Result<Receiver<Event>> {
        let id = match_id.clone();
        self.call(move |w, _| Ok(w.open_match(&id)?.subscribe(after_rev)))
    }

    /// Mọi ván đã lưu, ván vừa đổi đứng trước. Bỏ qua hàng không đọc được.
    pub fn list(&self) -> Result<Vec<Summary>> {
        self.call(|w, _| w.list())
    }

    fn call<T: Send + 'static>(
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

struct Entry {
    game: Game,
    events: Vec<Event>,
    subscribers: Vec<SyncSender<Event>>,
}

impl Entry {
    fn state(&self, now: Instant) -> MatchState {
        MatchState {
            snapshot: self.game.snapshot(),
            setup: self.game.setup().clone(),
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

struct Worker {
    store: Store,
    matches: HashMap<Id, Entry>,
    /// Chưa thử ghi lại kết quả hết giờ trước lúc này.
    retry_at: Option<Instant>,
}

impl Worker {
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
        let first = self
            .matches
            .values()
            .filter_map(|entry| entry.game.deadline())
            .min()?;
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
            .filter(|(_, entry)| entry.game.timed_out(now).is_some())
            .map(|(id, _)| id.clone())
            .collect();
        for id in late {
            if self.expire_match(&id, now).is_err() {
                self.retry_at = Some(now + RETRY);
            }
        }
    }

    fn expire_match(&mut self, id: &Id, now: Instant) -> Result<()> {
        match self.open_match(id)?.game.timed_out(now) {
            Some(side) => self
                .commit(id, Change::Timeout { side }, None, now)
                .map(drop),
            None => Ok(()),
        }
    }

    fn create(&mut self, id: Id, setup: Setup, now: Instant) -> Result<MatchState> {
        let mut game = Game::new(id.clone(), setup).map_err(HostError::BadSetup)?;
        let setup = to_json(game.setup())?;
        self.store
            .create(&setup, EDITION, &game.snapshot(), wall_ms())?;
        game.start_clock(now);
        let entry = Entry {
            game,
            events: Vec::new(),
            subscribers: Vec::new(),
        };
        let state = entry.state(now);
        self.matches.insert(id, entry);
        Ok(state)
    }

    /// Thứ tự kiểm tra theo giao ước: quyền, lệnh trùng, rev, rồi mới đến trạng thái và luật.
    fn submit(&mut self, who: &Id, command: WireCommand, now: Instant) -> Result<Receipt> {
        let (id, request_id, expected_rev) = match &command {
            WireCommand::Game(c) => (&c.match_id, &c.request_id, c.expected_rev),
            WireCommand::Draw(c) => (&c.match_id, &c.request_id, c.expected_rev),
        };
        let reject = |error| Receipt {
            ok: false,
            request_id: request_id.clone(),
            applied_rev: None,
            error: Some(error),
        };
        let game = &self.open_match(id)?.game;
        let permitted = match &command {
            WireCommand::Game(c) => game.permits(who, &c.action),
            WireCommand::Draw(_) => game.seated(who),
        };
        if !permitted {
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
        let rev = entry.events.len() as u64;
        let decision = if expected_rev != rev {
            Err(ErrorCode::StaleRev)
        } else {
            match &command {
                WireCommand::Game(c) => entry.game.decide(who, &c.action),
                WireCommand::Draw(c) => entry.game.decide_draw(who, &c.action),
            }
        };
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

    /// Ghi một thay đổi rồi mới đổi ván trong bộ nhớ và báo cho người theo dõi.
    fn commit(
        &mut self,
        id: &Id,
        change: Change,
        answered: Option<Answered>,
        now: Instant,
    ) -> Result<()> {
        let entry = self.matches.get_mut(id).ok_or(HostError::UnknownMatch)?;
        let mut game = entry.game.clone();
        game.apply(change, now).map_err(HostError::Corrupt)?;
        let snapshot = game.snapshot();
        let event = Event {
            rev: snapshot.rev,
            by: answered.map(|a| a.identity.clone()),
            change,
            clock: game.saved_clock(now),
            at_ms: wall_ms(),
        };
        self.store.commit(&Commit {
            snapshot: &snapshot,
            event: &to_json(&event)?,
            answered,
            at_ms: event.at_ms,
        })?;
        entry.game = game;
        entry.publish(event);
        Ok(())
    }

    /// Ván trong bộ nhớ, đọc từ tệp nếu chưa có.
    fn open_match(&mut self, id: &Id) -> Result<&mut Entry> {
        if !self.matches.contains_key(id) {
            self.load(id)?;
        }
        self.matches.get_mut(id).ok_or(HostError::UnknownMatch)
    }

    /// Dựng lại ván từ nhật ký. Ảnh trạng thái chỉ để đối chiếu, sai thì được thay.
    fn load(&mut self, id: &Id) -> Result<()> {
        let saved = self.store.load(id)?.ok_or(HostError::UnknownMatch)?;
        let corrupt = |e: serde_json::Error| HostError::Corrupt(e.to_string());
        let setup: Setup = serde_json::from_str(&saved.setup).map_err(corrupt)?;
        let events: Vec<Event> = saved
            .events
            .iter()
            .map(|event| serde_json::from_str(event))
            .collect::<Result<_, _>>()
            .map_err(corrupt)?;
        let game =
            Game::replay(id.clone(), setup, saved.edition, &events).map_err(HostError::Corrupt)?;
        let snapshot = game.snapshot();
        match Snapshot::decode(saved.snapshot.as_bytes()) {
            Ok(old) if old == snapshot => {}
            Ok(old) if old.rev > snapshot.rev => {
                return Err(HostError::Corrupt("nhật ký thiếu phần cuối".into()));
            }
            _ => self.store.repair(&snapshot)?,
        }
        let unfinished = game.status() == Status::Active;
        let entry = Entry {
            game,
            events,
            subscribers: Vec::new(),
        };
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
            .filter(|(_, entry)| entry.game.status() == Status::Active)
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
                    status: snapshot.status,
                    ply: snapshot.ply,
                    winner: snapshot.winner,
                    created_ms: row.created_ms,
                    updated_ms: row.updated_ms,
                })
            })
            .collect())
    }
}

fn to_json(value: &impl Serialize) -> Result<String> {
    serde_json::to_string(value).map_err(|e| HostError::Storage(e.into()))
}

fn wall_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |t| i64::try_from(t.as_millis()).unwrap_or(i64::MAX))
}

#[cfg(test)]
mod tests {
    use dt_protocol::{Action, Ruleset, V1};

    use super::*;
    use crate::clock::TimeControl;

    /// Hết giờ đúng lúc đĩa không ghi được: không nhận nước trễ, không xử thua khi chưa
    /// lưu, và tự thử lại sau một giây.
    #[test]
    fn a_timeout_that_cannot_be_saved_is_retried() {
        let id = |s: &str| Id::try_from(s.to_owned()).unwrap();
        let mut worker = Worker {
            store: Store::open(":memory:").unwrap(),
            matches: HashMap::new(),
            retry_at: None,
        };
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
        worker.create(name.clone(), setup, t0).unwrap();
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
        let state = worker.open_match(&name).unwrap().state(end).snapshot;
        assert_eq!((state.rev, state.status), (0, Status::Active));

        worker.store.set_read_only(false).unwrap();
        worker.expire(end + RETRY / 2);
        assert!(worker.open_match(&name).unwrap().events.is_empty());
        worker.expire(end + RETRY);
        let state = worker.open_match(&name).unwrap().state(end).snapshot;
        assert_eq!((state.rev, state.winner), (1, Some(Winner::Black)));
        assert_eq!(worker.next_deadline(), None);
        let sent = worker.submit(&id("r"), late, end + RETRY).unwrap();
        assert_eq!(sent.error, Some(ErrorCode::StaleRev));
    }
}
