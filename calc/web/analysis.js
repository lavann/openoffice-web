'use strict';

const pivotMethods = ['Sum', 'Count', 'Average', 'Min', 'Max', 'Count values', 'Product',
  'StDev', 'StDevP', 'Var', 'VarP'];
const comparePivotLabels = new Intl.Collator(undefined, { numeric: true, sensitivity: 'base' }).compare;

function comparePivotMemberOrder(left, right, order) {
  if (!order) return 0;
  return (order.get(left) ?? order.size) - (order.get(right) ?? order.size);
}

function comparePivotParts(left, right, directions = [], manual = [], leftValues = [], rightValues = []) {
  for (let index = 0; index < left.length; index++) {
    const a = left[index], b = right[index];
    const measureOrder = (leftValues[index] ?? 0) - (rightValues[index] ?? 0);
    if (measureOrder) return measureOrder;
    const position = comparePivotMemberOrder(a.text, b.text, manual[index]);
    if (position) return position;
    let order;
    if (Number.isFinite(a.number) && Number.isFinite(b.number)) order = a.number - b.number;
    else if (Number.isFinite(a.number) !== Number.isFinite(b.number)) order = Number.isFinite(a.number) ? -1 : 1;
    else order = comparePivotLabels(a.text, b.text);
    if (order) return order * (directions[index] ?? 1);
  }
  return 0;
}

// Page choices are stored as text in the pivot definition. The
// corresponding heading in the result keeps its numeric cell type.
function pageKey(cell) {
  if (cell?.kind==='t') return cell.text;
  if (cell?.kind==='n') {
    if (cell.raw!==undefined && cell.raw!=='') return cell.raw;
    if (Number.isFinite(cell.number)) return String(cell.number);
  }
  return null;
}
const pageOrder=(a,b)=>a.trim() && b.trim() && Number.isFinite(Number(a)) && Number.isFinite(Number(b))
  ? Number(a)-Number(b) || comparePivotLabels(a,b) : comparePivotLabels(a,b);

const pivotPartsKey = parts => JSON.stringify(parts.map(({ text, number }) => [text, number]));
const samePivotPart = (left, right) => left.text === right.text && left.number === right.number;

const emptyPivotStats = () => ({ count: 0, countValues: 0, total: 0, product: 1, min: Infinity, max: -Infinity, squaredDeviations: 0 });
const subtotalLabels = { 'Count values': 'Count', StDevP: 'StDev', VarP: 'Var' };

function combinePivotStats(target, source) {
  if (target.count && source.count) {
    const difference = target.total / target.count - source.total / source.count;
    target.squaredDeviations += difference ** 2 * target.count * source.count / (target.count + source.count);
  }
  target.squaredDeviations += source.squaredDeviations;
  target.count += source.count;
  target.countValues += source.countValues;
  target.total += source.total;
  target.product *= source.product;
  target.min = Math.min(target.min, source.min);
  target.max = Math.max(target.max, source.max);
  return target;
}

function addPivotObservation(stats, cell) {
  const amount = cell.number;
  if (cell.kind) stats.countValues++;
  if (amount === null) return;
  if (stats.count) {
    const difference = amount - stats.total / stats.count;
    stats.squaredDeviations += difference ** 2 * stats.count / (stats.count + 1);
  }
  stats.count++;
  stats.total += amount;
  stats.product *= amount;
  stats.min = Math.min(stats.min, amount);
  stats.max = Math.max(stats.max, amount);
}

function pivotValueDirection(preset, field, measure) {
  const sort = preset?.fieldValueSort?.get(field);
  return sort && sort.measure === measure ? sort.direction : 0;
}

function pivotResult(stats, aggregation, raw = false) {
  let result = stats.total;
  if (aggregation === 'Count') result = stats.count || NaN;
  if (aggregation === 'Count values') result = stats.countValues || NaN;
  if (aggregation === 'Product') result = stats.count ? stats.product : NaN;
  if (aggregation === 'Average') result = stats.total / stats.count;
  if (aggregation === 'Min') result = stats.min;
  if (aggregation === 'Max') result = stats.max;
  if (aggregation === 'StDev' || aggregation === 'StDevP' || aggregation === 'Var' || aggregation === 'VarP') {
    if (!stats.count) return '';
    const divisor = stats.count - Number(aggregation === 'StDev' || aggregation === 'Var');
    if (!divisor) return '#VALUE!';
    const variance = stats.squaredDeviations / divisor;
    result = aggregation.startsWith('StDev') ? Math.sqrt(variance) : variance;
  }
  if (!Number.isFinite(result)) return '';
  return raw ? result : String(Number(result.toPrecision(15)));
}

function pivotAxisValueWeights(labels, totals, directions, method) {
  if (!directions.some(Boolean)) return new Map();
  const byPrefix = directions.map(direction => direction ? new Map() : null);
  const prefix = (parts, index) => pivotPartsKey(parts.slice(0, index + 1));
  for (const [key, parts] of labels) {
    for (const [index, groups] of byPrefix.entries()) {
      if (!groups) continue;
      const group = prefix(parts, index);
      if (!groups.has(group)) groups.set(group, emptyPivotStats());
      combinePivotStats(groups.get(group), totals.get(key));
    }
  }
  return new Map([...labels].map(([key, parts]) => [
    key, byPrefix.map((groups, index) => groups
      ? directions[index] * (Number(pivotResult(groups.get(prefix(parts, index)), method, true)) || 0)
      : 0),
  ]));
}

function pivotAxisEntries(keys, labels, subtotals, measure) {
  const entries = keys.map(key => ({ key, parts: labels.get(key) }));
  if (!subtotals.length) return entries;
  const expanded = [];
  let start = 0;
  for (const [index, entry] of entries.entries()) {
    expanded.push(entry);
    const next = entries[index + 1];
    if (next && samePivotPart(entry.parts[0], next.parts[0])) continue;
    const members = keys.slice(start, index + 1);
    for (const subtotal of subtotals) {
      const method = subtotal === 'Auto' ? null : subtotal;
      const label = subtotalLabels[method] || method;
      const caption = label ? `${label} - ${measure}` : 'Result';
      const parts = entry.parts.map((part, level) => ({ text: level === 0 ? part.text + ' ' + caption : '', number: null }));
      expanded.push({ parts, keys: members, method, functionCount: subtotals.length });
    }
    start = index + 1;
  }
  return expanded;
}

function pivotSubtotalRows(groups, keys) {
  const result = new Map();
  for (const key of keys) {
    for (const [column, stats] of groups.get(key)) {
      result.set(column, combinePivotStats(result.get(column) || emptyPivotStats(), stats));
    }
  }
  return result;
}

function pivotSubtotalColumn(values, keys) {
  let subtotal;
  for (const key of keys) {
    const stats = values.get(key);
    if (stats) subtotal = combinePivotStats(subtotal || emptyPivotStats(), stats);
  }
  return subtotal;
}

const textComparisons = {
  '=': 'text-equal', '<>': 'text-not-equal', '<': 'text-less',
  '<=': 'text-at-most', '>': 'text-greater', '>=': 'text-at-least',
};
const textFilter = op => op === 'match' || Object.values(textComparisons).includes(op);

function analysisFilter(clauses, join, sizes) {
  const numberMatches = {
    '=': (value, limit) => value === limit, '!=': (value, limit) => value !== limit,
    '<': (value, limit) => value < limit, '<=': (value, limit) => value <= limit,
    '>': (value, limit) => value > limit, '>=': (value, limit) => value >= limit,
  };

  const predicates = clauses.map(({ field, operator, query, caseSensitive }) => {
    if (clauses.length > 1 && field < 0) return null;
    if (operator === 'empty' || operator === '!empty') {
      if (field < 0) return null;
      return row => (row[field].kind === undefined) === (operator === 'empty');
    }
    if (clauses.length > 1 && !query) return null;
    if (textFilter(operator)) {
      const fold = caseSensitive ? value => value : value => value.toLowerCase();
      const needle = fold(query);
      const ordered = operator !== 'match' && operator !== 'text-equal' && operator !== 'text-not-equal';
      if (!needle && (ordered || operator === 'text-not-equal')) return null;
      const collator = ordered && new Intl.Collator(undefined, {
        sensitivity: caseSensitive ? 'variant' : 'accent', caseFirst: 'lower', numeric: false,
      });
      return row => !needle || row.some((cell, column) => {
        if (field >= 0 && column !== field) return false;
        if (operator === 'match') return fold(cell.text).includes(needle);
        if (operator === 'text-equal') return fold(cell.text) === needle;
        if (operator === 'text-not-equal') return fold(cell.text) !== needle;
        // Native ordered text comparisons skip empty cells and numeric values.
        if (cell.kind !== 't') return false;
        const order = collator.compare(cell.text, query);
        switch (operator) {
          case 'text-less': return order < 0;
          case 'text-at-most': return order <= 0;
          case 'text-greater': return order > 0;
          case 'text-at-least': return order >= 0;
        }
        return false;
      });
    }
    const number = query === '' ? NaN : Number(query), compare = numberMatches[operator];
    if (field < 0 || !Number.isFinite(number) || !compare) return null;
    return row => Number.isFinite(row[field].number) ? compare(row[field].number, number) : operator === '!=';
  });
  if (predicates.some(predicate => !predicate)) return null;
  if (join === 'groups') {
    let start = 0;
    const groups = sizes.map(size => {
      const group = predicates.slice(start, start + size);
      start += size;
      return group;
    });
    return row => groups.some(group => group.every(predicate => predicate(row)));
  }
  return join === 'or' ? row => predicates.some(predicate => predicate(row))
    : row => predicates.every(predicate => predicate(row));
}

const filterRowKey = row => JSON.stringify(row.map(cell => cell.text));

async function showPivotRecords(headings,readRows,$,saveOds,detail,index,title,isCurrent) {
  const panel=$('pivotDetails'), data=$('detailRows'), description=$('detailStatus');
  const chosen=detail.columns[index];
  const records=[], filter=$('detailFilter');
  let matches=records;
  filter.disabled=true;
  filter.value='';
  $('detailSave').textContent='Save details as ODS';
  let current=0, count=0;
  const limit=Math.max(1,Math.floor(1000000/Math.max(1,headings.length)));
  const draw = () => {
    data.replaceChildren();
    const header=data.insertRow();
    if (detail.openRow) {
      const th=document.createElement('th');
      th.textContent='Source row';
      header.append(th);
    }
    for (const label of headings) {
      const cell=document.createElement('th');
      cell.textContent=label;
      header.append(cell);
    }
    for (const fields of matches.slice(current,current+100)) {
      const tr=data.insertRow();
      if (detail.openRow) {
        const th=document.createElement('th'), button=document.createElement('button');
        th.scope='row';
        button.type='button';
        button.textContent=String(fields.sourceRow+1);
        const title=detail.sourceName+' row '+button.textContent;
        button.setAttribute('aria-label','Go to '+title);
        button.title='Go to '+title;
        button.onclick=()=>{
          if (!isCurrent()) return;
          panel.close();
          detail.openRow(fields.sourceRow);
        };
        th.append(button);
        tr.append(th);
      }
      for (const field of fields) tr.insertCell().textContent=field.text;
    }
    $('detailPrev').disabled=current===0;
    $('detailNext').disabled=current+100>=matches.length;
    const partial=count>records.length, filtered=matches!==records;
    const shown=matches.length;
    description.textContent=(filtered ? shown+' of ' : '')+count+' source '+(count===1?'row':'rows')+
      (shown ? ' · showing '+(current+1)+'–'+Math.min(current+100,shown) : '')+
      (partial?' · first '+records.length+' retained. Narrow the report to search or export.':'');
    $('detailSave').textContent=filtered?'Save matches as ODS':'Save details as ODS';
    $('detailSave').disabled=!shown || partial;
  };
  $('detailTitle').textContent=title;
  description.textContent='Reading source rows…';
  data.replaceChildren();
  for(const key of ['detailPrev','detailNext','detailSave']) $(key).disabled=true;
  $('detailPrev').onclick=()=>{current-=100;draw();};
  $('detailNext').onclick=()=>{current+=100;draw();};
  $('detailClose').onclick=()=>panel.close();
  $('detailSave').onclick=async()=>{
    const encode=text=>'t'+text.replace(/[\r\n\t\f]/g,' ');
    const lines=[headings.map(encode).join('\t')];
    for (const row of matches) lines.push(row.map(c=>c.number===null ? encode(c.text) : 'n'+c.number).join('\t'));
    try { await saveOds(lines.join('\n')); }
    catch(error) { description.textContent=error.message; }
  };
  filter.oninput=()=>{
    if (filter.disabled || !isCurrent()) return;
    const needle=filter.value.trim().toLocaleLowerCase();
    matches=needle ? records.filter(row=>row.some(field=>field.text.toLocaleLowerCase().includes(needle))) : records;
    current=0;
    draw();
  };
  panel.onclose=()=>{matches=[];records.length=0;data.replaceChildren();};
  panel.showModal();
  let scanned=0;
  for await (const row of readRows(detail.fullText)) {
    if (!isCurrent() || !panel.open) return;
    if (++scanned%4096===0) await new Promise(requestAnimationFrame);
    if (!detail.matches(row)) continue;
    if (!detail.preselected) {
      const key = detail.axes ? pivotPartsKey(detail.axes.rows.map(i=>row[i])) : row[detail.group].text;
      const category = detail.axes ? pivotPartsKey(detail.axes.columns.map(i=>row[i])) : row[detail.pivot].text;
      if (detail.rows && !detail.rows.has(key)) continue;
      if (chosen && !chosen.has(category)) continue;
    }
    count++;
    if (count<=limit) records.push(row);
  }
  if (isCurrent() && panel.open) {
    filter.disabled=!count || count>records.length;
    draw();
  }
}

// A criteria row is one conjunction. Repeated headings let one column
// carry both a lower and an upper bound. Validate before replacing a preview.
function advancedConditions(headings, [labels,...rows], temporalNumber) {
  const names=headings.map(name=>name?.toLowerCase());
  const fields=labels.map(label=>{
    const name=label?.text.toLowerCase();
    const index=names.indexOf(name);
    if (!name || index<0 || names.lastIndexOf(name)!==index)
      throw new Error('Each criteria heading must match exactly one table column.');
    return index;
  });
  const clauses=[], groups=[];
  for (const row of rows) {
    const start=clauses.length;
    row.forEach((cell,i)=>{
      if (!cell || cell.text==='') return;
      if (clauses.length>=8) throw new Error('Load no more than eight conditions.');
      const field=fields[i];
      if (cell.kind==='n') {
        clauses.push({field,operator:'=',query:cell.raw});
        return;
      }
      if (cell.kind!=='t' || /[\r\n\t]/.test(cell.text) || new TextEncoder().encode(cell.text).length>4096)
        throw new Error('Use numbers or short, single-line text conditions.');
      const [,op='',value]=/^(<=|>=|<>|=|<|>)?(.*)$/.exec(cell.text);
      if (!value && (op==='=' || op==='<>')) {
        clauses.push({field,operator:op==='='?'empty':'!empty',query:''});
      } else if (/^(?:\d{4}-\d{2}-\d{2}|\d{1,2}:\d{2}(?::\d{2})?)$/.test(value)) {
        clauses.push({field,operator:op==='<>'?'!=':op||'=',query:String(temporalNumber(value))});
      } else if (/^[+-]?(?:\d+\.?\d*|\.\d+)(?:e[+-]?\d+)?$/i.test(value) && Number.isFinite(Number(value))) {
        clauses.push({field,operator:op==='<>'?'!=':op||'=',query:String(Number(value))});
      } else if (value && !/^[<>=]/.test(value)) {
        clauses.push({field,operator:textComparisons[op || '='],query:value});
      } else throw new Error('Enter text or a number after the comparison operator.');
    });
    if (clauses.length>start) groups.push(clauses.length-start);
  }
  if (!clauses.length) throw new Error('Enter at least one condition under the headings.');
  return {clauses,groups};
}

function openAnalysis(headings, readRows, $, saveOds, preset, applyFilter, filterSeed, copyFilter, insertPivot, readCriteria) {
  const dialog = $('analysis'), table = $('summary');
  const filter = $('filterColumn'), comparison = $('filterOperator'), query = $('filterText'), group = $('groupColumn');
  const matchCase = $('filterMatchCase');
  const additional = $('additionalFilters'), join = $('filterJoin'), joinLabel = $('filterJoinLabel');
  const conditions = [{ field: filter, comparison, query, matchCase }];
  const blankFilter = operator => operator === 'empty' || operator === '!empty';
  const filterIsConfigured = ({ comparison, query }) => blankFilter(comparison.value) || query.value !== '';
  const value = $('valueColumn'), operation = $('aggregate'), status = $('analysisStatus');
  const previous = $('previousPage'), next = $('nextPage'), download = $('exportSummary');
  const pivot = $('pivotColumn');
  const secondRow = $('pivotSecondRow'), secondColumn = $('pivotSecondColumn');
  const totalRight = $('editPivotRight'), totalBottom = $('editPivotBottom');
  $('editPivotRightLabel').hidden = $('editPivotBottomLabel').hidden = !preset?.writePivot;
  totalRight.checked = !!preset?.grandTotals?.right;
  totalBottom.checked = !!preset?.grandTotals?.bottom;
  const selectedTotals = () => preset?.writePivot
    ? { ...preset.grandTotals, right: totalRight.checked, bottom: totalBottom.checked }
    : preset?.grandTotals;
  const savedAxes = preset?.multiAxis;
  const savedSecond = [savedAxes?.rows[1] ?? -1, savedAxes?.columns[1] ?? -1];
  let multiAxis = savedAxes, rowFieldCount = multiAxis?.rows.length ?? 1;
  let axisIndices = new Set();
  const canEditPivotFields = !!preset?.writePivot && preset.defaultAxisLayout && !preset.page;
  const pageColumn = $('pivotPageColumn'), pageSelect = $('pivotPageValue');
  let pageName = preset?.page?.name || '', selectedPage = preset?.page?.selected ?? null, numericPage=false;
  $('pivotPageColumnLabel').hidden = !preset?.writePivot || !!multiAxis;
  pageSelect.replaceChildren(new Option('All items', ''));
  if (selectedPage !== null) pageSelect.add(new Option(selectedPage, selectedPage, false, true));
  pageSelect.onchange = () => { selectedPage = pageSelect.value || null; update(); };
  const exportOds = $('exportOds'), exportPivot = $('exportPivot');
  const exportChart = $('exportChart');
  const filterButton = $('applyGridFilter'), applyPivot = $('applyPivot');
  const copyControls = $('filterCopyOutput'), copySheet = $('filterCopySheet'), copyCell = $('filterCopyCell');
  const copyButton = $('copyFilterResults'), rememberCopy = $('rememberFilterCopy'), uniqueCopy = $('uniqueFilterCopy');
  const autoCopy = $('autoFilterCopy');
  const pivotOutput = $('pivotInsertOutput'), insertButton = $('insertPivot');
  const pivotTotalBottom = $('newPivotTotalBottom'), pivotTotalRight = $('newPivotTotalRight');
  const pivotName = $('newPivotName'), pivotSheet = $('newPivotSheet'), pivotCell = $('newPivotCell');
  pivotOutput.hidden = true;
  if (insertPivot) {
    pivotTotalBottom.checked = pivotTotalRight.checked = false;
    pivotSheet.replaceChildren(...insertPivot.sheets.map(({ name, index }) => new Option(name, String(index))));
    pivotSheet.value = String(insertPivot.sheets.find(item => item.index !== insertPivot.source)?.index ?? insertPivot.sheets[0].index);
    pivotName.value = '';
    pivotCell.value = '';
  }
  const copyName=$('filterCopyName');
  const destinations=(copyFilter?.names || []).filter(item=>item.cell);
  const criteriaNames=(copyFilter?.names || []).filter(item=>!item.cell);
  $('criteriaNames').replaceChildren(...criteriaNames.map(item=>new Option(item.name,item.name)));
  copyName.parentElement.hidden=!destinations.length;
  copyName.replaceChildren(new Option('Enter a cell',''),...destinations.map(({name},i)=>new Option(name,String(i))));
  copyName.onchange=()=>{
    if (!copyName.value) return;
    const target=destinations[Number(copyName.value)];
    copySheet.value=String(target.index);
    copyCell.value=target.cell;
  };
  copySheet.onchange=copyCell.oninput=()=>{ copyName.value=''; };
  copyControls.hidden = !copyFilter;
  if (copyFilter) {
    copySheet.replaceChildren(...copyFilter.sheets.map(({ name, index }) => new Option(name, String(index))));
    const current = copyFilter.sheets.find(({ index }) => index === copyFilter.source);
    const saved = copyFilter.saved && copyFilter.sheets.some(({ index }) => index === copyFilter.saved.sheet) ? copyFilter.saved : null;
    copySheet.value = String(saved?.sheet ?? current?.index ?? copyFilter.sheets[0].index);
    copyCell.value = saved?.cell ?? '';
    rememberCopy.checked = !!saved;
    uniqueCopy.checked = !!saved?.unique;
    autoCopy.checked = !!saved?.automatic;
  }
  function showAutomaticRefresh() {
    $('autoFilterCopyLabel').hidden = !copyFilter || !rememberCopy.checked;
    autoCopy.disabled = !rememberCopy.checked;
  }
  rememberCopy.onchange = uniqueCopy.onchange = showAutomaticRefresh;
  applyPivot.hidden = !preset?.writePivot;
  function pivotLayout() {
    if (!preset?.writePivot || conditions.length > 1 || conditions.some(filterIsConfigured)) return null;
    if (axisIndices.has(Number(value.value))) return null;
    const fields = [group, pivot, value].map(select => headings[Number(select.value)]);
    const selected = [...fields, ...[secondRow, secondColumn].map(select => headings[Number(select.value)]).filter(Boolean)];
    return new Set(selected).size === selected.length && selected.every(field => field && field !== pageName && preset.availableFields.includes(field))
      ? fields : null;
  }
  function newPivotFields() {
    if (!insertPivot || conditions.some(filterIsConfigured)) return null;
    const indices = [group, pivot, value].map(select => Number(select.value));
    return indices.every(index => index >= 0) && new Set(indices).size === 3 ? indices : null;
  }
  filterButton.hidden = !applyFilter;
  let currentMask = '';
  const size = 100;
  let page = 0, generation = 0, output = [], headers = [], largest = 0, axisColumns = null, axisRows = null;
  let numericValues = new Map();
  function columns(select, extra) {
    select.replaceChildren();
    if (extra) select.append(new Option(extra, '-1'));
    headings.forEach((heading, i) => select.append(new Option(heading, String(i))));
  }
  columns(filter, 'All columns');
  columns(group, 'Show rows');
  columns(pivot, 'None');
  columns(secondRow, 'None');
  columns(secondColumn, 'None');
  [secondRow.value, secondColumn.value] = savedSecond.map(String);
  pivot.value = '-1';
  columns(value);
  value.selectedIndex = headings.length - 1;
  function setConditions(seed) {
    conditions.length=1;
    filter.value = String(seed?.field ?? -1);
    comparison.value = seed?.operator || 'match';
    matchCase.checked = !!seed?.caseSensitive;
    setFilterInput(conditions[0]);
    query.value = seed?.query ?? '';
    additional.replaceChildren();
    join.value = seed?.join || 'and';
    const boundaries = new Set();
    let first = 0;
    for (const size of seed?.groups || []) {
      first += size;
      boundaries.add(first);
    }
    for (const [index, initial] of (seed?.clauses?.slice(1) || []).entries()) {
      appendCondition(initial, boundaries.has(index + 1));
    }
    showFilterConnections();
  }
  setConditions(filterSeed);
  const advanced=$('advancedFilter'), address=$('criteriaAddress'), load=$('loadCriteria'), feedback=$('criteriaFeedback');
  advanced.hidden=!readCriteria;
  advanced.open=false;
  address.value=feedback.textContent='';
  load.disabled=false;
  address.onkeydown=event=>{
    if (event.key==='Enter') {event.preventDefault();load.click();}
  };
  load.onclick=async()=>{
    const run=generation, input=address.value.trim();
    load.disabled=true;
    feedback.textContent='';
    try {
      const {clauses,groups}=await readCriteria(input);
      if (!dialog.open || run!==generation || address.value.trim()!==input) return;
      setConditions({...clauses[0],clauses,groups,join:groups.length>1?'groups':'and'});
      feedback.textContent='Loaded '+clauses.length+(clauses.length===1?' condition.':' conditions.')+' Reload after editing the criteria cells.';
      update();
    } catch (error) {
      if (dialog.open && run===generation) feedback.textContent=error.message;
    } finally {
      load.disabled=false;
    }
  };
  operation.selectedIndex = 0;
  $('analysisTitle').textContent = preset ? 'Refreshed pivot · ' + preset.name : 'Analyse selection';
  if (preset) {
    [group.value, pivot.value, value.value] = preset.indices.map(String);
    operation.value = preset.method;
  }
  if (multiAxis) {
    group.disabled = true;
  }
  function showPageFields() {
    const second = [Number(secondRow.value), Number(secondColumn.value)];
    const rows = [Number(group.value), second[0]].filter(index => index >= 0);
    const columns = [Number(pivot.value), second[1]].filter(index => index >= 0);
    const useAxisLayout = !!savedAxes || second.some(index => index >= 0);
    multiAxis = useAxisLayout ? {
      rows, columns,
      rowSubtotals: rows.length > 1 ? preset.fieldSubtotals.get(headings[rows[0]]) || [] : [],
      columnSubtotals: columns.length > 1 ? preset.fieldSubtotals.get(headings[columns[0]]) || [] : [],
    } : null;
    rowFieldCount = multiAxis?.rows.length ?? 1;
    axisIndices = new Set(multiAxis ? [...rows, ...columns] : []);
    const allowSecondFields = canEditPivotFields && !pageName;
    group.disabled = useAxisLayout && !allowSecondFields;
    $('pivotSecondRowLabel').hidden = $('pivotSecondColumnLabel').hidden = !allowSecondFields;
    secondRow.disabled = secondColumn.disabled = !allowSecondFields || !rows.length || !columns.length;
    const changedAxisFields = useAxisLayout && (Number(group.value) !== preset.indices[0]
      || Number(pivot.value) !== preset.indices[1] || second.some((index, axis) => index !== savedSecond[axis]));
    $('pivotPageColumnLabel').hidden = !preset?.writePivot || changedAxisFields;
    $('pivotPageLabel').hidden = !pageName;
    $('pivotPageField').textContent = pageName;
    const axes = [group, pivot, value];
    const chosen = [...axes.map(select => headings[Number(select.value)]), ...second.map(index => headings[index])];
    const available = preset?.availableFields.filter(field => !chosen.includes(field)) || [];
    pageColumn.replaceChildren(new Option('None', ''), ...available.map(field => new Option(field, field)));
    pageColumn.value = pageName;
    for (const axis of [...axes, secondRow, secondColumn]) {
      for (const option of axis.options) {
        const index = Number(option.value), field = headings[index];
        const editingPrimary = useAxisLayout && (axis === group || axis === pivot);
        const conflictsWithPrimary = editingPrimary && (index < 0
          || axes.some(select => select !== axis && Number(select.value) === index)
          || second.includes(index) || !preset.fieldSubtotals.get(field));
        option.disabled = conflictsWithPrimary || (!!pageName && field === pageName) || (axis === value && !!multiAxis
          && (axisIndices.has(index) || !preset.availableFields.includes(field)))
          || ((axis === secondRow || axis === secondColumn) && index >= 0 &&
            (axes.some(select => Number(select.value) === index) || Number((axis === secondRow ? secondColumn : secondRow).value) === index
              || !preset?.fieldSubtotals.get(field)));
      }
    }
  }
  showPageFields();
  pageColumn.onchange = () => {
    pageName = pageColumn.value;
    selectedPage = null;
    pageSelect.replaceChildren(new Option('All items', ''));
    showPageFields();
    update();
  };

  let detailsFor = null;
  // Re-read just the contributing records on demand. Avoid retaining a second
  // copy of the input table while grouping a large worksheet.
  function drillInto(detail,index,title) {
    const run=generation;
    return showPivotRecords(headings,readRows,$,saveOds,detail,index,title,()=>run===generation);
  }

  function render() {
    table.replaceChildren();
    const grouped = group.value !== '-1' && pivot.value === '-1';
    const row = table.insertRow();
    for (const label of grouped ? [...headers, 'Magnitude'] : headers) {
      const cell = document.createElement('th');
      cell.textContent = label;
      row.append(cell);
    }
    for (const fields of output.slice(page * size, (page + 1) * size)) {
      const row = table.insertRow();
      const detail=detailsFor?.get(fields);
      fields.forEach((field,i)=>{
        const cell=row.insertCell();
        if (!detail || i<rowFieldCount || field==='') {cell.textContent=field;return;}
        const button=document.createElement('button');
        const title=[...fields.slice(0,rowFieldCount),headers[i]].join(' / ')+' · '+field;
        button.type='button';
        button.className='pivot-detail';
        button.textContent=field;
        button.title='Show source records for '+title;
        button.onclick=()=>drillInto(detail,i-rowFieldCount,title);
        cell.append(button);
      });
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
    exportOds.disabled = download.disabled = !output.length;
    exportChart.hidden = $('chartExportOptions').hidden = !output.length || group.value === '-1' || rowFieldCount > 1;
    const chartType = $('chartExportType');
    chartType.querySelector('option[value="5"]').disabled = headers.length !== 2;
    if (chartType.selectedOptions[0]?.disabled) chartType.value = '0';
    exportPivot.hidden = !output.length || group.value === '-1' || pivot.value === '-1' || !!multiAxis;
    exportChart.disabled = exportPivot.disabled = false;
    applyPivot.disabled = !output.length || !pivotLayout();
    pivotOutput.hidden = !output.length || !newPivotFields();
    insertButton.disabled = pivotOutput.hidden;
    table.parentElement.scrollTop = 0;
  }

  function filterGroupSizes() {
    if (join.value !== 'groups') return [];
    const sizes = [1];
    for (const { connection } of conditions.slice(1)) {
      if (connection.value === 'or') sizes.push(1);
      else sizes[sizes.length - 1]++;
    }
    return sizes;
  }

  function filterRows() {
    return analysisFilter(selectedClauses(), join.value, filterGroupSizes());
  }

  async function update() {
    showAutomaticRefresh();
    const run = ++generation;
    const groupIndex = Number(group.value), valueIndex = Number(value.value);
    const matchesRow = filterRows(), method = operation.value;
    const grouped = groupIndex >= 0;
    pivot.disabled = !grouped || (!!multiAxis && (!canEditPivotFields || !!pageName));
    value.disabled = !grouped || (!!multiAxis && (!preset?.writePivot || !!preset.page || !!pageName));
    operation.disabled = !grouped;
    const pivotIndex = grouped ? Number(pivot.value) : -1;
    $('pivotSwap').hidden = pivotIndex < 0 || !!multiAxis || group.disabled || pivot.disabled;
    const totals = pivotIndex >= 0 ? selectedTotals() : null;
    const pageIndex = pageName ? headings.indexOf(pageName) : -1;
    let numberSelected=false;
    previous.disabled = next.disabled = exportChart.disabled = exportPivot.disabled = exportOds.disabled = download.disabled = true;
    filterButton.disabled = copyButton.disabled = applyPivot.disabled = true;
    insertButton.disabled = true;
    if (!matchesRow) {
      status.textContent = conditions.length > 1 ? 'Complete each filter condition.'
        : blankFilter(comparison.value) ? 'Choose a column for this condition.' : 'Choose a column and enter a number.';
      currentMask = '';
      table.replaceChildren();
      return;
    }
    const groups = new Map(), rows = [], categories = new Set(), pageItems = new Set(), mask = [];
    const groupParts = multiAxis && new Map(), categoryParts = multiAxis && new Map();
    let scanned = 0, matched = 0;
    const numbers = new Map();
    const fullText = grouped || conditions.some(({ comparison, query }) => textFilter(comparison.value) && query.value);
    for await (const row of readRows(fullText)) {
      if (++scanned % 4096 === 0) {
        status.textContent = 'Reading ' + scanned.toLocaleString() + ' rows…';
        await new Promise(requestAnimationFrame);
        if (run !== generation) return;
      }
      const member = row[pageIndex];
      const textMember=pageKey(member);
      if (textMember===selectedPage && member?.kind==='n') numberSelected=true;
      if (textMember) pageItems.add(textMember);
      const matches = matchesRow(row) && (selectedPage === null || textMember === selectedPage);
      if (applyFilter) mask.push(matches ? '1' : '0');
      if (!matches) continue;
      matched++;
      if (!grouped) {
        row.forEach((cell, index) => {
          if (cell.number !== null) numbers.set(rows.length * headings.length + index, cell.number);
        });
        rows.push(row.map(cell => cell.text));
        continue;
      }
      let key = row[groupIndex].text;
      let category = pivotIndex < 0 ? '' : row[pivotIndex].text;
      if (multiAxis) {
        const groupLabels = multiAxis.rows.map(index => row[index]);
        const columnLabels = multiAxis.columns.map(index => row[index]);
        key = pivotPartsKey(groupLabels);
        category = pivotPartsKey(columnLabels);
        if (!groupParts.has(key)) groupParts.set(key, groupLabels);
        if (!categoryParts.has(category)) categoryParts.set(category, columnLabels);
      }
      categories.add(category);
      if (!groups.has(key)) groups.set(key, new Map());
      const groupStats = groups.get(key);
      if (!groupStats.has(category)) {
        groupStats.set(category, emptyPivotStats());
      }
      addPivotObservation(groupStats.get(category), row[valueIndex]);
    }
    if (run !== generation) return;
    numericPage=numberSelected;
    if (pageIndex >= 0) {
      if (selectedPage !== null) pageItems.add(selectedPage);
      pageSelect.replaceChildren(new Option('All items', ''), ...[...pageItems].sort(pageOrder).map(item => new Option(item, item)));
      pageSelect.value = selectedPage ?? '';
    }
    currentMask = mask.join('');
    filterButton.disabled = !applyFilter || !currentMask;
    copyButton.disabled = !copyFilter || !currentMask;
    largest = 0;
    const columns = Array.from(categories);
    let orderedGroups = groups;
    const direction = index => preset?.fieldSort?.get(headings[index]) ?? 1;
    if (multiAxis) {
      const columnDirections = multiAxis.columns.map(direction), rowDirections = multiAxis.rows.map(direction);
      const manual = index => preset.fieldManualSort?.get(headings[index]);
      const columnManual = multiAxis.columns.map(manual), rowManual = multiAxis.rows.map(manual);
      const valueDirection = index => pivotValueDirection(preset, headings[index], headings[valueIndex]);
      const rowValueDirections = multiAxis.rows.map(valueDirection);
      const columnValueDirections = multiAxis.columns.map(valueDirection);
      const sortRowsByValue = rowValueDirections.some(Boolean);
      const sortColumnsByValue = columnValueDirections.some(Boolean);
      const rowTotals = new Map(), columnTotals = new Map();
      if (sortRowsByValue || sortColumnsByValue) {
        for (const [row, members] of groups) {
          if (sortRowsByValue) rowTotals.set(row, emptyPivotStats());
          for (const [column, stats] of members) {
            if (sortRowsByValue) combinePivotStats(rowTotals.get(row), stats);
            if (sortColumnsByValue) {
              if (!columnTotals.has(column)) columnTotals.set(column, emptyPivotStats());
              combinePivotStats(columnTotals.get(column), stats);
            }
          }
        }
      }
      const rowWeights = pivotAxisValueWeights(groupParts, rowTotals, rowValueDirections, method);
      const columnWeights = pivotAxisValueWeights(categoryParts, columnTotals, columnValueDirections, method);
      columns.sort((left, right) => comparePivotParts(categoryParts.get(left), categoryParts.get(right),
        columnDirections, columnManual, columnWeights.get(left), columnWeights.get(right)));
      orderedGroups = [...groups].sort(([left], [right]) => comparePivotParts(groupParts.get(left), groupParts.get(right),
        rowDirections, rowManual, rowWeights.get(left), rowWeights.get(right)));
    } else if (preset) {
      const rowDirection = pivotValueDirection(preset, headings[groupIndex], headings[valueIndex]);
      const columnDirection = pivotValueDirection(preset, headings[pivotIndex], headings[valueIndex]);
      const rowManual = preset.fieldManualSort?.get(headings[groupIndex]);
      const columnManual = preset.fieldManualSort?.get(headings[pivotIndex]);
      const rowAmounts = new Map(), columnStats = new Map();
      if (rowDirection || columnDirection) {
        for (const [key, members] of groups) {
          const rowStats = emptyPivotStats();
          for (const [category, stats] of members) {
            if (rowDirection) combinePivotStats(rowStats, stats);
            if (columnDirection) {
              if (!columnStats.has(category)) columnStats.set(category, emptyPivotStats());
              combinePivotStats(columnStats.get(category), stats);
            }
          }
          if (rowDirection) rowAmounts.set(key, Number(pivotResult(rowStats, method, true)) || 0);
        }
      }
      const columnAmounts = new Map([...columnStats].map(([key, stats]) => [key, Number(pivotResult(stats, method, true)) || 0]));
      columns.sort((left, right) => comparePivotMemberOrder(left, right, columnManual)
        || (columnDirection ? columnDirection * (columnAmounts.get(left) - columnAmounts.get(right)) : 0)
        || direction(pivotIndex) * comparePivotLabels(left, right));
      orderedGroups = [...groups].sort(([left], [right]) => comparePivotMemberOrder(left, right, rowManual)
        || (rowDirection ? rowDirection * (rowAmounts.get(left) - rowAmounts.get(right)) : 0)
        || direction(groupIndex) * comparePivotLabels(left, right));
    }
    const measure = headings[valueIndex];
    axisColumns = multiAxis ? pivotAxisEntries(columns, categoryParts, multiAxis.columnSubtotals, measure) : null;
    axisRows = multiAxis ? pivotAxisEntries(orderedGroups.map(([key]) => key), groupParts, multiAxis.rowSubtotals, measure) : null;
    const shownColumns = axisColumns || columns;
    const width = shownColumns.length + rowFieldCount + Number(!!totals?.right);
    const height = (axisRows?.length ?? groups.size) + Number(!!totals?.bottom);
    if (width > 1024 || height * width > 5000000) {
      status.textContent = 'Too many pivot cells. Filter the data or choose a field with fewer values.';
      table.replaceChildren();
      return;
    }
    const columnTotals = totals?.bottom ? shownColumns.map(emptyPivotStats) : null;
    const showAggregate = (stats, aggregation = method) => {
      const shown = pivotResult(stats, aggregation);
      if (shown !== '#VALUE!') largest = Math.max(largest, Math.abs(Number(shown)));
      return shown;
    };
    const details=new WeakMap();
    const drill = grouped && pivotIndex>=0 ? {
      fullText, axes:multiAxis, group:groupIndex, pivot:pivotIndex,
      matches: row=>matchesRow(row) && (selectedPage===null || pageKey(row[pageIndex])===selectedPage),
      columns:shownColumns.map(col=>new Set(multiAxis ? col.keys || [col.key] : [col])),
    } : null;
    for (const row of axisRows || orderedGroups) {
      const subtotalRow = multiAxis && row.keys;
      const rowMethod = subtotalRow && row.method;
      const values = multiAxis ? (subtotalRow ? pivotSubtotalRows(groups, row.keys) : groups.get(row.key)) : row[1];
      const fields = multiAxis ? row.parts.map(part => part.text) : [row[0]];
      const rowTotal = totals?.right ? emptyPivotStats() : null;
      for (const [index, column] of shownColumns.entries()) {
        const subtotalColumn = multiAxis && column.keys;
        const columnMethod = subtotalColumn && column.method;
        // Several column functions leave explicit subtotal crossings empty.
        if (rowMethod && columnMethod && (rowMethod !== columnMethod || column.functionCount > 1)) {
          fields.push('');
          continue;
        }
        const stats = subtotalColumn ? pivotSubtotalColumn(values, column.keys) : values.get(multiAxis ? column.key : column);
        if (!stats) {
          fields.push('');
          continue;
        }
        if (columnTotals && !subtotalRow) combinePivotStats(columnTotals[index], stats);
        if (rowTotal && !subtotalColumn) combinePivotStats(rowTotal, stats);
        fields.push(showAggregate(stats, rowMethod || columnMethod || method));
      }
      if (rowTotal) fields.push(showAggregate(rowTotal, rowMethod || method));
      if (drill) details.set(fields,{...drill,rows:new Set(multiAxis ? row.keys || [row.key] : [row[0]])});
      rows.push(fields);
    }
    if (columnTotals && groups.size) {
      const shownTotals = columnTotals.map((stats, index) => showAggregate(stats, axisColumns?.[index].method || method));
      const row = [totals.bottomLabel || 'Total Result', ...Array(rowFieldCount - 1).fill(''), ...shownTotals];
      if (totals.right) {
        const grand = emptyPivotStats();
        for (const [index, stats] of columnTotals.entries()) {
          if (!axisColumns?.[index].keys) combinePivotStats(grand, stats);
        }
        row.push(showAggregate(grand));
      }
      if (drill) details.set(row,{...drill,rows:null});
      rows.push(row);
    }
    headers = grouped ? [headings[groupIndex], ...(pivotIndex < 0
      ? [method + ' of ' + headings[valueIndex]] : columns)] : headings;
    if (multiAxis) headers = [...multiAxis.rows.map(index => headings[index]),
      ...axisColumns.map(column => column.keys ? column.parts[0].text : column.parts.map(part => part.text).join(' / '))];
    if (totals?.right) headers.push(totals.rightLabel || 'Total Result');
    detailsFor=details;
    output = rows;
    numericValues = numbers;
    page = 0;
    status.textContent = matched.toLocaleString() + ' of ' + scanned.toLocaleString() + ' rows'
      + (grouped ? ' · ' + groups.size.toLocaleString() + ' groups' : '');
    render();
  }

  function selectedClauses() {
    return conditions.map(({ field, comparison, query, matchCase }) => ({
      field: Number(field.value), operator: comparison.value,
      query: blankFilter(comparison.value) ? '' : query.value,
      caseSensitive: textFilter(comparison.value) && matchCase.checked,
    }));
  }
  filterButton.onclick = async () => {
    if (!applyFilter || filterButton.disabled) return;
    const mask = currentMask;
    dialog.close();
    await applyFilter({ mask, clauses: selectedClauses(), join: join.value, groups: filterGroupSizes() });
  };
  async function copyMatchingRows() {
    if (!copyFilter || copyButton.disabled || copyControls.inert) return;
    const run = generation;
    const target = Number(copySheet.value), address = copyCell.value.trim();
    const clauses = rememberCopy.checked ? selectedClauses() : null;
    const mode = join.value, unique = uniqueCopy.checked;
    const groups = filterGroupSizes();
    let mask = currentMask;
    copyControls.inert = true;
    try {
      if (unique) {
        if (mask.length * headings.length > 5000000) throw new Error('Select up to five million cells to check for duplicate rows.');
        const seen = new Set(), rows = [];
        for await (const row of readRows(true)) {
          if (run !== generation || !dialog.open) return;
          if (mask[rows.length] !== '1') {
            rows.push('0');
            continue;
          }
          const key = filterRowKey(row);
          rows.push(seen.has(key) ? '0' : '1');
          seen.add(key);
        }
        mask = rows.join('');
      }
      const current=()=>run===generation && dialog.open;
      const copied=await copyFilter.copy(target, address, mask, clauses, mode, groups, unique,
        autoCopy.checked && !autoCopy.disabled, current);
      if (current() && copied) dialog.close();
    } catch (error) {
      if (run === generation && dialog.open) status.textContent = error.message;
    } finally {
      copyControls.inert = false;
    }
  }
  copyButton.onclick = copyMatchingRows;
  applyPivot.onclick = async () => {
    if (applyPivot.disabled) return;
    applyPivot.disabled = true;
    const run = generation;
    try {
      const second = [Number(secondRow.value), Number(secondColumn.value)];
      const changedPrimary = multiAxis && (Number(group.value) !== preset.indices[0] || Number(pivot.value) !== preset.indices[1]);
      const changedSecond = second.some((value, index) => value !== savedSecond[index]);
      const extraFields = changedPrimary || changedSecond ? second.map(index => headings[index] || '') : null;
      await preset.writePivot({ headers, rows: output, method: operation.value, fields: pivotLayout(), pageName, selectedPage, numericPage,
        axisColumns, axisRows, extraFields, grandTotals: selectedTotals() },
        () => generation === run);
      if (generation === run) dialog.close();
    } catch (error) {
      if (generation === run) {
        status.textContent = error.message;
        applyPivot.disabled = false;
      }
    }
  };
  previous.onclick = () => { page--; render(); };
  next.onclick = () => { page++; render(); };
  $('pivotSwap').onclick = () => {
    if (group.disabled || pivot.disabled || group.value === '-1' || pivot.value === '-1') return;
    const row = group.value;
    group.value = pivot.value;
    pivot.value = row;
    showPageFields();
    update();
  };
  for (const select of [filter, operation, totalRight, totalBottom]) select.onchange = update;
  for (const select of [group, pivot, value, secondRow, secondColumn]) select.onchange = () => { showPageFields(); update(); };
  function setFilterInput({ comparison, query, matchCase }) {
    const text = textFilter(comparison.value);
    const blank = blankFilter(comparison.value);
    if (!blank) query.type = text ? 'search' : 'number';
    query.disabled = query.parentElement.hidden = blank;
    query.placeholder = text ? 'All values' : '';
    matchCase.parentElement.hidden = !text;
  }

  function showFilterConnections() {
    joinLabel.hidden = conditions.length === 1;
    for (const { connection } of conditions.slice(1)) connection.parentElement.hidden = join.value !== 'groups';
  }

  function appendCondition(initial = {}, startsGroup = false) {
    const row = $('filterConditionTemplate').content.firstElementChild.cloneNode(true);
    const condition = {
      field: row.querySelector('[data-field]'), comparison: row.querySelector('[data-operator]'),
      query: row.querySelector('[data-query]'), matchCase: row.querySelector('[data-case]'),
      connection: row.querySelector('[data-connection]'),
    };
    columns(condition.field, 'Choose column');
    for (const option of comparison.options) condition.comparison.append(option.cloneNode(true));
    condition.field.value = String(initial.field ?? -1);
    condition.comparison.value = initial.operator || 'match';
    condition.matchCase.checked = !!initial.caseSensitive;
    condition.connection.value = startsGroup ? 'or' : 'and';
    setFilterInput(condition);
    condition.query.value = initial.query ?? '';
    condition.field.onchange = condition.matchCase.onchange = condition.query.oninput = condition.connection.onchange = update;
    condition.comparison.onchange = () => { setFilterInput(condition); update(); };
    row.querySelector('[data-remove]').onclick = () => {
      const index = conditions.indexOf(condition);
      const following = conditions[index + 1];
      if (condition.connection.value === 'or' && following) following.connection.value = 'or';
      conditions.splice(index, 1);
      row.remove();
      showFilterConnections();
      update();
    };
    conditions.push(condition);
    additional.append(row);
  }
  $('addFilterCondition').onclick = () => {
    appendCondition();
    showFilterConnections();
    update();
  };
  join.onchange = () => { showFilterConnections(); update(); };
  comparison.onchange = () => { setFilterInput(conditions[0]); update(); };
  query.oninput = update;
  matchCase.onchange = update;
  dialog.onclose = () => { generation++; output = []; numericValues.clear(); table.replaceChildren(); };
  async function exportSpreadsheet(withSource, chart = false) {
    exportChart.disabled = exportPivot.disabled = exportOds.disabled = true;
    const run = generation;
    try {
      const grouped = group.value !== '-1';
      const encode = (fields, row) => fields.map((field, i) => {
        if (row >= 0 && !grouped && numericValues.has(row * headings.length + i)) {
          return 'n' + numericValues.get(row * headings.length + i);
        }
        const axisNumber = axisRows?.[row]?.parts[i]?.number;
        if (Number.isFinite(axisNumber)) return 'n' + axisNumber;
        if (field === '') return '';
        const type = grouped && row >= 0 && i >= rowFieldCount ? 'n' : 't';
        return type + field.replace(/[\r\n\t\f]/g, ' ');
      }).join('\t');
      // New pivot exports use the existing layout without grand totals.
      const trimRight = withSource && selectedTotals()?.right;
      const exportHeaders = trimRight ? headers.slice(0, -1) : headers;
      const exportRows = withSource && selectedTotals()?.bottom ? output.slice(0, -1) : output;
      const data = [encode(exportHeaders, -1), ...exportRows.map((row, index) => encode(trimRight ? row.slice(0, -1) : row, index))].join('\n');
      if (!withSource) {
        await saveOds(data, chart ? { chart: Number($('chartExportType').value || '0') } : undefined);
        return;
      }
      const indices = [Number(group.value), Number(pivot.value), Number(value.value)];
      const sourceHeaders = indices.map((index, i) => headings[index] || ['Row', 'Column', 'Value'][i]);
      const reserved = new Set();
      for (let i = 0; i < sourceHeaders.length; i++) {
        const name = sourceHeaders[i];
        let suffix = 2;
        while (reserved.has(sourceHeaders[i].toLowerCase())) sourceHeaders[i] = name + ' ' + suffix++;
        reserved.add(sourceHeaders[i].toLowerCase());
      }
      const source = [encode(sourceHeaders, -1)];
      const matchesRow = filterRows();
      if (!matchesRow) return;
      const method = pivotMethods.indexOf(operation.value);
      for await (const row of readRows()) {
        if (generation !== run) return;
        if (!matchesRow(row)) continue;
        const [rowField, columnField, measure] = indices.map(index => row[index]);
        const labels = encode([rowField.text, columnField.text], -1);
        source.push(labels + '\t' + (measure.number === null ? '' : 'n' + measure.number));
      }
      await saveOds(data + '\f' + source.join('\n'), method);
    } catch (error) {
      status.textContent = error.message;
    } finally {
      if (generation === run) exportChart.disabled = exportPivot.disabled = exportOds.disabled = false;
    }
  }
  exportChart.onclick = () => exportSpreadsheet(false, true);
  exportOds.onclick = () => exportSpreadsheet(false);
  exportPivot.onclick = () => exportSpreadsheet(true);
  insertButton.onclick = async () => {
    const indices = newPivotFields();
    if (!indices || insertButton.disabled || pivotOutput.inert) return;
    const run = generation;
    const current = () => run === generation && dialog.open;
    const fields = indices.map(index => headings[index]);
    const method = operation.value;
    const totals = { bottom: pivotTotalBottom.checked, right: pivotTotalRight.checked };
    const destination = { name: pivotName.value.trim(), sheet: Number(pivotSheet.value), cell: pivotCell.value.trim() };
    if (!destination.name || !destination.cell) {
      status.textContent = 'Enter a pivot name and a starting cell.';
      return;
    }
    pivotOutput.inert = true;
    try {
      const rows = new Map(), columns = new Map();
      for await (const input of readRows(true)) {
        if (!current()) return;
        const [row, column, measure] = indices.map(index => input[index]);
        const rowKey = pivotPartsKey([row]), columnKey = pivotPartsKey([column]);
        if (!rows.has(rowKey)) rows.set(rowKey, { label: row, aggregates: new Map() });
        if (!columns.has(columnKey)) columns.set(columnKey, column);
        const { aggregates } = rows.get(rowKey);
        if (!aggregates.has(columnKey)) aggregates.set(columnKey, emptyPivotStats());
        addPivotObservation(aggregates.get(columnKey), measure);
      }
      const width = columns.size + 1 + Number(totals.right);
      const height = rows.size + 2 + Number(totals.bottom);
      if (width > 1024 || width * height > 1000000) {
        throw new Error('Choose fewer categories for one pivot report.');
      }
      const text = value => value === '' ? '' : 't' + value.replace(/[\r\n\t\f]/g, ' ');
      const label = item => Number.isFinite(item.number) ? 'n' + item.number : text(item.text);
      const orderedColumns = [...columns].sort((left, right) => comparePivotParts([left[1]], [right[1]]));
      const orderedRows = [...rows.values()].sort((left, right) => comparePivotParts([left.label], [right.label]));
      const caption = [text((subtotalLabels[method] || method) + ' - ' + fields[2]), text(fields[1]), ...Array(width - 2).fill('')];
      const headings = [text(fields[0]), ...orderedColumns.map(([, column]) => label(column))];
      const totalLabel = text('Total Result');
      if (totals.right) headings.push(totalLabel);
      const columnTotals = totals.bottom ? orderedColumns.map(emptyPivotStats) : [];
      const overall = emptyPivotStats();
      const renderTotal = stats => {
        const value = pivotResult(stats, method);
        return value === '#VALUE!' ? 'e#VALUE!' : value === '' ? '' : 'n' + value;
      };
      const report = orderedRows.map(({ label: row, aggregates }) => {
        const rowTotal = totals.right ? emptyPivotStats() : null;
        const cells = orderedColumns.map(([key], column) => {
          const stats = aggregates.get(key);
          if (!stats) return '';
          if (totals.bottom) combinePivotStats(columnTotals[column], stats);
          if (rowTotal) combinePivotStats(rowTotal, stats);
          return renderTotal(stats);
        });
        if (rowTotal) {
          cells.push(renderTotal(rowTotal));
          if (totals.bottom) combinePivotStats(overall, rowTotal);
        }
        return [label(row), ...cells];
      });
      if (totals.bottom) {
        const bottom = [totalLabel, ...columnTotals.map(renderTotal)];
        if (totals.right) bottom.push(renderTotal(overall));
        report.push(bottom);
      }
      if (!current()) return;
      await insertPivot.write(destination, fields, pivotMethods.indexOf(method), totals, width, height,
        [caption, headings, ...report].map(row => row.join('\t')).join('\n'));
      if (current()) dialog.close();
    } catch (error) {
      if (current()) status.textContent = error.message;
    } finally {
      pivotOutput.inert = false;
    }
  };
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
  const calculation = update();
  if (!copyFilter?.refresh) return calculation;
  const run = generation;
  return calculation.then(() => {
    if (run === generation && dialog.open) return copyMatchingRows();
  });
}
