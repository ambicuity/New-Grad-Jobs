import { describe, expect, it } from 'vitest';
import { countryOf, locationFacets, matchesMetro, metroOf, parseLocation } from './location.js';

describe('countryOf: Indian locations as employers write them', () => {
  // Every string here appeared in the live feed on 2026-10-15 without being tagged India.
  it.each([
    'IN: Bangalore Technology BTC Office',
    'IN: Lilly Bengaluru',
    'IN - Chennai',
    'IND - Telangana - Hyderabad (Hitec City Raidurg)',
    'IND-Pune-Equifax Analytics-PEC',
    'Gurgaon',
    'Bangalore',
    'Chennai, Tamil Nadu',
    'Hyderabad, Telangana, IN',
    'Noida, Uttar Pradesh',
    'Chennai, TN, IN',
    'Goa, GA, India',
    'Lucknow',
    'Secunderabad, Telangana',
  ])('%s → India', (loc) => {
    expect(countryOf(loc)).toBe('IN');
  });

  it.each([
    ['Indianapolis, IN', 'US'],
    ['Fort Wayne, Indiana', 'US'],
    ['Delhi, NY', 'US'],
    ['Remote Indiana', 'US'],
    ['Toronto, ON, CA', 'CA'],
    ['Pune, Maharashtra, USA', 'US'],
    ['Hyderabad, Telangana, United States', 'US'],
    ['Hyderabad, Pakistan', 'PK'],
    ['Lahore, Punjab', ''],
    ['Kochi, Japan', 'JP'],
    ['Indianapolis (IND)', ''],
  ])('%s stays %s', (loc, code) => {
    expect(countryOf(loc)).toBe(code);
  });

  it('never makes an Indian city a US metro', () => {
    expect(metroOf('Hyderabad, Telangana, IN')?.label).toBe('Hyderabad, India');
    expect(metroOf('IN - Chennai')?.label).toBe('Chennai, India');
    expect(metroOf('Indianapolis, IN')).toEqual({ locality: 'Indianapolis', code: 'IN', label: 'Indianapolis, IN' });
  });
});

describe('global country facets', () => {
  it('recognizes both English names across runtime locale versions', () => {
    for (const [code, names] of [
      ['HM', ['Heard Island & McDonald Islands', 'Heard & McDonald Islands']],
      ['SH', ['St. Helena, Ascension & Tristan da Cunha', 'St. Helena']],
      ['TF', ['French Southern and Antarctic Lands', 'French Southern Territories']],
    ]) {
      for (const name of names) expect(countryOf(name), name).toBe(code);
    }
  });

  it.each([
    ['London, GB', 'GB'], ['London, ON', 'CA'], ['Remote - UK', 'GB'], ['London', 'GB'],
    ['Auckland, NZ', 'NZ'], ['Wellington, New Zealand', 'NZ'], ['Sydney, NSW', 'AU'],
    ['Sydney, NS', 'CA'], ['Melbourne, VIC, AU', 'AU'], ['Melbourne, FL', 'US'],
    ['Berlin, DE', 'DE'], ['Wilmington, DE', 'US'], ['München, Deutschland', 'DE'],
    ['Shanghai, CN', 'CN'], ['北京, 中国', 'CN'], ['Accra, Ghana', 'GH'], ['Lima, Peru', 'PE'],
    ['Jersey City, NJ', 'US'], ['Santa Fe, New Mexico', 'US'], ['Remote worldwide', ''],
  ])('%s → %s', (loc, code) => expect(countryOf(loc)).toBe(code));
});

it.each([
  ['Sydney, New South Wales, Australia', 'AU'], ['Perth, WA', 'AU'], ['Seattle, WA', 'US'],
  ['Portland, OR', 'US'], ['London, England', 'GB'], ['Auckland, New Zealand', 'NZ'],
  ['Hong Kong SAR, China', 'HK'], ['Shanghai, China', 'CN'], ['Remote - DE', 'DE'],
  ['Washington, DC', 'US'], ['Berlin, BE, DE', 'DE'], ['Newark, DE', 'US'],
])('keeps ambiguous regions in context for %s', (loc, code) => expect(countryOf(loc)).toBe(code));

it.each([
  ['Atlanta, Georgia', 'US'], ['Georgia, United States', 'US'], ['Tbilisi, Georgia', 'GE'],
  ['San Diego, CA', 'US'], ['Vancouver, BC, CA', 'CA'], ['Amsterdam, NL', 'NL'],
  ['Tokyo', 'JP'], ['Kuala Lumpur', 'MY'], ['Herzogenaurach', 'DE'], ['Cairo - ETIC', 'EG'],
  ['New York, NY, USA', 'US'], ['Paris, TX', 'US'], ['Paris, France', 'FR'],
])('resolves %s with regional context', (loc, code) => expect(countryOf(loc)).toBe(code));

it.each([
  ['BENGALURU, India', 'Bengaluru, India'], ['bangalore, India', 'Bengaluru, India'],
  ['new york, NY', 'New York, NY'], ['USA - New York - Malta', 'Malta, NY'],
  ['Netherlands - ’s-Hertogenbosch', '’s-Hertogenbosch, Netherlands'],
  ['IND - Telangana - Hyderabad (Hitec City Raidu)', 'Hyderabad, India'],
  ['300 Montgomery St Suite 500 San Francisco, California, USA', undefined],
  ['Singapore,SGP', 'Singapore, Singapore'], ['TN, IN', undefined],
])('normalizes city data in %s', (value, expected) => {
  expect(metroOf(value)?.label).toBe(expected);
});

it('recognizes employer country prefixes and postal addresses without moving ambiguous cities', () => {
  const place = 'GB - Edinburgh; Newcastle NSW 2300; IND-BLR-Divyasree Technopolis; Pittsburgh PA, 15212, 320 E N Ave.';
  const { countries, metros } = locationFacets(place);
  expect(countries).toEqual(['GB', 'AU', 'IN', 'US']);
  expect(metros.map(m => m.label)).toEqual(['Edinburgh, United Kingdom', 'Newcastle, Australia', 'Pittsburgh, PA']);
  // The same state abbreviations can be a country code or a US state.
  for (const address of [
    'Pune, MH', 'Mumbai, MH', 'Thane, MH', 'Gurugram, HR', 'Hyderabad, TG',
    'Guwahati, AS', 'Chennai, TN', 'Indore, MP', 'Ranchi, Jharkhand', 'Remote - Meghalaya',
  ]) expect(countryOf(address), address).toBe('IN');
  expect(locationFacets('Chennai, TN; Nashville, TN; Hyderabad, Pakistan').countries).toEqual(['IN', 'US', 'PK']);
  expect(countryOf('Remote - MH')).toBe('MH');
  expect(metroOf('Sydney New South Wales Australia, Australia')?.label).toBe('Sydney, Australia');
  for (const [address, country] of [
    ['Stevenage, GBR', 'GB'], ['Greater Manchester, GBR', 'GB'], ['Nottingham, Eng', 'GB'],
    ['OC-AUS-Canberra', 'AU'], ['Gold Coast, QLD', 'AU'], ['Adelaide, SA', 'AU'], ['Darwin, NT', 'AU'],
    ['San Diego, CA 92115', 'US'], ['Sydney, NS', 'CA'], ['Berlin, DE 10115', 'DE'],
    ['Bengaluru, KA 560001', 'IN'], ['Portland, OR 97201-1234', 'US'], ['Remote - GB', 'GB'],
    ['Sydney, Austria', 'AT'], ['North America', ''], ['2 Locations', ''],
    ['Manchester, NH (NH05)', 'US'], ['Amsterdam, NH', 'NL'], ['New Britain, CT', 'US'],
    ['North Wales, PA, United States', 'US'], ['Cardiff, Wales, United Kingdom', 'GB'],
    ['Panama City, FL', 'US'], ['Panama City, Panama', 'PA'], ['Lebanon, OH', 'US'],
    ['US, Indianapolis, IN', 'US'], ['Sydney, South New Wales, Australia', 'AU'],
    ['PICKLE RESEARCH CAMPUS', 'US'], ['Cleveland Clinic Main Campus', 'US'],
    ['Main Campus', ''], ['Remote Location', ''], ['Malvern, PA', 'US'],
    ['Auckland, Australia & New Zealand, New Zealand', 'NZ'],
    ['CZE - Brno Modrice DC', ''], ['St Helier, JE2 3QA', ''], ['CA-Toronto', ''],
  ]) expect(countryOf(address), address).toBe(country);
  expect(locationFacets('Melville, United States of America; Riverhead; Southampton; Smithtown').countries)
    .toEqual(['US']);
  expect(locationFacets('Portland, United States of America; Lewiston; Hanover; Manchester; Burlington').countries)
    .toEqual(['US']);
  expect(locationFacets('Portland, OR; Manchester, UK').countries).toEqual(['US', 'GB']);
  const options = { officeCache: new Map() };
  expect(locationFacets('Manchester; Leeds', options).countries).toEqual(['GB']);
  expect(locationFacets('Boston, MA; Manchester', options).countries).toEqual(['US']);
  expect(locationFacets('Manchester', options).countries).toEqual(['GB']);
  expect(options.officeCache.size).toBe(3);
  const campus = 'Beth Israel Deaconess Hospital Plymouth, United States of America';
  expect(parseLocation(campus).places).toEqual([{ country: 'US' }]);
  expect(metroOf('UT MAIN CAMPUS, United States of America')).toBeNull();
  expect(metroOf('India Office')).toBeNull();
  // Work arrangements and placeholders are not city names.
  expect(parseLocation('WY, Working at Home - Wyoming').places).toEqual([{ country: 'US', region: 'WY' }]);
  for (const address of ['US-IA Field Based', 'OTHER, MA, United States', 'Work from Home-MA', 'Teleworker US']) {
    expect(locationFacets(address), address).toEqual({ countries: ['US'], metros: [] });
  }
  for (const [address, label] of [
    ['Roseville, CA (N Roseville) 1207', 'Roseville, CA'], ['Norman, OK 1165', 'Norman, OK'],
    ['United States > Madison : 650 Forward Dr', 'Madison, United States'],
    ['New York New York United States', 'New York, NY'],
    ['Atlanta Georgia United States', 'Atlanta, GA'],
    ['United States of America Ann Arbor Michigan', 'Ann Arbor, MI'],
    ['San Antonio Texas United States, United States of America', 'San Antonio, TX'],
    ['Charleston West Virginia United States', 'Charleston, WV'],
    ['OCONUS-Australia-Alice Springs', 'Alice Springs, Australia'], ['RBG UK London', 'London, United Kingdom'],
    ['USA TX Frisco', 'Frisco, TX'], ['US-CO-Colorado Springs', 'Colorado Springs, CO'],
    ['US-CA Ontario', 'Ontario, CA'], ['US-MA-CAMBRIDGE-BBN01 ~ 10 Main St', 'Cambridge, MA'],
    ['NC01 - Raleigh', 'Raleigh, NC'], ['US.FL.Orlando.482 S Keller Rd', 'Orlando, FL'],
    ['GB.Glasgow.2 Atlantic Square York Street', 'Glasgow, United Kingdom'],
    ['UK-London', 'London, United Kingdom'], ['London United Kingdom', 'London, United Kingdom'],
    ['Stoke-on-Trent, England, United Kingdom', 'Stoke-on-Trent, United Kingdom'],
    ['Sydney CBD Area', 'Sydney, Australia'], ['Glasgow Campus', 'Glasgow, United Kingdom'],
    ['IN-Karnataka-Bangalore', 'Bengaluru, India'], ['IN.Gurgaon.DLF Cyber City', 'Gurugram, India'],
    ['IND KA Bangalore - Cherry Hills', 'Bengaluru, India'], ['India Hyderabad Telangana', 'Hyderabad, India'],
    ['India,Maharashtra,Pune,411014', 'Pune, India'], ['Navi Mumbai, India', 'Navi Mumbai, India'],
    ['United Kingdom London', 'London, United Kingdom'], ['Belfast  United Kingdom', 'Belfast, United Kingdom'],
    ['Southbank VIC, Australia', 'Southbank, Australia'], ['North Sydney, Australia', 'North Sydney, Australia'],
    ['CA.ON.Pickering.1340 Pickering Parkway', 'Pickering, ON'],
    ['Bedford TX', 'Bedford, TX'], ['SSC Irving TX', 'Irving, TX'], ['FL-Miami', 'Miami, FL'],
    ['Watford, HER WD17 1TX', 'Watford, United Kingdom'], ['GBR LND London', 'London, United Kingdom'],
    ['Melbourne 161 Collins Street Level 5', 'Melbourne, Australia'],
    ['IND.Pune', 'Pune, India'], ['IN-Indianapolis', 'Indianapolis, IN'],
    ['Ontario, CA, United States', 'Ontario, CA'], ['New Brunswick, New Jersey, USA', 'New Brunswick, NJ'],
    ['West Jordan, Utah (UT), United States', 'West Jordan, UT'],
    ['Glenrothes, Fife', 'Glenrothes, United Kingdom'], ['Harlow, Essex', 'Harlow, United Kingdom'],
  ]) expect(metroOf(address)?.label, address).toBe(label);
  expect(countryOf('US-CA Ontario')).toBe('US');
  expect(locationFacets('Gurgaon; Gurugram, Haryana; Gurugram Haryana India').metros.map(m => m.label))
    .toEqual(['Gurugram, India']);
  expect(matchesMetro('Bengaluru, India', 'bangal')).toBe(true);
  expect(matchesMetro('Gurugram, India', 'gurgaon')).toBe(true);
  expect(matchesMetro('Kochi, Japan', 'cochin')).toBe(false);
  expect(metroOf('Karnataka, India')).toBeNull();
  expect(metroOf('PICKLE RESEARCH CAMPUS')).toBeNull();
  expect(metroOf('UK wide, UK, United Kingdom')).toBeNull();
  expect(metroOf('Milton Keynes, United Kingdom')?.label).toBe('Milton Keynes, United Kingdom');
});
