//! Фоновый поток перевода.
//!
//! Движки грузятся один раз и живут в этом потоке: загрузка OPUS-MT — это
//! mmap весов + сборка токенизаторов, повторять её на каждую фразу незачем.
//! Направления перевода и голоса выбираются по языкам из настроек, а не
//! фиксированной парой. UI общается только через [`Job`] и [`WorkerEvent`].

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::mpsc::{self, Sender};

use translator_core::catalog::{self, ModelFile};
use translator_core::engine::marian::MarianMt;
use translator_core::engine::piper::Piper;
use translator_core::engine::whisper::WhisperCli;
use translator_core::engine::{Mt, Tts};
use translator_core::{Error, Phrase, Pipeline, Result, Stage};

use crate::settings::{self, Settings};

/// Задание для фонового потока.
pub enum Job {
    /// Распознать и перевести запись. `id` — id сообщения в истории.
    Translate {
        wav: PathBuf,
        id: u64,
        speaker_lang: String,
        target_lang: String,
    },
    /// Перевести введённый текст без микрофона и без записи в историю.
    TranslateText {
        id: u64,
        text: String,
        from: String,
        to: String,
    },
    /// Озвучить готовый текст по кнопке на сообщении.
    Speak {
        id: u64,
        text: String,
        lang: String,
    },
    /// Скачать недостающие файлы для выбранной пары языков (первый запуск).
    DownloadModels { models: Vec<&'static ModelFile> },
}

/// Событие из фонового потока в UI.
pub enum WorkerEvent {
    /// Начался этап конвейера.
    Stage(Stage),
    /// Фраза переведена: обновляем сообщение с этим id.
    Translated { id: u64, phrase: Phrase },
    /// Текстовый перевод готов (id — номер запроса, чтобы отбросить старый).
    TextTranslated { id: u64, text: String },
    /// Озвучка готова.
    Spoken { id: u64, path: PathBuf },
    /// Прогресс первого запуска: что качаем, сколько уже и сколько всего.
    ModelProgress {
        label: String,
        done: u64,
        total: u64,
    },
    /// Все нужные файлы на месте.
    ModelsReady,
    /// Ошибка этапа; `id` — сообщение, которое надо пометить как failed.
    Failed { id: Option<u64>, error: String },
}

/// Ручка к фоновому потоку.
pub struct Worker {
    tx: Sender<Job>,
}

impl Worker {
    /// Запустить поток; события приходят в `events`.
    pub fn spawn(settings: Settings, events: Sender<WorkerEvent>) -> Self {
        let (tx, rx) = mpsc::channel::<Job>();
        std::thread::Builder::new()
            .name("translate-worker".into())
            .spawn(move || run(settings, rx, events))
            .expect("spawn translate-worker");
        Self { tx }
    }

    /// Отправить задание (поток мог умереть — тогда просто логируем).
    pub fn send(&self, job: Job) {
        if self.tx.send(job).is_err() {
            log::warn!("worker thread is gone");
        }
    }
}

/// Переводчик с ленивой загрузкой модели для любого направления каталога.
struct AppMt {
    settings: Settings,
    models: HashMap<(String, String), MarianMt>,
}

impl AppMt {
    fn new(settings: Settings) -> Self {
        Self {
            settings,
            models: HashMap::new(),
        }
    }

    fn load(&self, from: &str, to: &str) -> Result<MarianMt> {
        let dir = self
            .settings
            .mt_dir(from, to)
            .map_err(Error::Mt)?;
        MarianMt::load(dir)
    }
}

impl Mt for AppMt {
    fn translate(&mut self, text: &str, from: &str, to: &str) -> Result<String> {
        if from == to {
            return Ok(text.to_string());
        }
        let route = catalog::translation_route(from, to);
        if route.is_empty() {
            return Err(Error::Mt(format!("no route {from} → {to}")));
        }
        let mut text = text.to_string();
        for (a, b) in route {
            let key = (a.to_string(), b.to_string());
            if !self.models.contains_key(&key) {
                let model = self.load(a, b)?;
                self.models.insert(key.clone(), model);
            }
            let model = self.models.get_mut(&key).expect("model was just loaded");
            let chunks = translator_core::text::split_for_translation(&text);
            let mut translated = Vec::new();
            for chunk in &chunks {
                if let translator_core::text::Chunk::Text(t) = chunk {
                    translated.push(model.translate(t, a, b)?);
                }
            }
            text = translator_core::text::join_translated(&chunks, &translated);
        }
        Ok(text)
    }
}

/// Голоса piper с ленивой загрузкой по языку (любая сторона пары).
struct AppTts {
    settings: Settings,
    voices: RefCell<HashMap<String, Piper>>,
}

impl AppTts {
    fn new(settings: Settings) -> Self {
        Self {
            settings,
            voices: RefCell::new(HashMap::new()),
        }
    }

    fn load(&self, lang: &str) -> Result<Piper> {
        let (home, onnx, json) = self
            .settings
            .tts_paths(lang)
            .map_err(Error::Tts)?;
        Ok(Piper::new(home, onnx, json))
    }
}

impl Tts for AppTts {
    fn synthesize(&self, text: &str, lang: &str, out: &std::path::Path) -> Result<()> {
        if !self.voices.borrow().contains_key(lang) {
            let voice = self.load(lang)?;
            self.voices
                .borrow_mut()
                .insert(lang.to_string(), voice);
        }
        self.voices
            .borrow()
            .get(lang)
            .expect("voice was just loaded")
            .synthesize(text, lang, out)
    }
}

type PipelineEngine = Pipeline<WhisperCli, AppMt, AppTts>;

/// Тело фонового потока: ленивая инициализация движков и обработка заданий.
fn run(settings: Settings, rx: mpsc::Receiver<Job>, events: Sender<WorkerEvent>) {
    let mut pipeline: Option<PipelineEngine> = None;

    while let Ok(job) = rx.recv() {
        // Скачивание не требует движков — и без файлов движки не собрать.
        if let Job::DownloadModels { models } = job {
            let pending = crate::models::pending(&models);
            if pending.is_empty() {
                let _ = events.send(WorkerEvent::ModelsReady);
                continue;
            }
            let mut last = 0u64;
            let result = crate::models::download_all(&pending, |item, done, total| {
                // Не спамим UI: событие на каждые ~1% (и на финальные 100%).
                if done != total && done.saturating_sub(last) < (total / 100).max(1) {
                    return;
                }
                last = done;
                let _ = events.send(WorkerEvent::ModelProgress {
                    label: item.label(),
                    done,
                    total,
                });
            });
            match result {
                Ok(()) => {
                    log::info!("worker: нужные файлы скачаны");
                    let _ = events.send(WorkerEvent::ModelsReady);
                }
                Err(e) => {
                    log::error!("worker: download failed: {e}");
                    let _ = events.send(WorkerEvent::Failed { id: None, error: e });
                }
            }
            continue;
        }

        // Первое задание — самое дорогое: грузим движки для текущей пары.
        if pipeline.is_none() {
            let missing = settings.missing();
            if !missing.is_empty() {
                let msg = format!("missing files: {}", missing.join(", "));
                log::error!("{msg}");
                let _ = events.send(WorkerEvent::Failed { id: None, error: msg });
                continue;
            }
            let _ = events.send(WorkerEvent::Stage(Stage::Idle));
            match build_pipeline(&settings) {
                Ok(p) => {
                    log::info!("worker: engines ready");
                    pipeline = Some(p);
                }
                Err(e) => {
                    log::error!("worker: {e}");
                    let _ = events.send(WorkerEvent::Failed {
                        id: None,
                        error: e.to_string(),
                    });
                    continue;
                }
            }
        }
        let Some(pipe) = pipeline.as_mut() else {
            continue;
        };

        match job {
            Job::Translate {
                wav,
                id,
                speaker_lang,
                target_lang,
            } => {
                let mut on_stage = |s: Stage| {
                    let _ = events.send(WorkerEvent::Stage(s));
                };
                match pipe.translate(&wav, &speaker_lang, &target_lang, &mut on_stage) {
                    Ok(phrase) => {
                        log::info!(
                            "worker: {} {} → {} {}",
                            speaker_lang,
                            phrase.original_text,
                            target_lang,
                            phrase.translated_text
                        );
                        let _ = events.send(WorkerEvent::Translated { id, phrase });
                    }
                    Err(e) => {
                        log::warn!("worker: translate failed: {e}");
                        let _ = events.send(WorkerEvent::Failed {
                            id: Some(id),
                            error: e.to_string(),
                        });
                    }
                }
            }
            Job::TranslateText { id, text, from, to } => {
                let mut on_stage = |s: Stage| {
                    let _ = events.send(WorkerEvent::Stage(s));
                };
                on_stage(Stage::Translating);
                match pipe.translate_text(&text, &from, &to) {
                    Ok(translated) => {
                        let _ = events.send(WorkerEvent::TextTranslated {
                            id,
                            text: translated,
                        });
                    }
                    Err(e) => {
                        log::warn!("worker: text translation failed: {e}");
                        let _ = events.send(WorkerEvent::Failed {
                            id: None,
                            error: e.to_string(),
                        });
                    }
                }
            }
            Job::Speak { id, text, lang } => {
                let mut on_stage = |s: Stage| {
                    let _ = events.send(WorkerEvent::Stage(s));
                };
                match speak_to_file(pipe, &text, &lang, &mut on_stage) {
                    Ok(path) => {
                        let _ = events.send(WorkerEvent::Spoken { id, path });
                    }
                    Err(e) => {
                        log::warn!("worker: tts failed: {e}");
                        let _ = events.send(WorkerEvent::Failed {
                            id: None,
                            error: e.to_string(),
                        });
                    }
                }
            }
            // Обрабатывается выше, до инициализации движков.
            Job::DownloadModels { .. } => {
                log::warn!("worker: DownloadModels дошёл до движков — это баг ветвления");
            }
        }
    }
    log::info!("worker: channel closed, exiting");
}

/// Собрать конвейер для текущей пары языков.
fn build_pipeline(settings: &Settings) -> Result<PipelineEngine> {
    let mut stt = WhisperCli::new(settings.whisper_bin(), settings.stt_file());
    if settings.threads > 0 {
        stt = stt.with_threads(settings.threads);
    }
    Ok(Pipeline::new(
        stt,
        AppMt::new(settings.clone()),
        AppTts::new(settings.clone()),
    ))
}

/// Озвучить текст в кэш и вернуть путь к WAV.
fn speak_to_file(
    pipe: &PipelineEngine,
    text: &str,
    lang: &str,
    on_stage: &mut dyn FnMut(Stage),
) -> Result<PathBuf> {
    let text = text.trim();
    if text.is_empty() {
        return Err(Error::Tts("nothing to speak".to_string()));
    }
    let dir = settings::cache_dir();
    settings::ensure_dir(&dir).map_err(|e| Error::Tts(e.to_string()))?;
    let out = dir.join(format!("speech-{lang}-{}.wav", std::process::id()));
    pipe.speak(text, lang, &out, on_stage)?;
    Ok(out)
}
