//! Фейковые движки для тестов: без моделей, без процессов, детерминированные.
//!
//! Они же — документация контракта трейтов: видно, что конвейеру нужнее
//! всего (текст оригинала доезжает до MT, перевод — до TTS).

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use super::{Mt, Stt, Tts};

/// Взять мьютекс, игнорируя «отравление» после паники в тесте.
fn lock<T>(m: &Arc<Mutex<T>>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}
use crate::{Error, Result};

/// STT, который возвращает заранее заданный текст.
#[derive(Debug, Clone, Default)]
pub struct FakeStt {
    /// Что «услышать». `None` — тишина (движок отдаёт [`Error::NoSpeech`]).
    pub text: Option<String>,
    /// Языки, с которыми его звали (для проверок в тестах).
    pub calls: Arc<Mutex<Vec<String>>>,
}

impl FakeStt {
    /// Услышать `text`.
    pub fn hearing(text: impl Into<String>) -> Self {
        Self {
            text: Some(text.into()),
            calls: Arc::default(),
        }
    }

    /// Услышать тишину.
    pub fn silent() -> Self {
        Self {
            text: None,
            calls: Arc::default(),
        }
    }
}

impl Stt for FakeStt {
    fn transcribe(&self, _wav: &Path, lang: &str) -> Result<String> {
        lock(&self.calls).push(lang.to_string());
        match &self.text {
            Some(t) => Ok(t.clone()),
            None => Err(Error::NoSpeech),
        }
    }
}

/// MT-«словарь»: переводит по таблице, неизвестное помечает `?`.
#[derive(Debug, Clone, Default)]
pub struct FakeMt {
    /// Русское слово → английское.
    pub dict: Vec<(String, String)>,
    /// Что реально пришло на вход (для проверок).
    pub calls: Arc<Mutex<Vec<String>>>,
    /// Пары `from→to`, с которыми его звали.
    pub directions: Arc<Mutex<Vec<(String, String)>>>,
}

impl FakeMt {
    /// Словарь из пар «ru=en».
    pub fn from_pairs(pairs: &[(&str, &str)]) -> Self {
        Self {
            dict: pairs
                .iter()
                .map(|(a, b)| (a.to_string(), b.to_string()))
                .collect(),
            calls: Arc::default(),
            directions: Arc::default(),
        }
    }
}

impl Mt for FakeMt {
    fn translate(&mut self, text: &str, from: &str, to: &str) -> Result<String> {
        lock(&self.calls).push(text.to_string());
        lock(&self.directions).push((from.to_string(), to.to_string()));
        let mut out = Vec::new();
        for word in text.split_whitespace() {
            match self.dict.iter().find(|(ru, _)| ru == word) {
                Some((_, en)) => out.push(en.clone()),
                None => out.push(format!("?{word}")),
            }
        }
        Ok(out.join(" "))
    }
}

/// TTS, который «синтезирует» файл с текстом внутри — удобно проверять, что
/// на озвучку ушёл именно перевод, а не оригинал.
#[derive(Debug, Clone, Default)]
pub struct FakeTts {
    /// Куда писали (последний вызов).
    pub last: Arc<Mutex<Option<PathBuf>>>,
    /// Что озвучивали (последний вызов).
    pub last_text: Arc<Mutex<Option<String>>>,
    /// Язык голоса, с которым его звали.
    pub last_lang: Arc<Mutex<Option<String>>>,
}

impl Tts for FakeTts {
    fn synthesize(&self, text: &str, lang: &str, out: &Path) -> Result<()> {
        std::fs::write(out, text.as_bytes())?;
        *lock(&self.last_lang) = Some(lang.to_string());
        *lock(&self.last) = Some(out.to_path_buf());
        *lock(&self.last_text) = Some(text.to_string());
        Ok(())
    }
}
