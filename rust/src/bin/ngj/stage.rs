//! Validate the baseline and snapshot before creating an isolated export.
use ngj_core::{
    output::generate,
    publish::{write_artifacts, write_json},
    safety::{collapse, recoverable_outages, workday_counts, workday_rate_limit_problem},
};
use serde_json::Value;
use std::{
    collections::{BTreeMap, HashMap},
    env, fs,
    io::{self, Write},
    path::Path,
};
fn counts(raw: &Value) -> Result<BTreeMap<&str, usize>, String> {
    let map = raw
        .as_object()
        .filter(|m| !m.is_empty())
        .ok_or("missing source counts")?;
    map.iter()
        .map(|(k, v)| {
            Ok((
                k.as_str(),
                v.as_u64().ok_or("invalid source count")? as usize,
            ))
        })
        .collect()
}

#[derive(Default)]
struct Baseline {
    seen: HashMap<String, String>,
    workday: BTreeMap<String, usize>,
    sources: Value,
    history: Value,
}

fn baseline(path: &Path) -> Result<Baseline, Box<dyn std::error::Error>> {
    let index = path.join("jobs-index.json");
    let file = if index.try_exists()? {
        index
    } else {
        path.join("jobs.json")
    };
    let data: Value = serde_json::from_slice(&fs::read(file)?)?;
    let jobs = data["jobs"].as_array().ok_or("invalid baseline")?;
    let total = jobs.len();
    if total == 0 || data["meta"]["total_jobs"] != total {
        return Err("inconsistent baseline".into());
    }
    let mut seen = HashMap::with_capacity(total);
    for job in jobs {
        let id = job["job_id"]
            .as_str()
            .filter(|id| !id.is_empty())
            .ok_or("missing job_id")?;
        let first = job["first_seen"]
            .as_str()
            .filter(|v| !v.is_empty())
            .ok_or("missing first_seen")?;
        chrono::DateTime::parse_from_rfc3339(first).map_err(|_| "invalid first_seen")?;
        if seen.insert(id.to_owned(), first.to_owned()).is_some() {
            return Err("duplicate baseline job_id".into());
        }
    }
    let health_path = path.join("health.json");
    let raw_path = path.join("raw_source_counts.json");
    let previous;
    if health_path.try_exists()? {
        let mut health: Value = serde_json::from_slice(&fs::read(health_path)?)?;
        if health["total_jobs"] != total {
            return Err("baseline health and job totals disagree".into());
        }
        previous = if health.get("raw_source_counts").is_some() {
            health["raw_source_counts"].take()
        } else {
            health["source_counts"].take()
        };
        if raw_path.try_exists()?
            && serde_json::from_slice::<Value>(&fs::read(raw_path)?)? != previous
        {
            return Err("baseline source counts disagree".into());
        }
    } else {
        previous = serde_json::from_slice(&fs::read(raw_path)?)?;
    }

    let history = serde_json::from_slice(&fs::read(path.join("market-history.json"))?)?;
    Ok(Baseline {
        seen,
        workday: workday_counts(jobs),
        sources: previous,
        history,
    })
}

#[derive(Clone, Copy, PartialEq)]
pub enum Mode {
    Replay,
    FullReplay,
    Live,
}

pub fn export(root: &Path, dir: &Path, previous: Option<&Path>, mode: Mode) -> super::Result<()> {
    let full = mode != Mode::Replay;
    if dir.try_exists()? {
        return Err(format!("output already exists: {}", dir.display()).into());
    }
    let baseline = match previous {
        Some(path) => baseline(path)?,
        None if full => return Err("full runs require a previous export".into()),
        None => Baseline {
            history: serde_json::json!({"snapshots":[]}),
            ..Default::default()
        },
    };
    let old = if previous.is_some() {
        counts(&baseline.sources)?
    } else {
        BTreeMap::new()
    };
    let recover = env::var("NGJ_RECOVER_OUTAGE").as_deref() == Ok("1");
    let config = if full || recover {
        super::config(root)?
    } else {
        Value::Null
    };
    let template = full
        .then(|| fs::read_to_string(root.join("README.md")))
        .transpose()?;
    let input: Value = if mode == Mode::Live {
        super::fetch::snapshot(&config, &["--all".into()])?
    } else {
        serde_json::from_reader(io::stdin().lock())?
    };
    let now = input["generated_at"]
        .as_str()
        .ok_or("missing timestamp")?
        .parse()?;
    let current = counts(&input["raw_source_counts"])?;
    // Offline public-row replays lack scrape diagnostics. They can never
    // satisfy a full-run check or an operator-requested outage recovery.
    let has_diagnostics = ["sources", "source_order", "corpus", "errors", "boards"]
        .iter()
        .any(|key| input.get(*key).is_some());
    if full || recover || has_diagnostics {
        let plan = full.then(|| ngj_core::scrape::plan(&config)).transpose()?;
        ngj_core::health::validate_snapshot(&input, plan.as_ref())?;
    }
    let jobs = generate(
        input["jobs"].as_array().ok_or("missing jobs")?,
        now,
        &baseline.seen,
        false,
    )?;
    // Only the guard comparison changes. Both health and the next baseline
    // must report the actual counts, including zeros.
    let mut compared = current.clone();
    if recover {
        for name in recoverable_outages(&config, &input) {
            compared.remove(name);
            eprintln!(
                "::warning::Manual outage recovery for {name}. Skipping its zero-count check."
            );
        }
    }
    let published = jobs.data["jobs"].as_array().unwrap();
    let mut problems = collapse(baseline.seen.len(), published.len(), &old, &compared);
    if let Some(errors) = input["errors"].as_array()
        && let Some(problem) = workday_rate_limit_problem(&baseline.workday, published, errors)
    {
        problems.push(problem);
    }
    if !problems.is_empty() {
        return Err(problems.join(", ").into());
    }
    let near = generate(
        input["near_misses"]
            .as_array()
            .ok_or("missing near misses")?,
        now,
        &baseline.seen,
        true,
    )?;
    let health = if has_diagnostics {
        let tiers = &input["corpus"]["meta"]["tiers"];
        if tiers["curated"] != jobs.data["meta"]["total_jobs"]
            || tiers["near_miss"] != near.data["meta"]["total_jobs"]
        {
            return Err("corpus has inconsistent totals".into());
        }
        Some(ngj_core::health::report(&input, &jobs.data, &near.data)?)
    } else {
        None
    };
    let updated =
        ngj_core::history::merge(&baseline.history, input["jobs"].as_array().unwrap(), now)?;
    let readme = template
        .as_deref()
        .map(|text| ngj_core::readme::render(text, &jobs.data, &config))
        .transpose()?;
    write_artifacts(dir, &jobs.data, &jobs.descriptions, Some(&near.data))?;
    if let Some(readme) = readme {
        fs::File::create_new(dir.join("README.md"))?.write_all(readme.as_bytes())?;
    }
    write_json(&dir.join("market-history.json"), &updated, false)?;
    if health.is_some() {
        write_json(&dir.join("corpus-index.json"), &input["corpus"], false)?;
    }
    let site = super::site_url();
    fs::create_dir(dir.join("feeds"))?;
    for (name, xml) in ngj_core::rss::render(jobs.data["jobs"].as_array().unwrap(), now, &site) {
        fs::File::create_new(dir.join(name))?.write_all(xml.as_bytes())?;
    }
    write_json(&dir.join("raw_source_counts.json"), &current, false)?;
    if let Some(health) = health {
        write_json(&dir.join("health.json"), &health, false)?;
    }
    Ok(())
}
