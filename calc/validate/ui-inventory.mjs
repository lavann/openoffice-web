// Check the mapping separately from the native behaviour tests.
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';

const read = path => readFileSync(new URL(path, import.meta.url), 'utf8');
const { commands, properties, filters, registryOnly } = JSON.parse(read('openoffice-4.1.17-ui.json'));
const guide = read('../../docs/calc-inventory.md');
const sources = new Map(['index.html', 'app.js'].map(name => [name, read('../web/' + name)]));
const catalog = new Map(commands.map(([id, label, paths]) => [id, { label, paths }]));
const assessed = new Map();
const counts = { S: 0, P: 0, M: 0, B: 0 };
assert.equal(catalog.size, commands.length, 'Duplicate reference ID');
assert.equal(catalog.size, 650);
assert.equal(filters.length, 30);
assert.equal(Object.values(properties).flat().length, 387);
assert.equal(registryOnly.length, 345);
for (const id of registryOnly) assert(!catalog.has(id), id);

const mapping = guide.split('## Assessment by task')[1].split('## File families')[0];
for (const line of mapping.split(/\r?\n/).filter(line => /^\| [SPMB] \|/.test(line))) {
  const [, status, area, scope, marker, names] = line.split('|').map(x => x.trim());
  if (status === 'S' || status === 'P') {
    const [file, key] = marker.replaceAll('`', '').split('#');
    const needle = file === 'index.html' ? 'id="' + key + '"' : key;
    assert(key && sources.get(file)?.includes(needle), 'Missing marker ' + marker);
  }
  for (const token of names.split(/\s+/)) {
    assert(/^`[^`]+`$/.test(token), token);
    const name = token.slice(1, -1);
    const ids = name.endsWith('.*')
      ? [...catalog.keys()].filter(id => id.startsWith(name.slice(0, -1)))
      : [name];
    assert(ids.length, name);
    for (const id of ids) {
      assert(catalog.has(id), 'Unknown command ' + id);
      assert(!assessed.has(id), 'Repeated command ' + id);
      assessed.set(id, { status, area, scope, marker });
      counts[status]++;
    }
  }
}
for (const id of catalog.keys()) assert(assessed.has(id), 'Missing assessment ' + id);
for (const [status, count] of Object.entries(counts)) {
  assert(guide.includes('| ' + status + ' | ' + count + ' |'), 'Update count for ' + status + ' to ' + count);
}
console.log(commands.length, 'commands', counts);
for (const id of process.argv.slice(2)) {
  assert(catalog.has(id), 'Unknown command ' + id);
  console.log(id, { ...catalog.get(id), ...assessed.get(id) });
}
