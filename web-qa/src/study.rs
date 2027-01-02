//! A study board is not a match snapshot. Validate the explicitly revealed
//! solution against its attempt and replay legal moves from the actual root.
use dt_protocol::{
    Board, Move, Side, Square,
    puzzle::{AttemptView, RuleTerms, StudyView},
};
use dt_render::{BoardGeometry, BoardPainter, BoardView, Canvas, MaterialResponse};
use dt_rules::{Color, Position, Terms, Winner};

// Translate already-authorized wire terms without loading the search engine.
// The local-search test checks this explicit exhaustive mapping against the
// engine catalog adapter, so an edition/policy change cannot silently diverge.
fn rules_terms(wire: RuleTerms) -> Option<Terms> {
    let terms = Terms {
        ruleset: match wire.ruleset {
            dt_protocol::Ruleset::CasualV1 => dt_rules::Ruleset::CasualV1,
            dt_protocol::Ruleset::Wxf2018 => dt_rules::Ruleset::Wxf2018,
            dt_protocol::Ruleset::Cxa2020 => dt_rules::Ruleset::Cxa2020,
        },
        pace: match wire.pace {
            dt_protocol::puzzle::Pace::Standard => dt_rules::Pace::Standard,
            dt_protocol::puzzle::Pace::Rapid => dt_rules::Pace::Rapid,
        },
        edition: wire.rule_edition.get(),
    };
    terms.is_supported().then_some(terms)
}

#[cfg(test)]
mod terms_tests {
    use super::*;
    use std::num::NonZeroU32;

    #[test]
    fn wire_terms_keep_pace_and_edition_and_refuse_future_editions() {
        for ruleset in [
            dt_protocol::Ruleset::CasualV1,
            dt_protocol::Ruleset::Wxf2018,
            dt_protocol::Ruleset::Cxa2020,
        ] {
            for pace in [
                dt_protocol::puzzle::Pace::Standard,
                dt_protocol::puzzle::Pace::Rapid,
            ] {
                for edition in 1..=Terms::EDITION + 1 {
                    let wire = RuleTerms {
                        ruleset,
                        pace,
                        rule_edition: NonZeroU32::new(edition).unwrap(),
                    };
                    let parsed = rules_terms(wire);
                    assert_eq!(parsed.is_some(), edition <= Terms::EDITION);
                    #[cfg(feature = "local-search")]
                    assert_eq!(parsed, dt_engine::puzzle::rules_terms(wire));
                    if let Some(parsed) = parsed {
                        assert_eq!(parsed.edition, edition);
                        assert_eq!(
                            parsed.pace == dt_rules::Pace::Rapid,
                            pace == dt_protocol::puzzle::Pace::Rapid
                        );
                    }
                }
            }
        }
    }
}

pub struct StudyBoard {
    pub cells: Board,
    pub captures: [Vec<i8>; 2],
    last: Option<Move>,
    checked: Option<Square>,
    outcome: Option<Winner>,
}

impl StudyBoard {
    pub fn read(bytes: &[u8], line: usize, ply: usize) -> Option<Self> {
        let json: serde_json::Value = serde_json::from_slice(bytes).ok()?;
        let attempt: AttemptView = serde_json::from_value(json.get("attempt")?.clone()).ok()?;
        let view: StudyView = serde_json::from_value(json.get("view")?.clone()).ok()?;
        let books = usize::try_from(json.get("book_lines")?.as_u64()?).ok()?;
        view.validate_for(&attempt).ok()?;
        if books > view.lines.len() {
            return None;
        }
        let terms = rules_terms(attempt.terms)?;
        let color = match attempt.state.initial_turn? {
            Side::Red => Color::Red,
            Side::Black => Color::Black,
        };
        let mut pos =
            Position::from_board(attempt.state.initial_board?.cells().try_into().ok()?, color)
                .ok()?;
        let chosen = view.lines.get(line)?;
        if ply > chosen.moves.len() {
            return None;
        }
        let mut captures = [vec![], vec![]];
        for mv in chosen.moves.iter().take(ply) {
            if pos.outcome_under(terms).is_some() {
                return None;
            }
            let captured = pos.board()[mv.to().index()];
            let side = usize::from(pos.turn() == Color::Black);
            pos.try_make(String::from(*mv).parse().ok()?).ok()?;
            if captured != 0 {
                captures[side].push(captured);
            }
        }
        let outcome = pos.outcome_under(terms).map(|o| o.winner);
        let checked = if pos.in_check() {
            pos.board()
                .iter()
                .position(|&v| v == if pos.turn() == Color::Red { 1 } else { -1 })
                .and_then(|i| Square::from_index(i as u8))
        } else {
            None
        };
        // Validate the remainder too, including terminal agreement. A printed
        // excerpt may legitimately stop mid-game despite the wire winner field.
        let mut tail = pos.clone();
        for mv in chosen.moves.iter().skip(ply) {
            if tail.outcome_under(terms).is_some() {
                return None;
            }
            tail.try_make(String::from(*mv).parse().ok()?).ok()?;
        }
        let terminal = tail.outcome_under(terms).map(|o| match o.winner {
            Winner::Red => dt_protocol::Winner::Red,
            Winner::Black => dt_protocol::Winner::Black,
            Winner::Draw => dt_protocol::Winner::Draw,
        });
        if terminal.is_some_and(|w| w != chosen.winner) || (line >= books && terminal.is_none()) {
            return None;
        }
        Some(Self {
            cells: Board::try_from(pos.board().to_vec()).ok()?,
            captures,
            last: ply
                .checked_sub(1)
                .and_then(|i| chosen.moves.get(i).copied()),
            checked,
            outcome,
        })
    }
    pub fn paint(&self, c: &mut Canvas, geo: BoardGeometry, p: &mut BoardPainter) {
        p.paint_frame(
            c,
            geo,
            &BoardView {
                board: &self.cells,
                legal: &[],
                selected: None,
                focus: None,
                last_move: self.last,
                drag: None,
                animation: None,
                drag_lift: 0.,
                selected_response: MaterialResponse::default(),
                pressed_response: None,
                checked: self.checked,
            },
        );
    }
    fn result(&self) -> u32 {
        match self.outcome {
            None => 1,
            Some(Winner::Red) => 2,
            Some(Winner::Black) => 3,
            Some(Winner::Draw) => 4,
        }
    }
}
#[unsafe(no_mangle)]
pub extern "C" fn dt_study_step(line: u32, ply: u32) -> u32 {
    let Some(board) =
        super::remote::read_input(|bytes| StudyBoard::read(bytes, line as usize, ply as usize))
    else {
        return 0;
    };
    let outcome = board.result();
    super::GAME.with_borrow_mut(|g| {
        g.selected = None;
        g.motion_ms = None;
        g.study = Some(board);
    });
    outcome
}
#[unsafe(no_mangle)]
pub extern "C" fn dt_study_clear() {
    super::GAME.with_borrow_mut(|g| g.study = None);
}
