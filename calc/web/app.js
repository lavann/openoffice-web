'use strict';
(async function () {
  const ROW_H = 22, COL_W = 104, HEAD_H = 24, MAX_ROW = 1048576, MAX_COL = 1024, MAX_SCROLL = 8e6;
  const FONT = '13px system-ui, "Segoe UI", sans-serif';
  const MIME = 'application/vnd.oasis.opendocument.spreadsheet';
  const $ = id => document.getElementById(id);
  const scroller = $('scroller'), spacer = $('spacer'), canvas = $('grid'), ctx = canvas.getContext('2d');
  const editor = $('editor'), fbar = $('formula'), nameBox = $('name'), msg = $('msg'), agg = $('agg'), tabs = $('tabs');
  const enc = new TextEncoder(), dec = new TextDecoder();
  const clamp = (v, lo, hi) => Math.max(lo, Math.min(hi, v));
  const int = n => Number(n).toLocaleString('en-GB');
  const ms = t => (t < 10 ? t.toFixed(1) : Math.round(t).toLocaleString('en-GB')) + ' ms';

  function say(text, isError) {
    msg.textContent = text;
    msg.classList.toggle('error', !!isError);
  }

  let wasm;
  try {
    const binary = Uint8Array.from(atob(WASM_B64), c => c.charCodeAt(0));
    wasm = (await WebAssembly.instantiate(binary, {})).instance.exports;
  } catch (e) {
    say('This browser could not start the WebAssembly engine: ' + e.message, true);
    return;
  }

  const outBytes = () => new Uint8Array(wasm.memory.buffer, wasm.out_ptr(), wasm.out_len());
  const outText = () => dec.decode(outBytes());
  function withBytes(bytes, fn) {
    const p = wasm.calc_alloc(bytes.length);
    new Uint8Array(wasm.memory.buffer, p, bytes.length).set(bytes);
    try { return fn(p, bytes.length); } finally { wasm.calc_free(p, bytes.length); }
  }
  const withText = (text, fn) => withBytes(enc.encode(text), fn);
  function clock() {
    const d = new Date();
    wasm.wb_now(d.getTime() - d.getTimezoneOffset() * 60000);
  }

  let sheet = 0, top = 0, left = 0, info = null, fileName = 'Untitled.ods', fileHandle = null;
  let sel = { r: 0, c: 0, r2: 0, c2: 0 };
  let editing = false, editCell = null, editInitial = '', dragging = false, drawQueued = false;
  let headW = 46, rowScale = 1;
  // Column widths the user has dragged, per sheet; not saved with the file.
  const widths = new Map();
  let resizing = null, clip = null;
  let display = null, ops = [], merges = [], freezeRows = 0, freezeCols = 0;
  const columnEdges = new Float64Array(MAX_COL + 1);
  let widthSheet = -1;

  // Read original coordinates for formatting after an insert/delete. Inserted rows inherit
  // from above, while column widths inherit from the column being pushed to the right.
  function originalIndex(index, rows, useLeft = rows) {
    for (let i = ops.length - 1; i >= 0; i--) {
      const [, axis, at, count, insert] = ops[i];
      if (axis !== rows || index < at) continue;
      if (!insert) index += count;
      else if (index >= at + count) index -= count;
      else if (useLeft) index = at - 1;
      if (index < 0) return -1;
    }
    return index;
  }

  function mapSpan(start, end, rows) {
    for (const [, axis, at, count, insert] of ops) {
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

  function updateDisplay() {
    const next = info.lineOps.filter(op => op[0] === sheet);
    if (widthSheet === sheet && JSON.stringify(next) === JSON.stringify(ops)) return;
    ops = next;
    const frozen = display?.frozen(sheet);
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
    updateWidths();
  }

  function updateWidths() {
    widthSheet = sheet;
    for (let c = 0; c < MAX_COL; c++) {
      const saved = display?.widthAt(sheet, originalIndex(c, false));
      columnEdges[c + 1] = columnEdges[c] + (widths.get(sheet + ':' + c) ?? saved ?? COL_W);
    }
  }

  const W = c => columnEdges[c + 1] - columnEdges[c];
  const pinX = () => headW + columnEdges[freezeCols];
  const pinY = () => HEAD_H + freezeRows * ROW_H;
  const firstCol = () => freezeCols + left;
  const firstRow = () => freezeRows + top;
  const colX = c => c < freezeCols
    ? headW + columnEdges[c]
    : pinX() + columnEdges[c] - columnEdges[firstCol()];
  const rowY = r => r < freezeRows ? HEAD_H + r * ROW_H : pinY() + (r - firstRow()) * ROW_H;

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
  const rowAt = y => Math.min(MAX_ROW - 1, y < pinY()
    ? Math.max(0, Math.floor((y - HEAD_H) / ROW_H))
    : firstRow() + Math.floor((y - pinY()) / ROW_H));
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
  const fullRows = () => Math.max(1, Math.floor((scroller.clientHeight - pinY()) / ROW_H));
  const fullCols = () => {
    let n = 0;
    for (let c = firstCol(); c < MAX_COL && colX(c) + W(c) <= scroller.clientWidth; c++) n++;
    return Math.max(1, n);
  };

  function refresh() {
    wasm.wb_info();
    info = JSON.parse(outText());
    if (sheet >= info.sheets.length) sheet = 0;
    updateDisplay();
    tabs.replaceChildren();
    info.sheets.forEach((s, i) => {
      const b = document.createElement('button');
      b.type = 'button';
      b.textContent = s.name + (s.protected ? ' (protected)' : '');
      if (i === sheet) b.className = 'active';
      b.addEventListener('click', () => { finishEdit(); sheet = i; top = left = 0; sel = { r: 0, c: 0, r2: 0, c2: 0 }; refresh(); });
      tabs.append(b);
    });
    const add = document.createElement('button');
    add.type = 'button';
    add.textContent = '+';
    add.title = 'Add a sheet';
    add.addEventListener('click', () => { finishEdit(); const i = wasm.wb_add_sheet(); if (i >= 0) { sheet = i; top = left = 0; sel = { r: 0, c: 0, r2: 0, c2: 0 }; } refresh(); });
    tabs.append(add);
    $('undo').disabled = !info.undo;
    $('redo').disabled = !info.redo;
    layout();
    showActive();
  }

  // Sizes the scroll area to the used range plus some room, scaling when it would be too tall.
  function layout() {
    const used = info.sheets[sheet];
    const rows = Math.min(MAX_ROW, Math.max(used.rows, Math.min(sel.r, sel.r2), firstRow()) + fullRows() + 300);
    rowScale = Math.max(1, rows * ROW_H / MAX_SCROLL);
    spacer.style.height = (HEAD_H + rows * ROW_H / rowScale) + 'px';
    const cols = Math.min(MAX_COL, Math.max(used.cols, Math.min(sel.c, sel.c2), firstCol()) + fullCols() + 20);
    spacer.style.width = (headW + columnEdges[cols]) + 'px';
    scroller.scrollTop = Math.round(top * ROW_H / rowScale);
    scroller.scrollLeft = scrollX();
    requestDraw();
  }

  scroller.addEventListener('scroll', () => {
    // Ignore the echo of a position we set ourselves, so rounding cannot move the view.
    const y = Math.round(top * ROW_H / rowScale), x = Math.round(scrollX());
    if (Math.abs(scroller.scrollTop - y) >= 1) top = clamp(Math.floor(scroller.scrollTop * rowScale / ROW_H), 0, MAX_ROW - 1 - freezeRows);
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
      else if (r >= firstRow() + fullRows()) top = r - freezeRows - fullRows() + 1;
    }
    if (c >= freezeCols) {
      if (c < firstCol()) left = c - freezeCols;
      else while (firstCol() < c && colX(c) + W(c) > scroller.clientWidth) left++;
    }
    layout();
  }

  function requestDraw() {
    if (!drawQueued) { drawQueued = true; requestAnimationFrame(draw); }
  }

  function screenCells(sheet, row, col, rows, cols, result) {
    if (rows <= 0 || cols <= 0) return;
    wasm.wb_screen(sheet, row, col, rows, cols);
    for (const line of outText().split('\n')) {
      if (!line) continue;
      const [r, c, kind, raw, origin, text] = line.split('\t');
      result.set(+r * MAX_COL + +c, { kind, raw, origin, text });
    }
  }

  function styleAt(r, c, cell) {
    if (!display || cell?.origin === '-') return {};
    if (cell?.origin) {
      const key = Number(cell.origin);
      return display.styleAt(Math.floor(key / 2 ** 32), key % MAX_ROW, Math.floor(key / MAX_ROW) % 4096);
    }
    return display.styleAt(sheet, originalIndex(r, true), originalIndex(c, false, true));
  }

  function clipRect(x, y, w, h) {
    ctx.beginPath();
    ctx.rect(x, y, w, h);
    ctx.clip();
  }

  function paintCell(x, y, cw, ch, appearance, cell, shaded, active) {
    ctx.fillStyle = appearance.background && appearance.background !== 'transparent' ? appearance.background : '#fff';
    ctx.fillRect(x, y, cw, ch);
    if (shaded) {
      ctx.fillStyle = 'rgba(26,115,232,0.10)';
      ctx.fillRect(x, y, cw, ch);
    }
    ctx.lineWidth = active ? 2 : 1;
    ctx.strokeStyle = active ? '#1a73e8' : '#e4e4e4';
    ctx.strokeRect(x + (active ? 1 : 0.5), y + (active ? 1 : 0.5), cw - (active ? 1 : 0), ch - (active ? 1 : 0));
    if (!cell || cw <= 2 || ch <= 2) return;

    const { kind, raw, text } = cell;
    const formatted = display?.formatted(appearance, raw, kind, text, info.nullDate);
    let shown = formatted?.text ?? text;
    if (!shown) return;
    ctx.save();
    clipRect(x + 1, y + 1, cw - 2, ch - 2);
    ctx.font = FONT;
    if (appearance.family || appearance.size || appearance.weight || appearance.slant) {
      const family = appearance.family ? appearance.family + ', system-ui, sans-serif' : 'system-ui, sans-serif';
      ctx.font = `${appearance.slant || 'normal'} ${appearance.weight || 'normal'} ${appearance.size || 13}px ${family}`;
    }
    ctx.fillStyle = formatted?.foreground || appearance.foreground || (kind === 'e' ? '#b3261e' : '#1f1f1f');
    ctx.textBaseline = 'middle';
    const align = appearance.align || (kind === 'n' ? 'right' : kind === 't' ? 'left' : 'center');
    ctx.textAlign = align;
    if (kind === 'n' && ctx.measureText(shown).width > cw - 8) shown = '###';
    const tx = align === 'left' ? x + 5 : align === 'right' ? x + cw - 5 : x + cw / 2;
    const ty = y + ch / 2 + 1;
    ctx.fillText(shown, tx, ty);
    if (appearance.underline || appearance.strike) {
      const length = ctx.measureText(shown).width;
      const start = align === 'left' ? tx : align === 'right' ? tx - length : tx - length / 2;
      if (appearance.underline) ctx.fillRect(start, ty + (appearance.size || 13) * 0.33, length, 1);
      if (appearance.strike) ctx.fillRect(start, ty, length, 1);
    }
    ctx.restore();
  }

  function draw() {
    drawQueued = false;
    const dpr = window.devicePixelRatio || 1, w = scroller.clientWidth, h = scroller.clientHeight;
    if (canvas.width !== Math.round(w * dpr) || canvas.height !== Math.round(h * dpr)) {
      canvas.width = Math.round(w * dpr);
      canvas.height = Math.round(h * dpr);
      canvas.style.width = w + 'px';
      canvas.style.height = h + 'px';
    }
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    const visibleRows = Math.max(0, Math.ceil((h - HEAD_H) / ROW_H));
    headW = Math.max(46, 16 + 8 * String(Math.min(MAX_ROW, top + visibleRows)).length);
    const vx = Math.min(w, pinX()), vy = Math.min(h, pinY());
    const rows = [], cols = [];
    if (freezeRows) rows.push({ begin: 0, end: Math.min(freezeRows, visibleRows), edge: HEAD_H, limit: vy });
    if (vy < h) rows.push({
      begin: firstRow(), end: Math.min(MAX_ROW, firstRow() + Math.ceil((h - vy) / ROW_H)), edge: vy, limit: h,
    });
    if (freezeCols) cols.push({ begin: 0, end: Math.min(freezeCols, columnAtOffset(vx - headW) + 1), edge: headW, limit: vx });
    if (vx < w) cols.push({
      begin: firstCol(), end: columnAtOffset(columnEdges[firstCol()] + w - vx) + 1, edge: vx, limit: w,
    });
    const selection = box();
    const ranged = selection.r1 !== selection.r2 || selection.c1 !== selection.c2;

    ctx.fillStyle = '#fff';
    ctx.fillRect(0, 0, w, h);
    const cells = new Map();
    for (const rr of rows) for (const cc of cols) {
      screenCells(sheet, rr.begin, cc.begin, rr.end - rr.begin, cc.end - cc.begin, cells);
    }
    for (const rr of rows) for (const cc of cols) {
      if (rr.limit <= rr.edge || cc.limit <= cc.edge) continue;
      ctx.save();
      clipRect(cc.edge, rr.edge, cc.limit - cc.edge, rr.limit - rr.edge);
      // Project the entire merge into each pane, then clip at the frozen boundary.
      const xAt = c => cc.edge + columnEdges[c] - columnEdges[cc.begin];
      const yAt = r => rr.edge + (r - rr.begin) * ROW_H;
      const paneMerges = merges.filter(m => m.r < rr.end && m.c < cc.end
        && m.re + m.down - 1 > rr.begin && m.ce + m.across - 1 > cc.begin);
      const painted = new Set();
      for (let r = rr.begin; r < rr.end; r++) {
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
            const visibleAnchor = rows.some(run => run.begin <= anchorRow && anchorRow < run.end)
              && cols.some(run => run.begin <= anchorCol && anchorCol < run.end);
            if (!visibleAnchor && !cells.has(key)) screenCells(sheet, anchorRow, anchorCol, 1, 1, cells);
          }
          const cell = cells.get(key);
          const shaded = ranged && selection.r1 < endRow && selection.r2 >= anchorRow
            && selection.c1 < endCol && selection.c2 >= anchorCol;
          const active = sel.r >= anchorRow && sel.r < endRow && sel.c >= anchorCol && sel.c < endCol;
          const appearance = styleAt(anchorRow, anchorCol, cell);
          const x = xAt(anchorCol), y = yAt(anchorRow);
          paintCell(x, y, xAt(endCol) - x, yAt(endRow) - y, appearance, cell, shaded, active);
        }
      }
      if (ranged) {
        const sx = clamp(xAt(selection.c1), cc.edge - 1, cc.limit + 1);
        const sy = clamp(yAt(selection.r1), rr.edge - 1, rr.limit + 1);
        const ex = clamp(xAt(selection.c2 + 1), cc.edge - 1, cc.limit + 1);
        const ey = clamp(yAt(selection.r2 + 1), rr.edge - 1, rr.limit + 1);
        ctx.lineWidth = 1;
        ctx.strokeStyle = '#1a73e8';
        ctx.strokeRect(sx + 0.5, sy + 0.5, ex - sx, ey - sy);
      }
      ctx.restore();
    }

    ctx.fillStyle = '#f5f5f5';
    ctx.fillRect(0, 0, w, HEAD_H);
    ctx.fillRect(0, 0, headW, h);
    ctx.font = FONT;
    ctx.textAlign = 'center';
    ctx.textBaseline = 'middle';
    for (const cc of cols) {
      if (cc.limit <= cc.edge) continue;
      ctx.save();
      clipRect(cc.edge, 0, cc.limit - cc.edge, HEAD_H);
      for (let c = cc.begin; c < cc.end; c++) {
        const x = colX(c);
        if (c >= selection.c1 && c <= selection.c2) {
          ctx.fillStyle = '#dbe7fb';
          ctx.fillRect(x, 0, W(c), HEAD_H);
        }
        ctx.fillStyle = '#555';
        ctx.fillText(colName(c), x + W(c) / 2, HEAD_H / 2 + 1);
        ctx.strokeStyle = '#cfcfcf';
        ctx.beginPath();
        ctx.moveTo(x + 0.5, 4);
        ctx.lineTo(x + 0.5, HEAD_H - 4);
        ctx.stroke();
      }
      ctx.restore();
    }
    for (const rr of rows) {
      if (rr.limit <= rr.edge) continue;
      ctx.save();
      clipRect(0, rr.edge, headW, rr.limit - rr.edge);
      for (let r = rr.begin; r < rr.end; r++) {
        const y = rowY(r);
        if (r >= selection.r1 && r <= selection.r2) {
          ctx.fillStyle = '#dbe7fb';
          ctx.fillRect(0, y, headW, ROW_H);
        }
        ctx.fillStyle = '#555';
        ctx.fillText(String(r + 1), headW / 2, y + ROW_H / 2 + 1);
      }
      ctx.restore();
    }
    ctx.strokeStyle = '#cfcfcf';
    ctx.beginPath();
    ctx.moveTo(0, HEAD_H + 0.5); ctx.lineTo(w, HEAD_H + 0.5);
    ctx.moveTo(headW + 0.5, 0); ctx.lineTo(headW + 0.5, h);
    ctx.stroke();
    ctx.strokeStyle = '#8d9299';
    ctx.beginPath();
    if (freezeCols && vx < w) { ctx.moveTo(vx + 0.5, 0); ctx.lineTo(vx + 0.5, h); }
    if (freezeRows && vy < h) { ctx.moveTo(0, vy + 0.5); ctx.lineTo(w, vy + 0.5); }
    ctx.stroke();
  }

  function showActive() {
    const r1 = Math.min(sel.r, sel.r2), r2 = Math.max(sel.r, sel.r2), c1 = Math.min(sel.c, sel.c2), c2 = Math.max(sel.c, sel.c2);
    const single = r1 === r2 && c1 === c2;
    nameBox.value = single ? colName(c1) + (r1 + 1) : `${colName(c1)}${r1 + 1}:${colName(c2)}${r2 + 1}`;
    if (!editing) {
      wasm.wb_input(sheet, sel.r, sel.c);
      fbar.value = outText();
    }
    if (single) {
      agg.textContent = info ? `${int(info.cells)} cells · ${int(info.formulas)} formulas` : '';
    } else {
      wasm.wb_stat(sheet, r1, c1, r2, c2);
      const [sum, count] = outText().split('\t');
      agg.textContent = `Sum ${sum} · ${int(count)} numbers`;
    }
  }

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

  function placeEditor() {
    if (!editing || editor.hidden) return;
    const x = colX(editCell.c), y = rowY(editCell.r);
    const merge = mergeAt(editCell.r, editCell.c);
    const cw = columnEdges[editCell.c + (merge?.across || 1)] - columnEdges[editCell.c];
    const visible = (editCell.c < freezeCols || editCell.c >= firstCol())
      && (editCell.r < freezeRows || editCell.r >= firstRow())
      && x < scroller.clientWidth && y < scroller.clientHeight;
    editor.style.visibility = visible ? 'visible' : 'hidden';
    editor.style.left = x + 'px';
    editor.style.top = y + 'px';
    editor.style.height = (ROW_H * (merge?.down || 1) + 1) + 'px';
    editor.style.width = Math.max(cw + 1, Math.min(scroller.clientWidth - x, 12 + editor.value.length * 8)) + 'px';
  }

  function startEdit(text, inBar) {
    if (editing) return;
    wasm.wb_input(sheet, sel.r, sel.c);
    editInitial = outText();
    editing = true;
    editCell = { r: sel.r, c: sel.c };
    const value = text === null ? editInitial : text;
    fbar.value = value;
    if (!inBar) {
      editor.value = value;
      editor.hidden = false;
      placeEditor();
      editor.focus();
      editor.setSelectionRange(value.length, value.length);
    }
  }

  function endEdit() {
    editing = false;
    editor.hidden = true;
    if (document.activeElement === editor || document.activeElement === fbar) scroller.focus();
    showActive();
    requestDraw();
  }

  // Commits the text being edited; reports refusals instead of pretending the edit happened.
  function finishEdit(move) {
    if (!editing) return;
    const text = editor.hidden ? fbar.value : editor.value;
    const { r, c } = editCell;
    if (text !== editInitial) {
      clock();
      const t0 = performance.now();
      const n = withText(text, (p, l) => wasm.wb_set(sheet, r, c, p, l));
      const took = performance.now() - t0;
      if (n < 0) say(outText(), true);
      else say(n ? `Recalculated ${int(n)} formula${n === 1 ? '' : 's'} in ${ms(took)}.` : 'Ready.');
    }
    endEdit();
    refresh();
    if (move) {
      const merge = mergeAt(r, c);
      select(r + (move[0] > 0 ? merge?.down || 1 : move[0]),
        c + (move[1] > 0 ? merge?.across || 1 : move[1]), false, true);
    }
  }

  function cancelEdit() {
    if (editing) endEdit();
  }

  function editKey(e) {
    if (e.key !== 'Enter' && e.key !== 'Tab' && e.key !== 'Escape') return;
    // The grid's own key handler must not see the key that ended the edit.
    e.preventDefault();
    e.stopPropagation();
    if (e.key === 'Enter') finishEdit([e.shiftKey ? -1 : 1, 0]);
    else if (e.key === 'Tab') finishEdit([0, e.shiftKey ? -1 : 1]);
    else cancelEdit();
  }
  editor.addEventListener('keydown', editKey);
  fbar.addEventListener('keydown', editKey);
  editor.addEventListener('input', () => { fbar.value = editor.value; placeEditor(); });
  fbar.addEventListener('focus', () => startEdit(null, true));
  fbar.addEventListener('input', () => { if (!editor.hidden) editor.value = fbar.value; });

  function cellAt(e) {
    const b = scroller.getBoundingClientRect(), x = e.clientX - b.left, y = e.clientY - b.top;
    if (x >= scroller.clientWidth || y >= scroller.clientHeight) return null;
    const c = colAt(Math.max(x, headW));
    // Within a few pixels of a column's right edge, in the header: that edge can be dragged.
    let edge = -1;
    if (y < HEAD_H && x >= headW) {
      if (Math.abs(colX(c) + W(c) - x) <= 4) edge = c;
      else if (c > 0 && c !== firstCol() && Math.abs(colX(c) - x) <= 4) edge = c - 1;
      else if (c === firstCol() && freezeCols && Math.abs(pinX() - x) <= 4) edge = freezeCols - 1;
    }
    return { r: rowAt(y), c, colHead: y < HEAD_H, rowHead: x < headW, edge, x };
  }

  scroller.addEventListener('mousedown', e => {
    const at = cellAt(e);
    if (!at || e.button !== 0) return;
    finishEdit();
    if (at.edge >= 0) { resizing = { c: at.edge, x: at.x, w: W(at.edge) }; e.preventDefault(); return; }
    if (at.colHead && at.rowHead) sel = { r: 0, c: 0, r2: MAX_ROW - 1, c2: MAX_COL - 1 };
    else if (at.colHead) sel = { r: 0, c: at.c, r2: MAX_ROW - 1, c2: at.c };
    else if (at.rowHead) sel = { r: at.r, c: 0, r2: at.r, c2: MAX_COL - 1 };
    else { select(at.r, at.c, e.shiftKey, false); dragging = true; return; }
    showActive();
    requestDraw();
  });
  window.addEventListener('mousemove', e => {
    if (resizing) {
      const x = e.clientX - scroller.getBoundingClientRect().left;
      widths.set(sheet + ':' + resizing.c, clamp(Math.round(resizing.w + x - resizing.x), 24, 800));
      updateWidths();
      placeEditor();
      requestDraw();
      return;
    }
    if (!dragging) {
      const at = scroller.contains(e.target) ? cellAt(e) : null;
      scroller.style.cursor = at && at.edge >= 0 ? 'col-resize' : '';
      return;
    }
    const at = cellAt(e);
    if (at && (at.r !== sel.r2 || at.c !== sel.c2)) select(at.r, at.c, true, false);
  });
  window.addEventListener('mouseup', () => {
    dragging = false;
    if (resizing) {
      resizing = null;
      layout();
    }
  });
  scroller.addEventListener('dblclick', e => {
    const at = cellAt(e);
    if (at && !at.colHead && !at.rowHead) startEdit(null, false);
  });

  function clearSelection() {
    clock();
    const t0 = performance.now();
    const n = wasm.wb_clear(sheet, sel.r, sel.c, sel.r2, sel.c2);
    if (n < 0) say(outText(), true);
    else say(n ? `Recalculated ${int(n)} formula${n === 1 ? '' : 's'} in ${ms(performance.now() - t0)}.` : 'Ready.');
    refresh();
  }

  function step(redo) {
    finishEdit();
    clock();
    const t0 = performance.now();
    const n = redo ? wasm.wb_redo() : wasm.wb_undo();
    if (n < 0) say(redo ? 'Nothing to redo.' : 'Nothing to undo.');
    else say(`${redo ? 'Redone' : 'Undone'}; recalculated ${int(n)} formula${n === 1 ? '' : 's'} in ${ms(performance.now() - t0)}.`);
    refresh();
  }

  // Runs an engine operation and reports how many formulas it recalculated, or why it refused.
  function run(verb, op) {
    finishEdit();
    clock();
    const t0 = performance.now();
    const n = op();
    if (n < 0) say(outText(), true);
    else say(`${verb}; recalculated ${int(n)} formula${n === 1 ? '' : 's'} in ${ms(performance.now() - t0)}.`);
    refresh();
    return n;
  }
  const box = () => ({ r1: Math.min(sel.r, sel.r2), c1: Math.min(sel.c, sel.c2), r2: Math.max(sel.r, sel.r2), c2: Math.max(sel.c, sel.c2) });

  function fill(right) {
    const b = box();
    run(right ? 'Filled right' : 'Filled down', () => wasm.wb_fill(sheet, b.r1, b.c1, b.r2, b.c2, right ? 1 : 0));
  }

  function sort(ascending) {
    let b = box();
    if (b.r1 === b.r2 && b.c1 === b.c2) {
      // One cell: sort the block of data around it, leaving a heading row in place.
      wasm.wb_region(sheet, b.r1, b.c1);
      const [r1, c1, r2, c2, header] = outText().split('\t').map(Number);
      b = { r1: r1 + header, c1, r2, c2 };
    }
    if (b.r1 >= b.r2) { say('Nothing to sort: select the rows to sort, or a cell inside a block of data.'); return; }
    run(`Sorted rows ${int(b.r1 + 1)} to ${int(Math.min(b.r2, info.sheets[sheet].rows - 1) + 1)} by column ${colName(sel.c)}`,
      () => wasm.wb_sort(sheet, b.r1, b.c1, b.r2, b.c2, sel.c, ascending ? 1 : 0));
  }

  document.addEventListener('keydown', e => {
    const el = document.activeElement;
    if ($('analysis').open || editing || (el && el !== scroller && el !== document.body && /^(INPUT|SELECT|BUTTON)$/.test(el.tagName))) return;
    const used = info.sheets[sheet], ctrl = e.ctrlKey || e.metaKey;
    const r = e.shiftKey ? sel.r2 : sel.r, c = e.shiftKey ? sel.c2 : sel.c;
    const go = (nr, nc) => { e.preventDefault(); select(nr, nc, e.shiftKey, true); };
    const merge = mergeAt(r, c);
    const below = merge ? merge.r + merge.down : r + 1;
    const right = merge ? merge.c + merge.across : c + 1;
    switch (e.key) {
      case 'ArrowDown': return go(ctrl ? Math.max(used.rows - 1, 0) : below, c);
      case 'ArrowUp': return go(ctrl ? 0 : r - 1, c);
      case 'ArrowRight': return go(r, ctrl ? Math.max(used.cols - 1, 0) : right);
      case 'ArrowLeft': return go(r, ctrl ? 0 : c - 1);
      case 'PageDown': return go(r + fullRows(), c);
      case 'PageUp': return go(r - fullRows(), c);
      case 'Home': return go(ctrl ? 0 : r, 0);
      case 'End': return go(ctrl ? Math.max(used.rows - 1, 0) : r, Math.max(used.cols - 1, 0));
      case 'Enter': e.preventDefault(); return select(e.shiftKey ? sel.r - 1 : below, sel.c, false, true);
      case 'Tab': e.preventDefault(); return select(sel.r, e.shiftKey ? sel.c - 1 : right, false, true);
      case 'F2': e.preventDefault(); return startEdit(null, false);
      case 'Delete': case 'Backspace': e.preventDefault(); return clearSelection();
    }
    if (ctrl && e.key.toLowerCase() === 's') { e.preventDefault(); save(); }
    else if (ctrl && e.key.toLowerCase() === 'o') { e.preventDefault(); $('file').click(); }
    else if (ctrl && e.key.toLowerCase() === 'z') { e.preventDefault(); step(e.shiftKey); }
    else if (ctrl && e.key.toLowerCase() === 'y') { e.preventDefault(); step(true); }
    else if (ctrl && e.key.toLowerCase() === 'd') { e.preventDefault(); fill(false); }
    else if (ctrl && e.key.toLowerCase() === 'r') { e.preventDefault(); fill(true); }
    else if (!ctrl && !e.altKey && e.key.length === 1) { e.preventDefault(); startEdit(e.key, false); }
  });

  function formattedCopy(source, range) {
    if (!display) return source;
    const lines = source.split('\n');
    for (let r = range.r1; r <= range.r2; r += 128) {
      const count = Math.min(128, range.r2 - r + 1);
      const cells = new Map();
      screenCells(sheet, r, range.c1, count, range.c2 - range.c1 + 1, cells);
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
  function copyOut(e, cut) {
    if ($('analysis').open || editing || document.activeElement === fbar) return;
    const b = box();
    wasm.wb_copy(sheet, b.r1, b.c1, b.r2, b.c2);
    const engineText = outText();
    const used = info.sheets[sheet];
    const range = { ...b, r2: Math.min(b.r2, Math.max(used.rows - 1, b.r1)),
      c2: Math.min(b.c2, Math.max(used.cols - 1, b.c1)) };
    const text = formattedCopy(engineText, range);
    clip = { sheet, ...range, text, engineText, cut };
    e.clipboardData.setData('text/plain', text);
    e.preventDefault();
    say(cut ? 'Cut: the cells move when you paste.' : 'Copied.');
  }
  document.addEventListener('copy', e => copyOut(e, false));
  document.addEventListener('cut', e => copyOut(e, true));
  document.addEventListener('paste', e => {
    if ($('analysis').open || editing || document.activeElement === fbar) return;
    e.preventDefault();
    const text = e.clipboardData.getData('text/plain');
    if (!text) return;
    const b = box();
    if (clip && clip.text === text) {
      // Still the cells we copied, and unchanged since? Then paste the cells themselves.
      wasm.wb_copy(clip.sheet, clip.r1, clip.c1, clip.r2, clip.c2);
      if (outText() === clip.engineText && (!clip.cut || clip.sheet === sheet)) {
        const from = clip;
        if (from.cut) clip = null;
        run(from.cut ? 'Moved' : 'Pasted', () => wasm.wb_copy_cells(from.sheet, from.r1, from.c1, from.r2, from.c2, sheet, b.r1, b.c1, b.r2, b.c2, from.cut ? 1 : 0));
        return;
      }
    }
    run('Pasted', () => withText(text, (p, l) => wasm.wb_paste(sheet, b.r1, b.c1, p, l)));
  });

  function reset(name) {
    fileName = name;
    fileHandle = null;
    clip = null;
    widths.clear();
    widthSheet = -1;
    sheet = 0;
    top = left = 0;
    sel = { r: 0, c: 0, r2: 0, c2: 0 };
    refresh();
    scroller.focus();
  }

  async function openFile(file) {
    finishEdit();
    say(`Opening ${file.name}…`);
    const data = new Uint8Array(await file.arrayBuffer());
    clock();
    const t0 = performance.now();
    const ok = withBytes(data, (p, l) => wasm.wb_load(p, l));
    const took = performance.now() - t0;
    if (!ok) {
      say(`Could not open ${file.name}. ${outText()} The workbook on screen is unchanged.`, true);
      return;
    }
    const stream = part => wasm.wb_display_xml(part) ? outText() : '';
    display = null;
    try {
      display = CalcDisplay.load(stream(0), stream(1), stream(2));
    } catch (error) {
      console.warn('Could not read spreadsheet display styles', error);
    }
    reset(file.name.replace(/\.ots$/i, '.ods'));
    const check = info.load || {};
    let note = '';
    if (check.compared) {
      note = check.differing
        ? ` ${int(check.differing)} of ${int(check.compared)} recalculated results differ from the values stored in the file.`
        : ` All ${int(check.compared)} recalculated results match the values stored in the file.`;
    }
    if (check.unsupported) note += ` ${int(check.unsupported)} formulas were not checked (unsupported features, changing values or their dependants).`;
    say(`Opened ${file.name}: ${int(info.cells)} cells and ${int(info.formulas)} formulas in ${ms(took)}.${note}`, !!check.differing);
  }

  async function save() {
    finishEdit();
    if (!wasm.wb_save()) {
      say('Not saved: ' + outText(), true);
      return;
    }
    const data = outBytes().slice();
    const kept = info.fromFile ? ' The formatting and other content of the file you opened were kept.' : '';
    try {
      if (window.showSaveFilePicker) {
        if (!fileHandle) {
          fileHandle = await window.showSaveFilePicker({
            suggestedName: fileName,
            types: [{ description: 'OpenDocument Spreadsheet', accept: { [MIME]: ['.ods'] } }],
          });
        }
        const out = await fileHandle.createWritable();
        await out.write(data);
        await out.close();
        fileName = fileHandle.name;
        say(`Saved ${fileName} (${int(data.length)} bytes) to this computer.${kept}`);
      } else {
        const a = document.createElement('a');
        a.href = URL.createObjectURL(new Blob([data], { type: MIME }));
        a.download = fileName;
        a.click();
        setTimeout(() => URL.revokeObjectURL(a.href), 30000);
        say(`${fileName} (${int(data.length)} bytes) was handed to the browser's downloads.${kept}`);
      }
    } catch (e) {
      if (e.name !== 'AbortError') { fileHandle = null; say('Not saved: ' + e.message, true); }
    }
  }

  // Analyse the selected rectangle or the contiguous table around the active cell.
  // Read in batches to avoid allocating a second workbook for a large selection.
  function analyse() {
    finishEdit();
    const range = box();
    if (range.r1 === range.r2 && range.c1 === range.c2) {
      wasm.wb_region(sheet, range.r1, range.c1);
      [range.r1, range.c1, range.r2, range.c2] = outText().split('\t').map(Number);
    }
    range.r2 = Math.min(range.r2, info.sheets[sheet].rows - 1);
    range.c2 = Math.min(range.c2, info.sheets[sheet].cols - 1);
    if (range.r2 <= range.r1 || range.c2 < range.c1) {
      say('Select a table with a heading row and at least one data row.', true);
      return;
    }
    const header = new Map();
    screenCells(sheet, range.r1, range.c1, 1, range.c2 - range.c1 + 1, header);
    const headings = [];
    for (let col = range.c1; col <= range.c2; col++) {
      headings.push(header.get(range.r1 * MAX_COL + col)?.text || colName(col));
    }
    const readRows = function* () {
      for (let first = range.r1 + 1; first <= range.r2; first += 256) {
        const batch = new Map();
        const size = Math.min(256, range.r2 - first + 1);
        screenCells(sheet, first, range.c1, size, headings.length, batch);
        for (let r = first; r < first + size; r++) {
          yield headings.map((_, index) => {
            const col = range.c1 + index;
            const cell = batch.get(r * MAX_COL + col);
            if (!cell) return { text: '', number: null };
            const formatted = display?.formatted(styleAt(r, col, cell), cell.raw, cell.kind, cell.text, info.nullDate);
            return { text: formatted?.text ?? cell.text, number: cell.raw === '' ? null : Number(cell.raw) };
          });
        }
      }
    };
    openAnalysis(headings, readRows, $);
  }

  $('analyse').addEventListener('click', analyse);
  $('new').addEventListener('click', () => { cancelEdit(); wasm.wb_new(); display = null; reset('Untitled.ods'); say('New workbook.'); });
  $('open').addEventListener('click', () => $('file').click());
  $('file').addEventListener('change', e => { const f = e.target.files[0]; e.target.value = ''; if (f) openFile(f); });
  $('save').addEventListener('click', save);
  $('undo').addEventListener('click', () => { step(false); scroller.focus(); });
  $('redo').addEventListener('click', () => { step(true); scroller.focus(); });
  $('sortAsc').addEventListener('click', () => { sort(true); scroller.focus(); });
  $('sortDesc').addEventListener('click', () => { sort(false); scroller.focus(); });
  $('fillDown').addEventListener('click', () => { fill(false); scroller.focus(); });
  for (const [id, rows, insert] of [['insRow', 1, 1], ['delRow', 1, 0], ['insCol', 0, 1], ['delCol', 0, 0]]) {
    $(id).addEventListener('click', () => {
      const b = box(), at = rows ? b.r1 : b.c1, n = (rows ? b.r2 - b.r1 : b.c2 - b.c1) + 1;
      const what = `${int(n)} ${rows ? 'row' : 'column'}${n === 1 ? '' : 's'}`;
      if (n > 10000) { say(`That is ${what}. Select fewer; nothing was changed.`, true); return; }
      run(`${insert ? 'Inserted' : 'Deleted'} ${what}`, () => wasm.wb_lines(sheet, rows, at, n, insert));
      scroller.focus();
    });
  }
  $('demo').addEventListener('click', () => {
    cancelEdit();
    const rows = +$('demoRows').value;
    say('Building…');
    setTimeout(() => {
      clock();
      const t0 = performance.now();
      const formulas = wasm.wb_demo(rows);
      const took = performance.now() - t0;
      display = null;
      reset('Orders demo.ods');
      say(`Built ${int(rows)} orders with ${int(formulas)} formulas in ${ms(took)}. Change a quantity in column B: every running total below it recalculates.`);
    }, 20);
  });

  window.addEventListener('dragover', e => { e.preventDefault(); document.body.classList.add('dragover'); });
  window.addEventListener('dragleave', () => document.body.classList.remove('dragover'));
  window.addEventListener('drop', e => {
    e.preventDefault();
    document.body.classList.remove('dragover');
    const f = e.dataTransfer.files[0];
    if (f) openFile(f);
  });
  new ResizeObserver(() => { if (info) layout(); }).observe(scroller);

  clock();
  refresh();
  scroller.focus();
  say('Ready. Type in a cell, open an .ods file, or build the demo sheet.');
})();
