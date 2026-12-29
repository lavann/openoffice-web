(async function startWriter() {
  const $ = id => document.getElementById(id);
  const canvas = $('document');
  const status = (message, error = false) => {
    $('status').textContent = message;
    $('status').classList.toggle('error', error);
  };
  let engine;
  try {
    engine = (await WebAssembly.instantiate(await packageBytes())).instance.exports;
  } catch (error) {
    status(error.message, true);
    return;
  }

  let model, properties, active, selected, dirty = false, typing = null;
  const undo = [], redo = [];
  const source = new WeakMap();
  const original = new Map();
  const body = () => first(model.body, 'office', 'text');
  const paragraph = () => source.get(active);
  const html = (tag, parent, className) => {
    const node = document.createElement(tag);
    if (className) node.className = className;
    parent.append(node);
    return node;
  };

  function rememberInline(view, node) {
    view.dataset.ref = String(original.size);
    original.set(view.dataset.ref, node);
  }

  function renderInline(node, parent) {
    if (node.nodeType === Node.TEXT_NODE) {
      parent.append(node.data);
    } else if (is(node, 'text', 's')) {
      parent.append(' '.repeat(Math.min(65536, Math.max(1, Number(attr(node, 'text', 'c')) || 1))));
    } else if (is(node, 'text', 'tab')) {
      parent.append('\t');
    } else if (is(node, 'text', 'line-break')) {
      parent.append('\n');
    } else if (is(node, 'text', 'span') || is(node, 'text', 'a')) {
      const span = html('span', parent);
      rememberInline(span, node);
      applyStyle(span, properties(node, 'text'));
      for (const child of node.childNodes) renderInline(child, span);
    } else if (node.nodeType === Node.ELEMENT_NODE) {
      const field = html('span', parent, 'field');
      rememberInline(field, node);
      field.contentEditable = 'false';
      field.textContent = node.textContent || '\u200b';
    }
  }

  function renderParagraph(node, parent, locked) {
    const level = is(node, 'text', 'h') ? Math.min(3, Math.max(1, Number(attr(node, 'text', 'outline-level')) || 1)) : 0;
    const p = html(level ? 'h' + level : 'p', parent, 'para');
    source.set(p, node);
    applyStyle(p, properties(node));
    for (const child of node.childNodes) renderInline(child, p);
    if (locked || p.querySelector('.field')) {
      p.setAttribute('aria-readonly', 'true');
      p.title = 'Protected content or embedded fields';
    } else {
      p.contentEditable = 'true';
      p.spellcheck = true;
      p.setAttribute('aria-label', level ? 'Heading ' + level : 'Paragraph');
    }
    return p;
  }

  function renderTable(node, parent, locked) {
    const table = html('table', parent);
    const rows = Array.from(node.children).flatMap(item =>
      is(item, 'table', 'table-header-rows') || is(item, 'table', 'table-rows') ? Array.from(item.children) : [item]);
    for (const row of rows.filter(item => is(item, 'table', 'table-row'))) {
      const tr = html('tr', table);
      for (const cell of row.children) {
        if (!is(cell, 'table', 'table-cell')) continue;
        const td = html('td', tr);
        td.colSpan = Number(attr(cell, 'table', 'number-columns-spanned')) || 1;
        td.rowSpan = Number(attr(cell, 'table', 'number-rows-spanned')) || 1;
        applyStyle(td, properties(cell, 'table-cell'));
        const readOnly = locked || attr(cell, 'table', 'protected') === 'true'
          || !!attr(cell, 'table', 'formula') || !!attr(cell, 'office', 'value');
        renderBlocks(cell, td, readOnly);
      }
    }
  }

  function renderBlocks(container, parent, locked = false) {
    let run = null;
    for (const node of container.children) {
      const listStyle = isParagraph(node) && properties(node).list;
      if (listStyle && !is(node, 'text', 'h') && !is(container, 'text', 'list-item')) {
        if (run?.dataset.list !== listStyle) {
          run = html(/bullet|list_20_/i.test(listStyle) ? 'ul' : 'ol', parent);
          run.dataset.list = listStyle;
        }
        renderParagraph(node, html('li', run), locked);
        continue;
      }
      run = null;
      if (isParagraph(node)) renderParagraph(node, parent, locked);
      if (is(node, 'table', 'table')) renderTable(node, parent, locked);
      if (is(node, 'text', 'section')) {
        const section = html('section', parent);
        renderBlocks(node, section, locked || ['true','1'].includes(attr(node, 'text', 'protected')));
      }
      if (is(node, 'text', 'list')) {
        const name = attr(node, 'text', 'style-name');
        const style = [model.body, model.styles].flatMap(doc => all(doc, 'text', 'list-style'))
          .find(item => attr(item, 'style', 'name') === name);
        const list = html(first(style || node, 'text', 'list-level-style-bullet') ? 'ul' : 'ol', parent);
        for (const child of node.children) renderBlocks(child, html('li', list), locked);
      }
    }
  }

  function position(p, end = false) {
    if (!p) return;
    p.focus({preventScroll: true});
    const range = document.createRange();
    range.selectNodeContents(p);
    range.collapse(!end);
    const selection = getSelection();
    selection.removeAllRanges();
    selection.addRange(range);
    p.scrollIntoView({block: 'nearest'});
  }

  function render(focus, end = false) {
    original.clear();
    properties = stylesFor(model);
    active = selected = null;
    canvas.replaceChildren();
    const page = html('article', canvas, 'page');
    renderBlocks(body(), page);
    const blocks = Array.from(canvas.querySelectorAll('.para[contenteditable]'));
    active = blocks.find(p => source.get(p) === focus) || blocks[0];
    if (focus) position(active, end);
    update();
  }

  function update() {
    $('undo').disabled = undo.length === 0;
    $('redo').disabled = redo.length === 0;
    $('style').value = attr(paragraph(), 'text', 'outline-level') || '0';
    const words = Array.from(canvas.querySelectorAll('.para')).reduce((sum, p) =>
      sum + (p.textContent.match(/\S+/gu)?.length || 0), 0);
    $('count').textContent = words.toLocaleString() + (words === 1 ? ' word' : ' words');
    document.title = (dirty ? '• ' : '') + $('filename').value + ' · Writer';
  }

  function snapshot() {
    return {body: xml(model.body), styles: xml(model.styles), manifest: xml(model.manifest),
      files: new Map(model.files), index: Array.from(canvas.querySelectorAll('.para')).indexOf(active)};
  }

  function checkpoint() {
    undo.push(snapshot());
    if (undo.length > 60) undo.shift();
    redo.length = 0;
    typing = null;
    dirty = true;
  }

  function restore(from, to) {
    if (!from.length) return;
    to.push(snapshot());
    const prior = from.pop();
    model = {body: parse(prior.body), styles: parse(prior.styles), manifest: parse(prior.manifest), files: prior.files};
    dirty = true;
    typing = null;
    render();
    const p = canvas.querySelectorAll('.para')[prior.index];
    position(p?.isContentEditable ? p : active, true);
    status('Unsaved changes');
  }

  function change(action) {
    if (!active?.isContentEditable) return status('Select an editable paragraph.', true);
    checkpoint();
    try {
      const target = action(paragraph());
      render(target || paragraph(), true);
      status('Unsaved changes');
    } catch (error) {
      restore(undo, redo);
      redo.length = 0;
      update();
      status(error.message, true);
    }
  }

  function inlineStyle(doc, kind) {
    const properties = {bold: {'fo:font-weight':'bold'}, italic: {'fo:font-style':'italic'},
      underline: {'style:text-underline-style':'solid', 'style:text-underline-width':'auto'}};
    return ensureStyle(doc, 'Hart-' + kind, 'text', {text: properties[kind]});
  }

  // Rebuild only the edited paragraph. Text from the browser always becomes XML text.
  function writeInline(view, target) {
    const doc = target.ownerDocument;
    for (const child of view.childNodes) {
      if (child.nodeType === Node.TEXT_NODE) {
        target.append(textFragment(doc, child.data));
        continue;
      }
      if (child.nodeType !== Node.ELEMENT_NODE) continue;
      const ref = original.get(child.dataset.ref);
      const kind = {B:'bold', STRONG:'bold', I:'italic', EM:'italic', U:'underline'}[child.tagName];
      if (ref || kind) {
        const span = ref ? ref.cloneNode(false) : make(doc, 'text:span', {'text:style-name': inlineStyle(doc, kind)});
        writeInline(child, span);
        target.append(span);
      } else if (child.tagName === 'BR') {
        if (view.childNodes.length > 1) target.append(make(doc, 'text:line-break'));
      } else {
        writeInline(child, target);
      }
    }
  }

  function sync(p) {
    const node = source.get(p);
    node.replaceChildren();
    writeInline(p, node);
    dirty = true;
    status('Unsaved changes');
    update();
  }

  function currentRange() {
    const selection = getSelection();
    if (selection.rangeCount && active?.contains(selection.anchorNode) && active.contains(selection.focusNode)) {
      return selection.getRangeAt(0);
    }
    return selected?.startContainer.isConnected && active?.contains(selected.commonAncestorContainer) ? selected : null;
  }

  function format(kind) {
    const range = currentRange();
    if (!range) return status('Place the cursor in a paragraph first.', true);
    active.focus();
    getSelection().removeAllRanges();
    getSelection().addRange(range);
    if (!range.collapsed) checkpoint();
    document.execCommand(kind);
    typing = null;
  }

  function splitParagraph() {
    const range = currentRange();
    if (!range) return;
    change(node => {
      const doc = node.ownerDocument;
      const item = is(node.parentNode, 'text', 'list-item') ? node.parentNode : null;
      if (item && !active.textContent) return removeList(node);
      range.deleteContents();
      range.setEnd(active, active.childNodes.length);
      const tail = range.extractContents();
      sync(active);
      const next = make(doc, 'text:p', {'text:style-name':'Standard'});
      writeInline(tail, next);
      if (item) {
        const sibling = make(doc, 'text:list-item');
        sibling.append(next);
        item.after(sibling);
      } else {
        node.after(next);
      }
      return next;
    });
  }

  canvas.addEventListener('keydown', event => {
    if (event.key !== 'Backspace' || event.isComposing) return;
    const range = currentRange();
    if (!range?.collapsed) return;
    const before = range.cloneRange();
    before.setStart(active, 0);
    if (before.toString()) return;
    const previous = active.previousElementSibling;
    if (!previous?.matches('.para[contenteditable]')) return;
    event.preventDefault();
    const offset = previous.textContent.length;
    change(node => {
      const target = source.get(previous);
      target.append(...node.childNodes);
      node.remove();
      return target;
    });
    const walker = document.createTreeWalker(active, NodeFilter.SHOW_TEXT);
    let remaining = offset, part;
    while ((part = walker.nextNode())) {
      if (remaining <= part.length) {
        getSelection().collapse(part, remaining);
        break;
      }
      remaining -= part.length;
    }
  });

  function setStyle(level) {
    change(node => {
      const doc = node.ownerDocument;
      const tag = level ? 'text:h' : 'text:p';
      const style = level ? ensureStyle(doc, 'HartHeading' + level, 'paragraph', {
        paragraph: {'fo:margin-top':'0.35cm','fo:margin-bottom':'0.2cm','fo:keep-with-next':'always'},
        text: {'fo:font-weight':'bold','fo:font-size':[0,22,17,14][level] + 'pt'},
      }) : 'Standard';
      const replacement = make(doc, tag, {'text:style-name': style});
      if (level) {
        replacement.setAttributeNS(ns.text, 'text:outline-level', level);
        const headingName = 'Heading_20_' + level;
        const styles = first(model.styles, 'office', 'styles');
        if (styles && !all(styles, 'style', 'style').some(item => attr(item, 'style', 'name') === headingName)) {
          styles.append(make(model.styles, 'style:style', {
            'style:name':headingName, 'style:display-name':'Heading ' + level,
            'style:family':'paragraph', 'style:parent-style-name':'Standard', 'style:default-outline-level':level,
          }));
        }
        const heading = all(automaticStyles(doc), 'style', 'style').find(item => attr(item, 'style', 'name') === style);
        heading.setAttributeNS(ns.style, 'style:parent-style-name', headingName);
      }
      replacement.append(...node.childNodes);
      node.replaceWith(replacement);
      return replacement;
    });
  }

  function removeList(node) {
    const item = node.parentNode, list = item.parentNode;
    if (!is(item, 'text', 'list-item') || !is(list, 'text', 'list') || item.childElementCount !== 1) {
      throw new Error('This nested list item cannot be split.');
    }
    const tail = list.cloneNode(false);
    while (item.nextElementSibling) tail.append(item.nextElementSibling);
    if (tail.childElementCount) list.after(tail);
    list.after(node);
    item.remove();
    if (!list.childElementCount) list.remove();
    return node;
  }

  function toggleList(ordered) {
    change(node => {
      const doc = node.ownerDocument;
      const name = ordered ? 'HartNumbers' : 'HartBullets';
      const container = automaticStyles(doc);
      if (!all(container, 'text', 'list-style').some(n => attr(n, 'style', 'name') === name)) {
        const style = make(doc, 'text:list-style', {'style:name':name});
        const level = ordered ? make(doc, 'text:list-level-style-number',
          {'text:level':1,'style:num-format':'1','style:num-suffix':'.'})
          : make(doc, 'text:list-level-style-bullet', {'text:level':1,'text:bullet-char':'•'});
        level.append(make(doc, 'style:list-level-properties', {'text:space-before':'0.4cm','text:min-label-width':'0.5cm'}));
        style.append(level);
        container.append(style);
      }
      if (is(node.parentNode, 'text', 'list-item')) {
        const list = node.parentNode.parentNode;
        if (attr(list, 'text', 'style-name') === name) return removeList(node);
        list.setAttributeNS(ns.text, 'text:style-name', name);
      } else {
        const list = make(doc, 'text:list', {'text:style-name':name});
        const item = make(doc, 'text:list-item');
        node.replaceWith(list);
        item.append(node);
        list.append(item);
      }
      return node;
    });
  }

  function insertTable(rows, columns) {
    change(node => {
      const doc = node.ownerDocument;
      const table = make(doc, 'table:table', {'table:name': 'Table_' + crypto.randomUUID().slice(0,8)});
      const border = ensureStyle(doc, 'HartCell', 'table-cell', {'table-cell': {'fo:border':'0.5pt solid #8895a5','fo:padding':'0.1cm'}});
      table.append(make(doc, 'table:table-column', {'table:number-columns-repeated': columns}));
      let focus;
      for (let r=0; r<rows; r++) {
        const row = make(doc,'table:table-row');
        for (let c=0; c<columns; c++) {
          const cell = make(doc,'table:table-cell', {'table:style-name':border,'office:value-type':'string'});
          const p = make(doc,'text:p');
          focus ??= p;
          cell.append(p);
          row.append(cell);
        }
        table.append(row);
      }
      node.after(table, make(doc,'text:p'));
      return focus;
    });
  }

  canvas.addEventListener('focusin', event => {
    const p = event.target.closest('.para[contenteditable]');
    if (p && p !== active) {
      active = p;
      typing = selected = null;
      update();
    }
  });
  document.addEventListener('selectionchange', () => {
    const range = currentRange();
    if (range) selected = range.cloneRange();
  });
  canvas.addEventListener('beforeinput', event => {
    if (event.inputType === 'insertParagraph') {
      event.preventDefault();
      splitParagraph();
    } else if (event.inputType === 'historyUndo' || event.inputType === 'historyRedo') {
      event.preventDefault();
      $(event.inputType === 'historyUndo' ? 'undo' : 'redo').click();
    } else if (event.inputType.startsWith('format') || typing !== active) {
      checkpoint();
      typing = active;
    }
  });
  canvas.addEventListener('input', event => {
    if (!source.has(event.target)) return;
    if (typing !== event.target && !event.inputType?.startsWith('format')) checkpoint();
    sync(event.target);
  });
  canvas.addEventListener('paste', event => {
    event.preventDefault();
    const text = event.clipboardData.getData('text/plain').replace(/\r\n?/g, '\n');
    if (!text) return;
    const range = currentRange();
    if (!range) return;
    checkpoint();
    range.deleteContents();
    const inserted = document.createTextNode(text);
    range.insertNode(inserted);
    range.setStartAfter(inserted);
    range.collapse(true);
    sync(active);
  });
  canvas.addEventListener('drop', event => event.preventDefault());
  document.querySelector('.tools').addEventListener('mousedown', event => {
    if (event.target.closest('button')) event.preventDefault();
  });
  document.querySelectorAll('[data-format]').forEach(button => {
    button.onclick = () => format(button.dataset.format);
  });
  $('undo').onclick = () => restore(undo, redo);
  $('redo').onclick = () => restore(redo, undo);
  $('style').onchange = event => setStyle(Number(event.target.value));
  $('bullet').onclick = () => toggleList(false);
  $('number').onclick = () => toggleList(true);
  $('table').onclick = () => {
    $('tableDialog').returnValue = '';
    $('tableDialog').showModal();
  };
  $('tableDialog').onclose = () => {
    if ($('tableDialog').returnValue === 'insert') insertTable(Number($('rows').value), Number($('cols').value));
  };

  function install(next, name) {
    model = next;
    dirty = false;
    undo.length = redo.length = 0;
    typing = null;
    $('filename').value = name;
    render();
    position(active);
    status('Ready');
  }

  const canReplace = () => !dirty || confirm('Discard your unsaved changes?');
  $('new').onclick = () => {
    if (canReplace()) install(newDocument(), 'Untitled.odt');
  };
  $('open').onclick = () => $('file').click();
  $('file').onchange = async () => {
    const file = $('file').files[0];
    $('file').value = '';
    if (!file || !canReplace()) return;
    document.body.inert = true;
    try {
      if (file.size > 64 * 1024 * 1024) throw new Error('Choose a file smaller than 64 MiB.');
      const next = openDocument(engine, new Uint8Array(await file.arrayBuffer()));
      install(next, file.name);
      status('Opened ' + file.name);
    } catch (error) {
      status(error.message, true);
    } finally {
      document.body.inert = false;
    }
  };
  $('save').onclick = () => {
    try {
      const data = saveDocument(engine, model);
      const link = document.createElement('a');
      link.download = ($('filename').value.trim() || 'Untitled').replace(/\.odt$/i, '') + '.odt';
      link.href = URL.createObjectURL(new Blob([data], {type: ODT}));
      link.click();
      setTimeout(() => URL.revokeObjectURL(link.href), 30000);
      dirty = false;
      typing = null;
      update();
      status('Downloaded ' + link.download);
    } catch (error) {
      status(error.message, true);
    }
  };
  window.addEventListener('beforeunload', event => {
    if (dirty) { event.preventDefault(); event.returnValue = ''; }
  });
  document.addEventListener('keydown', event => {
    if (!(event.ctrlKey || event.metaKey) || document.querySelector('dialog[open]')) return;
    const key = event.key.toLowerCase();
    if (key === 's' || key === 'o') {
      event.preventDefault();
      $(key === 's' ? 'save' : 'open').click();
    } else if (key === 'z' || key === 'y') {
      event.preventDefault();
      $(key === 'y' || event.shiftKey ? 'redo' : 'undo').click();
    }
  });
  install(newDocument(), 'Untitled.odt');
})();
