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
| 2 Everyday editing | Fill, paste with reference adjustment, insert and delete rows and columns, sort, resizable columns | Each operation compared with OpenOffice doing the same operation | Built and checked, one gap (below) | about 40 min |
| 3 Looks like the original | Number formats, fonts, colours, column widths, merged cells and frozen panes on screen | Displayed text compared with OpenOffice's; screenshots side by side | Not started | |
| 4 Formula coverage | `INDIRECT`, `OFFSET`, `TEXT`, array formulas, references across sheets, database and financial functions | The 880 formulas currently skipped in OpenOffice's test files | Not started | |
| 5 Scale | Less memory per cell; calculation off the main thread so the page never freezes | Measured on the 300,000-line demo and a full-size sheet | Not started | |
| 6 Analysis | Filters, subtotals, charts, pivot tables, comments, validation | Compared with OpenOffice on its own test files | Not started | |

Can be added at any stage: opening encrypted files, and importing `.xlsx`.

## Known gaps today

- The page does not draw number formats, fonts, colours or column widths from a file. They are
  kept when saving. Stage 3.
- Stage 2 gap: a file that was opened cannot be saved after rows or columns are inserted or
  deleted in it (Save refuses and says why). Closing it means teaching the
  formatting-preserving save to follow moved rows and columns, and to update the cell addresses
  held by charts, named ranges and print ranges.
- Sorting by more than one column, sort options, and filtering. Stage 6 for filtering.
- 880 formulas in OpenOffice's test files use features not built yet. Stage 4.
- About 192 MB of memory per 100,000 demo lines. Stage 5.

Times for completed stages are explained in [CHANGELOG.md](CHANGELOG.md). No estimates are given
for stages not yet started.
