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
  const W = c => widths.get(sheet + ':' + c) || COL_W;
  // Left edge of a column on screen; columns far off screen get a far-off answer.
  function colX(c) {
    if (c <= left) return headW - (left - c) * COL_W;
    let x = headW;
    for (let i = left; i < c; i++) {
      x += W(i);
      if (x > 1e5) break;
    }
    return x;
  }
  function colAt(x) {
    let c = left, edge = headW + W(c);
    while (x >= edge && c < MAX_COL - 1) edge += W(++c);
    return c;
  }

  function colName(c) {
    let s = '';
    for (c += 1; c > 0; c = Math.floor((c - 1) / 26)) s = String.fromCharCode(65 + (c - 1) % 26) + s;
    return s;
  }
  const fullRows = () => Math.max(1, Math.floor((scroller.clientHeight - HEAD_H) / ROW_H));
  const fullCols = () => {
    let n = 0;
    for (let x = headW + W(left); x <= scroller.clientWidth && n < 200; x += W(left + n)) n++;
    return Math.max(1, n);
  };

  function refresh() {
    wasm.wb_info();
    info = JSON.parse(outText());
    if (sheet >= info.sheets.length) sheet = 0;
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
    const rows = Math.min(MAX_ROW, Math.max(used.rows, Math.min(sel.r, sel.r2), top) + fullRows() + 300);
    rowScale = Math.max(1, rows * ROW_H / MAX_SCROLL);
    spacer.style.height = (HEAD_H + rows * ROW_H / rowScale) + 'px';
    const cols = Math.min(MAX_COL, Math.max(used.cols, Math.min(sel.c, sel.c2), left) + fullCols() + 20);
    spacer.style.width = (headW + cols * COL_W) + 'px';
    scroller.scrollTop = Math.round(top * ROW_H / rowScale);
    scroller.scrollLeft = left * COL_W;
    requestDraw();
  }

  scroller.addEventListener('scroll', () => {
    // Ignore the echo of a position we set ourselves, so rounding cannot move the view.
    const y = Math.round(top * ROW_H / rowScale), x = left * COL_W;
    if (Math.abs(scroller.scrollTop - y) >= 1) top = clamp(Math.floor(scroller.scrollTop * rowScale / ROW_H), 0, MAX_ROW - 1);
    if (Math.abs(scroller.scrollLeft - x) >= 1) left = clamp(Math.floor(scroller.scrollLeft / COL_W), 0, MAX_COL - 1);
    const nearEnd = scroller.scrollTop + scroller.clientHeight > scroller.scrollHeight - 200
      || scroller.scrollLeft + scroller.clientWidth > scroller.scrollWidth - 200;
    if (nearEnd) layout();
    placeEditor();
    requestDraw();
  });

  function ensureVisible(r, c) {
    if (r < top) top = r; else if (r >= top + fullRows()) top = r - fullRows() + 1;
    if (c < left) left = c;
    else while (left < c && colX(c) + W(c) > scroller.clientWidth) left++;
    layout();
  }

  function requestDraw() {
    if (!drawQueued) { drawQueued = true; requestAnimationFrame(draw); }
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
    const rows = Math.ceil((h - HEAD_H) / ROW_H);
    headW = Math.max(46, 16 + 8 * String(top + rows).length);
    let cols = 0;
    for (let x = headW; x < w && left + cols < MAX_COL; x += W(left + cols)) cols++;
    const X = colX, Y = r => HEAD_H + (r - top) * ROW_H;
    const r1 = Math.min(sel.r, sel.r2), r2 = Math.max(sel.r, sel.r2), c1 = Math.min(sel.c, sel.c2), c2 = Math.max(sel.c, sel.c2);

    ctx.fillStyle = '#fff';
    ctx.fillRect(0, 0, w, h);
    ctx.save();
    ctx.beginPath();
    ctx.rect(headW, HEAD_H, w - headW, h - HEAD_H);
    ctx.clip();

    const sx = clamp(X(c1), -10, w + 10), sy = clamp(Y(r1), -10, h + 10);
    const sw = clamp(X(c2 + 1), -10, w + 10) - sx, sh = clamp(Y(r2 + 1), -10, h + 10) - sy;
    if (r1 !== r2 || c1 !== c2) {
      ctx.fillStyle = 'rgba(26,115,232,0.10)';
      ctx.fillRect(sx, sy, sw, sh);
    }

    ctx.strokeStyle = '#e4e4e4';
    ctx.lineWidth = 1;
    ctx.beginPath();
    for (let i = 0; i <= rows; i++) { ctx.moveTo(headW, HEAD_H + i * ROW_H + 0.5); ctx.lineTo(w, HEAD_H + i * ROW_H + 0.5); }
    for (let i = 0; i <= cols; i++) { const x = X(left + i) + 0.5; ctx.moveTo(x, HEAD_H); ctx.lineTo(x, h); }
    ctx.stroke();

    wasm.wb_view(sheet, top, left, rows, cols);
    ctx.font = FONT;
    ctx.textBaseline = 'middle';
    for (const line of outText().split('\n')) {
      if (!line) continue;
      const a = line.indexOf('\t'), b = line.indexOf('\t', a + 1), c = line.indexOf('\t', b + 1);
      const row = +line.slice(0, a), col = +line.slice(a + 1, b), kind = line.slice(b + 1, c);
      let text = line.slice(c + 1);
      const x = X(col), y = Y(row), mid = y + ROW_H / 2 + 1, cw = W(col);
      ctx.save();
      ctx.beginPath();
      ctx.rect(x + 1, y + 1, cw - 2, ROW_H - 2);
      ctx.clip();
      ctx.fillStyle = kind === 'e' ? '#b3261e' : '#1f1f1f';
      if (kind === 'n') {
        if (ctx.measureText(text).width > cw - 8) text = '###';
        ctx.textAlign = 'right';
        ctx.fillText(text, x + cw - 5, mid);
      } else if (kind === 't') {
        ctx.textAlign = 'left';
        ctx.fillText(text, x + 5, mid);
      } else {
        ctx.textAlign = 'center';
        ctx.fillText(text, x + cw / 2, mid);
      }
      ctx.restore();
    }

    ctx.strokeStyle = '#1a73e8';
    if (r1 !== r2 || c1 !== c2) { ctx.lineWidth = 1; ctx.strokeRect(sx + 0.5, sy + 0.5, sw, sh); }
    ctx.lineWidth = 2;
    ctx.strokeRect(X(sel.c) + 1, Y(sel.r) + 1, W(sel.c) - 1, ROW_H - 1);
    ctx.restore();

    ctx.fillStyle = '#f5f5f5';
    ctx.fillRect(0, 0, w, HEAD_H);
    ctx.fillRect(0, 0, headW, h);
    ctx.fillStyle = '#dbe7fb';
    ctx.fillRect(clamp(X(c1), headW, w), 0, clamp(X(c2 + 1), headW, w) - clamp(X(c1), headW, w), HEAD_H);
    ctx.fillRect(0, clamp(Y(r1), HEAD_H, h), headW, clamp(Y(r2 + 1), HEAD_H, h) - clamp(Y(r1), HEAD_H, h));
    ctx.fillStyle = '#555';
    ctx.font = FONT;
    ctx.textAlign = 'center';
    ctx.textBaseline = 'middle';
    for (let i = 0; i < cols && left + i < MAX_COL; i++) ctx.fillText(colName(left + i), X(left + i) + W(left + i) / 2, HEAD_H / 2 + 1);
    for (let i = 0; i < rows && top + i < MAX_ROW; i++) ctx.fillText(String(top + i + 1), headW / 2, HEAD_H + i * ROW_H + ROW_H / 2 + 1);
    ctx.strokeStyle = '#cfcfcf';
    ctx.lineWidth = 1;
    ctx.beginPath();
    for (let i = 1; i <= cols; i++) { const x = X(left + i) + 0.5; ctx.moveTo(x, 4); ctx.lineTo(x, HEAD_H - 4); }
    ctx.moveTo(0, HEAD_H + 0.5); ctx.lineTo(w, HEAD_H + 0.5);
    ctx.moveTo(headW + 0.5, 0); ctx.lineTo(headW + 0.5, h);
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
    if (extend) { sel.r2 = r; sel.c2 = c; } else sel = { r, c, r2: r, c2: c };
    if (reveal) ensureVisible(r, c);
    showActive();
    requestDraw();
  }

  function placeEditor() {
    if (!editing || editor.hidden) return;
    const x = colX(editCell.c), y = HEAD_H + (editCell.r - top) * ROW_H;
    const visible = x >= headW && y >= HEAD_H && x < scroller.clientWidth && y < scroller.clientHeight;
    editor.style.visibility = visible ? 'visible' : 'hidden';
    editor.style.left = x + 'px';
    editor.style.top = y + 'px';
    editor.style.height = (ROW_H + 1) + 'px';
    editor.style.width = Math.max(W(editCell.c) + 1, Math.min(scroller.clientWidth - x, 12 + editor.value.length * 8)) + 'px';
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
    if (move) select(r + move[0], c + move[1], false, true);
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
      else if (c > left && Math.abs(colX(c) - x) <= 4) edge = c - 1;
    }
    return { r: top + Math.floor((y - HEAD_H) / ROW_H), c, colHead: y < HEAD_H, rowHead: x < headW, edge, x };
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
    if (at && (at.r !== sel.r2 || at.c !== sel.c2)) select(Math.max(at.r, top), Math.max(at.c, left), true, false);
  });
  window.addEventListener('mouseup', () => { dragging = false; resizing = null; });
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
    if (editing || (el && el !== scroller && el !== document.body && /^(INPUT|SELECT|BUTTON)$/.test(el.tagName))) return;
    const used = info.sheets[sheet], ctrl = e.ctrlKey || e.metaKey;
    const r = e.shiftKey ? sel.r2 : sel.r, c = e.shiftKey ? sel.c2 : sel.c;
    const go = (nr, nc) => { e.preventDefault(); select(nr, nc, e.shiftKey, true); };
    switch (e.key) {
      case 'ArrowDown': return go(ctrl ? Math.max(used.rows - 1, 0) : r + 1, c);
      case 'ArrowUp': return go(ctrl ? 0 : r - 1, c);
      case 'ArrowRight': return go(r, ctrl ? Math.max(used.cols - 1, 0) : c + 1);
      case 'ArrowLeft': return go(r, ctrl ? 0 : c - 1);
      case 'PageDown': return go(r + fullRows(), c);
      case 'PageUp': return go(r - fullRows(), c);
      case 'Home': return go(ctrl ? 0 : r, 0);
      case 'End': return go(ctrl ? Math.max(used.rows - 1, 0) : r, Math.max(used.cols - 1, 0));
      case 'Enter': e.preventDefault(); return select(sel.r + (e.shiftKey ? -1 : 1), sel.c, false, true);
      case 'Tab': e.preventDefault(); return select(sel.r, sel.c + (e.shiftKey ? -1 : 1), false, true);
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

  // Copying remembers where the cells came from, so that pasting inside this workbook
  // brings formulas with adjusted references. Other programs get the displayed text.
  function copyOut(e, cut) {
    if (editing || document.activeElement === fbar) return;
    const b = box();
    wasm.wb_copy(sheet, b.r1, b.c1, b.r2, b.c2);
    const text = outText();
    const used = info.sheets[sheet];
    clip = { sheet, r1: b.r1, c1: b.c1, r2: Math.min(b.r2, Math.max(used.rows - 1, b.r1)), c2: Math.min(b.c2, Math.max(used.cols - 1, b.c1)), text, cut };
    e.clipboardData.setData('text/plain', text);
    e.preventDefault();
    say(cut ? 'Cut: the cells move when you paste.' : 'Copied.');
  }
  document.addEventListener('copy', e => copyOut(e, false));
  document.addEventListener('cut', e => copyOut(e, true));
  document.addEventListener('paste', e => {
    if (editing || document.activeElement === fbar) return;
    e.preventDefault();
    const text = e.clipboardData.getData('text/plain');
    if (!text) return;
    const b = box();
    if (clip && clip.text === text) {
      // Still the cells we copied, and unchanged since? Then paste the cells themselves.
      wasm.wb_copy(clip.sheet, clip.r1, clip.c1, clip.r2, clip.c2);
      if (outText() === text && (!clip.cut || clip.sheet === sheet)) {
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
    reset(file.name.replace(/\.ots$/i, '.ods'));
    const check = info.load || {};
    let note = '';
    if (check.compared) {
      note = check.differing
        ? ` ${int(check.differing)} of ${int(check.compared)} recalculated results differ from the values stored in the file.`
        : ` All ${int(check.compared)} recalculated results match the values stored in the file.`;
    }
    if (check.unsupported) note += ` ${int(check.unsupported)} formulas were not checked (features not supported yet, or values that change every time).`;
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

  $('new').addEventListener('click', () => { cancelEdit(); wasm.wb_new(); reset('Untitled.ods'); say('New workbook.'); });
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
      const done = run(`${insert ? 'Inserted' : 'Deleted'} ${what}`, () => wasm.wb_lines(sheet, rows, at, n, insert));
      if (done >= 0 && info.fromFile) say(msg.textContent + ' Note: this file cannot be saved with its formatting until that is undone.');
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
