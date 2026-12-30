// Exercise the published single-file Calc build. No server, browser or network is needed.
// Expected values are Hart Office results checked against a fresh OpenOffice 4.1.17 calculation.
import assert from 'node:assert/strict';
import { readFileSync, writeFileSync } from 'node:fs';

const cases = JSON.parse(readFileSync(new URL('formula-cases.json', import.meta.url), 'utf8'));
const page = readFileSync(new URL('../dist/calc.html', import.meta.url), 'utf8');
const moduleBytes = Buffer.from(page.match(/const WASM_B64="([^"]+)"/)[1], 'base64');
const { instance: { exports: engine } } = await WebAssembly.instantiate(moduleBytes);
const bytes = () => Buffer.from(new Uint8Array(engine.memory.buffer, engine.out_ptr(), engine.out_len()));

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

function compare() {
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

engine.wb_new();
send('wb_paste', [0, 0, 0], Buffer.from(cases.map(([expr]) => '=' + expr).join('\n')));
compare();
assert.equal(engine.wb_save(), 1);
const workbook = bytes();
assert.equal(send('wb_load', [], workbook), 1);
compare();
engine.wb_info();
const { load } = JSON.parse(bytes().toString());
assert.equal(load.unsupported, 0);
assert.equal(load.differing, 0);
assert.equal(load.compared, cases.length);
if (process.argv[2]) writeFileSync(process.argv[2], workbook, { flag: 'wx' });
console.log(cases.length + ' formula rows matched before and after ODS reopen.');
