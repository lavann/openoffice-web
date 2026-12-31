# Calc offline checks · 31 December 2026

[Open Calc](https://office.harten.io/apps/calc/) · [Feature inventory](calc-inventory.md) · [Roadmap](../ROADMAP.md) · [Compatibility notes](calc-compatibility.md)

## Try one of the comparisons

Enter **NYC00127**, **LON74212** and **ÅBO85211** in A1 through A3.
Enter `=SUM(C1:C3)` in F1. Select A1:A3 and choose **Data → Split**.
Choose **Fixed width**, enter **3, 6** and set field 2 to **Text**.
Check the preview and choose **Split text**.

![Calc preview showing three fixed-width records, field 2 set to Text and the leading zeroes in 001](screenshots/calc-fixed-width.png)

F1 should now show **50**. B1:B3 should contain the text identifiers
**001**, **742** and **852**. Undo should restore the three unsplit codes.
Redo, save as ODS and reopen in Apache OpenOffice Calc.

The first comparison appeared to pass because the visible values matched.
Two identifiers had a different cell type. Comparing the actual types led
to the per-field choice in [#377](https://github.com/lavann/openoffice-web/pull/377).
The reference for this check was OpenOffice’s fixed-width text import with
its second field configured as text, plus an independent ODS reopen.

## What was measured

[The original inventory](https://github.com/lavann/openoffice-web/pull/361)
captured 650 command IDs. The following 19 application changes each had a
separate pull request, a local container build, a native comparison and a
release verified against the hosted assets. The application under test is
[0f6eaa3](https://github.com/lavann/openoffice-web/commit/0f6eaa3340a3b852e5dd6e6cd94577401dab390a).

| Command assessment | Initial | After these changes |
| --- | ---: | ---: |
| Supported for the stated task | 60 | 75 |
| Partial | 96 | 112 |
| Missing or unconfirmed | 470 | 439 |
| Platform or offline constraint | 24 | 24 |

The inventory originally missed the dynamically created **+** control.
The corrected assessment includes its previous behaviour. These are
counts of command IDs, including individual drawing presets. They do not
measure a percentage of product parity.

## Feature checks

| Pull request | Workflow | Observed behaviour and limits |
| --- | --- | --- |
| [#362](https://github.com/lavann/openoffice-web/pull/362) | Row and column safety | An incomplete formula used to block saving after an edit. Calc now stops before moving data. OpenOffice retained error 520 and the unaffected formula gave 9. |
| [#363](https://github.com/lavann/openoffice-web/pull/363) | Fill directions | Ten cells agreed with native up, left and right commands. A single cell stayed unchanged on reverse fill. |
| [#364](https://github.com/lavann/openoffice-web/pull/364) | Value highlighting | Ctrl+F8 changed the rendered colours. OpenOffice toggled the mode and retained the original cell colours. Protected sheets are excluded. |
| [#365](https://github.com/lavann/openoffice-web/pull/365) | Headings | The grid expanded when headings disappeared. Selection still worked across a frozen boundary. OpenOffice returned the original values after toggling. |
| [#366](https://github.com/lavann/openoffice-web/pull/366) | Text to Columns | All eight fields and types matched the reference text import. A field starting with an equals sign stayed text. |
| [#367](https://github.com/lavann/openoffice-web/pull/367) | Insert sheets | Four sheet names and five cell observations agreed, including a cross-sheet result of 9. Placement is limited to the end. |
| [#368](https://github.com/lavann/openoffice-web/pull/368) | Spreadsheet templates | Three OTS files opened as untitled copies in OpenOffice. Two ODS files reopened with results of 11 and 12. |
| [#369](https://github.com/lavann/openoffice-web/pull/369) | Unlocked cells | Twelve Tab and Shift+Tab destinations agreed on a protected worksheet. One edit changed the dependent result to 24. |
| [#370](https://github.com/lavann/openoffice-web/pull/370) | Direct keyboard focus | The name box selected D2. Formula input and Shift+F4 produced =$A$1 with a value of 7 in both applications. |
| [#371](https://github.com/lavann/openoffice-web/pull/371) | Formula and status bars | Both native commands reported on, off and on again. All four layouts worked in the local browser. View remained reachable at 320 pixels. |
| [#372](https://github.com/lavann/openoffice-web/pull/372) | Text case | Twenty upper, lower and toggle-case checks agreed, including Straße and a literal beginning with an equals sign. |
| [#373](https://github.com/lavann/openoffice-web/pull/373) | Word and sentence case | All 58 reference-guided examples agreed. Punctuation, abbreviations and language-specific behaviour need additional independent tests. |
| [#374](https://github.com/lavann/openoffice-web/pull/374) | Sheet visibility | OpenOffice recalculated a visible formula using a hidden worksheet. Its value changed from 9 to 15 after an edit. |
| [#375](https://github.com/lavann/openoffice-web/pull/375) | Tab colours | OpenOffice read both RGB values, a recoloured hidden tab and a restored default. The dependent formula stayed at 11. |
| [#376](https://github.com/lavann/openoffice-web/pull/376) | Fixed-width fields | All nine displayed values agreed. Two text identifiers were numbers because the applications used different field types. |
| [#377](https://github.com/lavann/openoffice-web/pull/377) | Field types and skipping | With field 2 set to Text in both applications, all nine strings, types, numeric values and error codes agreed. |
| [#378](https://github.com/lavann/openoffice-web/pull/378) | Column selection list | The two applications selected Beta from repeated entries. Hart Office uses Alt+Down here to preserve Ctrl+D for Fill down. |
| [#379](https://github.com/lavann/openoffice-web/pull/379) | Special characters | Seven spacing, hyphenation and direction commands produced the same Unicode characters. A manual π entry and em dash also survived reopen. |
| [#380](https://github.com/lavann/openoffice-web/pull/380) | Backspace navigation | Shift+Backspace collapsed A1:B2 to B2. Ctrl+Backspace returned to the selection. Both inputs and the sum of 15 survived. |

## Regression evidence

- **286 Rust tests** passed on the final engine. The last two changes affected the browser interface only.
- **25 browser scripts** passed on the final standalone file with network access disabled. A further **71 container test runs** were spread across the 19 releases, including repeated regressions.
- **398 function names** were exercised. The 14 generated comparison files were byte-identical to the previously verified OpenOffice inputs covering 826 rows. This was a repeat of the browser checks against retained native evidence.
- The **44-workbook** comparison checked 199,079 results. Four DGET discrepancies remain against stored values and 319 cases were unsupported by that comparison. See the [formula evidence](calc-workflows.md#formula-evidence) for the difference between stored values and fresh calculation.
- **Orca** announced a formula changing from 42 to 54, a selection through B2, row and column coordinates, a second worksheet and a locked calculated cell. The first run stopped at the new Insert button. The corrected test followed the new tab order to **+**. On a protected sheet, Orca separately announced B1, D1, B3, C3 and B3 again as Tab moved forward and Shift+Tab moved back.
- **Hosted checks** exercised a representative action for 15 changes. For value highlighting, headings, direct keyboard focus and modified Backspace, the hosted browser connector could open the workbook but could not operate the necessary checkbox or key combination. Those effects were checked locally and against OpenOffice.

## What remains

The [inventory](calc-inventory.md) still contains unplaced native registry
entries, file adapters, settings and unconfirmed workflows. Next checks
include structure changes with dependent objects, unsupported formula
references, broader file exchange, printing, chart and drawing fidelity,
keyboard and screen-reader access, and independent workbooks. Macros,
external services and desktop integrations remain constrained by offline
operation. A complete match requires evidence beyond the selected examples.
