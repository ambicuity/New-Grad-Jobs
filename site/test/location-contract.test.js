import { expect, it } from 'vitest';
import { countriesOf, parseLocation, regionCode } from '../src/lib/location.js';
import cases from './location-contract.json' with { type: 'json' };

it.each(cases)('keeps scraper location "$text" discoverable on the board', ({ text, country, region, remote }) => {
  const parsed = parseLocation(text);
  expect(parsed.remote).toBe(remote ?? false);
  expect(countriesOf(text)).toEqual(country ? [country] : []);
  if (region) expect(regionCode(parsed.places[0].region)).toBe(region);
});
