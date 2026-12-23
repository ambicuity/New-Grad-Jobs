//! Read-only validation of complete scraper exports and assembled Pages artifacts.
use crate::{boards::text, corpus, description_shard, output, publish, rss, safety};
use chrono::DateTime;
use serde_json::Value;
use std::{
    collections::{BTreeSet, HashMap, HashSet},
    fs,
    path::Path,
};

fn load(root: &Path, name: &str) -> Result<Value, String> {
    let bytes = fs::read(root.join(name)).map_err(|e| format!("{name}: {e}"))?;
    serde_json::from_slice(&bytes).map_err(|e| format!("{name}: {e}"))
}

// Rebuild the public rows using the export's clock and recorded first-seen
// timestamps. This covers identity, URL safety, ordering and category counts
// without a second implementation of the publication rules.
fn tier(data: &Value, extended: bool, seen: &mut HashMap<String, String>) -> Result<(), String> {
    let rows = data["jobs"].as_array().ok_or("missing job list")?;
    if !extended && rows.is_empty() {
        return Err("empty curated list".into());
    }
    let now = text(&data["meta"]["generated_at"])
        .parse()
        .map_err(|_| "invalid generated_at")?;
    for (i, row) in rows.iter().enumerate() {
        let id = text(&row["job_id"]);
        let first = text(&row["first_seen"]);
        if DateTime::parse_from_rfc3339(first).is_err()
            || !safety::safe_url(text(&row["url"]).trim())
            || !["category", "company_tier", "flags"]
                .iter()
                .all(|&k| row[k].is_object())
        {
            return Err(format!("invalid job at row {i}"));
        }
        if extended
            && row["near_miss"]["reasons"]
                .as_array()
                .is_none_or(Vec::is_empty)
        {
            return Err(format!("missing near-miss reason at row {i}"));
        }
        if seen.insert(id.to_owned(), first.to_owned()).is_some() {
            return Err(format!("duplicate or overlapping job at row {i}"));
        }
    }
    let expected = output::generate(rows, now, seen, extended)?.data;
    if expected["meta"] != data["meta"] {
        return Err("inconsistent metadata or counts".into());
    }
    if expected["jobs"] != data["jobs"] {
        let index = rows
            .iter()
            .zip(expected["jobs"].as_array().unwrap())
            .take_while(|(a, b)| a == b)
            .count();
        return Err(format!(
            "unexpected job fields, identity or order at row {index}"
        ));
    }
    Ok(())
}

fn descriptions(root: &Path, rows: &[Value]) -> Result<(), String> {
    let published: HashSet<_> = rows.iter().map(|r| text(&r["job_id"])).collect();
    let mut required: HashSet<_> = rows
        .iter()
        .filter(|r| !text(&r["description"]).is_empty())
        .map(|r| text(&r["job_id"]))
        .collect();
    for key in publish::KEYS.chars() {
        let name = format!("descriptions/{key}.json");
        let shard = load(root, &name)?;
        for (id, value) in shard
            .as_object()
            .ok_or_else(|| format!("{name}: expected an object"))?
        {
            if !published.contains(id.as_str())
                || description_shard(id) != Some(key)
                || text(value).is_empty()
            {
                return Err(format!("{name}: unknown, misplaced or empty description"));
            }
            required.remove(id.as_str());
        }
    }
    if let Some(id) = required.into_iter().min() {
        let key = description_shard(id).ok_or("invalid job ID")?;
        return Err(format!(
            "descriptions/{key}.json: missing description for {id}"
        ));
    }
    Ok(())
}

// A cached Explore download can have the right counts but belong to a
// different refresh. Match each selected job once, at the precision available
// in the compact file. The out-of-scope tier has no public detail records.
fn check_corpus(data: &Value, curated: &[Value], extra: &Value) -> Result<usize, String> {
    let total = corpus::validate(data)?;
    let mut selected = HashMap::new();
    for (tier, jobs) in [curated, extra["jobs"].as_array().unwrap()]
        .into_iter()
        .enumerate()
    {
        for job in jobs {
            let key = (tier as u64, text(&job["source"]), text(&job["url"]));
            let day = text(&job["posted_at"]).get(..10).unwrap_or_default();
            selected.insert(key, day);
        }
    }
    for (i, row) in data["rows"].as_array().unwrap().iter().enumerate() {
        let tier = row[6].as_u64().unwrap();
        if tier == 2 {
            continue;
        }
        if selected.remove(&(tier, text(&row[3]), text(&row[7]))) != row[4].as_str() {
            return Err(format!("source, URL, tier or date disagrees at row {i}"));
        }
    }
    if !selected.is_empty() {
        return Err(format!("missing {} published jobs", selected.len()));
    }
    Ok(total)
}

fn names(list: &Value) -> Result<BTreeSet<&str>, String> {
    let values = list.as_array().ok_or("missing source list")?;
    let names = values.iter().map(text).collect::<BTreeSet<_>>();
    if names.len() != values.len() || names.contains("") {
        return Err("invalid or repeated source name".into());
    }
    Ok(names)
}

fn health(report: &Value, rows: &[Value], extra: &Value, total: usize) -> Result<(), String> {
    let sources = report["sources"]
        .as_object()
        .filter(|s| !s.is_empty())
        .ok_or("missing sources")?;
    let counts = report["raw_source_counts"]
        .as_object()
        .ok_or("missing counts")?;
    let mut zero = BTreeSet::new();
    let mut degraded = BTreeSet::new();
    for (name, source) in sources {
        if source["jobs"].as_u64().is_none() || counts.get(name) != Some(&source["jobs"]) {
            return Err(format!("inconsistent source counts for {name}"));
        }
        if source["jobs"] == 0 {
            zero.insert(name.as_str());
        }
        match source["status"].as_str() {
            Some("degraded") => {
                degraded.insert(name.as_str());
            }
            Some("ok") => (),
            _ => return Err(format!("invalid source status for {name}")),
        }
    }
    let companies: HashSet<_> = rows
        .iter()
        .map(|r| text(&r["company"]).trim())
        .filter(|s| !s.is_empty())
        .collect();
    let blocked = report["url_safety_blocked"]
        .as_u64()
        .ok_or("invalid blocked URL count")?;
    let ok = zero.is_empty() && degraded.is_empty() && blocked == 0;
    if report["schema_version"] != "1.1"
        || report["status"] != if ok { "ok" } else { "degraded" }
        || DateTime::parse_from_rfc3339(text(&report["last_run"])).is_err()
        || report["configured_company_apis"].as_u64().is_none()
        || report["run_duration_seconds"]
            .as_f64()
            .is_none_or(|v| v < 0.0)
        || report["enabled_sources"] != sources.len()
        || report["active_sources"] != sources.len() - zero.len()
        || names(&report["zero_sources"])? != zero
        || names(&report["degraded_sources"])? != degraded
        || report["source_counts"] != report["raw_source_counts"]
        || counts.len() != sources.len()
        || report["total_jobs"] != rows.len()
        || report["active_hiring_companies"] != companies.len()
        || report["near_miss_jobs"] != extra["meta"]["total_jobs"]
        || report["corpus_jobs"] != total
        || report["near_miss_reasons"] != extra["meta"]["reasons"]
    {
        return Err("inconsistent health status, counters or time".into());
    }
    Ok(())
}

fn feed_time(xml: &str, name: &str) -> Result<chrono::DateTime<chrono::Utc>, String> {
    xml.split_once("<lastBuildDate>")
        .and_then(|(_, s)| s.split_once("</lastBuildDate>"))
        .and_then(|(stamp, _)| DateTime::parse_from_rfc2822(stamp).ok())
        .map(|t| t.to_utc())
        .ok_or_else(|| format!("{name}: invalid lastBuildDate"))
}

fn feeds(root: &Path, rows: &[Value], site: &str) -> Result<(), String> {
    let read = |name: &str| fs::read_to_string(root.join(name)).map_err(|e| format!("{name}: {e}"));
    let main = read("feed.xml")?;
    let now = feed_time(&main, "feed.xml")?;
    let expected = rss::render(rows, now, site);
    if main != expected["feed.xml"] {
        return Err("feed.xml: RSS differs from the curated export".into());
    }
    // Python reads the clock once for the main feed, then once for all slices.
    let slices = fs::read_dir(root.join("feeds")).map_err(|e| format!("feeds: {e}"))?;
    let mut matched = 0;
    let mut variants = None;
    for entry in slices {
        let path = entry.map_err(|e| format!("feeds: {e}"))?.path();
        if path.extension().is_none_or(|s| s != "xml") {
            continue;
        }
        let name = format!("feeds/{}", path.file_name().unwrap().to_string_lossy());
        let xml = read(&name)?;
        if matched == 0 {
            let stamp = feed_time(&xml, &name)?;
            if stamp != now {
                variants = Some(rss::render(rows, stamp, site));
            }
        }
        if variants.as_ref().unwrap_or(&expected).get(&name) != Some(&xml) {
            return Err(format!("{name}: unexpected feed or stale RSS content"));
        }
        matched += 1;
    }
    if matched + 1 != expected.len() {
        return Err("feeds: missing RSS variant".into());
    }
    Ok(())
}

pub fn check(root: &Path, site: &str) -> Result<usize, String> {
    let jobs = load(root, "jobs.json")?;
    let extra = load(root, "jobs-extended.json")?;
    let mut seen = HashMap::new();
    tier(&jobs, false, &mut seen).map_err(|e| format!("jobs.json: {e}"))?;
    tier(&extra, true, &mut seen).map_err(|e| format!("jobs-extended.json: {e}"))?;
    let rows = jobs["jobs"].as_array().unwrap();
    if load(root, "jobs-index.json")? != publish::build_index(&jobs).map_err(|e| e.to_string())? {
        return Err("jobs-index.json: differs from jobs.json".into());
    }
    descriptions(root, rows)?;
    let total = check_corpus(&load(root, "corpus-index.json")?, rows, &extra)
        .map_err(|e| format!("corpus-index.json: {e}"))?;
    health(&load(root, "health.json")?, rows, &extra, total)
        .map_err(|e| format!("health.json: {e}"))?;
    feeds(root, rows, site)?;
    Ok(rows.len())
}
