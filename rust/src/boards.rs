//! Native listing adapters. The caller owns transport-level retries, limits and cooldowns.
use serde_json::{Value, json};
use std::{
    sync::atomic::{AtomicUsize, Ordering},
    thread,
    time::Duration,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    Lever,
    Ashby,
    Workable,
    Paylocity,
    Greenhouse,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Failure {
    Timeout,
    Network,
    Http(u16),
    Cooldown,
    Malformed,
    Configuration,
}

pub type Fetch<'a> = dyn Fn(&str, Duration) -> Result<Value, Failure> + Sync + 'a;

pub struct Board<'a> {
    pub source: Source,
    pub company: &'a str,
    pub url: &'a str,
}

impl<'a> Board<'a> {
    pub fn new(source: Source, company: &'a str, url: &'a str) -> Self {
        Self {
            source,
            company,
            url,
        }
    }

    fn token(&self) -> Result<&str, Failure> {
        self.url
            .split('?')
            .next()
            .and_then(|path| path.split_once("/boards/"))
            .and_then(|(_, tail)| tail.strip_suffix("/jobs"))
            .filter(|token| valid_token(token))
            .ok_or(Failure::Configuration)
    }

    /// Parse the same payload for an online fetch or a local replay.
    pub fn parse(&self, data: &Value) -> Result<Vec<Value>, Failure> {
        match self.source {
            Source::Paylocity => crate::paylocity::parse(self.company, data),
            Source::Workable => crate::workable::parse(self.company, data),
            Source::Lever => data
                .as_array()
                .ok_or(Failure::Malformed)?
                .iter()
                .map(|row| lever(self.company, row))
                .collect(),
            Source::Ashby => data["jobs"]
                .as_array()
                .ok_or(Failure::Malformed)?
                .iter()
                .map(|row| crate::ashby::job(self.company, row))
                .collect(),
            Source::Greenhouse => {
                let token = self.token()?;
                data["jobs"]
                    .as_array()
                    .ok_or(Failure::Malformed)?
                    .iter()
                    .map(|row| greenhouse(self.company, token, row))
                    .collect()
            }
        }
    }

    pub(crate) fn list(&self, get: &Fetch<'_>, timeout: Duration) -> Result<Vec<Value>, Failure> {
        if self.source == Source::Workable {
            crate::workable::validate(self.url)?;
        }
        let mut url = if self.source == Source::Paylocity {
            crate::paylocity::board(self.url)?
        } else {
            self.url.to_owned()
        };
        if self.source == Source::Ashby && !url.contains("includeCompensation") {
            url.push(if url.contains('?') { '&' } else { '?' });
            url.push_str("includeCompensation=true");
        }
        if self.source == Source::Greenhouse {
            self.token()?;
            if let Some((path, query)) = self.url.split_once('?') {
                let flags = query
                    .split('&')
                    .filter(|pair| !pair.is_empty() && pair.split('=').next() != Some("content"))
                    .collect::<Vec<_>>()
                    .join("&");
                url = if flags.is_empty() {
                    path.to_owned()
                } else {
                    format!("{path}?{flags}")
                };
            }
        }
        self.parse(&get(&url, timeout)?)
    }
}

fn valid_token(s: &str) -> bool {
    !s.is_empty()
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
}

pub(crate) fn text(value: &Value) -> &str {
    value.as_str().unwrap_or_default()
}

fn lever(company: &str, row: &Value) -> Result<Value, Failure> {
    let categories = &row["categories"];
    if !row.is_object() || !(categories.is_object() || categories.is_null()) {
        return Err(Failure::Malformed);
    }
    let mut places = Vec::new();
    for place in std::iter::once(&categories["location"])
        .chain(categories["allLocations"].as_array().into_iter().flatten())
    {
        let location = text(place).trim();
        if !location.is_empty() && !places.contains(&location) {
            places.push(location);
        }
    }
    let html = text(&row["description"]);
    Ok(json!({
        "company":company, "title":text(&row["text"]), "location":places.join(" | "),
        "url":text(&row["hostedUrl"]), "posted_at":row["createdAt"], "source":"Lever",
        "description":"", "description_html":if html.is_empty() {text(&row["descriptionPlain"])} else {html}
    }))
}

fn greenhouse(company: &str, token: &str, row: &Value) -> Result<Value, Failure> {
    let location = &row["location"];
    if !row.is_object() || !(location.is_object() || location.is_null()) {
        return Err(Failure::Malformed);
    }
    let posted = ["first_published", "created_at", "updated_at"]
        .iter()
        .map(|key| &row[*key])
        .find(|date| !date.is_null() && *date != "")
        .unwrap_or(&Value::Null);
    Ok(json!({
        "company":company,"title":text(&row["title"]),"location":text(&location["name"]),
        "url":text(&row["absolute_url"]),"posted_at":posted,"source":"Greenhouse",
        "description":"","description_html":text(&row["content"]),"_gh_board":token,"_gh_id":row["id"]
    }))
}

// Workers claim the next item as they finish. Restore input order before returning.
pub(crate) fn parallel<T: Sync, R: Send>(
    items: &[T],
    workers: usize,
    task: impl Fn(&T) -> R + Sync,
) -> Vec<R> {
    let next = AtomicUsize::new(0);
    thread::scope(|scope| {
        let pool: Vec<_> = (0..workers.max(1).min(items.len()))
            .map(|_| {
                scope.spawn(|| {
                    let mut done = Vec::new();
                    loop {
                        let i = next.fetch_add(1, Ordering::Relaxed);
                        let Some(item) = items.get(i) else { break };
                        done.push((i, task(item)));
                    }
                    done
                })
            })
            .collect();
        let mut results: Vec<_> = pool
            .into_iter()
            .flat_map(|handle| handle.join().expect("board worker panicked"))
            .collect();
        results.sort_unstable_by_key(|(i, _)| *i);
        results.into_iter().map(|(_, result)| result).collect()
    })
}

/// One result per board, in order. Retry only transport failures in a sequential second pass.
pub fn fetch_boards(
    boards: &[Board<'_>],
    workers: usize,
    timeout: Duration,
    get: &Fetch<'_>,
) -> Vec<Result<Vec<Value>, Failure>> {
    let mut results = parallel(boards, workers, |board| board.list(get, timeout));
    for (board, result) in boards.iter().zip(&mut results) {
        if matches!(result, Err(Failure::Timeout | Failure::Network)) {
            *result = board.list(get, timeout.saturating_mul(2));
        }
    }
    results
}

/// Call after filtering. Detail failures keep the original row intact.
pub fn hydrate(jobs: &[Value], workers: usize, timeout: Duration, get: &Fetch<'_>) -> Vec<Value> {
    parallel(jobs, workers, |job| {
        let mut out = job.clone();
        let token = text(&job["_gh_board"]);
        if valid_token(token)
            && text(&job["description_html"]).is_empty()
            && let Some(id) = job["_gh_id"].as_u64().filter(|id| *id > 0)
            && let Ok(data) = get(
                &format!("https://boards-api.greenhouse.io/v1/boards/{token}/jobs/{id}"),
                timeout,
            )
            && !text(&data["content"]).is_empty()
        {
            out["description_html"] = data["content"].clone();
        }
        out
    })
}

pub(crate) fn valid_guid(id: &str) -> bool {
    id.len() == 36
        && id.bytes().enumerate().all(|(i, c)| {
            if matches!(i, 8 | 13 | 18 | 23) {
                c == b'-'
            } else {
                c.is_ascii_hexdigit()
            }
        })
}
