//! Build the browser index and lazy description payloads from public jobs and full text.
use crate::description_shard;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{self, BufWriter, Write};
use std::path::Path;

pub const KEYS: &str = "0123456789abcdef";
pub type Shards<'a> = BTreeMap<char, BTreeMap<&'a str, &'a str>>;

pub fn build_index(payload: &Value) -> io::Result<Value> {
    let jobs = payload["jobs"]
        .as_array()
        .ok_or(io::ErrorKind::InvalidData)?;
    let mut index = json!({"meta":payload["meta"], "jobs":[]});
    let mut rows = Vec::with_capacity(jobs.len());
    for job in jobs {
        let fields = job.as_object().ok_or(io::ErrorKind::InvalidData)?;
        rows.push(Value::Object(
            fields
                .iter()
                .filter(|(k, _)| *k != "description")
                .map(|(k, v)| (k.clone(), v.clone()))
                .collect(),
        ));
    }
    index["jobs"] = Value::Array(rows);
    Ok(index)
}

pub fn shard_descriptions(descriptions: &Value) -> io::Result<Shards<'_>> {
    let mut shards: Shards = KEYS.chars().map(|key| (key, BTreeMap::new())).collect();
    for (id, text) in descriptions.as_object().ok_or(io::ErrorKind::InvalidData)? {
        let text = text.as_str().ok_or(io::ErrorKind::InvalidData)?;
        if text.is_empty() {
            continue;
        }
        let shard = description_shard(id)
            .and_then(|key| shards.get_mut(&key))
            .ok_or_else(|| {
                io::Error::new(io::ErrorKind::InvalidData, format!("invalid job ID: {id}"))
            })?;
        shard.insert(id, text);
    }
    Ok(shards)
}

/// Create a fresh file and propagate buffered write failures to the caller.
pub fn write_json(path: &Path, value: &impl serde::Serialize, pretty: bool) -> io::Result<()> {
    let mut out = BufWriter::new(File::create_new(path)?);
    if pretty {
        serde_json::to_writer_pretty(&mut out, value)?;
    } else {
        serde_json::to_writer(&mut out, value)?;
    }
    out.write_all(b"\n")?;
    out.flush()
}

/// Write only to a new directory so a local comparison cannot replace live artifacts.
pub fn write_artifacts(
    dir: &Path,
    jobs: &Value,
    descriptions: &Value,
    extended: Option<&Value>,
) -> io::Result<()> {
    let index = build_index(jobs)?;
    let shards = shard_descriptions(descriptions)?;
    fs::create_dir(dir)?;
    let shard_dir = dir.join("descriptions");
    fs::create_dir(&shard_dir)?;
    write_json(&dir.join("jobs.json"), jobs, true)?;
    write_json(&dir.join("jobs-index.json"), &index, false)?;
    if let Some(extra) = extended {
        write_json(&dir.join("jobs-extended.json"), extra, false)?;
    }
    for (key, shard) in shards {
        write_json(&shard_dir.join(format!("{key}.json")), &shard, false)?;
    }
    Ok(())
}
