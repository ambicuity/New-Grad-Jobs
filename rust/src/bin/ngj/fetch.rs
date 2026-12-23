//! Fetch a selected set of configured boards, with preflight before network use.
use ngj_core::{http::Http, scrape::run};
use serde_json::Value;
use std::env;

pub fn snapshot(config: &Value, args: &[String]) -> super::Result<Value> {
    let all;
    let args = if args == ["--all"] {
        ngj_core::scrape::plan(config)?;
        all = ngj_core::scrape::enabled_selectors(config);
        &all
    } else {
        args
    };
    let selectors: Vec<_> = args.iter().map(String::as_str).collect();
    if selectors.iter().any(|s| s.starts_with("jobspy:"))
        && env::var("INDEED_API_KEY")
            .ok()
            .is_none_or(|v| v.trim().is_empty())
    {
        return Err("Native Indeed searches require an authorized INDEED_API_KEY".into());
    }
    let http = Http::for_config(config)?;
    let start = std::time::Instant::now();
    let mut snapshot = run(config, &selectors, chrono::Utc::now(), &http)?;
    snapshot["run_duration_seconds"] = serde_json::json!(start.elapsed().as_secs_f64());
    eprintln!(
        "{} fetch tasks, {} raw postings, {} unique jobs, {} curated, {} near misses, {} errors",
        snapshot["boards"],
        snapshot["raw_count"],
        snapshot["unique_count"],
        snapshot["jobs"].as_array().unwrap().len(),
        snapshot["near_misses"].as_array().unwrap().len(),
        snapshot["errors"].as_array().unwrap().len()
    );
    Ok(snapshot)
}
