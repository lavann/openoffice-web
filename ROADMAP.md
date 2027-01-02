# Calc roadmap

[Open Calc](https://office.harten.io/apps/calc/) · [User guide](calc/README.md) · [Suite roadmap](OPENOFFICE-PARITY-ROADMAP.md) · [Changelog](CHANGELOG.md)

The first Calc milestone covers seven stages. Each stage describes a tested
workflow. Full Apache OpenOffice compatibility is still in progress.
The [Wayfinder specification](README.md#inputs) is the primary product
reference. The documentation supplies the workflows and supporting evidence.

## Offline feature inventory

[Compare the 650 recorded commands](docs/calc-inventory.md), including
keyboard-only actions, with current browser routes. File filters,
settings and unconfirmed registry entries have separate checks. Prioritise
safe editing and lossless saves, then calculation, analysis, display,
printing, interchange, review and accessibility. Confirm behaviour with
native comparisons and fresh offline workbooks.

Four sets of comparisons from 31 December link changes to native checks
and identify the limits of hosted browser verification.

- [Editing and keyboard workflows](docs/calc-offline-checks.md) cover
  19 releases, including a fixed-width import with leading zeroes.
- [Structural edits and array results](docs/calc-structure-and-arrays.md)
  cover the next 20 releases. Try the relative-address and probability
  examples, edit a value and check the reopened workbook.
- [Workbook options, edits and tracing](docs/calc-workbook-checks.md)
  cover 21 further application releases. Try moving a named range,
  calculating manually and tracing a formula error.
- [Worksheet groups, print ranges and Navigator](docs/calc-sheets-and-print.md)
  cover 19 more changes. Download the two examples, compare formulas with
  values across worksheets and see which cells reach the printed page.

## Workflow coverage

[80 of 80 selected workflows](docs/calc-workflows.md) have demonstrated
examples as of 30 December 2026. The [screen-reader check](docs/calc-workflows.md#screen-reader-verification)
confirmed the corrected column announcements in Orca 46.1. All 398 function names in the OpenOffice reference installation
resolve, including aliases and an offline-only DDE cache reader.
The [function map](docs/calc-function-examples.md) links a tested example to
every catalogue name. With the [4.1.17 setting](calc/README.md#workbook-calculation),
all 826 deterministic rows agreed with fresh native recalculation. Two are
native first-coupon errors. With Hart Office calculation, six results differ.
The [full results](docs/calc-workflows.md#reproduce-the-openoffice-4117-comparison)
explain the two modes. The checklist measures equally weighted examples.
It cannot establish full desktop parity.

## Beyond the 80 examples

[Further checks](docs/calc-workflows.md#further-checks-after-the-80-examples)
cover formula tracing, zoom, display options, label-based consolidation,
scenario authoring, formula view and calculation previews.

The [structural editing, pivot and validation checks](docs/calc-workflows.md#structural-editing-pivot-layouts-and-validation)
cover individual cell shifts, moving scenario inputs, nested pivot layouts,
saved grand totals, page filters, and worksheet copies into validated cells.
The [next comparisons](docs/calc-workflows.md#dependent-objects-measures-and-filtered-selections)
cover moving names, chart sources and pictures, combining measures on
nested axes, pasting through filters and spoken input guidance. These
extend the original 80 examples. Desktop parity is still open.

## Stages

| Stage | What the user gets | How it is checked | State | Time taken |
| --- | --- | --- | --- | --- |
| 0 First working version | Open, edit, calculate and save `.ods` in a browser tab | 198,510 formula results compared with OpenOffice's stored results | Done | 51 min |
| 1 Safe to show | Undo and redo. Saving keeps the original's formatting | Saved files opened and compared in OpenOffice 4.1.17 | Done | 1 h 49 min |
| 2 Everyday editing | Fill, paste with reference adjustment, insert and delete rows and columns, sort, resizable columns | Each operation compared with OpenOffice doing the same operation | Done | about 40 min, then about 45 min for saving after row and column changes |
| 3 Looks like the original | Number formats, fonts, colours, column widths, merged cells and frozen panes on screen | Displayed text compared with OpenOffice's; screenshots side by side | Verified on representative files | — |
| 4 Formula coverage | `INDIRECT`, `OFFSET`, `TEXT`, array formulas, references across sheets, database and financial functions | Recheck the 880 previously excluded formulas in OpenOffice's test files | Corpus rechecked, with exclusions | — |
| 5 Scale | Reduce memory per cell and keep the interface responsive during calculation | Measured on the 300,000-line demo and a full-size sheet | Verified on target workloads | — |
| 6 Analysis | Filters, subtotals, charts, pivot tables, comments, validation | Compared with OpenOffice on its own test files | Verified for the listed workflows | — |

The [original build log](docs/build-log.md) explains the recorded times.
A dash means the stage has no separate elapsed-time figure.

## Calc milestone verification

The Calc milestone covers stages 0 through 6. The 29 December 2026 acceptance
run used offline Chromium and Apache OpenOffice 4.1.17 on the Sweden Central VM.
On the [PR #150 bundle](https://github.com/lavann/openoffice-web/pull/150),
it checked copied filters and unique output, nested subtotals, inserted charts,
comment metadata, Excel validation and pivot refresh. It also repeated the
full-height responsiveness check. The sheet reached row 1,048,576 in 18.58 s.
An edit took 2.27 s, with a 17 ms maximum frame interval. The published engine
passed 157 locked Rust tests and compared 199,079 results across 44 sample
workbooks.

The PR #150 standalone bundle has SHA-256
`e416c44df1e534398694822ae75114e709e646447e7645e9477b1a57be0a8150`.

The [29 December authoring checks](docs/verification.md#calc-authoring)
cover subsequent work on Format Cells, conditional formatting and chart creation.
The [comparison table](docs/verification.md#what-was-compared) distinguishes
stored values, recalculation differences and exclusions for each dated build.

## Known gaps today

[The latest workflow comparisons](docs/calc-workflows.md#deeper-pivots-and-validation-round-trips)
cover validation after reopening, deeper pivot hierarchies, source
filters, item limits, relative measures and report management. These
extend the original 80 examples. Complete desktop compatibility remains
a separate goal.

| Area | What remains | Tested behaviour |
| --- | --- | --- |
| Display | Broader custom number formats and desktop layout fidelity | [Formatting and conditional rules](docs/calc-compatibility.md#display-and-formatting) |
| Editing | Other embedded drawing types, structured overlaps and saving with unparsed formulas | [Structural edits](docs/calc-compatibility.md#structural-edits) |
| Calculation | More array expressions, computed addresses and iteration cases | [Formulas](docs/calc-compatibility.md#formulas-and-arrays) · [Iteration](docs/calc-compatibility.md#iteration) |
| Data | Additional pivot layouts, filter operators and grouped dates, moves that split ranges and arbitrary custom validation in OpenOffice | [Filters](docs/calc-compatibility.md#filters) · [Pivots](docs/calc-compatibility.md#pivot-tables) · [Validation](docs/calc-compatibility.md#validation-and-comments) |
| Charts | Point styles beyond fill, outline and labels, and further trendline options | [Linked charts](docs/calc-compatibility.md#charts) |
| Files | Wider Excel workbook support and encrypted documents | [Excel import](#excel-import) |
| Accessibility | More readers, listening tests and repeated speech on grid re-entry | [Orca results](docs/calc-workflows.md#screen-reader-verification) |
| Performance | Synchronous XML parsing and broader browser coverage | [Browser measurements](docs/calc-compatibility.md#browser-performance) |

## Excel import

Basic `.xlsx` import opens typed worksheets and supported formulas, then saves an
independent ODS working copy. It carries over explicitly saved column widths and row
heights, including sized empty rows. Column widths use the Normal font and browser-pixel
rounding, verified for Calibri and Arial fixtures. Unspecified dimensions use the Calc grid
defaults. Explicitly hidden sheets, rows and columns are preserved.
Direct [RGB tab colours](calc/README.md#excel-tab-colours) travel with the sheet.
Very hidden tabs in an Excel source stay hidden. ODS keeps them as
ordinary hidden sheets. See [hidden Excel sheets](calc/README.md#hidden-excel-sheets).

Both `SUM` and OpenOffice’s `SUBTOTAL(9)` include manually hidden rows in the tested
workbook. Frozen rows and columns remain pinned in the browser, and merged ranges retain
their span and anchor value.

Explicit cell font overrides, bold and italic, opaque RGB text colours and solid fills carry
over with the cell's number format. Explicit cell alignment, wrapping, Shrink to Fit and
ordinary text rotation carry over when alignment is enabled. The tested OpenOffice XLSX
import applied an explicitly disabled alignment.

Excel notes retain text, line breaks and the available author, including notes on blank
cells. OpenOffice confirmed both source authors when reopening the ODS copies. The layout,
appearance and notes are saved in the ODS working copy.

XLSX import also carries over whole-number, decimal, date, time and text-length rules, along
with fixed and worksheet-range lists. It preserves the rule's alert, blank-cell and
list-display settings. Offline Chromium checked ten cells and accepted six edits. OpenOffice
reopened the ODS and confirmed the rules and saved values. Wider Excel import coverage and
opening encrypted files remain open.

For other file formats, accessibility, printing and cross-application work,
see the [suite roadmap](OPENOFFICE-PARITY-ROADMAP.md).
