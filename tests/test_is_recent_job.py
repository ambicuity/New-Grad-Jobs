"""Recency policy, including the clock and the exact cutoff. Parsing lives in test_date_normalization."""

from datetime import UTC, date, datetime, timedelta

from ngj import dates
from ngj.dates import is_recent_job

NOW = datetime(2026, 9, 24, 12, tzinfo=UTC)


def test_unknown_or_invalid_dates_are_not_recent() -> None:
    for posted in (None, float("nan"), float("inf"), "", "  ", "invalid", 0, -1000):
        assert not is_recent_job(posted, max_age_days=7, now=NOW), posted


def test_custom_windows_and_future_dates() -> None:
    assert is_recent_job(NOW + timedelta(days=30), 7, now=NOW)
    assert is_recent_job(NOW, 0, now=NOW)
    assert not is_recent_job(NOW - timedelta(seconds=1), 0, now=NOW)
    assert not is_recent_job(NOW, -1, now=NOW)
    assert is_recent_job(0, 36500, now=NOW)


def test_api_date_formats_respect_the_same_window() -> None:
    for age, expected in [(3, True), (8, False)]:
        posted = NOW - timedelta(days=age)
        for value in (posted, posted.date(), posted.isoformat(), posted.strftime("%Y-%m-%dT%H:%M:%S.%fZ"),
                      posted.date().isoformat(), posted.timestamp() * 1000):
            assert is_recent_job(value, 7, now=NOW) is expected, value


class TestIsRecentJobClock:
    """The clock is injectable, so recency never depends on real time."""

    def test_exact_cutoff_boundary_is_inclusive(self):
        cutoff = (NOW - timedelta(days=7)).isoformat()
        assert is_recent_job(cutoff, max_age_days=7, now=NOW) is True
        just_before = (NOW - timedelta(days=7, seconds=1)).isoformat()
        assert is_recent_job(just_before, max_age_days=7, now=NOW) is False

    def test_naive_now_is_treated_as_utc(self):
        naive_now = NOW.replace(tzinfo=None)
        assert is_recent_job("2026-09-20T00:00:00Z", max_age_days=7, now=naive_now) is True

    def test_aware_non_utc_now_is_converted(self):
        from datetime import timezone
        pacific = NOW.astimezone(timezone(timedelta(hours=-7)))
        assert is_recent_job("2026-09-17T12:00:00Z", max_age_days=7, now=pacific) is True
        assert is_recent_job("2026-09-17T11:59:59Z", max_age_days=7, now=pacific) is False

    def test_relative_phrases_resolve_against_injected_now(self):
        assert is_recent_job("Posted 3 Days Ago", max_age_days=7, now=NOW) is True
        assert is_recent_job("30+ Days Ago", max_age_days=7, now=NOW) is False

    def test_default_clock_is_the_module_clock(self, monkeypatch):
        monkeypatch.setattr(dates, "utc_now", lambda: NOW)
        assert is_recent_job("2026-09-20T00:00:00Z", max_age_days=7) is True
        assert is_recent_job("2026-09-01T00:00:00Z", max_age_days=7) is False

    def test_date_object_uses_utc_midnight_not_local_date(self):
        """A bare date is midnight UTC; the frozen UTC clock decides, not date.today()."""
        assert is_recent_job(date(2026, 9, 17), max_age_days=7, now=NOW) is False
        assert is_recent_job(date(2026, 9, 18), max_age_days=7, now=NOW) is True
