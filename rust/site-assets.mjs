// Collect the site's existing static styling and page data for the standalone Rust build.
import { readFileSync, writeFileSync } from 'node:fs';
import { JOB_PAGE_CSS, JOB_PAGE_CSP, legalLinksHtml, REPO_URL } from '../site/scripts/seo/render.mjs';
import { CF_BEACON_TAG } from '../site/scripts/seo/web-analytics.mjs';

import { CATEGORY_TYPE } from '../site/src/lib/taxonomy.js';
import { LEGAL_PAGES } from '../site/scripts/seo/legal.mjs';
import { SECTION_ORDER, GUIDE_FORMATS, READING_PATHS, legalDisclaimerHtml } from '../site/scripts/seo/guides.mjs';
import { GUIDE_PAGE_CSP, GUIDE_PAGE_CSS, GUIDE_BOOT } from '../site/scripts/seo/guides-style.mjs';
import { EVIDENCE_LEVELS } from '../site/scripts/seo/markdown.mjs';
import { renderSponsorBox } from '../site/scripts/seo/sponsor-box.mjs';

import { SPONSOR_PAGE_CSS } from '../site/scripts/seo/sponsor.mjs';
import { staticPageCsp } from '../site/scripts/seo/render.mjs';
import {
  CURRENT_SPONSORS, DONATE_URL, SPONSOR_CONTACT_EMAIL, SPONSOR_MEMBERSHIP_URL, SPONSOR_MIN_MONTHS,
  SPONSOR_REQUEST_URL, SPONSOR_TIERS,
} from '../site/src/data/sponsors.js';

const sponsor = {
  css: SPONSOR_PAGE_CSS, csp: staticPageCsp(SPONSOR_PAGE_CSS),
  sponsors: CURRENT_SPONSORS, tiers: SPONSOR_TIERS, email: SPONSOR_CONTACT_EMAIL,
  membership: SPONSOR_MEMBERSHIP_URL, donate: DONATE_URL, months: SPONSOR_MIN_MONTHS, request: SPONSOR_REQUEST_URL,
};
const landing = { roles: CATEGORY_TYPE };
const content = {
  policies: LEGAL_PAGES.map(p => p.slug), sections: SECTION_ORDER, formats: GUIDE_FORMATS,
  paths: READING_PATHS, evidence: EVIDENCE_LEVELS, disclaimer: legalDisclaimerHtml(),
  css: GUIDE_PAGE_CSS, csp: GUIDE_PAGE_CSP, boot: GUIDE_BOOT,
  top: renderSponsorBox({root:'../../',variant:'top'}),
  side: renderSponsorBox({root:'../../',variant:'side'}),
  indexTop: renderSponsorBox({root:'../',variant:'top'}),
};
const page = { css: JOB_PAGE_CSS, csp: JOB_PAGE_CSP, legal: legalLinksHtml('../../'), repo: REPO_URL, beacon: CF_BEACON_TAG };
for (const [name, value] of Object.entries({ page, landing, content, sponsor })) {
  const file = new URL(`./${name}.json`, import.meta.url);
  const data = JSON.stringify(value) + '\n';
  if (process.argv.includes('--write')) writeFileSync(file, data);
  else if (readFileSync(file, 'utf8') !== data) throw Error('Refresh the site assets with node rust/site-assets.mjs --write');
}
