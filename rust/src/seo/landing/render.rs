use super::{COLLATOR, Kind::*, Page, Stamp, field, remote};
use crate::seo::{
    ASSETS, escape,
    site::item,
    text::{clean, script, truncate},
};
use indexmap::IndexMap;
use serde_json::json;

fn head(
    title: &str,
    description: &str,
    site: &str,
    path: &str,
    root: &str,
    schema: String,
) -> String {
    let title = escape(title);
    let description = escape(&truncate(&clean(description)));
    let csp = escape(field(&ASSETS["csp"]));
    let css = field(&ASSETS["css"]);
    let canonical = escape(&format!("{site}/{path}"));
    let image = escape(&format!("{site}/og-image.png"));
    format!(
        r#"<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="UTF-8">
<meta http-equiv="Content-Security-Policy" content="{csp}">
<meta name="viewport" content="width=device-width, initial-scale=1.0">
<title>{title}</title>
<meta name="description" content="{description}">
<link rel="canonical" href="{canonical}">
<link rel="icon" type="image/svg+xml" href="{root}favicon.svg">
<link rel="alternate" type="application/rss+xml" title="New Grad Jobs RSS Feed" href="{root}feed.xml">
<meta property="og:type" content="website">
<meta property="og:site_name" content="NGJ · New Grad Jobs">
<meta property="og:title" content="{title}">
<meta property="og:description" content="{description}">
<meta property="og:url" content="{canonical}">
<meta property="og:image" content="{image}">
<meta name="twitter:card" content="summary_large_image">
<style>{css}</style>
{schema}</head>"#
    )
}

fn footer(root: &str) -> String {
    let repo = field(&ASSETS["repo"]);
    let legal = field(&ASSETS["legal"]).replace("../../", root);
    let beacon = field(&ASSETS["beacon"]);
    format!(
        r#"<footer>
<a href="{root}">← all new grad jobs</a> · <a href="{root}feed.xml">RSS</a> · <a href="{repo}">GitHub</a>
{legal}
</footer>
</main>
{beacon}
</body>
</html>
"#
    )
}

fn subscribe(path: &str, root: &str, site: &str) -> String {
    let scope = if path == "feed.xml" {
        "every new role"
    } else {
        "new roles on this page"
    };
    // Match encodeURIComponent for the nested Feedly URL.
    const SET: &percent_encoding::AsciiSet = &percent_encoding::NON_ALPHANUMERIC
        .remove(b'-')
        .remove(b'_')
        .remove(b'.')
        .remove(b'!')
        .remove(b'~')
        .remove(b'*')
        .remove(b'\'')
        .remove(b'(')
        .remove(b')');
    let absolute = format!("{site}/{path}");
    let encoded = escape(&percent_encoding::utf8_percent_encode(&absolute, SET).to_string());
    format!(
        r#"<p class="subscribe">Get alerts for {scope}: <a href="{root}{path}">RSS feed</a> · <a href="https://feedly.com/i/subscription/feed/{encoded}" rel="nofollow noopener noreferrer">open in Feedly</a> · paste the feed URL into any RSS-to-email service (Blogtrottr, Feedrabbit, …) for email alerts.</p>"#
    )
}

pub(super) fn browse(pages: &[Page]) -> String {
    let links = pages
        .iter()
        .filter(|p| p.featured())
        .map(|p| {
            format!(
                r#"<a href="./{}">{}</a> ({})"#,
                p.path,
                escape(&p.name),
                p.entries.len()
            )
        })
        .collect::<Vec<_>>();
    if links.is_empty() {
        return String::new();
    }
    format!(
        "<p class=\"dim\">Browse: <a href=\"./jobs/\">all pages</a> · {} · <a href=\"./guides/\">guides</a> · <a href=\"./about/\">how it works</a></p>\n",
        links.join(" · ")
    )
}

fn nav(pages: &[Page], current: &Page, root: &str) -> String {
    let mut links = vec![format!(r#"<a href="{root}jobs/">All pages</a>"#)];
    for p in pages
        .iter()
        .filter(|p| p.featured() && p.path != current.path)
    {
        links.push(format!(
            r#"<a href="{root}{}">{}</a> <span class="dim">{}</span>"#,
            p.path,
            escape(&p.name),
            p.entries.len()
        ));
    }
    format!(
        r#"<nav class="browse" aria-label="Browse new grad jobs">{}</nav>"#,
        links.join(" · ")
    )
}

fn schema(page: &Page, heading: &str, site: &str) -> String {
    let items=page.entries.iter().take(100).enumerate().map(|(i,(job,_))|json!({
        "@type":"ListItem","position":i+1,"url":format!("{site}/job/{}/",field(&job["job_id"])),
        "name":format!("{} at {}",field(&job["title"]),field(&job["company"]))
    })).collect::<Vec<_>>();
    let data = json!({"@context":"https://schema.org","@type":"ItemList","name":heading,
        "numberOfItems":page.entries.len(),"itemListElement":items});
    format!(
        "<script type=\"application/ld+json\">{}</script>\n",
        script(&data)
    )
}

fn headings(page: &Page) -> (String, String, String) {
    let name = &page.name;
    let (title, h1, what) = match page.kind {
        Category => (
            format!("New Grad {name} Jobs"),
            format!("New grad {name} jobs"),
            format!("entry-level {name} roles"),
        ),
        Company => (
            format!("New Grad Jobs at {name}"),
            format!("New grad jobs at {name}"),
            format!("new grad and entry-level roles at {name}"),
        ),
        Location | Country => (
            format!("New Grad Jobs in {name}"),
            format!("New grad jobs in {name}"),
            format!("new grad roles in {name}"),
        ),
        Remote => (
            "Remote New Grad Jobs".into(),
            "Remote new grad jobs".into(),
            "remote new grad roles".into(),
        ),
        Visa => (
            "New Grad Jobs With No Visa Restriction Stated".into(),
            "New grad jobs with no visa or citizenship restriction stated".into(),
            "new grad roles whose posting states no visa sponsorship or citizenship restriction"
                .into(),
        ),
        New => (
            "New Grad Jobs Added This Week".into(),
            "New grad jobs added this week".into(),
            "new grad roles added in the last 7 days".into(),
        ),
    };
    (
        format!("{title} ({} open) · NGJ", page.entries.len()),
        h1,
        what,
    )
}

fn intro(page: &Page, what: &str, generated: Stamp) -> (String, String) {
    let mut counts = IndexMap::<&str, usize>::new();
    let mut remote_count = 0;
    for (job, _) in &page.entries {
        *counts.entry(field(&job["company"])).or_default() += 1;
        remote_count += usize::from(remote(job));
    }
    let mut description = format!("{} {what}", page.entries.len());
    let mut companies = String::new();
    if page.kind != Company {
        let noun = if counts.len() == 1 {
            "company"
        } else {
            "companies"
        };
        description.push_str(&format!(" at {} {noun}", counts.len()));
        counts.sort_by(|a, x, b, y| y.cmp(x).then_with(|| COLLATOR.compare(a, b)));
        let top = counts
            .into_iter()
            .take(5)
            .map(|(name, n)| format!(r#"<span class="co">{}</span> ({n})"#, escape(name)))
            .collect::<Vec<_>>();
        companies = format!("<p>Hiring most: {}.</p>", top.join(", "));
    }
    if page.kind != Remote && remote_count > 0 {
        description.push_str(&format!(", {remote_count} remote"));
    }
    description.push_str(". Direct from company career sites, refreshed every 30 minutes.");
    if let Some(d) = generated {
        description.push_str(&format!(" Updated {}.", d.date_naive()));
    }
    (description, companies)
}

pub(super) fn page(p: &Page, pages: &[Page], site: &str, generated: Stamp) -> String {
    let root = "../".repeat(p.path.matches('/').count());
    let (title, heading, what) = headings(p);
    let (description, companies) = intro(p, &what, generated);
    let head = head(
        &title,
        &description,
        site,
        &p.path,
        &root,
        schema(p, &heading, site),
    );
    let heading = escape(&heading);
    let name = escape(&p.name);
    let description = escape(&description);
    let honesty = if p.kind == Visa {
        r#"<p class="dim">"No restriction stated" means the posting text names neither a sponsorship exclusion nor a citizenship requirement. It does not guarantee sponsorship; check with the employer.</p>"#
    } else {
        ""
    };
    let query = escape(&p.query);
    let feed = if matches!(p.kind, Category | Remote | Visa) {
        format!(
            "feeds/{}.xml",
            p.path.trim_start_matches("jobs/").trim_end_matches('/')
        )
    } else {
        "feed.xml".into()
    };
    let subscribe = subscribe(&feed, &root, site);
    let nav = nav(pages, p, &root);
    let updated = generated
        .map(|d| format!(" · UPDATED {}", d.date_naive()))
        .unwrap_or_default();
    let total = p.entries.len();
    let cap = if total > 300 {
        format!(
            r#"<p class="dim">Showing the newest 300 of {total}. The job board lists all of them.</p>"#
        )
    } else {
        String::new()
    };
    let items = p
        .entries
        .iter()
        .take(300)
        .map(|(job, d)| item(&root, job, *d))
        .collect::<Vec<_>>()
        .join("\n");
    let footer = footer(&root);
    format!(
        r#"{head}
<body>
<main>
<nav class="crumb" aria-label="Breadcrumb"><a class="brand" href="{root}" aria-label="NGJ, New Grad Jobs, home">NGJ</a> › <a href="{root}jobs/">browse</a> › {name}</nav>
<h1>{heading}</h1>
<p>{description}</p>
{companies}
{honesty}
<div class="actions">
<a class="btn primary" href="{root}?{query}">OPEN IN JOB BOARD</a>
</div>
{subscribe}
{nav}
<h2>OPEN ROLES{updated}</h2>
{cap}
<div class="list">
<ol>
{items}
</ol>
</div>
{footer}"#
    )
}

fn section(label: &str, items: Vec<String>) -> String {
    format!(
        "<h2>{label}</h2>\n<div class=\"list\"><ul>\n{}\n</ul></div>",
        items.join("\n")
    )
}

pub(super) fn hub(pages: &[Page], site: &str, generated: Stamp, total: usize) -> String {
    let root = "../";
    let title = format!("Browse New Grad Jobs by Role, Company and City ({total} open) · NGJ");
    let mut description = format!(
        "{total} new grad and entry-level roles, grouped by role, company, city and work setup. Every count is live from company career-site APIs, refreshed about every 30 minutes."
    );
    if let Some(d) = generated {
        description.push_str(&format!(" Updated {}.", d.date_naive()));
    }
    let head = head(&title, &description, site, "jobs/", root, String::new());
    let description = escape(&description);
    let mut sections = Vec::new();
    for (kind, label) in [
        (Category, "BY ROLE"),
        (Remote, "BY WORK SETUP"),
        (Company, "BY COMPANY"),
        (Location, "BY CITY"),
        (Country, "BY COUNTRY"),
    ] {
        let mut items = vec![];
        for p in pages {
            if p.kind == kind || (kind == Remote && matches!(p.kind, Visa | New)) {
                items.push(format!(
                    r#"<li><a href="{root}{}">{}</a> <span class="dim">{} open</span></li>"#,
                    p.path,
                    escape(&p.name),
                    p.entries.len()
                ));
            }
        }
        if !items.is_empty() {
            sections.push(section(label, items));
        }
    }
    let sections = sections.join("\n");
    let links = crate::seo::content::DOCS
        .iter()
        .map(|g| {
            format!(
                r#"<li><a href="{root}guides/{}/">{}</a></li>"#,
                escape(g.slug),
                escape(g.get("title"))
            )
        })
        .collect::<Vec<_>>();
    let guides = if links.is_empty() {
        String::new()
    } else {
        section("GUIDES", links)
    };
    let subscribe = subscribe("feed.xml", root, site);
    let footer = footer(root);
    format!(
        r#"{head}
<body>
<main>
<nav class="crumb" aria-label="Breadcrumb"><a class="brand" href="{root}" aria-label="NGJ, New Grad Jobs, home">NGJ</a> › browse</nav>
<h1>Browse new grad jobs</h1>
<p>{description}</p>
<div class="actions">
<a class="btn primary" href="{root}?">OPEN THE JOB BOARD</a>
</div>
{subscribe}
{sections}
{guides}
<h2>HOW IT WORKS</h2>
<p><a href="{root}about/">Sources, filter rules and this run's numbers</a>.</p>
{footer}"#
    )
}
