use super::{STYLE, escape, field};
use regex::{Captures, Regex};
use std::sync::LazyLock;
use unicode_normalization::UnicodeNormalization;
use url::Url;

macro_rules! pattern {
    ($name:ident, $pat:literal) => {
        static $name: LazyLock<Regex> = LazyLock::new(|| Regex::new($pat).unwrap());
    };
}
pattern!(LINK, r"\[([^\]]+)\]\(([^()\s]*(?:\([^()\s]*\))?[^()\s]*)\)");
pattern!(CODE, r"\x60([^\x60]+)\x60");
pattern!(BOLD, r"\*\*([^*]+)\*\*");
pattern!(ITALIC, r"(^|[\s(])_([^_]+)_");
pattern!(FENCE, r"^:::\s*evidence\s+([a-z]+)\s*$");
pattern!(WORD, r"[\p{L}\p{N}][\p{L}\p{N}'’.,%/]*");
pattern!(OMIT, r"(?m)^:::.*$|\]\([^)]*\)|[#>*_\x60|\[\]-]+");
pattern!(DELIM, r"^\s*\|?\s*:?-{2,}:?\s*(\|\s*:?-{2,}:?\s*)+\|?\s*$");
pattern!(HEADING, r"^(#{1,3})\s+(.+)$");
pattern!(LIST, r"^\s*([-*]|[0-9]+[.)])\s+(.+)$");

pub fn count(body: &str) -> usize {
    WORD.find_iter(&OMIT.replace_all(body, " ")).count()
}

pub fn slug(s: &str) -> String {
    s.nfkd()
        .filter(|c| !('\u{300}'..='\u{36f}').contains(c))
        .flat_map(char::to_lowercase)
        .collect::<String>()
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join("-")
}

fn emphasis(text: &str) -> String {
    let bold = BOLD.replace_all(text, "<strong>$1</strong>");
    ITALIC
        .replace_all(&bold, |c: &Captures| {
            let next = bold[c.get(0).unwrap().end()..].chars().next();
            if next.is_none_or(|v| v.is_whitespace() || ".,;:!?)".contains(v)) {
                format!("{}<em>{}</em>", &c[1], &c[2])
            } else {
                c[0].to_string()
            }
        })
        .into_owned()
}

fn inline(text: &str) -> String {
    let escaped = escape(text);
    let code = CODE.replace_all(&escaped, "<code>$1</code>");
    let styled = emphasis(&code);
    LINK.replace_all(&styled, |c: &Captures| {
        let target = c[2].replace("&amp;", "&");
        let label = &c[1];
        if let Ok(url) = Url::parse(&target)
            && matches!(url.scheme(), "http" | "https")
        {
            return format!(
                r#"<a href="{}" rel="noopener noreferrer">{label}</a>"#,
                escape(url.as_str())
            );
        }
        if ["./", "../", "/", "#"]
            .iter()
            .any(|prefix| target.starts_with(prefix))
            && !target.starts_with("//")
            && !target.contains(['\\', '<', '>', '"', '\''])
        {
            return format!(r#"<a href="{}">{label}</a>"#, escape(&target));
        }
        label.to_owned()
    })
    .into_owned()
}

fn evidence(id: &str) -> Option<&'static serde_json::Value> {
    STYLE["evidence"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["id"] == id)
}
pub fn portable(body: &str) -> String {
    let mut lines = vec![];
    let mut inside = false;
    for line in body.lines() {
        if let Some(m) = FENCE.captures(line.trim()) {
            let label = evidence(&m[1])
                .map(|info| field(&info["label"]).to_owned())
                .unwrap_or_else(|| m[1].to_uppercase());
            lines.push(format!("> **{label}**"));
            lines.push(">".into());
            inside = true;
        } else if inside && line.trim() == ":::" {
            inside = false;
        } else if inside {
            lines.push(if line.trim().is_empty() {
                ">".into()
            } else {
                format!("> {line}")
            });
        } else {
            lines.push(line.to_string());
        }
    }
    lines.join("\n")
}

fn badge(level: &str, lines: &[&str]) -> String {
    let content = lines
        .iter()
        .filter(|s| !s.is_empty())
        .copied()
        .collect::<Vec<_>>()
        .join(" ");
    let body = if content.trim().is_empty() {
        String::new()
    } else {
        format!("<p>{}</p>", inline(content.trim()))
    };
    if let Some(info) = evidence(level) {
        let label = escape(field(&info["label"]));
        let desc = escape(field(&info["description"]));
        format!(
            r#"<aside class="evidence" data-evidence="{level}" aria-label="Evidence level: {label}"><span class="evidence-badge"><span class="evidence-swatch" aria-hidden="true"></span>{label}</span><span class="evidence-body">{body}</span><span class="evidence-desc">{desc}</span></aside>"#
        )
    } else if body.is_empty() {
        body
    } else {
        format!(
            r#"<blockquote class="evidence-unknown">{body}<p class="dim">Evidence level "{level}" not recognised.</p></blockquote>"#
        )
    }
}

fn cells(row: &str) -> Vec<&str> {
    let row = row.trim();
    let row = row.strip_prefix('|').unwrap_or(row);
    row.strip_suffix('|')
        .unwrap_or(row)
        .split('|')
        .map(str::trim)
        .collect()
}
fn table(lines: &[&str]) -> String {
    let aligns = cells(lines[1])
        .into_iter()
        .map(|cell| match (cell.starts_with(':'), cell.ends_with(':')) {
            (true, true) => "center",
            (true, false) => "left",
            (false, true) => "right",
            _ => "",
        })
        .collect::<Vec<_>>();
    let row = |line: &str, tag: &str| {
        let contents = cells(line)
            .iter()
            .enumerate()
            .map(|(i, cell)| {
                let attr = match aligns.get(i) {
                    None | Some(&"") => String::new(),
                    Some(a) => format!(" style=\"text-align:{a}\""),
                };
                format!("<{tag}{attr}>{}</{tag}>", inline(cell))
            })
            .collect::<String>();
        format!("<tr>{contents}</tr>")
    };
    let body = if lines.len() == 2 {
        String::new()
    } else {
        let rows = lines[2..]
            .iter()
            .map(|line| row(line, "td"))
            .collect::<Vec<_>>()
            .join("\n");
        format!("<tbody>\n{rows}\n</tbody>")
    };
    format!(
        "<table>\n<thead>\n{}\n</thead>\n{body}\n</table>",
        row(lines[0], "th")
    )
}

fn flush(out: &mut Vec<String>, tag: &str, pending: &mut Vec<&str>) {
    if pending.is_empty() {
        return;
    }
    out.push(match tag {
        "ul" | "ol" => format!(
            "<{tag}>\n{}\n</{tag}>",
            pending
                .iter()
                .map(|s| format!("<li>{}</li>", inline(s)))
                .collect::<Vec<_>>()
                .join("\n")
        ),
        "quote" => format!(
            "<blockquote><p>{}</p></blockquote>",
            inline(&pending.join(" "))
        ),
        _ => format!("<p>{}</p>", inline(&pending.join(" "))),
    });
    pending.clear();
}

pub struct Body {
    pub html: String,
    pub sections: Vec<String>,
}
pub fn render(body: &str) -> Body {
    let lines = body.lines().map(str::trim_end).collect::<Vec<_>>();
    let (mut out, mut sections, mut pending) = (vec![], vec![], vec![]);
    let mut tag = "";
    let mut i = 0;
    while i < lines.len() {
        let line = lines[i];
        i += 1;
        let (next, text) = if line.is_empty() {
            flush(&mut out, tag, &mut pending);
            continue;
        } else if line.contains('|') && lines.get(i).is_some_and(|s| DELIM.is_match(s)) {
            flush(&mut out, tag, &mut pending);
            let start = i - 1;
            i += 1;
            while i < lines.len() && lines[i].contains('|') {
                i += 1;
            }
            out.push(table(&lines[start..i]));
            continue;
        } else if let Some(m) = FENCE.captures(line) {
            flush(&mut out, tag, &mut pending);
            let start = i;
            while i < lines.len() && lines[i].trim() != ":::" {
                i += 1;
            }
            let block = badge(&m[1], &lines[start..i]);
            if !block.is_empty() {
                out.push(block);
            }
            i += 1;
            continue;
        } else if let Some(m) = HEADING.captures(line) {
            flush(&mut out, tag, &mut pending);
            let level = m[1].len();
            let text = m[2].trim();
            let id = slug(text);
            let attr = if id.is_empty() {
                String::new()
            } else {
                format!(" id=\"{id}\"")
            };
            if level == 2 {
                sections.push(text.to_string());
            }
            out.push(format!("<h{level}{attr}>{}</h{level}>", inline(text)));
            continue;
        } else if let Some(m) = LIST.captures(line) {
            (
                if m[1].len() == 1 { "ul" } else { "ol" },
                m.get(2).unwrap().as_str().trim(),
            )
        } else if let Some(q) = line.strip_prefix('>') {
            ("quote", q.trim())
        } else {
            ("p", line.trim())
        };
        if tag != next {
            flush(&mut out, tag, &mut pending);
            tag = next;
        }
        pending.push(text);
    }
    flush(&mut out, tag, &mut pending);
    Body {
        html: out.join("\n"),
        sections,
    }
}

#[test]
fn inline_markup_keeps_labels_but_rejects_unsafe_targets_and_raw_html() {
    let html = inline(
        r#"[run](javascript:alert(1)) [offsite](//example.org/) <img src=x> [ref](../guide/) [source](https://example.org/?a=1&b=2)"#,
    );
    assert_eq!(
        html,
        r#"run offsite &lt;img src=x&gt; <a href="../guide/">ref</a> <a href="https://example.org/?a=1&amp;b=2" rel="noopener noreferrer">source</a>"#
    );
}
