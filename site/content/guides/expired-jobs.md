---
title: Expired and closed jobs
description: How the board notices a job has closed, why some closed jobs linger for a run, and what the closed marker means.
updated: 2027-01-01
published: 2026-09-25
section: NGJ data
order: 4
format: explainer
use_when: Read this when a job on the board turns out to be closed or you see a CLOSED tag on a posting.
you_get: You get how closed jobs are dropped or marked, the 60-day freshness rule, what happens when a source fails, and what to do.
---

A job board is only as useful as its closed jobs are rare. This board handles closure in two ways: it drops postings that disappear from their source, and it marks postings that say they are closed while still being published. Neither is perfect, and the imperfections are described here.

## Disappearance

The main mechanism is the simplest one. Every run asks every board for its postings, and when a board answers, a posting it no longer returns is no longer listed here. Runs finish several times a day, usually a few hours apart, so a job that an employer takes down is normally gone from here within hours. The exception is a Workday employer whose system is refusing requests, described below.

## Closed markers

Some employers leave a posting up but edit it: "[Closed]" in the title, "this position has been filled" or "no longer accepting applications" in the description. The scraper looks for a short list of such phrases and title markers and sets a closed flag. The board shows those rows dimmed with a CLOSED tag rather than removing them, because the employer has not removed them either and the text is the only evidence. Their stable pages stay up, marked closed and hidden from search engines, so a shared link explains itself instead of failing.

The phrase list is deliberately strict. Early versions matched the bare words "closed" and "expired" and produced false positives on ordinary descriptions ("closed-loop control", "until the requisition is closed"). The current rules match whole phrases that indicate closure, and "position is filled" alone is not matched because "reviewed on a rolling basis until the position is filled" can appear in open postings. Unusual wording can still be missed, and false positives remain possible; verify the employer's current page.

## The 60-day window

Independently of either mechanism, a posting with a known date older than 60 days leaves the curated set, and one older than 120 days leaves the near-miss tier. This is a freshness rule, not evidence that the employer has stopped hiring. A posting with a missing or unparseable date fails the recency check and is left out. The WIDEN SCOPE toggle for "posted 60–120 days ago" brings back eligible older postings; enable any other recorded reasons too.

## When a source is down

The run records source failures and checks the resulting drop before publishing. It refuses publication when the overall count falls by more than 40%, or a source that previously had more than 100 jobs returns none. Smaller losses can still be published.

Workday often limits how many requests it accepts. When it refuses an employer for that reason, the jobs last read from that employer stay on the board for up to 72 hours after they were last seen, so a job that closed in that time can still be listed. In [jobs.json](../../jobs.json) such a job has a `last_checked` time. As soon as the employer's board answers in full, its current list replaces the kept one.

After any other failure, that employer's jobs are not carried forward. Disappearance therefore does not by itself prove closure. [How job data is collected](../how-job-data-is-collected/) explains the guards.

## What you can do

- Sort newest first (the default) and use the "new this week" page to prioritize recent discoveries, then check whether the employer still accepts applications.
- If a job page says the role is closed but the employer's site still accepts applications, apply anyway; the employer's site is the source of truth.
- Report a pattern of missed closures on [GitHub](https://github.com/ambicuity/New-Grad-Jobs) with the job link; a new phrase is a one-line change with a test.

[Job freshness](../job-freshness/) covers the other side: how you can tell how new a posting is.
