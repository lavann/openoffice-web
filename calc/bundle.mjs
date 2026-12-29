// Bundles the page, script, styles and WebAssembly engine into one self-contained file.
import { createHash } from 'node:crypto';
import { mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { calcPage, calcScript, calcStyle } from './web-assets.mjs';

const here = dirname(fileURLToPath(import.meta.url));
const hash = text => `'sha256-${createHash('sha256').update(text, 'utf8').digest('base64')}'`;

const wasm = readFileSync(join(here, 'web', 'calc.wasm'));
const style = calcStyle();
const script = calcScript(`const WASM_B64="${wasm.toString('base64')}";
function calcEngineBytes() {
  return Uint8Array.from(atob(WASM_B64), character => character.charCodeAt(0));
}`);
if (script.includes('</script')) throw new Error('script must not contain a closing script tag');

// No source is allowed for connections, frames, forms or remote scripts: the page cannot send data anywhere.
const csp = [
  "default-src 'none'",
  "worker-src blob:",
  `script-src ${hash(script)} 'wasm-unsafe-eval'`,
  `style-src ${hash(style)}`,
  "base-uri 'none'",
  "form-action 'none'",
].join('; ');

const html = calcPage(csp, `<style>${style}</style>`, `<script>${script}</script>`);

mkdirSync(join(here, 'dist'), { recursive: true });
writeFileSync(join(here, 'dist', 'calc.html'), html);
console.log(`dist/calc.html: ${(html.length / 1024).toFixed(0)} KB (engine ${(wasm.length / 1024).toFixed(0)} KB)`);
