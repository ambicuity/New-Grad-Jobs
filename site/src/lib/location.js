// Best-effort parsing of free-text scraped job locations ("Toronto, ON, CA",
// "Remote - US", "United States-California-Sunnyvale", "SF, CA | NYC, NY")
// into structured pieces: schema.org JobPosting fields for the SEO pages and
// the metro / country facets on the board. Anything we can't place
// confidently is left out rather than guessed.

// Rust embeds this same vocabulary. Keep English names independent of the
// browser's Intl version. Each ISO 3166-1 row holds a code, label and aliases.
import geo from '../data/geo.json' with { type: 'json' };

const { countries: COUNTRIES, states: US_STATES, provinces: CA_PROVINCES,
  cities: CITY_COUNTRIES, india: INDIA_CITIES, indiaRegions: INDIA_REGIONS } = geo;

export const COUNTRY_NAME = Object.freeze(Object.fromEntries(COUNTRIES.map(([code, name]) => [code, name])));

// Longest alias first so "united states of america" wins over "united states".
const COUNTRY_ALIASES = COUNTRIES
  .flatMap(([code, , ...aliases]) => aliases.map((alias) => ({ code, alias })))
  .sort((a, b) => b.alias.length - a.alias.length);

const US_STATE_NAMES = new Set(Object.values(US_STATES));
const CA_PROVINCE_NAMES = new Set(Object.values(CA_PROVINCES));
const REGION_CODE_BY_NAME = new Map([
  ...Object.entries(US_STATES).map(([code, name]) => [name, code]),
  ...Object.entries(CA_PROVINCES).map(([code, name]) => [name, code]),
]);

/** Two-letter US state / Canadian province code for a code or full name, else null. */
export function regionCode(region) {
  if (typeof region !== 'string' || !region.trim()) return null;
  const upper = region.trim().toUpperCase();
  if (upper.length === 2 && (US_STATES[upper] || CA_PROVINCES[upper])) return upper;
  return REGION_CODE_BY_NAME.get(region.trim().toLowerCase()) || null;
}
const WORK_MODE_WORDS = /\b(remote|hybrid|on-?site|in[- ]office|flexible|friendly|hq|preferred|select locations|amer|apac|emea|latam)\b/gi;
// Discard only a complete placeholder, preserving any explicit state or country.
const NON_LOCALITY = /^(?:international|(?:scotland )?(?:wide|offsite)|all|other|unspecified|nationwide|statewide|travel required|virtual|field[ -]based|work(?:ing)? (?:at|from) home|teleworker(?: US)?)$/i;

const escapeRe = (s) => s.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
// One compiled expression for the corpus. Short codes are matched separately
// because uppercase matters and many are also state or province abbreviations.
const aliasCodes = new Map(COUNTRY_ALIASES.map(({ alias, code }) => [alias, code]));
const countryPattern = new RegExp(
  `(?<![a-z])(?:${COUNTRY_ALIASES.filter(({ alias }) => alias.length > 3 || alias.includes('.'))
    .map(({ alias }) => escapeRe(alias)).join('|')})(?![a-z])`, 'gi',
);
const cityCodes = new Map(Object.entries(CITY_COUNTRIES).flatMap(([code, cities]) => cities.map((city) => [city, code])));

// Indian states and union territories, and the cities employers name most. A
// segment naming one is in India, and an "IN" beside it is India, not Indiana,
// unless the segment names another country ("Hyderabad, Pakistan") or, with
// no explicit IN / India, a US state or Canadian province ("Delhi, NY").
// Punjab is left out: Pakistan has one too.
const placePattern = (names) => new RegExp(`(^|[^a-z])(${names.map(escapeRe).join('|')})($|[^a-z])`, 'i');
const INDIA_PLACE_RE = placePattern([...INDIA_CITIES, ...INDIA_REGIONS]);
const INDIA_CITY_RE = placePattern(INDIA_CITIES);
const indiaAliases = new Map(Object.entries(geo.indiaAliases));
const oldMetroNames = new Map([...indiaAliases].map(([old, city]) => [city + ', India', old + ', india']));

export const isRemoteText = (text) => /\bremote\b/i.test(text || '') && !/\bremote[- ]friendly\b/i.test(text || '');

/** Split a multi-location string into individual segments. */
export function splitLocations(location) {
  return String(location || '')
    .split(/\s*(?:;|\||•|·|\/|(?<!,)\s+or\s+)\s*/i)
    .map((s) => s.trim())
    .filter(Boolean);
}

function isUsState(token) {
  return Object.hasOwn(US_STATES, token) || US_STATE_NAMES.has(token.toLowerCase());
}

function countryFromAliases(segment, tokens) {
  // A standalone ISO token (including 'Remote - CA') denotes a country.
  // With a locality, prefer a state/province unless the city resolves it.
  if (tokens.length === 1 && Object.hasOwn(COUNTRY_NAME, tokens[0])) return tokens[0];
  if (/^(?:USA|United States)\s*[-,]/i.test(segment)) return 'US';
  // A city and region can name other countries (North Wales, PA, United States).
  const first = tokens[0]?.toLowerCase();
  const last = tokens.at(-1);
  if (tokens.length === 2 && /^[A-Z]{2}$/.test(last)) {
    const country = geo.cityRegions[first]?.[last];
    if (country) return country;
  }
  if (tokens.length > 1) {
    const suffix = aliasCodes.get(last.toLowerCase());
    if (suffix === 'US' && tokens.some(isUsState)) return 'US';
    if (suffix && cityCodes.get(first) === suffix) return suffix;
  }
  // Avoid common US place names that contain a country name.
  const text = segment.replace(/\b(new mexico|new jersey|jersey city|new england|new britain|beth israel)\b/gi, ' ');
  for (const match of text.match(countryPattern) || []) {
    const alias = match.toLowerCase();
    if (alias === 'georgia' && tokens.length > 1 && cityCodes.get(tokens[0].toLowerCase()) !== 'GE') continue;
    return aliasCodes.get(alias);
  }
  const short = segment.match(/\b(?:USA|US|UK|UAE)\b/);
  if (short) return aliasCodes.get(short[0].toLowerCase());
  if (!last) return null;
  // Workday tenants put ISO codes on either side of a city. IND is
  // only a prefix here because it is also the Indianapolis airport code.
  if (tokens[0] === 'IND' && tokens.length > 1) return 'IN';
  for (const code of [tokens[0], last]) {
    if (code === 'GB' || code === 'GBR') return 'GB';
    if (code === 'AU' || code === 'AUS') return 'AU';
  }
  // State codes take precedence unless the surrounding place resolves the ambiguity.
  if (!Object.hasOwn(COUNTRY_NAME, last)) return null;
  if (cityCodes.get(first) === last) return last;
  return US_STATES[last] || CA_PROVINCES[last] ? null : last;
}

// Only split unpunctuated city/state pairs when the employer names the US.
// Test the longest suffix first so West Virginia wins over Virginia.
function usOfficeTokens(segment) {
  const street = segment.match(/^United States > ([^:>,]+?)\s*:/);
  if (street) return tokensOf(street[1] + ', US');
  const place = segment.match(/^United States of America ([A-Za-z.' -]+)$/)
    || segment.match(/^([A-Za-z.' -]+) United States(?: of America)?(?:, United States(?: of America)?)?$/);
  if (!place) return null;
  const cityState = place[1];
  for (const { index } of cityState.matchAll(/ /g)) {
    const state = cityState.slice(index + 1);
    if (isUsState(state)) return tokensOf(regionCode(state) + ', ' + cityState.slice(0, index) + ', US');
  }
  return null;
}

// Normalize only recognizable address formats. Keep the raw text for
// explicit country names and the employer's original display string.
function addressTokens(segment) {
  if (segment.includes('United States')) {
    const us = usOfficeTokens(segment);
    if (us) return us;
  }
  // Some feeds encode a worksite as country, state, city, then a street
  // or building number. Require a valid region before interpreting a code.
  const site = segment.match(/^(USA?|CA)[. -]([A-Z]{2})[. -](.+)$/);
  if (site && (site[1] === 'CA' ? CA_PROVINCES : US_STATES)[site[2]]) {
    const city = site[3].split(/\.\S|\s+-\s+|\s+\d|-[A-Z]*\d|~/)[0];
    // Resolve the explicit region before city names like Ontario, CA.
    return tokensOf(site[2] + ', ' + city + ', ' + site[1]);
  }
  const office = segment.match(/^(GB|IND?|AU)\.([^.]+)/);
  if (office) return tokensOf(office[2] + ', ' + (office[1].startsWith('IN') ? 'India' : office[1]));
  const uk = segment.match(/^GBR? (?:[A-Z]{3} )?([A-Z][a-z].*)$/)
    || segment.match(/^([^,]+), [A-Z]{3} [A-Z]{1,2}\d[A-Z\d]? \d[A-Z]{2}$/);
  if (uk) return tokensOf(uk[1] + ', GB');
  // CA and IN can also be countries, so require a known US city for a bare prefix.
  const stateCity = segment.match(/^([A-Z]{2})-([A-Z][a-z].*)$/);
  if (stateCity && US_STATES[stateCity[1]] && cityCodes.get(stateCity[2].toLowerCase()) === 'US') {
    return tokensOf(stateCity[1] + ', ' + stateCity[2]);
  }
  const branch = segment.match(/^([A-Z]{2})\d{2} - (.+)$/);
  if (branch && US_STATES[branch[1]]) return tokensOf(branch[2] + ', ' + branch[1]);
  // A store number or branch name after the state is not part of the code.
  const store = segment.match(/^(.+?),\s*([A-Z]{2}) (?:\([^)]+\)(?: \d{4}| - .+)?|\d{4})$/)
    || segment.match(/^(?:SSC )?([A-Z][a-z'.-]+(?: [A-Z][a-z'.-]+)*) ([A-Z]{2})$/);
  if (store && US_STATES[store[2]]) return tokensOf(store[1] + ', ' + store[2]);
  const zip = segment.match(/^(.+?)(?:,\s*|\s+)([A-Z]{2})[ ,]+[0-9]{5}\b/);
  if (zip && US_STATES[zip[2]]) return tokensOf(zip[1] + ', ' + zip[2]);
  const au = segment.match(/^(.+?)(?:,\s*|\s+)(NSW|QLD|VIC|TAS|ACT)(?: [0-9]{4})?$/);
  if (au) return tokensOf(au[1] + ', AU');
  const city = segment.match(/^([^,]+?) (?:Campus|Office|CBD(?: Area)?|United Kingdom|\d+ .+)$/i);
  if (city && cityCodes.has(city[1].toLowerCase())) return [city[1]];
  if (segment.startsWith('IN-') && INDIA_PLACE_RE.test(segment)) return tokensOf('IND, ' + segment.slice(3));
  return tokensOf(segment.replace(/\s*\(\d+\)$/, '')
    .replace(/^(?:OC-)?(AUS?|GBR?|UK|IND)-([A-Za-z])/, '$1, $2')
    .replace(/\s+\((GBR?|AUS?)\)(?: - .+)?$/, ', $1'));
}

function tokensOf(segment) {
  // Plain comma-delimited addresses need no expansion, trimming or mode removal.
  if (/^[a-z.']+(?:,? [a-z.']+)*$/i.test(segment) && segment.search(WORK_MODE_WORDS) < 0) {
    return segment.split(', ');
  }
  return segment
    .replace(/\s+\(([A-Z]{2})\)/g, ', $1')
    .replace(/\([^)]*\)/g, (m) => ` ${m.slice(1, -1)} `)
    .split(/\s*,\s*|\s+-\s+|(?<=[a-z]{2})(?<!-on|-upon|-by|-in|-of)-(?=[A-Z])|:\s*/)
    .map((t) => t.replace(WORK_MODE_WORDS, ' ').replace(/^[-–]+|[-–]+$/g, ' ').replace(/\s+/g, ' ').trim())
    .filter(Boolean);
}

// Resolve ambiguous places only when country and country-code checks did not.
function isIndianAddress(segment, tokens) {
  // "KA, IN" names India. "Indianapolis, IN" names Indiana.
  if (tokens.includes('IN')) {
    const codes = tokens.filter(t => /^[A-Z]{2}$/.test(t));
    if (codes.at(-1) === 'IN' && codes.slice(0, -1).some(c => !US_STATES[c] && !CA_PROVINCES[c])) return true;
  }
  if (!INDIA_PLACE_RE.test(segment)) return false;
  if (/(^|[^A-Za-z])IN($|[^A-Za-z])/.test(segment)) return true;
  // "Delhi, NY" belongs to the stated region.
  return !tokens.some((t) => {
    const low = t.toLowerCase();
    return (t !== 'IN' && (US_STATES[t] || CA_PROVINCES[t]) && /^[A-Z]{2}$/.test(t))
      || (low !== 'indiana' && (US_STATE_NAMES.has(low) || CA_PROVINCE_NAMES.has(low)));
  });
}

/**
 * Parse one location segment.
 * @returns {{locality?: string, region?: string, country?: string, remote: boolean}}
 */
export function parseSegment(segment) {
  const remote = isRemoteText(segment);
  const key = segment.trim().toLowerCase();
  // Use exact workplace names only. A campus name alone does not identify a metro.
  if (Object.hasOwn(geo.knownSites, key)) return { remote, ...geo.knownSites[key] };
  const exactCountry = aliasCodes.get(key);
  if (exactCountry) return { remote, country: exactCountry };
  const tokens = addressTokens(segment);
  let country = countryFromAliases(segment, tokens);
  let region;
  let locality;
  if (!country && isIndianAddress(segment, tokens)) country = 'IN';
  for (const tok of tokens) {
    const lower = tok.toLowerCase();
    const upper = tok.toUpperCase();
    if (country && (aliasCodes.get(lower) === country || tok === country)) continue;
    if (country === 'AU' && /^(NSW|QLD|VIC|TAS|ACT|Victoria)$/i.test(tok)) continue;
    // Once a foreign country is explicit, abbreviations such as TN or WA are not US states.
    if (country && country !== 'US' && country !== 'CA' && /^[A-Z]{2}$/.test(tok)) continue;
    if (!region && tok.length === 2 && tok === upper && (US_STATES[upper] || CA_PROVINCES[upper])) {
      // "CA" is California unless a Canadian province was already seen.
      region = upper;
      continue;
    }
    // Ontario and New Brunswick are also US cities. Keep the stated US region.
    const usCity = country === 'US' && CA_PROVINCE_NAMES.has(lower) && tokens.some(isUsState);
    if (!region && !usCity && (US_STATE_NAMES.has(lower) || CA_PROVINCE_NAMES.has(lower))) {
      region = tok;
      continue;
    }
    // An employer may identify only a campus or a facility. It is not a city.
    if (/\b(campus|hospital|clinic|medical cent(?:er|re)|university|beth israel|office)\b/i.test(tok)) continue;
    if (!locality && /\p{L}/u.test(tok) && tok.length > 1) locality = tok;
  }
  // Region → country when no explicit country was named.
  if (region) {
    const upper = region.toUpperCase();
    const lower = region.toLowerCase();
    const isProvince = CA_PROVINCES[upper] || CA_PROVINCE_NAMES.has(lower);
    const isState = US_STATES[upper] || US_STATE_NAMES.has(lower);
    if (!country) country = isState && !(isProvince && !US_STATES[upper]) ? 'US' : isProvince ? 'CA' : null;
    // "Toronto, ON, CA": trailing "CA" after a province is Canada, not California.
    if (country === 'US' && isProvince && !isState) country = 'CA';
  }
  // "New York, NY": the city shares its name with the state, so the first token
  // was read as the region and the code as the locality. Put them back.
  if (locality && region && locality.length === 2 && locality === locality.toUpperCase()
    && (US_STATES[locality] || CA_PROVINCES[locality]) && region.length > 2) {
    [locality, region] = [region, locality];
  }
  if (!country && tokens.length) country = cityCodes.get(tokens[0].toLowerCase());
  // Offices often include a state, client or building name around the city.
  if (country === 'IN') {
    const city = INDIA_CITY_RE.exec(segment)?.[2];
    if (city) locality = city;
    else if (tokens[0] === 'IND' || INDIA_REGIONS.includes(locality?.toLowerCase())) locality = undefined;
  }
  if (country === 'GB' && locality) {
    locality = locality.replace(/^(?:UK|United Kingdom)[ -]+|\s+United Kingdom$/gi, '');
  }
  if (country === 'AU' && locality) {
    locality = locality.replace(/\s+(?:NSW|QLD|VIC|TAS|ACT|Victoria|New South Wales|Queensland|Tasmania|Western Australia|South Australia|Australian Capital Territory|Northern Territory)(?: Australia)?$/i, '');
  }
  if (locality && NON_LOCALITY.test(locality)) locality = undefined;
  if (country === 'SG' && locality === 'SGP') locality = 'Singapore';
  const out = { remote };
  if (locality) out.locality = locality;
  if (region) out.region = region;
  if (country) out.country = country;
  return out;
}

/**
 * Structured view of a job's location string.
 * @returns {{remote: boolean, places: {locality?: string, region?: string, country?: string}[], remoteCountries: string[]}}
 */
export function parseLocation(location, { officeCache } = {}) {
  const segments = [];
  for (const part of splitLocations(location)) {
    let office = officeCache?.get(part);
    if (!office) {
      office = parseSegment(part);
      officeCache?.set(part, office);
    }
    // Workday often lists several US branches with only the first country.
    // Apply context after lookup so a shared city keeps its standalone meaning.
    if (segments[0]?.country === 'US' && /^(manchester|southampton)$/i.test(part)) {
      office = { ...office, country: undefined };
    }
    segments.push(office);
  }
  const places = segments
    .filter((s) => !s.remote && (s.locality || s.country))
    .map(({ locality, region, country }) => ({ locality, region, country }));
  const remoteSegs = segments.filter((s) => s.remote);
  const remoteCountries = [...new Set(remoteSegs.map((s) => s.country).filter(Boolean))];
  return { remote: remoteSegs.length > 0, places, remoteCountries };
}

/** Countries the board covers, as facet values (ISO codes) with labels. */
export const COUNTRY_FACET = Object.freeze(COUNTRIES
  .map(([code, name]) => [code, name.toLowerCase()])
  .sort((a, b) => a[1].localeCompare(b[1], 'en')));
export const COUNTRY_CODES = Object.freeze(COUNTRY_FACET.map(([code]) => code));

/** Normalize country searches and share links to the board's two-letter codes. */
export function countryQueryCode(value) {
  const term = value.trim().toLowerCase();
  const code = term.toUpperCase();
  if (Object.hasOwn(COUNTRY_NAME, code)) return code;
  // IND is unambiguous in a country picker, but can name an airport in a job address.
  return term === 'ind' ? 'IN' : aliasCodes.get(term);
}

function cityLabel(value, country) {
  if (!value || /\d|~|^(?:global|worldwide|multiple locations|locations?|anywhere|various)$/i.test(value)) return null;
  if (/^[A-Z]{2}$/.test(value)) return null;
  if (country === 'IN' && indiaAliases.has(value.toLowerCase())) return indiaAliases.get(value.toLowerCase());
  if (value === value.toUpperCase() || value === value.toLowerCase()) {
    return value.toLowerCase().replace(/(^|[\s-])\p{L}/gu, (letter) => letter.toUpperCase());
  }
  return value;
}

/** Preserve old shared filters when employers use multiple names for a city. */
export function canonicalMetro(label) {
  if (!/, (?:India|United Kingdom|Australia)$/.test(label)) return label;
  const metro = metroOf(label);
  return metro && label.endsWith(', ' + metro.code) ? metro.label : label;
}

export function matchesMetro(label, term) {
  return label.toLowerCase().includes(term) || !!oldMetroNames.get(label)?.includes(term);
}

/** Resolve every non-remote city once. Retain regional US/Canada labels for shared links. */
export function locationFacets(location, options) {
  const { places, remoteCountries } = parseLocation(location, options);
  const countries = [...new Set([...places.map((p) => p.country), ...remoteCountries].filter(Boolean))];
  const metros = [];
  const seen = new Set();
  for (const place of places) {
    const { country, region } = place;
    const locality = cityLabel(place.locality, country);
    if (!country || !locality) continue;
    const regionLabel = country === 'US' || country === 'CA' ? regionCode(region) : null;
    const code = regionLabel || COUNTRY_NAME[country];
    const label = `${locality}, ${code}`;
    const key = label.toLowerCase();
    if (seen.has(key)) continue;
    seen.add(key);
    metros.push({ locality, code, label, country });
  }
  return { countries, metros };
}

export function metroOf(location) {
  const first = locationFacets(location).metros[0];
  if (!first) return null;
  const { locality, code, label } = first;
  return { locality, code, label };
}

/** Constrain both facets to the same office on a multi-country posting. */
export function metroLabels(row, countries) {
  if (!row.metros) return row.metro ? [row.metro] : [];
  return row.metros.filter((m) => !countries?.size || countries.has(m.country)).map((m) => m.label);
}

export function countriesOf(location) {
  return locationFacets(location).countries;
}

export function countryOf(location) {
  return countriesOf(location)[0] || '';
}
