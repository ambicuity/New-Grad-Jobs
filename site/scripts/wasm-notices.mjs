// Match the locked browser dependency graph. The native scraper, tests, build
// scripts and procedural macros do not ship in the browser.
import { execFileSync } from 'node:child_process';
import { copyFile, readFile } from 'node:fs/promises';
import { dirname, join } from 'node:path';

function browserCrates(cwd) {
  const { packages, resolve } = JSON.parse(execFileSync('cargo', [
    'metadata', '--format-version=1', '--locked', '--offline', '--filter-platform', 'wasm32-unknown-unknown',
  ], { cwd, encoding: 'utf8' }));
  const byId = new Map(packages.map(pkg => [pkg.id, pkg]));
  const nodes = new Map(resolve.nodes.map(node => [node.id, node]));
  const included = new Set([resolve.root]);
  for (const id of included) {
    for (const dep of nodes.get(id).deps) {
      if (!dep.dep_kinds.some(edge => edge.kind === null)) continue;
      if (byId.get(dep.pkg).targets.some(target => target.kind.includes('proc-macro'))) continue;
      included.add(dep.pkg);
    }
  }
  return packages.filter(pkg => included.has(pkg.id) && pkg.id !== resolve.root);
}

export async function wasmNotices(cwd, dist) {
  const rust = execFileSync('rustc', ['--print', 'sysroot'], { cwd, encoding: 'utf8' }).trim();
  await copyFile(join(rust, 'share/doc/rust/COPYRIGHT-library.html'), join(dist, 'rust-library-notices.txt'));
  const sections = ['WebAssembly dependencies', 'Rust standard library notices (HTML source) — rust-library-notices.txt'];
  for (const pkg of browserCrates(cwd)) {
    const files = ['LICENSE-MIT'];
    switch (pkg.license) {
      case 'MIT':
      case 'MIT OR Apache-2.0':
      case 'Unlicense OR MIT':
        break;
      case '(MIT OR Apache-2.0) AND Unicode-3.0':
        files.push('LICENSE-UNICODE');
        break;
      default:
        throw Error(`Review browser licence for ${pkg.name} ${pkg.version} (${pkg.license})`);
    }
    const texts = await Promise.all(files.map(file => readFile(join(dirname(pkg.manifest_path), file), 'utf8')));
    sections.push(`${pkg.name} ${pkg.version} — ${pkg.license}\n${texts.join('\n').trim()}`);
  }
  return sections.join('\n\n') + '\n';
}
