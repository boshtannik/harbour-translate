//! Rust ↔ QML мост приложения.
//!
//! QML ничего не знает про движки и модели: он показывает списки языков,
//! две кнопки записи, два чата и историю. На Rust приходят языки и id
//! сообщений; вся работа с файлами и конвейером — в [`Worker`](crate::worker).

use std::sync::mpsc::{self, Receiver};

use qmetaobject::*;
use translator_core::catalog;
use translator_core::{ChatHistory, ChatMessage, MessageState, Phrase};

use crate::audio::Recorder;
use crate::settings::{self, Settings};
use crate::worker::{Job, Worker, WorkerEvent};

const STATUS_IDLE: &str = "idle";
const STATUS_RECORDING: &str = "recording";
const STATUS_PROCESSING: &str = "processing";
const STATUS_ERROR: &str = "error";

/// Озвучка, которую надо повторить после автозагрузки голоса.
enum PendingSpeech {
    Message { id: u64, text: String, lang: String },
    Text { text: String, lang: String },
}

/// Мост в QML.
#[derive(QObject)]
pub struct AppBridge {
    base: qt_base_class!(trait QObject),

    /// `idle` | `recording` | `processing` | `error`.
    status: qt_property!(QString; NOTIFY status_changed),
    status_changed: qt_signal!(),

    /// Подпись этапа: `transcribing`, `translating`, `speaking`, …
    stage: qt_property!(QString; NOTIFY stage_changed),
    stage_changed: qt_signal!(),

    /// Язык первой кнопки (код).
    lang_a: qt_property!(QString; NOTIFY languages_changed),
    /// Язык второй кнопки (код).
    lang_b: qt_property!(QString; NOTIFY languages_changed),
    /// Список языков: `[{"code":"ru","name":"Русский"}, …]`.
    languages: qt_property!(QString; CONST),
    languages_changed: qt_signal!(),

    /// Версия сборки: `1.0.1-4` в RPM, версия Cargo — вне RPM.
    version: qt_property!(QString; CONST),

    /// Сообщения активной сессии (JSON [`ChatMessage`]).
    messages: qt_property!(QString; NOTIFY messages_changed),
    messages_changed: qt_signal!(),

    /// Список сохранённых диалогов (JSON `SessionSummary`).
    history: qt_property!(QString; NOTIFY history_changed),
    history_changed: qt_signal!(),

    /// Ошибка последней операции (пусто — всё хорошо).
    error: qt_property!(QString; NOTIFY error_changed),
    error_changed: qt_signal!(),

    /// WAV с озвучкой; QML играет его через MediaPlayer.
    tts_file: qt_property!(QString; NOTIFY tts_file_changed),
    tts_file_changed: qt_signal!(),

    /// Идёт синтез речи (иконка на сообщении показывает спиннер).
    tts_busy: qt_property!(bool; NOTIFY tts_busy_changed),
    tts_busy_changed: qt_signal!(),

    /// Id сообщения, которое озвучивается (строкой — проще для QML).
    speaking_id: qt_property!(QString; NOTIFY speaking_id_changed),
    speaking_id_changed: qt_signal!(),

    /// Результат отдельного текстового перевода (не попадает в историю).
    text_result: qt_property!(QString; NOTIFY text_result_changed),
    text_result_changed: qt_signal!(),
    /// Идёт перевод введённого текста.
    text_busy: qt_property!(bool; NOTIFY text_busy_changed),
    text_busy_changed: qt_signal!(),

    /// Нужно ли выбрать языки (первый запуск).
    needs_languages: qt_property!(bool; NOTIFY needs_languages_changed),
    needs_languages_changed: qt_signal!(),

    /// Нужна ли подготовка при первом запуске (без слова «модель» в UI).
    needs_setup: qt_property!(bool; NOTIFY needs_setup_changed),
    needs_setup_changed: qt_signal!(),

    /// Технический список отсутствующих файлов — только для логов.
    missing_files: qt_property!(QString; NOTIFY missing_files_changed),
    missing_files_changed: qt_signal!(),

    /// Идёт подготовка (скачивание нужных файлов).
    dl_busy: qt_property!(bool; NOTIFY dl_busy_changed),
    dl_busy_changed: qt_signal!(),

    /// Общий прогресс подготовки: «2/4 · 42% (204/488 МБ)».
    dl_label: qt_property!(QString; NOTIFY dl_label_changed),
    dl_label_changed: qt_signal!(),

    /// Прогресс подготовки 0..100 (для полосы прогресса).
    dl_percent: qt_property!(u32; NOTIFY dl_percent_changed),
    dl_percent_changed: qt_signal!(),

    /// Настройки (только языки и число потоков).
    settings: Settings,
    /// Все диалоги: активный + сохранённые.
    chat: ChatHistory,
    /// Микрофон.
    recorder: Recorder,
    /// Язык говорящего в текущей записи.
    recording_lang: String,
    /// Счётчик запросов текстового перевода (для старых результатов).
    text_request_id: u64,
    /// Озвучка, ожидающая догрузки голоса: после `ModelsReady` повторим её.
    pending_speech: Option<PendingSpeech>,
    /// Фоновый поток (создаётся при первом использовании).
    worker: Option<Worker>,
    /// Канал событий от фонового потока.
    rx: Option<Receiver<WorkerEvent>>,

    // Методы QML; тела — в `impl AppBridge` ниже (out-of-line форма).
    ping: qt_method!(fn(&self) -> QString),
    set_languages: qt_method!(fn(&mut self, a: QString, b: QString)),
    /// Новый диалог с выбранной парой (даже если пара не изменилась).
    new_chat_with_languages: qt_method!(fn(&mut self, a: QString, b: QString)),
    ptt_start: qt_method!(fn(&mut self, lang: QString)),
    ptt_stop: qt_method!(fn(&mut self, lang: QString)),
    speak: qt_method!(fn(&mut self, id: QString, lang: QString)),
    /// Перевести набранный текст (режим текстового перевода).
    translate_text: qt_method!(fn(&mut self, text: QString, from: QString, to: QString)),
    /// Очистить результат текстового перевода и ошибку (кнопка «×»).
    clear_text: qt_method!(fn(&mut self)),
    /// Озвучить результат текстового перевода.
    speak_text: qt_method!(fn(&mut self, text: QString, lang: QString)),
    cancel: qt_method!(fn(&mut self)),
    new_chat: qt_method!(fn(&mut self)),
    /// Пометка/название диалога из History.
    rename_session: qt_method!(fn(&mut self, id: QString, title: QString)),
    /// Удалить диалог из History.
    delete_session: qt_method!(fn(&mut self, id: QString)),
    /// Удалить несколько диалогов одной операцией (отложенное удаление из History).
    delete_sessions: qt_method!(fn(&mut self, ids: QString)),
    clear: qt_method!(fn(&mut self)),
    /// Удалить всю историю, оставив один пустой диалог.
    clear_history: qt_method!(fn(&mut self)),
    history_messages: qt_method!(fn(&self, id: QString) -> QString),
    /// Скачанные наборы (JSON): что можно удалить и сколько места они занимают.
    model_sets: qt_method!(fn(&self) -> QString),
    /// Все доступные модели распознавания речи и состояние каждой.
    stt_options: qt_method!(fn(&self) -> QString),
    /// Выбрать модель распознавания речи.
    set_stt_model: qt_method!(fn(&mut self, id: QString) -> bool),
    /// Удалить свой набор моделей (общие наборы только читаются).
    delete_model: qt_method!(fn(&mut self, id: QString)),
    /// Чего не хватает текущей паре (JSON, сгруппировано по наборам).
    missing_components: qt_method!(fn(&self) -> QString),
    /// Чего не хватает для текстового перевода выбранной пары (только MT).
    missing_components_text: qt_method!(fn(&self, from: QString, to: QString) -> QString),
    /// Скачать только компоненты текстового перевода выбранной пары.
    download_models_text: qt_method!(fn(&mut self, from: QString, to: QString)),
    /// Поиск по истории (название, языки, текст сообщений).
    search_history: qt_method!(fn(&self, query: QString) -> QString),
    missing_models: qt_method!(fn(&mut self) -> QString),
    missing_size: qt_method!(fn(&self) -> QString),
    download_models: qt_method!(fn(&mut self)),
    poll: qt_method!(fn(&mut self)),
}

impl Default for AppBridge {
    fn default() -> Self {
        let settings = Settings::load();
        let chat = ChatHistory::load(
            &settings::history_file(),
            &settings.lang_a,
            &settings.lang_b,
        );
        let missing = settings.missing();
        let mut bridge = AppBridge {
            base: Default::default(),
            status: QString::from(STATUS_IDLE),
            status_changed: Default::default(),
            stage: QString::from("idle"),
            stage_changed: Default::default(),
            lang_a: QString::from(settings.lang_a.clone()),
            lang_b: QString::from(settings.lang_b.clone()),
            languages: QString::from(languages_json()),
            languages_changed: Default::default(),
            version: QString::from(build_version().as_str()),
            messages: QString::default(),
            messages_changed: Default::default(),
            history: QString::default(),
            history_changed: Default::default(),
            error: QString::default(),
            error_changed: Default::default(),
            tts_file: QString::default(),
            tts_file_changed: Default::default(),
            tts_busy: false,
            tts_busy_changed: Default::default(),
            speaking_id: QString::default(),
            speaking_id_changed: Default::default(),
            text_result: QString::default(),
            text_result_changed: Default::default(),
            text_busy: false,
            text_busy_changed: Default::default(),
            needs_languages: settings::is_first_run(),
            needs_languages_changed: Default::default(),
            needs_setup: !missing.is_empty(),
            needs_setup_changed: Default::default(),
            missing_files: QString::from(missing.join("\n")),
            missing_files_changed: Default::default(),
            dl_busy: false,
            dl_busy_changed: Default::default(),
            dl_label: QString::default(),
            dl_label_changed: Default::default(),
            dl_percent: 0,
            dl_percent_changed: Default::default(),
            settings,
            chat,
            recorder: Recorder::default(),
            recording_lang: String::new(),
            text_request_id: 0,
            pending_speech: None,
            worker: None,
            rx: None,
            ping: Default::default(),
            set_languages: Default::default(),
            new_chat_with_languages: Default::default(),
            ptt_start: Default::default(),
            ptt_stop: Default::default(),
            speak: Default::default(),
            translate_text: Default::default(),
            clear_text: Default::default(),
            speak_text: Default::default(),
            cancel: Default::default(),
            new_chat: Default::default(),
            rename_session: Default::default(),
            delete_session: Default::default(),
            delete_sessions: Default::default(),
            clear: Default::default(),
            clear_history: Default::default(),
            history_messages: Default::default(),
            model_sets: Default::default(),
            stt_options: Default::default(),
            set_stt_model: Default::default(),
            delete_model: Default::default(),
            missing_components: Default::default(),
            missing_components_text: Default::default(),
            download_models_text: Default::default(),
            search_history: Default::default(),
            missing_models: Default::default(),
            missing_size: Default::default(),
            download_models: Default::default(),
            poll: Default::default(),
        };
        // QML читает `messages`/`history` сразу при открытии страницы; без этого
        // первые строки были бы пустыми и JSON.parse в HistoryPage падал.
        bridge.publish();
        bridge
    }
}

impl AppBridge {
    // === Методы, доступные из QML ==========================================

    fn ping(&self) -> QString {
        QString::from("pong")
    }

    /// Сменить пару языков (создаёт новую сессию; старые остаются в History).
    fn set_languages(&mut self, a: QString, b: QString) {
        self.apply_languages(&a.to_string(), &b.to_string(), false);
    }

    /// Новый чат с выбранной парой. В отличие от смены языков, всегда создаёт
    /// новую сессию — в том числе когда пользователь оставил ту же пару.
    fn new_chat_with_languages(&mut self, a: QString, b: QString) {
        self.apply_languages(&a.to_string(), &b.to_string(), true);
    }

    fn apply_languages(&mut self, a: &str, b: &str, force_new: bool) {
        let a = a.to_ascii_lowercase();
        let b = b.to_ascii_lowercase();
        // На первом запуске пара уже предзаполнена под язык системы; если не
        // записать settings.json, `needs_languages` останется true и обе кнопки
        // записи будут заблокированы. Поэтому при первом запуске сохраняем
        // даже выбранную по умолчанию пару.
        let first_run = self.needs_languages;
        if !force_new && !first_run && a == self.settings.lang_a && b == self.settings.lang_b {
            return;
        }
        if let Err(e) = self.settings.set_languages(&a, &b) {
            self.set_error(&e);
            self.set_status(STATUS_ERROR);
            return;
        }
        self.chat.start_session(&a, &b);
        let _ = self.chat.save(&settings::history_file());
        self.reset_worker();
        self.recording_lang.clear();
        self.set_lang(&a, &b);
        if self.needs_languages {
            self.needs_languages = false;
            self.needs_languages_changed();
        }
        self.set_error("");
        self.publish();
        let _ = self.missing_models();
        log::info!(
            "bridge: languages {a} ↔ {b}{}",
            if force_new { " (new chat)" } else { "" }
        );
    }

    /// Начать запись с кнопки языка `lang`.
    fn ptt_start(&mut self, lang: QString) {
        let lang = lang.to_string().to_ascii_lowercase();
        if !self.is_pair_lang(&lang) {
            self.set_error("unknown language");
            return;
        }
        if self.recorder.is_recording() {
            return;
        }
        self.set_error("");
        self.recording_lang = lang.clone();
        match self.recorder.start(settings::cache_dir().join("rec.raw")) {
            Ok(()) => {
                self.set_status(STATUS_RECORDING);
                self.set_stage("recording");
                log::info!("bridge: ptt_start {lang}");
            }
            Err(e) => {
                log::warn!("bridge: ptt_start: {e}");
                self.set_error(&e);
                self.set_status(STATUS_ERROR);
            }
        }
    }

    /// Отпустили кнопку — сохранить запись и запустить конвейер.
    fn ptt_stop(&mut self, lang: QString) {
        if !self.recorder.is_recording() {
            return;
        }
        let speaker = lang.to_string().to_ascii_lowercase();
        if speaker != self.recording_lang {
            // Кнопку отпустили не ту, с которой начали, — считаем отменой.
            self.recorder.cancel();
            self.recording_lang.clear();
            self.set_status(STATUS_IDLE);
            self.set_stage("idle");
            return;
        }
        let wav = settings::cache_dir().join("rec.wav");
        let path = match self.recorder.stop(&wav) {
            Ok(path) => path,
            Err(e) => {
                log::warn!("bridge: ptt_stop: {e}");
                self.set_error(&e);
                self.set_status(STATUS_ERROR);
                return;
            }
        };
        self.recording_lang.clear();

        let target = self.other_lang(&speaker).to_string();
        let id = self.chat.next_message_id();
        let message = ChatMessage::new(id, &speaker, &target, now_secs());
        if let Some(session) = self.chat.active_mut() {
            session.messages.push(message);
        }
        let _ = self.chat.save(&settings::history_file());
        self.publish();

        if let Err(e) = self.ensure_worker() {
            self.set_error(&e);
            self.set_status(STATUS_ERROR);
            return;
        }
        if let Some(worker) = self.worker.as_ref() {
            worker.send(Job::Translate {
                wav: path,
                id,
                speaker_lang: speaker,
                target_lang: target,
            });
        }
        self.set_status(STATUS_PROCESSING);
        log::info!("bridge: ptt_stop → translate #{id}");
    }

    /// Иконка динамика на сообщении.
    fn speak(&mut self, id: QString, lang: QString) {
        let lang = lang.to_string().to_ascii_lowercase();
        if !self.is_pair_lang(&lang) {
            return;
        }
        let id_num = match id.to_string().parse::<u64>() {
            Ok(n) => n,
            Err(_) => return,
        };
        let text = self
            .chat
            .message(id_num)
            .map(|m| m.text_for(&lang).to_string())
            .unwrap_or_default();
        if text.trim().is_empty() {
            return;
        }
        let pending = PendingSpeech::Message {
            id: id_num,
            text: text.clone(),
            lang: lang.clone(),
        };
        if !self.ensure_speech_models(&lang, pending) {
            return;
        }
        self.start_speak_message(id_num, text, lang);
    }

    /// Перевести набранный текст. Результат приходит событием TextTranslated
    /// и не записывается в историю чата.
    fn translate_text(&mut self, text: QString, from: QString, to: QString) {
        let text = text.to_string().trim().to_string();
        let from = from.to_string().to_ascii_lowercase();
        let to = to.to_string().to_ascii_lowercase();
        if text.is_empty() || from == to {
            return;
        }
        if let Err(e) = self.ensure_worker() {
            self.set_error(&e);
            return;
        }
        self.text_request_id += 1;
        self.text_result = QString::default();
        self.text_result_changed();
        self.text_busy = true;
        self.text_busy_changed();
        self.set_error("");
        if let Some(worker) = self.worker.as_ref() {
            worker.send(Job::TranslateText {
                id: self.text_request_id,
                text,
                from,
                to,
            });
        }
    }

    /// Сбросить результат/ошибку текстового перевода. Старый запрос больше
    /// не должен показываться, даже если worker ещё в работе.
    fn clear_text(&mut self) {
        self.text_request_id += 1;
        self.text_result = QString::default();
        self.text_result_changed();
        self.set_error("");
        if self.text_busy {
            self.text_busy = false;
            self.text_busy_changed();
            self.set_status(STATUS_IDLE);
        }
    }

    /// Озвучить результат текстового перевода (без сообщения в истории).
    fn speak_text(&mut self, text: QString, lang: QString) {
        let text = text.to_string();
        let lang = lang.to_string().to_ascii_lowercase();
        if text.trim().is_empty() || !catalog::is_supported_language(&lang) {
            return;
        }
        let pending = PendingSpeech::Text {
            text: text.clone(),
            lang: lang.clone(),
        };
        if !self.ensure_speech_models(&lang, pending) {
            return;
        }
        self.start_speak_text(text, lang);
    }

    /// Отменить запись/озвучку.
    fn cancel(&mut self) {
        self.recorder.cancel();
        self.recording_lang.clear();
        self.pending_speech = None;
        self.tts_busy = false;
        self.tts_busy_changed();
        self.speaking_id = QString::default();
        self.speaking_id_changed();
        self.set_status(STATUS_IDLE);
        self.set_stage("idle");
    }

    /// Новый диалог; старый остаётся в History.
    fn new_chat(&mut self) {
        self.chat
            .start_session(&self.settings.lang_a, &self.settings.lang_b);
        let _ = self.chat.save(&settings::history_file());
        self.set_error("");
        self.set_status(STATUS_IDLE);
        self.set_stage("idle");
        self.publish();
    }

    /// Переименовать диалог в History (пометка видна и в списке, и в чате).
    fn rename_session(&mut self, id: QString, title: QString) {
        let id = id.to_string();
        if !self.chat.rename_session(&id, &title.to_string()) {
            return;
        }
        let _ = self.chat.save(&settings::history_file());
        self.publish();
    }

    /// Удалить диалог из History. Активный заменяется последним оставшимся.
    fn delete_session(&mut self, id: QString) {
        let id = id.to_string();
        let lang_a = self.settings.lang_a.clone();
        let lang_b = self.settings.lang_b.clone();
        if !self.chat.delete_session(&id, &lang_a, &lang_b) {
            return;
        }
        let _ = self.chat.save(&settings::history_file());
        self.set_error("");
        self.publish();
    }

    /// Пакетное удаление: History вызывает его один раз по истечении remorse.
    /// Так список пересобирается один раз, и чужие таймеры не сбрасываются.
    fn delete_sessions(&mut self, ids: QString) {
        let ids: Vec<String> = serde_json::from_str(&ids.to_string()).unwrap_or_default();
        if ids.is_empty() {
            return;
        }
        let lang_a = self.settings.lang_a.clone();
        let lang_b = self.settings.lang_b.clone();
        let mut changed = false;
        for id in &ids {
            changed |= self.chat.delete_session(id, &lang_a, &lang_b);
        }
        if !changed {
            return;
        }
        let _ = self.chat.save(&settings::history_file());
        self.set_error("");
        self.publish();
    }

    /// Старое имя метода — алиас на `new_chat`.
    fn clear(&mut self) {
        self.new_chat();
    }

    /// Очистить всю историю. В отличие от `new_chat`, удаляет и старые
    /// диалоги; остаётся один пустой активный с текущей парой языков.
    fn clear_history(&mut self) {
        let lang_a = self.settings.lang_a.clone();
        let lang_b = self.settings.lang_b.clone();
        self.chat.clear_all(&lang_a, &lang_b);
        let _ = self.chat.save(&settings::history_file());
        self.set_error("");
        self.publish();
        log::info!("bridge: история очищена");
    }

    /// Скачанные наборы: тип, языки, размер и признак «наш/общий».
    fn model_sets(&self) -> QString {
        QString::from(model_sets_json(&self.settings))
    }

    /// Все доступные модели распознавания речи и их состояние.
    fn stt_options(&self) -> QString {
        QString::from(stt_options_json(&self.settings))
    }

    /// Выбрать модель распознавания речи. Если она ещё не скачана, экран
    /// подготовки сам предложит скачать её для текущей пары.
    fn set_stt_model(&mut self, id: QString) -> bool {
        let id = id.to_string();
        if catalog::stt_model(&id).is_none() {
            self.set_error("Unknown speech recognition model");
            return false;
        }
        if self.settings.stt_model == id {
            return true;
        }
        if let Err(e) = self.settings.set_stt_model(&id) {
            self.set_error(&e);
            return false;
        }
        self.reset_worker();
        self.recording_lang.clear();
        self.pending_speech = None;
        self.tts_busy = false;
        self.tts_busy_changed();
        self.speaking_id = QString::default();
        self.speaking_id_changed();
        self.text_busy = false;
        self.text_busy_changed();
        self.set_error("");
        self.set_status(STATUS_IDLE);
        self.set_stage("idle");
        let _ = self.missing_models();
        // Даже если needs_setup уже был true (меняли одну нескачанную модель
        // на другую), экраны подготовки должны перечитать список.
        self.needs_setup_changed();
        log::info!("bridge: stt_model → {id}");
        true
    }

    /// Недостающие компоненты текущей пары (для блока подготовки).
    fn missing_components(&self) -> QString {
        let models = self.settings.required_models();
        QString::from(pending_components_json(&models))
    }

    /// Недостающие компоненты только для текстового перевода пары.
    fn missing_components_text(&self, from: QString, to: QString) -> QString {
        let models = self
            .settings
            .required_text_models(&from.to_string(), &to.to_string());
        QString::from(pending_components_json(&models))
    }

    /// Скачать компоненты текстового перевода пары (без STT и голосов).
    fn download_models_text(&mut self, from: QString, to: QString) {
        let models = self
            .settings
            .required_text_models(&from.to_string(), &to.to_string());
        if models.is_empty() || crate::models::pending(&models).is_empty() {
            return;
        }
        self.start_download(models);
    }

    /// Удалить свой набор моделей. Общий каталог `harbour-opencode` не
    /// трогаем: `settings::delete_owned_model` умеет работать только со своим.
    fn delete_model(&mut self, id: QString) {
        let id = id.to_string();
        match settings::delete_owned_model(&id) {
            Ok(()) => {
                log::info!("bridge: удалён набор моделей {id}");
                // Движки могли держать файлы удалённого набора: в следующий
                // раз worker загрузит их заново (или покажет «нужна подготовка»).
                self.reset_worker();
                self.tts_busy = false;
                self.tts_busy_changed();
                self.speaking_id = QString::default();
                self.speaking_id_changed();
                self.text_busy = false;
                self.text_busy_changed();
                self.set_error("");
                self.set_status(STATUS_IDLE);
                self.set_stage("idle");
                let _ = self.missing_models();
                self.needs_setup_changed();
            }
            Err(e) => {
                log::warn!("bridge: не удалось удалить набор {id}: {e}");
                self.set_error(&e);
            }
        }
    }

    /// Поиск по истории: название, языки, текст сообщений.
    fn search_history(&self, query: QString) -> QString {
        let summaries = self.chat.search_summaries(&query.to_string());
        let json = serde_json::to_string(&summaries).unwrap_or_else(|_| "[]".into());
        QString::from(json)
    }

    /// Сообщения выбранной сессии из History (read-only).
    fn history_messages(&self, id: QString) -> QString {
        let id = id.to_string();
        let json = self
            .chat
            .session(&id)
            .map(|s| serde_json::to_string(&s.messages).unwrap_or_else(|_| "[]".into()))
            .unwrap_or_else(|| "[]".into());
        QString::from(json)
    }

    /// Технический список отсутствующих файлов (для логов; в UI — needs_setup).
    fn missing_models(&mut self) -> QString {
        let missing = self.settings.missing();
        self.set_missing(&missing.join("\n"));
        let needed = !missing.is_empty();
        if self.needs_setup != needed {
            self.needs_setup = needed;
            self.needs_setup_changed();
        }
        self.missing_files.clone()
    }

    /// Сколько данных надо скачать. Размеры динамические (их сообщает сервер
    /// уже при старте загрузки), поэтому заранее оценку не показываем.
    fn missing_size(&self) -> QString {
        QString::default()
    }

    /// Подготовить приложение к первой фразе.
    fn download_models(&mut self) {
        if self.dl_busy {
            return;
        }
        let missing = self.settings.missing();
        if missing.is_empty() {
            let _ = self.missing_models();
            return;
        }
        let models = self.settings.required_models();
        let pending = crate::models::pending(&models);
        if pending.is_empty() {
            // Не хватает бинарников из RPM — их из приложения не скачать.
            log::warn!(
                "bridge: download_models: не хватает файлов пакета: {}",
                missing.join(", ")
            );
            self.set_error(&self.package_error());
            self.set_status(STATUS_ERROR);
            return;
        }
        log::info!("bridge: download_models → {} file(s)", pending.len());
        let _ = self.start_download(models);
    }

    /// Забрать события фонового потока (зовётся таймером).
    fn poll(&mut self) {
        // Забираем приёмник из `self` на время чтения: иначе `&self.rx` держит
        // `self` и обработчики событий не могут менять свойства моста.
        let Some(rx) = self.rx.take() else {
            return;
        };
        let mut events = Vec::new();
        loop {
            match rx.try_recv() {
                Ok(event) => events.push(event),
                Err(mpsc::TryRecvError::Empty) => {
                    self.rx = Some(rx);
                    break;
                }
                Err(mpsc::TryRecvError::Disconnected) => break,
            }
        }
        for event in events {
            self.apply_event(event);
        }
    }

    // === Внутренние helpers ================================================

    /// Озвучить сообщение без проверки файлов (файлы уже на месте).
    fn start_speak_message(&mut self, id: u64, text: String, lang: String) {
        if let Err(e) = self.ensure_worker() {
            self.set_error(&e);
            return;
        }
        // Новый запуск сбрасывает старую ошибку: иначе после успешной озвучки
        // на экране остаётся «не удалось», и кажется, что ничего не изменилось.
        self.set_error("");
        self.set_status(STATUS_PROCESSING);
        self.tts_busy = true;
        self.tts_busy_changed();
        self.speaking_id = QString::from(id.to_string());
        self.speaking_id_changed();
        if let Some(worker) = self.worker.as_ref() {
            worker.send(Job::Speak { id, text, lang });
        }
    }

    /// Озвучить текст результата без проверки файлов.
    fn start_speak_text(&mut self, text: String, lang: String) {
        if let Err(e) = self.ensure_worker() {
            self.set_error(&e);
            return;
        }
        self.set_error("");
        self.set_status(STATUS_PROCESSING);
        self.tts_busy = true;
        self.tts_busy_changed();
        if let Some(worker) = self.worker.as_ref() {
            worker.send(Job::Speak { id: 0, text, lang });
        }
    }

    /// Проверить файлы перед озвучкой. Если чего-то нет — скачать нужное для
    /// текущей пары (и голос этого языка) и запомнить, что озвучить после
    /// завершения. Возвращает `true`, когда можно запускать синтез сразу.
    fn ensure_speech_models(&mut self, lang: &str, pending: PendingSpeech) -> bool {
        let Some(voice) = catalog::voice_for(lang) else {
            self.set_error(&format!("No voice for language {lang}"));
            return false;
        };
        if !self.engines_present() {
            self.set_error(&self.package_error());
            self.set_status(STATUS_ERROR);
            return false;
        }

        // Для озвучки нужен только голос этого языка, а не вся пара: не
        // заставляем скачивать whisper/перевод из-за одной кнопки динамика.
        let models = vec![voice];
        if crate::models::pending(&models).is_empty() {
            return true;
        }

        // Запоминаем действие до запуска загрузки: `ModelsReady` повторит его.
        self.pending_speech = Some(pending);
        if self.dl_busy {
            return false;
        }
        if !self.start_download(models) {
            self.pending_speech = None;
        }
        false
    }

    /// Запустить скачивание указанных моделей. Возвращает `false`, если
    /// качать нечего или загрузка уже идёт.
    fn start_download(&mut self, models: Vec<&'static catalog::ModelFile>) -> bool {
        if self.dl_busy {
            return false;
        }
        let pending = crate::models::pending(&models);
        if pending.is_empty() {
            let _ = self.missing_models();
            return false;
        }
        // Если файлы удалили в обход Settings, needs_setup ещё выключен —
        // обновляем его, чтобы баннер с прогрессом появился сразу.
        let _ = self.missing_models();
        if let Err(e) = self.ensure_worker() {
            self.set_error(&e);
            self.set_status(STATUS_ERROR);
            return false;
        }
        log::info!("bridge: download → {} file(s)", pending.len());
        if let Some(worker) = self.worker.as_ref() {
            worker.send(Job::DownloadModels { models });
        }
        self.set_error("");
        self.dl_busy = true;
        self.dl_busy_changed();
        self.set_dl_percent(0);
        self.set_dl_label("…");
        true
    }

    fn is_pair_lang(&self, lang: &str) -> bool {
        lang == self.settings.lang_a || lang == self.settings.lang_b
    }

    fn other_lang(&self, lang: &str) -> &str {
        if lang == self.settings.lang_a {
            &self.settings.lang_b
        } else {
            &self.settings.lang_a
        }
    }

    /// Применить одно событие фонового потока.
    fn apply_event(&mut self, event: WorkerEvent) {
        match event {
            WorkerEvent::Stage(stage) => self.set_stage(stage.as_str()),
            WorkerEvent::Translated { id, phrase } => {
                self.update_message(id, phrase);
                self.set_status(STATUS_IDLE);
                self.set_stage("ready");
            }
            WorkerEvent::TextTranslated { id, text } => {
                if id != self.text_request_id {
                    return;
                }
                self.text_busy = false;
                self.text_busy_changed();
                self.text_result = QString::from(text);
                self.text_result_changed();
                self.set_error("");
                self.set_status(STATUS_IDLE);
                self.set_stage("ready");
            }
            WorkerEvent::Spoken { id, path } => {
                log::info!("bridge: spoken #{id}");
                self.tts_busy = false;
                self.tts_busy_changed();
                self.speaking_id = QString::default();
                self.speaking_id_changed();
                self.tts_file = QString::from(path.display().to_string());
                self.tts_file_changed();
                // Успешная озвучка снимает старую ошибку и статус «error».
                self.set_error("");
                self.set_status(STATUS_IDLE);
                self.set_stage("ready");
            }
            WorkerEvent::ModelProgress {
                set_index,
                set_count,
                done,
                total,
            } => {
                let label = if total > 0 {
                    let percent = (done.saturating_mul(100) / total).min(100);
                    self.set_dl_percent(percent as u32);
                    let progress = format!(
                        "{}% ({}/{} MB)",
                        percent,
                        done / 1_000_000,
                        total / 1_000_000
                    );
                    if set_count > 1 {
                        format!("{set_index}/{set_count} · {progress}")
                    } else {
                        progress
                    }
                } else {
                    // Сервер не сообщил размер — показываем хотя бы объём
                    // уже скачанного без процентов.
                    self.set_dl_percent(0);
                    let progress = format!("{} MB", done / 1_000_000);
                    if set_count > 1 {
                        format!("{set_index}/{set_count} · {progress}")
                    } else {
                        progress
                    }
                };
                self.set_dl_label(&label);
                self.set_status(STATUS_PROCESSING);
            }
            WorkerEvent::ModelsReady => {
                log::info!("bridge: подготовка завершена");
                self.dl_busy = false;
                self.dl_busy_changed();
                self.set_dl_percent(0);
                self.set_dl_label("");
                let _ = self.missing_models();
                self.set_status(STATUS_IDLE);
                self.set_stage("idle");
                // Пользователь нажал динамик, не хватило голоса — озвучиваем
                // то же самое сразу после автозагрузки.
                if let Some(pending) = self.pending_speech.take() {
                    match pending {
                        PendingSpeech::Message { id, text, lang } => {
                            self.start_speak_message(id, text, lang)
                        }
                        PendingSpeech::Text { text, lang } => self.start_speak_text(text, lang),
                    }
                }
            }
            WorkerEvent::TextFailed { id, error } => {
                if id != self.text_request_id {
                    return;
                }
                log::warn!("bridge: text failed: {error}");
                self.text_busy = false;
                self.text_busy_changed();
                self.text_result = QString::default();
                self.text_result_changed();
                let user_error = self.user_error(&error);
                self.set_error(&user_error);
                self.set_status(STATUS_ERROR);
                self.set_stage("idle");
            }
            WorkerEvent::Failed { id, error } => {
                log::warn!("bridge: failed: {error}");
                self.pending_speech = None;
                let user_error = self.user_error(&error);
                if let Some(id) = id {
                    if let Some(message) = self.chat.message_mut(id) {
                        message.state = MessageState::Failed;
                        message.error = user_error.clone();
                        let _ = self.chat.save(&settings::history_file());
                        self.publish();
                    }
                }
                self.tts_busy = false;
                self.tts_busy_changed();
                self.speaking_id = QString::default();
                self.speaking_id_changed();
                self.text_busy = false;
                self.text_busy_changed();
                self.dl_busy = false;
                self.dl_busy_changed();
                self.set_dl_percent(0);
                self.set_error(&user_error);
                self.set_status(STATUS_ERROR);
                self.set_stage("idle");
            }
        }
    }

    /// Записать результат перевода в сообщение (оно может быть уже в другой
    /// сессии, если пользователь начал новый чат во время обработки).
    fn update_message(&mut self, id: u64, phrase: Phrase) {
        if let Some(message) = self.chat.message_mut(id) {
            message.original_text = phrase.original_text;
            message.translated_text = phrase.translated_text;
            message.speaker_lang = phrase.speaker_lang;
            message.target_lang = phrase.target_lang;
            message.state = MessageState::Ready;
            message.error.clear();
        }
        let _ = self.chat.save(&settings::history_file());
        self.publish();
    }

    /// Создать фоновый поток (один раз для текущей пары языков).
    fn ensure_worker(&mut self) -> Result<(), String> {
        if self.worker.is_some() {
            return Ok(());
        }
        let (tx, rx) = mpsc::channel();
        self.worker = Some(Worker::spawn(self.settings.clone(), tx));
        self.rx = Some(rx);
        Ok(())
    }

    /// Закрыть старый поток: движки завязаны на пару языков.
    fn reset_worker(&mut self) {
        self.worker = None;
        self.rx = None;
        self.pending_speech = None;
        self.dl_busy = false;
        self.dl_busy_changed();
        self.set_dl_percent(0);
    }

    /// Опубликовать сообщения и список диалогов в QML.
    fn publish(&mut self) {
        let messages = self
            .chat
            .active()
            .map(|s| serde_json::to_string(&s.messages).unwrap_or_else(|_| "[]".into()))
            .unwrap_or_else(|| "[]".into());
        let value = QString::from(messages);
        if self.messages != value {
            self.messages = value;
            self.messages_changed();
        }
        let summaries =
            serde_json::to_string(&self.chat.summaries()).unwrap_or_else(|_| "[]".into());
        let value = QString::from(summaries);
        if self.history != value {
            self.history = value;
            self.history_changed();
        }
    }

    fn set_lang(&mut self, a: &str, b: &str) {
        let a = QString::from(a);
        if self.lang_a != a {
            self.lang_a = a;
            self.languages_changed();
        }
        let b = QString::from(b);
        if self.lang_b != b {
            self.lang_b = b;
            self.languages_changed();
        }
    }

    /// Файлы движков на месте? Если да, ошибку «нет файла» почти наверняка
    /// дал динамический линкер или временная гонка с обновлением RPM — это
    /// лечится повтором/перезапуском, а не переустановкой.
    fn engines_present(&self) -> bool {
        let piper = self.settings.piper_home();
        self.settings.whisper_bin().is_file()
            && piper.join("piper").is_file()
            && piper.join("espeak-ng-data").is_dir()
    }

    /// Ошибка про файлы самого пакета (не модели). Переустановка — последний
    /// шаг, только если движков действительно нет на диске.
    fn package_error(&self) -> String {
        if self.engines_present() {
            "Could not start the engine. Try again; if it still fails, restart the app.".to_string()
        } else {
            "App files are missing. Restart the app; if that does not help, reinstall it."
                .to_string()
        }
    }

    /// Скрыть пути к файлам: показать понятную подсказку вместо «No such file».
    fn user_error(&mut self, error: &str) -> String {
        // Библиотеку не нашёл загрузчик — файлы при этом могут лежать рядом
        // с piper. После обновления RPM линкер иногда видит старый кэш;
        // помогает повтор (он уже есть в движке) или перезапуск приложения.
        let loader_error = error.contains("error while loading shared libraries")
            || error.contains("cannot open shared object file");
        if loader_error {
            return "Could not start the engine. Try again; if it still fails, restart the app."
                .to_string();
        }

        let missing_file = error.contains("Нет такого файла")
            || error.contains("No such file")
            || error.contains("os error 2")
            || error.contains("not found");
        if missing_file {
            let missing = self.settings.missing();
            let _ = self.missing_models();
            if missing.is_empty() {
                // Это не модель, которую можно докачать, а файл из RPM.
                self.package_error()
            } else {
                "Required offline components are missing. Download them to continue.".to_string()
            }
        } else {
            error.to_string()
        }
    }

    fn set_status(&mut self, value: &str) {
        let value = QString::from(value);
        if self.status != value {
            self.status = value;
            self.status_changed();
        }
    }

    fn set_stage(&mut self, value: &str) {
        let value = QString::from(value);
        if self.stage != value {
            self.stage = value;
            self.stage_changed();
        }
    }

    fn set_error(&mut self, value: &str) {
        let value = QString::from(value);
        if self.error != value {
            self.error = value;
            self.error_changed();
        }
    }

    fn set_missing(&mut self, value: &str) {
        let value = QString::from(value);
        if self.missing_files != value {
            self.missing_files = value;
            self.missing_files_changed();
        }
    }

    fn set_dl_label(&mut self, value: &str) {
        let value = QString::from(value);
        if self.dl_label != value {
            self.dl_label = value;
            self.dl_label_changed();
        }
    }

    fn set_dl_percent(&mut self, value: u32) {
        if self.dl_percent != value {
            self.dl_percent = value;
            self.dl_percent_changed();
        }
    }
}

/// Версия RPM читается из установленного файла `/usr/share/.../version`.
/// При обычном `cargo build` остаётся версия из `Cargo.toml`.
fn build_version() -> String {
    if let Ok(text) = std::fs::read_to_string(settings::version_file()) {
        let text = text.trim();
        if !text.is_empty() {
            return text.to_string();
        }
    }
    env!("CARGO_PKG_VERSION").to_string()
}

/// JSON со скачанными наборами для страницы настроек.
fn model_sets_json(settings: &Settings) -> String {
    let needed: Vec<&'static str> = settings
        .required_models()
        .iter()
        .map(|model| model.id)
        .collect();
    let items: Vec<serde_json::Value> = settings::installed_models()
        .into_iter()
        .map(|item| {
            let model = item.model;
            serde_json::json!({
                "id": model.id,
                "title": model.title,
                "kind": item.kind(),
                "from": model.from,
                "to": model.to,
                "from_name": catalog::language_name(model.from),
                "to_name": catalog::language_name(model.to),
                "size": item.bytes,
                "owned": item.owned,
                "shared": !item.owned,
                "complete": item.complete,
                "needed": needed.contains(&model.id),
            })
        })
        .collect();
    serde_json::to_string(&items).unwrap_or_else(|_| "[]".into())
}

/// JSON со всеми моделями распознавания речи для Settings.
fn stt_options_json(settings: &Settings) -> String {
    let installed = settings::installed_models();
    let items: Vec<serde_json::Value> = catalog::STT_MODELS
        .iter()
        .map(|model| {
            let found = installed.iter().find(|item| item.model.id == model.id);
            let owned = found.map(|item| item.owned).unwrap_or(false);
            let complete = found.map(|item| item.complete).unwrap_or(false);
            let shared = found.map(|item| !item.owned).unwrap_or(false);
            let present = found.is_some();
            let bytes = found.map(|item| item.bytes).unwrap_or(0);
            serde_json::json!({
                "id": model.id,
                "title": model.title,
                "size": bytes,
                "present": present,
                "complete": complete,
                "owned": owned,
                "shared": shared,
                "selected": settings.stt_model == model.id,
            })
        })
        .collect();
    serde_json::to_string(&items).unwrap_or_else(|_| "[]".into())
}

/// Человеческое название компонента для списка подготовки.
fn component_label(model: &'static catalog::ModelFile) -> String {
    if catalog::is_stt_model(model.id) {
        format!("Speech recognition · {}", model.title)
    } else if model.is_voice() {
        format!("Voice · {}", catalog::language_name(model.from))
    } else {
        format!(
            "Translation · {} → {}",
            catalog::language_name(model.from),
            catalog::language_name(model.to)
        )
    }
}

/// JSON недостающих компонентов (по наборам), в порядке каталога.
fn pending_components_json(models: &[&'static catalog::ModelFile]) -> String {
    let items: Vec<serde_json::Value> = crate::models::pending_sets(models)
        .into_iter()
        .map(|set| {
            let model = set.model;
            let kind = if catalog::is_stt_model(model.id) {
                "speech"
            } else if model.is_voice() {
                "voice"
            } else {
                "translation"
            };
            serde_json::json!({
                "id": model.id,
                "kind": kind,
                "label": component_label(model),
                // Размер узнаётся у сервера при старте загрузки, до этого
                // в каталоге его нет.
                "bytes": 0,
            })
        })
        .collect();
    serde_json::to_string(&items).unwrap_or_else(|_| "[]".into())
}

/// JSON со списком языков для выпадающих списков QML.
fn languages_json() -> String {
    let items: Vec<String> = catalog::supported_languages()
        .iter()
        .map(|l| {
            format!(
                "{{\"code\":{},\"name\":{}}}",
                serde_json::to_string(l.code).unwrap_or_else(|_| "\"\"".into()),
                serde_json::to_string(l.name).unwrap_or_else(|_| "\"\"".into()),
            )
        })
        .collect();
    format!("[{}]", items.join(","))
}

fn now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or_default()
}
