//! Per-run HTTP policy for the native board adapters.
use crate::boards::Failure;
use reqwest::{blocking::Client, header::RETRY_AFTER, redirect::Policy};
use serde_json::Value;
use std::{
    collections::HashMap,
    sync::{Condvar, Mutex},
    time::{Duration, SystemTime},
};
use url::Url;

/// Shared by board scheduling and the request gates, including detail requests.
pub(crate) fn provider_limit(source: &str) -> usize {
    match source {
        "greenhouse" => 25,
        "lever" => 15,
        "ashby" => 10,
        "graphql" => 8,
        "rippling" | "icims" | "successfactors" | "ukg" => 6,
        "adp" | "workable" | "oracle_hcm" | "smartrecruiters" | "jobspy" => 4,
        "google" | "paylocity" => 1,
        _ => 1,
    }
}

const BOARD_THRESHOLD: usize = 5;
const PROVIDER_THRESHOLD: usize = 25;
const RETRY_LIMIT: usize = 3;
const MAX_WAIT: Duration = Duration::from_secs(30);

#[derive(Default)]
struct State {
    active: usize,
    denied: usize,
    boards: HashMap<String, usize>,
}

#[derive(Default)]
struct Gate {
    state: Mutex<State>,
    available: Condvar,
}
struct Permit<'a>(&'a Gate);
impl Drop for Permit<'_> {
    fn drop(&mut self) {
        self.0.state.lock().unwrap().active -= 1;
        self.0.available.notify_one();
    }
}
impl Gate {
    fn enter(&self, board: &str, limit: usize) -> Result<Permit<'_>, Failure> {
        let mut state = self.state.lock().unwrap();
        loop {
            if state.denied >= PROVIDER_THRESHOLD
                || state.boards.get(board).copied().unwrap_or(0) >= BOARD_THRESHOLD
            {
                return Err(Failure::Cooldown);
            }
            if state.active < limit {
                state.active += 1;
                return Ok(Permit(self));
            }
            state = self.available.wait(state).unwrap();
        }
    }
    fn forbidden(&self, board: &str) {
        let mut state = self.state.lock().unwrap();
        state.denied += 1;
        *state.boards.entry(board.to_owned()).or_default() += 1;
    }
}

pub struct Http {
    client: Client,
    greenhouse: Gate,
    lever: Gate,
    ashby: Gate,
    workable: Gate,
    rippling: Gate,
    paylocity: Gate,
    careers: HashMap<String, String>,
    portal_tenants: std::collections::HashSet<String>,
    icims: Gate,
    sap: Gate,
    ukg: Gate,
    graphql: Gate,
    queries: HashMap<String, String>,
    indeed: Gate,
    google: Gate,
    adp: Gate,
    oracle: Gate,
    smart: Gate,
    workday: Arc<Gate>,
}

fn retry_after(header: &str, now: SystemTime) -> Option<Duration> {
    let duration = header
        .trim()
        .parse()
        .ok()
        .map(Duration::from_secs)
        .or_else(|| {
            httpdate::parse_http_date(header)
                .ok()?
                .duration_since(now)
                .ok()
        })?;
    Some(duration.min(MAX_WAIT))
}

fn retry_delay(error: Failure, attempt: usize, wait: Option<Duration>) -> Option<Duration> {
    if attempt >= RETRY_LIMIT
        || !matches!(
            error,
            Failure::Timeout | Failure::Network | Failure::Http(429 | 500 | 502 | 503 | 504)
        )
    {
        return None;
    }
    Some(
        wait.filter(|d| !d.is_zero())
            .unwrap_or(Duration::from_secs([0, 1, 2][attempt])),
    )
}

fn transport_error(e: reqwest::Error) -> Failure {
    if e.is_timeout() {
        Failure::Timeout
    } else if e.is_decode() {
        Failure::Malformed
    } else {
        Failure::Network
    }
}

impl Http {
    pub fn new() -> Result<Self, reqwest::Error> {
        let client = Client::builder()
            .user_agent("NewGradJobs-Aggregator/3.0")
            .redirect(Policy::none())
            .build()?;
        Ok(Self {
            client,
            greenhouse: Gate::default(),
            lever: Gate::default(),
            ashby: Gate::default(),
            workable: Gate::default(),
            rippling: Gate::default(),
            paylocity: Gate::default(),
            careers: HashMap::new(),
            portal_tenants: Default::default(),
            icims: Gate::default(),
            sap: Gate::default(),
            ukg: Gate::default(),
            graphql: Gate::default(),
            queries: HashMap::new(),
            indeed: Gate::default(),
            google: Gate::default(),
            adp: Gate::default(),
            oracle: Gate::default(),
            smart: Gate::default(),
            workday: Arc::default(),
        })
    }
    /// Custom domains are limited to the two company-hosted providers in this run's config.
    pub fn for_config(config: &Value) -> Result<Self, reqwest::Error> {
        let mut client = Self::new()?;
        for provider in ["icims", "successfactors"] {
            for entry in config["apis"][provider]["companies"]
                .as_array()
                .into_iter()
                .flatten()
            {
                let Some(root) = entry["url"].as_str().and_then(crate::careers::root) else {
                    continue;
                };
                let host = root.trim_start_matches("https://");
                if let Some(label) = host.strip_suffix(".icims.com") {
                    if !label.contains("internal")
                        && let Some((_, tenant)) = label.split_once('-')
                    {
                        client.portal_tenants.insert(tenant.to_owned());
                    }
                } else {
                    client.careers.insert(host.to_owned(), provider.to_owned());
                }
            }
        }
        let gql = &config["apis"]["graphql"];
        if gql["enabled"] == true {
            for entry in gql["sources"].as_array().into_iter().flatten() {
                let (Some(url), Some(query)) =
                    (entry["endpoint"].as_str(), entry["query"].as_str())
                else {
                    continue;
                };
                if crate::safety::safe_url(url) && url.starts_with("https://") {
                    client
                        .queries
                        .insert(url.to_owned(), query.trim().to_owned());
                }
            }
        }
        Ok(client)
    }
    pub fn get(&self, raw: &str, timeout: Duration) -> Result<Value, Failure> {
        let url = Url::parse(raw).map_err(|_| Failure::Configuration)?;
        if url.scheme() != "https"
            || url.port().is_some()
            || !url.username().is_empty()
            || url.password().is_some()
        {
            return Err(Failure::Configuration);
        }
        let host = url.host_str().ok_or(Failure::Configuration)?;
        let provider = self.careers.get(host).map(String::as_str);
        let portal = host.strip_suffix(".icims.com").is_some_and(|label| {
            !label.contains("internal")
                && !label.contains('.')
                && label
                    .split_once('-')
                    .is_some_and(|(_, tenant)| self.portal_tenants.contains(tenant))
        });
        let html = host == "www.google.com"
            || portal
            || provider == Some("successfactors")
            || host == "recruiting.paylocity.com";
        let (gate, prefix, source) = match url.host_str() {
            Some("boards-api.greenhouse.io") => (&self.greenhouse, "/v1/boards/", "greenhouse"),
            Some("recruiting.paylocity.com") => {
                (&self.paylocity, "/Recruiting/Jobs/All/", "paylocity")
            }
            Some("workforcenow.adp.com") if url.path() == crate::adp::API => {
                (&self.adp, "/", "adp")
            }
            Some("www.google.com")
                if raw.starts_with(crate::google::RESULTS)
                    && url.path() == "/about/careers/applications/jobs/results/" =>
            {
                (&self.google, "/", "google")
            }
            Some("api.lever.co") => (&self.lever, "/v0/postings/", "lever"),
            Some("api.ashbyhq.com") => (&self.ashby, "/posting-api/job-board/", "ashby"),
            Some("apply.workable.com") => (&self.workable, "/api/v1/widget/accounts/", "workable"),
            Some("ats.rippling.com") => (&self.rippling, "/api/v2/board/", "rippling"),
            Some(host)
                if host.ends_with(".oraclecloud.com") && url.path() == crate::oracle::ENDPOINT =>
            {
                (&self.oracle, "/", "oracle_hcm")
            }
            Some("api.smartrecruiters.com") => (&self.smart, "/v1/companies/", "smartrecruiters"),
            Some(_) if portal => (&self.icims, "/jobs/", "icims"),
            Some(_) if provider == Some("icims") && url.path() == "/api/jobs" => {
                (&self.icims, "/", "icims")
            }
            Some(_) if provider == Some("successfactors") => (&self.sap, "/", "successfactors"),
            _ => return Err(Failure::Configuration),
        };
        let board = url
            .path()
            .strip_prefix(prefix)
            .and_then(|s| s.split('/').next())
            .filter(|s| !s.is_empty())
            .ok_or(Failure::Configuration)?;
        let board = if portal || provider.is_some() {
            host
        } else if url.path() == crate::adp::API {
            url.query()
                .and_then(|q| q.split('&').next())
                .and_then(|s| s.strip_prefix("cid="))
                .filter(|s| crate::boards::valid_guid(s))
                .ok_or(Failure::Configuration)?
        } else if url.path() == crate::oracle::ENDPOINT {
            url.host_str().ok_or(Failure::Configuration)?
        } else {
            board
        };
        for attempt in 0.. {
            let permit = gate.enter(board, provider_limit(source))?;
            let mut wait = None;
            let result = match self.client.get(url.clone()).timeout(timeout).send() {
                Ok(response) if response.status().is_success() => {
                    if html {
                        response.text().map(Value::String).map_err(transport_error)
                    } else {
                        response.json().map_err(transport_error)
                    }
                }
                Ok(response) => {
                    let status = response.status().as_u16();
                    if status == 403 {
                        gate.forbidden(board);
                    }
                    wait = response
                        .headers()
                        .get(RETRY_AFTER)
                        .and_then(|h| h.to_str().ok())
                        .and_then(|s| retry_after(s, SystemTime::now()));
                    Err(Failure::Http(status))
                }
                Err(error) => Err(transport_error(error)),
            };
            drop(permit);
            let error = match result {
                Ok(data) => return Ok(data),
                Err(error) => error,
            };
            if host == "www.google.com" && error == Failure::Http(429) {
                return Err(error);
            }
            let Some(delay) = retry_delay(error, attempt, wait) else {
                return Err(error);
            };
            std::thread::sleep(delay);
        }
        unreachable!()
    }
}
use crate::workday::{Session, Site, valid_path};
use reqwest::header::{ACCEPT, HeaderValue};
use std::sync::Arc;

pub trait Transport: Sync {
    fn get(&self, url: &str, timeout: Duration) -> Result<Value, Failure>;
    fn indeed(&self, _country: &str, _query: &str) -> Result<Value, Failure> {
        Err(Failure::Configuration)
    }
    fn graphql(
        &self,
        _endpoint: &str,
        _body: &Value,
        _timeout: Duration,
    ) -> Result<Value, Failure> {
        Err(Failure::Configuration)
    }
    fn ukg(&self, _board: &str, _body: &Value, _timeout: Duration) -> Result<Value, Failure> {
        Err(Failure::Configuration)
    }
    fn workday(&self, _site: &Site, _timeout: Duration) -> Result<Box<dyn Session>, Failure> {
        Err(Failure::Configuration)
    }
}
impl<F> Transport for F
where
    F: Fn(&str, Duration) -> Result<Value, Failure> + Sync,
{
    fn get(&self, url: &str, timeout: Duration) -> Result<Value, Failure> {
        self(url, timeout)
    }
}

struct WorkdaySession {
    client: Client,
    token: Option<HeaderValue>,
    api: String,
    host: String,
    gate: Arc<Gate>,
}

impl Transport for Http {
    fn get(&self, url: &str, timeout: Duration) -> Result<Value, Failure> {
        Http::get(self, url, timeout)
    }
    fn indeed(&self, country: &str, query: &str) -> Result<Value, Failure> {
        let key = std::env::var("INDEED_API_KEY").map_err(|_| Failure::Configuration)?;
        let mut header = HeaderValue::from_str(&key).map_err(|_| Failure::Configuration)?;
        header.set_sensitive(true);
        let _permit = self.indeed.enter(country, provider_limit("jobspy"))?;
        let response = self
            .client
            .post(crate::indeed::API)
            .timeout(Duration::from_secs(10))
            .header("indeed-api-key", header)
            .header("indeed-co", country)
            .json(&serde_json::json!({"query":query}))
            .send()
            .map_err(transport_error)?;
        if response.status().as_u16() == 403 {
            self.indeed.forbidden(country);
        }
        if !response.status().is_success() {
            return Err(Failure::Http(response.status().as_u16()));
        }
        response.json().map_err(transport_error)
    }
    fn graphql(&self, endpoint: &str, body: &Value, timeout: Duration) -> Result<Value, Failure> {
        let query = self.queries.get(endpoint).ok_or(Failure::Configuration)?;
        if body["query"] != query.as_str() {
            return Err(Failure::Configuration);
        }
        let _permit = self.graphql.enter(endpoint, provider_limit("graphql"))?;
        let response = self
            .client
            .post(endpoint)
            .timeout(timeout)
            .json(body)
            .send()
            .map_err(transport_error)?;
        if response.status().as_u16() == 403 {
            self.graphql.forbidden(endpoint);
        }
        if !response.status().is_success() {
            return Err(Failure::Http(response.status().as_u16()));
        }
        response.json().map_err(transport_error)
    }
    fn ukg(&self, board: &str, body: &Value, timeout: Duration) -> Result<Value, Failure> {
        crate::ukg::validate(board)?;
        let url = format!("{board}/JobBoardView/LoadSearchResults");
        for attempt in 0..3 {
            let permit = self.ukg.enter(board, provider_limit("ukg"))?;
            let response = self
                .client
                .post(&url)
                .timeout(timeout)
                .json(body)
                .send()
                .map_err(transport_error)?;
            if response.status().is_success() {
                return response.json().map_err(transport_error);
            }
            let status = response.status().as_u16();
            if status == 403 {
                self.ukg.forbidden(board);
            }
            if attempt == 2 || !matches!(status, 429 | 500 | 502 | 503 | 504) {
                return Err(Failure::Http(status));
            }
            drop(response);
            drop(permit);
            std::thread::sleep(Duration::from_secs(attempt + 1));
        }
        unreachable!()
    }
    fn workday(&self, site: &Site, timeout: Duration) -> Result<Box<dyn Session>, Failure> {
        let _permit = self.workday.enter(&site.host, 24)?;
        let host = site.host.clone();
        let client = Client::builder()
            .cookie_store(true)
            .timeout(timeout)
            .user_agent("NewGradJobs-Aggregator/3.0")
            .redirect(Policy::custom(move |attempt| {
                let url = attempt.url();
                if attempt.previous().len() < 4
                    && url.scheme() == "https"
                    && url.host_str() == Some(&host)
                    && url.port().is_none()
                    && url.username().is_empty()
                    && url.password().is_none()
                {
                    attempt.follow()
                } else {
                    attempt.stop()
                }
            }))
            .build()
            .map_err(transport_error)?;
        let token = client
            .get(&site.base)
            .header(ACCEPT, "text/html,application/xhtml+xml")
            .send()
            .ok()
            .and_then(|response| {
                response
                    .headers()
                    .get("X-Calypso-CSRF-Token")
                    .cloned()
                    .or_else(|| {
                        response
                            .cookies()
                            .find(|c| c.name() == "CALYPSO_CSRF_TOKEN")
                            .and_then(|c| HeaderValue::from_str(c.value()).ok())
                    })
            });
        Ok(Box::new(WorkdaySession {
            client,
            token,
            api: site.api().to_owned(),
            host: site.host.clone(),
            gate: self.workday.clone(),
        }))
    }
}

impl WorkdaySession {
    fn send(&self, request: reqwest::blocking::RequestBuilder) -> Result<Value, Failure> {
        let _permit = self.gate.enter(&self.host, 24)?;
        let response = request
            .header(ACCEPT, "application/json")
            .send()
            .map_err(transport_error)?;
        let status = response.status();
        if status.as_u16() == 403 {
            self.gate.forbidden(&self.host);
        }
        if !status.is_success() {
            return Err(Failure::Http(status.as_u16()));
        }
        response.json().map_err(transport_error)
    }
}
impl Session for WorkdaySession {
    fn search(&self, payload: &Value) -> Result<Value, Failure> {
        let post = || {
            let mut req = self.client.post(&self.api).json(payload);
            if let Some(token) = &self.token {
                req = req.header("X-Calypso-CSRF-Token", token);
            }
            self.send(req)
        };
        match post() {
            Err(Failure::Http(500 | 502 | 503 | 504)) => {
                std::thread::sleep(Duration::from_millis(500));
                post()
            }
            other => other,
        }
    }
    fn detail(&self, path: &str) -> Result<Value, Failure> {
        if !valid_path(path) {
            return Err(Failure::Configuration);
        }
        let base = self
            .api
            .strip_suffix("/jobs")
            .ok_or(Failure::Configuration)?;
        self.send(self.client.get(format!("{base}{path}")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn retry_and_cooldown_are_bounded() {
        assert_eq!(retry_after("999", SystemTime::UNIX_EPOCH), Some(MAX_WAIT));
        assert_eq!(
            retry_after("Thu, 01 Jan 1970 00:00:04 GMT", SystemTime::UNIX_EPOCH),
            Some(Duration::from_secs(4))
        );
        assert_eq!(
            retry_delay(Failure::Http(429), 2, None),
            Some(Duration::from_secs(2))
        );
        assert_eq!(retry_delay(Failure::Http(503), 3, None), None);
        assert_eq!(retry_delay(Failure::Http(403), 0, None), None);
        let gate = Gate::default();
        for _ in 0..BOARD_THRESHOLD {
            gate.forbidden("one");
        }
        assert!(matches!(gate.enter("one", 1), Err(Failure::Cooldown)));
        drop(gate.enter("two", 1).unwrap());
        for n in BOARD_THRESHOLD..PROVIDER_THRESHOLD {
            gate.forbidden(&n.to_string());
        }
        assert!(matches!(gate.enter("two", 1), Err(Failure::Cooldown)));
    }
}
