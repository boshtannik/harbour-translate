//! Движки конвейера: STT, MT, TTS.
//!
//! Трейты намеренно узкие и синхронные: их вызывают из фонового потока, а
//! асинхронность живёт в UI-слое. Благодаря этому весь конвейер тестируется
//! фейками ([`fake`]) без моделей и без телефона.

pub mod fake;

#[cfg(feature = "mt")]
pub mod marian;
#[cfg(feature = "mt")]
mod spm;

pub mod piper;
pub mod whisper;

use std::path::Path;

use crate::Result;

/// Распознавание речи: WAV → текст на языке `lang`.
pub trait Stt: Send {
    /// Распознать запись. `lang` — язык **речи** (для rust-to-en это `"ru"`).
    fn transcribe(&self, wav: &Path, lang: &str) -> Result<String>;
}

/// Машинный перевод: текст → текст.
pub trait Mt: Send {
    /// Перевести `text` с `from` на `to`.
    ///
    /// Один движок (`MarianMt`) знает только свою пару и игнорирует аргументы;
    /// маршрутизатор ([`crate::MtRouter`]) по ним выбирает модель или цепочку
    /// через промежуточный язык.
    fn translate(&mut self, text: &str, from: &str, to: &str) -> Result<String>;
}

/// Синтез речи: текст → WAV-файл.
pub trait Tts: Send {
    /// Озвучить `text` на языке `lang` в файл `out`.
    fn synthesize(&self, text: &str, lang: &str, out: &Path) -> Result<()>;
}

// `Pipeline` хранит движки по значению; `Box` удобен для фонового потока,
// где модели создаются лениво и хранятся за `Box<dyn ...>`.
impl<T: Mt + ?Sized> Mt for Box<T> {
    fn translate(&mut self, text: &str, from: &str, to: &str) -> Result<String> {
        (**self).translate(text, from, to)
    }
}

impl<T: Tts + ?Sized> Tts for Box<T> {
    fn synthesize(&self, text: &str, lang: &str, out: &Path) -> Result<()> {
        (**self).synthesize(text, lang, out)
    }
}
