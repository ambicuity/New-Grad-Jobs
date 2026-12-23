//! Oracle Recruiting Cloud candidate experience API.
use crate::{
    boards::{Failure, Fetch, text},
    paging::{self, Listing, PAGE, Page},
};
use percent_encoding::{NON_ALPHANUMERIC, utf8_percent_encode};
use regex::Regex;
use serde_json::{Value, json};
use std::{sync::LazyLock, time::Duration};

pub const ENDPOINT: &str = "/hcmRestApi/resources/latest/recruitingCEJobRequisitions";
static SITE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^https://([a-z0-9-]+(?:\.[a-z0-9-]+)*\.oraclecloud\.com)/hcmUI/CandidateExperience/[A-Za-z]{2,3}(?:[-_][A-Za-z]{2,4})?/sites/([A-Za-z0-9_-]+)$").unwrap()
});

pub fn search(
    company: &str,
    raw: &str,
    settings: &Value,
    worldwide: bool,
    get: &Fetch<'_>,
) -> Listing {
    let base = raw.trim().trim_end_matches('/');
    let Some(site) = SITE.captures(base) else {
        return Listing {
            errors: vec![Failure::Configuration],
            ..Listing::default()
        };
    };
    let host = &site[1];
    let number = &site[2];
    let positive = |key: &str, fallback| {
        settings[key]
            .as_u64()
            .filter(|n| *n > 0)
            .unwrap_or(fallback)
    };
    let timeout = Duration::from_secs(positive("timeout", 45));
    let budget = Duration::from_secs(positive("max_seconds_per_company", 300));
    let limit = positive("max_jobs_per_country", 1000) as usize;
    let mut countries: Vec<_> = settings["countries"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .collect();
    if countries.is_empty() {
        countries.extend(crate::locations::COUNTRIES_BY_CODE.map(|(_, name)| name));
    }
    paging::countries(
        &countries,
        worldwide,
        limit,
        Some(budget),
        true,
        |country, offset| {
            let mut url = format!(
                "https://{host}{ENDPOINT}?onlyData=true&expand=requisitionList&finder=findReqs;siteNumber={number}"
            );
            if !country.is_empty() {
                const QUERY: &percent_encoding::AsciiSet = &NON_ALPHANUMERIC
                    .remove(b'-')
                    .remove(b'_')
                    .remove(b'.')
                    .remove(b'~');
                let encoded = utf8_percent_encode(country, QUERY);
                url.push_str(&format!(",location={encoded}"));
            }
            url.push_str(&format!(
                ",limit={PAGE},offset={offset},sortBy=POSTING_DATES_DESC"
            ));
            let data = get(&url, timeout)?;
            let search = &data["items"][0];
            let rows = search["requisitionList"]
                .as_array()
                .ok_or(Failure::Malformed)?;
            let jobs=rows.iter().filter_map(|row|{
 let id=paging::id(&row["Id"])?;
 let mut location=text(&row["PrimaryLocation"]).to_owned();
 if text(&row["WorkplaceType"]).to_lowercase().contains("remote"){
 location=if location.is_empty(){"Remote".into()}else{format!("Remote, {location}")};
 }
 Some(json!({"company":company,"title":text(&row["Title"]).trim(),"location":location,"url":format!("{base}/job/{id}"),"posted_at":text(&row["PostedDate"]),"source":"Oracle HCM","description":""}))
 }).collect();
            Ok(Page {
                jobs,
                total: search["TotalJobsCount"].as_u64().unwrap_or_default() as usize,
                raw: rows.len(),
            })
        },
    )
}
