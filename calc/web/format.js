'use strict';

// Author the same ODF styles that CalcDisplay reads on open. Each edit derives
// a new automatic style, leaving other cells sharing the old style untouched.
function createFormatCatalog({ ns, attr, is, elements, definitions, formats, resolve, styleProperties, readFormat, fonts }) {
  const serializer = new XMLSerializer();
  let serial = 0, fitted = false;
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
    return { name, node, data };
  }
  function register({ name, node, data }) {
    if (data) formats.set(name + '_num', readFormat(data));
    const props = styleProperties(node, fonts);
    fitted ||= !!(props.wrap || props.shrinkToFit);
    definitions.set(family + name, { props, parent: attr(node, 'style', 'parent-style-name'), node, automatic: true, data });
    const xml = (data ? serializer.serializeToString(data) : '') + serializer.serializeToString(node);
    return name + '\n' + xml;
  }
  return { derive, register, get fitted() { return fitted; }, resolve: name => resolve('table-cell', name) };
}
