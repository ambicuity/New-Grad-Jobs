//! Google Careers embeds the search results in the ds:1 script callback.
use crate::{
    boards::{Failure, Fetch, text},
    paging::Listing,
};
use chrono::{DateTime, SecondsFormat};
use regex::Regex;
use serde_json::{Value, json};
use std::{collections::HashSet, sync::LazyLock, time::Duration};

pub const RESULTS: &str = "https://www.google.com/about/careers/applications/jobs/results/";
static DATA: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"AF_initDataCallback\(\{key: 'ds:1', hash: '[^']+', data:([^<]+)\}\);</script>")
        .unwrap()
});
static TAGS: LazyLock<Regex> = LazyLock::new(|| Regex::new("<[^>]+>").unwrap());

fn rows(v: &Value) -> Option<&[Value]> {
    let list = v.as_array()?;
    if list
        .first()
        .and_then(|v| v.get(0))
        .and_then(Value::as_str)
        .is_some_and(|id| !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit()))
    {
        return Some(list);
    }
    list.iter().find_map(rows)
}
fn parse(html: &str) -> Result<Value, Failure> {
    let data = DATA.captures(html).ok_or(Failure::Malformed)?;
    let raw = &data[1];
    let start = raw.find('[').ok_or(Failure::Malformed)?;
    serde_json::Deserializer::from_str(&raw[start..])
        .into_iter()
        .next()
        .ok_or(Failure::Malformed)?
        .map_err(|_| Failure::Malformed)
}
fn job(row: &Value) -> Option<Value> {
    let title = row[1].as_str().filter(|s| !s.trim().is_empty())?;
    let link = row.get(2)?;
    let url = if link.is_null() || link == "" || text(link).contains("/applications/signin?") {
        format!("{RESULTS}{}", text(&row[0]))
    } else {
        link.as_str().filter(|s| !s.trim().is_empty())?.to_owned()
    };
    let company = row[7]
        .as_str()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or("Google");
    let location = row[9]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|loc| loc[0].as_str())
        .collect::<Vec<_>>()
        .join(" | ");
    let posted = if let Some(seconds) = row[12][0].as_f64() {
        let time = DateTime::from_timestamp_micros((seconds * 1e6).round() as i64)?;
        time.to_rfc3339_opts(
            if time.timestamp_subsec_micros() == 0 {
                SecondsFormat::Secs
            } else {
                SecondsFormat::Micros
            },
            false,
        )
    } else {
        String::new()
    };
    let desc = TAGS
        .replace_all(text(&row[10][1]), " ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(500)
        .collect::<String>();
    Some(
        json!({"company":company,"title":title,"location":location,"url":url,"posted_at":posted,"source":"Google Careers","description":desc}),
    )
}
pub fn search(settings: &Value, worldwide: bool, wait: Duration, get: &Fetch<'_>) -> Listing {
    let mut out = Listing::default();
    let mut seen = HashSet::new();
    let pages = settings["max_pages"]
        .as_u64()
        .filter(|n| *n > 0)
        .unwrap_or(3);
    for term in settings["search_terms"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
    {
        let mut query = url::form_urlencoded::Serializer::new(String::new());
        query.append_pair("q", term).append_pair("hl", "en");
        if !worldwide {
            query.append_pair("location", "United States");
        }
        let query = query.finish();
        for n in 1..=pages {
            let url = format!(
                "{RESULTS}?{query}&target_level=EARLY&target_level=INTERN_AND_APPRENTICE&page={n}"
            );
            let data = match get(&url, wait).and_then(|v| parse(text(&v))) {
                Ok(v) => v,
                Err(e) => {
                    out.errors.push(e);
                    return out;
                }
            };
            let Some(items) = rows(&data) else {
                break;
            };
            out.raw_count += items.len();
            let before = out.jobs.len();
            out.jobs.extend(
                items
                    .iter()
                    .filter_map(job)
                    .filter(|j| seen.insert(text(&j["url"]).to_owned())),
            );
            if out.jobs.len() == before {
                break;
            }
        }
    }
    out
}
