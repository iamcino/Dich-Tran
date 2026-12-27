//! M3 puzzle-v1 boundary. Team A owns these types; team B owns catalog
//! verification, authorisation, attempt transitions and persistence.
use crate::{Board, EndReason, Id, Move, Ruleset, Side, Snapshot, Status, Winner, V1};
use serde::{Deserialize, Serialize};
use std::num::{NonZeroU16, NonZeroU32};

macro_rules! enumeration {
    ($name:ident {$($value:ident),+}) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
        #[serde(rename_all = "snake_case")]
        pub enum $name { $($value),+ }
    };
}

enumeration!(Pace { Standard, Rapid });

/// Not inferred from the engine binary or FEN. Host provides the actual saved terms.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RuleTerms {
    pub ruleset: Ruleset,
    pub pace: Pace,
    pub rule_edition: NonZeroU32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String")]
pub struct Sha256(String);
impl TryFrom<String> for Sha256 {
    type Error = &'static str;
    fn try_from(value: String) -> Result<Self, Self::Error> {
        if value.len() != 64
            || !value
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        {
            return Err("expected lowercase SHA-256 hex");
        }
        Ok(Self(value))
    }
}
impl Sha256 {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PuzzleKey {
    pub puzzle_id: Id,
    pub catalog_version: Id,
}

enumeration!(Difficulty { Easy, Medium, Hard });
enumeration!(PuzzleCategory {
    Tactic,
    Defence,
    Endgame,
    Other
});
enumeration!(PuzzleGoal { RedWin, Draw });
enumeration!(Rights {
    PublicDomain,
    Licensed,
    ProjectOriginal
});
enumeration!(CatalogVerification {
    Verified,
    Provisional
});

/// Attribution is metadata, not proof of permission. Team B must establish it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Provenance {
    pub source_ref: Id,
    pub rights: Rights,
    pub rights_ref: Id,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum PuzzleStart {
    Fresh {
        board: Board,
        turn: Side,
    },
    /// Reserved until Host supports a historical start. Never reset history to
    /// zero to make a history-dependent puzzle fit the fresh FEN path.
    Replay {
        initial_board: Board,
        initial_turn: Side,
        history: Vec<Move>,
        board: Board,
        turn: Side,
    },
}
impl PuzzleStart {
    pub fn board(&self) -> &Board {
        match self {
            Self::Fresh { board, .. } | Self::Replay { board, .. } => board,
        }
    }
    pub fn turn(&self) -> Side {
        match self {
            Self::Fresh { turn, .. } | Self::Replay { turn, .. } => *turn,
        }
    }
    pub fn validate(&self) -> Result<(), &'static str> {
        if let Self::Replay {
            initial_board,
            initial_turn,
            history,
            board,
            turn,
        } = self
        {
            if history.is_empty() {
                return Err("replay requires nonempty history");
            }
            let mut cells = initial_board.cells().to_vec();
            let mut current = *initial_turn;
            for &mv in history {
                let from = mv.from().index();
                let to = mv.to().index();
                // Structural replay only; never substitute this for Rules.
                let own = |piece: i8| match current {
                    Side::Red => piece > 0,
                    Side::Black => piece < 0,
                };
                if !own(cells[from]) || own(cells[to]) {
                    return Err("inconsistent replay sides");
                }
                cells[to] = cells[from];
                cells[from] = 0;
                current = match current {
                    Side::Red => Side::Black,
                    Side::Black => Side::Red,
                };
            }
            if cells != board.cells() || current != *turn {
                return Err("replay does not match puzzle start");
            }
        }
        Ok(())
    }
}

/// Separate capability handshake. When absent/unsupported, all M3 features
/// stay hidden; an advertised catalog version must match the selected puzzle.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Capabilities {
    pub v: V1,
    pub puzzles_v1: Option<Id>,
    pub analysis_v1: bool,
    pub profiles_v1: bool,
}
impl Capabilities {
    pub fn can_start(&self, puzzle: &PuzzlePublic) -> bool {
        self.puzzles_v1.as_ref() == Some(&puzzle.key.catalog_version) && puzzle.can_start_mvp()
    }
}

/// This is the only catalog projection for browsing and self-solving.
/// It contains no SolutionView, proof tree, solution line or hidden checksum.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PuzzlePublic {
    pub v: V1,
    pub key: PuzzleKey,
    pub title: String,
    pub provenance: Provenance,
    pub category: PuzzleCategory,
    pub difficulty: Difficulty,
    pub start: PuzzleStart,
    pub solver_side: Side,
    pub goal: PuzzleGoal,
    pub terms: RuleTerms,
    pub verification: CatalogVerification,
}
impl PuzzlePublic {
    pub fn validate(&self) -> Result<(), &'static str> {
        if self.title.trim().is_empty() || self.title.chars().any(char::is_control) {
            return Err("invalid puzzle title");
        }
        self.start.validate()
    }
    /// Restricted MVP: verified fresh Red objectives; Host must still validate
    /// position legality, goal, supported Terms, rights and access before start.
    pub fn can_start_mvp(&self) -> bool {
        self.validate().is_ok()
            && self.verification == CatalogVerification::Verified
            && self.solver_side == Side::Red
            && matches!(self.start, PuzzleStart::Fresh { .. })
    }
    pub fn decode(bytes: &[u8]) -> serde_json::Result<Self> {
        let value: Self = serde_json::from_slice(bytes)?;
        value.validate().map_err(serde::de::Error::custom)?;
        Ok(value)
    }
}

enumeration!(AttemptMode { SelfSolve, Study });
enumeration!(AttemptPhase {
    Active,
    Submitted,
    Finished,
    Cancelled
});
enumeration!(HintLevel { None, Idea, Move });
impl HintLevel {
    const fn rank(self) -> u8 {
        match self {
            Self::None => 0,
            Self::Idea => 1,
            Self::Move => 2,
        }
    }
}

/// Metadata revision is independent of the match rev: a hint/reveal changes
/// attempt_rev without necessarily changing the board. Profile is local.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AttemptView {
    pub v: V1,
    pub attempt_id: Id,
    pub attempt_rev: u64,
    pub profile_id: Id,
    pub puzzle: PuzzleKey,
    pub mode: AttemptMode,
    pub phase: AttemptPhase,
    pub goal: PuzzleGoal,
    pub solver_side: Side,
    pub terms: RuleTerms,
    pub state: Snapshot,
    pub highest_hint: HintLevel,
    /// Sticky for this profile + puzzle/version even across fresh attempts.
    pub solution_seen: bool,
}
impl AttemptView {
    pub fn validate(&self) -> Result<(), &'static str> {
        self.state.validate()?;
        if self.state.ruleset != self.terms.ruleset {
            return Err("attempt terms mismatch");
        }
        if self.state.initial_board.is_none() || self.state.initial_turn.is_none() {
            return Err("attempt must retain explicit initial position");
        }
        if self.solver_side != Side::Red {
            return Err("MVP goal requires Red solver");
        }
        if self.mode == AttemptMode::Study && !self.solution_seen {
            return Err("study must record reveal");
        }
        if self.phase == AttemptPhase::Active && self.state.status == Status::Finished {
            return Err("active attempt has finished match");
        }
        if self.phase == AttemptPhase::Finished && self.state.status != Status::Finished {
            return Err("finished attempt requires finished match");
        }
        if (self.phase == AttemptPhase::Submitted || self.mode == AttemptMode::Study)
            && self.state.status == Status::Active
        {
            return Err("submit/study must freeze the live match");
        }
        Ok(())
    }
    pub fn decode(bytes: &[u8]) -> serde_json::Result<Self> {
        let value: Self = serde_json::from_slice(bytes)?;
        value.validate().map_err(serde::de::Error::custom)?;
        Ok(value)
    }
    /// Consumer may accept an equal/replayed view or a monotone update of
    /// the same attempt. Retry is a new explicitly created attempt. Metadata
    /// cannot change at an equal attempt rev; board can advance separately.
    pub fn updates(&self, previous: &Self) -> bool {
        if (previous.mode == AttemptMode::Study && self.mode != AttemptMode::Study)
            || (matches!(
                previous.phase,
                AttemptPhase::Finished | AttemptPhase::Cancelled
            ) && self.phase != previous.phase)
            || (previous.phase == AttemptPhase::Submitted && self.phase == AttemptPhase::Active)
        {
            return false;
        }
        if self.validate().is_err()
            || previous.validate().is_err()
            || self.attempt_id != previous.attempt_id
            || self.profile_id != previous.profile_id
            || self.puzzle != previous.puzzle
            || self.goal != previous.goal
            || self.solver_side != previous.solver_side
            || self.terms != previous.terms
            || self.state.match_id != previous.state.match_id
            || self.state.initial_board != previous.state.initial_board
            || self.state.initial_turn != previous.state.initial_turn
            || self.attempt_rev < previous.attempt_rev
            || self.state.rev < previous.state.rev
            || (previous.solution_seen && !self.solution_seen)
            || self.highest_hint.rank() < previous.highest_hint.rank()
        {
            return false;
        }
        if self.state.rev == previous.state.rev && self.state != previous.state {
            return false;
        }
        if self.attempt_rev == previous.attempt_rev {
            let mut old = previous.clone();
            old.state = self.state.clone();
            return *self == old;
        }
        true
    }
    pub fn matches_puzzle(&self, puzzle: &PuzzlePublic) -> bool {
        self.validate().is_ok()
            && puzzle.can_start_mvp()
            && self.puzzle == puzzle.key
            && self.goal == puzzle.goal
            && self.solver_side == puzzle.solver_side
            && self.terms == puzzle.terms
            && self.state.initial_board.as_ref() == Some(puzzle.start.board())
            && self.state.initial_turn == Some(puzzle.start.turn())
    }
    pub fn independent(&self) -> bool {
        self.mode == AttemptMode::SelfSolve
            && !self.solution_seen
            && self.highest_hint == HintLevel::None
    }
    pub fn ready_for_assessment(&self) -> bool {
        self.validate().is_ok()
            && self.mode == AttemptMode::SelfSolve
            && matches!(self.phase, AttemptPhase::Submitted | AttemptPhase::Finished)
    }
}

enumeration!(HintRequestLevel { Idea, Move });
/// Commands are separate from legacy game commands. They do not grant a
/// match seat or the right to advance the board; existing move goes via Host.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub enum AttemptAction {
    Hint { level: HintRequestLevel },
    Submit {},
    RevealSolution {},
    Retry {},
    Cancel {},
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AttemptCommand {
    pub v: V1,
    pub attempt_id: Id,
    pub expected_attempt_rev: u64,
    pub expected_match_rev: u64,
    pub request_id: Id,
    pub action: AttemptAction,
}
impl AttemptCommand {
    /// Structural stale check; Host resolves authenticated identity, permission,
    /// receipt idempotency and transition constraints before any write.
    pub fn matches(&self, attempt: &AttemptView) -> bool {
        attempt.validate().is_ok()
            && self.attempt_id == attempt.attempt_id
            && self.expected_attempt_rev == attempt.attempt_rev
            && self.expected_match_rev == attempt.state.rev
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StartAttempt {
    pub v: V1,
    pub puzzle: PuzzleKey,
    pub profile_id: Id,
    pub request_id: Id,
}

/// Solutions live in a separate, explicitly requested study response. It is
/// deliberately not part of PuzzlePublic, AttemptView or the engine search job.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SolutionLine {
    pub moves: Vec<Move>,
    pub winner: Winner,
    /// Source commentary, never synthesized by the transport.
    pub explanation: String,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StudyView {
    pub v: V1,
    pub puzzle: PuzzleKey,
    pub attempt_id: Id,
    pub attempt_rev: u64,
    pub solution_version: Id,
    pub solution_sha256: Sha256,
    pub lines: Vec<SolutionLine>,
}
impl StudyView {
    pub fn validate_for(&self, attempt: &AttemptView) -> Result<(), &'static str> {
        attempt.validate()?;
        if attempt.mode != AttemptMode::Study
            || !attempt.solution_seen
            || self.attempt_id != attempt.attempt_id
            || self.puzzle != attempt.puzzle
            || self.attempt_rev != attempt.attempt_rev
        {
            return Err("solution not bound to explicit study reveal");
        }
        if self.lines.is_empty() || self.lines.iter().any(|line| line.moves.is_empty()) {
            return Err("solution requires at least one nonempty line");
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GoalStatus {
    SolvedVerified,
    NotSolved,
    Provisional,
    Cancelled,
}
enumeration!(GoalEvidence {
    Proven,
    ObservedTerminal,
    Estimated,
    Unknown
});
enumeration!(Comparison {
    Matched,
    Equivalent,
    Better,
    Different,
    Unproven
});

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AttemptAssessment {
    pub attempt_id: Id,
    pub attempt_rev: u64,
    pub puzzle: PuzzleKey,
    pub status: GoalStatus,
    pub evidence: GoalEvidence,
    pub comparison: Comparison,
    pub solution_version: Id,
    /// B certifies the metric (if one exists); no shortest-line assumption.
    pub optimal_solver_moves: Option<NonZeroU16>,
    pub actual_solver_moves: u16,
    pub points: Option<u32>,
    pub max_points: NonZeroU32,
    pub independent_eligible: bool,
}
impl AttemptAssessment {
    pub fn validate_for(&self, attempt: &AttemptView) -> Result<(), &'static str> {
        if !attempt.ready_for_assessment()
            || self.attempt_id != attempt.attempt_id
            || self.attempt_rev != attempt.attempt_rev
            || self.puzzle != attempt.puzzle
        {
            return Err("assessment does not bind submitted attempt");
        }
        // MVP starts fresh; count solver's committed moves, not all ply.
        let first = attempt
            .state
            .initial_turn
            .ok_or("attempt initial turn required")?;
        let count = attempt
            .state
            .history
            .iter()
            .enumerate()
            .filter(|(i, _)| {
                (if i % 2 == 0 { first } else { opposite(first) }) == attempt.solver_side
            })
            .count();
        if usize::from(self.actual_solver_moves) != count {
            return Err("solver moves mismatch");
        }
        if self.status == GoalStatus::SolvedVerified {
            if !matches!(
                self.evidence,
                GoalEvidence::Proven | GoalEvidence::ObservedTerminal
            ) {
                return Err("verified goal requires evidence");
            }
            // A proof about the remaining position is not a proof that the
            // player solved it. Even the untouched starting board may be won.
            if count == 0 || attempt.state.status != Status::Finished {
                return Err("verified completion requires a played, finished attempt");
            }
            if !eligible_terminal(attempt) {
                return Err("ineligible terminal result");
            }
        } else if self.points.is_some() || self.independent_eligible {
            return Err("unverified goal cannot award points or independence");
        }
        if matches!(self.comparison, Comparison::Equivalent | Comparison::Better)
            && (self.evidence != GoalEvidence::Proven || self.status != GoalStatus::SolvedVerified)
        {
            return Err("alternative superiority requires proof");
        }
        if self.points.is_some_and(|p| p > self.max_points.get()) {
            return Err("points exceed cap");
        }
        if self.independent_eligible && !attempt.independent() {
            return Err("assisted or previously viewed attempt is not independent");
        }
        if attempt.solution_seen && self.points.is_some_and(|p| p != 0) {
            return Err("viewed solution cannot earn self-solve completion points");
        }
        Ok(())
    }
}
pub(crate) const fn opposite(side: Side) -> Side {
    match side {
        Side::Red => Side::Black,
        Side::Black => Side::Red,
    }
}
fn eligible_terminal(attempt: &AttemptView) -> bool {
    let Some(reason) = attempt.state.reason.as_deref().and_then(EndReason::parse) else {
        return false;
    };
    // Opponent timeouts, resignation, agreement or rule violations alone
    // do not demonstrate that the player solved a published position.
    let red_win = attempt.state.winner == Some(Winner::Red)
        && matches!(reason, EndReason::Checkmate | EndReason::NoMoves);
    let rule_draw = attempt.state.winner == Some(Winner::Draw)
        && matches!(
            reason,
            EndReason::Repetition | EndReason::NoCapture | EndReason::NoWinningChance
        );
    match attempt.goal {
        PuzzleGoal::RedWin => red_win,
        // A real win also satisfies a drawing objective. "Better" still
        // requires independent proof, not merely a weaker opponent's play.
        PuzzleGoal::Draw => rule_draw || red_win,
    }
}
