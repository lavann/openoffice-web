// Exercise the published single-file Calc build. No server, browser or network is needed.
// Expected values are Hart Office results. See docs/calc-workflows.md for native differences.
import assert from 'node:assert/strict';
import { mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';

const profile = process.argv[2] === '--openoffice';
const exportAll = process.argv[2] === '--workbooks' || (profile && process.argv[3] !== undefined);
const native = profile ? await import('./native-coverage.mjs') : null;
const directory = exportAll ? process.argv[3] : undefined;
if (exportAll) {
  assert(directory && process.argv.length === 4, 'Use --workbooks with a new directory');
  mkdirSync(directory);
}
function keep(label, data) {
  if (!exportAll) return;
  assert(/^[a-zA-Z0-9_-]+$/.test(label), 'Invalid fixture name');
  writeFileSync(join(directory, label + '.ods'), data, { flag: 'wx' });
}

const baseline = JSON.parse(readFileSync(new URL('formula-cases.json', import.meta.url), 'utf8'));
const groups = JSON.parse(readFileSync(new URL('catalogue-cases.json', import.meta.url), 'utf8'));
const page = readFileSync(new URL('../dist/calc.html', import.meta.url), 'utf8');
const moduleBytes = Buffer.from(page.match(/const WASM_B64="([^"]+)"/)[1], 'base64');
const { instance: { exports: engine } } = await WebAssembly.instantiate(moduleBytes);
const bytes = () => Buffer.from(new Uint8Array(engine.memory.buffer, engine.out_ptr(), engine.out_len()));

// This tests recognition via the real picker API. It does not certify
// accepted arguments, results or file compatibility for every listed name.
const catalogue = JSON.parse(readFileSync(new URL('openoffice-4.1.17-functions.json', import.meta.url),'utf8'));
engine.wb_function_names();
const names = new Set(bytes().toString().trim().split('\n'));
assert.equal(new Set(catalogue).size, 398);
assert.deepEqual(catalogue.filter(name => !names.has(name)), []);
console.log(catalogue.length + ' native catalogue names available in the function picker.');

function send(name, args, data) {
  const ptr = engine.calc_alloc(data.length);
  try {
    new Uint8Array(engine.memory.buffer, ptr, data.length).set(data);
    const result = engine[name](...args, ptr, data.length);
    assert(result >= 0, name + ' failed');
    return result;
  } finally {
    engine.calc_free(ptr, data.length);
  }
}

function compare(cases) {
  engine.wb_analysis_screen(0, 0, 0, cases.length, 1);
  const rows = bytes().toString().trimEnd().split('\n');
  assert.equal(rows.length, cases.length);
  for (const [index, row] of rows.entries()) {
    const [r, c, kind, raw, , text] = row.split('\t');
    const [expression, expectedKind, expected] = cases[index];
    const address = 'A' + (index + 1) + ' ' + expression;
    assert.deepEqual([Number(r), Number(c)], [index, 0], address);
    assert.equal(kind, expectedKind, address);
    if (kind === 'n') {
      const tolerance = 1e-10 * Math.max(1, Math.abs(expected));
      assert(raw && Math.abs(Number(raw) - expected) <= tolerance,
        address + ' expected ' + expected + ', received ' + raw);
    } else {
      assert.equal(JSON.parse(text), expected, address);
    }
  }
}

function exercise(label, cases, path) {
  engine.wb_new();
  if (profile) {
    engine.wb_use_openoffice_417(1);
    cases = native.nativeCases(cases);
  }
  send('wb_paste', [0, 0, 0], Buffer.from(cases.map(([expr]) => '=' + expr).join('\n')));
  compare(cases);
  assert.equal(engine.wb_save(), 1);
  const workbook = bytes();
  assert.equal(send('wb_load', [], workbook), 1);
  compare(cases);
  engine.wb_info();
  const { load } = JSON.parse(bytes().toString());
  if (profile) {
    assert.equal(JSON.parse(bytes().toString()).openOffice417, true);
    engine.wb_recalc_all();
    compare(cases);
  }
  assert.equal(load.unsupported, 0);
  assert.equal(load.differing, 0);
  assert.equal(load.compared, cases.length);
  if (!profile && (label === 'eng' || label === 'odd')) {
    assert.equal(engine.wb_compatible_copy(), 1, 'OpenOffice copy of ' + label);
    const copy = bytes();
    compare(cases);
    assert.equal(send('wb_load', [], copy), 1);
    compare(cases);
    keep(label + '-copy', copy);
    console.log(label, cases.length, 'OpenOffice-copy rows matched after reopen.');
  }
  keep(label, workbook);
  if (path) writeFileSync(path, workbook, { flag: 'wx' });
  console.log(label, cases.length + ' formula rows matched before and after ODS reopen.');
}

// Each group preserves its original row numbers, including references to
// input cells. A positional path keeps the original combined workbook.
exercise('baseline', baseline, exportAll || profile ? undefined : process.argv[2]);
for (const [label, rows] of Object.entries(groups)) exercise(label, rows);

// A volatile sample must test bounds and the relationship between dates,
// rather than require a repeat of an earlier random draw or time of day.
engine.wb_new();
engine.wb_now(Date.UTC(2026,11,30,12,0,0));
send('wb_paste', [0,0,0], Buffer.from('=TODAY()\n=NOW()\n=RAND()\n=RANDBETWEEN(3;7)'));
for (let i=0; i<10; i++) {
  engine.wb_recalc_all();
  engine.wb_analysis_screen(0,0,0,4,1);
  const [today, now, rand, between] = bytes().toString().trimEnd().split('\n').map(row => Number(row.split('\t')[3]));
  assert.equal(today,46386);
  assert.equal(now,today+0.5);
  assert(rand>=0 && rand<1);
  assert(Number.isInteger(between) && between>=3 && between<=7);
}
console.log('Ten clock and random range checks passed.');

if (profile) {
  const report = native.checkCatalogue({
    engine, catalogue, groups:{baseline, ...groups}, send, bytes, keep, compare,
  });
  if (directory) writeFileSync(join(directory, 'calc-function-examples.md'), report, {flag:'wx'});
  else assert.equal(report, readFileSync(new URL('../../docs/calc-function-examples.md', import.meta.url), 'utf8').replaceAll('\r\n','\n'));
}
