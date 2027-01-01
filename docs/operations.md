# Operations Runbook

How the live board at <https://jobs.riteshrana.engineer> is produced, and what to do when
something goes wrong. For the code-level design see [architecture.md](architecture.md).

## How a refresh works

Everything runs in [`update-jobs.yml`](../.github/workflows/update-jobs.yml). It is the only
workflow that deploys the site.

| Trigger | When |
|---|---|
| `schedule` | `7,37 * * * *`: every 30 minutes, offset from :00/:30 because GitHub delays or drops scheduled runs at the top of the hour. GitHub still skips most of them: from 2026-12-29 to 2027-01-01 successful runs were 4.2 hours apart at the median and 7.8 at most, so the site says "several times a day" |
| `workflow_dispatch` | By hand (Actions tab, or `gh workflow run update-jobs.yml --ref main`) |
| `push` to `main` | When `scripts/**`, `config.yml`, `requirements.txt`, `site/**` or the workflow itself changes |

For a site release during a source outage, run
`gh workflow run update-jobs.yml --ref main -f site_only=true`. This downloads the published
indexes, job data, description shards, health and all RSS feeds and runs the same integrity
checks before building. Missing files or integrity errors stop deployment. This preserves
the original freshness timestamp and skips README and history writes. It does not recover
missing sources. Pushes, schedules and default dispatches still scrape with the guard enabled.

### Rehearse or switch the site build

Run **CI** manually on the candidate branch first. The Rust job downloads the
published data, compares Rust with Python and JavaScript, and verifies a complete
hybrid build. CI cannot deploy Pages or commit persistent state.

For an additional live comparison on the runner, select `verify_providers` on
the manual CI run. It samples public boards and compares both adapters on the
same responses. An unavailable board fails the comparison. Leave this option
off for an ordinary release rehearsal. The Indeed credential check is separate.

The **Update New Grad Jobs** workflow accepts a separate `hybrid_site` checkbox. Leave it
off for the standard Vite build. When checked, that run builds Rust static pages
and a browser worker for Explore. It verifies the exact `site/dist` directory
before uploading it. A failed verification stops the run. The scraper and the
rules for persisting the README and history stay the same.

For a site-only rollout on main, select both `site_only` and `hybrid_site`.
Check the board, Explore, a job detail page and the live health timestamp.
To roll back the frontend, run again with only `site_only` selected. Subsequent
scheduled runs also use the standard build. See the [local checks](rust-migration.md)
for the equivalent release command and the separate scraper migration.

### Recover from a provider outage

When the guard blocks publication because every Rippling or iCIMS employer failed
with HTTP 403, DNS, connection or timeout errors, review the run logs first.
To publish fresh listings with reduced coverage for that run, use
`gh workflow run update-jobs.yml --ref main -f recover_outage=true`.
Both sources are still fetched. Only a source with no records and qualifying errors
for every configured employer can skip its zero-count check. The total drop guard,
other sources and integrity checks still apply. Check `health.json` for the new
`last_run` and `zero_sources`. Subsequent runs compare against those published
counts, so an unavailable source can remain at zero until it recovers.

### Build on your own host when Actions is down

`scripts/host_fallback.sh` runs the scrape, integrity checks and site build in Docker on a
host you can reach over SSH. It is normally started by hand. The host is not registered as a
GitHub runner, so pull requests cannot run code on it.

```bash
export NGJ_FALLBACK_HOST=<ssh host>
scripts/host_fallback.sh start               # full scrape and build
scripts/host_fallback.sh start --site-only   # rebuild from the published data
scripts/host_fallback.sh status
```

- **Host needs:** Docker, `flock`, about 1.5 GB of free memory and a user allowed to run Docker.
- **What it runs:** the latest `origin/main` your clone could fetch, without secrets, so visitor
  numbers on `/sponsor/` show as not reported. The runner script itself is copied from your checkout.
- **Limits:** one run at a time, 1 CPU, 1.5 GB of memory and 35 minutes per step, on its own Docker
  network. That network does not block the host's own open ports, so firewall those if it matters.
- **Result:** `~/ngj-fallback/current` points at the newest good build. A failed run leaves it alone.
- **Guards still apply.** This does not help when Actions works but the scrape is refused.
  `--recover-outage` has the same meaning as the workflow input.
- **Automatic start:** the maintainer's posting runner, which lives outside this repo, may also start
  a full run on the host. The approved limits are: one check a day at 17:00 IST, only when the
  live `health.json` is too old, and never while an `update-jobs.yml` run is in progress. It calls
  `host_fallback.sh __host <run-id> full 0` with `origin/main` unpacked in
  `~/ngj-fallback/runs/<run-id>/src`, so keep that call and layout stable. Run ids start with a UTC
  timestamp. A run refused by the lock exits non-zero with status `refused`.
- **Where it shows up:** a read-only web container on the maintainer's host serves `current` at
  <https://backup-jobs.riteshrana.engineer> through a Cloudflare Tunnel, marked `noindex`. A good
  run replaces what visitors see there; responses may be cached for 5 minutes.
- **The main site is separate.** `jobs.riteshrana.engineer` stays on GitHub Pages, which only
  deploys through Actions. A fallback run does not change it, the README or the history.

### Workflow jobs

Runs queue rather than cancel (`concurrency: update-jobs`), so a scrape that is already
running always gets to finish and deploy.

1. **`scrape` job** (25 minutes, or 45 for a manual hybrid build, read-only token):
   1. `pip install --require-hashes -r requirements.txt`
   2. `python scripts/update_jobs.py` fetches every enabled source, dedupes, filters and
      enriches the jobs, then writes `site/public/{jobs.json, jobs-index.json, descriptions/,
      jobs-extended.json, corpus-index.json, feed.xml, feeds/, health.json}`. It also updates `README.md` (COUNT markers and the
      CATEGORY-LISTINGS / COMPANY-LISTINGS blocks only) and `data/market-history.json`.
   3. `python scripts/check_integrity.py` validates every artifact against the others. It
      checks the jobs.json contract, index/shard/feed/health consistency and URL safety.
   4. `npm ci && npm run build` in `site/` bakes the data into `site/dist`. The build also
      writes the per-job pages (`/job/<job_id>/`), `sitemap.xml`, `robots.txt` and the CSP.
   5. The job uploads `site/dist` as the Pages artifact and `README.md` +
      `data/market-history.json` as the `persistent-state` artifact.
2. **`deploy` job** (`main` only): `actions/deploy-pages` publishes the artifact to the
   `github-pages` environment.
3. **`persist` job** (`main` only): commits `README.md` and `data/market-history.json` back
   to `main` as `🤖 Update job listings [skip ci]`, on top of the commit the scrape started
   from. On `main` the scrape starts from the current tip of `main`, not the trigger commit,
   so a run that waited behind another run's save builds on that save. It rebases onto the latest `main`. If the
   rebase conflicts, it aborts and fails. It never pushes conflict markers or invalid JSON,
   and it retries the push up to 3 times.

`deploy` and `persist` are independent: a failed persist does not stop the site update.
The generated data is **not committed**. It only exists in the Pages deployment.

## Running it manually

```bash
# Re-run the full scrape → deploy on main
gh workflow run update-jobs.yml --ref main
gh run watch "$(gh run list --workflow update-jobs.yml --limit 1 --json databaseId --jq '.[0].databaseId')"

# Local scrape. This hits the real APIs and takes a few minutes. It writes to
# $NGJ_OUTPUT_DIR (default site/public) and ALSO rewrites README.md and
# data/market-history.json. Discard those two files afterwards.
NGJ_OUTPUT_DIR=/tmp/ngj make run
.venv/bin/python scripts/check_integrity.py /tmp/ngj
git checkout -- README.md data/market-history.json
```

If you dispatch `update-jobs.yml` on a branch other than `main`, it scrapes and builds but
skips `deploy` and `persist`. Use that to try a scraper change without publishing it.

## Monitoring

- **`health.json`** (<https://jobs.riteshrana.engineer/health.json>): `status` is `ok`,
  `degraded` or `failed`. A run is `failed` when it has 0 jobs. It is `degraded` when a
  source returned 0 jobs, a source hit the 403 cooldown or had more than 25% of its
  companies fail, or the URL safety gate blocked a job. Per-source detail (`sources.<name>`)
  lists errors by kind and up to 20 failed companies. Per-company errors are captured and
  reported here instead of failing the run.
- **Scraper watchdog** ([`scraper-watchdog.yml`](../.github/workflows/scraper-watchdog.yml),
  `23 */2 * * *`): reads the live `health.json`. If `last_run` is older than 180 minutes it
  re-dispatches `update-jobs.yml` (unless a run is already queued or running) and opens an
  issue labelled `scraper-stale`. It closes that issue once the data is fresh again.
- **Site chip**: the top bar shows LIVE / STALE (data older than 24 h) / OFFLINE.

## When something is wrong

### Data is stale (watchdog issue open, STALE chip)

1. Open **Actions → Update New Grad Jobs**. Check whether scheduled runs are still
   appearing.
2. **No runs at all:** GitHub has stopped firing the schedule. This happened once, in
   Aug 2026, when the site went stale for five weeks. Dispatch a run by hand, then push a
   no-op edit to `update-jobs.yml` to re-register the schedule. Also check that Actions is
   not disabled for the repo, for example after 60 days without activity on a fork.
3. **Runs failing:** read the failing step. See the sections below.

### Scrape fails with "Partial-collapse guard"

The scraper stops before writing files if any of these checks fails.

- At least one curated job must remain.
- The published total must stay within **40%** of the previous total or grow.
- A source that returned more than **100** jobs last time must still return jobs if enabled.
- When Workday returns HTTP 429 and previously contributed more than **100** open curated
  jobs, it must keep at least **10%** of them. The limit is loose on purpose: Workday
  refuses `wd1`, `wd3` and `wd5` together, a different set of employers is refused each run,
  and its share of the board swings widely (2026-12: 38,000 raw postings in a clean run,
  5,000 in a limited one). The 40% limit on the published total still applies. Jobs kept
  from an earlier run (`last_checked`, up to 72 hours) count as published here. They do not
  count for the check above: if Workday returns no jobs at all, the run is still refused.

The previous run is read from the output dir, else from the live `health.json` and
`jobs-index.json`. While the guard trips, the site keeps serving the last good data.
The Workday 429 is a Cloudflare bot check (response header `cf-mitigated: challenge`), not a
limit on our request rate: it usually starts with the first request of a run. Do not try to
pass it with proxies or browser emulation. Wait, or ask Workday or the employer for access.
In 11 of the 12 runs checked on 2027-01-01, no refused employer answered the second pass. The scraper
already asks refused employers once more, slowly, for up to `apis.workday.retry_seconds`
(`0` in `config.yml` turns that off), and leaves a cluster alone after 10 refusals in a row. `health.json` `workday_employers` counts the employers
that answered, were rate limited, had jobs kept, or were rate limited with no full answer in
72 hours. `last_answered` has the time of each employer's last full answer.
The provider outage option cannot bypass this check.

- **An upstream outage or block** (usually one source at 0): wait. The next runs publish
  on their own once the source recovers. Check `health.json` `sources` and the run log for
  403s or timeouts.
- **A legitimate drop** (you removed many companies, or tightened filters): the override
  is `NGJ_ALLOW_DROP=1`. The workflow has no input for it, so add
  `env: { NGJ_ALLOW_DROP: '1' }` to the *Run job scraper* step in a PR, let one run deploy,
  then revert.

### Scrape fails with "integrity" errors

`check_integrity.py` found artifacts that disagree with each other, such as a missing
shard, a count mismatch or an unsafe URL. Nothing was deployed. This is a code bug:
reproduce it locally with `make run` + `check_integrity.py`.

### `persist` fails

Usually the rebase onto `main` conflicted (someone changed `README.md` or the history on `main`
while the scrape ran), or a branch rule rejected the bot push. The
site was still deployed. The next run regenerates `README.md` from the new `main`, so a
single failure needs no action. If it fails every run with "permission denied" or a rule
violation, check that the `PERSIST_DEPLOY_KEY` secret matches a write deploy key and that
the deploy key is still a bypass actor on the `main` ruleset (see Repository settings).

### A source returns far fewer jobs

- Look at `health.json` → `sources.<name>.errors.by_kind` and `failed_companies`.
- `forbidden` / `cooldown`: the domain returned repeated 403s, and the per-run circuit
  breaker (`scripts/source_cooldown.py`) skipped the rest. This is usually temporary.
- `http` 404 on an ATS board: the company moved ATS or renamed its board. Fix or remove the
  entry in `config.yml` and record it in [removed-companies.md](removed-companies.md).
- **Workday:** a cohort of enterprise tenants rejects the CXS jobs API with `HTTP 422` /
  `400` and an empty message. They did so even with a careers-page token (no longer requested)
  and a primed `PLAY_SESSION` cookie. Behaviour varies by cluster (`wd1`/`wd5`/`wd10`), and
  there is no fix short of a real browser session. Treat these as known failures, visible
  per company in `health.json`.

### A bad deploy (broken site or bad data)

- **Fastest:** in Actions, open the last good *Update New Grad Jobs* run and re-run only
  its `deploy` job. This works while that run's `github-pages` artifact still exists
  (`upload-pages-artifact` keeps it for 1 day by default).
- **Otherwise:** revert the offending commit on `main` (`git revert <sha>` and merge). The
  push re-triggers `update-jobs.yml`, which rebuilds and redeploys from the reverted code.
- Never force-push `main` or rewrite history to "undo" a deploy. The deployment is not
  tied to git history.

## Repository settings this relies on

- **Pages:** Settings → Pages → Source = **GitHub Actions**. Custom domain
  `jobs.riteshrana.engineer`, taken from `site/public/CNAME` and served from the build.
- **Environment `github-pages`:** deployments allowed from `main`.
- **Required status checks on `main`:** `lint`, `typecheck`, `test (3.11)`, `test (3.13)`,
  `site` (from `ci.yml`, so do not rename those jobs), plus `Run Pre-commit Hooks` from
  `pre-commit.yml`.
- **Branch rules on `main`** (ruleset "Protect Main Branch"): required status checks above,
  no force pushes, no deletion; PRs are squash-merged. Bypass actors: the admin/maintain/write
  repository roles and the **deploy key** used by the `persist` job. The `github-actions` app
  cannot be a bypass actor on a personal repository, which is why `persist` pushes over SSH
  with a deploy key instead of `GITHUB_TOKEN`.
- **Security:** private vulnerability reporting, secret scanning with push protection,
  Dependabot alerts. Dependabot opens grouped weekly PRs for Actions and pip
  (`.github/dependabot.yml`). Pre-commit hook revisions are updated by hand with
  `pre-commit autoupdate --freeze`.
- **Secrets:** scraping and deploying need none (all sources are public endpoints;
  `GITHUB_TOKEN` covers the Pages deploy). `PERSIST_DEPLOY_KEY` is the private half of the
  write deploy key "update-jobs persist" that the `persist` job pushes README.md and
  `data/market-history.json` with. To rotate it: `ssh-keygen -t ed25519 -N '' -f key`,
  `gh repo deploy-key add key.pub --allow-write --title "update-jobs persist"`,
  `gh secret set PERSIST_DEPLOY_KEY < key`, delete the old deploy key and both local files.
  `CODECOV_TOKEN` is optional; coverage upload is skipped without it.
- **Labels:** `bash .github/create-labels.sh` recreates the labels in
  [`.github/labels.md`](../.github/labels.md). The watchdog creates `scraper-stale` itself.
