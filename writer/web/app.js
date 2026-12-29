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
    } else if (is(node, 'text', 'soft-page-break')) {
      // Layout hints are recomputed by Writer after a paragraph edit.
      return;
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
      if (is(node, 'draw', 'frame')) {
        renderImage(node, field);
      } else if (is(node, 'text', 'note')) {
        field.classList.add('note');
        field.textContent = first(node, 'text', 'note-citation')?.textContent || '*';
        field.title = plain(node);
      } else if (node.namespaceURI === ns.text && ['change','change-start','change-end','soft-page-break'].includes(node.localName)) {
        field.hidden = true;
      } else {
        field.textContent = node.textContent || '\u200b';
      }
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
        const readOnly = locked || ['true', '1'].includes(attr(cell, 'table', 'protected'))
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
        const section = document.createDocumentFragment();
        renderBlocks(node, section, locked || ['true','1'].includes(attr(node, 'text', 'protected')));
        for (const child of section.children) {
          child.dataset.section ||= attr(node, 'text', 'name');
        }
        parent.append(section);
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


  const images = new Map();
  let pageStyle;
  function masterPage() {
    return first(model.styles, 'style', 'master-page');
  }

  function pageDimensions() {
    const master = masterPage();
    const layouts = all(model.styles, 'style', 'page-layout');
    const layout = layouts.find(n => attr(n, 'style', 'name') === attr(master, 'style', 'page-layout-name')) || layouts[0];
    const props = layout && first(layout, 'style', 'page-layout-properties');
    const dimension = (key, fallback) => {
      const value = attr(props, 'fo', key);
      return /^[\d.]+(mm|cm|in|pt)$/.test(value) ? value : fallback;
    };
    const width = dimension('page-width', '210mm');
    const height = dimension('page-height', '297mm');
    const margin = dimension('margin', '20mm');
    const edges = ['top', 'right', 'bottom', 'left'].map(side => dimension('margin-' + side, margin));
    if (!pageStyle) pageStyle = html('style', document.head);
    pageStyle.textContent = '@page { size: ' + width + ' ' + height + '; margin: 0 }';
    return {width, height, edges};
  }

  function plain(node) {
    if (!node) return '';
    if (node.nodeType === Node.TEXT_NODE) return node.data;
    if (is(node, 'text', 's')) return ' '.repeat(Math.min(65536, Number(attr(node, 'text', 'c')) || 1));
    if (is(node, 'text', 'tab')) return '\t';
    if (is(node, 'text', 'line-break')) return '\n';
    return Array.from(node.childNodes, plain).join('');
  }

  function decoratePage(page, kind) {
    const master = masterPage();
    const region = master && first(master, 'style', kind);
    if (!region || attr(region, 'style', 'display') === 'false') return;
    const area = html('div', page, 'running ' + kind);
    area.textContent = all(region, 'text', 'p').map(plain).join('\n');
  }

  function paginate() {
    const {width, height, edges} = pageDimensions();
    const staging = document.createDocumentFragment();
    renderBlocks(body(), staging);
    let page, notes;
    function addPage() {
      page = html('article', canvas, 'page');
      page.style.width = width;
      page.style.minHeight = height;
      page.style.padding = edges.join(' ');
      decoratePage(page, 'header');
      notes = html('aside', page, 'notes');
      decoratePage(page, 'footer');
    }
    addPage();
    for (const block of Array.from(staging.children)) {
      const paragraph = block.matches('.para') ? block : block.querySelector('.para');
      const node = source.get(paragraph);
      if (node && properties(node)['break-before'] === 'page' && notes.previousElementSibling
        && !notes.previousElementSibling.classList.contains('header')) addPage();
      notes.before(block);
      for (const anchor of block.querySelectorAll('.note')) {
        const note = original.get(anchor.dataset.ref);
        const entry = html('div', notes);
        entry.textContent = anchor.textContent + '  ' + plain(first(note, 'text', 'note-body'));
      }
    }
  }

  function renderImage(frame, parent) {
    const graphic = first(frame, 'draw', 'image');
    if (!graphic) return;
    const path = attr(graphic, 'xlink', 'href').replace(/^\.\//, '');
    const data = model.files.get(path);
    const types = {png:'image/png', jpg:'image/jpeg', jpeg:'image/jpeg', gif:'image/gif', webp:'image/webp'};
    const mime = types[path.split('.').pop().toLowerCase()];
    if (!data || !mime || !mime.startsWith?.('image/')) {
      parent.textContent = '[Image]';
      return;
    }
    if (!images.has(path)) images.set(path, URL.createObjectURL(new Blob([data], {type:mime})));
    const img = html('img', parent);
    img.alt = first(frame, 'svg', 'title')?.textContent || attr(frame,'draw','name') || 'Document image';
    img.src = images.get(path);
    for (const dimension of ['width', 'height']) {
      const size = attr(frame, 'svg', dimension);
      if (/^[\d.]+(mm|cm|pt|in|px)$/.test(size)) img.style[dimension] = size;
    }
  }

  function addPageBreak() {
    change(node => {
      if (node.parentNode !== body()) throw new Error('Insert a page break from a body paragraph.');
      const doc = node.ownerDocument;
      const style = ensureStyle(doc, 'HartPageBreak', 'paragraph', {paragraph:{'fo:break-before':'page'}});
      const next = make(doc, 'text:p', {'text:style-name':style});
      node.after(next);
      return next;
    });
  }

  async function insertImage(file) {
    if (!file || !active) return;
    if (!['image/png', 'image/jpeg'].includes(file.type) || file.size > 12 * 1024 * 1024) {
      return status('Choose a PNG or JPEG up to 12 MiB.', true);
    }
    document.body.inert = true;
    try {
      const data = new Uint8Array(await file.arrayBuffer());
      const image = await createImageBitmap(file);
      const width = Math.min(15, image.width * 2.54 / 96);
      const height = width * image.height / image.width;
      image.close();
      change(node => {
        const doc = node.ownerDocument;
        const id = crypto.randomUUID();
        const path = 'Pictures/' + id + (file.type === 'image/png' ? '.png' : '.jpg');
        model.files.set(path, data);
        model.manifest.documentElement.append(make(model.manifest, 'manifest:file-entry',
          {'manifest:full-path':path,'manifest:media-type':file.type}));
        const p = make(doc,'text:p');
        const frame = make(doc,'draw:frame', {'draw:name':'Image-' + id, 'text:anchor-type':'as-char',
          'svg:width':width.toFixed(4)+'cm','svg:height':height.toFixed(4)+'cm'});
        frame.append(make(doc,'draw:image', {'xlink:href':path, 'xlink:type':'simple',
          'xlink:show':'embed','xlink:actuate':'onLoad'}));
        p.append(frame);
        const next = make(doc, 'text:p');
        node.after(p, next);
        return next;
      });
    } catch (error) {
      status('Could not insert the image. ' + error.message, true);
    } finally {
      document.body.inert = false;
    }
  }

  function editRunning(kind) {
    const master = masterPage();
    if (!master) return status('This file has no editable page style.', true);
    const region = first(master, 'style', kind);
    if (region && (region.childElementCount > 1 || Array.from(region.children).some(p => !isParagraph(p)
      || Array.from(p.children).some(n => !is(n, 'text', 's'))))) {
      return status('This page style contains rich fields. Its original content is preserved.', true);
    }
    askText('Page ' + kind, plain(region), value => {
      change(node => {
        const doc = model.styles;
        const target = region || make(doc,'style:' + kind);
        if (!value) {
          target.remove();
          return node;
        }
        const p = make(doc,'text:p');
        p.append(textFragment(doc, value));
        target.replaceChildren(p);
        target.removeAttributeNS(ns.style,'display');
        if (!region) {
          if (kind === 'header') master.prepend(target);
          else master.append(target);
        }
        return node;
      });
    });
  }

  function askText(label, value, apply) {
    const dialog = $('textDialog');
    $('textTitle').textContent = label;
    $('entry').value = value;
    dialog.returnValue = '';
    dialog.onclose = () => {
      if (dialog.returnValue === 'apply') apply($('entry').value);
    };
    dialog.showModal();
    $('entry').focus();
  }

  function addNote() {
    const range = currentRange()?.cloneRange();
    if (!range || paragraph()?.ownerDocument !== model.body) return status('Select some text or place the cursor first.', true);
    range.collapse(false);
    askText('Footnote', '', value => {
      if (!value) return;
      change(node => {
        const doc = node.ownerDocument;
        const tail = range.cloneRange();
        tail.setEnd(active, active.childNodes.length);
        const after = tail.extractContents();
        sync(active);
        const note = make(doc, 'text:note', {'text:id':'ftn' + crypto.randomUUID(), 'text:note-class':'footnote'});
        const citation = make(doc,'text:note-citation');
        citation.textContent = String(all(doc, 'text', 'note').length + 1);
        const content = make(doc,'text:note-body');
        const p = make(doc, 'text:p', {'text:style-name':'Footnote'});
        p.append(textFragment(doc, value));
        content.append(p);
        note.append(citation, content);
        node.append(note);
        writeInline(after, node);
        const next = make(doc,'text:p');
        node.after(next);
        return next;
      });
    });
  }

  $('break').onclick = addPageBreak;
  $('section').onclick = () => askText('Section name', '', name => {
    if (!name.trim()) return;
    change(node => {
      if (node.parentNode !== body()) throw new Error('Choose a paragraph outside a section or table.');
      if (all(model.body, 'text', 'section').some(section => attr(section, 'text', 'name') === name)) {
        throw new Error('Choose a unique section name.');
      }
      const section = make(model.body, 'text:section', {'text:name':name});
      node.replaceWith(section);
      section.append(node);
      if (!section.nextElementSibling) section.after(make(model.body, 'text:p'));
      return node;
    });
  });
  $('footnote').onclick = addNote;
  $('header').onclick = () => editRunning('header');
  $('footer').onclick = () => editRunning('footer');
  $('print').onclick = () => window.print();
  $('addImage').onclick = () => $('image').click();
  $('image').onchange = () => {
    const file = $('image').files[0];
    $('image').value = '';
    insertImage(file);
  };

  // Single-paragraph redlines are resolved against their XML anchors. More complex
  // ranges remain in the package, with the affected paragraphs locked for editing.
  function changes() {
    const records = first(body(), 'text', 'tracked-changes');
    if (!records) return [];
    const markers = new Map();
    for (const kind of ['change','change-start','change-end']) {
      for (const node of all(body(), 'text', kind)) {
        const id = attr(node,'text','change-id');
        if (!markers.has(id)) markers.set(id, {});
        markers.get(id)[kind] = node;
      }
    }
    return all(records,'text','changed-region').map(region => {
      const edit = region.firstElementChild;
      const id = attr(region, 'text', 'id');
      const anchors = markers.get(id) || {};
      const insertion = is(edit,'text','insertion');
      const start = insertion ? anchors['change-start'] : anchors.change;
      const end = insertion ? anchors['change-end'] : start;
      const parent = start?.parentElement;
      const removed = edit && Array.from(edit.children).filter(isParagraph);
      const supports = insertion || (is(edit,'text','deletion') && removed.length === 1);
      const allowed = supports && isParagraph(parent) && end?.parentElement === parent
        && !protectedAncestor(parent) && !attr(records, 'text', 'protection-key');
      let value = '', resolvable = !!allowed;
      const nodes = [];
      if (insertion && allowed) {
        let node = start.nextSibling;
        while (node && node !== end) {
          if (node.namespaceURI === ns.text && node.localName.startsWith('change')) resolvable = false;
          nodes.push(node);
          value += plain(node);
          node = node.nextSibling;
        }
        if (!node) resolvable = false;
      } else if (removed?.length) {
        value = removed.map(plain).join('\n');
      }
      const creator = first(region,'dc','creator')?.textContent;
      return { region, insertion, start, end, nodes, removed, value, creator, resolvable, parent };
    });
  }

  function protectedAncestor(node) {
    for (let current = node; current; current = current.parentElement) {
      if (['true','1'].includes(attr(current,'text','protected')) ||
          ['true','1'].includes(attr(current,'table','protected'))) return true;
    }
    return false;
  }

  function resolveChange(item, accept) {
    if (!item.resolvable || !item.region.isConnected) return;
    checkpoint();
    if (!accept) {
      if (item.insertion) {
        for (const node of item.nodes) node.remove();
      } else {
        item.start.before(...item.removed[0].childNodes);
      }
    }
    if (item.insertion) item.end.remove();
    item.start.remove();
    const records = item.region.parentElement;
    item.region.remove();
    if (!records.childElementCount) records.remove();
    render(item.parent);
    status('Unsaved changes');
  }

  function refreshReview() {
    const items = changes();
    const panel = $('changes');
    panel.replaceChildren();
    $('review').textContent = 'Review' + (items.length ? ' (' + items.length + ')' : '');
    if (!items.length) panel.textContent = 'No pending changes';
    for (const item of items) {
      const entry = html('section', panel, 'revision');
      const title = item.insertion ? 'Insertion' : is(item.region.firstElementChild,'text','deletion') ? 'Deletion' : 'Change';
      html('strong', entry).textContent = title + (item.creator ? ' · ' + item.creator : '');
      html('p', entry).textContent = item.value;
      if (!item.resolvable) {
        html('small', entry).textContent = 'Review this range in the original editor.';
        continue;
      }
      for (const accept of [true, false]) {
        const button = html('button', entry);
        button.type = 'button';
        button.textContent = accept ? 'Accept' : 'Reject';
        button.onclick = () => resolveChange(item, accept);
      }
    }
  }

  function suggest() {
    const node = paragraph();
    if (!node || protectedAncestor(node)) return status('Choose an editable paragraph first.', true);
    const current = plain(node);
    if (current.length > 2048 || current.includes('\n')) return status('Choose a single short paragraph.', true);
    askText('Suggest replacement for this paragraph', current, value => {
      if (value === current) return;
      change(p => {
        const doc = model.body;
        let records = first(body(), 'text', 'tracked-changes');
        if (attr(records, 'text', 'protection-key')) throw new Error('These revisions are protected.');
        if (!records) {
          records = make(doc, 'text:tracked-changes');
          body().prepend(records);
        }
        function record(kind) {
          const id = 'ct' + crypto.randomUUID().replaceAll('-', '');
          const region = make(doc, 'text:changed-region', {'text:id':id});
          region.setAttributeNS('http://www.w3.org/XML/1998/namespace', 'xml:id', id);
          const edit = make(doc, 'text:' + kind);
          const meta = make(doc, 'office:change-info');
          const author = make(doc, 'dc:creator');
          author.textContent = 'Hart Office';
          const date = make(doc, 'dc:date');
          date.textContent = new Date().toISOString().slice(0,19);
          meta.append(author, date);
          edit.append(meta);
          region.append(edit);
          records.append(region);
          return {edit, marker: kind => make(doc, 'text:' + kind, {'text:change-id':id})};
        }
        if (current) {
          const deletion = record('deletion');
          const old = make(doc, 'text:p', {'text:style-name':attr(p,'text','style-name') || 'Standard'});
          old.append(...p.childNodes);
          deletion.edit.append(old);
          p.append(deletion.marker('change'));
        }
        if (value) {
          const insertion = record('insertion');
          p.append(insertion.marker('change-start'), textFragment(doc,value), insertion.marker('change-end'));
        }
        return p;
      });
      $('reviewDialog').showModal();
    });
  }
  $('suggest').onclick = suggest;
  $('review').onclick = () => $('reviewDialog').showModal();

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
    for (const url of images.values()) URL.revokeObjectURL(url);
    images.clear();
    paginate();
    refreshReview();
    const blocks = Array.from(canvas.querySelectorAll('.para[contenteditable]'));
    active = blocks.find(p => source.get(p) === focus) || blocks[0];
    if (focus && !$('reviewDialog').open) position(active, end);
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
    const updated = node.ownerDocument.createDocumentFragment();
    writeInline(p, updated);
    node.replaceChildren(updated);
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

  function formatParagraph(node, family, size, alignment) {
    const doc = node.ownerDocument;
    const current = attr(node, 'text', 'style-name') || 'Standard';
    const styles = automaticStyles(doc);
    // Automatic styles can only inherit named styles. Copy current direct properties first.
    const existing = Array.from(styles.children).find(style =>
      attr(style, 'style', 'family') === 'paragraph' && attr(style, 'style', 'name') === current);
    const style = existing ? existing.cloneNode(true)
      : make(doc, 'style:style', {'style:family':'paragraph', 'style:parent-style-name':current});
    const name = 'HartP' + crypto.randomUUID().replaceAll('-', '');
    style.setAttributeNS(ns.style, 'style:name', name);
    function group(type) {
      const match = first(style, 'style', type);
      if (match) return match;
      const block = make(doc, 'style:' + type);
      if (type === 'paragraph-properties') style.prepend(block);
      else style.append(block);
      return block;
    }
    if (alignment) group('paragraph-properties').setAttributeNS(ns.fo, 'fo:text-align', alignment);
    if (size) group('text-properties').setAttributeNS(ns.fo, 'fo:font-size', size + 'pt');
    if (family) {
      let fonts = first(doc, 'office', 'font-face-decls');
      if (!fonts) {
        fonts = make(doc, 'office:font-face-decls');
        styles.before(fonts);
      }
      if (!all(fonts, 'style', 'font-face').some(font => attr(font, 'style', 'name') === family)) {
        fonts.append(make(doc, 'style:font-face', {'style:name':family, 'svg:font-family':family}));
      }
      group('text-properties').setAttributeNS(ns.style, 'style:font-name', family);
    }
    styles.append(style);
    node.setAttributeNS(ns.text, 'text:style-name', name);
    return node;
  }

  $('paragraph').onclick = () => {
    const dialog = $('paragraphDialog');
    dialog.querySelector('form').reset();
    dialog.returnValue = '';
    dialog.showModal();
  };
  $('paragraphDialog').onclose = () => {
    if ($('paragraphDialog').returnValue !== 'apply') return;
    const values = [$('font').value, $('size').value, $('align').value];
    if (values.some(Boolean)) change(node => formatParagraph(node, ...values));
  };
  const options = $('insertOptions');
  options.addEventListener('beforetoggle', event => {
    if (event.newState === 'open') {
      const anchor = $('insertMenu').getBoundingClientRect();
      options.style.top = Math.min(anchor.bottom + 3, Math.max(0, window.innerHeight - 285)) + 'px';
      options.style.left = Math.max(0, Math.min(anchor.left, window.innerWidth - 198)) + 'px';
    }
  });
  options.addEventListener('click', event => {
    if (event.target.closest('button')) options.hidePopover();
  }, true);
  canvas.addEventListener('click', event => {
    if (event.target.matches('.page')) {
      const blocks = event.target.querySelectorAll('.para[contenteditable]');
      position(blocks[blocks.length - 1], true);
    }
  });
  canvas.addEventListener('keydown', event => {
    if (event.isComposing || event.shiftKey && event.key !== 'Tab') return;
    const range = currentRange();
    if (!range?.collapsed) return;
    const backwards = event.key === 'ArrowUp' || event.key === 'ArrowLeft';
    const forward = event.key === 'ArrowDown' || event.key === 'ArrowRight';
    const table = event.key === 'Tab' && active.closest('table');
    if (!table && !backwards && !forward) return;
    if (!table) {
      const partial = range.cloneRange();
      if (backwards) partial.setStart(active, 0);
      else partial.setEnd(active, active.childNodes.length);
      if (partial.toString()) return;
    }
    const blocks = Array.from((table || canvas).querySelectorAll('.para[contenteditable]'));
    const direction = backwards || (table && event.shiftKey) ? -1 : 1;
    const next = blocks[blocks.indexOf(active) + direction];
    if (next) {
      event.preventDefault();
      position(next, backwards);
    }
  });

  function exampleDocument() {
    const example = newDocument();
    const doc = example.body;
    const root = first(doc, 'office', 'text');
    const heading = ensureStyle(doc, 'HartExampleTitle', 'paragraph', {
      paragraph: {'fo:margin-bottom':'0.5cm'},
      text: {'fo:font-size':'26pt', 'fo:font-weight':'bold', 'fo:color':'#204679'},
    });
    const title = make(doc, 'text:h', {'text:outline-level':1, 'text:style-name':heading});
    title.textContent = 'Field notes from Stockholm';
    const lead = make(doc, 'text:p');
    lead.textContent = 'The survey team visited three waterfront sites to check the new walking routes. The harbour path was the busiest before noon.';
    const data = make(doc, 'table:table', {'table:name':'Visits'});
    const border = ensureStyle(doc, 'HartCell', 'table-cell', {'table-cell': {'fo:border':'0.5pt solid #8895a5','fo:padding':'0.1cm'}});
    data.append(make(doc,'table:table-column', {'table:number-columns-repeated':2}));
    for (const values of [['Site', 'Visitors'], ['Harbour', '54'], ['Old Town', '42'], ['Canal', '36']]) {
      const row = make(doc, 'table:table-row');
      for (const value of values) {
        const cell = make(doc, 'table:table-cell', {'table:style-name':border,'office:value-type':'string'});
        const p = make(doc, 'text:p');
        p.textContent = value;
        cell.append(p);
        row.append(cell);
      }
      data.append(row);
    }
    const end = make(doc, 'text:p');
    end.textContent = 'Next visit: repeat the count in the afternoon and compare the routes.';
    root.replaceChildren(title, lead, data, end);
    return example;
  }
  $('example').onclick = () => {
    if (canReplace()) install(exampleDocument(), 'Field notes.odt');
  };

  function install(next, name) {
    model = next;
    render();
    dirty = false;
    undo.length = redo.length = 0;
    typing = null;
    $('filename').value = name;
    update();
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
      const previous = model;
      try {
        install(next, file.name);
      } catch (error) {
        model = previous;
        render();
        throw error;
      }
      status('Opened ' + file.name);
    } catch (error) {
      status(error.message, true);
    } finally {
      document.body.inert = false;
      if (active) position(active);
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
