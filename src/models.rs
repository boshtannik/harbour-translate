//! Скачивание моделей по ссылкам из [`catalog`].
//!
//! В RPM моделей нет (это сотни мегабайт): приложение качает их при первом
//! запуске в свой каталог `~/.local/share/harbour-translate/models/<id>/`.
//! Если модель уже лежит в общем каталоге `harbour-opencode` (по тому же `id`
//! или под чужим именем — см. `catalog::SharedCopy`) — не качаем ничего,
//! [`settings::find_model`] вернёт её оттуда.
//!
//! Размеры и имена файлов **не хардкодятся**: размер узнаётся из ответа
//! сервера (Content-Length), имя для локального пути — из URL. Даже если
//! апстрим обновит файл, приложение не сравнит его с устаревшей константой
//! из каталога.
//!
//! Качаем через системный `curl`: он есть в прошивке Sailfish, умеет https,
//! редиректы (HF отдаёт 302 на CDN) и докачку, и не тянет в сборку ни TLS,
//! ни `ring`, ни `tokio`.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::Duration;

use translator_core::catalog::{ModelFile, RemoteFile};

use crate::settings;

/// Сколько ждём между опросами размера файла (прогресс в UI).
const POLL: Duration = Duration::from_millis(250);
/// Сколько потоков одновременно опрашивают сервер (HEAD).
const PROBE_THREADS: usize = 8;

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
        format!("{}/{}", self.model.id, self.file.filename())
    }
}

/// Актуальные метаданные файла, полученные от сервера.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct RemoteInfo {
    /// Content-Length ответа; 0 — сервер не сообщил размер.
    pub bytes: u64,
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
            if !dir.join(file.filename()).exists() {
                out.push(Pending { model, file });
            }
        }
    }
    out
}

/// Недостающие файлы, сгруппированные по набору (для понятного списка в UI).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PendingSet {
    pub model: &'static ModelFile,
}

/// Сгруппировать недостающие файлы по наборам, сохранив порядок каталога.
pub fn pending_sets(models: &[&'static ModelFile]) -> Vec<PendingSet> {
    let mut out: Vec<PendingSet> = Vec::new();
    for item in pending(models) {
        if !out.iter().any(|set| set.model.id == item.model.id) {
            out.push(PendingSet { model: item.model });
        }
    }
    out
}

/// Узнать актуальные размеры файлов у сервера (HEAD, параллельно).
///
/// Размер не хардкодится в каталоге: его сообщает сам источник. Ошибка
/// отдельного запроса не фатальна — `bytes == 0` означает «размер
/// неизвестен», скачаем без контроля со стороны HEAD (проверим по заголовкам
/// самого GET).
pub fn probe(pending: &[Pending]) -> Vec<RemoteInfo> {
    let mut out = vec![RemoteInfo::default(); pending.len()];
    if pending.is_empty() {
        return out;
    }
    let urls: Vec<(usize, &'static str)> = pending
        .iter()
        .enumerate()
        .map(|(index, item)| (index, item.file.url))
        .collect();
    let chunk_size = ((urls.len() + PROBE_THREADS - 1) / PROBE_THREADS).max(1);
    let (tx, rx) = mpsc::channel();
    let mut handles = Vec::new();
    for chunk in urls.chunks(chunk_size) {
        let chunk: Vec<(usize, &'static str)> = chunk.to_vec();
        let tx = tx.clone();
        handles.push(std::thread::spawn(move || {
            for (index, url) in chunk {
                let _ = tx.send((index, probe_bytes(url)));
            }
        }));
    }
    drop(tx);
    for (index, bytes) in rx {
        out[index] = RemoteInfo { bytes };
    }
    for handle in handles {
        let _ = handle.join();
    }
    log::info!("models: probed {} remote file(s)", pending.len());
    out
}

/// Скачать всё недостающее. `on_progress` зовётся по ходу (не чаще `POLL`).
///
/// `infos` — результаты [`probe`] (актуальные размеры от сервера). Файл
/// качается в `<имя>.part` и переименовывается только после успешного
/// завершения curl; размер сверяется с Content-Length, который сообщил сам
/// сервер в ответ на GET, а не с константой из каталога.
pub fn download_all(
    pending: &[Pending],
    infos: &[RemoteInfo],
    mut on_progress: impl FnMut(&Pending, u64, u64),
) -> Result<(), String> {
    for (index, item) in pending.iter().enumerate() {
        let dir = settings::models_dir().join(item.model.id);
        std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        let target = dir.join(item.file.filename());
        if target.exists() {
            continue;
        }
        let announced = infos.get(index).map(|info| info.bytes).unwrap_or(0);
        log::info!(
            "models: downloading {} ({})",
            item.file.url,
            if announced > 0 {
                format!("{announced} B")
            } else {
                "size unknown".to_string()
            }
        );
        fetch(item, &target, announced, &mut on_progress)?;
        let size = std::fs::metadata(&target).map(|m| m.len()).unwrap_or(0);
        log::info!("models: ok {} ({size} B)", target.display());
    }
    Ok(())
}

/// Скачать один файл во временный `.part`, проверить и переименовать.
fn fetch(
    item: &Pending,
    target: &Path,
    probed: u64,
    on_progress: &mut impl FnMut(&Pending, u64, u64),
) -> Result<(), String> {
    let part = part_path(target);
    let headers_path = part.with_extension("headers");
    let _ = std::fs::remove_file(&headers_path);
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
            // Заголовки ответа (включая Content-Length) — во временный файл,
            // чтобы узнать актуальный размер именно этого GET.
            "-D",
        ])
        .arg(&headers_path)
        .arg("-o")
        .arg(&part)
        .arg(item.file.url)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("{CURL}: {e}"))?;

    let mut total = probed;
    loop {
        if let Ok(headers) = std::fs::read_to_string(&headers_path) {
            let len = parse_content_length(&headers);
            if len > 0 {
                total = len;
            }
        }
        let done = std::fs::metadata(&part).map(|m| m.len()).unwrap_or(0);
        let shown = if total > 0 { done.min(total) } else { done };
        on_progress(item, shown, total);
        match child.try_wait() {
            Ok(Some(status)) => {
                if !status.success() {
                    let _ = std::fs::remove_file(&part);
                    let _ = std::fs::remove_file(&headers_path);
                    return Err(format!(
                        "{}: curl exited with code {}",
                        item.file.filename(),
                        status.code().unwrap_or(-1)
                    ));
                }
                break;
            }
            Ok(None) => std::thread::sleep(POLL),
            Err(e) => {
                let _ = std::fs::remove_file(&part);
                let _ = std::fs::remove_file(&headers_path);
                return Err(format!("{}: {e}", item.file.filename()));
            }
        }
    }

    let announced = std::fs::read_to_string(&headers_path)
        .map(|headers| parse_content_length(&headers))
        .unwrap_or(0);
    let _ = std::fs::remove_file(&headers_path);
    let actual = std::fs::metadata(&part).map(|m| m.len()).unwrap_or(0);
    if announced > 0 && actual != announced {
        let _ = std::fs::remove_file(&part);
        return Err(format!(
            "{}: got {actual} B, server announced {announced} B",
            item.file.filename()
        ));
    }
    on_progress(item, actual, if announced > 0 { announced } else { total });
    std::fs::rename(&part, target).map_err(|e| format!("{}: {e}", target.display()))
}

/// Размер файла из заголовков ответа: Content-Length последнего ответа
/// (редиректы выше по списку сбрасываются на каждой строке `HTTP/`).
fn parse_content_length(headers: &str) -> u64 {
    let mut length = 0u64;
    for line in headers.lines() {
        if line.starts_with("HTTP/") {
            length = 0;
            continue;
        }
        if let Some((name, value)) = line.split_once(':') {
            if name.trim().eq_ignore_ascii_case("content-length") {
                length = value.trim().parse().unwrap_or(0);
            }
        }
    }
    length
}

/// Спросить у сервера Content-Length через HEAD; 0 — не удалось узнать.
fn probe_bytes(url: &str) -> u64 {
    let output = Command::new(CURL)
        .args([
            "-L",
            "--head",
            "--fail",
            "--silent",
            "--show-error",
            "--connect-timeout",
            "15",
            "--max-time",
            "45",
        ])
        .arg(url)
        .stdin(Stdio::null())
        .output();
    match output {
        Ok(output) if output.status.success() => {
            parse_content_length(&String::from_utf8_lossy(&output.stdout))
        }
        Ok(output) => {
            log::warn!(
                "models: HEAD failed for {url}: {}",
                String::from_utf8_lossy(&output.stderr).trim()
            );
            0
        }
        Err(e) => {
            log::warn!("models: HEAD failed for {url}: {e}");
            0
        }
    }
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
            file: &WHISPER_SMALL.files[0],
        };
        assert_eq!(item.label(), "whisper-small/ggml-small.bin");
    }

    #[test]
    fn content_length_is_taken_from_the_last_response() {
        let headers = "HTTP/2 302\r\ncontent-length: 1068\r\nlocation: x\r\n\r\n\
                       HTTP/2 200\r\nContent-Type: application/octet-stream\r\n\
                       Content-Length: 63201294\r\n\r\n";
        assert_eq!(parse_content_length(headers), 63_201_294);
    }

    #[test]
    fn missing_content_length_means_unknown_size() {
        let headers = "HTTP/2 302\r\ncontent-length: 500\r\n\r\nHTTP/2 200\r\ntransfer-encoding: chunked\r\n\r\n";
        assert_eq!(parse_content_length(headers), 0);
    }
}
