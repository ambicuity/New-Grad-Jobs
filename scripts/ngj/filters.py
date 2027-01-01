"""Job filtering: exclusion signals, new-grad/track signals, recency, location.

``filter_jobs`` is the single inclusion gate applied after deduplication.

The gate is deliberately broad (owner decision): an unlevelled "Software
Engineer" passes on the configured signals. Every signal matches at token
boundaries — never as a raw substring — so "ai" does not match "Maintenance",
"I" does not match a middle initial, and "2026" does not match a req id.
"""

from __future__ import annotations

import re
from dataclasses import dataclass
from datetime import datetime
from functools import lru_cache
from typing import Any

from ngj.dates import extract_sort_date, is_recent_job
from ngj.locations import is_valid_location
from ngj.taxonomy import is_engineering_network_title

__all__ = [
    'DEFAULT_EXCLUSION_SIGNALS',
    'DEFAULT_INTERNSHIP_SIGNALS',
    'DEFAULT_LEVEL_SIGNALS',
    'DEFAULT_STRONG_NEW_GRAD_SIGNALS',
    'NEAR_MISS_REASONS',
    'Verdict',
    'classify_job',
    'filter_jobs',
    'is_internship_title',
    'partition_jobs',
    'passes_title_rules',
    'find_padded_signals',
    'has_excluded_level',
    'has_new_grad_signal',
    'has_strong_new_grad_signal',
    'has_track_signal',
    'is_excluded_employment_type',
    'is_title_excluded',
    'is_valid_location',
]

# Used when config.yml has no filtering.exclusion_signals. Hard exclusions:
# a title carrying one is neither curated nor a near miss.
DEFAULT_EXCLUSION_SIGNALS: tuple[str, ...] = (
    'senior', 'sr.', 'sr', 'staff', 'principal', 'lead', 'manager',
    'director', 'vp', 'vice president', 'head of', 'architect',
    'distinguished', 'fellow',
)

# Used when config.yml has no filtering.internship_signals. Soft: an
# internship/co-op is never curated but becomes a near miss (intern_or_coop).
DEFAULT_INTERNSHIP_SIGNALS: tuple[str, ...] = (
    'intern', 'internship', 'co-op', 'co op', 'coop', 'student',
    'summer analyst', 'summer associate',
)

# Soft rules, in the order their reasons are recorded on a near miss.
REASON_INTERN = 'intern_or_coop'
REASON_LEVEL = 'level_iii_plus'
REASON_LOCATION = 'outside_target_countries'
REASON_AGE = 'older_than_max_age'
NEAR_MISS_REASONS: tuple[str, ...] = (REASON_INTERN, REASON_LEVEL, REASON_LOCATION, REASON_AGE)
DEFAULT_NEAR_MISS_MAX_AGE_DAYS = 120
DEFAULT_MAX_NEAR_MISSES = 4000

# Used when config.yml has no filtering.strong_new_grad_signals. Phrases strong
# enough to pass without a track signal. Generic role titles are deliberately
# absent — "Software Engineer" alone must not bypass the track-signal
# requirement. Move the cohort years forward as each hiring cycle opens.
DEFAULT_STRONG_NEW_GRAD_SIGNALS: tuple[str, ...] = (
    "new grad", "new graduate", "graduate program", "graduate programme", "graduate scheme", "campus", "university grad",
    "university graduate", "college grad", "college graduate", "early career", "2025 start", "2026 start", "2027 start",
    "2028 start", "2025", "2026", "2027",
)

# Used when config.yml has no filtering.level_signals: entry-level markers
# matched as standalone level tokens ("Engineer I", "SDE II", "(L3)").
DEFAULT_LEVEL_SIGNALS: tuple[str, ...] = ('I', 'II', 'L3', 'L4', 'E3', 'E4')


# --- Token matching ----------------------------------------------------------
# Level tokens ("I", "II", "L3") sit after a separator and before the end, a
# separator or a "/<level>" pairing. So "Engineer I", "Engineer I/II", "(L3)"
# and "Engineer-II," match; "Alvin I. Goodman", "I/O", "L2/L3" and "L3Harris"
# do not.
_LEVEL_TOKEN_RE = re.compile(r'^(?:[ivx]+|[le]\d)$', re.IGNORECASE)
# Words that also prefix req ids in titles ("JR-2026-0042", "JR 1234"): such a
# signal never matches when a number follows it.
_REQ_ID_PREFIX_SIGNALS = frozenset({'jr'})
_LEVEL_LEFT = r'(?<=[\s(\-,\[])'
_LEVEL_RIGHT = r'(?=$|[\s),\-|:;\]]|/(?:[ivx]+|[le]\d)\b)'

# Senior roman numerals and bare digits only count right after a role noun, so
# "Vitamin V" or "Web3" never look like levels.
_ROLE_NOUNS = (
    r'engineer|developer|scientist|analyst|programmer|technologist|sde|swe|'
    r'specialist|associate|consultant|administrator|designer|technician|level|grade'
)
_ENTRY_LEVEL_RE = re.compile(
    rf'{_LEVEL_LEFT}(?:i|ii){_LEVEL_RIGHT}|\blevel\s*[12]\b|(?<![\w/])[le][34](?![\w/])',
    re.IGNORECASE,
)
_SENIOR_LEVEL_RE = re.compile(
    rf'\b(?:{_ROLE_NOUNS})(?:\s+|\s*,\s*|-)(?:iii|iv|v|vi|vii|viii|[3-9]){_LEVEL_RIGHT}'
    rf'|{_LEVEL_LEFT}[le][5-9]{_LEVEL_RIGHT}',
    re.IGNORECASE,
)

# Track signals also match common inflections: "engineer" -> "Engineering",
# "developer" -> "Developers", "platform" -> "Platforms".
_TRACK_SUFFIX = r'(?:s|es|ing|ings|ers?|ed)?'
# CJK and later blocks have no inter-word spaces, so boundaries cannot apply.
_CJK_START = 0x2E80


def _signal_pattern(raw: str, suffix: str = '') -> str | None:
    """Regex source for one configured signal, matched at token boundaries.

    * a trailing level token ("I", "sde ii", "l3") -> level-token boundaries;
    * a bare number ("2026") -> not inside a longer number or a req id
      ("R20261234", "JR-2026-0042", "#2026");
    * anything else -> whole words; ``suffix`` allows inflections.
    """
    words = raw.strip().lower().split()
    if not words:
        return None
    body = r'\s+'.join(re.escape(word) for word in words)
    if _LEVEL_TOKEN_RE.match(words[-1]):
        left = _LEVEL_LEFT if len(words) == 1 else r'(?<!\w)'
        return f'{left}{body}{_LEVEL_RIGHT}'
    if len(words) == 1 and words[0].isdigit():
        return rf'(?<![\w#]){body}(?!\w|-\d)'
    if suffix and all(ord(ch) >= _CJK_START for ch in ''.join(words)):
        return body  # scripts written without spaces: substring is the word
    if words[-1][-1].isalpha():
        body += suffix
    left = r'(?<!\w)' if words[0][0].isalnum() else ''
    right = r'(?!\w)' if words[-1][-1].isalnum() else ''
    if len(words) == 1 and words[0] in _REQ_ID_PREFIX_SIGNALS:
        right += r'(?![-/#]?\s*\d)'
    return f'{left}{body}{right}'


@lru_cache(maxsize=64)
def _compile_signals(signals: tuple[Any, ...], suffix: str = '') -> re.Pattern[str] | None:
    parts = [
        pattern
        for raw in signals
        if isinstance(raw, str) and (pattern := _signal_pattern(raw, suffix))
    ]
    if not parts:
        return None
    return re.compile('|'.join(f'(?:{part})' for part in parts), re.IGNORECASE)


def _matches_any(title: Any, signals: Any, suffix: str = '') -> bool:
    if not isinstance(title, str) or not isinstance(signals, (list, tuple)):
        return False
    pattern = _compile_signals(tuple(signals), suffix)
    return bool(pattern and pattern.search(title))


def find_padded_signals(filtering: dict[str, Any]) -> dict[str, list[str]]:
    """Signals with leading/trailing whitespace, keyed by config list name.

    Matching strips whitespace, so a padded entry (" I ", " L3") never meant
    what it looked like; level tokens belong in ``level_signals`` instead.
    """
    padded: dict[str, list[str]] = {}
    for key, values in filtering.items():
        if not str(key).endswith('_signals') or not isinstance(values, list):
            continue
        offenders = [v for v in values if isinstance(v, str) and v != v.strip()]
        if offenders:
            padded[key] = offenders
    return padded


def has_new_grad_signal(title: str, signals: list[str]) -> bool:
    """Check if the job title contains a new-grad signal as a whole token."""
    if not isinstance(title, str) or title.strip().lower() in {'nan', 'none'}:
        return False
    return _matches_any(title, signals)


def has_strong_new_grad_signal(title: str, signals: list[str] | tuple[str, ...] | None) -> bool:
    """Check for a strong new-grad phrase; ``None`` means the built-in defaults."""
    return _matches_any(title, DEFAULT_STRONG_NEW_GRAD_SIGNALS if signals is None else signals)


def has_excluded_level(title: str) -> bool:
    """True for level III+ titles ("Engineer III", "Engineer 3", "Level 4", "L5").

    Level II stays in scope. A title that also names level I/II ("Software
    Engineer II/III") is hiring at that level too and is kept.
    """
    if not isinstance(title, str):
        return False
    return bool(_SENIOR_LEVEL_RE.search(title)) and not _ENTRY_LEVEL_RE.search(title)


# Exclusion signals whose inflections must also exclude. Word-boundary matching
# means "intern" alone no longer covers "internship"/"interns".
_EXCLUSION_SUFFIXES: dict[str, str] = {'intern': r'(?:s|ships?)?'}
# A fractional FTE (".3FTE", "0.5 FTE") is a part-time role; "1.0 FTE" and "1.5 FTE" are not matched.
_FRACTIONAL_FTE_RE = re.compile(r'(?<![\d.])0?\.[1-9]\d*\s*fte(?![a-z0-9])', re.IGNORECASE)
# "Contract" as a standalone employment tag: in brackets ("(Contract)", "(Contractual)",
# "(Contract Position)"), or after a dash, comma or pipe at the end of the title or before a
# bracket ("- Contract (Hybrid)", ", Contractor"). Contracts as the job's subject
# ("Contract Specialist", "- Contract Administrator", "Contractor Compliance") never match.
_CONTRACT_TAG_RE = re.compile(
    r'[(\[]\s*contract(?:or|ual)?(?:\s+(?:position|role|basis))?\s*[)\]]'
    r'|[-,|/]\s*contract(?:or|ual)?(?:\s+(?:position|role|basis))?\s*(?:$|[(\[])',
    re.IGNORECASE,
)
# Entry-level titles that contain an exclusion word but are not senior roles.
# Removed from the title before exclusion signals are checked, so a real
# seniority marker elsewhere ("Senior Associate Product Manager") still excludes.
_EXCLUSION_EXCEPTIONS_RE = re.compile(
    r'\bassociate\s+(?:technical\s+)?(?:product|program|project)\s+managers?\b',
    re.IGNORECASE,
)


@lru_cache(maxsize=32)
def _compile_exclusion_pattern(signals: tuple[str, ...]) -> re.Pattern[str] | None:
    """Compile exclusion signals into one whole-word regex.

    Word boundaries are applied only on alphanumeric edges, so punctuation-led
    or -trailed signals ("sr.", "10+ years") keep working. Alphabetic signals
    also match a plural "s" ("managers", "leads"); see _EXCLUSION_SUFFIXES for
    longer inflections.
    """
    parts = []
    for raw in signals:
        if not isinstance(raw, str):
            continue
        core = raw.strip().lower()
        if not core:
            continue
        body = r'\s+'.join(re.escape(word) for word in core.split())
        if core[-1].isalpha():
            body += _EXCLUSION_SUFFIXES.get(core, r's?')
        left = r'(?<![a-z0-9])' if core[0].isalnum() else ''
        right = r'(?![a-z0-9])' if core[-1].isalnum() else ''
        parts.append(f"{left}{body}{right}")
    if not parts:
        return None
    return re.compile('|'.join(parts), re.IGNORECASE)


def is_title_excluded(title: str, exclusion_signals: list[str]) -> bool:
    """Return True when the title carries a seniority/intern exclusion signal."""
    if not isinstance(title, str) or not title:
        return False
    pattern = _compile_exclusion_pattern(tuple(exclusion_signals or ()))
    if pattern is None:
        return False
    return bool(pattern.search(_EXCLUSION_EXCEPTIONS_RE.sub(' ', title)))


def is_excluded_employment_type(title: str) -> bool:
    """True for a fractional-FTE (part-time) title or one tagged as a contract role (owner decision, 2026-10-15)."""
    if not isinstance(title, str) or not title:
        return False
    return bool(_FRACTIONAL_FTE_RE.search(title) or _CONTRACT_TAG_RE.search(title))


def has_track_signal(title: str, signals: list[str]) -> bool:
    """Check if the job title contains a track keyword (e.g. 'software', 'data').

    Whole words only, plus common inflections ("Engineering", "Developers"):
    'ai' matches "AI/ML" but not "Maintenance", 'ml' matches "ML-Ops" but not
    "HTML". The ambiguous 'network' track requires an engineering-focused title
    so business-side roles like provider network contracting do not pass.
    """
    if not isinstance(title, str) or not isinstance(signals, list):
        return False
    plain = [s for s in signals if not (isinstance(s, str) and s.strip().lower() == 'network')]
    if len(plain) != len(signals) and is_engineering_network_title(title):
        return True
    return _matches_any(title, plain, _TRACK_SUFFIX)


def is_internship_title(title: str, signals: list[str] | tuple[str, ...] | None) -> bool:
    """True for internship / co-op / student / summer-program titles; ``None`` means the defaults."""
    return is_title_excluded(title, list(DEFAULT_INTERNSHIP_SIGNALS if signals is None else signals))


@dataclass(frozen=True)
class Verdict:
    """Where one posting lands: curated (``kept``), near miss (``near_miss`` with ``reasons``), or out."""

    kept: bool
    reasons: tuple[str, ...]

    @property
    def near_miss(self) -> bool:
        return not self.kept and bool(self.reasons)


_OUT = Verdict(kept=False, reasons=())


# Hyphen, non-breaking hyphen, figure dash, en/em dash, horizontal bar, minus.
# Signals are written with an ASCII hyphen ("co-op", "part-time"), but Oracle
# HCM and Workday titles often carry these ("Co\u2011Op"), so titles are
# folded to "-" before any rule reads them.
_UNICODE_DASHES_RE = re.compile('[\u2010-\u2015\u2212]')


def _fold_dashes(title: Any) -> Any:
    return _UNICODE_DASHES_RE.sub('-', title) if isinstance(title, str) else title


def _filtering(config: dict[str, Any]) -> dict[str, Any]:
    return config.get('filtering', config.get('filters', {}))


def passes_title_rules(title: Any, filters: dict[str, Any]) -> bool:
    """The title-only hard rules of :func:`classify_job` (``filters`` = ``config['filtering']``).

    True when a posting with this title can be curated or a near miss, given a
    target-country location and a recent date. Adapters that pay per posting
    for those fields (Rippling's detail endpoint) use it to decide which
    postings are worth the request, so it must stay the single definition.
    """
    if not isinstance(title, str):
        return False
    title = _fold_dashes(title)
    exclusion_signals = filters.get('exclusion_signals', list(DEFAULT_EXCLUSION_SIGNALS))
    if is_title_excluded(title, exclusion_signals) or is_excluded_employment_type(title):
        return False
    internship = is_internship_title(title, filters.get('internship_signals'))
    new_grad_signals = list(filters['new_grad_signals']) + list(filters.get('level_signals', DEFAULT_LEVEL_SIGNALS))
    if not internship and not has_new_grad_signal(title, new_grad_signals):
        return False
    return (
        has_strong_new_grad_signal(title, filters.get('strong_new_grad_signals'))
        or has_track_signal(title, filters['track_signals'])
    )


def classify_job(job: dict[str, Any], config: dict[str, Any], *, now: datetime | None = None) -> Verdict:
    """Apply the hard rules, then record which soft rules a posting fails.

    Hard (fail = out): an exclusion word (senior, staff, manager, ...), no
    early-career signal (a new-grad phrase, a level token, or an internship
    word), or no role word (a strong phrase or a track word).
    Soft (fail = near miss, with a reason): internship/co-op, level III+,
    a location outside the target countries, posted between ``max_age_days``
    and ``near_miss_max_age_days`` ago. Older than that is out.
    """
    filters = _filtering(config)
    title = _fold_dashes(job.get('title', ''))
    if not passes_title_rules(title, filters):
        return _OUT
    internship = is_internship_title(title, filters.get('internship_signals'))

    posted = job.get('posted_at', '')
    max_age = filters['max_age_days']
    near_max_age = filters.get('near_miss_max_age_days', DEFAULT_NEAR_MISS_MAX_AGE_DAYS)
    recent = is_recent_job(posted, max_age, now=now)
    if not recent and not is_recent_job(posted, max(near_max_age, max_age), now=now):
        return _OUT

    reasons: list[str] = []
    if internship:
        reasons.append(REASON_INTERN)
    if has_excluded_level(title):
        reasons.append(REASON_LEVEL)
    if not is_valid_location(job.get('location', ''), worldwide=filters.get('worldwide') is True):
        reasons.append(REASON_LOCATION)
    if not recent:
        reasons.append(REASON_AGE)
    return Verdict(kept=not reasons, reasons=tuple(reasons))


def partition_jobs(
    jobs: list[dict[str, Any]], config: dict[str, Any], *, now: datetime | None = None,
) -> tuple[list[dict[str, Any]], list[dict[str, Any]]]:
    """Split into (curated, near_misses). Inputs are never mutated.

    Near misses carry ``job['near_miss'] = {'reasons': [...]}`` on a copy and
    are capped at ``filtering.max_near_misses`` newest first, so the extra
    payload stays bounded.
    """
    curated: list[dict[str, Any]] = []
    near: list[dict[str, Any]] = []
    for job in jobs:
        verdict = classify_job(job, config, now=now)
        if verdict.kept:
            curated.append(job)
        elif verdict.near_miss:
            near.append({**job, 'near_miss': {'reasons': list(verdict.reasons)}})
    limit = _filtering(config).get('max_near_misses', DEFAULT_MAX_NEAR_MISSES)
    near = sorted(near, key=extract_sort_date, reverse=True)[:max(0, int(limit))]
    return curated, near


def filter_jobs(jobs: list[dict[str, Any]], config: dict[str, Any]) -> list[dict[str, Any]]:
    """Return the curated jobs: the ones that pass every rule (input list is not modified)."""
    return partition_jobs(jobs, config)[0]
