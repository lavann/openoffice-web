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

  function colName(c) {
    let s = '';
    for (c += 1; c > 0; c = Math.floor((c - 1) / 26)) s = String.fromCharCode(65 + (c - 1) % 26) + s;
    return s;
  }
  const fullRows = () => Math.max(1, Math.floor((scroller.clientHeight - HEAD_H) / ROW_H));
  const fullCols = () => Math.max(1, Math.floor((scroller.clientWidth - headW) / COL_W));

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
    if (c < left) left = c; else if (c >= left + fullCols()) left = c - fullCols() + 1;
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
    const cols = Math.ceil((w - headW) / COL_W);
    const X = c => headW + (c - left) * COL_W, Y = r => HEAD_H + (r - top) * ROW_H;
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
    for (let i = 0; i <= cols; i++) { ctx.moveTo(headW + i * COL_W + 0.5, HEAD_H); ctx.lineTo(headW + i * COL_W + 0.5, h); }
    ctx.stroke();

    wasm.wb_view(sheet, top, left, rows, cols);
    ctx.font = FONT;
    ctx.textBaseline = 'middle';
    for (const line of outText().split('\n')) {
      if (!line) continue;
      const a = line.indexOf('\t'), b = line.indexOf('\t', a + 1), c = line.indexOf('\t', b + 1);
      const row = +line.slice(0, a), col = +line.slice(a + 1, b), kind = line.slice(b + 1, c);
      let text = line.slice(c + 1);
      const x = X(col), y = Y(row), mid = y + ROW_H / 2 + 1;
      ctx.save();
      ctx.beginPath();
      ctx.rect(x + 1, y + 1, COL_W - 2, ROW_H - 2);
      ctx.clip();
      ctx.fillStyle = kind === 'e' ? '#b3261e' : '#1f1f1f';
      if (kind === 'n') {
        if (ctx.measureText(text).width > COL_W - 8) text = '###';
        ctx.textAlign = 'right';
        ctx.fillText(text, x + COL_W - 5, mid);
      } else if (kind === 't') {
        ctx.textAlign = 'left';
        ctx.fillText(text, x + 5, mid);
      } else {
        ctx.textAlign = 'center';
        ctx.fillText(text, x + COL_W / 2, mid);
      }
      ctx.restore();
    }

    ctx.strokeStyle = '#1a73e8';
    if (r1 !== r2 || c1 !== c2) { ctx.lineWidth = 1; ctx.strokeRect(sx + 0.5, sy + 0.5, sw, sh); }
    ctx.lineWidth = 2;
    ctx.strokeRect(X(sel.c) + 1, Y(sel.r) + 1, COL_W - 1, ROW_H - 1);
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
    for (let i = 0; i < cols && left + i < MAX_COL; i++) ctx.fillText(colName(left + i), headW + i * COL_W + COL_W / 2, HEAD_H / 2 + 1);
    for (let i = 0; i < rows && top + i < MAX_ROW; i++) ctx.fillText(String(top + i + 1), headW / 2, HEAD_H + i * ROW_H + ROW_H / 2 + 1);
    ctx.strokeStyle = '#cfcfcf';
    ctx.lineWidth = 1;
    ctx.beginPath();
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
    const x = headW + (editCell.c - left) * COL_W, y = HEAD_H + (editCell.r - top) * ROW_H;
    const visible = x >= headW && y >= HEAD_H && x < scroller.clientWidth && y < scroller.clientHeight;
    editor.style.visibility = visible ? 'visible' : 'hidden';
    editor.style.left = x + 'px';
    editor.style.top = y + 'px';
    editor.style.height = (ROW_H + 1) + 'px';
    editor.style.width = Math.max(COL_W + 1, Math.min(scroller.clientWidth - x, 12 + editor.value.length * 8)) + 'px';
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
    return { r: top + Math.floor((y - HEAD_H) / ROW_H), c: left + Math.floor((x - headW) / COL_W), colHead: y < HEAD_H, rowHead: x < headW };
  }

  scroller.addEventListener('mousedown', e => {
    const at = cellAt(e);
    if (!at || e.button !== 0) return;
    finishEdit();
    if (at.colHead && at.rowHead) sel = { r: 0, c: 0, r2: MAX_ROW - 1, c2: MAX_COL - 1 };
    else if (at.colHead) sel = { r: 0, c: at.c, r2: MAX_ROW - 1, c2: at.c };
    else if (at.rowHead) sel = { r: at.r, c: 0, r2: at.r, c2: MAX_COL - 1 };
    else { select(at.r, at.c, e.shiftKey, false); dragging = true; return; }
    showActive();
    requestDraw();
  });
  window.addEventListener('mousemove', e => {
    if (!dragging) return;
    const at = cellAt(e);
    if (at && (at.r !== sel.r2 || at.c !== sel.c2)) select(Math.max(at.r, top), Math.max(at.c, left), true, false);
  });
  window.addEventListener('mouseup', () => { dragging = false; });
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
    else if (!ctrl && !e.altKey && e.key.length === 1) { e.preventDefault(); startEdit(e.key, false); }
  });

  document.addEventListener('copy', e => {
    if (editing || document.activeElement === fbar) return;
    wasm.wb_copy(sheet, sel.r, sel.c, sel.r2, sel.c2);
    e.clipboardData.setData('text/plain', outText());
    e.preventDefault();
  });
  document.addEventListener('cut', e => {
    if (editing || document.activeElement === fbar) return;
    wasm.wb_copy(sheet, sel.r, sel.c, sel.r2, sel.c2);
    e.clipboardData.setData('text/plain', outText());
    e.preventDefault();
    clearSelection();
  });
  document.addEventListener('paste', e => {
    if (editing || document.activeElement === fbar) return;
    e.preventDefault();
    const text = e.clipboardData.getData('text/plain');
    if (!text) return;
    clock();
    const t0 = performance.now();
    const n = withText(text, (p, l) => wasm.wb_paste(sheet, Math.min(sel.r, sel.r2), Math.min(sel.c, sel.c2), p, l));
    if (n < 0) say(outText(), true);
    else say(`Pasted; recalculated ${int(n)} formula${n === 1 ? '' : 's'} in ${ms(performance.now() - t0)}.`);
    refresh();
  });

  function reset(name) {
    fileName = name;
    fileHandle = null;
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
