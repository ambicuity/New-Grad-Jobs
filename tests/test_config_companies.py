#!/usr/bin/env python3
"""Structural guards for the employer boards configured in ``config.yml``.

Company entries are hand-edited in bulk whenever a sourcing sweep adds boards,
which is exactly when copy-paste mistakes slip in: a slug pasted twice, an
``http://`` endpoint, a Greenhouse URL filed under Ashby, or — the easy one to
miss — a Workday ``/wday/cxs/<tenant>/<site>/jobs`` API URL pasted into
``workday_url`` where the scraper expects the *careers* URL and derives the API
path itself via ``build_workday_api_url``.

These tests assert shape only. Liveness is not asserted here: probing every
board over the network would make the suite slow and flaky, so endpoints are
verified by hand at the time they are added and logged in
``docs/removed-companies.md``.
"""

import os
import sys
from collections import Counter
from functools import cache
from typing import Any
from urllib.parse import urlparse

import pytest
import yaml

sys.path.insert(0, os.path.join(os.path.dirname(__file__), '..', 'scripts'))

from ngj.sources.workday import build_workday_api_url  # noqa: E402

ROOT = os.path.join(os.path.dirname(__file__), '..')

# Per-source contract: which key holds the endpoint, and the prefix it must carry.
SOURCE_CONTRACT = {
    'workday': ('workday_url', 'https://'),
    'greenhouse': ('url', 'https://boards-api.greenhouse.io/v1/boards/'),
    'lever': ('url', 'https://api.lever.co/v0/postings/'),
    'ashby': ('url', 'https://api.ashbyhq.com/posting-api/job-board/'),
    'smartrecruiters': ('url', 'https://api.smartrecruiters.com/v1/companies/'),
    'oracle_hcm': ('url', 'https://'),
    'rippling': ('url', 'https://ats.rippling.com/api/v2/board/'),
    'ukg': ('url', 'https://'),
    'adp': ('url', 'https://workforcenow.adp.com/mascsr/default/mdf/recruitment/recruitment.html?cid='),
    'workable': ('url', 'https://apply.workable.com/api/v1/widget/accounts/'),
    'paylocity': ('url', 'https://recruiting.paylocity.com/Recruiting/Jobs/All/'),
    'successfactors': ('url', 'https://'),
    'icims': ('url', 'https://'),
}


@cache
def _config() -> dict[str, Any]:
    with open(os.path.join(ROOT, 'config.yml'), encoding='utf-8') as f:
        return yaml.safe_load(f)


def _companies(source: str) -> list[dict[str, str]]:
    return _config()['apis'][source]['companies']


@pytest.mark.parametrize("source", sorted(SOURCE_CONTRACT))
def test_company_contract(source: str) -> None:
    """Names are unique within each ATS. Each board must match its adapter."""
    key, prefix = SOURCE_CONTRACT[source]
    names: set[str] = set()
    for entry in _companies(source):
        name = entry.get("name", "").strip().lower()
        assert name and name not in names, (source, entry)
        names.add(name)
        url = entry.get(key, "")
        assert url.startswith(prefix) and url[len(prefix):].strip("/").split("/")[0], (source, entry)


def test_board_inventory() -> None:
    endpoints = [
        entry[key].strip().lower()
        for source, (key, _) in SOURCE_CONTRACT.items()
        for entry in _companies(source)
    ]
    assert len(endpoints) >= _config()["filtering"]["min_expected_companies"]
    duplicates = [url for url, count in Counter(endpoints).items() if count > 1]
    assert not duplicates, duplicates


def test_workday_entries_use_careers_urls_not_cxs_api_urls() -> None:
    """``workday_url`` holds the careers URL; the scraper derives the CXS path.

    Storing the ``/wday/cxs/<tenant>/<site>/jobs`` form instead would make
    ``build_workday_api_url`` treat ``jobs`` as the site id and produce a dead
    endpoint, so the mistake fails silently at scrape time rather than loudly here.
    """
    for entry in _companies('workday'):
        url = entry['workday_url']
        parsed = urlparse(url)
        assert parsed.scheme == 'https', f"{entry['name']}: not https -> {url}"
        # hostname, not netloc: it drops any port and userinfo and lowercases the
        # host, so "…myworkdayjobs.com:443" and mixed-case hosts are judged on the
        # host alone. Anchored to the end, since a substring check would also
        # accept "myworkdayjobs.com.evil.example" — a different origin entirely.
        assert parsed.hostname and parsed.hostname.endswith('.myworkdayjobs.com'), (
            f"{entry['name']}: not a Workday host -> {url}"
        )
        assert '/wday/cxs/' not in url, (
            f"{entry['name']}: workday_url must be the careers URL, not the CXS API URL -> {url}"
        )
        api_url = build_workday_api_url(parsed.netloc, parsed.path)
        assert api_url.endswith('/jobs'), f"{entry['name']}: cannot derive an API URL from {url}"
