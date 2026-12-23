// Compare the sorted list and both independent sidebar populations using actual board records.
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { initSync } from './target/web/ngj_core.js';
import { normalizeJobsPayload } from '../site/src/lib/jobs.js';
import { computeStats as stats } from '../site/src/lib/stats.js';
import { EMPTY_FILTERS } from '../site/src/lib/filters.js';
import { hiringResults as reference } from '../site/src/lib/hiring-results.js';
import { NEAR_MISS_REASONS } from '../site/src/lib/near-miss.js';

initSync({ module: readFileSync(new URL('./target/web/ngj_core_bg.wasm', import.meta.url)) });
const { hiringResults, computeStats } = await import('../site/scripts/wasm-hiring.mjs');
const read = name => JSON.parse(readFileSync(join(process.argv[2],name)));
const data = read('jobs-index.json');
const now = Date.parse(data.meta.generated_at);
assert(Number.isFinite(now));
const jobs = [...normalizeJobsPayload(data,now).jobs, ...normalizeJobsPayload(read('jobs-extended.json'),now).jobs];
// Check the 24-hour boundary and exclude closed and foreign-currency salaries.
const example = jobs[0];
const mixed = [
  { ...example, closed: false, postedTs: now - 86400000, comp: [100, 125], compCur: 'USD' },
  { ...example, closed: false, postedTs: now + 1, comp: [200, 300], compCur: 'CAD' },
  { ...example, closed: true, comp: [300, 400], compCur: 'USD' },
];
for (const batch of [[], jobs, mixed]) {
  assert.deepEqual(computeStats(batch, now), stats(batch, now));
}
const sample = jobs.find(j => j.metros.length && !j.nearMiss.length) ?? jobs[0];
const saved = new Set([sample.id]);
let checked = 0;
function check(patch = {}, options = {}, sort = {key:'posted',dir:-1}) {
  const filters = {...EMPTY_FILTERS(), ...patch};
  const opts = {filters, now, saved, ...options};
  const expected = reference(jobs,opts,sort);
  const result = hiringResults(jobs,opts,sort);
  for (const [name,rows] of Object.entries(expected)) {
    assert.equal(result[name].length, rows.length, name);
    rows.forEach((row,i) => assert.equal(result[name][i], row, name+' at '+i));
  }
  checked++;
}
// Exercise the first unfiltered render before a full search index exists.
check();
check({}, {}, {key:'posted', dir:1});
for (const key of ['co','comp','posted']) {
  for (const dir of [-1,1]) check({include:new Set(NEAR_MISS_REASONS)}, {}, {key,dir});
}
check({},{savedOnly:true});
check({},{q:'new  grad'});
check({type:new Set([sample.type]),rmt:new Set([sample.rmt]),tier:new Set([sample.tier]),visa:sample.visa});
check({company:new Set([sample.co]),country:new Set(sample.countries),metro:new Set([sample.metro])});
for (const country of ['US', 'AU', 'GB', 'IN']) check({country:new Set([country])});
check({include:new Set(['intern_or_coop'])});
check({newWithinHours:24});
check({visa:false});
check();
console.log('Hiring rows, ordering and sidebars agree across '+jobs.length+' jobs and '+checked+' filter and sort combinations');
