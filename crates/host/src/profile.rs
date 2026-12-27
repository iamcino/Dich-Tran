//! Hồ sơ luyện tập theo giao ước `analysis-v1`, cộng lại từ các báo cáo đã lưu mỗi lần hỏi.
//!
//! Không có tổng nào được giữ riêng, nên đánh giá lại hay giải lại không cộng thêm được: mỗi ván
//! tính một lần, mỗi thế chỉ tính lượt cao điểm nhất, kể cả khi kho đổi phiên bản.

use std::collections::{BTreeMap, HashMap, HashSet};

use dt_engine::{scoring::SCORING_VERSION, Level, Tally, MODEL, REVIEW_VERSION};
use dt_protocol::{
    analysis::{Confidence, FacetSummary, ProfileSummary, SkillEstimate, SkillFacet, TrendSample},
    puzzle::{PuzzleGoal, PuzzleKey, PuzzlePublic},
    Id, V1,
};
use dt_storage::{AttemptScore, ScoredAttempt, ScoredGame, Versions};

use crate::{
    host::{Host, HostError, Result, Worker},
    puzzle::name,
};

pub(crate) const VERSIONS: Versions = Versions {
    model: MODEL,
    eval: REVIEW_VERSION,
    scoring: SCORING_VERSION,
};

/// Ít hơn thì chưa ước lượng trình độ.
const MIN_GAMES: u32 = 5;
const MIN_MOVES: u32 = 30;
/// Điểm trung bình của một ván dao động khoảng 10, nên cần chừng này ván mới bớt dè dặt.
const STEADY_GAMES: u32 = 20;
/// Ít thế hơn chừng này thì nhận xét về chiến thuật và phòng thủ còn yếu.
const STEADY_PUZZLES: u32 = 10;
const RECOMMENDED: usize = 3;
const DAY_MS: i64 = 86_400_000;

impl Host {
    /// Hồ sơ luyện tập của `who`, chỉ gồm kết quả chấm bằng phiên bản hiện tại.
    ///
    /// Đây không phải Elo. `estimate.band` là mức máy có chất lượng nước đi gần nhất, và chỉ có
    /// khi đã đủ ván.
    pub fn profile(&self, who: &Id) -> Result<ProfileSummary> {
        let who = who.clone();
        self.call(move |w, _| w.profile(&who))
    }
}

impl Worker {
    fn profile(&self, who: &Id) -> Result<ProfileSummary> {
        let games = self.store.scored_games(who, VERSIONS)?;
        let attempts = self.store.scored_attempts(who, VERSIONS)?;
        let seen = self.store.solutions_seen(who)?;
        let puzzles = self.library.as_ref().map_or(&[][..], |l| l.puzzles());
        let summary = summarize(who, &games, &attempts, &seen, puzzles);
        summary
            .validate()
            .map_err(|e| HostError::Corrupt(e.to_owned()))?;
        Ok(summary)
    }
}

/// Tổng cộng dồn tới một lúc nào đó.
#[derive(Default)]
struct Totals<'a> {
    games: u32,
    /// Khai cuộc, trung cuộc, tàn cuộc.
    stages: [Tally; 3],
    /// Lượt cao điểm nhất của mỗi thế, kèm mục tiêu của thế.
    best: HashMap<&'a str, (PuzzleGoal, &'a AttemptScore)>,
    independent: HashSet<&'a str>,
}

impl<'a> Totals<'a> {
    fn game(&mut self, game: &ScoredGame) {
        // Ván không có nước nào được chấm thì chưa nói lên điều gì.
        if game.stages.iter().all(|&(moves, _)| moves == 0) {
            return;
        }
        self.games += 1;
        for (total, &(moves, quality)) in self.stages.iter_mut().zip(&game.stages) {
            total.add(Tally { moves, quality });
        }
    }

    fn attempt(&mut self, attempt: &'a ScoredAttempt) {
        let puzzle = attempt.puzzle_id.as_str();
        if attempt.score.independent {
            self.independent.insert(puzzle);
        }
        // Chưa đủ căn cứ thì không phải là sai.
        if !matches!(
            attempt.score.goal_status.as_str(),
            "solved_verified" | "not_solved"
        ) {
            return;
        }
        let new = (attempt.goal, &attempt.score);
        let kept = self.best.entry(puzzle).or_insert(new);
        if attempt.score.points > kept.1.points {
            *kept = new;
        }
    }

    fn moves(&self) -> Tally {
        let mut all = Tally::default();
        self.stages.iter().for_each(|&stage| all.add(stage));
        all
    }

    fn points(&self) -> u64 {
        self.best.values().map(|(_, s)| u64::from(s.points)).sum()
    }

    fn stage(&self, facet: SkillFacet, tally: Tally) -> FacetSummary {
        FacetSummary {
            facet,
            samples: tally.moves,
            quality: tally.mean(),
            confidence: match tally.moves {
                0 => Confidence::Unknown,
                moves if moves < MIN_MOVES || self.games < STEADY_GAMES => Confidence::Low,
                _ => Confidence::Medium,
            },
        }
    }

    /// Phần trăm điểm đạt được trên các thế có mục tiêu này.
    fn puzzles(&self, facet: SkillFacet, goal: PuzzleGoal) -> FacetSummary {
        let mut tally = Tally::default();
        for (_, score) in self.best.values().filter(|(g, _)| *g == goal) {
            let percent = (score.points * 100 + score.max_points / 2) / score.max_points;
            tally.add(Tally {
                moves: 1,
                quality: percent,
            });
        }
        FacetSummary {
            facet,
            samples: tally.moves,
            quality: tally.mean(),
            confidence: match tally.moves {
                0 => Confidence::Unknown,
                n if n < STEADY_PUZZLES => Confidence::Low,
                _ => Confidence::Medium,
            },
        }
    }

    fn sample(&self, utc_day: u32) -> TrendSample {
        let moves = self.moves();
        TrendSample {
            utc_day,
            games_assessed: self.games,
            independent_puzzles: self.independent.len() as u32,
            scored_moves: moves.moves,
            challenge_points: self.points(),
            quality: moves.mean(),
        }
    }
}

fn summarize(
    who: &Id,
    games: &[ScoredGame],
    attempts: &[ScoredAttempt],
    seen: &[String],
    puzzles: &[PuzzlePublic],
) -> ProfileSummary {
    let day = |at_ms: i64| u32::try_from(at_ms.div_euclid(DAY_MS)).unwrap_or(0);
    let mut days: BTreeMap<u32, (Vec<&ScoredGame>, Vec<&ScoredAttempt>)> = BTreeMap::new();
    for game in games {
        days.entry(day(game.at_ms)).or_default().0.push(game);
    }
    for attempt in attempts {
        days.entry(day(attempt.at_ms)).or_default().1.push(attempt);
    }
    let mut totals = Totals::default();
    let mut trend = Vec::with_capacity(days.len());
    for (utc_day, (games, attempts)) in days {
        games.into_iter().for_each(|game| totals.game(game));
        attempts.into_iter().for_each(|a| totals.attempt(a));
        trend.push(totals.sample(utc_day));
    }

    let moves = totals.moves();
    let [opening, middlegame, endgame] = totals.stages;
    let tactics = totals.puzzles(SkillFacet::Tactics, PuzzleGoal::RedWin);
    let defence = totals.puzzles(SkillFacet::Defence, PuzzleGoal::Draw);
    let recommendations = recommend(&totals, &tactics, &defence, seen, puzzles);
    ProfileSummary {
        v: V1,
        profile_id: who.clone(),
        scoring_version: name(VERSIONS.scoring),
        model: name(VERSIONS.model),
        eval_version: name(VERSIONS.eval),
        challenge_points: totals.points(),
        games_assessed: totals.games,
        independent_puzzles: totals.independent.len() as u32,
        scored_moves: moves.moves,
        quality: moves.mean(),
        estimate: moves
            .mean()
            .filter(|_| totals.games >= MIN_GAMES && moves.moves >= MIN_MOVES)
            .map(|quality| SkillEstimate {
                band: name(band(quality).as_str()),
                confidence: if totals.games < STEADY_GAMES {
                    Confidence::Low
                } else {
                    Confidence::Medium
                },
            }),
        facets: vec![
            totals.stage(SkillFacet::Opening, opening),
            totals.stage(SkillFacet::Middlegame, middlegame),
            totals.stage(SkillFacet::Endgame, endgame),
            tactics,
            defence,
        ],
        trend,
        recommendations,
    }
}

/// Mức máy gần nhất. Ở ván tự đấu, Dễ được 75 đến 82, Vừa 92 đến 94, Khó 97.
fn band(quality: u8) -> Level {
    match quality {
        ..=87 => Level::Easy,
        88..=95 => Level::Medium,
        _ => Level::Hard,
    }
}

/// Thế còn lấy thêm được điểm: thế chưa giải trước, rồi mặt đang yếu hơn, rồi thế dễ hơn.
fn recommend(
    totals: &Totals,
    tactics: &FacetSummary,
    defence: &FacetSummary,
    seen: &[String],
    puzzles: &[PuzzlePublic],
) -> Vec<PuzzleKey> {
    let mut open: Vec<_> = puzzles
        .iter()
        .filter(|puzzle| puzzle.can_start_mvp())
        .filter_map(|puzzle| {
            let id = puzzle.key.puzzle_id.as_str();
            let best = totals.best.get(id).map(|(_, score)| *score);
            let full = best.is_some_and(|score| score.points == score.max_points);
            if full || seen.iter().any(|seen| seen == id) {
                return None;
            }
            let facet = match puzzle.goal {
                PuzzleGoal::RedWin => tactics,
                PuzzleGoal::Draw => defence,
            };
            let solved = best.is_some_and(|score| score.points > 0);
            let order = (solved, facet.quality.unwrap_or(0), puzzle.difficulty as u8);
            Some((order, &puzzle.key))
        })
        .collect();
    open.sort_by_key(|(order, _)| *order);
    let keys = open.into_iter().map(|(_, key)| key.clone());
    keys.take(RECOMMENDED).collect()
}

#[cfg(test)]
mod tests {
    use dt_engine::puzzle::Library;

    use super::*;

    fn id(s: &str) -> Id {
        name(s)
    }

    fn game(day: i64, moves: u32, quality: u32) -> ScoredGame {
        ScoredGame {
            stages: [(moves, moves * quality), (0, 0), (0, 0)],
            at_ms: day * DAY_MS + 5,
        }
    }

    fn solved(puzzle: &str, day: i64, points: u32, independent: bool) -> ScoredAttempt {
        ScoredAttempt {
            puzzle_id: puzzle.into(),
            goal: PuzzleGoal::RedWin,
            score: AttemptScore {
                goal_status: if points > 0 {
                    "solved_verified"
                } else {
                    "not_solved"
                }
                .into(),
                points,
                max_points: 200,
                independent,
            },
            at_ms: day * DAY_MS,
        }
    }

    fn sum(games: &[ScoredGame], attempts: &[ScoredAttempt]) -> ProfileSummary {
        let summary = summarize(&id("me"), games, attempts, &[], &[]);
        summary.validate().unwrap();
        summary
    }

    #[test]
    fn repeats_never_add_points() {
        let attempts = [
            solved("a", 1, 120, false),
            solved("a", 1, 120, false),
            solved("a", 2, 200, true),
            solved("a", 3, 200, true),
            solved("a", 4, 0, false),
            solved("b", 4, 170, false),
        ];
        let summary = sum(&[], &attempts);
        assert_eq!(summary.challenge_points, 370);
        assert_eq!(summary.independent_puzzles, 1);
        let points: Vec<_> = summary
            .trend
            .iter()
            .map(|t| (t.utc_day, t.challenge_points))
            .collect();
        assert_eq!(points, [(1, 120), (2, 200), (3, 200), (4, 370)]);
        let tactics = &summary.facets[3];
        assert_eq!((tactics.samples, tactics.quality), (2, Some(93)));
        assert_eq!(summary.quality, None);
    }

    #[test]
    fn an_unclear_result_is_not_a_failure() {
        let mut unclear = solved("a", 1, 0, false);
        unclear.score.goal_status = "provisional".into();
        let summary = sum(&[], &[unclear]);
        assert_eq!(summary.facets[3].samples, 0);
        assert_eq!(summary.facets[3].quality, None);
    }

    #[test]
    fn a_level_needs_enough_games_and_moves() {
        let games: Vec<_> = (0..5).map(|day| game(day, 6, 93)).collect();
        assert_eq!(sum(&games[..4], &[]).estimate, None);
        let estimate = sum(&games, &[]).estimate.unwrap();
        assert_eq!(estimate.band.as_str(), "medium");
        assert_eq!(estimate.confidence, Confidence::Low);
        let short: Vec<_> = (0..5).map(|day| game(day, 5, 93)).collect();
        assert_eq!(sum(&short, &[]).estimate, None);
        // Ván không chấm được nước nào thì không làm đủ số ván.
        let padded = [&games[..4], &[game(9, 0, 0)]].concat();
        assert_eq!(sum(&padded, &[]).games_assessed, 4);
        assert_eq!(sum(&[], &[]).scored_moves, 0);
    }

    #[test]
    fn only_open_puzzles_are_recommended() {
        let library = Library::bundled().unwrap();
        // Đủ ít để thấy được cả thế đứng cuối.
        let puzzles = &library.puzzles()[..3];
        let keys = |attempts: &[ScoredAttempt], seen: &[String]| -> Vec<String> {
            summarize(&id("me"), &[], attempts, seen, puzzles)
                .recommendations
                .iter()
                .map(|key| key.puzzle_id.as_str().to_owned())
                .collect()
        };
        assert_eq!(keys(&[], &[]).len(), 3);
        let first = puzzles[0].key.puzzle_id.as_str();
        assert!(!keys(&[solved(first, 1, 200, true)], &[]).contains(&first.to_owned()));
        assert!(!keys(&[], &[first.to_owned()]).contains(&first.to_owned()));
        // Giải được một phần thì còn gợi lại, nhưng sau các thế chưa giải.
        assert_eq!(keys(&[solved(first, 1, 120, false)], &[])[2], first);
    }
}
