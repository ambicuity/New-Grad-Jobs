//! Daily snapshots in the staging directory only. Never update the tracked history.
use crate::boards::text;
use chrono::{DateTime, Days, SecondsFormat, Utc};
use serde_json::{Value, json};
use std::collections::BTreeMap;

pub fn merge(old: &Value, jobs: &[Value], now: DateTime<Utc>) -> Result<Value, String> {
    let snapshots = old["snapshots"]
        .as_array()
        .ok_or("missing history snapshots")?;
    let today = now.date_naive().to_string();
    let cutoff = now
        .date_naive()
        .checked_sub_days(Days::new(90))
        .ok_or("invalid history date")?
        .to_string();
    let mut entries = vec![];
    for entry in snapshots {
        let date = entry["date"].as_str().ok_or("invalid history snapshot")?;
        if date >= cutoff.as_str() && date != today {
            entries.push(entry.clone());
        }
    }
    let mut categories = BTreeMap::<&str, usize>::new();
    let mut tiers = BTreeMap::<&str, usize>::new();
    let mut companies = BTreeMap::<&str, usize>::new();
    let mut order = vec![];
    for job in jobs {
        let id = text(&job["category"]["id"]).trim();
        if !id.is_empty() {
            *categories.entry(id).or_default() += 1;
        }
        *tiers
            .entry(job["company_tier"]["tier"].as_str().unwrap_or("other"))
            .or_default() += 1;
        let company = job["company"].as_str().unwrap_or("Unknown");
        *companies.entry(company).or_insert_with(|| {
            order.push(company);
            0
        }) += 1;
    }
    // Counter.most_common uses input order to resolve ties.
    order.sort_by_key(|name| std::cmp::Reverse(companies[name]));
    let top: Vec<_> = order
        .iter()
        .take(10)
        .map(|name| json!({"company":name,"jobs":companies[name]}))
        .collect();
    let average = jobs.len() as f64 / companies.len().max(1) as f64;
    let average = format!("{average:.2}")
        .parse::<f64>()
        .map_err(|e| e.to_string())?;
    let precision = if now.timestamp_subsec_micros() == 0 {
        SecondsFormat::Secs
    } else {
        SecondsFormat::Micros
    };
    let timestamp = now.to_rfc3339_opts(precision, false);
    entries.push(json!({"date":today,"timestamp":timestamp,"total_jobs":jobs.len(),"categories":categories,"tiers":tiers,"top_companies":top,"unique_companies":companies.len(),"avg_jobs_per_company":average}));
    entries.sort_by(|a, b| text(&a["date"]).cmp(text(&b["date"])));
    Ok(
        json!({"meta":{"last_updated":timestamp,"total_snapshots":entries.len(),"date_range":{"start":entries[0]["date"],"end":entries[entries.len()-1]["date"]}},"snapshots":entries}),
    )
}
