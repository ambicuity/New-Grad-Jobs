//! Compact Explore rows built before consuming the deduplicated listings.
use crate::{
    boards::text,
    enrich::category,
    filter::parse_date,
    safety::{safe_job, safe_url},
};
use chrono::{DateTime, Utc};
use serde_json::{Value, json};

const FIELDS: [&str; 8] = [
    "company",
    "title",
    "location",
    "source",
    "posted_at",
    "category",
    "tier",
    "url",
];

fn tiers([curated, near_miss, out]: [usize; 3]) -> Value {
    json!({"curated":curated, "near_miss":near_miss, "out":out})
}

/// A replay can contain links outside both public job lists. Check these
/// directly before copying the compact rows into a new release.
pub fn validate(corpus: &Value) -> Result<usize, String> {
    let meta = &corpus["meta"];
    let rows = corpus["rows"].as_array().ok_or("missing corpus rows")?;
    if meta["schema_version"] != "corpus-1"
        || meta["fields"] != json!(FIELDS)
        || meta["total"] != rows.len()
        || DateTime::parse_from_rfc3339(text(&meta["generated_at"])).is_err()
    {
        return Err("invalid corpus metadata".into());
    }
    let mut counts = [0; 3];
    for (index, row) in rows.iter().enumerate() {
        let fields = row
            .as_array()
            .filter(|r| r.len() == FIELDS.len())
            .ok_or_else(|| format!("invalid corpus row {index}"))?;
        let tier = fields[6]
            .as_u64()
            .filter(|&t| t <= 2)
            .ok_or_else(|| format!("invalid tier in corpus row {index}"))?;
        if !fields[..6].iter().all(Value::is_string)
            || !fields[7]
                .as_str()
                .is_some_and(|url| url.is_empty() || safe_url(url.trim()))
        {
            return Err(format!(
                "invalid fields or unsafe URL in corpus row {index}"
            ));
        }
        counts[tier as usize] += 1;
    }
    if meta["tiers"] != tiers(counts) {
        return Err("inconsistent corpus tiers".into());
    }
    Ok(rows.len())
}

fn short(v: &Value) -> String {
    text(v)
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(300)
        .collect()
}

pub fn build(jobs: &[Value], tiers: &[usize], now: DateTime<Utc>) -> Value {
    let mut counts = [0usize; 3];
    let mut rows = Vec::with_capacity(jobs.len());
    for (job, &tier) in jobs.iter().zip(tiers) {
        let tier = if tier != 2 && safe_job(job) { tier } else { 2 };
        counts[tier] += 1;
        let title = short(&job["title"]);
        let date = parse_date(&job["posted_at"], now)
            .map(|d| d.date_naive().to_string())
            .unwrap_or_default();
        let link = text(&job["url"]);
        let url = if safe_url(link.trim()) { link } else { "" };
        rows.push(json!([
            short(&job["company"]),
            title,
            short(&job["location"]),
            short(&job["source"]),
            date,
            category(&title, "")["id"],
            tier,
            url
        ]));
    }
    rows.sort_by(|a, b| {
        a[6].as_u64()
            .cmp(&b[6].as_u64())
            .then_with(|| text(&b[4]).cmp(text(&a[4])))
            .then_with(|| text(&a[0]).cmp(text(&b[0])))
            .then_with(|| text(&a[1]).cmp(text(&b[1])))
    });
    let mut corpus = json!({"meta":{"schema_version":"corpus-1","generated_at":now.to_rfc3339(),
        "total":rows.len(),"tiers":self::tiers(counts),"fields":FIELDS}});
    corpus["rows"] = Value::Array(rows);
    corpus
}
