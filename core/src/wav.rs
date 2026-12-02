//! Разбор WAV-заголовка и расчёт `audio_ctx`.
//!
//! Микрофон пишет 16 кГц моно s16le (как `parec` в `harbour-opencode`), но
//! парсер не привязан к этому формату: он читает только то, что нужно для
//! `audio_ctx` — число отсчётов и частоту.

use std::fs::{self, File};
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

/// Дописать тишину до `min_seconds` и сохранить копию в `dst`.
///
/// whisper.cpp 1.5.4 молча возвращает пустую строку для записей короче
/// секунды (issue #2065, исправлено в PR #3028). Вместо обновления движка
/// добиваем короткий WAV нулями: заголовок `data` и размер RIFF обновляются,
/// звук не меняется — к нему просто добавляется тишина.
///
/// Возвращает `true`, если копия записана и в ней есть добавленные отсчёты.
/// Если запись уже не короче `min_seconds`, `dst` не создаётся.
pub fn pad_to_min_duration(
    src: impl AsRef<Path>,
    dst: impl AsRef<Path>,
    min_seconds: f64,
) -> std::io::Result<bool> {
    let bytes = fs::read(src)?;
    if bytes.len() < 12 || &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "not a RIFF/WAVE file",
        ));
    }

    let mut sample_rate = 0u32;
    let mut channels = 0u16;
    let mut bits = 0u16;
    let mut data_pos: Option<usize> = None; // смещение чанка `data` (id)
    let mut data_len = 0usize;

    let mut pos = 12usize;
    while pos + 8 <= bytes.len() {
        let id = &bytes[pos..pos + 4];
        let size = u32::from_le_bytes([
            bytes[pos + 4],
            bytes[pos + 5],
            bytes[pos + 6],
            bytes[pos + 7],
        ]) as usize;
        let body = pos + 8;
        match id {
            b"fmt " => {
                if size >= 16 && body + 16 <= bytes.len() {
                    channels = u16::from_le_bytes([bytes[body + 2], bytes[body + 3]]);
                    sample_rate = u32::from_le_bytes([
                        bytes[body + 4],
                        bytes[body + 5],
                        bytes[body + 6],
                        bytes[body + 7],
                    ]);
                    bits = u16::from_le_bytes([bytes[body + 14], bytes[body + 15]]);
                }
            }
            b"data" => {
                // Файл мог быть обрезан: не выходим за реальные байты.
                let available = bytes.len().saturating_sub(body);
                data_pos = Some(pos);
                data_len = size.min(available);
                break;
            }
            _ => {}
        }
        pos = body + size + (size % 2);
    }

    let data_pos = data_pos.ok_or_else(|| {
        std::io::Error::new(std::io::ErrorKind::InvalidData, "WAV has no data chunk")
    })?;
    if sample_rate == 0 || channels == 0 || bits == 0 {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "WAV has no valid fmt chunk",
        ));
    }

    let bytes_per_frame = channels as usize * (bits as usize / 8).max(1);
    let want_samples = (min_seconds.max(0.0) * sample_rate as f64).ceil() as usize;
    let want_bytes = want_samples * bytes_per_frame;
    let data_body = data_pos + 8;
    if data_len >= want_bytes {
        return Ok(false);
    }

    let mut pad_bytes = want_bytes - data_len;
    // Чанки WAV выравниваются по чётной границе; для 8-битного моно
    // недостающий байт — это ещё один нулевой отсчёт.
    if pad_bytes % 2 == 1 {
        pad_bytes += 1;
    }
    let new_data_len = data_len + pad_bytes;
    // Если исходный `data` нечётной длины, за ним уже стоит байт выравнивания.
    // Для обрезанного файла этого байта может не быть — тогда пишем в конец.
    let insert_at = (data_body + data_len + (data_len % 2)).min(bytes.len());

    let mut out = Vec::with_capacity(bytes.len() + pad_bytes);
    out.extend_from_slice(&bytes[..insert_at]);
    out.extend(std::iter::repeat(0u8).take(pad_bytes));
    out.extend_from_slice(&bytes[insert_at..]);

    // Обновляем размер `data` и общий размер RIFF.
    out[data_pos + 4..data_pos + 8].copy_from_slice(&(new_data_len as u32).to_le_bytes());
    let riff_len = (out.len() - 8) as u32;
    out[4..8].copy_from_slice(&riff_len.to_le_bytes());

    fs::write(dst, out)?;
    Ok(true)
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

    /// Простой 16 кГц моно s16le WAV с `samples` нулевыми отсчётами.
    fn wav_bytes(samples: u32) -> Vec<u8> {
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
        bytes
    }

    fn test_dir(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("translator-core-wav-{name}"));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn parses_wav_info() {
        let dir = test_dir("info");
        let path = dir.join("tone.wav");
        let samples = 8000u32;
        std::fs::write(&path, wav_bytes(samples)).unwrap();

        let got = info(&path).unwrap();
        assert_eq!(got.sample_rate, 16_000);
        assert_eq!(got.channels, 1);
        assert_eq!(got.samples, samples);
        assert!((got.seconds() - 0.5).abs() < 1e-6);
    }

    #[test]
    fn pads_short_wav_with_silence() {
        let dir = test_dir("pad");
        let src = dir.join("short.wav");
        let dst = dir.join("padded.wav");
        std::fs::write(&src, wav_bytes(8000)).unwrap();

        assert!(pad_to_min_duration(&src, &dst, 1.2).unwrap());

        let got = info(&dst).unwrap();
        assert_eq!(got.sample_rate, 16_000);
        assert_eq!(got.channels, 1);
        // ceil(1.2 * 16000) = 19200 отсчётов.
        assert_eq!(got.samples, 19_200);
        assert!((got.seconds() - 1.2).abs() < 1e-6);

        let raw = std::fs::read(&dst).unwrap();
        let riff_len = u32::from_le_bytes([raw[4], raw[5], raw[6], raw[7]]) as usize;
        assert_eq!(riff_len, raw.len() - 8);
        // Звук не изменился: первые 0.5 c — те же байты.
        let src_raw = std::fs::read(&src).unwrap();
        assert_eq!(&raw[44..44 + 16_000], &src_raw[44..44 + 16_000]);
    }

    #[test]
    fn leaves_long_enough_wav_alone() {
        let dir = test_dir("nopad");
        let src = dir.join("long.wav");
        let dst = dir.join("padded.wav");
        // 1.5 c — уже больше 1.2 c.
        std::fs::write(&src, wav_bytes(24_000)).unwrap();

        assert!(!pad_to_min_duration(&src, &dst, 1.2).unwrap());
        assert!(!dst.exists());
    }
}
