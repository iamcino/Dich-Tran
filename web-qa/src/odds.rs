//! Local setup editor. This is not a match; it cannot issue moves or create
//! a revision. Native Host independently validates the submitted Start.
use dt_protocol::{Board, Move, Square};
use dt_render::{BoardGeometry, BoardPainter, BoardView, Canvas, MaterialResponse, han_font};
use dt_rules::{Color, Move as RuleMove, Position};

pub struct Odds {
    pub kind: u32,
    giver: i8,
    pub cells: [i8; 90],
    removed: Vec<u8>,
    moves: Vec<RuleMove>,
}
impl Odds {
    fn new(kind: u32, giver: u32) -> Option<Self> {
        if !(1..=2).contains(&kind) || giver > 1 {
            return None;
        }
        Some(Self {
            kind,
            giver: if giver == 0 { 1 } else { -1 },
            cells: *Position::initial().board(),
            removed: vec![],
            moves: vec![],
        })
    }
    fn legal(&self) -> Vec<RuleMove> {
        if self.kind != 2 || self.moves.len() >= 3 {
            return vec![];
        }
        let Ok(pos) = Position::from_board(self.cells, Color::Red) else {
            return vec![];
        };
        let mut legal = pos.legal_moves();
        legal.retain(|m| {
            self.cells[usize::from(m.to())] == 0
                && m.to() / 9 >= 5
                && !self.moves.iter().any(|old| old.to() == m.from())
        });
        legal
    }
    fn choose(&mut self, sq: u8, selected: &mut Option<u8>) -> u32 {
        if sq >= 90 {
            return 0;
        }
        if self.kind == 1 {
            if let Some(i) = self.removed.iter().position(|&v| v == sq) {
                self.cells[sq as usize] = Position::initial().board()[sq as usize];
                self.removed.remove(i);
                return 2;
            }
            let cell = self.cells[sq as usize];
            if cell.signum() != self.giver || cell.unsigned_abs() == 1 {
                return 0;
            }
            self.cells[sq as usize] = 0;
            self.removed.push(sq);
            return 2;
        }
        let legal = self.legal();
        if *selected == Some(sq) {
            *selected = None;
            return 1;
        }
        if let Some(from) = *selected
            && let Some(m) = legal
                .iter()
                .find(|m| m.from() == from && m.to() == sq)
                .copied()
        {
            let mut next = self.moves.clone();
            next.push(m);
            if next.len() >= 2 && Position::with_move_odds(&next).is_err() {
                return 0;
            }
            self.cells[sq as usize] = self.cells[from as usize];
            self.cells[from as usize] = 0;
            self.moves.push(m);
            *selected = None;
            return 2;
        }
        if legal.iter().any(|m| m.from() == sq) {
            *selected = Some(sq);
            return 1;
        }
        0
    }
    fn count(&self) -> usize {
        if self.kind == 1 {
            self.removed.len()
        } else {
            self.moves.len()
        }
    }
    fn entry(&self, i: usize) -> u32 {
        if self.kind == 1 {
            self.removed.get(i).map_or(0xffff, |&v| v as u32)
        } else {
            self.moves
                .get(i)
                .map_or(0xffff, |m| u32::from(m.from()) * 128 + u32::from(m.to()))
        }
    }
    pub fn paint(
        &self,
        c: &mut Canvas,
        geo: BoardGeometry,
        painter: &mut BoardPainter,
        selected: Option<Square>,
        focus: Option<Square>,
    ) {
        let board = Board::try_from(self.cells.to_vec()).expect("editor uses real cells");
        let legal = self
            .legal()
            .into_iter()
            .map(super::wire)
            .collect::<Vec<Move>>();
        painter.paint(
            c,
            geo,
            han_font(),
            &BoardView {
                board: &board,
                legal: &legal,
                selected,
                focus,
                last_move: None,
                drag: None,
                animation: None,
                drag_lift: 0.,
                selected_response: if selected.is_some() {
                    MaterialResponse::selected()
                } else {
                    MaterialResponse::default()
                },
                pressed_response: None,
                checked: None,
            },
        );
    }
}
#[unsafe(no_mangle)]
pub extern "C" fn dt_setup_begin(kind: u32, giver: u32) -> u32 {
    let Some(odds) = Odds::new(kind, giver) else {
        return 0;
    };
    super::GAME.with_borrow_mut(|g| {
        g.setup = Some(odds);
        g.selected = None;
        g.motion_ms = None;
    });
    1
}
#[unsafe(no_mangle)]
pub extern "C" fn dt_setup_clear() {
    super::GAME.with_borrow_mut(|g| {
        g.setup = None;
        g.selected = None;
        g.motion_ms = None;
    });
}
#[unsafe(no_mangle)]
pub extern "C" fn dt_setup_choose(sq: u32) -> u32 {
    if sq >= 90 {
        return 0;
    }
    super::GAME.with_borrow_mut(|g| {
        if let Some(setup) = g.setup.as_mut() {
            setup.choose(sq as u8, &mut g.selected)
        } else {
            0
        }
    })
}
#[unsafe(no_mangle)]
pub extern "C" fn dt_setup_count() -> u32 {
    super::GAME.with_borrow(|g| g.setup.as_ref().map_or(0, |s| s.count() as u32))
}
#[unsafe(no_mangle)]
pub extern "C" fn dt_setup_entry(i: u32) -> u32 {
    super::GAME.with_borrow(|g| g.setup.as_ref().map_or(0xffff, |s| s.entry(i as usize)))
}
