//! Workforce Now. Internal requisition IDs cannot be used in public links.
use crate::{
    boards::{Failure, Fetch, text, valid_guid},
    paging::Listing,
};
use serde_json::{Value, json};
use std::{collections::HashMap, time::Duration};
pub const API: &str = "/mascsr/default/careercenter/public/events/staffing/v1/job-requisitions";
const CAREERS: &str =
    "https://workforcenow.adp.com/mascsr/default/mdf/recruitment/recruitment.html?cid=";
const PAGE: usize = 20;

fn location(job: &Value) -> String {
    let mut places = Vec::new();
    for loc in job["requisitionLocations"].as_array().into_iter().flatten() {
        let mut name = text(&loc["nameCode"]["shortName"]).trim().to_owned();
        if name.is_empty() {
            let addr = &loc["address"];
            name = [
                text(&addr["cityName"]),
                text(&addr["countrySubdivisionLevel1"]["codeValue"]),
            ]
            .into_iter()
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join(", ");
        }
        if !name.is_empty() && !places.contains(&name) {
            places.push(name);
        }
    }
    places.join("; ")
}
fn public_id(job: &Value) -> Option<&str> {
    let field = job["customFieldGroup"]["stringFields"]
        .as_array()?
        .iter()
        .find(|f| f["nameCode"]["codeValue"] == "ExternalJobID")?;
    field["stringValue"]
        .as_str()
        .map(str::trim)
        .filter(|v| !v.is_empty())
}
pub fn search(
    company: &str,
    url: &str,
    limit: usize,
    timeout: Duration,
    get: &Fetch<'_>,
) -> Listing {
    let Some(cid) = url.trim().strip_prefix(CAREERS).filter(|id| valid_guid(id)) else {
        return Listing {
            errors: vec![Failure::Configuration],
            ..Listing::default()
        };
    };
    let careers = format!("{CAREERS}{}", cid.to_ascii_lowercase());
    let mut skip = 0;
    let mut out = Listing::default();
    let mut seen = HashMap::new();
    for _ in 0..=limit.div_ceil(PAGE) {
        let endpoint =
            format!("https://workforcenow.adp.com{API}?cid={cid}&$top={PAGE}&$skip={skip}");
        let data = match get(&endpoint, timeout) {
            Ok(v) => v,
            Err(e @ (Failure::Timeout | Failure::Network)) => {
                return Listing {
                    errors: vec![e],
                    ..Listing::default()
                };
            }
            Err(e) => {
                out.errors.push(e);
                break;
            }
        };
        let Some(rows) = data["jobRequisitions"].as_array() else {
            out.errors.push(Failure::Malformed);
            break;
        };
        let total = data["meta"]["totalNumber"].as_u64().unwrap_or_default() as usize;
        let before = out.jobs.len();
        let mut public = false;
        for row in rows {
            let Some(id) = public_id(row) else { continue };
            public = true;
            let idx = *seen.entry(id.to_owned()).or_insert(out.jobs.len());
            if idx < before || idx >= limit {
                continue;
            }
            let job = json!({"company":company,"title":text(&row["requisitionTitle"]).trim(),"location":location(row),"url":format!("{careers}&jobId={id}"),"source":"ADP","posted_at":text(&row["postDate"]),"description":""});
            if idx == out.jobs.len() {
                out.jobs.push(job);
            } else {
                out.jobs[idx] = job;
            }
        }
        skip += rows.len();
        if rows.is_empty()
            || (public && before == out.jobs.len())
            || out.jobs.len() >= limit
            || (total != 0 && total <= out.jobs.len())
        {
            break;
        }
    }
    out.raw_count = out.jobs.len();
    out
}
