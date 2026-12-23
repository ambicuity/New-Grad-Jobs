//! Compare a batch from the Python reference implementation without publishing anything.
use ngj_core::{Matcher, Mode};
use serde_json::Value;
use std::io;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let input: Value = serde_json::from_reader(io::stdin().lock())?;
    let titles = input["titles"].as_array().ok_or("expected titles")?;
    if titles.is_empty() {
        return Err("no titles".into());
    }
    let mut differences = 0;
    for (name, mode) in [
        ("new_grad", Mode::NewGrad),
        ("level", Mode::NewGrad),
        ("strong_new_grad", Mode::NewGrad),
        ("track", Mode::Track),
        ("exclusion", Mode::Exclude),
        ("internship", Mode::Exclude),
    ] {
        let terms = input[name]["terms"]
            .as_array()
            .ok_or("expected terms")?
            .iter()
            .map(|t| t.as_str().ok_or("invalid term"))
            .collect::<Result<Vec<_>, _>>()?;
        let expected = input[name]["matches"]
            .as_array()
            .ok_or("expected matches")?;
        if expected.len() != titles.len() {
            return Err("missing expectations".into());
        }
        let matcher = Matcher::new(mode, &terms)?;
        for (title, reference) in titles.iter().zip(expected) {
            if matcher.matches(title.as_str().ok_or("invalid title")?)
                != reference.as_bool().ok_or("invalid result")?
            {
                differences += 1;
                if differences <= 10 {
                    eprintln!("{name}: {title}");
                }
            }
        }
    }
    if differences > 0 {
        return Err(format!("{differences} mismatches").into());
    }
    println!(
        "All six configured lists agree on {} distinct titles",
        titles.len()
    );
    Ok(())
}
