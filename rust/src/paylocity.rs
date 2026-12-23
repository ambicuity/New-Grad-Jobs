//! Extract the public JSON payload from board HTML without executing scripts.
use crate::{
    boards::{Failure, text},
    paging::id,
};
use regex::Regex;
use serde_json::{Value, json};
use std::sync::LazyLock;
static ASSIGN: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"window\.pageData\s*=\s*").unwrap());
pub const PREFIX: &str = "https://recruiting.paylocity.com/Recruiting/Jobs/All/";

pub fn board(raw: &str) -> Result<String, Failure> {
    let guid = raw
        .trim()
        .trim_end_matches('/')
        .strip_prefix(PREFIX)
        .filter(|id| crate::boards::valid_guid(id))
        .ok_or(Failure::Configuration)?;
    Ok(format!("{PREFIX}{}", guid.to_ascii_lowercase()))
}
fn location(job: &Value) -> String {
    let mut place = String::new();
    if job["ShouldDisplayLocation"] != false {
        let loc = &job["JobLocation"];
        place = ["City", "State", "Country"]
            .map(|k| text(&loc[k]))
            .into_iter()
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join(", ");
        if place.is_empty() {
            place = text(&job["LocationName"]).trim().to_owned();
        }
    }
    if job["IsRemote"] == true {
        if place.is_empty() {
            return "Remote".into();
        }
        if !place.to_lowercase().contains("remote") {
            return format!("Remote, {place}");
        }
    }
    place
}
pub fn parse(company: &str, data: &Value) -> Result<Vec<Value>, Failure> {
    let html = data.as_str().ok_or(Failure::Malformed)?;
    let payload = ASSIGN
        .find_iter(html)
        .find_map(|m| {
            let data = serde_json::Deserializer::from_str(&html[m.end()..])
                .into_iter::<Value>()
                .next()?
                .ok()?;
            data["Jobs"].is_array().then_some(data)
        })
        .ok_or(Failure::Malformed)?;
    Ok(payload["Jobs"].as_array().unwrap().iter().filter(|job|job["IsInternal"]!=true).filter_map(|job|{
 let key=id(&job["JobId"])?;
 Some(json!({"company":company,"title":text(&job["JobTitle"]).trim(),"location":location(job),
 "url":format!("https://recruiting.paylocity.com/Recruiting/Jobs/Details/{key}"),"source":"Paylocity","posted_at":text(&job["PublishedDate"]),"description":"","description_html":text(&job["Description"])}))
 }).collect())
}
