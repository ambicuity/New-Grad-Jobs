"""Workday CXS jobs API adapter (``https://<host>/wday/cxs/<tenant>/<site>/jobs``).

Search strategy
---------------
Big tenants list thousands of jobs, and the unfiltered listing is ordered by
Workday's own relevance, so a plain ``searchText: ""`` crawl capped at a few
hundred jobs silently dropped most new-grad roles (NVIDIA: 2 of ~30 filter
survivors were in the first 200). When ``search_keywords`` are configured
(``apis.workday.search_filters.title_keywords``), each keyword is searched
separately and results are merged by ``externalPath``. Workday ranks keyword
matches by relevance, so paging a keyword stops as soon as a page contains no
title that passes the optional ``title_filter`` (a cheap title-only
pre-check), or the per-keyword cap is hit.

Errors
------
HTTP 422 with an empty message means the tenant/site in ``workday_url`` does
not exist on that ``wdN`` data centre (it is not a CSRF problem: the CXS API
answers without a token). It is reported as a config error so the entry gets
fixed rather than retried.

Refusals (HTTP 429)
-------------------
Workday refuses most employers of a cluster at once, often from the first
request of a run. The response is a Cloudflare bot check (``cf-mitigated:
challenge``), not a limit on our request rate, so slowing down does not lift
it. We do not try to pass it. An employer refused in the first pass is asked
once more after all of them had their turn: one request at a time per cluster,
with a pause between employers, for at most ``retry_seconds`` (0: no retry). A
cluster that refuses ``MAX_REFUSED_IN_A_ROW`` employers in a row is left alone
until the next run.

Locations
---------
The listing reports a posting with several locations as ``"2 Locations"``,
which the location gate cannot judge, so such postings used to pass even when
every location was abroad (#427). For each one whose title passes
``location_title_filter`` (the full title rules; ``title_filter`` when unset), the job endpoint (``GET /wday/cxs/<tenant>/<site><externalPath>``)
gives ``location`` (with its ``country``) and ``additionalLocations``; they
replace the placeholder. Lookups are capped per company and respect the time
budget, a few at a time (``keyword_workers``). A failed lookup keeps the posting as listed; a 403/429 also stops the
company's remaining lookups (a 403 counts toward the tenant cooldown). Additional
locations carry no country and are read as written. On boards that list only
campuses, hospitals or city names, ``resolve_country: true`` uses the remaining
lookup budget for those labels. A failed lookup leaves the original label intact.
"""

from __future__ import annotations

import json
import logging
import re
import threading
import time
from collections.abc import Callable, Sequence
from concurrent.futures import ThreadPoolExecutor, as_completed
from dataclasses import dataclass, field
from typing import Any
from urllib.parse import unquote, urlparse

import requests

from ngj import http as ngj_http
from ngj.locations import LOCATION_COUNT_RE
from ngj.models import (
    KIND_CONFIG,
    KIND_HTTP,
    KIND_NETWORK,
    KIND_PARSE,
    KIND_TIMEOUT,
    KIND_UNEXPECTED,
    SourceError,
    SourceResult,
)
from ngj.settings import (
    DEFAULT_WORKDAY_KEYWORD_WORKERS,
    DEFAULT_WORKDAY_MAX_JOBS_PER_COMPANY,
    DEFAULT_WORKDAY_MAX_JOBS_PER_KEYWORD,
    DEFAULT_WORKDAY_MAX_LOCATION_LOOKUPS,
    DEFAULT_WORKDAY_MAX_WORKERS,
    DEFAULT_WORKDAY_PAGE_LIMIT,
    DEFAULT_WORKDAY_TIMEOUT,
)
from ngj.util import coerce_positive_int

logger = logging.getLogger(__name__)

SOURCE = "workday"
_BROWSER_USER_AGENT = (
    'Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 '
    '(KHTML, like Gecko) Chrome/120.0.0.0 Safari/537.36'
)
_SERVER_ERROR_STATUSES = (500, 502, 503, 504)
_SERVER_ERROR_BACKOFF = 0.5
# The search POST is idempotent but POSTs are excluded from the session's
# urllib3 retry policy, so a 5xx page gets one retry here — the only retry
# on this path.
DEFAULT_POST_RETRIES = 1
# The CXS jobs API rejects any page size above 20 with HTTP 400.
WORKDAY_MAX_PAGE_LIMIT = 20

TitleFilter = Callable[[str], bool]

# An externalPath served by the tenant's own job endpoint (no "..", encoded dots, query or fragment).
_EXTERNAL_PATH_RE = re.compile(r"/job/(?!.*(?:\.\.|%2e))[^?#\s\\]+", re.IGNORECASE)
# The "<Location>" segment of "/job/<Location>/<slug>", for tenants that null locationsText.
# The trailing slash is required: "/job/<slug>" (no location segment) names the posting, not a place.
_PATH_LOCATION_RE = re.compile(r"(?:^|/)job/([^/]+)/[^/]", re.IGNORECASE)
# Workday writes " - " inside a path segment as "---" ("IL---Chicago" is "IL - Chicago").
_PATH_SEPARATOR = "---"
_BLOCKED_STATUSES = frozenset({403, 429})
# Wait before each employer of the second pass, per cluster.
RETRY_PAUSE_SECONDS = 2.0
# The second pass gives up on a cluster after this many refusals in a row.
MAX_REFUSED_IN_A_ROW = 10
_COUNTRY_CODE_RE = re.compile(r"^[A-Z]{2,3}$")
# Other ways a primary location already names Workday's country descriptor.
_COUNTRY_ALIASES = {"united states of america": ("united states", "usa", "u.s.", "u.s.a.")}


def build_workday_api_url(host: str, site_path: str) -> str:
    """Build a Workday CXS jobs API endpoint URL.

    Args:
        host: Workday hostname (for example, ``acme.wd5.myworkdayjobs.com``).
        site_path: Path portion from the careers URL (for example,
            ``/Acme_External_Careers`` or ``/tenant/Acme_External_Careers``).

    Returns:
        ``https://<host>/wday/cxs/<tenant>/<site>/jobs``.

    Raises:
        ValueError: If ``host`` or ``site_path`` is not a non-empty string with
            at least one path segment.
    """
    if not isinstance(host, str):
        raise ValueError("host must be a string")
    if not isinstance(site_path, str):
        raise ValueError("site_path must be a string")

    clean_host = host.strip()
    if not clean_host:
        raise ValueError("host is required")

    path_parts = [part for part in site_path.strip('/').split('/') if part]
    if not path_parts:
        raise ValueError("site_path must include at least one segment")

    host_parts = [part for part in clean_host.split('.') if part]
    if not host_parts:
        raise ValueError("host is required")

    tenant = host_parts[0]
    if re.fullmatch(r"wd\d+", tenant.lower()) and len(path_parts) >= 2:
        # For URLs like wd5.myworkdayjobs.com/<tenant>/<site>, tenant lives in the path.
        # Locale-prefixed variants can be /en-US/<tenant>/<site>.
        if len(path_parts) >= 3 and re.fullmatch(r"[a-z]{2}-[a-z]{2}", path_parts[0].lower()):
            tenant = path_parts[1]
        else:
            tenant = path_parts[0]

    site_id = path_parts[-1]
    return f"https://{clean_host}/wday/cxs/{tenant}/{site_id}/jobs"


def _extract_error_body(response: requests.Response) -> str:
    """Best-effort extraction of an API error body for diagnostics."""
    try:
        return json.dumps(response.json(), ensure_ascii=False)
    except Exception:
        text = (response.text or "").strip()
        if not text:
            return "<no-body>"
        return text[:500]


def _post_page(
    company_name: str,
    api_url: str,
    payload: dict[str, Any],
    headers: dict[str, str],
    max_retries: int,
    timeout: int,
) -> requests.Response:
    """POST one page; a 5xx is retried ``max_retries`` times, anything else returned as-is."""
    response = ngj_http.limited_post(api_url, json=payload, headers=headers, timeout=timeout)
    for attempt in range(max_retries):
        if response.status_code not in _SERVER_ERROR_STATUSES:
            break
        logger.warning(
            "  ⚠️  Workday API error for %s: HTTP %s. Retrying (%s/%s)...",
            company_name, response.status_code, attempt + 1, max_retries,
        )
        time.sleep(_SERVER_ERROR_BACKOFF * (2 ** attempt))
        response = ngj_http.limited_post(api_url, json=payload, headers=headers, timeout=timeout)
    return response


def location_from_detail(payload: Any, *, require_country: bool = False) -> str:
    """``"<location>, <country>; <additional>; ..."`` from a job endpoint payload, or "" when it has none."""
    info = payload.get('jobPostingInfo') if isinstance(payload, dict) else None
    if not isinstance(info, dict):
        return ""
    primary = str(info.get('location') or '').strip()
    country = info.get('country')
    descriptor = str(country.get('descriptor') or '').strip() if isinstance(country, dict) else ''
    # An additional office alone cannot establish the country of a listed campus.
    if require_country and (not primary or not descriptor):
        return ""
    last_part = primary.rsplit(',', 1)[-1].strip()
    names = {descriptor.lower(), *_COUNTRY_ALIASES.get(descriptor.lower(), ())}
    if primary and descriptor and last_part.lower() not in names and not _COUNTRY_CODE_RE.match(last_part):
        primary = f"{primary}, {descriptor}"
    additional = info.get('additionalLocations')
    others = [str(place).strip() for place in (additional if isinstance(additional, list) else [])]
    others = [place for place in others if place]
    return "; ".join(dict.fromkeys(place for place in (primary, *others) if place))


def _lookup_location(tenant: _Tenant, url: str, *, require_country: bool) -> tuple[str, bool]:
    """(real locations or "" on any failure, whether the tenant is blocking us).

    A posting whose lookup fails keeps its listed text; no SourceError is
    raised, since the posting itself was fetched fine. A 403 counts toward the
    tenant cooldown like a search 403.
    """
    try:
        response = ngj_http.limited_get(url, headers={'Accept': 'application/json'}, timeout=tenant.timeout)
        if response.status_code in _BLOCKED_STATUSES:
            if response.status_code == 403:
                ngj_http.record_forbidden(tenant.company_name, SOURCE, tenant.api_url, label="Workday ")
            return "", True
        if not response.ok:
            logger.debug("  Workday location lookup for %s: HTTP %s", tenant.company_name, response.status_code)
            return "", False
        return location_from_detail(response.json(), require_country=require_country), False
    except (requests.exceptions.RequestException, ValueError) as exc:
        logger.debug("  Workday location lookup for %s failed: %s", tenant.company_name, exc)
        return "", False


def _resolve_locations(
    tenant: _Tenant,
    jobs: Sequence[tuple[str, dict[str, Any]]],
    title_filter: TitleFilter | None,
    max_lookups: int,
    workers: int = 1,
    *,
    resolve_country: bool = False,
) -> list[dict[str, Any]]:
    """Resolve counts first, then unqualified labels on opted-in boards.

    Up to ``workers`` lookups run at once, like the keyword searches, so a
    company's lookups fit its time budget. A 403/429 stops the ones not started.
    """
    detail_base = tenant.api_url.removesuffix('/jobs')
    counts: list[tuple[str, bool]] = []
    labels: list[tuple[str, bool]] = []
    for path, job in jobs:
        place = job['location'].strip()
        multi = LOCATION_COUNT_RE.fullmatch(place)
        if not multi and not (resolve_country and place and not any(c in place for c in ',;|')):
            continue
        if _EXTERNAL_PATH_RE.fullmatch(path) and (title_filter is None or title_filter(job['title'])):
            (counts if multi else labels).append((path, not multi))
    wanted = counts + labels
    blocked = tenant.blocked

    def lookup(request: tuple[str, bool]) -> tuple[str, str, bool]:
        """(path, location or "", whether a request was made)."""
        path, require_country = request
        if blocked.is_set() or tenant.out_of_time() or ngj_http.SOURCE_COOLDOWN.is_tripped(tenant.api_url):
            return path, "", False
        location, was_blocked = _lookup_location(tenant, f"{detail_base}{path}", require_country=require_country)
        if was_blocked:
            blocked.set()
        return path, location, True

    chosen = wanted[:max_lookups]
    if workers <= 1 or len(chosen) <= 1:
        outcomes = [lookup(request) for request in chosen]
    else:
        with ThreadPoolExecutor(max_workers=min(workers, len(chosen))) as executor:
            outcomes = list(executor.map(lookup, chosen))
    found = {path: location for path, location, _ in outcomes if location}
    requested = sum(made for _, _, made in outcomes)
    if requested:
        log = logger.warning if blocked.is_set() else logger.info
        log("  📍 %s: %s of %s location lookups resolved; %s retain the listed location%s",
            tenant.company_name, len(found), requested, len(wanted) - len(found),
            " (lookups blocked)" if blocked.is_set() else "")
    return [{**job, 'location': found[path]} if path in found else job for path, job in jobs]


def location_from_path(item: dict[str, Any]) -> str:
    """The listed location, else the ``/job/<Location>/`` segment of ``externalPath``, else "".

    Some tenants return ``locationsText: null`` and ``postedLocations: null`` but still
    encode the place in the posting path. Reading it keeps the location gate from
    treating those postings as "unknown location" and letting them through.
    """
    listed = item.get('locationsText')
    if isinstance(listed, str) and listed.strip():
        return listed
    match = _PATH_LOCATION_RE.search(urlparse(str(item.get('externalPath') or '')).path)
    if not match:
        return ""
    parts = (' '.join(part.replace('-', ' ').split()) for part in unquote(match.group(1)).split(_PATH_SEPARATOR))
    return ', '.join(part for part in parts if part)


def _to_job(company_name: str, site_url: str, item: dict[str, Any]) -> dict[str, Any]:
    # externalPath ("/job/<loc>/<slug>") is relative to the careers *site*, not the host:
    # https://<host>/job/... answers 404, https://<host>/<site>/job/... is the posting.
    return {
        'company': company_name,
        'title': item.get('title') or '',
        'location': location_from_path(item),
        'url': f"{site_url}{item.get('externalPath', '')}",
        'posted_at': item.get('postedOn', ''),
        'source': 'Workday',
        'description': '',  # Not fetched: one extra request per job.
    }


@dataclass(frozen=True)
class _Tenant:
    """Per-company request context shared by every query."""

    company_name: str
    site_url: str  # https://<host>/<site>, the base every externalPath hangs off
    api_url: str
    headers: dict[str, str]
    page_limit: int
    max_retries: int
    timeout: int
    # time.monotonic() after which no new page is requested (None: no budget).
    deadline: float | None = None
    # Sibling searches and later detail lookups share the same per-run stop flag.
    blocked: threading.Event = field(default_factory=threading.Event, compare=False)

    def out_of_time(self) -> bool:
        return self.deadline is not None and time.monotonic() >= self.deadline


@dataclass
class _QueryResult:
    """One searchText query's jobs (insertion-ordered, keyed by externalPath)."""

    jobs: dict[str, dict[str, Any]] = field(default_factory=dict)
    raw_count: int = 0
    pages: int = 0
    error: SourceError | None = None
    out_of_time: bool = False


def _page_error(tenant: _Tenant, response: requests.Response) -> SourceError:
    """Turn a non-2xx page into a SourceError (403 also feeds the tenant cooldown)."""
    if response.status_code == 403:
        return ngj_http.record_forbidden(tenant.company_name, SOURCE, tenant.api_url, label="Workday ").errors[0]
    error_body = _extract_error_body(response)
    logger.warning(
        "  ⚠️  Workday API error for %s: HTTP %s — %s", tenant.company_name, response.status_code, error_body,
    )
    if response.status_code == 422:
        return SourceError(
            tenant.company_name, SOURCE, KIND_CONFIG, 422,
            f"HTTP 422: tenant/site not found on this Workday host — check workday_url ({error_body[:120]})",
        )
    if response.headers.get("cf-mitigated") == "challenge":
        error_body = "Cloudflare bot check, not a request-rate limit"
    return SourceError(
        tenant.company_name, SOURCE, KIND_HTTP, response.status_code,
        f"HTTP {response.status_code}: {error_body[:200]}",
    )


def _job_key(item: dict[str, Any]) -> str:
    return item.get('externalPath') or f"{item.get('title')}|{item.get('locationsText')}"


def _crawl_search(
    tenant: _Tenant,
    search_text: str,
    cap: int,
    title_filter: TitleFilter | None,
    first_page: threading.Event | None = None,
) -> _QueryResult:
    """Page one searchText query until it runs out, hits ``cap`` postings, or stops being relevant.

    ``first_page`` is set once the first page has been accepted; a failed page leaves it to the caller.
    """
    result = _QueryResult()
    offset = 0
    while result.raw_count < cap:
        if tenant.blocked.is_set() or ngj_http.SOURCE_COOLDOWN.is_tripped(tenant.api_url):
            break
        if tenant.out_of_time():
            result.out_of_time = True
            break
        payload = {"appliedFacets": {}, "limit": tenant.page_limit, "offset": offset, "searchText": search_text}
        try:
            response = _post_page(tenant.company_name, tenant.api_url, payload, tenant.headers,
                                  tenant.max_retries, tenant.timeout)
        except requests.exceptions.RequestException as exc:
            # Keep what this query (and the other queries) already collected.
            kind = KIND_TIMEOUT if ngj_http.is_timeout_error(exc) else KIND_NETWORK
            logger.warning("  ⚠️  Workday %s for %s (%r, offset %s): %s",
                           kind, tenant.company_name, search_text, offset, exc)
            result.error = SourceError(tenant.company_name, SOURCE, kind, None, f"{type(exc).__name__}: {exc}")
            break
        result.pages += 1
        if not response.ok:
            if response.status_code == 429:
                tenant.blocked.set()
            result.error = _page_error(tenant, response)
            break
        if first_page is not None:
            first_page.set()

        try:
            items = (response.json() or {}).get('jobPostings') or []
        except ValueError as exc:
            result.error = SourceError(tenant.company_name, SOURCE, KIND_PARSE, response.status_code,
                                       f"invalid JSON: {exc}")
            break
        if not items:
            break
        # Workday sometimes includes empty placeholders. They count towards
        # the page size but must not mask a later listing with the same path.
        page_size = len(items)
        result.raw_count += page_size
        items = [item for item in items if isinstance(item, dict)
                 and isinstance(item.get("title"), str) and item["title"].strip()]
        for item in items:
            result.jobs.setdefault(_job_key(item), _to_job(tenant.company_name, tenant.site_url, item))

        if (
            search_text
            and title_filter is not None
            and not any(title_filter(item.get('title') or '') for item in items)
        ):
            break  # keyword results are relevance-ranked: later pages will not do better
        if page_size < tenant.page_limit:
            break
        offset += tenant.page_limit
    return result


def _run_queries(
    tenant: _Tenant,
    queries: Sequence[tuple[str, int]],
    title_filter: TitleFilter | None,
    workers: int,
) -> list[_QueryResult]:
    """Run the queries (a few at a time for one tenant); results keep query order."""
    if len(queries) == 1 or workers <= 1:
        return [_crawl_search(tenant, text, cap, title_filter) for text, cap in queries]
    # The first page goes alone: when Workday is rate limiting, the employer costs one request, not
    # one per worker. The waiting queries then return at once (tenant.blocked).
    first_page = threading.Event()

    def crawl(index: int) -> _QueryResult:
        text, cap = queries[index]
        if index:
            first_page.wait()
            return _crawl_search(tenant, text, cap, title_filter)
        try:
            return _crawl_search(tenant, text, cap, title_filter, first_page)
        finally:
            first_page.set()  # also when it ended without a page, so no worker waits forever

    with ThreadPoolExecutor(max_workers=min(workers, len(queries))) as executor:
        return list(executor.map(crawl, range(len(queries))))


def _fetch_workday_company(
    company: dict[str, Any],
    page_limit: int,
    max_total_limit: int,
    max_retries: int,
    timeout: int,
    search_keywords: Sequence[str] = (),
    max_jobs_per_keyword: int = DEFAULT_WORKDAY_MAX_JOBS_PER_KEYWORD,
    title_filter: TitleFilter | None = None,
    keyword_workers: int = DEFAULT_WORKDAY_KEYWORD_WORKERS,
    max_seconds: float | None = None,
    max_location_lookups: int = DEFAULT_WORKDAY_MAX_LOCATION_LOOKUPS,
    location_title_filter: TitleFilter | None = None,
) -> SourceResult:
    """Fetch one Workday company's jobs. Never raises: failures become SourceErrors."""
    company_name = company.get('name')
    workday_url = company.get('workday_url')

    if not company_name or not workday_url:
        return SourceResult.failure(
            company_name or '<unnamed>', SOURCE, KIND_CONFIG, "company entry needs name and workday_url",
        )

    skipped = ngj_http.cooldown_skip(company_name, SOURCE, workday_url)
    if skipped is not None:
        return skipped

    logger.info("Fetching jobs from %s (Workday)...", company_name)

    try:
        parsed = urlparse(workday_url)
        host = parsed.netloc
        api_url = build_workday_api_url(host, parsed.path)

        headers = {
            'Content-Type': 'application/json',
            'Accept': 'application/json',
            'User-Agent': _BROWSER_USER_AGENT,
        }
        deadline = time.monotonic() + max_seconds if max_seconds else None
        site_url = f"https://{host}{parsed.path.rstrip('/')}"
        tenant = _Tenant(company_name, site_url, api_url, headers, page_limit, max_retries, timeout, deadline)

        if search_keywords:
            queries = [(keyword, max_jobs_per_keyword) for keyword in search_keywords]
        else:
            queries = [("", max_total_limit)]  # fetch all, filter locally
        results = _run_queries(tenant, queries, title_filter, keyword_workers)

        merged: dict[str, dict[str, Any]] = {}
        for query in results:
            for key, job in query.jobs.items():
                merged.setdefault(key, job)
        listed = list(merged.items())
        if len(listed) >= max_total_limit:
            logger.info("  ℹ️  %s: Reached safety limit of %s jobs. Truncating.", company_name, max_total_limit)
            listed = listed[:max_total_limit]
        jobs = _resolve_locations(
            tenant, listed, location_title_filter or title_filter, max_location_lookups, keyword_workers,
            resolve_country=company.get("resolve_country") is True,
        )

        cut_short = any(q.out_of_time for q in results)
        if cut_short:
            # Slow tenant: keep what the time budget allowed rather than hold up the run.
            logger.info("  ⏱️  %s: %ss Workday time budget used up; keeping %s jobs",
                        company_name, max_seconds, len(jobs))
        raw_count = sum(q.raw_count for q in results)
        # One error per employer. A rate limit goes first: ngj.carryover and the collapse guard act on it.
        errors = tuple(sorted((q.error for q in results if q.error is not None), key=lambda e: e.status != 429)[:1])
        if not errors:
            logger.info(
                "  ✓ Found %s jobs from %s (%s pages, %s queries)",
                len(jobs), company_name, sum(q.pages for q in results), len(queries),
            )
        return SourceResult(jobs=tuple(jobs), raw_count=raw_count, errors=errors, cut_short=cut_short)

    except Exception as exc:
        logger.error("  ❌ Error processing %s: %s", company_name, exc)
        return SourceResult.failure(company_name, SOURCE, KIND_UNEXPECTED, f"{type(exc).__name__}: {exc}")


def build_title_prefilter(filtering: dict[str, Any] | None) -> TitleFilter | None:
    """Cheap title-only pre-check mirroring ngj.filters (exclusion + new-grad signal).

    Used only to decide when to stop paging a keyword; the real inclusion gate
    is still ``ngj.filters.filter_jobs`` after deduplication.
    """
    from ngj.filters import (
        DEFAULT_EXCLUSION_SIGNALS,
        DEFAULT_INTERNSHIP_SIGNALS,
        has_new_grad_signal,
        is_excluded_employment_type,
        is_title_excluded,
    )

    if not isinstance(filtering, dict):
        return None
    signals = filtering.get('new_grad_signals')
    if not signals:
        return None
    # Internships are treated as exclusions here on purpose: paging Workday for
    # them would cost minutes per run, and near misses are a bonus, not a goal.
    exclusions = (
        list(filtering.get('exclusion_signals', DEFAULT_EXCLUSION_SIGNALS))
        + list(filtering.get('internship_signals', DEFAULT_INTERNSHIP_SIGNALS))
    )

    def passes(title: str) -> bool:
        return (
            not is_title_excluded(title, exclusions)
            and not is_excluded_employment_type(title)
            and has_new_grad_signal(title, signals)
        )

    return passes


def _workday_host_key(company: dict[str, Any], serial_clusters: Sequence[str] = ()) -> str:
    """Share one worker per host, or across hosts in a rate-limited cluster."""
    try:
        host = urlparse(company.get('workday_url') or '').netloc.lower()
    except (TypeError, ValueError):
        return ''
    cluster = _cluster(host)
    return cluster if cluster in serial_clusters else host


def _cluster(host: str) -> str:
    """``wd5`` of ``acme.wd5.myworkdayjobs.com``."""
    return host.removesuffix('.myworkdayjobs.com').rsplit('.', 1)[-1]


def _is_rate_limited(result: SourceResult) -> bool:
    return any(error.status == 429 for error in result.errors)


def _merge_retry(first: SourceResult, retry: SourceResult) -> SourceResult:
    """The retry when it answered in full, else everything both attempts returned, still marked rate limited."""
    if retry.ok and not retry.cut_short:
        return retry
    returned = {job['url'] for job in retry.jobs}
    jobs = (*retry.jobs, *(job for job in first.jobs if job['url'] not in returned))
    return SourceResult(jobs=jobs, errors=first.errors, raw_count=max(first.raw_count, retry.raw_count))


def _retry_rate_limited(
    companies: Sequence[dict[str, Any]],
    results: dict[int, SourceResult],
    fetch: Callable[[dict[str, Any], int, float], SourceResult],
    retry_seconds: float,
    max_workers: int,
) -> dict[int, SourceResult]:
    """New results for the refused employers, asked once more in the given order (see module docstring)."""
    clusters: dict[str, list[int]] = {}
    for index in sorted(results):
        if _is_rate_limited(results[index]):
            clusters.setdefault(_cluster(_workday_host_key(companies[index])), []).append(index)
    if not clusters:
        return {}
    deadline = time.monotonic() + retry_seconds

    def retry_cluster(indexes: list[int]) -> dict[int, SourceResult]:
        retried: dict[int, SourceResult] = {}
        refused_in_a_row = 0
        for index in indexes:
            if refused_in_a_row == MAX_REFUSED_IN_A_ROW:
                break
            time.sleep(RETRY_PAUSE_SECONDS)
            time_left = deadline - time.monotonic()
            if time_left <= 0:
                break
            answer = fetch(companies[index], 1, time_left)
            refused_in_a_row = refused_in_a_row + 1 if _is_rate_limited(answer) else 0
            retried[index] = _merge_retry(results[index], answer)
        return retried

    retried: dict[int, SourceResult] = {}
    with ThreadPoolExecutor(max_workers=min(max_workers, len(clusters))) as executor:
        for part in executor.map(retry_cluster, clusters.values()):
            retried.update(part)
    logger.info("  🔁 Workday retry: %s employers refused (HTTP 429), %s asked again, %s answered",
                sum(len(indexes) for indexes in clusters.values()), len(retried),
                sum(1 for result in retried.values() if result.ok))
    return retried


def fetch_workday_jobs(
    companies: Sequence[dict[str, Any]],
    page_limit: int | None = None,
    max_total_limit: int | None = None,
    max_retries: int = DEFAULT_POST_RETRIES,
    timeout: int | None = None,
    max_workers: int | None = None,
    search_keywords: Sequence[str] = (),
    max_jobs_per_keyword: int | None = None,
    title_filter: TitleFilter | None = None,
    keyword_workers: int | None = None,
    max_seconds_per_company: float | None = None,
    max_location_lookups: int | None = None,
    location_title_filter: TitleFilter | None = None,
    serial_clusters: Sequence[str] = (),
    retry_seconds: float = 0,
) -> SourceResult:
    """Fetch Workday companies in parallel.

    Companies are grouped by host and each host group runs in one worker, so
    tenants that share a host never interleave their requests on the shared
    session's per-host cookies. A cluster in ``serial_clusters`` shares one
    worker across all its hosts, keyword searches and detail requests.
    Results are merged in config order. One
    company failing never affects the others.

    ``None`` arguments fall back to the module defaults; the pipeline always
    passes the values from :class:`ngj.settings.Settings`.
    """
    page_limit = coerce_positive_int(page_limit, DEFAULT_WORKDAY_PAGE_LIMIT, "page_limit")
    if page_limit > WORKDAY_MAX_PAGE_LIMIT:
        logger.warning("  ⚠️  Workday page_limit=%s exceeds the API maximum; using %s",
                       page_limit, WORKDAY_MAX_PAGE_LIMIT)
        page_limit = WORKDAY_MAX_PAGE_LIMIT
    max_total_limit = coerce_positive_int(max_total_limit, DEFAULT_WORKDAY_MAX_JOBS_PER_COMPANY, "max_total_limit")
    max_workers = coerce_positive_int(max_workers, DEFAULT_WORKDAY_MAX_WORKERS, "max_workers")
    timeout = coerce_positive_int(timeout, DEFAULT_WORKDAY_TIMEOUT, "timeout")
    max_jobs_per_keyword = coerce_positive_int(
        max_jobs_per_keyword, DEFAULT_WORKDAY_MAX_JOBS_PER_KEYWORD, "max_jobs_per_keyword")
    keyword_workers = coerce_positive_int(keyword_workers, DEFAULT_WORKDAY_KEYWORD_WORKERS, "keyword_workers")
    max_location_lookups = coerce_positive_int(
        max_location_lookups, DEFAULT_WORKDAY_MAX_LOCATION_LOOKUPS, "max_location_lookups")
    keywords = tuple(dict.fromkeys(k.strip() for k in search_keywords if isinstance(k, str) and k.strip()))

    # Group scheduling never changes the order used for deduplication.
    host_groups: dict[str, list[tuple[int, dict[str, Any]]]] = {}
    for index, company in enumerate(companies):
        host_groups.setdefault(_workday_host_key(company, serial_clusters), []).append((index, company))

    def _fetch_company(
        company: dict[str, Any], requests_at_once: int, time_left: float | None = None,
    ) -> SourceResult:
        budgets = [seconds for seconds in (max_seconds_per_company, time_left) if seconds]
        return _fetch_workday_company(
            company, page_limit, max_total_limit, max_retries, timeout,
            keywords, max_jobs_per_keyword, title_filter, requests_at_once, min(budgets, default=None),
            max_location_lookups, location_title_filter,
        )

    def _fetch_group(key: str, group: list[tuple[int, dict[str, Any]]]) -> list[tuple[int, SourceResult]]:
        requests_at_once = 1 if key in serial_clusters else keyword_workers
        return [(index, _fetch_company(company, requests_at_once)) for index, company in group]

    results: dict[int, SourceResult] = {}
    workers = max(1, min(max_workers, len(host_groups)))
    with ThreadPoolExecutor(max_workers=workers) as executor:
        futures = [executor.submit(_fetch_group, key, group) for key, group in host_groups.items()]
        for future in as_completed(futures):
            # _fetch_workday_company catches its own errors, so result() only
            # raises on a programming error — surface it rather than hide it.
            for index, result in future.result():
                results[index] = result

    if retry_seconds > 0:
        results = {**results, **_retry_rate_limited(companies, results, _fetch_company, retry_seconds, max_workers)}
    return SourceResult.merge(results[index] for index in sorted(results))
