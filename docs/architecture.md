# How New Grad Jobs works

GitHub Actions refreshes a static job board. The scraper builds a snapshot, Vite turns it into pages and GitHub Pages serves the result. A page view never calls an employer API. Search and saved jobs run in the browser.

See the [operations runbook](operations.md) for recovery and the [Rust migration](rust-migration.md) for the local replacement work.

## From employer boards to listings

1. The CLI in `scripts/update_jobs.py` calls `ngj.pipeline`. Settings come from `config.yml` and environment overrides. The registry determines which sources are enabled. Check the [removal history](removed-companies.md) before restoring a board.
2. Source adapters fetch concurrently through `ngj.http`. Pooled sessions, retries, domain limits and 403 cooldowns are shared. Each adapter returns jobs, a raw count and per-company errors. A blocked company can degrade a run without erasing successful results.
3. `scripts/contracts.py` derives a stable ID from the source and canonical URL, falling back to company, title and location when necessary. Tracking parameters do not change identity. Deduplication keeps the first occurrence and then compares company, title and compatible locations across sources. Direct employer postings take priority over aggregators.
4. `ngj.filters` checks exclusions, employment type, early-career signals and role relevance. It rejects postings beyond the maximum near-miss age. Internships, level III or above, location and age can each add a near-miss reason. A widened search must allow every reason for a posting.
5. After filtering, Greenhouse detail requests supply full descriptions for surviving roles. Enrichment derives categories, company tiers, compensation and flags. Public links pass the URL safety check. Previously seen IDs retain their first-seen timestamps.

## Location coverage

The default scrape is worldwide. With `filtering.worldwide: false`, the target
countries are the US, Canada, India, the UK and Australia. A listing can match
more than one country. Count each job once within a country and use distinct
job IDs for totals across countries.

Hiring filters open jobs from `jobs-index.json`. Explore filters all rows in
`corpus-index.json`. Compare snapshots with the same version of
`locationFacets` so a correction to a place name doesn't look like a new job.
Country links use `?country=US`, `?country=AU`, `?country=GB` or `?country=IN`.
Explore uses `?tab=explore&xc=GB` for the UK and the same codes for other countries.

On Workday boards that list campuses or offices without a country, set
`resolve_country: true` on the employer after verifying the detail responses.
Multi-location counts have first use of the existing lookup budget. Remaining
requests can resolve individual labels. An incomplete response leaves the
original label in place. The browser and Rust page generator share
`site/src/data/geo.json`. Its `knownSites` entries match complete labels only.
Check a named site against employer addresses before adding it. Give it a
metro only if the location identifies a city.

Workday hosts that share a rate limit can be grouped with
`apis.workday.serial_clusters`. Each listed cluster runs one request at a
time across employers, keyword searches and detail lookups. The order in
`config.yml` still determines the merge order. A rate limit stops pending
searches and detail requests for that employer while preserving the jobs
already returned.

The Python pipeline (`scripts/ngj/carryover.py`) also keeps a rate-limited
employer's curated jobs from the last published run for up to 72 hours after they were
last seen. Kept jobs carry `last_checked`, pass through the same filters and are
not part of `raw_source_counts`. Only HTTP 429 keeps jobs. An employer that
answers in full replaces them.

Employers refused in the first pass are asked once more after every employer has
had a turn: one request at a time per cluster, a pause between employers, for at
most `apis.workday.retry_seconds`. `health.json` `workday_employers` counts the
employers that answered and that had jobs kept, and records when each last
answered in full. A retry cut short by its time budget is not a full answer. The next run asks the longest-waiting employers first. The Rust pipeline
does none of this yet.

## Snapshot contract

| Output | Consumer |
| --- | --- |
| `jobs.json` | Public API, schema 1.1. Curated jobs sorted newest first, with stable ID tie-breaking. |
| `jobs-index.json` | Initial board load. Same metadata and order, without descriptions. |
| `descriptions/<0-f>.json` | Detail pane. The first hexadecimal digit after `job_` selects one of sixteen files. |
| `jobs-extended.json` | Optional near misses with reasons. Excluded from headline counts and feeds. |
| `corpus-index.json` | Explore tab. Compact rows include the posting tier and application URL. |
| `feed.xml` and `feeds/*.xml` | RSS subscribers. Entries use stable IDs and first-seen order. |
| `health.json` | Source errors, counts, freshness, monitoring and comparison with the next run. |

Generated data stays out of Git. CI persists the README's generated regions and daily snapshots in `data/market-history.json`. The collapse guard compares output against the previous publication. Integrity checks run before deployment.

## Site and delivery

React loads relative URLs so the board also works under a subpath. The browser can use verified Brotli siblings for large payloads. Filtering, sorting, taxonomy and URL state live in `site/src/lib/`.

The Vite plugin in `site/scripts/seo/` generates job pages, landing pages, guides, policies, the sponsor page, sitemap and crawler files. Closed jobs retain a noindex page and stay out of structured listings. Guides remain readable without JavaScript. Review [policy maintenance](legal/README.md) when changing browser requests, storage or data sources.

The native `ngj` command can fetch boards, stage a guarded snapshot, synchronize a README copy and render static routes. The optional hybrid build uses the Rust renderer, starts both tabs in JavaScript and sends Explore searches and facet queries to a WebAssembly worker when ready. JavaScript handles title filtering and the fallback path. Both builds read the same public files.

Only `update-jobs.yml` deploys. Deployment and persistence run on main. The watchdog monitors the published snapshot independently of the workflow result. The [operations runbook](operations.md) covers the manual hybrid switch and rollback.
