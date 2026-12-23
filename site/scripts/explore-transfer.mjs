import { cleanWords, postedCutoff } from '../src/lib/explore.js';

// Send only compact dictionary references per posting. The hybrid UI yields between batches.
export function* packRows(rows) {
  const keys = [];
  const ids = new Map();
  function intern(value) {
    let id = ids.get(value);
    if (id === undefined) {
      id = keys.length;
      keys.push(value);
      ids.set(value, id);
    }
    return id;
  }

  const locations = [];
  const byLocation = new Map();
  const records = new Uint32Array(rows.length * 7);
  let cursor = 0;
  for (const row of rows) {
    let office = byLocation.get(row.loc);
    if (office === undefined) {
      office = locations.length;
      byLocation.set(row.loc, office);
      locations.push({
        text: intern(row.loc),
        countries: row.countries.map(intern),
        metros: row.metros.map(m => [intern(m.country), intern(m.label)]),
      });
    }
    records[cursor++] = intern(row.tier);
    records[cursor++] = intern(row.cat);
    records[cursor++] = intern(row.src);
    records[cursor++] = intern(row.posted);
    records[cursor++] = intern(row.co);
    records[cursor++] = intern(row.title);
    records[cursor++] = office;
    if (cursor % (8192 * 7) === 0) yield;
  }
  return { keys, ids, locations, records };
}

export function queryFor({ keys, ids }, spec, now) {
  // Unknown selections must still filter out all rows, unlike an empty selection.
  const selected = set => Array.from(set, key => ids.get(key) ?? keys.length);
  return JSON.stringify({
    include: cleanWords(spec.include),
    exclude: cleanWords(spec.exclude),
    terms: String(spec.q || '').toLowerCase().split(/\s+/).filter(Boolean),
    cutoff: postedCutoff(spec.posted, now) ?? '',
    tiers: selected(spec.tiers),
    roles: selected(spec.roles),
    sources: selected(spec.sources),
    countries: selected(spec.countries),
    metros: selected(spec.metros),
  });
}

export function unpack(rows, keys, indices, counts) {
  const filtered = new Array(indices.length);
  for (let i = 0; i < indices.length; i++) filtered[i] = rows[indices[i]];
  const [tiers, roles, sources, countries, metros] = JSON.parse(counts).map(group =>
    group.map(([id, count]) => [keys[id], count])
      .sort((a, b) => b[1] - a[1] || a[0].localeCompare(b[0])));
  return { filtered, counts: { tiers: new Map(tiers), roles, sources, countries: new Map(countries), metros } };
}
