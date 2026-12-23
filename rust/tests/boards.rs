use ngj_core::boards::{Board, Failure, Source, fetch_boards, hydrate};
use serde_json::json;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

const WAIT: Duration = Duration::from_secs(4);

#[test]
fn transient_retries_are_isolated_and_never_duplicate_jobs() {
    let boards =
        ["slow", "blocked", "bad", "good"].map(|name| Board::new(Source::Lever, name, name));
    let calls = AtomicUsize::new(0);
    let results = fetch_boards(&boards, 2, WAIT, &|url, timeout| {
        calls.fetch_add(1, Ordering::Relaxed);
        match url {
            "slow" if timeout == WAIT => Err(Failure::Timeout),
            "slow" if timeout == WAIT * 2 => Ok(json!([])),
            "blocked" => Err(Failure::Http(403)),
            "bad" => Ok(json!([{"text":"discard"},null])),
            "good" => Ok(
                json!([{"text":"Analyst","categories":{"location":" LA ","allLocations":["LA","NY",null]},
                "createdAt":123,"descriptionPlain":"full"}]),
            ),
            _ => panic!("unexpected fetch"),
        }
    });
    assert_eq!(calls.into_inner(), 5);
    assert!(results[0].as_ref().unwrap().is_empty());
    assert_eq!(results[1], Err(Failure::Http(403)));
    assert_eq!(results[2], Err(Failure::Malformed));
    let jobs = results[3].as_ref().unwrap();
    assert_eq!(
        jobs,
        &[
            json!({"company":"good","title":"Analyst","source":"Lever","location":"LA | NY",
        "description":"","description_html":"full","posted_at":123,"url":""})
        ]
    );
}

#[test]
fn greenhouse_hydrates_only_survivors_without_content() {
    let board = Board::new(
        Source::Greenhouse,
        "Acme",
        "https://boards-api.greenhouse.io/v1/boards/acme/jobs?content=true&x=1",
    );
    let jobs = fetch_boards(&[board],1,WAIT,&|url:&str,_| {
        assert!(url.ends_with("/jobs?x=1"));
        Ok(json!({"jobs":[{"id":1,"first_published":"first","updated_at":"edited","location":{"name":"NY"}},
            {"id":2,"content":"existing"},{"id":3},{"id":4}]}))
    }).pop().unwrap().unwrap();
    let loaded = hydrate(&jobs[..3], 2, WAIT, &|url: &str, _| match url {
        "https://boards-api.greenhouse.io/v1/boards/acme/jobs/1" => Ok(json!({"content":"loaded"})),
        "https://boards-api.greenhouse.io/v1/boards/acme/jobs/3" => Err(Failure::Timeout),
        _ => panic!("should not fetch {url}"),
    });
    assert_eq!(jobs[0]["description_html"], "");
    assert_eq!(loaded[0]["posted_at"], "first");
    assert_eq!(loaded[0]["description_html"], "loaded");
    assert_eq!(loaded[1..], jobs[1..3]);
}

#[test]
fn ashby_uses_first_valid_annual_range_and_distinct_locations() {
    let board = Board::new(
        Source::Ashby,
        "A",
        "https://api.ashbyhq.com/posting-api/job-board/a?x=1",
    );
    let results = fetch_boards(&[board], 1, WAIT, &|url: &str, _| {
        assert!(url.ends_with("?x=1&includeCompensation=true"));
        Ok(
            json!({"jobs":[{"title":"Dev","applyUrl":"apply","location":"NY","descriptionPlain":"text",
          "secondaryLocations":[{"location":"NY"},{"address":{"postalAddress":{"addressLocality":"Paris","addressCountry":"FR"}}}],
          "compensation":{"compensationTiers":[{"interval":"month","minValue":40000,"maxValue":50000},
          {"interval":"year","minValue":1000,"maxValue":30000},
          {"interval":"yearly","currencyCode":"eur","minValue":"23000","maxValue":40000.5}]}}]}),
        )
    });
    let job = &results[0].as_ref().unwrap()[0];
    assert_eq!(job["location"], "NY | Paris, FR");
    assert_eq!(
        job["comp"],
        json!({"min":23000,"max":40000,"currency":"EUR","source":"ashby"})
    );
    assert_eq!(job["url"], "apply");
    assert_eq!(job["description_html"], "text");
}

#[test]
fn paged_search_preserves_partial_permanent_results_and_deduplicates_countries() {
    use ngj_core::smart::search;
    let url = "https://api.smartrecruiters.com/v1/companies/Acme/postings";
    let first = vec![
        json!({"id":"42","name":" QA ","location":{"country":"us","remote":true},"customField":"private"});
        100
    ];
    let result = search("A", url, &["us"], true, 200, WAIT, &|page, _| {
        if page.ends_with("country=us") {
            return Ok(json!({"content":[{"id":"42"},{"id":"43"},{}]}));
        }
        if page.ends_with("offset=100") {
            return Err(Failure::Http(404));
        }
        Ok(json!({"content":first,"totalFound":150}))
    });
    assert_eq!(result.raw_count, 103);
    assert_eq!(result.errors, [Failure::Http(404)]);
    assert_eq!(result.jobs.len(), 2);
    assert_eq!(result.jobs[0]["location"], "Remote, US");
    assert_eq!(
        result.jobs[0]["url"],
        "https://jobs.smartrecruiters.com/Acme/42"
    );
    assert!(result.jobs[0].get("customField").is_none());
    let failed = search("A", url, &[], true, 200, WAIT, &|page, _| {
        if page.ends_with("offset=100") {
            return Err(Failure::Timeout);
        }
        Ok(json!({"content":first}))
    });
    assert!(failed.jobs.is_empty());
    assert_eq!(failed.raw_count, 0);
}

#[test]
fn workable_merges_locations_without_leaking_hidden_cities() {
    let board = Board::new(
        Source::Workable,
        "Acme",
        "https://apply.workable.com/api/v1/widget/accounts/acme",
    );
    let rows=board.parse(&json!({"jobs":[
    {"shortcode":"ONE","title":" QA ","city":"private","locations":[{"city":"secret","hidden":true}],"published_on":"2026-10-01"},
    {"shortcode":"ONE","telecommuting":true,"city":"Berlin","country":"DE","created_at":"2026-09-01"},
    {"title":"No link"}]})).unwrap();
    assert_eq!(
        rows,
        [
            json!({"title":"QA","company":"Acme","source":"Workable","posted_at":"2026-09-01","description":"",
 "location":"Remote, Berlin, DE","url":"https://apply.workable.com/j/ONE"})
        ]
    );
}

#[test]
fn rippling_merges_before_details_and_excludes_unlisted_and_gone() {
    let config = json!({"apis":{"rippling":{"companies":[{"name":"A","url":"https://ats.rippling.com/api/v2/board/a/jobs"}]}},
    "filtering":{"max_age_days":7,"new_grad_signals":["engineer"],"level_signals":["I"],
    "strong_new_grad_signals":["campus"],"internship_signals":["intern"],"exclusion_signals":["senior"],"track_signals":["engineer"]}});
    let requests = AtomicUsize::new(0);
    let out=ngj_core::scrape::collect(&config,&["rippling:A"],&|url:&str,_|{
    requests.fetch_add(1,Ordering::Relaxed);
    match url.rsplit('/').next().unwrap(){
        "jobs?page=0&pageSize=100"=>Ok(json!({"totalPages":2,"items":[{"id":"a","name":"Engineer","locations":[{"name":"NY"}]},{"id":"b","name":"Senior Engineer"}]})),
        "jobs?page=1&pageSize=100"=>Ok(json!({"totalPages":2,"items":[{"id":"a","locations":[{"name":"NY"},{"name":"TX","workplaceType":"REMOTE"}]},{"id":"c","name":"Engineer"},{"id":"d","name":"Engineer"}]})),
        "a"=>Ok(json!({"createdOn":"2026-12-22","description":{"role":"Dev","company":"A"}})),
        "c"=>Err(Failure::Http(410)),
        "d"=>Ok(json!({"unlistedFromSearch":true})),
        _=>panic!("unexpected request {url}")
    }
 }).unwrap();
    assert_eq!(requests.into_inner(), 5);
    assert_eq!(out["raw_count"], 4);
    assert_eq!(out["jobs"].as_array().unwrap().len(), 2);
    assert_eq!(out["jobs"][0]["location"], "NY; Remote, TX");
    assert_eq!(out["jobs"][0]["description_html"], "Dev\nA");
    let bad =
        ngj_core::scrape::collect(&config, &["rippling:A"], &|_: &str, _| Ok(json!([]))).unwrap();
    assert_eq!(bad["errors"][0]["kind"], "parse");
}

#[test]
fn oracle_queries_retry_whole_board_and_merge_country_results() {
    let config = json!({"apis":{"oracle_hcm":{"countries":["United States"],"max_jobs_per_country":120,"timeout":31,
 "companies":[{"name":"A","url":"https://eg.fa.us2.oraclecloud.com/hcmUI/CandidateExperience/en/sites/CX_1/"}]}},"filtering":{"worldwide":true}});
    let calls = AtomicUsize::new(0);
    let out=ngj_core::scrape::collect(&config,&["oracle_hcm:A"],&|url:&str,timeout|{
 assert_eq!(timeout,Duration::from_secs(31));
 let n=calls.fetch_add(1,Ordering::Relaxed);
 assert!(url.starts_with("https://eg.fa.us2.oraclecloud.com/hcmRestApi/resources/latest/recruitingCEJobRequisitions?onlyData=true&expand=requisitionList&finder=findReqs;siteNumber=CX_1,"));
 assert!(url.ends_with("sortBy=POSTING_DATES_DESC"));
 let first=json!({"Id":17,"Title":" Engineer ","WorkplaceType":"REMOTE","PrimaryLocation":"NY","PostedDate":"2026-12-20"});
 if n==1{return Err(Failure::Timeout);}
 let rows=if url.contains("location=United%20States,"){vec![first,json!({"Id":"B"})]}else if url.contains("offset=100"){vec![json!({"Id":18})]}else{vec![first;100]};
 Ok(json!({"items":[{"TotalJobsCount":101,"requisitionList":rows}]}))
 }).unwrap();
    assert_eq!(calls.into_inner(), 5);
    assert_eq!(out["raw_count"], 103);
    assert_eq!(out["jobs"].as_array().unwrap().len(), 3);
    assert_eq!(out["jobs"][0]["location"], "Remote, NY");
    assert_eq!(out["jobs"][0]["title"], "Engineer");
    assert_eq!(
        out["jobs"][0]["url"],
        "https://eg.fa.us2.oraclecloud.com/hcmUI/CandidateExperience/en/sites/CX_1/job/17"
    );
}

#[test]
fn paylocity_reads_public_rows_and_respects_hidden_locations() {
    let url = "https://recruiting.paylocity.com/Recruiting/Jobs/All/6A14A346-cc8d-4490-a772-4a087d8cab39/";
    let config = json!({"apis":{"paylocity":{"companies":[{"name":"A","url":url}]}}});
    let out=ngj_core::scrape::collect(&config,&["paylocity:A"],&|request:&str,_|{
 assert!(request.ends_with("6a14a346-cc8d-4490-a772-4a087d8cab39"));
 Ok(json!(r#"<script>window.pageData = window.pageData || {}; window.pageData={"Jobs":[{"JobId":1,"IsInternal":true},{"JobId":2,"JobTitle":" Analyst ","ShouldDisplayLocation":false,"JobLocation":{"City":"Private"},"LocationName":"Private","IsRemote":true,"Description":"<b>Details</b>"}]};</script>"#))
 }).unwrap();
    assert_eq!(out["raw_count"], 1);
    assert_eq!(out["jobs"][0]["location"], "Remote");
    assert_eq!(out["jobs"][0]["description_html"], "<b>Details</b>");
    assert_eq!(
        out["jobs"][0]["url"],
        "https://recruiting.paylocity.com/Recruiting/Jobs/Details/2"
    );
}

#[test]
fn adp_skips_unpublished_requisitions_and_stops_on_repeated_pages() {
    let config = json!({"apis":{"adp":{"companies":[{"name":"B","url":"https://workforcenow.adp.com/mascsr/default/mdf/recruitment/recruitment.html?cid=2AC19C2C-cd24-4fd1-8ab6-b1d93b864c78"}]}}});
    let calls = AtomicUsize::new(0);
    let out=ngj_core::scrape::collect(&config,&["adp:B"],&|url:&str,_|{
 let n=calls.fetch_add(1,Ordering::Relaxed);
 assert!(url.ends_with(&format!("&$top=20&$skip={n}"))&&n<=2);
 if n==0{return Ok(json!({"jobRequisitions":[{"itemID":"internal"}]}));}
 Ok(json!({"jobRequisitions":[{"requisitionTitle":"Dev","customFieldGroup":{"stringFields":[{"nameCode":{"codeValue":"ExternalJobID"},"stringValue":" 55 "}]},"requisitionLocations":[{"nameCode":{"shortName":"NY"}},{"address":{"cityName":"Austin","countrySubdivisionLevel1":{"codeValue":"TX"}}}]}]}))
 }).unwrap();
    assert_eq!(calls.into_inner(), 3);
    assert_eq!(out["raw_count"], 1);
    assert_eq!(out["jobs"][0]["location"], "NY; Austin, TX");
    assert!(
        out["jobs"][0]["url"]
            .as_str()
            .unwrap()
            .ends_with("cid=2ac19c2c-cd24-4fd1-8ab6-b1d93b864c78&jobId=55")
    );
}

#[test]
fn ukg_uses_posted_order_and_limits_public_jobs() {
    struct Mock;
    impl ngj_core::http::Transport for Mock {
        fn get(&self, _: &str, _: Duration) -> Result<serde_json::Value, Failure> {
            panic!("unexpected GET")
        }
        fn ukg(
            &self,
            board: &str,
            body: &serde_json::Value,
            _: Duration,
        ) -> Result<serde_json::Value, Failure> {
            assert!(board.starts_with("https://recruiting2.ultipro.com/ABC/JobBoard/"));
            let search = &body["opportunitySearch"];
            assert_eq!(search["Top"], 100);
            assert_eq!(search["Skip"], 0);
            assert_eq!(search["OrderBy"][0]["Value"], "postedDateDesc");
            Ok(
                json!({"opportunities":[{"Id":"55","Title":" Technician ","Locations":[{"LocalizedName":"Boston"},{"Address":{"City":"Dallas","State":{"Code":"TX"},"Country":{"Code":"US"}}}],"BriefDescription":"<p>Hello</p>"},{"Id":"56"}]}),
            )
        }
    }
    let config = json!({"apis":{"ukg":{"max_jobs_per_company":1,"companies":[{"name":"A","url":"https://recruiting2.ultipro.com/ABC/JobBoard/8ac052e6-225b-46cd-8508-eb54bfdc4f3c/"}]}}});
    let out = ngj_core::scrape::collect(&config, &["ukg:A"], &Mock).unwrap();
    assert_eq!(out["raw_count"], 2);
    assert_eq!(out["jobs"].as_array().unwrap().len(), 1);
    assert_eq!(out["jobs"][0]["location"], "Boston; Dallas, TX, US");
    assert_eq!(out["jobs"][0]["description_html"], "<p>Hello</p>");
}

#[test]
fn google_preserves_results_on_rate_limit_and_counts_terms_separately() {
    let cfg =
        json!({"apis":{"google":{"search_terms":["new grad","campus","other"],"max_pages":3}}});
    let calls = AtomicUsize::new(0);
    let out=ngj_core::scrape::collect(&cfg,&["google:*"],&|url:&str,_|{
 let n=calls.fetch_add(1,Ordering::Relaxed);
 if n==2{assert!(url.contains("q=campus"));return Err(Failure::Http(429));}
 assert!(url.contains("q=new+grad&hl=en&location=United+States&target_level=EARLY&target_level=INTERN_AND_APPRENTICE"));
 Ok(json!(r#"<script>AF_initDataCallback({key: 'ds:1', hash: 'xyz', data:[null,[[ "123","Engineer","/applications/signin?foo",null,null,null,null,null,null,[["Boston"],["Dallas"]],[0,"\u003cb\u003eEngineer\u003c/b\u003e"],null,[1704067200]]]], sideChannel: {}});</script>"#))
 }).unwrap();
    assert_eq!(calls.into_inner(), 3);
    assert_eq!(out["raw_count"], 2);
    assert_eq!(out["jobs"].as_array().unwrap().len(), 1);
    assert_eq!(out["jobs"][0]["description"], "Engineer");
    assert_eq!(out["jobs"][0]["posted_at"], "2024-01-01T00:00:00+00:00");
    assert_eq!(out["jobs"][0]["location"], "Boston | Dallas");
    assert_eq!(out["sources"]["google"]["configured_units"], 3);
    assert_eq!(out["errors"][0]["kind"], "forbidden");
}

#[test]
fn graphql_maps_nested_fields_and_stops_repeated_cursors() {
    struct Mock;
    impl ngj_core::http::Transport for Mock {
        fn get(&self, _: &str, _: Duration) -> Result<serde_json::Value, Failure> {
            panic!("unexpected GET")
        }
        fn graphql(
            &self,
            endpoint: &str,
            body: &serde_json::Value,
            _: Duration,
        ) -> Result<serde_json::Value, Failure> {
            assert_eq!(endpoint, "https://jobs.example.com/graphql");
            assert_eq!(body["variables"]["limit"], 1);
            let suffix = if body["variables"]["after"] == "c1" {
                "b"
            } else {
                "a"
            };
            Ok(
                json!({"data":{"jobs":{"edges":[{"node":{"title":" Dev ","locations":[{"name":"Boston"},{"name":"Dallas"}],"apply":format!("https://example.com/{suffix}"),"body":"<b>test</b>"}}],"pageInfo":{"hasNextPage":true,"endCursor":"c1"}}}}),
            )
        }
    }
    let mut cfg = json!({"apis":{"graphql":{"enabled":false,"sources":[{"name":"A","endpoint":"https://jobs.example.com/graphql","query":"query Jobs {jobs {edges {node { title }}}}","variables":{"limit":1},"data_path":"data.jobs.edges","page_info_path":"data.jobs.pageInfo","field_mappings":{"title":"title","location":"locations.name","url":"apply","description":"body"}}]}}});
    assert!(ngj_core::scrape::collect(&cfg, &["graphql:A"], &Mock).is_err());
    cfg["apis"]["graphql"]["enabled"] = json!(true);
    let out = ngj_core::scrape::collect(&cfg, &["graphql:A"], &Mock).unwrap();
    assert_eq!(out["raw_count"], 2);
    assert_eq!(out["jobs"][0]["location"], "Boston; Dallas");
    assert_eq!(out["jobs"][0]["description"], "test");
    assert_eq!(out["errors"][0]["kind"], "parse");
}

#[test]
fn indeed_uses_country_terms_and_annualizes_structured_pay() {
    struct Mock;
    impl ngj_core::http::Transport for Mock {
        fn get(&self, _: &str, _: Duration) -> Result<serde_json::Value, Failure> {
            panic!("unexpected GET")
        }
        fn indeed(&self, country: &str, query: &str) -> Result<serde_json::Value, Failure> {
            assert_eq!(country, "CA");
            assert!(query.contains(r#"what: "new \"grad\"""#) && query.contains("168h"));
            let job = json!({"key":"id1","title":" Software Engineer ","datePublished":1704067200000_i64,"location":{"city":"Toronto","admin1Code":"ON","countryCode":"CA"},"employer":{"name":"Acme"},"compensation":{"baseSalary":{"unitOfWork":"HOUR","range":{"min":30,"max":45}}}});
            Ok(json!({"data":{"jobSearch":{"results":[{"job":job},{"job":job}],"pageInfo":{}}}}))
        }
    }
    let cfg = json!({"apis":{"jobspy":{"enabled":true,"sites":["indeed"],"hours_old":168,"search_terms":["wrong"],"countries":[{"code":"Canada","location":"Canada","search_terms":["new \"grad\""]}]}}});
    let out = ngj_core::scrape::collect(&cfg, &["jobspy:Canada"], &Mock).unwrap();
    assert_eq!(out["company_apis"], 0);
    assert_eq!(out["jobs"].as_array().unwrap().len(), 1);
    let job = &out["jobs"][0];
    assert_eq!(job["source"], "JobSpy (Indeed)");
    assert_eq!(job["posted_at"], "2024-01-01");
    assert_eq!(job["url"], "https://ca.indeed.com/viewjob?jk=id1");
    assert_eq!(
        job["comp"],
        json!({"min":62400,"max":93600,"currency":"CAD","source":"jobspy"})
    );
}
