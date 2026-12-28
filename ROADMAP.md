# Roadmap to full Calc

Aim (Lavan, 23 Dec 2026): "a push towards full Calc. This shows what Wayfinder can do, and the
output fed into an agent with minimal prompts from the operator: we have a quickly built
application that runs locally on a machine even if it is served on a website."

Rule for every stage: the two Wayfinder documents are the basis. The OpenOffice source and a
running copy of OpenOffice are used only to check the result.

| Stage | What the user gets | How it is checked | State | Time taken |
| --- | --- | --- | --- | --- |
| 0 First working version | Open, edit, calculate and save `.ods` in a browser tab | 198,510 formula results compared with OpenOffice's stored results | Done | 51 min |
| 1 Safe to show | Undo and redo. Saving keeps the original's formatting | Saved files opened and compared in OpenOffice 4.1.17 | Done | 1 h 49 min |
| 2 Everyday editing | Fill, paste with reference adjustment, insert and delete rows and columns, sort, resizable columns | Each operation compared with OpenOffice doing the same operation | Done | about 40 min, then about 45 min for saving after row and column changes |
| 3 Looks like the original | Number formats, fonts, colours, column widths, merged cells and frozen panes on screen | Displayed text compared with OpenOffice's; screenshots side by side | Implemented, visual comparison pending | |
| 4 Formula coverage | `INDIRECT`, `OFFSET`, `TEXT`, array formulas, references across sheets, database and financial functions | Recheck the 880 previously excluded formulas in OpenOffice's test files | In progress | |
| 5 Scale | Reduce memory per cell and keep the interface responsive during calculation | Measured on the 300,000-line demo and a full-size sheet | In progress | |
| 6 Analysis | Filters, subtotals, charts, pivot tables, comments, validation | Compared with OpenOffice on its own test files | In progress | |

Can be added at any stage: opening encrypted files, and importing `.xlsx`.

## Known gaps today

- The grid uses installed fonts and saved row heights where available. Side-by-side
  screenshots and wider coverage of custom number formats are pending. Row-height edits save and undo. Stage 3.
- After rows or columns move, a file containing formulas this build cannot read is refused for
  saving (their references could not be updated). Stage 4 removes most of these.
- Analyse filters the grid and groups tables, including two-axis summaries. Its text
  filter criteria and resulting row visibility persist as a native ODS database filter
  and can be reopened and cleared. Advanced imported filters and automatic refresh
  after edits remain open. Supported pivots refresh and export. Column, bar and line
  charts export as native ODS objects. In-place editing of existing pivot and chart layouts, dynamic rules and formula-result validation
  remain open. Stage 6.
- The latest 44-file check excluded 319 formulas. Of these, 41 call macros or add-ins,
  140 are volatile and 138 depend on exclusions. Ctrl+Shift+Enter writes a native ODS
  array block. Supported native arrays reopen with live results and retain their anchor
  formula on save. Imported iteration settings run static circular formulas. General
  spilling arrays and iteration through computed references remain open. Stage 4.
- The worker ran the 300,000-order and full-height demo in a Node harness. The
  largest fixture sends 23.2 MB of layout XML to the page, down from 85.2 MB.
  The worker harness opened that file and drew its viewport in 8.9 seconds. Main-thread
  style parsing and browser frame timing remain open. Stage 5.

Times for completed stages are explained in [CHANGELOG.md](CHANGELOG.md). No estimates are given
for stages not yet started.
