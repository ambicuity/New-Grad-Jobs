//! Local migration of job board logic shared by the scraper and site.
#[cfg(not(target_arch = "wasm32"))]
pub mod boards;
#[cfg(not(target_arch = "wasm32"))]
pub mod publish;
mod signals;
pub use signals::{Matcher, Mode};

/// First hexadecimal digit after the job ID prefix, shared with the browser.
#[cfg_attr(target_arch = "wasm32", wasm_bindgen::prelude::wasm_bindgen)]
pub fn description_shard(id: &str) -> Option<char> {
    let key = id.strip_prefix("job_")?.chars().next()?;
    key.is_ascii_hexdigit().then(|| key.to_ascii_lowercase())
}

#[cfg(not(target_arch = "wasm32"))]
mod adp;
#[cfg(not(target_arch = "wasm32"))]
mod ashby;
#[cfg(not(target_arch = "wasm32"))]
mod careers;
#[cfg(not(target_arch = "wasm32"))]
mod corpus;
#[cfg(not(target_arch = "wasm32"))]
pub mod dedup;
#[cfg(not(target_arch = "wasm32"))]
pub mod enrich;
pub mod explore;
#[cfg(not(target_arch = "wasm32"))]
pub mod filter;
pub mod geo;
#[cfg(not(target_arch = "wasm32"))]
mod google;
#[cfg(not(target_arch = "wasm32"))]
mod graphql;
#[cfg(not(target_arch = "wasm32"))]
pub mod health;
pub mod hiring;
#[cfg(not(target_arch = "wasm32"))]
pub mod history;
#[cfg(not(target_arch = "wasm32"))]
pub mod http;
#[cfg(not(target_arch = "wasm32"))]
pub mod identity;
#[cfg(not(target_arch = "wasm32"))]
mod indeed;
#[cfg(not(target_arch = "wasm32"))]
pub mod integrity;
#[cfg(not(target_arch = "wasm32"))]
mod locations;
#[cfg(not(target_arch = "wasm32"))]
mod oracle;
#[cfg(not(target_arch = "wasm32"))]
pub mod output;
#[cfg(not(target_arch = "wasm32"))]
pub mod paging;
#[cfg(not(target_arch = "wasm32"))]
mod paylocity;
#[cfg(not(target_arch = "wasm32"))]
pub mod readme;
#[cfg(not(target_arch = "wasm32"))]
mod rippling;
#[cfg(not(target_arch = "wasm32"))]
pub mod rss;
#[cfg(not(target_arch = "wasm32"))]
pub mod safety;
#[cfg(not(target_arch = "wasm32"))]
pub mod scrape;
#[cfg(not(target_arch = "wasm32"))]
pub mod seo;
#[cfg(not(target_arch = "wasm32"))]
pub mod smart;
#[cfg(not(target_arch = "wasm32"))]
mod ukg;
#[cfg(not(target_arch = "wasm32"))]
mod workable;
#[cfg(not(target_arch = "wasm32"))]
pub mod workday;
