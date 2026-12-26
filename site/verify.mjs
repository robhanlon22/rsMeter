// Check the staged Pages output without fetching the public manual.
import assert from 'node:assert/strict';
import { readdirSync, readFileSync } from 'node:fs';

const guide = 'https://robhanlon22.github.io/rsAirwindows/meter/';
const api = 'api/rs_meter/';
const read = (path) => readFileSync(path, 'utf8');
const pages = 'target/pages/';
assert.deepEqual(readdirSync(pages).sort(), ['api', 'index.html']);
const entry = read(pages + 'index.html');
for (const link of [
  `rel="canonical" href="${guide}"`,
  `http-equiv="refresh" content="0; url=${guide}"`,
  `<a href="${guide}"`,
  `<a href="${api}"`,
]) {
  assert(entry.includes(link), 'Missing entry link ' + link);
}

const readme = read('README.md');
for (const target of [
  guide,
  guide + 'start/',
  guide + 'rack/',
  'https://robhanlon22.github.io/rsMeter/' + api,
]) {
  assert(readme.includes(`](${target})`), 'Missing README link ' + target);
}
const image = readme.split(/\r?\n/).find((line) => line.startsWith('!['));
assert(image?.endsWith(`](${guide}rsMeter.png)`), 'Unexpected README screenshot');

const index = read(pages + api + 'index.html');
for (const [name, method] of [
  ['Analyzer', 'push'],
  ['Meter', 'process_planar'],
  ['Reader', 'drain'],
  ['Scorer', 'advance'],
]) {
  const file = `struct.${name}.html`;
  assert(index.includes(`href="${file}"`), 'Missing API link ' + file);
  assert(read(pages + api + file).includes(`id="method.${method}"`), `Missing ${name}::${method}`);
}
console.log('Verified the rsMeter guide entry, README and analyzer API links.');
