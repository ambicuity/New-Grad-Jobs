//! About and sponsor pages use the same open-job count as the sitemap.
// Preserve the source registry's order, including providers missing from one report.
mod sponsor;
use super::{ASSETS, escape, field, money};
use chrono::{DateTime, SecondsFormat, Utc};
use indexmap::{IndexMap, IndexSet};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{fs, io, path::Path};

const MISSING: &str = r#"<span class="dim">not reported</span>"#;
fn cell(s: &str) -> String {
    if s.is_empty() {
        MISSING.to_owned()
    } else {
        escape(s)
    }
}
fn number(n: &Value) -> String {
    money(n).unwrap_or_else(|| MISSING.into())
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Health {
    source_counts: IndexMap<String, Value>,
    sources: IndexMap<String, Value>,
    #[serde(flatten)]
    facts: Value,
}

fn label(name: &str) -> &str {
    match name {
        "greenhouse" => "Greenhouse",
        "lever" => "Lever",
        "ashby" => "Ashby",
        "smartrecruiters" => "SmartRecruiters",
        "oracle_hcm" => "Oracle HCM",
        "rippling" => "Rippling",
        "ukg" => "UKG Pro Recruiting",
        "adp" => "ADP Workforce Now",
        "workable" => "Workable",
        "paylocity" => "Paylocity",
        "successfactors" => "SAP SuccessFactors",
        "icims" => "iCIMS",
        "workday" => "Workday",
        "jobspy" => "Indeed (via JobSpy)",
        "graphql" => "GraphQL",
        "google" => "Google Careers",
        _ => name,
    }
}

fn rows(health: &Health) -> String {
    let keys = health
        .source_counts
        .keys()
        .chain(health.sources.keys())
        .collect::<IndexSet<_>>();
    keys.into_iter().map(|key|{
        let source=health.sources.get(key).unwrap_or(&Value::Null);
        let label=escape(label(key));
        let raw=if source["raw_count"].is_null(){health.source_counts.get(key).unwrap_or(&Value::Null)}else{&source["raw_count"]};
        let raw=number(raw);
        let configured=number(&source["configured_units"]);
        let status=cell(field(&source["status"]));
        let failed=source["errors"]["failed_companies"].as_array().into_iter().flatten().filter_map(Value::as_str).collect::<Vec<_>>();
        let failed=if failed.is_empty(){"—".into()}else{escape(&failed.join(", "))};
        format!("<tr><td>{label}</td><td>{raw}</td><td>{configured}</td><td>{status}</td><td>{failed}</td></tr>")
    }).collect::<Vec<_>>().join("\n")
}

fn about(
    health: &Health,
    site: &str,
    total: &str,
    active: &str,
    generated: Option<DateTime<Utc>>,
) -> String {
    let facts = &health.facts;
    let apis = money(&facts["configured_company_apis"]);
    let description = format!(
        "How NGJ works: {total} open new grad roles pulled straight from {} career-site APIs and Indeed, filtered by rule, refreshed about every 30 minutes, with every number published as data.",
        apis.as_deref().unwrap_or("company")
    );
    let configured = apis.unwrap_or_else(|| MISSING.into());
    let when = generated
        .map(|d| d.to_rfc3339_opts(SecondsFormat::Secs, true))
        .unwrap_or_else(|| cell(field(&facts["last_run"])));
    let status = cell(field(&facts["status"]));
    let enabled = number(&facts["enabled_sources"]);
    let duration = money(&facts["run_duration_seconds"])
        .map(|s| format!("{s} s"))
        .unwrap_or_else(|| MISSING.into());
    let blocked = number(&facts["url_safety_blocked"]);
    let near = number(&facts["near_miss_jobs"]);
    let corpus = number(&facts["corpus_jobs"]);
    let rows = rows(health);
    let canonical = escape(&format!("{site}/about/"));
    let image = escape(&format!("{site}/og-image.png"));
    let csp = escape(field(&ASSETS["csp"]));
    let css = field(&ASSETS["css"]);
    let repo = field(&ASSETS["repo"]);
    let legal = field(&ASSETS["legal"]).replace("../../", "../");
    let beacon = field(&ASSETS["beacon"]);
    format!(
        r###"<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="UTF-8">
<meta http-equiv="Content-Security-Policy" content="{csp}">
<meta name="viewport" content="width=device-width, initial-scale=1.0">
<title>How NGJ works: sources, filters and honesty · NGJ</title>
<meta name="description" content="{description}">
<link rel="canonical" href="{canonical}">
<link rel="icon" type="image/svg+xml" href="../favicon.svg">
<link rel="alternate" type="application/rss+xml" title="New Grad Jobs RSS Feed" href="../feed.xml">
<meta property="og:type" content="website">
<meta property="og:site_name" content="NGJ · New Grad Jobs">
<meta property="og:title" content="How NGJ works">
<meta property="og:description" content="{description}">
<meta property="og:url" content="{canonical}">
<meta property="og:image" content="{image}">
<meta name="twitter:card" content="summary_large_image">
<style>{css}</style>
</head>
<body>
<main>
<nav class="crumb" aria-label="Breadcrumb"><a class="brand" href="../" aria-label="NGJ, New Grad Jobs, home">NGJ</a> › about</nav>
<h1>How this board works</h1>
<p>NGJ is a fully automated board of new grad and entry-level jobs in every field. A scraper in GitHub Actions pulls postings straight from company career-site APIs (Greenhouse, Lever, Ashby, SmartRecruiters, Oracle HCM, Rippling, UKG, ADP, Workable, Paylocity, SuccessFactors, iCIMS, Workday) and Indeed about every 30 minutes, keeps only the roles that pass the rules below, and publishes the result as static files. There is no server, no database and no account.</p>

<h2>THIS RUN</h2>
<dl>
<dt>open roles</dt><dd>{total}</dd>
<dt>data generated</dt><dd>{when}</dd>
<dt>scraper status</dt><dd>{status}</dd>
<dt>company APIs configured</dt><dd>{configured}</dd>
<dt>companies hiring now</dt><dd>{active}</dd>
<dt>sources enabled</dt><dd>{enabled}</dd>
<dt>run duration</dt><dd>{duration}</dd>
<dt>links blocked by the URL gate</dt><dd>{blocked}</dd>
<dt>near misses published</dt><dd>{near}</dd>
<dt>unique postings seen (EXPLORE)</dt><dd>{corpus}</dd>
</dl>
<p class="dim">Near misses are postings that pass every hard rule but fail a soft one (internship or co-op, level III+, 60–120 days old). They live in a separate file the board loads only when you widen the scope, and they are never counted above.</p>

<h2>SOURCES</h2>
<div class="list">
<table>
<thead><tr><th>Source</th><th>Postings fetched</th><th>Boards configured</th><th>Status</th><th>Failed boards</th></tr></thead>
<tbody>
{rows}
</tbody>
</table>
</div>
<p class="dim">"Postings fetched" is every posting a source returned before filtering; the open-roles figure above is what survived. Per-board failures are normal for Workday tenants and are reported rather than hidden.</p>

<h2>WHAT GETS IN</h2>
<ul class="list">
<li>The title carries a new-grad signal (new grad, graduate, entry level, junior, associate, early career, a cohort year, a level I/II marker) and names a role.</li>
<li>Senior, staff, principal, lead, manager, director, level III+, intern, co-op, student and summer-analyst titles are excluded.</li>
<li>Posted within the last 60 days. Roles in any country can qualify, including remote roles.</li>
<li>Duplicates across sources collapse to one listing; the employer's own posting wins over an Indeed copy.</li>
</ul>

<h2>WHAT WE DELIBERATELY DO NOT DO</h2>
<ul class="list">
<li>No invented, estimated or placeholder numbers, anywhere. Every count on this site is computed from the published data.</li>
<li>No scraping of LinkedIn, and no reselling of your clicks: APPLY goes to the employer's own page.</li>
<li>No guessing whether a role sponsors visas. We only report what the posting states, so "no restriction stated" means exactly that.</li>
<li>No accounts. Guide pages can display Google AdSense ads. The <a href="../privacy/">privacy policy</a> explains analytics, advertising and your choices.</li>
</ul>

<h2>USE THE DATA</h2>
<ul class="list">
<li><a href="../jobs.json">jobs.json</a> — every open role, with a documented schema in the <a href="{repo}#readme" rel="noopener noreferrer">README</a>.</li>
<li><a href="../feed.xml">feed.xml</a> — RSS of newly discovered roles, plus per-category, remote and no-visa-restriction slices under <code>feeds/</code>.</li>
<li><a href="../health.json">health.json</a> — the run telemetry this page is built from.</li>
<li><a href="{repo}" rel="noopener noreferrer">Source code</a> — MIT licensed; add a company by opening a pull request. The licence covers NGJ's code, not the employers' postings: see <a href="../copyright/">copyright and attribution</a> and <a href="../data-sources/">data sources</a>.</li>
<li><a href="../llms.txt">llms.txt</a> — a map of this site and its data for language models and agents.</li>
</ul>
<footer>
<a href="../">← all new grad jobs</a> · <a href="../jobs/">browse</a> · <a href="../guides/">guides</a> · <a href="../feed.xml">RSS</a> · <a href="{repo}">GitHub</a>
{legal}
</footer>
</main>
{beacon}
</body>
</html>
"###
    )
}

fn report<T: serde::de::DeserializeOwned + Default>(path: &Path) -> io::Result<T> {
    match fs::read(path) {
        Ok(bytes) => match serde_json::from_slice(&bytes) {
            Ok(report) => Ok(report),
            Err(err) => {
                eprintln!("Ignoring malformed {}: {err}", path.display());
                Ok(T::default())
            }
        },
        Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(T::default()),
        Err(err) => Err(err),
    }
}
pub(super) fn write(
    input: &Path,
    output: &Path,
    site: &str,
    count: usize,
    generated: Option<DateTime<Utc>>,
) -> io::Result<()> {
    let health: Health = report(&input.join("health.json"))?;
    let reach: Value = report(&input.join("reach.json"))?;
    let total = number(&json!(count));
    let active = number(&health.facts["active_hiring_companies"]);
    for (slug, html) in [
        ("about", about(&health, site, &total, &active, generated)),
        ("sponsor", sponsor::page(&reach, site, &total, &active)),
    ] {
        let dir = output.join(slug);
        fs::create_dir(&dir)?;
        fs::write(dir.join("index.html"), html)?;
    }
    Ok(())
}
