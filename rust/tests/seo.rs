use ngj_core::{geo, seo};
use serde_json::json;

#[test]
fn locations_preserve_indiana_india_and_remote_country_scope() {
    assert_eq!(
        geo::facets(&geo::parse("Portland, OR or Remote, US"))["metros"][0]["label"],
        "Portland, OR"
    );
    let location = "Indianapolis, IN; Bengaluru, Karnataka, India | Remote - Canada";
    let parsed = geo::parse(location);
    assert_eq!(parsed["remoteCountries"], json!(["CA"]));
    assert_eq!(parsed["places"][0]["country"], "US");
    assert_eq!(parsed["places"][1]["country"], "IN");
    assert_eq!(
        geo::facets(&parsed)["metros"][1]["label"],
        "Bengaluru, India"
    );
    let offices = geo::parse(
        "GB - Edinburgh; Newcastle NSW 2300; IND-BLR-Divyasree Technopolis; Pittsburgh PA, 15212, 320 E N Ave.",
    );
    let filters = geo::facets(&offices);
    assert_eq!(filters["countries"], json!(["GB", "AU", "IN", "US"]));
    assert_eq!(filters["metros"][0]["label"], "Edinburgh, United Kingdom");
    assert_eq!(filters["metros"][1]["label"], "Newcastle, Australia");
    assert_eq!(filters["metros"][2]["label"], "Pittsburgh, PA");
    let india = geo::facets(&geo::parse(
        "Gurugram, HR; Pune, MH; Chennai, TN; Hyderabad, TG; Guwahati, AS; Indore, MP; Ranchi, Jharkhand",
    ));
    assert_eq!(india["countries"], json!(["IN"]));
    assert_eq!(india["metros"].as_array().unwrap().len(), 7);
    let mixed = geo::facets(&geo::parse(
        "Nashville, TN; Hyderabad, Pakistan; Sydney New South Wales Australia, Australia",
    ));
    assert_eq!(mixed["countries"], json!(["US", "PK", "AU"]));
    assert_eq!(mixed["metros"][2]["label"], "Sydney, Australia");
    let campus = geo::parse("Beth Israel Deaconess Hospital Plymouth, United States of America");
    assert_eq!(campus["places"], json!([{"country":"US"}]));
    let field = geo::parse(
        "WY, Working at Home - Wyoming; US-IA Field Based; OTHER, MA, United States; Work from Home-MA; Teleworker US",
    );
    assert_eq!(field["places"][0], json!({"country":"US","region":"WY"}));
    assert_eq!(geo::facets(&field), json!({"countries":["US"],"metros":[]}));
    let sites = geo::facets(&geo::parse(
        "PICKLE RESEARCH CAMPUS; Cleveland Clinic Main Campus; Harlow, Essex; Main Campus",
    ));
    assert_eq!(sites["countries"], json!(["US", "GB"]));
    assert_eq!(sites["metros"].as_array().unwrap().len(), 1);
    assert_eq!(sites["metros"][0]["label"], "Harlow, United Kingdom");
    let addresses = geo::facets(&geo::parse(
        "Roseville, CA (N Roseville) 1207; GB.Glasgow.2 Atlantic Square; Sydney CBD Area; IN-Karnataka-Bangalore; CA.ON.Pickering.1340 Pickering Parkway",
    ));
    assert_eq!(
        addresses["countries"],
        json!(["US", "GB", "AU", "IN", "CA"])
    );
    assert_eq!(addresses["metros"][3]["label"], "Bengaluru, India");
    let worksites = geo::facets(&geo::parse(
        "United States > Madison : 650 Forward Dr; New York New York United States; United States of America Ann Arbor Michigan; Charleston West Virginia United States; OCONUS-Australia-Alice Springs; RBG UK London",
    ));
    let labels = worksites["metros"]
        .as_array()
        .unwrap()
        .iter()
        .map(|m| m["label"].as_str().unwrap())
        .collect::<Vec<_>>();
    assert_eq!(
        labels,
        [
            "Madison, United States",
            "New York, NY",
            "Ann Arbor, MI",
            "Charleston, WV",
            "Alice Springs, Australia",
            "London, United Kingdom",
        ]
    );
    let ontario = geo::facets(&geo::parse("US-CA Ontario"));
    assert_eq!(ontario["countries"], json!(["US"]));
    assert_eq!(ontario["metros"][0]["label"], "Ontario, CA");
    let towns = geo::facets(&geo::parse(
        "North Wales, PA, United States; Ontario, CA, United States; New Brunswick, New Jersey, USA; US, Indianapolis, IN; Panama City, FL; Lebanon, OH",
    ));
    assert_eq!(towns["countries"], json!(["US"]));
    assert_eq!(towns["metros"][1]["label"], "Ontario, CA");
    assert_eq!(towns["metros"][2]["label"], "New Brunswick, NJ");
    assert_eq!(
        geo::facets(&geo::parse(
            "Cardiff, Wales, United Kingdom; Panama City, Panama; Sydney, South New Wales, Australia; Auckland, Australia & New Zealand, New Zealand"
        ))["countries"],
        json!(["GB", "PA", "AU", "NZ"])
    );
    let offices = geo::facets(&geo::parse(
        "SSC Irving TX; Watford, HER WD17 1TX; Melbourne 161 Collins Street Level 5; IND.Pune; FL-Miami",
    ));
    assert_eq!(offices["countries"], json!(["US", "GB", "AU", "IN"]));
    assert_eq!(offices["metros"][4]["label"], "Miami, FL");
    assert_eq!(
        geo::facets(&geo::parse("Amsterdam, NH; New Britain, CT"))["countries"],
        json!(["NL", "US"])
    );
    let us = geo::parse("Melville, United States of America; Southampton; Manchester");
    assert_eq!(geo::facets(&us)["countries"], json!(["US"]));
    let metros = geo::facets(&geo::parse(
        "IND KA Bangalore - Cherry Hills; Gurgaon; Gurugram Haryana India; India,Maharashtra,Pune,411014; United Kingdom London; Southbank VIC, Australia; UK wide, UK, United Kingdom; Karnataka, India",
    ));
    let labels: Vec<_> = metros["metros"]
        .as_array()
        .unwrap()
        .iter()
        .map(|m| m["label"].as_str().unwrap())
        .collect();
    assert_eq!(
        labels,
        [
            "Bengaluru, India",
            "Gurugram, India",
            "Pune, India",
            "London, United Kingdom",
            "Southbank, Australia"
        ]
    );
    assert_eq!(
        geo::facets(&geo::parse(
            "Berlin, DE 10115; Sydney, NS; Melbourne, FL; Adelaide, SA"
        ))["countries"],
        json!(["DE", "CA", "US", "AU"])
    );
}
#[test]
fn page_escapes_untrusted_fields_and_omits_unsupported_claims() {
    let mut job = json!({"job_id":"job_aaa","company":"A & B","title":"Graduate </script>","location":"Remote","url":"javascript:alert(1)","posted_at":"2026-10-24"});
    let html = seo::render(&job, "", "https://example.com", None).unwrap();
    assert!(!html.contains("application/ld+json") && !html.contains("javascript:"));
    job["location"] = json!("Remote - Canada");
    let html = seo::render(
        &job,
        "Work type: Full-time &amp; more",
        "https://example.com",
        None,
    )
    .unwrap();
    assert!(html.contains("FULL_TIME") && html.contains("2026-12-23T00:00:00.000Z"));
    assert!(html.contains(r"Graduate \u003c/script\u003e"));
    assert!(!html.contains("baseSalary"));
    job["is_closed"] = json!(true);
    let html = seo::render(&job, "", "https://example.com", None).unwrap();
    assert!(html.contains("noindex") && !html.contains("application/ld+json"));
    job["job_id"] = json!("../bad");
    assert!(seo::render(&job, "", "https://example.com", None).is_none());
}
