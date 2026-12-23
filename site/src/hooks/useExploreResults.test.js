// @vitest-environment jsdom
import { renderHook } from '@testing-library/react';
import { expect, it } from 'vitest';
import { EMPTY_EXPLORE, parseCorpusPayload } from '../lib/explore.js';
import { useExploreResults } from './useExploreResults.js';

it('reuses include matches for exclusions and restores candidates when filters change', () => {
  const { rows } = parseCorpusPayload({ rows: ['Engineer', 'Senior Engineer', 'Designer'].map(title =>
    ['Acme', title, 'Austin, TX', 'Lever', '2026-09-22', '__proto__', 0, '']) });
  const query = { ...EMPTY_EXPLORE(), include: ['engineer'] };
  let reads = 0;
  const designer = rows[2].title;
  Object.defineProperty(rows[2], 'title', { get() { reads++; return designer; } });
  const { result, rerender } = renderHook(spec => useExploreResults(rows, spec, 1), { initialProps: query });
  expect(result.current.filtered).toEqual(rows.slice(0, 2));
  expect(result.current.counts.roles).toEqual([['__proto__', 2]]);
  const initialReads = reads;
  rerender({ ...query, exclude: ['senior'] });
  expect(result.current.filtered).toEqual([rows[0]]);
  expect(result.current.counts.sources).toEqual([['Lever', 1]]);
  expect(reads).toBe(initialReads);
  rerender(query);
  expect(result.current.filtered).toEqual(rows.slice(0, 2));
  rerender({ ...query, include: ['designer'] });
  expect(result.current.filtered).toEqual([rows[2]]);
  rerender({ ...query, include: ['  ', null] });
  expect(result.current.filtered).toBe(rows);
});
