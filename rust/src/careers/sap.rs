use super::{Detail, Page, Row, contents, geo, pattern, selector};
use crate::boards::Failure;
use scraper::Html;

pattern!(PATH, r"^/[^/\s@\\?#:][^\s@\\?#:]*/([0-9]+)/?$");
pattern!(
    OPEN,
    r#"(?i)<span\b[^>]*class=["'](?:[^"']*\s)?jobdescription(?:\s[^"']*)?["'][^>]*>"#
);
pattern!(SPAN, r"(?i)<(/?)span\b[^>]*?(/?)>");

pub(super) fn parse(base: &str, html: &str) -> Result<Page, Failure> {
    if !html.contains("id=\"search-wrapper\"") {
        return Err(Failure::Malformed);
    }
    let doc = Html::parse_document(html);
    let blocks = selector("tr.data-row, li.job-tile");
    let links = selector("a.jobTitle-link");
    let fields = selector("span.jobLocation, span.jobDate, div[id]");
    let mut rows = vec![];
    let mut count = 0;
    for block in doc.select(&blocks) {
        count += 1;
        let Some(link) = block.select(&links).next() else {
            continue;
        };
        let path = link.attr("href").unwrap_or_default().trim();
        let Some(caps) = PATH.captures(path) else {
            continue;
        };
        let title = contents(link);
        if title.is_empty() {
            continue;
        }
        let mut values = std::collections::HashMap::new();
        for field in block.select(&fields) {
            let key = if field.value().classes().any(|c| c == "jobDate") {
                "date"
            } else if field.value().classes().any(|c| c == "jobLocation") {
                "location"
            } else {
                let Some((_, tail)) = field.attr("id").and_then(|id| id.rsplit_once("-section-"))
                else {
                    continue;
                };
                let Some(k) = tail.strip_suffix("-value") else {
                    continue;
                };
                k
            };
            values
                .entry(key.to_owned())
                .or_insert_with(|| contents(field));
        }
        let location = values
            .remove("location")
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| {
                ["city", "state", "country"]
                    .iter()
                    .filter_map(|&k| values.get(k).cloned())
                    .filter(|s| !s.is_empty())
                    .collect::<Vec<_>>()
                    .join(", ")
            });
        rows.push(Row {
            key: caps[1].into(),
            title,
            url: format!("{base}{path}"),
            date: values.remove("date").unwrap_or_default(),
            locations: vec![location],
            part_time: false,
        });
    }
    Ok(Page {
        rows,
        count,
        pages: 0,
    })
}

// Keep the original inner HTML so that the shared text cleaner sees the same line breaks.
fn description(html: &str) -> &str {
    let Some(open) = OPEN.find(html) else {
        return "";
    };
    let body = &html[open.end()..];
    let mut depth = 1;
    for tag in SPAN.captures_iter(body) {
        if !tag[2].is_empty() {
            continue;
        }
        if tag[1].is_empty() {
            depth += 1;
        } else {
            depth -= 1;
        }
        if depth == 0 {
            return body[..tag.get(0).unwrap().start()].trim();
        }
    }
    ""
}
pub(super) fn detail(html: &str, countries: bool) -> Detail {
    let doc = Html::parse_document(html);
    let meta = |key: &str| {
        doc.select(&selector(&format!("meta[itemprop='{key}']")))
            .next()
            .and_then(|e| e.attr("content"))
            .unwrap_or_default()
            .trim()
            .to_owned()
    };
    let parts = ["addressLocality", "addressRegion", "addressCountry"].map(meta);
    let known = countries || !parts[2].is_empty();
    let location = geo::normalize(
        &parts
            .into_iter()
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join(", "),
        known,
    );
    Detail {
        date: meta("datePosted"),
        location,
        html: description(html).into(),
        part_time: false,
    }
}
