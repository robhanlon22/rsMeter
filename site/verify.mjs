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
const picture = readme.match(/<picture>[\s\S]*?<\/picture>/)?.[0];
assert(picture, 'Missing README screenshot');
const light = 'editor/rsMeter-light.png';
const dark = 'docs/manual/rsMeter.png';
const source = picture.match(/<source\b[^>]*>/)?.[0];
const fallback = picture.match(/<img\b[^>]*>/)?.[0];
assert(source?.includes('media="(prefers-color-scheme: light)"') && source.includes(`srcset="${light}"`),
  'Missing light README screenshot');
assert(fallback?.includes(`src="${dark}"`) && picture.indexOf(source) < picture.indexOf(fallback),
  'Missing README fallback after the light screenshot');
assert(fallback.match(/\balt="([^"]*)"/)?.[1].trim(), 'Missing README screenshot description');
for (const file of [light, dark]) {
  assert.equal(readFileSync(file).subarray(0, 8).toString('hex'), '89504e470d0a1a0a', 'Invalid PNG ' + file);
}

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
