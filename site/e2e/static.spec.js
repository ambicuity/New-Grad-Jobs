// Build output outside the SPA: per-job static pages, CSP, hermetic analytics.
import { test, expect } from './support/test.js';
import { FIXTURE, expectResults, expectSelected, jobList, openBoard } from './support/app.js';

const BEACON_SRC = 'https://static.cloudflareinsights.com/beacon.min.js';
const BEACON = `script[src="${BEACON_SRC}"]`;

test.describe('per-job static page', () => {
  test('renders the job with parseable JobPosting JSON-LD and only the analytics beacon', async ({ page }) => {
    const res = await page.goto(`/job/${FIXTURE.first}/`);
    expect(res.status()).toBe(200);

    await expect(page.getByRole('heading', { level: 1 })).toHaveText(FIXTURE.firstTitle);
    const apply = page.getByRole('link', { name: /^APPLY ON EMPLOYER SITE/ });
    await expect(apply).toHaveAttribute('href', FIXTURE.firstUrl);

    const blocks = page.locator('script[type="application/ld+json"]');
    await expect(blocks).toHaveCount(1);
    const data = JSON.parse(await blocks.textContent());
    expect(data['@context']).toMatch(/^https:\/\/schema\.org\/?$/);
    expect(data['@type']).toBe('JobPosting');
    expect(data.title).toBe(FIXTURE.firstTitle);
    expect(data.hiringOrganization.name).toBe('Palantir');
    expect(data.datePosted).toMatch(/^2026-09-24/);
    // The only script is Cloudflare's analytics beacon; the CSP allows nothing else.
    await expect(page.locator(BEACON)).toHaveCount(1);
    await expect(page.locator('script[type="module"]:not([src])')).toHaveCount(0);
    await expect(page.locator('meta[http-equiv="Content-Security-Policy"]')).toHaveAttribute('content', /default-src 'none'/);
  });

  test('OPEN IN JOB BOARD lands on the board with that job selected', async ({ page }) => {
    await page.goto(`/job/${FIXTURE.first}/`);

    await page.getByRole('link', { name: 'OPEN IN JOB BOARD' }).click();

    await expect(jobList(page)).toBeVisible();
    await expectSelected(page, FIXTURE.first);
  });
});

test.describe('landing pages', () => {
  test('category page lists real jobs with ItemList JSON-LD and only the analytics beacon', async ({ page }) => {
    const res = await page.goto('/jobs/software-engineering/');
    expect(res.status()).toBe(200);

    await expect(page.getByRole('heading', { level: 1 })).toHaveText('New grad Software Engineering jobs');
    const blocks = page.locator('script[type="application/ld+json"]');
    await expect(blocks).toHaveCount(1);
    const data = JSON.parse(await blocks.textContent());
    expect(data['@type']).toBe('ItemList');
    expect(data.numberOfItems).toBeGreaterThan(0);
    expect(data.itemListElement[0].url).toMatch(/\/job\/job_[0-9a-f]+\/$/);
    await expect(page.locator('script[type="module"]:not([src])')).toHaveCount(0);
    await expect(page.locator(BEACON)).toHaveCount(1);
    await expect(page.locator('meta[http-equiv="Content-Security-Policy"]')).toHaveAttribute('content', /default-src 'none'/);
    // The first listed job links to its own static page.
    await page.getByRole('list').getByRole('link').first().click();
    await expect(page.getByRole('heading', { level: 1 })).toHaveText(FIXTURE.firstTitle);
  });

  test('OPEN IN JOB BOARD applies the matching filter on the board', async ({ page }) => {
    await page.goto('/jobs/remote/');

    await page.getByRole('link', { name: 'OPEN IN JOB BOARD' }).click();

    await expect(jobList(page)).toBeVisible();
    await expect(page).toHaveURL(/[?&]remote=remote/);
    await expectResults(page, FIXTURE.remoteJobs);
  });

  test('hub links every landing page with a live count', async ({ page }) => {
    await page.goto('/jobs/');

    await expect(page.getByRole('heading', { level: 1 })).toHaveText('Browse new grad jobs');
    const swe = page.getByRole('link', { name: 'Software Engineering', exact: true });
    await expect(swe).toHaveAttribute('href', '../jobs/software-engineering/');
    await expect(page.getByRole('link', { name: 'Remote', exact: true })).toBeVisible();
    await expect(page.locator('main')).toContainText(`${FIXTURE.remoteJobs} open`);
  });
});

test.describe('guides and about', () => {
  test('a guide renders as an article with Article JSON-LD and only the same-origin guides script and the analytics beacon', async ({ page }) => {
    const res = await page.goto('/guides/reading-a-new-grad-posting/');
    expect(res.status()).toBe(200);
    await expect(page.getByRole('heading', { level: 1 })).toHaveText('Reading a new grad job posting');
    const blocks = page.locator('script[type="application/ld+json"]');
    await expect(blocks).toHaveCount(1);
    expect(JSON.parse(await blocks.textContent())['@type']).toBe('Article');
    await expect(page.locator('script[type="module"]:not([src])')).toHaveCount(1);
    await expect(page.locator('script[type="module"][src="../guides.js"]')).toHaveCount(1);
    await expect(page.locator('[data-guide-tools]')).toBeVisible();
    await expect(page.locator(BEACON)).toHaveCount(1);
  });

  test('the about page reports this run from health.json', async ({ page }) => {
    await page.goto('/about/');
    await expect(page.getByRole('heading', { level: 1 })).toHaveText('How this board works');
    await expect(page.locator('main')).toContainText(`open roles`);
    await expect(page.locator('main')).toContainText(String(FIXTURE.total - 1));
  });
});

test.describe('data compression', () => {
  test('the board loads its index as Brotli when the browser decodes it, else as the gzip json', async ({ page }) => {
    const urls = [];
    page.on('response', (r) => { if (/jobs-index\.json(\.br)?$/.test(r.url()) && r.status() === 200) urls.push(r.url()); });
    await openBoard(page);
    const br = urls.some((u) => u.endsWith('.br'));
    const json = urls.some((u) => u.endsWith('.json'));
    expect(br || json).toBe(true);
    if (br) expect(json).toBe(false); // no double download
  });
});

test.describe('security policy and analytics', () => {
  test('the app ships a CSP meta and loads without violations', async ({ page }) => {
    const wasm = [];
    page.on('request', request => {
      if (new URL(request.url()).pathname.endsWith('.wasm')) wasm.push(request.url());
    });
    await openBoard(page);

    const csp = page.locator('meta[http-equiv="Content-Security-Policy"]');
    await expect(csp).toHaveAttribute('content', /script-src 'self' https:\/\/gc\.zgo\.at https:\/\/static\.cloudflareinsights\.com/);
    await expect(csp).toHaveAttribute('content', /object-src 'none'/);
    if (process.env.NGJ_RUST_PREVIEW === '1' && process.env.NGJ_RUST_WASM === 'hybrid') {
      expect(wasm).toHaveLength(0);
      await page.getByRole('tab', { name: /^EXPLORE/ }).click();
      await expect.poll(() => wasm.length).toBe(1);
      await expect(page.locator('#explore-list')).toHaveAttribute('data-worker-ready', 'true');
      await page.getByLabel('Search all postings').fill('rust');
      await page.getByLabel('Search all postings').fill('mission autonomy');
      await expect(page.locator('#explore-result-count')).toContainText('1 / 10 postings');
      await expect(page.locator('#explore-list')).toHaveAttribute('data-engine', 'wasm');
    }
    if (process.env.NGJ_RUST_PREVIEW === '1' && process.env.NGJ_RUST_WASM === '1') {
      const loaded = await page.evaluate(() => performance.getEntriesByType('resource')
        .some((entry) => new URL(entry.name).pathname.endsWith('.wasm')));
      expect(loaded, 'Rust preview must load the Wasm module').toBe(true);
    }
    // Violations are collected by the shared fixture and fail the test on teardown.
  });

  test('GoatCounter loads ~3 s after load and is intercepted, never sent', async ({ page, externalCalls }) => {
    await openBoard(page);

    await expect.poll(() => externalCalls.some((u) => u.startsWith('https://gc.zgo.at/')), { timeout: 10_000 }).toBe(true);
    await expect(page.locator('script[data-goatcounter]')).toHaveCount(1);
    await expect(jobList(page)).toBeVisible();
  });

  test('the Cloudflare beacon is requested on the board and a static page, and intercepted', async ({ page, externalCalls }) => {
    await openBoard(page);
    await expect.poll(() => externalCalls.includes(BEACON_SRC)).toBe(true);
    await expect(page.locator(BEACON)).toHaveAttribute('data-cf-beacon', /^\{"token":"[0-9a-f]{32}"\}$/);

    externalCalls.length = 0;
    await page.goto('/privacy/');
    await expect.poll(() => externalCalls.includes(BEACON_SRC)).toBe(true);
    // CSP violations would fail the test in the shared fixture.
  });
});

test.describe('policy pages, llms.txt and licences', () => {
  for (const [slug, heading] of [
    ['terms', 'Terms of Service'],
    ['privacy', 'Privacy Policy'],
    ['copyright', 'Copyright, Attribution and Third-Party Content Policy'],
    ['data-sources', 'Data Sources'],
  ]) {
    test(`/${slug}/ has only the analytics beacon script, dates, contents and a Markdown copy`, async ({ page, request }) => {
      const res = await page.goto(`/${slug}/`);
      expect(res.status()).toBe(200);
      await expect(page.getByRole('heading', { level: 1 })).toHaveText(heading);
      await expect(page.locator('time').first()).toHaveAttribute('datetime', /^\d{4}-\d{2}-\d{2}$/);
      await expect(page.getByRole('navigation', { name: 'On this page' }).getByRole('link').first()).toBeVisible();
      await expect(page.locator('script')).toHaveCount(1);
      await expect(page.locator(BEACON)).toHaveCount(1);
      await expect(page.locator('meta[http-equiv="Content-Security-Policy"]')).toHaveAttribute('content', /default-src 'none'/);
      const md = await request.get(`/${slug}/index.md`);
      expect(md.status()).toBe(200);
      expect(await md.text()).toMatch(new RegExp(`^# ${heading}\\n`));
    });
  }

  test('a contents link jumps to its section', async ({ page }) => {
    await page.goto('/privacy/');
    await page.getByRole('navigation', { name: 'On this page' }).getByRole('link', { name: '7. How long information is kept' }).click();
    await expect(page).toHaveURL(/#7-how-long-information-is-kept$/);
    await expect(page.getByRole('heading', { level: 2, name: '7. How long information is kept' })).toBeInViewport();
  });

  test('the board footer links every policy page', async ({ page }) => {
    await openBoard(page);
    const legal = page.getByRole('navigation', { name: 'Legal' });
    for (const name of ['Terms', 'Privacy', 'Copyright', 'Data sources']) await expect(legal.getByRole('link', { name })).toBeVisible();
    await legal.getByRole('link', { name: 'Privacy' }).click();
    await expect(page.getByRole('heading', { level: 1 })).toHaveText('Privacy Policy');
  });

  test('static page footers link the policies and llms.txt', async ({ page }) => {
    await page.goto(`/job/${FIXTURE.first}/`);
    const legal = page.getByRole('navigation', { name: 'Legal' });
    await legal.getByRole('link', { name: 'llms.txt' }).click();
    await expect(page).toHaveURL(/\/llms\.txt$/);
  });

  test('llms.txt and third-party-licenses.txt are served', async ({ request }) => {
    const llms = await request.get('/llms.txt');
    expect(llms.status()).toBe(200);
    const text = await llms.text();
    expect(text.split('\n')[0]).toBe('# NGJ · New Grad Jobs');
    expect(text).toMatch(/\n## Optional\n/);
    expect(text).toMatch(/\d open roles? as of /);
    const lic = await request.get('/third-party-licenses.txt');
    expect(lic.status()).toBe(200);
    const notices = await lic.text();
    expect(notices).toMatch(/SIL OPEN FONT LICENSE/i);
    const cname = await request.get('/CNAME');
    expect((await cname.text()).trim()).toBe('jobs.riteshrana.engineer');
    if (process.env.NGJ_RUST_PREVIEW === '1' && process.env.NGJ_RUST_WASM !== '0') {
      expect(notices).toMatch(/wasm-bindgen \d+\.\d+\.\d+/);
      expect(notices).toContain('UNICODE LICENSE');
      expect(notices).not.toContain('reqwest ');
      const standard = await request.get('/rust-library-notices.txt');
      expect(await standard.text()).toContain('Rust Standard Library');
    } else {
      expect(notices).not.toContain('wasm-bindgen ');
    }
  });
});
