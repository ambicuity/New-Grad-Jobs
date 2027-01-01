---
title: How job data is collected
description: Where every posting on this board comes from, how often the scraper runs, and what happens when a source fails.
updated: 2027-01-01
published: 2026-09-25
section: NGJ data
order: 1
format: explainer
use_when: Read this when you want to know where the board's postings come from and how fresh they are.
you_get: You get the sources, the run schedule, what happens when a source fails, and which public files are published.
---

Jobs on this board are fetched by a program from configured company career sites and Indeed. The published data can become stale if a run fails; check the run timestamp on the [about page](../../about/) rather than assuming every posting was fetched within the last few hours. The site serves static published files, with no application server or database. The pipeline is open source on [GitHub](https://github.com/ambicuity/New-Grad-Jobs).

## Sources

The scraper has an adapter for each of these job systems:

- **Greenhouse**, **Lever**, **Ashby**, **SmartRecruiters**, **Rippling** and **Workable** expose a JSON list of open jobs per company board.
- **Workday** exposes a search endpoint per employer site, queried with a fixed list of early-career keywords.
- **Oracle HCM**, **UKG Pro Recruiting**, **ADP Workforce Now**, **Paylocity**, **SAP SuccessFactors** and **iCIMS** are read from each employer's public careers site.

The [data sources page](../../data-sources/) says what is read from each, and [Coverage and limits](../coverage-and-limits/) lists what none of them reach.

A list of company boards, several hundred of them across every field, is kept in the repository's configuration file, and anyone can propose an addition by opening an issue. Indeed is queried too, through the JobSpy library, with a set of entry-level search terms, to catch employers that are not on that list. Each source is an adapter that returns jobs plus any errors it met.

## Schedule

A GitHub Actions workflow runs the scraper several times a day, around the clock. It is scheduled every half hour, but GitHub skips many scheduled runs, so they are usually a few hours apart. Each run fetches every configured board, deduplicates the result ([Duplicate jobs](../duplicate-jobs/)), applies the rules ([How NGJ classifies jobs](../how-ngj-classifies-jobs/)), and publishes static files that the site is built from. A separate watchdog re-runs the scrape if the published data is more than three hours old. There is no server and no database; the whole board is files on a content delivery network.

## When a source fails

Career-site APIs go down, rate-limit, or change shape. The scraper never lets one company's failure stop a run: errors are recorded per company and per source and published in the health file, and the run continues with what it got. Workday tenants in particular fail in groups, so a partial Workday result is normal and visible.

Two guards protect the board from a bad run. If the total number of jobs would drop by more than 40% compared with the previous run, or if a source that had more than a hundred jobs suddenly returns none, the run refuses to publish and the previous data stays live. That is why a source outage usually shows up as slightly stale data rather than as an empty board.

## What is published

- **jobs.json**: every open role that passed the rules, with a documented schema
- **jobs-index.json** and per-shard description files, which the site loads
- **feed.xml** and one feed per category, plus remote and "no restriction stated"
- **health.json**: run time, per-source counts and errors, failed companies
- **jobs-extended.json**: the near misses behind WIDEN SCOPE
- **corpus-index.json**: a compact row per unique posting seen, behind EXPLORE

All of it is public and reusable. If you build something with it, the [about page](../../about/) links the schema.

## What is not collected

No personal data: there are no accounts, and the saved and applied lists live only in your browser. The scraper reads public job pages and nothing else.
