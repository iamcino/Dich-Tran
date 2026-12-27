//! Cờ úp accessibility presentation, independent of the window and Host.
//! Accept only viewer projections; a covered piece has no identity in this layer.
use dt_protocol::{
    co_up::{CoUpBoard, CoUpSnapshot, Viewer},
    Id, Move, Side, Square, Status,
};
use dt_render::{BoardGeometry, Rect};

const PIECES: [&str; 9] = [
    "",
    "Tướng",
    "Sĩ",
    "Tượng",
    "Mã",
    "Xe",
    "Pháo",
    "Tốt",
    "Quân úp",
];

fn side_name(cell: i8) -> &'static str {
    if cell > 0 {
        "Đỏ"
    } else {
        "Đen"
    }
}

fn piece_name(cell: i8) -> &'static str {
    PIECES[usize::from(cell.unsigned_abs())]
}

/// Exactly the projected square name. The coordinate is canonical regardless
/// of which side is at the bottom. Validated CoUpBoard handles ±8 separately.
pub fn square_label(
    board: &CoUpBoard,
    square: Square,
    selected: bool,
    checked: bool,
    legal_target: bool,
) -> String {
    let cell = board.cells()[square.index()];
    let mut label = if cell == 0 {
        format!("Ô {square}, trống")
    } else {
        format!("{} {}, ô {square}", side_name(cell), piece_name(cell))
    };
    if selected {
        label.push_str(", đã chọn");
    }
    if checked {
        label.push_str(", đang bị chiếu");
    }
    if legal_target {
        label.push_str(", đích hợp lệ");
    }
    label
}

#[derive(Debug, Clone, PartialEq)]
pub struct SquareAccess {
    pub square: Square,
    pub label: String,
    pub bounds: Rect,
    pub focused: bool,
    pub enabled: bool,
}

struct BoardAccess<'a> {
    board: &'a CoUpBoard,
    geometry: BoardGeometry,
    selected: Option<Square>,
    focus: Option<Square>,
    checked: Option<Side>,
    legal: &'a [Move],
    enabled: bool,
}

impl BoardAccess<'_> {
    fn build(self) -> Vec<SquareAccess> {
        (0..90)
            .map(|ix| {
                let square = Square::from_index(ix).expect("90 board cells");
                let cell = self.board.cells()[square.index()];
                let [x, y] = self.geometry.point(square);
                let px = self.geometry.pitch() * self.geometry.scale_at([x, y]) * 0.48;
                let py = self.geometry.vertical_pitch() * 0.48;
                let checked = match self.checked {
                    Some(Side::Red) => cell == 1,
                    Some(Side::Black) => cell == -1,
                    None => false,
                };
                let legal_target = self.enabled
                    && self.selected.is_some_and(|from| {
                        self.legal
                            .iter()
                            .any(|m| m.from() == from && m.to() == square)
                    });
                SquareAccess {
                    square,
                    label: square_label(
                        self.board,
                        square,
                        self.selected == Some(square),
                        checked,
                        legal_target,
                    ),
                    bounds: Rect {
                        x: x - px,
                        y: y - py,
                        width: px * 2.,
                        height: py * 2.,
                    },
                    focused: self.focus == Some(square),
                    enabled: self.enabled,
                }
            })
            .collect()
    }
}

/// Build the live accessible squares from the same geometry and legal moves
/// as the renderer. No permission or legality is inferred from appearance.
pub fn live_squares(
    snapshot: &CoUpSnapshot,
    geometry: BoardGeometry,
    selected: Option<Square>,
    focus: Option<Square>,
    interaction_allowed: bool,
) -> Result<Vec<SquareAccess>, &'static str> {
    snapshot.validate()?;
    let enabled = interaction_allowed && snapshot.status == Status::Active;
    Ok(BoardAccess {
        board: &snapshot.board,
        geometry,
        selected: selected.filter(|_| enabled),
        focus,
        checked: snapshot.check.then_some(snapshot.turn),
        legal: &snapshot.legal,
        enabled,
    }
    .build())
}

/// A review/reconnect display can describe its projected board but cannot
/// submit a move or expose stale live targets.
pub fn read_only_squares(
    board: &CoUpBoard,
    geometry: BoardGeometry,
    focus: Option<Square>,
) -> Vec<SquareAccess> {
    BoardAccess {
        board,
        geometry,
        selected: None,
        focus,
        checked: None,
        legal: &[],
        enabled: false,
    }
    .build()
}

/// The desktop, not the wire payload, knows why a projection arrived.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Delivery {
    /// New window, reconnect, viewer change, or explicit baseline refresh.
    Baseline,
    /// Authenticated consecutive committed Host event.
    Live,
    /// A live update received while historical review is visible. Advance the
    /// live cursor silently; returning to live must not replay the cue.
    LiveWhileReviewing,
    /// Historical display. Never modifies the live announcement cursor.
    Review,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RevealCue {
    pub match_id: Id,
    pub viewer: Viewer,
    pub rev: u64,
    pub ply: u32,
    pub square: Square,
    /// The mover's public revealed code, never a captured hidden identity.
    pub revealed: i8,
    pub announcement: String,
}

impl RevealCue {
    /// Before playing delayed audio or starting an animation, confirm the
    /// currently displayed live projection is still this exact committed ply.
    pub fn matches_snapshot(&self, snapshot: &CoUpSnapshot) -> bool {
        self.match_id == snapshot.match_id
            && self.viewer == snapshot.viewer
            && self.rev == snapshot.rev
            && self.ply == snapshot.ply
            && snapshot.board.cells()[self.square.index()] == self.revealed
            && snapshot.plies.last().is_some_and(|ply| {
                ply.mv.to() == self.square && ply.revealed == Some(self.revealed)
            })
    }
}

/// Separate live announcement cursor. Feed *every* received live update, even
/// while a review panel is drawn (LiveWhileReviewing); historical review
/// snapshots use Review.
#[derive(Default)]
pub struct RevealAnnouncements {
    previous: Option<CoUpSnapshot>,
}

impl RevealAnnouncements {
    pub fn observe(
        &mut self,
        snapshot: &CoUpSnapshot,
        delivery: Delivery,
    ) -> Result<Option<RevealCue>, &'static str> {
        snapshot.validate()?;
        if delivery == Delivery::Review {
            return Ok(None);
        }
        let same_stream = self.previous.as_ref().is_some_and(|before| {
            before.match_id == snapshot.match_id && before.viewer == snapshot.viewer
        });
        if delivery == Delivery::Baseline {
            // A delayed reconnect response must not rewind an existing stream.
            if !same_stream
                || self
                    .previous
                    .as_ref()
                    .is_none_or(|before| snapshot.rev >= before.rev)
            {
                self.previous = Some(snapshot.clone());
            }
            return Ok(None);
        }
        if !same_stream {
            // First observation is a silent baseline. An already-established
            // match/viewer may change only through explicit Baseline delivery.
            if self.previous.is_none() {
                self.previous = Some(snapshot.clone());
            }
            return Ok(None);
        }
        let before = self.previous.as_ref().expect("same stream");
        if snapshot.rev <= before.rev {
            return Ok(None); // duplicate or delayed delivery; do not rewind
        }
        let cue = if delivery == Delivery::Live {
            consecutive_reveal(before, snapshot)
        } else {
            None
        };
        self.previous = Some(snapshot.clone());
        Ok(cue)
    }
}

fn consecutive_reveal(before: &CoUpSnapshot, after: &CoUpSnapshot) -> Option<RevealCue> {
    if before.status != Status::Active
        || before.rev.checked_add(1) != Some(after.rev)
        || before.ply.checked_add(1) != Some(after.ply)
    {
        return None;
    }
    // Previously known public moves/reveals must remain unchanged. At a
    // terminal event, prior unknown captures may legitimately become visible.
    if !before.plies.iter().zip(&after.plies).all(|(a, b)| {
        a.mv == b.mv
            && a.revealed == b.revealed
            && match (a.captured, b.captured) {
                (None, None) => true,
                (Some(a), Some(b)) => {
                    a.was_dark == b.was_dark
                        && (a.piece == b.piece
                            || (a.was_dark
                                && a.piece.is_none()
                                && after.status == Status::Finished))
                }
                _ => false,
            }
    }) {
        return None;
    }
    let ply = after.plies.last()?;
    let revealed = ply.revealed?;
    let source = before.board.cells()[ply.mv.from().index()];
    let square = ply.mv.to();
    if source.unsigned_abs() != 8
        || source.signum() != revealed.signum()
        || after.board.cells()[square.index()] != revealed
    {
        return None;
    }
    Some(RevealCue {
        match_id: after.match_id.clone(),
        viewer: after.viewer,
        rev: after.rev,
        ply: after.ply,
        square,
        revealed,
        announcement: format!(
            "Quân úp {} lật thành {} tại ô {square}",
            side_name(revealed),
            piece_name(revealed)
        ),
    })
}
