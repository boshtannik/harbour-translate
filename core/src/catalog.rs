//! Каталог моделей и поддерживаемых языков.
//!
//! Приложение не содержит моделей в RPM: каталог описывает **что** нужно, а
//! скачивание живёт в UI-слое (`src/models.rs`). Модели кладутся в
//! `~/.local/share/harbour-translate/models/<id>/`, но если такая же модель уже
//! есть в `harbour-opencode` — берём её оттуда и не качаем второй раз.
//!
//! **Ссылки на Hugging Face закреплены на коммите (`resolve/<sha>/`), а не на
//! ветке `main`.** Ветка `main` у апстримов меняется: `rhasspy/piper-voices`
//! переобучает и заменяет голоса (7.12.2026 переобучен `ru_RU-irina`,
//! 20–24.12.2026 — `el`, `fr`, `es`), а новые голоса (piper 1.5.0 с
//! многокодовыми фонемами) роняют встроенный piper 1.2.0. Тест
//! `catalog_urls_are_pinned_to_revisions` не даст вернуть `main`.
//!
//! В каталоге **нет захардкоженных размеров и имён файлов**: только URL.
//! Размер берётся из ответа сервера (Content-Length), имя для локального
//! пути — из URL. Поэтому даже если источник поменяет файл, приложение не
//! сравнит его с устаревшей константой. При обновлении ревизии проверяйте
//! совместимость голосов с piper 1.2.0.
//!
//! Языки **не заданы парой в коде**: `supported_languages()` — это список
//! языков, для которых есть голос и маршрут перевода. Пользователь выбирает
//! любые два; `translation_route()` строит цепочку (при необходимости через
//! pivot-язык) и возвращает список переходов.

use std::path::{Path, PathBuf};

/// Промежуточный язык перевода. Пользователю он не показывается.
pub const PIVOT_LANG: &str = "en";

/// Язык, доступный пользователю в списке выбора.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Language {
    /// Код языка (`ru`, `fr`, …) — передаётся в STT/MT/TTS.
    pub code: &'static str,
    /// Название на самом языке — подпись кнопки и пункта списка.
    pub name: &'static str,
}

/// Языки, для которых в каталоге есть всё необходимое.
///
/// Список не «пара spouses»: это перечисление деталей реализации. Добавить
/// язык — значит положить в каталог голос и модель(и) перевода; UI подхватит
/// его автоматически из [`supported_languages`].
pub const SUPPORTED_LANGUAGES: &[Language] = &[
    Language {
        code: "ru",
        name: "Русский",
    },
    Language {
        code: "en",
        name: "English",
    },
    Language {
        code: "fr",
        name: "Français",
    },
    Language {
        code: "de",
        name: "Deutsch",
    },
    Language {
        code: "es",
        name: "Español",
    },
    Language {
        code: "nl",
        name: "Nederlands",
    },
    Language {
        code: "el",
        name: "Ελληνικά",
    },
];

/// Все поддерживаемые языки.
pub fn supported_languages() -> &'static [Language] {
    SUPPORTED_LANGUAGES
}

/// Название языка для UI; пустая строка, если язык неизвестен.
pub fn language_name(code: &str) -> &'static str {
    SUPPORTED_LANGUAGES
        .iter()
        .find(|l| l.code == code)
        .map(|l| l.name)
        .unwrap_or("")
}

/// Язык поддерживается (есть голос и два направления перевода).
pub fn is_supported_language(code: &str) -> bool {
    if voice_for(code).is_none() {
        return false;
    }
    code == PIVOT_LANG
        || (direct_model(code, PIVOT_LANG).is_some() && direct_model(PIVOT_LANG, code).is_some())
}

/// Пара пригодна для чата: языки различны и перевод работает в обе стороны.
pub fn is_valid_pair(a: &str, b: &str) -> bool {
    a != b
        && is_supported_language(a)
        && is_supported_language(b)
        && !translation_route(a, b).is_empty()
        && !translation_route(b, a).is_empty()
}

/// Файл модели, который надо скачать.
///
/// В каталоге хранится **только URL**: размер и имя файла не хардкодятся.
/// Актуальный размер узнаётся у сервера при скачивании (Content-Length), а
/// имя для локального пути выводится из URL (на HF совпадает с именем в
/// `Content-Disposition`). URL закреплены на коммитах апстрима, чтобы
/// содержимое не менялось под ногами.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RemoteFile {
    /// Откуда качать.
    pub url: &'static str,
}

impl RemoteFile {
    /// Имя файла для локального каталога — последний сегмент пути URL
    /// (без query и fragment).
    pub fn filename(&self) -> &'static str {
        let path = self
            .url
            .split(|c| c == '?' || c == '#')
            .next()
            .unwrap_or(self.url);
        path.rsplit('/').next().unwrap_or(path)
    }
}

/// Те же по назначению файлы, но под чужими именами.
///
/// Нужно, чтобы не качать второй раз то, что уже лежит в общем каталоге
/// `harbour-opencode`: там whisper называется иначе. Такую копию читаем
/// **только на месте** и никогда не изменяем.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SharedCopy {
    /// Подкаталог в общем каталоге моделей.
    pub dir: &'static str,
    /// Имя файла внутри него.
    pub filename: &'static str,
}

/// Модель из каталога.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ModelFile {
    /// Идентификатор (он же имя каталога на диске).
    pub id: &'static str,
    /// Человеческое название для UI.
    pub title: &'static str,
    /// Язык источника (`"ru"`), либо `""` для многоязычных.
    pub from: &'static str,
    /// Язык цели (`"en"`), либо `""`.
    pub to: &'static str,
    /// Лицензия модели.
    pub license: &'static str,
    /// Все файлы модели. Первый — главный: по нему видно, что модель на месте.
    pub files: &'static [RemoteFile],
    /// Как та же модель называется в общих каталогах других приложений.
    pub shared: &'static [SharedCopy],
}

impl ModelFile {
    /// Это голос для озвучки, а не модель перевода/распознавания.
    ///
    /// У piper-голоса совпадают языки источника и цели (`ru_RU-irina`),
    /// поэтому нельзя проверять только префикс `piper-`: реальные id голосов
    /// выглядят как `ru_RU-irina-medium`.
    pub fn is_voice(&self) -> bool {
        !self.from.is_empty() && self.from == self.to
    }

    /// Главный файл: по нему проверяем, что модель скачана.
    pub fn main_file(&self) -> Option<&'static RemoteFile> {
        self.files.first()
    }

    /// Все файлы модели лежат в `dir`.
    pub fn is_complete_in(&self, dir: &Path) -> bool {
        self.files.iter().all(|f| dir.join(f.filename()).is_file())
    }

    /// Найти модель в каталогах-кандидатах.
    ///
    /// Порядок: сначала свой каталог (`roots[0]`, имя — [`ModelFile::id`]),
    /// потом общие — там модель может называться иначе (см. [`SharedCopy`]).
    /// Модель считается найденной, только если на месте **все** файлы: иначе
    /// недокачанный каталог маскировал бы необходимость скачивания.
    pub fn locate(&self, roots: &[PathBuf]) -> Option<ModelLocation> {
        for root in roots {
            let dir = root.join(self.id);
            if self.is_complete_in(&dir) {
                return Some(ModelLocation {
                    dir: dir.clone(),
                    files: self.files.iter().map(|f| dir.join(f.filename())).collect(),
                });
            }
        }
        // Чужие имена: в общем каталоге модель лежит под другим именем каталога
        // и/или файла (`harbour-opencode` переименовывает свои модели).
        for root in roots {
            for copy in self.shared {
                let dir = root.join(copy.dir);
                if !dir.join(copy.filename).is_file() {
                    continue;
                }
                let files: Vec<PathBuf> = self
                    .files
                    .iter()
                    .map(|f| {
                        if Some(f.filename()) == self.main_file().map(|m| m.filename()) {
                            dir.join(copy.filename)
                        } else {
                            dir.join(f.filename())
                        }
                    })
                    .collect();
                if files.iter().all(|p| p.is_file()) {
                    return Some(ModelLocation { dir, files });
                }
            }
        }
        None
    }
}

/// Где нашлась модель: каталог и пути всех её файлов в порядке каталога
/// (первый — главный).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModelLocation {
    /// Каталог модели (свой или общий — только чтение).
    pub dir: PathBuf,
    /// Пути файлов модели; `files()[0]` — главный файл.
    pub files: Vec<PathBuf>,
}

impl ModelLocation {
    /// Главный файл модели.
    pub fn main(&self) -> Option<&Path> {
        self.files.first().map(|p| p.as_path())
    }
}

/// Создать описание компактной OPUS-MT модели из HF-слага.
///
/// У всех `opus-mt_tiny_*` в апстриме лежит `model.safetensors`, config и
/// три файла токенизатора. `$rev` — закреплённый коммит репозитория на
/// Hugging Face (не `main`, см. шапку модуля); размеры файлов не храним —
/// их сообщает сервер при скачивании.
macro_rules! opus_tiny {
    ($name:ident, $id:literal, $title:literal, $from:literal, $to:literal,
     $slug:literal, $rev:literal) => {
        pub const $name: ModelFile = ModelFile {
            id: $id,
            title: $title,
            from: $from,
            to: $to,
            license: concat!("CC-BY-4.0 (Helsinki-NLP/", $slug, ")"),
            files: &[
                RemoteFile {
                    url: concat!(
                        "https://huggingface.co/Helsinki-NLP/",
                        $slug,
                        "/resolve/",
                        $rev,
                        "/model.safetensors"
                    ),
                },
                RemoteFile {
                    url: concat!(
                        "https://huggingface.co/Helsinki-NLP/",
                        $slug,
                        "/resolve/",
                        $rev,
                        "/config.json"
                    ),
                },
                RemoteFile {
                    url: concat!(
                        "https://huggingface.co/Helsinki-NLP/",
                        $slug,
                        "/resolve/",
                        $rev,
                        "/source.spm"
                    ),
                },
                RemoteFile {
                    url: concat!(
                        "https://huggingface.co/Helsinki-NLP/",
                        $slug,
                        "/resolve/",
                        $rev,
                        "/target.spm"
                    ),
                },
                RemoteFile {
                    url: concat!(
                        "https://huggingface.co/Helsinki-NLP/",
                        $slug,
                        "/resolve/",
                        $rev,
                        "/vocab.json"
                    ),
                },
            ],
            shared: &[],
        };
    };
}

/// OPUS-MT ru→en (Marian) в safetensors.
///
/// Веса — `Helsinki-NLP/opus-mt-ru-en` (CC-BY-4.0). У апстрима лежит только
/// `pytorch_model.bin` в legacy-формате (не zip), который candle не читает,
/// поэтому берём независимую safetensors-конвертацию той же модели
/// (`AiratNazmiev/Helsinki-NLP-opus-mt-ru-en-model`, config совпадает
/// побайтово с апстримом). Токенизаторы (`source.spm`, `target.spm`,
/// `vocab.json`) — прямо из апстрима. Ссылки закреплены на коммитах.
pub const OPUS_MT_RU_EN: ModelFile = ModelFile {
    id: "opus-mt-ru-en",
    title: "OPUS-MT ru → en",
    from: "ru",
    to: "en",
    license: "CC-BY-4.0 (Helsinki-NLP/opus-mt-ru-en)",
    files: &[
        RemoteFile {
            url: "https://huggingface.co/AiratNazmiev/Helsinki-NLP-opus-mt-ru-en-model/resolve/d06f6cde0445ff2fcf95307e54890277b4a7db39/model.safetensors",
        },
        RemoteFile {
            url: "https://huggingface.co/AiratNazmiev/Helsinki-NLP-opus-mt-ru-en-model/resolve/d06f6cde0445ff2fcf95307e54890277b4a7db39/config.json",
        },
        RemoteFile {
            url: "https://huggingface.co/Helsinki-NLP/opus-mt-ru-en/resolve/fbd6dc73284f95536648512cc21d57f19191961a/source.spm",
        },
        RemoteFile {
            url: "https://huggingface.co/Helsinki-NLP/opus-mt-ru-en/resolve/fbd6dc73284f95536648512cc21d57f19191961a/target.spm",
        },
        RemoteFile {
            url: "https://huggingface.co/Helsinki-NLP/opus-mt-ru-en/resolve/fbd6dc73284f95536648512cc21d57f19191961a/vocab.json",
        },
    ],
    shared: &[],
};

/// Whisper (whisper.cpp, многоязычный) — распознавание речи.
///
/// `small` выбран компромиссом: `base` путает русские падежи и имена, `medium`
/// на Xperia 10 IV заметно медленнее. Модель MIT (whisper.cpp), веса — MIT
/// (OpenAI Whisper).
///
/// Если в общем каталоге `harbour-opencode` уже лежит FUTO-модель
/// (`multilang_whisper_futo_multilingual244`), берём её и ничего не качаем:
/// это тот же whisper, только fine-tune. Ради этого — [`SharedCopy`].
pub const WHISPER_SMALL: ModelFile = ModelFile {
    id: "whisper-small",
    title: "Whisper small (full, multilingual)",
    from: "",
    to: "",
    license: "MIT (OpenAI Whisper / whisper.cpp)",
    files: &[RemoteFile {
        url: "https://huggingface.co/ggerganov/whisper.cpp/resolve/5359861c739e955e79d9a303bcbc70fb988958b1/ggml-small.bin",
    }],
    shared: &[SharedCopy {
        dir: "multilang_whisper_futo_multilingual244",
        filename: "voice-input-multilingual-244.bin",
    }],
};

/// Compact multilingual Whisper models. Quantized files are much smaller and
/// faster to download/run on the phone while keeping the same API.
pub const WHISPER_TINY_Q5: ModelFile = ModelFile {
    id: "whisper-tiny-q5_1",
    title: "Whisper tiny (fast, multilingual)",
    from: "",
    to: "",
    license: "MIT (OpenAI Whisper / whisper.cpp)",
    files: &[RemoteFile {
        url: "https://huggingface.co/ggerganov/whisper.cpp/resolve/5359861c739e955e79d9a303bcbc70fb988958b1/ggml-tiny-q5_1.bin",
    }],
    shared: &[],
};

pub const WHISPER_BASE_Q5: ModelFile = ModelFile {
    id: "whisper-base-q5_1",
    title: "Whisper base (compact, multilingual)",
    from: "",
    to: "",
    license: "MIT (OpenAI Whisper / whisper.cpp)",
    files: &[RemoteFile {
        url: "https://huggingface.co/ggerganov/whisper.cpp/resolve/5359861c739e955e79d9a303bcbc70fb988958b1/ggml-base-q5_1.bin",
    }],
    shared: &[],
};

pub const WHISPER_SMALL_Q5: ModelFile = ModelFile {
    id: "whisper-small-q5_1",
    title: "Whisper small Q5 (recommended, multilingual)",
    from: "",
    to: "",
    license: "MIT (OpenAI Whisper / whisper.cpp)",
    files: &[RemoteFile {
        url: "https://huggingface.co/ggerganov/whisper.cpp/resolve/5359861c739e955e79d9a303bcbc70fb988958b1/ggml-small-q5_1.bin",
    }],
    shared: &[],
};

pub const WHISPER_MEDIUM_Q5: ModelFile = ModelFile {
    id: "whisper-medium-q5_0",
    title: "Whisper medium Q5 (best quality, slower)",
    from: "",
    to: "",
    license: "MIT (OpenAI Whisper / whisper.cpp)",
    files: &[RemoteFile {
        url: "https://huggingface.co/ggerganov/whisper.cpp/resolve/5359861c739e955e79d9a303bcbc70fb988958b1/ggml-medium-q5_0.bin",
    }],
    shared: &[],
};

/// All selectable speech-recognition (STT) models, fastest/lightest first.
pub const STT_MODELS: &[ModelFile] = &[
    WHISPER_TINY_Q5,
    WHISPER_BASE_Q5,
    WHISPER_SMALL_Q5,
    WHISPER_SMALL,
    WHISPER_MEDIUM_Q5,
];

/// Look up a selectable speech-recognition model by id.
pub fn stt_model(id: &str) -> Option<&'static ModelFile> {
    STT_MODELS.iter().find(|model| model.id == id)
}

/// Whether `id` is one of the speech-recognition models.
pub fn is_stt_model(id: &str) -> bool {
    stt_model(id).is_some()
}

/// Создать описание piper-голоса из HF-пути.
///
/// Все голоса закреплены на снимке `rhasspy/piper-voices` от 06.12.2026
/// (`b9110752…`) — последнем до переобучения `ru_RU-irina`. Голоса,
/// переобученные позже, собраны для piper 1.5.0 (многокодовые фонемы в
/// `phoneme_id_map`) и роняют встроенный piper 1.2.0. Имя и размер файлов не
/// хардкодятся: `.onnx` задаёт путь, `.onnx.json` — стандартная пара голоса.
macro_rules! piper_voice {
    ($name:ident, $id:literal, $title:literal, $from:literal,
     $license:literal, $path:literal, $onnx:literal) => {
        pub const $name: ModelFile = ModelFile {
            id: $id,
            title: $title,
            from: $from,
            to: $from,
            license: $license,
            files: &[
                RemoteFile {
                    url: concat!(
                        "https://huggingface.co/rhasspy/piper-voices/resolve/b9110752e0ab85cfcf6fc4606b9a08df4c5c1c25/",
                        $path,
                        "/",
                        $onnx
                    ),
                },
                RemoteFile {
                    url: concat!(
                        "https://huggingface.co/rhasspy/piper-voices/resolve/b9110752e0ab85cfcf6fc4606b9a08df4c5c1c25/",
                        $path,
                        "/",
                        $onnx,
                        ".json"
                    ),
                },
            ],
            shared: &[],
        };
    };
}

// Английский голос piper. `lessac` совместим с piper 1.2 (одни codepoint-ключи).
piper_voice!(
    PIPER_EN_LESSAC,
    "en_US-lessac-medium",
    "Piper en_US lessac (medium)",
    "en",
    "см. MODEL_CARD голоса (Blizzard 2013, некоммерческое использование)",
    "en/en_US/lessac/medium",
    "en_US-lessac-medium.onnx"
);

// Русский голос piper (`irina/medium`, совместим с piper 1.2).
piper_voice!(
    PIPER_RU_IRINA,
    "ru_RU-irina-medium",
    "Piper ru_RU irina (medium)",
    "ru",
    "см. MODEL_CARD голоса (RHVoice, лицензия не указана)",
    "ru/ru_RU/irina/medium",
    "ru_RU-irina-medium.onnx"
);

// Французский голос piper (`gilles/low`, совместим с piper 1.2).
piper_voice!(
    PIPER_FR_GILLES,
    "fr_FR-gilles-low",
    "Piper fr_FR gilles (low)",
    "fr",
    "CC0 (Kaggle French single-speaker speech dataset)",
    "fr/fr_FR/gilles/low",
    "fr_FR-gilles-low.onnx"
);

// Немецкий голос piper. `mls/medium` совместим с piper 1.2, но говорит втрижды
// медленнее обычного, поэтому используется `thorsten/high` (тоже без дифтонгов
// в phoneme_id_map, piper_version 1.0.0): на той же фразе ~3.5 с вместо ~10 с.
piper_voice!(
    PIPER_DE_THORSTEN,
    "de_DE-thorsten-high",
    "Piper de_DE thorsten (high)",
    "de",
    "CC0 (Thorsten-Voice, см. MODEL_CARD голоса)",
    "de/de_DE/thorsten/high",
    "de_DE-thorsten-high.onnx"
);

// Испанский голос piper. `mls_10246/low` растягивает фразу до ~12 с;
// `carlfm/x_low` совместим с piper 1.2 и говорит с обычной скоростью (~3 с).
piper_voice!(
    PIPER_ES_CARLFM,
    "es_ES-carlfm-x_low",
    "Piper es_ES carlfm (x_low)",
    "es",
    "Public domain (carlfm01/my-speech-datasets)",
    "es/es_ES/carlfm/x_low",
    "es_ES-carlfm-x_low.onnx"
);

// Голландский голос piper (`mls/medium` — без дифтонгов в phoneme_id_map).
piper_voice!(
    PIPER_NL_MLS,
    "nl_NL-mls-medium",
    "Piper nl_NL mls (medium)",
    "nl",
    "CC-BY-4.0 (OpenSLR 94)",
    "nl/nl_NL/mls/medium",
    "nl_NL-mls-medium.onnx"
);

// Греческий голос piper (`rapunzelina/medium`).
piper_voice!(
    PIPER_EL_RAPUNZELINA,
    "el_GR-rapunzelina-medium",
    "Piper el_GR rapunzelina (medium)",
    "el",
    "CC0 (Greek single-speaker speech dataset)",
    "el/el_GR/rapunzelina/medium",
    "el_GR-rapunzelina-medium.onnx"
);

// Компактные модели перевода. Прямое направление используется, если есть;
// иначе `translation_route` собирает цепочку через английский.

opus_tiny!(
    OPUS_MT_TINY_EN_FR,
    "opus-mt-tiny-en-fr",
    "OPUS-MT tiny en → fr",
    "en",
    "fr",
    "opus-mt_tiny_eng-fra",
    "76f52e3bfce7d580e49dc69508c6c06c9c8fc562"
);
opus_tiny!(
    OPUS_MT_TINY_FR_EN,
    "opus-mt-tiny-fr-en",
    "OPUS-MT tiny fr → en",
    "fr",
    "en",
    "opus-mt_tiny_fra-eng",
    "2e635daccd920c96ead1e72aa7601595022317ee"
);
opus_tiny!(
    OPUS_MT_TINY_EN_RU,
    "opus-mt-tiny-en-ru",
    "OPUS-MT tiny en → ru",
    "en",
    "ru",
    "opus-mt_tiny_eng-rus",
    "3172938c8acb3f54ab522db1aaca1f12bf168322"
);
opus_tiny!(
    OPUS_MT_TINY_DE_EN,
    "opus-mt-tiny-de-en",
    "OPUS-MT tiny de → en",
    "de",
    "en",
    "opus-mt_tiny_deu-eng",
    "d120fdfccd7ba4fadabdc8aba72b86acd473e2b2"
);
opus_tiny!(
    OPUS_MT_TINY_EN_DE,
    "opus-mt-tiny-en-de",
    "OPUS-MT tiny en → de",
    "en",
    "de",
    "opus-mt_tiny_eng-deu",
    "e17f484673f8c5a3e665b8f9e62ef69d0358b67d"
);
opus_tiny!(
    OPUS_MT_TINY_ES_EN,
    "opus-mt-tiny-es-en",
    "OPUS-MT tiny es → en",
    "es",
    "en",
    "opus-mt_tiny_spa-eng",
    "ca15fbd0a8412a473b95e010ad54429a7a34a7ba"
);
opus_tiny!(
    OPUS_MT_TINY_EN_ES,
    "opus-mt-tiny-en-es",
    "OPUS-MT tiny en → es",
    "en",
    "es",
    "opus-mt_tiny_eng-spa",
    "691fd47381a57d0de256a0e0b201bd83d1f48ba0"
);
opus_tiny!(
    OPUS_MT_TINY_NL_EN,
    "opus-mt-tiny-nl-en",
    "OPUS-MT tiny nl → en",
    "nl",
    "en",
    "opus-mt_tiny_nld-eng",
    "1d00eacd4a5d93382a60444a4c0f0d2ab46c9ddc"
);
opus_tiny!(
    OPUS_MT_TINY_EN_NL,
    "opus-mt-tiny-en-nl",
    "OPUS-MT tiny en → nl",
    "en",
    "nl",
    "opus-mt_tiny_eng-nld",
    "c3303dc1c7a7aa1e622579013b5982dd87af53f0"
);
opus_tiny!(
    OPUS_MT_TINY_EL_EN,
    "opus-mt-tiny-el-en",
    "OPUS-MT tiny el → en",
    "el",
    "en",
    "opus-mt_tiny_ell-eng",
    "beff0d92479a72deff22f722ab28efa81d2ac8a9"
);
opus_tiny!(
    OPUS_MT_TINY_EN_EL,
    "opus-mt-tiny-en-el",
    "OPUS-MT tiny en → el",
    "en",
    "el",
    "opus-mt_tiny_eng-ell",
    "b32272cc8b550c78e77948c2621c06b84f382a82"
);

/// Все модели каталога (для `by_id` и загрузки).
pub const ALL_MODELS: &[ModelFile] = &[
    WHISPER_TINY_Q5,
    WHISPER_BASE_Q5,
    WHISPER_SMALL_Q5,
    WHISPER_SMALL,
    WHISPER_MEDIUM_Q5,
    OPUS_MT_RU_EN,
    PIPER_EN_LESSAC,
    PIPER_RU_IRINA,
    PIPER_FR_GILLES,
    PIPER_DE_THORSTEN,
    PIPER_ES_CARLFM,
    PIPER_NL_MLS,
    PIPER_EL_RAPUNZELINA,
    OPUS_MT_TINY_EN_FR,
    OPUS_MT_TINY_FR_EN,
    OPUS_MT_TINY_EN_RU,
    OPUS_MT_TINY_DE_EN,
    OPUS_MT_TINY_EN_DE,
    OPUS_MT_TINY_ES_EN,
    OPUS_MT_TINY_EN_ES,
    OPUS_MT_TINY_NL_EN,
    OPUS_MT_TINY_EN_NL,
    OPUS_MT_TINY_EL_EN,
    OPUS_MT_TINY_EN_EL,
];

/// Модель каталога по идентификатору.
pub fn by_id(id: &str) -> Option<&'static ModelFile> {
    ALL_MODELS.iter().find(|m| m.id == id)
}

/// Прямая модель перевода `from → to` (без цепочки).
pub fn direct_model(from: &str, to: &str) -> Option<&'static ModelFile> {
    ALL_MODELS
        .iter()
        .find(|m| !m.from.is_empty() && !m.to.is_empty() && m.from == from && m.to == to)
}

/// Голос для языка (для иконки динамика в любом чате пары).
pub fn voice_for(lang: &str) -> Option<&'static ModelFile> {
    ALL_MODELS.iter().find(|m| m.is_voice() && m.from == lang)
}

/// Маршрут перевода `from → to`: одна прямая модель или два перехода через
/// pivot. Пустой слой — направление не поддерживается.
pub fn translation_route<'a>(from: &'a str, to: &'a str) -> Vec<(&'a str, &'a str)> {
    if from == to {
        return Vec::new();
    }
    if direct_model(from, to).is_some() {
        return vec![(from, to)];
    }
    let pivot = PIVOT_LANG;
    if from != pivot
        && to != pivot
        && direct_model(from, pivot).is_some()
        && direct_model(pivot, to).is_some()
    {
        return vec![(from, pivot), (pivot, to)];
    }
    Vec::new()
}

/// Всё, что нужно скачать для пары языков: whisper, модели перевода и голоса
/// обоих собеседников. Порядок детерминирован; повторы убраны по `id`.
pub fn models_for_pair_with_stt(a: &str, b: &str, stt_id: &str) -> Vec<&'static ModelFile> {
    let mut out: Vec<&'static ModelFile> = Vec::new();
    let mut push = |model: &'static ModelFile| {
        if !out.iter().any(|m| m.id == model.id) {
            out.push(model);
        }
    };
    push(stt_model(stt_id).unwrap_or(&WHISPER_SMALL));
    // Разговор идёт в обе стороны: нужен перевод и a → b, и b → a.
    // Раньше брался только прямой маршрут, поэтому en → ru не скачивался.
    for (from, to) in translation_route(a, b)
        .into_iter()
        .chain(translation_route(b, a))
    {
        if let Some(model) = direct_model(from, to) {
            push(model);
        }
    }
    for lang in [a, b] {
        if let Some(voice) = voice_for(lang) {
            push(voice);
        }
    }
    out
}

/// Default (legacy) pair bundle using Whisper small.
pub fn models_for_pair(a: &str, b: &str) -> Vec<&'static ModelFile> {
    models_for_pair_with_stt(a, b, WHISPER_SMALL.id)
}

/// Models needed for typed-text translation between `a` and `b`: only the
/// MT route models (both directions), without speech recognition or voices.
pub fn models_for_text_pair(a: &str, b: &str) -> Vec<&'static ModelFile> {
    let mut out: Vec<&'static ModelFile> = Vec::new();
    let mut push = |model: &'static ModelFile| {
        if !out.iter().any(|m| m.id == model.id) {
            out.push(model);
        }
    };
    for (from, to) in translation_route(a, b)
        .into_iter()
        .chain(translation_route(b, a))
    {
        if let Some(model) = direct_model(from, to) {
            push(model);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn translate_uses_pivot_for_languages_without_a_direct_model() {
        assert_eq!(
            translation_route("ru", "fr"),
            vec![("ru", "en"), ("en", "fr")]
        );
        assert_eq!(
            translation_route("de", "es"),
            vec![("de", "en"), ("en", "es")]
        );
        assert_eq!(translation_route("en", "de"), vec![("en", "de")]);
        assert!(translation_route("de", "de").is_empty());
    }

    #[test]
    fn real_piper_ids_are_voices() {
        assert!(PIPER_RU_IRINA.is_voice());
        assert!(PIPER_EN_LESSAC.is_voice());
        assert!(!OPUS_MT_RU_EN.is_voice());
        assert!(!WHISPER_SMALL.is_voice());
        assert_eq!(voice_for("ru").map(|m| m.id), Some(PIPER_RU_IRINA.id));
        assert_eq!(voice_for("en").map(|m| m.id), Some(PIPER_EN_LESSAC.id));
    }

    #[test]
    fn every_supported_language_can_chat_with_any_other() {
        let langs = supported_languages();
        assert!(langs.len() >= 7);
        for a in langs {
            assert!(is_supported_language(a.code), "{}", a.code);
            assert!(voice_for(a.code).is_some(), "voice: {}", a.code);
            for b in langs {
                if a.code == b.code {
                    continue;
                }
                assert!(is_valid_pair(a.code, b.code), "{} → {}", a.code, b.code);
            }
        }
        assert!(!is_valid_pair("ru", "ru"));
        assert!(!is_valid_pair("ru", "xx"));
    }

    #[test]
    fn pair_bundle_contains_voices_and_route_models() {
        let models = models_for_pair("ru", "de");
        let ids: Vec<&str> = models.iter().map(|m| m.id).collect();
        assert!(ids.contains(&"whisper-small"));
        assert!(ids.contains(&"opus-mt-ru-en"));
        assert!(ids.contains(&"opus-mt-tiny-en-ru"));
        assert!(ids.contains(&"opus-mt-tiny-en-de"));
        assert!(ids.contains(&"opus-mt-tiny-de-en"));
        assert!(ids.contains(&"ru_RU-irina-medium"));
        assert!(ids.contains(&"de_DE-thorsten-high"));
        assert_eq!(ids.len(), 7);

        let ru_en = models_for_pair("ru", "en");
        assert!(ru_en.iter().any(|m| m.id == "opus-mt-ru-en"));
        assert!(ru_en.iter().any(|m| m.id == "opus-mt-tiny-en-ru"));

        let en_fr = models_for_pair("en", "fr");
        assert!(en_fr.iter().any(|m| m.id == "opus-mt-tiny-en-fr"));
        assert!(en_fr.iter().any(|m| m.id == "opus-mt-tiny-fr-en"));
        assert!(!en_fr.iter().any(|m| m.id == "opus-mt-ru-en"));
    }

    #[test]
    fn language_names_are_native() {
        assert_eq!(language_name("ru"), "Русский");
        assert_eq!(language_name("fr"), "Français");
        assert_eq!(language_name("xx"), "");
    }

    #[test]
    fn every_model_has_a_main_file_and_unique_id() {
        for (i, model) in ALL_MODELS.iter().enumerate() {
            let main = model.main_file().expect("main file");
            assert!(main.url.starts_with("https://"), "{}: не https", model.id);
            assert!(!main.filename().is_empty(), "{}: пустое имя", model.id);
            assert!(ALL_MODELS[..i].iter().all(|m| m.id != model.id));
            assert_eq!(by_id(model.id).map(|m| m.id), Some(model.id));
        }
    }

    #[test]
    fn filenames_are_derived_from_urls_without_catalog_fields() {
        assert_eq!(WHISPER_SMALL.files[0].filename(), "ggml-small.bin");
        assert_eq!(OPUS_MT_RU_EN.files[0].filename(), "model.safetensors");
        assert_eq!(
            PIPER_RU_IRINA.files[0].filename(),
            "ru_RU-irina-medium.onnx"
        );
        assert_eq!(
            PIPER_RU_IRINA.files[1].filename(),
            "ru_RU-irina-medium.onnx.json"
        );
        let fake = RemoteFile {
            url: "https://example.com/dir/model.onnx?download=1#frag",
        };
        assert_eq!(fake.filename(), "model.onnx");
        for model in ALL_MODELS {
            for (i, file) in model.files.iter().enumerate() {
                let name = file.filename();
                assert!(!name.is_empty(), "{}[{i}]", model.id);
                assert!(!name.contains('/'), "{}[{i}]: {name}", model.id);
                assert!(
                    model.files[..i].iter().all(|f| f.filename() != name),
                    "{}: повтор имени {name}",
                    model.id
                );
            }
        }
    }

    #[test]
    fn catalog_urls_are_pinned_to_revisions() {
        for model in ALL_MODELS {
            for file in model.files {
                assert!(
                    !file.url.contains("/resolve/main/"),
                    "{}: URL на изменяемую ветку main: {}",
                    model.id,
                    file.url
                );
                let rev = file
                    .url
                    .split("/resolve/")
                    .nth(1)
                    .and_then(|rest| rest.split('/').next())
                    .unwrap_or("");
                assert!(
                    rev.len() == 40 && rev.chars().all(|c| c.is_ascii_hexdigit()),
                    "{}: ревизия не закреплена: {}",
                    model.id,
                    file.url
                );
            }
        }
    }

    /// Временный каталог для тестов (без `tempfile`: лишняя зависимость).
    struct Tmp(PathBuf);

    impl Tmp {
        fn new(name: &str) -> Self {
            let dir =
                std::env::temp_dir().join(format!("ht-catalog-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).expect("temp dir");
            Tmp(dir)
        }

        fn root(&self, name: &str) -> PathBuf {
            let dir = self.0.join(name);
            std::fs::create_dir_all(&dir).expect("root");
            dir
        }
    }

    impl Drop for Tmp {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// Положить файлы модели в каталог (содержимое не важно, важны имена).
    fn touch(dir: &Path, names: &[&str]) {
        std::fs::create_dir_all(dir).expect("model dir");
        for name in names {
            std::fs::write(dir.join(name), b"x").expect("file");
        }
    }

    #[test]
    fn locate_prefers_own_dir_over_shared() {
        let tmp = Tmp::new("own-first");
        let own = tmp.root("own");
        let shared = tmp.root("shared");
        touch(&own.join("whisper-small"), &["ggml-small.bin"]);
        touch(&shared.join("whisper-small"), &["ggml-small.bin"]);

        let found = WHISPER_SMALL.locate(&[own.clone(), shared]).expect("model");
        assert_eq!(found.dir, own.join("whisper-small"));
        assert_eq!(
            found.main(),
            Some(own.join("whisper-small/ggml-small.bin").as_path())
        );
    }

    #[test]
    fn locate_uses_shared_copy_under_another_name() {
        let tmp = Tmp::new("alias");
        let own = tmp.root("own");
        let shared = tmp.root("shared");
        touch(
            &shared.join("multilang_whisper_futo_multilingual244"),
            &["voice-input-multilingual-244.bin"],
        );

        let found = WHISPER_SMALL.locate(&[own, shared.clone()]).expect("FUTO");
        assert_eq!(
            found.main(),
            Some(
                shared
                    .join("multilang_whisper_futo_multilingual244/voice-input-multilingual-244.bin")
                    .as_path()
            )
        );
    }

    #[test]
    fn locate_needs_every_file_of_the_model() {
        let tmp = Tmp::new("partial");
        let own = tmp.root("own");
        // Недокачанный OPUS-MT: только веса, без токенизаторов.
        touch(&own.join("opus-mt-ru-en"), &["model.safetensors"]);

        assert!(OPUS_MT_RU_EN.locate(&[own]).is_none());
    }

    #[test]
    fn locate_prefers_complete_shared_over_partial_own() {
        let tmp = Tmp::new("partial-own");
        let own = tmp.root("own");
        let shared = tmp.root("shared");
        touch(&own.join("opus-mt-ru-en"), &["model.safetensors"]);
        let names: Vec<&str> = OPUS_MT_RU_EN.files.iter().map(|f| f.filename()).collect();
        touch(&shared.join("opus-mt-ru-en"), &names);

        let found = OPUS_MT_RU_EN.locate(&[own, shared]).expect("shared");
        assert_eq!(found.files.len(), OPUS_MT_RU_EN.files.len());
        assert_eq!(found.dir, tmp.0.join("shared/opus-mt-ru-en"));
    }

    #[test]
    fn speech_recognition_models_can_be_selected() {
        assert_eq!(STT_MODELS.len(), 5);
        assert!(is_stt_model("whisper-small"));
        assert!(is_stt_model("whisper-tiny-q5_1"));
        assert!(!is_stt_model("opus-mt-ru-en"));
        for model in STT_MODELS {
            assert_eq!(stt_model(model.id).map(|m| m.id), Some(model.id));
            assert!(model.main_file().is_some());
        }

        let tiny = models_for_pair_with_stt("ru", "de", "whisper-tiny-q5_1");
        let ids: Vec<&str> = tiny.iter().map(|m| m.id).collect();
        assert!(ids.contains(&"whisper-tiny-q5_1"));
        assert!(!ids.contains(&"whisper-small"));
        assert!(ids.contains(&"opus-mt-ru-en"));
        assert!(ids.contains(&"ru_RU-irina-medium"));
    }

    #[test]
    fn text_translation_bundle_has_only_mt_models() {
        let models = models_for_text_pair("ru", "de");
        let ids: Vec<&str> = models.iter().map(|m| m.id).collect();
        assert_eq!(
            ids,
            vec![
                "opus-mt-ru-en",
                "opus-mt-tiny-en-de",
                "opus-mt-tiny-de-en",
                "opus-mt-tiny-en-ru"
            ]
        );
        assert!(!ids.iter().any(|id| id.starts_with("whisper-")));
        assert!(!ids
            .iter()
            .any(|id| id.contains("piper") || id.contains("lessac")));
        assert!(models_for_text_pair("ru", "ru").is_empty());
    }
}
