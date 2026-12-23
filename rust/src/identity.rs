//! Preserve public IDs, including Python's ASCII JSON escaping and Workday's legacy path.
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::fmt::Write;
use url::Url;

fn canonical(input: &str, workday: bool) -> String {
    let raw = input.trim();
    let Ok(url) = Url::parse(raw) else {
        return String::new();
    };
    let host = url.host_str().unwrap_or("").trim_end_matches('.');
    let Some((_, rest)) = raw.split_once("://") else {
        return String::new();
    };
    if !matches!(url.scheme(), "http" | "https") || host.is_empty() || rest.starts_with('/') {
        return String::new();
    }
    let mut out = format!("{}://{host}", url.scheme());
    if let Some(port) = url.port() {
        write!(out, ":{port}").unwrap();
    }
    // URL parsers may re-escape the ATS path. Keep the original bytes for identity.
    let raw_path = rest
        .split(['?', '#'])
        .next()
        .unwrap_or("")
        .split_once('/')
        .map_or("", |(_, p)| p);
    let mut path = String::new();
    for segment in raw_path.split('/').filter(|s| !s.is_empty()) {
        path.push('/');
        path.push_str(segment);
    }
    if workday
        && host.ends_with(".myworkdayjobs.com")
        && let Some(i) = path.find("/job/")
    {
        path.drain(..i);
    }
    out.push_str(&path);
    let mut pairs: Vec<_> = url
        .query_pairs()
        .filter_map(|(k, v)| {
            let key = k.to_lowercase();
            let keep = matches!(
                key.as_str(),
                "gh_jid"
                    | "jk"
                    | "vjk"
                    | "jobid"
                    | "job_id"
                    | "jid"
                    | "id"
                    | "currentjobid"
                    | "opportunityid"
            ) || (key == "cid" && host == "workforcenow.adp.com");
            (keep && !v.is_empty()).then_some((key, v))
        })
        .collect();
    if !pairs.is_empty() {
        pairs.sort_unstable();
        let query = url::form_urlencoded::Serializer::new(String::new())
            .extend_pairs(pairs)
            .finish();
        out.push('?');
        out.push_str(&query.replace('*', "%2A").replace("%7E", "~"));
    }
    out
}

pub fn canonical_url(raw: &str) -> String {
    canonical(raw, false)
}

pub(crate) fn normalized(v: &Value) -> String {
    match v {
        Value::Null => String::new(),
        Value::String(s) => s
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .to_lowercase(),
        _ => v.to_string().to_lowercase(),
    }
}

pub fn job_id(job: &Value) -> String {
    let source = normalized(&job["source"]);
    let url = canonical(job["url"].as_str().unwrap_or(""), source == "workday");
    let fields = if url.is_empty() {
        json!({"company":normalized(&job["company"]),"location":normalized(&job["location"]),"source":source,"title":normalized(&job["title"])})
    } else {
        json!({"source":source,"url":url})
    };
    let mut ascii = String::new();
    for unit in fields.to_string().encode_utf16() {
        if unit < 127 {
            ascii.push(unit as u8 as char);
        } else {
            write!(ascii, "\\u{unit:04x}").unwrap();
        }
    }
    let digest = Sha256::digest(ascii.as_bytes());
    format!("job_{}", &format!("{digest:x}")[..20])
}
