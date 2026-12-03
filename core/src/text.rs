//! Text utilities for translation.
//!
//! Marian/OPUS-MT models are sentence-level: feeding a whole paragraph often
//! makes the model translate only the first sentence and emit EOS. We split
//! input into chunks, translate each chunk separately, and reassemble while
//! preserving whitespace and paragraph breaks.
//!
//! Pieces without letters or digits (standalone punctuation such as `?!`) are
//! kept verbatim: models often return an empty translation for them.
//! URLs are kept verbatim too — OPUS-MT turns them into garbage like `== ==`.

/// A piece of input: either translatable text or a separator to keep verbatim.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Chunk<'a> {
    /// Text that should be sent through MT.
    Text(&'a str),
    /// Whitespace, paragraph break, punctuation, or URL kept as-is.
    Sep(&'a str),
}

/// Split `text` into translatable chunks, preserving separators.
///
/// Splits on paragraph breaks and sentence boundaries so sentence-level MT
/// models translate the whole input instead of stopping after the first
/// sentence.
pub fn split_for_translation(text: &str) -> Vec<Chunk<'_>> {
    if text.is_empty() {
        return Vec::new();
    }

    let mut out = Vec::new();
    let mut i = 0;
    let bytes = text.as_bytes();
    let len = bytes.len();

    while i < len {
        // Consume separator run: whitespace including newlines. Paragraph breaks
        // (blank lines) and single newlines are kept as separators.
        let sep_start = i;
        while i < len && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i > sep_start {
            let sep = &text[sep_start..i];
            // Keep leading whitespace attached to following text only at very
            // start? No - preserve as separator chunk; callers can decide.
            // But we want to avoid sending pure whitespace to MT.
            // If this is at start or end, or it's a paragraph break/newline run,
            // emit as Sep. For single spaces inside sentences we shouldn't get
            // here because we split at sentence boundaries.
            out.push(Chunk::Sep(sep));
            if i >= len {
                break;
            }
        }

        // Ссылки не переводим: OPUS-MT превращает их в «== == ==».
        if let Some(end) = url_at(text, i) {
            out.push(Chunk::Sep(&text[i..end]));
            i = end;
            continue;
        }

        // Consume a text segment until sentence boundary or paragraph break.
        let text_start = i;
        i = consume_sentence(text, i);
        if i > text_start {
            let seg = &text[text_start..i];
            // Standalone punctuation has nothing to translate and makes some
            // OPUS-MT models return an empty string (which aborted the whole
            // text translation). Keep it verbatim instead.
            if has_translatable_char(seg) {
                out.push(Chunk::Text(seg));
            } else {
                out.push(Chunk::Sep(seg));
            }
        } else {
            // Safety: make progress on unexpected input.
            let ch = text[i..].chars().next().unwrap();
            let one = &text[i..i + ch.len_utf8()];
            if has_translatable_char(one) {
                out.push(Chunk::Text(one));
            } else {
                out.push(Chunk::Sep(one));
            }
            i += ch.len_utf8();
        }
    }

    coalesce(&mut out);
    out
}

/// Consume one sentence/chunk starting at `start`. Stops after sentence-ending
/// punctuation when followed by whitespace or end-of-text, or before a
/// paragraph break.
fn consume_sentence(text: &str, start: usize) -> usize {
    let bytes = text.as_bytes();
    let len = bytes.len();
    let mut i = start;

    while i < len {
        let ch = match text[i..].chars().next() {
            Some(c) => c,
            None => break,
        };
        let ch_len = ch.len_utf8();

        // Оставьте пробел перед ссылкой разделителем, а не хвостом текста.
        if ch.is_whitespace() {
            let mut j = i;
            while j < len && bytes[j].is_ascii_whitespace() {
                j += 1;
            }
            if j < len && url_at(text, j).is_some() {
                return i;
            }
        }

        // Ссылка посреди предложения: вырежем её отдельным куском.
        if i > start && url_at(text, i).is_some() {
            return i;
        }

        // Paragraph break ahead: stop before it.
        if ch == '\n' {
            // If we've already consumed text, look if this is a paragraph break
            // or a line break that should split.
            let mut j = i;
            while j < len && matches!(bytes[j], b' ' | b'\t' | b'\r') {
                j += 1;
            }
            if j < len && bytes[j] == b'\n' {
                // blank line / paragraph break - end current segment here
                return i;
            }
            // Single newline: treat as boundary if it follows sentence punct,
            // otherwise keep inside segment? Better split on single newlines too
            // - they often separate sentences/lines in chat.
            if is_sentence_end_before(text, i) {
                return i;
            }
            i += ch_len;
            continue;
        }

        if is_sentence_punct(ch) {
            // Consume trailing closing quotes/brackets after punctuation.
            let mut j = i + ch_len;
            while j < len {
                let c2 = match text[j..].chars().next() {
                    Some(c) => c,
                    None => break,
                };
                if is_closing_punct(c2) {
                    j += c2.len_utf8();
                } else {
                    break;
                }
            }
            // Boundary if followed by whitespace+next text, or end.
            if j >= len {
                return j;
            }
            let next = text[j..].chars().next().unwrap();
            if next.is_whitespace() {
                // Avoid splitting obvious decimal/abbreviation-like cases poorly?
                // Simple heuristic: if punctuation is '.' and previous char is a
                // single uppercase letter (initial) or digit, don't split.
                if ch == '.' && is_abbreviation_dot(text, i) {
                    i = j;
                    continue;
                }
                // Don't return immediately - but for MT sentence splitting,
                // returning here is correct.
                return j;
            }
            i = j;
            continue;
        }

        i += ch_len;
    }

    len
}

/// Whether a chunk contains a letter or a digit — only such chunks go to MT.
fn has_translatable_char(s: &str) -> bool {
    s.chars().any(|c| c.is_alphanumeric())
}

/// Byte index just after a URL-like token starting at `start`, if any.
///
/// Covers full URLs (`http://`, `https://`, `ftp://`, `www.`) and bare domains
/// such as `lingua.com`. Trailing sentence punctuation (`.`, `?`, `)` …) is
/// left outside the URL so it is preserved by the normal separator logic.
fn url_at(text: &str, start: usize) -> Option<usize> {
    let rest = &text[start..];
    let lower = rest.to_ascii_lowercase();
    let prefix = ["http://", "https://", "ftp://", "www."];

    if prefix.iter().any(|p| lower.starts_with(p)) {
        return Some(trim_url_tail(text, start, token_end(text, start)));
    }

    let domain_end = bare_domain_end(text, start)?;
    let next = text[domain_end..].chars().next();
    let end = if matches!(next, Some('/' | '?' | '#')) {
        trim_url_tail(text, start, token_end(text, start))
    } else {
        domain_end
    };
    (end > start).then_some(end)
}

/// End of the whitespace-delimited token starting at `start`.
fn token_end(text: &str, start: usize) -> usize {
    let mut end = start;
    for (off, ch) in text[start..].char_indices() {
        if ch.is_whitespace() {
            break;
        }
        end = start + off + ch.len_utf8();
    }
    end
}

/// Drop punctuation that belongs to the sentence rather than the URL.
fn trim_url_tail(text: &str, start: usize, mut end: usize) -> usize {
    while end > start {
        let Some(ch) = text[..end].chars().next_back() else {
            break;
        };
        if matches!(ch, '.' | ',' | ';' | ':' | '!' | '?' | ')' | ']' | '}') {
            end -= ch.len_utf8();
        } else {
            break;
        }
    }
    end
}

/// End of a bare domain such as `lingua.com` or `sub.example.org`.
fn bare_domain_end(text: &str, start: usize) -> Option<usize> {
    // Не вырезайте «домен» из середины слова.
    if let Some(prev) = text[..start].chars().next_back() {
        if prev.is_alphanumeric() || prev == '.' || prev == '_' {
            return None;
        }
    }

    let mut i = start;
    let mut labels = 0;
    let mut last_label_start = start;
    loop {
        let label_start = i;
        while i < text.len() {
            let ch = text[i..].chars().next()?;
            if ch.is_ascii_alphanumeric() || ch == '-' {
                i += ch.len_utf8();
            } else {
                break;
            }
        }
        if i == label_start {
            return None;
        }
        labels += 1;

        if i < text.len() && text.as_bytes()[i] == b'.' {
            i += 1;
            last_label_start = i;
            if i >= text.len() {
                break;
            }
        } else {
            break;
        }
    }

    if labels < 2 {
        return None;
    }
    let tld = &text[last_label_start..i];
    if tld.len() < 2 || !tld.chars().all(|c| c.is_ascii_alphabetic()) {
        return None;
    }
    Some(i)
}

fn is_sentence_punct(ch: char) -> bool {
    matches!(ch, '.' | '!' | '?' | '…' | '。' | '！' | '？')
}

fn is_closing_punct(ch: char) -> bool {
    matches!(ch, '"' | '\'' | ')' | ']' | '}' | '»' | '”' | '’' | '›')
}

fn is_sentence_end_before(text: &str, pos: usize) -> bool {
    // Check if there's sentence punctuation just before pos (skipping spaces).
    let before = text[..pos].trim_end();
    before
        .chars()
        .last()
        .map(is_sentence_punct)
        .unwrap_or(false)
}

fn is_abbreviation_dot(text: &str, dot_pos: usize) -> bool {
    // Heuristic: "Dr.", "Mr.", "e.g." - single letter or short known-ish
    // pattern before dot. Keep conservative: only skip when previous is a
    // single ASCII uppercase letter and char before that is start/space.
    let before = &text[..dot_pos];
    let mut chars = before.chars().rev();
    let prev = match chars.next() {
        Some(c) => c,
        None => return false,
    };
    if prev.is_ascii_digit() {
        // Decimal number like 3.14 - don't split.
        let after_dot = text[dot_pos + 1..].chars().next();
        return after_dot.map(|c| c.is_ascii_digit()).unwrap_or(false);
    }
    if prev.is_ascii_uppercase() {
        let prev2 = chars.next();
        return match prev2 {
            None => true,
            Some(c) => c.is_whitespace() || is_closing_punct(c),
        };
    }
    false
}

/// Drop empty chunks. Adjacent separators are unlikely given the splitter,
/// but merge them if they form a contiguous span in the original string.
fn coalesce(chunks: &mut Vec<Chunk<'_>>) {
    let mut out: Vec<Chunk<'_>> = Vec::with_capacity(chunks.len());
    for c in chunks.drain(..) {
        match c {
            Chunk::Text(t) if t.is_empty() => {}
            Chunk::Sep(s) if s.is_empty() => {}
            Chunk::Sep(s) => {
                if let Some(Chunk::Sep(prev)) = out.last_mut() {
                    if let Some(combined) = adjacent_str(prev, s) {
                        *prev = combined;
                        continue;
                    }
                }
                out.push(Chunk::Sep(s));
            }
            other => out.push(other),
        }
    }
    *chunks = out;
}

fn adjacent_str<'a>(a: &str, b: &str) -> Option<&'a str> {
    let a_start = a.as_ptr() as usize;
    let b_start = b.as_ptr() as usize;
    if b_start == a_start + a.len() {
        // Safety: both slices come from the same original &str and are adjacent.
        Some(unsafe {
            std::str::from_utf8_unchecked(std::slice::from_raw_parts(a.as_ptr(), a.len() + b.len()))
        })
    } else {
        None
    }
}

/// Join translated text chunks back, preserving original separators.
pub fn join_translated<'a>(original: &[Chunk<'a>], translated: &[String]) -> String {
    let mut out = String::new();
    let mut ti = 0;
    for c in original {
        match c {
            Chunk::Sep(s) => out.push_str(s),
            Chunk::Text(original) => {
                // A model may return an empty string for a chunk; never drop
                // the user's text because of that. Missing/empty output means
                // "keep the original chunk".
                match translated.get(ti) {
                    Some(t) if !t.is_empty() => out.push_str(t),
                    _ => out.push_str(original),
                }
                ti += 1;
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn texts<'a>(chunks: &'a [Chunk<'a>]) -> Vec<&'a str> {
        chunks
            .iter()
            .filter_map(|c| match c {
                Chunk::Text(t) => Some(*t),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn single_sentence_stays_whole() {
        let chunks = split_for_translation("Hello, how are you?");
        assert_eq!(texts(&chunks), vec!["Hello, how are you?"]);
    }

    #[test]
    fn two_sentences_split() {
        let chunks = split_for_translation("I am fine. How are you?");
        assert_eq!(texts(&chunks), vec!["I am fine.", "How are you?"]);
    }

    #[test]
    fn statement_and_question() {
        let chunks = split_for_translation("Ich gehe nach Hause. Wie geht es dir?");
        assert_eq!(
            texts(&chunks),
            vec!["Ich gehe nach Hause.", "Wie geht es dir?"]
        );
    }

    #[test]
    fn paragraphs_preserved() {
        let input = "First paragraph.\n\nSecond paragraph. With two sentences.";
        let chunks = split_for_translation(input);
        assert_eq!(
            texts(&chunks),
            vec![
                "First paragraph.",
                "Second paragraph.",
                "With two sentences."
            ]
        );
        let joined = join_translated(
            &chunks,
            &["P1".to_string(), "P2".to_string(), "P3".to_string()],
        );
        assert_eq!(joined, "P1\n\nP2 P3");
    }

    #[test]
    fn multiline_preserved() {
        let input = "Line one.\nLine two?";
        let chunks = split_for_translation(input);
        assert_eq!(texts(&chunks), vec!["Line one.", "Line two?"]);
        let joined = join_translated(&chunks, &["A".to_string(), "B".to_string()]);
        assert_eq!(joined, "A\nB");
    }

    #[test]
    fn empty_input() {
        assert!(split_for_translation("").is_empty());
    }

    #[test]
    fn german_abbreviation_not_split_badly() {
        // "z.B." - tricky; we at least should not lose text.
        let input = "Das ist z.B. gut. Wirklich?";
        let chunks = split_for_translation(input);
        let joined = join_translated(
            &chunks,
            &texts(&chunks)
                .iter()
                .map(|s| s.to_string())
                .collect::<Vec<_>>(),
        );
        assert_eq!(joined, input);
    }

    #[test]
    fn preserves_leading_trailing_whitespace() {
        let input = "  Hello. Bye.  ";
        let chunks = split_for_translation(input);
        let joined = join_translated(&chunks, &["A".to_string(), "B".to_string()]);
        assert_eq!(joined, "  A B  ");
    }

    #[test]
    fn urls_are_preserved_verbatim() {
        let input = "Смотри https://example.com/a?b=1. Всё понятно?";
        let chunks = split_for_translation(input);
        assert_eq!(texts(&chunks), vec!["Смотри", "Всё понятно?"]);
        let joined = join_translated(&chunks, &["Look".into(), "Everything clear?".into()]);
        assert_eq!(joined, "Look https://example.com/a?b=1. Everything clear?");
    }

    #[test]
    fn url_at_start_is_not_translated() {
        let chunks = split_for_translation("www.example.com?x=1 Всё?");
        assert_eq!(texts(&chunks), vec!["Всё?"]);
        let joined = join_translated(&chunks, &["Всё klar?".into()]);
        assert_eq!(joined, "www.example.com?x=1 Всё klar?");
    }

    #[test]
    fn bare_domain_is_preserved() {
        let input = "На lingua.com есть тексты. Всё?";
        let chunks = split_for_translation(input);
        assert_eq!(texts(&chunks), vec!["На", "есть тексты.", "Всё?"]);
        let joined = join_translated(
            &chunks,
            &["On".into(), "there are texts.".into(), "All?".into()],
        );
        assert_eq!(joined, "On lingua.com there are texts. All?");
    }

    #[test]
    fn reported_multi_paragraph_text_is_split_completely() {
        let input = "Хочешь выучить русский язык или улучшить уровень понимания русского? Если твой ответ утвердительный, то ты на нужной странице. На lingua.com есть тексты на русском языке с аудиофайлами и упражнениями для практики и улучшения понимания прочитанного.\n\nНаши тексты на русском написаны преподавателями этого языка и разделены на разные уровни сложности ";
        let chunks = split_for_translation(input);
        let parts = texts(&chunks);
        assert_eq!(parts.len(), 5);
        assert!(parts.iter().all(|part| !part.contains("lingua.com")));
        let joined = join_translated(
            &chunks,
            &parts.iter().map(|s| s.to_string()).collect::<Vec<_>>(),
        );
        assert_eq!(joined, input);
    }

    #[test]
    fn punctuation_only_piece_is_not_sent_to_mt() {
        let chunks = split_for_translation("Hi. ?! Bye?");
        assert_eq!(texts(&chunks), vec!["Hi.", "Bye?"]);
        assert!(chunks.iter().all(|c| match c {
            Chunk::Text(t) => has_translatable_char(t),
            Chunk::Sep(_) => true,
        }));
        let joined = join_translated(&chunks, &["Hallo.".into(), "Tschüss?".into()]);
        assert_eq!(joined, "Hallo. ?! Tschüss?");
    }

    #[test]
    fn join_keeps_original_when_translation_is_missing_or_empty() {
        let chunks = split_for_translation("One. Two?");
        assert_eq!(join_translated(&chunks, &["Eins.".into()]), "Eins. Two?");
        assert_eq!(
            join_translated(&chunks, &["Eins.".into(), String::new()]),
            "Eins. Two?"
        );
    }
}
