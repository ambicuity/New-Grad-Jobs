"""Check the scraper's regional scope against the site's wider location vocabulary."""

import json
from pathlib import Path

from ngj.locations import TARGET_COUNTRIES, is_valid_location

SITE = Path(__file__).resolve().parents[1] / "site"


def test_target_countries_are_available_on_the_board() -> None:
    geo = json.loads((SITE / "src/data/geo.json").read_text(encoding="utf-8"))
    names = {code: name for code, name, *_ in geo["countries"]}
    for code, name in TARGET_COUNTRIES.items():
        assert names.get(code) == name, code


def test_regional_examples_are_eligible() -> None:
    cases = json.loads((SITE / "test/location-contract.json").read_text(encoding="utf-8"))
    assert {case["country"] for case in cases} == {*TARGET_COUNTRIES, None}
    for case in cases:
        assert is_valid_location(case["text"]), case
