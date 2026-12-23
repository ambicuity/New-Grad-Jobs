//! Generate a standalone preview in a new directory. Never write to the live site.
use super::{ASSETS, date, escape, field, iso, render, valid};
use chrono::{DateTime, Utc};
use serde_json::Value;
use std::{
    collections::{HashMap, HashSet},
    fs, io,
    path::Path,
};

fn read(path: &Path) -> io::Result<Value> {
    match fs::read(path) {
        Ok(bytes) => Ok(serde_json::from_slice(&bytes)?),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Value::Null),
        Err(e) => Err(e),
    }
}

fn link(loc: &str, modified: Option<DateTime<Utc>>) -> String {
    let last = modified
        .map(|d| format!("<lastmod>{}</lastmod>", iso(d)))
        .unwrap_or_default();
    format!("  <url><loc>{}</loc>{last}</url>\n", escape(loc))
}

pub(super) fn item(root: &str, job: &Value, posted: Option<DateTime<Utc>>) -> String {
    let id = field(&job["job_id"]);
    let title = escape(field(&job["title"]));
    let company = escape(field(&job["company"]));
    let location = field(&job["location"]);
    let place = if location.is_empty() {
        String::new()
    } else {
        format!(r#" <span class="dim">· {}</span>"#, escape(location))
    };
    let time = posted
        .map(|d| {
            format!(
                r#" <time datetime="{}" class="dim">· {}</time>"#,
                iso(d),
                d.date_naive()
            )
        })
        .unwrap_or_default();
    format!(
        r#"<li><a href="{root}job/{id}/">{title}</a> <span class="co">{company}</span>{place}{time}</li>"#
    )
}

pub fn generate(input: &Path, output: &Path, site: &str) -> io::Result<()> {
    let site = site.trim_end_matches('/');
    if !super::Url::parse(site).is_ok_and(|u| {
        matches!(u.scheme(), "https" | "http")
            && u.has_host()
            && u.query().is_none()
            && u.fragment().is_none()
    }) || site.chars().any(char::is_control)
    {
        return Err(io::Error::other("Invalid site URL"));
    }
    let mut data = read(&input.join("jobs.json"))?;
    if !data["jobs"].is_array() {
        data = read(&input.join("jobs-index.json"))?;
    }
    let jobs = data["jobs"]
        .as_array()
        .ok_or_else(|| io::Error::other("Missing jobs array"))?;
    let mut seen = HashSet::new();
    let mut entries: Vec<_> = jobs
        .iter()
        .filter(|j| valid(j) && seen.insert(field(&j["job_id"])))
        .map(|j| (j, date(&j["posted_at"])))
        .collect();
    entries.sort_by_key(|(j, d)| {
        (
            j["is_closed"] == true,
            std::cmp::Reverse(d.map(|v| v.timestamp_millis()).unwrap_or(0)),
        )
    });
    let count = entries.partition_point(|(j, _)| j["is_closed"] != true);
    let generated = date(&data["meta"]["generated_at"]).or_else(|| entries[..count].first()?.1);
    fs::create_dir(output)?;
    let pages = output.join("job");
    fs::create_dir(&pages)?;
    let mut shards = HashMap::new();
    let mut xml = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<urlset xmlns=\"http://www.sitemaps.org/schemas/sitemap/0.9\">\n",
    );
    xml.push_str(&link(&format!("{site}/"), generated));
    let (paths, browse) = super::landing::write(&entries[..count], generated, site, output)?;
    for path in paths {
        xml.push_str(&link(&format!("{site}/{path}"), generated));
    }
    if count > 0 {
        super::board::write(input, output, site, count, generated)?;
        for path in ["about/", "sponsor/"] {
            xml.push_str(&link(&format!("{site}/{path}"), generated));
        }
    }
    super::content::write(output, site)?;
    for policy in super::content::POLICIES.iter() {
        xml.push_str(&link(
            &format!("{site}/{}/", policy.slug),
            date(&Value::from(policy.get("updated"))),
        ));
    }
    if !super::content::DOCS.is_empty() {
        xml.push_str(&link(&format!("{site}/guides/"), None));
        for guide in super::content::DOCS.iter() {
            xml.push_str(&link(&format!("{site}/guides/{}/", guide.slug), None));
        }
    }
    let mut items = Vec::new();
    for (i, (job, posted)) in entries.into_iter().enumerate() {
        let id = field(&job["job_id"]);
        let mut description = field(&job["description"]);
        if let Some(key) = crate::description_shard(id) {
            if let std::collections::hash_map::Entry::Vacant(entry) = shards.entry(key) {
                entry.insert(read(
                    &input.join("descriptions").join(format!("{key}.json")),
                )?);
            }
            if let Some(full) = shards[&key][id].as_str().filter(|s| !s.is_empty()) {
                description = full;
            }
        }
        let html = render(job, description, site, generated)
            .ok_or_else(|| io::Error::other("Invalid job"))?;
        fs::create_dir(pages.join(id))?;
        fs::write(pages.join(id).join("index.html"), html)?;
        if i < count {
            xml.push_str(&link(&format!("{site}/job/{id}/"), posted));
            if i < 200 {
                items.push(item("./", job, posted));
            }
        }
    }
    xml.push_str("</urlset>\n");
    fs::write(output.join("sitemap.xml"), xml)?;
    fs::write(
        output.join("robots.txt"),
        format!("User-agent: *\nAllow: /\n\nSitemap: {site}/sitemap.xml\n"),
    )?;
    let list = if items.is_empty() {
        String::new()
    } else {
        format!(
            r#"<section class="ng-static" aria-labelledby="ng-static-h">
<h1 id="ng-static-h">New grad &amp; entry-level jobs — latest {} of {count}</h1>
<ol>
{}
</ol>
{browse}<p class="dim">Full data: <a href="./jobs.json">jobs.json</a> · <a href="./feed.xml">RSS feed</a> · <a href="{}#readme">README job tables</a></p>
</section>"#,
            items.len(),
            items.join("\n"),
            field(&ASSETS["repo"])
        )
    };
    fs::write(output.join("prerender.html"), list)
}
