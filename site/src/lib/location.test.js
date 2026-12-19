import { describe, expect, it } from 'vitest';
import { countryOf, metroOf } from './location.js';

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
