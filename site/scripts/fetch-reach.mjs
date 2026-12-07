#!/usr/bin/env node
// Fetch the audience numbers for the /sponsor/ page into public/reach.json:
//   - daily visits and page views from Cloudflare Web Analytics (GraphQL
//     Analytics API), when these are set:
//       CF_ANALYTICS_TOKEN  API token with Account > Account Analytics > Read
//       CF_ACCOUNT_ID       the Cloudflare account id
//       CF_WEB_ANALYTICS_SITE_TAG  the site tag of jobs.riteshrana.engineer
//   - stars and forks of the GitHub repository (GITHUB_TOKEN optional).
// Runs before `vite build` in CI. It never fails the build: anything it cannot
// fetch is left out of reach.json, and the page shows "not reported".

import { mkdir, writeFile } from 'node:fs/promises';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { CF_REACH_QUERY, REACH_FILE, buildReach, reachQueryVariables } from './seo/reach.mjs';

const PUBLIC_DIR = join(dirname(fileURLToPath(import.meta.url)), '..', 'public');
const CF_GRAPHQL_URL = 'https://api.cloudflare.com/client/v4/graphql';
const GITHUB_REPO_URL = 'https://api.github.com/repos/ambicuity/New-Grad-Jobs';
const TIMEOUT_MS = 15_000;

async function postJson(url, body, headers) {
  const res = await fetch(url, {
    method: 'POST',
    headers: { 'Content-Type': 'application/json', ...headers },
    body: JSON.stringify(body),
    signal: AbortSignal.timeout(TIMEOUT_MS),
  });
  if (!res.ok) throw new Error(`HTTP ${res.status}`);
  return res.json();
}

async function getJson(url, headers) {
  const res = await fetch(url, { headers, signal: AbortSignal.timeout(TIMEOUT_MS) });
  if (!res.ok) throw new Error(`HTTP ${res.status}`);
  return res.json();
}

async function fetchCloudflare(env, now) {
  const { CF_ANALYTICS_TOKEN: token, CF_ACCOUNT_ID: accountTag, CF_WEB_ANALYTICS_SITE_TAG: siteTag } = env;
  if (!token || !accountTag || !siteTag) {
    console.warn('[reach] Cloudflare not configured (CF_ANALYTICS_TOKEN, CF_ACCOUNT_ID, CF_WEB_ANALYTICS_SITE_TAG); visitor numbers skipped');
    return null;
  }
  try {
    const response = await postJson(
      CF_GRAPHQL_URL,
      { query: CF_REACH_QUERY, variables: reachQueryVariables({ accountTag, siteTag, now }) },
      { Authorization: `Bearer ${token}` },
    );
    if (Array.isArray(response?.errors) && response.errors.length) {
      console.warn(`[reach] Cloudflare GraphQL error: ${response.errors.map((e) => e?.message).join('; ')}`);
    }
    return response;
  } catch (err) {
    console.warn(`[reach] Cloudflare request failed: ${err.message}`);
    return null;
  }
}

async function fetchGithub(env) {
  const headers = { Accept: 'application/vnd.github+json', 'User-Agent': 'ngj-site-build' };
  if (env.GITHUB_TOKEN) headers.Authorization = `Bearer ${env.GITHUB_TOKEN}`;
  try {
    return await getJson(GITHUB_REPO_URL, headers);
  } catch (err) {
    console.warn(`[reach] GitHub request failed: ${err.message}`);
    return null;
  }
}

async function main() {
  const now = new Date();
  const [cloudflare, github] = await Promise.all([fetchCloudflare(process.env, now), fetchGithub(process.env)]);
  const reach = buildReach({ cloudflare, github, now });
  await mkdir(PUBLIC_DIR, { recursive: true });
  await writeFile(join(PUBLIC_DIR, REACH_FILE), `${JSON.stringify(reach, null, 2)}\n`);
  const days = reach.cloudflare ? reach.cloudflare.daily.length : 0;
  console.log(`[reach] wrote ${REACH_FILE}: ${days} days of visits, GitHub ${reach.github ? 'ok' : 'not reported'}`);
}

main().catch((err) => {
  // The build must not depend on this: report and carry on.
  console.warn(`[reach] skipped: ${err.message}`);
});
