// The Rust generator owns the static routes and discovery files.
// Stage inputs in a new directory so a fixture run cannot inherit a cached feed or description.
import { execFileSync } from 'node:child_process';
import { cp, mkdtemp, readFile, rm, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { build, preview } from 'vite';
import config from '../vite.config.js';
import { APP_CSP, ngjSeo } from './seo/vite-plugin.mjs';
import { DEFAULT_SITE_URL } from './seo/generate.mjs';
import { injectPrerender } from './seo/render.mjs';
import { renderThirdPartyLicenses } from './seo/licenses.mjs';
import { writeBrotliSiblings } from './seo/compress.mjs';
import { wasmNotices } from './wasm-notices.mjs';
import { PUBLIC_DATA } from './public-data.mjs';
import '../../rust/site-assets.mjs';

const root = fileURLToPath(new URL('../', import.meta.url));
const serve = process.argv[2] === '--serve';
const output = process.argv[3] === '--out' && process.argv[4];
if (serve ? process.argv.length !== 4 : process.argv.length > 3 && !(output && process.argv.length === 5)) {
  throw Error('Usage: build-rust.mjs [DATA_DIR [--out NEW_DIR]] or build-rust.mjs --serve PORT');
}
const publicDir = serve || !process.argv[2] ? join(root, 'test/fixtures') : resolve(process.argv[2]);
const site = (process.env.NGJ_SITE_URL || DEFAULT_SITE_URL).replace(/\/+$/, '');
// The native renderer creates the destination exclusively. Never clean up
// a caller-supplied path, even if the build fails on an existing directory.
const workspace = output ? null : await mkdtemp(join(tmpdir(), 'ngj-rust-'));
const distDir = output ? resolve(output) : join(workspace, 'dist');

function browserCore(hybrid) {
  const cwd = join(root, '../rust');
  execFileSync('cargo', ['build', '--locked', '--lib', '--release', '--target', 'wasm32-unknown-unknown'],
    { cwd, stdio: 'inherit' });
  execFileSync('wasm-bindgen', ['--target', 'web', '--out-dir', 'target/web',
    'target/wasm32-unknown-unknown/release/ngj_core.wasm'], { cwd, stdio: 'inherit' });
  const bindings = new Map([
    [join(root, 'src/lib/jobs.js'), ['./location.js']],
    [join(root, 'src/lib/explore.js'), ['./location.js', './signals.js']],
    [join(root, 'src/hooks/useJobDescription.js'), ['../lib/descriptions.js']],
  ]);
  return {
    name: 'ngj-wasm',
    enforce: 'pre',
    resolveId(source, importer) {
      if (hybrid) {
        return source === '../../hooks/useExploreResults.js' ? join(root, 'scripts/hybrid-results.mjs') : null;
      }
      if (source === '../../lib/stats.js' && importer === join(root, 'src/components/hiring/DashboardView.jsx')) {
        return join(root, 'scripts/wasm-hiring.mjs');
      }
      if (source === '../../lib/hiring-results.js') return join(root, 'scripts/wasm-hiring.mjs');
      if (source === '../lib/explore-results.js') {
        return join(root, 'scripts/wasm-results.mjs');
      }
      if (bindings.get(importer)?.includes(source)) return join(root, 'scripts/wasm-core.mjs');
      return null;
    },
  };
}

async function assemble() {
  // The fixture server reuses the debug renderer built by rust-ci. A clean
  // release compilation can otherwise exceed Playwright's server timeout.
  execFileSync('cargo', [
    'run', '--locked', ...(serve ? [] : ['--release']), '--manifest-path', join(root, '../rust/Cargo.toml'),
    '--bin', 'ngj', '--', 'seo', publicDir, distDir,
  ], { stdio: 'inherit', env: { ...process.env, NGJ_SITE_URL: site } });
  // Only the experimental main-thread build needs a different homepage CSP.
  const mode = process.env.NGJ_RUST_WASM ?? 'hybrid';
  if (!['hybrid', '0', '1'].includes(mode)) throw Error('NGJ_RUST_WASM must be hybrid, 0 or 1');
  const hybrid = mode === 'hybrid';
  const wasm = hybrid || mode === '1';
  const csp = wasm && !hybrid ? APP_CSP.replace(/script-src [^;]+/, (rule) => rule + " 'wasm-unsafe-eval'") : APP_CSP;
  const { transformIndexHtml } = ngjSeo({ csp });
  const plugins = config.plugins.filter(p => p.name !== 'ngj-seo');
  plugins.push({ name: 'ngj-preview-head', transformIndexHtml });
  if (wasm) plugins.push(browserCore(hybrid));
  await build({ ...config, configFile: false, root, plugins, publicDir: false, worker: { format: 'es' },
    build: { ...config.build, outDir: distDir, emptyOutDir: false } });
  // Standalone scraper exports omit the tracked roster. Fixtures may override it below.
  for (const name of ['CNAME', 'assets', 'boot.js', 'contributors.html', 'contributors.json', 'favicon.svg', 'og-image.png']) {
    await cp(join(root, 'public', name), join(distDir, name), { recursive: true });
  }
  for (const name of [...PUBLIC_DATA, 'reach.json', 'contributors.json']) {
    try { await cp(join(publicDir, name), join(distDir, name)); }
    catch (e) { if (e.code !== 'ENOENT') throw e; }
  }
  const index = join(distDir, 'index.html');
  const fragment = join(distDir, 'prerender.html');
  const result = injectPrerender(await readFile(index, 'utf8'), await readFile(fragment, 'utf8'));
  if (!result.injected) throw Error('Missing Rust homepage list or prerender marker');
  await writeFile(index, result.html);
  await rm(fragment);
  const notices = await renderThirdPartyLicenses(join(root, 'node_modules'), console);
  const rust = wasm ? await wasmNotices(join(root, '../rust'), distDir) : '';
  await writeFile(join(distDir, 'third-party-licenses.txt'), notices + rust);
  await writeBrotliSiblings(distDir);
}

try {
  await assemble();
  console.log(output ? 'Rust site built in' : 'Rust site preview built in', distDir);
  if (serve) {
    const server = await preview({ configFile: false, root, build: { outDir: distDir },
      preview: { host: '127.0.0.1', port: Number(process.argv[3]), strictPort: true } });
    for (const signal of ['SIGINT', 'SIGTERM']) process.once(signal, async () => {
      await server.close();
      await rm(workspace, { recursive: true, force: true });
    });
  }
} catch (e) {
  if (workspace) await rm(workspace, { recursive: true, force: true });
  throw e;
}
