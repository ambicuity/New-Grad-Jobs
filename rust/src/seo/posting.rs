use super::iso;
use crate::{boards::text, geo};
use chrono::{DateTime, TimeDelta, Utc};
use regex::Regex;
use serde_json::{Value, json};
use std::sync::LazyLock;

static TITLES: LazyLock<Vec<(Regex, &str)>> = LazyLock::new(|| {
    [
        (r"\bintern(ship)?s?\b|\bco-?op\b", "INTERN"),
        (r"\bpart[- ]time\b", "PART_TIME"),
        (r"\b(contract|contractor)\b", "CONTRACTOR"),
        (r"\bfull[- ]time\b", "FULL_TIME"),
    ]
    .map(|(p, t)| (Regex::new(&format!("(?i-u){p}")).unwrap(), t))
    .into()
});
static LABEL: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)(employment|job|role|position|work)\s+type\s*:?\s*(full|part)[- ]time")
        .unwrap()
});

fn employment(title: &str, desc: &str) -> Option<&'static str> {
    for (rule, kind) in TITLES.iter() {
        if rule.is_match(title) {
            return Some(kind);
        }
    }
    LABEL.captures(desc).map(|m| {
        if m[2].eq_ignore_ascii_case("full") {
            "FULL_TIME"
        } else {
            "PART_TIME"
        }
    })
}
fn salary(comp: &Value) -> Option<Value> {
    let currency = text(&comp["currency"]).to_ascii_uppercase();
    if currency.len() != 3 || !currency.bytes().all(|b| b.is_ascii_uppercase()) {
        return None;
    }
    let amount = |k: &str| comp[k].as_f64().filter(|v| *v > 0.).map(|n| (n, &comp[k]));
    let single = amount("max").or_else(|| amount("min"))?;
    let mut value =
        json!({"@type":"QuantitativeValue","unitText":if single.0<1000.{"HOUR"}else{"YEAR"}});
    if let Some(lo) = amount("min")
        && lo.0 != single.0
    {
        let (min, max) = if lo.0 < single.0 {
            (lo.1, single.1)
        } else {
            (single.1, lo.1)
        };
        value["minValue"] = min.clone();
        value["maxValue"] = max.clone();
    } else {
        value["value"] = single.1.clone();
    }
    Some(json!({"@type":"MonetaryAmount","currency":currency,"value":value}))
}

fn locations(raw: &str) -> Option<Value> {
    let parsed = geo::parse(raw);
    let places = parsed["places"].as_array()?;
    let mut result = json!({});
    if !places.is_empty() {
        result["jobLocation"] = Value::Array(
            places
                .iter()
                .take(10)
                .map(|p| {
                    let mut address = json!({"@type":"PostalAddress"});
                    for (key, field) in [
                        ("locality", "addressLocality"),
                        ("region", "addressRegion"),
                        ("country", "addressCountry"),
                    ] {
                        if let Some(v) = p.get(key) {
                            address[field] = v.clone();
                        }
                    }
                    json!({"@type":"Place","address":address})
                })
                .collect(),
        );
    }
    if parsed["remote"] == true {
        let mut countries: Vec<_> = parsed["remoteCountries"]
            .as_array()?
            .iter()
            .filter_map(Value::as_str)
            .collect();
        if countries.is_empty() {
            for c in places.iter().filter_map(|p| p["country"].as_str()) {
                if !countries.contains(&c) {
                    countries.push(c);
                }
            }
        }
        if !countries.is_empty() {
            result["jobLocationType"] = json!("TELECOMMUTE");
            result["applicantLocationRequirements"] = Value::Array(
                countries
                    .iter()
                    .map(|c| json!({"@type":"Country","name":geo::country_name(c)}))
                    .collect(),
            );
        }
    }
    (!result.as_object()?.is_empty()).then_some(result)
}

pub fn build(
    job: &Value,
    desc: &str,
    body: &str,
    url: &str,
    posted: DateTime<Utc>,
) -> Option<Value> {
    let title = text(&job["title"]).trim();
    let mut result = locations(text(&job["location"]))?;
    let end = posted.checked_add_signed(TimeDelta::days(60))?;
    let fields = json!({"@context":"https://schema.org/","@type":"JobPosting","title":title,"description":body,
 "datePosted":iso(posted),"validThrough":iso(end),"hiringOrganization":{"@type":"Organization","name":text(&job["company"]).trim()},
 "directApply":false,"url":url,"identifier":{"@type":"PropertyValue","name":"NGJ","value":job["job_id"]}});
    result.as_object_mut()?.extend(fields.as_object()?.clone());
    if let Some(kind) = employment(title, desc) {
        result["employmentType"] = json!(kind);
    }
    if let Some(salary) = salary(&job["comp"]) {
        result["baseSalary"] = salary;
    }
    Some(result)
}
