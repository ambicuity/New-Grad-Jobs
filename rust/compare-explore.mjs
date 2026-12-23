// Replay real query changes against the browser module, including counts with one filter removed.
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { initSync } from './target/web/ngj_core.js';
import { parseCorpusPayload, sortNewest, EMPTY_EXPLORE } from '../site/src/lib/explore.js';
import { exploreResults as reference, selectIncludes } from '../site/src/lib/explore-results.js';

initSync({ module: readFileSync(new URL('./target/web/ngj_core_bg.wasm', import.meta.url)) });
const { exploreResults } = await import('../site/scripts/wasm-results.mjs');
const corpus = parseCorpusPayload(JSON.parse(readFileSync(process.argv[2])));
const rows = sortNewest(corpus.rows);
assert(rows.length);
const now = Date.parse(corpus.meta.generated_at);
assert(Number.isFinite(now));
const first = rows.find(r => r.metros.length > 0) ?? rows[0];
const metro = first.metros[0]?.label ?? 'Austin, TX';
const cases = [
  {}, { include: ['engineer'], posted: 7 }, { include: ['engineer'] },
  { include: ['engineer'], exclude: ['senior'] },
  { include: ['engineer'], exclude: ['senior'], tiers: new Set(['curated']), q: 'software' },
  { include: ['rust', 'new grad', 'engineer'], exclude: ['senior', 'intern'] },
  { q: '  engineer  us ' }, { posted: 7, tiers: new Set(['curated','near_miss']) },
  { countries: new Set(['CA','IN']), roles: new Set([first.cat]) },
  { countries: new Set(['GB','AU']), include: ['graduate programme', 'graduate scheme', 'graduate program'] },
  { countries: new Set(['IN']), include: ['fresher', 'freshers'] },
  { metros: new Set([metro]), sources: new Set([first.src]) },
  { countries: new Set(['US']), metros: new Set([metro]) },
  { countries: new Set(['UNKNOWN']), roles: new Set(['UNKNOWN']) },
];
function check(data, patch) {
  const spec = { ...EMPTY_EXPLORE(), ...patch };
  const actual = exploreResults(data, spec, now);
  const candidates = selectIncludes(data, spec.include);
  const expected = reference(candidates.rows, { ...spec, include: candidates.include }, now);
  assert.equal(actual.filtered.length, expected.filtered.length);
  for (let i = 0; i < expected.filtered.length; i++) assert.equal(actual.filtered[i].id, expected.filtered[i].id);
  for (const key of Object.keys(expected.counts)) {
    assert.deepEqual([...actual.counts[key]], [...expected.counts[key]], key);
  }
}
for (const patch of cases) check(rows, patch);
const offices = [{...first, countries:['US','CA'], metros:[
  {label:'Austin, TX',country:'US'}, {label:'Toronto, ON',country:'CA'},
]}];
check(offices, {countries:new Set(['US']),metros:new Set(['Toronto, ON'])});
check([], {});
console.log('Explore results and five facet counts agree across '+rows.length+' postings, including office constraints');
