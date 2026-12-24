//! Compare public job responses in memory. Only --capture uses the live HTTP client.
use ngj_core::{
    boards::{Board, Failure, Source},
    http::{Http, Transport},
    scrape::{collect, enabled_selectors},
    workday::{Session, Site},
};
use serde_json::{Value, json};
use std::{
    env, io,
    sync::{Arc, Mutex},
    time::Duration,
};

#[derive(serde::Deserialize, serde::Serialize)]
struct Call {
    url: String,
    body: Value,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    status: Option<u16>,
    value: Value,
}

#[derive(serde::Deserialize, serde::Serialize)]
struct Recording {
    config: Value,
    selector: String,
    calls: Vec<Call>,
}

#[test]
fn live_comparison_selects_one_public_board_and_never_forwards_unrelated_settings() {
    let config = serde_json::json!({"apis":{
        "jobspy":{"enabled":true,"search_terms":["engineer"]},
        "graphql":{"enabled":true,"sources":[{}]},
        "google":{"search_terms":["engineer"]},
        "lever":{"companies":[{"name":"A"},{"name":"B"}]},
        "ashby":{"enabled":false,"companies":[{"name":"A"}]}
    }, "filtering":{"worldwide":true}});
    let board = public_config(&config, "lever:A").unwrap();
    assert_eq!(
        board["apis"],
        serde_json::json!({"lever":{"companies":[{"name":"A"}]}})
    );
    assert_eq!(board["filtering"], config["filtering"]);
    assert!(public_config(&config, "google:*").is_ok());
    for key in [
        "lever:*",
        "lever:X",
        "google:A",
        "ashby:A",
        "jobspy:Canada",
        "graphql:A",
    ] {
        assert!(public_config(&config, key).is_err(), "{key}");
    }
}

fn public_config(config: &Value, selector: &str) -> Result<Value, &'static str> {
    let (source, name) = selector.split_once(':').ok_or("use provider:company")?;
    if matches!(source, "jobspy" | "graphql")
        || !enabled_selectors(config).contains(&format!("{source}:*"))
    {
        return Err("expected an enabled public board or Google Careers");
    }
    let mut provider = config["apis"][source].clone();
    if source == "google" {
        if name != "*" {
            return Err("use google:*");
        }
    } else {
        let boards = provider["companies"]
            .as_array_mut()
            .ok_or("missing boards")?;
        boards.retain(|b| b["name"] == name);
        if boards.len() != 1 || name == "*" {
            return Err("select one configured employer by name");
        }
    }
    Ok(json!({"apis":{(source):provider}, "filtering":config["filtering"]}))
}

#[derive(Clone, Default)]
struct Calls(Arc<Mutex<Vec<Call>>>);

impl Calls {
    // The only inputs recorded are public result URLs, search bodies and responses.
    // Cookie handling and session bootstrap stay inside the real HTTP client.
    fn exchange(
        &self,
        url: &str,
        body: &Value,
        live: Option<Result<Value, Failure>>,
    ) -> Result<Value, Failure> {
        let mut calls = self.0.lock().unwrap();
        if let Some(result) = live {
            // A posting can close between the list and detail requests. Both adapters
            // need that response to drop it without treating the board as incomplete.
            let status = match &result {
                Ok(_) => None,
                Err(Failure::Http(status @ (404 | 410))) => Some(*status),
                Err(_) => return result,
            };
            calls.push(Call {
                url: url.to_owned(),
                body: body.clone(),
                status,
                value: result.as_ref().ok().cloned().unwrap_or(Value::Null),
            });
            return result;
        }
        let index = calls
            .iter()
            .position(|c| c.url == url && c.body == *body)
            .ok_or(Failure::Configuration)?;
        let call = calls.remove(index);
        match call.status {
            None | Some(200) => Ok(call.value),
            Some(status @ (404 | 410)) => Err(Failure::Http(status)),
            Some(_) => Err(Failure::Configuration),
        }
    }
}

struct Client {
    network: Option<Http>,
    calls: Calls,
}

impl Transport for Client {
    fn get(&self, url: &str, timeout: Duration) -> Result<Value, Failure> {
        self.calls.exchange(
            url,
            &Value::Null,
            self.network.as_ref().map(|h| h.get(url, timeout)),
        )
    }
    fn ukg(&self, board: &str, body: &Value, timeout: Duration) -> Result<Value, Failure> {
        self.calls.exchange(
            &format!("{board}/JobBoardView/LoadSearchResults"),
            body,
            self.network.as_ref().map(|h| h.ukg(board, body, timeout)),
        )
    }
    fn workday(&self, site: &Site, timeout: Duration) -> Result<Box<dyn Session>, Failure> {
        Ok(Box::new(Workday {
            session: self
                .network
                .as_ref()
                .map(|h| h.workday(site, timeout))
                .transpose()?,
            api: site.api().to_owned(),
            calls: self.calls.clone(),
        }))
    }
}

struct Workday {
    session: Option<Box<dyn Session>>,
    api: String,
    calls: Calls,
}
impl Session for Workday {
    fn search(&self, body: &Value) -> Result<Value, Failure> {
        self.calls.exchange(
            &self.api,
            body,
            self.session.as_ref().map(|s| s.search(body)),
        )
    }
    fn detail(&self, path: &str) -> Result<Value, Failure> {
        let base = self
            .api
            .strip_suffix("/jobs")
            .ok_or(Failure::Configuration)?;
        self.calls.exchange(
            &format!("{base}{path}"),
            &Value::Null,
            self.session.as_ref().map(|s| s.detail(path)),
        )
    }
}

fn capture(selector: &str) -> Result<(), Box<dyn std::error::Error>> {
    let raw = yaml_serde::from_reader(std::fs::File::open("config.yml")?)?;
    let config = public_config(&raw, selector)?;
    let client = Client {
        network: Some(Http::for_config(&config)?),
        calls: Calls::default(),
    };
    let result = collect(&config, &[selector], &client)?;
    if let Some(error) = result["errors"].as_array().and_then(|e| e.first()) {
        return Err(format!(
            "{selector}: provider failure (kind {}, status {})",
            error["kind"], error["status"]
        )
        .into());
    }
    if result["raw_count"] == 0 {
        return Err(format!("{selector}: empty response").into());
    }
    let calls = std::mem::take(&mut *client.calls.0.lock().unwrap());
    let data = Recording {
        config,
        selector: selector.to_owned(),
        calls,
    };
    use std::io::Write;
    let mut out = io::BufWriter::new(io::stdout().lock());
    serde_json::to_writer(&mut out, &data)?;
    out.flush()?;
    Ok(())
}

fn replay() -> Result<(), Box<dyn std::error::Error>> {
    let recording: Recording = serde_json::from_reader(io::stdin().lock())?;
    let http = Client {
        network: None,
        calls: Calls(Arc::new(Mutex::new(recording.calls))),
    };
    let result = collect(&recording.config, &[&recording.selector], &http)?;
    let remaining = http.calls.0.lock().unwrap().len();
    if remaining > 0 || !result["errors"].as_array().unwrap().is_empty() {
        return Err(format!(
            "{}: {remaining} unused responses, {} errors",
            recording.selector,
            result["errors"].as_array().unwrap().len()
        )
        .into());
    }
    serde_json::to_writer(io::stdout().lock(), &result)?;
    Ok(())
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = env::args().collect();
    if let [flag, selector] = &args[1..]
        && flag == "--capture"
    {
        return capture(selector);
    }
    if args[1..] == ["--replay"] {
        return replay();
    }
    let [_, source, company, url] = args.as_slice() else {
        return Err(
            "usage: board --capture PROVIDER:COMPANY | --replay | <lever|greenhouse|ashby|workable> COMPANY URL < response.json".into(),
        );
    };
    let source = match source.as_str() {
        "lever" => Source::Lever,
        "ashby" => Source::Ashby,
        "workable" => Source::Workable,
        "greenhouse" => Source::Greenhouse,
        _ => return Err("unsupported source".into()),
    };
    let board = Board::new(source, company, url);
    let data: Value = serde_json::from_reader(io::stdin().lock())?;
    let jobs = board.parse(&data).map_err(|error| format!("{error:?}"))?;
    serde_json::to_writer(io::stdout().lock(), &jobs)?;
    Ok(())
}

#[test]
fn replay_preserves_closed_postings_and_rejects_unrecorded_requests() {
    let calls = Calls::default();
    let url = "https://ats.rippling.com/api/v2/board/acme/jobs/abc";
    let body = Value::Null;
    for status in [404, 410] {
        let gone = Err(Failure::Http(status));
        assert_eq!(calls.exchange(url, &body, Some(gone.clone())), gone);
        let serialized = serde_json::to_vec(&*calls.0.lock().unwrap()).unwrap();
        let replay = Calls(Arc::new(Mutex::new(
            serde_json::from_slice(&serialized).unwrap(),
        )));
        assert_eq!(replay.exchange(url, &body, None), gone);
        assert_eq!(
            replay.exchange(url, &body, None),
            Err(Failure::Configuration)
        );
        assert_eq!(calls.exchange(url, &body, None), gone);
    }
    assert_eq!(
        calls.exchange(url, &body, Some(Err(Failure::Http(403)))),
        Err(Failure::Http(403))
    );
    assert_eq!(
        calls.exchange(url, &body, None),
        Err(Failure::Configuration)
    );
}
