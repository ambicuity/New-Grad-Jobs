import { useMemo } from 'react';
import { exploreResults, selectIncludes } from '../lib/explore-results.js';

export function useExploreResults(rows, spec, now, enabled = true) {
  // Exclusions, dates and facets can only narrow the include matches. Keep
  // the original candidates so removing an exclusion restores every match.
  const { include } = spec;
  const candidates = useMemo(() => enabled ? selectIncludes(rows, include) : null, [enabled, rows, include]);
  return useMemo(() => candidates && exploreResults(candidates.rows,
    { ...spec, include: candidates.include }, now), [candidates, spec, now]);
}
