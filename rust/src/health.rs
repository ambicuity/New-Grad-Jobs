//! Health for the selected set of boards. Board failures and error counts differ.
use crate::boards::text;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

pub fn summary(source: &str, units: usize, raw: usize, jobs: usize, errors: &[Value]) -> Value {
    let mut failed = BTreeSet::new();
    let mut kinds = BTreeMap::<&str, usize>::new();
    for e in errors.iter().filter(|e| e["source"] == source) {
        let name = text(&e["company"]);
        if !name.is_empty() {
            failed.insert(name);
        }
        *kinds.entry(text(&e["kind"])).or_default() += 1;
    }
    let ratio = (units != 0).then(|| {
        // Match Python round(value, 3). Scaling first can create a false
        // halfway case, e.g. two failed boards out of 160.
        let value = failed.len().min(units) as f64 / units as f64;
        format!("{value:.3}")
            .parse::<f64>()
            .expect("formatted finite failure ratio")
    });
    let cooldown = kinds.contains_key("cooldown");
    let status = if cooldown || ratio.is_some_and(|v| v > 0.25) {
        "degraded"
    } else {
        "ok"
    };
    json!({"jobs":jobs,"raw_count":raw,"configured_units":units,"failure_ratio":ratio,
 "in_cooldown":cooldown,"status":status,"errors":{"count":kinds.values().sum::<usize>(),"by_kind":kinds,
 "failed_companies":failed.iter().take(20).collect::<Vec<_>>(),"failed_companies_total":failed.len()}})
}

/// Validate the diagnostic snapshot before trusting it for publication guards.
/// Supplying the configured plan also excludes partial board selections.
pub fn validate_snapshot(snapshot: &Value, plan: Option<&Value>) -> Result<(), String> {
    let order = snapshot["source_order"]
        .as_array()
        .ok_or("missing source order")?;
    let sources = snapshot["sources"]
        .as_object()
        .ok_or("missing source health")?;
    let counts = snapshot["raw_source_counts"]
        .as_object()
        .ok_or("missing source counts")?;
    let errors = snapshot["errors"]
        .as_array()
        .ok_or("missing source errors")?;
    if let Some(plan) = plan
        && (snapshot["config_digest"] != plan["config_digest"]
            || snapshot["source_order"] != plan["sources"]
            || snapshot["boards"] != plan["tasks"]
            || snapshot["company_apis"] != plan["company_apis"])
    {
        return Err("snapshot does not cover the full configured source plan".into());
    }
    let mut seen = BTreeSet::new();
    let mut raw_total = 0u128;
    let mut premerge = 0u128;
    for value in order {
        let name = value
            .as_str()
            .filter(|s| !s.is_empty())
            .ok_or("invalid source name")?;
        if !seen.insert(name) {
            return Err(format!("duplicate source {name}"));
        }
        let source = sources
            .get(name)
            .ok_or_else(|| format!("missing {name} health"))?;
        let units = source["configured_units"]
            .as_u64()
            .ok_or("invalid configured units")?;
        let raw = source["raw_count"].as_u64().ok_or("invalid raw count")?;
        let jobs = counts
            .get(name)
            .and_then(Value::as_u64)
            .ok_or("missing source count")?;
        if plan.is_some_and(|p| p["units"][name] != units)
            || *source != summary(name, units as usize, raw as usize, jobs as usize, errors)
        {
            return Err(format!("inconsistent source health for {name}"));
        }
        raw_total += u128::from(raw);
        premerge += u128::from(jobs);
    }
    if seen.is_empty()
        || seen.len() != sources.len()
        || seen.len() != counts.len()
        || errors
            .iter()
            .any(|e| !seen.contains(text(&e["source"])) || text(&e["kind"]).is_empty())
    {
        return Err("inconsistent source lists".into());
    }
    let number = |key: &str| {
        snapshot[key]
            .as_u64()
            .map(u128::from)
            .ok_or_else(|| format!("invalid {key}"))
    };
    let corpus = &snapshot["corpus"];
    let rows = crate::corpus::validate(corpus)? as u128;
    let blocked = number("blocked_urls")?;
    if corpus["meta"]["tiers"]["out"]
        .as_u64()
        .is_none_or(|out| blocked > u128::from(out))
    {
        return Err("invalid blocked URL count".into());
    }
    if snapshot["generated_at"] != corpus["meta"]["generated_at"]
        || number("raw_count")? != raw_total
        || number("unique_count")? != rows
        || premerge != rows + number("same_posting")? + number("cross_source")?
    {
        return Err("inconsistent raw, deduplicated or corpus totals".into());
    }
    Ok(())
}

pub fn report(snapshot: &Value, jobs: &Value, extended: &Value) -> Result<Value, String> {
    let sources = &snapshot["sources"];
    let order = snapshot["source_order"]
        .as_array()
        .ok_or("missing source order")?;
    let mut zero = vec![];
    let mut degraded = vec![];
    for value in order {
        let name = value.as_str().ok_or("invalid source name")?;
        if sources[name]["jobs"] == 0 {
            zero.push(name);
        }
        if sources[name]["status"] == "degraded" {
            degraded.push(name);
        }
    }
    let rows = jobs["jobs"].as_array().ok_or("missing published jobs")?;
    let companies: BTreeSet<_> = rows
        .iter()
        .map(|j| text(&j["company"]).trim())
        .filter(|s| !s.is_empty())
        .collect();
    let status = if rows.is_empty() {
        "failed"
    } else if !zero.is_empty() || !degraded.is_empty() || snapshot["blocked_urls"] != 0 {
        "degraded"
    } else {
        "ok"
    };
    let last_run = text(&jobs["meta"]["generated_at"]).replace("+00:00", "Z");
    let duration = snapshot["run_duration_seconds"]
        .as_f64()
        .filter(|v| *v >= 0.0 && (v * 10.0).is_finite())
        .ok_or("invalid scrape duration")?;
    Ok(
        json!({"schema_version":"1.1","status":status,"last_run":last_run,"total_jobs":rows.len(),
 "raw_source_counts":snapshot["raw_source_counts"],"source_counts":snapshot["raw_source_counts"],
 "zero_sources":zero,"degraded_sources":degraded,"url_safety_blocked":snapshot["blocked_urls"],
 "run_duration_seconds":(duration*10.).round_ties_even()/10.,"sources":sources,
 "configured_company_apis":snapshot.get("company_apis").unwrap_or(&snapshot["boards"]),"enabled_sources":order.len(),
 "active_hiring_companies":companies.len(),"active_sources":order.len()-zero.len(),
 "near_miss_jobs":extended["meta"]["total_jobs"],"near_miss_reasons":extended["meta"]["reasons"],
 "corpus_jobs":snapshot["corpus"]["meta"]["total"]}),
    )
}
