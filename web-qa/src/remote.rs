//! Renderer-only boundary for full Web backed by the real native Host.
//! The browser cannot update this state from a move request; it renders only
//! a validated receipt's authoritative snapshot, including the public Co-up view.
use dt_protocol::{
    Move, Side, Snapshot, Square, Status, Winner,
    co_up::{CoUpSnapshot, Viewer},
};
use dt_render::{BoardGeometry, BoardPainter, BoardView, Canvas, MaterialResponse, han_font};
use std::cell::RefCell;

pub enum Remote {
    Ordinary(Snapshot),
    CoUp(CoUpSnapshot),
}
impl Remote {
    pub fn decode(bytes: &[u8]) -> Option<Self> {
        if let Ok(s) = Snapshot::decode(bytes) {
            return Some(Self::Ordinary(s));
        }
        CoUpSnapshot::decode(bytes)
            .ok()
            .filter(|s| s.viewer == Viewer::Public)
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
    fn captures(&self) -> [Vec<i8>; 2] {
        let mut trays = [vec![], vec![]];
        match self {
            Self::Ordinary(s) => {
                let mut cells = s
                    .initial_board
                    .as_ref()
                    .map(|b| b.cells().to_vec())
                    .unwrap_or_else(|| dt_rules::Position::initial().board().to_vec());
                for m in &s.history {
                    let (a, b) = (m.from().index(), m.to().index());
                    if cells[b] != 0 && cells[a] != 0 {
                        trays[usize::from(cells[a] < 0)].push(cells[b]);
                    }
                    cells[b] = cells[a];
                    cells[a] = 0;
                }
            }
            Self::CoUp(s) => {
                for (i, p) in s.plies.iter().enumerate() {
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
        selected: Option<Square>,
        focus: Option<Square>,
    ) {
        let last_move = self
            .ply()
            .checked_sub(1)
            .and_then(|i| self.history_at(i as usize));
        let checked = self
            .check()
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
                    legal: self.legal(),
                    selected,
                    focus,
                    last_move,
                    drag: None,
                    animation: None,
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
            Self::Ordinary(s) => painter.paint(c, geo, han_font(), &view!(&s.board)),
            Self::CoUp(s) => painter.paint_co_up(c, geo, &view!(&s.board), None),
        }
    }
}
thread_local! {static INPUT:RefCell<Vec<u8>>=const{RefCell::new(Vec::new())};}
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
    let Some(remote) = INPUT.with_borrow(|input| Remote::decode(input)) else {
        return 0;
    };
    super::GAME.with_borrow_mut(|g| {
        // Revisions are not invented by the browser. Re-render is read-only.
        g.selected = None;
        g.motion_ms = None;
        g.captures = remote.captures();
        g.remote = Some(remote);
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
        if s.status() != Status::Active {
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
