//! Convert enriched rows into the public schema with a single injected clock.
use crate::{
    boards::text,
    enrich::{TABLE, clean_description},
    filter::parse_date,
    identity::job_id,
    safety::safe_job,
};
use chrono::{DateTime, SecondsFormat, TimeDelta, Utc};
use serde_json::{Value, json};
use std::{
    cmp::Reverse,
    collections::{HashMap, HashSet},
};

pub struct Artifact {
    pub data: Value,
    pub descriptions: Value,
}

fn iso(t: DateTime<Utc>) -> String {
    let precision = if t.timestamp_subsec_micros() == 0 {
        SecondsFormat::Secs
    } else {
        SecondsFormat::Millis
    };
    t.to_rfc3339_opts(precision, true)
}

/// The previous run lacks every job a failed source dropped and all jobs of a new
/// board, so a posting over 48 hours older than its first sighting keeps its own date.
fn first_seen<'a>(
    previous: &'a HashMap<String, String>,
    id: &str,
    posted: &'a str,
    now: &'a str,
) -> &'a str {
    if previous.is_empty() && !posted.is_empty() {
        return posted;
    }
    let seen = previous
        .get(id)
        .filter(|s| !s.is_empty())
        .map_or(now, String::as_str);
    match (
        DateTime::parse_from_rfc3339(seen),
        DateTime::parse_from_rfc3339(posted),
    ) {
        (Ok(first), Ok(date)) if first - date > TimeDelta::hours(48) => posted,
        _ => seen,
    }
}

pub fn generate(
    rows: &[Value],
    now: DateTime<Utc>,
    previous: &HashMap<String, String>,
    extended: bool,
) -> Result<Artifact, String> {
    let mut seen = HashSet::new();
    let mut ordered = vec![];
    for job in rows {
        if !safe_job(job) {
            return Err("unsafe or missing job link".into());
        }
        let id = job_id(job);
        if seen.insert(id.clone()) {
            ordered.push((Reverse(parse_date(&job["posted_at"], now)), id, job));
        }
    }
    ordered.sort_unstable_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
    let mut descriptions = json!({});
    let mut reasons = json!({"level_iii_plus":0,"intern_or_coop":0,"outside_target_countries":0,"older_than_max_age":0});
    let mut counts = HashMap::<&str, usize>::new();
    let mut jobs = Vec::with_capacity(ordered.len());
    let timestamp = iso(now);
    for (Reverse(date), id, job) in ordered {
        let posted = date.map(iso).unwrap_or_default();
        let mut row = json!({"job_id":id,"id":id,"posted_at":posted,"first_seen":first_seen(previous,&id,&posted,&timestamp),"comp":job["comp"],"is_closed":job["is_closed"]==true});
        for key in ["company", "title", "location", "url", "source"] {
            row[key] = json!(text(&job[key]));
        }
        for key in ["category", "company_tier", "flags"] {
            row[key] = job.get(key).cloned().unwrap_or_else(|| json!({}));
        }
        if extended {
            let mut valid = vec![];
            for reason in job["near_miss"]["reasons"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
            {
                if let Some(count) = reasons[reason].as_u64() {
                    reasons[reason] = json!(count + 1);
                    valid.push(reason);
                }
            }
            row["near_miss"] = json!({"reasons":valid});
        } else {
            *counts
                .entry(job["category"]["id"].as_str().unwrap_or("other"))
                .or_default() += 1;
            let snippet = text(&job["description"]);
            row["description"] = json!(snippet);
            let raw = text(&job["description_html"]);
            let full = if raw.is_empty() {
                snippet.to_owned()
            } else {
                clean_description(raw, 50000)
            };
            if !full.is_empty() {
                descriptions[&id] = Value::String(full);
            }
        }
        jobs.push(row);
    }
    let precision = if now.timestamp_subsec_micros() == 0 {
        SecondsFormat::Secs
    } else {
        SecondsFormat::Micros
    };
    let mut meta = json!({"schema_version":"1.1","generated_at":now.to_rfc3339_opts(precision,false),"total_jobs":jobs.len()});
    if extended {
        meta["tier"] = json!("near_miss");
        meta["reasons"] = reasons;
    } else {
        meta["categories"]=Value::Array(TABLE["categories"].as_array().unwrap().iter().map(|c|{
 let id=text(&c["id"]);
 json!({"id":id,"name":c["name"],"emoji":c["emoji"],"count":counts.get(id).copied().unwrap_or_default()})
 }).collect());
    }
    let mut data = json!({"meta":meta});
    data["jobs"] = Value::Array(jobs);
    Ok(Artifact { data, descriptions })
}
