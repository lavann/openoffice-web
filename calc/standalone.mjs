import { createHash } from 'node:crypto';
import { calcPage, calcScript, calcStyle } from './web-assets.mjs';

export function standaloneCalc(wasm) {
  const hash = text => `'sha256-${createHash('sha256').update(text, 'utf8').digest('base64')}'`;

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

  return calcPage(csp, `<style>${style}</style>`, `<script>${script}</script>`);
}
