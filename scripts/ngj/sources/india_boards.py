"""Indian job-board adapter: postings from six metros, one public JSON API.

The board serves every city's postings through one JSON API:

    GET <base>/api/v1/jobs/hubs/<hub>/jobs?page=N&limit=100
    GET <base>/api/v1/jobs/<id>/public

The list carries the title, company, city, posting date and salary; the detail
adds the apply link, the structured location and the description. So a city is
read in two passes: the list, then the detail of each posting.

Two rules make the published data safe to publish:

* **The published URL is the original posting.** It is read from the detail's
  apply link, which points at the board that lists the posting or at the
  employer's own careers site. The board's own mirror of a posting is never
  published, so a reader always lands on the employer's page and a published
  URL never names this board.
* **The published ``source`` comes from the apply link's host**, not from the
  board's ``via`` field. ``via`` names the board a posting was collected from
  and is demonstrably wrong for some postings (a row tagged with one board
  carried a link to an employer's ATS), while the apply link always names
  where the posting really lives.

Every posting the run saw becomes one job, whether or not its title can pass
:func:`ngj.filters.passes_title_rules`; the ones that fail the title rules
stay in the Explore corpus and never reach the curated board.
"""

from __future__ import annotations

import logging
import threading
from collections.abc import Callable, Mapping, Sequence
from concurrent.futures import ThreadPoolExecutor
from typing import Any
from urllib.parse import urlparse

from ngj import http as ngj_http
from ngj.compensation import bounded_comp
from ngj.filters import passes_title_rules
from ngj.models import KIND_CONFIG, KIND_HTTP, SourceError, SourceResult
from ngj.settings import DEFAULT_HTTP_TIMEOUT, Settings

logger = logging.getLogger(__name__)

SOURCE = "india_boards"
# Log-only name of the adapter; never published as a job's source.
DISPLAY_LABEL = "Indian job boards"
LIST_PATH = "/api/v1/jobs/hubs/{hub}/jobs"
DETAIL_PATH = "/api/v1/jobs/{id}/public"
# The API caps a page at 100 rows no matter what ``limit`` asks for.
PAGE_SIZE = 100
# A detail that answers one of these means the posting closed between the list
# and the detail request: the posting is dropped, not an error.
GONE_STATUSES = frozenset({404, 410})
# Ceiling on parallel requests, whatever config.yml asks for.
MAX_WORKERS = 64

# Where a posting really lives, read off the apply link's host. These are the
# public job boards the postings are listed on; any other host is the
# employer's own careers site.
BOARD_HOST_LABELS: dict[str, str] = {
    "naukri.com": "Naukri",
    "foundit.in": "Foundit",
    "instahyre.com": "Instahyre",
    "iimjobs.com": "IIM Jobs",
    "hirist.com": "Hirist",
}
# The board's own ``via`` field, used only when a posting has no apply link.
VIA_LABELS: dict[str, str] = {
    "naukri": "Naukri",
    "foundit": "Foundit",
    "instahyre": "Instahyre",
    "iimjobs": "IIM Jobs",
    "hirist": "Hirist",
}
EMPLOYER_LABEL = "Employer Careers Site"


def _host(url: Any) -> str:
    """Lower-cased hostname of a URL, or "" when it has none."""
    try:
        return (urlparse(str(url or "")).hostname or "").lower()
    except ValueError:
        return ""


def source_label(url: str, via: str = "") -> str:
    """The board an apply link points at, else the employer's careers site.

    An apply link is the only trustworthy answer: it names where the posting
    really lives. The board's ``via`` field is used only when a posting has no
    apply link at all, and never overrides a link that says otherwise.
    """
    if url:
        host = _host(url)
        for domain, label in BOARD_HOST_LABELS.items():
            if host == domain or host.endswith(f".{domain}"):
                return label
        return EMPLOYER_LABEL
    return VIA_LABELS.get(str(via or "").strip().lower(), EMPLOYER_LABEL)


def _apply_link(detail: Mapping[str, Any]) -> str:
    """The first http(s) apply link of a posting, or ""."""
    for entry in detail.get("applyLinks") or ():
        if not isinstance(entry, Mapping):
            continue
        link = str(entry.get("link") or "").strip()
        if link.startswith("https://") or link.startswith("http://"):
            return link
    return ""


def _location(detail: Mapping[str, Any], row: Mapping[str, Any]) -> str:
    """The posting's city, state and country, else the list row's bare city."""
    parts: list[str] = []
    for entry in detail.get("locations") or ():
        if not isinstance(entry, Mapping):
            continue
        pieces = [str(entry.get(key) or "").strip() for key in ("city", "state", "country")]
        text = ", ".join(piece for piece in pieces if piece)
        if text and text not in parts:
            parts.append(text)
    if parts:
        return "; ".join(parts)
    return str(row.get("location") or "").strip()


def _comp(detail: Mapping[str, Any]) -> dict[str, Any] | None:
    """The posting's yearly pay range, when it is within the INR bounds."""
    try:
        return bounded_comp(detail.get("salaryMin"), detail.get("salaryMax"), SOURCE, currency="INR")
    except (TypeError, ValueError):
        return None


def _to_job(row: Mapping[str, Any], detail: Mapping[str, Any], own_host: str) -> dict[str, Any] | None:
    """One posting as a job dict, or None when it must not be published."""
    if detail.get("softDeleted"):
        return None
    # The detail is authoritative: a posting whose detail carries no title is a
    # broken record and is not published.
    title = str(detail.get("title") or "").strip()
    if not title:
        return None
    company = detail.get("company")
    company_name = str((company or {}).get("name") if isinstance(company, Mapping) else "").strip()
    link = _apply_link(detail)
    via = str(detail.get("via") or row.get("via") or "")
    return {
        "company": company_name or str(row.get("company") or "").strip(),
        "title": title,
        "location": _location(detail, row),
        # The board's own page for a posting is never published: an apply link
        # that points back at this host is dropped rather than leaked.
        "url": link if link and _host(link) != own_host else "",
        "posted_at": str(detail.get("metadataPostedAt") or row.get("postedAt") or ""),
        "source": source_label(link, via),
        "description": "",
        "description_html": str(detail.get("description") or ""),
        "comp": _comp(detail),
    }


def _row_job(row: Mapping[str, Any]) -> dict[str, Any]:
    """A posting seen only in the list: no apply link, no description."""
    return {
        "company": str(row.get("company") or "").strip(),
        "title": str(row.get("title") or "").strip(),
        "location": str(row.get("location") or "").strip(),
        "url": "",
        "posted_at": str(row.get("postedAt") or ""),
        "source": VIA_LABELS.get(str(row.get("via") or "").strip().lower(), EMPLOYER_LABEL),
        "description": "",
        "description_html": "",
        "comp": None,
    }


def _list_parser(state: dict[str, int]) -> Callable[[Any], SourceResult | None]:
    """Parse one list page; ``state`` collects the hub's page and total counts."""

    def parse(data: Any) -> SourceResult | None:
        if not isinstance(data, dict):
            return None
        rows = data.get("jobs")
        if not isinstance(rows, list):
            return None
        for key in ("pages", "total"):
            value = data.get(key)
            state[key] = value if isinstance(value, int) and not isinstance(value, bool) else 0
        items = tuple(row for row in rows if isinstance(row, dict) and row.get("id"))
        return SourceResult(jobs=items, raw_count=len(items))

    return parse


def _detail_parser(data: Any) -> SourceResult | None:
    job = data.get("job") if isinstance(data, dict) else None
    return SourceResult(jobs=(job,), raw_count=1) if isinstance(job, dict) else None


def _list_url(base_url: str, hub_slug: str, page: int) -> str:
    return f"{base_url.rstrip('/')}{LIST_PATH.format(hub=hub_slug)}?page={page}&limit={PAGE_SIZE}"


def _detail_url(base_url: str, job_id: str) -> str:
    return f"{base_url.rstrip('/')}{DETAIL_PATH.format(id=job_id)}"


def _fetch_hub_list(
    hub_name: str,
    base_url: str,
    hub_slug: str,
    max_jobs: int,
    timeout: int,
    max_workers: int,
    request_slots: threading.Semaphore | None = None,
) -> tuple[list[dict[str, Any]], list[SourceError], int]:
    """Every list row of one city (up to ``max_jobs``), its errors and its raw count."""
    state: dict[str, int] = {}
    first = ngj_http.fetch_json_with_retry(
        hub_name, SOURCE, DISPLAY_LABEL, _list_url(base_url, hub_slug, 1), _list_parser(state), timeout=timeout)
    if first.errors:
        return [], list(first.errors), 0

    rows: list[dict[str, Any]] = list(first.jobs)
    raw_count = first.raw_count
    pages = state.get("pages") or 1
    max_pages = max(1, -(-max_jobs // PAGE_SIZE)) if max_jobs > 0 else pages
    remaining = list(range(2, min(pages, max_pages) + 1))
    errors: list[SourceError] = []

    def fetch_page(page: int) -> SourceResult:
        if request_slots is None:
            return _read_page(hub_name, base_url, hub_slug, page, timeout)
        with request_slots:
            return _read_page(hub_name, base_url, hub_slug, page, timeout)

    if remaining:
        with ThreadPoolExecutor(max_workers=max(1, min(max_workers, len(remaining)))) as executor:
            for result in executor.map(fetch_page, remaining):
                raw_count += result.raw_count
                if result.errors:
                    errors.extend(result.errors)
                    continue
                rows.extend(result.jobs)
    return rows[:max_jobs] if max_jobs > 0 else rows, errors, raw_count


def _read_page(hub_name: str, base_url: str, hub_slug: str, page: int, timeout: int) -> SourceResult:
    """One page of a city's postings."""
    return ngj_http.fetch_json_with_retry(
        hub_name, SOURCE, DISPLAY_LABEL, _list_url(base_url, hub_slug, page), _list_parser({}), timeout=timeout)


def _fetch_details(
    hub_name: str,
    base_url: str,
    rows: Sequence[Mapping[str, Any]],
    timeout: int,
    max_workers: int,
    request_slots: threading.Semaphore | None = None,
) -> tuple[dict[str, dict[str, Any]], set[str], list[SourceError]]:
    """The detail document of every posting, keyed by posting id.

    Returns the details, the ids of postings that closed before their detail
    could be read, and the errors of the postings that failed for another
    reason.
    """
    details: dict[str, dict[str, Any]] = {}
    closed: set[str] = set()
    errors: list[SourceError] = []
    if not rows:
        return details, closed, errors

    def fetch(row: Mapping[str, Any]) -> tuple[str, SourceResult]:
        job_id = str(row.get("id"))
        if request_slots is None:
            result = _read_detail(hub_name, base_url, job_id, timeout)
        else:
            with request_slots:
                result = _read_detail(hub_name, base_url, job_id, timeout)
        return job_id, result

    with ThreadPoolExecutor(max_workers=max(1, min(max_workers, len(rows)))) as executor:
        for job_id, result in executor.map(fetch, rows):
            if not result.errors:
                details[job_id] = result.jobs[0]
                continue
            # A posting that closed between the list and the detail request is
            # dropped; every other failure keeps the posting (its list row is
            # enough for the corpus) and is reported.
            if all(error.kind == KIND_HTTP and error.status in GONE_STATUSES for error in result.errors):
                closed.add(job_id)
                continue
            errors.extend(result.errors)
    return details, closed, errors


def _read_detail(hub_name: str, base_url: str, job_id: str, timeout: int) -> SourceResult:
    """One posting's detail document (quiet: one line per posting would flood the log)."""
    return ngj_http.fetch_json_with_retry(
        hub_name, SOURCE, DISPLAY_LABEL, _detail_url(base_url, job_id), _detail_parser,
        timeout=timeout, quiet=True)


def fetch_india_boards_jobs(
    hub_name: str,
    base_url: str,
    hub_slug: str,
    *,
    filtering: Mapping[str, Any] | None = None,
    max_jobs: int = 40000,
    max_details: int = 0,
    timeout: int = DEFAULT_HTTP_TIMEOUT,
    max_workers: int = 16,
    request_slots: threading.Semaphore | None = None,
) -> SourceResult:
    """Fetch one city: the list of postings, then each posting's detail.

    ``max_details`` bounds the detail requests per city (0 = every posting);
    postings over the bound keep their list row, without an apply link.
    """
    if not base_url or not hub_slug:
        message = f"invalid hub configuration: base_url={base_url!r} slug={hub_slug!r}"
        return SourceResult(errors=(SourceError(hub_name, SOURCE, KIND_CONFIG, None, message),))

    rows, list_errors, raw_count = _fetch_hub_list(
        hub_name, base_url, hub_slug, max_jobs, timeout, max_workers, request_slots)
    errors = list(list_errors)
    if list_errors:
        return SourceResult(errors=tuple(errors), raw_count=raw_count)

    # Deduplicate the city's rows: the same posting can be listed twice.
    unique: dict[str, dict[str, Any]] = {}
    for row in rows:
        unique.setdefault(str(row.get("id")), dict(row))
    ordered = list(unique.values())

    selected = ordered
    if max_details > 0 and len(ordered) > max_details:
        # Postings that can reach the board first, then the rest.
        selected = sorted(ordered, key=lambda row: not _can_pass(row, filtering))
        selected = selected[:max_details]

    details, closed, detail_errors = _fetch_details(
        hub_name, base_url, selected, timeout, max_workers, request_slots)
    errors.extend(detail_errors)

    own_host = _host(base_url)
    jobs: list[dict[str, Any]] = []
    for row in ordered:
        job_id = str(row.get("id"))
        if job_id in closed:
            continue
        detail = details.get(job_id)
        job = _to_job(row, detail, own_host) if detail is not None else _row_job(row)
        if job is not None:
            jobs.append(job)
    return SourceResult(jobs=tuple(jobs), errors=tuple(errors), raw_count=raw_count)


def _can_pass(row: Mapping[str, Any], filtering: Mapping[str, Any] | None) -> bool:
    """Whether a posting's title can pass the title rules (see ngj.filters)."""
    rules = filtering or {}
    if not (rules.get("new_grad_signals") and rules.get("track_signals")):
        return False
    return passes_title_rules(str(row.get("title") or ""), dict(rules))


def fetch_all_india_boards_jobs(
    hubs: Sequence[Mapping[str, Any]],
    settings: Settings,
    *,
    filtering: Mapping[str, Any] | None = None,
) -> SourceResult:
    """Fetch every configured city in parallel; per-city errors travel with the jobs.

    The cities run in parallel but share one pool of request slots, so the
    board sees a bounded request rate no matter how many cities are configured.
    """
    base_url = settings.india_boards_base_url
    slots = threading.BoundedSemaphore(max(1, min(settings.india_boards_max_workers, MAX_WORKERS)))

    def fetch(hub: Mapping[str, Any]) -> SourceResult:
        return fetch_india_boards_jobs(
            str(hub.get("name") or "India"), base_url, str(hub.get("slug") or ""),
            filtering=filtering,
            max_jobs=settings.india_boards_max_jobs_per_hub,
            max_details=settings.india_boards_max_details_per_hub,
            timeout=settings.india_boards_timeout,
            max_workers=settings.india_boards_max_workers,
            request_slots=slots)

    return ngj_http.fan_out(
        list(hubs),
        fetch,
        max_workers=max(1, len(hubs)),
        source=SOURCE,
        describe=lambda hub: str(hub.get("name") or "<unknown>"),
        label=DISPLAY_LABEL,
        noun="cities",
    )
