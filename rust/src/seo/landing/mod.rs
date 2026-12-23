//! Derive navigation and landing pages from the same sorted open jobs as the sitemap.
mod llms;
mod render;
use super::{date, field};
use crate::geo;
use chrono::{DateTime, Utc};
use icu_collator::{Collator, CollatorBorrowed};
use indexmap::IndexMap;
use serde_json::Value;
use std::{cmp::Reverse, collections::HashSet, fs, io, path::Path, sync::LazyLock};
use unicode_normalization::UnicodeNormalization;

type Stamp = Option<DateTime<Utc>>;
type Entry<'a> = (&'a Value, Stamp);
static DATA: LazyLock<Value> =
    LazyLock::new(|| serde_json::from_str(include_str!("../../../landing.json")).unwrap());
pub(super) static COLLATOR: LazyLock<CollatorBorrowed<'static>> =
    LazyLock::new(|| Collator::try_new(Default::default(), Default::default()).unwrap());

#[derive(PartialEq, Eq, Clone, Copy)]
enum Kind {
    Category,
    Company,
    Location,
    Country,
    Remote,
    Visa,
    New,
}
use Kind::*;

struct Page<'a> {
    kind: Kind,
    name: String,
    path: String,
    query: String,
    entries: Vec<Entry<'a>>,
}

impl<'a> Page<'a> {
    fn new(
        kind: Kind,
        name: &str,
        path: &str,
        key: &str,
        value: &str,
        entries: Vec<Entry<'a>>,
    ) -> Self {
        let query = url::form_urlencoded::Serializer::new(String::new())
            .append_pair(key, value)
            .finish();
        Self {
            kind,
            name: name.into(),
            path: format!("jobs/{path}/"),
            query,
            entries,
        }
    }
    fn featured(&self) -> bool {
        matches!(self.kind, Category | Remote | Visa | New)
    }
}

fn slug(s: &str) -> String {
    let mut out = String::new();
    for c in s
        .nfkd()
        .filter(|c| !('\u{300}'..='\u{36f}').contains(c))
        .flat_map(char::to_lowercase)
    {
        if c.is_ascii_alphanumeric() {
            out.push(c);
        } else if !out.is_empty() && !out.ends_with('-') {
            out.push('-');
        }
        if out.len() == 60 {
            break;
        }
    }
    out.trim_end_matches('-').into()
}

fn remote(job: &Value) -> bool {
    let mut found = false;
    for text in [field(&job["location"]), field(&job["title"])] {
        for word in text.split(|c: char| !c.is_ascii_alphanumeric() && c != '_') {
            if word.eq_ignore_ascii_case("hybrid") {
                return false;
            }
            found |= word.eq_ignore_ascii_case("remote");
        }
    }
    found
}

#[derive(Default)]
struct Metro<'a> {
    spellings: IndexMap<String, usize>,
    jobs: Vec<Entry<'a>>,
}

fn groups<'a>(entries: &[Entry<'a>], generated: Stamp) -> Vec<Page<'a>> {
    let mut categories = IndexMap::<&str, Vec<_>>::new();
    let mut companies = IndexMap::<&str, Vec<_>>::new();
    let mut cities = IndexMap::<(String, String), Metro>::new();
    let mut countries = IndexMap::<String, Vec<_>>::new();
    let mut facets = [
        Page::new(Remote, "Remote", "remote", "remote", "remote", vec![]),
        Page::new(
            Visa,
            "No visa restriction",
            "no-visa-restriction",
            "visa",
            "none",
            vec![],
        ),
        Page::new(New, "New this week", "new-this-week", "new", "168", vec![]),
    ];
    for &entry @ (job, posted) in entries {
        let id = field(&job["category"]["id"]);
        if id != "other" && DATA["roles"][id].is_string() {
            categories.entry(id).or_default().push(entry);
        }
        companies
            .entry(field(&job["company"]).trim())
            .or_default()
            .push(entry);
        let flags = &job["flags"];
        let fresh = generated
            .zip(date(&job["first_seen"]).or(posted))
            .is_some_and(|(now, seen)| {
                seen.timestamp_millis() >= now.timestamp_millis() - 168 * 3_600_000
            });
        let visa = flags["no_sponsorship"] == false && flags["us_citizenship_required"] == false;
        for (group, include) in facets.iter_mut().zip([remote(job), visa, fresh]) {
            if include {
                group.entries.push(entry);
            }
        }
        let location = geo::facets(&geo::parse(field(&job["location"])));
        for metro in location["metros"].as_array().unwrap() {
            let name = field(&metro["locality"]);
            let group = cities
                .entry((name.to_lowercase(), field(&metro["code"]).into()))
                .or_default();
            *group.spellings.entry(name.into()).or_default() += 1;
            group.jobs.push(entry);
        }
        for code in location["countries"].as_array().unwrap() {
            countries.entry(field(code).into()).or_default().push(entry);
        }
    }
    let mut pages = vec![];
    for (id, list) in categories {
        let label = field(&list[0].0["category"]["name"]);
        let name = if label.is_empty() { id } else { label };
        let path = slug(id);
        if !matches!(
            path.as_str(),
            "" | "at" | "in" | "remote" | "no-visa-restriction" | "new-this-week"
        ) {
            pages.push(Page::new(
                Category,
                name,
                &path,
                "role",
                field(&DATA["roles"][id]),
                list,
            ));
        }
    }
    pages.extend(facets.into_iter().filter(|p| !p.entries.is_empty()));
    companies.sort_by(|a, x, b, y| y.len().cmp(&x.len()).then_with(|| COLLATOR.compare(a, b)));
    let mut used = HashSet::new();
    for (name, list) in companies.into_iter().filter(|(_, l)| l.len() >= 3).take(30) {
        let path = slug(name);
        if !path.is_empty() && used.insert(path.clone()) {
            pages.push(Page::new(
                Company,
                name,
                &format!("at/{path}"),
                "co",
                name,
                list,
            ));
        }
    }
    cities.sort_by(|a, x, b, y| {
        y.jobs
            .len()
            .cmp(&x.jobs.len())
            .then_with(|| COLLATOR.compare(&a.1, &b.1))
    });
    let mut reserved: HashSet<_> = geo::country_names().map(slug).collect();
    for ((_, code), mut metro) in cities
        .into_iter()
        .filter(|(_, m)| m.jobs.len() >= 5)
        .take(20)
    {
        metro.spellings.sort_by_key(|_, n| Reverse(*n));
        let name = format!("{}, {code}", metro.spellings.first().unwrap().0);
        let path = slug(&name);
        if !path.is_empty() && reserved.insert(path.clone()) {
            pages.push(Page::new(
                Location,
                &name,
                &format!("in/{path}"),
                "metro",
                &name,
                metro.jobs,
            ));
        }
    }
    for (code, list) in countries {
        let name = geo::country_name(&code);
        pages.push(Page::new(
            Country,
            name,
            &format!("in/{}", slug(name)),
            "country",
            &code,
            list,
        ));
    }
    pages
}

pub(super) fn write(
    entries: &[Entry],
    generated: Stamp,
    site: &str,
    output: &Path,
) -> io::Result<(Vec<String>, String)> {
    let pages = groups(entries, generated);
    fs::write(
        output.join("llms.txt"),
        llms::render(site, generated, entries.len(), &pages),
    )?;
    if pages.is_empty() {
        return Ok((vec![], String::new()));
    }
    let mut paths = vec!["jobs/".to_string()];
    fs::create_dir(output.join("jobs"))?;
    fs::write(
        output.join("jobs/index.html"),
        render::hub(&pages, site, generated, entries.len()),
    )?;
    for page in &pages {
        let dir = output.join(&page.path);
        fs::create_dir_all(dir.parent().unwrap())?;
        fs::create_dir(&dir)?;
        fs::write(
            dir.join("index.html"),
            render::page(page, &pages, site, generated),
        )?;
        paths.push(page.path.clone());
    }
    Ok((paths, render::browse(&pages)))
}
