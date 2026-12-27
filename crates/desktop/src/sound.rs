//! Cino UI computed material cues. Touch audio is user-toggleable; play asynchronously
//! on the system-sound volume channel, without an audio service or network.
use cino_ui::draw::{
    material::Kind,
    sound::{self, Cue},
};
#[derive(Clone, Copy)]
pub enum GameCue {
    Touch,
    KeyPress,
    KeyRelease,
    Lift,
    Move,
    Capture,
    Check,
}
fn material_cue(event: GameCue) -> (Kind, Cue) {
    match event {
        GameCue::Touch => (Kind::Porcelain, Cue::Press),
        GameCue::KeyPress => (Kind::Tet, Cue::Press),
        GameCue::KeyRelease => (Kind::Tet, Cue::Release),
        GameCue::Lift => (Kind::Porcelain, Cue::Lift),
        GameCue::Move => (Kind::Porcelain, Cue::Drop),
        GameCue::Capture => (Kind::Porcelain, Cue::Step),
        GameCue::Check => (Kind::Porcelain, Cue::Warning),
    }
}
pub fn wave(event: GameCue) -> Vec<u8> {
    let (kind, cue) = material_cue(event);
    let mut ceramic = sound::wav(kind, cue, 0);
    if matches!(event, GameCue::Move | GameCue::Capture) {
        let wood = sound::wav(Kind::Tet, Cue::Drop, 0);
        for (a, b) in ceramic[44..]
            .chunks_exact_mut(2)
            .zip(wood[44..].chunks_exact(2))
        {
            let x = i16::from_le_bytes([a[0], a[1]]) as i32;
            let y = i16::from_le_bytes([b[0], b[1]]) as i32;
            a.copy_from_slice(
                &((x * 78 / 100 + y * 28 / 100).clamp(i16::MIN as i32, i16::MAX as i32) as i16)
                    .to_le_bytes(),
            );
        }
    }
    ceramic
}
#[cfg(windows)]
#[allow(unsafe_code)]
pub fn play(event: GameCue) {
    use std::sync::OnceLock;
    use windows_sys::Win32::Media::Audio::{
        PlaySoundW, SND_ASYNC, SND_MEMORY, SND_NODEFAULT, SND_SYSTEM,
    };
    static TOUCH: OnceLock<Vec<u8>> = OnceLock::new();
    static KEY: OnceLock<Vec<u8>> = OnceLock::new();
    static RELEASE: OnceLock<Vec<u8>> = OnceLock::new();
    static LIFT: OnceLock<Vec<u8>> = OnceLock::new();
    static MOVE: OnceLock<Vec<u8>> = OnceLock::new();
    static CAPTURE: OnceLock<Vec<u8>> = OnceLock::new();
    static CHECK: OnceLock<Vec<u8>> = OnceLock::new();
    let store = match event {
        GameCue::Touch => &TOUCH,
        GameCue::KeyPress => &KEY,
        GameCue::KeyRelease => &RELEASE,
        GameCue::Lift => &LIFT,
        GameCue::Move => &MOVE,
        GameCue::Capture => &CAPTURE,
        GameCue::Check => &CHECK,
    };
    let bytes = store.get_or_init(|| wave(event));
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
    // Linux tests exercise the material source without playing through the
    // user's sound system.
    let _ = wave(event);
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn all_material_contact_cues_are_valid_distinct_wav() {
        let clips = [
            GameCue::Touch,
            GameCue::KeyPress,
            GameCue::KeyRelease,
            GameCue::Lift,
            GameCue::Move,
            GameCue::Capture,
            GameCue::Check,
        ]
        .map(wave);
        for wave in &clips {
            assert_eq!(&wave[..4], b"RIFF");
            assert_eq!(&wave[8..12], b"WAVE");
            assert!(wave.len() > 44);
        }
        for i in 0..clips.len() {
            for j in i + 1..clips.len() {
                assert_ne!(clips[i], clips[j]);
            }
        }
    }
}
