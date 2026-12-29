# Roadmap to Apache OpenOffice parity

This roadmap follows the Calc milestone with an offline browser implementation of the Apache OpenOffice workflows in the Wayfinder specification. Apache OpenOffice 4.1.17 is the reference for the current parity checks. [Apache OpenOffice product description](https://www.openoffice.org/product/index.html) · [Wayfinder inputs](README.md#inputs)

The [first Writer release](writer/README.md) covers the editing and review
workflows below. Broader page layout and tracked-change compatibility remain
part of the parity work.

| Order | Workstream | What to verify |
| --- | --- | --- |
| 1 | Shared document foundation and Calc compatibility | Reuse local OpenDocument loading, saving, recovery, undo, printing and accessibility. Extend Calc coverage for custom formats, array and reference edge cases, advanced pivots and validations, and Excel interoperability. |
| 2 | Writer | Open, edit and save ODT with styles, lists, tables, images, sections, headers, footnotes and review changes. Compare page breaks, printed pages and reopened content against OpenOffice. |
| 3 | Draw and Impress | Share a drawing editor for ODG and ODP. Verify shapes, connectors, layers and page layouts in Draw. Verify slide masters, notes, presentations, transitions and animations in Impress. |
| 4 | Math | Edit and render formulas, save standalone ODF formula files, and reopen equations embedded in Writer and other documents. |
| 5 | Base | Add local database tables, queries, forms and reports. Verify saved database documents, validation, transactions and report generation. Qualify external database connections as a separate deployment capability. |
| 6 | Suite interoperability | Exercise linked and embedded objects across apps. Qualify legacy and Microsoft Office formats, document protection, printing and PDF export, plus the supported automation and extension interfaces. |

Each workstream starts with a reusable set of OpenOffice fixtures and a pinned native reference build. A release check exercises the same edit in both apps and verifies native reopen. Layout features also need a visual comparison. External data, macros and extensions need an explicit permission model so an ordinary document can still open offline.

The [Calc roadmap](ROADMAP.md) records the remaining Calc-specific compatibility gaps and the evidence for the shipped workflows.
