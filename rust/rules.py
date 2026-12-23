"""Keep Rust's offline rule tables synchronized while Python owns the source lists."""

import json
from pathlib import Path
from typing import Any

from ngj import compensation as pay
from ngj import enrich, taxonomy


def rule_tables() -> dict[str, Any]:
    return {
        "categories": [
            {"id": key, "name": data["name"], "emoji": data["emoji"],
             "title_only": key in taxonomy.TITLE_DRIVEN_CATEGORIES, "keywords": taxonomy._category_keywords(key)}
            for key, data in taxonomy.CATEGORY_PATTERNS.items()
        ],
        "fallback": taxonomy.TITLE_FALLBACK_PATTERNS,
        "last": taxonomy.LAST_RESORT_PATTERNS,
        "suffixes": sorted(taxonomy._COMPANY_SUFFIXES),
        "faang": sorted(taxonomy._NORMALIZED_FAANG_PLUS),
        "unicorns": sorted(taxonomy._NORMALIZED_UNICORNS),
        "sectors": [(sector, sorted(keys)) for sector, keys in taxonomy._NORMALIZED_SECTORS],
        "citizenship": enrich.US_CITIZENSHIP_KEYWORDS,
        "no_sponsorship": enrich.NO_SPONSORSHIP_KEYWORDS,
        "closed": enrich._CLOSED_PHRASE_RE.pattern,
        "closed_title": enrich._CLOSED_TITLE_RE.pattern,
        "bounds": pay._BOUNDS,
        "ranges": [(r.pattern, currency) for r, currency in pay._COMP_RANGE_PATTERNS],
        "single": [(r.pattern, currency) for r, currency in pay._COMP_SINGLE_PATTERNS],
        "india": [pay._INR_RANGE_RE.pattern, pay._LPA_RANGE_RE.pattern],
        "blocked": pay._COMP_BLOCKLIST.pattern,
        "canada": pay._CANADA_RE.pattern,
        "us": pay._US_RE.pattern,
        "other": pay._OTHER_NON_US_RE.pattern,
    }


def rules_text() -> str:
    return json.dumps(rule_tables(), ensure_ascii=False, indent=2) + "\n"


TABLE = Path(__file__).with_name("rules.json")

if __name__ == "__main__":
    TABLE.write_text(rules_text(), encoding="utf-8")
