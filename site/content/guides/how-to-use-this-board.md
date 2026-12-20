---
title: How to use this board
description: Filters, alerts, saved and applied lists, keyboard shortcuts and the data behind every count.
updated: 2026-09-30
published: 2026-09-25
section: Getting started
order: 1
format: explainer
use_when: Read this when you are new to the board and want to know what the filters, lists and shortcuts do.
you_get: You get a tour of the filters, RSS alerts, saved and applied lists, keyboard shortcuts and the published data files.
---

NGJ lists new grad and entry-level postings collected from configured company career sites and Indeed. Scrapes are scheduled about every 30 minutes; failures can delay publication, so check the LIVE stamp and the [about page](../../about/) for currency. Board counts come from the published data. This guide is the two-minute tour.

## Filtering

The left rail holds the facets: ROLE (thirty categories from software engineering to healthcare), REMOTE, COUNTRY, VISA / CITIZENSHIP, COMPANY TIER, LOCATION (searchable metros worldwide) and HIRING NOW (every company with open roles). Chips combine: pick a role and a metro and you see only that intersection. The search box matches company, title and location, and every word you type must appear.

Everything you set lives in the URL, so a filtered view is a link you can share or bookmark. Esc clears the whole thing.

## Alerts

Every category, plus remote and "no visa restriction stated", has its own RSS feed. The status bar offers a relevant feed for supported facets; it does not encode every combination of search and filters. The [browse pages](../../jobs/) link the feed for each page. Subscribe in a reader or RSS-to-email service; updates arrive after a successful publication and your reader's next refresh.

## Saved and applied

The star saves a job in your browser; the APPLIED button (or the `a` key) marks it as applied. Both lists stay in this browser only, and there is no account. The LINK button copies a stable page for the job that you can send to someone.

## Keyboard

- `/` focuses search, `Esc` leaves it or clears filters
- `j` `k` or the arrow keys move through jobs, `Enter` opens the application
- `s` saves, `a` marks applied, `F2` cycles the sort
- `?` shows the full list

## What "no restriction stated" means

The scraper reads each posting for two things: a statement that the employer will not sponsor a visa, and a requirement for citizenship or a security clearance. A job with neither is shown as "no restriction stated". That is not a promise of sponsorship, only the absence of a stated restriction. Read the posting before you apply.

## The data

Everything the site shows is also published as files: [jobs.json](../../jobs.json) (every open role, documented schema), [feed.xml](../../feed.xml) and [health.json](../../health.json) (the scraper's own telemetry). The [about page](../../about/) explains the sources and the rules in full.
