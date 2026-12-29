# Roadmap to full Calc

Aim (Lavan, 23 Dec 2026): "a push towards full Calc. This shows what Wayfinder can do, and the
output fed into an agent with minimal prompts from the operator: we have a quickly built
application that runs locally on a machine even if it is served on a website."

The [Wayfinder specification](README.md#inputs) is the primary product reference.
The documentation and its linked analyses supply the evidence and workflows.
OpenOffice source and a running copy of OpenOffice check the implementation.

| Stage | What the user gets | How it is checked | State | Time taken |
| --- | --- | --- | --- | --- |
| 0 First working version | Open, edit, calculate and save `.ods` in a browser tab | 198,510 formula results compared with OpenOffice's stored results | Done | 51 min |
| 1 Safe to show | Undo and redo. Saving keeps the original's formatting | Saved files opened and compared in OpenOffice 4.1.17 | Done | 1 h 49 min |
| 2 Everyday editing | Fill, paste with reference adjustment, insert and delete rows and columns, sort, resizable columns | Each operation compared with OpenOffice doing the same operation | Done | about 40 min, then about 45 min for saving after row and column changes |
| 3 Looks like the original | Number formats, fonts, colours, column widths, merged cells and frozen panes on screen | Displayed text compared with OpenOffice's; screenshots side by side | Verified on representative files | |
| 4 Formula coverage | `INDIRECT`, `OFFSET`, `TEXT`, array formulas, references across sheets, database and financial functions | Recheck the 880 previously excluded formulas in OpenOffice's test files | Corpus rechecked, with exclusions | |
| 5 Scale | Reduce memory per cell and keep the interface responsive during calculation | Measured on the 300,000-line demo and a full-size sheet | Verified on target workloads | |
| 6 Analysis | Filters, subtotals, charts, pivot tables, comments, validation | Compared with OpenOffice on its own test files | Verified for the listed workflows | |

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

The verified standalone bundle has SHA-256
`e416c44df1e534398694822ae75114e709e646447e7645e9477b1a57be0a8150`.

The compatibility gaps below carry forward into the
[roadmap to Apache OpenOffice parity](OPENOFFICE-PARITY-ROADMAP.md).

## Excel import

Basic `.xlsx` import opens typed worksheets and supported formulas, then saves
an independent ODS working copy. It carries over explicitly saved column widths
and row heights, including sized empty rows. Column widths use the Normal font
and browser-pixel rounding, verified for Calibri and Arial fixtures. Unspecified
dimensions use the Calc grid defaults. Explicitly hidden rows and columns are preserved.
Both `SUM` and OpenOffice’s `SUBTOTAL(9)` include manually hidden rows in the
tested workbook. Frozen rows and columns remain pinned
in the browser, and merged ranges retain their span and anchor value. Explicit
cell font overrides, bold and italic, opaque RGB text colours and solid fills
carry over with the cell's number format. Explicit cell alignment, wrapping,
Shrink to Fit and ordinary text rotation carry over when alignment is enabled.
The tested OpenOffice XLSX import applied an explicitly disabled alignment.
Excel notes retain text, line breaks
and the available author, including notes on blank cells. OpenOffice confirmed
both source authors when reopening the ODS copies. The layout, appearance and notes are saved
in the ODS working copy. XLSX import also carries over whole-number, decimal,
date, time and text-length rules, along with fixed and worksheet-range lists.
It preserves the rule's alert, blank-cell and list-display settings. Offline
Chromium checked ten cells and accepted six edits. OpenOffice reopened the ODS
and confirmed the rules and saved values. Wider Excel import coverage and opening
encrypted files remain open.

## Known gaps today

- Chromium and graphical OpenOffice 4.1.17 were captured side by side with the same
  styled ODS, before and after scrolling. The check covered saved widths, colours,
  the title's font and merge, selected number formats, and pinned rows and columns.
  Cells with a saved wrap setting display multiple lines and retain explicit
  line breaks. The layout follows the saved row height and column width. Saved
  top, middle and bottom alignment also applies to single-line cells.
  Text uses the saved cell rotation angle.
  Saved **Shrink to fit** reduces the displayed font for single-line text and
  formatted numbers so they fit the current column width.
  Solid and double cell borders display with their saved sides and colours.
  Double borders use the stored inner and outer widths and gap.
  Scientific formats with one, two and three mantissa digits, calendar weeks and
  English quarter formats were checked against OpenOffice's saved styles. Mixed
  and improper fractions preserve the saved digit widths and alignment spaces.
  A saved currency code supplies the symbol when the cell has no number style.
  Custom masks position embedded literals against the original integer digits,
  including literals containing digits or punctuation.
  The browser renders the grouping stored in ODS. OpenOffice 4.1.17 omitted
  grouping when it reopened its own saved copy of the tested grouped mask.
  Thai Buddhist formats display the saved calendar year and era, including when
  a single format combines Buddhist and Gregorian fields.
  Japanese era formats use the saved era and year widths, including the first
  year after a change of era. The browser uses the current Reiwa name and
  abbreviation. Apache OpenOffice 4.1.17 displayed a different character or
  a question mark for Reiwa in the test file.
  The Format card and Format Cells dialog (Ctrl+1 or right-click) apply font,
  effects, colours, borders, alignment, rotation, wrapping, shrink-to-fit and
  number styles to up to 100,000 selected cells. Undo, redo and ODS save keep
  values and formulas separate from the style. Wayfinder documentation pp. 392,
  445 and 452 describe the underlying properties and their separate lifetimes.
  Conditional formatting on the Format card edits a selection's ordered
  rules and named style targets, including numeric intervals, text equality,
  references and worksheet formulas. The editor starts with the top-left cell
  and applies its list to the specified range. It creates up to three rules,
  matching classic Calc. Unsupported imported definitions are left alone.
  Numeric conditional styles with literal thresholds and absolute or sheet-local
  relative references were checked before and after an edit and in the saved file.
  Quoted text conditions compare case-insensitively in both native calculation
  case modes and keep text distinct from numbers.
  Native conditional-style formulas run in the same workbook interpreter as cell
  formulas. They use the rule’s saved base address and can style empty cells.
  Thresholds and rule origins keep their saved addresses through row insertion,
  matching the OpenOffice rule and the displayed colour changes.
  Default rows and columns follow the OpenOffice dimensions measured at 100% zoom
  on Ubuntu. The grid uses installed fonts and saved dimensions where available.
  Wider custom number-format coverage remains open. Stage 3.
- After rows or columns move, a file containing formulas this build cannot read is refused for
  saving (their references could not be updated). Stage 4 removes most of these.
  Local references to quoted sheet names containing `#` or `#REF!` retain
  their links through row and column insertion and can be saved normally.
- Analyse filters the grid and groups tables, including two-axis summaries. Its text
  criteria or a single-column numeric comparison and resulting row visibility
  persist as a native ODS database filter and can be reopened and cleared.
  **Is empty** and **Is not empty** distinguish blank cells from cells with
  whitespace, zero, errors or formulas returning empty text. These criteria work
  for in-place filtering and remembered copied results, and save as native ODS
  empty and nonempty operators.
  Supported imports retain their database range. Combine conditions with flat
  AND/OR or match any group of AND conditions. Reapply a filter after changing
  its source values, as in OpenOffice.
  Copy skips filtered-out rows and adjusts formulas to the pasted positions.
  Analyse can copy matching rows and their headings to another range in the
  workbook while leaving the source rows visible. Relative formulas follow the copy.
  **Remember destination on save** writes the filter settings for OpenOffice to refresh.
  **Unique rows only** removes copied rows with identical displayed cell text.
  Analyse restores the saved conditions and destination when reopening the source range.
  A remembered copy updates the saved output range and uses its recorded bounds
  to clear stale cells when fewer rows match.
  Subtotals can sort a table by up to three fields, with shared or separate
  calculations at each level. The grand total uses the first group's calculations.
  The worksheet operation can be undone at once.
  The ODS saves the grouping, calculations, sort direction and case setting in
  a native database range and writes row outlines OpenOffice can collapse.
  Use **Row outlines** to group selected rows or expand and collapse a saved or
  newly created group. Subtotal groups are available immediately after insertion.
  Ungrouping keeps the rows' visibility and promotes any nested groups. The
  changes save back to ODS. An outline can cross repeat-title rows while preserving
  their title span. A parent can share its first or last row with a saved child group.
  **Refresh filter output** reapplies remembered criteria from their source range,
  as OpenOffice does on demand. Numeric, empty-cell and text copied filters can refresh after an edit, including
  when unique rows are requested. Text matching and duplicate checks use the same
  displayed values as a manual copy. The edit and refresh share one undo step,
  and growth stops at occupied cells outside the saved output. Supported
  two-axis pivots update values, labels and aggregation in place. One row,
  one column and one value field can be reassigned from the saved source fields.
  An unfiltered Analyse selection can insert a new native two-axis pivot into
  a clear range in the current workbook. The grid and definition undo together.
  A new report can include a grand total at the bottom, on the right, or both.
  The total settings persist as native ODS options and are used before saving
  and after reopening.
  The new pivot uses its original source, destination and aggregation before
  and after saving. Its report can refresh and grow into clear cells in either state.
  The report resizes when the
  additional report cells are clear. Refresh recalculates native row and column
  grand totals and preserves any Filter header. A text page field can be added,
  changed or removed. Select an individual item or All items and the report resizes to fit.
  Saved pivots with two fields on either or both axes can refresh the default
  layout with automatic subtotals or multiple saved Sum, Count, Count numbers,
  Average, Min, Max, Product, sample or population standard deviation and variance
  on either outer field. Crossing cells follow the native function rules. Sample
  statistical subtotals persist native `#VALUE!` errors for a single numeric value.
  Multi-field reports can add or remove a page field and change its selected item.
  Saved reports with one row field, one column field and several value fields can
  refresh the measures together with Data down the rows, or across the columns
  grouped by category or by measure.
  Refresh preserves the saved name order of pivot row and column labels.
  One-field axes can refresh a saved ascending or descending order by a
  measure result. When there are several measures, each axis uses its saved
  measure and calculation. Changes to the source values can reorder either
  axis, and tied labels remain in name order.
  Single-measure reports keep a saved manual sequence for row and column
  labels, including on two-level axes. New labels appear after the saved
  labels in their group, in name order. OpenOffice confirmed both nested
  layouts after a browser refresh and ODS save.
  Single-measure reports also preserve sorting by measure on nested axes.
  Each group and its members reorder by their own measure totals after source edits.
  Multi-measure reports keep manual row and column ordering in data-down,
  category-first and measure-first layouts.
  Saved single-axis pivots with one row or column field and one value field
  also refresh and grow in place.
  Change the value field while retaining the saved row and column fields.
  Reassign primary fields and add, remove or replace second fields on either axis
  of a supported saved layout.
  Subtotal and grand averages use the source counts,
  and numeric axis labels stay numeric.
  The four-step Insert chart wizard follows Wayfinder documentation
  pp. 157–158 and the specification's chart and selection rules on pp. 12–13.
  Preview uses the same ODS definition as insertion and does not add an object.
  Pick a local range, set row or column orientation and label switches, change
  linked ranges and order, then choose titles and other chart elements.
  Apache OpenOffice recognised all nine choices. For a row-based line chart
  it read the reordered source ranges, label cells, titles, legend, grid,
  value labels, linear regressions and fixed error amounts. It also read a
  later source edit and a chart without headers, legend or grid.
  The wizard accepts up to 24 series with 500 points each on one sheet.
  Trendlines and fixed error bars are creation options for line and column
  charts. More regression types and arbitrary per-point changes remain open.
  Column, horizontal bar and line charts can be inserted into the current workbook
  or exported as native ODS objects. Linked charts of these three kinds also
  render at their saved worksheet positions, including cell and page anchors.
  They update when source cells change.
  Column, horizontal bar and line charts also read their internal ODS data
  tables. Their worksheet versions and Charts dialog preserve missing data points.
  Create standard and stacked area charts in a workbook or export them as native
  ODS objects. The chart editor can switch between those types and existing
  column, horizontal bar and line charts. Saved area charts render linked or
  internal data in place. Stacked plots accumulate signed values by category, as
  OpenOffice does.
  Insert a single-series pie chart from one category and one value column, or
  export a single grouped series as a pie chart. Pie charts use the absolute
  size of each value, with OpenOffice’s default counterclockwise order from the top.
  Insert a points-only XY scatter chart from an X column and a Y column.
  The points follow source edits and save with separate X and Y ranges.
  OpenOffice reopened and used the X values with a blank X caption in its
  embedded chart data table.
  Imported single-series XY charts use numeric domains for point positions.
  Linked or internal data preserves the saved line setting and the tested
  diamond and square markers.
  Insert a radar chart from a category column and one or more value columns.
  Radar charts place categories counterclockwise around the value scale and use
  their linked or stored worksheet data. Inserted columns keep the original
  series linked to their values.
  Saved radar charts can display several series at once, preserving each
  series's line colour and marker.
  Insert candlestick charts from a category column followed by open, low, high
  and close columns. The four roles keep their links when a blank column is
  inserted between the inputs. Native candlesticks show wicks, candle bodies
  and their saved gain and loss styles.
  Whole-number and decimal Stop
  rules match OpenOffice's direct formula entry behavior. Imported numeric Warning
  and Information alerts offer a choice before committing an invalid direct edit.
  Numeric rules can be created with Stop, Warning, Information or no alert,
  including a saved title and multiline message.
  Numeric criteria support between, not between and six comparisons, with
  literal values or live cell references as operands. Numeric limits based on
  supported worksheet formulas with absolute or sheet-local relative references use the current values.
  Enter or edit these limits in the validation dialog using normal formula syntax.
  Date and time rules support Stop, Warning and Information alerts with between, not between and six comparisons
  against constants, cell references or supported worksheet formulas.
  Retyping the stored value checks its current validity limits.
  Text length rules support the same alerts, comparisons and ranges. They count
  UTF-16 code units, as OpenOffice does for supplementary characters and combining marks.
  Numeric limits keep their saved coordinates after inserting rows or columns,
  including when the rule itself moves with a cell.
  Absolute-range lists can be opened or created with Stop, Warning or Information
  alerts. Direct edits check the live worksheet values and confirm advisory
  exceptions before storing them. Fixed lists offer the same alerts and match
  typed text without regard to case. Numeric entries match by value, so `04`
  can satisfy an allowed entry of `4`. Numeric rules can be opened or created with absolute cell
  references for their minimum and maximum. Literal
  chart titles, category and value axis titles, and column, horizontal bar or line
  presentation can be edited in place. Linear and logarithmic value axes support fixed minima,
  maxima and major intervals, with automatic settings available for each, and
  can reverse their value direction.
  Linked charts can change their data range or use a different name cell and
  values range for one series. The chart can add or remove a series and retain
  its categories and axes. Other pivot layouts and general formula criteria remain open.
  Mark invalid data checks numeric, date, time, text-length and list rules.
  It covers recalculated values, blanks where a value is required, and live
  values in absolute-range lists, including lists on another sheet.
  Same-sheet lists can also use relative row or column addresses. The saved base
  cell fixes the origin, and each validated cell checks its own shifted range.
  List rules can use an existing workbook name for a single-sheet range and
  check the live values at that name's current address.
  Validation rules can require a value. The editor preserves the saved
  allowance for empty cells and marks empty required cells as invalid.
  The validation editor keeps the saved choice-list setting for hidden,
  source order or ascending order. The cell editor and formula bar show
  up to 500 suggestions from a live range and validate against the full range.
  The comment editor shows saved attribution and preserves the author, date,
  visibility and placement when the text is edited. Repeated spaces and
  paragraphs survive the ODS round trip.
  Stage 6.
- The latest 44-file check compared 199,079 results. Four saved `DGET` values
  differed from a fresh calculation, and OpenOffice reproduced the recalculated
  values. The check excluded 319 formulas. Of these, 41 call macros or add-ins,
  140 are volatile and 138 depend on exclusions. Live edits refresh `RAND`, `NOW`
  and `TODAY` and their dependants, and the current results are cached on save.
  Ctrl+Shift+Enter writes a native ODS
  array block. Supported native arrays reopen with live results and retain their anchor
  formula on save. The concatenation operator can join text element by element
  in a matrix formula or within a `SUMPRODUCT` condition. Explicit matrices can
  apply `ABS`, `SQRT`, `COS`, `LEN` and `ISNUMBER` to each cell. Rounding,
  `MOD`, `POWER`, `LEFT`, `RIGHT` and `MID` also accept worksheet ranges as
  elementwise arguments. Case conversion, trimming, repetition, comparison,
  search, replacement and `TEXT` formatting can apply to each cell. Date and time
  parts and `WEEKDAY` can likewise be evaluated element by element.
  DATE and TIME also accept elementwise arguments and return serials in a
  general-format array. TIME preserves fractional components, wraps
  nonnegative totals at midnight and rejects negative totals.
  Saved clock values keep fractional seconds.
  In an explicit INDEX array, a zero row or column selector returns the
  requested whole column, row or rectangle from worksheet ranges or matrices.
  Explicit INDIRECT and OFFSET arrays follow their computed worksheet ranges
  as address selectors and referenced values change.
  Decimal `TEXT` masks round ties away from zero, as OpenOffice does.
  Trigonometry, logarithms, exponentials, sign, integer rounding and truncation
  follow the same matrix rules, with native domain errors and signed zero display.
  Array information tests distinguish blank cells, empty strings, numbers,
  unavailable values and other errors at each position.
  `FREQUENCY` follows
  OpenOffice's bin order, including duplicate
  bins and overflow. Text aggregates respect the saved pattern and whole-cell
  settings. Irregular cash flows support `XIRR` and `XNPV`. The annuity
  function `RATE` follows payment timing, fractional periods and the roots
  selected by the initial guess. It matches OpenOffice’s zero-payment
  endpoints and percentage display.
  CUMIPMT and CUMPRINC calculate interest and principal across inclusive payment
  periods, with payments in advance or arrears and native period rounding.
  Imported currency styles keep their symbols. New formulas use the workbook
  editor's two-decimal currency display.
  [CUMIPMT guide](https://wiki.openoffice.org/wiki/Documentation/How_Tos/Calc:_CUMIPMT_function).
  [CUMPRINC guide](https://wiki.openoffice.org/wiki/Documentation/How_Tos/Calc:_CUMPRINC_function).
  EFFECTIVE and NOMINAL convert between effective and nominal rates. They use
  whole compounding periods and display percentages. Calc reads and writes
  EFFECT as the OpenFormula name for EFFECTIVE.
  DB and DDB calculate declining-balance depreciation. DB applies the rounded
  fixed rate and partial first and final years. DDB uses the chosen factor, can
  evaluate fractional periods, and stops depreciating at the salvage value.
  VDB totals depreciation across a selected interval, with optional switching
  to straight-line depreciation and support for partial periods.
  [EFFECTIVE guide](https://wiki.openoffice.org/wiki/Documentation/How_Tos/Calc:_EFFECTIVE_function).
  [NOMINAL guide](https://wiki.openoffice.org/wiki/Documentation/How_Tos/Calc:_NOMINAL_function).
  The legacy OpenOffice
  `WEEKNUM` calculation and its ODS compatibility name are supported, alongside
  month offsets with `EDATE` and `EOMONTH`, and working-day calculations with
  `WORKDAY` and `NETWORKDAYS`, including holiday ranges and weekends. `DAYS360`
  supports the U.S. and European month-end conventions. `YEARFRAC` supports all
  five OpenOffice day-count bases, including actual/actual leap-year boundaries.
  Paired statistical functions cover slope, intercept, prediction, covariance,
  correlation, R-squared and the standard error of the estimate. `LINEST` writes
  single- and multiple-predictor coefficients and statistics as native ODS arrays.
  `LOGEST` returns exponential coefficients and optional regression statistics
  calculated in log space. It takes one or more predictors and supports a fixed
  factor of 1 as well as a fitted factor. A perfect two-predictor fit displays
  zero residual variance and `#N/A` for the F statistic. OpenOffice produced a
  small nonzero residual and a large finite F statistic in that fixture.
  `LOOKUP` finds the exact or preceding value in a sorted row or column, or
  searches the first row or column of a table and returns its opposite edge.
  It supports fixed arrays, worksheet ranges and the saved search-pattern
  settings. [OpenOffice LOOKUP guide](https://wiki.openoffice.org/wiki/Documentation/How_Tos/Calc:_LOOKUP_function).
  Explicit arrays can use a range of search keys in MATCH, VLOOKUP, HLOOKUP
  and LOOKUP. Each key produces a result or an error at its own position.
  MATCH, VLOOKUP and HLOOKUP use saved regular-expression and whole-cell
  settings for text keys. Exact searches return the first match. Sorted
  searches retain their ordered fallback and support matching text groups.
  With an array condition, IF propagates a selected error from a calculated
  branch across the result. Errors in a direct range, unselected positions,
  missing array positions and scalar branches retain their native scope.
  `TREND` and `GROWTH` predict new values in live, saved arrays. They use
  linear and exponential fits respectively, with optional predictors and an
  optional fixed intercept or factor. [TREND guide](https://wiki.openoffice.org/wiki/Documentation/How_Tos/Calc:_TREND_function), [GROWTH guide](https://wiki.openoffice.org/wiki/Documentation/How_Tos/Calc:_GROWTH_function).
  All 55 numerical results and errors in the comparison agreed within tolerance.
  One two-predictor result displayed as `31104` here and `31103.9999999999` in OpenOffice.
  Collinear predictors return `#VALUE!`. OpenOffice 4.1.17 returned unstable
  coefficients for the collinear test fixture. Imported
  iteration settings run circular formulas through direct references and computed
  addresses whose selectors use fixed references, including literal `INDIRECT`
  addresses and fixed `OFFSET` displacements within selector formulas. Acyclic
  selector formulas can also read from changing `INDIRECT` or `OFFSET` addresses.
  Numeric `OFFSET` selectors can change addresses during a convergent circular
  calculation. One nonconverging fixture produces `Err:523` here. OpenOffice 4.1.17
  retained a selector value inconsistent with its displayed formula in that fixture.
  An `INDIRECT` address from a separate formula in the same unresolved iteration
  cycle returns `Err:502`, as OpenOffice does. With iteration off it returns
  `Err:522`. Replacing the selector with a fixed address restores calculation.
  Inline address selectors that depend on their own result can change the
  selected cell during iteration. Wider matrix and computed address cases remain
  open. Stage 4.
- Chromium on a two-vCPU Ubuntu VM opened the formatting-heavy OpenOffice
  fixture `complex_19s.ods` in 2.54 s, down from 3.83 s after reducing display XML
  from 23.2 million to 4.4 million characters. The longest measured frame interval
  fell from 1,600 ms to 317 ms after compaction, then to 100 ms in two runs after
  yielding between layout batches. The 300,000-order demo built in 3.09 s and an
  edit recalculated in 0.40 s. The browser harness exercised a full-height demo
  through row 1,048,576 in 20.95 s, with a 2.44 s edit and a 17 ms maximum edit
  frame interval. In two runs per build on the same styled workbook, the browser's
  sampled proportional memory increase divided by populated cells fell from about
  1,050 to 475–481 bytes per cell. This includes workbook opening and rendering.
  The XML parser still runs synchronously, taking 109 ms on the sampled file.
  A later build repeated these checks on the same VM. It opened the styled workbook
  in 2.53 s with a 100 ms maximum frame interval, built 300,000 rows in 3.32 s and
  reached row 1,048,576 in 19.17 s. The full-height edit took 2.36 s with a 17 ms
  maximum frame interval. After adding the wider array functions, the same VM
  opened the styled workbook in 2.49 s, built 300,000 orders in 3.04 s and reached
  row 1,048,576 in 19.71 s. The full-height edit took 2.41 s with a 17 ms maximum
  frame interval. The 29 December embedded-number-format build on that VM
  opened the styled workbook in 2.46 s with a 100 ms maximum frame interval,
  built 300,000 orders in 2.99 s, and reached row 1,048,576 in 18.81 s. Its full-height
  edit took 2.34 s with a 17 ms maximum frame interval. A repeat on published
  revision a317031 opened the styled workbook in 2.50 s with an 83 ms maximum
  frame interval, built 300,000 orders in 3.04 s, and reached row 1,048,576 in
  18.91 s. The full-height edit took 2.35 s with a 17 ms maximum frame interval.
  The saved-wrap build opened the styled workbook in 2.49 s, reached row
  1,048,576 in 18.79 s and completed the full-height edit in 2.31 s. The edit's
  maximum frame interval was 17 ms.
  Revision a03d7e6 repeated the workloads on the Sweden Central VM. Chromium
  opened the styled workbook in 2.48 s with an 83 ms maximum frame interval.
  It built 300,000 orders in 3.04 s and recalculated an edit in 405 ms.
  The full-height sheet built in 18.78 s and the edit took 2.31 s with
  a 17 ms maximum frame interval.
  Stage 5.

Times for completed stages are explained in [CHANGELOG.md](CHANGELOG.md). No estimates are given
for stages not yet started.
