#!/usr/bin/env python3
"""Tests for timezone-aware date normalization (scripts/ngj/dates.py)."""

import os
import sys
from datetime import UTC, date, datetime, timedelta, timezone

import pytest

sys.path.insert(0, os.path.join(os.path.dirname(__file__), '..', 'scripts'))

from ngj.dates import (  # noqa: E402
    extract_sort_date,
    format_posted_date,
    get_iso_date,
    is_recent_job,
    normalize_date_string,
)

FIXED_NOW_UTC = datetime(2026, 3, 4, 12, 0, 0, tzinfo=UTC)


def test_is_recent_job_rejects_none_and_nan():
    assert is_recent_job(None, 7) is False
    assert is_recent_job(float('nan'), 7) is False


def test_is_recent_job_empty_string_returns_false():
    assert is_recent_job('', 7) is False



def test_normalize_date_string_jobspy_human_readable_variants():
    now = FIXED_NOW_UTC.replace(tzinfo=None)
    assert normalize_date_string('Posted Today', FIXED_NOW_UTC) == now.strftime('%Y-%m-%d')
    assert normalize_date_string('Yesterday', FIXED_NOW_UTC) == (now - timedelta(days=1)).strftime('%Y-%m-%d')
    assert normalize_date_string('Posted 2 Days Ago', FIXED_NOW_UTC) == (now - timedelta(days=2)).strftime('%Y-%m-%d')
    assert normalize_date_string('30+ Days Ago', FIXED_NOW_UTC) == (now - timedelta(days=30)).strftime('%Y-%m-%d')
    assert normalize_date_string('Posted 3 hours ago', FIXED_NOW_UTC) == now.strftime('%Y-%m-%d')
    assert normalize_date_string('45 minutes ago', FIXED_NOW_UTC) == now.strftime('%Y-%m-%d')
    assert normalize_date_string('1 hour ago', FIXED_NOW_UTC) == now.strftime('%Y-%m-%d')
    assert normalize_date_string('1 minute ago', FIXED_NOW_UTC) == now.strftime('%Y-%m-%d')


def test_normalize_date_string_fixed_reference_date_relative_phrases():
    ref = datetime(2024, 6, 15, 12, 0, 0, tzinfo=UTC)
    assert normalize_date_string('today', ref) == '2024-06-15'
    assert normalize_date_string('yesterday', ref) == '2024-06-14'
    assert normalize_date_string('2 days ago', ref) == '2024-06-13'


def test_normalize_date_string_reference_date_keyword():
    """The `reference_date` keyword (issue #49) resolves relative phrases."""
    ref = datetime(2024, 6, 15, 12, 0, 0, tzinfo=UTC)
    assert normalize_date_string('today', reference_date=ref) == '2024-06-15'
    assert normalize_date_string('3 days ago', reference_date=ref) == '2024-06-12'


def test_normalize_date_string_now_utc_alias_still_works():
    """`now_utc` remains a backward-compatible alias for existing callers."""
    ref = datetime(2024, 6, 15, 12, 0, 0, tzinfo=UTC)
    assert normalize_date_string('yesterday', now_utc=ref) == '2024-06-14'


def test_normalize_date_string_reference_date_takes_precedence_over_now_utc():
    ref = datetime(2024, 6, 15, 12, 0, 0, tzinfo=UTC)
    other = datetime(2020, 1, 1, 12, 0, 0, tzinfo=UTC)
    assert normalize_date_string('today', reference_date=ref, now_utc=other) == '2024-06-15'


def test_normalize_date_string_hours_ago():
    """'X hours ago' and 'X hour ago' resolve to today's date."""
    now = FIXED_NOW_UTC.replace(tzinfo=None)
    today = now.strftime('%Y-%m-%d')
    assert normalize_date_string('Posted 3 Hours Ago', FIXED_NOW_UTC) == today
    assert normalize_date_string('1 hour ago', FIXED_NOW_UTC) == today
    assert normalize_date_string('posted 12 hours ago', FIXED_NOW_UTC) == today


def test_normalize_date_string_minutes_ago():
    """'X minutes ago' and 'X minute ago' resolve to today's date."""
    now = FIXED_NOW_UTC.replace(tzinfo=None)
    today = now.strftime('%Y-%m-%d')
    assert normalize_date_string('45 minutes ago', FIXED_NOW_UTC) == today
    assert normalize_date_string('1 minute ago', FIXED_NOW_UTC) == today
    assert normalize_date_string('Posted 30 Minutes Ago', FIXED_NOW_UTC) == today


def test_normalize_date_string_native_date_object_returns_iso_string():
    """Regression: native date/datetime objects must be coerced to ISO string.

    Workday and JobSpy API clients can return already-parsed date/datetime
    objects.  Previously the function returned them unchanged, causing
    dateparser to emit hundreds of 'Parser must be a string or character
    stream, not date' warnings during CI runs.
    """
    d = date(2026, 3, 5)
    result = normalize_date_string(d)
    assert isinstance(result, str), "Expected ISO string, got non-string type"
    assert result == '2026-03-05'

    dt = datetime(2026, 3, 5, 12, 30, 0)
    result_dt = normalize_date_string(dt)
    assert isinstance(result_dt, str), "Expected ISO string, got non-string type"
    assert result_dt.startswith('2026-03-05')




def test_normalize_date_string_preserves_utc_offset_strings():
    value = '2026-03-01T12:34:56+05:30'
    assert normalize_date_string(value, FIXED_NOW_UTC) == value


def test_normalize_date_string_returns_string_for_none_and_nan():
    assert normalize_date_string(None) == ''
    assert normalize_date_string(float('nan')) == ''


def test_normalize_date_string_handles_empty_string():
    assert normalize_date_string('') == ''


def test_normalize_date_string_preserves_unmatched_unicode_text():
    value = '投稿日: 新卒 2時間前'
    assert normalize_date_string(value, FIXED_NOW_UTC) == value


def test_is_recent_job_handles_utc_offset_string_by_normalizing_to_utc(monkeypatch):
    monkeypatch.setattr('ngj.dates.datetime', _fixed_datetime_class(FIXED_NOW_UTC))

    old_instant_utc = FIXED_NOW_UTC - timedelta(days=7, hours=1)
    plus14 = timezone(timedelta(hours=14))
    old_plus14_str = old_instant_utc.astimezone(plus14).isoformat()

    assert is_recent_job(old_plus14_str, 7) is False


def test_is_recent_job_handles_timezone_aware_datetime_object(monkeypatch):
    monkeypatch.setattr('ngj.dates.datetime', _fixed_datetime_class(FIXED_NOW_UTC))

    fresh_instant_utc = FIXED_NOW_UTC - timedelta(days=1)
    minus8 = timezone(timedelta(hours=-8))
    fresh_minus8_dt = fresh_instant_utc.astimezone(minus8)

    assert is_recent_job(fresh_minus8_dt, 7) is True


def test_is_recent_job_handles_unix_millis(monkeypatch):
    monkeypatch.setattr('ngj.dates.datetime', _fixed_datetime_class(FIXED_NOW_UTC))

    recent_ms = int((FIXED_NOW_UTC - timedelta(days=1)).timestamp() * 1000)
    old_ms = int((FIXED_NOW_UTC - timedelta(days=8)).timestamp() * 1000)

    assert is_recent_job(recent_ms, 7) is True
    assert is_recent_job(old_ms, 7) is False


def test_is_recent_job_handles_naive_datetime(monkeypatch):
    monkeypatch.setattr('ngj.dates.datetime', _fixed_datetime_class(FIXED_NOW_UTC))

    naive_recent = (FIXED_NOW_UTC - timedelta(days=1)).replace(tzinfo=None)
    assert is_recent_job(naive_recent, 7) is True


def test_is_recent_job_boundary_behavior_for_recent_window(monkeypatch):
    monkeypatch.setattr('ngj.dates.datetime', _fixed_datetime_class(FIXED_NOW_UTC))

    just_inside = (FIXED_NOW_UTC - timedelta(days=7) + timedelta(minutes=1)).isoformat()
    just_outside = (FIXED_NOW_UTC - timedelta(days=7) - timedelta(minutes=1)).isoformat()

    assert is_recent_job(just_inside, 7) is True
    assert is_recent_job(just_outside, 7) is False


def test_format_posted_date_handles_posted_today_without_negative_day_drift(monkeypatch):
    just_after_midnight_utc = datetime(2026, 3, 4, 0, 30, 0, tzinfo=UTC)
    monkeypatch.setattr('ngj.dates.datetime', _fixed_datetime_class(just_after_midnight_utc))

    assert format_posted_date('Posted Today') == 'Today'


def test_format_posted_date_normalizes_timezone_aware_strings(monkeypatch):
    monkeypatch.setattr('ngj.dates.datetime', _fixed_datetime_class(FIXED_NOW_UTC))

    value = '2026-03-01T12:34:56+05:30'
    assert format_posted_date(value) == '3 days ago'


def test_get_iso_date_normalizes_timezone_aware_strings_to_utc(monkeypatch):
    monkeypatch.setattr('ngj.dates.datetime', _fixed_datetime_class(FIXED_NOW_UTC))

    value = '2026-03-01T12:34:56+05:30'
    assert get_iso_date(value) == '2026-03-01T07:04:56Z'


def test_get_iso_date_handles_unix_millis_in_utc(monkeypatch):
    monkeypatch.setattr('ngj.dates.datetime', _fixed_datetime_class(FIXED_NOW_UTC))

    recent_ms = int(datetime(2024, 3, 9, 10, 0, 0, tzinfo=UTC).timestamp() * 1000)
    assert get_iso_date(recent_ms) == '2024-03-09T10:00:00Z'


def test_get_iso_date_emits_explicit_utc_designator():
    # Naive inputs are treated as UTC; the output must say so, otherwise
    # browsers parse the string as local time.
    assert get_iso_date('2026-09-24T14:50:21') == '2026-09-24T14:50:21Z'
    assert get_iso_date('2026-09-24') == '2026-09-24T00:00:00Z'


def test_get_iso_date_keeps_milliseconds_only():
    # Six-digit fractions are not part of the ECMAScript date-time format.
    assert get_iso_date('2026-09-24T14:50:21.850000') == '2026-09-24T14:50:21.850Z'


def test_get_iso_date_output_round_trips_through_readers(monkeypatch):
    monkeypatch.setattr('ngj.dates.datetime', _fixed_datetime_class(FIXED_NOW_UTC))

    published = get_iso_date('2026-03-02T12:00:00+00:00')
    assert published == '2026-03-02T12:00:00Z'
    assert get_iso_date(published) == published
    assert is_recent_job(published, 7) is True
    assert extract_sort_date({'posted_at': published}) == datetime(2026, 3, 2, 12, 0, 0)
    assert format_posted_date(published) == '2 days ago'


def test_get_iso_date_handles_none_nan_empty_and_malformed():
    assert get_iso_date(None) == ''
    assert get_iso_date(float('nan')) == ''
    assert get_iso_date('') == ''
    assert get_iso_date('not-a-date') == ''


def test_extract_sort_date_normalizes_unix_millis_and_offset_strings(monkeypatch):
    monkeypatch.setattr('ngj.dates.datetime', _fixed_datetime_class(FIXED_NOW_UTC))

    recent_ms = int((FIXED_NOW_UTC - timedelta(days=2)).timestamp() * 1000)
    assert extract_sort_date({'posted_at': recent_ms}) == datetime(2026, 3, 2, 12, 0, 0)
    assert extract_sort_date({'posted_at': '2026-03-01T00:30:00+14:00'}) == datetime(2026, 2, 28, 10, 30, 0)


def test_extract_sort_date_parses_human_readable_and_invalid_values(monkeypatch):
    monkeypatch.setattr('ngj.dates.datetime', _fixed_datetime_class(FIXED_NOW_UTC))

    assert extract_sort_date({'posted_at': 'Posted Today'}) == datetime(2026, 3, 4, 0, 0, 0)
    assert extract_sort_date({'posted_at': 'not-a-date'}) == datetime.min
    assert extract_sort_date({'posted_at': ''}) == datetime.min
    assert extract_sort_date({'posted_at': None}) == datetime.min


def _fixed_datetime_class(fixed_now: datetime):
    class _FixedDateTime(datetime):
        @classmethod
        def now(cls, tz=None):
            if tz is None:
                return fixed_now.replace(tzinfo=None)
            return fixed_now.astimezone(tz)

        @classmethod
        def fromtimestamp(cls, ts, tz=None):
            return datetime.fromtimestamp(ts, tz=tz)

        @classmethod
        def combine(cls, date_obj, time_obj):
            return datetime.combine(date_obj, time_obj)

    return _FixedDateTime


def test_missing_iso_dates_are_quiet_but_malformed_dates_warn(caplog: pytest.LogCaptureFixture) -> None:
    for missing in (None, "", "  ", float("nan")):
        assert get_iso_date(missing) == ""
    assert not caplog.records
    assert get_iso_date("bad-date") == ""
    assert "could not parse ISO date 'bad-date'" in caplog.text
