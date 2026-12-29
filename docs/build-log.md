# Build log for 23 and 28 December 2026

[Changelog](../CHANGELOG.md) · [Case study](wayfinder.md) · [Current Calc roadmap](../ROADMAP.md)

This is a historical record. Test counts, file sizes and outstanding work below
describe each build at the time. Later changes are listed in the changelog.

[Session timings](#how-the-times-were-measured) · [Wayfinder run](#wayfinder-run) · [28 December](#calc-on-28-december) · [Stopped port](#stopped-port)

The original session took place on 23 December 2026, in one working session between one operator (Lavan)
and one AI agent (Hart). Times are local.

## How the times were measured

Each time is wall-clock: from the end of the agent's previous reply to the end of the reply that
finished the section. They come from the chat session's own turn records and agree with the
creation times of the files. Each figure therefore includes the moment the operator spent typing
the prompt and all time spent waiting on compilers and on OpenOffice. Nothing was timed with a
stopwatch, and no figure has been adjusted.

| # | Section | From | To | Time | Operator prompts | Result |
| --- | --- | --- | --- | --- | --- | --- |
| 1 | Review of the Wayfinder output | 13:23 | 13:31 | 8 min | 1 | Assessment written |
| 2 | Compiling the original source | 13:31 | 14:15 | 44 min | 6 | Stopped: wrong approach |
| 3 | Change of approach | 14:15 | 14:22 | 7 min | 5 | Rule agreed |
| 4 | Calc, first working version | 14:22 | 15:14 | 51 min | 1 | Working application |
| 5 | Review and roadmap | 15:14 | 15:21 | 8 min | 6 | Six-stage roadmap |
| 6 | Roadmap stage 1: safe to show | 15:21 | 17:10 | 1 h 49 min | 1 | Done, verified in OpenOffice |
| 7 | Publication | 17:33 | 17:38 | about 5 min | 2 | This repository |
| 8 | After publication | 17:38 | 18:35 | not timed by section | 22 | README, prompts, public link |
| 9 | Roadmap stage 2: everyday editing | 18:35 | 19:15 | about 40 min | 1 | Built and checked, one gap |
| 10 | Licence, status report | 19:16 | 19:35 | not timed | 2 | Apache-2.0 |
| 11 | Stage 2 gap: saving after rows and columns move | 19:35 | 20:20 | about 45 min | 1 | Done, verified in OpenOffice |

From the first prompt to the end of stage 1: 3 hours 46 minutes. The four sections that built
the application (4, 6, 9 and 11) took about 4 hours 5 minutes and one prompt each.

At the end of the 23 December session, stages 3 to 6 were still open. See [ROADMAP.md](../ROADMAP.md)
for the current status.

## Wayfinder run

Wayfinder examined Apache OpenOffice (8,698,234 source lines in 33,086 paths) between
26 November and 2 December 2026 and produced the two documents in [wayfinder/](../wayfinder/).

| Stage | Start (UTC) | Finish (UTC) | Elapsed |
| --- | --- | --- | --- |
| Analysis, including planning | 26 Nov 10:40 | 27 Nov 01:38 | 14 h 58 min |
| Documentation | 27 Nov 15:11 | 27 Nov 22:49 | 7 h 38 min |
| Application specification | 30 Nov 15:44 | 2 Dec 06:51 | 39 h 07 min |
| Total | | | 61 h 43 min |

These figures are from Harten's own records of that run. They are elapsed times and include
set-up, recovery and waiting inside each stage. Time between the stages is not counted.
Wayfinder runs asynchronously, so this is machine time, not engineers' time.

## 1. Review of the Wayfinder output (8 min)

- Read both Wayfinder documents for `apache/openoffice` and compared them with the source on GitHub.
- Wrote [ASSESSMENT-2026-12-23.md](../ASSESSMENT-2026-12-23.md): how the documentation stands
  against the source, and whether a browser version that keeps files on the local machine is
  feasible.

## 2. Compiling the original source (44 min, stopped)

The agent misread the request as a port of the existing code and began a native Linux build as a
reference for a WebAssembly build. The operator stopped it. Kept as a record:

- WSL Ubuntu 24.04 build host, shallow clone of `trunk` at `19f6143912e9`.
- `scripts/01` to `04` and one two-line patch to `configure`.
- Three build attempts failed (`--without-java` is broken on `trunk`; upstream's package list
  lacks `ant-optional`). See [the stopped port](#stopped-port).

## 3. Change of approach (7 min)

Operator's direction, which has governed everything since:

- Build from Wayfinder's documentation and specification, not from the source code.
- The source code is used only to validate the result.
- The agent and operator choose the target: WebAssembly in the browser. Calc first.

The [case study](wayfinder.md#the-prompts) reproduces the five prompts.

## 4. Calc, first working version (51 min)

Prompt, verbatim: "the rule is use those two files and only source code as validation not source
code for everything"

Added:

- A new spreadsheet engine in Rust (one small dependency), compiled to
  WebAssembly with no imports: cell model, formula parser, 115 functions, dependency tracking,
  recalculation of only what an edit affects, circular references ending in `Err:522`.
- Reading and writing `.ods` with its own ZIP and XML readers.
- A canvas grid in the browser: keyboard navigation, editing, range selection, copy and paste,
  sheet tabs, protected sheets.
- One self-contained page, `calc/dist/calc.html`, whose security policy blocks all network access.
- 16 tests, each named after the Wayfinder evidence it comes from.

Validated against the original:

- All 44 spreadsheets in the OpenOffice source tree open.
- 198,510 formula results recalculated and compared with the results OpenOffice had stored:
  0 differ. The first run had 232 differences; eight behaviours were corrected.
- 880 formulas not compared (features not built, or values that change every time).

Measured: 100,000 order lines with 300,006 formulas built in 0.5 s; an edit that recalculates
100,007 formulas takes 60 to 80 ms.

## 5. Review and roadmap (8 min)

- The operator opened the application and confirmed formulas work.
- Discussed what the two Wayfinder documents supplied and what they did not.
- The agent proposed a six-stage roadmap; the operator chose "a push towards full Calc".

## 6. Roadmap stage 1: safe to show (1 h 49 min)

Prompt, verbatim: "a push towards full cal, this shows what wayfinder can do and the output fed
into an agent with minimal prompts from the operator, we have a a quickly built application that
runs locally on a machine even if it is served on a website"

Added:

- Undo and redo, 200 steps (Ctrl+Z, Ctrl+Y).
- Saving a file that was opened now rewrites only the edited cells and the formula results that
  changed. Fonts, colours, column widths, number formats, charts, drawings and comments are
  carried over untouched.
- A check that uses Apache OpenOffice 4.1.17 itself as the judge (`calc/validate`).

Verified in OpenOffice:

- All 44 files saved unedited: 0 formatting differences, 0 content changes, 0 results
  OpenOffice calculates differently (8,529 cells compared).
- 37 edits across 8 files: only the edited cells and their dependants changed.
- The same 37 edits made by OpenOffice itself: 0 differences from the engine's file.
- A workbook written from scratch opens with the same values.

Fixed (both found by the OpenOffice check):

- A number typed into a currency or date cell lost that format when opened in OpenOffice.
- A number typed below a sheet's last row took on its column's style.

Also fixed: the check itself was slow (every call to OpenOffice waited about 40 ms), which cost
part of this section's time before it was found.

Tests: 19. Page size: 666 KB. Engine source: about 5,400 lines of Rust.

## 7. Publication (about 5 min)

- Repository created with the two Wayfinder documents in [wayfinder/](../wayfinder/), this change
  log and the roadmap.

## 8. After publication (17:38 to 18:35, not timed by section)

- README split into a part for decision makers and a technical part.
- Wayfinder's own recorded times added, and the statement that it runs asynchronously.
- The operator's prompts added verbatim, and the four things that made the result possible.
- The application served from a public link through GitHub Pages.
- Rights stated: no licence granted yet.

## 9. Roadmap stage 2: everyday editing (about 40 min)

Prompt, verbatim: "ok cool. move to next piece4"

Added:

- Copy and paste inside the workbook carries formulas, with relative references adjusted and
  absolute ones left. A destination that is a multiple of the source is filled by repeating it.
- Fill down and fill right (Ctrl+D, Ctrl+R).
- Cut and paste moves cells; references to them, anywhere in the workbook, follow.
- Sort rows by a column, ascending or descending; a heading row is left in place.
- Insert and delete rows and columns. Ranges grow and shrink, references move, and a reference
  to something deleted becomes `#REF!` in the same form OpenOffice writes it (`$A$#REF!`).
- All of the above can be undone and redone.
- Column widths can be dragged.
- `calc/validate/regress.sh`: every OpenOffice-judged check in one run.

Verified against OpenOffice doing the same operation:

- Copy, fill, move, sort: 18 operations in 9 cases, 0 differences.
- Insert and delete rows and columns: 9 operations in 5 cases, 0 differences.
- Everything from stage 1 re-run: 43 files unedited, 28 typed edits, the 198,532-formula
  workbook; no change.

Fixed (found by the OpenOffice check): a sorted, copied or moved cell kept the format of the
cell it landed on, where OpenOffice moves the format with the cell.

Not done in this stage:

- A file that was opened cannot be saved after its rows or columns have been inserted or
  deleted. Save refuses with an explanation; undoing makes the file savable again.
- The error shown for a broken reference differs from OpenOffice's in some cases (the formula
  text matches).

Tests: 21. Page size: 767 KB.

## 10. Licence

- The software is now under the Apache License 2.0, the same licence as Apache OpenOffice, at
  the operator's direction. The two Wayfinder documents remain all rights reserved.

## 11. Stage 2 gap: saving after rows and columns move (about 45 min)

Prompt, verbatim: "address the gaqp"

Added:

- A file that was opened can now be saved after rows or columns have been inserted or deleted
  in it, with its formatting kept. Rows, cells and column declarations of the original are
  written in their new places; inserted rows and columns are formatted as OpenOffice formats
  them; merged areas grow and shrink.
- Addresses kept outside formulas follow the cells: chart data ranges (including inside the
  embedded chart documents), print ranges, named ranges, database ranges, anchors of drawings.
- Stored formula results that did not change are left exactly as the file had them.

Verified against OpenOffice doing the same operations: 17 cases, 46 operations, on eight
formatted test files. 0 differences in formulas, values, formats, merged cells, column widths,
row heights, chart data ranges, print ranges, named ranges and database ranges. Everything
from earlier stages re-run with no change.

Fixed (each found by the OpenOffice check):

- A chart anchored in a deleted row was lost.
- An inserted column took its width from the wrong neighbour.
- A chart whose data column was deleted lost all its data ranges.

Not done:

- Save is refused, with an explanation, when rows or columns have moved in a file containing
  formulas this build cannot read (one of the 44 test files).
- Conditional-format and validation conditions that mention cells are not updated.

Tests: 22. Page size: 852 KB.

## Calc on 28 December

- The grid reads ODS number styles, fonts, colours, column widths, merges and frozen
  panes. The check against OpenOffice 4.1.17 covered 309 displayed strings and 36
  column widths across six files, including the original and edited test workbook.
  Side-by-side screenshots remain outstanding.
- Added A1 indirect addresses, offset ranges, financial, database and complex-number
  functions, common TEXT masks, Roman numerals and constant tables in lookups.
- All 44 Apache workbooks opened. Of 198,965 formula results checked, 198,961 matched
  the saved values. The four differences in DGET on formulas.ods matched a fresh
  calculation in OpenOffice 4.1.17. The other 425 formulas comprised 67 directly
  unsupported, 140 volatile and 218 dependent formulas.
- Single-dependent cells now keep the formula ID inline. In a local WebAssembly run
  building 100,000 then 300,000 orders, allocated linear memory after the second edit
  fell from 480.375 to 454.875 MiB. This measures the engine in Node, excluding browser
  rendering.
- Analyse filters a table, groups values, draws magnitude bars and exports CSV.
  This temporary view uses the first row as headings.
- Moved the engine to a dedicated worker with a local fallback. A Node worker harness
  ran the bundled application with 300,000 orders and then a full-height sheet
  (1,048,575 orders and a heading). Edits recalculated 300,007 formulas in 290 ms and
  1,048,582 formulas in 1.95 s. Main-thread timer events continued during both builds
  and edits. Browser frame timing remains unmeasured.
- Added direct and named multi-sheet aggregates, constant arrays, array/range SUMPRODUCT,
  editable cell comments, and literal list and numeric Stop rules for manual entries.
  The expanded 44-file comparison covered 199,056 stored results. The same four DGET
  differences agreed with OpenOffice after recalculation. The 334 exclusions comprise
  44 directly unsupported, 140 volatile and 150 dependent formulas.
- Added R1C1 addresses in INDIRECT, two-key sorting with optional heading and case
  handling, and undoable column widths that persist on save. OpenOffice read the
  resized column as 5,874 hundredths of a millimetre (222.01 CSS pixels for 222 requested).
- Analyse now pivots on two fields and exports a separate static spreadsheet. The
  region-by-quarter example opened and recalculated in OpenOffice with the four
  expected totals. The 36 engine tests and both calculation paths passed.
- Added a separate refreshable pivot export with the three filtered source fields.
  OpenOffice recognised AnalysisPivot and refreshed all four totals. After changing
  one input from 10 to 100, North/Q1 changed from 15 to 105. The other totals stayed
  at 12, 7 and 6.
- Exported a grouped result with a native column chart. OpenOffice 4.1.17 identified
  one chart with Q1 and Q2 as series and North and South as categories, referencing
  A1:C3. Its data matched all four exported numeric values.
- Linked-chart preview follows data edits. The bundled worker opened the exported
  chart, changed North/Q1 from 15 to 105 and saved. OpenOffice read the chart back
  with 105, 12, 7 and 6, the same series and categories and the original range.
- Reopened the native pivot, edited its Source sheet and refreshed it in the offline
  app. OpenOffice read 105 for North/Q1 in the new report and changed it back to 15
  after another source edit and refresh.
- Added whole-number, decimal and list validation for selected cells, undo/redo,
  and checks before plain-text paste. OpenOffice initially read a numeric rule as
  unrestricted. Using a comma between its bounds fixed the export. OpenOffice then
  read WHOLE with limits 1 and 10, and LIST with Yes and No. All 38 engine tests passed.
- Added reference unions and intersections, SUBTOTAL and cross-sheet cut with undo.
  All 41 engine tests passed. The 44-file comparison reached 199,071 checked results.
  The same four DGET cells matched fresh OpenOffice calculations. The remaining 319
  exclusions were 41 macro or add-in formulas, 140 volatile and 138 dependent formulas.
- OpenOffice returned 9 for a subtotal that skips a filtered row and 4.5 for an average
  that skips nested subtotals. It returned Err:502 for code 109. The engine now follows
  OpenOffice's 1–11 range. Reopening the cut example preserved the moved value 3, its
  formula result 10 and the dependent result 20 on the source sheet.
- The last worker run built 300,000 orders in 3.27 seconds and a sheet with 1,048,575
  orders in 19.36 seconds. The measured recalculations took 310 ms and 2.30 seconds.
  These timings include different workloads and are specific to the local Node run.

### Roadmap continuation, 12:08 UTC session

- Added database variance and standard-deviation functions, IRR and MIRR, and loan
  interest and principal components. The saved IRR and MIRR examples match OpenOffice's
  percentage display. Loan component results match numerically.
- Added composable transposition, multiplication, inverse and determinant, plus
  matrix-aware lookup, dimensions and arithmetic. Ctrl+Shift+Enter can fill a blank
  block with up to 256 live INDEX formulas as one undoable edit.
- Added address navigation, imported and adjustable row heights, Hide and Show rows,
  and worksheet filtering from Analyse. The filter recalculates subtotals and saves
  the resulting row visibility. The criterion stays in the active session.
- Added text-length, date-range and time-range validation. OpenOffice recognised
  the saved Stop constraints and the test values.
- Added native column, horizontal bar and line chart export and a live line preview.
  OpenOffice identified the three chart types and read the expected series values.
- The largest Apache fixture sends 23.2 MB of worksheet layout XML to the browser
  thread instead of 85.2 MB. The worker strips cell text and values from this layout
  payload and still supplies calculated cell values to the grid.
- The continuation harness opened and drew the 593,605-cell Apache workbook in
  8.9 seconds while a timer on the harness main thread fired 147 times. That test
  includes JavaScript XML work on the main thread. It measures neither browser
  frame timing nor responsiveness during native browser layout.

## Stopped port

The following notes record the discontinued native build on 23 December 2026.
They supersede the initial port proposal in sections 5–7 of the
[assessment](../ASSESSMENT-2026-12-23.md). For the current browser builds, use
the [Calc](../calc/README.md#build) and [Writer](../writer/README.md#build) guides.

The first attempt aimed to build a headless Linux version of OpenOffice `trunk`
as a reference for a WebAssembly build.

| Stage | Goal | State |
| --- | --- | --- |
| 1 | Native build; headless `.odt` to PDF on Linux | Stopped after three failed attempts (last: `bean`, `sot`) |
| 2 | Lowest runtime layers (UNO runtime) compiled to WebAssembly and loaded in a browser | Not started |
| 3 | Headless Writer core in a browser tab, offline: open `.odt`, export PDF | Not started |

### Findings at the time

- Source: `apache/openoffice` `trunk` at `19f6143912e9a1abfb022a8a274c3440ff0d3c68`, shallow clone.
- Build host: WSL Ubuntu 24.04 on this desktop (8 cores, 32 GB), source at `/home/aoo/aoo`.
- `--without-java` is broken on `trunk` in at least three places:
  - configure runs the Ant version check even when Java is off. Fixed by
    `patches/0001-configure-skip-ant-version-check-without-java.patch` (2 lines).
  - `ridljar` still calls Ant, and `jvmfwk` still needs `jni.h`. Not fixed; the first build
    attempt failed here after nine minutes (`/home/aoo/logs/04-build-without-java-failed.log`).
  - The native baseline therefore builds with Java on. The browser target must still be Java-free,
    so these two modules are stage 2 work.
- Upstream's Ubuntu 24.04 package list is missing `ant-optional`: `jurt` runs JUnit through Ant
  during the build and failed without it (second attempt, eight minutes in, 73 modules delivered;
  `/home/aoo/logs/04-build-attempt2-jurt-failed.log`). Added to `scripts/01-setup-root.sh`.
- `configure.ac` has no cross-compile support, so stage 2 has to add a new target platform.

### Historical build scripts

The original attempt used these scripts in order inside WSL. Logs were written
to `/home/aoo/logs`. The current editors use different build commands.

- `scripts/01-setup-root.sh` - packages (upstream's own Ubuntu 24.04 list) and the build user.
- `scripts/02-source.sh` - shallow clone of `trunk`.
- `scripts/03-configure.sh` - applies `patches/`, then configure and bootstrap.
- `scripts/04-build.sh` - full build.
