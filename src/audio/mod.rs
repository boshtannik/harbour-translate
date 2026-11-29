//! Микрофон (push-to-talk).
//!
//! Пишем через `parec` (PulseAudio) — так же, как `harbour-opencode`: без
//! C-зависимостей в сборке и без `alsa-devel` в Sailfish SDK. Кнопку держат —
//! parec пишет PCM, отпустили — PCM оборачивается в WAV 16 кГц моно.

pub mod recorder;

pub use recorder::Recorder;
