use ngj_core::{
    description_shard,
    publish::{build_index, shard_descriptions},
};
use serde_json::{Value, json};

#[test]
fn slim_index_preserves_order_and_metadata() {
    let jobs = json!({"meta":{"total_jobs":2},"jobs":[{"id":"b","description":"text","extra":true},{"id":"a"}]});
    assert_eq!(
        build_index(&jobs).unwrap(),
        json!({"meta":{"total_jobs":2},"jobs":[{"id":"b","extra":true},{"id":"a"}]})
    );
    assert_eq!(jobs["jobs"][0]["description"], "text");
    assert!(build_index(&json!({"jobs":[1]})).is_err());
}

#[test]
fn shards_are_complete_sorted_and_skip_empty_text() {
    let descriptions = json!({"job_a9":"你好", "job_A1":"full", "job_01":""});
    let shards = shard_descriptions(&descriptions).unwrap();
    assert_eq!(shards.len(), 16);
    assert_eq!(
        shards[&'a'].keys().copied().collect::<Vec<_>>(),
        ["job_A1", "job_a9"]
    );
    assert!(shards[&'0'].is_empty());
    assert_eq!(description_shard("job_F00"), Some('f'));
    for id in ["bad", "job_", "job_💡", "job_x"] {
        assert_eq!(description_shard(id), None);
        assert!(shard_descriptions(&json!({(id):"text"})).is_err());
    }
    assert!(shard_descriptions(&Value::Null).is_err());
}

#[test]
fn public_rows_have_stable_order_dates_and_no_private_fields() {
    use ngj_core::{identity::job_id, output::generate};
    let now = "2026-12-22T01:02:03.456789Z".parse().unwrap();
    let older = json!({"source":"Lever","url":"https://example.com/1","posted_at":"2026-12-18","description_html":"<b>full</b>","description":"snippet"});
    let mut newer =
        json!({"source":"Lever","url":"https://example.com/2","posted_at":"2026-12-21"});
    let id = job_id(&older);
    let first = generate(
        std::slice::from_ref(&older),
        now,
        &Default::default(),
        false,
    )
    .unwrap();
    assert_eq!(first.data["jobs"][0]["first_seen"], "2026-12-18T00:00:00Z");
    assert_eq!(first.descriptions[&id], "full");
    // A row the previous run did not have keeps its real age when it was posted over 48 hours ago,
    // and an earlier run's wrongly new stamp is corrected.
    for seen in [
        [("job_other".to_owned(), "2026-12-01T00:00:00Z".to_owned())].into(),
        [(id.clone(), "2026-12-21T00:00:00Z".to_owned())].into(),
    ] {
        let returned = generate(std::slice::from_ref(&older), now, &seen, false).unwrap();
        assert_eq!(
            returned.data["jobs"][0]["first_seen"],
            "2026-12-18T00:00:00Z"
        );
    }
    let previous = [(id, "2026-12-19T00:00:00Z".to_owned())].into();
    let result = generate(
        &[older.clone(), newer.clone(), older],
        now,
        &previous,
        false,
    )
    .unwrap();
    assert_eq!(result.data["meta"]["total_jobs"], 2);
    assert_eq!(result.data["jobs"][1]["first_seen"], "2026-12-19T00:00:00Z");
    assert_eq!(
        result.data["jobs"][0]["first_seen"],
        "2026-12-22T01:02:03.456Z"
    );
    assert!(result.data["jobs"][1].get("description_html").is_none());
    newer["near_miss"] = json!({"reasons":["level_iii_plus","invalid"]});
    let extended = generate(&[newer], now, &previous, true).unwrap();
    assert_eq!(extended.data["meta"]["reasons"]["level_iii_plus"], 1);
    assert!(extended.data["jobs"][0].get("description").is_none());
    assert!(generate(&[json!({"url":"http://localhost"})], now, &previous, false).is_err());
}

#[test]
fn feeds_use_discovery_order_and_strict_facets() {
    let jobs = json!([
    {"title":"Remote Hybrid","first_seen":"2026-11-01","posted_at":"2026-12-15","job_id":"a"},
    {"title":"QA & Dev\u{0001}","location":"Remote","first_seen":"2026-12-01","job_id":"b","flags":{"no_sponsorship":false,"us_citizenship_required":false}}
    ]);
    let feeds = ngj_core::rss::render(
        jobs.as_array().unwrap(),
        "2026-12-22T00:00:00Z".parse().unwrap(),
        "https://example.com",
    );
    let all = &feeds["feed.xml"];
    assert!(all.find("QA &amp; Dev at").unwrap() < all.find("Remote Hybrid").unwrap());
    for key in ["feeds/remote.xml", "feeds/no-visa-restriction.xml"] {
        assert_eq!(feeds[key].matches("<item>").count(), 1);
        assert!(feeds[key].contains("QA &amp; Dev at"));
    }
    assert!(!feeds["feeds/software-engineering.xml"].contains("<item>"));
}

#[test]
fn history_replaces_today_preserves_ties_and_rejects_corruption() {
    use ngj_core::history::merge;
    let now = "2026-12-22T01:02:03Z".parse().unwrap();
    let rows = [
        json!({"company":"Z","category":{"id":"sales"}}),
        json!({"company":"A"}),
    ];
    let old =
        json!({"snapshots":[{"date":"2026-01-01"},{"date":"2026-12-21"},{"date":"2026-12-22"}]});
    let next = merge(&old, &rows, now).unwrap();
    assert_eq!(next["meta"]["total_snapshots"], 2);
    assert_eq!(next["snapshots"][1]["top_companies"][0]["company"], "Z");
    assert_eq!(next["snapshots"][1]["categories"]["sales"], 1);
    assert!(merge(&json!({"snapshots":[{}]}), &rows, now).is_err());
}

#[test]
fn readme_preserves_template_and_rejects_ambiguous_or_inconsistent_input() {
    use ngj_core::readme::render;
    let template = include_str!("../../README.md");
    let config: Value = yaml_serde::from_str(include_str!("../../config.yml")).unwrap();
    let mut data = json!({
        "meta":{"generated_at":"2026-12-22T01:00:00Z","total_jobs":2,"categories":[{"id":"other","name":"Other","count":2}]},
        "jobs":[{"company":"A | B","title":"<!-- CATEGORY-LISTINGS:END --> www.example.com","category":{"id":"other"},"url":"http://localhost/","posted_at":"2026-12-21T01:00:00Z"},
        {"category":{"id":"other"},"title":"closed listing","is_closed":true}]
    });
    let output = render(template, &data, &config).unwrap();
    assert!(output.contains(
        r"A / B | &lt;!-- CATEGORY-LISTINGS:END --&gt; www\.example.com | — | 1 day ago | — |"
    ));
    assert!(!output.contains("closed listing"));
    assert_eq!(render(&output, &data, &config).unwrap(), output);
    assert!(
        render(
            &format!("{template}<!-- CATEGORY-LISTINGS:END -->"),
            &data,
            &config
        )
        .is_err()
    );
    data["meta"]["categories"][0]["count"] = json!(1);
    assert!(render(template, &data, &config).is_err());
}
