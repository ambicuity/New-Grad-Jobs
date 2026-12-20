import { expect, it, vi } from 'vitest';
import { CATEGORY_TYPE } from '../src/lib/taxonomy.js';

it('downloads every published feed and description shard for a site rebuild', async () => {
  const files = [];
  vi.doMock('node:fs/promises', () => ({ mkdir: vi.fn(), writeFile: vi.fn() }));
  vi.stubGlobal('fetch', async (url) => {
    files.push(new URL(url).pathname);
    return new Response('ok');
  });
  try {
    await import('../scripts/fetch-data.mjs');
    expect(files).toEqual(expect.arrayContaining(['/jobs.json', '/jobs-index.json', '/corpus-index.json',
      '/jobs-extended.json', '/health.json', '/feed.xml', '/feeds/remote.xml', '/feeds/no-visa-restriction.xml']));
    for (const id of Object.keys(CATEGORY_TYPE).filter((key) => key !== 'other')) {
      expect(files).toContain('/feeds/' + id.replaceAll('_', '-') + '.xml');
    }
    for (const hex of '0123456789abcdef') expect(files).toContain('/descriptions/' + hex + '.json');
    expect(new Set(files).size).toBe(files.length);
  } finally {
    vi.unstubAllGlobals();
    vi.doUnmock('node:fs/promises');
  }
});
