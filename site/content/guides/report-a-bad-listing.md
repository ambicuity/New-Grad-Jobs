---
title: How to report a bad listing
description: How to report a listing that is closed, miscategorised, not entry-level, duplicated, broken or suspicious, and how to suggest a missing company.
updated: 2026-12-26
published: 2026-11-30
section: NGJ data
order: 9
format: checklist
use_when: Read this when a listing on the board is closed, wrong, duplicated, broken or suspicious, or an employer you want is missing.
you_get: You get which form to use for each problem, what to put in the report, what the maintainer can change, and where to report a scam.
---

Every listing on NGJ is copied by a program from an employer's posting, in the employer's own job system or on Indeed, and the whole board is rebuilt on every run. Nobody edits rows by hand. A good report therefore does two things: it shows exactly which posting is wrong, and it gives enough detail to find the rule or setting that produced the error. This checklist takes you through it.

## Before you report

1. **Open the original posting** with the APPLY link. It is the employer's own page, or the Indeed page for a row read from Indeed. The employer's page is the source of truth. If it still accepts applications, the job is open, whatever a tag on the board says.
2. **Wait for a later run if the job has only just closed.** The scraper runs about every 30 minutes, and a posting that its source no longer returns leaves the board the next time that source is read successfully. For some Workday employers that can take up to 72 hours. [Expired and closed jobs](../expired-jobs/) explains why a closed job can linger.
3. **Check whether it is a known limit.** A senior-sounding role under an "associate" title, a role in a country you did not expect, or a repeat with a slightly different title may be the rules working as written. [Coverage and limits](../coverage-and-limits/) lists these cases.
4. **Search the [existing issues](https://github.com/ambicuity/New-Grad-Jobs/issues)** so you do not file the same report twice.

## Pick the right form

Reports go through GitHub issues, and you need a GitHub account to open one. Blank issues are switched off, so start from the [form chooser](https://github.com/ambicuity/New-Grad-Jobs/issues/new/choose). Three forms matter to a job seeker:

| Problem | Form | What to choose in it |
| --- | --- | --- |
| The job is closed | Edit Role | "Mark as closed" |
| Wrong category, title, location or link | Edit Role | the matching "Update" option |
| Not a real job, or spam | Edit Role | "Remove listing" |
| The same role listed twice | Bug Report | "Scraper: duplicate job listings" |
| A broken link or wrong data on the site | Bug Report | "Portal: broken link or incorrect data displayed" |
| Many listings wrong in the same way | Bug Report | the closest "Scraper" type |
| A missing job or employer | New Role | the job's details and its application link |

Two cases have no option of their own. For a role that is **not entry-level**, use Edit Role, choose "Other change", and say what the posting requires. For a problem that affects many listings, such as a whole employer in the wrong category, use Bug Report, because the fix is a rule and not one row.

The other forms in the chooser are for feature requests, contributors and sponsors. The chooser also links GitHub Discussions for questions and general feedback, and a private form for security vulnerabilities, which should never go in a public issue.

## What makes a report actionable

Include these, in this order:

1. **The link.** Give the posting link (right-click APPLY and copy the link address), and the job's page on NGJ if you have it. Its address looks like `/job/<job_id>/`, and that id is stable between runs. For a duplicate, give both links.
2. **What is wrong**, in one sentence. "Listed under Software Engineering, but it is a sales role" is enough.
3. **What the employer's page says.** Quote the line that proves it: "This position has been filled", the job title, or "5+ years of experience required".
4. **The correct value**, if there is one: the right category, title or location.
5. **When you checked.** Postings change, so the date helps.

The Edit Role form asks you to confirm that you have verified the change. Issues are public. Do not paste your résumé, your application or anyone's personal details into one.

## What the maintainer can and cannot change

- **A closed job.** A posting leaves the board when its source stops returning it. If the employer leaves the page up with a note that the role is closed, the scraper looks for a short list of closure phrases and tags the row CLOSED. Unusual wording can be missed. Report the exact wording, because adding a phrase to that list is a small change.
- **Wrong category or a role that is not entry-level.** These come from rules that read the title and, for the category, sometimes the description. [How NGJ classifies jobs](../how-ngj-classifies-jobs/) describes them. The fix is a change to a rule in [config.yml](https://github.com/ambicuity/New-Grad-Jobs/blob/main/config.yml) or in the code, so it applies to every similar posting. One row cannot be recategorised on its own.
- **A duplicate.** The comparison rules are tested code, so a clean pair of links can turn into a fix. [Duplicate jobs](../duplicate-jobs/) lists the repeats that are expected to slip through.
- **A wrong title, location or salary.** NGJ copies these from the employer and, as the [copyright policy](../../copyright/) puts it, does not change what a posting says about the job. If the employer's own page has the mistake, only the employer can fix it. If NGJ misread the page, that is a bug to report.
- **Removal.** The same policy says a removal is made in NGJ's configuration or rules, so that the next run does not bring the listing back.

After a fix is merged, it shows on the site once a later run publishes.

## Suggest a missing company

There are two routes:

1. **Open a New Role issue** with the company, the job and its application link. The form's checklist asks you to confirm the job is in the USA or remote in the US, although the board also covers Canada and India; say so in the notes if your job is in one of those.
2. **Open a pull request yourself.** The [contributing guide](https://github.com/ambicuity/New-Grad-Jobs/blob/main/CONTRIBUTING.md) calls this "the most common first PR": find the company's job system and public board address, add an entry to `config.yml`, check that the address returns jobs, and run the config validator.

The contributing guide sets one condition: the company must have a public job-system endpoint that needs no login. The system also has to be one NGJ can read, and [Coverage and limits](../coverage-and-limits/) names them. Recruiters that post for unnamed clients are left out by the owner's rule.

## If it looks like a scam

1. **Stop first.** Do not send money, bank details or identity documents. [How to detect a fake job or recruiter](../how-to-detect-a-fake-job-or-recruiter/) has the checks to run and what to do if you have already shared something.
2. **Report the listing here** with the Edit Role form and "Remove listing", so it can be looked at.
3. **Report the fraud to the authorities**, because NGJ cannot investigate it. In the US, [ReportFraud.ftc.gov](https://reportfraud.ftc.gov/) is the Federal Trade Commission's site for "reporting fraud, scams, and bad business practices". The FBI's [Internet Crime Complaint Center](https://www.ic3.gov/) describes itself as "the central hub for reporting cyber-enabled crime" and says to "file a report even if you are unsure of whether your complaint qualifies". IC3 also says it cannot respond directly to every submission. The fake-job guide links the reporting bodies for Canada and India.

## Copyright, privacy and employer requests

Some requests should not be public issues. The [copyright policy](../../copyright/) gives an email address and the subject lines to use: "Listing correction", "Listing removal" for an employer that wants its postings left out, "Copyright notice" or "Trademark concern", and "Privacy request" when a listing exposes personal information. It also lists what a copyright notice should contain. The email route works for a correction too if you do not have a GitHub account.

## What to expect

NGJ is maintained by one person. The contributing guide says pull requests "are usually reviewed within 1–2 weeks, and bug fixes come first". The repository's [support page](https://github.com/ambicuity/New-Grad-Jobs/blob/main/.github/SUPPORT.md) says to expect responses within 2–5 business days for issues and pull requests. Neither figure is a guarantee. Until a report is handled, trust the employer's page over the board.
