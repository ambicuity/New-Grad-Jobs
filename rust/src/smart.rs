//! SmartRecruiters list API. The country queries can overlap.
use crate::boards::{Failure, Fetch, text};
use crate::paging::{self, Listing, PAGE, Page};
use serde_json::{Value, json};
use std::time::Duration;

fn location(loc: &Value) -> String {
    let mut place = text(&loc["fullLocation"]).to_owned();
    if place.is_empty() {
        let country = text(&loc["country"]).to_uppercase();
        place = [text(&loc["city"]), text(&loc["region"]), &country]
            .into_iter()
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join(", ");
    }
    if loc["remote"] == true {
        if place.is_empty() {
            return "Remote".into();
        }
        return format!("Remote, {place}");
    }
    place
}

pub fn search(
    company: &str,
    base: &str,
    countries: &[&str],
    worldwide: bool,
    limit: usize,
    timeout: Duration,
    get: &Fetch<'_>,
) -> Listing {
    let base = base.trim().trim_end_matches('/');
    let Some(tenant) = base
        .strip_prefix("https://api.smartrecruiters.com/v1/companies/")
        .and_then(|s| s.strip_suffix("/postings"))
        .filter(|s| !s.is_empty() && !s.contains(['/', '?', '#']))
    else {
        return Listing {
            errors: vec![Failure::Configuration],
            ..Listing::default()
        };
    };
    paging::countries(
        countries,
        worldwide,
        limit,
        None,
        true,
        |country, offset| {
            let mut url = format!("{base}?limit={PAGE}&offset={offset}");
            if !country.is_empty() {
                url.push_str(&format!("&country={country}"));
            }
            let data = get(&url, timeout)?;
            let rows = data["content"].as_array().ok_or(Failure::Malformed)?;
            let total = match &data["totalFound"] {
                Value::Null => 0,
                n => n
                    .as_u64()
                    .or_else(|| text(n).parse().ok())
                    .ok_or(Failure::Malformed)? as usize,
            };
            let jobs=rows.iter().filter_map(|row|{
            let id=paging::id(&row["id"])?;
            Some(json!({"company":company,"title":text(&row["name"]).trim(),"location":location(&row["location"]),
                "url":format!("https://jobs.smartrecruiters.com/{tenant}/{id}"),"source":"SmartRecruiters",
                "posted_at":text(&row["releasedDate"]),"description":""}))
        }).collect();
            Ok(Page {
                jobs,
                total,
                raw: rows.len(),
            })
        },
    )
}
