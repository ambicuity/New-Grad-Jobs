// Compare built clients with the same data and a fresh browser context per trial.
/* global document */
import assert from 'node:assert/strict';
import { cp, mkdtemp, readdir, rm } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { chromium } from '@playwright/test';
import { preview } from 'vite';

const [data, ...args] = process.argv.slice(2);
if (!args.length || args.some(arg => !/^[\w-]+=.+/.test(arg))) {
  throw Error('Usage: node site/scripts/benchmark.mjs DATA_DIR LABEL=DIST_DIR [LABEL=DIST_DIR ...]');
}
const clients = args.map(arg => {
  const i = arg.indexOf('=');
  return { name: arg.slice(0, i), dist: arg.slice(i + 1), timings: [] };
});
const median = values => [...values].sort((a, b) => a - b)[Math.floor(values.length / 2)];

async function stage(client, dir) {
  for (const file of ['index.html', 'assets', 'boot.js', 'favicon.svg']) {
    await cp(join(client.dist, file), join(dir, file), { recursive: true });
  }
  // Use the plain JSON fallback for every build. Do not inherit any compressed
  // files or smaller fixture payloads from the client being measured.
  for (const file of ['jobs-index.json', 'corpus-index.json', 'jobs-extended.json', 'descriptions']) {
    await cp(join(data, file), join(dir, file), { recursive: true });
  }
  client.hybrid = (await readdir(join(dir, 'assets'))).some(file => file.startsWith('explore-worker-'));
  client.server = await preview({ configFile: false, build: { outDir: dir },
    preview: { host: '127.0.0.1', port: 0 } });
}

async function measure(browser, client) {
  const origin = new URL(client.server.resolvedUrls.local[0]).origin;
  const page = await browser.newPage({ viewport: { width: 1440, height: 900 }, locale: 'en-US' });
  const errors = [];
  const counts = [];
  const times = {};
  page.on('pageerror', e => errors.push(e.message));
  await page.route('**/*', route => new URL(route.request().url()).origin === origin
    ? route.continue() : route.abort());
  try {
    let start = performance.now();
    await page.goto(origin);
    await page.waitForFunction(() => document.querySelector('#job-result-count')?.offsetHeight > 0);
    times.board = Math.round(performance.now() - start);
    counts.push(await page.locator('#job-result-count').innerText());
    const tasks = await page.evaluateHandle(() => {
      let longest = 0;
      const track = records => {
        for (const task of records) longest = Math.max(longest, task.duration);
      };
      const observer = new PerformanceObserver(list => track(list.getEntries()));
      observer.observe({ type: 'longtask' });
      return () => {
        track(observer.takeRecords());
        observer.disconnect();
        return Math.round(longest);
      };
    });
    start = performance.now();
    await page.getByRole('tab', { name: /^EXPLORE/ }).click();
    await page.waitForFunction(() => /^All postings, [1-9]/.test(
      document.querySelector('#explore-list:not([aria-busy=true])')?.getAttribute('aria-label')));
    times.explore = Math.round(performance.now() - start);
    times.longestTask = await tasks.evaluate(finish => finish());
    const count = page.locator('#explore-result-count');
    counts.push(await count.innerText());
    const changed = async action => {
      const before = counts.at(-1);
      const start = performance.now();
      await action();
      await page.waitForFunction(previous =>
        document.querySelector('#explore-list:not([aria-busy=true])') &&
        document.querySelector('#explore-result-count').innerText !== previous, before);
      const elapsed = Math.round(performance.now() - start);
      counts.push(await count.innerText());
      return elapsed;
    };
    const include = page.getByLabel('INCLUDE · any of', { exact: true });
    await include.fill('engineer');
    times.include = await changed(() => include.press('Enter'));
    if (client.hybrid) await page.locator('#explore-list[data-worker-ready=true]').waitFor();
    const exclude = page.getByLabel('EXCLUDE · none of', { exact: true });
    await exclude.fill('senior');
    times.exclude = await changed(() => exclude.press('Enter'));
    await page.getByRole('button', { name: 'Toggle TIER', exact: true }).click();
    const tier = page.getByRole('button', { name: /^curated \(/ });
    await tier.waitFor();
    times.facet = await changed(() => tier.click());
    const search = page.getByLabel('Search all postings');
    const samples = [];
    for (const term of ['software', 'data', 'system', 'software', 'data']) {
      samples.push(await changed(() => search.fill(term)));
    }
    times.search = median(samples);
    if (client.hybrid) assert.equal(await page.locator('#explore-list').getAttribute('data-engine'), 'wasm');
    assert.deepEqual(errors, []);
    client.timings.push(times);
    console.log(client.name, JSON.stringify(times));
    return counts;
  } finally {
    await page.close();
  }
}

const browser = await chromium.launch();
const workspace = await mkdtemp(join(tmpdir(), 'ngj-benchmark-'));
try {
  let expected;
  for (const [i, client] of clients.entries()) await stage(client, join(workspace, String(i)));
  for (let trial = 0; trial < 5; trial++) {
    for (let i = 0; i < clients.length; i++) {
      const counts = await measure(browser, clients[(trial + i) % clients.length]);
      expected ??= counts;
      assert.deepEqual(counts, expected, 'Job counts differed between runs');
    }
  }
  console.log('Chromium', browser.version(), '— median milliseconds, five runs —', expected.slice(0, 2));
  console.table(clients.map(({ name, timings }) => ({
    name, ...Object.fromEntries(Object.keys(timings[0]).map(key => [key, median(timings.map(t => t[key]))])),
  })));
} finally {
  await browser.close();
  for (const client of clients) await client.server?.close();
  await rm(workspace, { recursive: true, force: true });
}
