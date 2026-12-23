//! Post-filter fields. Rule order is significant, so keywords are stored as arrays.
use crate::{boards::text, signals::NETWORK};
use regex::Regex;
use serde_json::{Value, json};
use std::sync::LazyLock;

pub(crate) static TABLE: LazyLock<Value> =
    LazyLock::new(|| serde_json::from_str(include_str!("../rules.json")).expect("embedded rules"));
fn strings(v: &Value) -> impl Iterator<Item = &str> {
    v.as_array().unwrap().iter().map(text)
}
fn pattern(s: &str) -> Regex {
    Regex::new(&format!("(?i){s}")).expect("invalid embedded regex")
}
fn rule(key: &str) -> Regex {
    pattern(text(&TABLE[key]))
}
fn phrases(terms: &Value) -> Regex {
    let alternatives = strings(terms)
        .map(regex::escape)
        .collect::<Vec<_>>()
        .join("|");
    pattern(&format!(r"\b(?:{alternatives})\b"))
}
static TPM: LazyLock<Regex> = LazyLock::new(|| pattern(r"\b(?:tpm|technical program manager)s?\b"));
static NET: LazyLock<Regex> = LazyLock::new(|| pattern(NETWORK));
static PRIMARY: LazyLock<Vec<(&str, bool, Regex)>> = LazyLock::new(|| {
    TABLE["categories"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|c| text(&c["id"]) != "other")
        .map(|c| {
            (
                text(&c["id"]),
                c["title_only"] == true,
                phrases(&c["keywords"]),
            )
        })
        .collect()
});
fn fallback(key: &str) -> Vec<(&'static str, Regex)> {
    TABLE[key]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| (text(&p[0]), phrases(&p[1])))
        .collect()
}
static FALLBACK: LazyLock<Vec<(&str, Regex)>> = LazyLock::new(|| fallback("fallback"));
static LAST: LazyLock<Vec<(&str, Regex)>> = LazyLock::new(|| fallback("last"));

pub(crate) fn category(title: &str, desc: &str) -> Value {
    let id = if TPM.is_match(title) {
        "product_management"
    } else if NET.is_match(title) {
        "infrastructure_sre"
    } else {
        PRIMARY
            .iter()
            .find(|(_, _, re)| re.is_match(title))
            .map(|x| x.0)
            .or_else(|| {
                FALLBACK
                    .iter()
                    .find(|(_, re)| re.is_match(title))
                    .map(|x| x.0)
            })
            .or_else(|| {
                PRIMARY
                    .iter()
                    .find(|(_, only, re)| !*only && re.is_match(desc))
                    .map(|x| x.0)
            })
            .or_else(|| LAST.iter().find(|(_, re)| re.is_match(title)).map(|x| x.0))
            .unwrap_or("other")
    };
    let info = TABLE["categories"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["id"] == id)
        .unwrap();
    json!({"id":id,"emoji":info["emoji"],"name":info["name"]})
}

fn company_key(name: &str) -> String {
    let lower = name.to_lowercase().replace('&', " and ");
    let mut words = lower
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect::<Vec<_>>();
    if words.first() == Some(&"the") {
        words.remove(0);
    }
    while words.len() > 1 && strings(&TABLE["suffixes"]).any(|s| Some(&s) == words.last()) {
        words.pop();
    }
    while words.len() > 1 && words.last() == Some(&"and") {
        words.pop();
    }
    words.concat()
}
fn tier(name: &str) -> Value {
    let keys = std::iter::once(name)
        .chain(name.split('|'))
        .map(company_key)
        .collect::<Vec<_>>();
    let matches = |list: &Value| strings(list).any(|s| keys.iter().any(|k| s == k));
    let (tier, emoji, label) = if matches(&TABLE["faang"]) {
        ("faang_plus", "🔥", "FAANG+")
    } else if matches(&TABLE["unicorns"]) {
        ("unicorn", "🚀", "Unicorn")
    } else {
        ("other", "", "")
    };
    let sectors: Vec<_> = TABLE["sectors"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|s| matches(&s[1]))
        .map(|s| &s[0])
        .collect();
    json!({"tier":tier,"emoji":emoji,"label":label,"sectors":sectors})
}

static TAG: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?s)<(?:!--.*?--|[a-zA-Z/!][^<>]*)>").unwrap());
fn strip_html(raw: &str) -> String {
    let mut s = raw.to_owned();
    for _ in 0..3 {
        let stripped = TAG.replace_all(&s, " ");
        let decoded = html_escape::decode_html_entities(&stripped);
        if decoded == stripped {
            return stripped.replace(' ', " ");
        }
        s = decoded.into_owned();
    }
    TAG.replace_all(&s, " ").replace(' ', " ")
}

pub fn clean_description(raw: &str, max_chars: usize) -> String {
    let plain = strip_html(raw)
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    if let Some((idx, _)) = plain.char_indices().nth(max_chars) {
        let cut = &plain[..idx];
        return format!(
            "{}…",
            cut.rsplit_once(' ').map_or(cut, |(prefix, _)| prefix)
        );
    }
    plain
}

static CLOSED_TITLE: LazyLock<Regex> = LazyLock::new(|| rule("closed_title"));
static CLOSED: LazyLock<Regex> = LazyLock::new(|| rule("closed"));
pub(crate) mod pay;
pub fn enrich(job: &Value) -> Value {
    let mut out = job.clone();
    let (title, name, location) = (
        text(&job["title"]),
        text(&job["company"]),
        text(&job["location"]),
    );
    let raw = text(&job["description_html"]);
    let desc = if raw.is_empty() {
        text(&job["description"]).to_owned()
    } else {
        clean_description(raw, 3000)
    };
    let combined = format!("{title} {desc}").to_lowercase();
    let flag = |key: &str| strings(&TABLE[key]).any(|s| combined.contains(s));
    out["flags"] = json!({"no_sponsorship":flag("no_sponsorship"),"us_citizenship_required":flag("citizenship")});
    out["is_closed"] = Value::Bool(CLOSED_TITLE.is_match(title) || CLOSED.is_match(&combined));
    out["category"] = category(title, &desc);
    out["company_tier"] = tier(name);
    if job["comp"].as_object().is_none_or(|m| m.is_empty()) {
        out["comp"] = pay::extract(if raw.is_empty() { &desc } else { raw }, location);
    }
    out["description"] = Value::String(desc);
    out["id"] = Value::String(
        format!("{name}-{title}-{location}")
            .to_lowercase()
            .replace(' ', "-")
            .chars()
            .take(100)
            .collect(),
    );
    out
}
