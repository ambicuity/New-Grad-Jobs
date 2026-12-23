import { filterByCompany, filterJobsExcept, filterJobsExceptCompany } from './filters.js';
import { sortJobs } from './sort.js';

const SKIP_METRO = new Set(['metro']);

// Each sidebar stays switchable even when its corresponding filter is active.
export function hiringResults(jobs, options, sort) {
  const preCompanyFiltered = filterJobsExceptCompany(jobs, options);
  const preLocationFiltered = filterJobsExcept(jobs, options, SKIP_METRO);
  const selected = filterByCompany(preCompanyFiltered, options.filters.company);
  return {
    preCompanyFiltered,
    preLocationFiltered,
    filtered: sortJobs(selected, sort.key, sort.dir),
  };
}
