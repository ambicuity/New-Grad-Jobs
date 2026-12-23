// Compare actual on-disk native output with the site's renderers. JSON object order is immaterial.
import { execFileSync } from 'node:child_process';
import { existsSync, mkdtempSync, readFileSync, readdirSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { brotliDecompressSync } from 'node:zlib';
import { BROTLI_DATA_FILES } from '../site/scripts/seo/compress.mjs';
import { PUBLIC_DATA } from '../site/scripts/public-data.mjs';
import { APP_CSP } from '../site/scripts/seo/vite-plugin.mjs';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { isDeepStrictEqual } from 'node:util';
import { loadJobs, DEFAULT_PRERENDER_LIMIT } from '../site/scripts/seo/generate.mjs';
import { parsePostedAt, buildJobPosting } from '../site/scripts/seo/jobposting.mjs';
import { renderJobPage, jobPageUrl, renderRobots, renderPrerenderList, renderSitemap } from '../site/scripts/seo/render.mjs';
import { descriptionShard, lookupDescription } from '../site/src/lib/descriptions.js';

import { buildLandingPages, renderLandingPage, renderLandingHub } from '../site/scripts/seo/landing.mjs';
import { loadLegalPages, legalPath, legalMarkdown, renderLegalPage } from '../site/scripts/seo/legal.mjs';
import { ABOUT_PATH, aboutFacts, renderAboutPage } from '../site/scripts/seo/about.mjs';
import { reachFacts } from '../site/scripts/seo/reach.mjs';
import { SPONSOR_PATH, renderSponsorPage } from '../site/scripts/seo/sponsor.mjs';
import { renderLlmsTxt } from '../site/scripts/seo/llms.mjs';
import { groupGuides, guidePath, GUIDES_ROOT, loadGuides, renderGuidePage, renderGuidesIndex, guideMarkdown } from '../site/scripts/seo/guides.mjs';

const guides = await loadGuides(fileURLToPath(new URL('../site/content/guides', import.meta.url)));
const legal = await loadLegalPages(fileURLToPath(new URL('../site/content/legal', import.meta.url)));
const input = process.argv[2];
const site = (process.env.NGJ_SITE_URL || 'https://jobs.riteshrana.engineer').replace(/\/+$/, '');
const data = await loadJobs(input);
if (!data) throw Error('Missing job data');
// --built checks the artifact in place. Only a directory created here may be removed.
const built = process.argv.includes('--built');
const scratch = built ? null : mkdtempSync(join(tmpdir(), 'ngj-pages-'));
const out = built ? input : join(scratch, 'preview');
const shards = new Map();
let errors = 0;
function verifyHybrid() {
  for (const name of ['README.md', 'market-history.json', 'raw_source_counts.json']) {
    if (existsSync(join(out, name))) throw Error('Unexpected scraper state in the site: ' + name);
  }
  for (const folder of ['descriptions', 'feeds']) {
    const dir = join(out, folder);
    if (!existsSync(dir)) continue;
    for (const entry of readdirSync(dir, { withFileTypes: true })) {
      const name = folder + '/' + entry.name;
      if (!entry.isFile() || !PUBLIC_DATA.includes(name)) throw Error('Unexpected data file in the site: ' + name);
    }
  }
  const read = name => readFileSync(join(out, name), 'utf8');
  const html = read('index.html');
  const script = html.match(/src="\.\/assets\/(index-[\w-]+\.js)"/)?.[1];
  const worker = script && read('assets/' + script).match(/explore-worker-[\w-]+\.js/)?.[0];
  const wasm = worker && read('assets/' + worker).match(/ngj_core_bg-[\w-]+\.wasm/)?.[0];
  if (!wasm || !WebAssembly.validate(readFileSync(join(out, 'assets', wasm)))) {
    throw Error('The hybrid Explore worker must link to a valid WebAssembly module');
  }
  if (!html.includes(`<meta http-equiv="Content-Security-Policy" content="${APP_CSP}">`)) {
    throw Error('Hybrid site must preserve the standard homepage CSP');
  }
  if (!read('third-party-licenses.txt').includes('WebAssembly dependencies') || !read('rust-library-notices.txt').trim()) {
    throw Error('Missing Rust license notices');
  }
  if (!Array.isArray(JSON.parse(read('contributors.json'))?.contributors)) {
    throw Error('Missing contributor list');
  }
  console.log('Hybrid entry point, Explore worker, WebAssembly, CSP, contributors and Rust notices verified');
}
function compare(name, actual, expected) {
  if (actual === expected || isDeepStrictEqual(actual, expected)) return;
  if (++errors > 5) return;
  if (typeof actual === 'string' && typeof expected === 'string') {
    let i = 0;
    while (actual[i] === expected[i]) i++;
    console.error(name, i, JSON.stringify(actual.slice(i,i+65)), JSON.stringify(expected.slice(i,i+65)));
  } else {
    console.error(name, Object.keys({...actual, ...expected}).filter(k => !isDeepStrictEqual(actual?.[k], expected?.[k])));
  }
}
try {
  if (!built) {
    const profile = process.argv.includes('--debug') ? 'debug' : 'release';
    execFileSync(fileURLToPath(new URL('./target/' + profile + '/ngj', import.meta.url)), ['seo', input, out],
      {env:{...process.env, NGJ_SITE_URL:site}, stdio:'inherit'});
  } else {
    if (process.argv.includes('--hybrid')) verifyHybrid();
    compare('custom domain', readFileSync(join(out, 'CNAME'), 'utf8'),
      readFileSync(new URL('../site/public/CNAME', import.meta.url), 'utf8'));
    for (const name of BROTLI_DATA_FILES) {
      const compressed = readFileSync(join(out, name + '.br'));
      compare(name + '.br round trip', brotliDecompressSync(compressed).equals(readFileSync(join(out, name))), true);
    }
  }
  const entries = data.jobs.map(job => ({job, posted:parsePostedAt(job.posted_at)}));
  entries.sort((a,b) => (b.posted?.getTime() || 0) - (a.posted?.getTime() || 0));
  const generatedAt = parsePostedAt(data.meta.generated_at) || entries[0]?.posted || null;
  const read = name => readFileSync(join(out, name), 'utf8');
  const { hub, pages } = buildLandingPages(entries, {generatedAt});
  const extra = (hub ? [hub, ...pages] : []).map(p => ({loc:site+'/'+p.path, lastmod:generatedAt}));
  const landingCount = extra.length;
  if (entries.length) {
    const optionalData = name => {
      try { return JSON.parse(readFileSync(join(input,name),'utf8')); }
      catch (e) { if (e.code !== 'ENOENT') throw e; return null; }
    };
    const facts = aboutFacts(optionalData('health.json'), {totalJobs:entries.length, generatedAt});
    compare('about',read('about/index.html'),renderAboutPage(facts,{siteUrl:site}));
    const reach = reachFacts(optionalData('reach.json'));
    compare('sponsor',read('sponsor/index.html'),renderSponsorPage({...facts,reach},{siteUrl:site}));
    for (const path of [ABOUT_PATH, SPONSOR_PATH]) extra.push({loc:site+'/'+path,lastmod:generatedAt});
  }
  for (const p of legal) extra.push({loc:site+'/'+legalPath(p.slug), lastmod:new Date(p.updated+'T00:00:00Z')});
  if (guides.length) {
    extra.push({loc:site+'/'+GUIDES_ROOT+'/'});
    for (const g of guides) extra.push({loc:site+'/'+guidePath(g.slug)});
  }
  const categories = pages.filter(p => p.kind === 'category')
    .map(p => ({path:p.path,name:p.name,count:p.entries.length})).sort((a,b) => b.count-a.count);
  const llms = renderLlmsTxt({siteUrl:site,generatedAt,totalJobs:entries.length,
    guides:groupGuides(guides).flatMap(s => s.guides),legal,categories});
  compare('llms.txt',read('llms.txt'),llms);
  const browse = pages.filter(p => ['category','remote','visa','new'].includes(p.kind))
    .map(p => ({path:p.path, label:p.name, count:p.entries.length}));
  if (hub) compare('hub', read('jobs/index.html'), renderLandingHub(hub, {siteUrl:site,generatedAt,totalJobs:entries.length,guides}));
  const schema = /<script type="application\/ld\+json">(.*?)<\/script>/s;
  for (const p of legal) {
    compare(p.slug,read(legalPath(p.slug)+'index.html'),renderLegalPage(p,{siteUrl:site,siblings:legal}));
    compare(p.slug+'.md',read(legalPath(p.slug)+'index.md'),legalMarkdown(p));
  }
  for (const g of guides) {
    const actual = read(guidePath(g.slug)+'index.html');
    const expected = renderGuidePage(g,{siteUrl:site,siblings:guides});
    compare(g.slug,actual.replace(schema,''),expected.replace(schema,''));
    compare(g.slug,JSON.parse(actual.match(schema)[1]),JSON.parse(expected.match(schema)[1]));
    compare(g.slug+'.md',read(guidePath(g.slug)+'index.md'),guideMarkdown(g));
  }
  compare('guide index',read('guides/index.html'),renderGuidesIndex(guides,{siteUrl:site}));
  for (const [output,source] of [['guides.js','guides-client.js'],['saved.js','saved.js']]) {
    compare(output,read('guides/'+output),readFileSync(new URL('../site/src/lib/'+source,import.meta.url),'utf8'));
  }
  for (const page of pages) {
    const actual = read(page.path+'index.html');
    const expected = renderLandingPage(page,{siteUrl:site,generatedAt,siblings:pages});
    compare(page.path,actual.replace(schema,''),expected.replace(schema,''));
    compare(page.path,JSON.parse(actual.match(schema)[1]),JSON.parse(expected.match(schema)[1]));
  }
  compare('sitemap', read('sitemap.xml'), renderSitemap(site, generatedAt, entries, extra));
  compare('robots', read('robots.txt'), renderRobots(site));
  const listing = renderPrerenderList(entries.slice(0,DEFAULT_PRERENDER_LIMIT), entries.length, browse);
  if (built) compare('homepage list', Boolean(listing) && read('index.html').includes(listing), true);
  else compare('list', read('prerender.html'), listing);
  compare('page count', readdirSync(join(out,'job')).length, entries.length + data.closed.length);
  for (const job of [...data.jobs,...data.closed]) {
    const id = job.job_id;
    const key = descriptionShard(id);
    if (key && !shards.has(key)) {
      try { shards.set(key, JSON.parse(readFileSync(join(input,'descriptions',key+'.json'),'utf8'))); }
      catch (e) { if (e.code !== 'ENOENT') throw e; shards.set(key,null); }
    }
    const description = lookupDescription(shards.get(key),id) || job.description || '';
    const closed = !!job.is_closed;
    const posting = closed ? null : buildJobPosting(job, description, jobPageUrl(site,id)).posting;
    const expected = renderJobPage({job,description,posted:parsePostedAt(job.posted_at),posting,siteUrl:site,generatedAt,closed});
    const actual = read(join('job',id,'index.html'));
    compare(id,actual.replace(schema,''),expected.replace(schema,''));
    compare(id,JSON.parse(actual.match(schema)?.[1] ?? 'null'),posting ?? null);
  }
  if (errors) throw Error(errors + ' SEO differences');
  console.log(legal.length+' policies, '+guides.length+' guides, '+landingCount+' landing pages, '+entries.length+' open and '+data.closed.length+' closed pages, JSON-LD, full sitemap, llms.txt, robots and list agree');
} finally {
  if (scratch) rmSync(scratch, { recursive: true, force: true });
}
