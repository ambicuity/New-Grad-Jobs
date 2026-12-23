//! Process one JSON posting per line, so comparisons don't retain every description in memory.
use ngj_core::enrich::enrich;
use std::io::{self, BufRead, Write};
fn main() -> io::Result<()> {
    let mut stdout = io::BufWriter::new(io::stdout().lock());
    for line in io::stdin().lock().lines() {
        let job: serde_json::Value = serde_json::from_str(&line?)?;
        if !job.is_object() {
            return Err(io::ErrorKind::InvalidData.into());
        }
        serde_json::to_writer(&mut stdout, &enrich(&job))?;
        writeln!(stdout)?;
    }
    stdout.flush()
}
