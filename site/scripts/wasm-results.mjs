// Binding for the optional Rust preview. The sorted corpus is immutable and replaced on reload.
import { ExploreIndex } from '../../rust/target/web/ngj_core.js';
import './wasm-core.mjs';
import { packRows, queryFor, unpack } from './explore-transfer.mjs';

// Rust caches title matches inside the index, which needs the full corpus.
export function selectIncludes(rows, include) {
  return { rows, include };
}

const indexes = new WeakMap();

function buildIndex(rows) {
  const batches = packRows(rows);
  let step = batches.next();
  while (!step.done) step = batches.next();
  const { keys, ids, locations, records } = step.value;
  const index = new ExploreIndex(JSON.stringify(keys), JSON.stringify(locations), records);
  const result = { index, keys, ids };
  indexes.set(rows, result);
  return result;
}

export function exploreResults(rows, spec, now) {
  const data = indexes.get(rows) ?? buildIndex(rows);
  const result = data.index.search(queryFor(data, spec, now));
  try {
    return unpack(rows, data.keys, result.take_indices(), result.take_counts());
  } finally {
    result.free();
  }
}
