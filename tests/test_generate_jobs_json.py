#!/usr/bin/env python3
"""Comprehensive tests for generate_jobs_json() in scripts/ngj/outputs/jobs_json.py.

Tests cover JSON structure generation, metadata calculation, category counting,
job sorting, and all edge cases for the main JSON output function.
"""

import os
import sys
from datetime import UTC, datetime, timedelta

import pytest

sys.path.insert(0, os.path.join(os.path.dirname(__file__), '..', 'scripts'))

from contracts import JOBS_SCHEMA_VERSION, compute_job_id, validate_jobs_json_contract  # noqa: E402
from ngj.outputs.jobs_json import generate_jobs_json, resolve_first_seen  # noqa: E402
from ngj.taxonomy import CATEGORY_PATTERNS  # noqa: E402


class TestGenerateJobsJsonStructure:
    """Test JSON structure and metadata generation."""

    def test_empty_jobs_list_generates_valid_structure(self):
        """Empty job list should generate valid JSON with zero counts."""
        config = {}
        result = generate_jobs_json([], config)

        assert 'meta' in result
        assert 'jobs' in result
        assert result['meta']['total_jobs'] == 0
        assert result['jobs'] == []
        assert result['meta']['schema_version'] == JOBS_SCHEMA_VERSION
        # Every category is listed, zero counts included (README markers/sections rely on it).
        assert [c['id'] for c in result['meta']['categories']] == list(CATEGORY_PATTERNS)
        assert all(c['count'] == 0 for c in result['meta']['categories'])

    def test_meta_includes_generated_timestamp(self):
        """Meta section should include ISO timestamp of generation."""
        config = {}
        before = datetime.now(UTC)
        result = generate_jobs_json([], config)
        after = datetime.now(UTC)

        generated_at = result['meta']['generated_at']
        assert isinstance(generated_at, str)
        # Parse and verify it's between before/after
        generated_time = datetime.fromisoformat(generated_at)
        assert before <= generated_time <= after

    def test_meta_total_jobs_matches_job_count(self):
        """Meta total_jobs should match actual number of jobs in array."""
        jobs = [
            {'company': 'A', 'title': 'Job 1', 'url': 'http://a.com/1', 'posted_at': '2026-03-01'},
            {'company': 'B', 'title': 'Job 2', 'url': 'http://b.com/2', 'posted_at': '2026-03-02'},
            {'company': 'C', 'title': 'Job 3', 'url': 'http://c.com/3', 'posted_at': '2026-03-03'},
        ]
        config = {}
        result = generate_jobs_json(jobs, config)

        assert result['meta']['total_jobs'] == 3
        assert len(result['jobs']) == 3

    def test_job_objects_include_all_required_fields(self):
        """Each job object should have all required fields."""
        jobs = [{
            'id': 'test-123',
            'company': 'TestCo',
            'title': 'Software Engineer',
            'location': 'San Francisco, CA',
            'url': 'http://testco.com/job',
            'posted_at': '2026-03-15T10:00:00',
            'source': 'Greenhouse',
            'category': {'id': 'software_engineering', 'name': 'Software Engineering', 'emoji': '💻'},
            'company_tier': {'id': 'faang_plus', 'name': 'FAANG+', 'emoji': '🔥'},
            'flags': {'no_sponsorship': False, 'us_citizenship': False},
            'is_closed': False
        }]
        config = {}
        result = generate_jobs_json(jobs, config)

        job = result['jobs'][0]
        # The legacy slug is replaced: id is kept for compatibility and equals job_id.
        assert job['id'] == job['job_id'] == compute_job_id(jobs[0])
        assert job['company'] == 'TestCo'
        assert job['title'] == 'Software Engineer'
        assert job['location'] == 'San Francisco, CA'
        assert job['url'] == 'http://testco.com/job'
        assert 'posted_at' in job
        # posted_display was dropped: the site/README derive relative ages from posted_at.
        assert 'posted_display' not in job
        assert job['source'] == 'Greenhouse'
        assert job['category'] == {'id': 'software_engineering', 'name': 'Software Engineering', 'emoji': '💻'}
        assert job['company_tier'] == {'id': 'faang_plus', 'name': 'FAANG+', 'emoji': '🔥'}
        assert job['flags'] == {'no_sponsorship': False, 'us_citizenship': False}
        assert job['is_closed'] is False
        assert 'comp' in job  # always present, value may be None

    def test_missing_optional_fields_use_defaults(self):
        """Missing optional fields should use empty strings or default values."""
        jobs = [{'company': 'MinimalCo'}]  # Only company field
        config = {}
        result = generate_jobs_json(jobs, config)

        job = result['jobs'][0]
        assert job['id'] == job['job_id']
        assert job['company'] == 'MinimalCo'
        assert job['title'] == ''
        assert job['location'] == ''
        assert job['url'] == ''
        assert job['source'] == ''
        assert job['category'] == {}
        assert job['company_tier'] == {}
        assert job['flags'] == {}
        assert job['is_closed'] is False
        assert job['comp'] is None

    def test_comp_field_passes_through(self):
        """When the scraper extracts a compensation range, it must be serialized."""
        jobs = [{
            'id': 'tc-1',
            'company': 'TestCo',
            'title': 'Software Engineer',
            'comp': {'min': 120000, 'max': 180000, 'currency': 'USD', 'source': 'posting'},
        }]
        result = generate_jobs_json(jobs, {})
        assert result['jobs'][0]['comp'] == {
            'min': 120000, 'max': 180000, 'currency': 'USD', 'source': 'posting',
        }

    def test_comp_missing_serializes_as_none(self):
        """Jobs without an extractable comp range must serialize comp: None."""
        jobs = [{'id': 'tc-2', 'company': 'TestCo', 'title': 'Engineer'}]
        result = generate_jobs_json(jobs, {})
        assert result['jobs'][0]['comp'] is None


class TestCategoryCountCalculation:
    """Test category count calculation in metadata."""

    def test_categories_counted_correctly(self):
        """Categories should be counted from job category IDs."""
        jobs = [
            {'company': 'A', 'category': {'id': 'software_engineering'}},
            {'company': 'B', 'category': {'id': 'software_engineering'}},
            {'company': 'C', 'category': {'id': 'data_ml'}},
            {'company': 'D', 'category': {'id': 'hardware'}},
            {'company': 'E', 'category': {'id': 'hardware'}},
            {'company': 'F', 'category': {'id': 'hardware'}},
        ]
        config = {}
        result = generate_jobs_json(jobs, config)

        categories = {cat['id']: cat['count'] for cat in result['meta']['categories']}
        assert categories['software_engineering'] == 2
        assert categories['data_ml'] == 1
        assert categories['hardware'] == 3

    def test_zero_count_categories_included_in_metadata(self):
        """Categories with zero jobs are listed with count 0 (README COUNT markers need them)."""
        jobs = [
            {'company': 'A', 'category': {'id': 'software_engineering'}},
            {'company': 'B', 'category': {'id': 'data_ml'}},
        ]
        config = {}
        result = generate_jobs_json(jobs, config)

        counts = {cat['id']: cat['count'] for cat in result['meta']['categories']}
        assert counts['software_engineering'] == 1
        assert counts['data_ml'] == 1
        assert counts['hardware'] == 0
        assert counts['quant_finance'] == 0
        assert counts['product_management'] == 0
        assert list(counts) == list(CATEGORY_PATTERNS)

    def test_category_metadata_includes_name_and_emoji(self):
        """Category metadata should include name and emoji from CATEGORY_PATTERNS."""
        jobs = [
            {'company': 'A', 'category': {'id': 'software_engineering'}},
            {'company': 'B', 'category': {'id': 'data_ml'}},
        ]
        config = {}
        result = generate_jobs_json(jobs, config)

        categories = {cat['id']: cat for cat in result['meta']['categories']}

        swe = categories['software_engineering']
        assert swe['name'] == CATEGORY_PATTERNS['software_engineering']['name']
        assert swe['emoji'] == CATEGORY_PATTERNS['software_engineering']['emoji']

        ml = categories['data_ml']
        assert ml['name'] == CATEGORY_PATTERNS['data_ml']['name']
        assert ml['emoji'] == CATEGORY_PATTERNS['data_ml']['emoji']

    def test_missing_category_defaults_to_other(self):
        """Jobs without category should be counted as 'other'."""
        jobs = [
            {'company': 'A', 'category': {}},
            {'company': 'B'},  # No category field
            {'company': 'C', 'category': {'id': 'software_engineering'}},
        ]
        config = {}
        result = generate_jobs_json(jobs, config)

        categories = {cat['id']: cat['count'] for cat in result['meta']['categories']}
        # Jobs with missing/empty category default to 'other'
        assert categories.get('other', 0) == 2
        assert categories.get('software_engineering', 0) == 1

    def test_unknown_category_id_counted_separately(self):
        """Unknown category IDs should be counted but may not be in final metadata."""
        jobs = [
            {'company': 'A', 'category': {'id': 'software_engineering'}},
            {'company': 'B', 'category': {'id': 'unknown_category'}},
        ]
        config = {}
        result = generate_jobs_json(jobs, config)

        # Unknown categories are counted but not included in metadata
        # (only categories in CATEGORY_PATTERNS appear in metadata)
        category_ids = [cat['id'] for cat in result['meta']['categories']]
        assert 'software_engineering' in category_ids
        assert 'unknown_category' not in category_ids


class TestJobSorting:
    """Test job sorting by date."""

    def test_jobs_sorted_by_date_descending(self):
        """Jobs should be sorted by posted_at date in descending order (newest first)."""
        jobs = [
            {'company': 'A', 'posted_at': '2026-03-10'},
            {'company': 'B', 'posted_at': '2026-03-15'},  # Newest
            {'company': 'C', 'posted_at': '2026-03-01'},  # Oldest
            {'company': 'D', 'posted_at': '2026-03-12'},
        ]
        config = {}
        result = generate_jobs_json(jobs, config)

        companies = [job['company'] for job in result['jobs']]
        assert companies == ['B', 'D', 'A', 'C']

    def test_jobs_with_datetime_objects_sort_correctly(self):
        """Jobs with datetime objects should sort by datetime descending."""
        jobs = [
            {'company': 'A', 'posted_at': datetime(2026, 3, 10, 12, 0, 0)},
            {'company': 'B', 'posted_at': datetime(2026, 3, 15, 8, 30, 0)},
            {'company': 'C', 'posted_at': datetime(2026, 3, 15, 14, 45, 0)},
        ]
        config = {}
        result = generate_jobs_json(jobs, config)

        companies = [job['company'] for job in result['jobs']]
        assert companies == ['C', 'B', 'A']

    def test_jobs_with_missing_dates_sorted_to_end(self):
        """Jobs with missing/None posted_at should appear at the end."""
        jobs = [
            {'company': 'A', 'posted_at': '2026-03-15'},
            {'company': 'B', 'posted_at': None},
            {'company': 'C', 'posted_at': '2026-03-10'},
            {'company': 'D'},  # Missing posted_at
        ]
        config = {}
        result = generate_jobs_json(jobs, config)

        companies = [job['company'] for job in result['jobs']]
        # A and C sorted by date, B and D at the end
        assert companies[:2] == ['A', 'C']
        assert set(companies[2:]) == {'B', 'D'}

    def test_jobs_with_unix_timestamps_sorted_correctly(self):
        """Jobs with Unix timestamps (milliseconds) should sort correctly."""
        base_time = datetime(2026, 3, 15, 0, 0, 0, tzinfo=UTC)
        jobs = [
            {'company': 'A', 'posted_at': int(base_time.timestamp() * 1000)},  # Now
            {'company': 'B', 'posted_at': int((base_time - timedelta(days=5)).timestamp() * 1000)},  # 5 days ago
            {'company': 'C', 'posted_at': int((base_time + timedelta(hours=2)).timestamp() * 1000)},  # 2 hours future
        ]
        config = {}
        result = generate_jobs_json(jobs, config)

        companies = [job['company'] for job in result['jobs']]
        assert companies == ['C', 'A', 'B']


class TestDateFormatting:
    """Test date formatting in job output."""

    def test_posted_at_converted_to_iso_format(self):
        """posted_at should be converted to ISO format string."""
        jobs = [{'company': 'A', 'posted_at': datetime(2026, 3, 15, 14, 30, 0)}]
        config = {}
        result = generate_jobs_json(jobs, config)

        posted_at = result['jobs'][0]['posted_at']
        assert isinstance(posted_at, str)
        assert '2026-03-15' in posted_at

    def test_published_posted_at_formats_as_human_readable_age(self):
        """Consumers render ages from the published ISO posted_at."""
        from datetime import datetime

        from ngj.dates import format_posted_date

        jobs = [{'company': 'A', 'posted_at': '2026-03-15T10:00:00'}]
        result = generate_jobs_json(jobs, {})

        published = result['jobs'][0]['posted_at']
        assert published == '2026-03-15T10:00:00Z'
        now = datetime(2026, 3, 18, 12, 0, tzinfo=UTC)
        assert format_posted_date(published, now) == '3 days ago'

    def test_none_posted_at_handled_gracefully(self):
        """None posted_at should not cause errors."""
        jobs = [{'company': 'A', 'posted_at': None}]
        config = {}
        result = generate_jobs_json(jobs, config)

        # Should not crash; an unparseable/missing date publishes as ""
        assert result['jobs'][0]['posted_at'] == ''


class TestEdgeCases:
    """Test edge cases and boundary conditions."""

    def test_large_job_list_processed_correctly(self):
        """Large job lists should be processed without errors."""
        jobs = [
            {
                'company': f'Company{i}',
                'title': f'Job {i}',
                'url': f'http://company{i}.com/job',
                'posted_at': f'2026-03-{(i % 28) + 1:02d}',
                'category': {'id': 'software_engineering'}
            }
            for i in range(1000)
        ]
        config = {}
        result = generate_jobs_json(jobs, config)

        assert result['meta']['total_jobs'] == 1000
        assert len(result['jobs']) == 1000

    def test_special_characters_in_job_fields(self):
        """Special characters in job fields should be preserved."""
        jobs = [{
            'company': 'Test & Co. <Company>',
            'title': 'Engineer "Senior" (L4)',
            'location': "San Francisco's Bay Area",
            'url': 'http://test.com/job?id=123&dept=eng',
        }]
        config = {}
        result = generate_jobs_json(jobs, config)

        job = result['jobs'][0]
        assert job['company'] == 'Test & Co. <Company>'
        assert job['title'] == 'Engineer "Senior" (L4)'
        assert job['location'] == "San Francisco's Bay Area"
        assert job['url'] == 'http://test.com/job?id=123&dept=eng'

    def test_unicode_characters_handled_correctly(self):
        """Unicode characters should be handled correctly."""
        jobs = [{
            'company': 'Café Résumé™',
            'title': '软件工程师 Software Engineer',
            'location': 'München, Deutschland 🇩🇪',
        }]
        config = {}
        result = generate_jobs_json(jobs, config)

        job = result['jobs'][0]
        assert job['company'] == 'Café Résumé™'
        assert job['title'] == '软件工程师 Software Engineer'
        assert job['location'] == 'München, Deutschland 🇩🇪'

    def test_all_categories_represented_correctly(self):
        """All CATEGORY_PATTERNS categories should be represented when present."""
        jobs = [
            {'company': 'A', 'category': {'id': 'software_engineering'}},
            {'company': 'B', 'category': {'id': 'data_ml'}},
            {'company': 'C', 'category': {'id': 'data_engineering'}},
            {'company': 'D', 'category': {'id': 'infrastructure_sre'}},
            {'company': 'E', 'category': {'id': 'product_management'}},
            {'company': 'F', 'category': {'id': 'quant_finance'}},
            {'company': 'G', 'category': {'id': 'hardware'}},
            {'company': 'H', 'category': {'id': 'other'}},
        ]
        config = {}
        result = generate_jobs_json(jobs, config)

        nonzero = {cat['id'] for cat in result['meta']['categories'] if cat['count']}
        assert nonzero == {
            'software_engineering', 'data_ml', 'data_engineering',
            'infrastructure_sre', 'product_management', 'quant_finance',
            'hardware', 'other'
        }

    def test_duplicate_job_ids_are_dropped_as_a_safety_net(self, caplog):
        """ngj.dedup should already have removed these; a repeat job_id is logged and dropped."""
        jobs = [
            {'company': 'A', 'title': 'Engineer', 'url': 'http://a.com/1'},
            {'company': 'A', 'title': 'Engineer II', 'url': 'http://a.com/1?utm_source=x'},  # same posting
            {'company': 'A', 'title': 'Engineer', 'url': 'http://a.com/2'},
        ]
        result = generate_jobs_json(jobs, {})

        assert sorted(j['url'] for j in result['jobs']) == ['http://a.com/1', 'http://a.com/2']
        assert result['meta']['total_jobs'] == 2
        assert len({j['job_id'] for j in result['jobs']}) == 2
        assert 'Duplicate job_id' in caplog.text

    def test_config_parameter_not_used(self):
        """Config parameter exists but is not currently used by the function."""
        jobs = [{'company': 'A', 'title': 'Job 1'}]
        config_1 = {'some': 'config'}
        config_2 = {}

        result_1 = generate_jobs_json(jobs, config_1)
        result_2 = generate_jobs_json(jobs, config_2)

        # Results should be identical regardless of config
        assert result_1['meta']['total_jobs'] == result_2['meta']['total_jobs']
        assert len(result_1['jobs']) == len(result_2['jobs'])


class TestGenerateJobsJsonPayloadSplit:
    """Heavy description fields live in lazily-loaded shards, not jobs.json."""

    def _job(self):
        return {
            'id': 'x', 'company': 'Acme', 'title': 'SWE', 'location': 'NYC',
            'url': 'https://acme.test/1', 'source': 'Greenhouse',
            'posted_at': '2026-03-01', 'description': 'short',
            'description_html': '<p>' + ('Long body. ' * 50) + '</p>',
        }

    def test_heavy_description_fields_are_not_published_in_jobs_json(self):
        job = generate_jobs_json([self._job()], {})['jobs'][0]

        assert 'description_html' not in job
        assert 'full_description' not in job
        assert job['description'] == 'short'

    def test_each_job_carries_stable_job_id(self):
        from contracts import compute_job_id

        raw = self._job()
        job = generate_jobs_json([dict(raw)], {})['jobs'][0]

        assert job['job_id'] == compute_job_id(raw)
        assert job['job_id'].startswith('job_')

    def test_build_full_descriptions_prefers_cleaned_html(self):
        from contracts import compute_job_id
        from ngj.outputs.jobs_json import build_full_descriptions

        raw = self._job()
        texts = build_full_descriptions([raw])

        text = texts[compute_job_id(raw)]
        assert text.startswith('Long body.')
        assert '<p>' not in text

    def test_build_full_descriptions_falls_back_to_snippet(self):
        from contracts import compute_job_id
        from ngj.outputs.jobs_json import build_full_descriptions

        raw = {**self._job(), 'description_html': ''}

        assert build_full_descriptions([raw])[compute_job_id(raw)] == 'short'


class TestGenerateJobsJsonImmutabilityAndDeterminism:
    """generate_jobs_json must not reorder its input and must be deterministic."""

    def test_does_not_sort_callers_list_in_place(self):
        jobs = [
            {'company': 'Old', 'title': 'SWE', 'url': 'https://x/old', 'posted_at': '2026-01-01T00:00:00Z'},
            {'company': 'New', 'title': 'SWE', 'url': 'https://x/new', 'posted_at': '2026-03-01T00:00:00Z'},
        ]
        before = [dict(job) for job in jobs]

        result = generate_jobs_json(jobs, {})

        assert jobs == before  # same order, same contents
        assert [job['company'] for job in result['jobs']] == ['New', 'Old']

    def test_equal_dates_tie_break_by_job_id(self):
        from contracts import compute_job_id

        same_day = '2026-03-01T00:00:00Z'
        jobs = [
            {'company': f'Co{i}', 'title': 'SWE', 'url': f'https://x/{i}', 'posted_at': same_day}
            for i in range(6)
        ]
        forward = generate_jobs_json(jobs, {})['jobs']
        backward = generate_jobs_json(list(reversed(jobs)), {})['jobs']

        ids = [job['job_id'] for job in forward]
        assert ids == sorted(compute_job_id(job) for job in jobs)
        assert [job['job_id'] for job in backward] == ids


class TestFirstSeenCarryForward:
    NOW = datetime(2026, 9, 24, 12, 0, tzinfo=UTC)

    def _job(self, n, posted='2026-09-01T00:00:00Z'):
        return {'company': 'A', 'title': f'T{n}', 'url': f'https://a.com/{n}', 'source': 'Greenhouse',
                'posted_at': posted}

    def test_bootstrap_without_previous_data_uses_posted_at(self):
        result = generate_jobs_json([self._job(1)], now=self.NOW)
        assert result['jobs'][0]['first_seen'] == '2026-09-01T00:00:00Z'

    def test_bootstrap_without_posted_at_uses_now(self):
        result = generate_jobs_json([self._job(1, posted=None)], now=self.NOW)
        assert result['jobs'][0]['first_seen'].startswith('2026-09-24T12:00:00')

    def test_known_job_carries_first_seen_forward(self):
        job_id = compute_job_id(self._job(1))
        result = generate_jobs_json([self._job(1)], previous_first_seen={job_id: '2026-08-01T00:00:00Z'},
                                    now=self.NOW)
        assert result['jobs'][0]['first_seen'] == '2026-08-01T00:00:00Z'

    def test_new_job_after_bootstrap_is_first_seen_now(self):
        previous = {compute_job_id(self._job(1)): '2026-08-01T00:00:00Z'}
        result = generate_jobs_json([self._job(1), self._job(2, posted='2026-09-23')], previous_first_seen=previous,
                                    now=self.NOW)
        by_url = {j['url']: j['first_seen'] for j in result['jobs']}
        assert by_url['https://a.com/1'] == '2026-08-01T00:00:00Z'
        assert by_url['https://a.com/2'].startswith('2026-09-24T12:00:00')

    def test_old_posting_missing_from_the_previous_run_is_not_new(self):
        """A job that dropped out of one bad scrape, or sits on a newly added board, keeps its real age."""
        previous = {compute_job_id(self._job(1)): '2026-08-01T00:00:00Z'}
        result = generate_jobs_json([self._job(2, posted='2026-09-10')], previous_first_seen=previous, now=self.NOW)
        assert result['jobs'][0]['first_seen'] == '2026-09-10T00:00:00Z'

    def test_wrongly_new_stamp_from_an_earlier_run_is_corrected(self):
        job = self._job(1, posted='2026-09-10')
        result = generate_jobs_json([job], previous_first_seen={compute_job_id(job): '2026-09-22T06:00:00Z'},
                                    now=self.NOW)
        assert result['jobs'][0]['first_seen'] == '2026-09-10T00:00:00Z'

    @pytest.mark.parametrize('posted, expected', [
        ('2026-09-22T12:00:00Z', '2026-09-24T12:00:00Z'),  # exactly 48 h: still counts as new
        ('2026-09-22T11:59:00Z', '2026-09-22T11:59:00Z'),
        ('2026-09-30T00:00:00Z', '2026-09-24T12:00:00Z'),  # a future date never moves first_seen forward
        (None, '2026-09-24T12:00:00Z'),
    ])
    def test_new_job_boundary(self, posted, expected):
        assert resolve_first_seen('job_x', {'posted_at': posted}, {'job_y': 'then'}, '2026-09-24T12:00:00Z') == expected

    def test_malformed_previous_value_does_not_stop_the_run(self):
        job = {'posted_at': '2026-09-10'}
        assert resolve_first_seen('job_x', job, {'job_x': 'then'}, '2026-09-24T12:00:00Z') == 'then'

    def test_resolve_first_seen_prefers_carried_value(self):
        assert resolve_first_seen('job_x', {}, {'job_x': 'then'}, 'now') == 'then'


def test_real_generated_output_passes_the_contract():
    """The contract is checked against generate_jobs_json output, not a hand-built payload."""
    jobs = [
        {'company': 'Acme', 'title': 'SWE', 'url': 'https://acme.com/1', 'source': 'Greenhouse',
         'posted_at': '2026-09-01', 'category': {'id': 'software_engineering'}, 'company_tier': {},
         'flags': {}, 'is_closed': False},
        {'company': 'Acme', 'title': 'SWE', 'url': 'https://acme.com/2', 'source': 'Greenhouse',
         'posted_at': '2026-09-01', 'category': {'id': 'software_engineering'}, 'company_tier': {},
         'flags': {}, 'is_closed': False},
    ]
    ok, errors = validate_jobs_json_contract(generate_jobs_json(jobs))
    assert ok, errors
