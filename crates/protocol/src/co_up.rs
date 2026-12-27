//! Cờ úp v2 is a separate, viewer-filtered wire projection. It must never be
//! substituted for v1 Board/Snapshot, or for the Host's private journal.
use crate::{EndReason, Id, Move, Side, Status, Winner};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "u8", into = "u8")]
pub struct V2;
impl TryFrom<u8> for V2 {
    type Error = &'static str;
    fn try_from(v: u8) -> Result<Self, Self::Error> {
        if v == 2 {
            Ok(Self)
        } else {
            Err("unsupported co-up snapshot version")
        }
    }
}
impl From<V2> for u8 {
    fn from(_: V2) -> Self {
        2
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Viewer {
    Red,
    Black,
    Public,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CoUpRuleset {
    #[serde(rename = "co-up-v1")]
    CoUpV1,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "Vec<i8>")]
pub struct CoUpBoard(Vec<i8>);
impl TryFrom<Vec<i8>> for CoUpBoard {
    type Error = &'static str;
    fn try_from(cells: Vec<i8>) -> Result<Self, Self::Error> {
        if cells.len() != 90 || cells.iter().any(|v| !(-8..=8).contains(v)) {
            return Err("co-up board requires 90 codes in -8..8");
        }
        Ok(Self(cells))
    }
}
impl CoUpBoard {
    pub fn cells(&self) -> &[i8] {
        &self.0
    }
    /// Visible initial arrangement, not the private assignment of pieces.
    pub fn initial() -> Self {
        let mut cells = vec![0; 90];
        for col in 0..9 {
            cells[col] = if col == 4 { -1 } else { -8 };
            cells[81 + col] = if col == 4 { 1 } else { 8 };
        }
        for col in [1, 7] {
            cells[18 + col] = -8;
            cells[63 + col] = 8;
        }
        for col in [0, 2, 4, 6, 8] {
            cells[27 + col] = -8;
            cells[54 + col] = 8;
        }
        Self(cells)
    }
}

/// Missing piece means the selected viewer cannot know the captured identity.
/// A face-up capture is always public; it always carries its signed code.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CoUpCapture {
    pub was_dark: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub piece: Option<i8>,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CoUpPly {
    #[serde(rename = "move")]
    pub mv: Move,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub revealed: Option<i8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub captured: Option<CoUpCapture>,
}

/// Viewer's uncertainty, never the private bag: advisor, elephant, horse,
/// rook, cannon, soldier. Unknown captured pieces remain in this viewer's
/// uncertainty set.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Unseen {
    pub red: [u8; 6],
    pub black: [u8; 6],
}
impl Unseen {
    pub const INITIAL: Self = Self {
        red: [2, 2, 2, 2, 2, 5],
        black: [2, 2, 2, 2, 2, 5],
    };

    fn resolve(&mut self, piece: i8) -> Result<(), &'static str> {
        let code = piece.unsigned_abs();
        if !(2..=7).contains(&code) {
            return Err("invalid disclosed hidden piece");
        }
        let side = if piece > 0 {
            &mut self.red
        } else {
            &mut self.black
        };
        let count = &mut side[usize::from(code - 2)];
        *count = count
            .checked_sub(1)
            .ok_or("piece identities exceed original inventory")?;
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CoUpSnapshot {
    pub v: V2,
    pub viewer: Viewer,
    pub ruleset: CoUpRuleset,
    pub match_id: Id,
    pub rev: u64,
    pub ply: u32,
    pub status: Status,
    pub turn: Side,
    pub board: CoUpBoard,
    pub plies: Vec<CoUpPly>,
    pub legal: Vec<Move>,
    pub check: bool,
    pub unseen: Unseen,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub winner: Option<Winner>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<EndReason>,
}

/// Current branch projected for the same resolved viewer. The journal is
/// never a wire response; this history contains no full private events.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CoUpHistory {
    pub v: V2,
    pub viewer: Viewer,
    pub ruleset: CoUpRuleset,
    pub match_id: Id,
    pub rev: u64,
    pub status: Status,
    pub plies: Vec<CoUpPly>,
}

impl CoUpHistory {
    pub fn validate(&self) -> Result<(), &'static str> {
        if self.rev < self.plies.len() as u64 {
            return Err("co-up history rev mismatch");
        }
        replay(&self.plies, self.viewer, self.status == Status::Finished)?;
        Ok(())
    }

    pub fn decode(bytes: &[u8]) -> serde_json::Result<Self> {
        let history: Self = serde_json::from_slice(bytes)?;
        history.validate().map_err(serde::de::Error::custom)?;
        Ok(history)
    }
}

/// The caller is Host, which has authenticated the requester and resolved the
/// viewer. This metadata contains no private piece assignments.
#[derive(Debug, Clone)]
pub struct CoUpViewMeta {
    pub match_id: Id,
    pub rev: u64,
    pub status: Status,
    pub legal: Vec<Move>,
    pub check: bool,
    pub winner: Option<Winner>,
    pub reason: Option<EndReason>,
}

/// A perspective request is NOT authorization. Host decides the effective
/// Viewer using the authenticated principal. Legacy Query stays unchanged.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub enum CoUpQuery {
    View {
        match_id: Id,
        #[serde(skip_serializing_if = "Option::is_none")]
        viewer: Option<Viewer>,
    },
    ViewHistory {
        match_id: Id,
        #[serde(skip_serializing_if = "Option::is_none")]
        viewer: Option<Viewer>,
    },
    ViewSubscribe {
        match_id: Id,
        after_rev: u64,
        #[serde(skip_serializing_if = "Option::is_none")]
        viewer: Option<Viewer>,
    },
}

fn side_for_ply(n: usize) -> Side {
    if n.is_multiple_of(2) {
        Side::Red
    } else {
        Side::Black
    }
}
fn sign_for(side: Side) -> i8 {
    if side == Side::Red {
        1
    } else {
        -1
    }
}
fn entitled(viewer: Viewer, mover: Side, finished: bool) -> bool {
    finished
        || matches!(
            (viewer, mover),
            (Viewer::Red, Side::Red) | (Viewer::Black, Side::Black)
        )
}

/// Structural replay only: B owns legal move generation, check, end rules and
/// sampling. Hidden source never carries an identity before this recorded ply.
fn replay(
    plies: &[CoUpPly],
    viewer: Viewer,
    finished: bool,
) -> Result<(CoUpBoard, Unseen), &'static str> {
    let mut board = CoUpBoard::initial();
    let mut unseen = Unseen::INITIAL;
    let mut unknown_captured = [0usize; 2];
    for (index, ply) in plies.iter().enumerate() {
        let mover = side_for_ply(index);
        let sign = sign_for(mover);
        let from = ply.mv.from().index();
        let to = ply.mv.to().index();
        let source = board.0[from];
        let target = board.0[to];
        if source.signum() != sign || target.signum() == sign || target.unsigned_abs() == 1 {
            return Err("co-up replay source/target mismatch");
        }
        let next = if source.unsigned_abs() == 8 {
            let revealed = ply.revealed.ok_or("dark mover must reveal")?;
            if revealed.signum() != sign {
                return Err("wrong reveal side");
            }
            unseen.resolve(revealed)?;
            revealed
        } else {
            if ply.revealed.is_some() {
                return Err("face-up mover cannot reveal twice");
            }
            source
        };
        match (target, ply.captured) {
            (0, None) => {}
            (0, Some(_)) | (_, None) => return Err("capture/board mismatch"),
            (v, Some(capture)) if v.unsigned_abs() == 8 => {
                if !capture.was_dark {
                    return Err("hidden capture must be marked dark");
                }
                if entitled(viewer, mover, finished) {
                    let piece = capture
                        .piece
                        .ok_or("entitled viewer missing captured identity")?;
                    if piece.signum() != -sign {
                        return Err("wrong captured side");
                    }
                    unseen.resolve(piece)?;
                } else {
                    if capture.piece.is_some() {
                        return Err("private captured identity disclosed");
                    }
                    unknown_captured[usize::from(sign > 0)] += 1;
                }
            }
            (v, Some(capture)) => {
                if capture.was_dark || capture.piece != Some(v) {
                    return Err("face-up capture mismatch");
                }
            }
        }
        board.0[from] = 0;
        board.0[to] = next;
    }
    for (idx, sign, counts) in [(0usize, 1i8, unseen.red), (1, -1, unseen.black)] {
        let hidden = board.0.iter().filter(|&&v| v == 8 * sign).count();
        if counts.into_iter().map(usize::from).sum::<usize>() != hidden + unknown_captured[idx] {
            return Err("unseen inventory mismatch");
        }
    }
    Ok((board, unseen))
}

impl CoUpSnapshot {
    pub fn decode(bytes: &[u8]) -> serde_json::Result<Self> {
        let snapshot: Self = serde_json::from_slice(bytes)?;
        snapshot.validate().map_err(serde::de::Error::custom)?;
        Ok(snapshot)
    }

    /// Validate canonical redaction, material conservation and deterministic
    /// replay. Does not claim that a move or reported check is legal.
    pub fn validate(&self) -> Result<(), &'static str> {
        if self.plies.len() != self.ply as usize
            || self.rev < u64::from(self.ply)
            || self.turn != side_for_ply(self.plies.len())
        {
            return Err("co-up ply/rev/turn mismatch");
        }
        let finished = self.status == Status::Finished;
        if finished != self.winner.is_some() || finished != self.reason.is_some() {
            return Err("co-up result/status mismatch");
        }
        if self.status != Status::Active && !self.legal.is_empty() {
            return Err("inactive co-up match has legal moves");
        }
        if self.status == Status::Active && self.legal.is_empty() {
            return Err("active co-up match needs legal moves");
        }
        if let Some(reason) = self.reason {
            match reason {
                EndReason::Repetition | EndReason::NoCapture | EndReason::NoWinningChance
                    if self.winner == Some(Winner::Draw) => {}
                EndReason::Checkmate
                | EndReason::NoMoves
                | EndReason::PerpetualCheck
                | EndReason::Timeout
                | EndReason::Resign
                    if matches!(self.winner, Some(Winner::Red | Winner::Black)) => {}
                _ => return Err("unsupported co-up reason or winner"),
            }
            if reason == EndReason::NoWinningChance
                && self.board.0.iter().any(|v| v.unsigned_abs() > 1)
            {
                return Err("co-up no_winning_chance requires two generals only");
            }
        }
        let (board, unseen) = replay(&self.plies, self.viewer, finished)?;
        if self.board != board || self.unseen != unseen {
            return Err("co-up replay or viewer inventory does not match snapshot");
        }
        let sign = sign_for(self.turn);
        let mut seen = HashSet::new();
        for &m in &self.legal {
            if !seen.insert(m)
                || self.board.0[m.from().index()].signum() != sign
                || self.board.0[m.to().index()].signum() == sign
                || self.board.0[m.to().index()].unsigned_abs() == 1
            {
                return Err("co-up legal move structure mismatch");
            }
        }
        Ok(())
    }

    /// Derive history only from a validated, already-filtered snapshot.
    /// Never use Host's private journal as the history wire response.
    pub fn history_view(&self) -> Result<CoUpHistory, &'static str> {
        self.validate()?;
        Ok(CoUpHistory {
            v: self.v,
            viewer: self.viewer,
            ruleset: self.ruleset,
            match_id: self.match_id.clone(),
            rev: self.rev,
            status: self.status,
            plies: self.plies.clone(),
        })
    }

    /// Host-only projection. `truth` is the recorded played sequence with all
    /// resolved captures, not a secret mapping for still-covered pieces.
    /// Redact BEFORE serializing anywhere outside Host; a viewer value supplied
    /// by an unauthenticated client must never be passed here as authority.
    pub fn project(
        meta: CoUpViewMeta,
        viewer: Viewer,
        truth: &[CoUpPly],
    ) -> Result<Self, &'static str> {
        // Validate the actual recorded set of resolved identities, independent
        // of the view; do not accept an already-redacted source as truth.
        replay(truth, Viewer::Public, true)?;
        let finished = meta.status == Status::Finished;
        let plies = truth
            .iter()
            .enumerate()
            .map(|(index, record)| {
                let mut ply = *record;
                if let Some(capture) = ply.captured.as_mut() {
                    if capture.was_dark && !entitled(viewer, side_for_ply(index), finished) {
                        capture.piece = None;
                    }
                }
                ply
            })
            .collect::<Vec<_>>();
        let (board, unseen) = replay(&plies, viewer, finished)?;
        let ply = u32::try_from(plies.len()).map_err(|_| "co-up ply overflow")?;
        let snapshot = Self {
            v: V2,
            viewer,
            ruleset: CoUpRuleset::CoUpV1,
            match_id: meta.match_id,
            rev: meta.rev,
            ply,
            status: meta.status,
            turn: side_for_ply(plies.len()),
            board,
            plies,
            legal: meta.legal,
            check: meta.check,
            unseen,
            winner: meta.winner,
            reason: meta.reason,
        };
        snapshot.validate()?;
        Ok(snapshot)
    }
}
