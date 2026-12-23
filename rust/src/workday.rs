//! Workday CXS. Keyword searches overlap, and a failed page does not invalidate earlier pages.
use crate::{
    boards::{Failure, parallel, text},
    filter::Rules,
    http::Transport,
    paging::Listing,
};
use percent_encoding::percent_decode_str;
use regex::Regex;
use serde_json::{Value, json};
use std::{
    collections::HashSet,
    sync::{
        LazyLock,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

static HOST: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^([a-z0-9-]+\.)?wd[0-9]+\.myworkdayjobs\.com$").unwrap());
static LOCALE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)^[a-z]{2}-[a-z]{2}$").unwrap());
static COUNT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)^\d+\s+locations?$").unwrap());
static PATH: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)(?:^|/)job/([^/]+)/[^/]").unwrap());

pub struct Site {
    pub(crate) base: String,
    api: String,
    pub(crate) host: String,
}

impl Site {
    pub fn parse(raw: &str) -> Result<Self, Failure> {
        let base = raw.trim_end_matches('/');
        let (host, path) = base
            .strip_prefix("https://")
            .and_then(|s| s.split_once('/'))
            .ok_or(Failure::Configuration)?;
        let parts: Vec<_> = path.split('/').collect();
        if !HOST.is_match(host)
            || parts.iter().any(|p| {
                p.is_empty()
                    || !p
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b"-_".contains(&b))
            })
        {
            return Err(Failure::Configuration);
        }
        let tenant = if host.split('.').count() == 4 {
            host.split('.').next().unwrap()
        } else {
            let i = usize::from(LOCALE.is_match(parts[0]));
            if parts.len() <= i + 1 {
                return Err(Failure::Configuration);
            }
            parts[i]
        };
        let site = parts.last().unwrap();
        Ok(Self {
            base: base.into(),
            host: host.into(),
            api: format!("https://{host}/wday/cxs/{tenant}/{site}/jobs"),
        })
    }
    pub fn api(&self) -> &str {
        &self.api
    }
}

pub trait Session: Sync {
    fn search(&self, payload: &Value) -> Result<Value, Failure>;
    fn detail(&self, path: &str) -> Result<Value, Failure>;
}

pub(crate) fn valid_path(path: &str) -> bool {
    path.starts_with("/job/")
        && path.len() > 5
        && !path.contains("..")
        && !path.to_ascii_lowercase().contains("%2e")
        && !path.contains(['?', '#', '\\'])
        && !path.chars().any(|c| c.is_whitespace() || c.is_control())
}

fn location(item: &Value) -> String {
    let listed = text(&item["locationsText"]);
    if !listed.trim().is_empty() {
        return listed.to_owned();
    }
    let path = text(&item["externalPath"])
        .split(['?', '#'])
        .next()
        .unwrap_or_default();
    let Some(found) = PATH.captures(path) else {
        return String::new();
    };
    percent_decode_str(&found[1])
        .decode_utf8_lossy()
        .split("---")
        .map(|s| {
            s.replace('-', " ")
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ")
        })
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(", ")
}

fn details(payload: &Value, require_country: bool) -> String {
    let info = &payload["jobPostingInfo"];
    let mut primary = text(&info["location"]).trim().to_owned();
    let country = text(&info["country"]["descriptor"]).trim();
    // An additional office alone cannot establish the country of a listed campus.
    if require_country && (primary.is_empty() || country.is_empty()) {
        return String::new();
    }
    let last = primary.rsplit(',').next().unwrap_or_default().trim();
    let alias = country.eq_ignore_ascii_case("united states of america")
        && matches!(
            last.to_lowercase().as_str(),
            "united states" | "usa" | "u.s." | "u.s.a."
        );
    let code = (2..=3).contains(&last.len()) && last.bytes().all(|b| b.is_ascii_uppercase());
    if !primary.is_empty()
        && !country.is_empty()
        && !last.eq_ignore_ascii_case(country)
        && !alias
        && !code
    {
        primary.push_str(", ");
        primary.push_str(country);
    }
    let mut places = vec![];
    if !primary.is_empty() {
        places.push(primary.as_str());
    }
    for place in info["additionalLocations"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|p| text(p).trim())
    {
        if !place.is_empty() && !places.contains(&place) {
            places.push(place);
        }
    }
    places.join("; ")
}

pub(crate) struct Settings<'a> {
    pub workers: usize,
    timeout: Duration,
    budget: Duration,
    page: usize,
    cap: usize,
    lookups: usize,
    queries: Vec<(&'a str, usize)>,
}

impl<'a> Settings<'a> {
    pub fn new(config: &'a Value) -> Self {
        let number = |v: &Value, default| v.as_u64().filter(|n| *n > 0).unwrap_or(default) as usize;
        let cap = number(&config["max_jobs_per_company"], 200);
        let search = &config["search_filters"];
        let per = number(&search["max_jobs_per_keyword"], 200);
        let mut seen = HashSet::new();
        let mut queries = vec![];
        for word in search["title_keywords"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|w| text(w).trim())
        {
            if !word.is_empty() && seen.insert(word) {
                queries.push((word, per));
            }
        }
        if queries.is_empty() {
            queries.push(("", cap));
        }
        Self {
            workers: number(&config["max_workers"], 8),
            timeout: Duration::from_secs(number(&config["timeout"], 6) as u64),
            budget: Duration::from_secs(number(&config["max_seconds_per_company"], 45) as u64),
            page: number(&config["page_limit"], 20).min(20),
            cap,
            lookups: number(&config["max_location_lookups"], 100),
            queries,
        }
    }
}

struct Crawl<'a> {
    settings: &'a Settings<'a>,
    requests_at_once: usize,
    rules: &'a Rules,
    session: &'a dyn Session,
    start: Instant,
    blocked: AtomicBool,
}

impl Crawl<'_> {
    fn query(&self, term: &str, cap: usize) -> Listing {
        let mut result = Listing::default();
        let page = self.settings.page;
        while result.raw_count < cap
            && self.start.elapsed() < self.settings.budget
            && !self.blocked.load(Ordering::Acquire)
        {
            let payload = json!({"appliedFacets":{},"limit":page,"offset":result.raw_count,"searchText":term});
            let mut data = match self.session.search(&payload) {
                Ok(data) => data,
                Err(error) => {
                    if matches!(error, Failure::Http(429)) {
                        self.blocked.store(true, Ordering::Release);
                    }
                    result.errors.push(error);
                    break;
                }
            };
            let Some(Value::Array(mut items)) = data.get_mut("jobPostings").map(Value::take) else {
                result.errors.push(Failure::Malformed);
                break;
            };
            // Count empty placeholders for paging, then remove them before
            // merging. A later query can return a real job at the same path.
            let received = items.len();
            result.raw_count += received;
            items.retain(|j| !text(&j["title"]).trim().is_empty());
            let stop = received < page
                || (!term.is_empty()
                    && !items
                        .iter()
                        .any(|j| self.rules.workday_relevant(text(&j["title"]))));
            result.jobs.extend(items);
            if stop {
                break;
            }
        }
        result
    }
    fn resolve(&self, jobs: &mut [Value], base: &str, resolve_country: bool) {
        // Existing multi-location lookups have first claim on the per-board limit.
        let (mut counts, mut labels) = (Vec::new(), Vec::new());
        for (i, job) in jobs.iter().enumerate() {
            let Some(path) = text(&job["url"]).strip_prefix(base) else {
                continue;
            };
            let place = text(&job["location"]).trim();
            let multi = COUNT.is_match(place);
            if !multi && (!resolve_country || place.is_empty() || place.contains([',', ';', '|'])) {
                continue;
            }
            if valid_path(path) && self.rules.passes_title(text(&job["title"])) {
                let list = if multi { &mut counts } else { &mut labels };
                list.push((i, path, !multi));
            }
        }
        let wanted: Vec<_> = counts
            .into_iter()
            .chain(labels)
            .take(self.settings.lookups)
            .collect();
        let resolved = parallel(
            &wanted,
            self.requests_at_once,
            |(i, path, require_country)| {
                if self.blocked.load(Ordering::Acquire)
                    || self.start.elapsed() >= self.settings.budget
                {
                    return None;
                }
                match self.session.detail(path) {
                    Ok(data) => Some((*i, details(&data, *require_country))),
                    Err(Failure::Http(403 | 429) | Failure::Cooldown) => {
                        self.blocked.store(true, Ordering::Release);
                        None
                    }
                    Err(_) => None,
                }
            },
        );
        for (i, place) in resolved.into_iter().flatten() {
            if !place.is_empty() {
                jobs[i]["location"] = Value::String(place);
            }
        }
    }
}

pub(crate) fn fetch(
    company: &str,
    raw: &str,
    resolve_country: bool,
    requests_at_once: usize,
    settings: &Settings<'_>,
    rules: &Rules,
    http: &dyn Transport,
) -> Listing {
    let opened = Site::parse(raw).and_then(|s| {
        http.workday(&s, settings.timeout)
            .map(|session| (s, session))
    });
    let (site, session) = match opened {
        Ok(v) => v,
        Err(e) => {
            return Listing {
                errors: vec![e],
                ..Listing::default()
            };
        }
    };
    let crawl = Crawl {
        settings,
        requests_at_once,
        rules,
        session: session.as_ref(),
        start: Instant::now(),
        blocked: AtomicBool::new(false),
    };
    let results = parallel(&settings.queries, requests_at_once, |(word, cap)| {
        crawl.query(word, *cap)
    });
    let mut seen = HashSet::new();
    let mut out = Listing::default();
    for result in results {
        out.raw_count += result.raw_count;
        if out.errors.is_empty() {
            out.errors = result.errors;
        }
        for item in result.jobs {
            if out.jobs.len() >= settings.cap {
                break;
            }
            let path = text(&item["externalPath"]);
            let title = text(&item["title"]);
            let key = if path.is_empty() {
                format!("{title}|{}", text(&item["locationsText"]))
            } else {
                path.to_owned()
            };
            if seen.insert(key) {
                out.jobs.push(json!({"company":company,"title":title,"location":location(&item),"url":format!("{}{path}",site.base),"posted_at":item.get("postedOn").cloned().unwrap_or(json!("")),"source":"Workday","description":""}));
            }
        }
    }
    crawl.resolve(&mut out.jobs, &site.base, resolve_country);
    out
}
