import { describe, expect, it } from 'vitest';
import {
  EMPTY_FILTERS, activeFilterCount, companyCounts, countryCounts, filterByCompany, filterJobsExcept, filterJobsExceptCompany,
  clearNewWindow, matchesQuery, metroCounts, toggleFacet, toggleInSet, toggleVisa,
} from './filters.js';
import { searchHaystack } from './jobs.js';

const job = (over) => {
  const j = {
    id: 'x', co: 'Acme', role: 'Software Engineer', loc: 'Austin, TX',
    type: 'SWE', rmt: 'onsite', visa: true, tier: 'other', metro: 'Austin, TX', country: 'US', nearMiss: [], ...over,
  };
  return { ...j, hay: searchHaystack(j) };
};

const JOBS = [
  job({ id: 'a', co: 'Acme', type: 'SWE', rmt: 'remote' }),
  job({ id: 'b', co: 'Beta', type: 'ML', visa: false, tier: 'faang_plus', loc: 'New York, NY', metro: 'New York, NY' }),
  job({ id: 'c', co: 'Acme', type: 'ML', rmt: 'hybrid', role: 'ML Engineer' }),
  job({ id: 'd', co: 'Gamma', type: 'DATA', tier: 'unicorn', loc: 'Toronto, ON', metro: 'Toronto, ON', country: 'CA' }),
];
const ids = (list) => list.map((j) => j.id);

describe('EMPTY_FILTERS', () => {
  it('returns a fresh object with every facet (incl. company) each call', () => {
    const a = EMPTY_FILTERS();
    const b = EMPTY_FILTERS();
    expect(a).not.toBe(b);
    expect(a.company).not.toBe(b.company);
    expect(Object.keys(a).sort()).toEqual(['company', 'country', 'include', 'metro', 'newWithinHours', 'rmt', 'tier', 'type', 'visa']);
    expect(a.visa).toBeNull();
  });
});

describe('toggles are immutable', () => {
  it('toggleInSet adds then removes without mutating', () => {
    const s = new Set(['a']);
    const added = toggleInSet(s, 'b');
    expect([...added]).toEqual(['a', 'b']);
    expect([...toggleInSet(added, 'a')]).toEqual(['b']);
    expect([...s]).toEqual(['a']);
  });

  it('toggleFacet returns a new filters object', () => {
    const f = EMPTY_FILTERS();
    const next = toggleFacet(f, 'type', 'ML');
    expect(next).not.toBe(f);
    expect(next.type.has('ML')).toBe(true);
    expect(f.type.size).toBe(0);
  });

  it('toggleVisa is tri-state', () => {
    const f = EMPTY_FILTERS();
    const yes = toggleVisa(f, true);
    expect(yes.visa).toBe(true);
    expect(toggleVisa(yes, true).visa).toBeNull();
    expect(toggleVisa(yes, false).visa).toBe(false);
    expect(f.visa).toBeNull();
  });

  it('activeFilterCount counts every user-set facet', () => {
    let f = EMPTY_FILTERS();
    expect(activeFilterCount(f)).toBe(0);
    f = toggleVisa(toggleFacet(toggleFacet(f, 'type', 'ML'), 'company', 'Acme'), false);
    f = toggleFacet(f, 'tier', 'unicorn');
    expect(activeFilterCount(f)).toBe(4);
  });
});

describe('matchesQuery', () => {
  it('matches company, role and location case-insensitively', () => {
    expect(matchesQuery(JOBS[1], 'beta')).toBe(true);
    expect(matchesQuery(JOBS[2], 'ml eng')).toBe(true);
    expect(matchesQuery(JOBS[1], 'NEW YORK')).toBe(true);
    expect(matchesQuery(JOBS[0], 'zzz')).toBe(false);
    expect(matchesQuery(JOBS[0], '')).toBe(true);
    expect(matchesQuery(JOBS[0], '   ')).toBe(true);
  });

  it('requires every whitespace-separated term, in any order', () => {
    expect(matchesQuery(JOBS[2], 'engineer acme')).toBe(true);
    expect(matchesQuery(JOBS[2], 'engineer beta')).toBe(false);
  });

  it('builds the haystack on the fly for rows without one', () => {
    expect(matchesQuery({ co: 'Zed', role: 'R', loc: 'L' }, 'zed')).toBe(true);
  });
});

describe('filterJobsExceptCompany', () => {
  const run = (filters, extra = {}) => ids(filterJobsExceptCompany(JOBS, { filters, ...extra }));

  it('shows everything with no filters', () => {
    expect(run(EMPTY_FILTERS())).toEqual(['a', 'b', 'c', 'd']);
  });

  it('filters by type, remote, visa and tier', () => {
    expect(run(toggleFacet(EMPTY_FILTERS(), 'type', 'ML'))).toEqual(['b', 'c']);
    expect(run(toggleFacet(EMPTY_FILTERS(), 'rmt', 'hybrid'))).toEqual(['c']);
    expect(run(toggleVisa(EMPTY_FILTERS(), false))).toEqual(['b']);
    expect(run(toggleVisa(EMPTY_FILTERS(), true))).toEqual(['a', 'c', 'd']);
    expect(run(toggleFacet(EMPTY_FILTERS(), 'tier', 'faang_plus'))).toEqual(['b']);
  });

  it('applies the search query', () => {
    expect(run(EMPTY_FILTERS(), { q: 'acme' })).toEqual(['a', 'c']);
  });

  it('restricts to saved jobs in saved-only mode', () => {
    expect(run(EMPTY_FILTERS(), { saved: new Set(['c']), savedOnly: true })).toEqual(['c']);
    expect(run(EMPTY_FILTERS(), { saved: new Set(['c']), savedOnly: false })).toEqual(['a', 'b', 'c', 'd']);
  });

  it('ignores the company facet (HIRING NOW stays switchable)', () => {
    expect(run(toggleFacet(EMPTY_FILTERS(), 'company', 'Beta'))).toEqual(['a', 'b', 'c', 'd']);
  });

  it('filters by metro and country', () => {
    expect(run(toggleFacet(EMPTY_FILTERS(), 'metro', 'Austin, TX'))).toEqual(['a', 'c']);
    expect(run(toggleFacet(EMPTY_FILTERS(), 'country', 'CA'))).toEqual(['d']);
    let both = toggleFacet(EMPTY_FILTERS(), 'metro', 'New York, NY');
    both = toggleFacet(both, 'metro', 'Toronto, ON');
    expect(run(both)).toEqual(['b', 'd']);
  });
});

describe('WIDEN SCOPE (near misses)', () => {
  const withNear = [...JOBS, job({ id: 'n1', nearMiss: ['intern_or_coop'] }), job({ id: 'n2', nearMiss: ['intern_or_coop', 'level_iii_plus'] })];
  const run = (filters) => ids(filterJobsExceptCompany(withNear, { filters }));

  it('hides every near miss by default and shows only fully opted-in ones', () => {
    expect(run(EMPTY_FILTERS())).toEqual(['a', 'b', 'c', 'd']);
    expect(run(toggleFacet(EMPTY_FILTERS(), 'include', 'intern_or_coop'))).toEqual(['a', 'b', 'c', 'd', 'n1']);
    const both = toggleFacet(toggleFacet(EMPTY_FILTERS(), 'include', 'intern_or_coop'), 'include', 'level_iii_plus');
    expect(run(both)).toEqual(['a', 'b', 'c', 'd', 'n1', 'n2']);
    expect(activeFilterCount(both)).toBe(2);
  });
});

describe('location facets', () => {
  it('filterJobsExcept can leave the metro/country facets out so their lists stay switchable', () => {
    const f = toggleFacet(toggleFacet(EMPTY_FILTERS(), 'metro', 'Austin, TX'), 'type', 'ML');
    expect(ids(filterJobsExcept(JOBS, { filters: f }, new Set(['company', 'metro', 'country'])))).toEqual(['b', 'c']);
    expect(ids(filterJobsExcept(JOBS, { filters: f }))).toEqual(['c']);
  });

  it('metroCounts and countryCounts skip rows without a value and sort by count then name', () => {
    expect(metroCounts([...JOBS, job({ id: 'e', metro: '' })])).toEqual([['Austin, TX', 2], ['New York, NY', 1], ['Toronto, ON', 1]]);
    expect(countryCounts([...JOBS, job({ id: 'e', country: '' })])).toEqual([['US', 3], ['CA', 1]]);
  });

  it('activeFilterCount counts metro and country', () => {
    const f = toggleFacet(toggleFacet(EMPTY_FILTERS(), 'metro', 'Austin, TX'), 'country', 'US');
    expect(activeFilterCount(f)).toBe(2);
  });
});

describe('company facet', () => {
  it('filterByCompany narrows to selected companies and copies otherwise', () => {
    expect(ids(filterByCompany(JOBS, new Set(['Acme'])))).toEqual(['a', 'c']);
    expect(ids(filterByCompany(JOBS, new Set(['Acme', 'Gamma'])))).toEqual(['a', 'c', 'd']);
    const all = filterByCompany(JOBS, new Set());
    expect(all).toEqual(JOBS);
    expect(all).not.toBe(JOBS);
  });

  it('companyCounts orders companies by job count', () => {
    expect(companyCounts(JOBS)).toEqual([['Acme', 2], ['Beta', 1], ['Gamma', 1]]);
    expect(companyCounts([])).toEqual([]);
  });
});

describe('newWithinHours (?new=<hours>)', () => {
  const NOW = Date.parse('2026-09-25T14:00:00Z');
  const seen = (hoursAgo) => (hoursAgo === null ? null : NOW - hoursAgo * 3600e3);
  const RECENT = [
    job({ id: 'n1', firstSeenTs: seen(1) }),
    job({ id: 'n2', firstSeenTs: seen(23.9) }),
    job({ id: 'o1', firstSeenTs: seen(24.1) }),
    job({ id: 'o2', firstSeenTs: null }),
  ];
  it('keeps only roles first seen within the window, measured from `now`', () => {
    const filters = { ...EMPTY_FILTERS(), newWithinHours: 24 };
    expect(ids(filterJobsExceptCompany(RECENT, { filters, now: NOW }))).toEqual(['n1', 'n2']);
  });
  it('is a no-op when unset', () => {
    expect(ids(filterJobsExceptCompany(RECENT, { filters: EMPTY_FILTERS(), now: NOW }))).toEqual(['n1', 'n2', 'o1', 'o2']);
  });
  it('counts as an active filter and clears without touching the others', () => {
    const filters = { ...toggleFacet(EMPTY_FILTERS(), 'type', 'SWE'), newWithinHours: 72 };
    expect(activeFilterCount(filters)).toBe(2);
    const cleared = clearNewWindow(filters);
    expect(cleared.newWithinHours).toBeNull();
    expect(cleared.type.has('SWE')).toBe(true);
    expect(filters.newWithinHours).toBe(72);
  });
});

it('counts and matches secondary countries without duplicating a posting', () => {
  const jobs = [job({ country: 'GB', countries: ['GB', 'NZ'] })];
  expect(countryCounts(jobs)).toEqual([['GB', 1], ['NZ', 1]]);
  const filters = toggleFacet(EMPTY_FILTERS(), 'country', 'NZ');
  expect(filterJobsExcept(jobs, { filters })).toEqual(jobs);
});
