// Run the actual Wasm binding against the site's matcher, without loading it in production.
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { compileExclusions, compileSignals, isTitleExcluded, matchesAny, TRACK_SUFFIX } from '../site/src/lib/signals.js';
import { INCLUDE_CHIPS, EXCLUDE_CHIPS } from '../site/src/lib/explore.js';
import { descriptionShard } from '../site/src/lib/descriptions.js';
import { initSync, Matcher, Mode, description_shard } from './target/web/ngj_core.js';

initSync({ module: readFileSync(new URL('./target/web/ngj_core_bg.wasm', import.meta.url)) });
const fixture = JSON.parse(readFileSync(new URL('../site/test/fixtures/signal-parity.json', import.meta.url)));
const corpus = JSON.parse(readFileSync(process.argv[2]));
const column = corpus.meta.fields.indexOf('title');
assert(column >= 0 && corpus.rows.length > 0);
const titles = new Set(corpus.rows.map(row => row[column]));
let checks = 0;

function compare(mode, terms, samples) {
  const exclude = mode === Mode.Exclude;
  const reference = exclude ? compileExclusions(terms) : compileSignals(terms, TRACK_SUFFIX);
  const test = exclude ? isTitleExcluded : matchesAny;
  const matcher = new Matcher(mode, terms);
  try {
    for (const title of samples) {
      assert.equal(matcher.matches(title), test(title, reference), JSON.stringify({ title, terms }));
      checks++;
    }
  } finally {
    matcher.free();
  }
}

for (const term of fixture.signals) compare(Mode.Explore, [term], fixture.titles);
for (const term of fixture.exclusions) compare(Mode.Exclude, [term], fixture.titles);
for (const chip of INCLUDE_CHIPS) compare(Mode.Explore, chip.words, titles);
for (const chip of EXCLUDE_CHIPS) compare(Mode.Exclude, chip.words, titles);
compare(Mode.Explore, ['jr', 'network', 'c++', '.net', 'engineer'], titles);
console.log(`Wasm and JavaScript agree on ${checks} comparisons`);

for (const id of ['', 'job_', 'job_X', 'job_F00', 'job_0', 'job_💡', 'wrong_a']) {
  assert.equal(description_shard(id) ?? null, descriptionShard(id));
}
