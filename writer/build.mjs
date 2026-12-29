import { readFileSync, mkdirSync, writeFileSync } from 'node:fs';
import { createHash } from 'node:crypto';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';

const root = fileURLToPath(new URL('./', import.meta.url));
const read = file => readFileSync(join(root, 'web', file), 'utf8').replace(/\r\n?/g, '\n');
const checksum = (bytes, encoding) => createHash('sha256').update(bytes).digest(encoding);
const wasm = readFileSync(join(root, 'web', 'package.wasm'));
if (!WebAssembly.validate(wasm)) throw new Error('Invalid Writer package engine.');
const directory = process.argv[2];
const output = directory || join(root, 'dist');
mkdirSync(output, {recursive: true});

function put(name, bytes) {
  const file = name.replace('.', '-' + checksum(bytes, 'hex').slice(0, 16) + '.');
  writeFileSync(join(output, file), bytes);
  return file;
}

const loader = directory
  ? `async function packageBytes() {
    const response = await fetch('${put('package.wasm', wasm)}', {credentials: 'omit', redirect: 'error'});
    if (!response.ok) throw new Error('Could not load Writer.');
    const bytes = await response.arrayBuffer();
    const lock = document.createElement('meta');
    lock.httpEquiv = 'Content-Security-Policy';
    lock.content = "connect-src 'none'";
    document.head.append(lock);
    return bytes;
  }`
  : `function packageBytes() {return Uint8Array.from(atob("${wasm.toString('base64')}"), c => c.charCodeAt(0));}`;
const script = [loader, read('odt.js'), read('app.js')].join('\n');
if (/<\/script/i.test(script)) throw new Error('Unexpected script closing tag.');
const css = read('style.css');
const policy = [
  "default-src 'none'", "base-uri 'none'", "form-action 'none'", "img-src blob:",
  "style-src 'self' 'unsafe-inline'",
  directory ? "connect-src 'self'" : "connect-src 'none'",
  "script-src 'wasm-unsafe-eval' " + (directory ? "'self'" : "'sha256-" + checksum(script, 'base64') + "'"),
].join('; ');
const html = read('index.html').replace('{{CSP}}', () => policy)
  .replace('{{STYLE}}', () => directory ? '<link rel="stylesheet" href="' + put('writer.css', css) + '">' : '<style>' + css + '</style>')
  .replace('{{SCRIPT}}', () => directory ? '<script src="' + put('writer.js', script) + '" defer></script>' : '<script>' + script + '</script>');
writeFileSync(join(output, directory ? 'index.html' : 'writer.html'), html);
console.log('Writer HTML', Buffer.byteLength(html), 'bytes, SHA-256', checksum(html, 'hex'));
