//! Native commands use the current checkout and write only to stdout or a fresh directory.
mod fetch;
mod stage;

use serde_json::Value;
use std::{
    env, fs,
    io::{self, Read, Write},
    path::Path,
    process::ExitCode,
};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
const HELP: &str = "Usage: ngj [--root REPOSITORY] COMMAND
  --version, -V                              Show the release version
  plan                                       Show the configured sources without fetching
  scrape --all | PROVIDER:COMPANY ...        Write a diagnostic snapshot to stdout
  stage NEW_DIR [PREVIOUS_DIR]               Replay a snapshot from stdin
  stage --require-all NEW_DIR PREVIOUS_DIR   Check full coverage and stage the README too
  run NEW_DIR PREVIOUS_DIR                   Scrape every source and stage a complete export
  verify DATA_DIR                            Check a complete export or built site in place
  readme JOBS.json                           Render a README from the template on stdin
  seo DATA_DIR NEW_DIR                       Generate static pages and discovery files";

fn config(root: &Path) -> Result<Value> {
    Ok(yaml_serde::from_reader(fs::File::open(
        root.join("config.yml"),
    )?)?)
}

fn site_url() -> String {
    let site = env::var("NGJ_SITE_URL").unwrap_or_default();
    match site.trim() {
        "" => "https://jobs.riteshrana.engineer".into(),
        value => value.into(),
    }
}

fn main() -> Result<ExitCode> {
    let args = env::args().skip(1).collect::<Vec<_>>();
    let (root, args) = match args.as_slice() {
        [flag, root, rest @ ..] if flag == "--root" => (Path::new(root), rest),
        _ => (Path::new("."), args.as_slice()),
    };
    let Some((command, args)) = args.split_first() else {
        return Err(HELP.into());
    };
    match (command.as_str(), args) {
        ("--help" | "-h", []) => println!("{HELP}"),
        ("--version" | "-V", []) => println!("ngj {}", env!("CARGO_PKG_VERSION")),
        ("plan", []) => {
            let plan = ngj_core::scrape::plan(&config(root)?)?;
            serde_json::to_writer_pretty(io::stdout().lock(), &plan)?;
        }
        ("scrape", [_, ..]) => {
            let snapshot = fetch::snapshot(&config(root)?, args)?;
            let mut out = io::BufWriter::new(io::stdout().lock());
            serde_json::to_writer(&mut out, &snapshot)?;
            out.flush()?;
            if !snapshot["errors"].as_array().unwrap().is_empty() {
                return Ok(ExitCode::FAILURE);
            }
        }
        ("run", [dir, prev]) => {
            stage::export(
                root,
                Path::new(dir),
                Some(Path::new(prev)),
                stage::Mode::Live,
            )?;
        }
        ("stage", [flag, dir, prev]) if flag == "--require-all" => {
            stage::export(
                root,
                Path::new(dir),
                Some(Path::new(prev)),
                stage::Mode::FullReplay,
            )?;
        }
        ("stage", [dir, rest @ ..]) if rest.len() <= 1 && !dir.starts_with("--") => {
            stage::export(
                root,
                Path::new(dir),
                rest.first().map(Path::new),
                stage::Mode::Replay,
            )?;
        }
        ("verify", [dir]) => {
            let total = ngj_core::integrity::check(Path::new(dir), &site_url())?;
            println!(
                "Verified {total} jobs, index, descriptions, near misses, corpus, health and feeds"
            );
        }
        ("readme", [jobs]) => {
            let data = serde_json::from_slice(&fs::read(jobs)?)?;
            let mut input = String::new();
            io::stdin().read_to_string(&mut input)?;
            let result = ngj_core::readme::render(&input, &data, &config(root)?)?;
            io::stdout().lock().write_all(result.as_bytes())?;
        }
        ("seo", [input, output]) => {
            ngj_core::seo::site::generate(Path::new(input), Path::new(output), &site_url())?;
        }
        _ => return Err(HELP.into()),
    }
    Ok(ExitCode::SUCCESS)
}
