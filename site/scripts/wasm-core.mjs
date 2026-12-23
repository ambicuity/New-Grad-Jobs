// Loaded only by the opt-in browser preview. Keep UI-only helpers in their current modules.
import init, { Matcher, Mode, description_shard, location_facets } from '../../rust/target/web/ngj_core.js';
export { metroLabels } from '../src/lib/location.js';
export { cleanDescription, lookupDescription } from '../src/lib/descriptions.js';
export { TRACK_SUFFIX, matchesAny, compileSignalSet } from '../src/lib/signals.js';

await init();

// Parsing a shared office should cross the Wasm boundary only once per build of the board.
const locations = new Map();
export function locationFacets(location) {
  const key = typeof location === 'string' ? location : '';
  const cached = locations.get(key);
  if (cached) return cached;
  const result = JSON.parse(location_facets(key));
  if (locations.size < 8192) locations.set(key, result);
  return result;
}

export function descriptionShard(id) {
  return typeof id === 'string' ? description_shard(id) ?? null : null;
}

// The detail view tests each include term separately to show which words matched.
export function compileSignals(words) {
  const matcher = new Matcher(Mode.Explore, words);
  return { test: title => matcher.matches(title) };
}
