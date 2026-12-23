//! Hard title rules and soft near-miss reasons. All dates share a caller-supplied UTC clock.
use crate::{Matcher, Mode, boards::text, locations};
use chrono::{DateTime, Days, Months, NaiveDate, NaiveDateTime, TimeDelta, Utc};
use regex::Regex;
use serde_json::Value;
use std::{cmp::Reverse, sync::LazyLock};

static RECENT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)today|\d+\s*(?:hours?|minutes?)\s+ago|\b(?:just\s+(?:posted|now)|recently)\b")
        .unwrap()
});
static RELATIVE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)(\d+)\+?\s*(days?|weeks?|wks?|months?|mos?)\s+ago").unwrap());

pub fn parse_date(v: &Value, now: DateTime<Utc>) -> Option<DateTime<Utc>> {
    if let Some(ms) = v.as_f64() {
        return DateTime::from_timestamp_micros((ms * 1000.).round() as i64);
    }
    let s = v.as_str()?.trim();
    if let Ok(d) = DateTime::parse_from_rfc3339(s) {
        return Some(d.to_utc());
    }
    if let Ok(d) = DateTime::parse_from_str(s, "%Y-%m-%dT%H:%M:%S%.f%z") {
        return Some(d.to_utc());
    }
    for format in [
        "%Y-%m-%dT%H:%M:%S%.f",
        "%Y-%m-%d %H:%M:%S%.f",
        // SuccessFactors job pages use the Java Date.toString format in UTC.
        "%a %b %e %H:%M:%S UTC %Y",
    ] {
        if let Ok(dt) = NaiveDateTime::parse_from_str(s, format) {
            return Some(dt.and_utc());
        }
    }
    let today = now.date_naive();
    let date = if let Some(d) = [
        "%Y-%m-%d",
        "%b %e, %Y",
        "%B %e, %Y",
        "%m/%d/%Y",
        "%e %b %Y",
        "%d-%b-%Y",
    ]
    .iter()
    .find_map(|format| NaiveDate::parse_from_str(s, format).ok())
    {
        d
    } else if RECENT.is_match(s) {
        today
    } else if s.to_ascii_lowercase().contains("yesterday") {
        today.pred_opt()?
    } else {
        let caps = RELATIVE.captures(s)?;
        let n = caps[1].parse::<u32>().ok()?;
        match caps[2].as_bytes()[0].to_ascii_lowercase() {
            b'm' => today.checked_sub_months(Months::new(n))?,
            b'w' => today.checked_sub_days(Days::new(7 * u64::from(n)))?,
            _ => today.checked_sub_days(Days::new(n.into()))?,
        }
    };
    Some(date.and_hms_opt(0, 0, 0)?.and_utc())
}

static DASHES: LazyLock<Regex> = LazyLock::new(|| Regex::new("[‐-―−]").unwrap());
static TEMP: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(concat!(
        r"(?i)(?:^|[^\d.])0?\.[1-9]\d*\s*fte(?:$|[^a-z0-9])|",
        r"[(\[]\s*contract(?:or|ual)?(?:\s+(?:position|role|basis))?\s*[)\]]|",
        r"[-,|/]\s*contract(?:or|ual)?(?:\s+(?:position|role|basis))?\s*(?:$|[(\[])"
    ))
    .unwrap()
});
const LEVEL_END: &str = r"(?:$|[\s),\-|:;\]]|/(?:[ivx]+|[le]\d)\b)";
static ENTRY: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(&format!(
        r"(?i)[\s(\-,\[](?:i|ii){LEVEL_END}|\blevel\s*[12]\b|(?:^|[^\w/])[le][34](?:$|[^\w/])"
    ))
    .unwrap()
});
static SENIOR: LazyLock<Regex> = LazyLock::new(|| {
    let nouns = "engineer|developer|scientist|analyst|programmer|technologist|sde|swe|specialist|associate|consultant|administrator|designer|technician|level|grade";
    Regex::new(&format!(r"(?i)(?:\b(?:{nouns})(?:\s+|\s*,\s*|-)(?:iii|iv|v|vi|vii|viii|[3-9])|[\s(\-,\[][le][5-9]){LEVEL_END}")).unwrap()
});

pub struct Rules {
    exclude: Matcher,
    intern: Matcher,
    early: Matcher,
    keyword: Matcher,
    strong: Matcher,
    track: Matcher,
    worldwide: bool,
    age: TimeDelta,
    near_age: TimeDelta,
    cap: usize,
}

#[derive(Default)]
pub struct Partition {
    pub curated: Vec<usize>,
    pub near: Vec<(usize, Vec<&'static str>)>,
}

impl Rules {
    pub fn new(config: &Value) -> Result<Self, String> {
        let matcher = |mode, keys: &[&str]| {
            let mut terms = Vec::new();
            for key in keys {
                for term in config[*key]
                    .as_array()
                    .ok_or_else(|| format!("missing {key}"))?
                {
                    terms.push(term.as_str().ok_or_else(|| format!("invalid {key}"))?);
                }
            }
            Matcher::new(mode, &terms).map_err(|e| e.to_string())
        };
        let age = config["max_age_days"]
            .as_u64()
            .ok_or("missing max_age_days")?;
        let near = config["near_miss_max_age_days"]
            .as_u64()
            .unwrap_or(120)
            .max(age);
        let days = |n| TimeDelta::try_days(i64::try_from(n).ok()?);
        Ok(Self {
            exclude: matcher(Mode::Exclude, &["exclusion_signals"])?,
            intern: matcher(Mode::Exclude, &["internship_signals"])?,
            early: matcher(Mode::NewGrad, &["new_grad_signals", "level_signals"])?,
            keyword: matcher(Mode::NewGrad, &["new_grad_signals"])?,
            strong: matcher(Mode::NewGrad, &["strong_new_grad_signals"])?,
            track: matcher(Mode::Track, &["track_signals"])?,
            worldwide: config["worldwide"] == true,
            age: days(age).ok_or("invalid maximum age")?,
            near_age: days(near).ok_or("invalid near-miss age")?,
            cap: config["max_near_misses"].as_u64().unwrap_or(4000) as usize,
        })
    }

    pub(crate) fn worldwide(&self) -> bool {
        self.worldwide
    }
    pub(crate) fn workday_relevant(&self, raw: &str) -> bool {
        let title = DASHES.replace_all(raw, "-");
        !self.exclude.matches(&title)
            && !self.intern.matches(&title)
            && !TEMP.is_match(&title)
            && self.keyword.matches(&title)
    }
    pub(crate) fn passes_title(&self, raw: &str) -> bool {
        self.title_status(&DASHES.replace_all(raw, "-")).is_some()
    }
    // A title that passes the hard rules can still be an internship.
    fn title_status(&self, title: &str) -> Option<bool> {
        if self.exclude.matches(title) || TEMP.is_match(title) {
            return None;
        }
        let intern = self.intern.matches(title);
        if !(intern || self.early.matches(title))
            || !(self.strong.matches(title) || self.track.matches(title))
        {
            return None;
        }
        Some(intern)
    }
    pub fn partition(&self, jobs: &[Value], now: DateTime<Utc>) -> Partition {
        let mut result = Partition::default();
        let mut pending = Vec::new();
        for (i, job) in jobs.iter().enumerate() {
            let title = DASHES.replace_all(text(&job["title"]), "-");
            let Some(intern) = self.title_status(&title) else {
                continue;
            };
            let Some(date) = parse_date(&job["posted_at"], now) else {
                continue;
            };
            let age = now.signed_duration_since(date);
            if age > self.near_age {
                continue;
            }
            let mut reasons = Vec::new();
            if intern {
                reasons.push("intern_or_coop");
            }
            if SENIOR.is_match(&title) && !ENTRY.is_match(&title) {
                reasons.push("level_iii_plus");
            }
            if !self.worldwide && !locations::eligible(text(&job["location"])) {
                reasons.push("outside_target_countries");
            }
            if age > self.age {
                reasons.push("older_than_max_age");
            }
            if reasons.is_empty() {
                result.curated.push(i);
            } else {
                pending.push((Reverse(date), i, reasons));
            }
        }
        pending.sort_by_key(|entry| entry.0);
        result.near = pending
            .into_iter()
            .take(self.cap)
            .map(|(_, i, reasons)| (i, reasons))
            .collect();
        result
    }
}
