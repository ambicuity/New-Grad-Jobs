#!/usr/bin/env python3
"""Indian job-board adapter: list paging, detail pass, labelling, URL safety."""

import os
import sys
from unittest.mock import MagicMock, patch
from urllib.parse import parse_qs, urlparse

import pytest

sys.path.insert(0, os.path.join(os.path.dirname(__file__), '..', 'scripts'))

from ngj import http as ngj_http  # noqa: E402
from ngj.models import KIND_CONFIG  # noqa: E402
from ngj.sources.india_boards import (  # noqa: E402
    EMPLOYER_LABEL,
    PAGE_SIZE,
    fetch_all_india_boards_jobs,
    fetch_india_boards_jobs,
    source_label,
)
from source_cooldown import SourceCooldownTracker  # noqa: E402

BASE_URL = "https://boards.example.in"
HUB = "jobs-in-bangalore"
FILTERING = {
    "new_grad_signals": ["junior", "new grad", "associate"],
    "track_signals": ["engineer", "developer", "analyst"],
    "exclusion_signals": ["senior"],
    "level_signals": ["I", "II"],
}


def _row(job_id: str, title: str = "Junior Software Engineer", **extra) -> dict:
    return {"id": job_id, "title": title, "company": "Acme", "location": "Bengaluru",
            "postedAt": "2026-12-01T10:00:00.000Z", "via": "naukri", "salaryMin": None,
            "salaryMax": None, **extra}


def _detail(job_id: str, link: str = "https://www.naukri.com/job-listings-acme-081226055776",
            **extra) -> dict:
    job = {"id": job_id, "title": "Junior Software Engineer", "via": "naukri",
           "company": {"name": "Acme"},
           "description": "<p>Build things</p>",
           "locations": [{"city": "Bengaluru", "state": "Karnataka", "country": "India"}],
           "metadataPostedAt": "2026-12-02T09:30:00.000Z",
           "applyLinks": [{"link": link, "title": "naukri"}],
           "salaryMin": 800000, "salaryMax": 1200000,
           "softDeleted": False}
    job.update(extra)
    return {"job": job}


def _response(status: int, payload=None) -> MagicMock:
    response = MagicMock()
    response.status_code = status
    response.ok = 200 <= status < 300
    response.json.return_value = payload if payload is not None else {}
    response.text = ""
    return response


def _page(rows: list, pages: int = 1, total: int | None = None) -> dict:
    return {"slug": HUB, "total": total if total is not None else len(rows), "hubTotal": len(rows),
            "page": 1, "pageSize": PAGE_SIZE, "pages": pages, "jobs": rows, "facets": {}}


class _Api:
    """Fake board: one list response per page and one detail response per posting."""

    def __init__(self, pages: dict, details: dict | None = None):
        self.pages, self.details = pages, details or {}
        self.calls: list[str] = []

    def __call__(self, url, **_kwargs):
        parsed = urlparse(url)
        self.calls.append(parsed.path + ("?" + parsed.query if parsed.query else ""))
        if "/hubs/" in parsed.path:
            page = int(parse_qs(parsed.query).get("page", ["1"])[0])
            return self.pages.get(page, _response(200, _page([], pages=0)))
        job_id = parsed.path.split("/")[-2]
        return self.details.get(job_id, _response(404))

    def detail_calls(self) -> list[str]:
        return [call for call in self.calls if "/hubs/" not in call]


def _fetch(api, base_url=BASE_URL, hub=HUB, **kwargs):
    with (
        patch("ngj.http.limited_get", side_effect=api),
        patch.object(ngj_http, "SOURCE_COOLDOWN", SourceCooldownTracker(threshold=5)),
    ):
        return fetch_india_boards_jobs("Bangalore", base_url, hub, filtering=FILTERING, **kwargs)


class TestSourceLabel:
    """The source is read off the apply link, never off the board's own ``via``."""

    @pytest.mark.parametrize("url, expected", [
        ("https://www.naukri.com/job-listings-acme-081226055776", "Naukri"),
        ("https://m.naukri.com/job-listings-acme-081226055776", "Naukri"),
        ("https://www.foundit.in/jobs/acme-123", "Foundit"),
        ("https://www.instahyre.com/job/acme-123", "Instahyre"),
        ("https://www.iimjobs.com/job/acme-123", "IIM Jobs"),
        ("https://www.hirist.com/job/acme-123", "Hirist"),
        ("https://acme.wd5.myworkdayjobs.com/job/Bengaluru/Acme_JR-1", EMPLOYER_LABEL),
        ("https://careers.ey.com/job/12345", EMPLOYER_LABEL),
        ("", EMPLOYER_LABEL),
    ])
    def test_the_apply_links_host_names_the_board(self, url, expected):
        assert source_label(url) == expected

    def test_an_unrecognized_link_is_the_employers_own_site(self):
        assert source_label("https://careers.ey.com/job/1", "greenhouse") == EMPLOYER_LABEL

    def test_the_via_field_is_only_a_fallback_for_a_missing_link(self):
        assert source_label("", "foundit") == "Foundit"
        assert source_label("", "greenhouse") == EMPLOYER_LABEL

    def test_the_via_field_never_overrides_the_link(self):
        # A row tagged with one board carried a link to an employer's ATS.
        assert source_label("https://acme.wd5.myworkdayjobs.com/job/x", "naukri") == EMPLOYER_LABEL


class TestDetailPass:
    def test_a_posting_is_published_with_the_employers_own_apply_link(self):
        api = _Api({1: _response(200, _page([_row("a")]))}, {"a": _response(200, _detail("a"))})
        job = _fetch(api).jobs[0]
        assert job == {
            "company": "Acme",
            "title": "Junior Software Engineer",
            "location": "Bengaluru, Karnataka, India",
            "url": "https://www.naukri.com/job-listings-acme-081226055776",
            "posted_at": "2026-12-02T09:30:00.000Z",
            "source": "Naukri",
            "description": "",
            "description_html": "<p>Build things</p>",
            "comp": {"min": 800000, "max": 1200000, "currency": "INR", "source": "india_boards"},
        }

    def test_the_board_never_publishes_its_own_page(self):
        link = f"{BASE_URL}/job/a/junior-software-engineer"
        api = _Api({1: _response(200, _page([_row("a")]))}, {"a": _response(200, _detail("a", link=link))})
        job = _fetch(api).jobs[0]
        assert job["url"] == "" and BASE_URL not in job["url"]

    def test_a_posting_without_an_apply_link_is_kept_without_a_url(self):
        api = _Api({1: _response(200, _page([_row("a")]))},
                   {"a": _response(200, _detail("a", applyLinks=[]))})
        job = _fetch(api).jobs[0]
        assert job["url"] == "" and job["source"] == "Naukri"

    def test_a_deleted_posting_is_dropped(self):
        api = _Api({1: _response(200, _page([_row("a"), _row("b")]))},
                   {"a": _response(200, _detail("a", softDeleted=True)),
                    "b": _response(200, _detail("b"))})
        result = _fetch(api)
        assert len(result.jobs) == 1 and result.raw_count == 2

    def test_a_salary_outside_the_inr_bounds_is_not_reported(self):
        api = _Api({1: _response(200, _page([_row("a")]))},
                   {"a": _response(200, _detail("a", salaryMin=1000, salaryMax=2000))})
        assert _fetch(api).jobs[0]["comp"] is None

    def test_a_posting_with_no_title_is_dropped(self):
        api = _Api({1: _response(200, _page([_row("a")]))},
                   {"a": _response(200, _detail("a", title=""))})
        assert _fetch(api).jobs == ()


class TestPaging:
    def test_every_page_of_a_city_is_read(self):
        pages = {page: _response(200, _page([_row(str(page))], pages=3, total=3)) for page in (1, 2, 3)}
        details = {str(page): _response(200, _detail(str(page))) for page in (1, 2, 3)}
        api = _Api(pages, details)
        result = _fetch(api)
        assert len(result.jobs) == 3 and result.raw_count == 3
        list_calls = [call for call in api.calls if "/hubs/" in call]
        assert sorted(int(parse_qs(call.split("?")[1])["page"][0]) for call in list_calls) == [1, 2, 3]
        assert all(parse_qs(call.split("?")[1])["limit"][0] == str(PAGE_SIZE) for call in list_calls)

    def test_the_cap_bounds_the_postings_read(self):
        ids = [f"{page}-{index}" for page in range(1, 51) for index in range(PAGE_SIZE)]
        pages = {page: _response(200, _page([_row(f"{page}-{index}") for index in range(PAGE_SIZE)], pages=50))
                 for page in range(1, 51)}
        details = {job_id: _response(200, _detail(job_id)) for job_id in ids}
        api = _Api(pages, details)
        result = _fetch(api, max_jobs=150)
        assert len(result.jobs) == 150
        assert len([call for call in api.calls if "/hubs/" in call]) == 2

    def test_a_listing_page_without_rows_ends_the_paging(self):
        api = _Api({1: _response(200, _page([], pages=9))})
        assert _fetch(api).jobs == ()

    def test_the_same_posting_listed_twice_is_published_once(self):
        api = _Api({1: _response(200, _page([_row("a"), _row("a")]))},
                   {"a": _response(200, _detail("a"))})
        result = _fetch(api)
        assert len(result.jobs) == 1 and result.raw_count == 2


class TestErrors:
    def test_a_failing_list_page_fails_the_city(self):
        api = _Api({1: _response(500)})
        result = _fetch(api)
        assert result.jobs == () and result.errors[0].status == 500
        assert result.errors[0].company == "Bangalore" and result.errors[0].source == "india_boards"

    @pytest.mark.parametrize("status", [404, 410])
    def test_a_posting_closed_between_list_and_detail_is_dropped_quietly(self, status):
        api = _Api({1: _response(200, _page([_row("a"), _row("b")]))},
                   {"a": _response(status), "b": _response(200, _detail("b"))})
        result = _fetch(api)
        assert len(result.jobs) == 1 and result.errors == ()

    def test_another_detail_failure_keeps_the_other_postings(self):
        api = _Api({1: _response(200, _page([_row("a"), _row("b")]))},
                   {"a": _response(500), "b": _response(200, _detail("b"))})
        result = _fetch(api)
        assert len(result.jobs) == 2 and result.errors[0].status == 500
        # The posting whose detail failed keeps its list row (no apply link).
        failed = next(job for job in result.jobs if job["url"] == "")
        assert failed["title"] == "Junior Software Engineer"

    @pytest.mark.parametrize("payload", [{"jobs": "x"}, [], {"nope": 1}])
    def test_unexpected_shapes_are_parse_errors(self, payload):
        api = _Api({1: _response(200, payload)})
        result = _fetch(api)
        assert result.jobs == () and result.errors[0].kind == "parse"

    def test_an_unusable_configuration_fails_without_a_request(self):
        api = _Api({})
        result = _fetch(api, hub="")
        assert api.calls == [] and result.errors[0].kind == KIND_CONFIG


class TestDetailBudget:
    def test_the_budget_reads_the_postings_that_can_reach_the_board_first(self):
        rows = [_row("a", title="Staff Engineer"), _row("b", title="Junior Software Engineer")]
        details = {job_id: _response(200, _detail(job_id)) for job_id in ("a", "b")}
        api = _Api({1: _response(200, _page(rows))}, details)
        _fetch(api, max_details=1)
        assert api.detail_calls() == ["/api/v1/jobs/b/public"]

    def test_without_a_budget_every_posting_is_read(self):
        rows = [_row("a", title="Staff Engineer"), _row("b", title="Junior Software Engineer")]
        details = {job_id: _response(200, _detail(job_id)) for job_id in ("a", "b")}
        api = _Api({1: _response(200, _page(rows))}, details)
        _fetch(api)
        assert sorted(api.detail_calls()) == ["/api/v1/jobs/a/public", "/api/v1/jobs/b/public"]

    def test_a_posting_over_the_budget_keeps_its_list_row(self):
        rows = [_row("a", title="Staff Engineer"), _row("b", title="Junior Software Engineer")]
        api = _Api({1: _response(200, _page(rows))}, {"b": _response(200, _detail("b"))})
        result = _fetch(api, max_details=1)
        staff = next(job for job in result.jobs if job["title"] == "Staff Engineer")
        assert staff["url"] == "" and staff["posted_at"] == "2026-12-01T10:00:00.000Z"
        assert staff["source"] == "Naukri"


class TestFetchAll:
    def test_every_city_is_fetched_and_errors_travel_with_the_jobs(self):
        def get(url, **_kwargs):
            if "jobs-in-chennai" in url:
                return _response(500)
            if "/hubs/" in url:
                return _response(200, _page([_row("a")]))
            return _response(200, _detail("a"))

        settings = MagicMock(india_boards_base_url=BASE_URL, india_boards_max_jobs_per_hub=100,
                              india_boards_max_details_per_hub=0, india_boards_timeout=5,
                              india_boards_max_workers=2)
        hubs = [{"name": "Bangalore", "slug": "jobs-in-bangalore"},
                {"name": "Chennai", "slug": "jobs-in-chennai"}]
        with (
            patch("ngj.http.limited_get", side_effect=get),
            patch.object(ngj_http, "SOURCE_COOLDOWN", SourceCooldownTracker(threshold=5)),
        ):
            result = fetch_all_india_boards_jobs(hubs, settings, filtering=FILTERING)
        assert [job["company"] for job in result.jobs] == ["Acme"]
        assert [(error.company, error.status) for error in result.errors] == [("Chennai", 500)]


class TestNothingNamesTheBoard:
    """No published row may point at, or name, the board that was read."""

    def test_no_published_url_or_label_names_the_board(self):
        link = f"{BASE_URL}/job/a/x"
        api = _Api({1: _response(200, _page([_row("a")]))},
                   {"a": _response(200, _detail("a", link=link))})
        job = _fetch(api).jobs[0]
        assert BASE_URL not in job["url"]
        assert "example.in" not in job["source"]
        assert job["source"] in {"Naukri", "Foundit", "Instahyre", "IIM Jobs", "Hirist", EMPLOYER_LABEL}
