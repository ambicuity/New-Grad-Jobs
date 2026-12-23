// Loads corpus-index.json (every posting the run saw, titles only) for the
// EXPLORE tab. Fetched only when that tab is opened; prefers the Brotli
// sibling like the other data files. Never rejects.

import { corpusBatches } from '../lib/explore.js';
import { brotliStreamSupported, fetchJsonPreferBrotli } from './jobs-source.js';

export const CORPUS_URL = './corpus-index.json';
const yieldToBrowser = () => globalThis.scheduler?.yield?.() ?? new Promise(resolve => setTimeout(resolve, 0));

/**
 * @typedef {object} CorpusState
 * @property {object[]} rows
 * @property {object} meta
 * @property {string|null} error
 * @property {'br'|'gzip'|null} encoding
 */

/** @returns {Promise<CorpusState>} */
export async function loadCorpus(fetchImpl = fetch, brotli = brotliStreamSupported(), { signal, pause = yieldToBrowser } = {}) {
  try {
    const { data, encoding } = await fetchJsonPreferBrotli(CORPUS_URL, fetchImpl, brotli, signal);
    const batches = corpusBatches(data);
    for (;;) {
      signal?.throwIfAborted();
      const step = batches.next();
      if (step.done) return { ...step.value, error: null, encoding };
      await pause();
    }
  } catch (err) {
    if (signal?.aborted) return { rows: [], meta: {}, error: null, encoding: null };
    console.warn('[terminal] corpus-index.json unavailable:', err);
    return { rows: [], meta: {}, error: (err && err.message) || String(err), encoding: null };
  }
}
