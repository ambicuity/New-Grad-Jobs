import { cleanWords, facetCounts, filterCorpus, rankedCounts } from './explore.js';
import { metroLabels } from './location.js';
import { compileSignals, matchesAny, TRACK_SUFFIX } from './signals.js';

// All five sidebar counts respect the title filter.
export function selectIncludes(rows, include) {
  const matcher = compileSignals(cleanWords(include), TRACK_SUFFIX);
  return { rows: matcher ? rows.filter(row => matchesAny(row.title, matcher)) : rows, include: [] };
}

function increment(counts, name) {
  counts[name] = (counts[name] ?? 0) + 1;
}

// When no sidebar filter is active, count all five groups in one traversal.
// Read office labels directly to avoid allocating an array per posting.
function sharedCounts(rows) {
  // The corpus supplies string keys, including possible names such as
  // "constructor". Use prototype-free counters until ranking the totals.
  const tiers = Object.create(null);
  const roles = Object.create(null);
  const sources = Object.create(null);
  const metros = Object.create(null);
  const countries = Object.create(null);
  for (const row of rows) {
    if (row.tier) increment(tiers, row.tier);
    if (row.cat) increment(roles, row.cat);
    if (row.src) increment(sources, row.src);
    for (const code of row.countries) increment(countries, code);
    for (const office of row.metros) increment(metros, office.label);
  }
  const rank = group => rankedCounts(Object.entries(group));
  return {
    tiers: new Map(rank(tiers)),
    roles: rank(roles),
    sources: rank(sources),
    metros: rank(metros),
    countries: new Map(rank(countries)),
  };
}

export function exploreResults(rows, spec, now) {
  // Without a facet selection every sidebar counts the same rows.
  if (![spec.tiers, spec.roles, spec.sources, spec.metros, spec.countries].some(set => set.size)) {
    const filtered = spec.q || spec.include.length || spec.exclude.length || spec.posted
      ? filterCorpus(rows, spec, { now }) : rows;
    return { filtered, counts: sharedCounts(filtered) };
  }
  const filtered = filterCorpus(rows, spec, { now });
  const counts = {
    tiers: new Map(facetCounts(rows, spec, 'tiers', r => r.tier, { now })),
    roles: facetCounts(rows, spec, 'roles', r => r.cat, { now }),
    sources: facetCounts(rows, spec, 'sources', r => r.src, { now }),
    metros: facetCounts(rows, spec, 'metros', r => metroLabels(r, spec.countries), { now }),
    countries: new Map(facetCounts(rows, spec, 'countries', r => r.countries, { now })),
  };
  return { filtered, counts };
}
