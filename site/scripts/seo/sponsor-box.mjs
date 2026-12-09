// Sponsor boxes for the static guide pages, in the 30-second brief's style:
//   - 'top':  a row above the brief;
//   - 'side': a column under "On this page" (wide screens only).
// They list the website sponsors (README + Website tier) from
// src/data/sponsors.js with their logos, plus a "your logo here" slot that
// opens /sponsor/. Markup only: the classes are styled in guides-style.mjs,
// whose stylesheet is hashed into the page CSP, so no inline style is allowed.
// The box class is .guide-sponsors: ad-block lists hide the generic .sponsor-box.

import { escapeHtml } from './text.mjs';
import { SITE_SPONSORS, SPONSOR_TIERS } from '../../src/data/sponsors.js';

const SITE_TIER = SPONSOR_TIERS.find((t) => t.id === 'readme-site');

/** A sponsor logo path ("./assets/x.svg", relative to the site root) as seen from a page `root` levels down. */
const logoSrc = (root, logo) => `${root}${logo.replace(/^\.\//, '')}`;

function sponsorItem(sponsor, root) {
  return `<li><a href="${escapeHtml(sponsor.url)}" rel="noopener noreferrer sponsored">`
    + `<img src="${escapeHtml(logoSrc(root, sponsor.logo))}" alt="" width="28" height="28" loading="lazy">`
    + `<span><span class="sponsor-name">${escapeHtml(sponsor.name)}</span><span class="sponsor-tag">${escapeHtml(sponsor.tagline)}</span></span>`
    + '</a></li>';
}

function ctaItem(root) {
  const price = SITE_TIER ? ` · $${SITE_TIER.monthlyUsd}/mo` : '';
  return `<li><a class="sponsor-cta" href="${root}sponsor/">`
    + '<span class="sponsor-plus" aria-hidden="true">+</span>'
    + `<span><span class="sponsor-name">YOUR LOGO HERE</span><span class="sponsor-tag">Sponsor New Grad Jobs${price}</span></span>`
    + '</a></li>';
}

/**
 * @param {{ root: string, variant: 'top' | 'side', sponsors?: readonly { name: string, url: string, logo: string, tagline: string }[] }} options
 * @returns {string}
 */
export function renderSponsorBox({ root, variant, sponsors = SITE_SPONSORS }) {
  const items = [...sponsors.map((s) => sponsorItem(s, root)), ctaItem(root)];
  return `<aside class="guide-sponsors sponsor-${variant}" aria-label="Sponsors">
<p class="sponsor-h">SPONSORS</p>
<ul class="sponsor-list">
${items.join('\n')}
</ul>
</aside>`;
}
