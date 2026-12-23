// /sponsor/ page: audience reach from Cloudflare Web Analytics + GitHub, the
// sponsorship tiers and the contact address. Every number must come from data.
import { describe, expect, it } from 'vitest';
import { REACH_WINDOW_DAYS, buildReach, reachFacts, reachQueryVariables } from '../scripts/seo/reach.mjs';
import { SPONSOR_PATH, renderSponsorPage } from '../scripts/seo/sponsor.mjs';
import { SPONSOR_CONTACT_EMAIL, SPONSOR_TIERS } from '../src/data/sponsors.js';
import { CF_BEACON_TAG } from '../scripts/seo/web-analytics.mjs';

const SITE = 'https://jobs.example.test';
const NOW = new Date('2026-12-07T12:00:00Z');

const cfResponse = (rows) => ({
  data: { viewer: { accounts: [{ rumPageloadEventsAdaptiveGroups: rows }] } },
  errors: null,
});
const row = (date, visits, pageViews) => ({ count: pageViews, sum: { visits }, dimensions: { date } });

describe('reachQueryVariables', () => {
  it('asks for the last complete UTC days, excluding today', () => {
    const vars = reachQueryVariables({ accountTag: 'acc', siteTag: 'site', now: NOW });
    expect(vars).toEqual({ accountTag: 'acc', siteTag: 'site', start: '2026-11-07', end: '2026-12-06' });
    expect(REACH_WINDOW_DAYS).toBe(30);
  });
});

describe('buildReach', () => {
  it('turns a Cloudflare GraphQL response into sorted daily rows', () => {
    const reach = buildReach({
      cloudflare: cfResponse([row('2026-12-06', 120, 300), row('2026-12-05', 80, 200)]),
      github: { stargazers_count: 512, forks_count: 64 },
      now: NOW,
    });
    expect(reach.generated_at).toBe('2026-12-07T12:00:00Z');
    expect(reach.cloudflare.daily).toEqual([
      { date: '2026-12-05', visits: 80, page_views: 200 },
      { date: '2026-12-06', visits: 120, page_views: 300 },
    ]);
    expect(reach.cloudflare.window).toEqual({ start: '2026-11-07', end: '2026-12-06' });
    expect(reach.github).toEqual({ stars: 512, forks: 64 });
  });

  it('records no Cloudflare data when the response has errors or is missing', () => {
    expect(buildReach({ cloudflare: { data: null, errors: [{ message: 'denied' }] }, now: NOW }).cloudflare).toBeNull();
    expect(buildReach({ cloudflare: null, github: null, now: NOW })).toMatchObject({ cloudflare: null, github: null });
  });

  it('drops malformed rows instead of inventing values', () => {
    const reach = buildReach({
      cloudflare: cfResponse([row('2026-12-06', 10, 20), row('not-a-date', 5, 5), { count: 'x', sum: {}, dimensions: { date: '2026-12-04' } }]),
      now: NOW,
    });
    expect(reach.cloudflare.daily).toEqual([{ date: '2026-12-06', visits: 10, page_views: 20 }]);
  });
});

describe('reachFacts', () => {
  it('averages over the days since data began, counting quiet days as zero', () => {
    const reach = buildReach({
      cloudflare: cfResponse([row('2026-12-04', 90, 200), row('2026-12-06', 120, 400)]),
      github: { stargazers_count: 1234, forks_count: 99 },
      now: NOW,
    });
    const facts = reachFacts(reach);
    // 2026-12-04 .. 2026-12-06 is 3 days; 12-05 had no visits.
    expect(facts.days).toBe(3);
    expect(facts.avgDailyVisits).toBe('70');
    expect(facts.avgDailyPageViews).toBe('200');
    expect(facts.totalVisits).toBe('210');
    expect(facts.totalPageViews).toBe('600');
    expect(facts.peakVisits).toBe('120');
    expect(facts.stars).toBe('1,234');
    expect(facts.series).toEqual([
      { date: '2026-12-04', visits: 90 },
      { date: '2026-12-05', visits: 0 },
      { date: '2026-12-06', visits: 120 },
    ]);
  });

  it('reports nothing when there is no reach data', () => {
    const facts = reachFacts(null);
    expect(facts).toMatchObject({ days: 0, avgDailyVisits: null, totalVisits: null, stars: null, series: [] });
  });
});

describe('renderSponsorPage', () => {
  const reach = buildReach({
    cloudflare: cfResponse([row('2026-12-05', 100, 250), row('2026-12-06', 140, 350)]),
    github: { stargazers_count: 2048, forks_count: 300 },
    now: NOW,
  });
  const html = renderSponsorPage({ reach: reachFacts(reach), totalJobs: '1,500', activeHiringCompanies: '400' }, { siteUrl: SITE });

  it('shows the measured reach and where it comes from', () => {
    expect(html).toContain('120'); // average daily visits
    expect(html).toContain('2,048');
    expect(html).toMatch(/Cloudflare Web Analytics/);
    expect(html).toContain('2026-12-05');
    expect(html).toContain('<svg');
  });

  it('shows placements and contact terms without publishing prices', () => {
    expect(html).not.toMatch(/<th>Price|\$\d|\/\s*mo(nth)?\b/i);
    expect(html).toContain("<th>Tier</th><th>What you get</th>");
    for (const tier of SPONSOR_TIERS) {
      expect(html).toContain(tier.name);
    }
    expect(html).toContain('8-month minimum');
    expect(html).toContain(`mailto:${SPONSOR_CONTACT_EMAIL}`);
  });

  it('is a static page with a canonical URL, the beacon and no other script', () => {
    expect(SPONSOR_PATH).toBe('sponsor/');
    expect(html).toContain(`<link rel="canonical" href="${SITE}/sponsor/">`);
    expect(html).toContain(CF_BEACON_TAG);
    expect(html.match(/<script/g)).toHaveLength(1);
    expect(html).not.toMatch(/style="/);
  });

  it('says "not reported" instead of inventing numbers when reach is missing', () => {
    const empty = renderSponsorPage({ reach: reachFacts(null), totalJobs: null, activeHiringCompanies: null }, { siteUrl: SITE });
    expect(empty).toContain('not reported');
    expect(empty).not.toContain('<svg');
  });
});
