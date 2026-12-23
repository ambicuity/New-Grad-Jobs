//! Prefer explicit currency ranges over single annual amounts.
use super::{TABLE, pattern, rule, strip_html};
use crate::boards::text;
use regex::Regex;
use serde_json::{Value, json};
use std::sync::LazyLock;

static CANADA: LazyLock<Regex> = LazyLock::new(|| rule("canada"));
static US: LazyLock<Regex> = LazyLock::new(|| rule("us"));
// London, ON is handled by the Canadian check before the non-US fallback.
static OTHER: LazyLock<Regex> =
    LazyLock::new(|| pattern(&text(&TABLE["other"]).replace(r"(?!\s*,\s*on)", "")));
static BLOCK: LazyLock<Regex> = LazyLock::new(|| rule("blocked"));

pub(crate) fn dollar(location: &str) -> Option<&'static str> {
    let mut parts = location.rsplit(',');
    let last = parts.next().unwrap_or_default().trim().to_ascii_uppercase();
    if parts.nth(1).is_some() {
        match last.as_str() {
            "US" => return Some("USD"),
            "CA" => return Some("CAD"),
            "IN" | "GB" | "UK" => return None,
            _ => {}
        }
    }
    let us = US.is_match(location);
    if CANADA.is_match(location) {
        return (!us).then_some("CAD");
    }
    (us || !OTHER.is_match(location)).then_some("USD")
}

type PayRule = (Regex, Option<&'static str>);
fn compile(key: &str) -> Vec<PayRule> {
    TABLE[key]
        .as_array()
        .unwrap()
        .iter()
        .map(|pair| {
            // The first dollar must not be part of another currency prefix.
            let raw = text(&pair[0]);
            let guard = r"(?<![A-Za-z])";
            let re = if let Some(rest) = raw.strip_prefix(guard) {
                pattern(&format!("(?:^|[^a-z]){}", rest.replace(guard, "")))
            } else {
                pattern(raw)
            };
            (re, pair[1].as_str())
        })
        .collect()
}
static RANGES: LazyLock<Vec<PayRule>> = LazyLock::new(|| compile("ranges"));
static SINGLE: LazyLock<Vec<PayRule>> = LazyLock::new(|| compile("single"));
static INDIA: LazyLock<Vec<Regex>> =
    LazyLock::new(|| super::strings(&TABLE["india"]).map(pattern).collect());

pub(crate) fn bounds(currency: Option<&str>) -> (i64, i64, i64) {
    let limits = &TABLE["bounds"];
    let range = limits
        .get(currency.unwrap_or("USD"))
        .unwrap_or(&limits["USD"]);
    (
        range[0].as_i64().unwrap(),
        range[1].as_i64().unwrap(),
        range[2].as_i64().unwrap(),
    )
}
fn comp(lo: i64, hi: i64, currency: Option<&str>) -> Value {
    json!({"min":lo,"max":hi,"currency":currency,"source":"posting"})
}
fn valid(lo: i64, hi: i64, currency: Option<&str>) -> bool {
    let (min, max, spread) = bounds(currency);
    min <= lo && lo <= hi && hi <= max && hi - lo <= spread
}

pub fn extract(raw: &str, location: &str) -> Value {
    if raw.is_empty() {
        return Value::Null;
    }
    let plain = strip_html(raw);
    let s = BLOCK.replace_all(&plain, " ");
    let fallback = dollar(location);
    for (rules, single) in [(&*RANGES, false), (&*SINGLE, true)] {
        for (re, currency) in rules {
            let Some(m) = re.captures(&s) else { continue };
            let code = currency.or(fallback);
            let Some(numbers) = m
                .iter()
                .skip(1)
                .map(|v| v?.as_str().parse::<i64>().ok())
                .collect::<Option<Vec<_>>>()
            else {
                continue;
            };
            let amount = |parts: &[i64]| parts[0] * 1000 + parts.get(1).copied().unwrap_or(0);
            if single {
                let mid = amount(&numbers);
                let (min, max, _) = bounds(code);
                if (min..=max).contains(&mid) {
                    return comp(
                        (mid as f64 * 0.9).round_ties_even() as i64,
                        (mid as f64 * 1.1).round_ties_even() as i64,
                        code,
                    );
                }
            } else {
                let (a, b) = numbers.split_at(numbers.len() / 2);
                let (lo, hi) = (amount(a), amount(b));
                if valid(lo, hi, code) {
                    return comp(lo, hi, code);
                }
            }
        }
    }
    for (re, factor) in INDIA.iter().zip([1., 100000.]) {
        if let Some(m) = re.captures(&s) {
            let amount = |s: &str| {
                (s.replace(',', "").parse::<f64>().unwrap_or_default() * factor).round_ties_even()
                    as i64
            };
            let (lo, hi) = (amount(&m[1]), amount(&m[2]));
            if valid(lo, hi, Some("INR")) {
                return comp(lo, hi, Some("INR"));
            }
        }
    }
    Value::Null
}
