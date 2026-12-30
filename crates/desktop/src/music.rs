//! Background music uses its own native playback channel, independent of
//! PlaySoundW's material/voice cues. The playlist contains approved assets.
use std::time::{Duration, Instant};

pub const TRACKS: [(&str, &str); 4] = [
    ("Sở Hà Hán Giới", "so-ha-han-gioi.mp3"),
    ("Khai Cuộc", "khai-cuoc.mp3"),
    ("Tàn Cuộc Tĩnh Tâm", "tan-cuoc-tinh-tam.mp3"),
    ("Cờ Úp Cao Trào", "co-up-cao-trao.mp3"),
];
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MusicScene {
    Battle,
    Lobby,
    Puzzle,
    CoUp,
}
impl MusicScene {
    pub const fn track_index(self) -> usize {
        match self {
            Self::Battle => 0,
            Self::Lobby => 1,
            Self::Puzzle => 2,
            Self::CoUp => 3,
        }
    }
}
pub struct MusicDesk {
    pub enabled: bool,
    pub volume: u8,
    pub index: usize,
    scene: Option<MusicScene>,
    active: bool,
    failed: bool,
    next_poll: Instant,
}
impl Default for MusicDesk {
    fn default() -> Self {
        Self {
            enabled: true,
            volume: 35,
            index: 0,
            scene: None,
            active: false,
            failed: false,
            next_poll: Instant::now(),
        }
    }
}
impl MusicDesk {
    pub fn title(&self) -> &'static str {
        TRACKS[self.index].0
    }
    pub fn status(&self) -> &'static str {
        if !self.enabled {
            "Nhạc nền tắt"
        } else if self.failed {
            "Không mở được nhạc nền"
        } else if self.active {
            "Đang phát nhạc nền"
        } else {
            "Nhạc nền sẵn sàng"
        }
    }
    pub fn toggle(&mut self, device: bool) {
        self.enabled = !self.enabled;
        self.failed = false;
        if !self.enabled {
            self.close();
        } else if device {
            self.start();
        }
    }
    pub fn change_volume(&mut self, delta: i8) {
        self.volume = (i16::from(self.volume) + i16::from(delta)).clamp(0, 100) as u8;
        if self.active {
            let _ = platform::volume(self.volume);
        }
    }
    pub fn next(&mut self, device: bool) {
        self.close();
        self.index = (self.index + 1) % TRACKS.len();
        self.failed = false;
        if self.enabled && device {
            self.start();
        }
    }
    pub fn set_scene(&mut self, scene: MusicScene, device: bool) {
        if self.scene == Some(scene) {
            return;
        }
        self.scene = Some(scene);
        let target = scene.track_index();
        if self.index == target {
            return;
        }
        self.close();
        self.index = target;
        self.failed = false;
        if self.enabled && device {
            self.start();
        }
    }
    pub fn start(&mut self) {
        if self.enabled && !self.active && !self.failed {
            self.active = platform::play(TRACKS[self.index].1, self.volume);
            self.failed = !self.active;
            self.next_poll = Instant::now() + Duration::from_secs(1);
        }
    }
    pub fn tick(&mut self, now: Instant) -> bool {
        if !self.active || now < self.next_poll {
            return false;
        }
        self.next_poll = now + Duration::from_secs(1);
        match platform::finished() {
            Some(true) => {
                self.next(true);
                true
            }
            Some(false) => false,
            None => {
                self.close();
                self.failed = true;
                true
            }
        }
    }
    fn close(&mut self) {
        if self.active {
            platform::close();
        }
        self.active = false;
    }
}
impl Drop for MusicDesk {
    fn drop(&mut self) {
        self.close();
    }
}
#[cfg(windows)]
#[allow(unsafe_code)]
mod platform {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Media::Multimedia::mciSendStringW;
    const ALIAS: &str = "dt_kydai_music";
    fn run(s: &str) -> Option<String> {
        let mut buffer = [0_u16; 128];
        let cmd = s
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect::<Vec<_>>();
        // This alias affects only this application's opened audio device.
        let code = unsafe {
            mciSendStringW(
                cmd.as_ptr(),
                buffer.as_mut_ptr(),
                buffer.len() as u32,
                std::ptr::null_mut(),
            )
        };
        if code != 0 {
            return None;
        }
        Some(String::from_utf16_lossy(
            &buffer[..buffer.iter().position(|v| *v == 0).unwrap_or(buffer.len())],
        ))
    }
    pub(super) fn play(file: &str, level: u8) -> bool {
        let Some(dir) = std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(std::path::Path::to_path_buf))
        else {
            return false;
        };
        let mut path = dir.join("music").join(file);
        if !path.is_file() && cfg!(debug_assertions) {
            path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../audio/assets/music")
                .join(file);
        }
        if !path.is_file() {
            return false;
        }
        // Windows filenames cannot contain a double quote. MCI consumes a
        // quoted UTF-16 filename; the alias is fixed, never user supplied.
        let wide = path.as_os_str().encode_wide().collect::<Vec<_>>();
        let path = String::from_utf16_lossy(&wide);
        if run(&format!("open \"{path}\" type mpegvideo alias {ALIAS}")).is_none() {
            return false;
        }
        if !volume(level) || run(&format!("play {ALIAS} from 0")).is_none() {
            close();
            return false;
        }
        true
    }
    pub(super) fn volume(v: u8) -> bool {
        run(&format!("setaudio {ALIAS} volume to {}", u32::from(v) * 10)).is_some()
    }
    pub(super) fn finished() -> Option<bool> {
        run(&format!("status {ALIAS} mode")).map(|s| s.eq_ignore_ascii_case("stopped"))
    }
    pub(super) fn close() {
        let _ = run(&format!("close {ALIAS}"));
    }
}
#[cfg(not(windows))]
mod platform {
    pub(super) fn play(_: &str, _: u8) -> bool {
        false
    }
    pub(super) fn volume(_: u8) -> bool {
        false
    }
    pub(super) fn finished() -> Option<bool> {
        None
    }
    pub(super) fn close() {}
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn playlist_state_and_volume_are_independent() {
        let mut d = MusicDesk::default();
        assert_eq!(d.title(), "Sở Hà Hán Giới");
        d.change_volume(15);
        assert_eq!(d.volume, 50);
        for (expected, _) in TRACKS.iter().skip(1) {
            d.next(false);
            assert_eq!(d.title(), *expected);
        }
        d.next(false);
        assert_eq!(d.title(), "Sở Hà Hán Giới");
        d.toggle(false);
        assert!(!d.enabled);
        assert_eq!(d.volume, 50);
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../audio/assets/music");
        let mut files: Vec<_> = std::fs::read_dir(&dir)
            .unwrap()
            .filter_map(|entry| {
                let path = entry.unwrap().path();
                (path.extension().and_then(|ext| ext.to_str()) == Some("mp3"))
                    .then(|| path.file_name().unwrap().to_string_lossy().into_owned())
            })
            .collect();
        files.sort();
        let mut expected: Vec<_> = TRACKS.iter().map(|(_, file)| file.to_string()).collect();
        expected.sort();
        assert_eq!(files, expected);
        for (name, file) in TRACKS {
            assert!(!name.is_empty());
            assert!(std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../audio/assets/music")
                .join(file)
                .is_file());
        }
    }
    #[test]
    fn scene_switching_follows_mode_and_respects_manual_next() {
        let mut d = MusicDesk::default();
        d.set_scene(MusicScene::Lobby, false);
        assert_eq!(d.title(), "Khai Cuộc");
        d.next(false);
        assert_eq!(d.title(), "Tàn Cuộc Tĩnh Tâm");
        d.set_scene(MusicScene::Lobby, false);
        assert_eq!(d.title(), "Tàn Cuộc Tĩnh Tâm");
        d.set_scene(MusicScene::CoUp, false);
        assert_eq!(d.title(), "Cờ Úp Cao Trào");
        d.set_scene(MusicScene::Puzzle, false);
        assert_eq!(d.title(), "Tàn Cuộc Tĩnh Tâm");
        d.set_scene(MusicScene::Battle, false);
        assert_eq!(d.title(), "Sở Hà Hán Giới");
    }
}
