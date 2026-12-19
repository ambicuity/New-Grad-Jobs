import { describe, expect, it } from 'vitest';
import { COUNTRY_CODES, COUNTRY_NAME, countriesOf } from '../src/lib/location.js';
import { mapJob } from '../src/lib/jobs.js';
import { countryCounts, filterJobsExcept } from '../src/lib/filters.js';
import { facetCounts, filterCorpus, parseCorpusPayload } from '../src/lib/explore.js';
import { parseViewState, serializeViewState } from '../src/lib/url-state.js';
import { buildLandingPages } from '../scripts/seo/landing.mjs';

const jobs = COUNTRY_CODES.map((code) => ({
  job_id: code, title: 'Graduate Analyst', company: 'Example', location: COUNTRY_NAME[code],
}));
const hiring = jobs.map((job) => mapJob(job, 0));
const { rows } = parseCorpusPayload({ rows: jobs.map((job) =>
  [job.company, job.title, job.location, 'Lever', '', 'other', 0, 'https://example.org/role']) });
const pages = buildLandingPages(jobs.map((job) => ({ job, posted: null }))).pages.filter((p) => p.kind === 'country');

describe('worldwide country coverage', () => {
  it('gives every ISO country or territory a unique landing page and one count in each view', () => {
    expect(new Set(COUNTRY_CODES).size).toBe(249);
    expect(new Set(pages.map((page) => page.path)).size).toBe(249);
    const expected = new Map(COUNTRY_CODES.map((code) => [code, 1]));
    expect(new Map(countryCounts(hiring))).toEqual(expected);
    expect(new Map(facetCounts(rows, {}, 'countries', (row) => row.countries))).toEqual(expected);
  });

  it.each(COUNTRY_CODES)('%s matches by name and code and round-trips through both filters', (code) => {
    for (const location of [COUNTRY_NAME[code], code, `Remote - ${code}`, `Remote - ${COUNTRY_NAME[code]}`]) {
      expect(countriesOf(location), location).toEqual([code]);
    }
    const page = pages.find((p) => p.boardQuery === `country=${code}`);
    expect(page?.entries.map((entry) => entry.job.job_id)).toEqual([code]);
    const view = parseViewState(`?${page.boardQuery}&xc=${code}`);
    const { filters, explore } = parseViewState(serializeViewState(view));
    expect(filterJobsExcept(hiring, { filters }).map((job) => job.id)).toEqual([code]);
    expect(filterCorpus(rows, explore).map((row) => row.loc)).toEqual([COUNTRY_NAME[code]]);
  });
});

it('canonicalizes lowercase codes and the UK alias without accepting unknown countries', () => {
  const view = parseViewState('?country=UK&country=nz&country=ZZ&xc=uk&xc=cn&xc=zz');
  expect([...view.filters.country]).toEqual(['GB', 'NZ']);
  expect([...view.explore.countries]).toEqual(['GB', 'CN']);
});
