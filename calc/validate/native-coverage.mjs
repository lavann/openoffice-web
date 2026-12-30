// Argument-level examples for the 4.1.17 installation. Keep the standard
// Hart Office comparison in formula-cases.mjs unchanged.
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';

// Values observed in native recalculation for the four differing arguments.
// Other engineering rows are still checked at the original 1e-10 tolerance.
const native = new Map([
  ['BESSELK(1;0)', 0.4210244416821912],
  ['BESSELK(0.5;1)', 1.6564411250972815],
  ['BESSELK(2;2)', 0.25375976],
  ['BESSELK(3.5;3)', 0.05916181799134818],
]);

export function nativeCases(cases) {
  return cases.map(([expr, kind, expected]) => {
    if (native.has(expr)) return [expr, 'n', native.get(expr)];
    if (/^ODDF(PRICE|YIELD)\(/.test(expr)) return [expr, 'e', '#VALUE!'];
    return [expr, kind, expected];
  });
}

// These additional examples check calls otherwise covered by compound
// expressions or error cases. The first five rows are input data.
const additional = [
  ['"Code"', 't', 'Code'], ['7', 'n', 7], ['12', 'n', 12],
  ['"Code"', 't', 'Code'], ['7', 'n', 7],
  ['DGET(A1:A3;1;A4:A5)', 'n', 7], ['HLOOKUP(A2;A2:A3;2;0)', 'n', 12],
  ['MUNIT(1)', 'n', 1], ['CURRENT()', 'e', 'Err:518'],
  ['TODAY()', 'n', 'Local date'], ['NOW()', 'n', 'Local date and time'],
  ['RAND()', 'n', '0 ≤ x < 1'], ['RANDBETWEEN(3;7)', 'n', 'Integer from 3 to 7'],
  ['NA()', 'e', '#N/A'], ['2+CURRENT()', 'n', 4],
];

export function checkCatalogue({ engine, catalogue, groups, send, bytes, keep, compare }) {
  const results = new Map();
  const types = { n:'Number', b:'Boolean', t:'Text', e:'Error' };
  function register(label, address, row) {
    const [formula, kind, expected] = row;
    const name = /^([A-Z_][A-Z_0-9.]*)\(/i.exec(formula)?.[1]?.toUpperCase();
    if (!name) return;
    assert(catalogue.includes(name), name);
    assert(types[kind], name + ' result type');
    if (!results.has(name)) results.set(name, []);
    results.get(name).push({ cell:label + '.' + address, formula, kind, expected });
  }
  for (const [label, cases] of Object.entries(groups)) {
    nativeCases(cases).forEach((row, i) => register(label, 'A' + (i+1), row));
  }
  assert.equal(results.size, 390);
  engine.wb_new();
  engine.wb_use_openoffice_417(1);
  const input = additional.map(([expr]) => '=' + expr).join('\n');
  send('wb_paste', [0,0,0], Buffer.from(input));
  for (let phase=0; phase<2; phase++) {
    for (let i=0; i<32; i++) {
      engine.wb_recalc_all();
      compare(additional.slice(0,9));
      engine.wb_analysis_screen(0,9,0,6,1);
      const rows = bytes().toString().trimEnd().split('\n').map(r => r.split('\t'));
      assert.deepEqual(rows.map(row => row[2]), ['n','n','n','n','e','n']);
      const [today, now, rand, between] = rows.map(r => Number(r[3]));
      assert.equal(today, 46386);
      assert.equal(now, today + 0.5);
      assert(rand >= 0 && rand < 1);
      assert(Number.isInteger(between) && between >= 3 && between <= 7);
      assert.equal(JSON.parse(rows[4][5]), '#N/A');
      assert.equal(Number(rows[5][3]), 4);
    }
    if (!phase) {
      assert.equal(engine.wb_save(), 1);
      const file = bytes();
      keep('supplement', file);
      assert.equal(send('wb_load', [], file), 1);
    }
  }
  additional.forEach((row, i) => register('supplement', 'A' + (i + 1), row));

  // Synthetic local documents. DDE uses the stored value only. Do not
  // enable external updates when opening the cache fixture in another app.
  for (const [label, col, entries] of [
    ['sales-pivot', 4, [[0, 15], [1, 6]]],
    ['cached-dde', 0, [[0, 17]]],
  ]) {
    const workbook = readFileSync(new URL('fixtures/' + label + '.ods', import.meta.url));
    assert.equal(send('wb_load', [], workbook), 1);
    keep(label, workbook);
    for (let phase=0; phase<2; phase++) {
      engine.wb_recalc_all();
      for (const [r, expected] of entries) {
        engine.wb_input(0, r, col);
        const input = bytes().toString();
        assert(input.startsWith(label === 'sales-pivot' ? '=GETPIVOTDATA(' : '=DDE('));
        engine.wb_analysis_screen(0, r, col, 1, 1);
        const row = bytes().toString().split('\t');
        assert.equal(row[2], 'n');
        assert.equal(Number(row[3]), expected);
        if (!phase) register(label, (col ? 'E' : 'A') + (r+1), [input.slice(1), 'n', expected]);
      }
      if (!phase) {
        assert.equal(engine.wb_save(), 1);
        assert.equal(send('wb_load', [], bytes()), 1);
      }
    }
  }
  assert.deepEqual(catalogue.filter(name => !results.has(name)), []);
  const md = [
    '# Calc function examples',
    '',
    'Each row identifies a tested call in the [OpenOffice 4.1.17 replay](calc-workflows.md#replay-the-combined-comparison).',
    'The first worksheet of each named file supplies the data. The tests check results before and after ODS reopen.',
    'Additional cases can cover more arguments or errors. The examples make no claim about untested combinations.',
    '',
    'The native profile reproduces the first-coupon add-in errors. The Hart Office setting calculates numerical values.',
    'Dates and random numbers are property checks. GETPIVOTDATA reads a saved two-axis report.',
    'DDE reads a synthetic cache with updates disabled. It never requests external data.',
    '',
    '| Function | Example input | Result type | Expected result | File and cell | Other tested errors |',
    '| --- | --- | --- | --- | --- | --- |',
  ];
  const code = value => '`' + String(value).replaceAll('|', '\\|').replaceAll('\n', ' ') + '`';
  for (const name of [...catalogue].sort()) {
    const calls = results.get(name);
    const example = calls.find(c => c.kind !== 'e') || calls[0];
    const errors = [...new Set(calls.filter(c => c !== example && c.kind === 'e').map(c => c.expected))];
    md.push('| ' + [name, code('=' + example.formula), types[example.kind], code(example.expected),
      code(example.cell), errors.map(code).join(', ') || '—'].join(' | ') + ' |');
  }
  console.log(results.size + ' native function names exercised with arguments and results.');
  return md.join('\n') + '\n';
}
