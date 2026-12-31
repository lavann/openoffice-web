# Calc checks for worksheets and printing

[Open Calc](https://office.harten.io/apps/calc/) · [Use the offline build](../calc/README.md) · [Command inventory](calc-inventory.md) · [Roadmap](../ROADMAP.md)

These exercises use two small ODS files created in the browser. They let
you reproduce a distinction that matters in everyday spreadsheets. Copying
a result can give the same number as copying its formula until someone
edits a source cell.

The checks below cover [the source through PR 444](https://github.com/lavann/openoffice-web/commit/014a4042193819bec9760c4c44cc0d3bf68df9fd).
At the 31 December 2026 check, the hosted application had been verified
through [PR 441](https://github.com/lavann/openoffice-web/pull/441). Use
the offline build for the last three changes.

## Copy results or share formulas

1. Download [Sheet fill](../calc/validate/fixtures/sheet-fill.ods?raw=true)
   and open the file in Calc. The four sheets have **11**, **22**, **33**
   and **44** in A1. Sheet1 contains `=A1*2` in B1.
2. On Sheet1 select **B1:D1**. Shift-click **Sheet3** so the first three
   tabs are marked and Sheet1 remains active.
3. Choose **Fill sheets** and accept **Values only**. Ungroup and check B1
   on Sheet2 and Sheet3. Both contain **22**. Sheet4 still says **Old**.
4. Undo the fill. Return to Sheet1, select the range and group again.
   Choose **Contents including formulas** and **Skip empty cells**. Ungroup.
   B1 is now **44** on Sheet2 and **66** on Sheet3. C1 keeps its old
   text because its source was empty.
5. Change A1 on Sheet3 to **35**. Its B1 should become **70**. Save as ODS,
   reopen the copy and check the formula bar.

Apache OpenOffice Calc 4.1.17 returned **22** on both destination sheets
by default. Enabling formulas produced **44** and **66**. The browser
checks exercised blank skipping separately and reopened the results in
OpenOffice. Grouped changes stop before writing if a destination is
locked, merged, filtered out, in a native array or subject to validation.

## Keep the gap out of the printout

Open [Print ranges](../calc/validate/fixtures/print-ranges.ods?raw=true).
The worksheet **Quarter one** has two saved ranges. Cell C3 contains the
word **EXCLUDE** between them.

1. Select **H8:I9**, open **Print** and choose **Add selection to print ranges**.
   The three sections should show **Revenue 12**, **Expense 24** and **Summary 12**.
2. Save to PDF from the browser using A4. On the tested Chromium build
   these fit on three pages. Search the PDF for **EXCLUDE**. It should
   occur zero times.
3. Choose **Edit print ranges**. Replace the list with `H8:I9` and `A1:B2`
   on separate lines. Check that Summary now comes first. Undo restores
   all three ranges.
4. Insert a row above row 2. The ranges become **A1:B3**, **E6:F7**
   and **H9:I10**. Save and reopen in Calc or OpenOffice to compare.

![Calc print preview showing three separate ranges and omitting the word EXCLUDE visible in the grid](screenshots/calc-print-ranges.png)

The native reference independently inserted a row and returned the same
three rectangles. Page size, font metrics, drawings and headers still need
separate comparisons. Hiding a row leaves its data in the ODS file.

## What the checks established

| Change | Independent check and remaining limit |
| --- | --- |
| [Clipboard edges](https://github.com/lavann/openoffice-web/pull/426) | A selected blank edge can carry a note or validation. The explicit range check covers up to 100,000 cells. |
| [Moved lists](https://github.com/lavann/openoffice-web/pull/427) and [filtered moves](https://github.com/lavann/openoffice-web/pull/428) | Tested live list choices and reopened sources. Filtered transfers were compared with equivalent individual native moves. A list spanning a hidden gap is refused. |
| [Chart references](https://github.com/lavann/openoffice-web/pull/429) | Four saved examples kept their labels, categories and values after moving source data. A further native edit checked that the series remained live. |
| [Clear groups](https://github.com/lavann/openoffice-web/pull/430), [outline levels](https://github.com/lavann/openoffice-web/pull/431) and [automatic outlines](https://github.com/lavann/openoffice-web/pull/432) | Checked nested row visibility at three depths. Automatic grouping recognises direct summary ranges above the formula. Column outlines are still open. |
| [Select tabs](https://github.com/lavann/openoffice-web/pull/433), [type together](https://github.com/lavann/openoffice-web/pull/434) and [fill sheets](https://github.com/lavann/openoffice-web/pull/435) | Native typing changed exactly three of four sheets. The example above distinguishes formulas, values and blanks. Arithmetic and format transfer remain open. |
| [AutoInput](https://github.com/lavann/openoffice-web/pull/436) | Seven keyboard examples matched, including competing labels and a blank gap. More languages and ordering cases remain. |
| [Add](https://github.com/lavann/openoffice-web/pull/437) and [edit print ranges](https://github.com/lavann/openoffice-web/pull/438) | Reordered ranges survived reopening. A regression caught and corrected a second shift on undo. |
| [Inactive sheets](https://github.com/lavann/openoffice-web/pull/439) and [inserted rows](https://github.com/lavann/openoffice-web/pull/440) | A three-sheet PDF excluded manually hidden, grouped and filtered labels. Twenty-eight native insertion cases clarified which row supplies visibility. |
| [Navigator](https://github.com/lavann/openoffice-web/pull/441) and [comments](https://github.com/lavann/openoffice-web/pull/442) | F5 reached the navigator. The browser selected the same named rectangle as the native controller. Comment addresses matched after a cut, removal and insertion. |
| [Full screen](https://github.com/lavann/openoffice-web/pull/443) | Both applications retained B2 and restored the toolbar. The native virtual display did not restore its original dimensions. Browser shortcut handling varies. |
| [Pivot destinations](https://github.com/lavann/openoffice-web/pull/444) | Five ODS comparisons matched the source and report coordinates across sheets. |

## How to read the results

The Wayfinder [specification and documentation](../README.md#inputs)
describe document state, reference updates, history and sheet operations.
The [Calc guide to selecting sheets](https://wiki.openoffice.org/wiki/Documentation/AOO4_User_Guides/Calc_Guide/Introducing_Calc/Selecting_Items_in_a_Sheet_or_Spreadsheet/Selecting_Sheets)
and [guide to Navigator](https://wiki.openoffice.org/wiki/Documentation/AOO4_User_Guides/Calc_Guide/Introducing_Calc/Using_the_Navigator)
describe the user actions. The native application provided the comparison.

The offline build passed 357 Rust tests and 28 browser scripts. The wider
44-file comparison still showed four cached DGET differences and 319
excluded results. These figures describe different checks. They cannot
be combined into a product parity percentage.
