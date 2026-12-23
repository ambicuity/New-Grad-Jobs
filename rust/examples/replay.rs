//! Reassemble full text from an existing snapshot, then regenerate and compare each artifact.
use ngj_core::publish::{KEYS, write_artifacts};
use serde_json::{Value, json};
use std::{env, fs, io, path::Path};

fn read(path: &Path) -> io::Result<Value> {
    Ok(serde_json::from_slice(&fs::read(path)?)?)
}

fn main() -> io::Result<()> {
    let args: Vec<_> = env::args_os().collect();
    let [_, input, output] = args.as_slice() else {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "usage: replay INPUT_DIR NEW_OUTPUT_DIR",
        ));
    };
    let input = Path::new(input);
    let output = Path::new(output);
    let jobs = read(&input.join("jobs.json"))?;
    let extended = read(&input.join("jobs-extended.json"))?;
    let mut descriptions = json!({});
    let mut files = vec![
        "jobs.json".to_owned(),
        "jobs-index.json".into(),
        "jobs-extended.json".into(),
    ];
    for key in KEYS.chars() {
        let file = format!("descriptions/{key}.json");
        let shard = read(&input.join(&file))?;
        for (id, value) in shard.as_object().ok_or(io::ErrorKind::InvalidData)? {
            descriptions[id] = value.clone();
        }
        files.push(file);
    }
    write_artifacts(output, &jobs, &descriptions, Some(&extended))?;
    for file in files {
        if read(&input.join(&file))? != read(&output.join(&file))? {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                format!("different JSON in {file}"),
            ));
        }
    }
    println!("Jobs, index, extended tier and all description shards match");
    Ok(())
}
