// Attach the local Rust API and verify links against the final Pages artifact.
import assert from 'node:assert/strict';
import { cpSync, existsSync, readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import config from '../astro.config.mjs';

const api = '../target/doc';
assert(
  existsSync(api + '/rs_meter/index.html'),
  'Run cargo doc --locked --workspace --all-features --no-deps first'
);
cpSync(api, 'dist/api', { recursive: true });
cpSync('../LICENSE', 'dist/LICENSE.txt');
cpSync('../docs/rsMeter.png', 'dist/rsMeter.png');
cpSync('node_modules/@fontsource-variable/inter/LICENSE', 'dist/Inter-LICENSE.txt');
cpSync('node_modules/@lucide/astro/LICENSE', 'dist/Lucide-LICENSE.txt');

const base = new URL(config.base + '/', config.site);
const pages = ['', 'start/', 'changelog/', 'developers/'];
const read = (file) => readFileSync(file, 'utf8');
for (const page of pages) {
  const html = read('dist/' + page + 'index.html');
  const here = new URL(page, base);
  assert(html.includes(`rel="canonical" href="${here}"`), 'Wrong canonical URL for ' + here);
  assert(html.includes('aria-current="page"'), 'Missing navigation state on ' + here);
  for (const [, link] of html.matchAll(/\s(?:href|src)="([^"]+)"/g)) {
    const target = new URL(link, here);
    if (!target.href.startsWith(base.href)) {
      assert(!link.startsWith('/'), 'Outside the rsMeter site: ' + link);
      const source = 'https://github.com/robhanlon22/rsMeter/blob/main/';
      if (target.href.startsWith(source)) {
        assert(
          existsSync('../' + target.pathname.split('/blob/main/')[1]),
          'Missing source: ' + link
        );
      }
      continue;
    }
    const path = target.pathname.slice(base.pathname.length);
    const file = resolve('dist', path + (target.pathname.endsWith('/') ? 'index.html' : ''));
    assert(existsSync(file), 'Missing manual link: ' + link);
    if (target.hash)
      assert(read(file).includes(`id="${target.hash.slice(1)}"`), 'Missing section: ' + link);
  }
}
console.log('Verified the rsMeter manual, source links and Rust API.');
