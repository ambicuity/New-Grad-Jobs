//! Generate a README preview from validated public jobs and configured boards.
const ORDER: &[&str] = &[
    "software_engineering",
    "frontend",
    "backend",
    "mobile",
    "security",
    "data_ml",
    "data_engineering",
    "data_analyst",
    "infrastructure_sre",
    "product_management",
    "project_management",
    "quant_finance",
    "hardware",
    "engineering",
    "design",
    "business_analyst",
    "marketing",
    "sales",
    "accounting_finance",
    "consulting",
    "human_resources",
    "legal",
    "customer_support",
    "supply_chain",
    "healthcare",
    "education",
    "public_sector",
    "arts_entertainment",
    "management",
    "other",
];
const BOARDS: &[(&str, &str)] = &[
    ("greenhouse", "Greenhouse"),
    ("ashby", "Ashby"),
    ("workday", "Workday"),
    ("lever", "Lever"),
    ("smartrecruiters", "SmartRecruiters"),
    ("oracle_hcm", "Oracle HCM"),
    ("rippling", "Rippling"),
    ("ukg", "UKG"),
    ("adp", "ADP"),
    ("workable", "Workable"),
    ("paylocity", "Paylocity"),
    ("successfactors", "SuccessFactors"),
    ("icims", "iCIMS"),
];
use crate::{
    boards::text, enrich::TABLE, filter::parse_date, safety::safe_url, scrape::enabled_selectors,
};
use chrono::{DateTime, Utc};
use regex::{Captures, Regex};
use serde_json::Value;
use std::{cmp::Reverse, collections::HashMap, fmt::Write, sync::LazyLock};

const SITE: &str = "https://jobs.riteshrana.engineer/";
const LIMIT: usize = 10;

fn cell(raw: &str, board: bool) -> String {
    static LINK: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)://|\bwww\.").unwrap());
    let clean = raw.split_whitespace().collect::<Vec<_>>().join(" ");
    if clean.is_empty() {
        return "—".into();
    }
    let specials = if board { r"\`*_[]#~|" } else { r"\`*_[]()" };
    let mut out = String::new();
    for ch in clean.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '|' if !board => out.push('/'),
            c => {
                if specials.contains(c) {
                    out.push('\\')
                }
                out.push(c)
            }
        }
    }
    if board {
        return out;
    }
    LINK.replace_all(&out, |m: &Captures| {
        m[0].replace(':', "\\:").replace('.', "\\.")
    })
    .into_owned()
}

fn apply(url: &str) -> String {
    let url = url.trim();
    if !safe_url(url) {
        return "—".into();
    }
    let mut out = String::from("[Apply](<");
    for c in url.chars() {
        if c.is_whitespace() || r"<>()|\`".contains(c) {
            for byte in c.encode_utf8(&mut [0; 4]).bytes() {
                write!(out, "%{byte:02X}").unwrap()
            }
        } else {
            out.push(c)
        }
    }
    out.push_str(">)");
    out
}

fn posted(value: &Value, now: DateTime<Utc>) -> String {
    let Some(date) = parse_date(value, now) else {
        return "Unknown".into();
    };
    match (now.timestamp_micros() - date.timestamp_micros()).div_euclid(86_400_000_000) {
        0 => "Today".into(),
        1 => "1 day ago".into(),
        d if d < 7 => format!("{d} days ago"),
        _ => date.format("%Y-%m-%d").to_string(),
    }
}

fn number(n: usize) -> String {
    let mut s = n.to_string();
    for i in (1..s.len()).rev().skip(2).step_by(3) {
        s.insert(i, ',')
    }
    s
}

fn listings(
    data: &Value,
    now: DateTime<Utc>,
    counts: &mut HashMap<String, usize>,
) -> Result<String, String> {
    let meta = &data["meta"];
    let jobs = data["jobs"].as_array().ok_or("missing jobs")?;
    if meta["total_jobs"] != jobs.len() || jobs.is_empty() {
        return Err("inconsistent or empty jobs".into());
    }
    counts.insert("total".into(), jobs.len());
    let mut out = format!(
        "> **Live listings** — the {LIMIT} most recently posted roles per category, refreshed about every 30 minutes. Browse and filter all **{}** live roles on the **[live job board]({SITE})**.\n\n",
        number(jobs.len())
    );
    let mut groups = HashMap::<&str, Vec<&Value>>::new();
    let mut totals = HashMap::<&str, usize>::new();
    for job in jobs {
        // Legacy exports count uncategorized jobs under Other, but the table
        // only lists jobs with an explicit category.
        let id = job["category"]["id"].as_str();
        *totals.entry(id.unwrap_or("other")).or_default() += 1;
        if let Some(id) = id.filter(|_| job["is_closed"] != true) {
            groups.entry(id).or_default().push(job);
        }
    }
    let categories = meta["categories"].as_array().ok_or("missing categories")?;
    let mut cats: Vec<_> = categories.iter().collect();
    for cat in TABLE["categories"].as_array().unwrap() {
        if !categories.iter().any(|c| c["id"] == cat["id"]) {
            cats.push(cat)
        }
    }
    cats.sort_by_key(|cat| {
        ORDER
            .iter()
            .position(|id| *id == text(&cat["id"]))
            .unwrap_or(ORDER.len())
    });
    for cat in cats {
        let id = text(&cat["id"]);
        let name = cat["name"].as_str().unwrap_or(id);
        if !id.bytes().all(|b| b.is_ascii_lowercase() || b == b'_')
            || id.is_empty()
            || name.contains(['<', '>', '\n', '\r', '[', ']'])
        {
            return Err("invalid category".into());
        }
        let count = match cat.get("count") {
            Some(v) => v.as_u64().ok_or("invalid count")? as usize,
            None => 0,
        };
        if totals.remove(id).unwrap_or_default() != count {
            return Err(format!("inconsistent job count for {id}"));
        }
        if counts.insert(id.into(), count).is_some() {
            return Err("duplicate category".into());
        }
        write!(
            out,
            "## {name}\n\n[Back to top](#2026-new-grad-positions)\n\n"
        )
        .unwrap();
        let Some(rows) = groups.get_mut(id) else {
            write!(
                out,
                "_No open roles right now — check the [live board]({SITE})._\n\n"
            )
            .unwrap();
            continue;
        };
        rows.sort_by_key(|j| Reverse(text(&j["posted_at"])));
        rows.truncate(LIMIT);
        out.push_str("| Company | Role | Location | Posted | Apply |\n|---------|------|----------|--------|-------|\n");
        for job in &*rows {
            let [company, title, place] =
                ["company", "title", "location"].map(|key| cell(text(&job[key]), false));
            writeln!(
                out,
                "| {company} | {title} | {place} | {} | {} |",
                posted(&job["posted_at"], now),
                apply(text(&job["url"]))
            )
            .unwrap();
        }
        out.push('\n');
        if count > rows.len() {
            write!(
                out,
                "**[View all {} {name} roles on the live board]({SITE})**\n\n",
                number(count)
            )
            .unwrap();
        }
    }
    if !totals.is_empty() {
        return Err("job category missing from metadata".into());
    }
    Ok(out)
}

fn companies(config: &Value, counts: &mut HashMap<String, usize>) -> String {
    let enabled = enabled_selectors(config);
    let mut out = String::new();
    let mut total = 0;
    for &(id, label) in BOARDS {
        let mut names = Vec::new();
        if enabled.contains(&format!("{id}:*")) {
            for row in config["apis"][id]["companies"].as_array().unwrap() {
                let name = text(&row["name"])
                    .split_whitespace()
                    .collect::<Vec<_>>()
                    .join(" ");
                if !name.is_empty() {
                    names.push(name)
                }
            }
        }
        names.sort_by_cached_key(|s| s.to_lowercase());
        let n = names.len();
        total += n;
        counts.insert(format!("boards_{id}"), n);
        let list = if n == 0 {
            "—".into()
        } else {
            names
                .iter()
                .map(|s| cell(s, true))
                .collect::<Vec<_>>()
                .join(", ")
        };
        write!(out, "**{label} ({n})**: {list}\n\n").unwrap();
    }
    counts.insert("boards_total".into(), total);
    out
}

fn block(input: &str, key: &str) -> Result<std::ops::Range<usize>, String> {
    let start = format!("<!-- {key}-LISTINGS:START");
    let end = format!("<!-- {key}-LISTINGS:END -->");
    if input.matches(&start).count() != 1 || input.matches(&end).count() != 1 {
        return Err(format!("expected one {key} block"));
    }
    let a = input.find(&start).unwrap();
    let b = input.find(&end).unwrap();
    let header = input
        .get(a..b)
        .and_then(|s| s.find("-->"))
        .ok_or("invalid listing markers")?;
    Ok(a + header + 3..b)
}

pub fn render(input: &str, data: &Value, config: &Value) -> Result<String, String> {
    let now = data["meta"]["generated_at"]
        .as_str()
        .ok_or("missing generated_at")?
        .parse::<DateTime<Utc>>()
        .map_err(|_| "invalid generated_at")?;
    let mut counts = HashMap::new();
    let jobs = listings(data, now, &mut counts)?;
    let boards = companies(config, &mut counts);
    let mut ranges = [
        (block(input, "CATEGORY")?, jobs),
        (block(input, "COMPANY")?, boards),
    ];
    ranges.sort_by_key(|(r, _)| r.start);
    if ranges[0].0.end > ranges[1].0.start {
        return Err("overlapping README blocks".into());
    }
    let mut out = input.to_owned();
    for (range, body) in ranges.into_iter().rev() {
        out.replace_range(range, &format!("\n\n{body}"))
    }
    let markers = Regex::new(r"<!--\s*COUNT:([a-z_]+)\s*-->[0-9]+<!--\s*/COUNT\s*-->").unwrap();
    let out = markers.replace_all(&out, |m: &Captures| match counts.get(&m[1]) {
        Some(n) => format!("<!-- COUNT:{} -->{n}<!-- /COUNT -->", &m[1]),
        None => m[0].to_owned(),
    });
    let updated = Regex::new(r"\*Last updated:\s*[^*]*?UTC\*").unwrap();
    Ok(updated
        .replace(
            &out,
            now.format("*Last updated: %Y-%m-%d %H:%M:%S UTC*")
                .to_string(),
        )
        .into_owned())
}
