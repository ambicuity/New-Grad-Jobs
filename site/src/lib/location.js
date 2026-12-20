// Best-effort parsing of free-text scraped job locations ("Toronto, ON, CA",
// "Remote - US", "United States-California-Sunnyvale", "SF, CA | NYC, NY")
// into structured pieces: schema.org JobPosting fields for the SEO pages and
// the metro / country facets on the board. Anything we can't place
// confidently is left out rather than guessed.

// [ISO code, display name, ...aliases (lowercase)]
const NAMED_COUNTRIES = [
  ['US', 'United States', 'united states of america', 'united states', 'usa', 'u.s.a.', 'u.s.', 'us'],
  ['CA', 'Canada', 'canada'],
  ['GB', 'United Kingdom', 'united kingdom', 'uk', 'u.k.', 'britain', 'northern ireland', 'england', 'scotland', 'wales', 'great britain'],
  ['IE', 'Ireland', 'ireland'], ['ES', 'Spain', 'spain'], ['CO', 'Colombia', 'colombia'],
  ['PL', 'Poland', 'poland'], ['MX', 'Mexico', 'mexico'], ['SG', 'Singapore', 'singapore'],
  ['BR', 'Brazil', 'brazil'], ['IN', 'India', 'india'], ['AU', 'Australia', 'australia', 'new south wales', 'western australia', 'queensland'],
  ['IL', 'Israel', 'israel'], ['DE', 'Germany', 'germany', 'deutschland'], ['FR', 'France', 'france'],
  ['NL', 'Netherlands', 'netherlands'], ['JP', 'Japan', 'japan'], ['CN', 'China', 'china', '中国', '中國', 'mainland china'],
  ['KR', 'South Korea', 'south korea', 'korea'], ['TW', 'Taiwan', 'taiwan'],
  ['CH', 'Switzerland', 'switzerland'], ['SE', 'Sweden', 'sweden'], ['PT', 'Portugal', 'portugal'],
  ['AR', 'Argentina', 'argentina'], ['PH', 'Philippines', 'philippines'], ['RO', 'Romania', 'romania'],
  ['CZ', 'Czechia', 'czech republic', 'czechia'], ['HK', 'Hong Kong', 'hong kong', 'hong kong sar china'],
  ['NZ', 'New Zealand', 'new zealand'], ['AE', 'United Arab Emirates', 'united arab emirates', 'uae'],
  ['IT', 'Italy', 'italy'], ['BE', 'Belgium', 'belgium'], ['DK', 'Denmark', 'denmark'],
  ['NO', 'Norway', 'norway'], ['FI', 'Finland', 'finland'], ['AT', 'Austria', 'austria'],
  ['VN', 'Vietnam', 'vietnam'], ['MY', 'Malaysia', 'malaysia'], ['ID', 'Indonesia', 'indonesia'],
  ['TH', 'Thailand', 'thailand'], ['EG', 'Egypt', 'egypt'], ['NG', 'Nigeria', 'nigeria'],
  ['KE', 'Kenya', 'kenya'], ['ZA', 'South Africa', 'south africa'], ['CL', 'Chile', 'chile'],
  ['PE', 'Peru', 'peru'], ['UA', 'Ukraine', 'ukraine'], ['GR', 'Greece', 'greece'],
  ['PK', 'Pakistan', 'pakistan'], ['BD', 'Bangladesh', 'bangladesh'], ['LK', 'Sri Lanka', 'sri lanka'], ['NP', 'Nepal', 'nepal'],
  ['TR', 'Türkiye', 'turkey', 'türkiye'], ['MO', 'Macao', 'macau', 'macao'],
  ['HU', 'Hungary', 'hungary'], ['EE', 'Estonia', 'estonia'], ['LT', 'Lithuania', 'lithuania'],
];

// ISO 3166-1 alpha-2 (IANA tzdata iso3166.tab). Limit URLs to assigned codes.
// Keep established names and aliases, using English region names for the rest.
const ISO_CODES = `AD AE AF AG AI AL AM AO AQ AR AS AT AU AW AX AZ BA BB BD BE BF BG BH BI BJ BL BM BN BO BQ BR BS BT BV BW
BY BZ CA CC CD CF CG CH CI CK CL CM CN CO CR CU CV CW CX CY CZ DE DJ DK DM DO DZ EC EE EG EH ER ES ET FI
FJ FK FM FO FR GA GB GD GE GF GG GH GI GL GM GN GP GQ GR GS GT GU GW GY HK HM HN HR HT HU ID IE IL IM IN
IO IQ IR IS IT JE JM JO JP KE KG KH KI KM KN KP KR KW KY KZ LA LB LC LI LK LR LS LT LU LV LY MA MC MD ME
MF MG MH MK ML MM MN MO MP MQ MR MS MT MU MV MW MX MY MZ NA NC NE NF NG NI NL NO NP NR NU NZ OM PA PE PF
PG PH PK PL PM PN PR PS PT PW PY QA RE RO RS RU RW SA SB SC SD SE SG SH SI SJ SK SL SM SN SO SR SS ST SV
SX SY SZ TC TD TF TG TH TJ TK TL TM TN TO TR TT TV TW TZ UA UG UM US UY UZ VA VC VE VG VI VN VU WF WS YE
YT ZA ZM ZW`.split(/\s+/);
const regionNames = new Intl.DisplayNames(['en'], { type: 'region' });
const COUNTRIES = ISO_CODES.map((code) => {
  const name = regionNames.of(code);
  return NAMED_COUNTRIES.find(([id]) => id === code) || [code, name, name.toLowerCase()];
});

export const COUNTRY_NAME = Object.freeze(Object.fromEntries(COUNTRIES.map(([code, name]) => [code, name])));

// Longest alias first so "united states of america" wins over "united states".
const COUNTRY_ALIASES = COUNTRIES
  .flatMap(([code, , ...aliases]) => aliases.map((alias) => ({ code, alias })))
  .sort((a, b) => b.alias.length - a.alias.length);

const US_STATES = {
  AL: 'alabama', AK: 'alaska', AZ: 'arizona', AR: 'arkansas', CA: 'california', CO: 'colorado',
  CT: 'connecticut', DE: 'delaware', FL: 'florida', GA: 'georgia', HI: 'hawaii', ID: 'idaho',
  IL: 'illinois', IN: 'indiana', IA: 'iowa', KS: 'kansas', KY: 'kentucky', LA: 'louisiana',
  ME: 'maine', MD: 'maryland', MA: 'massachusetts', MI: 'michigan', MN: 'minnesota',
  MS: 'mississippi', MO: 'missouri', MT: 'montana', NE: 'nebraska', NV: 'nevada',
  NH: 'new hampshire', NJ: 'new jersey', NM: 'new mexico', NY: 'new york', NC: 'north carolina',
  ND: 'north dakota', OH: 'ohio', OK: 'oklahoma', OR: 'oregon', PA: 'pennsylvania',
  RI: 'rhode island', SC: 'south carolina', SD: 'south dakota', TN: 'tennessee', TX: 'texas',
  UT: 'utah', VT: 'vermont', VA: 'virginia', WA: 'washington', WV: 'west virginia',
  WI: 'wisconsin', WY: 'wyoming', DC: 'district of columbia',
};
const CA_PROVINCES = {
  AB: 'alberta', BC: 'british columbia', MB: 'manitoba', NB: 'new brunswick',
  NL: 'newfoundland and labrador', NS: 'nova scotia', ON: 'ontario', PE: 'prince edward island',
  QC: 'quebec', SK: 'saskatchewan',
};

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
// Indian states and union territories, and the cities employers name most. A
// segment naming one is in India, and an "IN" beside it is India, not Indiana,
// unless the segment names another country ("Hyderabad, Pakistan") or, with
// no explicit IN / India, a US state or Canadian province ("Delhi, NY").
// Punjab is left out: Pakistan has one too.
const INDIA_PLACES = [
  'andhra pradesh', 'assam', 'bihar', 'chandigarh', 'delhi', 'goa', 'gujarat', 'haryana', 'karnataka', 'kerala',
  'madhya pradesh', 'maharashtra', 'odisha', 'orissa', 'rajasthan', 'tamil nadu', 'telangana', 'uttar pradesh',
  'uttarakhand', 'west bengal', 'ahmedabad', 'bangalore', 'bengaluru', 'bhopal', 'bhubaneswar', 'calcutta',
  'chennai', 'coimbatore', 'faridabad', 'gandhinagar', 'ghaziabad', 'greater noida', 'gurgaon', 'gurugram',
  'hyderabad', 'indore', 'jaipur', 'kochi', 'kolkata', 'lucknow', 'madras', 'mangalore', 'mohali', 'mumbai',
  'mysore', 'mysuru', 'nagpur', 'nashik', 'navi mumbai', 'new delhi', 'noida', 'pondicherry', 'puducherry', 'pune',
  'secunderabad', 'surat', 'thane', 'thiruvananthapuram', 'trivandrum', 'vadodara', 'visakhapatnam', 'vizag',
];

const WORK_MODE_WORDS = /\b(remote|hybrid|on-?site|in[- ]office|flexible|friendly|hq|preferred|select locations|amer|apac|emea|latam)\b/gi;

const escapeRe = (s) => s.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
// One compiled expression for the corpus. Short codes are matched separately
// because uppercase matters and many are also state or province abbreviations.
const aliasCodes = new Map(COUNTRY_ALIASES.map(({ alias, code }) => [alias, code]));
const countryPattern = new RegExp(
  `(?<![a-z])(?:${COUNTRY_ALIASES.filter(({ alias }) => alias.length > 3 || alias.includes('.'))
    .map(({ alias }) => escapeRe(alias)).join('|')})(?![a-z])`, 'gi',
);
const CITY_COUNTRIES = {
  US: ['san francisco', 'chicago', 'new york city', 'nyc', 'seattle', 'los angeles', 'austin', 'washington dc', 'greater seattle area'],
  CA: ['toronto', 'vancouver', 'montréal', 'montreal'],
  IE: ['dublin'],
  JP: ['tokyo', 'osaka', 'yokohama'],
  NL: ['amsterdam', 'rotterdam', 'utrecht', 'eindhoven'],
  MY: ['kuala lumpur', 'penang'],
  EG: ['cairo'],
  FR: ['paris', 'lyon'],
  BR: ['são paulo', 'sao paulo', 'rio de janeiro'],
  PL: ['warsaw', 'kraków', 'krakow', 'wrocław', 'wroclaw'],
  ES: ['madrid', 'barcelona'],
  IL: ['tel aviv', 'tel aviv-yafo', 'herzliya'],
  CO: ['bogotá', 'bogota', 'medellín', 'medellin'],
  AR: ['buenos aires'],
  PE: ['lima'],
  SK: ['bratislava'],
  AE: ['dubai', 'abu dhabi'],
  KR: ['seoul'],
  ZA: ['cape town', 'johannesburg'],
  KE: ['nairobi'],
  NG: ['lagos'],
  ID: ['jakarta'],
  TH: ['bangkok'],
  PT: ['lisbon'],
  CH: ['zurich', 'zürich', 'geneva'],
  IT: ['milan', 'rome'],
  SE: ['stockholm'],
  CZ: ['prague'],
  GE: ['tbilisi', 'batumi'],
  GB: ['london', 'manchester', 'edinburgh', 'glasgow', 'belfast', 'leeds', 'bristol'],
  NZ: ['auckland', 'wellington', 'christchurch', 'dunedin', 'queenstown'],
  AU: ['sydney', 'melbourne', 'brisbane', 'adelaide', 'perth', 'canberra'],
  DE: ['berlin', 'hamburg', 'munich', 'münchen', 'frankfurt', 'cologne', 'köln', 'stuttgart', 'düsseldorf', 'herzogenaurach'],
  CN: ['shanghai', 'beijing', 'shenzhen', 'guangzhou', 'hangzhou', 'chengdu', 'wuhan', 'nanjing', 'suzhou', '北京', '上海', '深圳', '广州'],
};
const cityCodes = new Map(Object.entries(CITY_COUNTRIES).flatMap(([code, cities]) => cities.map((city) => [city, code])));

const INDIA_PLACE_RE = new RegExp(`(^|[^a-z])(${INDIA_PLACES.map(escapeRe).join('|')})($|[^a-z])`, 'i');

export const isRemoteText = (text) => /\bremote\b/i.test(text || '') && !/\bremote[- ]friendly\b/i.test(text || '');

/** Split a multi-location string into individual segments. */
export function splitLocations(location) {
  return String(location || '')
    .split(/\s*(?:;|\||•|·|\/|(?<!,)\s+or\s+)\s*/i)
    .map((s) => s.trim())
    .filter(Boolean);
}

function countryFromAliases(segment, tokens) {
  // A standalone ISO token (including 'Remote - CA') denotes a country.
  // With a locality, prefer a state/province unless the city resolves it.
  if (tokens.length === 1 && Object.hasOwn(COUNTRY_NAME, tokens[0])) return tokens[0];
  if (/^(?:USA|United States)\s*[-,]/i.test(segment)) return 'US';
  // Avoid common US place names that contain a country name.
  const text = segment.replace(/\b(new mexico|new jersey|jersey city|new england)\b/gi, ' ');
  for (const match of text.match(countryPattern) || []) {
    const alias = match.toLowerCase();
    if (alias === 'georgia' && tokens.length > 1 && cityCodes.get(tokens[0].toLowerCase()) !== 'GE') continue;
    return aliasCodes.get(alias);
  }
  const short = segment.match(/\b(?:USA|US|UK|UAE)\b/);
  if (short) return aliasCodes.get(short[0].toLowerCase());
  const last = tokens.at(-1);
  if (!last) return null;
  // State codes take precedence unless the surrounding place resolves the ambiguity.
  const first = tokens[0].toLowerCase();
  if (last === 'WA' && first === 'perth') return 'AU';
  if (!Object.hasOwn(COUNTRY_NAME, last)) return null;
  if (cityCodes.get(first) === last) return last;
  return US_STATES[last] || CA_PROVINCES[last] ? null : last;
}

const tokensOf = (segment) => segment
  .replace(/\([^)]*\)/g, (m) => ` ${m.slice(1, -1)} `)
  .split(/\s*,\s*|\s+-\s+|(?<=[a-z]{2})-(?=[A-Z])|:\s*/)
  .map((t) => t.replace(WORK_MODE_WORDS, ' ').replace(/^[-–]+|[-–]+$/g, ' ').replace(/\s+/g, ' ').trim())
  .filter(Boolean);

/**
 * Parse one location segment.
 * @returns {{locality?: string, region?: string, country?: string, remote: boolean}}
 */
export function parseSegment(segment) {
  const remote = isRemoteText(segment);
  const exactCountry = aliasCodes.get(segment.trim().toLowerCase());
  if (exactCountry) return { remote, country: exactCountry };
  const tokens = tokensOf(segment.replace(/\s*\(\d+\)$/, ''));
  let country = countryFromAliases(segment, tokens);
  let region;
  let locality;
  // "KA, IN" / "MH, IN": an Indian state code followed by IN is India, not
  // Indiana. Any two-letter code that is not a US state or Canadian province
  // ahead of a trailing IN settles it.
  const codes = tokens.filter((t) => t.length === 2 && t === t.toUpperCase() && /^[A-Z]{2}$/.test(t));
  const trailingIndia = codes.length > 1 && codes[codes.length - 1] === 'IN'
    && codes.slice(0, -1).some((c) => !US_STATES[c] && !CA_PROVINCES[c]);
  // "IN - Chennai", "Hyderabad, Telangana, IN", "Gurgaon": an Indian place with no other US/CA region.
  const namesOtherRegion = tokens.some((t) => {
    const up = t.toUpperCase();
    const low = t.toLowerCase();
    return (t.length === 2 && t === up && up !== 'IN' && (US_STATES[up] || CA_PROVINCES[up]))
      || (low !== 'indiana' && (US_STATE_NAMES.has(low) || CA_PROVINCE_NAMES.has(low)));
  });
  const markedIndia = country === 'IN' || /(^|[^A-Za-z])IN($|[^A-Za-z])/.test(segment);
  const india = trailingIndia
    || (INDIA_PLACE_RE.test(segment) && (!country || country === 'IN') && (markedIndia || !namesOtherRegion));
  if (india) country = 'IN';
  for (const tok of tokens) {
    const lower = tok.toLowerCase();
    const upper = tok.toUpperCase();
    if (country && (aliasCodes.get(lower) === country || tok === country)) continue;
    // Once a foreign country is explicit, abbreviations such as TN or WA are not US states.
    if (country && country !== 'US' && country !== 'CA' && /^[A-Z]{2}$/.test(tok)) continue;
    if (!region && tok.length === 2 && tok === upper && (US_STATES[upper] || CA_PROVINCES[upper])) {
      // "CA" is California unless a Canadian province was already seen.
      region = upper;
      continue;
    }
    if (!region && (US_STATE_NAMES.has(lower) || CA_PROVINCE_NAMES.has(lower))) {
      region = tok;
      continue;
    }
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
  if (country === 'IN' && tokens[0] === 'IND') {
    locality = tokens.slice(1).find((t) => INDIA_PLACE_RE.test(t) && !/^(?:telangana|karnataka|maharashtra|tamil nadu)$/i.test(t));
    if (locality) locality = locality.split(/\s+(?=Hitec City|Office|Campus)/i)[0];
  }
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
export function parseLocation(location) {
  const segments = splitLocations(location).map(parseSegment);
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

function cityLabel(value, country) {
  if (!value || /\d|~|^(?:global|worldwide|multiple locations|locations?|anywhere|various)$/i.test(value)) return null;
  if (/^[A-Z]{2}$/.test(value)) return null;
  if (country === 'IN' && /^bangalore$/i.test(value)) return 'Bengaluru';
  if (value === value.toUpperCase() || value === value.toLowerCase()) {
    return value.toLowerCase().replace(/(^|[\s-])\p{L}/gu, (letter) => letter.toUpperCase());
  }
  return value;
}

/** Resolve every non-remote city once. Retain regional US/Canada labels for shared links. */
export function locationFacets(location) {
  const { places, remoteCountries } = parseLocation(location);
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
