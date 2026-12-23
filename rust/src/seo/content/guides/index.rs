use super::{
    DOCS, Document, MARGINS, ORDERED, STYLE, escape, field, footer, format_label, head, known,
    markdown, minutes, tags,
};
use indexmap::IndexMap;

fn card(g: &Document) -> String {
    let slug = g.slug;
    let title = escape(g.get("title"));
    let desc = g.get("description");
    let summary = if desc.is_empty() {
        String::new()
    } else {
        format!("<p class=\"summary\">{}</p>\n", escape(desc))
    };
    let formats = escape(&g.formats.join(" "));
    let mut parts = vec![g.get("title"), desc, g.get("section")];
    parts.extend(g.formats.iter().map(|id| format_label(id)));
    let search = escape(&parts.join(" ").to_lowercase());
    let tags = tags(g);
    let minutes = minutes(g);
    format!(
        r###"<li class="card" data-guide="{slug}" data-formats="{formats}" data-text="{search}">
<h3><a href="../guides/{slug}/">{title}</a></h3>
<p class="meta">{tags} <span>{minutes} min read</span></p>
{summary}<button type="button" class="star" data-save aria-pressed="false" aria-label="Save {title}" hidden>☆</button>
</li>"###
    )
}

fn paths() -> (usize, String) {
    let mut items = vec![];
    for path in STYLE["paths"].as_array().unwrap() {
        let links = path["steps"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|slug| DOCS.iter().find(|g| g.slug == slug))
            .map(|g| {
                format!(
                    r#"<li><a href="../guides/{}/">{}</a> <span class="dim">· {} min</span></li>"#,
                    g.slug,
                    escape(g.get("title")),
                    minutes(g)
                )
            })
            .collect::<Vec<_>>();
        if links.is_empty() {
            continue;
        }
        let id = escape(field(&path["id"]));
        let label = escape(field(&path["label"]));
        let explain = escape(field(&path["explain"]));
        items.push(format!(
            r#"<details class="path" name="path" id="path-{id}">
<summary>{label} <span class="n">{}</span></summary>
<div class="path-body">
<p>{explain}</p>
<ol>
{}
</ol>
</div>
</details>"#,
            links.len(),
            links.join("\n")
        ));
    }
    if items.is_empty() {
        return (0, String::new());
    }
    (
        items.len(),
        format!(
            r#"<section class="panel paths" aria-labelledby="paths-h">
<h2 class="panel-h" id="paths-h">PICK YOUR SITUATION</h2>
<div class="path-list">
{}
</div>
</section>"#,
            items.join("\n")
        ),
    )
}

fn toolbar() -> String {
    let count = DOCS.len();
    let options = STYLE["formats"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|f| DOCS.iter().any(|g| g.formats.contains(&field(&f["id"]))))
        .map(|f| {
            format!(
                r#"<option value="{}">{}</option>"#,
                escape(field(&f["id"])),
                escape(field(&f["label"]))
            )
        })
        .collect::<Vec<_>>()
        .join("\n");
    format!(
        r###"<div class="toolbar" data-guides-toolbar hidden>
<div class="search"><label class="sr-only" for="guide-q">Search guides</label><input type="search" id="guide-q" placeholder="/ search {count} guides" autocomplete="off" spellcheck="false"></div>
<div class="views" role="group" aria-label="Show">
<button type="button" data-view="all" aria-pressed="true">All <span data-count="all">{count}</span></button>
<button type="button" data-view="unread" aria-pressed="false">Unread <span data-count="unread">{count}</span></button>
<button type="button" data-view="saved" aria-pressed="false">★ Saved <span data-count="saved">0</span></button>
</div>
<div><label class="sr-only" for="guide-format">Format</label><select id="guide-format">
<option value="">All formats</option>
{options}
</select></div>
</div>
<p class="progress" data-guides-progress hidden>Read <strong data-count="read">0</strong> of {count}</p>"###
    )
}
fn plural(n: usize, word: &str) -> String {
    format!("{n} {word}{}", if n == 1 { "" } else { "s" })
}

pub(super) fn render(site: &str) -> String {
    let description = "Short, practical guides for the new grad job search: what counts as a new grad job, reading postings, résumés, visas and OPT, interviews, offers, and how this board collects and classifies its data.";
    let head = head(
        site,
        "New Grad Job Search Guides · NGJ",
        description,
        &format!("{site}/guides/"),
        None,
    );
    let mut groups = IndexMap::<&str, Vec<&Document>>::new();
    for g in ORDERED.iter() {
        let name = g.get("section");
        groups
            .entry(if known(name) { name } else { "More" })
            .or_default()
            .push(g);
    }
    let (n, panel) = paths();
    let mut stats = vec![
        plural(DOCS.len(), "guide"),
        plural(groups.len(), "section"),
        plural(n, "reading path"),
    ];
    if let Some(d) = DOCS
        .iter()
        .map(|g| g.get("updated"))
        .filter(|s| !s.is_empty())
        .max()
    {
        stats.push(format!("last updated {d}"));
    }
    let stats = stats.join(" · ");
    let mut chips = vec![];
    let mut sections = vec![];
    for (name, docs) in groups {
        let id = markdown::slug(name);
        let count = docs.len();
        chips.push(format!(
            r##"<a href="#sec-{id}">{}<span class="n">{count}</span></a>"##,
            escape(name)
        ));
        let cards = docs.iter().map(|d| card(d)).collect::<Vec<_>>().join("\n");
        sections.push(format!(
            r#"<section class="sec" id="sec-{id}" data-section>
<h2>{} <span class="n" data-section-count>({count})</span></h2>
<ul class="cards">
{cards}
</ul>
</section>"#,
            escape(&name.to_uppercase())
        ));
    }
    let chips = chips.join("\n");
    let sections = sections.join("\n");
    let toolbar = toolbar();
    let sponsor = field(&STYLE["indexTop"]);
    let footer = footer("../");
    let margins = MARGINS;
    let boot = field(&STYLE["boot"]);
    format!(
        r###"<!DOCTYPE html>
<html lang="en" data-ngj-guides="index">
{head}
<body>
<div class="guide-shell">
<main class="wide">
<nav class="crumb" aria-label="Breadcrumb"><a class="brand" href="../" aria-label="NGJ, New Grad Jobs, home">NGJ</a> › guides</nav>
<header class="hero">
<h1>New grad job search guides</h1>
<p>{description}</p>
<p class="stats">{stats}</p>
</header>
{panel}
{toolbar}
<nav class="chips" aria-label="Guide sections">
{chips}
</nav>
{sponsor}
<p class="count" data-guides-count aria-live="polite" hidden></p>
<p class="storage-note" data-guides-storage role="status" hidden>Browser storage is blocked, so saved and read marks last only until you leave the page.</p>
<div class="empty" data-guides-empty hidden><p>No guides match these filters.</p><button type="button" class="linkish" data-reset>Clear search and filters</button></div>
{sections}
{footer}
</main>
{margins}
</div>
<script type="module">{boot}</script>
</body>
</html>
"###
    )
}
