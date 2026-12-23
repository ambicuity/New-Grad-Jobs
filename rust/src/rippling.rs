//! Merge per-location rows before fetching posting details.
use crate::{
    boards::{Failure, Fetch, text},
    filter::Rules,
    paging::Listing,
};
use serde_json::{Value, json};
use std::{collections::HashMap, time::Duration};

fn segment(id: &str) -> bool {
    !matches!(id, "" | "." | "..")
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
}

fn page(mut data: Value) -> Result<(Vec<Value>, Option<u64>), Failure> {
    let Some(Value::Array(mut items)) = data.get_mut("items").map(Value::take) else {
        return Err(Failure::Malformed);
    };
    items.retain(|v| !text(&v["id"]).is_empty());
    Ok((items, data["totalPages"].as_u64()))
}

struct Posting {
    item: Value,
    places: Vec<String>,
    names: Vec<String>,
}

fn merge(rows: Vec<Value>) -> Vec<Posting> {
    let mut ordered = Vec::new();
    let mut by_id = HashMap::<String, Posting>::new();
    for mut row in rows {
        let id = text(&row["id"]).to_owned();
        let locations = row["locations"].take();
        let posting = by_id.entry(id.clone()).or_insert_with(|| {
            ordered.push(id);
            Posting {
                item: row,
                places: vec![],
                names: vec![],
            }
        });
        for place in locations.as_array().into_iter().flatten() {
            let name = text(&place["name"]).trim();
            if name.is_empty() || posting.names.iter().any(|p| p == name) {
                continue;
            }
            posting.names.push(name.to_owned());
            posting.places.push(
                if place["workplaceType"] == "REMOTE" && !name.to_lowercase().contains("remote") {
                    format!("Remote, {name}")
                } else {
                    name.to_owned()
                },
            );
        }
    }
    ordered
        .into_iter()
        .filter_map(|id| by_id.remove(&id))
        .collect()
}

fn details(job: &mut Value, data: &Value) {
    job["posted_at"] = json!(text(&data["createdOn"]));
    job["description_html"] = json!(
        ["role", "company"]
            .map(|k| text(&data["description"][k]))
            .into_iter()
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join("\n")
    );
    job["comp"] = data["payRangeDetails"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|p| text(&p["frequency"]).eq_ignore_ascii_case("YEAR"))
        .find_map(|p| {
            crate::ashby::annual_range(&p["rangeStart"], &p["rangeEnd"], &p["currency"], "rippling")
        })
        .unwrap_or(Value::Null);
}

pub fn search(
    company: &str,
    url: &str,
    limit: usize,
    rules: &Rules,
    wait: Duration,
    get: &Fetch<'_>,
) -> Listing {
    let base = url.strip_suffix('/').unwrap_or(url);
    let Some(slug) = base
        .strip_prefix("https://ats.rippling.com/api/v2/board/")
        .and_then(|s| s.strip_suffix("/jobs"))
        .filter(|s| segment(s) && limit > 0)
    else {
        return Listing {
            errors: vec![Failure::Configuration],
            ..Listing::default()
        };
    };
    let mut rows = vec![];
    let mut errors = vec![];
    for i in 0..limit.div_ceil(100) {
        match get(&format!("{base}?page={i}&pageSize=100"), wait).and_then(page) {
            Ok((items, total)) => {
                if items.is_empty() {
                    break;
                }
                rows.extend(items);
                if total.is_some_and(|n| i as u64 + 1 >= n) {
                    break;
                }
            }
            Err(e) => {
                errors.push(e);
                if matches!(e, Failure::Network | Failure::Timeout) {
                    return Listing {
                        errors,
                        ..Listing::default()
                    };
                }
                break;
            }
        }
    }
    let postings = merge(rows);
    let raw_count = postings.len();
    let mut jobs = vec![];
    for posting in postings {
        let item = posting.item;
        let id = text(&item["id"]);
        let title = text(&item["name"]).trim();
        let fallback = format!("https://ats.rippling.com/{slug}/jobs/{id}");
        let link = item["url"]
            .as_str()
            .filter(|s| !s.is_empty())
            .unwrap_or(&fallback);
        let mut job = json!({"company":company,"title":title,"source":"Rippling","location":posting.places.join("; "),"url":link,"posted_at":"","description":""});
        if rules.passes_title(title) {
            let payload = if segment(id) {
                get(&format!("{base}/{id}"), wait)
            } else {
                Err(Failure::Malformed)
            };
            match payload {
                Err(Failure::Http(404 | 410)) => continue,
                Ok(data) if data.is_object() => {
                    if data["unlistedFromSearch"] == true {
                        continue;
                    }
                    details(&mut job, &data);
                }
                other => {
                    errors.push(other.err().unwrap_or(Failure::Malformed));
                    return Listing {
                        errors,
                        ..Listing::default()
                    };
                }
            }
        }
        jobs.push(job);
    }
    Listing {
        jobs,
        raw_count,
        errors,
    }
}
