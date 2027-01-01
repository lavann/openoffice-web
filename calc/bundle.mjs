// Bundles the page, script, styles and WebAssembly engine into one self-contained file.
import { mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { standaloneCalc } from './standalone.mjs';

const here = dirname(fileURLToPath(import.meta.url));
const wasm = readFileSync(join(here, 'web', 'calc.wasm'));
const html = standaloneCalc(wasm);

mkdirSync(join(here, 'dist'), { recursive: true });
writeFileSync(join(here, 'dist', 'calc.html'), html);
console.log(`dist/calc.html: ${(html.length / 1024).toFixed(0)} KB (engine ${(wasm.length / 1024).toFixed(0)} KB)`);
