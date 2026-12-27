"""Workday jobs kept from the last published run while an employer is rate limited (HTTP 429)."""

import copy
import json
from datetime import UTC, datetime, timedelta
from unittest.mock import patch

import pytest

from contracts import compute_job_id
from ngj import pipeline
from ngj.carryover import MAX_KEEP_AGE, keep_last_known
from ngj.models import KIND_HTTP, KIND_TIMEOUT, SourceError, SourceResult
from ngj.outputs.previous import PreviousRun, parse_previous_run
from ngj.settings import Settings
from quality import run_integrity_checks

NOW = datetime(2026, 12, 26, 12, tzinfo=UTC)
CONFIG = {
    "filtering": {"max_age_days": 30, "new_grad_signals": ["new grad"], "track_signals": ["software"],
                  "exclusion_signals": ["senior"]},
    "apis": {"workday": {"enabled": True, "companies": [
        {"name": "East", "workday_url": "https://east.wd1.myworkdayjobs.com/x"}]}},
}


def _row(n, company="East", **extra):
    return {"company": company, "title": "Software Engineer, New Grad", "location": "New York, NY",
            "url": f"https://{company.lower()}.wd1.myworkdayjobs.com/x/job/{n}", "posted_at": "2026-12-20T00:00:00Z",
            "source": "Workday", "is_closed": False, **extra}


def _limited(company="East", jobs=()):
    return SourceResult(tuple(jobs), (SourceError(company, "workday", KIND_HTTP, 429, "busy"),), len(jobs))


def _previous(rows, checked=NOW - timedelta(hours=1)):
    return parse_previous_run({"meta": {"generated_at": checked.isoformat()}, "jobs": rows}, None, "last run")


def _kept(rows, result, checked=NOW - timedelta(hours=1), now=NOW):
    return keep_last_known(result, _previous(rows, checked).workday_jobs, now=now)


def _urls(jobs):
    return [job["url"] for job in jobs]


def test_rate_limited_employer_keeps_its_jobs_with_the_time_they_were_checked():
    [job] = _kept([_row(1)], _limited())
    assert job["url"] == _row(1)["url"]
    assert datetime.fromisoformat(job["last_checked"]) == NOW - timedelta(hours=1)


def test_employer_that_answered_loses_the_jobs_it_no_longer_lists():
    assert _kept([_row(1)], SourceResult((_row(2),), (), 1)) == []


def test_another_employers_rate_limit_keeps_nothing():
    assert _kept([_row(1)], _limited("West")) == []


@pytest.mark.parametrize(("kind", "status"), [(KIND_HTTP, 422), (KIND_HTTP, 500), (KIND_TIMEOUT, None)])
def test_other_errors_keep_nothing(kind, status):
    result = SourceResult((), (SourceError("East", "workday", kind, status, "x"),), 0)
    assert _kept([_row(1)], result) == []


def test_employer_cut_off_partway_keeps_only_the_jobs_it_did_not_return():
    assert _urls(_kept([_row(1), _row(2)], _limited(jobs=[_row(1)]))) == [_row(2)["url"]]


def test_repeated_rate_limits_do_not_extend_the_limit():
    first_checked = (NOW - MAX_KEEP_AGE).isoformat()
    row = _row(1, last_checked=first_checked)
    assert [job["last_checked"] for job in _kept([row], _limited())] == [first_checked]
    assert _kept([row], _limited(), now=NOW + timedelta(seconds=1)) == []


def test_limit_is_72_hours():
    assert MAX_KEEP_AGE == timedelta(hours=72)


def test_only_open_workday_rows_with_a_known_check_time_are_kept():
    rows = [_row(1, is_closed=True), _row(2, source="Greenhouse"), _row(3, last_checked="nonsense"),
            _row(4, url=None), _row(5, title=7), "junk"]
    assert _kept(rows, _limited()) == []
    undated = parse_previous_run({"jobs": [_row(1)]}, None, "x")
    assert keep_last_known(_limited(), undated.workday_jobs, now=NOW) == []


def test_a_malformed_location_is_dropped_not_published():
    assert [job["location"] for job in _kept([_row(1, location=["x"])], _limited())] == [""]


def test_a_check_time_in_the_future_is_not_trusted():
    assert _kept([_row(1)], _limited(), checked=NOW + timedelta(hours=1)) == []


def test_inputs_are_not_modified():
    rows = [_row(1)]
    before = copy.deepcopy(rows)
    _kept(rows, _limited())
    assert rows == before


# --- through the pipeline ---------------------------------------------------


@pytest.fixture
def settings(tmp_path):
    return Settings(repo_root=tmp_path, output_dir=tmp_path / "public", history_path=tmp_path / "data" / "h.json")


def _run(settings, result, **kwargs):
    with patch("ngj.pipeline.plan_sources", lambda c, s: {"workday": lambda: result}):
        return pipeline.run(CONFIG, settings, sync_readme=False, **kwargs)


def _published(settings, name="jobs.json"):
    return json.loads((settings.output_dir / name).read_text())


def _today(n, company="East"):
    return {**_row(n, company), "posted_at": datetime.now(UTC).isoformat(), "description": ""}


def test_kept_job_is_published_with_its_id_first_seen_and_check_time(settings):
    _run(settings, SourceResult((_today(1), _today(2, "West")), (), 2))
    before = {job["job_id"]: job for job in _published(settings)["jobs"]}
    checked = _published(settings)["meta"]["generated_at"]
    assert all("last_checked" not in job for job in before.values())

    for _ in range(2):  # the second time from a run that itself kept the job
        _run(settings, _limited(jobs=[_today(2, "West")]))
        after = {job["job_id"]: job for job in _published(settings)["jobs"]}
        kept = after[compute_job_id(_row(1))]
        assert after.keys() == before.keys()
        assert kept["first_seen"] == before[kept["job_id"]]["first_seen"]
        assert kept["last_checked"] == checked
        assert "last_checked" not in after[compute_job_id(_row(2, "West"))]
        assert {j["job_id"]: j.get("last_checked") for j in _published(settings, "jobs-index.json")["jobs"]}[
            kept["job_id"]] == checked

    ok, report = run_integrity_checks(settings.output_dir)
    assert ok, report


def test_health_counts_only_what_was_fetched(settings):
    _run(settings, SourceResult((_today(1), _today(2, "West")), (), 2))
    _run(settings, _limited(jobs=[_today(2, "West")]))
    health = _published(settings, "health.json")
    assert health["raw_source_counts"] == {"workday": 1}
    assert health["total_jobs"] == 2


def test_kept_jobs_still_go_through_the_filters(settings):
    now = datetime.now(UTC)
    rows = [_today(1), {**_today(2), "title": "Senior Software Engineer"}]
    previous = _previous(rows, checked=now)
    _run(settings, _limited(jobs=[_today(3, "West")]), previous=previous)
    assert {job["url"] for job in _published(settings)["jobs"]} == {_row(1)["url"], _row(3, "West")["url"]}


def test_no_previous_run_keeps_nothing():
    assert keep_last_known(_limited(), PreviousRun().workday_jobs, now=NOW) == []
