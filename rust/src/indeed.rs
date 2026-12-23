//! Native client for the configured Indeed searches. Retain the historical source label for IDs.
use crate::{
    boards::{Failure, text},
    enrich::pay,
    http::Transport,
    paging::Listing,
};
use chrono::DateTime;
use serde_json::{Value, json};
use std::collections::HashSet;
pub const API: &str = "https://apis.indeed.com/graphql";

// (public URL subdomain, request country code) for configured markets.
fn region(name: &str) -> Option<(&'static str, &'static str)> {
    match name {
        "USA" => Some(("www", "US")),
        "Canada" => Some(("ca", "CA")),
        "India" => Some(("in", "IN")),
        "UK" => Some(("uk", "GB")),
        "New Zealand" => Some(("nz", "NZ")),
        "Australia" => Some(("au", "AU")),
        "Germany" => Some(("de", "DE")),
        "China" => Some(("cn", "CN")),
        "Argentina" => Some(("ar", "AR")),
        "Austria" => Some(("at", "AT")),
        "Bahrain" => Some(("bh", "BH")),
        "Bangladesh" => Some(("bd", "BD")),
        "Belgium" => Some(("be", "BE")),
        "Bulgaria" => Some(("bg", "BG")),
        "Brazil" => Some(("br", "BR")),
        "Chile" => Some(("cl", "CL")),
        "Colombia" => Some(("co", "CO")),
        "Costa Rica" => Some(("cr", "CR")),
        "Croatia" => Some(("hr", "HR")),
        "Cyprus" => Some(("cy", "CY")),
        "Czech Republic" => Some(("cz", "CZ")),
        "Denmark" => Some(("dk", "DK")),
        "Ecuador" => Some(("ec", "EC")),
        "Egypt" => Some(("eg", "EG")),
        "Estonia" => Some(("ee", "EE")),
        "Finland" => Some(("fi", "FI")),
        "France" => Some(("fr", "FR")),
        "Greece" => Some(("gr", "GR")),
        "Hong Kong" => Some(("hk", "HK")),
        "Hungary" => Some(("hu", "HU")),
        "Indonesia" => Some(("id", "ID")),
        "Ireland" => Some(("ie", "IE")),
        "Israel" => Some(("il", "IL")),
        "Italy" => Some(("it", "IT")),
        "Japan" => Some(("jp", "JP")),
        "Kuwait" => Some(("kw", "KW")),
        "Latvia" => Some(("lv", "LV")),
        "Lithuania" => Some(("lt", "LT")),
        "Luxembourg" => Some(("lu", "LU")),
        "Malaysia" => Some(("malaysia", "MY")),
        "Malta" => Some(("malta", "MT")),
        "Mexico" => Some(("mx", "MX")),
        "Morocco" => Some(("ma", "MA")),
        "Netherlands" => Some(("nl", "NL")),
        "Nigeria" => Some(("ng", "NG")),
        "Norway" => Some(("no", "NO")),
        "Oman" => Some(("om", "OM")),
        "Pakistan" => Some(("pk", "PK")),
        "Panama" => Some(("pa", "PA")),
        "Peru" => Some(("pe", "PE")),
        "Philippines" => Some(("ph", "PH")),
        "Poland" => Some(("pl", "PL")),
        "Portugal" => Some(("pt", "PT")),
        "Qatar" => Some(("qa", "QA")),
        "Romania" => Some(("ro", "RO")),
        "Saudi Arabia" => Some(("sa", "SA")),
        "Singapore" => Some(("sg", "SG")),
        "Slovakia" => Some(("sk", "SK")),
        "Slovenia" => Some(("sl", "SL")),
        "South Africa" => Some(("za", "ZA")),
        "South Korea" => Some(("kr", "KR")),
        "Spain" => Some(("es", "ES")),
        "Sweden" => Some(("se", "SE")),
        "Switzerland" => Some(("ch", "CH")),
        "Taiwan" => Some(("tw", "TW")),
        "Thailand" => Some(("th", "TH")),
        "Türkiye" => Some(("tr", "TR")),
        "Ukraine" => Some(("ua", "UA")),
        "United Arab Emirates" => Some(("ae", "AE")),
        "Uruguay" => Some(("uy", "UY")),
        "Venezuela" => Some(("ve", "VE")),
        "Vietnam" => Some(("vn", "VN")),
        _ => None,
    }
}
#[derive(Clone, Copy)]
pub struct Search<'a> {
    pub country: &'a str,
    pub location: &'a str,
    pub term: &'a str,
}

pub fn tasks<'a>(settings: &'a Value, selector: &str) -> Result<Vec<Search<'a>>, String> {
    if settings["sites"] != json!(["indeed"]) {
        return Err("native jobspy supports the configured Indeed site only".into());
    }
    let mut tasks = vec![];
    for region_settings in settings["countries"]
        .as_array()
        .ok_or("missing jobspy countries")?
    {
        let country = text(&region_settings["code"]);
        if selector != "*" && !selector.eq_ignore_ascii_case(country) {
            continue;
        }
        if region(country).is_none() {
            return Err(format!("unknown Indeed country: {country}"));
        }
        let location = region_settings["location"]
            .as_str()
            .ok_or("missing Indeed location")?;
        for term in region_settings
            .get("search_terms")
            .unwrap_or(&settings["search_terms"])
            .as_array()
            .ok_or("missing Indeed terms")?
        {
            tasks.push(Search {
                country,
                location,
                term: term.as_str().ok_or("invalid search term")?,
            });
        }
    }
    if tasks.is_empty() {
        return Err(format!("no configured Indeed searches for {selector}"));
    }
    Ok(tasks)
}

fn compensation(data: &Value, location: &str) -> Option<Value> {
    let est = &data["estimated"];
    let base = if data["baseSalary"].is_object() {
        &data["baseSalary"]
    } else {
        &est["baseSalary"]
    };
    let factor = match text(&base["unitOfWork"]).to_uppercase().as_str() {
        "YEAR" => 1,
        "MONTH" => 12,
        "WEEK" => 52,
        "DAY" => 260,
        "HOUR" => 2080,
        _ => return None,
    };
    let amount = |key: &str| (base["range"][key].as_f64()? as i64).checked_mul(factor);
    let lo = amount("min")?;
    let hi = amount("max")?;
    let unit = text(if est.is_object() {
        &est["currencyCode"]
    } else {
        &data["currencyCode"]
    })
    .trim()
    .to_uppercase();
    let currency = if unit.is_empty() {
        pay::dollar(location)
    } else {
        Some(unit.as_str())
    };
    let (min, max, _) = pay::bounds(currency);
    (lo >= min && lo <= hi && hi <= max)
        .then(|| json!({"source":"jobspy","min":lo,"max":hi,"currency":currency}))
}

fn posting(raw: &Value, host: &str) -> Option<Value> {
    let key = raw["key"].as_str().filter(|s| !s.is_empty())?;
    let title = text(&raw["title"]).trim();
    if title.is_empty() || matches!(title.to_ascii_lowercase().as_str(), "nan" | "none") {
        return None;
    }
    let loc = &raw["location"];
    let location = ["city", "admin1Code", "countryCode"]
        .map(|k| text(&loc[k]).trim())
        .into_iter()
        .filter(|v| !v.is_empty())
        .collect::<Vec<_>>()
        .join(", ");
    let date = raw["datePublished"]
        .as_i64()
        .and_then(DateTime::from_timestamp_millis)
        .map(|t| t.date_naive().to_string())
        .unwrap_or_default();
    let company = raw["employer"]["name"]
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("Unknown");
    let key = url::form_urlencoded::byte_serialize(key.as_bytes()).collect::<String>();
    Some(
        json!({"source":"JobSpy (Indeed)","title":title,"company":company,"location":location,"posted_at":date,"url":format!("https://{host}.indeed.com/viewjob?jk={key}"),"description":"","description_html":text(&raw["description"]["html"]).trim(),"comp":compensation(&raw["compensation"],&location)}),
    )
}
const FIELDS: &str = r#"{
 pageInfo { nextCursor }
 results { job {
 key title datePublished employer { name } description { html }
 location { city admin1Code countryCode }
 compensation { currencyCode baseSalary { unitOfWork range { ... on Range { min max } } }
 estimated { currencyCode baseSalary { unitOfWork range { ... on Range { min max } } } } }
 } }
}"#;
impl Search<'_> {
    pub fn fetch(&self, settings: &Value, http: &dyn Transport) -> Listing {
        let (host, country) = region(self.country).expect("region validated before scheduling");
        let hours = settings["hours_old"].as_u64().unwrap_or(72);
        let limit = settings["results_wanted"].as_u64().unwrap_or(50) as usize;
        let mut seen = HashSet::new();
        let mut cursors = HashSet::new();
        let mut out = Listing::default();
        let mut cursor = String::new();
        while out.jobs.len() < limit {
            let term = json!(self.term);
            let place = json!(self.location);
            let query = format!(
                r#"query Jobs {{ jobSearch(what: {term} location: {{ where: {place} radius: 50 radiusUnit: MILES }} limit: 100 sort: RELEVANCE {cursor} filters: {{ date: {{ field: "dateOnIndeed" start: "{hours}h" }} }}) {FIELDS} }}"#
            );
            let response = match http.indeed(country, &query) {
                Ok(v) => v,
                Err(e) => {
                    out.errors.push(e);
                    break;
                }
            };
            let search = &response["data"]["jobSearch"];
            let Some(rows) = search["results"].as_array() else {
                out.errors.push(Failure::Malformed);
                break;
            };
            let before = out.jobs.len();
            for item in rows {
                if let Some(job) = posting(&item["job"], host)
                    && seen.insert(text(&job["url"]).to_owned())
                {
                    out.jobs.push(job);
                }
                if out.jobs.len() == limit {
                    break;
                }
            }
            let next = text(&search["pageInfo"]["nextCursor"]);
            if next.is_empty() || out.jobs.len() == before || !cursors.insert(next.to_owned()) {
                break;
            }
            cursor = format!("cursor: {}", json!(next));
        }
        out.raw_count = out.jobs.len();
        out
    }
}
