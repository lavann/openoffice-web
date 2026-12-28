// Bundles the page, script, styles and WebAssembly engine into one self-contained file.
import { createHash } from 'node:crypto';
import { mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const here = dirname(fileURLToPath(import.meta.url));
// Line endings are normalised so the hashes match what the browser sees after parsing.
const read = name => readFileSync(join(here, 'web', name), 'utf8').replace(/\r\n?/g, '\n');
const hash = text => `'sha256-${createHash('sha256').update(text, 'utf8').digest('base64')}'`;

const wasm = readFileSync(join(here, 'web', 'calc.wasm'));
const style = read('style.css');
const script = `const WASM_B64="${wasm.toString('base64')}";\n${read('engine.js')}\n${read('display.js')}\n${read('analysis.js')}\n${read('app.js')}`;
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

const html = read('index.html')
  .replace('{{CSP}}', () => csp)
  .replace('{{STYLE}}', () => style)
  .replace('{{SCRIPT}}', () => script);

mkdirSync(join(here, 'dist'), { recursive: true });
writeFileSync(join(here, 'dist', 'calc.html'), html);
console.log(`dist/calc.html: ${(html.length / 1024).toFixed(0)} KB (engine ${(wasm.length / 1024).toFixed(0)} KB)`);
