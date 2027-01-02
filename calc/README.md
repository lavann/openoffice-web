# Hart Office Calc

[Open Calc](https://office.harten.io/apps/calc/) · [Hart Office](../README.md) · [Compatibility](../docs/calc-compatibility.md) · [Roadmap](../ROADMAP.md)

Calc reads, recalculates and saves OpenDocument spreadsheets in your browser.
Choose **Open** for an ODS file. You can also open a supported XLSX workbook and
save a separate ODS copy. See [Excel import](../ROADMAP.md#excel-import) for what
carries over. Encrypted documents are refused.

## Create and use a spreadsheet template

Choose **Workbook → Template** to download the current workbook as an
OpenDocument spreadsheet template (.ots). It includes the current data.
Remove example data or private information first if you intend to share it.
The active workbook and its Save destination stay the same.

Open a local .ots file with **Open** to work on a copy. **Save** writes
a separate .ods document, including the correct document type in the
package and manifest. Use Template to export another .ots copy. There
is no managed template library.

To revise the template itself, choose **Edit template** and select
an OTS file. **Save OTS** and **Save as** now write templates. The
first save requests a file destination or downloads a new copy. Reload
retains template mode. Ordinary **Open**, New and recovery use spreadsheet
mode. Local recovery snapshots remain ODS workbooks.

While editing a template, choose **Download ODS** to make a separate
workbook with the current data and formulas. The download leaves the
template open and keeps its edits, history and Save destination. Check
the contents before sharing. Save the template separately to keep edits.

## Close the current workbook

Choose **File → Close**. **Keep open** is selected by default. If
your browser supports direct file saving, **Save and close** closes the
workbook only after a successful write. With **Download a copy**, check
the download before choosing **Discard changes and close**.

Closing opens an empty workbook in the same tab and clears its undo
history. Previously saved files and local recovery copies remain available.

## Reload a local workbook

Choose **File → Reload** to discard unsaved changes and return
to the opened file. Cancel keeps the workbook and its history. Reload
clears undo and redo after a successful open.

If Calc saved directly to a file, Reload reads that file again.
If Calc sent a file to Downloads, it uses the last downloaded copy held
by this tab. It cannot read later changes to that download. Open the
file again to use a different copy. A new workbook, demo or text import
needs an ODS save before Reload becomes available.

## Edit document properties

Choose **Workbook → Properties** to add a title, subject, keywords
and comments. Put each keyword on its own line. Clear a field to remove
it. **Apply** changes these fields together, so one undo restores them.
The title is separate from the file name. The properties are visible
to anyone who receives the ODS file or template.

Creator details and other custom fields stay in the original document.
If the metadata contains unsupported markup or duplicate descriptive
fields, the editor is disabled to avoid losing those details.

## Check formula results when opening and saving

Calc compares supported local formulas with the results stored in an ODS
file. A difference on opening can mean the original file has an old
answer. Check the formula and its inputs before saving. A normal save
updates stale numeric, text and Boolean results that Calc can compare,
even if you did not edit their cells. It keeps the formulas.

If Calc detects differences, choose **Workbook → Review results**.
The report shows the saved and recalculated values from when the file
opened. A later edit does not rewrite this record. It shows up to
200 differences on visible, unprotected worksheets. Text longer than
256 characters is shortened in the report.

If you have checked the inputs and want to replace an old value with
a newly calculated error, choose **Recalculate all** and then save a
copy. Reopen the copy to check the results. This also recalculates
time-dependent formulas.

This automatic comparison excludes changing values, unsupported formulas,
external caches and their dependants. An evaluation failure alone does
not replace a stored answer. In manual mode, press **F9** to include
pending edits before saving.

## Recalculate formulas manually

Choose **Workbook → Options → Recalculate formulas** and select
**Manually with F9**. After an input changes, a status message reminds
you that the displayed formula results may be out of date. Press **F9**
to update pending formulas, or **Ctrl+Shift+F9** to recalculate everything.
Switch back to automatic calculation to update results after every edit.

Save as ODS to keep this choice. Press F9 before saving if other readers
need current cached values. Opening a workbook still recalculates formulas.
Calculation settings, some structural changes and automatic filter outputs
can also trigger a refresh in manual mode.

## Calculate circular references

Choose **Workbook → Options** beside **Recalculate all**. Turn on
**Calculate circular references** to repeat a calculation until the result
settles. Set the maximum steps (1 to 10,000) and a non-negative minimum
change. Choose **Apply and recalculate**. Undo and redo include this
workbook setting. Save as ODS to keep it.

Try `=(B1+10)/2` in A1 and `=A1/2` in B1. With iteration off you see
`Err:522`. With 200 steps and a minimum change of 0.000000001, the cells
approach 6.667 and 3.333. Some circular calculations never converge.

## Match text in formulas

Open **Workbook → Options → Text comparisons and search**. Choose
**Ignore case** for `=A1=A2` to treat Red and red as equal. `EXACT`
always checks case. Search criteria in `COUNTIF` and `SUMIF` ignore case
independently of this option.

With Red, red and Redwood in A1:A3, `=COUNTIF(A1:A3;"red")` returns 2
for **Match the whole cell** and 3 for **Match part of a cell**. Choose
**Plain text** to look for a literal pattern like `red.*`. Use **Regular
expressions** to match text patterns. ODS saves the workbook choices.

## Workbook calculation

When a workbook contains BESSELK, ODDFPRICE, ODDFYIELD or a one-input
TABLE formula on its first sheet, open
**Compatibility → Calculation** to choose how the workbook recalculates.
The button shows **OpenOffice 4.1.17** when that setting is active.

- **Hart Office** is the default for new documents. It uses higher precision for
  BESSELK and computes the cash flows for bonds with irregular first coupons.
- **OpenOffice 4.1.17** reproduces the older BESSELK approximation and the
  native `#VALUE!` result for valid ODDFPRICE and ODDFYIELD calls. Other
  formulas can depend on these results. This setting is selected when the
  ODS generator identifies that exact version, unless a saved choice overrides it.

On the first worksheet, the OpenOffice profile also reproduces Err:504
for a one-input TABLE model whose aggregate uses a multi-cell range
including A1. A direct A1 reference, a range on a later sheet, and
a table with two inputs do not trigger this additional rule.

Changing the setting recalculates the workbook. Undo and redo also restore
the setting. Ordinary Save keeps the formulas and stores a changed setting
in ODS document metadata. The separate [OpenOffice copy](#openoffice-copy)
uses Hart Office's numerical results in either mode.

## OpenOffice copy

When a workbook uses BESSELK, ODDFPRICE or ODDFYIELD, choose **Compatibility → OpenOffice copy**.
The download contains live formulas on a separate HartCalculations sheet.
Keep that sheet in the copy. Your editing session and ordinary Save retain
the original functions. The copy uses a numerical integral for arguments
from 0.000001 to 100 and integer orders 0 to 50. Other inputs fall back
to the receiving application's BESSELK.

For irregular first coupons, each copy builds a referenced payment schedule.
The price uses present value and accrued interest. The yield uses a bounded
search over discount factors. Both update when you edit the original input
cells. Keep the working ODS for editing the original function expressions.

Export checks the converted results before downloading. It refuses
unstable inputs, protected or array destinations, workbooks using SHEETS()
without a reference, and more than 200 converted calls.

## Hidden Excel sheets

Hidden worksheets stay out of the tab strip. Their values remain available
to formulas. Use **Sheets** to show one, or Undo to reverse the decision.
Excel copies preserve the hidden state even with **Values only**.

An Excel **very hidden** sheet opens as a hidden tab that you can show in
Calc. An Excel download from this session keeps the original distinction
while the sheet is hidden. Saving to ODS and reopening keeps only ordinary
hidden tabs. Hiding sheets does not restrict access to their data. A file
with no visible worksheet cannot be opened.

OpenOffice 4.1.17 showed a hidden first tab in the XLSX comparison,
even with the second tab selected. It kept a later tab hidden and
respected the first tab’s visibility in ODS. Choose ODS for that workflow.

## Blank rows below the data

Use the address box to select rows beyond the last populated cell, for
example **A100:A120**. Choose **Row height**, **Hide rows** or **Show rows**.
The layout survives saving and reopening. A repeated empty row in the
ODS file covers the gap without creating placeholder values. Keep at
least one row visible.

## Excel row layout

Both Excel download modes preserve explicit row heights and hidden rows,
including empty rows and rows on inactive worksheets. Rows hidden by
filters or outlines become hidden rows in the copy. Use **Show rows** to
reveal them. The filter and outline controls remain in the ODS original.
Heights are capped at 409 points. The download supports up to two million
explicitly sized or hidden rows across the workbook within the XML limits.

## Excel print areas

Rectangular print ranges travel with each worksheet. Choose **Print**
and **Edit ranges** to inspect or reorder them before exporting. Excel
copies store those ranges as worksheet print areas, including when
you choose **Values only**. Up to 256 local rectangles are supported
per sheet. Whole-column references and dynamic names are outside this
import path. Check the preview after converting a workbook.

## Excel print headings

Repeated rows and columns on each worksheet travel with your Excel copy.
Use **Print → Repeat headings** to change them. For example, repeat the
first row and column A on each printed page. A single contiguous band
per axis is supported. Headings are separate from the print area and
frozen panes.

## Excel page breaks

**Print → Page breaks** lets you insert and remove manual breaks before
the current row or column. Full-width row breaks and full-height column
breaks travel with the Excel copy. Automatic breaks and breaks across
part of a sheet are outside this workflow. The copy supports up to
1,026 manual breaks per axis on each worksheet.

## Excel paper settings

Set **Print → Page setup** on each sheet. Excel copies keep A4, Letter
or Legal, portrait or landscape, four margins to the nearest tenth of a
millimetre, print order and 10–400% scaling. Check the settings again
when changing printers. Unsupported paper sizes and printer-specific
options are skipped.

**Fit width or height** sets a page limit on either axis or both.
Leave a box empty to keep that direction automatic. Each limit can
be 1–1,000 pages. A single maximum for the entire sheet cannot be
expressed as separate limits and reverts to 100% in an Excel copy.

## Excel headers and footers

Use **Print → Headers and footers** to edit the left, centre and right
areas. Select **Include printed headers and footers** for each Excel
copy that needs them. Check the content on hidden sheets before sharing.
Plain text, sheet names, page numbers and total pages transfer. Keep
each line within 255 characters including Excel field and position codes.
If a line is too long, shorten it or leave this option off.

Different first or even pages, font and picture codes, printer offsets,
multiline text and other fields are outside this conversion. Check the
original before converting complex printed layouts. Header and footer
distances are estimated from the page margins.

## Excel structure protection

Choose **Sheets → Protect structure** to prevent accidental changes to
tabs while allowing normal cell edits. This passwordless setting travels
with the XLSX and ODS copies. It is an editing guard. Anyone who can
open the file can remove it. Workbooks with password-bound structure
protection or unsupported locks must stay in the original application.
OpenOffice 4.1.17 read the passwordless lock in ODS and ignored it in both
tested Excel encodings. Use ODS to retain this guard in OpenOffice.

## Excel sheet protection

Choose **Sheets → Protect sheet** to guard a whole worksheet against
accidental edits. Other sheets stay editable. Excel and ODS copies keep
this setting. Anyone who can open the file can remove this simple lock.
On import, explicitly unlocked Excel input cells remain editable on an
otherwise protected sheet. Tab moves between inputs, including formatted
blanks. Saving as ODS and downloading an Excel copy both preserve
the input areas of a protected worksheet. An Excel copy can contain
up to 100,000 such cells across the workbook. Protection is a guard
against accidental changes. It does not encrypt or conceal content.

Keep password-bound protection, formula-hiding styles, inherited row
and column permissions and special range permissions in the original
application. The reader requires an explicit cell format with protection
applied. It accepts up to 100,000 unlocked cells per sheet.

## Excel results

When manual calculation has pending changes, choose **Update results**
in the Excel dialog before downloading. This updates the workbook and
keeps manual mode and your export choices in place. It applies to both
formula copies and values-only copies, where the recipient cannot
recalculate an old result. Cancel to keep working without recalculation.

## Excel export choices

**Excel** downloads a separate workbook. Hidden sheets and filtered rows
can still contain data. Review them before sharing. Every new export
starts with the four checkboxes clear. Under **Optional content**, choose
validation, notes with authors or printed headers and footers. Under
**Formulas**, choose **Values only** for a snapshot. Expand **Which
features transfer?** for file limitations.

## Rapid formatting

Use **Ctrl+B**, **Ctrl+I** and **Ctrl+U** in succession to combine bold,
italic and underline. Each action uses the selection at the time you
pressed the key. Undo and redo step through the individual changes.
Save and Excel export wait for queued formatting to finish.

## Workbook links

Select a cell and choose **Link** or press **Ctrl+K** in the grid.
Enter a destination such as `D7`, `Sheet2.A1:B3` or a named range.
For spaces or punctuation, enclose the sheet title in single quotes.
Add the text to display and choose **Insert link**. Reopen the dialog
to change the text or choose **Go to destination**.

Select a linked cell to reveal **Follow link** beside the formula bar.
It shows the target address and works in a read-only document. Missing
or hidden destinations have no direct action.

To remove a link, select the linked cell, open **Link** and choose
**Keep text only**. Calc keeps the saved label as literal text even
if it looks like a number or a formula. Undo restores the link.

The link uses a literal HYPERLINK formula with a destination inside
this workbook. Check the address after moving or renaming a target.
Protected and read-only cells permit navigation only. The dialog does
not open web pages, other files or calculated link destinations.

## What-if tables

Select a column of numeric values such as E2:E4 and choose **What-if
table**. Enter the cell containing your model formula and the input cell
it uses. Preview the results and choose **Insert formulas**. Calc writes
beside the trial values. A horizontal series puts results below it.
Use up to 1,000 visible, empty result cells without merges or validation
rules. Undo removes the complete table. The preview leaves the input
cell and undo history unchanged.

To try several formulas against the same input, enter a row of formula
cells such as C1:D1 for a vertical series. For a horizontal series,
choose a column of formulas. The preview labels each result column with
its source address. A two-input grid uses one formula.

To compare two inputs, put the first series in E2:E4 and the second in
F1:H1. Leave F2:H4 empty. Enter the first input and E2:E4, tick
**Compare a second input** and enter the second input and F1:H1.
Preview shows the combinations with each trial value as a heading.
Changing a heading or the model updates the linked results.

Use `=TABLE(C1;A1;E2)` to try the value in E2 instead of A1 in the
formula at C1. For two inputs, use `=TABLE(C1;A1;E2;B1;F1)`.
The original model stays intact. Changes to the input series or the
model recalculate the results. ODS stores these formulas as
`MULTIPLE.OPERATIONS`. Choose **Values only** to send a result to Excel.

Use one worksheet and a model with cell references and arithmetic.
The model can use intermediate scalar calculations. For example, a
total can depend on a subtotal and a tax calculation. SUM, PRODUCT,
AVERAGE, MIN, MAX, ABS, ROUND and IF can use these inputs. SUM, PRODUCT,
AVERAGE, MIN and MAX can also take ranges of up to 256 cells each.
Keep the changing input outside a range. For example, with A1 as the
input, use `A1+SUM(A2:A3)`. OpenOffice 4.1.17 returns Err:504 for a
trial against `SUM(A1:A3)`.
OpenOffice also returned Err:504 for `SUM(A1:A2)*B1` when varying B1,
even with a name for the fixed range. Use the [calculation profile](#workbook-calculation)
to compare that behaviour with the Hart Office result.
In native comparisons, putting the fixed range below that input or
listing its cells separately avoided the error.
The dialog accepts workbook names on this sheet and inserts their
current addresses. Names in the model formula remain live. Deep or
highly repetitive formulas, other functions, multi-sheet ranges
and nested tables are outside this implementation. Check the model
if a formula returns a parameter error.

## Formatted values

Select a numeric cell or press **Ctrl+Alt+I** for **Cell details**.
The grid announces one amount using the saved number format. For
example, a price displayed as $625.125 no longer has a second, rounded
amount in front of it. **Cell details** separates **Formatted value**
from **Stored number** when they differ. The formula is still available.
Temporary overlays
and conditional styles can differ from the saved base format.

## Excel number formats

**Cells → Category** lets you choose a fixed number of decimal places
for numbers, grouped numbers and percentages. Excel copies preserve
these formats without rounding the stored value. For example, 0.125
can appear as 12.5%. Readers can use local decimal and grouping separators.
Complex multi-section formats, scale factors and embedded labels are
outside this conversion.

**Cells → Currency** keeps a leading £, $, € or ¥ symbol with the
chosen precision and grouping. It changes how an amount is displayed.
No exchange rate is applied. Accounting layouts and regional variants
with trailing symbols need a separate check.

## Excel cell formatting

Excel copies keep font names, point sizes, bold, italic, single and double
underlines, strikeout, RGB text colours
and solid backgrounds on populated cells, including
formulas and their values-only copies. Calc uses the saved base style.
Explicitly formatted empty cells stay empty. For example, a highlighted
input box can be filled later without changing the count of non-empty
cells. The export checks up to one million saved style positions and
one million populated or newly formatted positions. Whole-row and
whole-column default formatting of blanks, conditional highlighting,
theme colours and gradients are outside this conversion. Keep the ODS
for those details.
The copy uses the first font family. The reader may substitute a font
that is missing on the destination device.
Accounting underlines and different formatting within one cell are omitted.

Solid and double borders transfer separately on each side. Solid lines
use the nearest thin, medium or thick Excel width. Missing RGB colours
use black. Diagonal, dashed and theme-specific lines are not reproduced.
OpenOffice measured a thin Excel edge as 0.35 mm and the corresponding
ODS edge as 0.26 mm, with matching colour and placement.

Horizontal and vertical alignment, wrap and shrink-to-fit settings
also transfer. Excel supports up to 90° of rotation in either direction.
An angle such as 330° becomes −30°. Text at angles strictly between
90° and 270° is exported without rotation.

## Excel column layout

Excel copies include saved and edited widths, including empty columns
on sheets you have not visited. A hidden column keeps its width for
when you show it again. **Values only** also keeps the column layout.
The conversion uses the Excel copy's Normal font and rounds to pixels.
Excel widths are capped at 255 character units. Another application
can measure a different width if it substitutes a font.

## Excel validation

In **Workbook → Excel**, select **Include validation** to carry over
whole-number, decimal, text-length and simple drop-down rules with fixed
limits. The copy includes supported input prompts, error alerts and blank
settings. This works with **Values only** and independently of cell notes.

If any rule cannot be translated, the download stops. Check the rule
or clear the option to omit all validation from the copy. Unsorted
literal lists must fit in 255 characters and cannot contain a comma,
blank item or line break. Each sheet supports 100,000 validated cells.

### Date and time validation in Excel

**Include validation** also exports fixed date and time comparisons.
Dates and times entered in the validation dialog remain calendar and
clock expressions in Excel. A numeric date limit is adjusted for the
working file's calendar origin. Times stay fractions of a day.

### Excel drop-down sources

With **Include validation**, a drop-down can use an absolute range
on its own worksheet or an existing workbook name. Use a single row
or column of values. Changes inside that range update the available
choices. For a source on another sheet, define a workbook name for it.
Relative or sorted sources are outside this export path. Save and reopen
the ODS first if rows or columns have moved.

### Custom Excel validation

Choose **Include validation** to export a supported custom formula such
as `=B1>$A1`. Calc translates relative references for the first address
in each Excel rule group. The rule can refer to cells on the same sheet
and supported workbook names. It must be non-volatile and fit within 255
characters after translation. Structural edits can require an ODS save
and reopen first.

Excel custom validation formulas that the local engine can translate
also open as Calc rules. Keep the original workbook to preserve any
unsupported formulas and external links.

In the [OpenOffice comparison](../docs/calc-compatibility.md#validation-and-comments),
OpenOffice 4.1.17 read a custom rule from XLSX but reported **Any**
after saving to ODS, even when it wrote the ODS itself. Keep the Excel
source and check the rule before relying on it in another application.

## Excel notes

In **Workbook → Excel**, select **Include cell notes and author names**
to export ordinary comments as classic Excel notes. Check the choice
each time. This includes notes on hidden sheets and on otherwise empty
cells. **Values only** has a separate setting and still permits notes.
Leave the option off to omit both note text and author names.

The copy retains plain text and available authors. Rich formatting,
threaded comments, change-review comments and note geometry are outside
this workflow. Repeated notes and exceptionally large note collections
can require saving as ODS instead.

OpenOffice 4.1.17 read the Excel note text and positions but returned
empty authors in our comparison. The authors are still in the XLSX
package and reappear in Hart Office. Keep the ODS copy if you need
author names in OpenOffice.

## Download an Excel copy

Choose **Workbook → Excel…** to download an XLSX file without changing
the current ODS document. The copy includes numeric and text cells,
basic dates, times and percentages, supported formulas and cross-sheet
references, named ranges, merges and saved pane splits. Choose **Values
only** to export calculated results when a formula cannot be translated.

Keep the ODS original for rich styles, drawings, charts, rich comments, filters,
review history, complex validation and other advanced features. Export is limited
to one million populated cells, 255 worksheets, 128 MiB per sheet and
160 MiB of worksheet XML. Protected and scenario sheets require ODS.
An XLSX file opened here still becomes a separate ODS working copy.

## Convert character width

Select text cells and choose **Cells → Case**. Use **Full-width characters**
to convert `Abc 123 ｶﾞﾊﾟ` to `Ａｂｃ　１２３　ガパ`. Choose **Half-width
characters** for the reverse conversion. Check the preview first.
Numbers stored as numbers and formula cells stay unchanged.

The conversion covers ASCII letters, digits, spaces, paired punctuation,
common currency symbols and Japanese katakana. Other scripts and unmatched
characters can remain unchanged. Full-width mode keeps the plain hyphen.

## Convert hiragana and katakana

Select text cells and choose **Cells → Case → Hiragana** or **Katakana**.
For example, **ネコといぬ** becomes **ねこといぬ** or **ネコトイヌ**.
Check the preview before applying. Half-width kana and unpaired characters
are left unchanged. This changes the script of paired letters without
translating the words. Numbers and formulas are preserved.

## Change text case

Select cells and choose **Data → Case…**. Preview uppercase, lowercase,
toggle case, **Capitalize Every Word** or **Sentence case**, then
choose **Change case**. Only literal text changes.
The selection includes hidden rows. Text beginning with an equals sign
stays text. Existing formula results recalculate. One Undo restores the
previous wording.

The conversion uses Unicode casing rules without a language preference.
Apostrophes inside words stay together. Hyphens separate words.
Abbreviations, punctuation and language-specific exceptions can differ. Use an unprotected sheet and up
to 100,000 changed cells. A Stop validation failure cancels the batch.

## Split text into columns

Select one column of text. Choose **Data → Split…** and pick a comma,
semicolon, tab or pipe. Check the preview and choose **Split text**.
The first field replaces the original text. The other fields go into
empty cells on its right. Use **Text only** to keep all fields as text.
Otherwise, simple unquoted decimal numbers become numbers. Leading zeros,
quoted fields and text beginning with an equals sign stay literal.

Use unmerged, unfiltered text cells on an unprotected sheet. Up to
100,000 result cells and 8 MiB of source text are supported. Embedded
line breaks or tabs within fields are refused. One Undo restores the
original column.

### Fixed width

Choose **Fixed width**, then enter the character positions where each
field ends, separated by commas. For **3, 6**, the code **NYC00127**
becomes **NYC**, **001** and **27**. The last field takes the remainder.
Positions count Unicode code points, including spaces. Quotation marks
are ordinary characters in this mode. Short rows leave empty cells.
Switch back and forth between separators and fixed width to compare
previews before applying.

### Choose field types

Use the selector above any preview field. **Default** follows the overall
column type. **Auto** detects ordinary numbers and **Text** keeps the
original characters. **Skip** leaves out the field and closes the gap.
The first kept field replaces the source. With more than twelve fields,
use **Next fields** to reach the others. Each separator and the fixed-width
view remember their own choices until the dialog closes.

## Import a CSV or TSV file

Choose **Open** and select a CSV, TSV or delimited TXT file. Check the field
preview, encoding, separator and starting row. Choose **Text** for identifiers
or **Skip** to omit a column. Auto converts unquoted plain numbers while
keeping padded identifiers and long digit strings as text. Formula-like fields
stay literal. Save creates an ODS copy.

The preview shows eight records. The first twelve columns have individual type
controls and the rest use Auto. The current import limit is 32 MiB, two million
fields and the spreadsheet grid limits. Fixed-width records and custom date
conventions remain open.

## Try a workbook

Choose **Demo**, select an order count and press **Build**. Use the toolbar
arrows to reach groups on narrower screens. Edit a quantity and watch the
dependent formulas recalculate. Select the orders and choose **Analyse** to
group by **Band** and sum **Line total**.

Alternatively, start with **New** and paste this tab-separated example into A1.

```text
Quarter	Target	Sales	Variance
Q1	1600	1820	=C2-B2
Q2	1900	1680	=C3-B3
Q3	2100	2440	=C4-B4
Q4	2500	2760	=C5-B5
Year	=SUM(B2:B5)	=SUM(C2:C5)	=SUM(D2:D5)
```

Sales total £8,700 against a target of £8,100. Change C3 to `2000`. The Q2
variance should turn positive at £100 and the year’s variance should rise to
£920. Undo the edit to restore the example. The steps below add the presentation.

![Quarterly sales with a negative second quarter and a £600 annual variance](../docs/screenshots/calc.png)

## Engineering calculations

Use `=MROUND(17;5)` for the nearest multiple (15) or `=QUOTIENT(17;5)`
for the integer quotient (3). DELTA returns 1 for equality and GESTEP
returns 1 at or above the threshold. FACTDOUBLE multiplies alternate
integers down to 1 or 2. SQRTPI returns the square root of its argument
multiplied by π inside the root.

## Convert number bases

Use `=BASE(45745;36)` to get the text ZAP or `=DECIMAL("ZAP";36)` to
convert it back. These functions support bases 2 through 36. For signed
conversions use BIN2DEC, BIN2HEX, BIN2OCT, DEC2BIN, DEC2HEX, DEC2OCT,
HEX2BIN, HEX2DEC, HEX2OCT, OCT2BIN, OCT2DEC and OCT2HEX. For example,
`=HEX2DEC("FFFFFFFFFF")` returns −1. Keep leading zeros by quoting
the digits or specifying the output width, as in `=DEC2BIN(7;6)`.

## Comments after inserting rows or columns

When you insert a row or column, a new empty cell starts without a
comment. The neighbouring comments move with their cells. Add a new
comment in the gap without changing a neighbour. Undo and Redo restore
the same comment positions you will see after saving and reopening.

## Validation on inserted lines

An inserted row inherits the validity rules immediately above it. An inserted
column inherits those on its left. When inserting above row 1, the first
row supplies the rules. A new first column starts without a rule.
A new rule on an inserted cell takes precedence. Undo and Redo
restore the inherited settings. The editor refuses a single operation creating
more than 100,000 copies of rules authored in this session.

## Comments at the sheet boundary

A note on an empty cell still counts at the edge of the worksheet. If
inserting rows or columns would push the note past the last available
position, Calc leaves the worksheet and undo history unchanged. Move or
remove that comment first. This check also applies after shifting cells.

## Before inserting or deleting rows and columns

If Calc cannot safely update a formula, it names the first affected cell
and leaves the workbook unchanged. This includes formulas on other sheets.
Correct the formula first, or remove it if you no longer need it. A deletion
can still proceed when it removes every unreadable formula. Other safety
checks still apply. You can save unrelated cell edits without moving rows
or columns.

## Move comments with shifted cells

When you use **Rows → Shift cells**, comments follow the moved cells, including
notes on otherwise empty cells. Deleting a cell deletes its comment. Undo
restores both. Saved authors and dates are retained. A worksheet with a
comment in a repeated row or column template still requires whole-line edits.

## Move validation with shifted cells

A validity rule follows the cell, even for a blank input. A gap inserted
down inherits the rule above, or the first row at the top. A gap inserted
to the right inherits the rule on its left. In the first column that gap
starts without a rule. An edit affecting more than 100,000 bindings is
refused. An absolute list range follows shifts that contain its entire width
or height. Inserting inside the source extends the choices. If you
remove the entire source, choose another range before entering a value.
Formula-based limits and relative lists need separate checks.

## Shift a small block on a large sheet

When you insert cells down, only the selected columns count toward
the move limit. When you insert right, only the selected rows count.
A distant value elsewhere can stay at the last row or column without
blocking the edit. Values in the path still have to fit on the sheet.
The 100,000-cell limit applies to the affected rectangle, including gaps.

## Cut and move array formulas

Select the whole array, press **Ctrl+X**, select a blank destination
and press **Ctrl+V**. You can switch sheets between those steps.
The array keeps its input references and any formulas that use the moved
results follow it. Pick a destination that does not overlap an array.

## Copy array formulas

Select a complete array, press **Ctrl+C**, select the destination
and press **Ctrl+V**. Relative references adjust to the new position.
For a 2 × 2 array, select an empty 2 × 4 destination to paste two
independent blocks. Edit an input to check which result changes.

## Delete complete array formulas

Select every row or column occupied by the array and use **− Row**
or **− Column**. To remove only its cells, select the entire block
and choose **Shift cells** to move neighbouring cells up or left.
A formula that points only to deleted cells shows `#REF!`.
**Undo** restores the array, its linked formulas and the cells that moved.

## Move named ranges with Cut

If you cut a block that contains a whole workbook name, the name
follows the data. Formulas that refer to the name recalculate when the
new cells change. A larger named range that only partly overlaps the cut
keeps its old coordinates. Moving a blank named block works too.

## Cut cells with comments

Use **Ctrl+X** on a rectangle and **Ctrl+V** at its destination.
Comments travel with their cells, including notes attached to blank
cells. A blank source without a comment clears a previous destination
comment. Undo restores the previous contents and comments together.

## Copy comments with cells

Use **Ctrl+C** and **Ctrl+V** to copy a rectangle with its comments.
You can include blank cells or select an exact multiple of the source
to make several copies. An empty source without a comment clears an old
comment at the matching destination. Edit any copied comment independently.

## Keep dropdowns linked after Cut

Cut an entire list source with **Ctrl+X** and paste it at its new
location. A range dropdown that referred to A1:A3 now points at B4:B6
if you pasted at B4. The rule can be on another sheet or inside the
moved selection. Copying a list or moving only part of it leaves the
original address in place.

## Move dropdown sources into filtered rows

Select a destination with the same number of visible rows as the source.
If each dropdown list fits a continuous run of cells, the lists follow
the visible rows. If a hidden row would divide a list, the move stops
before any values change. Choose a continuous destination instead.

## Worksheet scrollbars

Choose **View → Worksheet scrollbars** and select both, either axis,
or neither. Use the arrow keys or enter a cell address to move beyond
the visible cells. Scrollbar visibility affects only the current view.
Opening a different document or reopening the file restores both bars.

## Show or hide sheet tabs

In **View**, clear **Show sheet tabs** to hide the row of tabs.
The sheets and data stay in the workbook. Press **Ctrl+Page Up** or
**Ctrl+Page Down** to move between them. Choose **Show tabs** next
to the current sheet name to restore the tabs, even if the status bar
is hidden. The setting is saved with ODS files. Revealing tabs in
read-only mode changes only the current view.

## Choose the grid line colour

Open **View**, turn on **Show gridlines**, choose **Grid line colour**
and select **Apply**. Hiding gridlines keeps the colour for the next
time you show them. **Default** clears your choice. The colour is saved
in the ODS view settings and changes with Undo and Redo. It does not
add borders to cells or change what prints.

## Choose toolbar groups

Use **View → Toolbar groups** to clear the groups you rarely use,
then press **Apply**. **Show all groups** followed by **Apply** restores
them. Some groups only appear when a relevant document or selection
is active. File and Workbook stay available for keyboard access, saving
and recovery. This choice lasts for this tab and leaves the file unchanged.

## Work in full screen

Choose **View → Full screen** to hide the toolbar. Use the **Exit full
screen** button beside the sheet tabs or press Esc to restore it. From
the grid, Ctrl+Shift+J also toggles this view in browsers that pass the
shortcut through. The browser controls availability. Full screen does
not change the workbook or its print layout.

## Find a worksheet or range

Press **F5** from the grid or choose **Sheets → Navigator**. Search for a
worksheet, workbook range name, database range, comment or saved print range. Press Down to focus
the list, then Enter to go to that item. The grid receives focus and
range targets are selected. Navigating clears a worksheet group.
Hidden and scenario tabs are omitted. The list shows the first 500 matches.

Search for a pivot name to see both its report and its source data.
Choose **Pivot reports** to select the current output or **Pivot sources**
to inspect the input cells. Only local, visible destinations are listed.

Search for words in a comment to select its cell, including cells with
no value. The first 100 characters of up to 5,000 comments on visible
sheets are searchable. Repeated annotation blocks are omitted and
Select a rectangle and choose **Filters → Database range**. Enter a
new name, choose whether the first row contains headings and select
**Define**. Save as ODS to keep it. Undo removes the new definition
without changing any cells. Existing database descriptors are preserved.
This command creates a local database range. Use workbook names for
formula references.

Search **Database ranges** or the database name to select its saved
rectangle on a visible sheet. This uses the local ODS cells. It never
opens a connection or runs an external query.

Search **Images**, a picture title or its description to move to the
anchor cell. Pictures on hidden sheets stay hidden. A floating picture
without a cell anchor is omitted.

Search **Charts** or a chart title. Select a result to open that
particular chart in the editor. To keep navigation responsive, the
search checks up to 40 local embedded objects on visible sheets.

Navigator warns when results are incomplete.

## Download a PDF offline

Open **Print**, confirm the visible cells and choose **Download PDF**.
This creates a separate, searchable A4 document directly in the browser.
It includes every previewed section, keeps repeated headings and starts
each section on a new page. The original spreadsheet stays editable.
Use **Print…** for the browser’s paper options.

Choose **PDF options** for A4, Letter or Legal paper, portrait or
landscape orientation, and a page range such as `1, 3-5`. Choose whether
to include grid lines, worksheet labels and page numbers. Requested
pages keep their original order and numbering. Omitted pages and their
content streams are removed from the file. The options apply only to
this download.

To see manual page breaks as you edit, choose **View → Worksheet view
→ Manual page breaks**. Dashed blue lines mark each boundary. The active
cell description includes breaks before its row or column. Choose
**Normal** to hide the lines. New workbooks and reopened files use
Normal. This view excludes automatic printer breaks and dragging.

Choose **Print → Headers and footers** to edit the left, centre and
right areas of the current sheet. Put the cursor in an area, then
insert a sheet name, page number or page count. For example, enter
**Page {page} of {pages}**. Save in ODS and print in OpenOffice to
resolve the fields. For a single worksheet, choose **PDF options →
Worksheet headers and footers** to use those areas in place of standard
labels and numbers. Page fields use the original document order and
total even if you export a subset. Overlapping areas stop the download
so you can adjust the layout. Blank all three areas to turn a header or
footer off. The editor preserves unsupported rich content and alternate pages
by leaving those layouts read-only. The worksheet preview omits these
areas.

Use **Print → Page setup** to save A4, Letter or Legal paper,
orientation, margins, scale and page order on the active worksheet.
Sheets sharing the original page style keep their settings. Undo restores
the previous layout. Custom paper sizes remain outside this editor.
The browser print dialog controls its own paper dimensions.

For a single sheet with a supported ODS page layout, **Use sheet
settings** copies the saved paper size, orientation, margins and
percentage or page-count limit into the PDF options. It recognises A4, Letter and
Legal. Check the fields before exporting. Manual page sections follow
the saved page order even if you choose different paper.

To save independent page limits, choose **Scaling → Fit width or height**
and enter **Pages wide**, **Pages tall** or both. Leave one blank for
automatic sizing in that direction. OpenOffice uses both limits for
printing. In **PDF options** choose **Use sheet settings** or set independent
limits and page order under **Margins and scale**. A wide table can
continue on the next page. Repeating rows and columns appear on each
page of their section. The browser measures text to decide where to
divide columns, so native page boundaries can differ.

Choose **Scaling → Fit to a page count** and enter a maximum in
**Page setup**. Save the workbook to keep the limit. In **PDF options**,
choose **Use sheet settings** or set the limit under **Margins and scale**.
Direct PDF export fits each preview section separately and repeats the
selected headings. Explicit breaks and distinct print ranges stay separate.
The exporter shrinks text and row heights as needed, down to 10%. If the
section still cannot fit, choose more pages. Native column widths, line
wrapping and manual break behaviour can give different pagination.

Open **Margins and scale** to set the four margins in millimetres.
Content scale changes cell text and line height. Widths still fit the
page, so a higher scale can wrap text and create additional pages.
Choose page numbers after setting the layout. The default margins are
12.7 mm, with cell content at 100%.

Direct export covers displayed cell values, grid lines and basic styles.
Western European text uses standard PDF fonts. Other labels use
high-resolution glyph masks from the fonts available to your browser
and an embedded Unicode text map. Check the preview for missing glyphs.
Selection within a label, complex scripts and text extraction vary by
PDF viewer. If a label cannot fit, browser printing remains available. Drawings,
charts, macros, formulas behind values and interactive links are omitted.

## Navigate print preview

When preview has several sections, choose a worksheet and address from
the **Section** list or use **First**, **Previous**, **Next** and **Last**.
The selected section has an outline. Printing includes every section
in the preview. A section represents one range between manual page
breaks and can span several sheets of paper.

## Preview saved page breaks

To add a break, select a cell inside the used area and choose
**Print → Page breaks**. Insert a break before the current row or
column. The same button removes an existing break. Each change can be
undone. Save as ODS and reopen to verify the page boundaries.

Recheck page boundaries after inserting columns. In a native 4.1.17
comparison, inserting a column to the right of a break moved the
break one column further right. This build keeps the break attached
to its original column in that case.

Open an ODS document with manual breaks before rows or columns. In
**Print**, each break inside a range starts a new section. Calc orders
the sections down the sheet first, then across, unless the saved layout
requests across first. Saved headings repeat
on the later sections when you print selected sheets. The browser can
split a long section again to fit the chosen paper.

## Preview repeated headings

Under **Print → Repeat headings**, enter the rows and columns to
repeat, for example **1:2** and **A:B**. You can also use the selected
cells to set either field. Apply the headings and save as ODS. To remove
a heading, clear the field and apply again. Undo restores both axes at
once. Use headings outside groups. Extra row or column containers with
unsupported metadata remain protected against replacement.

Open a spreadsheet with saved print titles. In **Print → Selected sheets**,
Calc includes the header rows above each later range and the header
columns to its left. It skips intervening rows and columns. The preview
also marks leading header rows for browsers that repeat table headings
across printed pages. Choose **Selection** to print only selected cells.

Only a title band that starts at or before the range is applied. The
browser controls pagination. A manual column break can split a wide range. Automatic width-based
pagination is left to the browser.

## Print separate ranges on a worksheet

Select the first rectangle, open **Print** and choose **Set selection as
print area**. Close preview, select another rectangle and choose **Print →
Add selection to print ranges**. Each rectangle starts a new printed page
in the order you added it. **Clear print area** removes the whole list.
Undo restores it. Saving as ODS keeps the list for the next session.

To change the order, choose **Edit print ranges** and rearrange the
lines. Each line describes one local rectangle, for example `A1:D12`.
Replace an address, add lines or delete one, then choose **Apply ranges**.
Cancel leaves the saved list unchanged.

Rows inserted above a manually hidden row inherit that row's visibility.
Rows inserted above the first row start visible. Inserting immediately
after a hidden block leaves the new rows visible.

When you print several sheets, each uses its own hidden rows, collapsed
groups and filters. Check the preview before sharing. Hiding rows does
not remove their contents from the workbook.

For a saved list choose the sheets option in preview. Use a selection to
preview just one rectangle. The limits are 256 ranges per sheet, 1,000
ranges per preview, 25,000 cells in total and 48 columns per printed section.
The browser controls physical pagination within a range.

## Complete a column label

Type the start of a previous label in a blank cell in the grid. Calc
selects the suggested ending. Press Enter to accept, type another letter
to refine it, Backspace to remove the ending or Esc to cancel the edit.
When the suggested label consists of uppercase words, the part you
type keeps its capitalisation. For example, typing `na` under `NASA`
suggests `naSA` with the final two letters selected. Labels with numbers
still use their stored spelling.
Choose **View → AutoInput from column text** to turn this off for the tab.

The lookup uses the same bounded list as **Alt+Down**. It uses text cells
on the active sheet, skips formulas and numbers and offers the first
matching label in list order. Use Alt+Down to choose a different match.
It leaves the formula bar, grouped sheets, validation cells, merged cells
and existing entries alone.

## Copy formulas between worksheets

If you copy Sheet1.B1 to Sheet3.B2, both the worksheet and the row
move. A formula `=Sheet1.A1*2` becomes `=Sheet3.A2*2`. Write
`=$Sheet1.A1*2` to keep the original sheet, or `=Sheet1.$A$1*2` to
keep A1 while moving to the other sheet. These rules apply to parsed
formula references, including ranges. Cut uses move rules instead.

## Select worksheets together

Use **Sheets → Select sheets** to choose visible tabs for print preview.
Use **Select all** to include every visible sheet or **Active only** to
clear a group. You can also Ctrl-click (⌘-click on Mac) to toggle another tab
or Shift-click to select a range from the active tab. Selected tabs have
check marks. A plain click clears the group.

Ctrl+Shift+Page Up or Page Down extends the group and activates the next
visible tab. If your browser uses those shortcuts, focus a worksheet tab
and press Shift+Left or Shift+Right. Preview starts with the selected
sheets. Adjusting the preview leaves the tab selection unchanged.
Selection is view state and resets when you open a file.

### Type across sheets

With two or more tabs selected, the banner above the formula bar tells
you how many sheets you will edit. Enter a value, label or formula in the
grid or formula bar. Every selected sheet receives the same input at that
address. For example, `=A1*2` in B1 uses each sheet’s own A1. Undo and redo
apply to the whole entry. Choose **Ungroup sheets** to stop.

This applies to ordinary typing. Pasting, deleting a range, matrix entry
and formatting remain local to the active sheet. If any destination is
locked, filtered out, merged or covered by an array, edit it separately.
No sheet changes if one of these checks fails.

For a grouped entry, Calc checks **Stop**, **Warning** and
**Information** rules for whole or decimal
numbers with fixed or formula limits and for typed lists on every selected sheet.
A Stop on any sheet blocks the whole edit. If only advisory checks
fail, each prompt names its worksheet. Answer **Yes** to each one
to accept the entry. **No** or Escape leaves every sheet unchanged.
Undo reverses the entire entry at once. For example, if one sheet accepts
2–8 and another accepts whole numbers up to 5, entering 4 succeeds
and entering 6 or 4.5 leaves every sheet unchanged. Use a single sheet
for other rules or for entering formulas into validated cells.

For dates, enter **YYYY-MM-DD**. For times, enter **H:MM** or
**H:MM:SS** on a 24-hour clock. Date and time limits use the workbook’s
date origin and each worksheet’s saved rule. A number with the same
serial value does not count as a typed date or time.

For a whole-number rule on A1:A5, try **Between** with **1** and
**=MAX(2;B1)**. Group entry in A3 uses the B3 limit on each sheet.
The check uses the proposed values together. An unsupported limit,
missing origin or volatile calculation blocks the group entry. Fill
across sheets still requires fixed numeric limits.

For **Text length**, the group checks the length of the entered text,
including spaces. OpenOffice counts UTF-16 units, so a supplementary
character counts as two. **Fill across sheets** checks Stop limits
against the transferred value, excluding any internal text marker.

Custom validation formulas also see all the proposed group values
together. Relative references shift from the saved origin of the rule.
A formula that compares A2 with the new A2 on another selected sheet
can therefore see both new values. Use a separate entry for volatile
formulas or for imported predicates after structural changes. The check
uses the same 250,000-cell and formula limits as grouped list checks.
OpenOffice 4.1.17 can reopen a custom predicate as **Any**. For a
shared document, prefer a native numeric, length or list constraint
where it expresses the rule.

For a list, enter a choice allowed by **all** selected worksheets. If the
first list allows North and Blue and the second allows South and Blue,
typing Blue updates both. Punctuation inside a quoted choice is preserved.
Fixed cell ranges and workbook names work too. Calc checks lists against a
temporary copy with all proposed entries applied. The combined check
supports up to 250,000 populated cells and 250,000 formula records.
For relative lists on the current worksheet, the source shifts from the
saved rule origin to each target cell. For example, a list in **$C1:$D1**
applied to A1:A5 checks A3 against C3:D3. Fixed row and column markers
stay fixed. Group entry and sheet fills refuse a list containing its own
target. After inserting or moving cells in an imported relative list,
edit individually until the saved origin is available again.

### Fill sheets from a source range

1. On the source sheet select the cells to copy. Ctrl-click the other tabs or
   choose **Sheets → Select sheets**. Leave the source sheet active.
2. Choose **Fill sheets** above the formula bar or from the Fill menu.
   Check the source address and the list of destinations.
3. Leave **Values only** selected to freeze results or choose **Contents
   including formulas** to keep formulas. Choose **Skip empty cells** to keep existing entries
   under source blanks. Confirm with **Fill sheets**.

Unqualified references use each destination sheet. In a formula copied
from Sheet1 to Sheet3, `Sheet1.A1` becomes `Sheet3.A1` while `$Sheet1.A1`
stays fixed. An offset outside the workbook returns a reference error. The whole fill is one undo step. The limit is 100,000
destination cells in total. Values can fill cells with fixed numeric limits or
typed Stop lists. If any value fails, the alert names the sheet and cell.
All destinations remain unchanged. Skipping blanks preserves the cells
under those blanks.

A list can use a workbook name or a fixed range. Calc checks the
proposed list, including changes to allowed values on a different
destination. A list cannot validate its own cell. Across the distinct
lists used in one fill, the preview checks up to a million populated
source cells.

When you include formulas, Calc tests the result on each destination.
For example, filling `=A1*2` into B1 can produce a different number on
each sheet. If one result exceeds a fixed limit, no sheet changes.
The preview requires a stable calculation within the grouped entry size
limits. Choose **Values only** to keep a calculated result instead.
Source arrays, merged cells and filtered rows are
excluded. This action leaves comments and style assignments in place.

## Expand and collapse column groups

Select cells across the columns to group. Under **Columns & panes**,
choose **Outlines → Group selected columns**. The entire column span
is grouped. For example, group B:G, then C:D to make a nested group.
Use separate or nested groups. Crossing groups and duplicates are
refused. On sheets with repeating column headers or additional group
metadata, keep the existing structure.

Expand or collapse a labelled group. Expanding a parent keeps its
collapsed child folded. Formulas still include the hidden columns.
The controls support undo, redo, print preview and ODS reopening.
On protected sheets you can inspect groups without changing them.

Choose **Summary** to collapse the outer groups, a numbered level to
show intermediate details or **All details** to expand every group on
the current sheet. **Show detail** beside a parent opens that group and
its children together. Undo restores the previous combination.

For horizontal totals, include the data and summary formulas in the
selection and choose **Auto outline columns**. For example, a formula
`=SUM(A1:C1)` in D1 groups A:C. It follows the same direct range rules
as [automatic row outlines](#group-rows-from-summary-formulas).
Identical ranges in more than one row create only one group.

**Ungroup** removes the selected outline. Folded columns stay hidden.
Select their address in the name box and choose **Show** to reveal them.
**Clear column outlines** removes all column groups on that sheet and
reveals their detail. Separately hidden columns and row groups remain.

## Group rows from summary formulas

Select the data and its totals together and choose **Rows → Row outlines
→ Auto outline rows**. For example, put values in B1:B3, enter
`=SUM(B1:B3)` in B4, select B1:B4 and use the command. Choose **Summary**
to hide the detail rows. **Undo** restores the previous outline state.

Calc recognises a direct range in the same column immediately above a
SUM, AVERAGE, MIN, MAX, COUNT, COUNTA, PRODUCT or numeric SUBTOTAL.
Use separate or nested groups. Crossing ranges are refused. Matching
totals in two columns create one group for the same rows.

## Choose a row outline level

Open **Rows → Row outlines**. Choose **Summary** to collapse the top
groups, an intermediate level to show more detail, or **All details**
to expand the groups. The selected button reflects the current outline
state. If groups were changed individually, there may be no matching level.
Undo restores the previous combination of expanded and collapsed groups.

## Clear row outlines

Choose **Rows → Row outlines → Clear row outlines**. This removes all
row groups on the current worksheet and reveals collapsed detail. Rows
hidden separately stay hidden. Choose **Undo** once to restore the groups
and their previous expansion state. The command leaves column groups alone.

## Move chart data with Cut

Select the full data table or an entire series and press **Ctrl+X**.
Paste at the new location. The chart stays on its worksheet. Its values,
labels and categories follow the cells you moved. Check the links in
**Charts** and edit a value in the new location to see the change.

## Copy a range with blank edges

If a selected rectangle ends in blank cells, **Copy** and **Cut** keep
their place in the block. For example, select A1:B4 to include a comment
at B4 even if only A1 contains a value. Pasting elsewhere transfers
the full rectangle and can clear previous destination contents.

Explicit rectangles up to 100,000 cells keep their blank edges. Whole
rows, whole columns and larger selections still use the populated extent.
Check the destination before using these larger selections.

## Cut cells with validation

Cut a range with **Ctrl+X** and paste with **Ctrl+V**. Calc first
checks the proposed data against the current destination rules.
When the move is accepted, the original cells lose their rules and the
destination receives the source rules, including blank cells and input
help. A source without a rule clears the corresponding destination rule.
Undo restores both ends of the transfer.

## Copy cells with validation

Choose **Ctrl+C** and **Ctrl+V** to copy whole cells and their rules
in this workbook. Target rules check the incoming values first. A successful
paste replaces those rules with the source assignments. A source without
a rule clears the corresponding target rule. To change the value while
keeping an existing rule, enter the value directly or paste plain text.

## Shift an entire array formula

Use **Shift cells** to insert space above a complete array or to its left.
For example, if C3:D4 contains an array, select C2:D2 and shift down.
The array moves to C4:D5 and formulas using the block follow it. Deleting
C2:D2 with a shift up moves it back. A shift across only one column of
that block is refused. Undo and redo include the whole move.

## Insert and delete individual cells

Select a rectangle and choose **Rows → Shift cells**. Insert blank cells
to move the contents down or right, or delete the selection and bring cells
up or left. Only the selected columns or rows move. Direct references and
ranges fully inside that strip follow the change. Undo reverses the edit.

Workbook range names inside the shifted strip move with the cells. Inserting
inside a named range expands it. Deleting some inputs shrinks it. Removing
a complete named range is refused. Formulas using the name recalculate
across sheets, including after undo, redo and ODS reopen.

Use up to 100,000 affected cells. The editor refuses moves across merged
cells or native arrays, or where a formula cannot
be read safely. Prefer whole-row or whole-column edits for structured data
and embedded objects. For linked charts, category, label and value ranges
that fit inside the shifted strip follow their cells independently. A shift
of a single series can leave it longer than its category range. Inspect
the series in **Charts** to review the links.

## Hide or show columns

Select cells in the columns, then choose **Columns & panes → Hide**.
To bring them back, select a range across the gap or enter it in the
address box. For example, enter B1:D1 and choose **Show**.
Arrow keys and Tab skip hidden columns. Their contents still calculate,
and the ODS keeps their widths. One undo restores the previous visibility.

## Fill up or left

Select the source and destination together. Open the arrow beside
**Cells → Fill down**. **Fill up** copies the bottom row into the rows
above it. **Fill left** copies the rightmost column into the columns
to its left. The source stays in place. One Undo restores the selection’s
previous contents. A Stop validation failure cancels the entire fill.

**Fill down** and **Fill right** are also available here. The one-click
Fill down button, Ctrl+D and Ctrl+R still work.

## Fill a number series

Select 2 to 100,000 visible, unmerged cells in one row or column.
Use the arrow beside **Fill down** and choose **Fill series**. Enter the
first value, a positive or negative increment and optionally an end value.
Choose the direction. The start value goes at the end you fill from.

The preview shows how many values fit. **Any remaining selected cells
are cleared** when the next value passes the limit. Decimal calculations
can cross the limit by a small rounding difference. Use Undo to restore
all previous values together. This writes numbers, without linking them.

Choose **Growth** to multiply each term by a constant instead of
adding the increment. For example, start at 3 with a multiplier of 2
to fill 3, 6, 12, 24. A negative multiplier alternates signs. As in
Calc, the sign of the multiplier determines the end check. Leave the
end blank to fill the selection with a decreasing fractional series.

### Calendar series

Choose **Date** to fill days, weekdays, months or years. Use a whole
number as the increment. Weekday adds the increment in calendar days
and moves a weekend result to the next weekday in the travel direction.
Monthly fills starting on 31 January reach the end of February and
return to the 31st in March. A yearly fill from 29 February continues
on 1 March in a non-leap year. The editor supports years 1000 to 9999.

### Fill weekday and month names

Choose **AutoFill names** and enter a full or abbreviated English
weekday or month. Fill right or down to continue the list, left or up
to go backwards. The list wraps. The first label keeps its spelling.
As in the English reference installation, **May** continues with **Jun**.
The dialog uses a single starting label. Custom lists and other locales
remain open.

## Drag the fill handle

Drag the small blue square at the lower-right corner of a selection to
extend it up, down, left or right. A single number advances by one.
Two or more evenly spaced numbers continue their step. Labels such as
Unit 01 retain their padding. Relative formula references follow the fill.
Hold Ctrl or Command on release to repeat the source instead of extending
a series. Escape cancels a drag. A completed fill takes one undo step.

Use visible, unmerged blocks with up to 100,000 cells in the source and
in the extension. The fill handle checks the proposed series, including
translated formulas, against the destination rules. A Stop failure or
cancelled warning leaves every destination unchanged. The keyboard
commands Ctrl+D and Ctrl+R still copy down or right.

## Cancel a transfer

After **Cut** or **Copy**, press **Escape** in the grid or choose
**Cancel cut** or **Cancel copy** under Clipboard. This ends the
pending worksheet transfer. It leaves the original cells in place
and does not erase the system clipboard. Pasting clipboard text
later will not move the old source or bring its formatting along.

## Paste special

Copy a block with **Ctrl+C**. Move to the destination and use
**Ctrl+Shift+V** or **Clipboard → Paste special**. Choose calculated values,
absolute links, or an arithmetic operation. Turn on **Transpose** to switch
rows and columns or **Skip empty cells** to retain destination data.

This uses the most recent copy in the same workbook. It preserves destination
formatting. Arithmetic accepts numbers or blank destinations. The whole
operation can be undone once. A filtered source contributes only its
visible rows. For filtered destinations, select exactly the visible rows
needed for one block. Links point to the original physical rows even after
transposition. Use ordinary Paste for cut cells or external clipboard data. Paste Special is limited
to 100,000 cells without merges. [Validation checks](#paste-into-validated-cells)
also apply to the calculated results.

## Find across worksheets

Press **Ctrl+F** and select **All sheets**. Next and Previous follow
worksheet order and wrap at the ends. The status shows the matched sheet,
address and input. Close to stay at that cell. This search omits scenario
storage sheets and limits the combined result to 100,000 matches.
Turn off **All sheets** to replace text on the selected worksheet.

## Switch sheets and return to your place

Select a sheet tab to return to its previous range and scroll position
during this session. Enter `Sheet2.B5` or `'Order history'.B5:D7` in the
address box to jump to another sheet. Excel-style `Sheet2!B5` also works.

Press **F6** from the grid to focus the tabs. Use **Left**, **Right**,
**Home** or **End** to switch sheets and **Escape** to return to the grid.
Ctrl+Page Up and Ctrl+Page Down also work in browsers that pass those keys
to the page. A new workbook starts with fresh positions.

## Return to the selection

With focus on the grid, press **Shift+Backspace** to collapse a selection
to its moving end without clearing data. **Ctrl+Backspace** brings that
end back into view after scrolling, keeping the range selected.
Unmodified Backspace and Delete still clear cells. Inside a text editor,
Backspace keeps its normal editing behaviour.

## Edit the last row

Use the name box to go to **AMJ1048576**, the bottom-right cell. Press F2
to edit in the grid. The worksheet scrolls far enough to expose the cell
and its editor, including when headings are hidden or panes are frozen.

## Navigate a data block

Use **Ctrl+Arrow** to move to the end of a populated run. At the end of
a run, press it again to jump across the gap. Hold **Shift** to extend
the selection. **Ctrl+*** selects the surrounding data block.
**Ctrl+Space** selects whole columns, **Shift+Space** selects rows and
**Ctrl+A** selects the sheet. **Ctrl+End** still goes to the used corner.

## Selection statistics

Select several cells, then choose the sum in the bottom-right corner.
Review the sum, numeric count, average, minimum, maximum, populated count
and number of errors. Choose any measurement to keep it in the status
bar during the session. Results include hidden rows and columns.
Text, logical values and errors are counted as populated but excluded
from numeric calculations. An empty range has no average or extrema.

## Choose which bars to show

Choose **View → Visible bars** to show the formula bar, status bar, both
or neither. View remains available beside the sheet tabs while the status
bar is hidden. Errors still appear. F6 skips the hidden address box.
Ctrl+Shift+F5 and Ctrl+Shift+F2 reveal the formula bar when you need it.
Opening a workbook restores both bars.

## Hide row and column headings

In **View**, clear **Show row and column headings** and choose **Apply**.
The grid expands into that space. The name box still shows the active
address and accepts a cell or range. Frozen panes and selection keep
working. Restore the headings in View or open a new workbook.

## Show gridlines and zero values

Choose **View** in the status bar. Turn gridlines or numeric zero values
on or off for the workbook. The options are saved in ODS. Hiding numeric
zeros leaves text, arithmetic, cell borders and the formula bar unchanged.
Undo and redo restore both options together.

## Zoom a worksheet

Use the status bar slider or the plus and minus buttons, or click the
percentage to set a zoom level between 20% and 400%. Select multiple
cells and choose **Fit selection → Apply** to frame the range. The
percentage button is also available on narrow screens. Each worksheet
remembers its zoom until the workbook is closed. Print scale and saved
column widths stay unchanged.

## Highlight values

Press **Ctrl+F8** or choose **View → Value highlighting**. On unprotected
sheets, numbers appear in blue, formulas in green and text in black.
A formula that returns text still appears green. Turn highlighting off
to restore the original colours. Opening another workbook resets the
option. Printing, copying and saving use the original formatting.

## Show formulas

Choose **View → Show formulas** or press **Ctrl+grave accent** to see
formula text instead of results on unprotected sheets. Press the shortcut
again to return to values. This is a session view. Printing, charts,
calculations and saved formula results still use the values. Long formulas
are clipped to the column. Select a cell to read its full expression in
the formula bar.

## Trace a formula error

Select the failing cell, choose **Trace → Errors** and follow the red
links. Each entry shows an input and the formula that uses it. Choose
**Go to** to inspect that input or **Back** to return. In manual mode
press F9 first to update pending results.

For a failing SUM, the trace follows cells with errors in its input
range. At the first failing operation it shows the referenced inputs
for inspection. A reference points to a possible cause.
Dynamic references, conditional branches and unsupported formulas
can limit the trace. Very large traces show a partial result.

## Expand or remove trace arrows

Choose **Trace** and select **Precedents** or **Dependents**.
Use **+ Level** to see the next step in the chain. Use **− Level** to
remove the outermost level. Removing the last level clears the arrows.
Select a link in the list and choose **Go to** to inspect the linked
cell or range. Choose **Back** to return.

The trace follows up to 32 levels and 128 links. It stops expanding
previously visited cells and marks partial results at the work limit.

## Refresh formula arrows

The trace normally follows the selection. Choose **Auto** to hold the
current diagram on its worksheet address. Edit a formula, then choose
**Refresh** to rebuild the arrows for that address. The label **Held at**
means the diagram is a snapshot and can be out of date. Choose **Held**
to follow the current selection again.

Changing worksheets or closing the trace restores automatic updates.
Refreshing arrows does not recalculate the workbook. In manual calculation
mode press **F9** before checking the latest results.

## Trace formulas

Select a cell and choose **Trace** beside the formula bar. **Shift+F7**
lists its direct precedents, the ranges it reads. **Shift+F5** lists
direct dependents, the formulas that read it. Choose a range and select
**Go to**, including on another sheet. **Back** returns to the prior
selection. Press **Escape** in the grid to clear the arrows.

The list follows the engine's current registered references, including
resolved dynamic ranges. It reports when there are more than 128 links.
Arrows connect visible cells on the current worksheet. Unresolved external
references and arbitrary chains are outside this view.

## Calculate probabilities for a range

Enter 1, 2, 3 and 4 in A1:A4. In C1 enter `=CHIDIST(A1:A4;2)`
and press **Ctrl+Shift+Enter**. C1:C4 shows the right-tail probabilities
for two degrees of freedom. Change A2 to 4 and the second probability
changes from about 0.368 to 0.135. Use `=CHIINV(C1:C4;2)` in E1
with the same shortcut to recover the input values. Keep both output
ranges clear. See [supported distributions](../docs/calc-compatibility.md#native-arrays).

## Check each number in an array

Enter `=ISEVEN(A1:A4)` in a blank cell and press **Ctrl+Shift+Enter**.
Each row shows TRUE or FALSE. `ISODD` tests odd numbers and `NOT`
reverses a logical result. For example, `=NOT(B1:B4>2)` checks each
comparison separately. Leave space below the first cell for the results.

## Choose values across a range

Enter `=CHOOSE(A1:A4;B1:B4;"Later";"Hold")` with **Ctrl+Shift+Enter**.
A row with 1 in column A uses its own value in B. The rows with 2 and 3
show Later and Hold. Changing the selector updates that row.

## Compare several percentiles

Put numbers in A1:A5 and the selectors 1, 2, 3 and 4 in B1:B4.
Enter `=QUARTILE(A1:A5;B1:B4)` in a blank cell with **Ctrl+Shift+Enter**.
The four results use the same five inputs. `LARGE`, `SMALL`, `PERCENTILE`
and `PERCENTRANK` also accept an array as the second argument.

## Return row and column numbers as arrays

Use **Ctrl+Shift+Enter** with `=ROW(B2:D4)` to return 2, 3 and 4 down a column.
`=COLUMN(B2:D4)` returns them across a row. Add the two expressions in one
array formula to get a three-by-three block from 4 through 8.

## Calculate a depreciation schedule

Place period numbers in A1:A4. In a blank column enter
`=DDB(2000;20;10;A1:A4)` with **Ctrl+Shift+Enter**. Each row uses its
own period. `SLN`, `SYD`, `DB` and `VDB` can also use array inputs.

## Convert a column between number bases

Select an empty result cell and enter `=DEC2BIN(A1:A4;8)` with
**Ctrl+Shift+Enter**. The four binary results keep their padding.
`=HEX2DEC(B1:B4)` converts a column of hexadecimal text to numbers.

## Rank a range with ties

Enter `=RANK(B1:B5;B1:B5)` with **Ctrl+Shift+Enter** in an empty column.
The highest value is first. Equal values share a rank and the next rank
skips those positions. Add `;1` before the closing parenthesis for ascending
order or use a range of flags to choose the direction row by row.

## Forecast several points from one series

Enter `=FORECAST(A1:A5+1;B1:B5;A1:A5)` with **Ctrl+Shift+Enter**.
The first argument supplies the points to estimate. The known y and x
ranges stay fixed across the results. Edit an observation to recalculate
the entire forecast.

## Join text across matching rows

Enter `=CONCATENATE(A1:A4;"-";B1:B4)` with **Ctrl+Shift+Enter**.
The separator is reused for each pair. Changing a source value
updates its joined label without flattening the other rows.

## Calculate dates across a range

Use **Ctrl+Shift+Enter** to apply calendar functions to each entry in a
range. For dates in B1:B3, `=EOMONTH(B1:B3;0)` returns each month end.
Use a date format for the result cells to display calendar dates instead
of serial numbers. Day-count conventions and week settings are arguments
to the individual functions.

## Round and convert numeric arrays

Use **Ctrl+Shift+Enter** for a range of inputs to CEILING, FLOOR, MROUND,
QUOTIENT, FACT, FACTDOUBLE, SQRTPI, DELTA, GESTEP, BASE or DECIMAL. For
example, `=BASE(A1:A3;2;4)` produces four-character binary strings.
DECIMAL can convert the resulting range back to numbers.

## Evaluate probability distributions as arrays

Type `=NORMSDIST(A1:A3)` in C1 and use **Ctrl+Shift+Enter**.
Then try `=NORMSINV(C1:C3)` in D1 to recover the original values within
numeric precision. The array path also covers several discrete and
continuous distributions. An invalid argument affects its own result.

## Fit row heights

Select a range and choose **Rows → Row height → Fit contents** to size
each visible row separately, including wrapped text. Double-click a row
divider to fit one row. To use a fixed height, enter the number of pixels
and choose **Apply**. Empty and merged cells do not determine the fit.

## Fit column widths

Select columns or a range and choose **Columns & panes → Width**.
Set one width in pixels or choose **Fit contents** to measure each
visible column separately. Double-click a divider in the column headings
to fit just that column. The automatic calculation uses displayed values
and fonts, skips merged cells and hidden rows, and leaves empty columns
alone. Undo reverses the whole selection in one step.

## Select an array formula

From any result cell press **Ctrl+/** or choose **Array** on the formula
bar. The selection covers the entire array, including its first cell.
**Cell details** also shows the range and whether it uses saved results.
To change a live array, select the complete block, press **F2**, edit
the formula and confirm with **Ctrl+Shift+Enter**. A smaller result clears
the unused cells. A larger result needs space and will not overwrite a
neighbouring value or another array. Undo restores the previous formula
and its whole range. Delete clears the full selection in one undoable
step. Clearing only part of a native array is blocked.

## Start from a format example

Select a range, press **Ctrl+1** and choose **Custom code**. Pick an
example, check the preview against the first cell and edit the code if
needed. **Apply** formats the range. **Cancel** keeps the existing styles.
The examples include dates, elapsed time, fractions, large numbers and
an accounting format that shows zero as a dash.

## Show elapsed time

For durations longer than a day, use **Format Cells → Custom code**.
Enter `[HH]:MM:SS` for total hours, `[MM]:SS` for total minutes or
`[SS]` for total seconds. A value of 1.5 days displays as 36:00:00,
2160:00 or 129600. An ordinary clock code still wraps at midnight.
Add up to six decimal places to the seconds field. For example,
`[HH]:MM:SS.000` shows elapsed time with milliseconds. Rounding that
reaches 60 seconds carries through to the minutes and hours.

## Display large numbers in thousands or millions

In **Format Cells → Custom code**, a trailing comma divides the displayed
number by a thousand. Two commas show millions and three show billions.
For example, `0.00,, "M"` displays 2,500,000 as 2.50 M. Use quoted
text for the unit. The formula bar and calculations retain the full value.

## Display fractions

Open **Format Cells** with **Ctrl+1**, choose **Custom code** and enter
`# ?/?` for a mixed number or `??/??` for an improper fraction. Use
`# ?/8` for eighths. The preview uses the selected value. Formatting
changes the display while the underlying number remains available to
formulas. Apache OpenOffice 4.1.17 converted a saved fixed denominator
to a variable one in the reference test. It displayed 3/4 instead of 6/8.
Use a variable denominator for closer cross-application matching.

## Convert arrays of text and numbers

Use **Ctrl+Shift+Enter** with VALUE, CODE, CHAR, CLEAN, ROMAN, ARABIC,
FIXED or DOLLAR to convert a range in one formula. For example,
`=CHAR(A1:A3+64)` turns 1, 2 and 3 into A, B and C. FIXED and DOLLAR
return text. Use VALUE to obtain numbers from numeric text.

## Summarise a range for several criteria

Put region names in A1:A5, sales in B1:B5 and the regions to report in
D1:D3. In an empty cell enter `=SUMIF(A1:A5;D1:D3;B1:B5)` and press
**Ctrl+Shift+Enter**. Each region gets its own total. COUNTIF and
AVERAGEIF work the same way. Their plural forms accept paired ranges of
criteria, with each row using the corresponding test values.

## Compare payment schedules

Enter rates in B1:B3 and type `=PMT(B1:B3;12;1000)` in an empty cell.
Press **Ctrl+Shift+Enter** to calculate a payment for each rate. Leave
room for the results below the formula. Editing a rate updates the block.
PV, FV, NPER, RATE, IPMT, PPMT and ISPMT also support array inputs.

## Read cell details

Select a cell and press **Ctrl+Alt+I** or choose **Details** in the formula
bar. The dialog keeps the value, formula, guidance, image descriptions and
comments available to read at your own pace. For a range, it includes
selection statistics. Press **Escape** to return to the grid without
changing the active cell or selection.

## Screen-reader announcements

Grid navigation exposes the active cell, including its address, formula,
selection, validation guidance and lock state. A stable live region
announces navigation, edits and selection changes. Input guidance and
picture descriptions normally use the active cell alone during navigation.
If your reader skips these details, turn on **View → Extra cell announcements**. This preference
lasts for the current tab. Switching it on can cause repeated speech on
readers that already follow the grid focus.

## Keyboard navigation

**Ctrl+O**, **Ctrl+S**, **Ctrl+P**, **Ctrl+F** and **Ctrl+H** work from
sheet tabs and toolbar buttons as well as the grid. Use **F6** to move
between regions or **Esc** on a sheet tab to return to the grid.

Press **F6** to move between the grid, active sheet tab, workbook tools and
address box. **Shift+F6** moves backwards. In the grid, arrow keys move,
Shift with arrows extends a selection and **F2** edits the active cell.
After an edit, focus returns to the worksheet. A polite status announcement
reports the selected address and result after navigation settles.
The browser accessibility tree exposes the active cell's address, value,
formula, selection, comment and validation when present. This is a virtual
grid. Browser accessibility checks do not establish how every screen reader
will announce changes.

## Format cells

1. Select B2:D6. Use **Format → Cells…**, right-click or press **Ctrl+1**.
2. Choose **Currency**, select **£** and set **Decimal places** to zero.
3. Choose **Apply**. Format the heading and total rows separately with the font,
   colour and border controls.

The preview below shows the same currency with two decimal places.
The dialog also supports alignment, wrapping, rotation and shrink-to-fit.
Apply a change to up to 100,000 cells at once. **Clear formatting** keeps
the contents. A preview changes only the dialog until you apply it.

![Format Cells preview with currency, font, alignment, colours and border controls](../docs/screenshots/format-cells.png)

## Custom format codes

Select a range and press **Ctrl+1**. Under Numbers, choose **Custom code**.
The preview uses the active cell. For example, use `00000` for padded IDs,
`#,##0.00 "kg"` for quantities, `0.0%` for percentages, `0.00E+00`
for scientific notation or `DD/MM/YYYY HH:MM` for a timestamp.
Separate positive, negative and zero sections with semicolons, for example
`0.00;[Red](0.00);"–"`. Literal labels belong in double quotes.

The editor writes native ODS data styles. This subset covers decimal, date,
clock and scientific tokens. Conditional bracket expressions, accounting
spacing, fractions, locale directives and a fourth text section remain open.

## Shared cell styles

Choose **Format → Styles…**, name the style, choose the font and colours,
then **Save style**. Select **Apply to selection** to link the selected cells.
Select another range and apply the same style there. **Update style** changes
all linked cells at once. Defining a style and applying it are separate undo
steps. The editor manages styles created here. Other imported styles are kept.
Direct overrides made after applying a style take precedence.

## Conditional formatting

Select D2:D5 and choose **Conditional formatting** on the **Format** card.
Set **Less than** `0` to **Negative**. Add a second rule with **At least**
`0` and **Positive**. Apply the rules and change a sales value to see the
colour update.

The editor starts with the top-left cell’s rules. The first matching rule
wins. Use the arrows to reorder up to three rules. For a formula comparing
each row with its own target, apply `=C2>B2` to C2:C5.

![Two ordered conditional rules for the variance column](../docs/screenshots/conditional-formatting.png)

## Charts

1. Select A1:C5, leaving out the total. Choose **Analysis → Insert chart**.
2. Choose **Column**. In **Data range**, use columns for series and keep both
   label options selected. You can pick the range again on the sheet.
3. In **Series**, choose which series to include. Reorder them with the arrows
   or expand a range to edit its label cell and source values.
4. In **Elements**, add a title and choose the available axes, grid, legend and
   labels. Select **Insert chart**. One undo removes the inserted object.

![The chart wizard previewing quarterly sales and target before insertion](../docs/screenshots/chart-wizard.png)

Use **Charts** to inspect a saved chart. A linked chart follows worksheet edits.
Supported charts let you change titles, axes, scale, type and source ranges.
The wizard handles 24 series with up to 500 points each on one sheet.

| Chart | Input |
| --- | --- |
| Column, horizontal bar, line, area, stacked area | One or more series. Column and line also offer value labels, four trendline types and symmetric fixed error bars. |
| Pie | One series of values |
| XY scatter | Numeric X values and one Y series |
| Radar | Categories and one or more series |
| Candlestick | Categories and four series in open, low, high and close order |

## Worksheet drawings

Choose **Drawing → Shape** to add a page-anchored rectangle or ellipse.
The current cell supplies a starting position. Adjust the position and
size in millimetres, choose a fill and outline, and give the object a title.
Set the outline width to zero for no line. Check the preview before
inserting. Undo removes the drawing, leaving the cell values intact.

Shapes stay at the same position on the page when you insert rows.
The browser displays simple, unrotated ODS page rectangles and ellipses.
Complex paths, grouped drawings and precise stacking with other objects
remain outside this view.

### Drawing properties

Choose **Drawing → Shape** and select an object in **Drawing on this
sheet**. For shapes added since opening the workbook, **Apply changes**
updates the selected shape. Undo reverses the edit. **Use as template**
starts a separate drawing at the active cell.

A saved shape marked **(template)** supplies its basic geometry and
colours for a new drawing. The original stays in place. Check the preview
when copying a shape with unsupported features.

### Saved drawing geometry

Select a named **(saved)** rectangle or ellipse in **Drawing → Shape**.
Edit its position and dimensions, then choose **Apply changes**.
The drawing keeps its original title, style and child elements. To change
the appearance in a separate drawing, choose **Use as template**.

This works for unrotated page drawings with a unique name on the
worksheet. Protected shapes and ambiguous names cannot be changed.
Cell-anchored shapes, grouped drawings and lines are outside this edit.

### Fit and align drawings

Select a rectangle of cells before you open **Drawing → Shape**. Choose
**Fit to selection** and **Set position** to fill that area. Choose an
edge or a centre to move just one axis without resizing. Apply one axis,
then the other if needed. The fields update before you commit the edit.

Calc uses the current row heights and column widths. Later layout
changes do not realign the page drawing automatically. If another
application uses different default cell dimensions, the saved shape can
sit slightly outside the same range there.

### Straight lines

In **Drawing → Shape**, choose a descending or ascending line. Width
and height describe the enclosing rectangle. Use zero height for a
horizontal line, or zero width for a vertical line. At least one
dimension must reach 1 mm. Choose an outline colour and a positive width.

Lines stay attached to the page. Reopened lines can be used as
templates. Editing a saved line in place, arrowheads and dashes are
outside this workflow.

### Find drawings

Press **F5** and type part of the title, object name or shape type.
Choose a destination in **Drawings** to visit the cell at the upper
left of its bounding box. Navigator uses the current position, including
unsaved adjustments. It skips hidden sheets. This also works in a
read-only workbook. The drawing itself remains anchored to the page.
Read-only navigation omits chart destinations that open editing tools.

### Remove a drawing

In **Drawing → Shape**, select a drawing, choose **Remove** and check
the worksheet and object name before confirming. Undo restores the
object in its previous position. Cell contents stay intact.

You can remove new drawings and uniquely named saved page rectangles
and ellipses. Protected and rotated objects, unnamed templates, saved
lines and objects carrying identifiers for links are outside this command.

## Move pictures with their cells

An image anchored to a cell follows insertions and deletions in the
affected strip. The worksheet view and saved ODS use the same edit order,
including whole rows and columns. Undo and redo restore the anchor. A
new picture must keep its anchor cell until saved. A repeated ODS cell
template carries a single picture at the first column of its final row.
Editing inside the run and shifting that picture preserve its image file.
Range-linked embedded charts follow the same rule, including when a
frame has a fallback bitmap. Other embedded objects are still restricted.

## Insert an image

Select a cell and choose **Cells → Image…** to preview a local PNG or JPEG
up to 8 MiB. Choose the width in millimetres. Add a title and describe
the information a reader needs from the picture. The anchor cell exposes
this alternative text to screen readers, including after saving and
reopening the ODS. The image keeps its proportions,
is embedded in the ODS and follows the anchor cell as rows move. Inserting it
does not replace the cell value. Undo removes the new image. Print preview
still covers cell values and basic formatting only.

## Edit an image

Choose **Cells → Edit image**. Pick an embedded PNG or JPEG on the
current sheet. The two previews show the original and the effect.
**Invert colours** reverses the red, green and blue channels without
changing transparency. Apply changes the embedded pixels in place.
The size, anchor, title, description and cell contents stay in place.
Undo restores the original bytes before you close the workbook.

The output image is re-encoded. JPEG can lose detail and metadata may
be removed. Keep the original file for archival use. Shared images,
previews of other objects, external links and protected sheets are outside
this workflow. Use static pictures up to 8 MiB, eight million pixels
and 8,192 pixels per side. The edited file must still fit within 8 MiB.

### Picture colours

In **Edit image**, choose **Adjust colours**. Change brightness,
contrast and the red, green and blue channels from −100% to 100%.
Gamma ranges from 10% to 1,000%. Use **Reset colours** to return
these controls to their neutral values. The preview is approximate.

Apply stores the six settings in a separate ODS graphic style. The
image file stays unchanged, including JPEG data. Reopen to change the
settings again. Undo reverses them as a group. Use a single embedded
picture per frame. Shared package images and nested frames are outside
this editing path.

### Mirror a picture

In **Edit image**, choose **Flip horizontally** to exchange left and
right, or **Flip vertically** to exchange top and bottom. Apply reverses
the embedded pixels, including transparency. It keeps the frame in
place and preserves the crop margins. JPEG images are recompressed.
Use Undo to go back before closing the workbook.

### Solarization

Choose **Solarization** in Edit image. Set a threshold from 0 to 100
percent. Pixels brighter than that point have their colours reversed.
Choose **Invert the result** to reverse the other pixels instead. Each
preview starts from the current embedded picture. Only Apply changes it.

### Age a picture

Choose **Aging (sepia)** to vary the warmth of a picture. At 0% the preview
shows its original colours. At 100% it shows the full sepia effect. Calc
uses a local colour conversion. Exact shades can differ from OpenOffice.

### Picture mosaic

Choose **Mosaic** and enter tile width and height in pixels, from 1 to
1,024. Each tile averages the visible colours in its part of the original
picture. The last tile in a row or column can be smaller. Transparency
stays in place. Mosaic is a visual effect and is unsuitable for redaction.

### Posterize

Choose **Posterize** and set a maximum of 2 to 256 colours. The preview
uses a palette derived from the full picture. Very similar colours may
share an entry. A JPEG can acquire additional colours when recompressed.
Use a PNG if the exact palette matters.

### Pop art

Choose **Pop art** to rotate the visible colours in order of frequency.
Pictures with more than 256 colours use a reduced palette. A picture
needs at least two distinct colours. Fully transparent pixels do not
affect the ordering.

### Smooth a picture

Choose **Smooth** to reduce abrupt changes between neighbouring pixels.
At 100% each pixel uses the weighted mean of the visible colours in
its three-by-three neighbourhood. Lower the strength to keep more detail.
Transparent areas stay transparent.

### Sharpen a picture

Choose **Sharpen** to accentuate a detail. The strength can range from
0% to 200%. Start with a small adjustment. A high setting can make
image noise more visible.

### Remove noise

Choose **Remove noise** to reduce speckles. Each colour channel uses
the median of its visible neighbours and the original pixel. This works
best on single-pixel noise. It can also remove very fine detail.

### Picture contours

Choose **Contours (Sobel)** to show edges based on changes in brightness.
Change sensitivity from 1% to 200% and use **Invert the result** for
light edges on a dark background. Flat regions produce no contours.

### Picture relief

Choose **Relief** and set the light direction in degrees. The angle runs
clockwise from the right. Turning the angle by 180° reverses highlights
and shadows. Areas with constant brightness stay neutral grey.

### Picture mode and transparency

In **Adjust colours**, choose **Standard**, **Greyscale**, **Black and
white** or **Watermark**. Transparency runs from 0% to 100%. A fully
transparent image remains in the picture list so you can restore it.
**Reset colours** also restores the standard mode and zero transparency.
These settings affect display only and keep the original image file.
Rendered appearance can differ between applications.

### Crop a picture

Choose **Crop** in the image editor. Enter the amount to hide on each
side in millimetres. The remaining region fills the same frame. Set the
margins to zero with **Reset crop** to restore the full picture, even
after saving and reopening the ODS. The original picture remains in the
file. Cropping never removes sensitive content.

The browser preview assumes 96 pixels per inch. Physical dimensions in
the embedded file may change the visible region in another application.
Negative margins and rotated frames are outside this preview.

## Choose pivot page fields

Select a two-axis report and choose **Pivots → Page fields**. Add one
field for each filter. Only rows that match every selected text or numeric item
contribute to the result. Choose **All items** to keep a heading without
filtering that column. Check the matching row count as you choose items.
When no rows match, change a selection or use **Clear selections** to show
all rows while keeping the page headings. Use the arrows to reorder the headings or **×** to
remove one. **Update report** applies the whole change as one undo step.
With several page fields active, **Measures** shows their current values
and keeps them separate from the measures. Change filters in **Page fields**.

Double-click a page field or its item in the grid, or select it and press
**Alt+Down**. The page editor focuses the corresponding item. On the
Filter heading the same shortcut focuses the visibility checkbox. Use
**Escape** to cancel. **F2** remains available for ordinary cell editing.

Numeric choices use the underlying number. For example, a year stored as
2025 stays numeric in the report heading. Use plain numbers or text labels
for the closest match with OpenOffice.

Choose separate source columns with unique headings for the categories,
measures and filters. Reports with only one
category axis still have restrictions.

## Manage pivot reports

Select a cell inside a pivot and press **Ctrl+Alt+P**. **Reports**
opens on the pivot containing that cell, even if the toolbar is set
to another report. Choose **Source rows** from a result cell, or open
the layout, measures, items and filter tools from the same dialog.

Choose **Pivots → Reports** to see a report’s source, destination,
categories, calculations and page selections. Use **Go to report** to
select the output. To rename it, type a unique name and choose
**Rename**. Undo and Redo apply to a rename. The name is saved with
the pivot, including when you change its layout before saving.

## Include new source rows

In **Pivots → Reports**, expand **Source range**. **Go to source**
selects the original worksheet range. To include appended records, enter
the new last row number and choose **Update range**. You can also use
a smaller number to exclude later records. The report refreshes with
the same heading row, columns, category settings and filters. Undo
restores the range and report together. This applies to two-axis pivots.

## Understand a pivot result

Select a pivot cell and press **Ctrl+Alt+I** or choose **Details**.
The panel shows the source range, the order of the categories, the
measure calculations and their display settings. For supported totals
it names the subtotal groups and the grand total. Choose **Inspect
source rows** on a populated result to see the underlying records.

## Keep a pivot as ordinary cells

In **Pivots → Reports**, choose the report. Expand **Keep as ordinary
cells**, then select **Remove pivot and keep cells**. The existing cells
remain editable. They stop following the pivot source. Other reports
keep their definitions. Choose **Undo** to restore this report. Save and
reopen before reusing its old name.

## Build a pivot hierarchy

Choose **Pivots → Layout** on an existing two-axis report, including
one just inserted. Add row and column fields from the source. Order
categories from broadest to most specific with the arrows. Each axis
needs at least one category. Filter and value fields are reserved.

Use **Swap rows and columns** to transpose the categories. Group
calculations follow their fields. Removing a category or making it the
last level removes its subtotal, which the dialog flags before applying.
**Update report** checks the destination. Undo restores the previous
layout and values together.

## Refresh deeper pivots

Open a saved ODS pivot with several row and column categories and select
**Refresh pivot**. The report uses the complete category path. For
example, a city can belong to several regions without their sales
being combined. **Page fields**, **Source rows** and **Fit report** work
with these layouts. The initial checks cover three levels on each axis
and four row levels with three column levels, including two measures.

When **Data** is between categories, each measure repeats only the
lower levels in the same group. For example, placing Data between
Team and City shows all cities for Sales, then all cities for Units,
before moving to the next team.

Open **Measures** to change the orientation, choose **After** a particular
category and sort each category by a selected measure. A deeper category
is sorted within its own parent. Changing the outer subtotal settings
keeps the stored intermediate calculations.

To set calculations for an intermediate category, choose **Measures**
and tick the category by name. Use **Add function** inside its section
to show several results. Clearing one category leaves the other levels
alone. The last category on each axis has no children to subtotal.

For saved subtotals within a hierarchy, **Refresh pivot** closes each
inner group before its parent. Two teams with the same name in different
areas keep their own totals. Select a subtotal and choose **Source rows**
to see just the records in that group. Two explicit subtotal functions
intersect when the calculation and its position in each list match.
An automatic subtotal follows the calculation on the other axis.

## Refresh ranked pivot categories

In **Pivots → Items** choose a category, select **Top** or **Bottom**,
then enter a positive count and choose the measure. A tie at the cutoff
keeps all tied items. Choose **All items** to remove the limit.
Explicitly hidden items stay hidden until you show them again.

A saved **Top** or **Bottom** limit selects items within each parent
using the chosen measure. The report totals and source rows reflect the
retained groups. **Reports** shows which categories have limits.

## Refresh hidden and collapsed categories

Open **Pivots → Items** and choose a row or column category. Set each
item to **Visible**, **Hidden** or, for a parent category, **Collapsed**.
Use **Find items** to search across the list. Select **Update report**
to apply the changes for one category. **Reset** restores its previous
settings. **Show all** makes every item in that category visible.

Use the arrows in **Items** to put an item before or after another
item. The same order applies within each parent group. Clear the
search before moving items. A saved sort takes precedence. For a
measure sort choose **Field order** in **Measures** first.

A hidden pivot item excludes matching records. A collapsed parent keeps
the records in its total while hiding their lower categories. Choose
**Source rows** on the parent amount to inspect the contributing rows.
These settings are independent of the source worksheet’s row visibility.

## Choose a pivot calculation

**Analyse** and **Pivots → Measures** support Sum, Average, Min, Max,
Product, Count numbers, Count all values, and sample or population
variance and standard deviation. Count all values includes text.
Sample statistics need two numbers. A single numeric observation
returns a value error for sample statistics and zero for the population
versions. OpenOffice 4.1.17 reopens its own saved pivot value errors
as text until the pivot is refreshed. After refresh it reports error
519 with the same visible label. OpenOffice uses the same short caption
for the two variants.
Open **Measures** to check the exact calculation.

## Show pivot percentages and indexes

In **Pivots → Measures**, open **Show results as**. Choose **% of row**,
**% of column**, **% of grand total** or **Index** for each measure.
The underlying percentage is a numeric fraction. Index multiplies the
value by the grand total and divides by both its row and column totals.
A zero divisor displays a value error. Choose **Normal** to restore the
ordinary calculation.

## Show a pivot running total

Open **Measures → Show results as**, choose **Running total** and
select a base category. With years as the base, a January amount
accumulates with January in earlier years. Other categories keep
separate totals. The displayed order determines the sequence.
Select **Normal** before removing the base category from the layout.

## Compare pivot items

In **Measures → Show results as**, select **Difference from**,
**% of item** or **% change from**. Choose a base category and compare
with the previous, next or named item. Use the exact visible category
label for a named item. The other category levels define which items
can be compared. A percentage with a zero denominator shows a value
error. These comparisons leave the input values alone.

## Show multiple measures

Choose **Pivots → Measures** on a two-axis pivot. Select one to eight
measures. To compare total and average sales, use **Sales** twice,
once with **Sum** and once with **Average**. Each calculation on a field
must be different. When sorting groups by a repeated field, the first
calculation supplies the order. With two or more measures choose **Down rows**
or **Across columns**. Set **Measure position** to group results before
the categories, between two category levels or inside each category.
Use **↑** or **↓** beside a measure to move it
together with its aggregation. Tab to the button and press Enter to move
it from the keyboard. Choose **Update report** to save the order. This works for a newly
inserted report or a saved report and keeps the current category hierarchy.
To change a source value afterwards, use **Refresh pivot**. Leave enough
space for the additional cells.

With a spare text column, choose **Page field** and **Show items** to
filter the entire report before calculating its measures. Select **All
items** to retain the heading or **No page filter** to remove it. Use
**Subtotal each row group** or **Subtotal each column group** when
that axis contains two categories. Each subtotal uses the measure’s
own calculation on the original rows. Automatic group totals are separate
from grand totals. Select **Total at bottom** and **Total at right**
independently. Changing either option keeps the group subtotals and page
selection. Under **Sort groups by measure**, choose a measure
and direction for each category. Outer groups rank by their total and
members rank within each group. Choose **Field order** to clear a measure
sort. For custom subtotals, turn on the row or column group checkbox
and choose a calculation. **Add function** lets you display several in
order. Use the arrows to move them. **Automatic** follows the aggregation
of each measure and is available when one function remains. Custom
calculations include count, average, extrema, product, variance and
standard deviation. Use **Undo** to reverse a layout change. To keep a
single value, remove the extra measure with **×**. The remaining name
appears above the report. You can still set group calculations on both
axes, sort by the value, change totals and save the report. Choose **Add
measure** to restore a second value and its layout controls.

## Refresh nested reports with multiple measures

Choose **Refresh pivot** to recalculate saved reports containing more
than one value field. Tested layouts include four row levels and three
column levels. The Data
field can appear at any of these levels on rows or columns. Each measure uses its own
aggregation and totals. The existing report must have enough clear space
to grow. Saved two-axis reports can use several page fields
together. A row must match every selection. Each **All items** choice
removes just that field’s restriction. This path supports saved outer-group
subtotals. Each custom subtotal uses the original observations. A row
and a column requesting different explicit functions give a blank
intersection. The [Filter heading](#keep-the-filter-heading) can be shown or hidden.

## Locate a pivot report

Choose the report in **Pivots** and select **Go to** to jump to its
worksheet and select the report. The border and bold total cells help
distinguish two-axis results from nearby data. The active cell description
includes the pivot name and announces a grand total. These cues belong to
the worksheet view and do not add formatting edits to the saved file.

## Rearrange a pivot

In **Analyse** or **Refresh pivot**, choose **Swap axes** to exchange
the row and column fields of a two-axis report. Change **Value** to
select another measure. A new pivot can use any distinct, uniquely
named source column immediately. Unused headings remain available
after reopening. Choose **Page field** to filter a new report by another
text column, then select an item or **All items**. Select **None** to
remove that field.

For a nested report, open **Refresh pivot** and choose **Second row field**
or **Second column field**. Use both to compare two levels on each axis.
The report must use a different source field for each role. Set a page
filter after configuring the axes. Clear it before changing the axes again.
A newly inserted report can use these controls before its first save.

## Edit pivot grand totals

Choose a two-axis report and **Refresh pivot**. Toggle **Total row**
and **Total column** independently in the preview. Select **Update pivot
in this workbook** to resize the report and save the layout. The controls
also work before a newly inserted pivot is saved. Undo restores the cells
and the previous settings together. Leave room for the report to grow.

## Read pivot grand totals

When a report shows several measures down rows or across columns, each
measure has a bold grand total. The active cell description identifies
the report, the grand total and its measure where the total specifies
one. Page selections appear above the report frame. This presentation
applies to supported two-axis reports.

## Filter the pivot source

Choose **Pivots → Filter**. Add a condition and choose a source column,
a comparison and an input. **Add AND condition** narrows a group.
**Add OR group** accepts another set of matching rows. The count is
shown before page selections. Select **Update report** to apply or
**Clear filter** and then **Update report** to remove the filter.
To start from a worksheet, expand **Load conditions from cells**.
Enter a workbook name or a [criteria range](#filter-with-a-criteria-range)
such as N1:O3 on the source sheet. Choose **Load conditions**, review the
groups and the match count, then choose **Update report**. The saved
report stores the conditions. Reload the cells to pick up new limits.
For example, choose **Text differs** and enter North to exclude that
region, or **Text at or after** to set an inclusive lower bound.
These comparisons use the browser's sorting language. Numbers and
blank cells are excluded from ordered text comparisons.
Use **Match case in text conditions** to compare the exact spelling of
a pivot item. In these reports, labels differing only by case share
the spelling of the first occurrence in their column. For example, if
North comes before north, both contribute to the North group. Original
spellings remain visible in the source rows.
The source worksheet stays visible and unchanged.

## Keep the Filter heading

In **Pivots → Page fields**, turn **Show the OpenOffice Filter heading**
on or off. Choose **Update report** to save the layout change with any
page selections. Use **Undo** to restore both together.

For supported saved layouts, **Page fields** and **Measures** keep the
OpenOffice **Filter** heading above the page selections and leave a
blank line before the data. The heading is a label in the browser.
Choose page items in **Page fields**. Saved source filters are applied before the page selections. Supported
conditions include numeric and text comparisons and groups of
conditions joined by AND or OR. Filtering also affects the matching
record count and **Source rows**. Unsupported combinations are skipped
as a whole to avoid presenting an unfiltered total.

## Read group subtotals

On nested pivot layouts, supported group subtotal captions and their
values appear in bold. The active cell description includes the group
on each axis, including at subtotal intersections. This uses the standard
report captions. Renamed or translated captions may not be recognised.

During navigation the focused grid cell carries pivot context. The
additional live announcement is off by default for these cells. Choose
**View → Extra cell announcements** if your screen reader needs it.

## Fit a pivot report

Choose a report in **Pivots** and select **Fit report**. Calc goes to
its sheet and widens columns for the visible labels and numbers inside
the report. It leaves wider columns alone and ignores hidden cells, merged
cells and content outside the report. The new column widths apply to the
whole worksheet and save with it. One **Undo** restores the previous widths.

## Inspect a pivot total

For a saved two-axis report, select a populated result and choose
**Pivots → Source rows**. You can also double-click an amount or press
**Alt+Down** on it. This includes group subtotals and grand totals.
Press **Escape** to return to the grid. Use **F2** to edit a cell.
Page fields apply together. Before showing records Calc compares the
current grouping with the worksheet. If a source edit changed the report,
refresh it first. Layouts that do not match the calculated grid are
excluded. The source list shows all records matching the group, including
records with blank measure values.

Select a **Source row** number to go to the original record. Its number
is the worksheet row even when a page filter has skipped other rows.
**Go to** returns to the selected pivot. The row numbers are navigation
controls and are omitted from the exported data.

Type part of a cell value in **Find in source rows** to narrow the list
across all pages. Row numbers still refer to the original worksheet.
**Save matches as ODS** exports just those rows. Clear the search to
restore all matching records. Search and export require a complete
record set within the viewer’s one-million-field limit.

In **Analyse**, choose a row group, pivot column and value field. Select
an underlined amount to inspect the underlying records in source order.
Active filters and page selections apply. Choose **Save details as ODS** for
a separate snapshot or **Back to pivot** to continue. The view pages through
100 records at a time and limits retained results to one million fields.

In the North/Q1 example, OpenOffice read the two exported rows and
refreshed the pivot total to 15. The separate native drill-down API
returned an empty list, so that API comparison remains unresolved.

## Fit a chart trendline

Select a labelled range and create a column or line chart. On the last
wizard screen select **Trendlines** and choose Linear, Logarithmic,
Exponential or Power. The preview and **Charts** show an equation, sample
count and R² when defined. Category positions start at 1. Exponential and
power fits use positive observations and report R² on the log scale.
Missing values keep their category positions but do not enter the fit.

## Highlight a data point

In **Charts**, choose a linked column or bar chart, its series and a data
point. Choose a fill and optionally set the outline colour and width.
Use 0 mm for no outline or choose a width up to 5 mm. Under **Point
label**, choose the category, value, both, neither or the series default. Select **Apply
point**. Other bars keep their colours and outlines. The change is undoable and travels in the ODS chart. Save and
reopen before removing a series after point edits. The editor supports
the first 500 points of a linked series with simple data-point markup.

## Move or resize a chart

For a page-anchored chart, drag its title strip to move it or its lower-right
corner to resize it. Escape cancels a drag. You can also choose **Charts →
Position and size** to enter millimetres, including when panes are frozen.
Undo restores the previous position and size. Cell-anchored charts keep their
original anchors and are excluded from these controls.

## Point to a formula range

Type `=SUM(` and drag over the cells to include. Finish with a closing
parenthesis and Enter. You can also click a cell after an operator or
select an existing reference in the formula bar and drag a replacement.
The purple outline shows the current operand. Your formula stays in its
original cell. Escape discards the draft.

## Insert special characters

Choose **Ω** on the formula bar. Pick a symbol, space, hyphen or direction
mark, or enter a hexadecimal Unicode value such as **U+03C0** for π.
The code point identifies the character even when it has no visible glyph.
Choose **Insert** to replace selected text or add the character at the
cursor. From the grid it appends to the active cell. Check the draft and
press Enter to commit or Escape to discard it. Normal input rules apply.

## Focus the address or formula bar

From the grid, press **Ctrl+Shift+F5** to select the name box. Type
a cell or range address and press Enter. **Ctrl+Shift+F2** puts the
cursor at the end of the current cell's formula or value. Edit the line
and press Enter to accept or Escape to cancel. **Ctrl+F2** still opens
the function picker. Some browsers reserve keyboard shortcuts.

## Build a cell address

`=ADDRESS(2;3;1;0)` returns `R2C3`. A fourth argument of zero uses
R1C1 notation. Relative components are offsets. In D4,
`=INDIRECT(ADDRESS(-2;-1;4;0);0)` returns the contents of C2.
For A1 notation, use a nonzero fourth argument or leave it out.
Sheet names with spaces or apostrophes are quoted automatically.

## Cycle reference anchors

While editing a formula, place the cursor in a reference or select a
range in the formula bar or cell editor. Press **Shift+F4** or **F4**
to cycle A1 → $A$1 → A$1 → $A1 → A1. The draft stays open for further
editing. Quotes, sheet names, function names and unrelated cells are kept.

## Enter a formula

Select a column of numbers or the blank cell below it and choose **Σ**
(Alt+=). A horizontal selection writes the proposal to its right. Calc
suggests SUM or SUBTOTAL for filtered rows and refuses to overwrite a total.
Check the range in the formula bar, then press Enter or click the check mark.
Escape or the cross discards the draft.

Choose **ƒx** (Ctrl+F2) to search the engine’s function names. A selected
range supplies the argument. In a formula, select text to wrap it in a
function. The equals button starts a new formula.

## Edit and recalculate

| Action | Control |
| --- | --- |
| Select a cell or range | Enter an address such as `B2:D6` in the name box |
| Edit a cell | F2 or the formula bar |
| Undo or redo | Ctrl+Z or Ctrl+Y, up to 200 steps |
| Fill down or right | Ctrl+D or Ctrl+R |
| Refresh volatile functions and dependants | F9 |
| Recalculate all formulas | **Recalculate all** or Ctrl+Shift+F9 |
| Enter a live array in a blank block | Ctrl+Shift+Enter, up to 4,096 cells |

Copy adjusts relative references. Cut moves the cells and updates references
to them, including across sheets. Use **Sort options** for a second key,
headings or case-sensitive comparisons. Drag column boundaries or choose
**Row height** to set dimensions. Protected sheets refuse edits.

On open, Calc compares recalculated results with values stored in the file.
A difference can mean that the file contains an old result. If Calc cannot
read a formula, it may refuse to save after a structural change. Undo the
row or column change before saving in that case.

## Print a selection or selected sheets

Press Ctrl+P in the grid or choose **Workbook → Print…**. Pick **Selection**
or **Selected sheets**, check the preview and choose **Print…** for the
browser print dialog. **Set selection as print area** saves one rectangle
for this sheet in ODS. **Clear print area** restores the used cells.

The preview shows cell values and basic formatting. You can
[add separate print ranges](#print-separate-ranges-on-a-worksheet),
[repeat headings](#preview-repeated-headings) and
[split sections at manual breaks](#preview-saved-page-breaks). Each sheet
uses its own row visibility. Preview supports 25,000 cells in total and
up to 48 columns per section, including headings. Conditional formatting
on other sheets can differ. Page styles, charts and drawings are omitted.

## Recover an interrupted workbook

Use **Workbook → Recovery… → Enable for this workbook** to keep one
automatically updated local ODS copy for this editing session. Wait for
**Copy saved**. After reloading or reopening Calc in the same browser
profile and site, choose **Recovery…** and confirm **Restore**. The document
opens as a new unsaved copy. No earlier save destination is reused.
The title shows an asterisk and Calc warns before replacing the workbook.
Save it to a local file. Restoring leaves the recovery snapshot in the list.

To keep a file without replacing your current workbook, choose
**Download** beside a recovery entry. This sends the last stored snapshot
to your browser as an ODS file and leaves your current edits and undo
history in place. Check the timestamp if a new copy is still being saved.

Recovery is off by default. It stores committed edits after a short pause
in IndexedDB. Anyone with access to the profile can read these copies.
Stopping automatic copies keeps the last one. Choose **Delete** twice to
remove it. Storage limits, clearing browser data and private sessions can
make copies unavailable. Recovery omits unsent typing and undo history.

## Excel tab colours

Direct RGB tab colours carry over between an Excel copy and the ODS
working document. In **Sheets**, select a visible or hidden tab to
change or remove its colour without changing its visibility. Excel
theme, indexed and tinted tab colours are outside this import path.

## Colour a sheet tab

Choose **Sheets…** beside the tabs. Pick a worksheet and select a colour.
Choose **Set colour** to show a stripe below the sheet name or **Remove
colour** to restore the default. This works on hidden tabs without
changing their visibility. The colour survives Undo, Redo and an ODS
save. The sheet name and active tab indicator stay readable.

## Hide and show sheets

With more than one worksheet, choose **Sheets…** beside the tabs.
Pick a worksheet and choose **Hide sheet**. To restore one, select
its hidden entry and choose **Show sheet**. One worksheet must stay
visible. Undo and redo restore the visibility change.

Hidden worksheets still calculate. Their data remains in the ODS.
Hiding a tab does not protect the data. Calc skips hidden tabs in sheet
navigation, workbook search and print selection. This covers direct
OpenDocument sheet display properties. Inherited visibility and other
file formats need separate checks.

## Insert sheets

Use **+** beside the sheet tabs to add a blank worksheet. To name it
immediately or add several sheets, choose **Insert…**. A batch uses
automatic names and opens its first new sheet. Sheets are appended
at the end. The workbook limit of 256 includes scenario sheets.

One Undo removes the insertion after any later edits have been undone.
Redo brings the sheets back. Imported sheets are outside this history.

## Rename a sheet

Double-click the active sheet tab, choose **Rename…** beside the tabs or
press F2 on a focused tab. Enter a unique name. Formula references, workbook
range names and linked charts follow the sheet through undo and ODS save.
Quoted text such as an address inside INDIRECT stays literal.

## Create names from headings

Select the labels and data together. Press **Ctrl+F3** and choose
**Create from headings**. Use the top or bottom row for column names,
or the left or right column for row names. Check the preview and choose
**Create names**. Undo removes the group in one step.

Try **Unit Cost** in A1 and numbers in A2:A5. Select A1:A5, use the top
row, then enter `=SUM(Unit_Cost)` outside the selection. The name covers
A2:A5. Blank headings are skipped. A duplicate or reserved name stops
the whole batch so you can correct the labels first.

## Insert a name in a formula

While editing `=SUM()`, put the cursor between the parentheses and press
**Ctrl+F3** or click the arrow beside the address box. Type part of a
workbook name. Check the worksheet and address, then press **Enter** to
insert the name. Your formula stays open for editing. Select an existing
argument first to replace just that argument.

Outside the editor, choose **Named ranges → Insert name** to start a
formula. Cancel leaves the cell unchanged.

## Paste a list of names

Select a blank starting cell and choose **Ctrl+F3 → Paste list**.
Check the destination, then choose **Paste list**. You get one row for
each supported workbook name. The second column contains an absolute
address stored as text. The addresses do not run as formulas or update
if a name later moves. Undo removes the complete list.

## Named ranges

Select cells, press Ctrl+F3 or choose the arrow beside the address box.
Define a name such as **Sales** and use it in a formula such as
`=SUM(Sales)`. Type a name in the address box to navigate to its cells.
Choose an existing name to update its worksheet and bounds or confirm
deletion. Undo and redo include dependent formulas. The editor handles
workbook-scoped rectangular ranges on one sheet.

## Merge cells

Select a rectangle and choose **Cells → Merge cells**. Only the top-left
cell can contain data. Move other entries first. Select the merged cell
and choose **Unmerge** to restore the individual cells. Both commands
support undo, redo and ODS save. Merges are limited to 100,000 cells and
cannot overlap another merged range or a native array.

## Freeze panes

Select B2 and choose **Columns & panes → Freeze panes** to keep row 1
and column A visible as you scroll. A2 freezes just the top row. B1 freezes
just the first column. Select **Unfreeze** to clear both axes. Pane changes
belong to the active sheet and support undo, redo and ODS save.

## Repeat the last search

After finding a cell, close Find and press **Ctrl+Shift+F** to jump to
the next match. The search uses current values with the previous search
options. It wraps at the end and keeps a selection-only search inside its
original rectangle. It never repeats a replacement. Opening a different
workbook clears the shortcut’s search history.

## Find and replace

Choose **Calculated values** to find results such as 42 or #DIV/0!,
including on other sheets. This searches the engine's result text before
custom cell styling. Values are read-only in Find. Clear the option to
search the original formulas and entered data.

Use **Find** or Ctrl+F to search the current sheet, including formula input.
A selected range limits the search until you clear **Selection only**.
**Next** and **Previous** wrap in sheet order. Choose **Match case** or
**Entire cell** to narrow results.

Ctrl+H opens text replacement. **Replace all** changes literal text cells as
one undoable edit. A replacement starting with an equals sign stays text.
Numbers and formulas need individual edits. Replace checks literal text
against the destination rules, including a list or a formula that changes
during the same replacement. One Stop failure rejects all changes. Narrow the
range if there are more than 100,000 matches.

## Consolidate ranges

Select an empty destination such as E1. Choose **Analysis → Consolidate**.
Enter one range per line, for example A1:B3 and Sheet2.A1:B3. Choose Sum,
Average, Minimum, Maximum, Count numbers or Product. For each position,
Calc inserts a formula linked to the matching cells in all source ranges.
Undo removes the result in one step. Use 2–32 ranges and at most
10,000 result cells from 100,000 source cells.

To match by label, select **Row labels in first column**, **Column labels
in first row** or both. Ranges can have different sizes on a labelled
axis. Labels must be unique within each range and match exactly between
ranges. The first occurrence determines the order. An intersection with
no source stays empty. Amounts recalculate when values change. Rebuild
the consolidation after changing label text or adding categories.

## Preview a local macro

Choose **Analysis → Macro**, paste one Basic Sub or load the example,
and select **Preview**. Review each old and new value, then choose
**Allow and run once**. Undo reverses the entire operation.

The restricted interpreter recognises up to 100 distinct literal assignments
to `ThisComponent.CurrentController.ActiveSheet.getCellRangeByName("B1").Value`
or `.String`. It parses the source in an isolated worker. The engine accepts
only the reviewed values. Text beginning with an equals sign stays text.
No embedded scripts, file access, networking, program launches, loops or
general Basic/VBA execution are provided. Source is discarded on close.

## Cached DDE values

The offline engine can read a single saved number or text value from a
matching ODS DDE cache. It never starts a service or refreshes a DDE request.
A missing cache returns #N/A. Treat saved values as potentially stale.
A file opened in another application is subject to that application's own
link settings. Use the local range picker for deliberate file updates.

## Refresh a linked ODS range

In a workbook with a saved area link, choose **Linked data → Refresh range**.
Check the source range and destination, select a local ODS file and choose
**Read file and refresh**. Only the calculated values move into the destination.
Undo restores the previous values. The source file must be chosen again
for each refresh. No embedded URL is opened.

This handles fixed-size ranges of up to 100,000 cells from one local ODS
up to 32 MiB. Use a destination without structural edits, merges, formulas
or validations. Automatic updates, DDE and remote URL retrieval stay off.

## Record cell entries

In **Review → Record entries**, enter an optional author and choose
**Start recording**. Enter a value in the grid or formula bar. Each
supported replacement adds one review step, even if you change the same
cell several times. Undo and redo move the value and its record together.
Choose **Stop recording** to finish. Save as ODS to keep the history.
Opening a workbook starts with recording off.

Try this with 4 in A1 and `=A1*7` in B1. Start recording, then change A1
to 8 and then 9. Undo restores 8 and the result 56. Redo returns 9 and 63.
Save and reopen. In **Changes**, reject the latest step to see 8 again.

The recorder also tracks supported single-cell formulas, including a
formula replaced by a number. For example, enter 4 in A1 and `=A1*7`
in A2. Start recording, change A2 to `=A1*8` and then to 20. Reject the
latest step to recover `=A1*8`. A change in A1 will update A2 again.

This mode does not record series generation, formatting or structural edits.
Stop recording to type a formula in a validated cell or edit several sheets at once.
Matrix formulas and expressions that cannot be parsed are outside this mode.
Protected or unsupported change histories cannot be extended here.

### Recording authors

**Recording author** applies to entries you make while recording is
on. **Author for next change** in Review applies when you record a
replacement there. Check the name before each decision. These optional
names are stored in the spreadsheet and can be read by anyone who opens
it. They do not verify a person's identity.

### Recording status

When recording is on, the status bar shows **Recording** and the author
you entered. Select that button to stop. On narrow screens, hover over
the shortened label or use its accessible name to read the full author.
If the status bar is hidden, use **Review → Stop recording**.
Stopping keeps the changes you already recorded.

### Record validated values

Type a value in a validated cell with **Record entries** on. A Stop alert
leaves both the cell and its history unchanged. For a warning or information
message, decide whether to keep the entry. Calc checks the rule again
before recording it. Undo reverses the value and history together.
If a rule cannot be checked safely, finish the edit with recording off.

### Record a text paste

Start recording and paste a block of tab-separated text from outside
Calc. Each changed cell gets its own review step. A single Undo removes
the paste and those steps together. Existing pending edits stay linked.
On filtered sheets select enough visible rows for complete blocks.
An invalid destination or unreadable formula stops the whole paste.

The limit is 10,000 pasted cells and 10,000 active review records.
Stop recording for cut. If copied text
matches the last internal copy exactly, Calc treats it as an internal
copy. The existing validation rules still apply.

### Record a copy

With recording on, copy cells and use normal Paste. References adjust
as they do in an ordinary copy. Each changed destination cell gets a
review entry. Undo reverses the copy and its records as one action.
Review decisions restore contents only. Use Undo to reverse changes
to formatting, notes or validation rules. The destination must fit the
remaining review limit. Native arrays and automatic filter output are
outside this recording mode.

### Record Paste Special

With recording active, copy cells, select the destination and use Paste
Special. Choose values, links or arithmetic. Each changed destination
gets a review step. Transposed results use their destination addresses.
Skipped blanks and rows excluded by a filter get no entry. Validation
still runs on the proposed result. Undo restores the contents and
history together. The 10,000-cell review limit applies.

### Record a fill

With recording on, use Fill Down, Up, Right or Left. Calc adjusts the
formula for each destination and records changed cell contents. Undo
reverses the whole fill. Review can restore one destination at a time.
The limits for recorded copies apply. Dragging the fill handle, generating
a series and filling multiple sheets are separate operations.

### Record cleared cells

With recording active, select cells and press **Delete** or **Backspace**.
One Undo restores all cleared entries. After saving as ODS, **Changes**
can restore individual previous values or formulas. Blank cells do not
add review records. The limit is 10,000 populated cells and the remaining
capacity of the review list. Clearing includes hidden rows and columns
inside the selection. Native matrix cells cannot be cleared in this mode.

## Undo and redo from buttons

After closing Review, press **Ctrl+Z** to undo the decision even when
focus returns to the toolbar. **Ctrl+Y** and **Ctrl+Shift+Z** redo it.
These keys also work from the sheet tabs, status buttons and toolbar
scroll arrows. On a Mac, use Command in place of Ctrl. Editors and
dialogs keep their own key handling. Read-only mode stays locked.

Calc keeps review decisions in its workbook undo history. In our
OpenOffice comparison, Reject All left no undo action.

## Review tracked cell changes

> **Keep your original file.** Record each replacement before editing the same
> cell again. Calc does not record every edit automatically.

Open an ODS workbook with pending cell edits. **Review → Changes**
shows the sheet, cell, author, date, previous value and current entry.

Pending edits have a purple triangle at the top left of visible cells.
If you replace or clear a pending value without recording it, the
triangle changes to an orange square. The active cell description
announces the unrecorded edit. Review the replacement before saving.
Ordinary cell notes retain their separate marker at the top right.
Uncheck **Mark pending cells on the grid** in Changes to hide the
markers for this view. Filters narrow the list only. The active cell's
accessible label includes its pending status and author when available,
even if the visual markers are off.

Use **Find changes** to narrow the list by sheet, cell address, author,
or date. Enter several terms to match all of them, such as `Sheet1 A1`.
The search ignores case. It matches parts of words and addresses, so
check the selected cell before deciding. Clear the search to see all
pending cells. Search terms stay in the dialog.

Use **Author** to choose one exact name or **(No author recorded)**.
Only the latest pending step for each cell contributes to this list.
If deciding a change removes the last match, the filter stays in place
until you choose a different name or clear the filters.

For an exact range, select a cell or a rectangle before opening Changes.
Check **Only** beside the sheet name and address. This limits review to
that rectangle on the active sheet, even with other sheets marked.
The selection filter and search work together.

**From** and **Through** include the dates you enter. Leave either end
blank for an open interval. Calc uses the day written in each record.
Changes without a usable date appear only when both dates are blank.
**Clear filters** shows the whole list again.

Choose **Show cell** to close the dialog and focus the selected change
in its worksheet. This leaves the decision pending and selects just
that sheet. If the sheet, row or column is hidden, show it first.

**Accept** keeps the current entry. **Reject** restores the previous
value and recalculates dependent cells. Each decision can be undone
or redone and is saved with the original ODS change record.

If you replace a value under review, Calc stops the ODS save and keeps
your edits open. [Record the next change](#record-the-next-change)
to keep both steps. Alternatively, undo your edit, accept or reject
the pending change, then reapply your edit and save.
Resolve pending changes on a sheet before inserting or deleting rows
or columns there. The same check applies to ODS recovery copies,
version exports and spreadsheet templates.

**Linked edits.** For a sequence of pending value changes imported from
ODS, the list shows the latest step for each cell. **Reject latest**
restores the preceding value and exposes the earlier step for review.
**Accept chain** keeps the current value and accepts the preceding
pending edits to that cell together. Undo reverses the entire decision.
For example, rejecting 8 to 9 in the sequence 1 → 8 → 9 restores 8.
The same cell stays selected in Changes to show the earlier step from 1 to 8.

When a tracked step contains a supported earlier formula, **Previous
value** shows its expression. Reject restores the formula and recalculates
it from the current cells. For example, rejecting a replacement for
`=A1*8` when A1 contains 5 restores a result of 40, even if the file
recorded an earlier result of 32.

Protected histories, ambiguous links, matrix formulas, missing or
mismatched formula addresses and structural changes are outside this
editor. Resolve pending formula steps before renaming a sheet or moving
rows, columns or cell ranges. If necessary, undo those structural edits
before reviewing or saving.

### Resolve a blocked save

If a save fails while you have unrecorded replacements, select
**Review unrecorded edits** in the status message. Check each replacement
and decide whether to record it. You can also close Review and undo the
edit. Save again after resolving the problem. No file is overwritten
automatically. If the message has gone, use **Review → Changes** and
select **Unrecorded edits only**.

### Find unrecorded edits

If saving stops because you edited a cell with a pending change, choose
**Review → Changes → Unrecorded edits only**. This includes cells you
cleared. You can still narrow the list by author, date, selection or text.
Use **Record next change** to keep a replacement. It then leaves the
filtered list. Choose **Clear filters** to see all pending cells again.
Recording a replacement adds a step and leaves it pending for review.

### Review matches

With two or more matching cells, choose **Accept matches** or
**Reject matches**. Check the count and addresses before confirming.
Narrow the filters first if you need a smaller selection. The decision
applies to the whole matching list, including matching cells outside the
visible grid. Undo or redo reverses or reapplies it in one step.

Reject restores the previous value once per matching cell. An earlier
edit can then reappear for review. Accept keeps the latest value and
accepts all earlier steps in that cell, including steps that would not
match the current filters. If a target cannot be reviewed, the group
is left unchanged. Read-only workbooks offer inspection only.

### Reject all steps

When a match has linked changes, choose **Reject all steps in matches**.
Check the listed addresses. The command restores each matching cell to
its value or formula before the earliest pending edit. It includes earlier
steps by other authors even if the filter excludes those authors. A cell
with just one pending step also returns to its original contents. Undo
reverses the decision for the whole selection. To go back only one step
per cell, use **Reject latest** or **Reject matches** instead.

### Review comments

In **Review → Changes**, choose a pending edit, then **Add comment**
or **Edit comment**. Apply stores the text on that specific change.
It leaves the cell value and any ordinary cell note alone. Apply an empty
comment to remove it. Undo or redo a comment separately from accepting
or rejecting the edit.

**Find changes** also matches comment text. Comments are visible in
read-only review. Editing a comment replaces its paragraphs with plain
text, up to 4,096 characters. Original formatting is retained for comments
you leave alone. Protected or incomplete histories cannot be annotated here.

### Record the next change

If a pending edit changed 1 to 8 and you enter 9, open **Review → Changes**
and choose the cell. Check the later edit, optionally enter an author
and select **Record next change**. Save the ODS file. After reopening,
**Reject latest** restores 8 and lets you review the change from 1 to 8.
Undo reverses the recording separately from the edit.

This works with ordinary values, blanks and supported formulas on
pending cells. A previous formula is recalculated in a temporary copy
with the current inputs. Its result may differ from the one you saw
when you first edited it. The live sheet keeps your replacement.
Structural changes, unsupported expressions and volatile formulas can
prevent recording. The temporary copy is limited to 250,000 cells.

Only the current replacement is recorded. Record each step before making
another or [start recording](#record-cell-entries) before the first edit.

## Inputs on protected sheets

When you open a form read-only, **Cell details** lists workbook access
and the cell’s own protection separately. An unlocked input stays
read-only until you choose **Edit a copy**. Locked cells stay protected
in that copy.

In the read-only toolbar, choose **Inputs** to locate an entry field
before making a copy. After navigation, **Edit a copy** keeps the same
cell selected and leaves the original document untouched.

Choose **Mark inputs** on a protected sheet to outline editable cells
in green. The dashed outlines are a viewing aid. They do not change
cell formats or appear in printed output. Select the button again to
hide the outlines. Opening another workbook resets this choice.

**Inputs** lists editable ranges on the current protected worksheet.
Type a cell address such as **D1** or **$D$1** to go straight to that
input, even within a larger range. Press **Enter** to jump. A partial
address or a range filters the list instead. Press **Down** to choose
a range and **Go to input** to reach its first visible input. Each page
contains up to 100 ranges. Hidden rows and columns are skipped.

Press **Tab** on a protected sheet to visit the next visible unlocked
input, working from left to right and then down the rows. **Shift+Tab**
moves backwards. At either end, navigation wraps to the other end.
Tab also commits a valid entry before moving. Arrow keys still let you
inspect locked cells.

On a protected ODS worksheet, select an input and look for **Unlocked input**
in the status bar. Enter text, numbers or a formula, paste tab-separated
values, or clear an unlocked selection. A paste or deletion that includes
a locked cell is refused before writing. Formula results still recalculate.
Sheet protection, structure and formatting remain in place.

Calc recognises explicit unlocked cell styles, including inherited styles,
row defaults and column defaults on declared cells. Unresolved styles stay
locked. You can remove [passwordless sheet protection](#protect-one-worksheet).

## Saved scenarios

Select a rectangular range of inputs, then **Analysis → Scenario**.
Choose a unique name and optionally add a description. **Capture** keeps
the current values, including blanks, as a fixed set. Change the inputs
and capture another set to compare outcomes. Each capture can be undone
and redone. Save to ODS to share the scenarios.

Open an ODS workbook containing scenarios. On the base sheet choose
**Scenarios → Switch scenario**, select a saved set and check its changing
cells. **Apply scenario** loads the inputs and recalculates the sheet.
Undo and redo include the active scenario. When a departing scenario uses
copy-back, changes to its input cells are saved into that set.

This handles existing worksheet scenarios with up to 100,000 transferred
cells. Use ranges without merges or array formulas.
Use literal inputs for capture. Keep the formulas that depend on them
outside the selection. New sets leave styles in place and do not copy later
edits back automatically.

Insert or delete whole rows and columns before or within the inputs.
The saved ranges and their alternate values follow the cells, including
before the first save. One Undo restores the whole change. The editor
refuses to remove a complete scenario range or push it off the sheet.

## Integer solver

With A1 and B1 both set to 1, enter `=A1*5+B1*4` in C1 and
`=A1*3+B1*2` in D1. Select C1 and choose **Analysis → Solver**.
Maximise C1 by changing A1:B1 from 0 through 4 with D1 at most 11.
**Preview** gives A1 = 1 and B1 = 4, with an objective of 21. **Apply**
changes both inputs in one undoable step.

This exhaustive search uses one or two adjacent integer inputs, a common
interval, one numeric constraint and stable numeric formulas. It stops
at 10,000 combinations, 250,000 cells or two million formula evaluations
estimated from the formula count times the number of combinations.
Continuous optimisation and saved solver models remain open.

## Goal Seek

Enter a number in A1 and `=A1*2+5` in B1. Select B1, then choose
**Analysis → Goal Seek**. Set the target to 25 and the changing cell to A1.
**Preview** proposes 10 without editing your sheet. **Apply** makes a normal
edit that you can undo. Cancel leaves the workbook unchanged.

The formula and one numeric or empty changing cell must be on the current
sheet. The preview uses a calculation copy for up to 250,000 populated cells.
Volatile or unsupported dependencies, invalid input and failure to converge
produce a diagnostic. The search can find one local solution. It cannot prove
that a function has no solution.

Choose **Cells → Double underline** in Format or use **Ctrl+1**.
Clearing **Double underline** keeps a single line. Clear **Underline**
to remove both. The grid and ODS keep the distinction.

## Align and indent cells

Select one or more cells and use **Alignment** to place the contents
at the left, centre or right. **Justify** wraps text and expands spaces
between words except on the last line of each paragraph. Increase the
row height to see additional lines. **Increase indent** and **Decrease
indent** change each cell by ten points and switch it to left
alignment. Indentation stops at zero or 900 points. Undo restores
the previous settings in one step.

## Format a table

Select at least three rows and three columns including the headings.
In **Format**, choose **AutoFormat**. Preview Forest, Ocean or Monochrome,
then choose whether to emphasise the first column, alternate row fills
and add borders. **Apply format** changes the entire selection in one
undo step. It preserves formulas, number formats and column widths.
These are three local palettes. Loading and saving custom AutoFormat
presets, automatic sizing and the complete desktop gallery remain open.

## Filter with a criteria range

Select a table with column headings, choose **Analyse**, and expand
**Advanced filter from cells**. For example, enter this in E1:G3.

| Region | Amount | Amount |
| --- | --- | --- |
| North | >=10 | <=20 |
| South | <=5 | |

Enter **E1:G3** as the criteria range and choose **Load conditions**.
The preview includes North amounts from 10 to 20 and South amounts up
to 5. Check the results and choose **Apply filter to sheet**. Loading
replaces the conditions in the preview. Until you apply, it leaves
the worksheet alone.

You can also define a name for E1:G3 with **Ctrl+F3** and type or pick
that name in **Criteria range**. To copy matches, define a separate name
for a single starting cell. Choose it in **Named destination**, check
the displayed sheet and address, then choose **Copy matching rows**.
Changing the sheet or address switches back to manual entry. A remembered
output uses the resolved address and conditions, so changing either name
later does not retarget the saved filter.

For text comparisons, enter a condition such as `<>North` or `>=South`
below a heading. You can also choose **Does not equal text**, **Text before**
or **Text after** in the condition list. Turn on **Match case** to distinguish
uppercase and lowercase. Ordered text filters skip numbers and empty cells.
The browser's sorting language can affect accented letters and punctuation.

If copying would overwrite values or formulas, Calc shows the destination
and the number of occupied cells. Choose **Cancel** to keep the preview and
change the destination, or **Replace cells** to continue. Undo restores
the previous values. A manual refresh can reuse its own saved output area.
The count excludes formatting and comments on otherwise empty cells.

Use up to eight conditions. Repeat a heading to set multiple limits on
one column. A blank criterion is ignored. Use literal text, numbers with a decimal point or dates in YYYY-MM-DD
form. For example, type `>=2024-02-29` below a date heading. The filter
uses your workbook's date origin and displays the resulting serial number.
To filter times, use a limit such as `>=6:00` or `<18:00:15`.
The end-of-day limit `24:00` means one whole day. The comparison uses
the full cell value, including any date portion.
An invalid date or time leaves the existing preview unchanged. Criteria are read once from a visible, unprotected
sheet. Reload to pick up later edits. Regular expressions, localised date
comparisons and live links to the criteria range are outside this route.

## Leave input cells editable

Before protecting the worksheet, select the input cells and open
**Format → Cells**. Under **Sheet protection** choose **Allow input**,
then **Apply**. Choose **Sheets → Protect sheet**. The selected cells
accept input while formulas elsewhere stay locked. Use Tab to move
between available inputs. To reverse the choice, unprotect the worksheet,
select the range and choose **Lock cells**. Clearing formatting also
resets an editable cell to locked. Save as ODS to keep the settings.

## Use Calc offline

1. Open [Use offline](https://office.harten.io/apps/calc/offline/) while connected.
2. Choose **Enable offline access** and wait for **Ready offline**.
3. Bookmark the setup page or use the browser's install option if offered.
   Choose **Open offline Calc**. Open your workbook from the device.
4. Save an ODS copy. The app cache does not store workbook edits.

In the offline editor, the **Calc** link opens the setup page in another tab.
Offline access applies to this browser and device. The setup page can
remove the app files without deleting saved workbooks or recovery copies.
Use **Check offline files** before disconnecting or while offline. Calc
compares the local app files with the release checksums. If files are
missing or damaged, reconnect and choose **Enable offline access** again.
This check covers app files only. Keep your own copies of spreadsheets.
If the browser clears its cache, reconnect and enable offline access again.
If registration is unavailable, use **Download standalone Calc** on
the setup page. Open the downloaded file in a desktop browser to run the
embedded calculation engine offline. Download it again for updates.

## Leaving a tab with unsaved edits

An asterisk in the title indicates an edited cell or unsaved workbook.
After you interact with the page, Calc asks the browser to warn before
leaving or reloading a tab with these changes. A completed direct save
or undo back to the saved version clears the warning. Downloads keep the
warning because the browser cannot confirm that the file was kept.
Check the downloaded copy before leaving.

The browser controls the warning. It may be unavailable on mobile or when
an app is terminated. Keep a saved copy and consider local recovery.

## Open a stored version

Use **File → Versions** to see the history embedded in the original
ODS file. Select a version to read its comment, then choose **Open
read-only**. This replaces the current view. Save any pending edits
when prompted. To return to the latest version, open the original file
again. Local browser recovery copies are listed separately in **Recovery**.

Select a range on the current sheet and choose **Compare selection**
to check up to 10,000 cell results against a version. The other sheet
must be visible, unprotected and have the same name. The report lists
up to 200 differences in row order. Numbers use their underlying values.
By default the comparison excludes formula text, formatting and tracked changes.
Time-dependent formulas may differ when recalculated. No cells are changed.

### Compare with another file

Select the cells to check and open **File → Versions → Compare with file**.
Choose an ODS, OTS or XLSX file up to 64 MiB. The same selection and
sheet-name rules apply. The comparison uses the other workbook’s
calculated values and includes your current unsaved edits. You can use
it even if the active workbook has no stored versions. It does not
record changes, merge the files or add the other file to Recent.

### Compare formulas

In **File → Versions**, check **Include formulas** before comparing
the selection to another file or a saved version. Two cells can show the
same result even if one uses a different formula or a constant. The
report includes those differences and shows both formulas alongside
the values. Switching modes clears the old comparison.

Choose a cell address in the report to close Versions and focus the cell
in the current workbook. The report leaves hidden cells hidden. Show the
row or column first if you need to visit one of them.

Calc compares expressions as shown in the formula bar. Equivalent
expressions with different spellings may differ. Original XML, formats
and review history are outside the comparison. A function that Calc can
read but cannot evaluate can appear with its expression and `#NAME?`.
If an expression cannot be parsed in either workbook, switch to values
only. For more than 8 MiB of formula text, select a smaller range.
The report counts all differences in up to 10,000 cells and displays
the first 200. See the [comparison checks](../docs/verification.md#formula-comparison).

### Keep a stored version

Choose **Download version** to extract the selected ODS without
replacing the current view. This keeps the original snapshot bytes,
including any embedded content, and leaves current edits in place.

The reader accepts a UTF-8 OpenOffice version list up to 1 MiB, at most
1,000 entries and individual ODS snapshots up to 64 MiB. A missing, unreadable or
unsupported version leaves the current workbook open.

### Create a versioned copy

In an editable workbook, choose **File → Versions → Create a versioned copy**.
Optionally enter an author and comment. **Download with new version**
stores the current data and edits in a separate ODS and adds a snapshot.
The snapshot does not contain the older versions. Those remain alongside
it in the downloaded file. The author is a label supplied by the user.

Open the downloaded file to continue building that history. The current
workbook, unsaved indicator and destination remain unchanged. Unsupported,
signed or inconsistent histories may prevent a versioned download.

The **Versions** button shows how many entries are listed. A question
mark means the index could not be read. A listed entry may still have
missing or damaged content. New workbooks have no count.

### Download without stored versions

Use **File → Versions → Download without versions** for an ODS copy
of the current workbook, including unsaved edits. The suggested name
ends in **-current.ods**. The original history, current editing state,
Undo and save destination stay in place. Unsupported version directories,
unreadable manifests and signed documents can prevent export.

This removes only top-level stored versions and their manifest entries.
Other content, such as comments, tracked changes, metadata and embedded
files, may still be present. Check the copy before sharing.

### Exclude one version

In an editable document, select an entry in **File → Versions**.
Choose **Download without Version2** to omit that entry, for example.
The button follows the selected version. The other snapshots keep their
original identifiers and comments. The copy contains the current edits.
The source document and its history are unchanged. Other snapshots may
contain the same information. Check them before sharing.

**Check the history before sharing a file.** Hart Office can retain
earlier versions in a saved ODS copy. The [OpenOffice guide](https://wiki.openoffice.org/wiki/Documentation/AOO4_User_Guides/Calc_Guide/Sharing_And_Reviewing_Documents/Saving_Versions)
describes dropping versions on Save As. We verified this in the
OpenOffice 4.1.17 dialog, while the `storeAsURL` API retained them.
Use the explicit export in Hart Office to remove earlier versions.

## Return to Hart Office

In [hosted Calc](https://office.harten.io/apps/calc/), use the left
chevron beside the Calc logo to return to [Hart Office](https://office.harten.io/).
The two arrows at the right edge scroll the toolbar. If the browser
reports that it is offline, Calc stays open. Save your work before
leaving. The standalone HTML editor has no link to a parent site.

## Open read-only

Choose **File → Open read-only** for an ODS, OTS or XLSX workbook.
The grid still supports navigation, formula inspection, tracing, zoom
and copying. A read-only label identifies the document. Editing commands
are unavailable even for cells that the sheet leaves unlocked.

For workbooks with supported pending changes, select **Changes** on the
read-only toolbar. Filter by author, date or range and choose **Show cell**
to inspect a value. Accept, reject and recording remain unavailable.
Choose **Edit a copy** if you need to make a decision.

Paste a query into **Find changes**, **Find** or the Help search box.
Pasting into worksheet cells stays disabled in read-only mode.

This setting applies to the current workbook in this tab. It does not
change file permissions or sheet protection. **New**, ordinary **Open**
and dropping a replacement file use the normal editing mode. A failed
open leaves the existing mode in place.

### Download the original

Choose **Download original** in read-only mode to keep the exact file
you opened, with **-original** added to the suggested name. This keeps
the original ODS, OTS or XLSX bytes, including stored formula results
and features the editor cannot reproduce. **Edit a copy** instead
starts a new working document that saves in ODS format.

### Search without editing

Use **Find** or **Ctrl+F** while viewing a read-only workbook. Choose
**All sheets** to include other visible tabs, or search the current
selection. **Ctrl+Shift+F** repeats the previous search. Replace controls
stay hidden until you switch to an editable workbook.

### Print from a read-only workbook

Choose **Print** or press **Ctrl+P** to preview selected cells or
worksheets. You can print, download a PDF or open a web preview.
Controls that would change the workbook’s print ranges, paper settings,
breaks or headings stay disabled.

### Edit a copy

Choose **Edit a copy** in the read-only banner to continue editing
the version on screen. The current sheet and selection stay in place.
Protected sheets and locked cells keep their permissions.

The new workbook starts unsaved. Save suggests a separate ODS file
ending in **-copy.ods**. Choose a different destination from your original.
Reload becomes available after a successful save or download.

## Keep edits when switching workbooks

New, Open, dropping a file, importing text and building demo data can
replace the current workbook. If it has unsaved edits, choose **Keep
editing** or press Escape to cancel. **Save first** continues after a
successful write. If your browser downloads a copy, check that file and
then confirm before continuing. Discarding changes clears the undo history.

Undoing back to the last directly saved version clears the warning.
Undoing and making a different edit brings it back, even when the number
of edits stays the same. A failed open keeps the previous workbook.

## Save to a different file

If you save again while a write to the same file is still running,
Calc queues one snapshot. Later edits stay marked as unsaved. Wait
until the queue finishes before using Save as or requesting another
save. If the first write fails, save again to choose a destination.

Choose **File → Save as** or press **Ctrl+Shift+S** in the grid. If your
browser supports a save picker, choose a new name or location. Subsequent
**Save** actions use that destination after the new file is written.
Cancelling or failing to write the new file keeps the previous destination.
Browsers without the picker download an ODS copy instead.

## Reopen a recent workbook

Choose **File → Recent** and turn on **Remember files opened in this tab**.
This keeps references to the last five ODS, OTS or XLSX files you open
after enabling it. Choose a file and **Open selected**. Save any current
edits before confirming. The browser may require you to use Open again
if the original file has changed on disk.

The list starts off. It stays in memory and includes neither recovery
copies nor downloaded edits. Remove individual entries, clear the list
or turn the option off. Reloading the application or closing the tab
also clears the list. These actions leave the files on disk alone.

The **Open selected workbook read-only** box follows the mode used
when the entry was last opened. Change it to inspect a file or open
it for editing. Merely selecting another entry does not change how
the first file will reopen. Recent files never retain a save destination.

## Preview a workbook as a web page

Open **Print**, choose the selection or worksheets, then choose **Web preview**.
Check the values and use the section links to move between tables.
**Download HTML** saves a standalone page you can open offline. Nothing is
published. A sheet name and range appear above each section. Repeated row
and column titles become table headings.

The copy uses the same visible cells and limits as print preview. It
includes displayed values and basic formatting. Formulas, interactive
links, charts, drawings and comments stay in the original workbook.
Review the preview before sharing, especially when choosing several sheets.

## Protect one worksheet

Open **Sheets**, choose a worksheet and select **Protect sheet**.
Locked cells become read-only. Existing unlocked inputs stay editable
and dependent formulas still recalculate. Other tabs keep their own
permissions. **Unprotect sheet** reverses the setting for a sheet
without a password. Use Undo or Redo before saving the workbook as ODS.

This prevents accidental edits. It does not encrypt data or require a
password. If a sheet already has a protection key, use the original
application to manage its protection.

## Protect workbook structure

Choose **Sheets → Protect structure** to prevent accidental sheet
insertion, renaming, changes to tab colours or visibility, and scenario
creation. You can continue editing permitted cells. Choose **Sheets
(locked) → Unprotect structure** to reverse the setting. Undo and redo
work before saving. Save an ODS file to keep the choice.

This control uses no password. Anyone with a copy can turn it off.
Use the original application for password-protected files. Sheet-level
permissions are separate.

## Redraw the worksheet

Choose **View → Redraw worksheet** to refresh the grid without changing
your selection, undo history or cell contents. In the grid you can use
**Ctrl+Shift+R** if your browser passes the shortcut to Calc. Some browsers
reserve it for a page reload. **Ctrl+R** remains Fill right in Hart Office.

## Inspect worksheet controls

Press **Shift+F1** in the grid or choose **Help → Extended help**.
In read-only mode the Help button is beside Edit a copy. Search for
**versions**, **chevron** or **scrollbars** to find the relevant steps.
Move the pointer over a control or use F6 and Tab to move between
controls. A stationary pointer leaves the keyboard tip in place when
the help dialog closes.
Press **Escape** to dismiss the tip. Clicking a button closes the tip
and runs the button's command. Detailed guidance covers selected
worksheet controls. Other controls show their existing hints.

## About Calc

Open **Help → About Calc** to see the software licence and the size and
SHA-256 digest of the WebAssembly calculation engine running in your tab.
Compare this identifier across devices when reporting a calculation
issue. Two releases can share the same engine but have different controls.
The dialog works in read-only workbooks and requires no connection.

## Search offline help

**Recording help** and **Review help** open the guide at the relevant
topic without dropping your review selection, filters or author name.
Search for **Include formulas** to compare the expressions behind results.

Press **F1** in the grid or choose **Help** in the Workbook card if your
browser reserves F1. Type words or a shortcut, such as **F8**. Matches
expand as you type. Press **Down** to focus the first topic and **Escape**
to leave help. The ten introductory topics are included in the offline
file. Searches stay in this tab and only cover the help text.

## Repeat a format

Change a cell format, select the next range and press **Ctrl+Shift+Y**
or choose **Repeat format**. For example, repeating Bold on an italic cell
keeps its italics. Each repetition has its own undo step. **Ctrl+Y**
still redoes an undone edit. Repeat is available for the latest direct
cell format, including a repeated format. It does not replay named styles,
conditional rules, the format painter or unrelated edits.

## Extend a selection with F8

Choose **STD** in the status bar or press **F8** in the grid. The button
shows **EXT**. Move with the arrows or click the opposite corner to
select a rectangle without holding Shift. Press F8 again or choose EXT
to return to standard selection. The next arrow moves from the last
corner. This mode resets when you open another workbook.

## Paint a cell format

Select a source cell and choose **Paint format**. Drag across the
destination or use the keyboard to select a rectangle and press Enter.
With a range entered in the address box, choose **Apply format**.
Escape in the grid cancels. Undo restores all destination formats
together. The values, formulas and validation rules stay in place.
Cells with conditional formatting require the rules editor.

Pick a source rectangle to repeat a pattern. For example, copy the
formats in **A1:B2** onto **D1:G4**. The target must contain a whole
number of copies in each direction. No cell contents move. Undo
restores the entire destination in one step.

To use the same format on several selections, choose **Keep painting**
after picking up the source, or Shift-click **Paint format**. Each
selection has its own undo step. Press Escape in the grid or choose
**Stop painting** when finished. Opening another document cancels the
tool.

## Filter and analyse

- **Analyse** groups values and applies text, numeric or empty-cell criteria.
  **Apply filter to sheet** hides other rows and updates `SUBTOTAL`.
  For a single condition, select a table including its headings and
  choose **AutoFilter**. Pick a column and a value, or choose **Empty**
  or **Not empty**. Search narrows lists over 500 choices. The picker
  handles up to 100,000 data rows. On an active heading, **Alt+Down**
  opens the picker again. Choose **All rows** to remove the filter.
  Select **Keep filters on other columns** to combine column choices.
  Each visible row must match every retained condition. With this option
  selected, **All rows** removes only the current column's condition.
  Use Analyse for OR combinations or several tests on one field.

  **Hide filter buttons** removes the header controls while keeping the
  conditions and hidden rows. Use **Show filter buttons** to restore
  them. The setting travels with the active filter in ODS.
  **Clear grid filter** restores filtered rows. Copying skips filtered rows.
- **Remember destination on save** retains a copied filter’s settings.
  **Refresh filter output** reapplies them. **Unique rows only** compares
  displayed cell text.
- **Subtotals** groups the selected table, inserts live totals and creates
  row outlines. **Row outlines** manages those groups.
- To insert a pivot, select an unfiltered source with headings and choose
  **Analyse**. Choose a row field, a column field and a value. Choose a clear
  destination on an editable sheet and select **Insert pivot in this workbook**.
  Use **Refresh pivot** after a source change.
- **Save pivot with filtered source** exports a refreshable report with its
  source data. **Save chart as ODS** exports grouped values and a linked chart.
  CSV and static ODS snapshots are also available.

## Custom validation

Select B2:B20 and choose **Validation → Custom formula**. Enter
`=B2>A2` to compare each proposed entry to the cell on its left. Relative
references start at the selection's top-left cell. Choose a Stop or advisory
alert. **Mark invalid data** checks existing values. Direct edits and
plain-text pastes are checked using an isolated calculation copy for
workbooks with up to 250,000 populated cells. Paste up to 100,000 cells
at once. Each custom rule sees all proposed values and their recalculated
dependents. A Stop failure names the cell and rejects the entire paste.
A warning or information alert offers one decision for the whole paste.
Ordinary worksheet copies check the translated formulas and keep them
as formulas. A filtered copy checks the projected visible rows, keeping
references relative to the rows they originally came from. Cut and Paste
Special also check the proposed values before committing.
Hart Office reopens this rule. Apache OpenOffice 4.1.17 calculated the
same comparison on the test cells but imported the validation as **Any**.
Do not rely on that version to enforce a custom rule.

## Share a numeric comparison with OpenOffice

In **Validation → Custom formula**, enter a comparison referring to
the first selected cell, for example `=B2>A2` on B2:B20. For a numeric
input range, choose **Use a numeric comparison**, review the Decimal rule
and select **Apply**. A bound beginning with `=` retains its relative
references. An inclusive pair such as `=AND(B2>=1;B2<=10)` becomes a
Between rule. This choice restricts entries to numbers. Cancel keeps
the original rule. Other predicates remain custom formulas.

## Share a text length rule with OpenOffice

For the selected range B2:B20, enter a custom formula such as
`=LEN(B2)<=8` or `=AND(LEN(B2)>=2;LEN(B2)<=8)`. Choose **Use a text
length rule**, check the limits and apply. This saves a native character
limit. Cancel leaves the original formula alone. Only comparisons on the
first cell with integer limits from 0 to 65,535 are offered.

## Share a list rule with OpenOffice

For a range beginning at A1, enter `=OR(A1="Red";A1="Green";A1="Blue")`
in **Validation → Custom formula**. Choose **Use a list rule**. Review
the items and the list display option, then choose **Apply**. Every term
must compare the first cell to a nonempty quoted value. A native list
can interpret numeric text as a number, so check the choices first.

## Paste into filtered rows

Select the **entire destination** including the rows hidden by the filter,
then paste. Only the visible rows receive entries. To paste two source
rows when rows 3 and 5 are filtered out, select E2:E5. Rows 2 and 4
receive the values. Rows 3 and 5 keep their original values.

Plain text and worksheet copies can repeat into exact multiples of the
visible block. Relative formulas use the actual destination rows. A
partial block is refused. For a **cut**, select exactly one block of
visible destination rows outside the source. Each reference to a moved
cell follows its actual destination row. A formula range that would split
across filtered rows prevents the move. Use Copy when the source itself
contains filtered rows. Manual row hiding is separate from filtering.

## Copy a validation rule

Select the destination and open **Validation → Copy a rule from another
cell**. Enter an address on this sheet and choose **Load rule**. Review
the translated limits, list or formula, guidance and error settings.
**Apply** copies the rule to the selection without moving values, formulas
or formatting. **Cancel** leaves the destination unchanged.

## Review invalid data

Select a range and choose the **Review invalid data** icon in **Cells** or press **Ctrl+Alt+V**.
Choose a result and press **Enter** to jump to it. Correct the value and
reopen the review to check the same range again. A new selection sets a
new range. The review checks visible cells, including required blanks, in
a block of up to 100,000 cells. It counts unsupported rules separately.

With an empty error message the review lists the rule itself, including
after saving and reopening the workbook. A message you enter takes
precedence. Previously saved workbooks keep their stored text.

Select **Save report as ODS** to keep a separate snapshot. It records
the worksheet, range, checked and unavailable counts and invalid entries
in row order. Values, reasons and rules are text. A missing value stays
blank. Line breaks and tabs appear as ↵ and ⇥. No formulas run in the
report and the original worksheet stays open.

Select a cell and press **Ctrl+Alt+I** to check that one value. The
dialog distinguishes invalid entries, values within the rule and rules
that cannot be checked. Screen readers get the invalid state while
navigating the grid, including for formulas and required blanks.

## Fill validated cells

Use **Ctrl+D** to fill down or **Ctrl+R** to fill right. A single row or
column uses the preceding row or column as its source. For a larger
selection, the first row or column supplies the pattern. A Stop failure
keeps the whole destination unchanged. A warning or information alert
offers one decision for the selection. Filling down skips filtered rows.

## Paste into validated cells

Plain-text paste checks live cell limits, formula-based bounds, range lists
and fixed choices against the proposed data. A list or limit changed by
the same paste takes effect before the other inputs are checked. Stop
rules reject the entire block. A warning or information alert asks once
for the block. Accepted changes undo as one step.

Cut with **Ctrl+X** and paste with **Ctrl+V**. Rules see the source cleared
and the formulas that follow the move. A rejected move leaves both ends
unchanged. Filtered destinations need a complete visible block. Paste Special
checks the calculated proposal before committing. Skipped empty inputs
leave existing values alone, including those outside the current rule.
Validated transfers support up to 100,000 cells.
Copy text with embedded tabs or newlines individually.

## Choose text already in a column

Select a single blank cell and choose **List** beside the formula bar
or press **Alt+Down**. Filter the existing text, press Down to focus
the list and Enter to use an entry. The list includes distinct
single-line text in the same column. It leaves out numbers, formulas
and other columns. A label like **=2+2** remains text.

The list is available on unprotected sheets outside merged cells,
arrays and validation rules. Existing validation and pivot actions take
priority. The limit is 10,000 distinct labels and 4 MiB of text.
OpenOffice uses Ctrl+D for a selection list. Here Ctrl+D keeps its
existing Fill down behaviour.

## Choose an allowed value

On a cell with a visible validation list, select **Values** beside the
formula bar or press **Alt+Down**. Type part of a label to filter, use
the arrow keys and press **Enter** to accept. **Escape** cancels. Fixed
list entries that look like formulas stay text. For live range lists the
formula bar suggests up to 500 values. The **Values** dialog searches
the source range, including entries beyond those suggestions. Browse
500 results at a time with **Next** and **Previous**. If more than 10,000
distinct entries match, narrow the search to reach later entries.
You can also type any valid entry directly.

## Input help

Select a range and open **Validation → Input help**. Enable the selection
message and enter a title and guidance. When a cell in that range is active,
the message appears below the formula bar and is included in the accessible
cell description. The saved error alert is independent. Clear the checkbox
to hide guidance without erasing it.

## Validation and comments

**Validation** controls allowed values. Choose a number, date, time, text
length, fixed list or worksheet range. **Mark invalid data** circles cells
that fail supported rules. Some rules allow a warning or information message.
See [validation coverage](../docs/calc-compatibility.md#validation-and-comments)
for formula and paste limits.

Use **Comment** to read, add, edit or remove a note. Editing an existing note
keeps its saved attribution and placement.

## Build

Open [the standalone file](dist/calc.html) from a local checkout or
[download the HTML](https://raw.githubusercontent.com/lavann/openoffice-web/main/calc/dist/calc.html)
and save it as `calc.html`. It contains the WebAssembly engine, worker,
grid and styles. It can run from disk without a network connection.

To rebuild from the repository root, use Rust with the `wasm32-unknown-unknown`
target and Node.js 24. The commands assume Cargo’s default target directory.

```sh
cargo test --locked --release --manifest-path calc/engine/Cargo.toml
cargo build --locked --release --target wasm32-unknown-unknown --lib --manifest-path calc/engine/Cargo.toml
cp calc/engine/target/wasm32-unknown-unknown/release/calc_engine.wasm calc/web/calc.wasm
node calc/bundle.mjs
```

The [hosted demo](../demo/README.md) serves the WebAssembly separately.
The [verification notes](../docs/verification.md) explain the native checks
and the original test environment.
