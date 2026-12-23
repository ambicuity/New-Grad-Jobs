//! Shared job title matching. Compile once per signal list, then reuse for every posting.
use regex::{Regex, RegexBuilder};
use std::sync::LazyLock;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen::prelude::wasm_bindgen)]
pub enum Mode {
    NewGrad,
    Track,
    /// Viewer-defined terms, without the scraper's jr and network exceptions.
    Explore,
    Exclude,
}

static LEVEL: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(?:[ivx]+|[le]\d)$").unwrap());
static EXCEPTIONS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\bassociate\s+(?:technical\s+)?(?:product|program|project)\s+managers?\b")
        .unwrap()
});

// Keep aligned with NETWORK_ENGINEERING_TITLE_PATTERN in ngj/taxonomy.py.
pub(crate) const NETWORK: &str = concat!(
    r"\b(?:network(?:ing)? engineer|network(?:ing)? (?:security|automation|performance) engineer|",
    r"network operations(?: center)? engineer|network ops engineer|netops engineer|noc engineer|",
    r"systems engineer\b\s*,\s*networks?|",
    r"network(?:ing)?\s+(?:infrastructure|services|platforms?|reliability|security)\s+",
    r"(?:engineer|engineering|operations|operator|specialist|technician|admin(?:istrator)?)|",
    r"(?:software|systems|data|platform|cloud|devops|site reliability|sre) engineer[^\n]*",
    r"\b(?:networking|network performance|network services|network platforms?|network reliability|network security))\b"
);

// Only existence matters, so we can consume boundary characters without lookaround.
const EDGE: &str = r"[^\p{L}\p{N}_]";
fn pattern(mode: Mode, term: &str) -> String {
    let words: Vec<_> = term.split_whitespace().map(regex::escape).collect();
    let body = words.join(r"\s+");
    let first = term.chars().next().unwrap();
    let last = term.chars().next_back().unwrap();
    let mut left = if first.is_alphanumeric() {
        format!("(?:^|{EDGE})")
    } else {
        String::new()
    };
    let mut right = if last.is_alphanumeric() {
        format!("(?:$|{EDGE})")
    } else {
        String::new()
    };
    let mut suffix = "";
    if mode == Mode::Exclude {
        if !left.is_empty() {
            left = "(?:^|[^a-z0-9])".into();
        }
        if !right.is_empty() {
            right = "(?:$|[^a-z0-9])".into();
        }
        if last.is_alphabetic() {
            suffix = if term == "intern" {
                "(?:s|ships?)?"
            } else {
                "s?"
            };
        }
    } else if LEVEL.is_match(words.last().unwrap()) {
        if words.len() == 1 {
            left = r"[\s(\-,\[]".into();
        }
        right = r"(?:$|[\s),\-|:;\]]|/(?:[ivx]+|[le]\d)\b)".into();
    } else if term.chars().all(|c| c.is_ascii_digit()) {
        left = r"(?:^|[^\p{L}\p{N}_#])".into();
        right = r"(?:$|[^\p{L}\p{N}_-]|-(?:$|\D))".into();
    } else if mode == Mode::Track && term == "network" {
        return NETWORK.into();
    } else if matches!(mode, Mode::Track | Mode::Explore) {
        if term
            .chars()
            .all(|c| c.is_whitespace() || c as u32 >= 0x2e80)
        {
            return body;
        }
        if last.is_alphabetic() {
            suffix = "(?:s|es|ing|ings|ers?|ed)?";
        }
    }
    if term == "jr" && matches!(mode, Mode::NewGrad | Mode::Track) {
        // A requisition number can follow an optional separator and whitespace.
        right = r"(?:$|[^\p{L}\p{N}_\s/#-]|(?:[-/#]\s*|\s+)(?:$|[^\s\d]))".into();
    }
    format!("{left}{body}{suffix}{right}")
}

#[cfg_attr(target_arch = "wasm32", wasm_bindgen::prelude::wasm_bindgen)]
pub struct Matcher {
    mode: Mode,
    regex: Option<Regex>,
}

impl Matcher {
    pub fn new(mode: Mode, terms: &[&str]) -> Result<Self, regex::Error> {
        let parts: Vec<_> = terms
            .iter()
            .map(|s| s.trim())
            .filter(|s| !s.is_empty())
            .map(|s| pattern(mode, &s.to_lowercase()))
            .collect();
        let regex = if parts.is_empty() {
            None
        } else {
            Some(
                RegexBuilder::new(&parts.join("|"))
                    .case_insensitive(true)
                    // The configured track list thrashes the default Unicode DFA cache.
                    .dfa_size_limit(16 * 1024 * 1024)
                    .build()?,
            )
        };
        Ok(Self { mode, regex })
    }
}

#[cfg_attr(target_arch = "wasm32", wasm_bindgen::prelude::wasm_bindgen)]
impl Matcher {
    #[cfg(target_arch = "wasm32")]
    #[wasm_bindgen::prelude::wasm_bindgen(constructor)]
    pub fn from_js(mode: Mode, terms: Vec<String>) -> Result<Matcher, String> {
        let terms = terms.iter().map(String::as_str).collect::<Vec<_>>();
        Self::new(mode, &terms).map_err(|e| e.to_string())
    }

    pub fn matches(&self, title: &str) -> bool {
        let Some(regex) = &self.regex else {
            return false;
        };
        match self.mode {
            Mode::Exclude => regex.is_match(&EXCEPTIONS.replace_all(title, " ")),
            Mode::NewGrad
                if ["nan", "none"]
                    .iter()
                    .any(|s| title.trim().eq_ignore_ascii_case(s)) =>
            {
                false
            }
            _ => regex.is_match(title),
        }
    }
}
