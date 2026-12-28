//! UI intent only. Host owns live revision, move legality and durable state.
use dt_desktop::{
    co_up_accessibility::RevealCue,
    co_up_model::{CoUpSession, Update as CoUpUpdate},
    m3_analysis_session::{AnalysisPanel, AnalysisSession},
    m3_puzzle_session::{catalog, PuzzleSession, StudyKind},
};
use dt_engine::{
    puzzle::{assess, Findings, Library},
    Engine, EngineJob, Level, Review,
};
use dt_host::{
    Assessment, AutoUpgrade, CoUpState, EngineSeat, Host, MatchState, Setup, Start, TimeControl,
    UpgradeEvent,
};
use dt_protocol::{
    analysis::{AnalysisReport, AnalysisSource, ProfileSummary, ReportState},
    puzzle::{
        AttemptAction, AttemptMode, AttemptPhase, HintRequestLevel, Pace, PuzzlePublic, RuleTerms,
    },
    Action, Board, Command, DrawAction, DrawCommand, EngineEvent, EngineRequest, Id, Move, Ruleset,
    Side, Snapshot, Square, Status, WireCommand, V1,
};
use std::{
    collections::HashSet,
    fs,
    path::{Path, PathBuf},
    sync::{
        mpsc::{self, Receiver},
        Arc, Mutex,
    },
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

// Machine preferences belong to the local desktop, never to a match or its
// rules. Keep them separately from the current home editor / local duel.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct QuickSettings {
    version: u8,
    seat: EngineSeat,
    control: Option<TimeControl>,
    ruleset: Ruleset,
    adaptive: bool,
}
impl Default for QuickSettings {
    fn default() -> Self {
        Self {
            version: 1,
            seat: EngineSeat {
                side: Side::Black,
                level: Level::Easy,
            },
            control: Some(TimeControl::RAPID),
            ruleset: Ruleset::CasualV1,
            adaptive: false,
        }
    }
}
fn quick_settings_path(db: &Path) -> PathBuf {
    let mut name = db.as_os_str().to_owned();
    name.push(".machine-v1.json");
    PathBuf::from(name)
}
fn read_quick_settings(path: &Path) -> Option<QuickSettings> {
    let bytes = fs::read(path).ok()?;
    let value: QuickSettings = serde_json::from_slice(&bytes).ok()?;
    (value.version == 1).then_some(value)
}
fn write_quick_settings(path: &Path, value: QuickSettings) -> std::io::Result<()> {
    // Atomic replace of only this UI preference; never touch the game's DB.
    let mut name = path.as_os_str().to_owned();
    name.push(format!(".{}.tmp", std::process::id()));
    let tmp = PathBuf::from(name);
    let bytes = serde_json::to_vec(&value).map_err(std::io::Error::other)?;
    let res = fs::write(&tmp, bytes).and_then(|_| fs::rename(&tmp, path));
    if res.is_err() {
        let _ = fs::remove_file(tmp);
    }
    res
}
fn select_strength(seat: EngineSeat, adaptive: bool, estimate: Option<Level>) -> EngineSeat {
    if adaptive {
        EngineSeat {
            level: estimate.unwrap_or(seat.level),
            ..seat
        }
    } else {
        seat
    }
}
fn rank_level(profile: &ProfileSummary) -> Option<Level> {
    let estimate = profile.estimate.as_ref()?;
    // The band is B's actual, versioned training estimate; never calculate
    // a competitive rank from raw quality or puzzle points in the UI.
    if estimate.confidence == dt_protocol::analysis::Confidence::Unknown {
        return None;
    }
    match estimate.band.as_str() {
        // Host currently exposes three actual strengths. A known beginner
        // should get the lowest available strength, never a saved Hard
        // fallback; do not invent a fourth engine level.
        "beginner" | "easy" => Some(Level::Easy),
        "medium" => Some(Level::Medium),
        "hard" => Some(Level::Hard),
        _ => None,
    }
}

/// Captured material only; the vector belongs to the capturer, not the
/// defeated side. Read from committed history (or the currently reviewed ply).
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct CaptureTrays {
    pub red: Vec<i8>,
    pub black: Vec<i8>,
}
impl CaptureTrays {
    fn put(&mut self, side: Side, captured: i8) {
        if side == Side::Red {
            self.red.push(captured)
        } else {
            self.black.push(captured)
        }
    }
}
fn ordinary_captures(snapshot: &Snapshot, ply: usize) -> CaptureTrays {
    let mut cells = snapshot
        .initial_board
        .as_ref()
        .map(|b| b.cells().to_vec())
        .unwrap_or_else(|| dt_rules::Position::initial().board().to_vec());
    let mut trays = CaptureTrays::default();
    for mv in snapshot.history.iter().take(ply) {
        let actor = cells[mv.from().index()];
        let captured = cells[mv.to().index()];
        if captured != 0 && actor != 0 {
            trays.put(if actor > 0 { Side::Red } else { Side::Black }, captured);
        }
        cells[mv.to().index()] = actor;
        cells[mv.from().index()] = 0;
    }
    trays
}
fn covered_captures(snapshot: &dt_protocol::co_up::CoUpSnapshot, ply: usize) -> CaptureTrays {
    let mut trays = CaptureTrays::default();
    for (i, step) in snapshot.plies.iter().take(ply).enumerate() {
        if let Some(capture) = step.captured {
            // A dark captured piece remains a public sealed disc here.
            // Even if another projection supplies a private identity, it
            // is never exposed in the shared tabletop's capture vessel.
            let side = if i % 2 == 0 { Side::Red } else { Side::Black };
            let piece = if capture.was_dark {
                if side == Side::Red {
                    -8
                } else {
                    8
                }
            } else {
                capture
                    .piece
                    .unwrap_or(if side == Side::Red { -8 } else { 8 })
            };
            trays.put(side, piece);
        }
    }
    trays
}

struct PuzzleAnalysis {
    waiting: Assessment,
    results: Receiver<Result<Option<Findings>, String>>,
}

enum ReviewEvent {
    Progress(usize, usize),
    Finished(Box<Result<Review, String>>),
}
struct GameReview {
    waiting: Assessment,
    events: Receiver<ReviewEvent>,
}
impl Drop for GameReview {
    fn drop(&mut self) {
        self.waiting.cancel.cancel();
    }
}

struct Search {
    request: EngineRequest,
    events: Receiver<EngineEvent>,
    hint: bool,
    idea_only: bool,
}
/// One learning store per canonical local match database. Keep the OS
/// lock until AutoUpgrade has cancelled and joined; no stale PID-file lease.
struct DesktopUpgrade {
    _worker: AutoUpgrade,
    _lock: fs::File,
}
impl DesktopUpgrade {
    fn start(
        host: &Arc<Host>,
        database: &Path,
        status: Arc<Mutex<String>>,
    ) -> Result<Self, Box<dyn std::error::Error>> {
        let dir = fs::canonicalize(database)?.with_extension("learning-v1");
        fs::create_dir_all(&dir)?;
        let lock = fs::OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(dir.join("learning.lock"))?;
        lock.try_lock()
            .map_err(|e| std::io::Error::other(e.to_string()))?;
        let worker = AutoUpgrade::start(host, &dir, move |event| {
            use dt_engine::learn::{Outcome, Step};
            let label = match event {
                UpgradeEvent::Step(Step::Reviewing { .. }) => "Đang học từ ván cũ".into(),
                UpgradeEvent::Step(Step::Solving { .. }) => "Đang giải thế khó".into(),
                UpgradeEvent::Step(Step::Playing { .. }) => "Đang tự đấu".into(),
                UpgradeEvent::Step(Step::Fitting { .. }) => "Đang luyện bộ đánh giá".into(),
                UpgradeEvent::Step(Step::Gating { .. }) => "Đang kiểm định bản mới".into(),
                UpgradeEvent::Round(Outcome::Promoted(_)) => "Đã nâng cấp; học tiếp".into(),
                UpgradeEvent::Round(_) => "Giữ bản hiện tại; nghỉ".into(),
                UpgradeEvent::Failed(error) => {
                    eprintln!("Tự học Dịch Trận: {error}");
                    "Tự học chờ thử lại".into()
                }
            };
            if let Ok(mut current) = status.lock() {
                *current = label;
            }
        })?;
        Ok(Self {
            _worker: worker,
            _lock: lock,
        })
    }
}
pub struct GameModel {
    engine: Option<Engine>,
    search: Option<Search>,
    /// The machine's running cờ úp search.
    co_up_search: Option<(Id, Receiver<EngineEvent>)>,
    failed_search: Option<(Id, u64)>,
    pub engine_choice: Option<EngineSeat>,
    pub adaptive_choice: bool,
    last_machine: QuickSettings,
    quick_path: PathBuf,
    adaptive_level: Option<Level>,
    pub hint_move: Option<Move>,
    pub hint_origin: Option<Square>,
    pub hint_depth: Option<u32>,
    pub hint_pv: Vec<Move>,
    pub search_depth: Option<u32>,
    // Fields drop in order: stop learner before Host and release its
    // exclusive storage lock only once the worker has joined.
    _upgrade: Option<DesktopUpgrade>,
    learning_status: Option<Arc<Mutex<String>>>,
    host: Arc<Host>,
    who: Id,
    pub live: Option<MatchState>,
    pub puzzle: Option<PuzzleSession>,
    pub puzzles: Vec<PuzzlePublic>,
    puzzle_analysis: AnalysisSession,
    puzzle_worker: Option<PuzzleAnalysis>,
    game_analysis: AnalysisSession,
    game_worker: Option<GameReview>,
    background_review: Option<GameReview>,
    background_attempted: HashSet<Id>,
    next_background_scan: Instant,
    pub game_report: Option<AnalysisReport>,
    pub review_progress: Option<(usize, usize)>,
    pub review_subject: Side,
    pub analysis_available: bool,
    pub profile_available: bool,
    pub study_line: usize,
    pub study_ply: usize,
    pub co_up: Option<CoUpSession>,
    pub co_up_choice: bool,
    co_up_reveal: Option<RevealCue>,
    pub selected: Option<Square>,
    pub review: Option<usize>,
    pub message: String,
    pub home: bool,
    pub time: TimeControl,
    pub untimed_choice: bool,
    pub ruleset: Ruleset,
    request_prefix: String,
    request_no: u64,
}
impl GameModel {
    #[cfg(test)]
    pub fn open(path: &Path) -> Result<Self, Box<dyn std::error::Error>> {
        Self::open_inner(path, false)
    }
    /// Real executable enables one offline learner before opening a match.
    pub fn open_for_app(path: &Path) -> Result<Self, Box<dyn std::error::Error>> {
        Self::open_inner(path, true)
    }
    fn open_inner(path: &Path, learn: bool) -> Result<Self, Box<dyn std::error::Error>> {
        let host = Arc::new(Host::open(path)?);
        let learning_status = learn.then(|| Arc::new(Mutex::new("Tự học offline".into())));
        let upgrade = learning_status.as_ref().and_then(|status| {
            match DesktopUpgrade::start(&host, path, status.clone()) {
                Ok(worker) => Some(worker),
                Err(error) => {
                    // Keep the main app usable if the store is busy or
                    // inaccessible; never start a second learner on it.
                    eprintln!("Không mở được tự học: {error}");
                    if let Ok(mut current) = status.lock() {
                        *current = "Tự học chưa chạy".into();
                    }
                    None
                }
            }
        });
        let who: Id = "local-player".to_owned().try_into()?;
        // Verify the bundled B catalog before exposing its real capability.
        // Failure does not prevent ordinary matches from opening.
        let puzzles = Library::bundled()
            .ok()
            .and_then(|library| host.attach_puzzles(library).ok())
            .and_then(|_| catalog(&host).ok())
            .unwrap_or_default();
        let capabilities = host.capabilities()?;
        let ordinary = host.list()?;
        let quick_path = quick_settings_path(path);
        let last_machine = read_quick_settings(&quick_path)
            .or_else(|| {
                ordinary
                    .iter()
                    .filter(|summary| summary.engine.is_some())
                    .max_by_key(|summary| summary.created_ms)
                    .and_then(|summary| {
                        Some(QuickSettings {
                            version: 1,
                            seat: summary.engine?,
                            control: summary.setup.control,
                            ruleset: summary.setup.ruleset,
                            adaptive: false,
                        })
                    })
            })
            .unwrap_or_default();
        let covered = host.list_co_up()?;
        let latest_co_up = covered
            .iter()
            .find(|s| s.setup.red == who || s.setup.black == who);
        let co_up = if let Some(s) =
            latest_co_up.filter(|s| ordinary.first().is_none_or(|v| s.updated_ms > v.updated_ms))
        {
            Some(CoUpSession::reopen(&host, who.clone(), &s.match_id)?)
        } else {
            None
        };
        let live = if co_up.is_none() {
            ordinary
                .first()
                .map(|s| host.state(&s.match_id))
                .transpose()?
        } else {
            None
        };
        // This is the NEXT machine setup; current game strength stays in
        // live.engine, even if adaptive settings were changed later.
        let engine_choice = live
            .as_ref()
            .and_then(|s| s.engine)
            .map(|_| last_machine.seat)
            .or_else(|| co_up.as_ref().and_then(|s| s.state().engine));
        let home = live.is_none() && co_up.is_none();
        let ruleset = if live.as_ref().is_some_and(|s| s.engine.is_some()) {
            last_machine.ruleset
        } else {
            live.as_ref().map_or(Ruleset::CasualV1, |s| s.setup.ruleset)
        };
        let co_up_choice = co_up.is_some();
        let control = if let Some(covered) = co_up.as_ref() {
            covered.state().setup.control
        } else if engine_choice.is_some() {
            last_machine.control
        } else {
            live.as_ref().and_then(|s| s.setup.control)
        };
        let time = control.unwrap_or(TimeControl::RAPID);
        let untimed_choice = !home && control.is_none();
        let adaptive_level = host
            .profile(&who)
            .ok()
            .filter(|p| {
                p.profile_id == who
                    && p.model.as_str() == dt_engine::MODEL
                    && p.eval_version.as_str() == dt_engine::REVIEW_VERSION
                    && p.scoring_version.as_str() == dt_engine::scoring::SCORING_VERSION
                    && p.validate().is_ok()
            })
            .as_ref()
            .and_then(rank_level);
        Ok(Self {
            engine: None,
            search: None,
            co_up_search: None,
            failed_search: None,
            engine_choice,
            adaptive_choice: last_machine.adaptive,
            last_machine,
            quick_path,
            adaptive_level,
            hint_move: None,
            hint_origin: None,
            hint_depth: None,
            hint_pv: Vec::new(),
            search_depth: None,
            _upgrade: upgrade,
            learning_status,
            host,
            who,
            live,
            puzzle: None,
            puzzles,
            puzzle_analysis: AnalysisSession::default(),
            puzzle_worker: None,
            game_analysis: AnalysisSession::default(),
            game_worker: None,
            background_review: None,
            background_attempted: HashSet::new(),
            next_background_scan: Instant::now(),
            game_report: None,
            review_progress: None,
            review_subject: Side::Red,
            analysis_available: capabilities.analysis_v1,
            profile_available: capabilities.profiles_v1,
            study_line: 0,
            study_ply: 0,
            co_up,
            co_up_choice,
            co_up_reveal: None,
            selected: None,
            review: None,
            message: String::new(),
            home,
            time,
            untimed_choice,
            ruleset,
            request_prefix: format!(
                "ui-{}-{}",
                std::process::id(),
                SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos()
            ),
            request_no: 0,
        })
    }

    fn next_request_id(&mut self) -> Result<Id, Box<dyn std::error::Error>> {
        self.request_no = self
            .request_no
            .checked_add(1)
            .ok_or("request ID exhausted")?;
        Ok(format!("{}-{}", self.request_prefix, self.request_no).try_into()?)
    }
    fn leave_puzzle(&mut self) -> Result<(), Box<dyn std::error::Error>> {
        if self.puzzle.is_none() {
            return Ok(());
        }
        self.cancel_puzzle_analysis();
        self.cancel_search();
        if self.puzzle.as_ref().is_some_and(|p| {
            p.attempt().mode == AttemptMode::SelfSolve
                && p.attempt().phase == AttemptPhase::Active
                && p.attempt().state.status == Status::Active
        }) {
            self.return_live();
            self.intent(Action::Pause {})?;
        }
        self.puzzle = None;
        self.live = None;
        self.puzzle_analysis = AnalysisSession::default();
        self.study_line = 0;
        self.study_ply = 0;
        Ok(())
    }
    fn prepare_puzzle_switch(&mut self) -> Result<(), Box<dyn std::error::Error>> {
        if self.machine_clock_running() {
            return Err("Đợi máy đi xong.".into());
        }
        self.leave_puzzle()?;
        self.clear_game_review();
        self.cancel_search();
        self.pause_co_up()?;
        if self
            .live
            .as_ref()
            .is_some_and(|v| v.snapshot.status == Status::Active)
        {
            if !self.can_pause() {
                return Err("Hãy kết thúc ván thi đấu trước.".into());
            }
            self.return_live();
            self.intent(Action::Pause {})?;
        }
        Ok(())
    }
    fn install_puzzle(&mut self, puzzle: PuzzleSession) -> Result<(), Box<dyn std::error::Error>> {
        self.live = Some(self.host.state(&puzzle.attempt().state.match_id)?);
        self.co_up = None;
        self.co_up_choice = false;
        self.co_up_reveal = None;
        self.engine_choice = self.live.as_ref().and_then(|s| s.engine);
        self.ruleset = puzzle.attempt().terms.ruleset;
        self.home = false;
        self.review = None;
        self.selected = None;
        self.study_line = 0;
        self.study_ply = 0;
        self.puzzle_analysis = AnalysisSession::default();
        self.puzzle = Some(puzzle);
        self.message.clear();
        self.restore_puzzle_report()?;
        Ok(())
    }
    pub fn start_puzzle(&mut self, index: usize) -> Result<(), Box<dyn std::error::Error>> {
        let entry = self.puzzles.get(index).ok_or("Thế chưa có")?.clone();
        self.prepare_puzzle_switch()?;
        let request = self.next_request_id()?;
        let puzzle = PuzzleSession::start(&self.host, self.who.clone(), &entry, request)?;
        self.install_puzzle(puzzle)
    }
    pub fn saved_puzzles(&self) -> Vec<dt_host::AttemptSummary> {
        self.host.attempts(&self.who).unwrap_or_default()
    }
    pub fn reopen_puzzle(&mut self, id: &Id) -> Result<(), Box<dyn std::error::Error>> {
        self.prepare_puzzle_switch()?;
        let puzzle = PuzzleSession::reopen(&self.host, self.who.clone(), id)?;
        self.install_puzzle(puzzle)
    }
    pub fn puzzle_source(&self) -> Option<AnalysisSource> {
        Some(AnalysisSource::Puzzle {
            attempt: Box::new(self.puzzle.as_ref()?.attempt().clone()),
        })
    }
    fn restore_puzzle_report(&mut self) -> Result<(), Box<dyn std::error::Error>> {
        let Some(source) = self.puzzle_source() else {
            return Ok(());
        };
        let p = self.puzzle.as_ref().unwrap();
        if let Some(report) = self
            .host
            .attempt_report(&self.who, &p.attempt().attempt_id)?
        {
            if self.puzzle_analysis.start(report.job.clone(), &source) {
                self.puzzle_analysis.accept(&report, &source);
            }
        }
        Ok(())
    }
    pub fn puzzle_panel(&self) -> Option<AnalysisPanel<'_>> {
        // Panel owns references to presentation, not the temporary source.
        let source = self.puzzle_source()?;
        Some(self.puzzle_analysis.panel(&source))
    }
    pub fn cancel_puzzle_analysis(&mut self) {
        self.puzzle_analysis.cancel();
        if let Some(worker) = self.puzzle_worker.take() {
            worker.waiting.cancel.cancel();
            // No stale finding is eligible to be persisted.
            let _ = self
                .host
                .finish_assessment(&worker.waiting.job.analysis_id, None);
        }
    }
    pub fn begin_puzzle_analysis(&mut self) -> Result<(), Box<dyn std::error::Error>> {
        let p = self.puzzle.as_ref().ok_or("Chưa có lượt giải")?;
        let source = self.puzzle_source().ok_or("Chưa có lượt giải")?;
        if !p.attempt().ready_for_assessment() {
            return Err("Hãy nộp lượt giải trước.".into());
        }
        if self.puzzle_worker.is_some() {
            return Ok(());
        }
        let waiting = self.host.assess(&self.who, &p.attempt().attempt_id)?;
        if !self.puzzle_analysis.start(waiting.job.clone(), &source) {
            waiting.cancel.cancel();
            let _ = self.host.finish_assessment(&waiting.job.analysis_id, None);
            return Err("Job đánh giá không khớp lượt giải.".into());
        }
        let run = waiting.clone();
        let (tx, results) = mpsc::channel();
        if let Err(e) = std::thread::Builder::new()
            .name("dt-puzzle-assess".into())
            .spawn(move || {
                let result = assess(&run.job, &run.cancel).map_err(|e| e.to_string());
                let _ = tx.send(result);
            })
        {
            waiting.cancel.cancel();
            self.puzzle_analysis.cancel();
            let _ = self.host.finish_assessment(&waiting.job.analysis_id, None);
            return Err(e.into());
        }
        self.puzzle_worker = Some(PuzzleAnalysis { waiting, results });
        Ok(())
    }
    pub fn poll_puzzle_analysis(&mut self) -> Result<bool, Box<dyn std::error::Error>> {
        let Some(worker) = self.puzzle_worker.as_ref() else {
            return Ok(false);
        };
        let result = match worker.results.try_recv() {
            Ok(result) => result,
            Err(mpsc::TryRecvError::Empty) => return Ok(false),
            Err(mpsc::TryRecvError::Disconnected) => Err("Luồng đánh giá đã dừng.".into()),
        };
        let worker = self.puzzle_worker.take().unwrap();
        let Some(source) = self.puzzle_source() else {
            self.puzzle_analysis.reset();
            worker.waiting.cancel.cancel();
            let _ = self
                .host
                .finish_assessment(&worker.waiting.job.analysis_id, None);
            return Ok(false);
        };
        if source != worker.waiting.job.source {
            self.puzzle_analysis.reset();
            worker.waiting.cancel.cancel();
            let _ = self
                .host
                .finish_assessment(&worker.waiting.job.analysis_id, None);
            return Ok(false);
        }
        match result {
            Ok(findings) => match self
                .host
                .finish_assessment(&worker.waiting.job.analysis_id, findings)
            {
                Ok(Some(report)) => {
                    if self.puzzle_analysis.accept(&report, &source) {
                        Ok(true)
                    } else {
                        self.puzzle_analysis.cancel();
                        Err("Báo cáo không khớp lượt giải.".into())
                    }
                }
                Ok(None) => {
                    self.puzzle_analysis.cancel();
                    Ok(true)
                }
                Err(e) => {
                    self.puzzle_analysis.cancel();
                    Err(e.into())
                }
            },
            Err(e) => {
                self.puzzle_analysis.cancel();
                worker.waiting.cancel.cancel();
                let _ = self
                    .host
                    .finish_assessment(&worker.waiting.job.analysis_id, None);
                Err(e.into())
            }
        }
    }
    // The immutable source is independently derived from the actual saved
    // Host state, never from a renderer, currently selected square, or job.
    fn game_source(&self, subject: Side) -> Option<AnalysisSource> {
        if !self.analysis_available || self.puzzle.is_some() || self.co_up.is_some() {
            return None;
        }
        Self::source_from_match(self.live.as_ref()?, subject)
    }
    fn source_from_match(live: &MatchState, subject: Side) -> Option<AnalysisSource> {
        if live.snapshot.status != Status::Finished {
            return None;
        }
        let holder = if subject == Side::Red {
            &live.setup.red
        } else {
            &live.setup.black
        };
        let profile_id = (holder.as_str() != dt_host::ENGINE_ID
            && live.setup.red != live.setup.black)
            .then(|| holder.clone());
        let pace = match live.rules.pace {
            "standard" => Pace::Standard,
            "rapid" => Pace::Rapid,
            _ => return None,
        };
        Some(AnalysisSource::Game {
            state: Box::new(live.snapshot.clone()),
            subject,
            profile_id,
            terms: RuleTerms {
                ruleset: live.snapshot.ruleset,
                pace,
                rule_edition: live.rules.rule_edition.try_into().ok()?,
            },
        })
    }
    pub fn can_review_game(&self) -> bool {
        !self.home && self.game_source(self.review_subject).is_some()
    }
    fn current_versions(job: &dt_protocol::analysis::AnalysisJob) -> bool {
        job.model.as_str() == dt_engine::MODEL
            && job.eval_version.as_str() == dt_engine::REVIEW_VERSION
            && job.scoring_version.as_str() == dt_engine::scoring::SCORING_VERSION
    }
    pub fn load_game_review(&mut self, subject: Side) -> Result<(), Box<dyn std::error::Error>> {
        self.clear_game_review();
        self.review_subject = subject;
        let source = self
            .game_source(subject)
            .ok_or("Chưa có ván thường đã kết thúc")?;
        if let Some(report) = self
            .host
            .game_report(&self.who, &source.state().match_id, subject)?
        {
            if Self::current_versions(&report.job)
                && self.game_analysis.start(report.job.clone(), &source)
                && self.game_analysis.accept(&report, &source)
            {
                self.game_report = Some(report);
            }
        }
        Ok(())
    }
    pub fn game_panel(&self) -> Option<AnalysisPanel<'_>> {
        let source = self.game_source(self.review_subject)?;
        Some(self.game_analysis.panel(&source))
    }
    pub fn cancel_game_review(&mut self) {
        self.game_analysis.cancel();
        self.game_worker = None; // drops receiver and cancels real token
        self.review_progress = None;
    }
    fn clear_game_review(&mut self) {
        self.cancel_game_review();
        self.cancel_background_review();
        self.game_analysis = AnalysisSession::default();
        self.game_report = None;
    }
    pub fn begin_game_review(&mut self) -> Result<(), Box<dyn std::error::Error>> {
        if self.game_worker.is_some() {
            return Ok(());
        }
        let source = self
            .game_source(self.review_subject)
            .ok_or("Chưa có ván thường đã kết thúc")?;
        if self.home {
            return Err("Hãy mở ván trước.".into());
        }
        self.cancel_search();
        self.cancel_puzzle_analysis();
        let waiting =
            self.host
                .review_game(&self.who, &source.state().match_id, self.review_subject)?;
        if !Self::current_versions(&waiting.job)
            || !self.game_analysis.start(waiting.job.clone(), &source)
        {
            waiting.cancel.cancel();
            return Err("Job phân tích không khớp ván.".into());
        }
        let run = waiting.clone();
        let (tx, events) = mpsc::channel();
        if let Err(e) = std::thread::Builder::new()
            .name("dt-game-review".into())
            .spawn(move || {
                let result = dt_engine::review(&run.job, &run.cancel, |n, all| {
                    let _ = tx.send(ReviewEvent::Progress(n, all));
                })
                .map_err(|e| e.to_string());
                let _ = tx.send(ReviewEvent::Finished(Box::new(result)));
            })
        {
            waiting.cancel.cancel();
            self.game_analysis.cancel();
            return Err(e.into());
        }
        self.review_progress = None;
        self.message.clear();
        self.game_worker = Some(GameReview { waiting, events });
        Ok(())
    }
    pub fn poll_game_review(&mut self) -> Result<bool, Box<dyn std::error::Error>> {
        let Some(worker) = self.game_worker.as_ref() else {
            return Ok(false);
        };
        let Some(source) = self.game_source(self.review_subject) else {
            self.clear_game_review();
            return Ok(true);
        };
        if self.home || source != worker.waiting.job.source {
            self.clear_game_review();
            return Ok(true);
        }
        let mut changed = false;
        loop {
            match worker.events.try_recv() {
                Ok(ReviewEvent::Progress(n, all)) => {
                    if all > 0
                        && n <= all
                        && self
                            .review_progress
                            .is_none_or(|(old, total)| n >= old && total == all)
                    {
                        self.review_progress = Some((n, all));
                        changed = true;
                    }
                }
                Ok(ReviewEvent::Finished(result)) => {
                    let worker = self.game_worker.take().unwrap();
                    self.review_progress = None;
                    let review = match *result {
                        Ok(review)
                            if review.report.job == worker.waiting.job
                                && review.report.validate().is_ok() =>
                        {
                            review
                        }
                        Ok(_) => {
                            self.game_analysis.cancel();
                            return Err("Báo cáo không khớp ván.".into());
                        }
                        Err(e) => {
                            self.game_analysis.cancel();
                            return Err(e.into());
                        }
                    };
                    if review.report.status == ReportState::Cancelled {
                        self.game_analysis.cancel();
                        // Real cancelled result is accepted by Host, never recorded.
                        let _ = self.host.finish_review(review)?;
                        return Ok(true);
                    }
                    match self.host.finish_review(review) {
                        Ok(Some(report)) if self.game_analysis.accept(&report, &source) => {
                            // B retains a complete saved review if a later
                            // run is provisional. Display the authoritative
                            // saved report, consistent with reopen/profile.
                            if let Some(saved) = self.host.game_report(
                                &self.who,
                                &source.state().match_id,
                                self.review_subject,
                            )? {
                                if saved != report
                                    && saved.status == ReportState::Complete
                                    && Self::current_versions(&saved.job)
                                    && saved.job.source == source
                                {
                                    let mut session = AnalysisSession::default();
                                    if session.start(saved.job.clone(), &source)
                                        && session.accept(&saved, &source)
                                    {
                                        self.game_analysis = session;
                                        self.game_report = Some(saved);
                                        self.refresh_adaptive_level();
                                        self.message =
                                            "Lần chấm lại tạm tính; giữ báo cáo đầy đủ trước."
                                                .into();
                                        return Ok(true);
                                    }
                                }
                            }
                            self.game_report = Some(report);
                            self.refresh_adaptive_level();
                            return Ok(true);
                        }
                        Ok(_) => {
                            self.game_analysis.cancel();
                            return Err("Host không nhận báo cáo hiện tại.".into());
                        }
                        Err(e) => {
                            self.game_analysis.cancel();
                            return Err(e.into());
                        }
                    }
                }
                Err(mpsc::TryRecvError::Empty) => return Ok(changed),
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.cancel_game_review();
                    return Err("Luồng phân tích đã dừng.".into());
                }
            }
        }
    }
    // Automatic training is idle-only and refers to a finished, dated
    // ordinary machine game. It never overlaps the live search or clocks.
    pub fn auto_reviewing(&self) -> bool {
        self.background_review.is_some()
    }
    fn cancel_background_review(&mut self) {
        self.background_review = None; // real CancelToken in GameReview::drop
        self.next_background_scan = Instant::now();
    }
    fn can_background_review(&self) -> bool {
        self.analysis_available
            && self.profile_available
            && self.puzzle.is_none()
            && self.game_worker.is_none()
            && self.puzzle_worker.is_none()
            && self.search.is_none()
            && self.match_status() != Some(Status::Active)
    }
    pub fn poll_background_review(&mut self) -> Result<bool, Box<dyn std::error::Error>> {
        if !self.can_background_review() {
            let changed = self.background_review.is_some();
            if changed {
                self.cancel_background_review();
            }
            return Ok(changed);
        }
        if let Some(job) = self.background_review.as_ref() {
            loop {
                match job.events.try_recv() {
                    Ok(ReviewEvent::Progress(_, _)) => {}
                    Ok(ReviewEvent::Finished(result)) => {
                        let worker = self.background_review.take().unwrap();
                        let source = &worker.waiting.job.source;
                        let id = source.state().match_id.clone();
                        let subject = source.subject();
                        self.background_attempted.insert(id.clone());
                        self.next_background_scan = Instant::now() + Duration::from_secs(2);
                        let state = self.host.state(&id)?;
                        if Self::source_from_match(&state, subject).as_ref() != Some(source) {
                            return Ok(true);
                        }
                        let review = match *result {
                            Ok(review)
                                if review.report.job == worker.waiting.job
                                    && review.report.validate().is_ok() =>
                            {
                                review
                            }
                            Ok(_) => return Err("Báo cáo tự động không khớp ván.".into()),
                            Err(e) => return Err(e.into()),
                        };
                        let saved = self.host.finish_review(review)?;
                        if saved.is_some() {
                            self.refresh_adaptive_level();
                            // Update the open finished game, if still the same
                            // subject. The authoritative saved Host projection
                            // may retain an older complete report.
                            if self.game_source(self.review_subject).as_ref() == Some(source) {
                                if let Some(report) =
                                    self.host.game_report(&self.who, &id, subject)?
                                {
                                    let mut session = AnalysisSession::default();
                                    if Self::current_versions(&report.job)
                                        && session.start(report.job.clone(), source)
                                        && session.accept(&report, source)
                                    {
                                        self.game_analysis = session;
                                        self.game_report = Some(report);
                                    }
                                }
                            }
                        }
                        return Ok(true);
                    }
                    Err(mpsc::TryRecvError::Empty) => return Ok(false),
                    Err(mpsc::TryRecvError::Disconnected) => {
                        let worker = self.background_review.take().unwrap();
                        self.background_attempted
                            .insert(worker.waiting.job.source.state().match_id.clone());
                        self.next_background_scan = Instant::now() + Duration::from_secs(2);
                        return Err("Luồng đánh giá tự động đã dừng.".into());
                    }
                }
            }
        }
        if Instant::now() < self.next_background_scan {
            return Ok(false);
        }
        self.next_background_scan = Instant::now() + Duration::from_secs(3);
        for item in self
            .host
            .list()?
            .into_iter()
            .filter(|v| v.engine.is_some() && v.status == Status::Finished)
        {
            let id = item.match_id;
            if self.background_attempted.contains(&id) {
                continue;
            }
            let seat = item.engine.unwrap();
            let subject = if seat.side == Side::Red {
                Side::Black
            } else {
                Side::Red
            };
            let state = self.host.state(&id)?;
            let Some(source) = Self::source_from_match(&state, subject) else {
                continue;
            };
            if !matches!(&source,AnalysisSource::Game{profile_id:Some(profile),..} if profile==&self.who)
            {
                self.background_attempted.insert(id);
                continue;
            }
            if self.host.game_report(&self.who, &id, subject)?.is_some() {
                self.background_attempted.insert(id);
                continue;
            }
            let waiting = self.host.review_game(&self.who, &id, subject)?;
            if !Self::current_versions(&waiting.job) || waiting.job.source != source {
                waiting.cancel.cancel();
                self.background_attempted.insert(id);
                return Err("Job tự động không khớp ván đã kết thúc.".into());
            }
            let run = waiting.clone();
            let (tx, events) = mpsc::channel();
            if let Err(e) = std::thread::Builder::new()
                .name("dt-background-review".into())
                .spawn(move || {
                    let result = dt_engine::review(&run.job, &run.cancel, |_, _| {})
                        .map_err(|e| e.to_string());
                    let _ = tx.send(ReviewEvent::Finished(Box::new(result)));
                })
            {
                waiting.cancel.cancel();
                self.background_attempted.insert(id);
                return Err(e.into());
            }
            self.background_review = Some(GameReview { waiting, events });
            return Ok(true);
        }
        self.next_background_scan = Instant::now() + Duration::from_secs(30);
        Ok(false)
    }
    pub fn learning_status(&self) -> Option<String> {
        self.learning_status
            .as_ref()
            .and_then(|s| s.lock().ok().map(|s| s.clone()))
    }
    pub fn training_profile(&self) -> Result<ProfileSummary, Box<dyn std::error::Error>> {
        if !self.profile_available {
            return Err("Host chưa hỗ trợ hồ sơ.".into());
        }
        let profile = self.host.profile(&self.who)?;
        profile.validate()?;
        if profile.profile_id != self.who
            || profile.scoring_version.as_str() != dt_engine::scoring::SCORING_VERSION
            || profile.model.as_str() != dt_engine::MODEL
            || profile.eval_version.as_str() != dt_engine::REVIEW_VERSION
        {
            return Err("Hồ sơ không khớp phiên bản hiện tại.".into());
        }
        Ok(profile)
    }

    pub fn puzzle_action(
        &mut self,
        action: AttemptAction,
    ) -> Result<(), Box<dyn std::error::Error>> {
        self.cancel_search();
        self.cancel_puzzle_analysis();
        let retry = matches!(action, AttemptAction::Retry {});
        let request = self.next_request_id()?;
        let p = self.puzzle.as_mut().ok_or("Chưa có lượt giải")?;
        let receipt = p.command(&self.host, action, request)?;
        if retry && receipt.ok {
            self.live = Some(self.host.state(&p.attempt().state.match_id)?);
            self.puzzle_analysis = AnalysisSession::default();
            self.study_line = 0;
            self.study_ply = 0;
            self.review = None;
        }
        self.finish_receipt(receipt)
    }
    pub fn reveal_puzzle(&mut self) -> Result<(), Box<dyn std::error::Error>> {
        self.cancel_search();
        self.cancel_puzzle_analysis();
        let request = self.next_request_id()?;
        let p = self.puzzle.as_mut().ok_or("Chưa có lượt giải")?;
        if !p.reveal(&self.host, request)? {
            return Err("Host chưa nhận yêu cầu xem lời giải.".into());
        }
        self.puzzle_analysis.reset();
        self.study_line = 0;
        self.study_ply = 0;
        self.review = None;
        self.selected = None;
        self.refresh()?;
        Ok(())
    }
    pub fn study_move(&mut self, delta: isize) {
        if let Some(line) = self
            .puzzle
            .as_ref()
            .and_then(|p| p.study())
            .and_then(|s| s.lines().get(self.study_line))
        {
            self.study_ply = self
                .study_ply
                .saturating_add_signed(delta)
                .min(line.moves.len());
        }
    }
    pub fn study_select(&mut self, delta: isize) {
        if let Some(study) = self.puzzle.as_ref().and_then(|p| p.study()) {
            self.study_line = self
                .study_line
                .saturating_add_signed(delta)
                .min(study.lines().len().saturating_sub(1));
            self.study_ply = 0;
        }
    }
    pub fn study_board(&self) -> Option<&Board> {
        self.puzzle
            .as_ref()?
            .study()?
            .lines()
            .get(self.study_line)?
            .board_at(self.study_ply)
    }
    pub fn study_label(&self) -> Option<String> {
        let line = self
            .puzzle
            .as_ref()?
            .study()?
            .lines()
            .get(self.study_line)?;
        let source = match line.kind {
            StudyKind::Book => "Biến trong sách",
            StudyKind::VerifiedContinuation => "Biến đã kiểm chứng",
        };
        Some(format!(
            "{source} · {}/{}",
            self.study_ply,
            line.moves.len()
        ))
    }
    pub fn close_puzzle_study(&mut self) {
        if let Some(p) = self.puzzle.as_mut() {
            p.close_study();
        }
        self.study_line = 0;
        self.study_ply = 0;
    }
    fn refresh_adaptive_level(&mut self) {
        self.adaptive_level = self.training_profile().ok().as_ref().and_then(rank_level);
    }
    fn save_machine_settings(&mut self, settings: QuickSettings) {
        if self.last_machine != settings || !self.quick_path.exists() {
            self.last_machine = settings;
            if let Err(e) = write_quick_settings(&self.quick_path, settings) {
                self.message = format!("Chưa lưu được thiết lập máy: {e}");
            }
        }
    }
    pub fn remember_machine_settings(&mut self) {
        if !self.home || self.co_up_choice {
            return;
        }
        if let Some(seat) = self.engine_choice {
            self.save_machine_settings(QuickSettings {
                version: 1,
                seat,
                control: self.chosen_control(),
                ruleset: self.ruleset,
                adaptive: self.adaptive_choice,
            });
        }
    }
    pub fn choose_machine(&mut self) {
        self.co_up_choice = false;
        let q = self.last_machine;
        self.engine_choice = Some(q.seat);
        self.adaptive_choice = q.adaptive;
        self.time = q.control.unwrap_or(TimeControl::RAPID);
        self.untimed_choice = q.control.is_none();
        self.ruleset = q.ruleset;
    }
    /// Switch the cờ úp setup between two people and the machine. The saved
    /// ordinary machine setup is only the starting point, never overwritten.
    pub fn toggle_co_up_machine(&mut self) {
        self.engine_choice = match self.engine_choice {
            Some(_) => None,
            None => Some(self.last_machine.seat),
        };
    }
    pub fn choose_adaptive(&mut self, adaptive: bool) {
        self.adaptive_choice = adaptive;
        if adaptive {
            self.refresh_adaptive_level();
        }
        self.remember_machine_settings();
    }
    pub fn adaptive_level(&self) -> Option<Level> {
        self.adaptive_level
    }
    fn effective_seat(&mut self, seat: EngineSeat, adaptive: bool) -> EngineSeat {
        if adaptive {
            self.refresh_adaptive_level();
        }
        select_strength(seat, adaptive, self.adaptive_level)
    }
    pub fn quick_play(&mut self) -> Result<(), Box<dyn std::error::Error>> {
        // Refresh last machine preferences only from a machine setup editor.
        self.remember_machine_settings();
        self.choose_machine();
        self.start_from(None)
    }
    pub fn quick_description(&self) -> String {
        let q = if self.home && !self.co_up_choice {
            self.engine_choice
                .map(|seat| QuickSettings {
                    version: 1,
                    seat,
                    control: self.chosen_control(),
                    ruleset: self.ruleset,
                    adaptive: self.adaptive_choice,
                })
                .unwrap_or(self.last_machine)
        } else {
            self.last_machine
        };
        let level = if q.adaptive {
            self.adaptive_level.unwrap_or(q.seat.level)
        } else {
            q.seat.level
        };
        let level = match level {
            Level::Easy => "Dễ",
            Level::Medium => "Vừa",
            Level::Hard => "Khó",
        };
        let mode = if q.adaptive {
            format!("Tự động · {level}")
        } else {
            level.into()
        };
        let human = if q.seat.side == Side::Black {
            "Đỏ"
        } else {
            "Đen"
        };
        let time = q.control.map_or("Không giờ".into(), |t| {
            format!("{}+{}", t.base_s.get() / 60, t.increment_s)
        });
        format!("{mode} · {human} · {time}")
    }
    pub fn chosen_control(&self) -> Option<TimeControl> {
        (!self.untimed_choice).then_some(self.time)
    }
    pub fn start_new(&mut self) -> Result<(), Box<dyn std::error::Error>> {
        self.start_from(None)
    }

    /// Validate the chosen start before changing a currently open match.
    pub fn prepare_start(
        &self,
        start: Option<&Start>,
    ) -> Result<Setup, Box<dyn std::error::Error>> {
        let setup = Setup {
            red: self.who.clone(),
            black: self.who.clone(),
            ruleset: self.ruleset,
            control: self.chosen_control(),
            allow_undo: self.ruleset == Ruleset::CasualV1,
            initial_board: None,
            initial_turn: None,
        };
        if let Some(start) = start {
            let setup = setup.starting_from(start)?;
            let board = setup.initial_board.as_ref().ok_or("Thiếu thế bắt đầu")?;
            let turn = match setup.initial_turn.ok_or("Thiếu lượt đi")? {
                dt_protocol::Side::Red => dt_rules::Color::Red,
                dt_protocol::Side::Black => dt_rules::Color::Black,
            };
            let pos = dt_rules::Position::from_board(board.cells().try_into()?, turn)?;
            let rules = setup.ruleset.as_str().parse()?;
            let pace = if self.chosen_control().is_some_and(TimeControl::is_rapid) {
                dt_rules::Pace::Rapid
            } else {
                dt_rules::Pace::Standard
            };
            if pos.outcome_at(rules, pace).is_some() {
                return Err("Thế tự chọn đã kết thúc".into());
            }
            Ok(setup)
        } else {
            Ok(setup)
        }
    }

    pub fn start_from(&mut self, start: Option<&Start>) -> Result<(), Box<dyn std::error::Error>> {
        if self.co_up_choice {
            self.leave_puzzle()?;
            if start.is_some() {
                return Err("Cờ úp chưa hỗ trợ cờ chấp hoặc cờ thế.".into());
            }
            return self.create_co_up(self.chosen_control(), self.engine_choice);
        }
        let setup = self.prepare_start(start)?;
        let preferences = self.engine_choice.map(|seat| QuickSettings {
            version: 1,
            seat,
            control: setup.control,
            ruleset: setup.ruleset,
            adaptive: self.adaptive_choice,
        });
        let seat = preferences.map(|q| self.effective_seat(q.seat, q.adaptive));
        self.leave_puzzle()?;
        self.create_match(setup, seat)?;
        if let Some(q) = preferences {
            self.save_machine_settings(q);
        }
        Ok(())
    }

    /// A rematch is the exact original board/turn, not the last editor draft.
    pub fn rematch(&mut self) -> Result<(), Box<dyn std::error::Error>> {
        if self.puzzle.is_some() {
            return self.puzzle_action(AttemptAction::Retry {});
        }
        if let Some(covered) = self.co_up.as_ref() {
            let control = covered.state().setup.control;
            let seat = covered.state().engine;
            self.co_up_choice = true;
            return self.create_co_up(control, seat);
        }
        let Some(live) = self.live.as_ref() else {
            return Ok(());
        };
        let mut setup = live.setup.clone();
        let original_seat = live.engine;
        let seat = original_seat.map(|seat| self.effective_seat(seat, self.adaptive_choice));
        setup.red = self.who.clone();
        setup.black = self.who.clone();
        self.engine_choice = if self.adaptive_choice && original_seat.is_some() {
            Some(self.last_machine.seat)
        } else {
            seat
        };
        self.ruleset = setup.ruleset;
        self.untimed_choice = setup.control.is_none();
        if let Some(control) = setup.control {
            self.time = control;
        }
        self.return_live();
        self.create_match(setup, seat)
    }

    fn pause_co_up(&mut self) -> Result<(), Box<dyn std::error::Error>> {
        if let Some(session) = self.co_up.as_mut() {
            session.return_live();
            self.review = None;
            self.selected = None;
            self.co_up_reveal = None;
            if session.state().snapshot.status == Status::Active {
                session.intent(&self.host, Action::Pause {})?;
            }
        }
        Ok(())
    }
    fn create_co_up(
        &mut self,
        control: Option<TimeControl>,
        seat: Option<EngineSeat>,
    ) -> Result<(), Box<dyn std::error::Error>> {
        self.clear_game_review();
        self.cancel_search();
        self.pause_co_up()?;
        if self
            .live
            .as_ref()
            .is_some_and(|s| s.snapshot.status == Status::Active)
        {
            if !self.can_pause() {
                return Err("Hãy kết thúc ván thi đấu trước khi tạo ván khác.".into());
            }
            self.return_live();
            self.intent(Action::Pause {})?;
        }
        let session = CoUpSession::start_with(&self.host, self.who.clone(), control, seat)?;
        self.co_up = Some(session);
        self.live = None;
        self.co_up_reveal = None;
        self.co_up_choice = true;
        self.engine_choice = seat;
        self.home = false;
        self.review = None;
        self.selected = None;
        self.message.clear();
        Ok(())
    }
    fn create_match(
        &mut self,
        setup: Setup,
        seat: Option<EngineSeat>,
    ) -> Result<(), Box<dyn std::error::Error>> {
        self.clear_game_review();
        self.cancel_search();
        self.pause_co_up()?;
        if self
            .live
            .as_ref()
            .is_some_and(|s| s.snapshot.status == Status::Active)
        {
            if !self.can_pause() {
                return Err("Hãy kết thúc ván thi đấu trước khi tạo ván khác.".into());
            }
            self.return_live();
            self.intent(Action::Pause {})?;
        }
        let list = self.host.list()?;
        let covered = self.host.list_co_up()?;
        let mut n = 1u32;
        let id = loop {
            let name = format!("DT{n:02}");
            if !list.iter().any(|s| s.match_id.as_str() == name)
                && !covered.iter().any(|s| s.match_id.as_str() == name)
            {
                break Id::try_from(name)?;
            }
            n = n.checked_add(1).ok_or("match ID exhausted")?;
        };
        self.live = Some(if let Some(seat) = seat {
            self.host.create_vs_engine(&id, setup, seat)?
        } else {
            self.host.create(&id, setup)?
        });
        self.co_up = None;
        self.co_up_reveal = None;
        self.co_up_choice = false;
        self.home = false;
        self.review = None;
        self.selected = None;
        self.message.clear();
        Ok(())
    }
    fn co_up_update(
        &mut self,
        f: impl FnOnce(&mut CoUpSession, &Host) -> Result<CoUpUpdate, Box<dyn std::error::Error>>,
    ) -> Result<bool, Box<dyn std::error::Error>> {
        let session = self.co_up.as_mut().ok_or("Chưa có ván cờ úp.")?;
        let result = f(session, &self.host);
        self.selected = session.selected();
        self.review = session.review();
        if self
            .co_up_reveal
            .as_ref()
            .is_some_and(|cue| !cue.matches_snapshot(&session.state().snapshot))
        {
            self.co_up_reveal = None;
        }
        match result {
            Ok(update) => {
                if update.reveal.is_some() {
                    self.co_up_reveal = update.reveal;
                }
                Ok(update.changed)
            }
            Err(e) => {
                self.co_up_reveal = None;
                Err(e)
            }
        }
    }
    pub fn refresh(&mut self) -> Result<bool, Box<dyn std::error::Error>> {
        if self.co_up.is_some() {
            return self.co_up_update(|session, host| session.refresh(host));
        }
        let Some(old) = self.live.as_ref() else {
            return Ok(false);
        };
        let state = self.host.state(&old.snapshot.match_id)?;
        let puzzle_changed = if let Some(p) = self.puzzle.as_mut() {
            p.refresh(&self.host)?
        } else {
            false
        };
        let newly_finished =
            old.snapshot.status != Status::Finished && state.snapshot.status == Status::Finished;
        let changed = puzzle_changed
            || old.snapshot.rev != state.snapshot.rev
            || clock_seconds(old) != clock_seconds(&state);
        if old.snapshot.rev != state.snapshot.rev {
            self.cancel_search();
            self.selected = None;
            if let Some(ply) = self.review.as_mut() {
                *ply = (*ply).min(state.snapshot.history.len());
            }
        }
        self.live = Some(state);
        if newly_finished {
            self.next_background_scan = Instant::now();
        }
        Ok(changed)
    }
    pub fn seat(&self) -> Option<EngineSeat> {
        match self.co_up_state() {
            Some(covered) => covered.engine,
            None => self.live.as_ref()?.engine,
        }
    }
    pub fn human_side(&self) -> Option<Side> {
        self.seat().map(|seat| {
            if seat.side == Side::Red {
                Side::Black
            } else {
                Side::Red
            }
        })
    }
    pub fn machine_turn(&self) -> bool {
        if let Some(session) = self.co_up.as_ref() {
            return session.machine_turn();
        }
        self.seat()
            .zip(self.snapshot())
            .is_some_and(|(seat, s)| s.turn == seat.side && s.status == Status::Active)
    }
    /// A view change must not stop search while the machine's clock runs.
    /// Review on the human's own clock, untimed games, and paused/finished
    /// matches remains available.
    pub fn machine_clock_running(&self) -> bool {
        let clock = match self.co_up_state() {
            Some(covered) => covered.clock,
            None => self.live.as_ref().and_then(|s| s.clock),
        };
        self.machine_turn() && clock.is_some()
    }
    pub fn can_play(&self) -> bool {
        !self.home
            && self.puzzle.as_ref().is_none_or(PuzzleSession::can_play)
            && self.review.is_none()
            && !self.machine_turn()
            && self.match_status() == Some(Status::Active)
    }
    pub fn can_pause(&self) -> bool {
        if self.puzzle.as_ref().is_some_and(|p| {
            p.attempt().mode != AttemptMode::SelfSolve || p.attempt().phase != AttemptPhase::Active
        }) {
            return false;
        }
        self.match_status() == Some(Status::Paused)
            || self.live.as_ref().is_none_or(|s| {
                s.engine.is_none()
                    || s.setup.control.is_none()
                    || s.snapshot.ruleset == Ruleset::CasualV1
            })
    }
    pub fn cancel_search(&mut self) {
        if let Some(search) = self.search.take() {
            if let EngineRequest::Search { search_id, .. } = &search.request {
                if let Some(engine) = &self.engine {
                    engine.cancel(search_id);
                }
            }
        }
        if let Some((search_id, _)) = self.co_up_search.take() {
            if let Some(engine) = &self.engine {
                engine.cancel(&search_id);
            }
        }
        self.hint_move = None;
        self.hint_origin = None;
        self.hint_depth = None;
        self.hint_pv.clear();
        self.search_depth = None;
        self.failed_search = None;
    }
    fn start_search(
        &mut self,
        job: EngineJob,
        hint: bool,
        idea_only: bool,
    ) -> Result<(), Box<dyn std::error::Error>> {
        let request = job.request.clone();
        if self.engine.is_none() {
            self.engine = Some(Engine::start(64 << 20)?);
        }
        let (tx, events) = mpsc::channel();
        self.engine.as_ref().unwrap().search(job, move |event| {
            let _ = tx.send(event);
        })?;
        self.search_depth = None;
        self.search = Some(Search {
            request,
            events,
            hint,
            idea_only,
        });
        Ok(())
    }
    pub fn engine_failed(&self) -> bool {
        if let Some(covered) = self.co_up_state() {
            let now = (covered.snapshot.match_id.clone(), covered.snapshot.rev);
            return self.failed_search == Some(now);
        }
        self.snapshot().is_some_and(|s| {
            self.failed_search
                .as_ref()
                .is_some_and(|(id, rev)| *id == s.match_id && *rev == s.rev)
        })
    }
    pub fn hint_pending(&self) -> bool {
        self.search.as_ref().is_some_and(|s| s.hint)
    }
    pub fn can_hint(&self) -> bool {
        self.can_play() && self.co_up.is_none() && self.seat().is_some() && self.search.is_none()
    }
    pub fn request_hint(&mut self) -> Result<(), Box<dyn std::error::Error>> {
        self.request_hint_level(HintRequestLevel::Move)
    }
    pub fn request_hint_level(
        &mut self,
        level: HintRequestLevel,
    ) -> Result<(), Box<dyn std::error::Error>> {
        if !self.can_hint() {
            return Ok(());
        }
        let id = self.snapshot().ok_or("Chưa có ván")?.match_id.clone();
        let job = if self.puzzle.is_some() {
            let request = self.next_request_id()?;
            let Some(job) = self
                .puzzle
                .as_mut()
                .unwrap()
                .request_hint(&self.host, level, request)?
            else {
                return Err("Host từ chối gợi ý.".into());
            };
            job
        } else {
            self.host.hint(&self.who, &id, Level::Medium)?
        };
        self.hint_move = None;
        self.hint_origin = None;
        self.hint_depth = None;
        self.hint_pv.clear();
        self.start_search(job, true, level == HintRequestLevel::Idea)?;
        self.message = "Đang tìm gợi ý…".into();
        Ok(())
    }
    /// Only the Host can commit a machine move. Hint and stale events never write.
    pub fn poll_engine(&mut self) -> Result<bool, Box<dyn std::error::Error>> {
        if self.home
            || self.review.is_some()
            || self.seat().is_none()
            || self.match_status() != Some(Status::Active)
        {
            self.cancel_search();
            return Ok(false);
        }
        if self.co_up.is_some() {
            return self.poll_co_up_engine();
        }
        let current = self.snapshot().unwrap().clone();
        if let Some(search) = self.search.as_ref() {
            let mut end = None;
            let mut progress = false;
            loop {
                match search.events.try_recv() {
                    Ok(event @ (EngineEvent::Best { .. } | EngineEvent::Cancelled { .. })) => {
                        end = Some(event);
                        break;
                    }
                    Ok(event @ EngineEvent::Info { depth, .. }) => {
                        if event.matches_active_search(&current, Some(&search.request))
                            && self.search_depth != Some(depth)
                        {
                            self.search_depth = Some(depth);
                            progress = true;
                        }
                    }
                    Err(mpsc::TryRecvError::Empty) => break,
                    Err(mpsc::TryRecvError::Disconnected) => {
                        let hint = search.hint;
                        self.search = None;
                        if !hint {
                            self.failed_search = Some((current.match_id.clone(), current.rev));
                        }
                        self.message = "Engine ngắt kết nối; không tự gửi nước.".into();
                        return Ok(true);
                    }
                }
            }
            if let Some(event) = end {
                let search = self.search.take().unwrap();
                self.search_depth = None;
                let candidate = event.candidate_for(&current, Some(&search.request));
                if search.hint {
                    if search.idea_only {
                        self.hint_origin = candidate.map(|mv| mv.from());
                        self.hint_move = None;
                        self.hint_depth = None;
                        self.hint_pv.clear();
                        self.message =
                            self.hint_origin.map_or("Không có gợi ý.".into(), |sq| {
                                format!("Gợi ý: quân ở ô {sq}")
                            });
                        return Ok(true);
                    }
                    self.hint_move = candidate;
                    if candidate.is_some() {
                        if let EngineEvent::Best { depth, pv, .. } = &event {
                            self.hint_depth = Some(*depth);
                            self.hint_pv = pv.clone();
                        }
                    }
                    self.message = candidate.map_or("Không có gợi ý.".into(), |mv| {
                        format!("Gợi ý: {}{}", mv.from(), mv.to())
                    });
                } else if candidate.is_some() && self.machine_turn() {
                    match self.host.submit_best(event) {
                        Ok(Some(receipt)) => {
                            if let Err(error) = self.finish_receipt(receipt) {
                                self.failed_search = Some((current.match_id.clone(), current.rev));
                                return Err(error);
                            }
                        }
                        Ok(None) => {
                            self.failed_search = Some((current.match_id.clone(), current.rev));
                            self.message = "Kết quả máy đã cũ; không tự gửi lại.".into();
                        }
                        Err(error) => {
                            self.failed_search = Some((current.match_id.clone(), current.rev));
                            return Err(error.into());
                        }
                    }
                } else {
                    self.failed_search = Some((current.match_id.clone(), current.rev));
                    self.message = "Máy không trả nước hợp lệ.".into();
                }
                return Ok(true);
            }
            return Ok(progress);
        }
        if self.machine_turn()
            && self.failed_search.as_ref() != Some(&(current.match_id.clone(), current.rev))
        {
            let result = self
                .host
                .engine_turn(&self.who, &current.match_id)
                .map_err(|e| -> Box<dyn std::error::Error> { Box::new(e) })
                .and_then(|job| self.start_search(job, false, false));
            if let Err(error) = result {
                self.failed_search = Some((current.match_id.clone(), current.rev));
                return Err(error);
            }
            self.message = "Máy đang nghĩ…".into();
            return Ok(true);
        }
        Ok(false)
    }
    /// Cờ úp has its own request type: the machine only ever receives its own
    /// seat's filtered view, prepared by the Host.
    fn poll_co_up_engine(&mut self) -> Result<bool, Box<dyn std::error::Error>> {
        if !self.machine_turn() {
            self.cancel_search();
            return Ok(false);
        }
        let Some(covered) = self.co_up_state() else {
            return Ok(false);
        };
        let now = (covered.snapshot.match_id.clone(), covered.snapshot.rev);
        if let Some((_, events)) = self.co_up_search.as_ref() {
            let mut progress = false;
            let end = loop {
                match events.try_recv() {
                    Ok(EngineEvent::Info { depth, .. }) => {
                        progress |= self.search_depth != Some(depth);
                        self.search_depth = Some(depth);
                    }
                    Ok(event) => break Some(event),
                    Err(mpsc::TryRecvError::Empty) => return Ok(progress),
                    Err(mpsc::TryRecvError::Disconnected) => break None,
                }
            };
            self.co_up_search = None;
            self.search_depth = None;
            let receipt = match end {
                Some(event) => self.host.submit_best(event),
                None => Ok(None),
            };
            match receipt {
                Ok(Some(receipt)) if receipt.ok => {
                    self.message.clear();
                    self.co_up_update(|session, host| session.refresh(host))?;
                }
                Ok(_) => {
                    self.failed_search = Some(now);
                    self.message = "Máy không trả nước hợp lệ.".into();
                }
                Err(error) => {
                    self.failed_search = Some(now);
                    return Err(error.into());
                }
            }
            return Ok(true);
        }
        if self.failed_search.as_ref() == Some(&now) {
            return Ok(false);
        }
        let started = self.start_co_up_search(&now.0);
        if let Err(error) = started {
            self.failed_search = Some(now);
            return Err(error);
        }
        self.message = "Máy đang nghĩ…".into();
        Ok(true)
    }
    fn start_co_up_search(&mut self, match_id: &Id) -> Result<(), Box<dyn std::error::Error>> {
        let job = self.host.co_up_engine_turn(&self.who, match_id)?;
        let search_id = job.search_id.clone();
        if self.engine.is_none() {
            self.engine = Some(Engine::start(64 << 20)?);
        }
        let (tx, events) = mpsc::channel();
        self.engine
            .as_ref()
            .ok_or("Engine chưa chạy")?
            .search_co_up(job, move |event| {
                let _ = tx.send(event);
            })?;
        self.search_depth = None;
        self.co_up_search = Some((search_id, events));
        Ok(())
    }
    /// All UI entrypoints share one capability gate. This includes legacy saved
    /// tournament setups, which may contain allow_undo=true before PR #11.
    pub fn can_undo(&self) -> bool {
        self.review.is_none()
            && self.live.as_ref().is_some_and(|live| {
                live.setup.allow_undo
                    && live.snapshot.ruleset == Ruleset::CasualV1
                    && live.snapshot.status == Status::Active
                    && live.snapshot.ply > 0
                    && live.engine.is_none_or(|seat| {
                        let first = live.snapshot.initial_turn.unwrap_or(Side::Red);
                        first != seat.side || live.snapshot.ply > 1
                    })
            })
    }
    /// A local request is deliberately gated before obtaining a request ID.
    /// Host still performs the authoritative seat/rev/rules check on submit.
    pub fn offer_block(&self) -> Option<&'static str> {
        if self.puzzle.is_some() {
            return Some("Giải thế không đề nghị hòa.");
        }
        let Some(live) = self.live.as_ref() else {
            return Some("Chưa có ván.");
        };
        if self.review.is_some() {
            return Some("Hãy về trực tiếp.");
        }
        if live.snapshot.status != Status::Active {
            return Some("Ván không đang chạy.");
        }
        if live.draw_offer.is_some() {
            return Some("Đã có lời đề nghị hòa.");
        }
        let own_side = self.human_side().unwrap_or(live.snapshot.turn);
        if live.snapshot.ruleset == Ruleset::Wxf2018 {
            if live.engine.is_some() && own_side == live.snapshot.turn {
                return Some("WXF: đề nghị hòa sau khi đi nước.");
            }
            // Local one-identity/two-seat games offer for the side to move;
            // PR14 WXF still forbids consecutive offers from the same side.
            let Ok(events) = self.host.history(&live.snapshot.match_id) else {
                return Some("Không đọc được kỳ phổ.");
            };
            let last = events.iter().rev().find_map(|event| match event.change {
                dt_host::Change::OfferDraw { side } => Some(side),
                _ => None,
            });
            if last == Some(own_side) {
                return Some("WXF: chờ đối phương đề nghị hòa trước.");
            }
        }
        if live.snapshot.ruleset == Ruleset::Cxa2020 {
            if own_side != live.snapshot.turn {
                return Some("CXA: chỉ đề nghị hòa khi đến lượt mình.");
            }
            let original = live
                .setup
                .initial_board
                .as_ref()
                .map(|b| b.cells().try_into().expect("board"))
                .unwrap_or_else(|| *dt_rules::Position::initial().board());
            let first = if live.setup.initial_turn == Some(Side::Black) {
                dt_rules::Color::Black
            } else {
                dt_rules::Color::Red
            };
            if (live.snapshot.ply as usize) < dt_rules::Position::EARLY_PLIES
                && dt_rules::Position::from_board(original, first).is_ok_and(|p| p.from_opening())
            {
                return Some("CXA: chưa đủ 25 hiệp.");
            }
            let Ok(events) = self.host.history(&live.snapshot.match_id) else {
                return Some("Không đọc được kỳ phổ.");
            };
            let mut own = 0;
            let mut other = 0;
            for event in events {
                if let dt_host::Change::OfferDraw { side } = event.change {
                    if side == own_side {
                        own += 1;
                    } else {
                        other += 1;
                    }
                }
            }
            if own > other {
                return Some("CXA: bên này đã đề nghị nhiều hơn đối phương.");
            }
        }
        None
    }

    pub fn can_answer_draw(&self) -> bool {
        self.review.is_none()
            && self.live.as_ref().is_some_and(|live| {
                live.engine.is_none()
                    && live.snapshot.status == Status::Active
                    && live.draw_offer.is_some()
            })
    }

    pub fn draw_intent(&mut self, action: DrawAction) -> Result<(), Box<dyn std::error::Error>> {
        match action {
            DrawAction::OfferDraw {} => {
                if let Some(reason) = self.offer_block() {
                    self.message = reason.into();
                    return Ok(());
                }
            }
            DrawAction::AnswerDraw { .. } => {
                if !self.can_answer_draw() {
                    self.message = "Chỉ trả lời hòa trong ván đang chạy.".into();
                    return Ok(());
                }
            }
        }
        let Some(live) = self.live.as_ref() else {
            return Ok(());
        };
        self.request_no = self
            .request_no
            .checked_add(1)
            .ok_or("request ID exhausted")?;
        let command = DrawCommand {
            v: V1,
            match_id: live.snapshot.match_id.clone(),
            expected_rev: live.snapshot.rev,
            request_id: format!("{}-{}", self.request_prefix, self.request_no).try_into()?,
            action,
        };
        let receipt = self
            .host
            .submit_wire(&self.who, WireCommand::Draw(command))?;
        self.finish_receipt(receipt)
    }

    pub fn intent(&mut self, action: Action) -> Result<(), Box<dyn std::error::Error>> {
        if matches!(action, Action::Resume {}) {
            self.cancel_background_review();
        }

        if self.puzzle.is_some() {
            match action {
                Action::Move { mv } if self.can_play() => {
                    let request = self.next_request_id()?;
                    let receipt = self
                        .puzzle
                        .as_mut()
                        .unwrap()
                        .play(&self.host, mv, request)?;
                    return self.finish_receipt(receipt);
                }
                Action::Pause {} | Action::Resume {} if self.can_pause() => {}
                _ => return Ok(()),
            }
        }
        if self.co_up.is_some() {
            self.co_up_update(|session, host| session.intent(host, action))?;
            self.message.clear();
            return Ok(());
        }
        if self.review.is_some() {
            self.message = "Đang xem kỳ phổ; hãy về trực tiếp.".into();
            return Ok(());
        }
        if matches!(action, Action::Move { .. }) && !self.can_play() {
            return Ok(());
        }
        if matches!(action, Action::Pause {}) && !self.can_pause() {
            self.message = "Luật thi đấu không cho tự tạm dừng.".into();
            return Ok(());
        }
        if matches!(action, Action::Undo {}) && !self.can_undo() {
            return Ok(());
        }
        let Some(live) = self.live.as_ref() else {
            return Ok(());
        };
        self.request_no = self
            .request_no
            .checked_add(1)
            .ok_or("request ID exhausted")?;
        let command = Command {
            v: V1,
            match_id: live.snapshot.match_id.clone(),
            expected_rev: live.snapshot.rev,
            request_id: format!("{}-{}", self.request_prefix, self.request_no).try_into()?,
            action,
        };
        let receipt = self.host.submit(&self.who, command)?;
        self.finish_receipt(receipt)
    }

    fn finish_receipt(
        &mut self,
        receipt: dt_protocol::Receipt,
    ) -> Result<(), Box<dyn std::error::Error>> {
        self.message = if receipt.ok {
            String::new()
        } else {
            format!(
                "Host từ chối: {:?}",
                receipt.error.unwrap_or(dt_protocol::ErrorCode::Forbidden)
            )
        };
        // Never rebases/retries an intent with a new rev; refresh authoritative state.
        self.refresh()?;
        self.selected = None;
        if receipt.ok {
            Ok(())
        } else {
            Err(self.message.clone().into())
        }
    }
    pub fn choose(&mut self, square: Square) -> Result<(), Box<dyn std::error::Error>> {
        if self.co_up.is_some() {
            self.co_up_update(|session, host| session.choose(host, square))?;
            self.message.clear();
            return Ok(());
        }
        if !self.can_play() {
            return Ok(());
        }
        let Some(snapshot) = self.snapshot() else {
            return Ok(());
        };
        if snapshot.status != Status::Active {
            return Ok(());
        }
        if let Some(from) = self.selected {
            if from == square {
                self.selected = None;
                return Ok(());
            }
            if let Ok(mv) = Move::new(from, square) {
                if snapshot.legal.contains(&mv) {
                    return self.intent(Action::Move { mv });
                }
            }
        }
        if snapshot.legal.iter().any(|m| m.from() == square) {
            self.selected = Some(square);
        } else {
            self.selected = None;
        }
        Ok(())
    }
    pub fn drag_to(&mut self, from: Square, to: Square) -> Result<(), Box<dyn std::error::Error>> {
        if self.co_up.is_some() {
            self.co_up_update(|session, host| session.drag_to(host, from, to))?;
            self.message.clear();
            return Ok(());
        }
        if !self.can_play() {
            return Ok(());
        }
        let Some(live) = self.snapshot() else {
            return Ok(());
        };
        let Ok(mv) = Move::new(from, to) else {
            return Ok(());
        };
        if live.legal.contains(&mv) {
            self.intent(Action::Move { mv })?;
        } else {
            self.message = "Đích không hợp lệ; quân trở về vị trí cũ.".into();
            self.selected = None;
        }
        Ok(())
    }
    /// Total elapsed thinking time from the authoritative clock and committed
    /// move events, including increments even when a later undo removes a ply.
    pub fn elapsed_ms(&self) -> Option<u64> {
        if let Some(covered) = self.co_up_state() {
            let clock = covered.clock?;
            return Some(
                u64::from(clock.control.base_s.get())
                    .saturating_mul(2000)
                    .saturating_add(
                        u64::from(covered.snapshot.ply)
                            .saturating_mul(u64::from(clock.control.increment_s) * 1000),
                    )
                    .saturating_sub(clock.red_ms.saturating_add(clock.black_ms)),
            );
        }
        let live = self.live.as_ref()?;
        let clock = live.clock?;
        let count = self
            .host
            .history(&live.snapshot.match_id)
            .ok()?
            .iter()
            .filter(|e| matches!(e.change, dt_host::Change::Move { .. }))
            .count() as u64;
        Some(
            u64::from(clock.control.base_s.get())
                .saturating_mul(2000)
                .saturating_add(count.saturating_mul(u64::from(clock.control.increment_s) * 1000))
                .saturating_sub(clock.red_ms.saturating_add(clock.black_ms)),
        )
    }
    pub fn snapshot(&self) -> Option<&Snapshot> {
        self.live.as_ref().map(|s| &s.snapshot)
    }
    pub fn capture_trays(&self) -> CaptureTrays {
        if self.study_board().is_some() {
            return CaptureTrays::default();
        }
        if let Some(covered) = self.co_up_state() {
            let state = &covered.snapshot;
            return covered_captures(state, self.review.unwrap_or(state.ply as usize));
        }
        self.snapshot().map_or_else(CaptureTrays::default, |state| {
            ordinary_captures(state, self.review.unwrap_or(state.ply as usize))
        })
    }
    pub fn board(&self) -> Option<Board> {
        if let Some(board) = self.study_board() {
            return Some(board.clone());
        }
        let s = self.snapshot()?;
        let Some(ply) = self.review else {
            return Some(s.board.clone());
        };
        let mut board = s
            .initial_board
            .as_ref()
            .map(|b| b.cells().to_vec())
            .unwrap_or_else(|| dt_rules::Position::initial().board().to_vec());
        for mv in s.history.iter().take(ply) {
            board[mv.to().index()] = board[mv.from().index()];
            board[mv.from().index()] = 0;
        }
        Board::try_from(board).ok()
    }
    pub fn review_back(&mut self) {
        if self.study_board().is_some() {
            self.study_move(-1);
            return;
        }
        if self.machine_clock_running() {
            self.message = "Đợi máy đi xong để xem lại.".into();
            return;
        }
        self.cancel_search();
        if let Some(session) = self.co_up.as_mut() {
            session.review_at(
                self.review
                    .unwrap_or(session.state().snapshot.plies.len())
                    .saturating_sub(1),
            );
            self.review = session.review();
            self.clear_selection();
            self.co_up_reveal = None;
            return;
        }
        if let Some(s) = self.snapshot() {
            self.review = Some(self.review.unwrap_or(s.history.len()).saturating_sub(1));
            self.selected = None;
        }
    }
    pub fn review_forward(&mut self) {
        if self.study_board().is_some() {
            self.study_move(1);
            return;
        }
        if let Some(session) = self.co_up.as_mut() {
            if let Some(ply) = self.review {
                session.review_at(ply.saturating_add(1));
                self.review = session.review();
            }
            return;
        }
        if let (Some(s), Some(p)) = (self.snapshot(), self.review) {
            self.review = Some((p + 1).min(s.history.len()));
        }
    }
    pub fn return_live(&mut self) {
        if self.review.is_some() {
            self.cancel_search();
        }
        if let Some(session) = self.co_up.as_mut() {
            session.return_live();
        }
        self.co_up_reveal = None;
        self.review = None;
        self.selected = None;
    }
    pub fn co_up_state(&self) -> Option<&CoUpState> {
        self.co_up.as_ref().map(CoUpSession::state)
    }
    pub fn co_up_board(&self) -> Option<dt_protocol::co_up::CoUpBoard> {
        self.co_up.as_ref()?.board().ok()
    }
    pub fn legal_moves(&self) -> &[Move] {
        if !self.can_play() {
            return &[];
        }
        if let Some(state) = self.co_up_state() {
            &state.snapshot.legal
        } else {
            self.snapshot().map_or(&[], |s| &s.legal)
        }
    }
    pub fn match_status(&self) -> Option<Status> {
        self.co_up_state()
            .map(|s| s.snapshot.status)
            .or_else(|| self.snapshot().map(|s| s.status))
    }
    pub fn clear_selection(&mut self) {
        self.selected = None;
        if let Some(session) = self.co_up.as_mut() {
            session.clear_selection();
        }
    }
    pub fn take_co_up_reveal(&mut self) -> Option<RevealCue> {
        self.co_up_reveal.take()
    }
}
pub fn clock_seconds(s: &MatchState) -> Option<(u64, u64)> {
    s.clock
        .map(|c| (c.red_ms.div_ceil(1000), c.black_ms.div_ceil(1000)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    struct Temp(PathBuf);
    impl Temp {
        fn new() -> Self {
            // Windows can return identical wall-clock ticks for parallel
            // test threads. Allocate exclusive directories via a per-process
            // sequence, and never open another test's existing database.
            use std::sync::atomic::{AtomicU64, Ordering};
            static NEXT: AtomicU64 = AtomicU64::new(0);
            let stamp = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos();
            loop {
                let n = NEXT.fetch_add(1, Ordering::Relaxed);
                let path =
                    std::env::temp_dir().join(format!("dt-ui-{}-{stamp}-{n}", std::process::id()));
                match std::fs::create_dir(&path) {
                    Ok(()) => return Self(path),
                    Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                    Err(e) => panic!("create isolated test directory {path:?}: {e}"),
                }
            }
        }
    }
    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
    #[test]
    fn parallel_test_directories_are_exclusive_even_on_coarse_windows_clock() {
        let dirs = std::thread::scope(|scope| {
            let threads = (0..8)
                .map(|_| scope.spawn(|| (0..16).map(|_| Temp::new()).collect::<Vec<_>>()))
                .collect::<Vec<_>>();
            threads
                .into_iter()
                .flat_map(|t| t.join().unwrap())
                .collect::<Vec<_>>()
        });
        let paths = dirs
            .iter()
            .map(|d| &d.0)
            .collect::<std::collections::HashSet<_>>();
        assert_eq!(paths.len(), 128);
        assert!(paths.iter().all(|p| p.is_dir()));
    }
    #[test]
    fn tournament_setup_and_undo_gate_preserve_authoritative_revision() {
        for ruleset in Ruleset::ALL {
            for time in [
                TimeControl::STANDARD,
                TimeControl::RAPID,
                TimeControl::BLITZ,
            ] {
                let temp = Temp::new();
                let mut model = GameModel::open(&temp.0.join("rules.sqlite")).unwrap();
                model.ruleset = ruleset;
                model.time = time;
                model.start_new().unwrap();
                let setup = &model.live.as_ref().unwrap().setup;
                assert_eq!(setup.control, Some(time));
                assert_eq!(setup.allow_undo, ruleset == Ruleset::CasualV1);
                assert!(!model.can_undo());
                let mv: Move = "h2e2".parse().unwrap();
                model.intent(Action::Move { mv }).unwrap();
                let original = model.snapshot().unwrap().clone();
                let requests = model.request_no;
                assert_eq!(model.can_undo(), ruleset == Ruleset::CasualV1);
                model.intent(Action::Undo {}).unwrap();
                if ruleset == Ruleset::CasualV1 {
                    assert_eq!(model.snapshot().unwrap().ply, 0);
                    assert_eq!(model.snapshot().unwrap().rev, original.rev + 1);
                } else {
                    assert_eq!(model.request_no, requests, "no forbidden request sent");
                    assert_eq!(model.snapshot().unwrap(), &original);
                }
                // Local one identity in both seats remains eligible to pause.
                model.intent(Action::Pause {}).unwrap();
                assert_eq!(model.snapshot().unwrap().status, Status::Paused);
                assert!(!model.can_undo());
            }
        }
    }
    #[test]
    fn custom_starts_use_host_and_survive_review_reopen_rematch() {
        use dt_protocol::Side;
        let scenarios = [
            (
                Start::PieceOdds {
                    giver: Side::Red,
                    remove: vec!["b0".into(), "h0".into()],
                    first: Some(Side::Black),
                },
                Side::Black,
                "h7e7",
            ),
            (
                Start::MoveOdds {
                    moves: ["h2e2", "h0g2"]
                        .into_iter()
                        .map(|m| m.parse().unwrap())
                        .collect(),
                },
                Side::Black,
                "h7e7",
            ),
            (
                Start::MoveOdds {
                    moves: ["h2e2", "h0g2", "i0h0"]
                        .into_iter()
                        .map(|m| m.parse().unwrap())
                        .collect(),
                },
                Side::Black,
                "h7e7",
            ),
            (
                Start::Fen {
                    fen: "4k4/R8/1R7/9/9/9/9/9/9/3K5 w - - 25 12".into(),
                },
                Side::Red,
                "b7b8",
            ),
        ];
        for (start, turn, move_text) in scenarios {
            let temp = Temp::new();
            let file = temp.0.join("games.sqlite");
            let mut model = GameModel::open(&file).unwrap();
            model.start_from(Some(&start)).unwrap();
            let snap = model.snapshot().unwrap().clone();
            assert_eq!((snap.turn, snap.rev, snap.ply), (turn, 0, 0));
            assert!(snap.history.is_empty());
            assert_eq!(snap.initial_board.as_ref(), Some(&snap.board));
            assert_eq!(snap.initial_turn, Some(turn));
            assert_eq!(model.live.as_ref().unwrap().clock.unwrap().turn, turn);
            let mv = move_text.parse().unwrap();
            model.intent(Action::Move { mv }).unwrap();
            model.review_back();
            assert_eq!(model.board().unwrap(), snap.board);
            model.return_live();
            drop(model);
            let mut model = GameModel::open(&file).unwrap();
            assert_eq!(model.snapshot().unwrap().status, Status::Paused);
            assert_eq!(model.snapshot().unwrap().ply, 1);
            assert_eq!(
                model.live.as_ref().unwrap().setup.initial_board,
                Some(snap.board.clone())
            );
            model.rematch().unwrap();
            assert_eq!(model.snapshot().unwrap().board, snap.board);
            assert_eq!(model.snapshot().unwrap().turn, turn);
            assert_eq!(model.snapshot().unwrap().ply, 0);
        }
    }

    #[test]
    fn invalid_setup_does_not_pause_or_create_existing_match() {
        let temp = Temp::new();
        let mut model = GameModel::open(&temp.0.join("games.sqlite")).unwrap();
        model.start_new().unwrap();
        let before = model.snapshot().unwrap().clone();
        for fen in ["9 w", "1R2k4/R8/9/9/9/9/9/9/9/3K5 b"] {
            assert!(model
                .start_from(Some(&Start::Fen { fen: fen.into() }))
                .is_err());
            assert_eq!(model.snapshot().unwrap(), &before);
            assert_eq!(model.host.list().unwrap().len(), 1);
        }
    }

    #[test]
    fn draw_offer_survives_pause_restart_and_requires_explicit_resume() {
        let temp = Temp::new();
        let file = temp.0.join("draw.sqlite");
        let mut model = GameModel::open(&file).unwrap();
        model.start_new().unwrap();
        let start = model.snapshot().unwrap().clone();
        model.draw_intent(DrawAction::OfferDraw {}).unwrap();
        let offer = model.live.as_ref().unwrap().draw_offer.unwrap();
        assert_eq!(offer.offered_by, Side::Red);
        assert_eq!(offer.offer_rev, start.rev + 1);
        assert_eq!(model.snapshot().unwrap().ply, 0);
        assert_eq!(model.snapshot().unwrap().board, start.board);
        model.intent(Action::Pause {}).unwrap();
        let paused = model.snapshot().unwrap().clone();
        let requests = model.request_no;
        model
            .draw_intent(DrawAction::AnswerDraw { accept: true })
            .unwrap();
        assert_eq!(model.request_no, requests);
        assert_eq!(model.snapshot().unwrap(), &paused);
        drop(model);
        let mut model = GameModel::open(&file).unwrap();
        assert_eq!(model.live.as_ref().unwrap().draw_offer, Some(offer));
        assert_eq!(model.snapshot().unwrap().status, Status::Paused);
        assert!(!model.can_answer_draw());
        model.intent(Action::Resume {}).unwrap();
        assert!(model.can_answer_draw());
        let rev = model.snapshot().unwrap().rev;
        model
            .draw_intent(DrawAction::AnswerDraw { accept: true })
            .unwrap();
        let saved = model.snapshot().unwrap().clone();
        assert_eq!(
            (saved.rev, saved.ply, saved.status),
            (rev + 1, 0, Status::Finished)
        );
        assert_eq!(saved.winner, Some(dt_protocol::Winner::Draw));
        assert_eq!(saved.reason.as_deref(), Some("agreement"));
        assert!(saved.legal.is_empty());
        assert!(model.live.as_ref().unwrap().draw_offer.is_none());
        let clock = model.live.as_ref().unwrap().clock;
        std::thread::sleep(std::time::Duration::from_millis(30));
        model.refresh().unwrap();
        assert_eq!(model.live.as_ref().unwrap().clock, clock);
        drop(model);
        let reopened = GameModel::open(&file).unwrap();
        assert_eq!(reopened.snapshot().unwrap(), &saved);
        assert!(reopened.live.as_ref().unwrap().draw_offer.is_none());
    }

    #[test]
    fn draw_decline_and_cxa_gate_use_real_match_history() {
        let temp = Temp::new();
        let mut model = GameModel::open(&temp.0.join("draw.sqlite")).unwrap();
        model.start_new().unwrap();
        model.draw_intent(DrawAction::OfferDraw {}).unwrap();
        model
            .draw_intent(DrawAction::AnswerDraw { accept: false })
            .unwrap();
        assert!(model.live.as_ref().unwrap().draw_offer.is_none());
        assert_eq!(model.snapshot().unwrap().ply, 0);
        model.draw_intent(DrawAction::OfferDraw {}).unwrap();
        model
            .intent(Action::Move {
                mv: "h2e2".parse().unwrap(),
            })
            .unwrap();
        assert!(model.live.as_ref().unwrap().draw_offer.is_some());
        model
            .intent(Action::Move {
                mv: "h7e7".parse().unwrap(),
            })
            .unwrap();
        assert!(model.live.as_ref().unwrap().draw_offer.is_none());

        model.ruleset = Ruleset::Cxa2020;
        model.start_new().unwrap();
        let rev = model.snapshot().unwrap().rev;
        let requests = model.request_no;
        assert!(model.offer_block().unwrap().contains("25"));
        model.draw_intent(DrawAction::OfferDraw {}).unwrap();
        assert_eq!(model.request_no, requests);
        assert_eq!(model.snapshot().unwrap().rev, rev);
        model
            .start_from(Some(&Start::Fen {
                fen: "4k4/R8/1R7/9/9/9/9/9/9/3K5 w".into(),
            }))
            .unwrap();
        assert!(model.offer_block().is_none());
        model.draw_intent(DrawAction::OfferDraw {}).unwrap();
        model
            .draw_intent(DrawAction::AnswerDraw { accept: false })
            .unwrap();
        assert!(model.offer_block().unwrap().contains("nhiều hơn"));
    }

    #[test]
    fn wxf_local_draw_offer_cannot_repeat_until_other_side_offers() {
        let temp = Temp::new();
        let mut model = GameModel::open(&temp.0.join("wxf.sqlite")).unwrap();
        model.ruleset = Ruleset::Wxf2018;
        model.start_new().unwrap();
        assert!(model.offer_block().is_none());
        model.draw_intent(DrawAction::OfferDraw {}).unwrap();
        model
            .draw_intent(DrawAction::AnswerDraw { accept: false })
            .unwrap();
        assert!(model.offer_block().unwrap().contains("WXF"));
        let requests = model.request_no;
        let before = model.snapshot().unwrap().clone();
        model.draw_intent(DrawAction::OfferDraw {}).unwrap();
        assert_eq!(model.request_no, requests);
        assert_eq!(model.snapshot().unwrap(), &before);
        model
            .intent(Action::Move {
                mv: "h2e2".parse().unwrap(),
            })
            .unwrap();
        assert!(model.offer_block().is_none());
        model.draw_intent(DrawAction::OfferDraw {}).unwrap();
        model
            .draw_intent(DrawAction::AnswerDraw { accept: false })
            .unwrap();
        assert!(model.offer_block().is_some());
        model
            .intent(Action::Move {
                mv: "h7e7".parse().unwrap(),
            })
            .unwrap();
        assert!(model.offer_block().is_none());
    }

    #[test]
    fn actual_model_dt01_review_reopen_and_finish() {
        let temp = Temp::new();
        let file = temp.0.join("games.sqlite");
        let mut model = GameModel::open(&file).unwrap();
        assert!(model.home);
        model.start_new().unwrap();
        let fixture: Vec<Snapshot> =
            serde_json::from_str(include_str!("../../../contracts/states.json")).unwrap();
        for expected in fixture.iter().take(5).skip(1) {
            let mv = expected.history.last().copied().unwrap();
            model.choose(mv.from()).unwrap();
            model.choose(mv.to()).unwrap();
            assert_eq!(model.snapshot().unwrap().board, expected.board);
        }
        model.review_back();
        model.review_back();
        assert_eq!(model.review, Some(2));
        assert_eq!(model.board().unwrap(), fixture[2].board);
        assert_eq!(model.snapshot().unwrap().rev, 4);
        model.return_live();
        assert_eq!(model.board().unwrap(), fixture[4].board);
        drop(model);
        let mut model = GameModel::open(&file).unwrap();
        assert_eq!(model.snapshot().unwrap().status, Status::Paused);
        assert_eq!(model.board().unwrap(), fixture[4].board);
        model.intent(Action::Resume {}).unwrap();
        let m: Move = "a3a4".parse().unwrap();
        model.drag_to(m.from(), m.to()).unwrap();
        assert_eq!(model.snapshot().unwrap().ply, 5);
        model.intent(Action::Resign {}).unwrap();
        let finished = model.snapshot().unwrap().clone();
        drop(model);
        let model = GameModel::open(&file).unwrap();
        assert_eq!(model.snapshot().unwrap(), &finished);
    }
    fn wait_engine(model: &mut GameModel, ready: impl Fn(&GameModel) -> bool) {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(12);
        while !ready(model) {
            assert!(
                std::time::Instant::now() < deadline,
                "engine timeout: {}",
                model.message
            );
            model.refresh().unwrap();
            model.poll_engine().unwrap();
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
    }

    #[test]
    fn capture_tray_matches_real_history_and_sealed_public_projection() {
        let temp = Temp::new();
        let mut model = GameModel::open(&temp.0.join("capture.sqlite")).unwrap();
        model
            .start_from(Some(&Start::Fen {
                fen: "4k4/9/9/9/4p4/9/9/9/4R4/3K5 w".into(),
            }))
            .unwrap();
        assert_eq!(model.capture_trays(), CaptureTrays::default());
        let mv: Move = "e1e5".parse().unwrap();
        model.drag_to(mv.from(), mv.to()).unwrap();
        assert_eq!(model.capture_trays().red, vec![-7]);
        assert!(model.capture_trays().black.is_empty());
        let snap = model.snapshot().unwrap().clone();
        model.review_back();
        assert_eq!(model.capture_trays(), CaptureTrays::default());
        model.return_live();
        assert_eq!(model.capture_trays().red, vec![-7]);
        assert_eq!(model.snapshot().unwrap(), &snap);
        use dt_protocol::co_up::{CoUpPly, CoUpSnapshot, CoUpViewMeta, Viewer};
        let project = |secret: i8| {
            let plies: Vec<CoUpPly> = serde_json::from_value(serde_json::json!([
                {"move":"b2e2","revealed":4},
                {"move":"h7h0","revealed":-5,"captured":{"was_dark":true,"piece":secret}}
            ]))
            .unwrap();
            CoUpSnapshot::project(
                CoUpViewMeta {
                    match_id: "CU01".to_owned().try_into().unwrap(),
                    rev: 2,
                    status: Status::Active,
                    legal: vec!["a3a4".parse().unwrap()],
                    check: false,
                    winner: None,
                    reason: None,
                },
                Viewer::Public,
                &plies,
            )
            .unwrap()
        };
        let a = project(7);
        let b = project(4);
        assert_eq!(covered_captures(&a, 2), covered_captures(&b, 2));
        assert_eq!(covered_captures(&a, 2).black, vec![8]);
        assert!(covered_captures(&a, 1).black.is_empty());
    }

    #[test]
    fn quick_play_retains_machine_setup_after_local_covered_and_restart() {
        let temp = Temp::new();
        let file = temp.0.join("quick.sqlite");
        let mut model = GameModel::open(&file).unwrap();
        model.choose_machine();
        model.engine_choice = Some(EngineSeat {
            side: Side::Red,
            level: Level::Medium,
        });
        model.untimed_choice = true;
        model.ruleset = Ruleset::Wxf2018;
        model.choose_adaptive(false);
        model.remember_machine_settings();
        model.start_new().unwrap();
        assert_eq!(model.seat().unwrap().level, Level::Medium);
        model.cancel_search();
        model.home = true;
        model.engine_choice = None;
        model.ruleset = Ruleset::CasualV1;
        model.untimed_choice = false;
        model.start_new().unwrap();
        model.home = true;
        model.co_up_choice = true;
        model.start_new().unwrap();
        drop(model);
        let mut model = GameModel::open(&file).unwrap();
        assert!(model.co_up.is_some());
        model.home = true;
        assert!(model.quick_description().contains("Vừa"));
        model.quick_play().unwrap();
        assert_eq!(model.human_side(), Some(Side::Black));
        assert_eq!(model.live.as_ref().unwrap().setup.control, None);
        assert_eq!(model.snapshot().unwrap().ruleset, Ruleset::Wxf2018);
        assert_eq!(model.seat().unwrap().level, Level::Medium);
        assert!(!model.adaptive_choice);
        model.home = true;
        model.choose_adaptive(true);
        assert!(model.adaptive_level().is_none());
        model.quick_play().unwrap();
        assert_eq!(
            model.seat().unwrap().level,
            Level::Medium,
            "no estimate uses manual fallback"
        );
        assert!(model.adaptive_choice);
        drop(model);
        let mut model = GameModel::open(&file).unwrap();
        assert!(model.adaptive_choice);
        assert_eq!(model.last_machine.seat.level, Level::Medium);
        model.home = true;
        model.quick_play().unwrap();
        assert_eq!(model.seat().unwrap().level, Level::Medium);
        assert_eq!(model.training_profile().unwrap().estimate, None);
    }

    #[test]
    fn co_up_against_the_machine_answers_and_survives_restart() {
        let temp = Temp::new();
        let file = temp.0.join("co-up.sqlite");
        let mut model = GameModel::open(&file).unwrap();
        model.co_up_choice = true;
        model.toggle_co_up_machine();
        model.engine_choice = Some(EngineSeat {
            side: Side::Red,
            level: Level::Easy,
        });
        model.untimed_choice = true;
        model.start_new().unwrap();
        assert_eq!(model.human_side(), Some(Side::Black));
        assert!(model.machine_turn() && !model.can_play() && !model.can_hint());
        assert!(model.poll_engine().unwrap());
        let started = Instant::now();
        while model.co_up_state().unwrap().snapshot.ply == 0 {
            assert!(started.elapsed().as_secs() < 20, "{}", model.message);
            model.poll_engine().unwrap();
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert!(model.take_co_up_reveal().is_some());
        assert!(model.can_play() && !model.machine_turn());
        assert!(!model.poll_engine().unwrap());
        let mv = model.legal_moves()[0];
        model.drag_to(mv.from(), mv.to()).unwrap();
        assert!(model.machine_turn());
        drop(model);
        let model = GameModel::open(&file).unwrap();
        assert_eq!(model.human_side(), Some(Side::Black));
        assert_eq!(model.match_status(), Some(Status::Paused));
        assert!(model.co_up_choice && model.engine_choice.is_some());
    }

    #[test]
    fn production_open_starts_one_real_offline_learner_and_pins_bundled_model() {
        let temp = Temp::new();
        let file = temp.0.join("game.sqlite");
        let mut model = GameModel::open_for_app(&file).unwrap();
        assert!(model._upgrade.is_some(), "{:?}", model.learning_status());
        assert_eq!(model.puzzles.len(), 1_304);
        let learning = file.with_extension("learning-v1");
        assert!(learning.join("models").is_dir());
        assert!(learning.join("data").is_dir());
        assert!(
            DesktopUpgrade::start(&model.host, &file, Arc::new(Mutex::new(String::new()))).is_err()
        );
        model.engine_choice = Some(EngineSeat {
            side: Side::Red,
            level: Level::Hard,
        });
        model.untimed_choice = true;
        model.start_new().unwrap();
        let state = model.snapshot().unwrap().clone();
        let job = model.host.engine_turn(&model.who, &state.match_id).unwrap();
        assert_eq!(job.model.id(), dt_engine::Model::bundled().id());
        assert_eq!(model.snapshot().unwrap(), &state);
        // Drop cancels and joins before releasing the store lock.
        drop(model);
        let lock = fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open(learning.join("learning.lock"))
            .unwrap();
        assert!(lock.try_lock().is_ok());
    }

    #[test]
    fn only_auto_mode_changes_strength_from_a_real_profile_band() {
        let temp = Temp::new();
        let model = GameModel::open(&temp.0.join("bands.sqlite")).unwrap();
        let mut sample = model.training_profile().unwrap();
        assert_eq!(rank_level(&sample), None);
        let manual = EngineSeat {
            side: Side::Red,
            level: Level::Easy,
        };
        assert_eq!(select_strength(manual, true, None), manual);
        // Unit fixture ONLY: verify mapping for a valid versioned B band.
        // Runtime never synthesizes this estimate.
        sample.games_assessed = 5;
        sample.scored_moves = 30;
        sample.quality = Some(90);
        sample.estimate = Some(dt_protocol::analysis::SkillEstimate {
            band: "hard".to_owned().try_into().unwrap(),
            confidence: dt_protocol::analysis::Confidence::Medium,
        });
        assert!(sample.validate().is_ok());
        assert_eq!(rank_level(&sample), Some(Level::Hard));
        assert_eq!(select_strength(manual, false, rank_level(&sample)), manual);
        assert_eq!(
            select_strength(manual, true, rank_level(&sample)),
            EngineSeat {
                side: Side::Red,
                level: Level::Hard
            }
        );
        sample.estimate.as_mut().unwrap().band = "beginner".to_owned().try_into().unwrap();
        let hard = EngineSeat {
            side: Side::Red,
            level: Level::Hard,
        };
        assert_eq!(rank_level(&sample), Some(Level::Easy));
        assert_eq!(
            select_strength(hard, true, rank_level(&sample)).level,
            Level::Easy
        );
        assert_eq!(
            select_strength(hard, false, rank_level(&sample)).level,
            Level::Hard
        );
        sample.estimate.as_mut().unwrap().confidence = dt_protocol::analysis::Confidence::Unknown;
        assert_eq!(rank_level(&sample), None);
    }

    #[test]
    fn automatic_training_review_is_idle_only_persists_once_and_never_changes_game() {
        let temp = Temp::new();
        let file = temp.0.join("auto-review.sqlite");
        let mut model = GameModel::open(&file).unwrap();
        model.choose_machine();
        model.untimed_choice = true;
        model.start_new().unwrap();
        assert!(!model.poll_background_review().unwrap());
        let mv: Move = "h2e2".parse().unwrap();
        model.drag_to(mv.from(), mv.to()).unwrap();
        wait_engine(&mut model, |m| m.snapshot().unwrap().ply == 2);
        model.intent(Action::Resign {}).unwrap();
        let terminal = model.snapshot().unwrap().clone();
        model.next_background_scan = Instant::now();
        assert!(model.poll_background_review().unwrap());
        assert!(model.auto_reviewing());
        let deadline = Instant::now() + Duration::from_secs(40);
        while model.auto_reviewing() {
            model.poll_background_review().unwrap();
            assert!(Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(10));
        }
        let report = model
            .host
            .game_report(&model.who, &terminal.match_id, Side::Red)
            .unwrap()
            .unwrap();
        assert_eq!(report.job.source.state(), &terminal);
        assert_eq!(model.snapshot().unwrap(), &terminal);
        let profile = model.training_profile().unwrap();
        assert_eq!(profile.scored_moves, report.assessed_moves);
        assert_eq!(profile.games_assessed, u32::from(report.assessed_moves > 0));
        assert!(profile.estimate.is_none());
        model.next_background_scan = Instant::now();
        assert!(!model.poll_background_review().unwrap());
        model.home = true;
        model.quick_play().unwrap();
        assert!(!model.auto_reviewing());
        assert_eq!(model.seat().unwrap().level, Level::Easy);
        drop(model);
        let m = GameModel::open(&file).unwrap();
        assert_eq!(
            m.training_profile().unwrap().scored_moves,
            profile.scored_moves
        );
    }

    #[test]
    fn a3_real_engine_game_profile_does_not_double_count_and_no_fake_estimate() {
        let temp = Temp::new();
        let file = temp.0.join("real-profile.sqlite");
        let mut model = GameModel::open(&file).unwrap();
        model.engine_choice = Some(EngineSeat {
            side: Side::Black,
            level: Level::Easy,
        });
        model.start_new().unwrap();
        let human: Move = "h2e2".parse().unwrap();
        model.drag_to(human.from(), human.to()).unwrap();
        wait_engine(&mut model, |m| m.snapshot().unwrap().ply == 2);
        model.intent(Action::Resign {}).unwrap();
        let terminal = model.snapshot().unwrap().clone();
        model.load_game_review(Side::Red).unwrap();
        let assess = |m: &mut GameModel| {
            m.begin_game_review().unwrap();
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(40);
            while m.game_worker.is_some() {
                m.poll_game_review().unwrap();
                assert!(std::time::Instant::now() < deadline);
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
        };
        assess(&mut model);
        let report = model.game_report.as_ref().unwrap();
        assert!(
            matches!(&report.job.source,AnalysisSource::Game{profile_id:Some(id),..} if id==&model.who)
        );
        // Wall-clock budgets may legitimately yield no scored move on a busy
        // runner. Verify exact persisted profile coverage, not an invented
        // score or an assertion that a time-limited search must reach depth 4.
        let profile = model.training_profile().unwrap();
        assert_eq!(profile.games_assessed, u32::from(report.assessed_moves > 0));
        assert_eq!(profile.scored_moves, report.assessed_moves);
        assert!(profile.estimate.is_none());
        assess(&mut model);
        let after = model.training_profile().unwrap();
        let saved = model
            .host
            .game_report(&model.who, &terminal.match_id, Side::Red)
            .unwrap()
            .unwrap();
        assert_eq!(after.games_assessed, u32::from(saved.assessed_moves > 0));
        assert_eq!(after.scored_moves, saved.assessed_moves);
        assert_eq!(model.game_report.as_ref(), Some(&saved));
        assert!(after.games_assessed <= 1 && after.scored_moves <= 1);
        assert_eq!(after.challenge_points, profile.challenge_points);
        assert_eq!(model.snapshot().unwrap(), &terminal);
        model.load_game_review(Side::Black).unwrap();
        assess(&mut model);
        assert!(matches!(
            &model.game_report.as_ref().unwrap().job.source,
            AnalysisSource::Game {
                profile_id: None,
                ..
            }
        ));
        assert_eq!(model.training_profile().unwrap(), after);
        drop(model);
        let reopened = GameModel::open(&file).unwrap();
        assert_eq!(
            reopened.training_profile().unwrap().scored_moves,
            after.scored_moves
        );
        assert_eq!(reopened.snapshot().unwrap(), &terminal);
    }

    #[test]
    fn real_engine_first_human_black_hint_undo_pause_reopen() {
        let temp = Temp::new();
        let file = temp.0.join("engine.sqlite");
        let mut model = GameModel::open(&file).unwrap();
        model.engine_choice = Some(EngineSeat {
            side: Side::Red,
            level: Level::Easy,
        });
        model.start_new().unwrap();
        assert_eq!(model.human_side(), Some(Side::Black));
        assert_eq!(
            model.live.as_ref().unwrap().setup.red.as_str(),
            dt_host::ENGINE_ID
        );
        let opening = model.snapshot().unwrap().clone();
        let move_for_machine = opening.legal[0];
        model.choose(move_for_machine.from()).unwrap();
        model
            .drag_to(move_for_machine.from(), move_for_machine.to())
            .unwrap();
        model
            .intent(Action::Move {
                mv: move_for_machine,
            })
            .unwrap();
        assert_eq!(model.snapshot().unwrap(), &opening);
        assert!(model.legal_moves().is_empty());
        assert!(model.poll_engine().unwrap());
        // A genuine revision change cancels the originating job before a late result.
        model.intent(Action::Pause {}).unwrap();
        let paused = model.snapshot().unwrap().clone();
        model.review_back();
        assert_eq!(model.review, Some(0));
        model.return_live();
        std::thread::sleep(std::time::Duration::from_millis(100));
        assert!(!model.poll_engine().unwrap());
        assert_eq!(model.snapshot().unwrap(), &paused);
        model.intent(Action::Resume {}).unwrap();
        wait_engine(&mut model, |m| m.snapshot().unwrap().ply == 1);
        assert!(model.can_play());
        assert!(!model.can_undo(), "human has not moved yet");
        let before = model.snapshot().unwrap().clone();
        model.request_hint().unwrap();
        wait_engine(&mut model, |m| m.hint_move.is_some());
        assert_eq!(model.snapshot().unwrap(), &before);
        let hint = model.hint_move.unwrap();
        assert!(before.legal.contains(&hint));
        model.choose(hint.from()).unwrap();
        model.choose(hint.to()).unwrap();
        assert!(model.hint_move.is_none());
        wait_engine(&mut model, |m| m.snapshot().unwrap().ply == 3);
        assert!(model.can_undo());
        model.intent(Action::Undo {}).unwrap();
        assert_eq!(model.snapshot().unwrap().ply, 1);
        assert_eq!(model.snapshot().unwrap().turn, Side::Black);
        let saved = model.snapshot().unwrap().board.clone();
        drop(model);
        let mut model = GameModel::open(&file).unwrap();
        assert_eq!(model.human_side(), Some(Side::Black));
        assert_eq!(model.snapshot().unwrap().board, saved);
        assert_eq!(model.snapshot().unwrap().status, Status::Paused);
        assert!(!model.poll_engine().unwrap());
        model.intent(Action::Resume {}).unwrap();
        model.intent(Action::Resign {}).unwrap();
        assert_eq!(
            model.snapshot().unwrap().winner,
            Some(dt_protocol::Winner::Red)
        );
        model.rematch().unwrap();
        assert_eq!(model.human_side(), Some(Side::Black));
        assert!(model.machine_turn());
    }

    #[test]
    fn tournament_engine_pause_and_review_guard_preserve_machine_turn() {
        let temp = Temp::new();
        let mut model = GameModel::open(&temp.0.join("tournament.sqlite")).unwrap();
        model.ruleset = Ruleset::Cxa2020;
        model.time = TimeControl::RAPID;
        model.engine_choice = Some(EngineSeat {
            side: Side::Black,
            level: Level::Easy,
        });
        model.start_new().unwrap();
        assert_eq!(model.live.as_ref().unwrap().rules.pace, "rapid");
        assert!(!model.can_pause());
        assert!(!model.can_undo());
        let opening = model.snapshot().unwrap().clone();
        model.intent(Action::Pause {}).unwrap();
        assert_eq!(model.snapshot().unwrap(), &opening);
        model
            .intent(Action::Move {
                mv: opening.legal[0],
            })
            .unwrap();
        assert!(model.poll_engine().unwrap());
        assert!(model.machine_clock_running());
        let before = model.snapshot().unwrap().clone();
        model.review_back();
        assert!(model.review.is_none());
        assert!(model.search.is_some());
        assert_eq!(model.snapshot().unwrap(), &before);
        wait_engine(&mut model, |m| m.snapshot().unwrap().ply == 2);
        assert!(model.can_play());
        assert!(!model.machine_clock_running());
        let before = model.snapshot().unwrap().clone();
        model.request_hint().unwrap();
        assert!(model.hint_pending());
        model.review_back();
        assert_eq!(model.review, Some(1));
        assert!(model.search.is_none());
        assert!(!model.poll_engine().unwrap());
        assert_eq!(model.snapshot().unwrap(), &before);
        model.return_live();
        assert!(model.can_play());
    }

    #[test]
    fn cxa_engine_terminal_history_and_saved_edition_gate() {
        use dt_engine::{CancelToken, Finish, Limits, Options, Searcher};
        use dt_rules::{Color, Pace, Position, Reason, Ruleset as R, Terms, Winner as W};
        let mut prior = Position::initial();
        for code in ["h0g2", "h9g7", "g2h0", "g7h9"]
            .into_iter()
            .cycle()
            .take(11)
        {
            prior.try_make(code.parse().unwrap()).unwrap();
        }
        let mut fresh = Position::from_board(*prior.board(), Color::Black).unwrap();
        assert_eq!(prior.key(), fresh.key());
        let candidate = "g7h9".parse().unwrap();
        prior.try_make(candidate).unwrap();
        fresh.try_make(candidate).unwrap();
        assert_eq!(prior.key(), fresh.key());
        let old = Terms {
            ruleset: R::Cxa2020,
            pace: Pace::Standard,
            edition: 1,
        };
        let new = Terms { edition: 2, ..old };
        let cases = [
            (&prior, old, Some((W::Draw, Reason::Repetition))),
            (&prior, new, Some((W::Black, Reason::EarlyRepetition))),
            (&fresh, new, None),
        ];
        let mut warm = Searcher::new(1 << 20);
        for round in [cases, [cases[2], cases[1], cases[0]]] {
            for (position, terms, expected) in round {
                let run = |s: &mut Searcher| {
                    s.search(
                        position,
                        terms,
                        Limits {
                            depth: 1,
                            ..Limits::default()
                        },
                        Options::EXACT,
                        &CancelToken::default(),
                        |_| {},
                    )
                };
                let cold = run(&mut Searcher::new(1 << 20));
                let warm_result = run(&mut warm);
                for result in [cold, warm_result] {
                    match (expected, result) {
                        (Some((winner, reason)), Finish::Over(outcome)) => {
                            assert_eq!((outcome.winner, outcome.reason), (winner, reason))
                        }
                        (None, Finish::Best { mv, .. }) => {
                            assert!(position.legal_moves().contains(&mv))
                        }
                        (expected, result) => panic!("context {expected:?} got {result:?}"),
                    }
                }
            }
        }
    }
}
