//! Regional terms mirror scripts/ngj/locations.py. Order determines how ambiguous names resolve.
use regex::Regex;
use std::{collections::HashSet, sync::LazyLock};

pub(crate) const COUNTRIES_BY_CODE: [(&str, &str); 5] = [
    ("US", "United States"),
    ("CA", "Canada"),
    ("IN", "India"),
    ("GB", "United Kingdom"),
    ("AU", "Australia"),
];

const NORTH_AMERICA: &str = r"
alabama|alaska|arizona|arkansas|california|colorado|connecticut|delaware
florida|georgia|hawaii|idaho|illinois|indiana|iowa|kansas
kentucky|louisiana|maine|maryland|massachusetts|michigan|minnesota|mississippi
missouri|montana|nebraska|nevada|new hampshire|new jersey|new mexico|new york
north carolina|north dakota|ohio|oklahoma|oregon|pennsylvania|rhode island|south carolina
south dakota|tennessee|texas|utah|vermont|virginia|washington|west virginia
wisconsin|wyoming|district of columbia|puerto rico|new york|los angeles|chicago|houston
phoenix|philadelphia|san antonio|san diego|dallas|san jose|austin|jacksonville
fort worth|columbus|charlotte|san francisco|indianapolis|seattle|denver|boston
atlanta|miami|portland|las vegas|detroit|nashville|baltimore|milwaukee
raleigh|tampa|mountain view|palo alto|menlo park|redwood city|cupertino|santa clara
sunnyvale|bellevue|redmond|kirkland|irvine|nyc|bay area|ontario
pittsburgh|sacramento|minneapolis|cincinnati|oakland|silicon valley
akron general medical center|cleveland clinic administrative campus|cleveland clinic main campus|pickle research campus
quebec|british columbia|alberta|manitoba|saskatchewan|nova scotia|new brunswick|newfoundland
prince edward island|toronto|vancouver|montreal|montréal|ottawa|calgary|edmonton
winnipeg|quebec city|hamilton|kitchener|waterloo|victoria|london, ontario|london, on
london on
";
const APAC: &str = r"
bangalore|bengaluru|hyderabad|mumbai|delhi|pune|chennai
kolkata|gurgaon|gurugram|noida|ahmedabad|jaipur|kochi|thiruvananthapuram
coimbatore|indore|nagpur|lucknow|chandigarh|bhubaneswar|visakhapatnam|mysore
trivandrum|vadodara|gandhinagar|mohali|thane|bhopal|mysuru|nashik
ghaziabad|faridabad|secunderabad|surat|puducherry|pondicherry|vizag
mangalore|karnataka|maharashtra|telangana|tamil nadu|kerala|andhra pradesh|gujarat
rajasthan|west bengal|uttar pradesh|madhya pradesh|haryana|punjab|bihar|odisha
jharkhand|uttarakhand|guwahati|madurai|assam|goa|orissa|arunachal pradesh|chhattisgarh
himachal pradesh|manipur|meghalaya|mizoram|nagaland|sikkim|tripura
andaman and nicobar islands|dadra and nagar haveli|daman and diu|jammu and kashmir|ladakh|lakshadweep
sydney|melbourne|brisbane|adelaide|perth|canberra|gold coast
darwin|cairns|wollongong|geelong|townsville|ballarat|toowoomba|sunshine coast|hobart
queensland|tasmania|australian capital territory|northern territory|nsw|qld|vic|tas|au
";
const UK: &str = r"
london|manchester|edinburgh|glasgow|belfast|leeds|bristol|cardiff
nottingham|milton keynes|leicester|sheffield|newcastle upon tyne|bournemouth|southampton
basildon|stevenage|luton|poole
glenrothes, fife|harlow, essex|malvern, worcestershire
";
const FOREIGN: &str = r"
germany|deutschland|ireland|france|spain|portugal|italy|netherlands|belgium
luxembourg|switzerland|austria|poland|czechia|czech republic|slovakia|romania
hungary|bulgaria|serbia|croatia|greece|sweden|norway|denmark
finland|estonia|latvia|lithuania|ukraine|turkey|türkiye|israel
uae|united arab emirates|saudi arabia|egypt|nigeria|kenya|south africa|ghana
morocco|brazil|argentina|chile|colombia|mexico|costa rica|uruguay
latin america|latam|south america|central america
singapore|japan|china|hong kong|taiwan|south korea|korea|vietnam
thailand|malaysia|indonesia|philippines|pakistan|bangladesh|sri lanka
new zealand
";
const CITY: &str = r"
berlin|munich|münchen|hamburg|frankfurt|bogota|bogotá|medellin
medellín|lagos|warsaw|krakow|kraków|wroclaw|madrid|barcelona
lisbon|amsterdam|zurich|zürich|geneva|stockholm|copenhagen|oslo
helsinki|prague|bucharest|budapest|tel aviv|dubai|cairo|nairobi
sao paulo|são paulo|buenos aires|mexico city|guadalajara|tokyo|seoul|beijing
shanghai|shenzhen|taipei|manila|jakarta|bangkok|kuala lumpur
";
pub(crate) const CODES: &str = r"
al|ak|az|ar|ca|co|ct|de
fl|ga|hi|id|il|in|ia|ks
ky|la|me|md|ma|mi|mn|ms
mo|mt|ne|nv|nh|nj|nm|ny
nc|nd|oh|ok|or|pa|ri|sc
sd|tn|tx|ut|vt|va|wa|wv
wi|wy|dc|pr
";
static MODE: LazyLock<HashSet<&str>> = LazyLock::new(|| {
    "
100 all and anywhere distributed first flexible friendly from fully global globally home hybrid in
location locations multiple office on only onsite or preferred remote remotely required select site
the travel virtual wfh within work worldwide
"
    .split_whitespace()
    .collect()
});
fn terms(words: &str) -> Regex {
    let parts = words
        .trim()
        .split(['|', '\n'])
        .map(regex::escape)
        .collect::<Vec<_>>()
        .join("|");
    Regex::new(&format!(r"\b(?:{parts})(?:\W|$)")).unwrap()
}
static TARGETS: LazyLock<Regex> =
    LazyLock::new(|| terms(&[NORTH_AMERICA.trim(), APAC.trim(), UK.trim()].join("|")));
static APAC_REGION: LazyLock<Regex> = LazyLock::new(|| terms("apac|asia"));
static EMEA_REGION: LazyLock<Regex> = LazyLock::new(|| terms("emea|europe"));
static APAC_PLACES: LazyLock<Regex> = LazyLock::new(|| terms(APAC));
static EMEA_PLACES: LazyLock<Regex> = LazyLock::new(|| terms(UK));
static CITIES: LazyLock<Regex> = LazyLock::new(|| terms(CITY));
static COUNTRIES: LazyLock<Regex> = LazyLock::new(|| terms(FOREIGN));
static COUNTRY: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(concat!(
        r"\b(?:united\s+states|united\s+sates|u\.s\.a?\.?|usa|us|north\s+america|americas|amer|america|canada|india|",
        r"united\s+kingdom|great\s+britain|northern\s+ireland|england|scotland|wales|u\.k\.?|uk|gb|gbr|australia|aus)(?:\W|$)"
    )).unwrap()
});
static CODE: LazyLock<Regex> = LazyLock::new(|| {
    let codes = CODES.trim().replace('\n', "|");
    let provinces = "ab|bc|mb|nb|nl|ns|nt|nu|on|pe|qc|sk|yt";
    Regex::new(&format!(
        r"(?x)(?:^|,)\s*(?:{codes})\s*(?:$|,|\(|\d|-\s)|^(?:{codes})(?:\d{{2}})?\s+-\s|
        \b(?:{codes})[\x20,]+[0-9]{{5}}\b|^remote\s*-\s*(?:{codes})$|
        ^ca[.-](?:{provinces})[.-]|,\s*(?:{provinces}),\s*can$|
        ^ind[.-]|^in\.|[\x20,]act\s+[0-9]{{4}}$|
        ,\x20[a-z]{{3}}\x20[a-z]{{1,2}}[0-9][a-z0-9]?\x20[0-9][a-z]{{2}}$"
    ))
    .unwrap()
});
static COUNT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\d+\s+locations?$").unwrap());
static OR: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)\s+or\s+").unwrap());
static CITY_STATE: LazyLock<Regex> = LazyLock::new(|| {
    let codes = CODES.trim().replace('\n', "|").to_ascii_uppercase();
    Regex::new(&format!(
        r"^(?:SSC )?[A-Z][a-z'.-]+(?: [A-Z][a-z'.-]+)* (?:{codes})$"
    ))
    .unwrap()
});
fn segment(original: &str) -> bool {
    let lower = original.to_lowercase().replace('_', " ");
    let s = lower.as_str();
    if COUNTRY.find_iter(s).any(|m| {
        let before = &s[..m.start()];
        !before.ends_with('.')
            && (m.as_str() != "america"
                || !["south ", "latin ", "central "]
                    .iter()
                    .any(|p| before.ends_with(p)))
    }) {
        return true;
    }
    if COUNTRIES.find_iter(s).any(|m| {
        let before = &s[..m.start()];
        !before.ends_with('.') && !before.ends_with("new ")
    }) {
        return false;
    }
    let contains = |pattern: &Regex| pattern.find_iter(s).any(|m| !s[..m.start()].ends_with('.'));
    if contains(&APAC_REGION) {
        return contains(&APAC_PLACES);
    }
    if contains(&EMEA_REGION) {
        return contains(&EMEA_PLACES);
    }
    let mut words = s
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .peekable();
    if COUNT.is_match(s) || (words.peek().is_some() && words.all(|w| MODE.contains(w))) {
        return true;
    }
    contains(&TARGETS)
        || (!contains(&CITIES) && (CODE.is_match(s) || CITY_STATE.is_match(original)))
}
pub fn eligible(location: &str) -> bool {
    let mut any = false;
    for part in location.split([';', '|', '•', '·', '/', '\n']) {
        let mut start = 0;
        for m in OR.find_iter(part) {
            if part[..m.start()].ends_with(',') {
                continue;
            }
            let s = part[start..m.start()].trim();
            if !s.is_empty() {
                any = true;
                if segment(s) {
                    return true;
                }
            }
            start = m.end();
        }
        let s = part[start..].trim();
        if !s.is_empty() {
            any = true;
            if segment(s) {
                return true;
            }
        }
    }
    !any
}
