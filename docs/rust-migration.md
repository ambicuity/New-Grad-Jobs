# Rust migration and release checks

The default workflow runs the Python scraper and Vite site. The native `ngj` command can scrape configured boards, stage an export with a README copy and render the static pages. The hybrid build keeps React and JavaScript for startup and uses a Rust WebAssembly worker for Explore. The [operations runbook](operations.md) explains the optional, single-run site switch.

## Build and test

Use Rust 1.88 or newer, Node 22 and the project's Python virtual environment. Run commands from the repository root. To use a different checkout for the configuration and README, pass `--root REPOSITORY` before the command.

```sh
rustup component add clippy rustfmt rust-docs
rustup target add wasm32-unknown-unknown
cargo install wasm-bindgen-cli --version 0.2.130 --locked
(cd site && npm ci && npx playwright install chromium)
cargo build --manifest-path rust/Cargo.toml --locked --release --bin ngj --examples
rust/target/release/ngj --version
rust/target/release/ngj plan
make rust-ci
make rust-browser
make rust-parity
```

The plan reads `config.yml` without contacting employers. It distinguishes employer boards, search queries and fetch tasks. Google groups several queries into one task. Indeed runs one task per country and term.

- `make rust-test` runs formatting, Clippy and native tests with injected responses and fixed clocks.
- `make rust-web` compares the compiled Wasm module with JavaScript for title signals, description shards, location parsing, Hiring rows and sorting, Explore result order and all five facet counts.
- `make rust-ci` runs both checks and compares generated fixture pages with the existing renderers. `make rust-browser` checks the hybrid fixture site on loopback using desktop and mobile Chromium.
- `make rust-parity RUST_DATA=site/public` uses a complete saved export. The default uses the committed fixtures. It compares the provider registry, job identities, deduplication, worldwide and regional filtering, near-miss reasons, enrichment, README, feeds, public rows, description shards and static pages. Explore stores dates without times. For the recency check the replay restores the original time only when the source, URL and calendar day agree with a published row. The remaining rows use their compact fields in both languages.

When Python taxonomy or enrichment rules change, refresh the embedded data with `PYTHONPATH=scripts .venv/bin/python rust/rules.py`. After reviewing changes to shared site data, run `node rust/site-assets.mjs --write`. Rust and JavaScript share `site/src/data/geo.json`. Cargo embeds the guides, policies and guide clients at compile time.

## Scrape selected boards

Use a private temporary directory. A snapshot contains employer data and diagnostics. Quote selectors with spaces or a wildcard. The following example selects individual boards and writes only to temporary paths.

```sh
work=$(mktemp -d)
rust/target/release/ngj scrape lever:Palantir greenhouse:Affirm ashby:OpenAI \
  smartrecruiters:Afficiency workable:Credence rippling:Reserv > "$work/run.json" &&
rust/target/release/ngj stage "$work/first" < "$work/run.json" &&
rust/target/release/ngj verify "$work/first" &&
.venv/bin/python scripts/check_integrity.py "$work/first"
```

The HTTP client uses pooled connections, a host allowlist, retries and cooldowns. Up to 25 board workers rotate between providers, subject to provider limits. Workday boards sharing a host run serially. Results return to configuration order before deduplication.

`scrape` writes diagnostics and exits unsuccessfully if a board failed. Inspect `errors`, `sources` and `raw_source_counts` before replaying a partial snapshot. The health report covers the selected providers. A partial export can pass artifact integrity checks.

| Selector | Adapter behavior |
| --- | --- |
| `greenhouse:Affirm`, `lever:Palantir`, `ashby:OpenAI` | Normalize listings and hydrate selected Greenhouse jobs |
| `smartrecruiters:Afficiency`, `oracle_hcm:American Express` | Merge global and country pages in first-seen order |
| `workable:Credence`, `rippling:Reserv` | Merge location rows and fetch selected Rippling details |
| `adp:Arcarithm`, `paylocity:Concept Solutions`, `ukg:Aeroflow Health` | Read requisitions, embedded board data and paged search results |
| `workday:Adobe` | Search by keyword, retain partial results and resolve multi-location postings |
| `successfactors:Advanced Energy` | Parse result tables, tiles and selected detail pages |
| `icims:AMD`, `icims:Berkley` | Read employer JSON or classic portal HTML. Both have offline coverage. Live verification remains open |
| `google:*` | Run configured Google Careers terms and deduplicate by URL |
| `jobspy:Canada` | Query Indeed using an authorized `INDEED_API_KEY` supplied in the process environment. Retain the existing source label for job identity |
| `graphql:NAME` | Use a configured query, mappings and cursor pagination. Disabled in the repository configuration |

### Verify public providers

After building the examples, run `make rust-providers` to sample each public provider and both iCIMS formats. Each selection makes one live pass using the Rust HTTP client. Both adapters then replay the same responses in memory. The comparison checks raw counts, deduplicated IDs, every normalized field and row order. Missing responses, unused requests, empty boards and provider errors fail the command. It continues through the remaining selections so one outage cannot hide another. No export is published.

To check only the affected boards, select one employer by its exact configured name. Quote names with spaces and use `'google:*'` for the configured Google searches. The live comparison excludes credentialed sources.

```sh
PYTHONPATH=scripts .venv/bin/python rust/reference.py --live 'workday:Adobe' 'lever:Palantir'
PYTHONPATH=scripts .venv/bin/python rust/reference.py --live 'icims:AMD' 'icims:Berkley'
```

To compare existing recordings without network access, put their directory in `recordings`.

```sh
PYTHONPATH=scripts .venv/bin/python rust/reference.py --recordings "$recordings"/*.json
```

Each file contains a `selector`, a `config` with that employer and the filtering rules, and an array of `calls`. Each call supplies the request `url`, the JSON POST `body` or null for GET, and a successful response `value` as JSON or an HTML string. The check pairs requests by URL and body, allowing independent requests to arrive in any order. Record only public data. Keep cookies, headers, credentials and recorded files out of Git.

## Stage a complete run

Start with a previous export from the same board. For a Python deployment, put its matching `jobs-index.json`, `health.json` and the corresponding repository revision's `data/market-history.json` together in one directory. Set `previous` to that directory. Use a new output path on every attempt.

```sh
work=$(mktemp -d)
rust/target/release/ngj run "$work/candidate" "$previous" &&
rust/target/release/ngj verify "$work/candidate" &&
.venv/bin/python scripts/check_integrity.py "$work/candidate"
```

`run` selects every configured source. It checks for the Indeed credential before sending requests. Review the resulting health report even when the guards pass. For separate capture and replay, use `ngj scrape --all` and `ngj stage --require-all NEW_DIR PREVIOUS_DIR < snapshot.json`. Full staging checks the configuration digest, provider order, task totals and configured units. Both paths render a new README beside the export and preserve the original checkout.

For a second diagnostic run over the same selection use `ngj stage NEW_DIR PREVIOUS_DIR < snapshot.json`. It checks source errors against summaries, raw and deduplicated counts, corpus totals and both public tiers. It reads prior IDs from the index or full jobs file and source counts from health or a local counts file. Duplicate IDs, bad first-seen timestamps and conflicting totals stop the export. On a first run, posting dates supply first-seen values where available. Later runs carry forward timestamps and daily history.

Empty exports, drops above 40% and a fetched source falling from over 100 jobs to zero fail the guard. When Workday searches return HTTP 429, the same 40% limit applies to open curated jobs from those exact employers if they supplied over 100 combined in the previous export. This catches regional losses that the worldwide total can hide.

After inspecting an outage, an operator can set `NGJ_RECOVER_OUTAGE=1` for a single invocation. Only Rippling and iCIMS qualify, with zero raw and normalized jobs and HTTP 403, timeout or connection failures for **every** configured employer. Parser errors disqualify recovery. Actual zeros remain in health and the next baseline. A failed disk write can leave an incomplete directory. Discard it and retry with a fresh path.

To inspect README changes alone, render a copy. The export timestamp drives the update line and relative ages. The renderer validates category counts and listing markers. The parity check compares every byte with Python, including the sponsor text.

```sh
preview=$(mktemp -d)
rust/target/release/ngj readme site/public/jobs.json < README.md > "$preview/README.md"
```

## Build and verify the site

`ngj verify DATA_DIR` checks a saved export or built site without changing it. It reconstructs both job lists using the recorded dates and first-seen times, checks the entire browser index, verifies all 16 description shards, checks Explore links and tier counts, reconciles health totals and compares RSS content with the curated jobs. Set `NGJ_SITE_URL` to the original site URL when verifying feeds for another domain. The small browser fixtures omit feeds and intentionally use independent samples for different views. Use `make rust-ci` for those fixtures.

For static pages alone, use `ngj seo DATA_DIR NEW_DIR`. For a fixture preview including the interactive app, use `node site/scripts/build-rust.mjs site/test/fixtures`. For a complete release use a full export with feeds.

```sh
preview=$(mktemp -d)
make rust-release RUST_DATA=site/public RUST_DIST="$preview/dist"
```

The release command checks the input, builds in a new directory and runs `make rust-verify` on that exact directory. The Python and Rust validators run on both directories. Release checks also cover the README comparison, compressed data, the custom domain, contributor roster, worker linkage, Wasm validity, licenses and homepage CSP. They compare job pages, landing pages, guides, policies, About, Sponsor, structured data, prerendered links, sitemap and discovery files. Missing reach metrics display as “not reported”. Closed jobs retain a noindex page and stay off the homepage list and sitemap. Only public assets enter the build. README copies, history and raw counts stay out of it.

### Measure responsiveness

Use a complete local dataset with postings matching the search terms. The script serves each build on loopback with identical plain JSON, rotates the order over five Chromium trials and checks counts after each action. It also checks that the hybrid worker handled the final search. The medians include browser automation overhead. Compare results from the same machine and dataset.

```sh
bench=$(mktemp -d)
NGJ_RUST_WASM=0 node site/scripts/build-rust.mjs site/test/fixtures --out "$bench/js"
NGJ_RUST_WASM=hybrid node site/scripts/build-rust.mjs site/test/fixtures --out "$bench/hybrid"
NGJ_RUST_WASM=1 node site/scripts/build-rust.mjs site/test/fixtures --out "$bench/wasm"
node site/scripts/benchmark.mjs site/public "JavaScript=$bench/js" "Hybrid=$bench/hybrid" "Wasm=$bench/wasm"
```

Local medians in milliseconds on 2026-12-23 with Chromium 153.0.8010.12 at 1440 × 900, using 15,018 board jobs and 251,506 Explore postings.

| Build | Board startup | Explore startup | Longest Explore startup task | Include title | Exclude title | Tier filter | Text search |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| JavaScript | 263 | 1,074 | 131 | 39 | 48 | 82 | 32 |
| Hybrid | 263 | 1,077 | 131 | 42 | 43 | 65 | 16 |
| Main-thread Wasm | 325 | 1,252 | 209 | 44 | 56 | 65 | 17 |

On a second export with 11,027 board jobs and 177,014 Explore postings, both builds opened the board in 223 ms. Explore took 797 ms with JavaScript and 806 ms with hybrid. The hybrid worker again cut text search from 32 to 16 ms and tier filtering from 82 to 65 ms. Excluding a title took 29 ms with JavaScript and 52 ms with hybrid. Text search measures repeated queries once the worker is ready. Connection speed and device performance can change these results.

Hiring reuses location data within each download. Explore prepares rows in batches and cancels pending work when the user leaves. JavaScript renders the first list, applies title filters and provides a fallback if the worker fails. The worker handles text and facet searches once ready. Only the latest query can replace visible results. The experimental `NGJ_RUST_WASM=1` mode runs Wasm on the main thread and changes the homepage CSP. The hybrid release preserves the standard policy.

## Remaining production checks

1. Verify both iCIMS formats on reachable public hosts. Compare authorized Indeed results against Python, including location, pay, dates and descriptions. Keep GraphQL disabled until an actual source is configured.
2. Compare consecutive complete native runs, health reports, README copies and market history against the published baseline. Keep scheduled scraping on Python until these checks pass.
3. Run hosted CI and its manual release rehearsal. Validate a one-run hybrid deployment and rollback before changing the scheduled site build. See [operations](operations.md).
