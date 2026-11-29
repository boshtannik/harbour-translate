//! TTS через `piper`.
//!
//! Piper читает текст из stdin и пишет WAV в `-f`. `espeak-ng-data` ищется
//! рядом с бинарём, поэтому процесс запускается с `current_dir` = каталог piper
//! (как в `harbour-opencode`).

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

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
}

impl Tts for Piper {
    fn synthesize(&self, text: &str, _lang: &str, out_path: &Path) -> Result<()> {
        let bin = self.bin();
        if !bin.exists() {
            return Err(Error::Tts(format!("piper not found: {}", bin.display())));
        }
        let mut cmd = Command::new(&bin);
        cmd.current_dir(&self.home) // чтобы нашёлся espeak-ng-data
            .arg("-m")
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
