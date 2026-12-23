"""Worldwide collection and the optional regional location gate.

Worldwide mode accepts every location. Regional mode targets the United
States, Canada, India, the United Kingdom and Australia.

A location string is split into segments ("A; B", "A | B", "A or B"); the
job passes when any segment passes. Each segment is decided in this order:

1. an explicit target country ("United States", "US", "Canada", "India",
   "North America", ...) -> pass;
2. a foreign country -> fail. APAC and EMEA need a specific target place
   within the region, such as Sydney or London;
3. only work-mode words ("Remote", "Hybrid", "Remote, Global") or a bare
   location count (Workday's "6 Locations") -> pass: an unqualified remote
   role is open to target-country candidates, and a count names no country;
4. a known city or region in a target country -> pass;
5. a known foreign city ("Berlin", "Bogota") -> fail, which keeps ISO country
   codes in "Berlin, DE" / "Bogota, CO" from reading as Delaware / Colorado;
6. a 2-letter state code as a trailing comma token (", CA" / ", CA, US") or a
   leading "AZ - Scottsdale" token -> pass.

An empty or missing location is *unknown*, not foreign, and passes: sources
that omit locations are overwhelmingly US boards, and dropping them silently
would hide real jobs. (Fetchers that default a missing location to "Remote"
reach the same outcome through rule 3.)
"""

from __future__ import annotations

import re
from collections.abc import Sequence
from typing import Any

TARGET_COUNTRIES = {
    "US": "United States", "CA": "Canada", "IN": "India", "GB": "United Kingdom", "AU": "Australia",
}

USA_STATE_NAMES: tuple[str, ...] = (
    'alabama', 'alaska', 'arizona', 'arkansas', 'california', 'colorado',
    'connecticut', 'delaware', 'florida', 'georgia', 'hawaii', 'idaho',
    'illinois', 'indiana', 'iowa', 'kansas', 'kentucky', 'louisiana', 'maine',
    'maryland', 'massachusetts', 'michigan', 'minnesota', 'mississippi',
    'missouri', 'montana', 'nebraska', 'nevada', 'new hampshire', 'new jersey',
    'new mexico', 'new york', 'north carolina', 'north dakota', 'ohio',
    'oklahoma', 'oregon', 'pennsylvania', 'rhode island', 'south carolina',
    'south dakota', 'tennessee', 'texas', 'utah', 'vermont', 'virginia',
    'washington', 'west virginia', 'wisconsin', 'wyoming',
    'district of columbia', 'puerto rico',
)

USA_STATE_CODES: tuple[str, ...] = (
    'al', 'ak', 'az', 'ar', 'ca', 'co', 'ct', 'de', 'fl', 'ga', 'hi', 'id',
    'il', 'in', 'ia', 'ks', 'ky', 'la', 'me', 'md', 'ma', 'mi', 'mn', 'ms',
    'mo', 'mt', 'ne', 'nv', 'nh', 'nj', 'nm', 'ny', 'nc', 'nd', 'oh', 'ok',
    'or', 'pa', 'ri', 'sc', 'sd', 'tn', 'tx', 'ut', 'vt', 'va', 'wa', 'wv',
    'wi', 'wy', 'dc', 'pr',
)

USA_CITY_TERMS: tuple[str, ...] = (
    'new york', 'los angeles', 'chicago', 'houston', 'phoenix', 'philadelphia',
    'san antonio', 'san diego', 'dallas', 'san jose', 'austin', 'jacksonville',
    'fort worth', 'columbus', 'charlotte', 'san francisco', 'indianapolis',
    'seattle', 'denver', 'boston', 'atlanta', 'miami', 'portland', 'las vegas',
    'detroit', 'nashville', 'baltimore', 'milwaukee', 'raleigh', 'tampa',
    'mountain view', 'palo alto', 'menlo park', 'redwood city', 'cupertino',
    'santa clara', 'sunnyvale', 'bellevue', 'redmond', 'kirkland', 'irvine',
    'nyc', 'bay area', 'pittsburgh', 'sacramento', 'minneapolis', 'cincinnati', 'oakland', 'silicon valley',
    'akron general medical center', 'cleveland clinic administrative campus',
    'cleveland clinic main campus', 'pickle research campus',
)

CANADA_INDICATOR_TERMS: tuple[str, ...] = (
    'ontario', 'quebec', 'british columbia', 'alberta', 'manitoba',
    'saskatchewan', 'nova scotia', 'new brunswick', 'newfoundland', 'prince edward island',
    'toronto', 'vancouver', 'montreal', 'montréal', 'ottawa', 'calgary', 'edmonton',
    'winnipeg', 'quebec city', 'hamilton', 'kitchener', 'waterloo', 'victoria',
    'london, ontario', 'london, on', 'london on',
)

INDIA_INDICATOR_TERMS: tuple[str, ...] = (
    'bangalore', 'bengaluru', 'hyderabad', 'mumbai', 'delhi', 'pune',
    'chennai', 'kolkata', 'gurgaon', 'gurugram', 'noida', 'ahmedabad', 'jaipur',
    'kochi', 'thiruvananthapuram', 'coimbatore', 'indore', 'nagpur', 'lucknow',
    'chandigarh', 'bhubaneswar', 'visakhapatnam', 'mysore', 'mangalore',
    'trivandrum', 'vadodara', 'gandhinagar', 'mohali', 'thane', 'bhopal', 'mysuru', 'nashik',
    'ghaziabad', 'faridabad', 'secunderabad', 'surat', 'puducherry', 'pondicherry', 'vizag',
    'karnataka', 'maharashtra', 'telangana', 'tamil nadu', 'kerala', 'andhra pradesh',
    'gujarat', 'rajasthan', 'west bengal', 'uttar pradesh', 'madhya pradesh',
    'haryana', 'punjab', 'bihar', 'odisha', 'jharkhand', 'uttarakhand',
    'guwahati', 'madurai', 'assam', 'goa', 'orissa', 'arunachal pradesh', 'chhattisgarh',
    'himachal pradesh', 'manipur', 'meghalaya', 'mizoram', 'nagaland', 'sikkim', 'tripura',
    'andaman and nicobar islands', 'dadra and nagar haveli', 'daman and diu',
    'jammu and kashmir', 'ladakh', 'lakshadweep',
)

UK_INDICATOR_TERMS = (
    'london', 'manchester', 'edinburgh', 'glasgow', 'belfast', 'leeds', 'bristol', 'cardiff',
    'nottingham', 'milton keynes', 'leicester', 'sheffield', 'newcastle upon tyne', 'bournemouth',
    'southampton', 'basildon', 'stevenage', 'luton', 'poole',
    'glenrothes, fife', 'harlow, essex', 'malvern, worcestershire',
)
AU_INDICATOR_TERMS = (
    'sydney', 'melbourne', 'brisbane', 'adelaide', 'perth', 'canberra', 'gold coast', 'darwin',
    'cairns', 'wollongong', 'geelong', 'townsville', 'ballarat', 'toowoomba', 'sunshine coast', 'hobart',
    'queensland', 'tasmania', 'australian capital territory', 'northern territory', 'nsw', 'qld', 'vic', 'tas', 'au',
)

# Rule 1. "america" alone is guarded against Latin/South/Central America.
TARGET_COUNTRY_PATTERN = re.compile(
    r'(?<![\w.])(?:'
    r'united\s+states(?:\s+of\s+america)?|united\s+sates|u\.s\.a?\.?|usa|us|'
    r'north\s+america|americas|amer|'
    r'(?<!latin\s)(?<!south\s)(?<!central\s)america|'
    r'canada|india|united\s+kingdom|great\s+britain|northern\s+ireland|'
    r'england|scotland|wales|u\.k\.?|uk|gb|gbr|australia|aus'
    r')(?!\w)',
    re.IGNORECASE,
)

# Rule 2. Countries/regions outside the target set. Names that are also
# common US place names (Peru IN, Panama City FL, Lebanon PA, ...) are left
# out on purpose; "new mexico" / "new england" are guarded by lookbehind.
FOREIGN_COUNTRY_TERMS: tuple[str, ...] = (
    'germany', 'deutschland', 'ireland', 'france', 'spain', 'portugal',
    'italy', 'netherlands', 'belgium', 'luxembourg', 'switzerland', 'austria',
    'poland', 'czechia', 'czech republic', 'slovakia', 'romania', 'hungary',
    'bulgaria', 'serbia', 'croatia', 'greece', 'sweden', 'norway', 'denmark',
    'finland', 'estonia', 'latvia', 'lithuania', 'ukraine', 'turkey', 'türkiye',
    'israel', 'uae', 'united arab emirates', 'saudi arabia', 'egypt', 'nigeria',
    'kenya', 'south africa', 'ghana', 'morocco', 'brazil', 'argentina', 'chile',
    'colombia', 'mexico', 'costa rica', 'uruguay', 'latin america', 'latam',
    'south america', 'central america',
    'singapore', 'japan', 'china', 'hong kong', 'taiwan', 'south korea', 'korea',
    'vietnam', 'thailand', 'malaysia', 'indonesia', 'philippines', 'pakistan',
    'bangladesh', 'sri lanka', 'new zealand',
)

# Rule 5. Only cities whose "City, XX" form collides with a US state code and
# that have no commonly-listed US namesake (so no Dublin, Paris, Melbourne,
# Vienna, London).
FOREIGN_CITY_TERMS: tuple[str, ...] = (
    'berlin', 'munich', 'münchen', 'hamburg', 'frankfurt', 'bogota', 'bogotá',
    'medellin', 'medellín', 'lagos', 'warsaw', 'krakow', 'kraków', 'wroclaw',
    'madrid', 'barcelona', 'lisbon', 'amsterdam', 'zurich', 'zürich', 'geneva',
    'stockholm', 'copenhagen', 'oslo', 'helsinki', 'prague', 'bucharest',
    'budapest', 'tel aviv', 'dubai', 'cairo', 'nairobi', 'sao paulo', 'são paulo',
    'buenos aires', 'mexico city', 'guadalajara', 'tokyo', 'seoul', 'beijing',
    'shanghai', 'shenzhen', 'taipei', 'manila', 'jakarta', 'bangkok',
    'kuala lumpur',
)

# Rule 3. A segment made only of these words carries no country at all.
WORK_MODE_WORDS = frozenset({
    'remote', 'remotely', 'hybrid', 'onsite', 'on', 'site', 'in', 'office',
    'friendly', 'first', 'only', 'fully', '100', 'global', 'globally',
    'worldwide', 'anywhere', 'all', 'locations', 'location', 'select',
    'multiple', 'work', 'from', 'home', 'wfh', 'the', 'within', 'travel',
    'required', 'preferred', 'distributed', 'virtual', 'or', 'and', 'flexible',
})


def _term_pattern(terms: tuple[str, ...], guards: str = '') -> re.Pattern[str]:
    """Whole-word alternation of ``terms`` (longest first)."""
    alternation = '|'.join(re.escape(t) for t in sorted(terms, key=len, reverse=True))
    return re.compile(rf'(?<![\w.]){guards}(?:{alternation})(?!\w)', re.IGNORECASE)


FOREIGN_COUNTRY_PATTERN = _term_pattern(FOREIGN_COUNTRY_TERMS, guards=r'(?<!new\s)')
FOREIGN_CITY_PATTERN = _term_pattern(FOREIGN_CITY_TERMS)
TARGET_NAME_PATTERN = _term_pattern(
    USA_STATE_NAMES + USA_CITY_TERMS + CANADA_INDICATOR_TERMS + INDIA_INDICATOR_TERMS
    + UK_INDICATOR_TERMS + AU_INDICATOR_TERMS
)
APAC_PATTERN = _term_pattern(('apac', 'asia'))
EMEA_PATTERN = _term_pattern(('emea', 'europe'))
APAC_PLACES = _term_pattern(INDIA_INDICATOR_TERMS + AU_INDICATOR_TERMS)
EMEA_PLACES = _term_pattern(UK_INDICATOR_TERMS)

_CODES = '|'.join(USA_STATE_CODES)
_PROVINCES = 'ab|bc|mb|nb|nl|ns|nt|nu|on|pe|qc|sk|yt'
# Require structured codes so ordinary words like "in" and "act" cannot match.
REGION_CODE_PATTERN = re.compile(
    rf'(?:^|,)\s*(?:{_CODES})\s*(?=$|,|\(|\d|-\s)|^(?:{_CODES})(?:\d{{2}})?\s+-\s|'
    rf'\b(?:{_CODES})[ ,]+[0-9]{{5}}\b|^remote\s*-\s*(?:{_CODES})$|'
    rf'^ca[.-](?:{_PROVINCES})[.-]|,\s*(?:{_PROVINCES}),\s*can$|'
    r'^ind[.-]|^in\.|[ ,]act\s+[0-9]{4}$|, [a-z]{3} [a-z]{1,2}[0-9][a-z0-9]? [0-9][a-z]{2}$',
    re.IGNORECASE,
)
_CITY_STATE = re.compile(r"^(?:SSC )?[A-Z][a-z'.-]+(?: [A-Z][a-z'.-]+)* ([A-Z]{2})$")

_SEGMENT_SPLIT_RE = re.compile(r'\s*(?:;|\||•|·|/|\n|(?<!,)\s+or\s+)\s*', re.IGNORECASE)
_WORD_RE = re.compile(r'[^\W_]+')
# Workday's locationsText for a posting listed in several places ("2 Locations").
LOCATION_COUNT_RE = re.compile(r'\d+\s+locations?', re.IGNORECASE)
_LOCATION_COUNT_RE = LOCATION_COUNT_RE


def _is_work_mode_only(segment: str) -> bool:
    if _LOCATION_COUNT_RE.fullmatch(segment.strip()):
        return True
    words = _WORD_RE.findall(segment)
    return bool(words) and all(word in WORK_MODE_WORDS for word in words)


def _segment_is_valid(original: str) -> bool:
    """Decide one location segment (see module docstring for the rule order)."""
    segment = original.lower().replace('_', ' ')
    if TARGET_COUNTRY_PATTERN.search(segment):
        return True
    if FOREIGN_COUNTRY_PATTERN.search(segment):
        return False
    if APAC_PATTERN.search(segment):
        return bool(APAC_PLACES.search(segment))
    if EMEA_PATTERN.search(segment):
        return bool(EMEA_PLACES.search(segment))
    if _is_work_mode_only(segment):
        return True
    if TARGET_NAME_PATTERN.search(segment):
        return True
    if FOREIGN_CITY_PATTERN.search(segment):
        return False
    city_state = _CITY_STATE.fullmatch(original)
    return bool(REGION_CODE_PATTERN.search(segment) or (city_state and city_state[1].lower() in USA_STATE_CODES))


def is_valid_location(location: Any, *, worldwide: bool = False) -> bool:
    """Accept all locations in worldwide mode, otherwise use the regional rules above."""
    if worldwide or not isinstance(location, str):
        return True
    segments = [seg for seg in _SEGMENT_SPLIT_RE.split(location.strip()) if seg.strip()]
    if not segments:
        return True
    return any(_segment_is_valid(seg.strip()) for seg in segments)


def country_queries(
    countries: Sequence[str], max_jobs: int, *, worldwide: bool
) -> list[tuple[str | None, int]]:
    """Page the global board first, then supplement it with configured country searches."""
    queries: list[tuple[str | None, int]] = [(None, max_jobs)] if worldwide or not countries else []
    return [*queries, *((country, max_jobs) for country in countries)]
