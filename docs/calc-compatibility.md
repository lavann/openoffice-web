# Calc compatibility notes

[Calc guide](../calc/README.md) · [Milestones and gaps](../ROADMAP.md) · [Verification](verification.md)

These notes describe the workflows checked through 29 December 2026. The
[Excel import notes](../ROADMAP.md#excel-import) cover XLSX conversion to ODS.
For each subject, the remaining limitations refer to the fixtures and operations
tested so far.

| Area | Details |
| --- | --- |
| Worksheet | [Display and formatting](#display-and-formatting) · [Structural edits](#structural-edits) |
| Calculation | [Formulas and arrays](#formulas-and-arrays) · [Iteration](#iteration) |
| Data | [Filters](#filters) · [Subtotals and outlines](#subtotals-and-outlines) · [Pivot tables](#pivot-tables) |
| Presentation | [Charts](#charts) · [Validation and comments](#validation-and-comments) |
| Scale | [Browser performance](#browser-performance) |

## Display and formatting

Chromium and graphical OpenOffice 4.1.17 were captured side by side with the same styled
ODS, before and after scrolling. The check covered saved widths, colours, the title's font
and merge, selected number formats, and pinned rows and columns.

Cells with a saved wrap setting display multiple lines and retain explicit line breaks. The
layout follows the saved row height and column width. Saved top, middle and bottom alignment
also applies to single-line cells. Text uses the saved cell rotation angle. Saved **Shrink
to fit** reduces the displayed font for single-line text and formatted numbers so they fit
the current column width.

Solid and double cell borders display with their saved sides and colours. Double borders use
the stored inner and outer widths and gap.

Scientific formats with one, two and three mantissa digits, calendar weeks and English
quarter formats were checked against OpenOffice's saved styles. Mixed and improper fractions
preserve the saved digit widths and alignment spaces.

A saved currency code supplies the symbol when the cell has no number style. Custom masks
position embedded literals against the original integer digits, including literals
containing digits or punctuation. The browser renders the grouping stored in ODS. OpenOffice
4.1.17 omitted grouping when it reopened its own saved copy of the tested grouped mask.

Thai Buddhist formats display the saved calendar year and era, including when a single
format combines Buddhist and Gregorian fields.

Japanese era formats use the saved era and year widths, including the first year after a
change of era. The browser uses the current Reiwa name and abbreviation. Apache OpenOffice
4.1.17 displayed a different character or a question mark for Reiwa in the test file.

### Format Cells and conditional styles

The Format card and Format Cells dialog (Ctrl+1 or right-click) apply font, effects,
colours, borders, alignment, rotation, wrapping, shrink-to-fit and number styles to up to
100,000 selected cells. Undo, redo and ODS save keep values and formulas separate from the
style. Wayfinder documentation pp. 392, 445 and 452 describe the underlying properties and
their separate lifetimes.

Conditional formatting on the Format card edits a selection's ordered rules and named style
targets, including numeric intervals, text equality, references and worksheet formulas. The
editor starts with the top-left cell and applies its list to the specified range. It creates
up to three rules, matching classic Calc. Unsupported imported definitions are left alone.

Numeric conditional styles with literal thresholds and absolute or sheet-local relative
references were checked before and after an edit and in the saved file. Quoted text
conditions compare case-insensitively in both native calculation case modes and keep text
distinct from numbers.

Native conditional-style formulas run in the same workbook interpreter as cell formulas.
They use the rule’s saved base address and can style empty cells. Thresholds and rule
origins keep their saved addresses through row insertion, matching the OpenOffice rule and
the displayed colour changes.

Default rows and columns follow the OpenOffice dimensions measured at 100% zoom on Ubuntu.
The grid uses installed fonts and saved dimensions where available. Wider custom
number-format coverage remains open.

## Structural edits

[Whole rows and columns](../calc/README.md#saved-scenarios) move scenario
inputs and their saved ranges. In the top-row example both applications
kept the intended inputs and linked results. Native OpenOffice also
included an extra leading blank row in its saved range descriptor.
Deleting a complete scenario range is refused.

[Individual cell shifts](../calc/README.md#insert-and-delete-individual-cells)
move the selected strip and its references. A range spanning unaffected
rows or columns keeps its address. The implementation caps the strip at
100,000 cells and refuses several structured overlaps. Tested shifts move
workbook names, chart labels, categories and series ranges, and
[cell-anchored pictures](../calc/README.md#move-pictures-with-their-cells).
A newly inserted picture needs its anchor until saved. Repeated image and linked chart templates keep one frame at the
first column of the last repeated row. Other embedded objects and moves
that would split a formula range still need care.

[Intact array formulas](../calc/README.md#shift-an-entire-array-formula)
move when the shifted strip covers the entire width or height of the
block. Splits, unevaluated arrays and moves of an array while
automatic filter copies are active are refused.

[Cutting a complete array](../calc/README.md#cut-and-move-array-formulas)
moves its bounds and dependent references as one edit. A surrounding
selection may contain several intact arrays. Partial sources, unevaluated
arrays, filtered transfers, automatic filter copies and destinations
overlapping another array are refused.

[Ordinary copy and paste](../calc/README.md#copy-array-formulas)
preserves complete live array blocks and repeats them across an exact
multiple of the source area. Keep the destination inside the sheet,
within 100,000 cells, outside filtered targets and free of existing arrays.
Partial-array copies, filtered transfers and automatic output ranges need
separate handling.

[Deleting an entire evaluated array](../calc/README.md#delete-complete-array-formulas)
is supported for whole rows, columns and complete cell shifts. Partial
deletions are refused to protect the remaining formulas. In the checked
SUM example both applications initially return `#REF!`. After saving
and reopening, Hart Office keeps `#REF!`. OpenOffice 4.1.17 shows
`#NAME?` for both its own file and the Hart Office file. Both store the
same deleted row or column references in the formula.

[Workbook names on Cut](../calc/README.md#move-named-ranges-with-cut)
move only when the source contains the entire rectangle. A name split
across hidden destination rows is refused. Sheet-local, multi-sheet
and formula-based names remain limited.

[Comments moved by Cut](../calc/README.md#cut-cells-with-comments)
retain their original author and date in imported sheets. Edits to the
text keep this attribution. Repeated comment templates that could split
are refused. Rich text is preserved for unedited imported comments.

[Copying comments](../calc/README.md#copy-comments-with-cells)
keeps original attribution for supported ODS notes. Ordinary clipboard
copies use the same visible rows as the values. Named annotations,
repeated templates and very large expansions may be refused. Paste
Special and generated filter outputs have separate behaviour.

[Cutting cells with validation](../calc/README.md#cut-cells-with-validation)
moves the assignments after the existing destination checks. Imported
definitions retain their identities. Rewriting all references inside
arbitrary custom rules is a separate limitation.

[Ordinary clipboard copies](../calc/README.md#copy-cells-with-validation)
repeat the attached rules across full tiles and use the same visible rows
as the pasted values. Boundaries for custom formula references and very
large validity spans remain. This does not apply to Paste Special.

[Dropdowns follow the source](../calc/README.md#keep-dropdowns-linked-after-cut)
for supported absolute list addresses. The move can cross worksheets.
Relative expressions and other formula-based validation rules have
separate limits.

[Filtered moves](../calc/README.md#move-dropdown-sources-into-filtered-rows)
can relocate supported absolute list sources as intact rectangles.
A range spanning hidden output rows would also admit the hidden values,
so that move is refused. Named, relative and indirect sources have their
own limits.

[Moving chart data](../calc/README.md#move-chart-data-with-cut)
updates fully contained chart ranges on an ordinary rectangular cut.
Partial data ranges, discontiguous moves and embedded data tables are
outside this check. A cut of the source cells does not transfer the frame
to a different worksheet.

If Calc cannot update a formula reference after a row or column moves, it refuses to save
the file. Undo the structural edit to save again. Local references to quoted sheet names
containing `#` or `#REF!` retain their links through row and column insertion and can be
saved normally.

## Formulas and arrays

The [function comparison](calc-workflows.md#the-101-name-follow-up) separates
results for both [calculation settings](../calc/README.md#workbook-calculation)
and the optional [OpenOffice copy](../calc/README.md#openoffice-copy).
The OpenOffice 4.1.17 setting follows the polynomial approximations for
BESSELK in [Abramowitz and Stegun, §9.8.5–9.8.8](https://personal.math.ubc.ca/~cbm/aands/abramowitz_and_stegun.pdf#page=131)
with the integer recurrence. The [Calc guide](https://wiki.openoffice.org/wiki/Documentation/How_Tos/Calc%3A_BESSELK_function)
describes the arguments. The two native first-coupon error results were
established by direct recalculation.
Choose the copy for supported BESSELK, ODDFPRICE or ODDFYIELD inputs when
sharing a workbook with OpenOffice 4.1.17.

The 29 December 2026 check of 44 workbooks compared 199,079 results. Four saved `DGET` values differed
from a fresh calculation, and OpenOffice reproduced the recalculated values. The check
excluded 319 formulas. Of these, 41 call macros or add-ins, 140 are volatile and 138 depend
on exclusions. Live edits refresh `RAND`, `NOW` and `TODAY` and their dependants, and the
current results are cached on save.

The original 44-workbook check remains a measurement of the inputs.
When saving an opened ODS, Calc now writes supported recalculated
results that differed on opening. In the DGET example, a fresh saved
copy reopens with all 16 comparable results in agreement. The input
document still has four differences. This distinction also applies
to a stored LEN result of 1 for a supplementary character, where
recalculation and the new saved result both give 2.

### Native arrays

Ctrl+Shift+Enter writes a native ODS array block. Supported native arrays reopen with live
results and retain their anchor formula on save. The concatenation operator can join text
element by element in a matrix formula or within a `SUMPRODUCT` condition. Explicit matrices
can apply `ABS`, `SQRT`, `COS`, `LEN` and `ISNUMBER` to each cell. Rounding, `MOD`, `POWER`,
`LEFT`, `RIGHT` and `MID` also accept worksheet ranges as elementwise arguments. Case
conversion, trimming, repetition, comparison, search, replacement and `TEXT` formatting can
apply to each cell. Date and time parts and `WEEKDAY` can likewise be evaluated element by
element.

DATE and TIME also accept elementwise arguments and return serials in a general-format
array. TIME preserves fractional components, wraps nonnegative totals at midnight and
rejects negative totals. Saved clock values keep fractional seconds.

In an explicit INDEX array, a zero row or column selector returns the requested whole
column, row or rectangle from worksheet ranges or matrices. Explicit INDIRECT and OFFSET
arrays follow their computed worksheet ranges as address selectors and referenced values
change.

`NOT`, `ISEVEN` and `ISODD` return logical values for each member of
an explicit array. The integer tests truncate the fractional part.

`CHOOSE` uses each selector in an array independently. A single selector
can return an entire chosen range. Unused branches are skipped.

`LARGE`, `SMALL`, `QUARTILE`, `PERCENTILE` and `PERCENTRANK` can
return an array for a range of selectors. The data range stays fixed.

`ROW` and `COLUMN` produce a vertical and a horizontal vector respectively
when entered as array formulas with a single worksheet range.

For `SLN`, `SYD`, `DB`, `DDB` and `VDB`, an explicit array can vary the
period, cost or another input. Scalar arguments apply to every result.

The twelve conversions between binary, octal, decimal and hexadecimal
support ranges. Binary, octal and hexadecimal results remain text.

`RANK` accepts arrays of scores and order flags. It sorts the reference
population once and applies the same tie tolerance as the scalar function.

`FORECAST` can project a range of target points using one paired fit.
The inputs must have matching shapes and nonconstant known x values.

`CONCATENATE` joins corresponding array members using the same text
conversion and scalar expansion as the `&` operator.

`TDIST`, `TINV`, `FDIST`, `FINV`, `CHIDIST`, `CHIINV`, `GAMMADIST`,
`GAMMAINV`, `BETADIST` and `BETAINV` accept explicit arrays. A single
parameter applies to the entire range. Matching parameter ranges vary
by position. An invalid parameter only affects that result.

Decimal `TEXT` masks round ties away from zero, as OpenOffice does. Trigonometry,
logarithms, exponentials, sign, integer rounding and truncation follow the same matrix
rules, with native domain errors and signed zero display. Array information tests
distinguish blank cells, empty strings, numbers, unavailable values and other errors at each
position.

`FREQUENCY` follows OpenOffice's bin order, including duplicate bins and overflow. Text
aggregates respect the saved pattern and whole-cell settings.

`SUMIFS`, `COUNTIFS` and `AVERAGEIFS` work with equally sized ranges. Text
criteria respect the saved whole-cell and search-pattern settings. Common
regular expressions, wildcards and literal text are supported. Look-around
and backreferences remain open. `SUMPRODUCT` accepts range comparisons
and arithmetic as operands.

### Finance and dates

Irregular cash flows support `XIRR` and `XNPV`. The annuity function `RATE` follows payment
timing, fractional periods and the roots selected by the initial guess. It matches
OpenOffice’s zero-payment endpoints and percentage display.

`XIRR` and `XNPV` use the actual number of days between payments and a 365-day year.

CUMIPMT and CUMPRINC calculate interest and principal across inclusive payment periods, with
payments in advance or arrears and native period rounding. Imported currency styles keep
their symbols. New formulas use the workbook editor's two-decimal currency display.

[CUMIPMT guide](https://wiki.openoffice.org/wiki/Documentation/How_Tos/Calc:_CUMIPMT_function).
[CUMPRINC guide](https://wiki.openoffice.org/wiki/Documentation/How_Tos/Calc:_CUMPRINC_function).

EFFECTIVE and NOMINAL convert between effective and nominal rates. They use whole
compounding periods and display percentages. Calc reads and writes EFFECT as the OpenFormula
name for EFFECTIVE.

DB and DDB calculate declining-balance depreciation. DB applies the rounded fixed rate and
partial first and final years. DDB uses the chosen factor, can evaluate fractional periods,
and stops depreciating at the salvage value. VDB totals depreciation across a selected
interval, with optional switching to straight-line depreciation and support for partial
periods.

[EFFECTIVE guide](https://wiki.openoffice.org/wiki/Documentation/How_Tos/Calc:_EFFECTIVE_function).
[NOMINAL guide](https://wiki.openoffice.org/wiki/Documentation/How_Tos/Calc:_NOMINAL_function).

The legacy OpenOffice `WEEKNUM` calculation and its ODS compatibility name are supported,
alongside month offsets with `EDATE` and `EOMONTH`, and working-day calculations with
`WORKDAY` and `NETWORKDAYS`, including holiday ranges and weekends. `DAYS360` supports the
U.S. and European month-end conventions. `YEARFRAC` supports all five OpenOffice day-count
bases, including actual/actual leap-year boundaries.

### Lookups

`LOOKUP` finds the exact or preceding value in a sorted row or column, or searches the first
row or column of a table and returns its opposite edge. It supports fixed arrays, worksheet
ranges and the saved search-pattern settings. [OpenOffice LOOKUP
guide](https://wiki.openoffice.org/wiki/Documentation/How_Tos/Calc:_LOOKUP_function).

Explicit arrays can use a range of search keys in MATCH, VLOOKUP, HLOOKUP and LOOKUP. Each
key produces a result or an error at its own position. MATCH, VLOOKUP and HLOOKUP use saved
regular-expression and whole-cell settings for text keys. Exact searches return the first
match. Sorted searches retain their ordered fallback and support matching text groups.

With an array condition, IF propagates a selected error from a calculated branch across the
result. Errors in a direct range, unselected positions, missing array positions and scalar
branches retain their native scope.

### Statistics

Paired statistical functions cover slope, intercept, prediction, covariance, correlation,
R-squared and the standard error of the estimate. `LINEST` writes single- and
multiple-predictor coefficients and statistics as native ODS arrays.

`LOGEST` returns exponential coefficients and optional regression statistics calculated in
log space. It takes one or more predictors and supports a fixed factor of 1 as well as a
fitted factor. A perfect two-predictor fit displays zero residual variance and `#N/A` for
the F statistic. OpenOffice produced a small nonzero residual and a large finite F statistic
in that fixture.

`TREND` and `GROWTH` predict new values in live, saved arrays. They use linear and
exponential fits respectively, with optional predictors and an optional fixed intercept or
factor. [TREND guide](https://wiki.openoffice.org/wiki/Documentation/How_Tos/Calc:_TREND_function), [GROWTH guide](https://wiki.openoffice.org/wiki/Documentation/How_Tos/Calc:_GROWTH_function). All 55
numerical results and errors in the comparison agreed within tolerance. One two-predictor
result displayed as `31104` here and `31103.9999999999` in OpenOffice. Collinear predictors
return `#VALUE!`. OpenOffice 4.1.17 returned unstable coefficients for the collinear test
fixture.

## Text matching options

[Workbook options](../calc/README.md#match-text-in-formulas) control case
for comparisons, the whole-cell search rule and the choice between regular
expressions and literal criteria. An imported wildcard mode can be kept.
The available regular expression syntax follows the browser engine's Rust
matcher. Some OpenOffice expressions require different syntax.

## Iteration

Choose [Workbook → Options](../calc/README.md#calculate-circular-references)
to edit the step limit and minimum change or turn iteration off. The
setting applies to the whole workbook and defaults to off in a new file.

Saved iteration settings run circular formulas through direct references and computed
addresses whose selectors use fixed references, including literal `INDIRECT` addresses and
fixed `OFFSET` displacements within selector formulas. Acyclic selector formulas can also
read from changing `INDIRECT` or `OFFSET` addresses.

Numeric `OFFSET` selectors can change
addresses during a convergent circular calculation. One nonconverging fixture produces
`Err:523` here. OpenOffice 4.1.17 retained a selector value inconsistent with its displayed
formula in that fixture. An `INDIRECT` address from a separate formula in the same
unresolved iteration cycle returns `Err:502`, as OpenOffice does. With iteration off it
returns `Err:522`. Replacing the selector with a fixed address restores calculation. Inline
address selectors that depend on their own result can change the selected cell during
iteration. Wider matrix and computed address cases remain open.

## Filters

Analyse filters the grid and groups tables, including two-axis summaries. Its text criteria
or a single-column numeric comparison and resulting row visibility persist as a native ODS
database filter and can be reopened and cleared.

**Is empty** and **Is not empty** distinguish blank cells from cells with whitespace, zero,
errors or formulas returning empty text. These criteria work for in-place filtering and
remembered copied results, and save as native ODS empty and nonempty operators.

Supported imports retain their database range. Combine conditions with flat AND/OR or match
any group of AND conditions. Reapply a filter after changing its source values, as in
OpenOffice.

Copy skips filtered-out rows and adjusts formulas to the pasted positions. Analyse can copy
matching rows and their headings to another range in the workbook while leaving the source
rows visible. Relative formulas follow the copy.

**Remember destination on save** writes the filter settings for OpenOffice to refresh.
**Unique rows only** removes copied rows with identical displayed cell text. Analyse
restores the saved conditions and destination when reopening the source range. A remembered
copy updates the saved output range and uses its recorded bounds to clear stale cells when
fewer rows match.

**Refresh filter output** reapplies remembered criteria from their source range, as
OpenOffice does on demand. Numeric, empty-cell and text copied filters can refresh after an
edit, including when unique rows are requested. Text matching and duplicate checks use the
same displayed values as a manual copy. The edit and refresh share one undo step, and growth
stops at occupied cells outside the saved output.

## Subtotals and outlines

Subtotals can sort a table by up to three fields, with shared or separate calculations at
each level. The grand total uses the first group's calculations. The worksheet operation can
be undone at once. The ODS saves the grouping, calculations, sort direction and case setting
in a native database range and writes row outlines OpenOffice can collapse.

Use **Row outlines** to group selected rows or expand and collapse a saved or newly created
group. Subtotal groups are available immediately after insertion. Ungrouping keeps the rows'
visibility and promotes any nested groups. The changes save back to ODS. An outline can
cross repeat-title rows while preserving their title span. A parent can share its first or
last row with a saved child group.

## Pivot tables

Supported two-axis pivots update values, labels and aggregation in place. One row, one
column and one value field can be reassigned from the saved source fields. An unfiltered
Analyse selection can insert a new native two-axis pivot into a clear range in the current
workbook. The grid and definition undo together. A new report can include a grand total at
the bottom, on the right, or both. The total settings persist as native ODS options and are
used before saving and after reopening.

The new pivot uses its original source, destination and aggregation before and after saving.
Its report can refresh and grow into clear cells in either state. The report resizes when
the additional report cells are clear. Refresh recalculates native row and column grand
totals and preserves any Filter header. A text page field can be added, changed or removed.
Select an individual item or All items and the report resizes to fit.

Saved pivots with two fields on either or both axes can refresh the default layout with
automatic subtotals or multiple saved Sum, Count, Count numbers, Average, Min, Max, Product,
sample or population standard deviation and variance on either outer field. Crossing cells
follow the native function rules. Sample statistical subtotals persist native `#VALUE!`
errors for a single numeric value.

Multi-field reports can add or remove a page field and change its selected item. Saved
reports with one row field, one column field and several value fields can refresh the
measures together with Data down the rows, or across the columns grouped by category or by
measure.

Refresh preserves the saved name order of pivot row and column labels. One-field axes can
refresh a saved ascending or descending order by a measure result. When there are several
measures, each axis uses its saved measure and calculation. Changes to the source values can
reorder either axis, and tied labels remain in name order.

Single-measure reports keep a saved manual sequence for row and column labels, including on
two-level axes. New labels appear after the saved labels in their group, in name order.
OpenOffice confirmed both nested layouts after a browser refresh and ODS save.

Single-measure reports also preserve sorting by measure on nested axes. Each group and its
members reorder by their own measure totals after source edits. Multi-measure reports keep
manual row and column ordering in data-down, category-first and measure-first layouts.

Saved single-axis pivots with one row or column field and one value field also refresh and
grow in place. Change the value field while retaining the saved row and column fields.
Reassign primary fields and add, remove or replace second fields on either axis of a
supported saved layout. Subtotal and grand averages use the source counts, and numeric axis
labels stay numeric.

New reports can [swap their axes](../calc/README.md#rearrange-a-pivot),
choose a different measure, add a second field on either axis and filter by one
or more page fields before their first save. Configure the axes before choosing
the page filter. Changes to totals and fields undo with the report.
[Go to](../calc/README.md#locate-a-pivot-report) selects a report on its
worksheet. On-screen borders and total emphasis do not replace explicit
cell formatting.

[Layout](../calc/README.md#build-a-pivot-hierarchy) adds, removes,
reorders and swaps categories. Checks include four row levels, three
column levels and Data between categories. Each parent can have its own
ordered calculations. At an intersection of explicit subtotals, the
calculation and position must match. With automatic subtotals the other
axis supplies the calculation.

[Measures](../calc/README.md#show-multiple-measures) supports up to eight
field and calculation pairs using eleven methods. The same field may
supply different calculations. A sort by a repeated field uses its first
calculation. [Running totals](../calc/README.md#show-a-pivot-running-total),
[percentages and index](../calc/README.md#show-pivot-percentages-and-indexes)
and [item comparisons](../calc/README.md#compare-pivot-items) use the
displayed category paths. Source rows show records in the selected
group, including for comparisons with another group. They do not list
every record used for a denominator or an earlier period.

[Source filters](../calc/README.md#filter-the-pivot-source) include
text equality, numeric comparisons and AND groups joined by OR.
[Items](../calc/README.md#refresh-hidden-and-collapsed-categories)
can be ordered, hidden or collapsed. Top and Bottom limits retain ties.
The separate page selectors combine with the source filter.
[Reports](../calc/README.md#manage-pivot-reports) offers a way to rename
a report, include more source rows and keep the current output as cells.

The native checks cover specific examples, including recalculation after
edits, ODS metadata and selected screen widths. The complete desktop filter
menu, more complex filter expressions, grouped dates, different locales,
external data sources and every combination of ranking and grouping remain
open. Direct native drill-down API equivalence remains unverified.

## Charts

The four-step Insert chart wizard follows Wayfinder documentation pp. 157–158 and the
specification's chart and selection rules on pp. 12–13. Preview uses the same ODS definition
as insertion and does not add an object. Pick a local range, set row or column orientation
and label switches, change linked ranges and order, then choose titles and other chart
elements.

Apache OpenOffice recognised all nine choices. For a row-based line chart it read the
reordered source ranges, label cells, titles, legend, grid, value labels, linear regressions
and fixed error amounts. It also read a later source edit and a chart without headers,
legend or grid.

The wizard accepts up to 24 series with 500 points each on one sheet. Trendlines and fixed
error bars are creation options for line and column charts. The
[30 December checks](calc-workflows.md#editing-and-chart-follow-up) added
logarithmic, exponential and power curves to linear regression. Individual
bar and column fills, outline colours and widths and category and value
labels are editable. A width of zero removes an outline. The saved point
controls preserve the rest of the series. Nested data point markup and
other chart types still have restrictions.

### Chart types

Column, horizontal bar and line charts can be inserted into the current workbook or exported as
native ODS objects. Linked charts of these three kinds also render at their saved worksheet
positions, including cell and page anchors. They update when source cells change.

Column, horizontal bar and line charts also read their internal ODS data tables. Their
worksheet versions and Charts dialog preserve missing data points.

Create standard and stacked area charts in a workbook or export them as native ODS objects.
The chart editor can switch between those types and existing column, horizontal bar and line
charts. Saved area charts render linked or internal data in place. Stacked plots accumulate
signed values by category, as OpenOffice does.

Insert a single-series pie chart from one category and one value column, or export a single
grouped series as a pie chart. Pie charts use the absolute size of each value, with
OpenOffice’s default counterclockwise order from the top.

Insert a points-only XY scatter chart from an X column and a Y column. The points follow
source edits and save with separate X and Y ranges. OpenOffice reopened and used the X
values with a blank X caption in its embedded chart data table.

Imported single-series XY charts use numeric domains for point positions. Linked or internal
data preserves the saved line setting and the tested diamond and square markers.

Insert a radar chart from a category column and one or more value columns. Radar charts
place categories counterclockwise around the value scale and use their linked or stored
worksheet data. Inserted columns keep the original series linked to their values. Saved
radar charts can display several series at once, preserving each series's line colour and
marker.

Insert candlestick charts from a category column followed by open, low, high and close
columns. The four roles keep their links when a blank column is inserted between the inputs.
Native candlesticks show wicks, candle bodies and their saved gain and loss styles.

### Editing existing charts

Literal chart titles, category and value axis titles, and column, horizontal bar or line
presentation can be edited in place. Linear and logarithmic value axes support fixed minima,
maxima and major intervals, with automatic settings available for each, and can reverse
their value direction. Linked charts can change their data range or use a different name
cell and values range for one series. The chart can add or remove a series and retain its
categories and axes.

## Validation and comments

Whole-number and decimal Stop rules match OpenOffice's direct formula entry behavior.
Imported numeric Warning and Information alerts offer a choice before committing an invalid
direct edit. Numeric rules can be created with Stop, Warning, Information or no alert,
including a saved title and multiline message.

Numeric criteria support between, not between and six comparisons, with literal values or
live cell references as operands. Numeric limits based on supported worksheet formulas with
absolute or sheet-local relative references use the current values. Enter or edit these
limits in the validation dialog using normal formula syntax.

Date and time rules support Stop, Warning and Information alerts with between, not between
and six comparisons against constants, cell references or supported worksheet formulas.
Retyping the stored value checks its current validity limits.

LEN, FIND and SEARCH count UTF-16 units. For example,
`FIND("b";"a𐐀b")` returns 4. U+10400 occupies two positions, and a
base letter plus a combining accent also counts as two. Empty search
text returns `#VALUE!`.

LEFT, RIGHT, MID and REPLACE use the same units. For example, `MID("a𐐀b";2;2)`
returns the complete supplementary character. Cutting through the middle
of the pair produces the replacement character U+FFFD for the isolated
unit. This keeps the result valid for UTF-8 and XML. It cannot preserve
an isolated surrogate as a distinct string value. Cursor movement needs
a separate comparison.

Text length rules support the same alerts, comparisons and ranges. They count UTF-16 code
units, as OpenOffice does for supplementary characters and combining marks. Numeric limits
keep their saved coordinates after inserting rows or columns, including when the rule itself
moves with a cell.

Absolute-range lists can be opened or created with Stop, Warning or Information alerts.
Direct edits check the live worksheet values and confirm advisory exceptions before storing
them. Fixed lists offer the same alerts and match typed text without regard to case. Numeric
entries match by value, so `04` can satisfy an allowed entry of `4`. Numeric rules can be
opened or created with absolute cell references for their minimum and maximum.

Mark invalid data checks numeric, date, time, text-length and list rules. It covers
recalculated values, blanks where a value is required, and live values in absolute-range
lists, including lists on another sheet.

Same-sheet lists can also use relative row or column addresses. The saved base cell fixes
the origin, and each validated cell checks its own shifted range. List rules can use an
existing workbook name for a single-sheet range and check the live values at that name's
current address.

Validation rules can require a value. The editor preserves the saved allowance for empty
cells and marks empty required cells as invalid. The validation editor keeps the saved
choice-list setting for hidden, source order or ascending order. The cell editor and formula
bar show up to 500 suggestions from a live range and validate against the full range.

The comment editor shows saved attribution and preserves the author, date, visibility and
placement when the text is edited. Repeated spaces and paragraphs survive the ODS round
trip.

[Validation previews](../calc/README.md#paste-into-validated-cells)
check the proposed block before writing, including recalculated values,
live bounds and list entries. A regular worksheet copy preserves translated
formulas. Copying a filtered block into validated cells skips filtered
rows before checking the values. For [filtered destinations](../calc/README.md#paste-into-filtered-rows)
select enough visible rows for whole blocks. Cut and Paste Special
check the proposed values before writing. A cut requires an unfiltered
source and one complete visible destination block. A range that would
span hidden rows prevents the move. Skipped blanks in Paste Special do
not cause validation alerts. The [value picker](../calc/README.md#choose-an-allowed-value)
searches beyond the 500 inline suggestions. It displays 500 matches per page
and requests a narrower search above 10,000 results. Formula-like labels
remain text. The visibility settings for selection guidance and error
alerts are independent.

An omitted validation alert now remains empty after an ODS round trip.
The review uses the rule as its reason. A literal message stays literal,
including a message matching earlier default wording. Existing documents
with that message cannot identify who supplied it.

In OpenOffice 4.1.17 a custom predicate loaded as Any. We also assigned
a CUSTOM rule through the native controller, saved in that application
and reopened there. It again returned Any. This limits native enforcement
even when direct predicate calculations match. Use a supported numeric or
list rule for native enforcement when it expresses the required condition.

[Review invalid data](../calc/README.md#review-invalid-data) checks a
visible range of up to 100,000 cells and can export a separate ODS. Empty
required cells are included and checks that could not run are counted
separately. Fill, drag and replacement previews check supported rules
before writing. The native checks cover the saved rules, values and
calculations. Matching every desktop paste interaction remains unverified.

Simple numeric comparisons, comparisons on text length and lists of text
equalities have explicit conversion options in the validation editor.
Review each proposed rule. Other custom formulas can still reopen as Any
in OpenOffice 4.1.17.

## Browser performance

Chromium on a two-vCPU Ubuntu VM opened the formatting-heavy OpenOffice fixture
`complex_19s.ods` in 2.54 s, down from 3.83 s after reducing display XML from 23.2 million
to 4.4 million characters. The longest measured frame interval fell from 1,600 ms to 317 ms
after compaction, then to 100 ms in two runs after yielding between layout batches.

The 300,000-order demo built in 3.09 s and an edit recalculated in 0.40 s. The browser
harness exercised a full-height demo through row 1,048,576 in 20.95 s, with a 2.44 s edit
and a 17 ms maximum edit frame interval.

In two runs per build on the same styled workbook, the browser's sampled proportional memory
increase divided by populated cells fell from about 1,050 to 475–481 bytes per cell. This
includes workbook opening and rendering. The XML parser still runs synchronously, taking 109
ms on the sampled file.

The following runs used the same Ubuntu VM. Timings are in seconds except
for the maximum frame interval during the full-height edit. A dash indicates
that this measurement was absent from the record.

| Run | Styled workbook | 300,000 orders | Full-height build | Edit | Maximum frame interval |
| --- | ---: | ---: | ---: | ---: | ---: |
| After layout changes | 2.54 | 3.09 | 20.95 | 2.44 | 17 ms |
| Repeat | 2.53 | 3.32 | 19.17 | 2.36 | 17 ms |
| Wider array functions | 2.49 | 3.04 | 19.71 | 2.41 | 17 ms |
| Embedded number formats | 2.46 | 2.99 | 18.81 | 2.34 | 17 ms |
| `a317031` | 2.50 | 3.04 | 18.91 | 2.35 | 17 ms |
| Saved wrapping | 2.49 | — | 18.79 | 2.31 | 17 ms |
| `a03d7e6` | 2.48 | 3.04 | 18.78 | 2.31 | 17 ms |
| [PR #150 milestone](../ROADMAP.md#calc-milestone-verification) | — | — | 18.58 | 2.27 | 17 ms |

The maximum measured frame interval while opening the styled workbook
was 100 ms for the repeat and embedded-number-format builds, and 83 ms
for `a317031` and `a03d7e6`. In the latter run a 300,000-order edit took 405 ms.

Offline Chromium exercised file input, download and reopen. Headed Chromium
on Ubuntu also used the operating system’s Open and Save dialogs.
OpenOffice 4.1.17 reopened the edited file and recalculated the seven
demonstration checks without errors. Browser coverage beyond these
specific runs remains open.
