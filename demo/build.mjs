import { createHash } from 'node:crypto';
import { execFileSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';
import { copyFileSync, cpSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { join, resolve } from 'node:path';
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
writeFileSync(join(calc, 'index.html'), calcPage(csp,
  `<link rel="stylesheet" href="${styleName}">`,
  `<script src="${scriptName}" defer></script>`));

console.log(`Image context: ${output}`);
console.log(`Calc Wasm SHA-256: ${sha256(wasm)}`);
