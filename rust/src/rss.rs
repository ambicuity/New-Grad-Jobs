//! Feed order follows discovery, independent of the employer's posting date.
use crate::{boards::text, enrich::TABLE, filter::parse_date};
use chrono::{DateTime, Utc};
use regex::Regex;
use serde_json::Value;
use std::{collections::BTreeMap, sync::LazyLock};

const MAX_ITEMS: usize = 200;
const RFC822: &str = "%a, %d %b %Y %H:%M:%S +0000";
static HYBRID: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)\bhybrid\b").unwrap());
static REMOTE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)\bremote\b").unwrap());

fn escape(s: &str, default: &str) -> String {
    let clean: String = s
        .chars()
        .filter(|ch| {
            matches!(ch, '\n' | '\r' | '\t')
                || (*ch >= ' ' && !matches!(ch, '\u{fffe}' | '\u{ffff}'))
        })
        .collect();
    let value = if clean.is_empty() { default } else { &clean };
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

fn item(job: &Value, when: DateTime<Utc>) -> String {
    let title = escape(text(&job["title"]), "Unknown");
    let company = escape(text(&job["company"]), "Unknown");
    let url = escape(text(&job["url"]), "");
    let location = escape(text(&job["location"]), "Remote");
    let category = escape(text(&job["category"]["name"]), "General");
    let guid = escape(text(&job["job_id"]), text(&job["url"]));
    let date = when.format(RFC822);
    format!(
        r#"    <item>
      <title>{title} at {company}</title>
      <link>{url}</link>
      <description>New grad role at {company} in {location}. Category: {category}</description>
      <pubDate>{date}</pubDate>
      <guid isPermaLink="false">{guid}</guid>
    </item>"#
    )
}

pub fn render(jobs: &[Value], now: DateTime<Utc>, site: &str) -> BTreeMap<String, String> {
    let mut rows: Vec<_> = jobs
        .iter()
        .map(|job| {
            let date =
                parse_date(&job["first_seen"], now).or_else(|| parse_date(&job["posted_at"], now));
            (date, text(&job["job_id"]), job)
        })
        .collect();
    rows.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| b.1.cmp(a.1)));
    let mut feeds = BTreeMap::new();
    let root = escape(site.trim_end_matches('/'), "");
    let built = now.format(RFC822);
    let mut add = |file: &str, title: &str, description: &str, accept: &dyn Fn(&Value) -> bool| {
        let items = rows
            .iter()
            .filter(|(_, _, job)| accept(job))
            .take(MAX_ITEMS)
            .map(|(date, _, job)| item(job, date.unwrap_or(now)))
            .collect::<Vec<_>>()
            .join("\n");
        let title = escape(title, "");
        let description = escape(description, "");
        let attr = root.replace('"', "&quot;");
        feeds.insert(
            file.to_owned(),
            format!(
                r#"<?xml version="1.0" encoding="UTF-8"?>
<rss version="2.0" xmlns:atom="http://www.w3.org/2005/Atom">
  <channel>
    <title>{title}</title>
    <link>{root}/</link>
    <description>{description}</description>
    <language>en-us</language>
    <lastBuildDate>{built}</lastBuildDate>
    <atom:link href="{attr}/{file}" rel="self" type="application/rss+xml"/>
{items}
  </channel>
</rss>
"#
            ),
        );
    };
    add(
        "feed.xml",
        "New Grad Jobs",
        "New grad and entry-level jobs in every field, pulled straight from company career sites and refreshed about every 30 minutes.",
        &|_| true,
    );
    for category in TABLE["categories"].as_array().unwrap() {
        let id = text(&category["id"]);
        if id == "other" {
            continue;
        }
        let name = text(&category["name"]);
        add(
            &format!("feeds/{}.xml", id.replace('_', "-")),
            &format!("New Grad Jobs · {name}"),
            &format!("New grad and entry-level {name} roles, refreshed about every 30 minutes."),
            &|j| j["category"]["id"] == id,
        );
    }
    add(
        "feeds/remote.xml",
        "New Grad Jobs · Remote",
        "Remote new grad and entry-level roles, refreshed about every 30 minutes.",
        &|j| {
            let label = format!("{} {}", text(&j["location"]), text(&j["title"]));
            !HYBRID.is_match(&label) && REMOTE.is_match(&label)
        },
    );
    add(
        "feeds/no-visa-restriction.xml",
        "New Grad Jobs · No visa restriction stated",
        "New grad roles whose posting states neither a visa-sponsorship exclusion nor a citizenship requirement, refreshed about every 30 minutes.",
        &|j| {
            j["flags"]["no_sponsorship"] == false && j["flags"]["us_citizenship_required"] == false
        },
    );
    feeds
}
