//! Сущности чата и хранилище истории — чистый Rust, без Qt.
//!
//! Одна записанная фраза — это [`ChatMessage`]. Два чата (два выбранных языка)
//! — не две копии сообщений, а два способа показать ту же самую историю: в
//! чате A всё видно на первом языке, в чате B — на втором.
//!
//! История делится на сессии ([`ChatSession`]): «Новый чат» создаёт новую
//! сессию, старые остаются в списке History.

use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::catalog;

/// Другой язык пары сессии. Возвращает `""`, если `lang` не входит в пару.
pub fn other_lang<'a>(lang: &str, a: &'a str, b: &'a str) -> &'a str {
    if lang == a {
        b
    } else if lang == b {
        a
    } else {
        ""
    }
}

/// Код языка валиден для чата (есть голос и маршрут перевода).
pub fn is_chat_lang(lang: &str) -> bool {
    catalog::is_supported_language(lang)
}

/// Состояние сообщения: пока не готово, в обоих чатах рисуется спиннер.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MessageState {
    /// Фраза записана, идёт распознавание/перевод.
    #[default]
    Processing,
    /// Перевод готов.
    Ready,
    /// Обработка не удалась (текст ошибки в `ChatMessage::error`).
    Failed,
}

impl MessageState {
    /// Строка для QML.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Processing => "processing",
            Self::Ready => "ready",
            Self::Failed => "failed",
        }
    }
}

/// Одна фраза диалога.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChatMessage {
    /// Уникальный в пределах истории id (он же индекс для `speak`).
    pub id: u64,
    /// Язык, на котором говорящий продиктовал фразу.
    pub speaker_lang: String,
    /// Язык собеседника.
    pub target_lang: String,
    /// Распознанный текст (заполняется после STT).
    #[serde(default)]
    pub original_text: String,
    /// Перевод (заполняется после MT).
    #[serde(default)]
    pub translated_text: String,
    /// `processing` → `ready` / `failed`.
    #[serde(default)]
    pub state: MessageState,
    /// Время создания, unix-секунды.
    #[serde(default)]
    pub created_at: u64,
    /// Человеческий текст ошибки (только при `state == failed`).
    #[serde(default)]
    pub error: String,
}

impl ChatMessage {
    /// Новая фраза: сразу в состоянии `processing`, чтобы спиннер появился
    /// в обоих чатах ещё до прихода первого события от движка.
    pub fn new(id: u64, speaker_lang: &str, target_lang: &str, created_at: u64) -> Self {
        Self {
            id,
            speaker_lang: speaker_lang.to_string(),
            target_lang: target_lang.to_string(),
            original_text: String::new(),
            translated_text: String::new(),
            state: MessageState::Processing,
            created_at,
            error: String::new(),
        }
    }

    /// Текст фразы на языке просмотра. В пузыре показывается только он.
    pub fn text_for(&self, view_lang: &str) -> &str {
        if view_lang == self.speaker_lang {
            &self.original_text
        } else if view_lang == self.target_lang {
            &self.translated_text
        } else {
            ""
        }
    }
}

/// Один сохранённый диалог.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChatSession {
    /// Стабильный идентификатор (`<created_at>-<id>`), приходит из QML в History.
    pub id: String,
    /// Когда диалог начался, unix-секунды.
    pub created_at: u64,
    /// Язык первой кнопки (говорящего).
    #[serde(default = "default_lang_a")]
    pub lang_a: String,
    /// Язык второй кнопки (собеседника).
    #[serde(default = "default_lang_b")]
    pub lang_b: String,
    /// Фразы в порядке записи.
    #[serde(default)]
    pub messages: Vec<ChatMessage>,
    /// Пользовательская пометка диалога (показывается в History).
    #[serde(default)]
    pub title: String,
}

fn default_lang_a() -> String {
    "ru".into()
}
fn default_lang_b() -> String {
    "en".into()
}

impl ChatSession {
    /// Пустая сессия с заданным id и парой языков.
    pub fn new(id: String, created_at: u64, lang_a: &str, lang_b: &str) -> Self {
        Self {
            id,
            created_at,
            lang_a: lang_a.to_string(),
            lang_b: lang_b.to_string(),
            messages: Vec::new(),
            title: String::new(),
        }
    }

    /// Другой язык пары для этой сессии.
    pub fn other(&self, lang: &str) -> &str {
        other_lang(lang, &self.lang_a, &self.lang_b)
    }
}

/// Короткая строка для списка History (без самих сообщений).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionSummary {
    pub id: String,
    pub created_at: u64,
    pub message_count: usize,
    /// Языки пары, с которой был начат диалог.
    #[serde(default = "default_lang_a")]
    pub lang_a: String,
    #[serde(default = "default_lang_b")]
    pub lang_b: String,
    /// Направление последней фразы. Пара `a ↔ b` не показывает, кто говорил,
    /// поэтому History подписывает диалог направлением реального перевода.
    #[serde(default)]
    pub speaker_lang: String,
    #[serde(default)]
    pub target_lang: String,
    /// Первая фраза диалога (для подписи в списке).
    #[serde(default)]
    pub preview: String,
    /// Пользовательская пометка диалога, если есть.
    #[serde(default)]
    pub title: String,
}

/// Вся история приложения: активный чат + сохранённые сессии.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChatHistory {
    #[serde(default)]
    pub sessions: Vec<ChatSession>,
    /// Id сессии, в которую пишем сейчас.
    #[serde(default)]
    pub active_id: String,
    /// Счётчик id сообщений (не переиспользуется после удаления).
    #[serde(default)]
    pub next_message_id: u64,
}

impl Default for ChatHistory {
    fn default() -> Self {
        Self::new(now(), &default_lang_a(), &default_lang_b())
    }
}

impl ChatHistory {
    /// Удалить диалог. Если удалили активный, активным становится последний
    /// оставшийся; когда не осталось ни одного, создаётся чистый диалог.
    pub fn delete_session(&mut self, id: &str, lang_a: &str, lang_b: &str) -> bool {
        let was_active = self.active_id == id;
        let before = self.sessions.len();
        self.sessions.retain(|s| s.id != id);
        if self.sessions.len() == before {
            return false;
        }
        if was_active {
            self.active_id = self
                .sessions
                .last()
                .map(|s| s.id.clone())
                .unwrap_or_default();
        }
        if self.sessions.is_empty() {
            let created = now();
            let new_id = session_id(created, 0);
            self.sessions
                .push(ChatSession::new(new_id.clone(), created, lang_a, lang_b));
            self.active_id = new_id;
        }
        true
    }

    /// История с одной пустой активной сессией для выбранной пары.
    pub fn new(created_at: u64, lang_a: &str, lang_b: &str) -> Self {
        let id = session_id(created_at, 0);
        Self {
            sessions: vec![ChatSession::new(id.clone(), created_at, lang_a, lang_b)],
            active_id: id,
            next_message_id: 1,
        }
    }

    /// Удалить все диалоги и оставить один пустой активный с текущей парой.
    ///
    /// Счётчик id сообщений не сбрасываем: фоновый перевод старой фразы может
    /// завершиться уже после очистки и не должен попасть в новое сообщение.
    pub fn clear_all(&mut self, lang_a: &str, lang_b: &str) {
        let created = now();
        let id = session_id(created, 0);
        self.sessions = vec![ChatSession::new(id.clone(), created, lang_a, lang_b)];
        self.active_id = id;
    }

    /// Загрузить `chats.json`; битый/отсутствующий файл — новая история.
    ///
    /// Пара языков нужна только для нового файла; в старых сессиях языки
    /// хранятся вместе с сообщениями и не меняются при смене выбора.
    pub fn load(path: &Path, lang_a: &str, lang_b: &str) -> Self {
        match std::fs::read_to_string(path) {
            Ok(text) => match serde_json::from_str::<Self>(&text) {
                Ok(mut history) => {
                    if history.sessions.is_empty() {
                        return Self::new(now(), lang_a, lang_b);
                    }
                    if !history.sessions.iter().any(|s| s.id == history.active_id) {
                        history.active_id = history.sessions.last().unwrap().id.clone();
                    }
                    // Old files could contain empty conversations; keep only the
                    // active working chat if it is still empty.
                    let active_id = history.active_id.clone();
                    history
                        .sessions
                        .retain(|s| !s.messages.is_empty() || s.id == active_id);
                    history
                }
                Err(e) => {
                    log::warn!("chats.json: {e}; начинаем новую историю");
                    Self::new(now(), lang_a, lang_b)
                }
            },
            Err(_) => Self::new(now(), lang_a, lang_b),
        }
    }

    /// Сохранить через временный файл: оборванная запись не испортит историю.
    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let json = serde_json::to_string_pretty(self)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
        let mut tmp = path.to_path_buf();
        tmp.set_extension("json.tmp");
        std::fs::write(&tmp, json)?;
        std::fs::rename(&tmp, path)
    }

    /// Активная сессия (в которую идёт запись).
    pub fn active(&self) -> Option<&ChatSession> {
        self.sessions.iter().find(|s| s.id == self.active_id)
    }

    /// Активная сессия для изменения.
    pub fn active_mut(&mut self) -> Option<&mut ChatSession> {
        let id = self.active_id.clone();
        self.sessions.iter_mut().find(|s| s.id == id)
    }

    /// Сессия по id (для History).
    pub fn session(&self, id: &str) -> Option<&ChatSession> {
        self.sessions.iter().find(|s| s.id == id)
    }

    /// Сессия по id для изменения пометки.
    pub fn session_mut(&mut self, id: &str) -> Option<&mut ChatSession> {
        self.sessions.iter_mut().find(|s| s.id == id)
    }

    /// Переименовать диалог. Пустая пометка убирает название.
    pub fn rename_session(&mut self, id: &str, title: &str) -> bool {
        match self.session_mut(id) {
            Some(session) => {
                session.title = title.trim().to_string();
                true
            }
            None => false,
        }
    }

    /// Сообщение по id в любой сессии (для иконки динамика).
    pub fn message(&self, id: u64) -> Option<&ChatMessage> {
        self.sessions
            .iter()
            .flat_map(|s| s.messages.iter())
            .find(|m| m.id == id)
    }

    /// Начать новую сессию с текущей парой языков: старая остаётся в History.
    ///
    /// Пустой активный диалог переиспользуется (а не плодит пустые записи в
    /// History); пустые неактивные сессии удаляются.
    pub fn start_session(&mut self, lang_a: &str, lang_b: &str) -> &ChatSession {
        let created = now();
        let active_id = self.active_id.clone();
        if let Some(active) = self
            .sessions
            .iter_mut()
            .find(|session| session.id == active_id)
        {
            if active.messages.is_empty() {
                active.lang_a = lang_a.to_string();
                active.lang_b = lang_b.to_string();
                active.created_at = created;
                active.title.clear();
                self.sessions
                    .retain(|session| !session.messages.is_empty() || session.id == active_id);
                return self
                    .sessions
                    .iter()
                    .find(|session| session.id == active_id)
                    .expect("active session exists");
            }
        }

        self.sessions
            .retain(|session| !session.messages.is_empty() || session.id == active_id);
        let id = session_id(created, self.sessions.len() as u64);
        self.sessions
            .push(ChatSession::new(id.clone(), created, lang_a, lang_b));
        self.active_id = id;
        self.sessions.last().unwrap()
    }

    /// Языки активной сессии.
    pub fn languages(&self) -> (String, String) {
        self.active()
            .map(|s| (s.lang_a.clone(), s.lang_b.clone()))
            .unwrap_or_else(|| (default_lang_a(), default_lang_b()))
    }

    /// Сменить языки текущей сессии (выбор на первом экране).
    pub fn set_languages(&mut self, lang_a: &str, lang_b: &str) {
        if let Some(session) = self.active_mut() {
            session.lang_a = lang_a.to_string();
            session.lang_b = lang_b.to_string();
        }
    }

    /// Выдать следующий id сообщения.
    pub fn next_message_id(&mut self) -> u64 {
        let id = self.next_message_id;
        self.next_message_id = self.next_message_id.saturating_add(1);
        id
    }

    /// Найти сообщение по id в любой сессии (физобработка может закончиться
    /// уже после того, как пользователь начал новый чат).
    pub fn message_mut(&mut self, id: u64) -> Option<&mut ChatMessage> {
        self.sessions
            .iter_mut()
            .flat_map(|s| s.messages.iter_mut())
            .find(|m| m.id == id)
    }

    fn summary_for(&self, s: &ChatSession) -> SessionSummary {
        let (speaker_lang, target_lang) = s
            .messages
            .last()
            .map(|m| (m.speaker_lang.clone(), m.target_lang.clone()))
            .unwrap_or_default();
        SessionSummary {
            id: s.id.clone(),
            created_at: s.created_at,
            message_count: s.messages.len(),
            lang_a: s.lang_a.clone(),
            lang_b: s.lang_b.clone(),
            speaker_lang,
            target_lang,
            title: s.title.clone(),
            preview: s
                .messages
                .first()
                .map(|m| {
                    let text = m.text_for(&m.speaker_lang);
                    text.chars().take(60).collect()
                })
                .unwrap_or_default(),
        }
    }

    /// Список диалогов для History. Пустые сессии не показываются.
    pub fn summaries(&self) -> Vec<SessionSummary> {
        self.sessions
            .iter()
            .filter(|session| !session.messages.is_empty())
            .map(|s| self.summary_for(s))
            .collect()
    }

    /// Найти диалоги по названию, языкам или тексту сообщений (без учёта
    /// регистра). Для совпавшего сообщения в `preview` попадает его начало,
    /// чтобы в списке было видно, почему диалог нашёлся.
    pub fn search_summaries(&self, query: &str) -> Vec<SessionSummary> {
        let needle = query.trim().to_lowercase();
        if needle.is_empty() {
            return self.summaries();
        }
        let mut out = Vec::new();
        for session in &self.sessions {
            if session.messages.is_empty() {
                continue;
            }
            let title_match = session.title.to_lowercase().contains(&needle);
            let language_match = [&session.lang_a, &session.lang_b].iter().any(|code| {
                code.to_lowercase().contains(&needle)
                    || catalog::language_name(code)
                        .to_lowercase()
                        .contains(&needle)
            });
            let message_match = session.messages.iter().find_map(|message| {
                if message.original_text.to_lowercase().contains(&needle) {
                    Some(message.original_text.as_str())
                } else if message.translated_text.to_lowercase().contains(&needle) {
                    Some(message.translated_text.as_str())
                } else {
                    None
                }
            });
            if title_match || language_match || message_match.is_some() {
                let mut summary = self.summary_for(session);
                if let Some(text) = message_match {
                    summary.preview = snippet(text, 80);
                }
                out.push(summary);
            }
        }
        out
    }
}

/// Начало текста для превью поиска (не разрывает Unicode).
fn snippet(text: &str, max_chars: usize) -> String {
    let trimmed = text.trim();
    if trimmed.chars().count() <= max_chars {
        return trimmed.to_string();
    }
    let mut out: String = trimmed.chars().take(max_chars.saturating_sub(1)).collect();
    out.push('…');
    out
}

/// Unix-секунды; в тестах время не критично.
fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or_default()
}

/// Id сессии, уникальный даже если две созданы в одну секунду.
fn session_id(created: u64, salt: u64) -> String {
    format!("{created}-{salt}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn other_lang_follows_the_selected_pair() {
        assert_eq!(other_lang("de", "de", "es"), "es");
        assert_eq!(other_lang("es", "de", "es"), "de");
        assert_eq!(other_lang("fr", "de", "es"), "");
        assert!(is_chat_lang("ru"));
        assert!(is_chat_lang("de"));
        assert!(!is_chat_lang("xx"));
    }

    #[test]
    fn bubble_uses_only_the_view_language() {
        let mut m = ChatMessage::new(1, "ru", "fr", 100);
        m.original_text = "Привет".into();
        m.translated_text = "Bonjour".into();
        assert_eq!(m.text_for("ru"), "Привет");
        assert_eq!(m.text_for("fr"), "Bonjour");
        assert_eq!(m.text_for("de"), "");
        assert_eq!(m.state, MessageState::Processing);
    }

    #[test]
    fn history_roundtrip_and_new_session() {
        let dir = std::env::temp_dir().join(format!("ht-chat-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let file = dir.join("chats.json");

        let mut history = ChatHistory::new(1000, "de", "es");
        let id = history.next_message_id();
        history
            .active_mut()
            .unwrap()
            .messages
            .push(ChatMessage::new(id, "de", "es", 1001));
        history.save(&file).unwrap();

        let loaded = ChatHistory::load(&file, "de", "es");
        assert_eq!(loaded.sessions.len(), 1);
        assert_eq!(loaded.active().unwrap().messages.len(), 1);
        assert_eq!(loaded.languages(), ("de".into(), "es".into()));

        let mut loaded = loaded;
        loaded.start_session("fr", "ru");
        assert_eq!(loaded.sessions.len(), 2);
        assert!(loaded.active().unwrap().messages.is_empty());
        assert_eq!(loaded.languages(), ("fr".into(), "ru".into()));
        // The active empty chat is not shown in History.
        assert_eq!(loaded.summaries().len(), 1);
        assert_eq!(loaded.summaries()[0].lang_a, "de");

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn deleting_a_session_keeps_a_valid_active_chat() {
        let mut history = ChatHistory::new(1000, "ru", "en");
        history
            .active_mut()
            .unwrap()
            .messages
            .push(ChatMessage::new(1, "ru", "en", 1001));
        let first = history.active().unwrap().id.clone();
        history.start_session("de", "fr");
        let second = history.active().unwrap().id.clone();

        assert!(history.delete_session(&second, "ru", "en"));
        assert_eq!(history.sessions.len(), 1);
        assert_eq!(history.active().unwrap().id, first);

        assert!(history.delete_session(&first, "ru", "en"));
        assert_eq!(history.sessions.len(), 1);
        assert!(history.active().unwrap().messages.is_empty());
        assert_eq!(history.languages(), ("ru".into(), "en".into()));

        assert!(!history.delete_session("missing", "ru", "en"));
    }

    #[test]
    fn clearing_history_keeps_one_empty_chat_with_the_selected_pair() {
        let mut history = ChatHistory::new(1000, "ru", "en");
        let id = history.next_message_id();
        history
            .active_mut()
            .unwrap()
            .messages
            .push(ChatMessage::new(id, "ru", "en", 1001));
        history.start_session("de", "fr");

        history.clear_all("es", "nl");

        assert_eq!(history.sessions.len(), 1);
        let active = history.active().unwrap();
        assert!(active.messages.is_empty());
        assert_eq!(
            (active.lang_a.as_str(), active.lang_b.as_str()),
            ("es", "nl")
        );
        assert_eq!(history.languages(), ("es".into(), "nl".into()));
        assert!(history.summaries().is_empty());
        // Счётчик не сбрасывается: старый фоновый перевод не должен получить
        // id нового сообщения.
        assert_eq!(history.next_message_id(), 2);
    }

    #[test]
    fn summary_shows_direction_of_last_phrase() {
        let mut history = ChatHistory::new(1000, "es", "ru");
        let session = history.active_mut().unwrap();
        session
            .messages
            .push(crate::chat::ChatMessage::new(1, "ru", "es", 1001));
        session
            .messages
            .push(crate::chat::ChatMessage::new(2, "de", "ru", 1002));

        let summary = &history.summaries()[0];
        assert_eq!(summary.lang_a, "es");
        assert_eq!(summary.lang_b, "ru");
        assert_eq!(summary.speaker_lang, "de");
        assert_eq!(summary.target_lang, "ru");

        let empty = ChatHistory::new(1000, "en", "fr");
        assert!(empty.summaries().is_empty());
    }

    #[test]
    fn session_title_is_saved_and_reachable() {
        let dir = std::env::temp_dir().join(format!("ht-chat-title-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let file = dir.join("chats.json");

        let mut history = ChatHistory::new(1000, "ru", "en");
        let id = history.active().unwrap().id.clone();
        history
            .active_mut()
            .unwrap()
            .messages
            .push(ChatMessage::new(1, "ru", "en", 1001));
        assert!(history.rename_session(&id, "  Поездка  "));
        assert!(!history.rename_session("missing", " x "));
        history.save(&file).unwrap();

        let loaded = ChatHistory::load(&file, "ru", "en");
        assert_eq!(loaded.session(&id).unwrap().title, "Поездка");
        assert_eq!(loaded.summaries()[0].title, "Поездка");

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn broken_json_gives_fresh_history() {
        let dir = std::env::temp_dir().join(format!("ht-chat-broken-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let file = dir.join("chats.json");
        std::fs::write(&file, b"{oops").unwrap();
        let history = ChatHistory::load(&file, "ru", "en");
        assert_eq!(history.sessions.len(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }
    #[test]
    fn empty_chats_are_not_listed_and_new_chat_reuses_empty_active() {
        let mut history = ChatHistory::new(1000, "ru", "en");
        assert!(history.summaries().is_empty());
        let first_id = history.active().unwrap().id.clone();

        // Starting a new chat while active is empty reuses it (no duplicate).
        history.start_session("de", "fr");
        assert_eq!(history.sessions.len(), 1);
        assert_eq!(history.active().unwrap().id, first_id);
        assert_eq!(history.languages(), ("de".into(), "fr".into()));
        assert!(history.summaries().is_empty());

        // Once it has a message, a new chat creates a separate empty active chat.
        history
            .active_mut()
            .unwrap()
            .messages
            .push(ChatMessage::new(1, "de", "fr", 1001));
        assert_eq!(history.summaries().len(), 1);
        let old_id = history.active().unwrap().id.clone();
        history.start_session("ru", "en");
        assert_eq!(history.sessions.len(), 2);
        assert_ne!(history.active().unwrap().id, old_id);
        assert_eq!(history.summaries().len(), 1);
        assert_eq!(history.summaries()[0].id, old_id);
    }

    #[test]
    fn search_matches_titles_languages_and_message_text() {
        let mut history = ChatHistory::new(1000, "ru", "en");
        let first_id = history.active().unwrap().id.clone();
        history.rename_session(&first_id, "Trip to Paris");
        let msg_id = history.next_message_id();
        let mut msg = ChatMessage::new(msg_id, "fr", "en", 1001);
        msg.original_text = "Où est la laverie ?".into();
        msg.translated_text = "Where is the laundry?".into();
        msg.state = MessageState::Ready;
        history.active_mut().unwrap().messages.push(msg);
        history.start_session("de", "es");
        let second_id = history.active().unwrap().id.clone();
        let msg_id = history.next_message_id();
        let mut msg = ChatMessage::new(msg_id, "de", "es", 1002);
        msg.original_text = "Guten Morgen".into();
        msg.translated_text = "Buenos días".into();
        msg.state = MessageState::Ready;
        history.active_mut().unwrap().messages.push(msg);

        assert_eq!(history.search_summaries("").len(), 2);
        assert_eq!(history.search_summaries("paris").len(), 1);
        assert_eq!(history.search_summaries("laundry").len(), 1);
        assert!(history.search_summaries("laundry")[0]
            .preview
            .contains("laundry"));
        assert_eq!(history.search_summaries("morgen")[0].id, second_id);
        // language names / codes
        assert_eq!(history.search_summaries("Deutsch").len(), 1);
        assert_eq!(history.search_summaries("Español").len(), 1);
        assert!(history.search_summaries("nonexistent").is_empty());
        let _ = first_id;
    }
}
