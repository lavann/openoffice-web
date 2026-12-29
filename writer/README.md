# Hart Office Writer

Writer edits OpenDocument Text files locally in the browser. The first workflow
opens, edits and saves paragraphs, headings, lists and tables. The editor keeps
the package and patches edited content, so unrelated styles and media survive
a round trip. Password-protected and signed input is refused.

## Build

Use Rust with the wasm32-unknown-unknown target and Node.js. From the repository
root, run these commands in a shell with Cargo on its path.

```sh
cargo test --locked --release --manifest-path writer/engine/Cargo.toml
cargo build --locked --release --target wasm32-unknown-unknown --manifest-path writer/engine/Cargo.toml
cp writer/engine/target/wasm32-unknown-unknown/release/writer_package.wasm writer/web/package.wasm
node writer/build.mjs
```

Open `writer/dist/writer.html` directly from disk. The package engine shares
Calc's Rust ZIP reader and writer. The browser uses a namespace-aware XML model,
a separate editable view and a download for each save.

## Reference checks

The [Wayfinder inputs](../README.md#inputs) guide the implementation.
Documentation pages 8, 11, 26, 69 and 76 describe document objects, layout,
protected content and text edits. Specification pages 78–80 and 96 distinguish
an edit from a saved package and a successful reopen.

On 29 December 2026, offline Chromium and Apache OpenOffice 4.1.17 on Ubuntu
edited the same native ODT. Both reopened copies agreed on text, the retained
bold run, heading style and table values. The browser also created a separate
ODT with a heading, significant spaces, numbered list and 2×2 table. OpenOffice
read them back. A failed open kept the current document in the editor.

## Page layout and objects

Writer displays saved page dimensions and margins, explicit page breaks,
running headers and footers, protected sections, footnotes and embedded images.
From the toolbar, insert a section around a paragraph, add a footnote, insert
a PNG or JPEG, edit simple running text, or print. Paragraphs containing
unsupported objects or embedded fields are read-only to protect their structure.
The first master page supplies the running text. Long automatically flowing
pages, advanced page styles and floating frames can differ from the native layout.

Two A4 fixtures produced the same page count, page boundaries and text per
page in Chromium and OpenOffice. The raster comparison showed differences
in line spacing, image position and the footnote separator. OpenOffice
confirmed the protected section survived another section's edit, and read
the new image, header, footer and footnote from the browser-created file.

## Review

Use **Suggest edit** to propose a replacement for the current paragraph.
Writer records the deletion and insertion separately under the author name
Hart Office. **Review** lets you accept or reject supported single-paragraph
changes. Unsupported ranges stay in the package. Edits outside this action
are direct edits.

Writer accepted and rejected an OpenOffice-created pair of changes, then
OpenOffice reopened both results and found the expected text and zero pending
changes. For the reverse test, OpenOffice identified both revisions, displayed
the final text with changes hidden, and exported that text to PDF. The headless
bulk acceptance command left both changes pending, so that operation is unverified.

## Paragraph editing

Choose **Example** to try a document with a heading and editable table. Use
**Paragraph** for font, point size and alignment, and **Insert** for tables,
images, page breaks and notes. In a table, Tab and Shift+Tab move between
editable cells. Backspace joins adjacent editable paragraphs at the start of
a paragraph. OpenOffice verified the example edit and a bold, centred
18-point paragraph using Liberation Sans.
