//! Ошибки конвейера.
//!
//! Один общий тип на все движки: UI показывает `Display`, поэтому сообщения
//! должны быть короткими и человеческими (en — их видит пользователь).

/// Ошибка любого этапа конвейера.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// STT не смог распознать запись.
    #[error("stt: {0}")]
    Stt(String),

    /// MT не смог перевести текст.
    #[error("mt: {0}")]
    Mt(String),

    /// TTS не смог синтезировать речь.
    #[error("tts: {0}")]
    Tts(String),

    /// В записи нет речи (тишина/шум) — фразу не переводим.
    #[error("no speech")]
    NoSpeech,

    /// Пользователь отменил операцию.
    #[error("cancelled")]
    Cancelled,

    /// Файловые операции.
    #[error("io: {0}")]
    Io(#[from] std::io::Error),
}

/// Результат этапа конвейера.
pub type Result<T> = std::result::Result<T, Error>;
