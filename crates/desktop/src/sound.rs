//! Native device playback of the shared Cino material cues.
use dt_audio::material::wave_for;
pub use dt_audio::material::GameCue;
pub use dt_audio::sfx::EventSfx;
use dt_render::MaterialPair;
#[cfg(windows)]
use dt_render::{BoardMaterial, PieceMaterial};
#[cfg(test)]
pub fn wave(event: GameCue) -> Vec<u8> {
    wave_for(event, MaterialPair::default())
}
#[cfg(windows)]
#[allow(unsafe_code)]
pub fn play_for(event: GameCue, pair: MaterialPair, volume: u8) {
    use std::sync::OnceLock;
    use windows_sys::Win32::Media::Audio::{
        PlaySoundW, SND_ASYNC, SND_MEMORY, SND_NODEFAULT, SND_SYSTEM,
    };
    const COUNT: usize = BoardMaterial::ALL.len() * PieceMaterial::ALL.len() * 7 * 11;
    static CLIPS: [OnceLock<Vec<u8>>; COUNT] = [const { OnceLock::new() }; COUNT];
    let level = usize::from((volume.min(100) + 5) / 10);
    if level == 0 {
        return;
    }
    let index = ((pair.board as usize * PieceMaterial::ALL.len() + pair.piece as usize) * 7
        + event as usize)
        * 11
        + level;
    let bytes = CLIPS[index].get_or_init(|| {
        let mut clip = wave_for(event, pair);
        for b in clip[44..].chunks_exact_mut(2) {
            let s = i16::from_le_bytes([b[0], b[1]]);
            b.copy_from_slice(&((i32::from(s) * level as i32 / 10) as i16).to_le_bytes());
        }
        clip
    });
    // SAFETY: an entry is owned by a static OnceLock and never changed/freed
    // while WinMM's async memory playback reads it. Finite board x piece x cue cache.
    unsafe {
        PlaySoundW(
            bytes.as_ptr().cast(),
            std::ptr::null_mut(),
            SND_ASYNC | SND_MEMORY | SND_NODEFAULT | SND_SYSTEM,
        );
    }
}
#[cfg(not(windows))]
pub fn play_for(event: GameCue, pair: MaterialPair, volume: u8) {
    let _ = (wave_for(event, pair), volume);
}

pub const VOICE_STATUS: &str = "Lời xướng tiếng Việt có sẵn, không cần giọng hệ thống.";

#[cfg(windows)]
#[allow(unsafe_code)]
pub fn play_check_for(pair: MaterialPair, cue_volume: u8, voice_volume: u8) {
    use std::sync::OnceLock;
    use windows_sys::Win32::Media::Audio::{
        PlaySoundW, SND_ASYNC, SND_MEMORY, SND_NODEFAULT, SND_SYSTEM,
    };
    const COUNT: usize = BoardMaterial::ALL.len() * PieceMaterial::ALL.len() * 11 * 11;
    static CLIPS: [OnceLock<Vec<u8>>; COUNT] = [const { OnceLock::new() }; COUNT];
    let cv = usize::from((cue_volume.min(100) + 5) / 10);
    let vv = usize::from((voice_volume.min(100) + 5) / 10);
    if cv == 0 && vv == 0 {
        return;
    }
    if vv == 0 {
        play_for(GameCue::Check, pair, cue_volume);
        return;
    }
    let index = ((pair.board as usize * PieceMaterial::ALL.len() + pair.piece as usize) * 11 + cv)
        * 11
        + vv;
    let bytes = CLIPS[index]
        .get_or_init(|| dt_audio::voice::check_wave(pair, (cv * 10) as u8, (vv * 10) as u8));
    // Static immutable data for async WinMM memory playback.
    unsafe {
        PlaySoundW(
            bytes.as_ptr().cast(),
            std::ptr::null_mut(),
            SND_ASYNC | SND_MEMORY | SND_NODEFAULT | SND_SYSTEM,
        );
    }
}
#[cfg(not(windows))]
pub fn play_check_for(pair: MaterialPair, cue_volume: u8, voice_volume: u8) {
    let _ = dt_audio::voice::check_wave(pair, cue_volume, voice_volume);
}
#[cfg(windows)]
#[allow(unsafe_code)]
pub fn play_sfx(sfx: EventSfx, volume: u8) {
    use std::sync::OnceLock;
    use windows_sys::Win32::Media::Audio::{
        PlaySoundW, SND_ASYNC, SND_MEMORY, SND_NODEFAULT, SND_SYSTEM,
    };
    const COUNT: usize = EventSfx::ALL.len() * 11;
    static CLIPS: [OnceLock<Vec<u8>>; COUNT] = [const { OnceLock::new() }; COUNT];
    let level = usize::from((volume.min(100) + 5) / 10);
    if level == 0 {
        return;
    }
    let index = (sfx as usize) * 11 + level;
    let bytes = CLIPS[index].get_or_init(|| {
        let mut clip = sfx.bytes().to_vec();
        for b in clip[44..].chunks_exact_mut(2) {
            let s = i16::from_le_bytes([b[0], b[1]]);
            b.copy_from_slice(&((i32::from(s) * level as i32 / 10) as i16).to_le_bytes());
        }
        clip
    });
    // Static immutable data for async WinMM memory playback.
    unsafe {
        PlaySoundW(
            bytes.as_ptr().cast(),
            std::ptr::null_mut(),
            SND_ASYNC | SND_MEMORY | SND_NODEFAULT | SND_SYSTEM,
        );
    }
}
#[cfg(not(windows))]
pub fn play_sfx(sfx: EventSfx, volume: u8) {
    let _ = (sfx.bytes(), volume);
}
#[cfg(windows)]
#[allow(unsafe_code)]
pub fn stop_cue() {
    use windows_sys::Win32::Media::Audio::PlaySoundW;
    // Stop only this process's current memory sound.
    unsafe {
        PlaySoundW(std::ptr::null(), std::ptr::null_mut(), 0);
    }
}
#[cfg(not(windows))]
pub fn stop_cue() {}
