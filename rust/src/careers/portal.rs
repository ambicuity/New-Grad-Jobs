use super::{Detail, Page, Row, contents, geo, pattern, selector};
use crate::{
    boards::{Failure, text},
    filter::parse_date,
};
use chrono::{DateTime, NaiveDate, TimeDelta, Utc};
use scraper::Html;
use serde_json::Value;

pattern!(
    ROOT,
    r"^https://[a-z0-9]+-([a-z0-9]+(?:-[a-z0-9]+)*)\.icims\.com$"
);
pattern!(
    LINK,
    r"^https://([a-z0-9-]+)\.icims\.com/jobs/([0-9]+)/[^/?#\s]+/job(?:\?[^#\s]*)?$"
);
pattern!(PAGES, r"Page\s+\d+\s+of\s+(\d+)");
pattern!(DATE, r"\b\d{1,2}/\d{1,2}/\d{4}\b");
pattern!(
    TYPE,
    r"(?i)\b(?:position|employment|job)\s*type\b|\bft\s*/\s*pt\b|\bschedule\b"
);
pattern!(PART, r"(?i)\bpart[\s-]?time\b");
pattern!(FULL, r"(?i)\bfull[\s-]?time\b");
pattern!(TIME, r"T\d{2}:\d{2}:(\d{2}(?:\.\d+)?)");

pub fn tenant(base: &str) -> Option<&str> {
    if base.contains("internal") {
        return None;
    }
    Some(ROOT.captures(base)?.get(1)?.as_str())
}

pub(super) fn parse(base: &str, html: &str) -> Result<Page, Failure> {
    if !html.contains("iCIMS_JobsTable") {
        return Err(Failure::Malformed);
    }
    let expected = tenant(base).ok_or(Failure::Configuration)?;
    let doc = Html::parse_document(html);
    let cards = selector("li.iCIMS_JobCardItem");
    let links = selector("a.iCIMS_Anchor");
    let headings = selector("h3");
    let fields = selector("span, dt, dd");
    let mut count = 0;
    let mut rows = vec![];
    for card in doc.select(&cards) {
        count += 1;
        let Some(a) = card.select(&links).next() else {
            continue;
        };
        let Some(caps) = LINK.captures(a.attr("href").unwrap_or_default().trim()) else {
            continue;
        };
        let host = &caps[1];
        if host.contains("internal") || host.split_once('-').map_or(host, |v| v.1) != expected {
            continue;
        }
        let title = a.select(&headings).next().map(contents).unwrap_or_default();
        if title.is_empty() {
            continue;
        }
        let mut label = String::new();
        let mut location = String::new();
        let mut date = String::new();
        let mut part_time = false;
        for field in card.select(&fields) {
            if field.value().name() == "dt" || field.value().classes().any(|c| c == "field-label") {
                label = contents(field).to_lowercase();
            } else if !label.is_empty() {
                let value = field
                    .attr("title")
                    .filter(|v| !v.is_empty())
                    .map_or_else(|| contents(field), str::to_owned);
                if label.contains("location") && location.is_empty() {
                    location = geo::portal(&value);
                }
                if label.contains("date")
                    && date.is_empty()
                    && let Some(day) = DATE
                        .find(&value)
                        .and_then(|s| NaiveDate::parse_from_str(s.as_str(), "%m/%d/%Y").ok())
                {
                    date = day.to_string();
                }
                if TYPE.is_match(&label) && PART.is_match(&value) && !FULL.is_match(&value) {
                    part_time = true;
                }
                label.clear();
            }
        }
        let key = caps[2].to_owned();
        rows.push(Row {
            url: format!("https://{host}.icims.com/jobs/{key}/job"),
            key,
            title,
            locations: vec![location],
            date,
            part_time,
        });
    }
    let pages = PAGES
        .captures(html)
        .and_then(|c| c[1].parse().ok())
        .unwrap_or_default();
    Ok(Page { rows, count, pages })
}

fn many(value: &Value) -> &[Value] {
    value
        .as_array()
        .map_or_else(|| std::slice::from_ref(value), Vec::as_slice)
}

fn posting(data: &Value, now: DateTime<Utc>) -> Detail {
    let mut date = text(&data["datePosted"]).trim();
    // Some portals substitute the request time on an old posting. Keep the list date in that case.
    if TIME
        .captures(date)
        .is_some_and(|c| c[1].parse::<f64>().unwrap_or_default() != 0.)
        && parse_date(&Value::from(date), now).is_none_or(|d| now - d > TimeDelta::days(365))
    {
        date = "";
    }
    let location = geo::join(many(&data["jobLocation"]).iter().map(|place| {
        let raw = ["addressLocality", "addressRegion", "addressCountry"]
            .map(|k| text(&place["address"][k]).trim())
            .into_iter()
            .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("UNAVAILABLE"))
            .collect::<Vec<_>>()
            .join(", ");
        geo::normalize(&raw, true)
    }));
    let types = many(&data["employmentType"]);
    Detail {
        date: date.into(),
        location,
        html: text(&data["description"]).into(),
        part_time: !types.is_empty()
            && types
                .iter()
                .all(|t| text(t).eq_ignore_ascii_case("PART_TIME")),
    }
}
pub(super) fn detail(html: &str, now: DateTime<Utc>) -> Detail {
    let doc = Html::parse_document(html);
    for block in doc.select(&selector("script[type='application/ld+json']")) {
        let Ok(data) = serde_json::from_str::<Value>(&block.text().collect::<String>()) else {
            continue;
        };
        if let Some(job) = many(&data).iter().find(|v| v["@type"] == "JobPosting") {
            return posting(job, now);
        }
    }
    Detail::default()
}
