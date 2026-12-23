//! Location parsing for browser filters and JobPosting addresses. The scraper's regional
//! inclusion rules are separate and must not decide what address is displayed.
use regex::Regex;
use serde_json::{Value, json};
use std::{
    collections::{HashMap, HashSet},
    sync::LazyLock,
};

static DATA: LazyLock<Value> =
    LazyLock::new(|| serde_json::from_str(include_str!("../../site/src/data/geo.json")).unwrap());
fn strings(v: &Value) -> impl Iterator<Item = &str> {
    v.as_array().unwrap().iter().filter_map(Value::as_str)
}
struct Vocabulary {
    aliases: HashMap<&'static str, &'static str>,
    names: HashMap<&'static str, &'static str>,
    cities: HashMap<&'static str, &'static str>,
    countries: Regex,
    india: Regex,
    india_city: Regex,
}
static WORDS: LazyLock<Vocabulary> = LazyLock::new(|| {
    let mut aliases = HashMap::new();
    let mut names = HashMap::new();
    let mut patterns = vec![];
    for row in DATA["countries"].as_array().unwrap() {
        let mut fields = strings(row);
        let code = fields.next().unwrap();
        names.insert(code, fields.next().unwrap());
        for alias in fields {
            aliases.insert(alias, code);
            if alias.encode_utf16().count() > 3 || alias.contains('.') {
                patterns.push(alias);
            }
        }
    }
    patterns.sort_by_key(|s| std::cmp::Reverse(s.encode_utf16().count()));
    let alternatives = patterns
        .into_iter()
        .map(regex::escape)
        .collect::<Vec<_>>()
        .join("|");
    let cities = DATA["cities"]
        .as_object()
        .unwrap()
        .iter()
        .flat_map(|(code, list)| strings(list).map(move |s| (s, code.as_str())))
        .collect();
    let place_pattern = |keys: &[&str]| {
        let names = keys
            .iter()
            .flat_map(|key| strings(&DATA[*key]))
            .map(regex::escape)
            .collect::<Vec<_>>()
            .join("|");
        Regex::new(&format!("(?i)(^|[^a-z])({names})($|[^a-z])")).unwrap()
    };
    Vocabulary {
        names,
        aliases,
        cities,
        countries: Regex::new(&format!("(?i){alternatives}")).unwrap(),
        india: place_pattern(&["india", "indiaRegions"]),
        india_city: place_pattern(&["india"]),
    }
});
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn country_names() -> impl Iterator<Item = &'static str> {
    WORDS.names.values().copied()
}
pub fn country_name(code: &str) -> &str {
    WORDS.names.get(code).copied().unwrap_or(code)
}
macro_rules! pattern {
    ($n:ident,$r:expr) => {
        static $n: LazyLock<Regex> = LazyLock::new(|| Regex::new($r).unwrap());
    };
}
pattern!(SPLIT, r"(?i)[;|•·/]|\s+or");
pattern!(REMOTE, r"(?i-u)\bremote\b");
pattern!(FRIENDLY, r"(?i-u)\bremote[- ]friendly\b");
pattern!(
    MODE,
    r"(?i-u)\b(remote|hybrid|on-?site|in[- ]office|flexible|friendly|hq|preferred|select locations|amer|apac|emea|latam)\b"
);
pattern!(COUNT, r"\s*\(\d+\)$");
pattern!(ZIP, r"^(.+?)(?:,\s*|\s+)([A-Z]{2})[ ,]+[0-9]{5}(?-u:\b)");
pattern!(
    AU_STATE,
    r"^(.+?)(?:,\s*|\s+)(NSW|QLD|VIC|TAS|ACT)(?: [0-9]{4})?$"
);
pattern!(SITE, r"^(USA?|CA)[. -]([A-Z]{2})[. -](.+)$");
pattern!(STREET, r"\.\S|\s+-\s+|\s+[0-9]|-[A-Z]*[0-9]|~");
pattern!(DOTTED, r"^(GB|IND?|AU)\.([^.]+)");
pattern!(UK_SITE, r"^GBR? (?:[A-Z]{3} )?([A-Z][a-z].*)$");
pattern!(
    UK_POSTCODE,
    r"^([^,]+), [A-Z]{3} [A-Z]{1,2}[0-9][A-Z0-9]? [0-9][A-Z]{2}$"
);
pattern!(STATE_CITY, r"^([A-Z]{2})-([A-Z][a-z].*)$");
pattern!(
    CITY_STATE,
    r"^(?:SSC )?([A-Z][a-z'.-]+(?: [A-Z][a-z'.-]+)*) ([A-Z]{2})$"
);
pattern!(BRANCH, r"^([A-Z]{2})[0-9]{2} - (.+)$");
pattern!(
    STORE,
    r"^(.+?),\s*([A-Z]{2}) (?:\([^)]+\)(?: [0-9]{4}| - .+)?|[0-9]{4})$"
);
pattern!(
    CITY_SITE,
    r"(?i)^([^,]+?) (?:Campus|Office|CBD(?: Area)?|United Kingdom|[0-9]+ .+)$"
);
pattern!(PREFIX, r"^(?:OC-)?(AUS?|GBR?|UK|IND)-([A-Za-z])");
pattern!(SUFFIX, r"\s+\((GBR?|AUS?)\)(?: - .+)?$");
pattern!(REGION_ABBR, r"\s+\(([A-Z]{2})\)");
pattern!(PARENS, r"\(([^)]*)\)");
pattern!(DELIM, r"\s*,\s*|\s+-\s+|:\s*");
pattern!(US, r"(?i)^(USA|United States)\s*[-,]");
pattern!(US_STREET, r"^United States > ([^:>,]+?)\s*:");
pattern!(
    US_OFFICE,
    concat!(
        r"^United States of America ([A-Za-z.' -]+)$|",
        r"^([A-Za-z.' -]+) United States(?: of America)?(?:, United States(?: of America)?)?$"
    )
);
pattern!(
    IGNORE,
    r"(?i-u)\b(new mexico|new jersey|jersey city|new england|new britain|beth israel)\b"
);
pattern!(
    FACILITY,
    r"(?i-u)\b(campus|hospital|clinic|medical cent(?:er|re)|university|beth israel|office)\b"
);
pattern!(AMBIGUOUS_BRANCH, r"(?i)^(manchester|southampton)$");
pattern!(SHORT, r"(?-u)\b(USA|US|UK|UAE)\b");
pattern!(MARKED, r"(^|[^A-Za-z])IN($|[^A-Za-z])");
pattern!(AU_STATE_ONLY, r"(?i)^(NSW|QLD|VIC|TAS|ACT|Victoria)$");
pattern!(
    AU_STATE_SUFFIX,
    concat!(
        r"(?i)\s+(NSW|QLD|VIC|TAS|ACT|Victoria|New South Wales|Queensland|Tasmania|",
        r"Western Australia|South Australia|Australian Capital Territory|Northern Territory)( Australia)?$"
    )
);
pattern!(
    UK_COUNTRY,
    r"(?i)^(UK|United Kingdom)[ -]+|\s+United Kingdom$"
);
pattern!(
    NON_LOCAL,
    concat!(
        r"(?i)^(international|(scotland )?(wide|offsite)|all|other|unspecified|nationwide|statewide|",
        r"travel required|virtual|field[ -]based|work(ing)? (at|from) home|teleworker( US)?)$"
    )
);
pattern!(
    NON_CITY,
    r"(?i)[0-9~]|^(global|worldwide|multiple locations|locations?|anywhere|various)$"
);

fn code(s: &str) -> bool {
    s.len() == 2 && s.bytes().all(|c| c.is_ascii_uppercase())
}
type Region = (&'static str, &'static str);

// Preserve the exact uppercase abbreviation rule. Full names are case-insensitive.
static REGIONS: LazyLock<HashMap<&'static str, Region>> = LazyLock::new(|| {
    let mut regions = HashMap::new();
    for (key, country) in [("states", "US"), ("provinces", "CA")] {
        for (abbr, name) in DATA[key].as_object().unwrap() {
            let entry = (abbr.as_str(), country);
            regions.entry(abbr.as_str()).or_insert(entry);
            regions.entry(name.as_str().unwrap()).or_insert(entry);
        }
    }
    regions
});
fn region(s: &str) -> Option<Region> {
    REGIONS
        .get(s)
        .or_else(|| REGIONS.get(s.to_lowercase().as_str()))
        .copied()
}
fn us_office_tokens(segment: &str) -> Option<Vec<String>> {
    if let Some(street) = US_STREET.captures(segment) {
        return Some(tokens(&format!("{}, US", &street[1])));
    }
    let place = US_OFFICE.captures(segment)?;
    let city_state = place.get(1).or_else(|| place.get(2))?.as_str();
    // Start with the longest suffix, e.g. West Virginia before Virginia.
    for (i, _) in city_state.match_indices(' ') {
        if let Some((state, "US")) = region(&city_state[i + 1..]) {
            return Some(tokens(&format!("{state}, {}, US", &city_state[..i])));
        }
    }
    None
}
fn address_tokens(segment: &str) -> Vec<String> {
    if segment.contains("United States")
        && let Some(office) = us_office_tokens(segment)
    {
        return office;
    }
    // Country, region and city may be followed by a building or street.
    // Only accept the region when it belongs to the specified country.
    if let Some(site) = SITE.captures(segment) {
        let regions = if &site[1] == "CA" {
            "provinces"
        } else {
            "states"
        };
        if DATA[regions].get(&site[2]).is_some() {
            let city = STREET.split(&site[3]).next().unwrap_or_default();
            // Resolve the explicit region before city names like Ontario, CA.
            return tokens(&format!("{}, {city}, {}", &site[2], &site[1]));
        }
    }
    if let Some(office) = DOTTED.captures(segment) {
        let country = if office[1].starts_with("IN") {
            "India"
        } else {
            &office[1]
        };
        return tokens(&format!("{}, {country}", &office[2]));
    }
    if let Some(uk) = UK_SITE
        .captures(segment)
        .or_else(|| UK_POSTCODE.captures(segment))
    {
        return tokens(&format!("{}, GB", &uk[1]));
    }
    // CA and IN can also be countries. Only trust a bare prefix for a known US city.
    if let Some(site) = STATE_CITY.captures(segment)
        && DATA["states"].get(&site[1]).is_some()
        && WORDS.cities.get(site[2].to_lowercase().as_str()) == Some(&"US")
    {
        return tokens(&format!("{}, {}", &site[1], &site[2]));
    }
    if let Some(branch) = BRANCH.captures(segment)
        && DATA["states"].get(&branch[1]).is_some()
    {
        return tokens(&format!("{}, {}", &branch[2], &branch[1]));
    }
    if let Some(store) = STORE
        .captures(segment)
        .or_else(|| CITY_STATE.captures(segment))
        && DATA["states"].get(&store[2]).is_some()
    {
        return tokens(&format!("{}, {}", &store[1], &store[2]));
    }
    if let Some(zip) = ZIP.captures(segment)
        && DATA["states"].get(&zip[2]).is_some()
    {
        return tokens(&format!("{}, {}", &zip[1], &zip[2]));
    }
    if let Some(au) = AU_STATE.captures(segment) {
        return tokens(&format!("{}, AU", &au[1]));
    }
    if let Some(city) = CITY_SITE.captures(segment)
        && WORDS.cities.contains_key(city[1].to_lowercase().as_str())
    {
        return vec![city[1].to_owned()];
    }
    if let Some(place) = segment.strip_prefix("IN-")
        && WORDS.india.is_match(segment)
    {
        return tokens(&format!("IND, {place}"));
    }
    let no_count = COUNT.replace(segment, "");
    let prefixed = PREFIX.replace(&no_count, "$1, $2");
    tokens(&SUFFIX.replace(&prefixed, ", $1"))
}
fn tokens(segment: &str) -> Vec<String> {
    let separated = REGION_ABBR.replace_all(segment, ", $1");
    let expanded = PARENS.replace_all(&separated, " $1 ");
    // Match a hyphen after two lowercase letters and before an uppercase letter.
    let mut normalized = String::new();
    let bytes = expanded.as_bytes();
    for (i, c) in expanded.char_indices() {
        if c == '-'
            && i >= 2
            && bytes[i - 2..i].iter().all(u8::is_ascii_lowercase)
            && bytes.get(i + 1).is_some_and(u8::is_ascii_uppercase)
            && !["-on", "-upon", "-by", "-in", "-of"]
                .iter()
                .any(|p| expanded[..i].ends_with(p))
        {
            normalized.push(',');
        } else {
            normalized.push(c);
        }
    }
    DELIM
        .split(&normalized)
        .map(|t| {
            MODE.replace_all(t, " ")
                .trim_matches(['-', '–'])
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ")
        })
        .filter(|s| !s.is_empty())
        .collect()
}
fn has_us_state(parts: &[String]) -> bool {
    parts
        .iter()
        .any(|part| matches!(region(part), Some((_, "US"))))
}
fn infer(segment: &str, parts: &[String]) -> Option<&'static str> {
    if parts.len() == 1
        && let Some((&key, _)) = WORDS.names.get_key_value(parts[0].as_str())
    {
        return Some(key);
    }
    if US.is_match(segment) {
        return Some("US");
    }
    let first = parts.first().map_or(String::new(), |s| s.to_lowercase());
    if parts.len() == 2
        && code(&parts[1])
        && let Some(country) = DATA["cityRegions"]
            .get(&first)
            .and_then(|v| v.get(&parts[1]))
            .and_then(Value::as_str)
    {
        return Some(country);
    }
    if parts.len() > 1
        && let Some(&suffix) = WORDS.aliases.get(parts.last()?.to_lowercase().as_str())
    {
        // Trust a corroborated country over words inside a town like North Wales, PA.
        if (suffix == "US" && has_us_state(parts))
            || WORDS.cities.get(first.as_str()) == Some(&suffix)
        {
            return Some(suffix);
        }
    }
    let clean = IGNORE.replace_all(segment, " ");
    for m in WORDS.countries.find_iter(&clean) {
        if clean
            .as_bytes()
            .get(m.start().wrapping_sub(1))
            .is_some_and(u8::is_ascii_alphabetic)
            || clean
                .as_bytes()
                .get(m.end())
                .is_some_and(u8::is_ascii_alphabetic)
        {
            continue;
        }
        let key = m.as_str().to_lowercase();
        if key == "georgia" && parts.len() > 1 && WORDS.cities.get(first.as_str()) != Some(&"GE") {
            continue;
        }
        if let Some(&c) = WORDS.aliases.get(key.as_str()) {
            return Some(c);
        }
    }
    if let Some(m) = SHORT.find(segment) {
        return WORDS
            .aliases
            .get(m.as_str().to_lowercase().as_str())
            .copied();
    }
    let last = parts.last()?.as_str();
    if parts[0] == "IND" && parts.len() > 1 {
        return Some("IN");
    }
    for code in [parts[0].as_str(), last] {
        match code {
            "GB" | "GBR" => return Some("GB"),
            "AU" | "AUS" => return Some("AU"),
            _ => {}
        }
    }
    let (&key, _) = WORDS.names.get_key_value(last)?;
    (WORDS.cities.get(first.as_str()) == Some(&key) || region(last).is_none()).then_some(key)
}
fn segment(s: &str, primary_us: bool) -> (bool, Value) {
    let remote = REMOTE.is_match(s) && !FRIENDLY.is_match(s);
    let key = s.to_lowercase();
    if let Some(site) = DATA["knownSites"].get(&key) {
        return (remote, site.clone());
    }
    if let Some(country) = WORDS.aliases.get(key.as_str()) {
        return (remote, json!({"country":country}));
    }
    let parts = address_tokens(s);
    let mut country = infer(s, &parts);
    let codes: Vec<_> = parts
        .iter()
        .filter(|p| code(p))
        .map(String::as_str)
        .collect();
    let trailing = country.is_none()
        && codes.last() == Some(&"IN")
        && codes.iter().any(|p| region(p).is_none());
    let other = parts
        .iter()
        .any(|p| p != "IN" && !p.eq_ignore_ascii_case("indiana") && region(p).is_some());
    if trailing
        || (WORDS.india.is_match(s)
            && (country.is_none() || country == Some("IN"))
            && (country == Some("IN") || MARKED.is_match(s) || !other))
    {
        country = Some("IN");
    }
    let mut area = None;
    let mut local = None;
    for part in &parts {
        let tok = part.as_str();
        if let Some(c) = country {
            if c == tok || WORDS.aliases.get(tok.to_lowercase().as_str()) == Some(&c) {
                continue;
            }
            if c == "AU" && AU_STATE_ONLY.is_match(tok) {
                continue;
            }
            if !matches!(c, "US" | "CA") && code(tok) {
                continue;
            }
        }
        if area.is_none()
            && let Some((_, nation)) = region(tok)
            && !(nation == "CA" && country == Some("US") && tok.len() > 2 && has_us_state(&parts))
        {
            area = Some(tok);
            continue;
        }
        if local.is_none()
            && tok.encode_utf16().count() > 1
            && tok.chars().any(char::is_alphabetic)
            && !FACILITY.is_match(tok)
        {
            local = Some(tok);
        }
    }
    if let Some(r) = area
        && let Some((_, c)) = region(r)
    {
        if country.is_none() || country == Some("US") && c == "CA" {
            country = Some(c);
        }
        if r.len() > 2 && local.is_some_and(|t| code(t) && region(t).is_some()) {
            std::mem::swap(&mut local, &mut area);
        }
    }
    if country.is_none()
        && !(primary_us && AMBIGUOUS_BRANCH.is_match(s))
        && let Some(first) = parts.first()
    {
        country = WORDS.cities.get(first.to_lowercase().as_str()).copied();
    }
    if country == Some("IN") {
        if let Some(city) = WORDS.india_city.captures(s) {
            local = city.get(2).map(|m| m.as_str());
        } else if parts.first().is_some_and(|p| p == "IND")
            || local
                .is_some_and(|v| strings(&DATA["indiaRegions"]).any(|r| r.eq_ignore_ascii_case(v)))
        {
            local = None;
        }
    }
    if country == Some("SG") && local == Some("SGP") {
        local = Some("Singapore");
    }
    let mut out = json!({});
    if let Some(v) = local {
        let city = match country {
            Some("GB") => UK_COUNTRY.replace_all(v, ""),
            Some("AU") => AU_STATE_SUFFIX.replace(v, ""),
            _ => v.into(),
        };
        if !city.is_empty() && !NON_LOCAL.is_match(&city) {
            out["locality"] = json!(city);
        }
    }
    if let Some(v) = area {
        out["region"] = json!(v);
    }
    if let Some(v) = country {
        out["country"] = json!(v);
    }
    (remote, out)
}
pub fn parse(location: &str) -> Value {
    let mut places = vec![];
    let mut countries = vec![];
    let mut remote = false;
    let mut primary_us = None;
    let mut start = 0;
    for end in SPLIT
        .find_iter(location)
        .map(|m| (m.start(), m.end()))
        .chain(std::iter::once((location.len(), location.len())))
    {
        // Leave the space after the state code in "Portland, OR or Remote" for the next match.
        if location[end.0..end.1].starts_with(char::is_whitespace)
            && (location[..end.0].ends_with(',')
                || !location[end.1..].starts_with(char::is_whitespace))
        {
            continue;
        }
        let part = location[start..end.0].trim();
        start = end.1;
        if part.is_empty() {
            continue;
        }
        let (is_remote, place) = segment(part, primary_us.unwrap_or(false));
        primary_us.get_or_insert(place["country"] == "US");
        if is_remote {
            remote = true;
            if place["country"].is_string() && !countries.contains(&place["country"]) {
                countries.push(place["country"].clone());
            }
        } else if place["country"].is_string() || place["locality"].is_string() {
            places.push(place);
        }
    }
    json!({"remote":remote,"places":places,"remoteCountries":countries})
}

fn label(s: &str, country: &str) -> Option<String> {
    if s.is_empty() || code(s) || NON_CITY.is_match(s) {
        return None;
    }
    if country == "IN"
        && let Some(city) = DATA["indiaAliases"]
            .get(s.to_lowercase())
            .and_then(Value::as_str)
    {
        return Some(city.into());
    }
    if s != s.to_uppercase() && s != s.to_lowercase() {
        return Some(s.to_owned());
    }
    let mut first = true;
    let mut out = String::new();
    for c in s.to_lowercase().chars() {
        if first {
            out.extend(c.to_uppercase());
        } else {
            out.push(c);
        }
        first = c.is_whitespace() || c == '-';
    }
    Some(out)
}
pub fn facets(parsed: &Value) -> Value {
    let mut countries = vec![];
    let mut metros = vec![];
    let mut seen = HashSet::new();
    for place in parsed["places"].as_array().into_iter().flatten() {
        let Some(country) = place["country"].as_str() else {
            continue;
        };
        if !countries.contains(&country) {
            countries.push(country);
        }
        let Some(city) = place["locality"].as_str().and_then(|s| label(s, country)) else {
            continue;
        };
        let code = if matches!(country, "US" | "CA") {
            place["region"].as_str().and_then(region).map(|v| v.0)
        } else {
            None
        }
        .unwrap_or_else(|| country_name(country));
        let name = format!("{city}, {code}");
        if seen.insert(name.to_lowercase()) {
            metros.push(json!({"locality":city,"code":code,"label":name,"country":country}));
        }
    }
    for c in parsed["remoteCountries"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
    {
        if !countries.contains(&c) {
            countries.push(c);
        }
    }
    json!({"countries":countries,"metros":metros})
}
#[cfg_attr(target_arch = "wasm32", wasm_bindgen::prelude::wasm_bindgen)]
pub fn location_facets(raw: &str) -> String {
    facets(&parse(raw)).to_string()
}
