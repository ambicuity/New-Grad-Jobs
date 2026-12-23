//! Two stable passes matching ngj.dedup. Keep the earliest posting and the richest direct source.
use crate::{boards::text, identity::job_id};
use serde_json::Value;
use std::{
    cmp::Reverse,
    collections::{HashMap, HashSet},
    sync::LazyLock,
};
use unicode_normalization::UnicodeNormalization;

static NOISE: LazyLock<HashSet<&str>> = LazyLock::new(|| {
    "
ab ak al alabama alaska alberta amer america american and anywhere apac ar area arizona arkansas au
australia az based bc br brazil britain ca california canada china city cn co colorado connecticut
ct dc de delaware dl emea england es fl florida fr france ga gb georgia germany greater haryana
hawaii headquarters hi hq hr hybrid ia id idaho ie il illinois in ind india indiana iowa ireland
israel japan jp ka kansas karnataka kentucky kingdom ks ky la latam location locations louisiana ma
maharashtra maine manitoba maryland massachusetts mb md me metro mexico mh mi michigan minnesota
mississippi missouri mn mo montana ms mt multiple mx na nb nc nd ne nebraska netherlands nevada nh
nj nl nm ns nv ny office oh ohio ok oklahoma on onsite ontario or oregon pa pe pennsylvania pl
poland qc quebec region remote ri s saskatchewan sc sd sg singapore site sk spain states telangana
tennessee texas tg tn ts tx u uk united up us usa ut utah va various vermont virginia vt wa
washington wi wisconsin within wv wy wyoming
"
    .split_whitespace()
    .collect()
});
static SUFFIXES: LazyLock<HashSet<&str>> = LazyLock::new(|| {
    "
ag bv co company corp corporation gmbh inc incorporated limited llc ltd pbc plc sa
"
    .split_whitespace()
    .collect()
});

fn fold(input: &str) -> String {
    let ascii = input
        .nfkd()
        .filter(char::is_ascii)
        .collect::<String>()
        .to_ascii_lowercase()
        .replace('&', " and ");
    ascii
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}
fn company(input: &str) -> String {
    let mut name = fold(input);
    while let Some((stem, last)) = name.rsplit_once(' ') {
        if !SUFFIXES.contains(last) {
            break;
        }
        name.truncate(stem.len());
    }
    name
}
fn places(row: &Value) -> HashSet<String> {
    fold(text(&row["location"]))
        .split_whitespace()
        .filter(|w| w.len() > 1 && !NOISE.contains(w) && !w.bytes().all(|b| b.is_ascii_digit()))
        .map(str::to_owned)
        .collect()
}
fn score(row: &Value) -> (usize, usize) {
    let populated = [
        "description",
        "description_html",
        "posted_at",
        "location",
        "comp",
    ]
    .into_iter()
    .filter(|k| match &row[*k] {
        Value::Null => false,
        Value::String(s) => !s.is_empty(),
        Value::Array(a) => !a.is_empty(),
        Value::Object(m) => !m.is_empty(),
        _ => true,
    })
    .count();
    (populated, text(&row["description"]).chars().count())
}
fn direct(source: &str) -> bool {
    !source.is_empty()
        && !["jobspy", "indeed", "linkedin", "glassdoor", "ziprecruiter"]
            .iter()
            .any(|marker| source.contains(marker))
}

pub struct Dedup {
    /// Input positions in stable order. Large descriptions remain with their owner.
    pub indices: Vec<usize>,
    pub same_posting: usize,
    pub cross_source: usize,
}
pub fn deduplicate(input: &[Value]) -> Dedup {
    let mut seen = HashSet::new();
    let rows: Vec<_> = input
        .iter()
        .enumerate()
        .filter_map(|(i, row)| seen.insert(job_id(row)).then_some(i))
        .collect();
    drop(seen);
    let mut groups: HashMap<_, HashMap<String, Vec<usize>>> = HashMap::new();
    for &i in &rows {
        let row = &input[i];
        let name = company(text(&row["company"]));
        let title = fold(text(&row["title"]));
        if !name.is_empty() && !title.is_empty() {
            let source = text(&row["source"]).trim().to_lowercase();
            groups
                .entry((name, title))
                .or_default()
                .entry(source)
                .or_default()
                .push(i);
        }
    }
    let mut removed = HashSet::new();
    for sources in groups.values().filter(|g| g.len() > 1) {
        let (winner, indices) = sources
            .iter()
            .max_by_key(|(name, ids)| {
                (
                    direct(name),
                    ids.iter().map(|&i| score(&input[i])).max(),
                    Reverse(ids[0]),
                )
            })
            .unwrap();
        let locations: Vec<_> = indices.iter().map(|&i| places(&input[i])).collect();
        for (source, ids) in sources {
            if source == winner {
                continue;
            }
            for &i in ids {
                let here = places(&input[i]);
                if locations
                    .iter()
                    .any(|there| here.is_empty() || there.is_empty() || !here.is_disjoint(there))
                {
                    removed.insert(i);
                }
            }
        }
    }
    Dedup {
        same_posting: input.len() - rows.len(),
        cross_source: removed.len(),
        indices: rows.into_iter().filter(|i| !removed.contains(i)).collect(),
    }
}
