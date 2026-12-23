// The downloader and hybrid build share one explicit list of published files.
import { DESCRIPTION_SHARD_KEYS } from '../src/lib/descriptions.js';
import { CATEGORY_TYPE } from '../src/lib/taxonomy.js';

const categories = Object.keys(CATEGORY_TYPE).filter(id => id !== 'other').map(id => id.replaceAll('_', '-'));
export const PUBLIC_DATA = Object.freeze([
  'jobs-index.json', 'jobs.json', 'jobs-extended.json', 'corpus-index.json', 'health.json', 'feed.xml',
  ...[...categories, 'remote', 'no-visa-restriction'].map(slug => `feeds/${slug}.xml`),
  ...DESCRIPTION_SHARD_KEYS.map(key => `descriptions/${key}.json`),
]);
