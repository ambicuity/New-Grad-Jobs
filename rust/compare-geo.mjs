import { readFileSync } from 'node:fs';
import { isDeepStrictEqual } from 'node:util';
import { locationFacets } from '../site/src/lib/location.js';
import { initSync, location_facets } from './target/web/ngj_core.js';

initSync({ module: readFileSync(new URL('./target/web/ngj_core_bg.wasm', import.meta.url)) });
const corpus = JSON.parse(readFileSync(process.argv[2]));
const index = corpus.meta.fields.indexOf('location');
if (index < 0 || !corpus.rows.length) throw Error('Missing corpus locations');
const locations = new Set(corpus.rows.map(row => row[index] || ''));
let failed = 0;
for (const location of locations) {
  const expected = locationFacets(location);
  const actual = JSON.parse(location_facets(location));
  if (!isDeepStrictEqual(actual, expected) && ++failed <= 4) console.error(JSON.stringify({ location, expected, actual }));
}
if (failed) throw Error(`${failed} differences in ${locations.size} locations`);
console.log(`Country and metro filters agree on ${locations.size} distinct locations`);
