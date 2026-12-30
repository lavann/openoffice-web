# Calc workflow coverage

[Open Calc](https://office.harten.io/apps/calc/) · [User guide](../calc/README.md) · [Roadmap](../ROADMAP.md) · [Verification](verification.md)

**78 of 80 selected workflows have a demonstrated example (97.5%).**
This snapshot covers [the 30 December 2026 build](https://github.com/lavann/openoffice-web/commit/d07771e4397fa5967998125ce1f64e5bdf47c1c8).
The [earlier build](https://github.com/lavann/openoffice-web/commit/d306848e7ef0005e9b575a76d1d30b1c86868f89)
covered 71 of the same 80 checks.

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
| [#184](https://github.com/lavann/openoffice-web/pull/184) | Consolidate linked ranges | Matching positions across two sheets agreed with native consolidation before and after an edit. Label matching remains open |
| [#185](https://github.com/lavann/openoffice-web/pull/185) | Set an individual point colour | OpenOffice read the selected fill and the default neighbouring fill after a parent style was added |
| [#186](https://github.com/lavann/openoffice-web/pull/186) | Solve a constrained integer problem | Native Solver and 25 independent evaluations both gave 21 at inputs 1 and 4. One constraint and up to two adjacent integer inputs |
| [#187](https://github.com/lavann/openoffice-web/pull/187) | Navigate with F6 and expose cell details | Chromium exposed address, selection, result and formula. Spoken screen-reader behaviour remains unchecked, so the combined check stays open |
| [#191](https://github.com/lavann/openoffice-web/pull/191) | Switch saved scenarios | Native Calc switched the saved scenarios from 9 to 21 and back. Authoring new scenarios and converting old formula inputs remain open |
| [#192](https://github.com/lavann/openoffice-web/pull/192) | Load the existing cell before F2 replacement | A validation test initially appended text to a pending value. Four repeated edits passed after correction |
| [#193](https://github.com/lavann/openoffice-web/pull/193) | Author a custom format code | Eight styles matched native display. The editor supports a subset of the format grammar, with up to three numeric sections |
| [#194](https://github.com/lavann/openoffice-web/pull/194) | Edit explicit unlocked inputs | Native protection flags were unchanged. A protected result changed from 4 to 42. Mixed locked and unlocked pastes were refused |
| [#195](https://github.com/lavann/openoffice-web/pull/195) | Accept or reject tracked edits | OpenOffice resaved two rejected, one accepted and one pending record. Linked, structural and protected histories stay outside the editor |
| [#196](https://github.com/lavann/openoffice-web/pull/196) | Download a separate Excel copy | All five test formulas recalculated on browser reopen. OpenOffice loaded the XLSX, recalculated a cross-sheet edit from 24 to 28 and saved it to ODS. Microsoft Excel itself was not tested |
| [#197](https://github.com/lavann/openoffice-web/pull/197) | Refresh an existing linked range | A deliberately selected local file supplied four values. The first test used an incorrect relative path. With the native path, a fresh OpenOffice refresh kept the dependent result at 42 |
| [#198](https://github.com/lavann/openoffice-web/pull/198) | Review and run an isolated Basic subset | Pasted literal assignments only. An isolated worker parsed the example, a separate approval applied it, and native UNO assignments reproduced the results. General Basic, VBA and embedded execution remain unsupported |

## Formula evidence

The browser engine recognises **297 of 398** names in the Apache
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
- The build passed 194 Rust integration tests and three library tests. A separate run over 44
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

Pass a new file path such as `comparison.ods` as the last argument to keep
the workbook for a separate native recalculation. The local test alone
does not launch OpenOffice or verify new behaviour against it.

## Names still unmatched

The 101 names below come from the same native catalogue. The grouping
is for planning. Some `_ADD` names are add-in variants. An existing function
with a similar spelling still needs a comparison of argument rules, return
types, errors and ODS tokens. DDE requires a separate permission decision.

| Area | Count | Native names |
| --- | ---: | --- |
| Reference and information | 12 | `AREAS`, `CELL`, `CURRENT`, `ERRORTYPE`, `GETPIVOTDATA`, `INFO`, `ISREF`, `SHEET`, `SHEETS`, `STYLE`, `TYPE`, `XOR` |
| Dates and calendar | 11 | `DATEVALUE`, `DAYSINMONTH`, `DAYSINYEAR`, `EASTERSUNDAY`, `ISLEAPYEAR`, `MONTHS`, `TIMEVALUE`, `WEEKNUM_ADD`, `WEEKS`, `WEEKSINYEAR`, `YEARS` |
| Text and representation | 12 | `ARABIC`, `ASC`, `BAHTTEXT`, `CLEAN`, `DOLLAR`, `FIXED`, `JIS`, `LEFTB`, `LENB`, `MIDB`, `RIGHTB`, `ROT13` |
| Securities and financial calculations | 26 | `ACCRINT`, `ACCRINTM`, `AMORDEGRC`, `AMORLINC`, `COUPDAYBS`, `COUPDAYS`, `COUPDAYSNC`, `COUPNCD`, `COUPNUM`, `COUPPCD`, `CUMIPMT_ADD`, `CUMPRINC_ADD`, `DURATION`, `DURATION_ADD`, `EFFECT_ADD`, `EUROCONVERT`, `MDURATION`, `NOMINAL_ADD`, `ODDFPRICE`, `ODDFYIELD`, `ODDLPRICE`, `ODDLYIELD`, `PRICE`, `PRICEMAT`, `YIELD`, `YIELDMAT` |
| Statistical functions | 25 | `B`, `BETADIST`, `BETAINV`, `BINOMDIST`, `CHIDIST`, `CHIINV`, `CHISQDIST`, `CHISQINV`, `CHITEST`, `CRITBINOM`, `FDIST`, `FINV`, `FTEST`, `GAMMA`, `GAMMADIST`, `GAMMAINV`, `GAMMALN`, `HYPGEOMDIST`, `NEGBINOMDIST`, `POISSON`, `PROB`, `TDIST`, `TINV`, `TTEST`, `ZTEST` |
| Engineering and mathematics | 14 | `BESSELI`, `BESSELJ`, `BESSELK`, `BESSELY`, `CONVERT`, `CONVERT_ADD`, `GCD_ADD`, `ISEVEN_ADD`, `ISODD_ADD`, `LCM_ADD`, `MULTINOMIAL`, `MUNIT`, `RANDBETWEEN`, `SERIESSUM` |
| External data | 1 | `DDE` |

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

### 15. Protection, review and accessibility · 3/4

S12, D392

- [x] Refuse edits on a protected sheet
- [x] Edit only unlocked protected ranges
- [x] Accept or reject tracked cell changes
- [ ] Verify keyboard and screen reader cell navigation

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

### 18. Calculation · 3/4

S13, S33

- [x] Recalculate dependants
- [x] Force a full recalculation
- [x] Reopen a native matrix result
- [ ] Verify each native function with arguments and results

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

- **Screen-reader navigation.** The browser exposes the active cell and its
  selection. Verify spoken output for a formula result, an edit, a range,
  a sheet switch and a locked cell with a real screen reader.
- **Function behaviour.** Reconcile the unmatched names above and test
  recognised functions with representative inputs, errors and round trips.
  Numeric agreement on the current sample cannot establish universal coverage.

## Beyond the checklist

Full fidelity requires an inventory of commands, file formats and options,
plus comparisons for visual layout, input devices, assistive technologies,
performance, error handling and round trips. Any future external data or
macro support must preserve the offline default and require explicit user
permission. Workbooks used for these checks ran without macros or external
refresh.
