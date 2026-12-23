//! Local-only board selection and pre-filter snapshot. Never writes to site/public.
use crate::{
    boards::{Board, Failure},
    dedup::deduplicate,
    http::Transport,
    identity::job_id,
    paging::Listing,
    smart, workday,
};
use serde_json::{Value, json};
use std::time::Duration;

mod registry;
mod schedule;
use registry::{Adapter, Target, select};
pub use registry::{enabled_selectors, plan};

fn error_record(target: &Target<'_>, failure: Failure) -> Value {
    let kind = match failure {
        Failure::Timeout => "timeout",
        Failure::Network => "network",
        Failure::Http(429) if target.source == "google" => "forbidden",
        Failure::Http(403) => "forbidden",
        Failure::Http(422) if target.source == "workday" => "config",
        Failure::Http(_) => "http",
        Failure::Cooldown => "cooldown",
        Failure::Malformed => "parse",
        Failure::Configuration => "config",
    };
    let status = if let Failure::Http(code) = failure {
        Some(code)
    } else {
        None
    };
    let company = match target.adapter {
        Adapter::Indeed(task) => format!("indeed:{}:{}", task.term, task.country),
        _ => target.company.into(),
    };
    json!({"source":target.source,"company":company,"kind":kind,"status":status,"message":format!("{failure:?}")})
}

pub fn collect(config: &Value, selectors: &[&str], http: &dyn Transport) -> Result<Value, String> {
    let rules = selectors
        .iter()
        .any(|s| {
            matches!(
                s.split_once(':'),
                Some(("rippling" | "workday" | "icims" | "successfactors", _))
            )
        })
        .then(|| crate::filter::Rules::new(&config["filtering"]))
        .transpose()?;
    collect_inner(config, selectors, http, rules.as_ref(), chrono::Utc::now())
}
fn collect_inner(
    config: &Value,
    selectors: &[&str],
    http: &dyn Transport,
    rules: Option<&crate::filter::Rules>,
    now: chrono::DateTime<chrono::Utc>,
) -> Result<Value, String> {
    let targets = select(config, selectors)?;
    let get = &|url: &str, wait: Duration| http.get(url, wait);
    let wd = workday::Settings::new(&config["apis"]["workday"]);
    let cap = |key: &str| {
        config["apis"][key]["max_jobs_per_company"]
            .as_u64()
            .filter(|n| *n > 0)
            .unwrap_or(1000) as usize
    };
    let settings = &config["apis"]["smartrecruiters"];
    let countries = match settings["countries"].as_array() {
        Some(values) => values
            .iter()
            .map(|v| v.as_str().ok_or("invalid country"))
            .collect::<Result<Vec<_>, _>>()?,
        None => vec!["us", "ca", "in", "gb", "au"],
    };
    let worldwide = config["filtering"]["worldwide"] == true;
    let limit = settings["max_jobs_per_country"]
        .as_u64()
        .filter(|n| *n > 0)
        .unwrap_or(1000) as usize;
    let timeout = Duration::from_secs(15);
    let run = |target: &Target, wait| match target.adapter {
        Adapter::Indeed(task) => task.fetch(&config["apis"]["jobspy"], http),
        Adapter::Graphql(index) => {
            let settings = &config["apis"]["graphql"];
            crate::graphql::fetch(&settings["sources"][index], settings, http)
        }
        Adapter::Google => crate::google::search(&config["apis"]["google"], worldwide, wait, get),
        Adapter::Simple(source) => {
            match Board::new(source, target.company, target.url).list(get, wait) {
                Ok(jobs) => Listing {
                    raw_count: jobs.len(),
                    jobs,
                    errors: vec![],
                },
                Err(error) => Listing {
                    errors: vec![error],
                    ..Listing::default()
                },
            }
        }
        Adapter::Ukg => crate::ukg::search(target.company, target.url, cap("ukg"), wait, http),
        Adapter::Adp => crate::adp::search(target.company, target.url, cap("adp"), wait, get),
        Adapter::Oracle => crate::oracle::search(
            target.company,
            target.url,
            &config["apis"]["oracle_hcm"],
            worldwide,
            get,
        ),
        Adapter::Careers => crate::careers::Site {
            company: target.company,
            url: target.url,
            source: target.source,
            settings: &config["apis"][target.source],
            rules: rules.expect("career sites require title rules"),
            now,
            timeout: wait,
        }
        .search(get),
        Adapter::Workday {
            resolve_country,
            group,
        } => workday::fetch(
            target.company,
            target.url,
            resolve_country,
            group.requests_at_once,
            &wd,
            rules.expect("Workday requires title rules"),
            http,
        ),
        Adapter::Rippling => crate::rippling::search(
            target.company,
            target.url,
            cap("rippling"),
            rules.expect("Rippling requires title rules"),
            wait,
            get,
        ),
        Adapter::Smart => smart::search(
            target.company,
            target.url,
            &countries,
            worldwide,
            limit,
            wait,
            get,
        ),
    };
    let results = schedule::fetch(&targets, wd.workers, |target| {
        let mut result = run(target, timeout);
        if target.source == "icims"
            && result
                .errors
                .iter()
                .any(|e| matches!(e, Failure::Network | Failure::Timeout))
        {
            result = run(target, timeout);
        }
        result
    });
    let mut raw_count = 0;
    let mut counts = std::collections::BTreeMap::<&str, usize>::new();
    let mut order = vec![];
    let mut units = std::collections::BTreeMap::<&str, usize>::new();
    let mut raw = std::collections::BTreeMap::<&str, usize>::new();
    let mut jobs = vec![];
    let mut errors = vec![];
    for (i, mut result) in results {
        let target = &targets[i];
        if target.source != "icims"
            && !matches!(
                target.adapter,
                Adapter::Workday { .. } | Adapter::Google | Adapter::Graphql(_)
            )
            && result
                .errors
                .iter()
                .any(|e| matches!(e, Failure::Timeout | Failure::Network))
        {
            result = run(target, timeout * 2);
        }
        raw_count += result.raw_count;
        if !units.contains_key(target.source) {
            order.push(target.source);
        }
        if matches!(target.source, "google" | "jobspy") {
            units.insert(
                target.source,
                config["apis"][target.source]["search_terms"]
                    .as_array()
                    .map_or(0, Vec::len),
            );
        } else {
            *units.entry(target.source).or_default() += 1;
        }
        *raw.entry(target.source).or_default() += result.raw_count;
        *counts.entry(target.source).or_default() += result.jobs.len();
        jobs.extend(result.jobs);
        errors.extend(
            result
                .errors
                .into_iter()
                .map(|err| error_record(target, err)),
        );
    }
    let kept = deduplicate(&jobs);
    let mut rows = Vec::with_capacity(kept.indices.len());
    for i in kept.indices {
        let mut row = jobs[i].take();
        row["job_id"] = Value::String(job_id(&row));
        rows.push(row);
    }
    let mut sources = json!({});
    for &key in &order {
        sources[key] = crate::health::summary(key, units[key], raw[key], counts[key], &errors);
    }
    let mut summary = json!({"sources":sources,"source_order":order,"raw_source_counts":counts,"raw_count":raw_count,"boards":targets.len(),"company_apis":targets.iter().filter(|t|!matches!(t.source,"google"|"jobspy")).count(),"errors":errors,
      "same_posting":kept.same_posting,"cross_source":kept.cross_source});
    summary["jobs"] = Value::Array(rows);
    Ok(summary)
}

/// A local snapshot, after URL gating and before publication. No writes to the live dataset.
pub fn run(
    config: &Value,
    selectors: &[&str],
    now: chrono::DateTime<chrono::Utc>,
    http: &dyn Transport,
) -> Result<Value, String> {
    let rules = crate::filter::Rules::new(&config["filtering"])?;
    let mut snapshot = collect_inner(config, selectors, http, Some(&rules), now)?;
    snapshot["config_digest"] = Value::String(registry::config_digest(config));
    let Value::Array(mut jobs) = snapshot["jobs"].take() else {
        return Err("missing listing rows".into());
    };
    let split = rules.partition(&jobs, now);
    snapshot["unique_count"] = json!(jobs.len());
    snapshot["generated_at"] = json!(now.to_rfc3339());
    let mut tiers = vec![2; jobs.len()];
    for &i in &split.curated {
        tiers[i] = 0;
    }
    for (i, _) in &split.near {
        tiers[*i] = 1;
    }
    snapshot["corpus"] = crate::corpus::build(&jobs, &tiers, now);
    let boundary = split.curated.len();
    let mut selected: Vec<_> = split.curated.into_iter().map(|i| jobs[i].take()).collect();
    for (i, reasons) in split.near {
        let mut job = jobs[i].take();
        job["near_miss"] = json!({"reasons":reasons});
        selected.push(job);
    }
    drop(jobs);
    let mut rows = crate::boards::hydrate(&selected, 25, Duration::from_secs(15), &|url, wait| {
        http.get(url, wait)
    });
    drop(selected);
    for row in &mut rows {
        *row = crate::enrich::enrich(row);
        row["id"] = row["job_id"].clone();
    }
    let total = rows.len();
    let mut near = rows.split_off(boundary);
    rows.retain(crate::safety::safe_job);
    near.retain(crate::safety::safe_job);
    snapshot["blocked_urls"] = json!(total - rows.len() - near.len());
    snapshot["near_misses"] = Value::Array(near);
    snapshot["jobs"] = Value::Array(rows);
    Ok(snapshot)
}
