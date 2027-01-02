# Roadmap to Apache OpenOffice parity

[Hart Office](https://office.harten.io/) · [Feature releases](#feature-releases) · [Calc roadmap](ROADMAP.md) · [Changelog](CHANGELOG.md) · [Wayfinder inputs](README.md#inputs)

## Available now

- [Calc](calc/README.md) opens and saves ODS workbooks. Its first milestone
  covers the seven stages in the [Calc roadmap](ROADMAP.md). Later releases
  added offline access, formatting, charts, recovery and version comparison.
  The [command inventory](docs/calc-inventory.md) tracks remaining gaps.
- [Writer](writer/README.md) opens, edits and saves ODT documents. Its first
  release includes paragraph editing, tables, pictures and review of supported
  changes. Broader pagination and tracked-change coverage remain open.

## Feature releases

[Open Hart Office](https://office.harten.io/) · [Use Calc offline](https://office.harten.io/apps/calc/offline/) · [Full changelog](CHANGELOG.md)

The newest changes appear first. **Next release** lists features in the source
that are awaiting a live check. Dated releases have been checked on the
[public site](https://office.harten.io/). Each link leads to the change or
its instructions. For older milestones, see the [build log](docs/build-log.md).

### 2 January 2027 · Direct PDF downloads

| App | What you can do | PR |
| --- | --- | --- |
| Calc | Download a PDF using one worksheet’s saved paper size and orientation. | [#679](https://github.com/lavann/openoffice-web/pull/679) |

### 2 January 2027 · Excel text size

| App | What you can do | PR |
| --- | --- | --- |
| Calc | Keep default-sized bold and coloured text at 10 pt in Excel copies. | [#678](https://github.com/lavann/openoffice-web/pull/678) |

### 2 January 2027 · Protected forms and read-only access

| App | What you can do | PR |
| --- | --- | --- |
| Calc | Jump to a specific editable cell within a protected range by typing its full address in Inputs. | [#676](https://github.com/lavann/openoffice-web/pull/676) |
| Calc | Find a protected form’s inputs in read-only mode before choosing Edit a copy. | [#675](https://github.com/lavann/openoffice-web/pull/675) |
| Calc | See which inputs an editable copy will allow while reviewing a protected form read-only. | [#674](https://github.com/lavann/openoffice-web/pull/674) |
| Calc | Send a protected Excel form with editable input cells and locked formulas. | [#673](https://github.com/lavann/openoffice-web/pull/673) |

### 2 January 2027 · Input cells on protected sheets

| App | What you can do | PR |
| --- | --- | --- |
| Calc | Find an editable range on a protected sheet and jump to its first visible input. | [#672](https://github.com/lavann/openoffice-web/pull/672) |
| Calc | Highlight editable inputs on a protected worksheet without changing the printed form. | [#671](https://github.com/lavann/openoffice-web/pull/671) |
| Calc | Edit explicitly unlocked cells in a protected Excel worksheet and keep the protection when saving ODS. | [#670](https://github.com/lavann/openoffice-web/pull/670) |

### 2 January 2027 · Formatted values and calculation compatibility

| App | What you can do | PR |
| --- | --- | --- |
| Calc | Check one-input what-if tables against OpenOffice’s first-sheet range behaviour. | [#669](https://github.com/lavann/openoffice-web/pull/669) |
| Calc | Hear one formatted amount in the grid and inspect its stored value separately. | [#668](https://github.com/lavann/openoffice-web/pull/668) |

### 2 January 2027 · Templates, accessible values and clipboard controls

| App | What you can do | PR |
| --- | --- | --- |
| Calc | Press Escape or use the Clipboard controls to cancel a pending move or copy. | [#666](https://github.com/lavann/openoffice-web/pull/666) |
| Calc | Download a workbook from an edited template without changing the template’s Save destination. | [#665](https://github.com/lavann/openoffice-web/pull/665) |
| Calc | Read the saved number format alongside the cell result in the accessible grid and Cell details. | [#664](https://github.com/lavann/openoffice-web/pull/664) |
| Calc | Open an OTS for editing and save a revised template while ordinary Open still creates an ODS working copy. | [#663](https://github.com/lavann/openoffice-web/pull/663) |

### 2 January 2027 · What-if model calculations

| App | What you can do | PR |
| --- | --- | --- |
| Calc | Choose workbook names for a what-if model, its inputs and the series to compare. | [#662](https://github.com/lavann/openoffice-web/pull/662) |
| Calc | Include sums, averages and other range calculations in a what-if model. | [#661](https://github.com/lavann/openoffice-web/pull/661) |
| Calc | Try assumptions in models that use intermediate calculations on the same sheet. | [#660](https://github.com/lavann/openoffice-web/pull/660) |

### 2 January 2027 · Links within a workbook

| App | What you can do | PR |
| --- | --- | --- |
| Calc | Remove a workbook link and leave its display text in the cell. | [#659](https://github.com/lavann/openoffice-web/pull/659) |
| Calc | Follow the selected cell’s internal link from the formula bar. | [#658](https://github.com/lavann/openoffice-web/pull/658) |
| Calc | Insert, edit and follow links to visible cells and ranges in the same workbook. | [#657](https://github.com/lavann/openoffice-web/pull/657) |

### 2 January 2027 · Live what-if tables

| App | What you can do | PR |
| --- | --- | --- |
| Calc | Compare several model formulas against the same set of assumptions. | [#656](https://github.com/lavann/openoffice-web/pull/656) |
| Calc | Compare two inputs at once with an editable what-if grid. | [#655](https://github.com/lavann/openoffice-web/pull/655) |
| Calc | Preview one input series and insert a live what-if table beside it. | [#654](https://github.com/lavann/openoffice-web/pull/654) |
| Calc | Recalculate one- and two-input TABLE formulas without changing the original input cells. | [#653](https://github.com/lavann/openoffice-web/pull/653) |

### 2 January 2027 · Excel borders and blank cells

| App | What you can do | PR |
| --- | --- | --- |
| Calc | Keep formatted blank cells empty and ready for input in Excel copies. | [#652](https://github.com/lavann/openoffice-web/pull/652) |
| Calc | Keep coloured borders on individual cell edges when exchanging Excel files. | [#651](https://github.com/lavann/openoffice-web/pull/651) |

### 2 January 2027 · Excel amounts and cell alignment

| App | What you can do | PR |
| --- | --- | --- |
| Calc | Keep pound, dollar, euro and yen amounts with their chosen decimal places in Excel copies. | [#650](https://github.com/lavann/openoffice-web/pull/650) |
| Calc | Keep fixed decimal places, thousands separators and percentage precision in Excel files. | [#649](https://github.com/lavann/openoffice-web/pull/649) |
| Calc | Keep cell alignment, wrapping, shrink-to-fit and supported rotation angles in Excel copies. | [#648](https://github.com/lavann/openoffice-web/pull/648) |

### 2 January 2027 · Excel cell styles and rapid formatting

| App | What you can do | PR |
| --- | --- | --- |
| Calc | Apply quick formatting commands in sequence without losing earlier changes. | [#647](https://github.com/lavann/openoffice-web/pull/647) |
| Calc | Preserve single and double underlining and strikeout in both Excel and ODS. | [#646](https://github.com/lavann/openoffice-web/pull/646) |
| Calc | Keep font families, sizes, bold, italic and text colours in an Excel copy. | [#645](https://github.com/lavann/openoffice-web/pull/645) |
| Calc | Keep solid background colours on populated cells in Excel copies. | [#644](https://github.com/lavann/openoffice-web/pull/644) |

### 2 January 2027 · Excel export choices

| App | What you can do | PR |
| --- | --- | --- |
| Calc | Review which details to share and choose whether to keep formulas in separate Excel export controls. | [#642](https://github.com/lavann/openoffice-web/pull/642) |

### 2 January 2027 · Excel protection and current results

| App | What you can do | PR |
| --- | --- | --- |
| Calc | Update pending results before downloading an Excel copy without switching off manual calculation. | [#641](https://github.com/lavann/openoffice-web/pull/641) |
| Calc | Keep a whole worksheet locked without a password in Excel and ODS copies. | [#640](https://github.com/lavann/openoffice-web/pull/640) |
| Calc | Carry a passwordless workbook structure lock in Hart Office. Use ODS for this lock in OpenOffice. | [#639](https://github.com/lavann/openoffice-web/pull/639) |

### 2 January 2027 · Excel page settings and printed fields

| App | What you can do | PR |
| --- | --- | --- |
| Calc | Choose whether to include printed headers, footers and page fields in an Excel copy. | [#638](https://github.com/lavann/openoffice-web/pull/638) |
| Calc | Fit an Excel worksheet to a chosen number of pages wide or tall and leave the other axis automatic. | [#637](https://github.com/lavann/openoffice-web/pull/637) |
| Calc | Carry paper size, orientation, margins, print order and scale into an Excel copy. | [#636](https://github.com/lavann/openoffice-web/pull/636) |

### 2 January 2027 · Excel print ranges and page breaks

| App | What you can do | PR |
| --- | --- | --- |
| Calc | Keep manual row and column page breaks in an Excel copy. | [#635](https://github.com/lavann/openoffice-web/pull/635) |
| Calc | Repeat selected rows and columns on printed pages after converting an Excel workbook. | [#634](https://github.com/lavann/openoffice-web/pull/634) |
| Calc | Keep single and multiple worksheet print ranges when exchanging Excel files. | [#633](https://github.com/lavann/openoffice-web/pull/633) |

### 2 January 2027 · Custom validation in Excel files

| App | What you can do | PR |
| --- | --- | --- |
| Calc | Keep supported custom validation formulas in an Excel copy and convert them back into Calc rules. | [#632](https://github.com/lavann/openoffice-web/pull/632) |

### 2 January 2027 · Excel validation and drop-downs

| App | What you can do | PR |
| --- | --- | --- |
| Calc | Keep drop-down lists connected to fixed cell ranges and workbook names in Excel copies. | [#631](https://github.com/lavann/openoffice-web/pull/631) |
| Calc | Keep date and time validation limits in an Excel download. | [#630](https://github.com/lavann/openoffice-web/pull/630) |
| Calc | Include fixed number, text length and drop-down rules in an Excel copy. | [#629](https://github.com/lavann/openoffice-web/pull/629) |

### 2 January 2027 · Excel notes and authors

| App | What you can do | PR |
| --- | --- | --- |
| Calc | Include classic cell notes and their authors when downloading an Excel copy. | [#628](https://github.com/lavann/openoffice-web/pull/628) |

### 2 January 2027 · Blank rows and Excel row layout

| App | What you can do | PR |
| --- | --- | --- |
| Calc | Hide and restore blank rows below the data and keep their height when saving. | [#627](https://github.com/lavann/openoffice-web/pull/627) |
| Calc | Export row heights and visibility, including empty and filtered rows, in an Excel copy. | [#626](https://github.com/lavann/openoffice-web/pull/626) |

### 2 January 2027 · Tab colours and column widths

| App | What you can do | PR |
| --- | --- | --- |
| Calc | Keep saved column widths and hidden columns when downloading an Excel copy. | [#625](https://github.com/lavann/openoffice-web/pull/625) |
| Calc | Bring direct RGB tab colours into Calc and keep them when exporting an Excel copy. | [#624](https://github.com/lavann/openoffice-web/pull/624) |

### 2 January 2027 · Hidden worksheets in Excel exchange

| App | What you can do | PR |
| --- | --- | --- |
| Calc | Keep hidden Excel sheets out of the tab strip and preserve their formula references. | [#623](https://github.com/lavann/openoffice-web/pull/623) |

### 2 January 2027 · Drawing tools and navigation

| App | What you can do | PR |
| --- | --- | --- |
| Calc | Remove a drawing with confirmation and restore it with Undo. | [#621](https://github.com/lavann/openoffice-web/pull/621) |
| Calc | Search for worksheet drawings in Navigator and jump to the cell under a drawing’s upper left corner. | [#620](https://github.com/lavann/openoffice-web/pull/620) |
| Calc | Flip a picture horizontally or vertically with a preview and undo. | [#619](https://github.com/lavann/openoffice-web/pull/619) |
| Calc | Draw straight horizontal, vertical or diagonal worksheet lines with a chosen stroke. | [#618](https://github.com/lavann/openoffice-web/pull/618) |

### 2 January 2027 · Drawing properties and placement

| App | What you can do | PR |
| --- | --- | --- |
| Calc | Fit a drawing to a cell range or align it with a selected edge or centre. | [#617](https://github.com/lavann/openoffice-web/pull/617) |
| Calc | Reposition and resize a saved page rectangle or ellipse while preserving its style. | [#616](https://github.com/lavann/openoffice-web/pull/616) |
| Calc | Edit a new drawing or use a saved rectangle or ellipse as a template. | [#615](https://github.com/lavann/openoffice-web/pull/615) |

### 2 January 2027 · Worksheet drawings

| App | What you can do | PR |
| --- | --- | --- |
| Calc | Draw rectangles and ellipses with a title, fill colour and outline on the worksheet. | [#614](https://github.com/lavann/openoffice-web/pull/614) |

### 2 January 2027 · Image crop, display modes and transparency

| App | What you can do | PR |
| --- | --- | --- |
| Calc | Crop a picture from four sides and reset it after saving, with the source image intact. | [#613](https://github.com/lavann/openoffice-web/pull/613) |
| Calc | Choose greyscale, black and white or watermark display and set picture transparency. | [#612](https://github.com/lavann/openoffice-web/pull/612) |

### 2 January 2027 · Adjustable picture colours

| App | What you can do | PR |
| --- | --- | --- |
| Calc | Set brightness, contrast, gamma and RGB channels without replacing picture bytes. | [#611](https://github.com/lavann/openoffice-web/pull/611) |

### 2 January 2027 · Noise, contours and relief

| App | What you can do | PR |
| --- | --- | --- |
| Calc | Change the light direction for an embossed picture effect. | [#610](https://github.com/lavann/openoffice-web/pull/610) |
| Calc | Trace picture contours with a Sobel filter and invert the outline. | [#609](https://github.com/lavann/openoffice-web/pull/609) |
| Calc | Suppress isolated speckles while retaining sharp picture boundaries. | [#608](https://github.com/lavann/openoffice-web/pull/608) |

### 2 January 2027 · Palette and detail controls

| App | What you can do | PR |
| --- | --- | --- |
| Calc | Sharpen local contrast without changing an image’s size. | [#607](https://github.com/lavann/openoffice-web/pull/607) |
| Calc | Smooth a picture with an adjustable strength and preview. | [#606](https://github.com/lavann/openoffice-web/pull/606) |
| Calc | Cycle picture colours by frequency with a pop art preview. | [#605](https://github.com/lavann/openoffice-web/pull/605) |
| Calc | Posterize a picture by choosing how many colours to keep. | [#604](https://github.com/lavann/openoffice-web/pull/604) |

### 2 January 2027 · Mosaic, sepia and solarization

| App | What you can do | PR |
| --- | --- | --- |
| Calc | Turn an image into a mosaic with independent tile width and height. | [#603](https://github.com/lavann/openoffice-web/pull/603) |
| Calc | Adjust the strength of a warm sepia picture effect before applying. | [#602](https://github.com/lavann/openoffice-web/pull/602) |
| Calc | Solarize an embedded picture and set the brightness threshold before applying. | [#601](https://github.com/lavann/openoffice-web/pull/601) |

### 2 January 2027 · Embedded picture editing

| App | What you can do | PR |
| --- | --- | --- |
| Calc | Invert an embedded picture with a side-by-side preview, then undo or save the result. | [#600](https://github.com/lavann/openoffice-web/pull/600) |

### 2 January 2027 · Keyboard undo from toolbar buttons

| App | What you can do | PR |
| --- | --- | --- |
| Calc | Undo or redo from toolbar, paging, sheet tab and status buttons after review. | [#599](https://github.com/lavann/openoffice-web/pull/599) |

### 2 January 2027 · Rejecting linked changes

| App | What you can do | PR |
| --- | --- | --- |
| Calc | Reject every pending step in matching cells, with confirmation and one undo. | [#597](https://github.com/lavann/openoffice-web/pull/597) |

### 2 January 2027 · Finding and resolving unrecorded edits

| App | What you can do | PR |
| --- | --- | --- |
| Calc | Distinguish the recording author from the author of a one-off change in keyboard and assistive workflows. | [#596](https://github.com/lavann/openoffice-web/pull/596) |
| Calc | Spot a later unrecorded edit by its square corner or hear it in the active cell description. | [#595](https://github.com/lavann/openoffice-web/pull/595) |
| Calc | Jump from a blocked save to the pending cells that need attention. | [#594](https://github.com/lavann/openoffice-web/pull/594) |
| Calc | Find unrecorded edits that block saving, including cells cleared since the last change. | [#593](https://github.com/lavann/openoffice-web/pull/593) |
| Calc | Record a later formula change on a pending cell and recover the previous expression. | [#592](https://github.com/lavann/openoffice-web/pull/592) |

### 2 January 2027 · Validation and recording status

| App | What you can do | PR |
| --- | --- | --- |
| Calc | See the recording author and stop recording from the status bar. | [#591](https://github.com/lavann/openoffice-web/pull/591) |
| Calc | Record typed values under validation rules, with a chance to decline warnings before an edit. | [#590](https://github.com/lavann/openoffice-web/pull/590) |

### 2 January 2027 · Reviewing Paste Special results

| App | What you can do | PR |
| --- | --- | --- |
| Calc | Track Paste Special results, including arithmetic, links, transposed cells and skipped blanks. | [#589](https://github.com/lavann/openoffice-web/pull/589) |

### 2 January 2027 · Reviewing copied and filled cells

| App | What you can do | PR |
| --- | --- | --- |
| Calc | Review a fill in any of four directions, with adjusted formulas and one-step undo. | [#588](https://github.com/lavann/openoffice-web/pull/588) |
| Calc | Track a normal copy and paste, including adjusted formulas and repeated destinations. | [#587](https://github.com/lavann/openoffice-web/pull/587) |

### 2 January 2027 · Reviewing cleared cells

| App | What you can do | PR |
| --- | --- | --- |
| Calc | Clear tracked cells with Delete or Backspace and review or undo the removal. | [#586](https://github.com/lavann/openoffice-web/pull/586) |

### 2 January 2027 · Pasting with change recording

| App | What you can do | PR |
| --- | --- | --- |
| Calc | Record pasted text as a group, including formulas, and undo the entire paste in one step. | [#585](https://github.com/lavann/openoffice-web/pull/585) |

### 2 January 2027 · Recording formula changes

| App | What you can do | PR |
| --- | --- | --- |
| Calc | Record a formula replacement and review the earlier expression after saving and reopening. | [#584](https://github.com/lavann/openoffice-web/pull/584) |

### 2 January 2027 · Restoring earlier formulas

| App | What you can do | PR |
| --- | --- | --- |
| Calc | Recover an earlier formula from a tracked change and recalculate when its inputs change. | [#583](https://github.com/lavann/openoffice-web/pull/583) |

### 2 January 2027 · Review tools and offline help

| App | What you can do | PR |
| --- | --- | --- |
| Calc | Open offline guidance from Review or Record entries without losing the filters or the author field. | [#580](https://github.com/lavann/openoffice-web/pull/580) |
| Calc | Spot pending review cells on the grid and hear the review state when moving between cells. | [#579](https://github.com/lavann/openoffice-web/pull/579) |
| Calc | Choose an exact author in Review, including changes with no recorded author. | [#578](https://github.com/lavann/openoffice-web/pull/578) |
| Calc | See which calculation engine is running and check the software licence from Help. | [#577](https://github.com/lavann/openoffice-web/pull/577) |

### 2 January 2027 · Inspecting formula differences

| App | What you can do | PR |
| --- | --- | --- |
| Calc | Select an address in the comparison report to inspect that cell in the current workbook. | [#576](https://github.com/lavann/openoffice-web/pull/576) |
| Calc | Include formula text when comparing a selection with a version or a local file. | [#575](https://github.com/lavann/openoffice-web/pull/575) |

### 2 January 2027 · Decisions on matching cells

| App | What you can do | PR |
| --- | --- | --- |
| Calc | Confirm one decision for the cells matching your review filters, then undo it as a group. | [#574](https://github.com/lavann/openoffice-web/pull/574) |

### 2 January 2027 · Review comments

| App | What you can do | PR |
| --- | --- | --- |
| Calc | Add a comment to a pending value change, search its text or read it in a read-only file. | [#573](https://github.com/lavann/openoffice-web/pull/573) |

### 2 January 2027 · Recording cell entries

| App | What you can do | PR |
| --- | --- | --- |
| Calc | Record individual values as you type, including the first change in a workbook. | [#572](https://github.com/lavann/openoffice-web/pull/572) |

### 2 January 2027 · Read-only search

| App | What you can do | PR |
| --- | --- | --- |
| Calc | Paste text into search fields in a read-only workbook while keeping worksheet paste disabled. | [#570](https://github.com/lavann/openoffice-web/pull/570) |

### 2 January 2027 · Read-only review

| App | What you can do | PR |
| --- | --- | --- |
| Calc | Inspect pending edits and show the cells without changing their review status. Use Edit a copy to make decisions. | [#569](https://github.com/lavann/openoffice-web/pull/569) |

### 2 January 2027 · Finding changes

| App | What you can do | PR |
| --- | --- | --- |
| Calc | Jump from a filtered change to its worksheet cell without deciding the change. | [#568](https://github.com/lavann/openoffice-web/pull/568) |
| Calc | Limit pending changes by their recorded dates, including both endpoints. | [#567](https://github.com/lavann/openoffice-web/pull/567) |
| Calc | Review pending changes within the selected cells on the active sheet. | [#566](https://github.com/lavann/openoffice-web/pull/566) |
| Calc | Narrow pending changes by cell, sheet, author or date before making a review decision. | [#565](https://github.com/lavann/openoffice-web/pull/565) |

### 2 January 2027 · Recording a replacement value

| App | What you can do | PR |
| --- | --- | --- |
| Calc | Record a later value in a pending change with an optional author. Save and reopen the ODS file to review the steps individually. | [#564](https://github.com/lavann/openoffice-web/pull/564) |

### 2 January 2027 · Linked change review

| App | What you can do | PR |
| --- | --- | --- |
| Calc | Review successive edits to the same cell. Reject the latest step or accept the whole chain. | [#563](https://github.com/lavann/openoffice-web/pull/563) |

### 2 January 2027 · Safer saves during review

| App | What you can do | PR |
| --- | --- | --- |
| Calc | Protect an independent pending change from being overwritten when you save an ODS file. Undo a conflicting edit, resolve the original change and save again. | [#562](https://github.com/lavann/openoffice-web/pull/562) |

### 1 January 2027 · Worksheet view and offline help

| App | What you can do | PR |
| --- | --- | --- |
| Calc | Open offline help from a read-only workbook and find guidance for the home chevron, version history and scrollbars. | [#559](https://github.com/lavann/openoffice-web/pull/559) |
| Calc | Show both scrollbars, either one or neither in the current view. | [#558](https://github.com/lavann/openoffice-web/pull/558) |
| Calc | Hide sheet tabs, navigate with the keyboard and bring tabs back from the current sheet. | [#557](https://github.com/lavann/openoffice-web/pull/557) |

### 1 January 2027 · Grid colour and selective version export

| App | What you can do | PR |
| --- | --- | --- |
| Calc | Choose the grid line colour in View and keep the setting in an ODS file. | [#556](https://github.com/lavann/openoffice-web/pull/556) |
| Calc | Exclude one version in a downloaded copy. Keep the original and the other snapshots intact. | [#555](https://github.com/lavann/openoffice-web/pull/555) |

### 1 January 2027 · Versioned exports

| App | What you can do | PR |
| --- | --- | --- |
| Calc | Add a snapshot with an optional author and comment to a downloaded copy. | [#554](https://github.com/lavann/openoffice-web/pull/554) |
| Calc | Download an ODS copy without earlier stored versions while preserving the original and its history. | [#553](https://github.com/lavann/openoffice-web/pull/553) |

### 1 January 2027 · Home navigation and keyboard help

| App | What you can do | PR |
| --- | --- | --- |
| Calc | Return to the Office app tiles with the left chevron. Use the arrows on the right to scroll the tools. | [#552](https://github.com/lavann/openoffice-web/pull/552) |
| Calc | Tab from New to Open without losing the keyboard help tip when the dialog closes. | [#551](https://github.com/lavann/openoffice-web/pull/551) |

### 1 January 2027 · Read-only files, recovery and version history

| App | What you can do | PR |
| --- | --- | --- |
| Calc | See how many earlier versions a file lists and get a reminder before sharing a copy. | [#550](https://github.com/lavann/openoffice-web/pull/550) |
| Calc | Compare selected results with another local workbook without changing the active file. | [#549](https://github.com/lavann/openoffice-web/pull/549) |
| Calc | Compare selected results with an earlier version stored in the file. | [#548](https://github.com/lavann/openoffice-web/pull/548) |
| Calc | Download an earlier version without replacing current edits. | [#547](https://github.com/lavann/openoffice-web/pull/547) |
| Calc | Inspect stored ODS versions, read comments and open a version read-only. | [#546](https://github.com/lavann/openoffice-web/pull/546) |
| Calc | Download a recovery copy without closing the current workbook. | [#545](https://github.com/lavann/openoffice-web/pull/545) |
| Calc | Get a warning before replacing a restored workbook that has yet to be saved. | [#544](https://github.com/lavann/openoffice-web/pull/544) |
| Calc | Save again while the first write is finishing, without losing the newer edit. | [#543](https://github.com/lavann/openoffice-web/pull/543) |
| Calc | Reopen a recent file in its previous viewing mode or change that choice. | [#542](https://github.com/lavann/openoffice-web/pull/542) |
| Calc | Download the original file from read-only mode with its contents unchanged. | [#541](https://github.com/lavann/openoffice-web/pull/541) |
| Calc | Print or export selected cells from a read-only workbook. | [#540](https://github.com/lavann/openoffice-web/pull/540) |
| Calc | Find text or calculated values in read-only workbooks. | [#539](https://github.com/lavann/openoffice-web/pull/539) |
| Calc | Edit a separate copy while preserving sheet protection. | [#538](https://github.com/lavann/openoffice-web/pull/538) |
| Calc | Open ODS, OTS and XLSX files read-only. | [#537](https://github.com/lavann/openoffice-web/pull/537) |

### 1 January 2027 · Offline access and data entry

| App | What you can do | PR |
| --- | --- | --- |
| Calc | Check and repair cached app files before travelling. | [#536](https://github.com/lavann/openoffice-web/pull/536) |
| Calc | Choose which toolbar groups are visible. | [#535](https://github.com/lavann/openoffice-web/pull/535) |
| Calc | Fill weekday and month names forwards or backwards. | [#534](https://github.com/lavann/openoffice-web/pull/534) |
| Calc | Fill dates by day, weekday, month or year. | [#533](https://github.com/lavann/openoffice-web/pull/533) |
| Calc | Multiply each term in a growth series. | [#532](https://github.com/lavann/openoffice-web/pull/532) |
| Calc | Preview a linear series and see which cells the end limit will clear. | [#531](https://github.com/lavann/openoffice-web/pull/531) |
| Calc | Download a standalone editor if your browser blocks offline installation. | [#530](https://github.com/lavann/openoffice-web/pull/530) |
| Calc | Get a browser warning before leaving unsaved edits where supported. | [#529](https://github.com/lavann/openoffice-web/pull/529) |
| Calc | Opt in to offline access and reopen the editor without a connection. | [#528](https://github.com/lavann/openoffice-web/pull/528) |
| Calc | Save, discard or keep editing before replacing a workbook. | [#527](https://github.com/lavann/openoffice-web/pull/527) |

## Work towards parity

The table lists the order of work and what to verify. It includes capabilities
that are still planned. Apache OpenOffice 4.1.17 is the current reference for
comparison. See the [Apache OpenOffice product description](https://www.openoffice.org/product/index.html).

| Order | Workstream | What to verify |
| --- | --- | --- |
| 1 | Shared document foundation and Calc compatibility | Reuse local OpenDocument loading, saving, recovery, undo, printing and accessibility. Extend Calc coverage for custom formats, array and reference edge cases, advanced pivots and validations, and Excel interoperability. |
| 2 | Writer | Open, edit and save ODT with styles, lists, tables, images, sections, headers, footnotes and review changes. Compare page breaks, printed pages and reopened content against OpenOffice. |
| 3 | Draw and Impress | Share a drawing editor for ODG and ODP. Verify shapes, connectors, layers and page layouts in Draw. Verify slide masters, notes, presentations, transitions and animations in Impress. |
| 4 | Math | Edit and render formulas, save standalone ODF formula files, and reopen equations embedded in Writer and other documents. |
| 5 | Base | Add local database tables, queries, forms and reports. Verify saved database documents, validation, transactions and report generation. Qualify external database connections as a separate deployment capability. |
| 6 | Suite interoperability | Exercise linked and embedded objects across apps. Qualify legacy and Microsoft Office formats, document protection, printing and PDF export, plus the supported automation and extension interfaces. |

### Open Calc work · Automatic change recording

Matrix, cuts and structural changes remain open. [Record entries](calc/README.md#record-cell-entries)
tracks single cells, text pastes, normal copies and clearing. [Record next change](calc/README.md#record-the-next-change)
is also available for a pending replacement when recording is off.

To verify a fix, record a change from 1 to 8, then edit the same cell to 9.
Save and reopen the copy in both applications. Check that both changes
remain linked, rejecting the latest restores 8 and Undo returns to 9.
Verify dependent formulas after each step.

## How to check a workflow

Start with reusable fixtures and a pinned OpenOffice build. Perform the same
edit in each application, save and reopen in OpenOffice, and compare the
results. Compare layout visually when positioning matters. External data,
macros and extensions require explicit permission before use so ordinary
documents can still open offline.

See the [verification notes](docs/verification.md) for completed comparisons
and their limits.
