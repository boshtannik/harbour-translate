//! Пути и настройки `harbour-translate`.
//!
//! Всё, что приложение ищет на диске, собрано здесь: бинарники в `/usr/libexec`,
//! модели в `~/.local/share`, история и кэш озвучки рядом. Пути можно
//! переопределить переменными окружения — это нужно для запуска на телефоне
//! «из-под руки», до сборки RPM (`HT_LIBEXEC`, `HT_MODELS`, `HT_SHARED_MODELS`).
//!
//! Пользователь выбирает **языки**, а не модели: каталог сам решает, какие
//! файлы нужны для выбранной пары. Настройка хранит только пару и число потоков.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

use serde::{Deserialize, Serialize};
use translator_core::catalog;

/// Куда ставится «тяжёлое» (бинарники и данные моделей).
pub const LIBEXEC: &str = "/usr/libexec/harbour-translate";

/// Настройки приложения (без имён моделей — только языки).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Settings {
    /// Язык первой кнопки.
    #[serde(default = "default_lang_a")]
    pub lang_a: String,
    /// Язык второй кнопки.
    #[serde(default = "default_lang_b")]
    pub lang_b: String,
    /// Потоков для whisper-cli (0 — по числу ядер).
    #[serde(default)]
    pub threads: u32,
    /// Выбранная модель распознавания речи (id из каталога).
    #[serde(default = "default_stt_model")]
    pub stt_model: String,
}

fn default_lang_a() -> String {
    "ru".into()
}
fn default_lang_b() -> String {
    "en".into()
}
fn default_stt_model() -> String {
    catalog::WHISPER_SMALL.id.to_string()
}

impl Default for Settings {
    fn default() -> Self {
        let (a, b) = suggested_languages();
        Self {
            lang_a: a,
            lang_b: b,
            threads: 0,
            stt_model: default_stt_model(),
        }
    }
}

/// Стартовая пара: язык системы (если поддерживается) + английский.
///
/// Это только значение по умолчанию на первом запуске; его можно заменить
/// из списка языков. Никакая пара не зашита в конвейер.
pub fn suggested_languages() -> (String, String) {
    let locale = ["LC_ALL", "LC_LANG", "LANG"]
        .iter()
        .find_map(|k| std::env::var(k).ok().filter(|v| !v.is_empty()))
        .unwrap_or_default();
    let code = locale
        .split(|c: char| c == '.' || c == '_' || c == '-' || c == ':')
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();
    if catalog::is_valid_pair(&code, "en") {
        return (code, "en".into());
    }
    if catalog::is_valid_pair(&code, "ru") {
        return (code, "ru".into());
    }
    ("ru".into(), "en".into())
}

/// Каталог, куда приложение складывает скачанные модели
/// (`~/.local/share/harbour-translate/models`).
pub fn models_dir() -> PathBuf {
    if let Some(dir) = std::env::var_os("HT_MODELS") {
        return PathBuf::from(dir);
    }
    data_home().join("harbour-translate/models")
}

/// Общие каталоги моделей: чужие приложения, где может лежать то же самое.
///
/// `harbour-opencode` качает whisper/piper для своих задач; если модель уже
/// там, мы её не копируем и не качаем заново — читаем на месте (только чтение,
/// ничего не трогаем и не удаляем).
pub fn shared_models_dirs() -> Vec<PathBuf> {
    if let Some(dir) = std::env::var_os("HT_SHARED_MODELS") {
        return vec![PathBuf::from(dir)];
    }
    vec![data_home().join("harbour-opencode/models")]
}

/// Все каталоги, где ищем модель (свой — первым: он наш и обновляется нами).
pub fn model_search_dirs() -> Vec<PathBuf> {
    let own = models_dir();
    let mut dirs = vec![own.clone()];
    for dir in shared_models_dirs() {
        if dir != own {
            dirs.push(dir);
        }
    }
    dirs
}

/// Набор, который уже лежит на устройстве: свой или взятый у другого
/// приложения. `owned == false` означает «только чтение»: такой каталог
/// нельзя удалять из настроек.
#[derive(Debug, Clone)]
pub struct InstalledModel {
    /// Описание из каталога.
    pub model: &'static catalog::ModelFile,
    /// Каталог принадлежит `harbour-translate`.
    pub owned: bool,
    /// Все файлы каталога на месте (для своих — может быть недокачанный набор).
    pub complete: bool,
    /// Сколько байт занимает на диске.
    pub bytes: u64,
}

impl InstalledModel {
    /// Человеческий тип набора: распознавание, голос или перевод.
    pub fn kind(&self) -> &'static str {
        if catalog::is_stt_model(self.model.id) {
            "speech"
        } else if self.model.is_voice() {
            "voice"
        } else {
            "translation"
        }
    }
}

/// Порядок в списке настроек: сначала распознавание, затем голоса, затем
/// переводы. Внутри группы — по языкам.
fn installed_rank(model: &catalog::ModelFile) -> (u8, &'static str, &'static str) {
    let kind = if catalog::is_stt_model(model.id) {
        0
    } else if model.is_voice() {
        1
    } else {
        2
    };
    (kind, model.from, model.to)
}

/// Всё, что уже скачано (или взято из общего каталога). Недокачанные свои
/// каталоги тоже попадают в список, чтобы их можно было убрать.
pub fn installed_models() -> Vec<InstalledModel> {
    let own_root = models_dir();
    let shared = shared_models_dirs();
    let mut out = Vec::new();
    for model in catalog::ALL_MODELS {
        let own = own_root.join(model.id);
        if own.is_dir() {
            out.push(InstalledModel {
                model,
                owned: true,
                complete: model.is_complete_in(&own),
                bytes: path_size(&own),
            });
            continue;
        }
        if let Some(found) = model.locate(&shared) {
            out.push(InstalledModel {
                model,
                bytes: files_size(&found.files),
                owned: false,
                complete: true,
            });
        }
    }
    out.sort_by(|a, b| installed_rank(a.model).cmp(&installed_rank(b.model)));
    out
}

/// Удалить **свой** каталог модели. Общие модели `harbour-opencode` не
/// трогаем ни при каких обстоятельствах: если своего каталога нет — ошибка.
pub fn delete_owned_model(id: &str) -> Result<(), String> {
    let model = catalog::by_id(id).ok_or_else(|| format!("unknown set: {id}"))?;
    remove_model_dir(&models_dir(), model.id)
}

/// Удалить `<root>/<id>`, не выходя за пределы `root`.
fn remove_model_dir(root: &Path, id: &str) -> Result<(), String> {
    if id.is_empty() || id.contains('/') || id.contains('\\') || id == "." || id == ".." {
        return Err(format!("invalid set name: {id}"));
    }
    let dir = root.join(id);
    if dir.parent() != Some(root) {
        return Err(format!("invalid set path: {}", dir.display()));
    }
    let meta = match std::fs::symlink_metadata(&dir) {
        Ok(meta) => meta,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return Err(format!("set already deleted: {id}"));
        }
        Err(e) => return Err(format!("{}: {e}", dir.display())),
    };
    let result = if meta.is_dir() {
        std::fs::remove_dir_all(&dir)
    } else {
        // Свои модели — каталоги. Если на месте каталога оказалась ссылка или
        // файл, удаляем только сам объект, но не то, куда он указывает.
        std::fs::remove_file(&dir)
    };
    result.map_err(|e| format!("{}: {e}", dir.display()))
}

/// Размер каталога на диске (ссылки не разыменовываем).
fn path_size(path: &Path) -> u64 {
    let Ok(meta) = std::fs::symlink_metadata(path) else {
        return 0;
    };
    if meta.file_type().is_symlink() {
        return 0;
    }
    if meta.is_file() {
        return meta.len();
    }
    if !meta.is_dir() {
        return 0;
    }
    std::fs::read_dir(path)
        .map(|entries| {
            entries
                .filter_map(Result::ok)
                .map(|entry| path_size(&entry.path()))
                .sum()
        })
        .unwrap_or(0)
}

/// Размер конкретных файлов (для общих наборов, где каталог может содержать
/// и чужие файлы).
fn files_size(files: &[PathBuf]) -> u64 {
    files
        .iter()
        .filter_map(|path| std::fs::symlink_metadata(path).ok())
        .filter(|meta| meta.is_file())
        .map(|meta| meta.len())
        .sum()
}

/// Готовый каталог модели: свой, если модель полная, иначе общий
/// (`harbour-opencode`), иначе `None`.
pub fn find_model(id: &str) -> Option<PathBuf> {
    locate_model(id).map(|found| found.dir)
}

/// Найти модель целиком: каталог + пути всех файлов (первый — главный).
///
/// Совпадение по `id` — это частный случай: у общих моделей бывают другие
/// имена каталогов и файлов, они выписаны в [`catalog::ModelFile::shared`].
pub fn locate_model(id: &str) -> Option<catalog::ModelLocation> {
    let model = catalog::by_id(id)?;
    let root = models_dir();
    let found = model.locate(&model_search_dirs())?;
    if !found.dir.starts_with(&root) {
        note_shared_use(model, &found.dir);
    }
    Some(found)
}

/// Сказать в лог, что модель взята у другого приложения.
///
/// Один раз на модель за запуск: [`locate_model`] зовут и при проверке
/// «чего не хватает», и перед каждой фразой — иначе лог пухнет одинаковыми
/// строками.
fn note_shared_use(model: &'static catalog::ModelFile, dir: &Path) {
    static LOGGED: OnceLock<Mutex<HashSet<&'static str>>> = OnceLock::new();
    let logged = LOGGED.get_or_init(Default::default);
    let first = logged
        .lock()
        .map(|mut set| set.insert(model.id))
        .unwrap_or(true);
    if first {
        log::info!(
            "models: {} берём из общего каталога {}",
            model.id,
            dir.display()
        );
    }
}

/// Каталог кэша (`~/.cache/harbour-translate`): логи, запись и озвучка.
pub fn cache_dir() -> PathBuf {
    let base = std::env::var_os("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".cache")))
        .unwrap_or_else(|| PathBuf::from("/tmp"));
    base.join("harbour-translate")
}

/// Каталог настроек и истории (`~/.config/harbour-translate`).
pub fn config_dir() -> PathBuf {
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
        .unwrap_or_else(|| PathBuf::from("/tmp"));
    base.join("harbour-translate")
}

fn data_home() -> PathBuf {
    std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))
        .unwrap_or_else(|| PathBuf::from("/tmp"))
}

/// Файл с версией RPM (обновляется при установке пакета, не требует
/// пересборки Rust-кода при каждом изменении Release).
pub fn version_file() -> PathBuf {
    PathBuf::from("/usr/share/harbour-translate/version")
}

/// Каталог бинарников (whisper-cli, piper).
pub fn libexec_dir() -> PathBuf {
    if let Some(dir) = std::env::var_os("HT_LIBEXEC") {
        return PathBuf::from(dir);
    }
    PathBuf::from(LIBEXEC)
}

/// Каталог конкретной модели: свой, если она скачана, иначе общий
/// (`harbour-opencode`), иначе — путь, куда её надо скачать.
pub fn model_dir(id: &str) -> PathBuf {
    find_model(id).unwrap_or_else(|| models_dir().join(id))
}

/// Файл сохранённых диалогов (история живет рядом с настройками).
pub fn history_file() -> PathBuf {
    config_dir().join("chats.json")
}

/// Первый ли это запуск (нет сохранённых настроек).
pub fn is_first_run() -> bool {
    !config_dir().join("settings.json").is_file()
}

impl Settings {
    /// Прочитать настройки (или значения по умолчанию, если файла нет).
    pub fn load() -> Self {
        let path = config_dir().join("settings.json");
        let mut settings = match std::fs::read_to_string(&path) {
            Ok(text) => serde_json::from_str::<Self>(&text).unwrap_or_else(|e| {
                log::warn!("settings.json: {e}; беру значения по умолчанию");
                Settings::default()
            }),
            Err(_) => Settings::default(),
        };
        if !catalog::is_valid_pair(&settings.lang_a, &settings.lang_b) {
            log::warn!(
                "settings.json: неподдерживаемая пара {}-{}, беру по умолчанию",
                settings.lang_a,
                settings.lang_b
            );
            let (a, b) = suggested_languages();
            settings.lang_a = a;
            settings.lang_b = b;
        }
        if catalog::stt_model(&settings.stt_model).is_none() {
            log::warn!(
                "settings.json: неизвестная модель распознавания {}, беру {}",
                settings.stt_model,
                default_stt_model()
            );
            settings.stt_model = default_stt_model();
        }
        settings
    }

    /// Сохранить пару языков (только после проверки в каталоге).
    pub fn set_languages(&mut self, a: &str, b: &str) -> Result<(), String> {
        if !catalog::is_valid_pair(a, b) {
            return Err(format!("unsupported language pair: {a} — {b}"));
        }
        self.lang_a = a.to_string();
        self.lang_b = b.to_string();
        self.save()
    }

    /// Выбрать модель распознавания речи.
    pub fn set_stt_model(&mut self, id: &str) -> Result<(), String> {
        if catalog::stt_model(id).is_none() {
            return Err(format!("unsupported speech recognition model: {id}"));
        }
        self.stt_model = id.to_string();
        self.save()
    }

    /// Записать настройки через временный файл.
    pub fn save(&self) -> Result<(), String> {
        let dir = config_dir();
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let json = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        let path = dir.join("settings.json");
        let tmp = dir.join("settings.json.tmp");
        std::fs::write(&tmp, json).map_err(|e| e.to_string())?;
        std::fs::rename(&tmp, &path).map_err(|e| e.to_string())
    }

    /// Модели, нужные текущей паре языков ( whisper + перевод + два голоса ).
    pub fn required_models(&self) -> Vec<&'static catalog::ModelFile> {
        catalog::models_for_pair_with_stt(&self.lang_a, &self.lang_b, &self.stt_model)
    }

    /// Модели только для текстового перевода выбранной пары (без STT/голосов).
    pub fn required_text_models(&self, from: &str, to: &str) -> Vec<&'static catalog::ModelFile> {
        if !catalog::is_valid_pair(from, to) {
            return Vec::new();
        }
        catalog::models_for_text_pair(from, to)
    }

    /// Бинарь whisper-cli.
    pub fn whisper_bin(&self) -> PathBuf {
        libexec_dir().join("whisper-cli")
    }

    /// Каталог piper (там же `espeak-ng-data`).
    pub fn piper_home(&self) -> PathBuf {
        libexec_dir().join("piper")
    }

    /// Файл выбранной модели STT (свой или взятый из общего каталога).
    pub fn stt_file(&self) -> PathBuf {
        let model = catalog::stt_model(&self.stt_model).unwrap_or(&catalog::WHISPER_SMALL);
        let found = locate_model(model.id);
        if let Some(main) = found.as_ref().and_then(|f| f.main()) {
            return main.to_path_buf();
        }
        let dir = models_dir().join(model.id);
        match model.main_file() {
            Some(file) => dir.join(file.filename()),
            None => dir,
        }
    }

    /// Каталог модели перевода для одного шага маршрута.
    pub fn mt_dir(&self, from: &str, to: &str) -> Result<PathBuf, String> {
        let model = catalog::direct_model(from, to)
            .ok_or_else(|| format!("no translation model for {from} → {to}"))?;
        Ok(model_dir(model.id))
    }

    /// Голос piper: (каталог с бинарём, `.onnx`, `.onnx.json`).
    pub fn tts_paths(&self, lang: &str) -> Result<(PathBuf, PathBuf, PathBuf), String> {
        let voice =
            catalog::voice_for(lang).ok_or_else(|| format!("no voice for language {lang}"))?;
        if let Some(found) = locate_model(voice.id) {
            if let [onnx, json, ..] = found.files.as_slice() {
                return Ok((self.piper_home(), onnx.clone(), json.clone()));
            }
        }
        // Голоса нет — путь, куда его надо скачать (для сообщения). Имена
        // файлов выводятся из URL каталога, а не хардкодятся отдельно.
        let dir = models_dir().join(voice.id);
        let onnx = voice
            .files
            .first()
            .map(|file| dir.join(file.filename()))
            .ok_or_else(|| format!("voice {} has no files in catalog", voice.id))?;
        let json = voice
            .files
            .get(1)
            .map(|file| dir.join(file.filename()))
            .ok_or_else(|| format!("voice {} has no config in catalog", voice.id))?;
        Ok((self.piper_home(), onnx, json))
    }

    /// Чего не хватает для работы (человеческие имена файлов). Пусто — всё есть.
    ///
    /// Проверяем и бинарники, и **все** файлы моделей текущей пары: недокачанная
    /// модель должна выглядеть как «не хватает», а не как «файл битый».
    pub fn missing(&self) -> Vec<String> {
        let mut out = Vec::new();
        for bin in [self.whisper_bin(), self.piper_home().join("piper")] {
            if !bin.exists() {
                out.push(bin.display().to_string());
            }
        }
        for model in self.required_models() {
            if locate_model(model.id).is_some() {
                continue;
            }
            let dir = models_dir().join(model.id);
            for file in model.files {
                let path = dir.join(file.filename());
                if !path.exists() {
                    out.push(path.display().to_string());
                }
            }
        }
        out
    }
}

/// Создать каталог, если его нет (для кэша озвучки).
pub fn ensure_dir(path: impl AsRef<Path>) -> std::io::Result<()> {
    std::fs::create_dir_all(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_root(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("ht-settings-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn remove_model_dir_deletes_only_the_requested_child() {
        let root = temp_root("delete");
        let model = root.join("whisper-small");
        std::fs::create_dir_all(model.join("nested")).unwrap();
        std::fs::write(model.join("nested/model.bin"), b"data").unwrap();
        let keep = root.join("keep");
        std::fs::create_dir_all(&keep).unwrap();
        std::fs::write(keep.join("file"), b"keep").unwrap();

        assert_eq!(path_size(&model), 4);
        remove_model_dir(&root, "whisper-small").unwrap();
        assert!(!model.exists());
        assert!(keep.join("file").is_file());

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn installed_kind_recognizes_real_piper_voice_ids() {
        let item = |model| InstalledModel {
            model,
            owned: true,
            complete: true,
            bytes: 1,
        };
        assert_eq!(item(&catalog::WHISPER_SMALL).kind(), "speech");
        assert_eq!(item(&catalog::WHISPER_TINY_Q5).kind(), "speech");
        assert_eq!(item(&catalog::PIPER_RU_IRINA).kind(), "voice");
        assert_eq!(item(&catalog::OPUS_MT_RU_EN).kind(), "translation");
    }

    #[test]
    fn remove_model_dir_rejects_paths_outside_the_models_root() {
        let root = temp_root("traversal");
        let outside = root
            .parent()
            .unwrap()
            .join(format!("ht-settings-outside-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&outside);
        std::fs::create_dir_all(&outside).unwrap();
        std::fs::write(outside.join("file"), b"keep").unwrap();

        for id in ["", "..", ".", "../outside", "a/b", "a\\b"] {
            assert!(remove_model_dir(&root, id).is_err(), "id: {id}");
        }
        assert!(outside.join("file").is_file());

        let _ = std::fs::remove_dir_all(&outside);
        let _ = std::fs::remove_dir_all(&root);
    }
}
