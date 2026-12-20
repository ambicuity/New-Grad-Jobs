// @vitest-environment jsdom
import { expect, it, vi } from 'vitest';
import { initGuideAds } from './guides-client.js';

function setup({ wide = true, host = 'https://jobs.riteshrana.engineer', gpc = false } = {}) {
  const doc = document.implementation.createHTMLDocument();
  doc.body.innerHTML = '<aside class="guide-margin"><ins data-ad-client="ca-pub-7749035898311062"></ins></aside>'.repeat(2);
  const media = { matches: wide, addEventListener: vi.fn() };
  const win = { IntersectionObserver: class { observe() {} }, location: { origin: host }, navigator: { globalPrivacyControl: gpc }, matchMedia: () => media };
  initGuideAds(doc, win);
  return { doc, win, media };
}

it('requests both units once through a single anonymous loader', () => {
  const { doc, win } = setup();
  initGuideAds(doc, win);
  expect(doc.scripts).toHaveLength(1);
  expect(doc.scripts[0].src).toBe('https://pagead2.googlesyndication.com/pagead/js/adsbygoogle.js?client=ca-pub-7749035898311062');
  expect(doc.scripts[0].crossOrigin).toBe('anonymous');
  expect(win.adsbygoogle).toEqual([{}, {}]);
});

it('does not contact AdSense from previews or when Global Privacy Control is on', () => {
  for (const options of [{ host: 'http://localhost:4322' }, { gpc: true }]) {
    expect(setup(options).doc.scripts).toHaveLength(0);
  }
});

it('waits for wide margins on narrow screens and never refreshes on resize', () => {
  const { doc, win, media } = setup({ wide: false });
  expect(doc.scripts).toHaveLength(0);
  const change = media.addEventListener.mock.calls[0][1];
  media.matches = true;
  change();
  change();
  expect(win.adsbygoogle).toHaveLength(2);
});

it('spaces inline ads between sections and skips short pages', () => {
  const { doc, win } = setup({ wide: false });
  doc.body.insertAdjacentHTML('afterbegin', '<div class="prose"><h2>Intro</h2>Short</div>');
  initGuideAds(doc, win);
  expect(doc.querySelector('.guide-inline')).toBeNull();
  doc.querySelector('.prose').innerHTML = ('<h2>Section</h2><p>' + 'word '.repeat(230) + '</p>').repeat(8);
  initGuideAds(doc, win);
  expect(doc.querySelectorAll('.guide-inline')).toHaveLength(3);
  expect(doc.scripts).toHaveLength(0);
});

it('gives compact guides one break with substantial text on both sides', () => {
  const { doc, win } = setup({ wide: false });
  const section = '<h2>Section</h2><p>' + 'word '.repeat(105) + '</p>';
  doc.body.insertAdjacentHTML('afterbegin', '<div class="prose">' + section.repeat(2) + '</div>');
  initGuideAds(doc, win);
  expect(doc.querySelectorAll('.guide-inline + h2')).toHaveLength(1);
});
