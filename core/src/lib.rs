//! Ядро офлайн-переводчика `harbour-translate`.
//!
//! Здесь живёт вся логика перевода и **нет ни строчки Qt**: движки (STT, MT, TTS)
//! подключаются через трейты из [`engine`], поэтому весь конвейер гоняется в
//! `cargo test` с фейковыми движками, а на телефоне — с реальными
//! (`whisper-cli`, OPUS-MT через candle, `piper`).
//!
//! Конвейер одной фразы:
//!
//! ```text
//! wav → STT(ru) → текст ru → MT(ru→en) → текст en → TTS(en) → wav
//! ```
//!
//! Оригинал (ru) сохраняется и показывается в UI — это одно из отличий от
//! режима `whisper -l en`, где whisper сразу переводит и оригинала не остаётся.

pub mod catalog;
pub mod chat;
pub mod engine;
pub mod error;
pub mod pipeline;
pub mod text;
pub mod wav;

pub use chat::{
    is_chat_lang, other_lang, ChatHistory, ChatMessage, ChatSession, MessageState, SessionSummary,
};
pub use error::{Error, Result};
pub use pipeline::{MtRouter, Phrase, Pipeline, Stage, TtsRouter};
