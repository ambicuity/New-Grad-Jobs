// Guides (Markdown → /guides/<slug>/) and the /about/ page (health.json → facts).
import { mkdir, mkdtemp, readdir, readFile, rm, writeFile } from 'node:fs/promises';
import { existsSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import { SECTION_ORDER, groupGuides, legalDisclaimerHtml, loadGuides, renderGuidePage, renderGuidesIndex } from '../scripts/seo/guides.mjs';
import { renderMarkdown } from '../scripts/seo/markdown.mjs';
import { aboutFacts, renderAboutPage } from '../scripts/seo/about.mjs';
import { generateSeo } from '../scripts/seo/generate.mjs';
import { PRERENDER_MARKER } from '../scripts/seo/render.mjs';
import { escapeHtml } from '../scripts/seo/text.mjs';
import { GUIDE_BOOT } from '../scripts/seo/guides-style.mjs';
import { CF_BEACON_TAG } from '../scripts/seo/web-analytics.mjs';
import { parseFrontMatter } from '../scripts/seo/markdown.mjs';

const SITE = 'https://jobs.example.test';
const quiet = { log: () => {}, warn: () => {} };
const ldBlocks = (html) => [...html.matchAll(/<script type="application\/ld\+json">([\s\S]*?)<\/script>/g)].map((m) => m[1]);
const GUIDE = '---\ntitle: Reading a posting <carefully>\ndescription: Levels & signals\nupdated: 2026-09-25\nsection: Understanding jobs\norder: 2\n---\n# Reading a posting\n\nSome **bold** text and a [link](../../jobs/).\n\n## Levels\n\n- I and II\n';

describe('published guide content', () => {
  it('uses supported Markdown, valid metadata and existing guide links', async () => {
    const dir = new URL('../content/guides/', import.meta.url);
    const names = (await readdir(dir)).filter((name) => name.endsWith('.md'));
    expect(names.length).toBeGreaterThan(0);
    const slugs = new Set(names.map((name) => name.slice(0, -3)));
    const issues = [];
    for (const name of names) {
      if (!/^[a-z0-9]+(?:-[a-z0-9]+)*\.md$/.test(name)) issues.push(`${name}: invalid guide slug`);
      const { meta, body } = parseFrontMatter(await readFile(new URL(name, dir), 'utf8'));
      for (const key of ['title', 'description', 'updated', 'section', 'order']) {
        if (!meta[key]) issues.push(`${name}: missing ${key}`);
      }
      if (!SECTION_ORDER.includes(meta.section)) issues.push(`${name}: unknown section`);
      if (!/^\d+$/.test(meta.order || '')) issues.push(`${name}: invalid order`);
      if (!/^\d{4}-\d{2}-\d{2}$/.test(meta.updated || '') || !Number.isFinite(Date.parse(meta.updated))
        || new Date(meta.updated).toISOString().slice(0, 10) !== meta.updated) {
        issues.push(`${name}: invalid updated date`);
      }
      // markdown.mjs supports pipe tables and headings up to ###, but no
      // fenced code. Anything more elaborate is rejected so the validator catches
      // accidental syntax that will silently disappear at build.
      if (/^\s*(?:`{3}|~{3}|#{4,}\s)/m.test(body)) issues.push(`${name}: unsupported Markdown`);
      // Headings now have slugified ids, so fragment links can resolve within
      // the same guide. Verify the target exists; reject otherwise.
      const headings = renderMarkdown(body).headings.map((h) => h.text);
      const slugifyHeading = (text) => text.normalize('NFKD').replace(/[\u0300-\u036f]/g, '').toLowerCase().replace(/[^a-z0-9]+/g, '-').replace(/^-+|-+$/g, '');
      const localIds = new Set(headings.map(slugifyHeading).filter(Boolean));
      for (const [, target] of body.matchAll(/\]\(([^\s)]+)\)/g)) {
        const url = new URL(target, `https://jobs.example.test/guides/${name.slice(0, -3)}/`);
        if (url.origin !== 'https://jobs.example.test' || !url.pathname.startsWith('/guides/')) continue;
        const slug = url.pathname.slice('/guides/'.length).replace(/\/$/, '');
        if (slug && !slugs.has(slug)) issues.push(`${name}: missing guide ${slug}`);
        if (url.hash) {
          const id = url.hash.slice(1);
          if (slug === name.slice(0, -3) && !localIds.has(id)) issues.push(`${name}: unknown fragment ${url.hash}`);
        }
      }
    }
    expect(issues).toEqual([]);
  });
});

describe('loadGuides', () => {
  let dir;
  beforeEach(async () => { dir = await mkdtemp(join(tmpdir(), 'ngj-guides-')); });
  afterEach(() => rm(dir, { recursive: true, force: true }));

  it('loads slug-named markdown files with a title, skipping the rest', async () => {
    await writeFile(join(dir, 'reading-a-posting.md'), GUIDE);
    await writeFile(join(dir, 'no-title.md'), '# Untitled\n');
    await writeFile(join(dir, 'Bad Name.md'), '---\ntitle: x\n---\n');
    await writeFile(join(dir, 'notes.txt'), 'ignored');
    const warnings = [];
    const guides = await loadGuides(dir, { warn: (m) => warnings.push(m) });
    expect(guides.map((g) => g.slug)).toEqual(['reading-a-posting']);
    expect(guides[0]).toMatchObject({ title: 'Reading a posting <carefully>', description: 'Levels & signals', updated: '2026-09-25', section: 'Understanding jobs', order: 2 });
    expect(guides[0].headings).toEqual([{ level: 1, text: 'Reading a posting' }, { level: 2, text: 'Levels' }]);
    expect(warnings.join('\n')).toMatch(/no title/);
    expect(warnings.join('\n')).toMatch(/bad slug/);
  });

  it('defaults section to empty and order to last when front matter omits them', async () => {
    await writeFile(join(dir, 'plain.md'), '---\ntitle: Plain\norder: x\n---\nbody\n');
    const [g] = await loadGuides(dir, quiet);
    expect(g).toMatchObject({ section: '', order: 999 });
  });

  it('returns nothing for a missing directory', async () => {
    expect(await loadGuides(join(dir, 'nope'), quiet)).toEqual([]);
  });
});

describe('guide rendering', () => {
  const guide = {
    slug: 'reading-a-posting', title: 'Reading a posting <carefully>', description: 'Levels & signals', updated: '2026-09-25',
    html: '<h1>x</h1>', headings: [],
  };
  const other = { ...guide, slug: 'visa-flags', title: 'Visa flags' };

  it('page has canonical, Article JSON-LD, escaped title, sibling links and only the guides script', () => {
    const html = renderGuidePage(guide, { siteUrl: SITE, siblings: [guide, other] });
    expect(html).toContain(`<link rel="canonical" href="${SITE}/guides/reading-a-posting/">`);
    expect(html).toContain(escapeHtml(guide.title));
    expect(html).not.toContain('<carefully>');
    const [ld] = ldBlocks(html).map((b) => JSON.parse(b));
    expect(ld).toMatchObject({ '@type': 'Article', headline: guide.title, dateModified: '2026-09-25', url: `${SITE}/guides/reading-a-posting/` });
    expect(html).toContain('href="../../guides/visa-flags/"');
    expect(html).not.toContain('href="../../guides/reading-a-posting/"');
    expect(html.match(/<script\b/gi)).toHaveLength(2); // JSON-LD and the hash-authorized guide bootstrap
    expect(html).toContain(`<script type="module">${GUIDE_BOOT}</script>`);
    expect(GUIDE_BOOT).toContain('../guides.js');
    expect(html).toContain('Updated <time datetime="2026-09-25">2026-09-25</time>');
  });

  it('groups guides by section in SECTION_ORDER, ordered by order then title, unknown sections last', () => {
    const g = (slug, section, order, title = slug) => ({ slug, title, section, order, description: '', updated: '', html: '', headings: [] });
    const groups = groupGuides([
      g('b', 'Offers', 2), g('a', 'Offers', 1), g('z', 'Getting started', 999, 'Zed'), g('y', 'Getting started', 999, 'Alpha'),
      g('q', '', 999), g('w', 'Nope', 1),
    ]);
    expect(groups.map((s) => s.name)).toEqual(['Getting started', 'Offers', 'More']);
    expect(groups[0].guides.map((x) => x.slug)).toEqual(['y', 'z']);
    expect(groups[1].guides.map((x) => x.slug)).toEqual(['a', 'b']);
    expect(groups[2].guides.map((x) => x.slug)).toEqual(['w', 'q']);
    expect(groupGuides([])).toEqual([]);
    expect(SECTION_ORDER[0]).toBe('Getting started');
  });

  it('a guide page lists only its own section when it has one', () => {
    const inOffers = { ...guide, slug: 'offers-a', section: 'Offers', order: 1 };
    const inOffers2 = { ...guide, slug: 'offers-b', title: 'Offers B', section: 'Offers', order: 2 };
    const html = renderGuidePage(inOffers, { siteUrl: SITE, siblings: [inOffers, inOffers2, other] });
    expect(html).toContain('MORE IN OFFERS');
    expect(html).toContain('href="../../guides/offers-b/"');
    expect(html).not.toContain('href="../../guides/visa-flags/"');
  });

  it('index lists every guide with its description under section headings', () => {
    const html = renderGuidesIndex([guide, other], { siteUrl: SITE });
    expect(html).toContain(`<link rel="canonical" href="${SITE}/guides/">`);
    expect(html).toContain('href="../guides/reading-a-posting/"');
    expect(html).toContain('Levels &amp; signals');
    expect(html).toContain('href="../guides/visa-flags/"');
    expect(html).toContain('<h2>MORE <span');
    const grouped = renderGuidesIndex([{ ...guide, section: 'Offers' }, other], { siteUrl: SITE });
    expect(grouped.indexOf('<h2>OFFERS <span')).toBeLessThan(grouped.indexOf('<h2>MORE <span'));
  });
});

describe('legal disclaimer footer', () => {
  it('renders a note with a strong disclaimer and the official source list', () => {
    const html = legalDisclaimerHtml();
    expect(html).toContain('<aside class="legal-notice"');
    expect(html).toContain('<strong>Important:</strong>');
    expect(html).toContain('educational information, not legal advice');
    expect(html).toContain('https://www.uscis.gov/');
    expect(html).toContain('https://www.bls.gov/');
    expect(html).toContain('https://studyinthestates.dhs.gov/');
  });

  it('appends the footer to International-students guides and only that section', () => {
    const sample = { slug: 'reading-a-posting', title: 'Reading a posting', description: 'd', updated: '2026-09-25', html: '<h1>x</h1>', headings: [] };
    const immigration = { ...sample, slug: 'opt-and-stem-opt', section: 'International students' };
    const offer = { ...sample, slug: 'evaluating-an-offer', section: 'Offers' };
    const immigrationHtml = renderGuidePage(immigration, { siteUrl: SITE, siblings: [immigration, offer] });
    const offerHtml = renderGuidePage(offer, { siteUrl: SITE, siblings: [immigration, offer] });
    expect(immigrationHtml).toContain('<aside class="legal-notice"');
    expect(immigrationHtml).toContain('USCIS');
    expect(offerHtml).not.toContain('<aside class="legal-notice"');
    // The disclaimer sits inside the article body, not in the CSS.
    expect(immigrationHtml.indexOf('<aside class="legal-notice"')).toBeGreaterThan(immigrationHtml.indexOf('<article'));
    expect(immigrationHtml.indexOf('<aside class="legal-notice"')).toBeLessThan(immigrationHtml.indexOf('</article>'));
  });
});

describe('aboutFacts / renderAboutPage', () => {
  const health = {
    status: 'ok', last_run: '2026-09-25T17:32:40Z', total_jobs: 2064, configured_company_apis: 272, enabled_sources: 5,
    active_hiring_companies: 290, run_duration_seconds: 151.7, url_safety_blocked: 0, near_miss_jobs: 812, corpus_jobs: 53733,
    source_counts: { greenhouse: 19805, workday: 16941 },
    sources: {
      greenhouse: { raw_count: 19805, configured_units: 136, status: 'ok', errors: { failed_companies: [] } },
      workday: { raw_count: 23358, configured_units: 59, status: 'ok', errors: { failed_companies: ['Autodesk <x>'] } },
    },
  };

  it('derives every figure from health.json and the generated data', () => {
    const facts = aboutFacts(health, { totalJobs: 1847, generatedAt: new Date('2026-09-25T17:32:40.261Z') });
    expect(facts).toMatchObject({
      totalJobs: '1,847', generatedAt: '2026-09-25T17:32:40Z', status: 'ok', configuredCompanyApis: '272',
      activeHiringCompanies: '290', enabledSources: '5', runDurationSeconds: '151.7', urlSafetyBlocked: '0', nearMissJobs: '812', corpusJobs: '53,733',
    });
    expect(facts.rows.map((r) => [r.label, r.raw, r.configured, r.status, r.failed])).toEqual([
      ['Greenhouse', '19,805', '136', 'ok', []],
      ['Workday', '23,358', '59', 'ok', ['Autodesk <x>']],
    ]);
  });

  it('never invents a number when health.json is missing or partial', () => {
    const facts = aboutFacts(null, { totalJobs: 3, generatedAt: null });
    expect(facts).toMatchObject({ totalJobs: '3', generatedAt: '', configuredCompanyApis: null, rows: [] });
    const html = renderAboutPage(facts, { siteUrl: SITE });
    expect(html).toContain('not reported');
    expect(html).not.toMatch(/\b200\+|\b300\+/);
  });

  it('renders the source table with escaping and the data links', () => {
    const html = renderAboutPage(aboutFacts(health, { totalJobs: 1847, generatedAt: null }), { siteUrl: SITE });
    expect(html).toContain(`<link rel="canonical" href="${SITE}/about/">`);
    expect(html).toContain('<td>Workday</td><td>23,358</td><td>59</td><td>ok</td><td>Autodesk &lt;x&gt;</td>');
    expect(html).toContain('href="../jobs.json"');
    expect(html).toContain('href="../health.json"');
    expect(html.match(/<script\b[^>]*>/gi)).toEqual([CF_BEACON_TAG.replace('</script>', '')]);
  });
});

describe('generateSeo writes guides, about and closed-job pages', () => {
  let root;
  let publicDir;
  let distDir;
  let guidesDir;
  beforeEach(async () => {
    root = await mkdtemp(join(tmpdir(), 'ngj-seo-extra-'));
    publicDir = join(root, 'public');
    distDir = join(root, 'dist');
    guidesDir = join(root, 'guides');
    await mkdir(publicDir, { recursive: true });
    await mkdir(distDir, { recursive: true });
    await mkdir(guidesDir, { recursive: true });
    await writeFile(join(distDir, 'index.html'), `<html><body><div id="root">${PRERENDER_MARKER}</div></body></html>`);
    await writeFile(join(guidesDir, 'reading-a-posting.md'), GUIDE);
  });
  afterEach(() => rm(root, { recursive: true, force: true }));

  const JOB = {
    job_id: 'job_open01', company: 'Acme', title: 'Software Engineer, New Grad', location: 'Austin, TX',
    url: 'https://boards.example.com/acme/1', posted_at: '2026-09-20T10:00:00Z', category: { id: 'software_engineering', name: 'Software Engineering' },
  };

  it('with data: about + guides in the sitemap, closed job gets a noindex page outside the sitemap', async () => {
    const jobs = [JOB, { ...JOB, job_id: 'job_closed1', is_closed: true, title: 'Gone Role' }];
    await writeFile(join(publicDir, 'jobs.json'), JSON.stringify({ meta: { generated_at: '2026-09-25T12:00:00Z' }, jobs }));
    await writeFile(join(publicDir, 'health.json'), JSON.stringify({ status: 'ok', configured_company_apis: 272 }));

    const stats = await generateSeo({ publicDir, distDir, siteUrl: SITE, guidesDir, log: quiet });

    expect(stats).toMatchObject({ jobPages: 1, closedPages: 1, guidePages: 1, aboutPage: true });
    // home + landing (hub, swe, new-this-week) + about + sponsor + guides index + 1 guide + 1 open job
    expect(stats.sitemapUrls).toBe(1 + stats.landingPages + 2 + 2 + 1);
    const sitemap = await readFile(join(distDir, 'sitemap.xml'), 'utf8');
    expect(sitemap).toContain(`<loc>${SITE}/about/</loc>`);
    expect(sitemap).toContain(`<loc>${SITE}/guides/reading-a-posting/</loc>`);
    expect(sitemap).not.toContain('job_closed1');

    const closed = await readFile(join(distDir, 'job', 'job_closed1', 'index.html'), 'utf8');
    expect(closed).toContain('<meta name="robots" content="noindex">');
    expect(closed).toContain('marked CLOSED');
    expect(closed).toContain('VIEW CLOSED LISTING');
    expect(closed).not.toContain('application/ld+json');
    const open = await readFile(join(distDir, 'job', 'job_open01', 'index.html'), 'utf8');
    expect(open).toContain('confirmed open at the employer on 2026-09-25');
    expect(open).not.toContain('noindex');

    const about = await readFile(join(distDir, 'about', 'index.html'), 'utf8');
    expect(about).toContain('<dt>open roles</dt><dd>1</dd>');
    expect(about).toContain('272');
    expect(existsSync(join(distDir, 'guides', 'index.html'))).toBe(true);
    const script = await readFile(join(distDir, 'guides', 'guides.js'), 'utf8');
    expect(script).toContain("from './saved.js'");
    expect(await readFile(join(distDir, 'guides', 'saved.js'), 'utf8')).toContain('export function loadSavedIds');
    const index = await readFile(join(distDir, 'index.html'), 'utf8');
    expect(index).toContain('href="./guides/"');
    expect(index).toContain('href="./about/"');
    const hub = await readFile(join(distDir, 'jobs', 'index.html'), 'utf8');
    expect(hub).toContain('href="../guides/reading-a-posting/"');
  });

  it('without data: guides are still written and listed', async () => {
    const stats = await generateSeo({ publicDir, distDir, siteUrl: SITE, guidesDir, log: quiet });
    expect(stats).toMatchObject({ jobPages: 0, guidePages: 1, aboutPage: false, sitemapUrls: 3 });
    expect(existsSync(join(distDir, 'guides', 'reading-a-posting', 'index.html'))).toBe(true);
    expect(existsSync(join(distDir, 'about'))).toBe(false);
  });
});
