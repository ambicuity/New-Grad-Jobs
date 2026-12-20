// The /guides/ layout on desktop: complete without JavaScript, enhanced with
// search, views, formats and read/saved marks by the same-origin guides.js.
import { test, expect } from './support/test.js';

const cards = (page) => page.locator('.card:not([hidden])');

test.describe('guides index', () => {
  test('search, format filter and empty state, counted from the page', async ({ page }) => {
    await page.goto('/guides/');
    const total = await page.locator('.card').count();
    await expect(page.locator('[data-guides-count]')).toHaveText(`Showing ${total} of ${total} guides`);
    await page.getByLabel('Search guides').fill('resume');
    await expect(cards(page).first()).toBeVisible();
    const shown = await cards(page).count();
    expect(shown).toBeLessThan(total);
    for (const text of await cards(page).evaluateAll((els) => els.map((el) => el.dataset.text))) {
      expect(text.normalize('NFKD').replace(/[\u0300-\u036f]/g, '')).toContain('resume');
    }
    await page.getByLabel('Search guides').fill('zzzz-nothing');
    await expect(page.getByText('No guides match these filters.')).toBeVisible();
    await page.getByRole('button', { name: 'Clear search and filters' }).click();
    await expect(cards(page)).toHaveCount(total);
    await page.getByLabel('Format').selectOption('script');
    const scripts = await cards(page).count();
    expect(scripts).toBeGreaterThan(0);
    expect(scripts).toBeLessThan(total);
    expect(await cards(page).locator('.tag', { hasText: 'SCRIPT' }).count()).toBe(scripts);
  });

  test('"/" focuses search and reading paths open one at a time', async ({ page }) => {
    await page.goto('/guides/');
    await page.keyboard.press('/');
    await expect(page.getByLabel('Search guides')).toBeFocused();
    await page.keyboard.press('Escape');
    await page.locator('#path-have-offer summary').click();
    await expect(page.locator('#path-have-offer')).toHaveAttribute('open', '');
    await expect(page.locator('#path-have-offer li').first()).toContainText('Evaluating');
    await page.locator('#path-international summary').click();
    await expect(page.locator('#path-international')).toHaveAttribute('open', '');
    await expect(page.locator('#path-have-offer')).not.toHaveAttribute('open', '');
  });

  test('saved and read marks persist and flow between a guide and the index', async ({ page }) => {
    await page.goto('/guides/negotiation/');
    await page.getByRole('button', { name: 'Mark as read' }).click();
    await page.getByRole('button', { name: 'Save', exact: true }).click();
    await expect(page.getByRole('button', { name: 'Mark as read' })).toHaveAttribute('aria-pressed', 'true');
    await expect(page.getByRole('button', { name: 'Save', exact: true })).toHaveAttribute('aria-pressed', 'true');
    await page.goto('/guides/');
    await expect(page.locator('[data-count="saved"]')).toHaveText('1');
    await expect(page.locator('[data-count="read"]')).toHaveText('1');
    await expect(page.locator('[data-guide="negotiation"]')).toHaveClass(/is-read/);
    await page.getByRole('button', { name: /Saved/ }).click();
    await expect(cards(page)).toHaveCount(1);
    await page.getByRole('button', { name: 'Save Negotiating a new grad offer' }).click();
    await expect(cards(page)).toHaveCount(0);
    await page.reload();
    await expect(page.locator('[data-count="saved"]')).toHaveText('0');
  });
});

test.describe('guide page', () => {
  test('brief, side contents with working anchors, and prev/next links', async ({ page }) => {
    await page.goto('/guides/negotiation/');
    await expect(page.getByLabel('30-second brief')).toContainText('Read this when');
    const side = page.getByRole('navigation', { name: 'On this page', exact: true });
    await expect(side).toBeVisible();
    await expect(page.locator('.toc-inline')).toBeHidden();
    const first = side.getByRole('link').first();
    const id = (await first.getAttribute('href')).slice(1);
    await first.click();
    await expect(page).toHaveURL(new RegExp(`#${id}$`));
    await expect(page.locator(`[id="${id}"]`)).toBeInViewport();
    await expect(page.locator('.pager a[rel="next"]')).toHaveAttribute('href', /^\.\.\/\.\.\/guides\/[a-z0-9-]+\/$/);
  });
});

test.describe('guides without JavaScript', () => {
  test.use({ javaScriptEnabled: false });

  test('every guide, path and section is still listed; enhancement controls stay hidden', async ({ page }) => {
    await page.goto('/guides/');
    await expect(page.locator('.card').first()).toBeVisible();
    await expect(page.locator('[data-guides-toolbar]')).toBeHidden();
    await expect(page.locator('.star').first()).toBeHidden();
    await page.locator('#path-no-interviews summary').click();
    await expect(page.locator('#path-no-interviews li').first()).toBeVisible();
    await page.goto('/guides/negotiation/');
    await expect(page.locator('[data-guide-tools]')).toBeHidden();
    await expect(page.getByLabel('30-second brief')).toBeVisible();
  });
});

test.describe('guide sponsors', () => {
  test('the directory loads sponsor logos and links to the sponsorship page', async ({ page }) => {
    await page.goto('/guides/');
    const box = page.getByRole('complementary', { name: 'Sponsors' });
    await expect(box).toBeVisible();
    await box.scrollIntoViewIfNeeded();
    const logos = box.locator('a[rel~="sponsored"] img');
    expect(await logos.count()).toBeGreaterThan(0);
    for (const img of await logos.all()) {
      await expect.poll(() => img.evaluate((el) => el.complete && el.naturalWidth > 0)).toBe(true);
    }
    await box.getByRole('link', { name: /YOUR LOGO HERE/ }).click();
    await expect(page).toHaveURL(/\/sponsor\/$/);
  });

  test('a box above the brief and one under "On this page", with loaded logos and a "your logo here" link', async ({ page }) => {
    await page.goto('/guides/negotiation/');
    const top = page.locator('.sponsor-top');
    const side = page.locator('.sponsor-side');
    await expect(top).toBeVisible();
    await expect(side).toBeVisible();
    // Order: top box right above the brief; side box right under the contents.
    const [topBox, briefBox, tocBox, sideBox] = await Promise.all([
      top.boundingBox(), page.getByLabel('30-second brief').boundingBox(),
      page.locator('.toc-side').boundingBox(), side.boundingBox(),
    ]);
    expect(topBox.y + topBox.height).toBeLessThanOrEqual(briefBox.y);
    expect(tocBox.y + tocBox.height).toBeLessThanOrEqual(sideBox.y);
    for (const box of [top, side]) {
      const logos = box.locator('img');
      expect(await logos.count()).toBeGreaterThan(0);
      for (const img of await logos.all()) {
        await expect.poll(() => img.evaluate((el) => el.complete && el.naturalWidth > 0)).toBe(true);
      }
      await expect(box.getByRole('link', { name: /YOUR LOGO HERE/ })).toHaveAttribute('href', '../../sponsor/');
    }
  });
});

// Load only local build artifacts under the production origin. Never request a real impression.
for (const path of ['/guides/', '/guides/start-here/']) {
  test(`guide side units stay outside content and inline ads load on scroll: ${path}`, async ({ page, baseURL, request }) => {
    const origin = 'https://jobs.riteshrana.engineer';
    await page.route(origin + '/**', async (route) => {
      const url = new URL(route.request().url());
      const response = await request.get(new URL(url.pathname, baseURL).href, { maxRedirects: 0 });
      await route.fulfill({ response });
    });
    const requests = [];
    await page.route('https://pagead2.googlesyndication.com/**', async (route) => {
      requests.push(route.request().url());
      await route.fulfill({
        contentType: 'application/javascript', headers: { 'access-control-allow-origin': '*' },
        body: 'document.querySelectorAll("ins.adsbygoogle").forEach(el => el.dataset.adStatus="filled");',
      });
    });
    await page.setViewportSize({ width: 390, height: 844 });
    await page.goto(origin + path);
    await expect(page.locator('[data-guide-tools], [data-guides-count]').first()).toBeVisible();
    const slots = page.locator('.guide-margin ins');
    await expect(slots).toHaveCount(2);
    await expect(slots.first()).toBeHidden();
    expect(requests).toEqual([]);
    for (const [width, size] of [[1440, 160], [1680, 200], [1920, 300]]) {
      await page.setViewportSize({ width, height: 900 });
      await expect(page.locator('.guide-margin [data-ad-status="filled"]')).toHaveCount(2);
      await expect(slots.first()).toHaveCSS('width', size + 'px');
      const [left, main, right] = await Promise.all([slots.first(), page.locator('main'), slots.last()].map((el) => el.boundingBox()));
      expect(left.x).toBeGreaterThanOrEqual(0);
      expect(left.x + left.width).toBeLessThanOrEqual(main.x);
      expect(main.x + main.width).toBeLessThanOrEqual(right.x);
      expect(right.x + right.width).toBeLessThanOrEqual(width);
      expect([left.height, right.height]).toEqual([600, 600]);
    }
    await page.setViewportSize({ width: 1280, height: 850 });
    await expect(slots.last()).toBeHidden();
    expect(requests).toEqual(['https://pagead2.googlesyndication.com/pagead/js/adsbygoogle.js?client=ca-pub-7749035898311062']);
    expect(await page.evaluate(() => window.adsbygoogle.length)).toBe(2);
    await page.setViewportSize({ width: 390, height: 844 });
    const inline = page.locator('.guide-inline').first();
    await inline.scrollIntoViewIfNeeded();
    await expect(inline.locator('ins[data-ad-slot="7395964507"]')).toBeVisible();
    expect(await page.evaluate(() => window.adsbygoogle.length)).toBe(3);
    expect(requests).toHaveLength(1);
    await page.goto(origin + path);
    await page.locator('.guide-inline').first().scrollIntoViewIfNeeded();
    await expect(page.locator('.guide-inline [data-ad-status="filled"]')).toHaveCount(1);
    await expect(page.locator('.guide-margin ins.adsbygoogle')).toHaveCount(0);
    expect(await page.evaluate(() => window.adsbygoogle.length)).toBe(1);
    expect(requests).toHaveLength(2);
  });
}
