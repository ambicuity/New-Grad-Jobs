// Every page fits a phone: nothing is cut off at the right edge at 320px (small
// Android, iPhone SE zoomed) or 375px. "Fits" means no visible content runs past
// the viewport, unless it sits in a strip that scrolls sideways on purpose
// (stats row, filters), is truncated with an ellipsis, or is the moving sponsor
// strip. Page-level scrollWidth alone misses this: the app clips with
// overflow:hidden, so content can be cut off while the page never scrolls.
import { test, expect } from './support/test.js';

const APP_PAGES = ['/', '/?tab=contributors', '/?tab=explore'];
const STATIC_PAGES = ['/jobs/', '/guides/', '/guides/negotiation/', '/about/', '/sponsor/', '/privacy/'];

/** Visible elements whose right edge passes the viewport without an intended scroller, ellipsis or marquee. */
function clippedContent() {
  const vw = window.innerWidth;
  const out = [];
  for (const el of document.querySelectorAll('body *')) {
    const box = el.getBoundingClientRect();
    if (!box.width || !box.height || box.right <= vw + 1) continue;
    if (el.closest('[aria-hidden="true"], [aria-label="Website sponsors"]')) continue;
    const style = getComputedStyle(el);
    if (style.visibility === 'hidden') continue;
    let intended = false;
    for (let a = el.parentElement; a && a !== document.body; a = a.parentElement) {
      const s = getComputedStyle(a);
      if (s.overflowX === 'visible') continue;
      intended = /(auto|scroll)/.test(s.overflowX) || s.textOverflow === 'ellipsis';
      break;
    }
    if (!intended && style.textOverflow !== 'ellipsis') {
      out.push(`${el.tagName.toLowerCase()} "${(el.innerText || '').trim().slice(0, 30)}" right=${Math.round(box.right)} > ${vw}`);
    }
  }
  return out.slice(0, 5);
}

for (const width of [320, 375]) {
  test.describe(`at ${width}px`, () => {
    test.use({ viewport: { width, height: 760 } });

    for (const path of [...APP_PAGES, ...STATIC_PAGES]) {
      test(`${path} has nothing cut off at the right edge`, async ({ page }) => {
        await page.goto(path);
        await page.locator(path.startsWith('/?') || path === '/' ? '#tabpanel' : 'main').first().waitFor();
        await page.waitForLoadState('networkidle');
        expect(await page.evaluate(clippedContent)).toEqual([]);
        expect(await page.evaluate(() => document.documentElement.scrollWidth - window.innerWidth)).toBeLessThanOrEqual(0);
      });
    }

    test('all three view tabs are fully on screen and tappable', async ({ page }) => {
      await page.goto('/');
      for (const name of [/HIRING/, /CONTRIBUTORS/, /EXPLORE/]) {
        const tab = page.getByRole('tab', { name });
        await expect(tab).toBeInViewport({ ratio: 1 });
        const box = await tab.boundingBox();
        expect(box.height).toBeGreaterThanOrEqual(44);
      }
    });
  });
}

test.describe('static pages on a phone', () => {
  test('the sponsor reach numbers sit inside their box', async ({ page }) => {
    await page.goto('/sponsor/');
    const dl = await page.locator('dl').first().boundingBox();
    for (const dd of await page.locator('dl').first().locator('dd').all()) {
      const box = await dd.boundingBox();
      expect(box.width).toBeGreaterThan(40);
      expect(box.x + box.width).toBeLessThanOrEqual(dl.x + dl.width + 1);
    }
  });

  test('each sponsor tier lists what you get across the full width, so words never break mid-word', async ({ page }) => {
    await page.goto('/sponsor/');
    const table = await page.locator('table.tiers').boundingBox();
    for (const cell of await page.locator('table.tiers tbody td:last-child').all()) {
      expect((await cell.boundingBox()).width).toBeGreaterThan(table.width * 0.8);
    }
  });

  for (const path of ['/about/', '/sponsor/', '/guides/negotiation/', '/jobs/']) {
    test(`${path} breadcrumb and footer links are at least 24px tall`, async ({ page }) => {
      await page.goto(path);
      const small = await page.evaluate(() => [...document.querySelectorAll('.crumb a, footer a')]
        .map((a) => [a.textContent.trim(), Math.round(a.getBoundingClientRect().height)])
        .filter(([, h]) => h < 24));
      expect(small).toEqual([]);
    });
  }
});

test.describe('explore on a phone', () => {
  test.use({ viewport: { width: 320, height: 640 } });

  test('the list keeps room for several rows and nothing overlaps the detail pane', async ({ page }) => {
    await page.goto('/?tab=explore');
    const list = page.getByRole('listbox', { name: /All postings/ });
    await expect(list.getByRole('option').first()).toBeVisible();
    const listBox = await list.boundingBox();
    expect(listBox.height).toBeGreaterThanOrEqual(3 * 46);
    const status = await page.getByText(/^SHOWN:/).boundingBox();
    const detail = await page.getByTestId('explore-detail').boundingBox();
    expect(status.y + status.height).toBeLessThanOrEqual(detail.y + 1);
  });
});

test.describe('board footer on a small phone', () => {
  test.use({ viewport: { width: 320, height: 568 } });

  test('stays one short row, and MORE reveals every link including the policies', async ({ page }) => {
    await page.goto('/');
    const footer = page.getByRole('contentinfo');
    expect((await footer.boundingBox()).height).toBeLessThanOrEqual(60);
    for (const name of ['Guides', 'Sponsor', 'Privacy']) await expect(footer.getByRole('link', { name, exact: true })).toBeVisible();
    const toggle = footer.getByRole('button');
    await expect(toggle).toHaveText(/MORE/);
    await expect(toggle).toHaveAttribute('aria-expanded', 'false');
    await toggle.tap();
    await expect(toggle).toHaveAttribute('aria-expanded', 'true');
    await expect(toggle).toHaveText(/LESS/);
    const legal = footer.getByRole('navigation', { name: 'Legal' });
    for (const name of ['Terms', 'Privacy', 'Copyright', 'Data sources']) await expect(legal.getByRole('link', { name })).toBeVisible();
    await expect(footer.getByRole('link', { name: 'Repo' })).toBeVisible();
  });
});

for (const width of [320, 390]) {
  test.describe(`sponsor strip on the front page at ${width}px`, () => {
    test.use({ viewport: { width, height: 700 } });

    test('sits in the bottom status bar with SHOWN and SAVED, fully on screen, not in the stats row', async ({ page }) => {
      await page.goto('/');
      const strip = page.getByRole('region', { name: 'Website sponsors' });
      await expect(strip).toHaveCount(1);
      await expect(page.getByRole('region', { name: 'Feed statistics' }).getByRole('region', { name: 'Website sponsors' })).toHaveCount(0);
      const bar = page.getByTestId('hiring-status');
      await expect(bar.getByRole('region', { name: 'Website sponsors' })).toBeVisible();
      await expect(bar.getByText('SPONSORS', { exact: true })).toBeVisible();
      const box = await strip.boundingBox();
      expect(box.x).toBeGreaterThanOrEqual(0);
      expect(box.x + box.width).toBeLessThanOrEqual(width + 1);
      expect(box.width).toBeGreaterThanOrEqual(150);
      const list = await page.getByTestId('job-list').boundingBox();
      expect(box.y).toBeGreaterThanOrEqual(list.y + list.height - 1);
    });
  });
}
