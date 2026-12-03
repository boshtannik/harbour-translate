//! Конвейер одной фразы: STT → MT → [TTS].
//!
//! Ядро не знает ни про Qt, ни про микрофон: на вход — готовый WAV и языки,
//! на выходе — [`Phrase`] (оригинал + перевод на языке собеседника). Озвучка
//! отделена от перевода: `piper` запускается только по иконке динамика.
//!
//! Пара языков выбирается пользователем; маршрут (возможно, через pivot)
//! строится каталогом. Пользователь видит только языки, а цепочка моделей —
//! деталь реализации.

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::Path;

use crate::catalog::translation_route;
use crate::engine::{Mt, Stt, Tts};
use crate::text::{join_translated, split_for_translation, Chunk};
use crate::{Error, Result};

/// Одна переведённая фраза: и оригинал, и перевод.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Phrase {
    /// Язык, на котором говорил человек (для `ChatMessage::speaker_lang`).
    pub speaker_lang: String,
    /// Язык собеседника (для `ChatMessage::target_lang`).
    pub target_lang: String,
    /// Что услышали (распознавание, без перевода).
    pub original_text: String,
    /// Что получилось на языке собеседника.
    pub translated_text: String,
}

/// Этап конвейера — для индикатора в UI.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stage {
    /// Ничего не происходит.
    Idle,
    /// Идёт запись с микрофона (этим управляет UI, ядро только получает WAV).
    Recording,
    /// Распознаём речь.
    Transcribing,
    /// Переводим текст.
    Translating,
    /// Синтезируем озвучку (только по кнопке).
    Synthesizing,
    /// Готово, результат показан.
    Ready,
}

impl Stage {
    /// Строка для UI.
    pub fn as_str(&self) -> &'static str {
        match self {
            Stage::Idle => "idle",
            Stage::Recording => "recording",
            Stage::Transcribing => "transcribing",
            Stage::Translating => "translating",
            Stage::Synthesizing => "speaking",
            Stage::Ready => "ready",
        }
    }
}

/// Выбор модели перевода по паре языков, с цепочкой через pivot.
///
/// Модели создаются лениво: первый вызов для пары загружает её через `loader`,
/// последующие переиспользуют уже загруженную. `loader` живёт в платформенном
/// слое (`src/worker.rs`) — ядро только знает, какую пару запросить.
pub struct MtRouter<M: Mt, F: FnMut(&str, &str) -> Result<M>> {
    models: HashMap<(String, String), M>,
    loader: F,
}

impl<M: Mt, F: FnMut(&str, &str) -> Result<M>> MtRouter<M, F> {
    /// Создать маршрутизатор; цепочки берутся из [`translation_route`].
    pub fn new(loader: F) -> Self {
        Self {
            models: HashMap::new(),
            loader,
        }
    }

    /// Доступ к загруженной модели пары (для диагностики).
    pub fn has_route(&self, from: &str, to: &str) -> bool {
        self.models
            .contains_key(&(from.to_string(), to.to_string()))
    }

    /// Модель для пары: взять загруженную или создать через `loader`.
    fn model(&mut self, from: &str, to: &str) -> Result<&mut M> {
        let key = (from.to_string(), to.to_string());
        if !self.models.contains_key(&key) {
            let model = (self.loader)(from, to)?;
            self.models.insert(key, model);
        }
        Ok(self
            .models
            .get_mut(&(from.to_string(), to.to_string()))
            .expect("model was just inserted"))
    }
}

impl<M: Mt, F: FnMut(&str, &str) -> Result<M> + Send> Mt for MtRouter<M, F> {
    fn translate(&mut self, text: &str, from: &str, to: &str) -> Result<String> {
        if from == to {
            return Ok(text.to_string());
        }
        let route = translation_route(from, to);
        if route.is_empty() {
            return Err(Error::Mt(format!("no route {from} → {to}")));
        }
        let mut text = text.to_string();
        for (step_from, step_to) in route {
            // Каждый шаг маршрута видит уже переведённый текст: русские куски
            // не должны попасть в модель en→de.
            text = translate_chunked(self.model(step_from, step_to)?, &text, step_from, step_to)?;
        }
        Ok(text)
    }
}

/// Перевести текст кусками, сохранив разделители и абзацы.
///
/// Используется и в ядре, и в `AppMt` из GUI. Если модель вернула пустоту для
/// отдельного куска, оставляем исходный кусок: лучше показать часть без
/// перевода, чем упасть всей фразе с «empty translation».
pub fn translate_chunked<M: Mt>(mt: &mut M, text: &str, from: &str, to: &str) -> Result<String> {
    let chunks = split_for_translation(text);
    let mut translated = Vec::new();
    for chunk in &chunks {
        if let Chunk::Text(part) = chunk {
            match mt.translate(part, from, to) {
                Ok(out) if !out.trim().is_empty() => translated.push(out.trim().to_string()),
                Ok(_) => {
                    log::warn!("mt: empty translation for {part:?}, keeping original");
                    translated.push((*part).to_string());
                }
                Err(e) => return Err(e),
            }
        }
    }
    Ok(join_translated(&chunks, &translated))
}

/// Внутренность роутера голосов: сами голоса и загрузчик.
struct VoiceStore<T, F> {
    voices: HashMap<String, T>,
    loader: F,
}

/// Выбор голоса по языку; голоса грузятся по первому использованию.
///
/// `Tts::synthesize` принимает `&self`, поэтому хранилище — `RefCell`: этот
/// роутер живёт только в одном фоновом потоке и нигде не шарится.
pub struct TtsRouter<T: Tts, F: FnMut(&str) -> Result<T>> {
    inner: RefCell<VoiceStore<T, F>>,
}

impl<T: Tts, F: FnMut(&str) -> Result<T>> TtsRouter<T, F> {
    /// Создать роутер; `loader` знает пути к файлам голоса.
    pub fn new(loader: F) -> Self {
        Self {
            inner: RefCell::new(VoiceStore {
                voices: HashMap::new(),
                loader,
            }),
        }
    }
}

impl<T: Tts, F: FnMut(&str) -> Result<T> + Send> Tts for TtsRouter<T, F> {
    fn synthesize(&self, text: &str, lang: &str, out: &Path) -> Result<()> {
        let mut store = self.inner.borrow_mut();
        if !store.voices.contains_key(lang) {
            let voice = (store.loader)(lang)?;
            store.voices.insert(lang.to_string(), voice);
        }
        store
            .voices
            .get(lang)
            .expect("voice was just inserted")
            .synthesize(text, lang, out)
    }
}

/// Конвейер с конкретными движками.
pub struct Pipeline<S: Stt, M: Mt, T: Tts> {
    stt: S,
    mt: M,
    tts: T,
}

impl<S: Stt, M: Mt, T: Tts> Pipeline<S, M, T> {
    /// Собрать конвейер.
    pub fn new(stt: S, mt: M, tts: T) -> Self {
        Self { stt, mt, tts }
    }

    /// Доступ к TTS (озвучка готового текста по иконке).
    pub fn tts(&self) -> &T {
        &self.tts
    }

    /// Перевод готового текста, без распознавания речи и истории чата.
    /// Используется отдельным режимом текстового перевода.
    pub fn translate_text(&mut self, text: &str, from: &str, to: &str) -> Result<String> {
        if from == to {
            return Ok(text.trim().to_string());
        }
        let out = translate_chunked(&mut self.mt, text.trim(), from, to)?;
        let out = out.trim().to_string();
        if out.is_empty() {
            return Err(Error::Mt("empty translation".to_string()));
        }
        Ok(out)
    }

    /// Распознать и перевести запись.
    ///
    /// `speaker_lang` — язык речи, `target_lang` — язык собеседника.
    /// `on_stage` вызывается перед каждым этапом — UI обновляет подпись и
    /// держит спиннер в обоих чатах до `Ready`.
    pub fn translate(
        &mut self,
        wav: &Path,
        speaker_lang: &str,
        target_lang: &str,
        on_stage: &mut dyn FnMut(Stage),
    ) -> Result<Phrase> {
        if !wav.exists() {
            return Err(Error::Stt(format!("no such file: {}", wav.display())));
        }

        on_stage(Stage::Transcribing);
        let original = self.stt.transcribe(wav, speaker_lang)?;
        let original = original.trim().to_string();
        if original.is_empty() {
            return Err(Error::NoSpeech);
        }

        on_stage(Stage::Translating);
        let translated = translate_chunked(&mut self.mt, &original, speaker_lang, target_lang)?;
        let translated = translated.trim().to_string();
        if translated.is_empty() {
            return Err(Error::Mt("empty translation".to_string()));
        }

        on_stage(Stage::Ready);
        Ok(Phrase {
            speaker_lang: speaker_lang.to_string(),
            target_lang: target_lang.to_string(),
            original_text: original,
            translated_text: translated,
        })
    }

    /// Озвучить готовый перевод в файл `out` (повторное прослушивание).
    pub fn speak(
        &self,
        text: &str,
        lang: &str,
        out: &Path,
        on_stage: &mut dyn FnMut(Stage),
    ) -> Result<()> {
        let text = text.trim();
        if text.is_empty() {
            return Err(Error::Tts("nothing to speak".to_string()));
        }
        on_stage(Stage::Synthesizing);
        self.tts.synthesize(text, lang, out)?;
        on_stage(Stage::Ready);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::fake::{FakeMt, FakeStt, FakeTts};
    use crate::engine::Mt;
    use std::sync::{Arc, Mutex};

    /// Модель, которая «не смогла» перевести один конкретный кусок.
    struct EmptyFor<'a>(&'a str);

    impl Mt for EmptyFor<'_> {
        fn translate(&mut self, text: &str, _from: &str, _to: &str) -> Result<String> {
            if text == self.0 {
                Ok(String::new())
            } else {
                Ok(format!("<{text}>"))
            }
        }
    }

    fn touch(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join("translator-core-tests");
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join(name);
        std::fs::write(&p, b"RIFF").unwrap();
        p
    }

    #[test]
    fn translates_ru_to_fr_and_keeps_original() {
        let stages = Arc::new(Mutex::new(Vec::new()));
        let log = stages.clone();
        let mut pipe = Pipeline::new(
            FakeStt::hearing("Привет, как дела?"),
            FakeMt::from_pairs(&[
                ("Привет,", "Salut,"),
                ("как", "comment"),
                ("дела?", "ça va?"),
            ]),
            FakeTts::default(),
        );
        let phrase = pipe
            .translate(&touch("a.wav"), "ru", "fr", &mut |s| {
                log.lock().unwrap().push(s)
            })
            .unwrap();
        assert_eq!(phrase.speaker_lang, "ru");
        assert_eq!(phrase.target_lang, "fr");
        assert_eq!(phrase.original_text, "Привет, как дела?");
        assert_eq!(phrase.translated_text, "Salut, comment ça va?");
        assert_eq!(
            *stages.lock().unwrap(),
            vec![Stage::Transcribing, Stage::Translating, Stage::Ready]
        );
    }

    #[test]
    fn stt_gets_the_source_language() {
        let stt = FakeStt::hearing("тест");
        let calls = stt.calls.clone();
        let mut pipe = Pipeline::new(stt, FakeMt::from_pairs(&[]), FakeTts::default());
        pipe.translate(&touch("b.wav"), "fr", "ru", &mut |_| {})
            .unwrap();
        assert_eq!(&*calls.lock().unwrap(), &["fr".to_string()]);
    }

    #[test]
    fn silence_is_no_speech() {
        let mut pipe = Pipeline::new(
            FakeStt::silent(),
            FakeMt::from_pairs(&[]),
            FakeTts::default(),
        );
        let err = pipe
            .translate(&touch("c.wav"), "ru", "fr", &mut |_| {})
            .unwrap_err();
        assert!(matches!(err, Error::NoSpeech));
    }

    #[test]
    fn missing_wav_is_an_error() {
        let mut pipe = Pipeline::new(
            FakeStt::hearing("x"),
            FakeMt::from_pairs(&[]),
            FakeTts::default(),
        );
        let err = pipe
            .translate(Path::new("/nonexistent/nope.wav"), "ru", "fr", &mut |_| {})
            .unwrap_err();
        assert!(matches!(err, Error::Stt(_)));
    }

    #[test]
    fn speaks_the_translation_in_the_target_language() {
        let tts = FakeTts::default();
        let last = tts.last_text.clone();
        let last_lang = tts.last_lang.clone();
        let mt = FakeMt::from_pairs(&[("привет", "salut")]);
        let mut pipe = Pipeline::new(FakeStt::hearing("привет"), mt, tts);
        let phrase = pipe
            .translate(&touch("d.wav"), "ru", "fr", &mut |_| {})
            .unwrap();
        let out = std::env::temp_dir().join("translator-core-tests/d.wav.out");
        pipe.speak(&phrase.translated_text, "fr", &out, &mut |_| {})
            .unwrap();
        assert_eq!(last.lock().unwrap().as_deref(), Some("salut"));
        assert_eq!(last_lang.lock().unwrap().as_deref(), Some("fr"));
        assert_eq!(std::fs::read_to_string(&out).unwrap(), "salut");
    }

    #[test]
    fn translate_text_translates_all_sentences() {
        let mt = FakeMt::from_pairs(&[
            ("Hello.", "Hallo."),
            ("How", "Wie"),
            ("are", "bist"),
            ("you?", "du?"),
        ]);
        let mut pipe = Pipeline::new(FakeStt::default(), mt, FakeTts::default());
        let out = pipe
            .translate_text("Hello. How are you?", "en", "de")
            .unwrap();
        assert_eq!(out, "Hallo. Wie bist du?");
    }

    #[test]
    fn translate_text_keeps_paragraph_break() {
        let mt = FakeMt::from_pairs(&[("One.", "Eins."), ("Two?", "Zwei?")]);
        let mut pipe = Pipeline::new(FakeStt::default(), mt, FakeTts::default());
        let out = pipe.translate_text("One.\n\nTwo?", "en", "de").unwrap();
        assert_eq!(out, "Eins.\n\nZwei?");
    }

    #[test]
    fn empty_model_output_does_not_fail_whole_text() {
        let mut pipe = Pipeline::new(FakeStt::default(), EmptyFor("Two?"), FakeTts::default());
        let out = pipe.translate_text("One. Two?", "en", "de").unwrap();
        assert_eq!(out, "<One.> Two?");
    }

    #[test]
    fn punctuation_only_chunks_are_not_sent_to_mt() {
        let mut mt = FakeMt::default();
        let calls = mt.calls.clone();
        let out = translate_chunked(&mut mt, "Hi. ?! Bye?", "en", "de").unwrap();
        assert_eq!(
            &*calls.lock().unwrap(),
            &["Hi.".to_string(), "Bye?".to_string()]
        );
        assert_eq!(out, "?Hi. ?! ?Bye?");
    }

    #[test]
    fn router_translates_every_sentence_through_pivot() {
        let mut router = MtRouter::new(|_, _| {
            Ok(FakeMt::from_pairs(&[
                ("Привет.", "Hi."),
                ("Как", "How"),
                ("дела?", "are you?"),
                ("Hi.", "Salut."),
                ("How", "Comment"),
                ("are", "ça"),
                ("you?", "va?"),
            ]))
        });
        let out = router.translate("Привет. Как дела?", "ru", "fr").unwrap();
        assert_eq!(out, "Salut. Comment ça va?");
    }

    #[test]
    fn router_uses_catalog_route() {
        let dirs: Arc<Mutex<Vec<(String, String)>>> = Arc::new(Mutex::new(Vec::new()));
        let seen = dirs.clone();
        let mut router = MtRouter::new(move |from, to| {
            seen.lock()
                .unwrap()
                .push((from.to_string(), to.to_string()));
            Ok(FakeMt::from_pairs(&[("привет", "hi"), ("hi", "salut")]))
        });
        let text = router.translate("привет", "ru", "fr").unwrap();
        assert_eq!(text, "salut");
        assert_eq!(
            &*dirs.lock().unwrap(),
            &[
                ("ru".to_string(), "en".to_string()),
                ("en".to_string(), "fr".to_string()),
            ]
        );
        assert!(router.has_route("ru", "en"));
        assert!(router.has_route("en", "fr"));
        assert!(router.translate("x", "xx", "yy").is_err());
    }
}
