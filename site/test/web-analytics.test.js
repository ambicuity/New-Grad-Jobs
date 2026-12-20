// Cloudflare Web Analytics: one beacon on every HTML page, and every CSP allows
// exactly the beacon's two origins (script + report endpoint) and nothing else new.
import { mkdir, mkdtemp, readFile, readdir, rm, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { afterAll, beforeAll, describe, expect, it } from 'vitest';
import {
  CF_BEACON_REPORT_ORIGIN, CF_BEACON_SRC, CF_BEACON_TAG, CF_BEACON_TOKEN, injectBeacon,
} from '../scripts/seo/web-analytics.mjs';
import { JOB_PAGE_CSP, PRERENDER_MARKER } from '../scripts/seo/render.mjs';
import { GUIDE_PAGE_CSP } from '../scripts/seo/guides-style.mjs';
import { APP_CSP, ngjSeo } from '../scripts/seo/vite-plugin.mjs';
import { generateSeo } from '../scripts/seo/generate.mjs';

const directive = (csp, name) => (csp.split('; ').find((d) => d.startsWith(`${name} `)) || '').split(' ').slice(1);
const beaconCount = (html) => html.split(`src="${CF_BEACON_SRC}"`).length - 1;

describe('beacon tag', () => {
  it('is the dashboard snippet: a module script with the site token as JSON', () => {
    expect(CF_BEACON_TOKEN).toMatch(/^[0-9a-f]{32}$/);
    expect(CF_BEACON_SRC).toBe('https://static.cloudflareinsights.com/beacon.min.js');
    const m = CF_BEACON_TAG.match(/^<script type="module" src="([^"]+)" data-cf-beacon='([^']+)'><\/script>$/);
    expect(m).not.toBeNull();
    expect(m[1]).toBe(CF_BEACON_SRC);
    expect(JSON.parse(m[2])).toEqual({ token: CF_BEACON_TOKEN });
  });

  it('injectBeacon inserts before the last </body>, once', () => {
    const html = '<html><body><p>a</p><!-- </body> in a comment --></body></html>';
    const out = injectBeacon(html);
    expect(out).toBe(`<html><body><p>a</p><!-- </body> in a comment -->${CF_BEACON_TAG}\n</body></html>`);
    expect(injectBeacon(out)).toBe(out);
  });

  it('injectBeacon still inserts when the URL appears only in the CSP meta', () => {
    const html = `<head><meta http-equiv="Content-Security-Policy" content="script-src ${CF_BEACON_SRC}"></head><body></body>`;
    expect(beaconCount(injectBeacon(html))).toBe(1);
  });

  it('injectBeacon refuses HTML with no </body>', () => {
    expect(() => injectBeacon('<p>fragment</p>')).toThrow(/no <\/body>/);
  });
});

describe('content security policies', () => {
  const cases = [
    ['app', APP_CSP, ["'self'", 'https://gc.zgo.at'], ["'self'", 'https://api.github.com', 'https://*.goatcounter.com']],
    ['static pages', JOB_PAGE_CSP, [], ["'self'"]],
  ];
  it('allows the exact beacon file, not the host, so an auto-injected /beacon.min.js/v<hash> is blocked', () => {
    for (const csp of [...cases.map((row) => row[1]), GUIDE_PAGE_CSP]) {
      const sources = directive(csp, 'script-src');
      expect(sources).toContain('https://static.cloudflareinsights.com/beacon.min.js');
      expect(sources.filter((s) => s.includes('cloudflareinsights'))).toEqual([CF_BEACON_SRC]);
      expect(CF_BEACON_SRC.endsWith('/')).toBe(false);
    }
  });
  it('limits AdSense to guides and preserves analytics reporting', () => {
    expect(directive(GUIDE_PAGE_CSP, 'script-src')).toContain('https://pagead2.googlesyndication.com');
    expect(directive(GUIDE_PAGE_CSP, 'connect-src')).toContain(CF_BEACON_REPORT_ORIGIN);
    for (const [, csp] of cases) expect(csp).not.toMatch(/googlesyndication|doubleclick/);
  });
  for (const [name, csp, scripts, connects] of cases) {
    it(`${name}: adds only the beacon origins to script-src and connect-src`, () => {
      expect(directive(csp, 'script-src')).toEqual([...scripts, CF_BEACON_SRC]);
      expect(directive(csp, 'connect-src')).toEqual([...connects, CF_BEACON_REPORT_ORIGIN]);
      expect(csp).not.toMatch(/script-src[^;]*unsafe-(inline|eval)/);
    });
  }
});

describe('vite plugin', () => {
  it('adds the CSP and the beacon to the built index.html', () => {
    const { handler } = ngjSeo().transformIndexHtml;
    const out = handler('<html><head>\n  <meta charset="UTF-8">\n</head><body><div id="root"></div></body></html>');
    expect(out).toContain('http-equiv="Content-Security-Policy"');
    expect(beaconCount(out)).toBe(1);
    expect(out.indexOf(CF_BEACON_TAG)).toBeLessThan(out.indexOf('</body>'));
  });
});

async function htmlFiles(dir) {
  const out = [];
  for (const e of await readdir(dir, { withFileTypes: true })) {
    const p = join(dir, e.name);
    if (e.isDirectory()) out.push(...await htmlFiles(p));
    else if (e.name.endsWith('.html')) out.push(p);
  }
  return out;
}

describe('generateSeo output', () => {
  let root;
  let distDir;
  const quiet = { log: () => {}, warn: () => {} };
  const site = resolve(__dirname, '..');

  beforeAll(async () => {
    root = await mkdtemp(join(tmpdir(), 'ngj-cf-beacon-'));
    distDir = join(root, 'dist');
    await mkdir(distDir, { recursive: true });
    const { handler } = ngjSeo().transformIndexHtml;
    await writeFile(join(distDir, 'index.html'), handler(`<html><head><meta charset="UTF-8"></head><body><div id="root">${PRERENDER_MARKER}</div></body></html>`));
    await generateSeo({
      publicDir: join(site, 'test', 'fixtures'),
      distDir,
      siteUrl: 'https://jobs.example.test',
      guidesDir: join(site, 'content', 'guides'),
      legalDir: join(site, 'content', 'legal'),
      log: quiet,
    });
  });
  afterAll(() => rm(root, { recursive: true, force: true }));

  it('every page type carries exactly one beacon, before </body>', async () => {
    const files = await htmlFiles(distDir);
    const rel = files.map((f) => f.slice(distDir.length + 1));
    // Every generator is represented: board, job, landing hub + page, guides index + guide, policy, about.
    for (const expected of ['index.html', 'jobs/index.html', 'guides/index.html', 'privacy/index.html', 'about/index.html']) {
      expect(rel).toContain(expected);
    }
    expect(rel.some((r) => r.startsWith('job/'))).toBe(true);
    expect(rel.some((r) => /^jobs\/[^/]+\/index\.html$/.test(r))).toBe(true);
    expect(rel.some((r) => /^guides\/[^/]+\/index\.html$/.test(r))).toBe(true);
    for (const f of files) {
      const html = await readFile(f, 'utf8');
      expect(beaconCount(html), f).toBe(1);
      const beacon = html.includes('data-ngj-guides=') ? `beacon.src="${CF_BEACON_SRC}"` : CF_BEACON_TAG;
      expect(html.indexOf(beacon), f).toBeGreaterThanOrEqual(0);
      expect(html.indexOf(beacon), f).toBeLessThan(html.lastIndexOf('</body>'));
      const csp = html.match(/http-equiv="Content-Security-Policy" content="([^"]+)"/)[1].replace(/&#39;/g, "'").replace(/&quot;/g, '"');
      expect(directive(csp, 'script-src'), f).toContain(CF_BEACON_SRC);
      expect(directive(csp, 'connect-src'), f).toContain(CF_BEACON_REPORT_ORIGIN);
    }
  });
});
