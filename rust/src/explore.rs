//! One pass over the sorted Explore corpus for results and all five facet counts.
//! The UI retains the display records. Only dictionary IDs cross the Wasm boundary per row.
use crate::{Matcher, Mode};
use serde::Deserialize;
use std::{cell::OnceCell, collections::HashSet};

const TIER: u8 = 1;
const ROLE: u8 = 2;
const SOURCE: u8 = 4;
const COUNTRY: u8 = 8;
const METRO: u8 = 16;

#[derive(Deserialize)]
struct Location {
    text: u32,
    countries: Vec<u32>,
    // Each metro belongs to a specific office country.
    metros: Vec<(u32, u32)>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Query {
    include: Vec<String>,
    exclude: Vec<String>,
    terms: Vec<String>,
    cutoff: String,
    tiers: HashSet<u32>,
    roles: HashSet<u32>,
    sources: HashSet<u32>,
    countries: HashSet<u32>,
    metros: HashSet<u32>,
}

fn allows(set: &HashSet<u32>, id: u32) -> bool {
    set.is_empty() || set.contains(&id)
}

impl Location {
    // Removing the country filter also removes its constraint on the selected metro.
    fn matches(&self, q: &Query) -> OfficeMatch {
        let country =
            q.countries.is_empty() || self.countries.iter().any(|c| q.countries.contains(c));
        let mut any = q.metros.is_empty();
        let mut same = any;
        for &(c, m) in &self.metros {
            if q.metros.contains(&m) {
                any = true;
                same |= allows(&q.countries, c);
            }
        }
        OfficeMatch { country, any, same }
    }
}
struct OfficeMatch {
    country: bool,
    any: bool,
    same: bool,
}

struct Histogram {
    counts: Vec<u32>,
    seen: Vec<u32>,
}
impl Histogram {
    fn new(len: usize) -> Self {
        Self {
            counts: vec![0; len],
            seen: vec![],
        }
    }
    fn add(&mut self, id: u32) {
        let count = &mut self.counts[id as usize];
        if *count == 0 {
            self.seen.push(id);
        }
        *count += 1;
    }
    fn pairs(self) -> Vec<(u32, u32)> {
        self.seen
            .into_iter()
            .map(|id| (id, self.counts[id as usize]))
            .collect()
    }
}

// Title decisions only depend on the two word lists. Cache one set at a time
// across keystrokes and facet changes. A narrower date range may skip titles,
// so fill missing entries lazily when the range widens again.
struct TitleMatches {
    include: Vec<String>,
    exclude: Vec<String>,
    positive: Matcher,
    negative: Matcher,
    hits: Vec<Option<bool>>,
}

impl TitleMatches {
    fn matches(&mut self, id: u32, text: &str) -> bool {
        *self.hits[id as usize].get_or_insert_with(|| {
            (self.include.is_empty() || self.positive.matches(text)) && !self.negative.matches(text)
        })
    }
}

#[cfg_attr(target_arch = "wasm32", wasm_bindgen::prelude::wasm_bindgen)]
pub struct ExploreIndex {
    titles: Option<TitleMatches>,
    keys: Vec<String>,
    lowercase: OnceCell<Vec<String>>,
    locations: Vec<Location>,
    // tier, role, source, posted, company, title, location
    rows: Vec<u32>,
}

#[cfg_attr(target_arch = "wasm32", wasm_bindgen::prelude::wasm_bindgen)]
pub struct ExploreResult {
    indices: Vec<u32>,
    counts: String,
}
#[cfg_attr(target_arch = "wasm32", wasm_bindgen::prelude::wasm_bindgen)]
impl ExploreResult {
    pub fn take_indices(&mut self) -> Vec<u32> {
        std::mem::take(&mut self.indices)
    }
    pub fn take_counts(&mut self) -> String {
        std::mem::take(&mut self.counts)
    }
}

fn compile(mode: Mode, terms: &[String]) -> Result<Matcher, String> {
    Matcher::new(mode, &terms.iter().map(String::as_str).collect::<Vec<_>>())
        .map_err(|e| e.to_string())
}

#[cfg_attr(target_arch = "wasm32", wasm_bindgen::prelude::wasm_bindgen)]
impl ExploreIndex {
    #[cfg_attr(
        target_arch = "wasm32",
        wasm_bindgen::prelude::wasm_bindgen(constructor)
    )]
    pub fn new(dictionary: &str, offices: &str, rows: Vec<u32>) -> Result<Self, String> {
        let keys: Vec<String> = serde_json::from_str(dictionary).map_err(|e| e.to_string())?;
        let locations: Vec<Location> = serde_json::from_str(offices).map_err(|e| e.to_string())?;
        let invalid = |id: &u32| *id as usize >= keys.len();
        let (records, tail) = rows.as_chunks::<7>();
        if !tail.is_empty()
            || records.len() > u32::MAX as usize
            || records
                .iter()
                .any(|r| r[..6].iter().any(invalid) || r[6] as usize >= locations.len())
        {
            return Err("Invalid Explore row or dictionary reference".into());
        }
        if locations.iter().any(|l| {
            invalid(&l.text)
                || l.countries.iter().any(invalid)
                || l.metros.iter().any(|(c, m)| invalid(c) || invalid(m))
        }) {
            return Err("Invalid location reference".into());
        }
        Ok(Self {
            keys,
            lowercase: OnceCell::new(),
            titles: None,
            locations,
            rows,
        })
    }

    pub fn search(&mut self, request: &str) -> Result<ExploreResult, String> {
        let q: Query = serde_json::from_str(request).map_err(|e| e.to_string())?;
        if q.include.is_empty() && q.exclude.is_empty() {
            self.titles = None;
        } else if self
            .titles
            .as_ref()
            .is_none_or(|old| old.include != q.include || old.exclude != q.exclude)
        {
            self.titles = Some(TitleMatches {
                positive: compile(Mode::Explore, &q.include)?,
                negative: compile(Mode::Exclude, &q.exclude)?,
                include: q.include.clone(),
                exclude: q.exclude.clone(),
                hits: vec![None; self.keys.len()],
            });
        }
        let offices = self
            .locations
            .iter()
            .map(|l| l.matches(&q))
            .collect::<Vec<_>>();
        let [mut tiers, mut roles, mut sources, mut countries, mut metros] =
            std::array::from_fn(|_| Histogram::new(self.keys.len()));
        let mut indices = Vec::new();
        // Avoid a second copy of the text until the first free-text search.
        let lowercase = if q.terms.is_empty() {
            &[][..]
        } else {
            self.lowercase
                .get_or_init(|| self.keys.iter().map(|s| s.to_lowercase()).collect())
                .as_slice()
        };
        let key = |v: u32| &self.keys[v as usize];
        for (i, &[tier, role, source, posted, company, title, loc]) in
            self.rows.as_chunks::<7>().0.iter().enumerate()
        {
            if key(posted) < &q.cutoff {
                continue;
            }
            if self
                .titles
                .as_mut()
                .is_some_and(|cache| !cache.matches(title, key(title)))
            {
                continue;
            }
            let location = &self.locations[loc as usize];
            // Terms contain no whitespace, so none can straddle two fields.
            if !q.terms.iter().all(|t| {
                [company, title, location.text]
                    .iter()
                    .any(|&v| lowercase[v as usize].contains(t))
            }) {
                continue;
            }
            let office = &offices[loc as usize];
            let mut failed = 0;
            if !allows(&q.tiers, tier) {
                failed |= TIER;
            }
            if !allows(&q.roles, role) {
                failed |= ROLE;
            }
            if !allows(&q.sources, source) {
                failed |= SOURCE;
            }
            if !office.country {
                failed |= COUNTRY;
            }
            if !office.same {
                failed |= METRO;
            }
            if failed == 0 {
                indices.push(i as u32);
            }
            // An alternative chip is eligible when every other filter passes.
            if failed & !TIER == 0 {
                tiers.add(tier);
            }
            if failed & !ROLE == 0 {
                roles.add(role);
            }
            if failed & !SOURCE == 0 && !key(source).is_empty() {
                sources.add(source);
            }
            if failed & !(COUNTRY | METRO) == 0 && office.any {
                for &c in &location.countries {
                    countries.add(c);
                }
            }
            if failed & !METRO == 0 {
                for &(c, m) in &location.metros {
                    if allows(&q.countries, c) {
                        metros.add(m);
                    }
                }
            }
        }
        let counts = serde_json::to_string(&[
            tiers.pairs(),
            roles.pairs(),
            sources.pairs(),
            countries.pairs(),
            metros.pairs(),
        ])
        .map_err(|e| e.to_string())?;
        Ok(ExploreResult { indices, counts })
    }
}

#[test]
fn malformed_browser_records_never_reach_indexed_lookups() {
    let keys = r#"["remote"]"#;
    let office = r#"[{"text":0,"countries":[],"metros":[]}]"#;
    assert!(ExploreIndex::new(keys, office, vec![0; 6]).is_err());
    assert!(ExploreIndex::new(keys, office, vec![0, 0, 0, 0, 0, 1, 0]).is_err());
    assert!(ExploreIndex::new(keys, office, vec![0, 0, 0, 0, 0, 0, 1]).is_err());
    assert!(
        ExploreIndex::new(
            keys,
            r#"[{"text":0,"countries":[],"metros":[[0,1]]}]"#,
            vec![0; 7]
        )
        .is_err()
    );
}
