use ngj_core::{readme, scrape};
use serde_json::{Value, json};
use std::{
    fs,
    process::{Command, Stdio},
};

#[test]
fn full_stage_requires_all_providers_and_keeps_generated_state_isolated() {
    let root = std::env::temp_dir().join(format!("ngj-stage-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    let template = include_str!("../../README.md");
    fs::write(root.join("README.md"), template).unwrap();
    let mut config = json!({
        "apis":{"greenhouse":{"companies":[{"name":"Example","url":"https://boards-api.greenhouse.io/v1/boards/example/jobs"}]}},
        "filtering":{"max_age_days":7,"worldwide":true,"new_grad_signals":["graduate"],"level_signals":["I"],
          "strong_new_grad_signals":["campus"],"internship_signals":["intern"],"exclusion_signals":["senior"],"track_signals":["engineer"]}
    });
    let save = |cfg: &Value| fs::write(root.join("config.yml"), cfg.to_string()).unwrap();
    save(&config);
    let mut snapshot = scrape::run(
        &config, &["greenhouse:*"], "2026-12-22T00:00:00Z".parse().unwrap(),
        &|url: &str, _| Ok(if url.ends_with("/jobs") {
            json!({"jobs":[{"id":1,"title":"Graduate Engineer","absolute_url":"https://example.com/job","first_published":"2026-12-21"}]})
        } else { json!({"content":"Example"}) }),
    ).unwrap();
    snapshot["run_duration_seconds"] = json!(0.1);
    fs::write(root.join("snapshot.json"), snapshot.to_string()).unwrap();
    let run = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_ngj"))
            .args(args)
            .current_dir(&root)
            .env_remove("INDEED_API_KEY")
            .env_remove("NGJ_RECOVER_OUTAGE")
            .env_remove("NGJ_SITE_URL")
            .stdin(Stdio::from(
                fs::File::open(root.join("snapshot.json")).unwrap(),
            ))
            .output()
            .unwrap()
    };
    assert!(run(&["stage", "previous"]).status.success());
    let full = ["stage", "--require-all", "candidate", "previous"];
    let mut invalid = snapshot.clone();
    invalid["run_duration_seconds"] = json!(-1);
    fs::write(root.join("snapshot.json"), invalid.to_string()).unwrap();
    let result = run(&full);
    assert!(!result.status.success());
    assert!(String::from_utf8_lossy(&result.stderr).contains("duration"));
    assert!(!root.join("candidate").exists());
    fs::write(root.join("snapshot.json"), snapshot.to_string()).unwrap();
    let result = run(&full);
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let jobs =
        serde_json::from_slice(&fs::read(root.join("candidate/jobs.json")).unwrap()).unwrap();
    let generated = fs::read_to_string(root.join("candidate/README.md")).unwrap();
    assert_eq!(generated, readme::render(template, &jobs, &config).unwrap());
    assert!(root.join("candidate/health.json").exists());
    let check = || run(&["verify", "candidate"]);
    let verified = check();
    assert!(
        verified.status.success(),
        "{}",
        String::from_utf8_lossy(&verified.stderr)
    );
    // Keep job IDs and file counts intact. Cross-file checks must catch a
    // stale title, a missing snippet and data copied from a different run.
    let shard = ngj_core::description_shard(jobs["jobs"][0]["job_id"].as_str().unwrap()).unwrap();
    let shard_path = format!("descriptions/{shard}.json");
    for (name, field, wrong) in [
        ("jobs-index.json", "/jobs/0/title", json!("Old job")),
        ("health.json", "/active_sources", json!(0)),
        (
            "corpus-index.json",
            "/rows/0/7",
            json!("https://example.com/other-job"),
        ),
        (
            "corpus-index.json",
            "/rows/0/7",
            json!("javascript:alert(0)"),
        ),
        (shard_path.as_str(), "", json!({})),
    ] {
        let path = root.join("candidate").join(name);
        let original = fs::read(&path).unwrap();
        let mut changed: Value = serde_json::from_slice(&original).unwrap();
        *changed.pointer_mut(field).unwrap() = wrong;
        fs::write(&path, changed.to_string()).unwrap();
        let rejected = check();
        assert!(!rejected.status.success(), "{name}");
        assert!(
            String::from_utf8_lossy(&rejected.stderr).contains(name),
            "{name}: {}",
            String::from_utf8_lossy(&rejected.stderr)
        );
        fs::write(&path, original).unwrap();
    }
    let feed = root.join("candidate/feed.xml");
    let original = fs::read_to_string(&feed).unwrap();
    // The Python exporter clocks the main feed separately from the slices.
    let earlier = original.replace(
        "<lastBuildDate>Tue, 22 Dec 2026 00:00:00",
        "<lastBuildDate>Mon, 21 Dec 2026 23:59:59",
    );
    assert_ne!(earlier, original);
    fs::write(&feed, earlier).unwrap();
    assert!(check().status.success());
    fs::write(&feed, original.replace("Graduate Engineer", "Old job")).unwrap();
    let rejected = check();
    assert!(!rejected.status.success());
    assert!(String::from_utf8_lossy(&rejected.stderr).contains("feed.xml"));
    fs::write(feed, original).unwrap();
    fs::write(root.join("candidate/feeds/obsolete.xml"), "<rss/>").unwrap();
    assert!(!check().status.success());
    assert!(!run(&full).status.success());
    assert_eq!(
        fs::read_to_string(root.join("README.md")).unwrap(),
        template
    );

    config["apis"]["jobspy"] = json!({"enabled":true,"sites":["indeed"],"search_terms":["graduate"],
        "countries":[{"code":"Canada","location":"Canada"}]});
    save(&config);
    for (args, reason) in [
        (
            &["stage", "--require-all", "incomplete", "previous"][..],
            "full configured source plan",
        ),
        (&["run", "incomplete", "previous"][..], "INDEED_API_KEY"),
    ] {
        let rejected = run(args);
        assert!(!rejected.status.success());
        assert!(String::from_utf8_lossy(&rejected.stderr).contains(reason));
        assert!(!root.join("incomplete").exists());
    }
    fs::remove_dir_all(root).unwrap();
}
