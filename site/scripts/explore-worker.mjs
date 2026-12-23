// Keep compilation, indexing and matching off the UI thread.
import init, { ExploreIndex } from '../../rust/target/web/ngj_core.js';

let index;
globalThis.onmessage = async ({ data }) => {
  try {
    if (data.records) {
      await init();
      index = new ExploreIndex(JSON.stringify(data.keys), JSON.stringify(data.locations), data.records);
      globalThis.postMessage({ ready: true });
      return;
    }
    const result = index.search(data.query);
    try {
      if (data.warm) {
        globalThis.postMessage({ id: data.id });
        return;
      }
      const indices = result.take_indices();
      globalThis.postMessage({ id: data.id, indices, counts: result.take_counts() }, [indices.buffer]);
    } finally {
      result.free();
    }
  } catch (error) {
    globalThis.postMessage({ error: String(error) });
  }
};
