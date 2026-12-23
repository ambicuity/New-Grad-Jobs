//! Ordered global and country searches for providers with overlapping 100-row pages.
use crate::boards::{Failure, text};
use serde_json::Value;
use std::{
    collections::HashSet,
    time::{Duration, Instant},
};

pub const PAGE: usize = 100;
#[derive(Default, Debug)]
pub struct Listing {
    pub jobs: Vec<Value>,
    pub raw_count: usize,
    pub errors: Vec<Failure>,
}
pub struct Page {
    pub jobs: Vec<Value>,
    pub raw: usize,
    pub total: usize,
}

pub fn id(value: &Value) -> Option<String> {
    match value {
        Value::String(s) if !s.is_empty() => Some(s.clone()),
        Value::Number(n) if n.as_u64() != Some(0) => Some(n.to_string()),
        _ => None,
    }
}

pub fn countries(
    countries: &[&str],
    worldwide: bool,
    limit: usize,
    budget: Option<Duration>,
    stop_on_unusable_page: bool,
    fetch: impl Fn(&str, usize) -> Result<Page, Failure>,
) -> Listing {
    let start = Instant::now();
    let mut out = Listing::default();
    let mut seen = HashSet::new();
    let global = (worldwide || countries.is_empty()).then_some("");
    for country in global.into_iter().chain(countries.iter().copied()) {
        let mut count = 0;
        for offset in (0..limit).step_by(PAGE) {
            if budget.is_some_and(|b| start.elapsed() >= b) {
                return out;
            }
            let page = match fetch(country, offset) {
                Ok(page) => page,
                Err(error) => {
                    out.errors.push(error);
                    if matches!(error, Failure::Network | Failure::Timeout) {
                        // The retry pass starts at the first query and owns all its results.
                        return Listing {
                            errors: out.errors,
                            ..Listing::default()
                        };
                    }
                    break;
                }
            };
            out.raw_count += page.raw;
            let taken = page.jobs.len().min(limit - count);
            count += taken;
            out.jobs.extend(
                page.jobs
                    .into_iter()
                    .take(taken)
                    .filter(|j| seen.insert(text(&j["url"]).to_owned())),
            );
            if (stop_on_unusable_page && taken == 0)
                || count == limit
                || page.raw < PAGE
                || (page.total > 0 && page.total <= offset + PAGE)
            {
                break;
            }
        }
    }
    out
}
