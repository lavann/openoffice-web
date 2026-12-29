# Roadmap to Apache OpenOffice parity

[Hart Office](https://office.harten.io/) · [Calc roadmap](ROADMAP.md) · [Changelog](CHANGELOG.md) · [Wayfinder inputs](README.md#inputs)

## Available now

- [Calc](calc/README.md) opens and saves ODS workbooks. Its first milestone
  covers the seven stages in the [Calc roadmap](ROADMAP.md). More recent
  work adds formatting, conditional rules and the chart wizard.
- [Writer](writer/README.md) opens, edits and saves ODT documents. Its first
  release includes paragraph editing, tables, pictures and review of supported
  changes. Broader pagination and tracked-change coverage remain open.

## Work towards parity

The table lists the order of work and what to verify. It includes capabilities
that are still planned. Apache OpenOffice 4.1.17 is the current reference for
comparison. See the [Apache OpenOffice product description](https://www.openoffice.org/product/index.html).

| Order | Workstream | What to verify |
| --- | --- | --- |
| 1 | Shared document foundation and Calc compatibility | Reuse local OpenDocument loading, saving, recovery, undo, printing and accessibility. Extend Calc coverage for custom formats, array and reference edge cases, advanced pivots and validations, and Excel interoperability. |
| 2 | Writer | Open, edit and save ODT with styles, lists, tables, images, sections, headers, footnotes and review changes. Compare page breaks, printed pages and reopened content against OpenOffice. |
| 3 | Draw and Impress | Share a drawing editor for ODG and ODP. Verify shapes, connectors, layers and page layouts in Draw. Verify slide masters, notes, presentations, transitions and animations in Impress. |
| 4 | Math | Edit and render formulas, save standalone ODF formula files, and reopen equations embedded in Writer and other documents. |
| 5 | Base | Add local database tables, queries, forms and reports. Verify saved database documents, validation, transactions and report generation. Qualify external database connections as a separate deployment capability. |
| 6 | Suite interoperability | Exercise linked and embedded objects across apps. Qualify legacy and Microsoft Office formats, document protection, printing and PDF export, plus the supported automation and extension interfaces. |

## How to check a workflow

Start with reusable fixtures and a pinned OpenOffice build. Perform the same
edit in each application, save and reopen in OpenOffice, and compare the
results. Compare layout visually when positioning matters. External data,
macros and extensions require explicit permission before use so ordinary
documents can still open offline.

See the [verification notes](docs/verification.md) for completed comparisons
and their limits.
