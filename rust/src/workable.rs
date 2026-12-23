use crate::boards::{Failure, text};
use serde_json::{Value, json};
use std::collections::HashMap;

pub fn validate(url: &str) -> Result<(), Failure> {
    let account = url
        .strip_suffix('/')
        .unwrap_or(url)
        .strip_prefix("https://apply.workable.com/api/v1/widget/accounts/")
        .ok_or(Failure::Configuration)?;
    if account.is_empty()
        || !account
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_".contains(&b))
    {
        return Err(Failure::Configuration);
    }
    Ok(())
}

fn places(row: &Value) -> Vec<String> {
    let (locations, region) = match row["locations"].as_array() {
        Some(l) if !l.is_empty() => (l.as_slice(), "region"),
        _ => (std::slice::from_ref(row), "state"),
    };
    let remote = row["telecommuting"] == true;
    let mut result = Vec::new();
    for loc in locations {
        if loc["hidden"] == true {
            continue;
        }
        let place = ["city", region, "country"]
            .map(|k| text(&loc[k]))
            .into_iter()
            .filter(|p| !p.is_empty())
            .collect::<Vec<_>>()
            .join(", ");
        if !place.is_empty() {
            result.push(if remote && !place.to_lowercase().contains("remote") {
                format!("Remote, {place}")
            } else {
                place
            });
        }
    }
    if remote && result.is_empty() {
        result.push("Remote".into());
    }
    result
}

pub fn parse(company: &str, data: &Value) -> Result<Vec<Value>, Failure> {
    let mut codes = Vec::new();
    let mut groups = HashMap::<&str, Vec<&Value>>::new();
    for row in data["jobs"].as_array().ok_or(Failure::Malformed)? {
        let code = text(&row["shortcode"]);
        if code.trim().is_empty() {
            continue;
        }
        groups
            .entry(code)
            .or_insert_with(|| {
                codes.push(code);
                vec![]
            })
            .push(row);
    }
    Ok(codes.into_iter().map(|code|{
let rows=&groups[code];
let title=rows.iter().map(|r|text(&r["title"]).trim()).find(|s|!s.is_empty()).unwrap_or_default();
let date=rows.iter().filter_map(|r|["published_on","created_at"].into_iter().map(|k|text(&r[k])).find(|s|!s.is_empty())).min().unwrap_or_default();
let mut all=Vec::new();
for p in rows.iter().flat_map(|r|places(r)){if !all.contains(&p){all.push(p);}}
json!({"title":title,"posted_at":date,"company":company,"location":all.join("; "),"source":"Workable","description":"","url":format!("https://apply.workable.com/j/{code}")})
}).collect())
}
