//! Escaping is specific to each context. Description entities are decoded once before escaping.
use regex::{Captures, Regex};
use std::sync::LazyLock;
static ENTITY: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)&(#x[0-9a-f]+|#[0-9]+|[a-z]+);").unwrap());
static TAG: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"<[^>]*>").unwrap());
static SENTENCE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"[^.!?]+(?:[.!?]+["”’)]*|$)\s*"#).unwrap());

pub fn escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(c),
        }
    }
    out
}

pub fn script(v: &serde_json::Value) -> String {
    v.to_string()
        .replace('<', r"\u003c")
        .replace('>', r"\u003e")
        .replace('&', r"\u0026")
        .replace('\u{2028}', r"\u2028")
        .replace('\u{2029}', r"\u2029")
}
fn entity(c: &Captures<'_>) -> String {
    let key = c[1].to_ascii_lowercase();
    let ch = match key.as_str() {
        "nbsp" => ' ',
        "amp" => '&',
        "lt" => '<',
        "gt" => '>',
        "quot" => '"',
        "apos" => '\'',
        "mdash" => '—',
        "ndash" => '–',
        "hellip" => '…',
        "rsquo" => '’',
        "lsquo" => '‘',
        "rdquo" => '”',
        "ldquo" => '“',
        "bull" => '•',
        "middot" => '·',
        other => {
            let n = if let Some(hex) = other.strip_prefix("#x") {
                u32::from_str_radix(hex, 16).ok()
            } else {
                other.strip_prefix('#').and_then(|v| v.parse().ok())
            };
            if let Some(ch) = n.filter(|n| *n > 0).and_then(char::from_u32) {
                return ch.to_string();
            }
            return c[0].into();
        }
    };
    ch.to_string()
}
pub fn clean(raw: &str) -> String {
    let plain = TAG.replace_all(raw, " ");
    ENTITY
        .replace_all(&plain, entity)
        .split(|c: char| (c.is_whitespace() && c != '\u{85}') || c == '\u{feff}')
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}
pub fn paragraphs(plain: &str, fallback: &str) -> String {
    let mut lines = vec![];
    let mut buffer = String::new();
    let mut length = 0;
    for sentence in SENTENCE.find_iter(plain) {
        let s = sentence.as_str();
        buffer.push_str(s);
        length += s.encode_utf16().count();
        if length >= 600 {
            lines.push(format!("<p>{}</p>", escape(buffer.trim())));
            buffer.clear();
            length = 0;
        }
    }
    if !buffer.trim().is_empty() {
        lines.push(format!("<p>{}</p>", escape(buffer.trim())));
    }
    if lines.is_empty() {
        return format!(
            "<p>{}</p>",
            escape(if plain.is_empty() { fallback } else { plain })
        );
    }
    lines.join("\n")
}
pub fn truncate(plain: &str) -> String {
    let mut len = 0;
    let mut last = None;
    for (i, c) in plain.char_indices() {
        if len + c.len_utf16() > 154 {
            if len + c.len_utf16() == 155 && i + c.len_utf8() == plain.len() {
                break;
            }
            return format!("{}…", plain[..last.unwrap_or(i)].trim_end());
        }
        if c == ' ' && len > 93 {
            last = Some(i);
        }
        len += c.len_utf16();
    }
    plain.into()
}
