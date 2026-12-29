# OpenOffice Calc in the browser, built from Wayfinder's understanding of it

Calc opens, recalculates and saves OpenOffice spreadsheets in a browser tab. The first working
version took 51 minutes on 23 December 2026. The 28 December build adds spreadsheet formatting,
background calculation, more formulas, comments, validation, pivots and charts. The current
build continues from Wayfinder's specification and documentation.

[Open the current Hart Office Calc build](https://lavann.github.io/openoffice-web/calc/dist/calc.html).
The [roadmap](ROADMAP.md) records the browser and OpenOffice checks for later changes.

- **Part one** is for anyone deciding how to modernise an application: what was tested and what
  happened.
- **Part two** is for engineers: how it was built, how it was checked, and what is not done.

# Part one: why this matters

## Application modernisation

Understanding an existing application can be one of the most time-consuming aspects of
modernisation.

Complex applications have often evolved over decades, through successive engineering teams,
changing business requirements and multiple generations of technology. Understanding how they
work, the business rules they implement and how they interact with other systems requires
considerable investigation.

Much of that investigation falls to an organisation's most experienced engineers. These are also
some of its scarcest resources and the people best placed to work with customers, challenge
requirements, shape the architecture and lead delivery.

At Harten Technologies, we specialise in application modernisation. We built **Wayfinder**
because we wanted to give our engineers that understanding much sooner.

Wayfinder examines the existing application, reconstructs its behaviour and business rules, and
identifies the relationships between its components and other systems. Engineers can examine the
findings, trace them back to the implementation and establish what still needs to be resolved
with the customer.

We use Wayfinder in our own consultancy work and make it available to enterprise engineering
teams and delivery partners.

## The test

If the understanding arrives sooner, how quickly can a working, modern application follow?

We took Apache OpenOffice: an office suite whose code has evolved over decades and through
several owners. Wayfinder examined it and produced a documentation set and a specification.
The [current exports](#inputs) include the 104-page specification and the documentation's
linked appendix of 256 detailed analyses.

| Wayfinder stage (26 November to 2 December 2026) | Elapsed |
| --- | --- |
| Analysis, including planning: 8,698,234 source lines in 33,086 paths | 14 h 58 min |
| Documentation | 7 h 38 min |
| Application specification | 39 h 07 min |
| Total | 61 h 43 min |

These are the recorded elapsed times of the three stages this work used, including set-up,
recovery and waiting inside each stage. Time between the stages is not counted.

Wayfinder runs asynchronously. Once a stage is started it needs nobody watching it, so those
61 hours are machine time: the engineers are free to work on other things until the findings
are ready to examine.

We then gave those two documents to an AI agent with three rules:

- Build from the two documents, not from the original source code.
- Use the original only to check the result.
- Target something the original never ran on: WebAssembly, in a browser, with every file staying
  on the user's machine.

## The result on 28 December 2026

[Download the Calc HTML file used for these measurements](https://raw.githubusercontent.com/lavann/openoffice-web/calc-roadmap-20261228/calc/dist/calc.html)
and open it locally. The application is one self-contained file of about 1.3 MB.

| Check | Observed result |
| --- | --- |
| Apache OpenOffice sample workbooks | All 44 opened |
| Formula results | 199,075 matched the stored values. Four more agreed with a fresh OpenOffice calculation. |
| Formulas outside that comparison | 41 add-in or macro formulas, 140 volatile and 138 dependent |
| Full-height sheet in the Node worker harness | 1,048,575 orders plus a heading. Editing the first quantity recalculated 1,048,582 formulas in 2.30 seconds on the final run. |
| Pivot export | OpenOffice refreshed the report after a source edit. North/Q1 changed from 15 to 105. |
| Chart export | OpenOffice read both series, both categories and the revised values after a save. |

The 28 December checks exercised the bundled WebAssembly engine, the worker and the grid's
drawing commands. One large sample accounts for most formula comparisons. Later runs checked
side-by-side rendering, browser frame timing and the operating system's file dialogs on the
dedicated Sweden Central Ubuntu VM. [Current checks and remaining work](ROADMAP.md).

## Original build and measurements, 23 December 2026

| | |
| --- | --- |
| Wayfinder: analysis, documentation and specification of 8.7 million source lines | 61 hours 43 minutes |
| First working spreadsheet | 51 minutes, one prompt |
| Undo, and saving that keeps the original's formatting | 1 hour 49 minutes, one prompt |
| Copy, fill, move, sort, and inserting and deleting rows and columns, with every formula adjusted | about 40 minutes, one prompt |
| Formula results compared with those OpenOffice stored in its own 44 test files | 198,510 compared, 0 differ |
| Files saved by the new application, opened in OpenOffice 4.1.17 | 44 files and 37 edits, 0 differences |
| An edit that recalculates 100,007 formulas | 60 to 80 milliseconds |
| Size of the whole application | One 852 KB file; no server, no install |
| Where documents go | Nowhere: the page blocks all network access |

The build times are wall-clock and include waiting on compilers. They are recorded, section by
section, in [CHANGELOG.md](CHANGELOG.md).

![The demo sheet: 100,000 order lines](docs/demo-100k.png)

![OpenOffice's own 20-sheet test workbook, opened and checked](docs/openoffice-test-workbook.png)

## The prompts

These are the operator's messages exactly as typed, spelling included.

Setting the direction, five messages in six minutes (14:16 to 14:22):

> i;m not asking you tyo build from source code. but from the docuementation and the specification that wayfinder has done the esam qustion from those two docuemnts can we build it

> you and i decide the target. we could do web assembly - highly performant that runs in brwoser. it's to show the art of the possilbe

> why do you need them. do calc first use those two documents

> you could use the source code as vlaidation right

> as you always have access to code. so like wayfinder is rapid application understanding and usng agentic ai to move quickly

The prompt that produced the first working spreadsheet, 51 minutes later:

> the rule is use those two files and only source code as validation not source code for everything

The prompt that produced undo and formatting-preserving save, verified in OpenOffice, 1 hour
49 minutes later:

> a push towards full cal, this shows what wayfinder can do and the output fed into an agent with minimal prompts from the operator, we have a a quickly built application that runs locally on a machine even if it is served on a website

The prompt that produced everyday editing (copy, fill, move, sort, rows and columns), about 40
minutes later:

> ok cool. move to next piece4

The agent's instructions also included the two Wayfinder documents and standing rules on
how to work and report. The other prompts in the session were questions and are counted in
[CHANGELOG.md](CHANGELOG.md).

## What made it work

Four things, and it needed all of them:

- **Wayfinder documentation and specification:** what to build. The model, the rules, and the
  hazards to design out.
- **The Hart framework:** how to work. Hart is the agent framework we use at Harten. It acts on
  a decision without asking again, checks before claiming, and reports what is not done. That is
  why two prompts were enough and why this README lists its own gaps.
- **Something to check against:** OpenOffice's own test files and a running copy of OpenOffice.
  The "source code only as validation" rule turned that into the pass/fail test. It caught 232
  formula differences and two save defects that neither the documents nor the framework would
  have revealed.
- **The public OpenDocument standard:** the file format and what each function computes, which
  the Wayfinder documents did not contain.

## What this shows, and what it does not

It shows that once the behaviour and rules of an old application are written down and traceable,
a new implementation on a different platform can follow in hours, and can be checked against the
original rather than taken on trust. Every rule taken from Wayfinder is a named test that cites
its evidence.

It does not show a finished product:

- The initial session completed stages 0–2. The continuation covers features from stages
  3–6. Each stage still has open checks or capabilities in [ROADMAP.md](ROADMAP.md).
- It is a showcase of Wayfinder, not a competitor to existing browser office suites.
- Wayfinder supplied the model and the rules. The file format and the meaning of each
  spreadsheet function came from the public OpenDocument standard. Part two says exactly which
  part came from where.
- Wayfinder's 61 hours 43 minutes is machine time for the whole of OpenOffice, not only Calc,
  and is elapsed time rather than effort.

## Try it

[Hart Office](https://office.harten.io/) launches [Calc](https://office.harten.io/apps/calc/)
and [Writer](https://office.harten.io/apps/writer/). Writer supports local ODT
editing, formatting, lists, tables, embedded pictures, sections, page breaks,
footnotes and review of paragraph changes. The [Writer guide](writer/README.md)
includes the offline build and the limits of this first release.

1. [Download the standalone build](https://raw.githubusercontent.com/lavann/openoffice-web/main/calc/dist/calc.html)
   or open [the bundled file](calc/dist/calc.html) from this checkout.
2. Open the saved HTML file in a browser. Build the demo or open an ODS file.
3. Select the order data and choose **Analyse**. Group by Band, choose Line total
   as the value and select Sum. Add another field under Pivot columns or export a chart.

The [GitHub Pages demo](https://lavann.github.io/openoffice-web/calc/dist/calc.html) serves the bundle from main.

The [Hart Office demo container](demo/README.md) adds a landing page for the
suite and serves Calc with a separate WebAssembly download. Its Docker build
and Azure publish steps run from the workstation.

## Licence

The software is licensed under the [Apache License, Version 2.0](LICENSE), the same licence as
Apache OpenOffice. Copyright 2026 Harten Technologies.

The two documents in [wayfinder/](wayfinder) are output of the Wayfinder product. They are
copyright Harten Technologies, all rights reserved, and are not covered by that licence; they
are published here to be read.

Apache OpenOffice is a trademark of the Apache Software Foundation; this project is not
affiliated with or endorsed by it, and contains no OpenOffice source code. See [NOTICE](NOTICE).

# Part two: how it was built

## The brief

The question: can Apache OpenOffice be made to run entirely in a browser, loaded from the web but
working on local files, so that no cloud provider ever holds the documents?

Purpose (Lavan, 23 Dec 2026): a showcase of what Wayfinder can do, not a competitor to existing
browser office suites.

Approach (Lavan, 23 Dec 2026): build from Wayfinder's two documents (documentation and
specification) plus a target that Lavan and Hart decide together, not by compiling the original
source. The original source is used only to validate the result. Target platform: WebAssembly in
the browser, to show the art of the possible. First slice: Calc.

Aim (Lavan, 23 Dec 2026): "a push towards full Calc. This shows what Wayfinder can do, and the
output fed into an agent with minimal prompts from the operator: we have a quickly built
application that runs locally on a machine even if it is served on a website."

Hart is the AI agent; Lavan is the operator.

In this repository:

- [wayfinder/](wayfinder) - the two Wayfinder documents the application was built from.
- [calc/dist/calc.html](calc/dist/calc.html) - the application.
- [CHANGELOG.md](CHANGELOG.md) - what was built in each section and how long each took.
- [ROADMAP.md](ROADMAP.md) - the stages to full Calc.

## Calc as of 29 December 2026

The [offline bundle](calc/dist/calc.html) contains the Rust engine compiled to WebAssembly,
a local calculation worker, the canvas grid and the analysis tools. Its content security
policy blocks network connections and allows the embedded worker to run from a local blob.

What it does:

- Opens `.ods` files, including ones saved by OpenOffice; edits cells; saves `.ods`.
- Saving a file that was opened keeps everything that was not edited: fonts, colours, column
  widths, number formats, charts, drawings, comments. Checked by opening the result in OpenOffice.
- Select cells and use **Format** for common changes. Press Ctrl+1 or right-click
  to preview number formats, fonts, alignment, colours and borders. Apply changes
  to up to 100,000 cells at once. **Clear formatting** keeps cell contents.
- **Conditional formatting** reads the top-left cell's rules. Set the range,
  choose a comparison or formula and a named style, then order the rules.
  For example, apply `=A2>B2` to A2:A20 to compare each row with its neighbour.
  The first matching rule supplies the style. The editor creates up to three rules.
- Undo and redo (Ctrl+Z, Ctrl+Y), 200 steps.
- Copy and paste inside the workbook carries formulas and adjusts their references; cut and
  paste moves cells across sheets and updates references to the moved block. Fill down and right (Ctrl+D, Ctrl+R).
- Sort by one or two columns, each in either direction. Choose whether to retain a heading row and match case. Insert and delete rows and columns; formulas
  everywhere are updated. Formats travel with copied, moved and sorted cells.
- Select a table including its headings and choose **Subtotals**. Pick a group
  column and a calculation for each value column. Calc sorts the selected data
  and inserts live group and grand-total formulas. Undo removes all those rows
  and restores the original order in one step.
- Saving after rows or columns have moved keeps the file's formatting, and the charts, print
  ranges and named ranges in it follow the cells.
- Drag column boundaries to resize. Use **Row height** to set the selected row in pixels.
  Both changes can be undone and are saved in ODS.
- Select a table including its headings and choose **Analyse**. Filter by text, group by a
  column, pivot on a second field, compare totals in the bar view or save a static ODS or CSV snapshot.
  Text filters support **Contains text**, **Equals text** and **Match case**. To
  filter by number, choose one column and a comparison such as **At least**.
  **Add condition** combines rules with **All conditions** or **Any condition**.
  **Apply filter to sheet** hides nonmatching rows and updates SUBTOTAL. The ODS keeps
  the criterion and row visibility as a native database filter. Choose **Analyse**
  within the filtered range to see the saved criterion, or **Clear grid filter** to
  remove it. Supported filters with one condition or a flat AND/OR group can be
  edited in named and unnamed ranges. Clearing a named filter keeps its database range. Filtering a new
  range restores the rows hidden by the previous filter. With a single cell
  selected elsewhere, Calc uses the surrounding block.
  **Save pivot with filtered source**
  writes a refreshable OpenOffice pivot to a new file with an Analysis sheet and a
  Source sheet. The latter contains the three selected fields for matching rows.
  On reopening a supported two-axis pivot, choose **Refresh pivot** to read its
  current source values. **Update pivot in this workbook** updates its values and
  labels and resizes the report when the new output area is clear. Choose Sum,
  Count, Average, Min or Max to change the saved aggregation while keeping the
  same fields. Exchange the row and column fields to turn the report around.
  The edit saves with the native pivot and can be undone in one step.
  To create a pivot in this workbook, choose a row field, column field and value
  in an unfiltered **Analyse** selection. Name the pivot and choose a clear
  destination on any editable sheet. **Insert pivot in this workbook** writes the
  report and its native definition in one undo step. Choose **Total row**,
  **Total column** or both when inserting the report. **Refresh pivot** updates
  the report from its source before and after the file is saved.
  **Save chart as ODS** writes the grouped results and a native column, horizontal bar,
  line, area, stacked area or single-series pie chart whose series refer to the result cells. Linked charts
  appear at their saved worksheet positions and reflect edits to their source cells.
  These chart types also render the data stored in their own ODS chart objects.
  Under **Analysis**, choose **Insert chart**. Select a chart type, pick a range
  and choose rows or columns. The first row and first column can supply labels.
  In **Series**, include or reorder the series and expand a range to change its
  label or values. **Elements** previews the title, legend and available axis
  options. Column and line charts also support data labels, linear trendlines
  and symmetric fixed error bars. Finish adds one undoable chart.
  Pie takes one value series. XY scatter takes a numeric X vector and one Y
  series. Radar accepts multiple series. Candlesticks need categories and four
  series in open, low, high and close order.
  **Charts**
  previews the current data, up to 500 points per series and 24 series. Select a
  sheet-linked chart and use **Apply title** to add, edit or clear its literal
  title, **Apply axis titles** to change its category and value labels, or
  **Apply type** to choose columns, horizontal bars, lines, area or stacked area. **Apply range** links
  the chart to a rectangle with the same number of series, taking the labels from
  its first row and the categories from its first column. These edits
  are undoable and save into the original chart object. The
  chart is available under **Charts**, can be undone, and stays linked to its
  cells in the saved ODS. OpenOffice reopened inserted charts in new and existing
  workbooks, including a chart whose source moved after a row insertion.
- Spreadsheet functions, cross-sheet references, named ranges and error values.
- Recalculates formulas that depend on an edit, plus `RAND`, `NOW`, `TODAY` and
  their dependants. Use F9 to refresh volatile formulas and their dependants.
  **Recalculate all** or Ctrl+Shift+F9 recalculates every formula. Circular references return `Err:522` by
  default. With imported iteration enabled, loops through direct references or
  computed addresses with fixed inputs converge within the saved tolerance or
  return `Err:523`.
- To place live matrix results in a blank block, type a `TRANSPOSE`, `MMULT`, `MINVERSE`
  `FREQUENCY`, `LINEST`, `LOGEST`, `TREND` or `GROWTH` formula and press **Ctrl+Shift+Enter**.
  Range-based arithmetic and
  `IF` also work in explicit arrays. Calc writes a native ODS array with live result
  cells. The full block can be cleared or undone in one step.
  The fill supports matrices of up to 4,096 cells.
- On open it recalculates every formula and tells you how many results agree with the values
  stored in the file.
- Sheets up to 1,048,576 rows by 1,024 columns; keyboard navigation, range selection with a
  running sum, protected sheets refuse edits.
- Use **Comment** to read, add, edit or remove cell notes. Edits are undoable and saved
  with the workbook. Existing notes show the saved author and date. Text edits
  preserve the note's attribution, position, visibility and spacing.
- Use **Validation** to create whole-number, decimal, list, maximum text-length, date-range or time-range rules for a selection. The
  editor checks common literal Stop rules on direct entry and plain-text paste. Direct
  formula entry into a whole-number or decimal Stop cell is refused, as in OpenOffice.
  Date, time and text-length rules also support Warning and Information alerts.
  Choose **Values from cells** to create a list from a range, including on
  another sheet, with a Stop, Warning or Information alert. Fixed lists offer
  the same alerts. Range lists check the live source values. More complex formula criteria, recalculated values and internal copies
  still need coverage.
- A demo button builds up to 300,000 order lines with dependent formulas.
- A dedicated worker runs the embedded WebAssembly engine. Its code comes from the
  same HTML file. If a worker cannot start, the engine runs on the page. XML style
  parsing, drawing and interaction remain on the page.

Measurements from 23 December 2026 using Edge and Node 24

| Action | Result |
| --- | --- |
| Build 100,000 order lines (300,006 formulas) | 0.5 s |
| Edit the first quantity: 100,007 formulas recalculate | 60 to 80 ms |
| Recalculate all 300,006 formulas | 66 ms |
| Recalculate all 900,006 formulas (300,000 lines) | 212 ms |
| Open OpenOffice's own 20-sheet test workbook (593,605 cells, 198,532 formulas) | 0.6 s |
| Save 100,000 lines to `.ods` (4.8 MB) / reopen it | 1.4 s / 0.7 s |
| Memory for 100,000 lines / 300,000 lines | 192 MB / 465 MB |

### Where each part came from

| Source | What it supplied |
| --- | --- |
| Wayfinder specification | The primary product reference for calculation stages, reference updates, persistence, protection and failure boundaries. |
| Wayfinder documentation | Cell types, addressing, formula entry and feature workflows. The chapter links lead to detailed analyses and evidence references. |
| OpenDocument standard and official Calc documentation | File-format elements, function definitions and user-facing workflows. |
| OpenOffice source tree | Validation only: its test spreadsheets as an oracle, and a few short passages read to settle specific behaviours (listed below). |

Each Wayfinder-derived rule is a test in [calc/engine/tests/wayfinder.rs](calc/engine/tests/wayfinder.rs),
named after its evidence reference. Wayfinder cites evidence in groups, so the ID in a name is one
of the group cited for that paragraph.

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

The table traces the initial tests to Wayfinder. The suite also includes feature and
interoperability regressions.

### Original validation on 23 December 2026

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

### Original OpenOffice checks on 23 December 2026

Apache OpenOffice 4.1.17 (official Linux binaries, checksum verified, unpacked without installing)
runs headless in WSL as the judge. `calc/validate/roundtrip.sh` saves a file with the new engine,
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

#### Everyday editing (stage 2)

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

### Current coverage and remaining gaps

- The grid draws common ODS number formats, cell fonts and colours, saved column widths,
  merged cells and frozen panes. A paired Chromium and graphical OpenOffice check
  covered those properties on a styled workbook, including panes after scrolling.
  Existing numeric conditional styles follow live cell results when the rule uses
  a literal threshold or a reference to a local cell. Mixed references can use a
  different threshold for each styled row or column. Default cell boundaries and
  saved row heights were verified against OpenOffice at 100% zoom on Ubuntu.
  Wider custom number-format coverage remains open. The separate batch property
  check samples the first 60 rows and 26 columns
  of each sheet.
- Saving after structural edits requires readable formula references. When a formula
  could not be parsed, undo those structural edits before saving.
- Saved absolute range lists follow their source cells when rows or columns move.
  Relative lists on the same sheet resolve from each validated cell and the saved base address.
  Numeric validation limits keep their saved coordinates across row and column
  insertion, as observed in Apache OpenOffice. **Mark invalid data** circles cells
  whose current values fail supported numeric, date, time, text-length or list
  rules. This covers calculated values, current absolute-range lists and blanks
  where a value is required.
  The marks refresh when values or their limits change.
  Conditional style thresholds keep their saved addresses through row insertion.
  Quoted text conditions match without regard to case, as in OpenOffice.
  Formula-based conditional styles use the workbook’s calculation settings.
  Their rules can style blank cells and refresh when a referenced value changes.
  General formula-based validation criteria remain open. For a whole-number or decimal rule,
  use numbers, cell addresses or supported formulas with absolute or sheet-local relative
  references for its bounds. **Validation** can
  save a Stop, Warning, Information or disabled alert with a custom title and
  message. Enter accepts an Information alert and declines a Warning alert, as
  in OpenOffice. Page-anchored
  charts and images retain their positions.
- Saved single-axis pivots can refresh and grow in place. Two-axis pivots
  with one field per axis and one value field can refresh in place or
  export. The saved layout can reassign those fields and retain the grand totals.
  A text page field can be added, changed or removed. Saved layouts with two fields
  on either axis can refresh the default layout with automatic subtotals or multiple
  saved calculations using Sum, Count, Count numbers, Average, Min, Max, Product,
  standard deviation and variance, including the sample and population variants.
  They can switch the value field, reassign primary fields, and add, remove or replace
  a second field on either axis.
  Embedded chart previews follow their worksheet data. Edit chart and axis titles, value
  scales, chart types and the linked name and values of an individual series in **Charts**.
  Add or remove series while keeping the existing categories and axes.
  Other pivot layouts remain open.
- Imported ODS iteration settings run circular formulas within the saved convergence
  tolerance when address selectors stay fixed during recalculation. Selectors that
  depend on recalculated formulas and wider native array expressions remain open. Native ODS array blocks of supported expressions reopen with live results. Stage 4 now covers A1 and R1C1 `INDIRECT`, `OFFSET`, database
  criteria, common financial and complex functions, constant arrays, multi-sheet
  aggregates, unions, intersections, `SUBTOTAL` and common `TEXT` masks.
  `SUMIFS`, `COUNTIFS` and `AVERAGEIFS` evaluate equally sized ranges. Text criteria
  follow the saved whole-cell and pattern settings. Common regular expressions,
  wildcards and literal text are supported. Expressions that use look-around or
  backreferences remain outside the matcher. `SUMPRODUCT` accepts range comparisons and
  arithmetic as operands. `XIRR` and
  `XNPV` handle irregular payment dates using the actual day difference and a
  365-day basis. `EDATE` and `EOMONTH` handle month boundaries, and `WORKDAY`
  and `NETWORKDAYS` count Monday to Friday using optional holiday ranges.
  The original 880 exclusions included volatile
  values and dependent formulas.
- Offline Chromium tests exercised the ODS file input, editing, download and reopen.
  Headed Chromium on the Ubuntu test VM also used the operating system's Open and
  Save dialogs. OpenOffice 4.1.17 reopened that edited file and recalculated all
  seven demonstration checks without errors. Other browsers remain unverified.
  The [roadmap](ROADMAP.md) records
  the Chromium frame measurements on the full-height demo and large OpenOffice fixture.
- Encrypted documents are refused with a clear message.

### Roadmap to full Calc

| Stage | Content | State |
| --- | --- | --- |
| 1 Safe to show | Undo and redo; saving keeps the original's formatting; saved files verified in OpenOffice | Done |
| 2 Everyday editing | Fill, paste with reference adjustment, insert and delete rows and columns, sort, resizable columns | Done |
| 3 Looks like the original | Number formats, fonts, colours, column widths, merged cells and frozen panes on screen | Verified on representative files |
| 4 Formula coverage | `INDIRECT`, `OFFSET`, `TEXT`, arrays, references across sheets, database and financial functions | Corpus rechecked, with exclusions |
| 5 Scale | Less memory per cell; calculation off the main thread | Verified on target workloads |
| 6 Analysis | Filters, subtotals, charts, pivot tables, comments, validation | Verified for the listed workflows |

See the [Calc roadmap](ROADMAP.md#calc-milestone-verification) for the acceptance
run and the [OpenOffice parity roadmap](OPENOFFICE-PARITY-ROADMAP.md) for later work.

Open an `.xlsx` file to import its worksheets, typed cell values, supported formulas and
workbook-level range names. Save it as a separate ODS file. The roadmap lists the saved
layout and formatting the import carries over. Advanced workbook objects and encrypted
files remain open.

### Reproduce the 28 December build

From the repository root, use Rust 1.101.0, the wasm32-unknown-unknown target and Node 24.
The tests and build use the pinned dependency versions in the engine lockfile.

```sh
cargo test --locked --release --manifest-path calc/engine/Cargo.toml
cargo build --locked --release --target wasm32-unknown-unknown --lib --manifest-path calc/engine/Cargo.toml
cp calc/engine/target/wasm32-unknown-unknown/release/calc_engine.wasm calc/web/calc.wasm
node calc/bundle.mjs
```

The commands assume Cargo's default target directory. The final HTML can be opened from disk.

### Original build environment and verification scripts, 23 December 2026

- `calc/build.sh` (inside WSL) - runs the tests, the validation, and compiles the engine.
- `node calc/bundle.mjs` (Windows) - writes `calc/dist/calc.html`.
- `calc/validate/regress.sh` (inside WSL) - every OpenOffice-judged check in one run.
- `calc/validate/roundtrip.sh IN.ods [Sheet.A1=text ...]` (inside WSL) - the OpenOffice check
  above, with `aoo_dump.py` (run by OpenOffice's own Python) and `compare.py`.
- Toolchain added to the WSL user `aoo`: Rust 1.100 with the `wasm32-unknown-unknown` target
  (remove with `rm -rf ~/.cargo ~/.rustup ~/calc-target`).
- OpenOffice 4.1.17 for the check: download in `~/aoo-dl`, unpacked to `~/aoo-bin`, results in
  `~/roundtrip`, profile in `~/.openoffice` (remove all four to undo). `program/javaldx` was made
  non-executable because it hangs with the installed Java 21; Calc does not need it. The script
  starts OpenOffice listening on 127.0.0.1 only; stop it with `pkill -f soffice.bin`.
- `.venv` and `.work` (local only, not in this repository) hold a PDF reader, the extracted text
  of the two Wayfinder documents and test artefacts; both can be deleted.

## Earlier route, stopped: compiling the original source

**Stopped at Lavan's direction.** Hart had misread the request as a port. Nothing is running.
What follows is kept as a record. Sections 5 to 7 of the assessment describe this route and are
superseded by the Calc work above.

The stopped route: a native, headless-capable Linux build of OpenOffice `trunk`, intended as the
reference for a WebAssembly build.

| Stage | Goal | State |
| --- | --- | --- |
| 1 | Native build; headless `.odt` to PDF on Linux | Stopped after three failed attempts (last: `bean`, `sot`) |
| 2 | Lowest runtime layers (UNO runtime) compiled to WebAssembly and loaded in a browser | Not started |
| 3 | Headless Writer core in a browser tab, offline: open `.odt`, export PDF | Not started |

Facts so far:

- Source: `apache/openoffice` `trunk` at `19f6143912e9a1abfb022a8a274c3440ff0d3c68`, shallow clone.
- Build host: WSL Ubuntu 24.04 on this desktop (8 cores, 32 GB), source at `/home/aoo/aoo`.
  Remove with `wsl --unregister Ubuntu-24.04`.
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

### Reproduce the stopped route

Run in order inside WSL (`01` as root, the rest as user `aoo`); logs are in `/home/aoo/logs`.

- `scripts/01-setup-root.sh` - packages (upstream's own Ubuntu 24.04 list) and the build user.
- `scripts/02-source.sh` - shallow clone of `trunk`.
- `scripts/03-configure.sh` - applies `patches/`, then configure and bootstrap.
- `scripts/04-build.sh` - full build.

## Contents

- [ASSESSMENT-2026-12-23.md](ASSESSMENT-2026-12-23.md) - review of the Wayfinder documentation
  against the Apache OpenOffice source, and the browser / local-first feasibility assessment.

## Inputs

- Wayfinder documentation, publication `code-evidence-v3`, application `openoffice` (1,093-page PDF with a linked appendix of 256 detailed analyses):
  [wayfinder/harten-documentation-92a64fb4f39849a4838b45d5a722b19c.pdf](wayfinder/harten-documentation-92a64fb4f39849a4838b45d5a722b19c.pdf).
- Wayfinder specification, publication `v9-atelier-specification-manifest/v2`, application
  `openoffice` (104-page PDF with the architecture section and without the evidence index):
  [wayfinder/harten-specification-92a64fb4f39849a4838b45d5a722b19c.pdf](wayfinder/harten-specification-92a64fb4f39849a4838b45d5a722b19c.pdf).
- Source: <https://github.com/apache/openoffice>, branch `trunk`, read through the GitHub API on
  23 December 2026; shallow clone at `19f6143912e9a1abfb022a8a274c3440ff0d3c68` used for validation.
