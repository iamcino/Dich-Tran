//! Một đợt tự nâng cấp: giải thế, tự đấu, luyện, kiểm định, rồi thay bản hoặc giữ nguyên.

use std::{
    collections::HashSet,
    fmt, fs, io,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicUsize, Ordering},
    },
    thread,
};

use dt_rules::{Position, Terms};
use serde::{Deserialize, Serialize};

use super::{
    Manifest, Match, ModelStore, Played, Recipe, Sample, Verdict, compare, fit,
    games::start_among,
    puzzles::{OPEN, bundled_samples, proof_samples},
    self_play,
    store::write_whole,
};
use crate::{
    CancelToken, EVAL_VERSION, Limits, Model, Net, Options,
    puzzle::{Claim, Guide, Packed, rate, sha256_hex, verify_win},
    tactics,
};

/// Mỗi tệp dữ liệu chừng này ván. Dừng giữa chừng chỉ mất nhiều nhất một tệp mỗi luồng.
const GAMES_PER_FILE: usize = 10;
const HASH: usize = 64;
/// Đầu tên tệp dữ liệu của một ván thật.
const PLAYED: &str = "played-";
/// Đầu tên tệp của một thế đã giải được: một dòng theo dạng của [`Packed`].
const SOLVED: &str = "solved-";
/// Thế trong các cây thắng chỉ được bằng một phần chừng này số thế của ván đấu.
const LESSON_SHARE: usize = 20;
/// Bỏ thế nào có cây thắng nhiều nước của Đỏ hơn chừng này.
const MAX_PROOF: usize = 20_000;

/// Khối lượng của một đợt. Phải giữ nguyên trong suốt một đợt.
#[derive(Clone, Copy, Debug)]
pub struct Plan {
    /// Số thế chưa giải được mà bản đang dùng thử giải trong đợt này.
    pub puzzles: usize,
    /// Số nút để tìm đường thắng ở thế gốc.
    pub puzzle_nodes: u64,
    /// Số ván tự đấu thêm trong đợt này.
    pub games: usize,
    pub nodes: u64,
    /// Giữ lại dữ liệu của chừng này ván gần nhất, kể cả của các đợt trước.
    pub keep_games: usize,
    pub recipe: Recipe,
    /// Số cặp ván kiểm định, chốt trước.
    pub pairs: usize,
    pub gate_nodes: u64,
    /// Số nút để tìm mỗi đòn chiếu hết trong bộ thử đòn.
    pub tactic_nodes: u64,
    pub threads: usize,
    pub terms: Terms,
}

impl Plan {
    pub fn new(terms: Terms, threads: usize) -> Self {
        Self {
            puzzles: 16,
            puzzle_nodes: 4_000_000,
            games: 4_000,
            nodes: 3_000,
            keep_games: 16_000,
            recipe: Recipe {
                threads,
                ..Recipe::default()
            },
            pairs: 200,
            gate_nodes: 20_000,
            tactic_nodes: 40_000,
            threads,
            terms,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    /// Xem lại các ván đã xong mà chưa học.
    Reviewing {
        done: usize,
        of: usize,
    },
    /// Giải các thế mà các bản trước chưa giải được.
    Solving {
        done: usize,
        of: usize,
    },
    Playing {
        done: usize,
        of: usize,
    },
    Fitting {
        done: usize,
        of: usize,
    },
    Gating {
        done: usize,
        of: usize,
    },
}

#[derive(Clone, Debug)]
pub enum Outcome {
    /// Bản mới đã thay bản cũ trong kho.
    Promoted(Manifest),
    /// Bản mới chưa hơn rõ ràng, bản cũ giữ nguyên.
    Kept { verdict: Verdict },
    /// Bản mới bỏ sót đòn mà bản cũ thấy, nên không cần đấu.
    Blunders { found: usize, needed: usize },
}

#[derive(Debug)]
pub enum LearnError {
    /// Bị dừng. Gọi lại thì chạy tiếp từ chỗ đã ghi.
    Cancelled,
    Io(io::Error),
}

impl fmt::Display for LearnError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LearnError::Cancelled => f.write_str("đã dừng"),
            LearnError::Io(e) => write!(f, "không ghi được dữ liệu học: {e}"),
        }
    }
}

impl std::error::Error for LearnError {}

impl From<io::Error> for LearnError {
    fn from(e: io::Error) -> Self {
        LearnError::Io(e)
    }
}

/// Đợt đang làm dở.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Progress {
    number: u64,
    base: String,
}

/// Các thế mà một bản đã thử giải với chừng này nút.
#[derive(Serialize, Deserialize)]
struct Tried {
    model: String,
    nodes: u64,
    boards: HashSet<String>,
    /// Đợt đang thử và các thế đã thử xong trong đợt đó, để bị dừng rồi chạy tiếp thì đợt vẫn thử
    /// đúng chừng ấy thế.
    #[serde(default)]
    round: u64,
    #[serde(default)]
    now: HashSet<String>,
}

/// Nơi tự học: `dir` giữ dữ liệu tự đấu và chỗ đang làm dở.
pub struct Learner {
    dir: PathBuf,
    store: ModelStore,
    /// Thế cần giải, mỗi dòng một FEN.
    open: &'static str,
    /// Học cả từ các thế đã giải trong chương trình.
    lessons: bool,
}

impl Learner {
    pub fn open(dir: impl Into<PathBuf>, store: ModelStore) -> io::Result<Self> {
        let dir = dir.into();
        fs::create_dir_all(&dir)?;
        Ok(Self {
            dir,
            store,
            open: OPEN,
            lessons: true,
        })
    }

    /// Chỉ giải và chỉ học các thế này, mỗi dòng một FEN, thay cho các thế trong chương trình.
    pub fn with_puzzles(self, open: &'static str) -> Self {
        Self {
            open,
            lessons: false,
            ..self
        }
    }

    pub fn store(&self) -> &ModelStore {
        &self.store
    }

    /// Chạy một đợt, tiếp từ chỗ dở nếu lần trước bị dừng.
    ///
    /// `played` là các ván thật, bất kể hai bên là ai. Ván đã học rồi không phải tính lại, ván
    /// không còn trong danh sách thì bị quên.
    pub fn upgrade(
        &self,
        plan: Plan,
        played: &[Played],
        cancel: &CancelToken,
        on_step: impl Fn(Step) + Sync,
    ) -> Result<Outcome, LearnError> {
        let base = self.store.load();
        let round = self.round(base.id())?;
        self.review(base.net(), played, plan, cancel, &on_step)?;
        self.solve(&base, round.number, plan, cancel, &on_step)?;
        let start = |seed| start_among(seed, played, plan.terms);
        self.play(base.net(), round.number, &start, plan, cancel, &on_step)?;
        let samples = self.samples(plan)?;
        let net = self.candidate(base.net(), &samples, round.number, plan, cancel, &on_step)?;

        let [needed, found] =
            [base.net(), Some(&net)].map(|net| tactics::solved(net, plan.tactic_nodes));
        if found < needed {
            self.finish(round)?;
            return Ok(Outcome::Blunders { found, needed });
        }
        let done = AtomicUsize::new(0);
        let of = plan.pairs;
        let rules = Match {
            pairs: plan.pairs,
            round: round.number,
            limits: Limits {
                nodes: plan.gate_nodes,
                ..Limits::default()
            },
            options: [Options::default(); 2],
            threads: plan.threads,
            terms: plan.terms,
        };
        let verdict = compare(Some(&net), base.net(), rules, cancel, |_| {
            let done = done.fetch_add(1, Ordering::Relaxed) + 1;
            on_step(Step::Gating { done, of });
        })
        .ok_or(LearnError::Cancelled)?;
        if !verdict.better() {
            self.finish(round)?;
            return Ok(Outcome::Kept { verdict });
        }
        let manifest = Manifest {
            id: net.id(),
            eval_version: EVAL_VERSION,
            engine_version: env!("CARGO_PKG_VERSION").to_owned(),
            ruleset: plan.terms.ruleset.as_str().to_owned(),
            parent: base.id().to_owned(),
            samples: samples.len(),
            recipe: plan.recipe,
            gate_nodes: plan.gate_nodes,
            verdict,
        };
        self.store.promote(&net, &manifest)?;
        self.finish(round)?;
        Ok(Outcome::Promoted(manifest))
    }

    /// Đợt dở của đúng bản nền này, hoặc đợt mới. Bản nền đã đổi thì ứng viên cũ không còn nghĩa.
    fn round(&self, base: &str) -> io::Result<Progress> {
        let old: Option<Progress> = fs::read(self.dir.join("round.json"))
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok());
        let next = match old {
            Some(old) if old.base == base => return Ok(old),
            Some(old) => old.number + 1,
            None => self.files()?.last().map_or(1, |&(number, _)| number + 1),
        };
        let round = Progress {
            number: next,
            base: base.to_owned(),
        };
        self.save(&round)?;
        Ok(round)
    }

    fn save(&self, round: &Progress) -> io::Result<()> {
        write_whole(&self.dir.join("round.json"), &serde_json::to_vec(round)?)
    }

    /// Đóng đợt này. Dữ liệu tự đấu được giữ cho đợt sau.
    fn finish(&self, round: Progress) -> io::Result<()> {
        let _ = fs::remove_file(self.dir.join("candidate"));
        self.save(&Progress {
            number: round.number + 1,
            base: self.store.load().id().to_owned(),
        })
    }

    fn file(&self, round: u64, part: usize) -> PathBuf {
        self.dir.join(format!("games-{round:06}-{part:05}"))
    }

    /// Mọi tệp dữ liệu, cũ trước mới sau.
    fn files(&self) -> io::Result<Vec<(u64, usize)>> {
        let mut files: Vec<_> = fs::read_dir(&self.dir)?
            .filter_map(|entry| {
                let name = entry.ok()?.file_name();
                let (round, part) = name.to_str()?.strip_prefix("games-")?.split_once('-')?;
                Some((round.parse().ok()?, part.parse().ok()?))
            })
            .collect();
        files.sort_unstable();
        Ok(files)
    }

    /// Tính sẵn dữ liệu của từng ván thật vào một tệp riêng, mang tên theo nội dung ván.
    fn review(
        &self,
        net: Option<&Arc<Net>>,
        played: &[Played],
        plan: Plan,
        cancel: &CancelToken,
        on_step: &impl Fn(Step),
    ) -> Result<(), LearnError> {
        let wanted: HashSet<String> = played.iter().map(played_file).collect();
        for name in self.played_files()? {
            if !wanted.contains(&name) {
                fs::remove_file(self.dir.join(name))?;
            }
        }
        for (done, game) in played.iter().enumerate() {
            let path = self.dir.join(played_file(game));
            if read_checked(&path).is_none() {
                let samples = game.samples(net, plan.nodes, plan.terms, cancel);
                if cancel.is_cancelled() {
                    return Err(LearnError::Cancelled);
                }
                let bytes: Vec<u8> = samples.iter().flat_map(Sample::to_bytes).collect();
                write_checked(&path, &bytes)?;
            }
            on_step(Step::Reviewing {
                done: done + 1,
                of: played.len(),
            });
        }
        Ok(())
    }

    /// Cho bản đang dùng thử các thế chưa giải được. Thế giải được thì ghi cùng cây thắng, để
    /// đợt này và các đợt sau học. Mỗi bản chỉ thử mỗi thế một lần, vì thử lại cũng ra như cũ.
    fn solve(
        &self,
        model: &Model,
        round: u64,
        plan: Plan,
        cancel: &CancelToken,
        on_step: &(impl Fn(Step) + Sync),
    ) -> Result<(), LearnError> {
        let solved: HashSet<String> = self.solved()?.iter().map(|line| board(line)).collect();
        let path = self.dir.join("tried.json");
        let mut tried: Tried = fs::read(&path)
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .filter(|tried: &Tried| {
                (tried.model.as_str(), tried.nodes) == (model.id(), plan.puzzle_nodes)
            })
            .unwrap_or_else(|| Tried {
                model: model.id().to_owned(),
                nodes: plan.puzzle_nodes,
                boards: HashSet::new(),
                round,
                now: HashSet::new(),
            });
        if tried.round != round {
            tried.round = round;
            tried.now.clear();
        }
        let all: Vec<&str> = self.open.lines().collect();
        // Mỗi đợt bắt đầu ở một chỗ khác, để bản nào cũng có lúc tới các thế cuối danh sách.
        let first = (round as usize).wrapping_mul(plan.puzzles) % all.len().max(1);
        let turn = || all.iter().cycle().skip(first).take(all.len());
        let new =
            |fen: &&&str| !solved.contains(&board(fen)) && !tried.boards.contains(&board(fen));
        let now = |fen: &&&str| tried.now.contains(&board(fen));
        let turn = turn().filter(|fen| now(fen) || new(fen));
        let list = turn.take(plan.puzzles).filter(|fen| !now(fen));
        let list: Vec<&str> = list.copied().collect();
        let of = list.len();
        let (next, done) = (AtomicUsize::new(0), AtomicUsize::new(0));
        let tried = Mutex::new(tried);
        let work = || -> io::Result<()> {
            let mut searcher = model.searcher(32 << 20);
            loop {
                let Some(fen) = list.get(next.fetch_add(1, Ordering::Relaxed)) else {
                    return Ok(());
                };
                let pos = Position::from_fen(fen).map_err(io::Error::other)?;
                let mut guide =
                    Guide::new(&mut searcher, plan.terms, plan.puzzle_nodes / 40, MAX_PROOF);
                guide.cancel = cancel.clone();
                let found = guide.prove(&pos, plan.puzzle_nodes);
                if cancel.is_cancelled() {
                    return Ok(());
                }
                if let Some((moves, tree)) = found
                    && verify_win(&pos, plan.terms, &tree).is_ok()
                {
                    let level = rate(&pos, moves);
                    let line = Packed::line(moves, Claim::Wins, level, &board(fen), &[tree]);
                    let name = format!("{SOLVED}{}", &sha256_hex(board(fen).as_bytes())[..32]);
                    write_checked(&self.dir.join(name), line.as_bytes())?;
                }
                let mut tried = tried.lock().unwrap_or_else(PoisonError::into_inner);
                tried.boards.insert(board(fen));
                tried.now.insert(board(fen));
                write_whole(&path, &serde_json::to_vec(&*tried)?)?;
                drop(tried);
                let done = done.fetch_add(1, Ordering::Relaxed) + 1;
                on_step(Step::Solving { done, of });
            }
        };
        thread::scope(|scope| {
            let workers: Vec<_> = (0..plan.threads.clamp(1, of.max(1)))
                .map(|_| scope.spawn(work))
                .collect();
            workers
                .into_iter()
                .try_for_each(|worker| worker.join().expect("luồng giải thế không được lỗi"))
        })?;
        if cancel.is_cancelled() {
            return Err(LearnError::Cancelled);
        }
        Ok(())
    }

    /// Các thế mà việc tự học trên máy này đã giải được, mỗi thế một dòng của [`Packed`].
    pub fn solved(&self) -> io::Result<Vec<String>> {
        let lines = self.named(SOLVED)?.into_iter();
        Ok(lines
            .filter_map(|name| String::from_utf8(read_checked(&self.dir.join(name))?).ok())
            .collect())
    }

    fn played_files(&self) -> io::Result<Vec<String>> {
        self.named(PLAYED)
    }

    /// Tên các tệp bắt đầu bằng `start`, theo thứ tự.
    fn named(&self, start: &str) -> io::Result<Vec<String>> {
        let mut names: Vec<_> = fs::read_dir(&self.dir)?
            .filter_map(|entry| entry.ok()?.file_name().into_string().ok())
            .filter(|name| name.starts_with(start))
            .collect();
        names.sort_unstable();
        Ok(names)
    }

    fn play(
        &self,
        net: Option<&Arc<Net>>,
        round: u64,
        start: &(impl Fn(u64) -> Position + Sync),
        plan: Plan,
        cancel: &CancelToken,
        on_step: &(impl Fn(Step) + Sync),
    ) -> Result<(), LearnError> {
        let of = plan.games.div_ceil(GAMES_PER_FILE);
        let (next, done) = (AtomicUsize::new(0), AtomicUsize::new(0));
        let failed = Mutex::new(None);
        thread::scope(|scope| {
            for _ in 0..plan.threads.max(1) {
                scope.spawn(|| {
                    loop {
                        let part = next.fetch_add(1, Ordering::Relaxed);
                        if part >= of || cancel.is_cancelled() {
                            return;
                        }
                        let path = self.file(round, part);
                        if read_checked(&path).is_none() {
                            let first = round * 1_000_000 + (part * GAMES_PER_FILE) as u64;
                            let games = (first..first + GAMES_PER_FILE as u64).flat_map(|s| {
                                self_play(net, start(s), plan.nodes, plan.terms, cancel)
                            });
                            let bytes: Vec<u8> = games.flat_map(|s| s.to_bytes()).collect();
                            // Bị dừng thì các ván cuối trống, tệp này phải làm lại.
                            if cancel.is_cancelled() {
                                return;
                            }
                            if let Err(e) = write_checked(&path, &bytes) {
                                *failed.lock().unwrap_or_else(PoisonError::into_inner) = Some(e);
                                return;
                            }
                        }
                        let done = done.fetch_add(1, Ordering::Relaxed) + 1;
                        on_step(Step::Playing { done, of });
                    }
                });
            }
        });
        if let Some(e) = failed.into_inner().unwrap_or_else(PoisonError::into_inner) {
            return Err(e.into());
        }
        if cancel.is_cancelled() {
            return Err(LearnError::Cancelled);
        }
        Ok(())
    }

    /// Dữ liệu để luyện, bỏ thế trùng. Tệp quá cũ bị xóa, tệp hỏng bị bỏ qua.
    ///
    /// Phần cuối danh sách, dùng để đo sai số, gồm các ván riêng với khai cuộc riêng.
    fn samples(&self, plan: Plan) -> io::Result<Vec<Sample>> {
        let files = self.files()?;
        let keep = plan.keep_games.max(plan.games).div_ceil(GAMES_PER_FILE);
        let (old, kept) = files.split_at(files.len().saturating_sub(keep));
        for &(round, part) in old {
            fs::remove_file(self.file(round, part))?;
        }
        let mut seen = HashSet::new();
        let mut new = |sample: &Sample| seen.insert((sample.board, sample.red_to_move));
        let mut lessons = Vec::new();
        // Thế đã chứng minh đứng đầu: kết quả của nó là chắc chắn, ván đấu chỉ là một lần thử.
        if self.lessons {
            lessons.extend(bundled_samples().into_iter().filter(&mut new));
        }
        for line in self.solved()? {
            lessons.extend(proof_samples(&line).into_iter().filter(&mut new));
        }
        let played = self.played_files()?.into_iter().map(|n| self.dir.join(n));
        let kept = kept.iter().map(|&(round, part)| self.file(round, part));
        // Ván thật đứng trước, nên thế nào trùng với ván tự đấu thì lấy kết quả của ván thật.
        let mut games = Vec::new();
        for path in played.chain(kept) {
            let bytes = read_checked(&path).unwrap_or_default();
            for bytes in bytes.chunks_exact(Sample::BYTES) {
                let bytes = bytes.try_into().expect("đúng độ dài một thế");
                games.extend(Sample::from_bytes(bytes).filter(&mut new));
            }
        }
        // Lấy đều khắp các thế. Nhiều hơn chừng này thì bản mới đánh ván thường kém đi.
        let most = match games.len() {
            0 => lessons.len(),
            games => games / LESSON_SHARE,
        };
        let step = lessons.len().div_ceil(most.max(1)).max(1);
        let mut samples: Vec<_> = lessons.into_iter().step_by(step).collect();
        samples.append(&mut games);
        Ok(samples)
    }

    fn candidate(
        &self,
        base: Option<&Arc<Net>>,
        samples: &[Sample],
        round: u64,
        plan: Plan,
        cancel: &CancelToken,
        on_step: &impl Fn(Step),
    ) -> Result<Arc<Net>, LearnError> {
        let path = self.dir.join("candidate");
        if let Some(bytes) = read_checked(&path)
            && let Some((number, bytes)) = bytes.split_first_chunk()
            && u64::from_le_bytes(*number) == round
            && let Ok(net) = Net::from_bytes(bytes)
        {
            return Ok(Arc::new(net));
        }
        let of = plan.recipe.epochs;
        let result = fit(base.map(|net| &**net), samples, plan.recipe, |epoch, _| {
            on_step(Step::Fitting {
                done: epoch + 1,
                of,
            });
            !cancel.is_cancelled()
        });
        if cancel.is_cancelled() {
            return Err(LearnError::Cancelled);
        }
        let bytes = [&round.to_le_bytes()[..], &result.net.to_bytes()].concat();
        write_checked(&path, &bytes)?;
        Ok(Arc::new(result.net))
    }
}

/// Phần bàn cờ của một FEN hay một dòng của [`Packed`].
fn board(line: &str) -> String {
    match Packed::parse(line) {
        Some(packed) => packed.board.to_owned(),
        None => line.split(' ').next().unwrap_or_default().to_owned(),
    }
}

fn played_file(game: &Played) -> String {
    format!("{PLAYED}{}", game.id())
}

fn write_checked(path: &Path, bytes: &[u8]) -> io::Result<()> {
    write_whole(path, &[sha256_hex(bytes).as_bytes(), bytes].concat())
}

/// `None` khi chưa có hoặc nội dung không khớp mã băm ở đầu tệp.
fn read_checked(path: &Path) -> Option<Vec<u8>> {
    let mut bytes = fs::read(path).ok()?;
    let body = bytes.split_off(bytes.len().min(HASH));
    (sha256_hex(&body).as_bytes() == bytes).then_some(body)
}
