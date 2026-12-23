/* global Worker */
import { useEffect, useState } from 'react';
import { useExploreResults as useLocalResults } from '../src/hooks/useExploreResults.js';
import { packRows, queryFor, unpack } from './explore-transfer.mjs';

// One in-flight request and one replaceable pending query, even during rapid typing.
function start(rows, onReady, onFailure) {
  const worker = new Worker(new URL('./explore-worker.mjs', import.meta.url), { type: 'module' });
  const batches = packRows(rows);
  let stopped = false;
  let dictionary;
  let busy = false;
  let latest;
  let sequence = 0;

  function stop() {
    stopped = true;
    worker.terminate();
  }
  function fail(error) {
    if (stopped) return;
    stop();
    onFailure(error);
  }
  function send() {
    if (stopped || busy || !latest) return;
    busy = true;
    worker.postMessage({ id: latest.id, warm: !latest.resolve, query: queryFor(dictionary, latest.spec, latest.now) });
  }
  worker.onerror = fail;
  worker.onmessageerror = fail;
  worker.onmessage = ({ data }) => {
    if (stopped) return;
    if (data.error) return fail(data.error);
    if (data.ready) {
      return onReady();
    }
    busy = false;
    if (!latest || data.id !== latest.id) return send();
    const { resolve } = latest;
    latest = null;
    if (resolve) resolve(unpack(rows, dictionary.keys, data.indices, data.counts));
  };

  async function prepare() {
    while (!stopped) {
      const step = batches.next();
      if (step.done) {
        const { keys, ids, locations, records } = step.value;
        dictionary = { keys, ids };
        worker.postMessage({ keys, locations, records }, [records.buffer]);
        return;
      }
      // Give input and paint priority over warming the search index.
      await new Promise(resolve => {
        if (globalThis.requestIdleCallback) globalThis.requestIdleCallback(resolve, { timeout: 80 });
        else setTimeout(resolve, 0);
      });
    }
  }
  prepare().catch(fail);
  return {
    rows, stop,
    request(spec, now, resolve) {
      latest = { id: ++sequence, spec, now, resolve };
      send();
    },
  };
}

export function useExploreResults(rows, spec, now) {
  const [session, setSession] = useState(null);
  const [reply, setReply] = useState(null);
  useEffect(() => {
    if (!rows.length || !globalThis.Worker || !globalThis.WebAssembly) return;
    function fallback(error) {
      console.warn('Using JavaScript for Explore', error);
      setSession(null);
      setReply(null);
    }
    let active;
    const timer = setTimeout(() => {
      try {
        active = start(rows, () => setSession(active), fallback);
      } catch (error) {
        fallback(error);
      }
    }, 0);
    return () => {
      clearTimeout(timer);
      active?.stop();
    };
  }, [rows]);

  // Title filters are faster locally. The worker avoids repeated
  // sidebar scans for facets and building a lowercase haystack on the UI thread.
  const ready = session?.rows === rows;
  const remote = ready && Boolean(spec.q || spec.tiers.size || spec.roles.size ||
    spec.sources.size || spec.countries.size || spec.metros.size);
  const local = useLocalResults(rows, spec, now, !remote);

  useEffect(() => {
    if (local) {
      // Keep the visible list in place while a subsequent worker query runs.
      setReply({ rows, spec, now, result: local });
      // Warm the worker's title cache after paint without sending results back.
      if (session?.rows === rows && (spec.include.length || spec.exclude.length)) {
        session.request(spec, now);
      }
      return;
    }
    let cancelled = false;
    session.request(spec, now, result => {
      if (!cancelled) setReply({ rows, spec, now, result });
    });
    return () => { cancelled = true; };
  }, [session, rows, spec, now, local]);

  if (local) return { ...local, engine: 'js', ready };
  const pending = reply?.spec !== spec || reply?.now !== now;
  return { ...reply.result, engine: 'wasm', pending, ready };
}
