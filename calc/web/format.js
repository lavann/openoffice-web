'use strict';

// Author the same ODF styles that CalcDisplay reads on open. Each edit derives
// a new automatic style, leaving other cells sharing the old style untouched.
function createFormatCatalog({ ns, attr, is, elements, definitions, formats, resolve, styleProperties, readFormat, formatValue, fonts, computed }) {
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
  // Convert the entered pattern to ODF elements. Both the preview and the
  // saved cell go back through readFormat, including negative and zero maps.
  function compileCode(name, source) {
    const fail = message => { throw new Error(message); };
    if (!source.trim() || source.length > 256 || /[\u0000-\u001f]/.test(source)) fail('Enter a format code of up to 256 characters.');
    const sections = [[]];
    let quoted = false;
    const literal = text => sections.at(-1).push({ text });
    for (let i = 0; i < source.length; i++) {
      const char = source[i];
      if (char === '"') quoted = !quoted;
      else if (quoted) literal(char);
      else if (char === '\\') {
        if (++i === source.length) fail('Enter the escaped character.');
        literal(source[i]);
      } else if (char === ';') sections.push([]);
      else sections.at(-1).push({ token: char });
    }
    if (quoted || sections.length > 3) fail('Close quotes and use up to three sections for positive, negative and zero.');
    const colours = { red:'#ff0000', blue:'#0000ff', green:'#008000', black:'#000000',
      white:'#ffffff', yellow:'#ffff00', magenta:'#ff00ff', cyan:'#00ffff' };
    function section(parts, index) {
      // Literal characters use a sentinel that cannot occur in a valid code.
      const tokens = parts.map(p => p.token ?? '\0').join('');
      const colour = /^\[(?!H{1,2}\]|M{1,2}\]|S{1,2}\])([a-z]+)\]/i.exec(tokens);
      const start = colour?.[0].length || 0;
      const pattern = tokens.slice(start);
      const date = /[dy]/i.test(pattern);
      const elapsed=/^\[(H{1,2}|M{1,2}|S{1,2})\]/i.exec(pattern);
      const time = !!elapsed || /[hs]/i.test(pattern);
      if (elapsed && (date || /AM\/PM/i.test(pattern))) fail('Use elapsed time without calendar or AM/PM fields.');
      if (elapsed) {
        const rest=pattern.slice(elapsed[0].length);
        if (/[\[\]H]/i.test(rest) || (/^M/i.test(elapsed[1]) && /M/i.test(rest)) ||
            (/^S/i.test(elapsed[1]) && /[MS]/i.test(rest))) fail('Put the largest elapsed unit first.');
      }
      const percent = pattern.includes('%');
      const clockPattern=pattern.replace(/(?:\[S{1,2}\]|S{1,2})\.0{1,6}(?!0)/gi,'S');
      if ((date || time) && /[0#%]/.test(clockPattern)) fail('Use up to six decimal places after seconds. Keep other numeric placeholders separate.');
      const type = date ? 'date' : time ? 'time' : percent ? 'percentage' : 'number';
      const node = make('number:' + type + '-style', { 'style:name': name + (index ? '_' + index : '') });
      if (elapsed) set(node,'number:truncate-on-overflow','false');
      if (colour) {
        const ink = colours[colour[1].toLowerCase()];
        if (!ink) fail('Choose a supported colour such as [Red] or [Blue].');
        node.append(make('style:text-properties', { 'fo:color': ink }));
      }
      let text = '', numeric = false, clock = false;
      function flush() {
        if (!text) return;
        const item = make('number:text');
        item.textContent = text;
        node.append(item);
        text = '';
      }
      for (let i = start; i < parts.length;) {
        const rest = tokens.slice(i);
        if (elapsed && i===start) {
          const unit=elapsed[1].toUpperCase();
          const field={H:'hours',M:'minutes',S:'seconds'}[unit[0]];
          const digits=field==='seconds' && /^\.(0{1,6})/.exec(rest.slice(elapsed[0].length));
          const properties={'number:style':unit.length===2?'long':'short'};
          if (digits) properties['number:decimal-places']=digits[1].length;
          node.append(make('number:'+field,properties));
          clock=true;
          i+=elapsed[0].length+(digits?digits[0].length:0);
          continue;
        }
        if (parts[i].text !== undefined) { text += parts[i++].text; continue; }
        // Fractions need a single ODF number:fraction term. Keeping the
        // whole-part attribute absent distinguishes an improper fraction.
        const fraction=/^(?:([#0]+) +)?(\?+)\/(\?+|[1-9][0-9]*)/.exec(rest);
        if (fraction) {
          if (numeric || date || time || percent) fail('Use one fraction in a numeric section.');
          const [,integer,numerator,denominator]=fraction;
          if (numerator.length>5 || denominator.length>5 || (integer?.length || 0)>20)
            fail('Use up to five numerator and denominator places.');
          flush();
          const fields={
            'number:min-numerator-digits':numerator.length,
            'number:min-denominator-digits':denominator.length,
          };
          if (integer) fields['number:min-integer-digits']=integer.replace(/#/g,'').length;
          if (!denominator.startsWith('?')) fields['number:denominator-value']=Number(denominator);
          node.append(make('number:fraction',fields));
          i+=fraction[0].length;
          numeric=true;
          continue;
        }
        const number = /^(#,##0|#*0+|#+)(?:\.(0{1,15}))?(?:E\+(0{1,6}))?(,*)/i.exec(rest);
        if (number) {
          if (numeric) fail('Only one number is allowed in each section.');
          flush();
          const digits = number[1].replace(/[^0]/g, '').length;
          if (digits > 20) fail('Choose up to 20 integer places.');
          const fields = { 'number:min-integer-digits': digits, 'number:decimal-places': number[2]?.length || 0 };
          if (number[1].includes(',')) fields['number:grouping'] = true;
          const scale=number[4].length;
          if (scale) {
            if (scale>3 || number[3] || percent) fail('Use one to three trailing commas on a decimal number.');
            fields['number:display-factor']=1000**scale;
          }
          if (number[3]) fields['number:min-exponent-digits'] = number[3].length;
          node.append(make(number[3] ? 'number:scientific-number' : 'number:number', fields));
          numeric = true;
          i += number[0].length;
          continue;
        }
        const unit = /^(AM\/PM|YYYY|YY|MMMM|MMM|MM|M|DDDD|DDD|DD|D|HH|H|SS|S)/i.exec(rest)?.[0].toUpperCase();
        if (unit) {
          flush();
          const initial = unit[0];
          if (initial === 'H') clock = true;
          const minute = initial === 'M' && (clock || /^M{1,2}:S/i.test(rest));
          const field = {Y:'year', M:minute ? 'minutes' : 'month', D:unit.length >= 3 ? 'day-of-week' : 'day',
            H:'hours', S:'seconds', A:'am-pm'}[initial];
          const attrs = {};
          if (initial !== 'A') attrs['number:style'] = (initial === 'Y' || unit.length > 2 ? unit.length === 4 : unit.length === 2) ? 'long' : 'short';
          if (field === 'month' && unit.length >= 3) attrs['number:textual'] = true;
          const digits=field==='seconds' && /^\.(0{1,6})/.exec(rest.slice(unit.length));
          if (digits) attrs['number:decimal-places']=digits[1].length;
          node.append(make('number:' + field, attrs));
          i += unit.length+(digits?digits[0].length:0);
          continue;
        }
        if (!/^[ %£€$¥:+/().\-]/.test(rest)) fail('Quote literal text. Use 0 for decimals, for example #,##0.00 "kg".');
        text += parts[i++].token;
      }
      flush();
      if (!node.getElementsByTagNameNS(ns.number, '*').length) fail('Enter a value or quoted label in each section.');
      return node;
    }
    const [data, ...extra] = sections.map(section);
    set(data, 'number:title', source);
    extra.forEach((part, i) => data.append(make('style:map', {
      'style:condition': i ? 'value()=0' : 'value()<0',
      'style:apply-style-name': attr(part, 'style', 'name'),
    })));
    return { data, extra };
  }

  function previewCode(code, value, epoch) {
    const { data, extra } = compileCode('preview', code);
    const map = new Map([data, ...extra].map(n => [attr(n,'style','name'),readFormat(n)]));
    const fixed=[...map.values()].some(fmt=>fmt.terms.some(term=>term.type==='fraction' && term.denominator));
    return {...formatValue(map,'preview',String(value),'n',String(value),epoch),fixed};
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
    do { name = 'hf_' + (++serial); } while (definitions.has(family + name) || ['', '_1', '_2'].some(s => formats.has(name + '_num' + s)));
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
    if ('underline' in patch || 'doubleUnderline' in patch) {
      const on=patch.underline || patch.doubleUnderline;
      set(text(),'style:text-underline-style',on?'solid':'none');
      set(text(),'style:text-underline-type',!on?'none':patch.doubleUnderline?'double':'single');
    }
    if ('strike' in patch) set(text(), 'style:text-line-through-style', patch.strike ? 'solid' : 'none');
    if (patch.ink) {
      text().removeAttributeNS(ns.style, 'use-window-font-color');
      set(text(), 'fo:color', patch.ink);
    }
    if (patch.clear && resolve('table-cell',base)?.editableInput)
      set(cell(), 'style:cell-protect', 'protected');
    if (patch.permission==='none' || patch.permission==='protected')
      set(cell(), 'style:cell-protect', patch.permission);
    if (patch.fill) set(cell(), 'fo:background-color', patch.fill);
    if (patch.border) {
      for (const side of ['', '-left', '-right', '-bottom', '-top']) {
        cell().removeAttributeNS(ns.fo, 'border' + side);
        cell().removeAttributeNS(ns.style, 'border-line-width' + side);
      }
      set(cell(), 'fo:border', patch.border === 'all' ? '0.75pt solid ' + patch.edge : 'none');
      if (patch.border === 'bottom') set(cell(), 'fo:border-bottom', '0.75pt solid ' + patch.edge);
    }
    if (patch.indentStep) {
      // Work in points so repeated steps avoid accumulating pixel rounding.
      const original=resolve('table-cell',base)?.indent || 0;
      const points=Math.max(0,Math.min(900,Math.round(original*75)/100+10*patch.indentStep));
      set(part('paragraph-properties'),'fo:margin-left',points+'pt');
    }
    if (patch.align) {
      set(cell(), 'style:text-align-source', patch.align === 'auto' ? 'value-type' : 'fix');
      if (patch.align === 'auto') part('paragraph-properties').removeAttributeNS(ns.fo, 'text-align');
      else {
        // OpenOffice reads the ODF logical values for cell paragraphs.
        const alignment=({left:'start',right:'end'})[patch.align] || patch.align;
        set(part('paragraph-properties'),'fo:text-align',alignment);
      }
    }
    if (patch.vertical) set(cell(), 'style:vertical-align', patch.vertical);
    if ('rotation' in patch) set(cell(), 'style:rotation-angle', (Number(patch.rotation) + 360) % 360);
    if ('wrap' in patch) set(cell(), 'fo:wrap-option', patch.wrap ? 'wrap' : 'no-wrap');
    if ('fit' in patch) set(cell(), 'style:shrink-to-fit', patch.fit);
    let data = direct && previous.data ? previous.data.cloneNode(true) : null;
    let extra = [];
    if (patch.number === 'custom' || (!patch.number && data && previous.extra?.length)) {
      const code = patch.number === 'custom' ? patch.code : attr(data, 'number', 'title');
      ({ data, extra } = compileCode(name + '_num', code));
    } else if (patch.number) {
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
    return { name, node, data, extra };
  }
  function register({ name, node, data, extra }) {
    for (const part of extra) formats.set(attr(part, 'style', 'name'), readFormat(part));
    if (data) formats.set(name + '_num', readFormat(data));
    const props = styleProperties(node, fonts);
    conditions ||= !!props.conditions;
    fitted ||= !!(props.wrap || props.shrinkToFit);
    definitions.set(family + name, { props, parent: attr(node, 'style', 'parent-style-name'), node, automatic: true, data, extra });
    const xml = extra.map(part => serializer.serializeToString(part)).join('') + (data ? serializer.serializeToString(data) : '') + serializer.serializeToString(node);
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
  const formatCode = name => formats.get(resolve('table-cell', name).format)?.title || '';
  return { derive, register, previewCode, formatCode, choices, rules, syncNamed, namedStyle, namedChoices, assigned, get conditional() { return conditions; }, get fitted() { return fitted; }, resolve: name => resolve('table-cell', name) };
}
