//! Employer-hosted career sites. List requests and follow-up details have different failure policies.
mod geo;
mod icims;
mod portal;
mod sap;
use crate::{
    boards::{Failure, Fetch},
    filter::Rules,
    paging::Listing,
};
use chrono::{DateTime, Utc};
use regex::Regex;
use scraper::{ElementRef, Selector};
use serde_json::{Value, json};
use std::{collections::HashMap, sync::LazyLock, time::Duration};

macro_rules! pattern {
    ($name:ident,$s:literal) => {
        static $name: std::sync::LazyLock<regex::Regex> =
            std::sync::LazyLock::new(|| regex::Regex::new($s).unwrap());
    };
}
use pattern;
static SITE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^https://(?:[a-z0-9-]+\.)+[a-z]{2,}$").unwrap());
pub fn root(raw: &str) -> Option<String> {
    let site = raw.trim().trim_end_matches('/').to_lowercase();
    (SITE.is_match(&site) && crate::safety::safe_url(&site)).then_some(site)
}

struct Row {
    key: String,
    title: String,
    url: String,
    locations: Vec<String>,
    date: String,
    part_time: bool,
}
#[derive(Default)]
struct Detail {
    location: String,
    date: String,
    html: String,
    part_time: bool,
}
struct Page {
    rows: Vec<Row>,
    count: usize,
    pages: usize,
}

fn contents(node: ElementRef<'_>) -> String {
    node.text()
        .flat_map(str::split_whitespace)
        .collect::<Vec<_>>()
        .join(" ")
}
fn selector(query: &str) -> Selector {
    Selector::parse(query).expect("internal CSS selector")
}
fn positive(settings: &Value, key: &str, default: u64) -> usize {
    settings[key].as_u64().filter(|n| *n > 0).unwrap_or(default) as usize
}
fn failure(error: Failure) -> Listing {
    Listing {
        errors: vec![error],
        ..Listing::default()
    }
}

pub struct Site<'a> {
    pub source: &'a str,
    pub company: &'a str,
    pub url: &'a str,
    pub settings: &'a Value,
    pub rules: &'a Rules,
    pub now: DateTime<Utc>,
    pub timeout: Duration,
}
impl Site<'_> {
    pub fn search(&self, get: &Fetch<'_>) -> Listing {
        let Some(base) = root(self.url) else {
            return failure(Failure::Configuration);
        };
        let portal = self.source == "icims";
        if portal && !base.ends_with(".icims.com") {
            return icims::api(
                self.company,
                &base,
                self.settings,
                self.rules.worldwide(),
                self.timeout,
                get,
            );
        }
        if portal && portal::tenant(&base).is_none() {
            return failure(Failure::Configuration);
        }
        let cap = positive(
            self.settings,
            if portal {
                "max_jobs_per_portal"
            } else {
                "max_jobs_per_company"
            },
            1000,
        );
        let mut details = positive(
            self.settings,
            if portal {
                "max_details_per_portal"
            } else {
                "max_details_per_company"
            },
            100,
        );
        let mut seen = HashMap::<String, usize>::new();
        let mut rows: Vec<Row> = vec![];
        let mut errors = vec![];
        let mut offset = 0;
        for number in 0..cap.div_ceil(10) + 2 {
            let url = if portal {
                format!("{base}/jobs/search?ss=1&in_iframe=1&pr={number}")
            } else {
                format!(
                    "{base}/search/?q=&sortColumn=referencedate&sortDirection=desc&locale=en_US&startrow={offset}"
                )
            };
            let page = get(&url, self.timeout).and_then(|v| {
                let html = v.as_str().ok_or(Failure::Malformed)?;
                if portal {
                    portal::parse(&base, html)
                } else {
                    sap::parse(&base, html)
                }
            });
            let page = match page {
                Ok(p) => p,
                Err(e @ (Failure::Network | Failure::Timeout)) => return failure(e),
                Err(e) => {
                    errors.push(e);
                    break;
                }
            };
            offset += page.count;
            let before = rows.len();
            for row in page.rows {
                if let Some(&idx) = seen.get(&row.key) {
                    if !portal {
                        rows[idx].locations.extend(row.locations);
                    }
                } else if rows.len() < cap {
                    seen.insert(row.key.clone(), rows.len());
                    rows.push(row);
                }
            }
            if rows.len() == before
                || rows.len() == cap
                || page.count == 0
                || (page.pages > 0 && number + 1 >= page.pages)
            {
                break;
            }
        }
        let country = !portal
            && rows
                .iter()
                .flat_map(|r| &r.locations)
                .any(|p| geo::explicit(p));
        let raw_count = rows.len();
        let mut jobs = vec![];
        for row in rows {
            if row.part_time {
                continue;
            }
            let place = if portal {
                geo::join(row.locations)
            } else {
                geo::join(row.locations.iter().map(|p| geo::normalize(p, country)))
            };
            let mut job = json!({"company":self.company,"title":row.title,"location":place,"url":row.url,"source":if portal{"iCIMS"}else{"SuccessFactors"},"posted_at":row.date,"description":""});
            if details > 0
                && self.rules.passes_title(&row.title)
                && (self.rules.worldwide() || crate::locations::eligible(&place))
            {
                details -= 1;
                let url = if portal {
                    format!("{}?in_iframe=1", row.url)
                } else {
                    row.url
                };
                let result = get(&url, self.timeout).and_then(|data| {
                    let html = data.as_str().ok_or(Failure::Malformed)?;
                    Ok(if portal {
                        portal::detail(html, self.now)
                    } else {
                        sap::detail(html, country)
                    })
                });
                match result {
                    Ok(d) => {
                        if d.part_time {
                            continue;
                        }
                        if !d.location.is_empty() && (!portal || place.is_empty()) {
                            job["location"] = json!(d.location);
                        }
                        if !d.date.is_empty() {
                            job["posted_at"] = json!(d.date);
                        }
                        job["description_html"] = json!(d.html);
                    }
                    Err(Failure::Http(404 | 410)) => continue,
                    Err(e) => {
                        errors.push(e);
                        if !portal || matches!(e, Failure::Timeout | Failure::Network) {
                            return Listing {
                                errors,
                                ..Listing::default()
                            };
                        }
                    }
                }
            }
            jobs.push(job);
        }
        Listing {
            jobs,
            errors,
            raw_count,
        }
    }
}
