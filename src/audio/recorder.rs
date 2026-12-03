//! Push-to-talk запись через `parec` (PulseAudio) в WAV 16 кГц моно s16le.
//!
//! Зачем не `cpal`: он тянет `alsa-sys`, а в Sailfish SDK нет `alsa-devel`
//! (и `mb2` не ставит BuildRequires в target sysroot). `parec` уже проверен на
//! телефоне в `harbour-opencode` — он пишет ровно тот формат, который ждёт
//! whisper, и не требует ни одной C-зависимости в сборке.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};

/// Готовый бинарь в прошивке Sailfish.
const PAREC: &str = "/usr/bin/parec";

/// Частота, которую ждёт whisper.
const TARGET_RATE: u32 = 16_000;
/// Каналы: моно.
const CHANNELS: u16 = 1;
/// Бит на отсчёт.
const BITS: u16 = 16;
/// Меньше этого запись считается пустой (0.1 с).
const MIN_BYTES: u64 = (TARGET_RATE as u64) * 2 / 10;

/// Запись с микрофона: `start()` → говорим → `stop()` отдаёт путь к WAV.
#[derive(Default)]
pub struct Recorder {
    child: Option<Child>,
    raw: PathBuf,
}

impl Recorder {
    /// Идёт ли запись.
    pub fn is_recording(&self) -> bool {
        self.child.is_some()
    }

    /// Начать запись. `raw` — куда parec пишет сырой PCM (затем обернётся в WAV).
    pub fn start(&mut self, raw: impl Into<PathBuf>) -> Result<(), String> {
        if self.is_recording() {
            return Ok(());
        }
        if !Path::new(PAREC).exists() {
            return Err(format!("{PAREC} not found"));
        }
        let raw = raw.into();
        if let Some(dir) = raw.parent() {
            std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
        let _ = std::fs::remove_file(&raw);

        // parec пишет PCM в файл: читать stdout в отдельном потоке незачем.
        let file = std::fs::File::create(&raw).map_err(|e| format!("{}: {e}", raw.display()))?;
        let child = Command::new(PAREC)
            .args([
                "--format=s16le",
                "--rate=16000",
                "--channels=1",
                "--latency-msec=50",
            ])
            .stdout(Stdio::from(file))
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| format!("{PAREC}: {e}"))?;

        log::info!("rec: started ({TARGET_RATE} Hz) → {}", raw.display());
        self.raw = raw;
        self.child = Some(child);
        Ok(())
    }

    /// Остановить запись и обернуть PCM в WAV.
    pub fn stop(&mut self, out: impl AsRef<Path>) -> Result<PathBuf, String> {
        if self.child.is_none() {
            return Err("not recording".to_string());
        }
        self.kill();
        let out = out.as_ref().to_path_buf();

        let pcm = std::fs::read(&self.raw).map_err(|e| format!("{}: {e}", self.raw.display()))?;
        let _ = std::fs::remove_file(&self.raw);
        if (pcm.len() as u64) < MIN_BYTES {
            return Err("empty recording".to_string());
        }
        if let Some(dir) = out.parent() {
            std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
        let mut file =
            std::fs::File::create(&out).map_err(|e| format!("{}: {e}", out.display()))?;
        file.write_all(&wav_header(pcm.len() as u32))
            .and_then(|()| file.write_all(&pcm))
            .map_err(|e| e.to_string())?;

        let secs = pcm.len() as f32 / (TARGET_RATE as f32 * 2.0);
        log::info!("rec: stopped, {secs:.2} s → {}", out.display());
        Ok(out)
    }

    /// Бросить запись, ничего не сохраняя (отмена из UI).
    pub fn cancel(&mut self) {
        if self.child.is_some() {
            self.kill();
            let _ = std::fs::remove_file(&self.raw);
            log::info!("rec: cancelled");
        }
    }

    /// Убить parec и дождаться его выхода.
    fn kill(&mut self) {
        if let Some(mut child) = self.child.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

impl Drop for Recorder {
    fn drop(&mut self) {
        self.cancel();
    }
}

/// RIFF-заголовок для сырого PCM 16 кГц моно s16le.
fn wav_header(data_len: u32) -> Vec<u8> {
    let byte_rate = TARGET_RATE * CHANNELS as u32 * (BITS as u32 / 8);
    let block_align = CHANNELS * (BITS / 8);
    let mut h = Vec::with_capacity(44);
    h.extend_from_slice(b"RIFF");
    h.extend_from_slice(&(36 + data_len).to_le_bytes());
    h.extend_from_slice(b"WAVEfmt ");
    h.extend_from_slice(&16u32.to_le_bytes());
    h.extend_from_slice(&1u16.to_le_bytes()); // PCM
    h.extend_from_slice(&CHANNELS.to_le_bytes());
    h.extend_from_slice(&TARGET_RATE.to_le_bytes());
    h.extend_from_slice(&byte_rate.to_le_bytes());
    h.extend_from_slice(&block_align.to_le_bytes());
    h.extend_from_slice(&BITS.to_le_bytes());
    h.extend_from_slice(b"data");
    h.extend_from_slice(&data_len.to_le_bytes());
    h
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wraps_pcm_into_16k_mono_wav() {
        let dir = std::env::temp_dir().join("harbour-translate-tests");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("rec.wav");
        // 0.5 с тишины на 16 кГц моно s16le.
        let pcm = vec![0u8; 16_000];
        let mut f = std::fs::File::create(&path).unwrap();
        f.write_all(&wav_header(pcm.len() as u32)).unwrap();
        f.write_all(&pcm).unwrap();
        f.sync_all().unwrap();

        let info = translator_core::wav::info(&path).unwrap();
        assert_eq!(info.sample_rate, 16_000);
        assert_eq!(info.channels, 1);
        assert_eq!(info.samples, 8_000);
        assert!((info.seconds() - 0.5).abs() < 1e-6);
    }

    #[test]
    fn header_matches_riff_size() {
        let h = wav_header(1000);
        assert_eq!(&h[0..4], b"RIFF");
        assert_eq!(u32::from_le_bytes([h[4], h[5], h[6], h[7]]), 36 + 1000);
        assert_eq!(&h[8..12], b"WAVE");
    }
}
