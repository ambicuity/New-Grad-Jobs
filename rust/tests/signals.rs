use ngj_core::{Matcher, Mode};
use serde_json::Value;

#[test]
fn matches_python_and_site_fixture() {
    let matrix: Value =
        serde_json::from_str(include_str!("../../site/test/fixtures/signal-parity.json")).unwrap();
    for (mode, terms, results) in [
        (Mode::NewGrad, "signals", "new_grad"),
        (Mode::Track, "signals", "track"),
        (Mode::Explore, "signals", "track"),
        (Mode::Exclude, "exclusions", "excluded"),
    ] {
        for (i, signal) in matrix[terms].as_array().unwrap().iter().enumerate() {
            let matcher = Matcher::new(mode, &[signal.as_str().unwrap()]).unwrap();
            for (j, title) in matrix["titles"].as_array().unwrap().iter().enumerate() {
                assert_eq!(
                    matcher.matches(title.as_str().unwrap()),
                    matrix[results][j][i],
                    "{mode:?} {signal} {title}"
                );
            }
        }
    }
}

#[test]
fn preserves_scraper_and_explore_differences() {
    let terms = ["jr", "network"];
    let scraper = Matcher::new(Mode::Track, &terms).unwrap();
    let site = Matcher::new(Mode::Explore, &terms).unwrap();
    for title in ["JR-2026", "jr# 123", "Jr 1", "Provider Network Analyst"] {
        assert!(!scraper.matches(title));
        assert!(site.matches(title));
    }
    for title in [
        "Jr. Developer",
        "Network Security Engineer",
        "JR-12 Jr Developer",
    ] {
        assert!(scraper.matches(title));
    }
    assert!(scraper.matches("NOC Engineer"));
    assert!(scraper.matches("Jrs"));
    assert!(!site.matches("NOC Engineer"));
}

#[test]
fn empty_literal_and_exception_cases() {
    assert!(
        !Matcher::new(Mode::Track, &[" "])
            .unwrap()
            .matches("anything")
    );
    let m = Matcher::new(Mode::Exclude, &["manager", "senior", "intern"]).unwrap();
    assert!(!m.matches("Associate Technical Project Managers"));
    assert!(m.matches("Senior Associate Product Manager"));
    assert!(m.matches("Internships"));
    let m = Matcher::new(Mode::NewGrad, &["a.*", "new grad", "2026", "I"]).unwrap();
    assert!(!m.matches("analyst 2026-12 I/O"));
    assert!(m.matches("A.*"));
    assert!(m.matches(" NEW\tGRAD"));
    assert!(m.matches("Engineer I/II"));
}
