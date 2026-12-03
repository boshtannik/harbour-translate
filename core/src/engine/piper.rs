//! TTS через `piper`.
//!
//! Piper читает текст из stdin и пишет WAV в `-f`. `espeak-ng-data` ищется
//! рядом с бинарём, поэтому процесс запускается с `current_dir` = каталог piper
//! (как в `harbour-opencode`).

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

use super::Tts;
use crate::{Error, Result};

/// Вызов `piper`.
#[derive(Debug, Clone)]
pub struct Piper {
    /// Каталог с бинарём piper и `espeak-ng-data`.
    pub home: PathBuf,
    /// `.onnx` голоса.
    pub model: PathBuf,
    /// `.onnx.json` голоса.
    pub config: PathBuf,
    /// Скорость речи: 1.0 — как записано в голосе.
    pub length_scale: Option<f32>,
}

impl Piper {
    /// Движок для конкретного голоса.
    pub fn new(
        home: impl Into<PathBuf>,
        model: impl Into<PathBuf>,
        config: impl Into<PathBuf>,
    ) -> Self {
        Self {
            home: home.into(),
            model: model.into(),
            config: config.into(),
            length_scale: None,
        }
    }

    /// Путь к бинарю piper внутри [`Piper::home`].
    pub fn bin(&self) -> PathBuf {
        self.home.join("piper")
    }

    /// Один запуск piper. Вынесен отдельно, чтобы можно было повторить его
    /// после временной ошибки динамического линкера.
    fn run_once(&self, text: &str, out_path: &Path) -> Result<()> {
        let bin = self.bin();
        let mut cmd = Command::new(&bin);
        cmd.current_dir(&self.home); // чтобы нашёлся espeak-ng-data
                                     // `$ORIGIN` в RUNPATH обычно работает, но после обновления RPM
                                     // динамический линкер иногда не видит соседние .so. Явный путь
                                     // убирает эту зависимость: библиотеки лежат рядом с piper.
        cmd.env("LD_LIBRARY_PATH", &self.home);
        let espeak_data = self.home.join("espeak-ng-data");
        if espeak_data.is_dir() {
            // espeak-ng ищет `<ESPEAK_DATA_PATH>/espeak-ng-data`, поэтому в
            // переменную кладём родительский каталог, а аргументу piper —
            // сам каталог данных.
            cmd.env("ESPEAK_DATA_PATH", &self.home)
                .arg("--espeak_data")
                .arg(&espeak_data);
        }
        cmd.arg("-m")
            .arg(&self.model)
            .arg("-c")
            .arg(&self.config)
            .arg("-f")
            .arg(out_path)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        if let Some(ls) = self.length_scale {
            cmd.arg("--length-scale").arg(ls.to_string());
        }
        let mut child = cmd
            .spawn()
            .map_err(|e| Error::Tts(format!("{}: {e}", bin.display())))?;
        if let Some(mut stdin) = child.stdin.take() {
            stdin
                .write_all(text.as_bytes())
                .map_err(|e| Error::Tts(e.to_string()))?;
        }
        let res = child
            .wait_with_output()
            .map_err(|e| Error::Tts(e.to_string()))?;
        if !res.status.success() {
            let err = String::from_utf8_lossy(&res.stderr).trim().to_string();
            return Err(Error::Tts(if err.is_empty() {
                format!("piper exited with {}", res.status)
            } else {
                err
            }));
        }
        if !out_path.exists() {
            return Err(Error::Tts("piper wrote no audio".to_string()));
        }
        Ok(())
    }
}

/// Ошибка загрузки разделяемой библиотеки: после обновления пакета линкер
/// может не увидеть файл, который уже лежит на месте. Такое лечится повтором.
fn is_loader_error(error: &str) -> bool {
    error.contains("error while loading shared libraries")
        || error.contains("cannot open shared object file")
        || error.contains("libespeak-ng")
}

impl Tts for Piper {
    fn synthesize(&self, text: &str, _lang: &str, out_path: &Path) -> Result<()> {
        let bin = self.bin();
        if !bin.exists() {
            return Err(Error::Tts(format!("piper not found: {}", bin.display())));
        }

        let mut first_error = None;
        for attempt in 0..2 {
            if attempt > 0 {
                // Даём rpm/линкеру завершить замену файлов.
                std::thread::sleep(Duration::from_millis(250));
            }
            let _ = std::fs::remove_file(out_path);
            match self.run_once(text, out_path) {
                Ok(()) => return Ok(()),
                Err(e) => {
                    if attempt == 0 && is_loader_error(&e.to_string()) {
                        first_error = Some(e);
                        continue;
                    }
                    return Err(e);
                }
            }
        }
        Err(first_error.unwrap_or_else(|| Error::Tts("piper failed".to_string())))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognizes_loader_errors() {
        assert!(is_loader_error(
            "piper: error while loading shared libraries: libespeak-ng.so.1: \
             cannot open shared object file: No such file or directory"
        ));
        assert!(!is_loader_error("piper exited with status 1"));
    }
}
