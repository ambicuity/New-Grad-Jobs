// /sponsor/: who the board reaches and how to sponsor it. Reach numbers come
// from reach.json (scripts/fetch-reach.mjs: Cloudflare Web Analytics + GitHub)
// and board numbers from health.json; tiers and sponsors from
// src/data/sponsors.js. Nothing is typed in by hand, and a missing number
// renders as "not reported".

import { JOB_PAGE_CSS, REPO_URL, legalLinksHtml, staticPageCsp } from './render.mjs';
import { escapeHtml } from './text.mjs';
import { CF_BEACON_TAG } from './web-analytics.mjs';
import {
  CURRENT_SPONSORS, DONATE_URL, SPONSOR_CONTACT_EMAIL, SPONSOR_MEMBERSHIP_URL, SPONSOR_MIN_MONTHS,
  SPONSOR_REQUEST_URL, SPONSOR_TIERS,
} from '../../src/data/sponsors.js';

export const SPONSOR_PATH = 'sponsor/';

export const SPONSOR_PAGE_CSS = JOB_PAGE_CSS + [
  '.lead{color:#cfcfcf;margin:0 0 4px}',
  '.chart{display:block;width:100%;height:120px;margin:10px 0 2px;border:1px solid #2a2a2a;background:#0a0a0a}',
  '.axis{display:flex;justify-content:space-between;font-size:11px;color:#8a8a8a;margin:0 0 10px}',
  '.price{white-space:nowrap;color:#fff;font-weight:700}',
  'details{margin:8px 0 12px;font-size:12px}',
  'summary{cursor:pointer;color:#8a8a8a;min-height:24px}',
  '.sponsors a{font-weight:700}',
  // Phones: each tier stacks, name and price on one line and what you get full width below,
  // instead of a third of the screen that broke words mid-word.
  '@media (max-width:600px){.tiers thead{display:none}.tiers tr{display:grid;grid-template-columns:minmax(0,1fr) auto;border-bottom:1px solid #2a2a2a;padding:4px 0}.tiers td{border-bottom:none}.tiers td:last-child{grid-column:1/-1;padding-top:0}.tiers td:first-child{font-weight:700;color:#fff}}',
].join('');

const SPONSOR_PAGE_CSP = staticPageCsp(SPONSOR_PAGE_CSS);

const NOT_REPORTED = '<span class="dim">not reported</span>';
const cell = (v) => (v == null || v === '' ? NOT_REPORTED : escapeHtml(String(v)));
const PLACEMENT_LABEL = { readme: 'GitHub README', site: 'job board' };

/** Bars of daily visits; drawn with SVG attributes only (the page's CSP allows no inline style). */
function visitsChart(series, peak) {
  if (!series.length || !peak) return '';
  const bar = 10;
  const height = 100;
  const bars = series.map((d, i) => {
    const h = Math.max(d.visits ? 1 : 0, Math.round((d.visits / peak) * (height - 6)));
    return `<rect x="${i * bar + 1}" y="${height - h}" width="${bar - 2}" height="${h}" fill="#ff9d3d"><title>${escapeHtml(d.date)}: ${d.visits.toLocaleString('en-US')} visits</title></rect>`;
  });
  return `<svg class="chart" role="img" aria-labelledby="chart-title" viewBox="0 0 ${series.length * bar} ${height}" preserveAspectRatio="none">
<title id="chart-title">Daily visits, ${escapeHtml(series[0].date)} to ${escapeHtml(series[series.length - 1].date)}</title>
${bars.join('\n')}
</svg>
<div class="axis" aria-hidden="true"><span>${escapeHtml(series[0].date)}</span><span>${escapeHtml(series[series.length - 1].date)}</span></div>`;
}

function reachSection(reach, board) {
  const peak = reach.series.reduce((m, d) => Math.max(m, d.visits), 0);
  const window = reach.days ? ` (last ${reach.days} days)` : '';
  const table = reach.series.length
    ? `<details><summary>Daily numbers</summary><div class="list"><table>
<thead><tr><th>Date (UTC)</th><th>Visits</th></tr></thead>
<tbody>
${reach.series.map((d) => `<tr><td>${escapeHtml(d.date)}</td><td>${d.visits.toLocaleString('en-US')}</td></tr>`).join('\n')}
</tbody>
</table></div></details>`
    : '';
  const source = reach.days
    ? `<p class="dim">Measured by Cloudflare Web Analytics on every page of jobs.riteshrana.engineer, ${escapeHtml(reach.from)} to ${escapeHtml(reach.to)} (UTC), days with no data counted as zero. Cloudflare counts a visit when someone arrives from another site or opens the address directly, and a page view for every page load. Stars and forks are read from the GitHub API${reach.generatedAt ? `; figures updated ${escapeHtml(reach.generatedAt)}` : ''}.</p>`
    : '<p class="dim">Visitor numbers come from Cloudflare Web Analytics and are published here once the site build can read them. Until then they show as not reported.</p>';
  return `<h2>REACH</h2>
<dl>
<dt>average daily visits${escapeHtml(window)}</dt><dd>${cell(reach.avgDailyVisits)}</dd>
<dt>average daily page views${escapeHtml(window)}</dt><dd>${cell(reach.avgDailyPageViews)}</dd>
<dt>total visits${escapeHtml(window)}</dt><dd>${cell(reach.totalVisits)}</dd>
<dt>total page views${escapeHtml(window)}</dt><dd>${cell(reach.totalPageViews)}</dd>
<dt>busiest day (visits)</dt><dd>${cell(reach.peakVisits)}</dd>
<dt>GitHub stars</dt><dd>${cell(reach.stars)}</dd>
<dt>GitHub forks</dt><dd>${cell(reach.forks)}</dd>
<dt>open roles on the board</dt><dd>${cell(board.totalJobs)}</dd>
<dt>companies hiring now</dt><dd>${cell(board.activeHiringCompanies)}</dd>
</dl>
${visitsChart(reach.series, peak)}
${table}
${source}`;
}

function tiersSection() {
  const rows = SPONSOR_TIERS.map((t) => (
    `<tr><td>${escapeHtml(t.name)}</td><td class="price">$${t.monthlyUsd} / month</td><td><ul>${t.placements.map((p) => `<li>${escapeHtml(p)}</li>`).join('')}</ul></td></tr>`
  ));
  return `<h2>TIERS</h2>
<div class="list"><table class="tiers">
<thead><tr><th>Tier</th><th>Price</th><th>What you get</th></tr></thead>
<tbody>
${rows.join('\n')}
</tbody>
</table></div>
<p><strong>${SPONSOR_MIN_MONTHS}-month minimum</strong>, billed monthly through Buy Me a Coffee. Your placement goes live after the first payment and comes down if the membership ends before ${SPONSOR_MIN_MONTHS} months. Want to pay up front, by invoice or for longer? Email <a href="mailto:${SPONSOR_CONTACT_EMAIL}">${SPONSOR_CONTACT_EMAIL}</a>.</p>`;
}

function currentSponsors() {
  const items = CURRENT_SPONSORS.map((s) => (
    `<li><a href="${escapeHtml(s.url)}" rel="noopener noreferrer sponsored">${escapeHtml(s.name)}</a> <span class="dim">· ${s.placements.map((p) => PLACEMENT_LABEL[p] || p).join(' + ')}</span></li>`
  ));
  return `<h2>CURRENT SPONSORS</h2>
<div class="list sponsors"><ul>
${items.join('\n')}
</ul></div>`;
}

/**
 * @param {{ reach: ReturnType<import('./reach.mjs').reachFacts>, totalJobs: string|null, activeHiringCompanies: string|null }} facts
 * @param {{ siteUrl: string }} options
 */
export function renderSponsorPage(facts, { siteUrl }) {
  const root = '../';
  const canonical = `${siteUrl}/${SPONSOR_PATH}`;
  const reachLine = facts.reach.avgDailyVisits ? ` It averages ${facts.reach.avgDailyVisits} visits a day.` : '';
  const description = `Sponsor NGJ, a free, open-source board of new grad and entry-level jobs.${reachLine} README and website placements from $${SPONSOR_TIERS[0].monthlyUsd}/month.`;
  return `<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="UTF-8">
<meta http-equiv="Content-Security-Policy" content="${escapeHtml(SPONSOR_PAGE_CSP)}">
<meta name="viewport" content="width=device-width, initial-scale=1.0">
<title>Sponsor New Grad Jobs: reach and placements · NGJ</title>
<meta name="description" content="${escapeHtml(description)}">
<link rel="canonical" href="${escapeHtml(canonical)}">
<link rel="icon" type="image/svg+xml" href="${root}favicon.svg">
<meta property="og:type" content="website">
<meta property="og:site_name" content="NGJ · New Grad Jobs">
<meta property="og:title" content="Sponsor New Grad Jobs">
<meta property="og:description" content="${escapeHtml(description)}">
<meta property="og:url" content="${escapeHtml(canonical)}">
<meta property="og:image" content="${escapeHtml(`${siteUrl}/og-image.png`)}">
<meta name="twitter:card" content="summary_large_image">
<style>${SPONSOR_PAGE_CSS}</style>
</head>
<body>
<main>
<nav class="crumb" aria-label="Breadcrumb"><a class="brand" href="${root}" aria-label="NGJ, New Grad Jobs, home">NGJ</a> › sponsor</nav>
<h1>Sponsor New Grad Jobs</h1>
<p class="lead">NGJ is a free, open-source board of new grad and entry-level jobs in every field, refreshed about every 30 minutes from employers' own career sites. It is built for students and recent graduates, and sponsors keep it free for them.</p>
<div class="actions">
<a class="btn primary" href="${SPONSOR_MEMBERSHIP_URL}" rel="noopener noreferrer">Become a sponsor</a>
<a class="btn ghost" href="mailto:${SPONSOR_CONTACT_EMAIL}?subject=${encodeURIComponent('Sponsoring New Grad Jobs')}">Email ${SPONSOR_CONTACT_EMAIL}</a>
</div>
${reachSection(facts.reach, facts)}
${tiersSection()}
<h2>HOW IT WORKS</h2>
<div class="list"><ol>
<li>Pick a tier on <a href="${SPONSOR_MEMBERSHIP_URL}" rel="noopener noreferrer">Buy Me a Coffee</a>, or email <a href="mailto:${SPONSOR_CONTACT_EMAIL}">${SPONSOR_CONTACT_EMAIL}</a> first with questions.</li>
<li>Send your banner or logo, a one-paragraph description and your link, through a <a href="${SPONSOR_REQUEST_URL}" rel="noopener noreferrer">sponsor placement request</a> or by email.</li>
<li>Your placement goes live with a visible "Sponsored by" label once it passes the rules below.</li>
</ol></div>
<h2>RULES</h2>
<div class="list"><ul>
<li>Every placement is labelled "Sponsored by".</li>
<li>Nothing that misleads job seekers: no guaranteed-job or guaranteed-salary claims, no pay-to-apply schemes, no résumé mills.</li>
<li>No tracking pixels or scripts. A plain link, optionally with a <code>?ref=</code> parameter, is the most a placement can carry.</li>
<li>Sponsorship never buys influence over the job data: listings, rankings and categories are not for sale.</li>
</ul></div>
${currentSponsors()}
<h2>JUST WANT TO HELP?</h2>
<p>One-off support of any size keeps the scraper running: <a href="${DONATE_URL}" rel="noopener noreferrer">buy the maintainer a coffee</a>.</p>
<footer>
<a href="${root}">← all new grad jobs</a> · <a href="${root}about/">about</a> · <a href="${root}guides/">guides</a> · <a href="${REPO_URL}">GitHub</a>
${legalLinksHtml(root)}
</footer>
</main>
${CF_BEACON_TAG}
</body>
</html>
`;
}
