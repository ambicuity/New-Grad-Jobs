//! Local publication checks. URL parsing does not perform DNS lookups.
use serde_json::Value;
use std::{
    collections::{BTreeMap, BTreeSet},
    net::Ipv4Addr,
};
use url::{Host, Url};

fn public_v4(ip: Ipv4Addr) -> bool {
    !matches!(
        ip.octets(),
        [0 | 10 | 127 | 224..=255, ..]
            | [100, 64..=127, ..]
            | [169, 254, ..]
            | [172, 16..=31, ..]
            | [192, 0, 0 | 2, _]
            | [192, 168, ..]
            | [198, 18 | 19, ..]
            | [198, 51, 100, _]
            | [203, 0, 113, _]
    )
}

pub(crate) fn safe_url(link: &str) -> bool {
    let Some((_, rest)) = link.split_once("://") else {
        return false;
    };
    let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
    if authority.is_empty()
        || authority.contains(['\\', '%'])
        || authority.chars().any(char::is_whitespace)
    {
        return false;
    }
    let Ok(url) = Url::parse(link) else {
        return false;
    };
    if !matches!(url.scheme(), "http" | "https") {
        return false;
    }
    match url.host() {
        Some(Host::Ipv4(ip)) => public_v4(ip),
        Some(Host::Ipv6(ip)) => {
            if let Some(v4) = ip.to_ipv4_mapped() {
                return public_v4(v4);
            }
            let [a, b, ..] = ip.segments();
            (0x2000..=0x3fff).contains(&a)
                && !matches!(
                    (a, b),
                    (0x2001, 0..=0x1ff | 0xdb8) | (0x2002, _) | (0x3fff, 0..=0xfff)
                )
        }
        Some(Host::Domain(domain)) => {
            let host = domain.trim_end_matches('.');
            host.contains('.')
                && !host.split('.').any(str::is_empty)
                && host != "metadata.goog"
                && ![
                    "localhost",
                    "local",
                    "internal",
                    "intranet",
                    "lan",
                    "corp",
                    "home",
                    "home.arpa",
                    "test",
                    "invalid",
                    "example",
                ]
                .iter()
                .any(|suffix| {
                    host == *suffix || host.strip_suffix(suffix).is_some_and(|s| s.ends_with('.'))
                })
        }
        None => false,
    }
}

pub fn safe_job(job: &Value) -> bool {
    let mut found = false;
    for url in ["url", "apply_url", "job_url", "link", "absolute_url"]
        .iter()
        .filter_map(|k| job[*k].as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        if !safe_url(url) {
            return false;
        }
        found = true;
    }
    found
}

const SOURCE_COLLAPSE_MIN_PREVIOUS: usize = 100;

fn dropped_over_40_percent(previous: usize, current: usize) -> bool {
    (current as u128) * 5 < (previous as u128) * 3
}

/// Only compare sources included in this run. A disabled board is not an outage.
pub fn collapse(
    previous: usize,
    current: usize,
    old: &BTreeMap<&str, usize>,
    fetched: &BTreeMap<&str, usize>,
) -> Vec<String> {
    let mut errors = vec![];
    if current == 0 {
        errors.push("0 jobs to publish".into());
    }
    if dropped_over_40_percent(previous, current) {
        errors.push(format!(
            "published jobs fell by more than 40% ({previous} → {current})"
        ));
    }
    for (key, count) in fetched {
        if *count == 0
            && old
                .get(key)
                .is_some_and(|n| *n > SOURCE_COLLAPSE_MIN_PREVIOUS)
        {
            errors.push(format!("source {key} returned 0 jobs"));
        }
    }
    errors
}

/// Use the same open curated rows in the public index and in a fresh export.
pub fn workday_counts(jobs: &[Value]) -> BTreeMap<String, usize> {
    let mut counts = BTreeMap::new();
    for job in jobs {
        if job["source"] == "Workday"
            && job["is_closed"] != true
            && let Some(name) = job["company"].as_str().filter(|s| !s.is_empty())
        {
            *counts.entry(name.to_owned()).or_default() += 1;
        }
    }
    counts
}

/// A regional outage can be invisible in the worldwide total. Count each
/// affected employer once even if multiple keyword searches returned 429.
pub fn workday_rate_limit_problem(
    previous: &BTreeMap<String, usize>,
    jobs: &[Value],
    errors: &[Value],
) -> Option<String> {
    let limited: BTreeSet<_> = errors
        .iter()
        .filter(|e| e["source"] == "workday" && e["status"] == 429)
        .filter_map(|e| e["company"].as_str())
        .collect();
    let total = |counts: &BTreeMap<String, usize>| -> usize {
        limited.iter().filter_map(|name| counts.get(*name)).sum()
    };
    let before = total(previous);
    if before <= SOURCE_COLLAPSE_MIN_PREVIOUS {
        return None;
    }
    let after = total(&workday_counts(jobs));
    dropped_over_40_percent(before, after).then(|| {
        format!(
            "rate-limited Workday employers lost more than 40% of open jobs ({before} → {after})"
        )
    })
}

/// Manual recovery is limited to complete provider outages. Inspect the full
/// error list because the health summary only names the first 20 companies.
pub fn recoverable_outages(config: &Value, snapshot: &Value) -> Vec<&'static str> {
    let Some(errors) = snapshot["errors"].as_array() else {
        return Vec::new();
    };
    let mut eligible = Vec::new();
    for name in ["rippling", "icims"] {
        let settings = &config["apis"][name];
        let Some(companies) = settings["companies"].as_array() else {
            continue;
        };
        let source = &snapshot["sources"][name];
        if settings["enabled"] == false
            || companies.is_empty()
            || source["configured_units"] != companies.len()
            || source["raw_count"] != 0
            || source["jobs"] != 0
            || snapshot["raw_source_counts"][name] != 0
            || !snapshot["source_order"]
                .as_array()
                .is_some_and(|order| order.iter().any(|s| s == name))
        {
            continue;
        }
        let expected: BTreeSet<_> = companies
            .iter()
            .filter_map(|c| c["name"].as_str().filter(|s| !s.trim().is_empty()))
            .collect();
        let mut failed = BTreeSet::new();
        let only_outages = errors.iter().filter(|e| e["source"] == name).all(|e| {
            let Some(company) = e["company"].as_str() else {
                return false;
            };
            failed.insert(company);
            match e["kind"].as_str() {
                Some("network" | "timeout") => true,
                Some("forbidden") => e["status"] == 403,
                _ => false,
            }
        });
        if only_outages && expected.len() == companies.len() && failed == expected {
            eligible.push(name);
        }
    }
    eligible
}
