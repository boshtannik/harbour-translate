//! Разбор WAV-заголовка и расчёт `audio_ctx`.
//!
//! Микрофон пишет 16 кГц моно s16le (как `parec` в `harbour-opencode`), но
//! парсер не привязан к этому формату: он читает только то, что нужно для
//! `audio_ctx` — число отсчётов и частоту.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

/// Сколько отсчётов в файле и с какой частотой — минимум для `audio_ctx`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WavInfo {
    /// Частота дискретизации, Гц.
    pub sample_rate: u32,
    /// Число каналов.
    pub channels: u16,
    /// Число отсчётов **на канал**.
    pub samples: u32,
}

impl WavInfo {
    /// Длительность записи в секундах.
    pub fn seconds(&self) -> f32 {
        if self.sample_rate == 0 {
            return 0.0;
        }
        self.samples as f32 / self.sample_rate as f32
    }
}

/// Прочитать параметры WAV-файла.
///
/// Ходим по чанкам RIFF, а не доверяем фиксированному смещению: файлы от
/// `parec` и `ffmpeg` кладут `LIST`/`fact` перед `data` в произвольном порядке.
pub fn info(path: impl AsRef<Path>) -> std::io::Result<WavInfo> {
    let mut f = File::open(path)?;
    let mut header = [0u8; 12];
    f.read_exact(&mut header)?;
    if &header[0..4] != b"RIFF" || &header[8..12] != b"WAVE" {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "not a RIFF/WAVE file",
        ));
    }

    let mut sample_rate = 0u32;
    let mut channels = 0u16;
    let mut bits = 0u16;
    let mut data_len: Option<u32> = None;

    loop {
        let mut chunk = [0u8; 8];
        if f.read_exact(&mut chunk).is_err() {
            break;
        }
        let id = [chunk[0], chunk[1], chunk[2], chunk[3]];
        let size = u32::from_le_bytes([chunk[4], chunk[5], chunk[6], chunk[7]]);
        match &id {
            b"fmt " => {
                let mut fmt = vec![0u8; size as usize];
                f.read_exact(&mut fmt)?;
                if fmt.len() >= 16 {
                    channels = u16::from_le_bytes([fmt[2], fmt[3]]);
                    sample_rate = u32::from_le_bytes([fmt[4], fmt[5], fmt[6], fmt[7]]);
                    bits = u16::from_le_bytes([fmt[14], fmt[15]]);
                }
                // Чанки выравниваются по чётной границе.
                if size % 2 == 1 {
                    let _ = f.seek(SeekFrom::Current(1));
                }
            }
            b"data" => {
                data_len = Some(size);
                break;
            }
            _ => {
                let skip = size as i64 + (size % 2) as i64;
                if f.seek(SeekFrom::Current(skip)).is_err() {
                    break;
                }
            }
        }
    }

    let data_len = data_len.unwrap_or(0) as u64;
    let bytes_per_frame = (channels.max(1) as u64) * (bits.max(8) as u64 / 8);
    let samples = (data_len / bytes_per_frame.max(1)) as u32;

    Ok(WavInfo {
        sample_rate,
        channels,
        samples,
    })
}

/// `audio_ctx` для `whisper-cli` — патч FUTO: окно энкодера режется по длине
/// записи, а не всегда 1500 кадров.
///
/// 30-секундное окно whisper = 1500 позиций, по 320 отсчётов (16 кГц) на
/// позицию. Нижняя граница 272 — минимум, на котором модель ещё не разваливается
/// (меньше: галлюцинации и дубли, замерено в M0), верхняя — штатные 1500.
pub fn audio_ctx(samples: u32) -> u32 {
    (samples / 320 + 32).clamp(272, 1500)
}

/// `audio_ctx` по файлу: то, что приложение передаёт в `whisper-cli -c`.
pub fn audio_ctx_for(path: impl AsRef<Path>) -> std::io::Result<u32> {
    Ok(audio_ctx(info(path)?.samples))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ctx_floor_and_ceiling() {
        // 1.5 c речи — всё ещё пол 272.
        assert_eq!(audio_ctx(24_000), 272);
        // 2.5 c: 40000/320 + 32 = 157.
        assert_eq!(audio_ctx(40_000), 272);
        // 10 c: 160000/320 + 32 = 532.
        assert_eq!(audio_ctx(160_000), 532);
        // 30 c и больше — потолок.
        assert_eq!(audio_ctx(480_000), 1500);
    }

    #[test]
    fn parses_wav_info() {
        let dir = std::env::temp_dir().join("translator-core-wav-test");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("tone.wav");
        // 0.5 c, 16 кГц, моно, 16 бит.
        let samples = 8000u32;
        let data_len = samples * 2;
        let mut bytes = Vec::new();
        bytes.extend_from_slice(b"RIFF");
        bytes.extend_from_slice(&(36 + data_len).to_le_bytes());
        bytes.extend_from_slice(b"WAVEfmt ");
        bytes.extend_from_slice(&16u32.to_le_bytes());
        bytes.extend_from_slice(&1u16.to_le_bytes()); // PCM
        bytes.extend_from_slice(&1u16.to_le_bytes()); // mono
        bytes.extend_from_slice(&16_000u32.to_le_bytes());
        bytes.extend_from_slice(&32_000u32.to_le_bytes()); // byte rate
        bytes.extend_from_slice(&2u16.to_le_bytes()); // block align
        bytes.extend_from_slice(&16u16.to_le_bytes()); // bits
        bytes.extend_from_slice(b"data");
        bytes.extend_from_slice(&data_len.to_le_bytes());
        bytes.extend(std::iter::repeat(0u8).take(data_len as usize));
        std::fs::write(&path, &bytes).unwrap();

        let got = info(&path).unwrap();
        assert_eq!(got.sample_rate, 16_000);
        assert_eq!(got.channels, 1);
        assert_eq!(got.samples, samples);
        assert!((got.seconds() - 0.5).abs() < 1e-6);
    }
}
