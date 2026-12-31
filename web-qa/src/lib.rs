//! Browser QA adapter: real shared position, renderer, material and search.
//! Does not pretend to be the native SQLite Host; no profile or trainer.
#[cfg(feature = "local-search")]
use dt_engine::{CancelToken, Finish, Level, Model};
use dt_protocol::{Board, Move, Square};
use dt_render::{
    BoardGeometry, BoardMaterial, BoardPainter, BoardView, Canvas, MaterialPair, MaterialResponse,
    Orientation, PieceMaterial, Rect,
};
#[cfg(feature = "local-search")]
use dt_rules::Pace;
use dt_rules::{Color, Move as RuleMove, Position, Ruleset, Terms, Winner};
use std::cell::RefCell;
mod odds;
mod remote;
mod study;
use remote::Remote;

struct WebGame {
    remote: Option<Remote>,
    study: Option<study::StudyBoard>,
    review: Option<usize>,
    setup: Option<odds::Odds>,
    pos: Position,
    rules: Ruleset,
    selected: Option<u8>,
    focus: Option<u8>,
    painter: BoardPainter,
    frame: Option<Canvas>,
    geo: Option<BoardGeometry>,
    flip: bool,
    daylight: bool,
    compact_touch: bool,
    motion_ms: Option<f32>,
    captures: [Vec<i8>; 2],
    captured_history: Vec<(usize, i8)>,
}
impl WebGame {
    fn new() -> Self {
        Self {
            remote: None,
            study: None,
            review: None,
            setup: None,
            pos: Position::initial(),
            rules: Ruleset::CasualV1,
            selected: None,
            focus: None,
            painter: BoardPainter::default(),
            frame: None,
            geo: None,
            flip: false,
            daylight: false,
            compact_touch: false,
            motion_ms: None,
            captures: [vec![], vec![]],
            captured_history: vec![],
        }
    }
    fn play(&mut self, from: u8, to: u8) -> bool {
        if self.setup.is_some() || self.remote.is_some() || self.pos.outcome(self.rules).is_some() {
            return false;
        }
        let Some(mv) = RuleMove::new(from, to) else {
            return false;
        };
        let side = usize::from(self.pos.turn() == Color::Black);
        let captured = self.pos.board()[to as usize];
        if self.pos.try_make(mv).is_err() {
            return false;
        }
        self.captured_history.push((side, captured));
        if captured != 0 {
            self.captures[side].push(captured);
        }
        self.selected = None;
        true
    }
    fn choose(&mut self, sq: u8) -> i32 {
        if self.setup.is_some() || self.remote.is_some() || self.pos.outcome(self.rules).is_some() {
            return 0;
        }
        let cell = self.pos.board()[sq as usize];
        if let Some(from) = self.selected {
            if from == sq {
                self.selected = None;
                return 1;
            }
            if self.play(from, sq) {
                return 2;
            }
        }
        if cell != 0 && ((cell > 0) == (self.pos.turn() == Color::Red)) {
            self.selected = Some(sq);
            return 1;
        }
        0
    }
}
thread_local! { static GAME: RefCell<WebGame> = RefCell::new(WebGame::new()); }
fn wire(m: RuleMove) -> Move {
    Move::new(
        Square::from_index(m.from()).unwrap(),
        Square::from_index(m.to()).unwrap(),
    )
    .unwrap()
}
#[unsafe(no_mangle)]
pub extern "C" fn dt_reset(rule: u32) {
    GAME.with_borrow_mut(|g| {
        let materials = g.painter.materials();
        let flip = g.flip;
        let daylight = g.daylight;
        let compact_touch = g.compact_touch;
        *g = WebGame::new();
        g.rules = match rule {
            1 => Ruleset::Wxf2018,
            2 => Ruleset::Cxa2020,
            _ => Ruleset::CasualV1,
        };
        g.painter.set_materials(materials);
        g.flip = flip;
        g.daylight = daylight;
        g.compact_touch = compact_touch;
    });
}
#[unsafe(no_mangle)]
pub extern "C" fn dt_terms_edition() -> u32 {
    Terms::EDITION
}
#[unsafe(no_mangle)]
pub extern "C" fn dt_turn() -> u32 {
    GAME.with_borrow(|g| {
        u32::from(g.remote.as_ref().map_or(g.pos.turn() == Color::Black, |r| {
            r.turn() == dt_protocol::Side::Black
        }))
    })
}
#[unsafe(no_mangle)]
pub extern "C" fn dt_ply() -> u32 {
    GAME.with_borrow(|g| g.remote.as_ref().map_or(g.pos.ply() as u32, Remote::ply))
}
#[unsafe(no_mangle)]
pub extern "C" fn dt_cell(sq: u32) -> i32 {
    if sq >= 90 {
        return 0;
    }
    GAME.with_borrow(|g| {
        if let Some(study) = g.study.as_ref() {
            return i32::from(study.cells.cells()[sq as usize]);
        }
        if let Some(setup) = g.setup.as_ref() {
            return i32::from(setup.cells[sq as usize]);
        }
        i32::from(g.remote.as_ref().map_or_else(
            || g.pos.board()[sq as usize],
            |r| r.cells_at(g.review)[sq as usize],
        ))
    })
}
#[unsafe(no_mangle)]
pub extern "C" fn dt_focus(sq: i32) {
    GAME.with_borrow_mut(|g| {
        g.focus = if (0..90).contains(&sq) {
            Some(sq as u8)
        } else {
            None
        }
    });
}
#[unsafe(no_mangle)]
pub extern "C" fn dt_selected() -> i32 {
    GAME.with_borrow(|g| g.selected.map_or(-1, i32::from))
}
#[unsafe(no_mangle)]
pub extern "C" fn dt_status() -> u32 {
    GAME.with_borrow(|g| {
        if let Some(r) = g.remote.as_ref() {
            return match r.winner() {
                Some(dt_protocol::Winner::Red) => 2,
                Some(dt_protocol::Winner::Black) => 3,
                Some(dt_protocol::Winner::Draw) => 4,
                None => u32::from(r.check()),
            };
        };
        match g.pos.outcome(g.rules).map(|o| o.winner) {
            Some(Winner::Red) => 2,
            Some(Winner::Black) => 3,
            Some(Winner::Draw) => 4,
            None => u32::from(g.pos.in_check()),
        }
    })
}
#[unsafe(no_mangle)]
pub extern "C" fn dt_capture_count(side: u32) -> u32 {
    GAME.with_borrow(|g| {
        g.study.as_ref().map_or(&g.captures, |s| &s.captures)[(side != 0) as usize].len() as u32
    })
}
#[unsafe(no_mangle)]
pub extern "C" fn dt_history_at(i: u32) -> u32 {
    GAME.with_borrow(|g| {
        if let Some(r) = g.remote.as_ref() {
            return r.history_at(i as usize).map_or(0xffff, |m| {
                m.from().index() as u32 * 128 + m.to().index() as u32
            });
        }
        g.pos
            .moves()
            .nth(i as usize)
            .map_or(0xffff, |m| u32::from(m.from()) * 128 + u32::from(m.to()))
    })
}
#[unsafe(no_mangle)]
pub extern "C" fn dt_apply_move(from: u32, to: u32) -> i32 {
    if from >= 90 || to >= 90 {
        return 0;
    }
    GAME.with_borrow_mut(|g| i32::from(g.play(from as u8, to as u8)))
}
#[unsafe(no_mangle)]
pub extern "C" fn dt_choose(sq: u32) -> i32 {
    if sq >= 90 {
        return 0;
    }
    GAME.with_borrow_mut(|g| g.choose(sq as u8))
}
#[unsafe(no_mangle)]
pub extern "C" fn dt_hit(x: f32, y: f32) -> i32 {
    GAME.with_borrow(|g| {
        g.geo
            .and_then(|geo| geo.square_at([x, y]))
            .map_or(-1, |sq| sq.index() as i32)
    })
}
#[unsafe(no_mangle)]
pub extern "C" fn dt_undo() -> u32 {
    GAME.with_borrow_mut(|g| {
        if g.remote.is_some() || g.pos.unmake().is_none() {
            return 0;
        }
        if let Some((side, cell)) = g.captured_history.pop()
            && cell != 0
        {
            g.captures[side].pop();
        }
        g.selected = None;
        g.motion_ms = None;
        1
    })
}
#[unsafe(no_mangle)]
pub extern "C" fn dt_flip(flipped: u32) {
    GAME.with_borrow_mut(|g| g.flip = flipped != 0)
}
#[unsafe(no_mangle)]
pub extern "C" fn dt_materials(board: u32, piece: u32) {
    GAME.with_borrow_mut(|g| {
        let pair = MaterialPair {
            board: BoardMaterial::ALL[(board as usize).min(3)],
            piece: PieceMaterial::ALL[(piece as usize).min(3)],
        };
        g.painter.set_materials(pair);
    })
}
/// One cache, disconnected from GAME: the only input is physical size,
/// presentation compactness and a public material identifier. No game state,
/// board cells, viewer or capture data can enter this atlas.
type MaterialFrame = ((u32, u32, bool, u32), Canvas);
thread_local! { static MATERIAL_FRAME: RefCell<Option<MaterialFrame>> = const { RefCell::new(None) }; }
#[unsafe(no_mangle)]
pub extern "C" fn dt_material_frame(w: u32, h: u32, compact: u32, material: u32) -> *const u8 {
    if !(160..=1440).contains(&w) || !(160..=1440).contains(&h) || compact > 1 || material > 3 {
        return std::ptr::null();
    }
    let key = (w, h, compact != 0, material);
    MATERIAL_FRAME.with_borrow_mut(|cached| {
        if cached.as_ref().is_some_and(|(k, _)| *k == key) {
            return cached.as_ref().unwrap().1.rgba().as_ptr();
        }
        let Some(mut c) = Canvas::new(w, h) else {
            return std::ptr::null();
        };
        let (w, h) = (w as f32, h as f32);
        let s = (w / 760.).clamp(0.5, 1.5);
        let tray_h = 60. * s;
        let margin = 10. * s;
        let Some(geo) = BoardGeometry::fit_for_touch(
            Rect {
                x: margin,
                y: margin,
                width: w - 2. * margin,
                height: h - tray_h - 3. * margin,
            },
            Orientation::RedBelow,
            key.2,
        ) else {
            return std::ptr::null();
        };
        let mut painter = BoardPainter::default();
        painter.set_materials(MaterialPair {
            board: BoardMaterial::ALL[material as usize],
            piece: PieceMaterial::Porcelain,
        });
        if !painter.paint_material_frame(&mut c, geo) {
            return std::ptr::null();
        }
        for i in 0..2 {
            painter.paint_capture_drawer(
                &mut c,
                Rect {
                    x: margin + i as f32 * (w - margin) / 2.,
                    y: h - tray_h - margin,
                    width: (w - 3. * margin) / 2.,
                    height: tray_h,
                },
                s,
            );
        }
        *cached = Some((key, c));
        cached.as_ref().unwrap().1.rgba().as_ptr()
    })
}
#[unsafe(no_mangle)]
pub extern "C" fn dt_render(w: u32, h: u32) -> *const u8 {
    if !(160..=1600).contains(&w) || !(160..=1600).contains(&h) {
        return std::ptr::null();
    }
    GAME.with_borrow_mut(|g| {
        let mut c = g
            .frame
            .take()
            .filter(|frame| frame.width() == w && frame.height() == h)
            .unwrap_or_else(|| Canvas::new(w, h).unwrap());
        // Let the room lamp in the responsive CSS show through; only the
        // material object and its real contact shadows are painted here.
        let (w, h) = (w as f32, h as f32);
        let s = (w / 760.).clamp(0.5, 1.5);
        let tray_h = 60. * s;
        let margin = 10. * s;
        let orientation = if g.flip {
            Orientation::BlackBelow
        } else {
            Orientation::RedBelow
        };
        let area = Rect {
            x: margin,
            y: margin,
            width: w - 2. * margin,
            height: h - tray_h - 3. * margin,
        };
        let Some(geo) = BoardGeometry::fit_for_touch(area, orientation, g.compact_touch) else {
            return std::ptr::null();
        };
        g.geo = Some(geo);
        if let Some(study) = g.study.as_ref() {
            study.paint(&mut c, geo, &mut g.painter);
        } else if let Some(s) = g.setup.as_ref() {
            s.paint(
                &mut c,
                geo,
                &mut g.painter,
                g.selected.and_then(Square::from_index),
                g.focus.and_then(Square::from_index),
            );
        } else if let Some(r) = g.remote.as_ref() {
            r.paint(
                &mut c,
                geo,
                &mut g.painter,
                remote::PaintState {
                    selected: g.selected.and_then(Square::from_index),
                    focus: g.focus.and_then(Square::from_index),
                    review: g.review,
                    motion_ms: g.motion_ms,
                },
            );
        } else {
            let board = Board::try_from(g.pos.board().to_vec()).unwrap();
            let legal = g
                .pos
                .legal_moves()
                .into_iter()
                .map(wire)
                .collect::<Vec<_>>();
            let selected = g.selected.and_then(Square::from_index);
            let checked = if g.pos.in_check() {
                let own = if g.pos.turn() == Color::Red { 1 } else { -1 };
                g.pos
                    .board()
                    .iter()
                    .position(|&x| x == own)
                    .and_then(|i| Square::from_index(i as u8))
            } else {
                None
            };
            let animation = g.motion_ms.and_then(|ms| {
                let mv = g.pos.moves().last()?;
                let from = geo.point(Square::from_index(mv.from())?);
                let to = geo.point(Square::from_index(mv.to())?);
                let (lift, travel, settle, height) = g.painter.materials().piece.motion();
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
                    Square::from_index(mv.to())?,
                    [
                        from[0] + (to[0] - from[0]) * u,
                        from[1] + (to[1] - from[1]) * u,
                    ],
                    h,
                ))
            });
            let view = BoardView {
                board: &board,
                legal: &legal,
                selected,
                focus: g.focus.and_then(Square::from_index),
                last_move: g.pos.moves().last().map(wire),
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
            };
            g.painter.paint_frame(&mut c, geo, &view);
        }
        for i in 0..2 {
            let tray = Rect {
                x: margin + i as f32 * (w - margin) / 2.,
                y: h - tray_h - margin,
                width: (w - 3. * margin) / 2.,
                height: tray_h,
            };
            g.painter.paint_capture_drawer(&mut c, tray, s);
            let inner = Rect {
                x: tray.x + 5. * s,
                y: tray.y + 6. * s,
                width: tray.width - 10. * s,
                height: tray.height - 15. * s,
            };
            g.painter.paint_capture_discs(
                &mut c,
                inner,
                if g.setup.is_some() {
                    &[]
                } else {
                    &g.study.as_ref().map_or(&g.captures, |s| &s.captures)[i]
                },
                false,
            );
        }
        g.frame = Some(c);
        g.frame.as_ref().unwrap().rgba().as_ptr()
    })
}
// Match the native Host's fixed-level policy: profiles and the original
// Easy/Medium strengths remain calibrated to the original evaluator/search.
#[cfg(feature = "local-search")]
fn qa_opponent(level: Level) -> Model {
    match level {
        Level::Easy | Level::Medium | Level::Auto => Model::default(),
        Level::Hard | Level::Master => Model::bundled(),
    }
}

#[cfg(feature = "local-search")]
#[unsafe(no_mangle)]
pub extern "C" fn dt_engine_move(level: u32) -> u32 {
    GAME.with_borrow(|g| {
        if g.remote.is_some() {
            return 0xffff;
        }
        // Trang thử này chỉ có ba mức cố định, không biết điểm người chơi.
        let level = Level::ALL[(level as usize).min(2)];
        let model = qa_opponent(level);
        let mut searcher = model.searcher(16 << 20);
        match searcher.search(
            &g.pos,
            Terms::new(g.rules, Pace::Standard),
            level.limits(),
            model.options(),
            &CancelToken::default(),
            |_| {},
        ) {
            Finish::Best { mv, .. } => u32::from(mv.from()) * 128 + u32::from(mv.to()),
            _ => 0xffff,
        }
    })
}

// Shared Cino material cue rendering. No gameplay state is changed.
thread_local! {static CUE_WAV: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };}
#[unsafe(no_mangle)]
pub extern "C" fn dt_cue_render(kind: u32, board: u32, piece: u32) -> *const u8 {
    use dt_audio::material::{GameCue, wave_for};
    let cue = match kind {
        0 => GameCue::Touch,
        1 => GameCue::Lift,
        2 => GameCue::Move,
        3 => GameCue::Capture,
        4 => GameCue::Check,
        _ => return std::ptr::null(),
    };
    let Some(&board) = BoardMaterial::ALL.get(board as usize) else {
        return std::ptr::null();
    };
    let Some(&piece) = PieceMaterial::ALL.get(piece as usize) else {
        return std::ptr::null();
    };
    CUE_WAV.with_borrow_mut(|buf| {
        *buf = wave_for(cue, MaterialPair { board, piece });
        buf.as_ptr()
    })
}
#[unsafe(no_mangle)]
pub extern "C" fn dt_cue_bytes() -> u32 {
    CUE_WAV.with_borrow(|buf| buf.len() as u32)
}
#[unsafe(no_mangle)]
pub extern "C" fn dt_is_check() -> u32 {
    GAME.with_borrow(|g| {
        u32::from(
            g.remote
                .as_ref()
                .map_or_else(|| g.pos.in_check(), Remote::check),
        )
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn dt_light(day: u32) {
    GAME.with_borrow_mut(|g| g.daylight = day != 0)
}

#[unsafe(no_mangle)]
pub extern "C" fn dt_compact_touch(compact: u32) {
    GAME.with_borrow_mut(|g| g.compact_touch = compact != 0)
}
#[unsafe(no_mangle)]
pub extern "C" fn dt_motion_duration() -> u32 {
    GAME.with_borrow(|g| {
        let (a, b, c, _) = g.painter.materials().piece.motion();
        (a + b + c) as u32
    })
}
#[unsafe(no_mangle)]
pub extern "C" fn dt_motion_ms(ms: f32) {
    GAME.with_borrow_mut(|g| {
        let (a, b, c, _) = g.painter.materials().piece.motion();
        g.motion_ms = (ms.is_finite() && ms >= 0. && ms < (a + b + c) as f32).then_some(ms);
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn dt_voice_check() -> *const u8 {
    dt_audio::voice::CHECK.as_ptr()
}
#[unsafe(no_mangle)]
pub extern "C" fn dt_voice_bytes() -> u32 {
    dt_audio::voice::CHECK.len() as u32
}
#[unsafe(no_mangle)]
pub extern "C" fn dt_sfx_ptr(kind: u32) -> *const u8 {
    dt_audio::sfx::EventSfx::ALL
        .get(kind as usize)
        .map_or(std::ptr::null(), |s| s.bytes().as_ptr())
}
#[unsafe(no_mangle)]
pub extern "C" fn dt_sfx_bytes(kind: u32) -> u32 {
    dt_audio::sfx::EventSfx::ALL
        .get(kind as usize)
        .map_or(0, |s| s.bytes().len() as u32)
}

#[cfg(all(test, feature = "local-search"))]
mod qa_strength_tests {
    use super::*;
    use dt_engine::Options;

    #[test]
    fn easy_and_medium_keep_the_original_model_and_search() {
        let original = Model::default();
        for level in [Level::Easy, Level::Medium] {
            let model = qa_opponent(level);
            assert_eq!(model.id(), original.id());
            assert!(model.net().is_none());
            assert_eq!(model.options(), Options::FIRST);
        }
        let hard = qa_opponent(Level::Hard);
        assert_ne!(hard.id(), original.id());
        assert!(hard.net().is_some());
        assert_eq!(hard.options(), Options::default());
    }
}
