//! Bundled Vietnamese check announcement, independent of OS TTS/network.
use crate::material::{wave_for, GameCue};
use dt_render::MaterialPair;
pub const CHECK: &[u8] = include_bytes!("../assets/check-vi.wav");
/// Mix both independently-volume-controlled channels for the one native
/// PlaySound memory channel. Voice starts shortly after the contact cue.
pub fn check_wave(pair: MaterialPair, cue_volume: u8, voice_volume: u8) -> Vec<u8> {
    let cue = wave_for(GameCue::Check, pair);
    assert_eq!(&cue[24..28], &CHECK[24..28]); // same mono PCM16 sample rate
    let cv = f32::from(cue_volume.min(100)) / 100.;
    let vv = f32::from(voice_volume.min(100)) / 100.;
    let delay = 2400; // 50 ms after contact at 48 kHz
    let c = (cue.len() - 44) / 2;
    let v = (CHECK.len() - 44) / 2;
    let n = c.max(delay + v);
    let bytes = (2 * n) as u32;
    let mut out = cue[..44].to_vec();
    out[4..8].copy_from_slice(&(bytes + 36).to_le_bytes());
    out[40..44].copy_from_slice(&bytes.to_le_bytes());
    let sample = |data: &[u8], i: usize| -> f32 {
        let off = 44 + i * 2;
        if off + 2 > data.len() {
            return 0.;
        }
        f32::from(i16::from_le_bytes([data[off], data[off + 1]]))
    };
    for i in 0..n {
        let a = sample(&cue, i) * cv;
        let b = i.checked_sub(delay).map_or(0., |j| sample(CHECK, j) * vv);
        // Bounded sum; the standalone voice already includes headroom.
        out.extend_from_slice(
            &((a + b).round().clamp(i16::MIN as f32, i16::MAX as f32) as i16).to_le_bytes(),
        );
    }
    out
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn voice_is_bundled_and_independent() {
        assert_eq!(&CHECK[..4], b"RIFF");
        assert_eq!(&CHECK[8..12], b"WAVE");
        assert_eq!(u32::from_le_bytes(CHECK[24..28].try_into().unwrap()), 48000);
        let n = u32::from_le_bytes(CHECK[40..44].try_into().unwrap()) as usize;
        assert_eq!(n, CHECK.len() - 44);
        assert!(n > 48000 && n < 144000);
        let pair = MaterialPair::default();
        let only_cue = check_wave(pair, 70, 0);
        let only_voice = check_wave(pair, 0, 70);
        assert_ne!(only_cue, only_voice);
        assert!(only_voice[44..44 + 4800].iter().all(|b| *b == 0));
        assert!(check_wave(pair, 0, 0)[44..].iter().all(|b| *b == 0));
        assert_ne!(check_wave(pair, 40, 70), check_wave(pair, 40, 30));
    }
}
