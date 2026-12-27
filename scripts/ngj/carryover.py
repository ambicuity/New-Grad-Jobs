"""Workday jobs kept from the last published run while an employer is rate limited.

Workday answers HTTP 429 to a different set of employers each run. Without
this, every job of a refused employer left the board until a later run got
through. A kept job carries ``last_checked``, the time a run last saw it on the
employer's board, and leaves :data:`MAX_KEEP_AGE` after that. An employer that
answers in full always replaces its kept jobs, so closed roles go at once.
"""

from __future__ import annotations

from collections.abc import Iterable, Mapping
from datetime import UTC, datetime, timedelta
from typing import Any

from contracts import compute_job_id
from ngj.models import SourceResult

# Longer keeps more closed roles on the board; shorter loses more open ones.
MAX_KEEP_AGE = timedelta(hours=72)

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
