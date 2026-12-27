//! M3 analysis-v1, read-only. No result is a move command. The Host creates
//! immutable jobs from a concluded game or submitted self-solve attempt.
use crate::puzzle::{opposite, AttemptAssessment, AttemptView, RuleTerms, Sha256};
use crate::{Id, Limits, Move, Score, Side, Snapshot, Status, V1};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum AnalysisSource {
    Game {
        state: Box<Snapshot>,
        subject: Side,
        /// None for an anonymous/unattributed seat; no profile update.
        profile_id: Option<Id>,
        terms: RuleTerms,
    },
    Puzzle {
        attempt: Box<AttemptView>,
    },
}
impl AnalysisSource {
    pub fn state(&self) -> &Snapshot {
        match self {
            Self::Game { state, .. } => state,
            Self::Puzzle { attempt } => &attempt.state,
        }
    }
    pub fn terms(&self) -> RuleTerms {
        match self {
            Self::Game { terms, .. } => *terms,
            Self::Puzzle { attempt } => attempt.terms,
        }
    }
    pub fn subject(&self) -> Side {
        match self {
            Self::Game { subject, .. } => *subject,
            Self::Puzzle { attempt } => attempt.solver_side,
        }
    }
    pub fn validate(&self) -> Result<(), &'static str> {
        self.state().validate()?;
        if self.state().ruleset != self.terms().ruleset {
            return Err("analysis terms do not match snapshot");
        }
        match self {
            Self::Game { state, .. } if state.status != Status::Finished => {
                Err("game review requires finished game")
            }
            Self::Puzzle { attempt } if !attempt.ready_for_assessment() => {
                Err("puzzle analysis requires submitted self-solve attempt")
            }
            _ => Ok(()),
        }
    }
}

/// Echo the complete immutable job in the response, not just a rev or an
/// engine ID. Hash is a Host-generated canonical analysis-source digest (including Terms and attempt metadata), never a
/// substitute for equality. Search input intentionally has no reference answer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AnalysisJob {
    pub v: V1,
    pub analysis_id: Id,
    pub source: AnalysisSource,
    pub source_sha256: Sha256,
    pub model: Id,
    pub eval_version: Id,
    pub scoring_version: Id,
    pub limits: Limits,
}
impl AnalysisJob {
    pub fn validate(&self) -> Result<(), &'static str> {
        self.source.validate()
    }
    pub fn decode(bytes: &[u8]) -> serde_json::Result<Self> {
        let value: Self = serde_json::from_slice(bytes)?;
        value.validate().map_err(serde::de::Error::custom)?;
        Ok(value)
    }
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AnalysisCancel {
    pub v: V1,
    pub analysis_id: Id,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Bound {
    Exact,
    Lower,
    Upper,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MoveClass {
    Best,
    Good,
    Inaccuracy,
    Mistake,
    Blunder,
    Forced,
    Unclear,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MoveTag {
    FoundMate,
    MissedMate,
    GoodDefence,
    TurningPoint,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Confidence {
    High,
    Medium,
    Low,
    Unknown,
}

/// Each evaluation is from the same root, with the existing positive-Red
/// score convention. B checks legality/PV, keeps cp/mate separate and
/// provides the score; the UI never calculates a grade from unverified bounds.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Evaluation {
    #[serde(rename = "move")]
    pub mv: Move,
    pub score: Score,
    pub bound: Bound,
    pub depth: u32,
    pub nodes: u64,
    pub elapsed_ms: u64,
    pub pv: Vec<Move>,
}
impl Evaluation {
    fn validate(&self, limits: &Limits) -> Result<(), &'static str> {
        if self.nodes > limits.nodes.get() {
            return Err("evaluation exceeds node budget");
        }
        if self.depth > 0 && self.pv.first() != Some(&self.mv) {
            return Err("completed evaluation requires PV starting at candidate");
        }
        if self.pv.first().is_some_and(|first| *first != self.mv) {
            return Err("PV starts with a different move");
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MoveAssessment {
    /// One-based committed ply in source history.
    pub ply: u32,
    pub side: Side,
    pub played: Move,
    pub best: Option<Evaluation>,
    pub played_eval: Option<Evaluation>,
    pub class: MoveClass,
    pub confidence: Confidence,
    /// Optional engine-supported explanations, never derived from UI clicks.
    pub tags: Vec<MoveTag>,
    /// None means not scored, never zero by default.
    pub quality: Option<u8>,
}
impl MoveAssessment {
    fn validate_for(&self, job: &AnalysisJob) -> Result<(), &'static str> {
        let state = job.source.state();
        let Some(index) = self.ply.checked_sub(1).map(|p| p as usize) else {
            return Err("ply must be nonzero");
        };
        if state.history.get(index) != Some(&self.played) {
            return Err("assessment played move not in committed history");
        }
        let first = state.initial_turn.unwrap_or(Side::Red);
        let side = if index % 2 == 0 {
            first
        } else {
            opposite(first)
        };
        if self.side != side || self.side != job.source.subject() {
            return Err("assessment wrong subject side");
        }
        if let Some(best) = &self.best {
            best.validate(&job.limits)?;
        }
        if let Some(played) = &self.played_eval {
            played.validate(&job.limits)?;
            if played.mv != self.played {
                return Err("played evaluation bound to wrong move");
            }
        }
        if self.tags.iter().copied().collect::<HashSet<_>>().len() != self.tags.len() {
            return Err("duplicate move tags");
        }
        if let Some(q) = self.quality {
            if q > 100
                || matches!(self.class, MoveClass::Forced | MoveClass::Unclear)
                || matches!(self.confidence, Confidence::Unknown | Confidence::Low)
            {
                return Err("invalid scored move");
            }
            let (Some(best), Some(played)) = (&self.best, &self.played_eval) else {
                return Err("scored move requires both evaluations");
            };
            if best.depth == 0
                || best.depth != played.depth
                || best.bound != Bound::Exact
                || played.bound != Bound::Exact
                || best.nodes == 0
                || played.nodes == 0
            {
                return Err("non-comparable or unfinished evaluations");
            }
            // cp/mate mixed cases are not graded by subtracting incompatible
            // scores. B may report the category/proof without numeric quality.
            if std::mem::discriminant(&best.score) != std::mem::discriminant(&played.score) {
                return Err("mixed score kinds cannot be graded numerically");
            }
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReportState {
    Complete,
    Provisional,
    Cancelled,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AnalysisReport {
    pub v: V1,
    pub job: AnalysisJob,
    pub status: ReportState,
    pub moves: Vec<MoveAssessment>,
    pub assessed_moves: u32,
    pub eligible_moves: u32,
    pub game_quality: Option<u8>,
    pub attempt_assessment: Option<AttemptAssessment>,
}
impl AnalysisReport {
    pub fn validate(&self) -> Result<(), &'static str> {
        self.job.validate()?;
        if self.status == ReportState::Cancelled {
            if !self.moves.is_empty()
                || self.assessed_moves != 0
                || self.eligible_moves != 0
                || self.game_quality.is_some()
                || self.attempt_assessment.is_some()
            {
                return Err("cancelled report cannot carry results");
            }
            return Ok(());
        }
        let mut seen = HashSet::new();
        for mv in &self.moves {
            mv.validate_for(&self.job)?;
            if !seen.insert(mv.ply) {
                return Err("duplicate assessed ply");
            }
        }
        let scored = self.moves.iter().filter(|m| m.quality.is_some()).count();
        // eligible_moves is coverage denominator for all subject moves. It does
        // not count a forced move as evidence of skill; B reports its class.
        let source = self.job.source.state();
        let first = source.initial_turn.unwrap_or(Side::Red);
        let subject_count = source
            .history
            .iter()
            .enumerate()
            .filter(|(i, _)| {
                (if i % 2 == 0 { first } else { opposite(first) }) == self.job.source.subject()
            })
            .count();
        let forced_count = self
            .moves
            .iter()
            .filter(|m| m.class == MoveClass::Forced)
            .count();
        if self.assessed_moves as usize != scored
            || self.eligible_moves as usize != subject_count - forced_count
            || self.assessed_moves > self.eligible_moves
            || self.game_quality.is_some_and(|q| q > 100)
            || self.game_quality.is_some() != (scored > 0)
        {
            return Err("analysis coverage/quality mismatch");
        }
        if self.status == ReportState::Complete && self.moves.len() != subject_count {
            return Err("complete report must explicitly classify every subject move");
        }
        match (&self.job.source, &self.attempt_assessment) {
            (AnalysisSource::Game { .. }, Some(_)) => {
                return Err("game report cannot contain puzzle award")
            }
            (AnalysisSource::Puzzle { attempt }, Some(grade)) => grade.validate_for(attempt)?,
            (AnalysisSource::Puzzle { .. }, None) if self.status == ReportState::Complete => {
                return Err("complete puzzle report requires goal assessment");
            }
            _ => {}
        }
        Ok(())
    }
    pub fn decode(bytes: &[u8]) -> serde_json::Result<Self> {
        let value: Self = serde_json::from_slice(bytes)?;
        value.validate().map_err(serde::de::Error::custom)?;
        Ok(value)
    }
    /// Caller clears active immediately on cancellation and rebinds whenever the
    /// source changes. Complete/provisional reports are read-only projections.
    pub fn matches_active(&self, current: &AnalysisSource, active: Option<&AnalysisJob>) -> bool {
        self.status != ReportState::Cancelled
            && self.validate().is_ok()
            && active == Some(&self.job)
            && current == &self.job.source
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SkillEstimate {
    /// Local training level, not an Elo or a competitive ladder rating.
    pub band: Id,
    pub confidence: Confidence,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SkillFacet {
    Opening,
    Middlegame,
    Endgame,
    Tactics,
    Defence,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FacetSummary {
    pub facet: SkillFacet,
    pub samples: u32,
    pub quality: Option<u8>,
    pub confidence: Confidence,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TrendSample {
    /// Cumulative local totals at the UTC day (days since Unix epoch).
    pub utc_day: u32,
    pub games_assessed: u32,
    pub independent_puzzles: u32,
    pub scored_moves: u32,
    pub challenge_points: u64,
    pub quality: Option<u8>,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProfileSummary {
    pub v: V1,
    pub profile_id: Id,
    pub scoring_version: Id,
    pub model: Id,
    pub eval_version: Id,
    pub challenge_points: u64,
    pub games_assessed: u32,
    pub independent_puzzles: u32,
    pub scored_moves: u32,
    pub quality: Option<u8>,
    pub estimate: Option<SkillEstimate>,
    pub facets: Vec<FacetSummary>,
    pub trend: Vec<TrendSample>,
    pub recommendations: Vec<crate::puzzle::PuzzleKey>,
}
impl ProfileSummary {
    pub fn validate(&self) -> Result<(), &'static str> {
        if self.quality.is_some_and(|q| q > 100)
            || self.quality.is_some() != (self.scored_moves > 0)
            || (self.estimate.is_some() && self.scored_moves == 0)
        {
            return Err("invalid profile coverage");
        }
        let mut seen = HashSet::new();
        for facet in &self.facets {
            if !seen.insert(facet.facet)
                || facet.quality.is_some_and(|q| q > 100)
                || (facet.quality.is_some() && facet.samples == 0)
                || (facet.samples == 0 && facet.confidence != Confidence::Unknown)
            {
                return Err("invalid skill facet");
            }
        }
        let mut previous: Option<&TrendSample> = None;
        for sample in &self.trend {
            if sample.games_assessed > self.games_assessed
                || sample.independent_puzzles > self.independent_puzzles
                || sample.scored_moves > self.scored_moves
                || sample.challenge_points > self.challenge_points
                || sample.quality.is_some_and(|q| q > 100)
                || sample.quality.is_some() != (sample.scored_moves > 0)
                || previous.is_some_and(|p| {
                    p.utc_day >= sample.utc_day
                        || p.games_assessed > sample.games_assessed
                        || p.independent_puzzles > sample.independent_puzzles
                        || p.scored_moves > sample.scored_moves
                        || p.challenge_points > sample.challenge_points
                })
            {
                return Err("invalid profile trend");
            }
            previous = Some(sample);
        }
        let mut keys = HashSet::new();
        for key in &self.recommendations {
            if !keys.insert((&key.puzzle_id, &key.catalog_version)) {
                return Err("duplicate recommendation");
            }
        }
        Ok(())
    }
}
