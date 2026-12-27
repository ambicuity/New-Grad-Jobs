"""Workday jobs kept from the last published run while an employer is rate limited.

Workday answers HTTP 429 to a different set of employers each run. Without
this, every job of a refused employer left the board until a later run got
through. A kept job carries ``last_checked``, the time a run last saw it on the
employer's board, and leaves :data:`MAX_KEEP_AGE` after that. An employer that
answers in full always replaces its kept jobs, so closed roles go at once.

health.json ``workday_employers`` records when each employer last answered in
full; the next run asks the ones that have waited longest first.
"""

from __future__ import annotations

from collections.abc import Iterable, Mapping, Sequence
from datetime import UTC, datetime, timedelta
from typing import Any

from contracts import compute_job_id
from ngj.models import SourceResult

# Longer keeps more closed roles on the board; shorter loses more open ones.
MAX_KEEP_AGE = timedelta(hours=72)

_SOURCE = "workday"
_HTTP_TOO_MANY_REQUESTS = 429
_REQUIRED_TEXT = ("company", "title", "url", "posted_at")
# What the adapter returns; the rest (category, flags, ...) is computed again by this run's rules.
_KEPT_FIELDS = (*_REQUIRED_TEXT, "location", "source", "description")


def previous_workday_jobs(rows: Iterable[Any], generated_at: Any) -> tuple[dict[str, Any], ...]:
    """Open Workday jobs of a published run, each with ``last_checked``.

    A row without its own ``last_checked`` was fetched by that run, at ``generated_at``.
    """
    jobs = []
    for row in rows:
        if not isinstance(row, dict) or row.get("source") != "Workday" or row.get("is_closed"):
            continue
        checked = row.get("last_checked") or generated_at
        if _parse_time(checked) is None or not all(isinstance(row.get(f), str) and row[f] for f in _REQUIRED_TEXT):
            continue
        jobs.append({**{f: _text(row.get(f)) for f in _KEPT_FIELDS}, "last_checked": checked})
    return tuple(jobs)


def keep_last_known(
    workday: SourceResult, previous_jobs: Iterable[Mapping[str, Any]], *, now: datetime,
) -> list[dict[str, Any]]:
    """Previous jobs of the employers that were rate limited this run and did not return them."""
    limited = {error.company for error in workday.errors if error.status == _HTTP_TOO_MANY_REQUESTS}
    if not limited:
        return []
    returned = {compute_job_id(job) for job in workday.jobs}
    return [
        dict(job) for job in previous_jobs
        if job["company"] in limited and _is_fresh_enough(job["last_checked"], now)
        and compute_job_id(dict(job)) not in returned
    ]


def previous_answers(health: Any) -> dict[str, str]:
    """Employer → when it last answered in full, from a published health.json (unreadable entries dropped)."""
    report = health.get("workday_employers") if isinstance(health, dict) else None
    answered = report.get("last_answered") if isinstance(report, dict) else None
    if not isinstance(answered, dict):
        return {}
    return {name: at for name, at in answered.items() if _parse_time(at) is not None}


def longest_waiting_first(
    companies: Sequence[dict[str, Any]], answered: Mapping[str, str],
) -> list[dict[str, Any]]:
    """Companies by last full answer, oldest first; one with no known answer has waited longest."""
    never = datetime.min.replace(tzinfo=UTC)
    return sorted(companies, key=lambda company: _parse_time(answered.get(company.get("name") or "")) or never)


def employer_report(
    names: Iterable[str],
    workday: SourceResult,
    kept_jobs: Sequence[Mapping[str, Any]],
    previously_answered: Mapping[str, str],
    *,
    now: datetime,
) -> dict[str, Any]:
    """health.json ``workday_employers``: how current each configured employer's jobs are."""
    configured = list(dict.fromkeys(names))
    failed = {error.company for error in workday.errors}
    if _SOURCE in failed:  # the whole source crashed: nobody answered
        failed.update(configured)
    limited = {error.company for error in workday.errors if error.status == _HTTP_TOO_MANY_REQUESTS}
    last_answered = {
        name: now.isoformat() if name not in failed else previously_answered[name]
        for name in configured if name not in failed or name in previously_answered
    }
    return {
        "answered": sum(1 for name in configured if name not in failed),
        "rate_limited": len(limited),
        # Kept before this run's dedup and filters, so a few may not be published.
        "with_kept_jobs": len({job["company"] for job in kept_jobs}),
        "kept_jobs": len(kept_jobs),
        # Rate limited with no full answer on record in the last 72 hours: nothing is left to keep.
        "no_answer_72h": sum(1 for name in limited if not _is_fresh_enough(last_answered.get(name), now)),
        "last_answered": last_answered,
    }


def _is_fresh_enough(last_checked: Any, now: datetime) -> bool:
    checked = _parse_time(last_checked)
    return checked is not None and timedelta(0) <= now - checked <= MAX_KEEP_AGE


def _text(value: Any) -> str:
    return value if isinstance(value, str) else ""


def _parse_time(value: Any) -> datetime | None:
    """Aware datetime, or None for a missing or malformed value (previous artifacts are external input)."""
    if not isinstance(value, str):
        return None
    try:
        parsed = datetime.fromisoformat(value)
    except ValueError:
        return None
    return parsed if parsed.tzinfo else parsed.replace(tzinfo=UTC)
