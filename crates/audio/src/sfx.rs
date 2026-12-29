//! Clean-room synthesized game event SFX for Dịch Trận.
//! Embedded as 16-bit PCM WAV bytes so both native Windows (PlaySoundW)
//! and WebAudio can decode them without external codecs.

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum EventSfx {
    Select,
    Move,
    Capture,
    Flip,
    Check,
    Illegal,
    Undo,
    Tick,
    Victory,
    Defeat,
    Draw,
    PuzzleSolve,
}

impl EventSfx {
    pub const ALL: [Self; 12] = [
        Self::Select,
        Self::Move,
        Self::Capture,
        Self::Flip,
        Self::Check,
        Self::Illegal,
        Self::Undo,
        Self::Tick,
        Self::Victory,
        Self::Defeat,
        Self::Draw,
        Self::PuzzleSolve,
    ];

    pub const fn id(self) -> &'static str {
        match self {
            Self::Select => "select",
            Self::Move => "move",
            Self::Capture => "capture",
            Self::Flip => "flip",
            Self::Check => "check",
            Self::Illegal => "illegal",
            Self::Undo => "undo",
            Self::Tick => "tick",
            Self::Victory => "victory",
            Self::Defeat => "defeat",
            Self::Draw => "draw",
            Self::PuzzleSolve => "puzzle_solve",
        }
    }

    pub const fn file_name(self) -> &'static str {
        match self {
            Self::Select => "sfx_select.wav",
            Self::Move => "sfx_move.wav",
            Self::Capture => "sfx_capture.wav",
            Self::Flip => "sfx_flip.wav",
            Self::Check => "sfx_check.wav",
            Self::Illegal => "sfx_illegal.wav",
            Self::Undo => "sfx_undo.wav",
            Self::Tick => "sfx_tick.wav",
            Self::Victory => "sfx_victory.wav",
            Self::Defeat => "sfx_defeat.wav",
            Self::Draw => "sfx_draw.wav",
            Self::PuzzleSolve => "sfx_puzzle_solve.wav",
        }
    }

    pub const fn bytes(self) -> &'static [u8] {
        match self {
            Self::Select => include_bytes!("../assets/sfx/sfx_select.wav"),
            Self::Move => include_bytes!("../assets/sfx/sfx_move.wav"),
            Self::Capture => include_bytes!("../assets/sfx/sfx_capture.wav"),
            Self::Flip => include_bytes!("../assets/sfx/sfx_flip.wav"),
            Self::Check => include_bytes!("../assets/sfx/sfx_check.wav"),
            Self::Illegal => include_bytes!("../assets/sfx/sfx_illegal.wav"),
            Self::Undo => include_bytes!("../assets/sfx/sfx_undo.wav"),
            Self::Tick => include_bytes!("../assets/sfx/sfx_tick.wav"),
            Self::Victory => include_bytes!("../assets/sfx/sfx_victory.wav"),
            Self::Defeat => include_bytes!("../assets/sfx/sfx_defeat.wav"),
            Self::Draw => include_bytes!("../assets/sfx/sfx_draw.wav"),
            Self::PuzzleSolve => include_bytes!("../assets/sfx/sfx_puzzle_solve.wav"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn all_event_sfx_are_valid_distinct_wav() {
        let mut seen = HashSet::new();
        for sfx in EventSfx::ALL {
            let wav = sfx.bytes();
            assert!(wav.len() > 44, "{} too short", sfx.id());
            assert_eq!(&wav[..4], b"RIFF", "{} missing RIFF", sfx.id());
            assert_eq!(&wav[8..12], b"WAVE", "{} missing WAVE", sfx.id());
            assert!(seen.insert(wav), "{} duplicated bytes", sfx.id());
        }
    }
}
