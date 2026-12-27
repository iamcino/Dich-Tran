//! Dịch Trận v1 wire types. The host owns revisions and the rules crate owns legality.
#![forbid(unsafe_code)]
use serde::{Deserialize, Serialize};
use std::{
    num::{NonZeroU16, NonZeroU64},
    str::FromStr,
};

pub use serde_json::{from_slice, to_vec};

pub mod analysis;
pub mod co_up;
pub mod puzzle;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "u8", into = "u8")]
pub struct V1;
impl TryFrom<u8> for V1 {
    type Error = &'static str;
    fn try_from(n: u8) -> Result<Self, Self::Error> {
        if n == 1 {
            Ok(Self)
        } else {
            Err("unsupported protocol version")
        }
    }
}
impl From<V1> for u8 {
    fn from(_: V1) -> Self {
        1
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "String")]
pub struct Id(String);
impl TryFrom<String> for Id {
    type Error = &'static str;
    fn try_from(s: String) -> Result<Self, Self::Error> {
        if s.trim().is_empty() || s.chars().any(char::is_control) {
            Err("invalid id")
        } else {
            Ok(Self(s))
        }
    }
}
impl Id {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Square(u8);
impl Square {
    pub fn index(self) -> usize {
        self.0.into()
    }
    pub fn from_index(n: u8) -> Option<Self> {
        (n < 90).then_some(Self(n))
    }
    fn parse(file: u8, rank: u8) -> Result<Self, &'static str> {
        if !(b'a'..=b'i').contains(&file) || !rank.is_ascii_digit() {
            return Err("square outside a0..i9");
        }
        Ok(Self((b'9' - rank) * 9 + (file - b'a')))
    }
}
impl std::fmt::Display for Square {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}{}", char::from(b'a' + self.0 % 9), 9 - self.0 / 9)
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Move(Square, Square);
impl Move {
    pub fn from(self) -> Square {
        self.0
    }
    pub fn to(self) -> Square {
        self.1
    }
    pub fn new(a: Square, b: Square) -> Result<Self, &'static str> {
        if a == b {
            Err("identical squares")
        } else {
            Ok(Self(a, b))
        }
    }
}
impl FromStr for Move {
    type Err = &'static str;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let &[a, b, c, d] = s.as_bytes() else {
            return Err("expected four ASCII coordinates");
        };
        Self::new(Square::parse(a, b)?, Square::parse(c, d)?)
    }
}
impl TryFrom<String> for Move {
    type Error = &'static str;
    fn try_from(s: String) -> Result<Self, Self::Error> {
        s.parse()
    }
}
impl From<Move> for String {
    fn from(m: Move) -> Self {
        format!("{}{}", m.0, m.1)
    }
}

macro_rules! wire_enum {
 ($name:ident {$($val:ident),+})=>{
 #[derive(Debug,Clone,Copy,PartialEq,Eq,Serialize,Deserialize)]
 #[serde(rename_all="snake_case")]
 pub enum $name {$($val),+}
 }
}
wire_enum!(Side { Red, Black });
wire_enum!(Status {
    Active,
    Paused,
    Finished
});
wire_enum!(Winner { Red, Black, Draw });
wire_enum!(ErrorCode {
    IdConflict,
    StaleRev,
    WrongTurn,
    IllegalMove,
    Paused,
    Finished,
    Forbidden
});
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Ruleset {
    #[serde(rename = "casual-v1")]
    CasualV1,
    #[serde(rename = "wxf-2018")]
    Wxf2018,
    #[serde(rename = "cxa-2020")]
    Cxa2020,
}
impl Ruleset {
    pub const ALL: [Self; 3] = [Self::CasualV1, Self::Wxf2018, Self::Cxa2020];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::CasualV1 => "casual-v1",
            Self::Wxf2018 => "wxf-2018",
            Self::Cxa2020 => "cxa-2020",
        }
    }
}

/// Known v1 endings. Snapshot.reason remains a string to read previous and future
/// reason codes without breaking existing recordings. Paused reasons are separate.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EndReason {
    Checkmate,
    NoMoves,
    Repetition,
    NoCapture,
    PerpetualCheck,
    PerpetualChase,
    Timeout,
    Resign,
    EarlyRepetition,
    NoWinningChance,
    Agreement,
}
impl EndReason {
    pub const ALL: [Self; 11] = [
        Self::Checkmate,
        Self::NoMoves,
        Self::Repetition,
        Self::NoCapture,
        Self::PerpetualCheck,
        Self::PerpetualChase,
        Self::Timeout,
        Self::Resign,
        Self::EarlyRepetition,
        Self::NoWinningChance,
        Self::Agreement,
    ];
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Checkmate => "checkmate",
            Self::NoMoves => "no_moves",
            Self::Repetition => "repetition",
            Self::NoCapture => "no_capture",
            Self::PerpetualCheck => "perpetual_check",
            Self::PerpetualChase => "perpetual_chase",
            Self::Timeout => "timeout",
            Self::Resign => "resign",
            Self::EarlyRepetition => "early_repetition",
            Self::NoWinningChance => "no_winning_chance",
            Self::Agreement => "agreement",
        }
    }

    pub fn parse(code: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|reason| reason.as_str() == code)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "Vec<i8>")]
pub struct Board(Vec<i8>);
impl TryFrom<Vec<i8>> for Board {
    type Error = &'static str;
    fn try_from(v: Vec<i8>) -> Result<Self, Self::Error> {
        if v.len() != 90 || v.iter().any(|p| !(-7..=7).contains(p)) {
            return Err("expected 90 piece codes in -7..7");
        }
        Ok(Self(v))
    }
}
impl Board {
    pub fn cells(&self) -> &[i8] {
        &self.0
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Snapshot {
    pub v: V1,
    pub match_id: Id,
    pub rev: u64,
    pub ply: u32,
    pub status: Status,
    pub turn: Side,
    pub board: Board,
    pub history: Vec<Move>,
    pub legal: Vec<Move>,
    pub check: bool,
    pub ruleset: Ruleset,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub winner: Option<Winner>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub initial_board: Option<Board>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub initial_turn: Option<Side>,
}
impl Snapshot {
    pub fn validate(&self) -> Result<(), &'static str> {
        if self.ply as usize != self.history.len() || self.rev < u64::from(self.ply) {
            return Err("history/ply/rev mismatch");
        }
        if self.initial_board.is_some() != self.initial_turn.is_some() {
            return Err("incomplete start position");
        }
        if self.status != Status::Active && !self.legal.is_empty() {
            return Err("inactive match has legal moves");
        }
        if (self.status == Status::Finished) != self.winner.is_some() {
            return Err("winner/status mismatch");
        }
        if self.status == Status::Finished
            && self.reason.as_deref().is_none_or(|s| s.trim().is_empty())
        {
            return Err("missing end reason");
        }
        if self.status == Status::Finished {
            match self.reason.as_deref().and_then(EndReason::parse) {
                Some(EndReason::EarlyRepetition)
                    if self.ruleset != Ruleset::Cxa2020 || self.winner != Some(Winner::Black) =>
                {
                    return Err("CXA early repetition requires black winner");
                }
                Some(EndReason::NoWinningChance | EndReason::Agreement)
                    if self.winner != Some(Winner::Draw) =>
                {
                    return Err("draw reason requires draw winner");
                }
                _ => {}
            }
        }
        Ok(())
    }
    pub fn decode(bytes: &[u8]) -> serde_json::Result<Self> {
        let s: Self = from_slice(bytes)?;
        s.validate().map_err(serde::de::Error::custom)?;
        Ok(s)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub enum Action {
    Move {
        #[serde(rename = "move")]
        mv: Move,
    },
    Pause {},
    Resume {},
    Resign {},
    Undo {},
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Command {
    pub v: V1,
    pub match_id: Id,
    pub expected_rev: u64,
    pub request_id: Id,
    #[serde(flatten)]
    pub action: Action,
}
/// Negotiation contract for the next Host revision. Keep these wire types
/// separate from the executable legacy Action enum until team B implements
/// the durable offer/answer transitions; do not silently accept a no-op.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub enum DrawAction {
    OfferDraw {},
    AnswerDraw { accept: bool },
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DrawCommand {
    pub v: V1,
    pub match_id: Id,
    pub expected_rev: u64,
    pub request_id: Id,
    #[serde(flatten)]
    pub action: DrawAction,
}
/// Decode both the existing commands and negotiated-draw extension without
/// changing the existing Host::submit(Command) API. Team B wires Draw into Host.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum WireCommand {
    Game(Command),
    Draw(DrawCommand),
}
/// Durable offer metadata for the Host's match state. No new field is
/// emitted into the strict legacy Snapshot until Host implements it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DrawOffer {
    pub offered_by: Side,
    pub offer_rev: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub enum Query {
    GetState { match_id: Id },
    History { match_id: Id },
    Subscribe { match_id: Id, after_rev: u64 },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Receipt {
    pub ok: bool,
    pub request_id: Id,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub applied_rev: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<ErrorCode>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "value", rename_all = "snake_case")]
pub enum Score {
    Cp(i32),
    Mate(i32),
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Limits {
    pub time_ms: NonZeroU64,
    pub nodes: NonZeroU64,
    pub threads: NonZeroU16,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub enum EngineRequest {
    Search {
        search_id: Id,
        match_id: Id,
        rev: u64,
        state: Box<Snapshot>,
        limits: Limits,
        model: Id,
    },
    Cancel {
        search_id: Id,
    },
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub enum EngineEvent {
    Best {
        search_id: Id,
        match_id: Id,
        rev: u64,
        #[serde(rename = "move")]
        mv: Option<Move>,
        #[serde(skip_serializing_if = "Option::is_none")]
        reason: Option<String>,
        score: Score,
        pv: Vec<Move>,
        depth: u32,
        nodes: u64,
        elapsed_ms: u64,
        model: Id,
    },
    Info {
        search_id: Id,
        match_id: Id,
        rev: u64,
        score: Score,
        pv: Vec<Move>,
        depth: u32,
        nodes: u64,
        elapsed_ms: u64,
        model: Id,
    },
    Cancelled {
        search_id: Id,
    },
}
impl EngineEvent {
    /// Match a reply to the exact immutable search request still active at the
    /// consumer. This also binds the model, not just the revision and search ID.
    /// Cancellation is represented by `None` immediately, before the engine
    /// acknowledges it. Cancelled events cannot be interpreted as info or best.
    pub fn matches_active_search(
        &self,
        current: &Snapshot,
        active: Option<&EngineRequest>,
    ) -> bool {
        let Some(EngineRequest::Search {
            search_id,
            match_id,
            rev,
            state,
            model,
            ..
        }) = active
        else {
            return false;
        };
        if current.status != Status::Active
            || active.is_none_or(|r| r.validate().is_err())
            || state.as_ref() != current
        {
            return false;
        }
        match self {
            Self::Best {
                search_id: sid,
                match_id: mid,
                rev: r,
                model: m,
                ..
            }
            | Self::Info {
                search_id: sid,
                match_id: mid,
                rev: r,
                model: m,
                ..
            } => sid == search_id && mid == match_id && r == rev && m == model,
            Self::Cancelled { .. } => false,
        }
    }

    /// Only one candidate from the exact active request. The caller consumes
    /// that request before submitting and Host performs the final rev, seat
    /// and Rules check. A supplied PV must start with the candidate.
    pub fn candidate_for(
        &self,
        current: &Snapshot,
        active: Option<&EngineRequest>,
    ) -> Option<Move> {
        if !self.matches_active_search(current, active) {
            return None;
        }
        let EngineRequest::Search { search_id, .. } = active? else {
            return None;
        };
        let mv = self.candidate(current, search_id)?;
        match self {
            Self::Best { pv, .. } if pv.first().is_none_or(|first| *first == mv) => Some(mv),
            _ => None,
        }
    }

    /// Filter late results before the host rechecks legality and commits atomically.
    pub fn candidate(&self, s: &Snapshot, active: &Id) -> Option<Move> {
        match self {
            Self::Best {
                search_id,
                match_id,
                rev,
                mv: Some(m),
                reason: None,
                ..
            } if s.status == Status::Active
                && search_id == active
                && match_id == &s.match_id
                && *rev == s.rev
                && s.legal.contains(m) =>
            {
                Some(*m)
            }
            _ => None,
        }
    }
}

impl EngineRequest {
    pub fn validate(&self) -> Result<(), &'static str> {
        if let Self::Search {
            match_id,
            rev,
            state,
            ..
        } = self
        {
            state.validate()?;
            if *match_id != state.match_id || *rev != state.rev || state.status != Status::Active {
                return Err("inactive or mismatched search snapshot");
            }
        }
        Ok(())
    }
}
impl Receipt {
    pub fn validate(&self) -> Result<(), &'static str> {
        match (self.ok, self.applied_rev, self.error) {
            (true, Some(_), None) | (false, None, Some(_)) => Ok(()),
            _ => Err("invalid receipt"),
        }
    }
}
