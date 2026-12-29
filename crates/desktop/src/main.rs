#![deny(unsafe_code)]
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod a11y;
mod brand;
mod gpu;
mod model;
mod music;
mod notation;
mod sound;
mod starts;

use brand::Brand;
use dt_desktop::co_up_accessibility::RevealCue;
use dt_engine::Level;
use dt_host::TimeControl;
use dt_protocol::co_up::CoUpSnapshot;
use dt_protocol::{
    Action, Board, DrawAction, DrawOffer, Move, Ruleset, Side, Snapshot, Square, Status, Winner,
};
use dt_render::{
    BoardGeometry, BoardMaterial, BoardPainter, BoardView, Canvas, CoUpFlip, MaterialFace,
    MaterialPair, MaterialPart, MaterialResponse, Orientation, PieceMaterial, Rect, GOLD, INK,
    IVORY, JADE, MUTED, PIECE_CENTER_LIFT_FACTOR, PIECE_HIT_Y_FACTOR, PIECE_RADIUS_FACTOR,
};
use fontdue::{Font, FontSettings};
use gpu::Gpu;
use model::{clock_seconds, level_note, GameModel};
use starts::{Mode, StartDraft};
use std::{
    path::PathBuf,
    sync::Arc,
    time::{Duration, Instant},
};
use winit::{
    application::ApplicationHandler,
    dpi::{LogicalSize, PhysicalPosition, PhysicalSize},
    event::{ElementState, MouseButton, MouseScrollDelta, TouchPhase, WindowEvent},
    event_loop::{ActiveEventLoop, ControlFlow, EventLoop},
    keyboard::{KeyCode, ModifiersState, PhysicalKey},
    window::{CursorIcon, Icon, Window, WindowId},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Click {
    New,
    Continue,
    Home,
    HomeOptions,
    HomeSetupBack,
    Untimed,
    Standard,
    Rapid,
    Blitz,
    Casual,
    Wxf,
    Cxa,
    CoUp,
    Local,
    VsEngine,
    CoUpRival,
    QuickPlay,
    MachineOptions,
    AutoLevel,
    HumanRed,
    HumanBlack,
    Easy,
    Medium,
    Hard,
    Master,
    Hint,
    GameReview,
    ReviewRed,
    ReviewBlack,
    ReviewAnalyze,
    ReviewStop,
    ReviewPagePrev,
    ReviewPageNext,
    ReviewDetails(usize),
    ReviewDetailsBack,
    ReviewInspect(usize),
    Profile,
    ProfilePuzzle(usize),
    TrainingClose,
    PuzzleCatalog,
    PuzzleBack,
    PuzzlePagePrev,
    PuzzlePageNext,
    PuzzleFilter(Option<dt_protocol::puzzle::Difficulty>),
    PuzzleSelect(usize),
    PuzzleStart(usize),
    PuzzleSaved(usize),
    PuzzleIdea,
    PuzzleSubmit,
    PuzzleStudy,
    PuzzleConfirmAccept,
    PuzzleConfirmCancel,
    PuzzleRetry,
    PuzzleAnalyze,
    PuzzleStop,
    StudyPrevLine,
    StudyNextLine,
    StudyClose,
    Pause,
    Undo,
    Resign,
    Previous,
    Next,
    Live,
    Flip,
    Glaze,
    RoomLight,
    Materials,
    MaterialsClose,
    BoardChoice(BoardMaterial),
    PieceChoice(PieceMaterial),
    ConfirmResign,
    Rematch,
    CancelResign,
    Drawer,
    Coordinates,
    ReducedMotion,
    Sound,
    AudioOpen,
    AudioClose,
    CueVolume(i8),
    VoiceToggle,
    VoiceVolume(i8),
    MusicToggle,
    MusicVolume(i8),
    MusicNext,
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
impl Click {
    fn accessibility_id(self) -> u64 {
        match self {
            Self::New => 0,
            Self::Continue => 1,
            Self::HomeOptions => 150,
            Self::HomeSetupBack => 156,
            Self::MachineOptions => 157,
            Self::Untimed => 153,
            Self::QuickPlay => 154,
            Self::AutoLevel => 155,
            Self::Master => 158,
            Self::Home => 2,
            Self::Standard => 3,
            Self::Rapid => 4,
            Self::Blitz => 5,
            Self::Casual => 6,
            Self::Wxf => 7,
            Self::Cxa => 8,
            Self::CoUp => 9,
            Self::Local => 10,
            Self::VsEngine => 11,
            Self::CoUpRival => 178,
            Self::HumanRed => 12,
            Self::HumanBlack => 13,
            Self::Easy => 14,
            Self::Medium => 15,
            Self::Hard => 16,
            Self::Hint => 17,
            Self::Pause => 18,
            Self::Undo => 19,
            Self::Resign => 20,
            Self::Previous => 21,
            Self::Next => 22,
            Self::Live => 23,
            Self::Flip => 24,
            Self::Glaze => 25,
            Self::RoomLight => 173,
            Self::ConfirmResign => 26,
            Self::Rematch => 27,
            Self::CancelResign => 28,
            Self::Drawer => 29,
            Self::Coordinates => 30,
            Self::ReducedMotion => 31,
            Self::Sound => 32,
            Self::AudioOpen => 166,
            Self::AudioClose => 167,
            Self::CueVolume(delta) => {
                if delta < 0 {
                    168
                } else {
                    169
                }
            }
            Self::VoiceToggle => 170,
            Self::VoiceVolume(delta) => {
                if delta < 0 {
                    171
                } else {
                    172
                }
            }
            Self::MusicToggle => 174,
            Self::MusicVolume(delta) => {
                if delta < 0 {
                    175
                } else {
                    176
                }
            }
            Self::MusicNext => 177,
            Self::Rules => 33,
            Self::StartEditor => 34,
            Self::StartStandard => 35,
            Self::StartPieces => 36,
            Self::StartMoves => 37,
            Self::StartFen => 38,
            Self::StartGiverRed => 39,
            Self::StartGiverBlack => 40,
            Self::StartFirstDefault => 41,
            Self::StartFirstRed => 42,
            Self::StartFirstBlack => 43,
            Self::StartPresetTwo => 44,
            Self::StartPresetThree => 45,
            Self::StartText => 46,
            Self::StartClear => 47,
            Self::StartUndoMove => 48,
            Self::StartApply => 49,
            Self::StartCancel => 50,
            Self::DrawPanel => 51,
            Self::DrawOffer => 52,
            Self::DrawAccept => 53,
            Self::DrawDecline => 54,
            Self::DrawClose => 55,
            Self::GameReview => 140,
            Self::ReviewRed => 141,
            Self::ReviewBlack => 142,
            Self::ReviewAnalyze => 143,
            Self::ReviewStop => 144,
            Self::ReviewPagePrev => 145,
            Self::ReviewPageNext => 146,
            Self::Profile => 147,
            Self::TrainingClose => 148,
            Self::ReviewInspect(i) => 50_000 + i as u64,
            Self::ReviewDetails(i) => 70_000 + i as u64,
            Self::ReviewDetailsBack => 149,
            Self::ProfilePuzzle(i) => 60_000 + i as u64,
            Self::PuzzleCatalog => 100,
            Self::PuzzleBack => 101,
            Self::PuzzlePagePrev => 151,
            Self::PuzzlePageNext => 152,
            Self::PuzzleFilter(filter) => {
                162 + match filter {
                    None => 0,
                    Some(dt_protocol::puzzle::Difficulty::Easy) => 1,
                    Some(dt_protocol::puzzle::Difficulty::Medium) => 2,
                    Some(dt_protocol::puzzle::Difficulty::Hard) => 3,
                }
            }
            Self::PuzzleIdea => 102,
            Self::PuzzleSubmit => 103,
            Self::PuzzleStudy => 104,
            Self::PuzzleConfirmAccept => 160,
            Self::PuzzleConfirmCancel => 161,
            Self::PuzzleRetry => 105,
            Self::PuzzleAnalyze => 106,
            Self::PuzzleStop => 107,
            Self::StudyPrevLine => 108,
            Self::StudyNextLine => 109,
            Self::StudyClose => 110,
            Self::Materials => 130,
            Self::MaterialsClose => 131,
            Self::BoardChoice(m) => 40_000 + m as u64,
            Self::PieceChoice(m) => 41_000 + m as u64,
            Self::PuzzleSelect(i) => 30_000 + i as u64,
            Self::PuzzleStart(i) => 10_000 + i as u64,
            Self::PuzzleSaved(i) => 20_000 + i as u64,
        }
    }
}
#[derive(Clone)]
struct Hit {
    rect: Rect,
    action: Click,
    label: String,
}
#[derive(Clone, Copy)]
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
            x: 176. * s,
            y: 76. * s,
            width: w - 352. * s,
            height: h - 152. * s,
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
    daylight: bool,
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
    fn style(&self, part: MaterialPart, radius: f32, on: bool) -> MaterialFace {
        if self.daylight {
            let mut face = MaterialFace::lacquer(part, false, radius, on);
            face.accent = [165, 25, 15];
            return face;
        }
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
            let mut style = self.style(part, radius, on);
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
                self.style(part, key.radius as f32, on),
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
    material: PieceMaterial,
}
impl MoveFx {
    fn duration(&self) -> Duration {
        let (lift, travel, settle, _) = self.material.motion();
        Duration::from_millis(if self.drop_point.is_some() && self.from != self.to {
            settle
        } else {
            lift + travel + settle
        })
    }
    fn position(&self, geo: BoardGeometry, now: Instant) -> ([f32; 2], f32) {
        let from = self.drop_point.unwrap_or_else(|| geo.point(self.from));
        let to = geo.point(self.to);
        let ms = now.saturating_duration_since(self.started).as_secs_f32() * 1000.;
        let (raise, travel, settle, height) = self.material.motion();
        let (raise, travel, settle) = (raise as f32, travel as f32, settle as f32);
        // Click: lift first, travel at a held height, then settle. A
        // direct drag is already raised and has only the final set.
        let curve = |t: f32| {
            let t = t.clamp(0., 1.);
            t * t * (3. - 2. * t)
        };
        let transit_end = raise + travel;
        let (t, lift) = if self.drop_point.is_some() && self.from != self.to {
            let t = curve(ms / settle);
            (t, height * (1. - t))
        } else if self.drop_point.is_some() {
            let t = curve(ms / transit_end);
            (
                t,
                height * (1. - 0.28 * t) * (1. - curve((ms - transit_end) / settle)),
            )
        } else if ms < raise {
            (0., height * curve(ms / raise))
        } else if ms < transit_end {
            (curve((ms - raise) / travel), height)
        } else {
            (1., height * (1. - curve((ms - transit_end) / settle)))
        };

        (
            [
                from[0] + (to[0] - from[0]) * t,
                from[1] + (to[1] - from[1]) * t,
            ],
            lift,
        )
    }
}
/// A presentation-only transfer from the committed target into the
/// capturer's public vessel. Keyed to the exact receipt, never replayed.
struct CaptureFx {
    match_id: dt_protocol::Id,
    rev: u64,
    ply: u32,
    viewer: Option<dt_protocol::co_up::Viewer>,
    square: Square,
    side: Side,
    cell: i8,
    started: Instant,
    material: PieceMaterial,
}
impl CaptureFx {
    fn duration(&self) -> Duration {
        let (raise, travel, settle, _) = self.material.motion();
        Duration::from_millis(raise + travel + settle)
    }
    fn pose(
        &self,
        geo: BoardGeometry,
        target: [f32; 2],
        slot: f32,
        now: Instant,
    ) -> ([f32; 2], f32, f32) {
        let ms = now.saturating_duration_since(self.started).as_secs_f32() * 1000.;
        let (raise, travel, settle, height) = self.material.motion();
        let (raise, travel, settle) = (raise as f32, travel as f32, settle as f32);
        let curve = |v: f32| {
            let t = v.clamp(0., 1.);
            t * t * (3. - 2. * t)
        };
        let t = curve((ms - raise) / travel);
        let lift =
            geo.pitch() * height * curve(ms / raise) * (1. - curve((ms - raise - travel) / settle));
        let from = geo.point(self.square);
        let start_slot = geo.pitch() * geo.scale_at(from) * 0.87;
        let point = [
            from[0] + (target[0] - from[0]) * t,
            from[1] + (target[1] - from[1]) * t,
        ];
        (point, start_slot + (slot - start_slot) * t, lift)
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
#[derive(Clone, Copy, PartialEq, Eq)]
enum TrainingModal {
    Game,
    Profile,
}
/// The irreversible reveal and early submission are deliberate choices,
/// tied to the exact Host attempt displayed when the question was asked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PuzzleCaution {
    Reveal,
    SubmitEarly,
}
#[derive(Clone)]
struct PuzzleConfirm {
    kind: PuzzleCaution,
    attempt_id: dt_protocol::Id,
    attempt_rev: u64,
    state_rev: u64,
}
impl PuzzleConfirm {
    fn matches(&self, attempt: &dt_protocol::puzzle::AttemptView) -> bool {
        self.attempt_id == attempt.attempt_id
            && self.attempt_rev == attempt.attempt_rev
            && self.state_rev == attempt.state.rev
    }
    fn copy(&self) -> (&'static str, [&'static str; 2], &'static str) {
        match self.kind {
            PuzzleCaution::Reveal => (
                "Học lời giải?",
                [
                    "Xem lời giải sẽ ghi dấu đã học.",
                    "Thế này không còn được tính tự giải độc lập.",
                ],
                "Mở lời giải",
            ),
            PuzzleCaution::SubmitEarly => (
                "Nộp khi chưa kết thúc?",
                [
                    "Lượt giải vẫn đang diễn ra.",
                    "Nộp lúc này không tính là đã giải.",
                ],
                "Nộp sớm",
            ),
        }
    }
}
// Host trend timestamps are UTC days; present deterministically without a
// local clock or timezone conversion changing the recorded sample date.
fn utc_day_date(day: u32) -> String {
    let z = i64::from(day) + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = mp + if mp < 10 { 3 } else { -9 };
    let year = y + i64::from(m <= 2);
    format!("{d:02}/{m:02}/{year:04}")
}
struct App {
    model: GameModel,
    font: Font,
    heading: Font,
    brush: Font,
    numbers: Font,
    brand: Brand,
    window: Option<Arc<Window>>,
    gpu: Option<Gpu>,
    accessibility: Option<accesskit_winit::Adapter>,
    a11y_active: bool,
    proxy: Option<winit::event_loop::EventLoopProxy<accesskit_winit::Event>>,
    board: BoardPainter,
    material_preview: BoardPainter,
    materials_open: bool,
    home_options: bool,
    home_setup: bool,
    training_modal: Option<TrainingModal>,
    puzzle_confirm: Option<PuzzleConfirm>,
    review_page: usize,
    review_detail: Option<usize>,
    profile_data: Option<dt_protocol::analysis::ProfileSummary>,
    learning_status_seen: Option<String>,
    ambient: Option<Canvas>,
    frame_buffer: Option<Canvas>,
    faces: Faces,
    orientation: Orientation,
    dark_glaze: bool,
    daylight: bool,
    pointer: [f32; 2],
    touch_id: Option<u64>,
    layout_snapshot: Option<Layout>,
    pointer_down: Option<[f32; 2]>,
    pointer_time: Option<Instant>,
    animation: Option<MoveFx>,
    capture_fx: Option<CaptureFx>,
    co_up_fx: Option<CoUpFx>,
    co_up_motion_key: Option<CoUpMotionKey>,
    co_up_notice: Option<RevealCue>,
    pressed: Option<Click>,
    drag_origin: Option<Square>,
    select_fx: Option<(Square, Instant, [f32; 2])>,
    hover_fx: Option<(Square, Instant)>,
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
    audio_open: bool,
    cue_volume: u8,
    voice_enabled: bool,
    voice_volume: u8,
    music: music::MusicDesk,
    show_rules: bool,
    puzzle_catalog_open: bool,
    puzzle_selected: usize,
    puzzle_filter: Option<dt_protocol::puzzle::Difficulty>,
    puzzle_scroll: f32,
    puzzle_saved: Vec<dt_protocol::Id>,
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
    fn ink(&self, foreground: [u8; 4]) -> dt_render::InkPaint<'static> {
        if u16::from(foreground[0]) + u16::from(foreground[1]) + u16::from(foreground[2]) < 384 {
            dt_render::InkPaint {
                pigment: include_bytes!("../../../assets/brand/fonts/CinoInk-light.r8"),
                midpoint: 44,
                foreground,
            }
        } else {
            dt_render::InkPaint {
                pigment: include_bytes!("../../../assets/brand/fonts/CinoInk-dark.r8"),
                midpoint: 216,
                foreground,
            }
        }
    }
    fn calligraphy(
        &self,
        c: &mut Canvas,
        text: &str,
        at: [f32; 2],
        size: f32,
        foreground: [u8; 4],
        center: bool,
    ) {
        c.ink_text(&self.brush, text, at, size, self.ink(foreground), center)
    }
    fn text_tone(&self) -> [u8; 4] {
        if self.daylight {
            [43, 24, 15, 255]
        } else {
            IVORY
        }
    }
    fn accent_tone(&self) -> [u8; 4] {
        if self.daylight {
            [145, 29, 19, 255]
        } else {
            GOLD
        }
    }
    fn muted_tone(&self) -> [u8; 4] {
        if self.daylight {
            [92, 65, 44, 255]
        } else {
            MUTED
        }
    }
    fn primary_tone(&self) -> [u8; 4] {
        if self.daylight {
            [255, 241, 216, 255]
        } else {
            INK
        }
    }
    fn good_tone(&self) -> [u8; 4] {
        if self.daylight {
            [19, 95, 72, 255]
        } else {
            JADE
        }
    }
    fn red_tone(&self) -> [u8; 4] {
        if self.daylight {
            [153, 33, 25, 255]
        } else {
            [242, 98, 75, 255]
        }
    }
    fn blue_tone(&self) -> [u8; 4] {
        if self.daylight {
            [24, 74, 106, 255]
        } else {
            [177, 214, 238, 255]
        }
    }
    fn disabled_tone(&self) -> [u8; 4] {
        if self.daylight {
            [105, 82, 61, 255]
        } else {
            [135, 119, 95, 255]
        }
    }
    fn set_room_light(&mut self, daylight: bool) {
        if self.daylight == daylight {
            return;
        }
        self.daylight = daylight;
        self.faces.daylight = daylight;
        self.faces.cache.clear();
        self.ambient = None;
    }
    fn play_material(&self, cue: sound::GameCue) {
        sound::play_for(cue, self.board.materials(), self.cue_volume);
    }
    fn play_sfx(&self, sfx: sound::EventSfx) {
        if self.sound {
            sound::play_sfx(sfx, self.cue_volume);
        }
    }
    fn play_outcome_sfx(&self, winner: Option<Winner>) {
        let sfx = match winner {
            Some(Winner::Draw) | None => sound::EventSfx::Draw,
            Some(w) => {
                let player_won = match self.model.human_side() {
                    Some(Side::Red) => w == Winner::Red,
                    Some(Side::Black) => w == Winner::Black,
                    None => true,
                };
                if self.model.puzzle.is_some() && player_won {
                    sound::EventSfx::PuzzleSolve
                } else if player_won {
                    sound::EventSfx::Victory
                } else {
                    sound::EventSfx::Defeat
                }
            }
        };
        self.play_sfx(sfx);
    }
    fn current_music_scene(&self) -> music::MusicScene {
        if self.puzzle_catalog_open || self.model.puzzle.is_some() {
            music::MusicScene::Puzzle
        } else if self.model.home {
            music::MusicScene::Lobby
        } else if self.model.co_up.is_some() {
            music::MusicScene::CoUp
        } else {
            music::MusicScene::Battle
        }
    }
    fn sync_music_scene(&mut self) {
        self.music
            .set_scene(self.current_music_scene(), self.window.is_some());
    }
    fn finish_cue(&mut self, cue: sound::GameCue) {
        if cue == sound::GameCue::Check && self.voice_enabled {
            sound::play_check_for(
                self.board.materials(),
                if self.sound { self.cue_volume } else { 0 },
                self.voice_volume,
            );
        } else if self.sound {
            self.play_material(cue);
        }
    }
    fn should_finish_cue(&self, cue: sound::GameCue) -> bool {
        self.sound || (self.voice_enabled && cue == sound::GameCue::Check)
    }
    fn choose_materials(&mut self, pair: MaterialPair) {
        // Complete any audible contact with the former material before
        // changing the physical pair. Model and Host state do not change.
        if let Some(cue) = self.pending_cue.take() {
            self.finish_cue(cue);
        }
        self.animation = None;
        self.capture_fx = None;
        self.co_up_fx = None;
        self.co_up_motion_key = None;
        self.hover_fx = None;
        self.board.set_materials(pair);
        self.material_preview.set_materials(pair);
        self.request();
    }
    fn board_cursor_at(&self, square: Option<Square>) -> CursorIcon {
        if self.drag_origin.is_some() || self.setup_down.is_some() {
            return CursorIcon::Grabbing;
        }
        if !self.model.can_play()
            || self.materials_open
            || self.audio_open
            || self.training_modal.is_some()
            || self.puzzle_confirm.is_some()
            || self.confirm_resign
        {
            return CursorIcon::Default;
        }
        if let Some(sq) = square {
            if self.model.selected.is_some_and(|from| {
                self.model
                    .legal_moves()
                    .iter()
                    .any(|m| m.from() == from && m.to() == sq)
            }) {
                return CursorIcon::Pointer;
            }
            if self.model.legal_moves().iter().any(|m| m.from() == sq) {
                return CursorIcon::Grab;
            }
        }
        CursorIcon::Default
    }

    fn cursor_for_pointer(&self) {
        if let Some(window) = &self.window {
            let icon = if self.drag_origin.is_some() || self.setup_down.is_some() {
                CursorIcon::Grabbing
            } else if self.hits.iter().any(|h| h.rect.contains(self.pointer)) {
                CursorIcon::Pointer
            } else if self.start_edit.is_some() && !self.materials_open {
                if self.setup_hit(self.pointer).is_some_and(|sq| {
                    self.start_edit
                        .as_ref()
                        .and_then(|d| d.board_draft().ok())
                        .is_some_and(|d| {
                            d.selectable.contains(&sq)
                                || self.setup_selected.is_some_and(|from| {
                                    d.legal.iter().any(|m| m.from() == from && m.to() == sq)
                                })
                        })
                }) {
                    CursorIcon::Grab
                } else {
                    CursorIcon::Default
                }
            } else if !self.blocks_board(self.pointer) {
                self.board_cursor_at(self.hit_square(self.pointer))
            } else {
                CursorIcon::Default
            };
            window.set_cursor(icon);
        }
    }
    fn request(&self) {
        if !self.occluded {
            if let Some(w) = &self.window {
                w.request_redraw();
            }
        }
    }
    fn layout(&self) -> Option<Layout> {
        if let Some(w) = self.window.as_ref() {
            Layout::new(w.inner_size(), w.scale_factor(), self.orientation)
        } else {
            self.layout_snapshot
        }
    }
    fn action(&mut self, action: Click) {
        if self.audio_open
            && !matches!(
                action,
                Click::AudioClose
                    | Click::CueVolume(_)
                    | Click::VoiceToggle
                    | Click::VoiceVolume(_)
                    | Click::MusicToggle
                    | Click::MusicVolume(_)
                    | Click::MusicNext
                    | Click::Sound
            )
        {
            return;
        }
        self.capture_fx = None;
        if self.puzzle_confirm.is_some()
            && !matches!(
                action,
                Click::PuzzleConfirmAccept | Click::PuzzleConfirmCancel
            )
        {
            return;
        }
        // Stale pointer/keyboard/accessibility hits from beneath a training
        // dialog cannot navigate away or mutate a ván.
        if self.training_modal.is_some()
            && !matches!(
                action,
                Click::ReviewRed
                    | Click::ReviewBlack
                    | Click::ReviewAnalyze
                    | Click::ReviewStop
                    | Click::ReviewPagePrev
                    | Click::ReviewPageNext
                    | Click::ReviewDetails(_)
                    | Click::ReviewDetailsBack
                    | Click::ReviewInspect(_)
                    | Click::ProfilePuzzle(_)
                    | Click::TrainingClose
            )
        {
            return;
        }
        let result: Result<(), Box<dyn std::error::Error>> = (|| {
            match action {
                Click::New => {
                    if self.puzzle_catalog_open {
                        return Ok(());
                    }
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
                        self.model.close_puzzle_study();
                        self.model.cancel_puzzle_analysis();
                        self.model.cancel_game_review();
                        self.model.home = true;
                        self.model.cancel_search();
                    }
                }
                Click::Continue => {
                    self.model.home = false;
                    self.model.return_live();
                }
                Click::Home => {
                    self.model.close_puzzle_study();
                    self.model.cancel_puzzle_analysis();
                    self.model.cancel_game_review();
                    self.puzzle_catalog_open = false;
                    if self.model.machine_clock_running() {
                        return Err("Đợi máy đi xong trước khi về trang chủ.".into());
                    }
                    self.model.return_live();
                    self.model.home = true;
                    self.model.cancel_search();
                }
                Click::HomeSetupBack => {
                    self.home_setup = false;
                    self.home_options = false;
                    self.focus_button = None;
                }
                Click::HomeOptions => {
                    self.home_setup = true;
                    self.home_options = !self.home_options;
                    self.focus_button = None;
                }
                Click::Untimed => self.model.untimed_choice = true,
                Click::Standard | Click::Rapid | Click::Blitz => {
                    self.model.untimed_choice = false;
                    self.model.time = match action {
                        Click::Standard => TimeControl::STANDARD,
                        Click::Rapid => TimeControl::RAPID,
                        _ => TimeControl::BLITZ,
                    };
                }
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
                    self.home_setup = true;
                    self.model.remember_machine_settings();
                    self.model.engine_choice = None;
                    self.model.co_up_choice = true;
                    self.start_edit = None;
                }
                Click::Local => {
                    self.home_setup = true;
                    self.model.remember_machine_settings();
                    self.model.engine_choice = None;
                    self.model.co_up_choice = false;
                }
                Click::VsEngine | Click::MachineOptions => {
                    self.home_setup = true;
                    self.model.choose_machine();
                }
                Click::CoUpRival => self.model.toggle_co_up_machine(),
                Click::QuickPlay => self.model.quick_play()?,
                Click::AutoLevel => self.model.choose_adaptive(true),
                Click::HumanRed | Click::HumanBlack => {
                    if let Some(seat) = self.model.engine_choice.as_mut() {
                        seat.side = if action == Click::HumanRed {
                            Side::Black
                        } else {
                            Side::Red
                        };
                    }
                }
                Click::Easy | Click::Medium | Click::Hard | Click::Master => {
                    if let Some(seat) = self.model.engine_choice.as_mut() {
                        seat.level = match action {
                            Click::Easy => Level::Easy,
                            Click::Hard => Level::Hard,
                            Click::Master => Level::Master,
                            _ => Level::Medium,
                        };
                    }
                    if !self.model.co_up_choice {
                        self.model.choose_adaptive(false);
                    }
                }
                Click::Hint => self.model.request_hint()?,
                Click::GameReview => {
                    if self.model.can_review_game() {
                        let subject = self.model.human_side().unwrap_or(self.model.review_subject);
                        self.model.load_game_review(subject)?;
                        self.training_modal = Some(TrainingModal::Game);
                        self.hits.clear();
                        self.model.message.clear();
                        self.review_page = 0;
                        self.review_detail = None;
                        self.focus_button = None;
                        self.focus = None;
                    }
                }
                Click::ReviewRed | Click::ReviewBlack => {
                    let subject = if action == Click::ReviewRed {
                        Side::Red
                    } else {
                        Side::Black
                    };
                    self.model.load_game_review(subject)?;
                    self.review_page = 0;
                    self.review_detail = None;
                }
                Click::ReviewAnalyze => {
                    self.review_detail = None;
                    self.model.begin_game_review()?;
                }
                Click::ReviewStop => self.model.cancel_game_review(),
                Click::ReviewPagePrev => self.review_page = self.review_page.saturating_sub(1),
                Click::ReviewPageNext => {
                    if self
                        .model
                        .game_report
                        .as_ref()
                        .is_some_and(|r| (self.review_page + 1) * 3 < r.moves.len())
                    {
                        self.review_page += 1;
                    }
                }
                Click::ReviewDetails(i) => {
                    if self
                        .model
                        .game_report
                        .as_ref()
                        .is_some_and(|r| i < r.moves.len())
                    {
                        self.review_detail = Some(i);
                        self.focus_button = None;
                    }
                }
                Click::ReviewDetailsBack => {
                    self.review_detail = None;
                    self.focus_button = None;
                }
                Click::ReviewInspect(i) => {
                    if let Some(row) = self.model.game_report.as_ref().and_then(|r| r.moves.get(i))
                    {
                        self.model.review = Some(row.ply.saturating_sub(1) as usize);
                        self.model.clear_selection();
                        self.model.cancel_game_review();
                        self.training_modal = None;
                        self.focus_button = None;
                        self.drawer_open = true;
                    }
                }
                Click::Profile => {
                    if self.model.home && self.model.profile_available {
                        self.profile_data = Some(self.model.training_profile()?);
                        self.training_modal = Some(TrainingModal::Profile);
                        self.hits.clear();
                        self.model.message.clear();
                        self.focus_button = None;
                    }
                }
                Click::ProfilePuzzle(i) => {
                    if self.profile_data.as_ref().is_some_and(|profile| {
                        self.model
                            .puzzles
                            .get(i)
                            .is_some_and(|p| profile.recommendations.contains(&p.key))
                    }) {
                        self.training_modal = None;
                        self.profile_data = None;
                        self.puzzle_catalog_open = true;
                        self.puzzle_selected = i;
                        self.puzzle_filter = None;
                        self.focus_button = None;
                    }
                }
                Click::TrainingClose => {
                    self.model.cancel_game_review();
                    self.training_modal = None;
                    self.profile_data = None;
                    self.focus_button = None;
                }
                Click::PuzzleCatalog => {
                    if self.model.puzzles.is_empty() {
                        return Ok(());
                    }
                    self.model.cancel_search();
                    self.model.cancel_puzzle_analysis();
                    self.model.cancel_game_review();
                    self.model.close_puzzle_study();
                    self.puzzle_catalog_open = true;
                    self.model.home = true;
                    self.model.clear_selection();
                    self.focus_button = None;
                }
                Click::PuzzleBack => {
                    self.puzzle_catalog_open = false;
                    self.focus_button = None;
                }
                Click::PuzzlePagePrev => self.catalog_page_by(-1),
                Click::PuzzlePageNext => self.catalog_page_by(1),
                Click::PuzzleFilter(filter) => {
                    self.puzzle_filter = filter;
                    if let Some(&first) = self.catalog_indices().first() {
                        self.puzzle_selected = first;
                    }
                    self.puzzle_scroll = 0.;
                    self.focus_button = None;
                }
                Click::PuzzleSelect(index) => {
                    if self.model.puzzles.get(index).is_some_and(|entry| {
                        self.puzzle_filter
                            .is_none_or(|filter| entry.difficulty == filter)
                    }) {
                        self.puzzle_selected = index;
                    }
                }
                Click::PuzzleStart(index) => {
                    self.model.start_puzzle(index)?;
                    self.puzzle_catalog_open = false;
                    self.drawer_open = false;
                    self.focus_button = None;
                }
                Click::PuzzleSaved(index) => {
                    let id = self
                        .puzzle_saved
                        .get(index)
                        .ok_or("Lượt giải chưa có")?
                        .clone();
                    self.model.reopen_puzzle(&id)?;
                    self.puzzle_catalog_open = false;
                    self.drawer_open = false;
                    self.focus_button = None;
                }
                Click::PuzzleIdea => self
                    .model
                    .request_hint_level(dt_protocol::puzzle::HintRequestLevel::Idea)?,
                Click::PuzzleSubmit => {
                    if self.model.puzzle.as_ref().is_some_and(|p| {
                        p.attempt().phase == dt_protocol::puzzle::AttemptPhase::Active
                    }) {
                        self.open_puzzle_confirm(PuzzleCaution::SubmitEarly);
                    } else {
                        self.model
                            .puzzle_action(dt_protocol::puzzle::AttemptAction::Submit {})?;
                        self.model.begin_puzzle_analysis()?;
                    }
                }
                Click::PuzzleStudy => {
                    if self
                        .model
                        .puzzle
                        .as_ref()
                        .is_some_and(|p| !p.attempt().solution_seen)
                    {
                        self.open_puzzle_confirm(PuzzleCaution::Reveal);
                    } else {
                        self.model.reveal_puzzle()?;
                        self.animation = None;
                        self.pending_cue = None;
                    }
                }
                Click::PuzzleConfirmCancel => {
                    self.puzzle_confirm = None;
                    self.focus_button = None;
                    self.hits.clear();
                }
                Click::PuzzleConfirmAccept => {
                    let Some(confirm) = self.puzzle_confirm.take() else {
                        return Ok(());
                    };
                    self.focus_button = None;
                    self.hits.clear();
                    if !self
                        .model
                        .puzzle
                        .as_ref()
                        .is_some_and(|p| confirm.matches(p.attempt()))
                    {
                        self.model.message = "Lượt giải đã đổi; hãy xem lại rồi chọn lại.".into();
                        return Ok(());
                    }
                    match confirm.kind {
                        PuzzleCaution::Reveal => {
                            self.model.reveal_puzzle()?;
                            self.animation = None;
                            self.pending_cue = None;
                        }
                        PuzzleCaution::SubmitEarly => {
                            self.model
                                .puzzle_action(dt_protocol::puzzle::AttemptAction::Submit {})?;
                            self.model.begin_puzzle_analysis()?;
                        }
                    }
                }
                Click::PuzzleRetry => self
                    .model
                    .puzzle_action(dt_protocol::puzzle::AttemptAction::Retry {})?,
                Click::PuzzleAnalyze => self.model.begin_puzzle_analysis()?,
                Click::PuzzleStop => self.model.cancel_puzzle_analysis(),
                Click::StudyPrevLine => self.model.study_select(-1),
                Click::StudyNextLine => self.model.study_select(1),
                Click::StudyClose => self.model.close_puzzle_study(),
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
                Click::Undo if self.model.can_undo() => {
                    self.model.intent(Action::Undo {})?;
                    self.play_sfx(sound::EventSfx::Undo);
                }
                Click::Undo => {}
                Click::Resign => self.confirm_resign = true,
                Click::DrawPanel => {
                    if self.model.co_up.is_some() || self.model.puzzle.is_some() {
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
                        self.play_sfx(sound::EventSfx::Draw);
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
                                self.finish_cue(cue);
                            }
                        }
                    }
                }
                Click::Sound => self.sound = !self.sound,
                Click::AudioOpen => {
                    self.audio_open = true;
                    self.focus_button = None;
                }
                Click::AudioClose => {
                    self.audio_open = false;
                    self.focus_button = None;
                }
                Click::CueVolume(delta) => {
                    self.cue_volume =
                        (i16::from(self.cue_volume) + i16::from(delta)).clamp(0, 100) as u8
                }
                Click::VoiceToggle => {
                    self.voice_enabled = !self.voice_enabled;
                    if !self.voice_enabled {
                        sound::stop_cue();
                    }
                }
                Click::VoiceVolume(delta) => {
                    self.voice_volume =
                        (i16::from(self.voice_volume) + i16::from(delta)).clamp(0, 100) as u8
                }
                Click::MusicToggle => self.music.toggle(self.window.is_some()),
                Click::MusicVolume(delta) => self.music.change_volume(delta),
                Click::MusicNext => self.music.next(self.window.is_some()),
                Click::Rules => self.show_rules = !self.show_rules,
                Click::Materials => {
                    self.materials_open = true;
                    self.focus_button = None;
                    self.hover_fx = None;
                }
                Click::MaterialsClose => {
                    self.materials_open = false;
                    self.focus_button = None;
                }
                Click::BoardChoice(board) => {
                    if self.materials_open {
                        let mut p = self.board.materials();
                        p.board = board;
                        self.choose_materials(p);
                    }
                }
                Click::PieceChoice(piece) => {
                    if self.materials_open {
                        let mut p = self.board.materials();
                        p.piece = piece;
                        self.choose_materials(p);
                    }
                }
                Click::RoomLight => self.set_room_light(!self.daylight),
                Click::Glaze => {
                    self.dark_glaze = !self.dark_glaze;
                    self.board.dark_glaze(self.dark_glaze);
                    self.material_preview.dark_glaze(self.dark_glaze);
                }
            }
            Ok(())
        })();
        if result.is_ok()
            && matches!(
                action,
                Click::Untimed
                    | Click::Standard
                    | Click::Rapid
                    | Click::Blitz
                    | Click::Casual
                    | Click::Wxf
                    | Click::Cxa
                    | Click::HumanRed
                    | Click::HumanBlack
                    | Click::Easy
                    | Click::Medium
                    | Click::Hard
                    | Click::Master
                    | Click::AutoLevel
            )
        {
            self.model.remember_machine_settings();
        }
        if let Err(e) = result {
            self.model.message = e.to_string();
        } else if matches!(
            action,
            Click::New
                | Click::QuickPlay
                | Click::Home
                | Click::Continue
                | Click::Rematch
                | Click::PuzzleStart(_)
                | Click::PuzzleSaved(_)
                | Click::PuzzleRetry
        ) {
            self.model.message.clear();
            self.home_options = false;
            self.home_setup = false;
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
            sound::stop_cue();
        }
        self.prune_co_up_feedback();
        self.sync_music_scene();
        self.request();
    }
    fn blocks_board(&self, p: [f32; 2]) -> bool {
        self.materials_open
            || self.audio_open
            || self.training_modal.is_some()
            || self.puzzle_confirm.is_some()
            || self.draw_dialog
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
                self.play_material(sound::GameCue::Touch);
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
                    self.play_material(sound::GameCue::Move);
                }
            }
            Err(e) => self.model.message = e,
        }
        self.request();
    }

    fn pointer_moved(&mut self, point: [f32; 2]) {
        self.pointer = point;
        let hovered = if self.touch_id.is_none()
            && self.drag_origin.is_none()
            && !self.model.home
            && self.model.can_play()
            && !self.confirm_resign
            && self.start_edit.is_none()
            && !self.blocks_board(self.pointer)
        {
            self.hit_square(self.pointer)
                .filter(|sq| self.model.legal_moves().iter().any(|m| m.from() == *sq))
        } else {
            None
        };
        if self.hover_fx.map(|(sq, _)| sq) != hovered {
            self.hover_fx = hovered.map(|sq| (sq, Instant::now()));
            self.request();
        }
        self.cursor_for_pointer();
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
                        self.play_material(sound::GameCue::Lift);
                    }
                }
            }
            self.request();
        }
    }
    // Single direct touch shares the exact mouse/keyboard intent path. Extra
    // fingers and cancelled gestures cannot create a Host command.
    fn touch_pointer(&mut self, id: u64, phase: TouchPhase, point: [f32; 2]) {
        match phase {
            TouchPhase::Started if self.touch_id.is_none() && self.pointer_down.is_none() => {
                self.touch_id = Some(id);
                self.pointer_moved(point);
                self.begin_pointer();
            }
            TouchPhase::Moved if self.touch_id == Some(id) => self.pointer_moved(point),
            TouchPhase::Ended if self.touch_id == Some(id) => {
                self.pointer_moved(point);
                self.release_pointer();
                self.touch_id = None;
            }
            TouchPhase::Cancelled if self.touch_id == Some(id) => self.cancel_pointer(),
            _ => {}
        }
    }
    fn cancel_pointer(&mut self) {
        if self.touch_id.is_none() && self.pointer_down.is_none() && self.pressed.is_none() {
            return;
        }
        self.touch_id = None;
        self.pointer_down = None;
        self.pointer_time = None;
        self.pressed = None;
        self.button_release = None;
        self.setup_down = None;
        if self.drag_origin.take().is_some() {
            self.model.clear_selection();
        }
        self.lift_started = None;
        self.hover_fx = None;
        self.select_fx = None;
        self.request();
    }
    fn begin_pointer(&mut self) {
        self.capture_fx = None;
        self.focus_button = None;
        self.hover_fx = None;
        self.editing_start_text = false;
        self.edit_select_all = false;
        self.pointer_down = Some(self.pointer);
        self.pointer_time = Some(Instant::now());
        self.prune_co_up_feedback();
        let interrupted = self.animation.take().is_some() | self.co_up_fx.take().is_some();
        self.co_up_motion_key = None;
        if interrupted {
            if let Some(cue) = self.pending_cue.take() {
                self.finish_cue(cue);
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
                self.play_material(sound::GameCue::Touch);
            }
        }
        if self.pressed.is_none()
            && !self.blocks_board(self.pointer)
            && self.model.can_play()
            && !self.confirm_resign
            && self.start_edit.is_none()
        {
            if let Some(sq) = self.hit_square(self.pointer) {
                if self.model.legal_moves().iter().any(|m| m.from() == sq) {
                    self.drag_origin = Some(sq);
                    if self.sound {
                        self.play_material(sound::GameCue::Touch);
                    }
                }
            }
        }
        if self.pressed.is_some() && self.sound {
            self.play_material(sound::GameCue::KeyPress);
        }
        self.cursor_for_pointer();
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
                    self.play_material(sound::GameCue::KeyRelease);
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
                    let moved = (down[0] - self.pointer[0]).hypot(down[1] - self.pointer[1])
                        > self.drag_threshold();
                    if moved && self.drag_origin != Some(sq) {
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
                material: self.board.materials().piece,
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
        self.cursor_for_pointer();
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
        let (press_ms, on_ms, off_ms) = self.board.materials().piece.touch_timings();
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
                        elapsed(t, on_ms as f32)
                    },
                    press: 0.,
                    hover: 0.,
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
                            elapsed(t, on_ms as f32)
                        },
                        press: if self.reduced_motion {
                            1.
                        } else {
                            elapsed(t, press_ms as f32)
                        },
                        hover: 0.,
                        touch: Self::material_touch(geo, sq, point),
                    },
                )
            });
        let off = self
            .off_fx
            .filter(|(_, t, _)| !self.reduced_motion && elapsed(*t, off_ms as f32) < 1.)
            .map(|(sq, t, touch)| {
                (
                    sq,
                    MaterialResponse {
                        on: 1. - elapsed(t, off_ms as f32),
                        press: 0.,
                        hover: 0.,
                        touch,
                    },
                )
            });
        let hover = self
            .hover_fx
            .filter(|(sq, _)| {
                self.model.can_play()
                    && self.model.legal_moves().iter().any(|m| m.from() == *sq)
                    && self.model.selected != Some(*sq)
            })
            .map(|(sq, t)| {
                (
                    sq,
                    MaterialResponse {
                        on: 0.,
                        press: 0.,
                        hover: if self.reduced_motion {
                            1.
                        } else {
                            elapsed(t, 90.)
                        },
                        touch: [0.5, 0.5],
                    },
                )
            });
        (selected, pressed.or(off).or(hover))
    }
    fn drag_threshold(&self) -> f32 {
        let scale = self.layout().map_or(1., |l| l.scale);
        if self.touch_id.is_some() {
            12. * scale
        } else {
            8. * scale
        }
    }
    fn drag_preview(&self) -> Option<(Square, [f32; 2])> {
        let from = self.drag_origin?;
        let down = self.pointer_down?;
        ((down[0] - self.pointer[0]).hypot(down[1] - self.pointer[1]) > self.drag_threshold())
            .then_some((from, self.pointer))
    }
    /// Shared board input for mouse, keyboard and AccessKit. Only a Host
    /// accepted state transition produces movement/reveal feedback.
    fn board_intent(&mut self, square: Square, drag: Option<(Square, [f32; 2])>) {
        if self.materials_open
            || self.audio_open
            || self.training_modal.is_some()
            || self.puzzle_confirm.is_some()
            || self.model.home
            || self.confirm_resign
            || self.draw_dialog
            || self.start_edit.is_some()
        {
            return;
        }
        self.capture_fx = None;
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
        let Some(after) = self.model.snapshot().cloned() else {
            return;
        };
        if after.match_id != before.match_id
            || after.rev <= before.rev
            || before.ply.checked_add(1) != Some(after.ply)
        {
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
        if before.status != Status::Finished && after.status == Status::Finished {
            self.play_outcome_sfx(after.winner);
        } else if self.should_finish_cue(cue) {
            if self.reduced_motion {
                self.finish_cue(cue);
            } else {
                self.pending_cue = Some(cue);
                if self.sound && drop_point.is_none() {
                    self.play_material(sound::GameCue::Lift);
                }
            }
        }

        self.capture_fx = None;
        if !self.reduced_motion {
            let now = Instant::now();
            let victim = before.board.cells()[mv.to().index()];
            if victim != 0 {
                self.capture_fx = Some(CaptureFx {
                    match_id: after.match_id.clone(),
                    rev: after.rev,
                    ply: after.ply,
                    viewer: None,
                    square: mv.to(),
                    side: before.turn,
                    cell: victim,
                    started: now,
                    material: self.board.materials().piece,
                });
            }
            self.animation = Some(MoveFx {
                from: mv.from(),
                to: mv.to(),
                started: now,
                drop_point,
                material: self.board.materials().piece,
            });
        }
    }
    fn valid_capture_fx(&self, fx: &CaptureFx) -> bool {
        !self.reduced_motion
            && !self.model.home
            && self.model.review.is_none()
            && self.model.study_board().is_none()
            && match fx.viewer {
                Some(viewer) => self.model.co_up_state().is_some_and(|s| {
                    s.snapshot.match_id == fx.match_id
                        && s.snapshot.rev == fx.rev
                        && s.snapshot.ply == fx.ply
                        && s.snapshot.viewer == viewer
                }),
                None => self.model.snapshot().is_some_and(|s| {
                    s.match_id == fx.match_id && s.rev == fx.rev && s.ply == fx.ply
                }),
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
        let Some(after) = self.model.co_up_state().map(|s| s.snapshot.clone()) else {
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
        let motion_key = CoUpMotionKey::from_state(&after);
        self.co_up_notice = cue.clone();
        self.capture_fx = None;
        self.co_up_motion_key = None;
        self.co_up_fx = None;
        self.animation = None;
        self.pending_cue = None;
        let finished_now = before.is_some_and(|b| b.status != Status::Finished)
            && after.status == Status::Finished;
        let live_reveal = ply.revealed.is_some() && cue.is_some() && !after.check;
        if self.reduced_motion {
            if finished_now {
                self.play_outcome_sfx(after.winner);
            } else if live_reveal {
                self.play_sfx(sound::EventSfx::Flip);
            } else if self.should_finish_cue(sound_cue) {
                self.finish_cue(sound_cue);
            }
        } else {
            let now = Instant::now();
            if adjacent && ply.captured.is_some() {
                let side = before.unwrap().turn;
                let trays = self.model.capture_trays();
                let cells = if side == Side::Red {
                    &trays.red
                } else {
                    &trays.black
                };
                if let Some(&cell) = cells.last() {
                    self.capture_fx = Some(CaptureFx {
                        match_id: after.match_id.clone(),
                        rev: after.rev,
                        ply: after.ply,
                        viewer: Some(after.viewer),
                        square: mv.to(),
                        side,
                        cell,
                        started: now,
                        material: self.board.materials().piece,
                    });
                }
            }
            let movement = MoveFx {
                from: mv.from(),
                to: mv.to(),
                started: now,
                drop_point,
                material: self.board.materials().piece,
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
            if finished_now {
                self.play_outcome_sfx(after.winner);
            } else if live_reveal {
                self.play_sfx(sound::EventSfx::Flip);
            } else if self.should_finish_cue(sound_cue) {
                self.pending_cue = Some(sound_cue);
                if self.sound && drop_point.is_none() {
                    self.play_material(sound::GameCue::Lift);
                }
            }
        }
    }
    fn keyboard(&mut self, key: KeyCode) {
        self.hover_fx = None;
        if self.puzzle_catalog_open
            && self.training_modal.is_none()
            && !self.materials_open
            && !self.audio_open
        {
            match key {
                KeyCode::PageUp => {
                    self.catalog_page_by(-1);
                    return;
                }
                KeyCode::PageDown => {
                    self.catalog_page_by(1);
                    return;
                }
                KeyCode::Home | KeyCode::End => {
                    let entries = self.catalog_indices();
                    if !entries.is_empty() {
                        self.puzzle_selected = if key == KeyCode::Home {
                            entries[0]
                        } else {
                            entries[(entries.len() - 1) / 3 * 3]
                        };
                        self.focus_button = None;
                        self.request();
                    }
                    return;
                }
                _ => {}
            }
        }
        if self.puzzle_confirm.is_some() && key == KeyCode::Escape {
            self.action(Click::PuzzleConfirmCancel);
            return;
        }
        if self.training_modal.is_some() && key == KeyCode::Escape {
            self.action(Click::TrainingClose);
            return;
        }
        if self.audio_open && key == KeyCode::Escape {
            self.action(Click::AudioClose);
            return;
        }
        if self.materials_open && key == KeyCode::Escape {
            self.action(Click::MaterialsClose);
            return;
        }
        if key == KeyCode::Escape {
            if self.home_options
                && self.model.home
                && self.start_edit.is_none()
                && !self.puzzle_catalog_open
            {
                self.action(Click::HomeOptions);
                return;
            }
            if self.home_setup
                && self.model.home
                && self.start_edit.is_none()
                && !self.puzzle_catalog_open
            {
                self.action(Click::HomeSetupBack);
                return;
            }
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
            if self.materials_open
                || self.audio_open
                || self.training_modal.is_some()
                || self.puzzle_confirm.is_some()
                || self.draw_dialog
            {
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
        if self.materials_open
            || self.audio_open
            || self.training_modal.is_some()
            || self.puzzle_confirm.is_some()
            || self.model.home
            || self.drawer_open
            || self.draw_dialog
        {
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
        self.layout_snapshot = Some(layout);
        let mut frame = self
            .frame_buffer
            .take()
            .filter(|c| c.width() == size.width && c.height() == size.height)
            .or_else(|| Canvas::new(size.width, size.height))
            .ok_or("frame allocation")?;
        if self
            .ambient
            .as_ref()
            .is_none_or(|c| c.width() != size.width || c.height() != size.height)
        {
            let mut ambient = Canvas::new(size.width, size.height).ok_or("ambient allocation")?;
            ambient.table_light_mode(self.daylight);
            self.ambient = Some(ambient);
        }
        if let Some(ambient) = self.ambient.as_ref() {
            // The room is opaque and covers the full frame. Copy pixels
            // directly; blending over a previous frame is unnecessary.
            assert!(frame.copy_pixels_from(ambient));
        }
        let s = layout.scale;
        let brand_icon = &self.brand.large;
        frame.image_rgba(
            &brand_icon.rgba,
            brand_icon.width,
            brand_icon.height,
            Rect {
                x: 20. * s,
                y: 6. * s,
                width: 56. * s,
                height: 56. * s,
            },
        );
        self.calligraphy(
            &mut frame,
            "Dịch Trận",
            [87. * s, 36. * s],
            30. * s,
            self.text_tone(),
            false,
        );
        if size.width as f32 / s >= 980. {
            frame.text(
                &self.font,
                "Sở Hà · Hán Giới",
                [265. * s, 36. * s],
                14. * s,
                self.accent_tone(),
                false,
            );
        }
        frame.line(
            [20. * s, 66. * s],
            [size.width as f32 - 20. * s, 66. * s],
            1.,
            [100, 69, 39, 255],
        );
        self.hits.clear();
        if self.model.home && !self.puzzle_catalog_open && self.model.profile_available {
            self.button(
                &mut frame,
                Rect {
                    x: size.width as f32 - 270. * s,
                    y: 10. * s,
                    width: 120. * s,
                    height: 48. * s,
                },
                "Hồ sơ",
                Click::Profile,
                false,
                s,
            );
        }
        if self.model.home && !self.puzzle_catalog_open {
            self.button(
                &mut frame,
                Rect {
                    x: size.width as f32 - 140. * s,
                    y: 10. * s,
                    width: 120. * s,
                    height: 48. * s,
                },
                "Chất liệu",
                Click::Materials,
                false,
                s,
            );
        }
        if !self.puzzle_catalog_open {
            let offset = if self.model.home && self.model.profile_available {
                400.
            } else {
                270.
            };
            self.button(
                &mut frame,
                Rect {
                    x: size.width as f32 - offset * s,
                    y: 10. * s,
                    width: 120. * s,
                    height: 48. * s,
                },
                "Âm sắc",
                Click::AudioOpen,
                false,
                s,
            );
        }
        if !self.model.home {
            let rect = Rect {
                x: size.width as f32 - 140. * s,
                y: 10. * s,
                width: 120. * s,
                height: 48. * s,
            };
            if self.model.machine_clock_running() {
                self.disabled_key(&mut frame, rect, "Trang chủ", s);
            } else {
                self.button(&mut frame, rect, "Trang chủ", Click::Home, false, s);
            }
        }
        if self.puzzle_catalog_open {
            self.draw_puzzle_catalog(&mut frame, &layout, size);
        } else if self.start_edit.is_some() {
            self.draw_start_editor(&mut frame, &layout, size);
        } else if self.model.home {
            self.draw_home(&mut frame, &layout, size);
        } else {
            self.draw_game(&mut frame, &layout, now);
            if self.draw_dialog {
                self.draw_draw_dialog(&mut frame, &layout, size);
            }
        }
        if self.materials_open {
            self.hits.clear();
            self.draw_material_selector(&mut frame, &layout, size);
        }
        if self.audio_open {
            self.hits.clear();
            self.draw_audio_panel(&mut frame, &layout, size);
        }
        if self.training_modal.is_some() {
            self.hits.clear();
            self.draw_training_modal(&mut frame, &layout, size);
        }
        if self.puzzle_confirm.is_some() {
            self.draw_puzzle_confirm(&mut frame, &layout, size);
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
        self.frame_buffer = Some(frame);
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
            self.disabled_tone(),
            true,
        );
    }
    fn material_press_pose(&self, r: Rect, action: Click) -> Option<(f32, f32, f32, f32)> {
        let pressed = self.pressed == Some(action);
        if pressed {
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
        }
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
        let pose = self.material_press_pose(r, action);
        let key_focus = self.focus_button == Some(self.hits.len());
        self.faces
            .draw(c, r, MaterialPart::Key, 7. * s, primary, pose);
        // The four rules share one row. Fit long names within the material
        // rim at narrow widths rather than clipping or touching neighbours.
        let comfortably_sized = r.height >= 44. * s;
        let nominal = if primary && comfortably_sized {
            21. * s
        } else if comfortably_sized {
            17. * s
        } else {
            14. * s
        };
        let minimum = if comfortably_sized { 14. * s } else { 12. * s };
        let available = (r.width - 12. * s).max(1.);
        let measure = |text: &str, size: f32| {
            text.chars()
                .map(|ch| self.heading.metrics(ch, size).advance_width)
                .sum::<f32>()
        };
        let text_color = if primary {
            self.primary_tone()
        } else {
            self.text_tone()
        };
        if measure(label, nominal) <= available {
            c.text(&self.heading, label, r.center(), nominal, text_color, true);
        } else if measure(label, minimum) <= available {
            c.text(&self.heading, label, r.center(), minimum, text_color, true);
        } else {
            // Keep logical captions at 12px. Wrap at a word boundary on
            // taller keys, otherwise show an explicit ellipsis; the full
            // text is retained by the accessibility node.
            let mut split = None;
            if r.height >= 32. * s {
                for (i, _) in label.match_indices(' ') {
                    let (a, b) = label.split_at(i);
                    if measure(a, minimum) <= available && measure(b.trim(), minimum) <= available {
                        split = Some((a, b.trim()));
                        break;
                    }
                }
            }
            if let Some((a, b)) = split {
                let [cx, cy] = r.center();
                c.text(
                    &self.heading,
                    a,
                    [cx, cy - minimum * 0.6],
                    minimum,
                    text_color,
                    true,
                );
                c.text(
                    &self.heading,
                    b,
                    [cx, cy + minimum * 0.6],
                    minimum,
                    text_color,
                    true,
                );
            } else {
                let mut shown = String::new();
                for ch in label.chars() {
                    let next = format!("{shown}{ch}…");
                    if measure(&next, minimum) > available {
                        break;
                    }
                    shown.push(ch);
                }
                shown.push('…');
                c.text(&self.heading, &shown, r.center(), minimum, text_color, true);
            }
        }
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
                c.line(a, b, 2. * s, self.text_tone());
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
            c.line(
                [x, y],
                [x + 4. * d, y + 4. * d],
                1.8 * d,
                self.accent_tone(),
            );
            c.line(
                [x + 4. * d, y + 4. * d],
                [x + 10. * d, y - 4. * d],
                1.8 * d,
                self.accent_tone(),
            );
        }
    }

    fn training_status(&self) -> String {
        use dt_desktop::m3_presentation::profile_presentation;
        match self.training_modal {
            Some(TrainingModal::Game) => {
                let Some(panel) = self.model.game_panel() else {
                    return "Chưa có ván để phân tích".into();
                };
                let mut status = panel.standing.label().to_owned();
                if let Some((n, all)) = self.model.review_progress {
                    status.push_str(&format!("; Đã xét {n}/{all} nước"));
                }
                if let Some(report) = panel.last_report {
                    status.push_str(&format!(
                        "; {}; {}; {}",
                        report.coverage, report.quality, report.limitation
                    ));
                }
                if let Some(row) = self
                    .review_detail
                    .and_then(|i| self.model.game_report.as_ref()?.moves.get(i))
                {
                    status.push_str(&format!(
                        "; Nước {}: {}, {}",
                        row.ply,
                        String::from(row.played),
                        row.quality
                            .map_or("chưa chấm".into(), |q| format!("{q}/100"))
                    ));
                    if let Some(best) = row.best.as_ref() {
                        status.push_str(&format!("; Máy chọn {}", String::from(best.mv)));
                    }
                }
                status
            }
            Some(TrainingModal::Profile) => self
                .profile_data
                .as_ref()
                .and_then(|p| {
                    profile_presentation(
                        p,
                        &p.profile_id,
                        &p.scoring_version,
                        &p.model,
                        &p.eval_version,
                    )
                })
                .map_or_else(
                    || "Chưa có hồ sơ".into(),
                    |p| {
                        format!(
                            "{}; {}; {}; {}",
                            p.challenge_points, p.quality, p.estimate, p.sample
                        )
                    },
                ),
            None => String::new(),
        }
    }
    fn open_puzzle_confirm(&mut self, kind: PuzzleCaution) {
        if let Some(puzzle) = self.model.puzzle.as_ref() {
            let a = puzzle.attempt();
            self.puzzle_confirm = Some(PuzzleConfirm {
                kind,
                attempt_id: a.attempt_id.clone(),
                attempt_rev: a.attempt_rev,
                state_rev: a.state.rev,
            });
            self.focus_button = None;
            self.focus = None;
            self.hits.clear();
        }
    }
    fn puzzle_confirm_status(&self) -> String {
        let Some(confirm) = self.puzzle_confirm.as_ref() else {
            return String::new();
        };
        if !self
            .model
            .puzzle
            .as_ref()
            .is_some_and(|p| confirm.matches(p.attempt()))
        {
            return "Lượt giải đã đổi. Quay lại để xem thế hiện tại.".into();
        }
        let (title, lines, _) = confirm.copy();
        format!("{title} {} {}", lines[0], lines[1])
    }
    fn draw_audio_panel(&mut self, c: &mut Canvas, l: &Layout, size: PhysicalSize<u32>) {
        let s = l.scale;
        let w = (size.width as f32 - 40. * s).min(460. * s);
        let h = 423. * s;
        let r = Rect {
            x: (size.width as f32 - w) / 2.,
            y: (size.height as f32 - h) / 2.,
            width: w,
            height: h,
        };
        c.rounded(
            Rect {
                x: 0.,
                y: 0.,
                width: size.width as f32,
                height: size.height as f32,
            },
            0.,
            [10, 7, 4, 170],
        );
        self.faces
            .draw(c, r, MaterialPart::Card, 8. * s, false, None);
        let x = r.x + 24. * s;
        let right = r.x + r.width - 24. * s;
        let width = right - x;
        c.text(
            &self.heading,
            "Âm sắc",
            [x, r.y + 34. * s],
            25. * s,
            self.text_tone(),
            false,
        );
        c.text(
            &self.font,
            "Tiếng quân, lời xướng và nhạc nền độc lập.",
            [x, r.y + 62. * s],
            14. * s,
            self.muted_tone(),
            false,
        );
        let rows = [
            (
                "Tiếng quân",
                self.cue_volume,
                Click::CueVolume(-10),
                Click::CueVolume(10),
                Click::Sound,
                self.sound,
            ),
            (
                "Lời xướng",
                self.voice_volume,
                Click::VoiceVolume(-10),
                Click::VoiceVolume(10),
                Click::VoiceToggle,
                self.voice_enabled,
            ),
            (
                "Nhạc nền",
                self.music.volume,
                Click::MusicVolume(-10),
                Click::MusicVolume(10),
                Click::MusicToggle,
                self.music.enabled,
            ),
        ];
        for (i, (label, volume, minus, plus, toggle, on)) in rows.into_iter().enumerate() {
            let y = r.y + (86. + 80. * i as f32) * s;
            c.text(
                &self.heading,
                label,
                [x, y + 9. * s],
                16. * s,
                self.text_tone(),
                false,
            );
            let bw = 84. * s;
            let mid = (right + x) / 2.;
            self.button(
                c,
                Rect {
                    x,
                    y: y + 20. * s,
                    width: bw,
                    height: 44. * s,
                },
                "-10%",
                minus,
                false,
                s,
            );
            self.button(
                c,
                Rect {
                    x: x + bw + 8. * s,
                    y: y + 20. * s,
                    width: bw,
                    height: 44. * s,
                },
                "+10%",
                plus,
                false,
                s,
            );
            c.text(
                &self.font,
                &format!("{volume}%"),
                [mid + 20. * s, y + 42. * s],
                18. * s,
                self.accent_tone(),
                true,
            );
            self.button(
                c,
                Rect {
                    x: right - 96. * s,
                    y: y + 20. * s,
                    width: 96. * s,
                    height: 44. * s,
                },
                if on { "Bật" } else { "Tắt" },
                toggle,
                false,
                s,
            );
            if let Some(hit) = self.hits.last_mut() {
                hit.label = format!("{label}: {}", if on { "Bật" } else { "Tắt" });
            }
        }
        c.text(
            &self.font,
            &format!("{} · {}", self.music.title(), self.music.status()),
            [x, r.y + 328. * s],
            13. * s,
            self.muted_tone(),
            false,
        );
        self.button(
            c,
            Rect {
                x,
                y: r.y + 345. * s,
                width: width * 0.47,
                height: 44. * s,
            },
            "Bản tiếp",
            Click::MusicNext,
            false,
            s,
        );
        self.button(
            c,
            Rect {
                x: x + width * 0.52,
                y: r.y + 345. * s,
                width: width * 0.48,
                height: 44. * s,
            },
            "Xong",
            Click::AudioClose,
            true,
            s,
        );
    }
    fn draw_puzzle_confirm(&mut self, c: &mut Canvas, l: &Layout, size: PhysicalSize<u32>) {
        let Some(confirm) = self.puzzle_confirm.as_ref() else {
            return;
        };
        let valid = self
            .model
            .puzzle
            .as_ref()
            .is_some_and(|p| confirm.matches(p.attempt()));
        let (title, lines, accept) = confirm.copy();
        let s = l.scale;
        let width = (size.width as f32 - 40. * s).min(460. * s);
        let height = 200. * s;
        let r = Rect {
            x: (size.width as f32 - width) / 2.,
            y: (size.height as f32 - height) / 2.,
            width,
            height,
        };
        c.rounded(
            Rect {
                x: 0.,
                y: 0.,
                width: size.width as f32,
                height: size.height as f32,
            },
            0.,
            [7, 4, 2, 145],
        );
        self.hits.clear();
        self.focus = None;
        self.faces
            .draw(c, r, MaterialPart::Card, 12. * s, false, None);
        let x = r.x + 22. * s;
        c.text(
            &self.heading,
            title,
            [x, r.y + 30. * s],
            23. * s,
            self.text_tone(),
            false,
        );
        let words = if valid {
            lines
        } else {
            ["Lượt giải đã đổi.", "Quay lại để xem thế hiện tại."]
        };
        for (i, line) in words.into_iter().enumerate() {
            c.text(
                &self.font,
                line,
                [x, r.y + (76. + i as f32 * 27.) * s],
                16. * s,
                self.text_tone(),
                false,
            );
        }
        let w = (r.width - 54. * s) / 2.;
        let cancel_rect = Rect {
            x,
            y: r.y + 136. * s,
            width: w,
            height: 48. * s,
        };
        let ok_rect = Rect {
            x: x + w + 10. * s,
            ..cancel_rect
        };
        if self.focus_button.is_none() || (!valid && self.focus_button != Some(0)) {
            self.focus_button = Some(0);
        }
        // Safe action is Vượng and receives focus first.
        self.button(
            c,
            cancel_rect,
            "Quay lại",
            Click::PuzzleConfirmCancel,
            true,
            s,
        );
        if valid {
            self.button(c, ok_rect, accept, Click::PuzzleConfirmAccept, false, s);
        } else {
            self.disabled_key(c, ok_rect, accept, s);
        }
    }

    fn draw_training_modal(&mut self, c: &mut Canvas, l: &Layout, size: PhysicalSize<u32>) {
        use dt_protocol::analysis::{Bound, Confidence, MoveClass, MoveTag, SkillFacet};
        let s = l.scale;
        let w = size.width as f32;
        let h = size.height as f32;
        let r = Rect {
            x: 20. * s,
            y: 76. * s,
            width: w - 40. * s,
            height: h - 96. * s,
        };
        self.faces
            .draw(c, r, MaterialPart::Card, 12. * s, false, None);
        let x = r.x + 22. * s;
        let y = r.y;
        let button = |x: f32, y: f32, width: f32| Rect {
            x,
            y,
            width: width * s,
            height: 46. * s,
        };
        let confidence = |v| match v {
            Confidence::High => "cao",
            Confidence::Medium => "vừa",
            Confidence::Low => "thấp",
            Confidence::Unknown => "chưa rõ",
        };
        let title = if self.training_modal == Some(TrainingModal::Game) {
            "Kỳ phổ · Phân tích ván"
        } else {
            "Hồ sơ luyện tập"
        };
        c.text(
            &self.heading,
            title,
            [w / 2., y + 25. * s],
            22. * s,
            self.text_tone(),
            true,
        );
        self.button(
            c,
            button(r.x + r.width - 118. * s, r.y + r.height - 58. * s, 96.),
            "Đóng",
            Click::TrainingClose,
            true,
            s,
        );
        if !self.model.message.is_empty() {
            c.text(
                &self.font,
                &self.model.message,
                [x, r.y + r.height - 58. * s],
                11. * s,
                self.red_tone(),
                false,
            );
        }
        if self.training_modal == Some(TrainingModal::Game) {
            let subject = self.model.review_subject;
            for (i, (side, label, action)) in [
                (Side::Red, "Đỏ", Click::ReviewRed),
                (Side::Black, "Đen", Click::ReviewBlack),
            ]
            .into_iter()
            .enumerate()
            {
                self.choice(
                    c,
                    button(x + i as f32 * 88. * s, y + 45. * s, 80.),
                    label,
                    action,
                    subject == side,
                    s,
                );
            }
            let panel = self.model.game_panel();
            let running = panel.as_ref().is_some_and(|p| {
                p.standing == dt_desktop::m3_analysis_session::AnalysisStanding::Running
            });
            let status = panel
                .as_ref()
                .map_or("Chưa phân tích", |p| p.standing.label());
            let summary = panel.and_then(|p| p.last_report.cloned());
            c.text(
                &self.font,
                status,
                [x + 184. * s, y + 68. * s],
                14. * s,
                self.accent_tone(),
                false,
            );
            self.button(
                c,
                button(r.x + r.width - 158. * s, y + 45. * s, 136.),
                if running { "Dừng" } else { "Phân tích" },
                if running {
                    Click::ReviewStop
                } else {
                    Click::ReviewAnalyze
                },
                !running,
                s,
            );
            if let Some((n, all)) = self.model.review_progress {
                c.text(
                    &self.font,
                    &format!("Tiến độ xét nước: {n}/{all}"),
                    [x, y + 102. * s],
                    14. * s,
                    self.good_tone(),
                    false,
                );
            }
            let (quality, coverage, limitation) = summary.map_or(
                (
                    "Chưa có kết quả".into(),
                    "".into(),
                    "Chỉ phân tích ván đã kết thúc.",
                ),
                |v| (v.quality, v.coverage, v.limitation),
            );
            c.text(
                &self.heading,
                &quality,
                [x, y + 124. * s],
                18. * s,
                self.text_tone(),
                false,
            );
            c.text(
                &self.font,
                &coverage,
                [r.x + r.width * 0.53, y + 124. * s],
                15. * s,
                self.accent_tone(),
                false,
            );
            c.text(
                &self.font,
                limitation,
                [x, y + 148. * s],
                12. * s,
                self.muted_tone(),
                false,
            );
            let rows = self
                .model
                .game_report
                .as_ref()
                .map(|v| v.moves.clone())
                .unwrap_or_default();
            let has_profile = self.model.game_report.as_ref().is_some_and(|v| {
                matches!(
                    &v.job.source,
                    dt_protocol::analysis::AnalysisSource::Game {
                        profile_id: Some(_),
                        ..
                    }
                )
            });
            c.text(
                &self.font,
                if has_profile {
                    "Ghế định danh: Host có thể cập nhật hồ sơ."
                } else {
                    "Hai người chung danh tính / ghế máy: không gán điểm cá nhân."
                },
                [x, y + 169. * s],
                12. * s,
                self.muted_tone(),
                false,
            );
            if let Some((index, row)) = self.review_detail.and_then(|i| rows.get(i).map(|r| (i, r)))
            {
                c.text(
                    &self.heading,
                    &format!("Nước #{} · {}", row.ply, String::from(row.played)),
                    [x, y + 194. * s],
                    17. * s,
                    self.text_tone(),
                    false,
                );
                let tags = row
                    .tags
                    .iter()
                    .map(|t| match t {
                        MoveTag::FoundMate => "Tìm thấy sát cục",
                        MoveTag::MissedMate => "Bỏ lỡ sát cục",
                        MoveTag::GoodDefence => "Phòng thủ tốt",
                        MoveTag::TurningPoint => "Bước ngoặt",
                    })
                    .collect::<Vec<_>>()
                    .join(" · ");
                c.text(
                    &self.font,
                    if tags.is_empty() {
                        "Không có nhận xét đặc biệt."
                    } else {
                        &tags
                    },
                    [x, y + 219. * s],
                    13. * s,
                    self.accent_tone(),
                    false,
                );
                for (n, (label, eval)) in [
                    ("Đã đi", row.played_eval.as_ref()),
                    ("Máy chọn", row.best.as_ref()),
                ]
                .into_iter()
                .enumerate()
                {
                    let yy = y + (246. + n as f32 * 54.) * s;
                    let desc = eval.map_or("Chưa có đánh giá".into(), |e| {
                        let score = match e.score {
                            dt_protocol::Score::Cp(v) => format!("{v:+} cp (Đỏ)"),
                            dt_protocol::Score::Mate(v) => format!("Sát cục {v:+} (Đỏ)"),
                        };
                        let bound = match e.bound {
                            Bound::Exact => "điểm",
                            Bound::Lower => "cận dưới",
                            Bound::Upper => "cận trên",
                        };
                        format!("{} · {bound} {score} · sâu {}", String::from(e.mv), e.depth)
                    });
                    c.text(
                        &self.font,
                        &format!("{label}: {desc}"),
                        [x, yy],
                        14. * s,
                        self.text_tone(),
                        false,
                    );
                    if let Some(e) = eval {
                        let pv =
                            e.pv.iter()
                                .take(7)
                                .map(|&mv| String::from(mv))
                                .collect::<Vec<_>>()
                                .join(" ");
                        c.text(
                            &self.font,
                            &format!("Biến máy: {pv}"),
                            [x, yy + 22. * s],
                            13. * s,
                            self.muted_tone(),
                            false,
                        );
                    }
                }
                self.button(
                    c,
                    button(x, r.y + r.height - 58. * s, 90.),
                    "Danh sách",
                    Click::ReviewDetailsBack,
                    false,
                    s,
                );
                self.button(
                    c,
                    button(x + 100. * s, r.y + r.height - 58. * s, 180.),
                    "Xem thế trước nước",
                    Click::ReviewInspect(index),
                    false,
                    s,
                );
                return;
            }
            for (i, row) in rows.iter().enumerate().skip(self.review_page * 3).take(3) {
                let ry = y + (190. + (i % 3) as f32 * 50.) * s;
                let class = match row.class {
                    MoveClass::Best => "Tốt nhất",
                    MoveClass::Good => "Tốt",
                    MoveClass::Inaccuracy => "Thiếu chính xác",
                    MoveClass::Mistake => "Sai lầm",
                    MoveClass::Blunder => "Sai lầm lớn",
                    MoveClass::Forced => "Bắt buộc",
                    MoveClass::Unclear => "Chưa rõ",
                };
                let actual = format!("#{} · {}", row.ply, String::from(row.played));
                let best = row.best.as_ref().map_or("—".into(), |b| String::from(b.mv));
                let points = row.quality.map_or("—".into(), |q| format!("{q}/100"));
                self.button(
                    c,
                    button(x, ry, 132.),
                    &actual,
                    Click::ReviewDetails(i),
                    false,
                    s,
                );
                c.text(
                    &self.font,
                    &format!("{class} · {points}"),
                    [x + 145. * s, ry + 23. * s],
                    16. * s,
                    self.text_tone(),
                    false,
                );
                c.text(
                    &self.font,
                    &format!("Máy xét: {best} · tin cậy {}", confidence(row.confidence)),
                    [r.x + r.width * 0.57, ry + 23. * s],
                    13. * s,
                    self.accent_tone(),
                    false,
                );
            }
            if rows.is_empty() {
                c.text(
                    &self.font,
                    "Không có nước được nhận xét để hiển thị.",
                    [x, y + 220. * s],
                    14. * s,
                    self.muted_tone(),
                    false,
                );
            }
            if self.review_page > 0 {
                self.button(
                    c,
                    button(x, r.y + r.height - 58. * s, 80.),
                    "Trước",
                    Click::ReviewPagePrev,
                    false,
                    s,
                );
            }
            if (self.review_page + 1) * 3 < rows.len() {
                self.button(
                    c,
                    button(x + 90. * s, r.y + r.height - 58. * s, 80.),
                    "Sau",
                    Click::ReviewPageNext,
                    false,
                    s,
                );
            }
        } else if let Some(profile) = self.profile_data.clone() {
            let Some(p) = dt_desktop::m3_presentation::profile_presentation(
                &profile,
                &profile.profile_id,
                &profile.scoring_version,
                &profile.model,
                &profile.eval_version,
            ) else {
                return;
            };
            let rx = r.x + r.width * 0.53;
            c.text(
                &self.heading,
                &p.challenge_points,
                [x, y + 62. * s],
                22. * s,
                self.accent_tone(),
                false,
            );
            c.text(
                &self.font,
                &p.quality,
                [x, y + 93. * s],
                16. * s,
                self.text_tone(),
                false,
            );
            c.text(
                &self.font,
                &p.estimate,
                [x, y + 120. * s],
                14. * s,
                self.text_tone(),
                false,
            );
            c.text(
                &self.font,
                &p.sample,
                [x, y + 146. * s],
                12. * s,
                self.muted_tone(),
                false,
            );
            c.text(
                &self.heading,
                "Năng lực theo mẫu",
                [x, y + 183. * s],
                17. * s,
                self.accent_tone(),
                false,
            );
            for (i, facet) in profile.facets.iter().take(5).enumerate() {
                let label = match facet.facet {
                    SkillFacet::Opening => "Khai cuộc",
                    SkillFacet::Middlegame => "Trung cuộc",
                    SkillFacet::Endgame => "Tàn cuộc",
                    SkillFacet::Tactics => "Chiến thuật",
                    SkillFacet::Defence => "Phòng thủ",
                };
                let quality = facet.quality.map_or("—".into(), |q| format!("{q}/100"));
                c.text(
                    &self.font,
                    &format!(
                        "{label}: {quality} · {} mẫu · {}",
                        facet.samples,
                        confidence(facet.confidence)
                    ),
                    [x, y + (212. + 27. * i as f32) * s],
                    13. * s,
                    self.text_tone(),
                    false,
                );
            }
            c.text(
                &self.heading,
                "Tiến trình",
                [rx, y + 183. * s],
                17. * s,
                self.accent_tone(),
                false,
            );
            if let Some(sample) = profile.trend.last() {
                c.text(
                    &self.font,
                    &format!(
                        "{} UTC · {} nước · {} điểm",
                        utc_day_date(sample.utc_day),
                        sample.scored_moves,
                        sample.challenge_points
                    ),
                    [rx, y + 212. * s],
                    16. * s,
                    self.text_tone(),
                    false,
                );
                if let Some(first) = profile
                    .trend
                    .first()
                    .filter(|f| f.utc_day != sample.utc_day)
                {
                    c.text(
                        &self.font,
                        &format!(
                            "Từ {} · {} nước · {} điểm",
                            utc_day_date(first.utc_day),
                            first.scored_moves,
                            first.challenge_points
                        ),
                        [rx, y + 235. * s],
                        12. * s,
                        self.muted_tone(),
                        false,
                    );
                }
            } else {
                c.text(
                    &self.font,
                    "Chưa có dữ liệu theo ngày.",
                    [rx, y + 212. * s],
                    13. * s,
                    self.muted_tone(),
                    false,
                );
            }
            c.text(
                &self.heading,
                "Gợi ý luyện tập",
                [rx, y + 250. * s],
                17. * s,
                self.accent_tone(),
                false,
            );
            let recs: Vec<_> = profile
                .recommendations
                .iter()
                .filter_map(|key| self.model.puzzles.iter().position(|p| &p.key == key))
                .take(2)
                .collect();
            if recs.is_empty() {
                c.text(
                    &self.font,
                    "Chưa có đề xuất phù hợp.",
                    [rx, y + 281. * s],
                    13. * s,
                    self.muted_tone(),
                    false,
                );
            }
            for (n, i) in recs.into_iter().enumerate() {
                let title = self.model.puzzles[i].title.clone();
                self.button(
                    c,
                    Rect {
                        x: rx,
                        y: y + (264. + 49. * n as f32) * s,
                        width: r.x + r.width - rx - 22. * s,
                        height: 46. * s,
                    },
                    &title,
                    Click::ProfilePuzzle(i),
                    false,
                    s,
                );
            }
            c.text(
                &self.font,
                "Điểm luyện tập cục bộ, không phải Elo thi đấu.",
                [x, r.y + r.height - 24. * s],
                12. * s,
                self.muted_tone(),
                false,
            );
        }
    }

    fn draw_material_selector(&mut self, c: &mut Canvas, l: &Layout, size: PhysicalSize<u32>) {
        let s = l.scale;
        let w = size.width as f32;
        let h = size.height as f32;
        // Preview belongs to a separate material painter; no game mutation.
        let r = Rect {
            x: 20. * s,
            y: 76. * s,
            width: w - 40. * s,
            height: h - 96. * s,
        };
        self.faces
            .draw(c, r, MaterialPart::Card, 12. * s, false, None);
        c.text(
            &self.heading,
            "Chọn bàn và quân cờ",
            [w / 2., r.y + 26. * s],
            22. * s,
            self.text_tone(),
            true,
        );
        let left = Rect {
            x: r.x + 14. * s,
            y: r.y + 52. * s,
            width: r.width * 0.48,
            height: r.height - 113. * s,
        };
        let preview = self.model.board().unwrap_or_else(|| {
            Board::try_from(dt_rules::Position::initial().board().to_vec()).expect("initial board")
        });
        let pair = self.board.materials();
        self.material_preview.set_materials(pair);
        if let Some(geo) = BoardGeometry::fit(left, Orientation::RedBelow) {
            self.material_preview.paint(
                c,
                geo,
                &self.font,
                &BoardView {
                    board: &preview,
                    legal: &[],
                    selected: None,
                    focus: None,
                    last_move: None,
                    drag: None,
                    animation: None,
                    drag_lift: 0.,
                    checked: None,
                    selected_response: MaterialResponse::default(),
                    pressed_response: None,
                },
            );
        }
        c.text(
            &self.font,
            &format!("{} · {}", pair.board.label(), pair.piece.label()),
            [left.x + left.width / 2., r.y + r.height - 35. * s],
            14. * s,
            self.accent_tone(),
            true,
        );
        let x = r.x + r.width * 0.53;
        let bw = r.width * 0.44;
        let mut y = r.y + 60. * s;
        c.text(
            &self.heading,
            "Bàn cờ",
            [x, y],
            17. * s,
            self.text_tone(),
            false,
        );
        y += 22. * s;
        let bwidth = (bw - 12. * s) / BoardMaterial::ALL.len() as f32;
        for (i, m) in BoardMaterial::ALL.into_iter().enumerate() {
            self.choice(
                c,
                Rect {
                    x: x + i as f32 * (bwidth + 4. * s),
                    y,
                    width: bwidth,
                    height: 48. * s,
                },
                m.label(),
                Click::BoardChoice(m),
                pair.board == m,
                s,
            );
        }
        y += 63. * s;
        c.text(
            &self.heading,
            "Quân cờ",
            [x, y],
            17. * s,
            self.text_tone(),
            false,
        );
        y += 22. * s;
        let pwidth = (bw - 5. * s) / 2.;
        for (i, m) in PieceMaterial::ALL.into_iter().enumerate() {
            self.choice(
                c,
                Rect {
                    x: x + (i % 2) as f32 * (pwidth + 5. * s),
                    y: y + (i / 2) as f32 * 54. * s,
                    width: pwidth,
                    height: 48. * s,
                },
                m.label(),
                Click::PieceChoice(m),
                pair.piece == m,
                s,
            );
        }
        y += 111. * s;
        let porcelain = pair.piece == PieceMaterial::Porcelain;
        let room_width = if porcelain { pwidth } else { bw };
        self.choice(
            c,
            Rect {
                x,
                y,
                width: room_width,
                height: 48. * s,
            },
            if self.daylight {
                "Đèn ngày"
            } else {
                "Đèn đêm"
            },
            Click::RoomLight,
            self.daylight,
            s,
        );
        if porcelain {
            self.choice(
                c,
                Rect {
                    x: x + pwidth + 5. * s,
                    y,
                    width: pwidth,
                    height: 48. * s,
                },
                "Men đêm (Đen)",
                Click::Glaze,
                self.dark_glaze,
                s,
            );
        }
        c.text(
            &self.font,
            "Đổi chất liệu, không đổi thế cờ.",
            [x, r.y + r.height - 78. * s],
            14. * s,
            self.muted_tone(),
            false,
        );
        self.button(
            c,
            Rect {
                x: r.x + r.width - 115. * s,
                y: r.y + r.height - 60. * s,
                width: 100. * s,
                height: 48. * s,
            },
            "Xong",
            Click::MaterialsClose,
            true,
            s,
        );
    }
    fn puzzle_text(
        &self,
        c: &mut Canvas,
        text: &str,
        column: [f32; 2],
        y: &mut f32,
        s: f32,
        color: [u8; 4],
    ) {
        let [x, width] = column;
        // Wrap measured text instead of overlaying the board or controls.
        let size = 12. * s;
        let mut line = String::new();
        for word in text.split_whitespace() {
            let candidate = if line.is_empty() {
                word.to_owned()
            } else {
                format!("{line} {word}")
            };
            let measured: f32 = candidate
                .chars()
                .map(|ch| self.font.metrics(ch, size).advance_width)
                .sum();
            if measured > width && !line.is_empty() {
                c.text(&self.font, &line, [x, *y], size, color, false);
                *y += 16. * s;
                line = word.to_owned();
            } else {
                line = candidate;
            }
        }
        if !line.is_empty() {
            c.text(&self.font, &line, [x, *y], size, color, false);
            *y += 16. * s;
        }
    }
    fn rail_text(
        &self,
        c: &mut Canvas,
        text: &str,
        column: [f32; 2],
        y: &mut f32,
        s: f32,
        color: [u8; 4],
    ) {
        let [x, width] = column;
        let size = 16. * s;
        let mut line = String::new();
        for word in text.split_whitespace() {
            let next = if line.is_empty() {
                word.to_owned()
            } else {
                format!("{line} {word}")
            };
            let measured = next
                .chars()
                .map(|ch| self.font.metrics(ch, size).advance_width)
                .sum::<f32>();
            if measured > width && !line.is_empty() {
                c.text(&self.font, &line, [x, *y], size, color, false);
                *y += 21. * s;
                line = word.to_owned();
            } else {
                line = next;
            }
        }
        if !line.is_empty() {
            c.text(&self.font, &line, [x, *y], size, color, false);
            *y += 21. * s;
        }
    }
    fn catalog_indices(&self) -> Vec<usize> {
        self.model
            .puzzles
            .iter()
            .enumerate()
            .filter_map(|(i, p)| {
                self.puzzle_filter
                    .is_none_or(|f| p.difficulty == f)
                    .then_some(i)
            })
            .collect()
    }
    fn catalog_page_by(&mut self, delta: isize) {
        let entries = self.catalog_indices();
        if entries.is_empty() {
            return;
        }
        let current = entries
            .iter()
            .position(|&i| i == self.puzzle_selected)
            .unwrap_or(0);
        let page = (current / 3)
            .saturating_add_signed(delta)
            .min((entries.len() - 1) / 3);
        self.puzzle_selected = entries[page * 3];
        self.focus_button = None;
        self.request();
    }
    fn catalog_scroll(&mut self, delta: MouseScrollDelta) {
        if !self.puzzle_catalog_open || self.training_modal.is_some() || self.materials_open {
            return;
        }
        let amount = match delta {
            MouseScrollDelta::LineDelta(_, y) => y * 60.,
            MouseScrollDelta::PixelDelta(p) => p.y as f32,
        };
        self.puzzle_scroll += amount;
        let steps = (self.puzzle_scroll / 60.).trunc() as isize;
        if steps != 0 {
            self.puzzle_scroll -= steps as f32 * 60.;
            self.catalog_page_by(-steps.clamp(-10, 10));
        }
    }
    fn draw_puzzle_catalog(&mut self, c: &mut Canvas, l: &Layout, size: PhysicalSize<u32>) {
        use dt_protocol::puzzle::{Difficulty, PuzzleGoal};
        let s = l.scale;
        let w = size.width as f32;
        let h = size.height as f32;
        let r = Rect {
            x: 20. * s,
            y: 76. * s,
            width: w - 40. * s,
            height: h - 96. * s,
        };
        self.faces
            .draw(c, r, MaterialPart::Card, 12. * s, false, None);
        let x = r.x + 22. * s;
        let lw = (r.width - 66. * s) * 0.45;
        let rx = x + lw + 22. * s;
        let rw = r.x + r.width - 22. * s - rx;
        c.text(
            &self.heading,
            "Cờ thế",
            [x, r.y + 30. * s],
            25. * s,
            self.text_tone(),
            false,
        );
        let filter_width = (lw - 12. * s) / 4.;
        for (n, (filter, label)) in [
            (None, "Tất cả"),
            (Some(Difficulty::Easy), "Dễ"),
            (Some(Difficulty::Medium), "Vừa"),
            (Some(Difficulty::Hard), "Khó"),
        ]
        .into_iter()
        .enumerate()
        {
            self.choice(
                c,
                Rect {
                    x: x + n as f32 * (filter_width + 4. * s),
                    y: r.y + 49. * s,
                    width: filter_width,
                    height: 44. * s,
                },
                label,
                Click::PuzzleFilter(filter),
                self.puzzle_filter == filter,
                s,
            );
        }
        self.button(
            c,
            Rect {
                x: w - 152. * s,
                y: 10. * s,
                width: 132. * s,
                height: 48. * s,
            },
            "Trang chủ",
            Click::PuzzleBack,
            false,
            s,
        );
        // Keep global indices, clone only the three visible public entries
        // and the selected preview; never clone all 1,039 boards per frame.
        let entries = self.catalog_indices();
        let saved = self.model.saved_puzzles();
        self.puzzle_saved.clear();
        if entries.is_empty() {
            c.text(
                &self.heading,
                "Không có thế ở mức này",
                [w / 2., h / 2.],
                20. * s,
                self.text_tone(),
                true,
            );
            return;
        }
        let selected_position = entries
            .iter()
            .position(|&i| i == self.puzzle_selected)
            .unwrap_or(0);
        self.puzzle_selected = entries[selected_position];
        let page = selected_position / 3;
        for (row_ix, &i) in entries.iter().skip(page * 3).take(3).enumerate() {
            let entry = self.model.puzzles[i].clone();
            let goal = match entry.goal {
                PuzzleGoal::RedWin => "Đỏ thắng",
                PuzzleGoal::Draw => "Giữ hòa",
            };
            let difficulty = match entry.difficulty {
                Difficulty::Easy => "Dễ",
                Difficulty::Medium => "Vừa",
                Difficulty::Hard => "Khó",
            };
            let row = Rect {
                x,
                y: r.y + (104. + 76. * row_ix as f32) * s,
                width: lw,
                height: 68. * s,
            };
            self.home_mode_tile(
                c,
                row,
                (
                    entry.title.split(" (").next().unwrap_or(&entry.title),
                    &format!("{goal} · {difficulty}"),
                ),
                Click::PuzzleSelect(i),
                self.puzzle_selected == i,
                s,
            );
        }
        let bottom = r.y + r.height;
        if page > 0 {
            self.button(
                c,
                Rect {
                    x,
                    y: bottom - 64. * s,
                    width: 98. * s,
                    height: 48. * s,
                },
                "Trước",
                Click::PuzzlePagePrev,
                false,
                s,
            );
        }
        if (page + 1) * 3 < entries.len() {
            self.button(
                c,
                Rect {
                    x: x + lw - 98. * s,
                    y: bottom - 64. * s,
                    width: 98. * s,
                    height: 48. * s,
                },
                "Sau",
                Click::PuzzlePageNext,
                false,
                s,
            );
        }
        c.text(
            &self.font,
            &format!("{}/{}", selected_position + 1, entries.len()),
            [x + lw / 2., bottom - 39. * s],
            16. * s,
            self.text_tone(),
            true,
        );
        c.line(
            [rx - 11. * s, r.y + 20. * s],
            [rx - 11. * s, bottom - 20. * s],
            1.,
            [100, 69, 39, 255],
        );
        let entry = self.model.puzzles[self.puzzle_selected].clone();
        let goal = match entry.goal {
            PuzzleGoal::RedWin => "Mục tiêu: Đỏ thắng",
            PuzzleGoal::Draw => "Mục tiêu: giữ hòa",
        };
        let (title, meaning) = entry
            .title
            .split_once(" (")
            .map_or((entry.title.as_str(), None), |(title, meaning)| {
                (title, meaning.strip_suffix(')'))
            });
        c.text(
            &self.heading,
            title,
            [rx, r.y + 30. * s],
            23. * s,
            self.text_tone(),
            false,
        );
        let mut detail_y = r.y + 52. * s;
        if let Some(meaning) = meaning {
            self.puzzle_text(
                c,
                meaning,
                [rx, rw - 8. * s],
                &mut detail_y,
                s,
                self.muted_tone(),
            );
        }
        c.text(
            &self.font,
            goal,
            [rx, detail_y + 9. * s],
            17. * s,
            self.accent_tone(),
            false,
        );
        let preview_top = detail_y + 23. * s;
        let preview = Rect {
            x: rx,
            y: preview_top,
            width: rw,
            height: (bottom - 126. * s - preview_top).max(1.),
        };
        if let Some(geo) = BoardGeometry::fit(preview, Orientation::RedBelow) {
            self.material_preview.paint(
                c,
                geo,
                &self.font,
                &BoardView {
                    board: entry.start.board(),
                    legal: &[],
                    selected: None,
                    focus: None,
                    last_move: None,
                    drag: None,
                    animation: None,
                    drag_lift: 0.,
                    selected_response: MaterialResponse::default(),
                    pressed_response: None,
                    checked: None,
                },
            );
        }
        c.text(
            &self.font,
            "Tự giải trước; học lời giải khi muốn.",
            [rx, bottom - 76. * s],
            14. * s,
            self.muted_tone(),
            false,
        );
        let previous = saved.iter().find(|a| a.puzzle == entry.key);
        if let Some(previous) = previous {
            self.puzzle_saved.push(previous.attempt_id.clone());
            let half = (rw - 8. * s) / 2.;
            self.button(
                c,
                Rect {
                    x: rx,
                    y: bottom - 64. * s,
                    width: half,
                    height: 48. * s,
                },
                "Mở lượt cũ",
                Click::PuzzleSaved(0),
                false,
                s,
            );
            self.button(
                c,
                Rect {
                    x: rx + half + 8. * s,
                    y: bottom - 64. * s,
                    width: half,
                    height: 48. * s,
                },
                "Tự giải",
                Click::PuzzleStart(self.puzzle_selected),
                true,
                s,
            );
        } else {
            self.button(
                c,
                Rect {
                    x: rx,
                    y: bottom - 64. * s,
                    width: rw,
                    height: 48. * s,
                },
                "Tự giải",
                Click::PuzzleStart(self.puzzle_selected),
                true,
                s,
            );
        }
    }

    fn draw_puzzle_hud(&mut self, c: &mut Canvas, l: &Layout, now: Instant) {
        use dt_desktop::m3_analysis_session::AnalysisStanding;
        use dt_protocol::puzzle::{AttemptMode, AttemptPhase, HintLevel, PuzzleGoal};
        let Some(p) = self.model.puzzle.as_ref() else {
            return;
        };
        let attempt = p.attempt().clone();
        let study = p.study().is_some();
        let title = self
            .model
            .puzzles
            .iter()
            .find(|entry| entry.key == attempt.puzzle)
            .map_or("Cờ thế".to_owned(), |entry| entry.title.clone());
        let s = l.scale;
        let w = c.width() as f32;
        let h = c.height() as f32;
        let rail = 150. * s;
        let left = 20. * s;
        let right = w - 20. * s - rail;
        let mut yy = 86. * s;
        self.rail_text(
            c,
            if study {
                "Học lời giải"
            } else {
                "Cờ thế"
            },
            [left, rail],
            &mut yy,
            s,
            self.accent_tone(),
        );
        self.rail_text(
            c,
            title.split(" (").next().unwrap_or(&title),
            [left, rail],
            &mut yy,
            s,
            self.text_tone(),
        );
        yy += 8. * s;
        self.rail_text(
            c,
            match attempt.goal {
                PuzzleGoal::RedWin => "Đỏ cần thắng",
                PuzzleGoal::Draw => "Đỏ cần hòa",
            },
            [left, rail],
            &mut yy,
            s,
            self.accent_tone(),
        );
        let status = if study {
            "Chỉ xem, không đi quân"
        } else if attempt.phase == AttemptPhase::Finished {
            "Đã kết thúc"
        } else if attempt.phase == AttemptPhase::Submitted {
            "Đã nộp lượt giải"
        } else if attempt.phase == AttemptPhase::Cancelled {
            "Đã hủy"
        } else if attempt.state.status == Status::Paused {
            "Tạm dừng"
        } else if self.model.machine_turn() {
            "Máy đang nghĩ"
        } else {
            "Bạn đến lượt"
        };
        self.rail_text(c, status, [left, rail], &mut yy, s, self.text_tone());
        if study {
            if let Some(label) = self.model.study_label() {
                self.rail_text(c, &label, [left, rail], &mut yy, s, self.text_tone());
            }
        } else {
            let hint = match attempt.highest_hint {
                HintLevel::None => "Chưa dùng gợi ý",
                HintLevel::Idea => "Đã gợi ý quân",
                HintLevel::Move => "Đã gợi ý nước",
            };
            self.rail_text(c, hint, [left, rail], &mut yy, s, self.muted_tone());
            if attempt.solution_seen {
                self.rail_text(
                    c,
                    "Đã học đáp án. Không tính độc lập.",
                    [left, rail],
                    &mut yy,
                    s,
                    self.accent_tone(),
                );
            }
        }
        self.button(
            c,
            Rect {
                x: left,
                y: h - 66. * s,
                width: rail,
                height: 48. * s,
            },
            "Chất liệu",
            Click::Materials,
            false,
            s,
        );
        if !study {
            let captured = self.model.capture_trays();
            let tray_width = (w - 352. * s - 8. * s) / 2.;
            self.draw_capture_tray(
                c,
                Rect {
                    x: 176. * s,
                    y: h - 64. * s,
                    width: tray_width,
                    height: 50. * s,
                },
                Side::Red,
                &captured.red,
                l,
                now,
            );
            self.draw_capture_tray(
                c,
                Rect {
                    x: 184. * s + tray_width,
                    y: h - 64. * s,
                    width: tray_width,
                    height: 50. * s,
                },
                Side::Black,
                &captured.black,
                l,
                now,
            );
        }
        let mut by = 82. * s;
        let row = |app: &mut Self,
                   c: &mut Canvas,
                   y: &mut f32,
                   label: &str,
                   action: Click,
                   primary: bool| {
            app.button(
                c,
                Rect {
                    x: right,
                    y: *y,
                    width: rail,
                    height: 48. * s,
                },
                label,
                action,
                primary,
                s,
            );
            *y += 57. * s;
        };
        if study {
            row(self, c, &mut by, "Nước trước", Click::Previous, false);
            row(self, c, &mut by, "Nước sau", Click::Next, true);
            row(self, c, &mut by, "Biến trước", Click::StudyPrevLine, false);
            row(self, c, &mut by, "Biến sau", Click::StudyNextLine, false);
            row(self, c, &mut by, "Thoát lời giải", Click::StudyClose, false);
            return;
        }
        if self.model.can_hint() {
            row(self, c, &mut by, "Gợi ý quân", Click::PuzzleIdea, false);
            row(self, c, &mut by, "Gợi ý nước", Click::Hint, false);
        }
        if attempt.phase == AttemptPhase::Active && attempt.mode == AttemptMode::SelfSolve {
            if attempt.state.status == Status::Paused {
                row(self, c, &mut by, "Tiếp tục", Click::Pause, true);
            }
            row(self, c, &mut by, "Nộp sớm", Click::PuzzleSubmit, false);
        }
        if attempt.phase == AttemptPhase::Finished && !attempt.ready_for_assessment() {
            row(self, c, &mut by, "Nộp lượt giải", Click::PuzzleSubmit, true);
        }
        row(self, c, &mut by, "Học lời giải", Click::PuzzleStudy, false);
        row(self, c, &mut by, "Giải lại", Click::PuzzleRetry, false);
        if let Some(panel) = self.model.puzzle_panel() {
            if attempt.ready_for_assessment() {
                let running = panel.standing == AnalysisStanding::Running;
                let report = panel.last_report.cloned();
                let standing = panel.standing.label();
                self.button(
                    c,
                    Rect {
                        x: right,
                        y: h - 66. * s,
                        width: rail,
                        height: 48. * s,
                    },
                    if running {
                        "Dừng chấm"
                    } else {
                        "Phân tích"
                    },
                    if running {
                        Click::PuzzleStop
                    } else {
                        Click::PuzzleAnalyze
                    },
                    !running,
                    s,
                );
                self.rail_text(c, standing, [right, rail], &mut by, s, self.accent_tone());
                if let Some(report) = report {
                    self.rail_text(
                        c,
                        &report.coverage,
                        [right, rail],
                        &mut by,
                        s,
                        self.text_tone(),
                    );
                    self.rail_text(
                        c,
                        &report.quality,
                        [right, rail],
                        &mut by,
                        s,
                        self.text_tone(),
                    );
                    if let Some(grade) = report.goal {
                        self.rail_text(
                            c,
                            grade.outcome,
                            [right, rail],
                            &mut by,
                            s,
                            self.accent_tone(),
                        );
                        self.rail_text(
                            c,
                            &grade.points,
                            [right, rail],
                            &mut by,
                            s,
                            self.text_tone(),
                        );
                        self.rail_text(
                            c,
                            grade.comparison,
                            [right, rail],
                            &mut by,
                            s,
                            self.muted_tone(),
                        );
                    }
                }
                return;
            }
        }
        if let Some(sq) = self.model.hint_origin {
            self.rail_text(
                c,
                &format!("Gợi ý quân: {sq}"),
                [right, rail],
                &mut by,
                s,
                self.accent_tone(),
            );
        } else if let Some(mv) = self.model.hint_move {
            self.rail_text(
                c,
                &format!("Gợi ý: {}{}", mv.from(), mv.to()),
                [right, rail],
                &mut by,
                s,
                self.accent_tone(),
            );
        } else if self.model.hint_pending() {
            self.rail_text(
                c,
                "Đang tìm gợi ý…",
                [right, rail],
                &mut by,
                s,
                self.accent_tone(),
            );
        }
        if !attempt.solution_seen && yy < h - 130. * s {
            self.rail_text(
                c,
                "Xem lời giải sẽ không tính tự giải độc lập.",
                [left, rail],
                &mut yy,
                s,
                self.muted_tone(),
            );
        }
    }
    fn home_mode_tile(
        &mut self,
        c: &mut Canvas,
        r: Rect,
        labels: (&str, &str),
        action: Click,
        chosen: bool,
        s: f32,
    ) {
        let (title, subtitle) = labels;
        let pose = self.material_press_pose(r, action);
        // Tướng: a chosen direction is ready, not the one solid Vượng
        // action. In-place lacquer press still uses actual material.
        self.faces
            .draw(c, r, MaterialPart::Key, 4. * s, false, pose);
        let text = self.text_tone();
        let detail = self.muted_tone();
        let short = r.height < 60. * s;
        self.calligraphy(
            c,
            title,
            [r.x + 18. * s, r.y + if short { 16. * s } else { 24. * s }],
            if short { 19. * s } else { 23. * s },
            text,
            false,
        );
        c.text(
            &self.font,
            subtitle,
            [
                r.x + 18. * s,
                r.y + r.height - if short { 13. * s } else { 18. * s },
            ],
            if short { 14. * s } else { 15. * s },
            detail,
            false,
        );
        if chosen && action != Click::QuickPlay {
            c.line(
                [r.x + 3. * s, r.y + 3. * s],
                [r.x + 3. * s, r.y + r.height - 3. * s],
                2. * s,
                self.accent_tone(),
            );
            let mark = [r.x + r.width - 32. * s, r.y + 22. * s];
            c.line(
                mark,
                [mark[0] + 5. * s, mark[1] + 5. * s],
                2.5 * s,
                self.accent_tone(),
            );
            c.line(
                [mark[0] + 5. * s, mark[1] + 5. * s],
                [mark[0] + 14. * s, mark[1] - 5. * s],
                2.5 * s,
                self.accent_tone(),
            );
        }
        if self.focus_button == Some(self.hits.len()) {
            c.line([r.x, r.y], [r.x + r.width, r.y], 3. * s, self.text_tone());
            c.line(
                [r.x, r.y + r.height],
                [r.x + r.width, r.y + r.height],
                3. * s,
                self.text_tone(),
            );
        }
        self.hits.push(Hit {
            rect: r,
            action,
            label: format!(
                "{title}. {subtitle}{}",
                if chosen && action != Click::QuickPlay {
                    ". Đã chọn"
                } else {
                    ""
                }
            ),
        });
    }
    fn hall_slip(&mut self, c: &mut Canvas, r: Rect, title: &str, action: Click, s: f32) {
        let pose = self.material_press_pose(r, action);
        let focus = self.focus_button == Some(self.hits.len());
        if pose.is_some()
            || self.pointer.into_iter().all(f32::is_finite) && r.contains(self.pointer)
        {
            self.faces
                .draw(c, r, MaterialPart::Key, 3. * s, false, pose);
        }
        if matches!(
            action,
            Click::VsEngine | Click::Local | Click::CoUp | Click::PuzzleCatalog
        ) {
            let size = 23. * s;
            let width = title
                .chars()
                .map(|ch| self.brush.metrics(ch, size).advance_width)
                .sum::<f32>();
            let fitted = size * ((r.width - 14. * s) / width.max(1.)).min(1.);
            let local = action == Click::Local;
            self.calligraphy(
                c,
                title,
                [
                    r.x + 7. * s,
                    r.center()[1] - if local { 7. * s } else { 0. },
                ],
                fitted,
                self.text_tone(),
                false,
            );
            if local {
                c.text(
                    &self.font,
                    "Chung một thiết bị",
                    [r.x + 7. * s, r.y + r.height - 10. * s],
                    12. * s,
                    self.muted_tone(),
                    false,
                );
            }
        } else {
            c.text(
                &self.heading,
                title,
                [r.x + 7. * s, r.center()[1]],
                18. * s,
                self.text_tone(),
                false,
            );
        }
        c.line(
            [r.x + 6. * s, r.y + r.height - 3. * s],
            [r.x + r.width - 6. * s, r.y + r.height - 3. * s],
            1. * s,
            [112, 77, 41, 255],
        );
        if focus {
            c.line([r.x, r.y], [r.x + r.width, r.y], 2. * s, self.text_tone());
            c.line(
                [r.x, r.y + r.height],
                [r.x + r.width, r.y + r.height],
                2. * s,
                self.text_tone(),
            );
        }
        self.hits.push(Hit {
            rect: r,
            action,
            label: if action == Click::Local {
                format!("{title}. Hai người chơi chung một thiết bị")
            } else {
                title.to_owned()
            },
        });
    }
    fn draw_home(&mut self, c: &mut Canvas, l: &Layout, size: PhysicalSize<u32>) {
        if self.home_setup || self.home_options {
            self.draw_home_setup(c, l, size);
            return;
        }
        let s = l.scale;
        let w = size.width as f32;
        let h = size.height as f32;
        let left = 20. * s;
        let right = w - 170. * s;
        let rail = 150. * s;
        // The kỳ án IS the screen's object, not another dashboard card.
        // A real material board stands in the middle of the same room as play.
        // It is deliberately a read-only preview: no pending move, no legal dots.
        let board = Board::try_from(dt_rules::Position::initial().board().to_vec())
            .expect("standard board");
        self.material_preview.set_materials(self.board.materials());
        self.material_preview.paint(
            c,
            l.geo,
            &self.font,
            &BoardView {
                board: &board,
                legal: &[],
                selected: None,
                focus: None,
                last_move: None,
                drag: None,
                animation: None,
                drag_lift: 0.,
                checked: None,
                selected_response: MaterialResponse::default(),
                pressed_response: None,
            },
        );
        c.text(
            &self.font,
            "Bàn cờ đang chờ",
            [w / 2., h - 35. * s],
            15. * s,
            self.muted_tone(),
            true,
        );
        self.calligraphy(
            c,
            "Kỳ đài",
            [left, 92. * s],
            27. * s,
            self.text_tone(),
            false,
        );
        c.text(
            &self.font,
            "Chọn lối chơi",
            [left, 122. * s],
            15. * s,
            self.muted_tone(),
            false,
        );
        for (i, (label, action)) in [
            ("Đấu máy", Click::VsEngine),
            ("Đấu tại chỗ", Click::Local),
            ("Cờ úp", Click::CoUp),
            ("Cờ thế", Click::PuzzleCatalog),
        ]
        .into_iter()
        .enumerate()
        {
            if action == Click::PuzzleCatalog && self.model.puzzles.is_empty() {
                continue;
            }
            self.hall_slip(
                c,
                Rect {
                    x: left,
                    y: (145. + 57. * i as f32) * s,
                    width: rail,
                    height: 48. * s,
                },
                label,
                action,
                s,
            );
        }
        let mut y = 91. * s;
        self.rail_text(
            c,
            "Một ván với máy",
            [right, rail],
            &mut y,
            s,
            self.accent_tone(),
        );
        y += 7. * s;
        self.rail_text(
            c,
            &self.model.quick_description(),
            [right, rail],
            &mut y,
            s,
            self.text_tone(),
        );
        if self.model.auto_reviewing() {
            y += 8. * s;
            self.rail_text(
                c,
                "Đang chấm ván trước.",
                [right, rail],
                &mut y,
                s,
                self.accent_tone(),
            );
        }
        self.hall_slip(
            c,
            Rect {
                x: right,
                y: 220. * s,
                width: rail,
                height: 48. * s,
            },
            "Tùy chỉnh",
            Click::MachineOptions,
            s,
        );
        if let Some(status) = self.model.learning_status() {
            let mut yy = 292. * s;
            self.rail_text(c, &status, [right, rail], &mut yy, s, self.muted_tone());
        }
        let resumable = self
            .model
            .match_status()
            .is_some_and(|v| v == Status::Active || v == Status::Paused);
        let saved = self.model.co_up_state().is_some() || self.model.snapshot().is_some();
        if saved {
            let rect = Rect {
                x: right,
                y: h - 124. * s,
                width: rail,
                height: 48. * s,
            };
            if resumable {
                self.button(c, rect, "Tiếp tục ván", Click::Continue, true, s);
            } else {
                self.hall_slip(c, rect, "Xem ván cũ", Click::Continue, s);
            }
        }
        // Vượng: exactly one solid action. A paused/living game takes
        // precedence; Quick Play remains a quiet accessible alternative.
        self.button(
            c,
            Rect {
                x: right,
                y: h - 67. * s,
                width: rail,
                height: 50. * s,
            },
            "Chơi nhanh",
            Click::QuickPlay,
            !resumable,
            s,
        );
        if let Some(hit) = self.hits.last_mut() {
            hit.label = format!("Chơi nhanh. {}", self.model.quick_description());
        }
    }
    fn draw_home_setup(&mut self, c: &mut Canvas, l: &Layout, size: PhysicalSize<u32>) {
        let s = l.scale;
        let w = size.width as f32;
        let r = Rect {
            x: 20. * s,
            y: 76. * s,
            width: w - 40. * s,
            height: size.height as f32 - 96. * s,
        };
        self.faces
            .draw(c, r, MaterialPart::Card, 12. * s, false, None);
        let x = r.x + 22. * s;
        let y = r.y;
        let gap = 22. * s;
        let lw = (r.width - 66. * s) * 0.46;
        let rx = x + lw + gap;
        let rw = r.x + r.width - 22. * s - rx;
        let key = |x: f32, y: f32, width: f32, height: f32| Rect {
            x,
            y,
            width,
            height: height * s,
        };
        let seat = self.model.engine_choice;
        let bottom = r.y + r.height;
        if self.home_options {
            c.text(
                &self.heading,
                "Tùy chọn ván cờ",
                [x, y + 30. * s],
                23. * s,
                self.text_tone(),
                false,
            );
            c.text(
                &self.font,
                "Thời gian mỗi bên",
                [x, y + 65. * s],
                17. * s,
                self.text_tone(),
                false,
            );
            for (i, (action, label, control)) in [
                (Click::Untimed, "Không giới hạn", None),
                (
                    Click::Standard,
                    "60 phút + 30 giây",
                    Some(TimeControl::STANDARD),
                ),
                (Click::Rapid, "10 phút + 5 giây", Some(TimeControl::RAPID)),
                (Click::Blitz, "5 phút + 3 giây", Some(TimeControl::BLITZ)),
            ]
            .into_iter()
            .enumerate()
            {
                self.choice(
                    c,
                    key(x, y + (82. + 54. * i as f32) * s, lw, 48.),
                    label,
                    action,
                    self.model.chosen_control() == control,
                    s,
                );
            }
            c.text(
                &self.font,
                "Luật chơi",
                [rx, y + 65. * s],
                17. * s,
                self.text_tone(),
                false,
            );
            let choices = [
                (Click::Casual, "Phổ thông", Ruleset::CasualV1),
                (Click::Wxf, "WXF 2018", Ruleset::Wxf2018),
                (Click::Cxa, "CXA 2020", Ruleset::Cxa2020),
            ];
            if self.model.co_up_choice {
                c.text(
                    &self.font,
                    "Cờ úp dùng luật riêng.",
                    [rx, y + 106. * s],
                    17. * s,
                    self.accent_tone(),
                    false,
                );
            } else {
                for (i, (action, label, rule)) in choices.into_iter().enumerate() {
                    self.choice(
                        c,
                        key(rx, y + (82. + 54. * i as f32) * s, rw, 48.),
                        label,
                        action,
                        self.model.ruleset == rule,
                        s,
                    );
                }
                if self.model.ruleset == Ruleset::Cxa2020 {
                    c.text(
                        &self.font,
                        if self
                            .model
                            .chosen_control()
                            .is_some_and(TimeControl::is_rapid)
                        {
                            "Áp dụng luật cờ nhanh."
                        } else {
                            "Áp dụng luật tiêu chuẩn."
                        },
                        [rx, y + 252. * s],
                        15. * s,
                        self.accent_tone(),
                        false,
                    );
                }
            }
            c.text(
                &self.font,
                "Bạn có thể đổi các tùy chọn trước mỗi ván.",
                [x, bottom - 85. * s],
                15. * s,
                self.muted_tone(),
                false,
            );
            self.button(
                c,
                key(rx, bottom - 64. * s, rw, 52.),
                "Xong",
                Click::HomeOptions,
                true,
                s,
            );
            return;
        }
        c.text(
            &self.heading,
            "Chơi cờ",
            [x, y + 30. * s],
            25. * s,
            self.text_tone(),
            false,
        );
        c.text(
            &self.font,
            "Chọn cách bạn muốn chơi",
            [x, y + 61. * s],
            17. * s,
            self.muted_tone(),
            false,
        );
        let modes = [
            (
                "Đấu tại chỗ",
                "Hai người chung một thiết bị",
                Click::Local,
                seat.is_none() && !self.model.co_up_choice,
            ),
            (
                "Đấu máy",
                "Luyện tập với máy offline",
                Click::VsEngine,
                seat.is_some() && !self.model.co_up_choice,
            ),
            (
                "Cờ úp",
                "Hai người hoặc đấu máy",
                Click::CoUp,
                self.model.co_up_choice,
            ),
        ];
        for (i, (title, subtitle, action, chosen)) in modes.into_iter().enumerate() {
            self.home_mode_tile(
                c,
                key(x, y + (76. + 77. * i as f32) * s, lw, 67.),
                (title, subtitle),
                action,
                chosen,
                s,
            );
        }
        self.hall_slip(
            c,
            key(x, bottom - 120. * s, lw, 48.),
            "Về kỳ đài",
            Click::HomeSetupBack,
            s,
        );
        if self.model.puzzles.is_empty() {
            c.text(
                &self.font,
                "Đỏ thường đi trước.",
                [x, bottom - 42. * s],
                15. * s,
                self.accent_tone(),
                false,
            );
        } else {
            self.hall_slip(
                c,
                key(x, bottom - 66. * s, lw, 52.),
                "Cờ thế",
                Click::PuzzleCatalog,
                s,
            );
        }
        c.line(
            [rx - 11. * s, y + 20. * s],
            [rx - 11. * s, bottom - 20. * s],
            1. * s,
            [100, 69, 39, 255],
        );
        let title = if self.model.co_up_choice {
            "Cờ úp"
        } else if seat.is_some() {
            "Đấu máy"
        } else {
            "Đấu tại chỗ"
        };
        c.text(
            &self.heading,
            title,
            [rx, y + 30. * s],
            25. * s,
            self.text_tone(),
            false,
        );
        let mut yy = y + 56. * s;
        if let Some(seat) = seat {
            // Điểm luyện tập tính từ cờ thường, nên cờ úp chưa có mức Thích nghi.
            let covered = self.model.co_up_choice;
            let adaptive = self.model.adaptive_choice && !covered;
            c.text(
                &self.font,
                "Bạn cầm bên nào?",
                [rx, yy + 9. * s],
                16. * s,
                self.text_tone(),
                false,
            );
            yy += 18. * s;
            let half = (rw - 8. * s) / 2.;
            for (i, (action, label, chosen)) in [
                (Click::HumanRed, "Đỏ", seat.side == Side::Black),
                (Click::HumanBlack, "Đen", seat.side == Side::Red),
            ]
            .into_iter()
            .enumerate()
            {
                self.choice(
                    c,
                    key(rx + i as f32 * (half + 8. * s), yy, half, 48.),
                    label,
                    action,
                    chosen,
                    s,
                );
            }
            yy += 67. * s;
            c.text(
                &self.font,
                "Độ khó",
                [rx, yy],
                16. * s,
                self.text_tone(),
                false,
            );
            yy += 14. * s;
            // Cờ úp chưa có hai mức sau.
            let count = if covered { 3 } else { 5 };
            let part = (rw - 6. * s * (count - 1) as f32) / count as f32;
            for (i, (action, label, chosen)) in [
                (Click::Easy, "Dễ", !adaptive && seat.level == Level::Easy),
                (
                    Click::Medium,
                    "Vừa",
                    !adaptive && seat.level == Level::Medium,
                ),
                (Click::Hard, "Khó", !adaptive && seat.level == Level::Hard),
                (Click::AutoLevel, "Thích nghi", adaptive),
                (
                    Click::Master,
                    "Kỳ Tiên",
                    !adaptive && seat.level == Level::Master,
                ),
            ]
            .into_iter()
            .take(count)
            .enumerate()
            {
                self.choice(
                    c,
                    key(rx + i as f32 * (part + 6. * s), yy, part, 48.),
                    label,
                    action,
                    chosen,
                    s,
                );
            }
            yy += 61. * s;
        } else {
            c.text(
                &self.font,
                if self.model.co_up_choice {
                    "Chạm quân úp để đi và lật."
                } else {
                    "Đỏ đi trước, thay phiên nhau."
                },
                [rx, yy + 12. * s],
                16. * s,
                self.text_tone(),
                false,
            );
            c.text(
                &self.font,
                if self.model.co_up_choice {
                    "Không xem danh tính quân chưa lật."
                } else {
                    "Chọn quân, rồi chọn ô muốn đến."
                },
                [rx, yy + 42. * s],
                15. * s,
                self.muted_tone(),
                false,
            );
            yy += 65. * s;
        }
        let time = if self.model.untimed_choice {
            "Không giờ"
        } else if self.model.time == TimeControl::STANDARD {
            "60 phút"
        } else if self.model.time == TimeControl::BLITZ {
            "5 phút"
        } else {
            "10 phút"
        };
        let rule = if self.model.co_up_choice {
            "Cờ úp"
        } else {
            match self.model.ruleset {
                Ruleset::CasualV1 => "Phổ thông",
                Ruleset::Wxf2018 => "WXF",
                Ruleset::Cxa2020 => "CXA",
            }
        };
        let half = (rw - 8. * s) / 2.;
        let (label, action) = match (self.model.co_up_choice, seat) {
            (false, _) => ("Chấp · cờ thế", Click::StartEditor),
            (true, None) => ("Đổi: đấu máy", Click::CoUpRival),
            (true, Some(_)) => ("Đổi: hai người", Click::CoUpRival),
        };
        self.button(c, key(rx, yy, half, 48.), label, action, false, s);
        self.button(
            c,
            key(rx + half + 8. * s, yy, half, 48.),
            "Thời gian · luật",
            Click::HomeOptions,
            false,
            s,
        );
        c.text(
            &self.font,
            &format!("{time} · {rule}"),
            [rx + half + 8. * s, yy + 61. * s],
            14. * s,
            self.accent_tone(),
            false,
        );
        if let Some(seat) = seat.filter(|_| !self.model.co_up_choice) {
            let level = match self.model.adaptive_choice {
                true => Level::Auto,
                false => seat.level,
            };
            let note = match self.model.rating() {
                Some((points, _)) => format!("{}. Điểm của bạn: {points}", level_note(level)),
                None => level_note(level).to_owned(),
            };
            c.text(
                &self.font,
                &note,
                [rx, yy + 76. * s],
                12. * s,
                self.accent_tone(),
                false,
            );
        }
        if !self.model.co_up_choice && self.start_draft.mode != Mode::Standard {
            c.text(
                &self.font,
                self.start_draft.label(),
                [rx, yy + 61. * s],
                14. * s,
                self.accent_tone(),
                false,
            );
        }
        if seat.is_none() && bottom - 130. * s > yy + 70. * s {
            let icon = (bottom - 130. * s - (yy + 70. * s)).min(100. * s);
            if icon > 50. * s {
                c.image_rgba(
                    &self.brand.large.rgba,
                    self.brand.large.width,
                    self.brand.large.height,
                    Rect {
                        x: rx + rw / 2. - icon / 2.,
                        y: yy + 70. * s,
                        width: icon,
                        height: icon,
                    },
                );
            }
        }
        if self.model.auto_reviewing() {
            c.text(
                &self.font,
                "Máy đang chấm ván trước…",
                [rx, bottom - 129. * s],
                13. * s,
                self.accent_tone(),
                false,
            );
        }
        let has_saved = self.model.co_up_state().is_some() || self.model.snapshot().is_some();
        if has_saved {
            self.button(
                c,
                key(rx, bottom - 120. * s, rw, 48.),
                "Tiếp tục ván đã lưu",
                Click::Continue,
                false,
                s,
            );
        }
        self.button(
            c,
            key(rx, bottom - 64. * s, rw, 52.),
            "Bắt đầu ván mới",
            Click::New,
            true,
            s,
        );
        if !self.model.message.is_empty() {
            self.puzzle_text(
                c,
                &self.model.message.clone(),
                [x, lw],
                &mut (bottom - 88. * s),
                s,
                self.accent_tone(),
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
        c.text(
            &self.heading,
            "Thế bắt đầu",
            [x, y],
            23. * s,
            self.text_tone(),
            false,
        );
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
            c.text(
                &self.font,
                "Bên chấp",
                [x, y],
                14. * s,
                self.muted_tone(),
                false,
            );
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
            c.text(
                &self.font,
                "Đi trước",
                [x, y],
                14. * s,
                self.muted_tone(),
                false,
            );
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
                self.muted_tone(),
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
                self.muted_tone(),
                false,
            );
            y += 17. * s;
            c.text(
                &self.font,
                "Mỗi quân một nước; không bắt, không qua sông.",
                [x, y],
                13. * s,
                self.muted_tone(),
                false,
            );
        } else if draft.mode == Mode::Fen {
            c.text(
                &self.font,
                "FEN thế mới: 10 hàng, 9 cột, kèm lượt w/r/b.",
                [x, y],
                13. * s,
                self.muted_tone(),
                false,
            );
            y += 17. * s;
            c.text(
                &self.font,
                "Không nhập kỳ phổ hay giờ cũ.",
                [x, y],
                13. * s,
                self.muted_tone(),
                false,
            );
        } else {
            c.text(
                &self.font,
                "Khai cuộc chuẩn, Đỏ đi trước.",
                [x, y],
                15. * s,
                self.text_tone(),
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
                    if self.editing_start_text {
                        self.accent_tone()
                    } else {
                        self.text_tone()
                    },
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
                self.accent_tone(),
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
                    self.text_tone(),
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
                                hover: 0.,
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
                    c.oval_ring(
                        p,
                        radius,
                        radius * 0.78,
                        (radius * 0.10).max(1.),
                        self.accent_tone(),
                    );
                    c.text(&self.font, "+", p, radius * 1.10, self.text_tone(), true);
                }
            }
            _ => c.text(
                &self.font,
                "Thế chưa hợp lệ",
                area.center(),
                15. * s,
                self.accent_tone(),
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
            self.text_tone(),
            false,
        );
        if self.model.review.is_some() {
            c.text(
                &self.font,
                "Đang xem kỳ phổ. Hãy về trực tiếp.",
                [x, r.y + 62. * s],
                15. * s,
                self.muted_tone(),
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
                self.accent_tone(),
                false,
            );
            if self.model.can_answer_draw() {
                c.text(
                    &self.font,
                    &format!("{to} xác nhận riêng; ván chưa kết thúc."),
                    [x, r.y + 85. * s],
                    14. * s,
                    self.muted_tone(),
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
                    self.muted_tone(),
                    false,
                );
            } else if live.snapshot.status == Status::Paused {
                c.text(
                    &self.font,
                    "Lời đề nghị còn lưu. Tiếp tục ván để trả lời.",
                    [x, r.y + 86. * s],
                    14. * s,
                    self.muted_tone(),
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
                self.muted_tone(),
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
                self.muted_tone(),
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
                self.accent_tone(),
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
    fn draw_capture_tray(
        &mut self,
        c: &mut Canvas,
        r: Rect,
        side: Side,
        cells: &[i8],
        l: &Layout,
        now: Instant,
    ) {
        let s = l.scale;
        self.board.paint_capture_drawer(c, r, s);
        let name = if side == Side::Red {
            "Đỏ ăn"
        } else {
            "Xanh ăn"
        };
        c.text(
            &self.heading,
            &format!("{name}: {}", cells.len()),
            [r.x + 10. * s, r.y + 14. * s],
            14. * s,
            IVORY,
            false,
        );
        if cells.is_empty() {
            c.text(
                &self.font,
                "Khay trống",
                [r.center()[0], r.y + r.height * 0.66],
                13. * s,
                [210, 185, 151, 255],
                true,
            );
        } else {
            let well = Rect {
                x: r.x + 4. * s,
                y: r.y + 24. * s,
                width: r.width - 8. * s,
                height: r.height - 32. * s,
            };
            let flight = self
                .capture_fx
                .as_ref()
                .filter(|fx| {
                    self.valid_capture_fx(fx)
                        && fx.side == side
                        && cells.last() == Some(&fx.cell)
                        && now.saturating_duration_since(fx.started) < fx.duration()
                })
                .and_then(|fx| {
                    let (target, slot) =
                        BoardPainter::capture_slot(well, cells.len(), cells.len() - 1)?;
                    let (point, size, lift) = fx.pose(l.geo, target, slot, now);
                    Some((fx.cell, point, size, lift))
                });
            self.board
                .paint_capture_discs(c, well, cells, flight.is_some());
            if let Some((cell, point, size, lift)) = flight {
                self.board.paint_capture_token(c, cell, point, size, lift);
            }
        }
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
        let last_move = if self.model.study_board().is_some() {
            None
        } else if let Some(n) = self.model.review {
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
                .map(|t| {
                    (t.elapsed().as_secs_f32()
                        / (self.board.materials().piece.motion().0 as f32 / 1000.))
                        .clamp(0., 1.)
                })
                .unwrap_or(0.)
        };
        let checked = if snapshot.check
            && self.model.review.is_none()
            && self.model.study_board().is_none()
        {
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
        if self.model.puzzle.is_some() {
            self.draw_puzzle_hud(c, l, now);
            return;
        }
        let w = c.width() as f32;
        let h = c.height() as f32;
        let (red, black) = clocks.unwrap_or((0, 0));
        let rail = 150. * s;
        let left = 20. * s;
        let right = w - 20. * s - rail;
        let top = if self.orientation == Orientation::RedBelow {
            Side::Black
        } else {
            Side::Red
        };
        for (i, side) in [
            top,
            if top == Side::Red {
                Side::Black
            } else {
                Side::Red
            },
        ]
        .into_iter()
        .enumerate()
        {
            let y = if i == 0 { 82. * s } else { h - 166. * s };
            let rect = Rect {
                x: left,
                y,
                width: rail,
                height: 94. * s,
            };
            let active = snapshot.status == Status::Active && snapshot.turn == side;
            self.faces
                .draw(c, rect, MaterialPart::Well, 9. * s, false, None);
            let color = if side == Side::Red {
                self.red_tone()
            } else {
                self.blue_tone()
            };
            c.ellipse([rect.x + 15. * s, y + 19. * s], 6. * s, 6. * s, color);
            let label = match (self.model.seat(), side) {
                (Some(seat), Side::Red) if seat.side == Side::Red => "Máy Đỏ",
                (Some(seat), Side::Black) if seat.side == Side::Black => "Máy Đen",
                (Some(_), Side::Red) => "Bạn Đỏ",
                (Some(_), Side::Black) => "Bạn Đen",
                (_, Side::Red) => "Bên Đỏ",
                (_, Side::Black) => "Bên Đen",
            };
            c.text(
                &self.heading,
                label,
                [rect.x + 29. * s, y + 19. * s],
                17. * s,
                self.text_tone(),
                false,
            );
            let time = if side == Side::Red { red } else { black };
            let clock = if clocks.is_some() {
                format!("{:02}:{:02}", time / 60, time % 60)
            } else {
                "Không tính giờ".into()
            };
            c.text(
                if clocks.is_some() {
                    &self.numbers
                } else {
                    &self.font
                },
                &clock,
                [rect.center()[0], y + 48. * s],
                if clocks.is_some() { 28. * s } else { 16. * s },
                self.text_tone(),
                true,
            );
            let label = if snapshot.status == Status::Finished {
                "Đã kết thúc"
            } else if snapshot.status == Status::Paused {
                "Tạm dừng"
            } else if active && snapshot.check {
                "Đang bị chiếu"
            } else if active && self.model.engine_failed() {
                "Máy gặp lỗi"
            } else if active && self.model.machine_turn() {
                "Máy đang nghĩ"
            } else if active {
                "Đến lượt đi"
            } else {
                "Chờ lượt"
            };
            c.text(
                &self.heading,
                label,
                [rect.center()[0], y + 78. * s],
                15. * s,
                if active {
                    self.good_tone()
                } else {
                    self.muted_tone()
                },
                true,
            );
            if active {
                c.line(
                    [rect.x, rect.y],
                    [rect.x + rect.width, rect.y],
                    3. * s,
                    color,
                );
                c.line(
                    [rect.x, rect.y + rect.height],
                    [rect.x + rect.width, rect.y + rect.height],
                    3. * s,
                    color,
                );
            }
        }
        let captured = self.model.capture_trays();
        let bottom_side = if top == Side::Red {
            Side::Black
        } else {
            Side::Red
        };
        for (side, y) in [(top, 182. * s), (bottom_side, h - 246. * s)] {
            let cells = if side == Side::Red {
                &captured.red
            } else {
                &captured.black
            };
            self.draw_capture_tray(
                c,
                Rect {
                    x: left,
                    y,
                    width: rail,
                    height: 72. * s,
                },
                side,
                cells,
                l,
                now,
            );
        }
        let info = if snapshot.status == Status::Finished {
            match snapshot.winner {
                Some(Winner::Red) => "Đỏ thắng",
                Some(Winner::Black) => "Đen thắng",
                _ => "Hòa cờ",
            }
        } else if snapshot.check {
            "Đang bị chiếu"
        } else if self.model.review.is_some() {
            "Xem lại ván"
        } else if snapshot.status == Status::Paused {
            "Đã tạm dừng"
        } else if self.model.machine_turn() {
            "Máy đang nghĩ"
        } else if self.model.selected.is_some() {
            "Chọn ô đến"
        } else {
            "Chọn quân"
        };
        c.text(
            &self.heading,
            info,
            [w / 2., h - 43. * s],
            18. * s,
            self.accent_tone(),
            true,
        );
        if self.model.auto_reviewing() {
            c.text(
                &self.font,
                "Máy đang đánh giá ván.",
                [w / 2., h - 20. * s],
                15. * s,
                self.text_tone(),
                true,
            );
        } else if snapshot.status == Status::Active
            && !self.model.machine_turn()
            && self.model.review.is_none()
        {
            let msg = if self.model.selected.is_some() {
                "Các chấm là nước hợp lệ."
            } else {
                "Chạm quân, rồi chạm ô muốn tới."
            };
            c.text(
                &self.font,
                msg,
                [w / 2., h - 20. * s],
                15. * s,
                self.text_tone(),
                true,
            );
        }
        let mut yy = 82. * s;
        let mut button_row =
            |app: &mut Self, c: &mut Canvas, label: &str, action: Click, primary: bool| {
                app.button(
                    c,
                    Rect {
                        x: right,
                        y: yy,
                        width: rail,
                        height: 48. * s,
                    },
                    label,
                    action,
                    primary,
                    s,
                );
                yy += 57. * s;
            };
        if !self.drawer_open {
            if snapshot.status == Status::Finished {
                if self.model.can_review_game() {
                    button_row(self, c, "Phân tích ván", Click::GameReview, false);
                }
                button_row(self, c, "Chơi lại", Click::Rematch, true);
            } else if self.model.review.is_some() {
                button_row(self, c, "Về ván đang chơi", Click::Live, true);
            } else {
                if self.model.can_hint() {
                    button_row(self, c, "Gợi ý", Click::Hint, false);
                }
                if self.model.can_undo() {
                    button_row(self, c, "Đi lại", Click::Undo, false);
                }
                if self.model.can_pause() {
                    button_row(
                        self,
                        c,
                        if snapshot.status == Status::Paused {
                            "Tiếp tục"
                        } else {
                            "Tạm dừng"
                        },
                        Click::Pause,
                        snapshot.status == Status::Paused,
                    );
                }
                if snapshot.ruleset.is_some() {
                    let label = match draw_offer {
                        Some(offer) if offer.offered_by == Side::Red => "Đỏ mời hòa",
                        Some(_) => "Đen mời hòa",
                        None => "Đề nghị hòa",
                    };
                    button_row(self, c, label, Click::DrawPanel, draw_offer.is_some());
                }
            }
            if self.model.hint_pending() {
                self.rail_text(
                    c,
                    "Đang tìm gợi ý…",
                    [right, rail],
                    &mut yy,
                    s,
                    self.accent_tone(),
                );
            }
            if let Some(mv) = self.model.hint_move {
                self.rail_text(
                    c,
                    &format!("Gợi ý: {}{}", mv.from(), mv.to()),
                    [right, rail],
                    &mut yy,
                    s,
                    self.accent_tone(),
                );
            }
        }
        self.button(
            c,
            Rect {
                x: right,
                y: h - 66. * s,
                width: rail,
                height: 48. * s,
            },
            if self.drawer_open {
                "Đóng"
            } else {
                "Xem thêm"
            },
            Click::Drawer,
            false,
            s,
        );
        if !self.drawer_open {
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
            self.accent_tone(),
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
        c.text(
            &self.heading,
            &status,
            [x, y],
            23. * s,
            self.text_tone(),
            false,
        );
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
                self.muted_tone(),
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
                self.accent_tone(),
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
            c.text(
                &self.font,
                reason,
                [x, y + 10. * s],
                13. * s,
                self.accent_tone(),
                false,
            );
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
                self.muted_tone(),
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
                self.text_tone(),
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
            c.text(&self.font, desc, [x, y], 13. * s, self.muted_tone(), false);
            y += 24. * s;
            if snapshot.ruleset.is_none() && r.y + r.height - y > 170. * s {
                c.text(
                    &self.font,
                    "Chưa rõ: gồm quân bị ăn úp.",
                    [x, y],
                    12. * s,
                    self.muted_tone(),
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
                self.text_tone(),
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
                    self.muted_tone(),
                    false,
                );
                y += 26. * s;
                c.text(
                    &self.font,
                    "Chọn quân để xem đích hợp lệ.",
                    [x, y],
                    13. * s,
                    self.muted_tone(),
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
                    self.muted_tone(),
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
                            self.accent_tone(),
                        );
                    }
                    c.text(
                        &self.font,
                        mv,
                        [xx, y],
                        13. * s,
                        if selected {
                            self.accent_tone()
                        } else {
                            self.muted_tone()
                        },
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
            (Click::Materials, "Chất liệu"),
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
                c.text(
                    &self.font,
                    label,
                    rect.center(),
                    14. * s,
                    self.muted_tone(),
                    true,
                );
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
                        self.disabled_tone(),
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
                12. * s,
                self.accent_tone(),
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
                        self.sync_music_scene();
                        self.music.start();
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
            } if self.touch_id.is_none() => {
                self.pointer_moved([x as f32, y as f32]);
            }
            WindowEvent::MouseWheel { delta, .. } => self.catalog_scroll(delta),
            WindowEvent::Touch(touch) => {
                self.touch_pointer(
                    touch.id,
                    touch.phase,
                    [touch.location.x as f32, touch.location.y as f32],
                );
            }
            WindowEvent::Focused(false) => self.cancel_pointer(),
            WindowEvent::CursorLeft { .. } => {
                if let Some(window) = &self.window {
                    window.set_cursor(CursorIcon::Default);
                }
                if self.hover_fx.take().is_some() {
                    self.request();
                }
            }
            WindowEvent::MouseInput {
                state,
                button: MouseButton::Left,
                ..
            } if self.touch_id.is_none() => match state {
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
            if self.music.tick(now) && self.audio_open {
                self.request();
            }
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
            if self.model.home {
                let status = self.model.learning_status();
                if status != self.learning_status_seen {
                    self.learning_status_seen = status;
                    self.request();
                }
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
            match self.model.poll_puzzle_analysis() {
                Ok(true) => self.request(),
                Ok(false) => {}
                Err(e) => {
                    self.model.message = e.to_string();
                    self.request();
                }
            }
            match self.model.poll_game_review() {
                Ok(true) => self.request(),
                Ok(false) => {}
                Err(e) => {
                    self.model.message = e.to_string();
                    self.request();
                }
            }
            match self.model.poll_background_review() {
                Ok(true) => self.request(),
                Ok(false) => {}
                Err(e) => {
                    self.model.message = e.to_string();
                    self.request();
                }
            }
            let prior = self.model.snapshot().cloned();
            let prior_co_up = self.model.co_up_state().map(|s| s.snapshot.clone());
            // Keep committed transit/settle feedback intact before the next move.
            if self.animation.is_none() {
                match self.model.poll_engine() {
                    Ok(true) => {
                        if let Some(prior) = prior {
                            self.move_feedback(&prior, None);
                        } else {
                            self.co_up_feedback(prior_co_up.as_ref(), None);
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
        let capture = self.capture_fx.as_ref().is_some_and(|fx| {
            self.valid_capture_fx(fx) && now.saturating_duration_since(fx.started) < fx.duration()
        });
        if !capture && self.capture_fx.take().is_some() {
            ended = true;
        }
        let motion = transit || flip || capture;
        if ended {
            if !transit && !flip {
                self.co_up_motion_key = None;
                if let Some(cue) = self.pending_cue.take() {
                    self.finish_cue(cue);
                }
            }
            self.request();
        }
        let (_, piece_on, piece_off) = self.board.materials().piece.touch_timings();
        let material_motion = !self.reduced_motion
            && (self
                .hover_fx
                .is_some_and(|(_, t)| t.elapsed().as_millis() < 90)
                || self.pointer_time.is_some_and(|t| {
                    t.elapsed().as_millis()
                        < if self.pressed.is_some() {
                            420
                        } else {
                            u128::from(piece_on)
                        }
                })
                || self
                    .select_fx
                    .is_some_and(|(_, t, _)| t.elapsed().as_millis() < u128::from(piece_on))
                || self
                    .off_fx
                    .is_some_and(|(_, t, _)| t.elapsed().as_millis() < u128::from(piece_off))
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
                self.lift_started.is_some_and(|t| {
                    t.elapsed() < Duration::from_millis(self.board.materials().piece.motion().0)
                })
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
// App-specific typography: Vietnamese thư tịch serif paired with the
// bundled tabular Inter digits. Identical on Windows and preview hosts.
fn font() -> Result<Font, Box<dyn std::error::Error>> {
    Ok(Font::from_bytes(
        include_bytes!("../../../assets/brand/fonts/DichTranThuTich-Medium.ttf").as_slice(),
        FontSettings::default(),
    )?)
}
fn heading_font() -> Result<Font, Box<dyn std::error::Error>> {
    Ok(Font::from_bytes(
        include_bytes!("../../../assets/brand/fonts/DichTranThuTich-SemiBold.ttf").as_slice(),
        FontSettings::default(),
    )?)
}
fn brush_font() -> Result<Font, Box<dyn std::error::Error>> {
    Ok(Font::from_bytes(
        include_bytes!("../../../assets/brand/fonts/Charm-Regular.ttf").as_slice(),
        FontSettings::default(),
    )?)
}
fn number_font() -> Result<Font, Box<dyn std::error::Error>> {
    Ok(Font::from_bytes(
        include_bytes!("../../../assets/brand/fonts/DichTranClock-Medium.ttf").as_slice(),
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
            brush: brush_font()?,
            numbers: number_font()?,
            brand: Brand::load()?,
            window: None,
            gpu: None,
            accessibility: None,
            a11y_active: false,
            proxy: None,
            board: BoardPainter::default(),
            material_preview: BoardPainter::default(),
            materials_open: false,
            home_options: false,
            home_setup: false,
            training_modal: None,
            puzzle_confirm: None,
            review_page: 0,
            review_detail: None,
            profile_data: None,
            learning_status_seen: None,
            ambient: None,
            frame_buffer: None,
            faces: Faces::default(),
            orientation,
            dark_glaze: false,
            daylight: false,
            pointer: [0., 0.],
            touch_id: None,
            layout_snapshot: None,
            pointer_down: None,
            pointer_time: None,
            animation: None,
            capture_fx: None,
            co_up_fx: None,
            co_up_motion_key: None,
            co_up_notice: None,
            pressed: None,
            drag_origin: None,
            select_fx: None,
            hover_fx: None,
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
            audio_open: false,
            cue_volume: 70,
            voice_enabled: true,
            voice_volume: 70,
            music: music::MusicDesk::default(),
            show_rules: false,
            puzzle_catalog_open: false,
            puzzle_selected: 0,
            puzzle_filter: None,
            puzzle_scroll: 0.,
            puzzle_saved: Vec::new(),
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
    let model = GameModel::open_for_app(&database()?)?;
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
    fn continuous_corner_200_percent_evidence() {
        // CI already exercises geometry and material pixel masks. Generate
        // full physical 200% evidence only when an output path is requested.
        let Some(dir) = std::env::var_os("DT_CORNER_EVIDENCE_DIR") else {
            return;
        };
        let out = PathBuf::from(dir);
        std::fs::create_dir_all(&out).unwrap();
        let temp = std::env::temp_dir().join(format!(
            "dt-corner-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir(&temp).unwrap();
        {
            let mut app =
                App::new(GameModel::open(&temp.join("game.sqlite")).unwrap(), None).unwrap();
            app.sound = false;
            app.set_room_light(true);
            for (name, material) in [
                ("wood", BoardMaterial::Wood),
                ("lacquer", BoardMaterial::Lacquer),
                ("paper", BoardMaterial::Paper),
                ("inlaid", BoardMaterial::Inlaid),
            ] {
                let mut pair = app.board.materials();
                pair.board = material;
                app.board.set_materials(pair);
                let frame = app
                    .render_canvas(PhysicalSize::new(1920, 1440), 2.)
                    .unwrap();
                frame.save_png(out.join(format!("{name}-200.png"))).unwrap();
            }
        }
        std::fs::remove_dir_all(temp).unwrap();
    }
    #[test]
    fn room_light_and_sound_desk_are_independent_and_modal() {
        let temp = std::env::temp_dir().join(format!(
            "dt-room-audio-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&temp).unwrap();
        let mut app = App::new(GameModel::open(&temp.join("game.sqlite")).unwrap(), None).unwrap();
        app.sound = false;
        let size = PhysicalSize::new(960, 720);
        let save = |frame: &Canvas, name: &str| {
            if let Some(dir) = std::env::var_os("DT_REDESIGN_EVIDENCE_DIR") {
                frame.save_png(PathBuf::from(dir).join(name)).unwrap();
            }
        };
        let dark = app.render_canvas(size, 1.).unwrap();
        save(&dark, "home-night.png");
        assert!(app
            .hits
            .iter()
            .any(|hit| hit.action == Click::Local && hit.label.starts_with("Đấu tại chỗ")));
        assert!(app
            .hits
            .iter()
            .any(|hit| hit.action == Click::PuzzleCatalog && hit.label == "Cờ thế"));
        app.set_room_light(true);
        let light = app.render_canvas(size, 1.).unwrap();
        save(&light, "home-day.png");
        assert_ne!(dark.rgba(), light.rgba());
        app.model.start_from(None).unwrap();
        let original = app.model.snapshot().unwrap().clone();
        let game = app.render_canvas(size, 1.).unwrap();
        save(&game, "game-day.png");
        app.action(Click::AudioOpen);
        let modal = app.render_canvas(PhysicalSize::new(760, 520), 1.).unwrap();
        save(&modal, "sound-desk.png");
        assert!(app.hits.iter().all(|h| matches!(
            h.action,
            Click::AudioClose
                | Click::CueVolume(_)
                | Click::VoiceVolume(_)
                | Click::VoiceToggle
                | Click::MusicToggle
                | Click::MusicVolume(_)
                | Click::MusicNext
                | Click::Sound
        )));
        let voice = app.voice_volume;
        app.action(Click::CueVolume(-10));
        assert_eq!(app.voice_volume, voice);
        app.action(Click::VoiceVolume(-10));
        assert_eq!(app.voice_volume, voice - 10);
        let music = app.music.volume;
        app.action(Click::MusicVolume(10));
        assert_eq!(app.music.volume, music + 10);
        assert_eq!(app.voice_volume, voice - 10);
        app.action(Click::MusicNext);
        assert_eq!(app.music.title(), "Khai Cuộc");
        app.action(Click::Home);
        assert_eq!(app.model.snapshot().unwrap(), &original);
        app.keyboard(KeyCode::Escape);
        assert!(!app.audio_open);
        app.set_room_light(false);
        let game = app.render_canvas(size, 1.).unwrap();
        save(&game, "game-night.png");
        assert_eq!(app.model.snapshot().unwrap(), &original);
        drop(app);
        std::fs::remove_dir_all(temp).unwrap();
    }

    #[test]
    fn captured_discs_have_a_public_material_vessel_and_follow_history() {
        let temp = std::env::temp_dir().join(format!(
            "dt-capture-view-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&temp).unwrap();
        let mut app = App::new(GameModel::open(&temp.join("game.sqlite")).unwrap(), None).unwrap();
        app.sound = false;
        app.model
            .start_from(Some(&dt_host::Start::Fen {
                fen: "4k4/9/9/9/4p4/9/9/9/4R4/3K5 w".into(),
            }))
            .unwrap();
        app.choose_materials(MaterialPair {
            board: BoardMaterial::Inlaid,
            piece: PieceMaterial::Jade,
        });
        let size = PhysicalSize::new(760, 520);
        let mv: Move = "e1e5".parse().unwrap();
        let layout = Layout::new(size, 1., app.orientation).unwrap();
        // An invalid move cannot start a receipt-bound flight.
        app.board_intent(mv.from(), Some((mv.to(), layout.geo.point(mv.from()))));
        assert!(app.capture_fx.is_none());
        app.board_intent(mv.to(), Some((mv.from(), layout.geo.point(mv.to()))));
        let original = app.model.snapshot().unwrap().clone();
        let fx = app.capture_fx.as_ref().expect("accepted capture transfer");
        assert_eq!(fx.cell, -7);
        assert_eq!(fx.side, Side::Red);
        assert!(app.valid_capture_fx(fx));
        let started = fx.started;
        let duration = fx.duration();
        let target = [42., 309.];
        let (point, slot, lift) = fx.pose(layout.geo, target, 18., started + duration);
        assert_eq!(point, target);
        assert_eq!(slot, 18.);
        assert_eq!(lift, 0.);
        let early = app
            .render_canvas_at(size, 1., started + Duration::from_millis(105))
            .unwrap();
        let pic = app.render_canvas_at(size, 1., started + duration).unwrap();
        assert!(
            early.rgba() != pic.rgba(),
            "real flight and settled frame differ"
        );
        if let Some(dir) = std::env::var_os("DT_CAPTURE_EVIDENCE_DIR") {
            std::fs::create_dir_all(&dir).unwrap();
            early
                .save_png(PathBuf::from(dir).join("capture-transit.png"))
                .unwrap();
        }
        let tree = app.accessibility_tree(&Layout::new(size, 1., app.orientation).unwrap());
        assert!(tree.nodes.iter().any(|(_, node)| node
            .label()
            .is_some_and(|label| label.contains("Đỏ đã ăn 1 quân: Tốt Đen"))));
        assert_eq!(app.model.snapshot().unwrap(), &original);
        if let Some(dir) = std::env::var_os("DT_CAPTURE_EVIDENCE_DIR") {
            std::fs::create_dir_all(&dir).unwrap();
            pic.save_png(PathBuf::from(dir).join("captured-inlaid.png"))
                .unwrap();
        }
        app.action(Click::Previous);
        assert!(
            app.capture_fx.is_none(),
            "review cancels transfer, never replays"
        );
        assert!(app.model.capture_trays().red.is_empty());
        app.model.return_live();
        assert!(app.capture_fx.is_none());
        assert_eq!(app.model.capture_trays().red, vec![-7]);
        assert_eq!(app.model.snapshot().unwrap(), &original);
        drop(app);
        std::fs::remove_dir_all(temp).unwrap();
    }

    #[test]
    fn quick_play_is_one_touch_with_effective_last_machine_settings() {
        let temp = std::env::temp_dir().join(format!(
            "dt-quick-app-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&temp).unwrap();
        let mut app = App::new(GameModel::open(&temp.join("game.sqlite")).unwrap(), None).unwrap();
        let size = PhysicalSize::new(760, 520);
        app.sound = false;
        app.action(Click::VsEngine);
        app.action(Click::HumanBlack);
        app.action(Click::Medium);
        app.action(Click::Untimed);
        app.action(Click::Wxf);
        app.action(Click::AutoLevel);
        let pic = app.render_canvas(size, 1.).unwrap();
        if let Some(dir) = std::env::var_os("DT_QUICK_EVIDENCE_DIR") {
            std::fs::create_dir_all(&dir).unwrap();
            pic.save_png(PathBuf::from(dir).join("quick-auto.png"))
                .unwrap();
        }
        for action in [
            Click::Easy,
            Click::Medium,
            Click::Hard,
            Click::AutoLevel,
            Click::Master,
        ] {
            let hit = app.hits.iter().find(|h| h.action == action).unwrap();
            assert!(
                hit.rect.height >= 44. && hit.rect.width >= 44.,
                "{action:?}"
            );
        }
        app.action(Click::Local);
        app.action(Click::HomeSetupBack);
        let hall = app.render_canvas(size, 1.).unwrap();
        if let Some(dir) = std::env::var_os("DT_QUICK_EVIDENCE_DIR") {
            hall.save_png(PathBuf::from(dir).join("hall-auto.png"))
                .unwrap();
        }
        let hit = app
            .hits
            .iter()
            .find(|h| h.action == Click::QuickPlay)
            .unwrap();
        let pt = hit.rect.center();
        assert!(hit.label.contains("Thích nghi · Đen · Không giờ"));
        app.touch_pointer(1, TouchPhase::Started, pt);
        app.touch_pointer(1, TouchPhase::Ended, pt);
        assert_eq!(app.model.human_side(), Some(Side::Black));
        assert_eq!(app.model.seat().unwrap().level, Level::Auto);
        assert!(app.model.adaptive_choice);
        assert_eq!(app.model.snapshot().unwrap().ruleset, Ruleset::Wxf2018);
        assert!(app.model.live.as_ref().unwrap().setup.control.is_none());
        assert_eq!(app.orientation, Orientation::BlackBelow);
        drop(app);
        std::fs::remove_dir_all(temp).unwrap();
    }

    #[test]
    fn universal_home_and_touch_make_actions_easy_and_safe() {
        let temp = std::env::temp_dir().join(format!(
            "dt-universal-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir(&temp).unwrap();
        let size = PhysicalSize::new(760, 520);
        let mut app = App::new(GameModel::open(&temp.join("test.sqlite")).unwrap(), None).unwrap();
        app.sound = false;
        let evidence = std::env::var_os("DT_UNIVERSAL_DIR").map(PathBuf::from);
        if let Some(ref path) = evidence {
            std::fs::create_dir_all(path).unwrap();
        }
        let frame = |app: &mut App, name: &str| {
            let pic = app.render_canvas(size, 1.).unwrap();
            if let Some(ref path) = evidence {
                pic.save_png(path.join(format!("{name}.png"))).unwrap();
            }
        };
        let tap = |app: &mut App, action: Click, id: u64| {
            let rect = app.hits.iter().find(|h| h.action == action).unwrap().rect;
            assert!(
                rect.width >= 44. && rect.height >= 44.,
                "undersized {action:?}"
            );
            let point = rect.center();
            app.touch_pointer(id, TouchPhase::Started, point);
            app.touch_pointer(id + 100, TouchPhase::Started, point);
            app.touch_pointer(id + 100, TouchPhase::Ended, point);
            app.touch_pointer(id, TouchPhase::Ended, point);
        };
        frame(&mut app, "01-home");
        tap(&mut app, Click::VsEngine, 1);
        frame(&mut app, "02-engine");
        tap(&mut app, Click::HomeOptions, 2);
        frame(&mut app, "03-options");
        tap(&mut app, Click::Untimed, 3);
        tap(&mut app, Click::HomeOptions, 4);
        frame(&mut app, "04-untimed");
        tap(&mut app, Click::New, 5);
        assert!(app.model.snapshot().is_some());
        assert!(app.model.live.as_ref().unwrap().setup.control.is_none());
        frame(&mut app, "05-game");
        let before = app.model.snapshot().unwrap().clone();
        let mv: Move = "h2e2".parse().unwrap();
        let geo = app.layout().unwrap().geo;
        let from = geo.point(mv.from());
        let to = geo.point(mv.to());
        app.touch_pointer(6, TouchPhase::Started, from);
        app.touch_pointer(6, TouchPhase::Cancelled, from);
        assert_eq!(app.model.snapshot().unwrap(), &before);
        app.touch_pointer(7, TouchPhase::Started, from);
        app.touch_pointer(7, TouchPhase::Ended, [from[0] + 3., from[1] + 2.]);
        assert_eq!(app.model.selected, Some(mv.from()));
        frame(&mut app, "06-selected");
        app.touch_pointer(8, TouchPhase::Started, to);
        app.touch_pointer(8, TouchPhase::Ended, to);
        assert_eq!(app.model.snapshot().unwrap().ply, before.ply + 1);
        drop(app);
        std::fs::remove_dir_all(temp).unwrap();
    }

    #[test]
    fn duel_board_is_centered_at_six_scales_and_two_orientations() {
        for dpi in [1., 1.25, 1.5, 1.75, 2., 3.] {
            for orientation in [Orientation::RedBelow, Orientation::BlackBelow] {
                let size = PhysicalSize::new((1100. * dpi) as u32, (720. * dpi) as u32);
                let l = Layout::new(size, dpi, orientation).unwrap();
                let bounds = l.geo.bounds();
                assert!((bounds.center()[0] - size.width as f32 / 2.).abs() < 1.);
                assert!((bounds.center()[1] - size.height as f32 / 2.).abs() < 1.);
                assert!(
                    bounds.y > 70. * l.scale
                        && bounds.y + bounds.height < size.height as f32 - 70. * l.scale
                );
                assert!(
                    bounds.x >= 170. * l.scale
                        && bounds.x + bounds.width <= size.width as f32 - 170. * l.scale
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
        assert!(app.hits.iter().any(|b| b.action == Click::QuickPlay));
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
                    material: app.board.materials().piece,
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
            app.action(Click::ReducedMotion);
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
            let fx = app
                .capture_fx
                .as_ref()
                .expect("public sealed capture transfer");
            assert_eq!(fx.cell, 8);
            assert_eq!(fx.side, Side::Black);
            assert!(app.valid_capture_fx(fx));
            let started = fx.started;
            let mid = app
                .render_canvas_at(size, 1., started + Duration::from_millis(105))
                .unwrap();
            save(&mid, "co-up-public-capture-transit");
            app.action(Click::ReducedMotion);
            assert!(app.co_up_fx.is_none() && app.animation.is_none() && app.capture_fx.is_none());
            let frame = app.render_canvas(size, 1.).unwrap();
            assert!(mid.rgba() != frame.rgba());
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
            // Real clock, but give debug renderer and parallel CI workers
            // scheduling headroom. A wrongly cancelled engine still misses
            // the stricter completion deadline and fails the test.
            app.model.time = TimeControl {
                base_s: std::num::NonZeroU32::new(30).unwrap(),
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
            let deadline = Instant::now() + Duration::from_secs(20);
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

    #[test]
    fn a3_real_finished_game_review_profile_and_reopen() {
        assert_eq!(utc_day_date(0), "01/01/1970");
        assert_eq!(utc_day_date(11016), "29/02/2000");
        let temp = std::env::temp_dir().join(format!(
            "dt-a3-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir(&temp).unwrap();
        let file = temp.join("real.sqlite");
        let size = PhysicalSize::new(760, 520);
        let output = std::env::var_os("DT_A3_EVIDENCE_DIR").map(PathBuf::from);
        if let Some(d) = &output {
            std::fs::create_dir_all(d).unwrap();
        }
        let save = |app: &mut App, name: &str| {
            let image = app.render_canvas(size, 1.).unwrap();
            if let Some(d) = &output {
                image.save_png(d.join(format!("{name}.png"))).unwrap();
            }
        };
        let original;
        let stored;
        {
            let mut app = App::new(GameModel::open(&file).unwrap(), None).unwrap();
            app.sound = false;
            app.action(Click::Profile);
            assert!(app.training_modal == Some(TrainingModal::Profile));
            assert_eq!(app.profile_data.as_ref().unwrap().estimate, None);
            assert!(app.training_status().contains("Chưa đủ dữ liệu"));
            save(&mut app, "profile-empty");
            app.action(Click::TrainingClose);
            app.action(Click::New);
            save(&mut app, "active-game");
            assert!(!app.hits.iter().any(|h| h.action == Click::GameReview));
            assert!(app.model.begin_game_review().is_err());
            let fixture: Vec<dt_protocol::Snapshot> =
                serde_json::from_str(include_str!("../../../contracts/states.json")).unwrap();
            for state in fixture.iter().take(5).skip(1) {
                let mv = *state.history.last().unwrap();
                app.model.drag_to(mv.from(), mv.to()).unwrap();
            }
            app.model.intent(dt_protocol::Action::Resign {}).unwrap();
            original = app.model.snapshot().unwrap().clone();
            save(&mut app, "finished-game");
            assert!(app.hits.iter().any(|h| h.action == Click::GameReview));
            app.action(Click::GameReview);
            save(&mut app, "review-idle");
            let layout = Layout::new(size, 1., app.orientation).unwrap();
            assert!(!app
                .accessibility_tree(&layout)
                .nodes
                .iter()
                .any(|(id, _)| id.0 == 3));
            app.action(Click::ReviewAnalyze);
            app.action(Click::ReviewStop);
            assert_eq!(
                app.model.game_panel().unwrap().standing,
                dt_desktop::m3_analysis_session::AnalysisStanding::Cancelled
            );
            assert!(app.model.game_report.is_none());
            app.action(Click::ReviewAnalyze);
            let deadline = Instant::now() + Duration::from_secs(40);
            while app.model.game_panel().unwrap().standing
                == dt_desktop::m3_analysis_session::AnalysisStanding::Running
            {
                app.model.poll_game_review().unwrap();
                assert!(Instant::now() < deadline);
                std::thread::sleep(Duration::from_millis(10));
            }
            stored = app
                .model
                .game_report
                .clone()
                .expect("Host must return finished report");
            assert!(!stored.moves.is_empty());
            assert_eq!(stored.job.source.state(), &original);
            assert!(matches!(
                stored.job.source,
                dt_protocol::analysis::AnalysisSource::Game {
                    profile_id: None,
                    ..
                }
            ));
            assert_eq!(app.model.snapshot().unwrap(), &original);
            save(&mut app, "review-result");
            app.action(Click::ReviewDetails(0));
            save(&mut app, "review-detail");
            assert!(app.hits.iter().any(|h| h.action == Click::ReviewInspect(0)));
            app.action(Click::ReviewDetailsBack);
            app.action(Click::ReviewAnalyze);
            app.action(Click::ReviewStop);
            assert_eq!(app.model.game_report.as_ref(), Some(&stored));
            app.action(Click::ReviewBlack);
            assert!(app.model.game_report.is_none());
            app.action(Click::ReviewRed);
            assert_eq!(app.model.game_report.as_ref(), Some(&stored));
            app.action(Click::ReviewInspect(0));
            assert_eq!(app.model.review, Some(stored.moves[0].ply as usize - 1));
            assert_eq!(app.model.snapshot().unwrap(), &original);
            app.action(Click::Home);
            app.action(Click::Profile);
            let profile = app.profile_data.as_ref().unwrap();
            assert_eq!(
                profile.games_assessed, 0,
                "shared identity is not attributed"
            );
            assert!(profile.estimate.is_none());
        }
        {
            let mut app = App::new(GameModel::open(&file).unwrap(), None).unwrap();
            assert_eq!(app.model.snapshot().unwrap(), &original);
            app.action(Click::GameReview);
            assert_eq!(app.model.game_report.as_ref(), Some(&stored));
            app.action(Click::ReviewAnalyze);
            app.action(Click::TrainingClose);
            app.action(Click::Rematch);
            assert!(app.model.game_report.is_none());
            assert_eq!(app.model.snapshot().unwrap().status, Status::Active);
        }
        std::fs::remove_dir_all(temp).unwrap();
    }
    #[test]
    fn material_pair_selection_is_independent_and_preserves_real_game() {
        let temp = std::env::temp_dir().join(format!(
            "dt-pair-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir(&temp).unwrap();
        let output = std::env::var_os("DT_MATERIAL_PAIR_DIR").map(PathBuf::from);
        if let Some(dir) = &output {
            std::fs::create_dir_all(dir).unwrap();
        }
        let save = |frame: &Canvas, name: &str| {
            if let Some(dir) = &output {
                frame.save_png(dir.join(format!("{name}.png"))).unwrap();
            }
        };
        let size = PhysicalSize::new(760, 520);
        {
            let mut app =
                App::new(GameModel::open(&temp.join("games.sqlite")).unwrap(), None).unwrap();
            app.sound = false;
            app.action(Click::New);
            let original = app.model.snapshot().unwrap().clone();
            let default = app.board.materials();
            let initial = app.render_canvas(size, 1.).unwrap();
            app.action(Click::Materials);
            let selector = app.render_canvas(size, 1.).unwrap();
            save(&selector, "selector");
            assert_eq!(
                app.hits
                    .iter()
                    .filter(|h| matches!(h.action, Click::BoardChoice(_)))
                    .count(),
                BoardMaterial::ALL.len()
            );
            assert_eq!(
                app.hits
                    .iter()
                    .filter(|h| matches!(h.action, Click::PieceChoice(_)))
                    .count(),
                PieceMaterial::ALL.len()
            );
            let geo = Layout::new(size, 1., app.orientation).unwrap();
            assert!(!app
                .accessibility_tree(&geo)
                .nodes
                .iter()
                .any(|(id, _)| (100..190).contains(&id.0)));
            for (board, piece, name) in [
                (
                    BoardMaterial::Wood,
                    PieceMaterial::Porcelain,
                    "wood-porcelain",
                ),
                (
                    BoardMaterial::Lacquer,
                    PieceMaterial::Porcelain,
                    "lacquer-porcelain",
                ),
                (
                    BoardMaterial::Wood,
                    PieceMaterial::CarvedWood,
                    "wood-carved",
                ),
                (
                    BoardMaterial::Lacquer,
                    PieceMaterial::CarvedWood,
                    "lacquer-carved",
                ),
                (BoardMaterial::Wood, PieceMaterial::Jade, "wood-jade"),
                (BoardMaterial::Inlaid, PieceMaterial::Jade, "inlaid-jade"),
                (
                    BoardMaterial::Inlaid,
                    PieceMaterial::Porcelain,
                    "inlaid-porcelain",
                ),
                (
                    BoardMaterial::Lacquer,
                    PieceMaterial::Bronze,
                    "lacquer-bronze",
                ),
                (
                    BoardMaterial::Paper,
                    PieceMaterial::CarvedWood,
                    "paper-carved",
                ),
            ] {
                let previous = app.board.materials();
                app.action(Click::BoardChoice(board));
                assert_eq!(app.board.materials().piece, previous.piece);
                app.action(Click::PieceChoice(piece));
                assert_eq!(app.board.materials(), MaterialPair { board, piece });
                app.action(Click::MaterialsClose);
                let frame = app.render_canvas(size, 1.).unwrap();
                save(&frame, name);
                assert_eq!(app.model.snapshot().unwrap(), &original);
                if board != default.board || piece != default.piece {
                    assert_ne!(frame.rgba(), initial.rgba());
                }
                app.action(Click::Materials);
            }
            app.action(Click::BoardChoice(default.board));
            app.action(Click::PieceChoice(default.piece));
            app.action(Click::MaterialsClose);
            assert_eq!(app.board.materials(), default);
            assert_eq!(app.model.snapshot().unwrap(), &original);
            let restored = app.render_canvas(size, 1.).unwrap();
            assert_eq!(
                restored.rgba(),
                initial.rgba(),
                "material caches must recover A after A→B→A"
            );
        }
        std::fs::remove_dir_all(temp).unwrap();
    }
    #[test]
    fn material_board_hover_lift_travel_settle_are_physical_and_read_only() {
        let temp = std::env::temp_dir().join(format!(
            "dt-material-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir(&temp).unwrap();
        let output = std::env::var_os("DT_MATERIAL_EVIDENCE_DIR").map(PathBuf::from);
        if let Some(dir) = &output {
            std::fs::create_dir_all(dir).unwrap();
        }
        let save = |frame: &Canvas, name: &str| {
            if let Some(dir) = &output {
                frame.save_png(dir.join(format!("{name}.png"))).unwrap();
            }
        };
        let size = PhysicalSize::new(760, 520);
        {
            let mut app =
                App::new(GameModel::open(&temp.join("games.sqlite")).unwrap(), None).unwrap();
            app.sound = false;
            app.action(Click::New);
            let source = app.model.snapshot().unwrap().clone();
            let mv: Move = "h2e2".parse().unwrap();
            let origin = mv.from();
            assert_eq!(app.board_cursor_at(Some(origin)), CursorIcon::Grab);
            assert_eq!(app.board_cursor_at(Some(mv.to())), CursorIcon::Default);
            app.model.selected = Some(origin);
            assert_eq!(app.board_cursor_at(Some(mv.to())), CursorIcon::Pointer);
            app.materials_open = true;
            assert_eq!(app.board_cursor_at(Some(mv.to())), CursorIcon::Default);
            app.materials_open = false;
            app.drag_origin = Some(origin);
            assert_eq!(app.board_cursor_at(Some(mv.to())), CursorIcon::Grabbing);
            app.drag_origin = None;
            app.model.selected = None;
            let geometry = Layout::new(size, 1., app.orientation).unwrap().geo;
            let rest = app.render_canvas(size, 1.).unwrap();
            save(&rest, "00-rest");
            app.hover_fx = Some((origin, Instant::now() - Duration::from_millis(95)));
            let hover = app.render_canvas(size, 1.).unwrap();
            assert_ne!(hover.rgba(), rest.rgba());
            assert_eq!(app.model.snapshot().unwrap(), &source);
            save(&hover, "01-hover");
            app.hover_fx = None;
            app.drag_origin = Some(origin);
            app.pointer_down = Some(geometry.point(origin));
            app.pointer_time = Some(Instant::now() - Duration::from_millis(70));
            let press = app.render_canvas(size, 1.).unwrap();
            assert_ne!(press.rgba(), hover.rgba());
            save(&press, "02-press");
            app.drag_origin = None;
            app.pointer_down = None;
            app.pointer_time = None;
            app.board_intent(origin, None);
            app.board_intent(mv.to(), None);
            let committed = app.model.snapshot().unwrap().clone();
            assert_eq!(committed.ply, source.ply + 1);
            let fx = app.animation.as_ref().unwrap();
            let started = fx.started;
            assert_eq!(fx.duration(), Duration::from_millis(260));
            let (start_p, start_h) = fx.position(geometry, started);
            let (lift_p, lift_h) = fx.position(geometry, started + Duration::from_millis(60));
            let (mid_p, mid_h) = fx.position(geometry, started + Duration::from_millis(130));
            let (drop_p, drop_h) = fx.position(geometry, started + Duration::from_millis(260));
            assert_eq!(start_p, geometry.point(origin));
            assert_eq!(start_h, 0.);
            assert_eq!(lift_p, start_p);
            assert!(lift_h > 0.3 && mid_h > 0.3);
            assert_ne!(mid_p, lift_p);
            assert_ne!(mid_p, drop_p);
            assert_eq!(drop_p, geometry.point(mv.to()));
            assert_eq!(drop_h, 0.);
            let mut previous = None;
            for ms in [
                0, 20, 40, 60, 80, 100, 120, 140, 160, 180, 200, 220, 240, 260,
            ] {
                let frame = app
                    .render_canvas_at(size, 1., started + Duration::from_millis(ms))
                    .unwrap();
                if let Some(prev) = previous {
                    assert_ne!(frame.rgba(), prev);
                }
                previous = Some(frame.rgba().to_vec());
                assert_eq!(app.model.snapshot().unwrap(), &committed);
                save(&frame, &format!("motion-{ms:03}"));
            }
            app.animation = None;
            save(&app.render_canvas(size, 1.).unwrap(), "03-settled");
            if let Some(dir) = &output {
                for (name, cue) in [
                    ("touch", sound::GameCue::Touch),
                    ("lift", sound::GameCue::Lift),
                    ("drop", sound::GameCue::Move),
                ] {
                    std::fs::write(dir.join(format!("{name}.wav")), sound::wave(cue)).unwrap();
                }
                let large = app.render_canvas(PhysicalSize::new(1100, 720), 1.).unwrap();
                save(&large, "04-wide");
            }
        }
        std::fs::remove_dir_all(temp).unwrap();
    }
    #[test]
    fn recycled_native_frame_matches_fresh_presenter() {
        let temp = std::env::temp_dir().join(format!(
            "dt-frame-reuse-{}-{}",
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
            app.action(Click::New);
            for (size, dpi, day) in [
                (PhysicalSize::new(760, 520), 1., false),
                (PhysicalSize::new(1100, 720), 1., true),
                (PhysicalSize::new(1520, 1040), 2., false),
            ] {
                app.set_room_light(day);
                let now = Instant::now();
                let expected = app.render_canvas_at(size, dpi, now).unwrap();
                let mut dirty = Canvas::new(size.width, size.height).unwrap();
                dirty.fill([0, 255, 0, 255]);
                app.frame_buffer = Some(dirty);
                let reused = app.render_canvas_at(size, dpi, now).unwrap();
                assert!(reused.rgba() == expected.rgba(), "size {size:?}, DPI {dpi}");
                app.frame_buffer = Some(reused);
            }
        }
        std::fs::remove_dir_all(temp).unwrap();
    }
    #[test]
    fn bundled_thu_tich_has_vietnamese_and_tabular_digits() {
        for f in [font().unwrap(), heading_font().unwrap()] {
            for code in 0x1EA0..=0x1EF9 {
                let ch = char::from_u32(code).unwrap();
                assert_ne!(f.lookup_glyph_index(ch), 0, "missing Vietnamese glyph {ch}");
                let (metrics, pixels) = f.rasterize(ch, 14.);
                assert!(metrics.width > 0 && metrics.height > 0 && pixels.iter().any(|p| *p != 0));
            }
            for ch in "ĐđĂăÂâÊêÔôƠơƯư…·".chars() {
                assert_ne!(f.lookup_glyph_index(ch), 0, "missing glyph {ch}");
            }
        }
        let brush = brush_font().unwrap();
        for ch in "Dịch Trận Kỳ đài Chơi nhanh Đấu máy Đấu tại chỗ Cờ úp Cờ thế"
            .chars()
            .filter(|c| !c.is_whitespace())
        {
            assert_ne!(brush.lookup_glyph_index(ch), 0, "missing brush glyph {ch}");
        }
        // Actual sampled pigment changes the raster, not simply the font.
        let mut plain = Canvas::new(300, 100).unwrap();
        let mut ink = Canvas::new(300, 100).unwrap();
        plain.text(&brush, "Dịch Trận", [150., 50.], 30., IVORY, true);
        let pigment = include_bytes!("../../../assets/brand/fonts/CinoInk-dark.r8");
        assert!(pigment.windows(2).any(|w| w[0] != w[1]));
        ink.ink_text(
            &brush,
            "Dịch Trận",
            [150., 50.],
            30.,
            dt_render::InkPaint {
                pigment,
                midpoint: 216,
                foreground: IVORY,
            },
            true,
        );
        assert_ne!(ink.rgba(), plain.rgba());
        let digits = number_font().unwrap();
        let width = digits.metrics('0', 22.).advance_width;
        for ch in '0'..='9' {
            assert!((digits.metrics(ch, 22.).advance_width - width).abs() < 0.01);
        }
    }
    #[test]
    fn full_catalog_filters_and_scrolls_without_losing_global_puzzle_identity() {
        use dt_protocol::puzzle::Difficulty;
        let temp = std::env::temp_dir().join(format!(
            "dt-full-catalog-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir(&temp).unwrap();
        let mut app = App::new(GameModel::open(&temp.join("game.sqlite")).unwrap(), None).unwrap();
        app.sound = false;
        assert_eq!(app.model.puzzles.len(), 1_318);
        app.action(Click::PuzzleCatalog);
        app.action(Click::PuzzleFilter(Some(Difficulty::Hard)));
        let indices = app.catalog_indices();
        assert!(indices.len() > 3 && indices.len() < 1_318);
        assert!(indices
            .iter()
            .all(|&i| app.model.puzzles[i].difficulty == Difficulty::Hard));
        app.catalog_scroll(MouseScrollDelta::LineDelta(0., -1.));
        assert_eq!(app.puzzle_selected, indices[3]);
        app.keyboard(KeyCode::End);
        assert_eq!(app.puzzle_selected, indices[(indices.len() - 1) / 3 * 3]);
        app.keyboard(KeyCode::Home);
        assert_eq!(app.puzzle_selected, indices[0]);
        let size = PhysicalSize::new(760, 520);
        let frame = app.render_canvas(size, 1.).unwrap();
        if let Some(dir) = std::env::var_os("DT_M3_PREVIEW_DIR") {
            frame
                .save_png(PathBuf::from(dir).join("catalog-filter-hard.png"))
                .unwrap();
        }
        let select = app
            .hits
            .iter()
            .find_map(|h| {
                if let Click::PuzzleSelect(i) = h.action {
                    Some(i)
                } else {
                    None
                }
            })
            .unwrap();
        assert_eq!(select, indices[0]);
        let key = app.model.puzzles[select].key.clone();
        app.action(Click::PuzzleStart(select));
        assert_eq!(app.model.puzzle.as_ref().unwrap().attempt().puzzle, key);
        drop(app);
        std::fs::remove_dir_all(temp).unwrap();
    }

    #[test]
    fn puzzle_caution_cannot_apply_to_a_new_attempt() {
        let temp = std::env::temp_dir().join(format!(
            "dt-puzzle-caution-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir(&temp).unwrap();
        let mut app = App::new(GameModel::open(&temp.join("game.sqlite")).unwrap(), None).unwrap();
        app.sound = false;
        app.action(Click::PuzzleCatalog);
        app.action(Click::PuzzleStart(0));
        let old = app
            .model
            .puzzle
            .as_ref()
            .unwrap()
            .attempt()
            .attempt_id
            .clone();
        app.action(Click::PuzzleStudy);
        assert!(app.puzzle_confirm.is_some());
        // Concurrent committed retry replaces the attempt; no old approval
        // can open the solution against the new receipt.
        app.model
            .puzzle_action(dt_protocol::puzzle::AttemptAction::Retry {})
            .unwrap();
        let new = app.model.puzzle.as_ref().unwrap().attempt().clone();
        assert_ne!(old, new.attempt_id);
        let size = PhysicalSize::new(760, 520);
        app.render_canvas(size, 1.).unwrap();
        assert_eq!(app.hits.len(), 1);
        assert!(!app
            .hits
            .iter()
            .any(|h| h.action == Click::PuzzleConfirmAccept));
        app.action(Click::PuzzleConfirmAccept); // stale direct action, even without hit
        assert!(app.puzzle_confirm.is_none());
        assert_eq!(app.model.puzzle.as_ref().unwrap().attempt(), &new);
        assert!(!new.solution_seen);
        assert!(app.model.puzzle.as_ref().unwrap().study().is_none());
        drop(app);
        std::fs::remove_dir_all(temp).unwrap();
    }

    #[test]
    fn m3_real_catalog_study_and_analysis_through_app_actions() {
        use dt_desktop::m3_analysis_session::AnalysisStanding;
        use dt_protocol::puzzle::{AttemptMode, AttemptPhase, HintLevel};
        let temp = std::env::temp_dir().join(format!(
            "dt-m3-app-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir(&temp).unwrap();
        let size = PhysicalSize::new(760, 520);
        let save = |canvas: Canvas, name: &str| {
            if let Some(dir) = std::env::var_os("DT_M3_PREVIEW_DIR") {
                canvas
                    .save_png(PathBuf::from(dir).join(format!("{name}.png")))
                    .unwrap();
            }
        };
        {
            let mut app =
                App::new(GameModel::open(&temp.join("games.sqlite")).unwrap(), None).unwrap();
            app.render_canvas(size, 1.).unwrap();
            assert!(app.hits.iter().any(|h| h.action == Click::PuzzleCatalog));
            app.action(Click::PuzzleCatalog);
            save(app.render_canvas(size, 1.).unwrap(), "m3-catalog-compact");
            save(
                app.render_canvas(PhysicalSize::new(1100, 720), 1.).unwrap(),
                "m3-catalog-wide",
            );
            assert_eq!(
                app.hits
                    .iter()
                    .filter(|h| matches!(h.action, Click::PuzzleSelect(_)))
                    .count(),
                3
            );
            let idx = app
                .model
                .puzzles
                .iter()
                .position(|p| p.key.puzzle_id.as_str() == "thu-binh-bai-chien")
                .unwrap();
            app.action(Click::PuzzleSelect(idx));
            app.render_canvas(size, 1.).unwrap();
            assert!(app.hits.iter().any(|h| h.action == Click::PuzzleStart(idx)));
            app.action(Click::PuzzleStart(idx));
            assert!(app.model.puzzle.is_some(), "{}", app.model.message);
            let root = app.model.board().unwrap();
            save(app.render_canvas(size, 1.).unwrap(), "m3-solve-compact");
            let layout = Layout::new(size, 1., app.orientation).unwrap();
            let bounds = layout.geo.bounds();
            for hit in &app.hits {
                let r = hit.rect;
                assert!(
                    r.x + r.width <= bounds.x
                        || bounds.x + bounds.width <= r.x
                        || r.y + r.height <= bounds.y
                        || bounds.y + bounds.height <= r.y,
                    "hit {:?} obscures board",
                    hit.action
                );
            }
            assert!(app.model.puzzle.as_ref().unwrap().study().is_none());
            assert!(!app.hits.iter().any(|h| h.action == Click::StudyNextLine));
            let other = app
                .model
                .legal_moves()
                .iter()
                .find(|mv| **mv != "e2c0".parse().unwrap())
                .copied()
                .unwrap();
            app.board_intent(other.from(), None);
            app.board_intent(other.to(), None);
            assert_ne!(app.model.snapshot().unwrap().board, root);
            let before_reveal = app.model.puzzle.as_ref().unwrap().attempt().clone();
            app.action(Click::PuzzleStudy);
            assert_eq!(app.model.puzzle.as_ref().unwrap().attempt(), &before_reveal);
            assert!(app.model.puzzle.as_ref().unwrap().study().is_none());
            save(app.render_canvas(size, 1.).unwrap(), "m3-confirm-study");
            assert_eq!(app.hits.len(), 2);
            assert_eq!(app.hits[0].action, Click::PuzzleConfirmCancel);
            let tree = app.accessibility_tree(&layout);
            assert!(tree.nodes.iter().any(|(_, node)| node
                .label()
                .is_some_and(|label| label.contains("không còn được tính tự giải độc lập"))));
            assert!(!tree
                .nodes
                .iter()
                .any(|(_, node)| node.label() == Some("Bàn cờ 9 cột, 10 hàng")));
            app.action(Click::Home); // old pointer/accessibility hit must do nothing
            assert!(!app.model.home);
            app.keyboard(KeyCode::Enter); // default focused action is safe
            assert!(app.puzzle_confirm.is_none());
            assert_eq!(app.model.puzzle.as_ref().unwrap().attempt(), &before_reveal);
            app.action(Click::PuzzleStudy);
            app.render_canvas(size, 1.).unwrap();
            app.action(Click::PuzzleConfirmAccept);
            assert_eq!(
                app.model.puzzle.as_ref().unwrap().attempt().mode,
                AttemptMode::Study,
                "{}",
                app.model.message
            );
            let frozen = app.model.puzzle.as_ref().unwrap().attempt().clone();
            assert_eq!(app.model.board().unwrap(), root);
            app.action(Click::Next);
            assert_eq!(app.model.study_ply, 1);
            assert!(app.model.study_board().is_some());
            let line = app
                .model
                .puzzle
                .as_ref()
                .unwrap()
                .study()
                .unwrap()
                .lines()
                .first()
                .unwrap();
            assert_eq!(line.terminal, None);
            assert_eq!(app.model.puzzle.as_ref().unwrap().attempt(), &frozen);
            assert!(!app.model.can_play());
            save(
                app.render_canvas(size, 1.).unwrap(),
                "m3-book-excerpt-compact",
            );
            let tree = app.accessibility_tree(&layout);
            assert_eq!(
                tree.nodes
                    .iter()
                    .filter(|(id, n)| (100..190).contains(&id.0) && n.is_disabled())
                    .count(),
                90
            );
            app.action(Click::StudyClose);
            assert!(app.model.study_board().is_none());
            app.action(Click::Home);
            app.action(Click::PuzzleCatalog);
            app.render_canvas(size, 1.).unwrap();
            assert!(app
                .hits
                .iter()
                .any(|h| matches!(h.action, Click::PuzzleSaved(_))));
            app.action(Click::PuzzleSelect(idx));
            app.render_canvas(size, 1.).unwrap();
            let saved = app
                .puzzle_saved
                .iter()
                .position(|id| *id == frozen.attempt_id)
                .unwrap();
            app.action(Click::PuzzleSaved(saved));
            assert!(app.model.study_board().is_none());
            assert_eq!(
                app.model.puzzle.as_ref().unwrap().attempt().attempt_id,
                frozen.attempt_id
            );
            app.action(Click::PuzzleRetry);
            let retry = app.model.puzzle.as_ref().unwrap().attempt();
            assert!(retry.solution_seen && !retry.independent());
            assert_eq!(app.model.board().unwrap(), root);
            app.action(Click::Home);
            app.action(Click::PuzzleCatalog);
            let win = app
                .model
                .puzzles
                .iter()
                .position(|p| p.key.puzzle_id.as_str() == "song-lo-khuy-ngu")
                .unwrap();
            app.action(Click::PuzzleSelect(win));
            app.render_canvas(size, 1.).unwrap();
            assert!(app.hits.iter().any(|h| h.action == Click::PuzzleStart(win)));
            app.action(Click::PuzzleStart(win));
            app.action(Click::PuzzleIdea);
            assert_eq!(
                app.model.puzzle.as_ref().unwrap().attempt().highest_hint,
                HintLevel::Idea
            );
            let deadline = Instant::now() + Duration::from_secs(9);
            while app.model.hint_pending() {
                app.model.poll_engine().unwrap();
                assert!(Instant::now() < deadline);
                std::thread::sleep(Duration::from_millis(10));
            }
            assert!(app.model.hint_origin.is_some());
            assert!(app.model.hint_move.is_none() && app.model.hint_pv.is_empty());
            save(app.render_canvas(size, 1.).unwrap(), "m3-idea-compact");
            let before_submit = app.model.puzzle.as_ref().unwrap().attempt().clone();
            app.action(Click::PuzzleSubmit);
            assert_eq!(app.model.puzzle.as_ref().unwrap().attempt(), &before_submit);
            save(app.render_canvas(size, 1.).unwrap(), "m3-confirm-submit");
            app.keyboard(KeyCode::Escape);
            assert!(app.puzzle_confirm.is_none());
            assert_eq!(app.model.puzzle.as_ref().unwrap().attempt(), &before_submit);
            app.action(Click::PuzzleSubmit);
            app.render_canvas(size, 1.).unwrap();
            app.action(Click::PuzzleConfirmAccept);
            assert_eq!(
                app.model.puzzle.as_ref().unwrap().attempt().phase,
                AttemptPhase::Submitted
            );
            let deadline = Instant::now() + Duration::from_secs(20);
            while app.model.puzzle_panel().unwrap().standing == AnalysisStanding::Running {
                app.model.poll_puzzle_analysis().unwrap();
                assert!(Instant::now() < deadline);
                std::thread::sleep(Duration::from_millis(10));
            }
            let panel = app.model.puzzle_panel().unwrap();
            let grade = panel.last_report.as_ref().unwrap().goal.as_ref().unwrap();
            assert_eq!(grade.outcome, "Chưa đủ căn cứ");
            assert_eq!(grade.points, "Chưa có điểm");
            save(
                app.render_canvas(size, 1.).unwrap(),
                "m3-provisional-compact",
            );
            app.action(Click::PuzzleAnalyze);
            app.action(Click::PuzzleStop);
            assert_eq!(
                app.model.puzzle_panel().unwrap().standing,
                AnalysisStanding::Cancelled
            );
            assert!(app.model.puzzle_panel().unwrap().last_report.is_some());
        }
        std::fs::remove_dir_all(temp).unwrap();
    }
}
