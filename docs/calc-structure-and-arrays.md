# Check structural edits and array results in Calc

[Open Calc](https://office.harten.io/apps/calc/) · [Compatibility](calc-compatibility.md) · [Command inventory](calc-inventory.md) · [Roadmap](../ROADMAP.md)

These examples compare the browser spreadsheet with Apache OpenOffice
Calc 4.1.17. They cover [20 application changes](#comparison-record)
through [b5f6d23](https://github.com/lavann/openoffice-web/commit/b5f6d23d4c1274a0699acc1be235fa7be05343a2).
For the earlier fixed-width text and keyboard examples, see
[the first offline checks](calc-offline-checks.md).

## Two quick checks

### A reference that follows the edited value

1. In a blank workbook put **7** in A2.
2. In B4 enter `=INDIRECT(ADDRESS(-2;-1;4;0);0)`. The result is **7**.
3. In D4 enter `=ADDRESS(-2;-1;4;0)`. It returns the text **R[-2]C[-1]**.
   The offsets are relative to the cell where the address is used.
4. Save, reopen and change A2 to **19**. B4 now reads **19**.
   Undo restores **7** and redo restores **19**.
5. Save the edited file and open it in OpenOffice. Recalculate and check
   B4 again. A displayed cache alone can conceal a broken formula.

### A probability for each observation

1. Enter **1**, **2**, **3**, **4** in consecutive rows A1:A4.
2. In C1 enter `=CHIDIST(A1:A4;2)` and press **Ctrl+Shift+Enter**.
   Leave the four result cells empty before entering the formula.
3. Change A2 from **2** to **4**. Only the second probability changes.

| Cell | Before | After |
| --- | ---: | ---: |
| C1 | 0.606531 | 0.606531 |
| C2 | 0.367879 | 0.135335 |
| C3 | 0.223130 | 0.223130 |
| C4 | 0.135335 | 0.135335 |

The values here are rounded to six decimal places. The comparison used
the saved numeric values and fresh calculations in OpenOffice. For this
case the allowed difference was 0.00000001 times the larger of 1 and the
two absolute values. See [array formulas](calc-compatibility.md#native-arrays).

## Comparison record

### Structural edits and the worksheet edge

| PR | Behaviour | Native comparison |
| --- | --- | --- |
| [#382](https://github.com/lavann/openoffice-web/pull/382) | Inserted lines | A new cell stayed free of its neighbour’s imported comment. The old comment moved with its cell. |
| [#383](https://github.com/lavann/openoffice-web/pull/383) | Inherited validation | Reopened inserted lines retained whole-number limits. A subsequent leading-edge example required #385. |
| [#384](https://github.com/lavann/openoffice-web/pull/384) | Partial moves | Notes on blank cells and populated cells followed the affected positions through inserts and deletions. |
| [#385](https://github.com/lavann/openoffice-web/pull/385) | First row or column | A leading row inherited the original first row’s rule. A leading column stayed blank. Both authored and imported outputs agreed. |
| [#386](https://github.com/lavann/openoffice-web/pull/386) | Cell validation | Shifts moved the rules, including rules beyond the last populated cells. The browser limits projection to 100,000 bindings. |
| [#387](https://github.com/lavann/openoffice-web/pull/387) | Overflow | Both applications refused to discard a comment at the last row or column. This observation concerns comments. A validation-only boundary behaved differently in OpenOffice. |
| [#388](https://github.com/lavann/openoffice-web/pull/388) | List sources | Eight references agreed after correcting a deleted-range qualifier. Other relative and formula sources still need coverage. |
| [#389](https://github.com/lavann/openoffice-web/pull/389) | Limited shifts | Cells at distant worksheet edges survived edits confined to a different strip. |
| [#390](https://github.com/lavann/openoffice-web/pull/390) | Last cell | AMJ1048576 held 54 and the dependent cell held 55. F2 opened a visible editor locally. The hosted browser connector could read the values but rejected the F2 key. |

### Formula results

Each row shows the size of **one** comparison. The same checks were made
with the initial data and after an edit. For ROW and COLUMN the positions
include intentional blanks. For ADDRESS the dependent cell is a separate
check. The formula tests used saved ODS files and native calculations.

| PR | Formula family | Per input state |
| --- | --- | ---: |
| [#391](https://github.com/lavann/openoffice-web/pull/391) | NOT, ISEVEN, ISODD and a nested comparison | 16 |
| [#392](https://github.com/lavann/openoffice-web/pull/392) | CHOOSE with individual selectors | 16 |
| [#393](https://github.com/lavann/openoffice-web/pull/393) | Order statistics and percentiles | 20 |
| [#394](https://github.com/lavann/openoffice-web/pull/394) | ROW and COLUMN vectors, a rectangular sum and an edited dependency | 30 |
| [#395](https://github.com/lavann/openoffice-web/pull/395) | SLN, SYD, DB, DDB and VDB | 20 |
| [#396](https://github.com/lavann/openoffice-web/pull/396) | Binary, octal, decimal and hexadecimal conversion | 48 |
| [#397](https://github.com/lavann/openoffice-web/pull/397) | RANK with fixed and varying order | 15 |
| [#398](https://github.com/lavann/openoffice-web/pull/398) | FORECAST with multiple targets | 15 |
| [#399](https://github.com/lavann/openoffice-web/pull/399) | CONCATENATE with array members and scalar text | 16 |
| [#400](https://github.com/lavann/openoffice-web/pull/400) | ADDRESS in A1 and R1C1 notation | 19 |
| [#401](https://github.com/lavann/openoffice-web/pull/401) | Distribution functions and inverses | 40 |

## Scope of the results

These changes deepen existing workflows. They do not add 20 supported
command IDs to the inventory. The counts remain 75 supported for the
stated task, 112 partial, 439 missing or unconfirmed and 24 constrained.

The application build passed 304 Rust tests. Across 44 reference files,
199,079 results were compared, with four DGET cache differences and 319
unsupported comparisons. The [function examples](calc-function-examples.md)
are individual cases. They cannot establish every argument, profile,
workbook or user interaction. Outstanding checks include mixed dependent
objects, named and indirect references, iterative models, imported
layouts and a wider set of keyboard and screen-reader workflows.
