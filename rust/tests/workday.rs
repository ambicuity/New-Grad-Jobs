use ngj_core::{
    boards::Failure,
    http::Transport,
    scrape::collect,
    workday::{Session, Site},
};
use serde_json::{Value, json};
use std::{
    sync::{Arc, Mutex},
    time::Duration,
};

#[derive(Clone, Default)]
struct Mock(Arc<Mutex<Vec<String>>>);
impl Transport for Mock {
    fn get(&self, _: &str, _: Duration) -> Result<Value, Failure> {
        panic!("unexpected GET")
    }
    fn workday(&self, site: &Site, timeout: Duration) -> Result<Box<dyn Session>, Failure> {
        assert_eq!(
            site.api(),
            "https://acme.wd5.myworkdayjobs.com/wday/cxs/acme/External/jobs"
        );
        assert_eq!(timeout, Duration::from_secs(6));
        Ok(Box::new(self.clone()))
    }
}
impl Session for Mock {
    fn search(&self, payload: &Value) -> Result<Value, Failure> {
        assert_eq!(payload["limit"], 2);
        assert_eq!(payload["appliedFacets"], json!({}));
        let term = payload["searchText"].as_str().unwrap();
        let offset = payload["offset"].as_u64().unwrap();
        self.0.lock().unwrap().push(format!("{term}/{offset}"));
        let a = json!({"title":"Graduate Engineer","locationsText":"3 Locations","externalPath":"/job/USA/1","postedOn":"Today"});
        match (term, offset) {
            ("sites", 0) => Ok(json!({"jobPostings":[
                {"title":"Graduate Engineer","locationsText":"West Campus","externalPath":"/job/West/6"},
                {"title":"Graduate Engineer","locationsText":"Austin, TX","externalPath":"/job/TX/7"}
            ]})),
            ("sites", 2) => Ok(json!({"jobPostings":[a,
                {"title":"Graduate Engineer","locationsText":"East Campus","externalPath":"/job/East/8"}
            ]})),
            ("sites", 4) => Ok(json!({"jobPostings":[]})),
            ("bad response", 0) => Ok(json!([])),
            ("limited", 0) => Ok(json!({"jobPostings":[a,{}]})),
            ("limited", 2) => Err(Failure::Http(429)),
            ("graduate", 0) => Ok(
                json!({"jobPostings":[a,{"title":"Analyst","externalPath":"/job/New%20York---NY/2"}]}),
            ),
            ("graduate", 2) => Err(Failure::Timeout),
            ("campus", 0) => Ok(
                json!({"jobPostings":[a,{"title":"Senior Engineer","locationsText":"5 Locations","externalPath":"/job/UK/3"}]}),
            ),
            ("campus", 2) => Ok(
                json!({"jobPostings":[{"title":"Graduate Engineer","locationsText":"2 Locations","externalPath":"/job/%2e%2e/admin"},{}]}),
            ),
            ("campus", 4) => Ok(json!({"jobPostings":[{"title":"  ","externalPath":"/job/A/4"}]})),
            ("associate", 0) => Ok(
                json!({"jobPostings":[{"title":"Senior Associate","externalPath":"/job/A/4"},{"title":"Manager","externalPath":"/job/B/5"}]}),
            ),
            _ => panic!("unwanted page {payload}"),
        }
    }
    fn detail(&self, path: &str) -> Result<Value, Failure> {
        if path == "/job/East/8" {
            return Ok(json!({"jobPostingInfo":{"additionalLocations":["London"]}}));
        }
        if path == "/job/West/6" {
            return Ok(
                json!({"jobPostingInfo":{"location":"West Campus","country":{"descriptor":"Australia"}}}),
            );
        }
        assert_eq!(path, "/job/USA/1");
        self.0.lock().unwrap().push(path.into());
        Ok(
            json!({"jobPostingInfo":{"location":"Boston","country":{"descriptor":"United States of America"},"additionalLocations":["Toronto","Toronto",""]}}),
        )
    }
}

#[test]
fn keyword_pages_keep_partial_results_in_order_and_limit_detail_requests() {
    let mut config = json!({"apis":{"workday":{"page_limit":2,"companies":[{"name":"Acme","workday_url":"https://acme.wd5.myworkdayjobs.com/en-US/External/"}],
 "search_filters":{"title_keywords":[" graduate ","campus","associate","graduate"]}}},
 "filtering":{"max_age_days":7,"new_grad_signals":["graduate","associate"],"level_signals":["I"],
 "strong_new_grad_signals":["campus"],"internship_signals":["intern"],"exclusion_signals":["senior"],"track_signals":["engineer"]}});
    let mock = Mock::default();
    let out = collect(&config, &["workday:Acme"], &mock).unwrap();
    assert_eq!(out["raw_count"], 9);
    assert_eq!(out["sources"]["workday"]["jobs"], 6);
    assert_eq!(out["jobs"][4]["title"], "Senior Associate");
    assert_eq!(out["errors"][0]["kind"], "timeout");
    assert_eq!(
        out["jobs"][0]["url"],
        "https://acme.wd5.myworkdayjobs.com/en-US/External/job/USA/1"
    );
    assert_eq!(
        out["jobs"][0]["location"],
        "Boston, United States of America; Toronto"
    );
    assert_eq!(out["jobs"][1]["location"], "New York, NY");
    assert_eq!(mock.0.lock().unwrap().len(), 7);

    config["apis"]["workday"]["search_filters"]["title_keywords"] =
        json!(["bad response", "associate"]);
    let partial = collect(&config, &["workday:Acme"], &mock).unwrap();
    assert_eq!(partial["errors"][0]["kind"], "parse");
    assert_eq!(partial["raw_count"], 2);

    config["apis"]["workday"]["search_filters"]["title_keywords"] = json!(["limited"]);
    let throttled = collect(&config, &["workday:Acme"], &mock).unwrap();
    assert_eq!(throttled["errors"][0]["status"], 429);
    assert_eq!(throttled["jobs"][0]["location"], "3 Locations");

    let wd = &mut config["apis"]["workday"];
    wd["search_filters"]["title_keywords"] = json!(["sites"]);
    wd["companies"][0]["resolve_country"] = json!(true);
    wd["max_location_lookups"] = json!(1);
    let limited = collect(&config, &["workday:Acme"], &mock).unwrap();
    assert_eq!(limited["jobs"][0]["location"], "West Campus");
    assert_eq!(
        limited["jobs"][2]["location"],
        "Boston, United States of America; Toronto"
    );
    config["apis"]["workday"]["max_location_lookups"] = json!(3);
    let resolved = collect(&config, &["workday:Acme"], &mock).unwrap();
    assert_eq!(resolved["jobs"][0]["location"], "West Campus, Australia");
    assert_eq!(resolved["jobs"][1]["location"], "Austin, TX");
    assert_eq!(resolved["jobs"][3]["location"], "East Campus");
    config["apis"]["workday"]["serial_clusters"] = json!(["w.d3"]);
    assert!(collect(&config, &["workday:Acme"], &mock).is_err());
    config["apis"]["workday"]["serial_clusters"] = json!(["wd5"]);
    config["apis"]["workday"]["search_filters"]["title_keywords"] = json!(["limited", "associate"]);
    mock.0.lock().unwrap().clear();
    let serial = collect(&config, &["workday:Acme"], &mock).unwrap();
    assert_eq!(serial["errors"][0]["status"], 429);
    assert_eq!(*mock.0.lock().unwrap(), ["limited/0", "limited/2"]);
    config["apis"]["workday"]["companies"][0]["resolve_country"] = json!("false");
    assert!(collect(&config, &["workday:Acme"], &mock).is_err());
}
#[test]
fn endpoints_are_restricted_to_workday_tenants() {
    assert_eq!(
        Site::parse("https://wd3.myworkdayjobs.com/en-US/acme/Jobs")
            .unwrap()
            .api(),
        "https://wd3.myworkdayjobs.com/wday/cxs/acme/Jobs/jobs"
    );
    for url in [
        "https://wd3.myworkdayjobs.com/Jobs",
        "https://x.wd1.myworkdayjobs.com.attacker.com/Jobs",
        "https://x.wd1.myworkdayjobs.com/../Jobs",
        "http://x.wd1.myworkdayjobs.com/Jobs",
        "https://x.wd1.myworkdayjobs.com/%2e/Jobs",
    ] {
        assert!(Site::parse(url).is_err(), "{url}");
    }
}
