//! Native rendering of the site's restricted Markdown dialect and content pages.
mod guides;
mod markdown;
mod policy;

use super::{ASSETS, escape, field, text};
use chrono::NaiveDate;
use serde_json::Value;
use std::{collections::HashMap, fs, io, path::Path, sync::LazyLock};

include!(concat!(env!("OUT_DIR"), "/content.rs"));
static STYLE: LazyLock<Value> =
    LazyLock::new(|| serde_json::from_str(include_str!("../../../content.json")).unwrap());

pub(super) struct Document {
    pub slug: &'static str,
    meta: HashMap<String, String>,
    body: String,
    formats: Vec<&'static str>,
    words: usize,
}
impl Document {
    pub fn get(&self, key: &str) -> &str {
        self.meta.get(key).map(String::as_str).unwrap_or_default()
    }
    fn description(&self) -> String {
        let s = self.get("description");
        text::truncate(&text::clean(if s.is_empty() {
            self.get("title")
        } else {
            s
        }))
    }
    fn parse((slug, raw): (&'static str, &'static str), policy: bool) -> Self {
        let normalized = raw.replace("\r\n", "\n");
        let (header, body) = normalized
            .strip_prefix("---\n")
            .and_then(|s| s.split_once("\n---\n"))
            .unwrap_or_else(|| panic!("Missing front matter in {slug}"));
        let meta: HashMap<_, _> = header
            .lines()
            .filter_map(|l| l.split_once(':'))
            .map(|(k, v)| {
                (
                    k.trim().to_owned(),
                    v.trim().trim_matches(['\'', '"']).to_owned(),
                )
            })
            .collect();
        let mut doc = Self {
            slug,
            meta,
            body: body.trim().to_owned(),
            formats: vec![],
            words: 0,
        };
        assert!(!doc.get("title").is_empty(), "Missing title in {slug}");
        for key in if policy {
            ["effective", "updated"]
        } else {
            ["published", "updated"]
        } {
            let raw = doc.get(key);
            let valid =
                NaiveDate::parse_from_str(raw, "%Y-%m-%d").is_ok_and(|d| d.to_string() == raw);
            if !valid {
                assert!(!policy, "Invalid {key} date for {slug}");
                doc.meta.remove(key);
            }
        }
        if !policy {
            doc.words = markdown::count(&doc.body);
            let formats = STYLE["formats"].as_array().unwrap();
            for key in doc
                .meta
                .get("format")
                .into_iter()
                .flat_map(|s| s.split(','))
                .map(str::trim)
            {
                if let Some(f) = formats.iter().find(|f| f["id"] == key) {
                    let id = field(&f["id"]);
                    if !doc.formats.contains(&id) {
                        doc.formats.push(id);
                    }
                }
            }
            if doc.formats.is_empty() {
                doc.formats.push("explainer");
            }
        }
        doc
    }
}

pub(super) static POLICIES: LazyLock<Vec<Document>> = LazyLock::new(|| {
    STYLE["policies"]
        .as_array()
        .unwrap()
        .iter()
        .map(|slug| {
            let file = LEGAL
                .iter()
                .find(|(name, _)| slug == name)
                .expect("Missing policy source");
            Document::parse(*file, true)
        })
        .collect()
});
pub(super) static DOCS: LazyLock<Vec<Document>> = LazyLock::new(|| {
    GUIDES
        .iter()
        .map(|file| Document::parse(*file, false))
        .collect()
});
pub(super) static ORDERED: LazyLock<Vec<&Document>> = LazyLock::new(|| {
    let sections = STYLE["sections"].as_array().unwrap();
    let mut docs = DOCS.iter().collect::<Vec<_>>();
    // Use the same collation as landing pages for guides with identical section and rank.
    docs.sort_by(|a, b| {
        let key = |d: &Document| {
            (
                sections
                    .iter()
                    .position(|s| s == d.get("section"))
                    .unwrap_or(sections.len()),
                d.get("order").parse::<usize>().unwrap_or(999),
            )
        };
        key(a)
            .cmp(&key(b))
            .then_with(|| super::landing::COLLATOR.compare(a.get("title"), b.get("title")))
    });
    docs
});
pub(super) fn write(output: &Path, site: &str) -> io::Result<()> {
    for p in POLICIES.iter() {
        let dir = output.join(p.slug);
        fs::create_dir(&dir)?;
        fs::write(dir.join("index.md"), policy::companion(p))?;
        fs::write(dir.join("index.html"), policy::page(p, site))?;
    }
    guides::write(output, site)
}
