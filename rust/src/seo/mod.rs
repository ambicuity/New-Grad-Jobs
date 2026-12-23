//! Standalone static job pages. All externally supplied text is escaped at its output boundary.
mod board;
mod content;
mod landing;
mod posting;
pub mod site;
mod text;
use crate::boards::text as field;
use chrono::{DateTime, NaiveDate, NaiveDateTime, SecondsFormat, Utc};
use serde_json::Value;
use std::sync::LazyLock;
use text::{escape, script};
use url::Url;

static ASSETS: LazyLock<Value> =
    LazyLock::new(|| serde_json::from_str(include_str!("../../page.json")).unwrap());

pub fn valid(job: &Value) -> bool {
    let id = field(&job["job_id"]);
    !id.is_empty()
        && id.len() <= 80
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_".contains(&b))
        && !field(&job["title"]).trim().is_empty()
        && !field(&job["company"]).trim().is_empty()
}
fn iso(date: DateTime<Utc>) -> String {
    date.to_rfc3339_opts(SecondsFormat::Millis, true)
}
fn date(v: &Value) -> Option<DateTime<Utc>> {
    let s = v.as_str()?.trim();
    DateTime::parse_from_rfc3339(s)
        .or_else(|_| DateTime::parse_from_str(s, "%Y-%m-%dT%H:%M:%S%.f%z"))
        .map(|d| d.to_utc())
        .ok()
        .or_else(|| {
            NaiveDateTime::parse_from_str(s, "%Y-%m-%dT%H:%M:%S%.f")
                .ok()
                .map(|t| t.and_utc())
        })
        .or_else(|| {
            NaiveDate::parse_from_str(s, "%Y-%m-%d")
                .ok()?
                .and_hms_opt(0, 0, 0)
                .map(|t| t.and_utc())
        })
}
fn money(v: &Value) -> Option<String> {
    let s = format!("{:.3}", v.as_f64()?);
    let (whole, dec) = s.split_once('.')?;
    let mut out = String::new();
    for (i, c) in whole.char_indices() {
        if i > 0 && (whole.len() - i).is_multiple_of(3) && !out.ends_with('-') {
            out.push(',');
        }
        out.push(c);
    }
    let suffix = dec.trim_end_matches('0');
    if !suffix.is_empty() {
        out.push('.');
        out.push_str(suffix);
    }
    Some(out)
}
fn compensation(comp: &Value) -> Option<String> {
    let currency = comp["currency"].as_str()?;
    let value = match (money(&comp["min"]), money(&comp["max"])) {
        (Some(a), Some(b)) if a != b => format!("{a} – {b}"),
        (Some(a), _) | (_, Some(a)) => a,
        _ => return None,
    };
    Some(format!("{currency} {value}"))
}
fn apply(raw: &str, closed: bool) -> String {
    let Ok(url) = Url::parse(raw.trim()) else {
        return String::new();
    };
    if !matches!(url.scheme(), "http" | "https") {
        return String::new();
    }
    let (class, label) = if closed {
        ("ghost", "VIEW CLOSED LISTING")
    } else {
        ("primary", "APPLY ON EMPLOYER SITE")
    };
    format!(
        r#"<a class="btn {class}" href="{}" rel="nofollow noopener noreferrer" target="_blank">{label} ↗</a>"#,
        escape(url.as_str())
    )
}
const CLOSED: &str = "<p class=\"notice\" role=\"note\">This role is marked CLOSED: the employer's page says applications are no longer accepted. It stays here so shared links still explain themselves. <a href=\"../../\">See open roles instead.</a></p>\n";

pub fn render(
    job: &Value,
    description: &str,
    site: &str,
    generated: Option<DateTime<Utc>>,
) -> Option<String> {
    if !valid(job) {
        return None;
    }
    let site = site.trim_end_matches('/');
    let id = field(&job["job_id"]);
    let canonical = format!("{site}/job/{id}/");
    let location = field(&job["location"]);
    let title = field(&job["title"]);
    let company = field(&job["company"]);
    let closed = job["is_closed"] == true;
    let posted = date(&job["posted_at"]);
    let suffix = if location.is_empty() {
        String::new()
    } else {
        format!(" in {location}")
    };
    let fallback = |t: &str, c: &str| {
        format!("{t} at {c}{suffix}. The full description is on the employer's application page.")
    };
    let default = fallback(title, company);
    let plain = text::clean(description);
    let body = text::paragraphs(&plain, &default);
    let meta = if description.is_empty() {
        text::truncate(&text::clean(&default))
    } else {
        text::truncate(&plain)
    };
    let meta = escape(&meta);
    let ld = if closed {
        None
    } else {
        posted.and_then(|d| {
            let trimmed = if plain.is_empty() {
                Some(text::paragraphs(
                    "",
                    &fallback(title.trim(), company.trim()),
                ))
            } else {
                None
            };
            posting::build(
                job,
                description,
                trimmed.as_deref().unwrap_or(&body),
                &canonical,
                d,
            )
        })
    };
    let schema = ld
        .map(|p| {
            format!(
                "<script type=\"application/ld+json\">{}</script>\n",
                script(&p)
            )
        })
        .unwrap_or_default();
    let posted = posted
        .map(|d| d.date_naive().to_string())
        .unwrap_or_default();
    let verified = generated
        .map(|d| format!("confirmed open at the employer on {}", d.date_naive()))
        .unwrap_or_default();
    let salary = compensation(&job["comp"]).unwrap_or_default();
    let rows = [
        ("company", company),
        ("location", location),
        ("posted", &posted),
        ("category", field(&job["category"]["name"])),
        ("salary", &salary),
        ("source", field(&job["source"])),
        ("verified", &verified),
    ]
    .into_iter()
    .filter(|(_, v)| !v.trim().is_empty())
    .map(|(k, v)| format!("<dt>{k}</dt><dd>{}</dd>", escape(v)))
    .collect::<Vec<_>>()
    .join("\n");
    let heading = escape(&format!("{title} at {company}"));
    let place = if location.is_empty() {
        String::new()
    } else {
        format!(" — {}", escape(location))
    };
    let prefix = if closed { "[Closed] " } else { "" };
    let robots = if closed {
        "<meta name=\"robots\" content=\"noindex\">\n"
    } else {
        ""
    };
    let notice = if closed { CLOSED } else { "" };
    let apply = apply(field(&job["url"]), closed);
    let canonical = escape(&canonical);
    let title = escape(title);
    let company = escape(company);
    let image = escape(&format!("{site}/og-image.png"));
    let asset = |key: &str| field(&ASSETS[key]);
    let csp = escape(asset("csp"));
    let (css, repo, legal, beacon) = (asset("css"), asset("repo"), asset("legal"), asset("beacon"));
    Some(format!(
        r#"<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="UTF-8">
<meta http-equiv="Content-Security-Policy" content="{csp}">
<meta name="viewport" content="width=device-width, initial-scale=1.0">
<title>{prefix}{heading}{place} · NGJ</title>
<meta name="description" content="{meta}">
{robots}<link rel="canonical" href="{canonical}">
<link rel="icon" type="image/svg+xml" href="../../favicon.svg">
<link rel="alternate" type="application/rss+xml" title="New Grad Jobs RSS Feed" href="../../feed.xml">
<meta property="og:type" content="website">
<meta property="og:site_name" content="NGJ · New Grad Jobs">
<meta property="og:title" content="{heading}">
<meta property="og:description" content="{meta}">
<meta property="og:url" content="{canonical}">
<meta property="og:image" content="{image}">
<meta name="twitter:card" content="summary_large_image">
<style>{css}</style>
{schema}</head>
<body>
<main>
<nav class="crumb" aria-label="Breadcrumb"><a class="brand" href="../../" aria-label="NGJ, New Grad Jobs, home">NGJ</a> › jobs › {company}</nav>
{notice}<h1>{title}</h1>
<div class="co">{company}</div>
<dl>
{rows}
</dl>
<div class="actions">
{apply}
<a class="btn ghost" href="../../?job={id}">OPEN IN JOB BOARD</a>
</div>
<h2>ABOUT THE ROLE</h2>
<div class="desc">
{body}
</div>
<footer>
<a href="../../">← all new grad jobs</a> · <a href="../../feed.xml">RSS</a> · <a href="{repo}">GitHub</a>
{legal}
</footer>
</main>
{beacon}
</body>
</html>
"#
    ))
}
