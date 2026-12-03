//! STT через `whisper-cli` (whisper.cpp с патчем `--audio-ctx` от FUTO).
//!
//! Режим — **транскрипция** (`-l ru`), не перевод: переводит следующий этап,
//! OPUS-MT. Поэтому в UI остаётся и русский оригинал, а качество английского
//! не зависит от того, как whisper «догадался» перевести фразу целиком.

use std::path::{Path, PathBuf};
use std::process::Command;

use super::Stt;
use crate::wav;
use crate::{Error, Result};

/// Вызов `whisper-cli`.
#[derive(Debug, Clone)]
pub struct WhisperCli {
    /// Путь к бинарю (`/usr/libexec/harbour-translate/whisper-cli`).
    pub bin: PathBuf,
    /// Путь к модели (`~/.local/share/harbour-translate/models/<id>/…bin`).
    pub model: PathBuf,
    /// Потоки для инференса. На 10 IV 8 потоков ~2× быстрее, чем 4.
    pub threads: u32,
}

impl WhisperCli {
    /// Движок с числом потоков по числу ядер.
    pub fn new(bin: impl Into<PathBuf>, model: impl Into<PathBuf>) -> Self {
        let threads = std::thread::available_parallelism()
            .map(|n| n.get() as u32)
            .unwrap_or(4)
            .clamp(1, 16);
        Self {
            bin: bin.into(),
            model: model.into(),
            threads,
        }
    }

    /// Переопределить число потоков (для замеров и настроек).
    pub fn with_threads(mut self, threads: u32) -> Self {
        self.threads = threads.max(1);
        self
    }

    /// Один прогон `whisper-cli`. `ctx = 0` — штатное окно 1500.
    fn run(&self, wav: &Path, lang: &str, ctx: u32) -> Result<String> {
        let mut cmd = Command::new(&self.bin);
        cmd.arg("-m")
            .arg(&self.model)
            .arg("-f")
            .arg(wav)
            .arg("-l")
            .arg(lang)
            .arg("-t")
            .arg(self.threads.to_string())
            .arg("-nt");
        if ctx > 0 {
            cmd.arg("-c").arg(ctx.to_string());
        }
        let out = cmd
            .output()
            .map_err(|e| Error::Stt(format!("{}: {e}", self.bin.display())))?;
        if !out.status.success() {
            let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
            return Err(Error::Stt(if err.is_empty() {
                format!("whisper-cli exited with {}", out.status)
            } else {
                err
            }));
        }
        Ok(clean_stdout(&String::from_utf8_lossy(&out.stdout)))
    }
}

/// До какой длины добивать короткие записи перед повтором.
///
/// whisper.cpp 1.5.4 возвращает пустую строку для совсем коротких файлов;
/// 1.2 c достаточно, чтобы модель услышала односложное слово вроде «Da».
const MIN_SPEECH_SECONDS: f64 = 1.2;

impl Stt for WhisperCli {
    fn transcribe(&self, wav: &Path, lang: &str) -> Result<String> {
        let ctx = wav::audio_ctx_for(wav).unwrap_or(0);
        // Обрезанное окно может не поймать очень короткую фразу — тогда один
        // повтор с полным окном (дороже, но лучше пустого результата).
        let mut text = self.run(wav, lang, ctx)?;
        if text.trim().is_empty() {
            // Сначала пробуем тот же `ctx`, но на копии, добитой тишиной до
            // 1.2 c: это лечит пустой ответ whisper на записях короче секунды.
            let padded = padded_path();
            match wav::pad_to_min_duration(wav, &padded, MIN_SPEECH_SECONDS) {
                Ok(true) => {
                    log::warn!("STT: пусто при ctx={ctx}, повтор на записи с тишиной");
                    let retry = self.run(&padded, lang, ctx);
                    let _ = std::fs::remove_file(&padded);
                    text = retry?;
                }
                Ok(false) => {}
                Err(e) => log::warn!("STT: не удалось добить тишину: {e}"),
            }
        }
        if text.trim().is_empty() {
            log::warn!("STT: пусто при ctx={ctx}, повтор с полным окном");
            text = self.run(wav, lang, 0)?;
        }
        if is_no_speech(&text) {
            return Err(Error::NoSpeech);
        }
        Ok(text)
    }
}

/// Уникальный путь во временном каталоге для копии с тишиной.
fn padded_path() -> PathBuf {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    std::env::temp_dir().join(format!(
        "harbour-translate-stt-{}-{stamp}.wav",
        std::process::id()
    ))
}

/// Убрать служебные строки `whisper-cli` (`system_info:`, `main:`, тайминги).
fn clean_stdout(raw: &str) -> String {
    raw.lines()
        .filter(|l| {
            let l = l.trim_start();
            !l.is_empty()
                && !l.starts_with("whisper_")
                && !l.starts_with("main:")
                && !l.starts_with("system_info:")
        })
        .map(str::trim)
        .collect::<Vec<_>>()
        .join(" ")
        .trim()
        .to_string()
}

/// Похоже ли, что модель не услышала речь (тишина/шум).
///
/// whisper на тишине любит выдавать `[BLANK_AUDIO]`, `(speaking in foreign
/// language)` или просто пустую строку — такие ответы переводить нельзя.
pub fn is_no_speech(text: &str) -> bool {
    let t = text.trim();
    if t.is_empty() {
        return true;
    }
    const BARE: &[&str] = &[
        "no speech",
        "nospeech",
        "no audio",
        "[blank_audio]",
        "(blank_audio)",
    ];
    if BARE.iter().any(|b| t.eq_ignore_ascii_case(b)) {
        return true;
    }
    // Ничего не осталось вне скобок → там были только пометки вроде "[MUSIC]".
    let mut outside = String::new();
    let mut depth: u32 = 0;
    let mut bracket: u32 = 0;
    for ch in t.chars() {
        match ch {
            '(' => depth += 1,
            ')' => depth = depth.saturating_sub(1),
            '[' => bracket += 1,
            ']' => bracket = bracket.saturating_sub(1),
            _ if depth == 0 && bracket == 0 => outside.push(ch),
            _ => {}
        }
    }
    outside.trim().is_empty()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 16 кГц моно s16le WAV с `samples` нулевыми отсчётами.
    fn wav_bytes(samples: u32) -> Vec<u8> {
        let data_len = samples * 2;
        let mut bytes = Vec::new();
        bytes.extend_from_slice(b"RIFF");
        bytes.extend_from_slice(&(36 + data_len).to_le_bytes());
        bytes.extend_from_slice(b"WAVEfmt ");
        bytes.extend_from_slice(&16u32.to_le_bytes());
        bytes.extend_from_slice(&1u16.to_le_bytes());
        bytes.extend_from_slice(&1u16.to_le_bytes());
        bytes.extend_from_slice(&16_000u32.to_le_bytes());
        bytes.extend_from_slice(&32_000u32.to_le_bytes());
        bytes.extend_from_slice(&2u16.to_le_bytes());
        bytes.extend_from_slice(&16u16.to_le_bytes());
        bytes.extend_from_slice(b"data");
        bytes.extend_from_slice(&data_len.to_le_bytes());
        bytes.extend(std::iter::repeat(0u8).take(data_len as usize));
        bytes
    }

    #[cfg(unix)]
    #[test]
    fn retries_short_audio_with_padded_copy() {
        use std::os::unix::fs::PermissionsExt;

        let dir = std::env::temp_dir().join(format!(
            "translator-core-whisper-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let wav = dir.join("short.wav");
        std::fs::write(&wav, wav_bytes(8000)).unwrap();

        let bin = dir.join("fake-whisper.sh");
        std::fs::write(
            &bin,
            "#!/bin/sh\n\
             while [ $# -gt 0 ]; do\n\
               if [ \"$1\" = \"-f\" ]; then f=\"$2\"; fi\n\
               shift\n\
             done\n\
             case \"$f\" in\n\
               *short.wav) ;;\n\
               *) echo \"Da.\" ;;\n\
             esac\n",
        )
        .unwrap();
        let mut perms = std::fs::metadata(&bin).unwrap().permissions();
        perms.set_mode(0o755);
        std::fs::set_permissions(&bin, perms).unwrap();

        let stt = WhisperCli::new(&bin, dir.join("model.bin")).with_threads(1);
        assert_eq!(stt.transcribe(&wav, "de").unwrap(), "Da.");
    }

    #[test]
    fn strips_service_lines() {
        let raw = "system_info: n_threads = 8 | AVX = 0\nmain: processing 'x.wav'\nwhisper_print_timings: total time = 10 ms\n Привет, как дела?\n";
        assert_eq!(clean_stdout(raw), "Привет, как дела?");
    }

    #[test]
    fn detects_no_speech() {
        assert!(is_no_speech(""));
        assert!(is_no_speech("   "));
        assert!(is_no_speech("[BLANK_AUDIO]"));
        assert!(is_no_speech("(speaking in foreign language)"));
        assert!(!is_no_speech("Привет, как дела?"));
        assert!(!is_no_speech("[MUSIC] привет"));
    }
}
