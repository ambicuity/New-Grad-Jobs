//! Source order, selection and offline configuration checks.
use crate::boards::Source;
use serde_json::{Value, json};
use std::collections::HashSet;

const ORDER: &[&str] = &[
    "greenhouse",
    "lever",
    "ashby",
    "smartrecruiters",
    "oracle_hcm",
    "rippling",
    "ukg",
    "adp",
    "workable",
    "paylocity",
    "successfactors",
    "icims",
    "google",
    "jobspy",
    "workday",
    "graphql",
];

pub fn enabled_selectors(config: &Value) -> Vec<String> {
    ORDER
        .iter()
        .copied()
        .filter(|&name| {
            let settings = &config["apis"][name];
            let enabled = settings["enabled"]
                .as_bool()
                .unwrap_or(!matches!(name, "workday" | "jobspy" | "graphql"));
            let key = match name {
                "graphql" => "sources",
                "google" | "jobspy" => "search_terms",
                _ => "companies",
            };
            enabled
                && (name == "jobspy"
                    || settings[key]
                        .as_array()
                        .is_some_and(|items| !items.is_empty()))
        })
        .map(|s| format!("{s}:*"))
        .collect()
}

// Board and search counts alone cannot distinguish a changed URL or filter.
// Use the parsed configuration so comments and YAML formatting are irrelevant.
pub(super) fn config_digest(config: &Value) -> String {
    use sha2::{Digest, Sha256};
    format!("{:x}", Sha256::digest(config.to_string()))
}

pub fn plan(config: &Value) -> Result<Value, String> {
    let selectors = enabled_selectors(config);
    let names: Vec<_> = selectors.iter().map(String::as_str).collect();
    let targets = select(config, &names)?;
    let tasks = targets.len();
    let mut sources = vec![];
    let mut units = json!({});
    let mut company_apis = 0;
    let mut searches = 0;
    for t in targets {
        if units.get(t.source).is_none() {
            sources.push(t.source);
        }
        if matches!(t.source, "google" | "jobspy") {
            let terms = config["apis"][t.source]["search_terms"]
                .as_array()
                .map_or(0, Vec::len);
            units[t.source] = json!(terms);
            searches += if t.source == "google" { terms } else { 1 };
        } else {
            if t.source == "workday" {
                crate::workday::Site::parse(t.url)
                    .map_err(|_| format!("invalid Workday board for {}", t.company))?;
            }
            if !crate::safety::safe_url(t.url) || !t.url.starts_with("https://") {
                return Err(format!("invalid board for {}", t.company));
            }
            units[t.source] = json!(units[t.source].as_u64().unwrap_or_default() + 1);
            company_apis += 1;
        }
    }
    Ok(
        json!({"sources":sources,"units":units,"company_apis":company_apis,"searches":searches,
            "tasks":tasks, "config_digest":config_digest(config)}),
    )
}

#[derive(Clone, Copy)]
pub(super) enum Adapter<'a> {
    Indeed(crate::indeed::Search<'a>),
    Simple(Source),
    Smart,
    Rippling,
    Ukg,
    Adp,
    Oracle,
    Workday {
        resolve_country: bool,
        group: WorkdayGroup<'a>,
    },
    Graphql(usize),
    Google,
    Careers,
}

pub(super) struct Target<'a> {
    pub source: &'a str,
    pub company: &'a str,
    pub url: &'a str,
    pub adapter: Adapter<'a>,
}

#[derive(Clone, Copy)]
pub(super) struct WorkdayGroup<'a> {
    pub key: &'a str,
    pub requests_at_once: usize,
}

fn workday_group<'a>(entry: &'a Value, settings: &Value) -> Result<WorkdayGroup<'a>, String> {
    let host = entry["workday_url"]
        .as_str()
        .and_then(|url| url.split('/').nth(2))
        .unwrap_or_default();
    let mut group = WorkdayGroup {
        key: host,
        requests_at_once: 3,
    };
    let Some(serial) = settings.get("serial_clusters") else {
        return Ok(group);
    };
    let cluster = host.rsplit('.').nth(2).unwrap_or_default();
    let invalid = "expected Workday serial_clusters to be a list of cluster IDs such as wd3";
    for value in serial.as_array().ok_or(invalid)? {
        let id = value.as_str().ok_or(invalid)?;
        if !id
            .strip_prefix("wd")
            .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
        {
            return Err(invalid.into());
        }
        if id.eq_ignore_ascii_case(cluster) {
            group = WorkdayGroup {
                key: cluster,
                requests_at_once: 1,
            };
        }
    }
    Ok(group)
}

pub(super) fn select<'a>(
    config: &'a Value,
    selectors: &[&'a str],
) -> Result<Vec<Target<'a>>, String> {
    if selectors.is_empty() {
        return Err("select at least one source:company or source:*".into());
    }
    let mut targets = Vec::new();
    let mut seen = HashSet::new();
    let mut searches = HashSet::new();
    for selector in selectors {
        let (source, name) = selector
            .split_once(':')
            .ok_or_else(|| format!("invalid selector {selector}"))?;
        let settings = &config["apis"][source];
        if settings["enabled"] == false || (source == "graphql" && settings["enabled"] != true) {
            return Err(format!("{source} is disabled"));
        }
        if source == "jobspy" {
            for task in crate::indeed::tasks(settings, name)? {
                if !searches.insert((task.country, task.term)) {
                    continue;
                }
                targets.push(Target {
                    source,
                    company: task.country,
                    url: crate::indeed::API,
                    adapter: Adapter::Indeed(task),
                });
            }
            continue;
        }
        if source == "graphql" {
            let mut found = false;
            for (index, entry) in settings["sources"]
                .as_array()
                .ok_or("missing GraphQL sources")?
                .iter()
                .enumerate()
            {
                let company = entry["name"].as_str().ok_or("missing GraphQL name")?;
                if name != "*" && !name.eq_ignore_ascii_case(company) {
                    continue;
                }
                found = true;
                if seen.insert((source, company)) {
                    targets.push(Target {
                        source,
                        company,
                        url: entry["endpoint"]
                            .as_str()
                            .ok_or("missing GraphQL endpoint")?,
                        adapter: Adapter::Graphql(index),
                    });
                }
            }
            if !found {
                return Err(format!("no configured board for {selector}"));
            }
            continue;
        }
        if source == "google" {
            if name != "*"
                || config["apis"]["google"]["search_terms"]
                    .as_array()
                    .is_none_or(|terms| terms.is_empty())
            {
                return Err("use google:* with configured search terms".into());
            }
            if seen.insert((source, "Google")) {
                targets.push(Target {
                    source,
                    company: "Google",
                    url: crate::google::RESULTS,
                    adapter: Adapter::Google,
                });
            }
            continue;
        }
        let companies = config["apis"][source]["companies"]
            .as_array()
            .ok_or_else(|| format!("missing boards for {source}"))?;
        let mut found = false;
        for entry in companies {
            let company = entry["name"].as_str().ok_or("missing company")?;
            if name != "*" && !name.eq_ignore_ascii_case(company) {
                continue;
            }
            let adapter = match source {
                "lever" => Adapter::Simple(Source::Lever),
                "greenhouse" => Adapter::Simple(Source::Greenhouse),
                "ashby" => Adapter::Simple(Source::Ashby),
                "smartrecruiters" => Adapter::Smart,
                "workable" => Adapter::Simple(Source::Workable),
                "ukg" => Adapter::Ukg,
                "adp" => Adapter::Adp,
                "paylocity" => Adapter::Simple(Source::Paylocity),
                "oracle_hcm" => Adapter::Oracle,
                "icims" | "successfactors" => Adapter::Careers,
                "workday" => Adapter::Workday {
                    group: workday_group(entry, settings)?,
                    resolve_country: match entry.get("resolve_country") {
                        Some(flag) => flag
                            .as_bool()
                            .ok_or_else(|| format!("invalid resolve_country for {company}"))?,
                        None => false,
                    },
                },
                "rippling" => Adapter::Rippling,
                _ => return Err(format!("unsupported source {source}")),
            };
            found = true;
            if seen.insert((source, company)) {
                targets.push(Target {
                    source,
                    company,
                    url: entry[if source == "workday" {
                        "workday_url"
                    } else {
                        "url"
                    }]
                    .as_str()
                    .ok_or("missing board URL")?,
                    adapter,
                });
            }
        }
        if !found {
            return Err(format!("no configured board for {selector}"));
        }
    }
    Ok(targets)
}
