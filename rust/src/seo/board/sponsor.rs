use super::{ASSETS, MISSING, Value, escape, field, json, number};
use chrono::NaiveDate;
use std::{collections::HashMap, sync::LazyLock};

static DATA: LazyLock<Value> =
    LazyLock::new(|| serde_json::from_str(include_str!("../../../sponsor.json")).unwrap());

fn tiers() -> String {
    let rows = DATA["tiers"]
        .as_array()
        .unwrap()
        .iter()
        .map(|tier| {
            let name = escape(field(&tier["name"]));
            let items = tier["placements"]
                .as_array()
                .unwrap()
                .iter()
                .map(|p| format!("<li>{}</li>", escape(field(p))))
                .collect::<String>();
            format!("<tr><td>{name}</td><td><ul>{items}</ul></td></tr>")
        })
        .collect::<Vec<_>>()
        .join("\n");
    let months = &DATA["months"];
    let email = escape(field(&DATA["email"]));
    format!(
        r###"<h2>TIERS</h2>
<div class="list"><table class="tiers">
<thead><tr><th>Tier</th><th>What you get</th></tr></thead>
<tbody>
{rows}
</tbody>
</table></div>
<p><strong>{months}-month minimum</strong>, billed monthly through Buy Me a Coffee. Your placement goes live after the first payment and comes down if the membership ends before {months} months. Want to pay up front, by invoice or for longer? Email <a href="mailto:{email}">{email}</a>.</p>"###
    )
}

fn sponsors() -> String {
    let items=DATA["sponsors"].as_array().unwrap().iter().map(|s|{
        let url=escape(field(&s["url"]));
        let name=escape(field(&s["name"]));
        let labels=s["placements"].as_array().unwrap().iter().map(|p|match field(p){
            "site"=>"job board","readme"=>"GitHub README",other=>other
        }).collect::<Vec<_>>().join(" + ");
        format!(r#"<li><a href="{url}" rel="noopener noreferrer sponsored">{name}</a> <span class="dim">· {}</span></li>"#,escape(&labels))
    }).collect::<Vec<_>>().join("\n");
    format!("<h2>CURRENT SPONSORS</h2>\n<div class=\"list sponsors\"><ul>\n{items}\n</ul></div>")
}

struct Day {
    date: NaiveDate,
    visits: u64,
    views: u64,
}
fn date(v: &Value) -> Option<NaiveDate> {
    let d = NaiveDate::parse_from_str(v.as_str()?, "%Y-%m-%d").ok()?;
    (d.to_string() == field(v)).then_some(d)
}

fn series(cf: &Value) -> Vec<Day> {
    let Some(end) = date(&cf["window"]["end"]) else {
        return vec![];
    };
    let mut reported = cf["daily"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|d| {
            Some((
                date(&d["date"])?,
                (d["visits"].as_u64()?, d["page_views"].as_u64()?),
            ))
        })
        .peekable();
    let Some(&(first, _)) = reported.peek() else {
        return vec![];
    };
    // Avoid synthesizing years of data from a corrupt analytics window.
    if !(0..30).contains(&(end - first).num_days()) {
        return vec![];
    }
    let lookup = reported.collect::<HashMap<_, _>>();
    first
        .iter_days()
        .take_while(|d| *d <= end)
        .map(|date| {
            let (visits, views) = lookup.get(&date).copied().unwrap_or_default();
            Day {
                date,
                visits,
                views,
            }
        })
        .collect()
}
fn chart(days: &[Day], peak: u64) -> String {
    if peak == 0 {
        return String::new();
    }
    let width = days.len() * 10;
    let first = days[0].date;
    let last = days[days.len() - 1].date;
    let bars=days.iter().enumerate().map(|(i,d)|{
        let h=((d.visits as f64/peak as f64*94.).round() as usize).max(usize::from(d.visits>0));
        format!(r##"<rect x="{}" y="{}" width="8" height="{h}" fill="#ff9d3d"><title>{}: {} visits</title></rect>"##,i*10+1,100-h,d.date,number(&json!(d.visits)))
    }).collect::<Vec<_>>().join("\n");
    format!(
        r###"<svg class="chart" role="img" aria-labelledby="chart-title" viewBox="0 0 {width} 100" preserveAspectRatio="none">
<title id="chart-title">Daily visits, {first} to {last}</title>
{bars}
</svg>
<div class="axis" aria-hidden="true"><span>{first}</span><span>{last}</span></div>"###
    )
}
fn table(days: &[Day]) -> String {
    if days.is_empty() {
        return String::new();
    }
    let rows = days
        .iter()
        .map(|d| {
            format!(
                "<tr><td>{}</td><td>{}</td></tr>",
                d.date,
                number(&json!(d.visits))
            )
        })
        .collect::<Vec<_>>()
        .join("\n");
    format!(
        "<details><summary>Daily numbers</summary><div class=\"list\"><table>\n<thead><tr><th>Date (UTC)</th><th>Visits</th></tr></thead>\n<tbody>\n{rows}\n</tbody>\n</table></div></details>"
    )
}

fn reach_section(data: &Value, total: &str, active: &str) -> (String, String) {
    let days = series(&data["cloudflare"]);
    let n = days.len();
    let peak = days.iter().map(|d| d.visits).max().unwrap_or_default();
    let chart = chart(&days, peak);
    let table = table(&days);
    let window = if n == 0 {
        String::new()
    } else {
        format!(" (last {n} days)")
    };
    let source = if n == 0 {
        r#"<p class="dim">Visitor numbers come from Cloudflare Web Analytics and are published here once the site build can read them. Until then they show as not reported.</p>"#.to_string()
    } else {
        let updated = match field(&data["generated_at"]) {
            "" => String::new(),
            s => format!("; figures updated {}", escape(s)),
        };
        format!(
            r#"<p class="dim">Measured by Cloudflare Web Analytics on every page of jobs.riteshrana.engineer, {} to {} (UTC), days with no data counted as zero. Cloudflare counts a visit when someone arrives from another site or opens the address directly, and a page view for every page load. Stars and forks are read from the GitHub API{updated}.</p>"#,
            days[0].date,
            days[n - 1].date
        )
    };
    let fmt = |v: f64| {
        if n == 0 {
            MISSING.to_string()
        } else {
            number(&json!(v.round()))
        }
    };
    let visits = days.iter().map(|d| d.visits as f64).sum::<f64>();
    let views = days.iter().map(|d| d.views as f64).sum::<f64>();
    let avg = fmt(visits / n.max(1) as f64);
    let avg_views = fmt(views / n.max(1) as f64);
    let visits = fmt(visits);
    let views = fmt(views);
    let peak = fmt(peak as f64);
    let stars = number(&json!(data["github"]["stars"].as_u64()));
    let forks = number(&json!(data["github"]["forks"].as_u64()));
    let description = if n > 0 {
        format!(" It averages {avg} visits a day.")
    } else {
        String::new()
    };
    (
        format!(
            r###"<h2>REACH</h2>
<dl>
<dt>average daily visits{window}</dt><dd>{avg}</dd>
<dt>average daily page views{window}</dt><dd>{avg_views}</dd>
<dt>total visits{window}</dt><dd>{visits}</dd>
<dt>total page views{window}</dt><dd>{views}</dd>
<dt>busiest day (visits)</dt><dd>{peak}</dd>
<dt>GitHub stars</dt><dd>{stars}</dd>
<dt>GitHub forks</dt><dd>{forks}</dd>
<dt>open roles on the board</dt><dd>{total}</dd>
<dt>companies hiring now</dt><dd>{active}</dd>
</dl>
{chart}
{table}
{source}"###
        ),
        description,
    )
}

pub(super) fn page(data: &Value, site: &str, total: &str, active: &str) -> String {
    let (reach, line) = reach_section(data, total, active);
    let description = format!(
        "Sponsor NGJ, a free, open-source board of new grad and entry-level jobs.{line} Explore README and website sponsorship options."
    );
    let canonical = escape(&format!("{site}/sponsor/"));
    let image = escape(&format!("{site}/og-image.png"));
    let csp = escape(field(&DATA["csp"]));
    let css = field(&DATA["css"]);
    let repo = field(&ASSETS["repo"]);
    let legal = field(&ASSETS["legal"]).replace("../../", "../");
    let beacon = field(&ASSETS["beacon"]);
    let email = escape(field(&DATA["email"]));
    let request = escape(field(&DATA["request"]));
    let membership = escape(field(&DATA["membership"]));
    let donate = escape(field(&DATA["donate"]));
    let tiers = tiers();
    let sponsors = sponsors();
    format!(
        r###"<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="UTF-8">
<meta http-equiv="Content-Security-Policy" content="{csp}">
<meta name="viewport" content="width=device-width, initial-scale=1.0">
<title>Sponsor New Grad Jobs: reach and placements · NGJ</title>
<meta name="description" content="{description}">
<link rel="canonical" href="{canonical}">
<link rel="icon" type="image/svg+xml" href="../favicon.svg">
<meta property="og:type" content="website">
<meta property="og:site_name" content="NGJ · New Grad Jobs">
<meta property="og:title" content="Sponsor New Grad Jobs">
<meta property="og:description" content="{description}">
<meta property="og:url" content="{canonical}">
<meta property="og:image" content="{image}">
<meta name="twitter:card" content="summary_large_image">
<style>{css}</style>
</head>
<body>
<main>
<nav class="crumb" aria-label="Breadcrumb"><a class="brand" href="../" aria-label="NGJ, New Grad Jobs, home">NGJ</a> › sponsor</nav>
<h1>Sponsor New Grad Jobs</h1>
<p class="lead">NGJ is a free, open-source board of new grad and entry-level jobs in every field, refreshed about every 30 minutes from employers' own career sites. It is built for students and recent graduates, and sponsors keep it free for them.</p>
<div class="actions">
<a class="btn primary" href="{membership}" rel="noopener noreferrer">Become a sponsor</a>
<a class="btn ghost" href="mailto:{email}?subject=Sponsoring%20New%20Grad%20Jobs">Email {email}</a>
</div>
{reach}
{tiers}
<h2>HOW IT WORKS</h2>
<div class="list"><ol>
<li>Pick a tier on <a href="{membership}" rel="noopener noreferrer">Buy Me a Coffee</a>, or email <a href="mailto:{email}">{email}</a> first with questions.</li>
<li>Send your banner or logo, a one-paragraph description and your link, through a <a href="{request}" rel="noopener noreferrer">sponsor placement request</a> or by email.</li>
<li>Your placement goes live with a visible "Sponsored by" label once it passes the rules below.</li>
</ol></div>
<h2>RULES</h2>
<div class="list"><ul>
<li>Every placement is labelled "Sponsored by".</li>
<li>Nothing that misleads job seekers: no guaranteed-job or guaranteed-salary claims, no pay-to-apply schemes, no résumé mills.</li>
<li>No tracking pixels or scripts. A plain link, optionally with a <code>?ref=</code> parameter, is the most a placement can carry.</li>
<li>Sponsorship never buys influence over the job data: listings, rankings and categories are not for sale.</li>
</ul></div>
{sponsors}
<h2>JUST WANT TO HELP?</h2>
<p>One-off support of any size keeps the scraper running: <a href="{donate}" rel="noopener noreferrer">buy the maintainer a coffee</a>.</p>
<footer>
<a href="../">← all new grad jobs</a> · <a href="../about/">about</a> · <a href="../guides/">guides</a> · <a href="{repo}">GitHub</a>
{legal}
</footer>
</main>
{beacon}
</body>
</html>
"###
    )
}
