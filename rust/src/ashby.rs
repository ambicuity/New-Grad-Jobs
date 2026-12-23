use crate::boards::{Failure, text};
use serde_json::{Value, json};

fn amount(v: &Value) -> Option<i64> {
    let n = v.as_f64().or_else(|| text(v).trim().parse().ok())?;
    n.is_finite().then(|| n.round_ties_even() as i64)
}

fn annual(tier: &Value) -> Option<Value> {
    if !text(&tier["interval"]).to_lowercase().contains("year") {
        return None;
    }
    annual_range(
        &tier["minValue"],
        &tier["maxValue"],
        &tier["currencyCode"],
        "ashby",
    )
}
pub(crate) fn annual_range(
    lo: &Value,
    hi: &Value,
    currency: &Value,
    source: &str,
) -> Option<Value> {
    let currency = match currency {
        Value::Null => "USD".to_owned(),
        Value::String(s) if s.is_empty() => "USD".to_owned(),
        Value::String(s) => s.trim().to_uppercase(),
        _ => return None,
    };
    let (floor, ceiling, _) = crate::enrich::pay::bounds(Some(&currency));
    let lo = amount(lo)?;
    let hi = amount(hi)?;
    (floor <= lo && lo <= hi && hi <= ceiling)
        .then(|| json!({"min":lo,"max":hi,"currency":currency,"source":source}))
}

pub fn job(company: &str, row: &Value) -> Result<Value, Failure> {
    if !row.is_object() {
        return Err(Failure::Malformed);
    }
    let mut places = Vec::new();
    for item in
        std::iter::once(row).chain(row["secondaryLocations"].as_array().into_iter().flatten())
    {
        let address = &item["address"]["postalAddress"];
        let mut place = ["addressLocality", "addressRegion", "addressCountry"]
            .into_iter()
            .map(|key| text(&address[key]))
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join(", ");
        if place.is_empty() {
            place = text(&item["location"]).to_owned();
        }
        if !place.is_empty() && !places.contains(&place) {
            places.push(place);
        }
    }
    let comp = row["compensation"]["compensationTiers"]
        .as_array()
        .and_then(|tiers| tiers.iter().find_map(annual));
    let field = |key: &str, alt: &str| {
        if text(&row[key]).is_empty() {
            text(&row[alt])
        } else {
            text(&row[key])
        }
    };
    Ok(
        json!({"source":"Ashby","company":company,"title":text(&row["title"]),"location":places.join(" | "),
        "url":field("jobUrl","applyUrl"),"posted_at":row["publishedAt"],"description":"",
        "description_html":field("descriptionHtml","descriptionPlain"),"comp":comp}),
    )
}
