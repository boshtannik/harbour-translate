//! `translate-cli` — перевод текста через OPUS-MT из командной строки.
//!
//! Нужен, чтобы проверять MT-слой на телефоне без UI:
//!
//! ```text
//! translate-cli <каталог-модели> "Привет, как дела?"
//! ```
//!
//! Собирается только с фичей `mt`: `cargo build --features mt --bin translate-cli`.

use std::time::Instant;

use translator_core::engine::marian::MarianMt;
use translator_core::engine::Mt;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let dir = args
        .next()
        .ok_or("usage: translate-cli <model-dir> <text…>")?;
    let text = args.collect::<Vec<_>>().join(" ");
    if text.trim().is_empty() {
        return Err("usage: translate-cli <model-dir> <text…>".into());
    }

    let t0 = Instant::now();
    let mut mt = MarianMt::load(&dir)?;
    let load_ms = t0.elapsed().as_millis();

    let t1 = Instant::now();
    let en = mt.translate(&text)?;
    let ms = t1.elapsed().as_millis();

    println!("{en}");
    eprintln!("load {load_ms} ms, translate {ms} ms");
    Ok(())
}
