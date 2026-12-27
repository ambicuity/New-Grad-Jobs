"""Scraper orchestration: fetch → dedupe → filter → enrich → publish.

``main`` is the CLI entrypoint (scripts/update_jobs.py). ``run`` does the work
for an already-loaded config and :class:`~ngj.settings.Settings`.
"""

from __future__ import annotations

import logging
import os
import time
from collections.abc import Callable, Mapping, Sequence
from concurrent.futures import ThreadPoolExecutor
from dataclasses import dataclass
from datetime import UTC, datetime
from functools import partial
from pathlib import Path
from typing import Any

from ngj.carryover import employer_report, keep_last_known, longest_waiting_first
from ngj.dedup import deduplicate_jobs
from ngj.enrich import enrich_jobs
from ngj.filters import partition_jobs, passes_title_rules
from ngj.log import annotate, configure_logging
from ngj.models import KIND_FORBIDDEN, KIND_NETWORK, KIND_TIMEOUT, KIND_UNEXPECTED, SourceResult
from ngj.outputs.corpus import build_corpus_index, write_corpus_index
from ngj.outputs.health import generate_health_json
from ngj.outputs.jobs_json import generate_extended_json, generate_jobs_json, write_jobs_artifacts
from ngj.outputs.market_history import MarketHistoryError, save_market_history
from ngj.outputs.previous import (
    JsonFetcher,
    PreviousRun,
    http_json_fetcher,
    load_local_previous_run,
    load_previous_run,
    workday_counts,
)
from ngj.outputs.rss import generate_rss_feeds
from ngj.registry import source_registry
from ngj.settings import DEFAULT_CONFIG_PATH, Settings, build_settings, describe_settings, load_config
from ngj.sources.adp import fetch_all_adp_jobs
from ngj.sources.ashby import fetch_all_ashby_jobs
from ngj.sources.google import fetch_google_jobs
from ngj.sources.graphql import fetch_all_graphql_jobs
from ngj.sources.greenhouse import fetch_all_greenhouse_jobs, hydrate_greenhouse_descriptions
from ngj.sources.icims import fetch_all_icims_jobs
from ngj.sources.jobspy import fetch_jobspy_jobs
from ngj.sources.lever import fetch_all_lever_jobs
from ngj.sources.oracle_hcm import fetch_all_oracle_hcm_jobs
from ngj.sources.paylocity import fetch_all_paylocity_jobs
from ngj.sources.rippling import fetch_all_rippling_jobs
from ngj.sources.smartrecruiters import fetch_all_smartrecruiters_jobs
from ngj.sources.successfactors import fetch_all_successfactors_jobs
from ngj.sources.ukg import fetch_all_ukg_jobs
from ngj.sources.workable import fetch_all_workable_jobs
from ngj.sources.workday import build_title_prefilter, fetch_workday_jobs
from ngj.util import sanitize_nan
from url_safety import filter_safe_jobs

logger = logging.getLogger(__name__)

SourceFetcher = Callable[[], SourceResult]

# Partial-collapse guard: refuse to publish when the board shrinks by more
# than this share versus the previous run, or when a source that previously
# returned more than SOURCE_COLLAPSE_MIN_PREVIOUS jobs returns none.
MAX_TOTAL_DROP_RATIO = 0.40
SOURCE_COLLAPSE_MIN_PREVIOUS = 100
# While Workday rate limits us, its share of the board swings widely between runs (38,000 raw
# postings in a clean run, 5,000 in a limited one, 2026-12), so only a near-total loss is a collapse.
MAX_WORKDAY_DROP_RATIO = 0.90
ALLOW_DROP_ENV = "NGJ_ALLOW_DROP"


class PublishGuardError(RuntimeError):
    """The run looks like a partial collapse; nothing was written."""

    def __init__(self, problems: list[str]):
        super().__init__("; ".join(problems))
        self.problems = problems


@dataclass(frozen=True)
class RunSummary:
    """What one pipeline run produced (returned by :func:`run` for callers/tests).

    ``errors`` lists artifact writes/syncs that failed; the CLI exits non-zero
    when it is non-empty (the remaining artifacts were still written).
    """

    total_fetched: int
    published_jobs: int
    source_results: Mapping[str, SourceResult]
    url_blocked_count: int
    elapsed_seconds: float
    errors: tuple[str, ...] = ()


def _title_rules(filtering: dict[str, Any]) -> Callable[[str], bool] | None:
    """:func:`ngj.filters.passes_title_rules` bound to ``filtering``, or None without its signals."""
    if not (filtering.get('new_grad_signals') and filtering.get('track_signals')):
        return None
    return lambda title: passes_title_rules(title, filtering)


def plan_sources(config: Mapping[str, Any], settings: Settings) -> dict[str, SourceFetcher]:
    """Map each enabled source (see ngj.registry) to a zero-arg fetcher bound to ``settings``."""
    apis = config.get('apis') or {}

    def fetcher(name: str, units: list[Any]) -> SourceFetcher:
        if name == 'greenhouse':
            return partial(fetch_all_greenhouse_jobs, units, settings)
        if name == 'lever':
            return partial(fetch_all_lever_jobs, units, settings)
        if name == 'ashby':
            return partial(fetch_all_ashby_jobs, units, settings)
        if name == 'smartrecruiters':
            return partial(fetch_all_smartrecruiters_jobs, units, settings)
        if name == 'oracle_hcm':
            return partial(fetch_all_oracle_hcm_jobs, units, settings)
        if name == 'rippling':
            # Detail requests only for titles that can pass the filter (see the adapter).
            return partial(fetch_all_rippling_jobs, units, settings,
                           filtering=config.get('filtering') or config.get('filters') or {})
        if name == 'ukg':
            return partial(fetch_all_ukg_jobs, units, settings)
        if name == 'adp':
            return partial(fetch_all_adp_jobs, units, settings)
        if name == 'workable':
            return partial(fetch_all_workable_jobs, units, settings)
        if name == 'paylocity':
            return partial(fetch_all_paylocity_jobs, units, settings)
        if name == 'successfactors':
            # Job-page requests only for titles that can pass the filter (see the adapter).
            return partial(fetch_all_successfactors_jobs, units, settings,
                           filtering=config.get('filtering') or config.get('filters') or {})
        if name == 'icims':
            # Classic portals: job-page requests only for titles that can pass the filter (see the adapter).
            return partial(fetch_all_icims_jobs, units, settings,
                           filtering=config.get('filtering') or config.get('filters') or {})
        if name == 'google':
            return partial(fetch_google_jobs, units, max_pages=settings.google_max_pages, worldwide=settings.worldwide,
                           timeout=settings.http_timeout)
        if name == 'jobspy':
            return partial(fetch_jobspy_jobs, apis['jobspy'], workers=settings.jobspy_workers)
        if name == 'workday':
            return partial(
                fetch_workday_jobs, units,
                page_limit=settings.workday_page_limit,
                max_total_limit=settings.workday_max_jobs_per_company,
                timeout=settings.workday_timeout,
                max_workers=settings.workday_max_workers,
                serial_clusters=settings.workday_serial_clusters,
                search_keywords=settings.workday_search_keywords,
                max_jobs_per_keyword=settings.workday_max_jobs_per_keyword,
                max_seconds_per_company=settings.workday_max_seconds_per_company,
                max_location_lookups=settings.workday_max_location_lookups,
                retry_seconds=settings.workday_retry_seconds,
                title_filter=build_title_prefilter(config.get('filtering') or config.get('filters')),
                # "N Locations" lookups only for titles that can be curated (the full title rules).
                location_title_filter=_title_rules(config.get('filtering') or config.get('filters') or {}),
            )
        if name == 'graphql':
            return partial(fetch_all_graphql_jobs, units, settings)
        raise ValueError(f"no fetcher for source {name!r}")

    return {name: fetcher(name, list(spec.units)) for name, spec in source_registry(config).items()}


def _workday_companies(config: Mapping[str, Any]) -> list[dict[str, Any]]:
    return ((config.get("apis") or {}).get("workday") or {}).get("companies") or []


def _with_waiting_workday_first(config: Mapping[str, Any], answered: Mapping[str, str]) -> dict[str, Any]:
    """Copy of ``config`` whose Workday employers are asked longest-waiting first."""
    companies = _workday_companies(config)
    if not companies or not answered:
        return dict(config)
    apis = config["apis"]
    workday = {**apis["workday"], "companies": longest_waiting_first(companies, answered)}
    return {**config, "apis": {**apis, "workday": workday}}


def fetch_all_sources(plan: Mapping[str, SourceFetcher], max_workers: int) -> dict[str, SourceResult]:
    """Run every planned source concurrently; a crashing source becomes an error result."""
    results: dict[str, SourceResult] = {}
    with ThreadPoolExecutor(max_workers=max(1, max_workers)) as executor:
        futures = {name: executor.submit(fetcher) for name, fetcher in plan.items()}
        for name, future in futures.items():
            try:
                result = future.result()
                logger.info("  ✅ %s: %s jobs collected", name.upper(), len(result.jobs))
            except Exception as exc:
                logger.error("  ❌ %s failed: %s", name.upper(), exc)
                result = SourceResult.failure(name, name, KIND_UNEXPECTED, f"{type(exc).__name__}: {exc}")
            results[name] = result
    return results


def _log_config_summary(config: Mapping[str, Any]) -> None:
    registry = source_registry(config)
    logger.info("\n📋 Configuration loaded (enabled sources):")
    for name, spec in registry.items():
        logger.info("   %s: %s %s", name, spec.unit_count, 'companies' if spec.company_api else 'queries')
    logger.info("   TOTAL: %s", sum(spec.unit_count for spec in registry.values()))
    logger.info("=" * 60)


def check_partial_collapse(
    previous: PreviousRun,
    published_total: int,
    raw_source_counts: Mapping[str, int],
    *,
    workday: SourceResult | None = None,
    published_jobs: list[dict[str, Any]] | None = None,
) -> list[str]:
    """Reasons this run looks like a partial collapse (empty list = safe to publish).

    * nothing to publish at all;
    * the published total fell by more than :data:`MAX_TOTAL_DROP_RATIO`
      versus the previous run;
    * a source fetched this run returned 0 jobs after returning more than
      :data:`SOURCE_COLLAPSE_MIN_PREVIOUS` last time (sources not fetched this
      run — disabled in config — are not compared);
    * Workday reported HTTP 429 and lost more than :data:`MAX_WORKDAY_DROP_RATIO`
      of its open listings. All Workday employers count, not only the limited
      ones: the limited set changes every run and by definition returned less.
    """
    problems: list[str] = []
    if published_total == 0:
        problems.append("0 jobs to publish")
    previous_total = previous.total_jobs
    if previous_total and published_total < previous_total * (1 - MAX_TOTAL_DROP_RATIO):
        drop = 1 - published_total / previous_total
        problems.append(
            f"published jobs fell {drop:.0%} ({previous_total} → {published_total}); "
            f"limit is {MAX_TOTAL_DROP_RATIO:.0%}"
        )
    for name, count in raw_source_counts.items():
        before = previous.raw_source_counts.get(name, 0)
        if count == 0 and before > SOURCE_COLLAPSE_MIN_PREVIOUS:
            problems.append(f"source {name} returned 0 jobs (previous run: {before})")
    if workday is not None and published_jobs is not None:
        limited = any(e.source == "workday" and e.status == 429 for e in workday.errors)
        before = sum(previous.workday_counts.values())
        after = sum(workday_counts(published_jobs).values())
        if limited and before > SOURCE_COLLAPSE_MIN_PREVIOUS and after < round(before * (1 - MAX_WORKDAY_DROP_RATIO), 6):
            problems.append(f"Workday was rate limited and lost more than {MAX_WORKDAY_DROP_RATIO:.0%} "
                            f"of its open jobs ({before} → {after})")
    return problems


def _enforce_collapse_guard(problems: list[str], previous: PreviousRun, allow_drop: bool) -> None:
    if not problems:
        return
    if allow_drop:
        annotate("warning", f"Partial-collapse guard overridden by {ALLOW_DROP_ENV}=1: {'; '.join(problems)}")
        return
    raise PublishGuardError([
        *problems,
        f"compared with the previous run from {previous.origin}; set {ALLOW_DROP_ENV}=1 to publish anyway",
    ])


def _sync_readme(repo_root: Path, jobs_path: Path) -> list[str]:
    """Refresh the auto-managed README regions after a scrape.

    README.md is hand-edited *except* the <!-- COUNT:<id> --> digits + "Last
    updated" line (sync_readme_counts, from jobs.json), the
    <!-- CATEGORY-LISTINGS --> block (sync_readme_jobs, from jobs.json) and the
    boards_* COUNT markers + <!-- COMPANY-LISTINGS --> block
    (sync_readme_companies, from config.yml). Returns one message per failed
    sync (e.g. the duplicate-marker ValueError); the caller fails the run on any.
    """
    from sync_readme_companies import sync_readme_companies
    from sync_readme_counts import sync_readme_counts
    from sync_readme_jobs import sync_readme_jobs

    errors: list[str] = []
    syncs = (
        ('count', lambda: sync_readme_counts(repo_root, jobs_path=jobs_path)),
        ('job-table', lambda: sync_readme_jobs(repo_root, jobs_path=jobs_path)),
        ('companies', lambda: sync_readme_companies(repo_root)),
    )
    for name, sync in syncs:
        try:
            sync()
        except Exception as exc:
            errors.append(f"README {name} sync failed: {type(exc).__name__}: {exc}")
    return errors


def _save_history(jobs: list[dict[str, Any]], settings: Settings) -> list[str]:
    # A corrupt history file is left untouched and flagged, but must not block
    # publishing the job board, which does not depend on it (owner decision).
    # Failing to *write* a readable history is a real failure.
    try:
        if not save_market_history(jobs, settings.history_path):
            return [f"market history write failed: {settings.history_path}"]
    except MarketHistoryError as exc:
        annotate("error", f"Market history not updated (file left untouched): {exc}")
    return []


def _publish(
    safe_jobs: list[dict[str, Any]],
    jobs_json: dict[str, Any],
    source_results: Mapping[str, SourceResult],
    start_time: float,
    config: Mapping[str, Any],
    settings: Settings,
    url_blocked_count: int,
    sync_readme: bool,
    extended_json: dict[str, Any] | None = None,
    near_misses: Sequence[dict[str, Any]] = (),
    corpus_json: dict[str, Any] | None = None,
    workday_employers: Mapping[str, Any] | None = None,
) -> list[str]:
    """Write every artifact; return the failures (each artifact is attempted regardless)."""
    errors = _save_history(safe_jobs, settings)

    jobs_written = True
    try:
        write_jobs_artifacts(settings.output_dir, jobs_json, safe_jobs, extended_json)
    except (OSError, ValueError) as exc:
        jobs_written = False
        errors.append(f"jobs.json/jobs-index.json/descriptions write failed: {exc}")

    if corpus_json is not None and write_corpus_index(settings.output_dir, corpus_json) is None:
        errors.append("corpus-index.json write failed")
    if generate_rss_feeds(jobs_json['jobs'], settings.output_dir, site_url=settings.site_url) is None:
        errors.append("feed.xml / feeds/*.xml write failed")
    health = generate_health_json(
        safe_jobs, source_results, start_time, config, settings.output_dir, url_blocked_count=url_blocked_count,
        near_misses=near_misses, corpus_total=corpus_json['meta']['total'] if corpus_json else None,
        workday_employers=workday_employers,
    )
    if health is None:
        errors.append("health.json write failed")

    if sync_readme and jobs_written:
        errors.extend(_sync_readme(settings.repo_root, settings.jobs_json_path))
    return errors


def run(
    config: Mapping[str, Any],
    settings: Settings,
    *,
    sync_readme: bool = True,
    previous: PreviousRun | None = None,
    allow_drop: bool = False,
    recover_outage: bool = False,
) -> RunSummary:
    """Fetch, process and publish one scrape. Returns a :class:`RunSummary`.

    ``previous`` is the last published run (default: whatever is in the output
    dir — never the network; :func:`main` passes the live site's). Raises
    :class:`PublishGuardError` before writing anything when the run looks like
    a partial collapse, unless ``allow_drop``.
    """
    start_time = time.time()
    _log_config_summary(config)
    if previous is None:
        previous = load_local_previous_run(settings.output_dir)

    logger.info("\n📡 Phase 1: Fetching jobs from all sources in parallel...")
    plan = plan_sources(_with_waiting_workday_first(config, previous.workday_answered), settings)
    source_results = fetch_all_sources(plan, settings.orchestrator_workers)
    all_jobs: list[dict[str, Any]] = [job for result in source_results.values() for job in result.jobs]
    raw_source_counts = {name: len(result.jobs) for name, result in source_results.items()}
    logger.info("\n📊 Total jobs fetched: %s", len(all_jobs))

    logger.info("\n🔄 Phase 2: Deduplicating jobs...")
    fetched_at = datetime.now(UTC)
    workday_result = source_results.get("workday", SourceResult())
    kept_jobs = keep_last_known(workday_result, previous.workday_jobs, now=fetched_at)
    workday_employers = employer_report(
        [company["name"] for company in _workday_companies(config) if company.get("name")],
        workday_result, kept_jobs, previous.workday_answered, now=fetched_at,
    ) if "workday" in source_results else None
    if kept_jobs:
        logger.info("   Kept %s last known jobs of %s rate-limited Workday employers",
                    len(kept_jobs), len({job["company"] for job in kept_jobs}))
    # Kept jobs go last, so a copy fetched this run wins.
    unique_jobs = deduplicate_jobs([*all_jobs, *kept_jobs])
    logger.info("   Jobs after deduplication: %s", len(unique_jobs))

    logger.info("\n⚙️ Phase 3: Filtering and enriching jobs...")
    filtered_jobs, near_misses = partition_jobs(unique_jobs, dict(config))
    logger.info("   Jobs after filtering: %s (+ %s near misses)", len(filtered_jobs), len(near_misses))
    # Greenhouse is listed without descriptions; fetch them for survivors only
    # (near misses too, so their flags and closed state are read, not guessed).
    filtered_jobs = hydrate_greenhouse_descriptions(filtered_jobs, timeout=settings.http_timeout)
    near_misses = hydrate_greenhouse_descriptions(near_misses, timeout=settings.http_timeout)
    enriched_jobs = sanitize_nan(enrich_jobs(filtered_jobs))
    enriched_near = sanitize_nan(enrich_jobs(near_misses))
    logger.info("   Jobs enriched with categories and flags")

    # Publish-time URL safety gate: drop any job whose URL is not a public
    # http(s) link before anything is written. See scripts/url_safety.py.
    safe_jobs, url_blocked_count, url_blocked_samples = filter_safe_jobs(enriched_jobs)
    safe_near, near_blocked, _ = filter_safe_jobs(enriched_near)
    url_blocked_count += near_blocked
    if url_blocked_count:
        logger.warning("🛡️  URL safety: blocked %s job(s) with unsafe/missing URLs", url_blocked_count)
        for sample in url_blocked_samples:
            logger.warning("      • %s", sample)

    jobs_json = generate_jobs_json(safe_jobs, dict(config), previous_first_seen=previous.first_seen)
    extended_json = generate_extended_json(safe_near, previous_first_seen=previous.first_seen)
    # Every unique posting, titles only, tier-tagged: the data foundation under the two tiers.
    corpus_json = build_corpus_index(unique_jobs, safe_jobs, safe_near)
    published_total = jobs_json['meta']['total_jobs']
    # Only the comparison changes. Health must still report the actual zero counts.
    guard_counts = raw_source_counts.copy()
    if recover_outage:
        registry = source_registry(config)
        for name in ("rippling", "icims"):
            result = source_results.get(name)
            if result is None or result.jobs or result.raw_count or not result.errors:
                continue
            spec = registry.get(name)
            if not spec or {unit["name"] for unit in spec.units} != {error.company for error in result.errors}:
                continue
            if all(error.kind in {KIND_FORBIDDEN, KIND_NETWORK, KIND_TIMEOUT} for error in result.errors):
                annotate("warning", f"Manual outage recovery: {name} unavailable, skipping its zero-count check")
                del guard_counts[name]
    problems = check_partial_collapse(previous, published_total, guard_counts,
                                      workday=source_results.get("workday"), published_jobs=jobs_json["jobs"])
    _enforce_collapse_guard(problems, previous, allow_drop)

    errors = _publish(safe_jobs, jobs_json, source_results, start_time, config, settings,
                      url_blocked_count, sync_readme, extended_json=extended_json, near_misses=safe_near,
                      corpus_json=corpus_json, workday_employers=workday_employers)
    return RunSummary(
        total_fetched=len(all_jobs),
        published_jobs=published_total,
        source_results=source_results,
        url_blocked_count=url_blocked_count,
        elapsed_seconds=time.time() - start_time,
        errors=tuple(errors),
    )


def main(
    config_path: Path | None = None,
    env: Mapping[str, str] | None = None,
    fetch_previous: JsonFetcher | None = None,
) -> int:
    """CLI entrypoint: load config.yml + env, run the pipeline, report timing.

    The previous run is read from the output dir, else fetched from the live
    site (``fetch_previous``, default an HTTP fetcher). Exits 1 when the
    partial-collapse guard refuses to publish or any artifact write / README
    sync failed; each problem is reported as ``::error::``.
    """
    env = os.environ if env is None else env
    configure_logging()
    logger.info("🚀 Starting job aggregation (PARALLEL MODE)...")
    logger.info("=" * 60)

    config = load_config(config_path or DEFAULT_CONFIG_PATH)
    settings = build_settings(config, env)
    describe_settings(settings)
    previous = load_previous_run(settings.output_dir, settings.site_url,
                                 fetch=fetch_previous or http_json_fetcher())
    logger.info("   Previous run: %s (total_jobs=%s)", previous.origin, previous.total_jobs)

    try:
        summary = run(config, settings, previous=previous,
                      recover_outage=env.get("NGJ_RECOVER_OUTAGE") == "1",
                      allow_drop=(env.get(ALLOW_DROP_ENV) or "").strip() == "1")
    except PublishGuardError as exc:
        for problem in exc.problems:
            annotate("error", f"Partial-collapse guard: {problem}")
        logger.error("❌ Refusing to publish: no artifacts were written.")
        return 1

    logger.info("\n" + "=" * 60)
    logger.info("❌ Job aggregation finished with errors" if summary.errors else "✅ Job aggregation complete!")
    logger.info(
        "⏱️  Total execution time: %.1f seconds (%.1f minutes)",
        summary.elapsed_seconds, summary.elapsed_seconds / 60,
    )
    logger.info("📊 Final job count: %s", summary.published_jobs)
    logger.info("=" * 60)
    for error in summary.errors:
        annotate("error", error)
    return 1 if summary.errors else 0
