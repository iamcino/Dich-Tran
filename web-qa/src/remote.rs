//! Renderer-only boundary for full Web backed by the real native Host.
//! The browser cannot update this state from a move request; it renders only
//! a validated receipt's authoritative snapshot, including the authenticated Co-up view.
use dt_protocol::{
    Board, Move, Side, Snapshot, Square, Status, Winner,
    co_up::{CoUpBoard, CoUpSnapshot, Viewer},
};
use dt_render::{BoardGeometry, BoardPainter, BoardView, Canvas, CoUpFlip, MaterialResponse};
use std::cell::RefCell;

pub struct PaintState {
    pub selected: Option<Square>,
    pub focus: Option<Square>,
    pub review: Option<usize>,
    pub motion_ms: Option<f32>,
}
pub enum Remote {
    Ordinary(Snapshot),
    CoUp(CoUpSnapshot),
}
impl Remote {
    pub fn decode(bytes: &[u8], viewer: Viewer) -> Option<Self> {
        if viewer == Viewer::Public
            && let Ok(s) = Snapshot::decode(bytes)
        {
            return Some(Self::Ordinary(s));
        }
        CoUpSnapshot::decode(bytes)
            .ok()
            .filter(|s| s.viewer == viewer)
            .map(Self::CoUp)
    }
    pub fn cells(&self) -> &[i8] {
        match self {
            Self::Ordinary(s) => s.board.cells(),
            Self::CoUp(s) => s.board.cells(),
        }
    }
    pub fn legal(&self) -> &[Move] {
        match self {
            Self::Ordinary(s) => &s.legal,
            Self::CoUp(s) => &s.legal,
        }
    }
    pub fn status(&self) -> Status {
        match self {
            Self::Ordinary(s) => s.status,
            Self::CoUp(s) => s.status,
        }
    }
    pub fn turn(&self) -> Side {
        match self {
            Self::Ordinary(s) => s.turn,
            Self::CoUp(s) => s.turn,
        }
    }
    pub fn winner(&self) -> Option<Winner> {
        match self {
            Self::Ordinary(s) => s.winner,
            Self::CoUp(s) => s.winner,
        }
    }
    pub fn ply(&self) -> u32 {
        match self {
            Self::Ordinary(s) => s.ply,
            Self::CoUp(s) => s.ply,
        }
    }
    fn rev(&self) -> u64 {
        match self {
            Self::Ordinary(s) => s.rev,
            Self::CoUp(s) => s.rev,
        }
    }
    pub fn check(&self) -> bool {
        match self {
            Self::Ordinary(s) => s.check,
            Self::CoUp(s) => s.check,
        }
    }
    pub fn history_at(&self, index: usize) -> Option<Move> {
        match self {
            Self::Ordinary(s) => s.history.get(index).copied(),
            Self::CoUp(s) => s.plies.get(index).map(|p| p.mv),
        }
    }
    /// Replay only the already-validated public journal. For covered pieces
    /// a face first appears at the committed reveal ply, never before it.
    pub fn cells_at(&self, review: Option<usize>) -> Vec<i8> {
        let Some(n) = review else {
            return self.cells().to_vec();
        };
        match self {
            Self::Ordinary(s) => {
                let mut cells = s
                    .initial_board
                    .as_ref()
                    .map(|b| b.cells().to_vec())
                    .unwrap_or_else(|| dt_rules::Position::initial().board().to_vec());
                for mv in s.history.iter().take(n) {
                    let (a, b) = (mv.from().index(), mv.to().index());
                    cells[b] = cells[a];
                    cells[a] = 0;
                }
                cells
            }
            Self::CoUp(s) => {
                let mut cells = CoUpBoard::initial().cells().to_vec();
                for p in s.plies.iter().take(n) {
                    let (a, b) = (p.mv.from().index(), p.mv.to().index());
                    cells[b] = p.revealed.unwrap_or(cells[a]);
                    cells[a] = 0;
                }
                cells
            }
        }
    }
    fn captures(&self, review: Option<usize>) -> [Vec<i8>; 2] {
        let mut trays = [vec![], vec![]];
        match self {
            Self::Ordinary(s) => {
                let mut cells = s
                    .initial_board
                    .as_ref()
                    .map(|b| b.cells().to_vec())
                    .unwrap_or_else(|| dt_rules::Position::initial().board().to_vec());
                for m in s.history.iter().take(review.unwrap_or(s.history.len())) {
                    let (a, b) = (m.from().index(), m.to().index());
                    if cells[b] != 0 && cells[a] != 0 {
                        trays[usize::from(cells[a] < 0)].push(cells[b]);
                    }
                    cells[b] = cells[a];
                    cells[a] = 0;
                }
            }
            Self::CoUp(s) => {
                for (i, p) in s
                    .plies
                    .iter()
                    .take(review.unwrap_or(s.plies.len()))
                    .enumerate()
                {
                    if let Some(c) = p.captured {
                        let covered = if i % 2 == 0 { -8 } else { 8 };
                        trays[i % 2].push(if c.was_dark {
                            covered
                        } else {
                            c.piece.unwrap_or(covered)
                        });
                    }
                }
            }
        }
        trays
    }
    pub fn paint(
        &self,
        c: &mut Canvas,
        geo: BoardGeometry,
        painter: &mut BoardPainter,
        state: PaintState,
    ) {
        let PaintState {
            selected,
            focus,
            review,
            motion_ms,
        } = state;
        let last_move = review
            .unwrap_or(self.ply() as usize)
            .checked_sub(1)
            .and_then(|i| self.history_at(i));
        let cells = self.cells_at(review);
        let selected = if review.is_some() { None } else { selected };
        let legal = if review.is_some() {
            &[][..]
        } else {
            self.legal()
        };
        let animation = if review.is_none() {
            motion_ms.and_then(|ms| {
                let mv = last_move?;
                let from = geo.point(mv.from());
                let to = geo.point(mv.to());
                let (lift, travel, settle, height) = painter.materials().piece.motion();
                let (lift, travel, settle) = (lift as f32, travel as f32, settle as f32);
                let smooth = |x: f32| {
                    let t = x.clamp(0., 1.);
                    t * t * (3. - 2. * t)
                };
                let (u, h) = if ms < lift {
                    (0., height * smooth(ms / lift))
                } else if ms < lift + travel {
                    (smooth((ms - lift) / travel), height)
                } else {
                    (1., height * (1. - smooth((ms - lift - travel) / settle)))
                };
                Some((
                    mv.to(),
                    [
                        from[0] + (to[0] - from[0]) * u,
                        from[1] + (to[1] - from[1]) * u,
                    ],
                    h,
                ))
            })
        } else {
            None
        };
        let flip = if review.is_none() {
            if let Self::CoUp(state) = self {
                motion_ms.and_then(|ms| {
                    let (lift, travel, settle, _) = painter.materials().piece.motion();
                    CoUpFlip::from_committed_ply(
                        state.plies.last()?,
                        ((ms - lift as f32 - travel as f32) / settle as f32).clamp(0., 1.),
                    )
                })
            } else {
                None
            }
        } else {
            None
        };
        let checked = (review.is_none() && self.check())
            .then(|| {
                self.cells()
                    .iter()
                    .position(|&v| v == if self.turn() == Side::Red { 1 } else { -1 })
            })
            .flatten()
            .and_then(|i| Square::from_index(i as u8));
        macro_rules! view {
            ($board:expr) => {
                BoardView {
                    board: $board,
                    legal,
                    selected,
                    focus,
                    last_move,
                    drag: None,
                    animation,
                    drag_lift: 0.,
                    selected_response: if selected.is_some() {
                        MaterialResponse::selected()
                    } else {
                        MaterialResponse::default()
                    },
                    pressed_response: None,
                    checked,
                }
            };
        }
        match self {
            Self::Ordinary(_) => {
                if let Ok(board) = Board::try_from(cells) {
                    painter.paint_frame(c, geo, &view!(&board));
                }
            }
            Self::CoUp(_) => {
                if let Ok(board) = CoUpBoard::try_from(cells) {
                    painter.paint_co_up_frame(c, geo, &view!(&board), flip);
                }
            }
        }
    }
}
thread_local! {static INPUT:RefCell<Vec<u8>>=const{RefCell::new(Vec::new())};}
pub fn read_input<T>(f: impl FnOnce(&[u8]) -> T) -> T {
    INPUT.with_borrow(|input| f(input))
}
/// Allocate one bounded input buffer. JS copies UTF-8 JSON here and commits it.
/// No arbitrary pointer from JS is dereferenced.
#[unsafe(no_mangle)]
pub extern "C" fn dt_remote_input(len: u32) -> *mut u8 {
    if len == 0 || len > 2 * 1024 * 1024 {
        return std::ptr::null_mut();
    }
    INPUT.with_borrow_mut(|input| {
        input.resize(len as usize, 0);
        input.as_mut_ptr()
    })
}
#[unsafe(no_mangle)]
pub extern "C" fn dt_remote_commit() -> u32 {
    dt_remote_commit_viewer(0)
}

/// Only a matching projection is accepted. Authorization remains in Host.
#[unsafe(no_mangle)]
pub extern "C" fn dt_remote_commit_viewer(viewer: u32) -> u32 {
    let viewer = match viewer {
        0 => Viewer::Public,
        1 => Viewer::Red,
        2 => Viewer::Black,
        _ => return 0,
    };
    let Some(remote) = INPUT.with_borrow(|input| Remote::decode(input, viewer)) else {
        return 0;
    };
    super::GAME.with_borrow_mut(|g| {
        // Revisions are not invented by the browser. Re-render is read-only.
        g.selected = None;
        g.motion_ms = None;
        g.review = None;
        g.captures = remote.captures(None);
        g.remote = Some(remote);
        g.study = None;
    });
    1
}
#[unsafe(no_mangle)]
pub extern "C" fn dt_remote_rev() -> u64 {
    super::GAME.with_borrow(|g| g.remote.as_ref().map_or(0, Remote::rev))
}
/// Merely choose a source/target as an intent; do not make a move locally.
/// Return 0 rejected, 1 selection changed, 2 legal intent.
#[unsafe(no_mangle)]
pub extern "C" fn dt_remote_choose(sq: u32) -> u32 {
    if sq >= 90 {
        return 0;
    }
    super::GAME.with_borrow_mut(|g| {
        let Some(s) = g.remote.as_ref() else { return 0 };
        if g.study.is_some()
            || g.setup.is_some()
            || g.review.is_some()
            || s.status() != Status::Active
        {
            return 0;
        }
        if g.selected == Some(sq as u8) {
            g.selected = None;
            return 1;
        }
        if g.selected.is_some_and(|from| {
            s.legal()
                .iter()
                .any(|m| m.from().index() == from as usize && m.to().index() == sq as usize)
        }) {
            return 2;
        }
        if s.legal().iter().any(|m| m.from().index() == sq as usize) {
            g.selected = Some(sq as u8);
            return 1;
        }
        0
    })
}

/// Historical view is local presentation only; it cannot change the Host revision.
#[unsafe(no_mangle)]
pub extern "C" fn dt_remote_review(ply: i32) -> u32 {
    super::GAME.with_borrow_mut(|g| {
        let Some(r) = g.remote.as_ref() else { return 0 };
        if g.study.is_some() || ply < -1 || (ply >= 0 && ply as u32 > r.ply()) {
            return 0;
        }
        g.review = if ply < 0 { None } else { Some(ply as usize) };
        g.selected = None;
        g.motion_ms = None;
        g.captures = r.captures(g.review);
        1
    })
}
