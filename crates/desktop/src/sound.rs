//! Cino UI computed material cues. Touch audio is opt-in; play asynchronously
//! on the system-sound volume channel, without an audio service or network.
use cino_ui::draw::{
    material::Kind,
    sound::{self, Cue},
};
#[derive(Clone, Copy)]
pub enum GameCue {
    Move,
    Capture,
    Check,
}
fn material_cue(event: GameCue) -> (Kind, Cue) {
    match event {
        GameCue::Move => (Kind::Porcelain, Cue::Drop),
        GameCue::Capture => (Kind::Porcelain, Cue::Step),
        GameCue::Check => (Kind::Porcelain, Cue::Warning),
    }
}
#[cfg(windows)]
#[allow(unsafe_code)]
pub fn play(event: GameCue) {
    use std::sync::OnceLock;
    use windows_sys::Win32::Media::Audio::{
        PlaySoundW, SND_ASYNC, SND_MEMORY, SND_NODEFAULT, SND_SYSTEM,
    };
    static MOVE: OnceLock<Vec<u8>> = OnceLock::new();
    static CAPTURE: OnceLock<Vec<u8>> = OnceLock::new();
    static CHECK: OnceLock<Vec<u8>> = OnceLock::new();
    let store = match event {
        GameCue::Move => &MOVE,
        GameCue::Capture => &CAPTURE,
        GameCue::Check => &CHECK,
    };
    let (kind, cue) = material_cue(event);
    let bytes = store.get_or_init(|| sound::wav(kind, cue, 0));
    // SAFETY: the WAV data lives in a process-static OnceLock, never mutated
    // or freed while WinMM reads it asynchronously. No filename is passed.
    unsafe {
        PlaySoundW(
            bytes.as_ptr().cast(),
            std::ptr::null_mut(),
            SND_ASYNC | SND_MEMORY | SND_NODEFAULT | SND_SYSTEM,
        );
    }
}
#[cfg(not(windows))]
pub fn play(event: GameCue) {
    let (kind, cue) = material_cue(event);
    // Linux tests exercise the material source without playing through the
    // user's sound system.
    let _ = sound::wav(kind, cue, 0);
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn three_distinct_game_cues_are_valid_wav() {
        let clips = [GameCue::Move, GameCue::Capture, GameCue::Check].map(|cue| {
            let (k, c) = material_cue(cue);
            sound::wav(k, c, 0)
        });
        for wave in &clips {
            assert_eq!(&wave[..4], b"RIFF");
            assert_eq!(&wave[8..12], b"WAVE");
            assert!(wave.len() > 44);
        }
        assert_ne!(clips[0], clips[1]);
        assert_ne!(clips[1], clips[2]);
    }
}
