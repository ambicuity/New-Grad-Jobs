//! Compare each stage independently on the same corpus, with the snapshot's clock.
use ngj_core::{dedup::deduplicate, filter::Rules, identity::job_id};
use serde_json::{Value, json};
use std::io;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let input: Value = serde_json::from_reader(io::stdin().lock())?;
    let jobs = input["jobs"].as_array().ok_or("expected jobs")?;
    let now = input["now"].as_str().ok_or("expected clock")?.parse()?;
    let result = deduplicate(jobs);
    let ids: Vec<_> = jobs.iter().map(job_id).collect();
    let kept: Vec<_> = result.indices.iter().map(|&i| &jobs[i]["_row"]).collect();
    let mut report = json!({"ids":ids,"kept":kept,"same_posting":result.same_posting,"cross_source":result.cross_source});
    for (label, worldwide) in [("worldwide", true), ("regional", false)] {
        let mut config = input["filtering"].clone();
        config["worldwide"] = json!(worldwide);
        let split = Rules::new(&config)?.partition(jobs, now);
        report[label] = json!({"curated":split.curated,"near":split.near});
    }
    serde_json::to_writer(io::stdout().lock(), &report)?;
    Ok(())
}
