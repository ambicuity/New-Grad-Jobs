---
title: Coverage and limits: what the board misses
description: What NGJ reads and what it leaves out, by employer, job system, country, title, role type and age, and where to look for the rest.
updated: 2026-12-26
published: 2026-11-30
section: NGJ data
order: 8
format: explainer
use_when: Read this when you want to know which jobs the board cannot show you, so you know when to search somewhere else.
you_get: You get each gap in the board's coverage, the reason for it in the rules or the code, and what to do about each one.
---

NGJ is not a list of every entry-level job. It is the output of a program that reads a fixed list of employers and a fixed set of Indeed searches, then applies title rules. Each of those steps leaves jobs out. This page lists the gaps so you can decide when the board is enough and when to look elsewhere. [How job data is collected](../how-job-data-is-collected/) covers the pipeline itself, so this page only covers its edges.

## Only listed employers are read directly

The scraper reads an employer's own careers system only if that employer is in the repository's [config.yml](https://github.com/ambicuity/New-Grad-Jobs/blob/main/config.yml). An employer that is not in the file is not read, however many graduates it hires.

The systems it can read are Greenhouse, Lever, Ashby, SmartRecruiters, Oracle HCM, Rippling, UKG Pro Recruiting, ADP Workforce Now, Workable, Paylocity, SAP SuccessFactors, iCIMS, Workday and Google Careers. The [data sources page](../../data-sources/) says what is read from each. Google Careers uses worldwide early-career searches. The generic GraphQL adapter has no employer configured.

Three details narrow this further:

- **Workday sites are searched, not read in full.** The scraper runs a fixed list of early-career keyword searches on each Workday site, with a cap per keyword. A Workday role that none of those searches returns is never seen.
- **Some systems have no adapter.** The project's [audit notes](https://github.com/ambicuity/New-Grad-Jobs/blob/main/docs/removed-companies.md) record employers found on Avature, Eightfold, Taleo, Dayforce, BrassRing and Jobvite, and on the older SuccessFactors portal at `career4.successfactors.com`. None of these is read.
- **Nothing behind a login is read.** The [contributing guide](https://github.com/ambicuity/New-Grad-Jobs/blob/main/CONTRIBUTING.md) requires a public, unauthenticated endpoint. A campus-only portal or an internal job site is out of scope.

## Indeed is a sample

Employers outside the list can still appear through Indeed, which the scraper reads with the JobSpy library. This is a sample, not a crawl. The scraper searches every Indeed market supported by the installed JobSpy library. It runs the full list of terms in the US, Canada and India, a shorter list in the UK, New Zealand, Australia, Germany and China, and a single search for “graduate” in the remaining markets. Each search asks for up to 30 results posted in the last 168 hours, which is seven days. A role that matches none of the search terms, or sits below the first 30 results, is not collected. LinkedIn is not read.

The data sources page also notes that Indeed is read through JobSpy and not through an official API, so it is the source most likely to change or stop working.

## Country coverage

Employer boards can contribute roles from any country. SmartRecruiters, Oracle HCM and the iCIMS search API first request up to 1,000 of each employer’s newest postings worldwide. They supplement that search with country queries for the US, Canada, India, the UK, New Zealand, Australia, Germany and China. Older postings can fall outside these limits, and a source can time out before returning every page. Coverage depends on the employers, query limits and title language. A posting marked only "Remote" or missing its location can still appear. Neither tells you that you can work from your country, so read the posting. [How NGJ classifies jobs](../how-ngj-classifies-jobs/) has the full location rule.

## The filter reads titles

Apart from the date rules, every inclusion rule reads only the job title, as whole words. That causes errors in both directions:

- **Missed.** A real entry-level role whose title carries none of the configured signals is left out, even when its description welcomes new graduates.
- **Let in.** A title with a signal such as "associate" or "junior" passes even when the description asks for several years of experience. The experience exclusions, such as "5+ years", are also matched against the title only.

So a row on the board is a lead, not a verdict. [What counts as a new grad job?](../what-counts-as-a-new-grad-job/) explains the definition, and [Reading a new grad posting](../reading-a-new-grad-posting/) shows how to check a role yourself.

## Role types left out on purpose

These are owner decisions written into config.yml and the filter code, not accidents:

- **Senior titles**: senior, staff, principal, lead, manager, director and similar words.
- **Part-time and seasonal roles**, including titles with a fractional FTE.
- **Temporary, fixed-term and contract roles**, including contract-to-hire and titles tagged "(Contract)".
- **Internships, co-ops, student placements and summer programs.** These are not dropped. They go to the near-miss tier.
- **Recruiters posting for unnamed clients.** The career sites in config.yml are chosen from direct employers.

The first three are hard exclusions: a title that matches is on neither the curated list nor the near-miss tier. The first four are title rules, so a part-time or contract role that says so only in its description can still appear. Indeed results are not filtered by employer type, so an agency posting can appear too. [Staffing agencies, contract roles and training bonds](../staffing-agencies-and-contract-roles/) covers how to spot both.

## Age

A posting dated more than 60 days ago leaves the curated list. Between 60 and 120 days it is a near miss, and after 120 days it is out. This is a freshness rule. It does not mean the employer has stopped hiring, and an evergreen posting that an employer keeps open for months will age out. [Expired and closed jobs](../expired-jobs/) and [Job freshness](../job-freshness/) explain the dates.

## Timing and failures

The scraper is scheduled to run at 7 and 37 minutes past each hour. A role posted or closed between two runs shows up, or disappears, on a later run. A single employer's board can also fail while the rest of the run succeeds, and then that employer's jobs are missing until a later run reads the board again. Workday employers that refuse a run for sending too many requests are the exception: their last known jobs stay for up to 72 hours. [Expired and closed jobs](../expired-jobs/) explains this. The [about page](../../about/) lists each source's status and any failed boards for the latest run, read from [health.json](../../health.json).

## Other limits, covered elsewhere

- **Duplicates.** Removing repeats is a heuristic. Some remain, and two distinct openings can be merged. See [Duplicate jobs](../duplicate-jobs/).
- **Pay.** A range is shown only when the source states one. See [How NGJ reads salary ranges](../how-ngj-reads-salary-ranges/).
- **Email.** NGJ sends none. [Job alerts with RSS and email](../job-alerts-with-rss/) shows how to build your own alerts.

## What to do about each gap

- **Your target employer is not listed.** Check its own careers page on a schedule, and suggest the company with the steps in [How to report a bad listing](../report-a-bad-listing/). [Build a target company list](../build-a-target-company-list/) helps you decide which employers to watch.
- **The title rules hide a role.** Open the EXPLORE tab. It holds every unique posting the last run fetched, and you filter it with your own words. Your words are matched against titles only. [Finding hidden new grad roles](../finding-hidden-new-grad-roles/) explains it.
- **You want internships, older postings or level III titles.** Turn on the matching WIDEN SCOPE toggles. A row appears only when every rule it fails is switched on, and the near-miss tier is capped, so the oldest rows drop first.
- **You want part-time, seasonal or contract work.** Use EXPLORE or another site. WIDEN SCOPE does not bring these back.
- **Your employer's system is not read, or the role is not public.** The board cannot help here. Use the employer's site, your university's career service and the methods in [How to search for new grad jobs](../how-to-search-for-new-grad-jobs/).
- **A listing looks wrong.** Check the employer's page first, because it is the source of truth. Then report it.
