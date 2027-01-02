# Calc offline feature inventory

[Open Calc](https://office.harten.io/apps/calc/) · [Roadmap](../ROADMAP.md) · [User guide](../calc/README.md) · [Selected workflow checks](calc-workflows.md) · [Compatibility](calc-compatibility.md)

[Try the fixed-width comparison](calc-offline-checks.md) · [Try the worksheet and print examples](calc-sheets-and-print.md)

## What is left?

The original 80 examples cover important journeys. They do not cover every menu, keyboard command, import format or dialog option. This broader comparison starts from **650 distinct command IDs** observed in Apache OpenOffice Calc 4.1.17 on 31 December 2026. A command may have several entry points. Some require a particular document, selection or mode.

| State | Commands | How to read the result |
| --- | ---: | --- |
| S | 91 | Supported for the stated task. An equivalent user action exists. Other options and shortcut fidelity need separate checks. |
| P | 214 | Partial. A relevant route exists with known differences or limited evidence. |
| M | 321 | Missing or unconfirmed. No equivalent route was identified in this pass. |
| B | 24 | Blocked as stated by the offline or browser boundary. Local equivalents still need a decision. |

These counts measure command coverage. They cannot establish a percentage of product parity. The count includes 143 drawing and Fontwork presets. They share planning rows below. One unsafe save could affect more workbooks than all those presets together. Close data-loss risks first.

## How to verify this inventory

Run `node calc/validate/ui-inventory.mjs` from the repository root. Add a command ID as an argument to inspect its native entry points and current assessment. The check requires a unique assessment for every captured ID, checks referenced source markers and verifies the counts. It does not execute a UI test.

The [reference data](../calc/validate/openoffice-4.1.17-ui.json) contains command ID, label and access paths. To repeat the capture, open a blank spreadsheet in the English reference installation with a fresh profile, macro execution disabled and no link updates. Inspect the running document through UNO.

1. Ask `ModuleUIConfigurationManagerSupplier` for the spreadsheet document module. Walk the menubar and every toolbar returned by `getUIElementsInfo`. Follow nested item containers, skip separators and retain leaf command URLs. Resolve labels with `UICommandDescription`. The nine menus contributed 240 IDs. The 32 toolbars added 350 more.
2. Read the module's shortcut manager and `GlobalAcceleratorConfiguration` with `getAllKeyEvents` and `getCommandByKeyEvent`. The 101 module and 28 global bindings added 60 distinct IDs. The capture stores modifier and key codes in that order. Strip only the leading `.uno:` when joining IDs. Keep command arguments.
3. Cross-check `UICommandDescription.getElementNames()`. Of 993 registered descriptions, 345 had no matching entry point above. They appear in `registryOnly` for triage. They may include shared, internal, dynamic or context-specific commands.
4. Read `FilterFactory` for the spreadsheet document service. Record its name, display title and flags. Read property names from the document, first sheet, A1, controller, first page style and global sheet settings.

The [Wayfinder Specification](../wayfinder/harten-specification-92a64fb4f39849a4838b45d5a722b19c.pdf#page=12), pp. 12–13, describes calculation and reference updates. The [Documentation](../wayfinder/harten-documentation-92a64fb4f39849a4838b45d5a722b19c.pdf#page=146), pp. 146, 200, 212 and 451–452, informs editing and validation. These are the product inputs. The installed application supplies comparison evidence.

## Assessment by task

Markers name a file in [calc/web](../calc/web) and an ID or symbol to find in it. The [workflow checklist](calc-workflows.md#checklist) records demonstrated examples. An asterisk after a dot expands to all captured presets for that one family. Form controls, drawing controls and sheet commands can have similar names but different meanings.

| State | Area | Action or remaining work | Source marker | Reference commands |
| --- | --- | --- | --- | --- |
| S | Workbook | New ODS workbook | `index.html#new` | `AddDirect` |
| P | Workbook | Open local files in the supported formats below | `index.html#open` | `Open` |
| P | Workbook | Save through the browser file picker or download an ODS copy. Save as requests a new destination before changing subsequent saves. | `index.html#save` | `Save` `SaveAs` |
| P | Workbook | Selected Excel features and OpenOffice copy | `index.html#excelCopy` | `ExportTo` |
| P | Workbook | Inspect tracked cell changes and accept or reject supported edits | `index.html#reviewChanges` | `ShowChanges` `AcceptChanges` |
| P | Workbook | Local restricted example language. No execution of arbitrary Basic | `index.html#macroEditor` | `RunMacro` |
| P | Workbook | Manual refresh from a supplied local ODS source | `index.html#areaRefresh` | `EditLinks` |
| S | History | Reverse and replay a recorded edit | `index.html#undo` | `Undo` `Redo` |
| P | Transfer | Cell blocks, including formula translation and validation. Some protected and filtered cases restricted | `app.js#validateTransfer` | `Cut` `Copy` `Paste` |
| P | Transfer | Select supported cell contents, transpose and skip blanks | `index.html#pasteSpecial` | `PasteSpecial` `InsertContents` |
| P | Transfer | Up and left from the last row or column, using the same validation and copy limits | `index.html#fillDirections` | `FillUp` `FillLeft` |
| P | Transfer | Fill from selection edge with validation. Restricted mixed content and special ranges | `app.js#function fill(` | `FillDown` `FillRight` |
| P | Transfer | Drag to extend common series or fill a linear, growth, calendar or English name sequence in one row or column. Custom lists remain open | `index.html#fillSeries` | `FillSeries` |
| P | Transfer | Clear selected cells. Subsets of contents and structure are restricted | `app.js#clearSelection` | `Delete` `ClearContents` |
| P | Search | Find and replace across sheets or in selection | `index.html#findCells` | `SearchDialog` `FindText` `vnd.sun.star.findbar:FocusToFindbar` |
| P | Search | Previous and next inside the dialog | `index.html#findNext` | `DownSearch` `UpSearch` |
| S | Selection | Whole sheet, row or column | `app.js#selectBlock` | `SelectAll` `SelectRow` `SelectColumn` |
| S | Selection | Select the surrounding block | `app.js#wb_region` | `SelectData` |
| S | Selection | Select a saved array via keyboard or formula bar | `app.js#selectMatrix` | `SelectArrayFormula` |
| S | Navigation | Arrow keys, extending a selection and moving to the sheet start | `app.js#nextVisibleRow` | `GoDown` `GoUp` `GoLeft` `GoRight` `GoDownSel` `GoUpSel` `GoLeftSel` `GoRightSel` `GoToStart` `GoToStartSel` `GoToStartOfRow` `GoToStartOfRowSel` |
| P | Navigation | Page movement and end positions use the current viewport and used range | `app.js#fullRows` | `GoDownBlock` `GoDownBlockSel` `GoUpBlock` `GoUpBlockSel` `GoToEndOfRow` `GoToEndOfRowSel` `GoToEndOfData` `GoToEndOfDataSel` |
| S | Navigation | Move and extend to contiguous block boundaries | `app.js#jumpData` | `GoDownToEndOfData` `GoDownToEndOfDataSel` `GoUpToStartOfData` `GoUpToStartOfDataSel` `GoLeftToStartOfData` `GoLeftToStartOfDataSel` `GoRightToEndOfData` `GoRightToEndOfDataSel` |
| S | Navigation | Select visible tabs and extend the group for print preview | `app.js#markTab` | `SelectTables` `JumpToNextTableSel` `JumpToPrevTableSel` |
| S | Navigation | Switch one sheet with Ctrl and Page Up or Down | `app.js#adjacentSheet` | `JumpToPrevTable` `JumpToNextTable` |
| P | Entry | F2 cell editing | `app.js#startEdit` | `SetInputMode` |
| S | Entry | Focus the formula input with Ctrl+Shift+F2 | `app.js#fbar.focus()` | `FocusInputLine` |
| S | Entry | Focus the name box with Ctrl+Shift+F5 | `app.js#nameBox` | `FocusCellAddress` |
| S | Entry | Cycle reference anchors while editing | `app.js#F4` | `ToggleRelative` |
| P | Entry | Search, inspect and insert a function | `index.html#functionPicker` | `FunctionDialog` `FunctionBox` |
| S | Calculation | Normal and forced recalculation | `app.js#recalculate(` | `Calculate` `CalculateHard` |
| P | Calculation | Manage named ranges. Scope and expression restrictions apply | `index.html#rangeNames` | `DefineName` |
| P | Calculation | Trace and follow dependencies. No full detective toolbar | `index.html#traceStart` | `ShowPrecedents` `ShowDependents` |
| S | Calculation | Clear the active trace | `app.js#traceHide` | `ClearArrows` |
| P | Structure | Insert or remove a block with safety checks | `index.html#shiftCells` | `InsertCell` `DeleteCell` `InsertCellsDown` `InsertCellsRight` `InsCellsCtrl` |
| P | Structure | Whole row or column changes subject to reference and object safety | `index.html#insRow` | `InsertRows` `DeleteRows` `InsertColumns` `DeleteColumns` |
| P | Structure | Rename sheets and update supported references | `index.html#renameApply` | `RenameTable` |
| P | Structure | Merge and split eligible rectangles | `index.html#mergeCells` | `ToggleMergeCells` |
| S | Structure | Set row height and column width | `index.html#resizeRow` | `RowHeight` `ColumnWidth` |
| P | Structure | Fit to measured text with browser font metrics | `index.html#sizeFit` | `SetOptimalRowHeight` `SetOptimalColumnWidth` |
| S | Structure | Hide or restore selected rows and columns | `index.html#hideRows` | `HideRow` `ShowRow` `HideColumn` `ShowColumn` |
| P | Structure | Group and ungroup rows or columns. Additional column containers excluded. | `index.html#groupColumns` | `Group` `Ungroup` |
| P | Structure | Toggle row and imported column groups. Grid-edge controls remain. | `index.html#columnOutlines` | `HideDetail` `ShowDetail` |
| S | View | Freeze rows and columns at the selected cell or unfreeze | `index.html#freeze` | `FreezePanes` |
| S | View | Change magnification including fit to selection | `index.html#zoomPercent` | `Zoom` `ZoomIn` `ZoomOut` |
| S | View | Show expressions on unprotected sheets | `index.html#showFormulas` | `ToggleFormula` |
| P | Print | Preview selection or sheets in browser, use browser print dialog | `index.html#printCells` | `Print` `PrintPreview` `ClosePreview` |
| P | Print | Set or clear a print rectangle | `index.html#printSet` | `DefinePrintArea` `DeletePrintArea` |
| S | Format | Bold, italic and single underline for cell text | `index.html#quickBold` | `Bold` `Italic` `Underline` |
| S | Format | Set font, size, colours and horizontal alignment on a range | `index.html#formatCells` | `CharFontName` `FontHeight` `BackgroundColor` `Color` `CommonAlignHorizontalDefault` `CommonAlignLeft` `CommonAlignHorizontalCenter` `CommonAlignRight` `CommonAlignTop` `CommonAlignVerticalCenter` `CommonAlignBottom` |
| P | Format | Cell formatting dialog and supported border presets | `index.html#formatCells` | `FormatCellDialog` `SetBorderStyle` |
| P | Format | Common number formats and decimal precision using dialog or toolbar | `index.html#quickCurrency` | `NumberFormatCurrency` `NumberFormatDate` `NumberFormatDecDecimals` `NumberFormatDecimal` `NumberFormatIncDecimals` `NumberFormatPercent` `NumberFormatScientific` `NumberFormatStandard` |
| P | Format | Create, edit and apply shared cell styles | `index.html#cellStyles` | `StyleApply` `StyleCatalog` |
| S | Format | Clear direct formatting without clearing values | `index.html#clearFormat` | `ResetAttributes` |
| P | Format | Ordered conditional rules with supported styles and expressions | `index.html#editRules` | `ConditionalFormatDialog` |
| P | Review | Supported validity criteria, help and alerts | `index.html#validation` | `Validation` |
| P | Review | Review invalid inputs using the supported criteria | `index.html#markInvalid` | `ShowInvalid` |
| P | Review | Cell notes with attribution | `index.html#comment` | `InsertAnnotation` |
| P | Objects | Insert a local PNG or JPEG and anchor it to a cell | `index.html#picture` | `InsertGraphic` `SetAnchorToCell` |
| P | Objects | Create and edit supported chart families | `index.html#insertChart` | `InsertObjectChart` `DrawChart` |
| P | Objects | Resize and relocate a chart | `index.html#frameApply` | `TransformDialog` |
| P | Data | Sort rows by supported keys and options | `index.html#sortOptions` | `DataSort` `SortAscending` `SortDescending` |
| P | Data | Filter rows with supported conditions and clear an applied filter | `index.html#applyGridFilter` | `DataFilterStandardFilter` `DataFilterRemoveFilter` |
| P | Data | Refresh copied filtered results | `index.html#refreshFilterOutput` | `DataAreaRefresh` |
| P | Data | Subtotal grouping with supported aggregations | `index.html#subtotals` | `DataSubTotals` |
| P | Data | Consolidate local ranges | `index.html#consolidate` | `DataConsolidate` |
| P | Data | Build and refresh linked reports, inspect measures and source rows | `index.html#insertPivot` | `DataDataPilotRun` `RecalcPivotTable` |
| P | Data | Detach report definition while retaining its displayed cells | `index.html#detachPivot` | `DeletePivotTable` |
| P | Data | Capture and switch eligible saved scenarios | `index.html#scenarioPicker` | `ScenarioManager` |
| P | Data | Solve a single target with a changing cell | `index.html#goalSeek` | `GoalSeekDialog` |
| P | Data | Constrained solver within local search limits | `index.html#solver` | `SolverDialog` |
| P | Transfer | Fill selected tabs with contents or values, optionally skipping blanks. Arithmetic and format transfer remain. | `app.js#fillSelectedSheets` | `FillTable` |
| P | Structure | Append named or numbered blank sheets. Placement before an existing sheet remains open | `app.js#appendSheets` | `Insert` |
| P | Structure | Hide ODS and XLSX sheets. ODS cannot keep the Excel-only very hidden distinction. | `index.html#manageTabs` | `Hide` |
| P | Structure | Restore hidden sheets, including Excel working copies. Inherited ODS visibility remains open. | `index.html#manageTabs` | `Show` |
| S | Structure | Set or remove a direct RGB tab colour on an ODS or Excel worksheet | `index.html#tabColour` | `SetTabBgColor` |
| M | Structure | Sheet management, appearance, visibility and selection | — | `InsertSheetFromFile` `Move` `Remove` `SheetRightToLeft` |
| P | Structure | Clear row or column outlines separately. Column header containers remain guarded. | `index.html#clearRowOutlines` | `ClearOutline` |
| P | Structure | Group rows or columns from trailing summaries. Non-adjacent inputs and preceding formulas excluded. | `index.html#autoOutlineRows` | `AutoOutline` |
| P | Data | Delimited and fixed-width text with per-field choices. Locale-specific date detection remains open | `index.html#splitColumn` | `TextToColumns` |
| P | Entry | Choose existing text with Alt+Down. Ctrl+D retains Fill down. Restricted ranges excluded | `index.html#columnChoices` | `DataSelect` |
| P | Entry | Suggest column labels in blank grid cells and preserve typed prefixes of uppercase words. Mixed case, matching order and international input still need comparison. | `app.js#completeLabel` | `AutoComplete` |
| M | Entry | Automatic correction and transformation | — | `AutoCorrectDlg` |
| P | Entry | Unicode text case with preview. Locale-specific rules remain open | `index.html#caseText` | `ChangeCaseToUpper` |
| P | Entry | Unicode text case with preview. Locale-specific rules remain open | `index.html#caseText` | `ChangeCaseToLower` |
| P | Entry | Unicode text case with preview. Locale-specific rules remain open | `index.html#caseText` | `ChangeCaseToToggleCase` |
| P | Entry | Capitalize words or sentences. Abbreviations, punctuation and locale tailoring need further checks | `index.html#caseMode` | `ChangeCaseToTitleCase` |
| P | Entry | Capitalize words or sentences. Abbreviations, punctuation and locale tailoring need further checks | `index.html#caseMode` | `ChangeCaseToSentenceCase` |
| S | Entry | Convert paired full-width hiragana and katakana in text cells | `index.html#caseMode` | `ChangeCaseToHiragana` `ChangeCaseToKatakana` |
| P | Entry | Convert character width for selected Latin symbols, spaces and katakana. Other scripts remain limited. | `index.html#caseMode` | `ChangeCaseToFullWidth` `ChangeCaseToHalfWidth` |
| M | Entry | Additional language conversions | — | `ChineseConversion` `HangulHanjaConversion` |
| S | Entry | Insert spacing, hyphenation and direction marks in a draft | `index.html#symbolChoice` | `InsertHardHyphen` `InsertLRM` `InsertNonBreakingSpace` `InsertRLM` `InsertSoftHyphen` `InsertZWNBSP` `InsertZWSP` |
| P | Entry | Unicode code points and common symbols. No full font or glyph browser | `index.html#symbolCode` | `InsertSymbol` |
| M | Entry | Spellcheck, hyphenation and thesaurus | — | `SpellDialog` `SpellOnline` `Hyphenate` `ThesaurusDialog` |
| P | Navigation | Tab through visible declared inputs. Complex merged selections need further checks | `app.js#tabInput` | `JumpToNextUnprotected` |
| P | Navigation | Tab through visible declared inputs. Complex merged selections need further checks | `app.js#tabInput` | `JumpToPreviousUnprotected` |
| S | Navigation | Collapse a range at its moving end with Shift+Backspace | `app.js#ensureVisible(sel.r2,sel.c2)` | `Deselect` |
| S | Navigation | Reveal the selection after scrolling with Ctrl+Backspace | `app.js#ensureVisible(sel.r2,sel.c2)` | `GoToCurrentCell` |
| P | Navigation | Extend the current selection by keyboard or pointer using F8 or the status button. Noncontiguous ranges remain open. | `index.html#extendMode` | `StatusSelectionModeExt` |
| M | Navigation | Protected ranges, selection modes and other keyboard targets | — | `StatusSelectionModeExp` `ToggleControlFocus` |
| S | Search | Repeat the latest search on the current workbook with Ctrl+Shift+F | `app.js#repeatSearch` | `RepeatSearch` |
| P | History | Repeat the latest direct cell format on a new selection with Ctrl+Shift+Y. Other commands remain open. | `index.html#repeatFormat` | `Repeat` |
| P | History | Cancel a pending cut or copy. Editors and dialogs handle Escape separately. | `index.html#cancelTransfer` | `Cancel` |
| S | Calculation | Refresh the displayed formula arrows from current references | `index.html#traceReload` | `RefreshArrows` |
| P | Calculation | Toggle automatic refresh or hold one source address in the current worksheet | `index.html#traceAuto` | `AutoRefreshArrows` |
| M | Calculation | Detective fill mode | — | `AuditingFillMode` |
| S | Calculation | Remove the outermost displayed level of dependent or precedent arrows. | `index.html#traceLess` | `ClearArrowDependents` `ClearArrowPrecedents` |
| P | Calculation | Trace errors through recorded formula inputs. Up to 128 links and 100,000 occupied cells. | `index.html#traceErrors` | `ShowErrors` |
| P | Calculation | Create workbook names from a single edge of text headings. Up to 1,024 headings, no automatic replacement of duplicate names. | `index.html#fromHeadings` | `CreateNames` |
| P | Calculation | Insert a workbook name into a formula or paste a two-column list as text. Sheet-local expressions excluded. | `index.html#insertName` | `InsertName` |
| P | Calculation | Manual or automatic cell recalculation. File opening and certain structural edits still recalculate. | `index.html#calculationMode` | `AutomaticCalculation` |
| M | Calculation | Define label ranges | — | `DefineLabelRange` |
| P | View | Highlight values with Ctrl+F8 on unprotected sheets | `index.html#highlightValues` | `ViewValueHighlighting` |
| S | View | Show or hide row numbers and column letters for this workbook session | `index.html#showHeaders` | `ViewRowColumnHeaders` |
| S | View | Choose which worksheet bars are visible for this session | `index.html#visibleBars` | `InputLineVisible` |
| S | View | Choose which worksheet bars are visible for this session | `index.html#visibleBars` | `StatusBarVisible` |
| S | View | Enter full screen and return to the previous layout where the browser allows it | `app.js#toggleFullView` | `FullScreen` |
| S | View | Return to the normal worksheet view after viewing manual breaks. | `index.html#pageView` | `NormalViewMode` |
| P | View | Redraw the grid with Ctrl+Shift+R or View. Browsers may reserve the shortcut. | `index.html#redrawSheet` | `Repaint` |
| M | View | Split window controls | — | `SplitWindow` |
| P | View | Search sheets, names, database ranges, images, page drawings, charts, pivot reports and sources, comments and print ranges. More object types and docking remain. | `app.js#openNavigator` | `Navigator` |
| P | View | Hide or restore optional toolbar groups in this tab. File and Workbook remain visible | `index.html#toolGroups` | `AvailableToolbars` |
| P | Drawing | Adjust colours in Edit image | `index.html#toneFields` | `ColorSettings` |
| M | View | Sidebar, toolbar layout and preferences | — | `Sidebar` `Config` `ConfigureDialog` `OptionsTreeDialog` |
| P | Print | Edit local print ranges and repeat heading rows and columns. Extended containers remain guarded. | `index.html#printEdit` | `EditPrintArea` |
| S | Print | Append the selection to the ordered print ranges and preview separate sections | `index.html#printAdd` | `AddPrintArea` |
| S | Print | Insert or remove a manual break before a row or column inside the used area | `index.html#printBreaks` | `InsertColumnBreak` `InsertRowBreak` `DeleteColumnbreak` `DeleteRowbreak` |
| P | Print | Save margins and percentage, total or separate width and height limits. PDF export repeats headings across pages. Exact break positions need further comparison. | `index.html#pdfLayout` | `Margins` `ScalingFactor` |
| P | Print | Set paper, orientation, margins, percentage scale and page order on the active sheet. Custom paper and shared style editing remain open. | `index.html#printSetup` | `PageFormatDialog` |
| P | Print | View and announce manual page breaks. Automatic breaks and dragging remain open. | `index.html#pageView` | `PagebreakMode` |
| P | Print | Edit left, centre and right ODS text areas with page, page count and sheet fields. Alternate pages and rich text remain open. | `index.html#printBands` | `EditHeaderAndFooter` |
| P | Print | Navigate manual preview sections. A section may include several physical pages. | `app.js#choosePrintSection` | `FirstPage` `LastPage` `NextPage` `PreviousPage` |
| P | Print | Direct searchable PDF of previewed cell values. Local Unicode labels and basic table layout. Complex scripts need checks. | `index.html#directPdf` | `ExportDirectToPDF` |
| P | Print | Export selected PDF pages, paper, orientation, grid and labels. Advanced options remain. | `index.html#pdfOptions` | `ExportToPDF` |
| P | Format | Double underline in Format cells, grid and ODS. Custom underline colours and PDF strokes remain open. | `index.html#formatCells` | `UnderlineDouble` |
| P | Format | Left, centre and right alignment and ten-point indent steps for cell selections. Rich paragraphs and bidirectional text remain open. | `index.html#alignmentCard` | `LeftPara` `CenterPara` `RightPara` `IncrementIndent` `DecrementIndent` |
| P | Format | Justify wrapped cell text in the grid and save the paragraph alignment. PDF word spacing and complex scripts need separate checks. | `index.html#alignJustify` | `CommonAlignJustified` `JustifyPara` |
| M | Format | Additional text and paragraph controls | — | `SubScript` `SuperScript` `FontDialog` `ParaLeftToRight` `ParaRightToLeft` `ParagraphDialog` `SpacePara1` `SpacePara15` `SpacePara2` `TextdirectionLeftToRight` `TextdirectionTopToBottom` |
| P | Format | Repeat rectangular style patterns across matching selections and paint separate targets. Conditional styles remain open. | `index.html#paintFormat` | `FormatPaintbrush` |
| P | Format | Preview and apply a table palette with optional first column headings, bands and borders. Limited presets and properties. | `index.html#autoFormat` | `AutoFormat` |
| M | Format | Design and format transfer | — | `ChooseDesign` `DesignerDialog` |
| P | Data | Select named database ranges on visible worksheets from Navigator. Unnamed ranges and connected data remain outside this view. | `index.html#navResults` | `SelectDB` |
| P | Data | Define a named local database rectangle and choose whether it has headings. Updating existing descriptors and import settings remains open. | `index.html#defineDatabase` | `DefineDBName` |
| P | Data | Pick a value, empty or nonempty from a headed table. Alt+Down on an active header changes the condition. Combine distinct columns with AND. Other combinations open in Analyse. | `index.html#autoFilter` | `DataFilterAutoFilter` |
| P | Data | Hide or show buttons on the active grid filter without clearing conditions. Unfiltered imported ranges are separate. | `index.html#filterButtons` | `DataFilterHideAutoFilter` |
| P | Data | Load a named or explicit criteria rectangle with matching headings, numeric limits and text comparisons. Choose a named output cell. Conditions are a snapshot. | `index.html#advancedFilter` | `DataFilterSpecialFilter` |
| P | Data | Compare named inputs with intermediate calculations and common aggregates. Large ranges and nested tables remain open. | `index.html#whatIf` | `TableOperationDialog` |
| M | Data | Currency conversion | — | `EuroConverter` |
| P | Review | Toggle passwordless ODS workbook structure protection. Existing keyed protection stays read-only. | `index.html#protectStructure` | `ToolProtectionDocument` |
| P | Review | Toggle protection on individual passwordless sheets and define editable input cells in Format Cells. Keyed documents remain outside the editor. | `index.html#protectTab` | `Protect` |
| P | Review | Compare selected cell values with another local file. No recorded changes or acceptance workflow | `index.html#compareFile` | `CompareDocuments` |
| P | Review | Record typed values with validation, supported formulas, pastes, copies, fills and clears | `index.html#recordEntries` | `TraceChangeMode` |
| P | Review | Comment on supported pending cell values and search by comment text | `index.html#changeComment` | `CommentChange` |
| M | Review | Change tracking and merging | — | `MergeDocuments` `ProtectTraceChangeMode` |
| P | Workbook | Create a working copy by opening a local OTS template | `app.js#Save creates a separate ODS workbook` | `NewDoc` |
| P | Workbook | Download an OTS copy. No managed template library | `index.html#templateCopy` | `SaveAsTemplate` |
| P | Workbook | Open a local template for editing and save another OTS. No managed template registry. | `index.html#editTemplate` | `OpenTemplate` |
| M | Workbook | Template organiser and new document choices | — | `Organizer` `AutoPilotMenu` |
| P | Workbook | Inspect, change or clear ODS title, subject, keywords and comments. Creator, dates and custom properties remain outside this editor. | `index.html#documentProperties` | `SetDocumentProperties` |
| P | Workbook | Confirm a reload from the open file, last ODS download snapshot or a saved file handle. Text imports need an ODS save first. | `index.html#reloadFile` | `Reload` |
| P | Workbook | Close the current workbook into a blank grid, keeping the browser tab open. Preserve recovery copies. | `index.html#closeFile` | `CloseDoc` |
| P | Workbook | Opt into a recent list of five workbook files in the current tab. No history across sessions. | `index.html#recentFiles` | `RecentFileList` |
| P | Workbook | Open a spreadsheet in a read-only grid for this tab. No operating system file lock | `index.html#openReadOnly` | `OpenReadOnly` |
| P | Workbook | Edit a separate copy of a read-only workbook. No in-place file unlock | `index.html#editCopy` | `EditDoc` |
| P | Workbook | Inspect, open, download and compare stored ODS versions. Export a copy adding one snapshot or excluding one or all. In-place changes and automatic versioning remain open | `index.html#versions` | `VersionDialog` |
| M | Workbook | Save all open workbooks | — | `SaveAll` |
| P | Workbook | Preview selected worksheet sections in the tab and download a local HTML snapshot. Basic formatting only. | `index.html#previewWeb` | `WebHtml` |
| P | Workbook | Insert, edit and follow literal links within the current workbook. | `index.html#workbookLink` | `HyperlinkDialog` |
| M | Workbook | Linked local sources | — | `InsertExternalDataSource` |
| M | Workbook | Local macro authoring and events | — | `BasicBreak` `MacroDialog` `MacroOrganizer?TabId:short=1` `MacroRecorder` `ScriptOrganizer` `TableEvents` |
| P | Help | Search local help topics and keyboard shortcuts with F1 or Help. Limited English topics. | `index.html#calcHelp` | `HelpIndex` |
| P | Help | Inspect worksheet and toolbar controls by hover or keyboard focus. Modal controls and full topic coverage remain open. | `index.html#extendedHelp` | `ExtendedHelp` |
| P | Help | Product, licence and engine identity. No full licence viewer or application build number | `index.html#aboutCalc` | `About` |
| P | Objects | Insert page rectangles and ellipses | `index.html#shapeKind` | `InsertDraw` `Rect` `Ellipse` |
| P | Objects | Solid fill and outline on new drawings | `index.html#shapeFill` | `FillStyle` `LineWidth` `XLineColor` |
| M | Objects | Object insertion tools and gallery | — | `InsertCtrl` `InsObjCtrl` `Gallery` `InsertObjectStarMath` |
| P | Objects | Choose a new shape or reuse a saved drawing as a template | `index.html#shapeChoice` | `SelectObject` |
| P | Objects | Position one page drawing against the selected range | `index.html#shapeAlignment` | `ObjectAlign` `ObjectAlignLeft` `ObjectAlignRight` `AlignHorizontalCenter` `AlignVCenter` `AlignUp` `AlignDown` |
| P | Objects | Flip an embedded picture, including transparent pixels | `index.html#pictureEffect` | `ObjectMirrorHorizontal` `ObjectMirrorVertical` |
| M | Objects | Object selection, grouping and positioning | — | `AlignBlock` `AlignBottom` `AlignCenter` `AlignLeft` `AlignMiddle` `AlignRight` `AlignTop` `BringToFront` `EnterGroup` `FormatGroup` `FormatUngroup` `LeaveGroup` `ObjectBackOne` `ObjectForwardOne` `ObjectMenue` `SendToBack` `SetAnchorToPage` `SetObjectToBackground` `SetObjectToForeground` `ToggleAnchorType` `ToggleObjectBezierMode` `ToggleObjectRotateMode` |
| P | Objects | Draw straight page lines and reuse them as templates | `index.html#shapeKind` | `Line` |
| M | Objects | Drawing, text boxes and geometry | — | `Arc` `Bezier_Unfilled` `CircleCut` `DrawCaption` `DrawText` `Freeline_Unfilled` `Pie` `Polygon_Unfilled` `TextAttributes` `Text_Marquee` `VerticalCaption` `VerticalText` |
| M | Objects | Line and area tools | — | `FillShadow` `FormatArea` `FormatLine` `FrameLineColor` `LineEndStyle` `LineStyle` `XLineStyle` |
| M | Objects | Shape families and their individual presets | — | `ArrowShapes` `ArrowShapes.*` `BasicShapes` `BasicShapes.*` `CalloutShapes` `CalloutShapes.*` `FlowChartShapes` `FlowChartShapes.*` `StarShapes` `StarShapes.*` `SymbolShapes` `SymbolShapes.*` |
| M | Objects | Fontwork and its presets | — | `FontworkAlignmentFloater` `FontworkCharacterSpacingFloater` `FontworkGalleryFloater` `FontworkSameLetterHeights` `FontworkShapeType` `FontworkShapeType.*` |
| M | Objects | Extrusion controls | — | `Extrusion3DColor` `ExtrusionDepthFloater` `ExtrusionDirectionFloater` `ExtrusionLightingFloater` `ExtrusionSurfaceFloater` `ExtrusionTiltDown` `ExtrusionTiltLeft` `ExtrusionTiltRight` `ExtrusionTiltUp` `ExtrusionToggle` |
| P | Objects | Invert embedded PNG and JPEG colours on one sheet | `index.html#pictureFilter` | `GraphicFilterInvert` |
| P | Objects | Solarize an embedded image with a brightness threshold | `index.html#pictureEffect` | `GraphicFilterSolarize` |
| P | Objects | Apply a sepia tone to a local PNG or JPEG | `index.html#pictureEffect` | `GraphicFilterSepia` |
| P | Objects | Average embedded picture colours in rectangular tiles | `index.html#pictureEffect` | `GraphicFilterMosaic` |
| P | Objects | Reduce embedded pictures to a local palette | `index.html#pictureEffect` | `GraphicFilterPoster` |
| P | Objects | Cycle a picture palette in order of frequency | `index.html#pictureEffect` | `GraphicFilterPopart` |
| P | Objects | Smooth a picture with adjustable strength | `index.html#pictureEffect` | `GraphicFilterSmooth` |
| P | Objects | Increase local contrast in an embedded picture | `index.html#pictureEffect` | `GraphicFilterSharpen` |
| P | Objects | Suppress isolated image noise using a median filter | `index.html#pictureEffect` | `GraphicFilterRemoveNoise` |
| P | Objects | Trace luminance changes with a Sobel filter | `index.html#pictureEffect` | `GraphicFilterSobel` |
| P | Objects | Shade picture contours from a chosen direction | `index.html#pictureEffect` | `GraphicFilterRelief` |
| P | Objects | Set a picture’s brightness, contrast, gamma and colour channels in ODS | `index.html#toneFields` | `GrafLuminance` `GrafContrast` `GrafRed` `GrafGreen` `GrafBlue` `GrafGamma` |
| P | Objects | Preview a graphic filter on the selected embedded image | `index.html#pictureFilter` | `GraphicFilterToolbox` |
| P | Objects | Set display mode and transparency of an embedded picture | `index.html#pictureEffect` | `GrafMode` `GrafTransparence` |
| P | Objects | Set positive picture crop margins and restore the full image | `index.html#pictureEffect` | `GrafAttrCrop` |
| M | Objects | Picture adjustments and filters | — | `ImageMapDialog` |
| M | Objects | Multimedia insertion and playback | — | `AVMediaPlayer` `AVMediaToolBox` `InsertAVMedia` `InsertSound` `InsertVideo` |
| M | Forms | Controls and form design | — | `AddField` `AutoControlFocus` `CheckBox` `ComboBox` `ControlProperties` `CurrencyField` `DateField` `Edit` `FileControl` `FormDesignTools` `FormProperties` `FormattedField` `Grid` `GridUse` `GridVisible` `GroupBox` `HelplinesMove` `ImageControl` `Imagebutton` `Label` `ListBox` `MoreControls` `NavigationBar` `NumericField` `PatternField` `Pushbutton` `RadioButton` `ScrollBar` `ShowFmExplorer` `SpinButton` `SwitchControlDesignMode` `TabDialog` `TimeField` `UseWizards` |
| M | Forms | Form filtering and record navigation | — | `AbsoluteRecord` `AutoFilter` `DeleteRecord` `FirstRecord` `FormFilter` `FormFilterExecute` `FormFilterExit` `FormFilterNavigator` `FormFiltered` `LastRecord` `NewRecord` `NextRecord` `OrderCrit` `PrevRecord` `RecFromText` `RecSave` `RecSearch` `RecText` `RecTotal` `RecUndo` `Refresh` `RefreshFormControl` `RemoveFilterSort` `SortDown` `Sortup` `ViewFormAsGrid` |
| B | Desktop | Operating system and window integration | — | `CloseWin` `NewWindow` `PrintDefault` `PrinterSetup` `Quit` `ShowImeStatusWindow` |
| B | Desktop | Installed providers, executable plug-ins, trust stores and arbitrary embedded objects | — | `AddressBookSource` `InsertObject` `InsertObjectFloatingFrame` `InsertPlugin` `MacroSignature` `OpenXMLFilterSettings` `PlugInsActive` `Signature` `ViewDataSourceBrowser` `service:com.sun.star.deployment.ui.PackageManagerDialog` |
| B | Network | Remote, shared or mail workflows need a local alternative | — | `HelpSupport` `MoreDictionaries` `OpenUrl` `SendMail` `SendMailDocAsMS` `SendMailDocAsOOo` `SendMailDocAsPDF` `ShareDocument` |

## File families

The 30 filter registrations include versions, templates and import-only adapters. A browser print dialog with a PDF destination does not demonstrate the native PDF exporter.

| Native filters | Count | Current evidence and next check |
| --- | ---: | --- |
| ODF Spreadsheet | 1 | Partial. [ODS editing and preservation](calc-compatibility.md) cover a subset of content. Check unrecognised objects on structural edits. |
| Microsoft Excel 2007 XML workbook | 1 | Partial. [Import and export](../calc/README.md#download-an-excel-copy) use a separate working copy. Check styles, charts, formulas and names independently. |
| Text CSV | 1 | Partial. [Delimited import](../calc/README.md#import-a-csv-or-tsv-file) and selected output paths. Check full sheet export, escaping, encodings and locale. |
| PDF | 1 | Direct export supports a maximum page count per section. Check layout separately from browser printing. |
| ODF spreadsheet template | 1 | Partial. [Open a local template and download OTS](../calc/README.md#create-and-use-a-spreadsheet-template). Normal Save writes ODS. No template registry. |
| Legacy XML and Excel templates | 6 | No verified template lifecycle. |
| Excel 4, 5, 95, 97, 2003 XML, 2007 Binary and Pocket Excel | 7 | No equivalent established for these adapters. Check read and write direction per registration. |
| HTML | 1 | Export a static page of displayed cells and headings. Import remains open. |
| Web Page Query, XHTML, RTF | 3 | Unconfirmed local exchange. Remote queries require an offline alternative. |
| dBASE, DIF, SYLK, Lotus, Quattro Pro, OpenOffice XML, UOF and UOF2 | 8 | Unconfirmed. Check each local adapter with independent fixtures. |

## Options and contextual behaviour

The 387 property names include aliases, technical metadata and read-only values. They are leads for tests rather than 387 separate user features.

| Surface | Properties | Evidence and remaining checks |
| --- | ---: | --- |
| Global settings | 18 | Selection statistics and print scope have local controls. Compare entry direction, reference expansion, overwrite warnings, autocomplete, units, user lists, print metrics and application defaults. |
| View | 29 | Gridlines, grid colour, sheet tabs, worksheet scrollbars, zero values, formula display and zoom have controls. Audit header, object, outline, note, drawing, anchor, page-break and spelling visibility, value highlighting and zoom persistence. |
| Document | 41 | Check calculation defaults, iteration, date system, matching, links, named ranges, revision and protection state. |
| Sheet | 104 | Check visibility, tab colour, ranges, print settings, validation, outlines and protected ranges across reopen. |
| Cell | 90 | Check text runs, scripts, borders, padding, style inheritance, alignment, number formats and conditional display. |
| Page style | 105 | Check paper size, margins, scaling, page order, headers, footers, backgrounds and printed objects. |

## Finish criteria

- Resolve the unconfirmed registry entries, context menus, dynamic lists, dialog choices and keyboard conflicts. Compare file operations in both directions where supported. Keep unavailable platform integrations explicit.
- For each eligible workflow, demonstrate the action in the browser and compare the same input with OpenOffice. Include refusal cases, undo, redo, recalculation, save and reopen when relevant. Check that unrelated workbook content survives.
- Verify keyboard reachability, screen-reader output, layouts, rendering and responsiveness separately. Exercise fresh workbooks with the network blocked. Record the release and live result for each working change.

A source marker is a route for investigation. Neither an ID match nor a successful recount certifies behaviour.
