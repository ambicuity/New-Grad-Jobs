use super::{ASSETS, DOCS, Document, ORDERED, STYLE, escape, field, markdown, text};
use serde_json::{Value, json};
use std::{fs, io, path::Path};
mod index;

const MARGINS: &str = r#"
<aside class="guide-margin left" aria-label="Left advertisement"><ins data-ad-client="ca-pub-7749035898311062" data-ad-slot="4961372852"></ins></aside>
<aside class="guide-margin right" aria-label="Right advertisement"><ins data-ad-client="ca-pub-7749035898311062" data-ad-slot="6384291856"></ins></aside>"#;

fn head(
    site: &str,
    title: &str,
    description: &str,
    canonical: &str,
    article: Option<Value>,
) -> String {
    let title = escape(title);
    let canonical = escape(canonical);
    let image = escape(&format!("{site}/og-image.png"));
    let description = escape(description);
    let root = if article.is_some() { "../../" } else { "../" };
    let alternate = if article.is_some() {
        "<link rel=\"alternate\" type=\"text/markdown\" href=\"index.md\">\n"
    } else {
        ""
    };
    let schema = article
        .map(|data| {
            format!(
                "<script type=\"application/ld+json\">{}</script>\n",
                text::script(&data)
            )
        })
        .unwrap_or_default();
    let csp = escape(field(&STYLE["csp"]));
    let css = field(&STYLE["css"]);
    format!(
        r###"<head>
<meta charset="UTF-8">
<meta http-equiv="Content-Security-Policy" content="{csp}">
<meta name="viewport" content="width=device-width, initial-scale=1.0">
<title>{title}</title>
<meta name="description" content="{description}">
<link rel="canonical" href="{canonical}">
{alternate}<link rel="icon" type="image/svg+xml" href="{root}favicon.svg">
<link rel="alternate" type="application/rss+xml" title="New Grad Jobs RSS Feed" href="{root}feed.xml">
<meta property="og:type" content="article">
<meta property="og:site_name" content="NGJ · New Grad Jobs">
<meta property="og:title" content="{title}">
<meta property="og:description" content="{description}">
<meta property="og:url" content="{canonical}">
<meta property="og:image" content="{image}">
<meta name="twitter:card" content="summary_large_image">
<style>{css}</style>
{schema}</head>"###
    )
}
fn footer(root: &str) -> String {
    let repo = field(&ASSETS["repo"]);
    let legal = field(&ASSETS["legal"]).replace("../../", root);
    format!(
        r###"<footer>
<a href="{root}">← all new grad jobs</a> · <a href="{root}guides/">guides</a> · <a href="{root}jobs/">browse</a> · <a href="{root}feed.xml">RSS</a> · <a href="{repo}">GitHub</a>
{legal}
</footer>"###
    )
}

fn article_head(g: &Document, site: &str) -> String {
    let title = g.get("title");
    let description = g.description();
    let canonical = format!("{site}/guides/{}/", g.slug);
    let org = json!({"@type":"Organization","name":"NGJ · New Grad Jobs","url":format!("{site}/")});
    let mut article = json!({"@context":"https://schema.org","@type":"Article","headline":title,
        "description":description,"url":canonical,"inLanguage":"en","author":org,"publisher":org});
    for (key, name) in [
        ("published", "datePublished"),
        ("updated", "dateModified"),
        ("section", "articleSection"),
    ] {
        if !g.get(key).is_empty() {
            article[name] = json!(g.get(key));
        }
    }
    if g.words > 0 {
        article["wordCount"] = json!(g.words);
    }
    head(
        site,
        &format!("{title} · NGJ"),
        &description,
        &canonical,
        Some(article),
    )
}

fn companion(g: &Document) -> String {
    let mut parts = vec![format!("# {}", g.get("title"))];
    if !g.get("description").is_empty() {
        parts.push(format!("> {}", g.get("description")));
    }
    let brief = [g.get("use_when"), g.get("you_get")]
        .into_iter()
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    if !brief.is_empty() {
        parts.push(brief);
    }
    if !g.get("updated").is_empty() {
        parts.push(format!("Updated: {}", g.get("updated")));
    }
    parts.push(markdown::portable(&g.body));
    parts.join("\n\n") + "\n"
}

fn format_label(id: &str) -> &str {
    STYLE["formats"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["id"] == id)
        .map(|f| field(&f["label"]))
        .unwrap_or(id)
}
fn tags(g: &Document) -> String {
    g.formats
        .iter()
        .map(|id| format!(r#"<span class="tag">{}</span>"#, escape(format_label(id))))
        .collect::<Vec<_>>()
        .join(" ")
}
fn minutes(g: &Document) -> usize {
    ((g.words + 115) / 230).max(1)
}
fn known(section: &str) -> bool {
    STYLE["sections"]
        .as_array()
        .unwrap()
        .iter()
        .any(|s| s == section)
}
fn brief(g: &Document) -> String {
    let line = |s: &str, lead: &str| match s.strip_prefix(lead) {
        Some(rest) => format!("<p><strong>{lead}</strong>{}</p>", escape(rest)),
        None if s.is_empty() => String::new(),
        _ => format!("<p>{}</p>", escape(s)),
    };
    let when = line(g.get("use_when"), "Read this when");
    let get = line(g.get("you_get"), "You get");
    if when.is_empty() && get.is_empty() {
        return String::new();
    }
    format!(
        r#"<aside class="brief" aria-label="30-second brief">
<p class="brief-h">30-SECOND BRIEF</p>
{when}
{get}
</aside>"#
    )
}

fn contents(sections: &[String]) -> (String, String) {
    let links = sections
        .iter()
        .filter_map(|s| {
            let id = markdown::slug(s);
            (!id.is_empty()).then(|| format!(r##"<li><a href="#{id}">{}</a></li>"##, escape(s)))
        })
        .collect::<Vec<_>>();
    if links.len() < 3 {
        return (String::new(), String::new());
    }
    let toc = format!("<ol>\n{}\n</ol>", links.join("\n"));
    (
        format!(
            "<details class=\"toc toc-inline\">\n<summary>ON THIS PAGE</summary>\n<nav aria-label=\"On this page\">\n{toc}\n</nav>\n</details>"
        ),
        format!(
            "<nav class=\"toc toc-side\" aria-label=\"On this page\">\n<p class=\"toc-h\">ON THIS PAGE</p>\n{toc}\n</nav>"
        ),
    )
}
fn pager(i: usize) -> String {
    if ORDERED.len() < 2 {
        return String::new();
    }
    let link = |g: &&Document, rel: &str, dir: &str| {
        format!(
            r#"<a rel="{rel}" href="../../guides/{}/"><span class="dir">{dir}</span>{}</a>"#,
            g.slug,
            escape(g.get("title"))
        )
    };
    let prev = i
        .checked_sub(1)
        .map(|n| link(&ORDERED[n], "prev", "← PREVIOUS"))
        .unwrap_or_default();
    let next = ORDERED
        .get(i + 1)
        .map(|g| link(g, "next", "NEXT →"))
        .unwrap_or_default();
    format!("<nav class=\"pager\" aria-label=\"Previous and next guide\">\n{prev}\n{next}\n</nav>")
}
fn related(g: &Document) -> String {
    let section = g.get("section");
    let mut others = ORDERED
        .iter()
        .copied()
        .filter(|d| d.slug != g.slug && !section.is_empty() && d.get("section") == section)
        .collect::<Vec<_>>();
    let label = if others.is_empty() {
        others.extend(DOCS.iter().filter(|d| d.slug != g.slug));
        "MORE GUIDES".into()
    } else {
        format!("MORE IN {}", escape(&section.to_uppercase()))
    };
    if others.is_empty() {
        return String::new();
    }
    let links = others
        .iter()
        .map(|d| {
            format!(
                r#"<li><a href="../../guides/{}/">{}</a></li>"#,
                d.slug,
                escape(d.get("title"))
            )
        })
        .collect::<Vec<_>>()
        .join("\n");
    format!("<h2>{label}</h2>\n<div class=\"list\"><ul>\n{links}\n</ul></div>")
}
fn page(g: &Document, site: &str, i: usize) -> String {
    let head = article_head(g, site);
    let section = g.get("section");
    let slug = g.slug;
    let title = escape(g.get("title"));
    let crumb = if known(section) {
        format!(
            r#" › <a href="../../guides/#sec-{}">{}</a>"#,
            markdown::slug(section),
            escape(section)
        )
    } else {
        String::new()
    };
    let kicker = if section.is_empty() {
        String::new()
    } else {
        format!(
            "<p class=\"kicker\">{}</p>\n",
            escape(&section.to_uppercase())
        )
    };
    let lede = if g.get("description").is_empty() {
        String::new()
    } else {
        format!("<p class=\"lede\">{}</p>\n", escape(g.get("description")))
    };
    let updated = match g.get("updated") {
        "" => String::new(),
        date => format!(r#" <span>· Updated <time datetime="{date}">{date}</time></span>"#),
    };
    let tags = tags(g);
    let minutes = minutes(g);
    let top = field(&STYLE["top"]);
    let side = field(&STYLE["side"]);
    let brief = brief(g);
    let body = markdown::render(&g.body);
    let (inline, sidebar) = contents(&body.sections);
    let html = body.html;
    let notice = if section == "International students" {
        field(&STYLE["disclaimer"])
    } else {
        ""
    };
    let pager = pager(i);
    let more = related(g);
    let footer = footer("../../");
    let margins = MARGINS;
    let boot = field(&STYLE["boot"]);
    format!(
        r###"<!DOCTYPE html>
<html lang="en" data-ngj-guides="page">
{head}
<body>
<div class="guide-shell">
<main class="wide guide">
<nav class="crumb" aria-label="Breadcrumb"><a class="brand" href="../../" aria-label="NGJ, New Grad Jobs, home">NGJ</a> › <a href="../../guides/">guides</a>{crumb} › <span aria-current="page">{title}</span></nav>
<div class="layout">
<article class="desc">
<header>
{kicker}<h1>{title}</h1>
{lede}<p class="meta">{tags} <span>{minutes} min read</span>{updated}</p>
<div class="tools" data-guide-tools data-guide="{slug}" hidden>
<button type="button" data-read aria-pressed="false"><span class="glyph" aria-hidden="true">○</span> Mark as read</button>
<button type="button" data-save aria-pressed="false"><span class="glyph" aria-hidden="true">☆</span> Save</button>
</div>
<p class="storage-note" data-guides-storage role="status" hidden>Browser storage is blocked, so this mark lasts only until you leave the page.</p>
</header>
{top}
{brief}
{inline}
<div class="prose">
{html}
</div>
{notice}
</article>
<div class="side">
{sidebar}
{side}
</div>
</div>
{pager}
<div class="actions">
<a class="btn primary" href="../../?">OPEN THE JOB BOARD</a>
<a class="btn ghost" href="../../jobs/">BROWSE BY ROLE, COMPANY, CITY</a>
</div>
{more}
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

pub(super) fn write(output: &Path, site: &str) -> io::Result<()> {
    if DOCS.is_empty() {
        return Ok(());
    }
    let root = output.join("guides");
    fs::create_dir(&root)?;
    fs::write(root.join("index.html"), index::render(site))?;
    fs::write(
        root.join("guides.js"),
        include_str!("../../../../site/src/lib/guides-client.js"),
    )?;
    fs::write(
        root.join("saved.js"),
        include_str!("../../../../site/src/lib/saved.js"),
    )?;
    for (i, g) in ORDERED.iter().enumerate() {
        let dir = root.join(g.slug);
        fs::create_dir(&dir)?;
        fs::write(dir.join("index.html"), page(g, site, i))?;
        fs::write(dir.join("index.md"), companion(g))?;
    }
    Ok(())
}
