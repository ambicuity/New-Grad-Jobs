"""Second, slow attempt at rate-limited Workday employers, and the record of who answered when."""

import json
import threading
import time
from datetime import UTC, datetime, timedelta
from unittest.mock import MagicMock, patch

import pytest

from ngj import pipeline
from ngj.carryover import employer_report, keep_last_known, longest_waiting_first, previous_answers
from ngj.models import KIND_HTTP, SourceError, SourceResult
from ngj.outputs.jobs_json import generate_jobs_json
from ngj.outputs.previous import parse_previous_run
from ngj.settings import Settings, build_settings
from ngj.sources.workday import MAX_REFUSED_IN_A_ROW, RETRY_PAUSE_SECONDS, fetch_workday_jobs

NOW = datetime(2026, 12, 27, 12, tzinfo=UTC)


def _company(name, cluster="wd1"):
    return {"name": name, "workday_url": f"https://{name.lower()}.{cluster}.myworkdayjobs.com/x"}


def _page(*ids):
    items = [{"title": "Analyst", "externalPath": f"/job/{i}", "locationsText": "Austin, TX", "postedOn": "Posted Today"}
             for i in ids]
    return MagicMock(ok=True, status_code=200, text="", json=MagicMock(return_value={"jobPostings": items}))


def _refused(status=429):
    return MagicMock(ok=False, status_code=status, text="busy", headers={})


class Workday:
    """Answers each employer from its own list of replies (the last one repeats); records the order of calls."""

    def __init__(self, **replies):
        self.replies = {name.lower(): list(items) for name, items in replies.items()}
        self.calls = []
        self._lock = threading.Lock()

    def __call__(self, url, **kwargs):
        name = url.split("//")[1].split(".")[0]
        with self._lock:
            self.calls.append(name)
            queue = self.replies[name]
            return queue.pop(0) if len(queue) > 1 else queue[0]


def _fetch(tenant, companies, **kwargs):
    with patch("ngj.http.limited_post", side_effect=tenant), patch("ngj.http.get_session", return_value=MagicMock()):
        return fetch_workday_jobs(companies, max_workers=1, **{"retry_seconds": 300, **kwargs})


def _paths(result):
    return [job["url"].rsplit("/", 1)[1] for job in result.jobs]


def test_refused_employer_is_asked_again_after_every_employer_had_its_turn():
    tenant = Workday(East=[_refused(), _page(1)], West=[_page(2)])
    result = _fetch(tenant, [_company("East"), _company("West")])
    assert tenant.calls == ["east", "west", "east"]
    assert _paths(result) == ["1", "2"]
    assert result.errors == ()


def test_employer_refused_twice_is_not_asked_a_third_time_and_reports_one_error():
    tenant = Workday(East=[_refused()])
    result = _fetch(tenant, [_company("East")])
    assert tenant.calls == ["east", "east"]
    assert [error.status for error in result.errors] == [429]


@pytest.mark.parametrize("status", [404, 422])
def test_only_rate_limits_are_retried(status):
    tenant = Workday(East=[_refused(status)])
    _fetch(tenant, [_company("East")])
    assert tenant.calls == ["east"]


def test_no_retry_unless_configured():
    tenant = Workday(East=[_refused()])
    _fetch(tenant, [_company("East")], retry_seconds=0)
    assert tenant.calls == ["east"]


def test_failed_retry_keeps_the_jobs_already_returned_and_the_rate_limit_error():
    # Search 1 answers and search 2 is refused; on the retry the employer fails with a server error.
    tenant = Workday(East=[_page(1), _refused(), _refused(404)])
    result = _fetch(tenant, [_company("East")], search_keywords=("a", "b"), keyword_workers=1)
    assert _paths(result) == ["1"]
    assert [error.status for error in result.errors] == [429]


def test_partial_retry_then_recovery_does_not_mark_a_returning_job_as_new() -> None:
    def fetch(*responses: MagicMock) -> SourceResult:
        return _fetch(Workday(East=responses), [_company("East")], search_keywords=("a", "b"), keyword_workers=1)

    def publish(result: SourceResult, previous: dict | None, now: datetime) -> dict:
        prior = parse_previous_run(previous, None, "fixture")
        kept = keep_last_known(result, prior.workday_jobs, now=now)
        fresh = [{**job, "posted_at": NOW.isoformat()} for job in result.jobs]
        return generate_jobs_json([*fresh, *kept], previous_first_seen=prior.first_seen, now=now)

    initial = publish(fetch(_page("A"), _page("B")), None, NOW)
    partial = publish(fetch(_page("A"), _refused(), _refused(404)), initial, NOW + timedelta(hours=1))
    a, b = sorted(partial["jobs"], key=lambda job: job["url"])
    assert a["url"].endswith("/A") and "last_checked" not in a
    assert b["url"].endswith("/B") and b["last_checked"] == initial["meta"]["generated_at"]

    recovered = publish(fetch(_page("A"), _page("B")), partial, NOW + timedelta(hours=2))
    assert all("last_checked" not in job for job in recovered["jobs"])
    for run in (partial, recovered):
        assert {job["job_id"]: job["first_seen"] for job in run["jobs"]} == {
            job["job_id"]: job["first_seen"] for job in initial["jobs"]
        }


def test_retries_pause_before_each_employer_and_stop_when_the_time_is_used_up():
    names = ["A1", "A2", "A3", "A4"]
    tenant = Workday(**{name: [_refused()] for name in names})
    clock = [1000.0]
    pauses = []

    def sleep(seconds):
        pauses.append(seconds)
        clock[0] += seconds

    with patch.object(time, "sleep", sleep), patch.object(time, "monotonic", lambda: clock[0]):
        result = _fetch(tenant, [_company(name) for name in names], retry_seconds=RETRY_PAUSE_SECONDS * 2.5)

    assert pauses == [RETRY_PAUSE_SECONDS] * 3
    assert tenant.calls[4:] == ["a1", "a2"]
    assert len(result.errors) == 4


def test_a_cluster_that_keeps_refusing_is_left_alone():
    names = [f"A{i}" for i in range(MAX_REFUSED_IN_A_ROW + 5)]
    tenant = Workday(**{name: [_refused()] for name in names})
    result = _fetch(tenant, [_company(name) for name in names])
    assert len(tenant.calls) == len(names) + MAX_REFUSED_IN_A_ROW
    assert len(result.errors) == len(names)


def test_an_answer_restarts_the_count_of_refusals():
    names = [f"A{i}" for i in range(MAX_REFUSED_IN_A_ROW + 5)]
    answers = {name: [_refused()] for name in names}
    answers["A5"] = [_refused(), _page(1)]
    tenant = Workday(**answers)
    _fetch(tenant, [_company(name) for name in names])
    assert len(tenant.calls) == len(names) * 2


def test_a_cloudflare_bot_check_is_named_in_the_error():
    refused = _refused()
    refused.headers = {"cf-mitigated": "challenge"}
    result = _fetch(Workday(East=[refused]), [_company("East")])
    assert [error.status for error in result.errors] == [429]
    assert "bot check" in result.errors[0].message


def test_retries_send_one_request_at_a_time_to_a_cluster():
    active, most = [0], [0]
    lock = threading.Lock()
    first = {"east", "west"}

    def post(url, **kwargs):
        name = url.split("//")[1].split(".")[0]
        with lock:
            if name in first:
                first.discard(name)
                return _refused()
            active[0] += 1
            most[0] = max(most[0], active[0])
        threading.Event().wait(0.01)
        with lock:
            active[0] -= 1
        return _page(1)

    with patch("ngj.http.limited_post", side_effect=post), patch("ngj.http.get_session", return_value=MagicMock()):
        result = fetch_workday_jobs([_company("East"), _company("West")], max_workers=8, keyword_workers=3,
                                    search_keywords=("a", "b", "c"), retry_seconds=300)
    assert result.errors == ()
    assert most[0] == 1


def _fetch_on_slow_clock(replies, seconds_per_request, **kwargs):
    """Fetch one employer with a clock that only requests and pauses move forward."""
    clock = [1000.0]
    tenant = Workday(East=replies)

    def post(url, **kw):
        clock[0] += seconds_per_request
        return tenant(url, **kw)

    def sleep(seconds):
        clock[0] += seconds

    with patch.object(time, "sleep", sleep), patch.object(time, "monotonic", lambda: clock[0]):
        result = _fetch(post, [_company("East")], search_keywords=("a", "b", "c", "d"), keyword_workers=1, **kwargs)
    return result, clock[0] - 1000.0


def test_retry_cut_short_by_its_time_budget_is_not_a_full_answer():
    # Counted as one, the employer's last known jobs would leave the board (ngj.carryover).
    result, _ = _fetch_on_slow_clock([_page(1), _refused(), _page(2)], 20, max_seconds_per_company=45)
    assert sorted(_paths(result)) == ["1", "2"]
    assert [error.status for error in result.errors] == [429]


def test_the_last_retry_does_not_run_past_the_retry_time():
    _, elapsed = _fetch_on_slow_clock([_refused(), _page(1)], 10, max_seconds_per_company=1000, retry_seconds=25)
    assert elapsed <= 10 + 25 + 10  # first pass, retry time, the request in progress


def test_retry_setting_defaults_to_off(tmp_path):
    assert build_settings({}, env={}, repo_root=tmp_path).workday_retry_seconds == 0
    config = {"apis": {"workday": {"retry_seconds": 120}}}
    assert build_settings(config, env={}, repo_root=tmp_path).workday_retry_seconds == 120


# --- who answered when ------------------------------------------------------


def _limited(*names, jobs=()):
    return SourceResult(tuple(jobs), tuple(SourceError(n, "workday", KIND_HTTP, 429, "busy") for n in names), len(jobs))


def test_longest_waiting_employers_come_first_and_ties_keep_their_order():
    companies = [_company(n) for n in ("Recent", "Never1", "Old", "Never2")]
    answered = {"Recent": NOW.isoformat(), "Old": (NOW - timedelta(days=2)).isoformat()}
    assert [c["name"] for c in longest_waiting_first(companies, answered)] == ["Never1", "Never2", "Old", "Recent"]
    assert [c["name"] for c in companies] == ["Recent", "Never1", "Old", "Never2"]


def test_report_counts_answered_kept_and_long_silent_employers():
    old, recent = (NOW - timedelta(hours=73)).isoformat(), (NOW - timedelta(hours=5)).isoformat()
    report = employer_report(
        ["Fine", "Kept", "Silent", "Unknown", "Broken"],
        SourceResult((), (*_limited("Kept", "Silent", "Unknown").errors,
                          SourceError("Broken", "workday", KIND_HTTP, 422, "x")), 0),
        [{"company": "Kept"}, {"company": "Kept"}],
        {"Kept": recent, "Silent": old, "Removed": recent}, now=NOW)
    assert report == {
        "answered": 1, "rate_limited": 3, "with_kept_jobs": 1, "kept_jobs": 2, "no_answer_72h": 2,
        "last_answered": {"Fine": NOW.isoformat(), "Kept": recent, "Silent": old},
    }


def test_a_crashed_source_counts_no_employer_as_answered():
    earlier = (NOW - timedelta(hours=5)).isoformat()
    crashed = SourceResult.failure("workday", "workday", "unexpected", "boom")
    report = employer_report(["East", "West"], crashed, [], {"East": earlier}, now=NOW)
    assert (report["answered"], report["last_answered"]) == (0, {"East": earlier})


@pytest.mark.parametrize("payload", [None, [], {"workday_employers": 3}, {"workday_employers": {"last_answered": []}}])
def test_malformed_previous_answers_are_ignored(payload):
    assert previous_answers(payload) == {}


def test_only_readable_answer_times_are_used():
    payload = {"workday_employers": {"last_answered": {"A": NOW.isoformat(), "B": "soon", "C": 5}}}
    assert previous_answers(payload) == {"A": NOW.isoformat()}
    assert parse_previous_run(None, payload, "x").workday_answered == {"A": NOW.isoformat()}


def test_pipeline_asks_the_longest_waiting_first_and_records_the_answers(tmp_path):
    settings = Settings(repo_root=tmp_path, output_dir=tmp_path / "public", history_path=tmp_path / "h.json")
    config = {"filtering": {"max_age_days": 30, "new_grad_signals": ["new grad"], "track_signals": ["software"],
                            "exclusion_signals": []},
              "apis": {"workday": {"enabled": True, "companies": [_company("East"), _company("West")]}}}
    planned = []

    def plan(cfg, _settings):
        planned.append([c["name"] for c in cfg["apis"]["workday"]["companies"]])
        job = {"company": "East", "title": "Software Engineer, New Grad", "url": "https://east.wd1.myworkdayjobs.com/x/1",
               "location": "Austin, TX", "posted_at": datetime.now(UTC).isoformat(), "source": "Workday"}
        return {"workday": lambda: _limited("West", jobs=[job])}

    with patch("ngj.pipeline.plan_sources", plan):
        for _ in range(2):
            pipeline.run(config, settings, sync_readme=False)

    assert planned == [["East", "West"], ["West", "East"]]
    report = json.loads((settings.output_dir / "health.json").read_text())["workday_employers"]
    assert (report["answered"], report["rate_limited"]) == (1, 1)
    assert list(report["last_answered"]) == ["East"]
