import { createHash } from 'node:crypto';
import { execFileSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';
import { copyFileSync, cpSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { standaloneCalc } from '../calc/standalone.mjs';
import { calcPage, calcScript, calcStyle } from '../calc/web-assets.mjs';

const [directory, wasmFile = new URL('../calc/web/calc.wasm', import.meta.url)] = process.argv.slice(2);
if (!directory) throw new Error('Usage: node demo/build.mjs <new image context directory> [calc.wasm]');

const sha256 = data => createHash('sha256').update(data).digest('hex');
const output = resolve(directory);
const wasm = readFileSync(wasmFile);
if (!WebAssembly.validate(wasm)) throw new Error('The Calc engine is not a valid WebAssembly binary.');

mkdirSync(output);
const site = join(output, 'site');
cpSync(new URL('./site/', import.meta.url), site, { recursive: true });
for (const name of ['Dockerfile', 'nginx.conf']) {
  copyFileSync(new URL(`./${name}`, import.meta.url), join(output, name));
}
for (const name of ['LICENSE', 'NOTICE']) {
  copyFileSync(new URL(`../${name}`, import.meta.url), join(site, name));
}

const writerBuild = fileURLToPath(new URL('../writer/build.mjs', import.meta.url));
execFileSync(process.execPath, [writerBuild, join(site, 'apps', 'writer')], { stdio: 'inherit' });

const calc = join(site, 'apps', 'calc');
mkdirSync(calc, { recursive: true });
function asset(stem, extension, data) {
  const name = `${stem}-${sha256(data).slice(0, 16)}.${extension}`;
  writeFileSync(join(calc, name), data);
  return name;
}

const wasmName = asset('engine', 'wasm', wasm);
const styleName = asset('calc', 'css', calcStyle());
const scriptName = asset('calc', 'js', calcScript(`async function calcEngineBytes() {
  const response = await fetch(${JSON.stringify(wasmName)}, { credentials: 'omit', redirect: 'error' });
  if (!response.ok) throw new Error('Could not download the Calc engine (HTTP ' + response.status + ').');
  const bytes = await response.arrayBuffer();
  // Apply an additional policy before Calc registers its workbook handlers.
  const policy = document.createElement('meta');
  policy.httpEquiv = 'Content-Security-Policy';
  policy.content = "connect-src 'none'";
  document.head.append(policy);
  return bytes;
}`));

const csp = [
  "default-src 'none'",
  "script-src 'self' 'wasm-unsafe-eval'",
  "style-src 'self'",
  "connect-src 'self'",
  "worker-src blob:",
  "base-uri 'none'",
  "form-action 'none'",
].join('; ');
// The downloaded file has no parent site. Only hosted editors get a
// permanent route to the app launcher, including direct visits to Calc.
function withOfficeHome(html) {
  const header = '<header id="bar" aria-label="Calc tools">';
  if (!html.includes(header)) throw new Error('Calc toolbar missing');
  return html.replace(header, header + '\n  <a id="officeHome" href="/" aria-label="Back to Hart Office" title="Back to Hart Office"><span aria-hidden="true"></span></a>');
}
writeFileSync(join(calc, 'index.html'), withOfficeHome(calcPage(csp,
  `<link rel="stylesheet" href="${styleName}">`,
  `<script src="${scriptName}" defer></script>`)));

// The optional installation is deliberately isolated from regular Calc and Writer.
// Reuse the standalone editor so an already open document never needs new assets.
const offline = join(calc, 'offline');
cpSync(new URL('./offline/', import.meta.url), offline, { recursive: true });
const standalone = standaloneCalc(wasm);
writeFileSync(join(calc, 'download.html'), standalone);
const offlinePage = withOfficeHome(standalone)
  .replace("default-src 'none';", "default-src 'none'; manifest-src 'self';")
  .replace('<strong id="brand">Calc</strong>',
    '<a id="brand" href="./" target="_blank" rel="noopener" title="Manage offline access in a new tab">Calc</a>')
  .replace('<title>Calc</title>', '<title>Hart Office Calc</title>\n' +
    '<meta name="theme-color" content="#153d32">\n<link rel="manifest" href="manifest.json">');
writeFileSync(join(offline, 'calc.html'), offlinePage);
const names = ['index.html', 'setup.css', 'setup.js', 'manifest.json', 'icon-192.png', 'icon-512.png', 'calc.html'];
const files = Object.fromEntries(names.map(name => [
  name, 'sha256-' + createHash('sha256').update(readFileSync(join(offline, name))).digest('base64'),
]));
const worker = readFileSync(new URL('./calc-worker.js', import.meta.url), 'utf8').replace(/\r\n?/g, '\n');
const release = sha256(JSON.stringify(files) + worker);
writeFileSync(join(offline, 'worker.js'), [
  "'use strict';",
  "const PREFIX = 'hart-office-calc-offline-v1-';",
  'const RELEASE = ' + JSON.stringify(release) + ';',
  'const FILES = ' + JSON.stringify(files, null, 2) + ';',
  worker,
].join('\n'));

console.log(`Image context: ${output}`);
console.log(`Calc Wasm SHA-256: ${sha256(wasm)}`);
