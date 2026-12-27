#![deny(unsafe_code)]
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod a11y;
mod brand;
mod gpu;
mod model;
mod notation;
mod sound;
mod starts;

use brand::Brand;
use dt_desktop::co_up_accessibility::RevealCue;
use dt_engine::Level;
use dt_host::{EngineSeat, TimeControl};
use dt_protocol::co_up::CoUpSnapshot;
use dt_protocol::{
    Action, Board, DrawAction, DrawOffer, Move, Ruleset, Side, Snapshot, Square, Status, Winner,
};
use dt_render::{
    BoardGeometry, BoardPainter, BoardView, Canvas, CoUpFlip, MaterialFace, MaterialPart,
    MaterialResponse, Orientation, Rect, GOLD, INK, IVORY, JADE, MUTED, PIECE_CENTER_LIFT_FACTOR,
    PIECE_HIT_Y_FACTOR, PIECE_RADIUS_FACTOR,
};
use fontdue::{Font, FontSettings};
use gpu::Gpu;
use model::{clock_seconds, GameModel};
use starts::{Mode, StartDraft};
use std::{
    path::PathBuf,
    sync::Arc,
    time::{Duration, Instant},
};
use winit::{
    application::ApplicationHandler,
    dpi::{LogicalSize, PhysicalPosition, PhysicalSize},
    event::{ElementState, MouseButton, WindowEvent},
    event_loop::{ActiveEventLoop, ControlFlow, EventLoop},
    keyboard::{KeyCode, ModifiersState, PhysicalKey},
    window::{Icon, Window, WindowId},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Click {
    New,
    Continue,
    Home,
    Standard,
    Rapid,
    Blitz,
    Casual,
    Wxf,
    Cxa,
    CoUp,
    Local,
    VsEngine,
    HumanRed,
    HumanBlack,
    Easy,
    Medium,
    Hard,
    Hint,
    Pause,
    Undo,
    Resign,
    Previous,
    Next,
    Live,
    Flip,
    Glaze,
    ConfirmResign,
    Rematch,
    CancelResign,
    Drawer,
    Coordinates,
    ReducedMotion,
    Sound,
    Rules,
    StartEditor,
    StartStandard,
    StartPieces,
    StartMoves,
    StartFen,
    StartGiverRed,
    StartGiverBlack,
    StartFirstDefault,
    StartFirstRed,
    StartFirstBlack,
    StartPresetTwo,
    StartPresetThree,
    StartText,
    StartClear,
    StartUndoMove,
    StartApply,
    StartCancel,
    DrawPanel,
    DrawOffer,
    DrawAccept,
    DrawDecline,
    DrawClose,
}
#[derive(Clone)]
struct Hit {
    rect: Rect,
    action: Click,
    label: String,
}
struct Layout {
    scale: f32,
    panel: Rect,
    geo: BoardGeometry,
}
impl Layout {
    fn new(size: PhysicalSize<u32>, dpi: f64, orientation: Orientation) -> Option<Self> {
        let w = size.width as f32;
        let h = size.height as f32;
        let narrow = w / (dpi as f32) < 900.;
        let s = if narrow {
            (dpi as f32).min(w / 760.).min(h / 520.).max(0.45)
        } else {
            (dpi as f32).min(w / 1040.).min(h / 700.).max(0.45)
        };
        let margin = 20. * s;
        let panel = Rect {
            x: w - margin - (w * 0.65).min(350. * s),
            y: 72. * s,
            width: (w * 0.65).min(350. * s),
            height: h - 136. * s,
        };
        // The physical table is the anchor of Duel. A drawer overlays the
        // table edge when explicitly opened; its open state never reflows it.
        let board_area = Rect {
            x: margin,
            y: 112. * s,
            width: w - 2. * margin,
            height: h - 214. * s,
        };
        let geo = BoardGeometry::fit(board_area, orientation)?;
        Some(Self {
            scale: s,
            panel,
            geo,
        })
    }
}
/// The actual Cino material is rest-painted once per size and reused. Press
/// is the only transient variant; no animation or GPU frames in idle state.
#[derive(Default)]
struct Faces {
    cache: Vec<(FaceKey, Canvas)>,
}
#[derive(Clone, PartialEq, Eq)]
struct FaceKey {
    w: u32,
    h: u32,
    radius: u32,
    part: MaterialPart,
    on: bool,
}
impl Faces {
    fn style(part: MaterialPart, radius: f32, on: bool) -> MaterialFace {
        if on && part == MaterialPart::Key {
            MaterialFace {
                kind: dt_render::MaterialKind::Porcelain,
                part,
                dark: false,
                accent: [230, 180, 85],
                radius,
                on: 1.,
                press: 0.,
                glow: 0.,
                touch: None,
                seed: 31,
            }
        } else {
            MaterialFace::lacquer(part, true, radius, on)
        }
    }
    fn draw(
        &mut self,
        c: &mut Canvas,
        r: Rect,
        part: MaterialPart,
        radius: f32,
        on: bool,
        touch: Option<(f32, f32, f32, f32)>,
    ) {
        if let Some((x, y, pressure, gloss)) = touch {
            let mut style = Self::style(part, radius, on);
            style.press = pressure;
            style.glow = gloss * 0.85;
            style.touch = Some((x, y));
            c.material_face(r, style);
            return;
        }
        let key = FaceKey {
            w: r.width.round().max(1.) as u32,
            h: r.height.round().max(1.) as u32,
            radius: radius.round() as u32,
            part,
            on,
        };
        let ix = self.cache.iter().position(|(k, _)| *k == key);
        let ix = if let Some(ix) = ix {
            ix
        } else {
            if self.cache.len() >= 40 {
                self.cache.clear();
            }
            let pad = 24u32;
            let Some(mut pic) = Canvas::new(key.w + 2 * pad, key.h + 2 * pad) else {
                return;
            };
            pic.material_face(
                Rect {
                    x: pad as f32,
                    y: pad as f32,
                    width: key.w as f32,
                    height: key.h as f32,
                },
                Self::style(part, key.radius as f32, on),
            );
            self.cache.push((key, pic));
            self.cache.len() - 1
        };
        c.blit(
            &self.cache[ix].1,
            (r.x - 24.).round() as i32,
            (r.y - 24.).round() as i32,
        );
    }
}
struct MoveFx {
    from: Square,
    to: Square,
    started: Instant,
    drop_point: Option<[f32; 2]>,
}
impl MoveFx {
    fn duration(&self) -> Duration {
        Duration::from_millis(if self.drop_point.is_some() && self.from != self.to {
            60
        } else {
            240
        })
    }
    fn position(&self, geo: BoardGeometry, now: Instant) -> ([f32; 2], f32) {
        let from = self.drop_point.unwrap_or_else(|| geo.point(self.from));
        let to = geo.point(self.to);
        let ms = now.saturating_duration_since(self.started).as_secs_f32() * 1000.;
        let travel = if self.drop_point.is_some() && self.from != self.to {
            60.
        } else {
            180.
        };
        let t = (ms / travel).clamp(0., 1.);
        let ease = 1. - (1. - t).powi(3);
        let lift = if self.drop_point.is_some() && self.from != self.to {
            (1. - t) * 0.34
        } else if self.drop_point.is_some() {
            if ms <= travel {
                0.34 - 0.27 * t
            } else {
                0.07 * (1. - ((ms - travel) / 60.).clamp(0., 1.))
            }
        } else if ms <= travel {
            (std::f32::consts::PI * t).sin() * 0.22 + 0.055 * t
        } else {
            0.055 * (1. - ((ms - travel) / 60.).clamp(0., 1.))
        };
        (
            [
                from[0] + (to[0] - from[0]) * ease,
                from[1] + (to[1] - from[1]) * ease,
            ],
            lift,
        )
    }
}
/// The actual Host-committed reveal follows the transit pose. A stale cue
/// cannot be rendered or heard after changing the live revision or display.
struct CoUpMotionKey {
    match_id: dt_protocol::Id,
    viewer: dt_protocol::co_up::Viewer,
    rev: u64,
    ply: u32,
}
impl CoUpMotionKey {
    fn from_state(state: &CoUpSnapshot) -> Self {
        Self {
            match_id: state.match_id.clone(),
            viewer: state.viewer,
            rev: state.rev,
            ply: state.ply,
        }
    }
    fn matches(&self, state: &CoUpSnapshot) -> bool {
        self.match_id == state.match_id
            && self.viewer == state.viewer
            && self.rev == state.rev
            && self.ply == state.ply
    }
}
struct CoUpFx {
    cue: RevealCue,
    started: Instant,
    transit: Duration,
}
impl CoUpFx {
    fn duration(&self) -> Duration {
        self.transit + Duration::from_millis(220)
    }
    fn flip(&self, state: &CoUpSnapshot, now: Instant) -> Option<CoUpFlip> {
        if !self.cue.matches_snapshot(state) {
            return None;
        }
        let elapsed = now.saturating_duration_since(self.started);
        let progress = elapsed.saturating_sub(self.transit).as_secs_f32() / 0.22;
        CoUpFlip::from_committed_ply(state.plies.last()?, progress.clamp(0., 1.))
    }
}
struct App {
    model: GameModel,
    font: Font,
    heading: Font,
    numbers: Font,
    brand: Brand,
    window: Option<Arc<Window>>,
    gpu: Option<Gpu>,
    accessibility: Option<accesskit_winit::Adapter>,
    a11y_active: bool,
    proxy: Option<winit::event_loop::EventLoopProxy<accesskit_winit::Event>>,
    board: BoardPainter,
    ambient: Option<Canvas>,
    faces: Faces,
    orientation: Orientation,
    dark_glaze: bool,
    pointer: [f32; 2],
    pointer_down: Option<[f32; 2]>,
    pointer_time: Option<Instant>,
    animation: Option<MoveFx>,
    co_up_fx: Option<CoUpFx>,
    co_up_motion_key: Option<CoUpMotionKey>,
    co_up_notice: Option<RevealCue>,
    pressed: Option<Click>,
    drag_origin: Option<Square>,
    select_fx: Option<(Square, Instant, [f32; 2])>,
    off_fx: Option<(Square, Instant, [f32; 2])>,
    button_release: Option<(Click, Instant, [f32; 2])>,
    pending_cue: Option<sound::GameCue>,
    lift_started: Option<Instant>,
    material_was_moving: bool,
    focus: Option<Square>,
    focus_button: Option<usize>,
    hits: Vec<Hit>,
    occluded: bool,
    confirm_resign: bool,
    draw_dialog: bool,
    draw_shown_offer: Option<(DrawOffer, u64)>,
    drawer_open: bool,
    coordinates: bool,
    reduced_motion: bool,
    sound: bool,
    show_rules: bool,
    start_draft: StartDraft,
    start_edit: Option<StartDraft>,
    setup_geo: Option<BoardGeometry>,
    setup_selected: Option<Square>,
    setup_focus: Option<Square>,
    setup_down: Option<Square>,
    editing_start_text: bool,
    edit_select_all: bool,
    modifiers: ModifiersState,
    tick: Instant,
    fatal: Option<String>,
    retry_frame: bool,
    metrics: Option<std::io::BufWriter<std::fs::File>>,
    started: Instant,
}
impl App {
    fn request(&self) {
        if !self.occluded {
            if let Some(w) = &self.window {
                w.request_redraw();
            }
        }
    }
    fn layout(&self) -> Option<Layout> {
        let w = self.window.as_ref()?;
        Layout::new(w.inner_size(), w.scale_factor(), self.orientation)
    }
    fn action(&mut self, action: Click) {
        let result: Result<(), Box<dyn std::error::Error>> = (|| {
            match action {
                Click::New => {
                    if self.model.home {
                        if self.model.co_up_choice {
                            self.model.start_new()?;
                        } else if let Some(start) = self.start_draft.start()? {
                            self.model.start_from(Some(&start))?;
                        } else {
                            self.model.start_new()?;
                        }
                    } else {
                        if self.model.machine_clock_running() {
                            return Err("Đợi máy đi xong trước khi về trang chủ.".into());
                        }
                        self.model.return_live();
                        self.model.home = true;
                        self.model.cancel_search();
                    }
                }
                Click::Continue => {
                    self.model.home = false;
                    self.model.return_live();
                }
                Click::Home => {
                    if self.model.machine_clock_running() {
                        return Err("Đợi máy đi xong trước khi về trang chủ.".into());
                    }
                    self.model.return_live();
                    self.model.home = true;
                    self.model.cancel_search();
                }
                Click::Standard => self.model.time = TimeControl::STANDARD,
                Click::Rapid => self.model.time = TimeControl::RAPID,
                Click::Blitz => self.model.time = TimeControl::BLITZ,
                Click::Casual => {
                    self.model.co_up_choice = false;
                    self.model.ruleset = Ruleset::CasualV1;
                }
                Click::Wxf => {
                    self.model.co_up_choice = false;
                    self.model.ruleset = Ruleset::Wxf2018;
                }
                Click::Cxa => {
                    self.model.co_up_choice = false;
                    self.model.ruleset = Ruleset::Cxa2020;
                }
                Click::CoUp => {
                    self.model.engine_choice = None;
                    self.model.co_up_choice = true;
                    self.start_edit = None;
                }
                Click::Local => self.model.engine_choice = None,
                Click::VsEngine => {
                    self.model.co_up_choice = false;
                    self.model.engine_choice.get_or_insert(EngineSeat {
                        side: Side::Black,
                        level: Level::Medium,
                    });
                }
                Click::HumanRed | Click::HumanBlack => {
                    if let Some(seat) = self.model.engine_choice.as_mut() {
                        seat.side = if action == Click::HumanRed {
                            Side::Black
                        } else {
                            Side::Red
                        };
                    }
                }
                Click::Easy | Click::Medium | Click::Hard => {
                    if let Some(seat) = self.model.engine_choice.as_mut() {
                        seat.level = match action {
                            Click::Easy => Level::Easy,
                            Click::Hard => Level::Hard,
                            _ => Level::Medium,
                        };
                    }
                }
                Click::Hint => self.model.request_hint()?,
                Click::Pause => {
                    if self.draw_dialog {
                        self.draw_shown_offer = None;
                        self.focus_button = None;
                    }
                    if let Some(status) = self.model.match_status() {
                        match status {
                            Status::Active => self.model.intent(Action::Pause {})?,
                            Status::Paused => self.model.intent(Action::Resume {})?,
                            Status::Finished => {}
                        }
                    }
                }
                Click::Undo if self.model.can_undo() => self.model.intent(Action::Undo {})?,
                Click::Undo => {}
                Click::Resign => self.confirm_resign = true,
                Click::DrawPanel => {
                    if self.model.co_up.is_some() {
                        return Ok(());
                    }
                    self.draw_dialog = true;
                    self.focus_button = None;
                    self.draw_shown_offer = None;
                }
                Click::DrawClose => {
                    self.draw_dialog = false;
                    self.focus_button = None;
                    self.draw_shown_offer = None;
                }
                Click::DrawOffer => {
                    self.model.draw_intent(DrawAction::OfferDraw {})?;
                    self.focus_button = None;
                    self.draw_shown_offer = None;
                }
                Click::DrawAccept => {
                    if !self.confirmed_draw_offer() {
                        return Ok(());
                    }
                    self.focus_button = None;
                    self.draw_shown_offer = None;
                    self.model
                        .draw_intent(DrawAction::AnswerDraw { accept: true })?;
                    if self
                        .model
                        .snapshot()
                        .is_some_and(|s| s.status == Status::Finished)
                    {
                        self.draw_dialog = false;
                    }
                }
                Click::DrawDecline => {
                    if !self.confirmed_draw_offer() {
                        return Ok(());
                    }
                    self.focus_button = None;
                    self.draw_shown_offer = None;
                    self.model
                        .draw_intent(DrawAction::AnswerDraw { accept: false })?;
                    if self
                        .model
                        .live
                        .as_ref()
                        .is_some_and(|s| s.draw_offer.is_none())
                    {
                        self.draw_dialog = false;
                    }
                }
                Click::Rematch => self.model.rematch()?,
                Click::StartEditor => {
                    if self.model.co_up_choice {
                        return Ok(());
                    }
                    self.start_edit = Some(self.start_draft.clone());
                    self.setup_selected = None;
                    self.setup_focus = None;
                    self.model.message.clear();
                    self.focus_button = None;
                }
                Click::StartStandard | Click::StartPieces | Click::StartMoves | Click::StartFen => {
                    if let Some(draft) = self.start_edit.as_mut() {
                        draft.mode = match action {
                            Click::StartPieces => Mode::Pieces,
                            Click::StartMoves => Mode::Moves,
                            Click::StartFen => Mode::Fen,
                            _ => Mode::Standard,
                        };
                    }
                    self.editing_start_text = false;
                    self.edit_select_all = false;
                    self.focus_button = None;
                    self.setup_selected = None;
                    self.setup_focus = None;
                    self.model.message.clear();
                }
                Click::StartGiverRed | Click::StartGiverBlack => {
                    if let Some(draft) = self.start_edit.as_mut() {
                        draft.set_giver(if action == Click::StartGiverRed {
                            Side::Red
                        } else {
                            Side::Black
                        });
                    }
                    self.setup_selected = None;
                    self.model.message.clear();
                }
                Click::StartFirstDefault | Click::StartFirstRed | Click::StartFirstBlack => {
                    if let Some(draft) = self.start_edit.as_mut() {
                        draft.first = match action {
                            Click::StartFirstRed => Some(Side::Red),
                            Click::StartFirstBlack => Some(Side::Black),
                            _ => None,
                        };
                    }
                }
                Click::StartPresetTwo | Click::StartPresetThree => {
                    if let Some(draft) = self.start_edit.as_mut() {
                        draft.set_move_count(if action == Click::StartPresetTwo {
                            2
                        } else {
                            3
                        });
                    }
                    self.setup_selected = None;
                    self.model.message.clear();
                }
                Click::StartUndoMove => {
                    if let Some(draft) = self.start_edit.as_mut() {
                        draft.pop_move();
                    }
                    self.setup_selected = None;
                    self.model.message.clear();
                }
                Click::StartText => {
                    self.editing_start_text = true;
                    self.edit_select_all = false;
                }
                Click::StartClear => {
                    if let Some(field) = self.start_edit.as_mut().and_then(StartDraft::field_mut) {
                        field.clear();
                    }
                    self.setup_selected = None;
                    self.model.message.clear();
                }
                Click::StartApply => {
                    if let Some(draft) = self.start_edit.as_ref() {
                        let start = draft.start()?;
                        self.model.prepare_start(start.as_ref())?;
                        self.start_draft = draft.clone();
                        self.start_edit = None;
                        self.editing_start_text = false;
                        self.edit_select_all = false;
                        self.focus_button = None;
                        self.model.message.clear();
                    }
                }
                Click::StartCancel => {
                    self.start_edit = None;
                    self.editing_start_text = false;
                    self.edit_select_all = false;
                    self.focus_button = None;
                    self.model.message.clear();
                }
                Click::ConfirmResign => {
                    self.confirm_resign = false;
                    self.model.intent(Action::Resign {})?;
                }
                Click::CancelResign => self.confirm_resign = false,
                Click::Previous => self.model.review_back(),
                Click::Next => self.model.review_forward(),
                Click::Live => self.model.return_live(),
                Click::Flip => {
                    if self.model.seat().is_some() {
                        return Ok(());
                    }
                    self.orientation = match self.orientation {
                        Orientation::RedBelow => Orientation::BlackBelow,
                        Orientation::BlackBelow => Orientation::RedBelow,
                    }
                }
                Click::Drawer => self.drawer_open = !self.drawer_open,
                Click::Coordinates => self.coordinates = !self.coordinates,
                Click::ReducedMotion => {
                    self.reduced_motion = !self.reduced_motion;
                    if self.reduced_motion {
                        let interrupted =
                            self.animation.take().is_some() | self.co_up_fx.take().is_some();
                        self.co_up_motion_key = None;
                        if interrupted {
                            if let Some(cue) = self.pending_cue.take() {
                                if self.sound {
                                    sound::play(cue);
                                }
                            }
                        }
                    }
                }
                Click::Sound => self.sound = !self.sound,
                Click::Rules => self.show_rules = !self.show_rules,
                Click::Glaze => {
                    self.dark_glaze = !self.dark_glaze;
                    self.board.dark_glaze(self.dark_glaze);
                }
            }
            Ok(())
        })();
        if let Err(e) = result {
            self.model.message = e.to_string();
        } else if matches!(
            action,
            Click::New | Click::Home | Click::Continue | Click::Rematch
        ) {
            self.model.message.clear();
            if !self.model.home {
                self.orientation = if self.model.human_side() == Some(Side::Black) {
                    Orientation::BlackBelow
                } else {
                    Orientation::RedBelow
                };
            }
            self.confirm_resign = false;
            self.draw_dialog = false;
            self.draw_shown_offer = None;
            self.drawer_open = false;
            self.focus = None;
            self.focus_button = None;
            self.co_up_fx = None;
            self.co_up_motion_key = None;
            self.co_up_notice = None;
            self.animation = None;
            self.pending_cue = None;
        }
        self.prune_co_up_feedback();
        self.request();
    }
    fn blocks_board(&self, p: [f32; 2]) -> bool {
        self.draw_dialog
            || self
                .layout()
                .is_some_and(|l| self.drawer_open && l.panel.contains(p))
    }
    fn setup_hit(&self, point: [f32; 2]) -> Option<Square> {
        let geo = self.setup_geo?;
        let draft = self.start_edit.as_ref()?.board_draft().ok()?;
        Self::hit_board(geo, &draft.board, Orientation::RedBelow, point)
    }

    fn setup_choose(&mut self, sq: Square) {
        let Some(draft) = self.start_edit.as_mut() else {
            return;
        };
        self.setup_focus = Some(sq);
        self.focus_button = None;
        let result = match draft.mode {
            Mode::Pieces => draft.toggle_piece(sq),
            Mode::Moves => {
                if self.setup_selected == Some(sq) {
                    self.setup_selected = None;
                    Ok(())
                } else if let Some(m) = self
                    .setup_selected
                    .and_then(|from| Move::new(from, sq).ok())
                    .filter(|m| draft.board_draft().is_ok_and(|d| d.legal.contains(m)))
                {
                    self.setup_selected = None;
                    draft.push_move(m)
                } else if draft
                    .board_draft()
                    .is_ok_and(|d| d.selectable.contains(&sq))
                {
                    self.setup_selected = Some(sq);
                    Ok(())
                } else {
                    self.setup_selected = None;
                    Err("Chọn quân Đỏ chưa đi hoặc đích hợp lệ.".into())
                }
            }
            _ => return,
        };
        if let Err(e) = result {
            self.model.message = e;
        } else {
            self.model.message.clear();
            if self.sound {
                sound::play(sound::GameCue::Touch);
            }
        }
        self.request();
    }

    fn setup_drop(&mut self, from: Square, to: Square) {
        let Some(draft) = self.start_edit.as_mut() else {
            return;
        };
        if draft.mode != Mode::Moves {
            return;
        }
        let result = Move::new(from, to)
            .map_err(|_| "Nước chấp không hợp lệ.".to_owned())
            .and_then(|mv| draft.push_move(mv));
        self.setup_selected = None;
        self.setup_focus = Some(to);
        match result {
            Ok(()) => {
                self.model.message.clear();
                if self.sound {
                    sound::play(sound::GameCue::Move);
                }
            }
            Err(e) => self.model.message = e,
        }
        self.request();
    }

    fn begin_pointer(&mut self) {
        self.focus_button = None;
        self.editing_start_text = false;
        self.edit_select_all = false;
        self.pointer_down = Some(self.pointer);
        self.pointer_time = Some(Instant::now());
        self.prune_co_up_feedback();
        let interrupted = self.animation.take().is_some() | self.co_up_fx.take().is_some();
        self.co_up_motion_key = None;
        if interrupted {
            if let Some(cue) = self.pending_cue.take() {
                if self.sound {
                    sound::play(cue);
                }
            }
        }
        self.pressed = self
            .hits
            .iter()
            .find(|h| h.rect.contains(self.pointer))
            .map(|h| h.action);
        self.drag_origin = None;
        self.setup_down = None;
        self.lift_started = None;
        if self.pressed.is_none()
            && self
                .start_edit
                .as_ref()
                .is_some_and(|d| matches!(d.mode, Mode::Pieces | Mode::Moves))
        {
            self.setup_down = self.setup_hit(self.pointer);
            if self.setup_down.is_some() && self.sound {
                sound::play(sound::GameCue::Touch);
            }
        }
        if self.pressed.is_none()
            && !self.blocks_board(self.pointer)
            && !self.model.home
            && !self.confirm_resign
            && self.model.review.is_none()
        {
            if let Some(sq) = self.hit_square(self.pointer) {
                if self.model.legal_moves().iter().any(|m| m.from() == sq) {
                    self.drag_origin = Some(sq);
                    if self.sound {
                        sound::play(sound::GameCue::Touch);
                    }
                }
            }
        }
        if self.pressed.is_some() && self.sound {
            sound::play(sound::GameCue::KeyPress);
        }
        self.request();
    }
    fn release_pointer(&mut self) {
        let prior = self.model.selected;
        let released = self
            .hits
            .iter()
            .find(|h| h.rect.contains(self.pointer))
            .map(|h| h.action);
        let pressed = self.pressed.take();
        if let Some(a) = pressed {
            self.button_release =
                Some((a, Instant::now(), self.pointer_down.unwrap_or(self.pointer)));
        }
        if let Some(pressed) = pressed {
            if Some(pressed) == released {
                self.action(pressed);
                if self.sound {
                    sound::play(sound::GameCue::KeyRelease);
                }
            }
        } else if self.start_edit.is_some() {
            if let (Some(from), Some(to), Some(down)) = (
                self.setup_down,
                self.setup_hit(self.pointer),
                self.pointer_down,
            ) {
                if (down[0] - self.pointer[0]).hypot(down[1] - self.pointer[1]) > 5. && from != to {
                    self.setup_drop(from, to);
                } else if from == to {
                    self.setup_choose(to);
                }
            }
        } else if let Some(down) = self.pointer_down.take() {
            if !self.model.home && !self.confirm_resign && !self.blocks_board(self.pointer) {
                let target = self.hit_square(self.pointer);
                if let Some(sq) = target {
                    let moved = (down[0] - self.pointer[0]).hypot(down[1] - self.pointer[1]) > 5.;
                    if moved {
                        if let Some(from) = self.drag_origin {
                            self.board_intent(sq, Some((from, self.pointer)));
                        }
                    } else {
                        self.board_intent(sq, None);
                    }
                }
            }
        }
        if let Some(from) = self.drag_origin.filter(|_| {
            self.lift_started.is_some() && self.animation.is_none() && !self.reduced_motion
        }) {
            self.animation = Some(MoveFx {
                from,
                to: from,
                started: Instant::now(),
                drop_point: Some(self.pointer),
            });
            if self.sound {
                self.pending_cue = Some(sound::GameCue::Move);
            }
        }
        self.selection_changed(prior, self.pointer_down);
        self.lift_started = None;
        self.pointer_down = None;
        self.pointer_time = None;
        self.drag_origin = None;
        self.setup_down = None;
        self.request();
    }
    fn hit_square(&self, point: [f32; 2]) -> Option<Square> {
        let geo = self.layout()?.geo;
        if let Some(board) = self.model.co_up_board() {
            return Self::hit_cells(geo, board.cells(), self.orientation, point);
        }
        self.model.board().map_or_else(
            || geo.square_at(point),
            |board| Self::hit_board(geo, &board, self.orientation, point),
        )
    }

    fn hit_board(
        geo: BoardGeometry,
        board: &Board,
        orientation: Orientation,
        point: [f32; 2],
    ) -> Option<Square> {
        Self::hit_cells(geo, board.cells(), orientation, point)
    }
    fn hit_cells(
        geo: BoardGeometry,
        cells: &[i8],
        orientation: Orientation,
        point: [f32; 2],
    ) -> Option<Square> {
        let order: Box<dyn Iterator<Item = usize>> = if orientation == Orientation::RedBelow {
            Box::new((0..90).rev())
        } else {
            Box::new(0..90)
        };
        for i in order {
            if cells[i] == 0 {
                continue;
            }
            let sq = Square::from_index(i as u8).expect("board point");
            let p = geo.point(sq);
            let u = geo.pitch() * geo.scale_at(p);
            let dx = (point[0] - p[0]) / (u * PIECE_RADIUS_FACTOR);
            let dy = (point[1] - p[1] + u * PIECE_CENTER_LIFT_FACTOR) / (u * PIECE_HIT_Y_FACTOR);
            if dx * dx + dy * dy <= 1. {
                return Some(sq);
            }
        }
        geo.square_at(point)
    }
    fn material_touch(geo: BoardGeometry, sq: Square, p: [f32; 2]) -> [f32; 2] {
        let center = geo.point(sq);
        let unit = geo.pitch() * geo.scale_at(center);
        [
            (0.5 + (p[0] - center[0]) / unit).clamp(0., 1.),
            (0.5 + (p[1] - center[1] + unit * PIECE_CENTER_LIFT_FACTOR) / (unit * 0.78))
                .clamp(0., 1.),
        ]
    }
    fn selection_changed(&mut self, prior: Option<Square>, point: Option<[f32; 2]>) {
        if prior == self.model.selected {
            return;
        }
        let now = Instant::now();
        if let Some(sq) = prior {
            let touch = self
                .select_fx
                .filter(|(s, _, _)| *s == sq)
                .map_or([0.5, 0.5], |(_, _, p)| p);
            self.off_fx = Some((sq, now, touch));
        }
        self.select_fx = self.model.selected.map(|sq| {
            let touch = point
                .zip(self.layout())
                .map_or([0.5, 0.5], |(p, l)| Self::material_touch(l.geo, sq, p));
            let start = self.pointer_time.unwrap_or(now);
            (sq, start, touch)
        });
    }
    fn material_pose(
        &self,
        geo: BoardGeometry,
    ) -> (MaterialResponse, Option<(Square, MaterialResponse)>) {
        let elapsed = |t: Instant, duration: f32| {
            (t.elapsed().as_secs_f32() * 1000. / duration).clamp(0., 1.)
        };
        let selected = self
            .select_fx
            .filter(|(s, _, _)| Some(*s) == self.model.selected)
            .map_or(MaterialResponse::selected(), |(_, t, touch)| {
                MaterialResponse {
                    on: if self.reduced_motion {
                        1.
                    } else {
                        elapsed(t, 190.)
                    },
                    press: 0.,
                    touch,
                }
            });
        let pressed = self
            .drag_origin
            .zip(self.pointer_time)
            .zip(self.pointer_down)
            .map(|((sq, t), point)| {
                (
                    sq,
                    MaterialResponse {
                        on: if self.model.selected == Some(sq) {
                            selected.on
                        } else {
                            elapsed(t, 190.)
                        },
                        press: if self.reduced_motion {
                            1.
                        } else {
                            elapsed(t, 60.)
                        },
                        touch: Self::material_touch(geo, sq, point),
                    },
                )
            });
        let off = self
            .off_fx
            .filter(|(_, t, _)| !self.reduced_motion && elapsed(*t, 170.) < 1.)
            .map(|(sq, t, touch)| {
                (
                    sq,
                    MaterialResponse {
                        on: 1. - elapsed(t, 170.),
                        press: 0.,
                        touch,
                    },
                )
            });
        (selected, pressed.or(off))
    }
    fn drag_preview(&self) -> Option<(Square, [f32; 2])> {
        let from = self.drag_origin?;
        let down = self.pointer_down?;
        ((down[0] - self.pointer[0]).hypot(down[1] - self.pointer[1]) > 5.)
            .then_some((from, self.pointer))
    }
    /// Shared board input for mouse, keyboard and AccessKit. Only a Host
    /// accepted state transition produces movement/reveal feedback.
    fn board_intent(&mut self, square: Square, drag: Option<(Square, [f32; 2])>) {
        if self.model.home || self.confirm_resign || self.draw_dialog || self.start_edit.is_some() {
            return;
        }
        let before = self.model.snapshot().cloned();
        let before_co_up = self.model.co_up_state().map(|s| s.snapshot.clone());
        let result = if let Some((from, _)) = drag {
            self.model.drag_to(from, square)
        } else {
            self.model.choose(square)
        };
        if let Err(error) = result {
            self.model.message = error.to_string();
            self.prune_co_up_feedback();
        } else if let Some(before) = before {
            self.move_feedback(&before, drag.map(|(_, point)| point));
        } else {
            self.co_up_feedback(before_co_up.as_ref(), drag.map(|(_, point)| point));
        }
    }
    fn move_feedback(&mut self, before: &Snapshot, drop_point: Option<[f32; 2]>) {
        let Some(after) = self.model.snapshot() else {
            return;
        };
        if after.rev <= before.rev || after.ply != before.ply + 1 {
            return;
        }
        let Some(&mv) = after.history.last() else {
            return;
        };
        let cue = if after.check {
            sound::GameCue::Check
        } else if before.board.cells()[mv.to().index()] != 0 {
            sound::GameCue::Capture
        } else {
            sound::GameCue::Move
        };
        if self.sound {
            if self.reduced_motion {
                sound::play(cue);
            } else {
                self.pending_cue = Some(cue);
            }
        }

        if !self.reduced_motion {
            self.animation = Some(MoveFx {
                from: mv.from(),
                to: mv.to(),
                started: Instant::now(),
                drop_point,
            });
        }
    }
    fn valid_co_up_cue(&self, cue: &RevealCue) -> bool {
        !self.model.home
            && self.model.review.is_none()
            && self
                .model
                .co_up_state()
                .is_some_and(|s| cue.matches_snapshot(&s.snapshot))
    }
    fn prune_co_up_feedback(&mut self) {
        let stale_motion = self.co_up_motion_key.as_ref().is_some_and(|key| {
            self.model.home
                || self.model.review.is_some()
                || self
                    .model
                    .co_up_state()
                    .is_none_or(|s| !key.matches(&s.snapshot))
        });
        let stale = stale_motion
            || self
                .co_up_fx
                .as_ref()
                .is_some_and(|fx| !self.valid_co_up_cue(&fx.cue))
            || self
                .co_up_notice
                .as_ref()
                .is_some_and(|cue| !self.valid_co_up_cue(cue));
        if stale {
            self.co_up_fx = None;
            self.co_up_motion_key = None;
            self.co_up_notice = None;
            self.animation = None;
            self.pending_cue = None;
        }
    }
    fn co_up_feedback(&mut self, before: Option<&CoUpSnapshot>, drop_point: Option<[f32; 2]>) {
        self.prune_co_up_feedback();
        let cue = self
            .model
            .take_co_up_reveal()
            .filter(|c| self.valid_co_up_cue(c));
        let Some(after) = self.model.co_up_state().map(|s| &s.snapshot) else {
            return;
        };
        if self.model.review.is_some() || self.model.home {
            return;
        }
        let adjacent = before.is_some_and(|b| {
            b.match_id == after.match_id
                && b.viewer == after.viewer
                && b.rev.checked_add(1) == Some(after.rev)
                && b.ply.checked_add(1) == Some(after.ply)
        });
        if !adjacent && cue.is_none() {
            return;
        }
        let Some(ply) = after.plies.last() else {
            return;
        };
        // A covered move without the matching live cue is a baseline change,
        // not a new reveal animation. Never replay during reconnect or review.
        if ply.revealed.is_some() && cue.is_none() {
            return;
        }
        let sound_cue = if after.check {
            sound::GameCue::Check
        } else if ply.captured.is_some() {
            sound::GameCue::Capture
        } else {
            sound::GameCue::Move
        };
        let mv = ply.mv;
        let motion_key = CoUpMotionKey::from_state(after);
        self.co_up_notice = cue.clone();
        self.co_up_motion_key = None;
        self.co_up_fx = None;
        self.animation = None;
        self.pending_cue = None;
        if self.reduced_motion {
            if self.sound {
                sound::play(sound_cue);
            }
        } else {
            let now = Instant::now();
            let movement = MoveFx {
                from: mv.from(),
                to: mv.to(),
                started: now,
                drop_point,
            };
            if let Some(cue) = cue {
                self.co_up_fx = Some(CoUpFx {
                    cue,
                    started: now,
                    transit: movement.duration(),
                });
            }
            self.animation = Some(movement);
            self.co_up_motion_key = Some(motion_key);
            if self.sound {
                self.pending_cue = Some(sound_cue);
            }
        }
    }
    fn keyboard(&mut self, key: KeyCode) {
        if key == KeyCode::Escape {
            if self.start_edit.is_some() && self.setup_selected.is_some() {
                self.setup_selected = None;
            } else if self.start_edit.is_some() {
                self.action(Click::StartCancel);
            } else if self.draw_dialog {
                self.draw_dialog = false;
                self.focus_button = None;
            } else if self.confirm_resign {
                self.confirm_resign = false;
            } else if self.model.review.is_some() {
                self.model.return_live();
            } else if self.drawer_open {
                self.drawer_open = false;
            } else {
                let prior = self.model.selected;
                self.model.clear_selection();
                self.selection_changed(prior, None);
                self.focus = None;
                self.focus_button = None;
            }
            self.prune_co_up_feedback();
            self.request();
            return;
        }
        if key == KeyCode::Tab && !self.hits.is_empty() {
            self.editing_start_text = false;
            self.edit_select_all = false;
            if self
                .start_edit
                .as_ref()
                .is_some_and(|d| matches!(d.mode, Mode::Pieces | Mode::Moves))
                && self.focus_button == Some(self.hits.len() - 1)
            {
                self.focus_button = None;
                self.setup_focus = Some(Square::from_index(85).expect("square"));
                self.request();
                return;
            }
            self.setup_focus = None;
            self.focus_button = Some(self.focus_button.map_or(0, |n| (n + 1) % self.hits.len()));
            if self
                .focus_button
                .and_then(|i| self.hits.get(i))
                .is_some_and(|hit| hit.action == Click::StartText)
            {
                self.editing_start_text = true;
            }
            self.focus = None;
            self.request();
            return;
        }
        if matches!(key, KeyCode::Enter | KeyCode::Space) {
            if let Some(action) = self
                .focus_button
                .and_then(|i| self.hits.get(i))
                .map(|h| h.action)
            {
                self.action(action);
                return;
            }
            if self.draw_dialog {
                return;
            }
            if self.start_edit.is_some() {
                if let Some(sq) = self.setup_focus {
                    self.setup_choose(sq);
                } else {
                    self.action(Click::StartApply);
                }
                return;
            }
            if self.model.home {
                self.action(Click::New);
                return;
            }
            if let Some(sq) = self.focus {
                let prior = self.model.selected;
                self.board_intent(sq, None);
                self.selection_changed(prior, None);
                self.request();
            }
            return;
        }
        if self.start_edit.is_some() && self.focus_button.is_none() {
            let dir = match key {
                KeyCode::ArrowLeft => Some([-1, 0]),
                KeyCode::ArrowRight => Some([1, 0]),
                KeyCode::ArrowUp => Some([0, -1]),
                KeyCode::ArrowDown => Some([0, 1]),
                _ => None,
            };
            if let (Some(geo), Some(dir)) = (self.setup_geo, dir) {
                let sq = self
                    .setup_focus
                    .unwrap_or_else(|| Square::from_index(85).expect("square"));
                self.setup_focus = geo.neighbor(sq, dir[0], dir[1]).or(Some(sq));
                self.request();
            }
            return;
        }
        if self.model.home || self.drawer_open || self.draw_dialog {
            return;
        }
        let dir = match key {
            KeyCode::ArrowLeft => Some([-1, 0]),
            KeyCode::ArrowRight => Some([1, 0]),
            KeyCode::ArrowUp => Some([0, -1]),
            KeyCode::ArrowDown => Some([0, 1]),
            _ => None,
        };
        if let (Some(dir), Some(l)) = (dir, self.layout()) {
            self.focus_button = None;
            let start = self
                .focus
                .unwrap_or_else(|| Square::from_index(85).expect("board center"));
            self.focus = l.geo.neighbor(start, dir[0], dir[1]).or(Some(start));
            self.request();
        } else {
            match key {
                KeyCode::KeyF => self.action(Click::Flip),
                KeyCode::KeyP => self.action(Click::Pause),
                KeyCode::KeyU => self.action(Click::Undo),
                KeyCode::PageUp => self.action(Click::Previous),
                KeyCode::PageDown => self.action(Click::Next),
                KeyCode::Home => self.action(Click::Live),
                _ => {}
            }
        }
    }
    fn render_canvas(&mut self, size: PhysicalSize<u32>, dpi: f64) -> Result<Canvas, String> {
        self.render_canvas_at(size, dpi, Instant::now())
    }
    fn render_canvas_at(
        &mut self,
        size: PhysicalSize<u32>,
        dpi: f64,
        now: Instant,
    ) -> Result<Canvas, String> {
        let layout = Layout::new(size, dpi, self.orientation).ok_or("window too small")?;
        let mut frame = Canvas::new(size.width, size.height).ok_or("frame allocation")?;
        if self
            .ambient
            .as_ref()
            .is_none_or(|c| c.width() != size.width || c.height() != size.height)
        {
            let mut ambient = Canvas::new(size.width, size.height).ok_or("ambient allocation")?;
            ambient.table_light();
            self.ambient = Some(ambient);
        }
        if let Some(ambient) = self.ambient.as_ref() {
            frame.blit(ambient, 0, 0);
        }
        let s = layout.scale;
        frame.image_rgba(
            &self.brand.small.rgba,
            self.brand.small.width,
            self.brand.small.height,
            Rect {
                x: 20. * s,
                y: 12. * s,
                width: 48. * s,
                height: 48. * s,
            },
        );
        frame.text(
            &self.heading,
            "Dịch Trận",
            [80. * s, 36. * s],
            27. * s,
            IVORY,
            false,
        );
        frame.text(
            &self.font,
            "Sở Hà · Hán Giới",
            [265. * s, 36. * s],
            14. * s,
            GOLD,
            false,
        );
        frame.line(
            [20. * s, 66. * s],
            [size.width as f32 - 20. * s, 66. * s],
            1.,
            [100, 69, 39, 255],
        );
        self.hits.clear();
        if !self.model.home {
            let rect = Rect {
                x: size.width as f32 - 140. * s,
                y: 16. * s,
                width: 120. * s,
                height: 40. * s,
            };
            if self.model.machine_clock_running() {
                self.disabled_key(&mut frame, rect, "Trang chủ", s);
            } else {
                self.button(&mut frame, rect, "Trang chủ", Click::Home, false, s);
            }
        }
        if self.start_edit.is_some() {
            self.draw_start_editor(&mut frame, &layout, size);
        } else if self.model.home {
            self.draw_home(&mut frame, &layout, size);
        } else {
            self.draw_game(&mut frame, &layout, now);
            if self.draw_dialog {
                self.draw_draw_dialog(&mut frame, &layout, size);
            }
        }
        Ok(frame)
    }
    fn redraw(&mut self) -> Result<(), String> {
        let window = self.window.as_ref().ok_or("window missing")?;
        let size = window.inner_size();
        let dpi = window.scale_factor();
        if size.width == 0 || size.height == 0 || self.occluded {
            return Ok(());
        }
        let start = Instant::now();
        let dragging = self.drag_preview().is_some();
        let frame = self.render_canvas(size, dpi)?;
        self.publish_accessibility();
        let gpu = self.gpu.as_mut().ok_or("GPU missing")?;
        gpu.resize(size.width, size.height);
        let presented = gpu.present(&frame)?;
        self.retry_frame = !presented;
        if let Some(metrics) = self.metrics.as_mut() {
            use std::io::Write;
            writeln!(
                metrics,
                "{},{},{},{},{},{}",
                self.started.elapsed().as_micros(),
                start.elapsed().as_micros(),
                u8::from(dragging),
                u8::from(presented),
                size.width,
                size.height
            )
            .map_err(|e| e.to_string())?;
            metrics.flush().map_err(|e| e.to_string())?;
        }
        Ok(())
    }
    fn disabled_key(&mut self, c: &mut Canvas, r: Rect, label: &str, s: f32) {
        self.faces
            .draw(c, r, MaterialPart::Key, 7. * s, false, None);
        c.text(
            &self.font,
            label,
            r.center(),
            14. * s,
            [135, 119, 95, 255],
            true,
        );
    }
    fn button(
        &mut self,
        c: &mut Canvas,
        r: Rect,
        label: &str,
        action: Click,
        primary: bool,
        s: f32,
    ) {
        let pressed = self.pressed == Some(action);
        let pose = if pressed {
            let p = self.pointer_down.unwrap_or(self.pointer);
            let pressure = if self.reduced_motion {
                1.
            } else {
                self.pointer_time
                    .map_or(1., |t| (t.elapsed().as_secs_f32() / 0.06).clamp(0., 1.))
            };
            Some((
                p[0] - r.x,
                p[1] - r.y,
                pressure,
                if self.reduced_motion {
                    1.
                } else {
                    self.pointer_time
                        .map_or(1., |t| (t.elapsed().as_secs_f32() / 0.42).clamp(0., 1.))
                },
            ))
        } else if !self.reduced_motion {
            self.button_release
                .filter(|(a, t, _)| *a == action && t.elapsed().as_millis() < 170)
                .map(|(_, t, p)| {
                    (
                        p[0] - r.x,
                        p[1] - r.y,
                        1. - (t.elapsed().as_secs_f32() / 0.17).clamp(0., 1.),
                        1. - (t.elapsed().as_secs_f32() / 0.17).clamp(0., 1.),
                    )
                })
        } else {
            None
        };
        let key_focus = self.focus_button == Some(self.hits.len());
        self.faces
            .draw(c, r, MaterialPart::Key, 7. * s, primary, pose);
        // The four rules share one row. Fit long names within the material
        // rim at narrow widths rather than clipping or touching neighbours.
        let nominal = 14. * s;
        let advance = label
            .chars()
            .map(|ch| self.font.metrics(ch, nominal).advance_width)
            .sum::<f32>();
        let size = nominal * ((r.width - 12. * s).max(1.) / advance.max(1.)).min(1.);
        c.text(
            &self.font,
            label,
            r.center(),
            size,
            if primary { INK } else { IVORY },
            true,
        );
        if key_focus {
            let x = r.x;
            let y = r.y;
            let w = r.width;
            let h = r.height;
            for (a, b) in [
                ([x, y], [x + w, y]),
                ([x + w, y], [x + w, y + h]),
                ([x + w, y + h], [x, y + h]),
                ([x, y + h], [x, y]),
            ] {
                c.line(a, b, 2. * s, GOLD);
            }
        }
        self.hits.push(Hit {
            rect: r,
            action,
            label: label.to_owned(),
        });
    }
    fn choice(
        &mut self,
        c: &mut Canvas,
        r: Rect,
        label: &str,
        action: Click,
        chosen: bool,
        s: f32,
    ) {
        self.button(c, r, label, action, false, s);
        if chosen {
            let compact = r.width < 105. * s;
            let x = r.x + if compact { 7. * s } else { 11. * s };
            let y = if compact {
                r.y + 8. * s
            } else {
                r.y + r.height / 2.
            };
            let d = if compact { 0.72 * s } else { s };
            c.line([x, y], [x + 4. * d, y + 4. * d], 1.8 * d, GOLD);
            c.line(
                [x + 4. * d, y + 4. * d],
                [x + 10. * d, y - 4. * d],
                1.8 * d,
                GOLD,
            );
        }
    }
    fn draw_home(&mut self, c: &mut Canvas, l: &Layout, size: PhysicalSize<u32>) {
        let s = l.scale;
        let w = size.width as f32;
        let r = Rect {
            x: 20. * s,
            y: 82. * s,
            width: w - 40. * s,
            height: size.height as f32 - 102. * s,
        };
        self.faces
            .draw(c, r, MaterialPart::Card, 12. * s, false, None);
        let center = [r.x + r.width * 0.26, r.y + r.height * 0.25];
        let icon = r.height.min(r.width * 0.36) * 0.47;
        c.image_rgba(
            &self.brand.large.rgba,
            self.brand.large.width,
            self.brand.large.height,
            Rect {
                x: center[0] - icon / 2.,
                y: center[1] - icon / 2.,
                width: icon,
                height: icon,
            },
        );
        c.text(
            &self.font,
            "Một bàn cờ, một cõi sơn hà.",
            [center[0], center[1] + icon / 2. + 25. * s],
            18. * s,
            IVORY,
            true,
        );
        let lx = r.x + 20. * s;
        let lw = r.width * 0.46;
        let half = (lw - 6. * s) / 2.;
        let mode_y = r.y + r.height - 171. * s;
        let seat = self.model.engine_choice;
        for (i, (action, label, chosen)) in [
            (Click::Local, "Hai người", seat.is_none()),
            (Click::VsEngine, "Đấu máy", seat.is_some()),
        ]
        .into_iter()
        .enumerate()
        {
            self.choice(
                c,
                Rect {
                    x: lx + i as f32 * (half + 6. * s),
                    y: mode_y,
                    width: half,
                    height: 34. * s,
                },
                label,
                action,
                chosen,
                s,
            );
        }
        if let Some(seat) = seat {
            for (i, (action, label, chosen)) in [
                (Click::HumanRed, "Cầm Đỏ", seat.side == Side::Black),
                (Click::HumanBlack, "Cầm Đen", seat.side == Side::Red),
            ]
            .into_iter()
            .enumerate()
            {
                self.choice(
                    c,
                    Rect {
                        x: lx + i as f32 * (half + 6. * s),
                        y: mode_y + 39. * s,
                        width: half,
                        height: 34. * s,
                    },
                    label,
                    action,
                    chosen,
                    s,
                );
            }
            let third = (lw - 12. * s) / 3.;
            for (i, (action, label, level)) in [
                (Click::Easy, "Dễ", Level::Easy),
                (Click::Medium, "Vừa", Level::Medium),
                (Click::Hard, "Khó", Level::Hard),
            ]
            .into_iter()
            .enumerate()
            {
                self.choice(
                    c,
                    Rect {
                        x: lx + i as f32 * (third + 6. * s),
                        y: mode_y + 78. * s,
                        width: third,
                        height: 34. * s,
                    },
                    label,
                    action,
                    seat.level == level,
                    s,
                );
            }
        }
        if !self.model.co_up_choice {
            self.button(
                c,
                Rect {
                    x: r.x + 20. * s,
                    y: r.y + r.height - 56. * s,
                    width: r.width * 0.46,
                    height: 38. * s,
                },
                self.start_draft.label(),
                Click::StartEditor,
                false,
                s,
            );
        } else {
            c.text(
                &self.font,
                "Cờ úp · thế chuẩn",
                [r.x + r.width * 0.25, r.y + r.height - 36. * s],
                14. * s,
                GOLD,
                true,
            );
        }
        let x = r.x + r.width * 0.52;
        let rw = r.x + r.width - 30. * s - x;
        let mut y = r.y + 35. * s;
        c.text(
            &self.font,
            if self.model.engine_choice.is_some() {
                "Đấu với máy"
            } else {
                "Hai người cùng máy"
            },
            [x, y],
            26. * s,
            IVORY,
            false,
        );
        y += 40. * s;
        if let Some(id) = self
            .model
            .co_up_state()
            .map(|s| &s.snapshot.match_id)
            .or_else(|| self.model.snapshot().map(|s| &s.match_id))
        {
            let label = format!("Tiếp tục {}", id.as_str());
            self.button(
                c,
                Rect {
                    x,
                    y,
                    width: rw,
                    height: 43. * s,
                },
                &label,
                Click::Continue,
                false,
                s,
            );
            y += 64. * s;
        }
        c.text(&self.font, "Thời gian", [x, y], 15. * s, MUTED, false);
        y += 18. * s;
        for (action, label, control) in [
            (
                Click::Standard,
                "Tiêu chuẩn · 60 + 30",
                TimeControl::STANDARD,
            ),
            (Click::Rapid, "Nhanh · 10 + 5", TimeControl::RAPID),
            (Click::Blitz, "Chớp · 5 + 3", TimeControl::BLITZ),
        ] {
            self.choice(
                c,
                Rect {
                    x,
                    y,
                    width: rw,
                    height: 38. * s,
                },
                label,
                action,
                self.model.time == control,
                s,
            );
            y += 44. * s;
        }
        c.text(
            &self.font,
            "Bộ luật",
            [x, y + 8. * s],
            15. * s,
            MUTED,
            false,
        );
        y += 24. * s;
        let bw = (rw - 18. * s) / 4.;
        for (i, (action, label, rule)) in [
            (Click::Casual, "Phổ thông", Some(Ruleset::CasualV1)),
            (Click::Wxf, "WXF 2018", Some(Ruleset::Wxf2018)),
            (Click::Cxa, "CXA 2020", Some(Ruleset::Cxa2020)),
            (Click::CoUp, "Cờ úp", None),
        ]
        .into_iter()
        .enumerate()
        {
            self.choice(
                c,
                Rect {
                    x: x + i as f32 * (bw + 6. * s),
                    y,
                    width: bw,
                    height: 38. * s,
                },
                label,
                action,
                if let Some(rule) = rule {
                    !self.model.co_up_choice && self.model.ruleset == rule
                } else {
                    self.model.co_up_choice
                },
                s,
            );
        }
        y += 61. * s;
        if self.model.co_up_choice {
            c.text(
                &self.font,
                "Chỉ hiện thông tin công khai.",
                [x, y - 12. * s],
                13. * s,
                MUTED,
                false,
            );
        } else if self.model.ruleset == Ruleset::Cxa2020 {
            c.text(
                &self.font,
                if self.model.time.is_rapid() {
                    "CXA: luật cờ nhanh."
                } else {
                    "CXA: luật cờ tiêu chuẩn."
                },
                [x, y - 12. * s],
                13. * s,
                MUTED,
                false,
            );
        }
        self.button(
            c,
            Rect {
                x,
                y,
                width: rw,
                height: 44. * s,
            },
            "Bắt đầu ván",
            Click::New,
            true,
            s,
        );
        if !self.model.message.is_empty() {
            c.text(
                &self.font,
                &self.model.message.chars().take(50).collect::<String>(),
                [lx, mode_y - 12. * s],
                12. * s,
                GOLD,
                false,
            );
        }
    }
    fn draw_start_editor(&mut self, c: &mut Canvas, l: &Layout, size: PhysicalSize<u32>) {
        let Some(draft) = self.start_edit.clone() else {
            return;
        };
        let s = l.scale;
        let r = Rect {
            x: 20. * s,
            y: 82. * s,
            width: size.width as f32 - 40. * s,
            height: size.height as f32 - 102. * s,
        };
        self.faces
            .draw(c, r, MaterialPart::Card, 12. * s, false, None);
        let x = r.x + 18. * s;
        let available = r.width - 36. * s;
        let width = available * 0.54;
        let px = x + width + 12. * s;
        let pw = available - width - 12. * s;
        let area = Rect {
            x: px,
            y: r.y + 16. * s,
            width: pw,
            height: r.height - 32. * s,
        };
        self.faces
            .draw(c, area, MaterialPart::Card, 10. * s, false, None);
        self.setup_geo = BoardGeometry::fit(
            Rect {
                x: px + 10. * s,
                y: area.y + 38. * s,
                width: pw - 20. * s,
                height: area.height - 52. * s,
            },
            Orientation::RedBelow,
        );
        let mut y = r.y + 17. * s;
        c.text(&self.heading, "Thế bắt đầu", [x, y], 23. * s, IVORY, false);
        y += 31. * s;
        let cols = if width >= 490. * s { 4 } else { 2 };
        let bw = (width - (cols - 1) as f32 * 6. * s) / cols as f32;
        for (i, (action, label, mode)) in [
            (Click::StartStandard, "Chuẩn", Mode::Standard),
            (Click::StartPieces, "Chấp quân", Mode::Pieces),
            (Click::StartMoves, "Chấp nước", Mode::Moves),
            (Click::StartFen, "Cờ thế · FEN", Mode::Fen),
        ]
        .into_iter()
        .enumerate()
        {
            self.choice(
                c,
                Rect {
                    x: x + (i % cols) as f32 * (bw + 6. * s),
                    y: y + (i / cols) as f32 * 34. * s,
                    width: bw,
                    height: 30. * s,
                },
                label,
                action,
                draft.mode == mode,
                s,
            );
        }
        y += 4usize.div_ceil(cols) as f32 * 34. * s + 8. * s;
        let half = (width - 6. * s) / 2.;
        if draft.mode == Mode::Pieces {
            c.text(&self.font, "Bên chấp", [x, y], 14. * s, MUTED, false);
            y += 15. * s;
            for (i, (side, action, label)) in [
                (Side::Red, Click::StartGiverRed, "Đỏ"),
                (Side::Black, Click::StartGiverBlack, "Đen"),
            ]
            .into_iter()
            .enumerate()
            {
                self.choice(
                    c,
                    Rect {
                        x: x + i as f32 * (half + 6. * s),
                        y,
                        width: half,
                        height: 27. * s,
                    },
                    label,
                    action,
                    draft.giver == side,
                    s,
                );
                if let Some(hit) = self.hits.last_mut() {
                    hit.label = format!("Bên chấp: {label}");
                }
            }
            y += 33. * s;
            c.text(&self.font, "Đi trước", [x, y], 14. * s, MUTED, false);
            y += 15. * s;
            let tw = (width - 12. * s) / 3.;
            for (i, (side, action, label)) in [
                (None, Click::StartFirstDefault, "Bên chấp"),
                (Some(Side::Red), Click::StartFirstRed, "Đỏ"),
                (Some(Side::Black), Click::StartFirstBlack, "Đen"),
            ]
            .into_iter()
            .enumerate()
            {
                self.choice(
                    c,
                    Rect {
                        x: x + i as f32 * (tw + 6. * s),
                        y,
                        width: tw,
                        height: 27. * s,
                    },
                    label,
                    action,
                    draft.first == side,
                    s,
                );
                if let Some(hit) = self.hits.last_mut() {
                    hit.label = format!("Đi trước: {label}");
                }
            }
            y += 33. * s;
            c.text(
                &self.font,
                "Bấm quân để bỏ; bấm dấu + để khôi phục.",
                [x, y],
                13. * s,
                MUTED,
                false,
            );
        } else if draft.mode == Mode::Moves {
            self.choice(
                c,
                Rect {
                    x,
                    y,
                    width: half,
                    height: 32. * s,
                },
                "Chấp 2 nước",
                Click::StartPresetTwo,
                draft.move_count == 2,
                s,
            );
            self.choice(
                c,
                Rect {
                    x: x + half + 6. * s,
                    y,
                    width: half,
                    height: 32. * s,
                },
                "Chấp 3 nước",
                Click::StartPresetThree,
                draft.move_count == 3,
                s,
            );
            y += 43. * s;
            c.text(
                &self.font,
                "Chọn quân, bấm đích hoặc kéo thả.",
                [x, y],
                13. * s,
                MUTED,
                false,
            );
            y += 17. * s;
            c.text(
                &self.font,
                "Mỗi quân một nước; không bắt, không qua sông.",
                [x, y],
                13. * s,
                MUTED,
                false,
            );
        } else if draft.mode == Mode::Fen {
            c.text(
                &self.font,
                "FEN thế mới: 10 hàng, 9 cột, kèm lượt w/r/b.",
                [x, y],
                13. * s,
                MUTED,
                false,
            );
            y += 17. * s;
            c.text(
                &self.font,
                "Không nhập kỳ phổ hay giờ cũ.",
                [x, y],
                13. * s,
                MUTED,
                false,
            );
        } else {
            c.text(
                &self.font,
                "Khai cuộc chuẩn, Đỏ đi trước.",
                [x, y],
                15. * s,
                IVORY,
                false,
            );
        }
        if draft.mode != Mode::Standard {
            y += 18. * s;
            let field = Rect {
                x,
                y,
                width,
                height: 46. * s,
            };
            self.faces.draw(
                c,
                field,
                MaterialPart::Card,
                7. * s,
                self.editing_start_text,
                None,
            );
            let text = if draft.field().is_empty() {
                if draft.mode == Mode::Fen {
                    "Nhập hoặc dán FEN"
                } else {
                    "Tọa độ (nhập phụ)"
                }
            } else {
                draft.field()
            };
            let chars = ((width - 20. * s) / (7.3 * s)).floor().max(1.) as usize;
            let glyphs = text.chars().collect::<Vec<_>>();
            let lines = glyphs
                .chunks(chars)
                .map(|line| line.iter().collect::<String>())
                .collect::<Vec<_>>();
            for (i, line) in lines.iter().skip(lines.len().saturating_sub(3)).enumerate() {
                c.text(
                    &self.font,
                    line,
                    [x + 10. * s, y + 9. * s + i as f32 * 14. * s],
                    13. * s,
                    if self.editing_start_text { GOLD } else { IVORY },
                    false,
                );
            }
            self.hits.push(Hit {
                rect: field,
                action: Click::StartText,
                label: "Dữ liệu thế bắt đầu".into(),
            });
            y += 53. * s;
            self.button(
                c,
                Rect {
                    x,
                    y,
                    width: half,
                    height: 28. * s,
                },
                "Xóa",
                Click::StartClear,
                false,
                s,
            );
            if draft.mode == Mode::Moves {
                self.button(
                    c,
                    Rect {
                        x: x + half + 6. * s,
                        y,
                        width: half,
                        height: 28. * s,
                    },
                    "Lùi một nước",
                    Click::StartUndoMove,
                    false,
                    s,
                );
            }
        }
        let bottom = r.y + r.height - 48. * s;
        if !self.model.message.is_empty() {
            let short = self
                .model
                .message
                .chars()
                .take(((width / (6.5 * s)).floor() as usize).max(12))
                .collect::<String>();
            c.text(
                &self.font,
                &short,
                [x, bottom - 12. * s],
                12. * s,
                GOLD,
                false,
            );
        }
        self.button(
            c,
            Rect {
                x,
                y: bottom,
                width: half,
                height: 34. * s,
            },
            "Quay lại",
            Click::StartCancel,
            false,
            s,
        );
        self.button(
            c,
            Rect {
                x: x + half + 6. * s,
                y: bottom,
                width: half,
                height: 34. * s,
            },
            "Áp dụng",
            Click::StartApply,
            true,
            s,
        );
        match (draft.board_draft(), self.setup_geo) {
            (Ok(d), Some(geo)) => {
                let label = match draft.mode {
                    Mode::Pieces => format!("Đã bỏ {} quân", d.entered),
                    Mode::Moves => format!("Đã chọn {}/{} nước", d.entered, draft.move_count),
                    _ => {
                        if d.turn == Side::Red {
                            "Đỏ đi trước".into()
                        } else {
                            "Đen đi trước".into()
                        }
                    }
                };
                c.text(
                    &self.font,
                    &label,
                    [area.center()[0], area.y + 20. * s],
                    15. * s,
                    IVORY,
                    true,
                );
                let drag = self
                    .setup_down
                    .filter(|origin| {
                        draft.mode == Mode::Moves
                            && d.selectable.contains(origin)
                            && self.pointer_down.is_some_and(|p| {
                                (p[0] - self.pointer[0]).hypot(p[1] - self.pointer[1]) > 5.
                            })
                    })
                    .map(|origin| (origin, self.pointer));
                let selection = drag.map(|(sq, _)| sq).or(self.setup_selected);
                let pressed = self
                    .setup_down
                    .filter(|sq| d.selectable.contains(sq))
                    .map(|sq| {
                        (
                            sq,
                            MaterialResponse {
                                on: 1.,
                                press: 0.85,
                                touch: Self::material_touch(
                                    geo,
                                    sq,
                                    self.pointer_down.unwrap_or(self.pointer),
                                ),
                            },
                        )
                    });
                self.board.paint(
                    c,
                    geo,
                    &self.font,
                    &BoardView {
                        board: &d.board,
                        legal: &d.legal,
                        selected: selection,
                        focus: self.setup_focus,
                        last_move: None,
                        drag,
                        animation: None,
                        drag_lift: if drag.is_some() { 0.14 } else { 0. },
                        checked: None,
                        selected_response: MaterialResponse::selected(),
                        pressed_response: pressed,
                    },
                );
                for sq in d.removed {
                    let p = geo.point(sq);
                    let radius = geo.pitch() * geo.scale_at(p) * 0.36;
                    c.ellipse(p, radius * 0.82, radius * 0.64, [28, 52, 46, 220]);
                    c.oval_ring(p, radius, radius * 0.78, (radius * 0.10).max(1.), GOLD);
                    c.text(&self.font, "+", p, radius * 1.10, IVORY, true);
                }
            }
            _ => c.text(
                &self.font,
                "Thế chưa hợp lệ",
                area.center(),
                15. * s,
                GOLD,
                true,
            ),
        }
    }

    fn edit_start_key(&mut self, key: KeyCode, text: Option<&str>) -> bool {
        if !self.editing_start_text || self.start_edit.is_none() {
            return false;
        }
        if matches!(key, KeyCode::Escape | KeyCode::Tab | KeyCode::Enter) {
            self.editing_start_text = false;
            self.edit_select_all = false;
            if key == KeyCode::Enter {
                self.action(Click::StartApply);
                return true;
            }
            return false;
        }
        let Some(draft) = self.start_edit.as_mut() else {
            return false;
        };
        if self.modifiers.control_key() {
            match key {
                KeyCode::KeyA => self.edit_select_all = true,
                KeyCode::KeyV => {
                    #[cfg(windows)]
                    match arboard::Clipboard::new().and_then(|mut clip| clip.get_text()) {
                        Ok(value) => {
                            if self.edit_select_all {
                                if let Some(field) = draft.field_mut() {
                                    field.clear();
                                }
                            }
                            draft.append(&value);
                            self.edit_select_all = false;
                        }
                        Err(_) => self.model.message = "Không đọc được văn bản clipboard.".into(),
                    }
                }
                _ => {}
            }
        } else if matches!(key, KeyCode::Backspace | KeyCode::Delete) {
            if let Some(field) = draft.field_mut() {
                if self.edit_select_all {
                    field.clear();
                } else {
                    field.pop();
                }
            }
            self.edit_select_all = false;
            self.model.message.clear();
        } else if let Some(text) = text {
            if self.edit_select_all {
                if let Some(field) = draft.field_mut() {
                    field.clear();
                }
            }
            draft.append(text);
            self.edit_select_all = false;
            self.model.message.clear();
        }
        self.setup_selected = None;
        self.request();
        true
    }
    fn confirmed_draw_offer(&mut self) -> bool {
        let current = self
            .model
            .live
            .as_ref()
            .and_then(|live| live.draw_offer.map(|offer| (offer, live.snapshot.rev)));
        if current.is_none() || current != self.draw_shown_offer || !self.model.can_answer_draw() {
            self.model.message = "Lời đề nghị hoặc trạng thái đã đổi; xem lại rồi xác nhận.".into();
            false
        } else {
            true
        }
    }

    /// Modal confirmation is separate from offering and always uses fresh Host metadata.
    fn draw_draw_dialog(&mut self, c: &mut Canvas, l: &Layout, size: PhysicalSize<u32>) {
        let Some(live) = self.model.live.clone() else {
            self.draw_dialog = false;
            return;
        };
        let s = l.scale;
        let width = (size.width as f32 - 40. * s).min(460. * s);
        let height = 240. * s;
        let r = Rect {
            x: (size.width as f32 - width) / 2.,
            y: (size.height as f32 - height) / 2.,
            width,
            height,
        };
        self.hits.clear();
        self.focus = None;
        self.draw_shown_offer = live.draw_offer.map(|offer| (offer, live.snapshot.rev));
        self.faces
            .draw(c, r, MaterialPart::Card, 12. * s, false, None);
        let x = r.x + 18. * s;
        let inner = r.width - 36. * s;
        let half = (inner - 6. * s) / 2.;
        c.text(
            &self.heading,
            "Đề nghị hòa",
            [x, r.y + 24. * s],
            22. * s,
            IVORY,
            false,
        );
        if self.model.review.is_some() {
            c.text(
                &self.font,
                "Đang xem kỳ phổ. Hãy về trực tiếp.",
                [x, r.y + 62. * s],
                15. * s,
                MUTED,
                false,
            );
            self.button(
                c,
                Rect {
                    x,
                    y: r.y + 108. * s,
                    width: inner,
                    height: 36. * s,
                },
                "Trực tiếp",
                Click::Live,
                true,
                s,
            );
        } else if let Some(offer) = live.draw_offer {
            let (from, to) = if offer.offered_by == Side::Red {
                ("Đỏ", "Đen")
            } else {
                ("Đen", "Đỏ")
            };
            c.text(
                &self.font,
                &format!("{from} đã đề nghị hòa."),
                [x, r.y + 62. * s],
                16. * s,
                GOLD,
                false,
            );
            if self.model.can_answer_draw() {
                c.text(
                    &self.font,
                    &format!("{to} xác nhận riêng; ván chưa kết thúc."),
                    [x, r.y + 85. * s],
                    14. * s,
                    MUTED,
                    false,
                );
                self.button(
                    c,
                    Rect {
                        x,
                        y: r.y + 108. * s,
                        width: half,
                        height: 38. * s,
                    },
                    &format!("{to} từ chối"),
                    Click::DrawDecline,
                    false,
                    s,
                );
                self.button(
                    c,
                    Rect {
                        x: x + half + 6. * s,
                        y: r.y + 108. * s,
                        width: half,
                        height: 38. * s,
                    },
                    &format!("{to} đồng ý hòa"),
                    Click::DrawAccept,
                    true,
                    s,
                );
            } else if live.engine.is_some() {
                c.text(
                    &self.font,
                    "Máy từ chối bằng cách đi tiếp.",
                    [x, r.y + 88. * s],
                    14. * s,
                    MUTED,
                    false,
                );
            } else if live.snapshot.status == Status::Paused {
                c.text(
                    &self.font,
                    "Lời đề nghị còn lưu. Tiếp tục ván để trả lời.",
                    [x, r.y + 86. * s],
                    14. * s,
                    MUTED,
                    false,
                );
                self.button(
                    c,
                    Rect {
                        x,
                        y: r.y + 108. * s,
                        width: inner,
                        height: 38. * s,
                    },
                    "Tiếp tục ván",
                    Click::Pause,
                    true,
                    s,
                );
            }
        } else if let Some(reason) = self.model.offer_block() {
            c.text(
                &self.font,
                reason,
                [x, r.y + 64. * s],
                14. * s,
                MUTED,
                false,
            );
        } else {
            let side = if self.model.human_side().unwrap_or(live.snapshot.turn) == Side::Red {
                "Đỏ"
            } else {
                "Đen"
            };
            c.text(
                &self.font,
                &format!("{side} đề nghị. Đồng hồ không dừng."),
                [x, r.y + 64. * s],
                14. * s,
                MUTED,
                false,
            );
            self.button(
                c,
                Rect {
                    x,
                    y: r.y + 108. * s,
                    width: inner,
                    height: 38. * s,
                },
                &format!("{side} đề nghị hòa"),
                Click::DrawOffer,
                true,
                s,
            );
        }
        if !self.model.message.is_empty() {
            c.text(
                &self.font,
                &self.model.message.chars().take(60).collect::<String>(),
                [x, r.y + 164. * s],
                12. * s,
                GOLD,
                false,
            );
        }
        self.button(
            c,
            Rect {
                x,
                y: r.y + r.height - 50. * s,
                width: inner,
                height: 34. * s,
            },
            "Đóng",
            Click::DrawClose,
            false,
            s,
        );
    }
    fn draw_game(&mut self, c: &mut Canvas, l: &Layout, now: Instant) {
        struct Presentation {
            match_id: dt_protocol::Id,
            rev: u64,
            ply: u32,
            status: Status,
            turn: Side,
            check: bool,
            winner: Option<Winner>,
            reason: Option<String>,
            ruleset: Option<Ruleset>,
            history: Vec<Move>,
            legal: Vec<Move>,
        }
        enum DisplayBoard {
            Standard(Board),
            Covered(dt_protocol::co_up::CoUpBoard),
        }
        let (snapshot, board, control, draw_offer, clocks, moves) =
            if let Some(live) = self.model.co_up_state() {
                let q = &live.snapshot;
                let Some(board) = self.model.co_up_board() else {
                    return;
                };
                let moves = notation::co_up_history(q, self.coordinates);
                (
                    Presentation {
                        match_id: q.match_id.clone(),
                        rev: q.rev,
                        ply: q.ply,
                        status: q.status,
                        turn: q.turn,
                        check: q.check,
                        winner: q.winner,
                        reason: q.reason.map(|r| r.as_str().to_owned()),
                        ruleset: None,
                        history: q.plies.iter().map(|p| p.mv).collect(),
                        legal: q.legal.clone(),
                    },
                    DisplayBoard::Covered(board),
                    live.setup.control,
                    None,
                    live.clock
                        .map(|clock| (clock.red_ms.div_ceil(1000), clock.black_ms.div_ceil(1000))),
                    moves,
                )
            } else if let Some(live) = self.model.live.as_ref() {
                let q = &live.snapshot;
                let Some(board) = self.model.board() else {
                    return;
                };
                (
                    Presentation {
                        match_id: q.match_id.clone(),
                        rev: q.rev,
                        ply: q.ply,
                        status: q.status,
                        turn: q.turn,
                        check: q.check,
                        winner: q.winner,
                        reason: q.reason.clone(),
                        ruleset: Some(q.ruleset),
                        history: q.history.clone(),
                        legal: q.legal.clone(),
                    },
                    DisplayBoard::Standard(board),
                    live.setup.control,
                    live.draw_offer,
                    clock_seconds(live),
                    notation::history(q, self.coordinates),
                )
            } else {
                return;
            };
        let s = l.scale;
        let legal = if self.model.can_play() {
            snapshot.legal.as_slice()
        } else {
            &[]
        };
        let drag = self.drag_preview();
        let (selected_response, pressed_response) = self.material_pose(l.geo);
        let cells = match &board {
            DisplayBoard::Standard(b) => b.cells(),
            DisplayBoard::Covered(b) => b.cells(),
        };
        let last_move = if let Some(n) = self.model.review {
            snapshot
                .history
                .get(n.saturating_sub(1))
                .copied()
                .filter(|_| n > 0)
        } else {
            snapshot.history.last().copied()
        };
        let animation = self.animation.as_ref().map(|fx| {
            let (p, lift) = fx.position(l.geo, now);
            (fx.to, p, lift)
        });
        let drag_lift = if self.reduced_motion {
            0.
        } else {
            self.lift_started
                .map(|t| (t.elapsed().as_secs_f32() / 0.09).clamp(0., 1.))
                .unwrap_or(0.)
        };
        let checked = if snapshot.check && self.model.review.is_none() {
            let code = if snapshot.turn == Side::Red { 1 } else { -1 };
            cells
                .iter()
                .position(|&p| p == code)
                .and_then(|n| Square::from_index(n as u8))
        } else {
            None
        };
        macro_rules! view {
            ($board:expr) => {
                BoardView {
                    board: $board,
                    legal,
                    selected: self.model.selected,
                    focus: self.focus,
                    last_move,
                    drag,
                    animation,
                    drag_lift,
                    selected_response,
                    pressed_response,
                    checked,
                }
            };
        }
        match &board {
            DisplayBoard::Standard(b) => self.board.paint(c, l.geo, &self.font, &view!(b)),
            DisplayBoard::Covered(b) => {
                let flip = self
                    .co_up_fx
                    .as_ref()
                    .filter(|fx| self.valid_co_up_cue(&fx.cue))
                    .and_then(|fx| {
                        self.model
                            .co_up_state()
                            .and_then(|s| fx.flip(&s.snapshot, now))
                    });
                self.board.paint_co_up(c, l.geo, &view!(b), flip);
            }
        }
        let w = c.width() as f32;
        let h = c.height() as f32;
        let (red, black) = clocks.unwrap_or((0, 0));
        let top_side = if self.orientation == Orientation::RedBelow {
            Side::Black
        } else {
            Side::Red
        };
        let sides = [
            top_side,
            if top_side == Side::Red {
                Side::Black
            } else {
                Side::Red
            },
        ];
        for (i, side) in sides.into_iter().enumerate() {
            let y = if i == 0 { 71. * s } else { h - 94. * s };
            let rect = Rect {
                x: w / 2. - 135. * s,
                y,
                width: 270. * s,
                height: 40. * s,
            };
            self.faces
                .draw(c, rect, MaterialPart::Well, 7. * s, false, None);
            let active = snapshot.status == Status::Active && snapshot.turn == side;
            let color = if side == Side::Red {
                [217, 95, 73, 255]
            } else {
                [171, 190, 208, 255]
            };
            c.ellipse([rect.x + 18. * s, y + 20. * s], 5. * s, 5. * s, color);
            c.text(
                &self.font,
                match (self.model.seat(), side) {
                    (Some(seat), Side::Red) if seat.side == Side::Red => "Máy Đỏ",
                    (Some(seat), Side::Black) if seat.side == Side::Black => "Máy Đen",
                    (Some(_), Side::Red) => "Bạn Đỏ",
                    (Some(_), Side::Black) => "Bạn Đen",
                    (_, Side::Red) => "Đỏ",
                    (_, Side::Black) => "Đen",
                },
                [rect.x + 33. * s, y + 20. * s],
                15. * s,
                IVORY,
                false,
            );
            c.text(
                &self.font,
                if active && self.model.engine_failed() {
                    "Lỗi"
                } else if active && self.model.machine_turn() {
                    "Đang nghĩ"
                } else if active {
                    "Đến lượt"
                } else {
                    "Chờ"
                },
                [rect.x + 110. * s, y + 20. * s],
                12. * s,
                if active { JADE } else { MUTED },
                false,
            );
            let time = if side == Side::Red { red } else { black };
            c.text(
                &self.numbers,
                &format!("{:02}:{:02}", time / 60, time % 60),
                [rect.x + 217. * s, y + 20. * s],
                22. * s,
                IVORY,
                true,
            );
        }
        if snapshot.ruleset.is_none() {
            c.text(
                &self.font,
                "Cờ úp · Công khai",
                [20. * s, 85. * s],
                13. * s,
                GOLD,
                false,
            );
            if let Some(live) = self
                .model
                .co_up_state()
                .filter(|_| self.model.review.is_none())
            {
                let red: u16 = live.snapshot.unseen.red.iter().map(|&n| u16::from(n)).sum();
                let black: u16 = live
                    .snapshot
                    .unseen
                    .black
                    .iter()
                    .map(|&n| u16::from(n))
                    .sum();
                c.text(
                    &self.font,
                    &format!("Chưa rõ: Đỏ {red} · Đen {black}"),
                    [20. * s, 102. * s],
                    11. * s,
                    MUTED,
                    false,
                );
            }
        } else if snapshot.status != Status::Finished {
            let label = match draw_offer {
                Some(offer) if offer.offered_by == Side::Red => "Đỏ mời hòa",
                Some(_) => "Đen mời hòa",
                None => "Đề nghị hòa",
            };
            self.button(
                c,
                Rect {
                    x: 20. * s,
                    y: 73. * s,
                    width: 145. * s,
                    height: 36. * s,
                },
                label,
                Click::DrawPanel,
                draw_offer.is_some(),
                s,
            );
        }
        if let Some(seat) = self.model.seat() {
            let level = match seat.level {
                Level::Easy => "Dễ",
                Level::Medium => "Vừa",
                Level::Hard => "Khó",
            };
            c.text(
                &self.font,
                &if let Some(depth) = self.model.search_depth {
                    format!("Máy · {level} · sâu {depth}")
                } else {
                    format!("Máy · {level}")
                },
                [w - 165. * s, 115. * s],
                12. * s,
                MUTED,
                false,
            );
        }
        if self.model.can_hint() {
            self.button(
                c,
                Rect {
                    x: w - 165. * s,
                    y: 73. * s,
                    width: 145. * s,
                    height: 36. * s,
                },
                "Gợi ý",
                Click::Hint,
                false,
                s,
            );
        }
        if self.model.hint_pending() {
            c.text(
                &self.font,
                "Đang tìm gợi ý…",
                [w - 165. * s, 135. * s],
                13. * s,
                GOLD,
                false,
            );
        }
        if let Some(mv) = self.model.hint_move {
            c.text(
                &self.font,
                &format!("Gợi ý: {}{}", mv.from(), mv.to()),
                [w - 165. * s, 135. * s],
                13. * s,
                GOLD,
                false,
            );
            if let Some(depth) = self.model.hint_depth {
                let pv = self
                    .model
                    .hint_pv
                    .iter()
                    .take(3)
                    .map(|&m| String::from(m))
                    .collect::<Vec<_>>()
                    .join(" ");
                c.text(
                    &self.font,
                    &format!("Sâu {depth}"),
                    [w - 165. * s, 153. * s],
                    11. * s,
                    MUTED,
                    false,
                );
                c.text(
                    &self.font,
                    &pv,
                    [w - 165. * s, 170. * s],
                    11. * s,
                    MUTED,
                    false,
                );
            }
        }
        let status = if let Some(p) = self.model.review {
            format!("Đang xem {p}/{}", snapshot.ply)
        } else {
            match snapshot.status {
                Status::Paused => "Đã tạm dừng".into(),
                Status::Finished => match snapshot.winner {
                    Some(Winner::Red) => "Đỏ thắng".into(),
                    Some(Winner::Black) => "Đen thắng".into(),
                    _ => "Hòa".into(),
                },
                Status::Active if self.model.engine_failed() => "Máy lỗi · chưa ghi nước".into(),
                Status::Active if self.model.machine_turn() => "Máy đang nghĩ…".into(),
                Status::Active if snapshot.check => "Đang bị chiếu".into(),
                Status::Active => {
                    format!("Ván {} · {} nước", snapshot.match_id.as_str(), snapshot.ply)
                }
            }
        };
        c.text(
            &self.font,
            &status,
            [w / 2., h - 27. * s],
            14. * s,
            GOLD,
            true,
        );
        self.button(
            c,
            Rect {
                x: w - 152. * s,
                y: h - 55. * s,
                width: 132. * s,
                height: 36. * s,
            },
            if self.drawer_open {
                "Đóng"
            } else {
                "Kỳ phổ · Cài đặt"
            },
            Click::Drawer,
            false,
            s,
        );
        if !self.drawer_open {
            if snapshot.status != Status::Finished
                && self.model.review.is_none()
                && self.model.can_pause()
            {
                self.button(
                    c,
                    Rect {
                        x: 20. * s,
                        y: h - 55. * s,
                        width: 105. * s,
                        height: 36. * s,
                    },
                    if snapshot.status == Status::Paused {
                        "Tiếp tục"
                    } else {
                        "Tạm dừng"
                    },
                    Click::Pause,
                    snapshot.status == Status::Paused,
                    s,
                );
            } else if snapshot.status == Status::Finished {
                self.button(
                    c,
                    Rect {
                        x: 20. * s,
                        y: h - 55. * s,
                        width: 105. * s,
                        height: 36. * s,
                    },
                    "Tái đấu",
                    Click::Rematch,
                    true,
                    s,
                );
            } else if self.model.review.is_some() {
                self.button(
                    c,
                    Rect {
                        x: 20. * s,
                        y: h - 55. * s,
                        width: 105. * s,
                        height: 36. * s,
                    },
                    "Trực tiếp",
                    Click::Live,
                    true,
                    s,
                );
            }
            return;
        }
        let r = l.panel;
        self.faces
            .draw(c, r, MaterialPart::Card, 12. * s, false, None);
        let x = r.x + 17. * s;
        let width = r.width - 34. * s;
        let mut y = r.y + 24. * s;
        c.text(
            &self.font,
            &format!(
                "Ván {} · {}",
                snapshot.match_id.as_str(),
                match snapshot.ruleset {
                    Some(Ruleset::CasualV1) => "Phổ thông",
                    Some(Ruleset::Wxf2018) => "WXF 2018",
                    Some(Ruleset::Cxa2020) => "CXA 2020",
                    None => "Cờ úp",
                }
            ),
            [x, y],
            14. * s,
            GOLD,
            false,
        );
        y += 32. * s;
        let status = if let Some(p) = self.model.review {
            format!("Đang xem {p}/{}", snapshot.ply)
        } else {
            match snapshot.status {
                Status::Active if snapshot.check => match snapshot.turn {
                    Side::Red => "Đỏ đang bị chiếu".into(),
                    Side::Black => "Đen đang bị chiếu".into(),
                },
                Status::Active => match snapshot.turn {
                    Side::Red => "Đỏ đến lượt".into(),
                    Side::Black => "Đen đến lượt".into(),
                },
                Status::Paused => "Đã tạm dừng".into(),
                Status::Finished => match snapshot.winner {
                    Some(Winner::Red) => "Đỏ thắng".into(),
                    Some(Winner::Black) => "Đen thắng".into(),
                    _ => "Hòa".into(),
                },
            }
        };
        c.text(&self.heading, &status, [x, y], 23. * s, IVORY, false);
        y += 25. * s;
        if self.model.review.is_some() {
            c.text(
                &self.font,
                &format!(
                    "Trực tiếp: {} · rev {}",
                    if snapshot.turn == Side::Red {
                        "Đỏ"
                    } else {
                        "Đen"
                    },
                    snapshot.rev
                ),
                [x, y + 6. * s],
                13. * s,
                MUTED,
                false,
            );
            y += 18. * s;
        }
        if snapshot.check {
            c.text(
                &self.font,
                "Đang bị chiếu",
                [x, y + 9. * s],
                13. * s,
                GOLD,
                false,
            );
            y += 18. * s;
        }
        if snapshot.status == Status::Finished {
            let reason = match snapshot.reason.as_deref() {
                Some("resign") => "Xin thua",
                Some("timeout") => "Hết giờ",
                Some("checkmate") => "Chiếu hết",
                Some("no_moves") => "Hết nước đi",
                Some("perpetual_check") => "Chiếu dai",
                Some("perpetual_chase") => "Đuổi dai",
                Some("no_capture") => "Không bắt quân",
                Some("repetition") => "Lặp thế",
                Some("early_repetition") => "Lặp thế sớm: Đỏ không đổi nước",
                Some("no_winning_chance") => "Không còn khả năng thắng",
                Some("agreement") => "Hai bên đồng ý hòa",
                _ => "Ván kết thúc",
            };
            c.text(&self.font, reason, [x, y + 10. * s], 13. * s, GOLD, false);
            y += 22. * s;
            let elapsed = self
                .model
                .elapsed_ms()
                .map(|ms| format!(" · {:02}:{:02}", ms / 60_000, ms / 1000 % 60))
                .unwrap_or_default();
            c.text(
                &self.font,
                &format!("{} lượt{}", snapshot.ply, elapsed),
                [x, y + 9. * s],
                13. * s,
                MUTED,
                false,
            );
            y += 20. * s;
        }
        if self.show_rules {
            c.text(
                &self.heading,
                "Luật và hiển thị",
                [x, y + 10. * s],
                16. * s,
                IVORY,
                false,
            );
            y += 30. * s;
            let desc = match snapshot.ruleset {
                Some(Ruleset::CasualV1) => "Phổ thông: lặp 3 lần hòa.",
                Some(Ruleset::Wxf2018) => "WXF 2018: xét chiếu/đuổi dai.",
                Some(Ruleset::Cxa2020) if control.is_some_and(TimeControl::is_rapid) => {
                    "CXA 2020: luật cờ nhanh."
                }
                Some(Ruleset::Cxa2020) => "CXA 2020: luật cờ tiêu chuẩn.",
                None => "Cờ úp: góc nhìn công khai, không đi lại.",
            };
            c.text(&self.font, desc, [x, y], 13. * s, MUTED, false);
            y += 24. * s;
            if snapshot.ruleset.is_none() && r.y + r.height - y > 170. * s {
                c.text(
                    &self.font,
                    "Chưa rõ: gồm quân bị ăn úp.",
                    [x, y],
                    12. * s,
                    MUTED,
                    false,
                );
                y += 20. * s;
            }
            let rows = [
                (
                    Click::Coordinates,
                    if self.coordinates {
                        "Ký pháp: tọa độ"
                    } else {
                        "Ký pháp: tiếng Việt"
                    },
                ),
                (
                    Click::Sound,
                    if self.sound {
                        "Âm thanh: Bật"
                    } else {
                        "Âm thanh: Tắt"
                    },
                ),
                (
                    Click::ReducedMotion,
                    if self.reduced_motion {
                        "Giảm chuyển động: Bật"
                    } else {
                        "Giảm chuyển động: Tắt"
                    },
                ),
            ];
            for (a, label) in rows {
                self.button(
                    c,
                    Rect {
                        x,
                        y,
                        width,
                        height: 30. * s,
                    },
                    label,
                    a,
                    false,
                    s,
                );
                y += 34. * s;
            }
        } else {
            c.text(
                &self.font,
                "Kỳ phổ",
                [x, y + 10. * s],
                16. * s,
                IVORY,
                false,
            );
            y += 24. * s;
            c.line([x, y], [x + width, y], 1., [105, 72, 39, 255]);
            y += 15. * s;
            let bottom = r.y + r.height - 188. * s;
            let max_rows = (((bottom - y) / (28. * s)).floor().max(1.)) as usize;
            if snapshot.history.is_empty() {
                c.text(
                    &self.font,
                    "Chưa có nước đi.",
                    [x, y],
                    13. * s,
                    MUTED,
                    false,
                );
                y += 26. * s;
                c.text(
                    &self.font,
                    "Chọn quân để xem đích hợp lệ.",
                    [x, y],
                    13. * s,
                    MUTED,
                    false,
                );
            }
            let rows = moves.chunks(2).collect::<Vec<_>>();
            let selected_row = self
                .model
                .review
                .and_then(|p| p.checked_sub(1))
                .map(|p| p / 2);
            let begin = if let Some(row) = selected_row {
                row.saturating_sub(max_rows / 2)
                    .min(rows.len().saturating_sub(max_rows))
            } else {
                rows.len().saturating_sub(max_rows)
            };
            for (i, row) in rows.iter().enumerate().skip(begin).take(max_rows) {
                c.text(
                    &self.font,
                    &format!("{:02}", i + 1),
                    [x, y],
                    13. * s,
                    MUTED,
                    false,
                );
                for (j, mv) in row.iter().enumerate() {
                    let selected = self.model.review == Some(i * 2 + j + 1);
                    let xx = if j == 0 {
                        x + 32. * s
                    } else {
                        x + width * 0.53
                    };
                    if selected {
                        c.line(
                            [xx, y + 9. * s],
                            [xx + width * 0.36, y + 9. * s],
                            1.6 * s,
                            GOLD,
                        );
                    }
                    c.text(
                        &self.font,
                        mv,
                        [xx, y],
                        13. * s,
                        if selected { GOLD } else { MUTED },
                        false,
                    );
                }
                y += 28. * s;
            }
        }
        if self.show_rules {
            self.button(
                c,
                Rect {
                    x,
                    y: r.y + r.height - 44. * s,
                    width,
                    height: 34. * s,
                },
                "Về kỳ phổ",
                Click::Rules,
                true,
                s,
            );
            return;
        }
        let bw = (width - 12. * s) / 3.;
        let y = r.y + r.height - 158. * s;
        for (i, (a, label)) in [
            (Click::Previous, "Trước"),
            (Click::Next, "Sau"),
            (Click::Live, "Trực tiếp"),
        ]
        .into_iter()
        .enumerate()
        {
            let rect = Rect {
                x: x + i as f32 * (bw + 6. * s),
                y,
                width: bw,
                height: 40. * s,
            };
            if self.model.machine_clock_running() && matches!(a, Click::Previous | Click::Next) {
                self.disabled_key(c, rect, label, s);
            } else {
                self.button(
                    c,
                    rect,
                    label,
                    a,
                    a == Click::Live && self.model.review.is_some(),
                    s,
                );
            }
        }
        let y = y + 45. * s;
        for (i, (a, label)) in [
            (
                Click::Flip,
                if self.model.seat().is_some() {
                    "Bạn ở dưới"
                } else {
                    "Đảo bàn"
                },
            ),
            (Click::Glaze, "Đổi men"),
            (
                Click::Rules,
                if self.show_rules {
                    "Kỳ phổ"
                } else {
                    "Luật/Cài đặt"
                },
            ),
        ]
        .into_iter()
        .enumerate()
        {
            let rect = Rect {
                x: x + i as f32 * (bw + 6. * s),
                y,
                width: bw,
                height: 40. * s,
            };
            if a == Click::Flip && self.model.seat().is_some() {
                self.faces
                    .draw(c, rect, MaterialPart::Key, 7. * s, false, None);
                c.text(&self.font, label, rect.center(), 14. * s, MUTED, true);
            } else {
                self.button(c, rect, label, a, false, s);
            }
        }
        let y = y + 45. * s;
        if self.confirm_resign {
            let w = (width - 6. * s) / 2.;
            self.button(
                c,
                Rect {
                    x,
                    y,
                    width: w,
                    height: 40. * s,
                },
                "Xác nhận thua",
                Click::ConfirmResign,
                true,
                s,
            );
            self.button(
                c,
                Rect {
                    x: x + w + 6. * s,
                    y,
                    width: w,
                    height: 40. * s,
                },
                "Hủy",
                Click::CancelResign,
                false,
                s,
            );
        } else if snapshot.status != Status::Finished && self.model.review.is_none() {
            for (i, (a, label)) in [
                (
                    Click::Pause,
                    if snapshot.status == Status::Paused {
                        "Tiếp tục"
                    } else {
                        "Tạm dừng"
                    },
                ),
                (Click::Undo, "Đi lại"),
                (Click::Resign, "Xin thua"),
            ]
            .into_iter()
            .enumerate()
            {
                let rect = Rect {
                    x: x + i as f32 * (bw + 6. * s),
                    y,
                    width: bw,
                    height: 40. * s,
                };
                if (a == Click::Undo && !self.model.can_undo())
                    || (a == Click::Pause && !self.model.can_pause())
                {
                    self.faces
                        .draw(c, rect, MaterialPart::Key, 7. * s, false, None);
                    c.text(
                        &self.font,
                        label,
                        rect.center(),
                        14. * s,
                        [135, 119, 95, 255],
                        true,
                    );
                } else {
                    self.button(
                        c,
                        rect,
                        label,
                        a,
                        a == Click::Pause && snapshot.status == Status::Paused,
                        s,
                    );
                }
            }
        } else if snapshot.status == Status::Finished {
            self.button(
                c,
                Rect {
                    x,
                    y,
                    width,
                    height: 40. * s,
                },
                "Tái đấu",
                Click::Rematch,
                true,
                s,
            );
        }
        let footer = if self.model.machine_clock_running() && !self.model.engine_failed() {
            "Đợi máy đi xong để xem lại."
        } else {
            &self.model.message
        };
        if !footer.is_empty() {
            c.text(
                &self.font,
                &footer.chars().take(42).collect::<String>(),
                [x, r.y + r.height - 10. * s],
                11. * s,
                GOLD,
                false,
            );
        }
    }
}
impl ApplicationHandler<accesskit_winit::Event> for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        let icon = Icon::from_rgba(
            self.brand.small.rgba.clone(),
            self.brand.small.width,
            self.brand.small.height,
        )
        .ok();
        let attrs = Window::default_attributes()
            .with_title("Dịch Trận - Sở Hà · Hán Giới")
            .with_inner_size(LogicalSize::new(1100., 720.))
            .with_min_inner_size(LogicalSize::new(760., 520.))
            .with_window_icon(icon)
            .with_visible(false);
        match event_loop.create_window(attrs) {
            Ok(window) => {
                let window = Arc::new(window);
                if let Some(proxy) = self.proxy.clone() {
                    self.accessibility = Some(accesskit_winit::Adapter::with_event_loop_proxy(
                        event_loop, &window, proxy,
                    ));
                }
                match pollster::block_on(Gpu::new(window.clone())) {
                    Ok(gpu) => {
                        eprintln!("GPU: {}", gpu.adapter);
                        self.gpu = Some(gpu);
                        window.set_visible(true);
                        self.window = Some(window);
                        self.request();
                    }
                    Err(e) => {
                        eprintln!("Không mở được GPU: {e}");
                        self.fatal = Some(e.to_string());
                        event_loop.exit();
                    }
                }
            }
            Err(e) => {
                eprintln!("Không mở được cửa sổ: {e}");
                self.fatal = Some(e.to_string());
                event_loop.exit();
            }
        }
    }
    fn window_event(&mut self, event_loop: &ActiveEventLoop, id: WindowId, event: WindowEvent) {
        if self.window.as_ref().is_none_or(|w| w.id() != id) {
            return;
        }
        if let (Some(adapter), Some(window)) = (self.accessibility.as_mut(), self.window.as_ref()) {
            adapter.process_event(window, &event);
        }
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::Resized(size) => {
                if let Some(gpu) = self.gpu.as_mut() {
                    gpu.resize(size.width, size.height);
                }
                self.faces.cache.clear();
                self.request();
            }
            WindowEvent::ScaleFactorChanged { .. } => {
                self.faces.cache.clear();
                self.request();
            }
            WindowEvent::Occluded(hidden) => {
                self.occluded = hidden;
                self.request();
            }
            WindowEvent::CursorMoved {
                position: PhysicalPosition { x, y },
                ..
            } => {
                self.pointer = [x as f32, y as f32];
                if self.setup_down.is_some() {
                    self.request();
                }
                if let Some(origin) = self.drag_origin {
                    if self.drag_preview().is_some() {
                        let prior = self.model.selected;
                        self.model.selected = Some(origin);
                        self.selection_changed(prior, self.pointer_down);
                        if self.lift_started.is_none() {
                            self.lift_started = Some(Instant::now());
                            if self.sound {
                                sound::play(sound::GameCue::Lift);
                            }
                        }
                    }
                    self.request();
                }
            }
            WindowEvent::MouseInput {
                state,
                button: MouseButton::Left,
                ..
            } => match state {
                ElementState::Pressed => self.begin_pointer(),
                ElementState::Released => self.release_pointer(),
            },
            WindowEvent::ModifiersChanged(modifiers) => self.modifiers = modifiers.state(),
            WindowEvent::KeyboardInput { event, .. }
                if event.state == ElementState::Pressed && !event.repeat =>
            {
                if let PhysicalKey::Code(key) = event.physical_key {
                    if !self.edit_start_key(key, event.text.as_deref()) {
                        self.keyboard(key);
                    }
                }
            }
            WindowEvent::RedrawRequested => {
                if let Err(e) = self.redraw() {
                    eprintln!("{e}");
                    self.fatal = Some(e);
                    event_loop.exit();
                }
            }
            _ => {}
        }
    }
    fn user_event(&mut self, _event_loop: &ActiveEventLoop, event: accesskit_winit::Event) {
        if self
            .window
            .as_ref()
            .is_none_or(|w| w.id() != event.window_id)
        {
            return;
        }
        match event.window_event {
            accesskit_winit::WindowEvent::InitialTreeRequested => {
                self.a11y_active = true;
                if self.hits.is_empty() {
                    if let Some(w) = self.window.as_ref() {
                        let size = w.inner_size();
                        let dpi = w.scale_factor();
                        let _ = self.render_canvas(size, dpi);
                    }
                }
                self.publish_accessibility();
                self.request();
            }
            accesskit_winit::WindowEvent::ActionRequested(request) => {
                self.accessibility_action(request)
            }
            accesskit_winit::WindowEvent::AccessibilityDeactivated => self.a11y_active = false,
        }
    }
    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        let now = Instant::now();
        if now >= self.tick {
            self.tick = now
                + Duration::from_millis(
                    if !self.model.home
                        && self.model.review.is_none()
                        && (self.model.machine_turn() || self.model.hint_pending())
                    {
                        50
                    } else if self.occluded {
                        1000
                    } else {
                        200
                    },
                );
            if self.retry_frame {
                self.request();
            }
            let before = self.model.co_up_state().map(|s| s.snapshot.clone());
            match self.model.refresh() {
                Ok(true) => {
                    if before.is_some() {
                        self.co_up_feedback(before.as_ref(), None);
                    }
                    self.request();
                }
                Err(e) => {
                    self.model.message = e.to_string();
                    self.request();
                }
                Ok(false) => {}
            }
            let prior = self.model.snapshot().cloned();
            // Keep committed transit/settle feedback intact before the next move.
            if self.animation.is_none() {
                match self.model.poll_engine() {
                    Ok(true) => {
                        if let Some(prior) = prior {
                            self.move_feedback(&prior, None);
                        }
                        self.request();
                    }
                    Ok(false) => {}
                    Err(error) => {
                        self.model.message = error.to_string();
                        self.request();
                    }
                }
            }
        }
        self.prune_co_up_feedback();
        let transit = self
            .animation
            .as_ref()
            .is_some_and(|fx| fx.started.elapsed() < fx.duration());
        let flip = self
            .co_up_fx
            .as_ref()
            .is_some_and(|fx| fx.started.elapsed() < fx.duration());
        let mut ended = false;
        if !transit && self.animation.take().is_some() {
            ended = true;
        }
        if !flip && self.co_up_fx.take().is_some() {
            ended = true;
        }
        let motion = transit || flip;
        if ended {
            if !motion {
                self.co_up_motion_key = None;
                if let Some(cue) = self.pending_cue.take() {
                    if self.sound {
                        sound::play(cue);
                    }
                }
            }
            self.request();
        }
        let material_motion = !self.reduced_motion
            && (self.pointer_time.is_some_and(|t| {
                t.elapsed().as_millis() < if self.pressed.is_some() { 420 } else { 190 }
            }) || self
                .select_fx
                .is_some_and(|(_, t, _)| t.elapsed().as_millis() < 190)
                || self
                    .off_fx
                    .is_some_and(|(_, t, _)| t.elapsed().as_millis() < 170)
                || self
                    .button_release
                    .is_some_and(|(_, t, _)| t.elapsed().as_millis() < 170));
        if self.material_was_moving && !material_motion {
            self.request();
        }
        self.material_was_moving = material_motion;
        if !material_motion && self.button_release.take().is_some() {
            self.request();
        }
        if !material_motion && self.off_fx.take().is_some() {
            self.request();
        }
        if motion
            || material_motion
            || self.drag_preview().is_some_and(|_| {
                self.lift_started
                    .is_some_and(|t| t.elapsed() < Duration::from_millis(90))
            })
        {
            self.request();
            event_loop.set_control_flow(ControlFlow::WaitUntil(
                self.tick.min(now + Duration::from_millis(16)),
            ));
        } else {
            event_loop.set_control_flow(ControlFlow::WaitUntil(self.tick));
        }
    }
}
fn system_font(name: &str) -> Option<Font> {
    let root = std::env::var_os("WINDIR")?;
    let bytes = std::fs::read(PathBuf::from(root).join("Fonts").join(name)).ok()?;
    Font::from_bytes(bytes, FontSettings::default()).ok()
}
fn font() -> Result<Font, Box<dyn std::error::Error>> {
    if let Some(f) = system_font("segoeui.ttf") {
        return Ok(f);
    }
    Ok(Font::from_bytes(
        include_bytes!("../../../assets/brand/fonts/Inter-Regular.ttf").as_slice(),
        FontSettings::default(),
    )?)
}
fn heading_font() -> Result<Font, Box<dyn std::error::Error>> {
    Ok(Font::from_bytes(
        include_bytes!("../../../assets/brand/fonts/DichTranSerifTitle-Bold.otf").as_slice(),
        FontSettings::default(),
    )?)
}
fn number_font() -> Result<Font, Box<dyn std::error::Error>> {
    if let Some(f) = system_font("seguisb.ttf") {
        return Ok(f);
    }
    Ok(Font::from_bytes(
        include_bytes!("../../../assets/brand/fonts/Inter-Medium.ttf").as_slice(),
        FontSettings::default(),
    )?)
}
fn database() -> Result<PathBuf, Box<dyn std::error::Error>> {
    let args = std::env::args_os().skip(1).collect::<Vec<_>>();
    if let [flag, path] = args.as_slice() {
        if flag == "--db" {
            return Ok(PathBuf::from(path));
        }
    }
    if !args.is_empty() {
        return Err("Dich-Tran [--db <path>]".into());
    }
    let base = std::env::var_os("LOCALAPPDATA")
        .or_else(|| std::env::var_os("XDG_DATA_HOME"))
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|p| PathBuf::from(p).join(".local/share")))
        .ok_or("missing data folder")?;
    let dir = base.join("Dich-Tran");
    std::fs::create_dir_all(&dir)?;
    Ok(dir.join("games.sqlite3"))
}
impl App {
    fn new(
        model: GameModel,
        metrics: Option<std::io::BufWriter<std::fs::File>>,
    ) -> Result<Self, Box<dyn std::error::Error>> {
        let orientation = if model.human_side() == Some(Side::Black) {
            Orientation::BlackBelow
        } else {
            Orientation::RedBelow
        };
        Ok(App {
            model,
            font: font()?,
            heading: heading_font()?,
            numbers: number_font()?,
            brand: Brand::load()?,
            window: None,
            gpu: None,
            accessibility: None,
            a11y_active: false,
            proxy: None,
            board: BoardPainter::default(),
            ambient: None,
            faces: Faces::default(),
            orientation,
            dark_glaze: false,
            pointer: [0., 0.],
            pointer_down: None,
            pointer_time: None,
            animation: None,
            co_up_fx: None,
            co_up_motion_key: None,
            co_up_notice: None,
            pressed: None,
            drag_origin: None,
            select_fx: None,
            off_fx: None,
            button_release: None,
            pending_cue: None,
            lift_started: None,
            material_was_moving: false,
            focus: None,
            focus_button: None,
            hits: Vec::new(),
            occluded: false,
            confirm_resign: false,
            draw_dialog: false,
            draw_shown_offer: None,
            drawer_open: false,
            coordinates: false,
            reduced_motion: false,
            sound: true,
            show_rules: false,
            start_draft: StartDraft::default(),
            start_edit: None,
            setup_geo: None,
            setup_selected: None,
            setup_focus: None,
            setup_down: None,
            editing_start_text: false,
            edit_select_all: false,
            modifiers: ModifiersState::empty(),
            tick: Instant::now(),
            fatal: None,
            retry_frame: false,
            metrics,
            started: Instant::now(),
        })
    }
}
fn run() -> Result<(), Box<dyn std::error::Error>> {
    use std::io::Write;
    let metrics = std::env::var_os("DT_FRAME_LOG")
        .map(|path| -> Result<_, std::io::Error> {
            let mut file = std::io::BufWriter::new(std::fs::File::create(path)?);
            writeln!(
                file,
                "elapsed_us,cpu_submit_us,dragging,presented,width,height"
            )?;
            Ok(file)
        })
        .transpose()?;
    let model = GameModel::open(&database()?)?;
    let event_loop = EventLoop::<accesskit_winit::Event>::with_user_event().build()?;
    let mut app = App::new(model, metrics)?;
    app.proxy = Some(event_loop.create_proxy());
    event_loop.run_app(&mut app)?;
    if let Some(fatal) = app.fatal {
        return Err(fatal.into());
    }
    Ok(())
}
fn main() {
    if let Err(e) = run() {
        eprintln!("Dịch Trận: {e}");
        std::process::exit(1);
    }
}

#[cfg(test)]
mod view_tests {
    use super::*;
    #[test]
    fn duel_board_is_centered_at_six_scales_and_two_orientations() {
        for dpi in [1., 1.25, 1.5, 1.75, 2., 3.] {
            for orientation in [Orientation::RedBelow, Orientation::BlackBelow] {
                let size = PhysicalSize::new((1100. * dpi) as u32, (720. * dpi) as u32);
                let l = Layout::new(size, dpi, orientation).unwrap();
                let bounds = l.geo.bounds();
                assert!((bounds.center()[0] - size.width as f32 / 2.).abs() < 1.);
                assert!(
                    bounds.y > 100. * l.scale
                        && bounds.y + bounds.height < size.height as f32 - 90. * l.scale
                );
            }
        }
    }
    #[test]
    fn tournament_keyboard_u_is_disabled_and_cxa_keeps_rapid_and_blitz_choices() {
        let temp = std::env::temp_dir().join(format!(
            "dt-keys-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir(&temp).unwrap();
        {
            let mut app =
                App::new(GameModel::open(&temp.join("rules.sqlite")).unwrap(), None).unwrap();
            for (rule, time_choice, expected) in [
                (Click::Wxf, Click::Rapid, TimeControl::RAPID),
                (Click::Cxa, Click::Blitz, TimeControl::BLITZ),
                (Click::Cxa, Click::Rapid, TimeControl::RAPID),
            ] {
                app.action(Click::Home);
                app.action(time_choice);
                app.action(rule);
                assert_eq!(app.model.time, expected);
                app.action(time_choice);
                assert_eq!(app.model.time, expected);
                app.action(Click::New);
                assert_eq!(
                    app.model.live.as_ref().unwrap().setup.control,
                    Some(expected)
                );
                let mv = "h2e2".parse::<dt_protocol::Move>().unwrap();
                app.model.intent(Action::Move { mv }).unwrap();
                let before = app.model.snapshot().unwrap().clone();
                app.drawer_open = false;
                app.keyboard(KeyCode::KeyU);
                assert_eq!(app.model.snapshot().unwrap(), &before);
                app.action(Click::Undo);
                assert_eq!(app.model.snapshot().unwrap(), &before);
                app.drawer_open = true;
                app.render_canvas(PhysicalSize::new(1100, 720), 1.).unwrap();
                assert!(!app.hits.iter().any(|h| h.action == Click::Undo));
                app.keyboard(KeyCode::KeyU);
                assert_eq!(app.model.snapshot().unwrap(), &before);
                app.drawer_open = false;
            }
        }
        std::fs::remove_dir_all(temp).unwrap();
    }
    #[test]
    fn start_editor_real_actions_and_layout() {
        let temp = std::env::temp_dir().join(format!(
            "dt-start-ui-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir(&temp).unwrap();
        {
            let mut app =
                App::new(GameModel::open(&temp.join("games.sqlite")).unwrap(), None).unwrap();
            app.action(Click::StartEditor);
            app.action(Click::StartPieces);
            for (w, h) in [(1100, 720), (760, 520), (620, 450)] {
                app.render_canvas(PhysicalSize::new(w, h), 1.).unwrap();
                let hits = &app.hits;
                for (i, a) in hits.iter().enumerate() {
                    assert!(
                        a.rect.x >= 0.
                            && a.rect.y >= 0.
                            && a.rect.x + a.rect.width <= w as f32
                            && a.rect.y + a.rect.height <= h as f32
                    );
                    for b in hits.iter().skip(i + 1) {
                        assert!(
                            a.rect.x + a.rect.width <= b.rect.x
                                || b.rect.x + b.rect.width <= a.rect.x
                                || a.rect.y + a.rect.height <= b.rect.y
                                || b.rect.y + b.rect.height <= a.rect.y,
                            "{:?} intersects {:?}",
                            a.action,
                            b.action
                        );
                    }
                }
            }
            if let Some(dir) = std::env::var_os("DT_START_EVIDENCE_DIR") {
                let dir = PathBuf::from(dir);
                std::fs::create_dir_all(&dir).unwrap();
                for (action, name) in [
                    (Click::StartPieces, "chap-quan"),
                    (Click::StartMoves, "chap-nuoc"),
                    (Click::StartFen, "co-the"),
                ] {
                    app.action(action);
                    app.render_canvas(PhysicalSize::new(1100, 720), 1.)
                        .unwrap()
                        .save_png(dir.join(format!("{name}.png")))
                        .unwrap();
                }
                app.action(Click::StartPieces);
            }
            app.action(Click::StartFirstBlack);
            app.action(Click::StartClear);
            app.action(Click::StartText);
            assert!(app.edit_start_key(KeyCode::KeyB, Some("b0 h0")));
            app.action(Click::StartApply);
            assert!(app.start_edit.is_none());
            app.action(Click::New);
            assert_eq!(app.model.snapshot().unwrap().turn, Side::Black);
            assert_eq!(app.model.snapshot().unwrap().board.cells()[82], 0);
            app.action(Click::Home);
            app.action(Click::StartEditor);
            app.action(Click::StartFen);
            app.action(Click::StartClear);
            app.action(Click::StartText);
            app.edit_start_key(KeyCode::Digit9, Some("9 w"));
            app.action(Click::StartApply);
            assert!(app.start_edit.is_some());
            assert!(!app.model.message.is_empty());
            app.action(Click::StartCancel);
            assert_eq!(app.start_draft.mode, Mode::Pieces);
        }
        std::fs::remove_dir_all(temp).unwrap();
    }
    #[test]
    fn draw_modal_requires_fresh_offer_and_paused_resume() {
        let temp = std::env::temp_dir().join(format!(
            "dt-draw-ui-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir(&temp).unwrap();
        {
            let mut app =
                App::new(GameModel::open(&temp.join("draw.sqlite")).unwrap(), None).unwrap();
            let size = PhysicalSize::new(1100, 720);
            app.action(Click::New);
            app.action(Click::DrawPanel);
            app.render_canvas(size, 1.).unwrap();
            assert!(app.hits.iter().any(|h| h.action == Click::DrawOffer));
            assert!(!app.hits.iter().any(|h| h.action == Click::DrawAccept));
            app.action(Click::DrawOffer);
            let offered = app.render_canvas(size, 1.).unwrap();
            assert!(app
                .hits
                .iter()
                .any(|h| h.action == Click::DrawAccept && h.label == "Đen đồng ý hòa"));
            app.model.intent(Action::Pause {}).unwrap();
            let before = app.model.snapshot().unwrap().clone();
            app.action(Click::DrawAccept);
            assert_eq!(app.model.snapshot().unwrap(), &before);
            let paused = app.render_canvas(size, 1.).unwrap();
            assert!(!app.hits.iter().any(|h| h.action == Click::DrawAccept));
            assert!(app.hits.iter().any(|h| h.action == Click::Pause));
            app.action(Click::Pause);
            // Cannot answer stale visual state after Resume before repaint.
            let before = app.model.snapshot().unwrap().clone();
            app.action(Click::DrawAccept);
            assert_eq!(app.model.snapshot().unwrap(), &before);
            app.render_canvas(size, 1.).unwrap();
            app.action(Click::DrawAccept);
            assert!(!app.draw_dialog);
            assert_eq!(app.model.snapshot().unwrap().winner, Some(Winner::Draw));
            let finished = app.render_canvas(size, 1.).unwrap();
            if let Some(dir) = std::env::var_os("DT_DRAW_EVIDENCE_DIR") {
                let dir = PathBuf::from(dir);
                std::fs::create_dir_all(&dir).unwrap();
                for (frame, name) in [
                    (offered, "draw-offered"),
                    (paused, "draw-paused"),
                    (finished, "draw-finished"),
                ] {
                    frame.save_png(dir.join(format!("{name}.png"))).unwrap();
                }
            }
        }
        std::fs::remove_dir_all(temp).unwrap();
    }
    #[test]
    fn setup_board_direct_click_restore_select_drag_and_undo() {
        let temp = std::env::temp_dir().join(format!(
            "dt-start-direct-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir(&temp).unwrap();
        {
            let mut app =
                App::new(GameModel::open(&temp.join("games.sqlite")).unwrap(), None).unwrap();
            app.sound = false;
            let size = PhysicalSize::new(1100, 720);
            let small = PhysicalSize::new(760, 520);
            let square = |s: &str| Square::from_index(dt_rules::parse_square(s).unwrap()).unwrap();
            let click = |app: &mut App, sq: Square| {
                app.pointer = app.setup_geo.unwrap().point(sq);
                app.begin_pointer();
                app.release_pointer();
            };
            let drag = |app: &mut App, from: Square, to: Square| {
                let geo = app.setup_geo.unwrap();
                app.pointer = geo.point(from);
                app.begin_pointer();
                app.pointer = geo.point(to);
                app.release_pointer();
            };
            let out = std::env::var_os("DT_DIRECT_EVIDENCE_DIR").map(PathBuf::from);
            if let Some(dir) = &out {
                std::fs::create_dir_all(dir).unwrap();
            }
            let save = |app: &mut App, name: &str| {
                let frame = app.render_canvas(size, 1.).unwrap();
                if let Some(dir) = &out {
                    frame.save_png(dir.join(format!("{name}.png"))).unwrap();
                }
            };
            app.action(Click::StartEditor);
            app.action(Click::StartPieces);
            app.render_canvas(small, 1.).unwrap();
            let geo = app.setup_geo.unwrap();
            assert!(geo.bounds().width > 150.);
            click(&mut app, square("b0"));
            assert!(app
                .start_edit
                .as_ref()
                .unwrap()
                .board_draft()
                .unwrap()
                .removed
                .contains(&square("b0")));
            let ui =
                app.accessibility_tree(&Layout::new(small, 1., Orientation::RedBelow).unwrap());
            assert!(ui.nodes.iter().any(|(_, node)| node
                .label()
                .is_some_and(|s| s.contains("đã bỏ quân, khôi phục"))));
            app.accessibility_action(accesskit::ActionRequest {
                action: accesskit::Action::Click,
                target_tree: accesskit::TreeId::ROOT,
                target_node: accesskit::NodeId(100 + square("b0").index() as u64),
                data: None,
            });
            assert!(app.start_edit.as_ref().unwrap().pieces.is_empty());
            click(&mut app, square("e0"));
            assert!(app.start_edit.as_ref().unwrap().pieces.is_empty());
            click(&mut app, square("b0"));
            click(&mut app, square("h0"));
            save(&mut app, "direct-pieces");
            app.action(Click::StartApply);
            app.action(Click::New);
            assert_eq!(app.model.snapshot().unwrap().board.cells()[82], 0);
            app.action(Click::Home);
            app.action(Click::StartEditor);
            app.action(Click::StartMoves);
            app.action(Click::StartPresetThree);
            app.render_canvas(size, 1.).unwrap();
            click(&mut app, square("h2"));
            assert_eq!(app.setup_selected, Some(square("h2")));
            assert!(app
                .start_edit
                .as_ref()
                .unwrap()
                .board_draft()
                .unwrap()
                .legal
                .contains(&"h2e2".parse().unwrap()));
            save(&mut app, "direct-move-selected");
            click(&mut app, square("e2"));
            drag(&mut app, square("h0"), square("g2"));
            assert_eq!(app.start_edit.as_ref().unwrap().moves, "h2e2 h0g2");
            drag(&mut app, square("i0"), square("h0"));
            assert_eq!(app.start_edit.as_ref().unwrap().moves, "h2e2 h0g2 i0h0");
            save(&mut app, "direct-moves-complete");
            app.action(Click::StartUndoMove);
            assert!(app.start_edit.as_ref().unwrap().start().is_err());
            drag(&mut app, square("i0"), square("h0"));
            app.action(Click::StartApply);
            app.action(Click::New);
            assert_eq!(app.model.snapshot().unwrap().turn, Side::Black);
            assert_eq!(app.model.snapshot().unwrap().ply, 0);
            assert!(app.model.snapshot().unwrap().history.is_empty());
            let frame = app.render_canvas(size, 1.).unwrap();
            if let Some(dir) = &out {
                frame.save_png(dir.join("new-porcelain-live.png")).unwrap();
            }
        }
        std::fs::remove_dir_all(temp).unwrap();
    }
    #[test]
    fn real_app_renderer_home_live_review_small_window() {
        let temp = std::env::temp_dir().join(format!(
            "dt-view-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir(&temp).unwrap();
        let mut app =
            App::new(GameModel::open(&temp.join("games.sqlite3")).unwrap(), None).unwrap();
        let size = PhysicalSize::new(1100, 720);
        let out = std::env::var_os("DT_RENDER_EVIDENCE_DIR").map(PathBuf::from);
        if let Some(path) = &out {
            std::fs::create_dir_all(path).unwrap();
        }
        let save = |frame: &Canvas, name: &str| {
            if let Some(path) = &out {
                frame.save_png(path.join(format!("{name}.png"))).unwrap();
            }
        };
        let home = app.render_canvas(size, 1.).unwrap();
        save(&home, "home");
        assert!(app.hits.iter().any(|b| b.action == Click::New));
        app.action(Click::New);
        let h2 = "h2e2".parse::<dt_protocol::Move>().unwrap().from();
        app.model.choose(h2).unwrap();
        assert_eq!(app.model.selected, Some(h2));
        let selected = app.render_canvas(size, 1.).unwrap();
        save(&selected, "cannon-h2");
        if let Some(path) = &out {
            // Controlled presentation timestamps, using real App::render_canvas;
            // no Windows runtime or FPS claims. Frames prove changing surface.
            let sequence = path.join("motion");
            std::fs::create_dir_all(&sequence).unwrap();
            let capture = |app: &mut App, n: usize| {
                app.render_canvas(size, 1.)
                    .unwrap()
                    .save_png(sequence.join(format!("{n:03}.png")))
                    .unwrap();
            };
            app.model.selected = None;
            app.select_fx = None;
            capture(&mut app, 0);
            let layout = Layout::new(size, 1., Orientation::RedBelow).unwrap();
            let center = layout.geo.point(h2);
            let touch = [center[0] - 10., center[1] - 11.];
            app.drag_origin = Some(h2);
            app.pointer_down = Some(touch);
            app.pointer = touch;
            for n in 1..=6 {
                app.pointer_time = Some(Instant::now() - Duration::from_millis(n as u64 * 32));
                capture(&mut app, n);
            }
            app.drag_origin = None;
            app.pointer_down = None;
            app.pointer_time = None;
            app.model.selected = Some(h2);
            for n in 7..=12 {
                app.select_fx = Some((
                    h2,
                    Instant::now() - Duration::from_millis((n - 7) as u64 * 38),
                    [0.27, 0.24],
                ));
                capture(&mut app, n);
            }
            app.select_fx = None;
            let target = "h2e2".parse::<dt_protocol::Move>().unwrap().to();
            let destination = layout.geo.point(target);
            app.drag_origin = Some(h2);
            app.pointer_down = Some(touch);
            for n in 13..=24 {
                let t = (n - 12) as f32 / 12.;
                app.pointer = [
                    center[0] + (destination[0] - center[0]) * t,
                    center[1] + (destination[1] - center[1]) * t,
                ];
                app.pointer_time =
                    Some(Instant::now() - Duration::from_millis(((n - 12) * 20) as u64));
                app.lift_started = app.pointer_time;
                capture(&mut app, n);
            }
            app.drag_origin = None;
            app.pointer_time = None;
            app.lift_started = None;
            app.pointer_down = None;
            // Render landing over an immutable fixture, temporarily use the
            // model's actual committed move then undo through real host.
            app.model.choose(target).unwrap();
            for n in 25..=27 {
                app.animation = Some(MoveFx {
                    from: h2,
                    to: target,
                    started: Instant::now() - Duration::from_millis(((n - 25) * 30) as u64),
                    drop_point: Some(destination),
                });
                capture(&mut app, n);
            }
            app.animation = None;
            capture(&mut app, 28);
            for (name, cue) in [
                ("touch", sound::GameCue::Touch),
                ("lift", sound::GameCue::Lift),
                ("drop", sound::GameCue::Move),
            ] {
                std::fs::write(sequence.join(format!("{name}.wav")), sound::wave(cue)).unwrap();
            }
            // Use a clean fixture for subsequent exact rev assertions.
            app = App::new(
                GameModel::open(&temp.join("preview-reset.sqlite3")).unwrap(),
                None,
            )
            .unwrap();
            app.action(Click::New);
            app.model.choose(h2).unwrap();
            let _ = app.render_canvas(size, 1.).unwrap();
        }
        let layout = Layout::new(size, 1., Orientation::RedBelow).unwrap();
        let tree = app.accessibility_tree(&layout);
        assert!(tree.nodes.iter().any(|(_, node)| node
            .label()
            .is_some_and(|s| s.contains("Đỏ Pháo, ô h2") && s.contains("đã chọn"))));
        assert!(!app.hits.iter().any(|b| b.action == Click::Undo));
        app.model.choose(h2).unwrap();
        assert_eq!(app.model.selected, None);
        for mv in ["h2e2", "h7e7", "b0c2", "b9c7"] {
            let mv: dt_protocol::Move = mv.parse().unwrap();
            app.model.choose(mv.from()).unwrap();
            app.model.choose(mv.to()).unwrap();
        }
        assert_eq!(app.model.snapshot().unwrap().rev, 4);
        let live = app.render_canvas(size, 1.).unwrap();
        save(&live, "live");
        app.action(Click::Previous);
        app.action(Click::Previous);
        assert_eq!(app.model.review, Some(2));
        let review = app.render_canvas(size, 1.).unwrap();
        save(&review, "review");
        assert_eq!(app.model.snapshot().unwrap().rev, 4);
        app.action(Click::Live);
        app.action(Click::Pause);
        let small = app.render_canvas(PhysicalSize::new(760, 520), 1.).unwrap();
        save(&small, "small-paused");
        assert!(app.hits.iter().any(|h| h.action == Click::Drawer));
        app.action(Click::Drawer);
        let drawer = app.render_canvas(PhysicalSize::new(760, 520), 1.).unwrap();
        save(&drawer, "small-drawer");
        assert!(app.hits.iter().all(|h| h.rect.x >= 0.
            && h.rect.y >= 0.
            && h.rect.x + h.rect.width <= 760.
            && h.rect.y + h.rect.height <= 520.));
        drop(app);
        std::fs::remove_dir_all(temp).unwrap();
    }
    #[test]
    fn co_up_app_real_host_board_flip_review_accessibility_and_reopen() {
        use accesskit::{Action as AAction, NodeId};
        use dt_protocol::co_up::{CoUpBoard, Viewer};
        let temp = std::env::temp_dir().join(format!(
            "dt-co-up-app-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir(&temp).unwrap();
        let db = temp.join("co-up.sqlite3");
        let size = PhysicalSize::new(1100, 720);
        let evidence = std::env::var_os("DT_CO_UP_EVIDENCE_DIR").map(PathBuf::from);
        if let Some(path) = &evidence {
            std::fs::create_dir_all(path).unwrap();
        }
        let save = |frame: &Canvas, name: &str| {
            if let Some(path) = &evidence {
                frame.save_png(path.join(format!("{name}.png"))).unwrap();
            }
        };
        let sq = |coord: &str| {
            format!("{coord}{}", if coord == "a0" { "a1" } else { "a0" })
                .parse::<Move>()
                .unwrap()
                .from()
        };
        let first = sq("b2");
        let target = sq("e2");
        let id;
        let committed;
        {
            let mut app = App::new(GameModel::open(&db).unwrap(), None).unwrap();
            app.sound = false;
            app.render_canvas(size, 1.).unwrap();
            assert!(app.hits.iter().any(|h| h.action == Click::CoUp));
            app.action(Click::CoUp);
            let home = app.render_canvas(size, 1.).unwrap();
            save(&home, "co-up-home");
            assert!(!app.hits.iter().any(|h| h.action == Click::StartEditor));
            let small_home = app.render_canvas(PhysicalSize::new(760, 520), 1.).unwrap();
            save(&small_home, "co-up-home-small");
            assert!(app.hits.iter().all(|h| h.rect.x >= 0.
                && h.rect.y >= 0.
                && h.rect.x + h.rect.width <= 760.
                && h.rect.y + h.rect.height <= 520.));
            app.action(Click::New);
            let opening = app.model.co_up_state().unwrap().snapshot.clone();
            assert_eq!(opening.viewer, Viewer::Public);
            assert_eq!(opening.board, CoUpBoard::initial());
            assert_eq!(opening.turn, Side::Red);
            assert!(app.model.snapshot().is_none());
            id = opening.match_id.clone();
            let frame = app.render_canvas(size, 1.).unwrap();
            save(&frame, "co-up-opening");
            assert!(!app
                .hits
                .iter()
                .any(|h| h.action == Click::DrawPanel || h.action == Click::Undo));
            let geo = Layout::new(size, 1., app.orientation).unwrap().geo;
            assert_eq!(
                App::hit_cells(
                    geo,
                    opening.board.cells(),
                    app.orientation,
                    geo.point(first)
                ),
                Some(first)
            );
            app.focus = Some(first);
            app.keyboard(KeyCode::Enter);
            assert_eq!(app.model.selected, Some(first));
            assert_eq!(app.model.co_up_state().unwrap().snapshot.rev, 0);
            let layout = Layout::new(size, 1., app.orientation).unwrap();
            let tree = app.accessibility_tree(&layout);
            let square_node = |sq: Square| NodeId(100 + sq.index() as u64);
            assert_eq!(tree.focus, square_node(first));
            assert!(tree.nodes.iter().any(|(id, node)| *id == square_node(first)
                && node.label() == Some("Đỏ Quân úp, ô b2, đã chọn")
                && node.supports_action(AAction::Click)));
            assert!(tree
                .nodes
                .iter()
                .any(|(id, node)| *id == square_node(target)
                    && node.label().is_some_and(|s| s.contains("đích hợp lệ"))));
            app.focus = Some(target);
            app.keyboard(KeyCode::Enter);
            let moved = app.model.co_up_state().unwrap().snapshot.clone();
            assert_eq!(moved.ply, 1);
            let cue = app.co_up_notice.as_ref().unwrap().clone();
            assert!(cue.matches_snapshot(&moved));
            assert!(app.co_up_fx.as_ref().unwrap().cue.matches_snapshot(&moved));
            assert!(app.animation.is_some());
            // Fixed presentation phases from the actual committed Host ply.
            // One timestamp per frame avoids CPU-side composition stretching
            // the pose. This is a code-render preview, not Windows runtime.
            let started = app.co_up_fx.as_ref().unwrap().started;
            let transit_duration = app.co_up_fx.as_ref().unwrap().transit;
            let transit = app
                .render_canvas_at(size, 1., started + Duration::from_millis(35))
                .unwrap();
            save(&transit, "co-up-transit");
            app.animation = None;
            let early = app
                .render_canvas_at(
                    size,
                    1.,
                    started + transit_duration + Duration::from_millis(35),
                )
                .unwrap();
            save(&early, "co-up-flip-early");
            let late = app
                .render_canvas_at(
                    size,
                    1.,
                    started + transit_duration + Duration::from_millis(155),
                )
                .unwrap();
            save(&late, "co-up-flip-late");
            assert!(
                transit.rgba() != early.rgba(),
                "transit and early flip must differ"
            );
            assert!(
                early.rgba() != late.rgba(),
                "covered and revealed flip phases must differ"
            );
            let tree = app.accessibility_tree(&layout);
            assert_eq!(
                tree.nodes
                    .iter()
                    .filter(
                        |(id, n)| *id == NodeId(4) && n.label() == Some(cue.announcement.as_str())
                    )
                    .count(),
                1
            );
            app.action(Click::ReducedMotion);
            assert!(app.co_up_fx.is_none() && app.animation.is_none());
            assert!(app.model.take_co_up_reveal().is_none());
            // Drag enters the same shared App path as mouse release, with
            // the real black cannon capture accepted by the Host.
            let from = sq("h7");
            let to = sq("h0");
            app.board_intent(to, Some((from, geo.point(to))));
            let state = app.model.co_up_state().unwrap().snapshot.clone();
            assert_eq!(state.ply, 2);
            assert!(state.plies[1].captured.unwrap().was_dark);
            assert!(state.plies[1].captured.unwrap().piece.is_none());
            assert!(app.co_up_notice.as_ref().unwrap().matches_snapshot(&state));
            assert!(app.co_up_fx.is_none() && app.animation.is_none());
            let frame = app.render_canvas(size, 1.).unwrap();
            save(&frame, "co-up-public-capture");
            app.action(Click::Drawer);
            let drawer = app.render_canvas(PhysicalSize::new(760, 520), 1.).unwrap();
            save(&drawer, "co-up-small-drawer");
            assert!(!app
                .hits
                .iter()
                .any(|h| h.action == Click::Undo || h.action == Click::DrawPanel));
            assert!(app.hits.iter().all(|h| h.rect.x >= 0.
                && h.rect.y >= 0.
                && h.rect.x + h.rect.width <= 760.
                && h.rect.y + h.rect.height <= 520.));
            app.action(Click::Previous);
            app.action(Click::Drawer);
            assert_eq!(app.model.review, Some(1));
            assert!(app.co_up_notice.is_none());
            assert_eq!(app.model.co_up_board().unwrap(), moved.board);
            app.action(Click::Flip);
            let reversed = Layout::new(size, 1., app.orientation).unwrap();
            let tree = app.accessibility_tree(&reversed);
            assert!(!tree.nodes.iter().any(|(id, _)| *id == NodeId(4)));
            assert_eq!(
                tree.nodes
                    .iter()
                    .filter(|(id, _)| (100..190).contains(&id.0))
                    .count(),
                90
            );
            assert!(tree
                .nodes
                .iter()
                .filter(|(id, _)| (100..190).contains(&id.0))
                .all(|(_, n)| !n.supports_action(AAction::Click)));
            assert!(tree
                .nodes
                .iter()
                .any(|(id, n)| *id == square_node(from) && n.label() == Some("Đen Quân úp, ô h7")));
            let reversed_frame = app.render_canvas(size, 1.).unwrap();
            save(&reversed_frame, "co-up-review-reversed");
            app.board_intent(sq("a3"), None);
            assert_eq!(app.model.co_up_state().unwrap().snapshot.rev, state.rev);
            app.action(Click::Live);
            assert!(app.co_up_notice.is_none());
            app.keyboard(KeyCode::KeyU);
            app.action(Click::DrawPanel);
            assert!(!app.draw_dialog);
            assert_eq!(app.model.co_up_state().unwrap().snapshot.rev, state.rev);
            app.action(Click::Pause);
            assert_eq!(app.model.match_status(), Some(Status::Paused));
            committed = app.model.co_up_state().unwrap().snapshot.clone();
        }
        {
            let mut app = App::new(GameModel::open(&db).unwrap(), None).unwrap();
            app.sound = false;
            assert!(!app.model.home);
            let loaded = &app.model.co_up_state().unwrap().snapshot;
            assert_eq!(loaded.match_id, id);
            assert_eq!(loaded.board, committed.board);
            assert_eq!(loaded.plies, committed.plies);
            assert_eq!(loaded.status, Status::Paused);
            assert!(app.co_up_notice.is_none() && app.co_up_fx.is_none());
            app.action(Click::Home);
            let saved_home = app.render_canvas(PhysicalSize::new(760, 520), 1.).unwrap();
            save(&saved_home, "co-up-home-saved-small");
            assert!(app.hits.iter().any(|h| h.action == Click::Continue));
            assert!(app.hits.iter().all(|h| h.rect.x >= 0.
                && h.rect.y >= 0.
                && h.rect.x + h.rect.width <= 760.
                && h.rect.y + h.rect.height <= 520.));
            app.action(Click::Continue);
            assert_eq!(app.model.match_status(), Some(Status::Paused));
            app.action(Click::Pause);
            assert_eq!(app.model.match_status(), Some(Status::Active));
            app.action(Click::Home);
            app.action(Click::Casual);
            app.action(Click::New);
            assert!(app.model.co_up_state().is_none());
            assert_eq!(app.model.snapshot().unwrap().ruleset, Ruleset::CasualV1);
            assert!(app.co_up_notice.is_none());
            app.board_intent(sq("h2"), None);
            app.board_intent(sq("e2"), None);
            assert_eq!(app.model.snapshot().unwrap().ply, 1);
            app.action(Click::Home);
            app.action(Click::CoUp);
            app.action(Click::New);
            assert_eq!(app.model.co_up_state().unwrap().snapshot.ply, 0);
            assert_ne!(app.model.co_up_state().unwrap().snapshot.match_id, id);
        }
        std::fs::remove_dir_all(temp).unwrap();
    }
    #[test]
    fn timed_engine_view_changes_cannot_make_machine_flag() {
        let root = std::env::temp_dir().join(format!(
            "dt-review-flag-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir(&root).unwrap();
        for (name, keyboard) in [("keyboard", true), ("drawer", false)] {
            let mut app = App::new(
                GameModel::open(&root.join(format!("{name}.sqlite"))).unwrap(),
                None,
            )
            .unwrap();
            app.sound = false;
            app.action(Click::VsEngine);
            app.action(Click::HumanBlack);
            app.action(Click::Easy);
            app.action(Click::Cxa);
            app.model.time = TimeControl {
                base_s: std::num::NonZeroU32::new(5).unwrap(),
                increment_s: 0,
            };
            app.action(Click::New);
            assert!(app.model.machine_clock_running());
            assert!(app.model.poll_engine().unwrap());
            let size = PhysicalSize::new(760, 520);
            if keyboard {
                app.keyboard(KeyCode::PageUp);
            } else {
                app.action(Click::Drawer);
                app.render_canvas(size, 1.).unwrap();
                assert!(app
                    .hits
                    .iter()
                    .all(|h| !matches!(h.action, Click::Previous | Click::Next | Click::Home)));
                let layout = Layout::new(size, 1., app.orientation).unwrap();
                let tree = app.accessibility_tree(&layout);
                assert!(tree.nodes.iter().all(|(_, node)| {
                    node.label()
                        .is_none_or(|label| !matches!(label, "Trước" | "Sau" | "Trang chủ"))
                }));
                // An out-of-date pointer/accessibility activation must still be safe.
                app.action(Click::Previous);
            }
            assert!(app.model.review.is_none());
            app.action(Click::Home);
            assert!(!app.model.home);
            app.action(Click::New);
            assert!(!app.model.home);
            let deadline = Instant::now() + Duration::from_secs(8);
            while app.model.snapshot().unwrap().ply == 0 {
                assert!(Instant::now() < deadline);
                app.model.refresh().unwrap();
                app.model.poll_engine().unwrap();
                assert_eq!(app.model.snapshot().unwrap().status, Status::Active);
                std::thread::sleep(Duration::from_millis(10));
            }
            assert_eq!(app.model.snapshot().unwrap().ply, 1);
            assert_eq!(app.model.snapshot().unwrap().turn, Side::Black);
            assert!(!app.model.machine_clock_running());
            assert!(app.model.live.as_ref().unwrap().clock.unwrap().red_ms > 0);
            if keyboard {
                app.keyboard(KeyCode::PageUp);
            } else {
                app.action(Click::Previous);
            }
            assert_eq!(app.model.review, Some(0));
            app.action(Click::Live);
            app.action(Click::Home);
            assert!(app.model.home);
        }
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn engine_app_home_black_below_real_machine_feedback_and_hint() {
        let temp = std::env::temp_dir().join(format!(
            "dt-engine-view-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir(&temp).unwrap();
        {
            let mut app =
                App::new(GameModel::open(&temp.join("games.sqlite")).unwrap(), None).unwrap();
            app.sound = false;
            let size = PhysicalSize::new(760, 520);
            let save = |frame: Canvas, name: &str| {
                if let Some(dir) = std::env::var_os("DT_ENGINE_EVIDENCE_DIR") {
                    let p = PathBuf::from(dir);
                    std::fs::create_dir_all(&p).unwrap();
                    frame.save_png(p.join(format!("{name}.png"))).unwrap();
                }
            };
            app.action(Click::VsEngine);
            app.action(Click::HumanBlack);
            app.action(Click::Easy);
            save(app.render_canvas(size, 1.).unwrap(), "engine-home-black");
            for a in [
                Click::New,
                Click::Local,
                Click::VsEngine,
                Click::HumanBlack,
                Click::HumanRed,
                Click::Easy,
                Click::Medium,
                Click::Hard,
                Click::StartEditor,
            ] {
                let hit = app.hits.iter().find(|hit| hit.action == a).unwrap();
                assert!(
                    hit.rect.x >= 0.
                        && hit.rect.x + hit.rect.width <= 760.
                        && hit.rect.y + hit.rect.height <= 520.
                );
            }
            app.action(Click::New);
            assert_eq!(app.orientation, Orientation::BlackBelow);
            let opening = app.model.snapshot().unwrap().clone();
            save(app.render_canvas(size, 1.).unwrap(), "engine-red-first");
            assert!(app.model.machine_turn());
            assert!(app.hits.iter().all(|h| h.action != Click::Hint));
            app.board_intent(opening.legal[0].from(), None);
            assert!(app.model.selected.is_none());
            let deadline = Instant::now() + Duration::from_secs(8);
            while app.model.snapshot().unwrap().ply == 0 {
                assert!(Instant::now() < deadline);
                app.model.refresh().unwrap();
                app.model.poll_engine().unwrap();
                std::thread::sleep(Duration::from_millis(10));
            }
            app.move_feedback(&opening, None);
            assert!(app.animation.is_some());
            save(app.render_canvas(size, 1.).unwrap(), "engine-real-move");
            app.animation = None;
            let prior = app.model.snapshot().unwrap().clone();
            app.action(Click::Hint);
            let deadline = Instant::now() + Duration::from_secs(8);
            while app.model.hint_move.is_none() {
                assert!(Instant::now() < deadline);
                app.model.poll_engine().unwrap();
                std::thread::sleep(Duration::from_millis(10));
            }
            assert_eq!(app.model.snapshot().unwrap(), &prior);
            save(app.render_canvas(size, 1.).unwrap(), "engine-hint");
            app.action(Click::Flip);
            assert_eq!(app.orientation, Orientation::BlackBelow);
            app.action(Click::Home);
            assert!(app.model.message.is_empty() && app.model.hint_move.is_none());
            save(app.render_canvas(size, 1.).unwrap(), "engine-home-saved");
            assert!(app.hits.iter().any(|h| h.action == Click::Continue));
            app.action(Click::Continue);
            assert_eq!(app.orientation, Orientation::BlackBelow);
        }
        std::fs::remove_dir_all(temp).unwrap();
    }
}
