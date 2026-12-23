//! Distinguish state abbreviations from countries using the spelling across one site.
use regex::Regex;
use std::sync::LazyLock;
static ZIP: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\d{5}(-\d{4})?$").unwrap());
fn state(s: &str) -> bool {
    crate::locations::CODES
        .split(['|', '\n'])
        .any(|v| v.eq_ignore_ascii_case(s))
}
fn code(s: &str) -> bool {
    s.len() == 2 && s.bytes().all(|b| b.is_ascii_uppercase())
}
fn country(s: &str) -> Option<&'static str> {
    crate::locations::COUNTRIES_BY_CODE
        .into_iter()
        .find_map(|(code, name)| (code == s).then_some(name))
}
fn foreign(s: &str) -> &str {
    match s {
        "AL" => "Albania",
        "AR" => "Argentina",
        "AZ" => "Azerbaijan",
        "CO" => "Colombia",
        "DE" => "Germany",
        "GA" => "Gabon",
        "ID" => "Indonesia",
        "IL" => "Israel",
        "KY" => "Cayman Islands",
        "LA" => "Laos",
        "MA" => "Morocco",
        "MD" => "Moldova",
        "ME" => "Montenegro",
        "MN" => "Mongolia",
        "MO" => "Macao",
        "MS" => "Montserrat",
        "MT" => "Malta",
        "NC" => "New Caledonia",
        "NE" => "Niger",
        "PA" => "Panama",
        "SC" => "Seychelles",
        "SD" => "Sudan",
        "TN" => "Tunisia",
        "VA" => "Vatican City",
        _ => s,
    }
}
fn parts(raw: &str) -> (Vec<&str>, Option<&str>) {
    let mut pieces: Vec<_> = raw
        .split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .collect();
    let mut trailing = None;
    while pieces.len() > 1 && pieces.last().unwrap().chars().any(|c| c.is_ascii_digit()) {
        trailing = pieces.pop();
    }
    (pieces, trailing)
}
pub fn explicit(raw: &str) -> bool {
    let (p, _) = parts(raw);
    let Some(&last) = p.last() else { return false };
    p.len() > 1
        && code(last)
        && !state(last)
        && !"ON QC BC AB MB SK NS NB NL PE NT YT NU"
            .split_whitespace()
            .any(|v| v == last)
}
pub fn normalize(raw: &str, known: bool) -> String {
    let (mut p, post) = parts(raw);
    let Some(&last) = p.last() else {
        return String::new();
    };
    if p.len() < 2
        || !code(last)
        || !(known
            || !state(last)
            || (p.len() >= 3 && p[p.len() - 2].len() <= 3)
            || post.is_some_and(|s| !ZIP.is_match(s)))
    {
        return p.join(", ");
    }
    if let Some(name) = country(last) {
        p.pop();
        p.push(name);
        p.join(", ")
    } else {
        format!("{}, {}", p[0], foreign(last))
    }
}
pub fn join(places: impl IntoIterator<Item = String>) -> String {
    let mut out = Vec::new();
    for p in places {
        if !p.is_empty() && !out.contains(&p) {
            out.push(p);
        }
    }
    out.join("; ")
}
pub fn portal(raw: &str) -> String {
    join(raw.split('|').map(|item| {
        let place = item.split_whitespace().collect::<Vec<_>>().join(" ");
        let Some((prefix, rest)) = place.split_once('-') else {
            return country(&place).map_or(place, str::to_owned);
        };
        if !code(prefix) || place.contains(',') {
            return place;
        }
        if let Some((region, city)) = rest.split_once('-')
            && !region.is_empty()
            && region.len() <= 3
            && region.chars().all(char::is_alphabetic)
        {
            return normalize(&format!("{city}, {region}, {prefix}"), true);
        }
        let raw = format!("{rest}, {prefix}");
        if state(prefix) && country(prefix).is_none() {
            raw
        } else {
            normalize(&raw, true)
        }
    }))
}
