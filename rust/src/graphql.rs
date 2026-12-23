//! Optional configured careers queries. Preserve partial pages and bound pagination.
use crate::{
    boards::{Failure, text},
    enrich::clean_description,
    http::Transport,
    paging::Listing,
};
use serde_json::{Value, json};
use std::{collections::HashSet, time::Duration};

fn lookup(value: &Value, path: &str) -> Value {
    if path.trim().is_empty() {
        return Value::Null;
    }
    let mut current = std::borrow::Cow::Borrowed(value);
    for k in path.split('.') {
        let next = match current.as_ref() {
            Value::Object(m) => m.get(k),
            Value::Array(rows) => {
                if let Ok(i) = k.parse::<usize>() {
                    rows.get(i)
                } else {
                    let values = rows.iter().filter_map(|r| r.get(k).cloned()).collect();
                    current = std::borrow::Cow::Owned(Value::Array(values));
                    continue;
                }
            }
            _ => None,
        };
        let Some(next) = next else { return Value::Null };
        current = std::borrow::Cow::Owned(next.clone());
    }
    current.into_owned()
}
fn string(value: &Value) -> String {
    match value {
        Value::Null => String::new(),
        Value::String(s) => s.trim().into(),
        Value::Array(v) => v
            .iter()
            .map(string)
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join("; "),
        other => other.to_string(),
    }
}
fn job(company: &str, row: &Value, map: &Value) -> Value {
    let item = if row["node"].is_object() {
        &row["node"]
    } else {
        row
    };
    let mapped = |key: &str| lookup(item, text(&map[key]));
    json!({"company":company,"source":"GraphQL","title":string(&mapped("title")),"url":string(&mapped("url")),
 "posted_at":mapped("posted_at"),"location":string(&mapped("location")),"description":clean_description(&string(&mapped("description")),3000)})
}
pub fn fetch(entry: &Value, settings: &Value, http: &dyn Transport) -> Listing {
    let endpoint = text(&entry["endpoint"]);
    let query = text(&entry["query"]).trim();
    let path = text(&entry["data_path"]);
    let info = text(&entry["page_info_path"]);
    let map = &entry["field_mappings"];
    let mut variables = entry.get("variables").cloned().unwrap_or(json!({}));
    if !variables.is_object()
        || (!map.is_null() && !map.is_object())
        || path.is_empty()
        || !(query.starts_with("query ") || query.starts_with("query(") || query.starts_with('{'))
    {
        return Listing {
            errors: vec![Failure::Configuration],
            ..Listing::default()
        };
    }
    let limit = settings["max_jobs_per_source"]
        .as_u64()
        .filter(|n| *n > 0)
        .unwrap_or(200) as usize;
    let timeout = Duration::from_secs(settings["timeout"].as_u64().filter(|n| *n > 0).unwrap_or(6));
    let mut out = Listing::default();
    let mut seen = HashSet::new();
    while out.jobs.len() < limit {
        let payload = match http.graphql(
            endpoint,
            &json!({"query":query,"variables":variables}),
            timeout,
        ) {
            Ok(v) => v,
            Err(e) => {
                out.errors.push(e);
                break;
            }
        };
        if !payload.is_object()
            || !(payload["errors"].is_null()
                || payload["errors"].as_array().is_some_and(Vec::is_empty))
        {
            out.errors.push(Failure::Malformed);
            break;
        }
        let items = lookup(&payload, path);
        let Some(rows) = items.as_array() else {
            break;
        };
        let count = rows.iter().filter(|r| r.is_object()).count();
        if count == 0 {
            break;
        }
        out.raw_count += count;
        out.jobs.extend(
            rows.iter()
                .filter(|r| r.is_object())
                .take(limit - out.jobs.len())
                .map(|r| job(text(&entry["name"]), r, map)),
        );
        let page = lookup(&payload, info);
        if out.jobs.len() == limit || page["hasNextPage"] != true {
            break;
        }
        let cursor = &page["endCursor"];
        if cursor.is_null() || cursor == "" {
            break;
        }
        if !seen.insert(cursor.to_string()) {
            out.errors.push(Failure::Malformed);
            break;
        }
        variables["after"] = cursor.clone();
    }
    out
}
