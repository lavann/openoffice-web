import { readFileSync } from 'node:fs';

// Match browser newline handling before calculating a CSP hash.
const read = name => readFileSync(new URL(`./web/${name}`, import.meta.url), 'utf8').replace(/\r\n?/g, '\n');

export const calcStyle = () => read('style.css');

export function calcScript(bootstrap) {
  return [bootstrap, ...['engine.js', 'format.js', 'display.js', 'analysis.js', 'pdf.js', 'app.js'].map(read)].join('\n');
}

export function calcPage(csp, style, script) {
  return read('index.html')
    .replace('{{CSP}}', () => csp)
    .replace('{{STYLE}}', () => style)
    .replace('{{SCRIPT}}', () => script);
}
