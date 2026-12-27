//! Cino UI computed material cues. Touch audio is user-toggleable; play asynchronously
//! on the system-sound volume channel, without an audio service or network.
use cino_ui::draw::{
    material::Kind,
    sound::{self, Cue},
};
use dt_render::{BoardMaterial, MaterialPair, PieceMaterial};
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum GameCue {
    Touch,
    KeyPress,
    KeyRelease,
    Lift,
    Move,
    Capture,
    Check,
}

fn piece_kind(piece: PieceMaterial) -> Kind {
    match piece {
        PieceMaterial::Porcelain | PieceMaterial::Jade => Kind::Porcelain,
        PieceMaterial::CarvedWood => Kind::Tet,
        PieceMaterial::Bronze => Kind::Glass,
    }
}
fn board_kind(board: BoardMaterial) -> Kind {
    match board {
        BoardMaterial::Wood | BoardMaterial::Lacquer | BoardMaterial::Inlaid => Kind::Tet,
        BoardMaterial::Paper => Kind::Paper,
    }
}
fn event_cue(event: GameCue) -> Cue {
    match event {
        GameCue::Touch | GameCue::KeyPress => Cue::Press,
        GameCue::KeyRelease => Cue::Release,
        GameCue::Lift => Cue::Lift,
        GameCue::Move => Cue::Drop,
        GameCue::Capture => Cue::Step,
        GameCue::Check => Cue::Warning,
    }
}
fn pcm(wav: &[u8]) -> Vec<f32> {
    wav[44..]
        .chunks_exact(2)
        .map(|b| i16::from_le_bytes([b[0], b[1]]) as f32)
        .collect()
}
fn tuned(samples: &[f32], factor: f32, damping: f32) -> Vec<f32> {
    (0..(samples.len() as f32 / factor) as usize)
        .map(|i| {
            let at = i as f32 * factor;
            let j = at.floor() as usize;
            let frac = at - j as f32;
            let a = samples.get(j).copied().unwrap_or(0.);
            let b = samples.get(j + 1).copied().unwrap_or(0.);
            (a * (1. - frac) + b * frac) * (-damping * i as f32 / 48_000.).exp()
        })
        .collect()
}
/// Real Cino material cue as the source. For jade/bronze, adapt the hard-body
/// resonances (app-specific approximation, not a recording of antiques).
/// Only contact events mix the board response; keys use lacquer regardless.
pub fn wave_for(event: GameCue, pair: MaterialPair) -> Vec<u8> {
    if matches!(event, GameCue::KeyPress | GameCue::KeyRelease) {
        return sound::wav(Kind::Tet, event_cue(event), 0);
    }
    let raw = sound::wav(piece_kind(pair.piece), event_cue(event), 0);
    let original = pcm(&raw);
    let piece = match pair.piece {
        PieceMaterial::Porcelain | PieceMaterial::CarvedWood => original,
        PieceMaterial::Jade => tuned(&original, 0.86, 5.0),
        PieceMaterial::Bronze => tuned(&original, 0.69, 0.8),
    };
    let mut mix = piece;
    if matches!(event, GameCue::Move | GameCue::Capture | GameCue::Check) {
        let board = pcm(&sound::wav(
            board_kind(pair.board),
            Cue::Drop,
            pair.board as u32 + 1,
        ));
        mix.resize(mix.len().max(board.len()), 0.);
        let (a, b) = match pair.board {
            BoardMaterial::Wood => (0.78, 0.30),
            BoardMaterial::Lacquer => (0.82, 0.25),
            BoardMaterial::Paper => (0.57, 0.18),
            BoardMaterial::Inlaid => (0.76, 0.34),
        };
        for (i, x) in mix.iter_mut().enumerate() {
            *x = *x * a + board.get(i).copied().unwrap_or(0.) * b;
        }
    }
    let mut result = raw[..44].to_vec();
    let bytes = (mix.len() * 2) as u32;
    result[4..8].copy_from_slice(&(bytes + 36).to_le_bytes());
    result[40..44].copy_from_slice(&bytes.to_le_bytes());
    for s in mix {
        result.extend_from_slice(
            &(s.round().clamp(i16::MIN as f32, i16::MAX as f32) as i16).to_le_bytes(),
        );
    }
    result
}
#[cfg(test)]
pub fn wave(event: GameCue) -> Vec<u8> {
    wave_for(event, MaterialPair::default())
}
#[cfg(windows)]
#[allow(unsafe_code)]
pub fn play_for(event: GameCue, pair: MaterialPair) {
    use std::sync::OnceLock;
    use windows_sys::Win32::Media::Audio::{
        PlaySoundW, SND_ASYNC, SND_MEMORY, SND_NODEFAULT, SND_SYSTEM,
    };
    const COUNT: usize = BoardMaterial::ALL.len() * PieceMaterial::ALL.len() * 7;
    static CLIPS: [OnceLock<Vec<u8>>; COUNT] = [const { OnceLock::new() }; COUNT];
    let index =
        (pair.board as usize * PieceMaterial::ALL.len() + pair.piece as usize) * 7 + event as usize;
    let bytes = CLIPS[index].get_or_init(|| wave_for(event, pair));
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
pub fn play_for(event: GameCue, pair: MaterialPair) {
    let _ = wave_for(event, pair);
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
    #[test]
    fn pair_specific_contact_and_unchanged_key_a_b_a() {
        let a = MaterialPair::default();
        let b = MaterialPair {
            board: BoardMaterial::Lacquer,
            piece: PieceMaterial::CarvedWood,
        };
        let a1 = wave_for(GameCue::Move, a);
        assert_ne!(a1, wave_for(GameCue::Move, b));
        assert_eq!(a1, wave_for(GameCue::Move, a));
        let mut heard = std::collections::HashSet::new();
        for board in BoardMaterial::ALL {
            for piece in PieceMaterial::ALL {
                let p = MaterialPair { board, piece };
                let sample = wave_for(GameCue::Move, p);
                assert_eq!(
                    sample.len(),
                    44 + u32::from_le_bytes(sample[40..44].try_into().unwrap()) as usize
                );
                assert!(heard.insert(sample));
                assert_eq!(
                    wave_for(GameCue::KeyPress, p),
                    wave_for(GameCue::KeyPress, a)
                );
            }
        }
    }
}
