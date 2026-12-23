use crate::{
    boards::{Failure, Fetch, text},
    paging::{self, Listing, PAGE, Page},
};
use serde_json::{Value, json};
use std::time::Duration;

fn job(company: &str, base: &str, data: &Value) -> Option<Value> {
    let slug = paging::id(&data["slug"])?;
    let title = text(&data["title"]).trim();
    let visible = &data["searchable"];
    if !slug
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || b"_-".contains(&b))
        || title.is_empty()
        || visible == false
        || visible == 0
        || matches!(visible.as_str(), Some("false" | "False"))
        || text(&data["employment_type"]).eq_ignore_ascii_case("PART_TIME")
    {
        return None;
    }
    let full = text(&data["full_location"]).trim();
    let place = if full.is_empty() {
        ["city", "state", "country"]
            .map(|k| text(&data[k]).trim())
            .into_iter()
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join(", ")
    } else {
        full.to_owned()
    };
    let html = ["description", "responsibilities", "qualifications"]
        .map(|k| text(&data[k]))
        .into_iter()
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join("\n");
    Some(
        json!({"company":company,"title":title,"location":place,"url":format!("{base}/jobs/{slug}"),"source":"iCIMS","posted_at":text(&data["posted_date"]),"description":"","description_html":html}),
    )
}
pub fn api(
    company: &str,
    base: &str,
    settings: &Value,
    worldwide: bool,
    wait: Duration,
    get: &Fetch<'_>,
) -> Listing {
    let mut countries: Vec<_> = settings["countries"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .collect();
    if countries.is_empty() {
        countries.extend(crate::locations::COUNTRIES_BY_CODE.map(|(_, name)| name));
    }
    let limit = super::positive(settings, "max_jobs_per_country", 1000);
    paging::countries(
        &countries,
        worldwide,
        limit,
        None,
        false,
        |country, offset| {
            let mut url = format!(
                "{base}/api/jobs?page={}&limit={PAGE}&sortBy=posted_date&descending=true",
                offset / PAGE + 1
            );
            if !country.is_empty() {
                url.push_str("&country=");
                url.extend(url::form_urlencoded::byte_serialize(country.as_bytes()));
            }
            let data = get(&url, wait)?;
            let rows = data["jobs"].as_array().ok_or(Failure::Malformed)?;
            let jobs = rows
                .iter()
                .filter_map(|r| job(company, base, &r["data"]))
                .collect();
            Ok(Page {
                raw: rows.len(),
                jobs,
                total: data["totalCount"].as_u64().unwrap_or_default() as usize,
            })
        },
    )
}
