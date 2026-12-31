# Calc workbook checks · 31 December 2026

[Open Calc](https://office.harten.io/apps/calc/) · [User guide](../calc/README.md) · [Command inventory](calc-inventory.md) · [Roadmap](../ROADMAP.md)

These comparisons cover [the application through PR 424](https://github.com/lavann/openoffice-web/commit/3f1bfa5b3f8a6f563b9e7d2ddf9dba49874823ae).
They use synthetic spreadsheets in the offline browser build and Apache
OpenOffice Calc 4.1.17. Each check below has a specific scope. A matching
file, a matching calculation and a matching interaction are different
observations.

## Try three checks

### Move a named range

Enter **3**, **5** and **7** in A1:A3. Select A1:A3, press **Ctrl+F3**
and define **Inputs**. Put `=SUM(Inputs)` in F1 and `=SUM(A1:A3)` in F2.
Both show **15**. Cut A1:A3 and paste at C2. Both totals should still be
**15**. Change C3 to **9**. Both should now be **19**.

This exposed a defect in an earlier build. The direct formula followed
the move while the name stayed at A1:A3 and returned zero. The corrected
build also checks names that refer to a single cell or to empty cells
awaiting future input. An overlapping name wider than the moved region
keeps its coordinates.

### Calculate on demand

Enter **7** at A1 and `=A1+1` at B1 in a new workbook. Open
**Workbook → Options** and select **Manually with F9**. Change A1 to
**21**. B1 should still show **8** and the status line should prompt
you to update the results. Press **F9**. B1 should now show **22**.
Switch back to automatic calculation and edit A1 again.

Manual mode is stored in the ODS settings. Opening the file in Hart Office
still recalculates the workbook. Press F9 before saving if another reader
needs up-to-date stored results.

### Find the source of a formula error

| Cell | Enter | Expected result |
| --- | --- | --- |
| A1 | `0` | 0 |
| A2 | `3` | 3 |
| B1 | `=10/A1` | #DIV/0! |
| B2 | `=A2*2` | 6 |
| C1 | `=SUM(B1:B2)` | #DIV/0! |
| D1 | `=C1+1` | #DIV/0! |

Choose D1, then **Trace → Errors**. In both applications the trace
contained three arrows. Hart Office also lists the inputs and their
destination cells. Follow A1, change its value to **2**, then return to
D1. It should show **12** and no error links.

![The error trace shows the input that caused division by zero, its contribution to a sum, and the dependent calculation](screenshots/calc-error-trace.png)

## Comparison record

### Workbook settings, arrays and names

| PR | Behaviour | Comparison and limits |
| --- | --- | --- |
| [403](https://github.com/lavann/openoffice-web/pull/403) | Iteration | Five files confirmed the stored settings and results. Disabling the example returned Err:522. More complex nonconvergent cycles remain open. |
| [404](https://github.com/lavann/openoffice-web/pull/404) | Text matching | Compared eight combinations of case, whole-cell and regular expression options. Four saved files matched 20 results. Pattern syntax still has limits. |
| [405](https://github.com/lavann/openoffice-web/pull/405) | Shift an array | The complete 2 × 2 block moved in four directions. After an input edit, its dependent total rose from 124 to 134. |
| [406](https://github.com/lavann/openoffice-web/pull/406) | Cut an array | Same-sheet and cross-sheet moves retained inputs. Reopened files responded to further edits. Partial sources and overlaps are guarded. |
| [407](https://github.com/lavann/openoffice-web/pull/407) | Copy an array | Ten blocks across four outputs retained their expected formulas and values. Repeated blocks had separate input references. |
| [408](https://github.com/lavann/openoffice-web/pull/408) | Delete an array | Row, column, up and left deletions moved adjacent values. Undo restored the original matrix and total. See the error difference below. |
| [409](https://github.com/lavann/openoffice-web/pull/409) | Cut named inputs | Four named rectangles and five results agreed in each of three workbooks, including a previously blank range and a transfer to another sheet. |

**Deleted references.** In the tested SUM formulas both applications
immediately reported `#REF!` (524). After saving and reopening,
OpenOffice reported `#NAME?` (525) for its own file and the Hart Office
file. The stored formulas matched. Hart Office continued to show
`#REF!`. The [compatibility guide](calc-compatibility.md#structural-edits)
keeps this discrepancy visible.

### Comments, rules and workbook navigation

| PR | Behaviour | Comparison and limits |
| --- | --- | --- |
| [410](https://github.com/lavann/openoffice-web/pull/410) | Cut comments | Checked 16 positions, texts and authors across four outputs. A new-sheet save originally lost attribution. The corrected path retained it. |
| [411](https://github.com/lavann/openoffice-web/pull/411) | Copy comments | Checked 42 annotations across four outputs. Edited copies retained their original author. Large and ambiguous expansions can be refused. |
| [412](https://github.com/lavann/openoffice-web/pull/412) | Cut validation | Checked 30 positions, including the rule on an otherwise blank cell. The destination check runs before transfer. |
| [413](https://github.com/lavann/openoffice-web/pull/413) | Copy validation | Checked 44 positions, titles and help. An accepted ordinary paste replaces the corresponding rules. Plain text and Paste Special are separate paths. |
| [414](https://github.com/lavann/openoffice-web/pull/414), [415](https://github.com/lavann/openoffice-web/pull/415) | Create names from headings | Four heading edges generated matching name mappings. A local container test caught a late dialog-close event that redirected typing. These changes first shipped together after the focus correction. |
| [416](https://github.com/lavann/openoffice-web/pull/416) | Insert a name | A named formula changed from 36 to 48 and responded to another native edit. Ctrl+F3 in the editor is a browser shortcut. |
| [417](https://github.com/lavann/openoffice-web/pull/417) | Paste name list | Two outputs matched OpenOffice’s name list. Both absolute addresses remained plain text despite the leading equals sign. |

### Calculation, tracing and text entry

| PR | Behaviour | Comparison and limits |
| --- | --- | --- |
| [418](https://github.com/lavann/openoffice-web/pull/418) | Manual calculation | Four saved outputs confirmed the mode and the difference between an ordinary edit and an explicit recalculation. |
| [419](https://github.com/lavann/openoffice-web/pull/419) | Trace errors | The three-arrow example above also matched after the repair. The trace is bounded and cannot resolve every computed reference. |
| [420](https://github.com/lavann/openoffice-web/pull/420) | Trace levels | Adding then removing levels gave counts of 1, 2, 3, 2, 1, 0 for precedents and 1, 2, 4, 2, 1, 0 for dependents. |
| [421](https://github.com/lavann/openoffice-web/pull/421) | Refresh arrows | Explicit refresh agreed before and after edits. Holding a diagram at a fixed address is a browser workflow. The native toggle probe was inconclusive. |
| [422](https://github.com/lavann/openoffice-web/pull/422) | Repeat Search | Find Next agreed on the row sequences 1–4–6, 1–6 and 1–6–8. Ctrl+Shift+F passed offline and in the local container. The hosted connector rejected that key combination. |
| [423](https://github.com/lavann/openoffice-web/pull/423) | Kana conversion | The two native commands matched 22 comparisons. Unpaired characters and half-width kana remain unchanged. |
| [424](https://github.com/lavann/openoffice-web/pull/424) | Character width | Both directions matched 22 comparisons including spaces, punctuation, voiced kana, mixed scripts, numbers and a formula. Further scripts and combinations remain outside these examples. |

## What is still open

The [inventory](calc-inventory.md) records 81 supported tasks, 119 partial,
426 missing or unconfirmed commands and 24 constraints in the 650-command
catalogue. These classifications do not measure complete product parity.
The broader 44-workbook comparison still has four DGET cache differences
among 199,079 comparisons and 319 excluded comparisons. The 398 function
examples do not cover every argument, profile or workbook.

The final standalone build was also exercised offline on Linux with Orca.
The speech log included B1 changing from 42 to 54, a B1:B2 selection,
row and column announcements, a sheet change and a locked formula cell.
This covers that keyboard path and screen reader only.

Further work includes references inside complex validation expressions,
operations on mixed objects, additional labels and names, iterative models,
formula auditing, file exchange and independent accessibility checks.
See the [roadmap](../ROADMAP.md) for the wider scope.
