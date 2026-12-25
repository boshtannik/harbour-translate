//! Скачивание моделей по ссылкам из [`catalog`].
//!
//! В RPM моделей нет (это сотни мегабайт): приложение качает их при первом
//! запуске в свой каталог `~/.local/share/harbour-translate/models/<id>/`.
//! Если модель уже лежит в общем каталоге `harbour-opencode` (по тому же `id`
//! или под чужим именем — см. `catalog::SharedCopy`) — не качаем ничего,
//! [`settings::find_model`] вернёт её оттуда.
//!
//! Качаем через системный `curl`: он есть в прошивке Sailfish, умеет https,
//! редиректы (HF отдаёт 302 на CDN) и докачку, и не тянет в сборку ни TLS,
//! ни `ring`, ни `tokio`.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

use translator_core::catalog::{ModelFile, RemoteFile};

use crate::settings;

/// Сколько ждём между опросами размера файла (прогресс в UI).
const POLL: Duration = Duration::from_millis(250);

/// Файл, которого не хватает: модель + конкретный файл каталога.
#[derive(Debug, Clone, Copy)]
pub struct Pending {
    /// Модель каталога.
    pub model: &'static ModelFile,
    /// Файл модели, который надо скачать.
    pub file: &'static RemoteFile,
}

impl Pending {
    /// Подпись для UI: `<id модели>/<имя файла>`.
    pub fn label(&self) -> String {
        format!("{}/{}", self.model.id, self.file.filename)
    }
}

/// Что надо докачать, чтобы всё заработало.
///
/// Модель, найденная в общем каталоге, не качается вообще: даже отсутствующие
/// мелочи (spm/vocab) берём на месте.
pub fn pending(models: &[&'static ModelFile]) -> Vec<Pending> {
    let mut out = Vec::new();
    for &model in models {
        if settings::find_model(model.id).is_some() {
            continue;
        }
        let dir = settings::models_dir().join(model.id);
        for file in model.files {
            if !dir.join(file.filename).exists() {
                out.push(Pending { model, file });
            }
        }
    }
    out
}

/// Суммарный объём того, что надо докачать, в байтах.
pub fn pending_bytes(pending: &[Pending]) -> u64 {
    pending.iter().map(|p| p.file.bytes).sum()
}

/// Недостающие файлы, сгруппированные по набору (для понятного списка в UI).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PendingSet {
    pub model: &'static ModelFile,
    /// Сколько байт ещё надо скачать для этого набора.
    pub bytes: u64,
}

/// Сгруппировать недостающие файлы по наборам, сохранив порядок каталога.
pub fn pending_sets(models: &[&'static ModelFile]) -> Vec<PendingSet> {
    let mut out: Vec<PendingSet> = Vec::new();
    for item in pending(models) {
        if let Some(existing) = out.iter_mut().find(|set| set.model.id == item.model.id) {
            existing.bytes += item.file.bytes;
        } else {
            out.push(PendingSet {
                model: item.model,
                bytes: item.file.bytes,
            });
        }
    }
    out
}

/// Скачать всё недостающее. `on_progress` зовётся по ходу (не чаще `POLL`).
///
/// Файл качается в `<имя>.part` и переименовывается только после успешной
/// проверки размера: недокачанный файл не должен выглядеть как готовый.
pub fn download_all(
    pending: &[Pending],
    mut on_progress: impl FnMut(&Pending, u64, u64),
) -> Result<(), String> {
    for item in pending {
        let dir = settings::models_dir().join(item.model.id);
        std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        let target = dir.join(item.file.filename);
        if target.exists() {
            continue;
        }
        log::info!(
            "models: downloading {} ({} B)",
            item.file.url,
            item.file.bytes
        );
        fetch(item, &target, &mut on_progress)?;
        let size = std::fs::metadata(&target).map(|m| m.len()).unwrap_or(0);
        if item.file.bytes > 0 && size != item.file.bytes {
            let _ = std::fs::remove_file(&target);
            return Err(format!(
                "{}: got {size} B, expected {} B",
                item.file.filename, item.file.bytes
            ));
        }
        log::info!("models: ok {} ({size} B)", target.display());
    }
    Ok(())
}

/// Скачать один файл во временный `.part`, затем переименовать.
fn fetch(
    item: &Pending,
    target: &Path,
    on_progress: &mut impl FnMut(&Pending, u64, u64),
) -> Result<(), String> {
    let part = part_path(target);
    let mut child = Command::new(CURL)
        .args([
            // -L: HF редиректит на CDN, без этого придёт пустой ответ.
            "-L",
            "--fail",
            "--silent",
            "--show-error",
            "--retry",
            "3",
            "--connect-timeout",
            "20",
            // Не висим вечно, если сеть пропала на середине.
            "--speed-limit",
            "1024",
            "--speed-time",
            "60",
            "-o",
        ])
        .arg(&part)
        .arg(item.file.url)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("{CURL}: {e}"))?;

    let total = item.file.bytes;
    loop {
        let done = std::fs::metadata(&part).map(|m| m.len()).unwrap_or(0);
        on_progress(item, done.min(total), total);
        match child.try_wait() {
            Ok(Some(status)) => {
                if !status.success() {
                    let _ = std::fs::remove_file(&part);
                    return Err(format!(
                        "{}: curl exited with code {}",
                        item.file.filename,
                        status.code().unwrap_or(-1)
                    ));
                }
                break;
            }
            Ok(None) => std::thread::sleep(POLL),
            Err(e) => {
                let _ = std::fs::remove_file(&part);
                return Err(format!("{}: {e}", item.file.filename));
            }
        }
    }
    on_progress(item, total, total);
    std::fs::rename(&part, target).map_err(|e| format!("{}: {e}", target.display()))
}

/// Путь временного файла: `model.safetensors` → `model.safetensors.part`.
fn part_path(target: &Path) -> PathBuf {
    let mut name = target
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    name.push_str(".part");
    target.with_file_name(name)
}

/// Системный curl (есть в прошивке Sailfish, как `/usr/bin/parec`).
const CURL: &str = "/usr/bin/curl";

#[cfg(test)]
mod tests {
    use super::*;
    use translator_core::catalog::WHISPER_SMALL;

    #[test]
    fn part_file_keeps_directory() {
        let p = part_path(Path::new("/tmp/models/x/model.bin"));
        assert_eq!(p, Path::new("/tmp/models/x/model.bin.part"));
    }

    #[test]
    fn label_names_model_and_file() {
        let item = Pending {
            model: &WHISPER_SMALL,
            file: WHISPER_SMALL.files[0],
        };
        assert_eq!(item.label(), "whisper-small/ggml-small.bin");
    }
}
