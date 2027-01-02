# Changelog

[Hart Office](https://office.harten.io/) · [Calc guide](calc/README.md) · [Writer guide](writer/README.md) · [Suite roadmap](OPENOFFICE-PARITY-ROADMAP.md)

Application changes are grouped by date on the main branch, newest first.
The [build log](docs/build-log.md) keeps the original prompts, timings and intermediate checks.

## 2027-01-02

### Added

- [Find form inputs](calc/README.md#inputs-on-protected-sheets) in read-only workbooks.
- [Editable ranges](calc/README.md#inputs-on-protected-sheets) can be searched and opened from the Inputs dialog.
- [Mark inputs](calc/README.md#inputs-on-protected-sheets) outlines editable cells on a protected worksheet.
- [Protected Excel copies](calc/README.md#excel-sheet-protection) preserve the separate editable input cells.
- [Excel input cells](calc/README.md#excel-sheet-protection) remain editable on protected sheets after opening and saving as ODS.
- [Formatted values](calc/README.md#formatted-values) appear in Cell details and the accessible grid description.
- [Cancel a transfer](calc/README.md#cancel-a-transfer) ends a pending cut or copy with Escape or a button.
- [Download ODS](calc/README.md#create-and-use-a-spreadsheet-template) makes a workbook without leaving template editing.
- [Edit template](calc/README.md#create-and-use-a-spreadsheet-template) opens a local OTS for a template save.
- [Named inputs](calc/README.md#what-if-tables) can supply the formula, variable and trial values for a what-if table.
- [What-if ranges](calc/README.md#what-if-tables) include sums, products, averages and limits in trial results.
- [What-if models](calc/README.md#what-if-tables) can include intermediate scalar calculations.
- [Keep text only](calc/README.md#workbook-links) removes a local link without losing its label.
- [Follow link](calc/README.md#workbook-links) opens a visible destination from the formula bar.
- [Workbook links](calc/README.md#workbook-links) jump to local cells and ranges from the grid.
- [Compare several formulas](calc/README.md#what-if-tables) against one series of trial values.
- [Two-input grids](calc/README.md#what-if-tables) compare a row and a column of values.
- [What-if tables](calc/README.md#what-if-tables) preview and insert an entire series in one action.
- [What-if formulas](calc/README.md#what-if-tables) recalculate one or two direct inputs using TABLE.
- [Empty Excel cells](calc/README.md#excel-cell-formatting) can keep input formatting without a value.
- [Excel cell borders](calc/README.md#excel-cell-formatting) preserve solid and double lines by edge.
- [Excel currency amounts](calc/README.md#excel-number-formats) retain their leading currency symbol.
- [Excel number formats](calc/README.md#excel-number-formats) retain fixed decimals, grouping and percentage precision.
- [Excel text layout](calc/README.md#excel-cell-formatting) keeps alignment, wrap, shrink-to-fit and supported rotations.
- [Underlining and strikeout](calc/README.md#excel-cell-formatting) travel with the Excel cell font.
- [Excel cell fonts](calc/README.md#excel-cell-formatting) retain family, size, bold, italic and text colour.
- [Excel cell formatting](calc/README.md#excel-cell-formatting) keeps solid cell backgrounds.
- [Excel export choices](calc/README.md#excel-export-choices) separate optional content from values-only downloads.
- [Excel sheet protection](calc/README.md#excel-sheet-protection) retains passwordless locks on whole worksheets.
- [Excel structure protection](calc/README.md#excel-structure-protection) keeps passwordless tab protection across file types.
- [Excel headers and footers](calc/README.md#excel-headers-and-footers) can include plain text and page fields.
- [Excel page limits](calc/README.md#excel-paper-settings) retain fit-to-width and fit-to-height independently.
- [Excel paper settings](calc/README.md#excel-paper-settings) preserve orientation, margins, page order and percentage scaling.
- [Excel page breaks](calc/README.md#excel-page-breaks) keep manual row and column boundaries.
- [Excel print headings](calc/README.md#excel-print-headings) repeat selected rows and columns.
- [Excel print areas](calc/README.md#excel-print-areas) carry multiple worksheet ranges in the saved order.
- [Custom Excel validation](calc/README.md#custom-excel-validation) keeps supported local formula rules.
- [Drop-down sources in Excel](calc/README.md#excel-drop-down-sources) stay linked to fixed ranges and workbook names.
- [Date and time limits](calc/README.md#date-and-time-validation-in-excel) can travel with Excel validation.
- [Excel validation](calc/README.md#excel-validation) exports fixed numbers, text length and simple lists on request.
- [Excel cell notes](calc/README.md#excel-notes) and their authors can be included on request.
- [Blank planning rows](calc/README.md#blank-rows-below-the-data) retain height and visibility past the last populated cell.
- [Excel row layout](calc/README.md#excel-row-layout) keeps heights and visibility on empty and populated rows.
- [Excel column layout](calc/README.md#excel-column-layout) retains saved widths and hidden columns.
- [Excel tab colours](calc/README.md#excel-tab-colours) carry over direct RGB settings, including hidden tabs.
- [Hidden Excel sheets](calc/README.md#hidden-excel-sheets) retain their visibility and references during workbook exchange.
- [Remove drawings](calc/README.md#remove-a-drawing) with a confirmation showing the selected object.
- [Find worksheet drawings](calc/README.md#find-drawings) by title or type in Navigator.
- [Mirror pictures](calc/README.md#mirror-a-picture) on either axis with a before-and-after preview.
- [Straight worksheet lines](calc/README.md#straight-lines) with a chosen direction, colour and weight.
- [Fit and align drawings](calc/README.md#fit-and-align-drawings) against the selected cells.
- [Move or resize a saved drawing](calc/README.md#saved-drawing-geometry) without replacing its style or title.
- [Drawing properties](calc/README.md#drawing-properties) for editing and reusing shapes.
- [Worksheet drawings](calc/README.md#worksheet-drawings) with rectangle and ellipse previews.
- [Crop an embedded picture](calc/README.md#crop-a-picture) and restore the full original after saving.
- [Picture mode and transparency](calc/README.md#picture-mode-and-transparency) stay adjustable after reopening.
- [Picture colours](calc/README.md#picture-colours) keep the original file and save six adjustable ODS settings.
- [Picture relief](calc/README.md#picture-relief) with a choice of light direction.
- [Picture contours](calc/README.md#picture-contours) with adjustable sensitivity and polarity.
- [Remove isolated picture noise](calc/README.md#remove-noise) while keeping strong boundaries.
- [Sharpen a picture](calc/README.md#sharpen-a-picture) by adjusting local contrast.
- [Smooth a picture](calc/README.md#smooth-a-picture) with adjustable strength.
- [Pop art](calc/README.md#pop-art) cycles the colours of an embedded picture.
- [Posterize an embedded image](calc/README.md#posterize) with a choice of palette size.
- [Picture mosaics](calc/README.md#picture-mosaic) with adjustable tiles.
- [Age a picture](calc/README.md#age-a-picture) with a warm sepia preview.
- [Solarization](calc/README.md#solarization) with a live threshold preview.
- [Edit an image](calc/README.md#edit-an-image) with a preview, colour inversion and undo.
- [Undo and redo from buttons](calc/README.md#undo-and-redo-from-buttons) after reviewing changes.
- [Reject all steps](calc/README.md#reject-all-steps) for matching cells, including earlier pending formulas.
- [Recording authors](calc/README.md#recording-authors) have distinct labels for ongoing recording and a later replacement.
- [Review markers](calc/README.md#review-tracked-cell-changes) distinguish later unrecorded edits by shape and spoken description.
- [Resolve a blocked save](calc/README.md#resolve-a-blocked-save) by opening unrecorded edits from the status message.
- [Find unrecorded edits](calc/README.md#find-unrecorded-edits) in the pending changes list.
- [Record next change](calc/README.md#record-the-next-change) can link supported formula replacements to pending cells.
- [Recording status](calc/README.md#recording-status) shows the author and lets you stop recording.
- [Record validated values](calc/README.md#record-validated-values) with a separate decision on warnings.
- [Record Paste Special](calc/README.md#record-paste-special) for values, links and arithmetic.
- [Record directional fills](calc/README.md#record-a-fill) with their translated cell references.
- [Track copied cells](calc/README.md#record-a-copy) and the formulas adjusted for each destination.
- [Record cleared cells](calc/README.md#record-cleared-cells) as a group, with the earlier values and formulas available on reopening.
- [Record pasted text](calc/README.md#record-a-text-paste) as one undoable group with individual review steps.
- [Record changes to individual formulas](calc/README.md#record-cell-entries) and retain the prior expression in ODS history.
- [Restore earlier formulas during ODS review](calc/README.md#review-tracked-cell-changes) and recalculate them from the current inputs.
- [Open targeted offline help](calc/README.md#search-offline-help) while recording or reviewing changes.
- [Show pending changes on the grid](calc/README.md#review-tracked-cell-changes) with corner markers and the review state in the active cell's accessible label.
- [Choose the exact author of pending changes](calc/README.md#review-tracked-cell-changes) and combine the choice with other review filters.
- [About Calc](calc/README.md#about-calc) shows the loaded engine's size and identifier with the software licence, including offline.
- [Inspect a changed cell](calc/README.md#compare-formulas) directly from the comparison table by mouse or keyboard.
- [Compare formula text as well as values](calc/README.md#compare-formulas) between a selection and another local file or saved version.
- [Accept or reject matching changes together](calc/README.md#review-matches) with a confirmation and a single undo step.
- [Add, edit, clear and search review comments](calc/README.md#review-comments) on pending cell changes.
- [Record cell entries](calc/README.md#record-cell-entries) for review in new or existing workbooks. Undo and redo each value with its change record and reopen the history from ODS.
- [Paste queries into read-only search boxes](calc/README.md#open-read-only) while keeping worksheet paste disabled.
- [Inspect pending changes in read-only workbooks](calc/README.md#open-read-only) without changing their review status.
- [Show the cell under review](calc/README.md#review-tracked-cell-changes) without changing the decision.
- [Filter reviewed cells by date](calc/README.md#review-tracked-cell-changes), with optional start and end dates.
- [Limit review to the selected cells](calc/README.md#review-tracked-cell-changes) and combine the range with search terms.
- [Find pending changes](calc/README.md#review-tracked-cell-changes) by cell, sheet, author and date in the review dialog.
- [Record the next change](calc/README.md#record-the-next-change) to a pending cell value and keep the previous step in the saved ODS history.
- [Review linked ODS cell edits](calc/README.md#review-tracked-cell-changes) from the latest step back, or accept the chain as one decision.

### Fixed

- **Download PDF** uses saved paper settings for one worksheet when supported. For multiple sheets use **PDF options** to choose a common layout.
- Excel copies keep bold and coloured text at Calc’s default 10 pt when no font size is set.
- [Inputs](calc/README.md#inputs-on-protected-sheets) now jumps to the exact cell when you enter its address inside a longer range.
- [Cell protection](calc/README.md#inputs-on-protected-sheets) is reported separately from read-only workbook access.
- [OpenOffice calculation mode](calc/README.md#workbook-calculation) matches the first-sheet range exception for one-input what-if tables.
- [Formatted amounts](calc/README.md#formatted-values) no longer have a second numeric preview in the grid description.
- [Rapid formatting](calc/README.md#rapid-formatting) keeps each shortcut when changes arrive together.
- [Excel results](calc/README.md#excel-results) can be refreshed before download so a values-only copy cannot freeze a pending result.
- [Protect pending cell changes when saving ODS](calc/README.md#review-tracked-cell-changes). If a later edit would replace the value under review, Calc keeps the workbook open and explains how to save safely.

## 2027-01-01

### Added

- [Search help from the read-only toolbar](calc/README.md#open-read-only) and use extended help for navigation and file actions.
- [Choose worksheet scrollbars](calc/README.md#worksheet-scrollbars) for the current view.
- [Hide or show the row of sheet tabs](calc/README.md#show-or-hide-sheet-tabs) with keyboard navigation and ODS persistence.
- [Choose a grid line colour](calc/README.md#choose-the-grid-line-colour) and keep it when saving ODS.
- [Exclude one stored version](calc/README.md#exclude-one-version) in a separate ODS download without renumbering the remaining snapshots.
- [Create a versioned ODS copy](calc/README.md#create-a-versioned-copy) with a new snapshot, comment and optional author.
- [Download an ODS without earlier versions](calc/README.md#download-without-stored-versions) while preserving current edits and the original file.
- [Return to Hart Office](calc/README.md#return-to-hart-office) from the left edge of Calc. The toolbar arrows are grouped on the right.
- [See the stored version count](calc/README.md#open-a-stored-version) and a reminder to check earlier content before sharing a saved copy.
- [Compare selected values with another local file](calc/README.md#compare-with-another-file) while keeping your current edits.
- [Compare selected values with a stored ODS version](calc/README.md#open-a-stored-version) without changing either sheet.
- [Download a stored ODS version](calc/README.md#open-a-stored-version) while retaining your active edits.
- [Inspect stored ODS versions](calc/README.md#open-a-stored-version) and open earlier snapshots read-only.
- [Download a recovery snapshot](calc/README.md#recover-an-interrupted-workbook) while keeping the current workbook open.
- [Mark restored workbooks as unsaved](calc/README.md#recover-an-interrupted-workbook) and warn before replacing them.
- [Queue a second save to the same file](calc/README.md#save-to-a-different-file) so a slow write cannot replace more recent changes.
- [Reopen a recent workbook read-only](calc/README.md#reopen-a-recent-workbook) or change the mode for this open.
- [Download the original file](calc/README.md#download-the-original) from read-only mode without converting or re-saving it.
- [Print and export from read-only workbooks](calc/README.md#print-from-a-read-only-workbook) without changing the saved page settings.
- [Search read-only workbooks](calc/README.md#search-without-editing) across visible sheets, by input or calculated value.
- [Edit a separate copy](calc/README.md#edit-a-copy) of a read-only spreadsheet with its original sheet protection.
- [Open workbooks read-only](calc/README.md#open-read-only) to browse and copy values without editing the spreadsheet.
- Check cached Calc files offline and detect incomplete copies before launching the editor from setup.
- [Choose toolbar groups](calc/README.md#choose-toolbar-groups) from View and restore hidden groups without changing the spreadsheet.
- [AutoFill weekday and month names](calc/README.md#fill-weekday-and-month-names) from a single English starting label.
- [Fill calendar dates](calc/README.md#calendar-series) by day, weekday, month or year, including month ends and leap days.
- [Fill growth series](calc/README.md#fill-a-number-series) by multiplying, with support for fractional and negative factors.
- [Fill number series](calc/README.md#fill-a-number-series) in either direction with a preview of values and cells to clear.
- Download the [standalone editor](https://office.harten.io/apps/calc/offline/) when browser settings prevent offline installation.
- [Warn before leaving an edited workbook](calc/README.md#leaving-a-tab-with-unsaved-edits) where supported by the browser.
- [Enable offline Calc](calc/README.md#use-calc-offline) on this device and open the editor without a connection. Installation is optional.
- [Keep edits when switching workbooks](calc/README.md#keep-edits-when-switching-workbooks) with a choice to save, discard or cancel before New, Open, drop, text import or demo generation.

- Preserve keyboard focus when a recalculation finishes while you are typing a new cell address.
- [Save as](calc/README.md#save-to-a-different-file) asks for a new destination instead of treating Ctrl+Shift+S as an ordinary Save.
- [Inspect worksheet controls](calc/README.md#inspect-worksheet-controls) with Shift+F1, hover and keyboard focus.
- [Reopen a recent workbook](calc/README.md#reopen-a-recent-workbook) from an optional five-file list that clears when the tab closes.
- [Preview and save a local HTML page](calc/README.md#preview-a-workbook-as-a-web-page) from the selected worksheet sections.
- Fix a shortcut that could fill a selection to the right on Ctrl+Shift+R. [Redraw worksheet](calc/README.md#redraw-the-worksheet) now refreshes the grid without editing cells.
- [Mark cells as editable inputs](calc/README.md#leave-input-cells-editable) before protecting a sheet.
- [Protect a single worksheet](calc/README.md#protect-one-worksheet) while keeping its existing input cells available.
- [Protect workbook structure](calc/README.md#protect-workbook-structure) without a password and retain the setting when saving an ODS workbook.
- Export wide tables to PDF with separate width and height limits, repeating headings and both page orders.
- Store separate worksheet width and height limits in pages and apply the height limit in PDF export.
- Save a worksheet page-count limit and fit direct PDF output to that limit per print section.
- Preserve typed capitalisation when AutoInput suggests the remaining letters of an uppercase word.
- [Load time limits](calc/README.md#filter-with-a-criteria-range) in filter criteria down to the second, including 24:00 as an end-of-day boundary.
- [Filter by ISO calendar dates](calc/README.md#filter-with-a-criteria-range) in worksheet criteria, including leap days and workbooks with a 1904 date origin.
- [Confirm replacement of occupied cells](calc/README.md#filter-with-a-criteria-range) before copying filtered results or expanding a saved output on manual refresh.
- [Load pivot source filters from cells](calc/README.md#filter-the-pivot-source) using a named or explicit criteria range.
- [Match case in pivot text conditions](calc/README.md#filter-the-pivot-source) and group repeated labels using their first spelling.
- [Filter pivot sources](calc/README.md#filter-the-pivot-source) by text inequalities and retain the conditions through refresh and reopen.
- [Compare text in filters](calc/README.md#filter-with-a-criteria-range) with unequal, before, after and inclusive comparisons. Save the conditions with the sheet.
- [Preview and apply table formats](calc/README.md#format-a-table) with optional column headings, row bands and borders.
- Choose [named filter criteria and a destination cell](calc/README.md#filter-with-a-criteria-range) before copying matching rows.
- [Load filter conditions from a worksheet range](calc/README.md#filter-with-a-criteria-range) and preview alternative groups.
- [Search offline help](calc/README.md#search-offline-help) for worksheet tasks and shortcuts with F1.
- [Repeat a format](calc/README.md#repeat-a-format) on the next selection with Ctrl+Shift+Y.
- [Extend a worksheet selection](calc/README.md#extend-a-selection-with-f8) with F8 or the status bar.
- [Review stored and recalculated results](calc/README.md#check-formula-results-when-opening-and-saving) side by side when a workbook opens with differences.
- Group local file actions and add [Close](calc/README.md#close-the-current-workbook) with explicit save, discard and cancellation choices.
- [Reload a local workbook](calc/README.md#reload-a-local-workbook) with a confirmation and a safe default of Cancel.
- Inspect and edit [document properties](calc/README.md#edit-document-properties), including the title, subject, comments and keywords in ODS files and templates.
- Count supplementary Unicode characters as two UTF-16 units in LEN, matching OpenOffice and text-length validation.
- Repeat a rectangular format pattern across a matching selection while preserving values and formulas.
- Keep the format painter active for several selections and undo each application separately.
- Open a specific worksheet chart by title in Navigator, including charts on other sheets.
- Find anchored images by title and description in Navigator and move to their cells across worksheets.

### Fixed

- Keep extended help on the focused control when the help dialog closes under a stationary pointer.
- Use UTF-16 offsets for REPLACE so positions returned by FIND work after supplementary characters.
- Slice text in LEFT, RIGHT and MID using the same positions as LEN and FIND.
- Count FIND and SEARCH positions in UTF-16 units. Empty search text returns a value error.
- Refresh differing supported [ODS formula results](calc/README.md#check-formula-results-when-opening-and-saving) on save even when the cells were not edited.

## 2026-12-31

### Added

- Shift local validation lists from each saved base cell for grouped entry and sheet fills. Preserve fixed rows and columns.
- Check grouped whole and decimal entries against relative limits and formulas with nested arguments.
- Combine AutoFilter choices across columns and remove a single condition while retaining the others.
- Justify wrapped text on the grid and save the paragraph alignment in ODS.
- Align cells from the toolbar and adjust their individual indents in ten-point steps.
- Apply double underlines in Format cells and preserve the distinction from single underlines in ODS.
- Paint a cell format onto a rectangle by mouse or keyboard while keeping cell contents.
- Apply saved date and time validation rules to grouped entries, including leap days, clock limits and advisory messages.
- Hide or restore active filter buttons without clearing the criteria or changing filtered totals.
- Filter a headed table by a distinct value or blank status and reopen the picker with Alt+Down.
- Define a named local database range, keep its heading setting and select it from Navigator.
- Find and select saved ODS database ranges in Navigator with F5.
- Include worksheet headers and footers in a single-sheet PDF, with sheet names, page numbers and total page counts.
- Edit six worksheet header and footer areas and save dynamic sheet names, page numbers and page counts in ODS.
- Show manual page breaks in the worksheet and announce their row and column boundaries in the active cell description.
- Check text length across selected sheets when typing and when filling values into cells with Stop rules.
- Evaluate grouped custom validation formulas against the proposed values on all selected sheets before writing.
- Resolve Warning and Information messages for grouped numeric and list entries before committing any change.
- Save [page setup](calc/README.md#download-a-pdf-offline) on a single worksheet, including paper, margins, orientation, scale and page order.
- [Use saved ODS paper settings](calc/README.md#download-a-pdf-offline) for PDF export and respect the worksheet’s manual page order.
- Choose [PDF margins and content scale](calc/README.md#download-a-pdf-offline) without changing worksheet zoom.
- [Keep Unicode labels in PDF downloads](calc/README.md#download-a-pdf-offline) using local fonts and searchable character mappings.
- Choose [PDF paper, orientation, labels and page ranges](calc/README.md#download-a-pdf-offline) for an offline download.
- [Download a searchable PDF offline](calc/README.md#download-a-pdf-offline) from the print preview, with repeated headings and manual section breaks.
- [Navigate print preview](calc/README.md#navigate-print-preview) by worksheet and range, or step through manual sections.
- [Insert and remove page breaks](calc/README.md#preview-saved-page-breaks) before rows and columns from Print. Save the boundaries in ODS.
- [Preview manual ODS page breaks](calc/README.md#preview-saved-page-breaks) with repeated headings in the printed sections.
- [Set and remove repeated headings](calc/README.md#preview-repeated-headings) using row numbers, column letters or the current selection.
- [Preview saved print titles](calc/README.md#preview-repeated-headings) without including cells between a heading and its print range.
- [Group columns from horizontal totals](calc/README.md#expand-and-collapse-column-groups) with one undo step for nested groups.
- [Ungroup columns or clear their outlines](calc/README.md#expand-and-collapse-column-groups), with separate actions for retaining hidden detail or showing it.
- [Group selected columns](calc/README.md#expand-and-collapse-column-groups) with nested ODS ranges and undo.
- Choose [column detail levels](calc/README.md#expand-and-collapse-column-groups) or expand a single group and its children together.
- [Expand or collapse saved column groups](calc/README.md#expand-and-collapse-column-groups) without changing row outlines.
- Check [Fill sheets](calc/README.md#fill-sheets-from-a-source-range) against named and range-based lists after applying all proposed changes in a preview.
- Check [formula fills](calc/README.md#fill-sheets-from-a-source-range) against each destination’s limits using the proposed results.
- [Fill worksheets](calc/README.md#fill-sheets-from-a-source-range) with checked values, including results copied from formulas.
- Check grouped typing against [live lists and named ranges](calc/README.md#type-across-sheets), including lists that recalculate during an edit.
- Check every worksheet’s [list of allowed entries](calc/README.md#type-across-sheets) before committing a grouped edit.
- Check whole and decimal Stop rules on [grouped worksheet entries](calc/README.md#type-across-sheets), including after reopening.
- [Select pivot reports and their source cells](calc/README.md#find-a-worksheet-or-range) from Navigator.
- [Work in full screen](calc/README.md#work-in-full-screen) with a keyboard-accessible exit beside the tabs.
- [Find comments](calc/README.md#find-a-worksheet-or-range) in Navigator and select the current cell after edits and moves.
- [Open Navigator](calc/README.md#find-a-worksheet-or-range) with F5 to search visible sheets, named ranges and print ranges.
- Edit and reorder [saved print ranges](calc/README.md#print-separate-ranges-on-a-worksheet) from preview.
- [Print separate ranges](calc/README.md#print-separate-ranges-on-a-worksheet)
  on one sheet, preserve their order in ODS and preview each separately.
- [Complete a column label](calc/README.md#complete-a-column-label) while typing in the grid.
  AutoInput can be switched off in View.
- [Fill sheets from a source range](calc/README.md#fill-sheets-from-a-source-range)
  with formulas or values and optional blank skipping.
- [Type across selected sheets](calc/README.md#type-across-sheets) with
  local formula references, a visible group warning and one undo step.
- [Select worksheets together](calc/README.md#select-worksheets-together)
  with the keyboard, tab strip or Sheets dialog and preview them together.
- [Group rows from summary formulas](calc/README.md#group-rows-from-summary-formulas)
  and collapse nested totals with the row outline controls.
- [Choose a row outline level](calc/README.md#choose-a-row-outline-level)
  to switch between summaries and full detail across a worksheet.
- [Clear row outlines](calc/README.md#clear-row-outlines) on one worksheet,
  including collapsed groups. One undo restores all groups.
- [Convert character width](calc/README.md#convert-character-width) for Latin
  text, spaces, symbols and Japanese katakana with preview and undo.
- [Convert hiragana and katakana](calc/README.md#convert-hiragana-and-katakana)
  in selected text cells with preview and undo.
- [Repeat the last search](calc/README.md#repeat-the-last-search) with
  Ctrl+Shift+F, using current worksheet data and the previous search options.
- [Refresh formula arrows](calc/README.md#refresh-formula-arrows) or hold
  the diagram at a worksheet address while editing.
- [Expand or remove trace arrows](calc/README.md#expand-or-remove-trace-arrows)
  one level at a time for both precedents and dependents.
- [Trace formula errors](calc/README.md#trace-a-formula-error) through failing
  range members and inspect the referenced inputs.
- [Recalculate formulas manually](calc/README.md#recalculate-formulas-manually)
  with F9. See when results need updating and keep the workbook mode in ODS.
- [Paste a list of names](calc/README.md#paste-a-list-of-names)
  with absolute addresses as text. Check the destination before committing.
- [Insert a name in a formula](calc/README.md#insert-a-name-in-a-formula)
  at the cursor with a searchable list and address preview.
- [Create names from headings](calc/README.md#create-names-from-headings)
  on any edge of a selection. Preview the ranges and undo the batch in one step.
- [Copy cells with validation](calc/README.md#copy-cells-with-validation)
  after checking the incoming data against the previous destination rules.
- [Cut cells with validation](calc/README.md#cut-cells-with-validation)
  and move their rules and help text after checking the destination.
- [Copy comments with cells](calc/README.md#copy-comments-with-cells)
  including blank cells and repeated copies, with independent editing and undo.
- [Cut cells with comments](calc/README.md#cut-cells-with-comments)
  moving the original comments, including those on blank cells.
- [Move named ranges with Cut](calc/README.md#move-named-ranges-with-cut)
  and keep linked formulas up to date after pasting on another sheet.
- [Delete complete array formulas](calc/README.md#delete-complete-array-formulas)
  with the selected rows, columns or cells. Undo restores linked results.
- [Copy array formulas](calc/README.md#copy-array-formulas)
  as live blocks with adjusted relative references and independent results.
- [Cut and move array formulas](calc/README.md#cut-and-move-array-formulas)
  on the same sheet or between sheets with linked results and undo.
- [Shift intact array formulas](calc/README.md#shift-an-entire-array-formula)
  with their dependants while protecting the array boundary.
- [Match text in formulas](calc/README.md#match-text-in-formulas) with case,
  whole-cell and pattern options for the workbook.
- [Calculate circular references](calc/README.md#calculate-circular-references)
  with a workbook step limit and minimum change. Undo the setting or save it in ODS.
- [Calculate probabilities for a range](calc/README.md#calculate-probabilities-for-a-range)
  with ten distribution and inverse functions in live array formulas.
- [Join text across matching rows](calc/README.md#join-text-across-matching-rows)
  with CONCATENATE in an array, including separators and nested text operations.
- [Forecast several points from one series](calc/README.md#forecast-several-points-from-one-series)
  with a range of target values in a FORECAST array.
- [Rank a range with ties](calc/README.md#rank-a-range-with-ties)
  in ascending, descending or mixed order using an array formula.
- [Convert a column between number bases](calc/README.md#convert-a-column-between-number-bases)
  using binary, decimal, octal and hexadecimal array functions.
- [Calculate a depreciation schedule](calc/README.md#calculate-a-depreciation-schedule)
  using SLN, SYD, DB, DDB or VDB with array inputs.
- [Return row and column numbers as arrays](calc/README.md#return-row-and-column-numbers-as-arrays)
  with separate vertical and horizontal results that combine into a rectangle.
- [Compare several percentiles](calc/README.md#compare-several-percentiles)
  with one formula using a fixed data range and several selectors.
- [Choose values across a range](calc/README.md#choose-values-across-a-range)
  with CHOOSE in an array formula. Individual rows can select text, numbers or another range.
- [Check each number in an array](calc/README.md#check-each-number-in-an-array)
  with NOT, ISEVEN and ISODD in live array formulas.
- [Shift cells with validity rules](calc/README.md#move-validation-with-shifted-cells)
  instead of stopping at the first input rule. Preserve the rule through undo and ODS reopen.
- [Move existing and newly written comments](calc/README.md#move-comments-with-shifted-cells)
  with their cells when shifting in any direction, including comments on blank cells.
- [Reproduce the offline checks](docs/calc-offline-checks.md) with a
  fixed-width example, native comparisons and release-by-release results.
- [Insert special characters](calc/README.md#insert-special-characters)
  by name or Unicode code point, including spacing and direction marks.
  Narrow screens keep a separate line for formula entry.
- [Pick text from the current column](calc/README.md#choose-text-already-in-a-column)
  with Alt+Down in a blank cell, with search and one-step undo.
- [Choose which fields to keep](calc/README.md#choose-field-types) when
  splitting text. Preserve identifiers as text and keep amounts numeric.
- [Split fixed-width text](calc/README.md#fixed-width) at character
  positions with a preview and one Undo.
- [Colour sheet tabs](calc/README.md#colour-a-sheet-tab) and keep their
  colours in ODS files, including on hidden worksheets.
- [Hide and show worksheets](calc/README.md#hide-and-show-sheets) while
  keeping their formulas, values and individual print styles intact.
- [Capitalize words or sentences](calc/README.md#change-text-case) with
  a preview before applying the change to a range.
- [Change text case](calc/README.md#change-text-case) in a selection with
  a preview, validation and a single Undo.
- [Show or hide the formula and status bars](calc/README.md#choose-which-bars-to-show)
  without losing access to worksheet display settings.
- [Move directly to the name box or formula bar](calc/README.md#focus-the-address-or-formula-bar)
  with Ctrl+Shift+F5 or Ctrl+Shift+F2.
- [Tab through unlocked inputs](calc/README.md#inputs-on-protected-sheets)
  on protected sheets, or use Shift+Tab to go backwards.
- [Download an OTS template](calc/README.md#create-and-use-a-spreadsheet-template)
  without changing the working document or where it saves.
- [Insert a named sheet or several blank sheets](calc/README.md#insert-sheets).
  Undo and redo now include the existing **+** action.
- [Split text into columns](calc/README.md#split-text-into-columns) with
  a preview, checks for occupied cells and one-step undo.
- [Hide row and column headings](calc/README.md#hide-row-and-column-headings)
  in View without changing the worksheet or its print settings.
- [Highlight values](calc/README.md#highlight-values) with Ctrl+F8 or
  View to distinguish entered numbers, text and formulas on screen.
- [Fill up or left](calc/README.md#fill-up-or-left) from the edge of a
  selection. Use the arrow beside Fill down for all four directions.
- [Calc offline feature inventory](docs/calc-inventory.md) maps the reference
  menus, toolbars and keyboard commands to browser actions and records gaps.
  Run `node calc/validate/ui-inventory.mjs FillUp` to look up a command.
- [Explain a pivot result in Cell details](calc/README.md#understand-a-pivot-result)
  and open its source rows without leaving the keyboard.

- [Inspect a pivot result directly](calc/README.md#inspect-a-pivot-total)
  by double-clicking its value or pressing Alt+Down.

- [Open the current pivot’s actions](calc/README.md#manage-pivot-reports)
  with Ctrl+Alt+P, including when a sheet has several reports.

- [Choose a Top or Bottom limit](calc/README.md#refresh-ranked-pivot-categories)
  per pivot category, with a saved count and ranking measure.

- [Refresh ranked pivot groups](calc/README.md#refresh-ranked-pivot-categories)
  with saved top and bottom limits.

- [Change the last source row](calc/README.md#include-new-source-rows)
  and refresh an existing pivot without rebuilding its layout.

- [Remove a pivot and keep its cells](calc/README.md#keep-a-pivot-as-ordinary-cells)
  while other reports continue to refresh.

- [Inspect and rename pivot reports](calc/README.md#manage-pivot-reports)
  without changing their source data or output cells.

- [Compare pivot items](calc/README.md#compare-pivot-items) by amount,
  percentage or percentage change, with a saved base item.

- [Calculate pivot running totals](calc/README.md#show-a-pivot-running-total)
  across a selected category and keep that choice on reopening.

- [Show pivot results as percentages or indexes](calc/README.md#show-pivot-percentages-and-indexes)
  while keeping the original measure calculation.

- [Set the order of pivot items](calc/README.md#refresh-hidden-and-collapsed-categories)
  on either axis with the keyboard or pointer.

- [Show, hide and collapse pivot items](calc/README.md#refresh-hidden-and-collapsed-categories)
  with search, undo and saved settings.

- [Refresh hidden and collapsed pivot items](calc/README.md#refresh-hidden-and-collapsed-categories)
  without losing the source records behind a collapsed total.

- [Use a pivot field more than once](calc/README.md#show-multiple-measures)
  to compare different calculations on the same data.

- [Use more pivot calculations](calc/README.md#choose-a-pivot-calculation)
  including product, counting text, variance and standard deviation.

- [Edit pivot source filters](calc/README.md#filter-the-pivot-source)
  with grouped criteria, a live row count and undo.

- [Apply saved source filters](calc/README.md#keep-the-filter-heading)
  to pivot totals, page previews and the source record list.

- [Build, reorder and transpose pivot hierarchies](calc/README.md#build-a-pivot-hierarchy)
  from the Layout editor and save the categories in ODS.

- [Choose subtotal functions at each level](calc/README.md#refresh-deeper-pivots)
  independently on rows and columns.

- [Edit measures inside deeper pivot groups](calc/README.md#refresh-deeper-pivots)
  and sort individual categories by a measure within their parent.

- [Keep Data between category levels](calc/README.md#refresh-deeper-pivots)
  when refreshing nested reports on either axis.

- [Recalculate intermediate subtotals](calc/README.md#refresh-deeper-pivots)
  and trace records through the complete category hierarchy.

- [Refresh deeper pivot hierarchies](calc/README.md#refresh-deeper-pivots)
  with several row and column levels and multiple page selections.

### Fixed

- [Copy formulas between worksheets](calc/README.md#copy-formulas-between-worksheets) with relative tab references, including copies into filtered rows.
- [Fill sheets](calc/README.md#fill-sheets-from-a-source-range) now moves relative worksheet references with the destination. Absolute worksheet names stay fixed.
- Match manual row visibility when inserting at the edges of hidden rows.
  Insertion below a hidden block no longer hides the new blank rows on reopen.
- Keep hidden rows and collapsed groups out of print preview and PDF output
  when another sheet is active.
- [Move chart data with Cut](calc/README.md#move-chart-data-with-cut)
  without detaching the series from its source cells.
- [Move dropdown sources into filtered rows](calc/README.md#move-dropdown-sources-into-filtered-rows)
  without admitting hidden items or detaching the existing lists.
- [Keep dropdowns linked after Cut](calc/README.md#keep-dropdowns-linked-after-cut)
  through repeated moves, row changes and ODS reopening.
- [Keep blank edges of copied ranges](calc/README.md#copy-a-range-with-blank-edges)
  so selected comments and validation rules travel with the whole rectangle.
- Keep focus in the address box when a named range dialog finishes closing.
- [Respect the ADDRESS reference style](calc/README.md#build-a-cell-address)
  including R1C1 offsets, mixed anchors and quoted worksheet names.
- [Keep the last row and column in reach](calc/README.md#edit-the-last-row)
  when large worksheets use a scaled scrollbar. F2 opens a visible editor at the edge.
- [Use the affected rows or columns](calc/README.md#shift-a-small-block-on-a-large-sheet)
  to check shift size, so distant data outside the selected strip no longer blocks valid edits.
- [Update allowed lists after a cell shift](calc/README.md#move-validation-with-shifted-cells)
  so inserted choices are included and surviving entries stay available.
- [Stop insertions that would lose comments](calc/README.md#comments-at-the-sheet-boundary)
  at the end of a worksheet, including notes on otherwise blank cells.
- [Use row 1 validation for new leading rows](calc/README.md#validation-on-inserted-lines)
  and leave a new first column unconstrained.
- [Preserve validity rules in inserted rows and columns](calc/README.md#validation-on-inserted-lines)
  on save and reopen, including cells that still have no value.
- [Keep comments on their original cells](calc/README.md#comments-after-inserting-rows-or-columns)
  when a blank row or column is inserted. The sheet and saved file now agree.
- [Shift+Backspace and Ctrl+Backspace](calc/README.md#return-to-the-selection)
  now collapse or reveal the selection without clearing the selected cells.
- Saving a workbook made from a template now writes the spreadsheet
  type in both ODF package declarations. Previously only its filename changed.
- [Check row and column changes before editing](calc/README.md#before-inserting-or-deleting-rows-and-columns)
  so an unreadable formula cannot force you to undo a change at save time.
- [Validation review](calc/README.md#review-invalid-data) keeps empty messages
  distinct from typed alerts after an ODS save and reopen.

## 2026-12-30

### Fixed

- [Check validation before Fill Down and Fill Right](calc/README.md#fill-validated-cells)
  so a failed Stop rule leaves the whole destination unchanged.

- Preserve the sign of negative ODS time values across save and reopen.

- Reduce duplicate image descriptions when navigating with a screen reader.
  [Extra announcements](calc/README.md#screen-reader-announcements)
  are still available for readers that need them.

- [Reduce repeated screen-reader feedback](calc/README.md#screen-reader-announcements)
  and avoid doubling punctuation in comments or validation guidance.

- Finish validation updates before announcing success. Preserve the next
  address when the user moves directly to another rule.

- Fit the eight standard toolbar groups on desktop with the new Shift cells command.

- Goal Seek, Solver and validation previews now use the selected calculation
  setting and account for the sheet positions of newly captured scenarios.

- Keep all eight main tool groups in view at 1,910 pixels after adding
  column controls, while retaining the scroll arrows on narrower screens.

- Restore the paste selection and keyboard focus before announcing success,
  so typing the next cell address immediately after Paste Special is safe.

- Refresh the accessible grid coordinates when moving between cells so
  returning from the sheet tabs retains the active column and row.

- Restore keyboard focus after in-cell editing and announce the current
  address, value, formula, selection and locked state to screen readers.
- Keep a pending F2 edit from appending a replacement to the old value
  when the calculation worker is still loading the cell.

- Workbook shortcuts now work from sheet tabs and toolbar buttons.
  Previously pressing Ctrl+O from a sheet button could miss the workbook picker.

### Added

- [Announce pivot groups and totals](calc/README.md#read-group-subtotals)
  through the active cell without repeating them in the live region by default.

- [Search pivot source rows](calc/README.md#inspect-a-pivot-total)
  across pages and export the matching records.

- [Jump to an original worksheet row](calc/README.md#inspect-a-pivot-total)
  from the matching records behind a saved pivot result.

- [Inspect the records behind a saved pivot result](calc/README.md#inspect-a-pivot-total)
  and save the matching rows as a separate ODS.

- [Open pivot filters from the worksheet](calc/README.md#choose-pivot-page-fields)
  by double-clicking a heading or pressing Alt+Down.

- [Show or hide the OpenOffice Filter heading](calc/README.md#keep-the-filter-heading)
  in the pivot page editor and save the choice in ODS.

- [Keep visible pivot Filter headings](calc/README.md#keep-the-filter-heading)
  while refreshing nested measures or editing multiple page fields.

- [Read pivot subtotal groups](calc/README.md#read-group-subtotals)
  through bold rows and columns and the active cell description.

- [Create a native list from a custom OR rule](calc/README.md#share-a-list-rule-with-openoffice)
  by reviewing each proposed text choice before applying.

- [Save an ODS validation report](calc/README.md#review-invalid-data)
  with visible invalid cells, values, rules and check counts.

- [Fit a pivot report](calc/README.md#fit-a-pivot-report) without
  shrinking wider columns or measuring unrelated rows.

- [Read grand totals for every pivot measure](calc/README.md#read-pivot-grand-totals)
  in the grid and the active cell description.

- [Convert simple LEN checks to native text length rules](calc/README.md#share-a-text-length-rule-with-openoffice)
  after reviewing the proposed limits.

- Search [live validation lists](calc/README.md#choose-an-allowed-value)
  beyond the first 500 suggestions and browse matching items by page.
  Closing the validation details no longer interrupts the next address entry.

- [Preview how many rows match pivot page filters](calc/README.md#choose-pivot-page-fields)
  and clear all selections together without removing the fields.

- [Edit subtotals with one pivot measure](calc/README.md#show-multiple-measures)
  and switch between single and multiple values without rebuilding the report.

- [Select numeric pivot page items](calc/README.md#choose-pivot-page-fields)
  and keep the selected values numeric in the report.

- Check **Replace** and **Replace all** against validation rules before
  committing any matched text. A warning asks once for the whole change.

- [Expose invalid data in the focused cell and Cell details](calc/README.md#review-invalid-data)
  without requiring a visual marker.

- [Copy a validation rule from another cell](calc/README.md#copy-a-validation-rule)
  without replacing the contents of the destination.

- [Turn a simple validation formula into a numeric rule](calc/README.md#share-a-numeric-comparison-with-openoffice)
  for sharing with OpenOffice. Preview the comparison before applying it.

- [Review invalid data](calc/README.md#review-invalid-data) in a selectable list
  with a keyboard command, the rule message and a jump to the affected cell.

- [Extend series through validated cells](calc/README.md#fill-validated-cells)
  with the fill handle. The preview checks all proposed values together.

- [Edit measures while keeping multiple page filters](calc/README.md#choose-pivot-page-fields),
  including when switching Data between rows and columns.

- [Choose, reorder and remove multiple pivot page fields](calc/README.md#choose-pivot-page-fields)
  on two-axis reports.

- [Refresh saved pivots with several text page fields](calc/README.md#refresh-nested-reports-with-multiple-measures)
  in single and multi-measure reports.

- [Choose multiple subtotal functions](calc/README.md#show-multiple-measures)
  on either pivot axis, reorder them and save them in ODS.

- [Refresh custom subtotals in multi-measure pivots](calc/README.md#refresh-nested-reports-with-multiple-measures).
  Each outer field can supply several calculations in the saved order.

- [Start from a custom format example](calc/README.md#start-from-a-format-example)
  with an accessible live preview while editing the code.

- [Display fractional seconds](calc/README.md#show-elapsed-time)
  in custom clock and elapsed-time codes.

- [Show thousands, millions or billions](calc/README.md#display-large-numbers-in-thousands-or-millions)
  using trailing commas in custom number formats.

- [Fit the height of selected rows](calc/README.md#fit-row-heights)
  to wrapped lines and formatted values in one undoable action.

- [Fit multiple columns to their contents](calc/README.md#fit-column-widths)
  or choose an exact width for the selection.

- [Show elapsed hours, minutes and seconds](calc/README.md#show-elapsed-time)
  without wrapping at midnight.

- [Enter custom fraction formats](calc/README.md#display-fractions)
  for mixed numbers, improper fractions and fixed denominators.

- [Edit and resize a live array formula](calc/README.md#select-an-array-formula)
  as a single undoable change.

- [Select the complete array](calc/README.md#select-an-array-formula)
  from any result cell with **Ctrl+/**, the formula bar or Cell details.

- [Calculate conditional totals for several criteria at once](calc/README.md#summarise-a-range-for-several-criteria)
  with COUNTIF, SUMIF, AVERAGEIF and their plural forms.

- [Evaluate probability distributions across ranges](calc/README.md#evaluate-probability-distributions-as-arrays)
  and use their output in another array formula.

- [Use rounding, factorials and number bases in arrays](calc/README.md#round-and-convert-numeric-arrays).

- [Use calendar functions in explicit arrays](calc/README.md#calculate-dates-across-a-range)
  for month ends, leap years, week numbers and date differences.

- [Convert whole ranges of text and numbers](calc/README.md#convert-arrays-of-text-and-numbers)
  with eight more functions in explicit array formulas.

- [Compare loan and annuity calculations as arrays](calc/README.md#compare-payment-schedules)
  using rates or periods from a worksheet range.

- [Label an individual bar or column](calc/README.md#highlight-a-data-point)
  with its category, value or both without changing the rest of the series.

- [Outline a single bar or column](calc/README.md#highlight-a-data-point)
  and keep its colour and width when the chart reopens.

- [Move a chart inside a repeated cell template](calc/README.md#move-pictures-with-their-cells).
  The single frame follows the anchor and keeps the source ranges linked.

- [Place measures before, between or inside pivot categories](calc/README.md#show-multiple-measures).
  The layout is retained when reopening a native report.

- [Change multi-measure grand totals](calc/README.md#show-multiple-measures)
  without removing page selections or category subtotals.

- [Sort nested pivot groups by measure](calc/README.md#show-multiple-measures).
  Rows and columns can each rank their groups and members independently.

- [Cut into filtered rows](calc/README.md#paste-into-filtered-rows).
  Move one complete block, check destination rules and keep hidden cells.

- [Read cell details](calc/README.md#read-cell-details) with **Ctrl+Alt+I**.
  Inspect the selection, formulas, comments and image descriptions in a
  dialog that returns focus to the worksheet.

- [Add an image title and description](calc/README.md#insert-an-image).
  Screen readers can read the picture information at its anchor cell.

- [Keep one picture when splitting repeated spreadsheet cells](calc/README.md#move-pictures-with-their-cells).
  Opening, editing and saving use the same anchor as native Calc.

- [Show automatic group subtotals](calc/README.md#show-multiple-measures)
  on the row and column axes of a nested pivot with several measures.

- [Filter a multi-measure pivot](calc/README.md#show-multiple-measures)
  by a text page field across both category levels.

- [Validate Paste Special](calc/README.md#paste-into-validated-cells)
  before applying values, links or arithmetic, including transposed and
  filtered blocks. Only the destination cells being changed are checked.

- [Cut into validated cells](calc/README.md#paste-into-validated-cells)
  checks the moved block and its dependants before changing either range.

- [Reorder pivot measures](calc/README.md#show-multiple-measures) with
  the keyboard or pointer while keeping each field and calculation together.

- [Paste Special with filtered selections](calc/README.md#paste-special)
  supports calculated values, arithmetic, links and transposition.

- [Paste into visible rows of a filtered selection](calc/README.md#paste-into-filtered-rows)
  while preserving excluded rows and relative references.

- Check [filtered copies into validated cells](calc/README.md#paste-into-validated-cells)
  using only the visible source rows and their adjusted formulas.

- [Choose multiple measures](calc/README.md#show-multiple-measures) and
  their aggregation functions and direction in a two-axis pivot.

- [Refresh nested reports with several measures](calc/README.md#refresh-nested-reports-with-multiple-measures)
  with Data on the inside of either axis.

- [Move cell-anchored pictures](calc/README.md#move-pictures-with-their-cells)
  through partial shifts and whole-row or column edits.

- Keep [linked chart ranges](calc/README.md#insert-and-delete-individual-cells)
  in step with individual cell shifts and whole-row and column changes.

- [Keep named ranges and their formulas linked during cell shifts](calc/README.md#insert-and-delete-individual-cells),
  including edits that grow or shrink the named input range.

- [Filter a cell's allowed values](calc/README.md#choose-an-allowed-value)
  by keyboard or with the Values button at the formula bar.

- [Jump to a pivot report](calc/README.md#locate-a-pivot-report) and
  identify its boundary and grand totals visually or by cell description.

- [Nest pivot rows and columns](calc/README.md#rearrange-a-pivot)
  before saving a new report, with two fields on each axis.

- [Filter a new pivot by a page field](calc/README.md#rearrange-a-pivot)
  and change or remove the filter before saving.

- [Check validation before a worksheet copy](calc/README.md#paste-into-validated-cells)
  while preserving translated formulas, repeated blocks and undo.

- [Validate pasted limits and lists](calc/README.md#paste-into-validated-cells)
  using the new source values before committing a multi-cell edit.

- [Insert or delete cells](calc/README.md#insert-and-delete-individual-cells)
  without shifting the entire worksheet, with reference updates and undo.

- [Swap pivot axes and reassign fields](calc/README.md#rearrange-a-pivot)
  before saving a newly created report. Keep unused headings in ODS.

- [Show input guidance](calc/README.md#input-help) on selecting validated
  cells. Keep prompts separate from error alerts in ODS.

- [Validate a multi-cell text paste](calc/README.md#custom-validation)
  against the proposed inputs and their recalculated results.

- [Change grand totals in existing pivot layouts](calc/README.md#edit-pivot-grand-totals)
  with an updated preview and native ODS settings.

- [Scenario inputs](calc/README.md#saved-scenarios) follow row and column
  insertions and deletions, including across undo, redo and ODS reopen.

- [Find calculated values](calc/README.md#find-and-replace) across worksheets,
  including errors and updated results, without editing formula text.

- [Show formulas](calc/README.md#show-formulas) in the worksheet with a
  keyboard shortcut or the status bar View dialog.

- [Capture and switch named scenarios](calc/README.md#saved-scenarios)
  from the current input selection and store them in ODS.

- [Consolidate by row and column labels](calc/README.md#consolidate-ranges)
  across reordered tables with live links to the amounts.

- [Trace precedents and dependents](calc/README.md#trace-formulas) with
  worksheet arrows, a keyboard-accessible list and cross-sheet navigation.

- [Save workbook display options](calc/README.md#show-gridlines-and-zero-values)
  for gridlines and numeric zeros, with undo and redo.

- [Worksheet zoom](calc/README.md#zoom-a-worksheet) with a status bar slider,
  a percentage editor, fit to selection and independent sheet views.

- [Replay an example for each of the 398 catalogue functions](docs/calc-function-examples.md)
  and save the native comparison workbooks. All 80 selected workflows now have examples.

- [Workbook calculation](calc/README.md#workbook-calculation) can match the
  direct BESSELK, ODDFPRICE and ODDFYIELD results of OpenOffice 4.1.17.
  Undo, redo and ODS reopen preserve the choice and original formulas.

- [Find text across worksheets](calc/README.md#find-across-worksheets)
  and navigate directly to the matched sheet and address.

- [Review selection statistics](calc/README.md#selection-statistics) and
  keep a preferred summary in the status bar.

- [Drag the fill handle](calc/README.md#drag-the-fill-handle) to extend
  numeric series, numbered labels and formulas in either direction.

- [Point to a cell or drag a range](calc/README.md#point-to-a-formula-range)
  while composing a formula in the grid or formula bar.

- [Cycle formula references](calc/README.md#cycle-reference-anchors)
  between absolute, mixed and relative addresses with Shift+F4.

- [Return to the previous selection on each sheet](calc/README.md#switch-sheets-and-return-to-your-place)
  and jump to a qualified address from the keyboard.

- [Jump between data blocks](calc/README.md#navigate-a-data-block) with
  Ctrl+Arrow and select a range, column, row or worksheet from the keyboard.

- [Hide or show worksheet columns](calc/README.md#hide-or-show-columns)
  with keyboard navigation, undo and ODS persistence.

- [Paste special](calc/README.md#paste-special) with calculated values, linked
  references, transpose, skip-empty handling or numeric operations.

- Fit [logarithmic, exponential and power trendlines](calc/README.md#fit-a-chart-trendline)
  on column and line charts, with equations and sample counts.

- Preserve live odd-first-coupon prices and yields in OpenOffice copies,
  including repricing after changing a rate or redemption value.
- [Download an OpenOffice copy](calc/README.md#openoffice-copy) with
  recalculating BESSELK equivalents while retaining the original workbook.

- Convert ASCII and katakana widths, extract byte-oriented text, apply ROT13,
  and create formatted text with FIXED and US-dollar DOLLAR.
- Read single-cell DDE caches offline. External requests stay disabled.
- Read a value from a two-axis pivot with GETPIVOTDATA using a measure,
  a report reference and two field and member pairs.
- Query cell addresses, values and recalculation mode, apply a named cell
  style from a literal STYLE expression, refer to the preceding arithmetic
  operand with CURRENT and generate bounded integers with RANDBETWEEN.
- Calculate linear and declining asset depreciation and odd-period bond
  cash flows. Odd first coupons remain a native interchange limitation.
- Convert supported engineering units and fixed euro currencies using
  separate CONVERT and CONVERT_ADD paths, plus EUROCONVERT and BAHTTEXT.
- Evaluate the four integer-order Bessel functions using bounded series and
  integral evaluation for orders through 512 and absolute arguments through 4,096.
- Calculate coupon schedules, bond prices and yields, duration, accrued
  interest and interest paid at maturity using the workbook date epoch.
- Add worksheet type and error queries, XOR and identity matrices.
  Resolve eight add-in names to their corresponding calculation functions.
- Query calendar lengths, elapsed or calendar intervals, Easter Sunday and
  the alternate week numbering used by WEEKNUM_ADD.
- Evaluate chi-squared, F, t and z significance tests on worksheet ranges and arrays.
- Calculate discrete probabilities, binomial intervals and quantiles,
  multinomial coefficients and sums of power series.
- Evaluate gamma, beta, chi-squared, F and Student t distributions,
  their quantiles, the gamma function and its logarithm.
- Read ISO dates and clock strings, clean control characters, interpret Roman
  numerals and query sheets and reference areas from worksheet formulas.
- Calculate normal and lognormal probabilities and quantiles, error functions,
  confidence intervals, exponential distributions and Weibull distributions.
- Calculate fractional dollar quotes, investment returns, discounted securities,
  Treasury bills, simple loan interest and scheduled future values.
- Calculate AVERAGEA, MINA, MAXA, STDEVA, STDEVPA, VARA, VARPA and
  paired square sums SUMX2MY2, SUMX2PY2 and SUMXMY2.
- [Preview a local Basic macro](calc/README.md#preview-a-local-macro)
  and approve one isolated set of literal cell assignments.
- [Refresh a saved linked range](calc/README.md#refresh-a-linked-ods-range)
  using a local workbook chosen for that one update.
- [Download an Excel copy](calc/README.md#download-an-excel-copy) with
  supported live formulas or a separate values-only export.
- [Review tracked ODS cell changes](calc/README.md#review-tracked-cell-changes),
  accept or reject an independent edit and undo the decision.
- [Edit unlocked inputs](calc/README.md#inputs-on-protected-sheets) on
  protected ODS sheets and refuse mixed pastes before writing.
- [Enter custom format codes](calc/README.md#custom-format-codes) with
  an active-cell preview and native number, date and time styles.
- [Switch saved ODS scenarios](calc/README.md#saved-scenarios) with
  recalculation, copy-back, undo and active state preserved on save.
- Add [six engineering calculations](calc/README.md#engineering-calculations)
  for multiple rounding, quotients, thresholds, double factorials and SQRTPI.
- [Convert numbers between bases](calc/README.md#convert-number-bases)
  with BASE, DECIMAL and twelve binary, octal, decimal and hexadecimal conversions.
- [Navigate Calc with F6](calc/README.md#keyboard-navigation) and expose
  the active cell, calculated result and selection in the accessibility tree.
- [Preview a constrained integer solution](calc/README.md#integer-solver)
  and apply the chosen inputs in one undoable edit.
- [Colour one bar or column](calc/README.md#highlight-a-data-point)
  in a linked chart and retain the fill in the ODS document.
- [Consolidate ranges](calc/README.md#consolidate-ranges) by position
  into a live block of formulas, including ranges on different sheets.
- Require a [custom formula](calc/README.md#custom-validation) to return true
  before accepting a value, with relative references and invalid-cell marking.
- Added [local workbook recovery](calc/README.md#recover-an-interrupted-workbook)
  with opt-in copies, restore after reopening and deliberate deletion.
- Select a [pivot amount](calc/README.md#inspect-a-pivot-total) to inspect
  and export the contributing records from the Analyse view.
- Insert local [PNG and JPEG images](calc/README.md#insert-an-image) at a cell
  with a size preview, independent undo and embedded ODS storage.
- Added [chart positioning and sizing](calc/README.md#move-or-resize-a-chart)
  with a drag preview and exact measurements in millimetres.
- [Rename sheets](calc/README.md#rename-a-sheet) from the tab strip. The edit
  preserves linked references and supports undo.
- [Named ranges](calc/README.md#named-ranges) can be defined, retargeted,
  navigated and deleted in Calc. Dependent formulas update with the name.
- [Shared cell styles](calc/README.md#shared-cell-styles) let you reuse a font
  and colours and update all linked cells from a single definition.
- Added [Merge cells and Unmerge](calc/README.md#merge-cells) with undo,
  overlap checks and ODS save for new and existing workbooks.
- Added COMBIN, COMBINA, PERMUT and PERMUTATIONA for counting selections
  with or without repetition, plus GCD and LCM for numbers and ranges.

### Fixed

- Cancelling a text import no longer interrupts an address typed immediately
  afterwards.

## 2026-12-29

[Compare application changes](https://github.com/lavann/openoffice-web/compare/393682f2a5af66ff7caf5670f3d6e9e3feccfb6f...c7b01f6b6e19309d1db429ae985e84df6fad602a)

### Added

- Added 15 statistical functions covering percentiles, ranks, quartiles,
  measures of spread and shape, standardisation and Fisher transformations.
- Added 14 real-valued mathematical functions, including reciprocal and
  hyperbolic trigonometry and their inverses, in cells and arrays.
- Added [print preview](calc/README.md#print-a-selection-or-selected-sheets)
  for a selection or selected sheets and undoable ODS print areas.
- **[Freeze panes](calc/README.md#freeze-panes)** keeps rows and columns
  visible while scrolling and saves the view in ODS.
- **[Delimited text import](calc/README.md#import-a-csv-or-tsv-file)** previews
  CSV, TSV and TXT before opening a new workbook.
- **[Find and replace](calc/README.md#find-and-replace)** searches worksheet
  inputs and replaces literal text in a selection or sheet with one undo.
- **[Goal Seek](calc/README.md#goal-seek)** previews one changing cell against a
  target formula and applies the result as one undoable edit.
- Added AutoSum, a searchable function list and accept and cancel buttons.
  Formula proposals use the same validation and undo path as manual edits.

- **[Writer](writer/README.md)** opens, edits and saves ODT documents. The first
  release includes paragraph formatting, lists, tables, pictures, sections, page
  breaks, headers, footnotes and review of supported paragraph edits.
  [Writer implementation](https://github.com/lavann/openoffice-web/compare/b8a6c80736dc6e3aa6fcd1e693e7c13f66ae4ba5...541bc71d85e39afe42c9109ad0a862d37ba979b3)
- **[Hart Office home](https://office.harten.io/)** launches Calc and Writer.
  Both apps are available as standalone HTML files and in the
  [workstation-built container](demo/README.md). [#153](https://github.com/lavann/openoffice-web/pull/153) · [#158](https://github.com/lavann/openoffice-web/pull/158)
- **[Format Cells](calc/README.md#format-cells)** applies number formats, fonts,
  colours, borders and alignment to selected cells. Open it with Ctrl+1 or
  right-click. [#160](https://github.com/lavann/openoffice-web/pull/160)
- **[Conditional formatting](calc/README.md#conditional-formatting)** adds a
  rule editor with previews, named styles, relative formulas and rule ordering.
  [#161](https://github.com/lavann/openoffice-web/pull/161)
- **[Chart wizard](calc/README.md#charts)** previews nine chart types and lets
  you choose linked ranges, series order, labels, axes and legend. Line and
  column charts also support linear trendlines and fixed error bars.
  [#162](https://github.com/lavann/openoffice-web/pull/162)
- **[Excel import](ROADMAP.md#excel-import)** opens supported XLSX worksheets,
  formulas, formatting, notes and validation rules and saves a separate ODS copy.
  [#90](https://github.com/lavann/openoffice-web/pull/90) · [#146](https://github.com/lavann/openoffice-web/pull/146)

### Changed

- Grouped Calc controls into labelled cards with navigation on narrow screens.
  [#159](https://github.com/lavann/openoffice-web/pull/159)
- Extended array, lookup, statistical and financial functions. Added nested
  pivot ordering, more filter refresh options and validation alerts.
  [Calc compatibility details](docs/calc-compatibility.md)
- Updated the [Wayfinder PDFs](README.md#inputs) with a shorter specification
  and a linked appendix in the documentation.
  [Publication update](https://github.com/lavann/openoffice-web/commit/0405edc0d657ca471d887f4465aa2b8e26c9ca49)

### Fixed

- Matched ODS numeric value types to percentage and currency styles so
  OpenOffice retains the selected formats after saving.
- Stored trendline and fixed error settings on chart series so OpenOffice
  reads both the regression and the error amounts.

### Verified

- [Calc milestone](ROADMAP.md#calc-milestone-verification) covered the seven
  stages on representative workbooks and workloads. The later
  [authoring checks](docs/verification.md#calc-authoring) cover formatting,
  conditional rules and chart creation. [Writer checks](writer/README.md#reference-checks)
  cover edits and native ODT reopen.

## 2026-12-28

[Compare application changes](https://github.com/lavann/openoffice-web/compare/aa38e7fbcacecf072a1028ce5772325f9b2088a7...393682f2a5af66ff7caf5670f3d6e9e3feccfb6f)

### Added

- Displayed saved ODS number formats, fonts, colours, widths, merges and frozen panes.
- Added financial, database, complex-number and array functions, indirect
  addresses, multi-sheet aggregates and explicit recalculation controls.
- Introduced **Analyse**, native pivots, linked charts, validation, comments,
  subtotals, row outlines and filtering with saved output destinations.

### Changed

- Moved calculation to a dedicated worker with a local fallback. Reduced the
  layout data sent to the browser and tested a sheet with 1,048,576 rows.
- Added two-key sorting, cross-sheet moves, saved column widths and row heights.

### Fixed

- Corrected numeric validation bounds and subtotal behaviour against OpenOffice.
  [Detailed checks and intermediate counts](docs/build-log.md#calc-on-28-december)

## 2026-12-23

### Added

- Published the first single-file Calc build with local ODS editing, formula
  recalculation and a 100,000-order demonstration.
- Added undo and redo, copy and fill, sorting and structural row and column edits.
- Published the Wayfinder documents, the initial assessment and the Calc roadmap.
  Adopted [Apache-2.0](LICENSE) for the software. The separate rights for the
  Wayfinder documents are recorded in [NOTICE](NOTICE).

### Fixed

- Kept cell formats with copied, moved and sorted cells. Preserved formatting,
  chart anchors and range references when saving after structural edits.

### Verified

- All 44 source workbooks opened. The first comparison matched 198,510 stored
  results and excluded 880 formulas. [Original comparison](docs/verification.md#original-formula-checks)

## 2026-12-02

### Project inputs

- Wayfinder completed the application specification after analysing 8,698,234
  source lines across 33,086 paths. [Stage timings](docs/build-log.md#wayfinder-run)
