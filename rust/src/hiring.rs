//! Filtering and stable ordering for the interactive Hiring view.
use serde::{Deserialize, Serialize};
use std::{cmp::Ordering, collections::HashSet};

#[derive(Deserialize)]
struct Office {
    label: String,
    country: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Job {
    id: String,
    co: String,
    company_rank: u32,
    hay: String,
    r#type: String,
    tier: String,
    rmt: String,
    visa: bool,
    countries: Vec<String>,
    metros: Vec<Office>,
    near_miss: Vec<String>,
    posted_ts: i64,
    first_seen_ts: Option<i64>,
    salary: Option<f64>,
    currency: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Query {
    terms: Vec<String>,
    r#type: HashSet<String>,
    tier: HashSet<String>,
    rmt: HashSet<String>,
    visa: Option<bool>,
    country: HashSet<String>,
    metro: HashSet<String>,
    include: HashSet<String>,
    company: HashSet<String>,
    saved: Option<HashSet<String>>,
    since: Option<i64>,
    key: String,
    dir: i8,
}

fn allows(set: &HashSet<String>, value: &str) -> bool {
    set.is_empty() || set.contains(value)
}

impl Query {
    // The location sidebar keeps the country selection but ignores metro and company.
    fn matches_base(&self, job: &Job) -> bool {
        job.near_miss
            .iter()
            .all(|reason| self.include.contains(reason))
            && self
                .saved
                .as_ref()
                .is_none_or(|saved| saved.contains(&job.id))
            && allows(&self.r#type, &job.r#type)
            && allows(&self.rmt, &job.rmt)
            && allows(&self.tier, &job.tier)
            && self.visa.is_none_or(|v| v == job.visa)
            && (self.country.is_empty() || job.countries.iter().any(|c| self.country.contains(c)))
            && self
                .since
                .is_none_or(|cutoff| job.first_seen_ts.is_some_and(|seen| seen >= cutoff))
            && self.terms.iter().all(|t| job.hay.contains(t))
    }
    fn matches_metro(&self, job: &Job) -> bool {
        self.metro.is_empty()
            || job
                .metros
                .iter()
                .any(|m| allows(&self.country, &m.country) && self.metro.contains(&m.label))
    }
    fn direction(&self, order: Ordering) -> Ordering {
        if self.dir < 0 { order.reverse() } else { order }
    }
    fn compare(&self, a: &Job, b: &Job) -> Ordering {
        let order = match self.key.as_str() {
            "co" => self.direction(a.company_rank.cmp(&b.company_rank)),
            "posted" => compare_known(
                (a.posted_ts > 0).then_some(a.posted_ts),
                (b.posted_ts > 0).then_some(b.posted_ts),
                |a, b| self.direction(a.cmp(&b)),
            ),
            "comp" => compare_known(a.salary, b.salary, |x, y| {
                // Direction only changes the amount within each currency group.
                currency(&a.currency)
                    .cmp(&currency(&b.currency))
                    .then_with(|| self.direction(x.total_cmp(&y)))
            }),
            _ => return Ordering::Equal,
        };
        order.then_with(|| a.id.encode_utf16().cmp(b.id.encode_utf16()))
    }
}

fn compare_known<T>(
    a: Option<T>,
    b: Option<T>,
    compare: impl FnOnce(T, T) -> Ordering,
) -> Ordering {
    match (a, b) {
        (Some(x), Some(y)) => compare(x, y),
        (None, None) => Ordering::Equal,
        (None, Some(_)) => Ordering::Greater,
        (Some(_), None) => Ordering::Less,
    }
}

fn currency(code: &str) -> (usize, &str) {
    const ORDER: [&str; 5] = ["USD", "CAD", "GBP", "EUR", "INR"];
    (
        ORDER.iter().position(|c| *c == code).unwrap_or(ORDER.len()),
        code,
    )
}

#[derive(Default, Serialize)]
#[serde(rename_all = "camelCase")]
struct Results {
    filtered: Vec<usize>,
    pre_company_filtered: Vec<usize>,
    pre_location_filtered: Vec<usize>,
}

#[cfg_attr(target_arch = "wasm32", wasm_bindgen::prelude::wasm_bindgen)]
pub struct HiringIndex {
    jobs: Vec<Job>,
}

#[cfg_attr(target_arch = "wasm32", wasm_bindgen::prelude::wasm_bindgen)]
impl HiringIndex {
    #[cfg_attr(
        target_arch = "wasm32",
        wasm_bindgen::prelude::wasm_bindgen(constructor)
    )]
    pub fn new(data: &str) -> Result<Self, String> {
        Ok(Self {
            jobs: serde_json::from_str(data).map_err(|e| e.to_string())?,
        })
    }
    pub fn search(&self, request: &str) -> Result<String, String> {
        let q: Query = serde_json::from_str(request).map_err(|e| e.to_string())?;
        let mut result = Results::default();
        for (i, job) in self.jobs.iter().enumerate() {
            if !q.matches_base(job) {
                continue;
            }
            result.pre_location_filtered.push(i);
            if !q.matches_metro(job) {
                continue;
            }
            result.pre_company_filtered.push(i);
            if allows(&q.company, &job.co) {
                result.filtered.push(i);
            }
        }
        result
            .filtered
            .sort_by(|&a, &b| q.compare(&self.jobs[a], &self.jobs[b]));
        serde_json::to_string(&result).map_err(|e| e.to_string())
    }
}

// The initial board needs only summary fields and a date ordering. Keep large
// strings, location lists and search terms out of Wasm until a filter uses them.
#[cfg_attr(target_arch = "wasm32", wasm_bindgen::prelude::wasm_bindgen)]
pub fn posted_order(ids: &str, dates: &[f64], descending: bool) -> Result<Vec<u32>, String> {
    let ids: Vec<String> = serde_json::from_str(ids).map_err(|e| e.to_string())?;
    if dates.len() != ids.len() || ids.len() > u32::MAX as usize {
        return Err("Invalid date column".into());
    }
    // NaN marks rows outside the curated scope. Zero denotes an unknown date.
    let mut order: Vec<_> = (0..ids.len() as u32)
        .filter(|&i| !dates[i as usize].is_nan())
        .collect();
    order.sort_by(|&a, &b| {
        let (a, b) = (a as usize, b as usize);
        let known = |d: f64| (d > 0.).then_some(d);
        compare_known(known(dates[a]), known(dates[b]), |x, y| {
            if descending {
                y.total_cmp(&x)
            } else {
                x.total_cmp(&y)
            }
        })
        .then_with(|| ids[a].encode_utf16().cmp(ids[b].encode_utf16()))
    });
    Ok(order)
}

#[cfg_attr(target_arch = "wasm32", wasm_bindgen::prelude::wasm_bindgen)]
pub fn feed_stats(fields: &[f64], now: f64) -> Result<String, String> {
    let (jobs, tail) = fields.as_chunks::<6>();
    if !tail.is_empty() {
        return Err("Incomplete feed summary row".into());
    }
    let mut companies = HashSet::new();
    let mut mids = Vec::new();
    let (mut open, mut new_today, mut visa) = (0usize, 0usize, 0usize);
    for &[closed, company, posted, clear, low, high] in jobs {
        if closed != 0. {
            continue;
        }
        open += 1;
        companies.insert(company as u32);
        new_today += usize::from(posted > 0. && now - posted < 86_400_000.);
        visa += usize::from(clear != 0.);
        if low.is_finite() && high.is_finite() {
            mids.push((low + high) / 2.);
        }
    }
    mids.sort_unstable_by(f64::total_cmp);
    let n = mids.len();
    let median = (n > 0).then(|| ((mids[(n - 1) / 2] + mids[n / 2]) / 2.).round() as i64);
    let pct = if open == 0 {
        "—".to_string()
    } else {
        format!("{}%", (100. * visa as f64 / open as f64).round() as usize)
    };
    Ok(serde_json::json!({
        "total": jobs.len(), "open": open, "closed": jobs.len()-open,
        "newToday":new_today, "companies":companies.len(),
        "comp":{"median":median,"n":n}, "visaClear":{"n":visa,"pct":pct}
    })
    .to_string())
}
