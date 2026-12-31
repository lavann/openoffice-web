# Calc workflow coverage

[Open Calc](https://office.harten.io/apps/calc/) · [User guide](../calc/README.md) · [Roadmap](../ROADMAP.md) · [Verification](verification.md)

**All 80 selected workflows have a demonstrated example.**
The 80th check was completed on [this 30 December 2026 build](https://github.com/lavann/openoffice-web/commit/32ad90c01a3f22d3628618af0ec6b9f15e2eef4f).
The [previous build](https://github.com/lavann/openoffice-web/commit/c10cf21791282144d12e67485384a9a2350e7281)
covered 79 examples. The [earlier build](https://github.com/lavann/openoffice-web/commit/d07771e4397fa5967998125ce1f64e5bdf47c1c8)
covered 78 of the same 80 checks.

The checklist gives equal weight to four tasks in each of 20 areas.
It was selected retrospectively. A check means the named operation worked
in a representative case. The score cannot predict the remaining engineering
effort or establish full compatibility with desktop Calc.

## What changed

| Pull request | Demonstrated behaviour | Scope of the evidence |
| --- | --- | --- |
| [#175](https://github.com/lavann/openoffice-web/pull/175) | Merge and unmerge a selection | One worksheet selection |
| [#176](https://github.com/lavann/openoffice-web/pull/176) | Create and edit a shared style | Two checks, including updating cells that use the style |
| [#177](https://github.com/lavann/openoffice-web/pull/177) | Manage workbook range names | Named ranges in the editor |
| [#178](https://github.com/lavann/openoffice-web/pull/178) | Rename a sheet with live references | OpenOffice followed an apostrophe in the sheet name, recalculated linked formulas and preserved literal text |
| [#179](https://github.com/lavann/openoffice-web/pull/179) | Move and resize a chart | Tested page anchors, with placement within 0.01 mm |
| [#180](https://github.com/lavann/openoffice-web/pull/180) | Insert an image at a cell | PNG and JPEG support, with a cell anchor checked after structural edits |
| [#181](https://github.com/lavann/openoffice-web/pull/181) | Inspect the rows behind a pivot total | Two rows of 10 and 5 matched the source and total. The native drill-down API returned no rows in the reference test |
| [#182](https://github.com/lavann/openoffice-web/pull/182) | Recover an unsaved workbook | Opt-in local browser storage and a simulated interruption by reloading the tab |
| [#183](https://github.com/lavann/openoffice-web/pull/183) | Validate a proposed value with a formula | Hart Office enforced and reopened the rule. OpenOffice 4.1.17 agreed with the predicate but imported the validation as Any |
| [#184](https://github.com/lavann/openoffice-web/pull/184) | Consolidate linked ranges | Matching positions across two sheets agreed with native consolidation before and after an edit. Label matching was added in the later consolidation check below |
| [#185](https://github.com/lavann/openoffice-web/pull/185) | Set an individual point colour | OpenOffice read the selected fill and the default neighbouring fill after a parent style was added |
| [#186](https://github.com/lavann/openoffice-web/pull/186) | Solve a constrained integer problem | Native Solver and 25 independent evaluations both gave 21 at inputs 1 and 4. One constraint and up to two adjacent integer inputs |
| [#187](https://github.com/lavann/openoffice-web/pull/187) | Navigate with F6 and expose cell details | Chromium exposed address, selection, result and formula. The later [Orca checks](#screen-reader-verification) cover spoken feedback |
| [#191](https://github.com/lavann/openoffice-web/pull/191) | Switch saved scenarios | Native Calc switched the saved scenarios from 9 to 21 and back. Capturing literal input sets is now supported. Converting formula inputs remains open |
| [#192](https://github.com/lavann/openoffice-web/pull/192) | Load the existing cell before F2 replacement | A validation test initially appended text to a pending value. Four repeated edits passed after correction |
| [#193](https://github.com/lavann/openoffice-web/pull/193) | Author a custom format code | Eight styles matched native display. The editor supports a subset of the format grammar, with up to three numeric sections |
| [#194](https://github.com/lavann/openoffice-web/pull/194) | Edit explicit unlocked inputs | Native protection flags were unchanged. A protected result changed from 4 to 42. Mixed locked and unlocked pastes were refused |
| [#195](https://github.com/lavann/openoffice-web/pull/195) | Accept or reject tracked edits | OpenOffice resaved two rejected, one accepted and one pending record. Linked, structural and protected histories stay outside the editor |
| [#196](https://github.com/lavann/openoffice-web/pull/196) | Download a separate Excel copy | All five test formulas recalculated on browser reopen. OpenOffice loaded the XLSX, recalculated a cross-sheet edit from 24 to 28 and saved it to ODS. Microsoft Excel itself was not tested |
| [#197](https://github.com/lavann/openoffice-web/pull/197) | Refresh an existing linked range | A deliberately selected local file supplied four values. The first test used an incorrect relative path. With the native path, a fresh OpenOffice refresh kept the dependent result at 42 |
| [#198](https://github.com/lavann/openoffice-web/pull/198) | Review and run an isolated Basic subset | Pasted literal assignments only. An isolated worker parsed the example, a separate approval applied it, and native UNO assignments reproduced the results. General Basic, VBA and embedded execution remain unsupported |

### Editing and chart follow-up

These changes extend existing workflows. The 80-item denominator stays fixed.

| Pull requests | What changed | Verification |
| --- | --- | --- |
| [#222](https://github.com/lavann/openoffice-web/pull/222) | Logarithmic, exponential and power trendlines | Native Calc read all three curve types and agreed on the fitted values at x = 2.5 |
| [#223](https://github.com/lavann/openoffice-web/pull/223), [#224](https://github.com/lavann/openoffice-web/pull/224) | Paste Special and completion feedback | Checked transposition, arithmetic, skipped blanks and absolute links. A timing failure led to waiting for the final selection before announcing success |
| [#225](https://github.com/lavann/openoffice-web/pull/225), [#226](https://github.com/lavann/openoffice-web/pull/226) | Hidden columns and block navigation | Reopened saved widths and visibility. Compared 21 data-edge movements with OpenOffice |
| [#227](https://github.com/lavann/openoffice-web/pull/227), [#228](https://github.com/lavann/openoffice-web/pull/228) | Remember worksheet views and fit the toolbar | Checked sheet selections, scrolling, quoted names and toolbar overflow in the browser |
| [#229](https://github.com/lavann/openoffice-web/pull/229), [#230](https://github.com/lavann/openoffice-web/pull/230) | Cycle reference anchors and pick operands in a formula | Edited formulas by keyboard and mouse and checked the saved references and values |
| [#231](https://github.com/lavann/openoffice-web/pull/231) | [Drag the fill handle](../calc/README.md#drag-the-fill-handle) | Compared series in both directions, numbered text and relative references with native fill |
| [#232](https://github.com/lavann/openoffice-web/pull/232) | [Choose a selection statistic](../calc/README.md#selection-statistics) | Compared seven results with native formulas, including blanks, errors and mixed data |
| [#233](https://github.com/lavann/openoffice-web/pull/233) | [Search all sheets](../calc/README.md#find-across-worksheets) | Native search found the same three cells on two sheets. Replacement remains on one worksheet |

### Further checks after the 80 examples

The [earlier follow-up build](https://github.com/lavann/openoffice-web/commit/a0519f100ac3fb2d284f04c239d58a95a7eee911)
passed 230 Rust tests. Its 14 direct comparison workbooks matched the
native inputs byte for byte. The same 80-item checklist stays in place.

| Pull request | How to try it | Independent check and limits |
| --- | --- | --- |
| [#235](https://github.com/lavann/openoffice-web/pull/235) | [Choose workbook calculation](../calc/README.md#workbook-calculation) | Direct native replay matched 826/826 with OpenOffice 4.1.17 selected, including two errors. New Hart Office documents retain their existing numerical behaviour |
| [#236](https://github.com/lavann/openoffice-web/pull/236) | [Inspect each function example](calc-function-examples.md) | 398 functions exercised. The DDE example reads only a saved value |
| [#237](https://github.com/lavann/openoffice-web/pull/237) | Use Ctrl+O from a sheet tab | Orca reached the protected workbook. The two-sheet keyboard fixture recalculated from 42 to 50 in native Calc |
| [#238](https://github.com/lavann/openoffice-web/pull/238) | [Zoom or fit a selection](../calc/README.md#zoom-a-worksheet) | Native Calc accepted six settings between 20% and 400% without changing the column width or formula. Zoom is local to the session |
| [#239](https://github.com/lavann/openoffice-web/pull/239) | [Hide zeros and gridlines](../calc/README.md#show-gridlines-and-zero-values) | Both settings survived native resave and reopen. A dependent result changed from 42 to 63 |
| [#240](https://github.com/lavann/openoffice-web/pull/240) | [Trace formula links](../calc/README.md#trace-formulas) | Native queries confirmed two inputs and two local dependents. The query omitted a cross-sheet link. Reading the formula and editing its input verified the change from 18 to 28 |
| [#241](https://github.com/lavann/openoffice-web/pull/241) | [Consolidate by label](../calc/README.md#consolidate-ranges) | Matched native row, column and two-axis results, then a linked edit from 11 to 101. Rebuild after renaming categories |
| [#242](https://github.com/lavann/openoffice-web/pull/242) | [Capture scenarios](../calc/README.md#saved-scenarios) | Three native scenarios yielded 9, 21 and 27. The linked report returned 18, 42 and 54. An extra case changed the sheet count and report position from 4 to 5 |
| [#243](https://github.com/lavann/openoffice-web/pull/243) | [Show formulas](../calc/README.md#show-formulas) | Native view switching preserved a result of 54 and a division error. Protected sheets stay on the value display |
| [#244](https://github.com/lavann/openoffice-web/pull/244) | [Preview a Goal Seek result](../calc/README.md#goal-seek) | An isolated preview had lost the calculation setting and scenario sheet count. The corrected preview and native Goal Seek both proposed 10 to reach 12 |
| [#245](https://github.com/lavann/openoffice-web/pull/245) | [Find calculated values](../calc/README.md#find-and-replace) | Native value search found the same two cells for 48, then 42 after an edit. Both located the division error. Replacement stays disabled for calculated matches |

The [Apache OpenOffice Calc Guide](https://wiki.openoffice.org/w/images/3/31/AOO41CG.pdf#page=214)
describes the Detective shortcuts. The guide also covers
[worksheet zoom](https://wiki.openoffice.org/wiki/Documentation/AOO4_User_Guides/Calc_Guide/Introducing_Calc/Viewing_Calc/Using_Zoom)
and [consolidation by label](https://wiki.openoffice.org/wiki/Documentation/AOO4_User_Guides/Calc_Guide/Data_Analysis/Consolidating_Data).

### Structural editing, pivot layouts and validation

These [30 December 2026 checks](https://github.com/lavann/openoffice-web/commit/93b482720c6ad9c6350dc8c192c613dee336a20b)
extend the same checklist. They use the Wayfinder specification on pages 12–13
and the documentation on pages 146 and 212. OpenOffice 4.1.17 supplied the
independent comparisons. The [native pivot guide](https://wiki.openoffice.org/wiki/Documentation/AOO4_User_Guides/Calc_Guide/Pivot_Tables/Functions_in_Detail/The_Pivot_Table_Dialog/Basic_Layout)
describes the field roles.

| Changes | Demonstration | Result |
| --- | --- | --- |
| [#247](https://github.com/lavann/openoffice-web/pull/247) | [Move scenario inputs](../calc/README.md#saved-scenarios) | Two cases gave 21 and 9 after row and column edits. The linked report gave 42 and 18 before and after a native resave |
| [#248](https://github.com/lavann/openoffice-web/pull/248) | [Change grand totals](../calc/README.md#edit-pivot-grand-totals) | Native refresh confirmed all four row and column combinations. An edited input took the total from 45 to 55 |
| [#249](https://github.com/lavann/openoffice-web/pull/249) | [Check custom rules on a paste](../calc/README.md#custom-validation) | A failing last row rejected the whole paste. Native calculations agreed on both rows, but the saved rule opened as Any |
| [#250](https://github.com/lavann/openoffice-web/pull/250) | [Show input help](../calc/README.md#input-help) | Native resave retained a title, a two-line prompt and a separate error alert. One cell hid its prompt without losing the message |
| [#251](https://github.com/lavann/openoffice-web/pull/251) | [Swap axes and measures](../calc/README.md#rearrange-a-pivot) | Native Sales and Units totals were 45 and 18. An edit changed Units to 28 |
| [#252](https://github.com/lavann/openoffice-web/pull/252), [#253](https://github.com/lavann/openoffice-web/pull/253) | [Shift a rectangle](../calc/README.md#insert-and-delete-individual-cells) | Four directions produced 106, 110, 90 and 108. A toolbar regression was corrected before release. All eight default groups remained reachable down to 320 pixels |
| [#254](https://github.com/lavann/openoffice-web/pull/254), [#255](https://github.com/lavann/openoffice-web/pull/255) | [Paste limits and choices](../calc/README.md#paste-into-validated-cells) | Native Calc loaded WHOLE, LIST and LIST. Repeated edits caught and corrected a focus problem after applying a rule |
| [#256](https://github.com/lavann/openoffice-web/pull/256) | Copy into validated cells | Native copies translated the references to D2 and D3. The stored dependent result changed from 15 to 22 |
| [#257](https://github.com/lavann/openoffice-web/pull/257) | Apply, change and remove a page filter | Alpha, Beta and the combined report gave 34, 11 and 45. Native refresh after an edit gave 44 |
| [#258](https://github.com/lavann/openoffice-web/pull/258) | Nest pivot fields before saving | Four reports with one or two fields on each axis matched native refresh across the entire tested A1:G7 window |
| [#259](https://github.com/lavann/openoffice-web/pull/259) | [Locate a report](../calc/README.md#locate-a-pivot-report) | Native output covered A1:G7. Data used normal weight and grand totals used bold. Other visual details still need comparison |
| [#260](https://github.com/lavann/openoffice-web/pull/260) | [Choose a value from a list](../calc/README.md#choose-an-allowed-value) | Native Calc confirmed sorted lists and the text value `=1+1`. Enter now keeps the selected cell active |

The engine passed 241 Rust checks. The 44-workbook regression still had
four known DGET cache differences and 319 exclusions. The 14 workbooks
generated by the final OpenOffice calculation-profile replay matched the
previously recalculated native inputs byte for byte.

### Dependent objects, measures and filtered selections

On 30 December 2026 we compared these additional workflows with Apache
OpenOffice 4.1.17 in Sweden Central. Wayfinder S12–13 and D146, D212
and D451–452 informed the checks. The native results below refer to the
tested files and operations. They do not increase the 80-item checklist.

| PR | Try it | Observation |
| --- | --- | --- |
| [#262](https://github.com/lavann/openoffice-web/pull/262) | [Move a named range](../calc/README.md#named-ranges) | Native Calc tracked A1:A4, A2:A5 and A2:A4. The final edit changed a dependent result from 54 to 74 |
| [#263](https://github.com/lavann/openoffice-web/pull/263) | Shift a chart source and insert rows | The series moved from B2:B6 to B4:B8. Native Calc picked up 31 at the new end |
| [#264](https://github.com/lavann/openoffice-web/pull/264) | [Move a picture](../calc/README.md#move-pictures-with-their-cells) | One 40 × 20 mm graphic followed B3 to C4 and survived a native save and reopen |
| [#265](https://github.com/lavann/openoffice-web/pull/265) | [Refresh nested measures](../calc/README.md#refresh-nested-reports-with-multiple-measures) | Reused native table XML in test packages. Refresh matched all cells in A1:H11 and A1:L8. Source edits changed totals from 55 and 20 to 62 and 21 |
| [#266](https://github.com/lavann/openoffice-web/pull/266) | [Choose measures](../calc/README.md#show-multiple-measures) | Four reports matched after native refresh. Sales and Units totalled 45 and 18. Averaging Units gave 4.5 |
| [#267](https://github.com/lavann/openoffice-web/pull/267) | Copy visible rows into validated cells | Native copy skipped hidden rows, adjusted relative formulas and kept the whole-number rule in the saved file |
| [#268](https://github.com/lavann/openoffice-web/pull/268) | [Paste into filtered rows](../calc/README.md#paste-into-filtered-rows) | Native paste into an empty block populated rows 2 and 4. With values in hidden rows, the first command left the visible rows empty. See the [two trials](#filtered-paste-comparison) below |
| [#269](https://github.com/lavann/openoffice-web/pull/269) | [Navigate cells with guidance](../calc/README.md#screen-reader-announcements) | Orca spoke each initial prompt once and still read formula results, selection and coordinates. Re-entry can repeat a cell |
| [#270](https://github.com/lavann/openoffice-web/pull/270) | [Paste Special through filters](../calc/README.md#paste-special) | Native reopen showed 23, 70, 47 and 90, with both hidden values unchanged. Editing B4 changed its transposed link from 7 to 13. The pasted value stayed 14. This checks the file and recalculation only |
| [#271](https://github.com/lavann/openoffice-web/pull/271) | Reorder measures by keyboard or pointer | Average Units preceded Sum Sales on both axes. Native refresh preserved the reports and an edit changed 4.5 and 45 to 4.75 and 52. Orca announced "Units moved to position 1 of 2" and focus returned to the first value field |

The engine passed 249 Rust tests. In 44 regression workbooks, 199,079
values were compared, with four existing DGET differences and 319
exclusions. The 14 generated workbooks in the OpenOffice profile matched
the earlier native inputs byte for byte.

#### Filtered paste comparison

In the browser, copying two rows into E2:F5 with rows 3 and 5 filtered
out updated rows 2 and 4. After a further text paste and save, OpenOffice
read E2:F5 as (20, 40), (88, 777), (40, 80), (99, 888). The second and
fourth pairs are the original hidden cells.

For a separate native clipboard check we copied H7:I8 to K2:L5.

- With 123 in K3 and 456 in K5, the first headless paste left K2 and K4
  blank. The hidden values remained in place.
- Starting with K2:L5 empty populated K2:L2 and K4:L4 with (3, 6) and
  (7, 14). L4 contained `=K4*2`. Setting K3 and K5 afterwards and
  repeating the same copy preserved 123 and 456. Since the source had
  not changed, that last check cannot prove a second write occurred.

Whether native Calc overwrites a prefilled filtered selection still needs
an interactive comparison. The browser file readback and native clipboard
checks answer different questions.

#### Reproduce the measure check

Place Region and Team on rows and Quarter and Channel on columns. Use
Sales (Sum) and Units (Average). In **Pivots → Measures**, move Units up
and choose **Update report**. Save and reopen, then refresh the same
report in OpenOffice. Check the order of both labels and totals. Change
one amount and one unit count, refresh again and confirm that each field
keeps its own calculation. Repeat with **Across columns** selected.

### Validated transfers, pivot combinations and accessibility

On 30 December 2026 the next comparisons used the same independent
OpenOffice 4.1.17 installation. Wayfinder S12–13 and D146, D212 and
D451–452 inform the editing and validation checks. The browser enforces
its own entry rules. Native file readback verifies the saved results,
separately from native clipboard commands.

| Change | Evidence |
| --- | --- |
| [#274](https://github.com/lavann/openoffice-web/pull/274) · Validate a cut | A rejected move left both ends intact. The accepted move preserved the whole-number rule. OpenOffice recalculated a dependent formula from 25 to 28 |
| [#275](https://github.com/lavann/openoffice-web/pull/275) · Validate Paste Special | The native application reopened 8, 80, 9 and 90 across a filtered selection. A skipped 123 remained. A link changed to 19 while a pasted value stayed 7 |
| [#276](https://github.com/lavann/openoffice-web/pull/276) · Combine a text page field and multiple measures | Four refreshed grids matched cell for cell. Two edits changed the respective filtered totals by 10 and 7 and the unfiltered total by 17 |
| [#277](https://github.com/lavann/openoffice-web/pull/277) · Group subtotals | Five complete grids matched. Average Units increased from 4.5 to 4.75. Group totals, grand totals and page filtering remained independent |
| [#278](https://github.com/lavann/openoffice-web/pull/278) · Repeated pictures | One 6 × 3 mm picture followed the first column of the last repeated row. Splitting the template and shifting a row retained six numeric cells. Native formula repeats behaved differently and need separate testing |
| [#279](https://github.com/lavann/openoffice-web/pull/279) · Alternative text | Native reopen and resave kept the title and description through a B2 to C2 move |
| [#280](https://github.com/lavann/openoffice-web/pull/280) · Cell details | Ctrl+Alt+I opened a readable dialog with value, formula and picture text. Escape restored the selection. The 320-pixel test covered a nested pivot and selection statistics |
| [#281](https://github.com/lavann/openoffice-web/pull/281) · Image announcements | Orca 46.1 on Chromium announced the picture once on entry and once after closing the dialog. The earlier build repeated it twice each time |
| [#282](https://github.com/lavann/openoffice-web/pull/282) · Cut into visible rows | OpenOffice read back both skipped row pairs and recalculated linked results from 10 and 14 to 14 and 22. See the native command difference below |
| [#283](https://github.com/lavann/openoffice-web/pull/283) · Sort groups by measure | Three grids matched after refresh, including sorting the outer and inner fields independently and changing the first group through a source edit |
| [#284](https://github.com/lavann/openoffice-web/pull/284) · Control grand totals | The four combinations yielded reports of 11 × 6, 13 × 6, 11 × 7 and 13 × 7 cells. The flags and values also matched in a sorted 9 × 14 report |
| [#285](https://github.com/lavann/openoffice-web/pull/285) · Place measures within a hierarchy | Native refresh retained all values and labels with Data before or between categories, along both axes. Units changed from 18 to 20 in all four |
| [#286](https://github.com/lavann/openoffice-web/pull/286) · Repeated chart templates | One chart moved from D9 to E10. Changing B6 updated the last point to 31 in OpenOffice |
| [#287](https://github.com/lavann/openoffice-web/pull/287) · Data point outlines | Column and bar charts retained the selected 0.85 mm solid border. Setting the width to zero removed it |
| [#288](https://github.com/lavann/openoffice-web/pull/288) · Data point labels | Both native label flags, the neighbouring point and the border matched in five variants. The browser rendered South 9 and later South 21 |
| [#289](https://github.com/lavann/openoffice-web/pull/289) · Payment arrays | Eight functions over three rows agreed before and after an edit. The first native comparison chose a different RATE root. The corrected calculation matches the tested guess and period cases |
| [#290](https://github.com/lavann/openoffice-web/pull/290) · Text conversion | The first and edited workbooks each matched 24 native results, including text and number types |
| [#291](https://github.com/lavann/openoffice-web/pull/291) · Calendar arrays | The 54 results in each version agreed. Changing the year to 2028 produced 29 days in February and 366 in the year |
| [#292](https://github.com/lavann/openoffice-web/pull/292) · Numeric arrays | All 33 results matched in each version. Changing a source to 6 returned 720, the text 0110 and the number 6 |
| [#293](https://github.com/lavann/openoffice-web/pull/293) · Probability arrays | OpenOffice recalculated 51 results in both versions within the numeric tolerance. The tested inverse pairs followed source edits |
| [#294](https://github.com/lavann/openoffice-web/pull/294) · Conditional array calculations | Paired region and group criteria, computed thresholds and live edits produced the same 24 values in each version |
| [#295](https://github.com/lavann/openoffice-web/pull/295) · Select an array | Keyboard, formula bar and Cell details selected a six-cell formula block. Native readback identified the same block and recalculated its final value to 24 |
| [#296](https://github.com/lavann/openoffice-web/pull/296) · Edit an array | The enlarged and shortened blocks kept their formulas. Editing the same input changed linked totals from 24 to 44 and 15 to 40 |
| [#297](https://github.com/lavann/openoffice-web/pull/297) · Fraction codes | Mixed and improper values opened correctly. OpenOffice changed a fixed denominator to a variable one, showing 3/4 for 6/8. The format editor warns about this difference |
| [#298](https://github.com/lavann/openoffice-web/pull/298) · Elapsed time | An initial negative duration lost its sign. The corrected ODS reopened at −30:00 and a total changed from 72 to 96 hours |
| [#299](https://github.com/lavann/openoffice-web/pull/299) · Fit columns | OpenOffice read back the two saved widths as 51.86 and 8.73 mm. Its own optimal widths were 54.75 and 8.82 mm |
| [#300](https://github.com/lavann/openoffice-web/pull/300) · Fit rows | The saved heights were 26.46 and 5.29 mm. OpenOffice’s independent fit chose 24.22 mm for the wrapped row |
| [#301](https://github.com/lavann/openoffice-web/pull/301) · Scaled numbers | A first test reversed the scale factor. Native styles use a divisor of 1,000 for thousands. Five corrected displays matched, including a grouped total and a negative section |
| [#302](https://github.com/lavann/openoffice-web/pull/302) · Fractional seconds | Five examples agreed, including a minute rollover and −01.375. The edited sum displayed 24:01:03.625 |
| [#303](https://github.com/lavann/openoffice-web/pull/303) · Custom format examples | All 13 examples passed the browser preview check. Native Calc read five saved masks and recalculated the numeric formula |

The six array checks above use the existing scalar calculations in
additional contexts. They do not add names to the 398-function reference
list. We compared the values exported by the browser with the native
application after a full recalculation. Text comparisons were exact.
For numbers the tolerance was 10⁻⁸ times the larger of 1 and the
absolute expected value. There were 210 results in each of two versions.

**RATE can have multiple solutions.** With 12 payments of −100 and an
initial balance of 300, the first implementation returned about 0.32159.
Native Calc chose about −1.85487 with its default guess. Iterating on the
rate itself permits that solution. With a guess of 0.5 both choose the
positive root. The solver still uses the scaled method for the ordinary
branch. These are calculation checks.

**Filtered move behaviour differs.** In the native clipboard test, moving
H7:I8 to the visible rows of M2:N5 moved both input rows and adjusted
the formulas inside them. A separate reference to I8 still pointed at
the cleared source. Hart Office follows each moved cell and refuses to
split a rectangular reference across hidden rows. The saved file
recalculated correctly in OpenOffice. With an occupied filtered target
the native headless paste left existing data unchanged, including when
the source changed. Interactive overwrite prompts remain unverified.

#### Try the new workflows

[Open Calc](https://office.harten.io/apps/calc/) and select a cell.
Press **Ctrl+Alt+I** to inspect its formula and value. The dialog also
shows comments, validation guidance, picture descriptions and selection
totals where available. Press **Escape** to return to the grid.

![Cell Details shows a calculated value, its formula and an image description](screenshots/calc-cell-details.png)

For a nested pivot, choose **Pivots → Measures**. Try ranking the outer
groups by Sales and their members by Units. Editing a source value and
refreshing the pivot can change the ordering at either level.

![Pivot measures editor with separate row and column totals and measure-based sorting](screenshots/calc-pivot-measures.png)

Use **Ctrl+1 → Custom code** to [preview format examples](../calc/README.md#start-from-a-format-example).
See [conditional arrays](../calc/README.md#summarise-a-range-for-several-criteria),
[editing a complete array](../calc/README.md#select-an-array-formula) and
[reading cell information](../calc/README.md#read-cell-details).

### Pivot records and validation

[Open Calc](https://office.harten.io/apps/calc/) · [Source for this set of checks](https://github.com/lavann/openoffice-web/commit/455a4080f18821a22c676f7c9b4547487170277d)

On 30–31 December 2026 we tested the following changes with synthetic
workbooks in Chromium and Apache OpenOffice 4.1.17. The browser checks
covered editing and navigation. The native checks covered saved documents,
recalculated values, report grids and selected formatting. These checks
extend the existing 80 workflows without changing the denominator.

#### Trace a subtotal

A two-measure report gave a North subtotal of **39** for three sales of
10, 24 and 5. After the first amount changed to 16, Calc requested a
refresh before showing the records again. The exported records matched
the original worksheet in OpenOffice and the refreshed subtotal was **45**.

In another example, search found four Beta records among 205 sales. The
source row numbers led back to the original worksheet. OpenOffice confirmed
the four exported records and the grand total of 21,115.

![Four matching records, their original row numbers and the export control](screenshots/calc-source-records.png)

#### Check the data before changing it

Seven cells in a visible range had rules. The review found four invalid
entries, including a required blank and a calculated result. The exported
report stored formula-like values as text. The source workbook retained
its live formula and OpenOffice recalculated it to 16.

![Review invalid data shows four issues and the selected rule](screenshots/calc-validation-report.png)

#### Follow the individual changes

| Change | Example checked |
| --- | --- |
| [#305](https://github.com/lavann/openoffice-web/pull/305) | Refresh saved row and column subtotal calculations using the original source observations. Crossing different explicit calculations leaves a blank. |
| [#306](https://github.com/lavann/openoffice-web/pull/306) | Choose several calculations, change their order and remove individual calculations. The same methods survived a native refresh. |
| [#307](https://github.com/lavann/openoffice-web/pull/307) | Refresh saved multi-page reports using the intersection of their page selections. |
| [#308](https://github.com/lavann/openoffice-web/pull/308) | Add, move, change and remove page fields with the keyboard or pointer. |
| [#309](https://github.com/lavann/openoffice-web/pull/309) | Keep several page choices when changing measure order or orientation. |
| [#310](https://github.com/lavann/openoffice-web/pull/310) | Check Fill Down and Fill Right against supported validation rules before writing. |
| [#311](https://github.com/lavann/openoffice-web/pull/311) | Check the fill handle proposal, including advisory messages, before changing the selection. |
| [#312](https://github.com/lavann/openoffice-web/pull/312) | Review a visible range for invalid values, including missing required entries, then jump to the chosen cell. |
| [#313](https://github.com/lavann/openoffice-web/pull/313) | Offer a native decimal rule for simple numeric comparisons. Conversion requires an explicit choice. |
| [#314](https://github.com/lavann/openoffice-web/pull/314) | Copy validation settings and translate relative references for a new target. |
| [#315](https://github.com/lavann/openoffice-web/pull/315) | Expose an invalid cell to accessibility tools and distinguish a failed rule from an unavailable check. |
| [#316](https://github.com/lavann/openoffice-web/pull/316) | Check proposed replacements and recalculated dependants before committing the edit. |
| [#317](https://github.com/lavann/openoffice-web/pull/317) | Keep numeric page selections, including zero, through save, reopen and refresh. |
| [#318](https://github.com/lavann/openoffice-web/pull/318) | Remove the second value without losing nested subtotals. Return to a two-value layout. |
| [#319](https://github.com/lavann/openoffice-web/pull/319) | Preview matching source rows for three page fields and clear all selections without removing their headings. |
| [#320](https://github.com/lavann/openoffice-web/pull/320) | Search a 10,101-cell source beyond the inline suggestions. A separate 1,005-cell example retained its list and selected values in OpenOffice. |
| [#321](https://github.com/lavann/openoffice-web/pull/321) | Offer native text length rules for supported LEN comparisons. OpenOffice confirmed the operators on five cells. |
| [#322](https://github.com/lavann/openoffice-web/pull/322) | Emphasise every grand total in a multi-measure report and identify the measure on the active cell. |
| [#323](https://github.com/lavann/openoffice-web/pull/323) | Widen just the necessary report columns. OpenOffice read all four sampled widths within one pixel. |
| [#324](https://github.com/lavann/openoffice-web/pull/324) | Export invalid entries as text in an ODS report alongside check counts. The source formula remained live. |
| [#325](https://github.com/lavann/openoffice-web/pull/325) | Offer native list rules for complete OR expressions with quoted labels, including embedded quotes and semicolons. |
| [#326](https://github.com/lavann/openoffice-web/pull/326) | Identify group subtotals by row and column, including the names at a blank intersection. |
| [#327](https://github.com/lavann/openoffice-web/pull/327) | Preserve a visible Filter heading, the blank line and button addresses in nested or multi-page reports. |
| [#328](https://github.com/lavann/openoffice-web/pull/328) | Show or hide the Filter heading with undo and redo. Native refresh matched all 440 cells across three reports. |
| [#329](https://github.com/lavann/openoffice-web/pull/329) | Open a specific page item with Alt+Down or a double-click, including on a new unsaved report. |
| [#330](https://github.com/lavann/openoffice-web/pull/330) | Inspect the records behind a saved result. A stale report was rejected before a refresh changed its subtotal from 39 to 45. |
| [#331](https://github.com/lavann/openoffice-web/pull/331) | Navigate from a filtered result to worksheet row 3. The original record, snapshot and refreshed report agreed after an edit. |
| [#332](https://github.com/lavann/openoffice-web/pull/332) | Find four matches across 205 records in three pages. OpenOffice confirmed the exported rows and the original total of 21,115. |
| [#333](https://github.com/lavann/openoffice-web/pull/333) | Use the active cell to announce pivot results. Keep optional extra announcements available in View. |

The Orca speech log on the Sweden test machine captured the North and Q1
subtotal names together at F8 and the Sales grand total at J18. Each
appeared once in the revised sample, compared with twice in the first
sample. Other navigation attempts missed some target cells. These are
speech logs from selected paths, with listening tests and checks on other
screen readers still outstanding.

The calculation comparison remained separate. The workbook set had
199,079 comparisons, four saved DGET differences and 319 exclusions.
The 14 example workbooks matched the inputs of the earlier 826-row native
recalculation byte for byte. This is a replay of the earlier comparison.
The Hart Office calculation setting still has six differences. Custom validation
that cannot be expressed by a native rule, broader pivot layouts and
screen reader coverage remain open. See the [compatibility notes](calc-compatibility.md).

### Deeper pivots and validation round trips

[Open Calc](https://office.harten.io/apps/calc/) · [Tested implementation](https://github.com/lavann/openoffice-web/commit/97c9833c7c7d058b58da4a7e0b8ec97d63ff8a78) · [User guide](../calc/README.md#manage-pivot-reports)

On 31 December 2026 we extended the existing 80-workflow checklist
with additional cases. The examples use synthetic inputs. Browser
checks exercise the interface. Apache OpenOffice 4.1.17 on a dedicated
Sweden Central VM independently reads the saved documents, refreshes
the pivots and recalculates changed inputs.

#### Check an alert that used to change

In the earlier example, a whole-number Stop rule had no message. After
saving and reopening, the exported validation report showed a generic
message at C7. D7 still had the correct rule. The writer now keeps the
message empty. The two 40-cell reports matched in OpenOffice. Separate
cells checked an explicitly typed copy of the former default, a blank
warning and a multiline message. Existing text stays intact.

#### Inspect the source of an average

Choose **Pivots → Layout** to order categories. An example used Area,
Team and City on rows and Year, Channel and Month on columns. Another
added Rep as a fourth row level. The North/Red average of 10 came from
sales of 10, 24, 2 and 4. The South/Red average of 7.5 used different
records. The exported North/Red rows matched the source in OpenOffice.

Select a pivot result and use **Ctrl+Alt+P** for actions on that report.
Use **Ctrl+Alt+I** for the calculation and **Alt+Down** for source records.

![Report actions, hierarchy and source addresses for a selected pivot](screenshots/calc-pivot-report-actions.png)

#### Restrict the source and verify changes

The example below includes North sales of at least 9, plus any 2026
record. Four rows total 44. Raising the threshold to 15 leaves three
rows totalling 34. Clearing the filter returns 60. The saved condition
operators, source range and complete result grids were checked separately.

![Grouped pivot source filter with a count of matching records](screenshots/calc-pivot-source-filter.png)

A hidden team reduced sales from 60 to 55. A collapsed region kept its
five records and total of 45. Top and Bottom tests included tied cutoffs
and different winners under each parent. A snapshot test left one result
at 60 while the other pivot refreshed to 66.

#### Follow the individual changes

| Pull request | Change |
| --- | --- |
| [#335](https://github.com/lavann/openoffice-web/pull/335) | Keep validation messages stable across ODS save and reopen |
| [#336](https://github.com/lavann/openoffice-web/pull/336) | Refresh saved pivots with deeper row and column hierarchies |
| [#337](https://github.com/lavann/openoffice-web/pull/337) | Calculate subtotals at intermediate pivot levels |
| [#338](https://github.com/lavann/openoffice-web/pull/338) | Refresh pivot measures placed between deeper categories |
| [#339](https://github.com/lavann/openoffice-web/pull/339) | Edit measure placement and sorting across deep pivot hierarchies |
| [#340](https://github.com/lavann/openoffice-web/pull/340) | Edit subtotal functions separately at each pivot level |
| [#341](https://github.com/lavann/openoffice-web/pull/341) | Build and rearrange pivot hierarchies on the worksheet |
| [#342](https://github.com/lavann/openoffice-web/pull/342) | Apply saved source filters before grouping pivot records |
| [#343](https://github.com/lavann/openoffice-web/pull/343) | Create and edit grouped source filters in Calc pivots |
| [#344](https://github.com/lavann/openoffice-web/pull/344) | Calculate product, counts and statistics in pivot value fields |
| [#345](https://github.com/lavann/openoffice-web/pull/345) | Compare different calculations of the same pivot value |
| [#346](https://github.com/lavann/openoffice-web/pull/346) | Refresh hidden and collapsed categories in saved pivots |
| [#347](https://github.com/lavann/openoffice-web/pull/347) | Show, hide and collapse pivot categories from the item editor |
| [#348](https://github.com/lavann/openoffice-web/pull/348) | Order individual pivot items from the keyboard or pointer |
| [#349](https://github.com/lavann/openoffice-web/pull/349) | Show pivot measures as percentages and indexes |
| [#350](https://github.com/lavann/openoffice-web/pull/350) | Choose a running total category for each pivot measure |
| [#351](https://github.com/lavann/openoffice-web/pull/351) | Compare pivot values to the previous, next or named item |
| [#352](https://github.com/lavann/openoffice-web/pull/352) | Manage and rename pivot reports without rebuilding the sheet |
| [#353](https://github.com/lavann/openoffice-web/pull/353) | Keep selected pivot results as ordinary worksheet cells |
| [#354](https://github.com/lavann/openoffice-web/pull/354) | Extend or shorten a pivot source and refresh it in one step |
| [#355](https://github.com/lavann/openoffice-web/pull/355) | Refresh saved Top and Bottom limits in nested pivot reports |
| [#356](https://github.com/lavann/openoffice-web/pull/356) | Set and remove ranked pivot limits in the item editor |
| [#357](https://github.com/lavann/openoffice-web/pull/357) | Open pivot actions for the focused report with Ctrl+Alt+P |
| [#358](https://github.com/lavann/openoffice-web/pull/358) | Inspect saved pivot values by double-click or Alt+Down |
| [#359](https://github.com/lavann/openoffice-web/pull/359) | Explain pivot results in Cell details and open their source rows |

#### Limits of the comparison

The first native intermediate-subtotal check found five blank intersections
that the browser filled. Explicit functions must match in both calculation
and position. The corrected six grids agreed across 1,695 cells.

OpenOffice 4.1.17 uses an error label in some saved pivot cells. Its own
saved file reopened with the label as text and a native refresh produced
error 519. We recorded these type transitions separately and checked the
visible labels and refreshed error codes.

The 44-workbook regression still has four DGET differences against cached
values and 319 exclusions. A separate replay exercised 398 function names.
The 14 files matched the earlier native input bytes for the 826 deterministic
examples. This reused that comparison. Six differences remain with the Hart
Office calculation setting. See the [remaining limitations](calc-compatibility.md).

## Formula evidence

The browser engine recognises **398 of 398** names in the Apache
OpenOffice 4.1.17 reference installation. This compares uppercase names
and aliases in the [registry](../calc/engine/src/formula.rs) with the native
function catalogue. A recognised name earns no checklist point on its own.

- [#188](https://github.com/lavann/openoffice-web/pull/188) added 14 radix conversions. All 49 test cases matched fresh
  OpenOffice calculations after an ODS save.
- [#189](https://github.com/lavann/openoffice-web/pull/189) added six scalar functions. The first run differed on
  `MROUND(-5;2)` and `QUOTIENT(12;0)`. OpenOffice returned −6 and
  `Err:502` respectively. Both corrections have regression tests.
  All 30 cases matched on the final run.
- [#199](https://github.com/lavann/openoffice-web/pull/199) added ten mixed-type aggregates and paired sums. Three
  mismatched-array errors initially differed. All 62 comparison rows agreed
  after correcting the error to `#VALUE!`.
- [#200](https://github.com/lavann/openoffice-web/pull/200) added thirteen financial functions. Six initial differences
  involved the saved token for RRI and Treasury-bill day counts. All 51
  final comparisons agreed, including two leap-month cases.
- [#201](https://github.com/lavann/openoffice-web/pull/201) added twelve distribution and error functions. Seven cases
  initially failed on the two standard-normal function names. Both require
  the OpenFormula `LEGACY.` prefix in ODS. All 38 final cases agreed.
- The earlier catalogue build passed 209 Rust integration tests and four library tests. A separate run over 44
  workbooks compared 199,079 results with stored values. Four DGET
  differences and 319 exclusions remain visible. Cached values and
  freshly calculated comparisons answer different questions.

### Replay the combined comparison

The same build ran all five recent formula groups in a single 230-row
workbook, including the inputs for the mixed-type tests. All 230 results
agreed with a fresh Apache OpenOffice 4.1.17 recalculation. The fixture
contains Hart Office results checked against OpenOffice. The numeric
comparison uses an absolute tolerance of 1e-10 for magnitudes below 1
and relative tolerance of 1e-10 otherwise.

From the repository root, run the following with Node.js to check the
standalone WASM build against the fixture before and after an ODS save.

```sh
node calc/validate/formula-cases.mjs
```

Pass a new file path such as `comparison.ods` to keep the original 230-row
workbook. To keep every comparison workbook, use a new directory.

```sh
node calc/validate/formula-cases.mjs --workbooks calc-comparisons
```

This produces 14 original ODS files and two compatibility copies. Open
each in Apache OpenOffice and force a full recalculation with **Ctrl+Shift+F9**.
Compare column A in the first sheet with the rows in
[formula-cases.json](../calc/validate/formula-cases.json) for `baseline.ods`
and the corresponding group in [catalogue-cases.json](../calc/validate/catalogue-cases.json)
for the others. Compare `eng-copy` and `odd-copy` with `eng` and `odd`
respectively. The local command alone checks the browser engine and ODS
round trip. Native recalculation is a separate check.

### Reproduce the OpenOffice 4.1.17 comparison

Run the following from the repository root. Use a new destination name.

```sh
node calc/validate/formula-cases.mjs --openoffice native-checks
```

The first 14 files contain the same 826 rows with the
[4.1.17 setting](../calc/README.md#workbook-calculation) active. Each uses
the original formulas. The three additional files check direct examples,
a saved pivot table and a synthetic DDE cache. Keep macros and external
updates disabled. Run without the destination to check the committed
[398-function example map](calc-function-examples.md) without writing files.

On 30 December 2026, a fresh Apache OpenOffice 4.1.17 recalculation on
the Sweden Central VM matched **826 of 826** deterministic rows in this
setting. The replay used the same numeric tolerance and included the two
native first-coupon errors. The 14 replay files matched the native inputs
byte for byte. Those rows include inputs and repeat calls. They cover
390 distinct functions as outer calls. Supplementary tests cover standalone
CURRENT and MUNIT, four volatile functions, GETPIVOTDATA and cached DDE.

The supplement checked positive DGET and HLOOKUP results of 7 and 12.
CURRENT alone returned Err:518, while `2+CURRENT()` returned 4. MUNIT(1)
returned 1. Each application checked dates, times and random bounds across
32 recalculations. Refreshing a native pivot changed 15 to 21 and retained
6. With updates disabled, OpenOffice read a DDE cache of 17 and a dependent
result of 34. A live external DDE connection is outside this test.

## The 101-name follow-up

The previous inventory identified 101 names absent from this build's
predecessor. All 101 now resolve, including aliases, limited implementations
and an offline cache reader. The twelve comparison groups below contain
**343 rows** covering 98 of those names. OpenOffice 4.1.17 matched 337 rows
at the numeric tolerance above. The remaining three names needed separate
workbooks or checks. The comparisons include helper values and repeated
calls. Each row counts once.

| Change | Functions or path | Rows matching OpenOffice |
| --- | --- | ---: |
| [#203](https://github.com/lavann/openoffice-web/pull/203) | Roman numerals, control characters, ISO dates, clock strings and reference queries | 22/22 |
| [#204](https://github.com/lavann/openoffice-web/pull/204) | Gamma, beta, chi-squared, F and Student t distributions and quantiles | 38/38 |
| [#205](https://github.com/lavann/openoffice-web/pull/205) | Discrete probabilities, multinomial coefficients and power series | 28/28 |
| [#206](https://github.com/lavann/openoffice-web/pull/206) | Chi-squared, F, t and z tests | 28/28 |
| [#207](https://github.com/lavann/openoffice-web/pull/207) | Calendar intervals, leap years, Easter Sunday and alternate week numbering | 39/39 |
| [#208](https://github.com/lavann/openoffice-web/pull/208) | Identity matrices, logical and type queries, eight compatible add-in names | 22/22 |
| [#210](https://github.com/lavann/openoffice-web/pull/210) | Japanese character widths, byte slices, ROT13 and formatted strings | 25/25 |
| [#211](https://github.com/lavann/openoffice-web/pull/211) | Bond pricing, duration, interest and coupon schedules | 56/56 |
| [#212](https://github.com/lavann/openoffice-web/pull/212) | Four Bessel functions | 24/28 |
| [#213](https://github.com/lavann/openoffice-web/pull/213) | Engineering units, fixed euro rates and Thai baht text | 21/21 |
| [#214](https://github.com/lavann/openoffice-web/pull/214) | Depreciation and irregular coupon periods | 20/22 |
| [#215](https://github.com/lavann/openoffice-web/pull/215) | Selected CELL and INFO fields, arithmetic CURRENT and a direct named STYLE | 14/14 |

**With Hart Office calculation selected, six results differ from OpenOffice.** Four BESSELK comparisons differed by
up to 5.44 × 10⁻⁹. An independent 70-digit series for K₀, its derivative
and the integer recurrence agreed with Hart Office to within 10⁻¹³ for
all seven K examples. OpenOffice returned `#VALUE!` for the ODDFPRICE
and ODDFYIELD examples. Discounting the individual payments in native
Calc independently produced the same price of 102.5276965138333 and
confirmed the yield by recovering the requested price of 102.

**To share a recalculating workbook**, choose
[Compatibility → OpenOffice copy](../calc/README.md#openoffice-copy).
[#220](https://github.com/lavann/openoffice-web/pull/220) and
[#221](https://github.com/lavann/openoffice-web/pull/221) add a visible
`HartCalculations` worksheet to this separate ODS. Keep that sheet.
Ordinary Save preserves the original functions. The copy uses numerical
integration for supported BESSELK inputs and discounts individual payments
for first-coupon prices and yields. Changing referenced inputs still
changes the answers.

With the same numeric tolerance, native recalculation of the copies matched
**28/28** engineering rows and **22/22** bond rows. Native edits also checked
the Bessel argument and order and discount rates of 1%, 7.3% and 9.5%.
These 50 rows are a second check on two of the original groups. They do
not change the direct comparison count.

Three special cases have separate evidence.

- [#215](https://github.com/lavann/openoffice-web/pull/215) checked RANDBETWEEN against inclusive bounds over 32 native
  recalculations. Random draws are expected to vary.
- [#216](https://github.com/lavann/openoffice-web/pull/216) tested GETPIVOTDATA on a saved two-axis report. Native results
  were 15 and 6, and a source edit and refresh changed the first result to 21.
  Nested reports and arbitrary field counts still need work.
- [#217](https://github.com/lavann/openoffice-web/pull/217) read a single saved DDE cache entry, 17. OpenOffice opened the
  file with updates disabled and reported the same value and a dependent result
  of 34. Hart Office never sends a live DDE request. Cached results are excluded
  from fresh formula comparisons.

A final 253-row workbook covered the other 237 deterministic names and
16 input rows. All 253 matched a fresh OpenOffice recalculation. The clock
and random functions TODAY, NOW and RAND were checked by their properties
in each application. The local test uses a fixed clock. The native test
used its own clock. Neither test assumes identical random draws.

The [replay command](#replay-the-combined-comparison) checks the live function
picker interface against the [398-name reference list](../calc/validate/openoffice-4.1.17-functions.json).
It checks 826 deterministic rows in separate workbooks, including helper
inputs and repeated calls. The local replay compares Hart Office with its
recorded output before and after ODS reopen. Native OpenOffice matched
820 of these 826 rows across the reference runs. This is the original Hart Office setting. The
4.1.17 setting reproduced all 826 results in the later direct run. The volatile, pivot and DDE checks are separate.

## Screen-reader verification

[#209](https://github.com/lavann/openoffice-web/pull/209) restored focus after an in-cell edit and added a polite announcement
when navigation settles. On an isolated Linux display, Orca 46.1 in sticky
focus mode read the address and value of A1, the result 42 and formula
`=A1*6` in B1, a B1 through B2 selection, and 54 after editing A1 from
7 to 9. Its speech log also confirmed the Sheet2 switch and the locked C1
formula in a protected workbook. Native OpenOffice independently confirmed
the calculated values.

The first test also caught Orca announcing column 1 after B1 on re-entry.
[#219](https://github.com/lavann/openoffice-web/pull/219) refreshes the
accessible row and cell when the address changes. On the build linked
above, Orca reported “row 1 column 2” at B1 and “row 4 column 4” at D4
after leaving and returning to the grid. One replay remained on Sheet2
instead of opening the protected workbook. A separate run opened it,
announced the locked formula and reported “row 1 column 3” at C1.
[#237](https://github.com/lavann/openoffice-web/pull/237) fixed the shortcut
guard that ignored Ctrl+O on the sheet buttons. Repeating the original
Orca sequence on the corrected build reached Sheet2 and then the locked C1
formula in the protected workbook. These are speech log checks on Linux
with Chromium. In the later [guidance check](#dependent-objects-measures-and-filtered-selections)
Orca read 42, the selected range and the revised 54 as well as the input
prompts. The optional extra announcements last for one tab. Other
assistive technologies and listening tests with users remain open.

## Checklist

Page numbers refer to the [Wayfinder documentation](../wayfinder/harten-documentation-92a64fb4f39849a4838b45d5a722b19c.pdf)
(D) and [specification](../wayfinder/harten-specification-92a64fb4f39849a4838b45d5a722b19c.pdf)
(S). They identify the relevant subject areas. Each behaviour needs its own test.

### 1. Formula entry · 4/4

D270, D331

- [x] Jump to a range in the name box
- [x] Edit a formula with F2
- [x] AutoSum from a selected column
- [x] Search and insert functions

### 2. Cell formatting · 4/4

D445, D452

- [x] Change font and weight
- [x] Apply border and fill
- [x] Align or rotate cell text
- [x] Open and apply a format with Ctrl+1

### 3. Number formats · 4/4

D212, D452

- [x] Choose a currency
- [x] Set percentage precision
- [x] Display a saved date format
- [x] Author an arbitrary custom format code

### 4. Styles · 4/4

D392, D445

- [x] Read inherited cell styles
- [x] Clear direct formatting separately
- [x] Create a reusable named style
- [x] Edit the style and update its users

### 5. Conditional formatting · 4/4

D452, D1017

- [x] Apply a value rule
- [x] Use a relative formula
- [x] Reorder first-match rules
- [x] Remove and reopen rules

### 6. Validation and notes · 4/4

D212, D272

- [x] Reject out-of-range direct entry
- [x] Check a live list
- [x] Edit a comment and retain attribution
- [x] Use a custom Boolean validity formula

### 7. Chart creation · 4/4

D157, D158

- [x] Insert a linked chart
- [x] Use rows as series
- [x] Choose labels and reorder series
- [x] Save a line chart with fixed errors and a trendline

### 8. Existing charts · 4/4

D70, D76, S13

- [x] Relink a series
- [x] Edit titles and scales
- [x] Move and resize an object
- [x] Format an individual plotted point

### 9. Sheet structure · 4/4

D212, D392

- [x] Insert and delete rows or columns
- [x] Resize a column and save it
- [x] Merge and unmerge a selection
- [x] Rename a sheet and update references

### 10. Search and fill · 4/4

D212, D510

- [x] Fill down with shifted references
- [x] Sort by two keys
- [x] Find next across a worksheet
- [x] Replace all in a selection with undo

### 11. Filters and subtotals · 4/4

D11, D212

- [x] Filter rows in place
- [x] Refresh a copied result
- [x] Insert nested subtotals
- [x] Collapse and reopen row outlines

### 12. Pivot tables · 4/4

D11, D212

- [x] Insert a two-axis report
- [x] Refresh after editing the source
- [x] Preserve a saved member order
- [x] Drill down to underlying rows

### 13. What-if analysis · 4/4

D11, D212, S13

- [x] Solve for a target with Goal Seek
- [x] Switch saved scenarios
- [x] Consolidate several ranges
- [x] Run a constrained solver

### 14. Navigation and print · 4/4

D212, D452

- [x] Scroll with saved frozen panes
- [x] Set and clear frozen panes
- [x] Set a print area
- [x] Preview and print selected sheets

### 15. Protection, review and accessibility · 4/4

S12, D392

- [x] Refuse edits on a protected sheet
- [x] Edit only unlocked protected ranges
- [x] Accept or reject tracked cell changes
- [x] Verify keyboard and screen reader cell navigation

### 16. File lifecycle · 4/4

S12, S78

- [x] Create and reopen ODS
- [x] Preserve unrelated content on edited ODS save
- [x] Undo and redo a structural edit
- [x] Recover an unsaved workbook after interruption

### 17. File exchange · 4/4

S78, S96

- [x] Import supported XLSX to an ODS copy
- [x] Export a grouped CSV
- [x] Import delimited files with a field preview
- [x] Save an Excel workbook with a native round trip

### 18. Calculation · 4/4

S13, S33

- [x] Recalculate dependants
- [x] Force a full recalculation
- [x] Reopen a native matrix result
- [x] [Verify each native function with arguments and results](calc-function-examples.md)

### 19. References and copying · 4/4

S13, D212

- [x] Adjust copied relative references
- [x] Follow a cross-sheet move
- [x] Read a defined workbook range
- [x] Define and manage names interactively

### 20. Objects and extensions · 4/4

D11, D212, S12

- [x] Keep a drawing on an unrelated edit
- [x] Insert and anchor a new image
- [x] Refresh a permitted external link
- [x] Run a permitted macro in isolation

## Remaining checks

The [per-function map](calc-function-examples.md) records the tested calls,
types, results and observed errors. Broader signatures, recalculation rules
and file round trips remain open. The reference installation
contains add-in names that share implementations. Recognition alone does
not determine how many variants behave equivalently. Current limits
include ISO-only date parsing, US English currency strings, selected unit
and information fields, literal styles without timers, limited pivot layouts
and cache-only DDE.

## Beyond the checklist

Full fidelity requires an inventory of commands, file formats and options,
plus comparisons for visual layout, input devices, assistive technologies,
performance, error handling and round trips. Any future external data or
macro support must preserve the offline default and require explicit user
permission. Native file checks used synthetic data and disabled document scripts.
Local area-link refresh and literal macro assignments were tested separately.
