'use strict';
(async function () {
  // Calc's default physical dimensions at 100% zoom, in hundredths of a millimetre.
  // Use CSS pixels here, as with the widths and heights read from an ODS file.
  const PX_PER_HUNDREDTH_MM = 96 / 2540;
  const ROW_H = 427 * PX_PER_HUNDREDTH_MM, COL_W = 2267 * PX_PER_HUNDREDTH_MM;
  const HEADER_HEIGHT = 24, MAX_ROW = 1048576, MAX_COL = 1024, MAX_SCROLL = 8e6;
  const FONT = '13px system-ui, "Segoe UI", sans-serif';
  const MIME = 'application/vnd.oasis.opendocument.spreadsheet';
  const $ = id => document.getElementById(id);
  const scroller = $('scroller'), spacer = $('spacer'), canvas = $('grid'), ctx = canvas.getContext('2d');
  const editor = $('editor'), fbar = $('formula'), nameBox = $('name'), msg = $('msg'), agg = $('agg'), tabs = $('tabs');
  const enc = new TextEncoder();
  const clamp = (v, lo, hi) => Math.max(lo, Math.min(hi, v));
  const int = n => Number(n).toLocaleString('en-GB');
  const ms = t => (t < 10 ? t.toFixed(1) : Math.round(t).toLocaleString('en-GB')) + ' ms';

  function say(text, isError) {
    msg.textContent = text;
    msg.classList.toggle('error', !!isError);
  }

  // Keep each group together and expose the rest of the strip on smaller screens.
  const strip = $('toolStrip'), previousTools = $('previousTools'), nextTools = $('nextTools');
  const officeHome=$('officeHome');
  if (officeHome) {
    const controls=document.createElement('div');
    controls.id='toolPaging';
    $('bar').append(controls);
    controls.append(previousTools,nextTools);
    officeHome.addEventListener('click',event=>{
      if (navigator.onLine!==false) return;
      event.preventDefault();
      say('Reconnect to open Hart Office. You can continue working in Calc offline.');
    });
  }
  function updateToolScroll() {
    const available=$('bar').clientWidth-(officeHome?.offsetWidth || 0);
    previousTools.hidden = nextTools.hidden = strip.scrollWidth <= available;
    previousTools.disabled = strip.scrollLeft < 1;
    nextTools.disabled = strip.scrollLeft + strip.clientWidth >= strip.scrollWidth - 1;
  }
  function scrollTools(forward) {
    const viewport = strip.getBoundingClientRect();
    const groups = Array.from(strip.children);
    if (!forward) groups.reverse();
    const group = groups.find(element => {
      const rect = element.getBoundingClientRect();
      return rect.width && (forward ? rect.right > viewport.right + 1 : rect.left < viewport.left - 1);
    });
    if (group) group.scrollIntoView({ block: 'nearest', inline: 'start' });
    else strip.scrollLeft = forward ? strip.scrollWidth : 0;
    updateToolScroll();
  }
  previousTools.onclick = () => scrollTools(false);
  nextTools.onclick = () => scrollTools(true);
  strip.addEventListener('scroll', updateToolScroll);
  const toolResize = new ResizeObserver(updateToolScroll);
  toolResize.observe(strip);
  for (const group of strip.children) toolResize.observe(group);

  let engine, workbookEngineBytes;
  try {
    workbookEngineBytes = await calcEngineBytes();
    engine = await connectEngine(workbookEngineBytes, say);
  } catch (e) {
    say('This browser could not start the WebAssembly engine: ' + e.message, true);
    return;
  }
  let engineQueue = Promise.resolve();
  let formatQueue = Promise.resolve();
  let readOnlyFile = null;
  let entryRecorder = null;
  const pendingCells = new Map();
  function setEntryRecorder(author) {
    entryRecorder = author;
    $('recordEntries').setAttribute('aria-pressed',String(author!==null));
    $('recordEntries').textContent = author===null ? 'Record entries…' : 'Stop recording';
    const status=$('recordingStatus');
    status.hidden=author===null;
    status.textContent=author===null ? '' : author ? 'Recording · '+author : 'Recording';
    status.title=author===null ? '' : status.textContent+' — Stop recording';
    status.setAttribute('aria-label',status.title);
  }
  // File viewing is independent of the locks and permissions stored in a sheet.
  // Keep this a read list so new write commands do not become available by default.
  const viewCommands = new Set([
    'wb_info','wb_revision','wb_display_xml','wb_version_part','wb_current_copy','wb_input','wb_screen','wb_analysis_screen',
    'wb_view_formulas','wb_compare_formulas','wb_chart_xml','wb_picture','wb_chart_preview','wb_navigation_notes',
    'wb_formula_links','wb_error_links','wb_trace_levels','wb_opening_results',
    'wb_validation_formula','wb_style_formulas','wb_check_literal_members','wb_check_range_members',
    'wb_check_range_input','wb_check_literal_input','wb_check_custom','wb_check_numeric_comparison',
    'wb_range_list_choices','wb_range_list_search','wb_region','wb_stat','wb_data_edge',
    'wb_copy','wb_copy_row_mask','wb_find','wb_function_names','wb_column_choices','wb_text_preview'
  ]);
  const replacementCommands = new Set(['wb_load','wb_load_xlsx','wb_text_import','wb_new','wb_demo']);
  const readOnlyNotice = 'Read-only workbook. Open an editable copy to make changes.';
  function setReadOnly(file) {
    readOnlyFile = file;
    document.body.classList.toggle('read-only', !!file);
    $('readOnlyTools').hidden = !file;
    $('readOnlyFile').textContent = file?.name || '';
    scroller.setAttribute('aria-readonly',String(!!file));
    document.title = file ? 'Read-only · '+file.name+' · '+cleanTitle : cleanTitle;
  }
  function dispatch(command) {
    const next = engineQueue.then(async () => {
      if (readOnlyFile && !viewCommands.has(command.name) &&
          !(document.body.inert && replacementCommands.has(command.name))) {
        say(readOnlyNotice,true);
        return {result:-1,text:readOnlyNotice};
      }
      const reply = await engine(command);
      if (reply.filterJobs) {
        // Complete the saved outputs before releasing the source edit's undo step.
        const masks = [];
        for (const job of reply.filterJobs.outputs) {
          try { masks.push(await formattedFilterMask(job, reply.filterJobs)); }
          catch (error) {
            console.warn('Could not refresh the saved filter output', error);
            masks.push('');
          }
        }
        const finished = await engine({ name: 'wb_finish_filter_refresh', args: [],
          input: enc.encode(masks.join('\n')), duringFilterRefresh: true });
        reply.revision=finished.revision;
        reply.result += finished.result;
      }
      if (reply.revision!==undefined && revisionNow!==reply.revision) {
        revisionNow=reply.revision;
        updateLeaveWarning();
      }
      return reply;
    });
    engineQueue = next.catch(() => {});
    return next;
  }
  const call = (name, ...args) => dispatch({ name, args });
  const send = (name, input, ...args) => dispatch({ name, args, input });
  let activeRequest = 0, drawRequest = 0, refreshRequest = 0, documentVersion = 0;
  let copyCache = null, inputReady = false, editRequest = 0;
  let savedRevision=0, downloadedRevision=null;
  const cleanTitle=document.title;
  let revisionNow=0, leaveWarning=false, finishingEdits=0;
  function warnOnLeave(event) {
    event.preventDefault();
    event.returnValue=true;
  }
  function updateLeaveWarning() {
    const needed=revisionNow!==savedRevision || (editing && editTouched) || finishingEdits>0;
    if (needed===leaveWarning) return;
    leaveWarning=needed;
    document.title=(needed?'* ':'')+cleanTitle;
    if (needed) window.addEventListener('beforeunload',warnOnLeave);
    else window.removeEventListener('beforeunload',warnOnLeave);
  }

  async function allowReplacement(action) {
    const version=documentVersion;
    await finishEdit();
    if (editing || version!==documentVersion || document.body.inert) return false;
    const {result:revision}=await call('wb_revision');
    if (editing || version!==documentVersion || document.querySelector('dialog[open]')) return false;
    if (revision===savedRevision) return true;
    const dialog=$('switchDialog'), status=$('switchStatus'), keep=$('switchKeep');
    const write=$('switchSave'), proceed=$('switchReplace');
    const current=()=>version===documentVersion && dialog.open;
    $('switchNote').textContent=action+' replaces '+(templateName||fileName)+' and clears its undo history.';
    const downloaded=()=>{
      status.textContent='Check the downloaded copy before continuing. The current workbook is still open.';
      proceed.textContent='Continue without saving';
    };
    write.textContent=window.showSaveFilePicker?'Save first':'Download a copy';
    proceed.textContent='Discard and continue';
    status.textContent='You have unsaved changes.';
    if (revision===downloadedRevision) downloaded();
    const accepted=await new Promise(resolve=>{
      const busy=on=>{keep.disabled=write.disabled=proceed.disabled=on;};
      busy(false);
      dialog.returnValue='keep';
      dialog.oncancel=event=>{if (write.disabled) event.preventDefault();};
      keep.onclick=()=>dialog.close('keep');
      proceed.onclick=()=>dialog.close('continue');
      write.onclick=async()=>{
        if (!current() || write.disabled) return;
        busy(true);
        try {
          const result=await save();
          if (!current()) return;
          if (result==='saved' && savedRevision===revision) dialog.close('continue');
          else if (result==='download') downloaded();
          else status.textContent='Save cancelled or unsuccessful. Your workbook is still open.';
        } finally {
          busy(false);
          if (dialog.open) keep.focus();
        }
      };
      dialog.onclose=()=>{
        keep.onclick=proceed.onclick=write.onclick=dialog.oncancel=dialog.onclose=null;
        resolve(dialog.returnValue==='continue');
      };
      dialog.showModal();
      keep.focus();
    });
    if (!accepted || version!==documentVersion) return false;
    const state=await call('wb_revision');
    return state.result===revision && version===documentVersion && !editing;
  }

  async function replaceDocument(operation) {
    const version = ++documentVersion;
    document.body.inert = true;
    try {
      await operation(version);
    } catch (error) {
      reportError(error);
    } finally {
      if (documentVersion === version) {
        document.body.inert = false;
        scroller.focus();
      }
    }
  }
  function reportError(error) {
    say(error.message || String(error), true);
  }
  window.addEventListener('unhandledrejection', e => reportError(e.reason));

  let sheet = 0, top = 0, left = 0, info = null, fileName = 'Untitled.ods', fileHandle = null;
  let sel = { r: 0, c: 0, r2: 0, c2: 0 };
  let referencePick = null;
  let editing = false, editCell = null, editInitial = '', editTouched = false, dragging = false, drawQueued = false;
  let markInvalid = false;
  const invalidRanges=new Map();
  let headH = HEADER_HEIGHT, headW = 46, rowScale = 1;
  function setHeadings(enabled) {
    headH = enabled ? HEADER_HEIGHT : 0;
    headW = enabled ? 46 : 0;
  }
  // Live resize preview. Committed widths come back from the engine with undo history.
  const widths = new Map();
  let resizing = null, clip = null;
  let copyTicket=0;
  function forgetTransfer() {
    copyTicket++;
    clip=null;
    $('cancelTransfer').hidden=true;
    $('pasteSpecial').hidden=true;
  }
  function cancelTransfer() {
    if($('cancelTransfer').hidden)return;
    forgetTransfer();
    scroller.focus();
    say('Transfer cancelled. Calc will no longer move or copy the source cells.');
  }
  $('cancelTransfer').onclick=cancelTransfer;
  let display = null, ops = [], merges = [], freezeRows = 0, freezeCols = 0;
  const pictureCache = new Map();
  const sheetChartImages = new Map();
  const columnEdges = new Float64Array(MAX_COL + 1);
  let widthSheet = -1, rowMetrics = [], rowMetricsDisplay, rowMetricsSheet = -1, rowMetricsOps = "";

  // Read original coordinates for formatting after an insert/delete. Inserted rows inherit
  // from above, while column widths inherit from the column being pushed to the right.
  function originalIndex(index, rows, useLeft = rows, changes = ops, inheritFirst = false) {
    for (let i = changes.length - 1; i >= 0; i--) {
      const [, axis, at, count, insert] = changes[i];
      if (axis !== rows || index < at) continue;
      if (!insert) index += count;
      else if (index >= at + count) index -= count;
      else if (useLeft) index = at===0 && inheritFirst ? 0 : at-1;
      if (index < 0) return -1;
    }
    return index;
  }

  function mapSpan(start, end, rows, changes = ops) {
    for (const [, axis, at, count, insert] of changes) {
      if (axis !== rows) continue;
      if (insert) {
        if (start >= at) start += count;
        if (end > at) end += count;
      } else {
        const after = at + count;
        const translate = x => x <= at ? x : Math.max(at, x - count);
        if (start >= at && start < after) return null;
        start = translate(start);
        end = translate(end);
      }
    }
    const limit = rows ? MAX_ROW : MAX_COL;
    return end > start && start < limit ? [start, Math.min(end, limit)] : null;
  }

  // Print can include sheets that are not displayed. Resolve their row
  // state with the same rules as the grid without switching the active tab.
  function worksheetRows(owner,changes) {
    const visibility = (info.rowVisibility || []).filter(edit => edit[0] === owner);
    const outlines = (info.rowOutlines || []).filter(group => group[0] === owner);
    const filter = info.gridFilters?.find(entry => entry[0] === owner);
    const heights = new Map((info.rowHeights || []).filter(entry => entry[0] === owner)
      .map(([, row, height]) => [row, height]));
    function heightAt(row) {
      const override = visibility.findLast(edit => edit[1] <= row && row < edit[2]);
      const original = originalIndex(row,true,true,changes);
      const previousFilter = filter?.[5];
      const inPreviousFilter = previousFilter && previousFilter[0] <= row && row < previousFilter[1];
      const matches = filter?.[2][row - filter[1]] ?? (inPreviousFilter ? '1' : undefined);
      const coveringOutlines = outlines.filter(([, , start, end]) => start <= row && row < end);
      const hiddenByOutline = coveringOutlines.some(group => group[6]);
      const outlineExpanded = !hiddenByOutline && coveringOutlines.some(group => group[5]);
      const originallyFiltered = display?.rowIsFiltered(owner, original);
      const reveal = override?.[3] === false || (matches === '1' && originallyFiltered)
        || (outlineExpanded && !originallyFiltered);
      const savedHeight = display?.rowHeightAt(owner, original, reveal);
      return matches === '0' || hiddenByOutline || override?.[3] || savedHeight === 0
        ? 0 : heights.get(row) ?? savedHeight ?? ROW_H;
    }
    return {visibility,outlines,filter,heights,heightAt};
  }

  function updateDisplay() {
    const next = info.lineOps.filter(op => op[0] === sheet);
    if (widthSheet === sheet && JSON.stringify(next) === JSON.stringify(ops)) return;
    ops = next;
    const frozen = info.sheets[sheet]?.paneEdit ?? display?.frozen(sheet) ?? info.sheets[sheet]?.frozen;
    if (freezeRows !== (frozen?.rows || 0) || freezeCols !== (frozen?.cols || 0)) top = left = 0;
    freezeRows = frozen?.rows || 0;
    freezeCols = frozen?.cols || 0;
    merges = (display?.sheets[sheet]?.merges || []).map(merge => {
      const rows = mapSpan(merge.r, merge.r + merge.down, true);
      const cols = mapSpan(merge.c, merge.c + merge.across, false);
      // Repeated anchors are stored as runs. Along a spanning axis, valid sheets
      // normally encode the covered coordinates separately from the anchor.
      const rowRun = mapSpan(merge.r, merge.re, true);
      const colRun = mapSpan(merge.c, merge.ce, false);
      return rows && cols && rowRun && colRun ? {
        r: rows[0], c: cols[0], re: rowRun[1], ce: colRun[1],
        down: rows[1] - rows[0], across: cols[1] - cols[0],
      } : null;
    }).filter(Boolean);
    const edits = info.sheets[sheet]?.mergedRanges;
    if (edits) merges = edits.map(([r,c,r2,c2]) => ({
      r,c,re:r+1,ce:c+1,down:r2-r+1,across:c2-c+1,
    }));
    updateWidths();
    const rowOps = ops.filter(op => op[1]);
    const {visibility,outlines,filter,heights,heightAt}=worksheetRows(sheet,ops);
    const signature = JSON.stringify([rowOps, visibility, outlines, filter, Array.from(heights)]);
    if (rowMetricsDisplay === display && rowMetricsSheet === sheet && rowMetricsOps === signature) return;
    rowMetricsDisplay = display;
    rowMetricsSheet = sheet;
    rowMetricsOps = signature;
    const boundaries=rowBoundaries(sheet,rowOps,visibility,outlines,heights,filter);
    let offset = 0;
    rowMetrics = boundaries.map((row, i) => {
      const height=heightAt(row);
      const segment = { row, height, offset };
      offset += ((boundaries[i + 1] ?? MAX_ROW) - row) * height;
      return segment;
    });
  }

  function rowBoundaries(owner,rowOps,visibility,outlines,heights,filter) {
    let boundaries = [0, ...(display?.sheets[owner]?.rowStyles || []).flatMap(run => [run.start, run.end])];
    for (const [, , at, count, insert] of rowOps) {
      boundaries = boundaries.map(row => row < at ? row : insert ? row + count : Math.max(at, row - count));
      boundaries.push(at);
      if (insert) boundaries.push(at + count);
    }
    boundaries.push(...visibility.flatMap(edit => [edit[1], edit[2]]));
    for (const [, , start, end] of outlines) boundaries.push(start, end);
    for (const row of heights.keys()) boundaries.push(row, row + 1);
    if (filter) {
      const [, start, matches, , , original] = filter;
      boundaries.push(start, start + matches.length);
      if (original) boundaries.push(...original);
      for (let index = 1; index < matches.length; index++) {
        if (matches[index] !== matches[index - 1]) boundaries.push(start + index);
      }
    }
    return [...new Set([0, ...boundaries])].filter(row => row < MAX_ROW).sort((a, b) => a - b);
  }

  let columnVisibility = new Map();
  function isHiddenColumn(index, col, original) {
    return columnVisibility.get(index + ':' + col) ?? display?.columnHidden(index, original) ?? false;
  }
  function visibleColumn(col, direction) {
    const start = clamp(col, 0, MAX_COL - 1);
    for (let c = start; c >= 0 && c < MAX_COL; c += direction) if (W(c)) return c;
    for (let c = start - direction; c >= 0 && c < MAX_COL; c -= direction) if (W(c)) return c;
    return start;
  }
  function updateWidths() {
    widthSheet = sheet;
    for (let c = 0; c < MAX_COL; c++) {
      const original = originalIndex(c, false);
      const hidden = isHiddenColumn(sheet, c, original);
      const saved = display?.widthAt(sheet, original);
      columnEdges[c + 1] = columnEdges[c] + (hidden ? 0 : widths.get(sheet + ':' + c) ?? saved ?? COL_W);
    }
  }

  const W = c => columnEdges[c + 1] - columnEdges[c];
  const pinX = () => headW + columnEdges[freezeCols];
  function segmentAt(value, property) {
    let low = 0, high = rowMetrics.length;
    while (low + 1 < high) {
      const middle = (low + high) >>> 1;
      if (rowMetrics[middle][property] <= value) low = middle;
      else high = middle;
    }
    return low;
  }
  function rowOffset(row) {
    const segment = rowMetrics[segmentAt(row, 'row')] || { row: 0, height: ROW_H, offset: 0 };
    return segment.offset + (row - segment.row) * segment.height;
  }
  function rowAtOffset(offset) {
    if (offset < 0) return 0;
    const segment = rowMetrics[segmentAt(offset, 'offset')] || { row: 0, height: ROW_H, offset: 0 };
    if (!segment.height) return Math.max(0, segment.row - 1);
    return clamp(segment.row + Math.floor((offset - segment.offset) / segment.height), 0, MAX_ROW - 1);
  }
  function visibleRanges(begin, end) {
    if (!rowMetrics.length) return [[begin, end]];
    const ranges = [];
    for (let index = segmentAt(begin, 'row'); begin < end; index++) {
      const segment = rowMetrics[index];
      const stop = Math.min(end, rowMetrics[index + 1]?.row ?? MAX_ROW);
      if (segment.height && stop > begin) {
        const last = ranges.at(-1);
        if (last?.[1] === begin) last[1] = stop;
        else ranges.push([begin, stop]);
      }
      begin = stop;
    }
    return ranges;
  }
  function nextVisibleRow(row, direction) {
    if (rowHeight(row) || !rowMetrics.length) return row;
    const index = segmentAt(row, 'row');
    if (direction > 0) {
      for (const segment of rowMetrics.slice(index + 1)) {
        if (segment.height) return segment.row;
      }
    } else {
      for (let i = index - 1; i >= 0; i--) {
        if (rowMetrics[i].height) return rowMetrics[i + 1].row - 1;
      }
    }
    return row;
  }
  const rowHeight = r => rowOffset(r + 1) - rowOffset(r);
  const pinY = () => headH + rowOffset(freezeRows);
  const firstCol = () => freezeCols + left;
  const firstRow = () => freezeRows + top;
  const colX = c => c < freezeCols
    ? headW + columnEdges[c]
    : pinX() + columnEdges[c] - columnEdges[firstCol()];
  const rowY = r => r < freezeRows ? headH + rowOffset(r) : pinY() + rowOffset(r) - rowOffset(firstRow());

  function columnAtOffset(offset) {
    let lo = 0, hi = MAX_COL;
    while (hi - lo > 1) {
      const mid = (lo + hi) >>> 1;
      if (columnEdges[mid] <= offset) lo = mid;
      else hi = mid;
    }
    return lo;
  }
  const colAt = x => columnAtOffset(x < pinX() ? x - headW : x - pinX() + columnEdges[firstCol()]);
  const rowAt = y => rowAtOffset(y < pinY() ? y - headH : y - pinY() + rowOffset(firstRow()));
  const scrollY = () => rowOffset(firstRow()) - rowOffset(freezeRows);
  const scrollX = () => columnEdges[firstCol()] - columnEdges[freezeCols];

  function mergeAt(r, c, candidates = merges) {
    for (const merge of candidates) {
      if (r < merge.r || c < merge.c || r >= merge.re + merge.down - 1 || c >= merge.ce + merge.across - 1) continue;
      return {
        r: Math.min(r, merge.re - 1), c: Math.min(c, merge.ce - 1),
        down: merge.down, across: merge.across,
      };
    }
    return null;
  }

  function colName(c) {
    let s = '';
    for (c += 1; c > 0; c = Math.floor((c - 1) / 26)) s = String.fromCharCode(65 + (c - 1) % 26) + s;
    return s;
  }
  const fullRows = () => Math.max(1, rowAt(scroller.clientHeight) - firstRow());
  const fullCols = () => {
    let n = 0;
    for (let c = firstCol(); c < MAX_COL && colX(c) + W(c) <= scroller.clientWidth; c++) n++;
    return Math.max(1, n);
  };

  const visibleTab=item=>item && !item.scenario && !item.hiddenTab;
  // View state only. Never treat a hidden worksheet, scenario or expired
  // index as an implicit destination after a refresh or undo.
  let markedSheets = new Set([0]);
  $('ungroupTabs').onclick=()=>activateSheet(sheet);
  function paintSheetMarks() {
    $('groupEntry').hidden=markedSheets.size<2;
    $('groupEntryLabel').textContent=markedSheets.size>1 ? 'Typing edits '+markedSheets.size+' sheets.' : '';
    for (const tab of tabs.querySelectorAll('[data-worksheet]')) {
      const pressed=markedSheets.has(Number(tab.dataset.worksheet));
      tab.classList.toggle('group-tab',pressed && markedSheets.size>1);
      tab.setAttribute('aria-pressed',String(pressed));
    }
  }
  function showSheetMarks() {
    paintSheetMarks();
    say(markedSheets.size>1 ? markedSheets.size+' sheets selected. Typing updates all selected sheets.'
      : info.sheets[sheet].name+' selected.');
  }
  function markTab(index, event) {
    if (event.shiftKey) {
      markedSheets=new Set();
      for (let i=Math.min(sheet,index); i<=Math.max(sheet,index); i++)
        if (visibleTab(info.sheets[i])) markedSheets.add(i);
    } else if (event.ctrlKey || event.metaKey) {
      if (index!==sheet && markedSheets.has(index)) markedSheets.delete(index);
      else markedSheets.add(index);
    } else return activateSheet(index);
    showSheetMarks();
    scroller.focus();
  }
  $('selectTabs').onclick=()=>{
    const version=documentVersion, dialog=$('pickTabs'), list=$('pickList');
    $('tabsDialog').close();
    list.replaceChildren();
    info.sheets.forEach((item,i)=>{
      if (!visibleTab(item)) return;
      const label=document.createElement('label'), input=document.createElement('input');
      input.type='checkbox';
      input.value=String(i);
      input.checked=markedSheets.has(i);
      input.disabled=i===sheet;
      label.append(input,document.createTextNode(item.name+(i===sheet?' (active)':'')));
      list.append(label);
    });
    const items=list.querySelectorAll('input');
    $('pickAll').onclick=()=>items.forEach(item=>item.checked=true);
    $('pickOne').onclick=()=>items.forEach(item=>item.checked=item.disabled);
    $('pickCancel').onclick=()=>dialog.close();
    $('pickForm').onsubmit=event=>{
      event.preventDefault();
      if (version!==documentVersion) return;
      markedSheets=new Set(Array.from(items).filter(item=>item.checked).map(item=>Number(item.value)));
      dialog.close();
      showSheetMarks();
      scroller.focus();
    };
    dialog.showModal();
  };
  $('manageTabs').onclick=async()=>{
    const version=documentVersion;
    await finishEdit();
    if (editing || version!==documentVersion) return;
    const dialog=$('tabsDialog'), choice=$('tabChoice'), apply=$('tabsApply'), issue=$('tabIssue');
    const protect=$('protectStructure'), locked=!!info.structureProtected;
    protect.textContent=locked?'Unprotect structure':'Protect structure';
    protect.disabled=!!info.structureFixed;
    $('tabColours').disabled=locked;
    $('structureState').textContent=info.structureFixed?
      'Use the original application to change this protection.':
      locked?'Sheet insertion, names, colours and visibility are locked. Cell editing follows each sheet’s settings.':
      'Prevent accidental changes to worksheet tabs without a password. This leaves cell permissions unchanged.';
    protect.onclick=async()=>{
      if (protect.disabled || version!==documentVersion || !dialog.open) return;
      protect.disabled=true;
      const reply=await call('wb_protect_structure', Number(!locked));
      if (version!==documentVersion) return;
      if (reply.result<0) { issue.textContent=reply.text; protect.disabled=false; return; }
      dialog.close();
      await refresh();
      scroller.focus();
      say(locked?'Workbook structure is editable.':'Workbook structure protected without a password.');
    };
    choice.replaceChildren();
    info.sheets.forEach((item,i)=>{
      if (!item.scenario) choice.add(new Option(item.name+(item.hiddenTab?' (hidden)':''),String(i)));
    });
    const sheetPermission=$('protectTab');
    sheetPermission.onclick=async()=>{
      const target=Number(choice.value), item=info.sheets[target];
      if (!item || sheetPermission.disabled || !dialog.open || version!==documentVersion) return;
      sheetPermission.disabled=true;
      const reply=await call('wb_protect_sheet',target,Number(!item.protected));
      if (version!==documentVersion) return;
      if (reply.result<0) { issue.textContent=reply.text; sheetPermission.disabled=false; return; }
      dialog.close();
      await refresh();
      scroller.focus();
      say(item.name+(item.protected?' is editable.':' protected without a password.'));
    };
    choice.value=String(sheet);
    choice.onchange=()=>{
      const item=info.sheets[Number(choice.value)], hidden=item.hiddenTab;
      sheetPermission.textContent=item.protected?'Unprotect sheet':'Protect sheet';
      sheetPermission.disabled=!!item.protectionFixed;
      $('protectionState').textContent=item.protectionFixed?
        'Use the original application to change protection on this sheet.':
        item.protected?'Locked cells are read-only. Declared input cells remain editable.':
        'Prevent accidental edits to locked cells without a password. Other sheets are unchanged.';
      $('tabColour').value=item.tabColor || '#196247';
      $('colourReset').disabled=!item.tabColor;
      apply.textContent=hidden?'Show sheet':'Hide sheet';
      apply.disabled=locked || (!hidden && info.sheets.filter(visibleTab).length===1);
      issue.textContent=!locked && apply.disabled?'Keep at least one worksheet visible.':'';
    };
    choice.onchange();
    async function setTabColour(value) {
      const index=Number(choice.value), name=info.sheets[index].name;
      if (version!==documentVersion || !dialog.open) return;
      $('tabColours').disabled=true;
      try {
        const result=await call('wb_tab_color',index,value);
        if (version!==documentVersion) return;
        if (result.result<0) { issue.textContent=result.text; return; }
        dialog.close();
        await refresh();
        scroller.focus();
        say((value<0?'Removed tab colour from ':'Set tab colour for ')+name+'.');
      } finally { $('tabColours').disabled=false; }
    }
    $('colourApply').onclick=()=>setTabColour(parseInt($('tabColour').value.slice(1),16));
    $('colourReset').onclick=()=>setTabColour(-1);
    $('tabsCancel').onclick=()=>dialog.close();
    $('tabsForm').onsubmit=async event=>{
      event.preventDefault();
      if (apply.disabled || version!==documentVersion) return;
      const index=Number(choice.value), target=info.sheets[index];
      const hide=!target.hiddenTab;
      apply.disabled=true;
      try {
        const result=await call('wb_sheet_visibility',index,Number(hide));
        if (version!==documentVersion) return;
        if (result.result<0) { issue.textContent=result.text; return; }
        dialog.close();
        await refresh();
        if (!hide && sheet!==index) await activateSheet(index);
        scroller.focus();
        say((hide?'Hidden ':'Shown ')+target.name+'.');
      } finally { apply.disabled=false; }
    };
    dialog.showModal();
    choice.focus();
  };

  async function appendSheets() {
    const version=documentVersion;
    await finishEdit();
    if (version!==documentVersion || editing) return;
    const dialog=$('appendDialog'), count=$('appendCount'), name=$('appendName');
    const issue=$('appendIssue'), submit=$('appendSubmit');
    $('appendForm').reset();
    issue.textContent='';
    name.disabled=false;
    count.oninput=()=>{ name.disabled=count.valueAsNumber!==1; issue.textContent=''; };
    $('appendCancel').onclick=()=>dialog.close();
    $('appendForm').onsubmit=async event=>{
      event.preventDefault();
      if (submit.disabled || version!==documentVersion) return;
      const number=count.valueAsNumber;
      submit.disabled=true;
      try {
        const reply=await send('wb_append_sheets',enc.encode(number===1?name.value:''),number);
        if (version!==documentVersion) return;
        if (reply.result<0) { issue.textContent=reply.text; return; }
        dialog.close();
        await activateSheet(reply.result);
        say(number===1?'Inserted '+info.sheets[reply.result].name+'.':'Inserted '+number+' sheets.');
      } finally { submit.disabled=false; }
    };
    dialog.showModal();
    name.focus();
  }

  async function renameSheet(index) {
    if (readOnlyFile) return say(readOnlyNotice,true);
    await finishEdit();
    const current = info.sheets[index], version = documentVersion;
    if (!current || info.structureProtected || current.protected || $('renameDialog').open) return;
    const dialog = $('renameDialog'), input = $('sheetTitle');
    $('renameError').textContent = '';
    input.value = current.name;
    $('renameCancel').onclick = () => dialog.close();
    dialog.onclose = () => { if (document.activeElement !== nameBox && !editing) scroller.focus(); };
    $('renameForm').onsubmit = async e => {
      e.preventDefault();
      if (version !== documentVersion) { dialog.close(); return; }
      const reply = await send('wb_rename_sheet', enc.encode(input.value), index);
      if (reply.result < 0) { $('renameError').textContent = reply.text; return; }
      dialog.close();
      await refresh();
      say('Renamed sheet to ' + info.sheets[index].name + '.');
    };
    dialog.showModal();
    input.select();
  }

  const sheetViews = new Map();
  let formulaView = false, highlightValues = false;
  function highlightStatus() {
    if (!highlightValues) return 'Value highlighting off.';
    return info.sheets[sheet].protected ? 'Value highlighting is unavailable on protected sheets.'
      : 'Value highlighting on. Numbers blue, formulas green, text black.';
  }
  let showPageBreaks=false;
  function displayExpressions(enabled) {
    formulaView = enabled;
    $('viewOptions').textContent = enabled ? 'Formulas…' : 'View…';
    requestDraw();
  }
  async function visibleExpressions(source,r,c,rows,cols,result) {
    if (rows <= 0 || cols <= 0) return;
    const reply = await call('wb_view_formulas', source,r,c,rows,cols);
    for (const line of reply.text.split('\n')) {
      if (!line) continue;
      const [row,col,text] = line.split('\t');
      result.set(Number(row) * MAX_COL + Number(col), text);
    }
  }
  function setBars(layout) {
    $('fbar').hidden=layout==='status' || layout==='none';
    const status=layout==='both' || layout==='status';
    $('status').classList.toggle('collapsed',!status);
    $('tabViewOptions').hidden=status;
  }
  let revealForViewing=false;
  function setScrollbars(mode) {
    scroller.dataset.bars=mode;
    if (info) {
      layout();
      ensureVisible(sel.r,sel.c);
    }
  }
  function updateTabVisibility() {
    const hidden=info.sheetTabs===false && !(readOnlyFile && revealForViewing);
    tabs.hidden=hidden;
    const reveal=$('showTabsAgain');
    reveal.hidden=!hidden;
    reveal.textContent=info.sheets[sheet].name+' · Show tabs';
  }
  $('showTabsAgain').onclick=async()=>{
    if (!info || !tabs.hidden) return;
    if (readOnlyFile) {
      revealForViewing=true;
      updateTabVisibility();
    } else {
      await call('wb_view_options',Number(info.showGrid),Number(info.showZeros),
        info.gridColor?parseInt(info.gridColor.slice(1),16):0x1000000,1);
      await refresh();
    }
    scroller.focus();
  };
  $('tabViewOptions').onclick=()=>$('viewOptions').click();
  const viewDialog = $('viewDialog');
  const inFullView=()=>document.fullscreenElement===document.documentElement;
  function fullViewControls() {
    const active=inFullView();
    $('leaveFull').hidden=!active;
    $('fullView').textContent=active?'Exit full screen':'Full screen';
    $('fullView').disabled=!active && !document.fullscreenEnabled;
    $('fullNote').textContent=active?'Use Esc or Exit full screen to restore the toolbar.':
      document.fullscreenEnabled?'Hide the toolbar and give the sheet more room. Press Esc to leave full screen.':
      'This browser does not allow full screen here.';
  }
  async function toggleFullView() {
    if (editing || !info) return;
    if (viewDialog.open) viewDialog.close();
    try {
      if (inFullView()) await document.exitFullscreen();
      else await document.documentElement.requestFullscreen();
    } catch {
      say('The browser could not switch full screen. Check your browser settings.',true);
    }
    fullViewControls();
    if (!editing && (document.activeElement===document.body || document.activeElement===$('leaveFull'))) scroller.focus();
  }
  $('fullView').onclick=$('leaveFull').onclick=toggleFullView;
  document.addEventListener('fullscreenchange',()=>{
    fullViewControls();
    if (info) {
      layout();
      ensureVisible(sel.r,sel.c);
      // A late browser event must not pull focus out of a new edit.
      if (!editing && document.activeElement===document.body && !document.querySelector('dialog[open]')) scroller.focus();
    }
  });
  // Keep File and Workbook available for F6, undo, save and recovery.
  const toolChoices=[];
  for (const card of strip.querySelectorAll('.tool-card')) {
    const id=card.getAttribute('aria-labelledby');
    if (!id || id==='fileTools' || id==='workbookTools') continue;
    const box=document.createElement('input');
    box.type='checkbox';
    box.value=id;
    const label=document.createElement('label');
    label.append(box,$(id).textContent.trim());
    $('toolChoices').append(label);
    toolChoices.push({card,box});
  }
  $('showAllTools').onclick=()=>{
    for (const {box} of toolChoices) box.checked=true;
  };
  const defaultGridColour='#e4e4e4';
  let gridChoice=null;
  function updateGridColour() {
    $('gridColour').value=gridChoice || defaultGridColour;
    $('gridColour').disabled=!$('showGrid').checked;
    $('resetGridColour').disabled=!$('showGrid').checked || !gridChoice;
  }
  $('showGrid').onchange=updateGridColour;
  $('gridColour').oninput=()=>{
    gridChoice=$('gridColour').value;
    $('resetGridColour').disabled=false;
  };
  $('resetGridColour').onclick=()=>{gridChoice=null;updateGridColour();};
  $('viewOptions').onclick = async () => {
    if (!info) return;
    await finishEdit();
    fullViewControls();
    const hasStatus=$('tabViewOptions').hidden;
    for (const {card,box} of toolChoices) box.checked=!card.classList.contains('user-hidden');
    $('toolGroups').open=false;
    $('visibleBars').value=$('fbar').hidden ? (hasStatus?'status':'none') : (hasStatus?'both':'formula');
    $('pageView').value=showPageBreaks?'breaks':'normal';
    $('showHeaders').checked = !!headH;
    $('showGrid').checked = info.showGrid;
    $('showSheetTabs').checked=info.sheetTabs!==false;
    $('scrollbars').value=scroller.dataset.bars || 'both';
    gridChoice=info.gridColor || null;
    updateGridColour();
    $('showZeros').checked = info.showZeros;
    $('showFormulas').checked = formulaView;
    $('highlightValues').checked = highlightValues;
    $('autoInput').checked = autoInput;
    $('extraSpeech').checked = extraSpeech;
    viewDialog.showModal();
  };
  function redrawSheet() {
    requestDraw();
    say('Redrawing worksheet.');
  }
  $('redrawSheet').onclick=()=>{
    viewDialog.close();
    scroller.focus();
    redrawSheet();
  };
  $('viewCancel').onclick = () => viewDialog.close();
  $('viewForm').onsubmit = async event => {
    event.preventDefault();
    const grid = $('showGrid').checked, zeros = $('showZeros').checked;
    viewDialog.close();
    const previousBreaks=showPageBreaks;
    showPageBreaks=$('pageView').value==='breaks';
    autoInput=$('autoInput').checked;
    for (const {card,box} of toolChoices) card.classList.toggle('user-hidden',!box.checked);
    updateToolScroll();
    setBars($('visibleBars').value);
    if ($('scrollbars').value!==(scroller.dataset.bars || 'both')) setScrollbars($('scrollbars').value);
    if ($('showHeaders').checked !== !!headH) {
      setHeadings($('showHeaders').checked);
      layout();
      placeFillGrip();
    }
    const highlightChanged=highlightValues!==$('highlightValues').checked;
    highlightValues=$('highlightValues').checked;
    extraSpeech = $('extraSpeech').checked;
    displayExpressions($('showFormulas').checked);
    const showTabs=$('showSheetTabs').checked;
    if (grid !== info.showGrid || zeros !== info.showZeros || gridChoice!==(info.gridColor || null) ||
        showTabs!==(info.sheetTabs!==false)) {
      const rgb=gridChoice ? parseInt(gridChoice.slice(1),16) : 0x1000000;
      await call('wb_view_options',Number(grid),Number(zeros),rgb,Number(showTabs));
      await refresh();
      say('Workbook display updated.');
    }
    if (previousBreaks!==showPageBreaks) {
      showActive();
      say(showPageBreaks?'Manual page breaks shown as dashed lines.':'Normal worksheet view.');
    }
    if (highlightChanged) say(highlightStatus());
    scroller.focus();
  };
  let magnification = 1;
  function zoomSheet(percent, reveal = true) {
    percent = clamp(Math.round(percent), 20, 400);
    magnification = percent / 100;
    $('gridwrap').style.zoom = magnification;
    $('zoomRange').value = percent;
    $('zoomRange').setAttribute('aria-valuetext', percent + '%');
    $('zoomPercent').textContent = percent + '%';
    $('zoomPercent').setAttribute('aria-label', 'Worksheet zoom ' + percent + '%');
    $('zoomLess').disabled = percent === 20;
    $('zoomMore').disabled = percent === 400;
    if (reveal && info) {
      ensureVisible(sel.r, sel.c);
      placeEditor();
      placeFillGrip();
    }
  }
  $('zoomLess').onclick = () => zoomSheet(magnification * 100 - 10);
  $('zoomMore').onclick = () => zoomSheet(magnification * 100 + 10);
  $('zoomRange').oninput = event => zoomSheet(Number(event.target.value));
  const zoomDialog = $('zoomDialog'), zoomAmount = $('zoomAmount');
  $('zoomPercent').onclick = async () => {
    await finishEdit();
    zoomAmount.value = Math.round(magnification * 100);
    $('zoomFit').disabled = sel.r === sel.r2 && sel.c === sel.c2;
    zoomDialog.showModal();
    zoomAmount.select();
  };
  $('zoomCancel').onclick = () => zoomDialog.close();
  $('zoomNormal').onclick = () => { zoomAmount.value = 100; };
  $('zoomFit').onclick = () => {
    const b = box();
    const width = columnEdges[b.c2 + 1] - columnEdges[b.c1];
    const height = rowOffset(b.r2 + 1) - rowOffset(b.r1);
    const fixedWidth = b.c1 >= freezeCols ? pinX() : headW;
    const fixedHeight = b.r1 >= freezeRows ? pinY() : headH;
    zoomAmount.value = clamp(Math.floor(100 * magnification * Math.min(
      (scroller.clientWidth - 6) / (fixedWidth + width),
      (scroller.clientHeight - 6) / (fixedHeight + height))), 20, 400);
    zoomAmount.dataset.fit = zoomAmount.value;
  };
  $('zoomForm').onsubmit = event => {
    event.preventDefault();
    const fit = zoomAmount.dataset.fit === zoomAmount.value;
    zoomDialog.close();
    if (fit) {
      const b = box();
      left = Math.max(0, b.c1 - freezeCols);
      top = Math.max(0, b.r1 - freezeRows);
    }
    zoomSheet(zoomAmount.valueAsNumber);
    scroller.focus();
  };
  zoomDialog.addEventListener('close', () => { delete zoomAmount.dataset.fit; });
  function rememberSheet() {
    sheetViews.set(sheet, { selection: { ...sel }, top, left, magnification,
      lines: JSON.stringify(info.lineOps.filter(op => op[0] === sheet)) });
  }
  async function activateSheet(index, focusTab = false, extend = false) {
    const version = documentVersion;
    await formatQueue;
    await finishEdit();
    if (info.sheets[index]?.hiddenTab) return say('Show the worksheet in Sheets first.',true);
    // A newly appended tab does not exist in the cached snapshot until refresh().
    if (editing || version !== documentVersion || index < 0 || info.sheets[index]?.scenario) return;
    if (extend) markedSheets.add(index);
    else markedSheets=new Set([index]);
    if (sheet !== index) {
      rememberSheet();
      sheet = index;
      const saved = sheetViews.get(index);
      zoomSheet((saved?.magnification ?? 1) * 100, false);
      const restore = saved && saved.lines === JSON.stringify(info.lineOps.filter(op => op[0] === index));
      sel = restore ? { ...saved.selection } : { r:0, c:0, r2:0, c2:0 };
      top = left = 0;
      await refresh();
      if (sheet !== index || version !== documentVersion) return;
      if (restore) {
        top = clamp(saved.top, 0, MAX_ROW - freezeRows - 1);
        left = clamp(saved.left, 0, MAX_COL - freezeCols - 1);
        layout();
      } else if (!W(0) || !rowHeight(0)) {
        select(nextVisibleRow(0,1),visibleColumn(0,1),false,true);
      }
    }
    if (extend) showSheetMarks();
    else paintSheetMarks();
    if (focusTab) (tabs.hidden ? $('showTabsAgain') : tabs.querySelector('.active'))?.focus();
    else if (!editing && document.activeElement !== nameBox) scroller.focus();
  }

  function adjacentSheet(index, direction, focusTab = false, extend = false) {
    for (let i = index + direction; i >= 0 && i < info.sheets.length; i += direction) {
      if (visibleTab(info.sheets[i])) return activateSheet(i,focusTab,extend);
    }
  }

  async function refresh() {
    const request = ++refreshRequest;
    activeRequest++;
    copyCache = null;
    const response = await call('wb_info');
    if (request !== refreshRequest) return;
    info = JSON.parse(response.text);
    info.tones=new Map(info.pictureTones || []);
    info.crops=new Map(info.pictureCrops || []);
    info.drawings=(info.pageShapes || []).map(([id,owner,kind,dimensions,fill,stroke,weight,title])=>({
      id,owner,kind,title,geometry:dimensions.map(n=>n*mmToPixel/100),
      fill:shapeColour(fill),stroke:weight?shapeColour(stroke):null,thickness:weight*mmToPixel/100,
    }));
    display?.catalog.syncNamed(info.styleDefinitions);
    info.hasCustomValidation=Object.values(info.validations || {}).some(v=>!v?.original && (Array.isArray(v)?v[0]:v).startsWith('is-true-formula('));
    info.namedRangeIndex = new Map((info.namedRanges || []).map(([name, source, r, c, r2, c2]) =>
      [name.toUpperCase(), { source, r, c, height: r2 - r + 1, width: c2 - c + 1 }]));
    for (const item of pictureCache.values()) item.bitmap?.close();
    pictureCache.clear();
    sheetChartImages.clear();
    manualBreaks=new Map(info.pageBreaks.map(([owner,rows,at,enabled])=>[[owner,rows,at].join('/'),enabled]));
    columnVisibility = new Map((info.columnVisibility || []).map(([s,c,hidden]) => [s + ':' + c, hidden]));
    // Undo can remove newly appended tabs. Do not copy from an expired
    // sheet or reuse its viewport if another sheet gets the same index.
    for (const index of sheetViews.keys()) if (index>=info.sheets.length) sheetViews.delete(index);
    if (clip && clip.sheet>=info.sheets.length) forgetTransfer();
    if (sheet >= info.sheets.length) {
      sheet = info.sheets.length-1;
      while (sheet>0 && !visibleTab(info.sheets[sheet])) sheet--;
      top=left=0;
      sel={r:0,c:0,r2:0,c2:0};
      zoomSheet(100,false);
    }
    if (info.sheets[sheet].scenario) sheet = info.sheets[sheet].scenario.base;
    if (!visibleTab(info.sheets[sheet])) {
      rememberSheet();
      const next=info.sheets.findIndex((item,i)=>i>sheet && visibleTab(item));
      sheet=next<0 ? info.sheets.findIndex(visibleTab) : next;
      top=left=0;
      sel={r:0,c:0,r2:0,c2:0};
      zoomSheet(100,false);
    }
    if (!markedSheets.has(sheet)) markedSheets=new Set([sheet]);
    for (const i of markedSheets) if (!visibleTab(info.sheets[i])) markedSheets.delete(i);
    $('manageTabs').textContent=info.structureProtected?'Sheets (locked)…':'Sheets…';
    $('manageTabs').title=info.structureProtected?'Workbook structure protected':'Show or hide sheets';
    $('manageTabs').hidden=false;
    $('markInputs').hidden=!!readOnlyFile || !info.sheets[sheet].protected || !info.sheets[sheet].unlocked?.length;
    $('browseInputs').hidden=$('markInputs').hidden;
    $('viewInputs').hidden=!readOnlyFile || !info.sheets[sheet].protected || !info.sheets[sheet].unlocked?.length;
    $('areaRefresh').hidden = !display?.sheets[sheet]?.links?.length;
    $('areaRefresh').disabled = info.sheets[sheet].protected;
    const pending = info.changes?.length || 0;
    pendingCells.clear();
    for (const [,s,r,c,author,,,,,later] of info.changes || []) {
      if (s===sheet) pendingCells.set(r*MAX_COL+c,{author:author.trim(),unrecorded:later!=null});
    }
    for (const id of ['reviewChanges','viewReview']) {
      $(id).hidden = !pending;
      $(id).textContent = 'Changes (' + pending + ')';
    }
    $('recordEntries').disabled=!!info.recordBlocked;
    $('recordEntries').title=info.recordBlocked ? 'Protected or unsupported change history' :
      'Record single-cell values and formulas typed into the grid or formula bar in this workbook';
    const manual = Boolean(info.manualCalculation);
    const calculationPending = Boolean(info.calculationPending);
    const indicator = $('manualIndicator');
    indicator.hidden = !manual;
    const notice = calculationPending ? 'Manual · F9 to update' : manual ? 'Manual' : '';
    if (indicator.textContent !== notice) indicator.textContent = notice;
    indicator.toggleAttribute('data-pending', calculationPending);
    $('recalculate').toggleAttribute('data-pending', calculationPending);
    $('recalculate').textContent = calculationPending ? 'Update · F9' : 'Recalculate all';
    $('recalculate').title = calculationPending ? 'Update all formulas. Automatic calculation is off.' : 'Recalculate every formula (Ctrl+Shift+F9)';
    if (info.iteration) $('calcSettings').setAttribute('aria-description', 'Iteration enabled');
    else $('calcSettings').removeAttribute('aria-description');
    $('calculationProfile').hidden = !info.portableCopy && !info.tableProfile && !info.openOffice417;
    $('calculationProfile').textContent = info.openOffice417 ? 'OpenOffice 4.1.17…' : 'Calculation…';
    $('compatibleCopy').hidden = !info.portableCopy;
    $('captureScenario').disabled = info.structureProtected || info.sheets[sheet].protected;
    $('scenarioPicker').hidden = !scenarioItems().some(item => item.scenario.base === sheet);
    $('scenarioPicker').disabled = info.sheets[sheet].protected;
    if (!resizing) {
      widths.clear();
      for (const [index, column, width] of info.widths) widths.set(index + ':' + column, width);
      widthSheet = -1;
    }
    updateDisplay();
    tabs.replaceChildren();
    updateTabVisibility();
    info.sheets.forEach((s, i) => {
      if (!visibleTab(s)) return;
      const b = document.createElement('button');
      b.type = 'button';
      b.textContent = s.name + (s.protected ? ' (protected)' : '');
      if (i === sheet) {
        b.className = 'active';
        b.setAttribute('aria-current', 'page');
      }
      b.title = readOnlyFile ? s.name : 'Double-click to rename ' + s.name;
      if (s.tabColor) {
        b.classList.add('coloured-tab');
        b.style.setProperty('--tab-colour',s.tabColor);
        b.title+=' · Tab colour '+s.tabColor;
        b.setAttribute('aria-description','Tab colour '+s.tabColor);
      }
      b.addEventListener('dblclick', () => renameSheet(i));
      b.addEventListener('keydown', event => {
        if (event.key === 'ArrowRight' || event.key === 'ArrowLeft') {
          event.preventDefault();
          adjacentSheet(i, event.key === 'ArrowRight' ? 1 : -1, true, event.shiftKey);
        } else if (event.key === 'Home' || event.key === 'End') {
          event.preventDefault();
          const last = event.key === 'End';
          adjacentSheet(last ? info.sheets.length : -1, last ? -1 : 1, true);
        } else if (event.key === 'Escape') {
          event.preventDefault();
          scroller.focus();
        }
        if (event.key === 'F2') { event.preventDefault(); renameSheet(i); }
      });
      b.dataset.worksheet=String(i);
      b.addEventListener('click', event => markTab(i,event));
      tabs.append(b);
    });
    paintSheetMarks();
    const rename = document.createElement('button');
    rename.type = 'button';
    rename.id = 'renameSheet';
    rename.textContent = 'Rename…';
    rename.title = 'Rename active sheet';
    rename.disabled = info.structureProtected || info.sheets[sheet].protected;
    rename.onclick = () => renameSheet(sheet);
    tabs.append(rename);
    tabs.querySelector('.active')?.scrollIntoView({ block:'nearest', inline:'nearest' });
    const insert = document.createElement('button');
    insert.type = 'button';
    insert.id = 'appendSheets';
    insert.textContent = 'Insert…';
    insert.title = 'Insert sheets';
    insert.disabled=!!info.structureProtected;
    insert.onclick = appendSheets;
    tabs.append(insert);
    const add = document.createElement('button');
    add.type = 'button';
    add.textContent = '+';
    add.disabled=!!info.structureProtected;
    add.title = 'Add a sheet';
    add.addEventListener('click', async () => {
      const version = documentVersion;
      await finishEdit();
      if (version !== documentVersion) return;
      const { result, text } = await call('wb_add_sheet');
      if (version !== documentVersion) return;
      if (result < 0) return say(text, true);
      await activateSheet(result);
    });
    tabs.append(add);
    const pivotMenu = $('pivots');
    const selectedPivot = pivotMenu.value;
    const pivots = workbookPivots();
    reportViews = pivots.map(reportView);
    pivotMenu.replaceChildren();
    pivots.forEach((pivot, index) => pivotMenu.append(new Option(pivot.title || 'Pivot ' + (index + 1), String(index))));
    pivotMenu.hidden = pivots.length < 2;
    pivotMenu.value = String(Number(selectedPivot) < pivots.length ? Number(selectedPivot) : 0);
    $('filterButtons').hidden=!activeAutoFilter();
    $('filterButtons').disabled=info.sheets[sheet].protected;
    $('filterButtons').textContent=info.sheets[sheet].filterButtonsHidden?'Show filter buttons':'Hide filter buttons';
    $('openingResults').hidden=!info.load?.differing;
    $('clearGridFilter').hidden = !info.gridFilters?.some(([index, , , active]) => index === sheet && active);
    $('refreshFilterOutput').hidden = !info.filterOutputs?.some(output => output.sheet === sheet);
    if (info.autoFilterBlocked) say('Automatic filter refresh kept the previous output. Check the saved destination.', true);
    $('picture').disabled = info.sheets[sheet].protected;
    $('freeze').disabled = info.sheets[sheet].protected;
    $('unfreeze').disabled = info.sheets[sheet].protected || !(freezeRows || freezeCols);
    $('unfreeze').title = freezeRows || freezeCols
      ? 'Unfreeze ' + freezeRows + ' rows and ' + freezeCols + ' columns' : 'No frozen panes on this sheet';
    $('sizeColumns').disabled = $('hideColumns').disabled = $('showColumns').disabled = info.sheets[sheet].protected;
    $('rowOutlines').disabled = info.sheets[sheet].protected;
    $('editMeasures').hidden = $('editPages').hidden = !pivots.length;
    $('pivotManager').hidden = $('pivotItems').hidden = $('pivotCriteria').hidden = $('editAxes').hidden = $('pivotRecords').hidden = $('goPivot').hidden = $('fitPivot').hidden = !pivots.length;
    pivotMenu.onchange=()=>{
      const view=reportViews[Number(pivotMenu.value)];
      $('goPivot').disabled=!view;
      $('fitPivot').disabled=!view || !!info.sheets[view.source].protected;
    };
    pivotMenu.onchange();
    $('refreshPivot').hidden = !pivots.length;
    $('consolidate').disabled = info.sheets[sheet].protected;
    $('solver').disabled = info.sheets[sheet].protected;
    $('goalSeek').disabled = info.sheets[sheet].protected;
    $('whatIf').disabled=!!readOnlyFile || info.sheets[sheet].protected;
    $('insertChart').disabled = info.sheets[sheet].protected;
    $('charts').hidden = !chartObjects(sheet).length;
    $('undo').disabled = !info.undo;
    $('redo').disabled = !info.redo;
    layout();
    showActive();
    if (recoveryKey) recoverySnapshot();
    return true;
  }

  // First scrollable row that fits the complete editor for r. Subtract
  // the fixed pane before translating from pixels to a whole row.
  function fitRow(r) {
    const start=rowOffset(r)+Math.max(20,rowHeight(r)+1)-Math.max(0,scroller.clientHeight-pinY());
    if (start<=rowOffset(freezeRows)) return freezeRows;
    const i=rowAtOffset(start);
    return Math.min(r,i+Number(rowOffset(i)<start));
  }
  function updateHeadingWidth() {
    const visible=Math.max(0,rowAtOffset(scroller.clientHeight-headH-0.01)+1);
    if (headH) headW=Math.max(46,16+8*String(Math.min(MAX_ROW,top+visible)).length);
    return visible;
  }

  // Sizes the scroll area to the used range plus some room, scaling when it would be too tall.
  function layout() {
    const used = info.sheets[sheet];
    const rows = Math.min(MAX_ROW, Math.max(used.rows, Math.min(sel.r, sel.r2), firstRow()) + fullRows() + 300);
    // Scale only the travel. The browser subtracts an unscaled viewport
    // from scrollHeight. Scaling that part too made the last rows unreachable.
    const h=scroller.clientHeight, w=scroller.clientWidth;
    let travel=Math.max(0,headH+rowOffset(rows)-h);
    if (rows===MAX_ROW) travel=Math.max(travel,rowOffset(fitRow(MAX_ROW-1))-rowOffset(freezeRows));
    rowScale=Math.max(1,travel/Math.max(1,MAX_SCROLL-h));
    spacer.style.height=(h+Math.ceil(travel/rowScale))+'px';
    updateHeadingWidth();
    const cols = Math.min(MAX_COL, Math.max(used.cols, Math.min(sel.c, sel.c2), firstCol()) + fullCols() + 20);
    let width=headW+columnEdges[cols];
    if (cols===MAX_COL && width>w) {
      const start=columnAtOffset(width-w+columnEdges[freezeCols]);
      const first=Math.min(MAX_COL-1,start+1);
      width=Math.max(width,w+columnEdges[first]-columnEdges[freezeCols]);
    }
    spacer.style.width=Math.ceil(width)+'px';
    scroller.scrollTop = Math.round(scrollY() / rowScale);
    scroller.scrollLeft = scrollX();
    requestDraw();
  }

  scroller.addEventListener('scroll', () => {
    // Ignore the echo of a position we set ourselves, so rounding cannot move the view.
    const y = Math.round(scrollY() / rowScale), x = Math.round(scrollX());
    if (Math.abs(scroller.scrollTop - y) >= 1) top = clamp(rowAtOffset(scroller.scrollTop * rowScale + rowOffset(freezeRows) + 0.5 * rowScale) - freezeRows, 0, MAX_ROW - 1 - freezeRows);
    if (Math.abs(scroller.scrollLeft - x) >= 1) left = columnAtOffset(scroller.scrollLeft + columnEdges[freezeCols]) - freezeCols;
    const nearEnd = scroller.scrollTop + scroller.clientHeight > scroller.scrollHeight - 200
      || scroller.scrollLeft + scroller.clientWidth > scroller.scrollWidth - 200;
    if (nearEnd) layout();
    placeEditor();
    requestDraw();
  });

  function ensureVisible(r, c) {
    if (r >= freezeRows) {
      if (r < firstRow()) top = r - freezeRows;
      else if (rowY(r)+Math.max(20,rowHeight(r)+1)>scroller.clientHeight)
        top=Math.max(0,fitRow(r)-freezeRows);
    }
    updateHeadingWidth();
    if (c >= freezeCols) {
      if (c < firstCol()) left = c - freezeCols;
      else while (firstCol() < c && colX(c) + W(c) > scroller.clientWidth) left++;
    }
    layout();
  }

  function requestDraw() {
    drawRequest++;
    if (!drawQueued) { drawQueued = true; requestAnimationFrame(draw); }
  }

  async function screenCells(sheet, row, col, rows, cols, result, fullText = false, request = call) {
    if (rows <= 0 || cols <= 0) return;
    const response = await request(fullText ? 'wb_analysis_screen' : 'wb_screen', sheet, row, col, rows, cols);
    for (const line of response.text.split('\n')) {
      if (!line) continue;
      const [r, c, kind, raw, origin, text] = line.split('\t');
      result.set(+r * MAX_COL + +c, { kind, raw, origin, text: fullText ? JSON.parse(text) : text });
    }
  }

  function styleAt(r, c, cell, thresholds, matchingFormulas, source = sheet, changes = ops) {
    const authored = info?.cellFormats?.[source * 2 ** 32 + c * MAX_ROW + r];
    if (display && cell?.origin?.startsWith('@')) {
      const label = cell.origin.slice(1);
      const key = [...display.catalog.choices].find(([key, name]) => key === label || name === label)?.[0];
      if (key) return display.styleAt(source, r, c, cell, thresholds, matchingFormulas, key);
      cell = { ...cell, origin: '' };
    }
    if (display && authored) return display.styleAt(source, r, c, cell, thresholds, matchingFormulas, authored);
    if (!display || cell?.origin === '-') return {};
    if (cell?.origin) {
      const key = Number(cell.origin);
      return display.styleAt(Math.floor(key / 2 ** 32), key % MAX_ROW, Math.floor(key / MAX_ROW) % 4096,
        cell, thresholds, matchingFormulas);
    }
    return display.styleAt(source, originalIndex(r, true, true, changes),
      originalIndex(c, false, true, changes), cell, thresholds, matchingFormulas);
  }

  function conditionalTarget(rule, row, column) {
    const target = localRange(rule.address);
    if (target.width !== 1 || target.height !== 1) return null;
    if (rule.relativeRow || rule.relativeColumn) {
      const base = localRange(rule.base);
      if (base.source !== sheet || target.source !== sheet || base.width !== 1 || base.height !== 1) return null;
      if (rule.relativeRow) target.r += row - base.r;
      if (rule.relativeColumn) target.c += column - base.c;
    }
    return target.r >= 0 && target.r < MAX_ROW && target.c >= 0 && target.c < MAX_COL ? target : null;
  }

  function readScreenCell(cells, requests, source, row, col) {
    const key = row * MAX_COL + col;
    const visible = source === sheet ? cells.get(key) : undefined;
    if (visible) return Promise.resolve(visible);
    const requestKey = source + ':' + key;
    if (!requests.has(requestKey)) {
      const values = new Map();
      requests.set(requestKey, screenCells(source, row, col, 1, 1, values).then(() => values.get(key)));
    }
    return requests.get(requestKey);
  }

  async function readConditionalThresholds(cells) {
    const thresholds = new Map(), requests = new Map(), pending = [];
    for (const [key, cell] of cells) {
      if (cell.kind !== 'n') continue;
      const row = Math.floor(key / MAX_COL), column = key % MAX_COL;
      const style = styleAt(row, column, { origin: cell.origin });
      let limits;
      for (const rule of style.conditions || []) {
        if (!rule.address) continue;
        let target;
        try {
          target = conditionalTarget(rule, row, column);
        } catch {
          continue;
        }
        if (!target) continue;
        const address = target.r * MAX_COL + target.c;
        const visible = target.source === sheet ? cells.get(address) : undefined;
        if (!limits) thresholds.set(key, limits = new Map());
        if (visible) {
          if (visible.kind === 'n' && visible.raw !== '') limits.set(rule.address, Number(visible.raw));
          continue;
        }
        pending.push(readScreenCell(cells, requests, target.source, target.r, target.c).then(value => {
          if (value?.kind === 'n' && value.raw !== '') limits.set(rule.address, Number(value.raw));
        }));
      }
    }
    await Promise.all(pending);
    return thresholds;
  }

  function eachVisibleCell(rows, columns, visit) {
    const visited = new Set();
    function add(row, column) {
      const key = row * MAX_COL + column;
      if (visited.has(key)) return;
      visited.add(key);
      visit(row, column, key);
    }
    for (const rr of rows) for (const cc of columns) {
      const overlapping = merges.filter(item => item.r < rr.end && item.c < cc.end
        && item.re + item.down - 1 > rr.begin && item.ce + item.across - 1 > cc.begin);
      for (const [begin, end] of rr.visible) for (let row = begin; row < end; row++) {
        for (let col = cc.begin; col < cc.end; col++) {
          const merge = mergeAt(row, col, overlapping);
          add(merge?.r ?? row, merge?.c ?? col);
        }
      }
    }
  }

  async function readConditionalFormulas(cells, rows, columns) {
    const groups = new Map(), origins = new Map();
    eachVisibleCell(rows, columns, (row, column, key) => {
      const { conditions } = styleAt(row, column, { origin: cells.get(key)?.origin });
      for (const rule of conditions || []) {
        if (!rule.formula) continue;
        if (!origins.has(rule)) {
          let base = null;
          try {
            if (rule.base) base = localRange(rule.base);
          } catch {
            // An unresolved base cannot provide relative coordinates.
          }
          origins.set(rule, base);
        }
        const base = origins.get(rule);
        if (rule.base && !base) continue;
        const offsets = base ? [row - base.r, column - base.c] : [0, 0];
        if (!groups.has(rule.formula)) groups.set(rule.formula, []);
        groups.get(rule.formula).push({ key, rule, target: [row, column, ...offsets].join(',') });
      }
    });
    const selected = new Map();
    if (!groups.size) return selected;
    const data = Array.from(groups, ([formula, targets]) => [formula, targets.map(item => item.target).join('\n')]).flat();
    const { text } = await send('wb_style_formulas', enc.encode(data.join('\0')), sheet);
    let index = 0;
    for (const targets of groups.values()) for (const { key, rule } of targets) {
      if (text[index++] !== '1') continue;
      if (!selected.has(key)) selected.set(key, new Set());
      selected.get(key).add(rule);
    }
    return selected;
  }

  function customValidation(rule) {
    return /^is-true-formula\((.+)\)$/i.exec(rule?.rule || '')?.[1];
  }
  function checkPredicate(rule,r,c,input) {
    const base=validationBase(rule) || {r,c};
    return send('wb_check_custom',enc.encode([customValidation(rule),input].join('\0')),
      sheet,r,c,base.r,base.c,Number(rule.allowEmpty));
  }

  async function invalidCells(cells, rows, columns, audit=null) {
    const invalid = new Set(), pending = [], lists = new Map();
    eachVisibleCell(rows, columns, (row, column, key) => {
      const rule = cellDetails(row, column).validation;
      if (!rule) return;
      if (audit) audit.checked++;
      const predicate=customValidation(rule);
      if (predicate) {
        if (!cells.has(key)) {
          if (!rule.allowEmpty) invalid.add(key);
          return;
        }
        const base=validationBase(rule) || {r:row,c:column};
        const coords=[row,column,row-base.r,column-base.c].join(',');
        pending.push(send('wb_style_formulas',enc.encode(predicate+'\0'+coords),sheet)
          .then(reply=>{if (reply.text!=='1') invalid.add(key);}));
        return;
      }
      const numeric = /cell-content-is-(?:whole|decimal)-number\(\)/.test(rule.rule);
      const temporal = /cell-content-is-(?:date|time)\(\)/.test(rule.rule);
      const length = textLengthCriteria(rule.rule);
      const entries = rule.entries?.length ? rule.entries : null;
      const range = validityRange(rule, row, column, true);
      const relativeList = isRelativeList(validityRangeAddress(rule.rule));
      if (!numeric && !temporal && !length && !entries && !range && !relativeList) {
        if (audit) {audit.checked--;audit.skipped++;}
        return;
      }
      const cell = cells.get(key);
      const raw = cell?.raw || (cell?.kind === 'b' ? (cell.text === 'TRUE' ? '1' : '0') : '');
      const blank = !raw && !cell?.text;
      if (blank) {
        if (!rule.allowEmpty) invalid.add(key);
        return;
      }
      if (relativeList && !range) {
        invalid.add(key);
        return;
      }
      if (length) {
        const [first, last] = length.values.map(Number);
        if (cell.kind !== 't' || !comparisonAccepts(length.comparison, cell.text.length, first, last)) invalid.add(key);
        return;
      }
      if (entries || range) {
        const area = range ? [range.source, range.r, range.c,
          range.r + range.height - 1, range.c + range.width - 1] : [];
        const id = entries ? rule.rule : area.join(':');
        if (!lists.has(id)) lists.set(id, { area, entries, targets: [] });
        lists.get(id).targets.push({ key, address: row + ',' + column });
        return;
      }
      if ((temporal && !raw) || (numeric && validationError({ ...rule, stop: true }, raw || 'invalid'))) {
        invalid.add(key);
        return;
      }
      const bounds = validityWorkbookBounds(rule, true);
      if (bounds) {
        pending.push(send('wb_check_numeric_comparison', enc.encode([...bounds.values, raw].join('\n')),
          sheet, row, column, Number(rule.rule.includes('cell-content-is-whole-number()')), Number(rule.allowEmpty),
          numericComparisons.indexOf(bounds.comparison)).then(({ result }) => { if (result < 0) invalid.add(key); }));
      }
    });
    for (const { area, entries, targets } of lists.values()) {
      const coordinates = targets.map(target => target.address).join('\n');
      const payload = entries ? coordinates + '\0\0' + entries.join('\0') : coordinates;
      pending.push(send(entries ? 'wb_check_literal_members' : 'wb_check_range_members', enc.encode(payload), sheet, ...area)
        .then(({ result, text }) => {
          if (result > 0 && text.length===targets.length) targets.forEach((target, index) => {
            if (text[index] === '0') invalid.add(target.key);
          });
          else if (audit) {
            audit.checked-=targets.length;
            audit.skipped+=targets.length;
          }
        }));
    }
    await Promise.all(pending);
    return invalid;
  }

  // New lines inherit formatting, but have no original comment. Reverse
  // the actual edits without borrowing a neighbouring cell's metadata.
  function originalNote(r,c) {
    if (!display) return;
    const shifts=info.cellShifts || [];
    let p=shifts.length-1;
    function back(owner,rows,at,n,insert,first=0,last=Infinity) {
      const cross=rows?c:r, along=rows?r:c;
      if (owner!==sheet || cross<first || cross>last || along<at) return true;
      if (insert && along<at+n) return false;
      if (rows) r+=insert?-n:n; else c+=insert?-n:n;
      return true;
    }
    for (let i=info.lineOps.length;i>=0;i--) {
      while (p>=0 && shifts[p][0]===i) {
        const [,owner,rows,at,n,insert,first,last]=shifts[p--];
        if (!back(owner,rows,at,n,insert,first,last)) return;
      }
      if (i && !back(...info.lineOps[i-1])) return;
    }
    return display.details(sheet,r,c);
  }

  function cellDetails(r, c) {
    const key = sheet * 2 ** 32 + c * MAX_ROW + r;
    const details = display?.details(sheet, originalIndex(r,true,true,ops,true), originalIndex(c,false,true));
    const authored = info.validations?.[key];
    let validation = details?.validation;
    if (authored?.original) {
      validation=display?.validationByName(authored.original);
    } else if (authored !== undefined) {
      const [rule, mode = 'stop', title, message, base, allowEmpty = true, listDisplay = 'unsorted',
        showHelp = false, helpTitle = '', helpText = ''] =
        Array.isArray(authored) ? authored : [authored];
      validation = rule ? {
        rule, mode, title, message,
        showHelp, helpTitle, helpText, allowEmpty, listDisplay, stop: mode === 'stop', authored: true, base,
        advice: mode === 'information' || mode === 'warning' ? mode : '',
        entries: rule.startsWith('cell-content-is-in-list(')
          ? Array.from(rule.matchAll(/"((?:[^"]|"")*)"/g), m => m[1].replaceAll('""', '"')) : [],
      } : undefined;
    }
    const override = info.comments?.[key];
    const origin = override?.[2];
    const note = origin !== undefined
      ? display?.details(Math.floor(origin / 2 ** 32), origin % MAX_ROW, Math.floor(origin / MAX_ROW) % 4096)
      : ops.length || info.cellShifts?.length ? originalNote(r,c) : details;
    const [comment, preserveMetadata] = override ?? [note?.comment || '', true];
    return { comment, attribution: comment && preserveMetadata ? note?.attribution : '', validation };
  }

  function calendarDate(input) {
    const iso = /^(\d{4})-(\d{2})-(\d{2})$/.exec(input);
    const formula = /^DATE\((\d{1,4});(\d{1,2});(\d{1,2})\)$/i.exec(input);
    const match = iso || formula;
    if (!match) return null;
    const [, y, m, d] = match.map(Number);
    if (y < 1 || m < 1 || m > 12 || d < 1) return null;
    const date = new Date(0);
    date.setUTCFullYear(y, m - 1, d);
    if (date.getUTCMonth() !== m - 1 || date.getUTCDate() !== d) return null;
    return { iso: match.slice(1).map((part, i) => part.padStart(i ? 2 : 4, '0')).join('-'),
      formula: 'DATE(' + [y, m, d].join(';') + ')' };
  }

  function clockTime(input) {
    const literal = /^(\d{1,2}):(\d{2})(?::(\d{2}))?$/.exec(input);
    const formula = /^TIME\((\d{1,2});(\d{1,2});(\d{1,2})\)$/i.exec(input);
    const match = literal || formula;
    if (!match) return null;
    const parts = [Number(match[1]), Number(match[2]), Number(match[3] || 0)];
    if (parts[0] > 23 || parts[1] > 59 || parts[2] > 59) return null;
    return { normalized: parts.map(n => String(n).padStart(2, '0')).join(':'),
      formula: 'TIME(' + parts.join(';') + ')' };
  }

  function temporalValidationCriteria(rule, parse) {
    const criteria = numericValidationCriteria(rule);
    if (!criteria) return null;
    const [first, last] = criteria.values.map(value => value ? parse(value) : null);
    return first && (!criteria.values[1] || last) ? { comparison: criteria.comparison, first, last } : null;
  }

  function textLengthCriteria(rule) {
    if (!rule.startsWith('cell-content-text-length')) return null;
    const criteria = numericValidationCriteria(rule.replace('cell-content-text-length', 'cell-content'));
    return criteria && criteria.values.every(value => !value || /^\d+$/.test(value)) ? criteria : null;
  }

  // Check the input before the spreadsheet interprets it.
  function validationError(rule, input, directEntry = false, literal = false) {
    if (!(rule?.stop || (directEntry && rule?.advice)) || (!input && rule.allowEmpty)) return '';
    if (/^cell-content-is-in-list\(\[[^\]]*#REF!/i.test(rule.rule))
      return rule.message || 'The list source was removed. Choose another range.';
    const address=validityRangeAddress(rule.rule);
    if (address && !isRelativeList(address) && !rule.authored) {
      try { currentListRange(address); }
      catch { return rule.message || 'The list source was removed. Choose another range.'; }
    }
    const error = rule.message || 'Value must satisfy ' + rule.rule;
    if (literal && input && /cell-content-is-(?:whole-number|decimal-number|date|time)\(\)/.test(rule.rule)) return error;
    if (!literal && input.startsWith('=')) {
      const requiresNumber = /cell-content-is-(?:whole|decimal)-number\(\)/.test(rule.rule);
      return directEntry && requiresNumber ? error : '';
    }
    if (!input) return error;
    if (rule.entries?.length) return directEntry || rule.entries.includes(input) ? '' : error;
    // ODF text-length rules compare the entered text, including spaces.
    const lengthRule = textLengthCriteria(rule.rule);
    if (lengthRule) {
      const [first, last] = lengthRule.values.map(Number);
      return comparisonAccepts(lengthRule.comparison, input.length, first, last) ? '' : error;
    }
    if (rule.rule.includes('cell-content-is-date()')) {
      const parsed = calendarDate(input);
      if (!parsed || !/^\d{4}-\d{2}-\d{2}$/.test(input)) return error;
      const bounds = temporalValidationCriteria(rule.rule, calendarDate);
      if (!bounds) return '';
      return comparisonAccepts(bounds.comparison, parsed.iso, bounds.first.iso, bounds.last?.iso) ? '' : error;
    }
    if (rule.rule.includes('cell-content-is-time()')) {
      const parsed = clockTime(input);
      if (!parsed || !input.includes(':')) return error;
      const bounds = temporalValidationCriteria(rule.rule, clockTime);
      if (!bounds) return '';
      return comparisonAccepts(bounds.comparison, parsed.normalized, bounds.first.normalized, bounds.last?.normalized) ? '' : error;
    }
    const value = Number(input);
    if (rule.rule.includes('cell-content-is-whole-number()') && !Number.isInteger(value)) return error;
    if (rule.rule.includes('cell-content-is-decimal-number()') && !Number.isFinite(value)) return error;
    const criteria = numericValidationCriteria(rule.rule);
    if (criteria && criteria.values.every(bound => !bound || numericLiteral.test(bound))) {
      const [first, last] = criteria.values.map(bound => bound === '' ? NaN : Number(bound));
      if (!numericComparisonAccepts(criteria.comparison, value, first, last)) return error;
    }
    return '';
  }

  function clipRect(x, y, w, h) {
    ctx.beginPath();
    ctx.rect(x, y, w, h);
    ctx.clip();
  }

  function wrapCellLines(text, width, limit, painter=ctx, endings=null) {
    const lines = [];
    for (const paragraph of text.replace(/\r\n?/g, '\n').split('\n')) {
      let line = '';
      for (const token of paragraph.match(/[ \t]+|[^ \t]+/gu) || []) {
        if (painter.measureText(line + token).width <= width) {
          line += token;
          continue;
        }
        if (line.trim()) {
          lines.push(line.trimEnd());
          if (lines.length >= limit) return lines;
        }
        line = '';
        const word = token.trimStart();
        if (painter.measureText(word).width <= width) {
          line = word;
          continue;
        }
        for (const letter of word) {
          if (line && painter.measureText(line + letter).width > width) {
            lines.push(line);
            if (lines.length >= limit) return lines;
            line = '';
          }
          line += letter;
        }
      }
      endings?.add(lines.length);
      lines.push(line.trimEnd());
      if (lines.length >= limit) break;
    }
    return lines;
  }

  function paintCell(x, y, cw, ch, appearance, cell, shaded, active, highlight) {
    ctx.fillStyle = appearance.background && appearance.background !== 'transparent' ? appearance.background : '#fff';
    ctx.fillRect(x, y, cw, ch);
    if (shaded) {
      ctx.fillStyle = 'rgba(26,115,232,0.10)';
      ctx.fillRect(x, y, cw, ch);
    }
    if (active || info.showGrid) {
      ctx.lineWidth = active ? 2 : 1;
      ctx.strokeStyle = active ? '#1a73e8' : (info.gridColor || defaultGridColour);
      ctx.strokeRect(x + (active ? 1 : 0.5), y + (active ? 1 : 0.5), cw - (active ? 1 : 0), ch - (active ? 1 : 0));
    }
    if (!cell || cw <= 2 || ch <= 2) return;

    const { kind, raw, text } = cell;
    if (!info.showZeros && kind === 'n' && raw !== '' && Number(raw) === 0) return;
    const formatted = display?.formatted(appearance, raw, kind, text, info.nullDate);
    let shown = formatted?.text ?? text;
    if (!shown) return;
    ctx.save();
    clipRect(x + 1, y + 1, cw - 2, ch - 2);
    const styledFont = appearance.family || appearance.size || appearance.weight || appearance.slant;
    const family = appearance.family ? appearance.family + ', system-ui, sans-serif'
      : styledFont ? 'system-ui, sans-serif' : 'system-ui, "Segoe UI", sans-serif';
    const fontStyle = styledFont ? `${appearance.slant || 'normal'} ${appearance.weight || 'normal'}` : 'normal normal';
    let fontSize = appearance.size || 13;
    ctx.font = styledFont ? `${fontStyle} ${fontSize}px ${family}` : FONT;
    ctx.fillStyle = highlight || formatted?.foreground || appearance.foreground || (kind === 'e' ? '#b3261e' : '#1f1f1f');
    ctx.textBaseline = 'middle';
    const justified=appearance.align==='justify' && kind==='t';
    const align=appearance.align==='justify'?'left':
      appearance.align || (kind==='n'?'right':kind==='t'?'left':'center');
    ctx.textAlign = align;
    const wrapped = kind === 't' && (appearance.wrap || justified);
    const fit = appearance.shrinkToFit && !wrapped && !appearance.rotation && !shown.includes('\n');
    const inset = wrapped ? 2 : 5;
    const indent=align==='left'?Math.min(Math.max(0,cw-inset),appearance.indent || 0):0;
    if (fit) {
      const width = ctx.measureText(shown).width, available = Math.max(1, cw - inset * 2 - indent);
      if (width > available) {
        fontSize = Math.max(1, fontSize * (available / width));
        ctx.font = `${fontStyle} ${fontSize}px ${family}`;
      }
    }
    if (kind === 'n' && ctx.measureText(shown).width > cw - 8 - indent) shown = '###';
    const tx = align === 'left' ? x + inset + indent : align === 'right' ? x + cw - inset : x + cw / 2;
    const step = Math.ceil(fontSize * 1.18);
    const endings=justified?new Set():null;
    const lineWidth=Math.max(1,cw-2*inset-indent);
    const lines=wrapped?wrapCellLines(shown,lineWidth,Math.max(1,Math.ceil((ch-4)/step)),ctx,endings):[shown];
    const textHeight = lines.length * step;
    const vertical = appearance.vertical || (wrapped || fit ? 'bottom' : 'middle');
    const firstY = vertical === 'top' ? y + 2 + step / 2
      : vertical === 'bottom' ? y + Math.max(2, ch - textHeight - 2) + step / 2
      : y + (ch - textHeight + step) / 2 + Number(!wrapped && !appearance.vertical);
    const rotated = !!appearance.rotation;
    if (rotated) {
      ctx.translate(tx, firstY);
      ctx.rotate(-appearance.rotation * Math.PI / 180);
    }
    const textX = rotated ? 0 : tx;
    const textY = rotated ? 0 : firstY;
    for (const [i, line] of lines.entries()) {
      const ty = textY + i * step;
      // Expand word gaps only on non-final lines of a paragraph.
      const words=justified && !endings.has(i)?line.match(/\S+\s*/gu):null;
      const stretch=words?.length>1 && !/^\s/u.test(line);
      if (stretch) {
        const gap=Math.max(0,lineWidth-ctx.measureText(line).width)/(words.length-1);
        let x=textX;
        for (const word of words) {
          ctx.fillText(word,x,ty);
          x+=ctx.measureText(word).width+gap;
        }
      } else ctx.fillText(line,textX,ty);
      if (appearance.underline || appearance.strike) {
        const length=stretch?lineWidth:ctx.measureText(line).width;
        const start = align === 'left' ? textX : align === 'right' ? textX - length : textX - length / 2;
        if (appearance.underline) {
          ctx.fillRect(start,ty+fontSize*0.33,length,1);
          if (appearance.doubleUnderline) ctx.fillRect(start,ty+fontSize*0.33+2,length,1);
        }
        if (appearance.strike) ctx.fillRect(start, ty, length, 1);
      }
    }
    ctx.restore();
  }

  async function draw() {
    const request = drawRequest;
    drawQueued = false;
    const dpr = (window.devicePixelRatio || 1) * magnification, w = scroller.clientWidth, h = scroller.clientHeight;
    if (canvas.width !== Math.round(w * dpr) || canvas.height !== Math.round(h * dpr)) {
      canvas.width = Math.round(w * dpr);
      canvas.height = Math.round(h * dpr);
      canvas.style.width = w + 'px';
      canvas.style.height = h + 'px';
    }
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    const visibleRows=updateHeadingWidth();
    const vx = Math.min(w, pinX()), vy = Math.min(h, pinY());
    const rows = [], cols = [];
    if (freezeRows) rows.push({ begin: 0, end: Math.min(freezeRows, visibleRows), edge: headH, limit: vy });
    if (vy < h) rows.push({
      begin: firstRow(), end: rowAt(h - 0.01) + 1, edge: vy, limit: h,
    });
    if (freezeCols) cols.push({ begin: 0, end: Math.min(freezeCols, columnAtOffset(vx - headW) + 1), edge: headW, limit: vx });
    if (vx < w) cols.push({
      begin: firstCol(), end: columnAtOffset(columnEdges[firstCol()] + w - vx) + 1, edge: vx, limit: w,
    });
    for (const pane of rows) pane.visible = visibleRanges(pane.begin, pane.end);
    placeFillGrip();
    const selection = referencePick?.area || handleDrag?.extent || box();
    const ranged = !!referencePick || !!handleDrag || selection.r1 !== selection.r2 || selection.c1 !== selection.c2;

    const cells = new Map(), windows = [];
    const expressions = (formulaView || highlightValues) && !info.sheets[sheet].protected ? new Map() : null;
    const fullText = !!display?.hasTextConditions || !!display?.hasFittedCells || markInvalid;
    for (const rr of rows) for (const cc of cols) {
      for (const [begin, end] of rr.visible) {
        windows.push(screenCells(sheet, begin, cc.begin, end - begin, cc.end - cc.begin, cells, fullText));
        if (expressions) windows.push(visibleExpressions(sheet,begin,cc.begin,end-begin,cc.end-cc.begin,expressions));
      }
      for (const m of merges) {
        if (m.r >= rr.end || m.c >= cc.end || m.re + m.down - 1 <= rr.begin || m.ce + m.across - 1 <= cc.begin) continue;
        if (m.r < rr.begin || m.c < cc.begin) {
          const r = Math.min(rr.begin, m.re - 1), c = Math.min(cc.begin, m.ce - 1);
          windows.push(screenCells(sheet, r, c, Math.min(rr.end, m.re) - r, Math.min(cc.end, m.ce) - c, cells, fullText));
          if (expressions) windows.push(visibleExpressions(sheet,r,c,Math.min(rr.end,m.re)-r,Math.min(cc.end,m.ce)-c,expressions));
        }
      }
    }
    for (const v of reportViews) {
      if (!v?.framed || v.source!==sheet || !v.groups) continue;
      for (const rr of rows) for (const cc of cols) {
        windows.push(readSubtotalLabels(v,rr.begin,rr.end,cc.begin,cc.end,cells,false));
      }
    }
    await Promise.all(windows);
    if (request !== drawRequest) return;
    const [thresholds, activeFormulas] = await Promise.all([
      display?.hasReferencedConditions ? readConditionalThresholds(cells) : undefined,
      display?.hasFormulaConditions ? readConditionalFormulas(cells, rows, cols) : undefined,
    ]);
    if (request !== drawRequest) return;
    const invalid = markInvalid ? await invalidCells(cells, rows, cols) : undefined;
    if (request !== drawRequest) return;
    const pictureFrames = [...(display?.sheets[sheet]?.pictures || []),
      ...info.pictures.filter(([i])=>i===sheet).map(([,row,column,w,h,path])=>({
        path, current:true, placement:{row,column,x:0,y:0,width:w*mmToPixel/100,height:h*mmToPixel/100},
      }))];
    const breakChanges=showPageBreaks && info.lineOps.filter(op=>op[0]===sheet);
    const chartFrames = chartObjects(sheet).filter(object => object.placement);
    const drawings=worksheetShapes();
    ctx.fillStyle = '#fff';
    ctx.fillRect(0, 0, w, h);
    for (const rr of rows) for (const cc of cols) {
      if (rr.limit <= rr.edge || cc.limit <= cc.edge) continue;
      ctx.save();
      clipRect(cc.edge, rr.edge, cc.limit - cc.edge, rr.limit - rr.edge);
      // Project the entire merge into each pane, then clip at the frozen boundary.
      const xAt = c => cc.edge + columnEdges[c] - columnEdges[cc.begin];
      const yAt = r => rr.edge + rowOffset(r) - rowOffset(rr.begin);
      const borders = [];
      let activeOutline;
      const paneMerges = merges.filter(m => m.r < rr.end && m.c < cc.end
        && m.re + m.down - 1 > rr.begin && m.ce + m.across - 1 > cc.begin);
      const painted = new Set();
      for (const [begin, end] of rr.visible) for (let r = begin; r < end; r++) {
        for (let c = cc.begin; c < cc.end; c++) {
          const merge = mergeAt(r, c, paneMerges);
          const anchorRow = merge?.r ?? r;
          const anchorCol = merge?.c ?? c;
          const endRow = Math.min(MAX_ROW, anchorRow + (merge?.down || 1));
          const endCol = Math.min(MAX_COL, anchorCol + (merge?.across || 1));
          const key = anchorRow * MAX_COL + anchorCol;
          if (merge) {
            if (painted.has(key)) continue;
            painted.add(key);
          }
          const cell = cells.get(key);
          const shaded = ranged && selection.r1 < endRow && selection.r2 >= anchorRow
            && selection.c1 < endCol && selection.c2 >= anchorCol;
          const active = sel.r >= anchorRow && sel.r < endRow && sel.c >= anchorCol && sel.c < endCol;
          const style = styleAt(anchorRow, anchorCol, cell, thresholds?.get(key), activeFormulas?.get(key));
          const appearance = reportViews.length ? reportAppearance(style,anchorRow,anchorCol,cells) : style;
          const x = xAt(anchorCol), y = yAt(anchorRow);
          const width = xAt(endCol) - x, height = yAt(endRow) - y;
          if (width <= 0 || height <= 0) continue;
          const paintedCell = fullText && cell?.kind === 't'
            ? { ...cell, text: appearance.wrap || appearance.align==='justify' ? cell.text.match(/^[\s\S]{0,2048}/u)[0]
              : cell.text.match(/^[\s\S]{0,256}/u)[0].replace(/[\t\n\r]/g, ' ') } : cell;
          const expression = expressions?.get(key);
          const highlight = highlightValues && expressions
            ? (expression ? '#008000' : cell?.kind === 'n' ? '#0000ff' : '#000000') : null;
          if (formulaView && expression) {
            paintCell(x, y, width, height, {...appearance,align:'left'}, {kind:'t',text:expression,raw:''}, shaded, active, highlight);
          } else paintCell(x, y, width, height, appearance, paintedCell, shaded, active, highlight);
          if (active) activeOutline = [x, y, width, height];
          if (appearance.borderTop) borders.push([appearance.borderTop, x, y, x + width, y]);
          if (appearance.borderRight) borders.push([appearance.borderRight, x + width, y, x + width, y + height]);
          if (appearance.borderBottom) borders.push([appearance.borderBottom, x + width, y + height, x, y + height]);
          if (appearance.borderLeft) borders.push([appearance.borderLeft, x, y + height, x, y]);
          if(markInputs && info.sheets[sheet].protected && !cellLocked(anchorRow,anchorCol) && width>8 && height>8){
            ctx.save();
            ctx.strokeStyle='#08764e';
            ctx.lineWidth=1;
            ctx.setLineDash([4,2]);
            ctx.strokeRect(x+1.5,y+1.5,width-3,height-3);
            ctx.restore();
          }
          if (invalid?.has(key) && width > 4 && height > 4) {
            ctx.lineWidth = 2;
            ctx.strokeStyle = '#d93025';
            ctx.beginPath();
            ctx.ellipse(x + width / 2, y + height / 2, width / 2 - 2, height / 2 - 2, 0, 0, 2 * Math.PI);
            ctx.stroke();
          }
          if (cellDetails(anchorRow, anchorCol).comment) {
            ctx.fillStyle = '#c3482b';
            ctx.fillRect(xAt(endCol) - 6, y + 1, 5, 5);
          }
          const pending=pendingCells.get(anchorRow*MAX_COL+anchorCol);
          if (pending && $('reviewMarks').checked && width>10 && height>10) {
            // Cell notes already use the top-right corner.
            if (pending.unrecorded) {
              ctx.fillStyle='#a2440d';
              ctx.fillRect(x+2,y+2,7,7);
            } else {
              ctx.fillStyle='#7442b5';
              ctx.beginPath();
              ctx.moveTo(x+2,y+2);
              ctx.lineTo(x+9,y+2);
              ctx.lineTo(x+2,y+9);
              ctx.closePath();
              ctx.fill();
            }
          }
        }
      }
      if (borders.length) {
        ctx.save();
        borders.sort((a, b) => a[0].width - b[0].width);
        for (const [{ ink, strokes }, startX, startY, endX, endY] of borders) {
          ctx.strokeStyle = ink;
          const length = Math.hypot(endX - startX, endY - startY);
          for (const [width, offset] of strokes) {
            if (width <= 0) continue;
            const dx = (startY - endY) / length * offset;
            const dy = (endX - startX) / length * offset;
            ctx.lineWidth = width;
            ctx.beginPath();
            ctx.moveTo(startX + dx, startY + dy);
            ctx.lineTo(endX + dx, endY + dy);
            ctx.stroke();
          }
        }
        if (activeOutline) {
          const [x, y, width, height] = activeOutline;
          ctx.lineWidth = 2;
          ctx.strokeStyle = '#1a73e8';
          ctx.strokeRect(x + 1, y + 1, width - 1, height - 1);
        }
        ctx.restore();
      }
      if (ranged) {
        const sx = clamp(xAt(selection.c1), cc.edge - 1, cc.limit + 1);
        const sy = clamp(yAt(selection.r1), rr.edge - 1, rr.limit + 1);
        const ex = clamp(xAt(selection.c2 + 1), cc.edge - 1, cc.limit + 1);
        const ey = clamp(yAt(selection.r2 + 1), rr.edge - 1, rr.limit + 1);
        ctx.lineWidth = 1;
        ctx.strokeStyle = referencePick ? '#933ca3' : handleDrag ? '#196247' : '#1a73e8';
        ctx.strokeRect(sx + 0.5, sy + 0.5, ex - sx, ey - sy);
      }
      const filter=!info.sheets[sheet].filterButtonsHidden && activeAutoFilter();
      if (filter && filter[1]-1>=rr.begin && filter[1]-1<rr.end) {
        const y=yAt(filter[1]-1);
        for (let c=Math.max(cc.begin,filter[4][0]);c<=Math.min(cc.end-1,filter[4][1]);c++) {
          if (W(c)<20 || yAt(filter[1])-y<14) continue;
          const x=xAt(c+1)-15;
          ctx.fillStyle=filter[4][7].some(([column])=>column===c)?'#155e47':'#52646c';
          ctx.fillRect(x,y+2,13,12);
          ctx.fillStyle='#fff';
          ctx.beginPath();
          ctx.moveTo(x+3,y+6);
          ctx.lineTo(x+10,y+6);
          ctx.lineTo(x+6.5,y+10);
          ctx.fill();
        }
      }
      if (showPageBreaks) {
        // Clip each pane independently so pinned and scrolling edges agree.
        ctx.save();
        ctx.strokeStyle='#1554b0';
        ctx.lineWidth=2;
        ctx.setLineDash([7,4]);
        ctx.beginPath();
        for (const [start,end] of rr.visible) {
          for (let r=start;r<end;r++) if (r && printBreakBefore(sheet,r,true,breakChanges)) {
            const y=yAt(r)+1;
            ctx.moveTo(cc.edge,y);
            ctx.lineTo(cc.limit,y);
          }
        }
        for (let c=cc.begin;c<cc.end;c++) if (c && printBreakBefore(sheet,c,false,breakChanges)) {
          const x=xAt(c)+1;
          ctx.moveTo(x,rr.edge);
          ctx.lineTo(x,rr.limit);
        }
        ctx.stroke();
        ctx.restore();
      }
      for (const picture of pictureFrames) paintPicture(picture,rr,cc);
      for (const object of chartFrames) paintSheetChart(object, rr, cc);
      for (const item of drawings) {
        const [x,y,w,h]=item.geometry;
        const left=cc.edge-columnEdges[cc.begin]+x,top=rr.edge-rowOffset(rr.begin)+y;
        if (left+w>cc.edge && left<cc.limit && top+h>rr.edge && top<rr.limit)
          paintShape(ctx,item,left,top,w,h);
      }
      ctx.restore();
    }

    if (headH) drawHeadings(w, h, rows, cols, selection);
    ctx.strokeStyle = '#8d9299';
    ctx.beginPath();
    if (freezeCols && vx < w) { ctx.moveTo(vx + 0.5, 0); ctx.lineTo(vx + 0.5, h); }
    if (freezeRows && vy < h) { ctx.moveTo(0, vy + 0.5); ctx.lineTo(w, vy + 0.5); }
    ctx.stroke();
    paintTrace(w,h);
  }

  function drawHeadings(w, h, rows, cols, selection) {
    ctx.fillStyle = '#f5f5f5';
    ctx.fillRect(0, 0, w, headH);
    ctx.fillRect(0, 0, headW, h);
    ctx.font = FONT;
    ctx.textAlign = 'center';
    ctx.textBaseline = 'middle';
    for (const cc of cols) {
      if (cc.limit <= cc.edge) continue;
      ctx.save();
      clipRect(cc.edge, 0, cc.limit - cc.edge, headH);
      for (let c = cc.begin; c < cc.end; c++) {
        if (W(c) === 0) continue;
        const x = colX(c);
        if (c >= selection.c1 && c <= selection.c2) {
          ctx.fillStyle = '#dbe7fb';
          ctx.fillRect(x, 0, W(c), headH);
        }
        ctx.fillStyle = '#555';
        ctx.fillText(colName(c), x + W(c) / 2, headH / 2 + 1);
        ctx.strokeStyle = '#cfcfcf';
        ctx.beginPath();
        ctx.moveTo(x + 0.5, 4);
        ctx.lineTo(x + 0.5, headH - 4);
        ctx.stroke();
      }
      ctx.restore();
    }
    for (const rr of rows) {
      if (rr.limit <= rr.edge) continue;
      ctx.save();
      clipRect(0, rr.edge, headW, rr.limit - rr.edge);
      for (const [begin, end] of rr.visible) for (let r = begin; r < end; r++) {
        const y = rowY(r);
        if (r >= selection.r1 && r <= selection.r2) {
          ctx.fillStyle = '#dbe7fb';
          ctx.fillRect(0, y, headW, rowHeight(r));
        }
        ctx.fillStyle = '#555';
        ctx.fillText(String(r + 1), headW / 2, y + rowHeight(r) / 2 + 1);
      }
      ctx.restore();
    }
    ctx.strokeStyle = '#cfcfcf';
    ctx.beginPath();
    ctx.moveTo(0, headH + 0.5); ctx.lineTo(w, headH + 0.5);
    ctx.moveTo(headW + 0.5, 0); ctx.lineTo(headW + 0.5, h);
    ctx.stroke();
  }

  function showName({ r1, c1, r2, c2 } = box()) {
    const first = colName(c1) + (r1 + 1);
    nameBox.value = r1 === r2 && c1 === c2 ? first : `${first}:${colName(c2)}${r2 + 1}`;
  }

  // Keep the physical focus on the scrolling grid. Expose just the active
  // cell to assistive technologies, even for a million-row worksheet.
  const parseColumn = value => Array.from(value).reduce((column, letter) => column * 26 + letter.charCodeAt(0) - 64, 0) - 1;

  $('viewInputs').onclick=$('browseInputs').onclick=async()=>{
    const owner=sheet,version=documentVersion;
    await finishEdit();
    if(owner!==sheet || version!==documentVersion || editing || ($('browseInputs').hidden && $('viewInputs').hidden))return;
    const view=$('inputRanges'),find=$('inputRangeFind'),list=$('inputRangeList');
    const items=[],pageSize=100;
    const nextCol=new Int32Array(MAX_COL);
    let first=-1;
    for(let c=MAX_COL-1;c>=0;c--){if(W(c))first=c;nextCol[c]=first;}
    const address=(r,c)=>colName(c)+(r+1);
    // An ODS reader can report adjacent cells separately, while Excel
    // may deliver a single run. Keep addresses stable across conversion.
    const ranges=[];
    for(const [r1,c1,r2,c2] of info.sheets[owner].unlocked || []){
      const last=ranges[ranges.length-1];
      if(last && last[0]===r1 && last[2]===r2 && last[3]+1===c1)last[3]=c2;
      else ranges.push([r1,c1,r2,c2]);
    }
    for(const [r1,c1,r2,c2] of ranges){
      const c=nextCol[c1];
      if(c<c1 || c>c2)continue;
      const r=rowHeight(r1)?r1:nextVisibleRow(r1,1);
      if(r<r1 || r>r2 || !rowHeight(r))continue;
      const merged=mergeAt(r,c);
      if(merged && (merged.r!==r || merged.c!==c))continue;
      const title=address(r1,c1)+(r2!==r1||c2!==c1?':'+address(r2,c2):'');
      items.push({r,c,title,first:address(r,c)});
    }
    let start=0,filtered=items;
    const render=()=>{
      list.replaceChildren();
      for(const item of filtered.slice(start,start+pageSize)){
        list.add(new Option(item.title+(item.first===item.title?'':' · starts at '+item.first),String(start+list.length)));
      }
      list.selectedIndex=list.length?0:-1;
      $('inputRangeBack').disabled=start===0;
      $('inputRangeNext').disabled=start+pageSize>=filtered.length;
      $('inputRangeGo').disabled=!list.length;
      $('inputRangeSummary').textContent=list.length?
        'Showing '+int(start+1)+'–'+int(start+list.length)+' of '+int(filtered.length)+' ranges.':'No visible inputs match.';
    };
    $('inputRangeSheet').textContent=info.sheets[owner].name+' · Hidden rows and columns are skipped.'+
      (readOnlyFile?' This workbook is read-only. Choose Edit a copy to fill these inputs.':'');
    find.value='';
    find.oninput=()=>{
      const query=find.value.trim().replaceAll('$','').toUpperCase();
      const exact=/^([A-Z]{1,3})([1-9]\d{0,6})$/.exec(query);
      if(exact){
        const c=parseColumn(exact[1]),r=Number(exact[2])-1;
        filtered=[];
        if(c<MAX_COL && r<MAX_ROW && W(c) && rowHeight(r) && !sheetCellLocked(r,c)){
          const merge=mergeAt(r,c);
          if(!merge || (merge.r===r && merge.c===c))filtered.push({r,c,title:query,first:query});
        }
      }else filtered=items.filter(item=>item.title.includes(query)||item.first.includes(query));
      start=0;render();
    };
    find.onkeydown=e=>{if(e.key==='ArrowDown' && list.length){e.preventDefault();list.focus();}};
    $('inputRangeNext').onclick=()=>{start+=pageSize;render();list.focus();};
    $('inputRangeBack').onclick=()=>{start-=pageSize;render();list.focus();};
    $('inputRangeCancel').onclick=()=>view.close();
    list.ondblclick=()=>{if(list.length)$('inputRangeForm').requestSubmit();};
    $('inputRangeForm').onsubmit=e=>{
      e.preventDefault();
      const item=list.selectedIndex<0?null:filtered[Number(list.value)];
      if(!item || owner!==sheet || version!==documentVersion || sheetCellLocked(item.r,item.c))return;
      view.close();select(item.r,item.c,false,true);scroller.focus();
    };
    render();view.showModal();find.focus();
  };

  let markInputs=false;
  $('markInputs').onclick=()=>{
    if($('markInputs').hidden)return;
    markInputs=!markInputs;
    $('markInputs').setAttribute('aria-pressed',String(markInputs));
    requestDraw();
    say(markInputs?'Editable inputs have dashed outlines. Tab moves to the next input.':'Input outlines hidden.');
    scroller.focus();
  };

  function cellLocked(r = sel.r, c = sel.c) {
    return !!readOnlyFile || sheetCellLocked(r,c);
  }

  // Inspection should describe the document's own permissions even when
  // this session makes the whole file read-only.
  function sheetCellLocked(r=sel.r,c=sel.c) {
    const current = info?.sheets[sheet];
    if (!current?.protected) return false;
    const runs = current.unlocked || [];
    let lo = 0, hi = runs.length;
    while (lo < hi) {
      const m = (lo + hi) >>> 1;
      const [r1,,r2,c2] = runs[m];
      if (r2 < r || (r1 <= r && c2 < c)) lo = m + 1;
      else hi = m;
    }
    if (lo === runs.length) return true;
    const [r1,c1,r2,c2] = runs[lo];
    return r < r1 || c < c1 || r > r2 || c > c2;
  }

  // On protected sheets Tab visits unlocked inputs in row order. Compare
  // runs, not cells. A repeated row can represent the entire sheet.
  function tabInput(r,c,direction) {
    const sheetInfo=info.sheets[sheet];
    if (!sheetInfo.protected) return false;
    const forward=direction>0;
    const visible=new Int32Array(MAX_COL);
    let column=-1;
    for (let i=forward?MAX_COL-1:0; i>=0 && i<MAX_COL; i-=direction) {
      if (W(i)) column=i;
      visible[i]=column;
    }
    let best=null;
    for (let pass=0;pass<2 && !best;pass++) {
      const from=pass ? (forward?-1:MAX_ROW) : r;
      for (const [r1,c1,r2,c2] of sheetInfo.unlocked || []) {
        if (forward ? r2<from : r1>from) continue;
        const edge=forward?c1:c2;
        const first=visible[edge];
        if (first<c1 || first>c2) continue;
        let row=forward ? Math.max(from,r1) : Math.min(from,r2);
        let col=first;
        if (row===from) {
          const start=forward?Math.max(c+1,c1):Math.min(c-1,c2);
          const candidate=visible[start];
          if (candidate>=c1 && candidate<=c2) col=candidate;
          else row+=direction;
        }
        if (row<r1 || row>r2) continue;
        if (!rowHeight(row)) { row=nextVisibleRow(row,direction); col=first; }
        if (row<r1 || row>r2 || !rowHeight(row)) continue;
        const index=row*MAX_COL+col;
        if (!best || direction*(index-best.index)<0) best={row,col,index};
      }
    }
    if (!best) say('No visible unlocked inputs on this sheet.',true);
    else select(best.row,best.col,false,true);
    return true;
  }

  let speechTimer;
  let spokenSheet;
  let extraSpeech = false, openingCell = true;
  function speechText(parts) {
    return parts.filter(Boolean).map(part=>String(part).trim()).filter(Boolean)
      .reduce((text,part)=>text + (!text ? '' : /[.!?…。！？]$/.test(text) ? ' ' : '. ') + part,'');
  }

  function announceCell(description,moved,hasGuidance) {
    clearTimeout(speechTimer);
    // Keep a stable live region for keyboard edits and range changes.
    // The focused cell exposes guidance, images and pivot context.
    // Repeating those through the live region duplicates speech in Orca.
    const live = $('cellSpeech');
    const repeat = extraSpeech || (!openingCell && (!moved || !hasGuidance));
    openingCell = false;
    const request = activeRequest;
    speechTimer = setTimeout(() => {
      if (request !== activeRequest || editing || document.activeElement !== scroller) return;
      const name = info.sheets[sheet].name;
      const message = spokenSheet === name ? description : speechText([name,description]);
      if (live.textContent !== message) live.textContent = message;
      const feedback=$('gridFeedback');
      if (repeat && feedback.textContent!==message) feedback.textContent=message;
      if (!repeat && feedback.textContent) feedback.textContent='';
      spokenSheet = name;
    }, 100);
  }

  function arrayAt(r,c) {
    const a=info.nativeArrays.find(([owner,top,left,bottom,right])=>
      owner===sheet && r>=top && r<=bottom && c>=left && c<=right);
    if (!a) return null;
    const [,top,left,bottom,right,live]=a;
    return {top,left,bottom,right,live,address:colName(left)+(top+1)+':'+colName(right)+(bottom+1)};
  }
  function selectMatrix() {
    if (editing || !info) return;
    const block=arrayAt(sel.r,sel.c);
    if (!block) {say('This cell is outside an array formula.');return;}
    if ($('cellInfo').open) $('cellInfo').close();
    sel={r:block.top,c:block.left,r2:block.bottom,c2:block.right};
    ensureVisible(sel.r,sel.c);
    scroller.focus();
    showActive();
    requestDraw();
    say('Selected array '+block.address+'.'+(block.live?' Edit with F2 and confirm with Ctrl+Shift+Enter.':''));
  }
  $('selectMatrix').onclick=selectMatrix;
  $('detailsArray').onclick=selectMatrix;

  function anchoredImageLabels(r,c) {
    const labels=[];
    const add=(title,description)=>labels.push(speechText([title ? 'Image '+title : 'Image',description]));
    for (const image of display?.sheets[sheet]?.pictures || []) {
      const frame=image.placement;
      if (frame?.row===undefined || frame.column===undefined) continue;
      const [row,column]=drawingAnchor(frame);
      if (row===r && column===c) add(image.title,image.description);
    }
    for (const [owner,row,column,,,,title,description] of info.pictures) {
      if (sheet===owner && row===r && column===c) add(title,description);
    }
    return labels;
  }

  async function validationState(r,c,cells) {
    const rows=[{begin:r,end:r+1,visible:[[r,r+1]]}];
    const audit={checked:0,skipped:0};
    const invalid=await invalidCells(cells,rows,[{begin:c,end:c+1}],audit);
    if (!audit.checked || audit.skipped) return 'Not checked';
    return invalid.has(r*MAX_COL+c) ? 'Invalid data' : 'Within rule';
  }

  function readableNumber(r,c,cell) {
    if(cell?.kind!=='n' || cell.raw==='')return '';
    if(!info.showZeros && Number(cell.raw)===0)return 'Zero hidden';
    const appearance=styleAt(r,c,cell);
    const text=display?.formatted(appearance,cell.raw,cell.kind,cell.text,info.nullDate)?.text;
    if(text===undefined || text===cell.text)return '';
    return text===''?'Hidden by format':text;
  }

  function describeCell(input, value, selection, comment, validation, state, cells) {
    const { r, c } = sel;
    const { r1, r2, c1, c2 } = selection;
    const address = (row, column) => colName(column) + (row + 1);
    const rendered=readableNumber(r,c,cells.get(r*MAX_COL+c));
    // The grid should not announce an engine preview at a different
    // precision before the formatted value. Cell details provides both.
    const label = [address(r, c), rendered ? 'Formatted value '+rendered :
      value || (input ? 'Empty result' : 'Blank')];
    if (input.startsWith('=')) label.push('Formula ' + input);
    const array=arrayAt(r,c);
    if (array) label.push((array.live?'Array ':'Cached array ')+array.address);
    if (showPageBreaks) {
      const changes=info.lineOps.filter(op=>op[0]===sheet);
      if (r && printBreakBefore(sheet,r,true,changes)) label.push('Manual page break before row '+(r+1));
      if (c && printBreakBefore(sheet,c,false,changes)) label.push('Manual page break before column '+colName(c));
    }
    if (extendSelection) label.push('Extended selection');
    if (r1 !== r2 || c1 !== c2) label.push('Selected ' + address(r1, c1) + ' through ' + address(r2, c2));
    const report=reportViews.length && reportAt(r,c);
    if (report) {
      const total=pivotTotalAt(report,r,c);
      const index=report.across ? c-report.totalColumn : r-report.totalRow;
      const measure=total && report.measures?.[index];
      label.push('Pivot '+report.name+(total?', grand total':'')+
        (measure?', '+measure.method+' - '+measure.name:''));
      const filter=pivotPageAt(report,r,c);
      if (filter!==null && !info.sheets[sheet].protected)
        label.push((filter<0?'Filter heading':'Page field '+(filter+1))+'. Alt+Down to change pivot filters');
      if (value && pivotValueAt(report,r,c)) label.push('Alt+Down for source rows');
      for (const caption of subtotalLabelsAt(report,r,c,cells)) label.push('Subtotal '+caption);
    }
    if (autoHeading(r,c)) label.push('AutoFilter heading. Alt+Down to choose a value');
    if (comment) label.push('Comment ' + comment);
    const reviewer=pendingCells.get(r*MAX_COL+c);
    if (reviewer) {
      label.push('Pending change'+(reviewer.author?' by '+reviewer.author:''));
      if (reviewer.unrecorded) label.push('Unrecorded edit. Review before saving');
    }
    const images=anchoredImageLabels(r,c);
    for (const image of images) label.push(image);
    if (validation?.showHelp && (validation.helpTitle || validation.helpText)) {
      label.push(validation.helpTitle,validation.helpText);
    }
    if (state==='Invalid data') label.push(state);
    if (state==='Not checked') label.push('Validation not checked');
    if (validation) label.push('Validation ' + (validation.message || validation.rule));
    const locked=cellLocked();
    if (readOnlyFile) label.push('Read-only');
    if (info.sheets[sheet].protected) label.push(sheetCellLocked()?'Locked':'Unlocked input');
    const description=speechText(label);
    const id = 'cell-' + sheet + '-' + r + '-' + c;
    // Chromium and AT-SPI may retain the physical indices of a reused
    // accessible object. Build a new row with its final coordinates before
    // exposing it. Keep the same object for edits and selection extensions.
    const previous = $('activeRow');
    const moved = previous.firstElementChild.id !== id;
    const row = moved ? previous.cloneNode(true) : previous;
    const cell = row.firstElementChild;
    const sheetLabel=info.sheets[sheet].name + ' worksheet';
    if (scroller.getAttribute('aria-label')!==sheetLabel) scroller.setAttribute('aria-label',sheetLabel);
    const changed=cell.getAttribute('aria-label')!==description;
    if (moved) {
      row.setAttribute('aria-rowindex', String(r + 1));
      cell.id = id;
      cell.setAttribute('aria-colindex', String(c + 1));
    }
    if (changed) cell.setAttribute('aria-label',description);
    if (state==='Invalid data') {
      if (cell.getAttribute('aria-invalid')!=='true') cell.setAttribute('aria-invalid','true');
    }
    else cell.removeAttribute('aria-invalid');
    if (cell.getAttribute('aria-readonly')!==String(locked)) cell.setAttribute('aria-readonly',String(locked));
    if (moved) {
      previous.replaceWith(row);
      scroller.setAttribute('aria-activedescendant',id);
    }
    if (moved || changed || spokenSheet!==info.sheets[sheet].name) announceCell(description,moved,
      !!report || state==='Invalid data' || images.length>0 || !!(validation?.showHelp && (validation.helpTitle || validation.helpText)));
  }

  // Give users a stable, selectable reading surface independently of
  // how their assistive technology handles live region announcements.
  const resultDisplays=[['','Normal'],['row-percentage','% of row'],['column-percentage','% of column'],
        ['total-percentage','% of grand total'],['index','Index'],['running-total','Running total'],
        ['member-difference','Difference from'],['member-percentage','% of item'],
        ['member-percentage-difference','% change from']];
  function measureDescription(measure) {
    const parts=[(subtotalTitle[measure.method] || measure.method)+' · '+measure.name];
    if (measure.view) {
      parts.push(resultDisplays.find(([id])=>id===measure.view)?.[1] || measure.view);
      if (measure.base) parts.push(measure.base);
      if (measure.view.startsWith('member-'))
        parts.push(measure.itemType==='named'?measure.itemName:measure.itemType+' item');
    }
    return parts.join(' · ');
  }
  const cellInfo=$('cellInfo');
  async function inspectCell() {
    if (!info || editing || document.querySelector('dialog[open]')) return;
    const request=activeRequest, version=documentVersion, owner=sheet;
    const {r,c}=sel, {r1,c1,r2,c2}=box();
    const range=r1!==r2 || c1!==c2;
    const cells=new Map();
    const [entry,stats]=await Promise.all([
      call('wb_input',owner,r,c),
      range ? call('wb_stat',owner,r1,c1,r2,c2) : null,
      screenCells(owner,r,c,1,1,cells,true),
    ]);
    if (request!==activeRequest || version!==documentVersion || owner!==sheet ||
        editing || document.querySelector('dialog[open]')) return;
    const address=(y,x)=>colName(x)+(y+1);
    const body=$('cellInfoBody');
    body.replaceChildren();
    const add=(name,value,style='')=>{
      const term=document.createElement('dt'), detail=document.createElement('dd');
      term.textContent=name;
      detail.textContent=value;
      detail.className=style;
      body.append(term,detail);
    };
    $('cellInfoTitle').textContent='Cell details · '+info.sheets[owner].name+' · '+address(r,c);
    const cell=cells.get(r*MAX_COL+c);
    const shown=readableNumber(r,c,cell);
    if(shown){
      add('Formatted value',shown);
      add('Stored number',cell.raw);
    }else add('Value',cell?.text || (entry.text?'Empty result':'Blank'));
    if (entry.text.startsWith('=')) add('Formula',entry.text,'expression');
    else if (entry.text && entry.text!==cell?.text && (!shown || entry.text!==cell.raw)) add('Input',entry.text);
    const block=arrayAt(r,c);
    $('detailsArray').hidden=!block;
    if (block) add(block.live?'Array formula':'Cached array',block.address);
    const merged=mergeAt(r,c);
    if (merged) add('Merged cells',address(merged.r,merged.c)+':'+address(merged.r+merged.down-1,merged.c+merged.across-1));
    if (range) {
      add('Selection',address(r1,c1)+':'+address(r2,c2));
      const numbers=stats.text.split('\t');
      add('Selection totals',summaryNames.map((name,i)=>name+' '+numbers[i]).join(' · '));
    }
    const report=reportViews.find(v=>v && v.source===sheet && r>=v.r && r<=v.bottom && c>=v.c && c<=v.right);
    const records=$('detailsRecords');
    records.hidden=true;
    if (report) {
      add('Pivot table',report.name);
      const pivot=effectiveAxes(workbookPivots()[reportViews.indexOf(report)]);
      try {
        const source=pivot.sourceOverride || pivot.createdSource || currentLocalRange(pivot.source);
        add('Source',info.sheets[source.source].name+' · '+address(source.r,source.c)+':'+
          address(source.r+source.height-1,source.c+source.width-1));
      } catch {add('Source','Unavailable');}
      const axes=pivot.multiAxis || {rows:[pivot.fields[0]],columns:[pivot.fields[1]]};
      if (axes.rows[0]) add('Rows',axes.rows.join(' / '));
      if (axes.columns[0]) add('Columns',axes.columns.join(' / '));
      const values=pivot.measures || [{name:pivot.fields[2],method:pivot.method}];
      add('Measures',values.map(measureDescription).join('\n'));
      const pages=activePages(pivot);
      if (pages.length) add('Page fields',pages.map(p=>p.name+' · '+(p.selected ?? 'All items')).join('\n'));
      if (pivot.sourceFilter) add('Source filter',pivot.sourceFilter.clauses.length+(pivot.sourceFilter.clauses.length===1?' condition':' conditions'));
      if (pivot.fieldLimits?.size) add('Limits',[...pivot.fieldLimits].map(([name,v])=>
        name+' · '+(v.mode==='from-top'?'Top ':'Bottom ')+v.count+' by '+v.measure).join('\n'));
      if (report.framed && pivotValueAt(report,r,c)) {
        if (report.groups) await readSubtotalLabels(report,r,r+1,c,c+1,cells,true);
        if (request!==activeRequest || version!==documentVersion || owner!==sheet ||
            editing || document.querySelector('dialog[open]')) return;
        const labels=subtotalLabelsAt(report,r,c,cells);
        if (pivotTotalAt(report,r,c)) labels.push('Grand total');
        if (labels.length) add('Totals',labels.join('\n'));
        records.hidden=range || !cell?.text;
        records.onclick=()=>{
          if (request!==activeRequest || version!==documentVersion || owner!==sheet) return;
          cellInfo.close();
          scroller.focus();
          openPivotCell(r,c);
        };
      }
    }
    const {comment,validation}=cellDetails(r,c);
    if (validation) {
      const state=await validationState(r,c,cells);
      if (version!==documentVersion || owner!==sheet || request!==activeRequest ||
          editing || document.querySelector('dialog[open]')) return;
      add('Rule check',state,state==='Invalid data'?'outsideRule':'');
    }
    if (comment) add('Comment',comment);
    for (const image of anchoredImageLabels(r,c)) add('Picture',image);
    if (validation) {
      if (validation.showHelp && (validation.helpTitle || validation.helpText)) add('Guidance',speechText([validation.helpTitle,validation.helpText]));
      add('Validation',validation.message || validation.rule);
    }
    if (readOnlyFile) add('Workbook access','Read-only');
    if (info.sheets[owner].protected) add('Protection',sheetCellLocked()?'Locked':'Unlocked input');
    clearTimeout(speechTimer);
    cellInfo.showModal();
  }
  $('inspectCell').onclick=inspectCell;
  $('cellInfoClose').onclick=()=>cellInfo.close();
  cellInfo.onclose=()=>{
    // The close event can arrive after the next keyboard action. Keep
    // focus if the user has already moved to the name box or another tool.
    const active=document.activeElement;
    if (active===document.body || active===$('inspectCell')) scroller.focus();
  };

  const summaryNames = ['Sum','Numbers','Average','Minimum','Maximum','Populated cells','Errors'];
  let summaryIndex = 0, summaryValues = null;
  function showSummary() {
    const suffix = summaryIndex === 0 ? ' · ' + int(summaryValues[1]) + ' numbers' : '';
    agg.textContent = summaryNames[summaryIndex] + ' ' + summaryValues[summaryIndex] + suffix;
    agg.title = 'View selection statistics';
    agg.disabled = false;
  }
  agg.onclick = () => {
    if (!summaryValues) return;
    $('summaryAddress').textContent = nameBox.value;
    const choices = $('summaryChoices');
    choices.replaceChildren();
    for (const [i,name] of summaryNames.entries()) {
      const option = document.createElement('button'), value = document.createElement('strong');
      option.type = 'button';
      value.textContent = summaryValues[i];
      option.append(name,value);
      option.setAttribute('aria-pressed',String(i === summaryIndex));
      option.onclick = () => {
        summaryIndex = i;
        if (summaryValues) showSummary();
        $('summaryDialog').close();
      };
      choices.append(option);
    }
    $('summaryDialog').showModal();
    choices.children[summaryIndex].focus();
  };
  $('summaryClose').onclick = () => $('summaryDialog').close();
  $('summaryDialog').onclose = () => {
    if (document.activeElement === agg) scroller.focus();
  };

  const traceBar = $('traceBar'), traceSelect = $('traceLinks');
  let downstream = false, tracingErrors = false, traceTicket = 0, targets = [];
  let traceDepth = 1;
  let heldTrace = null;
  function holdTrace(hold) {
    heldTrace = hold ? [sheet,sel.r,sel.c] : null;
    $('traceAuto').setAttribute('aria-pressed', String(!hold));
    $('traceAuto').textContent = hold ? 'Held' : 'Auto';
  }
  const visits = [];
  const cellLabel = (r,c) => colName(c) + (r + 1);
  function traceAddress([i,r,c,lastRow,lastCol]) {
    const end = r === lastRow && c === lastCol ? '' : ':' + cellLabel(lastRow,lastCol);
    return info.sheets[i].name + '.' + cellLabel(r,c) + end;
  }
  async function traceRefresh() {
    if (traceBar.hidden || !info) return;
    const ticket = ++traceTicket;
    targets = [];
    traceSelect.replaceChildren();
    traceSelect.disabled = $('traceFollow').disabled = true;
    $('traceBack').disabled = !visits.length;
    const [owner,row,col] = heldTrace || [sheet,sel.r,sel.c];
    $('traceSource').textContent = (heldTrace ? 'Held at ' : '') + cellLabel(row,col);
    $('traceInputs').setAttribute('aria-pressed', String(!downstream && !tracingErrors));
    $('traceOutputs').setAttribute('aria-pressed', String(downstream));
    $('traceErrors').setAttribute('aria-pressed', String(tracingErrors));
    $('traceLess').hidden = $('traceMore').hidden = tracingErrors;
    $('traceLess').disabled = traceDepth === 0;
    $('traceMore').disabled = traceDepth >= 32;
    const reply = tracingErrors ? await call('wb_error_links',owner,row,col)
      : traceDepth === 1 ? await call('wb_formula_links',owner,row,col,Number(downstream))
      : await call('wb_trace_levels',owner,row,col,Number(downstream),traceDepth);
    if (ticket !== traceTicket || traceBar.hidden) return;
    const { links, more, error, pending } = JSON.parse(reply.text);
    targets = links;
    for (const [index, area] of links.entries()) {
      const parent = area.length > 5 ? traceAddress([area[5],area[6],area[7],area[6],area[7]]) : '';
      const address = traceAddress(area);
      const description = !parent ? address : downstream ? parent + ' → ' + address : address + ' → ' + parent;
      const item = new Option(description, String(index));
      item.disabled = !visibleTab(info.sheets[area[0]]);
      traceSelect.add(item);
    }
    const label = downstream ? 'dependents' : 'precedents';
    $('traceCount').textContent = more ? 'First 128 ' + label :
      links.length ? links.length + ' linked ' + (links.length === 1 ? 'range' : 'ranges') : 'No direct ' + label;
    if (tracingErrors) {
      $('traceCount').textContent = pending ? 'Press F9 to update results' :
        !error ? 'No error in this cell' : more ? 'Partial error trace' :
        links.length ? links.length + (links.length === 1 ? ' error link' : ' error links') : 'Error in this cell, no linked inputs';
    }
    if (!tracingErrors && traceDepth !== 1) {
      $('traceCount').textContent = !traceDepth ? 'Arrows cleared' :
        (more ? 'Partial trace' : 'Level ' + traceDepth) + ' · ' + links.length + (links.length === 1 ? ' link' : ' links');
    }
    const first = links.findIndex(a => visibleTab(info.sheets[a[0]]));
    traceSelect.selectedIndex = first;
    traceSelect.disabled = $('traceFollow').disabled = first < 0;
    requestDraw();
  }
  function traceHide() {
    holdTrace(false);
    traceTicket++;
    traceBar.hidden = true;
    $('traceStart').setAttribute('aria-expanded','false');
    targets = [];
    visits.length = 0;
    requestDraw();
  }
  async function traceShow(outputs, errors = false) {
    if (!info) return;
    await finishEdit();
    traceBar.hidden = false;
    $('traceStart').setAttribute('aria-expanded','true');
    downstream = outputs;
    tracingErrors = errors;
    if (heldTrace) holdTrace(true);
    traceDepth = 1;
    ensureVisible(sel.r,sel.c);
    await traceRefresh();
  }
  async function visitTrace(back) {
    const selected = back ? visits.pop() : targets[traceSelect.selectedIndex];
    if (!selected || !visibleTab(info.sheets[selected[0]])) return;
    if (!back) {
      visits.push([sheet,sel.r,sel.c,sel.r2,sel.c2]);
      if (visits.length > 64) visits.shift();
    }
    const [owner,r,c,r2,c2] = selected, version = documentVersion;
    if (owner !== sheet) await activateSheet(owner);
    if (owner !== sheet || version !== documentVersion || traceBar.hidden) return;
    sel = { r,c,r2,c2 };
    ensureVisible(r,c);
    if (heldTrace) {
      holdTrace(true);
      await traceRefresh();
    }
    showActive();
    scroller.focus();
  }
  $('traceAuto').onclick = () => {
    holdTrace(!heldTrace);
    traceRefresh();
  };
  $('traceReload').onclick = () => traceRefresh();
  $('traceStart').onclick = () => traceBar.hidden ? traceShow(false) : traceHide();
  $('traceInputs').onclick = () => traceShow(false);
  $('traceMore').onclick = () => { traceDepth = Math.min(32,traceDepth+1); traceRefresh(); };
  $('traceLess').onclick = () => { traceDepth = Math.max(0,traceDepth-1); traceRefresh(); };
  $('traceErrors').onclick = () => traceShow(false,true);
  $('traceOutputs').onclick = () => traceShow(true);
  $('traceClose').onclick = () => { traceHide(); scroller.focus(); };
  $('traceFollow').onclick = () => visitTrace(false);
  $('traceBack').onclick = () => visitTrace(true);
  traceSelect.onchange = requestDraw;
  traceBar.onkeydown = event => {
    if (event.key === 'Escape') { event.preventDefault(); traceHide(); scroller.focus(); }
  };

  function paintTrace(w,h) {
    if (traceBar.hidden || editing || !targets.length) return;
    const point = (r,c) => {
      if ((r >= freezeRows && r < firstRow()) || (c >= freezeCols && c < firstCol())) return;
      const x = colX(c) + W(c)/2, y = rowY(r) + rowHeight(r)/2;
      return x >= headW && x < w && y >= headH && y < h && W(c) && rowHeight(r) ? [x,y] : null;
    };
    const source = heldTrace ? point(heldTrace[1],heldTrace[2]) : point(sel.r,sel.c);
    if (!source && !tracingErrors && traceDepth === 1) return;
    ctx.save();
    clipRect(headW, headH, w-headW, h-headH);
    for (const [index,[i,r,c,r2,c2]] of targets.entries()) {
      if (sheet !== i) continue;
      const target = point(r,c);
      const edge = targets[index];
      const parent = edge.length > 5 ? (edge[5] === sheet ? point(edge[6],edge[7]) : null) : source;
      if (!target || !parent) continue;
      const active = index === traceSelect.selectedIndex;
      ctx.lineWidth = active ? 2 : 1.25;
      ctx.strokeStyle = ctx.fillStyle = tracingErrors ? (active ? '#ae251c' : '#d36557')
        : (active ? '#175fad' : '#5684ad');
      if (r !== r2 || c !== c2) {
        const x = colX(c), y = rowY(r);
        ctx.strokeRect(x+1,y+1,Math.min(w,colX(c2)+W(c2))-x-2,Math.min(h,rowY(r2)+rowHeight(r2))-y-2);
      }
      const [start, end] = downstream ? [parent,target] : [target,parent];
      if (start[0]===end[0] && start[1]===end[1]) continue;
      ctx.beginPath();
      ctx.arc(start[0],start[1],3,0,Math.PI*2);
      ctx.fill();
      ctx.beginPath();
      ctx.moveTo(...start);
      ctx.lineTo(...end);
      ctx.stroke();
      ctx.save();
      ctx.translate(...end);
      ctx.rotate(Math.atan2(end[1]-start[1], end[0]-start[0]));
      ctx.beginPath();
      ctx.moveTo(0,0);
      ctx.lineTo(-9,-4);
      ctx.lineTo(-9,4);
      ctx.fill();
      ctx.restore();
    }
    ctx.restore();
  }

  function showActive() {
    $('followLink').hidden=true;
    if (!traceBar.hidden) {
      if (heldTrace && heldTrace[0] !== sheet) holdTrace(false);
      if (!heldTrace) traceRefresh();
    }
    const merged = mergeAt(sel.r,sel.c);
    $('mergeCells').textContent = merged ? 'Unmerge' : 'Merge cells';
    $('mergeCells').title = merged ? 'Restore the individual cells' : 'Merge the selected cells';
    $('mergeCells').disabled = info.sheets[sheet].protected;
    syncFormat();
    updateEntryTools();
    const block=arrayAt(sel.r,sel.c);
    $('selectMatrix').hidden=!block;
    $('selectMatrix').title=block?'Select array '+block.address+' (Ctrl+/)':'Select the entire array (Ctrl+/)';
    const selection = box();
    const { r1, c1, r2, c2 } = selection;
    const single = r1 === r2 && c1 === c2;
    if (document.activeElement !== nameBox) showName(selection);
    const { comment, validation } = cellDetails(sel.r, sel.c);
    $('comment').textContent = comment ? 'Edit comment' : 'Comment';
    $('comment').title = comment || 'Add a comment to this cell';
    const showHelp = validation?.showHelp && (validation.helpTitle || validation.helpText);
    $('inputHelpTitle').textContent = showHelp ? validation.helpTitle || '' : '';
    $('inputHelpText').textContent = showHelp ? validation.helpText || '' : '';
    $('inputHelp').hidden = !showHelp;
    editor.title = validation?.message || validation?.rule || '';
    fbar.title = editor.title;
    const request = ++activeRequest;
    $('columnChoices').hidden=true;
    showValidationChoices(validation, sel.r, sel.c, request);
    copyCache = null;
    if (!editing) {
      inputReady = false;
      fbar.value = '';
      call('wb_input', sheet, sel.r, sel.c).then(({ text }) => {
        if (request === activeRequest && !editing) {
          $('columnChoices').hidden=!!text || !single || !!validation || !!merged || !!block ||
            info.sheets[sheet].protected || sel.c>=info.sheets[sheet].cols;
          fbar.value = text;
          if(single)showWorkbookLink(text);
          const key = sel.r * MAX_COL + sel.c;
          const active = new Map();
          screenCells(sheet, sel.r, sel.c, 1, 1, active, true).then(async() => {
            if (request!==activeRequest || editing) return;
            const state=validation ? await validationState(sel.r,sel.c,active) : null;
            if (request!==activeRequest || editing) return;
            const v=reportAt(sel.r,sel.c);
            if (v?.groups) await readSubtotalLabels(v,sel.r,sel.r+1,sel.c,sel.c+1,active,true);
            if (request === activeRequest && !editing) describeCell(text, active.get(key)?.text, selection, comment, validation,state,active);
          });
          inputReady = true;
        }
      });
    }
    summaryValues = null;
    agg.disabled = true;
    agg.title = '';
    if (single) {
      agg.textContent = info ? `${int(info.cells)} cells \u00b7 ${int(info.formulas)} formulas` : '';
      if (info?.sheets[sheet]?.protected) agg.textContent = (readOnlyFile?'Read-only · ':'')+
        (sheetCellLocked()?'Locked cell':'Unlocked input')+' · '+agg.textContent;
    } else {
      call('wb_stat', sheet, r1, c1, r2, c2).then(({ text }) => {
        if (request !== activeRequest) return;
        summaryValues = text.split('\t');
        showSummary();
      });
    }
    if ((r2 - r1 + 1) * (c2 - c1 + 1) <= 4096) {
      prepareCopy().then(data => { if (request === activeRequest) copyCache = data; });
    }
  }

  let extendSelection=false;
  function setExtendMode(enabled,announce=true) {
    if (extendSelection && !enabled && announce) {
      // Keep the rectangle while moving the active corner to its far end.
      sel={r:sel.r2,c:sel.c2,r2:sel.r,c2:sel.c};
    }
    extendSelection=enabled;
    const button=$('extendMode');
    button.setAttribute('aria-pressed',String(enabled));
    button.textContent=enabled?'EXT':'STD';
    if (announce) {
      showActive();
      requestDraw();
      say(enabled?'Extended selection. Arrows or a click extend the range. F8 returns to standard selection.':'Standard selection.');
      scroller.focus();
    }
  }
  $('extendMode').onclick=async()=>{
    await finishEdit();
    if (!editing) setExtendMode(!extendSelection);
  };

  function select(r, c, extend, reveal) {
    r = clamp(r, 0, MAX_ROW - 1);
    c = clamp(c, 0, MAX_COL - 1);
    const merge = mergeAt(r, c);
    if (merge) ({ r, c } = merge);
    if (extend) { sel.r2 = r; sel.c2 = c; } else sel = { r, c, r2: r, c2: c };
    if (reveal) ensureVisible(r, c);
    showActive();
    requestDraw();
  }

  // The name box also accepts A1-style addresses for navigation and selection.
  nameBox.addEventListener('blur', () => showName());
  nameBox.addEventListener('keydown', async event => {
    if (event.key !== 'Enter' && event.key !== 'Escape') return;
    event.preventDefault();
    event.stopPropagation();
    if (event.key === 'Escape') {
      scroller.focus();
      showActive();
      return;
    }
    const typed = nameBox.value.trim();
    if (typed.includes('.') || typed.includes('!')) {
      const qualified = /^\$?(?:'((?:[^']|'')+)'|([^:!'$]+))[.!](\$?[a-z]+\$?[1-9]\d*(?::\.?\$?[a-z]+\$?[1-9]\d*)?)$/i.exec(typed);
      if (qualified) {
        const title = qualified[1]?.replaceAll("''", "'") || qualified[2];
        const source = info.sheets.findIndex(item => visibleTab(item) && item.name.toUpperCase() === title.toUpperCase());
        try {
          if (source < 0) throw new Error('No visible worksheet named ' + title + '.');
          const range = localRange(qualified[3],source);
          await jumpToName(range);
          return;
        } catch (error) {
          say(error.message,true);
          nameBox.select();
          return;
        }
      }
    }
    const address = nameBox.value.trim().toUpperCase();
    const named = info.namedRangeIndex.get(address);
    if (named) { await jumpToName(named); return; }
    const match = /^\$?([A-Z]{1,3})\$?([1-9]\d{0,6})(?::\$?([A-Z]{1,3})\$?([1-9]\d{0,6}))?$/.exec(address);
    if (match) {
      const c = parseColumn(match[1]), r = Number(match[2]) - 1;
      const c2 = parseColumn(match[3] || match[1]), r2 = Number(match[4] || match[2]) - 1;
      if (c < MAX_COL && c2 < MAX_COL && r < MAX_ROW && r2 < MAX_ROW) {
        await finishEdit();
        const anchor = mergeAt(r, c);
        sel = { r: anchor?.r ?? r, c: anchor?.c ?? c, r2: match[3] ? r2 : anchor?.r ?? r, c2: match[3] ? c2 : anchor?.c ?? c };
        ensureVisible(sel.r, sel.c);
        scroller.focus();
        showActive();
        return;
      }
    }
    say('Enter a cell or range address within this sheet.', true);
    nameBox.select();
  });

  const rangeDialog = $('rangeDialog'), rangeChoice = $('rangeChoice');
  async function jumpToName({ source, r, c, height, width }) {
    await finishEdit();
    if (sheet !== source) {
      await activateSheet(source);
      if (sheet !== source) return;
    }
    sel = { r, c, r2: r + height - 1, c2: c + width - 1 };
    ensureVisible(r,c);
    scroller.focus();
    showActive();
    requestDraw();
  }
  $('defineDatabase').onclick=async()=>{
    const version=documentVersion, owner=sheet;
    await finishEdit();
    if (version!==documentVersion || owner!==sheet || editing) return;
    const dialog=$('databaseDialog'), apply=$('databaseApply'), issue=$('databaseIssue');
    const {r1,c1,r2,c2}=box();
    $('databaseForm').reset();
    $('databaseAddress').textContent=info.sheets[owner].name+' · '+cellLabel(r1,c1)+':'+cellLabel(r2,c2);
    $('databaseHeader').checked=r1!==r2;
    issue.textContent='';
    $('databaseForm').onsubmit=async event=>{
      event.preventDefault();
      if (apply.disabled || version!==documentVersion || owner!==sheet) return;
      const name=$('databaseName').value.trim();
      apply.disabled=true;
      try {
        const result=await send('wb_define_database',enc.encode(name),owner,r1,c1,r2,c2,
          Number($('databaseHeader').checked));
        if (result.result<0) throw new Error(result.text);
        dialog.close();
        await refresh();
        say('Defined database range '+name+'. Use F5 to select it.');
      } catch(error) { issue.textContent=error.message; }
      finally { apply.disabled=false; }
    };
    dialog.showModal();
    $('databaseName').focus();
  };
  $('databaseCancel').onclick=()=>$('databaseDialog').close();
  const tip=$('extendedTip');
  const controlHelp={
    officeHome:'Return to the Hart Office app tiles. Save your changes before leaving.',
    openReadOnly:'Inspect a workbook without allowing edits. You can still select, copy, search and export.',
    editCopy:'Make an unsaved editable copy. The original file stays unchanged.',
    downloadSource:'Download the exact original file, including any earlier versions.',
    versions:'Inspect stored versions or compare a selection with another workbook. Saved copies can include earlier versions.',
    viewHelp:'Search the offline guide while keeping this workbook read-only. F1.',
    viewReview:'Inspect pending changes and show their cells. Edit a copy to make a decision.',
    new:'Start an empty workbook in this tab. Save any changes to your current workbook first.',
    open:'Choose a local workbook or delimited text file. Save your current work first. Ctrl+O.',
    save:'Save the active workbook or template. If your browser downloads a copy, check it before closing. Ctrl+S.',
    saveAs:'Choose a different ODS destination. Your next Save uses it after a successful write. Ctrl+Shift+S.',
    recentFiles:'Opt into a list of up to five recently opened files for this tab only.',
    reloadFile:'Return to the opened file or your latest save. Reloading discards edits and history after confirmation.',
    closeFile:'Close the current workbook and start a blank one in the same tab.',
    manageTabs:'Show or hide tabs, set their colour or manage protection for the workbook and individual sheets.',
    printCells:'Choose worksheets or a selection, then check page settings, download a PDF or save a web page. Ctrl+P.',
    formatCells:'Set number formats, appearance and permissions for the selection. Ctrl+1.',
    paintFormat:'Copy a format or rectangular pattern. Select the target and choose Paint format again. Escape cancels.',
    repeatFormat:'Repeat the last direct format on another range. Ctrl+Shift+Y.',
    analyse:'Choose a table with headings. Filter it, group matching rows or build a pivot report.',
    validation:'Set allowed inputs and the message to show when a value falls outside the rule.',
    name:'Enter an address such as B2:D7 or a workbook name. Press Enter to select it. Ctrl+Shift+F5.',
    formula:'Inspect the active cell or enter a formula beginning with =. Press Enter to apply it. Ctrl+Shift+F2.',
    scroller:'Move with the arrow keys. F2 edits the cell. F6 moves between controls. Press F8 to extend a selection.',
    viewOptions:'Change display options or redraw the grid without editing cells.',
    recalculate:'Update calculated values. F9 recalculates pending work. Ctrl+Shift+F9 recalculates every formula.',
  };
  function explainControl(target) {
    if (tip.hidden || !(target instanceof Element)) return;
    const el=target.closest('button,select,input,#scroller,#officeHome');
    if (!el || !el.closest('#bar,#sheetStrip,#fbar,#status,#scroller')) return;
    const name=el.getAttribute('aria-label') || (el.tagName==='BUTTON' && el.textContent.trim()) || el.title;
    const text=controlHelp[el.id] || el.getAttribute('aria-description') || el.title;
    if (!name && !text) return;
    $('tipName').textContent=name || 'Worksheet control';
    $('tipBody').textContent=text && text!==name ? text :
      (el.disabled?'This control is unavailable for the current selection.':'Press F1 to search the offline guide.');
    tip.classList.toggle('above',el.getBoundingClientRect().top>innerHeight/2);
  }
  let tipPointerTarget=null;
  function extendedHelp(target) {
    tipPointerTarget=null;
    tip.hidden=false;
    explainControl(target?.closest('button,select,input,#scroller,#officeHome') || scroller);
  }
  $('extendedHelp').onclick=()=>{
    $('helpDialog').close();
    $('new').focus();
    extendedHelp($('new'));
  };
  // Closing a dialog can fire pointerover on the uncovered grid without
  // mouse movement. Keep the keyboard tip until the pointer actually moves.
  document.addEventListener('pointermove',event=>{
    if (tip.hidden || event.target===tipPointerTarget) return;
    tipPointerTarget=event.target;
    explainControl(event.target);
  });
  document.addEventListener('focusin',event=>{
    tipPointerTarget=null;
    explainControl(event.target);
  });
  document.addEventListener('pointerdown',()=>{tip.hidden=true;},true);
  document.addEventListener('keydown',event=>{
    if (event.key==='F1' && event.shiftKey && !event.ctrlKey && !event.metaKey && !event.altKey &&
        info && !editing && !document.body.inert && !document.querySelector('dialog[open]')) {
      event.preventDefault();
      event.stopImmediatePropagation();
      if (event.repeat) return;
      if (tip.hidden) extendedHelp(document.activeElement);
      else tip.hidden=true;
    } else if (!tip.hidden && event.key==='Escape') {
      event.preventDefault();
      event.stopImmediatePropagation();
      tip.hidden=true;
    } else if (!tip.hidden && !['Shift','Control','Alt','Tab','F6'].includes(event.key)) {
      tip.hidden=true;
    }
  },true);
  const helpDialog=$('helpDialog'), helpQuery=$('helpQuery');
  const helpTopics=[...$('helpTopics').querySelectorAll('details')].map(node=>({
    node, text:node.textContent.toLowerCase()
  }));
  function filterHelp() {
    const terms=helpQuery.value.toLowerCase().trim().split(/\s+/).filter(Boolean);
    let count=0;
    for (const {node,text} of helpTopics) {
      node.hidden=!terms.every(word=>text.includes(word));
      node.open=!node.hidden && terms.length>0;
      if (!node.hidden) count++;
    }
    $('helpTopics').scrollTop=0;
    $('helpCount').textContent=count ? count+(count===1?' topic':' topics') : 'No matching topics. Try a shorter search.';
  }
  function openCalcHelp() {
    helpQuery.value='';
    filterHelp();
    helpDialog.showModal();
    helpQuery.focus();
  }
  $('calcHelp').onclick=$('viewHelp').onclick=openCalcHelp;
  function reviewHelp(query) {
    openCalcHelp();
    helpQuery.value=query;
    filterHelp();
  }
  $('recordHelp').onclick=()=>reviewHelp('Record entries');
  $('reviewHelp').onclick=()=>reviewHelp('Pending changes');
  $('helpDone').onclick=()=>helpDialog.close();
  let engineDigest;
  $('aboutCalc').onclick=async()=>{
    $('aboutBytes').textContent=int(workbookEngineBytes.byteLength)+' bytes';
    $('aboutEngine').textContent='Checking…';
    $('aboutDialog').showModal();
    try {
      engineDigest ??= crypto.subtle.digest('SHA-256',workbookEngineBytes)
        .then(buffer=>Array.from(new Uint8Array(buffer),v=>v.toString(16).padStart(2,'0')).join(''));
      $('aboutEngine').textContent=await engineDigest;
    } catch {
      engineDigest=null;
      $('aboutEngine').textContent='Unavailable in this browser';
    }
  };
  $('aboutClose').onclick=()=>$('aboutDialog').close();
  $('aboutDialog').onclose=()=>{if (helpDialog.open) $('aboutCalc').focus();};
  helpQuery.oninput=filterHelp;
  helpQuery.onkeydown=event=>{
    if (event.key==='Enter' || event.key==='ArrowDown') {
      event.preventDefault();
      $('helpTopics').querySelector('details:not([hidden]) summary')?.focus();
    }
  };

  async function openNavigator() {
    const version=documentVersion;
    await finishEdit();
    if (version!==documentVersion || editing) return;
    const dialog=$('navDialog'), list=$('navResults'), search=$('navSearch');
    const items=[];
    function add(category,label,source,r,c,r2=r,c2=c) {
      if (!visibleTab(info.sheets[source])) return;
      const target=r==null ? null : {source,r,c,height:r2-r+1,width:c2-c+1};
      const location=target ? ' · '+info.sheets[source].name+' · '+cellLabel(r,c)+
        (r!==r2 || c!==c2 ? ':'+cellLabel(r2,c2) : '') : '';
      items.push({category, label:label+location, source, target});
    }
    info.sheets.forEach((s,i)=>add('Sheets',s.name,i));
    for (const [name,...area] of info.namedRanges||[]) add('Names',name,...area);
    for (const [name,source,r,c,r2,c2] of info.localDatabases || [])
      add('Database ranges',name,source,r,c,r2,c2);
    let skippedDatabases=0;
    for (const database of display?.databaseRanges || []) {
      try {
        const {source,r,c,height,width}=currentListRange(database.address);
        add('Database ranges',database.name,source,r,c,r+height-1,c+width-1);
      } catch { skippedDatabases++; }
    }
    const pivots=workbookPivots();
    for (const [i,pivot] of pivots.entries()) {
      const view=reportViews[i];
      if (view) add('Pivot reports',pivot.title,view.source,view.r,view.c,view.bottom,view.right);
    }
    let skippedSources=0;
    for (const pivot of pivots) {
      try {
        const area=pivot.sourceOverride || pivot.createdSource || currentLocalRange(pivot.source);
        add('Pivot sources',pivot.title,area.source,area.r,area.c,area.r+area.height-1,area.c+area.width-1);
      } catch { skippedSources++; }
    }
    // Use the same coordinates as painting, including changes on other tabs.
    let skippedPictures=0;
    const picture=(index,r,c,title,description)=>{
      if (r==null || c==null || r<0 || c<0 || r>=MAX_ROW || c>=MAX_COL) {
        skippedPictures++;
        return;
      }
      const label=[title || 'Image',description].filter(Boolean).join(' — ').replace(/\s+/g,' ');
      add('Images',label,index,r,c);
    };
    for (const [index,tab] of (display?.sheets || []).entries()) {
      for (const image of tab.pictures || []) {
        const frame=image.placement;
        if (frame?.row===undefined || frame.column===undefined) {skippedPictures++;continue;}
        const [r,c]=drawingAnchor(frame,index);
        picture(index,r,c,image.title,image.description);
      }
    }
    for (const [owner,r,c,,,,title,description] of info.pictures || [])
      picture(owner,r,c,title,description);
    for(const [index,tab] of info.sheets.entries()) {
      if (!visibleTab(tab)) continue;
      const drawings=worksheetShapes(index);
      for(const [n,shape] of drawings.entries()) {
        const kind=['Rectangle','Ellipse','Line','Line'][shape.kind];
        const label=[kind,shape.title,shape.name!==shape.title?shape.name:'',tab.name,'Drawing '+(n+1)]
          .filter(Boolean).join(' · ').replace(/\s+/g,' ');
        items.push({category:'Drawings',label,source:index,drawingIndex:n});
      }
    }
    // Embedded objects may be charts or another document type. Resolve
    // only local chart XML and bound this optional work for large files.
    let missedCharts=false, objectsRead=0;
    for (const [owner,tab] of info.sheets.entries()) {
      if (!visibleTab(tab)) continue;
      // Chart destinations launch an editor. Keep it out of read-only
      // navigation, which only selects worksheets and cells.
      if (readOnlyFile) {if (chartObjects(owner).length) missedCharts=true;continue;}
      for (const [index,object] of chartObjects(owner).entries()) {
        if (objectsRead++>=40) { missedCharts=true; break; }
        try {
          const chart=await linkedChart(object);
          if (version!==documentVersion || editing || dialog.open) return;
          const name=chart.title || object.name || 'Chart';
          items.push({category:'Charts',label:name+' · '+tab.name+' · Chart '+(index+1),
            source:owner,chartPath:object.path});
        } catch { missedCharts=true; }
      }
      if (objectsRead>40) break;
    }
    const notes=await call('wb_navigation_notes');
    if (version!==documentVersion || editing || dialog.open) return;
    for (const [source,r,c,text] of notes.result<0 ? [] : JSON.parse(notes.text)) {
      add('Comments',text.replace(/\s+/g,' '),source,r,c);
    }
    let skipped=0;
    info.sheets.forEach((item,i)=>{
      if (!visibleTab(item)) return;
      try {
        savedPrintAreas(i).forEach(({r1,c1,r2,c2},j)=>add('Print ranges','Range '+(j+1),i,r1,c1,r2,c2));
      } catch { skipped++; }
    });
    function update() {
      const match=search.value.toLowerCase().trim();
      list.replaceChildren();
      let group, count=0;
      items.forEach(({category,label},i)=>{
        if (!(category+' '+label).toLowerCase().includes(match)) return;
        count++;
        if (count>500) return;
        if (group?.label!==category) {
          group=document.createElement('optgroup');
          group.label=category;
          list.append(group);
        }
        group.append(new Option(label,String(i)));
      });
      list.selectedIndex=count?0:-1;
      $('navGo').disabled=!count;
      $('navStatus').textContent=(!count?'No matches.':count>500?'First 500 of '+int(count)+'. Refine your search.':
        int(count)+(count===1?' destination.':' destinations.'))+(skipped?' Some print ranges could not be read.':'')+
        (notes.result?' Some comments are omitted.':'')+
        (missedCharts?' Some embedded objects are omitted.':'')+
        (skippedPictures?' Some images have no cell anchor.':'')+
        (skippedDatabases?' Some database ranges could not be located.':'')+
        (skippedSources?' Some pivot sources could not be located.':'');
    }
    search.value='';
    search.oninput=update;
    search.onkeydown=event=>{
      if (event.key==='ArrowDown' && list.options.length) { event.preventDefault(); list.focus(); }
    };
    list.ondblclick=()=>$('navGo').click();
    list.onkeydown=event=>{
      if (event.key==='Enter') { event.preventDefault(); event.stopPropagation(); $('navGo').click(); }
    };
    $('navCancel').onclick=()=>dialog.close();
    $('navForm').onsubmit=async event=>{
      event.preventDefault();
      if (version!==documentVersion || list.selectedIndex<0) return;
      const item=items[Number(list.value)];
      dialog.close();
      await activateSheet(item.source);
      if (version!==documentVersion || sheet!==item.source) return;
      if (item.drawingIndex!==undefined) {
        const drawing=worksheetShapes()[item.drawingIndex];
        if (!drawing) return say('This drawing is no longer available.',true);
        const [x,y]=drawing.geometry;
        await jumpToName({source:sheet,r:rowAtOffset(y),c:columnAtOffset(x),width:1,height:1});
        say('Navigated to '+item.label+'.');
        return;
      }
      if (item.chartPath) {
        const index=chartObjects(sheet).findIndex(object=>object.path===item.chartPath);
        if (index<0) return say('This chart is no longer available.',true);
        await openSheetChart(index);
        return;
      }
      if (item.target) await jumpToName(item.target);
      say('Navigated to '+item.label+'.');
    };
    update();
    dialog.showModal();
    search.focus();
  }
  $('openNavigator').onclick=()=>{
    $('tabsDialog').close();
    openNavigator();
  };
  $('navDialog').addEventListener('close',()=>{
    // A queued close event can arrive after typing has begun in the name box.
    if (!editing && document.activeElement===document.body) scroller.focus();
  });

  function selectRangeName() {
    const value = rangeChoice.value;
    const range = info.namedRangeIndex.get(value.toUpperCase());
    const area = box();
    $('rangeLabel').value = value;
    $('rangeLabel').disabled = !!range;
    $('rangeSheet').value = range?.source ?? sheet;
    const r = range?.r ?? area.r1, c = range?.c ?? area.c1;
    const end = range ? [range.r+range.height-1,range.c+range.width-1] : [area.r2,area.c2];
    const first = colName(c)+(r+1), last = colName(end[1])+(end[0]+1);
    $('rangeCells').value = first === last ? first : first+':'+last;
    $('rangeSave').textContent = range ? 'Update' : 'Define';
    $('rangeRemove').disabled = $('rangeJump').disabled = !range;
    $('rangeRemove').textContent = 'Delete';
    $('rangeProblem').textContent = '';
  }
  async function openNames() {
    await finishEdit();
    rangeChoice.replaceChildren(new Option('New name…',''));
    for (const [name] of info.namedRanges || []) rangeChoice.add(new Option(name,name));
    $('rangeSheet').replaceChildren(...info.sheets.map((item,i) => new Option(item.name,String(i))));
    selectRangeName();
    rangeDialog.showModal();
    $('rangeLabel').focus();
  }
  const headingDialog = $('headingDialog');
  let headingTicket = 0;
  $('fromHeadings').onclick = () => {
    const { r1,c1,r2,c2 } = box();
    const owner = sheet, version = documentVersion;
    const edge = $('headingEdge'), apply = $('headingApply'), status = $('headingStatus');
    const request = commit => call('wb_heading_names',owner,r1,c1,r2,c2,Number(edge.value),Number(commit));
    const current = () => headingDialog.open && sheet === owner && version === documentVersion;
    async function preview() {
      const ticket = ++headingTicket;
      apply.disabled = true;
      status.textContent = 'Checking the selection…';
      $('headingRows').replaceChildren();
      const reply = await request(false);
      if (!current() || ticket !== headingTicket) return;
      status.toggleAttribute('data-error', reply.result < 0);
      if (reply.result < 0) { status.textContent = reply.text; return; }
      const names = JSON.parse(reply.text);
      const rows = document.createDocumentFragment();
      for (const [name,r,c,lastRow,lastCol] of names) {
        const row = document.createElement('tr');
        const first = cellLabel(r,c), end = cellLabel(lastRow,lastCol);
        for (const text of [name, first === end ? first : first + ':' + end]) {
          const cell = document.createElement('td');
          cell.textContent = text;
          row.append(cell);
        }
        rows.append(row);
      }
      $('headingRows').replaceChildren(rows);
      status.textContent = names.length === 1 ? '1 name ready' : int(names.length) + ' names ready';
      apply.disabled = false;
    }
    rangeDialog.close();
    $('headingSource').textContent = traceAddress([owner,r1,c1,r2,c2]);
    edge.value = r1 === r2 ? '2' : '0';
    edge.onchange = preview;
    $('headingForm').onsubmit = async event => {
      event.preventDefault();
      if (!current() || apply.disabled) return;
      apply.disabled = edge.disabled = true;
      try {
        const reply = await request(true);
        if (!current()) return;
        if (reply.result < 0) {
          status.dataset.error = '';
          status.textContent = reply.text;
          return;
        }
        const count = $('headingRows').childElementCount;
        headingDialog.close();
        await refresh();
        say('Created ' + int(count) + (count === 1 ? ' name.' : ' names.') + ' Recalculated ' + int(reply.result) + ' formulas.');
        scroller.focus();
      } finally { edge.disabled = false; }
    };
    headingDialog.showModal();
    edge.focus();
    preview();
  };
  $('headingClose').onclick = () => headingDialog.close();
  headingDialog.onclose = () => {
    if (headingDialog.open) return;
    headingTicket++;
    // A new control may already have received the next keystroke.
    if (document.activeElement === document.body) scroller.focus();
  };
  const nameListDialog = $('nameListDialog');
  $('pasteNameList').onclick = () => {
    const owner = sheet, { r, c } = sel, version = documentVersion;
    const count = info.namedRanges?.length ?? 0;
    const apply = $('nameListApply'), issue = $('nameListIssue');
    rangeDialog.close();
    issue.textContent = !count ? 'Define a workbook name first.' :
      count > 10000 || c + 2 > MAX_COL || r + count > MAX_ROW ? 'Choose room for two columns and up to 10,000 names.' : '';
    apply.disabled = !!issue.textContent;
    $('nameListDestination').textContent = issue.textContent ? '' :
      int(count) + (count === 1 ? ' name in ' : ' names in ') + traceAddress([owner,r,c,r+count-1,c+1]);
    $('nameListForm').onsubmit = async event => {
      event.preventDefault();
      if (apply.disabled || version !== documentVersion || owner !== sheet) return;
      apply.disabled = true;
      const reply = await call('wb_paste_name_list',owner,r,c);
      if (reply.result < 0) { issue.textContent = reply.text; return; }
      nameListDialog.close();
      await refresh();
      say('Pasted name list. Recalculated ' + int(reply.result) + ' formulas.');
      scroller.focus();
    };
    nameListDialog.showModal();
    (apply.disabled ? $('nameListCancel') : apply).focus();
  };
  $('nameListCancel').onclick = () => nameListDialog.close();
  function insertWorkbookName() {
    if (cellLocked()) return say('This cell is protected. Choose an unlocked input.', true);
    const dialog = $('insertNameDialog'), search = $('insertNameSearch'), list = $('insertNameList');
    const fromEditor = editing, input = editor.hidden ? fbar : editor;
    if (fromEditor && input.readOnly) return;
    const text = fromEditor ? input.value : '';
    const left = fromEditor ? input.selectionStart : 0, right = fromEditor ? input.selectionEnd : 0;
    const nested = text.startsWith('=') && left > 0;
    const owner = sheet, version = documentVersion, source = sel.r, column = sel.c;
    const names = (info.namedRanges || []).filter(([name]) => /^[\p{L}_][\p{L}\p{N}_]*$/u.test(name)).sort((a,b) => a[0].localeCompare(b[0]));
    const preview = () => {
      const range = info.namedRangeIndex.get(list.value.toUpperCase());
      $('insertNameApply').disabled = !range;
      $('insertNamePreview').textContent = range
        ? traceAddress([range.source,range.r,range.c,range.r+range.height-1,range.c+range.width-1])
        : names.length ? 'No matching names.' : 'Define a range name first.';
    };
    const filter = () => {
      const query = search.value.toUpperCase();
      const matches = names.filter(([name]) => name.toUpperCase().includes(query));
      // Prefer the exact name, then a prefix, before an interior match.
      const rank = ([name]) => name.toUpperCase() === query ? 0 : name.toUpperCase().startsWith(query) ? 1 : 2;
      if (query) matches.sort((a,b) => rank(a) - rank(b));
      const options = document.createDocumentFragment();
      for (const [name] of matches) options.append(new Option(name,name));
      list.replaceChildren(options);
      list.selectedIndex = list.options.length ? 0 : -1;
      preview();
    };
    search.value = '';
    search.oninput = filter;
    search.onkeydown = e => {
      if (e.key === 'ArrowDown' && list.options.length) { e.preventDefault(); list.focus(); }
    };
    list.onchange = preview;
    list.ondblclick = () => { if (list.value) $('insertNameForm').requestSubmit(); };
    $('insertNameCancel').onclick = () => dialog.close('cancel');
    $('insertNameForm').onsubmit = event => {
      event.preventDefault();
      if (list.value) dialog.close('insert');
    };
    dialog.returnValue = 'cancel';
    dialog.onclose = () => {
      if (owner !== sheet || version !== documentVersion || sel.r !== source || sel.c !== column) return;
      if (dialog.returnValue !== 'insert' || !list.value) {
        if (fromEditor) {input.focus(); input.setSelectionRange(left,right);}
        else scroller.focus();
        return;
      }
      const prefix = nested ? text.slice(0,left) : '=';
      const suffix = nested ? text.slice(right) : '';
      const first = prefix + list.value;
      draftFormula(first + suffix, first.length);
    };
    filter();
    dialog.showModal();
    search.focus();
  }
  $('rangeNames').onclick = () => editing ? insertWorkbookName() : openNames();
  $('insertName').onclick = () => {
    rangeDialog.close();
    insertWorkbookName();
  };
  rangeChoice.onchange = selectRangeName;
  $('rangeClose').onclick = () => rangeDialog.close();
  rangeDialog.onclose = () => {
    if (!editing && document.activeElement === document.body) scroller.focus();
  };
  $('rangeJump').onclick = () => {
    const area = info.namedRangeIndex.get(rangeChoice.value.toUpperCase());
    rangeDialog.close();
    if (area) jumpToName(area);
  };
  async function saveRangeName(remove) {
    const name = $('rangeLabel').value.trim();
    try {
      if (!rangeChoice.value && info.namedRangeIndex.has(name.toUpperCase())) throw new Error('Choose the existing name to change it.');
      const value = remove ? 'A1' : $('rangeCells').value.trim();
      if (!/^\$?[a-z]+\$?\d+(?::\$?[a-z]+\$?\d+)?$/i.test(value)) throw new Error('Use a range such as B2:B12.');
      const {source,r,c,width,height} = localRange(value, Number($('rangeSheet').value));
      const reply = await send('wb_range_name',enc.encode(name),source,r,c,r+height-1,c+width-1,Number(remove));
      if (reply.result < 0) throw new Error(reply.text);
      rangeDialog.close();
      await refresh();
      say((remove ? 'Deleted ' : 'Defined ') + name + '. Recalculated ' + int(reply.result) + ' formulas.');
    } catch (error) { $('rangeProblem').textContent = error.message; }
  }
  $('rangeForm').onsubmit = e => { e.preventDefault(); saveRangeName(false); };
  $('rangeRemove').onclick = () => {
    if ($('rangeRemove').textContent === 'Confirm delete') return saveRangeName(true);
    $('rangeRemove').textContent = 'Confirm delete';
    $('rangeProblem').textContent = 'Formulas and validation lists using this name may stop working. You can undo the deletion.';
  };

  function placeEditor() {
    if (!editing || editor.hidden) return;
    const x = colX(editCell.c), y = rowY(editCell.r);
    const merge = mergeAt(editCell.r, editCell.c);
    const cw = columnEdges[editCell.c + (merge?.across || 1)] - columnEdges[editCell.c];
    const visible = (editCell.c < freezeCols || editCell.c >= firstCol())
      && (editCell.r < freezeRows || editCell.r >= firstRow())
      && rowHeight(editCell.r) > 0 && x < scroller.clientWidth && y < scroller.clientHeight;
    editor.style.visibility = visible ? 'visible' : 'hidden';
    editor.style.left = x + 'px';
    editor.style.top = y + 'px';
    editor.style.height = Math.max(20, rowOffset(editCell.r + (merge?.down || 1)) - rowOffset(editCell.r) + 1) + 'px';
    editor.style.width = Math.max(cw + 1, Math.min(scroller.clientWidth - x, 12 + editor.value.length * 8)) + 'px';
  }

  let autoInput=true, columnLabels=null, completionRequest=0;
  async function completeLabel() {
    const serial=++completionRequest, request=editRequest;
    const prefix=editor.value, size=prefix.length;
    if (!autoInput || !editing || editor.hidden || editor.readOnly || markedSheets.size!==1 ||
        editor.selectionStart!==size || editor.selectionEnd!==size || !/^\p{L}/u.test(prefix) ||
        sel.r!==sel.r2 || sel.c!==sel.c2 || info.sheets[sheet].protected ||
        sel.c>=info.sheets[sheet].cols || cellDetails(sel.r,sel.c).validation || mergeAt(sel.r,sel.c)) return;
    // One bounded lookup per edit. The worker rejects occupied cells. A
    // late reply must never overwrite a new edit, caret move or deletion.
    columnLabels ??= call('wb_column_choices',sheet,sel.r,sel.c).then(reply=>
      reply.result<0 ? [] : JSON.parse(reply.text));
    const labels=await columnLabels;
    if (serial!==completionRequest || request!==editRequest || !editing || document.activeElement!==editor ||
        editor.value!==prefix || editor.selectionStart!==size || editor.selectionEnd!==size) return;
    const folded=prefix.toLowerCase();
    const match=labels.find(label=>label.slice(0,size).toLowerCase()===folded);
    if (!match || match.length<=size) return;
    // An uppercase word supplies the remaining letters without rewriting
    // the typed prefix. Labels containing digits keep their stored spelling.
    const upperWords=/^\p{Lu}+(?: \p{Lu}+)*$/u.test(match);
    editor.value=fbar.value=upperWords ? prefix+match.slice(size) : match;
    editor.setSelectionRange(size,match.length);
    placeEditor();
  }

  function startEdit(text, inBar) {
    if (readOnlyFile) {
      if (!inBar) say(readOnlyNotice,true);
      return;
    }
    if (editing) return;
    if (cellLocked()) {
      say('This cell is protected. Choose an unlocked input.', true);
      return;
    }
    columnLabels=null;
    editTouched = text !== null;
    const request = ++editRequest;
    editInitial = inputReady ? fbar.value : null;
    if (editInitial === null && text === null) {
      // An F2 edit can start while the worker is still loading the original.
      // Do not offer an empty editable field that can change under a selection.
      if (!inBar) {
        editor.readOnly = true;
        editor.setAttribute('aria-busy', 'true');
      }
      call('wb_input', sheet, sel.r, sel.c).then(({ text: original }) => {
        if (!editing || request !== editRequest) return;
        editInitial = original;
        editor.readOnly = false;
        editor.removeAttribute('aria-busy');
        if (!editTouched && fbar.value === '' && (inBar || editor.value === '')) {
          fbar.value = original;
          if (!inBar) {
            editor.value = original;
            editor.setSelectionRange(original.length, original.length);
            placeEditor();
          }
        }
      });
    }
    editing = true;
    $('followLink').hidden=true;
    updateLeaveWarning();
    fillGrip.hidden = true;
    updateEntryTools();
    editCell = { r: sel.r, c: sel.c };
    const value = text ?? editInitial ?? '';
    fbar.value = value;
    if (!inBar) {
      editor.value = value;
      editor.hidden = false;
      placeEditor();
      editor.focus();
      editor.setSelectionRange(value.length, value.length);
      if (text?.length===1) completeLabel();
    }
  }

  function endEdit() {
    columnLabels=null;
    completionRequest++;
    referencePick = null;
    // Keep the draft protected until its queued edit has reached the engine.
    if (editTouched) {
      finishingEdits++;
      engineQueue.then(()=>{finishingEdits--;updateLeaveWarning();});
    }
    editing = false;
    updateLeaveWarning();
    editor.readOnly = false;
    editor.removeAttribute('aria-busy');
    // Hiding a focused input first moves focus to the document, where
    // a screen reader can consume subsequent arrows as browse commands.
    if (document.activeElement === editor || document.activeElement === fbar) scroller.focus();
    editor.hidden = true;
    showActive();
    requestDraw();
  }

  let validationDecision = null;
  function validityFailureMessage(validation, failure) {
    if (validation?.message) return validation.message;
    if (failure === 'Enter a number within the allowed bounds.') {
      if (validation?.rule.includes('cell-content-is-date()')) return 'Enter a date within the allowed bounds.';
      if (validation?.rule.includes('cell-content-is-time()')) return 'Enter a time within the allowed bounds.';
    }
    return failure;
  }

  function askValidation(validation, message) {
    const dialog = $('validationAdvice');
    const warning = validation.advice === 'warning';
    $('validationAdviceTitle').textContent = validation.title || (warning ? 'Validation warning' : 'Validation information');
    $('validationAdviceMessage').textContent = message;
    dialog.returnValue = 'reject';
    return new Promise(resolve => {
      dialog.onclose = () => resolve(dialog.returnValue === 'accept');
      dialog.showModal();
      $(warning ? 'validationReject' : 'validationAccept').focus();
    });
  }

  async function checkGroupEntry(text,r,c,move) {
    const version=documentVersion, owner=sheet, entry=editCell;
    const ids=()=>Array.from(markedSheets).sort((a,b)=>a-b).join(',');
    const group=ids(), payload=group+'\n'+text;
    const current=()=>editing && entry===editCell && version===documentVersion &&
      owner===sheet && group===ids() && (editor.hidden?fbar.value:editor.value)===text;
    const preview=await send('wb_group_decision',enc.encode('\n'+payload),r,c);
    if (!current()) return;
    if (preview.result<0) {
      say(preview.text,true);
      endEdit();
      return;
    }
    for (const [warning,title,message] of JSON.parse(preview.text)) {
      const yes=await askValidation({title,advice:warning?'warning':'information'},message);
      if (!current()) return;
      if (!yes) {
        say('Group entry cancelled. No sheets changed.');
        endEdit();
        return;
      }
    }
    applyEdit(text,r,c,move,null,true,preview.text);
  }

  async function recordCheckedEntry(text,r,c,move,stamp) {
    const version=documentVersion, owner=sheet, entry=editCell, author=entryRecorder;
    const current=()=>editing && entry===editCell && version===documentVersion &&
      owner===sheet && author===entryRecorder && markedSheets.size<=1 &&
      (editor.hidden ? fbar.value : editor.value)===text;
    const submit=accepted=>send('wb_record_checked',
      enc.encode([accepted,author,stamp,text].join('\0')),owner,r,c);
    if (text.startsWith('=')) {
      say('Stop recording before entering a formula in a validated cell.',true);
      endEdit();
      return;
    }
    const preview=await submit('');
    if (!current()) return;
    if (preview.result<0) {
      say(preview.text,true);
      endEdit();
      return;
    }
    for (const [warning,title,message] of JSON.parse(preview.text)) {
      const yes=await askValidation({title,advice:warning?'warning':'information'},message);
      if (!current()) return;
      if (!yes) {
        say('Entry cancelled. No change was recorded.');
        endEdit();
        return;
      }
    }
    const reply=await submit(preview.text);
    if (version!==documentVersion || owner!==sheet) return;
    if (reply.result<0) {
      say(reply.text,true);
      endEdit();
      return;
    }
    applyEdit(text,r,c,move,null,false);
    say('Recorded '+colName(c)+(r+1)+'. Recalculated '+int(reply.result)+' formulas.');
  }

  // Commits the editor after resolving any validation alert.
  function finishEdit(move) {
    if (validationDecision) return validationDecision;
    if (!editing) return;
    const text = editor.hidden ? fbar.value : editor.value;
    const { r, c } = editCell;
    const changed = text !== editInitial && !(editInitial === null && text === '');
    const validate = changed || editTouched;
    if (changed && entryRecorder!==null) {
      if (markedSheets.size>1) {
        say('Recording supports one sheet at a time. Press Escape, then stop recording to edit here.',true);
        return;
      }
      const now=new Date();
      const stamp=new Date(now.getTime()-now.getTimezoneOffset()*60000).toISOString().slice(0,19);
      if (cellDetails(r,c).validation) {
        validationDecision=recordCheckedEntry(text,r,c,move,stamp).finally(()=>{validationDecision=null;});
        return validationDecision;
      }
      const version=documentVersion;
      const payload=enc.encode([entryRecorder,stamp,text].join('\0'));
      validationDecision=send('wb_record_value',payload,sheet,r,c).then(reply=>{
        if (version!==documentVersion) return;
        if (reply.result<0) {
          say(reply.text+' Press Escape to cancel the draft.',true);
          return;
        }
        applyEdit(text,r,c,move,null,false);
        say('Recorded '+colName(c)+(r+1)+'. Recalculated '+int(reply.result)+' formulas.');
      }).finally(()=>{validationDecision=null;});
      return validationDecision;
    }
    if (validate && markedSheets.size>1) {
      validationDecision=checkGroupEntry(text,r,c,move).finally(()=>{validationDecision=null;});
      return validationDecision;
    }
    const validation = validate ? cellDetails(r, c).validation : null;
    let error = validate ? validationError(validation, text, true) : '';
    const needsCheck = !error && (validation?.advice || (!changed && validation?.stop));
    const checkBounds = needsCheck ? validityWorkbookBounds(validation) : null;
    const list = validityRange(validation, r, c, true);
    const checkList = needsCheck ? list : null;
    if (!error && (validation?.stop || validation?.advice) && !list &&
        isRelativeList(validityRangeAddress(validation.rule)) && (text || !validation.allowEmpty)) {
      error = validityFailureMessage(validation, 'The allowed range falls outside the sheet.');
    }
    const checkLiteral = !error && (validation?.stop || validation?.advice) &&
      validation.entries?.length && !text.startsWith('=');
    const checkCustom = !error && (validation?.stop || validation?.advice) && customValidation(validation);
    if ((error && validation.advice) || checkBounds || checkList || checkLiteral || checkCustom) {
      const target = sheet, version = documentVersion;
      const current = () => version === documentVersion && target === sheet;
      let check;
      if (checkCustom) {
        check = checkPredicate(validation,r,c,text);
      } else if (checkLiteral) {
        check = send('wb_check_literal_input', enc.encode([text, ...validation.entries].join('\0')),
          target, r, c, Number(validation.allowEmpty));
      } else if (checkList) {
        check = send('wb_check_range_input', enc.encode(text), target, r, c, checkList.source,
          checkList.r, checkList.c, checkList.r + checkList.height - 1, checkList.c + checkList.width - 1,
          Number(validation.allowEmpty));
      } else if (checkBounds) {
        check = send('wb_check_numeric_comparison',
          enc.encode([...checkBounds.values, text].join('\n')), target, r, c,
          Number(validation.rule.includes('cell-content-is-whole-number()')), Number(validation.allowEmpty),
          numericComparisons.indexOf(checkBounds.comparison));
      }
      const decision = error ? askValidation(validation, error) : check.then(({ result, text: failure }) => {
        if (!current()) return false;
        if (result >= 0) return true;
        if (failure === 'The validation formula must return TRUE.' || failure === 'Enter a number within the allowed bounds.' || failure === 'Enter a value from the allowed range.' ||
          failure === 'Enter a value from the allowed list.') {
          const message = validityFailureMessage(validation, failure);
          if (validation.advice) return askValidation(validation, message);
          say(message, true);
          return false;
        }
        say(failure, true);
        return false;
      });
      validationDecision = decision.then(accepted => {
        if (!current()) return;
        if (accepted) applyEdit(text, r, c, move, validation, changed);
        else endEdit();
      }).finally(() => { validationDecision = null; });
      return validationDecision;
    }
    if (error) {
      say(error, true);
      endEdit();
      return;
    }
    applyEdit(text, r, c, move, validation, changed);
  }

  function applyEdit(text, r, c, move, validation, changed, accepted='') {
    if (changed) {
      const t0 = performance.now();
      const source = validityRange(validation, r, c);
      const bounds = validation?.stop ? validityWorkbookBounds(validation) : null;
      let edit;
      const group=Array.from(markedSheets).sort((a,b)=>a-b);
      if (group.length>1) {
        const payload=group.join(',')+'\n'+text;
        edit=accepted && accepted!=='[]'
          ? send('wb_group_decision',enc.encode(accepted+'\n'+payload),r,c)
          : send('wb_set_group',enc.encode(payload),r,c);
      } else if (source) {
        edit = send('wb_set_in_range_list', enc.encode(text), sheet, r, c, source.source,
          source.r, source.c, source.r + source.height - 1, source.c + source.width - 1, Number(validation.allowEmpty));
      } else if (bounds) {
        edit = send('wb_set_in_numeric_comparison', enc.encode([...bounds.values, text].join('\n')), sheet, r, c,
          Number(validation.rule.includes('cell-content-is-whole-number()')), Number(validation.allowEmpty),
          numericComparisons.indexOf(bounds.comparison));
      } else {
        edit = send('wb_set', enc.encode(text), sheet, r, c);
      }
      edit.then(({ result, text: error }) => {
        if (result < 0) {
          const refused = error === 'Enter a value from the allowed range.' || error === 'Enter a number within the allowed bounds.';
          say(refused ? validityFailureMessage(validation, error) : error, true);
        }
        else if (group.length>1) say('Updated '+group.length+' sheets. Recalculated '+int(result)+' formulas.');
        else say(result ? `Recalculated ${int(result)} formulas in ${ms(performance.now() - t0)}.` : 'Ready.');
      });
    }
    endEdit();
    refresh();
    if (move) {
      const merge = mergeAt(r, c);
      if (move[1] && tabInput(r,c,Math.sign(move[1]))) return;
      const column = c + (move[1] > 0 ? merge?.across || 1 : move[1]);
      select(r + (move[0] > 0 ? merge?.down || 1 : move[0]),
        move[1] ? visibleColumn(column, Math.sign(move[1])) : column, false, true);
    }
  }

  function cancelEdit() {
    if (editing) endEdit();
  }

  // Work on the draft, even while its parentheses are incomplete. Skip
  // string literals, quoted sheet names and names such as LOG10(...).
  function cycleReference(input) {
    if (input.readOnly || !input.value.startsWith('=')) return;
    const source = input.value, start = input.selectionStart, end = input.selectionEnd;
    const tokens = /"(?:[^"]|"")*(?:"|$)|'(?:[^']|'')*(?:'|$)|(\$?)([a-z]{1,3})(\$?)([1-9]\d{0,6})/gi;
    let first = -1, last = -1, result = '', copied = 0;
    for (const hit of source.matchAll(tokens)) {
      if (!hit[2]) continue;
      const left = hit.index, right = left + hit[0].length;
      if (start === end ? (start < left || start > right) : (end <= left || start >= right)) continue;
      if (/[\p{L}\p{N}_$]/u.test(source[left - 1]) || /^[\p{L}\p{N}_$.!]/u.test(source.slice(right)) ||
          /^\s*\(/.test(source.slice(right))) continue;
      const col = Array.from(hit[2].toUpperCase()).reduce((v,ch) => v*26 + ch.charCodeAt(0)-64, 0);
      if (col > MAX_COL || Number(hit[4]) > MAX_ROW) continue;
      const mode = (hit[1] ? 2 : 0) + (hit[3] ? 1 : 0);
      const next = [3,2,0,1][mode];
      if (first < 0) first = left;
      result += source.slice(copied,left) + (next & 2 ? '$' : '') + hit[2] + (next & 1 ? '$' : '') + hit[4];
      copied = right;
      last = result.length;
    }
    if (first < 0) { say('Place the cursor in a reference or select a range in the formula.', true); return; }
    input.value = result + source.slice(copied);
    input.dispatchEvent(new Event('input', { bubbles:true }));
    input.setSelectionRange(first,last);
  }

  function editKey(e) {
    if (e.key === 'F3' && (e.ctrlKey || e.metaKey) && !e.altKey && !e.shiftKey) {
      e.preventDefault();
      e.stopPropagation();
      insertWorkbookName();
      return;
    }
    if (e.key === 'F4' && !e.altKey && !e.ctrlKey && !e.metaKey) {
      e.preventDefault();
      e.stopPropagation();
      cycleReference(e.currentTarget);
      return;
    }
    if (e.key !== 'Enter' && e.key !== 'Tab' && e.key !== 'Escape') return;
    // The grid's own key handler must not see the key that ended the edit.
    e.preventDefault();
    e.stopPropagation();
    if (e.key === 'Enter' && (e.ctrlKey || e.metaKey) && e.shiftKey) {
      const formula = editor.hidden ? fbar.value : editor.value;
      const { r, c } = editCell;
      const target = sheet;
      endEdit();
      const block=arrayAt(r,c), selection=box();
      const whole=block?.live && r===block.top && c===block.left &&
        selection.r1===block.top && selection.c1===block.left &&
        selection.r2===block.bottom && selection.c2===block.right;
      if (whole) {
        run('Updated array formula',()=>send('wb_replace_matrix',enc.encode(formula),
          target,r,c,block.bottom,block.right)).then(result=>{
          if (result>=0 && target===sheet && r===sel.r && c===sel.c) selectMatrix();
        });
      } else {
        run('Filled matrix results', () => send('wb_fill_matrix', enc.encode(formula), target, r, c));
      }
    } else if (e.key === 'Enter') finishEdit([e.shiftKey ? -1 : 1, 0]);
    else if (e.key === 'Tab') finishEdit([0, e.shiftKey ? -1 : 1]);
    else cancelEdit();
  }
  editor.addEventListener('keydown', editKey);
  fbar.addEventListener('keydown', editKey);
  editor.addEventListener('input', event => {
    editTouched = true;
    updateLeaveWarning();
    completionRequest++;
    fbar.value = editor.value;
    placeEditor();
    if (!event.isComposing && event.inputType==='insertText' && event.data?.length===1) completeLabel();
  });
  fbar.addEventListener('focus', () => startEdit(null, true));
  fbar.addEventListener('input', () => { editTouched = true; updateLeaveWarning(); if (!editor.hidden) editor.value = fbar.value; });

  // The input line and in-cell editor share the same edit. Quick commands
  // prepare a draft. Enter and the check mark go through normal validation.
  function updateEntryTools() {
    const locked = !info || cellLocked();
    fbar.readOnly = locked;
    $('autoSum').disabled = locked || editing;
    $('startFormula').disabled = locked || editing;
    $('symbolPicker').disabled = locked;
    $('functionPicker').disabled = locked;
    $('acceptEntry').disabled = !editing;
    $('cancelEntry').disabled = !editing;
  }
  function draftFormula(text, start = text.length, end = start) {
    if (!editing) startEdit(text, true);
    editor.hidden = true;
    fbar.value = text;
    editTouched = true;
    updateLeaveWarning();
    $('fbar').hidden=false;
    fbar.focus();
    fbar.setSelectionRange(start, end);
  }
  $('startFormula').onclick = () => draftFormula('=');
  $('cancelEntry').onclick = () => { cancelEdit(); scroller.focus(); };
  $('acceptEntry').onclick = async () => { await finishEdit(); if (!editing) scroller.focus(); };
  $('autoSum').onclick = async () => {
    const { r1, c1, r2, c2 } = box(), request = activeRequest, version = documentVersion;
    const reply = await call('wb_sum_proposal', sheet, r1, c1, r2, c2);
    if (request !== activeRequest || version !== documentVersion || editing) return;
    if (reply.result < 0) return say(reply.text, true);
    const [r, c, formula] = reply.text.split('\t');
    if (mergeAt(+r, +c)) return say('Choose an unmerged cell for the total.', true);
    select(+r, +c, false, true);
    const start = formula.startsWith('=SUBTOTAL') ? formula.indexOf(';') + 1 : formula.indexOf('(') + 1;
    draftFormula(formula, start, formula.length - 1);
    say('Check the total range. Enter accepts it and Escape cancels.');
  };

  $('symbolPicker').onclick=async()=>{
    if (!info || cellLocked()) return;
    const request=activeRequest, version=documentVersion, input=editor.hidden?fbar:editor;
    const wasEditing=editing;
    const text=editing ? input.value : (await call('wb_input',sheet,sel.r,sel.c)).text;
    const current=()=>version===documentVersion && request===activeRequest && editing===wasEditing;
    if (!current()) return;
    const left=editing?input.selectionStart:text.length, right=editing?input.selectionEnd:left;
    const dialog=$('symbolDialog'), choice=$('symbolChoice'), code=$('symbolCode'), apply=$('symbolApply');
    let character='';
    function preview() {
      const hex=code.value.trim().replace(/^U\+/i,'');
      const n=/^[0-9A-Fa-f]{1,6}$/.test(hex) ? parseInt(hex,16) : -1;
      const valid=n>=32 && n<=0x10ffff && !(n>=0x7f && n<0xa0) &&
        !(n>=0xd800 && n<=0xdfff) && !(n>=0xfdd0 && n<=0xfdef) && (n&65535)<65534;
      character=valid ? String.fromCodePoint(n) : '';
      const label=valid ? n.toString(16).toUpperCase().padStart(4,'0') : '';
      const index=Array.from(choice.options).findIndex(o=>o.value===label);
      choice.selectedIndex=index<0?choice.options.length-1:index;
      $('symbolPreview').textContent=valid ? 'U+'+label+' · '+(index<0?'':choice.options[index].text+' ')+character : '';
      $('symbolIssue').textContent=!valid ? 'Enter a valid Unicode code point such as 03C0.'
        : text.length-right+left+character.length>32767 ? 'This entry would be too long.' : '';
      apply.disabled=!!$('symbolIssue').textContent;
    }
    choice.onchange=()=>{
      code.value=choice.value;
      preview();
      if (!choice.value) code.focus();
    };
    code.oninput=preview;
    $('symbolCancel').onclick=()=>dialog.close();
    $('symbolForm').onsubmit=event=>{
      event.preventDefault();
      if (!apply.disabled && current()) dialog.close('insert');
    };
    dialog.returnValue='cancel';
    dialog.onclose=()=>{
      if (!current()) return;
      if (dialog.returnValue!=='insert' || !character) {
        if (wasEditing) { input.focus(); input.setSelectionRange(left,right); }
        else scroller.focus();
        return;
      }
      draftFormula(text.slice(0,left)+character+text.slice(right),left+character.length);
    };
    code.value='00A0';
    preview();
    dialog.showModal();
    choice.focus();
  };

  const picker = $('functionDialog'), functionList = $('functionList'), functionSearch = $('functionSearch');
  $('functionPicker').onclick = async () => {
    const selection = box(), request = activeRequest, version = documentVersion;
    const input = editor.hidden ? fbar : editor;
    const existing = editing ? input.value : '';
    const start = input.selectionStart, end = input.selectionEnd;
    const names = (await call('wb_function_names')).text.split('\n').filter(Boolean);
    if (request !== activeRequest || version !== documentVersion) return;
    const { r1, c1, r2, c2 } = selection;
    const multi = (r1 !== r2 || c1 !== c2) && !editing;
    let proposal;
    if (multi) {
      const reply = await call('wb_sum_proposal', sheet, r1, c1, r2, c2);
      if (request !== activeRequest || version !== documentVersion) return;
      if (reply.result < 0) return say(reply.text, true);
      const [r, c, formula] = reply.text.split('\t');
      if (mergeAt(+r, +c)) return say('Choose an unmerged destination.', true);
      proposal = { row: +r, col: +c, range: formula.match(/[A-Z]+\d+:[A-Z]+\d+/)[0] };
    }
    functionSearch.value = '';
    const renderNames = () => {
      const pattern = functionSearch.value.trim().toUpperCase();
      const matched = names.filter(n => n.includes(pattern));
      functionList.replaceChildren(...matched.map(n => new Option(n, n)));
      functionList.selectedIndex = matched.length ? 0 : -1;
      $('insertFunction').disabled = !matched.length;
      $('functionCount').textContent = matched.length + ' of ' + names.length;
    };
    functionSearch.oninput = renderNames;
    functionSearch.onkeydown = event => {
      if (event.key === 'ArrowDown' && functionList.options.length) {
        event.preventDefault();
        functionList.focus();
      }
    };
    $('functionHint').textContent = proposal ? 'Use ' + proposal.range + ' as the first argument.'
      : 'Insert a function into the formula bar. Separate arguments with a semicolon.';
    picker.returnValue = 'cancel';
    picker.onclose = () => {
      if (version !== documentVersion || request !== activeRequest) return;
      const name = functionList.value;
      if (picker.returnValue !== 'insert' || !name) {
        if (editing) input.focus();
        else scroller.focus();
        return;
      }
      if (proposal) select(proposal.row, proposal.col, false, true);
      const nested = existing.startsWith('=') && start > 0;
      const prefix = nested ? existing.slice(0, start) : '=';
      const suffix = nested ? existing.slice(end) : '';
      const args = /^(?:NOW|TODAY|TRUE|FALSE|PI|RAND|NA)$/.test(name) ? ''
        : proposal?.range || (nested ? existing.slice(start, end) : '');
      const head = prefix + name + '(';
      draftFormula(head + args + ')' + suffix, head.length, head.length + args.length);
    };
    renderNames();
    picker.showModal();
    functionSearch.focus();
  };
  functionList.ondblclick = () => { if (functionList.value) picker.close('insert'); };

  $('cancelFunction').onclick = () => picker.close('cancel');

  const fillGrip = $('fillGrip');
  let handleDrag;
  function placeFillGrip() {
    const b = box();
    const x = colX(b.c2) + W(b.c2), y = rowY(b.r2) + rowHeight(b.r2);
    fillGrip.hidden = !!(editing || dragging || !info || info.sheets[sheet].protected ||
      mergeAt(b.r2,b.c2) || !W(b.c2) || !rowHeight(b.r2) ||
      x <= (b.c2 < freezeCols ? headW : pinX()) || y <= (b.r2 < freezeRows ? headH : pinY()) ||
      x >= scroller.clientWidth || y >= scroller.clientHeight);
    if (!fillGrip.hidden) {
      fillGrip.style.left = x + 'px';
      fillGrip.style.top = y + 'px';
    }
  }
  function cancelHandle() {
    if (!handleDrag) return;
    handleDrag = null;
    say('Ready.');
    fillGrip.classList.remove('dragging');
    requestDraw();
  }
  fillGrip.addEventListener('pointerdown', event => {
    if (event.button !== 0 || editing || dragging || handleDrag) return;
    event.preventDefault();
    fillGrip.setPointerCapture(event.pointerId);
    handleDrag = { id:event.pointerId, source:box(), owner:sheet, version:documentVersion };
    say('Drag to extend the selection. Hold Ctrl to copy. Escape cancels.');
    fillGrip.classList.add('dragging');
  });
  fillGrip.addEventListener('pointermove', event => {
    if (!handleDrag || event.pointerId !== handleDrag.id) return;
    const at = cellAt(event);
    if (!at || at.colHead || at.rowHead) return;
    const { r1,c1,r2,c2 } = handleDrag.source;
    const y = at.r - clamp(at.r,r1,r2), x = at.c - clamp(at.c,c1,c2);
    const vertical = Math.abs(y) >= Math.abs(x);
    const offset = vertical ? y : x;
    const extent = {r1,c1,r2,c2};
    if (offset) extent[vertical ? (offset > 0 ? 'r2' : 'r1') : (offset > 0 ? 'c2' : 'c1')] += offset;
    Object.assign(handleDrag, { vertical, offset, extent });
    requestDraw();
  });
  fillGrip.addEventListener('pointerup', async event => {
    if (!handleDrag || event.pointerId !== handleDrag.id) return;
    const { source, owner, version, extent, vertical, offset } = handleDrag;
    cancelHandle();
    if (!offset || version !== documentVersion || owner !== sheet) return;
    const {r1,c1,r2,c2} = source;
    if ((extent.r2-extent.r1+1)*(extent.c2-extent.c1+1) > 200000) return say('Select a smaller fill range.', true);
    let checked=false;
    for (let r=extent.r1; r<=extent.r2; r++) {
      if (!rowHeight(r)) return say('Use a visible range without hidden or filtered rows.', true);
      for (let c=extent.c1; c<=extent.c2; c++) {
        if (!W(c)) return say('Use a visible range without hidden columns.', true);
        if ((r<r1 || r>r2 || c<c1 || c>c2) && cellDetails(r,c).validation) {
          checked=true;
        }
      }
    }
    const args=[owner,r1,c1,r2,c2,Number(vertical),offset,Number(event.ctrlKey || event.metaKey)];
    const request=activeRequest;
    const current=()=>version===documentVersion && owner===sheet && request===activeRequest && !editing && !handleDrag;
    const projected=(phase,payload)=>send('wb_validated_autofill',enc.encode(payload),phase,...args);
    let response;
    if (checked) {
      const target={...extent};
      if (vertical) {
        if (offset>0) target.r1=r2+1;
        else target.r2=r1-1;
      } else {
        if (offset>0) target.c1=c2+1;
        else target.c2=c1-1;
      }
      const preview=await projected(0,'');
      if (!current()) return;
      if (preview.result<0) return say(preview.text,true);
      const inputs=preview.text.split('\n');
      if (inputs.length!==target.r2-target.r1+1 || inputs.some(line=>line.split('\t').length!==target.c2-target.c1+1))
        return say('The complete series could not be checked. Nothing changed.',true);
      const valid=await validateTransfer(preview.text,inputs,target,null,null,{test:payload=>projected(1,payload)},'Fill');
      if (!valid || !current()) return;
      response=await projected(2,preview.text);
    } else response=await call('wb_autofill',...args);
    if (version !== documentVersion || owner !== sheet) return;
    if (response.result < 0) return say(response.text,true);
    await refresh();
    if (version !== documentVersion || owner !== sheet) return;
    if (!editing && document.activeElement !== nameBox) {
      selectBlock(extent.r1,extent.c1,extent.r2,extent.c2);
      scroller.focus();
    }
    say('Filled ' + Math.abs(offset)*(vertical ? c2-c1+1 : r2-r1+1) + ' cells.');
  });
  fillGrip.addEventListener('lostpointercapture', cancelHandle);
  fillGrip.addEventListener('pointercancel', cancelHandle);
  window.addEventListener('blur', cancelHandle);
  window.addEventListener('keydown', event => {
    if (!handleDrag) return;
    if (event.key === 'Escape') cancelHandle();
    if (!['Control', 'Meta'].includes(event.key)) {event.preventDefault();event.stopPropagation();}
  },true);

  function clearReferencePick() {
    if (!referencePick) return;
    referencePick = null;
    requestDraw();
  }
  for (const input of [editor, fbar]) input.addEventListener('input', clearReferencePick);
  window.addEventListener('blur', clearReferencePick);

  // Keep the edit destination fixed while the user points to an operand.
  // Only a formula insertion point or a selected reference enters this mode.
  function startReferencePick(at) {
    if (!editing || validationDecision || at.colHead || at.rowHead) return false;
    const input = editor.hidden ? fbar : editor;
    const text = input.value;
    if (input.readOnly || !text.startsWith('=')) return false;
    let start = input.selectionStart, end = input.selectionEnd;
    if (referencePick?.input === input && referencePick.draft === text &&
        start === end && start === referencePick.end) {
      start = referencePick.start;
    }
    const before = text.slice(0,start), selected = text.slice(start,end), after = text.slice(end);
    if (!/[=+\-*/^&<>;(,]\s*$/.test(before) || !/^\s*(?:$|[+\-*/^&=<>;),%])/.test(after)) return false;
    if (selected && !/^\$?[a-z]{1,3}\$?[1-9]\d*(?::\$?[a-z]{1,3}\$?[1-9]\d*)?$/i.test(selected)) return false;
    // Doubled quotes are pairs, so they never change the parity.
    if ((before.match(/"/g) || []).length % 2 || (before.match(/'/g) || []).length % 2) return false;
    referencePick = { input, start, before, after, anchor: at, dragging: true };
    updateReferencePick(at);
    return true;
  }

  function updateReferencePick(at) {
    const pick = referencePick;
    const { anchor, input, before, after } = pick;
    const first = mergeAt(anchor.r,anchor.c) || anchor;
    const last = mergeAt(at.r,at.c) || at;
    const r1 = Math.min(first.r,last.r), c1 = Math.min(first.c,last.c);
    const r2 = Math.max(first.r,last.r), c2 = Math.max(first.c,last.c);
    const address = (r,c) => colName(c) + (r + 1);
    const range = address(r1,c1) + (r1 === r2 && c1 === c2 ? '' : ':' + address(r2,c2));
    pick.area = { r1,c1,r2,c2 };
    pick.end = before.length + range.length;
    pick.draft = before + range + after;
    editTouched = true;
    updateLeaveWarning();
    fbar.value = input.value = pick.draft;
    input.setSelectionRange(pick.end,pick.end);
    placeEditor();
    requestDraw();
  }

  function cellAt(e) {
    const b = scroller.getBoundingClientRect(), x = (e.clientX - b.left) / magnification, y = (e.clientY - b.top) / magnification;
    if (x >= scroller.clientWidth || y >= scroller.clientHeight) return null;
    const c = colAt(Math.max(x, headW));
    // Within a few pixels of a column's right edge, in the header: that edge can be dragged.
    let edge = -1;
    if (y < headH && x >= headW) {
      if (Math.abs(colX(c) + W(c) - x) <= 4) edge = c;
      else if (c > 0 && c !== firstCol() && Math.abs(colX(c) - x) <= 4) edge = c - 1;
      else if (c === firstCol() && freezeCols && Math.abs(pinX() - x) <= 4) edge = freezeCols - 1;
    }
    return { r: rowAt(y), c, colHead: y < headH, rowHead: x < headW, edge, x, y };
  }

  scroller.addEventListener('mousedown', e => {
    const at = cellAt(e);
    if (!at || e.button !== 0) return;
    if (startReferencePick(at)) {
      e.preventDefault();
      return;
    }
    if (finishEdit()) {
      e.preventDefault();
      return;
    }
    const hit=!readOnlyFile && frameHit(e);
    if (hit) { e.preventDefault(); frameDrag=hit; return; }
    if (!readOnlyFile && !at.rowHead && !at.colHead && autoHeading(at.r,at.c) && W(at.c)>=20 &&
        at.x>=colX(at.c)+W(at.c)-15 && at.y<=rowY(at.r)+14) {
      e.preventDefault();
      select(at.r,at.c,false,false);
      openAutoFilter();
      return;
    }
    if (!readOnlyFile && at.edge >= 0) { resizing = { c: at.edge, x: at.x, w: W(at.edge) }; e.preventDefault(); return; }
    if (at.colHead && at.rowHead) sel = { r: 0, c: 0, r2: MAX_ROW - 1, c2: MAX_COL - 1 };
    else if (at.colHead) sel = { r: 0, c: at.c, r2: MAX_ROW - 1, c2: at.c };
    else if (at.rowHead) sel = { r: at.r, c: 0, r2: at.r, c2: MAX_COL - 1 };
    else { select(at.r, at.c, e.shiftKey || extendSelection, false); dragging = true; return; }
    showActive();
    requestDraw();
  });
  window.addEventListener('mousemove', e => {
    if (referencePick?.dragging) {
      const at = cellAt(e);
      if (at && !at.rowHead && !at.colHead) updateReferencePick(at);
      return;
    }
    if (frameDrag) { drawFrameGuide(e); return; }
    if (resizing) {
      const x = (e.clientX - scroller.getBoundingClientRect().left) / magnification;
      widths.set(sheet + ':' + resizing.c, clamp(Math.round(resizing.w + x - resizing.x), 24, 800));
      updateWidths();
      placeEditor();
      requestDraw();
      return;
    }
    if (!dragging) {
      const at = scroller.contains(e.target) ? cellAt(e) : null;
      scroller.style.cursor = !readOnlyFile && at && at.edge >= 0 ? 'col-resize' : '';
      return;
    }
    const at = cellAt(e);
    if (at && (at.r !== sel.r2 || at.c !== sel.c2)) select(at.r, at.c, true, false);
  });
  window.addEventListener('mouseup', () => {
    if (referencePick?.dragging) { referencePick.dragging = false; return; }
    if (frameDrag) {
      const {obj,owner,version,values}=frameDrag;
      cancelFrameDrag();
      if (values && version===documentVersion && sheet===owner) savePlacement(obj,owner,values);
      return;
    }
    if (dragging) {
      requestDraw();
      if (paintSource) paintSelection();
    }
    dragging = false;
    if (resizing) {
      const { c, w } = resizing;
      resizing = null;
      const width = Math.round(W(c));
      if (width !== Math.round(w)) run('Resized column', () => call('wb_resize', sheet, c, width));
      layout();
    }
  });
  scroller.addEventListener('dblclick', e => {
    if (readOnlyFile) return say(readOnlyNotice,true);
    const at = cellAt(e);
    if (at?.edge>=0) {
      if (!info.sheets[sheet].protected) sizeColumns(at.edge,true);
      return;
    }
    if (at?.rowHead && !at.colHead && !info.sheets[sheet].protected) {
      const y=(e.clientY-scroller.getBoundingClientRect().top)/magnification;
      const r=Math.abs(y-rowY(at.r))<=4 ? at.r-1 : at.r;
      if (r>=0 && rowHeight(r)>0 && Math.abs(rowY(r)+rowHeight(r)-y)<=4) sizeRows(r,true);
      return;
    }
    if (at && !at.colHead && !at.rowHead && !openPivotCell(at.r,at.c)) startEdit(null, false);
  });

  function clearSelection() {
    if (entryRecorder!==null) {
      const now=new Date();
      const stamp=new Date(now.getTime()-now.getTimezoneOffset()*60000).toISOString().slice(0,19);
      const data=enc.encode([entryRecorder,stamp].join('\0'));
      const {r1,c1,r2,c2}=box(), owner=sheet;
      return run('Recorded clear',()=>send('wb_record_clear',data,owner,r1,c1,r2,c2));
    }
    run('Cleared', () => call('wb_clear', sheet, sel.r, sel.c, sel.r2, sel.c2));
  }

  async function step(redo) {
    const version=documentVersion;
    await formatQueue;
    if(version!==documentVersion)return;
    await finishEdit();
    const { result } = await call(redo ? 'wb_redo' : 'wb_undo');
    if (result < 0) say(redo ? 'Nothing to redo.' : 'Nothing to undo.');
    else say(`${redo ? 'Redone' : 'Undone'}; recalculated ${int(result)} formulas.`);
    await refresh();
  }

  async function run(verb, op) {
    await finishEdit();
    const t0 = performance.now();
    const { result, text } = await op();
    if (result < 0) say(text, true);
    else say(`${verb}; recalculated ${int(result)} formulas in ${ms(performance.now() - t0)}.`);
    await refresh();
    return result;
  }
  async function recalculate(all) {
    const origin=document.activeElement, version=documentVersion;
    await finishEdit();
    if (version!==documentVersion || editing) return;
    const t0 = performance.now();
    const { result } = await call(all ? 'wb_recalc_all' : 'wb_recalc');
    const elapsed=ms(performance.now() - t0);
    if (version!==documentVersion || !await refresh() || version!==documentVersion) return;
    // Never blur an address or editor the user entered while the worker was busy.
    if (document.activeElement===origin && !editing) scroller.focus();
    if (!info.autoFilterBlocked) say(`Recalculated ${int(result)} formulas in ${elapsed}.`);
  }

  const box = () => ({ r1: Math.min(sel.r, sel.r2), c1: Math.min(sel.c, sel.c2), r2: Math.max(sel.r, sel.r2), c2: Math.max(sel.c, sel.c2) });

  async function fill(right, reverse=false) {
    await finishEdit();
    if (editing) return;
    const b=box(), owner=sheet, version=documentVersion, request=activeRequest;
    const current=()=>sheet===owner && version===documentVersion && request===activeRequest && !editing;
    // Forward shortcuts can borrow the preceding line. Up and left
    // require a source inside the selection, as in Calc's Fill menu.
    const first=right ? b.c1 : b.r1, last=right ? b.c2 : b.r2;
    if (reverse && first===last) return say('Include the source and destination in the selection.',true);
    const start=reverse ? last : first-Number(first===last);
    if (start<0) return say('Choose a range with a source to copy from.',true);
    const src=right ? [b.r1,start,b.r2,start] : [start,b.c1,start,b.c2];
    const dst={...b};
    if (reverse) dst[right?'c2':'r2']=start-1;
    else dst[right?'c1':'r1']=start+1;
    const direction=reverse ? (right?'left':'up') : (right?'right':'down');
    const author=entryRecorder;
    const commit=()=>{
      if (author!==entryRecorder) return say('Recording mode changed. Fill again.',true);
      const coordinates=[owner,...src,owner,dst.r1,dst.c1,dst.r2,dst.c2];
      if (author!==null) return run('Recorded fill '+direction,()=>recordCopy(author,coordinates));
      return run('Filled '+direction,()=>reverse
        ? call('wb_copy_cells',...coordinates,0)
        : call('wb_fill',owner,b.r1,b.c1,b.r2,b.c2,Number(right)));
    };
    if (!display?.hasValidation && !Object.keys(info.validations || {}).length) return commit();
    const width=dst.c2-dst.c1+1;
    let rows=null;
    if (info.gridFilters?.some(([index,,,active])=>index===owner && active) ||
        display?.sheets[owner]?.rowStyles.some(run=>run.filtered)) {
      const mask=await call('wb_copy_row_mask',owner,dst.r1,dst.r2);
      if (!current()) return;
      if (mask.text.includes('0')) {
        rows=[];
        for (let r=dst.r1;r<=dst.r2;r++) if (mask.text[r-dst.r1]==='1') rows.push(r);
        if (!rows.length || right) return say('Choose an unfiltered source and a complete visible fill range.',true);
      }
    }
    const height=rows?.length ?? dst.r2-dst.r1+1;
    if (height*width>100000) return say('Select up to 100,000 cells to check fill validation.',true);
    let needsCheck=false;
    for (let i=0;i<height && !needsCheck;i++) for (let c=dst.c1;c<=dst.c2;c++) {
      const rule=cellDetails(rows ? rows[i] : dst.r1+i,c).validation;
      if (rule?.stop || rule?.advice) {needsCheck=true;break;}
    }
    if (!needsCheck) return commit();
    const result=await call('wb_copy_inputs',owner,...src,owner,dst.r1,dst.c1,dst.r2,dst.c2);
    if (!current()) return;
    if (result.result<0) return say(result.text,true);
    const inputs=result.text.split('\n');
    if (inputs.length!==height || inputs.some(line=>line.split('\t').length!==width))
      return say('The complete fill could not be checked. Nothing changed.',true);
    if (await validateTransfer(result.text,inputs,dst,rows,null,null,'Fill') && current()) return commit();
  }

  async function sort(ascending) {
    await finishEdit();
    const targetSheet = sheet, key = sel.c;
    let b = box();
    if (b.r1 === b.r2 && b.c1 === b.c2) {
      // One cell: sort the block of data around it, leaving a heading row in place.
      const { text } = await call('wb_region', sheet, b.r1, b.c1);
      if (sheet !== targetSheet || sel.c !== key) return;
      const [r1, c1, r2, c2, header] = text.split('\t').map(Number);
      b = { r1: r1 + header, c1, r2, c2 };
    }
    if (b.r1 >= b.r2) { say('Nothing to sort: select the rows to sort, or a cell inside a block of data.'); return; }
    run(`Sorted rows ${int(b.r1 + 1)} to ${int(Math.min(b.r2, info.sheets[sheet].rows - 1) + 1)} by column ${colName(sel.c)}`,
      () => call('wb_sort', sheet, b.r1, b.c1, b.r2, b.c2, sel.c, ascending ? 1 : 0));
  }

  let navigationQueue = Promise.resolve();
  function jumpData(key, extend) {
    const owner = sheet, version = documentVersion;
    // Repeated key presses must start at the preceding reply's endpoint.
    navigationQueue = navigationQueue.then(async () => {
      if (version !== documentVersion || owner !== sheet || editing || document.querySelector('dialog[open]')) return;
      const r = extend ? sel.r2 : sel.r, c = extend ? sel.c2 : sel.c;
      const vertical = key === 'ArrowDown' || key === 'ArrowUp';
      const forward = key === 'ArrowDown' || key === 'ArrowRight';
      const request = activeRequest;
      const { result } = await call('wb_data_edge', owner, r, c, Number(vertical), Number(forward));
      if (request !== activeRequest || version !== documentVersion || owner !== sheet || editing) return;
      if (vertical) select(nextVisibleRow(result, forward ? 1 : -1), c, extend, true);
      else select(r, visibleColumn(result, forward ? 1 : -1), extend, true);
    }).catch(error => say(error.message, true));
  }

  function selectBlock(r1,c1,r2,c2) {
    sel = { r:r1, c:c1, r2, c2 };
    showActive();
    requestDraw();
  }

  document.addEventListener('keydown', e => {
    const el = document.activeElement;
    if (officeHome && el===officeHome && e.key!=='F6') return;
    if (e.key==='F1' && !e.ctrlKey && !e.metaKey && !e.altKey && !e.shiftKey && info &&
        !editing && !document.body.inert && !document.querySelector('dialog[open]')) {
      e.preventDefault();
      openCalcHelp();
      return;
    }
    // Keep undo and redo reachable when focus returns to a toolbar
    // button after a review decision. Native text editing keeps its keys.
    const historyCommand = el?.matches('#tabs button, #toolStrip button, #status button, #previousTools, #nextTools')
      && (e.ctrlKey || e.metaKey) && !e.altKey && !document.querySelector('dialog[open]')
      && (e.key.toLowerCase()==='z' || (!e.shiftKey && e.key.toLowerCase()==='y'));
    if (historyCommand && info && !editing && !document.body.inert && !readOnlyFile) {
      e.preventDefault();
      step(e.shiftKey || e.key.toLowerCase()==='y');
      return;
    }
    // File, print, search and entry focus shortcuts also work from the
    // sheet tabs or toolbar. Keep editing keys with the active control.
    const workbookCommand = el?.matches('#tabs button, #toolStrip button, #status button')
      && (e.ctrlKey || e.metaKey) && !e.altKey
      && (e.shiftKey ? ['F2','F5'].includes(e.key) || e.key.toLowerCase()==='s' : ['o', 's', 'p', 'f', 'h'].includes(e.key.toLowerCase()))
      && !document.querySelector('dialog[open]');
    if (!info || document.body.inert || document.querySelector('.author[open]') || $('analysis').open || $('commentDialog').open || $('sortDialog').open || $('chartDialog').open || $('insertChartDialog').open || $('validationDialog').open || $('validationAdvice').open || $('resizeRowDialog').open || $('subtotalDialog').open || $('rowOutlineDialog').open || editing || (e.key !== 'F6' && !workbookCommand && el && el !== scroller && el !== document.body && /^(INPUT|SELECT|BUTTON)$/.test(el.tagName))) return;
    const used = info.sheets[sheet], ctrl = e.ctrlKey || e.metaKey;
    if (readOnlyFile) {
      const key=e.key.toLowerCase();
      const navigation=/^(arrow(up|down|left|right)|pageup|pagedown|tab|home|end|enter|escape|f6|f8|control|alt|meta|shift)$/.test(key);
      const inspect=(ctrl && !e.altKey && ['a','c','f','o','p','/','*',' '].includes(key)) ||
        (key==='f5' && !ctrl && !e.shiftKey && !e.altKey);
      if (!(navigation || inspect || (e.shiftKey && ['f5','f7',' '].includes(key)))) {
        e.preventDefault();
        return say(readOnlyNotice,true);
      }
    }
    if (ctrl && e.shiftKey && !e.altKey && e.key.toLowerCase()==='j') {
      e.preventDefault();
      toggleFullView();
      return;
    }
    if (e.key==='F5' && !ctrl && !e.shiftKey && !e.altKey) {
      e.preventDefault();
      openNavigator();
      return;
    }
    if (ctrl && !e.altKey && !e.shiftKey && (e.key==='/' || e.key==='Divide')) {
      e.preventDefault();
      selectMatrix();
      return;
    }
    if (ctrl && e.altKey && !e.shiftKey && e.key.toLowerCase()==='p' && !$('pivotManager').hidden) {
      e.preventDefault();
      openReportManager(true);
      return;
    }
    if (ctrl && e.altKey && !e.shiftKey && e.key.toLowerCase()==='v') {
      e.preventDefault();
      reviewInvalid();
      return;
    }
    if (ctrl && e.altKey && !e.shiftKey && e.key.toLowerCase()==='i') {
      e.preventDefault();
      inspectCell();
      return;
    }
    if (!ctrl && !e.altKey && !e.shiftKey && e.key==='F8') {
      e.preventDefault();
      if (!e.repeat) setExtendMode(!extendSelection);
      return;
    }
    if (ctrl && !e.altKey && !e.shiftKey && e.key === 'F8') {
      e.preventDefault();
      highlightValues=!highlightValues;
      requestDraw();
      say(highlightStatus());
      return;
    }
    if (ctrl && !e.altKey && !e.shiftKey && (e.key === '\x60' || e.code === 'Backquote')) {
      e.preventDefault();
      displayExpressions(!formulaView);
      say(formulaView ? 'Showing formulas on unprotected sheets.' : 'Showing formula results.');
      return;
    }
    if (e.shiftKey && !ctrl && !e.altKey && (e.key === 'F7' || e.key === 'F5')) {
      e.preventDefault();
      traceShow(e.key === 'F5');
      return;
    }
    if (paintSource && !ctrl && !e.shiftKey && !e.altKey && (e.key==='Escape' || e.key==='Enter')) {
      e.preventDefault();
      if (e.key==='Escape') {
        stopPainting();
        say('Format painting cancelled.');
      } else paintSelection();
      return;
    }
    if (e.key === 'Escape' && !traceBar.hidden) {
      e.preventDefault();
      traceHide();
      return;
    }
    if(e.key==='Escape' && !$('cancelTransfer').hidden && !editing && !document.querySelector('dialog[open]')){
      e.preventDefault();
      cancelTransfer();
      return;
    }
    if (e.key === 'F6' && !ctrl && !e.altKey && !document.querySelector('dialog[open]')) {
      e.preventDefault();
      const tabFocus=tabs.hidden ? $('showTabsAgain') : tabs.querySelector('.active');
      const regions = [scroller, tabFocus, inFullView() ? $('leaveFull') : $('new'), !$('fbar').hidden && nameBox].filter(Boolean);
      const current = el?.closest('#tabs') ? 1 : el?.closest('#toolStrip') ? 2 : regions.indexOf(el);
      regions[(current + (e.shiftKey ? -1 : 1) + regions.length) % regions.length].focus();
      return;
    }
    if (ctrl && e.shiftKey && e.key.toLowerCase() === 'v' && clip && !clip.cut) {
      e.preventDefault();
      openPasteSpecial();
      return;
    }
    if (ctrl && e.key.toLowerCase() === 'p') { e.preventDefault(); openPrint(); return; }
    if (ctrl && e.shiftKey && !e.altKey && e.key.toLowerCase() === 'f') {
      e.preventDefault();
      repeatSearch();
      return;
    }
    if (ctrl && ['f', 'h'].includes(e.key.toLowerCase())) {
      e.preventDefault();
      openSearch(e.key.toLowerCase() === 'h');
      return;
    }
    if (e.altKey && !ctrl && e.key === '=') { e.preventDefault(); $('autoSum').click(); return; }
    if (ctrl && e.key === 'F3') { e.preventDefault(); openNames(); return; }
    if (ctrl && e.shiftKey && !e.altKey && e.key === 'F5') {
      e.preventDefault();
      $('fbar').hidden=false;
      nameBox.focus();
      nameBox.select();
      return;
    }
    if (ctrl && e.shiftKey && !e.altKey && e.key === 'F2') {
      e.preventDefault();
      if (cellLocked()) return say('This cell is protected. Choose an unlocked input.',true);
      $('fbar').hidden=false;
      fbar.focus();
      fbar.setSelectionRange(fbar.value.length,fbar.value.length);
      return;
    }
    if (ctrl && !e.altKey && !e.shiftKey && e.key.toLowerCase()==='k') {
      e.preventDefault();$('workbookLink').click();return;
    }
    if (ctrl && e.key === 'F2') { e.preventDefault(); $('functionPicker').click(); return; }
    if (ctrl && !e.shiftKey && !e.altKey) {
      const command = ({ '1': 'formatCells', b: 'quickBold', i: 'quickItalic', u: 'quickUnderline' })[e.key.toLowerCase()];
      if (command) { e.preventDefault(); $(command).click(); return; }
    }
    if (e.key === 'F9' && !e.altKey && ctrl === e.shiftKey) {
      e.preventDefault();
      recalculate(ctrl);
      return;
    }
    if (ctrl && !e.altKey && (e.key === 'PageUp' || e.key === 'PageDown')) {
      e.preventDefault();
      adjacentSheet(sheet,e.key === 'PageDown' ? 1 : -1,false,e.shiftKey);
      return;
    }
    if (e.altKey && !ctrl && e.key==='ArrowDown' && !$('pickAllowed').hidden) {
      e.preventDefault();
      chooseAllowed();
      return;
    }
    if (e.altKey && !ctrl && e.key==='ArrowDown' && openPivotCell(sel.r,sel.c)) {
      e.preventDefault();
      return;
    }
    if (e.altKey && !ctrl && e.key==='ArrowDown' && autoHeading(sel.r,sel.c)) {
      e.preventDefault();
      openAutoFilter();
      return;
    }
    if (e.altKey && !ctrl && e.key==='ArrowDown') {
      e.preventDefault();
      chooseAllowed(true);
      return;
    }
    if (ctrl && !e.altKey && /^Arrow(Up|Down|Left|Right)$/.test(e.key)) {
      e.preventDefault();
      jumpData(e.key, e.shiftKey || extendSelection);
      return;
    }
    if (!e.altKey && ((e.key === ' ' && (e.shiftKey || ctrl)) || (ctrl && e.key.toLowerCase() === 'a'))) {
      e.preventDefault();
      const { r1,c1,r2,c2 } = box();
      if (e.key !== ' ' || (ctrl && e.shiftKey)) selectBlock(0,0,MAX_ROW-1,MAX_COL-1);
      else if (ctrl) selectBlock(0,c1,MAX_ROW-1,c2);
      else selectBlock(r1,0,r2,MAX_COL-1);
      return;
    }
    if (ctrl && !e.altKey && (e.key === '*' || e.code === 'NumpadMultiply' || (e.shiftKey && e.code === 'Digit8'))) {
      e.preventDefault();
      const active = activeRequest;
      call('wb_region', sheet, sel.r, sel.c).then(({text}) => {
        if (active === activeRequest && !editing) selectBlock(...text.split('\t').slice(0,4).map(Number));
      });
      return;
    }
    const extend=e.shiftKey || (extendSelection && /^(Arrow|Page|Home|End)/.test(e.key));
    const r = extend ? sel.r2 : sel.r, c = extend ? sel.c2 : sel.c;
    // Both reference shortcuts are navigation, never a request to clear
    // the selected data. Text editors keep their own Backspace handling.
    if (e.key==='Backspace' && (e.shiftKey || ctrl || e.altKey)) {
      e.preventDefault();
      if (e.altKey || (ctrl && e.shiftKey)) return;
      if (e.shiftKey) select(sel.r2,sel.c2,false,true);
      else {
        ensureVisible(sel.r2,sel.c2);
        showActive();
      }
      return;
    }
    const go = (nr, nc) => { e.preventDefault(); select(nr, nc, extend, true); };
    const merge = mergeAt(r, c);
    const below = merge ? merge.r + merge.down : r + 1;
    const right = merge ? merge.c + merge.across : c + 1;
    switch (e.key) {
      case 'ArrowDown': return go(nextVisibleRow(Math.min(MAX_ROW - 1, below), 1), c);
      case 'ArrowUp': return go(nextVisibleRow(Math.max(0, r - 1), -1), c);
      case 'ArrowRight': return go(r, visibleColumn(right, 1));
      case 'ArrowLeft': return go(r, visibleColumn(c - 1, -1));
      case 'PageDown': return go(r + fullRows(), c);
      case 'PageUp': return go(r - fullRows(), c);
      case 'Home': return go(ctrl ? 0 : r, visibleColumn(0, 1));
      case 'End': return go(ctrl ? Math.max(used.rows - 1, 0) : r, Math.max(used.cols - 1, 0));
      case 'Enter': e.preventDefault(); return select(e.shiftKey ? sel.r - 1 : below, sel.c, false, true);
      case 'Tab': {
        e.preventDefault();
        const direction=e.shiftKey ? -1 : 1;
        if (!tabInput(sel.r,sel.c,direction))
          select(sel.r, visibleColumn(e.shiftKey ? sel.c - 1 : right,direction), false, true);
        return;
      }
      case 'F2': e.preventDefault(); return startEdit(null, false);
      case 'Delete': case 'Backspace': e.preventDefault(); return clearSelection();
    }
    // Redraw must never fall through to the worksheet fill shortcut.
    if (ctrl && e.shiftKey && !e.altKey && e.key.toLowerCase()==='r') {
      e.preventDefault();
      redrawSheet();
      return;
    }
    if (ctrl && !e.altKey && e.key.toLowerCase() === 's') {
      e.preventDefault();
      if (!e.repeat) save(e.shiftKey);
    }
    else if (ctrl && e.key.toLowerCase() === 'o') { e.preventDefault(); $('file').click(); }
    else if (ctrl && e.key.toLowerCase() === 'z') { e.preventDefault(); step(e.shiftKey); }
    else if (ctrl && e.shiftKey && !e.altKey && e.key.toLowerCase() === 'y') { e.preventDefault(); repeatFormat(); }
    else if (ctrl && !e.shiftKey && !e.altKey && e.key.toLowerCase() === 'y') { e.preventDefault(); step(true); }
    else if (ctrl && !e.shiftKey && !e.altKey && e.key.toLowerCase() === 'd') { e.preventDefault(); fill(false); }
    else if (ctrl && !e.shiftKey && !e.altKey && e.key.toLowerCase() === 'r') { e.preventDefault(); fill(true); }
    else if (!ctrl && !e.altKey && e.key.length === 1) { e.preventDefault(); startEdit(e.key, false); }
  });

  async function formattedCopy(source, range) {
    if (!display) return source;
    const request = activeRequest;
    const lines = source.split('\n');
    for (let r = range.r1; r <= range.r2; r += 128) {
      const count = Math.min(128, range.r2 - r + 1);
      const cells = new Map();
      await screenCells(sheet, r, range.c1, count, range.c2 - range.c1 + 1, cells);
      if (request !== activeRequest) return source;
      for (let row = r; row < r + count; row++) {
        const fields = lines[row - range.r1].split('\t');
        for (let col = range.c1; col <= range.c2; col++) {
          const cell = cells.get(row * MAX_COL + col);
          if (!cell) continue;
          const index = col - range.c1;
          const appearance = styleAt(row, col, cell);
          fields[index] = display.formatted(appearance, cell.raw, cell.kind, fields[index], info.nullDate).text
            .replace(/[\t\r\n]/g, ' ');
        }
        lines[row - range.r1] = fields.join('\t');
      }
    }
    return lines.join('\n');
  }

  // Copying remembers where the cells came from, so that pasting inside this workbook
  // brings formulas with adjusted references. Other programs get the displayed text.
  async function prepareCopy() {
    const request = activeRequest;
    const b = box(), source = sheet, used = info.sheets[source];
    // Match wb_copy. A blank edge can carry a note or validation even
    // when it lies outside the extent of the populated cells.
    const width = b.c2 - b.c1 + 1;
    const exact = width < MAX_COL && width * (b.r2 - b.r1 + 1) <= 100000;
    const range = exact ? b : { ...b, r2: Math.min(b.r2, Math.max(used.rows - 1, b.r1)),
      c2: Math.min(b.c2, Math.max(used.cols - 1, b.c1)) };
    const filtered = info.gridFilters?.some(([index, , , active]) => index === source && active)
      || display?.sheets[source]?.rowStyles.some(run => run.filtered);
    const [values, mask] = await Promise.all([
      call('wb_copy', source, range.r1, range.c1, range.r2, range.c2),
      filtered ? call('wb_copy_row_mask', source, range.r1, range.r2) : { text: '' },
    ]);
    if (request !== activeRequest) return null;
    const engineText = values.text;
    const text = await formattedCopy(engineText, range);
    return { sheet: source, ...range, text, engineText, rowMask: mask.text };
  }

  function copiedRows(text, rowMask) {
    return rowMask ? text.split('\n').filter((_, row) => row >= rowMask.length || rowMask[row] === '1').join('\n') : text;
  }

  async function copyOut(e, cut) {
    if (cut && readOnlyFile) { e.preventDefault(); return say(readOnlyNotice,true); }
    if (document.querySelector('.author[open]') || $('analysis').open || $('commentDialog').open || $('sortDialog').open || $('chartDialog').open || $('insertChartDialog').open || $('validationDialog').open || $('validationAdvice').open || $('resizeRowDialog').open || $('subtotalDialog').open || $('rowOutlineDialog').open || editing || document.activeElement === fbar) return;
    e.preventDefault();
    forgetTransfer();
    const ticket=copyTicket,request=activeRequest;
    const action=$('cancelTransfer');
    action.textContent=cut?'Cancel cut':'Cancel copy';
    action.hidden=false;
    const cached = copyCache;
    const data = cached || await prepareCopy();
    if(ticket!==copyTicket)return;
    if (request !== activeRequest || !data) {forgetTransfer();return;}
    copyCache = data;
    if (cut && data.rowMask?.includes('0')) {
      forgetTransfer();
      return say('Use Copy to transfer a filtered source without moving hidden cells.',true);
    }
    const rowMask = cut ? '' : data.rowMask;
    if (rowMask && !rowMask.includes('1')) {
      forgetTransfer();
      say('No visible rows to copy.');
      return;
    }
    const text = copiedRows(data.text, rowMask);
    if (cached) {
      e.clipboardData.setData('text/plain', text);
    } else {
      try {
        await navigator.clipboard.writeText(text);
      } catch {
        if(ticket!==copyTicket)return;
        forgetTransfer();
        say('Selection ready. Press Copy or Cut again to put it on the clipboard.');
        return;
      }
    }
    if(ticket!==copyTicket)return;
    if(request!==activeRequest){forgetTransfer();return;}
    $('pasteSpecial').hidden = cut;
    clip = { ...data, text, rowMask, cut };
    say(cut ? 'Cut: the cells move when you paste.' : 'Copied.');
  }
  // Validate the destination as a complete proposal, including calculations
  // that depend on another member of the transfer.
  async function validateTransfer(text,inputs,b,destinationRows,moving,special=null,action='Paste') {
    const rules=[];
    function reject(message) {
      if (action!=='Paste') message=message.replace('Nothing was pasted.','Nothing changed.');
      if (special?.records && action==='Replace') $('findProblem').textContent=message;
      else if (special && action==='Paste') $('pasteIssue').textContent=message;
      else say(message,true);
      return false;
    }
    for (let dy=0; dy<inputs.length; dy++) {
      const record=special?.records?.[dy];
      const fields = record ? [record[2]] : inputs[dy].split('\t');
      for (let dx=0; dx<fields.length; dx++) {
        const r=record ? record[0] : destinationRows ? destinationRows[dy] : b.r1+dy;
        const c=record ? record[1] : b.c1+dx, entry=fields[dx];
        if (special?.touched?.[dy*fields.length+dx]==='0') continue;
        const rule=cellDetails(r,c).validation;
        if (!rule || (!rule.stop && !rule.advice) || (!entry && rule.allowEmpty)) continue;
        const origin=validationBase(rule) || {r,c};
        let reason=validationError(rule,entry,true,!!record);
        const predicate=customValidation(rule);
        const source=validityRange(rule,r,c,true);
        const bounds=validityWorkbookBounds(rule);
        let extra=[], args=[];
        if (reason) {
          if (rule.stop) return reject(cellLabel(r,c)+': '+reason+' Nothing was pasted.',true);
          args=['invalid-input'];
        } else if (predicate) {
          args=['predicate',predicate];
          reason='The validation formula must return TRUE.';
        } else if (rule.entries?.length) {
          extra=[rule.entries.length];
          args=['literal-list',...rule.entries];
          reason='Enter a value from the allowed list.';
        } else if (source) {
          extra=[source.source,source.r,source.c,source.r+source.height-1,source.c+source.width-1];
          args=['range-list'];
          reason='Enter a value from the allowed range.';
        } else if (isRelativeList(validityRangeAddress(rule.rule))) {
          args=['invalid-input'];
          reason='The allowed range falls outside the sheet.';
        } else if (bounds) {
          extra=[Number(rule.rule.includes('cell-content-is-whole-number()')),numericComparisons.indexOf(bounds.comparison)];
          args=['bounds',bounds.values[0],bounds.values[1] || ''];
          reason='Enter a number within the allowed bounds.';
        } else continue;
        rules.push({r,c,rule,origin,extra,args,reason});
        if (rules.length>100000) return reject('Paste at most 100,000 validated cells.',true);
      }
    }
    if (rules.length) {
      const owner = sheet, version = documentVersion, request = activeRequest;
      const current = () => version === documentVersion && owner === sheet && request === activeRequest && !editing;
      const checks = rules;
      {
        const payload = [special?.records ? '' : inputs.join('\n')+'\n'];
        let length = text.length;
        for (const {r,c,rule,origin,extra,args} of checks) {
          const header = [r,c,origin.r,origin.c,Number(rule.allowEmpty),...extra].join(',');
          length += header.length + args.reduce((sum,part)=>sum+part.length+1,1);
          if (length > 16*1024*1024) return reject('Choose a smaller paste to check validation.',true);
          payload.push(header,...args);
        }
        if (payload.some(part=>part.includes('\0'))) return reject('The pasted data contains a null character.',true);
        const bytes=enc.encode(payload.join('\0'));
        const reply = special ? await special.test(payload.join('\0'))
          : moving && destinationRows ? await send('wb_visible_move',bytes,1,...moving)
          : moving ? await send('wb_check_move',bytes,...moving) : destinationRows
          ? await send('wb_check_visible_paste',bytes,owner,b.r1,b.c1,b.r2)
          : await send('wb_check_paste',bytes,owner,b.r1,b.c1);
        if (!current()) return;
        if (reply.result<0) return reject(reply.text,true);
        if (reply.text.length!==checks.length || /[^01]/.test(reply.text)) return reject('The complete paste could not be validated.',true);
        const failed = checks.filter((_,i)=>reply.text[i]==='0');
        if (failed.length) {
          const rejected = failed.find(item=>item.rule.stop);
          const first = rejected || failed.find(item=>item.rule.advice==='warning') || failed[0];
          const address = cellLabel(first.r,first.c);
          const reason = validityFailureMessage(first.rule,first.reason);
          if (rejected) return reject(address + ': ' + reason + ' Nothing was pasted.',true);
          const message = address + ': ' + reason + ' ' + failed.length +
            (failed.length===1 ? ' cell has' : ' cells have') + ' a validation alert. '+
            (special?.records ? (action==='Replace'?'Apply the replacements?':'Apply the case changes?') : action+' the whole selection?');
          if (!await askValidation(first.rule,message) || !current()) return;
        }
      }
    }
    return true;
  }

  const pasteDialog = $('pasteDialog'), pasteMode = $('pasteMode');
  async function openPasteSpecial() {
    await finishEdit();
    const from = clip;
    if (!from || from.cut) return say('Copy a range with Ctrl+C first.', true);
    const owner = sheet, version = documentVersion, request=activeRequest;
    const { r1, c1, r2:last } = box();
    const rows = from.rowMask ? from.rowMask.replaceAll('0','').length : from.r2 - from.r1 + 1;
    const cols = from.c2 - from.c1 + 1;
    const limit = Math.min(MAX_ROW-1,Math.max(last,r1+rows-1,r1+cols-1));
    const {text:mask}=await call('wb_copy_row_mask',owner,r1,limit);
    if (request!==activeRequest || version!==documentVersion || owner!==sheet || from!==clip) return;

    const address = (r,c) => colName(c) + (r+1);
    const where = (s,r,c,y,x) => info.sheets[s].name + '.' + address(r,c) +
      (r === y && c === x ? '' : ':' + address(y,x));
    $('pasteForm').reset();
    say('Choose how to paste the copied selection.');
    const target = () => {
      const transpose=$('pasteTranspose').checked;
      const h=transpose ? cols : rows, w=transpose ? rows : cols;
      const filtered=mask.slice(0,Math.max(h,last-r1+1)).includes('0');
      const visible=[];
      if (filtered) {
        for (let r=r1;r<=last;r++) if (mask[r-r1]==='1') visible.push(r);
      }
      return [filtered ? last : r1+h-1,c1+w-1,filtered ? visible : null,h];
    };
    const update = () => {
      const [r2,c2,visible,height] = target();
      const outside = r2 >= MAX_ROW || c2 >= MAX_COL || rows*cols > 100000;
      const incomplete=visible && visible.length!==height;
      $('pasteRange').textContent = where(from.sheet,from.r1,from.c1,from.r2,from.c2) + ' → ' +
        (outside ? 'Outside the paste limits' : where(owner,r1,c1,r2,c2)) +
        (visible || from.rowMask ? ' · ' + rows + ' source rows · filtered rows skipped' : '');
      $('pasteIssue').textContent = outside ? 'Choose up to 100,000 cells within the sheet.' :
        incomplete ? 'Select exactly ' + height + ' visible destination rows.' : '';
      $('pasteApply').disabled = outside || !!incomplete;
      $('pasteHint').textContent = [
        'Replace the destination with calculated values. Keep its formatting.',
        'Create absolute references to the original cells.',
        'Add each copied value to the destination.',
        'Subtract each copied value from the destination.',
        'Multiply each destination value by the copied value.',
        'Divide each destination value by the copied value.',
      ][Number(pasteMode.value)];
    };
    $('pasteForm').oninput = update;
    update();
    $('pasteForm').onsubmit = async e => {
      e.preventDefault();
      const [r2,c2,visible] = target(), mode = Number(pasteMode.value);
      const transpose = Number($('pasteTranspose').checked), skip = Number($('pasteSkip').checked);
      const apply = $('pasteApply');
      if (apply.disabled) return;
      apply.disabled = true;
      try {
        const value = await call('wb_copy', from.sheet, from.r1, from.c1, from.r2, from.c2);
        if (version !== documentVersion || owner !== sheet || !pasteDialog.open) return;
        if (value.text !== from.engineText) throw new Error('The source changed. Copy the cells again.');
        const targets=visible || Array.from({length:r2-r1+1},(_,i)=>r1+i);
        const coords=[from.sheet,from.r1,from.c1,from.r2,from.c2,owner,r1,c1,r2,mode,transpose,skip];
        const mask=from.rowMask || '';
        const proposed=(phase,payload)=>send('wb_validated_special',enc.encode(mask+'\0'+payload),phase,...coords);
        const current=()=>version===documentVersion && owner===sheet && pasteDialog.open && from===clip;
        let checked=false;
        for (const r of targets) for (let c = c1; c <= c2; c++) {
          if (cellDetails(r,c).validation) checked=true;
        }
        let preview;
        if (checked) {
          const proposal=await proposed(0,'');
          if (!current()) return;
          if (proposal.result<0) throw new Error(proposal.text);
          preview=proposal.text;
          const [touched,...lines]=preview.split('\n');
          const width=c2-c1+1;
          if (lines.length!==targets.length || lines.some(line=>line.split('\t').length!==width) ||
              touched.length!==width*targets.length || /[^01]/.test(touched)) {
            throw new Error('The complete paste could not be checked. Nothing changed.');
          }
          const valid=await validateTransfer(lines.join('\n'),lines,{r1,c1,r2},visible,null,
            {touched,test:payload=>proposed(1,payload)});
          if (!valid || !current()) return;
        }
        // Announce completion only after restoring the final selection and
        // focus. An early success can overwrite a newly typed destination.
        const start = performance.now();
        const now=new Date();
        const stamp=new Date(now.getTime()-now.getTimezoneOffset()*60000).toISOString().slice(0,19);
        const { result, text } = entryRecorder!==null
          ? await send('wb_record_special',enc.encode([entryRecorder,stamp,mask,preview || ''].join('\0')),Number(checked),...coords)
          : checked ? await proposed(2,preview)
          : await send('wb_paste_special_rows',enc.encode(mask),...coords);
        if (result < 0) throw new Error(text);
        if (version !== documentVersion || owner !== sheet) return;
        await refresh();
        if (version !== documentVersion || owner !== sheet || !pasteDialog.open) return;
        pasteDialog.close();
        select(r1,c1,false,true);
        if (r2 !== r1 || c2 !== c1) select(r2,c2,true,true);
        scroller.focus();
        say('Pasted special and recalculated ' + int(result) + ' formulas in ' + ms(performance.now() - start) + '.');
      } catch (error) { $('pasteIssue').textContent = error.message; }
      finally { apply.disabled = false; }
    };
    pasteDialog.showModal();
    pasteMode.focus();
  }
  $('pasteSpecial').onclick = openPasteSpecial;
  $('pasteCancel').onclick = () => pasteDialog.close();
  document.addEventListener('copy', e => copyOut(e, false));
  document.addEventListener('cut', e => copyOut(e, true));
  function recordCopy(author,coordinates,mask='') {
    const now=new Date();
    const stamp=new Date(now.getTime()-now.getTimezoneOffset()*60000).toISOString().slice(0,19);
    return send('wb_record_copy',enc.encode([author,stamp,mask].join('\0')),...coordinates);
  }
  document.addEventListener('paste', async e => {
    if (readOnlyFile) {
      // A query changes the dialog, never the sheet. Let the browser
      // insert it and send the usual input event, including with Orca.
      if (e.target===nameBox || (e.target instanceof HTMLInputElement &&
          e.target.type==='search' && e.target.closest('dialog[open]'))) return;
      e.preventDefault();
      return say(readOnlyNotice,true);
    }
    if (document.querySelector('.author[open]') || $('analysis').open || $('commentDialog').open || $('sortDialog').open || $('chartDialog').open || $('insertChartDialog').open || $('validationDialog').open || $('validationAdvice').open || $('resizeRowDialog').open || $('subtotalDialog').open || $('rowOutlineDialog').open || editing || document.activeElement === fbar) return;
    e.preventDefault();
    let text = e.clipboardData.getData('text/plain');
    if (!text) return;
    const b = box();
    const recorder=entryRecorder, pasteVersion=documentVersion, pasteOwner=sheet;
    if (recorder!==null && clip?.cut && clip.text===text) {
      say('Stop recording before moving cells inside the workbook.',true);
      return;
    }
    // Check custom rules on the complete proposed rectangle. A sum or
    // neighbouring input may change during the same paste.
    let inputs=text.replace(/\r?\n$/, '').split(/\r?\n/);
    // The user selects the full destination, including the rows skipped
    // by its filter. Never extend past the selected visible rows by guesswork.
    let destinationRows=null;
    if (info.gridFilters?.some(([i,,,active])=>i===sheet && active)
        || display?.sheets[sheet]?.rowStyles.some(run=>run.filtered)) {
      const request=activeRequest, version=documentVersion, owner=sheet;
      const from=clip?.text===text ? clip : null;
      const height=from ? (from.rowMask ? from.rowMask.replaceAll('0','').length : from.r2-from.r1+1) : inputs.length;
      const last=Math.max(b.r2,b.r1+height-1);
      if (last>=MAX_ROW) return say('Select a destination inside the sheet.',true);
      const mask=await call('wb_copy_row_mask',owner,b.r1,last);
      if (request!==activeRequest || version!==documentVersion || sheet!==owner || editing) return;
      if (mask.text) {
        destinationRows=[];
        for (let r=b.r1;r<=b.r2;r++) if (mask.text[r-b.r1]==='1') destinationRows.push(r);
        if (!destinationRows.length || destinationRows.length%height) {
          return say('Select enough visible rows for a complete copy. Filtered rows were kept.',true);
        }
        if (from?.cut && destinationRows.length!==height)
          return say('Select exactly one visible destination block for a cut.',true);
        if (destinationRows.length>100000) return say('Choose up to 100,000 visible cells.',true);
      }
    }
    if (clip?.text !== text && inputs.length===1 && !inputs[0].includes('\t') && b.r1===b.r2 && b.c1===b.c2 &&
        customValidation(cellDetails(b.r1,b.c1).validation)) {
      startEdit(inputs[0],true);
      await finishEdit();
      return;
    }
    let commitCopy = null, moving = null;
    if (clip && clip.text === text) {
      const from = clip, request = activeRequest, version = documentVersion;
      const current = () => request === activeRequest && from === clip && version === documentVersion;
      const original = await call('wb_copy',from.sheet,from.r1,from.c1,from.r2,from.c2);
      if (!current()) return;
      if (copiedRows(original.text,from.rowMask) === copiedRows(from.engineText,from.rowMask)) {
        const coordinates = [from.sheet,from.r1,from.c1,from.r2,from.c2,sheet,b.r1,b.c1,b.r2,b.c2];
        const visibleMove=from.cut && destinationRows ? coordinates.slice(0,9) : null;
        commitCopy = async () => {
          if (!current()) return;
          if (recorder!==entryRecorder) return say('Recording mode changed. Paste again.',true);
          if (recorder!==null) return run('Recorded copy',()=>recordCopy(recorder,coordinates,from.rowMask));
          const result = await run(from.cut ? 'Moved' : 'Pasted', () =>
            visibleMove ? send('wb_visible_move',new Uint8Array(),2,...visibleMove) : from.rowMask
            ? send('wb_copy_masked_cells', enc.encode(from.rowMask), ...coordinates)
            : call('wb_copy_cells', ...coordinates, from.cut ? 1 : 0));
          if (result >= 0 && from.cut && clip === from) forgetTransfer();
        };
        if (!display?.hasValidation && !Object.keys(info.validations || {}).length) return commitCopy();
        const sourceHeight = from.rowMask ? from.rowMask.replaceAll('0','').length : from.r2-from.r1+1;
        const sourceWidth = from.c2-from.c1+1;
        const h = b.r2-b.r1+1, w = b.c2-b.c1+1;
        const height = destinationRows?.length ?? (from.cut || h%sourceHeight ? sourceHeight : h);
        const width = from.cut || w%sourceWidth ? sourceWidth : w;
        if (height*width>100000) return say('Choose a smaller range to check validation.',true);
        let checked = false;
        for (let i=0; !checked && i<height; i++) for (let c=b.c1; c<b.c1+width; c++) {
          const r=destinationRows ? destinationRows[i] : b.r1+i;
          const rule=cellDetails(r,c).validation;
          if (rule?.stop || rule?.advice) { checked=true; break; }
        }
        if (!checked) return commitCopy();
        if (from.cut) moving=visibleMove || coordinates.slice(0,8);
        // Project exactly the same visible source rows as the commit. The
        // row mask belongs to the original copy, even after a filter change.
        const projection = visibleMove ? await send('wb_visible_move',new Uint8Array(),0,...visibleMove)
          : moving ? await call('wb_move_inputs',...moving) : from.rowMask
          ? await send('wb_masked_inputs',enc.encode(from.rowMask),...coordinates)
          : await call('wb_copy_inputs',...coordinates);
        if (!current()) return;
        if (projection.result<0) return say(projection.text,true);
        text = projection.text;
        inputs = text.split('\n');
        if (inputs.length!==height || inputs.some(line=>line.split('\t').length!==width)) {
          return say('The entire transfer could not be checked. Nothing was pasted.',true);
        }
      } else if (from.cut) {
        return say('The source changed. Cut the cells again.',true);
      }
    }
    if (destinationRows && !commitCopy) {
      const lines=inputs;
      const cells=lines.reduce((sum,line)=>sum+line.split('\t').length,0);
      const repetitions=destinationRows.length/lines.length;
      if (!Number.isInteger(repetitions) || cells*repetitions>100000 || text.length*repetitions>16*1024*1024)
        return say('Choose a smaller visible range with room for complete blocks.',true);
      inputs=destinationRows.map((_,i)=>lines[i%lines.length]);
    }
    if (!await validateTransfer(text,inputs,b,destinationRows,moving)) return;
    if (commitCopy) return commitCopy();
    if (recorder!==entryRecorder || pasteVersion!==documentVersion || pasteOwner!==sheet) {
      return say('The workbook or recording mode changed. Paste again.',true);
    }
    if (recorder!==null) {
      const now=new Date();
      const stamp=new Date(now.getTime()-now.getTimezoneOffset()*60000).toISOString().slice(0,19);
      const data=enc.encode([recorder,stamp,text].join('\0'));
      return run('Recorded paste',()=>send('wb_record_paste',data,sheet,b.r1,b.c1,destinationRows?b.r2+1:0));
    }
    if (destinationRows) return run('Pasted into visible rows', () =>
      send('wb_paste_visible',enc.encode(text),sheet,b.r1,b.c1,b.r2));
    run('Pasted', () => send('wb_paste', enc.encode(text), sheet, b.r1, b.c1));
  });

  // Recovery is explicitly enabled per document. Each session owns a distinct
  // key so a second tab cannot replace a previous workbook's snapshot.
  const recoveryDialog = $('recoveryDialog');
  let recoveryKey=null, recoveryTimer=0, savedAt='', recoveryRevision=0, pendingSnapshot=Promise.resolve();
  function recoveryStore(mode, op) {
    return new Promise((resolve,reject)=>{
      const open=indexedDB.open('HartOfficeCalcRecovery',1);
      open.onupgradeneeded=()=>open.result.createObjectStore('copies',{keyPath:'key'});
      open.onerror=()=>reject(open.error);
      open.onblocked=()=>reject(new Error('Local storage is busy. Close other recovery windows.'));
      open.onsuccess=()=>{
        const db=open.result;
        try {
          const tx=db.transaction('copies',mode);
          const request=op(tx.objectStore('copies'));
          tx.oncomplete=()=>{ db.close();resolve(request.result); };
          tx.onabort=()=>{ db.close();reject(tx.error || new Error('Recovery storage failed.')); };
        } catch(error) { db.close();reject(error); }
      };
    });
  }
  function stopRecovery() {
    recoveryKey=null;
    savedAt='';
    recoveryRevision++;
    clearTimeout(recoveryTimer);
    $('recover').textContent='Recovery…';
    $('recover').title='Browse local recovery copies';
  }
  function recoverySnapshot(now=false) {
    if (!recoveryKey) return;
    const key=recoveryKey, rev=++recoveryRevision, version=documentVersion;
    clearTimeout(recoveryTimer);
    $('recover').textContent='Saving…';
    function snapshot() {
      const current=()=>key===recoveryKey && version===documentVersion && rev===recoveryRevision;
      pendingSnapshot=pendingSnapshot.then(async()=>{
        if (!current()) return;
        const {result,text,bytes}=await call('wb_save');
        if (!current()) return;
        if (!result || !bytes) throw new Error(text || 'Unable to create a recovery copy.');
        const when=Date.now();
        await recoveryStore('readwrite',store=>store.put({key,when,name:fileName,bytes}));
        if (!current()) return;
        savedAt=new Date(when).toLocaleTimeString();
        $('recover').textContent='Copy saved';
        $('recover').title='Local recovery copy at '+savedAt;
        if (recoveryDialog.open) await showCopies();
      }).catch(error=>{
        if (!current()) return;
        $('recover').textContent='Retry…';
        $('recoveryStatus').textContent=error.message;
        say('Could not save a local recovery copy. Save your workbook. '+error.message,true);
      });
      return pendingSnapshot;
    }
    if (now) return snapshot();
    recoveryTimer=setTimeout(snapshot,1100);
  }
  function recoveryButtons() {
    $('enableRecovery').textContent=recoveryKey?'Update copy now':'Enable for this workbook';
    $('stopRecovery').hidden=!recoveryKey;
    $('recoveryStatus').textContent=recoveryKey ? savedAt ? 'Last copy at '+savedAt+'.' : 'Preparing the first copy…'
      : 'Automatic recovery is off for this workbook.';
  }
  async function showCopies() {
    recoveryButtons();
    const list=$('recoveryList');
    const keys=await recoveryStore('readonly',store=>store.getAllKeys());
    if (!recoveryDialog.open) return;
    list.replaceChildren();
    if (!keys.length) list.textContent='No recovery copies in this browser.';
    for (const key of keys.reverse()) {
      const record=await recoveryStore('readonly',store=>store.get(key));
      if (!record || !recoveryDialog.open) continue;
      const row=document.createElement('li'), title=document.createElement('span');
      title.textContent=record.name+' · '+new Date(record.when).toLocaleString()+(key===recoveryKey?' · current':'');
      const restore=document.createElement('button'), remove=document.createElement('button');
      const download=document.createElement('button');
      restore.textContent='Restore';
      remove.textContent='Delete';
      download.textContent='Download';
      download.onclick=async()=>{
        download.disabled=true;
        try {
          const copy=await recoveryStore('readonly',store=>store.get(key));
          if (!recoveryDialog.open || !download.isConnected) return;
          if (!copy) {
            await showCopies();
            $('recoveryStatus').textContent='That recovery copy is no longer available.';
            return;
          }
          const link=document.createElement('a');
          link.download=copy.name.replace(/\.ods$/i,'')+' recovered.ods';
          link.href=URL.createObjectURL(new Blob([copy.bytes],{type:MIME}));
          link.click();
          setTimeout(()=>URL.revokeObjectURL(link.href),30000);
          $('recoveryStatus').textContent=link.download+' sent to Downloads. Your open workbook is unchanged.';
        } catch (error) {
          if (recoveryDialog.open) $('recoveryStatus').textContent='Download failed. '+error.message;
        } finally {
          download.disabled=false;
        }
      };
      restore.onclick=async()=>{
        if (restore.textContent==='Restore') {
          restore.textContent='Confirm restore';
          $('recoveryStatus').textContent='Restore replaces the current view. Save any other work first.';
          return;
        }
        const version=documentVersion;
        restore.disabled=true;
        try {
          const copy=await recoveryStore('readonly',store=>store.get(key));
          if (version!==documentVersion || !recoveryDialog.open || !restore.isConnected) return;
          if (!copy) { await showCopies();return; }
          recoveryDialog.close();
          const name=copy.name.replace(/\.ods$/i,'')+' recovered.ods';
          await openFile(new File([copy.bytes],name,{type:MIME}),false);
        } catch (error) {
          if (version===documentVersion && recoveryDialog.open)
            $('recoveryStatus').textContent='Could not restore this copy. '+error.message;
        } finally {
          restore.disabled=false;
        }
      };
      remove.onclick=async()=>{
        if (remove.textContent==='Delete') { remove.textContent='Confirm delete';return; }
        if (key===recoveryKey) stopRecovery();
        await pendingSnapshot;
        await recoveryStore('readwrite',store=>store.delete(key));
        await showCopies();
      };
      row.append(title,restore,download,remove);
      list.append(row);
    }
  }
  $('recover').onclick=async()=>{
    await finishEdit();
    recoveryDialog.showModal();
    try { await showCopies(); } catch(error) { $('recoveryStatus').textContent='Local storage unavailable. '+error.message; }
  };
  $('enableRecovery').onclick=async()=>{
    if (!recoveryKey) recoveryKey=Date.now()+'-'+Array.from(crypto.getRandomValues(new Uint32Array(3))).join('-');
    recoveryButtons();
    await recoverySnapshot(true);
  };
  $('stopRecovery').onclick=()=>{ stopRecovery();showCopies(); };
  $('recoveryClose').onclick=()=>recoveryDialog.close();
  recoveryDialog.onclose=()=>{ $('recoveryList').replaceChildren(); if (!editing && document.activeElement!==nameBox) scroller.focus(); };

  // Compare values and optional formula text in the selection, never live
  // references between documents. A separate engine owns the historic file.
  let stopComparison=null;
  async function compareVersion(bytes,title,current,xlsx=false) {
    const owner=sheet, area=box(), name=info.sheets[owner].name;
    const height=area.r2-area.r1+1, width=area.c2-area.c1+1;
    const notice=$('versionsNote'), table=$('versionDiff');
    if (height*width>10000) throw new Error('Select up to 10,000 cells to compare.');
    if (info.sheets[owner].protected) throw new Error('Comparison is unavailable on a protected sheet.');
    const include=$('compareFormulas').checked;
    const oldEngine=await connectEngine(workbookEngineBytes,()=>{});
    function close() {
      oldEngine.dispose?.();
      if (stopComparison===close) stopComparison=null;
    }
    if (!current()) { close();return; }
    stopComparison=close;
    const oldCall=(name,...args)=>oldEngine({name,args});
    try {
      const opened=await oldEngine({name:xlsx?'wb_load_xlsx':'wb_load',args:[],input:bytes});
      if (!current()) return;
      if (!opened.result) throw new Error(opened.text || 'The stored workbook cannot be read.');
      const historic=JSON.parse((await oldCall('wb_info')).text);
      const index=historic.sheets.findIndex(item=>item.name===name && visibleTab(item));
      if (index<0) throw new Error('No visible sheet with this name in the other workbook.');
      if (historic.sheets[index].protected) throw new Error('The other sheet is protected.');
      if (!current()) return;
      const [prior,now]=[new Map(),new Map()];
      async function expressions(request,source) {
        const result=new Map();
        if (!include) return result;
        const reply=await request('wb_compare_formulas',source,area.r1,area.c1,height,width);
        if (reply.result<0) throw new Error(reply.text);
        for (const line of reply.text.split('\n')) {
          if (!line) continue;
          const [r,c,formula]=line.split('\t');
          result.set(Number(r)*MAX_COL+Number(c),JSON.parse(formula));
        }
        if (result.size!==reply.result) throw new Error('Formula details are incomplete. Try a smaller range.');
        return result;
      }
      const [oldText,newText]=await Promise.all([expressions(oldCall,index),expressions(call,owner)]);
      if (!current()) return;
      await Promise.all([
        screenCells(index,area.r1,area.c1,height,width,prior,true,oldCall),
        screenCells(owner,area.r1,area.c1,height,width,now,true)
      ]);
      if (!current()) return;
      const content=cell=>cell ? (cell.raw!==''?cell.raw:cell.text) : 'Blank';
      const body=table.tBodies[0];
      body.replaceChildren();
      let count=0;
      for (let r=area.r1;r<=area.r2;r++) for (let c=area.c1;c<=area.c2;c++) {
        const key=r*MAX_COL+c, before=prior.get(key), after=now.get(key);
        const oldFormula=oldText.get(key), newFormula=newText.get(key);
        if (before?.kind===after?.kind && content(before)===content(after) && oldFormula===newFormula) continue;
        if (++count>200) continue;
        const row=body.insertRow(), address=document.createElement('th');
        address.scope='row';
        const target=document.createElement('button');
        target.type='button';
        target.textContent=cellLabel(r,c);
        target.title='Show '+target.textContent+' in the current workbook';
        target.dataset.row=String(r);
        target.dataset.column=String(c);
        address.append(target);
        row.append(address);
        for (const [cell,formula] of [[before,oldFormula],[after,newFormula]]) {
          const td=row.insertCell();
          td.textContent=content(cell);
          if (!cell) td.className='absent';
          if (cell && before?.kind!==after?.kind && content(before)===content(after)) {
            const kind={n:'number',b:'logical',t:'text',e:'error'}[cell.kind];
            td.append(' ('+kind+')');
          }
          if (include && (oldFormula!==undefined || newFormula!==undefined)) {
            const expression=document.createElement('div');
            expression.textContent=formula ?? (cell?'Constant':'No formula');
            td.append(expression);
          }
        }
      }
      table.caption.textContent=name+' · '+cellLabel(area.r1,area.c1)+':'+cellLabel(area.r2,area.c2);
      $('versionBefore').textContent=title;
      table.hidden=!count;
      notice.textContent=(count ? int(count)+(count===1?' difference':' differences') : include?'No value or formula differences':'No value differences')+
        ' in '+int(width*height)+' cells.'+(count>200?' Showing the first 200.':'')+
        (include?' Values and formula text. Formatting is not compared.':' Values only. Formulas and formatting are not compared.');
    } finally {
      close();
    }
  }

  // Inspect only the source package, without changing the open workbook.
  const versionsDialog=$('versionsDialog'), versionsList=$('versionsList');
  $('versionDiff').onclick=async event=>{
    const target=event.target.closest('button[data-row][data-column]');
    if (!target || !versionsDialog.open || $('versionDiff').hidden) return;
    const r=Number(target.dataset.row),c=Number(target.dataset.column);
    if (!W(c) || !rowHeight(r)) {
      $('versionsNote').textContent='This cell is hidden in the current view. Show its row or column first.';
      return;
    }
    const source=sheet,version=documentVersion;
    versionsDialog.close();
    if (markedSheets.size>1) await activateSheet(source);
    if (source!==sheet || version!==documentVersion) return;
    await jumpToName({source,r,c,height:1,width:1});
  };
  let versionRequest=0;
  let versionNotice='';
  function showVersionCount(index) {
    const button=$('versions');
    versionNotice='';
    button.textContent='Versions…';
    button.title='View stored versions or compare selected values';
    if (!index) return;
    try {
      if (!index.result && index.text==='No stored versions in this workbook.') return;
      if (!index.result) throw new Error(index.text);
      const count=readVersions(index.bytes).length;
      if (!count) return;
      button.textContent='Versions ('+int(count)+')…';
      versionNotice='Saved copies can include earlier versions. Check the history before sharing.';
    } catch {
      button.textContent='Versions (?)…';
      versionNotice='The version list could not be checked. Earlier content may be present.';
    }
    button.title=versionNotice;
  }
  const versionNamespace='http://openoffice.org/2001/versions-list';
  function readVersions(bytes) {
    const xml=new TextDecoder('utf-8',{fatal:true}).decode(bytes);
    if (/<!(DOCTYPE|ENTITY)/i.test(xml)) throw new Error('Unsupported declarations in the version list.');
    const parsed=new DOMParser().parseFromString(xml,'application/xml');
    const root=parsed.documentElement;
    if (root.localName!=='version-list' || root.namespaceURI!==versionNamespace ||
        parsed.querySelector('parsererror')) throw new Error('This version list cannot be read.');
    const rows=[],seen=new Set();
    for (const node of root.children) {
      if (node.namespaceURI!==versionNamespace || node.localName!=='version-entry') continue;
      if (rows.length>=1000) throw new Error('This file has more than 1,000 versions.');
      const attr=name=>node.getAttributeNS(versionNamespace,name) || '';
      const title=attr('title');
      const match=/^Version([1-9][0-9]{0,9})$/.exec(title);
      if (!match || Number(match[1])>4294967295 || seen.has(title))
        throw new Error('This version list contains an unsupported or repeated identifier.');
      seen.add(title);
      rows.push({title,number:Number(match[1]),comment:attr('comment'),creator:attr('creator'),
        date:node.getAttributeNS('http://purl.org/dc/elements/1.1/','date-time') || ''});
    }
    return rows.reverse();
  }
  $('versions').onclick=async()=>{
    await finishEdit();
    if (editing || !info || versionsDialog.open) return;
    const notice=$('versionsNote'), details=$('versionDetails'), open=$('versionOpen');
    const download=$('versionDownload'), compare=$('versionCompare');
    const version=documentVersion, request=++versionRequest;
    const current=()=>versionsDialog.open && version===documentVersion && request===versionRequest;
    const choose=$('compareFile'), picker=$('otherVersionFile');
    const latest=$('versionCurrent'), exclude=$('versionExclude');
    exclude.hidden=true;
    const form=$('storeVersionForm'), create=$('versionCreate'), status=$('versionCreateStatus');
    $('storeVersion').open=false;
    $('storeVersion').hidden=!!readOnlyFile;
    form.reset();
    status.textContent='';
    create.disabled=false;
    form.onsubmit=async event=>{
      event.preventDefault();
      if (!current() || readOnlyFile || create.disabled) return;
      if (choose.disabled) { status.textContent='Wait for the current operation to finish.';return; }
      const now=new Date();
      const stamp=new Date(now.getTime()-now.getTimezoneOffset()*60000).toISOString().slice(0,19);
      const fields=[$('versionAuthor').value,$('versionComment').value,stamp];
      const noHistory=versionsList.disabled;
      create.disabled=latest.disabled=choose.disabled=versionsList.disabled=open.disabled=download.disabled=compare.disabled=true;
      status.textContent='Preparing the versioned workbook…';
      try {
        const copy=await send('wb_versioned_copy',enc.encode(fields.join('\0')));
        if (!current()) return;
        if (!copy.result) { status.textContent=copy.text;return; }
        const link=document.createElement('a');
        link.download=fileName.replace(/\.ods$/i,'')+'-versioned.ods';
        link.href=URL.createObjectURL(new Blob([copy.bytes],{type:MIME}));
        link.click();
        setTimeout(()=>URL.revokeObjectURL(link.href),30000);
        status.textContent=link.download+' sent to Downloads. Open that file to see the new version.';
      } catch (error) {
        if (current()) status.textContent=error.message;
      } finally {
        if (current()) {
          choose.disabled=create.disabled=false;
          latest.disabled=versionsList.disabled=open.disabled=download.disabled=compare.disabled=noHistory;
        }
      }
    };
    $('currentCopyOptions').hidden=true;
    latest.disabled=true;
    latest.onclick=exclude.onclick=async event=>{
      if (!current() || latest.disabled || choose.disabled) return;
      const omitOne=event.currentTarget===exclude;
      const number=Number(versionsList.value);
      if (omitOne && (!number || exclude.hidden || readOnlyFile)) return;
      exclude.disabled=latest.disabled=choose.disabled=versionsList.disabled=open.disabled=download.disabled=compare.disabled=true;
      const label=omitOne?'Version'+number:'stored versions';
      notice.textContent='Preparing the current workbook without '+label+'…';
      try {
        const copy=omitOne?await call('wb_exclude_version',number):await call('wb_current_copy');
        if (!current()) return;
        if (!copy.result) { notice.textContent=copy.text;return; }
        const link=document.createElement('a');
        const suffix=omitOne?'-without-Version'+number:'-current';
        link.download=fileName.replace(/\.ods$/i,'')+suffix+'.ods';
        link.href=URL.createObjectURL(new Blob([copy.bytes],{type:MIME}));
        link.click();
        setTimeout(()=>URL.revokeObjectURL(link.href),30000);
        notice.textContent=link.download+' sent to Downloads without '+label+'. The original history is unchanged.';
      } catch (error) {
        if (current()) notice.textContent=error.message;
      } finally {
        if (current()) exclude.disabled=latest.disabled=choose.disabled=versionsList.disabled=open.disabled=download.disabled=compare.disabled=false;
      }
    };
    const mode=$('compareFormulas');
    mode.checked=false;
    const updateMode=()=>{
      $('compareAddress').textContent=info.sheets[sheet].name+' · '+nameBox.value+(mode.checked?' · Values and formulas':' · Values only');
      $('versionDiff').hidden=true;
    };
    mode.onchange=()=>{
      if (choose.disabled) {mode.checked=!mode.checked;return;}
      updateMode();
      notice.textContent='Compare again using this setting.';
    };
    updateMode();
    choose.disabled=true;
    choose.onclick=()=>picker.click();
    picker.onchange=async()=>{
      const file=picker.files[0];
      picker.value='';
      if (!file || !current() || choose.disabled) return;
      $('versionDiff').hidden=true;
      if (!/\.(ods|ots|xlsx)$/i.test(file.name) || file.size>64*1024*1024) {
        notice.textContent='Choose an ODS, OTS or XLSX file up to 64 MiB.';
        return;
      }
      const noHistory=versionsList.disabled;
      choose.disabled=versionsList.disabled=open.disabled=download.disabled=compare.disabled=true;
      notice.textContent='Reading '+file.name+'…';
      try {
        const bytes=new Uint8Array(await file.arrayBuffer());
        if (current()) await compareVersion(bytes,file.name,current,/\.xlsx$/i.test(file.name));
      } catch (error) {
        if (current()) notice.textContent=error.message;
      } finally {
        if (current()) {
          choose.disabled=false;
          versionsList.disabled=open.disabled=download.disabled=compare.disabled=noHistory;
        }
      }
    };
    versionsList.replaceChildren();
    versionsList.disabled=open.disabled=download.disabled=compare.disabled=true;
    details.textContent='';
    notice.textContent='Reading the version list…';
    versionsDialog.showModal();
    try {
      const reply=await call('wb_version_part',0);
      if (!current()) return;
      if (!reply.result) { notice.textContent=reply.text;return; }
      const rows=readVersions(reply.bytes);
      if (!rows.length) { notice.textContent='No stored versions in this workbook.';return; }
      $('currentCopyOptions').hidden=false;
      latest.disabled=false;
      for (const entry of rows) {
        const label=[entry.title,entry.date.replace('T',' '),entry.creator].filter(Boolean).join(' · ');
        versionsList.add(new Option(label,String(entry.number)));
      }
      const describe=()=>{
        const entry=rows[versionsList.selectedIndex];
        exclude.hidden=!!readOnlyFile || !entry;
        exclude.disabled=!entry;
        if (entry) exclude.textContent='Download without '+entry.title;
        details.textContent=entry?.comment || 'No comment.';
        notice.textContent=rows.length+(rows.length===1?' stored version.':' stored versions.');
        $('versionDiff').hidden=true;
        compare.disabled=download.disabled=open.disabled=!entry;
      };
      versionsList.disabled=false;
      versionsList.selectedIndex=0;
      versionsList.onchange=describe;
      describe();
      versionsList.focus();
      open.onclick=download.onclick=compare.onclick=async event=>{
        const compareCells=event.currentTarget===compare;
        const keepOpen=event.currentTarget===download;
        const selected=rows[versionsList.selectedIndex];
        if (!current() || !selected || open.disabled) return;
        $('versionDiff').hidden=true;
        choose.disabled=versionsList.disabled=open.disabled=download.disabled=compare.disabled=true;
        notice.textContent='Reading '+selected.title+'…';
        try {
          const part=await call('wb_version_part',selected.number);
          if (!current()) return;
          if (!part.result) { notice.textContent=part.text;return; }
          if (compareCells) {
            await compareVersion(part.bytes,selected.title,current);
            return;
          }
          const name=fileName.replace(/\.ods$/i,'')+'-'+selected.title+'.ods';
          const file=new File([part.bytes],name,{type:MIME});
          if (keepOpen) {
            const link=document.createElement('a');
            link.download=name;
            link.href=URL.createObjectURL(file);
            link.click();
            setTimeout(()=>URL.revokeObjectURL(link.href),30000);
            notice.textContent=name+' sent to Downloads. The current workbook is unchanged.';
            return;
          }
          versionsDialog.close();
          if (!await allowReplacement('Opening '+name+' read-only') || version!==documentVersion) return;
          await replaceDocument(next=>loadFile(file,next,true));
        } catch (error) {
          if (current()) notice.textContent=error.message;
        } finally {
          if (current()) choose.disabled=versionsList.disabled=open.disabled=download.disabled=compare.disabled=false;
        }
      };
    } catch (error) {
      if (current()) notice.textContent=error.message;
    } finally {
      if (current()) choose.disabled=false;
    }
  };
  $('versionsClose').onclick=()=>versionsDialog.close();
  versionsDialog.onclose=()=>{
    if (versionsDialog.open) return;
    versionRequest++;
    stopComparison?.();
    $('otherVersionFile').onchange=$('compareFile').onclick=null;
    $('compareFormulas').onchange=null;
    $('versionCurrent').onclick=$('versionExclude').onclick=null;
    $('storeVersionForm').onsubmit=null;
    $('storeVersionForm').reset();
    $('versionDiff').hidden=true;
    $('versionDiff').tBodies[0].replaceChildren();
    versionsList.onchange=$('versionOpen').onclick=$('versionDownload').onclick=$('versionCompare').onclick=null;
    versionsList.replaceChildren();
    $('versionDetails').textContent='';
    if (!document.querySelector('dialog[open]') && !editing && document.activeElement!==nameBox) scroller.focus();
  };

  // File references live only in this tab. Never retain a writable handle
  // or opt the user in when a recovery copy is restored.
  let keepRecents=false;
  const recents=[], recentDialog=$('recentDialog'), recentList=$('recentList');
  const recentReadOnly=new WeakSet();
  function recordOpenedFile(file,view=false) {
    if (!keepRecents || !/\.(ods|ots|xlsx)$/i.test(file.name)) return;
    if (view) recentReadOnly.add(file);
    else recentReadOnly.delete(file);
    const previous=recents.indexOf(file);
    if (previous>=0) recents.splice(previous,1);
    recents.unshift(file);
    if (recents.length>5) recents.pop();
  }
  function recentSelection() {
    const file=recents[recentList.selectedIndex];
    $('recentOpen').disabled=$('recentView').disabled=$('recentRemove').disabled=!file;
    $('recentView').checked=!!file && recentReadOnly.has(file);
    $('recentClear').disabled=!recents.length;
    $('recentNote').textContent=file ? file.name+' · '+int(file.size)+' bytes · '+new Date(file.lastModified).toLocaleString() :
      keepRecents?'Open a workbook to add it here.':'This tab is not keeping a list.';
  }
  function updateRecents() {
    recentList.replaceChildren(...recents.map(file=>new Option(file.name)));
    recentList.disabled=!recents.length;
    recentList.selectedIndex=recents.length?0:-1;
    recentSelection();
  }
  $('recentFiles').onclick=async()=>{
    const version=documentVersion;
    await finishEdit();
    if (editing || version!==documentVersion) return;
    $('recentEnabled').checked=keepRecents;
    updateRecents();
    recentDialog.showModal();
    (recents.length ? recentList : $('recentEnabled')).focus();
  };
  recentList.onchange=recentSelection;
  $('recentEnabled').onchange=event=>{
    keepRecents=event.target.checked;
    if (!keepRecents) recents.length=0;
    updateRecents();
  };
  $('recentClear').onclick=()=>{recents.length=0;updateRecents();$('recentEnabled').focus();};
  $('recentRemove').onclick=()=>{
    if (recentList.selectedIndex>=0) recents.splice(recentList.selectedIndex,1);
    updateRecents();
    (recents.length ? recentList : $('recentEnabled')).focus();
  };
  $('recentCancel').onclick=()=>recentDialog.close();
  recentDialog.onclose=()=>{recentList.replaceChildren();$('recentNote').textContent='';};
  const recentConfirm=$('recentConfirm');
  $('recentKeep').onclick=()=>recentConfirm.close();
  $('recentOpen').onclick=()=>{
    const file=recents[recentList.selectedIndex], version=documentVersion;
    if (!file) return;
    const view=$('recentView').checked;
    $('recentWarning').textContent='Opening '+file.name+(view?' read-only':' for editing')+' replaces '+fileName+
      ' and discards unsaved changes and undo history. Save your changes first if you need them.';
    $('recentReplace').onclick=async()=>{
      if (version!==documentVersion || !recentConfirm.open || !recents.includes(file)) return;
      recentConfirm.close();
      recentDialog.close();
      await openFile(file,true,true,view);
    };
    recentConfirm.showModal();
  };
  recentConfirm.onclose=()=>{$('recentReplace').onclick=null;$('recentWarning').textContent='';};

  let reloadSource=null;
  let templateName='';
  function templateMode(name='') {
    templateName=name;
    $('templateWorkbook').hidden=!name;
    $('save').textContent=name?'Save OTS':'Save';
    $('saveAs').title=name?'Save as a new OTS template (Ctrl+Shift+S)':'Save as a new ODS file (Ctrl+Shift+S)';
  }
  function rememberSource(file,handle=null,download=false) {
    reloadSource=file || handle ? {file,handle,download} : null;
    $('reloadFile').disabled=!reloadSource;
  }
  async function reset(name, viewFile=null) {
    templateMode();
    savedRevision=(await call('wb_revision')).result;
    downloadedRevision=null;
    updateLeaveWarning();
    setReadOnly(viewFile);
    setEntryRecorder(null);
    $('entryAuthor').value='';
    $('reviewMarks').checked=true;
    revealForViewing=false;
    scroller.dataset.bars='both';
    showVersionCount(null);
    repeatableFormat=null;
    lastSearch = null;
    stopPainting();
    setExtendMode(false,false);
    sheetViews.clear();
    setBars('both');
    setHeadings(true);
    showPageBreaks=false;
    highlightValues=false;
    displayExpressions(false);
    if (!traceBar.hidden) traceHide();
    zoomSheet(100, false);
    clearTimeout(speechTimer);
    spokenSheet = undefined;
    openingCell = true;
    $('gridFeedback').textContent = '';
    $('cellSpeech').textContent = '';
    stopRecovery();
    fileName = name;
    fileHandle = null;
    rememberSource(null);
    forgetTransfer();
    markInvalid = false;
    markInputs=false;
    $('markInputs').setAttribute('aria-pressed','false');
    invalidRanges.clear();
    $('markInvalid').setAttribute('aria-pressed', 'false');
    widths.clear();
    widthSheet = -1;
    sheet = 0;
    markedSheets=new Set([0]);
    top = left = 0;
    sel = { r: 0, c: 0, r2: 0, c2: 0 };
    await refresh();
    scroller.focus();
  }

  $('caseText').onclick=async()=>{
    await finishEdit();
    if (editing || !info) return;
    const dialog=$('caseDialog'), apply=$('caseApply'), mode=$('caseMode');
    const summary=$('caseSummary'), table=$('casePreview'), issue=$('caseIssue');
    const b=box(), owner=sheet, version=documentVersion, request=activeRequest;
    const current=()=>owner===sheet && version===documentVersion && request===activeRequest && !editing;
    let sequence=0, proposal;
    async function update() {
      const id=++sequence;
      const args=[owner,b.r1,b.c1,b.r2,b.c2,Number(mode.value)];
      apply.disabled=true;
      proposal=null;
      table.replaceChildren();
      summary.textContent=issue.textContent='';
      const result=await send('wb_case_preview',new Uint8Array(),...args);
      if (id!==sequence || !dialog.open || !current()) return;
      if (result.result<0) { issue.textContent=result.text; return; }
      const records=JSON.parse(result.text);
      if (!records.length) { summary.textContent='No text would change in '+nameBox.value+'.'; return; }
      summary.textContent=nameBox.value+' · '+int(records.length)+' changed cell'+(records.length===1?'':'s')+
        (records.length>6?' · First six shown.':'');
      for (const [r,c,text] of records.slice(0,6)) {
        const row=table.insertRow(), heading=document.createElement('th');
        heading.scope='row';
        heading.textContent=cellLabel(r,c);
        row.append(heading);
        row.insertCell().textContent=text.length>150?text.slice(0,150)+'…':text;
      }
      proposal={args,records};
      apply.disabled=false;
    }
    mode.value='0';
    mode.onchange=update;
    $('caseCancel').onclick=()=>dialog.close();
    dialog.onclose=()=>{ sequence++; if (document.activeElement===$('caseText')) scroller.focus(); };
    $('caseForm').onsubmit=async event=>{
      event.preventDefault();
      if (!current() || !proposal || apply.disabled) return;
      apply.disabled=true;
      const {args,records}=proposal;
      dialog.close();
      const special={records,test:payload=>send('wb_case_preview',enc.encode(payload),...args)};
      if (!await validateTransfer('',records,b,null,null,special,'Change case') || !current()) return;
      const result=await call('wb_change_case',...args);
      if (result.result<0) return say(result.text,true);
      await refresh();
      say('Changed case in '+int(result.result)+' cell'+(result.result===1?'':'s')+'.');
    };
    dialog.showModal();
    mode.focus();
    await update();
  };

  $('splitColumn').onclick = async () => {
    await finishEdit();
    if (editing || !info) return;
    const owner=sheet, version=documentVersion, request=activeRequest, b=box();
    if (b.c1!==b.c2) return say('Select a single column of text to split.',true);
    const current=()=>owner===sheet && version===documentVersion && request===activeRequest && !editing;
    const dialog=$('splitDialog'), apply=$('splitApply'), preview=$('splitPreview');
    const separator=$('splitSeparator'), types=$('splitTypes'), issue=$('splitIssue');
    const cuts=$('fixedPositions');
    const choices=new Map();
    let token=0, prepared, offset=0;
    function settings() {
      const key=separator.value;
      if (!choices.has(key)) choices.set(key,[]);
      return choices.get(key);
    }
    function prepare(project=true) {
      const modes=Array.from(settings(),v=>v||'.').join('');
      return send('wb_split_fields',enc.encode(modes+'\0'+cuts.value),owner,b.r1,b.c1,b.r2,
        separator.value==='fixed'?0:Number(separator.value),Number(types.value),Number(project));
    }
    async function update(focusField) {
      const id=++token;
      apply.disabled=true;
      prepared=null;
      issue.textContent=$('splitSize').textContent='';
      preview.replaceChildren();
      $('fieldPages').hidden=true;
      $('fixedControls').hidden=separator.value!=='fixed';
      const sample=await prepare(false);
      if (token!==id || !dialog.open || !current()) return;
      if (sample.result<0) { issue.textContent=sample.text; return; }
      const rows=sample.text.split('\n').map(line=>line.split('\t')), columns=rows[0].length;
      const modes=settings();
      if (offset>=columns) offset=0;
      const limit=Math.min(columns,offset+12);
      $('fieldPages').hidden=columns<=12;
      $('fieldsShowing').textContent=(offset+1)+'–'+limit+' of '+columns;
      $('fieldsPrev').disabled=offset===0;
      $('fieldsNext').disabled=limit===columns;
      const heading=preview.insertRow();
      let restore;
      for (let n=offset;n<limit;n++) {
        const th=document.createElement('th'), select=document.createElement('select');
        th.scope='col';
        th.textContent='Field '+(n+1);
        select.setAttribute('aria-label','Type of field '+(n+1));
        for (const [value,title] of [['.','Default'],['n','Auto'],['t','Text'],['-','Skip']])
          select.add(new Option(title,value));
        select.value=modes[n]||'.';
        select.onchange=()=>{ modes[n]=select.value; update(n); };
        if (n===focusField) restore=select;
        th.append(select);
        heading.append(th);
      }
      for (const values of rows) {
        const row=preview.insertRow();
        for (let n=offset;n<limit;n++) {
          const cell=row.insertCell();
          if (modes[n]==='-') cell.className='skip-field';
          cell.textContent=values[n].replace(/^'/,'').slice(0,120);
        }
      }
      restore?.focus();
      const reply=await prepare();
      if (token!==id || !dialog.open || !current()) return;
      if (reply.result<0) { issue.textContent=reply.text; return; }
      const lines=reply.text.split('\n'), width=lines[0].split('\t').length;
      const end=cellLabel(b.r2,b.c1+width-1);
      $('splitSize').textContent=cellLabel(b.r1,b.c1)+':'+end+' · '+int(lines.length)+' rows · '+
        int(width)+' columns. Preview shows up to 8 rows and 12 fields at a time.';
      prepared={text:reply.text,lines,width};
      apply.disabled=false;
    }
    $('fieldsPrev').onclick=()=>{ offset-=12; update(offset); };
    $('fieldsNext').onclick=()=>{ offset+=12; update(offset); };
    separator.value='44';
    types.value='0';
    cuts.value='';
    cuts.oninput=separator.onchange=()=>{offset=0; update();};
    types.onchange=()=>update();
    $('splitRange').textContent='Source '+nameBox.value+'. The first kept field replaces the source text.';
    $('splitCancel').onclick=()=>dialog.close();
    dialog.onclose=()=>{ token++; if (document.activeElement===$('splitColumn')) scroller.focus(); };
    $('splitForm').onsubmit=async event=>{
      event.preventDefault();
      if (!prepared || !current() || apply.disabled) return;
      const proposal=prepared;
      apply.disabled=true;
      const reply=await prepare();
      if (!dialog.open || prepared!==proposal || !current()) return;
      if (reply.result<0 || reply.text!==proposal.text) { await update(); return; }
      dialog.close();
      const {text,lines,width}=proposal;
      const dest={...b,c2:b.c1+width-1};
      if (!await validateTransfer(text,lines,dest,null,null,null,'Split') || !current()) return;
      const result=await run('Split text into '+width+(width===1?' column':' columns'),
        ()=>send('wb_paste_exact',enc.encode(text),owner,b.r1,b.c1));
      if (result>=0 && owner===sheet && version===documentVersion) selectBlock(b.r1,b.c1,b.r2,dest.c2);
    };
    dialog.showModal();
    separator.focus();
    await update();
  };

  async function openDelimited(file) {
    if (file.size > 32 * 1024 * 1024) return say('Choose a delimited file of 32 MiB or less.', true);
    const dialog = $('textImport'), separator = $('textSeparator'), encoding = $('textEncoding');
    const first = $('textStart'), preview = $('textPreview'), submit = $('textOpen');
    const version = documentVersion, bytes = new Uint8Array(await file.arrayBuffer());
    if (version !== documentVersion) return;
    const sample = new TextDecoder().decode(bytes.slice(0, 8192)).split(/\r?\n/).slice(0, 6).join('\n');
    const choices = [',', ';', '\t', '|'];
    const counts = choices.map(c => sample.replace(/"(?:[^"]|"")*"/g, '').split(c).length - 1);
    separator.value = String(/\.tsv$/i.test(file.name) ? 9 : choices[counts.indexOf(Math.max(...counts))].charCodeAt(0));
    encoding.value = 'utf-8';
    first.value = '1';
    $('textFile').textContent = file.name;
    let source, request = 0, modes = [], shape;
    const show = async () => {
      const id = ++request;
      submit.disabled = true;
      preview.replaceChildren();
      $('textError').textContent = $('textSize').textContent = '';
      try {
        source = new TextDecoder(encoding.value, { fatal: true }).decode(bytes);
        const reply = await send('wb_text_preview', enc.encode(source), Number(separator.value));
        if (request !== id || !dialog.open) return;
        if (reply.result < 0) throw new Error(reply.text);
        shape = JSON.parse(reply.text);
        first.max = String(shape.rows);
        modes = Array(shape.cols).fill('n');
        const headings = document.createElement('tr');
        for (let i = 0; i < Math.min(12, shape.cols); i++) {
          const cell = document.createElement('th'), select = document.createElement('select');
          select.setAttribute('aria-label', 'Column ' + colName(i));
          for (const [label, key] of [['Auto', 'n'], ['Text', 't'], ['Skip', '-']]) select.add(new Option(label, key));
          select.onchange = () => { modes[i] = select.value; };
          cell.append(select);
          headings.append(cell);
        }
        preview.append(headings);
        for (const row of shape.sample) {
          const line = document.createElement('tr');
          for (const value of row) {
            const cell = document.createElement('td');
            cell.textContent = value;
            line.append(cell);
          }
          preview.append(line);
        }
        $('textSize').textContent = int(shape.rows) + ' rows · ' + int(shape.cols) + ' columns. Preview shows up to 8 rows and 12 columns.';
        submit.disabled = false;
      } catch (error) {
        $('textError').textContent = error instanceof TypeError ? 'Check the file encoding and try again.' : error.message;
      }
    };
    separator.onchange = encoding.onchange = show;
    $('textCancel').onclick = () => dialog.close();
    dialog.onclose = () => {
      if (dialog.open) return;
      request++;
      source = null;
      $('textForm').onsubmit = separator.onchange = encoding.onchange = null;
      preview.replaceChildren();
      // Close is queued. Respect a new selection or edit made after Cancel.
      if (!editing && (document.activeElement === document.body || document.activeElement === $('open'))) scroller.focus();
    };
    $('textForm').onsubmit = async event => {
      event.preventDefault();
      if (submit.disabled || documentVersion !== version) return;
      submit.disabled = true;
      const packet = enc.encode(modes.join('') + '\0' + source);
      const sep = Number(separator.value), skip = Number(first.value) - 1;
      const label = file.name.replace(/\.(csv|tsv|txt)$/i, '') + '.ods';
      dialog.close();
      if (!await allowReplacement('Importing '+file.name)) return;
      await replaceDocument(async current => {
        const reply = await send('wb_text_import', packet, sep, skip);
        if (current !== documentVersion) return;
        if (reply.result < 0) return say(reply.text + ' The open workbook was kept.', true);
        display = null;
        await reset(label);
        say('Imported ' + file.name + ' as ' + label + '. Formula text was kept as text.');
      });
    };
    dialog.showModal();
    await show();
  }

  // Closing ends only this tab's current document. Stored recovery copies
  // and files already written to disk are independent of that document.
  $('closeFile').onclick=async()=>{
    const version=documentVersion;
    await finishEdit();
    if (version!==documentVersion || editing) return;
    const dialog=$('closeDialog'), status=$('closeStatus');
    const keep=$('closeCancel'), saveCopy=$('closeSave'), discard=$('closeDiscard');
    const picker=!!window.showSaveFilePicker;
    $('closeNote').textContent='Closing '+fileName+' clears the workbook and undo history in this tab.'+
      (recoveryKey?' Existing recovery copies stay on this device.':'');
    status.textContent='';
    saveCopy.textContent=picker?'Save and close':'Download a copy';
    let busy=false;
    function busyState(value) {
      busy=value;
      keep.disabled=saveCopy.disabled=discard.disabled=busy;
    }
    busyState(false);
    dialog.oncancel=event=>{if (busy) event.preventDefault();};
    keep.onclick=()=>dialog.close();
    async function closeCurrent() {
      if (version!==documentVersion || !dialog.open) return;
      dialog.close();
      await replaceDocument(async current=>{
        await call('wb_new');
        if (current!==documentVersion) return;
        display=null;
        await reset('Untitled.ods');
        say('Workbook closed. New workbook ready.');
      });
    }
    discard.onclick=closeCurrent;
    saveCopy.onclick=async()=>{
      if (busy || version!==documentVersion || !dialog.open) return;
      busyState(true);
      try {
        const result=await save();
        if (version!==documentVersion || !dialog.open) return;
        if (result==='saved') await closeCurrent();
        else status.textContent=result==='download'?
          'Check the downloaded copy before closing. The workbook is still open.':
          'Save cancelled or unsuccessful. The workbook is still open.';
      } finally {
        busyState(false);
        if (dialog.open) keep.focus();
      }
    };
    dialog.showModal();
    keep.focus();
  };

  $('reloadCancel').onclick=()=>$('reloadDialog').close();
  $('reloadFile').onclick=async()=>{
    const source=reloadSource, initial=documentVersion;
    if (!source) return;
    await finishEdit();
    if (editing || source!==reloadSource || initial!==documentVersion) return;
    const dialog=$('reloadDialog');
    $('reloadSource').textContent=source.handle ?
      'Read the last saved file on this computer, '+source.handle.name :
      (source.download?'Restore the last copy sent to Downloads, ':'Restore the opened copy of ')+source.file.name;
    $('reloadForm').onsubmit=async event=>{
      event.preventDefault();
      if (!dialog.open || source!==reloadSource || initial!==documentVersion) return;
      dialog.close();
      await replaceDocument(async version=>{
        const file=source.handle?await source.handle.getFile():source.file;
        if (version!==documentVersion) return;
        if (await loadFile(file,version,false,!!templateName)) {
          if (version!==documentVersion) return;
          fileHandle=source.handle;
          rememberSource(source.file,source.handle,source.download);
        }
      });
    };
    dialog.showModal();
    $('reloadCancel').focus();
  };

  async function openFile(file, userSelected=true, confirmed=false, view=false, template=false) {
    await finishEdit();
    if (editing) return;
    if (view && !/\.(ods|ots|xlsx)$/i.test(file.name))
      return say('Choose an ODS, OTS or XLSX workbook to open read-only.',true);
    if (/\.(csv|tsv|txt)$/i.test(file.name)) return openDelimited(file);
    if (userSelected && !confirmed && !await allowReplacement('Opening '+file.name)) return;
    return replaceDocument(async version=>{
      if (!await loadFile(file,version,view,template) || version!==documentVersion) return;
      if (userSelected) recordOpenedFile(file,view);
      else {
        // Recovery supplies an in-memory snapshot, not a saved document.
        rememberSource(null);
        savedRevision=null;
        updateLeaveWarning();
      }
    });
  }

  async function loadFile(file, version, view=false, template=false) {
    say(`Opening ${file.name}\u2026`);
    const data = new Uint8Array(await file.arrayBuffer());
    if (version !== documentVersion) return;
    const t0 = performance.now();
    const xlsx = /\.xlsx$/i.test(file.name);
    const { result: ok, text: error } = await send(xlsx ? 'wb_load_xlsx' : 'wb_load', data);
    if (version !== documentVersion) return;
    const took = performance.now() - t0;
    if (!ok) {
      say(`Could not open ${file.name}. ${error} The workbook on screen is unchanged.`, true);
      return;
    }
    let loadedDisplay = null;
    const streams = await Promise.all([3, 1, 2].map(part => call('wb_display_xml', part)));
    const versionIndex=xlsx ? null : await call('wb_version_part',0);
    if (streams[0].text) {
      if (version !== documentVersion) return;
      try {
        loadedDisplay = await CalcDisplay.load(...streams.map(stream => stream.text));
      } catch (error) {
        console.warn('Could not read spreadsheet display styles', error);
      }
    }
    if (version !== documentVersion) return;
    display = loadedDisplay;
    // Preserve the bytes actually opened. A disk-backed File can become
    // unreadable if the original changes outside Calc.
    const snapshot=view?new File([data],file.name,{type:file.type,lastModified:file.lastModified}):null;
    await reset(file.name.replace(/\.(?:ots|xlsx)$/i, '.ods'),snapshot);
    if (version!==documentVersion) return;
    if(template)templateMode(file.name);
    showVersionCount(versionIndex);
    rememberSource(snapshot || file);
    const check = info.load || {};
    let note = '';
    if (check.compared) {
      note = check.differing
        ? ` ${int(check.differing)} of ${int(check.compared)} recalculated results differ from the values stored in the file.`
        : ` All ${int(check.compared)} recalculated results match the values stored in the file.`;
    }
    if (check.unsupported) note += ` ${int(check.unsupported)} formulas were not checked (unsupported features, changing values or their dependants).`;
    if (xlsx && check.replacedFormulas) {
      note += ` ${int(check.replacedFormulas)} unavailable Excel formulas were imported with their stored values where available.`;
    }
    if(template)note+=' Editing a template. Save OTS writes a template. Recovery copies use ODS.';
    else if (/\.ots$/i.test(file.name)) note += ' Save creates a separate ODS workbook.';
    if (xlsx && info.sheets.some(tab=>tab.excelVeryHidden)) {
      note += ' Excel very hidden sheets open hidden here. ODS keeps them as ordinary hidden sheets.';
    }
    if (xlsx) note += ' Save this working copy as ODS.';
    if (versionNotice) note+=' '+versionNotice;
    say(`Opened ${file.name}: ${int(info.cells)} cells and ${int(info.formulas)} formulas in ${ms(took)}.${note}`, !!check.differing);
    return true;
  }

  const calcSettingsDialog = $('calcSettingsDialog');
  function updateIterationControls() {
    const off = $('iterationMode').value === 'off';
    $('iterationSteps').disabled = off;
    $('iterationChange').disabled = off;
  }
  $('iterationMode').onchange = updateIterationControls;
  $('calcSettings').onclick = async () => {
    await finishEdit();
    $('calculationMode').value = info.manualCalculation ? 'manual' : 'auto';
    const matching = info.matching;
    $('comparisonCase').value = matching.caseSensitive ? 'sensitive' : 'ignore';
    $('criteriaScope').value = matching.wholeCell ? 'whole' : 'part';
    $('criteriaMode').querySelector('[value=wildcard]').hidden = matching.pattern !== 'wildcard';
    $('criteriaMode').value = matching.pattern;
    $('matchSettings').open = false;
    $('iterationMode').value = info.iteration ? 'on' : 'off';
    $('iterationSteps').value = info.iteration?.steps ?? 100;
    $('iterationChange').value = info.iteration?.tolerance ?? 0.001;
    updateIterationControls();
    calcSettingsDialog.showModal();
  };
  $('calcSettingsCancel').onclick = () => calcSettingsDialog.close();
  $('calcSettingsForm').onsubmit = async event => {
    event.preventDefault();
    const enabled = $('iterationMode').value === 'on';
    const steps = $('iterationSteps').valueAsNumber;
    const tolerance = $('iterationChange').valueAsNumber;
    const sensitive = $('comparisonCase').value === 'sensitive';
    const whole = $('criteriaScope').value === 'whole';
    const pattern = ['regex', 'literal', 'wildcard'].indexOf($('criteriaMode').value);
    const iterationChanged = Boolean(info.iteration) !== enabled ||
      (enabled && (steps !== info.iteration.steps || tolerance !== info.iteration.tolerance));
    const manual = $('calculationMode').value === 'manual';
    const verb = manual !== Boolean(info.manualCalculation)
      ? (manual ? 'Manual calculation enabled' : 'Automatic calculation enabled')
      : iterationChanged ? (enabled ? 'Iteration enabled' : 'Iteration disabled') : 'Calculation settings applied';
    calcSettingsDialog.close();
    await run(verb, () => call('wb_set_calculation', Number(enabled), steps,
      tolerance, Number(sensitive), Number(whole), pattern, Number(manual)));
    scroller.focus();
  };

  $('openingResults').onclick=async()=>{
    const version=documentVersion;
    await finishEdit();
    const stats=info.load;
    if (!stats?.differing || version!==documentVersion || editing) return;
    const {text}=await call('wb_opening_results');
    if (version!==documentVersion) return;
    const rows=JSON.parse(text);
    const body=$('resultTable').tBodies[0];
    body.replaceChildren();
    for (const [name,r,c,prior,actual] of rows) {
      const tr=body.insertRow();
      tr.insertCell().textContent=name;
      const heading=document.createElement('th');
      heading.scope='row';
      heading.textContent=cellLabel(r,c);
      tr.append(heading);
      tr.insertCell().textContent=prior;
      tr.insertCell().textContent=actual;
    }
    $('resultCount').textContent=int(stats.differing)+(stats.differing===1?' difference among ':' differences among ')+int(stats.compared)+
      (stats.compared===1?' comparable result. ':' comparable results. ')+int(stats.unsupported)+' excluded.';
    $('resultOmitted').textContent=rows.length<stats.differing?
      'Showing '+int(rows.length)+'. Up to 200 visible results are listed. Protected and hidden sheets are omitted.':'';
    $('resultDialog').showModal();
    $('resultDone').focus();
  };
  $('resultDone').onclick=()=>$('resultDialog').close();
  $('resultDialog').onclose=()=>$('resultTable').tBodies[0].replaceChildren();
  $('resultRecalc').onclick=()=>{
    $('resultDialog').close();
    recalculate(true);
  };

  $('documentProperties').onclick=async()=>{
    const version=documentVersion;
    await finishEdit();
    if (editing || version!==documentVersion) return;
    const dialog=$('propertiesDialog'), issue=$('propertiesIssue'), apply=$('propertiesApply');
    const fields=['documentTitle','documentSubject','documentComments','documentKeywords'].map($);
    const data=info.documentDescription;
    $('propertiesFile').textContent=fileName;
    issue.textContent=data?'':'The file uses additional metadata formatting. Edit its properties in the original application.';
    apply.disabled=!data;
    fields.forEach((field,i)=>{
      field.value=data?.[i] || '';
      field.disabled=!data;
    });
    $('propertiesForm').onsubmit=async event=>{
      event.preventDefault();
      if (apply.disabled || version!==documentVersion) return;
      const values=fields.map(field=>field.value);
      values[3]=values[3].split('\n').filter(line=>line.trim()).join('\n');
      apply.disabled=true;
      try {
        const result=await send('wb_description',enc.encode(values.join('\0')));
        if (result.result<0) throw new Error(result.text);
        dialog.close();
        if (version!==documentVersion) return;
        await refresh();
        say(result.result?'Document properties updated. Save to keep them.':'Document properties unchanged.');
        scroller.focus();
      } catch(error) { issue.textContent=error.message; }
      finally {apply.disabled=false;}
    };
    dialog.showModal();
    (data?fields[0]:$('propertiesCancel')).focus();
  };
  $('propertiesCancel').onclick=()=>$('propertiesDialog').close();

  const profileDialog = $('profileDialog');
  $('calculationProfile').onclick = async () => {
    await finishEdit();
    $('profileChoice').value = info.openOffice417 ? '417' : 'hart';
    $('profileTable').hidden=!info.tableProfile;
    $('profileCopy').hidden=!info.portableCopy;
    profileDialog.showModal();
  };
  $('profileCancel').onclick = () => profileDialog.close();
  $('profileForm').onsubmit = async event => {
    event.preventDefault();
    const native = $('profileChoice').value === '417';
    profileDialog.close();
    if (native !== Boolean(info.openOffice417)) {
      await run(native ? 'Using OpenOffice 4.1.17 calculations' : 'Using Hart Office calculations',
        () => call('wb_use_openoffice_417', Number(native)));
    }
    scroller.focus();
  };

  const compatibleDialog = $('compatibleDialog');
  $('compatibleCopy').onclick = async () => {
    await finishEdit();
    $('compatibleStatus').textContent = '';
    compatibleDialog.showModal();
  };
  $('compatibleCancel').onclick = () => compatibleDialog.close();
  $('compatibleForm').onsubmit = async event => {
    event.preventDefault();
    const button = $('compatibleDownload'), status = $('compatibleStatus');
    if (button.disabled) return;
    const version = documentVersion;
    button.disabled = true;
    status.textContent = 'Checking the recalculated copy…';
    try {
      const { result, text, bytes } = await call('wb_compatible_copy');
      if (version !== documentVersion || !compatibleDialog.open) return;
      if (!result) { status.textContent = text; return; }
      const a = document.createElement('a');
      a.href = URL.createObjectURL(new Blob([bytes], { type: MIME }));
      a.download = fileName.replace(/\.ods$/i, '') + '-openoffice.ods';
      a.click();
      setTimeout(() => URL.revokeObjectURL(a.href), 30000);
      compatibleDialog.close();
      say('Downloaded OpenOffice copy ' + a.download + '.');
    } catch (error) {
      status.textContent = error.message;
    } finally {
      button.disabled = false;
    }
  };

  // Use the same saved and edited column coordinates as the grid. An
  // inactive worksheet must not need a tab switch to carry its layout.
  function excelLook(style) {
    const fill=/^#[0-9a-f]{6}$/i.test(style.background)?parseInt(style.background.slice(1),16):null;
    const flags=Number(style.weight==='bold' || Number(style.weight)>=600)+
      2*Number(style.slant==='italic' || style.slant==='oblique')+
      (style.underline?(style.doubleUnderline?8:4):0)+16*Number(!!style.strike);
    const ink=/^#[0-9a-f]{6}$/i.test(style.foreground)?parseInt(style.foreground.slice(1),16):null;
    const face=style.family?JSON.parse('['+style.family+']')[0]:'';
    const font=face || style.size || flags || ink!==null;
    const x=({left:1,center:2,right:3,justify:4})[style.align]||0;
    const y=({top:1,middle:2,bottom:3})[style.vertical]||0;
    const flow=Number(!!style.wrap)+2*Number(!!style.shrinkToFit);
    const degrees=(Math.round(style.rotation||0)%360+360)%360;
    const angle=degrees<=90?degrees:degrees>=270?450-degrees:0;
    const aligned=x||y||flow||angle;
    const number=display.excelNumber(style.format);
    const sides=['Left','Right','Top','Bottom'].map(side=>style['border'+side]);
    const edged=sides.some(side=>side?.width>0);
    if(!font && fill===null && !aligned && !number && !edged)return null;
    let result='F,'+(fill??0xffffffff);
    if(font) {
      // Use Calc's displayed size for a partial font. Excel's Normal
      // font is separate and determines column-width units.
      const points=style.size ? Math.round(style.size*75) : 1000;
      if(/[\x00-\x1f]/.test(face))throw new Error('Unsupported characters in this font name.');
      result+='\n'+['G',points,flags,ink??0xffffffff,face||'Arial'].join(',');
    }
    if(aligned)result+='\n'+['A',x,y,flow,angle].join(',');
    if(number)result+='\nD,'+number.join(',');
    if(edged) {
      const edges=sides.flatMap(side=>{
        if(!side || !side.width)return [0,0];
        const line=side.strokes.length>1?4:side.width>=2.5?3:side.width>=1.5?2:1;
        return [line,parseInt(side.ink.slice(1),16)];
      });
      result+='\nJ,'+edges.join(',');
    }
    return result;
  }
  async function excelCellStyles(lines,version) {
    if (!display) return;
    const reply=await call('wb_excel_style_cells');
    if (!reply.result) throw new Error(reply.text);
    const data=new DataView(reply.bytes.buffer,reply.bytes.byteOffset,reply.bytes.byteLength);
    const names=new Map(), ids=new Map();
    const changes=info.sheets.map((_,index)=>info.lineOps.filter(op=>op[0]===index));
    function indexFor(name) {
      if(!names.has(name)){
        const record=excelLook(display.catalog.resolve(name));
        if(record!==null && !ids.has(record)){
          ids.set(record,ids.size);
          lines.push(record);
        }
        names.set(name,ids.get(record));
      }
      return names.get(name);
    }
    // Visit occupied cells in column order. A large repeated style requires
    // a single definition and a run per contiguous group of rows.
    let run;
    for(let offset=0;offset<data.byteLength;offset+=16) {
      if(offset && offset%262144===0) {
        await new Promise(resolve=>setTimeout(resolve,0));
        if(version!==documentVersion || !excelDialog.open) throw new Error('Workbook changed during export.');
      }
      const position=data.getUint32(offset,true),owner=data.getUint32(offset+4,true);
      const row=position%MAX_ROW,col=Math.floor(position/MAX_ROW);
      const original=data.getUint32(offset+8,true),sheetId=data.getUint32(offset+12,true);
      if (sheetId===0xffffffff) continue;
      let name=info.cellFormats?.[owner*2**32+position];
      if(!name) {
        if(owner===sheetId && original===position) {
          name=display.styleName(owner,originalIndex(row,true,true,changes[owner]),originalIndex(col,false,true,changes[owner]));
        } else {
          name=display.styleName(sheetId,original%MAX_ROW,Math.floor(original/MAX_ROW));
        }
      }
      if(!name) continue;
      const id=indexFor(name);
      if(id===undefined)continue;
      if(run && run[1]===owner && run[2]===col && run[4]===row && run[5]===id){
        run[4]++;
      } else {
        if(run) lines.push(run.join(','));
        run=['X',owner,col,row,row+1,id];
      }
    }
    if(run) lines.push(run.join(','));
    // Keep explicitly styled blanks from an opened file in rectangular
    // runs. The engine skips occupied cells and current formatting edits.
    for (const [owner,saved] of display.sheets.entries()) {
      if(!changes[owner])continue;
      for (const row of saved.rows || []) {
        if(!row.cells.length)continue;
        const y=mapSpan(row.start,row.end,true,changes[owner]);
        if(!y)continue;
        for(const cell of row.cells){
          if(!cell.style)continue;
          const id=indexFor(cell.style);
          if(id===undefined)continue;
          const x=mapSpan(cell.start,cell.end,false,changes[owner]);
          if(x)lines.push(['Z',owner,...y,...x,id].join(','));
        }
      }
    }
  }
  async function excelLayout(version) {
    const lines=[];
    await excelCellStyles(lines,version);
    if(version!==documentVersion || !excelDialog.open) throw new Error('Workbook changed during export.');
    for(let owner=0;owner<info.sheets.length;owner++) {
      const changes=info.lineOps.filter(op=>op[0]===owner);
      for (const {r1,c1,r2,c2} of savedPrintAreas(owner)) {
        lines.push(['P',owner,r1,c1,r2,c2].join(','));
      }
      const titles=printTitlesFor(owner,changes);
      const page=sheetPageSetup(owner);
      if ($('excelBands').checked) {
        const bands=sheetBands(owner);
        if (bands===null) throw new Error('Unsupported printed fields on '+info.sheets[owner].name+'. Clear Include printed headers and footers to continue.');
        bands?.forEach((text,i)=>{
          if (/[\u0000-\u001f]/.test(text)) throw new Error('Use one line in each header and footer area.');
          if (text) lines.push(['H',owner,i,text].join(','));
        });
      }
      if (page?.supported) {
        lines.push(['S',owner,['a4','letter','legal'].indexOf(page.paper),Number(page.landscape),
          ...page.margins.map(n=>Math.round(n*10)),page.scale,Number(page.across),...page.fitAxes].join(','));
      }
      if (titles.columns) lines.push(['T',owner,0,...titles.columns].join(','));
      if (titles.rows) lines.push(['T',owner,1,...titles.rows].join(','));
      // Keep the displayed manual breaks after a structural change. The
      // engine also applies explicit insertions and removals at current indexes.
      const saved=display?.sheets[owner];
      for (const rows of [true,false]) {
        const runs=rows?saved?.rowStyles:saved?.columns;
        let count=0;
        for (const run of runs||[]) {
          if (!display.pageBreakBefore(owner,run.start,rows)) continue;
          for(let p=run.start;p<run.end;p++) {
            const moved=mapSpan(p,p+1,rows,changes);
            if (!moved || !moved[0] || !printBreakBefore(owner,moved[0],rows,changes)) continue;
            if (++count>1026) throw new Error('Use at most 1,026 manual page breaks per axis.');
            lines.push(['B',owner,Number(rows),moved[0]].join(','));
          }
        }
      }
      for(let col=0;col<MAX_COL;col++) {
        const original=originalIndex(col,false,false,changes);
        const hidden=isHiddenColumn(owner,col,original);
        const width=widths.get(owner+':'+col)??display?.widthAt(owner,original);
        if (!hidden && width==null) continue;
        const pixels=width>0?Math.max(1,Math.min(8192,Math.round(width))):0;
        lines.push(['C',owner,col,pixels,Number(hidden)].join(','));
      }
      const {visibility,outlines,filter,heights,heightAt}=worksheetRows(owner,changes);
      const starts=rowBoundaries(owner,changes.filter(op=>op[1]),visibility,outlines,heights,filter);
      for (let i=0;i<starts.length;i++) {
        const row=starts[i],end=starts[i+1]??MAX_ROW;
        const base=originalIndex(row,true,true,changes);
        const size=heights.get(row)??display?.rowHeightAt(owner,base,true);
        const hidden=heightAt(row)===0;
        if (size==null && !hidden) continue;
        const h=size>0?Math.min(819200,Math.max(1,Math.round(size*100))):0;
        lines.push(['R',owner,row,end,h,Number(hidden)].join(','));
        if (lines.length>550000) throw new Error('Too many layout changes for an Excel copy. Keep the ODS file.');
      }
    }
    return enc.encode(($('excelNotes').checked?'N\n':'')+($('excelValidation').checked?'V\n':'')+lines.join('\n'));
  }

  const excelDialog = $('excelDialog');
  function excelPending() {
    const pending=!!info.calculationPending;
    $('excelPending').hidden=!pending;
    $('excelDownload').disabled=pending;
    $('excelUpdate').disabled=false;
  }
  $('excelUpdate').onclick=async()=>{
    const version=documentVersion;
    $('excelUpdate').disabled=true;
    try {
      await recalculate(false);
      if (!excelDialog.open || version!==documentVersion) return;
      excelPending();
      if (!info.calculationPending) {
        $('excelStatus').textContent=('Results updated. '+$('excelStatus').textContent).trim();
        $('excelDownload').focus();
      }
    } finally {
      if (excelDialog.open && version===documentVersion) $('excelUpdate').disabled=false;
    }
  };
  $('excelCopy').onclick = async () => {
    const version=documentVersion;
    await formatQueue;
    if(version!==documentVersion)return;
    await finishEdit();
    if (editing) return;
    excelPending();
    $('excelValues').checked = false;
    $('excelNotes').checked = false;
    $('excelBands').checked = false;
    $('excelValidation').checked = false;
    $('excelStatus').textContent = info.sheets[0]?.hiddenTab ?
      'This copy marks the first sheet as hidden. OpenOffice 4.1.17 may show it when opening the Excel file. Use ODS to keep it hidden in OpenOffice.' : '';
    if (info.structureProtected) {
      $('excelStatus').textContent+=($('excelStatus').textContent?' ':'')+
        'OpenOffice 4.1.17 may ignore the Excel workbook structure lock. Use ODS to keep the tabs protected in OpenOffice.';
    }
    excelDialog.showModal();
  };
  $('excelCancel').onclick = () => excelDialog.close();
  $('excelForm').onsubmit = async event => {
    event.preventDefault();
    const version = documentVersion, button = $('excelDownload');
    if (button.disabled || info.calculationPending) return;
    button.disabled = true;
    $('excelStatus').textContent = 'Preparing a local copy…';
    try {
      const { result, text, bytes } = await send('wb_layout_xlsx',await excelLayout(version),Number($('excelValues').checked));
      if (version !== documentVersion || !excelDialog.open) return;
      if (!result) { $('excelStatus').textContent = text; return; }
      const link = document.createElement('a');
      const type = 'application/vnd.openxmlformats-officedocument.spreadsheetml.sheet';
      link.href = URL.createObjectURL(new Blob([bytes], { type }));
      link.download = fileName.replace(/\.(ods|ots|xlsx)$/i, '') + '.xlsx';
      link.click();
      setTimeout(() => URL.revokeObjectURL(link.href), 30000);
      excelDialog.close();
      say('Downloaded Excel copy ' + link.download + '.');
    } catch (error) {
      if (version===documentVersion && excelDialog.open) $('excelStatus').textContent=error.message;
    } finally {
      button.disabled = false;
    }
  };

  $('templateWorkbook').onclick=async()=>{
    const version=documentVersion,button=$('templateWorkbook');
    if(button.disabled || !templateName || readOnlyFile)return;
    await formatQueue;
    if(version!==documentVersion)return;
    await finishEdit();
    if(editing || version!==documentVersion || !templateName || button.disabled)return;
    button.disabled=true;
    try{
      const {result,text,bytes}=await call('wb_save');
      if(version!==documentVersion)return;
      if(!result)return say('Workbook not created. '+text,true);
      const link=document.createElement('a');
      link.href=URL.createObjectURL(new Blob([bytes],{type:MIME}));
      link.download=templateName.replace(/\.ots$/i,'')+'-copy.ods';
      link.click();
      setTimeout(()=>URL.revokeObjectURL(link.href),30000);
      say('Downloaded '+link.download+'. Save OTS still targets the template. '+versionNotice);
    }catch(error){if(version===documentVersion)say(error.message,true);}
    finally{button.disabled=false;}
  };

  $('templateCopy').onclick=async()=>{
    const version=documentVersion, button=$('templateCopy');
    await finishEdit();
    if (editing || version!==documentVersion) return;
    button.disabled=true;
    try {
      const {result,text,bytes}=await call('wb_template_copy');
      if (version!==documentVersion) return;
      if (!result) return say('Template not saved. '+text,true);
      const link=document.createElement('a');
      link.href=URL.createObjectURL(new Blob([bytes],{type:MIME+'-template'}));
      link.download=fileName.replace(/\.(?:ods|ots)$/i,'')+'.ots';
      link.click();
      setTimeout(()=>URL.revokeObjectURL(link.href),30000);
      say('Downloaded '+link.download+(templateName?'. Editing the template.':'. Save still writes an ODS workbook.'));
    } catch(error) { say(error.message,true); }
    finally { button.disabled=false; }
  };

  let activeWrite=null;
  async function save(asNew=false) {
    if (readOnlyFile) return say(readOnlyNotice,true);
    const version=documentVersion;
    await formatQueue;
    if(version!==documentVersion)return;
    await finishEdit();
    if (editing || version!==documentVersion) return;
    const previous=fileHandle;
    const conflict=()=>activeWrite && (asNew || !previous || activeWrite.destination!==previous || activeWrite.waiting);
    const busy=()=>say('Save already in progress. Wait for it to finish, then save again.',true);
    if (conflict()) return busy();
    const template=!!templateName,filename=templateName||fileName;
    const mime=template?MIME+'-template':MIME;
    const { result, text, bytes: data, revision } = await call(template?'wb_template_copy':'wb_save');
    if (version !== documentVersion) return;
    if (fileHandle!==previous) return say('Not saved: the save destination changed. Please save again.',true);
    if (!result) {
      say('Not saved: ' + text, true);
      // A later replacement can prevent saving the original ODS history.
      // Keep the full error and let the user choose whether to open Review.
      if (info.changes?.some(item=>item[9]!=null)) {
        const review=document.createElement('button');
        review.type='button';
        review.textContent='Review unrecorded edits';
        review.onclick=()=>{
          if (version===documentVersion && !readOnlyFile) openReview(true);
        };
        msg.append(' ',review);
      }
      return;
    }
    const kept = versionNotice ? ' '+versionNotice :
      info.fromFile ? ' The formatting and other content of the file you opened were kept.' : '';
    let slot;
    try {
      if (window.showSaveFilePicker) {
        // The stream that closes last wins. Keep at most one queued snapshot
        // and never redirect it if the earlier write fails or the user switches files.
        if (conflict()) return busy();
        const prior=activeWrite;
        slot={destination:asNew?null:previous,waiting:!!prior};
        slot.done=new Promise(resolve=>{slot.release=resolve;});
        activeWrite=slot;
        if (prior) {
          say('Save queued. The current write will finish first.');
          await prior.done;
          slot.waiting=false;
          if (version!==documentVersion) return;
          if (fileHandle!==previous) return say('Not saved: the earlier write failed. Please save again.',true);
        }
        let destination=previous;
        if (asNew || !destination) {
          destination = await window.showSaveFilePicker({
            suggestedName: filename,
            types: [{ description: template?'OpenDocument Spreadsheet Template':'OpenDocument Spreadsheet',
              accept: { [mime]: [template?'.ots':'.ods'] } }],
          });
          if (version!==documentVersion || previous!==fileHandle) return;
        }
        if(template && !/\.ots$/i.test(destination.name)){
          say('Choose a file name ending in .ots to save a template.',true);
          return;
        }
        const out = await destination.createWritable();
        try {
          if (version!==documentVersion || previous!==fileHandle) { await out.abort?.(); return; }
          await out.write(data);
          if (version!==documentVersion || previous!==fileHandle) { await out.abort?.(); return; }
          await out.close();
        } catch (error) {
          try { await out.abort?.(); } catch { /* The stream may have already closed. */ }
          throw error;
        }
        if (version!==documentVersion || previous!==fileHandle) return;
        savedRevision=revision;
        downloadedRevision=null;
        updateLeaveWarning();
        fileHandle=destination;
        fileName = template?destination.name.replace(/\.ots$/i,'.ods'):destination.name;
        if(template)templateMode(destination.name);
        if (typeof destination.getFile==='function') rememberSource(null,destination);
        else rememberSource(new File([data],destination.name,{type:mime}),null,true);
        say(`Saved ${destination.name} (${int(data.length)} bytes) to this computer.${kept}`);
        return 'saved';
      } else {
        const a = document.createElement('a');
        const copy=new File([data],filename,{type:mime});
        a.href = URL.createObjectURL(copy);
        a.download = filename;
        a.click();
        downloadedRevision=revision;
        rememberSource(copy,null,true);
        setTimeout(() => URL.revokeObjectURL(a.href), 30000);
        say(`${filename} (${int(data.length)} bytes) was handed to the browser's downloads.${kept}`);
        return 'download';
      }
    } catch (e) {
      if (version===documentVersion && e.name !== 'AbortError') { if (!asNew) fileHandle = null; say('Not saved: ' + e.message, true); }
    } finally {
      if (slot) {
        if (activeWrite===slot) activeWrite=null;
        slot.release();
      }
    }
  }

  async function* readAnalysisRows(source, range, fullText = false, request = call, context = info) {
    const changes = (context.lineOps || []).filter(([index]) => index === source);
    const width = range.c2 - range.c1 + 1;
    for (let first = range.r1 + 1; first <= range.r2; first += 256) {
      const batch = new Map();
      const size = Math.min(256, range.r2 - first + 1);
      await screenCells(source, first, range.c1, size, width, batch, fullText, request);
      for (let r = first; r < first + size; r++) {
        yield Array.from({ length: width }, (_, index) => {
          const col = range.c1 + index;
          const cell = batch.get(r * MAX_COL + col);
          if (!cell) return { text: '', number: null };
          const style = styleAt(r, col, cell, undefined, undefined, source, changes);
          const formatted = display?.formatted(style, cell.raw, cell.kind, cell.text, context.nullDate);
          return { text: formatted?.text ?? cell.text, number: cell.raw === '' ? null : Number(cell.raw), kind: cell.kind };
        });
      }
    }
  }

  async function formattedFilterMask({ sheet: source, range, clauses, groups, join, unique }, context) {
    const matches = analysisFilter(clauses.map(([field, query, operator, caseSensitive]) => ({
      field: field < 0 ? -1 : field - range.c1, query, operator, caseSensitive,
    })), join, groups);
    if (!matches || (unique && (range.r2 - range.r1) * (range.c2 - range.c1 + 1) > 5000000)) return '';
    const probe = (name, ...args) => engine({ name, args, duringFilterRefresh: true });
    const mask = ['1'], seen = new Set();
    for await (const row of readAnalysisRows(source, range, true, probe, context)) {
      if (!matches(row)) {
        mask.push('0');
      } else if (unique) {
        const key = filterRowKey(row);
        mask.push(seen.has(key) ? '0' : '1');
        seen.add(key);
      } else {
        mask.push('1');
      }
    }
    return mask.join('');
  }

  // Analyse the selected rectangle or the contiguous table around the active cell.
  // Read in batches to avoid allocating a second workbook for a large selection.
  function activeAutoFilter() {
    return info?.gridFilters?.find(([owner,start,mask,enabled,criteria])=>
      owner===sheet && start>0 && enabled && criteria && mask.length);
  }
  function autoHeading(r,c) {
    const filter=activeAutoFilter();
    return filter && !info.sheets[sheet].filterButtonsHidden && r===filter[1]-1 && c>=filter[4][0] && c<=filter[4][1] && !info.sheets[sheet].protected;
  }
  async function openAutoFilter() {
    const version=documentVersion, owner=sheet;
    await finishEdit();
    if (version!==documentVersion || owner!==sheet || editing) return;
    if (info.sheets[owner].protected) return say('This worksheet is protected.',true);
    const filter=activeAutoFilter(), range=box();
    const single=range.r1===range.r2 && range.c1===range.c2;
    if (filter) {
      const current={r1:filter[1]-1,r2:filter[1]+filter[2].length-1,c1:filter[4][0],c2:filter[4][1]};
      if (!(single && range.r1>=current.r1 && range.r1<=current.r2 && range.c1>=current.c1 && range.c1<=current.c2)
          && Object.keys(current).some(k=>range[k]!==current[k]))
        return say('Select the active table or clear its grid filter first.',true);
      const clauses=filter[4][7];
      if (clauses.length>1 && (filter[4][6]!=='and' || new Set(clauses.map(c=>c[0])).size!==clauses.length))
        return say('Use Analyse to edit this combination of conditions.',true);
      Object.assign(range,current);
    } else if (single) {
      const {text}=await call('wb_region',owner,range.r1,range.c1);
      [range.r1,range.c1,range.r2,range.c2]=text.split('\t').map(Number);
    }
    const {r1,r2,c1,c2}=range;
    if (!(r2>r1 && c2>=c1) || r2-r1>100000 || c2-c1>=1024)
      return say('Select headings and 1 to 100,000 data rows.',true);
    const headers=new Map();
    await screenCells(owner,r1,c1,1,c2-c1+1,headers);
    if (version!==documentVersion || sheet!==owner) return;
    const saved=filter?.[4][7] || [];
    const keep=$('autoKeep');
    keep.checked=saved.length>1;
    const dialog=$('autoDialog'), column=$('autoColumn'), values=$('autoValues');
    const search=$('autoSearch'), status=$('autoStatus'), apply=$('autoApply');
    $('autoRange').textContent=info.sheets[owner].name+' · '+cellLabel(r1,c1)+':'+cellLabel(r2,c2);
    column.replaceChildren();
    for (let c=c1;c<=c2;c++) column.add(new Option(colName(c)+' · '+(headers.get(r1*MAX_COL+c)?.text || 'Column '+colName(c)),String(c)));
    column.value=String(single?sel.c:filter && filter[4][2]>=c1?filter[4][2]:c1);
    let generation=0, rows=[], choices=[];
    const valid=id=>dialog.open && version===documentVersion && sheet===owner && id===generation;
    function list() {
      const query=search.value.toLowerCase();
      values.replaceChildren();
      let total=0;
      choices.forEach(({label},i)=>{
        if (!label.toLowerCase().includes(query)) return;
        if (++total<=500) values.add(new Option(label,String(i)));
      });
      values.selectedIndex=total?0:-1;
      const active=saved.find(([field])=>field===Number(column.value));
      if (!query && active) {
        const selected=choices.findIndex(item=>item.operator===active[2] && item.query===active[1]);
        if (selected>=0 && selected<500) values.value=String(selected);
      }
      status.textContent=total>500?'First 500 choices. Refine the search.':int(total)+' choices.';
      apply.disabled=!total;
    }
    async function load() {
      $('autoKeepLabel').hidden=!saved.some(([field])=>field>=0 && field!==Number(column.value));
      const id=++generation, c=Number(column.value), items=[], distinct=new Map();
      search.disabled=apply.disabled=true;
      search.value='';
      values.replaceChildren();
      status.textContent='Reading the column…';
      for await (const row of readAnalysisRows(owner,{r1,r2,c1:c,c2:c},true)) {
        if (!valid(id)) return;
        items.push(row);
        const cell=row[0], number=Number.isFinite(cell.number);
        if (cell.kind===undefined || !cell.text || /[\r\n]/.test(cell.text)) continue;
        const operator=number?'=':'text-equal', query=number?String(cell.number):cell.text;
        const key=operator+query.toLowerCase();
        if (!distinct.has(key)) distinct.set(key,{operator,query,label:cell.text});
      }
      if (!valid(id)) return;
      rows=items;
      choices=[{label:'All rows'},{label:'Empty',operator:'empty',query:''},
        {label:'Not empty',operator:'!empty',query:''},...distinct.values()];
      search.disabled=false;
      list();
    }
    column.onchange=load;
    search.oninput=list;
    search.onkeydown=event=>{
      if (event.key==='ArrowDown' && values.options.length) {event.preventDefault();values.focus();}
    };
    values.ondblclick=()=>apply.click();
    $('autoCancel').onclick=()=>dialog.close();
    $('autoForm').onsubmit=async event=>{
      event.preventDefault();
      if (apply.disabled || !valid(generation)) return;
      const choice=choices[Number(values.value)], c=Number(column.value);
      if (!choice) return;
      if (keep.checked && !$('autoKeepLabel').hidden) {
        const clauses=saved.filter(([field])=>field!==c);
        if (choice.operator) clauses.push([c,choice.query,choice.operator,false]);
        if (clauses.length*(r2-r1)>1000000 || clauses.some(([field,query])=>field<c1 || field>c2 || /[\n\r\t]/.test(query))) {
          status.textContent='Use Analyse for this table or filter combination.';
          return;
        }
        const id=++generation;
        status.textContent='Updating the selected columns…';
        say('Updating AutoFilter…');
        apply.disabled=column.disabled=search.disabled=values.disabled=keep.disabled=true;
        try {
          const mask=new Uint8Array(r2-r1).fill(1);
          for (const [field,query,operator,caseSensitive] of clauses) {
            const match=analysisFilter([{field:0,query,operator,caseSensitive}],'and',[]);
            if (!match) throw new Error('Use Analyse for this filter operator.');
            const input=field===c?rows:readAnalysisRows(owner,{r1,r2,c1:field,c2:field},true);
            let i=0;
            for await (const row of input) {
              if (!valid(id)) return;
              if (!match(row)) mask[i]=0;
              i++;
            }
            if (i!==mask.length) throw new Error('The table changed. Choose the range again.');
          }
          if (!valid(id)) return;
          const wire=clauses.map(([field,query,op,exact])=>[field,op,exact,query].join('\t')).join('\n');
          dialog.close();
          scroller.focus();
          await run('Applied AutoFilter',()=>send('wb_grid_filter_clauses',
            enc.encode(wire+'\n\n'+mask.join('')),owner,r1+1,c1,c2,0));
        } catch(error) {status.textContent=error.message;}
        finally {apply.disabled=column.disabled=search.disabled=values.disabled=keep.disabled=false;}
        return;
      }
      dialog.close();
      scroller.focus();
      if (!choice.operator) {
        if (filter) await run('Cleared grid filter',()=>send('wb_grid_filter',enc.encode(''),owner,0));
      } else {
        const {operator,query}=choice;
        const match=analysisFilter([{field:0,operator,query,caseSensitive:false}],'and',[]);
        const mask=rows.map(row=>match(row)?'1':'0').join('');
        await run('Applied AutoFilter',()=>send('wb_grid_filter_criteria',
          enc.encode([query,operator,false,mask].join('\n')),owner,r1+1,c1,c2,c));
      }
    };
    dialog.showModal();
    column.focus();
    await load();
  }
  $('filterButtons').onclick=async()=>{
    await finishEdit();
    if (!activeAutoFilter() || info.sheets[sheet].protected) return;
    const show=!!info.sheets[sheet].filterButtonsHidden;
    await run(show?'Showed filter buttons':'Hid filter buttons',()=>call('wb_filter_buttons',sheet,Number(show)));
  };
  $('autoFilter').onclick=openAutoFilter;

  function confirmFilterReplacement(target,r,c,lastRow,lastCol,count) {
    const dialog=$('replaceFilterCells');
    const range=colName(c)+(r+1)+':'+colName(lastCol)+(lastRow+1);
    $('replaceFilterText').textContent='Copying to '+range+' on '+info.sheets[target].name+
      ' will replace '+int(count)+(count===1?' occupied cell.':' occupied cells.')+
      ' Cancel to choose a different destination.';
    dialog.returnValue='cancel';
    return new Promise(resolve=>{
      dialog.addEventListener('close',()=>resolve(dialog.returnValue==='replace'),{once:true});
      dialog.showModal();
    });
  }

  async function analyse(preset = null, refreshOutput = false) {
    await finishEdit();
    const version = documentVersion;
    const source = preset?.sourceSheet ?? sheet;
    const range = preset?.range || box();
    const saved = !preset && !refreshOutput && info.gridFilters?.find(([index, , , active, criteria]) => index === source && active && criteria);
    const savedOutputs = preset ? [] : (info.filterOutputs || []).filter(output => output.sheet === source);
    const restore = saved ? {
      r1: saved[1] - 1, r2: saved[1] + saved[2].length - 1, c1: saved[4][0], c2: saved[4][1],
    } : null;
    if (range.r1 === range.r2 && range.c1 === range.c2) {
      const contains = savedRange => savedRange && savedRange.r1 <= range.r1 && range.r1 <= savedRange.r2
        && savedRange.c1 <= range.c1 && range.c1 <= savedRange.c2;
      const savedRange = contains(restore) ? restore : savedOutputs.find(output => contains(output.range))?.range;
      if (savedRange) {
        Object.assign(range, savedRange);
      } else {
        const { text } = await call('wb_region', source, range.r1, range.c1);
        [range.r1, range.c1, range.r2, range.c2] = text.split('\t').map(Number);
      }
    }
    const matchesRange = candidate => ['r1', 'r2', 'c1', 'c2'].every(key => candidate[key] === range[key]);
    const clausesForRange = rules => rules?.map(([field, query, operator, caseSensitive]) => ({
      field: field < 0 ? -1 : field - range.c1, query, operator, caseSensitive,
    }));
    const gridSeed = restore && matchesRange(restore)
      ? {
        field: saved[4][2] < 0 ? -1 : saved[4][2] - range.c1, query: saved[4][3], operator: saved[4][4], caseSensitive: saved[4][5],
        join: saved[4][6], clauses: clausesForRange(saved[4][7]), groups: saved[4][8],
      } : null;
    const savedOutput = gridSeed ? null : savedOutputs.find(output => matchesRange(output.range));
    if (refreshOutput && !savedOutput) {
      say('Select a cell in the source range of a saved filter output.', true);
      return;
    }
    if (refreshOutput && info.sheets[savedOutput.target.sheet]?.protected) {
      say('The saved filter destination sheet is protected.', true);
      return;
    }
    const outputClauses = clausesForRange(savedOutput?.clauses);
    const filterSeed = gridSeed || (outputClauses?.length
      ? { ...outputClauses[0], join: savedOutput.join, clauses: outputClauses, groups: savedOutput.groups } : null);
    const filterWire = (clauses, groups) => [
      ...(groups.length ? [groups.join(',')] : []),
      ...clauses.map(({ field, operator, caseSensitive, query }) =>
        [field < 0 ? -1 : range.c1 + field, operator, caseSensitive, query].join('\t')),
    ].join('\n');
    if (!filterSeed) {
      range.r2 = Math.min(range.r2, info.sheets[source].rows - 1);
      range.c2 = Math.min(range.c2, info.sheets[source].cols - 1);
    }
    if (range.r2 <= range.r1 || range.c2 < range.c1) {
      say('Select a table with a heading row and at least one data row.', true);
      return;
    }
    const header = new Map();
    await screenCells(source, range.r1, range.c1, 1, range.c2 - range.c1 + 1, header);
    const headings = [];
    for (let col = range.c1; col <= range.c2; col++) {
      headings.push(header.get(range.r1 * MAX_COL + col)?.text || colName(col));
    }
    if (version !== documentVersion) return;
    const indices = preset?.fields.map(name => headings.indexOf(name));
    const page = preset?.page && { ...preset.page, index: headings.indexOf(preset.page.name) };
    const multiAxis = preset?.multiAxis && {
      rows: preset.multiAxis.rows.map(name => headings.indexOf(name)),
      columns: preset.multiAxis.columns.map(name => headings.indexOf(name)),
    };
    if (indices?.includes(-1) || page?.index === -1 || multiAxis?.rows.includes(-1) || multiAxis?.columns.includes(-1)) {
      say('The pivot fields no longer match the source headings.', true);
      return;
    }
    const readRows = fullText => readAnalysisRows(source, range, fullText);
    const copySheets = info.sheets.flatMap((item,index)=>!visibleTab(item) || item.protected ? [] : [{name:item.name,index}]);
    const filterNames=[];
    if (!preset) {
      const permitted=new Set(copySheets.map(item=>item.index));
      for (const [name,index,r,c,r2,c2] of info.namedRanges || []) {
        if (!permitted.has(index)) continue;
        if (r===r2 && c===c2) filterNames.push({name,index,cell:colName(c)+(r+1)});
        else if (r2>r && (r2-r+1)*(c2-c+1)<=4096) filterNames.push({name,index});
      }
    }
    return openAnalysis(headings, readRows, $, async (data, method) => {
      const bytes = enc.encode(data);
      const reply = typeof method === 'number' ? await send('wb_export_pivot', bytes, method)
        : method?.chart !== undefined ? await send('wb_export_chart', bytes, method.chart)
        : await send('wb_export_table', bytes);
      if (!reply.result) throw new Error(reply.text);
      downloadTable(reply.bytes,method?.chart !== undefined ? 'Chart.ods' : method === undefined ? 'Analysis.ods' : 'Pivot.ods');
    }, preset && {
      indices, method: preset.method, name: preset.title || preset.name, grandTotals: preset.grandTotals, page, multiAxis,
      availableFields: preset.createdSource
        ? headings.filter((name,index) => name && headings.indexOf(name) === index && headings.lastIndexOf(name) === index)
        : preset.availableFields,
      defaultAxisLayout: !!preset.createdSource || preset.defaultAxisLayout,
      fieldSubtotals: preset.createdSource ? new Map(headings.map(field => [field, []])) : preset.fieldSubtotals,
      fieldSort: preset.fieldSort,
      fieldValueSort: preset.fieldValueSort, fieldManualSort: preset.fieldManualSort,
      writePivot: preset.outputRange ? (result, current) => {
        const isCurrent = () => current() && version === documentVersion;
        const { headers, rows, method, fields, pageName, selectedPage, extraFields } = result;
        const grandTotals = result.grandTotals;
        const totalsChanged = grandTotals.bottom !== preset.grandTotals.bottom ||
          grandTotals.right !== preset.grandTotals.right;
        const layout = { ...preset, grandTotals, totalsChanged };
        return multiAxis || extraFields ? refreshMultiAxisPivot(layout, result, isCurrent)
          : refreshPivotValues(layout, headers, rows, method, fields, pageName, selectedPage, isCurrent,result.numericPage);
      } : null,
    }, preset ? null : async ({ mask, clauses, join, groups }) => {
      if (version !== documentVersion) return;
      const area = [source, range.r1 + 1, range.c1, range.c2];
      if (clauses.length === 1) {
        const { field, operator, query, caseSensitive } = clauses[0];
        const column = field < 0 ? -1 : range.c1 + field;
        await run('Applied grid filter', () => send('wb_grid_filter_criteria',
          enc.encode([query, operator, caseSensitive, mask].join('\n')), ...area, column));
      } else {
        const filters = filterWire(clauses, groups);
        await run('Applied grid filter', () => send('wb_grid_filter_clauses',
          enc.encode(filters + '\n\n' + mask), ...area, groups.length ? 2 : Number(join === 'or')));
      }
    }, filterSeed, !preset && copySheets.length ? {
      sheets: copySheets,
      source,
      names:filterNames,
      refresh: refreshOutput,
      saved: savedOutput ? { sheet: savedOutput.target.sheet,
        cell: colName(savedOutput.target.col) + (savedOutput.target.row + 1), unique: savedOutput.unique,
        automatic: savedOutput.automatic } : null,
      copy: async (target, address, mask, clauses, join, groups, unique, automatic, current) => {
        if (version !== documentVersion) return;
        if (!/^\$?[A-Za-z]+\$?\d+$/.test(address)) {
          throw new Error('Enter a starting cell such as A1.');
        }
        let start;
        try { start = localRange(address); } catch {
          throw new Error('Enter a starting cell within the destination sheet.');
        }
        const { r, c } = start;
        let height = 1;
        for (const row of mask) if (row === '1') height++;
        const lastRow = r + height - 1, lastCol = c + range.c2 - range.c1;
        if (lastRow >= MAX_ROW || lastCol >= MAX_COL) {
          throw new Error('The copied results would extend past the destination sheet.');
        }
        if (target === source && r <= range.r2 && range.r1 <= lastRow && c <= range.c2 && range.c1 <= lastCol) {
          throw new Error('Choose a destination outside the original table.');
        }
        const area = [source, range.r1, range.c1, range.r2, range.c2];
        const {result:occupied,text}=await call('wb_filter_occupied',...area,target,r,c,lastRow,lastCol,Number(refreshOutput));
        if (!current() || version!==documentVersion) return false;
        if (occupied<0) throw new Error(text);
        if (occupied && !await confirmFilterReplacement(target,r,c,lastRow,lastCol,occupied)) return false;
        if (!current() || version!==documentVersion) return false;
        const result = await run(refreshOutput ? 'Refreshed saved filter output' : 'Copied matching rows', () => {
          if (clauses) {
            const rules = filterWire(clauses, groups);
            const options = (groups.length ? 4 : Number(join === 'or')) + (unique ? 2 : 0) + (automatic ? 8 : 0);
            return send('wb_copy_saved_filter', enc.encode(rules + '\n\n1' + mask), ...area, target, r, c, options);
          }
          return send('wb_copy_masked_cells', enc.encode('1' + mask), ...area, target, r, c, lastRow, lastCol);
        });
        if (result < 0) throw new Error(msg.textContent);
        return true;
      },
    } : null, !preset && copySheets.length ? {
      sheets: copySheets,
      source,
      async write(destination, fields, method, totals, width, height, report) {
        if (version !== documentVersion) return;
        const { name, sheet: target, cell } = destination;
        if (!/^\$?[A-Za-z]+\$?\d+$/.test(cell)) throw new Error('Enter one pivot starting cell, such as A1.');
        const { r, c } = localRange(cell, target);
        const lastRow = r + height - 1, lastCol = c + width - 1;
        if (lastRow >= MAX_ROW || lastCol >= MAX_COL) {
          throw new Error('The pivot would extend past the destination sheet.');
        }
        const area = [source, range.r1, range.c1, range.r2, range.c2];
        const grandTotal = totals.bottom ? (totals.right ? 'both' : 'row') : (totals.right ? 'column' : 'none');
        const payload = enc.encode([name, ...fields, grandTotal, report].join('\0'));
        const result = await run('Inserted pivot', () => send('wb_insert_pivot', payload,
          ...area, target, r, c, lastRow, lastCol, method));
        if (result < 0) throw new Error(msg.textContent);
        if (target !== sheet) {
          sheet = target;
          markedSheets=new Set([target]);
          top = left = 0;
          await refresh();
        }
        select(r, c, false, true);
      },
    } : null, preset ? null : address =>
      readCriteriaCells(address,source,range.r1,range.c1,headings.length,version));
  }

  async function readCriteriaCells(address,source,headerRow,headerCol,widthOfSource,version) {
    const named=info.namedRangeIndex.get(address.toUpperCase());
    if (!named && address.split(':').length!==2) throw new Error('Enter a range with headings such as E1:G3 or a workbook name.');
    const {source:index,r,c,height,width}=named || localRange(address,source);
    if (!visibleTab(info.sheets[index]) || info.sheets[index].protected)
      throw new Error('Choose a visible, unprotected sheet for the criteria.');
    if (height<2 || height*width>4096)
      throw new Error('Include headings and at least one condition in up to 4,096 cells.');
    const input=new Map(), labels=new Map();
    await screenCells(index,r,c,height,width,input,true);
    await screenCells(source,headerRow,headerCol,1,widthOfSource,labels,true);
    if (version!==documentVersion) throw new Error('The workbook changed. Reopen the filter.');
    const fields=Array.from({length:widthOfSource},(_,i)=>labels.get(headerRow*MAX_COL+headerCol+i)?.text);
    const cells=Array.from({length:height},(_,i)=>
      Array.from({length:width},(_,j)=>input.get((r+i)*MAX_COL+c+j)));
    return advancedConditions(fields,cells,value=>{
      if (value.includes(':')) {
        if (value==='24:00' || value==='24:00:00') return 1;
        const time=clockTime(value);
        if (!time) throw new Error('Use a time such as 06:30 or 18:00:15, up to 24:00.');
        const [hours,minutes,seconds]=time.normalized.split(':').map(Number);
        return (hours*3600+minutes*60+seconds)/86400;
      }
      const date=calendarDate(value);
      if (!date) throw new Error('Use a valid calendar date in YYYY-MM-DD form.');
      return Date.parse(date.iso+'T00:00:00Z')/86400000-info.nullDate;
    });
  }

  // Embedded chart addresses are local sheet ranges. Read their current values
  // from the worker, so edits show up even when a chart has a stale cached table.
  function localRange(address, defaultSheet = sheet) {
    const ref = /^(?:(?:\$?'((?:[^']|'')*)'|\$?([^.:]+))?\.)?\$?([A-Za-z]+)\$?(\d+)$/;
    const [first, last = first] = address.split(':');
    const start = ref.exec(first), end = ref.exec(last);
    if (!start || !end) throw new Error('The source uses an unsupported range.');
    const name = m => m[1]?.replaceAll("''", "'") || m[2];
    // Imported range descriptors use the original titles until a save/reopen.
    const lookup = title => {
      const current = info.sheets.findIndex(sh => sh.name === title);
      return current >= 0 ? current : display?.sheets.findIndex(sh => sh.name === title) ?? -1;
    };
    const source = name(start) ? lookup(name(start)) : defaultSheet;
    if (source < 0 || (name(end) && lookup(name(end)) !== source)) {
      throw new Error('The source refers to a sheet outside this workbook.');
    }
    const col = m => Array.from(m[3].toUpperCase()).reduce((n, c) => n * 26 + c.charCodeAt(0) - 64, 0) - 1;
    const r = Number(start[4]) - 1, c = col(start);
    const height = Number(end[4]) - r, width = col(end) - c + 1;
    if (height < 1 || width < 1 || r < 0 || c < 0 || r + height > MAX_ROW || c + width > MAX_COL) {
      throw new Error('The source range falls outside the sheet.');
    }
    return { source, r, c, height, width };
  }

  function currentLocalRange(address, defaultSheet=sheet) {
    const { source, r, c, height, width } = localRange(address,defaultSheet);
    const changes = info.lineOps.filter(([sheetIndex]) => sheetIndex === source);
    const rows = mapSpan(r, r + height, true, changes), cols = mapSpan(c, c + width, false, changes);
    if (!rows || !cols) throw new Error('The referenced range no longer exists.');
    return { source, r: rows[0], c: cols[0], height: rows[1] - rows[0], width: cols[1] - cols[0] };
  }

  // Imported list sources use the original coordinates. Walk the edits
  // in order. Intersections outside a shifted strip keep their old span.
  function currentListRange(address) {
    const cells=localRange(address), shifts=info.cellShifts || [];
    function move(source,vertical,at,n,insert,first=0,last=Infinity) {
      if (source!==cells.source) return;
      const cross=vertical?cells.c:cells.r;
      if (cross<first || cross+(vertical?cells.width:cells.height)-1>last) return;
      let start=vertical?cells.r:cells.c, end=start+(vertical?cells.height:cells.width);
      if (insert) {
        if (start>=at) start+=n;
        if (end>at && end!==(vertical?MAX_ROW:MAX_COL)) end+=n;
      } else {
        const translate=v=>v<=at?v:Math.max(at,v-n);
        start=translate(start);
        end=translate(end);
      }
      if (start>=end || end>(vertical?MAX_ROW:MAX_COL)) throw new Error('The list source no longer exists.');
      if (vertical) { cells.r=start; cells.height=end-start; }
      else { cells.c=start; cells.width=end-start; }
    }
    const cuts = info.rangeCuts || [];
    let p=0, q=0;
    for (let i=0;i<=info.lineOps.length;i++) {
      for (;;) {
        while (q<cuts.length && cuts[q][0]===i+p) {
          const [,owner,r,c,r2,c2,target,row,col] = cuts[q++];
          if (cells.source!==owner || cells.r<r || cells.c<c ||
              cells.r+cells.height-1>r2 || cells.c+cells.width-1>c2) continue;
          cells.source=target;
          cells.r+=row-r;
          cells.c+=col-c;
        }
        if (p>=shifts.length || shifts[p][0]!==i) break;
        move(...shifts[p++].slice(1));
      }
      if (i<info.lineOps.length) move(...info.lineOps[i]);
    }
    return cells;
  }

  function validityRangeAddress(rule) {
    const source = /^cell-content-is-in-list\(\s*(\[[^\[\]]+\])\s*\)$/i.exec(rule)?.[1];
    return source && (absoluteValidationRange.test(source) || localValidationRange.test(source))
      ? source.slice(1, -1) : '';
  }

  function validityListName(rule) {
    return /^cell-content-is-in-list\(\s*([\p{L}_][\p{L}\p{N}_.]*)\s*\)$/iu.exec(rule)?.[1] || '';
  }

  function namedValidationRange(name) {
    return info?.namedRangeIndex?.get(name.toUpperCase());
  }

  function absoluteRangeAddress(cells) {
    const { source, r, c, width, height } = cells;
    if (r < 0 || c < 0 || r + height > MAX_ROW || c + width > MAX_COL) {
      throw new Error('The range is outside the sheet.');
    }
    return absoluteCellAddress(source, r, c) + ':.$' + colName(c + width - 1) + '$' + (r + height);
  }

  function absoluteCellAddress(source, row, column) {
    const name = info.sheets[source].name.replaceAll("'", "''");
    return "$'" + name + "'.$" + colName(column) + '$' + (row + 1);
  }

  const numericValidationNumber = String.raw`[-+]?(?:\d+(?:\.\d*)?|\.\d+)(?:e[+-]?\d+)?`;
  const absoluteValidationCell = String.raw`(?:(?:\$?'(?:[^']|'')*'|\$?[^.:[\]]+)?\.)?\$[a-z]+\$\d+`;
  const absoluteValidationReference = new RegExp(String.raw`^\[${absoluteValidationCell}\]$`, 'i');
  const absoluteValidationRange = new RegExp(String.raw`^\[${absoluteValidationCell}(?::${absoluteValidationCell})?\]$`, 'i');
  const localValidationRange = /^\[\.\$?[a-z]+\$?\d+(?::\.\$?[a-z]+\$?\d+)?\]$/i;
  const numericComparisons = ['between', 'outside', '=', '!=', '<', '<=', '>', '>='];
  const numericLiteral = new RegExp('^' + numericValidationNumber + '$', 'i');

  function splitValidationBounds(expression) {
    let quote = '', depth = 0, separator = -1;
    for (let i = 0; i < expression.length; i++) {
      const char = expression[i];
      if (quote) {
        if (char === quote) quote = '';
      } else if (char === '"' || char === "'") {
        quote = char;
      } else if ('([{'.includes(char)) {
        depth++;
      } else if (')]}'.includes(char)) {
        if (--depth < 0) return null;
      } else if (depth === 0 && (char === ',' || char === ';')) {
        if (separator >= 0) return null;
        separator = i;
      }
    }
    if (depth || quote || separator < 0) return null;
    const first = expression.slice(0, separator).trim(), last = expression.slice(separator + 1).trim();
    return first && last ? [first, last] : null;
  }

  function numericValidationCriteria(condition) {
    const range = /cell-content-is-(not-)?between\(([\s\S]*)\)\s*$/i.exec(condition);
    if (range) {
      const values = splitValidationBounds(range[2]);
      return values && { comparison: range[1] ? 'outside' : 'between', values };
    }
    const comparison = /cell-content\(\)\s*(<=|>=|!=|<>|=|<|>)\s*(\S[\s\S]*?)\s*$/i.exec(condition);
    if (!comparison) return null;
    return { comparison: comparison[1] === '<>' ? '!=' : comparison[1], values: [comparison[2], ''] };
  }

  function comparisonAccepts(comparison, value, first, last) {
    switch (comparison) {
      case 'between': return first <= value && value <= last;
      case 'outside': return value < first || value > last;
      case '=': return value === first;
      case '!=': return value !== first;
      case '<': return value < first;
      case '<=': return value <= first;
      case '>': return value > first;
      case '>=': return value >= first;
      default: return false;
    }
  }

  function numericComparisonAccepts(comparison, value, first, last) {
    return Number.isFinite(value) && Number.isFinite(first)
      && (!['between', 'outside'].includes(comparison) || Number.isFinite(last))
      && comparisonAccepts(comparison, value, first, last);
  }

  function validationComparisonRule(comparison, first, last, subject = 'cell-content') {
    if (comparison === 'between' || comparison === 'outside') {
      const name = comparison === 'between' ? 'between' : 'not-between';
      return `${subject}-is-${name}(${first},${last})`;
    }
    return subject + '()' + comparison + first;
  }

  function validationBase(rule) {
    if (rule.base) {
      const [source, r, c] = rule.base;
      return source === sheet ? { r, c } : null;
    }
    if (!rule.baseAddress) return null;
    try {
      const { source, r, c, width, height } = localRange(rule.baseAddress);
      return source === sheet && width === 1 && height === 1 ? { r, c } : null;
    } catch {
      return null;
    }
  }

  function validityWorkbookBounds(validation, diagnose = false) {
    if (!validation || (!diagnose && !validation.stop && !validation.advice)) return null;
    const temporal = /cell-content-is-(date|time)\(\)/.exec(validation.rule)?.[1];
    if (!temporal && !/cell-content-is-(?:whole|decimal)-number\(\)/.test(validation.rule)) return null;
    const criteria = numericValidationCriteria(validation.rule);
    if (!criteria) return null;
    if (temporal) {
      const literal = temporalValidationCriteria(validation.rule, temporal === 'date' ? calendarDate : clockTime);
      if (literal) return diagnose ? { comparison: literal.comparison,
        values: ['of:' + literal.first.formula, literal.last ? 'of:' + literal.last.formula : ''] } : null;
    } else if (criteria.values.every(limit => !limit || numericLiteral.test(limit))) {
      return null;
    }
    const values = [];
    for (const limit of criteria.values) {
      if (!limit || numericLiteral.test(limit)) {
        values.push(limit);
        continue;
      }
      const references = limit.replace(/"(?:[^"]|"")*"/g, '').match(/\[[^\[\]]*\]/g) || [];
      const relative = references.filter(reference => !absoluteValidationRange.test(reference));
      const source = limit.replace(/[\r\n]+/g, ' ');
      if (relative.length) {
        const base = validationBase(validation);
        if (!base || relative.some(reference => !localValidationRange.test(reference))) return null;
        values.push(`of-relative:${base.r},${base.c}:${source}`);
      } else {
        values.push('of:' + source);
      }
    }
    return { comparison: criteria.comparison, values };
  }

  async function validationBoundLabel(limit, base, target) {
    if (!limit || numericLiteral.test(limit)) return limit || '';
    if (!absoluteValidationReference.test(limit)) {
      const rows = base ? target.r1 - base.r : 0, columns = base ? target.c1 - base.c : 0;
      const { result, text } = await send('wb_validation_formula', enc.encode(limit), 1, rows, columns);
      return '=' + (result < 0 ? limit : text);
    }
    const address = limit.slice(1, -1);
    try {
      const ref = localRange(address);
      if (ref.source !== sheet) return absoluteCellAddress(ref.source, ref.r, ref.c);
      return colName(ref.c) + (ref.r + 1);
    } catch {
      return address;
    }
  }

  async function validationBoundInput(value, whole) {
    const text = value.trim();
    if (numericLiteral.test(text)) {
      const number = Number(text);
      if (Number.isFinite(number) && (!whole || Number.isInteger(number))) return number;
      throw new Error(whole ? 'Use a whole number, a cell address or a formula.' : 'Use a number, a cell address or a formula.');
    }
    if (text.startsWith('=')) {
      const { result, text: operand } = await send('wb_validation_formula', enc.encode(text.slice(1)), 0, 0, 0);
      if (result < 0) throw new Error(operand);
      return operand;
    }
    const { source, r, c, height, width } = localRange(text);
    if (height !== 1 || width !== 1) throw new Error('Enter one cell address for each limit.');
    return '[' + absoluteCellAddress(source, r, c) + ']';
  }

  function isRelativeList(range) {
    return range && localValidationRange.test('[' + range + ']') &&
      range.split(':').some(ref => !/^\.\$[a-z]+\$\d+$/i.test(ref));
  }

  function relativeListAt(range, rowOffset, columnOffset) {
    return range.split(':').map(ref => {
      const [, fixedColumn, , fixedRow] = /^\.(\$?)([a-z]+)(\$?)(\d+)$/i.exec(ref);
      const { r, c } = localRange(ref);
      const row = r + (fixedRow ? 0 : rowOffset);
      const column = c + (fixedColumn ? 0 : columnOffset);
      if (row < 0 || row >= MAX_ROW || column < 0 || column >= MAX_COL) {
        throw new Error('The allowed range falls outside the sheet.');
      }
      return '.' + fixedColumn + colName(column) + fixedRow + (row + 1);
    }).join(':');
  }

  function validityRange(validation, row, column, diagnose = false) {
    if (!validation || (!diagnose && !validation.stop)) return null;
    const name = validityListName(validation.rule);
    if (name) return namedValidationRange(name) || null;
    const range = validityRangeAddress(validation.rule);
    if (!range) return null;
    try {
      if (isRelativeList(range)) {
        const base = validationBase(validation);
        if (!base) return null;
        return localRange(relativeListAt(range, row - base.r, column - base.c));
      }
      return validation.authored ? localRange(range) : currentListRange(range);
    } catch {
      return null;
    }
  }

  const allowedDialog = $('allowedDialog'), choices = $('allowedChoices');
  async function chooseAllowed(fromColumn=false) {
    if (!info || editing || cellLocked() || allowedDialog.open) return;
    const version=documentVersion, owner=sheet, {r,c}=sel, request=activeRequest;
    const validation=cellDetails(r,c).validation;
    const fixed=fromColumn || !!validation?.entries?.length;
    let source;
    if (fromColumn) {
      if (validation || r!==sel.r2 || c!==sel.c2 || mergeAt(r,c) || arrayAt(r,c)) return;
      const reply=await call('wb_column_choices',owner,r,c);
      if (request!==activeRequest || version!==documentVersion || owner!==sheet || editing || allowedDialog.open) return;
      if (reply.result<0) return say(reply.text,true);
      if (!reply.result) return say('No text entries in column '+colName(c)+'.');
      source=JSON.parse(reply.text).sort((a,b)=>a.localeCompare(b)).map(label=>({label,value:label}));
    } else {
      if ($('pickAllowed').hidden) return;
      source=Array.from($('allowedValues').options);
      if (!source.length) return;
    }
    $('allowedTitle').textContent = (fromColumn?'Choose column text for ':'Choose a value for ') + cellLabel(r,c);
    const filter = $('allowedFilter');
    filter.value = '';
    const range=!fixed && source.length===500 && validityRange(validation,r,c,true);
    const paging=$('allowedPaging'), previous=$('allowedPrevious'), next=$('allowedNext');
    const count=$('allowedCount'), apply=$('allowedApply');
    let offset=0, results=[], generation=0, limited=false, timer;
    function render() {
      const page=results.slice(offset,offset+500);
      choices.replaceChildren(...page.map(item=>new Option(item.label,item.value)));
      const current=page.findIndex(o=>o.value===fbar.value);
      choices.selectedIndex=current>=0 ? current : page.length ? 0 : -1;
      apply.disabled=!page.length;
      paging.hidden=results.length<=500;
      previous.disabled=offset===0;
      next.disabled=offset+500>=results.length;
      const shown=results.length ? (offset+1)+'–'+(offset+page.length)+' of '+results.length : '0';
      count.textContent=shown+' choices'+(limited ? '. More matches available. Refine your search.' : '');
    }
    function step(amount) {
      offset+=amount;
      render();
      choices.focus();
    }
    previous.onclick=()=>step(-500);
    next.onclick=()=>step(500);
    async function search(term, id) {
      const active=()=>id===generation && request===activeRequest && version===documentVersion &&
        allowedDialog.open && allowedDialog.onclose===cancel;
      if (!active()) return;
      try {
        const response=await send('wb_range_list_search',enc.encode(term),owner,range.source,range.r,range.c,
          range.r+range.height-1,range.c+range.width-1);
        if (!active()) return;
        if (response.result<0) throw new Error(response.text);
        const items=JSON.parse(response.text);
        limited=items.length>10000;
        if (limited) items.length=10000;
        sortChoices(items,validation);
        results=items.map(([value,label])=>({value,label}));
        render();
      } catch(error) {
        if (active()) count.textContent=error.message;
      }
    }
    function cancel() {
      clearTimeout(timer);
      generation++;
    }
    allowedDialog.onclose=cancel;
    filter.oninput=()=>{
      cancel();
      offset=0;
      const term=filter.value, id=generation;
      if (range) {
        choices.replaceChildren();
        paging.hidden=apply.disabled=true;
        count.textContent='Searching the source range…';
        timer=setTimeout(()=>search(term,id),term ? 100 : 0);
      } else {
        const needle=term.toLocaleLowerCase();
        results=source.filter(item=>item.label.toLocaleLowerCase().includes(needle));
        render();
      }
    };
    filter.oninput();
    filter.onkeydown = e => {
      if (e.key === 'Escape') {
        e.preventDefault();
        e.stopPropagation();
        allowedDialog.close();
        return;
      }
      if (e.key === 'ArrowDown') { e.preventDefault(); choices.focus(); }
    };
    $('allowedForm').onsubmit = async e => {
      e.preventDefault();
      if (choices.selectedIndex<0) return;
      const selected = choices.value;
      allowedDialog.close();
      if (version!==documentVersion || owner!==sheet || request!==activeRequest || r!==sel.r || c!==sel.c) return;
      // A list label resembling a formula is text. Range suggestions already
      // carry a typed input from the workbook engine.
      const literal = fixed && (/^[='@]/.test(selected) || (/^[+-]/.test(selected) && !Number.isFinite(Number(selected))));
      scroller.focus();
      startEdit(fromColumn || literal ? "'" + selected : selected,true);
      await finishEdit();
    };
    allowedDialog.showModal();
    filter.focus();
  }
  $('pickAllowed').onclick = ()=>chooseAllowed();
  $('columnChoices').onclick = ()=>chooseAllowed(true);
  $('allowedClose').onclick = () => allowedDialog.close();
  choices.ondblclick = () => $('allowedForm').requestSubmit();
  choices.onkeydown = e => {
    if (e.key === 'Enter') { e.preventDefault(); e.stopPropagation(); $('allowedForm').requestSubmit(); }
  };

  function sortChoices(options,validation) {
    if (validation.listDisplay!=='sorted-ascending') return;
    const collator=new Intl.Collator(undefined,{numeric:true,sensitivity:'base'});
    options.sort((a,b)=>collator.compare(a[1],b[1]));
  }

  function showValidationChoices(validation, row, column, request) {
    const list = $('allowedValues');
    list.replaceChildren();
    $('pickAllowed').hidden = true;
    if (!validation || validation.listDisplay === 'no') return;
    const populate = options => {
      if (request !== activeRequest) return;
      sortChoices(options,validation);
      list.replaceChildren(...options.map(([value, label]) => new Option(label, value)));
      $('pickAllowed').hidden = !options.length || cellLocked();

    };
    if (validation.entries?.length) {
      populate(validation.entries.map(entry => [entry, entry]));
      return;
    }
    const range = validityRange(validation, row, column, true);
    if (range) {
      call('wb_range_list_choices', sheet, range.source, range.r, range.c,
        range.r + range.height - 1, range.c + range.width - 1).then(({ result, text }) => {
        if (result >= 0 && request === activeRequest) populate(JSON.parse(text));
      });
    }
  }

  function pivotSortColumns(headers, compare) {
    const columns = headers.slice(1).map((label, index) => ({ label, index: index + 1 }));
    return compare ? columns.sort((a, b) => compare(a.label, b.label)) : columns;
  }

  async function readPivotHead(range, field, allowBlankAdjacentHeading = false) {
    const { source, r, c, height, width } = range;
    const labels = new Map();
    const headerRows = Math.min(5, height);
    await screenCells(source, r, c, headerRows, width, labels);
    const cell = (row, col) => labels.get(row * MAX_COL + col)?.text ?? '';
    const header = Array.from({ length: headerRows }, (_, index) => r + index)
      .find(row => cell(row, c) === field && (allowBlankAdjacentHeading || width === 1 || cell(row, c + 1)));
    return { header, cell };
  }

  async function refreshNativeSingleAxisPivot(pivot, input, output, current) {
    if (!output) throw new Error('The saved pivot needs an editable output range.');
    if (input.height < 2) throw new Error('The pivot source needs a heading and at least one data row.');
    const down = pivot.singleAxis === 'row';
    const field = pivot.fields[down ? 0 : 1], measure = pivot.fields[2];
    const { source, r, c, height, width } = input;
    const sourceHeadings = new Map();
    await screenCells(source, r, c, 1, width, sourceHeadings);
    const headings = Array.from({ length: width }, (_, index) => sourceHeadings.get(r * MAX_COL + c + index)?.text);
    const groupColumn = headings.indexOf(field) + c, measureColumn = headings.indexOf(measure) + c;
    if (groupColumn < c || measureColumn < c) throw new Error('The pivot fields no longer match the source headings.');
    const { header, cell } = await readPivotHead(output, field, true);
    if (header === undefined) throw new Error('The saved pivot headings could not be matched.');

    const groups = new Map();
    for (let first = r + 1; first < r + height; first += 256) {
      const labels = new Map(), values = new Map();
      const count = Math.min(256, r + height - first);
      await Promise.all([
        screenCells(source, first, groupColumn, count, 1, labels, true),
        screenCells(source, first, measureColumn, count, 1, values),
      ]);
      if (!current()) return;
      for (let row = first; row < first + count; row++) {
        const key = row * MAX_COL, group = labels.get(key + groupColumn), value = values.get(key + measureColumn);
        const label = { text: group?.text || '', number: group?.raw ? Number(group.raw) : null };
        const groupKey = Number.isFinite(label.number) ? 'n' + label.number : 't' + label.text;
        if (!groups.has(groupKey)) groups.set(groupKey, { label, stats: emptyPivotStats() });
        addPivotObservation(groups.get(groupKey).stats, { number: value?.raw ? Number(value.raw) : null, kind: value?.kind });
      }
    }
    const includeTotal = down ? pivot.grandTotals.bottom : pivot.grandTotals.right;
    const count = groups.size + Number(includeTotal);
    const headerHeight = header - output.r + 1;
    const reportHeight = headerHeight + (down ? count : 2);
    const reportWidth = down ? 2 : count;
    if (output.r + reportHeight > MAX_ROW || output.c + reportWidth > MAX_COL) {
      throw new Error('The refreshed pivot would exceed the worksheet limits.');
    }
    const text = value => value ? 't' + value.replace(/[\r\n\t\f]/g, ' ') : '';
    const report = Array.from({ length: headerHeight }, (_, offset) =>
      Array.from({ length: reportWidth }, (_, column) => text(cell(output.r + offset, output.c + column))));
    const direction = [pivot.fieldSort?.get(field) ?? 1];
    const sortedByValue = pivotValueDirection(pivot, field, pivot.fields[2]);
    const manual = pivot.fieldManualSort?.get(field);
    const sortValue = stats => Number(pivotResult(stats, pivot.method, true)) || 0;
    const ordered = [...groups.values()].sort((left, right) =>
      comparePivotMemberOrder(left.label.text, right.label.text, manual)
      || (sortedByValue ? sortedByValue * (sortValue(left.stats) - sortValue(right.stats)) : 0)
      || comparePivotParts([left.label], [right.label], direction));
    const totals = emptyPivotStats();
    const amount = stats => {
      const value = pivotResult(stats, pivot.method);
      return value === '#VALUE!' ? 'e' + value : value === '' ? '' : 'n' + value;
    };
    const entries = ordered.map(({ label, stats }) => {
      if (includeTotal) combinePivotStats(totals, stats);
      return [Number.isFinite(label.number) ? 'n' + label.number : text(label.text), amount(stats)];
    });
    if (includeTotal) {
      const oldTotal = new Map();
      const row = down ? output.r + output.height - 1 : header + 1;
      const column = down ? output.c : output.c + output.width - 1;
      await screenCells(output.source, row, column, 1, 1, oldTotal);
      entries.push([text(oldTotal.get(row * MAX_COL + column)?.text || 'Total Result'), amount(totals)]);
    }
    if (!current()) return;
    if (down) {
      for (const entry of entries) report.push(entry);
    } else {
      report.push(entries.map(([label]) => label), entries.map(([, value]) => value));
    }
    const data = enc.encode(pivot.name + '\n' + report.map(row => row.join('\t')).join('\n'));
    await run(down ? 'Refreshed pivot rows' : 'Refreshed pivot columns',
      () => send('wb_resize_pivot', data, output.source, output.r, output.c, output.r + output.height - 1,
        output.c + output.width - 1, output.r + reportHeight - 1, output.c + reportWidth - 1));
  }

  // The compound keys must include every active field, even when adjacent
  // labels are blanked in the rendered pivot. Track independent accumulators
  // for each measure so that averages and counts are never sums of sums.
  function deepPivot(pivot) {
    return pivot.multiAxis?.rows.length>2 || pivot.multiAxis?.columns.length>2;
  }

  function measureSortFields(pivot) {
    const axes=pivot.multiAxis || {rows:[pivot.fields[0]],columns:[pivot.fields[1]]};
    // Keep the legacy two slots per axis for saved edits, then grow
    // each axis independently for reports with additional categories.
    const slots=names=>names.length<2 ? [names[0],null] : names;
    return [...slots(axes.rows),...slots(axes.columns)];
  }

  function measureOrder(pivot) {
    if (pivot.measureOrder) return pivot.measureOrder;
    return measureSortFields(pivot).map(name=>{
      const sort=pivot.fieldValueSort?.get(name);
      if (!sort) return 0;
      const index=(pivot.measures || [{name:pivot.fields[2]}]).findIndex(m=>m.name===sort.measure);
      return index<0 ? 0 : (index+1)*sort.direction;
    });
  }

  const subtotalCodes={auto:'Auto',sum:'Sum',count:'Count values',average:'Average',max:'Max',
    min:'Min',product:'Product',countnums:'Count',stdev:'StDev',stdevp:'StDevP',var:'Var',varp:'VarP'};
  const subtotalChoices=Object.entries(subtotalCodes);
  const subtotalTitle={Auto:'Automatic',Count:'Count numbers','Count values':'Count all values',
    StDev:'Standard deviation (sample)',StDevP:'Standard deviation (population)',
    Var:'Variance (sample)',VarP:'Variance (population)'};

  function configureSubtotals(pivot,axes) {
    const controls=[$('measureRowTotals'),$('measureColTotals')];
    const labels=[$('measureRowLabel'),$('measureColLabel')];
    const sections=[$('rowCalculations'),$('colCalculations')];
    const container=$('measureCalculations');
    const current=axisSubtotals(pivot);
    const groups=[], methods=[];
    container.querySelectorAll('[data-subtotal-level]').forEach(node=>node.remove());
    $('measureLevelLabels').replaceChildren();
    for (const [axis,fields] of [axes.rows,axes.columns].entries()) {
      const title=axis?'Column':'Row';
      labels[axis].hidden=fields.length<2;
      labels[axis].lastChild.textContent=' Subtotal '+title.toLowerCase()+' groups'+(fields.length>1?' · '+fields[0]:'');
      for (let level=0;level<fields.length-1;level++) {
        const label=title+' · '+fields[level];
        const control=level ? document.createElement('input') : controls[axis];
        const section=level ? document.createElement('fieldset') : sections[axis];
        if (level) {
          const holder=document.createElement('label');
          control.type='checkbox';
          control.id='subtotalLevel'+axis+'-'+level;
          holder.append(control,' Subtotal '+label);
          $('measureLevelLabels').append(holder);
          section.dataset.subtotalLevel=control.id;
          section.append(document.createElement('legend'));
          container.append(section);
        }
        section.querySelector('legend').textContent=label;
        const list=current[axis][level];
        const index=groups.length;
        groups.push({axis,level,control,section,title:level?label:title});
        methods.push(list.length?[...list]:['Auto']);
        control.checked=!!list.length;
        control.onchange=()=>render(index);
      }
      if (fields.length<2) {
        controls[axis].checked=false;
        sections[axis].hidden=true;
      }
    }
    function render(i,focus=-1) {
      const {section,control,title}=groups[i], list=methods[i];
      section.hidden=!control.checked;
      container.hidden=groups.every(group=>!group.control.checked);
      section.replaceChildren(section.querySelector('legend'));
      if (section.hidden) return;
      const button=(caption,name,fn)=>{
        const control=document.createElement('button');
        control.type='button';
        control.textContent=caption;
        control.setAttribute('aria-label',name);
        control.title=name;
        control.onclick=fn;
        return control;
      };
      list.forEach((method,j)=>{
        const line=document.createElement('div'), select=document.createElement('select');
        line.className='subtotal-entry';
        select.setAttribute('aria-label',title+' subtotal '+(j+1));
        for (const [code,name] of subtotalChoices) {
          const option=new Option(subtotalTitle[name] || name,code);
          option.disabled=name==='Auto'?list.length>1:list.includes(name) && name!==method;
          option.selected=name===method;
          select.add(option);
        }
        select.onchange=()=>{list[j]=subtotalCodes[select.value];render(i,j);};
        const move=step=>{[list[j],list[j+step]]=[list[j+step],list[j]];render(i,j+step);};
        const up=button('↑','Move '+title.toLowerCase()+' subtotal '+(j+1)+' up',()=>move(-1));
        const down=button('↓','Move '+title.toLowerCase()+' subtotal '+(j+1)+' down',()=>move(1));
        const remove=button('×','Remove '+title.toLowerCase()+' subtotal '+(j+1),()=>{
          list.splice(j,1);render(i,Math.min(j,list.length-1));
        });
        up.disabled=!j;
        down.disabled=j===list.length-1;
        remove.disabled=list.length===1;
        line.append(select,up,down,remove);
        section.append(line);
      });
      const add=button('Add function','Add '+title.toLowerCase()+' subtotal',()=>{
        if (list[0]==='Auto') list[0]='Sum';
        list.push(['Average','Sum',...Object.values(subtotalCodes)].find(m=>m!=='Auto' && !list.includes(m)));
        render(i,list.length-1);
      });
      add.disabled=list.length>=subtotalChoices.length-1;
      section.append(add);
      if (focus>=0) section.querySelectorAll('select')[focus]?.focus();
    }
    container.hidden=true;
    groups.forEach((_,i)=>render(i));
    return ()=>{
      const result=[[],[]];
      groups.forEach(({axis,control},i)=>result[axis].push(control.checked ? methods[i].slice() : []));
      return result;
    };
  }

  function axisSubtotals(pivot) {
    return [pivot.multiAxis?.rows,pivot.multiAxis?.columns].map((fields,axis)=>
      (fields || []).slice(0,-1).map((name,level)=>{
        const edited=pivot.measureSubtotals?.[axis]?.[level];
        return edited ? edited.map(code=>subtotalCodes[code] || code) : pivot.fieldSubtotals?.get(name) || [];
      }));
  }

  function samePrefix(a,b,length) {
    for (let i=0;i<length;i++) if (!samePivotPart(a[i],b[i])) return false;
    return true;
  }

  // Close inner groups first. Each calculation sees only the original
  // leaves in its complete parent path, never a previous subtotal.
  function expandMeasureGroups(items,levels,subtotal) {
    const result=[], starts=levels.map(()=>0);
    items.forEach((item,i)=>{
      result.push(item);
      const next=items[i+1];
      for (let level=levels.length-1;level>=0;level--) {
        if (!levels[level].length) continue;
        if (item.parts.collapsedAt<=level) {starts[level]=i+1;continue;}
        if (next && samePrefix(item.parts,next.parts,level+1)) break;
        const summary=subtotal(items.slice(starts[level],i+1));
        for (const [slot,method] of levels[level].entries()) {
          result.push({...summary,parts:item.parts,groupLevel:level,slot,
            groupLabel:item.parts[level].text,subtotal:method==='Auto' ? null : method});
        }
        starts[level]=i+1;
      }
    });
    return result;
  }

  function activePages(pivot) {
    return pivot.pageFields?.length>1 ? pivot.pageFields : pivot.page ? [pivot.page] : [];
  }

  // A pivot item keeps the first spelling encountered in its source field.
  // Preserve original cells for the source rows view and for numeric measures.
  function pivotItemLabels() {
    const byField=new Map();
    return (field,item)=>{
      if (item.kind!=='t') return item.text;
      if (!byField.has(field)) byField.set(field,new Map());
      const labels=byField.get(field), key=item.text.toLowerCase();
      if (!labels.has(key)) labels.set(key,item.text);
      return labels.get(key);
    };
  }
  async function pivotSourceMask(pivot,input,current) {
    const hidden=[];
    if (pivot.fieldMembers?.size) {
      const headings=new Map();
      await screenCells(input.source,input.r,input.c,1,input.width,headings,true);
      const active=new Set(measureSortFields(pivot));
      for (let i=0;i<input.width;i++) {
        const name=headings.get(input.r*MAX_COL+input.c+i)?.text;
        const items=active.has(name) && pivot.fieldMembers.get(name);
        if (items && [...items.values()].includes('hidden')) hidden.push([i,items]);
      }
    }
    if (!pivot.sourceFilter && !hidden.length) return null;
    const {clauses,sizes}=pivot.sourceFilter || {clauses:[],sizes:[]};
    const matches=clauses.length?analysisFilter(clauses,'groups',sizes):()=>true;
    if (!matches || clauses.some(clause=>clause.field>=input.width))
      throw new Error('The pivot source filter does not match its source range.');
    const mask=new Uint8Array(input.height-1);
    const fields=[...new Set([...clauses.map(c=>c.field),...hidden.map(([column])=>column)])];
    const first=Math.min(...fields), width=Math.max(...fields)-first+1;
    const spelling=pivotItemLabels();
    const sensitive=new Set(clauses.filter(term=>term.caseSensitive && textFilter(term.operator)).map(term=>term.field));
    const row=Array(input.width);
    for (let offset=0;offset<mask.length;offset+=256) {
      const start=input.r+offset+1, count=Math.min(256,mask.length-offset);
      const cells=new Map();
      await screenCells(input.source,start,input.c+first,count,width,cells,true);
      if (!current()) return null;
      for (let i=0;i<count;i++) {
        for (const col of fields) {
          const cell=cells.get((start+i)*MAX_COL+input.c+col);
          row[col]={kind:cell?.kind,text:cell?.text || '',number:cell?.kind==='n'?Number(cell.raw):null};
        }
        for (const col of sensitive) row[col].text=spelling(col,row[col]);
        mask[offset+i]=Number(matches(row) && hidden.every(([col,items])=>items.get(row[col].text)!=='hidden'));
      }
    }
    return mask;
  }

  async function measureReport(pivot, input, current, detail=null) {
    const axes = pivot.multiAxis || { rows:[pivot.fields[0]], columns:[pivot.fields[1]] };
    const { measures, grandTotals:{right,bottom} } = pivot;
    const multiple=measures.length>1;
    const across = multiple && pivot.dataAxis === 'column';
    const headings = new Map();
    await screenCells(input.source,input.r,input.c,1,input.width,headings,true);
    const names = Array.from({length:input.width},(_,i)=>headings.get(input.r*MAX_COL+input.c+i)?.text);
    const field = name => {
      const index = names.indexOf(name);
      if (index<0 || index!==names.lastIndexOf(name)) throw new Error('Choose unique source headings for every pivot field.');
      return input.c+index;
    };
    const rowFields=axes.rows.map(field), colFields=axes.columns.map(field);
    const values=measures.map(m=>field(m.name));
    const pages=activePages(pivot).map(page=>({...page,index:field(page.name)}));
    if (pages.some(page=>[...rowFields,...colFields,...values].includes(page.index)) ||
        new Set(pages.map(page=>page.index)).size!==pages.length)
      throw new Error('Choose separate source columns for each page field.');
    const filters=pages.filter(page=>page.selected!=null);
    const sourceMask=await pivotSourceMask(pivot,input,current);
    if (!current()) return;
    const fresh=()=>measures.map(emptyPivotStats);
    const groups=new Map(), columns=new Map();
    const part=(cells,r,c)=>{
      const item=cells.get(r*MAX_COL+c);
      return {text:item?.text || '', kind:item?.kind, number:item?.raw ? Number(item.raw) : null};
    };
    const spelling=pivotItemLabels();
    // Collapse a category to a single group. All contributing rows
    // retain the same parent key for totals and source-record lookup.
    const category=(cells,r,fields)=>{
      const parts=[];
      for (const col of fields) {
        if (parts.collapsedAt!==undefined) {parts.push({text:'',number:null});continue;}
        const value=part(cells,r,col);
        value.text=spelling(col,value);
        parts.push(value);
        if (pivot.fieldMembers?.get(names[col-input.c])?.get(value.text)==='collapsed')
          parts.collapsedAt=parts.length-1;
      }
      return parts;
    };
    for (let first=input.r+1; first<input.r+input.height; first+=256) {
      const cells=new Map(), count=Math.min(256,input.r+input.height-first);
      await screenCells(input.source,first,input.c,count,input.width,cells,true);
      if (!current()) return;
      for (let r=first; r<first+count; r++) {
        if (sourceMask && !sourceMask[r-input.r-1]) continue;
        if (!filters.every(page=>{
          const value=cells.get(r*MAX_COL+page.index);
          if (pageKey(value)!==page.selected) return false;
          if (value?.kind==='n') page.numeric=true;
          return true;
        })) continue;
        const row=category(cells,r,rowFields), column=category(cells,r,colFields);
        const y=pivotPartsKey(row), x=pivotPartsKey(column);
        if (!groups.has(y)) groups.set(y,{ key:y, parts:row, columns:new Map(), totals:fresh() });
        if (!columns.has(x)) columns.set(x,{ key:x, parts:column, totals:fresh() });
        if (groups.size*columns.size*measures.length>5000000)
          throw new Error('The report would exceed five million cells.');
        const group=groups.get(y);
        if (!group.columns.has(x)) group.columns.set(x,fresh());
        const stats=group.columns.get(x);
        values.forEach((c,i)=>addPivotObservation(stats[i],part(cells,r,c)));
      }
    }
    let ys=[...groups.values()], xs=[...columns.values()];
    let retainedRows, retainedColumns;
    if (pivot.fieldLimits?.size) {
      // Calculate cutoff values from all observations before filtering
      // either axis. Distinct parents can retain different members.
      for (const y of ys) for (const [x,stats] of y.columns) stats.forEach((value,i)=>{
        combinePivotStats(y.totals[i],value);
        combinePivotStats(columns.get(x).totals[i],value);
      });
      function retain(items,names) {
        const keep=new Set(items.map(item=>item.key));
        for (const [level,name] of names.entries()) {
          const spec=pivot.fieldLimits.get(name);
          if (!spec) continue;
          const index=measures.findIndex(m=>m.name===spec.measure);
          if (index<0) throw new Error('Keep the ranking measure or clear the item limit first.');
          const parents=new Map();
          for (const item of items) {
            if (item.parts.collapsedAt<level) continue;
            const key=pivotPartsKey(item.parts.slice(0,level));
            if (!parents.has(key)) parents.set(key,new Map());
            const children=parents.get(key), label=pivotPartsKey([item.parts[level]]);
            if (!children.has(label)) children.set(label,{stats:emptyPivotStats(),keys:[]});
            const node=children.get(label);
            combinePivotStats(node.stats,item.totals[index]);
            node.keys.push(item.key);
          }
          for (const children of parents.values()) {
            if (children.size<=spec.count) continue;
            const values=[...children.values()];
            for (const child of values) {
              const n=Number(pivotResult(child.stats,measures[index].method,true)) || 0;
              child.score=spec.mode==='from-top'?n:-n;
            }
            values.sort((a,b)=>b.score-a.score);
            const cutoff=values[spec.count-1].score;
            for (const child of values) if (child.score<cutoff)
              for (const key of child.keys) keep.delete(key);
          }
        }
        return keep;
      }
      retainedRows=retain(ys,axes.rows);
      retainedColumns=retain(xs,axes.columns);
      ys=ys.filter(row=>retainedRows.has(row.key));
      xs=xs.filter(column=>retainedColumns.has(column.key));
      for (const row of ys) {
        row.totals=fresh();
        for (const key of row.columns.keys()) if (!retainedColumns.has(key)) row.columns.delete(key);
      }
      for (const column of xs) column.totals=fresh();
    }
    const overall=fresh();
    for (const y of ys) for (const [x,stats] of y.columns) {
      stats.forEach((value,i)=>{
        combinePivotStats(y.totals[i],value);
        combinePivotStats(columns.get(x).totals[i],value);
        combinePivotStats(overall[i],value);
      });
    }
    // A sort on an outer field compares the whole group, not the first
    // child. Every level can use its own measure and direction.
    const order=measureOrder(pivot);
    function sort(items,fields,base) {
      const directions=fields.map((f,i)=>order[base+i] ? 1 : pivot.fieldSort?.get(f) ?? 1);
      const manual=fields.map((f,i)=>order[base+i]?null:pivot.fieldManualSort?.get(f));
      const ranks=new Map();
      for (let i=0;i<fields.length;i++) {
        const key=order[base+i];
        if (!key) continue;
        const index=Math.abs(key)-1;
        if (!measures[index]) throw new Error('Choose a measure from this report to sort by.');
        const labels=new Map(items.map(item=>[item.key,item.parts]));
        const totals=new Map(items.map(item=>[item.key,item.totals[index]]));
        const weights=pivotAxisValueWeights(labels,totals,fields.map((_,j)=>i===j?Math.sign(key):0),measures[index].method);
        for (const [group,values] of weights) {
          if (!ranks.has(group)) ranks.set(group,[]);
          ranks.get(group)[i]=values[i];
        }
      }
      items.sort((a,b)=>comparePivotParts(a.parts,b.parts,directions,manual,ranks.get(a.key),ranks.get(b.key)));
    }
    sort(ys,axes.rows,0);
    sort(xs,axes.columns,Math.max(2,axes.rows.length));
    const [rowTotals,columnTotals]=axisSubtotals(pivot);
    const combine=(target,stats)=>stats.forEach((s,i)=>combinePivotStats(target[i],s));
    if (rowTotals.some(level=>level.length)) ys=expandMeasureGroups(ys,rowTotals,members=>{
      const columns=new Map(), totals=fresh();
      for (const row of members) {
        combine(totals,row.totals);
        for (const [key,stats] of row.columns) {
          if (!columns.has(key)) columns.set(key,fresh());
          combine(columns.get(key),stats);
        }
      }
      return {columns,totals};
    });
    if (columnTotals.some(level=>level.length)) xs=expandMeasureGroups(xs,columnTotals,members=>{
      const key=Symbol(),totals=fresh();
      for (const column of members) {
        combine(totals,column.totals);
        const visited=new Set();
        for (const row of ys) {
          if (visited.has(row.columns)) continue;
          visited.add(row.columns);
          const stats=row.columns.get(column.key);
          if (!stats) continue;
          if (!row.columns.has(key)) row.columns.set(key,fresh());
          combine(row.columns.get(key),stats);
        }
      }
      return {key,totals};
    });
    if (!ys.length && (pages.length || sourceMask))
      throw new Error('No source rows match these pivot filters. Check the source values or page items.');
    const width = rowFields.length+Number(multiple && !across)+(xs.length+Number(right))*(across?measures.length:1);
    const buttons=pages.length+Number(!!pivot.showFilter);
    const height = (buttons?buttons+2:1)+colFields.length+Number(across)+(ys.length+Number(bottom))*(across?1:measures.length);
    if (width>MAX_COL || height>MAX_ROW || width*height>5000000) throw new Error('The pivot exceeds the worksheet limits.');
    const text = value => value ? 't'+value : '';
    const blank = ()=>Array(width).fill('');
    const member = item=>Number.isFinite(item.number) ? 'n'+item.number : text(item.text);
    const namesOfValues=measures.map(m=>(subtotalLabels[m.method] || m.method)+' - '+m.name);
    const left=axes.rows.slice(), above=axes.columns.slice();
    const dimension=across ? above : left;
    const position=Math.min(pivot.dataPosition ?? dimension.length,dimension.length);
    if (multiple) dimension.splice(position,0,'Data');

    // A Data field splits the category hierarchy into prefix groups.
    // Within a prefix each measure visits all remaining categories.
    function arrange(items,hasData,depth,showTotal) {
      const list=[], count=hasData ? measures.length : 1;
      let previous=[];
      function append(item,index) {
        const label=hasData ? namesOfValues[index] : 'Result';
        const parts=Array(depth).fill('');
        if (!item) {
          parts[0]=text('Total '+label);
        } else if (item.groupLabel!==undefined) {
          const method=subtotalLabels[item.subtotal] || item.subtotal;
          const description=method ? method+((hasData || !multiple)?' - '+measures[index].name:'') : label;
          const slot=item.groupLevel+Number(hasData && position<=item.groupLevel);
          parts[slot]=text(item.groupLabel+' '+description);
        } else {
          const full=item.parts.map(member);
          if (hasData) full.splice(position,0,text(label));
          let repeated=true;
          for (let j=0;j<depth;j++) {
            repeated=repeated && full[j]===previous[j];
            if (!repeated) parts[j]=full[j];
          }
          previous=full;
        }
        list.push({item,index,parts});
      }
      for (let start=0;start<items.length;) {
        let end=start+1;
        // Repeat the descendants of this prefix for each measure.
        // A subtotal above Data ends the block and gets its own slot.
        if (hasData && position<depth-1 && items[start].groupLabel===undefined) {
          while (end<items.length && !(items[end].groupLevel<position) &&
                 samePrefix(items[start].parts,items[end].parts,position)) end++;
        }
        for (let n=0;n<count;n++) for (let j=start;j<end;j++) append(items[j],n);
        start=end;
      }
      if (showTotal) for (let n=0;n<count;n++) append(null,n);
      return list;
    }
    const rowItems=arrange(ys,multiple && !across,left.length,bottom);
    const columnItems=arrange(xs,across,above.length,right);
    const caption=blank();
    if (!multiple) caption[0]=text(namesOfValues[0]);
    above.forEach((name,i)=>{if (i+left.length<width) caption[left.length+i]=text(name);});
    const result=[];
    if (pivot.showFilter) {
      const filter=blank();
      filter[0]=text('Filter');
      result.push(filter);
    }
    for (const page of pages) {
      const filter=blank();
      filter[0]=text(page.name);
      filter[1]=page.numeric?'n'+page.selected:text(page.selected ?? '- all -');
      result.push(filter);
    }
    if (buttons) result.push(blank());
    result.push(caption);
    for (let level=0;level<above.length;level++) {
      const header=blank();
      if (level===above.length-1) left.forEach((label,i)=>header[i]=text(label));
      columnItems.forEach(({parts},i)=>header[left.length+i]=parts[level]);
      result.push(header);
    }
    if (detail) {
      const y=rowItems[detail.row-result.length], x=columnItems[detail.col-left.length];
      if (!y || !x) throw new Error('Select a value inside the pivot first.');
      const matches=(item,fields,cells,r)=>{
        if (!item) return true;
        const label=category(cells,r,fields);
        return item.groupLabel!==undefined ? samePrefix(item.parts,label,item.groupLevel+1) : pivotPartsKey(label)===item.key;
      };
      detail.headings=names;
      detail.measure=namesOfValues[across?x.index:y.index];
      // Read the matching rows in source order. This second pass avoids
      // storing every original row in the grouping and subtotal objects.
      detail.readRows=async function*(){
        for (let start=input.r+1;start<input.r+input.height;start+=256) {
          const cells=new Map(), count=Math.min(256,input.r+input.height-start);
          await screenCells(input.source,start,input.c,count,input.width,cells,true);
          if (!current() || !$('pivotDetails').open) return;
          for (let r=start;r<start+count;r++) {
            if (sourceMask && !sourceMask[r-input.r-1]) continue;
            if (!filters.every(p=>pageKey(cells.get(r*MAX_COL+p.index))===p.selected)) continue;
            if (retainedRows && (!retainedRows.has(pivotPartsKey(category(cells,r,rowFields))) ||
                !retainedColumns.has(pivotPartsKey(category(cells,r,colFields))))) continue;
            if (!matches(y.item,rowFields,cells,r) || !matches(x.item,colFields,cells,r)) continue;
            const record=names.map((_,i)=>part(cells,r,input.c+i));
            record.sourceRow=r;
            yield record;
          }
        }
      };
    }
    const running=measures.map(({view,base})=>{
      if (view!=='running-total') return null;
      const down=axes.rows.includes(base);
      const level=(down?axes.rows:axes.columns).indexOf(base);
      if (level<0) throw new Error('Keep the running total category or choose a different one in Measures.');
      return {down,level,totals:new Map()};
    });
    function cumulative(track,row,column,value) {
      const {down,level,totals}=track;
      const member=down?row:column, other=down?column:row;
      if (!member || member.groupLevel<level || member.parts.collapsedAt<level) return '';
      // The selected category varies. Every other category, including
      // descendants, must match before two values can share a running sum.
      const depth=member.groupLevel===undefined?member.parts.length:member.groupLevel+1;
      const rest=member.parts.slice(0,depth);
      rest.splice(level,1);
      const key=(member.groupLabel===undefined?'leaf':'subtotal:'+member.groupLevel+':'+member.slot)+pivotPartsKey(rest);
      if (!totals.has(other)) totals.set(other,new Map());
      const bucket=totals.get(other);
      const total=(bucket.get(key) || 0)+Number(value || 0);
      bucket.set(key,total);
      return Number.isFinite(total)?'n'+Number(total.toPrecision(15)):'e#VALUE!';
    }
    // Match a peer on the selected dimension. Preserve the complete
    // parent and descendant labels and each subtotal's calculation slot.
    const comparisons=measures.map(({view,base,itemType,itemName})=>{
      if (!view?.startsWith('member-')) return null;
      const down=axes.rows.includes(base), level=(down?axes.rows:axes.columns).indexOf(base);
      if (level<0) throw new Error('Keep the comparison category or choose a different one in Measures.');
      const peers=new Map(), groups=new Map();
      let nameFound=false;
      for (const item of down?ys:xs) {
        if (item.groupLevel<level || item.parts.collapsedAt<level) continue;
        const parts=item.parts.slice(0,item.groupLevel===undefined?item.parts.length:item.groupLevel+1);
        const [member]=parts.splice(level,1);
        const prefix=item.groupLabel===undefined?'leaf':item.groupLevel+':'+item.slot;
        const key=prefix+pivotPartsKey(parts);
        if (!groups.has(key)) groups.set(key,[]);
        groups.get(key).push(item);
        if (member.text===itemName) nameFound=true;
      }
      if (itemType==='named' && (!itemName || !nameFound)) throw new Error('Enter the exact name of a visible comparison item.');
      for (const group of groups.values()) {
        const named=itemType==='named' && group.find(item=>item.parts[level].text===itemName);
        group.forEach((item,j)=>{
          const peer=itemType==='named'?named:group[j+(itemType==='next'?1:-1)];
          if (peer || itemType==='named') peers.set(item,peer);
        });
      }
      return {down,peers};
    });
    function compareResult(track,row,column,i,shown) {
      const {down,peers}=track, item=down?row:column;
      if (!peers.has(item)) return '';
      const peer=peers.get(item), {view,method}=measures[i];
      if (item===peer && view!=='member-percentage') return '';
      const y=down?peer:row, x=down?column:peer;
      const previous=peer && (y ? (x?y.columns.get(x.key):y.totals) : x.totals);
      const prior=previous ? pivotResult(previous[i],y?.subtotal || x?.subtotal || method,true) : 0;
      const value=Number(shown || 0), reference=Number(prior || 0);
      const change=view==='member-difference'?value-reference:
        view==='member-percentage'?value/reference:(value-reference)/reference;
      return Number.isFinite(change)?(view==='member-difference'?'n':'p')+Number(change.toPrecision(15)):'e#VALUE!';
    }
    const number=(stats,i,row,column)=>{
      const rowMethod=row?.subtotal, columnMethod=column?.subtotal;
      // Explicit subtotal functions intersect only at matching positions
      // in their ordered lists. Automatic groups use the other axis.
      if (rowMethod && columnMethod &&
          (rowMethod!==columnMethod || row.slot!==column.slot)) return '';
      const {method,view}=measures[i];
      if (retainedRows && stats && !stats[i].countValues) return '';
      const shown=stats ? pivotResult(stats[i],rowMethod || columnMethod || method,true) : '';
      if (comparisons[i]) return compareResult(comparisons[i],row,column,i,shown);
      if (running[i]) return cumulative(running[i],row,column,shown);
      if (shown==='' || shown==='#VALUE!') return shown ? 'e'+shown : '';
      if (!view) return 'n'+String(Number(shown.toPrecision(15)));
      const grand=pivotResult(overall[i],method,true);
      const rowValue=pivotResult((row?.totals || overall)[i],rowMethod || method,true);
      const columnValue=pivotResult((column?.totals || overall)[i],columnMethod || method,true);
      const divisor=view==='row-percentage'?rowValue:view==='column-percentage'?columnValue:
        view==='total-percentage'?grand:rowValue*columnValue;
      const value=(view==='index'?shown*grand:shown)/divisor;
      if (!Number.isFinite(value)) return 'e#VALUE!';
      return (view==='index'?'n':'p')+String(Number(value.toPrecision(15)));
    };
    for (const {item:y,index:k,parts} of rowItems) {
      const line=parts.slice();
      for (const {item:x,index:j} of columnItems) {
        const stats=y ? (x ? y.columns.get(x.key) : y.totals) : (x ? x.totals : overall);
        line.push(number(stats,across?j:k,y,x));
      }
      result.push(line);
    }
    return result;
  }

  // Never use a new grouping to explain stale totals on the worksheet.
  async function confirmPivotGrid(view,expected,current) {
    const width=view.right-view.c+1, height=view.bottom-view.r+1;
    if (expected.length!==height || expected[0].length!==width) return false;
    const batch=Math.max(1,Math.floor(8192/width));
    for (let start=0;start<height;start+=batch) {
      const cells=new Map(), n=Math.min(batch,height-start);
      await screenCells(view.source,view.r+start,view.c,n,width,cells,true);
      if (!current()) return false;
      for (let y=start;y<start+n;y++) for (let x=0;x<width;x++) {
        const cell=cells.get((y+view.r)*MAX_COL+view.c+x), field=expected[y][x];
        if (field.startsWith('n') || field.startsWith('p')) {
          const a=Number(field.slice(1)), b=Number(cell?.raw);
          if (cell?.kind!=='n' || !Number.isFinite(b) || Math.abs(a-b)>1e-10*Math.max(1,Math.abs(a))) return false;
        } else if ((cell?.text || '')!==field.slice(1)) return false;
      }
    }
    return true;
  }

  $('pivotRecords').onclick=async()=>{
    const button=$('pivotRecords');
    if (button.disabled) return;
    button.disabled=true;
    try {
      await finishEdit();
      const view=reportAt(sel.r,sel.c);
      if (!view) throw new Error('Select a value in a two-axis pivot report.');
      const pivot=effectiveAxes(workbookPivots()[reportViews.indexOf(view)]);
      const input=pivot.sourceOverride || pivot.createdSource || currentLocalRange(pivot.source);
      const version=documentVersion, request=activeRequest;
      const current=()=>version===documentVersion && request===activeRequest && sheet===view.source;
      const measures=pivot.measures || [{name:pivot.fields[2],method:pivot.method}];
      const detail={row:sel.r-view.r,col:sel.c-view.c,columns:[],matches:()=>true,preselected:true};
      say('Checking the pivot against the current source…');
      if (!info.sheets[input.source].scenario) {
        detail.sourceName=info.sheets[input.source].name;
        detail.openRow=async r=>{
          if (!current()) return;
          await jumpToName({source:input.source,r,c:input.c,width:input.width,height:1});
          if (sheet===input.source && documentVersion===version)
            say('Selected '+detail.sourceName+' row '+(r+1)+' for '+pivot.title+'.');
        };
      }
      const expected=await measureReport({...pivot,measures},input,current,detail);
      if (!current() || !expected) return;
      const valid=await confirmPivotGrid(view,expected,current);
      if (!current()) return;
      if (!valid) throw new Error('Refresh the pivot before inspecting its source rows.');
      if (!expected[detail.row][detail.col]) throw new Error('Choose a non-empty pivot result.');
      const title=pivot.title+' · '+cellLabel(sel.r,sel.c)+' · '+detail.measure;
      const save=async data=>{
        const reply=await send('wb_export_table',enc.encode(data));
        if (!reply.result) throw new Error(reply.text);
        downloadTable(reply.bytes,'Pivot source rows.ods');
      };
      say('Source rows for '+title);
      await showPivotRecords(detail.headings,detail.readRows,$,save,detail,0,title,current);
    } catch(error) {reportError(error);}
    finally {button.disabled=false;}
  };

  async function refreshNestedMeasures(pivot,input,output,current) {
    const result=await measureReport(pivot,input,current);
    if (!result || !current()) return;
    const {source,r,c,height,width}=output;
    const end=r+result.length-1, last=c+result[0].length-1;
    if (end>=MAX_ROW || last>=MAX_COL) throw new Error('The report would exceed the worksheet limits.');
    const bytes=enc.encode(pivot.name+'\n'+result.map(row=>row.join('\t')).join('\n'));
    const n=await run('Refreshed pivot measures',()=>send('wb_resize_pivot',bytes,source,r,c,r+height-1,c+width-1,end,last));
    if (n<0) throw new Error(msg.textContent);
  }

  async function refreshNativePivotMeasures(pivot, input, output, current) {
    if (!output) throw new Error('The saved pivot needs an editable output range.');
    if (input.height < 2) throw new Error('The pivot source needs a heading and at least one data row.');
    if (pivot.multiAxis || pivot.measures.some(m=>m.view) || pivot.editedMeasures || pivot.page || pivot.fieldValueSort?.size || (pivot.dataPosition===0 && !pivot.showFilter)) return refreshNestedMeasures(pivot,input,output,current);
    const measures = pivot.measures;
    const across = pivot.dataAxis === 'column';
    const dataFirst = pivot.dataFirst;
    const rowsPerGroup = across ? 1 : measures.length;
    const captionRows = across ? 2 : 1;
    const emptyMeasures = () => measures.map(emptyPivotStats);
    const text = value => value ? 't' + value : '';
    const member = cell => Number.isFinite(cell.number) ? 'n' + cell.number : text(cell.text);
    const result = (stats, index) => {
      const value = stats ? pivotResult(stats, measures[index].method) : '';
      return !value ? '' : (value === '#VALUE!' ? 'e' : 'n') + value;
    };
    const { header, cell } = await readPivotHead(output, pivot.fields[0]);
    if (header === undefined || header < output.r + captionRows || output.height < rowsPerGroup) {
      throw new Error('The saved pivot headings could not be matched.');
    }
    const captions = new Map(), totalCaptions = new Map(), fieldCells = new Map();
    await Promise.all([
      !across && screenCells(output.source, header + 1, output.c + 1, measures.length, 1, captions),
      pivot.grandTotals.bottom && screenCells(output.source, output.r + output.height - rowsPerGroup,
        output.c, rowsPerGroup, 1, totalCaptions),
      screenCells(input.source, input.r, input.c, 1, input.width, fieldCells),
    ]);
    const headings = Array.from({ length: input.width }, (_, index) => fieldCells.get(input.r * MAX_COL + input.c + index)?.text);
    const indexes = [pivot.fields[0], pivot.fields[1], ...measures.map(measure => measure.name)].map(name => headings.indexOf(name));
    if (indexes.includes(-1)) throw new Error('The pivot fields no longer match the source headings.');

    const measureSort = field => {
      const sort = pivot.fieldValueSort?.get(field);
      const index = measures.findIndex(measure => measure.name === sort?.measure);
      return index < 0 ? null : { direction: sort.direction, index, method: measures[index].method };
    };
    const rowSort = measureSort(pivot.fields[0]), columnSort = measureSort(pivot.fields[1]);
    const sortValue = (stats, sort) => sort.direction * (Number(pivotResult(stats, sort.method, true)) || 0);
    const rowGroups = new Map(), columnLabels = new Map(), columnSortStats = new Map();
    for (let row = input.r + 1; row < input.r + input.height; row += 256) {
      const batch = new Map(), count = Math.min(256, input.r + input.height - row);
      await screenCells(input.source, row, input.c, count, input.width, batch);
      if (!current()) return;
      for (let at = row; at < row + count; at++) {
        const [rowLabel, columnLabel, ...values] = indexes.map(index => {
          const item = batch.get(at * MAX_COL + input.c + index);
          return item ? { text: item.text, number: item.raw === '' ? null : Number(item.raw), kind: item.kind }
            : { text: '', number: null };
        });
        const rowKey = pivotPartsKey([rowLabel]), columnKey = pivotPartsKey([columnLabel]);
        if (!rowGroups.has(rowKey)) {
          rowGroups.set(rowKey, { label: rowLabel, columns: new Map(), sortStats: rowSort && emptyPivotStats() });
        }
        if (!columnLabels.has(columnKey)) {
          columnLabels.set(columnKey, columnLabel);
          if (columnSort) columnSortStats.set(columnKey, emptyPivotStats());
        }
        const group = rowGroups.get(rowKey);
        if (rowSort) addPivotObservation(group.sortStats, values[rowSort.index]);
        if (columnSort) addPivotObservation(columnSortStats.get(columnKey), values[columnSort.index]);
        const columns = group.columns;
        if (!columns.has(columnKey)) columns.set(columnKey, emptyMeasures());
        values.forEach((value, index) => addPivotObservation(columns.get(columnKey)[index], value));
      }
    }
    const rowDirection = [pivot.fieldSort?.get(pivot.fields[0]) ?? 1];
    const columnDirection = [pivot.fieldSort?.get(pivot.fields[1]) ?? 1];
    const rowManual = [pivot.fieldManualSort?.get(pivot.fields[0])];
    const columnManual = [pivot.fieldManualSort?.get(pivot.fields[1])];
    const rows = [...rowGroups.values()].sort((left, right) =>
      (rowSort ? sortValue(left.sortStats, rowSort) - sortValue(right.sortStats, rowSort) : 0)
      || comparePivotParts([left.label], [right.label], rowDirection, rowManual));
    const columns = [...columnLabels].sort(([leftKey, left], [rightKey, right]) =>
      (columnSort ? sortValue(columnSortStats.get(leftKey), columnSort) - sortValue(columnSortStats.get(rightKey), columnSort) : 0)
      || comparePivotParts([left], [right], columnDirection, columnManual));
    const { right, bottom } = pivot.grandTotals;
    const dataColumns = !across ? [] : dataFirst
      ? measures.flatMap((_, index) => columns.map((_, column) => [column, index]))
      : columns.flatMap((_, column) => measures.map((_, index) => [column, index]));
    const width = across ? 1 + measures.length * (columns.length + Number(right)) : 2 + columns.length + Number(right);
    const height = header - output.r + 1 + rowsPerGroup * (rows.length + Number(bottom));
    if (output.c + width > MAX_COL || output.r + height > MAX_ROW || width * height > 5000000) {
      throw new Error('The refreshed pivot would exceed the worksheet limits.');
    }

    const oldCell = (row, col) => text(cell(row, output.c + col));
    const report = Array.from({ length: header - output.r - captionRows }, (_, row) =>
      Array.from({ length: width }, (_, col) => oldCell(output.r + row, col)));
    const blank = () => Array(width).fill('');
    const oldCategories = (output.width - 1) / measures.length - Number(right);
    const measureNames = measures.map((measure, index) => {
      const caption = dataFirst ? cell(header - 1, output.c + 1 + index * oldCategories)
        : across ? cell(header, output.c + 1 + index)
          : captions.get((header + 1 + index) * MAX_COL + output.c + 1)?.text;
      return caption || (subtotalLabels[measure.method] || measure.method)+' - '+measure.name;
    });
    const caption = blank();
    if (across) {
      const dataCaption = oldCell(header - 2, dataFirst ? 1 : 2) || text('Data');
      caption[dataFirst ? 1 : 2] = dataCaption;
      caption[dataFirst ? 2 : 1] = text(pivot.fields[1]);
      report.push(caption);
      const categories = ['', ...dataColumns.map(([column, index]) => dataFirst
        ? (column === 0 ? text(measureNames[index]) : '')
        : (index === 0 ? member(columns[column][1]) : ''))];
      const labels = [text(pivot.fields[0]), ...dataColumns.map(([column, index]) => dataFirst
        ? member(columns[column][1]) : text(measureNames[index]))];
      if (right) {
        categories.push(...measureNames.map((name, index) => oldCell(header - 1, output.width - measures.length + index)
          || text('Total ' + name)));
        labels.push(...measures.map(() => ''));
      }
      report.push(categories, labels);
    } else {
      caption[2] = text(pivot.fields[1]);
      const headings = [text(pivot.fields[0]), oldCell(header, 1), ...columns.map(([, label]) => member(label))];
      if (right) headings.push(oldCell(header, output.width - 1) || text('Total Result'));
      report.push(caption, headings);
    }

    const columnTotals = columns.map(emptyMeasures);
    const grandTotals = emptyMeasures();
    function writeMeasures(labels, totals, read) {
      if (across) {
        const entries = [...labels[0], ...dataColumns.map(([column, index]) => result(read(column, index), index))];
        if (right) entries.push(...totals.map(result));
        report.push(entries);
      } else {
        measures.forEach((_, index) => {
          const entries = labels[index].concat(columns.map((_, column) => result(read(column, index), index)));
          if (right) entries.push(result(totals[index], index));
          report.push(entries);
        });
      }
    }
    for (const row of rows) {
      const rowTotals = measures.map((_, index) => {
        const rowTotal = emptyPivotStats();
        columns.forEach(([key], column) => {
          const stats = row.columns.get(key)?.[index];
          if (stats) {
            combinePivotStats(rowTotal, stats);
            combinePivotStats(columnTotals[column][index], stats);
          }
        });
        combinePivotStats(grandTotals[index], rowTotal);
        return rowTotal;
      });
      const label = member(row.label);
      const labels = across ? [[label]] : measureNames.map((name, index) => [index === 0 ? label : '', text(name)]);
      writeMeasures(labels, rowTotals, (column, index) => row.columns.get(columns[column][0])?.[index]);
    }
    if (bottom) {
      const totalLabel = index => totalCaptions.get((output.r + output.height - rowsPerGroup + index) * MAX_COL + output.c)?.text;
      const labels = across ? [[text(totalLabel(0) || 'Total Result')]]
        : measureNames.map((name, index) => [text(totalLabel(index) || 'Total ' + name), '']);
      writeMeasures(labels, grandTotals, (column, index) => columnTotals[column][index]);
    }
    if (!current()) return;
    const bytes = enc.encode(pivot.name + '\n' + report.map(row => row.join('\t')).join('\n'));
    await run('Refreshed pivot measures', () => send('wb_resize_pivot', bytes, output.source, output.r, output.c,
      output.r + output.height - 1, output.c + output.width - 1, output.r + report.length - 1, output.c + width - 1));
  }

  function updatePivotPagePrefix(prefix, width, preset, pageName, selectedPage, numericPage) {
    const text = value => value ? 't' + value : '';
    const pageRow = () => Array.from({ length: width }, (_, index) => index === 0 ? text(pageName)
      : index === 1 ? (numericPage ? 'n'+selectedPage : text(selectedPage ?? '- all -')) : '');
    if (preset.page) {
      const index = prefix.findIndex(fields => fields[0] === text(preset.page.name) && fields[1]);
      if (index < 0) throw new Error('The saved pivot page heading could not be matched.');
      if (pageName) {
        prefix[index] = pageRow();
      } else {
        prefix.splice(index, 1);
        if (!preset.showFilter && prefix.at(-1)?.every(field => !field)) prefix.pop();
      }
    } else if (pageName) {
      if (!prefix.at(-1)?.every(field => !field)) prefix.push(Array(width).fill(''));
      prefix.splice(prefix.length - 1, 0, pageRow());
    }
  }

  async function refreshMultiAxisPivot(preset, result, current) {
    const { headers, rows, method, fields, axisColumns, axisRows, extraFields, pageName, selectedPage } = result;
    const { source, r, c, height, width } = preset.outputRange;
    const [rowField, columnField, valueField] = fields;
    const [secondRow, secondColumn] = extraFields || [preset.multiAxis?.rows[1], preset.multiAxis?.columns[1]];
    const rowFields = [rowField, secondRow].filter(Boolean), columnFields = [columnField, secondColumn].filter(Boolean);
    const { header, cell } = await readPivotHead(preset.outputRange, preset.fields[0]);
    const captionRow = header - (preset.multiAxis?.columns.length ?? 1);
    if (header === undefined || captionRow < r) throw new Error('The saved pivot headings could not be matched.');
    if (!current()) return;
    const rowFieldsCount = rowFields.length;
    const reportWidth = Math.max(headers.length, rowFieldsCount + columnFields.length);
    const text = value => value ? 't' + value : '';
    const member = part => Number.isFinite(part.number) ? 'n' + part.number : text(part.text);
    const blankRow = () => Array(reportWidth).fill('');
    const prefix = Array.from({ length: captionRow - r }, (_, row) => blankRow().map((_, col) => text(cell(r + row, c + col))));
    const changedPageField = pageName !== (preset.page?.name || '');
    const changedPage = changedPageField || selectedPage !== (preset.page?.selected ?? null);
    if (changedPage) {
      updatePivotPagePrefix(prefix, reportWidth, preset, pageName, selectedPage,result.numericPage);
    }
    const caption = blankRow();
    const changedValue = valueField !== preset.fields[2];
    caption[0] = text(method === preset.method && !changedValue ? cell(captionRow, c) : (subtotalLabels[method] || method) + ' - ' + valueField);
    columnFields.forEach((field, column) => { caption[rowFieldsCount + column] = text(field); });
    const repeated = (labels, previous, level) => previous && labels.slice(0, level + 1)
      .every((value, i) => samePivotPart(value, previous[i]));
    const top = columnFields.map((_, level) => {
      const row = blankRow(), last = level === columnFields.length - 1;
      if (last) rowFields.forEach((field, column) => { row[column] = text(field); });
      for (const [index, entry] of axisColumns.entries()) {
        if (last || entry.keys || !repeated(entry.parts, axisColumns[index - 1]?.parts, level)) {
          row[rowFieldsCount + index] = member(entry.parts[level]);
        }
      }
      if (level === 0 && preset.grandTotals.right) row[rowFieldsCount + axisColumns.length] = text(preset.grandTotals.rightLabel || 'Total Result');
      return row;
    });
    const body = rows.map((parts, index) => blankRow().map((_, column) => {
      const value = parts[column] || '';
      if (column >= rowFieldsCount) {
        if (!value) return '';
        return (value === '#VALUE!' ? 'e' : 'n') + value;
      }
      const entry = axisRows[index];
      if (!entry) return text(value);
      return entry.keys || column === rowFieldsCount - 1 || !repeated(entry.parts, axisRows[index - 1]?.parts, column)
        ? member(entry.parts[column]) : '';
    }));
    const report = [...prefix, caption, ...top, ...body];
    const data = pivotReportPrefix(preset) + report.map(row => row.join('\t')).join('\n');
    const bytes = enc.encode(data);
    const coordinates = [source, r, c, r + height - 1, c + width - 1, r + report.length - 1, c + reportWidth - 1];
    const methodIndex = pivotMethods.indexOf(method);
    let applied;
    if (changedPage) {
      const input = enc.encode([...fields, pageName, selectedPage ?? '', data].join('\0'));
      applied = await run(changedPageField ? 'Changed pivot page field' : 'Changed pivot page',
        () => send('wb_pivot_page', input, ...coordinates, methodIndex));
    } else if (extraFields) {
      const input = enc.encode([...fields, ...extraFields, data].join('\0'));
      applied = await run('Changed pivot axis fields', () => send('wb_pivot_secondary_fields', input, ...coordinates, methodIndex));
    } else if (changedValue) {
      applied = await run('Changed pivot value field', () => send('wb_pivot_value_field',
        enc.encode(valueField + '\n' + data), ...coordinates, methodIndex, 0));
    } else if (method === preset.method) {
      applied = await run('Updated pivot values', () => send('wb_resize_pivot', bytes, ...coordinates));
    } else {
      applied = await run('Changed pivot aggregation', () => send('wb_pivot_aggregate', bytes, ...coordinates, methodIndex));
    }
    if (applied < 0) throw new Error(msg.textContent);
  }

  function pivotReportPrefix(preset) {
    const name = preset.name + '\n';
    if (!preset.totalsChanged) return name;
    const { bottom, right } = preset.grandTotals;
    const mode = bottom ? (right ? 'both' : 'row') : (right ? 'column' : 'none');
    return name + '\0' + mode + '\0';
  }

  async function refreshPivotValues(preset, headers, rows, method, fields, pageName, selectedPage, current,numericPage) {
    const { source, r, c, height, width } = preset.outputRange;
    const { header, cell } = await readPivotHead(preset.outputRange, preset.fields[0]);
    if (header === undefined) throw new Error('The saved pivot headings could not be matched.');
    if (!current()) return;
    const totals = preset.grandTotals;
    const rowDirection = preset.fieldSort?.get(fields[0]) ?? 1;
    const columnDirection = preset.fieldSort?.get(fields[1]) ?? 1;
    const rowSortedByValue = pivotValueDirection(preset, fields[0], fields[2]);
    const columnSortedByValue = pivotValueDirection(preset, fields[1], fields[2]);
    const rowManual = preset.fieldManualSort?.get(fields[0]);
    const columnManual = preset.fieldManualSort?.get(fields[1]);
    const orderedRows = rows.slice(0, totals?.bottom ? -1 : rows.length);
    if (!rowSortedByValue) orderedRows.sort((a, b) => comparePivotMemberOrder(a[0], b[0], rowManual)
      || rowDirection * comparePivotLabels(a[0], b[0]));
    if (totals?.bottom) orderedRows.push(rows.at(-1));
    const sortedColumns = pivotSortColumns(totals?.right ? headers.slice(0, -1) : headers,
      columnSortedByValue ? null : (left, right) => comparePivotMemberOrder(left, right, columnManual)
        || columnDirection * comparePivotLabels(left, right));
    if (totals?.right) sortedColumns.push({ label: headers.at(-1), index: headers.length - 1 });
    const changedMethod = method !== preset.method;
    const changedValue = fields[2] !== preset.fields[2];
    const changedAxes = fields[0] !== preset.fields[0] || fields[1] !== preset.fields[1];
    const changedPageField = pageName !== (preset.page?.name || '');
    const changedPage = changedPageField || selectedPage !== (preset.page?.selected ?? null);
    if (preset.totalsChanged || totals?.bottom || totals?.right || rowSortedByValue || columnSortedByValue || rowManual || columnManual
      || changedAxes || changedMethod || changedValue || changedPage
      || width !== headers.length || (r + height - header - 1) !== rows.length) {
      const captionRow = header > r ? header - 1 : r;
      const measure = header > r && !changedMethod && !changedValue ? cell(captionRow, c) : (subtotalLabels[method] || method) + ' - ' + fields[2];
      const axis = header > r && fields[1] === preset.fields[1] ? cell(captionRow, c + 1) : fields[1];
      const text = value => value ? 't' + value : '';
      const prefix = Array.from({ length: captionRow - r }, (_, row) => headers.map((_, col) => text(cell(r + row, c + col))));
      if (changedPage) {
        updatePivotPagePrefix(prefix, headers.length, preset, pageName, selectedPage,numericPage);
      }
      const caption = headers.map((_, index) => index === 0 ? text(measure) : index === 1 ? text(axis) : '');
      const headerFields = [text(headers[0]), ...sortedColumns.map(item => text(item.label))];
      const dataRows = orderedRows.map(values => [text(values[0]),
        ...sortedColumns.map(item => values[item.index] === '' ? '' : 'n' + values[item.index])]);
      const newBottom = r + prefix.length + dataRows.length + 1;
      const newRight = c + headers.length - 1;
      const data = pivotReportPrefix(preset) + [...prefix, caption, headerFields, ...dataRows].map(row => row.join('\t')).join('\n');
      const coordinates = [source, r, c, r + height - 1, c + width - 1, newBottom, newRight];
      const bytes = enc.encode(data);
      let result;
      if (changedPage) {
        const input = enc.encode([...fields, pageName, selectedPage ?? '', data].join('\0'));
        const status = changedPageField ? 'Changed pivot page field' : 'Changed pivot page';
        result = await run(status, () => send('wb_pivot_page', input, ...coordinates, pivotMethods.indexOf(method)));
      } else if (changedAxes || changedValue) {
        const status = changedAxes ? 'Changed pivot layout' : 'Changed pivot value field';
        result = await run(status, () => send('wb_pivot_layout', enc.encode([...fields, data].join('\0')),
          ...coordinates, pivotMethods.indexOf(method)));
      } else if (changedMethod) {
        result = await run('Changed pivot aggregation', () => send('wb_pivot_aggregate', bytes, ...coordinates, pivotMethods.indexOf(method)));
      } else {
        result = await run('Resized pivot', () => send('wb_resize_pivot', bytes, ...coordinates));
      }
      if (result < 0) throw new Error(msg.textContent);
      return;
    }
    const columns = new Map(headers.slice(1).map((label, i) => [label, i + 1]));
    const order = Array.from({ length: width - 1 }, (_, i) => columns.get(cell(header, c + i + 1)));
    const groups = new Map(rows.map(row => [row[0], row]));
    const previous = [];
    for (let first = header + 1; first < r + height; first += 256) {
      const names = new Map(), size = Math.min(256, r + height - first);
      await screenCells(source, first, c, size, 1, names);
      if (!current()) return;
      for (let row = first; row < first + size; row++) {
        previous.push(names.get(row * MAX_COL + c)?.text ?? '');
      }
    }
    if (!current()) return;
    const sameColumns = order.every(index => index !== undefined) && new Set(order).size === order.length;
    const sameRows = previous.every(label => groups.has(label)) && new Set(previous).size === previous.length;
    let firstRow = header + 1, firstColumn = c + 1;
    let output;
    if (sameColumns && sameRows) {
      output = previous.map(label => order.map(index => groups.get(label)[index]).join('\t'));
    } else {
      const text = label => "'" + label;
      firstRow = header;
      firstColumn = c;
      output = [[text(headers[0]), ...sortedColumns.map(item => text(item.label))].join('\t'),
        ...orderedRows.map(values => [text(values[0]), ...sortedColumns.map(item => values[item.index])].join('\t'))];
    }
    const updated = await run('Updated pivot values', () => send('wb_paste',
      enc.encode(output.join('\n')), source, firstRow, firstColumn));
    if (updated < 0) throw new Error(msg.textContent);
  }

  async function chartVector(chart, address, owner) {
    if (!address) return [];
    const limit = 500;
    const cached = chart.embeddedVector(address, limit);
    if (cached !== undefined) return cached;
    const { source, r, c, height, width } = localRange(address, owner);
    if (Math.min(height, width) > 1) throw new Error('This chart needs a single row or column of data.');
    const cells = new Map();
    await screenCells(source, r, c, Math.min(height, limit), Math.min(width, limit), cells);
    const values = Array.from({ length: Math.min(height * width, limit) }, (_, i) =>
      cells.get((r + (height > 1 ? i : 0)) * MAX_COL + c + (width > 1 ? i : 0)));
    return values;
  }

  function chartRangeText(chart) {
    try {
      const category = localRange(chart.categories);
      if (category.width !== 1 || category.r < 1) return '';
      const consecutive = chart.series.every(({ label, values }, index) => {
        if (!label) return false;
        const heading = localRange(label), data = localRange(values);
        return heading.source === category.source && data.source === category.source
          && heading.r === category.r - 1 && data.r === category.r
          && heading.c === category.c + index + 1 && data.c === heading.c
          && heading.width === 1 && heading.height === 1 && data.width === 1 && data.height === category.height;
      });
      if (!consecutive) return '';
      const first = colName(category.c) + category.r;
      const last = colName(category.c + chart.series.length) + (category.r + category.height);
      const prefix = category.source === sheet ? '' : "'" + info.sheets[category.source].name.replaceAll("'", "''") + "'.";
      return prefix + first + ':' + last;
    } catch {
      return '';
    }
  }

  function seriesAddressText(address) {
    if (!address) return '';
    const { source, r, c, height, width } = localRange(address);
    const first = colName(c) + (r + 1);
    const last = colName(c + width - 1) + (r + height);
    const prefix = source === sheet ? '' : "'" + info.sheets[source].name.replaceAll("'", "''") + "'.";
    return prefix + first + (first === last ? '' : ':' + last);
  }

  const mmToPixel = 96 / 25.4;
  const frameKey = path => path.replace(/^\.\//,'');
  function placedObject(object,index) {
    const next = info.frameEdits?.find(([owner,path]) => owner===index && path===frameKey(object.path));
    if (!next) return object;
    const [x,y,width,height] = next[2].map(n => n*mmToPixel/100);
    return { ...object, placement:{x,y,width,height} };
  }
  function savePlacement(object, owner, values) {
    return run('Changed position and size', () => send('wb_place_frame',enc.encode(object.path),owner,...values));
  }

  // The title strip moves the object. Dragging the corner changes its size.
  // Commit once on release. The guide itself never mutates workbook state.
  let frameDrag = null;
  const frameGuide = document.createElement('div');
  frameGuide.id='frameGuide';
  frameGuide.hidden=true;
  $('gridwrap').append(frameGuide);
  function frameHit(e) {
    if (editing || !info || info.sheets[sheet].protected || freezeRows || freezeCols) return;
    const b=scroller.getBoundingClientRect();
    const x=(e.clientX-b.left)/magnification, y=(e.clientY-b.top)/magnification;
    if (x<headW || y<headH) return;
    for (const obj of chartObjects(sheet).reverse()) {
      const f=obj.placement;
      if (!f || f.row!==undefined || !sheetChartImages.get(obj.path)?.image) continue;
      const left=headW+f.x-scrollX(), top=headH+f.y-scrollY();
      const dx=x-left, dy=y-top;
      if (dx<0 || dy<0 || dx>f.width || dy>f.height) continue;
      const size=dx>=f.width-16 && dy>=f.height-16;
      if (size || dy<28) return { obj, size, left, top, owner:sheet, version:documentVersion, x:e.clientX, y:e.clientY };
      return;
    }
  }
  function drawFrameGuide(e) {
    const drag=frameDrag, f=drag.obj.placement;
    const dx=(e.clientX-drag.x)/magnification, dy=(e.clientY-drag.y)/magnification;
    const x=clamp(f.x+(drag.size?0:dx),0,10000*mmToPixel);
    const y=clamp(f.y+(drag.size?0:dy),0,10000*mmToPixel);
    const width=clamp(f.width+(drag.size?dx:0),12*mmToPixel,2000*mmToPixel);
    const height=clamp(f.height+(drag.size?dy:0),16*mmToPixel,2000*mmToPixel);
    drag.values=[x,y,width,height].map(n=>Math.round(n*100/mmToPixel));
    Object.assign(frameGuide.style,{ left:(drag.left+x-f.x)+'px', top:(drag.top+y-f.y)+'px', width:width+'px',height:height+'px' });
    frameGuide.hidden=false;
  }
  function cancelFrameDrag() { frameGuide.hidden=true; frameDrag=null; }
  window.addEventListener('blur',cancelFrameDrag);
  window.addEventListener('keydown', e => { if (e.key==='Escape' && frameDrag) cancelFrameDrag(); });
  scroller.addEventListener('mousemove', e => {
    if (frameDrag || resizing || dragging) return;
    const hit=frameHit(e);
    scroller.style.cursor=hit ? hit.size ? 'nwse-resize' : 'move' : '';
  });

  function chartObjects(index) {
    const authored = info.insertedCharts.filter(([target]) => target === index).map(([, path, title, geometry]) => {
      const [x, y, width, height] = geometry.map(millimetres => millimetres * 96 / 25.4);
      return { path, name: title || 'Chart ' + path.slice('HartChart'.length), placement: { x, y, width, height } };
    });
    return [...(display?.sheets[index]?.objects || []), ...authored].map(object=>placedObject(object,index));
  }

  // A format edit affects only the selected cells, independently of their input.
  const formatForm = $('formatForm'), formatDialog = $('formatDialog');
  const faces = ['Arial', 'Calibri', 'Cambria', 'Courier New', 'Georgia', 'Liberation Sans', 'Liberation Serif', 'Segoe UI', 'Times New Roman', 'Verdana'];
  for (const list of [$('quickFont'), formatForm.elements.font]) {
    for (const font of faces) list.add(new Option(font));
  }
  for (const pt of [8, 9, 10, 11, 12, 14, 16, 18, 20, 24, 28, 36, 48, 72]) $('quickSize').add(new Option(String(pt)));

  function cellStyleName(r, c, origin) {
    const name = info.cellFormats?.[sheet * 2 ** 32 + c * MAX_ROW + r];
    if (name || !display || origin === '-') return name || '';
    if (origin && !String(origin).startsWith('@')) {
      const key = Number(origin);
      return display.styleName(Math.floor(key / 2 ** 32), key % MAX_ROW, Math.floor(key / MAX_ROW) % 4096);
    }
    return display.styleName(sheet, originalIndex(r, true, true), originalIndex(c, false, true));
  }

  function currentFormat(name = cellStyleName(sel.r, sel.c)) {
    const p = display?.catalog.resolve(name) || {};
    return {
      font: p.family?.split(',')[0].replaceAll('"', '') || 'Arial',
      size: Math.max(5, Math.round((p.size || 13.333) * 1.5) / 2),
      bold: p.weight === 'bold' || Number(p.weight) >= 600, italic: !!p.slant && p.slant !== 'normal',
      underline: !!p.underline, doubleUnderline:!!p.underline && !!p.doubleUnderline, strike: !!p.strike, wrap: !!p.wrap, fit: !!p.shrinkToFit,
      ink: p.foreground || '#1f1f1f', fill: p.background && p.background !== 'transparent' ? p.background : '#ffffff',
      align: p.align || 'auto', vertical: p.vertical || 'bottom', rotation: p.rotation || 0,
    };
  }
  function chooseField(el, value) {
    if (el.type === 'checkbox') { el.checked = value; return; }
    if (el.tagName === 'SELECT' && ![...el.options].some(o => o.value === String(value))) el.add(new Option(String(value)));
    el.value = value;
  }
  const alignmentButtons={alignLeft:'left',alignCentre:'center',alignRight:'right',alignJustify:'justify'};
  for (const [id,align] of Object.entries(alignmentButtons)) {
    $(id).onclick=async()=>{
      if (await applyFormat({align})) scroller.focus();
    };
  }
  for (const [id,indentStep] of [['indentLess',-1],['indentMore',1]]) {
    $(id).onclick=async()=>{
      if (await applyFormat({align:'left',indentStep})) scroller.focus();
    };
  }
  let repeatableFormat=null;
  function canRepeatFormat() {
    return !!repeatableFormat && !info.sheets[sheet].protected && repeatableFormat.name===info.latestCellFormat;
  }
  async function repeatFormat() {
    if (!canRepeatFormat()) return say('Apply a cell format before repeating it.');
    if (await applyFormat({...repeatableFormat.patch})) scroller.focus();
  }
  $('repeatFormat').onclick=repeatFormat;
  function syncFormat() {
    $('repeatFormat').disabled=!canRepeatFormat();
    const f = currentFormat();
    for (const key of ['Font', 'Size', 'Ink', 'Fill']) chooseField($('quick' + key), f[key.toLowerCase()]);
    for (const key of ['Bold', 'Italic', 'Underline']) $('quick' + key).setAttribute('aria-pressed', f[key.toLowerCase()]);
    for (const [id,align] of Object.entries(alignmentButtons))
      $(id).setAttribute('aria-pressed',String(f.align===align));
    for (const button of $('alignmentCard').querySelectorAll('button'))
      button.disabled=info.sheets[sheet].protected;
    for (const el of $('formatCard').querySelectorAll('input, button, select')) el.disabled = info.sheets[sheet].protected;
  }
  let paintSource=null;
  function stopPainting() {
    paintSource=null;
    $('paintFormat').setAttribute('aria-pressed','false');
    $('paintFormat').textContent='Paint format';
    $('repeatPaint').textContent='Keep painting';
    $('repeatPaint').hidden=true;
    $('repeatPaint').setAttribute('aria-pressed','false');
    scroller.classList.remove('painting');
  }
  function repeatPainting(enabled) {
    paintSource.repeat=enabled;
    $('repeatPaint').hidden=false;
    $('repeatPaint').setAttribute('aria-pressed',String(enabled));
    $('repeatPaint').textContent=enabled?'Stop painting':'Keep painting';
  }
  $('repeatPaint').onclick=()=>{
    if (!paintSource) return;
    if (paintSource.repeat) {
      stopPainting();
      say('Format painting stopped.');
    } else {
      repeatPainting(true);
      say('Select each destination. Escape stops format painting.');
    }
    scroller.focus();
  };
  $('paintFormat').onclick=async event=>{
    if (paintSource) return paintSelection();
    const version=documentVersion, owner=sheet;
    await finishEdit();
    if (sheet!==owner || version!==documentVersion || editing) return;
    const {r1,c1,r2,c2}=box(), height=r2-r1+1, width=c2-c1+1;
    if (height*width>100000) return say('Select up to 100,000 source cells.',true);
    const source=display || await CalcDisplay.load('','','');
    const cells=new Map();
    await screenCells(owner,r1,c1,height,width,cells);
    const current=box();
    if (version!==documentVersion || sheet!==owner || r1!==current.r1 || c1!==current.c1 ||
        r2!==current.r2 || c2!==current.c2) return;
    display=source;
    try {
      const seen=new Map(), pattern=[], definitions=[];
      for (let r=r1;r<=r2;r++) for (let c=c1;c<=c2;c++) {
        const base=cellStyleName(r,c,cells.get(r*MAX_COL+c)?.origin);
        if (!seen.has(base)) {
          if (source.catalog.rules(base).length)
            return say('Choose a source without conditional formatting.',true);
          seen.set(base,seen.size);
        }
        pattern.push(seen.get(base));
      }
      let bytes=0;
      for (const base of seen.keys()) {
        const style=source.catalog.register(source.catalog.derive(base,{}));
        if ((bytes+=enc.encode(style).length)>8388608) return say('Choose a smaller style pattern.',true);
        definitions.push(style);
      }
      paintSource={version,pattern,height,width,definitions};
      repeatPainting(event.shiftKey);
      $('paintFormat').setAttribute('aria-pressed','true');
      $('paintFormat').textContent='Apply format';
      scroller.classList.add('painting');
      scroller.focus();
      say('Format from '+cellLabel(r1,c1)+(height*width>1?':'+cellLabel(r2,c2):'')+'. Drag over cells or select a range and press Enter. Escape cancels.');
    } catch(error) {say(error.message,true);}
  };
  async function paintSelection() {
    if (!paintSource) return;
    const {version,pattern,height,width,definitions,repeat}=paintSource;
    if (!repeat) stopPainting();
    if (version!==documentVersion) return;
    const {r1,c1,r2,c2}=box(),owner=sheet;
    const count=(r2-r1+1)*(c2-c1+1);
    if (count>100000 || info.sheets[owner].protected)
      return say('Choose up to 100,000 cells on an unprotected sheet.',true);
    if ((r2-r1+1)%height || (c2-c1+1)%width)
      return say('Select a multiple of '+height+' rows by '+width+' columns. No formats changed.',true);
    const cells=new Map();
    await screenCells(owner,r1,c1,r2-r1+1,c2-c1+1,cells);
    if (version!==documentVersion || owner!==sheet) return;
    const checked=new Set();
    for (let r=r1;r<=r2;r++) for (let c=c1;c<=c2;c++) {
      const base=cellStyleName(r,c,cells.get(r*MAX_COL+c)?.origin);
      if (checked.has(base)) continue;
      checked.add(base);
      if (display.catalog.rules(base).length)
        return say('The destination contains conditional formatting. The selection is unchanged.',true);
    }
    const indices=[];
    for (let r=0;r<=r2-r1;r++) for (let c=0;c<=c2-c1;c++)
      indices.push(pattern[(r%height)*width+c%width]);
    const payload=enc.encode([indices.join(','),...definitions].join('\0'));
    const result=await send('wb_format',payload,owner,r1,c1,r2,c2);
    if (result.result<0) return say(result.text,true);
    await refresh();
    say('Painted '+int(count)+(count===1?' cell.':' cells.')+(repeat && paintSource?' Escape stops painting.':''));
    if (document.activeElement===$('paintFormat')) scroller.focus();
  }

  const tableStyle=$('tableStyle');
  function tablePatches() {
    const [head,stripe,edge]={
      green:['#155e47','#e6f3ed','#94bca9'],
      blue:['#184b7c','#e7f2fc','#92b8d5'],
      black:['#000000','#eeeeee','#999999']
    }[$('tablePalette').value];
    const columns=$('tableFirst').checked, bands=$('tableBands').checked;
    const border=$('tableEdges').checked?{border:'all',edge}:{};
    const header={fill:head,ink:'#ffffff',bold:true,...border};
    const plain={fill:'#ffffff',ink:'#000000',...border};
    const alternate={...plain,fill:stripe};
    return (r,c)=>r===0 || (columns && c===0) ? header : bands && r%2===0 ? alternate : plain;
  }
  function previewTable() {
    const patch=tablePatches();
    for (const row of $('tableSample').rows) for (const cell of row.cells) {
      const style=patch(row.rowIndex,cell.cellIndex);
      cell.style.backgroundColor=style.fill;
      cell.style.color=style.ink;
      cell.style.fontWeight=style.bold?'bold':'normal';
      cell.style.border=style.border?'1px solid '+style.edge:'none';
    }
  }
  $('tableStyleForm').onchange=previewTable;
  $('tableCancel').onclick=()=>tableStyle.close();
  $('autoFormat').onclick=async()=>{
    await finishEdit();
    if (editing || info.sheets[sheet].protected) return;
    const area=box(), {r1,c1,r2,c2}=area;
    if (r2-r1<2 || c2-c1<2) return say('Select at least three rows and three columns including headings.',true);
    if ((r2-r1+1)*(c2-c1+1)>100000) return say('Select up to 100,000 cells to format.',true);
    $('tableStyleArea').textContent=colName(c1)+(r1+1)+':'+colName(c2)+(r2+1);
    previewTable();
    const version=documentVersion, owner=sheet;
    $('tableStyleForm').onsubmit=async e=>{
      e.preventDefault();
      if (version!==documentVersion || owner!==sheet || $('tableApply').disabled) return;
      $('tableApply').disabled=true;
      try {
        if (await applyFormat({},area,tablePatches())) tableStyle.close();
      } finally { $('tableApply').disabled=false; }
    };
    say("");
    tableStyle.showModal();
  };

  // Both reading a cell's base style and installing its replacement are
  // asynchronous. Serialise the entire operation, including the refresh.
  function applyFormat(patch, area = box(), pattern = null) {
    const version=documentVersion, owner=sheet;
    const job=formatQueue.then(()=>{
      if (version!==documentVersion || owner!==sheet) return false;
      const resolved=typeof patch==='function'?patch():patch;
      return applyCellFormat(resolved,area,pattern);
    });
    formatQueue=job.catch(reportError);
    return job;
  }
  async function applyCellFormat(patch, area, pattern) {
    const { r1, c1, r2, c2 } = area, target = sheet, version = documentVersion;
    if ((r2 - r1 + 1) * (c2 - c1 + 1) > 100000) {
      say('Select up to 100,000 cells to format.', true);
      return false;
    }
    await finishEdit();
    const source = display || await CalcDisplay.load('', '', '');
    if (version !== documentVersion || target !== sheet) return false;
    display = source;
    const cells = new Map(), indices = [], defs = [], seen = new Map();
    // Recover the original formatting of moved cells too.
    await screenCells(target, r1, c1, r2 - r1 + 1, c2 - c1 + 1, cells);
    if (version !== documentVersion || target !== sheet) return false;
    for (let r = r1; r <= r2; r++) for (let c = c1; c <= c2; c++) {
      const base = cellStyleName(r, c, cells.get(r * MAX_COL + c)?.origin);
      // Reuse one derived style per original style and table role.
      const change=pattern ? pattern(r-r1,c-c1) : patch;
      if (!seen.has(change)) seen.set(change,new Map());
      const styles=seen.get(change);
      if (!styles.has(base)) {
        const next = source.catalog.derive(base, change);
        styles.set(base, defs.length);
        defs.push(source.catalog.register(next));
      }
      indices.push(styles.get(base));
    }
    const payload = enc.encode([indices.join(','), ...defs].join('\0'));
    const { result, text } = await send('wb_format', payload, target, r1, c1, r2, c2);
    if (result < 0) { say(text, true); return false; }
    // The generated style identifies the history entry. Repeat only the
    // requested changes so other properties on the target survive.
    repeatableFormat=pattern || patch.rules || patch.named ? null : {name:defs[0].split('\n',1)[0],patch:{...patch}};
    await refresh();
    say('Formatted ' + int(result) + (result === 1 ? ' cell.' : ' cells.'));
    if ($('formatCard').contains(document.activeElement)) scroller.focus();
    return true;
  }

  for (const key of ['Font', 'Size', 'Ink', 'Fill']) {
    $('quick' + key).onchange = e => applyFormat({ [key.toLowerCase()]: e.target.value });
  }
  for (const key of ['Bold', 'Italic', 'Underline']) {
    const field = key.toLowerCase();
    $('quick' + key).onclick = () => {
      const {r,c}=sel;
      return applyFormat(()=>({[field]:!currentFormat(cellStyleName(r,c))[field]}));
    };
  }
  $('quickBorder').onclick = () => applyFormat({ border: 'all', edge: '#415f56' });
  $('quickPercent').onclick = () => applyFormat({ number: 'percent', digits: 2 });
  $('quickCurrency').onclick = () => applyFormat({ number: 'currency', currency: '£', digits: 2 });

  const styleDialog = $('stylesDialog'), styleChoice = $('styleChoice');
  for (const face of faces) $('styleFace').add(new Option(face));
  function renderStyle(dirty) {
    const name = styleChoice.value, sample = $('stylePreview');
    $('styleProblem').textContent = '';
    $('styleName').disabled = !!name;
    $('styleSave').textContent = name ? 'Update style' : 'Save style';
    $('styleSave').disabled = !!name && !dirty;
    $('styleApply').disabled = !name || dirty;
    sample.textContent = $('styleName').value.trim() || 'Quarterly totals';
    Object.assign(sample.style, {
      color: $('styleInk').value, backgroundColor: $('styleFill').value,
      fontFamily: $('styleFace').value, fontSize: $('styleSize').value + 'pt',
      fontWeight: $('styleBold').checked ? 'bold' : 'normal',
      fontStyle: $('styleItalic').checked ? 'italic' : 'normal',
      textDecoration: $('styleUnderline').checked ? 'underline' : 'none',
    });
    $('styleHint').textContent = !name ? 'Save a style first, then apply it to one or more selections.'
      : dirty ? 'Updating this style changes all cells that use it.' : 'Apply this style to the current selection or edit its settings.';
  }
  function chooseStyle(name) {
    const catalog = display.catalog;
    styleChoice.replaceChildren(new Option('New style…', ''));
    for (const [key,label] of catalog.namedChoices()) styleChoice.add(new Option(label,key));
    styleChoice.value = name || '';
    const settings = name ? currentFormat(name) : currentFormat();
    $('styleName').value = name ? catalog.choices.get(name) : '';
    chooseField($('styleFace'),settings.font);
    for (const key of ['Size','Bold','Italic','Underline','Ink','Fill']) chooseField($('style'+key),settings[key.toLowerCase()]);
    renderStyle(false);
  }
  $('cellStyles').onclick = async () => {
    await finishEdit();
    display ||= await CalcDisplay.load('', '', '');
    $('styleTarget').textContent = nameBox.value;
    chooseStyle(display.catalog.assigned(cellStyleName(sel.r,sel.c)) || display.catalog.namedChoices()[0]?.[0]);
    styleDialog.showModal();
  };
  styleChoice.onchange = () => chooseStyle(styleChoice.value);
  $('stylesForm').oninput = e => { if (e.target !== styleChoice) renderStyle(true); };
  $('stylesForm').onsubmit = async e => {
    e.preventDefault();
    const label = $('styleName').value.trim(), catalog = display.catalog;
    if (!label || /[\u0000-\u001f\ufffe\uffff]/.test(label)) return $('styleProblem').textContent = 'Enter a style name.';
    if ([...catalog.choices].some(([key,n]) => key !== styleChoice.value && n.toLowerCase() === label.toLowerCase()) ||
        label.toLowerCase() === 'default') return $('styleProblem').textContent = 'This style name is already in use.';
    const [name,xml] = catalog.namedStyle(styleChoice.value,label,{
      font:$('styleFace').value, size:$('styleSize').value, bold:$('styleBold').checked, italic:$('styleItalic').checked,
      underline:$('styleUnderline').checked, ink:$('styleInk').value, fill:$('styleFill').value,
    });
    const reply = await send('wb_define_style',enc.encode(name + '\0' + xml),sheet);
    if (reply.result < 0) return $('styleProblem').textContent = reply.text;
    await refresh();
    chooseStyle(name);
    $('styleHint').textContent = 'Saved ' + label + '. All linked cells use its current settings.';
  };
  $('styleApply').onclick = async () => {
    if (styleChoice.value && await applyFormat({named:styleChoice.value})) styleDialog.close();
  };
  $('stylesClose').onclick = () => styleDialog.close();
  styleDialog.onclose = () => { if (!editing && document.activeElement !== nameBox) scroller.focus(); };

  async function openFormats() {
    await finishEdit();
    if (info.sheets[sheet].protected) return say('This sheet is protected.', true);
    const fields = formatForm.elements, changed = new Set(), area = box();
    formatForm.reset();
    for (const [key, value] of Object.entries(currentFormat())) chooseField(fields[key], value);
    $('formatRange').textContent = nameBox.value;
    const version = documentVersion, target = sheet;
    const source = display || await CalcDisplay.load('', '', '');
    if (version !== documentVersion || target !== sheet) return;
    display = source;
    const unlocked=display.catalog.resolve(cellStyleName(sel.r,sel.c))?.editableInput;
    const permissionHint=()=>{
      const hint=area.r1===area.r2 && area.c1===area.c2
        ? (unlocked?'This cell permits input on a protected sheet.':'This cell locks with the sheet.')
        : 'Choose an option to change the entire selection.';
      $('permissionHint').textContent=fields.permission.value==='none'
        ? 'After you protect the sheet, these cells will still accept input.'
        : fields.permission.value==='protected' ? 'These cells will lock when you protect the sheet.' : hint;
    };
    fields.permission.onchange=permissionHint;
    permissionHint();
    const currentCode = display.catalog.formatCode(cellStyleName(sel.r, sel.c));
    fields.code.value = currentCode || '#,##0.00';
    if (currentCode) fields.number.value = 'custom';
    const sampleCell = new Map();
    await screenCells(sheet, sel.r, sel.c, 1, 1, sampleCell);
    if (version !== documentVersion || target !== sheet) return;
    const raw = sampleCell.get(sel.r * MAX_COL + sel.c)?.raw;
    const sample = $('formatSample');
    const preview = () => {
      const category = fields.number.value;
      const custom = category === 'custom';
      $('codeBox').hidden = !custom;
      fields.code.disabled = !custom;
      $('codeError').textContent = '';
      $('fractionNote').hidden=true;
      $('applyFormat').disabled = false;
      fields.currency.disabled = category !== 'currency';
      fields.digits.disabled = !['number', 'grouped', 'percent', 'currency'].includes(category);
      const value = 1234.56;
      sample.textContent = category === 'date' ? '2026-01-15' : category === 'time' ? '14:30:00'
        : (category === 'currency' ? fields.currency.value : '') +
          (category === 'percent' ? 0.125 : value).toLocaleString('en-GB', {
            style: category === 'percent' ? 'percent' : 'decimal',
            minimumFractionDigits: clamp(Math.round(Number(fields.digits.value)), 0, 12),
            useGrouping: ['currency', 'grouped'].includes(category),
          });
      let codeInk;
      if (custom) {
        try {
          const result = display.catalog.previewCode(fields.code.value, raw ? Number(raw) : value, info.nullDate);
          sample.textContent = result.text;
          codeInk = result.foreground;
          $('fractionNote').hidden=!result.fixed;
        } catch (error) {
          sample.textContent = '';
          $('codeError').textContent = error.message;
          $('applyFormat').disabled = true;
        }
      }
      Object.assign(sample.style, {
        fontFamily: fields.font.value, fontSize: fields.size.value + 'pt', fontWeight: fields.bold.checked ? 'bold' : 'normal',
        fontStyle: fields.italic.checked ? 'italic' : 'normal', color: codeInk || fields.ink.value, backgroundColor: fields.fill.value,
        textDecorationStyle: fields.doubleUnderline.checked ? 'double' : 'solid',
        textDecorationLine: [fields.underline.checked ? 'underline' : '', fields.strike.checked ? 'line-through' : ''].join(' ').trim() || 'none',
        transform: 'rotate(' + (-fields.rotation.value) + 'deg)',
        border: fields.border.value === 'all' ? '1px solid ' + fields.edge.value : 'none',
      });
      if (fields.border.value === 'bottom') sample.style.borderBottom = '1px solid ' + fields.edge.value;
    };
    const examples=$('codeExample');
    const syncExample=()=>{
      examples.value=fields.code.value;
      if (examples.selectedIndex<0) examples.value='';
    };
    syncExample();
    examples.onchange=()=>{
      if (!examples.value) return;
      fields.code.value=examples.value;
      changed.add('code');
      preview();
    };
    formatForm.oninput = e => {
      if (e.target===examples) return;
      const key = e.target.name;
      if (key==='code') syncExample();
      changed.add(key);
      if (key==='doubleUnderline' || key==='underline') {
        if (key==='doubleUnderline' && fields.doubleUnderline.checked) fields.underline.checked=true;
        if (!fields.underline.checked) fields.doubleUnderline.checked=false;
        changed.add('underline');
        changed.add('doubleUnderline');
      }
      if ((key === 'wrap' || key === 'fit') && e.target.checked) {
        const other = key === 'wrap' ? 'fit' : 'wrap';
        fields[other].checked = false;
        changed.add(other);
      }
      preview();
    };
    formatForm.onsubmit = async e => {
      e.preventDefault();
      const patch = {};
      for (const key of changed) {
        const el = fields[key];
        patch[key] = el.type === 'checkbox' ? el.checked : el.value;
      }
      if ($('applyFormat').disabled) return;
      if (fields.number.value === 'custom' && (changed.has('number') || changed.has('code'))) {
        Object.assign(patch, { number: 'custom', code: fields.code.value });
      }
      if (!patch.permission) {delete patch.permission;changed.delete('permission');}
      if (patch.number) Object.assign(patch, { digits: fields.digits.value, currency: fields.currency.value });
      if (patch.border) patch.edge = fields.edge.value;
      if (!changed.size || await applyFormat(patch, area)) formatDialog.close();
    };
    $('clearFormat').onclick = async () => { if (await applyFormat({ clear: true }, area)) formatDialog.close(); };
    preview();
    formatDialog.showModal();
  }
  $('cancelFormat').onclick = () => formatDialog.close();
  $('formatCells').onclick = openFormats;
  formatDialog.onclose = () => { if (!editing && document.activeElement !== nameBox) scroller.focus(); };
  scroller.addEventListener('contextmenu', e => {
    if (readOnlyFile) { e.preventDefault(); return; }
    if (editing) return;
    const at = cellAt(e);
    if (!at || at.rowHead || at.colHead) return;
    e.preventDefault();
    const a = box();
    if (at.r < a.r1 || at.r > a.r2 || at.c < a.c1 || at.c > a.c2) select(at.r, at.c, false, false);
    openFormats();
  });

  for (const [id, step] of [['decLess', -1], ['decMore', 1]]) $(id).onclick = () => {
    const patch = display?.precision(cellStyleName(sel.r, sel.c)) || { number: 'number', digits: 0 };
    patch.digits = clamp(patch.digits + step, 0, 12);
    applyFormat(patch);
  };

  // ODF style maps keep a reference origin and ordered named style targets.
  const ruleList = $('ruleList'), rulesDialog = $('rulesDialog');
  const ruleRows = () => Array.from(ruleList.children);
  const ruleControl = (row, name) => row.querySelector('.rule-' + name);
  function orderRules() {
    const rows = ruleRows();
    rows.forEach((row, i) => {
      row.querySelector('legend').textContent = 'Rule ' + (i + 1);
      ruleControl(row, 'up').disabled = !i;
      ruleControl(row, 'down').disabled = i === rows.length - 1;
    });
    $('addRule').disabled = rows.length >= 3;
    $('removeRules').disabled = !rows.length;
    $('ruleError').textContent = '';
  }

  function addRule({ test = '>', value = '', upper = '', target = 'HartPositive' } = {}) {
    const row = $('ruleTemplate').content.firstElementChild.cloneNode(true);
    const field = key => ruleControl(row, key);
    field('test').value = test;
    field('value').value = value;
    field('upper').value = upper;
    for (const [name, label] of display.catalog.choices) field('style').add(new Option(label, name));
    field('style').value = target;
    if (!field('test').value || !field('style').value) throw new Error('This file uses a rule or style outside the editor.');
    const update = () => {
      const op = field('test').value, interval = op === 'between' || op === 'outside';
      field('upper').hidden = !interval;
      field('upper').required = interval;
      field('value').placeholder = interval ? 'Lower bound' : op === 'formula' ? '=B2>10' : '10, $B2 or "text"';
      const preview = field('preview'), style = display.catalog.resolve(field('style').value);
      preview.textContent = field('style').selectedOptions[0].textContent + '  ·  ' + (field('value').value || 'Sample');
      Object.assign(preview.style, { backgroundColor: style.background || '#f2f6f4', color: style.foreground || '#20362c',
        fontWeight: style.weight || 'normal', fontStyle: style.slant || 'normal' });
    };
    row.oninput = update;
    field('up').onclick = () => { ruleList.insertBefore(row, row.previousElementSibling); orderRules(); };
    field('down').onclick = () => { row.nextElementSibling.after(row); orderRules(); };
    field('remove').onclick = () => { row.remove(); orderRules(); };
    ruleList.append(row);
    update();
    orderRules();
  }

  async function ruleFormula(input, fromFile, rows = 0, cols = 0) {
    const { result, text } = await send('wb_validation_formula', enc.encode(input), Number(fromFile), rows, cols);
    if (result < 0) throw new Error(text);
    return text;
  }

  async function readRule({ expression, base, target }, area) {
    const source = expression.replace(/^(?:of|oooc):/, '').trim();
    const origin = base ? localRange(base) : { r: area.r1, c: area.c1 };
    const convert = operand => ruleFormula(operand, true, area.r1 - origin.r, area.c1 - origin.c);
    const formula = /^is-true-formula\((.+)\)$/i.exec(source);
    if (formula) return { target, test: 'formula', value: '=' + await convert(formula[1]) };
    const interval = /^cell-content-is-(not-)?between\(([^,;]+)[,;]([^)]+)\)$/i.exec(source);
    if (interval && [interval[2], interval[3]].every(v => numericLiteral.test(v.trim()))) {
      return { target, test: interval[1] ? 'outside' : 'between', value: interval[2].trim(), upper: interval[3].trim() };
    }
    const cmp = /^cell-content\(\)\s*(<=|>=|!=|<>|=|<|>)\s*(.+)$/i.exec(source);
    if (cmp) {
      const value = cmp[2].trim();
      if (numericLiteral.test(value) || /^"(?:[^"]|"")*"$/.test(value) || /^\[.+\]$/.test(value)) {
        return { target, test: cmp[1] === '<>' ? '!=' : cmp[1], value: value.startsWith('[') ? await convert(value) : value };
      }
    }
    throw new Error('This rule cannot be edited here. Its original definition is unchanged.');
  }

  async function writeRule(row, base) {
    const get = key => ruleControl(row, key).value.trim();
    const test = get('test'), value = get('value'), target = get('style');
    const numeric = v => numericLiteral.test(v) && Number.isFinite(Number(v));
    let expression;
    if (test === 'formula') {
      expression = 'is-true-formula(' + await ruleFormula(value.replace(/^=/, ''), false) + ')';
    } else if (test === 'between' || test === 'outside') {
      const upper = get('upper');
      if (!numeric(value) || !numeric(upper) || +value > +upper) throw new Error('Enter two numbers in ascending order.');
      expression = 'cell-content-is-' + (test === 'outside' ? 'not-' : '') + 'between(' + value + ',' + upper + ')';
    } else {
      let operand = value;
      if (/^\$?[A-Z]{1,3}\$?[1-9]\d*$/i.test(value)) {
        localRange(value);
        operand = await ruleFormula(value, false);
      } else if (!numeric(value) && !(['=', '!='].includes(test) && /^"(?:[^"]|"")*"$/.test(value))) {
        throw new Error('Enter a number, a cell reference or quoted text for equality.');
      }
      expression = 'cell-content()' + test + operand;
    }
    return { expression, target, base };
  }

  $('editRules').onclick = async () => {
    await finishEdit();
    const area = box();
    display ||= await CalcDisplay.load('', '', '');
    const cells = new Map();
    await screenCells(sheet, area.r1, area.c1, 1, 1, cells);
    const origin = cells.get(area.r1 * MAX_COL + area.c1)?.origin;
    const rules = display.catalog.rules(cellStyleName(area.r1, area.c1, origin));
    $('rulesRange').value = nameBox.value;
    ruleList.replaceChildren();
    if (rules.length) {
      for (const rule of rules) addRule(await readRule(rule, area));
    } else addRule();
    rulesDialog.showModal();
  };
  $('addRule').onclick = () => addRule();
  $('removeRules').onclick = () => { ruleList.replaceChildren(); orderRules(); };
  $('cancelRules').onclick = () => rulesDialog.close();
  rulesDialog.onclose = () => scroller.focus();
  $('rulesForm').onsubmit = async e => {
    e.preventDefault();
    $('applyRules').disabled = true;
    try {
      const address = $('rulesRange').value.trim();
      if (!/^\$?[A-Z]+\$?\d+(?::\$?[A-Z]+\$?\d+)?$/i.test(address)) throw new Error('Choose a range on this sheet, for example A2:A20.');
      const { r, c, height, width } = localRange(address);
      if (height * width > 100000) throw new Error('Choose up to 100,000 cells.');
      const base = absoluteCellAddress(sheet, r, c);
      const rules = await Promise.all(ruleRows().map(row => writeRule(row, base)));
      if (await applyFormat({ rules }, { r1: r, c1: c, r2: r + height - 1, c2: c + width - 1 })) rulesDialog.close();
      else $('ruleError').textContent = msg.textContent;
    } catch (error) {
      $('ruleError').textContent = error.message;
    } finally {
      $('applyRules').disabled = false;
    }
  };

  // Each print preview is a fresh, read-only snapshot of the selected sheets.
  const printDialog = $('sheetPrint'), printContent = $('printContent');
  let printRequest = 0;
  function savedPrintAreas(index) {
    const current=info.sheets[index];
    if ('printArea' in current) {
      if (!current.printArea) return [];
      return [current.printArea,...(current.extraPrintAreas||[])].map(([r1,c1,r2,c2])=>({r1,c1,r2,c2}));
    }
    const saved=display?.sheets[index]?.printArea?.trim();
    if (!saved) return [];
    // ODF separates ranges with spaces outside quoted sheet titles.
    const addresses=[];
    let quoted=false, start=0;
    for (let i=0;i<saved.length;i++) {
      if (saved[i]==="'") quoted=!quoted;
      if (!quoted && /\s/.test(saved[i])) {
        if (i>start) addresses.push(saved.slice(start,i));
        start=i+1;
      }
    }
    if (quoted) throw new Error('The print range has an incomplete sheet name.');
    addresses.push(saved.slice(start));
    if (addresses.length>256) throw new Error('Preview supports up to 256 print ranges per sheet.');
    return addresses.map(address=>{
      if (address.split(':').length>2) throw new Error('Check the saved print ranges.');
      const {source,r,c,height,width}=currentLocalRange(address,index);
      if (source!==index) throw new Error('The saved print area references a different sheet.');
      return { r1:r,c1:c,r2:r+height-1,c2:c+width-1 };
    });
  }

  // Header rows and columns can sit well outside a print area. Read
  // just those bands and the body, never the cells in the intervening gap.
  function printSegments(first,last,head) {
    const segments=[];
    if (head && head[0]<=first) {
      const end=head[1]<=first ? head[1] : Math.min(head[1],last+1);
      if (head[0]<end) segments.push({begin:head[0],end,title:true});
      first=Math.max(first,end);
    }
    if (first<=last) segments.push({begin:first,end:last+1,title:false});
    return segments;
  }
  function printTitlesFor(index,changes) {
    const titles=display?.sheets[index]?.printTitles;
    return {
      rows:'titleRows' in info.sheets[index] ? info.sheets[index].titleRows :
        titles?.rows && mapSpan(...titles.rows,true,changes),
      columns:'titleColumns' in info.sheets[index] ? info.sheets[index].titleColumns :
        titles?.columns && mapSpan(...titles.columns,false,changes),
    };
  }

  let manualBreaks=new Map();
  function printBreakBefore(index,position,rows,changes) {
    const edited=manualBreaks.get([index,rows,position].join('/'));
    if (edited!==undefined) return edited;
    let source=position;
    for (let i=changes.length-1;i>=0;i--) {
      const [,axis,at,count,insert]=changes[i];
      if (axis!==rows || source<at) continue;
      if (insert && source<at+count) return false;
      source+=insert?-count:count;
    }
    return !!display?.pageBreakBefore(index,source,rows);
  }

  function sheetPageSetup(index) {
    return info.sheets[index].pageSetup || display?.sheets[index]?.pageSetup;
  }

  function printPartitions(index,area,changes) {
    const split=(first,last,rows)=>{
      const marks=[first];
      for (let p=first+1;p<=last;p++) {
        if (printBreakBefore(index,p,rows,changes)) marks.push(p);
      }
      marks.push(last+1);
      return marks;
    };
    if ((area.r2-area.r1+1)*(area.c2-area.c1+1)>25000) {
      throw new Error('Choose a smaller range. Preview supports up to 25,000 cells including titles.');
    }
    const rows=split(area.r1,area.r2,true), cols=split(area.c1,area.c2,false);
    if ((rows.length-1)*(cols.length-1)>1000) throw new Error('Preview up to 1,000 ranges at once.');
    const parts=[];
    for (let c=1;c<cols.length;c++) for (let r=1;r<rows.length;r++) {
      parts.push({r1:rows[r-1],r2:rows[r]-1,c1:cols[c-1],c2:cols[c]-1});
    }
    if (sheetPageSetup(index)?.across) parts.sort((a,b)=>a.r1-b.r1 || a.c1-b.c1);
    return parts;
  }

  function choosePrintSection(position,scroll=true) {
    const pages=printContent.children, list=$('printDestination');
    if (position<0 || position>=pages.length || pages.length<2) return;
    const active=pages[position];
    printContent.querySelector('.current-print-section')?.classList.remove('current-print-section');
    active.classList.add('current-print-section');
    list.selectedIndex=position;
    $('printFirst').disabled=$('printPrevious').disabled=position===0;
    $('printLast').disabled=$('printNext').disabled=position===pages.length-1;
    $('printPosition').textContent=(position+1)+' / '+pages.length;
    if (scroll) {
      const delta=active.getBoundingClientRect().top-printContent.getBoundingClientRect().top;
      printContent.scrollTop+=delta-12;
      printContent.scrollLeft=0;
      if (document.activeElement===document.body || document.activeElement?.disabled) list.focus({preventScroll:true});
      // On a narrow screen the preview itself can be below the dialog fold.
      const container=printDialog.getBoundingClientRect();
      const nav=$('printNavigation').getBoundingClientRect();
      const target=active.getBoundingClientRect();
      if (target.top<container.top || target.bottom>container.bottom-12) {
        printDialog.scrollTop+=nav.top-container.top-15;
      }
    }
  }

  function setupPrintNavigation() {
    const labels=Array.from(printContent.children,(section,i)=>new Option((i+1)+' · '+section.querySelector('h3').textContent,String(i)));
    $('printDestination').replaceChildren(...labels);
    $('printNavigation').hidden=labels.length<2;
    printContent.scrollTop=printContent.scrollLeft=0;
    if (labels.length>1) choosePrintSection(0,false);
  }
  $('printDestination').onchange=event=>choosePrintSection(event.target.selectedIndex);
  $('printFirst').onclick=()=>choosePrintSection(0);
  $('printPrevious').onclick=()=>choosePrintSection($('printDestination').selectedIndex-1);
  $('printNext').onclick=()=>choosePrintSection($('printDestination').selectedIndex+1);
  $('printLast').onclick=()=>choosePrintSection(printContent.children.length-1);

  async function renderPrint() {
    const request = ++printRequest;
    $('printNavigation').hidden=true;
    const selectOnly = $('printScope').value === 'selection';
    $('printSheets').hidden = selectOnly;
    $('previewWeb').disabled = $('pdfOptions').disabled = $('directPdf').disabled = $('printNow').disabled = true;
    $('printIssue').textContent = '';
    printContent.replaceChildren();
    const sheets = selectOnly ? [sheet] : Array.from($('printSheets').querySelectorAll('input:checked'), el => Number(el.value));
    const pages = document.createDocumentFragment();
    try {
      if (!sheets.length) throw new Error('Select a sheet to preview.');
      let count = 0;
      const ranges=[];
      for (const index of sheets) {
        const current=info.sheets[index];
        const areas=selectOnly ? [box()] : savedPrintAreas(index);
        if (!areas.length) areas.push({ r1:0,c1:0,r2:Math.max(0,current.rows-1),c2:Math.max(0,current.cols-1) });
        const changes=info.lineOps.filter(op=>op[0]===index);
        for (const area of areas) {
          for (const part of printPartitions(index,area,changes)) ranges.push([index,part]);
          if (ranges.length>1000) throw new Error('Preview up to 1,000 ranges at once.');
        }
      }
      const rowResolvers=new Map([[sheet,rowHeight]]);
      for (const [index,a] of ranges) {
        const current = info.sheets[index], changes = info.lineOps.filter(op => op[0] === index);
        const titles=selectOnly ? {} : printTitlesFor(index,changes);
        const rr=printSegments(a.r1,a.r2,titles.rows);
        const cc=printSegments(a.c1,a.c2,titles.columns);
        const length=segments=>segments.reduce((sum,p)=>sum+p.end-p.begin,0);
        const height=length(rr), width=length(cc);
        count+=height*width;
        if (count > 25000 || width > 48) throw new Error('Choose a smaller range. Preview supports up to 25,000 cells and 48 columns including titles.');
        const cells=new Map();
        for (const rows of rr) {
          rows.visible=[[rows.begin,rows.end]];
          for (const cols of cc) {
            await screenCells(index,rows.begin,cols.begin,rows.end-rows.begin,cols.end-cols.begin,cells,true);
            if (request!==printRequest) return;
          }
        }
        const thresholds = index === sheet && display?.hasReferencedConditions ? await readConditionalThresholds(cells) : null;
        const matching = index === sheet && display?.hasFormulaConditions ? await readConditionalFormulas(cells,rr,cc) : null;
        if (request !== printRequest) return;
        const page = document.createElement('section'), table = document.createElement('table');
        const heading = document.createElement('h3');
        heading.textContent = current.name + ' · ' + colName(a.c1) + (a.r1+1) + ':' + colName(a.c2) + (a.r2+1);
        page.append(heading, table);
        const columns = [];
        let titleColumns=0;
        for (const span of cc) for (let c=span.begin; c<span.end; c++) {
          const hidden = index === sheet ? !W(c) : isHiddenColumn(index, c, originalIndex(c, false, true, changes));
          if (!hidden) {
            columns.push(c);
            if (span.title) titleColumns++;
          }
        }
        table.dataset.titleColumns=String(titleColumns);
        if (!rowResolvers.has(index)) rowResolvers.set(index,worksheetRows(index,changes).heightAt);
        const heightAt=rowResolvers.get(index);
        for (const segment of rr) {
          const band=segment.title ? table.createTHead() : table.createTBody();
          for (let r=segment.begin;r<segment.end;r++) {
            if (!heightAt(r)) continue;
            const row = band.insertRow();
            for (const c of columns) {
              const key = r*MAX_COL+c, cell = cells.get(key);
              const td = row.insertCell();
              const appearance = styleAt(r,c,cell,thresholds?.get(key),matching?.get(key),index,changes);
              const formatted = cell && display?.formatted(appearance,cell.raw,cell.kind,cell.text,info.nullDate);
              td.textContent = formatted?.text ?? cell?.text ?? '';
              td.style.textAlign = appearance.align || (cell?.kind === 'n' ? 'right' : 'left');
              if (appearance.background) td.style.backgroundColor = appearance.background;
              if (appearance.foreground || formatted?.foreground) td.style.color = formatted?.foreground || appearance.foreground;
              if (appearance.weight) td.style.fontWeight = appearance.weight;
              if (appearance.slant) td.style.fontStyle = appearance.slant;
              if (appearance.family) td.style.fontFamily = appearance.family;
            }
          }
        }
        pages.append(page);
      }
      printContent.append(pages);
      setupPrintNavigation();
      $('previewWeb').disabled = $('pdfOptions').disabled = $('directPdf').disabled = $('printNow').disabled = false;
    } catch (error) {
      if (request === printRequest) $('printIssue').textContent = error.message;
    }
  }

  async function openPrint() {
    await finishEdit();
    const area = box();
    const multi = area.r1 !== area.r2 || area.c1 !== area.c2;
    $('printScope').value = multi && markedSheets.size===1 ? 'selection' : 'sheets';
    const list = $('printSheets');
    list.replaceChildren();
    info.sheets.forEach((current,i) => {
      if (!visibleTab(current)) return;
      const label = document.createElement('label'), input = document.createElement('input');
      input.type = 'checkbox';
      input.value = i;
      input.checked = markedSheets.has(i);
      label.append(input, document.createTextNode(current.name));
      list.append(label);
    });
    const locked=!!readOnlyFile || info.sheets[sheet].protected;
    for (const id of ['printBands','printSetup','printBreaks','printTitles',
        'printEdit','printAdd','printSet','printClear']) $(id).disabled=locked;
    printDialog.showModal();
    await renderPrint();
  }
  $('printCells').onclick = openPrint;
  $('viewPrint').onclick = openPrint;
  $('printScope').onchange = $('printSheets').onchange = renderPrint;
  $('printCancel').onclick = () => printDialog.close();
  const webDialog=$('webPreviewDialog'), webContent=$('webContent');
  $('previewWeb').onclick=()=>{
    if (!printDialog.open || $('printNow').disabled || !printContent.children.length) return;
    const page=document.implementation.createHTMLDocument('Worksheet preview');
    page.documentElement.lang='en';
    const make=tag=>page.createElement(tag);
    const charset=make('meta'), policy=make('meta'), viewport=make('meta');
    charset.setAttribute('charset','utf-8');
    policy.httpEquiv='Content-Security-Policy';
    policy.content="default-src 'none'; style-src 'unsafe-inline'; base-uri 'none'; form-action 'none'";
    viewport.name='viewport';
    viewport.content='width=device-width,initial-scale=1';
    page.head.prepend(charset,policy,viewport);
    const css=make('style');
    css.textContent='body{font:15px/1.45 sans-serif;color:#20362c;margin:2rem auto;padding:0 1rem;max-width:74rem}'+
      'nav{display:flex;flex-wrap:wrap;gap:1rem}a{color:#155e47}section{overflow-x:auto;margin:2rem 0}'+
      'h2{font-size:1.1rem}table{border-collapse:collapse;min-width:100%}th,td{padding:6px 10px;min-width:5em;'+
      'border:1px solid #ccd9d2;white-space:pre-wrap;overflow-wrap:anywhere}th{background:#eaf2ee}';
    page.head.append(css);
    const index=make('nav'), title=make('h1');
    title.textContent='Worksheet preview';
    index.setAttribute('aria-label','Sections');
    page.body.append(title,index);
    // Build a value-only document. Never copy markup or attributes from
    // workbook content, including hyperlinks, external URLs and raw formulas.
    for (const source of printContent.children) {
      const section=make('section'), heading=make('h2'), link=make('a'), table=make('table');
      const sheetTable=source.querySelector('table');
      section.id='section-'+(index.children.length+1);
      link.setAttribute('href','#'+section.id);
      heading.id=section.id+'-title';
      link.textContent=heading.textContent=source.querySelector('h3').textContent;
      table.setAttribute('aria-labelledby',heading.id);
      index.append(link);
      section.append(heading,table);
      page.body.append(section);
      const titles=Number(sheetTable.dataset.titleColumns || 0);
      for (const block of sheetTable.children) {
        if (!['THEAD','TBODY'].includes(block.tagName)) continue;
        const rows=make(block.localName);
        table.append(rows);
        for (const original of block.rows) {
          const row=rows.insertRow();
          for (const cell of original.cells) {
            const scope=block.tagName==='THEAD'?'col':cell.cellIndex<titles?'row':'';
            const copy=make(scope?'th':'td');
            if (scope) copy.scope=scope;
            copy.textContent=cell.textContent;
            for (const key of ['color','backgroundColor','fontWeight','fontStyle','textAlign'])
              if (cell.style[key]) copy.style[key]=cell.style[key];
            row.append(copy);
          }
        }
      }
    }
    if (index.children.length<2) index.remove();
    webContent.replaceChildren(...Array.from(page.body.children).slice(1).map(node=>document.importNode(node,true)));
    // Do not navigate the application or change its URL when previewing.
    for (const link of webContent.querySelectorAll('nav a')) link.onclick=event=>{
      event.preventDefault();
      const target=webContent.querySelector(link.getAttribute('href'));
      target.tabIndex=-1;
      target.focus({preventScroll:true});
      target.scrollIntoView({block:'start'});
    };
    $('webDownload').onclick=()=>{
      const content='<!doctype html>\n'+page.documentElement.outerHTML;
      const url=URL.createObjectURL(new Blob([content],{type:'text/html;charset=utf-8'}));
      try {
        const link=document.createElement('a');
        link.href=url;
        link.download=fileName.replace(/\.(ods|ots|xlsx|csv)$/i,'')+'.html';
        link.click();
        say('Prepared a local HTML copy.');
      } finally {setTimeout(()=>URL.revokeObjectURL(url),30000);}
    };
    webDialog.showModal();
    webContent.scrollTop=0;
    webContent.focus();
  };
  $('webBack').onclick=()=>webDialog.close();
  webDialog.onclose=()=>{
    webContent.replaceChildren();
    $('webDownload').onclick=null;
  };
  function exportPreview(options,button,issue) {
    if (!printDialog.open || $('printNow').disabled || button.disabled) return false;
    button.disabled=true;
    issue.textContent='';
    try {
      const bytes=calcPreviewPdf(printContent,options);
      const file=new Blob([bytes],{type:'application/pdf'});
      const url=URL.createObjectURL(file);
      try {
        const link=document.createElement('a');
        link.href=url;
        link.download=fileName.replace(/\.(ods|ots|xlsx|csv)$/i,'')+'.pdf';
        link.click();
        say('Prepared a PDF download from the current preview.');
        return true;
      } finally {setTimeout(()=>URL.revokeObjectURL(url),30000);}
    } catch(error) { issue.textContent=error.message; return false; }
    finally { button.disabled=false; }
  }
  function previewPageSetup() {
    const indices=$('printScope').value==='selection' ? [sheet] :
      Array.from($('printSheets').querySelectorAll('input:checked'),input=>Number(input.value));
    return indices.length===1 ? sheetPageSetup(indices[0]) : null;
  }
  $('directPdf').onclick=()=>{
    const page=previewPageSetup();
    const options=page?.supported ? {
      paper:page.paper, landscape:page.landscape, margins:page.margins,
      scale:page.scale, across:page.across, fitPages:page.fitPages,
      fitAxes:page.fitAxes?.some(Boolean) ? page.fitAxes : null
    } : {};
    exportPreview(options,$('directPdf'),$('printIssue'));
  };
  function sheetBands(index) {
    return info.sheets[index].pageBands ?? display?.sheets[index]?.pageBands;
  }
  $('printBands').onclick=()=>{
    const owner=sheet, version=documentVersion, bands=sheetBands(owner);
    const dialog=$('bandsDialog'), issue=$('bandsIssue'), apply=$('bandsApply');
    const regions=Array.from(dialog.querySelectorAll('input'));
    let active=regions[0];
    $('bandsOwner').textContent='Changes only '+info.sheets[owner].name+'.';
    issue.textContent=bands===null ?
      'This page style contains additional formatting or alternate pages. Edit the original in OpenOffice.' : '';
    apply.disabled=bands===null;
    regions.forEach((input,i)=>{
      input.disabled=apply.disabled;
      input.value=bands?.[i] || '';
      input.onfocus=()=>{ active=input; };
    });
    for (const button of dialog.querySelectorAll('button[data-field]')) {
      button.disabled=apply.disabled;
      button.onclick=()=>{
        const field='{'+button.dataset.field+'}';
        if (active.value.length-active.selectionEnd+active.selectionStart+field.length>255) {
          issue.textContent='Use up to 255 characters in each area.';
          return;
        }
        active.setRangeText(field,active.selectionStart,active.selectionEnd,'end');
        active.focus();
        issue.textContent='';
      };
    }
    $('bandsCancel').onclick=()=>dialog.close();
    $('bandsForm').onsubmit=async event=>{
      event.preventDefault();
      if (apply.disabled || owner!==sheet || version!==documentVersion) return;
      apply.disabled=true;
      try {
        const content=regions.map(input=>input.value).join('\n');
        const result=await send('wb_page_bands',enc.encode(content),owner);
        if (result.result<0) throw new Error(result.text);
        dialog.close();
        await refresh();
        await renderPrint();
        say('Headers and footers updated for '+info.sheets[owner].name+'. Save to keep them.');
      } catch(error) { issue.textContent=error.message; }
      finally { apply.disabled=false; }
    };
    dialog.showModal();
    (apply.disabled?$('bandsCancel'):active).focus();
  };
  function pageSizing(key) {
    const fit=$(key+'Sizing').value==='fit';
    const count=$(key+'Fit'), percent=$(key+'Scale');
    count.disabled=count.parentElement.hidden=!fit;
    const axes=$(key+'Sizing').value==='axes';
    percent.disabled=percent.parentElement.hidden=fit || axes;
    const box=$(key==='page'?'sheetFitAxes':'pdfFitAxes');
    box.hidden=box.disabled=!axes;
    if (key==='pdf') {
      $('pdfFitHint').hidden=!(fit || axes);
      $('pdfScaleHint').hidden=fit || axes;
    }
  }
  function setPageSizing(key,settings) {
    const [wide,tall]=settings?.fitAxes || [0,0];
    $(key+'Wide').value=wide || '';
    $(key+'Tall').value=tall || '';
    if (key==='pdf') $('pdfOrder').value=settings?.across?'across':'down';
    const pages=settings?.fitPages;
    $(key+'Sizing').value=wide || tall ? 'axes' : pages?'fit':'percent';
    $(key+'Fit').value=pages || 1;
    $(key+'Scale').value=settings?.scale ?? 100;
    pageSizing(key);
  }
  for (const key of ['page','pdf']) $(key+'Sizing').onchange=()=>pageSizing(key);

  $('printSetup').onclick=()=>{
    const owner=sheet, version=documentVersion, page=sheetPageSetup(owner);
    const dialog=$('pageDialog'), issue=$('pageIssue'), apply=$('pageApply');
    const sides=['Left','Right','Top','Bottom'];
    $('pageOwner').textContent='Changes only '+info.sheets[owner].name+'.'+
      (page && !page.supported ? ' Applying replaces unsupported paper or scaling settings.' : '');
    $('pagePaper').value=page?.paper || 'a4';
    $('pageLandscape').checked=!!page?.landscape;
    sides.forEach((side,i)=>$('page'+side).value=page?.margins[i] ?? 12.7);
    setPageSizing('page',page);
    $('pageOrder').value=page?.across?'across':'down';
    issue.textContent='';
    $('pageForm').oninput=()=>{issue.textContent='';};
    $('pageCancel').onclick=()=>dialog.close();
    $('pageForm').onsubmit=async event=>{
      event.preventDefault();
      if (apply.disabled || owner!==sheet || version!==documentVersion) return;
      apply.disabled=true;
      try {
        const margins=sides.map(side=>Math.round($('page'+side).valueAsNumber*10));
        const mode=$('pageSizing').value;
        const command={axes:'wb_page_fit_axes',fit:'wb_page_fit',percent:'wb_page_setup'}[mode];
        const bounds=mode==='axes' ? ['pageWide','pageTall'].map(id=>Number($(id).value)) :
          [$(mode==='fit'?'pageFit':'pageScale').valueAsNumber];
        const result=await call(command,owner,$('pagePaper').selectedIndex,
          Number($('pageLandscape').checked),...margins,...bounds,Number($('pageOrder').value==='across'));
        if (result.result<0) throw new Error(result.text);
        dialog.close();
        await refresh();
        await renderPrint();
        say('Page settings updated for '+info.sheets[owner].name+'. Save to keep them.');
      } catch(error) { issue.textContent=error.message; }
      finally { apply.disabled=false; }
    };
    dialog.showModal();
    $('pagePaper').focus();
  };
  $('pdfOptions').onclick=()=>{
    $('pdfForm').reset();
    setPageSizing('pdf',null);
    const indices=$('printScope').value==='selection' ? [sheet] :
      Array.from($('printSheets').querySelectorAll('input:checked'),input=>Number(input.value));
    const areas=indices.length===1 && sheetBands(indices[0]);
    $('pdfBandsLabel').hidden=!areas || !areas.some(Boolean);
    $('pdfBands').onchange=()=>{
      $('pdfLabels').disabled=$('pdfNumbers').disabled=$('pdfBands').checked;
    };
    $('pdfBands').onchange();
    const page=previewPageSetup();
    const use=$('useSheetPaper'), label=$('sheetPaperSummary');
    use.hidden=!page?.supported;
    label.hidden=!page;
    if (page) {
      const [wide,tall]=page.fitAxes || [0,0];
      const sizing=wide || tall ? (wide || 'auto')+' wide, '+(tall || 'auto')+' tall' :
        page.fitPages?'fit to '+page.fitPages+(page.fitPages===1?' page':' pages'):page.scale+'%';
      label.textContent=page.supported ? info.sheets[indices[0]].name+' · '+page.paper.toUpperCase()+
        (page.landscape?' landscape':' portrait')+' · '+
        sizing+
        ' · '+(page.across?'across then down':'down then across')
        : 'Use the fields below for this worksheet’s paper settings.';
      use.onclick=()=>{
        if (!page.supported) return;
        $('pdfPaper').value=page.paper;
        $('pdfLandscape').checked=page.landscape;
        ['Left','Right','Top','Bottom'].forEach((key,i)=>$('pdf'+key).value=page.margins[i]);
        setPageSizing('pdf',page);
        $('pdfLayout').open=true;
        $('pdfPaper').focus();
      };
    }
    $('pdfLayout').open=false;
    $('pdfIssue').textContent='';
    $('pdfDialog').showModal();
  };
  $('pdfCancel').onclick=()=>$('pdfDialog').close();
  $('pdfForm').onsubmit=event=>{
    event.preventDefault();
    const options={paper:$('pdfPaper').value,landscape:$('pdfLandscape').checked,
      pages:$('pdfPages').value,grid:$('pdfGrid').checked,labels:$('pdfLabels').checked,
      numbers:$('pdfNumbers').checked,scale:$('pdfScale').valueAsNumber,
      fitAxes:$('pdfSizing').value==='axes'?['pdfWide','pdfTall'].map(id=>Number($(id).value)):null,
      across:$('pdfOrder').value==='across',
      fitPages:$('pdfSizing').value==='fit'?$('pdfFit').valueAsNumber:0,
      margins:['Left','Right','Top','Bottom'].map(key=>$('pdf'+key).valueAsNumber)};
    if ($('pdfBands').checked && !$('pdfBandsLabel').hidden) {
      const target=$('printScope').value==='selection'?sheet:
        Number($('printSheets').querySelector('input:checked').value);
      options.bands=sheetBands(target);
      options.sheetName=info.sheets[target].name;
      options.labels=options.numbers=false;
    }
    if (exportPreview(options,$('pdfApply'),$('pdfIssue'))) $('pdfDialog').close();
  };
  $('printNow').onclick = () => window.print();
  printDialog.onclose = () => {
    printRequest++;
    $('printDestination').replaceChildren();
    $('printNavigation').hidden=true;
    printContent.replaceChildren();
    if (document.activeElement !== nameBox) scroller.focus();
  };
  function writePrintRanges(owner,areas) {
    const text=areas.map(a=>[a.r1,a.c1,a.r2,a.c2].join(',')).join('\n');
    return send('wb_print_areas',enc.encode(text),owner);
  }

  async function changePrintArea(set) {
    const { r1,c1,r2,c2 } = box();
    let result;
    if (set==='add') {
      try {
        const ranges=[...savedPrintAreas(sheet),{r1,c1,r2,c2}];
        result=await writePrintRanges(sheet,ranges);
      } catch (error) {
        $('printIssue').textContent=error.message;
        return;
      }
    } else result=await call('wb_print_area',sheet,r1,c1,r2,c2,Number(set));
    if (result.result < 0) { $('printIssue').textContent = result.text; return; }
    await refresh();
    $('printScope').value = 'sheets';
    for (const input of $('printSheets').querySelectorAll('input')) input.checked = Number(input.value) === sheet;
    say(set==='add' ? 'Added print range.' : set ? 'Print area set.' : 'Print area cleared.');
    await renderPrint();
  }
  $('printBreaks').onclick=()=>{
    const owner=sheet, version=documentVersion, {r,c}=sel;
    const changes=info.lineOps.filter(op=>op[0]===owner);
    const dialog=$('breakDialog'), issue=$('breakIssue');
    let busy=false;
    $('breakTarget').textContent=info.sheets[owner].name+' · '+cellLabel(r,c);
    issue.textContent='';
    function drawButtons() {
      for (const rows of [true,false]) {
        const button=$(rows?'rowBreak':'columnBreak');
        const at=rows?r:c, title=rows?'row '+(r+1):'column '+colName(c);
        const existing=printBreakBefore(owner,at,rows,changes);
        button.textContent=(existing?'Remove':'Insert')+' break before '+title;
        button.disabled=at===0 || (!existing && at>=(rows?info.sheets[owner].rows:info.sheets[owner].cols));
        button.onclick=async()=>{
          if (busy || version!==documentVersion || owner!==sheet) return;
          busy=true;
          try {
            const result=await call('wb_page_break',owner,Number(rows),at,Number(!existing));
            if (result.result<0) { issue.textContent=result.text; return; }
            if (version!==documentVersion) return;
            await refresh();
            if (!printDialog.open || version!==documentVersion) return;
            drawButtons();
            await renderPrint();
            issue.textContent=(existing?'Removed':'Inserted')+' break before '+title+'.';
            say(issue.textContent);
            if (dialog.open) button.focus();
          } finally {busy=false;}
        };
      }
    }
    drawButtons();
    dialog.showModal();
  };

  $('printTitles').onclick=()=>{
    const owner=sheet, version=documentVersion, area=box();
    const dialog=$('titlesDialog'), issue=$('titlesIssue'), apply=$('titlesApply');
    const rows=$('repeatRows'), cols=$('repeatColumns');
    const current=printTitlesFor(owner,info.lineOps.filter(op=>op[0]===owner));
    const format=(range,vertical)=>range ? (vertical ? (range[0]+1)+':'+range[1] :
      colName(range[0])+':'+colName(range[1]-1)) : '';
    function parse(text,vertical) {
      const value=text.trim().toUpperCase();
      if (!value) return [0,0];
      const re=vertical ? /^\$?([1-9]\d*)(?::\$?([1-9]\d*))?$/ : /^\$?([A-Z]{1,3})(?::\$?([A-Z]{1,3}))?$/;
      const parts=re.exec(value);
      if (!parts) throw new Error(vertical?'Use row numbers such as 1:2.':'Use column letters such as A:B.');
      const number=part=>vertical ? Number(part) : [...part].reduce((n,ch)=>n*26+ch.charCodeAt(0)-64,0);
      const first=number(parts[1]), last=number(parts[2]||parts[1]);
      if (last<first || last>(vertical?MAX_ROW:MAX_COL)) throw new Error('Choose an ordered range within the sheet.');
      return [first-1,last];
    }
    const changed=(before,next)=>((before?.[0]||0)!==next[0] || (before?.[1]||0)!==next[1]);
    $('titlesSheet').textContent='Print titles for '+info.sheets[owner].name;
    rows.value=format(current.rows,true);
    cols.value=format(current.columns,false);
    issue.textContent='';
    $('useRepeatRows').onclick=()=>{rows.value=format([area.r1,area.r2+1],true);rows.focus();};
    $('useRepeatColumns').onclick=()=>{cols.value=format([area.c1,area.c2+1],false);cols.focus();};
    $('titlesCancel').onclick=()=>dialog.close();
    $('titlesForm').onsubmit=async event=>{
      event.preventDefault();
      if (apply.disabled || version!==documentVersion || owner!==sheet) return;
      apply.disabled=true;
      try {
        const r=parse(rows.value,true),c=parse(cols.value,false);
        const axes=Number(changed(current.rows,r))+2*Number(changed(current.columns,c));
        if (axes) {
          const response=await call('wb_print_titles',owner,axes,...r,...c);
          if (response.result<0) throw new Error(response.text);
        }
        dialog.close();
        await refresh();
        $('printScope').value='sheets';
        for (const el of $('printSheets').querySelectorAll('input')) el.checked=Number(el.value)===owner;
        await renderPrint();
        say('Updated print headings for '+info.sheets[owner].name+'.');
      } catch(error) { issue.textContent=error.message; }
      finally { apply.disabled=false; }
    };
    dialog.showModal();
    rows.focus();
  };

  $('printEdit').onclick=()=>{
    const owner=sheet, version=documentVersion;
    const dialog=$('printRangesDialog'), input=$('printRangesInput'), issue=$('printRangesIssue');
    const apply=$('printRangesApply');
    $('printRangesLabel').textContent='Ranges on '+info.sheets[owner].name;
    issue.textContent='';
    const title=(row,col)=>colName(col)+(row+1);
    try {
      input.value=savedPrintAreas(owner).map(a=>title(a.r1,a.c1)+':'+title(a.r2,a.c2)).join('\n');
    } catch (error) { $('printIssue').textContent=error.message; return; }
    $('printRangesCancel').onclick=()=>dialog.close();
    $('printRangesForm').onsubmit=async event=>{
      event.preventDefault();
      if (apply.disabled || version!==documentVersion || owner!==sheet) return;
      apply.disabled=true;
      try {
        const areas=[];
        for (const [i,line] of input.value.split('\n').entries()) {
          const ref=line.trim();
          if (!ref) continue;
          if (!/^\$?[A-Za-z]{1,3}\$?\d+(?::\$?[A-Za-z]{1,3}\$?\d+)?$/.test(ref))
            throw new Error('Line '+(i+1)+' needs a local address such as A1:D12.');
          const {r,c,width,height}=localRange(ref,owner);
          areas.push({r1:r,c1:c,r2:r+height-1,c2:c+width-1});
        }
        if (!areas.length) throw new Error('Enter a range or use Clear print area in preview.');
        const result=await writePrintRanges(owner,areas);
        if (result.result<0) throw new Error(result.text);
        dialog.close();
        await refresh();
        $('printScope').value='sheets';
        for (const el of $('printSheets').querySelectorAll('input')) el.checked=Number(el.value)===owner;
        await renderPrint();
        say('Updated print ranges for '+info.sheets[owner].name+'.');
      } catch (error) { issue.textContent=error.message; }
      finally { apply.disabled=false; }
    };
    dialog.showModal();
    input.focus();
  };
  $('printAdd').onclick = () => changePrintArea('add');
  $('printSet').onclick = () => changePrintArea(true);
  $('printClear').onclick = () => changePrintArea(false);

  const findDialog = $('findDialog'), queryText = $('findText');
  let findRequest = 0, matches = null, matchIndex = -1, searchBox;
  const matchRange = () => $('findSelection').checked ? searchBox : {
    r1: 0, c1: 0, r2: MAX_ROW - 1, c2: MAX_COL - 1,
  };
  const matchOptions = () => Number($('findCase').checked) + 2 * Number($('findWhole').checked)
    + 4 * Number($('findTextOnly').checked) + 8 * Number($('findValues').checked);
  function clearMatches() {
    findRequest++;
    matches = null;
    matchIndex = -1;
    $('findStatus').textContent = '';
    $('findProblem').textContent = '';
    $('replaceOne').disabled = true;
    const readOnly = !!readOnlyFile || $('findSheets').checked || $('findValues').checked;
    $('replaceAll').disabled = readOnly || !$('findTextOnly').checked || info.sheets[sheet].protected;
    $('replacement').disabled = readOnly;
  }
  let lastSearch = null;
  async function repeatSearch() {
    const previous = lastSearch;
    if (!previous || previous.version !== documentVersion) { openSearch(false); return; }
    const request = ++findRequest, start = activeRequest;
    const { r1,c1,r2,c2 } = previous.bounds;
    const sources = previous.all ? info.sheets.flatMap((item,i) => visibleTab(item) ? [i] : []) :
      [previous.limited ? previous.sheet : sheet];
    const current = () => request === findRequest && previous.version === documentVersion && !findDialog.open;
    let first, next, count = 0;
    for (const source of sources) {
      if (!info.sheets[source] || !visibleTab(info.sheets[source])) return say('The previous search area is hidden or unavailable.',true);
      const reply = await send('wb_find',enc.encode(previous.text),source,r1,c1,r2,c2,previous.options);
      if (!current() || start !== activeRequest) return;
      if (reply.result < 0) return say(reply.text,true);
      for (const [r,c] of JSON.parse(reply.text)) {
        if (++count > 100000) return say('More than 100,000 matches. Narrow the search.',true);
        first ??= [source,r,c];
        if (!next && (source > sheet || (source === sheet && (r > sel.r || (r === sel.r && c > sel.c))))) {
          next = [source,r,c];
        }
      }
    }
    if (!first) return say('No matches.');
    const [source,row,col] = next || first;
    if (source !== sheet) await activateSheet(source);
    if (!current() || source !== sheet) return;
    select(row,col,false,true);
    scroller.focus();
    say((next ? 'Next match' : 'Wrapped to first match') + ' · ' + info.sheets[source].name + '.' + cellLabel(row,col));
  }
  async function loadMatches() {
    if (matches) return matches;
    const request = ++findRequest;
    const { r1, c1, r2, c2 } = matchRange();
    const all = $('findSheets').checked;
    const sources = all ? info.sheets.flatMap((item,i) => visibleTab(item) ? [i] : []) : [sheet];
    const needle = enc.encode(queryText.value), options = matchOptions();
    const results = [];
    for (const source of sources) {
      const reply = await send('wb_find', needle, source, r1, c1, r2, c2, options);
      if (request !== findRequest || !findDialog.open) return;
      if (reply.result < 0) { $('findProblem').textContent = reply.text; return; }
      for (const [r,c] of JSON.parse(reply.text)) {
        if (results.length === 100000) {
          $('findProblem').textContent = 'More than 100,000 matches. Narrow the search.';
          return;
        }
        results.push([r,c,source]);
      }
    }
    lastSearch = { text:queryText.value, bounds:{r1,c1,r2,c2}, all, options,
      limited:$('findSelection').checked, sheet, version:documentVersion };
    matches = results;
    if (!matches.length) $('findStatus').textContent = 'No matches.';
    return matches;
  }
  async function searchNext(direction) {
    $('findProblem').textContent = '';
    const list = await loadMatches();
    if (!list?.length) return;
    if (matchIndex < 0) {
      const isAfter = ([r,c,s]) => s > sheet || (s === sheet && (r > sel.r || (r === sel.r && c >= sel.c)));
      const at = list.findIndex(isAfter);
      matchIndex = direction > 0 ? Math.max(at, 0) : at <= 0 ? list.length - 1 : at - 1;
    } else matchIndex = (matchIndex + direction + list.length) % list.length;
    const [r,c,source] = list[matchIndex], version = findRequest, index = matchIndex;
    if (source !== sheet) {
      await activateSheet(source);
      if (version !== findRequest || index !== matchIndex || source !== sheet || !findDialog.open) return;
    }
    select(r,c,false,true);
    let text;
    if ($('findValues').checked) {
      const row = await call('wb_analysis_screen',sheet,r,c,1,1);
      text = row.text ? JSON.parse(row.text.split('\t')[5]) : '';
    } else ({text} = await call('wb_input', sheet, r, c));
    if (version !== findRequest || index !== matchIndex) return;
    const label = $('findSheets').checked ? info.sheets[source].name + '.' : '';
    $('findStatus').textContent = (index + 1) + ' of ' + list.length + ' · ' + label + colName(c) + (r + 1) + ' · ' + text.slice(0, 150);
    $('replaceOne').disabled = $('replaceAll').disabled;
  }
  async function replaceFound(all) {
    if (readOnlyFile) return;
    if ($('findSheets').checked || $('findValues').checked || !$('findTextOnly').checked || info.sheets[sheet].protected) return;
    const list = await loadMatches();
    if (!list?.length || (!all && matchIndex < 0)) return;
    const selected = all ? list : [list[matchIndex]];
    const checked=selected.some(([r,c])=>cellDetails(r,c).validation);
    const [[row,col]] = selected;
    const { r1,c1,r2,c2 } = all ? matchRange() : {r1:row,c1:col,r2:row,c2:col};
    const replacement=$('replacement').value, query=queryText.value;
    if (query.includes('\0') || replacement.includes('\0')) {
      $('findProblem').textContent='A search or replacement cannot contain a null character.';
      return;
    }
    const request=findRequest,owner=sheet,version=documentVersion,index=matchIndex;
    const current=()=>request===findRequest && version===documentVersion && owner===sheet &&
      findDialog.open && index===matchIndex && queryText.value===query && $('replacement').value===replacement;
    const source=query+'\0'+replacement, data=enc.encode(source), args=[owner,r1,c1,r2,c2,matchOptions()];
    $('findProblem').textContent='';
    $('replaceOne').disabled = $('replaceAll').disabled = true;
    if (checked) {
      let accepted=false;
      try {
        const candidate=await send('wb_replacement_preview',data.slice(),...args);
        if (!current()) return;
        if (candidate.result<0) throw new Error(candidate.text);
        const records=JSON.parse(candidate.text);
        if (records.length!==candidate.result || records.some(([r,c,v])=>r<r1 || r>r2 || c<c1 || c>c2 || typeof v!=='string'))
          throw new Error('The complete replacement could not be checked.');
        const special={records,test:payload=>send('wb_replacement_preview',enc.encode(source+'\0'+payload),...args)};
        accepted=await validateTransfer('',records,{r1,c1,r2,c2},null,null,special,'Replace') && current();
      } catch(error) { $('findProblem').textContent=error.message; }
      finally {
        if (!accepted && findDialog.open && request===findRequest) {
          $('replaceAll').disabled=false;
          $('replaceOne').disabled=matchIndex<0;
        }
      }
      if (!accepted) return;
    }
    const reply = await send('wb_replace_text', data, ...args);
    clearMatches();
    if (reply.result < 0) { $('findProblem').textContent = reply.text; return; }
    await refresh();
    const outcome = 'Updated ' + int(reply.result) + (reply.result === 1 ? ' cell.' : ' cells.');
    $('findStatus').textContent = outcome;
    say(outcome);
    if (!all && reply.result && findDialog.open) {
      const next = await loadMatches();
      if (!next?.length) return;
      matchIndex = next.findIndex(([r,c]) => r > row || (r === row && c > col)) - 1;
      if (matchIndex < 0) matchIndex = next.length - 1;
      await searchNext(1);
    }
  }
  function openSearch(replacing) {
    if (editing || !info) return;
    $('findTitle').textContent=readOnlyFile?'Find in read-only workbook':'Find and replace';
    $('replacement').parentElement.hidden=$('replaceOne').hidden=$('replaceAll').hidden=!!readOnlyFile;
    $('findSheets').checked = false;
    $('findSheets').disabled = !info.sheets.some((item,i) => visibleTab(item) && i !== sheet);
    searchBox = box();
    $('findSelection').checked = searchBox.r1 !== searchBox.r2 || searchBox.c1 !== searchBox.c2;
    $('findSelection').disabled = !$('findSelection').checked;
    $('findValues').checked = false;
    $('findTextOnly').checked = replacing;
    clearMatches();
    findDialog.showModal();
    queryText.focus();
    queryText.select();
  }
  $('findCells').onclick = async () => { await finishEdit(); openSearch(false); };
  $('viewFind').onclick=()=>openSearch(false);
  $('findForm').onsubmit = e => { e.preventDefault(); searchNext(1); };
  $('findForm').oninput = e => {
    if (e.target.id === 'findValues' && e.target.checked) $('findTextOnly').checked = false;
    if (e.target.id === 'findTextOnly' && e.target.checked) $('findValues').checked = false;
    if (e.target.id === 'findSheets') {
      searchBox = box();
      $('findSelection').checked = false;
      $('findSelection').disabled = e.target.checked || (searchBox.r1 === searchBox.r2 && searchBox.c1 === searchBox.c2);
    }
    if (e.target.id !== 'replacement') clearMatches();
  };
  $('findPrev').onclick = () => searchNext(-1);
  $('replaceOne').onclick = () => replaceFound(false);
  $('replaceAll').onclick = () => replaceFound(true);
  $('findClose').onclick = () => findDialog.close();
  findDialog.onclose = () => {
    if (findDialog.open) return;
    findRequest++;
    if (!editing && document.activeElement !== nameBox) scroller.focus();
  };

  function literalLink(text) {
    return /^=HYPERLINK\(\s*"#((?:[^"]|"")*)"\s*(?:;\s*"((?:[^"]|"")*)"\s*)?\)$/i.exec(text);
  }
  function showWorkbookLink(text) {
    const link=literalLink(text);
    if(!link)return;
    const button=$('followLink');
    const raw=link[1].replaceAll('""','"');
    let target;
    try{target=workbookDestination(raw).target;}catch{return;}
    button.title='Go to '+target;
    button.setAttribute('aria-label','Follow link to '+target);
    button.hidden=false;
    const {r,c}=sel,owner=sheet,version=documentVersion;
    button.onclick=async()=>{
      const reply=await call('wb_input',owner,r,c);
      if(owner!==sheet || version!==documentVersion || editing || button.hidden ||
         sel.r!==r || sel.c!==c || reply.text!==text)return;
      try{await jumpToName(workbookDestination(raw).area);}
      catch(error){say(error.message,true);}
    };
  }
  function workbookDestination(raw) {
    const target=raw.trim().replace(/^#/,'');
    const named=info.namedRangeIndex.get(target.toUpperCase());
    if (named && visibleTab(info.sheets[named.source]))return {area:named,target};
    const match=/^(?:(?:\$?'((?:[^']|'')+)'|\$?([^.:/\[\]\\]+))\.)?(\$?[A-Z]{1,3}\$?[1-9]\d*(?::\$?[A-Z]{1,3}\$?[1-9]\d*)?)$/i.exec(target);
    if(!match)throw new Error('Use a destination in this workbook, such as Sheet2.B4.');
    const title=match[1]?.replaceAll("''","'") || match[2];
    const source=title===undefined?sheet:info.sheets.findIndex(item=>item.name.toUpperCase()===title.toUpperCase());
    if(!visibleTab(info.sheets[source]))throw new Error('Choose a visible sheet in this workbook.');
    const area=localRange(match[3],source);
    const name=info.sheets[source].name;
    const prefix=title===undefined?'':(/^[a-z_][a-z0-9_]*$/i.test(name)?name:"'"+name.replaceAll("'","''")+"'")+'.';
    return {area,target:prefix+match[3].toUpperCase()};
  }
  $('viewLink').onclick=$('workbookLink').onclick=async()=>{
    const owner=sheet,version=documentVersion;
    await finishEdit();
    if(editing || version!==documentVersion || owner!==sheet)return;
    const {r,c}=sel;
    const {text}=await call('wb_input',owner,r,c);
    if(owner!==sheet || version!==documentVersion || sel.r!==r || sel.c!==c || editing)return;
    const dialog=$('linkDialog'),destination=$('linkDestination'),caption=$('linkText'),issue=$('linkIssue');
    const link=literalLink(text);
    const locked=readOnlyFile || cellLocked() || markedSheets.size>1 || arrayAt(r,c);
    const blocked=text.startsWith('=') && !link;
    const editable=!locked && !blocked;
    const current=()=>owner===sheet && version===documentVersion && sel.r===r && sel.c===c && dialog.open;
    $('linkCell').textContent=colName(c)+(r+1);
    destination.value=link?link[1].replaceAll('""','"'):'';
    caption.value=link?(link[2]||'').replaceAll('""','"'):blocked?'':text;
    caption.disabled=!editable;
    $('linkSave').disabled=!editable;
    $('linkSave').textContent=link?'Update link':text?'Replace with link':'Insert link';
    $('linkNotice').textContent=blocked?'Existing formulas and external links are left unchanged.':
      locked?'You can navigate without editing this cell.':text && !link?
        'Saving replaces this cell with a link formula.':'Check text destinations again after renaming or moving sheets.';
    issue.textContent='';
    $('linkForm').oninput=()=>{issue.textContent='';};
    $('linkCancel').onclick=()=>dialog.close();
    const remove=$('linkRemove');
    remove.hidden=!editable || !link;
    remove.onclick=async()=>{
      if(!current() || !editable || !link)return;
      const label=(link[2]??('#'+link[1])).replaceAll('""','"');
      dialog.close();
      // Preserve strings that the input parser would otherwise recognise
      // as a number, date or formula.
      startEdit(label?"'"+label:'',false);
      await finishEdit();
    };
    $('linkGo').onclick=async()=>{
      if(!current())return;
      try{
        const {area}=workbookDestination(destination.value);
        dialog.close();
        await jumpToName(area);
      }catch(error){issue.textContent=error.message;}
    };
    $('linkForm').onsubmit=async e=>{
      e.preventDefault();
      if(!current() || !editable)return;
      try{
        const {target}=workbookDestination(destination.value);
        const quote=value=>'"'+value.replaceAll('"','""')+'"';
        const formula='=HYPERLINK('+quote('#'+target)+';'+quote(caption.value||target)+')';
        if(formula.length>4096)throw new Error('Shorten the destination or the display text.');
        dialog.close();
        startEdit(formula,false);
        await finishEdit();
      }catch(error){issue.textContent=error.message;}
    };
    dialog.showModal();destination.focus();destination.select();
  };

  const whatDialog=$('whatDialog');
  let whatPlan=null,whatRequest=0;
  function discardTable() {
    whatRequest++;
    whatPlan=null;
    $('whatResults').hidden=true;
    $('whatResults').replaceChildren();
    $('whatError').textContent=$('whatStatus').textContent='';
    $('whatApply').disabled=true;
    $('whatPreview').disabled=false;
  }
  const singleHint=$('whatHint').textContent;
  function whatMode() {
    const two=$('whatTwo').checked;
    $('whatAcross').hidden=$('whatAcross').disabled=!two;
    $('whatHint').textContent=two?
      'Place trial values down a column and across the top of an empty grid. For example, use E2:E4 and F1:H1.':singleHint;
    discardTable();
  }
  $('whatTwo').onchange=whatMode;
  $('whatIf').onclick=async()=>{
    const version=documentVersion;
    await finishEdit();
    if(editing || version!==documentVersion || whatDialog.open)return;
    discardTable();
    $('whatForm').reset();
    whatMode();
    const {r1,c1,r2,c2}=box(),start=colName(c1)+(r1+1);
    if(r1===r2 && c1===c2)$('whatModel').value=start;
    else $('whatSeries').value=start+':'+colName(c2)+(r2+1);
    whatDialog.showModal();
    $($('whatModel').value?'whatInput':'whatModel').focus();
  };
  $('whatCancel').onclick=()=>whatDialog.close();
  $('whatForm').oninput=discardTable;
  whatDialog.onclose=()=>{
    if(whatDialog.open)return;
    discardTable();
    if(document.activeElement===$('whatIf') || document.activeElement===document.body)scroller.focus();
  };
  function whatRange(id,single) {
    const raw=$(id).value.trim();
    const named=info.namedRangeIndex.get(raw.toUpperCase());
    if(named){
      if(named.source!==sheet)throw new Error('Choose a name on this worksheet.');
      if(single && named.width*named.height!==1)throw new Error('Choose a name for a single cell.');
      return named;
    }
    if(!/^\$?[a-z]{1,3}\$?[1-9]\d*(?::\$?[a-z]{1,3}\$?[1-9]\d*)?$/i.test(raw))throw new Error('Enter cell addresses on this sheet.');
    const area=localRange(raw);
    if(single && area.width*area.height!==1)throw new Error('Choose a single cell for the formula and input.');
    return area;
  }
  function whatAddress(area){return '$'+colName(area.c)+'$'+(area.r+1);}
  function whatTable(model,variable,series) {
    const {r,c,height,width}=series;
    if($('whatTwo').checked){
      const second=whatRange('whatRowInput',true),top=whatRange('whatTop',false);
      if(second.r===variable.r && second.c===variable.c)throw new Error('Choose two different input cells.');
      if(height<2 || width!==1 || top.height!==1 || top.width<2 ||
         top.r+1!==r || top.c!==c+1)throw new Error('The column and row must border the same grid, for example E2:E4 and F1:H1.');
      return {r,c:c+1,height,width:top.width,sources:[series,top],entry:(i,j)=>
        '=TABLE('+whatAddress(model)+';'+whatAddress(variable)+';$'+colName(c)+(r+i+1)+
        ';'+whatAddress(second)+';'+colName(top.c+j)+'$'+(top.r+1)+')'};
    }
    if(height*width<2 || (height!==1 && width!==1)) throw new Error('Choose a row or column of at least two numbers.');
    const down=height>1;
    if((down && model.height!==1) || (!down && model.width!==1)){
      throw new Error('Arrange formula cells across a row for a column of trials, or down a column for a row of trials.');
    }
    const count=down?model.width:model.height;
    const address=index=>whatAddress({r:model.r+(down?0:index),c:model.c+(down?index:0)});
    return {r:r+Number(!down),c:c+Number(down),height:down?height:count,width:down?count:width,
      down,count,address,sources:[series],entry:(i,j)=>{
      const source=down?'$'+colName(c)+(r+i+1):colName(c+j)+'$'+(r+1);
      return '=TABLE('+address(down?j:i)+';'+whatAddress(variable)+';'+source+')';
    }};
  }
  $('whatForm').onsubmit=async event=>{
    event.preventDefault();
    discardTable();
    const owner=sheet,version=documentVersion,request=whatRequest;
    const current=()=>whatDialog.open && owner===sheet && version===documentVersion && request===whatRequest;
    $('whatPreview').disabled=true;
    try {
      const model=whatRange('whatModel',$('whatTwo').checked),variable=whatRange('whatInput',true);
      const plan=whatTable(model,variable,whatRange('whatSeries',false));
      const {height,width,r,c}=plan;
      if(height*width>1000 || r+height>MAX_ROW || c+width>MAX_COL)throw new Error('Choose up to 1,000 results inside this sheet.');
      const trials=[];
      for(const range of plan.sources){
        const batch=new Map();
        await screenCells(owner,range.r,range.c,range.height,range.width,batch);
        if(!current())return;
        const inputs=[];
        for(let y=0;y<range.height;y++)for(let x=0;x<range.width;x++){
          const value=batch.get((range.r+y)*MAX_COL+range.c+x);
          if(value?.kind!=='n'||value.raw==='')throw new Error('Trial values must be numbers with no gaps.');
          inputs.push(value.raw);
        }
        trials.push(inputs);
      }
      const rows=[];
      for(let i=0;i<height;i++){
        const line=[];
        for(let j=0;j<width;j++){
          if(mergeAt(r+i,c+j) || cellDetails(r+i,c+j).validation)throw new Error('Choose result cells without merges or validation rules.');
          if(!rowHeight(r+i) || columnEdges[c+j+1]===columnEdges[c+j])throw new Error('Show all result rows and columns first.');
          line.push(plan.entry(i,j));
        }
        rows.push(line.join('\t'));
      }
      const data=enc.encode(rows.join('\n'));
      const preview=await send('wb_table_preview',data.slice(),owner,r,c);
      if(!current())return;
      if(preview.result<0)throw new Error(preview.text+
        (preview.text.includes('No numeric result')?' Keep changing inputs outside aggregate ranges.':''));
      const values=JSON.parse(preview.text),table=document.createElement('table');
      const header=table.createTHead().insertRow();
      const matrix=trials.length===2;
      const headers=matrix?[whatAddress(variable)+' / '+whatAddress(whatRange('whatRowInput',true)),...trials[1]]:
        ['Trial value',...Array.from({length:plan.count},(_,i)=>plan.count===1?'Result':plan.address(i))];
      for(const label of headers){
        const th=document.createElement('th');th.scope='col';th.textContent=label;header.append(th);
      }
      const body=table.createTBody();
      const span=matrix?width:plan.count;
      for(let i=0;i<trials[0].length;i++){
        const row=body.insertRow(),th=document.createElement('th');
        th.scope='row';th.textContent=trials[0][i];row.append(th);
        for(let j=0;j<span;j++){
          const index=matrix || plan.down?i*span+j:j*width+i;
          row.insertCell().textContent=values[index];
        }
      }
      $('whatResults').append(table);
      $('whatResults').hidden=false;
      $('whatStatus').textContent='Insert '+values.length+' formulas in '+colName(c)+(r+1)+':'+colName(c+width-1)+(r+height)+'.';
      whatPlan={current,data,owner,r,c};
      $('whatApply').disabled=false;
    }catch(error){if(current())$('whatError').textContent=error.message;}
    finally{if(current())$('whatPreview').disabled=false;}
  };
  $('whatApply').onclick=async()=>{
    const plan=whatPlan;
    if(!plan?.current() || $('whatApply').disabled)return;
    $('whatApply').disabled=true;
    const count=await run('Inserted what-if table',()=>send('wb_paste',plan.data,plan.owner,plan.r,plan.c));
    if(!plan.current())return;
    if(count>=0) whatDialog.close();
    else {discardTable();$('whatError').textContent=$('msg').textContent;}
  };

  const goalDialog = $('goalDialog');
  let goalRequest = 0, goalSolution = null;
  function resetGoal() {
    goalRequest++;
    goalSolution = null;
    $('goalApply').disabled = true;
    $('goalSolve').disabled = false;
    $('goalResult').textContent = '';
    $('goalError').textContent = '';
  }
  // Resolve each labelled axis independently. Establish output order by the
  // first appearance of a label, leaving the unlabelled axes positional.
  async function consolidationPlan(sources, rowNames, colNames) {
    const rows = new Map(), cols = new Map();
    const top = Number(colNames), side = Number(rowNames);
    if (sources.reduce((total,s) => total + s.width*s.height, 0) > 100000)
      throw new Error('Use at most 100,000 source cells.');
    const indexed = [];
    function field(cells, r, c) {
      const cell = cells.get(r * MAX_COL + c);
      const label = cell?.text;
      if (!label || !label.trim() || cell.kind === 'e' || /[\t\r\n]/.test(label) || label.length > 512)
        throw new Error('Use non-empty, single-line labels up to 512 characters.');
      return label;
    }
    function axis(count, read, order) {
      const positions = new Map();
      for (let i=0; i<count; i++) {
        const name = read ? read(i) : i;
        if (!order.has(name)) order.set(name,order.size);
        const index = order.get(name);
        if (positions.has(index)) throw new Error('Use unique labels on each axis within a source range.');
        positions.set(index,i);
      }
      return positions;
    }
    for (const source of sources) {
      const {r,c,height,width} = source;
      if (width <= side || height <= top) throw new Error('Include data beside each label.');
      if ((!rowNames && height !== sources[0].height) || (!colNames && width !== sources[0].width))
        throw new Error('Use ranges of the same size on axes without labels.');
      const cells = new Map();
      if (rowNames) await screenCells(source.source,r,c,height,1,cells,true);
      if (colNames) await screenCells(source.source,r,c,1,width,cells,true);
      const y = axis(height-top,rowNames ? i => field(cells,r+top+i,c) : null,rows);
      const x = axis(width-side,colNames ? i => field(cells,r,c+side+i) : null,cols);
      indexed.push({source, y,x, corner: cells.get(r * MAX_COL + c)?.text || ''});
    }
    const rowLabels = [...rows.keys()], colLabels = [...cols.keys()];
    const label = value => "'" + value;
    return {
      width: cols.size+side, height: rows.size+top,
      entry(y,x,fn) {
        if (y < top && x < side) {
          const name = indexed[0].corner;
          return name && name.length <= 512 && !/[\t\r\n]/.test(name) &&
            indexed.every(item => item.corner === name) ? label(name) : '';
        }
        if (y < top) return label(colLabels[x-side]);
        if (x < side) return label(rowLabels[y-top]);
        const args = [];
        for (const item of indexed) {
          const row = item.y.get(y-top), col = item.x.get(x-side);
          if (row === undefined || col === undefined) continue;
          const s = item.source;
          args.push(absoluteCellAddress(s.source,s.r+top+row,s.c+side+col));
        }
        return args.length ? '=' + fn + '(' + args.join(';') + ')' : '';
      },
    };
  }

  const combineDialog = $('combineDialog');
  $('consolidate').onclick = async () => {
    await finishEdit();
    const b = box();
    $('combineSources').value = b.r1 === b.r2 && b.c1 === b.c2 ? ''
      : colName(b.c1) + (b.r1 + 1) + ':' + colName(b.c2) + (b.r2 + 1) + '\n';
    $('combineTarget').value = $('combineSources').value ? '' : colName(b.c1) + (b.r1 + 1);
    $('combineRows').checked = $('combineCols').checked = false;
    $('combineStatus').textContent = '';
    combineDialog.showModal();
    $('combineSources').focus();
  };
  $('combineCancel').onclick = () => combineDialog.close();
  $('combineForm').onsubmit = async event => {
    event.preventDefault();
    const owner = sheet, version = documentVersion;
    const status = $('combineStatus');
    const apply = $('combineApply');
    if (apply.disabled) return;
    apply.disabled = true;
    try {
      const lines = $('combineSources').value.split(/\r?\n/).map(line => line.trim()).filter(Boolean);
      if (lines.length < 2 || lines.length > 32) throw new Error('Enter 2 to 32 source ranges.');
      if (lines.some(line => line.split(':').length > 2)) throw new Error('Use one range per line.');
      const sources = lines.map(line => localRange(line));
      const plan = await consolidationPlan(sources, $('combineRows').checked, $('combineCols').checked);
      if (!combineDialog.open || version !== documentVersion || sheet !== owner) return;
      const { width, height } = plan;
      const input = $('combineTarget').value.trim();
      if (!/^\$?[A-Za-z]+\$?\d+$/.test(input)) throw new Error('Choose one destination cell on this sheet.');
      const { r, c } = localRange(input);
      if (width * height > 10000 ||
          r + height > MAX_ROW || c + width > MAX_COL) throw new Error('Choose up to 10,000 results and 100,000 source cells within the sheet.');
      if (sources.some(s => s.source === owner && s.r < r + height && r < s.r + s.height &&
                             s.c < c + width && c < s.c + s.width)) throw new Error('Choose a destination outside the source ranges.');
      const fn = $('combineFunction').value;
      const current = await call('wb_screen', owner, r, c, height, width);
      if (!combineDialog.open || version !== documentVersion || sheet !== owner) return;
      if (current.text) throw new Error('Choose an empty destination. No values were replaced.');
      const results = [];
      for (let y = 0; y < height; y++) {
        const row = [];
        for (let x = 0; x < width; x++) {
          if (mergeAt(r + y, c + x) || cellDetails(r + y, c + x).validation) {
            throw new Error('Choose a destination without merged cells or validation rules.');
          }
          row.push(plan.entry(y,x,fn));
        }
        results.push(row.join('\t'));
      }
      const count = await run('Consolidated ' + sources.length + ' ranges', () =>
        send('wb_paste', enc.encode(results.join('\n')), owner, r, c));
      if (count >= 0) combineDialog.close();
      else status.textContent = $('msg').textContent;
    } catch (error) {
      status.textContent = error.message;
    } finally {
      apply.disabled = false;
    }
  };

  // Only this fixed parser is compiled into the worker. User input crosses
  // the boundary as a message, never as JavaScript or a document script.
  function literalMacroWorker() {
    self.onmessage = ({ data: source }) => {
      try {
        if (source.length > 16384) throw new Error('Choose a shorter macro.');
        const sourceLines = source.split(/\r?\n/).map(s => s.trim()).filter(s => s && !s.startsWith("'"));
        if (!/^Sub\s+[a-z_]\w*\s*(?:\(\s*\))?$/i.test(sourceLines.shift() || '') ||
            !/^End\s+Sub$/i.test(sourceLines.pop() || '')) throw new Error('Use one Sub ending with End Sub.');
        if (!sourceLines.length || sourceLines.length > 100) throw new Error('Use 1 to 100 assignments.');
        const plan = [], addresses = new Set();
        for (const line of sourceLines) {
          const match = /^ThisComponent\.CurrentController\.ActiveSheet\.getCellRangeByName\(\s*"([A-Z]{1,3})([1-9]\d{0,6})"\s*\)\.(Value|String)\s*=\s*(.+)$/i.exec(line);
          if (!match) throw new Error('Only literal Value and String assignments are supported.');
          const [, letters, row, type, rhs] = match;
          const address = letters.toUpperCase() + row;
          if (addresses.has(address)) throw new Error('Use each cell once.');
          addresses.add(address);
          if (type.toLowerCase() === 'value') {
            if (!/^[+-]?(?:\d+(?:\.\d*)?|\.\d+)(?:[Ee][+-]?\d+)?$/.test(rhs) || !Number.isFinite(Number(rhs))) {
              throw new Error('Use a finite numeric literal for Value.');
            }
            plan.push([address, 'number', String(Number(rhs))]);
          } else {
            if (!/^"(?:[^"\x00-\x1f]|"")*"$/.test(rhs)) throw new Error('Use a double-quoted text literal for String.');
            plan.push([address, 'text', rhs.slice(1,-1).replaceAll('""','"')]);
          }
        }
        self.postMessage({plan});
      } catch (error) { self.postMessage({error:error.message}); }
    };
  }

  const macroDialog = $('macroDialog'), macroSource = $('macroSource'), macroStatus = $('macroStatus');
  let pendingMacro, macroWorker, macroRequest = 0, macroTimeout;
  function resetMacro() {
    macroRequest++;
    pendingMacro = null;
    macroWorker?.terminate();
    macroWorker = null;
    clearTimeout(macroTimeout);
    $('macroRun').disabled = true;
    $('macroWrites').replaceChildren();
    macroStatus.textContent = '';
  }
  $('macroEditor').onclick = async () => {
    await finishEdit();
    resetMacro();
    macroSource.value = '';
    macroDialog.showModal();
    macroSource.focus();
  };
  macroSource.oninput = resetMacro;
  macroDialog.onclose = () => { resetMacro(); macroSource.value = ''; };
  $('macroClose').onclick = () => macroDialog.close();
  $('macroExample').onclick = () => {
    resetMacro();
    macroSource.value = 'Sub Example\n  ThisComponent.CurrentController.ActiveSheet.getCellRangeByName("A1").String = "Units"\n' +
      '  ThisComponent.CurrentController.ActiveSheet.getCellRangeByName("B1").Value = 8\nEnd Sub';
  };
  $('macroPreview').onclick = () => {
    resetMacro();
    if (info.sheets[sheet].protected) { macroStatus.textContent = 'This sheet is protected.'; return; }
    const version = documentVersion, owner = sheet, request = macroRequest, source = macroSource.value;
    const url = URL.createObjectURL(new Blob(['(' + literalMacroWorker.toString() + ')();'], { type:'text/javascript' }));
    try {
      const worker = macroWorker = new Worker(url);
      const fail = reason => {
        if (request === macroRequest) { resetMacro(); macroStatus.textContent = reason; }
      };
      macroTimeout = setTimeout(() => fail('The preview took too long.'), 3000);
      worker.onerror = () => fail('The isolated preview is unavailable.');
      worker.onmessage = async ({ data }) => {
        worker.terminate();
        clearTimeout(macroTimeout);
        if (request !== macroRequest) return;
        if (data.error) return fail(data.error);
        try {
          const lines = [], labels = [];
          for (const [address, kind, value] of data.plan) {
            const {r,c} = localRange(address);
            if (cellDetails(r,c).validation || mergeAt(r,c)) throw new Error('Choose unmerged cells without validation.');
            const old = await call('wb_input', owner, r, c);
            if (request !== macroRequest || owner !== sheet || version !== documentVersion) return;
            if (old.text.startsWith('=')) throw new Error('A formula in ' + address + ' would be replaced.');
            labels.push(address + ' · ' + (old.text || '(blank)') + ' → ' + (value || '(blank)'));
            lines.push([r,c,kind,value].join('\t'));
          }
          for (const label of labels) {
            const item = document.createElement('li');
            item.textContent = label;
            $('macroWrites').append(item);
          }
          macroStatus.textContent = 'Proposed changes on ' + info.sheets[owner].name + '. Review each cell before running.';
          pendingMacro = { source, owner, version, lines };
          $('macroRun').disabled = false;
        } catch (error) { fail(error.message); }
      };
      worker.postMessage(source);
    } catch {
      resetMacro();
      macroStatus.textContent = 'The isolated preview is unavailable.';
    } finally { URL.revokeObjectURL(url); }
  };
  $('macroRun').onclick = async () => {
    const plan = pendingMacro;
    resetMacro();
    if (!plan || plan.source !== macroSource.value || plan.owner !== sheet || plan.version !== documentVersion) return;
    const count = await run('Applied local macro', () =>
      send('wb_literals', enc.encode(plan.lines.join('\n')), plan.owner));
    if (count >= 0) macroDialog.close();
    else macroStatus.textContent = msg.textContent;
  };

  const areaDialog = $('areaDialog'), areaFile = $('areaFile'), areaChoice = $('areaChoice');
  let linkRequest = 0;
  $('areaRefresh').onclick = async () => {
    await finishEdit();
    const links = display?.sheets[sheet]?.links || [];
    if (!links.length) return;
    const address = (row,col) => colName(col) + (row + 1);
    areaChoice.replaceChildren(...links.map(({ name,r,c,height,width },i) =>
      new Option(name + ' → ' + address(r,c) + ':' + address(r + height - 1,c + width - 1), String(i))));
    areaFile.value = '';
    $('areaApply').disabled = true;
    $('areaStatus').textContent = '';
    areaDialog.showModal();
  };
  areaFile.onchange = () => {
    $('areaApply').disabled = !areaFile.files.length;
    $('areaStatus').textContent = '';
  };
  $('areaCancel').onclick = () => areaDialog.close();
  areaDialog.onclose = () => { linkRequest++; areaFile.value = ''; };
  $('areaForm').onsubmit = async event => {
    event.preventDefault();
    const version = documentVersion, target = sheet, request = ++linkRequest;
    const file = areaFile.files[0], status = $('areaStatus');
    if (!file || $('areaApply').disabled) return;
    const { name,r,c,height,width } = display.sheets[sheet].links[Number(areaChoice.value)];
    $('areaApply').disabled = areaChoice.disabled = areaFile.disabled = true;
    try {
      if (!/\.ods$/i.test(file.name) || file.size > 32 * 1024 * 1024) throw new Error('Choose an ODS file up to 32 MiB.');
      for (let y = r; y < r + height; y++) for (let x = c; x < c + width; x++) {
        if (cellDetails(y,x).validation) throw new Error('The destination contains validation rules.');
      }
      const header = enc.encode(name + '\0');
      const payload = new Uint8Array(header.length + file.size);
      payload.set(header);
      payload.set(new Uint8Array(await file.arrayBuffer()), header.length);
      if (!areaDialog.open || request !== linkRequest || version !== documentVersion || target !== sheet) return;
      const count = await run('Refreshed linked range', () =>
        send('wb_refresh_link', payload, target, r, c, height, width));
      if (count >= 0) areaDialog.close();
      else status.textContent = msg.textContent;
    } catch (error) {
      status.textContent = error.message;
    } finally {
      areaChoice.disabled = areaFile.disabled = false;
      $('areaApply').disabled = !areaFile.files.length;
    }
  };

  $('recordingStatus').onclick=()=>{
    if (entryRecorder!==null) $('recordEntries').click();
  };
  $('recordEntries').onclick=async()=>{
    if (readOnlyFile || info.recordBlocked) return;
    await finishEdit();
    if (editing || readOnlyFile || info.recordBlocked) return;
    if (entryRecorder!==null) {
      setEntryRecorder(null);
      say('Stopped recording. Existing changes are still available in Review.');
      scroller.focus();
    } else $('recordDialog').showModal();
  };
  $('recordCancel').onclick=()=>$('recordDialog').close();
  $('recordForm').onsubmit=event=>{
    event.preventDefault();
    if (!readOnlyFile && !info.recordBlocked) {
      setEntryRecorder($('entryAuthor').value.trim());
      say('Recording cell entries, copies, directional fills, pasted contents and clears.');
    }
    $('recordDialog').close();
    scroller.focus();
  };
  const reviewDialog = $('reviewDialog'), reviewChoice = $('reviewChoice');
  let visibleChanges = [];
  let reviewScope = null;
  function resetReviewFilters() {
    $('reviewFrom').value = $('reviewThrough').value = $('reviewFind').value = '';
    $('reviewBy').value = '';
    $('reviewInRange').checked = false;
    $('reviewUnrecorded').checked = false;
  }
  function lockReviewFilters(busy) {
    for (const id of ['reviewFind','reviewInRange','reviewUnrecorded','reviewBy','reviewFrom','reviewThrough','reviewClear']) $(id).disabled = busy;
    $('reviewLocate').disabled = busy || !visibleChanges.length;
    $('changeComment').disabled = busy;
    $('reviewChains').disabled = $('reviewGroupAccept').disabled = $('reviewGroupReject').disabled = busy;
  }
  function listChanges(preferred = 0, keep = null) {
    const records = info.changes || [];
    if (!records.length) {
      visibleChanges = [];
      reviewDialog.close();
      return;
    }
    const terms = $('reviewFind').value.trim().toLowerCase().split(/\s+/).filter(Boolean);
    const area = $('reviewInRange').checked ? reviewScope : null;
    const authorChoice=$('reviewBy').value;
    const authors=new Set(records.map(item=>item[4].trim()));
    // Never silently broaden the selection when the last match goes away.
    if (authorChoice) authors.add(authorChoice.slice(1));
    $('reviewBy').replaceChildren(new Option('All authors',''),...Array.from(authors).sort().map(name=>
      new Option(name || '(No author recorded)', '='+name)));
    $('reviewBy').value=authorChoice;
    const start = $('reviewFrom').value, end = $('reviewThrough').value;
    const invalid = !$('reviewFrom').validity.valid || !$('reviewThrough').validity.valid;
    const reversed = start && end && start > end;
    const unrecorded=$('reviewUnrecorded').checked;
    visibleChanges = records.filter(([,s,r,c,author,date,,,,later,comment]) => {
      if (unrecorded && later==null) return false;
      if (invalid || reversed) return false;
      if (start || end) {
        // Use the civil date in the change record, independent of this browser's time zone.
        const day = date.slice(0,10);
        if (!/^\d{4}-\d\d-\d\d$/.test(day) || !Number.isFinite(Date.parse(day)) ||
            new Date(day).toISOString().slice(0,10)!==day || (start && day<start) || (end && day>end)) return false;
      }
      if (area && (s!==area.sheet || r<area.r1 || r>area.r2 || c<area.c1 || c>area.c2)) return false;
      if (authorChoice && '='+author.trim()!==authorChoice) return false;
      if (!terms.length) return true;
      const address = colName(c) + (r+1);
      const text = [info.sheets[s].name,address,author.trim() || 'Unknown author',date.replace('T',' '),comment || ''].join(' ').toLowerCase();
      return terms.every(term => text.includes(term));
    });
    reviewChoice.replaceChildren(...visibleChanges.map(([id,s,r,c]) =>
      new Option(info.sheets[s].name + ' · ' + colName(c) + (r + 1), String(id))));
    const empty = visibleChanges.length === 0;
    $('reviewAll').hidden = !!readOnlyFile || visibleChanges.length < 2;
    $('reviewChains').hidden = !!readOnlyFile || !visibleChanges.some(item=>item[8]);
    $('reviewCount').textContent = invalid ? 'Enter a valid date or clear the filters.' :
      reversed ? 'The end date must be on or after the start date.' :
      empty ? 'No matching changes. Clear the filters to see all pending cells.' :
      visibleChanges.length + ' of ' + records.length + ' pending cells';
    reviewChoice.disabled = empty;
    $('reviewLocate').disabled = empty;
    $('reviewValues').hidden = empty;
    if (empty) {
      $('reviewBefore').textContent = $('reviewAfter').textContent = '';
      $('changeNote').hidden = $('changeComment').hidden = true;
      $('reviewStatus').textContent = $('reviewDetails').textContent = '';
      $('reviewLater').hidden = $('reviewRecord').disabled = true;
      $('reviewReject').disabled = $('reviewAccept').disabled = true;
      return;
    }
    const retained = keep ? visibleChanges.findIndex(([,s,r,c]) => s===keep[1] && r===keep[2] && c===keep[3]) : -1;
    reviewChoice.selectedIndex = retained >= 0 ? retained : Math.min(preferred, visibleChanges.length - 1);
    reviewChoice.onchange();
  }
  $('reviewFind').oninput = () => listChanges(0,visibleChanges[reviewChoice.selectedIndex]);
  $('reviewInRange').onchange = $('reviewFind').oninput;
  $('reviewUnrecorded').onchange = $('reviewFind').oninput;
  $('reviewMarks').onchange = () => requestDraw();
  $('reviewBy').onchange = $('reviewFind').oninput;
  $('reviewFrom').oninput = $('reviewThrough').oninput = $('reviewFind').oninput;
  $('reviewClear').onclick = () => {
    resetReviewFilters();
    $('reviewFind').oninput();
    $('reviewFind').focus();
  };
  reviewDialog.addEventListener('close',()=>{visibleChanges=[];});
  reviewChoice.onchange = () => {
    const [,s,,,author,date,previous,current,linked,later,comment] = visibleChanges[reviewChoice.selectedIndex];
    $('reviewBefore').textContent = previous || '(blank)';
    $('reviewAfter').textContent = current || '(blank)';
    $('reviewDetails').textContent = [author.trim() || 'Unknown author', date.replace('T', ' ')].filter(Boolean).join(' · ');
    const locked = info.sheets[s].protected || !!readOnlyFile;
    $('changeNote').hidden = !comment;
    $('changeNote').textContent = comment || '';
    $('changeComment').hidden = locked || comment===undefined;
    $('changeComment').textContent = comment ? 'Edit comment…' : 'Add comment…';
    $('reviewLater').hidden = later == null || locked;
    $('reviewLaterValue').textContent = later || '(blank)';
    $('reviewRecord').disabled = $('reviewLater').hidden;
    $('reviewAccept').disabled = $('reviewReject').disabled = locked || later != null;
    $('reviewAccept').textContent = linked ? 'Accept chain' : 'Accept';
    $('reviewReject').textContent = linked ? 'Reject latest' : 'Reject';
    $('reviewStatus').textContent = readOnlyFile ? 'Read-only. Edit a copy to accept or reject changes.' :
      locked ? 'Changes cannot be made in this view.' :
      later != null ? 'Record your replacement as another step, or close this window and undo it before reviewing.' :
      linked ? 'Accept all pending edits to this cell, or reject only the latest to review the previous step.' :
      'Accept keeps the current value. Reject restores the previous value.';
  };
  $('reviewChanges').onclick = $('viewReview').onclick = () => openReview(false);
  async function openReview(unrecorded) {
    await finishEdit();
    if (editing || !info.changes?.length || reviewDialog.open) return;
    $('reviewAuthor').value = '';
    resetReviewFilters();
    $('reviewUnrecorded').checked=unrecorded;
    reviewScope = {sheet, ...box()};
    const {r1,c1,r2,c2} = reviewScope;
    const start = colName(c1)+(r1+1), end = colName(c2)+(r2+1);
    $('reviewScopeLabel').textContent = 'Only '+info.sheets[sheet].name+' · '+start+(start===end ? '' : ':'+end);
    lockReviewFilters(false);
    listChanges();
    reviewDialog.showModal();
  }
  let batchSelection=null;
  function reviewMatches(accept,chains=false) {
    if (readOnlyFile || visibleChanges.length<(chains?1:2) || reviewChoice.disabled) return;
    const items=visibleChanges.slice();
    const count=items.length;
    const hasLinks=items.some(item=>item[8]);
    const blocked=items.some(item=>info.sheets[item[1]].protected || item[9]!=null);
    batchSelection={items,accept,chains,version:documentVersion};
    $('batchTitle').textContent=(accept?'Accept':'Reject')+' changes in '+count+' cells?';
    $('batchSummary').textContent=(accept ?
      'Keep the current values.'+(hasLinks?' For linked cells, this also accepts earlier pending steps, even when their details do not match the filter.':'') :
      'Restore the previous value in each cell.'+(hasLinks?' Only the latest step per cell is rejected. Earlier steps remain available for review.':''))+
      ' Undo reverses the whole decision.';
    const shown=items.slice(0,8).map(([,s,r,c])=>info.sheets[s].name+' · '+colName(c)+(r+1));
    $('batchAddresses').textContent=shown.join(', ')+(count>8?' and '+(count-8)+' more.':'');
    $('batchApply').textContent=(accept?'Accept':'Reject')+' in '+count+' cells';
    if (chains) {
      const scope=count===1?'1 cell':count+' cells';
      $('batchTitle').textContent='Reject all pending steps in '+scope+'?';
      $('batchSummary').textContent='Restore the original value or formula in each matching cell. This also rejects earlier pending steps outside the filter. Undo reverses the whole decision.';
      $('batchApply').textContent='Reject all steps in '+scope;
    }
    $('batchApply').disabled=blocked;
    $('batchError').textContent=blocked?'The selection includes a protected sheet or an unrecorded edit. Resolve it or narrow the filters.':'';
    $('reviewBatch').showModal();
  }
  $('reviewGroupAccept').onclick=()=>reviewMatches(true);
  $('reviewGroupReject').onclick=()=>reviewMatches(false);
  $('reviewChains').onclick=()=>reviewMatches(false,true);
  $('batchCancel').onclick=()=>$('reviewBatch').close();
  $('reviewBatch').onclose=()=>{batchSelection=null;};
  $('batchApply').onclick=async()=>{
    if (!batchSelection || $('batchApply').disabled || readOnlyFile) return;
    const {items,accept,chains,version}=batchSelection;
    if (version!==documentVersion) return;
    const data=enc.encode(items.map(item=>item[0]).join(','));
    $('batchApply').disabled=$('batchCancel').disabled=true;
    try {
      const result=await run((accept?'Accepted':'Rejected')+' changes in '+items.length+' cells',
        ()=>send('wb_review_edits',data,chains?2:Number(accept)));
      if (version!==documentVersion) return;
      if (result<0) {
        $('batchError').textContent=msg.textContent;
        return;
      }
      $('reviewBatch').close();
      if (reviewDialog.open) listChanges();
    } finally {
      $('batchCancel').disabled=false;
    }
  };
  $('changeComment').onclick=()=>{
    const item=visibleChanges[reviewChoice.selectedIndex];
    if (readOnlyFile || !item || item[10]===undefined || info.sheets[item[1]].protected) return;
    $('changeCommentTitle').textContent='Comment on '+info.sheets[item[1]].name+' · '+colName(item[3])+(item[2]+1);
    $('changeCommentInput').value=item[10];
    $('changeCommentError').textContent='';
    $('changeCommentDialog').showModal();
  };
  $('changeCommentCancel').onclick=()=>$('changeCommentDialog').close();
  $('changeCommentForm').onsubmit=async event=>{
    event.preventDefault();
    const index=reviewChoice.selectedIndex, item=visibleChanges[index];
    if (readOnlyFile || !item || $('changeCommentApply').disabled) return;
    $('changeCommentApply').disabled=true;
    try {
      const payload=enc.encode($('changeCommentInput').value);
      const result=await run('Updated review comment',()=>send('wb_change_comment',payload,item[0]));
      if (result<0) { $('changeCommentError').textContent=msg.textContent; return; }
      $('changeCommentDialog').close();
      if (reviewDialog.open) listChanges(index,item);
    } finally { $('changeCommentApply').disabled=false; }
  };
  $('reviewRecord').onclick = async () => {
    if (readOnlyFile || $('reviewRecord').disabled) return;
    const index=reviewChoice.selectedIndex;
    const selected=visibleChanges[index];
    const [id]=selected;
    const now=new Date();
    const stamp=new Date(now.getTime()-now.getTimezoneOffset()*60000).toISOString().slice(0,19);
    const data=enc.encode([$('reviewAuthor').value.trim(),stamp].join('\0'));
    lockReviewFilters(true);
    reviewChoice.disabled=$('reviewRecord').disabled=true;
    const result=await run('Recorded next change',()=>send('wb_record_link',data,id));
    lockReviewFilters(false);
    reviewChoice.disabled=false;
    if (!reviewDialog.open) return;
    if (result < 0) {
      reviewChoice.onchange();
      $('reviewStatus').textContent=msg.textContent;
      return;
    }
    listChanges(index,selected);
  };
  async function decideChange(accept) {
    if (readOnlyFile || reviewChoice.disabled) return;
    const index = reviewChoice.selectedIndex, id = Number(reviewChoice.value);
    const selected = visibleChanges[index];
    lockReviewFilters(true);
    reviewChoice.disabled = $('reviewAccept').disabled = $('reviewReject').disabled = true;
    const result = await run(accept ? 'Accepted cell change' : 'Rejected cell change', () => call('wb_review', id, Number(accept)));
    lockReviewFilters(false);
    reviewChoice.disabled = false;
    if (!reviewDialog.open) return;
    if (result >= 0) {
      listChanges(index,selected);
    } else {
      reviewChoice.onchange();
      $('reviewStatus').textContent = msg.textContent;
    }
  }
  $('reviewAccept').onclick = () => decideChange(true);
  $('reviewReject').onclick = () => decideChange(false);
  $('reviewClose').onclick = () => reviewDialog.close();
  $('reviewLocate').onclick = async () => {
    const chosen=visibleChanges[reviewChoice.selectedIndex];
    if (!chosen || reviewChoice.disabled) return;
    const [,source,r,c]=chosen;
    const target=info.sheets[source];
    if (!target || target.hiddenTab || target.scenario) {
      $('reviewStatus').textContent='This change is on a hidden sheet. Show the worksheet first.';
      return;
    }
    const version=documentVersion;
    reviewDialog.close();
    if (sheet!==source || markedSheets.size>1) await activateSheet(source);
    if (version!==documentVersion || sheet!==source) return;
    if (!W(c) || !rowHeight(r)) {
      say('The changed row or column is hidden. Show it before locating the change.',true);
      return;
    }
    await jumpToName({source,r,c,height:1,width:1});
  };

  function scenarioItems() {
    return info.sheets.flatMap((item,index) => item.scenario ? [{...item,index}] : [])
      .concat(info.captures || []);
  }
  function scenarioByIndex(id) {
    return scenarioItems().find(item => item.index === Number(id));
  }
  const captureDialog = $('captureDialog');
  $('captureScenario').onclick = async () => {
    await finishEdit();
    const { r1,c1,r2,c2 } = box();
    const owner = sheet, version = documentVersion;
    $('captureRange').textContent = 'Inputs: ' + traceAddress([sheet,r1,c1,r2,c2]);
    $('captureName').value = '';
    $('captureComment').value = '';
    $('captureError').textContent = '';
    $('captureForm').onsubmit = async event => {
      event.preventDefault();
      if (version !== documentVersion || owner !== sheet || $('captureApply').disabled) return;
      $('captureApply').disabled = true;
      try {
        const name = $('captureName').value.trim();
        const content = enc.encode(name + '\0' + $('captureComment').value);
        const reply = await send('wb_capture_scenario', content, owner, r1,c1,r2,c2);
        if (reply.result < 0) { $('captureError').textContent = reply.text; return; }
        captureDialog.close();
        await refresh();
        say('Captured ' + name + '. Use Switch scenario to restore these inputs.');
        scroller.focus();
      } finally { $('captureApply').disabled = false; }
    };
    captureDialog.showModal();
    $('captureName').focus();
  };
  $('captureCancel').onclick = () => captureDialog.close();

  const scenarioDialog = $('scenarioDialog'), scenarioChoice = $('scenarioChoice');
  $('scenarioPicker').onclick = async () => {
    await finishEdit();
    const entries = scenarioItems().filter(item => item.scenario.base === sheet)
      .map(item => new Option(item.name + (item.scenario.active ? ' (active)' : ''), String(item.index)));
    if (!entries.length) return;
    scenarioChoice.replaceChildren(...entries);
    const active = entries.find(entry => scenarioByIndex(entry.value).scenario.active);
    if (active) scenarioChoice.value = active.value;
    scenarioChoice.onchange();
    scenarioDialog.showModal();
    scenarioChoice.focus();
  };
  scenarioChoice.onchange = () => {
    const data = scenarioByIndex(scenarioChoice.value).scenario;
    const address = (r,c) => colName(c) + (r + 1);
    $('scenarioComment').textContent = data.comment;
    $('scenarioRanges').textContent = 'Changing cells: ' + data.ranges.map(([r,c,y,x]) =>
      address(r,c) + (r === y && c === x ? '' : ':' + address(y,x))).join(', ');
    const copyBack = info.sheets.filter(item => item.scenario?.base === sheet &&
      item.scenario.active && item.scenario.copyBack).map(item => item.name);
    $('scenarioNotice').textContent = copyBack.length
      ? 'Switching overlapping ranges saves current inputs back to ' + copyBack.join(', ') + '.'
      : 'Switching replaces the inputs in these cells. Undo restores them.';
    $('scenarioStatus').textContent = !data.ranges.length ? 'This scenario has no readable ranges.' : '';
    $('scenarioApply').disabled = data.active || !data.ranges.length;
  };
  $('scenarioCancel').onclick = () => scenarioDialog.close();
  $('scenarioForm').onsubmit = async event => {
    event.preventDefault();
    if ($('scenarioApply').disabled) return;
    const index = Number(scenarioChoice.value), owner = sheet;
    const title = scenarioByIndex(index).name;
    $('scenarioApply').disabled = true;
    const count = await run('Applied scenario ' + title, () => call('wb_scenario', owner, index));
    if (count >= 0) scenarioDialog.close();
    else {
      $('scenarioStatus').textContent = msg.textContent;
      $('scenarioApply').disabled = false;
    }
  };

  const solverDialog = $('solverDialog');
  let solveToken = 0;
  function resetSolver() {
    solveToken++;
    $('solveResult').textContent = '';
    $('solveApply').disabled = true;
    $('solveApply').onclick = null;
    $('solvePreview').disabled = false;
  }
  $('solver').onclick = async () => {
    await finishEdit();
    resetSolver();
    $('solverForm').reset();
    $('solveObjective').value = colName(sel.c) + (sel.r + 1);
    solverDialog.showModal();
    $('solveInputs').focus();
  };
  $('solverForm').oninput = resetSolver;
  $('solveCancel').onclick = () => solverDialog.close();
  solverDialog.onclose = resetSolver;
  $('solverForm').onsubmit = async event => {
    event.preventDefault();
    resetSolver();
    const token = solveToken, version = documentVersion, owner = sheet;
    const active = () => solverDialog.open && solveToken === token && owner === sheet && version === documentVersion;
    const result = $('solveResult');
    function address(id, pair = false) {
      const text = $(id).value.trim();
      if (!/^\$?[a-z]+\$?\d+(?::\$?[a-z]+\$?\d+)?$/i.test(text)) throw new Error('Use cell addresses on this sheet.');
      const area = localRange(text);
      if (area.width * area.height > (pair ? 2 : 1)) throw new Error('Choose one objective, one constraint and up to two adjacent inputs.');
      return area;
    }
    try {
      const goal = address('solveObjective'), check = address('solveConstraint');
      const { r, c, width, height } = address('solveInputs', true);
      const labels = [];
      for (let row = r; row < r + height; row++) for (let col = c; col < c + width; col++) {
        if (mergeAt(row, col) || cellDetails(row, col).validation) throw new Error('Use unmerged changing cells without validation rules.');
        labels.push(colName(col) + (row + 1));
      }
      $('solvePreview').disabled = true;
      result.textContent = 'Checking combinations…';
      const reply = await call('wb_solve', owner, goal.r, goal.c, r, c, r + height - 1, c + width - 1,
        check.r, check.c, $('solveLow').valueAsNumber, $('solveHigh').valueAsNumber,
        $('solveLimit').valueAsNumber, Number($('solveComparison').value), Number($('solveMode').value));
      if (!active()) return;
      if (reply.result < 0) throw new Error(reply.text);
      const [optimum, actual, ...values] = reply.text.split('\t');
      if (values.length !== labels.length) throw new Error('No complete solution was returned.');
      result.textContent = labels.map((label, i) => label + ' = ' + values[i]).join(', ') +
        '. Objective ' + optimum + '. Constraint value ' + actual + '.';
      $('solveApply').disabled = false;
      $('solveApply').onclick = async () => {
        if (!active()) return;
        $('solveApply').disabled = true;
        const block = values.join(width === 1 ? '\n' : '\t');
        const changed = await run('Applied integer solution', () => send('wb_paste', enc.encode(block), owner, r, c));
        if (changed >= 0) solverDialog.close();
        else result.textContent = msg.textContent;
      };
    } catch (error) {
      if (active()) result.textContent = error.message;
    } finally {
      if (active()) $('solvePreview').disabled = false;
    }
  };

  $('goalSeek').onclick = async () => {
    await finishEdit();
    if (info.sheets[sheet].protected) return say('This sheet is protected.', true);
    resetGoal();
    $('goalCell').value = colName(sel.c) + (sel.r + 1);
    $('goalTarget').value = '';
    $('goalVariable').value = '';
    goalDialog.showModal();
    $('goalTarget').focus();
  };
  $('goalForm').oninput = resetGoal;
  $('goalCancel').onclick = () => goalDialog.close();
  goalDialog.onclose = () => { resetGoal(); if (document.activeElement !== nameBox) scroller.focus(); };
  $('goalForm').onsubmit = async event => {
    event.preventDefault();
    resetGoal();
    const request = goalRequest, version = documentVersion, owner = sheet;
    function address(id) {
      const text = $(id).value.trim().toUpperCase();
      if (!/^\$?[A-Z]{1,3}\$?[1-9]\d*$/.test(text)) throw new Error('Choose a single cell on this sheet, such as B2.');
      const cell = localRange(text);
      const merge = mergeAt(cell.r, cell.c);
      if (merge && (cell.r !== merge.r || cell.c !== merge.c)) throw new Error('Choose the top-left cell of the merge.');
      return cell;
    }
    try {
      const target = $('goalTarget').valueAsNumber;
      const formula = address('goalCell'), variable = address('goalVariable');
      if (formula.r === variable.r && formula.c === variable.c) throw new Error('Choose different cells for the formula and the input.');
      $('goalSolve').disabled = true;
      $('goalResult').textContent = 'Trying values…';
      const reply = await call('wb_goal_seek', owner, formula.r, formula.c, variable.r, variable.c, target);
      if (request !== goalRequest || owner !== sheet || version !== documentVersion) return;
      if (reply.result < 0) throw new Error(reply.text);
      const [input, result] = reply.text.split('\t');
      if (![input, result].every(n => n && Number.isFinite(Number(n)))) throw new Error('No finite solution.');
      const label = cell => colName(cell.c) + (cell.r + 1);
      const show = number => Number(Number(number).toPrecision(12)).toString();
      $('goalResult').textContent = 'Set ' + label(variable) + ' to ' + show(input) + ' for ' + label(formula) + ' = ' + show(result) + '.';
      goalSolution = { owner, version, variable, input };
      $('goalApply').disabled = false;
    } catch (error) {
      $('goalResult').textContent = '';
      $('goalError').textContent = error.message;
    } finally {
      if (request === goalRequest) $('goalSolve').disabled = false;
    }
  };
  $('goalApply').onclick = async () => {
    if (!goalSolution || goalSolution.owner !== sheet || goalSolution.version !== documentVersion) return;
    const { variable, input } = goalSolution;
    goalDialog.close();
    select(variable.r, variable.c, false, true);
    startEdit(input, true);
    await finishEdit();
  };

  function chartImage(chart, object, series, plot, categories) {
    if (chart.pie) return pieChartGraphic(chart, object, series[0], categories);
    if (chart.scatter) return scatterChartGraphic(chart, object, series[0]);
    if (chart.radar) return radarChartGraphic(chart, object, series, plot, categories);
    if (chart.stock) return stockChartGraphic(chart, object, series, plot, categories);
    if (chart.kind === 'bar') return horizontalChartGraphic(chart, object, series, plot, categories);
    return chartGraphic(chart, object, series, plot, categories);
  }

  const wizard = $('chartWizard'), chartDialog = $('insertChartDialog');
  const steps = Array.from($('wizardSteps').children), panels = Array.from($('wizardPanels').children);
  const typeHints = [
    'Compare amounts across categories. Choose the data range and series in the next steps.',
    'Follow changes over time. Use the first labels for dates or periods.',
    'Compare amounts with long category names.',
    'Show how the size of each series changes across categories.',
    'Compare the total and the contribution of each series over time.',
    'Show parts of a whole. Choose a single value series.',
    'Compare paired numeric values. The first vector supplies X and one series supplies Y.',
    'Compare profiles across a shared set of categories.',
    'Select four series in open, low, high and close order, plus categories.',
  ];
  let stage, wizardOwner, wizardVersion, vectorKey, vectors, previewId = 0, readyChart;
  // A bad rectangle can be repaired on Data range. A series error can be
  // repaired on Series. Neither should travel into a stale preview.
  function updateWizardSteps() {
    steps[2].disabled = !vectorKey;
    steps[3].disabled = !readyChart;
    $('wizardNext').disabled = stage === 1 ? !vectorKey : stage === 2 && !readyChart;
  }
  function goToStage(index) {
    if ((index === 2 && !vectorKey) || (index === 3 && !readyChart)) return;
    stage = clamp(index, 0, 3);
    steps.forEach((button, i) => {
      if (i === stage) button.setAttribute('aria-current', 'step');
      else button.removeAttribute('aria-current');
      panels[i].hidden = i !== stage;
    });
    $('chartStep').textContent = 'Step ' + (stage + 1) + ' of 4';
    updateWizardSteps();
    $('wizardBack').hidden = stage === 0;
    $('wizardNext').hidden = stage === 3;
    $('wizardFinish').hidden = stage !== 3;
  }

  function listVectors() {
    $('wizardSeries').replaceChildren();
    vectors.forEach((vector, index) => {
      const row = document.createElement('div'), label = document.createElement('label');
      const text = document.createElement('span'), checkbox = document.createElement('input');
      checkbox.type = 'checkbox';
      checkbox.checked = vector.included;
      checkbox.oninput = () => { vector.included = checkbox.checked; };
      text.textContent = vector.name;
      text.title = vector.cells;
      label.append(checkbox, text);
      row.append(label);
      for (const delta of [-1, 1]) {
        const button = document.createElement('button');
        button.type = 'button';
        button.textContent = delta < 0 ? '↑' : '↓';
        button.setAttribute('aria-label', 'Move ' + vector.name + (delta < 0 ? ' up' : ' down'));
        button.disabled = !vectors[index + delta];
        button.onclick = () => {
          vectors.splice(index, 1);
          vectors.splice(index + delta, 0, vector);
          listVectors();
          previewChart();
        };
        row.append(button);
      }
      const links = document.createElement('details'), summary = document.createElement('summary');
      summary.textContent = vector.cells || 'Choose values';
      links.append(summary);
      for (const [key, title] of [['label', 'Label cell'], ['cells', 'Values']]) {
        const field = document.createElement('label'), input = document.createElement('input');
        field.textContent = title;
        input.value = vector[key];
        input.autocomplete = 'off';
        input.oninput = () => {
          vector[key] = input.value.trim();
          if (key === 'cells') summary.textContent = vector.cells || 'Choose values';
        };
        field.append(input);
        links.append(field);
      }
      row.append(links);
      $('wizardSeries').append(row);
    });
  }

  async function previewChart() {
    const request = ++previewId;
    readyChart = null;
    $('wizardFinish').disabled = true;
    updateWizardSteps();
    const error = $('wizardError');
    error.textContent = '';
    const kind = Number($('insertChartKind').value), rows = $('chartDirection').value === 'rows';
    const one = kind === 5 || kind === 6;
    const firstRow = $('chartFirstRow'), firstColumn = $('chartFirstColumn');
    firstRow.disabled = rows && kind === 6;
    firstColumn.disabled = !rows && kind === 6;
    $('chartXYNote').hidden = kind !== 6;
    $('chartAxisFields').hidden = kind > 4;
    $('chartStatistics').hidden = kind > 1;
    $('trendTypeField').hidden = kind > 1 || !$('wizardTrend').checked;
    $('wizardFitSummary').hidden = true;
    $('wizardErrors').disabled = kind > 1;
    $('chartTypeHint').textContent = typeHints[kind];
    const view = $('wizardGraphic'), legend = $('wizardLegendPreview'), sourceLabel = $('wizardSource');
    try {
      const address = $('insertChartRange').value.trim().toUpperCase();
      if (!/^\$?[A-Z]+\$?\d+(?::\$?[A-Z]+\$?\d+)?$/.test(address)) {
        vectorKey = null;
        throw new Error('Enter a local range such as A1:C12.');
      }
      let range;
      try { range = localRange(address); }
      catch (problem) { vectorKey = null; throw problem; }
      const { r, c, height, width } = range;
      if (sheet !== wizardOwner || documentVersion !== wizardVersion) throw new Error('Return to the original sheet to insert the chart.');
      const headings = (rows ? firstColumn : firstRow).checked;
      const skip = Number((rows ? firstRow : firstColumn).checked || kind === 6);
      const count = (rows ? height : width) - skip, points = (rows ? width : height) - Number(headings);
      if (count < 1 || count > 24 || points < 1 || points > 500) {
        vectorKey = null;
        $('wizardSeries').replaceChildren();
        throw new Error('Choose a range with 1–24 series and 1–500 points after labels.');
      }
      const key = [address, rows, headings, skip, one].join('/');
      if (key !== vectorKey) {
        const cells = new Map();
        if (headings) await screenCells(sheet, r, c, rows ? height : 1, rows ? 1 : width, cells, true);
        if (request !== previewId) return;
        vectorKey = key;
        const first = colName(c + Number(rows && headings)) + (r + 1 + Number(!rows && headings));
        const last = colName(rows ? c + width - 1 : c) + (rows ? r + 1 : r + height);
        $('wizardCategories').value = first + ':' + last;
        $('categoryField').hidden = !skip;
        vectors = Array.from({ length: count }, (_, i) => {
          const offset = skip + i, row = r + (rows ? offset : 0), col = c + (rows ? 0 : offset);
          const name = cells.get(row * MAX_COL + col)?.text || (rows ? 'Row ' + (row + 1) : 'Column ' + colName(col));
          const start = colName(col + Number(rows && headings)) + (row + 1 + Number(!rows && headings));
          const end = colName(rows ? c + width - 1 : col) + (rows ? row + 1 : r + height);
          return { name, label: headings ? colName(col) + (row + 1) : '', cells: start + ':' + end, offset, included: !one || i === 0 };
        });
        listVectors();
      }
      $('categoryField').querySelector('span').textContent = kind === 6 ? 'X values' : 'Categories';
      const addressOf = (input, label) => {
        if (!input && label) return '';
        if (!input || input.split(':').length > 2) throw new Error('Choose a value range for each series.');
        const range = localRange(input);
        if (range.source !== sheet) throw new Error('Use cells on the current sheet.');
        if (label && (range.height !== 1 || range.width !== 1)) throw new Error('Choose one cell for the label.');
        return label ? absoluteCellAddress(sheet, range.r, range.c) : absoluteRangeAddress(range);
      };
      const links = [skip ? addressOf($('wizardCategories').value.trim(), false) : ''];
      for (const vector of vectors.filter(v => v.included)) {
        links.push(addressOf(vector.label, true), addressOf(vector.cells, false));
      }
      const order = vectors.filter(v => v.included).map(v => v.offset);
      const axes = kind <= 4, stats = kind <= 1;
      const flags = (rows ? 'r' : '') + (firstRow.checked ? 't' : '') + (firstColumn.checked ? 'l' : '')
        + ($('wizardLegend').checked ? 'v' : '') + (axes && $('wizardGrid').checked ? 'g' : '')
        + (stats && $('wizardLabels').checked ? 'd' : '') + (stats && $('wizardTrend').checked
          ? ({ linear:'f', logarithmic:'h', exponential:'e', power:'p' })[$('wizardFit').value] : '');
      const title = $('insertChartName').value.trim();
      const data = enc.encode([title, axes ? $('wizardX').value.trim() : '', axes ? $('wizardY').value.trim() : '',
        flags, order.join(','), stats ? $('wizardErrors').value || '0' : '0', ...links].join('\0'));
      const args = [wizardOwner, r, c, r + height - 1, c + width - 1, kind];
      const response = await send('wb_chart_preview', data, ...args);
      if (request !== previewId) return;
      if (response.result < 0) throw new Error(response.text);
      const chart = CalcDisplay.readChart(response.text);
      const { categories, series } = await chartVectors(chart, sheet);
      if (request !== previewId) return;
      const plot = chartPlotState(chart, series);
      if (!plot.values.length || series.some(s => !s.values.some(v => v?.kind === 'n' && v.raw !== ''))) {
        throw new Error('Each included series needs numeric data. Check labels, range and series.');
      }
      if (chart.trend) {
        const fits = series.map(({values},i) => fitSeries(chart.trends[i], values, plot.pointValue));
        if (fits.some(fit => !fit)) {
          const positive = ['power','exponential'].includes(chart.trend);
          throw new Error('Each trendline needs at least two ' + (positive ? 'positive ' : '') + 'values.');
        }
        $('wizardFitSummary').textContent = fits.map((fit,i) => series[i].label + ' · ' + fit.summary).join(' | ');
        $('wizardFitSummary').hidden = false;
      }
      const picture = chartImage(chart, { name: 'Preview' }, series, plot, categories);
      if (!picture) throw new Error('Check the selected values for this chart type.');
      view.replaceChildren(picture);
      $('wizardTitle').textContent = title;
      legend.replaceChildren();
      if (chart.legend) series.forEach((item, i) => {
        const label = document.createElement('span');
        label.style.setProperty('--ink', chartSeriesColours[i % chartSeriesColours.length]);
        label.textContent = item.label;
        legend.append(label);
      });
      sourceLabel.textContent = address + ' · ' + series.length + ' series · ' + points + ' points';
      readyChart = { data, args };
      $('wizardFinish').disabled = false;
    } catch (problem) {
      if (request !== previewId) return;
      view.replaceChildren();
      legend.replaceChildren();
      $('wizardTitle').textContent = sourceLabel.textContent = '';
      error.textContent = problem.message;
    } finally {
      if (request === previewId) updateWizardSteps();
    }
  }

  $('insertChart').onclick = async () => {
    await finishEdit();
    wizard.reset();
    readyChart = null;
    wizardOwner = sheet;
    wizardVersion = documentVersion;
    vectorKey = null;
    $('insertChartRange').value = nameBox.value;
    goToStage(0);
    chartDialog.showModal();
    previewChart();
  };
  $('pickChartRange').onclick = () => {
    chartDialog.close();
    $('chartPicker').hidden = false;
    $('bar').inert = tabs.inert = true;
    scroller.focus();
  };
  function resumeChart(useSelection) {
    if (useSelection) $('insertChartRange').value = nameBox.value;
    $('chartPicker').hidden = true;
    $('bar').inert = tabs.inert = false;
    chartDialog.showModal();
    previewChart();
  }
  $('takeChartRange').onclick = () => resumeChart(true);
  $('keepChartRange').onclick = () => resumeChart(false);
  steps.forEach((step, i) => step.onclick = () => goToStage(i));
  $('wizardNext').onclick = () => goToStage(stage + 1);
  $('wizardBack').onclick = () => goToStage(stage - 1);
  $('wizardCancel').onclick = () => chartDialog.close();
  chartDialog.onclose = () => {
    // A delayed close event must not steal focus from the range picker.
    if (!chartDialog.open) {
      previewId++;
      if ($('chartPicker').hidden && document.activeElement !== nameBox) scroller.focus();
    }
  };
  wizard.oninput = previewChart;
  document.addEventListener('keydown', event => {
    if (event.key === 'Escape' && !$('chartPicker').hidden) {
      event.preventDefault();
      resumeChart(false);
    }
  });
  wizard.onsubmit = async e => {
    e.preventDefault();
    if (stage < 3) { goToStage(stage + 1); return; }
    if (!readyChart || wizardVersion !== documentVersion || wizardOwner !== sheet) return;
    const { data, args } = readyChart;
    readyChart = null;
    $('wizardFinish').disabled = true;
    const result = await run('Inserted chart', () => send('wb_insert_chart', data, ...args));
    if (result >= 0) chartDialog.close();
    else $('wizardError').textContent = msg.textContent;
  };

  function chartValueDomain(values, chart) {
    const scale = chart.valueScale;
    if (scale?.logarithmic) {
      const positive = values.filter(value => value > 0);
      const autoMin = positive.length
        ? Math.max(Number.MIN_VALUE, 10 ** Math.floor(Math.log10(Math.min(...positive)))) : 1;
      const autoMax = positive.length
        ? Math.min(Number.MAX_VALUE, 10 ** Math.ceil(Math.log10(Math.max(...positive)))) : 10;
      const minimum = scale.minimum > 0 ? scale.minimum : null;
      const maximum = scale.maximum > 0 ? scale.maximum : null;
      let min = minimum ?? autoMin, max = maximum ?? autoMax;
      if (min >= max && maximum == null) max = Math.min(Number.MAX_VALUE, min * 10);
      if (min >= max && minimum == null) min = Math.max(Number.MIN_VALUE, max / 10);
      if (min < max) return { min, max };
      return { min: autoMin < autoMax ? autoMin : Math.max(Number.MIN_VALUE, autoMin / 10), max: autoMax };
    }
    const numbers = chart.kind === 'line' && values.length ? values : [0, ...values];
    const autoMin = Math.min(...numbers), autoMax = Math.max(...numbers);
    let min = scale?.minimum ?? autoMin, max = scale?.maximum ?? autoMax;
    if (min >= max && scale?.minimum != null && scale.maximum == null) max = min + Math.max(1, Math.abs(min) / 10);
    if (min >= max && scale?.maximum != null && scale.minimum == null) min = max - Math.max(1, Math.abs(max) / 10);
    if (min > max || !Number.isFinite(max - min)) return { min: autoMin, max: autoMax };
    return { min, max };
  }

  function chartScaleTicks(min, max, interval, logarithmic) {
    if (logarithmic && interval == null) interval = 1;
    if (!(interval > 0) || min >= max) return [];
    const first = logarithmic ? Math.ceil(Math.log10(min) / interval - 1e-12) * interval : min;
    const last = logarithmic ? Math.log10(max) : max;
    const count = Math.floor((last - first) / interval + 1e-12) + 1;
    if (!Number.isFinite(count) || count < 1) return [];
    const stride = Math.max(1, Math.ceil(count / 12));
    const ticks = [];
    for (let index = 0; index < count && ticks.length < 12; index += stride) {
      const tick = first + index * interval;
      ticks.push(logarithmic ? 10 ** tick : tick);
    }
    return ticks;
  }

  async function linkedChart(object) {
    const { text } = await send('wb_chart_xml', enc.encode(decodeURIComponent(object.path)));
    const chart = CalcDisplay.readChart(text);
    if (!chart || (!chart.series.length && (!chart.kindEditable || !chart.categories))) {
      throw new Error('This object has no readable chart series.');
    }
    return chart;
  }

  async function chartVectors(chart, owner) {
    const categories = await chartVector(chart, chart.categories, owner);
    const series = await Promise.all(chart.series.slice(0, 24).map(async (item, i) => ({
      label: (await chartVector(chart, item.label, owner))[0]?.text || 'Series ' + (i + 1),
      values: await chartVector(chart, item.values, owner),
      domain: chart.scatter ? await chartVector(chart, item.domain, owner) : null,
    })));
    return { categories, series };
  }

  function drawingAnchor(frame,source=sheet) {
    if (frame.row===undefined || frame.column===undefined) return [0,0];
    let r=frame.row, c=frame.column, pos=0;
    const partial=info.cellShifts || [];
    const move = (vertical,at,n,insert) => {
      const value=vertical ? r : c;
      if (value<at) return;
      const next=insert ? value+n : Math.max(at,value-n);
      if (vertical) r=next; else c=next;
    };
    for (let i=0; i<=info.lineOps.length; i++) {
      while (pos<partial.length && partial[pos][0]===i) {
        const [,owner,vertical,at,n,insert,first,last]=partial[pos++];
        const axis=vertical ? c : r;
        if (source===owner && first<=axis && axis<=last) move(vertical,at,n,insert);
      }
      const line=info.lineOps[i];
      if (line && line[0]===source) move(...line.slice(1));
    }
    return [r,c];
  }

  const shapeColour=n=>'#'+n.toString(16).padStart(6,'0');
  function worksheetShapes(owner=sheet) {
    const positions=new Map((info.shapePositions || []).filter(([i])=>i===owner).map(([,name,rect])=>[name,rect]));
    const stored=(display?.sheets[owner]?.shapes || []).filter(item=>{
      const rect=positions.get(item.name);
      return !rect || rect[2]>0 || rect[3]>0;
    }).map(item=>{
      const values=positions.get(item.name);
      return values ? {...item,geometry:values.map(n=>n*mmToPixel/100)} : item;
    });
    return [...stored,...(info.drawings || []).filter(item=>item.owner===owner)];
  }
  function paintShape(target,item,x,y,w,h) {
    target.save();
    target.beginPath();
    if (item.kind===0) target.rect(x,y,w,h);
    else if (item.kind===1) target.ellipse(x+w/2,y+h/2,w/2,h/2,0,0,Math.PI*2);
    else {
      target.moveTo(x,item.kind===2?y:y+h);
      target.lineTo(x+w,item.kind===2?y+h:y);
    }
    if (item.fill && item.kind<2) {target.fillStyle=item.fill;target.fill();}
    if (item.stroke) {
      target.strokeStyle=item.stroke;
      target.lineWidth=Math.max(0.5,item.thickness);
      target.stroke();
    }
    target.restore();
  }

  $('insertShape').onclick=async()=>{
    await finishEdit();
    if (editing || readOnlyFile || document.body.inert) return;
    if (info.sheets[sheet].protected) return say('This sheet is protected.',true);
    const owner=sheet,version=documentVersion;
    const dialog=$('shapeDialog'),form=$('shapeForm'),submit=$('shapeApply');
    const coords=['shapeX','shapeY','shapeW','shapeH'].map(id=>$(id));
    const range=box(),address=(r,c)=>colName(c)+(r+1);
    $('shapeRange').textContent=address(range.r1,range.c1)+':'+address(range.r2,range.c2);
    $('shapeAlign').onclick=()=>{
      const {r1,c1,r2,c2}=range,mode=$('shapeAlignment').value;
      const unit=p=>Math.round(p*100/mmToPixel);
      const left=unit(columnEdges[c1]),top=unit(rowOffset(r1));
      const right=unit(columnEdges[c2+1]),bottom=unit(rowOffset(r2+1));
      const [, ,width,height]=values();
      const next=values();
      if (mode==='fit') next.splice(0,4,left,top,right-left,bottom-top);
      else if (mode==='left') next[0]=left;
      else if (mode==='right') next[0]=right-width;
      else if (mode==='center') next[0]=Math.round((left+right-width)/2);
      else if (mode==='top') next[1]=top;
      else if (mode==='bottom') next[1]=bottom-height;
      else if (mode==='middle') next[1]=Math.round((top+bottom-height)/2);
      if (next.some((v,i)=>!Number.isFinite(v)||v<Number(coords[i].min)*100||v>Number(coords[i].max)*100)) {
        issues.textContent='The drawing would fall outside the supported area. Select another range or change its size.';
        return;
      }
      coords.forEach((input,i)=>input.value=(next[i]/100).toFixed(2));
      show();
    };
    const objects=worksheetShapes(),choice=$('shapeChoice');
    const names=['Rectangle','Ellipse','Line ↘','Line ↗'];
    $('shapePicker').hidden=!objects.length;
    choice.replaceChildren(new Option('New drawing',''),...objects.map((p,i)=>
      new Option((i+1)+' · '+names[p.kind]+(p.title?' · '+p.title:'')+(p.id?'':p.name?' (saved)':' (template)'),String(i))));
    let editingId=0,savedName='';
    const issues=$('shapeIssue'),preview=$('shapePreview');
    const values=()=>coords.map(input=>Math.round(input.valueAsNumber*100));
    function atCell(){
      $('shapeX').value=Math.min(10000,columnEdges[sel.c]/mmToPixel).toFixed(2);
      $('shapeY').value=Math.min(10000,rowOffset(sel.r)/mmToPixel).toFixed(2);
    }
    function target(id,copy,name='') {
      editingId=id;
      savedName=name;
      for (const control of ['shapeKind','shapeTitle','shapeFill','shapeStroke','shapeWeight']) $(control).disabled=!!savedName;
      $('shapeHeading').textContent=savedName?'Move or resize a drawing':id?'Edit a shape':'Draw a shape';
      submit.textContent=(id || savedName)?'Apply changes':'Insert shape';
      $('removeShape').disabled=$('shapeCopy').disabled=!id && !savedName;
      $('shapeContext').textContent=savedName?'The original title and style will stay in place. Use as template to create a separate drawing.':
        copy?'New copy at the current cell. The original stays in place.':'';
      if (copy) atCell();
      show();
    }
    function choose() {
      const p=choice.value===''?null:objects[Number(choice.value)];
      if (!p) {
        form.reset();atCell();target(0,false);return;
      }
      $('shapeKind').value=String(p.kind);
      $('shapeTitle').value=p.title||'';
      coords.forEach((input,i)=>input.value=(p.geometry[i]/mmToPixel).toFixed(2));
      $('shapeFill').value=p.fill||'#ffffff';
      $('shapeStroke').value=p.stroke||'#000000';
      $('shapeWeight').value=p.stroke?(p.thickness/mmToPixel).toFixed(2):'0';
      target(p.id||0,!p.id && !p.name,p.name||'');
    }
    choice.onchange=choose;
    $('shapeCopy').onclick=()=>{choice.value='';target(0,true);};
    $('removeShape').onclick=async()=>{
      if ((!savedName && !editingId) || readOnlyFile || !dialog.open) return;
      const confirm=$('removeDrawingDialog'),id=editingId,name=savedName;
      $('removeDrawingText').textContent=info.sheets[owner].name+' · '+choice.selectedOptions[0].text;
      confirm.returnValue='cancel';
      const remove=await new Promise(resolve=>{
        confirm.onclose=()=>resolve(confirm.returnValue==='remove');
        confirm.showModal();
      });
      if (!remove || !dialog.open || version!==documentVersion || sheet!==owner ||
          editingId!==id || savedName!==name || readOnlyFile) return;
      const result=await send('wb_remove_shape',enc.encode(name),owner,id);
      if (result.result<0) {issues.textContent=result.text;return;}
      if (version!==documentVersion || sheet!==owner) return;
      await refresh();
      if (dialog.open) dialog.close();
      say('Removed drawing.');
    };
    function show() {
      issues.textContent='';
      const context=preview.getContext('2d');
      context.clearRect(0,0,preview.width,preview.height);
      const line=Number($('shapeKind').value)>=2;
      $('shapeFill').disabled=!!savedName || line;
      $('shapeW').min=$('shapeH').min=line?'0':'1';
      $('shapeWeight').min=line?'0.01':'0';
      submit.disabled=!form.checkValidity();
      if (submit.disabled) {issues.textContent='Check the position, size and outline.';return;}
      const [,,w,h]=values(),weight=Number($('shapeWeight').value)*100;
      if (line && Math.max(w,h)<100) {
        submit.disabled=true;
        issues.textContent='Use at least 1 mm for the width or height of a line.';
        return;
      }
      const scale=Math.min((preview.width-16)/(w+weight),(preview.height-16)/(h+weight));
      const item={kind:Number($('shapeKind').value),fill:$('shapeFill').value,
        stroke:weight?$('shapeStroke').value:null,thickness:scale*weight};
      paintShape(context,item,(preview.width-w*scale)/2,(preview.height-h*scale)/2,w*scale,h*scale);
      const label=line?(h===0?'Horizontal line':w===0?'Vertical line':item.kind===2?'Descending line':'Ascending line'):names[item.kind];
      preview.setAttribute('aria-label',label+' preview, '+w/100+' by '+h/100+' mm');
    }
    form.oninput=show;
    $('shapeCancel').onclick=()=>dialog.close();
    dialog.onclose=()=>{
      if (dialog.open) return;
      form.oninput=form.onsubmit=null;
      choice.onchange=$('shapeCopy').onclick=$('removeShape').onclick=null;
      $('shapeAlign').onclick=null;
      if (version===documentVersion && !editing && [document.body,$('insertShape')].includes(document.activeElement)) scroller.focus();
    };
    form.onsubmit=async e=>{
      e.preventDefault();
      if (submit.disabled || !dialog.open || version!==documentVersion || owner!==sheet || readOnlyFile) return;
      submit.disabled=true;
      const rgb=id=>parseInt($(id).value.slice(1),16);
      const response=savedName?await send('wb_move_page_shape',enc.encode(savedName),owner,...values())
        :await send('wb_page_shape',enc.encode($('shapeTitle').value.trim()),owner,editingId,
        Number($('shapeKind').value),...values(),rgb('shapeFill'),rgb('shapeStroke'),Math.round($('shapeWeight').valueAsNumber*100));
      if (response.result<0) {issues.textContent=response.text;submit.disabled=false;return;}
      if (version!==documentVersion || owner!==sheet) return;
      await refresh();
      if (dialog.open) dialog.close();
      say(editingId||savedName?'Updated shape.':'Inserted shape.');
    };
    choice.value='';
    choose();
    dialog.showModal();
  };

  function paintPicture(picture,rr,cc) {
    const f=picture.placement;
    if (!f) return;
    const [r,c]=picture.current ? [f.row,f.column] : drawingAnchor(f);
    if (r===undefined || c===undefined) return;
    const x=cc.edge+columnEdges[c]-columnEdges[cc.begin]+f.x;
    const y=rr.edge+rowOffset(r)-rowOffset(rr.begin)+f.y;
    if (x>=cc.limit || y>=rr.limit || x+f.width<=cc.edge || y+f.height<=rr.edge) return;
    const entry=pictureCache.get(picture.path);
    if (entry?.bitmap) {
      const source=cropBox(entry.bitmap,pictureCrop(picture));
      if (source) ctx.drawImage(entry.bitmap,...source,x,y,f.width,f.height);
    }
    if (entry) return;
    const state={};
    pictureCache.set(picture.path,state);
    send('wb_picture',enc.encode(picture.path)).then(async reply => {
      if (!reply.bytes || state!==pictureCache.get(picture.path)) return;
      const bitmap=await createImageBitmap(new Blob([reply.bytes]));
      if (state!==pictureCache.get(picture.path)) { bitmap.close(); return; }
      const tone=pictureTone(picture);
      if (tone.some((v,i)=>v!==defaultTone[i])) {
        const canvas=document.createElement('canvas');
        const scale=Math.min(1,8192/bitmap.width,8192/bitmap.height,Math.sqrt(8000000/(bitmap.width*bitmap.height)));
        canvas.width=Math.max(1,Math.round(bitmap.width*scale));canvas.height=Math.max(1,Math.round(bitmap.height*scale));
        const ctx=canvas.getContext('2d');
        ctx.drawImage(bitmap,0,0,canvas.width,canvas.height);
        bitmap.close();
        renderTone(ctx,tone);
        const rendered=await createImageBitmap(canvas);
        if(state!==pictureCache.get(picture.path)){rendered.close();return;}
        state.bitmap=rendered;
      } else state.bitmap=bitmap;
      requestDraw();
    }).catch(()=>{ /* Keep unsupported pictures untouched in the package. */ });
  }

  const pictureCrop=pic=>info.crops?.get(pic.path) || pic.crop || [0,0,0,0];
  function cropBox(bitmap,values) {
    const [top,right,bottom,left]=values.map(v=>v*mmToPixel/100);
    const width=bitmap.width-left-right,height=bitmap.height-top-bottom;
    return width>=1 && height>=1?[left,top,width,height]:null;
  }

  const defaultTone=[0,0,0,0,0,100,0,0];
  const pictureTone=pic=>info.tones?.get(pic.path) || pic.tone || defaultTone;
  function renderTone(ctx,settings) {
    if (!settings.some((v,i)=>v!==defaultTone[i])) return;
    const [light,contrast,red,green,blue,gamma,mode,transparency]=settings;
    const slope=contrast>=0 ? 100/Math.max(1,100-contrast) : Math.max(0,1+contrast/100);
    const tables=[red,green,blue].map(offset=>{
      const map=new Uint8ClampedArray(256);
      for(let i=0;i<256;i++){
        const v=(i/255-0.5)*slope+0.5+(light+offset)/100;
        map[i]=255*Math.pow(Math.max(0,Math.min(1,v)),100/Math.max(1,gamma));
      }
      return map;
    });
    const image=ctx.getImageData(0,0,ctx.canvas.width,ctx.canvas.height),data=image.data;
    for (let i=0;i<data.length;i+=4) {
      data[i]=tables[0][data[i]];data[i+1]=tables[1][data[i+1]];data[i+2]=tables[2][data[i+2]];
      if (mode===1 || mode===2) {
        const level=(77*data[i]+151*data[i+1]+28*data[i+2])>>8;
        data[i]=data[i+1]=data[i+2]=mode===1?level:level<128?0:255;
      } else if (mode===3) {
        for(let c=0;c<3;c++) data[i+c]=data[i+c]*0.5+160;
      }
      if (transparency>0) data[i+3]*=(100-transparency)/100;
    }
    ctx.putImageData(image,0,0);
  }

  const pictureOptions={
    mirrorX:{full:true,help:'Exchange the left and right sides of the embedded picture. The frame stays in place.'},
    mirrorY:{full:true,help:'Exchange the top and bottom of the embedded picture. The frame stays in place.'},
    crop:{help:'Hide margins while keeping the full image in your file. This is not redaction. The preview assumes 96 pixels per inch.'},
    tone:{help:'Choose a display mode. Transparency runs from 0% (opaque) to 100% (invisible). Set brightness, contrast and channels from −100% to 100%, and gamma from 10% to 1,000%.'},
    relief:{label:'Light direction (degrees)',min:0,max:359,initial:315,full:true,
      help:'Set the angle clockwise from the right. Use 0° for right, 90° for below, 180° for left or 270° for above.'},
    sobel:{label:'Sensitivity (%)',min:1,max:200,initial:100,full:true,flip:true,
      help:'Show changes in brightness as dark contours. Invert the result for light contours.'},
    median:{full:true,help:'Replace isolated speckles with the median colour of nearby visible pixels.'},
    sharp:{label:'Strength (%)',min:0,max:200,initial:50,full:true,
      help:'Emphasise differences between each pixel and its neighbours. Higher settings can amplify noise.'},
    smooth:{label:'Strength (%)',min:0,max:100,initial:100,full:true,
      help:'Soften the picture using the visible colours of each pixel and its neighbours.'},
    pop:{full:true,help:'Cycle colours in order of use. Photos are reduced to at most 256 colours first.'},
    poster:{label:'Maximum colours',min:2,max:256,initial:16,full:true,
      help:'Reduce similar colours to a smaller palette. The original image determines the colours.'},
    mosaic:{label:'Tile width (pixels)',min:1,max:1024,initial:8,tiles:true,
      help:'Set each tile size in original image pixels. Transparent areas stay transparent.'},
    sepia:{label:'Aging (%)',min:0,max:100,initial:50,
      help:'Add a warm brown tone. Choose 0% for the original image or 100% for full sepia.'},
    invert:{help:'Reverse each colour channel. Transparency stays unchanged.'},
    solar:{label:'Threshold (%)',min:0,max:100,initial:50,flip:true,
      help:'Reverse pixels brighter than the threshold. Invert the result to reverse darker pixels instead.'},
  };
  // Limit the working histogram to 32,768 entries even on a large photo.
  function picturePalette(data,limit) {
    const bins=new Array(32768), occupied=[];
    const key=i=>((data[i]>>3)<<10)|((data[i+1]>>3)<<5)|(data[i+2]>>3);
    for (let i=0;i<data.length;i+=4) {
      const alpha=data[i+3];
      if (!alpha) continue;
      const id=key(i);
      if (!bins[id]) {bins[id]=[0,0,0,0]; occupied.push(bins[id]);}
      const point=bins[id];
      for (let c=0;c<3;c++) point[c]+=data[i+c]*alpha;
      point[3]+=alpha;
    }
    if (!occupied.length) return;
    for (const p of occupied) for (let c=0;c<3;c++) p[c]/=p[3];
    function box(points) {
      const min=[255,255,255],max=[0,0,0];
      let weight=0;
      for(const p of points) {
        weight+=p[3];
        for(let c=0;c<3;c++) {min[c]=Math.min(min[c],p[c]);max[c]=Math.max(max[c],p[c]);}
      }
      const ranges=max.map((v,c)=>v-min[c]), spread=Math.max(...ranges);
      return {points,weight,channel:ranges.indexOf(spread),score:weight*spread};
    }
    const groups=[box(occupied)];
    while (groups.length<limit) {
      const part=groups.reduce((a,b)=>a.score>=b.score?a:b);
      if (!part.score) break;
      const {points,channel,weight}=part;
      points.sort((a,b)=>a[channel]-b[channel]);
      let cut=0,total=0;
      while (cut<points.length-1 && total<weight/2) total+=points[cut++][3];
      groups.splice(groups.indexOf(part),1,box(points.slice(0,cut)),box(points.slice(cut)));
    }
    for (const {points,weight} of groups) for (let c=0;c<3;c++) {
      let sum=0;
      for (const p of points) sum+=p[c]*p[3];
      for (const p of points) p[c]=Math.round(sum/weight);
    }
    for (let i=0;i<data.length;i+=4) if (data[i+3]) {
      const color=bins[key(i)];
      for (let c=0;c<3;c++) data[i+c]=color[c];
    }
  }

  // Read the unmodified picture throughout the pass. A transparent
  // neighbour contributes no colour and the original alpha is retained.
  function pictureDetail(data,mode,strength,width,height) {
    const original=data.slice(),ratio=(mode==='sharp'?-1:1)*strength/100;
    for (let y=0;y<height;y++) for(let x=0;x<width;x++) {
      const target=4*(y*width+x);
      if (!original[target+3]) continue;
      let red=0,green=0,blue=0,total=0;
      for(let v=Math.max(0,y-1);v<=Math.min(height-1,y+1);v++) {
        for(let u=Math.max(0,x-1);u<=Math.min(width-1,x+1);u++) {
          const i=4*(v*width+u),a=original[i+3];
          red+=original[i]*a;green+=original[i+1]*a;blue+=original[i+2]*a;total+=a;
        }
      }
      data[target]+=ratio*(red/total-original[target]);
      data[target+1]+=ratio*(green/total-original[target+1]);
      data[target+2]+=ratio*(blue/total-original[target+2]);
    }
  }

  function removePictureNoise(data,width,height) {
    const src=data.slice(),values=new Uint8Array(9);
    for(let y=0;y<height;y++) for(let x=0;x<width;x++) {
      const index=(y*width+x)*4;
      if (!src[index+3]) continue;
      for(let c=0;c<3;c++) {
        let n=0;
        for(let row=Math.max(0,y-1);row<=Math.min(height-1,y+1);row++) {
          for(let col=Math.max(0,x-1);col<=Math.min(width-1,x+1);col++) {
            const at=4*(row*width+col);
            if (!src[at+3]) continue;
            let j=n++;
            while(j && values[j-1]>src[at+c]) {values[j]=values[j-1];j--;}
            values[j]=src[at+c];
          }
        }
        data[index+c]=(values[(n-1)>>1]+values[n>>1])/2;
      }
    }
  }

  function pictureContours(pixels,width,height,amount,flip,mode) {
    const angle=amount*Math.PI/180,lightX=Math.cos(angle),lightY=Math.sin(angle);
    const luma=new Uint8Array(width*height);
    for(let i=0;i<luma.length;i++) {
      const p=i*4;
      luma[i]=(77*pixels[p]+151*pixels[p+1]+28*pixels[p+2])>>8;
    }
    const sample=(x,y,base)=>{
      const where=Math.min(height-1,Math.max(y,0))*width+Math.min(width-1,Math.max(x,0));
      return pixels[where*4+3]?luma[where]:base;
    };
    for(let y=0;y<height;y++) for(let x=0;x<width;x++) {
      const target=(y*width+x)*4;
      if (!pixels[target+3]) continue;
      const mid=luma[target/4];
      const nw=sample(x-1,y-1,mid),n=sample(x,y-1,mid),ne=sample(x+1,y-1,mid);
      const west=sample(x-1,y,mid),east=sample(x+1,y,mid);
      const sw=sample(x-1,y+1,mid),s=sample(x,y+1,mid),se=sample(x+1,y+1,mid);
      const dx=ne+2*east+se-nw-2*west-sw,dy=sw+2*s+se-nw-2*n-ne;
      if (mode==='relief') {
        const shade=128-(dx*lightX+dy*lightY)/8;
        pixels[target]=pixels[target+1]=pixels[target+2]=shade;
        continue;
      }
      const edge=Math.min(255,Math.sqrt(dx*dx+dy*dy)*amount/100);
      pixels[target]=pixels[target+1]=pixels[target+2]=flip?edge:255-edge;
    }
  }

  function pictureEffect(pixels,mode,amount,flip,width,height) {
    if (!pictureOptions[mode]) throw new Error('Choose an image effect.');
    if (mode==='mirrorX' || mode==='mirrorY') {
      const horizontal=mode==='mirrorX';
      const columns=horizontal ? Math.floor(width/2) : width;
      const rows=horizontal ? height : Math.floor(height/2);
      for(let y=0;y<rows;y++) for(let x=0;x<columns;x++) {
        const a=(y*width+x)*4;
        const b=(horizontal ? y*width+width-1-x : (height-1-y)*width+x)*4;
        for(let k=0;k<4;k++){
          const value=pixels[a+k];pixels[a+k]=pixels[b+k];pixels[b+k]=value;
        }
      }
      return;
    }
    if (mode==='sobel' || mode==='relief') return pictureContours(pixels,width,height,amount,flip,mode);
    if (mode==='median') return removePictureNoise(pixels,width,height);
    if (mode==='smooth' || mode==='sharp') return pictureDetail(pixels,mode,amount,width,height);
    if (mode==='pop') {
      const rgb=i=>(pixels[i]<<16)|(pixels[i+1]<<8)|pixels[i+2];
      const counts=new Map();
      const count=()=>{
        counts.clear();
        for(let i=0;i<pixels.length;i+=4) if(pixels[i+3]) {
          const color=rgb(i);
          counts.set(color,(counts.get(color)||0)+1);
          if (counts.size>256) return false;
        }
        return true;
      };
      if (!count()) {picturePalette(pixels,256);count();}
      if (counts.size<2) throw new Error('Pop art needs at least two visible colours.');
      const colors=Array.from(counts.keys()).sort((a,b)=>counts.get(b)-counts.get(a)||a-b);
      const next=new Map(colors.map((v,i)=>[v,colors[(i+1)%colors.length]]));
      for(let i=0;i<pixels.length;i+=4) if(pixels[i+3]) {
        const v=next.get(rgb(i));
        pixels[i]=v>>16;pixels[i+1]=(v>>8)&255;pixels[i+2]=v&255;
      }
      return;
    }
    if (mode==='poster') return picturePalette(pixels,amount);
    if (mode==='mosaic') {
      const tileHeight=$('effectHeight').valueAsNumber;
      if (!(amount>=1 && tileHeight>=1)) throw new Error('Enter positive tile dimensions.');
      for (let y=0;y<height;y+=tileHeight) for (let x=0;x<width;x+=amount) {
        const endX=Math.min(width,x+amount),endY=Math.min(height,y+tileHeight);
        let r=0,g=0,b=0,weight=0;
        for (let v=y;v<endY;v++) for (let u=x;u<endX;u++) {
          const at=4*(v*width+u),alpha=pixels[at+3];
          r+=pixels[at]*alpha;g+=pixels[at+1]*alpha;b+=pixels[at+2]*alpha;weight+=alpha;
        }
        if (!weight) continue;
        for (let v=y;v<endY;v++) for (let u=x;u<endX;u++) {
          const at=4*(v*width+u);
          pixels[at]=r/weight;pixels[at+1]=g/weight;pixels[at+2]=b/weight;
        }
      }
      return;
    }
    for (let i=0; i<pixels.length; i+=4) {
      if (mode==='sepia') {
        const r=pixels[i],g=pixels[i+1],b=pixels[i+2],fraction=amount/100;
        pixels[i]=r+fraction*(Math.min(255,0.393*r+0.769*g+0.189*b)-r);
        pixels[i+1]=g+fraction*(Math.min(255,0.349*r+0.686*g+0.168*b)-g);
        pixels[i+2]=b+fraction*(Math.min(255,0.272*r+0.534*g+0.131*b)-b);
        continue;
      }
      if (mode==='solar') {
        const luminance=(77*pixels[i]+151*pixels[i+1]+28*pixels[i+2])>>8;
        if ((luminance*100>amount*255)===flip) continue;
      }
      pixels[i]=255-pixels[i];
      pixels[i+1]=255-pixels[i+1];
      pixels[i+2]=255-pixels[i+2];
    }
  }

  $('pictureFilter').onclick=async()=>{
    await finishEdit();
    if (editing || readOnlyFile || document.body.inert) return;
    if (info.sheets[sheet].protected) return say('This sheet is protected.',true);
    const version=documentVersion,owner=sheet;
    const pictures=[...(display?.sheets[sheet]?.pictures || []),
      ...info.pictures.filter(([i])=>i===sheet).map(([,row,column,,,path,title])=>({path,title,current:true,placement:{row,column}}))];
    const dialog=$('filterPictureDialog'), choice=$('filterPictureChoice'), form=$('filterPictureForm');
    const effect=$('pictureEffect'), apply=$('filterImageApply'), error=$('filterImageError');
    let generation=0, bitmap=null, mime='',busy=false, selected=0;
    const valid=g=>dialog.open && owner===sheet && version===documentVersion && generation===g && !readOnlyFile;
    if (!pictures.length) return say('Insert a PNG or JPEG on this worksheet first.',true);
    choice.replaceChildren(...pictures.map((item,i)=>{
      const f=item.placement;
      const [r,c]=!f || f.row===undefined ? [] : item.current ? [f.row,f.column] : drawingAnchor(f);
      if (r===sel.r && c===sel.c) selected=i;
      const address=r===undefined || c===undefined?'Page':colName(c)+(r+1);
      return new Option(address+' · '+(item.title || item.name || item.path.split('/').pop()),String(i));
    }));
    choice.selectedIndex=selected;
    effect.selectedIndex=0;
    const toneInputs=['Light','Contrast','Red','Green','Blue','Gamma','Mode','Transparency'].map(id=>$('tone'+id));
    const readTone=()=>toneInputs.map(input=>Number(input.value));
    const showTone=values=>toneInputs.forEach((input,i)=>input.value=values[i]);
    const cropInputs=['Top','Right','Bottom','Left'].map(n=>$('crop'+n));
    const readCrop=()=>cropInputs.map(input=>Math.round(input.valueAsNumber*100));
    const showCrop=values=>cropInputs.forEach((input,i)=>input.value=values[i]/100);
    const draw=(canvas,mode)=>{
      const scale=canvas ? Math.min(1,240/bitmap.width,168/bitmap.height) : 1;
      const out=canvas || document.createElement('canvas');
      out.width=Math.max(1,Math.round(bitmap.width*scale));
      out.height=Math.max(1,Math.round(bitmap.height*scale));
      const ctx=out.getContext('2d');
      const crop=mode==='crop'?readCrop():pictureCrop(pictures[choice.selectedIndex]);
      const source=canvas ? cropBox(bitmap,crop) : [0,0,bitmap.width,bitmap.height];
      if (!source) {
        if (mode) throw new Error('Leave at least one pixel of width and height.');
        return out;
      }
      const filter=mode && mode!=='tone' && mode!=='crop';
      if (canvas && filter && (crop.some(Boolean) || (scale<1 && (pictureOptions[mode].tiles || pictureOptions[mode].full)))) {
        const full=draw(null,mode);
        ctx.drawImage(full,...source,0,0,out.width,out.height);
        full.width=full.height=1;
        renderTone(ctx,pictureTone(pictures[choice.selectedIndex]));
        return out;
      }
      ctx.drawImage(bitmap,...source,0,0,out.width,out.height);
      if (filter) {
        const image=ctx.getImageData(0,0,out.width,out.height);
        pictureEffect(image.data,mode,$('effectAmount').valueAsNumber,$('effectFlip').checked,out.width,out.height);
        ctx.putImageData(image,0,0);
      }
      if (canvas) renderTone(ctx,mode==='tone'?readTone():pictureTone(pictures[choice.selectedIndex]));
      return out;
    };
    const preview=()=>{
      apply.disabled=true;
      if (!bitmap || busy) return;
      try {
        if (!form.checkValidity()) throw new Error('Check the range and precision of each setting.');
        draw($('filterPreview'),effect.value);
        error.textContent='';
        apply.disabled=false;
      } catch(e) {error.textContent=e.message;}
    };
    const load=async()=>{
      const g=++generation;
      bitmap?.close(); bitmap=null;
      apply.disabled=true;
      for(const id of ['filterOriginal','filterPreview']) $(id).width=1;
      error.textContent='';
      const {path}=pictures[choice.selectedIndex];
      try {
        const reply=await send('wb_picture',enc.encode(path));
        if (!valid(g)) return;
        if (!reply.bytes) throw new Error('This image is unavailable. Choose an embedded PNG or JPEG.');
        const bytes=new Uint8Array(reply.bytes);
        mime=bytes[0]===137?'image/png':'image/jpeg';
        const decoded=await createImageBitmap(new Blob([bytes],{type:mime}));
        if (!valid(g)) {decoded.close();return;}
        if (decoded.width*decoded.height>8000000 || Math.max(decoded.width,decoded.height)>8192) {
          decoded.close();throw new Error('Use at most eight million pixels and 8,192 pixels per side.');
        }
        bitmap=decoded;
        showTone(pictureTone(pictures[choice.selectedIndex]));
        showCrop(pictureCrop(pictures[choice.selectedIndex]));
        draw($('filterOriginal'));
        preview();
      } catch(e) {if (valid(g)) error.textContent=e.message;}
    };
    choice.onchange=load;
    effect.onchange=()=>{
      const config=pictureOptions[effect.value],amount=$('effectAmount');
      $('pictureEffectHelp').textContent=config.help;
      $('toneFields').hidden=$('toneFields').disabled=effect.value!=='tone';
      $('cropFields').hidden=$('cropFields').disabled=effect.value!=='crop';
      $('filterImageNote').hidden=effect.value==='tone' || effect.value==='crop';
      $('pictureSettings').hidden=!config.label;
      $('effectHeightLabel').hidden=$('effectHeight').disabled=!config.tiles;
      $('effectHeight').value=8;
      $('effectFlipLabel').hidden=!config.flip;
      $('effectFlip').checked=false;
      $('effectAmountLabel').textContent=config.label || '';
      amount.min=config.min ?? 0;
      amount.max=config.max ?? 100;
      amount.value=config.initial ?? 50;
      amount.disabled=!config.label;
      amount.required=!!config.label;
      preview();
    };
    $('effectHeight').oninput=$('effectAmount').oninput=$('effectFlip').onchange=preview;
    $('toneFields').oninput=preview;
    $('cropFields').oninput=preview;
    $('cropReset').onclick=()=>{showCrop([0,0,0,0]);preview();};
    $('toneReset').onclick=()=>{showTone(defaultTone);preview();};
    effect.onchange();
    $('filterImageCancel').onclick=()=>dialog.close();
    dialog.onclose=()=>{
      if (dialog.open) return;
      generation++;
      bitmap?.close();bitmap=null;
      form.onsubmit=choice.onchange=effect.onchange=null;
      $('effectHeight').oninput=$('effectAmount').oninput=$('effectFlip').onchange=null;
      $('toneFields').oninput=$('toneReset').onclick=null;
      $('cropFields').oninput=$('cropReset').onclick=null;
      if (version===documentVersion && !editing &&
          [document.body,$('pictureFilter')].includes(document.activeElement)) scroller.focus();
    };
    form.onsubmit=async e=>{
      e.preventDefault();
      if (busy || apply.disabled || !bitmap || !valid(generation)) return;
      const g=generation,path=pictures[choice.selectedIndex].path;
      busy=choice.disabled=effect.disabled=apply.disabled=true;
      $('effectHeight').readOnly=$('effectAmount').readOnly=$('effectFlip').disabled=true;
      try {
        if (effect.value==='tone' || effect.value==='crop') {
          const cropping=effect.value==='crop';
          const values=cropping?readCrop():readTone();
          if (cropping && !cropBox(bitmap,values)) throw new Error('Leave at least one pixel of width and height.');
          $('toneFields').disabled=$('cropFields').disabled=true;
          const reply=cropping?await send('wb_picture_crop',enc.encode(path),owner,...values)
            :await send('wb_picture_tone',enc.encode(path+'\0'+values.join(',')),owner);
          if (reply.result<0) throw new Error(reply.text);
          if (version!==documentVersion || owner!==sheet) return;
          await refresh();
          if (!valid(g)) return;
          dialog.close();
          say(cropping?'Cropped picture.':'Adjusted picture colours.');
          return;
        }
        const output=draw(null,effect.value);
        const blob=await new Promise(resolve=>output.toBlob(resolve,mime,0.95));
        if (!blob || blob.type!==mime || blob.size>8*1024*1024) throw new Error('The edited image must fit within 8 MiB.');
        const bytes=await new Blob([enc.encode(path+'\0'),blob]).arrayBuffer();
        if (!valid(g)) return;
        const reply=await send('wb_replace_picture',new Uint8Array(bytes),owner);
        if (reply.result<0) throw new Error(reply.text);
        if (owner!==sheet || version!==documentVersion) return;
        await refresh();
        if (!valid(g)) return;
        dialog.close();
        say('Applied image effect.');
      } catch(e) {if(valid(g)) error.textContent=e.message;}
      finally {if (valid(g)) {
        $('toneFields').disabled=effect.value!=='tone';
        $('cropFields').disabled=effect.value!=='crop';
        busy=choice.disabled=effect.disabled=apply.disabled=false;
        $('effectHeight').readOnly=$('effectAmount').readOnly=$('effectFlip').disabled=false;
      }}
    };
    $('effectHeight').readOnly=$('effectAmount').readOnly=$('effectFlip').disabled=false;
    choice.disabled=effect.disabled=false;
    dialog.showModal();
    load();
  };

  $('picture').onclick = async () => {
    await finishEdit();
    $('pictureInput').click();
  };
  $('pictureInput').onchange = async event => {
    const file=event.target.files[0], owner=sheet, version=documentVersion;
    const {r,c}=sel;
    event.target.value='';
    if (!file) return;
    if (file.size>8*1024*1024 || !['image/png','image/jpeg'].includes(file.type)) return say('Choose a PNG or JPEG up to 8 MiB.',true);
    const dialog=$('pictureDialog'), width=$('pictureWidth');
    const bitmap=await createImageBitmap(file).catch(()=>null);
    if (!bitmap) return say('This image could not be decoded.',true);
    const ratio=bitmap.height/bitmap.width;
    if (owner!==sheet || version!==documentVersion) {bitmap.close();return;}
    width.value=Math.max(1,Math.min(120,bitmap.width/mmToPixel)).toFixed(2);
    $('pictureAnchor').textContent=colName(c)+(r+1);
    $('pictureTitle').value=$('pictureDesc').value='';
    const scale=Math.min(1,380/bitmap.width,220/bitmap.height);
    const preview=$('picturePreview');
    preview.width=Math.max(1,Math.round(bitmap.width*scale));
    preview.height=Math.max(1,Math.round(bitmap.height*scale));
    preview.getContext('2d').drawImage(bitmap,0,0,preview.width,preview.height);
    bitmap.close();
    $('pictureProblem').textContent='';
    $('pictureCancel').onclick=()=>dialog.close();
    dialog.onclose=()=>{ $('pictureForm').onsubmit=null; if (!editing && document.activeElement!==nameBox) scroller.focus(); };
    $('pictureForm').onsubmit=async e=>{
      e.preventDefault();
      const bytes=new Uint8Array(await file.arrayBuffer());
      if (!dialog.open || version!==documentVersion || owner!==sheet) return;
      const w=Math.round(width.valueAsNumber*100);
      const title=$('pictureTitle').value.trim(), description=$('pictureDesc').value.trim();
      if (title.includes('\0') || description.includes('\0')) {
        $('pictureProblem').textContent='Remove the null character in the image description.';
        return;
      }
      const header=enc.encode(title+'\0'+description+'\0');
      const payload=new Uint8Array(header.length+bytes.length);
      payload.set(header);
      payload.set(bytes,header.length);
      const result=await send('wb_insert_described_picture',payload,sheet,r,c,w,Math.round(w*ratio));
      if (result.result<0) { $('pictureProblem').textContent=result.text; return; }
      dialog.close();
      await refresh();
      say('Inserted image at '+colName(c)+(r+1)+'.');
    };
    dialog.showModal();
  };

  function paintSheetChart(object, rows, columns) {
    const frame = object.placement;
    const [anchorRow,anchorColumn] = drawingAnchor(frame);
    if (anchorRow === undefined || anchorColumn === undefined) return;
    const x = columns.edge + columnEdges[anchorColumn] - columnEdges[columns.begin] + frame.x;
    const y = rows.edge + rowOffset(anchorRow) - rowOffset(rows.begin) + frame.y;
    const { width, height } = frame;
    if (!(width > 36 && height > 56) || !Number.isFinite(width + height)
      || x >= columns.limit || y >= rows.limit || x + width <= columns.edge || y + height <= rows.edge) return;
    let current = sheetChartImages.get(object.path);
    if (!current) {
      current = {};
      sheetChartImages.set(object.path, current);
      loadSheetChart(object, sheet, current);
    }
    if (!current.image) return;
    ctx.fillStyle = '#fff';
    ctx.fillRect(x, y, width, height);
    ctx.strokeStyle = '#aab4c2';
    ctx.lineWidth = 1;
    ctx.strokeRect(x + 0.5, y + 0.5, width - 1, height - 1);
    if (frame.row===undefined && !info.sheets[sheet].protected) {
      ctx.fillStyle='#658372';
      ctx.fillRect(x+width-9,y+height-9,7,7);
    }
    ctx.drawImage(current.image, x + 4, y + 30, width - 8, height - 53);
    ctx.fillStyle = '#263140';
    ctx.font = '600 15px system-ui';
    ctx.textAlign = 'center';
    ctx.textBaseline = 'middle';
    ctx.fillText(current.title, x + width / 2, y + 16, width - 16);
    ctx.font = '11px system-ui';
    ctx.fillText(current.legend, x + width / 2, y + height - 12, width - 16);
  }

  async function loadSheetChart(object, owner, current) {
    try {
      const chart = await linkedChart(object);
      if ((!chart.kindEditable && !chart.area && !chart.pie && !chart.scatter && !chart.radar && !chart.stock) || !chart.series.length
        || sheetChartImages.get(object.path) !== current) return;
      const { categories, series } = await chartVectors(chart, owner);
      if (sheetChartImages.get(object.path) !== current) return;
      const plot = chartPlotState(chart, series);
      if (!plot.values.length) return;
      current.image = chartImage(chart, object, series, plot, categories);
      current.title = chart.title || object.name || 'Chart';
      current.legend = chart.legend ? series.map(item => item.label).join(' · ') : '';
      requestDraw();
    } catch {
      // Non-chart objects and unsupported charts are still kept in the ODS.
    }
  }

  const chartSeriesColours = ['#185abc', '#0b7958', '#ab4c18', '#7447a6'];

  function chartAreaLayers(series, count, area, pointValue) {
    const totals = new Float64Array(count);
    return series.map(({ values }) => Array.from({ length: count }, (_, index) => {
      const value = pointValue(values[index]) ?? (area.useZero ? 0 : null);
      if (value === null) return null;
      const base = area.stacked ? totals[index] : 0;
      const top = base + value;
      if (!Number.isFinite(top)) return null;
      totals[index] = top;
      return { base, top };
    }));
  }

  function chartPlotState(chart, series) {
    const scale = chart.valueScale;
    const logarithmic = !!scale?.logarithmic;
    const pointValue = point => {
      const number = point?.raw ? Number(point.raw) : NaN;
      return Number.isFinite(number) && (!logarithmic || number > 0) ? number : null;
    };
    const count = Math.max(...series.map(s => s.values.length));
    const areaLayers = chart.area && chartAreaLayers(series, count, chart.area, pointValue);
    const values = areaLayers
      ? areaLayers.flatMap(layer => layer.flatMap(point => point ? [point.top, point.base] : []))
      : series.flatMap(s => s.values.filter(v => v?.raw).map(v => Number(v.raw)));
    const limits = chart.error ? values.flatMap(value => [value - chart.error, value + chart.error]) : values;
    const { min, max } = chartValueDomain(limits, chart);
    const position = logarithmic ? Math.log10 : value => value;
    const first = position(min), span = position(max) - first || 1;
    const unit = value => {
      const fraction = (position(value) - first) / span;
      return scale?.reversed ? 1 - fraction : fraction;
    };
    const zero = logarithmic ? min : clamp(0, min, max);
    const x = value => Math.round(clamp(unit(value), 0, 1) * 480);
    const ticks = chartScaleTicks(min, max, scale?.interval, logarithmic);
    if (!ticks.length && !logarithmic && min < max) {
      const raw = (max - min) / 5, magnitude = 10 ** Math.floor(Math.log10(raw));
      const step = [1, 2, 2.5, 5, 10].map(n => n * magnitude).find(n => n >= raw);
      if (step > 0 && Number.isFinite(step)) {
        const start = Math.ceil(min / step);
        for (let i = 0; i < 10 && (start + i) * step <= max; i++) ticks.push((start + i) * step);
      }
    }
    const tickText = value => value.toLocaleString(undefined, { maximumSignificantDigits: 6 });
    const columns = chart.kind === 'column';
    return { values, unit, pointValue, zero, x, ticks, tickText, count, columns, areaLayers };
  }

  function paintAreaLayer(context, layer, x, y) {
    const points = [];
    const fill = () => {
      if (points.length < 2) { points.length = 0; return; }
      context.beginPath();
      context.moveTo(x(points[0].index), y(points[0].top));
      for (const { index, top } of points.slice(1)) context.lineTo(x(index), y(top));
      for (let i = points.length - 1; i >= 0; i--) {
        const { index, base } = points[i];
        context.lineTo(x(index), y(base));
      }
      context.closePath();
      context.fill();
      points.length = 0;
    };
    layer.forEach((point, index) => {
      if (point) points.push({ ...point, index });
      else fill();
    });
    fill();
  }

  // Category charts use one-based position as x. Keep the position of
  // missing points and filter only values outside the chosen model's domain.
  function fitSeries(kind, values, pointValue) {
    if (!['linear','logarithmic','exponential','power'].includes(kind)) return null;
    const logX = kind === 'logarithmic' || kind === 'power';
    const logY = kind === 'exponential' || kind === 'power';
    let n = 0, mx = 0, my = 0, xx = 0, yy = 0, xy = 0;
    values.forEach((item,i) => {
      const value = pointValue(item);
      if (value === null || !Number.isFinite(value) || (logY && value <= 0)) return;
      const x = logX ? Math.log(i + 1) : i + 1, y = logY ? Math.log(value) : value;
      n++;
      const dx = x - mx, dy = y - my;
      mx += dx/n;
      my += dy/n;
      xx += dx*(x - mx);
      xy += dx*(y - my);
      yy += dy*(y - my);
    });
    if (n < 2 || xx <= 0) return null;
    const slope = xy/xx, intercept = my - slope*mx;
    if (![slope,intercept].every(Number.isFinite)) return null;
    const predict = x => {
      const y = intercept + slope*(logX ? Math.log(x) : x);
      return logY ? Math.exp(y) : y;
    };
    const measure = v => Number(v.toPrecision(6)).toString();
    const offset = (intercept < 0 ? ' − ' : ' + ') + measure(Math.abs(intercept));
    const equation = kind === 'power' ? measure(Math.exp(intercept)) + ' × x^' + measure(slope)
      : kind === 'exponential' ? measure(Math.exp(intercept)) + ' × exp(' + measure(slope) + 'x)'
      : measure(slope) + (logX ? ' × ln(x)' : 'x') + offset;
    const quality = yy > 0 ? ' · R² ' + measure(clamp(xy*xy/(xx*yy),0,1)) : '';
    return { predict, summary: kind + ' · y = ' + equation + quality + ' · n = ' + n };
  }

  function pointCaption(chart,series,i,categories,value) {
    const item=chart.series[series];
    const mask=item?.pointLabels?.[i] ?? item?.seriesLabel ?? (chart.labels ? 1 : 0);
    return [mask&2 ? chartCategory(categories,i) : '',mask&1 ? value : ''].filter(Boolean).join(' ');
  }

  function horizontalCaption(ctx,caption,start,end,centre,limit) {
    if (!caption) return;
    ctx.save();
    ctx.font='11px system-ui';
    const available=Math.max(20,Math.min(limit-8,ctx.measureText(caption).width+6));
    const right=end>=start;
    let x=right?end+2:end-available-2;
    x=Math.max(1,Math.min(limit-available-1,x));
    ctx.fillStyle='rgba(255,255,255,.94)';
    ctx.fillRect(x,centre-7,available,14);
    ctx.textAlign='center';
    ctx.textBaseline='middle';
    ctx.fillStyle='#253943';
    ctx.fillText(caption,x+available/2,centre,available-4);
    ctx.restore();
  }

  function paintPointBar(ctx,series,index,x,y,w,h) {
    ctx.fillRect(x,y,w,h);
    const border=series?.borders?.[index];
    if (!border?.width || w<=0 || h<=0) return;
    const pen=Math.min(w,h,border.width);
    ctx.save();
    ctx.strokeStyle=border.ink;
    ctx.lineWidth=pen;
    ctx.strokeRect(x+pen/2,y+pen/2,Math.max(0,w-pen),Math.max(0,h-pen));
    ctx.restore();
  }

  function chartGraphic(chart, object, series, plot, categories = []) {
    const { unit, pointValue, zero, ticks, tickText, count, columns, areaLayers } = plot;
    const canvas = document.createElement('canvas');
    canvas.className = 'line-chart';
    canvas.setAttribute('role', 'img');
    const kind = columns ? 'Column chart' : areaLayers ? 'Area chart' : 'Line chart';
    canvas.setAttribute('aria-label', [chart.title || object.name || kind,
      ...chart.axisTitles].filter(Boolean).join(', '));
    canvas.width = 640;
    canvas.height = categories.length ? 278 : 260;
    const context = canvas.getContext('2d');
    const left = ticks.length ? 76 : 40, right = 620;
    const width = right - left;
    const y = value => 236 - (areaLayers ? clamp(unit(value === 0 ? zero : value), 0, 1) : unit(value)) * 212;
    const pointLabels=chart.series.some(s=>s.pointLabels?.some(Boolean) || s.seriesLabel);
    const padding = chart.labels || pointLabels || chart.error ? 12 : 0;
    const pointX = i => count === 1 ? left + width / 2 : left + padding + i * (width - 2 * padding) / (count - 1);
    context.font = '11px system-ui';
    context.textAlign = 'right';
    context.textBaseline = 'middle';
    for (const tick of ticks) {
      context.strokeStyle = '#e1e7ed';
      context.beginPath();
      context.moveTo(left, y(tick));
      context.lineTo(right, y(tick));
      if (chart.grid) context.stroke();
      context.fillStyle = '#44536a';
      context.fillText(tickText(tick), left - 5, y(tick), left - 24);
    }
    context.strokeStyle = '#aab4c2';
    context.beginPath();
    context.moveTo(left, 20);
    const axis = columns || areaLayers ? y(zero) : 236;
    context.lineTo(left, 236);
    context.moveTo(left, axis);
    context.lineTo(right, axis);
    context.stroke();
    context.save();
    context.beginPath();
    context.rect(left, 24, width + 1, 213);
    context.clip();
    series.forEach(({ values }, index) => {
      const colour = chartSeriesColours[index % chartSeriesColours.length];
      if (areaLayers) {
        context.fillStyle = colour;
        paintAreaLayer(context, areaLayers[index], pointX, y);
        return;
      }
      if (columns) {
        const slot = width / count, barWidth = slot * 0.78 / series.length;
        context.fillStyle = colour;
        values.forEach((point, i) => {
          const value = pointValue(point);
          if (value === null) return;
          const ordinate = y(value);
          context.fillStyle = chart.series[index]?.fills?.[i] || colour;
          const barStart = left + slot * (i + 0.11) + index * barWidth;
          paintPointBar(context,chart.series[index],i,barStart, Math.min(axis, ordinate), Math.max(1, barWidth - 1), Math.abs(axis - ordinate));
        });
        return;
      }
      context.strokeStyle = colour;
      context.lineWidth = 2;
      context.beginPath();
      let connected = false;
      values.forEach((point, i) => {
        const value = pointValue(point);
        if (value === null) {
          connected = false;
          return;
        }
        const px = pointX(i), py = y(value);
        if (connected) context.lineTo(px, py);
        else context.moveTo(px, py);
        connected = true;
      });
      context.stroke();
    });
    context.restore();
    // Series decorations follow the same point coordinates in the preview,
    // the sheet and the reopened object. Missing values do not enter the fit.
    if (chart.labels || pointLabels || chart.trends?.some(Boolean) || chart.error) series.forEach(({ values }, index) => {
      const slot = width / count, barWidth = slot * 0.78 / series.length;
      const px = i => columns ? left + slot * (i + 0.11) + (index + 0.5) * barWidth : pointX(i);
      const points = values.map((v, i) => ({ i, value: pointValue(v) })).filter(p => p.value !== null);
      const colour = chartSeriesColours[index % chartSeriesColours.length];
      context.save();
      context.font = '10px system-ui';
      context.textAlign = 'center';
      context.fillStyle = '#253943';
      context.strokeStyle = '#334752';
      context.lineWidth = 1;
      for (const { i, value } of points) {
        const x = px(i);
        if (y(value) < 23 || y(value) > 237) continue;
        if (chart.error) {
          const top = y(value + chart.error), bottom = y(value - chart.error);
          context.beginPath();
          context.moveTo(x, top); context.lineTo(x, bottom);
          context.moveTo(x - 3, top); context.lineTo(x + 3, top);
          context.moveTo(x - 3, bottom); context.lineTo(x + 3, bottom);
          context.stroke();
        }
        const label=pointCaption(chart,index,i,categories,tickText(value));
        if (label) context.fillText(label, x, y(value + chart.error) - 7, Math.max(12, slot - 2));
      }
      const fit = fitSeries(chart.trends?.[index], values, pointValue);
      if (fit) {
        context.beginPath();
        context.rect(left, 23, width, 214);
        context.clip();
        context.setLineDash([5, 3]);
        context.strokeStyle = colour;
        context.lineWidth = 2;
        context.beginPath();
        const samples = Math.min(512, Math.max(64, count * 2));
        let drawing = false;
        for (let i = 0; i <= samples; i++) {
          const position = (count - 1)*i/samples;
          const ordinate = y(fit.predict(position + 1));
          if (!Number.isFinite(ordinate)) { drawing = false; continue; }
          if (drawing) context.lineTo(px(position), ordinate);
          else context.moveTo(px(position), ordinate);
          drawing = true;
        }
        context.stroke();
      }
      context.restore();
    });
    context.fillStyle = '#263140';
    context.font = '13px system-ui';
    context.textAlign = 'center';
    context.textBaseline = 'middle';
    if (categories.length) {
      const stride = Math.max(1, Math.ceil(count / 12));
      const slot = width / count;
      context.font = '11px system-ui';
      for (let i = 0; i < count; i += stride) {
        const centre = columns ? left + (i + 0.5) * slot : pointX(i);
        context.fillText(chartCategory(categories, i), centre, 248,
          Math.max(12, Math.min(width / 3, slot * stride - 6)));
      }
      context.font = '13px system-ui';
    }
    if (chart.axisTitles[0]) context.fillText(chart.axisTitles[0], 330, categories.length ? 268 : 249, 580);
    if (chart.axisTitles[1]) {
      context.save();
      context.translate(17, 130);
      context.rotate(-Math.PI / 2);
      context.fillText(chart.axisTitles[1], 0, 0, 212);
      context.restore();
    }
    return canvas;
  }

  function horizontalChartGraphic(chart, object, series, plot, categories) {
    const canvas = document.createElement('canvas');
    canvas.width = 640;
    canvas.height = 278;
    canvas.setAttribute('role', 'img');
    canvas.setAttribute('aria-label', [chart.title || object.name || 'Horizontal bar chart',
      ...chart.axisTitles].filter(Boolean).join(', '));
    const context = canvas.getContext('2d');
    const { unit, pointValue, ticks, tickText, zero, count } = plot;
    const left = 120, right = 620, top = 18, bottom = 230;
    const x = number => left + clamp(unit(number), 0, 1) * (right - left);
    const base = x(zero), slot = (bottom - top) / count;
    const thickness = slot * 0.76 / series.length;
    const labelStride = Math.max(1, Math.ceil(count / 12));
    context.font = '11px system-ui';
    context.textBaseline = 'middle';
    context.textAlign = 'center';
    for (const tick of ticks) {
      context.fillStyle = '#e1e7ed';
      if (chart.grid) context.fillRect(x(tick), top, 1, bottom - top);
      context.fillStyle = '#44536a';
      context.fillText(tickText(tick), x(tick), 243, 62);
    }
    context.fillStyle = '#aab4c2';
    context.fillRect(left, bottom, right - left, 1);
    context.fillRect(base, top, 1, bottom - top);
    for (let index = 0; index < count; index++) {
      // OpenOffice places the first category at the bottom of a horizontal chart.
      const y = bottom - (index + 1) * slot;
      if (index % labelStride === 0) {
        context.fillStyle = '#263140';
        context.textAlign = 'right';
        context.fillText(chartCategory(categories, index), left - 7, y + slot / 2, left - 26);
      }
      series.forEach(({ values }, seriesIndex) => {
        const value = pointValue(values[index]);
        if (value === null) return;
        const endpoint = x(value);
        context.fillStyle = chart.series[seriesIndex]?.fills?.[index] || chartSeriesColours[seriesIndex % chartSeriesColours.length];
        paintPointBar(context,chart.series[seriesIndex],index,Math.min(base, endpoint), y + slot * 0.12 + seriesIndex * thickness,
          Math.abs(endpoint - base), Math.max(0.5, thickness - 1));
        horizontalCaption(context,pointCaption(chart,seriesIndex,index,categories,tickText(value)),
          base,endpoint,y+slot*0.12+(seriesIndex+0.5)*thickness,right);
      });
    }
    context.fillStyle = '#263140';
    context.font = '13px system-ui';
    context.textAlign = 'center';
    if (chart.axisTitles[1]) context.fillText(chart.axisTitles[1], (left + right) / 2, 263, right - left);
    if (chart.axisTitles[0]) {
      context.translate(13, (top + bottom) / 2);
      context.rotate(-Math.PI / 2);
      context.fillText(chart.axisTitles[0], 0, 0, bottom - top);
    }
    return canvas;
  }

  function chartCategory(categories, index) {
    return index < categories.length ? categories[index]?.text ?? '' : String(index + 1);
  }

  function chartDataTable(chart, series, categories, count) {
    const table = document.createElement('table');
    const header = table.insertRow();
    for (const column of [chart.axisTitles[0] || (chart.scatter ? 'X' : 'Category'), ...series.map(item => item.label)]) {
      const th = document.createElement('th');
      th.textContent = column;
      header.append(th);
    }
    for (let index = 0; index < count; index++) {
      const row = table.insertRow();
      row.insertCell().textContent = chart.scatter ? series[0].domain[index]?.text || ''
        : chartCategory(categories, index);
      for (const item of series) row.insertCell().textContent = item.values[index]?.text || '';
    }
    return table;
  }

  function pieChartGraphic(chart, object, series, categories) {
    const canvas = document.createElement('canvas');
    canvas.className = 'line-chart';
    canvas.width = 640;
    canvas.height = 278;
    canvas.setAttribute('role', 'img');
    canvas.setAttribute('aria-label', chart.title || object.name || 'Pie chart');
    const context = canvas.getContext('2d');
    const centreX = 184, centreY = 139, radius = 113;
    const magnitudes = series.values.map(cell => {
      const value = Number(cell?.raw);
      return Number.isFinite(value) ? Math.abs(value) : 0;
    });
    const largest = Math.max(0, ...magnitudes);
    const weights = magnitudes.map(value => largest ? value / largest : 0);
    const total = weights.reduce((sum, value) => sum + value, 0);
    const colours = [...chartSeriesColours, '#a5691d', '#00758e', '#a13566', '#596a36'];
    let angle = -Math.PI / 2;
    for (const [index, weight] of weights.entries()) {
      if (!weight) continue;
      const end = angle - 2 * Math.PI * weight / total;
      context.beginPath();
      context.moveTo(centreX, centreY);
      context.arc(centreX, centreY, radius, angle, end, true);
      context.closePath();
      context.fillStyle = colours[index % colours.length];
      context.fill();
      angle = end;
    }
    context.font = '13px system-ui';
    context.textBaseline = 'middle';
    for (let index = 0; index < Math.min(weights.length, 12); index++) {
      const y = 21 + index * 21;
      context.fillStyle = colours[index % colours.length];
      context.fillRect(335, y - 5, 12, 10);
      context.fillStyle = '#263140';
      context.fillText(chartCategory(categories, index), 355, y, 260);
    }
    return canvas;
  }

  function scatterChartAxis(values, scale) {
    const { min, max } = chartValueDomain(values, { kind: 'line', valueScale: scale });
    const logarithmic = !!scale?.logarithmic;
    const transform = logarithmic ? Math.log10 : value => value;
    const first = transform(min), span = transform(max) - first;
    const unit = value => {
      const position = span ? (transform(value) - first) / span : 0.5;
      return scale?.reversed ? 1 - position : position;
    };
    const ticks = chartScaleTicks(min, max, scale?.interval, logarithmic);
    if (!ticks.length && !logarithmic) {
      for (let i = 0; i <= (min === max ? 0 : 4); i++) ticks.push(min + i * (max - min) / 4);
    }
    return { unit, ticks };
  }

  function paintChartPoint(context, x, y, style) {
    const halfWidth = clamp(style.width || 8, 2, 30) / 2;
    const halfHeight = clamp(style.height || 8, 2, 30) / 2;
    context.beginPath();
    if (style.symbol === 'diamond') {
      context.moveTo(x, y - halfHeight);
      context.lineTo(x + halfWidth, y);
      context.lineTo(x, y + halfHeight);
      context.lineTo(x - halfWidth, y);
      context.closePath();
    } else if (style.symbol === 'square') {
      context.rect(x - halfWidth, y - halfHeight, 2 * halfWidth, 2 * halfHeight);
    } else context.ellipse(x, y, halfWidth, halfHeight, 0, 0, 2 * Math.PI);
    context.fill();
  }

  function scatterChartGraphic(chart, object, series) {
    const canvas = document.createElement('canvas');
    canvas.className = 'line-chart';
    canvas.width = 640;
    canvas.height = 278;
    canvas.setAttribute('role', 'img');
    canvas.setAttribute('aria-label', [chart.title || object.name || 'XY scatter chart',
      ...chart.axisTitles].filter(Boolean).join(', '));
    const context = canvas.getContext('2d');
    const points = series.values.map((value, index) => {
      const domain = series.domain[index];
      if (!domain?.raw || !value?.raw) return null;
      const x = Number(domain.raw), y = Number(value.raw);
      if (!Number.isFinite(x) || !Number.isFinite(y) || (chart.domainScale?.logarithmic && x <= 0)
        || (chart.valueScale?.logarithmic && y <= 0)) return null;
      return { x, y };
    });
    const valid = points.filter(Boolean);
    if (!valid.length) return canvas;
    const horizontal = scatterChartAxis(valid.map(point => point.x), chart.domainScale);
    const vertical = scatterChartAxis(valid.map(point => point.y), chart.valueScale);
    const left = 80, right = 620, top = 20, bottom = 223;
    const x = number => left + horizontal.unit(number) * (right - left);
    const y = number => bottom - vertical.unit(number) * (bottom - top);
    const label = number => number.toLocaleString(undefined, { maximumSignificantDigits: 6 });
    context.font = '11px system-ui';
    context.textBaseline = 'middle';
    context.textAlign = 'center';
    for (const tick of horizontal.ticks) {
      context.fillStyle = '#e1e7ed';
      context.fillRect(x(tick), top, 1, bottom - top);
      context.fillStyle = '#44536a';
      context.fillText(label(tick), x(tick), bottom + 14, 72);
    }
    context.textAlign = 'right';
    for (const tick of vertical.ticks) {
      context.fillStyle = '#e1e7ed';
      context.fillRect(left, y(tick), right - left, 1);
      context.fillStyle = '#44536a';
      context.fillText(label(tick), left - 7, y(tick), left - 25);
    }
    context.fillStyle = '#aab4c2';
    context.fillRect(left, bottom, right - left, 1);
    context.fillRect(left, top, 1, bottom - top);
    if (chart.scatter.connected) {
      context.save();
      context.beginPath();
      context.rect(left, top, right - left, bottom - top);
      context.clip();
      context.strokeStyle = chart.scatter.line || chartSeriesColours[0];
      context.lineWidth = clamp(chart.scatter.lineWidth || 2, 0.5, 12);
      context.beginPath();
      let connected = false;
      for (const point of points) {
        if (!point) {
          if (!chart.scatter.skipMissing) connected = false;
          continue;
        }
        if (connected) context.lineTo(x(point.x), y(point.y));
        else context.moveTo(x(point.x), y(point.y));
        connected = true;
      }
      context.stroke();
      context.restore();
    }
    context.fillStyle = chart.scatter.ink || chartSeriesColours[0];
    for (const point of chart.scatter.marks ? valid : []) {
      const px = x(point.x), py = y(point.y);
      if (px < left || px > right || py < top || py > bottom) continue;
      paintChartPoint(context, px, py, chart.scatter);
    }
    context.fillStyle = '#263140';
    context.font = '13px system-ui';
    context.textAlign = 'center';
    context.fillText(chart.axisTitles[0] || 'X', (left + right) / 2, 263, right - left);
    context.translate(14, (top + bottom) / 2);
    context.rotate(-Math.PI / 2);
    context.fillText(chart.axisTitles[1] || 'Y', 0, 0, bottom - top);
    return canvas;
  }

  function radarChartGraphic(chart, object, series, plot, categories) {
    const canvas = document.createElement('canvas');
    canvas.className = 'line-chart';
    canvas.width = 640;
    canvas.height = 278;
    canvas.setAttribute('role', 'img');
    canvas.setAttribute('aria-label', chart.title || object.name || 'Radar chart');
    const context = canvas.getContext('2d');
    const count = plot.count;
    const centreX = 320, centreY = 139, radius = 100;
    const angles = Array.from({ length: count }, (_, index) => -Math.PI / 2 - 2 * Math.PI * index / count);
    const position = (angle, length) => [centreX + Math.cos(angle) * length, centreY + Math.sin(angle) * length];
    const outline = length => {
      context.beginPath();
      angles.forEach((angle, index) => {
        if (!index) context.moveTo(...position(angle, length));
        else context.lineTo(...position(angle, length));
      });
      context.closePath();
      context.stroke();
    };
    context.strokeStyle = '#e1e7ed';
    for (const proportion of [0.25, 0.5, 0.75, 1]) outline(radius * proportion);
    context.font = '11px system-ui';
    context.textBaseline = 'middle';
    context.fillStyle = '#263140';
    const step = Math.max(1, Math.ceil(count / 12));
    angles.forEach((angle, index) => {
      context.beginPath();
      context.moveTo(centreX, centreY);
      context.lineTo(...position(angle, radius));
      context.stroke();
      if (index % step !== 0) return;
      const [x, y] = position(angle, radius + 14);
      context.textAlign = x < centreX - 10 ? 'right' : x > centreX + 10 ? 'left' : 'center';
      context.fillText(chartCategory(categories, index), x, y, 154);
    });
    series.forEach((item, seriesIndex) => {
      const style = chart.radar[seriesIndex];
      const colour = chartSeriesColours[seriesIndex % chartSeriesColours.length];
      const points = item.values.map((cell, index) => {
        const value = plot.pointValue(cell);
        return value === null ? null : position(angles[index], clamp(plot.unit(value), 0, 1) * radius);
      });
      if (style.connected) {
        context.strokeStyle = style.line || colour;
        context.lineWidth = clamp(style.lineWidth || 2, 0.5, 12);
        context.beginPath();
        for (const [index, point] of points.entries()) {
          if (!point) continue;
          const next = points[(index + 1) % count];
          if (!next) continue;
          context.moveTo(...point);
          context.lineTo(...next);
        }
        context.stroke();
      }
      if (style.marks) {
        context.fillStyle = style.ink || colour;
        for (const point of points) {
          if (point) paintChartPoint(context, point[0], point[1], style);
        }
      }
    });
    return canvas;
  }

  function stockChartGraphic(chart, object, series, plot, categories) {
    const canvas = document.createElement('canvas');
    canvas.className = 'line-chart';
    canvas.width = 640;
    canvas.height = 278;
    canvas.setAttribute('role', 'img');
    canvas.setAttribute('aria-label', [chart.title || object.name || 'Stock chart',
      ...chart.axisTitles].filter(Boolean).join(', '));
    const context = canvas.getContext('2d');
    const left = 78, right = 620, top = 22, bottom = 226;
    const slot = (right - left) / plot.count, bodyWidth = Math.max(1, Math.min(28, slot * 0.58));
    const axis = scatterChartAxis(plot.values, chart.valueScale);
    const y = value => bottom - clamp(axis.unit(value), 0, 1) * (bottom - top);
    const rangeColour = chart.stock.range.line || '#405269';
    context.font = '11px system-ui';
    context.textBaseline = 'middle';
    context.textAlign = 'right';
    for (const tick of axis.ticks) {
      context.fillStyle = '#e1e7ed';
      context.fillRect(left, y(tick), right - left, 1);
      context.fillStyle = '#44536a';
      context.fillText(plot.tickText(tick), left - 6, y(tick), left - 22);
    }
    context.fillStyle = '#aab4c2';
    context.fillRect(left, bottom, right - left, 1);
    context.fillRect(left, top, 1, bottom - top);
    context.textAlign = 'center';
    const labelStride = Math.max(1, Math.ceil(plot.count / 12));
    for (let index = 0; index < plot.count; index++) {
      const x = left + (index + 0.5) * slot;
      if (index % labelStride === 0) {
        context.fillStyle = '#263140';
        context.fillText(chartCategory(categories, index), x, bottom + 15, Math.min(slot * labelStride - 4, 130));
      }
      const values = series.map(item => plot.pointValue(item.values[index]));
      if (values.some(value => value === null)) continue;
      const [open, low, high, close] = values;
      context.lineWidth = 1;
      context.strokeStyle = rangeColour;
      context.beginPath();
      context.moveTo(x, y(low));
      context.lineTo(x, y(high));
      context.stroke();
      const gained = close >= open;
      const marker = gained ? chart.stock.gain : chart.stock.loss;
      const bodyY = Math.min(y(open), y(close)), bodyHeight = Math.max(1, Math.abs(y(open) - y(close)));
      context.fillStyle = marker.fill || (gained ? '#fff' : '#000');
      context.fillRect(x - bodyWidth / 2, bodyY, bodyWidth, bodyHeight);
      context.strokeStyle = marker.line || rangeColour;
      context.strokeRect(x - bodyWidth / 2, bodyY, bodyWidth, bodyHeight);
    }
    context.fillStyle = '#263140';
    context.font = '13px system-ui';
    if (chart.axisTitles[0]) context.fillText(chart.axisTitles[0], (left + right) / 2, 265, right - left);
    if (chart.axisTitles[1]) {
      context.translate(14, (top + bottom) / 2);
      context.rotate(-Math.PI / 2);
      context.fillText(chart.axisTitles[1], 0, 0, bottom - top);
    }
    return canvas;
  }

  async function openSheetChart(index=0) {
    await finishEdit();
    const dialog = $('chartDialog'), choice = $('chartChoice'), bars = $('chartBars');
    const status = $('chartStatus'), objects = chartObjects(sheet);
    const frameInputs = ['frameX','frameY','frameWidth','frameHeight'].map($);
    $('chartPosition').open = false;
    const chartSheet = sheet;
    const editTools = $('chartEditTools');
    const titleTools = $('chartTitleTools'), titleInput = $('chartTitleText');
    const kindTools = $('chartKindTools'), kindInput = $('chartKind');
    const axesTools = $('chartAxesTools'), categoryTitle = $('chartCategoryTitle'), valueTitle = $('chartValueTitle');
    const dataTools = $('chartDataTools'), dataInput = $('chartDataRange');
    const pointTools = $('pointTools'), points = $('pointIndex'), fill = $('pointColour');
    const pointInk=$('pointInk'), pointWidth=$('pointWidth');
    pointInk.oninput=()=>{if (!pointWidth.valueAsNumber) pointWidth.value='0.5';};
    const seriesTools = $('chartSeriesTools'), seriesChoice = $('chartSeries');
    const seriesName = $('chartSeriesName'), seriesValues = $('chartSeriesValues');
    const applySeries = $('applyChartSeries'), removeSeries = $('removeChartSeries');
    const scaleTools = $('chartScaleTools');
    const scaleInputs = [$('chartScaleMin'), $('chartScaleMax'), $('chartScaleInterval')];
    const reverseAxis = $('chartScaleReverse');
    const logarithmicAxis = $('chartScaleLogarithmic');
    choice.replaceChildren();
    objects.forEach((item, i) => choice.append(new Option(item.name || item.path, String(i))));
    choice.value = String(index);
    let request = 0, seriesObject, preferredSeries;
    choice.onchange = async () => {
      const current = ++request;
      bars.replaceChildren();
      editTools.hidden = true;
      pointTools.hidden = true;
      $('chartPosition').hidden = true;
      titleInput.value = '';
      status.textContent = 'Reading data\u2026';
      try {
        const object = objects[Number(choice.value)];
        const chart = await linkedChart(object);
        const { categories, series } = await chartVectors(chart, chartSheet);
        if (current !== request) return;
        $('chartTitle').textContent = chart.title || object.name || 'Chart data';
        const protectedSheet = info.sheets[chartSheet].protected;
        const placement = placedObject(object,chartSheet).placement;
        $('chartPosition').hidden = protectedSheet || !placement || placement.row!==undefined;
        if (!$('chartPosition').hidden) {
          [placement.x,placement.y,placement.width,placement.height].forEach((n,i) => {
            frameInputs[i].value = (n/mmToPixel).toFixed(2);
          });
        }
        titleTools.hidden = !chart.titleEditable || protectedSheet;
        kindTools.hidden = !chart.kindEditable || protectedSheet;
        axesTools.hidden = !chart.axesEditable || protectedSheet;
        seriesTools.hidden = !chart.kindEditable || !chart.categories || chart.usesEmbeddedTable || protectedSheet;
        dataTools.hidden = seriesTools.hidden || !series.length;
        scaleTools.hidden = !chart.scaleEditable || protectedSheet;
        editTools.hidden = titleTools.hidden && kindTools.hidden && axesTools.hidden && seriesTools.hidden && scaleTools.hidden;
        dataInput.value = chartRangeText(chart);
        if (!seriesTools.hidden) {
          const index = seriesObject === object ? preferredSeries ?? Number(seriesChoice.value) : 0;
          seriesObject = object;
          preferredSeries = undefined;
          const newSeries = new Option('New series', '-1');
          newSeries.disabled = chart.series.length >= 24;
          seriesChoice.replaceChildren(...series.map((item, i) => new Option(item.label, String(i))));
          seriesChoice.append(newSeries);
          seriesChoice.value = String(Math.min(index, series.length - 1));
          seriesChoice.onchange = () => {
            const item = chart.series[Number(seriesChoice.value)];
            seriesName.value = seriesAddressText(item?.label);
            seriesValues.value = seriesAddressText(item?.values);
            applySeries.textContent = item ? 'Apply series' : 'Add series';
            const seriesIndex = Number(seriesChoice.value);
            pointTools.hidden = !item || !['column', 'bar'].includes(chart.kind) || !series[seriesIndex]?.values.length;
            if (!pointTools.hidden) {
              const previous = points.selectedIndex;
              points.replaceChildren(...series[seriesIndex].values.slice(0, 500).map((value, i) =>
                new Option((i + 1) + ' · ' + chartCategory(categories, i) + ' · ' + (value?.text || ''), String(i))));
              if (previous >= 0 && previous < points.length) points.selectedIndex = previous;
              points.onchange = () => {
                const index=Number(points.value), border=item.borders?.[index];
                fill.value = item.fills[index] || chartSeriesColours[seriesIndex % chartSeriesColours.length];
                pointInk.value=border?.ink || '#000000';
                $('pointLabel').value=String(item.pointLabels?.[index] ?? 4);
                $('pointLabel').dataset.saved=$('pointLabel').value;
                pointWidth.value=border ? String(Math.round(border.width*100/mmToPixel)/100) : '';
              };
              points.onchange();
            }
            removeSeries.hidden = !item;
          };
          seriesChoice.onchange();
        }
        titleInput.value = chart.title;
        [categoryTitle.value, valueTitle.value] = chart.axisTitles;
        const scale = chart.valueScale;
        [scaleInputs[0].value, scaleInputs[1].value, scaleInputs[2].value] =
          [scale?.minimum ?? '', scale?.maximum ?? '', scale?.interval ?? ''];
        reverseAxis.checked = !!scale?.reversed;
        logarithmicAxis.checked = !!scale?.logarithmic;
        kindInput.value = chart.area ? (chart.area.stacked ? '4' : '3')
          : chart.kind === 'line' ? '1' : chart.kind === 'bar' ? '2' : '0';
        if (!series.length) {
          status.textContent = 'Add a series to plot worksheet values.';
          return;
        }
        const plot = chartPlotState(chart, series);
        const { values, x, ticks, tickText, pointValue, zero, count, columns } = plot;
        if (chart.pie) {
          bars.append(pieChartGraphic(chart, object, series[0], categories), chartDataTable(chart, series, categories, count));
          status.textContent = 'Pie preview of the first 500 points.';
          return;
        }
        if (chart.scatter) {
          bars.append(scatterChartGraphic(chart, object, series[0]), chartDataTable(chart, series, [], count));
          status.textContent = 'XY scatter preview of the first 500 points.';
          return;
        }
        if (chart.radar) {
          bars.append(radarChartGraphic(chart, object, series, plot, categories));
          if (series.length > 1) {
            const legend = document.createElement('p');
            series.forEach(({ label }, index) => {
              const style = chart.radar[index];
              const key = document.createElement('span');
              key.style.color = style.line || style.ink || chartSeriesColours[index % chartSeriesColours.length];
              key.textContent = label;
              if (index) legend.append(' · ');
              legend.append(key);
            });
            bars.append(legend);
          }
          bars.append(chartDataTable(chart, series, categories, count));
          status.textContent = 'Radar preview of the first 500 points per series.';
          return;
        }
        if (chart.stock) {
          bars.append(stockChartGraphic(chart, object, series, plot, categories), chartDataTable(chart, series, categories, count));
          status.textContent = 'Stock preview of the first 500 points.';
          return;
        }
        if ((!chart.area && !['column', 'line', 'bar'].includes(chart.kind)) || (chart.area && !values.length)) {
          bars.append(chartDataTable(chart, series, categories, count));
          status.textContent = chart.usesEmbeddedTable ? 'Showing the chart’s stored data.' : 'Showing the chart’s worksheet data.';
          return;
        }
        if ((columns || chart.kind === 'line' || chart.area) && values.length) {
          const canvas = chartGraphic(chart, object, series, plot);
          const legend = document.createElement('p');
          legend.textContent = series.map(item => item.label).join(' \u00b7 ');
          bars.append(canvas, legend, chartDataTable(chart, series, categories, count));
          series.forEach(({label,values},i) => {
            const fit = fitSeries(chart.trends?.[i], values, plot.pointValue);
            if (!fit) return;
            const note = document.createElement('p');
            note.textContent = label + ' · ' + fit.summary;
            bars.append(note);
          });
          status.textContent = (columns ? 'Column' : chart.area ? 'Area' : 'Line') + ' preview of the first 500 points per series, up to 24 series.';
          return;
        }
        if (chart.axisTitles[0]) {
          const label = document.createElement('p');
          label.textContent = chart.axisTitles[0];
          bars.append(label);
        }
        if (ticks.length) {
          const row = document.createElement('div'), labels = document.createElement('canvas');
          row.className = 'chart-scale';
          labels.width = 480;
          labels.height = 22;
          const context = labels.getContext('2d');
          context.font = '11px system-ui';
          context.fillStyle = '#44536a';
          context.textAlign = 'center';
          for (const tick of ticks) context.fillText(tickText(tick), clamp(x(tick), 20, 460), 16, 40);
          row.append(labels);
          bars.append(row);
        }
        for (let i = 0; i < count; i++) {
          const section = document.createElement('section');
          const title = document.createElement('strong');
          title.textContent = chartCategory(categories, i);
          section.append(title);
          series.forEach(({ label, values }, j) => {
            const line = document.createElement('div');
            const heading = document.createElement('span'), amount = document.createElement('span');
            const canvas = document.createElement('canvas');
            canvas.width = 480;
            canvas.height = 22;
            const ctx = canvas.getContext('2d');
            heading.textContent = label;
            amount.textContent = values[i]?.text || '';
            ctx.fillStyle = '#e1e7ed';
            for (const tick of ticks) ctx.fillRect(x(tick), 0, 1, 22);
            const value = pointValue(values[i]);
            if (value !== null) {
              const end = x(value);
              ctx.fillStyle = chart.series[j]?.fills?.[i] || chartSeriesColours[j % chartSeriesColours.length];
              paintPointBar(ctx,chart.series[j],i,Math.min(x(zero), end), 4, Math.abs(end - x(zero)), 14);
              horizontalCaption(ctx,pointCaption(chart,j,i,categories,tickText(value)),x(zero),end,11,480);
            }
            ctx.fillStyle = '#666';
            ctx.fillRect(Math.min(479, x(zero)), 0, 1, 22);
            line.append(heading, canvas, amount);
            section.append(line);
          });
          bars.append(section);
        }
        if (chart.axisTitles[1]) {
          const label = document.createElement('p');
          label.textContent = chart.axisTitles[1];
          bars.append(label);
        }
        status.textContent = 'Bar preview of the first 500 points per series, up to 24 series.';
      } catch (error) {
        if (current === request) status.textContent = error.message;
      }
    };
    $('chartGeometry').onsubmit = async event => {
      event.preventDefault();
      if ($('chartPosition').hidden || chartSheet!==sheet) return;
      const values = frameInputs.map(field=>Math.round(field.valueAsNumber*100));
      const result = await savePlacement(objects[Number(choice.value)],chartSheet,values);
      if (result>=0) dialog.close();
      else status.textContent=msg.textContent;
    };
    $('chartEditForm').onsubmit = async event => {
      event.preventDefault();
      const button = event.submitter;
      const tool = { kind: kindTools, title: titleTools, axes: axesTools, data: dataTools, scale: scaleTools,
        series: seriesTools, point: pointTools, 'remove-series': seriesTools }[button?.value];
      if (!tool || tool.hidden || button.disabled) return;
      const current = request;
      const object = objects[Number(choice.value)];
      const path = decodeURIComponent(object.path);
      button.disabled = true;
      try {
        let result;
        if (button.value === 'point') {
          const options=[path,fill.value];
          if (pointWidth.value!=='') {
            if (!pointWidth.reportValidity()) return;
            options.push(pointInk.value,String(Math.round(pointWidth.valueAsNumber*100)));
          }
          const label=$('pointLabel');
          if (label.value!==label.dataset.saved) options.push('label='+label.value);
          result = await run('Updated data point', () => send('wb_point_fill', enc.encode(options.join('\n')),
            chartSheet, Number(seriesChoice.value), Number(points.value)));
        } else if (button.value === 'kind') {
          result = await run('Updated chart type', () => send('wb_chart_kind', enc.encode(path), chartSheet, Number(kindInput.value)));
        } else if (button.value === 'axes') {
          const bytes = enc.encode([path, categoryTitle.value, valueTitle.value].join('\n'));
          result = await run('Updated chart axis titles', () => send('wb_chart_axes', bytes, chartSheet));
        } else if (button.value === 'scale') {
          const bytes = enc.encode([path, ...scaleInputs.map(input => input.value), String(reverseAxis.checked), String(logarithmicAxis.checked)].join('\n'));
          result = await run('Updated chart value scale', () => send('wb_chart_value_scale', bytes, chartSheet));
        } else if (button.value === 'data') {
          const range = absoluteRangeAddress(localRange(dataInput.value.trim()));
          result = await run('Updated chart data range', () => send('wb_chart_data_range', enc.encode(path + '\n' + range), chartSheet));
        } else if (button.value === 'series') {
          const label = absoluteRangeAddress(localRange(seriesName.value.trim()));
          const values = absoluteRangeAddress(localRange(seriesValues.value.trim()));
          const bytes = enc.encode([path, label, values].join('\n'));
          const index = Number(seriesChoice.value);
          if (index < 0) {
            result = await run('Added chart series', () => send('wb_add_chart_series', bytes, chartSheet));
            if (result >= 0) preferredSeries = seriesChoice.options.length - 1;
          } else {
            result = await run('Updated chart series', () => send('wb_chart_series_range', bytes, chartSheet, index));
          }
        } else if (button.value === 'remove-series') {
          const index = Number(seriesChoice.value);
          result = await run('Removed chart series', () => send('wb_remove_chart_series', enc.encode(path), chartSheet, index));
          if (result >= 0) preferredSeries = Math.min(index, seriesChoice.options.length - 3);
        } else {
          result = await run('Updated chart title', () => send('wb_chart_title', enc.encode(path + '\n' + titleInput.value), chartSheet));
        }
        if (dialog.open && current === request) {
          if (result < 0) status.textContent = msg.textContent;
          else await choice.onchange();
        }
      } catch (error) {
        if (dialog.open && current === request) status.textContent = error.message;
      } finally {
        button.disabled = false;
      }
    };
    dialog.onclose = () => { request++; bars.replaceChildren(); };
    dialog.showModal();
    return choice.onchange();
  }
  $('charts').addEventListener('click',()=>openSheetChart());

  $('sortOptions').addEventListener('click', async () => {
    await finishEdit();
    const range = box(), target = sheet, version = documentVersion;
    const dialog = $('sortDialog'), first = $('firstKey'), second = $('secondKey');
    let heading = 0;
    if (range.r1 === range.r2 && range.c1 === range.c2) {
      const { text } = await call('wb_region', sheet, range.r1, range.c1);
      [range.r1, range.c1, range.r2, range.c2, heading] = text.split('\t').map(Number);
    }
    range.r2 = Math.min(range.r2, info.sheets[target].rows - 1);
    range.c2 = Math.min(range.c2, info.sheets[target].cols - 1);
    if (range.r2 <= range.r1 || range.c2 < range.c1) {
      say('Select at least two rows to sort.', true);
      return;
    }
    const cells = new Map();
    await screenCells(target, range.r1, range.c1, 1, range.c2 - range.c1 + 1, cells);
    if (target !== sheet || version !== documentVersion) return;
    $('sortHeading').checked = !!heading;
    first.replaceChildren();
    second.replaceChildren();
    second.append(new Option('None', String(MAX_COL)));
    for (let col = range.c1; col <= range.c2; col++) {
      const cell = cells.get(range.r1 * MAX_COL + col);
      const label = colName(col) + (cell?.text ? ' \u00b7 ' + cell.text : '');
      first.append(new Option(label, String(col)));
      second.append(new Option(label, String(col)));
    }
    first.value = String(clamp(sel.c, range.c1, range.c2));
    dialog.returnValue = 'cancel';
    dialog.onclose = async () => {
      if (dialog.returnValue !== 'sort' || version !== documentVersion) return;
      const topRow = range.r1 + Number($('sortHeading').checked);
      if (topRow >= range.r2) {
        say('Select at least two data rows.', true);
        return;
      }
      await run('Sorted rows', () => call('wb_sort_keys', target, topRow, range.c1, range.r2, range.c2,
        Number(first.value), Number($('firstDirection').value), Number(second.value),
        Number($('secondDirection').value), Number($('matchCase').checked)));
      scroller.focus();
    };
    dialog.showModal();
  });

  $('subtotals').addEventListener('click', async () => {
    await finishEdit();
    const range = box(), source = sheet, version = documentVersion;
    if (range.r1 === range.r2 && range.c1 === range.c2) {
      const { text } = await call('wb_region', source, range.r1, range.c1);
      [range.r1, range.c1, range.r2, range.c2] = text.split('\t').map(Number);
    }
    if (version !== documentVersion || sheet !== source) return;
    range.r2 = Math.min(range.r2, info.sheets[source].rows - 1);
    range.c2 = Math.min(range.c2, info.sheets[source].cols - 1);
    if (range.r2 <= range.r1 || range.c2 <= range.c1) {
      say('Select a table with headings and at least two columns.', true);
      return;
    }
    const cells = new Map(), dialog = $('subtotalDialog'), group = $('subtotalGroup');
    const secondGroup = $('subtotalSecondGroup'), thirdGroup = $('subtotalThirdGroup');
    const separate = $('subtotalSeparate'), calcLevel = $('subtotalCalcLevel');
    const status = $('subtotalStatus'), fields = $('subtotalFields'), apply = $('applySubtotals');
    await screenCells(source, range.r1, range.c1, 1, range.c2 - range.c1 + 1, cells);
    if (version !== documentVersion || sheet !== source) return;
    const functions = ['None', 'Average', 'Count numbers', 'Count filled cells', 'Max', 'Min',
      'Product', 'Sample standard deviation', 'Population standard deviation', 'Sum',
      'Sample variance', 'Population variance'];
    group.replaceChildren();
    secondGroup.replaceChildren(new Option('None', '-1'));
    thirdGroup.replaceChildren(new Option('None', '-1'));
    fields.replaceChildren();
    status.textContent = '';
    $('subtotalDirection').value = '1';
    $('subtotalCase').checked = false;
    separate.checked = false;
    const commonMethods = new Map();
    let levelMethods;
    const groupSelectors = [group, secondGroup, thirdGroup];
    const groups = () => groupSelectors.map(selector => Number(selector.value)).filter(col => col >= 0);
    const selectedMethods = () => separate.checked ? levelMethods[Number(calcLevel.value)] : commonMethods;
    const selectors = [];
    for (let col = range.c1; col <= range.c2; col++) {
      const heading = cells.get(range.r1 * MAX_COL + col)?.text;
      const title = colName(col) + (heading ? ' · ' + heading : '');
      group.append(new Option(title, String(col)));
      secondGroup.append(new Option(title, String(col)));
      thirdGroup.append(new Option(title, String(col)));
      const label = document.createElement('label'), select = document.createElement('select');
      select.append(...functions.map((name, index) => new Option(name, String(index))));
      select.onchange = () => selectedMethods().set(col, Number(select.value));
      label.append(title, ' ', select);
      fields.append(label);
      selectors.push({ col, label, select });
    }
    group.value = String(clamp(sel.c, range.c1, range.c2));
    function showCalculations() {
      const selected = groups(), methods = selectedMethods();
      for (const { col, label, select } of selectors) {
        select.disabled = selected.includes(col);
        label.hidden = select.disabled;
        select.value = String(methods.get(col) || 0);
      }
    }
    function updateGroups() {
      if (secondGroup.value === group.value) secondGroup.value = '-1';
      for (const option of secondGroup.options) option.disabled = option.value === group.value;
      thirdGroup.disabled = secondGroup.value === '-1';
      if (thirdGroup.disabled || thirdGroup.value === group.value || thirdGroup.value === secondGroup.value) thirdGroup.value = '-1';
      for (const option of thirdGroup.options) {
        option.disabled = option.value !== '-1' && (option.value === group.value || option.value === secondGroup.value);
      }
      const count = groups().length;
      $('subtotalSeparateLabel').hidden = count < 2;
      if (count < 2) separate.checked = false;
      $('subtotalCalcScope').hidden = !separate.checked;
      const previous = Number(calcLevel.value);
      calcLevel.replaceChildren(...groupSelectors.slice(0, count)
        .map((selector, index) => new Option(selector.selectedOptions[0].textContent, String(index))));
      calcLevel.value = String(Math.min(previous, count - 1));
      showCalculations();
    }
    for (const selector of groupSelectors) selector.onchange = updateGroups;
    separate.onchange = () => {
      if (separate.checked && !levelMethods) levelMethods = groupSelectors.map(() => new Map(commonMethods));
      updateGroups();
    };
    calcLevel.onchange = showCalculations;
    updateGroups();
    dialog.querySelector('form').onsubmit = async event => {
      if (event.submitter !== apply) return;
      event.preventDefault();
      if (version !== documentVersion || source !== sheet || apply.disabled) return;
      const selected = groups();
      const rules = selected.map((col, index) => {
        const methods = separate.checked ? levelMethods[index] : commonMethods;
        const entries = selectors.filter(({ col }) => !selected.includes(col) && methods.get(col))
          .map(({ col }) => `${col}:${methods.get(col)}`);
        return [col, ...entries];
      });
      if (rules.some(rule => rule.length === 1)) {
        status.textContent = 'Choose at least one calculation for each group.';
        return;
      }
      apply.disabled = true;
      try {
        const input = enc.encode(rules.map(rule => rule.join('\t')).join('\n'));
        const result = await run('Inserted subtotals', () => send('wb_subtotal_rules', input,
          source, range.r1, range.c1, range.r2, range.c2,
          Number($('subtotalDirection').value), Number($('subtotalCase').checked)));
        if (result < 0) status.textContent = msg.textContent;
        else {
          dialog.close();
          scroller.focus();
        }
      } finally {
        apply.disabled = false;
      }
    };
    dialog.showModal();
  });

  function downloadTable(bytes,name) {
    const link=document.createElement('a');
    link.href=URL.createObjectURL(new Blob([bytes],{type:MIME}));
    link.download=name;
    link.click();
    setTimeout(()=>URL.revokeObjectURL(link.href),30000);
  }

  async function reviewInvalid() {
    await finishEdit();
    if (!info || editing || document.querySelector('dialog[open]')) return;
    const owner=sheet,version=documentVersion,selection=box(),tab=info.sheets[owner];
    const dialog=$('invalidReview'),range=$('invalidRange'),status=$('invalidStatus');
    const list=$('invalidResults'),reason=$('invalidReason'),go=$('invalidGo');
    const scan=$('invalidScan'),label=$('invalidResultsLabel');
    const {r1,c1,r2,c2}=selection;
    const chosen=r1!==r2 || c1!==c2;
    const initial=chosen ? cellLabel(r1,c1)+':'+cellLabel(r2,c2)
      : invalidRanges.get(owner) || 'A1:'+cellLabel(Math.max(r1,tab.rows-1),Math.max(c1,tab.cols-1));
    range.value=initial;
    $('invalidSheet').textContent=tab.name+' · Review visible cells, including required blanks.';
    const report=$('invalidExport');
    let request=0,results=[],summary=null;
    const current=id=>request===id && version===documentVersion && owner===sheet && dialog.open && range.oninput===reset;
    function reset() {
      request++;
      results=[];
      summary=null;
      report.disabled=scan.disabled=go.disabled=true;
      label.hidden=true;
      list.replaceChildren();
      reason.textContent=status.textContent='';
      status.classList.remove('error');
      scan.disabled=false;
    }
    function selectResult() {
      const hit=results[list.selectedIndex];
      reason.textContent=hit?.reason || '';
      go.disabled=!hit;
    }
    async function runCheck() {
      reset();
      const id=request;
      try {
        const address=range.value.trim();
        if (!/^\$?[A-Z]{1,3}\$?[1-9]\d*(?::\$?[A-Z]{1,3}\$?[1-9]\d*)?$/i.test(address)) {
          throw new Error('Enter a cell or range on this sheet, such as B2:D20.');
        }
        const {r,c,height,width}=localRange(address,owner);
        if (height*width>100000) throw new Error('Choose a range of up to 100,000 cells.');
        scan.disabled=true;
        status.textContent='Checking validation rules…';
        const audit={checked:0,skipped:0}, hits=[];
        const batch=Math.max(1,Math.floor(512/width));
        for (let start=r;start<r+height;start+=batch) {
          const end=Math.min(start+batch,r+height);
          const cells=new Map();
          await screenCells(owner,start,c,end-start,width,cells,true);
          if (!current(id)) return;
          const rr=[{begin:start,end,visible:[]}],cc=[];
          for (let y=start;y<end;y++) if (rowHeight(y)) rr[0].visible.push([y,y+1]);
          for (let x=c;x<c+width;x++) if (W(x)) {
            if (cc.length && cc.at(-1).end===x) cc.at(-1).end++;
            else cc.push({begin:x,end:x+1});
          }
          const invalid=await invalidCells(cells,rr,cc,audit);
          if (!current(id)) return;
          for (const key of invalid) {
            const row=Math.floor(key/MAX_COL),col=key%MAX_COL;
            const rule=cellDetails(row,col).validation;
            const value=cells.get(key)?.text ?? '';
            hits.push({key,row,col,value,reason:rule.message || rule.rule,rule:rule.rule});
          }
        }
        if (!current(id)) return;
        invalidRanges.set(owner,address);
        results=hits.sort((a,b)=>a.key-b.key);
        summary={address,...audit};
        report.disabled=false;
        status.textContent=results.length+' invalid · '+audit.checked+' cells with rules checked'+
          (audit.skipped?' · '+audit.skipped+' checks unavailable':'');
        label.hidden=!results.length;
        const options=document.createDocumentFragment();
        for (const hit of results) {
          options.append(new Option(cellLabel(hit.row,hit.col)+' · '+(hit.value || 'Blank').slice(0,160),String(hit.key)));
        }
        list.replaceChildren(options);
        if (results.length) list.selectedIndex=0;
        selectResult();
      } catch(error) {
        if (current(id)) {status.textContent=error.message;status.classList.add('error');}
      } finally {if (current(id)) scan.disabled=false;}
    }
    report.onclick=async()=>{
      const id=request;
      if (!summary || !current(id) || report.disabled) return;
      report.disabled=true;
      try {
        // The table writer treats a 't' field as literal text, including
        // user-entered strings beginning with a formula prefix.
        const text=value=>value ? 't'+String(value).replace(/\r\n?|\n/g,' ↵ ').replace(/\t/g,' ⇥ ') : '';
        const lines=[
          ['Sheet','Visible range','Checked','Invalid','Unavailable'].map(text),
          [text(tab.name),text(summary.address),'n'+summary.checked,'n'+results.length,'n'+summary.skipped],
          [],
          ['Cell','Value','Reason','Rule'].map(text),
        ];
        for (const hit of results) {
          lines.push([cellLabel(hit.row,hit.col),hit.value,hit.reason,hit.rule].map(text));
        }
        const bytes=enc.encode(lines.map(row=>row.join('\t')).join('\n'));
        const reply=await send('wb_export_table',bytes);
        if (!current(id)) return;
        if (!reply.result) throw new Error(reply.text);
        downloadTable(reply.bytes,'Validation report.ods');
      } catch(error) {
        if (current(id)) {status.textContent=error.message;status.classList.add('error');}
      } finally {if (current(id)) report.disabled=false;}
    };
    function jump() {
      const hit=results[list.selectedIndex];
      if (!hit || !current(request)) return;
      dialog.close();
      select(hit.row,hit.col,false,true);
      scroller.focus();
      say(cellLabel(hit.row,hit.col)+' · '+hit.reason);
    }
    $('invalidForm').onsubmit=e=>{e.preventDefault();runCheck();};
    range.oninput=reset;
    list.onchange=selectResult;
    list.ondblclick=jump;
    list.onkeydown=e=>{if(e.key==='Enter'){e.preventDefault();e.stopPropagation();jump();}};
    go.onclick=jump;
    $('invalidClose').onclick=()=>dialog.close();
    dialog.onclose=()=>{request++;if (document.activeElement===$('reviewInvalid')) scroller.focus();};
    reset();
    dialog.showModal();
    runCheck();
  }
  $('reviewInvalid').onclick=reviewInvalid;

  $('markInvalid').addEventListener('click', async () => {
    await finishEdit();
    markInvalid = !markInvalid;
    $('markInvalid').setAttribute('aria-pressed', String(markInvalid));
    requestDraw();
    scroller.focus();
  });

  // OpenOffice 4.1.17 can reopen custom predicates as Any. Offer an
  // explicit numeric rule only for a comparison against the input cell.
  // Do not silently convert text comparisons or arbitrary expressions.
  // Read every term, including escaped quotes and separators within
  // strings. A partial OR expression must never become a shorter list.
  function listAlternative(text,range) {
    const expression=/^=?OR\s*\((.*)\)$/i.exec(text.trim());
    if (!expression) return null;
    const anchor=cellLabel(range.r1,range.c1).toUpperCase(), entries=[];
    const term=/\s*(?:([A-Z]+\d+)\s*=\s*"((?:""|[^"])*)"|"((?:""|[^"])*)"\s*=\s*([A-Z]+\d+))\s*([;,]|$)/iy;
    const body=expression[1];
    let separator='';
    while (term.lastIndex<body.length) {
      const part=term.exec(body);
      if (!part || (part[1] || part[4]).toUpperCase()!==anchor) return null;
      const label=(part[2] ?? part[3]).replaceAll('""','"');
      if (!label || /[\r\n\t]/.test(label)) return null;
      entries.push(label);
      if (!part[5]) return entries.length>1 ? entries : null;
      if (separator && separator!==part[5]) return null;
      separator=part[5];
    }
    return null;
  }

  function comparisonAlternative(text,range,length=false) {
    const cell=cellLabel(range.r1,range.c1).toUpperCase();
    const anchor=length?'LEN('+cell+')':cell;
    function parse(source) {
      const match=/^([^<>=!]+?)\s*(<>|!=|<=|>=|=|<|>)\s*([^<>=!]+)$/.exec(source.trim());
      if (!match) return null;
      let [,left,operator,right]=match;
      left=left.trim().toUpperCase();
      right=right.trim().toUpperCase();
      if (operator==='<>') operator='!=';
      if (right===anchor) {
        [left,right]=[right,left];
        operator={'<':'>','>':'<','<=':'>=','>=':'<=','=':'=','!=':'!='}[operator];
      }
      if (left!==anchor || right.replaceAll('$','')===anchor) return null;
      if (length) return /^\d+$/.test(right) && Number(right)<=65535 ? {operator,bound:right} : null;
      if (numericLiteral.test(right) && Number.isFinite(Number(right))) return {operator,bound:right};
      if (!/^\$?[A-Z]{1,3}\$?[1-9]\d*$/.test(right)) return null;
      try { localRange(right); } catch { return null; }
      return {operator,bound:'='+right};
    }
    const raw=text.trim().replace(/^=/,'');
    const pair=/^AND\s*\(([^;,]+)[;,]([^;,]+)\)$/i.exec(raw);
    if (!pair) return parse(raw);
    const limits=[parse(pair[1]),parse(pair[2])];
    const low=limits.find(v=>v?.operator==='>='),high=limits.find(v=>v?.operator==='<=');
    if (length && low && high && Number(low.bound)>Number(high.bound)) return null;
    return low && high ? {operator:'between',bound:low.bound,upper:high.bound} : null;
  }

  let validationLoadId=0;
  $('validation').addEventListener('click',()=>editValidation());
  async function editValidation(source=null) {
    const loadId=++validationLoadId;
    if (!source) await finishEdit();
    const dialog = $('validationDialog'), type = $('validationType'), list = $('validationList');
    const min = $('validationMin'), max = $('validationMax'), status = $('validationStatus');
    const comparison = $('validationComparison');
    const formulaLimits = $('validationFormulaLimits');
    const listRange = $('validationRange');
    const relativeList = $('validationRelativeList');
    const allowEmpty = $('validationAllowEmpty');
    const listDisplay = $('validationListDisplay');
    const alertMode = $('validationAlertMode'), alertTitle = $('validationAlertTitle'), alertText = $('validationAlertText');
    const numeric = () => type.value === 'decimal' || type.value === 'whole';
    const temporal = () => type.value === 'date' || type.value === 'time';
    const textLength = () => type.value === 'length';
    const maximumLength = () => textLength() && comparison.value === '<=';
    const interval = () => comparison.value === 'between' || comparison.value === 'outside';
    const firstDate = $('validationFirstDate'), lastDate = $('validationLastDate');
    const firstTime = $('validationFirstTime'), lastTime = $('validationLastTime');
    const range = box(), target = sheet, version = documentVersion;
    const current = source ? cellDetails(source.r,source.c).validation : cellDetails(sel.r, sel.c).validation;
    const copyBox=$('validationCopyBox'),copyCell=$('validationCopySource');
    const load=$('validationLoad'),copyNote=$('validationCopyNote');
    if (!source) {
      copyBox.open=false;
      copyCell.value='';
      copyNote.textContent='';
      load.disabled=false;
    }
    if (source) {
      if (!current) throw new Error('This cell has no validation rule.');
      if (!customValidation(current) && !numericValidationCriteria(current.rule) &&
          !textLengthCriteria(current.rule) && !current.entries?.length &&
          !validityRangeAddress(current.rule) && !validityListName(current.rule)) {
        throw new Error('This rule cannot be edited here.');
      }
      const listSource=validityRangeAddress(current.rule);
      if (isRelativeList(listSource) && !validityRange(current,range.r1,range.c1,true)) {
        throw new Error('The copied list would refer outside the worksheet.');
      }
    }
    allowEmpty.checked = current?.allowEmpty ?? true;
    listDisplay.value = current?.listDisplay || 'unsorted';
    alertMode.value = current?.mode || 'stop';
    alertTitle.value = current?.title || '';
    $('validationHelp').open = !!current?.showHelp;
    $('helpEnabled').checked = !!current?.showHelp;
    $('helpTitle').value = current?.helpTitle || '';
    $('helpText').value = current?.helpText || '';
    alertText.value = current?.message || '';
    const limits = /cell-content-is-between\(([^;,]+)[;,]([^)]+)\)/.exec(current?.rule || '');
    $('validationTitle').textContent = 'Validation for ' + nameBox.value;
    const length = textLengthCriteria(current?.rule || '');
    const isDate = current?.rule.includes('cell-content-is-date()');
    const isTime = current?.rule.includes('cell-content-is-time()');
    const dates = isDate ? temporalValidationCriteria(current.rule, calendarDate) : null;
    const times = isTime ? temporalValidationCriteria(current.rule, clockTime) : null;
    const listAddress = validityRangeAddress(current?.rule || '');
    const listName = validityListName(current?.rule || '');
    const predicate=customValidation(current);
    type.value = predicate ? 'predicate' : isTime ? 'time' : isDate ? 'date' : length ? 'length' : (listAddress || listName) ? 'range'
      : current?.entries?.length ? 'list' : current?.rule.includes('decimal-number') ? 'decimal' : 'whole';
    list.value = current?.entries?.join('\n') || '';
    const base = current ? validationBase(current) : null;
    const customInput=$('validationCustom');
    customInput.value=predicate ? await validationBoundLabel(predicate,base,range) : '';
    const liveList = validityRange(current, range.r1, range.c1, true);
    relativeList.checked = !!isRelativeList(listAddress);
    listRange.value = relativeList.checked
      ? (base && liveList ? relativeListAt(listAddress, range.r1 - base.r, range.c1 - base.c) : listAddress)
        .split(':').map(ref => ref.slice(1)).join(':')
      : listName || (liveList ? absoluteRangeAddress(liveList) : listAddress);
    formulaLimits.checked = !!(isDate && !dates || isTime && !times);
    const workbookLimits = (numeric() || formulaLimits.checked) && numericValidationCriteria(current?.rule || '');
    comparison.value = workbookLimits?.comparison || dates?.comparison || times?.comparison || length?.comparison || 'between';
    const [minimum, maximum] = workbookLimits
      ? await Promise.all(workbookLimits.values.map(limit => validationBoundLabel(limit, base, range)))
      : [limits?.[1] || '', limits?.[2] || ''];
    if (version !== documentVersion || target !== sheet || loadId!==validationLoadId || (source && !dialog.open)) return;
    min.value = length ? (maximumLength() ? '' : length.values[0]) : minimum;
    max.value = length ? (maximumLength() ? length.values[0] : length.values[1]) : maximum;
    firstDate.value = dates?.first.iso || '';
    lastDate.value = dates?.last?.iso || '';
    firstTime.value = times?.first.normalized || '';
    lastTime.value = times?.last?.normalized || '';
    status.textContent = '';
    function updateCriteriaControls() {
      const formulaMode = temporal() && formulaLimits.checked;
      $('validationCustomLabel').hidden = type.value !== 'predicate';
      customInput.disabled = type.value !== 'predicate';
      const otherInput = ['list', 'range','predicate'].includes(type.value) || (temporal() && !formulaMode);
      $('validationBounds').hidden = otherInput;
      $('validationBoundsHint').hidden = !numeric() && !formulaMode;
      $('validationFormulaLimitsLabel').hidden = !temporal();
      $('validationComparisonLabel').hidden = !numeric() && !temporal() && !textLength();
      comparison.disabled = !numeric() && !temporal() && !textLength();
      $('validationRangeLabel').hidden = type.value !== 'range';
      listRange.disabled = type.value !== 'range';
      $('validationRelativeListLabel').hidden = listRange.disabled;
      $('validationTimes').hidden = type.value !== 'time' || formulaMode;
      $('validationLastTimeLabel').hidden = !interval();
      $('validationFirstTimeText').textContent = interval() ? 'Earliest time' : 'Time';
      firstTime.disabled = type.value !== 'time' || formulaMode;
      lastTime.disabled = firstTime.disabled || !interval();
      $('validationDates').hidden = type.value !== 'date' || formulaMode;
      $('validationLastDateLabel').hidden = !interval();
      $('validationFirstDateText').textContent = interval() ? 'First date' : 'Date';
      firstDate.disabled = type.value !== 'date' || formulaMode;
      lastDate.disabled = firstDate.disabled || !interval();
      $('validationListLabel').hidden = type.value !== 'list';
      $('validationListDisplayLabel').hidden = !['list', 'range'].includes(type.value);
      $('validationMinLabel').hidden = maximumLength();
      $('validationMinText').textContent = !interval() ? 'Value' : 'Minimum';
      $('validationMaxLabel').hidden = !interval() && !maximumLength();
      max.disabled = otherInput || (!interval() && !maximumLength());
      min.disabled = otherInput || maximumLength();
    }
    const offer=$('validationNumericOption'), convert=$('validationConvert'), note=$('validationConversion');
    const listOffer=$('validationListOption'), listButton=$('validationUseList'), listNote=$('validationListNote');
    const lengthOffer=$('validationLengthOption'), lengthButton=$('validationUseLength'), lengthNote=$('validationLengthNote');
    function updateOffer() {
      const available=type.value==='predicate' && comparisonAlternative(customInput.value,range);
      const labels=type.value==='predicate' && listAlternative(customInput.value,range);
      listOffer.hidden=!labels;
      listButton.hidden=false;
      listNote.textContent=labels?'Review '+labels.length+' choices in a native OpenOffice list. Check numeric-looking entries before applying.':'';
      const lengthRule=type.value==='predicate' && comparisonAlternative(customInput.value,range,true);
      lengthOffer.hidden=!lengthRule;
      lengthButton.hidden=false;
      lengthNote.textContent=lengthRule?'Use Text length for OpenOffice. Review your character limits before applying.':'';
      offer.hidden=!available;
      convert.hidden=false;
      note.textContent=available?'Use a Decimal rule for OpenOffice. It accepts numeric input only. Review the comparison before applying.':'';
    }
    customInput.oninput=updateOffer;
    convert.onclick=()=>{
      const choice=comparisonAlternative(customInput.value,range);
      if (!choice || type.value!=='predicate') return;
      type.value='decimal';
      comparison.value=choice.operator;
      min.value=choice.bound;
      max.value=choice.upper || '';
      updateCriteriaControls();
      convert.hidden=true;
      note.textContent='Review the numeric rule and choose Apply to save it. Cancel leaves the original rule unchanged.';
      comparison.focus();
    };
    listButton.onclick=()=>{
      const labels=listAlternative(customInput.value,range);
      if (!labels || type.value!=='predicate') return;
      type.value='list';
      list.value=labels.join('\n');
      listDisplay.value='unsorted';
      updateCriteriaControls();
      listButton.hidden=true;
      listNote.textContent='Review the allowed values and choose Apply to save the list. Cancel keeps the original rule.';
      list.focus();
    };
    lengthButton.onclick=()=>{
      const choice=comparisonAlternative(customInput.value,range,true);
      if (!choice || type.value!=='predicate') return;
      type.value='length';
      comparison.value=choice.operator;
      min.value=maximumLength()?'':choice.bound;
      max.value=maximumLength()?choice.bound:choice.upper || '';
      updateCriteriaControls();
      lengthButton.hidden=true;
      lengthNote.textContent='Review the text length rule. Apply saves it and Cancel keeps the original rule.';
      comparison.focus();
    };
    updateOffer();
    type.onchange = () => {
      if (textLength()) comparison.value = '<=';
      updateOffer();
      updateCriteriaControls();
    };
    comparison.onchange = updateCriteriaControls;
    formulaLimits.onchange = updateCriteriaControls;
    updateCriteriaControls();
    dialog.returnValue = 'cancel';
    let rule = '';
    $('validationForm').onsubmit = async event => {
      if (event.submitter?.value !== 'apply') return;
      if (type.value === 'predicate') {
        event.preventDefault();
        const source=customInput.value.trim().replace(/^=/,'');
        if (!source) {status.textContent='Enter a formula that returns TRUE or FALSE.';return;}
        try {
          const converted=await ruleFormula(source,false);
          if (!dialog.open || version!==documentVersion) return;
          if (/\b(?:RAND|TODAY|NOW)\(/i.test(converted)) throw new Error('Use a non-volatile formula.');
          rule='is-true-formula('+converted+')';
          dialog.close('apply');
        } catch(error) {status.textContent=error.message;}
      } else if (type.value === 'list') {
        const entries = list.value.split(/\r?\n/).filter(Boolean);
        if (!entries.length) {
          status.textContent = 'Enter at least one allowed value.';
          event.preventDefault();
          return;
        }
        rule = 'cell-content-is-in-list(' + entries.map(s => '"' + s.replaceAll('"', '""') + '"').join(';') + ')';
      } else if (type.value === 'range') {
        try {
          const typed = listRange.value.trim();
          const namedRule = 'cell-content-is-in-list(' + typed + ')';
          if (!relativeList.checked && validityListName(namedRule) && namedValidationRange(typed)) {
            rule = namedRule;
            return;
          }
          let address;
          if (relativeList.checked) {
            address = typed.split(':').map(ref => ref.startsWith('.') ? ref : '.' + ref).join(':');
            if (!isRelativeList(address)) throw new Error('Enter a range on this sheet with at least one relative row or column.');
            localRange(address);
          } else {
            address = absoluteRangeAddress(localRange(typed));
          }
          rule = 'cell-content-is-in-list([' + address + '])';
        } catch (error) {
          status.textContent = error.message;
          event.preventDefault();
        }
      } else if (temporal() && !formulaLimits.checked) {
        const isTime = type.value === 'time';
        const parse = isTime ? clockTime : calendarDate;
        const first = parse(isTime ? firstTime.value : firstDate.value);
        const last = interval() ? parse(isTime ? lastTime.value : lastDate.value) : null;
        if (!first || (interval() && (!last || (first.normalized || first.iso) > (last.normalized || last.iso)))) {
          status.textContent = isTime ? 'Enter valid times for the selected condition.' : 'Enter valid dates for the selected condition.';
          event.preventDefault();
          return;
        }
        rule = 'cell-content-is-' + type.value + '() and ' + validationComparisonRule(comparison.value, first.formula, last?.formula);
      } else if (textLength()) {
        const fields = interval() ? [min.value, max.value] : [maximumLength() ? max.value : min.value];
        const [first, last] = fields.map(Number);
        if (fields.some(value => !/^\d+$/.test(value) || Number(value) > 65535) || (last !== undefined && first > last)) {
          status.textContent = 'Enter lengths from 0 to 65,535 in the selected order.';
          event.preventDefault();
          return;
        }
        rule = validationComparisonRule(comparison.value, first, last, 'cell-content-text-length');
      } else {
        event.preventDefault();
        const apply = event.submitter;
        const closeHandler = dialog.onclose;
        apply.disabled = true;
        try {
          const kind = type.value, operator = comparison.value, whole = kind === 'whole';
          const [first, last] = await Promise.all([
            validationBoundInput(min.value, whole),
            interval() ? validationBoundInput(max.value, whole) : undefined,
          ]);
          if (!dialog.open || dialog.onclose !== closeHandler || version !== documentVersion) return;
          if (typeof first === 'number' && typeof last === 'number' && first > last) {
            throw new Error('The minimum must be at or below the maximum.');
          }
          const subject = kind === 'date' || kind === 'time' ? kind : kind + '-number';
          rule = 'cell-content-is-' + subject + '() and ' + validationComparisonRule(operator, first, last);
          dialog.close('apply');
        } catch (error) {
          status.textContent = error.message;
        } finally {
          apply.disabled = false;
        }
      }
    };
    dialog.onclose = async () => {
      if (!['apply', 'remove'].includes(dialog.returnValue) || version !== documentVersion) return;
      if (dialog.returnValue === 'remove') rule = '';
      // The native dialog has already restored focus. Do not take it
      // away from an address the user starts entering during refresh.
      const applyRule = () => {
        const bounds = [target, range.r1, range.c1, range.r2, range.c2];
        if (!rule) return send('wb_validation', enc.encode(''), ...bounds);
        const mode = ['stop', 'warning', 'information', 'none'].indexOf(alertMode.value);
        const enabled = $('helpEnabled').checked;
        const help = $('helpTitle').value, guidance = $('helpText').value;
        const hasHelp = !!(enabled || help || guidance);
        const options = mode | (allowEmpty.checked ? 0 : 4) | (listDisplay.selectedIndex << 3)
          | (hasHelp ? 32 : 0) | (enabled ? 64 : 0);
        const error = [rule, alertTitle.value, alertText.value].join('\n');
        const bytes = enc.encode(hasHelp ? [error,help,guidance].join('\0') : error);
        return send('wb_numeric_validation', bytes, ...bounds, options);
      };
      if (document.activeElement === document.body || document.activeElement === $('validation')) scroller.focus();
      const result = await applyRule();
      if (version !== documentVersion) return;
      if (result.result < 0) { say(result.text,true); return; }
      await refresh();
      if (target === sheet && version === documentVersion) say(rule ? 'Applied validation.' : 'Removed validation.');
    };
    load.onclick=async()=>{
      if (load.disabled) return;
      const addr=copyCell.value.trim();
      try {
        if (!/^\$?[a-z]{1,3}\$?[1-9]\d*$/i.test(addr)) throw new Error('Enter one cell on this sheet, such as B2.');
        const cell=localRange(addr,target);
        load.disabled=true;
        $('validationForm').inert=true;
        await editValidation(cell);
        if (!dialog.open || target!==sheet || version!==documentVersion) return;
        copyNote.textContent='Loaded '+addr.toUpperCase()+'. Relative references follow the destination. Review the settings and choose Apply.';
      } catch(error) {copyNote.textContent=error.message;}
      finally {
        $('validationForm').inert=false;
        load.disabled=false;
        if (dialog.open) copyCell.focus();
      }
    };
    copyCell.onkeydown=e=>{
      if (e.key==='Enter') {e.preventDefault();e.stopPropagation();load.click();}
    };
    say('Editing validation for ' + nameBox.value + '.');
    if (!dialog.open) dialog.showModal();
  }

  // Measure the same formatted text as the grid in bounded batches. Canvas
  // measurements are in CSS pixels, independent of the current sheet zoom.
  async function measureCells(first,last,current,progress,rows=false,report=null) {
    const used=info.sheets[sheet];
    const start=report ? report.r : rows ? first : 0;
    const limit=report ? report.bottom+1 : rows ? Math.min(last+1,used.rows) : used.rows;
    if (rows) {first=0;last=Math.max(0,used.cols-1);}
    const result=new Map();
    const context=document.createElement('canvas').getContext('2d');
    const width=last-first+1, batch=Math.max(1,Math.floor(8192/width));
    for (let top=start;top<limit;top+=batch) {
      const count=Math.min(batch,limit-top), cells=new Map();
      await screenCells(sheet,top,first,count,width,cells,true);
      if (!current()) return;
      const rr=[{begin:top,end:top+count,visible:[[top,top+count]]}];
      const cc=[{begin:first,end:last+1}];
      const thresholds=display?.hasReferencedConditions ? await readConditionalThresholds(cells) : null;
      const matching=display?.hasFormulaConditions ? await readConditionalFormulas(cells,rr,cc) : null;
      if (!current()) return;
      for (const [key,cell] of cells) {
        const r=Math.floor(key/MAX_COL), c=key%MAX_COL;
        if (!W(c) || !rowHeight(r) || mergeAt(r,c)) continue;
        if (!info.showZeros && cell.kind==='n' && cell.raw!=='' && Number(cell.raw)===0) continue;
        const base=styleAt(r,c,cell,thresholds,matching);
        const style=report ? reportAppearance(base,r,c,cells) : base;
        const formatted=display?.formatted(style,cell.raw,cell.kind,cell.text,info.nullDate);
        const shown=formatted?.text ?? cell.text;
        if (!shown) continue;
        const fontSize=style.size || 13;
        const family=style.family ? style.family+', system-ui, sans-serif' : 'system-ui, sans-serif';
        context.font=style.size || style.family || style.weight || style.slant ?
          [style.slant || 'normal',style.weight || 'normal',fontSize+'px',family].join(' ') : FONT;
        const step=Math.ceil(fontSize*1.18);
        const lines=rows && (style.wrap || style.align==='justify') && cell.kind==='t'
          ? wrapCellLines(shown,Math.max(1,W(c)-4-(style.align==='left'?style.indent||0:0)),Math.ceil(8192/step),context)
          : shown.split('\n');
        let actual=0;
        for (const line of lines) actual=Math.max(actual,context.measureText(line).width);
        const angle=(style.rotation || 0)*Math.PI/180;
        const pixels=rows ? Math.ceil(actual*Math.abs(Math.sin(angle))+lines.length*step*Math.abs(Math.cos(angle)))+4
          : Math.ceil(actual*Math.abs(Math.cos(angle))+lines.length*fontSize*1.25*Math.abs(Math.sin(angle)))+12;
        const index=rows?r:c;
        result.set(index,Math.max(result.get(index)||(rows?16:24),Math.min(pixels,8192)));
      }
      if (top+count<limit) {
        progress.textContent='Measured '+int(top+count-start)+' of '+int(limit-start)+' rows.';
        await new Promise(requestAnimationFrame);
      }
    }
    return [...result].sort((a,b)=>a[0]-b[0]);
  }

  $('columnOutlines').onclick=async()=>{
    const owner=sheet, version=documentVersion;
    await finishEdit();
    if (editing || owner!==sheet || version!==documentVersion) return;
    const dialog=$('columnOutlineDialog'), list=$('columnOutlineList'), status=$('columnOutlineStatus');
    const locked=info.sheets[owner].protected;
    const groups=()=>info.columnOutlines.filter(g=>g[0]===owner).sort((a,b)=>a[2]-b[2] || a[4]-b[4]);
    const valid=()=>dialog.open && owner===sheet && version===documentVersion;
    let busy=false;
    async function change(action,message,focus) {
      if (busy || locked || !valid()) return;
      busy=true;
      try {
        const result=await action();
        if (!valid()) return;
        if (result.result<0) { status.textContent=result.text; return; }
        await refresh();
        if (!valid()) return;
        if (!W(sel.c)) select(sel.r,visibleColumn(sel.c,1),false,true);
        render();
        status.textContent=message;
        say(message);
        (focus?.() || dialog.querySelector('button')).focus();
      } finally {busy=false;}
    }
    function render() {
      const active=groups(), depth=$('columnDepth');
      const max=active.reduce((m,g)=>Math.max(m,g[4]),0);
      $('clearColumnOutlines').disabled=locked || !active.length;
      depth.hidden=!max;
      depth.replaceChildren(...Array.from({length:max+1},(_,i)=>{
        const button=document.createElement('button');
        button.type='button';
        const name=i===0?'Summary':i===max?'All details':'Level '+(i+1);
        button.textContent=name;
        const matches=active.every(g=>g[5]===(g[4]===i+1));
        button.setAttribute('aria-pressed',String(matches));
        button.disabled=locked;
        button.onclick=()=>change(()=>call('wb_column_level',owner,i),'Showing '+name.toLowerCase()+'.',
          ()=>depth.children[i]);
        return button;
      }));
      list.replaceChildren(...active.map(([,id,start,end,level,collapsed])=>{
        const item=document.createElement('li'), toggle=document.createElement('button');
        item.style.paddingInlineStart=Math.min(48,(level-1)*16)+'px';
        const range=colName(start)+(end>start+1?'–'+colName(end-1):'');
        toggle.type='button';
        toggle.dataset.group=id;
        toggle.disabled=locked;
        toggle.setAttribute('aria-expanded',String(!collapsed));
        toggle.textContent=(collapsed?'Expand':'Collapse')+' columns '+range;
        toggle.onclick=()=>change(()=>call('wb_set_column_outline',owner,id,Number(!collapsed)),
          (collapsed?'Expanded':'Collapsed')+' columns '+range+'.',
          ()=>list.querySelector('[data-group="'+id+'"]'));
        item.append(toggle);
        const remove=document.createElement('button');
        remove.type='button';
        remove.textContent='Ungroup';
        remove.setAttribute('aria-label','Ungroup columns '+range);
        remove.disabled=locked;
        remove.onclick=()=>change(()=>call('wb_remove_column_outline',owner,id,0),
          'Ungrouped columns '+range+(collapsed?'. Use Show to reveal hidden columns.':'.'),()=>$('groupColumns'));
        item.append(remove);
        const nested=active.filter(g=>g[4]>level && start<=g[2] && g[3]<=end);
        if (nested.length) {
          const detail=document.createElement('button');
          detail.type='button';
          detail.textContent='Show detail';
          detail.setAttribute('aria-label','Show all detail in columns '+range);
          detail.disabled=locked || (!collapsed && !nested.some(g=>g[5]));
          detail.onclick=()=>change(()=>call('wb_column_detail',owner,id),'Showing all detail in '+range+'.',
            ()=>list.querySelector('[data-group="'+id+'"]'));
          item.append(detail);
        }
        return item;
      }));
    }
    const {c1,c2}=box();
    $('columnOutlineSelection').textContent='Selected '+(c1===c2?'column '+colName(c1):'columns '+colName(c1)+'–'+colName(c2))+'.';
    $('clearColumnOutlines').onclick=()=>change(()=>call('wb_remove_column_outline',owner,0,1),
      'Cleared column outlines.',()=>$('groupColumns'));
    $('autoOutlineColumns').disabled=locked;
    $('autoOutlineColumns').onclick=()=>{
      const {r1,r2}=box();
      return change(()=>call('wb_auto_outline_columns',owner,r1,c1,r2,c2),
        'Outlined the summary columns.',()=>$('autoOutlineColumns'));
    };
    $('groupColumns').disabled=locked;
    $('groupColumns').onclick=()=>change(()=>call('wb_group_columns',owner,c1,c2+1),
      'Grouped the selected columns.',()=>$('groupColumns'));
    status.textContent=locked?'This worksheet is protected.':'';
    render();
    dialog.showModal();
  };
  async function sizeColumns(column,automatic=false,report=null) {
    await finishEdit();
    if (editing || info.sheets[sheet].protected) return;
    const dialog=$('sizeDialog'), field=$('sizePixels'), fit=$('sizeFit'), apply=$('sizeApply');
    const version=documentVersion, owner=sheet, selection=box();
    const first=report?.c ?? column ?? selection.c1,last=report?.right ?? column ?? selection.c2;
    const title=colName(first)+(last===first?'':':'+colName(last));
    const progress=$('sizeNotice');
    $('sizeTitle').textContent='Column width · '+title;
    field.value=String(Math.max(1,Math.round(W(first))));
    progress.textContent='';
    say('Choose a width for '+title+'.');
    fit.disabled=apply.disabled=false;
    $('sizeCancel').onclick=()=>dialog.close();
    dialog.onclose=()=>{
      if (!editing && (document.activeElement===document.body || document.activeElement===$('sizeColumns'))) scroller.focus();
    };
    const current=()=>dialog.open && version===documentVersion && owner===sheet && fit.onclick===measure;
    const commit=async items=>{
      if (!current()) return;
      if (!items?.length) {
        progress.textContent='Choose visible columns with content to fit.';
        fit.disabled=apply.disabled=false;
        return;
      }
      fit.disabled=apply.disabled=true;
      $('sizeCancel').disabled=true;
      dialog.oncancel=e=>e.preventDefault();
      const data=items.map(item=>item.join(',')).join('\n');
      const reply=await send('wb_resize_selection',enc.encode(data),owner,0);
      $('sizeCancel').disabled=false;
      dialog.oncancel=null;
      if (!current()) return;
      if (reply.result<0) {
        progress.textContent=reply.text;
        fit.disabled=apply.disabled=false;
        return;
      }
      await refresh();
      dialog.close();
      say('Resized '+items.length+(items.length===1?' column.':' columns.'));
    };
    async function measure() {
      if (fit.disabled) return;
      fit.disabled=apply.disabled=true;
      progress.textContent='Measuring visible cells…';
      try {
        const items=await measureCells(first,last,current,progress,false,report);
        if (!current()) return;
        if (!report) return await commit(items);
        const wider=items.filter(([col,pixels])=>pixels>Math.round(W(col)));
        if (!wider.length) {
          dialog.close();
          say('No pivot columns need widening.');
          return;
        }
        await commit(wider);
      }
      catch (error) {
        if (current()) {progress.textContent=error.message;fit.disabled=apply.disabled=false;}
      }
    }
    fit.onclick=measure;
    $('sizeForm').onsubmit=e=>{
      e.preventDefault();
      if (apply.disabled || !field.reportValidity()) return;
      const items=[];
      for (let c=first;c<=last;c++) if (W(c)) items.push([c,field.valueAsNumber]);
      commit(items);
    };
    dialog.showModal();
    if (automatic) measure();
    else field.select();
  }
  $('sizeColumns').onclick=()=>sizeColumns();

  $('resizeRow').addEventListener('click', () => sizeRows());
  async function sizeRows(index,automatic=false) {
    await finishEdit();
    if (editing || info.sheets[sheet].protected) return;
    const dialog = $('resizeRowDialog'), field = $('rowHeightPixels');
    const row=index ?? box().r1, end=index ?? box().r2, target = sheet, version = documentVersion;
    const fit=$('rowFit'), apply=$('rowSizeApply'), notice=$('rowSizeNote');
    const current=()=>dialog.open && version===documentVersion && target===sheet && fit.onclick===measure;
    const many=end-row>=100000;
    apply.disabled=fit.disabled=many;
    notice.textContent=many?'Choose up to 100,000 rows.':'Fit contents measures visible cells and wrapped text.';
    $('resizeRowTitle').textContent=row===end?'Height of row '+(row+1):'Height of rows '+(row+1)+'–'+(end+1);
    say('Choose the height of the selected rows.');
    let sizes;
    async function measure() {
      if (fit.disabled) return;
      apply.disabled=fit.disabled=true;
      notice.textContent='Measuring visible cells…';
      try {
        const measured=await measureCells(row,end,current,notice,true);
        if (!current()) return;
        if (!measured?.length) { notice.textContent='No visible cells to fit.';return; }
        sizes=measured;
        dialog.close('apply');
      } catch(error) { if (current()) notice.textContent=error.message; }
      finally { if (current()) apply.disabled=fit.disabled=false; }
    }
    fit.onclick=measure;
    field.value = String(Math.max(1, Math.round(rowHeight(row))));
    dialog.returnValue = 'cancel';
    dialog.onclose = async () => {
      if (dialog.returnValue !== 'apply' || version !== documentVersion) return;
      if (target!==sheet || many) return;
      if (!sizes) {
        const pixels = Number(field.value);
        if (!Number.isInteger(pixels) || pixels<1 || pixels>8192) return;
        sizes=[];
        for (let r=row;r<=end;r++) if (rowHeight(r)>0) sizes.push([r,pixels]);
      }
      if (!sizes.length) return say('Select a visible row.',true);
      const payload=enc.encode(sizes.map(item=>item.join(',')).join('\n'));
      const reply=await send('wb_resize_selection',payload,target,1);
      if (version!==documentVersion || target!==sheet) return;
      if (reply.result<0) {say(reply.text,true);return;}
      await refresh();
      if (document.activeElement===document.body || document.activeElement===$('resizeRow')) scroller.focus();
      say(sizes.length===1?'Resized row.':'Resized '+sizes.length+' rows.');
    };
    dialog.showModal();
    if (automatic) measure();
  }

  for (const [button, hidden] of [['hideColumns', true], ['showColumns', false]]) {
    $(button).onclick = async () => {
      await finishEdit();
      const { c1, c2 } = box(), owner = sheet, version = documentVersion;
      if (hidden && !Array.from({ length: MAX_COL }, (_,c) => c)
        .some(c => (c < c1 || c > c2) && W(c))) return say('Keep at least one column visible.', true);
      const response = await call('wb_column_visibility', owner, c1, c2, Number(hidden));
      if (version !== documentVersion || owner !== sheet) return;
      if (response.result < 0) return say(response.text, true);
      await refresh();
      if (version !== documentVersion || owner !== sheet) return;
      select(sel.r, hidden ? visibleColumn(c1, 1) : c1, false, true);
      scroller.focus();
      say((hidden ? 'Hid columns ' : 'Showed columns ') + colName(c1) + (c1 === c2 ? '' : '–' + colName(c2)) + '.');
    };
  }

  for (const [button, hidden] of [['hideRows', true], ['showRows', false]]) {
    $(button).addEventListener('click', async () => {
      const { r1, r2 } = box();
      if (hidden && !visibleRanges(0,r1).length && !visibleRanges(r2+1,MAX_ROW).length)
        return say('Keep at least one row visible.',true);
      const result = await run(hidden ? 'Hid rows' : 'Showed rows',
        () => call('wb_show_rows', sheet, r1, r2 + 1, Number(hidden)));
      if (hidden && result >= 0) {
        const next=nextVisibleRow(sel.r,1);
        select(rowHeight(next)?next:nextVisibleRow(sel.r,-1),sel.c,false,true);
      }
      scroller.focus();
    });
  }

  $('rowOutlines').addEventListener('click', async () => {
    await finishEdit();
    const source = sheet, version = documentVersion;
    const dialog = $('rowOutlineDialog'), list = $('rowOutlineList'), status = $('rowOutlineStatus');
    const groupRows = $('groupRows');
    async function changeOutline(verb, action, focus) {
      if (list.inert || version !== documentVersion || source !== sheet) return;
      list.inert = true;
      try {
        const result = await run(verb, action);
        if (!dialog.open || version !== documentVersion || source !== sheet) return;
        status.textContent = msg.textContent;
        if (result >= 0) {
          if (rowHeight(sel.r) === 0) select(nextVisibleRow(sel.r, 1), sel.c, false, true);
          render();
        }
      } finally {
        list.inert = false;
        if (dialog.open) (focus?.() || groupRows).focus();
      }
    }
    const render = () => {
      const groups = info.rowOutlines.filter(group => group[0] === source && !group[7]).sort((a, b) => a[2] - b[2] || a[4] - b[4]);
      $('clearRowOutlines').disabled = !groups.length;
      const depths = $('outlineDepth');
      depths.replaceChildren();
      depths.hidden = !groups.length;
      const max = groups.reduce((n,g) => Math.max(n,g[4]),0);
      for (let level=0; groups.length && level<=max; level++) {
        const name = level === 0 ? 'Summary' : level === max ? 'All details' : 'Level ' + (level+1);
        const button = document.createElement('button');
        button.type = 'button';
        button.dataset.level = level;
        button.textContent = name;
        button.setAttribute('aria-pressed',String(groups.every(g => g[6] === (g[4] === level+1))));
        button.onclick = () => changeOutline('Showing ' + name.toLowerCase(),
          () => call('wb_show_row_level',source,level), () => depths.children[level]);
        depths.append(button);
      }
      const items = groups.map(([, index, start, end, level, , collapsed]) => {
        const item = document.createElement('li'), button = document.createElement('button'), remove = document.createElement('button');
        const verb = collapsed ? 'Expand' : 'Collapse';
        const rows = start + 1 === end ? `row ${end}` : `rows ${start + 1}–${end}`;
        item.style.marginInlineStart = Math.min(8, level - 1) + 'rem';
        button.type = 'button';
        button.textContent = `${verb} ${rows}`;
        button.setAttribute('aria-expanded', String(!collapsed));
        button.dataset.group = index;
        button.onclick = () => changeOutline(`${collapsed ? 'Expanded' : 'Collapsed'} ${rows}`,
          () => call('wb_set_row_outline', source, index, Number(!collapsed)), () => list.querySelector(`[data-group="${index}"]`));
        remove.type = 'button';
        remove.textContent = 'Ungroup';
        remove.setAttribute('aria-label', `Ungroup ${rows}`);
        remove.onclick = () => changeOutline(`Ungrouped ${rows}`, () => call('wb_ungroup_rows', source, index));
        item.append(button, remove);
        return item;
      });
      list.replaceChildren(...items);
    };
    $('autoOutlineRows').onclick = () => {
      const { r1,c1,r2,c2 } = box();
      return changeOutline('Outlined the summary formulas',
        () => call('wb_auto_outline_rows',source,r1,c1,r2,c2), () => $('autoOutlineRows'));
    };
    $('clearRowOutlines').onclick = () =>
      changeOutline('Cleared row outlines', () => call('wb_clear_row_outlines', source));
    groupRows.onclick = () => {
      const { r1, r2 } = box();
      return changeOutline('Grouped selected rows', () => call('wb_group_rows', source, r1, r2 + 1));
    };
    status.textContent = '';
    render();
    dialog.showModal();
  });

  $('comment').addEventListener('click', async () => {
    await finishEdit();
    const dialog = $('commentDialog'), field = $('commentText');
    const { r, c } = sel;
    const targetSheet = sheet, version = documentVersion;
    const { comment: initial, attribution } = cellDetails(r, c);
    field.value = initial;
    $('commentTitle').textContent = 'Comment on ' + colName(c) + (r + 1);
    $('commentAttribution').textContent = attribution || '';
    $('commentAttribution').hidden = !attribution;
    dialog.returnValue = 'cancel';
    dialog.onclose = async () => {
      if (dialog.returnValue === 'cancel' || version !== documentVersion) return;
      const text = dialog.returnValue === 'remove' ? '' : field.value;
      if (text === initial) return;
      await run(text ? 'Comment updated' : 'Comment removed',
        () => send('wb_comment', enc.encode(text), targetSheet, r, c));
      scroller.focus();
    };
    dialog.showModal();
    field.focus();
  });

  $('clearGridFilter').addEventListener('click', () =>
    run('Cleared grid filter', () => send('wb_grid_filter', enc.encode(''), sheet, 0)));
  $('refreshFilterOutput').addEventListener('click', () => analyse(null, true));
  $('analyse').addEventListener('click', () => analyse());
  // Resolve the live report rectangle once per refresh. A resized or new
  // pivot may have no corresponding address in the original XML.
  let reportViews = [];
  function reportView(pivot) {
    if (!pivot.target) return null;
    const edit = info.resizedPivots.find(([name]) => name === pivot.name);
    let target;
    try {
      target = edit ? { source:edit[1], r:edit[2], c:edit[3],
        height:edit[4]-edit[2]+1, width:edit[5]-edit[3]+1 } : currentLocalRange(pivot.target);
    } catch { return null; }
    const {source,r,c,height,width} = target;
    if (info.sheets[source]?.scenario || !info.sheets[source]) return null;
    const change = info.pivotTotals?.find(([name]) => name === pivot.name);
    const totals = change ? {bottom:change[1],right:change[2]} : pivot.grandTotals;
    const extra = pivot.editedAxes ? null : edit?.[9];
    const levels = extra ? (extra[0] ? 2 : 1) : (pivot.multiAxis?.rows.length || 1);
    const depth = extra ? (extra[1] ? 2 : 1) : (pivot.multiAxis?.columns.length || 1);
    const measures=pivot.measures?.length>1 ? pivot.measures : null;
    const across=!!measures && pivot.dataAxis==='column';
    const down=!!measures && !across;
    const pages=activePages(effectiveAxes(pivot)).length;
    const buttons=pages+Number(!!pivot.showFilter);
    const top=r+(buttons ? buttons+1 : 0);
    const bottom=r+height-1, right=c+width-1;
    // Data occupies one field, but each measure gets its own grand total.
    const totalRow=totals.bottom ? bottom-(down ? measures.length-1 : 0) : bottom+1;
    const totalColumn=totals.right ? right-(across ? measures.length-1 : 0) : right+1;
    const groups=reportGroups(pivot,measures,across);
    return { name:pivot.title, source, r, c, bottom, right, top, totalRow, totalColumn,
      levels:levels+Number(down),depth:depth+Number(across),measures,across,
      groups,header:measures || groups ? top+depth+Number(across) : undefined,
      first:pivot.editedAxes?pivot.fields[0]:edit?.[7]?.[0] || pivot.fields[0], showFilter:pivot.showFilter, framed:!pivot.singleAxis };
  }
  // Match complete, saved subtotal captions in the corresponding category
  // slot. A group with a populated inner field is a category, not a total.
  function reportGroups(pivot,measures,across) {
    if (!pivot.multiAxis) return null;
    const axes=axisSubtotals(pivot).map((levels,axis)=>levels.map((functions,level)=>{
      if (!functions.length) return null;
      const data=!!measures && Boolean(axis)===across;
      const offset=level+Number(data && pivot.dataPosition<=level);
      const names=data ? measures : [measures ? null : {name:pivot.fields[2],method:pivot.method}];
      const endings=[];
      for (const fn of functions) for (const value of names) {
        const method=fn==='Auto' ? (data ? subtotalLabels[value.method] || value.method : '') : subtotalLabels[fn] || fn;
        endings.push(method ? ' '+method+(value?' - '+value.name:'') : ' Result');
      }
      return {offset,endings};
    }).filter(Boolean));
    return axes.some(sets=>sets.length) ? axes : null;
  }

  async function readSubtotalLabels(v,start,end,left,right,cells,force) {
    const first=Math.max(start,v.header+1), last=Math.min(end,v.bottom+1);
    const from=Math.max(left,v.c+v.levels), to=Math.min(right,v.right+1);
    if (start>v.bottom || end<=v.top || left>v.right || right<=v.c) return;
    const reads=[];
    if (v.groups[0].length && first<last && (force || left>v.c || right<v.c+v.levels)) {
      reads.push(screenCells(v.source,first,v.c,last-first,v.levels,cells,true));
    }
    if (v.groups[1].length && from<to && (force || start>v.top+1 || end<=v.header)) {
      reads.push(screenCells(v.source,v.top+1,from,v.depth,to-from,cells,true));
    }
    await Promise.all(reads);
  }

  function subtotalLabelsAt(v,row,col,cells) {
    if (!v.groups || row<=v.top) return [];
    const captions=[];
    const check=(group,base,stride,length)=>{
      if (!group) return;
      const label=cells.get(base+group.offset*stride)?.text;
      if (!label || !group.endings.some(ending=>label.endsWith(ending))) return;
      for (let i=group.offset+1;i<length;i++) if (cells.get(base+i*stride)?.text) return;
      captions.push(label);
    };
    if (row>v.header && row<v.totalRow) for (const group of v.groups[0]) check(group,row*MAX_COL+v.c,1,v.levels);
    if (col>=v.c+v.levels && col<v.totalColumn) for (const group of v.groups[1]) check(group,(v.top+1)*MAX_COL+col,MAX_COL,v.depth);
    return captions;
  }

  function reportAt(row,col) {
    return reportViews.find(v => v && v.source===sheet && v.framed &&
      row>=v.r && row<=v.bottom && col>=v.c && col<=v.right);
  }
  function pivotTotalAt(v,row,col) {
    return row>=v.top && (row>=v.totalRow || col>=v.totalColumn && (v.header===undefined || row>=v.header));
  }
  const pivotStroke = width => ({ width, ink:'#4b5860', strokes:[[width,0]] });
  const reportEdge = pivotStroke(2), reportLine = pivotStroke(1);
  function reportAppearance(style,row,col,cells) {
    const v=reportAt(row,col);
    if (!v || info.cellFormats?.[sheet*2**32+col*MAX_ROW+row]) return style;
    if (row<v.top) {
      if (v.showFilter && row===v.r) {
        if (col!==v.c) return style;
        return {...style,borderBottom:style.borderBottom ?? reportLine,borderRight:style.borderRight ?? reportLine};
      }
      if (row===v.top-1 || col!==v.c+1) return style;
      return {...style,borderTop:style.borderTop ?? reportLine,borderBottom:style.borderBottom ?? reportLine,
        borderLeft:style.borderLeft ?? reportLine,borderRight:style.borderRight ?? reportLine};
    }
    // Compact exports can omit the caption row. Identify the actual row
    // heading from the loaded viewport rather than assume a fixed offset.
    if (v.header === undefined) {
      for (let y=v.top; y<=Math.min(v.bottom,v.top+6); y++) {
        if (cells.get(y*MAX_COL+v.c)?.text === v.first) { v.header=y; break; }
      }
    }
    const out={...style}, left=col===v.c, top=row===v.top;
    if (!out.weight && (pivotTotalAt(v,row,col) || subtotalLabelsAt(v,row,col,cells).length)) out.weight='bold';
    if (left || col===v.c+v.levels || col===v.totalColumn) out.borderLeft ??= left ? reportEdge : reportLine;
    if (col===v.right) out.borderRight ??= reportEdge;
    if (top || row===v.header+1 || row===v.totalRow) out.borderTop ??= top ? reportEdge : reportLine;
    if (row===v.bottom) out.borderBottom ??= reportEdge;
    if (row === v.header && col < v.c+v.levels) {
      out.borderTop ??= reportLine;
      out.borderRight ??= reportLine;
    }
    if (row < v.header && row >= v.header-v.depth && col >= v.c+v.levels) out.borderBottom ??= reportLine;
    return out;
  }
  $('goPivot').onclick=()=>selectReport(false);
  $('fitPivot').onclick=()=>selectReport(true);
  async function selectReport(fit) {
    const index=Number($('pivots').value), view=reportViews[index], version=documentVersion;
    if (!view) return;
    await finishEdit();
    if (view.source !== sheet) await activateSheet(view.source);
    if (version!==documentVersion || view.source!==sheet) return;
    select(view.r,view.c,false,true);
    select(view.bottom,view.right,true,false);
    scroller.focus();
    if (fit) await sizeColumns(undefined,true,view);
    else say('Selected pivot ' + view.name + '.');
  }

  function workbookPivots() {
    const edited = new Map(info.resizedPivots.map(edit => [edit[0], edit]));
    const authored = (info.createdPivots || []).flatMap(([name, source, r, c, lastRow, lastColumn, bottom, right]) => {
      const edit = edited.get(name);
      const fields = edit?.[7];
      if (!fields || fields.some(field => !field)) return [];
      return [{
        name, target: true, fields, method: pivotMethods[edit[6]], availableFields: fields,
        createdSource: { source, r, c, height: lastRow - r + 1, width: lastColumn - c + 1 },
        grandTotals: { bottom: !!bottom, right: !!right }, fieldSubtotals: new Map(), defaultAxisLayout: false,
      }];
    });
    authored.sort((left, right) => comparePivotLabels(left.name, right.name));
    const titles=new Map(info.pivotNames);
    const detached=new Set(info.detachedPivots);
    return [...(display?.pivots || []), ...authored].filter(pivot=>!detached.has(pivot.name)).map(pivot => {
      pivot={...pivot,title:titles.get(pivot.name) || pivot.name};
      const extent=info.pivotSources?.find(([key])=>key===pivot.name);
      if (extent) {
        const [,source,r,c,bottom,right]=extent;
        pivot={...pivot,sourceOverride:{source,r,c,height:bottom-r+1,width:right-c+1}};
      }
      for (const [name,field,highest,count,measure] of info.pivotLimits || []) {
        if (name!==pivot.name) continue;
        const fieldLimits=new Map(pivot.fieldLimits);
        if (count) fieldLimits.set(field,{mode:highest?'from-top':'from-bottom',count,measure});
        else fieldLimits.delete(field);
        pivot={...pivot,fieldLimits};
      }
      for (const [name,field,...members] of info.pivotMembers || []) {
        if (name===pivot.name && field) pivot=withPivotItems(pivot,field,members);
      }
      const filter=info.pivotFilters?.find(([name])=>name===pivot.name);
      if (filter) {
        const [,base,terms,sizes]=filter;
        const clauses=terms.map(([column,query,operator,caseSensitive])=>({field:column-base,query,operator,caseSensitive}));
        pivot={...pivot,sourceFilter:clauses.length?{clauses,sizes}:null};
      }
      const heading=info.pivotFilterHeadings?.find(([name])=>name===pivot.name);
      if (heading) pivot={...pivot,showFilter:heading[1]};
      const pages=info.pivotPages?.find(([name])=>name===pivot.name);
      if (pages) {
        const pageFields=pages.slice(1).map(([name,selected])=>({name,selected}));
        pivot={...pivot,pageFields,page:pageFields[0] || null};
      }
      const selection = info.pivotMeasures?.find(([name])=>name===pivot.name);
      if (!selection) return pivot;
      const layout = effectiveAxes(pivot);
      return { ...layout, measures:selection[2].map(([name,index,view,base,itemType,itemName])=>({name,method:pivotMethods[index],view,base,itemType,itemName})),
        dataAxis:selection[1]?'column':'row',dataFirst:false, editedMeasures:true,
        measureSubtotals:selection[3],measureOrder:selection[4],dataPosition:selection[5] };
    });
  }

  function effectiveAxes(pivot) {
    const edit=info.resizedPivots.find(([name])=>name===pivot.name);
    const layout=info.pivotAxes?.find(([name])=>name===pivot.name);
    const fields=layout ? [layout[1][0],layout[2][0],pivot.fields[2]] : edit?.[7] || pivot.fields;
    const extra=layout ? null : edit?.[9];
    const multiAxis=layout ? {rows:layout[1],columns:layout[2]} : extra ? (extra.some(Boolean) ? {
      rows:[fields[0],extra[0]].filter(Boolean), columns:[fields[1],extra[1]].filter(Boolean),
    } : null) : pivot.multiAxis;
    const changed=info.pivotTotals?.find(([name])=>name===pivot.name);
    const grandTotals=changed ? {bottom:changed[1],right:changed[2]} : pivot.grandTotals;
    const page=edit?.[8] ? (edit[8][1] ? {name:edit[8][1], selected:edit[8][0]} : null) : pivot.page;
    return {...pivot,fields,multiAxis,grandTotals,page,editedAxes:!!layout,method:pivotMethods[edit?.[6]] || pivot.method};
  }

  async function commitPivotLayout(pivot,source,output,current,settings) {
    const {measures,dataAxis,dataPosition,grandTotals,measureSubtotals:subtotals,measureOrder:sorting}=pivot;
    const rowSlots=Math.max(2,pivot.multiAxis?.rows.length || 1);
    const encoded=subtotals.map(levels=>levels.map(list=>
      list.map(method=>subtotalChoices.find(([,name])=>name===method)[0]).join(',')).join('|'));
    const totalMode=grandTotals.bottom ? (grandTotals.right?'both':'row') : (grandTotals.right?'column':'none');
    const result=await measureReport(pivot,source,current);
    if (!result || !current()) return;
    const {source:target,r,c,bottom,right}=output;
    const end=r+result.length-1,last=c+result[0].length-1;
    if (last>=MAX_COL || end>=MAX_ROW) throw new Error('The report would extend outside the sheet.');
    const report=result.map(row=>row.join('\t')).join('\n');
    const data=enc.encode([pivot.name,...settings,'views',measures.map(m=>m.view || '').join(','),'reference-fields',...measures.map(m=>m.base || ''),
      'reference-items',...measures.flatMap(m=>[m.itemType || 'previous',m.itemName || '']),'position',String(dataPosition),'totals',totalMode,'axis-sorting',String(rowSlots),String(sorting.length-rowSlots),...sorting.map(String),'subtotals',...encoded,...measures.flatMap(m=>[String(pivotMethods.indexOf(m.method)),m.name]),report].join('\0'));
    const reply=await send('wb_pivot_measures',data,source.source,source.r,source.c,
      source.r+source.height-1,source.c+source.width-1,target,r,c,bottom,right,end,last,Number(dataAxis==='column'));
    if (reply.result<0) throw new Error(reply.text);
    await refresh();
    return true;
  }

  function withPivotItems(pivot,field,members) {
    const fieldMembers=new Map(pivot.fieldMembers), fieldManualSort=new Map(pivot.fieldManualSort);
    fieldMembers.set(field,new Map(members));
    if (!pivot.fieldSort?.has(field) && !pivot.fieldValueSort?.has(field))
      fieldManualSort.set(field,new Map(members.map(([label],i)=>[label,i])));
    return {...pivot,fieldMembers,fieldManualSort};
  }

  const reportsDialog=$('reportsDialog');
  $('reportsCancel').onclick=()=>reportsDialog.close();
  $('pivotManager').onclick=()=>openReportManager(false);
  async function openReportManager(fromGrid) {
    try {
      await finishEdit();
      const version=documentVersion, pivots=workbookPivots();
      const choice=$('reportChoice'), field=$('reportName'), rename=$('reportsRename');
      const details=$('reportsInfo'), status=$('reportsStatus'), locate=$('reportsLocate');
      choice.replaceChildren(...pivots.map((pivot,i)=>new Option(pivot.title,String(i))));
      const focused=reportViews.findIndex(view=>view && view.source===sheet &&
        sel.r>=view.r && sel.r<=view.bottom && sel.c>=view.c && sel.c<=view.right);
      choice.value=fromGrid && focused>=0 ? String(focused) : $('pivots').value;
      const owner=()=>pivots[Number(choice.value)];
      const description=(label,text)=>{
        const dt=document.createElement('dt'), dd=document.createElement('dd');
        dt.textContent=label;
        dd.textContent=text;
        details.append(dt,dd);
      };
      function validate(){
        const title=field.value.trim(), current=owner();
        const duplicate=pivots.some(p=>p!==current && p.title.toLocaleLowerCase()===title.toLocaleLowerCase());
        status.textContent=field.disabled?'This report is read-only.':duplicate?'A pivot with that name already exists.':
          !title?'Enter a report name.':'';
        rename.disabled=!!status.textContent || title===current.title;
      }
      const lastRow=$('reportLast'), rangePanel=$('reportRangePanel'), extend=$('reportExtend');
      const visit=$('reportVisit');
      let selectedSource;
      function checkRange(){
        const end=lastRow.valueAsNumber;
        extend.disabled=!selectedSource || field.disabled || owner().singleAxis || !lastRow.checkValidity() ||
          !Number.isInteger(end) || end===selectedSource.r+selectedSource.height;
      }
      lastRow.oninput=checkRange;
      lastRow.onkeydown=event=>{
        if (event.key==='Enter') {event.preventDefault();if (!extend.disabled) extend.click();}
      };
      function show(){
        const pivot=effectiveAxes(owner()), output=reportViews[Number(choice.value)];
        const area=(source,r,c,last,right)=>info.sheets[source].name+' · '+cellLabel(r,c)+':'+cellLabel(last,right);
        details.replaceChildren();
        try {
          const data=pivot.sourceOverride || pivot.createdSource || currentLocalRange(pivot.source);
          description('Source',area(data.source,data.r,data.c,data.r+data.height-1,data.c+data.width-1));
          selectedSource=data;
        } catch {description('Source','Unavailable');selectedSource=null;}
        rangePanel.open=false;
        rangePanel.hidden=!selectedSource;
        if (selectedSource) {
          lastRow.min=String(selectedSource.r+2);
          lastRow.value=String(selectedSource.r+selectedSource.height);
        }
        if (output) description('Report',area(output.source,output.r,output.c,output.bottom,output.right));
        const {rows,columns}=pivot.multiAxis || {rows:[pivot.fields[0]],columns:[pivot.fields[1]]};
        description('Rows',rows.join(' / ') || 'None');
        description('Columns',columns.join(' / ') || 'None');
        const measures=pivot.measures || [{name:pivot.fields[2],method:pivot.method}];
        description('Values',measures.map(m=>(subtotalTitle[m.method] || m.method)+' · '+m.name).join(', '));
        const pages=activePages(pivot);
        if (pages.length) description('Pages',pages.map(p=>p.name+' · '+(p.selected ?? 'All items')).join(', '));
        if (pivot.fieldLimits?.size) description('Item limits',[...pivot.fieldLimits].map(([name,spec])=>
          name+' · '+(spec.mode==='from-top'?'Top ':'Bottom ')+spec.count+' by '+spec.measure).join(', '));
        if (pivot.sourceFilter) description('Conditions',String(pivot.sourceFilter.clauses.length));
        field.value=pivot.title;
        field.disabled=!output || info.sheets[output.source].protected;
        const actions=$('reportActions');
        actions.replaceChildren();
        for (const [id,title] of [
          ['editAxes','Layout'],['editMeasures','Measures'],['pivotItems','Items'],['editPages','Page fields'],
          ['pivotCriteria','Filter'],['pivotRecords','Source rows'],['fitPivot','Fit report'],['refreshPivot','Refresh']
        ]) {
          const button=document.createElement('button');
          button.type='button';
          button.textContent=title;
          button.dataset.action=id;
          const here=Number(choice.value)===focused;
          button.disabled=!output || (id==='pivotRecords' ? !here || !!pivot.singleAxis :
            field.disabled || (!!pivot.singleAxis && !['fitPivot','refreshPivot'].includes(id)));
          if (id==='pivotRecords' && !here) button.title='Select a result cell in this report first.';
          button.onclick=()=>{
            if (!reportsDialog.open || version!==documentVersion) return;
            selectCurrent();
            reportsDialog.close();
            scroller.focus();
            $(id).click();
          };
          actions.append(button);
        }
        locate.disabled=!output;
        lastRow.disabled=field.disabled || !!pivot.singleAxis;
        checkRange();
        $('detachPivotPanel').open=false;
        $('detachPivot').disabled=field.disabled;
        validate();
      }
      function selectCurrent(){
        $('pivots').value=choice.value;
        $('pivots').onchange();
      }
      choice.onchange=show;
      field.oninput=validate;
      locate.onclick=()=>{selectCurrent();reportsDialog.close();selectReport(false);};
      visit.onclick=async()=>{
        if (!selectedSource) return;
        selectCurrent();
        reportsDialog.close();
        await jumpToName(selectedSource);
      };
      extend.onclick=async()=>{
        if (extend.disabled || !selectedSource || !reportsDialog.open || version!==documentVersion) return;
        const pivot=effectiveAxes(owner()), output=reportViews[Number(choice.value)];
        const source={...selectedSource,height:lastRow.valueAsNumber-selectedSource.r};
        const current=()=>version===documentVersion && reportsDialog.open;
        const form=$('reportsForm');
        form.inert=true;
        status.textContent='Checking source range…';
        try {
          const measures=pivot.measures || [{name:pivot.fields[2],method:pivot.method}];
          const result=await measureReport({...pivot,measures},source,current);
          if (!result || !current()) return;
          const {source:target,r:y,c:x,bottom,right}=output;
          const end=y+result.length-1,last=x+result[0].length-1;
          if (end>=MAX_ROW || last>=MAX_COL) throw new Error('The report would extend outside the sheet.');
          const input=enc.encode(pivot.name+'\0'+result.map(row=>row.join('\t')).join('\n'));
          const reply=await send('wb_pivot_last_row',input,source.source,source.r,source.c,
            source.r+source.height-1,source.c+source.width-1,target,y,x,bottom,right,end,last);
          if (reply.result<0) throw new Error(reply.text);
          selectCurrent();
          reportsDialog.close();
          await refresh();
          scroller.focus();
          say('Updated pivot source through row '+(source.r+source.height)+'.');
        } catch(e){status.textContent=e.message;}
        finally {form.inert=false;checkRange();}
      };
      $('detachPivot').onclick=async()=>{
        const button=$('detachPivot'), pivot=owner();
        if (button.disabled || version!==documentVersion) return;
        button.disabled=true;
        try {
          const reply=await send('wb_detach_pivot',enc.encode(pivot.name));
          if (reply.result<0) throw new Error(reply.text);
          reportsDialog.close();
          await refresh();
          scroller.focus();
          say('Removed pivot '+pivot.title+'. Kept its cells.');
        } catch(error){status.textContent=error.message;button.disabled=false;}
      };
      $('reportsForm').onsubmit=async event=>{
        event.preventDefault();
        if (rename.disabled || version!==documentVersion) return;
        rename.disabled=true;
        const title=field.value.trim();
        selectCurrent();
        try {
          const reply=await send('wb_rename_pivot',enc.encode(owner().name+'\0'+title));
          if (reply.result<0) throw new Error(reply.text);
          reportsDialog.close();
          await refresh();
          scroller.focus();
          say('Renamed pivot to '+title+'.');
        } catch(e){status.textContent=e.message;}
      };
      show();
      reportsDialog.showModal();
      if (fromGrid) choice.focus();
      else if (!field.disabled) field.select();
    } catch(e){reportError(e);}
  }

  const itemsDialog=$('itemsDialog');
  $('itemsCancel').onclick=()=>itemsDialog.close();
  $('pivotItems').onclick=async()=>{
    try {
      await finishEdit();
      const version=documentVersion, index=Number($('pivots').value);
      const pivot=effectiveAxes(workbookPivots()[index]), output=reportViews[index];
      if (!output || pivot.singleAxis || info.sheets[output.source].protected)
        throw new Error('Choose an editable two-axis report.');
      const source=pivot.sourceOverride || pivot.createdSource || currentLocalRange(pivot.source);
      const {r,c,width,height}=source, cells=new Map();
      await screenCells(source.source,r,c,1,width,cells,true);
      if (version!==documentVersion || document.querySelector('dialog[open]')) return;
      const names=Array.from({length:width},(_,i)=>cells.get(r*MAX_COL+c+i)?.text);
      const axes=pivot.multiAxis || {rows:[pivot.fields[0]],columns:[pivot.fields[1]]};
      const field=$('itemsField'), rows=$('itemsRows'), search=$('itemsSearch');
      const prev=$('itemsPrevious'), next=$('itemsNext'), reset=$('itemsReset'), all=$('itemsAll');
      const apply=$('itemsApply'), status=$('itemsStatus');
      const mode=$('itemsMode'), limit=$('itemsCount'), by=$('itemsBy');
      const values=pivot.measures || [{name:pivot.fields[2],method:pivot.method}];
      const seen=new Set();
      by.replaceChildren();
      for (const value of values) {
        if (seen.has(value.name)) continue;
        seen.add(value.name);
        by.add(new Option(value.method+' · '+value.name,value.name));
      }
      let savedLimit;
      const parents=new Set([...axes.rows.slice(0,-1),...axes.columns.slice(0,-1)]);
      field.replaceChildren();
      for (const [title,fields] of [['Rows',axes.rows],['Columns',axes.columns]]) {
        for (const name of fields) field.add(new Option(title+' · '+name,name));
      }
      $('itemsSource').textContent=pivot.title;
      let generation=0, original=[], items=[], offset=0;
      const current=()=>itemsDialog.open && version===documentVersion && field.onchange===load;
      const fail=e=>{status.classList.add('error');status.textContent=e.message;};
      function update(matches){
        const hidden=items.filter(([,mode])=>mode==='hidden').length;
        const folded=items.filter(([,mode])=>mode==='collapsed').length;
        const changed=mode.value!==(savedLimit?.mode || '') || (mode.value &&
          (limit.valueAsNumber!==savedLimit?.count || by.value!==savedLimit?.measure)) ||
          items.some(([item,state],i)=>item!==original[i][0] || state!==original[i][1]);
        limit.disabled=by.disabled=!mode.value;
        field.disabled=changed;
        reset.disabled=!changed;
        all.disabled=hidden+folded===0;
        const badLimit=!!mode.value && (!limit.validity.valid || !by.value);
        const invalid=badLimit || hidden===items.length;
        apply.disabled=invalid || !changed;
        status.classList.toggle('error',invalid);
        status.textContent=badLimit?'Enter a positive whole number and select a measure.':invalid?'Keep at least one item visible.':
          (matches?(offset+1)+'–'+Math.min(matches,offset+100)+' of '+matches:'No matches')+
          ' · '+hidden+' hidden · '+folded+' collapsed';
      }
      function display(focusIndex){
        const needle=search.value.toLocaleLowerCase();
        const sorted=pivot.fieldSort?.has(field.value) ||
          measureOrder(pivot)[measureSortFields(pivot).indexOf(field.value)];
        const reorder=!needle && !sorted;
        $('itemsOrder').textContent=sorted ? 'The saved sort controls this category.' :
          needle?'Clear the search to reorder items.':'Use the arrows to set the item order.';
        const matches=items.filter(([label])=>label.toLocaleLowerCase().includes(needle));
        const fold=parents.has(field.value);
        rows.replaceChildren();
        for (const [position,item] of matches.slice(offset,offset+100).entries()) {
          const index=offset+position;
          const label=document.createElement('label'), control=document.createElement('select');
          control.add(new Option('Visible','visible'));
          if (fold) control.add(new Option('Collapsed','collapsed'));
          control.add(new Option('Hidden','hidden'));
          control.value=item[1];
          control.onchange=()=>{item[1]=control.value;update(matches.length);};
          const row=document.createElement('div');
          row.className='item-row';
          label.append(item[0] || '(empty)',control);
          row.append(label);
          for (const direction of [-1,1]) {
            const button=document.createElement('button'), target=index+direction;
            button.type='button';
            button.textContent=direction<0?'↑':'↓';
            button.setAttribute('aria-label','Move '+(item[0] || 'blank')+(direction<0?' up':' down'));
            button.disabled=!reorder || target<0 || target>=items.length;
            button.onclick=()=>{
              [items[index],items[target]]=[items[target],items[index]];
              offset=Math.floor(target/100)*100;
              display(target);
              status.textContent=(item[0] || 'Blank')+' moved to position '+(target+1)+'. '+status.textContent;
            };
            row.append(button);
          }
          rows.append(row);
        }
        rows.scrollTop=0;
        prev.disabled=!offset;
        next.disabled=offset+100>=matches.length;
        update(matches.length);
        if (focusIndex!==undefined) rows.querySelectorAll('select')[focusIndex-offset]?.focus();
      }
      async function load(){
        const id=++generation, name=field.value, column=names.indexOf(name);
        search.value='';
        offset=0;
        rows.replaceChildren();
        status.classList.remove('error');
        status.textContent='Reading items…';
        $('itemsRank').inert=true;
        apply.disabled=prev.disabled=next.disabled=all.disabled=reset.disabled=search.disabled=true;
        try {
          if (column<0 || column!==names.lastIndexOf(name)) throw new Error('Choose a unique source heading.');
          const saved=pivot.fieldMembers?.get(name);
          const labels=new Set(saved?.keys());
          for (let y=r+1;y<r+height;y+=512) {
            const block=new Map(), count=Math.min(512,r+height-y);
            await screenCells(source.source,y,c+column,count,1,block,true);
            if (!current() || generation!==id) return;
            for (let i=0;i<count;i++) labels.add(block.get((y+i)*MAX_COL+c+column)?.text || '');
          }
          const order=pivot.fieldManualSort?.get(name);
          original=[...labels].sort((a,b)=>comparePivotMemberOrder(a,b,order) || pageOrder(a,b))
            .map(label=>[label,saved?.get(label) || 'visible']);
          search.disabled=false;
          restore();
        } catch(e){if (current() && generation===id) fail(e);}
      }
      function restore(){
        savedLimit=pivot.fieldLimits?.get(field.value);
        mode.value=savedLimit?.mode || '';
        limit.value=String(savedLimit?.count || 10);
        by.value=savedLimit?.measure || values[0].name;
        $('itemsRank').inert=false;
        items=original.map(item=>item.slice());
        offset=0;
        display();
      }
      mode.onchange=by.onchange=limit.oninput=()=>display();
      field.disabled=rows.inert=false;
      field.onchange=load;
      reset.onclick=restore;
      search.oninput=()=>{offset=0;display();};
      prev.onclick=()=>{offset-=100;display();};
      next.onclick=()=>{offset+=100;display();};
      all.onclick=()=>{for(const item of items) item[1]='visible';display();};
      $('itemsForm').onsubmit=async event=>{
        event.preventDefault();
        if (apply.disabled || !current()) return;
        const name=field.value, labels=items.map(item=>item.slice());
        $('itemsRank').inert=rows.inert=apply.disabled=reset.disabled=all.disabled=search.disabled=prev.disabled=next.disabled=true;
        try {
          const measures=pivot.measures || [{name:pivot.fields[2],method:pivot.method}];
          const fieldLimits=new Map(pivot.fieldLimits);
          if (mode.value) fieldLimits.set(name,{mode:mode.value,count:limit.valueAsNumber,measure:by.value});
          else fieldLimits.delete(name);
          const result=await measureReport({...withPivotItems(pivot,name,labels),measures,fieldLimits},source,current);
          if (!result || !current()) return;
          const data=enc.encode([pivot.name,name,mode.value,limit.value,by.value,...labels.flat(),result.map(row=>row.join('\t')).join('\n')].join('\0'));
          const {source:target,r:y,c:x,bottom,right}=output;
          const end=y+result.length-1,last=x+result[0].length-1;
          if (end>=MAX_ROW || last>=MAX_COL) throw new Error('The report would extend outside the sheet.');
          const reply=await send('wb_pivot_members',data,source.source,r,c,r+height-1,c+width-1,
            target,y,x,bottom,right,end,last);
          if (reply.result<0) throw new Error(reply.text);
          await refresh();
          itemsDialog.close();
          scroller.focus();
          say('Updated pivot items.');
        } catch(e){$('itemsRank').inert=rows.inert=search.disabled=false;display();fail(e);}
      };
      itemsDialog.showModal();
      load();
    } catch(error) {reportError(error);}
  };

  const criteriaDialog=$('criteriaDialog');
  $('criteriaCancel').onclick=()=>criteriaDialog.close();
  $('pivotCriteria').onclick=async()=>{
    try {
      await finishEdit();
      const version=documentVersion, index=Number($('pivots').value);
      const pivot=effectiveAxes(workbookPivots()[index]), output=reportViews[index];
      if (!output || pivot.singleAxis || info.sheets[output.source].protected)
        throw new Error('Choose an editable two-axis report.');
      const source=pivot.sourceOverride || pivot.createdSource || currentLocalRange(pivot.source);
      const {r,c,width,height}=source, cells=new Map();
      await screenCells(source.source,r,c,1,width,cells,true);
      if (version!==documentVersion || document.querySelector('dialog[open]')) return;
      const names=Array.from({length:width},(_,i)=>cells.get(r*MAX_COL+c+i)?.text || colName(c+i));
      const operators=[['text-equal','Text equals'],['text-not-equal','Text differs'],
        ['text-less','Text before'],['text-at-most','Text at or before'],
        ['text-greater','Text after'],['text-at-least','Text at or after'],
        ['=','Number equals'],['!=','Number differs'],
        ['>','Greater than'],['>=','At least'],['<','Less than'],['<=','At most'],['empty','Empty'],['!empty','Not empty']];
      const create=()=>({field:0,operator:'text-equal',caseSensitive:false,query:''});
      const groups=[], existing=pivot.sourceFilter;
      let offset=0;
      for (const n of existing?.sizes || []) {
        groups.push(existing.clauses.slice(offset,offset+n).map(entry=>({...entry})));
        offset+=n;
      }
      const matchCase=$('criteriaMatchCase');
      const textTerms=groups.flat().filter(term=>textFilter(term.operator));
      matchCase.checked=textTerms.some(term=>term.caseSensitive);
      matchCase.indeterminate=matchCase.checked && textTerms.some(term=>!term.caseSensitive);
      matchCase.onchange=preview;
      const root=$('criteriaGroups'), add=$('criteriaAdd'), clear=$('criteriaClear');
      const apply=$('criteriaApply'), status=$('criteriaStatus');
      $('criteriaSource').textContent=pivot.title+' · '+(height-1)+' source rows';
      let generation=0,timer;
      const current=()=>criteriaDialog.open && version===documentVersion && criteriaDialog.onclose===cancel;
      function cancel(){clearTimeout(timer);generation++;}
      criteriaDialog.onclose=cancel;
      function selection(){
        const clauses=groups.flat().map(clause=>({
          ...clause,caseSensitive:textFilter(clause.operator) &&
            (matchCase.indeterminate ? clause.caseSensitive : matchCase.checked),
        }));
        for (const {field,operator,query} of clauses) {
          if (field>=width) throw new Error('Choose a source column.');
          if (operator==='empty' || operator==='!empty') continue;
          if (!query || /[\n\t\r\0]/.test(query)) throw new Error('Enter one value for each condition.');
          if (!textFilter(operator) && (!numericLiteral.test(query) || !Number.isFinite(Number(query))))
            throw new Error('Enter a number for each numeric condition.');
        }
        return clauses.length ? {clauses,sizes:groups.map(group=>group.length)} : null;
      }
      function error(e){status.textContent=e.message;status.classList.add('error');apply.disabled=true;}
      function preview(){
        cancel();
        const id=generation;
        apply.disabled=true;
        status.classList.remove('error');
        let sourceFilter;
        try {sourceFilter=selection();} catch(e){error(e);return;}
        status.textContent='Checking source rows…';
        const live=()=>current() && id===generation;
        timer=setTimeout(async()=>{
          try {
            const mask=await pivotSourceMask({sourceFilter},source,live);
            if (!live()) return;
            const count=mask?mask.reduce((n,x)=>n+x,0):height-1;
            status.textContent=count+' of '+(height-1)+' source rows before page selections.';
            status.classList.toggle('error',!count);
            apply.disabled=!count;
          } catch(e){if(live()) error(e);}
        },100);
      }
      function render(focusGroup,focusRow){
        root.replaceChildren();
        clear.disabled=!groups.length;
        add.textContent=groups.length?'Add OR group':'Add condition';
        groups.forEach((group,i)=>{
          const box=document.createElement('fieldset'),legend=document.createElement('legend');
          legend.textContent=(i?'Or group ':'Group ')+(i+1);
          box.append(legend);
          group.forEach((clause,j)=>{
            const line=document.createElement('div');
            line.className='criteria-row';
            const label=(text,control)=>{
              const item=document.createElement('label');
              item.append(text,control);
              line.append(item);
            };
            const field=document.createElement('select'), op=document.createElement('select');
            const value=document.createElement('input'), remove=document.createElement('button');
            names.forEach((name,n)=>field.add(new Option(name,String(n))));
            field.value=String(clause.field);
            for (const [code,name] of operators) op.add(new Option(name,code));
            op.value=clause.operator;
            value.value=clause.query;
            value.maxLength=1024;
            value.autocomplete='off';
            value.disabled=['empty','!empty'].includes(clause.operator);
            field.onchange=()=>{clause.field=Number(field.value);preview();};
            value.oninput=()=>{clause.query=value.value;preview();};
            op.onchange=()=>{
              clause.operator=op.value;
              value.disabled=['empty','!empty'].includes(op.value);
              if (value.disabled) clause.query=value.value='';
              preview();
            };
            label(j?'And field':'Field',field);
            label('Condition',op);
            label('Value',value);
            remove.type='button';
            remove.textContent='×';
            remove.setAttribute('aria-label','Remove condition '+(j+1)+' from group '+(i+1));
            remove.onclick=()=>{
              group.splice(j,1);
              if (!group.length) groups.splice(i,1);
              render(Math.min(i,groups.length-1),0);
            };
            line.append(remove);
            box.append(line);
          });
          const next=document.createElement('button');
          next.type='button';
          next.textContent='Add AND condition';
          next.onclick=()=>{group.push(create());render(i,group.length-1);};
          box.append(next);
          root.append(box);
        });
        preview();
        if (focusGroup!==undefined) (root.children[focusGroup]?.querySelectorAll('.criteria-row')[focusRow]?.querySelector('select') || add).focus();
      }
      add.onclick=()=>{groups.push([create()]);render(groups.length-1,0);};
      clear.onclick=()=>{groups.length=0;render(-1,0);};
      const address=$('pivotCriteriaAddress'), load=$('pivotLoadCriteria'), feedback=$('pivotLoadStatus');
      $('pivotCriteriaRange').open=false;
      address.value=feedback.textContent='';
      load.disabled=false;
      address.onkeydown=event=>{
        if (event.key==='Enter') {event.preventDefault();load.click();}
      };
      load.onclick=async()=>{
        const input=address.value.trim(), request=generation;
        feedback.textContent='';
        load.disabled=true;
        try {
          const loaded=await readCriteriaCells(input,source.source,r,c,width,version);
          if (!current() || request!==generation || input!==address.value.trim()) return;
          if (loaded.clauses.some(term=>term.query.length>1024))
            throw new Error('Keep pivot filter values within 1,024 characters.');
          let start=0;
          groups.length=0;
          for (const size of loaded.groups) {
            groups.push(loaded.clauses.slice(start,start+size));
            start+=size;
          }
          matchCase.indeterminate=false;
          render();
          const count=loaded.clauses.length;
          feedback.textContent='Loaded '+count+(count===1?' condition.':' conditions.')+' Reload after editing the cells.';
        } catch(e) {
          if (current() && request===generation) feedback.textContent=e.message;
        } finally {
          if (current()) load.disabled=false;
        }
      };
      root.inert=add.disabled=matchCase.disabled=false;
      $('criteriaForm').onsubmit=async event=>{
        event.preventDefault();
        if (!current() || apply.disabled) return;
        cancel();
        root.inert=add.disabled=load.disabled=matchCase.disabled=clear.disabled=apply.disabled=true;
        try {
          const sourceFilter=selection();
          const measures=pivot.measures || [{name:pivot.fields[2],method:pivot.method}];
          const result=await measureReport({...pivot,measures,sourceFilter},source,current);
          if (!result || !current()) return;
          const wire=sourceFilter ? [sourceFilter.sizes.join(','),...sourceFilter.clauses.map(term=>
            [c+term.field,term.operator,term.caseSensitive,term.query].join('\t'))].join('\n') : '';
          const data=enc.encode([pivot.name,wire,result.map(row=>row.join('\t')).join('\n')].join('\0'));
          const {source:target,r:y,c:x,bottom,right}=output;
          const end=y+result.length-1,last=x+result[0].length-1;
          if (end>=MAX_ROW || last>=MAX_COL) throw new Error('The report would extend outside the sheet.');
          const reply=await send('wb_pivot_source_filter',data,source.source,r,c,r+height-1,c+width-1,
            target,y,x,bottom,right,end,last);
          if (reply.result<0) throw new Error(reply.text);
          await refresh();
          criteriaDialog.close();
          scroller.focus();
          say(sourceFilter?'Updated pivot source filter.':'Cleared pivot source filter.');
        } catch(e){error(e);}
        finally {root.inert=add.disabled=load.disabled=matchCase.disabled=apply.disabled=false;clear.disabled=!groups.length;}
      };
      criteriaDialog.showModal();
      render();
    } catch(e){reportError(e);}
  };

  const axesDialog=$('axesDialog');
  $('axesCancel').onclick=()=>axesDialog.close();
  $('editAxes').onclick=async()=>{
    try {
      await finishEdit();
      const version=documentVersion, index=Number($('pivots').value);
      const pivot=effectiveAxes(workbookPivots()[index]), output=reportViews[index];
      if (!output || pivot.singleAxis || info.sheets[output.source].protected)
        throw new Error('Choose an editable two-axis pivot.');
      const input=pivot.sourceOverride || pivot.createdSource || currentLocalRange(pivot.source);
      const measures=pivot.measures || [{name:pivot.fields[2],method:pivot.method}];
      const reserved=new Set([...activePages(pivot).map(page=>page.name),...measures.map(m=>m.name)]);
      const cells=new Map();
      await screenCells(input.source,input.r,input.c,1,input.width,cells,true);
      if (version!==documentVersion || document.querySelector('dialog[open]')) return;
      const names=Array.from({length:input.width},(_,i)=>cells.get(input.r*MAX_COL+input.c+i)?.text);
      const available=names.filter((name,i)=>name && !reserved.has(name) && !/[\r\n\t\0]/.test(name) &&
        names.indexOf(name)===i && names.lastIndexOf(name)===i);
      const original=pivot.multiAxis || {rows:[pivot.fields[0]],columns:[pivot.fields[1]]};
      const axes=[original.rows.slice(),original.columns.slice()];
      if (axes.flat().some(name=>!available.includes(name)) || new Set(axes.flat()).size!==axes.flat().length)
        throw new Error('Each category needs a unique source heading.');
      const sorts=new Map(), totals=new Map(), order=measureOrder(pivot);
      measureSortFields(pivot).forEach((name,i)=>{if (name) sorts.set(name,order[i]);});
      axisSubtotals(pivot).forEach((levels,axis)=>levels.forEach((list,i)=>totals.set(axes[axis][i],list)));
      const panes=[$('axesRows'),$('axesColumns')], add=[$('axesAddRow'),$('axesAddCol')];
      const apply=$('axesApply'), status=$('axesStatus'), fields=$('axesFields');
      $('axesSource').textContent=pivot.title+' · '+measures.map(m=>m.method+' - '+m.name).join(' / ');
      function render(focusAxis,focusLevel) {
        const used=new Set(axes.flat());
        for (const [axis,items] of axes.entries()) {
          const pane=panes[axis], title=axis?'Column':'Row';
          pane.replaceChildren();
          items.forEach((name,i)=>{
            const row=document.createElement('div'), choice=document.createElement('select');
            row.className='axis-field';
            choice.setAttribute('aria-label',title+' field '+(i+1));
            for (const label of available) {
              const option=new Option(label,label);
              option.disabled=label!==name && used.has(label);
              choice.add(option);
            }
            choice.value=name;
            choice.onchange=()=>{items[i]=choice.value;render(axis,i);};
            row.append(choice);
            const action=(text,description,disabled,fn)=>{
              const button=document.createElement('button');
              button.type='button';
              button.textContent=text;
              button.title=description;
              button.setAttribute('aria-label',description);
              button.disabled=disabled;
              button.onclick=fn;
              row.append(button);
            };
            const move=j=>{[items[i],items[j]]=[items[j],items[i]];render(axis,j);};
            action('↑','Move '+name+' up',!i,()=>move(i-1));
            action('↓','Move '+name+' down',i===items.length-1,()=>move(i+1));
            action('×','Remove '+name,items.length===1,()=>{
              items.splice(i,1);
              render(axis,Math.min(i,items.length-1));
            });
            pane.append(row);
          });
          add[axis].disabled=used.size>=available.length;
          add[axis].onclick=()=>{
            const next=available.find(name=>!used.has(name));
            if (next) {items.push(next);render(axis,items.length-1);}
          };
        }
        const lost=[...totals].filter(([name,list])=>list.length && !axes.some(a=>a.slice(0,-1).includes(name)));
        status.classList.remove('error');
        status.textContent=lost.length ? 'Subtotals will be removed for '+lost.map(([name])=>name).join(', ')+'.' :
          axes[0].join(' / ')+' × '+axes[1].join(' / ');
        if (focusAxis!==undefined) panes[focusAxis].querySelectorAll('select')[focusLevel].focus();
      }
      $('axesSwap').onclick=()=>{axes.reverse();render(0,0);};
      const current=()=>version===documentVersion && axesDialog.open;
      fields.inert=apply.disabled=false;
      $('axesForm').onsubmit=async event=>{
        event.preventDefault();
        if (!current() || apply.disabled) return;
        apply.disabled=fields.inert=true;
        try {
          const multiAxis={rows:axes[0],columns:axes[1]};
          const measureSubtotals=axes.map(items=>items.slice(0,-1).map(name=>totals.get(name) || []));
          const measureOrder=measureSortFields({multiAxis}).map(name=>sorts.get(name) || 0);
          const dataAxis=pivot.dataAxis || 'row', across=dataAxis==='column';
          const depth=axes[Number(across)].length, oldDepth=across?original.columns.length:original.rows.length;
          const dataPosition=pivot.dataPosition<oldDepth?Math.min(pivot.dataPosition,depth):depth;
          const settings=['axes',...axes.flatMap(items=>[String(items.length),...items])];
          if (await commitPivotLayout({...pivot,multiAxis,measures,dataAxis,dataPosition,measureOrder,
              measureSubtotals},input,output,current,settings)) {
            axesDialog.close();
            scroller.focus();
            say('Updated pivot layout.');
          }
        } catch(error) {
          status.textContent=error.message;
          status.classList.add('error');
        } finally {fields.inert=apply.disabled=false;}
      };
      render();
      axesDialog.showModal();
    } catch(error) {reportError(error);}
  };

  const pagesDialog=$('pagesDialog');
  $('pagesCancel').onclick=()=>pagesDialog.close();
  pagesDialog.onclose=()=>{if (document.activeElement===$('editPages')) scroller.focus();};
  // Page fields belong to the report under the pointer. The toolbar
  // may still be pointing to another pivot on this worksheet.
  function pivotPageAt(view,row,col) {
    if (!view || !view.framed || row<view.r || row>=view.top-1 || col<view.c || col>view.c+1) return null;
    if (view.showFilter && row===view.r) return col===view.c ? -1 : null;
    return row-view.r-Number(!!view.showFilter);
  }

  function pivotValueAt(view,row,col) {
    return !!view && row>(view.header ?? view.top+view.depth) && col>=view.c+view.levels;
  }

  function openPivotCell(row,col) {
    if (openPageAt(row,col)) return true;
    const view=reportAt(row,col);
    if (editing || !pivotValueAt(view,row,col)) return false;
    if (sel.r!==row || sel.c!==col) select(row,col,false,true);
    $('pivots').value=String(reportViews.indexOf(view));
    $('pivots').onchange();
    $('pivotRecords').click();
    return true;
  }

  function openPageAt(row,col) {
    if (editing || info.sheets[sheet].protected) return false;
    const view=reportAt(row,col);
    const field=pivotPageAt(view,row,col);
    if (field===null) return false;
    $('pivots').value=String(reportViews.indexOf(view));
    $('pivots').onchange();
    editPivotPages(field);
    return true;
  }
  $('editPages').onclick=()=>editPivotPages();
  async function editPivotPages(focusField) {
    try {
      await finishEdit();
      const version=documentVersion,index=Number($('pivots').value);
      const entry=workbookPivots()[index], output=reportViews[index];
      if (!entry || !output || entry.singleAxis || info.sheets[output.source].protected) {
        throw new Error('Choose an editable two-axis report.');
      }
      const pivot=effectiveAxes(entry);
      const source=pivot.sourceOverride || pivot.createdSource || currentLocalRange(pivot.source);
      const cells=new Map();
      await screenCells(source.source,source.r,source.c,1,source.width,cells,true);
      if (version!==documentVersion || document.querySelector('dialog[open]')) return;
      const headings=Array.from({length:source.width},(_,i)=>cells.get(source.r*MAX_COL+source.c+i)?.text);
      const measures=pivot.measures || [{name:pivot.fields[2],method:pivot.method}];
      const busy=new Set([...measureSortFields(pivot),...measures.map(m=>m.name)]);
      const available=headings.filter((name,i)=>name && !busy.has(name) && !/[\r\n\t\0]/.test(name) &&
        headings.indexOf(name)===i && headings.lastIndexOf(name)===i);
      const items=activePages(pivot).map(p=>({...p}));
      if (items.some(p=>!available.includes(p.name))) throw new Error('A page field lost its unique source heading.');
      const list=$('pagesRows'),add=$('pagesAdd'),apply=$('pagesApply'),status=$('pagesStatus');
      const heading=$('pagesHeading');
      heading.checked=!!pivot.showFilter;
      heading.disabled=false;
      $('pagesSource').textContent=pivot.title+' · '+(source.height-1)+' source rows';
      const sourceMask=await pivotSourceMask(pivot,source,()=>version===documentVersion);
      if (version!==documentVersion || document.querySelector('dialog[open]')) return;
      if (sourceMask) $('pagesSource').textContent+=' · source filter active';
      const cache=new Map(), clear=$('pagesClear');
      let generation=0;
      function preview() {
        if (items.some(item=>!cache.has(item.name))) return;
        const total=source.height-1, filters=[];
        for (const {name,selected} of items) {
          if (selected===null) continue;
          const {codes,ids}=cache.get(name);
          filters.push({codes,id:ids.get(selected)});
        }
        let matches=total;
        if (filters.length || sourceMask) {
          matches=0;
          for (let r=0;r<total;r++) {
            if ((!sourceMask || sourceMask[r]) && filters.every(f=>f.codes[r]===f.id)) matches++;
          }
        }
        const none=matches===0 && (filters.length>0 || !!sourceMask);
        clear.disabled=!filters.length;
        apply.disabled=none;
        status.classList.toggle('error',none);
        status.textContent=!available.length?'No spare fields. You can still change the Filter heading.':
          !items.length && !sourceMask?'No filters. All rows are included.':
          matches+' of '+total+' source rows match.'+(none?' Change an item or clear the selections.':'');
      }
      const current=()=>pagesDialog.open && version===documentVersion && add.onclick===append;
      async function choices(name) {
        if (cache.has(name)) return cache.get(name).members;
        const column=source.c+headings.indexOf(name), ids=new Map();
        const codes=new Uint32Array(source.height-1);
        for (let r=source.r+1;r<source.r+source.height;r+=512) {
          if (!current()) return [];
          const block=new Map(), count=Math.min(512,source.r+source.height-r);
          await screenCells(source.source,r,column,count,1,block,true);
          for (let j=0;j<count;j++) {
            const key=pageKey(block.get((r+j)*MAX_COL+column));
            if (!key || /[\r\n\t\0]/.test(key)) continue;
            if (!ids.has(key)) ids.set(key,ids.size+1);
            codes[r+j-source.r-1]=ids.get(key);
          }
        }
        const members=[...ids.keys()].sort(pageOrder);
        if (current() && items.some(item=>item.name===name)) cache.set(name,{members,codes,ids});
        return members;
      }
      function append() {
        const name=available.find(field=>!items.some(item=>item.name===field));
        if (!name) return;
        items.push({name,selected:null});
        render(items.length-1);
      }
      const action=(label,text,fn)=>{
        const button=document.createElement('button');
        button.type='button';
        button.textContent=text;
        button.title=label;
        button.setAttribute('aria-label',label);
        button.onclick=fn;
        return button;
      };
      async function render(focus) {
        const id=++generation;
        for (const name of cache.keys()) if (!items.some(item=>item.name===name)) cache.delete(name);
        clear.disabled=true;
        list.replaceChildren();
        status.classList.remove('error');
        status.textContent=items.length?'Reading page items…':'No filters. All rows are included.';
        apply.disabled=true;
        add.disabled=items.length>=available.length;
        const pending=items.map((item,i)=>{
          const line=document.createElement('div');
          const field=document.createElement('select'),selection=document.createElement('select');
          const left=document.createElement('label'),right=document.createElement('label');
          left.append('Field '+(i+1),field);
          right.append('Item '+(i+1),selection);
          field.replaceChildren(...available.map(name=>{
            const option=new Option(name,name);
            option.disabled=items.some(other=>other!==item && other.name===name);
            return option;
          }));
          field.value=item.name;
          field.onchange=()=>{item.name=field.value;item.selected=null;render(i);};
          selection.disabled=true;
          selection.add(new Option('All items',''));
          selection.onchange=()=>{item.selected=selection.value || null;preview();};
          const actions=document.createElement('span');
          const swap=j=>{[items[i],items[j]]=[items[j],items[i]];render(j);};
          const up=action('Move '+item.name+' up','↑',()=>swap(i-1));
          const down=action('Move '+item.name+' down','↓',()=>swap(i+1));
          up.disabled=!i;
          down.disabled=i===items.length-1;
          actions.append(up,down,action('Remove '+item.name,'×',()=>{
            items.splice(i,1);
            render(Math.min(i,items.length-1));
          }));
          line.append(left,right,actions);
          list.append(line);
          return choices(item.name).then(members=>{
            if (id!==generation || !current()) return;
            for (const value of members) selection.add(new Option(value,value));
            if (item.selected && !members.includes(item.selected)) selection.add(new Option(item.selected+' (missing)',item.selected));
            selection.value=item.selected || '';
            selection.disabled=false;
          });
        });
        if (focus!==undefined) (list.children[focus]?.querySelector('select') || add).focus();
        try {
          await Promise.all(pending);
          if (!current() || id!==generation) return;
          preview();
        } catch(error) {
          if (current() && id===generation) {status.textContent=error.message;status.classList.add('error');}
        }
      }
      clear.onclick=()=>{
        for (const item of items) item.selected=null;
        render(0);
      };
      add.onclick=append;
      $('pagesForm').onsubmit=async event=>{
        event.preventDefault();
        if (!current() || apply.disabled) return;
        list.inert=heading.disabled=clear.disabled=add.disabled=apply.disabled=true;
        try {
          const pageFields=items.map(p=>({...p}));
          const showFilter=heading.checked;
          const result=await measureReport({...pivot,showFilter,measures,pageFields,page:pageFields[0] || null},source,current);
          if (!current() || !result) return;
          const {source:owner,r,c,bottom,right}=output;
          const end=r+result.length-1,last=c+result[0].length-1;
          if (end>=MAX_ROW || last>=MAX_COL) throw new Error('The output would extend outside the sheet.');
          const report=result.map(row=>row.join('\t')).join('\n');
          const payload=[pivot.name,'',showFilter?'show':'hide',...pageFields.flatMap(item=>[item.name,item.selected || '']),report].join('\0');
          const reply=await send('wb_pivot_pages',enc.encode(payload),source.source,source.r,source.c,
            source.r+source.height-1,source.c+source.width-1,owner,r,c,bottom,right,end,last);
          if (reply.result<0) throw new Error(reply.text);
          await refresh();
          pagesDialog.close();
          scroller.focus();
          say('Updated pivot page fields.');
        } catch(error) {
          if (current()) {status.textContent=error.message;status.classList.add('error');}
        } finally {
          list.inert=heading.disabled=false;
          add.disabled=items.length>=available.length;
          clear.disabled=!items.some(item=>item.selected);
          apply.disabled=false;
        }
      };
      pagesDialog.showModal();
      const expected=generation+1;
      await render();
      if (current() && expected===generation && focusField!==undefined) {
        const control=focusField<0 ? heading : list.children[focusField]?.querySelectorAll('select')[1];
        if (control && !control.disabled) control.focus();
      }
    } catch(error) {reportError(error);}
  }

  const measureDialog=$('measureDialog'), measureRows=$('measureRows'), measureAxis=$('measureOrientation');
  $('measureCancel').onclick=()=>measureDialog.close();
  $('editMeasures').onclick=async()=>{
    try {
      await finishEdit();
      const index=Number($('pivots').value), version=documentVersion;
      const pivot=effectiveAxes(workbookPivots()[index]), output=reportViews[index];
      const multiplePages=activePages(pivot).length>1;
      const fixedPages=multiplePages ? activePages(pivot) : [];
      const pageSummary=$('measureActivePages');
      pageSummary.hidden=!multiplePages;
      pageSummary.textContent=fixedPages.map(p=>p.name+' · '+(p.selected ?? 'All items')).join(' / ');
      if (!output || pivot.singleAxis || info.sheets[output.source].protected) {
        throw new Error('Choose an editable two-axis report.');
      }
      const axes=pivot.multiAxis || {rows:[pivot.fields[0]],columns:[pivot.fields[1]]};
      const categories=[...axes.rows,...axes.columns];
      const unsupported=[axes.rows,axes.columns].some(fields=>fields.some((name,i)=>{
        const levels=pivot.fieldSubtotals?.get(name);
        return levels?.length && (i===fields.length-1 || new Set(levels).size!==levels.length || (levels.includes('Auto') && levels.length>1));
      }));
      if (unsupported) {
        throw new Error('Choose a supported group subtotal for each parent category.');
      }
      $('measureBottom').checked=pivot.grandTotals.bottom;
      $('measureRight').checked=pivot.grandTotals.right;
      const readSubtotals=configureSubtotals(pivot,axes);
      const source=pivot.sourceOverride || pivot.createdSource || currentLocalRange(pivot.source);
      const cells=new Map();
      await screenCells(source.source,source.r,source.c,1,source.width,cells,true);
      if (version!==documentVersion) return;
      const headers=Array.from({length:source.width},(_,i)=>cells.get(source.r*MAX_COL+source.c+i)?.text);
      const available=headers.filter((name,i)=>name && !categories.includes(name) && !fixedPages.some(p=>p.name===name) &&
        headers.indexOf(name)===i && headers.lastIndexOf(name)===i && !/[\r\n\t\0]/.test(name));
      if (!available.length) throw new Error('The pivot source needs a value column.');
      const saved=pivot.measures || [{name:pivot.fields[2],method:pivot.method}];
      const distinct=items=>items.every((m,i)=>items.findIndex(other=>
        other.name===m.name && other.method===m.method)===i);
      if (saved.length>8 || saved.some(m=>!available.includes(m.name)) ||
          !distinct(saved)) throw new Error('Choose up to eight different field and calculation pairs.');
      const status=$('measureStatus'), apply=$('measureApply'), add=$('measureAdd');
      const pageField=$('measurePage'), pageItem=$('measureItem');
      const eligible=available.filter(name=>pivot.createdSource || pivot.availableFields?.includes(name));
      if (!multiplePages && pivot.page && !eligible.includes(pivot.page.name)) throw new Error('The page field needs a unique source heading.');
      pageField.replaceChildren(new Option('No page filter',''),...eligible.map(f=>new Option(f,f)));
      pageField.value=multiplePages?'':pivot.page?.name || '';
      $('measurePageLabel').hidden=multiplePages || (available.length<2 && !pivot.page);
      let loading=false, pending=0;
      async function readPage(selected=null) {
        const request=++pending, name=pageField.value;
        const active=()=>request===pending && version===documentVersion && measureDialog.open;
        $('measureItemLabel').hidden=!name;
        pageItem.replaceChildren(new Option('All items',''));
        loading=!!name;
        pageItem.disabled=loading;
        sync();
        if (!name) return;
        try {
          const items=new Set(), column=source.c+headers.indexOf(name);
          for (let r=source.r+1;r<source.r+source.height;r+=512) {
            const data=new Map(), count=Math.min(512,source.r+source.height-r);
            await screenCells(source.source,r,column,count,1,data,true);
            if (!active()) return;
            for (let i=0;i<count;i++) {
              const value=data.get((r+i)*MAX_COL+column);
              const key=pageKey(value);
              if (key && !/[\r\n\t\0]/.test(key)) items.add(key);
            }
          }
          if (selected) items.add(selected);
          for (const label of [...items].sort(pageOrder)) pageItem.add(new Option(label,label));
          pageItem.value=selected || '';
          loading=false;
          pageItem.disabled=false;
          sync();
        } catch(error) {
          if (active()) { status.textContent=error.message;status.classList.add('error'); }
        }
      }
      pageField.onchange=()=>readPage();
      $('measureSource').textContent=pivot.title+' · '+axes.rows.join(' / ')+' × '+axes.columns.join(' / ');
      measureAxis.value=pivot.dataAxis==='column'?'column':'row';
      const placement=$('measurePosition');
      const dimensions=()=>measureAxis.value==='column'?axes.columns:axes.rows;
      const depth=()=>dimensions().length;
      function fillPositions(value) {
        const names=dimensions();
        const options=[new Option('Inside categories','last'),new Option('Before categories','first')];
        for (let index=1;index<names.length;index++) {
          const title=names.length===2 ? 'Between categories' : 'After '+names[index-1];
          options.push(new Option(title,index===1?'middle':String(index)));
        }
        placement.replaceChildren(...options);
        placement.value=value;
        if (placement.selectedIndex<0) placement.value='last';
      }
      const savedPosition=pivot.dataPosition ?? depth();
      fillPositions(savedPosition>=depth()?'last':savedPosition===0?'first':savedPosition===1?'middle':String(savedPosition));
      measureAxis.onchange=()=>fillPositions(placement.value);
      measureRows.replaceChildren();
      const entries=()=>Array.from(measureRows.children, row=>({
        name:row.children[0].value, method:row.children[1].value, view:row.dataset.view, base:row.dataset.base, itemType:row.dataset.itemType, itemName:row.dataset.itemName,
      }));
      const displays=$('measureDisplays');
      $('measureViews').open=saved.some(m=>m.view);
      function syncViews(selected) {
        displays.replaceChildren();
        selected.forEach((entry,i)=>{
          const label=document.createElement('label'), choice=document.createElement('select');
          choice.id='showMeasure'+i;
          const name=(subtotalTitle[entry.method] || entry.method)+' · '+entry.name;
          label.append(name,choice);
          for (const [code,title] of resultDisplays) choice.add(new Option(title,code));
          choice.value=entry.view || '';
          const field=document.createElement('select'), control=document.createElement('label');
          field.id='baseMeasure'+i;
          for (const [title,levels] of [['Rows',axes.rows],['Columns',axes.columns]]) {
            for (const name of levels) field.add(new Option(title+' · '+name,name));
          }
          control.append('Base category',field);
          if (categories.includes(entry.base)) field.value=entry.base;
          const itemKind=document.createElement('select'), itemName=document.createElement('input');
          const compared=document.createElement('label'), named=document.createElement('label');
          itemKind.id='compareItem'+i;
          itemName.id='compareName'+i;
          itemKind.append(new Option('Previous item','previous'),new Option('Next item','next'),new Option('Named item','named'));
          itemKind.value=entry.itemType || 'previous';
          itemName.value=entry.itemName || '';
          itemName.autocomplete='off';
          compared.append('Compare with',itemKind);
          named.append('Item name',itemName);
          const changeView=()=>{
            const data=measureRows.children[i].dataset;
            data.view=choice.value;
            const comparison=choice.value.startsWith('member-');
            control.hidden=choice.value!=='running-total' && !comparison;
            compared.hidden=!comparison;
            named.hidden=!comparison || itemKind.value!=='named';
            data.base=control.hidden?'':field.value;
            data.itemType=compared.hidden?'previous':itemKind.value;
            data.itemName=named.hidden?'':itemName.value;
          };
          choice.onchange=field.onchange=itemKind.onchange=itemName.oninput=changeView;
          changeView();
          displays.append(label,control,compared,named);
        });
      }
      const sortBox=$('measureSortFields'), order=measureOrder(pivot);
      $('measureSorting').open=order.some(Boolean);
      sortBox.replaceChildren();
      const rowSlots=Math.max(2,axes.rows.length);
      const sorts=measureSortFields(pivot).map((name,i)=>{
        if (!name) return null;
        const label=document.createElement('label'), select=document.createElement('select');
        label.append((i<rowSlots?'Rows · ':'Columns · ')+name,select);
        sortBox.append(label);
        select.id='measureSort'+i;
        const choice=order[i];
        if (choice && saved[Math.abs(choice)-1])
          select.dataset.choice=(choice>0?'+':'-')+saved[Math.abs(choice)-1].name;
        return select;
      });
      function syncSort(selected) {
        for (const select of sorts) {
          if (!select) continue;
          const value=select.dataset.choice ?? select.value;
          delete select.dataset.choice;
          select.replaceChildren(new Option('Field order',''));
          // The ODS sort key names a field, not its aggregation.
          const seen=new Set();
          for (const m of selected) {
            if (seen.has(m.name)) continue;
            seen.add(m.name);
            const name=selected.filter(v=>v.name===m.name).length>1 ? m.name+' ('+m.method+')' : m.name;
            select.add(new Option(name+' · low to high','+'+m.name));
            select.add(new Option(name+' · high to low','-'+m.name));
          }
          select.value=value;
          if (select.selectedIndex<0) select.value='';
        }
      }
      function sync() {
        const selected=entries();
        syncViews(selected);
        syncSort(selected);
        const single=selected.length===1;
        measureAxis.disabled=placement.disabled=single;
        const ok=selected.length>0 && distinct(selected);
        const clash=selected.some(m=>m.name===pageField.value);
        apply.disabled=!ok || clash || loading;
        add.disabled=selected.length>=8;
        for (const option of pageField.options) option.disabled=selected.some(m=>m.name===option.value);
        for (const [i,row] of Array.from(measureRows.children).entries()) {
          row.children[0].setAttribute('aria-label','Value field '+(i+1));
          row.children[1].setAttribute('aria-label','Aggregation '+(i+1));
          const [up,down,remove]=row.children[2].children;
          up.disabled=i===0;
          down.disabled=i===selected.length-1;
          remove.disabled=single;
          const item=selected[i];
          const name=selected.filter(v=>v.name===item.name).length>1 ?
            item.method+' - '+item.name+' at position '+(i+1) : item.name;
          up.setAttribute('aria-label','Move '+name+' up');
          down.setAttribute('aria-label','Move '+name+' down');
          remove.setAttribute('aria-label','Remove '+name);
        }
        status.classList.toggle('error',!ok || clash);
        status.textContent=loading ? 'Reading page items…' : clash ? 'Choose a field outside the measures for the page.' : ok ? (single ? 'One measure. Its name appears above the report.' : selected.length+' measures. The report will resize in place.') : 'Use a different calculation when repeating a field.';
      }
      function append(item) {
        const row=document.createElement('div'), field=document.createElement('select');
        const method=document.createElement('select'), remove=document.createElement('button');
        field.replaceChildren(...available.map(name=>new Option(name,name)));
        const used=entries();
        field.value=item?.name || available.find(name=>name!==pageField.value && !used.some(m=>m.name===name))
          || used[0].name;
        method.replaceChildren(...pivotMethods.map(name=>new Option(subtotalTitle[name] || name,name)));
        method.value=item?.method || pivotMethods.find(fn=>!used.some(m=>m.name===field.value && m.method===fn));
        const actions=document.createElement('span');
        const up=document.createElement('button'), down=document.createElement('button');
        for (const [button,text,title] of [[up,'↑','Move up'],[down,'↓','Move down'],[remove,'×','Remove']]) {
          button.type='button';
          button.textContent=text;
          button.title=title;
          actions.append(button);
        }
        function move(direction) {
          const other=direction<0 ? row.previousElementSibling : row.nextElementSibling;
          if (!other) return;
          if (direction<0) measureRows.insertBefore(row,other);
          else measureRows.insertBefore(other,row);
          sync();
          const position=Array.from(measureRows.children).indexOf(row)+1;
          status.textContent=field.value+' moved to position '+position+' of '+measureRows.childElementCount+'. '+status.textContent;
          const button=direction<0 ? up : down;
          (button.disabled ? field : button).focus();
        }
        up.onclick=()=>move(-1);
        down.onclick=()=>move(1);
        remove.onclick=()=>{
          const next=row.nextElementSibling || row.previousElementSibling;
          row.remove();
          sync();
          next.firstElementChild.focus();
        };
        field.onchange=method.onchange=sync;
        row.dataset.view=item?.view || '';
        row.dataset.base=item?.base || '';
        row.dataset.itemType=item?.itemType || 'previous';
        row.dataset.itemName=item?.itemName || '';
        row.append(field,method,actions);
        measureRows.append(row);
      }
      saved.forEach(append);
      if (saved.length===1 && !saved[0].view && !pivot.editedMeasures && available.length-Number(!!pageField.value)>1) append();
      add.onclick=()=>{append();sync();measureRows.lastElementChild.firstElementChild.focus();};
      sync();
      $('measureForm').onsubmit=async event=>{
        event.preventDefault();
        if (apply.disabled || version!==documentVersion) return;
        const measures=entries(), dataAxis=measureAxis.value;
        const page=pageField.value ? {name:pageField.value,selected:pageItem.value || null} : null;
        const current=()=>version===documentVersion && measureDialog.open;
        apply.disabled=true;
        measureRows.inert=measureAxis.disabled=add.disabled=pageField.disabled=pageItem.disabled=true;
        try {
          const subtotals=readSubtotals();
          const sorting=sorts.map(control=>{
            const choice=control?.value;
            if (!choice) return 0;
            const index=measures.findIndex(m=>m.name===choice.slice(1));
            return (choice[0]==='+'?1:-1)*(index+1);
          });
          const dataPosition=placement.value==='first'?0:placement.value==='middle'?1:placement.value==='last'?depth():Number(placement.value);
          const grandTotals={bottom:$('measureBottom').checked,right:$('measureRight').checked};
          const filter=!multiplePages && (page || pivot.page) ? ['page',page?.name || '',page?.selected || ''] : [];
          const updated=await commitPivotLayout({...pivot,measures,dataAxis,dataPosition,page,grandTotals,
            measureSubtotals:subtotals,measureOrder:sorting},source,output,current,filter);
          if (!updated) return;
          measureDialog.close();
          scroller.focus();
          say(measures.length===1?'Updated 1 pivot measure.':'Updated '+measures.length+' pivot measures.');
        } catch (error) {
          status.textContent=error.message;
          status.classList.add('error');
        } finally {
          measureRows.inert=pageField.disabled=pageItem.disabled=false;
          measureAxis.disabled=placement.disabled=entries().length===1;
          add.disabled=entries().length>=8;
          apply.disabled=false;
        }
      };
      measureDialog.showModal();
      readPage(pivot.page?.selected);
      measureAxis.focus();
    } catch (error) { reportError(error); }
  };

  $('refreshPivot').addEventListener('click', async () => {
    try {
      await finishEdit();
      const version = documentVersion;
      const request = refreshRequest;
      const pivot = workbookPivots()[Number($('pivots').value)];
      if (!pivot) return;
      const { source, r, c, height, width } = pivot.sourceOverride || pivot.createdSource || currentLocalRange(pivot.source);
      const range = { r1: r, c1: c, r2: r + height - 1, c2: c + width - 1 };
      const edited = info.resizedPivots?.find(([name]) => name === pivot.name);
      let outputRange = pivot.target && (edited ? {
        source: edited[1], r: edited[2], c: edited[3],
        height: edited[4] - edited[2] + 1, width: edited[5] - edited[3] + 1,
      } : currentLocalRange(pivot.target));
      if (outputRange && (info.sheets[outputRange.source].protected ||
        (source === outputRange.source && r < outputRange.r + outputRange.height && outputRange.r < r + height
          && c < outputRange.c + outputRange.width && outputRange.c < c + width))) {
        outputRange = null;
      }
      if (pivot.singleAxis) {
        await refreshNativeSingleAxisPivot(pivot, { source, r, c, height, width }, outputRange,
          () => version === documentVersion && request === refreshRequest);
        return;
      }
      if (pivot.fieldLimits?.size || pivot.fieldMembers?.size || pivot.sourceFilter || deepPivot(pivot) || activePages(pivot).length>1) {
        if (!outputRange) throw new Error('The saved pivot needs an editable output range.');
        const measures=pivot.measures || [{name:pivot.fields[2],method:pivot.method}];
        await refreshNestedMeasures({...effectiveAxes(pivot),measures},{source,r,c,height,width},outputRange,
          ()=>version===documentVersion && request===refreshRequest);
        return;
      }
      if (pivot.measures) {
        await refreshNativePivotMeasures(pivot, { source, r, c, height, width }, outputRange,
          () => version === documentVersion && request === refreshRequest);
        return;
      }
      const method = pivotMethods[edited?.[6]] || pivot.method;
      const fields = edited?.[7] || pivot.fields;
      const second = edited?.[9];
      const multiAxis = second ? (second.some(Boolean) ? {
        rows: [fields[0], second[0]].filter(Boolean), columns: [fields[1], second[1]].filter(Boolean),
      } : null) : pivot.multiAxis;
      const selectedPage = edited?.[8];
      const page = selectedPage ? (selectedPage[1] ? { name: selectedPage[1], selected: selectedPage[0] } : null) : pivot.page;
      const grandTotals = { ...pivot.grandTotals };
      const changedTotals = info.pivotTotals?.find(([name]) => name === pivot.name);
      if (changedTotals) {
        grandTotals.bottom = changedTotals[1];
        grandTotals.right = changedTotals[2];
      }
      if (outputRange && grandTotals.right) {
        const { header, cell } = await readPivotHead(outputRange, fields[0]);
        if (header !== undefined) {
          const firstHeading = header - (multiAxis?.columns.length ?? 1) + 1;
          grandTotals.rightLabel = cell(firstHeading, outputRange.c + outputRange.width - 1);
        }
      }
      if (outputRange && grandTotals.bottom) {
        const labels = new Map(), bottom = outputRange.r + outputRange.height - 1;
        await screenCells(outputRange.source, bottom, outputRange.c, 1, 1, labels);
        grandTotals.bottomLabel = labels.get(bottom * MAX_COL + outputRange.c)?.text;
      }
      if (version !== documentVersion) return;
      await analyse({ ...pivot, method, fields, page, multiAxis, sourceSheet: source, range, outputRange, grandTotals });
    } catch (error) {
      reportError(error);
    }
  });
  $('mergeCells').onclick = async () => {
    await finishEdit();
    const current = mergeAt(sel.r,sel.c);
    const { r1,c1,r2,c2 } = box();
    const row = current?.r ?? r1, col = current?.c ?? c1;
    const result = await call('wb_merge',sheet,row,col,current ? row : r2,current ? col : c2,Number(!current));
    if (result.result < 0) { say(result.text,true); scroller.focus(); return; }
    sel = { r:row, c:col, r2:row, c2:col };
    await refresh();
    say(current ? 'Unmerged cells.' : 'Merged cells.');
    scroller.focus();
  };
  $('freeze').onclick = async () => {
    await finishEdit();
    const { r, c } = sel;
    if (r === 0 && c === 0) return say('Select B2 to freeze row 1 and column A, A2 for row 1, or B1 for column A.', true);
    if (rowOffset(r) + headH > scroller.clientHeight - 30 || columnEdges[c] + headW > scroller.clientWidth - 40) {
      return say('Choose a cell nearer the top left so the scrolling area remains visible.', true);
    }
    await run('Froze ' + r + ' rows and ' + c + ' columns', () => call('wb_freeze', sheet, r, c));
    scroller.focus();
  };
  $('unfreeze').onclick = async () => {
    await run('Unfroze panes', () => call('wb_freeze', sheet, 0, 0));
    scroller.focus();
  };

  $('new').addEventListener('click', async () => {
    if (!await allowReplacement('Creating a new workbook')) return;
    await replaceDocument(async current=>{
      await call('wb_new');
      if (current!==documentVersion) return;
      display=null;
      await reset('Untitled.ods');
      say('New workbook.');
    });
  });
  $('editTemplate').onclick=()=>$('templateInput').click();
  $('templateInput').onchange=event=>{
    const file=event.target.files[0];
    event.target.value='';
    if(!file)return;
    if(!/\.ots$/i.test(file.name))return say('Choose an OTS spreadsheet template.',true);
    openFile(file,true,false,false,true).catch(reportError);
  };
  $('open').addEventListener('click', () => $('file').click());
  $('downloadSource').onclick=()=>{
    if (!readOnlyFile) return;
    const link=document.createElement('a');
    link.download=readOnlyFile.name.replace(/\.(ods|ots|xlsx)$/i,'-original.$1');
    link.href=URL.createObjectURL(readOnlyFile);
    link.click();
    setTimeout(()=>URL.revokeObjectURL(link.href),30000);
    say('Original file sent to Downloads as '+link.download+'. This workbook is still read-only.');
  };
  $('editCopy').onclick=async()=>{
    if (!readOnlyFile || document.body.inert) return;
    // Work from the loaded snapshot, even when the source has changed
    // outside Calc. No writable destination belongs to this copy.
    const name=readOnlyFile.name.replace(/\.(ods|ots|xlsx)$/i,'')+'-copy.ods';
    await replaceDocument(async version=>{
      setReadOnly(null);
      rememberSource(null);
      fileHandle=null;
      fileName=name;
      savedRevision=null;
      downloadedRevision=null;
      updateLeaveWarning();
      await refresh();
      if (version===documentVersion) say('Editing '+name+'. Save to keep the new workbook.');
    });
    scroller.focus();
  };
  $('openReadOnly').onclick=()=>$('readOnlyInput').click();
  $('readOnlyInput').onchange=event=>{
    const file=event.target.files[0];
    event.target.value='';
    if (file) openFile(file,true,false,true);
  };
  $('file').addEventListener('change', e => { const f = e.target.files[0]; e.target.value = ''; if (f) openFile(f,true); });
  $('save').addEventListener('click', () => save());
  $('saveAs').addEventListener('click', () => save(true));
  $('recalculate').addEventListener('click', () => recalculate(true));
  $('undo').addEventListener('click', () => { step(false); scroller.focus(); });
  $('redo').addEventListener('click', () => { step(true); scroller.focus(); });
  $('sortAsc').addEventListener('click', () => { sort(true); scroller.focus(); });
  $('sortDesc').addEventListener('click', () => { sort(false); scroller.focus(); });
  const fillDialog=$('fillDialog');
  async function fillSelectedSheets() {
    await finishEdit();
    if (editing || markedSheets.size<2) return;
    const form=$('fillTabsForm'), dialog=$('fillTabsDialog'), submit=$('fillTabsApply');
    const version=documentVersion, source=sheet, b=box();
    const targets=Array.from(markedSheets).filter(i=>i!==source).sort((a,b)=>a-b);
    const at=(row,col)=>colName(col)+(row+1);
    const range=at(b.r1,b.c1)+(b.r1===b.r2 && b.c1===b.c2?'':':'+at(b.r2,b.c2));
    form.reset();
    $('fillTabsIssue').textContent='';
    $('fillTabsSource').textContent='Copy '+range+' from '+info.sheets[source].name+'.';
    $('fillTabsList').replaceChildren(...targets.map(i=>{
      const item=document.createElement('li');
      item.textContent=info.sheets[i].name;
      return item;
    }));
    $('fillTabsCancel').onclick=()=>dialog.close();
    form.onsubmit=async event=>{
      event.preventDefault();
      if (submit.disabled || version!==documentVersion || source!==sheet) return;
      submit.disabled=true;
      try {
        const result=await send('wb_fill_sheets',enc.encode(targets.join(',')),source,b.r1,b.c1,b.r2,b.c2,
          Number($('fillTabsType').value==='values'),Number($('fillTabsSkip').checked));
        if (version!==documentVersion) return;
        if (result.result<0) { $('fillTabsIssue').textContent=result.text; return; }
        dialog.close();
        await refresh();
        scroller.focus();
        say('Filled '+range+' on '+targets.length+(targets.length===1?' other sheet.':' other sheets.'));
      } finally { submit.disabled=false; }
    };
    dialog.showModal();
    $('fillTabsType').focus();
  }
  $('fillTabs').onclick=fillSelectedSheets;
  $('fillTabsMenu').onclick=()=>{
    fillDialog.close();
    if (markedSheets.size>1) fillSelectedSheets();
    else $('selectTabs').click();
  };
  const seriesDialog=$('seriesDialog');
  let seriesTarget=null;
  const nameCycles=[
    'Sun Mon Tue Wed Thu Fri Sat',
    'Sunday Monday Tuesday Wednesday Thursday Friday Saturday',
    'Jan Feb Mar Apr May Jun Jul Aug Sep Oct Nov Dec',
    'January February March April May June July August September October November December'
  ].map(line=>line.split(' '));
  for (const name of new Set(nameCycles.flat())) $('seriesNames').append(new Option(name,name));
  function seriesList(name) {
    return nameCycles.find(list=>list.some(x=>x.toLowerCase()===name.toLowerCase()));
  }
  function fillNames(count) {
    const first=$('seriesName').value.trim(), list=seriesList(first);
    if (!list) return {error:'Start with a day or month in English, such as Saturday or Jan.'};
    const start=list.findIndex(x=>x.toLowerCase()===first.toLowerCase());
    const sign=['up','left'].includes($('seriesDirection').value)?-1:1;
    return {values:Array.from({length:count},(_,i)=>i ?
      list[(start+sign*(i%list.length)+list.length)%list.length] : first)};
  }
  function calendarSeries(count,step) {
    const first=$('seriesFrom').valueAsNumber, end=$('seriesUntil').valueAsNumber;
    if (!Number.isFinite(first) || !$('seriesUntil').validity.valid)
      return {error:'Choose a start date and an optional end date.'};
    if (!Number.isSafeInteger(step)) return {error:'Enter a whole number for the date increment.'};
    const unit=$('seriesUnit').value, values=[], date=new Date(first);
    const anchor=date.getUTCDate();
    for (let i=0;i<count;i++) {
      if (i) {
        if (unit==='year') date.setUTCFullYear(date.getUTCFullYear()+step);
        else if (unit==='month') {
          // Clamp short months without losing the original day for March.
          date.setUTCMonth(date.getUTCMonth()+step+1,0);
          date.setUTCDate(Math.min(anchor,date.getUTCDate()));
        } else {
          date.setUTCDate(date.getUTCDate()+step);
          if (step && unit==='weekday') {
            // Calc adds the interval first and skips a weekend landing.
            while ([0,6].includes(date.getUTCDay())) date.setUTCDate(date.getUTCDate()+Math.sign(step));
          }
        }
      }
      if (i && (step<0 ? date.getTime()<end : date.getTime()>end)) break;
      if (!Number.isFinite(date.getTime()) || date.getUTCFullYear()<1000 || date.getUTCFullYear()>9999)
        return {error:'Use dates between 1000 and 9999.'};
      values.push(date.toISOString().slice(0,10));
    }
    return {values};
  }
  function seriesValues() {
    const {count}=seriesTarget;
    const start=$('seriesStart').valueAsNumber, step=$('seriesStep').valueAsNumber;
    if ($('seriesType').value==='list') return fillNames(count);
    if ($('seriesType').value==='date') return calendarSeries(count,step);
    const end=$('seriesEnd').valueAsNumber;
    if (!Number.isFinite(start) || !Number.isFinite(step) || !$('seriesEnd').validity.valid)
      return {error:'Enter a numeric start and increment.'};
    const values=[];
    const growth=$('seriesType').value==='growth';
    let n=start;
    for (let i=0;i<count;i++) {
      if (i) n=growth ? n*step : start+i*step;
      if (i && (step<0 ? n<end : n>end)) break;
      if (!Number.isFinite(n)) return {error:'The series exceeds the numeric limit.'};
      values.push(String(n));
    }
    return {values};
  }
  function previewSeries() {
    const dates=$('seriesType').value==='date', names=$('seriesType').value==='list';
    const visible={Start:!dates&&!names, End:!dates&&!names, Step:!names,
      Unit:dates, From:dates, Until:dates, Name:names};
    for (const [name,shown] of Object.entries(visible)) {
      const field=$('series'+name);
      field.disabled=field.parentElement.hidden=!shown;
    }
    $('seriesStepLabel').textContent=$('seriesType').value==='growth'?'Multiplier':'Increment';
    const {values,error}=seriesValues();
    $('seriesApply').disabled=!!error;
    const extra=error ? 0 : seriesTarget.count-values.length;
    $('seriesPreview').textContent=error || (values.slice(0,4).join(', ')+(values.length>4?' …':'')+
      ' · '+values.length+' to fill'+(extra?' · '+extra+' remaining cells will be cleared.':''));
  }
  $('seriesForm').oninput=previewSeries;
  $('fillSeries').onclick=async()=>{
    const b=box(), owner=sheet, version=documentVersion, request=activeRequest;
    fillDialog.close();
    const vertical=b.c1===b.c2, count=vertical ? b.r2-b.r1+1 : b.c2-b.c1+1;
    if ((!vertical && b.r1!==b.r2) || count<2 || count>100000)
      return say('Select 2 to 100,000 cells in one row or column.',true);
    for (let i=0;i<count;i++) {
      const r=b.r1+(vertical?i:0), c=b.c1+(vertical?0:i);
      if (!rowHeight(r) || !W(c) || mergeAt(r,c))
        return say('Choose visible, unmerged cells for a series.',true);
    }
    const current=()=>sheet===owner && version===documentVersion && request===activeRequest && !editing;
    const {text}=await call('wb_input',owner,b.r1,b.c1);
    if (!current()) return;
    seriesTarget={b,owner,count,vertical,current};
    $('seriesRange').textContent=nameBox.value+' · This replaces the selected cells.';
    for (const option of $('seriesDirection').options)
      option.disabled=vertical!==['up','down'].includes(option.value);
    $('seriesDirection').value=vertical?'down':'right';
    $('seriesStart').value=text.trim() && Number.isFinite(Number(text))?String(Number(text)):'1';
    $('seriesType').value='linear';
    $('seriesName').value=seriesList(text)?text:'';
    if ($('seriesName').value) $('seriesType').value='list';
    $('seriesFrom').value=/^\d{4}-\d{2}-\d{2}$/.test(text)?text:'';
    $('seriesUntil').value='';
    $('seriesUnit').value='day';
    if ($('seriesFrom').value) $('seriesType').value='date';
    $('seriesStep').value='1';
    $('seriesEnd').value='';
    previewSeries();
    seriesDialog.showModal();
    if ($('seriesType').value==='list') $('seriesName').focus();
    else if ($('seriesType').value==='date') $('seriesFrom').focus();
    else {
      $('seriesStart').focus();
      $('seriesStart').select();
    }
  };
  $('seriesCancel').onclick=()=>seriesDialog.close();
  $('seriesForm').onsubmit=async event=>{
    event.preventDefault();
    const {b,owner,count,vertical,current}=seriesTarget;
    const {values,error}=seriesValues();
    if (error) return previewSeries();
    // Calc clears the remainder when the end value is reached.
    while (values.length<count) values.push('');
    if (['up','left'].includes($('seriesDirection').value)) values.reverse();
    const text=values.join(vertical?'\n':'\t');
    seriesDialog.close();
    scroller.focus();
    if (!current() || !await validateTransfer(text,text.split('\n'),b,null,null,null,'Fill') || !current()) return;
    await run('Filled series',()=>send('wb_paste_exact',enc.encode(text),owner,b.r1,b.c1));
  };

  $('fillDirections').onclick=async()=>{
    await finishEdit();
    if (editing) return;
    const b=box();
    $('fillUp').disabled=b.r1===b.r2;
    $('fillLeft').disabled=b.c1===b.c2;
    $('fillForward').disabled=b.r2===0;
    $('fillRight').disabled=b.c2===0;
    $('fillTabsMenu').textContent=markedSheets.size>1?'Fill sheets…':'Select sheets to fill…';
    $('fillInfo').textContent=nameBox.value+' · Fill up copies the bottom row. Fill left copies the rightmost column. Include both the source and destination in the selection.';
    fillDialog.showModal();
  };
  for (const [id,right,reverse] of [['fillUp',false,true],['fillLeft',true,true],
      ['fillForward',false,false],['fillRight',true,false]]) {
    $(id).onclick=()=>{
      fillDialog.close();
      scroller.focus();
      fill(right,reverse);
    };
  }
  $('fillDown').addEventListener('click', () => { fill(false); scroller.focus(); });
  const shiftDialog = $('shiftDialog'), shiftDirection = $('shiftDirection');
  $('shiftClose').onclick = () => shiftDialog.close();
  $('shiftCells').onclick = async () => {
    await finishEdit();
    const { r1,c1,r2,c2 } = box(), owner = sheet, version = documentVersion;
    const used = info.sheets[owner], issue = $('shiftIssue'), apply = $('shiftApply');
    $('shiftRange').textContent = 'Selection: ' + traceAddress([owner,r1,c1,r2,c2]);
    shiftDirection.value = 'down';
    shiftDirection.onchange = () => {
      const dir = shiftDirection.value;
      const vertical = dir === 'down' || dir === 'up', insert = dir === 'down' || dir === 'right';
      apply.textContent = insert ? 'Insert cells' : 'Delete cells';
      apply.disabled = used.protected;
      issue.textContent = used.protected ? 'This worksheet is protected.' : '';
      const band = vertical ? 'columns ' + colName(c1) + '–' + colName(c2) : 'rows ' + (r1+1) + '–' + (r2+1);
      $('shiftPreview').textContent = (insert ? 'Make room for the selection.' : 'Remove the selected contents.') +
        ' Move cells ' + dir + ' only within ' + band + '.';
    };
    shiftDirection.onchange();
    $('shiftForm').onsubmit = async event => {
      event.preventDefault();
      if (apply.disabled || owner !== sheet || version !== documentVersion) return;
      const dir = shiftDirection.value;
      const vertical = dir === 'down' || dir === 'up', insert = dir === 'down' || dir === 'right';
      // The worker checks the populated extent of the affected strip.
      // Merges and reports can extend past data, so intersect their full
      // rectangles here without walking a million empty cells.
      const bottom=vertical?MAX_ROW-1:r2, last=vertical?c2:MAX_COL-1;
      if ((r2-r1+1)*(c2-c1+1)>100000) {
        issue.textContent = 'Choose a smaller shift. Up to 100,000 cells can move at once.';
        return;
      }
      const overlap=merges.find(m=>m.r<=bottom && m.c<=last && m.re+m.down-1>r1 && m.ce+m.across-1>c1);
      if (overlap) {
        issue.textContent = 'The shift crosses a merge at ' + cellLabel(overlap.r,overlap.c) + '.';
        return;
      }
      for (const pivot of display?.pivots || []) {
        for (const address of [pivot.source,pivot.target]) {
          if (!address) continue;
          let span;
          try { span = currentLocalRange(address); } catch { continue; }
          if (span.source===owner && span.r<=bottom && span.c<=last && span.r+span.height>r1 && span.c+span.width>c1) {
            issue.textContent = 'The shift crosses a pivot table or its source.';
            return;
          }
        }
      }
      apply.disabled = true;
      try {
        const result = await call('wb_shift_cells',owner,r1,c1,r2,c2,Number(vertical),Number(insert));
        if (result.result<0) { issue.textContent=result.text; return; }
        if (owner!==sheet || version!==documentVersion) return;
        await refresh();
        shiftDialog.close();
        select(r1,c1,false,true);
        scroller.focus();
        say((insert?'Inserted':'Deleted') + ' cells and shifted ' + dir + '.');
      } finally { apply.disabled=false; }
    };
    shiftDialog.showModal();
    shiftDirection.focus();
  };
  for (const [id, rows, insert] of [['insRow', 1, 1], ['delRow', 1, 0], ['insCol', 0, 1], ['delCol', 0, 0]]) {
    $(id).addEventListener('click', () => {
      const b = box(), at = rows ? b.r1 : b.c1, n = (rows ? b.r2 - b.r1 : b.c2 - b.c1) + 1;
      const what = `${int(n)} ${rows ? 'row' : 'column'}${n === 1 ? '' : 's'}`;
      if (n > 10000) { say(`That is ${what}. Select fewer; nothing was changed.`, true); return; }
      run(`${insert ? 'Inserted' : 'Deleted'} ${what}`, () => call('wb_lines', sheet, rows, at, n, insert));
      scroller.focus();
    });
  }
  $('demo').addEventListener('click', async () => {
    if (!await allowReplacement('Building demo data')) return;
    const rows = +$('demoRows').value;
    say('Building\u2026');
    replaceDocument(async version => {
      const t0 = performance.now();
      const { result: formulas } = await call('wb_demo', rows);
      if (version !== documentVersion) return;
      const took = performance.now() - t0;
      display = null;
      await reset('Orders demo.ods');
      say(`Built ${int(rows)} orders with ${int(formulas)} formulas in ${ms(took)}. Change a quantity in column B: every running total below it recalculates.`);
    });
  });

  window.addEventListener('dragover', e => { e.preventDefault(); document.body.classList.add('dragover'); });
  window.addEventListener('dragleave', () => document.body.classList.remove('dragover'));
  window.addEventListener('drop', e => {
    e.preventDefault();
    document.body.classList.remove('dragover');
    if (document.querySelector('dialog[open]') || document.body.inert) return;
    const f = e.dataTransfer.files[0];
    if (f) openFile(f,true);
  });
  new ResizeObserver(() => { if (info) layout(); }).observe(scroller);

  await refresh();
  scroller.focus();
  say('Ready. Type in a cell, open a workbook or CSV, or build the demo sheet.');
})();
