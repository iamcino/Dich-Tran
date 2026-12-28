//! Optional Vietnamese system voice. Text stays authoritative; no network
//! TTS, no English fallback, no blocking of the event/render thread.
use std::sync::{
    atomic::{AtomicU8, Ordering},
    mpsc::{self, Sender},
    Arc,
};
use std::thread::JoinHandle;

#[derive(Clone, Copy)]
enum Command {
    Check(u8),
    Cancel,
    Stop,
}

pub struct Announcer {
    status: Arc<AtomicU8>, // 0 unknown, 1 checking, 2 available, 3 unavailable
    worker: Option<(Sender<Command>, JoinHandle<()>)>,
}
impl Default for Announcer {
    fn default() -> Self {
        Self {
            status: Arc::new(AtomicU8::new(0)),
            worker: None,
        }
    }
}
impl Announcer {
    pub fn prepare(&mut self) {
        if self.worker.is_some() {
            return;
        }
        self.status.store(1, Ordering::Relaxed);
        let (tx, rx) = mpsc::channel();
        let status = self.status.clone();
        match std::thread::Builder::new()
            .name("dt-vi-voice".into())
            .spawn(move || backend(rx, status))
        {
            Ok(handle) => self.worker = Some((tx, handle)),
            Err(_) => self.status.store(3, Ordering::Relaxed),
        }
    }
    pub fn check(&mut self, volume: u8) {
        if volume == 0 {
            return;
        }
        self.prepare();
        if let Some((tx, _)) = &self.worker {
            let _ = tx.send(Command::Check(volume.min(100)));
        }
    }
    pub fn cancel(&self) {
        if let Some((tx, _)) = &self.worker {
            let _ = tx.send(Command::Cancel);
        }
    }
    pub fn description(&self) -> &'static str {
        match self.status.load(Ordering::Relaxed) {
            0 => "Dùng giọng tiếng Việt trên máy.",
            1 => "Đang tìm giọng tiếng Việt…",
            2 => "Giọng tiếng Việt sẵn sàng.",
            _ => "Chưa có giọng tiếng Việt; vẫn báo bằng chữ.",
        }
    }
}
impl Drop for Announcer {
    fn drop(&mut self) {
        if let Some((tx, thread)) = self.worker.take() {
            let _ = tx.send(Command::Stop);
            drop(tx);
            let _ = thread.join();
        }
    }
}
#[cfg(not(windows))]
fn backend(rx: mpsc::Receiver<Command>, status: Arc<AtomicU8>) {
    status.store(3, Ordering::Relaxed);
    // Consume without claiming playback on a render-only host.
    while let Ok(cmd) = rx.recv() {
        match cmd {
            Command::Check(volume) => {
                let _ = volume;
            }
            Command::Cancel => {}
            Command::Stop => break,
        }
    }
}
#[cfg(windows)]
#[allow(unsafe_code)]
fn backend(rx: mpsc::Receiver<Command>, status: Arc<AtomicU8>) {
    use windows::{
        core::BSTR,
        Win32::{
            Media::Speech::{
                ISpeechVoice, SVSFPurgeBeforeSpeak, SVSFlagsAsync, SpVoice, SpeechVoiceSpeakFlags,
            },
            System::Com::{
                CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_INPROC_SERVER,
                COINIT_APARTMENTTHREADED,
            },
        },
    };
    // COM objects stay on this dedicated initialized apartment. No external
    // services; language 0x042a is Vietnamese. Prefer male if present.
    unsafe {
        if CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_err() {
            status.store(3, Ordering::Relaxed);
            return;
        }
        {
            let voice: Option<ISpeechVoice> = (|| {
                let voice: ISpeechVoice =
                    CoCreateInstance(&SpVoice, None, CLSCTX_INPROC_SERVER).ok()?;
                let tokens = voice
                    .GetVoices(&BSTR::from("Language=42A"), &BSTR::from("Gender=Male"))
                    .ok()?;
                if tokens.Count().ok()? < 1 {
                    return None;
                }
                let token = tokens.Item(0).ok()?;
                voice.putref_Voice(&token).ok()?;
                voice.SetRate(-2).ok()?;
                Some(voice)
            })();
            status.store(if voice.is_some() { 2 } else { 3 }, Ordering::Relaxed);
            let purge = SpeechVoiceSpeakFlags(SVSFlagsAsync.0 | SVSFPurgeBeforeSpeak.0);
            while let Ok(cmd) = rx.recv() {
                match cmd {
                    Command::Check(volume) => {
                        if let Some(v) = &voice {
                            let _ = v.SetVolume(i32::from(volume));
                            if v.Speak(&BSTR::from("Chiếu tướng!"), purge).is_err() {
                                status.store(3, Ordering::Relaxed);
                            }
                        }
                    }
                    Command::Cancel => {
                        if let Some(v) = &voice {
                            let _ = v.Speak(&BSTR::new(), purge);
                        }
                    }
                    Command::Stop => {
                        if let Some(v) = &voice {
                            let _ = v.Speak(&BSTR::new(), purge);
                        }
                        break;
                    }
                }
            }
        }
        CoUninitialize();
    }
}
