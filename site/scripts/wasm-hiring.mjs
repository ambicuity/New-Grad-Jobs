// Keep locale-sensitive company ordering in the browser. Tied names share a rank so
// Rust can break ties by job ID in either direction.
import { activeFilterCount } from '../src/lib/filters.js';
import { HiringIndex, posted_order, feed_stats } from '../../rust/target/web/ngj_core.js';
import './wasm-core.mjs';

const indexes = new WeakMap();
const collator = new Intl.Collator(undefined, { sensitivity: 'base' });

function buildIndex(jobs) {
  const names = [...new Set(jobs.map(j => j.co))].sort(collator.compare);
  const ranks = new Map();
  let rank = 0;
  names.forEach((name, i) => {
    if (i && collator.compare(names[i - 1], name) !== 0) rank++;
    ranks.set(name, rank);
  });
  const index = new HiringIndex(JSON.stringify(jobs.map(j => ({
    id: j.id, co: j.co, companyRank: ranks.get(j.co), hay: j.hay,
    type: j.type, tier: j.tier, rmt: j.rmt, visa: j.visa,
    countries: j.countries, metros: j.metros, nearMiss: j.nearMiss,
    postedTs: j.postedTs, firstSeenTs: j.firstSeenTs,
    salary: j.comp[1], currency: j.compCur || 'USD',
  }))));
  indexes.set(jobs, index);
  return index;
}

export function computeStats(jobs, now = Date.now()) {
  const companies = new Map();
  const fields = new Float64Array(jobs.length * 6);
  let pos = 0;
  for (const job of jobs) {
    if (!companies.has(job.co)) companies.set(job.co, companies.size);
    const usd = !job.compCur || job.compCur === 'USD';
    fields[pos++] = Number(job.closed);
    fields[pos++] = companies.get(job.co);
    fields[pos++] = job.postedTs;
    fields[pos++] = Number(job.visa);
    fields[pos++] = usd ? job.comp[0] ?? NaN : NaN;
    fields[pos++] = usd ? job.comp[1] ?? NaN : NaN;
  }
  return JSON.parse(feed_stats(fields, now));
}

export function hiringResults(jobs, { filters, q = '', saved, savedOnly, now }, sort) {
  if (!indexes.has(jobs) && sort.key === 'posted' && !savedOnly && !q && !activeFilterCount(filters)) {
    const dates = new Float64Array(jobs.length);
    const curated = [];
    const ids = jobs.map((job, i) => {
      dates[i] = job.nearMiss.length ? NaN : job.postedTs;
      if (!job.nearMiss.length) curated.push(job);
      return job.id;
    });
    const order = posted_order(JSON.stringify(ids), dates, sort.dir < 0);
    return {
      preLocationFiltered: curated, preCompanyFiltered: curated,
      filtered: Array.from(order, i => jobs[i]),
    };
  }
  const index = indexes.get(jobs) ?? buildIndex(jobs);
  const request = {
    type: [...filters.type], tier: [...filters.tier], rmt: [...filters.rmt], visa: filters.visa,
    country: [...filters.country], metro: [...filters.metro], company: [...filters.company],
    include: [...filters.include], saved: savedOnly ? [...saved] : null,
    since: filters.newWithinHours ? now - filters.newWithinHours * 3600000 : null,
    terms: q.toLowerCase().split(/\s+/).filter(Boolean),
    key: sort.key, dir: sort.dir,
  };
  const result = JSON.parse(index.search(JSON.stringify(request)));
  return Object.fromEntries(Object.entries(result).map(([key, indices]) => [key, indices.map(i => jobs[i])]));
}
