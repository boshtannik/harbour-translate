//! MT через OPUS-MT (Marian) на candle — офлайн, без Python и без ONNX.
//!
//! Модель — `Helsinki-NLP/opus-mt-*` (лицензия CC-BY-4.0), сконвертированная в
//! `model.safetensors`. Токенизаторы собираются на месте из `source.spm` /
//! `target.spm` / `vocab.json`, поэтому конвертировать нечего.
//!
//! Замеры на Xperia 10 IV (M0c): 0.7–1.5 с на фразу, загрузка ~0.2 с,
//! пик RSS ~600 МБ. Качество совпадает с эталонным `transformers`.
//!
//! ВАЖНО: у candle-реализации Marian энкодер кэширует K/V, поэтому перед каждой
//! фразой нужен [`marian::MTModel::reset_kv_cache`] — иначе вторая и следующие
//! фразы дают пустой или мусорный перевод.

use std::path::{Path, PathBuf};

use candle_core::{DType, Device, Tensor};
use candle_nn::VarBuilder;
use candle_transformers::generation::LogitsProcessor;
use candle_transformers::models::marian;
use tokenizers::Tokenizer;

use super::spm;
use super::Mt;
use crate::{Error, Result};

/// Каталог модели: `config.json`, `model.safetensors`, `source.spm`,
/// `target.spm`, `vocab.json`.
#[derive(Debug, Clone)]
pub struct MarianMt {
    model: marian::MTModel,
    config: marian::Config,
    src: Tokenizer,
    dst: Tokenizer,
    dir: PathBuf,
}

impl MarianMt {
    /// Загрузить модель из каталога (mmap весов — быстро).
    pub fn load(dir: impl AsRef<Path>) -> Result<Self> {
        let dir = dir.as_ref().to_path_buf();
        let config_json = std::fs::read_to_string(dir.join("config.json"))
            .map_err(|e| Error::Mt(format!("{}: {e}", dir.join("config.json").display())))?;
        let config: marian::Config = serde_json::from_str(&config_json)
            .map_err(|e| Error::Mt(format!("config.json: {e}")))?;

        // Веса: официальный `pytorch_model.bin` (как он лежит на HF) либо уже
        // сконвертированный `model.safetensors` — что найдётся в каталоге.
        // `.bin` читается через candle-zip+picked (без Python): это даёт
        // возможность качать модель прямо с huggingface.co и ничего не
        // перехостить и не конвертировать на телефоне.
        let device = Device::Cpu;
        let pth = dir.join("pytorch_model.bin");
        let weights = dir.join("model.safetensors");
        let vb = if weights.exists() {
            unsafe {
                // SAFETY: файл модели не меняется во время работы приложения.
                VarBuilder::from_mmaped_safetensors(&[&weights], DType::F32, &device)
                    .map_err(|e| Error::Mt(format!("{}: {e}", weights.display())))?
            }
        } else {
            // Официальный `pytorch_model.bin` HF (torch-zip). Старые модели
            // (в т.ч. Helsinki-NLP) сохранены legacy-форматом без zip — такие
            // нужно один раз сконвертировать в safetensors.
            let tensors = candle_core::pickle::PthTensors::new(&pth, None)
                .map_err(|e| Error::Mt(format!("{}: {e}", pth.display())))?;
            VarBuilder::from_backend(Box::new(tensors), DType::F32, device)
        };
        let model = marian::MTModel::new(&config, vb).map_err(|e| Error::Mt(e.to_string()))?;

        let src = spm::tokenizer(dir.join("source.spm"), dir.join("vocab.json"))
            .map_err(|e| Error::Mt(format!("source.spm: {e}")))?;
        let dst = spm::tokenizer(dir.join("target.spm"), dir.join("vocab.json"))
            .map_err(|e| Error::Mt(format!("target.spm: {e}")))?;

        Ok(Self {
            model,
            config,
            src,
            dst,
            dir,
        })
    }

    /// Каталог, из которого загружена модель.
    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// Один перевод: жадный декод до EOS.
    fn run(&mut self, text: &str) -> candle_core::Result<String> {
        // Сбрасываем K/V-кэш: между фразами он не должен протекать.
        self.model.reset_kv_cache();

        let mut tokens = self
            .src
            .encode(text, true)
            .map_err(candle_core::Error::msg)?
            .get_ids()
            .to_vec();
        let n_src = tokens.len();
        tokens.push(self.config.eos_token_id);
        let input = Tensor::new(tokens.as_slice(), &Device::Cpu)?.unsqueeze(0)?;
        let encoder_xs = self.model.encoder().forward(&input, 0)?;

        let mut ids = vec![self.config.decoder_start_token_id];
        // Ограничение на длину вывода: Marian не умеет в длинные пересказы.
        let max_new = (n_src * 3 + 16).min(512);
        let mut processor = LogitsProcessor::new(1337, None, None);
        for index in 0..max_new {
            let context_size = if index >= 1 { 1 } else { ids.len() };
            let start_pos = ids.len().saturating_sub(context_size);
            let input_ids = Tensor::new(&ids[start_pos..], &Device::Cpu)?.unsqueeze(0)?;
            let logits = self.model.decode(&input_ids, &encoder_xs, start_pos)?;
            let logits = logits.squeeze(0)?;
            let logits = logits.get(logits.dim(0)? - 1)?;
            let token = processor.sample(&logits)?;
            ids.push(token);
            if token == self.config.eos_token_id || token == self.config.forced_eos_token_id {
                break;
            }
        }

        let out_ids: Vec<u32> = ids[1..]
            .iter()
            .copied()
            .filter(|t| {
                *t != self.config.eos_token_id
                    && *t != self.config.forced_eos_token_id
                    && *t != self.config.pad_token_id
            })
            .collect();
        self.dst
            .decode(&out_ids, true)
            .map_err(candle_core::Error::msg)
    }
}

impl Mt for MarianMt {
    fn translate(&mut self, text: &str, _from: &str, _to: &str) -> Result<String> {
        // Модель уже загружена под конкретную пару: направление выбирает
        // `MtRouter` до вызова, здесь только сам инференс.
        let text = text.trim();
        if text.is_empty() {
            return Err(Error::Mt("empty input".to_string()));
        }
        let out = self
            .run(text)
            .map_err(|e| Error::Mt(format!("marian: {e}")))?;
        // Пустой вывод отдельного куска — не ошибка всего перевода: вызывающий
        // `translate_chunked` подставит исходный текст и продолжит.
        Ok(out.trim().to_string())
    }
}
