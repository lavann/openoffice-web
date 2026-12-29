'use strict';

const ODT = 'application/vnd.oasis.opendocument.text';
const ns = {
  office: 'urn:oasis:names:tc:opendocument:xmlns:office:1.0',
  text: 'urn:oasis:names:tc:opendocument:xmlns:text:1.0',
  style: 'urn:oasis:names:tc:opendocument:xmlns:style:1.0',
  table: 'urn:oasis:names:tc:opendocument:xmlns:table:1.0',
  draw: 'urn:oasis:names:tc:opendocument:xmlns:drawing:1.0',
  fo: 'urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0',
  svg: 'urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0',
  manifest: 'urn:oasis:names:tc:opendocument:xmlns:manifest:1.0',
  xlink: 'http://www.w3.org/1999/xlink',
  dc: 'http://purl.org/dc/elements/1.1/',
};
const namespaces = Object.entries(ns).map(([name, uri]) => 'xmlns:' + name + '="' + uri + '"').join(' ');
const utf8 = new TextEncoder();
const decode = bytes => new TextDecoder('utf-8', { fatal: true }).decode(bytes);
const xml = node => new XMLSerializer().serializeToString(node);
const all = (node, prefix, name) => Array.from(node.getElementsByTagNameNS(ns[prefix], name));
const first = (node, prefix, name) => node.getElementsByTagNameNS(ns[prefix], name)[0];
const attr = (node, prefix, name) => node?.getAttributeNS(ns[prefix], name) ?? '';
const is = (node, prefix, name) => node?.namespaceURI === ns[prefix] && node.localName === name;
const isParagraph = node => is(node, 'text', 'p') || is(node, 'text', 'h');

function make(doc, tag, attributes = {}) {
  const node = doc.createElementNS(ns[tag.split(':')[0]], tag);
  for (const [key, value] of Object.entries(attributes)) {
    node.setAttributeNS(ns[key.split(':')[0]], key, String(value));
  }
  return node;
}

function parse(source) {
  if (/<!DOCTYPE|<!ENTITY/i.test(source)) throw new Error('This document uses unsupported XML declarations.');
  const doc = new DOMParser().parseFromString(source, 'application/xml');
  if (doc.querySelector('parsererror')) throw new Error('Invalid OpenDocument XML.');
  return doc;
}

function convert(engine, input, saving) {
  const ptr = engine.reserve_input(input.byteLength);
  if (!ptr) throw new Error('Choose a document smaller than 64 MiB.');
  new Uint8Array(engine.memory.buffer, ptr, input.byteLength).set(input);
  const ok = engine.convert(saving);
  const data = new Uint8Array(engine.memory.buffer, engine.output_ptr(), engine.output_len()).slice();
  if (!ok) throw new Error(decode(data));
  return data;
}

function unpack(engine, bytes) {
  const data = convert(engine, bytes, false);
  const view = new DataView(data.buffer);
  const files = new Map();
  for (let cursor = 0; cursor < data.length;) {
    const nameSize = view.getUint32(cursor, true);
    const size = view.getUint32(cursor + 4, true);
    cursor += 8;
    const name = decode(data.subarray(cursor, cursor + nameSize));
    cursor += nameSize;
    if (name !== 'mimetype') files.set(name, data.subarray(cursor, cursor + size));
    cursor += size;
  }
  return files;
}

function pack(engine, files) {
  const entries = Array.from(files, ([name, data]) => [utf8.encode(name), data]);
  const size = entries.reduce((sum, [name, data]) => sum + name.length + data.length + 8, 0);
  if (size > 64 * 1024 * 1024) throw new Error('This document exceeds the 64 MiB editing limit.');
  const buffer = new Uint8Array(size);
  const view = new DataView(buffer.buffer);
  let cursor = 0;
  for (const [name, data] of entries) {
    view.setUint32(cursor, name.length, true);
    view.setUint32(cursor + 4, data.length, true);
    cursor += 8;
    buffer.set(name, cursor);
    cursor += name.length;
    buffer.set(data, cursor);
    cursor += data.length;
  }
  return convert(engine, buffer, true);
}

function emptyXml(type, body) {
  const tag = 'office:document-' + type;
  return parse('<' + tag + ' ' + namespaces + ' office:version="1.2">' + body + '</' + tag + '>');
}

function newDocument() {
  const styles = emptyXml('styles',
    '<office:styles><style:style style:name="Standard" style:family="paragraph"/></office:styles>' +
    '<office:automatic-styles><style:page-layout style:name="Page"><style:page-layout-properties ' +
    'fo:page-width="21cm" fo:page-height="29.7cm" fo:margin="2cm"/></style:page-layout></office:automatic-styles>' +
    '<office:master-styles><style:master-page style:name="Standard" style:page-layout-name="Page"/></office:master-styles>');
  const body = emptyXml('content',
    '<office:automatic-styles/><office:body><office:text><text:p text:style-name="Standard"/></office:text></office:body>');
  const manifest = parse('<manifest:manifest ' + namespaces + ' manifest:version="1.2">' +
    '<manifest:file-entry manifest:full-path="/" manifest:media-type="' + ODT + '"/>' +
    '<manifest:file-entry manifest:full-path="content.xml" manifest:media-type="text/xml"/>' +
    '<manifest:file-entry manifest:full-path="styles.xml" manifest:media-type="text/xml"/></manifest:manifest>');
  return { body, styles, manifest, files: new Map() };
}

function openDocument(engine, bytes) {
  const files = unpack(engine, bytes);
  const required = name => {
    if (!files.has(name)) throw new Error('Missing ' + name + ' in this document.');
    return parse(decode(files.get(name)));
  };
  const manifest = required('META-INF/manifest.xml');
  if (first(manifest, 'manifest', 'encryption-data')) throw new Error('Password-protected files cannot be opened here.');
  if ([...files.keys()].some(key => /^META-INF\/.*signatures\.xml$/i.test(key))) {
    throw new Error('Editing would invalidate this document’s signature.');
  }
  const body = required('content.xml');
  if (!first(body, 'office', 'text')) throw new Error('This file has no Writer text body.');
  const styles = files.has('styles.xml') ? required('styles.xml') : newDocument().styles;
  return { files, manifest, body, styles };
}

function saveDocument(engine, model) {
  const files = new Map(model.files);
  files.set('content.xml', utf8.encode(xml(model.body)));
  files.set('styles.xml', utf8.encode(xml(model.styles)));
  files.delete('Thumbnails/thumbnail.png');
  const manifest = model.manifest.cloneNode(true);
  for (const entry of all(manifest, 'manifest', 'file-entry')) {
    if (attr(entry, 'manifest', 'full-path') === 'Thumbnails/thumbnail.png') entry.remove();
  }
  if (!all(manifest, 'manifest', 'file-entry').some(entry => attr(entry, 'manifest', 'full-path') === 'styles.xml')) {
    manifest.documentElement.append(make(manifest, 'manifest:file-entry', {
      'manifest:full-path': 'styles.xml', 'manifest:media-type': 'text/xml',
    }));
  }
  files.set('META-INF/manifest.xml', utf8.encode(xml(manifest)));
  return pack(engine, files);
}

function automaticStyles(doc) {
  let styles = first(doc, 'office', 'automatic-styles');
  if (!styles) {
    styles = make(doc, 'office:automatic-styles');
    doc.documentElement.insertBefore(styles, first(doc, 'office', 'body') || first(doc, 'office', 'master-styles') || null);
  }
  return styles;
}

function ensureStyle(doc, name, family, properties = {}) {
  const container = automaticStyles(doc);
  if (!Array.from(container.children).some(node => attr(node, 'style', 'name') === name)) {
    const style = make(doc, 'style:style', { 'style:name': name, 'style:family': family });
    for (const [type, attributes] of Object.entries(properties)) {
      style.append(make(doc, 'style:' + type + '-properties', attributes));
    }
    container.append(style);
  }
  return name;
}

function stylesFor(model) {
  const index = new Map();
  for (const doc of [model.styles, model.body]) {
    for (const style of all(doc, 'style', 'style')) {
      index.set(attr(style, 'style', 'family') + ':' + attr(style, 'style', 'name'), style);
    }
  }
  return function properties(node, family = 'paragraph') {
    let name = attr(node, family.startsWith('table') ? 'table' : 'text', 'style-name');
    const props = {};
    const visited = new Set();
    while (name && !visited.has(name)) {
      visited.add(name);
      const style = index.get(family + ':' + name);
      if (!style) break;
      for (const prop of style.children) {
        if (prop.namespaceURI !== ns.style || !prop.localName.endsWith('-properties')) continue;
        for (const field of prop.attributes) props[field.localName] ??= field.value;
      }
      props.list ??= style.getAttributeNS(ns.style, 'list-style-name') ?? undefined;
      name = attr(style, 'style', 'parent-style-name');
    }
    return props;
  };
}

function applyStyle(element, props) {
  for (const name of ['font-size', 'margin-top', 'margin-bottom', 'margin-left', 'margin-right', 'text-indent', 'line-height']) {
    if (/^-?[\d.]+(px|in|cm|mm|pt|%)$/.test(props[name])) element.style.setProperty(name, props[name]);
  }
  const family = props['font-name'] || props['font-family'];
  if (family && /^[\w .'-]+$/.test(family)) element.style.fontFamily = family;
  for (const name of ['font-weight', 'font-style', 'text-align']) {
    if (/^(normal|bold|italic|start|end|center|justify|left|right|\d00)$/.test(props[name])) {
      element.style.setProperty(name, props[name]);
    }
  }
  for (const name of ['color', 'background-color']) {
    if (/^#[a-f\d]{6}$/i.test(props[name])) element.style.setProperty(name, props[name]);
  }
  if (props['text-underline-style'] && props['text-underline-style'] !== 'none') element.style.textDecoration = 'underline';
}

// Convert significant whitespace to explicit ODF elements on save.
function textFragment(doc, value) {
  const result = doc.createDocumentFragment();
  for (const part of value.split(/( +|\t|\n)/)) {
    if (!part) continue;
    if (part === '\t') result.append(make(doc, 'text:tab'));
    else if (part === '\n') result.append(make(doc, 'text:line-break'));
    else if (part[0] === ' ') result.append(make(doc, 'text:s', { 'text:c': part.length }));
    else result.append(doc.createTextNode(part));
  }
  return result;
}
