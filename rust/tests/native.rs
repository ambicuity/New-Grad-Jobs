use ngj_core::{
    dedup::deduplicate,
    http::Http,
    identity::{canonical_url, job_id},
};
use serde_json::json;
use std::time::Duration;

#[test]
fn transport_rejects_unknown_origins_before_network() {
    let http = Http::new().unwrap();
    for url in [
        "https://example.org/jobs",
        "http://api.lever.co/v0/postings/test",
        "https://api.lever.co:123/v0/postings/test",
        "https://api.lever.co@localhost/v0/postings/test",
    ] {
        assert_eq!(
            http.get(url, Duration::from_secs(1)),
            Err(ngj_core::boards::Failure::Configuration)
        );
    }
}
#[test]
fn identity_preserves_tenant_and_legacy_workday_urls() {
    assert_eq!(
        canonical_url("HTTPS://workforcenow.adp.com:443/a//b/?jobId=2&cid=A&ref=test"),
        "https://workforcenow.adp.com/a/b?cid=A&jobid=2"
    );
    assert_eq!(
        canonical_url("https://EXAMPLE.com/?jid=a+b&id=x%2By&cid=no#x"),
        "https://example.com?id=x%2By&jid=a+b"
    );
    assert_eq!(
        job_id(&json!({"title":"Café 🚀","source":"Lever"})),
        "job_c34e1dd6c25772262d5f"
    );
    let workday = |path: &str| {
        job_id(&json!({"source":"Workday","url":format!("https://a.myworkdayjobs.com/{path}")}))
    };
    assert_eq!(workday("external/job/NY/1"), workday("job/NY/1"));
}
#[test]
fn dedup_keeps_distinct_requisitions_and_cities() {
    let role = |company: &str, source: &str, loc: &str, id: &str| json!({"company":company,"title":"Analyst","location":loc,"source":source,"url":format!("https://example.com/{id}")});
    let jobs = vec![
        role("Café Inc", "Indeed", "CA, San Jose", "1"),
        role("Cafe", "Lever", "San Jose, California", "2"),
        role("Cafe", "Lever", "Remote", "2?ref=1"),
        role("Cafe", "Lever", "San Jose", "3"),
        role("Cafe", "Indeed", "Seattle", "4"),
    ];
    let kept = deduplicate(&jobs);
    assert_eq!((kept.same_posting, kept.cross_source), (1, 1));
    assert_eq!(kept.indices, [1, 3, 4]);
}

#[test]
fn local_run_rejects_missing_boards_before_requesting_and_preserves_company_failures() {
    use ngj_core::scrape::collect;
    let config = json!({"apis":{"ashby":{"companies":[{"name":"A","url":"https://api.ashbyhq.com/posting-api/job-board/a"}]},
      "smartrecruiters":{"companies":[{"name":"B","url":"https://api.smartrecruiters.com/v1/companies/B/postings"}],"countries":["us"],"max_jobs_per_country":1}}});
    assert!(
        collect(
            &config,
            &["ashby:A", "lever:missing"],
            &|_: &str, _| panic!("unexpected request")
        )
        .is_err()
    );
    let summary = collect(
        &config,
        &["ashby:A", "smartrecruiters:B"],
        &|url: &str, _| {
            if url.contains("ashbyhq") {
                return Err(ngj_core::boards::Failure::Http(403));
            }
            assert!(url.ends_with("country=us"));
            Ok(json!({"content":[{"id":"1"},{"id":"2"}]}))
        },
    )
    .unwrap();
    assert_eq!(summary["errors"][0]["company"], "A");
    assert_eq!(summary["errors"][0]["status"], 403);
    assert_eq!(summary["raw_count"], 2);
    assert_eq!(summary["jobs"].as_array().unwrap().len(), 1);
    assert_eq!(summary["jobs"][0]["job_id"], job_id(&summary["jobs"][0]));
}

#[test]
fn fixed_clock_partition_keeps_order_and_caps_newest_near_misses() {
    use ngj_core::filter::{Rules, parse_date};
    let rules=Rules::new(&json!({"max_age_days":7,"near_miss_max_age_days":30,"max_near_misses":2,
      "new_grad_signals":["engineer"],"strong_new_grad_signals":["campus"],"track_signals":["engineer"],
      "exclusion_signals":["senior"],"internship_signals":["intern","co-op"],"level_signals":["I","II"]})).unwrap();
    let now = "2026-12-22T00:00:00Z".parse().unwrap();
    let job = |title: &str, location: &str, date: &str| json!({"title":title,"location":location,"posted_at":date});
    let jobs = vec![
        job("Engineer II/III", "U.S. Remote", "2026-12-15"),
        job(
            "Engineer III Co‑op",
            "Remote - Germany",
            "Posted 8 Days Ago",
        ),
        job("Engineer", "Boston, MA", "Posted 14 Days Ago"),
        job("Engineer", "Berlin, DE", "Posted Today"),
        job("Senior Engineer", "Seattle", "Posted Today"),
        job("Engineer (Contract)", "Seattle", "Posted Today"),
        job("Engineer 0.3 FTE", "Seattle", "Posted Today"),
        job("Engineer", "Seattle", "2026-01-01"),
        job("Engineer", "GB - Edinburgh", "Posted Today"),
        job("Engineer", "Melbourne, Victoria, Australia", "Posted Today"),
        job("Engineer", "IND-BLR-Divyasree Technopolis", "Posted Today"),
        job("Engineer", "Pittsburgh PA, 15212", "Posted Today"),
        job("Engineer", "Newcastle NSW 2300", "Posted Today"),
        job("Engineer", "Belfast, Northern Ireland", "Posted Today"),
        job("Engineer", "Boise, ID - Main Site", "Posted Today"),
        job("Engineer", "IN.Gurgaon.DLF Cyber City", "Posted Today"),
        job("Engineer", "Fyshwick, ACT 2609", "Posted Today"),
        job("Engineer", "Watford, HER WD17 1TX", "Posted Today"),
        job("Engineer", "Bedford TX", "Posted Today"),
        job(
            "Engineer",
            "CA.ON.Pickering.1340 Pickering Parkway",
            "Posted Today",
        ),
    ];
    let result = rules.partition(&jobs, now);
    assert_eq!(
        result.curated,
        [0, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19]
    );
    assert_eq!(result.near[0], (3, vec!["outside_target_countries"]));
    assert_eq!(
        result.near[1],
        (
            1,
            vec![
                "intern_or_coop",
                "level_iii_plus",
                "outside_target_countries",
                "older_than_max_age"
            ]
        )
    );
    assert_eq!(result.near.len(), 2);
    let markets = [
        "HYDERABAD OFFICE APAC PSC GDOP",
        "Sydney (APAC)",
        "London - EMEA",
        "IND_Pune_Maharashtra",
        "Hyderabad, Pakistan (APAC)",
        "London, France - EMEA",
        "Remote - APAC",
        "Georgia, Europe",
        "Guwahati, AS",
        "Remote - Meghalaya",
    ]
    .map(|place| job("Engineer", place, "Posted Today"));
    assert_eq!(rules.partition(&markets, now).curated, [0, 1, 2, 3, 8, 9]);
    assert_eq!(parse_date(&json!(now.timestamp_millis()), now), Some(now));
    assert_eq!(
        parse_date(&json!("2026-12-21T16:00:00-08:00"), now),
        Some(now)
    );
}

#[test]
fn enrichment_preserves_authoritative_pay_and_uses_clean_text_for_flags() {
    use ngj_core::enrich::enrich;
    let input = json!({"title":"Software Engineer","company":"The Snap Inc.","location":"Toronto, ON",
       "description_html":"&lt;p&gt;No sponsorship&amp;nbsp; available. $90K - $120K&lt;/p&gt;"});
    let out = enrich(&input);
    assert_eq!(out["category"]["id"], "software_engineering");
    assert_eq!(out["company_tier"]["tier"], "faang_plus");
    assert_eq!(out["flags"]["no_sponsorship"], true);
    assert_eq!(
        out["comp"],
        json!({"min":90000,"max":120000,"currency":"CAD","source":"posting"})
    );
    assert_eq!(out["description"], "No sponsorship available. $90K - $120K");
    let mut other = input.clone();
    other["title"] = json!("Network Security Engineer [Closed]");
    other["comp"] = json!({"min":91000,"max":93000,"source":"ashby","currency":"USD"});
    let out = enrich(&other);
    assert_eq!(out["comp"], other["comp"]);
    assert_eq!(out["is_closed"], true);
    assert_eq!(out["category"]["id"], "infrastructure_sre");
}

#[test]
fn pipeline_hydrates_only_selected_jobs_and_keeps_stable_ids() {
    use ngj_core::scrape::run;
    let config = json!({"apis":{"greenhouse":{"companies":[{"name":"Example","url":"https://boards-api.greenhouse.io/v1/boards/example/jobs"}]}},
        "filtering":{"max_age_days":7,"new_grad_signals":["engineer"],"level_signals":["I"],
        "strong_new_grad_signals":["campus"],"internship_signals":["intern"],"exclusion_signals":["senior"],"track_signals":["engineer"]}});
    let output = run(
        &config,
        &["greenhouse:Example"],
        "2026-12-22T00:00:00Z".parse().unwrap(),
        &|url:&str, _| {
            if url.ends_with("/jobs") {
                return Ok(json!({"jobs":[
            {"id":1,"absolute_url":"https://example.com/1","title":"Software Engineer","first_published":"2026-12-21"},
            {"id":2,"title":"Senior Engineer","first_published":"2026-12-21"},
            {"id":3,"absolute_url":"https://example.com/3","title":"Engineer Intern","first_published":"2026-12-21"}]}));
            }
            assert!(url.ends_with("/jobs/1") || url.ends_with("/jobs/3"));
            Ok(json!({"content":"<b>no sponsorship</b>"}))
        },
    )
    .unwrap();
    assert_eq!(output["unique_count"], 3);
    assert_eq!(
        output["corpus"]["meta"]["tiers"],
        json!({"curated":1,"near_miss":1,"out":1})
    );
    assert_eq!(output["corpus"]["rows"][2][7], "");
    assert_eq!(output["jobs"].as_array().unwrap().len(), 1);
    let row = &output["jobs"][0];
    assert_eq!(row["id"], row["job_id"]);
    assert_eq!(row["flags"]["no_sponsorship"], true);
    assert_eq!(
        output["near_misses"][0]["near_miss"]["reasons"],
        json!(["intern_or_coop"])
    );
    // The same snapshot is usable for an isolated comparison, but cannot
    // stand in for a full run once another search provider is enabled.
    use ngj_core::health::validate_snapshot;
    let plan = ngj_core::scrape::plan(&config).unwrap();
    validate_snapshot(&output, Some(&plan)).unwrap();
    let mut moved = config.clone();
    moved["apis"]["greenhouse"]["companies"][0]["url"] =
        json!("https://boards-api.greenhouse.io/v1/boards/moved/jobs");
    let stale_plan = ngj_core::scrape::plan(&moved).unwrap();
    assert!(validate_snapshot(&output, Some(&stale_plan)).is_err());
    let mut expanded = config;
    expanded["apis"]["google"] = json!({"search_terms":["early career"]});
    let expanded_plan = ngj_core::scrape::plan(&expanded).unwrap();
    assert!(validate_snapshot(&output, Some(&expanded_plan)).is_err());
    for (path, wrong) in [
        ("/boards", json!(2)),
        ("/company_apis", json!(2)),
        ("/sources/greenhouse/configured_units", json!(2)),
    ] {
        let mut bad = output.clone();
        *bad.pointer_mut(path).unwrap() = wrong;
        assert!(validate_snapshot(&bad, Some(&plan)).is_err(), "{path}");
    }
    for (path, wrong) in [
        ("/source_order", json!(["greenhouse", "greenhouse"])),
        ("/raw_source_counts/greenhouse", json!(0)),
        (
            "/errors",
            json!([{"source":"greenhouse","company":"Example","kind":"timeout"}]),
        ),
        ("/sources/greenhouse/status", json!("degraded")),
        ("/blocked_urls", json!(null)),
        ("/blocked_urls", json!(2)),
        ("/corpus/meta/generated_at", json!("2026-01-01T00:00:00Z")),
        ("/corpus/meta/fields/0", json!("title")),
        ("/corpus/rows/2/7", json!("http://127.0.0.1/private")),
        ("/corpus/rows/1/6", json!(0)),
        ("/corpus/meta/total", json!(2)),
        ("/unique_count", json!(2)),
        ("/raw_count", json!(2)),
    ] {
        let mut bad = output.clone();
        *bad.pointer_mut(path).unwrap() = wrong;
        assert!(validate_snapshot(&bad, None).is_err(), "{path}");
    }
}

#[test]
fn every_exposed_link_must_be_public() {
    use ngj_core::safety::safe_job;
    assert!(!safe_job(&json!({})));
    for link in [
        "javascript:void(0)",
        "https://metadata.goog",
        "http://0177.1",
        "http://0x7f000001",
        "http://2130706433",
        "http://[::ffff:127.0.0.1]",
        "https://[fe80::1]",
        "https://100.100.100.200",
        "https://foo.home.arpa.",
        "https://foo.local",
        "https://intranet",
        "http://example.com\\@localhost",
        "https://%65xample.com",
    ] {
        assert!(
            !safe_job(&json!({"url":"https://example.com","apply_url":link})),
            "{link}"
        );
    }
    for link in [
        "https://jobs.example.com/a?ref=1",
        "http://8.8.8.8",
        "https://[2606:4700:4700::1111]/",
    ] {
        assert!(safe_job(&json!({"url":link})), "{link}");
    }
}

#[test]
fn collapse_guard_checks_only_fetched_sources_and_strict_thresholds() {
    use ngj_core::safety::{collapse, workday_rate_limit_problem};
    let old = [("a", 101), ("b", 100)].into();
    assert!(collapse(100, 60, &old, &[("b", 0)].into()).is_empty());
    assert_eq!(collapse(100, 59, &old, &[("a", 0)].into()).len(), 2);
    assert_eq!(collapse(0, 0, &old, &Default::default()).len(), 1);
    let before = [
        ("East".into(), 80),
        ("West".into(), 40),
        ("Other".into(), 1000),
    ]
    .into();
    let limited = json!([
        {"source":"workday","company":"East","status":429},
        {"source":"workday","company":"West","status":429},
        {"source":"workday","company":"West","status":429},
        {"source":"lever","company":"Other","status":429}
    ]);
    let errors = limited.as_array().unwrap();
    // 1,120 roles before: exactly a 90% loss is allowed, wherever the remaining roles are.
    let mut rows = vec![json!({"company":"Other","source":"Workday"}); 112];
    assert!(workday_rate_limit_problem(&before, &rows, errors).is_none());
    rows[0]["source"] = json!("Greenhouse");
    assert!(workday_rate_limit_problem(&before, &rows, errors).is_some());
    // Without a Workday 429 this check does not apply.
    assert!(workday_rate_limit_problem(&before, &[], &errors[3..]).is_none());
    let small = [("East".into(), 100)].into();
    assert!(workday_rate_limit_problem(&small, &[], errors).is_none());
}

#[test]
fn source_health_counts_failed_boards_once_and_tracks_premerge_counts() {
    use ngj_core::health::summary;
    let errors = json!([{"company":"A","kind":"timeout","source":"lever"},{"company":"A","kind":"network","source":"lever"}]);
    let report = summary("lever", 4, 20, 19, errors.as_array().unwrap());
    assert_eq!(report["failure_ratio"], 0.25);
    assert_eq!(report["status"], "ok");
    assert_eq!(report["raw_count"], 20);
    assert_eq!(report["jobs"], 19);
    assert_eq!(report["errors"]["count"], 2);
    // Python rounds the original binary quotient to three decimal places.
    for (units, expected) in [(80, 0.013), (16, 0.062), (48, 0.021)] {
        let health = summary("lever", units, 20, 19, errors.as_array().unwrap());
        assert_eq!(health["failure_ratio"], expected);
    }
    assert_eq!(
        summary("lever", 3, 20, 19, errors.as_array().unwrap())["status"],
        "degraded"
    );
}

#[test]
fn offline_plan_observes_enable_flags_and_distinguishes_searches_from_company_boards() {
    let cfg = json!({"apis":{
     "workday":{"companies":[{"name":"W","workday_url":"https://w.wd1.myworkdayjobs.com/E"}]},
     "greenhouse":{"companies":[{"name":"A","url":"https://boards-api.greenhouse.io/v1/boards/a/jobs"}]},
     "google":{"search_terms":["first","second"]},
     "ashby":{"enabled":false,"companies":[{"name":"B","url":"https://api.ashbyhq.com/posting-api/job-board/b"}]}
    }});
    let plan = ngj_core::scrape::plan(&cfg).unwrap();
    assert_eq!(plan["sources"], json!(["greenhouse", "google"]));
    assert_eq!(plan["company_apis"], 1);
    assert_eq!(plan["units"]["google"], 2);
}

#[test]
fn outage_recovery_requires_every_configured_board_and_keeps_other_guards() {
    use ngj_core::safety::{collapse, recoverable_outages};
    let config = json!({"apis":{
        "icims":{"companies":[{"name":"A"},{"name":"B"}]},
        "rippling":{"companies":[{"name":"C"}]},
        "lever":{"companies":[{"name":"D"}]}
    }});
    let snapshot = json!({
        "source_order":["icims","rippling","lever"],
        "raw_source_counts":{"icims":0,"rippling":0,"lever":0},
        "sources":{
            "icims":{"jobs":0,"raw_count":0,"configured_units":2},
            "rippling":{"jobs":0,"raw_count":0,"configured_units":1},
            "lever":{"jobs":0,"raw_count":0,"configured_units":1}
        },
        "errors":[
            {"source":"icims","company":"A","kind":"network"},
            {"source":"icims","company":"B","kind":"timeout"},
            {"source":"rippling","company":"C","kind":"forbidden","status":403},
            {"source":"lever","company":"D","kind":"network"}
        ]
    });
    let old = [("icims", 200), ("rippling", 201), ("lever", 202)].into();
    let mut compared = [("icims", 0), ("rippling", 0), ("lever", 0)].into();
    assert_eq!(collapse(100, 60, &old, &compared).len(), 3);
    for source in recoverable_outages(&config, &snapshot) {
        compared.remove(source);
    }
    assert_eq!(compared, [("lever", 0)].into());
    assert_eq!(collapse(100, 59, &old, &compared).len(), 2);
    for (path, value) in [
        ("/errors/1/company", json!("A")),
        ("/errors/1/kind", json!("parse")),
        ("/sources/icims/raw_count", json!(1)),
        ("/sources/icims/jobs", json!(1)),
        ("/sources/icims/configured_units", json!(1)),
        ("/raw_source_counts/icims", json!(1)),
    ] {
        let mut bad = snapshot.clone();
        *bad.pointer_mut(path).unwrap() = value;
        assert_eq!(recoverable_outages(&config, &bad), ["rippling"], "{path}");
    }
    assert_eq!(snapshot["raw_source_counts"]["icims"], 0);
}
