'use strict';

function openAnalysis(headings, readRows, $) {
  const dialog = $('analysis'), table = $('summary');
  const filter = $('filterColumn'), query = $('filterText'), group = $('groupColumn');
  const value = $('valueColumn'), operation = $('aggregate'), status = $('analysisStatus');
  const previous = $('previousPage'), next = $('nextPage'), download = $('exportSummary');
  const size = 100;
  let page = 0, generation = 0, output = [], headers = [], largest = 0;
  function columns(select, extra) {
    select.replaceChildren();
    if (extra) select.append(new Option(extra, '-1'));
    headings.forEach((heading, i) => select.append(new Option(heading, String(i))));
  }
  columns(filter, 'All columns');
  columns(group, 'Show rows');
  columns(value);
  value.selectedIndex = headings.length - 1;
  query.value = '';
  operation.selectedIndex = 0;

  function render() {
    table.replaceChildren();
    const grouped = group.value !== '-1';
    const row = table.insertRow();
    for (const label of grouped ? [...headers, 'Magnitude'] : headers) {
      const cell = document.createElement('th');
      cell.textContent = label;
      row.append(cell);
    }
    for (const fields of output.slice(page * size, (page + 1) * size)) {
      const row = table.insertRow();
      for (const field of fields) row.insertCell().textContent = field;
      if (grouped) {
        const chart = row.insertCell();
        chart.className = 'chart';
        const bar = document.createElement('meter');
        bar.max = largest || 1;
        bar.value = Math.abs(Number(fields[1]));
        bar.title = fields[1];
        chart.append(bar);
      }
    }
    previous.disabled = page === 0;
    next.disabled = (page + 1) * size >= output.length;
    download.disabled = !output.length;
    table.parentElement.scrollTop = 0;
  }

  async function update() {
    const run = ++generation;
    const filterIndex = Number(filter.value), groupIndex = Number(group.value), valueIndex = Number(value.value);
    const needle = query.value.toLowerCase(), method = operation.value;
    const grouped = groupIndex >= 0;
    value.disabled = operation.disabled = !grouped;
    previous.disabled = next.disabled = download.disabled = true;
    const groups = new Map(), rows = [];
    let scanned = 0, matched = 0;
    for await (const row of readRows()) {
      if (++scanned % 4096 === 0) {
        status.textContent = 'Reading ' + scanned.toLocaleString() + ' rows…';
        await new Promise(requestAnimationFrame);
        if (run !== generation) return;
      }
      if (needle && !row.some((cell, index) => (filterIndex < 0 || index === filterIndex)
        && cell.text.toLowerCase().includes(needle))) continue;
      matched++;
      if (!grouped) {
        rows.push(row.map(cell => cell.text));
        continue;
      }
      const key = row[groupIndex].text;
      if (!groups.has(key)) groups.set(key, { count: 0, total: 0, min: Infinity, max: -Infinity });
      const stats = groups.get(key), amount = row[valueIndex].number;
      if (amount !== null) {
        stats.count++;
        stats.total += amount;
        stats.min = Math.min(stats.min, amount);
        stats.max = Math.max(stats.max, amount);
      }
    }
    largest = 0;
    for (const [key, stats] of groups) {
      let result = stats.total;
      if (method === 'Count') result = stats.count;
      if (method === 'Average') result = stats.total / stats.count;
      if (method === 'Min') result = stats.min;
      if (method === 'Max') result = stats.max;
      const shown = Number.isFinite(result) ? String(Number(result.toPrecision(15))) : '';
      largest = Math.max(largest, Math.abs(Number(shown)));
      rows.push([key, shown]);
    }
    headers = grouped ? [headings[groupIndex], method + ' of ' + headings[valueIndex]] : headings;
    output = rows;
    page = 0;
    status.textContent = matched.toLocaleString() + ' of ' + scanned.toLocaleString() + ' rows'
      + (grouped ? ' · ' + groups.size.toLocaleString() + ' groups' : '');
    render();
  }

  previous.onclick = () => { page--; render(); };
  next.onclick = () => { page++; render(); };
  for (const select of [filter, group, value, operation]) select.onchange = update;
  query.oninput = update;
  dialog.onclose = () => { generation++; output = []; table.replaceChildren(); };
  download.onclick = () => {
    const csv = fields => fields.map(field => {
      const safe = /^[=+@-]/.test(field) && !Number.isFinite(Number(field)) ? "'" + field : field;
      return '"' + safe.replaceAll('"', '""') + '"';
    }).join(',') + '\r\n';
    const blob = new Blob([csv(headers), ...output.map(csv)], { type: 'text/csv;charset=utf-8' });
    const link = document.createElement('a');
    link.href = URL.createObjectURL(blob);
    link.download = 'Analysis.csv';
    link.click();
    setTimeout(() => URL.revokeObjectURL(link.href), 30000);
  };
  dialog.showModal();
  update();
}
