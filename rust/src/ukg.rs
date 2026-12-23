//! UKG Pro Recruiting public board search.
use crate::{
    boards::{Failure, text, valid_guid},
    http::Transport,
    paging::{self, Listing, PAGE},
};
use regex::Regex;
use serde_json::{Value, json};
use std::{sync::LazyLock, time::Duration};

static BOARD: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^https://(?:recruiting[0-9]*\.ultipro\.com|[a-z0-9-]+\.rec\.pro\.ukg\.net)/[A-Za-z0-9]+/JobBoard/([a-fA-F0-9-]+)$").unwrap()
});

pub fn validate(board: &str) -> Result<(), Failure> {
    if BOARD.captures(board).is_some_and(|c| valid_guid(&c[1])) {
        Ok(())
    } else {
        Err(Failure::Configuration)
    }
}

fn place(loc: &Value) -> String {
    let name = text(&loc["LocalizedName"]);
    if !name.is_empty() {
        return name.trim().to_owned();
    }
    let address = &loc["Address"];
    let country = &address["Country"];
    let nation = country["Name"]
        .as_str()
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| text(&country["Code"]));
    [
        text(&address["City"]),
        text(&address["State"]["Code"]),
        nation,
    ]
    .into_iter()
    .filter(|s| !s.is_empty())
    .collect::<Vec<_>>()
    .join(", ")
}

pub fn search(
    company: &str,
    raw: &str,
    limit: usize,
    timeout: Duration,
    http: &dyn Transport,
) -> Listing {
    let board = raw.trim().trim_end_matches('/');
    if let Err(error) = validate(board) {
        return Listing {
            errors: vec![error],
            ..Listing::default()
        };
    }
    let mut out = Listing::default();
    for skip in (0..limit).step_by(PAGE) {
        let body = json!({"opportunitySearch":{"Top":PAGE,"Skip":skip,"QueryString":"","OrderBy":[{"Value":"postedDateDesc","PropertyName":"PostedDate","Ascending":false}],"Filters":[]},"matchCriteria":{}});
        let data = match http.ukg(board, &body, timeout) {
            Ok(v) => v,
            Err(error @ (Failure::Timeout | Failure::Network)) => {
                return Listing {
                    errors: vec![error],
                    ..Listing::default()
                };
            }
            Err(error) => {
                out.errors.push(error);
                break;
            }
        };
        let Some(rows) = data["opportunities"].as_array() else {
            out.errors.push(Failure::Malformed);
            break;
        };
        let total = data["totalCount"].as_u64().unwrap_or_default() as usize;
        out.raw_count += rows.len();
        let before = out.jobs.len();
        for row in rows {
            let Some(id) = paging::id(&row["Id"]) else {
                continue;
            };
            let location = row["Locations"]
                .as_array()
                .into_iter()
                .flatten()
                .map(place)
                .filter(|s| !s.is_empty())
                .collect::<Vec<_>>()
                .join("; ");
            out.jobs.push(json!({"company":company,"title":text(&row["Title"]).trim(),"location":location,"url":format!("{board}/OpportunityDetail?opportunityId={id}"),"source":"UKG","posted_at":text(&row["PostedDate"]),"description":"","description_html":text(&row["BriefDescription"])}));
            if out.jobs.len() == limit {
                break;
            }
        }
        if out.jobs.len() == limit
            || before == out.jobs.len()
            || rows.len() < PAGE
            || (total > 0 && total <= skip + PAGE)
        {
            break;
        }
    }
    out
}
