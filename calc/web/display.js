'use strict';

// Presentation metadata from the ODS package. The engine remains the source of live cell values.
const CalcDisplay = (() => {
  const ns = {
    chart: 'urn:oasis:names:tc:opendocument:xmlns:chart:1.0',
    draw: 'urn:oasis:names:tc:opendocument:xmlns:drawing:1.0',
    xlink: 'http://www.w3.org/1999/xlink',
    dc: 'http://purl.org/dc/elements/1.1/',
    office: 'urn:oasis:names:tc:opendocument:xmlns:office:1.0',
    style: 'urn:oasis:names:tc:opendocument:xmlns:style:1.0',
    text: 'urn:oasis:names:tc:opendocument:xmlns:text:1.0',
    table: 'urn:oasis:names:tc:opendocument:xmlns:table:1.0',
    number: 'urn:oasis:names:tc:opendocument:xmlns:datastyle:1.0',
    config: 'urn:oasis:names:tc:opendocument:xmlns:config:1.0',
    fo: 'urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0',
    svg: 'urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0',
  };
  const maxRows = 1048576, maxCols = 1024;
  const emptyStyle = Object.freeze({});
  const elements = node => Array.from(node?.children || []);
  const is = (node, prefix, name) => node.namespaceURI === ns[prefix] && node.localName === name;
  const all = (node, prefix, name) => Array.from(node?.getElementsByTagNameNS(ns[prefix], name) || []);
  const compatible = { fo: 'http://www.w3.org/1999/XSL/Format', svg: 'http://www.w3.org/2000/svg' };
  const attr = (node, prefix, name) => node?.getAttributeNS(ns[prefix], name)
    || (compatible[prefix] ? node?.getAttributeNS(compatible[prefix], name) : '') || '';
  const integer = (value, fallback, min, max) => {
    const number = Number(value);
    return value && Number.isSafeInteger(number) ? Math.max(min, Math.min(max, number)) : fallback;
  };
  const repeat = (node, axis, max) => integer(attr(node, 'table', 'number-' + axis + '-repeated'), 1, 1, max);
  const colour = value => /^#[\da-f]{6}$/i.test(value) ? value : value === 'transparent' ? value : undefined;
  const measure = value => {
    const match = /^(\d+(?:\.\d+)?|\.\d+)(cm|mm|in|pt|pc|px)$/.exec(value);
    const units = { cm: 96 / 2.54, mm: 96 / 25.4, in: 96, pt: 96 / 72, pc: 16, px: 1 };
    return match ? Number(match[1]) * units[match[2]] : undefined;
  };

  function xml(text) {
    if (!text) return null;
    const doc = new DOMParser().parseFromString(text, 'application/xml');
    return doc.documentElement.localName === 'parsererror' ? null : doc;
  }

  function fontFamily(value) {
    return value.split(',').map(name => name.trim().replace(/^(['"])(.*)\1$/, '$2'))
      .filter(Boolean).map(name => JSON.stringify(name)).join(', ');
  }

  function cellBorder(value, lineWidths) {
    const [size, line, color] = value.trim().split(/\s+/);
    const width = measure(size || '');
    const ink = colour(color || '');
    if (!(width > 0) || !ink) return null;
    if (line === 'solid') return { width, ink, strokes: [[width, 0]] };
    if (line !== 'double') return null;
    const parts = lineWidths.trim().split(/\s+/).map(measure);
    const [inner, gap, outer] = parts.length === 3 && parts.every(part => part >= 0)
      ? parts : [width / 3, width / 3, width / 3];
    const total = inner + gap + outer;
    return { width: total, ink, strokes: [[outer, (outer - total) / 2], [inner, (total - inner) / 2]] };
  }

  function styleProperties(node, fonts) {
    const props = {};
    if (attr(node,'style','family')==='graphic') {
      const graphic=elements(node).find(part=>is(part,'style','graphic-properties'));
      if (graphic) {
        for(const [key,prefix,local] of [['fillType','draw','fill'],['fillColor','draw','fill-color'],
          ['strokeType','draw','stroke'],['strokeColor','svg','stroke-color'],['strokeWidth','svg','stroke-width']]) {
          const value=attr(graphic,prefix,local);
          if (value) props[key]=value;
        }
      }
      if (graphic && attr(graphic,'draw','color-mode')) {
        props.pictureMode=['standard','greyscale','mono','watermark'].indexOf(attr(graphic,'draw','color-mode'));
      }
      const clip=attr(graphic,'fo','clip').trim().match(/^rect\((.*)\)$/);
      if (clip) {
        const crop=clip[1].trim().split(/\s*,\s*|\s+/).map(v=>v==='auto'||v==='0'?0:measure(v));
        if (crop.length===4 && crop.every(Number.isFinite)) props.crop=crop.map(v=>Math.round(v*2540/96));
      }
      if (graphic) for(const key of ['luminance','contrast','red','green','blue','gamma','image-opacity']) {
        const value=attr(graphic,'draw',key);
        if (/^-?\d+(?:\.\d+)?%$/.test(value)) props[key]=parseFloat(value);
      }
    }
    const master=attr(node,'style','master-page-name');
    if (master) props.masterPage=master;
    const format = attr(node, 'style', 'data-style-name');
    if (format) props.format = format;
    for (const part of elements(node)) {
      if (is(part,'style','table-column-properties') || is(part,'style','table-row-properties')) {
        const page=attr(part,'fo','break-before');
        if (page) props.breakBefore=page==='page';
      }
      if (is(part, 'style', 'table-column-properties')) {
        const width = measure(attr(part, 'style', 'column-width'));
        if (width !== undefined) props.width = Math.max(1, Math.min(8192, width));
      } else if (is(part, 'style', 'table-row-properties')) {
        const height = measure(attr(part, 'style', 'row-height'));
        if (height !== undefined) props.height = Math.max(1, Math.min(8192, height));
      } else if (is(part, 'style', 'table-cell-properties')) {
        const protection=attr(part,'style','cell-protect');
        if (protection) props.editableInput=protection==='none';
        const background = colour(attr(part, 'fo', 'background-color'));
        if (background) props.background = background;
        const shorthand = attr(part, 'fo', 'border');
        const shorthandWidths = attr(part, 'style', 'border-line-width');
        for (const [property, name] of [['borderTop', 'top'], ['borderRight', 'right'],
          ['borderBottom', 'bottom'], ['borderLeft', 'left']]) {
          const value = attr(part, 'fo', 'border-' + name) || shorthand;
          if (value) props[property] = cellBorder(value,
            attr(part, 'style', 'border-line-width-' + name) || shorthandWidths);
        }
        const wrap = attr(part, 'fo', 'wrap-option');
        if (wrap === 'wrap' || wrap === 'no-wrap') props.wrap = wrap === 'wrap';
        const shrink = attr(part, 'style', 'shrink-to-fit');
        if (shrink) props.shrinkToFit = shrink === 'true' || shrink === '1';
        const vertical = attr(part, 'style', 'vertical-align');
        if (['top', 'middle', 'bottom'].includes(vertical)) props.vertical = vertical;
        const angle = attr(part, 'style', 'rotation-angle');
        if (angle && Number.isFinite(Number(angle))) props.rotation = Number(angle) % 360;
      } else if (is(part, 'style', 'text-properties')) {
        const face = attr(part, 'style', 'font-name');
        const family = attr(part, 'fo', 'font-family') || fonts.get(face) || face;
        const size = measure(attr(part, 'fo', 'font-size'));
        const weight = attr(part, 'fo', 'font-weight');
        const style = attr(part, 'fo', 'font-style');
        const foreground = colour(attr(part, 'fo', 'color'));
        if (family) props.family = fontFamily(family);
        if (size > 0) props.size = Math.min(240, size);
        if (/^(normal|bold|[1-9]00)$/.test(weight)) props.weight = weight;
        if (/^(normal|italic|oblique)$/.test(style)) props.slant = style;
        if (foreground) props.foreground = foreground;
        if (attr(part, 'style', 'use-window-font-color') === 'true') props.foreground = null;
        const underline = attr(part, 'style', 'text-underline-style');
        const strike = attr(part, 'style', 'text-line-through-style');
        const lineType=attr(part,'style','text-underline-type');
        if (lineType) props.doubleUnderline=lineType==='double';
        if (underline || lineType==='none') props.underline=underline!=='none' && lineType!=='none';
        if (strike) props.strike = strike !== 'none';
      } else if (is(part, 'style', 'paragraph-properties')) {
        const indent=measure(attr(part,'fo','margin-left'));
        if (Number.isFinite(indent)) props.indent=Math.max(0,indent);
        const align = attr(part, 'fo', 'text-align');
        if (align) props.align = ({ start: 'left', end: 'right', left: 'left', right: 'right', center: 'center', justify: 'justify' })[align] || null;
      } else if (is(part, 'style', 'map')) {
        const condition = cellCondition(attr(part, 'style', 'condition'), attr(part, 'style', 'base-cell-address'));
        const name = attr(part, 'style', 'apply-style-name');
        if (condition && name) (props.conditions ||= []).push({ ...condition, name });
      }
    }
    return props;
  }

  // A sheet's rows, columns and styled cells are recorded as runs, including repeated blanks.
  function runAt(runs, index) {
    let lo = 0, hi = runs.length;
    while (lo < hi) {
      const mid = (lo + hi) >>> 1;
      if (index < runs[mid].end) hi = mid;
      else lo = mid + 1;
    }
    const run = runs[lo];
    return run && index >= run.start ? run : undefined;
  }

  async function readSheet(table, pause) {
    const rows = [], columns = [], merges = [], rowStyles = [];
    const cellCharts = new Map();
    const objects = [], pictures = [], links = [];
    for (const node of [...all(table, 'draw', 'object'), ...all(table, 'draw', 'image')]) {
      const image = is(node,'draw','image');
      const frame = node.parentElement;
      const name = attr(frame, 'draw', 'name'), path = attr(node, 'xlink', 'href');
      if (image) {
        if (!/^(?:\.\/)?Pictures\/[^:/\\]+$/.test(path) || all(frame,'draw','object').length) continue;
      } else if (!/^(?:\.\/)?[^:/\\]+$/.test(path)) continue;
      const object = { name, path: image ? path.replace(/^\.\//,'') : path };
      if (image) {
        object.graphicStyle=attr(frame,'draw','style-name');
        const description=key=>elements(frame).find(n=>n.localName===key &&
          (n.namespaceURI===ns.svg || n.namespaceURI===compatible.svg))?.textContent.trim() || '';
        object.title=description('title');
        object.description=description('desc');
      }
      const [x, y, width, height] = ['x', 'y', 'width', 'height'].map(key => measure(attr(frame, 'svg', key)));
      if (is(frame, 'draw', 'frame') && width > 0 && height > 0) {
        const placement = { x: x ?? 0, y: y ?? 0, width, height };
        const parent = frame.parentElement;
        if (is(parent, 'table', 'shapes')) object.placement = placement;
        else if (is(parent, 'table', 'table-cell')) {
          const positions = cellCharts.get(parent) || [];
          positions.push({ object, placement, template: image || !!attr(node,'draw','notify-on-update-of-ranges') });
          cellCharts.set(parent, positions);
        }
      }
      (image ? pictures : objects).push(object);
    }
    const printTitles={};
    let rowIndex = 0, colIndex = 0, visitedRows = 0, visitedCells = 0;
    async function readEntries(node) {
      for (const child of node.children) {
        if (is(child, 'table', 'table-column') && colIndex < maxCols) {
          const end = Math.min(maxCols, colIndex + repeat(child, 'columns', maxCols));
          columns.push({ start: colIndex, end, style: attr(child, 'table', 'style-name'),
            cellStyle: attr(child, 'table', 'default-cell-style-name'),
            hidden: attr(child, 'table', 'visibility') === 'collapse' });
          colIndex = end;
        } else if (is(child, 'table', 'table-row') && rowIndex < maxRows) {
          if (++visitedRows % 256 === 0) {
            const delay = pause();
            if (delay) await delay;
          }
          const end = Math.min(maxRows, rowIndex + repeat(child, 'rows', maxRows));
          const rowStyle = attr(child, 'table', 'style-name');
          const visibility = attr(child, 'table', 'visibility');
          const hidden = visibility === 'filter' || visibility === 'collapse';
          if (rowStyle || hidden) rowStyles.push({ start: rowIndex, end, style: rowStyle, hidden, filtered: visibility === "filter" });
          const cellStyle = attr(child, 'table', 'default-cell-style-name');
          const cells = [];
          let c = 0;
          for (const cell of child.children) {
            if (c >= maxCols) break;
            if (++visitedCells % 2048 === 0) {
              const delay = pause();
              if (delay) await delay;
            }
            if (!is(cell, 'table', 'table-cell') && !is(cell, 'table', 'covered-table-cell')) continue;
            const anchoredCharts = cellCharts.size ? cellCharts.get(cell) : undefined;
            if (anchoredCharts) {
              for (const { object, placement, template } of anchoredCharts) {
                // A linked chart or picture occurs once on the last row.
                object.placement = { ...placement, row: template ? end-1 : rowIndex, column: c };
              }
            }
            const next = Math.min(maxCols, c + repeat(cell, 'columns', maxCols));
            const link = elements(cell).find(part => is(part, 'table', 'cell-range-source'));
            if (link && end === rowIndex + 1 && next === c + 1) {
              const name = attr(link, 'table', 'name');
              const height = Number(attr(link, 'table', 'last-row-spanned') || 1);
              const width = Number(attr(link, 'table', 'last-column-spanned') || 1);
              if (name && Number.isInteger(height) && Number.isInteger(width) && height > 0 && width > 0 &&
                  rowIndex + height <= maxRows && c + width <= maxCols && width * height <= 100000) {
                links.push({ name, r: rowIndex, c, height, width });
              }
            }
            const style = attr(cell, 'table', 'style-name');
            const validation = attr(cell, 'table', 'content-validation-name');
            const code = attr(cell, 'office', 'currency');
            const currency = /^[A-Z]{3}$/.test(code) ? code : undefined;
            const annotation = cell.firstElementChild && elements(cell).find(child => is(child, 'office', 'annotation'));
            let comment = '', attribution = '';
            if (annotation) {
              comment = all(annotation, 'text', 'p').map(odfText).join('\n');
              const author = all(annotation, 'dc', 'creator')[0]?.textContent;
              const date = all(annotation, 'dc', 'date')[0]?.textContent;
              attribution = [author, date?.split('T')[0]].filter(Boolean).join(' · ');
            }
            if (style || comment || validation || currency) {
              cells.push({ start: c, end: next, style, comment, attribution, validation, currency });
            }
            if (is(cell, 'table', 'table-cell')) {
              const down = integer(attr(cell, 'table', 'number-rows-spanned'), 1, 1, maxRows);
              const across = integer(attr(cell, 'table', 'number-columns-spanned'), 1, 1, maxCols);
              if (down > 1 || across > 1) {
                merges.push({ r: rowIndex, c, re: end, ce: next, down, across });
              }
            }
            c = next;
          }
          if (c > 0 || cellStyle) {
            const prev = rows[rows.length - 1];
            if (prev?.end === rowIndex && !prev.cells.length && !cells.length
                && prev.limit === c && prev.cellStyle === cellStyle) {
              prev.end = end;
            } else {
              rows.push({ start: rowIndex, end, cells, cellStyle, limit: c });
            }
          }
          rowIndex = end;
        } else if (child.namespaceURI === ns.table && [
          'table-header-rows', 'table-rows', 'table-row-group',
          'table-header-columns', 'table-columns', 'table-column-group',
        ].includes(child.localName)) {
          const firstRow=rowIndex, firstColumn=colIndex;
          await readEntries(child);
          if (child.localName==='table-header-rows' && firstRow<rowIndex)
            printTitles.rows=[firstRow,rowIndex];
          if (child.localName==='table-header-columns' && firstColumn<colIndex)
            printTitles.columns=[firstColumn,colIndex];
        }
      }
    }
    await readEntries(table);
    return { name: attr(table, 'table', 'name'), printTitles, printArea: attr(table, 'table', 'print-ranges'), rows, columns, merges, rowStyles, objects, pictures, links };
  }

  function readFreeze(settings) {
    const result = new Map();
    const views = all(settings, 'config', 'config-item-map-indexed')
      .find(node => attr(node, 'config', 'name') === 'Views');
    const view = elements(views)[0];
    const tables = elements(view).find(node => is(node, 'config', 'config-item-map-named')
      && attr(node, 'config', 'name') === 'Tables');
    for (const table of elements(tables)) {
      const fields = new Map(elements(table).filter(node => is(node, 'config', 'config-item'))
        .map(node => [attr(node, 'config', 'name'), node.textContent.trim()]));
      const count = (axis, max) => fields.get(axis + 'SplitMode') === '2'
        ? integer(fields.get(axis + 'SplitPosition'), 0, 0, max - 1) : 0;
      result.set(attr(table, 'config', 'name'), { rows: count('Vertical', maxRows), cols: count('Horizontal', maxCols) });
    }
    return result;
  }

  async function load(contentText, stylesText, settingsText) {
    // Let the browser paint its opening status between batches of layout work.
    let lastYield = performance.now();
    function pause() {
      if (performance.now() - lastYield < 12) return null;
      return new Promise(resolve => setTimeout(() => {
        lastYield = performance.now();
        resolve();
      }, 0));
    }
    const content = xml(contentText);
    const afterContent = pause();
    if (afterContent) await afterContent;
    const styles = xml(stylesText);
    const fonts = new Map(), formats = new Map(), definitions = new Map(), defaults = new Map(), computed = new Map();
    for (const doc of [styles, content]) {
      for (const face of all(doc, 'style', 'font-face')) {
        fonts.set(attr(face, 'style', 'name'), attr(face, 'svg', 'font-family') || attr(face, 'fo', 'font-family'));
      }
    }
    for (const doc of [styles, content]) {
      for (const container of ['styles', 'automatic-styles'].flatMap(name => all(doc, 'office', name))) {
        for (const node of elements(container)) {
          const family = attr(node, 'style', 'family');
          const name = attr(node, 'style', 'name');
          if (is(node, 'style', 'default-style')) defaults.set(family, styleProperties(node, fonts));
          else if (is(node, 'style', 'style')) definitions.set(family + ':' + name, {
            node, automatic: is(container, 'office', 'automatic-styles'),
            props: styleProperties(node, fonts), parent: attr(node, 'style', 'parent-style-name'),
          });
          else if (node.namespaceURI === ns.number && name) formats.set(name, readFormat(node));
        }
      }
    }
    function resolve(family, name) {
      const key = family + ':' + name;
      if (computed.has(key)) return computed.get(key);
      const chain = [], seen = new Set();
      for (let current = name; current && !seen.has(current);) {
        seen.add(current);
        const definition = definitions.get(family + ':' + current);
        if (!definition) break;
        chain.push(definition.props);
        current = definition.parent;
      }
      const style = Object.assign({}, defaults.get(family), ...chain.reverse());
      computed.set(key, style);
      return style;
    }
    const catalog = createFormatCatalog({ ns, attr, is, elements, definitions, formats, resolve, styleProperties, readFormat, formatValue, fonts, computed });
    const layouts=new Map(), masters=new Map(), bands=new Map();
    // null means the editor would lose content. Keep such masters intact.
    function pageBands(master) {
      const result=Array(6).fill(''), used=new Set();
      for (const band of elements(master)) {
        if ((is(band,'style','header-left') || is(band,'style','footer-left')) &&
            attr(band,'style','display')==='false' && !band.hasChildNodes()) continue;
        const offset=is(band,'style','header')?0:is(band,'style','footer')?3:-1;
        if (offset<0 || used.has(offset)) return null;
        used.add(offset);
        if (attr(band,'style','display')==='false') {
          if (elements(band).length) return null;
          continue;
        }
        const seen=new Set();
        for (const part of elements(band)) {
          const direct=is(part,'text','p');
          const region=direct?1:['left','center','right'].findIndex(side=>is(part,'style','region-'+side));
          if (region<0 || seen.has(region)) return null;
          seen.add(region);
          const paragraphs=direct?[part]:elements(part);
          if (paragraphs.length!==1 || !is(paragraphs[0],'text','p') ||
              attr(paragraphs[0],'text','style-name')) return null;
          let text='';
          for (const child of paragraphs[0].childNodes) {
            if (child.nodeType===3) {
              if (/\{(?:page|pages|sheet)\}/.test(child.data)) return null;
              text+=child.data;
            } else if (is(child,'text','s')) {
              const count=Number(attr(child,'text','c')||1);
              if (!Number.isInteger(count) || count<1 || count>255) return null;
              text+=' '.repeat(count);
            } else if (is(child,'text','page-number')) text+='{page}';
            else if (is(child,'text','page-count')) text+='{pages}';
            else if (is(child,'text','sheet-name')) text+='{sheet}';
            else return null;
            if (text.length>255 || /[\r\n\t]/.test(text)) return null;
          }
          result[offset+region]=text;
        }
      }
      return result;
    }
    for (const xml of [styles,content]) {
      for (const page of all(xml,'style','page-layout')) {
        const props=elements(page).find(p=>is(p,'style','page-layout-properties'));
        if (props) layouts.set(attr(page,'style','name'),props);
      }
      for (const page of all(xml,'style','master-page')) {
        bands.set(attr(page,'style','name'),pageBands(page));
        masters.set(attr(page,'style','name'),attr(page,'style','page-layout-name'));
      }
    }
    function savedPage(node) {
      const style=resolve('table',attr(node,'table','style-name'));
      const props=layouts.get(masters.get(style.masterPage || 'Default'));
      if (!props) return null;
      const mm=value=>{
        const px=measure(value);
        return Number.isFinite(px)?Math.round(px*25.4/96*10)/10:null;
      };
      const w=mm(attr(props,'fo','page-width')),h=mm(attr(props,'fo','page-height'));
      const known=[['a4',210,297],['letter',215.9,279.4],['legal',215.9,355.6]];
      const paper=known.find(([,a,b])=>Math.abs(Math.min(w,h)-a)<0.6 && Math.abs(Math.max(w,h)-b)<0.6)?.[0];
      const landscape=attr(props,'style','print-orientation')==='landscape' || w>h;
      const margins=['left','right','top','bottom'].map(side=>mm(
        attr(props,'fo','margin-'+side)||attr(props,'fo','margin')));
      const raw=attr(props,'style','scale-to') || '100%';
      const scale=/^[0-9]+%$/.test(raw)?parseInt(raw,10):null;
      const across=attr(props,'style','print-page-order')==='ltr';
      const rawFit=attr(props,'style','scale-to-pages');
      const fitPages=/^\d+$/.test(rawFit) ? Number(rawFit) : 0;
      const axisAttrs=Array.from(props.attributes).filter(a=>/^scale-to-[xy]$/i.test(a.localName));
      const fitAxes=['X','Y'].map(axis=>{
        const found=axisAttrs.filter(a=>a.localName.toUpperCase()==='SCALE-TO-'+axis);
        if (!found.length) return 0;
        if (found.length!==1 || found[0].namespaceURI!==ns.style || !/^\d+$/.test(found[0].value)) return NaN;
        return Number(found[0].value);
      });
      const perAxis=axisAttrs.length>0 && fitAxes.some(n=>n>0) && fitAxes.every(n=>n<=1000);
      const supported=!!paper && margins.every(n=>n!==null) && (axisAttrs.length ?
        perAxis && !rawFit && !attr(props,'style','scale-to') :
        rawFit ? fitPages>=1 && fitPages<=1000 && !attr(props,'style','scale-to') : scale>=10 && scale<=400);
      return {paper,landscape,margins,scale,fitPages:supported?fitPages:0,fitAxes:supported?fitAxes:[0,0],across,supported};
    }
    const sheetList = [];
    for (const node of elements(all(content, 'office', 'spreadsheet')[0])) {
      if (is(node, 'table', 'table')) {
        const data=await readSheet(node,pause);
        data.shapes=[];
        for (const group of elements(node).filter(child=>is(child,'table','shapes'))) {
          for (const child of elements(group)) {
            let kind=['rect','ellipse','line'].findIndex(name=>is(child,'draw',name));
            if (kind<0 || attr(child,'draw','transform') || attr(child,'draw','display')==='none') continue;
            let geometry=(kind===2?['x1','y1','x2','y2']:['x','y','width','height']).map(key=>measure(attr(child,'svg',key)));
            if (!geometry.every(Number.isFinite)) continue;
            if (kind===2) {
              const [x1,y1,x2,y2]=geometry;
              geometry=[Math.min(x1,x2),Math.min(y1,y2),Math.abs(x2-x1),Math.abs(y2-y1)];
              if (x1===x2 && y1===y2) continue;
              if ((x2-x1)*(y2-y1)<0) kind=3;
            } else if (geometry[2]<=0 || geometry[3]<=0) continue;
            const style=resolve('graphic',attr(child,'draw','style-name'));
            const color=(v,d)=>/^#[\da-f]{6}$/i.test(v)?v:d;
            const title=elements(child).find(n=>is(n,'svg','title'))?.textContent || attr(child,'draw','name');
            data.shapes.push({kind,geometry,title,name:kind<2?attr(child,'draw','name'):'',
              fill:style.fillType==='none'?null:color(style.fillColor,'#b6d3ec'),
              stroke:style.strokeType==='none'?null:color(style.strokeColor,'#31597b'),
              thickness:measure(style.strokeWidth)??1});
          }
        }
        for (const image of data.pictures) {
          const graphic=resolve('graphic',image.graphicStyle);
          image.tone=['luminance','contrast','red','green','blue','gamma'].map((name,i)=>graphic[name]??(i===5?100:0));
          image.tone.push(graphic.pictureMode??0,100-(graphic['image-opacity']??100));
          image.crop=graphic.crop;
        }
        const master=resolve('table',attr(node,'table','style-name')).masterPage || 'Default';
        data.pageBands=bands.get(master);
        data.pageSetup=savedPage(node);
        sheetList.push(data);
      }
    }
    const validations = new Map();
    for (const definition of all(content, 'table', 'content-validation')) {
      const help = elements(definition).find(node => is(node, 'table', 'help-message'));
      const error = elements(definition).find(node => is(node, 'table', 'error-message'));
      const rule = attr(definition, 'table', 'condition').replace(/^\w+:/, '');
      const message = all(error, 'text', 'p').map(p => p.textContent).join('\n');
      const mode = error && attr(error, 'table', 'display') !== 'false'
        ? attr(error, 'table', 'message-type') || 'stop' : '';
      const list = /^cell-content-is-in-list\((.*)\)$/.exec(rule);
      const entries = list && Array.from(list[1].matchAll(/"((?:[^"]|"")*)"/g), match => match[1].replaceAll('""', '"'));
      const listDisplay = attr(definition, 'table', 'display-list');
      validations.set(attr(definition, 'table', 'name'), {
        showHelp: !!help && !['false','0'].includes(attr(help,'table','display')),
        helpTitle: help && attr(help,'table','title'),
        helpText: help ? all(help,'text','p').map(p=>p.textContent).join('\n') : '',
        rule, message, entries, mode: mode || 'none',
        baseAddress: attr(definition, 'table', 'base-cell-address'),
        allowEmpty: !['false', '0'].includes(attr(definition, 'table', 'allow-empty-cell')),
        listDisplay: ['no', 'sorted-ascending'].includes(listDisplay) ? listDisplay : 'unsorted',
        stop: mode === 'stop',
        advice: (/cell-content-is-(?:(?:whole|decimal)-number|date|time)\(\)/.test(rule)
          || rule.startsWith('is-true-formula(') || /^cell-content-(?:is-in-list\(|text-length)/.test(rule))
          && (mode === 'warning' || mode === 'information') ? mode : '',
        title: error && attr(error, 'table', 'title'),
      });
    }
    // A supported source filter is an OR of AND groups. Reject the
    // entire filter if even one condition cannot be represented.
    function readPivotFilter(filter) {
      const read=(node,name)=>attr(node,'table',name);
      if (['false','0'].includes(read(filter,'display-duplicates')) ||
          read(filter,'condition-source-range-address')) return null;
      const roots=elements(filter);
      if (roots.length!==1) return null;
      const groups=is(roots[0],'table','filter-or') ? elements(roots[0]) : roots;
      const sizes=[], clauses=[];
      for (const group of groups) {
        const entries=is(group,'table','filter-and') ? elements(group) : [group];
        if (!entries.length) return null;
        sizes.push(entries.length);
        for (const condition of entries) {
          if (!is(condition,'table','filter-condition') || elements(condition).length) return null;
          const position=read(condition,'field-number');
          const type=read(condition,'data-type') || 'text';
          const op=read(condition,'operator'), query=read(condition,'value');
          if (!/^\d+$/.test(position) || Number(position)>=maxCols) return null;
          const field=Number(position), caseSensitive=['true','1'].includes(read(condition,'case-sensitive'));
          let operator;
          if (op==='empty' || op==='!empty') operator=op;
          else if (type==='text' && query && ['=','!=','>','<','>=','<='].includes(op))
            operator=textComparisons[op==='!='?'<>' : op];
          else if (type==='number' && ['=','!=','>','<','>=','<='].includes(op) &&
                   query.trim() && Number.isFinite(Number(query))) operator=op;
          else return null;
          clauses.push({field,operator,query,caseSensitive});
        }
      }
      return clauses.length ? {clauses,sizes} : null;
    }
    const databaseRanges=all(content,'table','database-ranges').flatMap(container=>
      elements(container).filter(node=>is(node,'table','database-range')).map(node=>({
        name:attr(node,'table','name'),
        address:attr(node,'table','target-range-address'),
        heading:attr(node,'table','contains-header')!=='false',
        arrows:attr(node,'table','display-filter-buttons')==='true',
      })).filter(item=>item.name && item.address));
    const pivots = all(content, 'table', 'data-pilot-table').flatMap(table => {
      const source = elements(table).find(node => is(node, 'table', 'source-cell-range'));
      if (!source) return [];
      const savedFields = elements(table).filter(node => is(node, 'table', 'data-pilot-field'));
      const fields = savedFields.filter(node => attr(node, 'table', 'is-data-layout-field') !== 'true');
      const select = axis => fields.filter(node => attr(node, 'table', 'orientation') === axis);
      const rows = select('row'), columns = select('column'), values = select('data');
      const pages = select('page');
      const singleAxis = values.length === 1 && !pages.length && rows.length + columns.length === 1
        ? (rows.length ? 'row' : 'column') : null;
      if ((!singleAxis && (!rows.length || !columns.length)) || !values.length) return [];
      const deep=rows.length>2 || columns.length>2;
      const name = field => attr(field, 'table', 'source-field-name');
      const multipleFields = rows.length > 1 || columns.length > 1;
      const methods = { sum: 'Sum', countnums: 'Count', average: 'Average', min: 'Min', max: 'Max',
        count: 'Count values', product: 'Product', stdev: 'StDev', stdevp: 'StDevP', var: 'Var', varp: 'VarP' };
      const subtotalMethods = { ...methods, auto: 'Auto' };
      const isNameSort = node => is(node, 'table', 'data-pilot-sort-info') && attr(node, 'table', 'sort-mode') === 'name';
      const isValueSort = node => is(node, 'table', 'data-pilot-sort-info') && attr(node, 'table', 'sort-mode') === 'data'
        && values.some(field => name(field) === attr(node, 'table', 'data-field'));
      const sortOrder = node => attr(node, 'table', 'order') === 'descending' ? -1 : 1;
      const axes = [...rows, ...columns];
      const fieldLimits=new Map();
      for (const field of axes) {
        const filters=all(field,'table','data-pilot-display-info');
        if (filters.length>1) return [];
        const spec=filters[0];
        if (!spec || ['false','0'].includes(attr(spec,'table','enabled'))) continue;
        const mode=attr(spec,'table','display-member-mode') || 'from-top';
        const count=Number(attr(spec,'table','member-count'));
        const measure=attr(spec,'table','data-field');
        if (!['from-top','from-bottom'].includes(mode) || !Number.isSafeInteger(count) || count<1 ||
            !values.some(item=>name(item)===measure)) return [];
        fieldLimits.set(name(field),{mode,count,measure});
      }
      const fieldSort = new Map(axes.flatMap(field => {
        const sort = all(field, 'table', 'data-pilot-sort-info').find(isNameSort);
        return sort ? [[name(field), sortOrder(sort)]] : [];
      }));
      const fieldValueSort = new Map(axes.flatMap(field => {
        const sort = all(field, 'table', 'data-pilot-sort-info').find(isValueSort);
        return sort ? [[name(field), { direction: sortOrder(sort), measure: attr(sort, 'table', 'data-field') }]] : [];
      }));
      const isManualSort = node => is(node, 'table', 'data-pilot-sort-info') && attr(node, 'table', 'sort-mode') === 'manual';
      const fieldMembers=new Map(), fieldManualSort=new Map();
      for (const field of axes) {
        const members=all(field,'table','data-pilot-member');
        if (!members.length) continue;
        const items=new Map(), order=new Map();
        for (const member of members) {
          const label=attr(member,'table','name');
          const hidden=['false','0'].includes(attr(member,'table','display'));
          const collapsed=['false','0'].includes(attr(member,'table','show-details'));
          order.set(label,order.size);
          if (hidden || collapsed) items.set(label,hidden?'hidden':'collapsed');
        }
        if (items.size) fieldMembers.set(name(field),items);
        const sorting=all(field,'table','data-pilot-sort-info');
        if (!sorting.length || sorting.some(isManualSort)) fieldManualSort.set(name(field),order);
      }
      function readSubtotals(field) {
        const levels = all(field, 'table', 'data-pilot-level');
        if (levels.length > 1 || levels.some(level => ['true', '1'].includes(attr(level, 'table', 'show-empty')))) return null;
        const manual = fieldManualSort.has(name(field));
        const children = elements(levels[0]).filter(node => !isNameSort(node) && !isValueSort(node)
          && !(manual && isManualSort(node)) && !is(node,'table','data-pilot-display-info')
          && !is(node, 'table', 'data-pilot-members'));
        if (!children.length) return [];
        const [container] = children;
        const entries = elements(container);
        if (children.length !== 1 || !is(container, 'table', 'data-pilot-subtotals')
          || entries.some(entry => !is(entry, 'table', 'data-pilot-subtotal'))) return null;
        const subtotals = entries.map(entry => subtotalMethods[attr(entry, 'table', 'function')]);
        return subtotals.every(method => typeof method === 'string') ? subtotals : null;
      }
      const fieldSubtotals = new Map(fields.map(field => [name(field), readSubtotals(field)]));
      function axis(fields) {
        const names = fields.map(name);
        if (names.some(field => !fieldSubtotals.get(field))) return null;
        return names;
      }
      const rowAxis = axis(rows), columnAxis = axis(columns);
      if (multipleFields && (!rowAxis || !columnAxis)) return [];
      const measures=values.map(field=>{
        const reference=all(field,'table','data-pilot-field-reference')[0];
        const view=attr(reference,'table','type');
        return {name:name(field),method:methods[attr(field,'table','function')],view:view==='none'?'':view,base:attr(reference,'table','field-name'),
          itemType:attr(reference,'table','member-type') || 'named',itemName:attr(reference,'table','member-name')};
      });
      if (measures.some(m=>m.view && !['row-percentage','column-percentage','total-percentage','index','running-total','member-difference','member-percentage','member-percentage-difference'].includes(m.view)) ||
          (singleAxis && measures.some(m=>m.view))) return [];
      if (measures.some(m=>m.view.startsWith('member-') && !['previous','next','named'].includes(m.itemType))) return [];
      const dataLayout = savedFields.find(field => attr(field, 'table', 'is-data-layout-field') === 'true');
      const dataAxis = dataLayout ? attr(dataLayout, 'table', 'orientation') : 'row';
      const dataFields=dataAxis==='row'?rows:columns;
      const dataPosition=dataLayout ? dataFields.filter(f=>savedFields.indexOf(f)<savedFields.indexOf(dataLayout)).length : dataFields.length;
      const dataFirst = dataAxis === 'column' && savedFields.indexOf(dataLayout) < savedFields.indexOf(columns[0]);
      if (measures.some(field => !field.name || !field.method)) return [];
      const filters=all(source,'table','filter');
      const sourceFilter=filters.length===1 ? readPivotFilter(filters[0]) : null;
      if (filters.length && (!sourceFilter || singleAxis || !rowAxis || !columnAxis)) return [];
      const unsupportedSubtotal=[rows,columns].some(fields=>fields.some((field,i)=>{
        const levels=fieldSubtotals.get(name(field));
        return levels?.length && (i===fields.length-1 ||
          new Set(levels).size!==levels.length || (levels.includes('Auto') && levels.length>1));
      }));
      if ((deep || sourceFilter || fieldMembers.size) && unsupportedSubtotal) return [];
      if ((fieldMembers.size || fieldLimits.size) && (singleAxis || !rowAxis || !columnAxis || unsupportedSubtotal)) return [];
      if (measures.length > 1 && multipleFields) {
        // Keep the exact position of Data within the category fields.
        if (!dataLayout || unsupportedSubtotal) return [];
      }
      if (measures.length > 1 && (pages.length && unsupportedSubtotal || !rowAxis || !columnAxis
        || !['row', 'column'].includes(dataAxis))) return [];
      const pageFields=pages.map(field=>({name:name(field),selected:attr(field,'table','selected-page') || null}));
      if (pageFields.length>1 && (!rowAxis || !columnAxis || unsupportedSubtotal ||
          pageFields.some(field=>!field.name) || new Set(pageFields.map(f=>f.name)).size!==pageFields.length)) return [];
      const totals = attr(table, 'table', 'grand-total') || 'both';
      return [{
        name: attr(table, 'table', 'name'),
        source: attr(source, 'table', 'cell-range-address'), sourceFilter,
        target: ['none', 'row', 'column', 'both'].includes(totals) ? attr(table, 'table', 'target-range-address') : '',
        grandTotals: { bottom: totals === 'row' || totals === 'both', right: totals === 'column' || totals === 'both' },
        fields: [rows.length ? name(rows[0]) : '', columns.length ? name(columns[0]) : '', name(values[0])],
        singleAxis,
        availableFields: fields.map(name).filter(Boolean),
        defaultAxisLayout: !!rowAxis && !!columnAxis,
        fieldSubtotals, fieldSort, fieldValueSort, fieldManualSort, fieldMembers, fieldLimits,
        multiAxis: multipleFields ? { rows: rowAxis, columns: columnAxis } : null,
        page:pageFields[0] || null, pageFields,
        showFilter: !['false', '0'].includes(attr(table, 'table', 'show-filter-button')),
        method: measures[0].method,
        measures: measures.length>1 || measures[0].view ? measures : null,
        dataAxis, dataFirst, dataPosition,
      }];
    });
    const freeze = readFreeze(xml(settingsText));
    const hasReferencedConditions = [...definitions.values()].some(
      definition => definition.props.conditions?.some(rule => rule.address));
    const hasTextConditions = [...definitions.values()].some(
      definition => definition.props.conditions?.some(rule => rule.text));
    const hasFormulaConditions = [...definitions.values()].some(
      definition => definition.props.conditions?.some(rule => rule.formula));
    const needsFullText = style => style?.wrap || style?.shrinkToFit;
    const hasFittedCells = !!needsFullText(defaults.get('table-cell')) ||
      [...definitions.values()].some(definition => needsFullText(definition.props));
    return {
      hasValidation: validations.size > 0,
      hasCustomValidation: [...validations.values()].some(v=>v.rule.startsWith('is-true-formula(')),
      sheets: sheetList, pivots, catalog, databaseRanges,
      get hasReferencedConditions() { return hasReferencedConditions || catalog.conditional; },
      get hasTextConditions() { return hasTextConditions || catalog.conditional; },
      get hasFormulaConditions() { return hasFormulaConditions || catalog.conditional; },
      get hasFittedCells() { return hasFittedCells || catalog.fitted; },
      excelNumber(name) {
        const f=formats.get(name);
        if(!f || f.rules.length || f.ink)return null;
        const [first,suffix]=f.terms;
        const currency=f.type==='currency-style' && f.terms.length===2 && first.type==='currency-symbol'?
          ['£','$','€','¥'].indexOf(first.text):-1;
        const n=currency>=0?suffix:first;
        if(n?.type!=='number' || !n.explicitDecimals || n.integers!==1 || n.factor!==1 ||
           n.embedded.length || (n.minDecimals!==undefined && n.minDecimals!==n.decimals))return null;
        const percent=f.type==='percentage-style' && f.terms.length===2 && suffix.type==='text' && suffix.text==='%';
        if(currency<0 && !percent && (f.type!=='number-style' || f.terms.length!==1))return null;
        return [n.decimals,Number(n.group),currency>=0?currency+2:Number(percent)];
      },
      precision(name) {
        const fmt = formats.get(catalog.resolve(name).format);
        const part = fmt?.terms.find(t => t.type === 'number');
        return { digits: part?.decimals ?? 0, currency: fmt?.terms.find(t => t.type === 'currency-symbol')?.text || '£',
          number: ({ 'currency-style': 'currency', 'percentage-style': 'percent' })[fmt?.type] || (part?.group ? 'grouped' : 'number') };
      },
      styleName(sheet, row, col) {
        const sh = sheetList[sheet], run = runAt(sh?.rows || [], row);
        const stored = run && runAt(run.cells, col);
        const column = run && col < run.limit && runAt(sh.columns, col);
        return stored?.style || run?.cellStyle || column?.cellStyle || '';
      },
      validationByName(name) { return validations.get(name); },
      details(sheet, row, col) {
        const sh = sheetList[sheet];
        const record = sh && runAt(sh.rows, row);
        const cell = record && runAt(record.cells, col);
        return { comment: cell?.comment || '', attribution: cell?.attribution || '', validation: validations.get(cell?.validation) };
      },
      styleAt(sheet, row, col, cell, thresholds, matchingFormulas, override) {
        const sh = sheetList[sheet];
        if (!sh && !override) return emptyStyle;
        const run = sh && runAt(sh.rows, row);
        const stored = run && runAt(run.cells, col);
        const resolved = catalog.resolve(override || this.styleName(sheet, row, col));
        const style = stored?.currency ? { ...resolved, currency: stored.currency } : resolved;
        if (!style.conditions) return style;
        const text = cell?.kind === 't';
        const value = text ? cell.text.toLowerCase() : cell?.kind === 'n' && cell.raw !== '' ? Number(cell.raw) : NaN;
        const selected = style.conditions.find(rule => {
          if (!definitions.has('table-cell:' + rule.name)) return false;
          if (rule.formula) return matchingFormulas?.has(rule);
          return !!rule.text === text && (text || Number.isFinite(value))
            && rule.test(value, thresholds?.get(rule.address));
        });
        return selected ? { ...style, ...resolve('table-cell', selected.name) } : style;
      },
      pageBreakBefore(sheet,index,rows) {
        const sh=sheetList[sheet];
        if (!sh || index<0) return false;
        const run=runAt(rows?sh.rowStyles:sh.columns,index);
        return !!run && !!resolve(rows?'table-row':'table-column',run.style || '').breakBefore;
      },
      rowIsFiltered(sheet, row) {
        return !!runAt(sheetList[sheet]?.rowStyles || [], row)?.filtered;
      },
      rowHeightAt(sheet, row, showHidden = false) {
        const run = runAt(sheetList[sheet]?.rowStyles || [], row);
        return run?.hidden && !showHidden ? 0 : resolve('table-row', run?.style || '').height;
      },
      widthAt(sheet, col) {
        const sh = sheetList[sheet];
        return sh ? resolve('table-column', runAt(sh.columns, col)?.style || '').width : undefined;
      },
      columnHidden(sheet, col) {
        const sh = sheetList[sheet];
        return !!sh && !!runAt(sh.columns, col)?.hidden;
      },
      frozen(sheet) { return freeze.get(sheetList[sheet]?.name); },
      formatted(style, raw, kind, text, nullDate) {
        if (style?.currency && !formats.has(style.format) && kind === 'n' && raw !== '') {
          return { text: number(Number(raw), 'en-US', { style: 'currency', currency: style.currency }) };
        }
        return formatValue(formats, style?.format, raw, kind, text, nullDate);
      },
    };
  }

  function readFormat(node) {
    const terms = [], rules = [];
    let ink;
    const language = attr(node, 'number', 'language');
    const country = attr(node, 'number', 'country');
    const locale = language && /^[a-z]{2,3}$/i.test(language)
      ? language + (/^[a-z]{2}$/i.test(country) ? '-' + country : '') : 'en-US';
    for (const part of elements(node)) {
      if (is(part, 'style', 'map')) {
        const condition = /^value\(\)\s*(<=|>=|!=|<>|=|<|>)\s*(-?\d+(?:\.\d+)?(?:e[+-]?\d+)?)$/i.exec(attr(part, 'style', 'condition'));
        if (condition) rules.push({ op: condition[1], value: +condition[2], name: attr(part, 'style', 'apply-style-name') });
      } else if (is(part, 'style', 'text-properties')) {
        ink = colour(attr(part, 'fo', 'color'));
      } else if (part.namespaceURI === ns.number) {
        const field = (name, fallback, min, max) => integer(attr(part, 'number', name), fallback, min, max);
        terms.push({
          type: part.localName,
          text: part.textContent,
          long: attr(part, 'number', 'style') === 'long',
          textual: attr(part, 'number', 'textual') === 'true',
          calendar: attr(part, 'number', 'calendar'),
          decimals: field('decimal-places', 0, 0, 20),
          explicitDecimals: attr(part, 'number', 'decimal-places') !== '',
          minDecimals: field('min-decimal-places', undefined, 0, 20),
          integers: field('min-integer-digits', 1, 0, 21),
          group: attr(part, 'number', 'grouping') === 'true',
          factor: Number(attr(part, 'number', 'display-factor') || '1'),
          exponent: field('min-exponent-digits', 1, 1, 10),
          exponentSign: attr(part, 'number', 'forced-exponent-sign') !== 'false',
          fractionWhole: attr(part, 'number', 'min-integer-digits') !== '',
          denominator: field('denominator-value', undefined, 1, 100000),
          denominatorDigits: field('min-denominator-digits', 1, 1, 5),
          numeratorDigits: field('min-numerator-digits', 1, 1, 5),
          embedded: elements(part).filter(child => is(child, 'number', 'embedded-text'))
            .map(child => ({ position: integer(attr(child, 'number', 'position'), 0, 0, 99), text: child.textContent })),
        });
      }
    }
    return {
      type: node.localName, title: attr(node, 'number', 'title'), terms, rules, ink, locale,
      elapsed: attr(node, 'number', 'truncate-on-overflow') === 'false',
    };
  }

  const compare = {
    '<': (a, b) => a < b, '>': (a, b) => a > b, '<=': (a, b) => a <= b, '>=': (a, b) => a >= b,
    '=': (a, b) => a === b, '!=': (a, b) => a !== b, '<>': (a, b) => a !== b,
  };
  const cellLiteral = '([-+]?(?:\\d+(?:\\.\\d*)?|\\.\\d+)(?:e[+-]?\\d+)?)';
  const cellComparison = new RegExp('^cell-content\\(\\)\\s*(<=|>=|!=|<>|=|<|>)\\s*' + cellLiteral + '\\s*$', 'i');
  const cellBetween = new RegExp('^cell-content-is-(not-)?between\\(\\s*' + cellLiteral + '\\s*[,;]\\s*' + cellLiteral + '\\s*\\)$', 'i');
  const cellReference = /^cell-content\(\)\s*(<=|>=|!=|<>|=|<|>)\s*\[([^\[\]]+)\]\s*$/i;
  const cellTextComparison = /^cell-content\(\)\s*(!=|<>|=)\s*"((?:[^"]|"")*)"\s*$/i;
  const formulaCondition = /^is-true-formula\(\s*([\s\S]+)\s*\)$/i;
  const referenceAxes = /(?:^|\.)(\$?)[a-z]+(\$?)\d+$/i;

  function cellCondition(condition, base) {
    const expression = condition.replace(/^(?:of|oooc):/, '');
    const predicate = formulaCondition.exec(expression);
    if (predicate) return { formula: predicate[1].trim(), base };
    const text = cellTextComparison.exec(expression);
    if (text) {
      const literal = text[2].replaceAll('""', '"').toLowerCase();
      return { text: true, test: value => compare[text[1]](value, literal) };
    }
    const relation = cellComparison.exec(expression);
    if (relation && Number.isFinite(+relation[2])) {
      return { test: value => compare[relation[1]](value, +relation[2]) };
    }
    const interval = cellBetween.exec(expression);
    if (interval && Number.isFinite(+interval[2]) && Number.isFinite(+interval[3])) {
      return { test: value => (value >= +interval[2] && value <= +interval[3]) !== !!interval[1] };
    }
    const reference = cellReference.exec(expression);
    if (reference) {
      const axes = referenceAxes.exec(reference[2]);
      if (!axes || ((!axes[1] || !axes[2]) && !base)) return null;
      return {
        address: reference[2], base, relativeColumn: !axes[1], relativeRow: !axes[2],
        test: (value, limit) => Number.isFinite(limit) && compare[reference[1]](value, limit),
      };
    }
    return null;
  }

  const numberCache = new Map(), dateCache = new Map();
  function intl(cache, constructor, locale, options) {
    const key = JSON.stringify([locale, options]);
    if (!cache.has(key)) {
      if (cache.size >= 128) cache.clear();
      cache.set(key, new constructor(locale, options));
    }
    return cache.get(key);
  }
  const number = (value, locale, options) => intl(numberCache, Intl.NumberFormat, locale, options).format(value);
  const dateField = (value, locale, field, width) => intl(dateCache, Intl.DateTimeFormat, locale, {
    timeZone: 'UTC', calendar: 'gregory', [field]: width,
  }).formatToParts(value).find(part => part.type === field)?.value || '';

  const weekRules = new Map();
  const calendarLocale = new Intl.DateTimeFormat().resolvedOptions().locale;
  // CLDR weekData supplies the four-day territories for browsers that omit minimalDays.
  const fourDayWeek = new Set(('AD AN AT AX BE BG CH CZ DE DK EE ES FI FJ FO FR GB GF GG GI GP GR '
    + 'HU IE IM IS IT JE LI LT LU MC MQ NL NO PL PT RE RU SE SJ SK SM VA').split(' '));
  const dayMs = 86400000;

  function calendarWeek(timestamp, locale) {
    if (!weekRules.has(locale)) {
      if (weekRules.size >= 128) weekRules.clear();
      const language = new Intl.Locale(locale);
      const info = language.getWeekInfo?.() || language.weekInfo;
      weekRules.set(locale, {
        firstDay: info?.firstDay ?? 1,
        minimalDays: info?.minimalDays ?? (fourDayWeek.has(language.maximize().region) ? 4 : 1),
      });
    }
    const { firstDay, minimalDays } = weekRules.get(locale);
    function firstWeek(year) {
      const january = new Date(0);
      january.setUTCFullYear(year, 0, 1);
      const preceding = ((january.getUTCDay() || 7) + 7 - firstDay) % 7;
      return january.valueOf() + ((7 - preceding < minimalDays ? 7 : 0) - preceding) * dayMs;
    }
    const year = timestamp.getUTCFullYear();
    const time = timestamp.valueOf();
    const current = firstWeek(year);
    const next = firstWeek(year + 1);
    const start = time < current ? firstWeek(year - 1) : time >= next ? next : current;
    return 1 + Math.floor((time - start) / (7 * dayMs));
  }

  function decimal(value, term, locale) {
    const formatter = intl(numberCache, Intl.NumberFormat, locale, {
      useGrouping: term.group, minimumIntegerDigits: Math.max(1, term.integers),
      minimumFractionDigits: Math.min(term.decimals, term.minDecimals ?? term.decimals),
      maximumFractionDigits: term.decimals,
    });
    if (!term.embedded.length) return formatter.format(value);
    const parts = formatter.formatToParts(value);
    let result = parts.map(part => part.value).join('');
    const digits = [];
    let offset = 0, integerEnd = 0;
    for (const part of parts) {
      if (part.type === 'decimal') break;
      if (part.type === 'integer') {
        for (const digit of part.value) {
          digits.push(offset);
          offset += digit.length;
        }
        integerEnd = offset;
      } else {
        offset += part.value.length;
      }
    }
    const insertions = new Map();
    for (const { position, text } of term.embedded) {
      const at = position === 0 ? integerEnd : digits[Math.max(0, digits.length - position)] ?? integerEnd;
      insertions.set(at, (insertions.get(at) || '') + text);
    }
    // Positions refer to the original integer digits, including when a literal contains digits or punctuation.
    for (const [at, text] of [...insertions].sort(([left], [right]) => right - left)) {
      result = result.slice(0, at) + text + result.slice(at);
    }
    return result;
  }

  function fraction(value, term, locale) {
    const mixed = term.fractionWhole;
    const whole = mixed ? Math.floor(value) : 0;
    const remainder = value - whole;
    let d = term.denominator || 1, n = Math.round(remainder * d);
    // Choose the nearest representable rational with the available number of digits.
    if (!term.denominator && !Number.isInteger(remainder)) {
      const limit = 10 ** term.denominatorDigits - 1;
      let error = Math.abs(remainder - n);
      // Continued fractions and the last denominator that fits.
      let p0 = 0, q0 = 1, p1 = 1, q1 = 0, x = remainder;
      while (Number.isFinite(x)) {
        const a = Math.floor(x), p = p0 + a * p1, q = q0 + a * q1;
        if (q > limit) {
          const k = Math.floor((limit - q0) / q1);
          const top = p0 + k * p1, bottom = q0 + k * q1;
          if (bottom && Math.abs(remainder - top / bottom) < error) { n = top; d = bottom; }
          break;
        }
        const nextError = Math.abs(remainder - p / q);
        if (nextError < error) { n = p; d = q; error = nextError; }
        if (!error || x === a) break;
        [p0, q0, p1, q1] = [p1, q1, p, q];
        x = 1 / (x - a);
      }
    }
    const padding = (digits, size) => digits.padStart(size, ' ');
    const digits = (v, minimumIntegerDigits = 1) => number(v, locale, { minimumIntegerDigits, useGrouping: false });
    const denominator = padding(digits(d), term.denominatorDigits);
    if (!mixed) {
      return ' '.repeat(term.numeratorDigits) + digits(n) + '/' + denominator;
    }
    const integer = whole + Math.floor(n / d), numerator = n % d;
    const base = digits(integer, Math.max(1, term.integers));
    if (!numerator) {
      return base + ' '.repeat(2 + term.numeratorDigits + term.denominatorDigits);
    }
    return (integer || term.integers ? base : '') + ' '
      + padding(digits(numerator), term.numeratorDigits) + '/' + denominator;
  }

  function formatValue(formats, name, raw, kind, fallback, nullDate) {
    const numeric = raw !== '' && Number.isFinite(+raw);
    let fmt = formats.get(name);
    if (!fmt || kind === 'e' || (kind === 't' && fmt.type !== 'text-style')) return { text: fallback };
    if (!numeric && kind !== 't' && fmt.type !== 'boolean-style') return { text: fallback };
    const value = +raw;
    const rules = fmt.rules.filter(rule => formats.has(rule.name));
    const rule = numeric && rules.find(rule => compare[rule.op](value, rule.value));
    // Either the selected map or the fallback can be the explicit negative section.
    const negativeSection = value < 0 && (rule
      ? !compare[rule.op](0, rule.value)
      : rules.some(other => other.value === 0 && compare[other.op](0, other.value)));
    if (rule) fmt = formats.get(rule.name);
    const [only] = fmt.terms;
    if (fmt.type === 'number-style' && fmt.terms.length === 1 && only.type === 'number'
      && !only.explicitDecimals && only.integers === 1 && !only.group && only.factor === 1 && !only.embedded.length) {
      return { text: fallback, foreground: fmt.ink };
    }
    const magnitude = Math.abs(value);
    const hasAmPm = fmt.terms.some(term => term.type === 'am-pm');
    const secondsTerm = fmt.terms.find(term => term.type === 'seconds');
    const precision = 10 ** (secondsTerm?.decimals || 0);
    const seconds = value * 86400;
    // Round the clock once so a seconds carry also reaches minutes and hours.
    const rounded = Math.sign(seconds) * Math.round(Math.abs(seconds) * precision) / precision;
    const elapsedSeconds = Math.floor(Math.abs(rounded));
    const timestamp = new Date((value + nullDate) * 86400000);
    const clock = new Date(Math.floor(rounded) * 1000);
    const parts = [];
    for (const term of fmt.terms) {
      const { locale } = fmt;
      const long = term.long ? '2-digit' : 'numeric';
      const field = (name, width) => dateField(timestamp, locale, name, width);
      const thaiBuddhist = term.calendar === 'buddhist' && /^th(?:-|$)/i.test(locale);
      const japanese = term.calendar === 'gengou' && /^ja(?:-|$)/i.test(locale);
      const digits = (v, size) => number(v, locale, { minimumIntegerDigits: size, useGrouping: false });
      const time = (regular, total) => digits(fmt.elapsed ? total : regular, term.long ? 2 : 1);
      // ODF display-factor is the divisor (1,000 for one trailing comma).
      const multiplier = Number.isFinite(term.factor) && term.factor>0 ? 1/term.factor : 1;
      const scaled = magnitude * multiplier * (fmt.type === 'percentage-style' ? 100 : 1);
      if ((fmt.type === 'date-style' || fmt.type === 'time-style') && !Number.isFinite(timestamp.valueOf())) {
        return { text: fallback };
      }
      switch (term.type) {
        case 'text': parts.push(term.text); break;
        case 'text-content': parts.push(fallback); break;
        case 'currency-symbol': parts.push(term.text); break;
        case 'boolean': parts.push(numeric ? (value ? 'TRUE' : 'FALSE') : fallback); break;
        case 'number': parts.push(decimal(scaled, term, locale)); break;
        case 'scientific-number': {
          const integerDigits = Math.max(1, term.integers);
          const shift = integerDigits - 1;
          const [standard, exponent] = scaled.toExponential(term.decimals + shift).split('e').map(Number);
          if (!Number.isFinite(exponent)) return { text: fallback };
          const mantissa = standard * 10 ** shift;
          const exp = exponent - shift;
          parts.push(decimal(mantissa, term, locale) + 'E' + (exp < 0 ? '-' : term.exponentSign ? '+' : '')
            + digits(Math.abs(exp), term.exponent));
          break;
        }
        case 'fraction': parts.push(fraction(scaled, term, locale)); break;
        case 'day': parts.push(field('day', long)); break;
        case 'month': parts.push(field('month', term.textual ? (term.long ? 'long' : 'short') : long)); break;
        case 'year': {
          if (thaiBuddhist) {
            const format = intl(dateCache, Intl.DateTimeFormat, locale, { timeZone: 'UTC', calendar: 'buddhist', year: 'numeric' });
            parts.push(format.formatToParts(timestamp).find(part => part.type === 'year')?.value || '');
          } else if (japanese) {
            const format = intl(dateCache, Intl.DateTimeFormat, locale, { timeZone: 'UTC', calendar: 'japanese', year: 'numeric' });
            const year = format.formatToParts(timestamp).find(part => part.type === 'year')?.value;
            parts.push(year ? digits(year === '元' ? 1 : Number(year), term.long ? 2 : 1) : '');
          } else parts.push(field('year', term.long ? 'numeric' : '2-digit'));
          break;
        }
        case 'day-of-week': parts.push(field('weekday', term.long ? 'long' : 'short')); break;
        case 'week-of-year': parts.push(digits(calendarWeek(timestamp, calendarLocale), 1)); break;
        case 'quarter': {
          const quarter = Math.floor(timestamp.getUTCMonth() / 3) + 1;
          const label = digits(quarter, 1);
          if (/^en(?:-|$)/i.test(locale)) {
            const suffix = ['st', 'nd', 'rd', 'th'][quarter - 1];
            parts.push(term.long ? label + suffix + ' quarter' : 'Q' + label);
          } else {
            parts.push(label);
          }
          break;
        }
        case 'era': {
          const calendar = japanese ? 'japanese' : thaiBuddhist ? 'buddhist' : 'gregory';
          const era = japanese ? (term.long ? 'long' : 'narrow')
            : (term.long && locale.toLowerCase() !== 'en-us' ? 'long' : 'short');
          const format = intl(dateCache, Intl.DateTimeFormat, locale, { timeZone: 'UTC', calendar, era, year: 'numeric' });
          parts.push(format.formatToParts(timestamp).find(part => part.type === 'era')?.value || '');
          break;
        }
        case 'hours': {
          const hours = clock.getUTCHours();
          parts.push(time(hasAmPm ? hours % 12 || 12 : hours, Math.floor(elapsedSeconds / 3600)));
          break;
        }
        case 'minutes': parts.push(time(clock.getUTCMinutes(), Math.floor(elapsedSeconds / 60) % (fmt.terms.some(t => t.type === 'hours') ? 60 : Infinity))); break;
        case 'seconds': {
          const hasLargerUnit = fmt.terms.some(t => t.type === 'hours' || t.type === 'minutes');
          if (term.decimals > 0) {
            const shown = fmt.elapsed && !hasLargerUnit ? Math.abs(rounded) : ((rounded % 60) + 60) % 60;
            parts.push(decimal(shown, { ...term, integers: term.long ? 2 : 1 }, locale));
          } else parts.push(time(clock.getUTCSeconds(), elapsedSeconds % (hasLargerUnit ? 60 : Infinity)));
          break;
        }
        case 'am-pm': {
          const format = intl(dateCache, Intl.DateTimeFormat, locale, { timeZone: 'UTC', hour: 'numeric', hour12: true });
          parts.push(format.formatToParts(clock).find(part => part.type === 'dayPeriod')?.value || '');
          break;
        }
        default: return { text: fallback };
      }
    }
    if (!parts.length) return { text: fallback };
    const percent = fmt.type === 'percentage-style' && fmt.terms.find(term => term.type === 'number');
    const roundedZero = percent && magnitude / (Number.isFinite(percent.factor) && percent.factor>0 ? percent.factor : 1) * 100
      < 0.5 / 10 ** percent.decimals;
    const sign = value < 0 && !negativeSection && !roundedZero && /^(number|percentage|currency)-style$/.test(fmt.type)
      || value < 0 && fmt.elapsed ? '-' : '';
    return { text: sign + parts.join(''), foreground: fmt.ink };
  }

  function odfText(node) {
    for (const space of all(node, 'text', 's')) {
      space.replaceWith(' '.repeat(integer(attr(space, 'text', 'c'), 1, 1, 4096)));
    }
    for (const tab of all(node, 'text', 'tab')) tab.replaceWith('\t');
    for (const lineBreak of all(node, 'text', 'line-break')) lineBreak.replaceWith('\n');
    return node?.textContent || '';
  }

  function chartDataReference(address) {
    const dot = address.lastIndexOf('.');
    const table = dot < 0 ? '' : address.slice(0, dot).replace(/^\$/, '').replace(/^'(.*)'$/, '$1').replaceAll("''", "'");
    const match = /^\$?([a-z]+)\$?(\d+)$/i.exec(address.slice(dot + 1));
    if (!match) return null;
    const column = Array.from(match[1].toUpperCase()).reduce((n, current) => n * 26 + current.charCodeAt(0) - 64, 0) - 1;
    const row = Number(match[2]) - 1;
    return row >= 0 && row < maxRows && column >= 0 && column < maxCols ? { table, row, column } : null;
  }

  function chartDataRows(table) {
    const rows = [];
    let rowIndex = 0;
    for (const row of all(table, 'table', 'table-row')) {
      if (rowIndex >= maxRows) break;
      const end = Math.min(maxRows, rowIndex + repeat(row, 'rows', maxRows));
      let column = 0;
      const cells = [];
      for (const cell of elements(row)) {
        if (column >= maxCols) break;
        if (!is(cell, 'table', 'table-cell') && !is(cell, 'table', 'covered-table-cell')) continue;
        const next = Math.min(maxCols, column + repeat(cell, 'columns', maxCols));
        const paragraphs = all(cell, 'text', 'p').map(chartTitleText);
        const value = attr(cell, 'office', 'value');
        const text = paragraphs.length ? paragraphs.join('\n') : attr(cell, 'office', 'string-value');
        const raw = value && Number.isFinite(Number(value)) ? value : '';
        if (value !== 'NaN' && (text || raw)) cells.push({ start: column, end: next, value: { text: text || raw, raw } });
        column = next;
      }
      if (cells.length) rows.push({ start: rowIndex, end, cells });
      rowIndex = end;
    }
    return rows;
  }

  function embeddedChartData(chart) {
    const tables = new Map(elements(chart).filter(node => is(node, 'table', 'table'))
      .map(node => [attr(node, 'table', 'name'), node]).filter(([name]) => name));
    const parsed = new Map();
    const reference = address => {
      const [start, end = start, extra] = address.split(':');
      const first = chartDataReference(start);
      if (extra !== undefined || !first || !tables.has(first.table)) return undefined;
      const last = chartDataReference(end);
      return last && (!last.table || last.table === first.table) ? { first, last } : null;
    };
    return {
      usesEmbeddedTable: address => reference(address) !== undefined,
      vector(address, limit) {
        const range = reference(address);
        if (range === undefined) return undefined;
        if (!range) return [];
        const { first, last } = range;
        const height = last.row - first.row + 1, width = last.column - first.column + 1;
        if (height < 1 || width < 1 || Math.min(height, width) > 1) return [];
        if (!parsed.has(first.table)) parsed.set(first.table, chartDataRows(tables.get(first.table)));
        const rows = parsed.get(first.table);
        return Array.from({ length: Math.min(height * width, limit) }, (_, index) => {
          const sourceRow = runAt(rows, first.row + (height > 1 ? index : 0));
          return sourceRow && runAt(sourceRow.cells, first.column + (width > 1 ? index : 0))?.value;
        });
      },
    };
  }

  function readChart(text) {
    const doc = xml(text);
    const chart = all(doc, 'chart', 'chart')[0];
    if (!chart) return null;
    const categories = all(chart, 'chart', 'categories')[0];
    const title = elements(chart).find(node => is(node, 'chart', 'title'));
    const chartClass = attr(chart, 'chart', 'class');
    const plot = all(chart, 'chart', 'plot-area')[0];
    const axes = ['x', 'y'].map(dimension => elements(plot).find(node => is(node, 'chart', 'axis')
      && attr(node, 'chart', 'dimension') === dimension && !attr(node, 'chart', 'name').startsWith('secondary-')));
    const axisTitles = axes.map(axis => elements(axis).find(node => is(node, 'chart', 'title')));
    const plotStyle = plot && attr(plot, 'chart', 'style-name');
    const style = plotStyle && all(doc, 'style', 'style').find(item => attr(item, 'style', 'name') === plotStyle);
    const properties = elements(style).find(item => is(item, 'style', 'chart-properties'));
    const scaleName = attr(axes[1], 'chart', 'style-name');
    const scaleStyle = scaleName && all(doc, 'style', 'style').find(item => attr(item, 'style', 'name') === scaleName);
    const scaleProperties = elements(scaleStyle).find(item => is(item, 'style', 'chart-properties'));
    const axisScale = properties => {
      const number = name => {
        const raw = attr(properties, 'chart', name);
        return raw && Number.isFinite(Number(raw)) ? Number(raw) : null;
      };
      return {
        minimum: number('minimum'), maximum: number('maximum'), interval: number('interval-major'),
        reversed: ['true', '1'].includes(attr(properties, 'chart', 'reverse-direction')),
        logarithmic: ['true', '1'].includes(attr(properties, 'chart', 'logarithmic')),
      };
    };
    const hasValueScale = !!axes[1] && ['chart:bar', 'chart:line', 'chart:area', 'chart:scatter', 'chart:radar', 'chart:stock'].includes(chartClass)
      && (!scaleName || !!scaleStyle);
    const columns = chartClass === 'chart:bar' && (!properties || attr(properties, 'chart', 'vertical') !== 'true');
    const seriesNodes = all(chart, 'chart', 'series');
    const dataSeries = seriesNodes.filter(node => attr(node, 'chart', 'values-cell-range-address'));
    const fills = new Map(all(doc, 'style', 'style').map(style => {
      const graphic = elements(style).find(item => is(item, 'style', 'graphic-properties'));
      const ink=colour(attr(graphic,'svg','stroke-color'));
      const width=measure(attr(graphic,'svg','stroke-width'));
      const stroke=attr(graphic,'draw','stroke');
      const props=elements(style).find(item=>is(item,'style','chart-properties'));
      const number=attr(props,'chart','data-label-number'), category=attr(props,'chart','data-label-text');
      const label=number || category ? (number==='value'?1:0)+(category==='true'?2:0) : undefined;
      return [attr(style,'style','name'),{
        label,
        fill:colour(attr(graphic,'draw','fill-color')),
        border:stroke==='none'?{width:0,ink:ink||'#000000'}:
          ink && width>0 ? {ink,width} : undefined,
      }];
    }));
    function pointFills(node,property) {
      const result = [];
      for (const point of elements(node)) {
        if (!is(point, 'chart', 'data-point')) continue;
        const run = Math.max(1, Number.parseInt(attr(point, 'chart', 'repeated'), 10) || 1);
        const fill = fills.get(attr(point, 'chart', 'style-name'))?.[property];
        for (let i = 0; i < run && result.length < 500; i++) result.push(fill);
        if (result.length >= 500) break;
      }
      return result;
    }
    const series = dataSeries.map(node => ({
      fills: pointFills(node,'fill'),
      borders: pointFills(node,'border'),
      pointLabels: pointFills(node,'label'),
      seriesLabel: fills.get(attr(node,'chart','style-name'))?.label,
      values: attr(node, 'chart', 'values-cell-range-address'),
      label: attr(node, 'chart', 'label-cell-address'),
      domain: attr(elements(node).find(child => is(child, 'chart', 'domain')), 'table', 'cell-range-address'),
    }));
    const sameSeriesType = seriesNodes.every(node => !attr(node, 'chart', 'class') || attr(node, 'chart', 'class') === chartClass);
    const area = chartClass === 'chart:area' && sameSeriesType
      && !['true', '1'].includes(attr(properties, 'chart', 'percentage')) ? {
        stacked: ['true', '1'].includes(attr(properties, 'chart', 'stacked')),
        useZero: attr(properties, 'chart', 'treat-empty-cells') === 'use-zero',
      } : null;
    const data = embeddedChartData(chart);
    const categoryAddress = categories ? attr(categories, 'table', 'cell-range-address') : '';
    const xy = chartClass === 'chart:scatter' && sameSeriesType && series.length === 1 && !!series[0].domain;
    const net = chartClass === 'chart:radar' && sameSeriesType && series.length > 0
      && !['true', '1'].includes(attr(properties, 'chart', 'stacked'));
    const styles = xy || net ? all(doc, 'style', 'style') : [];
    function seriesAppearance(node) {
      const name = attr(node, 'chart', 'style-name');
      const style = name && styles.find(item => attr(item, 'style', 'name') === name);
      const graphic = elements(style).find(item => is(item, 'style', 'graphic-properties'));
      const seriesProperties = elements(style).find(item => is(item, 'style', 'chart-properties'));
      return {
        connected: attr(graphic, 'draw', 'stroke') !== 'none',
        marks: (attr(seriesProperties, 'chart', 'symbol-type') || attr(properties, 'chart', 'symbol-type')) !== 'none',
        symbol: attr(seriesProperties, 'chart', 'symbol-name'),
        width: measure(attr(seriesProperties, 'chart', 'symbol-width')),
        height: measure(attr(seriesProperties, 'chart', 'symbol-height')),
        lineWidth: measure(attr(graphic, 'svg', 'stroke-width')),
        skipMissing: attr(properties, 'chart', 'treat-empty-cells') === 'ignore',
        ink: colour(attr(graphic, 'draw', 'fill-color')),
        line: colour(attr(graphic, 'svg', 'stroke-color')),
      };
    }
    const domainStyle = xy && all(doc, 'style', 'style')
      .find(item => attr(item, 'style', 'name') === attr(axes[0], 'chart', 'style-name'));
    const domainScale = xy ? axisScale(elements(domainStyle).find(item => is(item, 'style', 'chart-properties'))) : null;
    const markerStyle = name => {
      const marker = elements(plot).find(node => is(node, 'chart', name));
      const styleName = attr(marker, 'chart', 'style-name');
      const definition = styleName && all(doc, 'style', 'style').find(node => attr(node, 'style', 'name') === styleName);
      const graphic = elements(definition).find(node => is(node, 'style', 'graphic-properties'));
      return { fill: colour(attr(graphic, 'draw', 'fill-color')), line: colour(attr(graphic, 'svg', 'stroke-color')) };
    };
    const stock = chartClass === 'chart:stock' && series.length === 4
      && ['true', '1'].includes(attr(properties, 'chart', 'japanese-candle-stick')) ? {
        gain: markerStyle('stock-gain-marker'), loss: markerStyle('stock-loss-marker'), range: markerStyle('stock-range-line'),
      } : null;
    const propertiesFor = element => {
      const name = attr(element, 'chart', 'style-name');
      const style = name && all(doc, 'style', 'style').find(n => attr(n, 'style', 'name') === name);
      return elements(style).find(n => is(n, 'style', 'chart-properties'));
    };
    const seriesStyle = propertiesFor(dataSeries[0]);
    const errorStyle = attr(seriesStyle, 'chart', 'error-category') ? seriesStyle
      : propertiesFor(all(dataSeries[0], 'chart', 'error-indicator')[0]);
    const errorAmount = Number(attr(errorStyle, 'chart', 'error-upper-limit'));
    const trendStyle = attr(seriesStyle, 'chart', 'regression-type') ? seriesStyle
      : propertiesFor(all(dataSeries[0], 'chart', 'regression-curve')[0]);
    const categoryChart = chartClass === 'chart:bar' || chartClass === 'chart:line' || !!area;
    return {
      legend: !!all(chart, 'chart', 'legend').length,
      grid: !!all(axes[1], 'chart', 'grid').length,
      labels: attr(propertiesFor(dataSeries[0]), 'chart', 'data-label-number') === 'value',
      trend: attr(trendStyle, 'chart', 'regression-type'),
      trends: dataSeries.map(node => attr(propertiesFor(node), 'chart', 'regression-type') ||
        attr(propertiesFor(all(node, 'chart', 'regression-curve')[0]), 'chart', 'regression-type')),
      error: attr(errorStyle, 'chart', 'error-category') === 'constant' && Number.isFinite(errorAmount) ? errorAmount : 0,
      title: odfText(title),
      titleEditable: !title || !attr(title, 'table', 'cell-range'),
      axisTitles: axisTitles.map(odfText),
      scaleEditable: hasValueScale && categoryChart,
      valueScale: hasValueScale ? axisScale(scaleProperties) : null,
      axesEditable: categoryChart && axes.every(Boolean)
        && axisTitles.every(item => !item || !attr(item, 'table', 'cell-range')),
      kind: columns ? 'column' : chartClass.split(':').at(-1),
      kindEditable: categoryChart && sameSeriesType,
      area,
      pie: chartClass === 'chart:circle' && sameSeriesType && series.length === 1,
      scatter: xy ? seriesAppearance(dataSeries[0]) : null,
      radar: net ? dataSeries.map(seriesAppearance) : null,
      domainScale,
      stock,
      categories: categoryAddress,
      embeddedVector: data.vector,
      usesEmbeddedTable: [categoryAddress, ...series.flatMap(({ values, label, domain }) => [values, label, domain])]
        .some(data.usesEmbeddedTable),
      series,
    };
  }

  return { load, readChart };
})();
