use ngj_core::scrape::run;
use serde_json::{Value, json};
fn config(source: &str, site: &str) -> Value {
    json!({"apis":{(source):{"countries":["United States"],"companies":[{"name":"A","url":site}]}},"filtering":{"max_age_days":30,"new_grad_signals":["engineer"],"level_signals":["I"],"strong_new_grad_signals":["campus"],"internship_signals":["intern"],"exclusion_signals":["senior"],"track_signals":["engineer"]}})
}
const NOW: &str = "2026-12-22T00:00:00Z";
#[test]
fn icims_api_skips_hidden_part_time_and_invalid_slugs() {
    let cfg = config("icims", "https://careers.example.com");
    let out=run(&cfg,&["icims:A"],NOW.parse().unwrap(),&|url:&str,_|{
 assert_eq!(url,"https://careers.example.com/api/jobs?page=1&limit=100&sortBy=posted_date&descending=true&country=United+States");
 Ok(json!({"jobs":[{"data":{"slug":"abc","title":"Engineer","posted_date":"2026-12-14","description":"Hello","responsibilities":"Build","city":"Dallas","state":"TX"}},{"data":{"slug":"x","title":"Engineer","employment_type":"PART_TIME"}},{"data":{"slug":"y","title":"Engineer","searchable":"false"}},{"data":{"slug":"../b","title":"Engineer"}}]}))
 }).unwrap();
    assert_eq!(out["raw_count"], 4);
    assert_eq!(out["unique_count"], 1);
    assert_eq!(out["jobs"][0]["description_html"], "Hello\nBuild");
}
#[test]
fn portal_checks_tenant_and_uses_trustworthy_dates() {
    let cfg = config("icims", "https://careers-acme.icims.com");
    let out=run(&cfg,&["icims:A"],NOW.parse().unwrap(),&|url:&str,_|{
 if url.contains("/jobs/search"){return Ok(json!(r#"<ul class="iCIMS_JobsTable"><li class="iCIMS_JobCardItem"><a class="iCIMS_Anchor" href="https://jobs-acme.icims.com/jobs/32/dev/job?x=1"><h3>Engineer</h3></a><span class="field-label">Locations</span><span title="US-TX-Dallas">USA</span><dl><dt>Posted Date</dt><dd>12/12/2026</dd></dl></li>
 <li class="iCIMS_JobCardItem"><a class="iCIMS_Anchor" href="https://jobs-other.icims.com/jobs/23/dev/job"><h3>Engineer</h3></a></li></ul> Page 1 of 1"#));}
 assert_eq!(url,"https://jobs-acme.icims.com/jobs/32/job?in_iframe=1");
 Ok(json!(r#"<script type="application/ld+json">[{"@type":"JobPosting","datePosted":"2019-01-01T00:00:13Z","description":"Build"}]</script>"#))
 }).unwrap();
    assert_eq!(out["raw_count"], 1);
    assert_eq!(out["jobs"][0]["location"], "Dallas, TX, United States");
    assert_eq!(out["jobs"][0]["posted_at"], "2026-12-12");
}
#[test]
fn successfactors_counts_all_rows_and_joins_duplicate_locations() {
    let cfg = config("successfactors", "https://jobs.example.com");
    let out=run(&cfg,&["successfactors:A"],NOW.parse().unwrap(),&|url:&str,_|{
 if url.ends_with("startrow=0"){return Ok(json!(r#"<div id="search-wrapper"><table><tr class="data-row"><td><a class="jobTitle-link" href="/job/Dev/123/">Engineer</a><span class="jobLocation">Boston, MA, US</span></td></tr><tr class="data-row"><td>Invalid</td></tr></table><li class="job-tile"><a class="jobTitle-link" href="/job/Dev/123/">Engineer</a><div id="t-section-location-value">London, ON, CA</div></li></div>"#));}
 if url.ends_with("startrow=3"){return Ok(json!(r#"<div id="search-wrapper"></div>"#));}
 assert_eq!(url,"https://jobs.example.com/job/Dev/123/");
 Ok(json!(r#"<meta content="Tue Dec 15 08:00:00 UTC 2026" itemprop="datePosted"><span class="jobdescription"><span>Build</span> APIs</span>"#))
 }).unwrap();
    assert_eq!(out["raw_count"], 1);
    assert_eq!(out["corpus"]["rows"][0][4], "2026-12-15");
    assert_eq!(
        out["jobs"][0]["location"],
        "Boston, MA, United States; London, ON, Canada"
    );
    assert_eq!(
        out["jobs"][0]["description_html"],
        "<span>Build</span> APIs"
    );
}
