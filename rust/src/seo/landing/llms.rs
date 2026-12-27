use super::{Kind, Page, Stamp};
use crate::seo::content::{Document, ORDERED, POLICIES};
use chrono::SecondsFormat;

fn template(site: &str, snapshot: &str, policies: &str, guides: &str, browse: &str) -> String {
    format!(
        r###"# NGJ · New Grad Jobs

> NGJ is a free, fully automated board of new grad and entry-level jobs in every field (software, data, engineering, finance, marketing, sales, healthcare and more) worldwide. It pulls postings straight from employers' own careers systems (Greenhouse, Lever, Ashby, SmartRecruiters, Oracle HCM, Rippling, UKG, ADP, Workable, Paylocity, SuccessFactors, iCIMS, Workday) and from Indeed, filters them by published rules, and republishes them as static pages and JSON about every 30 minutes.{snapshot}

NGJ is a discovery service, not an employer or recruiter. It has no accounts and no server: everything is a static file on GitHub Pages, regenerated on every run. Listings can change or close between runs, so check `meta.generated_at` in jobs.json and send people to the employer's own posting (the `url` field) to confirm details and apply.

For data, prefer the files below to crawling the HTML pages: jobs.json holds every open listing in one request. Each job has `job_id` (stable: "job_" + 20 hex characters, also used in `/job/<job_id>/` page URLs), `title`, `company`, `location`, `url` (the employer's posting), `posted_at` and `first_seen` (ISO 8601 UTC), `last_checked` (only on a Workday job kept from an earlier run while its employer is rate limited: when it was last seen, at most 72 hours ago), `source` (the careers system it came from), `category` (`{{id, name}}`), `company_tier`, `flags` (`no_sponsorship`, `us_citizenship_required`), `comp` (salary only when the posting states it, else null), `is_closed` and `description` (a plain-text excerpt of at most 3,000 characters, empty for some sources such as Workday; the full cleaned description, up to 50,000 characters, is in descriptions/<0-f>.json keyed by job_id).

Visa labels are literal: "no restriction stated" means the posting states no sponsorship or citizenship restriction, not that the role sponsors visas. NGJ never estimates salaries or counts.

Licensing: NGJ's code, guides and documentation are MIT licensed. Job titles, descriptions and employer names belong to the employers and source platforms that published them and are not covered by NGJ's licence. Credit the employer and link the original posting when you quote a listing, and do not imply that NGJ or an employer endorses anything. See the copyright policy below.

## Data files

- [jobs.json]({site}/jobs.json): every open listing with a description excerpt; schema in the README
- [jobs-index.json]({site}/jobs-index.json): the same listings without descriptions (what the board loads first); descriptions are sharded in descriptions/<0-f>.json by job_id
- [feed.xml]({site}/feed.xml): RSS of newly discovered roles; per-category, remote and no-visa-restriction feeds live under feeds/
- [health.json]({site}/health.json): telemetry for the latest run: status, per-source counts and failures
- [sitemap.xml]({site}/sitemap.xml): every static page, including one page per open job

## About and policies

- [How this board works]({site}/about/): sources, inclusion rules and the latest run's numbers
{policies}- [Third-party licences]({site}/third-party-licenses.txt): licence texts for the software and font bundled with the site
{guides}{browse}
## Optional

- [jobs-extended.json]({site}/jobs-extended.json): near misses: postings that fail only soft rules (internship or co-op, level III+, 60 to 120 days old); never counted
- [corpus-index.json]({site}/corpus-index.json): every unique posting in the latest data, before filtering (large)
- [Interactive board]({site}/): the JavaScript job board; filters are kept in the URL query string
- [Source repository](https://github.com/ambicuity/New-Grad-Jobs): MIT-licensed scraper and site; README documents the jobs.json schema
- [config.yml](https://github.com/ambicuity/New-Grad-Jobs/blob/main/config.yml): every configured employer board and the filter signals
- [Architecture](https://github.com/ambicuity/New-Grad-Jobs/blob/main/docs/architecture.md): how a run fetches, filters and publishes
"###
    )
}
fn roles(n: usize) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, c) in digits.char_indices() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out.push_str(if n == 1 { " open role" } else { " open roles" });
    out
}

fn link(name: &str, url: &str, notes: &str) -> String {
    let name = name
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .replace(['[', ']'], "");
    let notes = notes.split_whitespace().collect::<Vec<_>>().join(" ");
    let sep = if notes.is_empty() { "" } else { ": " };
    format!("- [{name}]({url}){sep}{notes}\n")
}

fn document(doc: &Document, base: &str) -> String {
    let url = format!("{base}/{}/index.md", doc.slug);
    link(doc.get("title"), &url, doc.get("description"))
}

pub(super) fn render(site: &str, generated: Stamp, total: usize, pages: &[Page]) -> String {
    let mut snapshot = String::new();
    if total > 0 {
        let when = generated
            .map(|d| format!(" as of {}", d.to_rfc3339_opts(SecondsFormat::Secs, true)))
            .unwrap_or_default();
        snapshot = format!(" This build lists {}{when}.", roles(total));
    }
    let policies = POLICIES
        .iter()
        .map(|doc| document(doc, site))
        .collect::<String>();
    let mut guides = String::new();
    if !ORDERED.is_empty() {
        guides.push_str("\n## Guides\n\n");
        let base = format!("{site}/guides");
        for doc in ORDERED.iter() {
            guides.push_str(&document(doc, &base));
        }
    }
    let mut browse = String::new();
    let mut categories = pages
        .iter()
        .filter(|p| p.kind == Kind::Category)
        .collect::<Vec<_>>();
    if !categories.is_empty() {
        categories.sort_by_key(|p| std::cmp::Reverse(p.entries.len()));
        browse.push_str("\n## Browse\n\n");
        browse.push_str(&link(
            "All landing pages",
            &format!("{site}/jobs/"),
            "jobs by role, company, metro, country, remote and visa",
        ));
        for p in categories {
            browse.push_str(&link(
                &format!("{} jobs", p.name),
                &format!("{site}/{}", p.path),
                &roles(p.entries.len()),
            ));
        }
    }
    template(site, &snapshot, &policies, &guides, &browse)
}
