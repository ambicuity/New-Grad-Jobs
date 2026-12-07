// Audience reach for the /sponsor/ page, measured, never estimated:
//   - Cloudflare Web Analytics (the beacon every page loads): visits and page
//     views per UTC day, from the GraphQL Analytics API;
//   - GitHub: the repository's stars and forks.
// scripts/fetch-reach.mjs fetches both at build time and writes public/reach.json
// with buildReach(); the page reads it back through reachFacts(). Missing or
// malformed data renders as "not reported".

export const REACH_WINDOW_DAYS = 30;
export const REACH_FILE = 'reach.json';

/** Daily visits and page views for one Web Analytics site. Cloudflare omits days with no page loads. */
export const CF_REACH_QUERY = `query Reach($accountTag: string!, $siteTag: string!, $start: Date!, $end: Date!) {
  viewer {
    accounts(filter: { accountTag: $accountTag }) {
      rumPageloadEventsAdaptiveGroups(
        limit: 100
        filter: { siteTag: $siteTag, date_geq: $start, date_leq: $end }
        orderBy: [date_ASC]
      ) {
        count
        sum { visits }
        dimensions { date }
      }
    }
  }
}`;

const DAY_MS = 86_400_000;
const ISO_DATE = /^\d{4}-\d{2}-\d{2}$/;

const isoDay = (date) => date.toISOString().slice(0, 10);
const isCount = (n) => Number.isInteger(n) && n >= 0;
const isDay = (s) => typeof s === 'string' && ISO_DATE.test(s) && isoDay(new Date(`${s}T00:00:00Z`)) === s;
const fmt = (n) => (Number.isFinite(n) ? Math.round(n).toLocaleString('en-US') : null);

/** The last REACH_WINDOW_DAYS complete UTC days before `now`: today is still counting, so it is left out. */
export function reachWindow(now) {
  const today = Date.UTC(now.getUTCFullYear(), now.getUTCMonth(), now.getUTCDate());
  return {
    start: isoDay(new Date(today - REACH_WINDOW_DAYS * DAY_MS)),
    end: isoDay(new Date(today - DAY_MS)),
  };
}

/** GraphQL variables for CF_REACH_QUERY. */
export function reachQueryVariables({ accountTag, siteTag, now }) {
  return { accountTag, siteTag, ...reachWindow(now) };
}

function cloudflareDaily(response) {
  if (!response || typeof response !== 'object' || (Array.isArray(response.errors) && response.errors.length)) return null;
  const rows = response.data?.viewer?.accounts?.[0]?.rumPageloadEventsAdaptiveGroups;
  if (!Array.isArray(rows)) return null;
  return rows
    .filter((r) => r && isDay(r.dimensions?.date) && isCount(r.count) && isCount(r.sum?.visits))
    .map((r) => ({ date: r.dimensions.date, visits: r.sum.visits, page_views: r.count }))
    .sort((a, b) => a.date.localeCompare(b.date));
}

function githubCounts(repo) {
  if (!repo || typeof repo !== 'object' || !isCount(repo.stargazers_count)) return null;
  return { stars: repo.stargazers_count, forks: isCount(repo.forks_count) ? repo.forks_count : null };
}

/** The reach.json document from the two API responses (either may be null when it could not be fetched). */
export function buildReach({ cloudflare = null, github = null, now }) {
  const daily = cloudflareDaily(cloudflare);
  return {
    generated_at: now.toISOString().replace(/\.\d{3}Z$/, 'Z'),
    cloudflare: daily ? { source: 'Cloudflare Web Analytics', window: reachWindow(now), daily } : null,
    github: githubCounts(github),
  };
}

/** Every day from the first day with data to the end of the window; days Cloudflare left out had no visits. */
function filledSeries(daily, windowEnd) {
  if (!daily.length || !isDay(windowEnd)) return [];
  const byDate = new Map(daily.map((d) => [d.date, d]));
  const series = [];
  for (let t = Date.parse(`${daily[0].date}T00:00:00Z`); t <= Date.parse(`${windowEnd}T00:00:00Z`); t += DAY_MS) {
    const date = isoDay(new Date(t));
    const day = byDate.get(date);
    series.push({ date, visits: day ? day.visits : 0, page_views: day ? day.page_views : 0 });
  }
  return series;
}

/** Display-ready reach figures; every field is null (or empty) when it was not measured. */
export function reachFacts(reach) {
  const cf = reach && typeof reach === 'object' ? reach.cloudflare : null;
  const daily = Array.isArray(cf?.daily) ? cf.daily.filter((d) => d && isDay(d.date) && isCount(d.visits) && isCount(d.page_views)) : [];
  const series = filledSeries(daily, cf?.window?.end);
  const days = series.length;
  const totalVisits = series.reduce((n, d) => n + d.visits, 0);
  const totalPageViews = series.reduce((n, d) => n + d.page_views, 0);
  const gh = reach && typeof reach === 'object' ? reach.github : null;
  return {
    days,
    from: days ? series[0].date : null,
    to: days ? series[days - 1].date : null,
    avgDailyVisits: days ? fmt(totalVisits / days) : null,
    avgDailyPageViews: days ? fmt(totalPageViews / days) : null,
    totalVisits: days ? fmt(totalVisits) : null,
    totalPageViews: days ? fmt(totalPageViews) : null,
    peakVisits: days ? fmt(Math.max(...series.map((d) => d.visits))) : null,
    series: series.map(({ date, visits }) => ({ date, visits })),
    stars: isCount(gh?.stars) ? fmt(gh.stars) : null,
    forks: isCount(gh?.forks) ? fmt(gh.forks) : null,
    generatedAt: typeof reach?.generated_at === 'string' ? reach.generated_at : null,
  };
}
