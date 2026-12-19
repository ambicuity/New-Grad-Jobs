// Sponsorship offer and current sponsors: the one place to edit when a sponsor
// joins or leaves. The /sponsor/ page (scripts/seo/sponsor.mjs) renders it.
// Tiers mirror the Buy Me a Coffee membership levels; keep the two in step.

export const SPONSOR_CONTACT_EMAIL = 'contact@riteshrana.engineer';
export const SPONSOR_MEMBERSHIP_URL = 'https://buymeacoffee.com/ritesh.rana/membership';
export const DONATE_URL = 'https://buymeacoffee.com/ritesh.rana';
export const SPONSOR_MIN_MONTHS = 8;
export const SPONSOR_REQUEST_URL = 'https://github.com/ambicuity/New-Grad-Jobs/issues/new?template=sponsor_placement.yml';

/**
 * @typedef {{ id: string, name: string, monthlyUsd: number, placements: readonly string[] }} SponsorTier
 * @type {readonly SponsorTier[]}
 */
export const SPONSOR_TIERS = Object.freeze([
  Object.freeze({
    id: 'readme',
    name: 'README Sponsor',
    monthlyUsd: 55,
    placements: Object.freeze([
      'Your banner or logo, a short description and your link in the sponsor section of the GitHub README',
      'Placed below the top sponsor',
    ]),
  }),
  Object.freeze({
    id: 'readme-top',
    name: 'README Top Sponsor',
    monthlyUsd: 75,
    placements: Object.freeze([
      'Your banner or logo, a short description and your link at the top of the README sponsor section',
    ]),
  }),
  Object.freeze({
    id: 'readme-site',
    name: 'README + Website Sponsor',
    monthlyUsd: 150,
    placements: Object.freeze([
      'Everything in README Top Sponsor',
      'Your logo, name and a one-line tagline in the moving sponsor strip at the top of the job board, jobs.riteshrana.engineer',
      'A sponsor listing on the Guides index and individual guides',
      'Listed on this page',
    ]),
  }),
]);

/**
 * Who sponsors the project now, and where they appear. Sponsors placed on the
 * website ('site') need a `logo` served from public/assets/ (the board's CSP
 * allows same-origin images only) and a one-line, claim-free `tagline`.
 * @type {readonly { name: string, url: string, placements: readonly ('readme' | 'site')[], logo?: string, tagline?: string }[]}
 */
export const CURRENT_SPONSORS = Object.freeze([
  Object.freeze({ name: 'Proxy-Seller', url: 'https://proxy-seller.com/', placements: Object.freeze(['readme']) }),
  Object.freeze({
    name: 'Tailr',
    url: 'https://www.tailr.uk',
    placements: Object.freeze(['readme', 'site']),
    logo: './assets/tailr-mark.svg',
    tagline: 'Rewrites your résumé for each job posting',
  }),
  Object.freeze({
    name: 'Utilio',
    url: 'https://utilio.riteshrana.engineer/',
    placements: Object.freeze(['site']),
    logo: './assets/utilio-icon.svg',
    tagline: 'Free file, PDF, image and code tools that run in your browser',
  }),
  // Website strip, 1 year from 2026-12-09 (through 2027-12-08).
  Object.freeze({
    name: 'ExpertEdge',
    url: 'https://www.expertedge.org/roles/devops-engineer?utm_source=riteshrana&utm_medium=newsletter&utm_campaign=team-partner',
    placements: Object.freeze(['site']),
    logo: './assets/expertedge-mark.svg',
    tagline: 'DevOps courses: Kubernetes, Terraform, Argo CD and OpenTelemetry',
  }),
  // README Sponsor tier, 8 months from 2026-12-08 (through 2027-08-07).
  Object.freeze({
    name: 'Byteful',
    url: 'https://byteful.com/?utm_source=github&utm_medium=github-sponsor&utm_campaign=new_grad_jobs_github_sponsorship',
    placements: Object.freeze(['readme']),
  }),
]);

/** Sponsors shown on the job board itself (the README + Website tier). */
export const SITE_SPONSORS = Object.freeze(CURRENT_SPONSORS.filter((s) => s.placements.includes('site')));
