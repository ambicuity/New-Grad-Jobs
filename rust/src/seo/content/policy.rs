use super::{ASSETS, Document, POLICIES, escape, field, markdown};
pub(super) fn companion(p: &Document) -> String {
    format!(
        "# {}\n\nEffective: {}\nLast updated: {}\n\n{}\n",
        p.get("title"),
        p.get("effective"),
        p.get("updated"),
        p.body
    )
}
pub(super) fn page(p: &Document, site: &str) -> String {
    let body = markdown::render(&p.body);
    let items = body
        .sections
        .iter()
        .map(|s| {
            format!(
                r##"<li><a href="#{}">{}</a></li>"##,
                markdown::slug(s),
                escape(s)
            )
        })
        .collect::<Vec<_>>();
    let toc = if items.is_empty() {
        String::new()
    } else {
        format!(
            "<nav class=\"toc\" aria-label=\"On this page\"><span class=\"dim\">ON THIS PAGE</span>\n<ul>\n{}\n</ul>\n</nav>",
            items.join("\n")
        )
    };
    let related = POLICIES
        .iter()
        .map(|other| {
            let current = if p.slug == other.slug {
                r#" aria-current="page""#
            } else {
                ""
            };
            format!(
                r#"<li><a href="../{}/"{current}>{}</a></li>"#,
                other.slug,
                escape(other.get("title"))
            )
        })
        .collect::<Vec<_>>();
    let related = if related.len() > 1 {
        format!(
            "<h2>POLICIES</h2>\n<ul class=\"list related\">\n{}\n</ul>",
            related.join("\n")
        )
    } else {
        String::new()
    };
    let slug = p.slug;
    let title = escape(p.get("title"));
    let crumb = escape(&p.get("title").to_lowercase());
    let description = escape(&p.description());
    let canonical = escape(&format!("{site}/{slug}/"));
    let image = escape(&format!("{site}/og-image.png"));
    let effective = p.get("effective");
    let updated = p.get("updated");
    let html = body.html;
    let csp = escape(field(&ASSETS["csp"]));
    let css = field(&ASSETS["css"]);
    let repo = field(&ASSETS["repo"]);
    let legal = field(&ASSETS["legal"]).replace("../../", "../");
    let beacon = field(&ASSETS["beacon"]);
    format!(
        r##"<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="UTF-8">
<meta http-equiv="Content-Security-Policy" content="{csp}">
<meta name="viewport" content="width=device-width, initial-scale=1.0">
<title>{title} · NGJ</title>
<meta name="description" content="{description}">
<link rel="canonical" href="{canonical}">
<link rel="alternate" type="text/markdown" href="index.md">
<link rel="icon" type="image/svg+xml" href="../favicon.svg">
<meta property="og:type" content="website">
<meta property="og:site_name" content="NGJ · New Grad Jobs">
<meta property="og:title" content="{title}">
<meta property="og:description" content="{description}">
<meta property="og:url" content="{canonical}">
<meta property="og:image" content="{image}">
<style>{css}</style>
</head>
<body>
<main>
<nav class="crumb" aria-label="Breadcrumb"><a class="brand" href="../" aria-label="NGJ, New Grad Jobs, home">NGJ</a> › {crumb}</nav>
<article class="desc">
<h1>{title}</h1>
<p class="dim">Effective <time datetime="{effective}">{effective}</time> · Last updated <time datetime="{updated}">{updated}</time> · <a href="index.md">Markdown</a> · <a href="{repo}/commits/main/site/content/legal/{slug}.md" rel="noopener noreferrer">history</a></p>
{toc}
{html}
</article>
{related}
<footer>
<a href="../">← all new grad jobs</a> · <a href="../about/">about</a> · <a href="../guides/">guides</a> · <a href="{repo}">GitHub</a>
{legal}
</footer>
</main>
{beacon}
</body>
</html>
"##
    )
}
