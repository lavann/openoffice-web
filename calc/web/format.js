'use strict';

// Author the same ODF styles that CalcDisplay reads on open. Each edit derives
// a new automatic style, leaving other cells sharing the old style untouched.
function createFormatCatalog({ ns, attr, is, elements, definitions, formats, resolve, styleProperties, readFormat, fonts, computed }) {
  const serializer = new XMLSerializer();
  let serial = 0, fitted = false, conditions = false;
  const set = (node, key, value) => node.setAttributeNS(ns[key.split(':')[0]], key, String(value));
  const make = (name, fields = {}) => {
    const node = document.createElementNS(ns[name.split(':')[0]], name);
    for (const [key, value] of Object.entries(fields)) set(node, key, value);
    return node;
  };
  function numberStyle(name, type, digits, currency) {
    const tag = ({ percent: 'percentage', currency: 'currency', date: 'date', time: 'time' })[type] || 'number';
    const node = make('number:' + tag + '-style', { 'style:name': name });
    const add = (part, text, fields) => {
      const child = make('number:' + part, fields);
      if (text) child.textContent = text;
      node.append(child);
    };
    if (type === 'date' || type === 'time') {
      const date = type === 'date';
      (date ? ['year', 'month', 'day'] : ['hours', 'minutes', 'seconds']).forEach((part, i) => {
        if (i) add('text', date ? '-' : ':');
        add(part, '', { 'number:style': 'long' });
      });
    } else {
      if (type === 'currency') {
        const country = ({ '£': 'GB', '€': 'IE', '$': 'US', '¥': 'JP' })[currency] || 'GB';
        add('currency-symbol', currency, { 'number:language': country === 'JP' ? 'ja' : 'en', 'number:country': country });
      }
      const fields = { 'number:min-integer-digits': 1, 'number:decimal-places': digits };
      if (type === 'currency' || type === 'grouped') fields['number:grouping'] = true;
      add('number', '', fields);
      if (type === 'percent') add('text', '%');
    }
    return node;
  }
  const family = 'table-cell:';
  const created = new Map(), choices = new Map();
  const presets = [
    ['Positive', '#145139', '#d9f3e4'], ['Warning', '#784810', '#ffedbf'],
    ['Negative', '#902338', '#ffe0e4'], ['Highlight', '#254999', '#dfeaff'],
  ];
  for (const [label, ink, fill] of presets) {
    const name = 'Hart' + label;
    choices.set(name, label);
    if (definitions.has(family + name)) continue;
    const node = make('style:style', { 'style:name': name, 'style:family': 'table-cell', 'style:parent-style-name': 'Default' });
    node.append(make('style:table-cell-properties', { 'fo:background-color': fill }),
      make('style:text-properties', { 'fo:color': ink, 'fo:font-weight': 'bold' }));
    created.set(name, serializer.serializeToString(node));
    definitions.set(family + name, { node, props: styleProperties(node, fonts), parent: 'Default' });
  }
  for (const [key, entry] of definitions) {
    if (entry.automatic || !key.startsWith(family)) continue;
    const name = key.slice(family.length);
    if (!choices.has(name)) choices.set(name, attr(entry.node, 'style', 'display-name') || name);
  }
  const mappings = node => elements(node).filter(n => is(n, 'style', 'map'));
  function rules(name) {
    const node = definitions.get(family + name)?.node;
    return mappings(node).map(map => ({
      expression: attr(map, 'style', 'condition'), target: attr(map, 'style', 'apply-style-name'),
      base: attr(map, 'style', 'base-cell-address'),
    }));
  }
  function derive(base, patch) {
    const previous = definitions.get(family + base);
    const direct = previous?.automatic && !patch.clear;
    const node = direct ? previous.node.cloneNode(true) : make('style:style', {
      'style:family': 'table-cell', 'style:parent-style-name': patch.clear ? 'Default' : base || 'Default',
    });
    let name;
    do { name = 'hf_' + (++serial); } while (definitions.has(family + name) || formats.has(name + '_num'));
    set(node, 'style:name', name);
    node.removeAttributeNS(ns.style, 'display-name');
    const part = type => {
      const found = elements(node).find(n => is(n, 'style', type));
      if (found) return found;
      const child = make('style:' + type);
      const order = ['table-cell-properties', 'paragraph-properties', 'text-properties', 'map'];
      node.insertBefore(child, elements(node).find(n => order.indexOf(n.localName) > order.indexOf(type)) || null);
      return child;
    };
    const cell = () => part('table-cell-properties'), text = () => part('text-properties');
    if (patch.named) {
      set(node, 'style:parent-style-name', patch.named);
      // Remove only the direct fields supplied by this style. Keep number
      // formats, conditional maps, borders and other independent settings.
      for (const key of ['font-name', 'use-window-font-color', 'text-underline-style']) text().removeAttributeNS(ns.style, key);
      for (const key of ['font-family', 'font-size', 'font-weight', 'font-style', 'color']) text().removeAttributeNS(ns.fo, key);
      cell().removeAttributeNS(ns.fo, 'background-color');
    }
    if (patch.font) {
      text().removeAttributeNS(ns.style, 'font-name');
      set(text(), 'fo:font-family', patch.font);
    }
    if (patch.size) set(text(), 'fo:font-size', patch.size + 'pt');
    if ('bold' in patch) set(text(), 'fo:font-weight', patch.bold ? 'bold' : 'normal');
    if ('italic' in patch) set(text(), 'fo:font-style', patch.italic ? 'italic' : 'normal');
    if ('underline' in patch) set(text(), 'style:text-underline-style', patch.underline ? 'solid' : 'none');
    if ('strike' in patch) set(text(), 'style:text-line-through-style', patch.strike ? 'solid' : 'none');
    if (patch.ink) {
      text().removeAttributeNS(ns.style, 'use-window-font-color');
      set(text(), 'fo:color', patch.ink);
    }
    if (patch.fill) set(cell(), 'fo:background-color', patch.fill);
    if (patch.border) {
      for (const side of ['', '-left', '-right', '-bottom', '-top']) {
        cell().removeAttributeNS(ns.fo, 'border' + side);
        cell().removeAttributeNS(ns.style, 'border-line-width' + side);
      }
      set(cell(), 'fo:border', patch.border === 'all' ? '0.75pt solid ' + patch.edge : 'none');
      if (patch.border === 'bottom') set(cell(), 'fo:border-bottom', '0.75pt solid ' + patch.edge);
    }
    if (patch.align) {
      set(cell(), 'style:text-align-source', patch.align === 'auto' ? 'value-type' : 'fix');
      if (patch.align === 'auto') part('paragraph-properties').removeAttributeNS(ns.fo, 'text-align');
      else set(part('paragraph-properties'), 'fo:text-align', patch.align);
    }
    if (patch.vertical) set(cell(), 'style:vertical-align', patch.vertical);
    if ('rotation' in patch) set(cell(), 'style:rotation-angle', (Number(patch.rotation) + 360) % 360);
    if ('wrap' in patch) set(cell(), 'fo:wrap-option', patch.wrap ? 'wrap' : 'no-wrap');
    if ('fit' in patch) set(cell(), 'style:shrink-to-fit', patch.fit);
    let data = direct && previous.data ? previous.data.cloneNode(true) : null;
    if (patch.number) {
      data = patch.number === 'general' ? make('number:number-style') : numberStyle(name + '_num', patch.number, patch.digits, patch.currency);
      if (patch.number === 'general') data.append(make('number:number', { 'number:min-integer-digits': 1 }));
      node.removeAttributeNS(ns.style, 'data-style-name');
    }
    if (data) {
      set(data, 'style:name', name + '_num');
      set(node, 'style:data-style-name', name + '_num');
    }
    if (patch.rules) {
      for (const map of mappings(node)) map.remove();
      for (const rule of patch.rules) node.append(make('style:map', {
        'style:condition': rule.expression, 'style:apply-style-name': rule.target,
        'style:base-cell-address': rule.base,
      }));
    }
    return { name, node, data };
  }
  function register({ name, node, data }) {
    if (data) formats.set(name + '_num', readFormat(data));
    const props = styleProperties(node, fonts);
    conditions ||= !!props.conditions;
    fitted ||= !!(props.wrap || props.shrinkToFit);
    definitions.set(family + name, { props, parent: attr(node, 'style', 'parent-style-name'), node, automatic: true, data });
    const xml = (data ? serializer.serializeToString(data) : '') + serializer.serializeToString(node);
    const named = mappings(node).map(map => created.get(attr(map, 'style', 'apply-style-name'))).filter(Boolean);
    return [name + '\n' + xml, ...new Set(named)].join('\x1f');
  }
  const customKey = /^HartCell_\d+$/;
  const loaded = new Map([...choices].filter(([name]) => customKey.test(name))
    .map(([name, label]) => [name, { label, definition: definitions.get(family + name) }]));
  let applied = '{}';
  function syncNamed(edits = {}) {
    const next = JSON.stringify(edits);
    if (next === applied) return;
    for (const name of [...choices.keys()]) {
      if (!customKey.test(name)) continue;
      choices.delete(name);
      definitions.delete(family + name);
    }
    for (const [name, item] of loaded) {
      choices.set(name, item.label);
      definitions.set(family + name, item.definition);
    }
    for (const [name, xml] of Object.entries(edits)) {
      const node = new DOMParser().parseFromString(xml, 'application/xml').documentElement;
      if (!is(node, 'style', 'style') || attr(node, 'style', 'name') !== name) throw new Error('Invalid style definition.');
      choices.set(name, attr(node, 'style', 'display-name') || name);
      definitions.set(family + name, { node, props: styleProperties(node, fonts), parent: 'Default' });
    }
    computed.clear();
    applied = next;
  }
  function namedStyle(name, label, patch) {
    if (!name) {
      let n = 1;
      while (definitions.has(family + 'HartCell_' + n)) n++;
      name = 'HartCell_' + n;
    }
    if (!customKey.test(name)) throw new Error('Choose a user-created style.');
    const { node } = derive('Default', patch);
    set(node, 'style:name', name);
    set(node, 'style:display-name', label);
    return [name, serializer.serializeToString(node)];
  }
  function assigned(name) {
    const parent = definitions.get(family + name)?.parent;
    return customKey.test(name) ? name : customKey.test(parent) ? parent : '';
  }
  function namedChoices() {
    return [...choices].filter(([name]) => customKey.test(name));
  }
  return { derive, register, choices, rules, syncNamed, namedStyle, namedChoices, assigned, get conditional() { return conditions; }, get fitted() { return fitted; }, resolve: name => resolve('table-cell', name) };
}
