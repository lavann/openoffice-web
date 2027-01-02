# Verification against Apache OpenOffice

[Hart Office](../README.md) · [Case study](wayfinder.md) · [Calc compatibility](calc-compatibility.md) · [Writer checks](../writer/README.md#reference-checks)

## What was compared

An ODS file can contain a cached result as well as a formula. The first check
compares the browser engine’s calculation with the stored result. The second
asks Apache OpenOffice to recalculate. The third saves a workbook from Hart
Office and opens it in OpenOffice to check what another reader sees.

| Calc build | Stored results compared | Matched the cache | Different from cache | Excluded |
| --- | ---: | ---: | ---: | ---: |
| [23 December 2026](https://github.com/lavann/openoffice-web/commit/aa38e7fbcacecf072a1028ce5772325f9b2088a7) | 198,510 | 198,510 | 0 | 880 |
| [28 December 2026 snapshot](https://github.com/lavann/openoffice-web/commit/9021874f0922bf19b77749f463bd843f779b7241) | 199,071 | 199,067 | 4 | 319 |
| [29 December 2026 authoring build](https://github.com/lavann/openoffice-web/commit/c7b01f6b6e19309d1db429ae985e84df6fad602a) | 199,079 | 199,075 | 4 | 319 |

All three runs opened 44 workbooks. One large workbook accounts for most
comparisons. The four cache differences were `DGET` results. Fresh OpenOffice
calculations agreed with Hart Office. The later exclusions comprise 41 add-in
or macro formulas, 140 volatile formulas and 138 dependent formulas.
The table records each run’s reported counts independently.

## Formula comparison

These checks used the [2 January 2027 Calc build](https://github.com/lavann/openoffice-web/commit/c6f84d217505739d88f45859e923200f4cd46547).
Enter 7 in A1, `=A1*2` in B1 and `=A1+7` in C1. Save an ODS copy.
Change B1 to `=A1+A1` and C1 to the number 14. Select A1:C1 and
use **File → Versions → Compare with file** to choose the saved copy.
Both cells still return 14. **Include formulas** identifies both changes.

The tested five-cell example added an unchanged formula and a pair of
315-character expressions that differed after character 300. OpenOffice
4.1.17 preserved the distinct expressions and results. The Calc browser
report found all three differences, including the long expression.

In a separate browser test, two 100-by-100 ranges held the same numbers
using different formulas. Calc reported zero value differences and
10,000 formula differences, displayed the first 200 and declined a
10,100-cell range. A protected sheet was refused. An unknown function
appeared as formula text alongside `#NAME?`. An incomplete expression
prevented formula comparison while values-only comparison remained available.

## Two-author review

Enter 4 in A1, 3 in B1 and `=A1*B1` in C1. Start **Record entries**
with one author. Replace A1 with 6 and B1 with 5, then stop recording.
Start again under another name and change A1 to 7. Add a comment to
that change and save the workbook.

Open the file read-only, inspect the comment and choose **Edit a copy**.
Reject the second author's edit, then filter for the first author and
accept both matching cells. In the independent OpenOffice check, the
first file returned 35 and the reviewed copy returned 30. Both authors,
all three changes and the comment survived. The reviewed file retained
two acceptance flags and one rejection.

## Calc authoring

On 29 December 2026 the engine passed one unit test and 160 integration tests.
Offline Chromium and a local instance of the hosted container exercised editing,
undo, redo, cancellation, saving and reopening. The toolbar checks reached all
eight groups at 320 pixels. The public app served the same HTML, scripts, styles
and WebAssembly as the tested image.

Apache OpenOffice 4.1.17 on Ubuntu in Sweden Central then opened the saved files.

| Workflow | Native result |
| --- | --- |
| [Format Cells](../calc/README.md#format-cells) | The formula `=A2*2` still returned 0.25. Both percentage cells retained one decimal place. Currency, borders, text effects, fill, wrapping and rotation survived. |
| [Conditional formatting](../calc/README.md#conditional-formatting) | The native reader found three ordered rules with the expected colours and base cell, two after editing, and zero after clearing. |
| [Charts](../calc/README.md#charts) | OpenOffice recognised all nine chart types. It read the reordered series, title, axis titles, legend, grid and values. Both line series carried one linear trendline and fixed errors of ±1.5. |
| [Sales example](../calc/README.md#try-a-workbook) | OpenOffice read £8,100 target, £8,700 sales, £600 variance, two conditional rules and the four linked pairs of chart values. |

The first native run caught two problems. Numeric styles needed matching
ODS value types. Trendlines and error amounts needed settings on the series
style. Both checks passed after corrections.

The [Calc milestone](../ROADMAP.md#calc-milestone-verification) records an earlier
build, including the performance workload. [Writer](../writer/README.md#reference-checks)
has separate ODT and page layout checks. These comparisons cover the listed
examples. Other browsers, layouts and document features can differ.

## Evidence map

| Source | What it supplied |
| --- | --- |
| Wayfinder specification | The primary product reference for calculation stages, reference updates, persistence, protection and failure boundaries. |
| Wayfinder documentation | Cell types, addressing, formula entry and feature workflows. The chapter links lead to detailed analyses and evidence references. |
| OpenDocument standard and official Calc documentation | File-format elements, function definitions and user-facing workflows. |
| OpenOffice source tree | Validation only: its test spreadsheets as an oracle, and a few short passages read to settle specific behaviours (listed below). |

The [Rust tests](../calc/engine/tests/wayfinder.rs) below use one ID from each
group of Wayfinder evidence references. The suite also contains implementation
and interoperability regressions.

| Test | Wayfinder source |
| --- | --- |
| `e4928_formula_entry_rule` | Documentation ch. 2 and 5 (E4849, E4928) |
| `e4849_representations_stay_distinct` | Documentation ch. 2 (E4849, E4928) |
| `e4743_sheet_column_row_addressing` | Documentation ch. 6 (E4743, E4731, E4747) |
| `e3221_formula_cells_carry_errors` | Documentation ch. 5 and 6 (E4928, E3221) |
| `e3982_error_strings`, `e3982_date_origins` | Documentation ch. 11 (E3982 group) |
| `e4046_bad_numbers_are_not_read_as_zero` | Documentation ch. 11 (E4046) |
| `spec_dirty_state_recalculates_dependents_only`, `spec_circular_references_end_with_an_error` | Specification, "Calculation, charts, and presentation" (E4015, E4658, E4846) |
| `spec_package_layout_and_duplicate_names_are_checked` | Specification, "State, persistence, and lifecycle" |
| `e4788_protected_sheet_refuses_changes` | Documentation ch. 5 (E4788) and ch. 13 proposed test |
| `e4075_encrypted_documents_are_refused` | Documentation ch. 6 (E4075) |
| `e4731_stored_results_are_recalculated_and_compared` | Documentation ch. 13 and 16 (E4731, E4047) |
| `e2981_save_reads_back_identically` | Documentation ch. 12 (E2981, E4389) |
| `e2981_saving_an_opened_file_keeps_its_formatting`, `e2981_edited_cells_keep_their_number_format` | Documentation ch. 12 (E2981, E4389); the second records two defects found by opening saved files in OpenOffice |
| `edits_can_be_undone_and_redone` | Documentation ch. 4 and 11 |
| `spec_reference_updates_on_copy_move_and_sort`, `spec_reference_updates_on_insert_and_delete` | Specification, "Calculation, charts, and presentation": reference updates are a distinct stage (E4015, E4658, E4846). The specification names the stage; what each update must produce was established against OpenOffice |
| `e2981_saving_follows_inserted_and_deleted_rows_and_columns` | Documentation ch. 12 (E2981, E4389); the look of an inserted row or column was read off OpenOffice |

| Additional test | Behaviour |
| --- | --- |
| `format_cells_is_atomic_and_survives_ods_patch` | Apply a format without changing a formula, then undo, redo and patch an ODS. |
| `percentages_and_money_use_typed_ods_values` | Save percentages and currency with the expected value types. |
| `conditional_targets_are_shared_and_undoable` | Keep shared conditional targets in the ODS style document. |
| `wizard_preview_and_insert_share_orientation_order_and_elements` | Use one definition for the preview and the saved chart. |

## 28 December worker and export checks

[Download the measured Calc HTML](https://raw.githubusercontent.com/lavann/openoffice-web/9021874f0922bf19b77749f463bd843f779b7241/calc/dist/calc.html)
for this snapshot. It is a single file of 1,267,080 bytes. The 28 December
[build log](build-log.md#calc-on-28-december) records the intermediate checks.

- In the Node worker harness, the sheet contained 1,048,575 orders and a heading.
  Changing the first quantity recalculated 1,048,582 formulas in 2.30 seconds.
- In OpenOffice, the refreshed pivot changed North/Q1 from 15 to 105.
  The exported chart kept both series, categories and revised values.
- This run checked the engine, worker and grid drawing commands.
  [Later Chromium runs](calc-compatibility.md#browser-performance) measured
  frame intervals and memory on Ubuntu.

## 23 December performance

These figures describe the original Edge and Node 24 measurements. The
stage 2 bundle was 852 KiB. Later builds added features and grew in size.

| Action | Result |
| --- | --- |
| Build 100,000 order lines (300,006 formulas) | 0.5 s |
| Edit the first quantity: 100,007 formulas recalculate | 60 to 80 ms |
| Recalculate all 300,006 formulas | 66 ms |
| Recalculate all 900,006 formulas (300,000 lines) | 212 ms |
| Open OpenOffice's own 20-sheet test workbook (593,605 cells, 198,532 formulas) | 0.6 s |
| Save 100,000 lines to `.ods` (4.8 MB) / reopen it | 1.4 s / 0.7 s |
| Memory for 100,000 lines / 300,000 lines | 192 MB / 465 MB |

![OpenOffice’s 20-sheet test workbook in the original Calc build](openoffice-test-workbook.png)

## Original formula checks

The 44 spreadsheets in the OpenOffice source tree were opened with the new engine and every
formula recalculated and compared with the result OpenOffice had stored:

- All 44 files open.
- 198,510 formula results compared; 0 differ.
- 880 formulas not compared: they use, or depend on, something not built yet (inline arrays,
  `INDIRECT`, `TEXT`, `ROMAN`, `DGET`, complex-number and add-in functions, references across
  files or across several sheets) or a value that changes every time (`RAND`, `TODAY`).
- One workbook (`complex_19s.ods`) supplies 197,727 of the compared formulas, so this is strong
  evidence for the operators and functions it exercises, not for all of Calc.

The first run had 232 differences. Validation changed these behaviours:

- Text comparison is case-sensitive by default and uses dictionary order for punctuation.
- A number joined to text uses 15 significant digits; `TRUE` joined to text gives `1`.
- Text converts to a number only when it is a whole number, an ISO date or a time.
- An impossible power such as `(-2)^0.5` is `#VALUE!`; overflow is `#NUM!`.
- The range operator works between ranges and names (`A1:A2:A5`, `Name1:Name2`).
- An undefined name fails the whole formula; `COUNTA` counts a directly given error.
- Input starting with `+` or `-` becomes a formula only if it compiles without any error.
- Dates with years before 1000 load.

Source passages read for validation: `sc/source/core/data/global.cxx` (error strings),
`sc/inc/address.hxx` (sheet size), `sc/source/ui/view/viewfunc.cxx` (`+`/`-` entry rule),
`sc/source/core/tool/interpr4.cxx` (text to number, number to text), `sc/inc/docoptio.hxx` and
`sc/source/core/tool/docoptio.cxx` (case-sensitivity default).

## Original save and reopen checks

Apache OpenOffice 4.1.17 (official Linux binaries, checksum verified, unpacked without installing)
ran headless in WSL. `calc/validate/roundtrip.sh` saves a file with the new engine,
opens the original and the saved copy in OpenOffice, and compares what OpenOffice reports for the
first 60 rows and 26 columns of every sheet: content, number format, font weight, slant, size and
colour, background, alignment, column widths, row heights, and the number of charts, drawings and
comments. It then has OpenOffice recalculate and compares again.

- Saved without edits, all 44 files: 0 formatting differences, 0 content changes, 0 stored results
  that OpenOffice calculates differently (8,529 cells compared; four sheets that use `RAND` or
  `NOW` are skipped because they change on every load).
- Saved after edits, 7 test files and one altered copy, 37 edits (numbers, text, cleared cells,
  new formulas, new rows, currency, dates and truth values, cells with charts beside them, the
  198,532-formula workbook): only the edited cells and the formulas that depend on them changed,
  and OpenOffice agrees with every stored result. One row became taller where text was typed
  into it; the row is set to fit its content, and OpenOffice does the same.
- The same 37 edits were then made by OpenOffice itself through its programming interface and
  compared with the engine's file: 0 differences.
- Not a like-for-like test, so not counted: a date or percentage typed into an unformatted cell.
  The engine formats it as a date or percentage, as OpenOffice does when you type; OpenOffice's
  programming interface leaves the bare number.
- A workbook written from scratch (text, numbers, a date, a percentage, formulas, an error) opens
  in OpenOffice showing and recalculating the same values.
- The WebAssembly engine's saved file is byte-for-byte the file the checked native tool wrote.

This check found two defects, both fixed and now tests:

- A number typed into a currency or date cell lost that format in OpenOffice, which drops a
  number format when the stored value type does not match it.
- A number typed below a sheet's last row took on its column's default style. OpenOffice applies
  a column's default style only to cells the file contains.

### Everyday editing

![A sum formula and editing controls in the original Calc interface](everyday-editing.png)

Each operation was done by the engine and, separately, by OpenOffice itself on the same file,
and the two results compared: formulas, displayed values and formats.

- Copy, fill, move and sort: 9 cases, 18 operations, on a purpose-made workbook and two of
  OpenOffice's formatted test files. 0 differences.
- Insert and delete rows and columns: 5 cases, 9 operations. 0 differences in formulas and
  values.
- The same on formatted files, saved back with their formatting: 17 cases, 46 operations, on
  eight of OpenOffice's test files with merged cells, charts, print ranges, named ranges, a
  database range and conditional formats. Compared with OpenOffice doing the same: formulas,
  values, cell formats, merged cells, column widths, row heights, the number of charts and
  drawings, chart data ranges, print ranges, named ranges and database ranges. 0 differences.
- Undoing a mix of these (rows inserted, a column deleted, typing, a sort) returns a formatted
  file to one OpenOffice cannot tell from the original.
- Inserting a row in the 198,532-formula workbook updates and recalculates every formula in
  about 50 ms.

One known difference: when a reference is broken (its column deleted, or copied off the edge of
the sheet) the formula text matches OpenOffice (`=#REF!1*2`), but the engine shows `#REF!` where
OpenOffice shows `#VALUE!` or `Err:522`. OpenOffice itself shows `#NAME?` for the same formula
once the file is saved and reopened.

This check found more defects, all fixed and now tests:

- A sorted, copied or moved cell kept the format of the cell it landed on. In OpenOffice the
  format travels with the cell.
- A chart anchored in a deleted row was lost. OpenOffice keeps it.
- An inserted column took the width of the column to its left. In OpenOffice it takes the
  width of the column it pushes along, and the cell format of the column to its left.
- A chart whose data column was deleted lost all its data ranges. In OpenOffice the range
  shrinks onto the place the cells were.

## Reproducing the checks

Follow the [current Calc build instructions](../calc/README.md#build).
The 28 December build used Rust 1.101.0, the `wasm32-unknown-unknown` target
and Node.js 24 with the engine lockfile.

The original validation harness ran inside WSL with Rust 1.100 and a separate
OpenOffice 4.1.17 installation. Its scripts expect a prepared environment.
Review their local paths and supply your own OpenOffice checkout and fixtures.

- [Build script](../calc/build.sh) runs engine tests and builds WebAssembly.
- [Regression script](../calc/validate/regress.sh) combines native comparisons.
- [Round-trip script](../calc/validate/roundtrip.sh) compares an ODS before and
  after edits using [aoo_dump.py](../calc/validate/aoo_dump.py) and
  [compare.py](../calc/validate/compare.py).
- [Original environment notes](https://github.com/lavann/openoffice-web/blob/c7b01f6b6e19309d1db429ae985e84df6fad602a/README.md#original-build-environment-and-verification-scripts-23-december-2026)
  describe the historical machine setup.
