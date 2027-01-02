pub mod delimited;
mod complex;
pub mod portable;
mod probability;
pub mod eval;
pub mod formula;
pub mod ods;
pub mod value;
mod versions;
pub mod workbook;
mod xlsx;
mod excel_export;
pub mod xml;
pub mod zip;

use std::cell::RefCell;
use workbook::{Area, ChartScale, FilterClause, FilterJoin, FilterOperator, NumericValidationComparison, SubtotalRule, ValidationAlert, ValidationListDisplay, ValidationRule, Workbook};

// Builds the demonstration workbook: `rows` order lines with dependent formulas.
pub fn demo(rows: u32) -> Workbook {
    let rows = rows.clamp(1, formula::MAX_ROW - 1);
    let mut wb = Workbook::new();
    wb.tracking = false;
    wb.sheets[0].name = "Orders".to_string();
    let mut set = |row: u32, col: u32, text: &str| {
        let _ = wb.set_deferred(0, row, col, text);
    };
    for (c, title) in ["Order", "Quantity", "Unit price", "Line total", "Band", "Running total"].iter().enumerate() {
        set(0, c as u32, title);
    }
    let mut seed: u32 = 12345;
    let mut next = |modulus: u32| {
        seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12345);
        (seed >> 8) % modulus
    };
    for i in 1..=rows {
        let r = i + 1;
        set(i, 0, &i.to_string());
        set(i, 1, &(1 + next(100)).to_string());
        set(i, 2, &(1 + next(500)).to_string());
        set(i, 3, &format!("=B{r}*C{r}"));
        set(i, 4, &format!("=IF(D{r}>12500;\"high\";\"low\")"));
        if i == 1 {
            set(i, 5, "=D2");
        } else {
            set(i, 5, &format!("=F{}+D{r}", r - 1));
        }
    }
    let last = rows + 1;
    let summary = [
        ("Orders", format!("=COUNT(A2:A{last})")),
        ("Total", format!("=SUM(D2:D{last})")),
        ("Average", format!("=AVERAGE(D2:D{last})")),
        ("Largest", format!("=MAX(D2:D{last})")),
        ("High band", format!("=COUNTIF(E2:E{last};\"high\")")),
        ("Total minus running total", format!("=I2-F{last}")),
    ];
    for (i, (label, f)) in summary.iter().enumerate() {
        set(i as u32, 7, label);
        set(i as u32, 8, f);
    }
    wb.recalc();
    wb.tracking = true;
    wb
}

struct LoadNote {
    compared: usize,
    differing: usize,
    unsupported: usize,
    replaced_formulas: usize,
}

thread_local! {
    static WB: RefCell<Workbook> = RefCell::new(Workbook::new());
    static OUT: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
    static NOTE: RefCell<Option<LoadNote>> = const { RefCell::new(None) };
    static NOW: RefCell<f64> = const { RefCell::new(0.0) };
    static BROWSER_FILTER_REFRESH: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static ORIGINAL: RefCell<Option<ods::Original>> = const { RefCell::new(None) };
}

fn out(bytes: Vec<u8>) {
    OUT.with(|o| *o.borrow_mut() = bytes);
}

fn json_string(s: &str, out: &mut String) {
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
}

fn area(sheet: u32, r1: u32, c1: u32, r2: u32, c2: u32) -> Area {
    Area { sheet: sheet as u16, r1: r1.min(r2), c1: c1.min(c2), r2: r1.max(r2), c2: c1.max(c2) }
}

unsafe fn input<'a>(ptr: *const u8, len: usize) -> &'a str {
    if ptr.is_null() || len == 0 {
        return "";
    }
    std::str::from_utf8(std::slice::from_raw_parts(ptr, len)).unwrap_or("")
}

fn sync_now(wb: &mut Workbook) {
    // Local wall-clock milliseconds since 1970 -> day serial for this workbook's date origin.
    wb.now = NOW.with(|n| *n.borrow()) / 86_400_000.0 - wb.null_date as f64;
    wb.browser_filter_refresh = BROWSER_FILTER_REFRESH.with(std::cell::Cell::get);
}

fn count_or_error(r: Result<usize, String>) -> i32 {
    match r {
        Ok(n) => n.min(i32::MAX as usize) as i32,
        Err(msg) => {
            out(msg.into_bytes());
            -1
        }
    }
}

#[no_mangle]
pub extern "C" fn calc_alloc(len: usize) -> *mut u8 {
    let mut v = Vec::<u8>::with_capacity(len.max(1));
    let p = v.as_mut_ptr();
    std::mem::forget(v);
    p
}

/// # Safety
/// `ptr` and `len` must come from a matching `calc_alloc` call.
#[no_mangle]
pub unsafe extern "C" fn calc_free(ptr: *mut u8, len: usize) {
    if !ptr.is_null() {
        drop(Vec::from_raw_parts(ptr, 0, len.max(1)));
    }
}

#[no_mangle]
pub extern "C" fn out_ptr() -> *const u8 {
    OUT.with(|o| o.borrow().as_ptr())
}

#[no_mangle]
pub extern "C" fn out_len() -> usize {
    OUT.with(|o| o.borrow().len())
}

#[no_mangle]
pub extern "C" fn wb_now(local_ms: f64) {
    NOW.with(|n| *n.borrow_mut() = local_ms);
}

#[no_mangle]
pub extern "C" fn wb_new() {
    WB.with(|w| *w.borrow_mut() = Workbook::new());
    NOTE.with(|n| *n.borrow_mut() = None);
    ORIGINAL.with(|o| *o.borrow_mut() = None);
}

/// Opens an .ods file. On failure the current workbook is left untouched.
/// # Safety
/// `ptr` must point to `len` readable bytes.
#[no_mangle]
pub unsafe extern "C" fn wb_load(ptr: *const u8, len: usize) -> i32 {
    let bytes = if ptr.is_null() { &[][..] } else { std::slice::from_raw_parts(ptr, len) };
    match ods::load(bytes) {
        Ok(loaded) => {
            let original = ods::Original { package: bytes.to_vec(), sheets: loaded.wb.sheets.len() };
            install_workbook(loaded, Some(original), 0)
        }
        Err(msg) => {
            out(msg.into_bytes());
            0
        }
    }
}

/// Imports an XLSX file into an independent ODS working copy.
/// # Safety
/// `ptr` must point to `len` readable bytes.
#[no_mangle]
pub unsafe extern "C" fn wb_load_xlsx(ptr: *const u8, len: usize) -> i32 {
    let bytes = if ptr.is_null() { &[][..] } else { std::slice::from_raw_parts(ptr, len) };
    match xlsx::load(bytes) {
        Ok((mut loaded, replaced)) => {
            // Imported sheet metadata follows the same edit and display paths as a native ODS.
            let original = if !loaded.wb.imported_cell_styles.is_empty() || !loaded.wb.imported_hidden_columns.is_empty()
                || !loaded.wb.imported_notes.is_empty() || !loaded.wb.validations.is_empty()
                || loaded.wb.sheets.iter().any(|sheet| !sheet.imported_merges.is_empty()) {
                let package = ods::save(&loaded.wb);
                let sheets = loaded.wb.sheets.len();
                // Later edits are patched against this generated ODS package.
                for sheet in &mut loaded.wb.sheets {
                    sheet.original_tab_hidden=sheet.tab_hidden;
                    sheet.original_tab_color=sheet.tab_color;
                    sheet.original_protected=sheet.protected;
                }
                loaded.wb.imported_cell_styles.clear();
                loaded.wb.imported_appearances.clear();
                loaded.wb.imported_hidden_columns.clear();
                ods::adopt_excel_notes(&mut loaded.wb);
                ods::adopt_excel_rules(&mut loaded.wb);
                Some(ods::Original { package, sheets })
            } else {
                None
            };
            install_workbook(loaded, original, replaced)
        }
        Err(error) => {
            out(error.into_bytes());
            0
        }
    }
}

fn install_workbook(mut loaded: ods::Loaded, original: Option<ods::Original>, replaced_formulas: usize) -> i32 {
    sync_now(&mut loaded.wb);
    loaded.wb.tracking = false;
    loaded.wb.recalc();
    loaded.wb.tracking = true;
    ORIGINAL.with(|slot| *slot.borrow_mut() = original);
    NOTE.with(|slot| {
        *slot.borrow_mut() = Some(LoadNote {
            compared: loaded.compared, differing: loaded.differing, unsupported: loaded.unsupported, replaced_formulas,
        });
    });
    WB.with(|slot| *slot.borrow_mut() = loaded.wb);
    1
}

/// Preview delimited input without replacing the workbook.
/// # Safety
/// The source must contain len readable UTF-8 bytes.
#[no_mangle]
pub unsafe extern "C" fn wb_text_preview(separator: u32, ptr: *const u8, len: usize) -> i32 {
    count_or_error((|| {
        let sep = char::from_u32(separator).ok_or("Unknown separator.")?;
        out(delimited::preview(input(ptr,len), sep)?.into_bytes());
        Ok(1)
    })())
}

/// Preview a split without changing cells, formatting or history.
#[no_mangle]
pub extern "C" fn wb_split_column(sheet: u32, r1: u32, col: u32, r2: u32, separator: u32, text_only: u32) -> i32 {
    count_or_error(WB.with(|w| {
        let sep = char::from_u32(separator).ok_or("Unknown separator.")?;
        let text = delimited::split_column(&w.borrow(), area(sheet, r1, col, r2, col), sep, text_only != 0)?;
        out(text.into_bytes());
        Ok(1)
    }))
}

/// # Safety
/// The input must contain len UTF-8 bytes of comma-separated split positions.
#[no_mangle]
pub unsafe extern "C" fn wb_split_fixed(sheet:u32,r1:u32,col:u32,r2:u32,text_only:u32,ptr:*const u8,len:usize)->i32 {
    count_or_error(WB.with(|w| {
        let text = delimited::split_fixed(&w.borrow(),area(sheet,r1,col,r2,col),input(ptr,len),text_only!=0)?;
        out(text.into_bytes());
        Ok(1)
    }))
}

/// # Safety
/// Input is a UTF-8 column mode string and character positions separated by NUL.
#[no_mangle]
pub unsafe extern "C" fn wb_split_fields(sheet:u32,r1:u32,col:u32,r2:u32,separator:u32,text_only:u32,
    project:u32,ptr:*const u8,len:usize)->i32 {
    count_or_error(WB.with(|w| {
        let sep=char::from_u32(separator).ok_or("Unknown separator.")?;
        let (modes,cuts)=input(ptr,len).split_once('\0').ok_or("Missing field settings.")?;
        let text=delimited::split_fields(&w.borrow(),area(sheet,r1,col,r2,col),sep,cuts,text_only!=0,modes,project!=0)?;
        out(text.into_bytes());
        Ok(1)
    }))
}

/// Import only after validating all records. A NUL separates column choices
/// from the source text. A parsing failure preserves the previous document.
/// # Safety
/// The source must contain len readable UTF-8 bytes.
#[no_mangle]
pub unsafe extern "C" fn wb_text_import(separator: u32, first: u32, ptr: *const u8, len: usize) -> i32 {
    count_or_error((|| {
        let sep = char::from_u32(separator).ok_or("Unknown separator.")?;
        let (types, text) = input(ptr,len).split_once('\0').ok_or("Missing column types.")?;
        let book = delimited::import(text, sep, first, types)?;
        ORIGINAL.with(|o| *o.borrow_mut() = None);
        NOTE.with(|n| *n.borrow_mut() = None);
        WB.with(|w| *w.borrow_mut() = book);
        Ok(1)
    })())
}

/// Build a standalone analysis snapshot without touching the open document or its history.
/// Fields prefixed with n are numeric totals. All other fields are literal labels or text.
/// # Safety
/// The input buffer must contain len readable bytes.
#[no_mangle]
pub unsafe extern "C" fn wb_export_table(ptr: *const u8, len: usize) -> i32 {
    export_analysis(input(ptr, len), None, None)
}

/// Export a refreshable two-axis DataPilot table plus the filtered source fields.
/// # Safety
/// The input buffer must contain len readable bytes.
#[no_mangle]
pub unsafe extern "C" fn wb_export_pivot(method: u32, ptr: *const u8, len: usize) -> i32 {
    let data = input(ptr, len);
    let Some((summary, source)) = data.split_once('\u{c}') else { return 0 };
    export_analysis(summary, Some((method, source)), None)
}

/// # Safety
/// The input buffer must contain len readable bytes of tab-separated chart data.
#[no_mangle]
pub unsafe extern "C" fn wb_export_chart(kind: u32, ptr: *const u8, len: usize) -> i32 {
    export_analysis(input(ptr, len), None, Some(kind))
}

fn export_analysis(summary: &str, pivot: Option<(u32, &str)>, chart: Option<u32>) -> i32 {
    let mut book = Workbook::new();
    book.tracking = false;
    book.sheets[0].name = "Analysis".into();
    let result = populate_table(&mut book, 0, summary).and_then(|()| {
        if let Some((method, source)) = pivot {
            let sheet = book.add_sheet("Source")?;
            populate_table(&mut book, sheet, source)?;
            ods::save_pivot(&book, method)
        } else if let Some(kind) = chart {
            ods::save_chart(&book, kind)
        } else {
            Ok(ods::save(&book))
        }
    });
    match result {
        Ok(bytes) => { out(bytes); 1 }
        Err(error) => { out(error.into_bytes()); 0 }
    }
}

fn populate_table(book: &mut Workbook, sheet: u16, data: &str) -> Result<(), String> {
    let mut widths = Vec::new();
    for (row, line) in data.split('\n').enumerate() {
        for (col, field) in line.split('\t').enumerate() {
            if row >= formula::MAX_ROW as usize || col >= formula::MAX_COL as usize {
                return Err("The analysis exceeds the sheet size.".into());
            }
            if widths.len() <= col {
                widths.resize(col + 1, 96);
            }
            if field.is_empty() {
                continue;
            }
            let (kind, content) = field.split_at(field.chars().next().unwrap().len_utf8());
            widths[col] = widths[col].max((content.chars().take(48).count() as u32 + 2) * 8);
            let entry = if kind == "n" && content.parse::<f64>().is_ok_and(f64::is_finite) {
                content.to_string()
            } else {
                format!("'{content}")
            };
            book.set_deferred(sheet, row as u32, col as u32, &entry)?;
        }
    }
    for (col, width) in widths.into_iter().enumerate() {
        book.widths.insert((sheet, col as u32), width);
    }
    Ok(())
}

/// Sparse positions and style sources for the local Excel export dialog.
/// Two little-endian cell keys per populated or edited cell. The all-ones source
/// marks a cleared style. Edited style names already travel in wb_info.
#[no_mangle]
pub extern "C" fn wb_excel_style_cells()->i32{
    WB.with(|slot|{
        let wb=slot.borrow();
        if wb.cell_count()>1_000_000 {out(b"Export up to one million populated cells.".to_vec());return 0;}
        let mut data=Vec::new();
        for (s,sh) in wb.sheets.iter().enumerate(){
            for (c,column) in sh.cols.iter().enumerate(){
                for &r in &column.rows {
                    let key=workbook::cell_key(s as u16,r,c as u32);
                    let source=wb.style_origin(s as u16,r,c as u32).unwrap_or(Some(key)).unwrap_or(u64::MAX);
                    data.extend_from_slice(&key.to_le_bytes());
                    data.extend_from_slice(&source.to_le_bytes());
                }
            }
        }
        for (key,_) in wb.formatted_cells(){
            let (s,r,c)=((key>>32) as u16,(key&0xfffff) as u32,((key>>20)&0xfff) as u32);
            if wb.cell(s,r,c).is_some(){continue;}
            if data.len()>=16_000_000{out(b"Export up to one million populated or formatted cells.".to_vec());return 0;}
            data.extend_from_slice(&key.to_le_bytes());
            data.extend_from_slice(&key.to_le_bytes());
        }
        out(data);
        1
    })
}

/// # Safety
/// Input contains the worksheet layout records computed by the local view.
#[no_mangle]
pub unsafe extern "C" fn wb_layout_xlsx(values_only:u32,ptr:*const u8,len:usize)->i32 {
    let layout=if len==0 {""} else {input(ptr,len)};
    match WB.with(|w|excel_export::with_layout(&w.borrow(),values_only!=0,layout)) {
        Ok(bytes)=>{out(bytes);1}
        Err(reason)=>{out(reason.into_bytes());0}
    }
}

/// Download an independent Excel copy, preserving the ODS working state.
#[no_mangle]
pub extern "C" fn wb_xlsx(values_only:u32)->i32 {
    match WB.with(|w|excel_export::export(&w.borrow(),values_only!=0)) {
        Ok(bytes)=>{out(bytes);1}
        Err(reason)=>{out(reason.into_bytes());0}
    }
}

fn ods_bytes() -> Result<Vec<u8>, String> {
    WB.with(|w| {
        ORIGINAL.with(|o| match o.borrow().as_ref() {
            Some(original) => ods::save_patched(&mut w.borrow_mut(), original),
            None => ods::try_save(&w.borrow()),
        })
    })
}

/// Normal save preserves the original formulas.
#[no_mangle]
pub extern "C" fn wb_save() -> i32 {
    save_result(ods_bytes())
}

/// Download a workbook with a new, labelled snapshot of the current data.
/// # Safety
/// The input buffer must contain len readable bytes of UTF-8.
#[no_mangle]
pub unsafe extern "C" fn wb_versioned_copy(ptr: *const u8, len: usize) -> i32 {
    let fields: Vec<_> = input(ptr,len).split('\0').collect();
    let [author,comment,stamp] = fields.as_slice() else {
        return save_result(Err("Invalid version description.".into()));
    };
    save_result(ods_bytes().and_then(|bytes| versions::append(&bytes,author,comment,stamp)))
}

/// Exclude one stored version in a new file. Never modify the input package.
#[no_mangle]
pub extern "C" fn wb_exclude_version(number: u32) -> i32 {
    save_result(ods_bytes().and_then(|bytes| versions::excluding(&bytes,number)))
}

/// A separate ODS export. The active package still owns its full version history.
#[no_mangle]
pub extern "C" fn wb_current_copy() -> i32 {
    save_result(WB.with(|w| ORIGINAL.with(|o| {
        let source = o.borrow();
        let file = source.as_ref().ok_or("Open a spreadsheet with stored versions first.")?;
        ods::save_current_only(&mut w.borrow_mut(), file)
    })))
}

/// Download a template copy without changing the active document.
#[no_mangle]
pub extern "C" fn wb_template_copy() -> i32 {
    save_result(WB.with(|w| ORIGINAL.with(|o| match o.borrow().as_ref() {
        Some(original) => ods::save_patched_as(&mut w.borrow_mut(), original, true),
        None => ods::save_new_as(&w.borrow(), true),
    })))
}

/// The compatibility export uses an isolated workbook loaded from the saved package.
#[no_mangle]
pub extern "C" fn wb_compatible_copy() -> i32 {
    save_result(ods_bytes().and_then(portable::export))
}

fn save_result(result:Result<Vec<u8>,String>)->i32 {

    match result {
        Ok(bytes) => {
            out(bytes);
            1
        }
        Err(msg) => {
            out(msg.into_bytes());
            0
        }
    }
}

fn step(result: Option<usize>) -> i32 {
    result.map_or(-1, |n| n.min(i32::MAX as usize) as i32)
}

/// Reverses the last edit. Returns the number of formulas recalculated, or -1 if there was nothing to undo.
#[no_mangle]
pub extern "C" fn wb_revision() -> f64 {
    WB.with(|wb| wb.borrow().revision() as f64)
}

#[no_mangle]
pub extern "C" fn wb_undo() -> i32 {
    step(WB.with(|w| {
        let mut wb = w.borrow_mut();
        sync_now(&mut wb);
        wb.undo()
    }))
}

#[no_mangle]
pub extern "C" fn wb_redo() -> i32 {
    step(WB.with(|w| {
        let mut wb = w.borrow_mut();
        sync_now(&mut wb);
        wb.redo()
    }))
}

fn json_filter_clauses(clauses: &[FilterClause], out: &mut String) {
    out.push('[');
    for (index, clause) in clauses.iter().enumerate() {
        if index != 0 { out.push(','); }
        out.push_str(&format!("[{},", clause.field.map_or(-1, |col| col as i32)));
        json_string(&clause.query, out);
        out.push(',');
        json_string(clause.operator.symbol(), out);
        out.push_str(if clause.case_sensitive { ",true]" } else { ",false]" });
    }
    out.push(']');
}

#[no_mangle]
pub extern "C" fn wb_enable_browser_filter_refresh() {
    BROWSER_FILTER_REFRESH.with(|enabled| enabled.set(true));
}

#[no_mangle]
pub extern "C" fn wb_filter_refresh_pending() -> usize {
    WB.with(|wb| wb.borrow().pending_filter_outputs.len())
}

#[no_mangle]
pub extern "C" fn wb_filter_refresh_jobs() {
    let mut json = String::new();
    WB.with(|wb| {
        let wb = wb.borrow();
        json.push_str(&format!("{{\"nullDate\":{},\"lineOps\":", wb.null_date));
        json_line_ops(&wb, &mut json);
        json.push_str(",\"outputs\":[");
        for (index, rule) in wb.pending_filter_outputs.iter().enumerate() {
            if index != 0 { json.push(','); }
            json_filter_output(rule, &mut json);
        }
        json.push_str("]}");
    });
    out(json.into_bytes());
}

/// Completes the source edit with header-inclusive masks for the pending outputs.
/// # Safety
/// The buffer contains one UTF-8 mask per line. An empty line drops that output.
#[no_mangle]
pub unsafe extern "C" fn wb_finish_filter_refresh(ptr: *const u8, len: usize) -> i32 {
    let masks: Vec<_> = input(ptr, len).split('\n').collect();
    count_or_error(WB.with(|wb| Ok(wb.borrow_mut().finish_browser_filter_refresh(&masks))))
}

fn json_filter_output(rule: &workbook::FilterOutput, s: &mut String) {
    let src = rule.source;
    let dst = rule.destination;
    s.push_str(&format!("{{\"sheet\":{},\"range\":{{\"r1\":{},\"c1\":{},\"r2\":{},\"c2\":{}}},\"target\":{{\"sheet\":{},\"row\":{},\"col\":{}}},\"join\":",
        src.sheet, src.r1, src.c1, src.r2, src.c2, dst.sheet, dst.r1, dst.c1));
    json_string(rule.criteria.join.symbol(), s);
    s.push_str(if rule.skip_duplicates { ",\"unique\":true" } else { ",\"unique\":false" });
    if rule.automatic { s.push_str(",\"automatic\":true"); }
    s.push_str(",\"clauses\":");
    json_filter_clauses(&rule.criteria.clauses, s);
    if let FilterJoin::Groups(sizes) = &rule.criteria.join {
        s.push_str(&format!(",\"groups\":{sizes:?}"));
    }
    s.push('}');
}

fn json_line_ops(wb: &Workbook, json: &mut String) {
    json.push('[');
    for (index, op) in wb.line_ops().iter().enumerate() {
        if index != 0 { json.push(','); }
        json.push_str(&format!("[{},{},{},{},{}]", op.sheet, op.rows, op.at, op.n, op.insert));
    }
    json.push(']');
}

#[no_mangle]
pub extern "C" fn wb_opening_results() {
    let mut result=String::from("[");
    WB.with(|w|{
        let book=w.borrow();
        for entry in &book.opening_results {
            let Some(sheet)=book.sheets.get(entry.sheet as usize) else {continue};
            if sheet.tab_hidden || sheet.protected || sheet.scenario.is_some() {continue;}
            if result.len()>1 {result.push(',');}
            result.push('[');
            json_string(&entry.name,&mut result);
            result.push_str(&format!(",{},{},",entry.row,entry.col));
            json_string(&entry.saved,&mut result);
            result.push(',');
            json_string(&entry.calculated,&mut result);
            result.push(']');
        }
    });
    result.push(']');
    out(result.into_bytes());
}

#[no_mangle]
pub extern "C" fn wb_info() {
    let mut s = String::from("{\"sheets\":[");
    WB.with(|w| {
        let wb = w.borrow();
        for (i, sh) in wb.sheets.iter().enumerate() {
            if i > 0 {
                s.push(',');
            }
            let (rows, cols) = sh.extent();
            s.push_str("{\"name\":");
            json_string(&sh.name, &mut s);
            s.push_str(&format!(",\"rows\":{},\"cols\":{},\"protected\":{}", rows, cols, sh.protected));
            if wb.grid_filters.get(&(i as u16)).is_some_and(|f|f.active && !f.buttons) {
                s.push_str(",\"filterButtonsHidden\":true");
            }
            if let Some(bands)=&sh.page_bands {
                s.push_str(",\"pageBands\":[");
                for (i,region) in bands.iter().enumerate() {
                    if i>0 {s.push(',');}
                    json_string(region,&mut s);
                }
                s.push(']');
            }
            if let Some(page) = sh.layout_edit {
                let paper = ["a4","letter","legal"][page.paper as usize];
                let margins = page.margins.map(|v| v as f64 / 10.);
                s.push_str(&format!(r#","pageSetup":{{"paper":"{paper}","landscape":{},"margins":{margins:?},"scale":{},"fitPages":{},"fitAxes":{:?},"across":{},"supported":true}}"#,
                    page.landscape,page.scale,page.fit_pages,page.fit_axes,page.across));
            }
            if let Some(color) = sh.tab_color { s.push_str(&format!(",\"tabColor\":\"#{color:06x}\"")); }
            if sh.tab_hidden { s.push_str(",\"hiddenTab\":true"); }
            if sh.tab_hidden && sh.excel_very_hidden {s.push_str(",\"excelVeryHidden\":true");}
            if sh.protection_fixed || sh.protection_key.is_some() { s.push_str(",\"protectionFixed\":true"); }
            if sh.protected && !sh.input_areas().is_empty() {
                s.push_str(",\"unlocked\":[");
                for (i,a) in sh.input_areas().iter().enumerate() {
                    if i!=0 {s.push(',');}
                    s.push_str(&format!("[{},{},{},{}]",a.r1,a.c1,a.r2,a.c2));
                }
                s.push(']');
            }
            if let Some(case) = &sh.scenario {
                s.push_str(&format!(",\"scenario\":{{\"base\":{},\"active\":{},\"copyBack\":{},\"comment\":",
                    case.base,case.active,case.copy_back));
                json_string(&case.comment,&mut s);
                s.push_str(",\"ranges\":[");
                for (j,a) in case.ranges.iter().enumerate() {
                    if j>0 {s.push(',');}
                    s.push_str(&format!("[{},{},{},{}]",a.r1,a.c1,a.r2,a.c2));
                }
                s.push_str("]}");
            }
            if wb.merge_edits.iter().any(|(a,_)| a.sheet==i as u16) {
                s.push_str(",\"mergedRanges\":[");
                for (j,a) in wb.merged_ranges(i as u16).iter().enumerate() {
                    if j>0 { s.push(','); }
                    s.push_str(&format!("[{},{},{},{}]",a.r1,a.c1,a.r2,a.c2));
                }
                s.push(']');
            }
            for (rows,key) in [(true,"titleRows"),(false,"titleColumns")] {
                if let Some(band)=wb.print_titles.get(&(i as u16,rows)) {
                    s.push_str(&format!(",\"{key}\":"));
                    if let Some((start,end))=band {s.push_str(&format!("[{start},{end}]"));}
                    else {s.push_str("null");}
                }
            }
            if let Some(area) = wb.print_areas.get(&(i as u16)) {
                if let Some(a) = area {
                    s.push_str(&format!(",\"printArea\":[{},{},{},{}]",a.r1,a.c1,a.r2,a.c2));
                } else {
                    s.push_str(",\"printArea\":null");
                }
            }
            if let Some(extra)=wb.extra_print_areas.get(&(i as u16)) {
                s.push_str(",\"extraPrintAreas\":[");
                for (j,a) in extra.iter().enumerate() {
                    if j!=0 {s.push(',');}
                    s.push_str(&format!("[{},{},{},{}]",a.r1,a.c1,a.r2,a.c2));
                }
                s.push(']');
            }
            if let Some((rows,cols)) = wb.pane_edits.get(&(i as u16)) {
                s.push_str(&format!(",\"paneEdit\":{{\"rows\":{rows},\"cols\":{cols}}}"));
            }
            if sh.frozen_rows != 0 || sh.frozen_columns != 0 {
                s.push_str(&format!(",\"frozen\":{{\"rows\":{},\"cols\":{}}}", sh.frozen_rows, sh.frozen_columns));
            }
            s.push('}');
        }
        s.push_str(&format!("],\"cells\":{},\"formulas\":{}", wb.cell_count(), wb.formula_count()));
        if !wb.captures.is_empty() {
            s.push_str(",\"captures\":[");
            for (i,item) in wb.captures.iter().enumerate() {
                let case=item.scenario.as_ref().unwrap();
                let a=case.ranges[0];
                if i>0 { s.push(','); }
                s.push_str(&format!("{{\"index\":{},\"name\":",workbook::MAX_SHEETS+i));
                json_string(&item.name,&mut s);
                s.push_str(&format!(",\"scenario\":{{\"base\":{},\"active\":{},\"copyBack\":false,\"ranges\":[[{},{},{},{}]],\"comment\":",
                    case.base,case.active,a.r1,a.c1,a.r2,a.c2));
                json_string(&case.comment,&mut s);
                s.push_str("}}");
            }
            s.push(']');
        }
        let (grid, zeros) = wb.display_edit.unwrap_or(wb.display_options);
        if let Some(rgb)=wb.grid_color { s.push_str(&format!(",\"gridColor\":\"#{rgb:06x}\"")); }
        s.push_str(&format!(",\"sheetTabs\":{}",wb.sheet_tabs));
        s.push_str(&format!(",\"showGrid\":{grid},\"showZeros\":{zeros}"));
        if let Some(data)=&wb.description {
            s.push_str(",\"documentDescription\":[");
            for (i,field) in [&data.title,&data.subject,&data.comments,&data.keywords].iter().enumerate() {
                if i>0 {s.push(',');}
                json_string(field,&mut s);
            }
            s.push(']');
        }
        let pattern = match wb.criteria_pattern {
            workbook::CriteriaPattern::RegularExpression => "regex",
            workbook::CriteriaPattern::Literal => "literal",
            workbook::CriteriaPattern::Wildcard => "wildcard",
        };
        s.push_str(&format!(",\"matching\":{{\"caseSensitive\":{},\"wholeCell\":{},\"pattern\":\"{}\"}}",
            wb.case_sensitive, wb.criteria_whole_cell, pattern));
        if !wb.automatic_calculation {
            s.push_str(&format!(",\"manualCalculation\":true,\"calculationPending\":{}", wb.calculation_pending()));
        }
        if let Some(iteration) = wb.iteration {
            s.push_str(&format!(",\"iteration\":{{\"steps\":{},\"tolerance\":{}}}", iteration.steps, iteration.tolerance));
        }
        if wb.openoffice_417 { s.push_str(",\"openOffice417\":true"); }
        let (portable_copy,table_profile)=portable::profile_features(&wb);
        if portable_copy {s.push_str(",\"portableCopy\":true");}
        if table_profile {s.push_str(",\"tableProfile\":true");}
        if !wb.can_record_values {s.push_str(",\"recordBlocked\":true");}
        if !wb.tracked_edits.is_empty() {
            s.push_str(",\"changes\":[");
            let mut comma=false;
            for (i,change) in wb.tracked_edits.iter().enumerate() {
                if !wb.reviewable(change){continue;}
                if comma {s.push(',');}
                comma=true;
                s.push_str(&format!("[{i},{},{},{},",change.sheet,change.row,change.col));
                let old=wb.review_text(change.sheet,&change.previous,true);
                for field in [&change.author,&change.date,&old] {json_string(field,&mut s);s.push(',');}
                json_string(&change.original,&mut s);
                s.push_str(if change.preceding.is_some() { ",true" } else { ",false" });
                let current=wb.input_text(change.sheet,change.row,change.col);
                if current!=change.original {
                    s.push(',');
                    json_string(&current,&mut s);
                } else {
                    s.push_str(",null");
                }
                if let Some(note)=change.comment_edit.as_deref().or(change.comment.as_deref()) {
                    s.push(',');
                    json_string(note,&mut s);
                }
                s.push(']');
            }
            s.push(']');
        }
        let count = wb.names.iter().filter(|(name,_)| {
            let key=name.to_uppercase();
            !wb.scoped_names.contains(&key) && !wb.name_last_sheet.contains_key(&key)
        }).count();
        s.push_str(&format!(",\"nameListCount\":{count}"));
        s.push_str(",\"localDatabases\":[");
        for (i,(name,a,headers)) in wb.local_database_ranges().enumerate() {
            if i>0 {s.push(',');}
            s.push('[');
            json_string(name,&mut s);
            s.push_str(&format!(",{},{},{},{},{},{}]",a.sheet,a.r1,a.c1,a.r2,a.c2,headers));
        }
        s.push(']');
        if !wb.names.is_empty() {
            s.push_str(",\"namedRanges\":[");
            let ranges = wb.names.iter().filter_map(|(name, _)| {
                if wb.name_last_sheet.contains_key(&name.to_uppercase()) { return None; }
                wb.named(name).map(|area| (name, area))
            });
            for (index, (name, area)) in ranges.enumerate() {
                if index > 0 { s.push(','); }
                s.push('[');
                json_string(name, &mut s);
                s.push_str(&format!(",{},{},{},{},{}]", area.sheet, area.r1, area.c1, area.r2, area.c2));
            }
            s.push(']');
        }
        s.push_str(&format!(",\"nullDate\":{},\"lineOps\":", wb.null_date));
        json_line_ops(&wb, &mut s);
        if !wb.range_cuts.is_empty() {
            s.push_str(",\"rangeCuts\":[");
            for (i,cut) in wb.range_cuts.iter().enumerate() {
                if i>0 {s.push(',');}
                let (a,b) = (cut.source,cut.target);
                s.push_str(&format!("[{},{},{},{},{},{},{},{},{}]",
                    cut.after,a.sheet,a.r1,a.c1,a.r2,a.c2,b.sheet,b.r1,b.c1));
            }
            s.push(']');
        }
        if !wb.cell_shifts.is_empty() {
            s.push_str(",\"cellShifts\":[");
            for (i,(index,shift)) in wb.cell_shifts.iter().enumerate() {
                if i>0 {s.push(',');}
                let op=shift.op;
                s.push_str(&format!("[{index},{},{},{},{},{},{},{}]",op.sheet,op.rows,op.at,op.n,op.insert,shift.first,shift.last));
            }
            s.push(']');
        }
        s.push_str(",\"comments\":{");
        for (i, (key, comment)) in wb.comments.iter().enumerate() {
            if i > 0 {
                s.push(',');
            }
            json_string(&key.to_string(), &mut s);
            s.push_str(":[");
            json_string(&comment.text, &mut s);
            if let Some(source) = &comment.source {
                s.push_str(&format!(",true,{}]",source.key));
            } else {
                s.push_str(if comment.preserve_metadata { ",true]" } else { ",false]" });
            }
        }
        s.push('}');
        s.push_str(",\"pageBreaks\":[");
        for (i,((sheet,rows,at),enabled)) in wb.page_breaks.iter().enumerate() {
            if i>0 {s.push(',');}
            s.push_str(&format!("[{sheet},{rows},{at},{enabled}]"));
        }
        s.push(']');
        s.push_str(",\"columnVisibility\":[");
        for (i,((sheet,col),hidden)) in wb.column_display().iter().enumerate(){
            if i>0 {s.push(',');}
            s.push_str(&format!("[{sheet},{col},{hidden}]"));
        }
        s.push(']');
        s.push_str(",\"widths\":[");
        for (i, ((sheet, col), width)) in wb.widths.iter().enumerate() {
            if i > 0 {
                s.push(',');
            }
            s.push_str(&format!("[{sheet},{col},{width}]"));
        }
        s.push(']');
        s.push_str(",\"styleDefinitions\":{");
        for (i,(name,xml)) in wb.user_styles.iter().enumerate() {
            if i>0 { s.push(','); }
            json_string(name,&mut s);
            s.push(':');
            json_string(xml,&mut s);
        }
        s.push('}');
        s.push_str(",\"cellFormats\":{");
        for (i, (key, (name, _))) in wb.formatted_cells().enumerate() {
            if i > 0 { s.push(','); }
            json_string(&key.to_string(), &mut s);
            s.push(':');
            json_string(name, &mut s);
        }
        s.push('}');
        s.push_str(",\"validations\":{");
        for (i, (key, rule)) in wb.validations.iter().enumerate() {
            if i > 0 {
                s.push(',');
            }
            json_string(&key.to_string(), &mut s);
            s.push(':');
            if let Some(name)=&rule.original_name {
                s.push_str("{\"original\":");
                json_string(name,&mut s);
                s.push('}');
            } else if rule.is_default() || rule.condition.is_empty() {
                json_string(&rule.condition, &mut s);
            } else {
                s.push('[');
                for (index, value) in [rule.condition.as_str(), rule.alert.symbol(), &rule.title, &rule.message].into_iter().enumerate() {
                    if index != 0 { s.push(','); }
                    json_string(value, &mut s);
                }
                if let Some((sheet, row, col)) = rule.base {
                    s.push_str(&format!(",[{sheet},{row},{col}]"));
                } else {
                    s.push_str(",null");
                }
                s.push_str(if rule.allow_empty { ",true," } else { ",false," });
                json_string(rule.list_display.symbol(), &mut s);
                if rule.show_help || !rule.help_title.is_empty() || !rule.help_text.is_empty() {
                    s.push_str(if rule.show_help { ",true," } else { ",false," });
                    json_string(&rule.help_title,&mut s);
                    s.push(',');
                    json_string(&rule.help_text,&mut s);
                }
                s.push(']');
            }
        }
        s.push('}');
        s.push_str(",\"rowVisibility\":[");
        for (i, edit) in wb.row_visibility.iter().enumerate() {
            if i > 0 {
                s.push(',');
            }
            s.push_str(&format!("[{},{},{},{}]", edit.sheet, edit.start, edit.end, edit.hidden));
        }
        s.push(']');
        s.push_str(",\"columnOutlines\":[");
        for (i,g) in wb.column_outlines.iter().filter(|g|!g.removed).enumerate() {
            if i>0 {s.push(',');}
            s.push_str(&format!("[{},{},{},{},{},{}]",g.sheet,g.index,g.start,g.end,g.level,g.collapsed));
        }
        s.push(']');
        s.push_str(",\"rowOutlines\":[");
        for (i, group) in wb.row_outlines.iter().filter(|group| !group.removed || (group.saved_collapsed && !group.collapsed)).enumerate() {
            if i != 0 { s.push(','); }
            s.push_str(&format!("[{},{},{},{},{},{},{}", group.sheet, group.index, group.start,
                group.end, group.level, group.saved_collapsed, group.collapsed));
            if group.removed { s.push_str(",true"); }
            s.push(']');
        }
        s.push(']');
        s.push_str(",\"nativeArrays\":[");
        for (index,array) in wb.native_arrays.iter().enumerate() {
            if index>0 {s.push(',');}
            let a=array.area;
            s.push_str(&format!("[{},{},{},{},{},{}]",a.sheet,a.r1,a.c1,a.r2,a.c2,array.evaluated));
        }
        s.push(']');
        s.push_str(",\"shapePositions\":[");
        for(i,((sheet,name),values)) in wb.shape_positions.iter().enumerate(){
            if i!=0{s.push(',');}
            s.push_str(&format!("[{sheet},"));
            json_string(name,&mut s);
            s.push_str(&format!(",{values:?}]"));
        }
        s.push(']');
        s.push_str(",\"pageShapes\":[");
        for (i,(id,item)) in wb.page_shapes.iter().enumerate() {
            if i!=0 {s.push(',');}
            s.push_str(&format!("[{id},{},{},{:?},{},{},{},",item.sheet,item.kind,item.geometry,item.fill,item.stroke,item.thickness));
            json_string(&item.title,&mut s);
            s.push(']');
        }
        s.push(']');
        s.push_str(",\"pictures\":[");
        for (i,(&key,pic)) in wb.pictures.iter().enumerate() {
            if i>0 {s.push(',');}
            s.push_str(&format!("[{},{},{},{},{},",key>>32,key&0xfffff,(key>>20)&0xfff,pic.width,pic.height));
            json_string(&pic.path,&mut s);
            s.push(',');
            json_string(&pic.title,&mut s);
            s.push(',');
            json_string(&pic.description,&mut s);
            s.push(']');
        }
        s.push(']');
        s.push_str(",\"pictureCrops\":[");
        for (i,(path,values)) in wb.picture_crops.iter().enumerate() {
            if i!=0 {s.push(',');}
            s.push('[');
            json_string(path,&mut s);
            s.push_str(&format!(",{values:?}]"));
        }
        s.push(']');
        s.push_str(",\"pictureTones\":[");
        for (i,(path,values)) in wb.picture_tones.iter().enumerate() {
            if i!=0 {s.push(',');}
            s.push('[');
            json_string(path,&mut s);
            s.push_str(&format!(",{values:?}]"));
        }
        s.push(']');
        s.push_str(",\"frameEdits\":[");
        for (i,((sheet,path),[x,y,w,h])) in wb.frame_edits.iter().enumerate() {
            if i>0 {s.push(',');}
            s.push_str(&format!("[{sheet},"));
            json_string(path,&mut s);
            s.push_str(&format!(",[{x},{y},{w},{h}]]"));
        }
        s.push(']');
        s.push_str(",\"insertedCharts\":[");
        let mut charts: Vec<_> = wb.chart_changes.iter().filter_map(|(path, change)| {
            Some((change.placement.unwrap_or(change.source?), path.strip_suffix("/content.xml")?, change.title.as_deref()))
        }).collect();
        charts.sort_unstable_by_key(|(source, path, _)| (source.sheet, *path));
        let mut chart_sheet = None;
        let mut order = 0;
        for (i, (source, path, title)) in charts.into_iter().enumerate() {
            if i != 0 {
                s.push(',');
            }
            let sheet = source.sheet;
            if chart_sheet != Some(sheet) {
                chart_sheet = Some(sheet);
                order = 0;
            }
            let [x, y, width, height] = ods::inserted_chart_geometry(source, order);
            order += 1;
            s.push_str(&format!("[{sheet},"));
            json_string(path, &mut s);
            s.push(',');
            json_string(title.unwrap_or(""), &mut s);
            s.push_str(&format!(",[{x},{y},{width},{height}]]"));
        }
        s.push(']');
        s.push_str(",\"resizedPivots\":[");
        for (i, (name, edit)) in wb.resized_pivots.iter().enumerate() {
            if i > 0 {
                s.push(',');
            }
            s.push('[');
            json_string(name, &mut s);
            let area = edit.area;
            s.push_str(&format!(",{},{},{},{},{},{}",
                area.sheet, area.r1, area.c1, area.r2, area.c2, edit.method.map_or(-1, |m| m as i32)));
            if let Some(fields) = edit.fields {
                s.push_str(",[");
                for (index, key) in fields.into_iter().enumerate() {
                    if index > 0 { s.push(','); }
                    if let Some(field) = wb.pivot_field_name(key) {
                        json_string(&field, &mut s);
                    } else {
                        s.push_str("null");
                    }
                }
                s.push(']');
            } else if edit.page.is_some() {
                s.push_str(",null");
            }
            if let Some(page) = &edit.page {
                s.push_str(",[");
                if let Some(selected) = &page.selected { json_string(selected, &mut s); }
                else { s.push_str("null"); }
                s.push(',');
                if let Some(field) = page.field.and_then(|key| wb.pivot_field_name(key)) { json_string(&field, &mut s); }
                else { s.push_str("null"); }
                s.push(']');
            }
            if let Some(fields) = edit.secondary_fields {
                if edit.page.is_none() { s.push_str(",null"); }
                s.push_str(",[");
                for (index, field) in fields.into_iter().enumerate() {
                    if index != 0 { s.push(','); }
                    if let Some(name) = field.and_then(|key| wb.pivot_field_name(key)) { json_string(&name, &mut s); }
                    else { s.push_str("null"); }
                }
                s.push(']');
            }
            s.push(']');
        }
        s.push(']');
        s.push_str(",\"pivotFilterHeadings\":[");
        let mut comma = false;
        for (name, edit) in &wb.resized_pivots {
            if let Some(visible) = edit.show_filter {
                if comma { s.push(','); }
                comma = true;
                s.push('[');
                json_string(name, &mut s);
                s.push_str(if visible { ",true]" } else { ",false]" });
            }
        }
        s.push(']');
        s.push_str(",\"pivotPages\":[");
        let mut comma=false;
        for (name,edit) in &wb.resized_pivots {
            let Some(pages)=&edit.page_fields else {continue};
            if comma {s.push(',');}
            comma=true;
            s.push('[');
            json_string(name,&mut s);
            for page in pages {
                s.push_str(",[");
                match page.field.and_then(|key|wb.pivot_field_name(key)) {
                    Some(label)=>json_string(&label,&mut s),
                    None=>s.push_str("null"),
                }
                s.push(',');
                if let Some(item)=&page.selected {json_string(item,&mut s);} else {s.push_str("null");}
                s.push(']');
            }
            s.push(']');
        }
        s.push(']');
        s.push_str(",\"pivotSources\":[");
        let mut comma=false;
        for (key,edit) in &wb.resized_pivots {
            let Some(a)=edit.source_override else {continue};
            if comma {s.push(',');}
            comma=true;
            s.push('[');
            json_string(key,&mut s);
            s.push_str(&format!(",{},{},{},{},{}]",a.sheet,a.r1,a.c1,a.r2,a.c2));
        }
        s.push(']');
        s.push_str(",\"pivotFilters\":[");
        let mut comma=false;
        for (name,edit) in &wb.resized_pivots {
            let Some((_,filter))=&edit.source_filter else {continue};
            if comma {s.push(',');}
            comma=true;
            s.push('[');
            json_string(name,&mut s);
            s.push_str(&format!(",{},",filter.first_col));
            json_filter_clauses(&filter.clauses,&mut s);
            let groups=match &filter.join {
                FilterJoin::All=>vec![filter.clauses.len()],
                FilterJoin::Any=>vec![1;filter.clauses.len()],
                FilterJoin::Groups(sizes)=>sizes.clone(),
            };
            s.push_str(&format!(",{groups:?}]"));
        }
        s.push(']');
        s.push_str(",\"detachedPivots\":[");
        for (i,name) in wb.detached_pivots.keys().enumerate() {
            if i>0 {s.push(',');}
            json_string(name,&mut s);
        }
        s.push(']');
        s.push_str(",\"pivotNames\":[");
        for (i,(name,title)) in wb.pivot_names.iter().enumerate() {
            if i>0 {s.push(',');}
            s.push('[');
            json_string(name,&mut s);
            s.push(',');
            json_string(title,&mut s);
            s.push(']');
        }
        s.push(']');
        s.push_str(",\"pivotLimits\":[");
        let mut comma=false;
        for (name,edit) in &wb.resized_pivots {
            for (key,_,limit) in &edit.member_edits {
                if comma {s.push(',');}
                comma=true;
                s.push('[');
                json_string(name,&mut s);
                s.push(',');
                json_string(&wb.pivot_field_name(*key).unwrap_or_default(),&mut s);
                if let Some(v)=limit {
                    s.push_str(&format!(",{},{},",v.highest,v.count));
                    json_string(&wb.pivot_field_name(v.measure).unwrap_or_default(),&mut s);
                }
                s.push(']');
            }
        }
        s.push(']');
        s.push_str(",\"pivotMembers\":[");
        let mut comma=false;
        for (name,edit) in &wb.resized_pivots {
            for (key,items,_) in &edit.member_edits {
                if comma {s.push(',');}
                comma=true;
                s.push('[');
                json_string(name,&mut s);
                s.push(',');
                if let Some(label)=wb.pivot_field_name(*key){json_string(&label,&mut s);}
                else {s.push_str("null");}
                for (label,mode) in items {
                    s.push_str(",[");
                    json_string(label,&mut s);
                    s.push(',');
                    json_string(mode,&mut s);
                    s.push(']');
                }
                s.push(']');
            }
        }
        s.push(']');
        s.push_str(",\"pivotAxes\":[");
        let mut comma = false;
        for (name, edit) in &wb.resized_pivots {
            let Some(axes) = &edit.axis_fields else { continue };
            if comma { s.push(','); }
            comma = true;
            s.push('[');
            json_string(name,&mut s);
            for fields in axes {
                s.push_str(",[");
                for (i,&key) in fields.iter().enumerate() {
                    if i>0 { s.push(','); }
                    match wb.pivot_field_name(key) {
                        Some(label)=>json_string(&label,&mut s),
                        None=>s.push_str("null"),
                    }
                }
                s.push(']');
            }
            s.push(']');
        }
        s.push(']');
        s.push_str(",\"pivotMeasures\":[");
        let mut comma=false;
        for (name,edit) in &wb.resized_pivots {
            let Some((across,values))=&edit.measures else {continue};
            if comma {s.push(',');}
            comma=true;
            s.push('[');
            json_string(name,&mut s);
            s.push_str(&format!(",{across},["));
            for (i,&(key,method)) in values.iter().enumerate() {
                if i!=0 {s.push(',');}
                s.push('[');
                json_string(&wb.pivot_field_name(key).unwrap_or_default(),&mut s);
                s.push_str(&format!(",{method},"));
                json_string(edit.measure_views.get(i).copied().unwrap_or(""),&mut s);
                s.push(',');
                let base=edit.measure_bases.get(i).copied().flatten().and_then(|key|wb.pivot_field_name(key));
                json_string(&base.unwrap_or_default(),&mut s);
                if let Some((kind,item))=edit.measure_members.get(i) {
                    s.push(',');
                    json_string(kind,&mut s);
                    s.push(',');
                    json_string(item,&mut s);
                }
                s.push(']');
            }
            s.push(']');
            if let Some([r,c])=&edit.measure_subtotals {
                // The methods are limited to known ASCII ODF function names.
                s.push_str(&format!(",[{r:?},{c:?}]"));
            } else if edit.measure_sorts.is_some() || edit.measure_position.is_some() {s.push_str(",null");}
            if let Some((_,order))=&edit.measure_sorts {
                s.push_str(&format!(",{order:?}"));
            } else if edit.measure_position.is_some() {s.push_str(",null");}
            if let Some(level)=edit.measure_position {s.push_str(&format!(",{level}"));}
            s.push(']');
        }
        s.push(']');
        s.push_str(",\"pivotTotals\":[");
        let mut comma = false;
        for (name,edit) in &wb.resized_pivots {
            if let Some(totals) = edit.totals {
                if comma { s.push(','); }
                comma = true;
                s.push('[');
                json_string(name, &mut s);
                s.push_str(&format!(",{},{}]",totals.bottom,totals.right));
            }
        }
        s.push(']');
        s.push_str(",\"createdPivots\":[");
        for (index, (name, created)) in wb.resized_pivots.iter().filter_map(|(name, edit)| {
            Some((name, edit.created.as_ref()?))
        }).enumerate() {
            if index != 0 { s.push(','); }
            s.push('[');
            json_string(name, &mut s);
            let source = created.source;
            s.push_str(&format!(",{},{},{},{},{},{},{}]", source.sheet, source.r1, source.c1, source.r2, source.c2,
                created.totals.bottom, created.totals.right));
        }
        s.push(']');
        s.push_str(",\"gridFilters\":[");
        for (i, (sheet, filter)) in wb.grid_filters.iter().enumerate() {
            if i > 0 {
                s.push(',');
            }
            s.push_str(&format!("[{sheet},{},\"", filter.start));
            for matches in &filter.matches {
                s.push(if *matches { '1' } else { '0' });
            }
            s.push_str(&format!("\",{},", filter.active));
            if let Some(criteria) = &filter.criteria {
                let first = &criteria.clauses[0];
                s.push_str(&format!("[{},{},{},", criteria.first_col, criteria.last_col,
                    first.field.map_or(-1, |col| col as i32)));
                json_string(criteria.query(), &mut s);
                s.push(',');
                json_string(first.operator.symbol(), &mut s);
                s.push_str(if first.case_sensitive { ",true," } else { ",false," });
                json_string(criteria.join.symbol(), &mut s);
                s.push(',');
                json_filter_clauses(&criteria.clauses, &mut s);
                if let FilterJoin::Groups(sizes) = &criteria.join {
                    s.push_str(&format!(",{sizes:?}"));
                }
                s.push(']');
            } else {
                s.push_str("null");
            }
            if let Some((start, end)) = filter.original_rows {
                s.push_str(&format!(",[{start},{end}]"));
            }
            s.push(']');
        }
        s.push(']');
        s.push_str(",\"filterOutputs\":[");
        for (index, rule) in wb.filter_outputs.iter().enumerate() {
            if index != 0 { s.push(','); }
            json_filter_output(rule, &mut s);
        }
        s.push(']');
        s.push_str(if wb.automatic_filter_blocked { ",\"autoFilterBlocked\":true" } else { ",\"autoFilterBlocked\":false" });
        s.push_str(",\"rowHeights\":[");
        for (i, ((sheet, row), height)) in wb.heights.iter().enumerate() {
            if i > 0 {
                s.push(',');
            }
            s.push_str(&format!("[{sheet},{row},{height}]"));
        }
        s.push(']');
        if let Some(name)=wb.latest_cell_format() {
            s.push_str(",\"latestCellFormat\":");
            json_string(name,&mut s);
        }
        if wb.structure_protected { s.push_str(",\"structureProtected\":true"); }
        if wb.structure_fixed { s.push_str(",\"structureFixed\":true"); }
        let (undo, redo) = wb.history();
        s.push_str(&format!(",\"undo\":{},\"redo\":{}", undo, redo));
    });
    s.push_str(&format!(",\"fromFile\":{}", ORIGINAL.with(|o| o.borrow().is_some())));
    NOTE.with(|n| {
        if let Some(n) = n.borrow().as_ref() {
            s.push_str(&format!(
                ",\"load\":{{\"compared\":{},\"differing\":{},\"unsupported\":{},\"replacedFormulas\":{}}}",
                n.compared, n.differing, n.unsupported, n.replaced_formulas
            ));
        }
    });
    s.push('}');
    out(s.into_bytes());
}

/// # Safety
/// The input buffer must contain len readable bytes.
#[no_mangle]
pub unsafe extern "C" fn wb_comment(sheet: u32, row: u32, col: u32, ptr: *const u8, len: usize) -> i32 {
    count_or_error(WB.with(|w| w.borrow_mut().comment(sheet as u16, row, col, input(ptr, len))))
}

#[no_mangle]
pub extern "C" fn wb_merge(sheet:u32,r1:u32,c1:u32,r2:u32,c2:u32,add:u32) -> i32 {
    count_or_error(WB.with(|w| w.borrow_mut().merge_cells(area(sheet,r1,c1,r2,c2),add!=0)))
}

/// Set ordered local print rectangles as one change.
/// # Safety
/// The input buffer must contain len readable bytes of UTF-8.
#[no_mangle]
pub unsafe extern "C" fn wb_print_areas(sheet:u32,ptr:*const u8,len:usize)->i32 {
    let payload=input(ptr,len);
    count_or_error(WB.with(|w|{
        let mut areas=Vec::new();
        for row in payload.lines() {
            let fields=row.split(',').map(str::parse::<u32>).collect::<Result<Vec<_>,_>>()
                .map_err(|_|"Invalid print range.")?;
            let [r1,c1,r2,c2]=fields[..] else {return Err("Choose a rectangular print range.".into());};
            areas.push(area(sheet,r1,c1,r2,c2));
        }
        w.borrow_mut().set_print_areas(sheet as u16,&areas)
    }))
}

#[no_mangle]
pub extern "C" fn wb_page_break(sheet:u32,rows:u32,at:u32,enabled:u32)->i32 {
    count_or_error(WB.with(|w|w.borrow_mut().set_page_break(sheet.min(u16::MAX as u32) as u16,rows!=0,at,enabled!=0)))
}

#[no_mangle]
pub extern "C" fn wb_print_titles(sheet:u32,axes:u32,r1:u32,r2:u32,c1:u32,c2:u32)->i32 {
    count_or_error(WB.with(|w|w.borrow_mut().set_print_titles(sheet.min(u16::MAX as u32) as u16,
        (axes&1!=0).then_some((r1,r2)),(axes&2!=0).then_some((c1,c2)))))
}

#[no_mangle]
pub extern "C" fn wb_print_area(sheet:u32, r1:u32, c1:u32, r2:u32, c2:u32, set:u32) -> i32 {
    count_or_error(WB.with(|w| w.borrow_mut().set_print_area(sheet as u16,
        (set != 0).then(|| area(sheet,r1,c1,r2,c2)))))
}

#[no_mangle]
pub extern "C" fn wb_freeze(sheet: u32, rows: u32, columns: u32) -> i32 {
    count_or_error(WB.with(|wb| wb.borrow_mut().freeze_panes(sheet as u16, rows, columns)))
}

#[no_mangle]
pub extern "C" fn wb_column_visibility(sheet:u32,first:u32,last:u32,hidden:u32)->i32{
    count_or_error(WB.with(|w| w.borrow_mut().set_column_visibility(sheet as u16,first,last,hidden!=0)))
}

/// # Safety
/// Input is UTF-8 with a sequence of index,pixels lines, in sheet order.
#[no_mangle]
pub unsafe extern "C" fn wb_resize_selection(sheet:u32,rows:u32,ptr:*const u8,len:usize)->i32 {
    count_or_error(WB.with(|w| {
        let pairs=input(ptr,len).lines().take(100001).map(|line|{
            let (key,size)=line.split_once(',').ok_or("Invalid size entry.")?;
            Ok((key.parse::<u32>().map_err(|_|"Invalid line index.")?,size.parse::<u32>().map_err(|_|"Invalid size.")?))
        }).collect::<Result<Vec<_>,String>>()?;
        let target=u16::try_from(sheet).map_err(|_|"No such sheet.")?;
        w.borrow_mut().resize_selection(target,rows!=0,&pairs)
    }))
}

#[no_mangle]
pub extern "C" fn wb_resize(sheet: u32, col: u32, pixels: u32) -> i32 {
    count_or_error(WB.with(|w| w.borrow_mut().resize_column(sheet as u16, col, pixels)))
}

/// # Safety
/// The input buffer must contain len readable bytes.
#[no_mangle]
pub unsafe extern "C" fn wb_validation(
    sheet: u32, r1: u32, c1: u32, r2: u32, c2: u32, ptr: *const u8, len: usize,
) -> i32 {
    let condition = input(ptr, len);
    count_or_error(WB.with(|w| w.borrow_mut().set_validation(area(sheet, r1, c1, r2, c2), condition)))
}

#[no_mangle]
pub extern "C" fn wb_heading_names(sheet:u32,r1:u32,c1:u32,r2:u32,c2:u32,side:u32,apply:u32) -> i32 {
    let target = area(sheet,r1,c1,r2,c2);
    count_or_error(WB.with(|w| {
        let mut wb = w.borrow_mut();
        if apply != 0 {
            sync_now(&mut wb);
            return wb.create_heading_names(target, side);
        }
        let entries = wb.heading_names(target, side)?;
        let mut body = String::from("[");
        for (i,(name,a)) in entries.iter().enumerate() {
            if i>0 {body.push(',');}
            body.push('[');
            json_string(name,&mut body);
            body.push_str(&format!(",{},{},{},{}]",a.r1,a.c1,a.r2,a.c2));
        }
        body.push(']');
        out(body.into_bytes());
        Ok(entries.len())
    }))
}

#[no_mangle]
pub extern "C" fn wb_paste_name_list(sheet:u32,row:u32,col:u32)->i32 {
    count_or_error(WB.with(|w| {
        let mut wb=w.borrow_mut();
        sync_now(&mut wb);
        wb.paste_name_list(u16::try_from(sheet).map_err(|_|"Choose a worksheet.")?,row,col)
    }))
}

/// Define a local, named ODS database rectangle.
/// # Safety
/// The UTF-8 name occupies len readable bytes.
#[no_mangle]
pub unsafe extern "C" fn wb_define_database(sheet:u32,r1:u32,c1:u32,r2:u32,c2:u32,headings:u32,ptr:*const u8,len:usize)->i32 {
    count_or_error(WB.with(|w| w.borrow_mut().define_database(input(ptr,len),area(sheet,r1,c1,r2,c2),headings!=0)))
}

/// Set, retarget or delete a workbook-scoped range.
/// # Safety
/// The UTF-8 name occupies len readable bytes.
#[no_mangle]
pub unsafe extern "C" fn wb_range_name(sheet:u32,r1:u32,c1:u32,r2:u32,c2:u32,remove:u32,ptr:*const u8,len:usize) -> i32 {
    count_or_error(WB.with(|w| w.borrow_mut().set_range_name(input(ptr,len),
        (remove==0).then(||area(sheet,r1,c1,r2,c2)))))
}

/// Store a named cell style independently of its worksheet uses.
/// # Safety
/// The input is a UTF-8 name and XML separated by a NUL byte.
#[no_mangle]
pub unsafe extern "C" fn wb_define_style(sheet:u32,ptr:*const u8,len:usize) -> i32 {
    let Some((name,xml))=input(ptr,len).split_once('\0') else {
        return count_or_error(Err("Missing cell style definition.".into()));
    };
    count_or_error(WB.with(|w|w.borrow_mut().define_cell_style(sheet as u16,name,xml)))
}

/// Apply cell formats without changing values or recalculating formulas.
/// # Safety
/// The input must point to len readable bytes.
#[no_mangle]
pub unsafe extern "C" fn wb_format(
    sheet: u32, r1: u32, c1: u32, r2: u32, c2: u32, ptr: *const u8, len: usize,
) -> i32 {
    count_or_error(WB.with(|w| w.borrow_mut().format_cells(area(sheet, r1, c1, r2, c2), input(ptr, len))))
}

/// Converts a validation operand between the worksheet editor and OpenFormula.
/// # Safety
/// The input buffer must contain len readable UTF-8 bytes of a formula body.
#[no_mangle]
pub unsafe extern "C" fn wb_validation_formula(from_file: u32, rows: i32, cols: i32, ptr: *const u8, len: usize) -> i32 {
    count_or_error(WB.with(|w| {
        let text = w.borrow().validation_formula_text(input(ptr, len), from_file != 0, rows, cols)?;
        out(text.into_bytes());
        Ok(1)
    }))
}

/// Check a proposed edit in a private calculation state before committing.
/// # Safety
/// A NUL separates the OpenFormula predicate from the UTF-8 entry.
#[no_mangle]
pub unsafe extern "C" fn wb_check_custom(sheet:u32,row:u32,col:u32,base_row:u32,base_col:u32,allow_empty:u32,
    ptr:*const u8,len:usize) -> i32 {
    count_or_error(WB.with(|w| {
        let (predicate,candidate)=input(ptr,len).split_once('\0').ok_or("Missing validation formula.")?;
        w.borrow().validate_formula(area(sheet,row,col,row,col),predicate,(base_row,base_col),candidate,allow_empty!=0)?;
        Ok(0)
    }))
}

/// Check a proposed TSV edit followed by NUL-delimited coordinate and
/// expression pairs. Each flag corresponds to one predicate in input order.
/// # Safety
/// The buffer must contain len readable UTF-8 bytes.
#[no_mangle]
pub unsafe extern "C" fn wb_check_paste(sheet:u32,row:u32,col:u32,ptr:*const u8,len:usize)->i32 {
    check_paste_inputs(sheet,row,col,None,input(ptr,len),None)
}

/// # Safety
/// The buffer must contain UTF-8 paste data followed by validation rules.
#[no_mangle]
pub unsafe extern "C" fn wb_check_visible_paste(sheet:u32,row:u32,col:u32,last:u32,ptr:*const u8,len:usize)->i32 {
    check_paste_inputs(sheet,row,col,Some(last),input(ptr,len),None)
}

/// # Safety
/// The buffer must contain UTF-8 tab-separated cell entries.
#[no_mangle]
pub unsafe extern "C" fn wb_paste_visible(sheet:u32,row:u32,col:u32,last:u32,ptr:*const u8,len:usize)->i32 {
    count_or_error(WB.with(|w| {
        let mut wb=w.borrow_mut();
        sync_now(&mut wb);
        wb.paste_visible_text(u16::try_from(sheet).map_err(|_|"Invalid sheet.")?,row,last,col,input(ptr,len))
    }))
}

#[no_mangle]
pub extern "C" fn wb_move_inputs(source:u32,r1:u32,c1:u32,r2:u32,c2:u32,sheet:u32,row:u32,col:u32)->i32 {
    count_or_error(WB.with(|w| {
        let mut src=area(source,r1,c1,r2,c2);
        src.sheet=u16::try_from(source).map_err(|_|"Invalid source sheet.")?;
        let target=u16::try_from(sheet).map_err(|_|"Invalid destination sheet.")?;
        let text=w.borrow().moved_inputs(src,target,row,col)?;
        out(text.into_bytes());
        Ok(1)
    }))
}

/// # Safety
/// The input contains the projected destination entries and validation criteria.
#[no_mangle]
pub unsafe extern "C" fn wb_check_move(source:u32,r1:u32,c1:u32,r2:u32,c2:u32,
    sheet:u32,row:u32,col:u32,ptr:*const u8,len:usize)->i32 {
    check_paste_inputs(sheet,row,col,None,input(ptr,len),Some(Proposal::Move(source,r1,c1,r2,c2)))
}

/// Move into exactly one visible block. Phase 0 previews, phase 1
/// checks validation and phase 2 moves the original typed cells.
/// # Safety
/// The optional UTF-8 input contains projected cells and rules for phase 1.
#[no_mangle]
pub unsafe extern "C" fn wb_visible_move(phase:u32,source:u32,r1:u32,c1:u32,r2:u32,c2:u32,
    sheet:u32,row:u32,col:u32,last:u32,ptr:*const u8,len:usize)->i32 {
    if phase==1 {
        return check_paste_inputs(sheet,row,col,Some(last),input(ptr,len),Some(Proposal::Move(source,r1,c1,r2,c2)));
    }
    count_or_error(WB.with(|w|{
        let from=u16::try_from(source).map_err(|_|"Invalid source sheet.")?;
        let target=u16::try_from(sheet).map_err(|_|"Invalid target sheet.")?;
        let src=Area{sheet:from,r1,c1,r2,c2};
        let mut wb=w.borrow_mut();
        match phase {
            0=>{
                let text=wb.move_inputs_for_rows(src,target,row,col,Some(last))?;
                out(text.into_bytes());
                Ok(1)
            }
            2=>{sync_now(&mut wb);wb.move_visible(src,target,row,col,last)}
            _=>Err("Unknown move operation.".into()),
        }
    }))
}

enum Proposal<'a> {
    Replace(Area,&'a str,&'a str,u32),
    Case(Area,u32),
    Move(u32,u32,u32,u32,u32),
    Special(Box<Workbook>),
}

fn check_paste_inputs(sheet:u32,row:u32,col:u32,last:Option<u32>,data:&str,
    proposal:Option<Proposal<'_>>)->i32 {
    count_or_error(WB.with(|w| {
        let mut chunks=data.split('\0');
        let text=chunks.next().ok_or("The pasted data is missing.")?;
        let mut checks=Vec::new();
        while let Some(header)=chunks.next() {
            let mut numbers=header.split(',');
            let mut next=|| numbers.next().and_then(|s|s.parse::<u32>().ok()).ok_or("Invalid validation coordinates.");
            let (r,c,br,bc,allow)=(next()?,next()?,next()?,next()?,next()?!=0);
            let value=chunks.next().ok_or("Missing condition.")?;
            use workbook::PasteRule;
            let rule=match value {
                "range-list" => {
                    let source=next()?;
                    let (r1,c1,r2,c2)=(next()?,next()?,next()?,next()?);
                    if source>u16::MAX as u32 || r1>r2 || c1>c2 || r2>=formula::MAX_ROW || c2>=formula::MAX_COL {
                        return Err("Invalid validation list range.".into());
                    }
                    PasteRule::Range(area(source,r1,c1,r2,c2))
                }
                "bounds" => {
                    let whole=next()?!=0;
                    let op=NumericValidationComparison::from_index(next()?).ok_or("Invalid comparison.")?;
                    PasteRule::Bounds(whole,op,chunks.next().ok_or("Missing first bound.")?,
                        chunks.next().ok_or("Missing second bound.")?)
                }
                "literal-list" => {
                    let count=next()? as usize;
                    if count>4096 { return Err("Too many list entries.".into()); }
                    let entries:Vec<_>=chunks.by_ref().take(count).collect();
                    if entries.len()!=count { return Err("Missing list entries.".into()); }
                    PasteRule::Literal(entries)
                }
                "invalid-input" => PasteRule::Invalid,
                "predicate" => PasteRule::Predicate(br,bc,chunks.next().ok_or("Missing predicate.")?),
                expression => PasteRule::Predicate(br,bc,expression),
            };
            let item=(r,c,allow,rule);
            if numbers.next().is_some() || checks.len()>=100_000 { return Err("Invalid validation range.".into()); }
            checks.push(item);
        }
        let wb=w.borrow();
        let target=u16::try_from(sheet).map_err(|_|"Invalid worksheet.")?;
        let preview=match proposal {
            Some(Proposal::Replace(area,needle,value,options))=>{
                let updates=wb.replacement_updates(area,needle,value,options)?;
                let flags=wb.check_text_updates(area,updates,&checks)?;
                let count=flags.len();
                out(flags);
                return Ok(count);
            }
            Some(Proposal::Case(area,mode))=>{
                let updates=wb.case_updates(area,mode)?;
                let flags=wb.check_text_updates(area,updates,&checks)?;
                let count=flags.len();
                out(flags);
                return Ok(count);
            }
            Some(Proposal::Move(source,r1,c1,r2,c2))=>{
                let from=u16::try_from(source).map_err(|_|"Invalid source sheet.")?;
                Some(wb.moved_preview(Area{sheet:from,r1,c1,r2,c2},target,row,col,last)?)
            }
            Some(Proposal::Special(workbook))=>Some(*workbook),
            None=>None,
        };
        let flags=wb.check_projected_block(target,row,col,text,&checks,last,preview)?;
        let count=flags.len();
        out(flags);
        Ok(count)
    }))
}

/// Evaluates the OpenFormula predicates used by conditional styles in the viewport.
/// # Safety
/// The UTF-8 buffer alternates NUL-separated formulas and blocks of target rows.
/// Each target has row, column, row offset and column offset separated by commas.
#[no_mangle]
pub unsafe extern "C" fn wb_style_formulas(sheet: u32, ptr: *const u8, len: usize) -> i32 {
    let data = input(ptr, len);
    let result = WB.with(|w| {
        let wb = w.borrow();
        let mut groups = data.split('\0');
        let mut result = Vec::new();
        while let (Some(source), Some(targets)) = (groups.next(), groups.next()) {
            let formula = wb.compile(source, true).ok().filter(|formula| !formula.has_unsupported());
            for target in targets.lines() {
                let mut values = target.split(',').map(|value| value.parse::<i32>().ok());
                let coords = [values.next().flatten(), values.next().flatten(),
                    values.next().flatten(), values.next().flatten()];
                let matches = match (coords, formula.as_ref()) {
                    ([Some(row), Some(col), Some(rows), Some(cols)], Some(formula))
                        if sheet < wb.sheets.len() as u32 && (0..formula::MAX_ROW as i32).contains(&row)
                            && (0..formula::MAX_COL as i32).contains(&col) =>
                    {
                        let context = eval::Ctx { wb: &wb, sheet: sheet as u16, row: row as u32, col: col as u32 };
                        let value = if rows == 0 && cols == 0 { context.final_value(formula) }
                            else { context.final_value(&formula::shifted(formula, rows as i64, cols as i64)) };
                        matches!(value, value::Value::Bool(true)) || matches!(value, value::Value::Num(number) if number != 0.0)
                    }
                    _ => false,
                };
                result.push(if matches { b'1' } else { b'0' });
            }
        }
        result
    });
    out(result);
    1
}

/// Applies an authored rule, its alert, and an optional requirement to enter a value.
/// # Safety
/// UTF-8 condition, title and message separated by newlines. With the
/// HELP flag, append a NUL, input title, NUL and multiline guidance.
#[no_mangle]
pub unsafe extern "C" fn wb_numeric_validation(
    sheet: u32, r1: u32, c1: u32, r2: u32, c2: u32, options: u32, ptr: *const u8, len: usize,
) -> i32 {
    const REQUIRE_VALUE: u32 = 4;
    const LIST_MODE: u32 = 24;
    const HELP: u32 = 32;
    const SHOW_HELP: u32 = 64;
    let list_display = match options & LIST_MODE {
        0 => ValidationListDisplay::Unsorted,
        8 => ValidationListDisplay::Sorted,
        16 => ValidationListDisplay::Hidden,
        _ => return count_or_error(Err("Invalid validation list display.".into())),
    };
    let data = input(ptr,len);
    let (alert_fields,help_title,help_text) = if options & HELP != 0 {
        let mut values=data.split('\0');
        match (values.next(),values.next(),values.next(),values.next()) {
            (Some(alert),Some(title),Some(text),None) => (alert,title,text),
            _ => return count_or_error(Err("Invalid input guidance.".into())),
        }
    } else { (data,"","") };
    let fields = alert_fields.splitn(3, '\n').collect::<Vec<_>>();
    let ([condition, title, message], Some(alert)) =
        (fields.as_slice(), ValidationAlert::from_index(options & !(REQUIRE_VALUE | LIST_MODE | HELP | SHOW_HELP))) else {
        return count_or_error(Err("Invalid validation alert.".into()));
    };
    let rule = ValidationRule {
        original_name: None,
        condition: (*condition).into(), alert, title: (*title).into(), message: (*message).into(),
        base: Some((sheet as u16, r1.min(r2), c1.min(c2))),
        show_help: options & SHOW_HELP != 0,
        help_title: help_title.into(),
        help_text: help_text.into(),
        allow_empty: options & REQUIRE_VALUE == 0,
        list_display,
    };
    count_or_error(WB.with(|w| w.borrow_mut().set_validation_rule(area(sheet, r1, c1, r2, c2), rule)))
}


#[no_mangle]
pub extern "C" fn wb_show_rows(sheet: u32, start: u32, end: u32, hidden: u32) -> i32 {
    count_or_error(WB.with(|w| {
        let mut wb = w.borrow_mut();
        sync_now(&mut wb);
        wb.set_row_visibility(sheet as u16, start, end, hidden != 0)
    }))
}

/// Expands or collapses a row outline loaded from the original spreadsheet.
#[no_mangle]
pub extern "C" fn wb_auto_outline_rows(sheet:u32,r1:u32,c1:u32,r2:u32,c2:u32) -> i32 {
    count_or_error(WB.with(|w| w.borrow_mut().auto_outline_rows(area(sheet,r1,c1,r2,c2))))
}

#[no_mangle]
pub extern "C" fn wb_show_row_level(sheet:u32,depth:u32) -> i32 {
    count_or_error(WB.with(|w| w.borrow_mut().show_row_level(sheet.min(u16::MAX as u32) as u16, depth as usize)))
}

#[no_mangle]
pub extern "C" fn wb_clear_row_outlines(sheet:u32) -> i32 {
    count_or_error(WB.with(|w| w.borrow_mut().clear_row_outlines(sheet.min(u16::MAX as u32) as u16)))
}

#[no_mangle]
pub extern "C" fn wb_auto_outline_columns(sheet:u32,r1:u32,c1:u32,r2:u32,c2:u32)->i32 {
    count_or_error(WB.with(|w|w.borrow_mut().auto_outline_columns(area(sheet,r1,c1,r2,c2))))
}

#[no_mangle]
pub extern "C" fn wb_group_columns(sheet:u32,first:u32,end:u32)->i32 {
    count_or_error(WB.with(|w|w.borrow_mut().group_columns(sheet.min(u16::MAX as u32) as u16,first,end)))
}

#[no_mangle]
pub extern "C" fn wb_remove_column_outline(sheet:u32,index:u32,all:u32)->i32 {
    count_or_error(WB.with(|w|w.borrow_mut().remove_column_outline(sheet.min(u16::MAX as u32) as u16,
        (all==0).then_some(index))))
}

#[no_mangle]
pub extern "C" fn wb_column_level(sheet:u32,depth:u32)->i32 {
    count_or_error(WB.with(|w|w.borrow_mut().show_column_level(sheet.min(u16::MAX as u32) as u16,depth as usize)))
}

#[no_mangle]
pub extern "C" fn wb_column_detail(sheet:u32,index:u32)->i32 {
    count_or_error(WB.with(|w|w.borrow_mut().expand_column_detail(sheet.min(u16::MAX as u32) as u16,index)))
}

#[no_mangle]
pub extern "C" fn wb_set_column_outline(sheet:u32,index:u32,collapsed:u32)->i32 {
    count_or_error(WB.with(|w|w.borrow_mut().set_column_outline(sheet.min(u16::MAX as u32) as u16,index,collapsed!=0)))
}

#[no_mangle]
pub extern "C" fn wb_set_row_outline(sheet: u32, index: u32, collapsed: u32) -> i32 {
    count_or_error(WB.with(|w| w.borrow_mut().set_row_outline(sheet.min(u16::MAX as u32) as u16, index, collapsed != 0)))
}

/// Adds a row outline for the half-open row interval.
#[no_mangle]
pub extern "C" fn wb_group_rows(sheet: u32, start: u32, end: u32) -> i32 {
    count_or_error(WB.with(|w| w.borrow_mut().group_rows(sheet.min(u16::MAX as u32) as u16, start, end)))
}

/// Removes an outline while keeping its current row visibility.
#[no_mangle]
pub extern "C" fn wb_ungroup_rows(sheet: u32, index: u32) -> i32 {
    count_or_error(WB.with(|w| w.borrow_mut().ungroup_rows(sheet.min(u16::MAX as u32) as u16, index)))
}

#[no_mangle]
pub extern "C" fn wb_filter_buttons(sheet:u32,visible:u32)->i32 {
    count_or_error(WB.with(|w|w.borrow_mut().set_filter_buttons(sheet.min(u16::MAX as u32) as u16,visible!=0)))
}

/// # Safety
/// The input buffer must contain len readable bytes, each one ASCII 0 or 1.
#[no_mangle]
pub unsafe extern "C" fn wb_grid_filter(sheet: u32, row: u32, ptr: *const u8, len: usize) -> i32 {
    let data = input(ptr, len);
    count_or_error(WB.with(|w| {
        if data.len() != len || !data.bytes().all(|b| b == b'0' || b == b'1') {
            return Err("Invalid row filter data.".into());
        }
        let mut wb = w.borrow_mut();
        sync_now(&mut wb);
        wb.set_grid_filter(sheet as u16, row, data.bytes().map(|b| b == b'1').collect())
    }))
}

/// # Safety
/// The input buffer must contain len readable bytes.
#[no_mangle]
pub unsafe extern "C" fn wb_fill_matrix(sheet: u32, row: u32, col: u32, ptr: *const u8, len: usize) -> i32 {
    count_or_error(WB.with(|w| {
        let mut wb = w.borrow_mut();
        sync_now(&mut wb);
        wb.fill_matrix(sheet as u16, row, col, input(ptr, len))
    }))
}

#[no_mangle]
pub extern "C" fn wb_resize_row(sheet: u32, row: u32, pixels: u32) -> i32 {
    count_or_error(WB.with(|w| w.borrow_mut().resize_row(sheet as u16, row, pixels)))
}

/// # Safety
/// The buffer contains the query, optional operator and case flag, and row mask, separated by newlines.
#[no_mangle]
pub unsafe extern "C" fn wb_grid_filter_criteria(
    sheet: u32, start: u32, first: u32, last: u32, field: i32, ptr: *const u8, len: usize,
) -> i32 {
    let data = input(ptr, len);
    count_or_error(WB.with(|w| {
        let (query, rest) = data.split_once('\n').ok_or("Invalid filter data.")?;
        let (operator, rest) = rest.split_once('\n').unwrap_or(("match", rest));
        let (case_sensitive, mask) = match rest.split_once('\n') {
            Some(("true", mask)) => (true, mask),
            Some(("false", mask)) => (false, mask),
            Some(_) => return Err("Invalid filter case setting.".into()),
            None => (false, rest),
        };
        let operator = FilterOperator::parse(operator).ok_or("Invalid filter operator.")?;
        if !mask.bytes().all(|byte| matches!(byte, b'0' | b'1')) {
            return Err("Invalid row filter data.".into());
        }
        let mut wb = w.borrow_mut();
        sync_now(&mut wb);
        wb.set_grid_filter_rule(
            sheet as u16, start, mask.bytes().map(|b| b == b'1').collect(),
            (first, last), u32::try_from(field).ok(), operator, query, case_sensitive,
        )
    }))
}

fn read_filter_clauses(wire: &str, allow_all_columns: bool) -> Result<Vec<FilterClause>, &'static str> {
    wire.lines().map(|line| {
        let mut parts = line.splitn(4, '\t');
        let (Some(column), Some(operator), Some(case), Some(query)) = (parts.next(), parts.next(), parts.next(), parts.next()) else {
            return Err("Invalid filter condition.");
        };
        let field = if column == "-1" && allow_all_columns {
            None
        } else {
            Some(column.parse::<u32>().map_err(|_| "Choose a filter column.")?)
        };
        let operator = FilterOperator::parse(operator).ok_or("Invalid filter operator.")?;
        let case_sensitive = case.parse::<bool>().map_err(|_| "Invalid filter case setting.")?;
        Ok(FilterClause { field, operator, case_sensitive, query: query.into() })
    }).collect()
}

fn filter_rules(wire: &str, mode: u32, allow_all_columns: bool) -> Result<(Vec<FilterClause>, FilterJoin), &'static str> {
    if mode < 2 {
        let join = if mode == 0 { FilterJoin::All } else { FilterJoin::Any };
        return Ok((read_filter_clauses(wire, allow_all_columns)?, join));
    }
    let (sizes, rules) = wire.split_once('\n').ok_or("Missing filter groups.")?;
    let clauses = read_filter_clauses(rules, false)?;
    let sizes = sizes.split(',').map(str::parse::<usize>).collect::<Result<Vec<_>, _>>()
        .map_err(|_| "Invalid filter group size.")?;
    let total = sizes.iter().try_fold(0usize, |sum, &size| sum.checked_add(size));
    if sizes.contains(&0) || total != Some(clauses.len()) {
        return Err("Filter groups must cover every condition exactly once.");
    }
    Ok((clauses, FilterJoin::from_group_sizes(sizes)))
}

/// Saves a group of worksheet filter conditions and their resulting row visibility.
/// # Safety
/// The buffer contains tab-separated conditions and a mask after a blank delimiter line.
#[no_mangle]
pub unsafe extern "C" fn wb_grid_filter_clauses(
    sheet: u32, start: u32, first: u32, last: u32, mode: u32, ptr: *const u8, len: usize,
) -> i32 {
    let data = input(ptr, len);
    count_or_error(WB.with(|w| {
        let (rules, mask) = data.split_once("\n\n").ok_or("Invalid filter data.")?;
        if !mask.bytes().all(|byte| matches!(byte, b'0' | b'1')) {
            return Err("Invalid row filter data.".into());
        }
        let (clauses, join) = filter_rules(rules, mode, false)?;
        let mut wb = w.borrow_mut();
        sync_now(&mut wb);
        wb.set_grid_filter_clauses(sheet as u16, start, mask.bytes().map(|b| b == b'1').collect(),
            (first, last), clauses, join)
    }))
}

/// Copies a filter result and retains the native destination settings in the workbook.
/// # Safety
/// The buffer contains tab-separated conditions and the header-inclusive row mask.
#[no_mangle]
pub unsafe extern "C" fn wb_copy_saved_filter(sheet: u32, r1: u32, c1: u32, r2: u32, c2: u32,
    target: u32, row: u32, col: u32, options: u32, ptr: *const u8, len: usize,
) -> i32 {
    let data = input(ptr, len);
    count_or_error(WB.with(|w| {
        let (rules, mask) = data.split_once("\n\n").ok_or("Invalid filter data.")?;
        let mode = if options & 4 == 0 { options & 1 } else { 2 };
        let (clauses, join) = filter_rules(rules, mode, true)?;
        let skip_duplicates = options & 2 != 0;
        let automatic = options & 8 != 0;
        let mut wb = w.borrow_mut();
        sync_now(&mut wb);
        wb.copy_saved_filter_output(area(sheet, r1, c1, r2, c2), area(target, row, col, row, col), mask,
            clauses, join, skip_duplicates, automatic)
    }))
}

/// Enters typed text into a cell. Returns the number of formulas recalculated, or -1.
/// # Safety
/// `ptr` must point to `len` readable bytes.
#[no_mangle]
pub unsafe extern "C" fn wb_record_value(sheet:u32,row:u32,col:u32,ptr:*const u8,len:usize)->i32 {
    let mut parts=input(ptr,len).splitn(3,'\0');
    let (Some(author),Some(stamp),Some(text))=(parts.next(),parts.next(),parts.next()) else {
        return count_or_error(Err("Missing recording details.".into()));
    };
    count_or_error(WB.with(|w| {
        let mut wb=w.borrow_mut();
        sync_now(&mut wb);
        wb.record_value(sheet as u16,row,col,text,author,stamp)
    }))
}

/// # Safety
/// The caller supplies len readable bytes of UTF-8 at ptr.
#[no_mangle]
pub unsafe extern "C" fn wb_set(sheet: u32, row: u32, col: u32, ptr: *const u8, len: usize) -> i32 {
    let text = input(ptr, len);
    count_or_error(WB.with(|w| {
        let mut wb = w.borrow_mut();
        sync_now(&mut wb);
        wb.set_input(sheet as u16, row, col, text)
    }))
}

fn selected_sheets(ids:&str) -> Result<Vec<u16>,String> {
    ids.split(',').map(|id|id.parse().map_err(|_|"Invalid worksheet selection.".to_owned())).collect()
}

/// Fill the same rectangle on a set of other sheets.
/// # Safety
/// The input buffer must contain len readable bytes of UTF-8.
#[no_mangle]
pub unsafe extern "C" fn wb_fill_sheets(sheet:u32,r1:u32,c1:u32,r2:u32,c2:u32,
    values:u32,skip_empty:u32,ptr:*const u8,len:usize)->i32 {
    let ids=input(ptr,len);
    count_or_error(WB.with(|w|{
        let targets=selected_sheets(ids)?;
        let mut wb=w.borrow_mut();
        sync_now(&mut wb);
        wb.fill_sheets(area(sheet,r1,c1,r2,c2),&targets,values!=0,skip_empty!=0)
    }))
}

fn entry_alerts(alerts:&[(bool,String,String)])->String {
    let mut json=String::from("[");
    for (warning,title,message) in alerts {
        if json.len()>1 {json.push(',');}
        json.push_str(if *warning {"[true,"} else {"[false,"});
        json_string(title,&mut json);
        json.push(',');
        json_string(message,&mut json);
        json.push(']');
    }
    json.push(']');
    json
}

/// # Safety
/// The input contains the exact prior alert reply (empty for preview),
/// followed by author, date and typed text separated by NUL.
#[no_mangle]
pub unsafe extern "C" fn wb_record_checked(sheet:u32,row:u32,col:u32,ptr:*const u8,len:usize)->i32 {
    count_or_error(WB.with(|w| {
        let mut parts=input(ptr,len).splitn(4,'\0');
        let (Some(accepted),Some(author),Some(stamp),Some(text))=(parts.next(),parts.next(),parts.next(),parts.next()) else {
            return Err("Missing recording confirmation.".into());
        };
        let sheet=u16::try_from(sheet).map_err(|_|"Invalid sheet.")?;
        let mut wb=w.borrow_mut();
        sync_now(&mut wb);
        let alerts=wb.recorded_advice(sheet,row,col,text)?;
        let json=entry_alerts(&alerts);
        if accepted.is_empty() {
            out(json.into_bytes());
            return Ok(alerts.len());
        }
        if accepted!=json {return Err("The validation alerts changed. Enter the value again.".into());}
        wb.record_value(sheet,row,col,text,author,stamp)
    }))
}

/// # Safety
/// The input buffer must contain len readable bytes of UTF-8.
/// An empty confirmation requests a preview. Confirmations are the exact
/// JSON returned by that preview. Never infer consent from a count.
#[no_mangle]
pub unsafe extern "C" fn wb_group_decision(row:u32,col:u32,ptr:*const u8,len:usize)->i32 {
    count_or_error(WB.with(|w|{
        let (accepted,rest)=input(ptr,len).split_once('\n').ok_or("Missing confirmation.")?;
        let (ids,text)=rest.split_once('\n').ok_or("Missing worksheet selection.")?;
        let sheets=selected_sheets(ids)?;
        let mut wb=w.borrow_mut();
        sync_now(&mut wb);
        let alerts=wb.group_advice(&sheets,row,col,text)?;
        let json=entry_alerts(&alerts);
        if accepted.is_empty() {
            out(json.into_bytes());
            return Ok(alerts.len());
        }
        if accepted!=json {return Err("The validation alerts changed. Enter the value again.".into());}
        wb.commit_group(&sheets,row,col,text,&alerts)
    }))
}

/// Enter the same text in the same cell of the selected worksheets.
/// # Safety
/// The input buffer must contain len readable bytes of UTF-8.
#[no_mangle]
pub unsafe extern "C" fn wb_set_group(row:u32,col:u32,ptr:*const u8,len:usize)->i32 {
    let payload=input(ptr,len);
    count_or_error(WB.with(|w|{
        let (ids,text)=payload.split_once('\n').ok_or("Missing worksheet selection.")?;
        let sheets=selected_sheets(ids)?;
        let mut wb=w.borrow_mut();
        sync_now(&mut wb);
        wb.set_group_input(&sheets,row,col,text)
    }))
}

/// Enters a value present in a live local validity list.
/// # Safety
/// The input buffer must contain len readable bytes of UTF-8.
#[no_mangle]
pub unsafe extern "C" fn wb_set_in_range_list(sheet: u32, row: u32, col: u32,
    source: u32, r1: u32, c1: u32, r2: u32, c2: u32, allow_empty: u32, ptr: *const u8, len: usize,
) -> i32 {
    let text = input(ptr, len);
    count_or_error(WB.with(|w| {
        let mut wb = w.borrow_mut();
        sync_now(&mut wb);
        wb.set_input_in_range_list(sheet as u16, row, col, text, area(source, r1, c1, r2, c2), allow_empty != 0)
    }))
}

/// Checks proposed input against an absolute range list without storing it.
/// # Safety
/// The input buffer must contain len readable bytes of UTF-8.
#[no_mangle]
pub unsafe extern "C" fn wb_check_range_input(sheet: u32, row: u32, col: u32,
    source: u32, r1: u32, c1: u32, r2: u32, c2: u32, allow_empty: u32, ptr: *const u8, len: usize,
) -> i32 {
    count_or_error(WB.with(|w| {
        let mut wb = w.borrow_mut();
        sync_now(&mut wb);
        wb.check_input_in_range_list(sheet as u16, row, col, input(ptr, len), area(source, r1, c1, r2, c2),
            allow_empty != 0)?;
        Ok(0)
    }))
}

/// Checks the values of target cells against an absolute range list.
/// # Safety
/// The UTF-8 buffer contains one comma-separated row and column per line.
#[no_mangle]
pub unsafe extern "C" fn wb_check_range_members(
    sheet: u32, source: u32, r1: u32, c1: u32, r2: u32, c2: u32, ptr: *const u8, len: usize,
) -> i32 {
    count_or_error(WB.with(|w| {
        let targets = list_targets(input(ptr, len))?;
        out(w.borrow().check_range_list_members(sheet as u16, area(source, r1, c1, r2, c2), &targets)?);
        Ok(1)
    }))
}

/// Returns usable validation list choices as display labels and editable values.
#[no_mangle]
pub extern "C" fn wb_range_list_choices(sheet: u32, source: u32, r1: u32, c1: u32, r2: u32, c2: u32) -> i32 {
    list_suggestions(sheet, area(source, r1, c1, r2, c2), "", 500)
}

/// Search the full live range on demand. One extra match tells the picker
/// when to ask for a narrower search, without building a million options.
///
/// # Safety
/// The query must be a readable UTF-8 buffer of len bytes.
#[no_mangle]
pub unsafe extern "C" fn wb_range_list_search(sheet: u32, source: u32, r1: u32, c1: u32,
    r2: u32, c2: u32, ptr: *const u8, len: usize) -> i32
{
    list_suggestions(sheet, area(source, r1, c1, r2, c2), input(ptr, len), 10_001)
}

fn list_suggestions(sheet: u32, source: Area, term: &str, limit: usize) -> i32 {
    count_or_error(WB.with(|w| {
        let choices = w.borrow().range_list_choices(sheet as u16, source, term, limit)?;
        let mut text = String::from("[");
        for (index, (input, label)) in choices.iter().enumerate() {
            if index > 0 { text.push(','); }
            text.push('[');
            json_string(input, &mut text);
            text.push(',');
            json_string(label, &mut text);
            text.push(']');
        }
        text.push(']');
        out(text.into_bytes());
        Ok(1)
    }))
}

fn list_targets(text: &str) -> Result<Vec<(u32, u32)>, String> {
    let targets: Option<Vec<_>> = text.lines().map(|line| {
        let (row, col) = line.split_once(',')?;
        Some((row.parse().ok()?, col.parse().ok()?))
    }).collect();
    targets.ok_or_else(|| "Invalid target cells for the list.".into())
}

/// Checks proposed input against a list of fixed entries without storing it.
/// # Safety
/// The UTF-8 buffer contains the input and each allowed value separated by NUL characters.
#[no_mangle]
pub unsafe extern "C" fn wb_check_literal_input(
    sheet: u32, row: u32, col: u32, allow_empty: u32, ptr: *const u8, len: usize,
) -> i32 {
    count_or_error(WB.with(|w| {
        let (text, entries) = input(ptr, len).split_once('\0').ok_or("The validation list is missing.")?;
        w.borrow().check_input_in_literal_list(sheet as u16, row, col, text, entries, allow_empty != 0)?;
        Ok(0)
    }))
}

/// Checks the values of target cells against fixed list entries.
/// # Safety
/// The UTF-8 buffer contains target coordinates, two NUL characters and NUL-separated entries.
#[no_mangle]
pub unsafe extern "C" fn wb_check_literal_members(sheet: u32, ptr: *const u8, len: usize) -> i32 {
    count_or_error(WB.with(|w| {
        let (targets, entries) = input(ptr, len).split_once("\0\0").ok_or("The validation list is missing.")?;
        out(w.borrow().check_literal_list_members(sheet as u16, entries, &list_targets(targets)?)?);
        Ok(1)
    }))
}

/// Checks a numeric edit against two local cell addresses or literal bounds.
/// # Safety
/// The buffer contains UTF-8 in lower-bound-newline-upper-bound-newline-input order.
#[no_mangle]
pub unsafe extern "C" fn wb_set_in_numeric_bounds(
    sheet: u32, row: u32, col: u32, whole: u32, allow_empty: u32, ptr: *const u8, len: usize,
) -> i32 {
    check_numeric_edit(sheet, row, col, whole, allow_empty, input(ptr, len), NumericValidationComparison::Between, true)
}

/// Tests a proposed numeric edit for an advisory validation alert, without storing it.
/// # Safety
/// The buffer contains lower-bound-newline-upper-bound-newline-input in UTF-8.
#[no_mangle]
pub unsafe extern "C" fn wb_check_numeric_bounds(
    sheet: u32, row: u32, col: u32, whole: u32, allow_empty: u32, ptr: *const u8, len: usize,
) -> i32 {
    check_numeric_edit(sheet, row, col, whole, allow_empty, input(ptr, len), NumericValidationComparison::Between, false)
}

/// Validates and applies a numeric entry with one or two operands.
/// # Safety
/// The buffer contains first operand, second operand, and the input on separate lines.
#[no_mangle]
pub unsafe extern "C" fn wb_set_in_numeric_comparison(sheet: u32, row: u32, col: u32, whole: u32, allow_empty: u32,
    comparison: u32, ptr: *const u8, len: usize,
) -> i32 {
    let Some(comparison) = NumericValidationComparison::from_index(comparison) else {
        return count_or_error(Err("Invalid numeric validation comparison.".into()));
    };
    check_numeric_edit(sheet, row, col, whole, allow_empty, input(ptr, len), comparison, true)
}

/// Checks a numeric comparison for an advisory alert without applying the entry.
/// # Safety
/// The buffer contains first operand, second operand, and the input on separate lines.
#[no_mangle]
pub unsafe extern "C" fn wb_check_numeric_comparison(sheet: u32, row: u32, col: u32, whole: u32, allow_empty: u32,
    comparison: u32, ptr: *const u8, len: usize,
) -> i32 {
    let Some(comparison) = NumericValidationComparison::from_index(comparison) else {
        return count_or_error(Err("Invalid numeric validation comparison.".into()));
    };
    check_numeric_edit(sheet, row, col, whole, allow_empty, input(ptr, len), comparison, false)
}

fn check_numeric_edit(sheet: u32, row: u32, col: u32, whole: u32, allow_empty: u32, data: &str,
    comparison: NumericValidationComparison, apply: bool,
) -> i32 {
    count_or_error(WB.with(|w| {
        let mut fields = data.splitn(3, '\n');
        let lower = fields.next().ok_or("The lower bound is missing.")?;
        let upper = fields.next().ok_or("The upper bound is missing.")?;
        let text = fields.next().ok_or("The edited value is missing.")?;
        let mut wb = w.borrow_mut();
        wb.check_input_in_numeric_bounds(sheet as u16, row, col, text, lower, upper, whole != 0, allow_empty != 0, comparison)?;
        if apply {
            sync_now(&mut wb);
            wb.set_input(sheet as u16, row, col, text)
        } else {
            Ok(0)
        }
    }))
}

/// Inserts a native pivot with typed report data in the open workbook.
/// # Safety
/// The UTF-8 buffer holds the title and three field names separated by NUL,
/// then optional total settings separated by NUL and the typed report rows.
#[no_mangle]
pub unsafe extern "C" fn wb_insert_pivot(
    source_sheet: u32, r1: u32, c1: u32, r2: u32, c2: u32,
    target_sheet: u32, first_row: u32, first_col: u32, last_row: u32, last_col: u32,
    method: u32, ptr: *const u8, len: usize,
) -> i32 {
    let parts: Vec<_> = input(ptr, len).splitn(5, '\0').collect();
    let [name, row, column, value, tail] = parts.as_slice() else {
        return count_or_error(Err("The new pivot needs three fields and its report.".into()));
    };
    let (totals, report) = tail.split_once('\0').unwrap_or(("none", tail));
    let totals = match workbook::PivotGrandTotals::parse(totals) {
        Ok(totals) => totals,
        Err(reason) => return count_or_error(Err(reason)),
    };
    count_or_error(ORIGINAL.with(|original| {
        let original = original.borrow();
        let source = area(source_sheet, r1, c1, r2, c2);
        let destination = area(target_sheet, first_row, first_col, last_row, last_col);
        WB.with(|w| {
            let mut wb = w.borrow_mut();
            sync_now(&mut wb);
            ods::insert_pivot(original.as_ref(), &mut wb, name, source, destination, [row, column, value], method, totals, report)
        })
    }))
}

/// Change all measure fields and their orientation as a single pivot edit.
/// # Safety
/// The input is a NUL-separated name, method/field pairs, and typed report.
#[no_mangle]
pub unsafe extern "C" fn wb_pivot_measures(source:u32,r1:u32,c1:u32,r2:u32,c2:u32,
    sheet:u32,row:u32,col:u32,old_r2:u32,old_c2:u32,new_r2:u32,new_c2:u32,across:u32,
    ptr:*const u8,len:usize) -> i32 {
    count_or_error(ORIGINAL.with(|original| WB.with(|w| {
        let mut wb=w.borrow_mut();
        let mut parts=input(ptr,len).split('\0');
        let name=parts.next().ok_or("Missing pivot name.")?;
        let data=parts.next_back().ok_or("Missing pivot results.")?;
        let mut measures=Vec::new();
        let mut page=None;
        let mut subtotals=None;
        let mut sorting=None;
        let mut totals=None;
        let mut bases=Vec::new();
        let mut members=Vec::new();
        let mut views=Vec::new();
        let mut axes=None;
        let mut position=None;
        while let Some(method)=parts.next() {
            if method=="reference-items" {
                for _ in &views {
                    let kind=match parts.next(){
                        Some("previous")=>"previous", Some("next")=>"next", Some("named")=>"named",
                        _=>return Err("Choose a comparison item.".into()),
                    };
                    let label=parts.next().ok_or("Missing comparison label.")?;
                    members.push((kind,label.to_owned()));
                }
                continue;
            }
            if method=="reference-fields" {
                for _ in &views {
                    bases.push(parts.next().ok_or("Missing pivot reference field.")?);
                }
                continue;
            }
            if method=="views" {
                for choice in parts.next().ok_or("Missing result display.")?.split(',') {
                    let view=match choice {
                        ""=>"", "row-percentage"=>"row-percentage", "column-percentage"=>"column-percentage",
                        "total-percentage"=>"total-percentage", "index"=>"index",
                        "member-difference"=>"member-difference",
                        "member-percentage"=>"member-percentage",
                        "member-percentage-difference"=>"member-percentage-difference",
                        "running-total"=>"running-total",
                        _=>return Err("Unsupported pivot result display.".into()),
                    };
                    views.push(view);
                }
                continue;
            }
            if method=="axes" {
                if axes.is_some() {return Err("Choose a single pivot layout.".into());}
                let mut selections=[Vec::new(),Vec::new()];
                for fields in &mut selections {
                    let count=parts.next().and_then(|s|s.parse::<usize>().ok())
                        .filter(|n|(1..=formula::MAX_COL as usize).contains(n))
                        .ok_or("Choose at least one field per axis.")?;
                    for _ in 0..count {
                        fields.push(parts.next().ok_or("Missing category heading.")?);
                    }
                }
                axes=Some(selections);
                continue;
            }
            if method=="position" {
                position=Some(parts.next().and_then(|s|s.parse::<u16>().ok()).filter(|v|u32::from(*v)<=formula::MAX_COL)
                    .ok_or("Invalid pivot measure position.")?);
                continue;
            }
            if method=="totals" {
                totals=Some(workbook::PivotGrandTotals::parse(parts.next().ok_or("Missing total setting.")?)?);
                continue;
            }
            if method=="sorting" || method=="axis-sorting" {
                let mut read_slots = || parts.next().and_then(|s| s.parse::<usize>().ok())
                    .filter(|n| (1..=formula::MAX_COL as usize).contains(n))
                    .ok_or("Invalid number of pivot levels.");
                let (rows, cols) = if method=="axis-sorting" {
                    (read_slots()?,read_slots()?)
                } else { (2,2) };
                let mut order=vec![0i8;rows+cols];
                for field in &mut order {
                    *field=parts.next().and_then(|v|v.parse::<i8>().ok()).ok_or("Invalid pivot sort choice.")?;
                }
                sorting=Some((rows,order));
                continue;
            }
            if method=="subtotals" {
                let mut axis=||ods::subtotal_levels(parts.next().ok_or("Missing subtotal choice.")?);
                subtotals=Some([axis()?,axis()?]);
                continue;
            }
            if method=="page" {
                if page.is_some() {return Err("Choose one page field.".into());}
                let label=parts.next().ok_or("Missing page field.")?;
                let choice=parts.next().ok_or("Missing page item.")?;
                page=Some((label,(!choice.is_empty()).then_some(choice)));
                continue;
            }
            let function=method.parse::<u32>().map_err(|_|"Invalid aggregation.")?;
            let field=parts.next().ok_or("Missing measure heading.")?;
            measures.push((field,function));
        }
        if !views.is_empty() && views.len()!=measures.len() {
            return Err("Choose one result display per measure.".into());
        }
        sync_now(&mut wb);
        let mut base_keys=Vec::new();
        for (i,view) in views.iter().enumerate() {
            if view.starts_with("member-") && members.get(i).is_none_or(|(kind,label)|*kind=="named" && label.is_empty()) {
                return Err("Choose an item to compare with.".into());
            }
            if *view=="running-total" || view.starts_with("member-") {
                let field=bases.get(i).ok_or("Choose a reference category.")?;
                let column=ods::pivot_heading_column(&wb,area(source,r1,c1,r2,c2),field)
                    .ok_or("Choose a unique reference category.")?;
                base_keys.push(Some(workbook::cell_key(source as u16,r1,column)));
            } else {
                base_keys.push(None);
            }
        }
        let changed=ods::set_pivot_measures(original.borrow().as_ref(),&mut wb,name,
            area(source,r1,c1,r2,c2),area(sheet,row,col,old_r2,old_c2),area(sheet,row,col,new_r2,new_c2),
            &measures,across!=0,page,subtotals,sorting,axes,data)?;
        let updated=wb.resized_pivots.get_mut(name).expect("successful pivot update");
        updated.measure_position=position;
        updated.measure_members=members;
        updated.measure_bases=base_keys;
        updated.measure_views=views;
        if let Some(totals)=totals {
            let edit=wb.resized_pivots.get_mut(name).expect("successful pivot update");
            edit.totals=Some(totals);
            if let Some(created)=&mut edit.created {created.totals=totals;}
        }
        Ok(changed)
    })))
}

/// # Safety
/// The UTF-8 buffer holds a report name, pairs of page fields and selected
/// items, and the typed result block. NUL terminates each preceding field.
#[no_mangle]
pub unsafe extern "C" fn wb_pivot_pages(source:u32,r1:u32,c1:u32,r2:u32,c2:u32,sheet:u32,
    row:u32,col:u32,old_r2:u32,old_c2:u32,new_r2:u32,new_c2:u32,ptr:*const u8,len:usize)->i32 {
    count_or_error(ORIGINAL.with(|original|WB.with(|w|{
        if source>u16::MAX as u32 || sheet>u16::MAX as u32 {return Err("Invalid pivot sheet.".into());}
        let mut parts=input(ptr,len).split('\0');
        let name=parts.next().ok_or("Missing pivot name.")?;
        let data=parts.next_back().ok_or("Missing pivot results.")?;
        let mut filters=Vec::new();
        let mut heading = None;
        while let Some(field)=parts.next() {
            let item=parts.next().ok_or("Missing page selection.")?;
            // A heading has no source field. Only allow this optional
            // setting once, before any page field/value pairs.
            if field.is_empty() && filters.is_empty() && heading.is_none() {
                heading = Some(match item {
                    "show" => true,
                    "hide" => false,
                    _ => return Err("Invalid pivot filter heading.".into()),
                });
                continue;
            }
            if filters.len()>=formula::MAX_COL as usize {return Err("Too many page fields.".into());}
            filters.push((field,(!item.is_empty()).then_some(item)));
        }
        let mut wb=w.borrow_mut();
        sync_now(&mut wb);
        let changed=ods::set_pivot_pages(original.borrow().as_ref(),&mut wb,name,area(source,r1,c1,r2,c2),
            area(sheet,row,col,old_r2,old_c2),area(sheet,row,col,new_r2,new_c2),&filters,data)?;
        if heading.is_some() {
            wb.resized_pivots.get_mut(name).expect("successful pivot update").show_filter=heading;
        }
        Ok(changed)
    })))
}

/// # Safety
/// The UTF-8 buffer contains the pivot name, grouped filter and typed result,
/// separated by NULs. Column indexes in the filter are worksheet indexes.
#[no_mangle]
pub unsafe extern "C" fn wb_pivot_source_filter(source:u32,r1:u32,c1:u32,r2:u32,c2:u32,sheet:u32,
    row:u32,col:u32,old_r2:u32,old_c2:u32,new_r2:u32,new_c2:u32,ptr:*const u8,len:usize)->i32 {
    count_or_error(ORIGINAL.with(|original|WB.with(|w|{
        let mut parts=input(ptr,len).splitn(3,'\0');
        let name=parts.next().ok_or("Missing pivot name.")?;
        let wire=parts.next().ok_or("Missing pivot criteria.")?;
        let data=parts.next().ok_or("Missing pivot results.")?;
        let mut wb=w.borrow_mut();
        if source as usize>=wb.sheets.len() || sheet as usize>=wb.sheets.len() ||
            r1>=r2 || c1>c2 || c2>=formula::MAX_COL || r2>=formula::MAX_ROW {
            return Err("Invalid pivot source.".into());
        }
        let (clauses,join)=if wire.is_empty() {(Vec::new(),FilterJoin::All)} else {
            let (clauses,join)=filter_rules(wire,2,false)?;
            workbook::FilterCriteria::validate(c1,c2,&clauses)?;
            if clauses.iter().any(|c| !c.has_criterion() || c.operator==FilterOperator::Contains) {
                return Err("Choose a supported pivot filter and value.".into());
            }
            (clauses,join)
        };
        sync_now(&mut wb);
        let count=ods::update_pivot(original.borrow().as_ref(),&mut wb,name,area(sheet,row,col,old_r2,old_c2),
            area(sheet,row,col,new_r2,new_c2),data,None,None)?;
        let criteria=workbook::FilterCriteria{name:String::new(),first_col:c1,last_col:c2,clauses,join};
        wb.resized_pivots.get_mut(name).expect("successful pivot update").source_filter=Some((source as u16,criteria));
        Ok(count)
    })))
}

/// # Safety
/// The input is the report name, heading, item/mode pairs and result grid
/// as a readable UTF-8 buffer of len bytes with NUL delimiters.
#[no_mangle]
pub unsafe extern "C" fn wb_pivot_members(source:u32,r1:u32,c1:u32,r2:u32,c2:u32,sheet:u32,
    row:u32,col:u32,old_r2:u32,old_c2:u32,new_r2:u32,new_c2:u32,ptr:*const u8,len:usize)->i32 {
    count_or_error(ORIGINAL.with(|original|WB.with(|w|{
        let mut fields=input(ptr,len).split('\0');
        let name=fields.next().ok_or("Choose a pivot.")?;
        let field=fields.next().ok_or("Choose a category.")?;
        let data=fields.next_back().ok_or("Missing report values.")?;
        let mut wb=w.borrow_mut();
        if source as usize>=wb.sheets.len() || sheet as usize>=wb.sheets.len() ||
            r1>=r2 || r2>=formula::MAX_ROW || c1>c2 || c2>=formula::MAX_COL {
            return Err("Invalid source for pivot items.".into());
        }
        sync_now(&mut wb);
        let column=ods::pivot_heading_column(&wb,area(source,r1,c1,r2,c2),field)
            .ok_or("The category needs a unique source heading.")?;
        let key=workbook::cell_key(source as u16,r1,column);
        // Three leading fields distinguish the settings from a legacy list of pairs.
        let mut limit=None;
        if fields.clone().count()%2==1 {
            let mode=fields.next().ok_or("Missing limit mode.")?;
            let n=fields.next().ok_or("Missing item count.")?;
            let measure=fields.next().ok_or("Missing ranking measure.")?;
            if !mode.is_empty() {
                let highest=match mode {"from-top"=>true,"from-bottom"=>false,_=>return Err("Invalid ranking mode.".into())};
                let count=n.parse::<u32>().ok().filter(|v|*v>0 && *v<=formula::MAX_ROW)
                    .ok_or("Choose a positive item count.")?;
                let col=ods::pivot_heading_column(&wb,area(source,r1,c1,r2,c2),measure)
                    .ok_or("Choose a ranking measure with a unique source heading.")?;
                limit=Some(workbook::PivotLimit{highest,count,measure:workbook::cell_key(source as u16,r1,col)});
            }
        }
        let mut items=Vec::new();
        let mut seen=std::collections::HashSet::new();
        while let Some(label)=fields.next(){
            if !seen.insert(label) {return Err("Duplicate pivot item.".into());}
            let mode=match fields.next(){
                Some("hidden")=>"hidden",
                Some("collapsed")=>"collapsed",
                Some("visible")=>"visible",
                _=>return Err("Invalid pivot item state.".into()),
            };
            items.push((label.to_owned(),mode));
        }
        if items.is_empty() || items.iter().all(|(_,mode)|*mode=="hidden") {
            return Err("Keep at least one item visible.".into());
        }
        let changed=ods::update_pivot(original.borrow().as_ref(),&mut wb,name,area(sheet,row,col,old_r2,old_c2),
            area(sheet,row,col,new_r2,new_c2),data,None,None)?;
        let edits=&mut wb.resized_pivots.get_mut(name).expect("successful pivot update").member_edits;
        edits.retain(|(old,_,_)|*old!=key);
        edits.push((key,items,limit));
        Ok(changed)
    })))
}

/// # Safety
/// The input contains a pivot name, NUL, then a typed result grid.
#[no_mangle]
pub unsafe extern "C" fn wb_pivot_last_row(source:u32,r1:u32,c1:u32,r2:u32,c2:u32,sheet:u32,
    row:u32,col:u32,old_r2:u32,old_c2:u32,new_r2:u32,new_c2:u32,ptr:*const u8,len:usize)->i32 {
    count_or_error(ORIGINAL.with(|original|WB.with(|w|{
        let (name,data)=input(ptr,len).split_once('\0').ok_or("Missing pivot results.")?;
        let mut wb=w.borrow_mut();
        if source as usize>=wb.sheets.len() || sheet as usize>=wb.sheets.len() ||
            r1>=r2 || r2>=formula::MAX_ROW || c1>c2 || c2>=formula::MAX_COL {
            return Err("Choose a valid last source row.".into());
        }
        let input=area(source,r1,c1,r2,c2);
        let footprint=area(sheet,row,col,old_r2.max(new_r2),old_c2.max(new_c2));
        if source==sheet && input.r1<=footprint.r2 && input.r2>=row && c1<=footprint.c2 && c2>=col {
            return Err("The report would overlap its source.".into());
        }
        sync_now(&mut wb);
        let changed=ods::update_pivot(original.borrow().as_ref(),&mut wb,name,area(sheet,row,col,old_r2,old_c2),
            area(sheet,row,col,new_r2,new_c2),data,None,None)?;
        let edit=wb.resized_pivots.get_mut(name).expect("successful pivot update");
        edit.source_override=Some(input);
        if let Some(created)=&mut edit.created {created.source=input;}
        Ok(changed)
    })))
}

/// Resize and refresh an existing native pivot from tab-separated typed results.
/// # Safety
/// The input buffer must contain len readable UTF-8 bytes in name-newline-results order.
#[no_mangle]
pub unsafe extern "C" fn wb_resize_pivot(sheet: u32, row: u32, col: u32, old_r2: u32, old_c2: u32,
    new_r2: u32, new_c2: u32, ptr: *const u8, len: usize,
) -> i32 {
    update_pivot_results(area(sheet, row, col, old_r2, old_c2), area(sheet, row, col, new_r2, new_c2), input(ptr, len), None, None)
}

/// Change the aggregation and update the cached report of a native two-axis pivot.
/// # Safety
/// The buffer contains UTF-8 in name-newline-results order.
#[no_mangle]
pub unsafe extern "C" fn wb_pivot_aggregate(sheet: u32, row: u32, col: u32, old_r2: u32, old_c2: u32,
    new_r2: u32, new_c2: u32, method: u32, ptr: *const u8, len: usize,
) -> i32 {
    update_pivot_results(area(sheet, row, col, old_r2, old_c2), area(sheet, row, col, new_r2, new_c2), input(ptr, len), Some(method), None)
}

/// Exchanges the axes of a saved pivot and replaces its cached report.
/// # Safety
/// The buffer contains UTF-8 in name-newline-results order.
#[no_mangle]
pub unsafe extern "C" fn wb_pivot_axes(sheet: u32, row: u32, col: u32, old_r2: u32, old_c2: u32,
    new_r2: u32, new_c2: u32, method: u32, swapped_axes: u32, ptr: *const u8, len: usize,
) -> i32 {
    update_pivot_results(area(sheet, row, col, old_r2, old_c2), area(sheet, row, col, new_r2, new_c2),
        input(ptr, len), Some(method), Some(ods::PivotLayout::OriginalAxes { swapped: swapped_axes != 0, value: None }))
}

/// Change the single data field and replace the results of a native two-axis pivot.
/// # Safety
/// The input contains the value field name, pivot name and tab-separated typed results.
#[no_mangle]
pub unsafe extern "C" fn wb_pivot_value_field(sheet: u32, row: u32, col: u32, old_r2: u32, old_c2: u32,
    new_r2: u32, new_c2: u32, method: u32, swapped_axes: u32, ptr: *const u8, len: usize,
) -> i32 {
    let Some((value_field, report)) = input(ptr, len).split_once('\n') else {
        return count_or_error(Err("The new pivot value field is missing.".into()));
    };
    update_pivot_results(area(sheet, row, col, old_r2, old_c2), area(sheet, row, col, new_r2, new_c2),
        report, Some(method), Some(ods::PivotLayout::OriginalAxes { swapped: swapped_axes != 0, value: Some(value_field) }))
}

/// Assign the primary and optional second axis fields of a native two-axis pivot.
/// # Safety
/// The buffer contains five NUL-terminated headings followed by the name and typed report.
#[no_mangle]
pub unsafe extern "C" fn wb_pivot_secondary_fields(sheet: u32, row: u32, col: u32, old_r2: u32, old_c2: u32,
    new_r2: u32, new_c2: u32, method: u32, ptr: *const u8, len: usize,
) -> i32 {
    let parts = input(ptr, len).splitn(6, '\0').collect::<Vec<_>>();
    let [row_field, column_field, value_field, second_row, second_column, report] = parts.as_slice() else {
        return count_or_error(Err("The pivot layout is missing its fields or report.".into()));
    };
    let extra = [*second_row, *second_column].map(|field| (!field.is_empty()).then_some(field));
    update_pivot_results(area(sheet, row, col, old_r2, old_c2), area(sheet, row, col, new_r2, new_c2),
        report, Some(method), Some(ods::PivotLayout::Secondary { fields: [row_field, column_field, value_field], extra }))
}

/// Assign the row, column and data fields of a native two-axis pivot and replace its report.
/// # Safety
/// The buffer contains three NUL-terminated headings followed by the name and typed report.
#[no_mangle]
pub unsafe extern "C" fn wb_pivot_layout(sheet: u32, row: u32, col: u32, old_r2: u32, old_c2: u32,
    new_r2: u32, new_c2: u32, method: u32, ptr: *const u8, len: usize,
) -> i32 {
    let mut parts = input(ptr, len).splitn(4, '\0');
    let (Some(row_field), Some(column_field), Some(value_field), Some(report)) =
        (parts.next(), parts.next(), parts.next(), parts.next()) else {
        return count_or_error(Err("The pivot layout is incomplete.".into()));
    };
    update_pivot_results(area(sheet, row, col, old_r2, old_c2), area(sheet, row, col, new_r2, new_c2),
        report, Some(method), Some(ods::PivotLayout::Assigned([row_field, column_field, value_field])))
}

/// Configure a pivot page field and update its report.
/// # Safety
/// The UTF-8 buffer contains NUL-terminated row, column, value and page headings and the selected text,
/// then the pivot name and typed report. An empty page heading removes the field. An empty selection is All.
#[no_mangle]
pub unsafe extern "C" fn wb_pivot_page(sheet: u32, row: u32, col: u32, old_r2: u32, old_c2: u32,
    new_r2: u32, new_c2: u32, method: u32, ptr: *const u8, len: usize,
) -> i32 {
    let mut parts = input(ptr, len).splitn(6, '\0');
    let (Some(row_field), Some(column_field), Some(value_field), Some(name), Some(selected), Some(report)) =
        (parts.next(), parts.next(), parts.next(), parts.next(), parts.next(), parts.next()) else {
        return count_or_error(Err("The pivot page selection is incomplete.".into()));
    };
    let fields = [row_field, column_field, value_field];
    let name = (!name.is_empty()).then_some(name);
    let selected = (!selected.is_empty()).then_some(selected);
    update_pivot_results(area(sheet, row, col, old_r2, old_c2), area(sheet, row, col, new_r2, new_c2),
        report, Some(method), Some(ods::PivotLayout::Page { fields, name, selected }))
}

fn update_pivot_results(old: Area, new: Area, input: &str, method: Option<u32>, layout: Option<ods::PivotLayout<'_>>) -> i32 {
    let Some((name, results)) = input.split_once('\n') else {
        return count_or_error(Err("Invalid pivot results.".into()));
    };
    count_or_error(ORIGINAL.with(|original| {
        let original = original.borrow();
        WB.with(|w| {
            let mut wb = w.borrow_mut();
            sync_now(&mut wb);
            // A NUL-delimited optional total setting precedes the typed
            // report. All previous callers still send just the report.
            let (totals,results) = if let Some(payload) = results.strip_prefix('\0') {
                let (label,rows) = payload.split_once('\0').ok_or("Incomplete pivot total setting.")?;
                (Some(workbook::PivotGrandTotals::parse(label)?),rows)
            } else { (None,results) };
            let count = ods::update_pivot(original.as_ref(), &mut wb, name, old, new, results, method, layout)?;
            // The existing pivot edit already recorded its entire previous
            // definition. Keep totals and the changed cells in that same step.
            if let Some(totals) = totals {
                let edit = wb.resized_pivots.get_mut(name).expect("successful pivot update");
                edit.totals = Some(totals);
                if let Some(created) = &mut edit.created { created.totals = totals; }
            }
            Ok(count)
        })
    }))
}

/// Pastes tab-separated text with its top-left corner at the given cell.
/// # Safety
/// `ptr` must point to `len` readable bytes.
#[no_mangle]
pub unsafe extern "C" fn wb_paste(sheet: u32, row: u32, col: u32, ptr: *const u8, len: usize) -> i32 {
    paste_text(sheet,row,col,input(ptr,len).trim_end_matches(['\r','\n']))
}

/// Record a tab-separated text paste after browser validation.
/// # Safety
/// The input is len readable UTF-8 bytes of author, time and text.
#[no_mangle]
pub unsafe extern "C" fn wb_record_paste(sheet:u32,row:u32,col:u32,through:u32,ptr:*const u8,len:usize)->i32 {
    let mut parts=input(ptr,len).splitn(3,'\0');
    let (Some(author),Some(stamp),Some(text))=(parts.next(),parts.next(),parts.next()) else {
        return count_or_error(Err("Missing recording details.".into()));
    };
    count_or_error(WB.with(|w|{
        let mut wb=w.borrow_mut();
        sync_now(&mut wb);
        wb.record_paste(sheet as u16,row,col,through.checked_sub(1),text,author,stamp)
    }))
}

/// Exact rectangular input, including an empty final row after skipping fields.
/// # Safety
/// The input buffer contains len bytes of UTF-8 text.
#[no_mangle]
pub unsafe extern "C" fn wb_paste_exact(sheet:u32,row:u32,col:u32,ptr:*const u8,len:usize)->i32 {
    paste_text(sheet,row,col,input(ptr,len))
}

fn paste_text(sheet:u32,row:u32,col:u32,text:&str)->i32 {
    count_or_error(WB.with(|w| {
        let mut wb = w.borrow_mut();
        sync_now(&mut wb);
        if !wb.native_arrays.is_empty() || wb.sheets.get(sheet as usize).is_some_and(|s|s.protected) {
            for (offset, line) in text.split('\n').enumerate() {
                let r = row.saturating_add(offset as u32);
                if r >= formula::MAX_ROW || col >= formula::MAX_COL {
                    continue;
                }
                let end = col.saturating_add(line.matches('\t').count() as u32).min(formula::MAX_COL - 1);
                wb.check_input_range(Area { sheet: sheet as u16, r1: r, r2: r, c1: col, c2: end })?;
                wb.check_array_edit(Area { sheet: sheet as u16, r1: r, r2: r, c1: col, c2: end })?;
            }
        }
        let mut result = Ok(());
        'lines: for (i, line) in text.split('\n').enumerate() {
            for (k, field) in line.trim_end_matches('\r').split('\t').enumerate() {
                let (r, c) = (row.saturating_add(i as u32), col.saturating_add(k as u32));
                if r >= formula::MAX_ROW || c >= formula::MAX_COL {
                    continue;
                }
                result = wb.set_deferred(sheet as u16, r, c, field);
                if result.is_err() {
                    break 'lines;
                }
            }
        }
        let n = wb.finish_edit();
        result.map(|_| n)
    }))
}

/// Clear a selection while retaining the earlier contents for review.
/// # Safety
/// The caller supplies len readable UTF-8 bytes containing author and date.
#[no_mangle]
pub unsafe extern "C" fn wb_record_clear(sheet:u32,r1:u32,c1:u32,r2:u32,c2:u32,ptr:*const u8,len:usize)->i32 {
    let fields=input(ptr,len);
    let Some((author,stamp))=fields.split_once('\0') else {return count_or_error(Err("Missing recording details.".into()))};
    count_or_error(WB.with(|w|{
        let mut wb=w.borrow_mut();
        sync_now(&mut wb);
        wb.record_clear(area(sheet,r1,c1,r2,c2),author,stamp)
    }))
}

#[no_mangle]
pub extern "C" fn wb_clear(sheet: u32, r1: u32, c1: u32, r2: u32, c2: u32) -> i32 {
    count_or_error(WB.with(|w| {
        let mut wb = w.borrow_mut();
        sync_now(&mut wb);
        wb.clear_range(area(sheet, r1, c1, r2, c2))
    }))
}

/// Search the selected rectangle. Option bits select case, whole cell,
/// literal text only or calculated values (1, 2, 4 and 8 respectively).
/// # Safety
/// The input buffer must contain len readable bytes of UTF-8.
#[no_mangle]
pub unsafe extern "C" fn wb_find(sheet:u32, r1:u32, c1:u32, r2:u32, c2:u32, options:u32, ptr:*const u8, len:usize) -> i32 {
    count_or_error(WB.with(|w| {
        let found = w.borrow().find_cells(area(sheet,r1,c1,r2,c2),input(ptr,len),options)?;
        let mut text = String::from("[");
        for (i,(row,col)) in found.iter().enumerate() {
            if i > 0 { text.push(','); }
            text.push_str(&format!("[{row},{col}]"));
        }
        text.push(']');
        out(text.into_bytes());
        Ok(found.len())
    }))
}

/// A NUL separates the search term from the literal replacement.
/// # Safety
/// The input buffer must contain len readable bytes of UTF-8.
#[no_mangle]
pub unsafe extern "C" fn wb_replace_text(sheet:u32, r1:u32, c1:u32, r2:u32, c2:u32, options:u32, ptr:*const u8, len:usize) -> i32 {
    count_or_error(WB.with(|w| {
        let (needle, value) = input(ptr,len).split_once('\0').ok_or("Missing replacement.")?;
        let mut wb = w.borrow_mut();
        sync_now(&mut wb);
        wb.replace_text(area(sheet,r1,c1,r2,c2),needle,value,options)
    }))
}

/// Return the literal changes, or test criteria against a copy with every
/// replacement and dependent result already calculated.
/// # Safety
/// Input is UTF-8 search text, replacement and optional validation payload
/// separated by NUL characters.
#[no_mangle]
pub unsafe extern "C" fn wb_replacement_preview(sheet:u32,r1:u32,c1:u32,r2:u32,c2:u32,options:u32,
    ptr:*const u8,len:usize)->i32 {
    if sheet>u16::MAX as u32 { return count_or_error(Err("Invalid worksheet.".into())); }
    let a=area(sheet,r1,c1,r2,c2);
    let mut parts=input(ptr,len).splitn(3,'\0');
    let needle=parts.next().unwrap_or_default();
    let Some(value)=parts.next() else {return count_or_error(Err("Missing replacement.".into()));};
    if let Some(data)=parts.next() {
        return check_paste_inputs(sheet,r1,c1,None,data,Some(Proposal::Replace(a,needle,value,options)));
    }
    count_or_error(WB.with(|w|{
        let updates=w.borrow().replacement_updates(a,needle,value,options)?;
        text_preview(&updates)
    }))
}

fn text_preview(updates:&[(u32,u32,String)]) -> Result<usize,String> {
    let mut data=String::from("[");
    for (i,(r,c,text)) in updates.iter().enumerate() {
        if i>0 {data.push(',');}
        data.push_str(&format!("[{r},{c},"));
        json_string(text,&mut data);
        data.push(']');
        if data.len()>16<<20 {return Err("Choose a smaller scope for validated replacements.".into());}
    }
    data.push(']');
    out(data.into_bytes());
    Ok(updates.len())
}

/// Prepare literal case changes, or validate the complete proposed edit.
/// # Safety
/// The optional validation data must be len readable UTF-8 bytes.
#[no_mangle]
pub unsafe extern "C" fn wb_case_preview(sheet:u32,r1:u32,c1:u32,r2:u32,c2:u32,mode:u32,
    ptr:*const u8,len:usize)->i32 {
    let target=area(sheet,r1,c1,r2,c2);
    if len>0 {
        return check_paste_inputs(sheet,r1,c1,None,input(ptr,len),Some(Proposal::Case(target,mode)));
    }
    count_or_error(WB.with(|w|text_preview(&w.borrow().case_updates(target,mode)?)))
}

#[no_mangle]
pub extern "C" fn wb_change_case(sheet:u32,r1:u32,c1:u32,r2:u32,c2:u32,mode:u32)->i32 {
    count_or_error(WB.with(|w|{
        let mut wb=w.borrow_mut();
        sync_now(&mut wb);
        wb.change_case(area(sheet,r1,c1,r2,c2),mode)
    }))
}

/// Calculate a candidate only. Applying it is a normal, validated edit.
/// Apply the approved literal changes from the restricted macro preview.
/// # Safety
/// The buffer is a UTF-8 sequence of tab-delimited literal changes.
#[no_mangle]
pub unsafe extern "C" fn wb_literals(sheet:u32,ptr:*const u8,len:usize)->i32 {
    count_or_error(WB.with(|wb|{
        let index=u16::try_from(sheet).map_err(|_|"Invalid sheet.")?;
        wb.borrow_mut().apply_literals(index,input(ptr,len))
    }))
}

/// Refresh one explicit, user-selected local range. No URL resolver.
/// # Safety
/// The input buffer contains a UTF-8 range name, a zero byte and an ODS package.
#[no_mangle]
pub unsafe extern "C" fn wb_refresh_link(sheet:u32,r:u32,c:u32,height:u32,width:u32,ptr:*const u8,len:usize)->i32 {
    let bytes=if ptr.is_null(){&[][..]}else{std::slice::from_raw_parts(ptr,len)};
    count_or_error(WB.with(|wb|{
        let cut=bytes.iter().position(|b|*b==0).ok_or("Missing source range.")?;
        let name=std::str::from_utf8(&bytes[..cut]).map_err(|_|"Invalid range name.")?;
        if height==0 || width==0 || sheet>u16::MAX as u32 ||
            r.saturating_add(height)>formula::MAX_ROW || c.saturating_add(width)>formula::MAX_COL {
            return Err("Invalid area link.".into());
        }
        let source=ods::load(&bytes[cut+1..])?;
        if source.unsupported > 0 { return Err("The source contains unverified formulas. Nothing changed.".into()); }
        let area=ods::linked_source(&source.wb,name)?;
        wb.borrow_mut().refresh_link(Area {sheet:sheet as u16,r1:r,c1:c,r2:r+height-1,c2:c+width-1},&source.wb,area)
    }))
}

#[no_mangle]
pub extern "C" fn wb_review(index:u32,accept:u32)->i32 {
    count_or_error(WB.with(|wb|wb.borrow_mut().review_edit(index as usize,accept!=0)))
}

/// # Safety
/// The caller supplies comma-separated record indices as readable UTF-8.
#[no_mangle]
pub unsafe extern "C" fn wb_review_edits(accept:u32,ptr:*const u8,len:usize)->i32 {
    let indices=input(ptr,len).split(',').map(str::parse::<usize>).collect::<Result<Vec<_>,_>>();
    let Ok(indices)=indices else {return count_or_error(Err("Invalid review selection.".into()))};
    count_or_error(WB.with(|wb|match accept {
        0|1=>wb.borrow_mut().review_edits(&indices,accept==1),
        2=>wb.borrow_mut().reject_chains(&indices),
        _=>Err("Invalid review decision.".into()),
    }))
}

/// # Safety
/// The caller supplies a readable UTF-8 comment.
#[no_mangle]
pub unsafe extern "C" fn wb_change_comment(index:u32,ptr:*const u8,len:usize)->i32 {
    count_or_error(WB.with(|wb|wb.borrow_mut().set_change_comment(index as usize,input(ptr,len))))
}

/// # Safety
/// The caller supplies a readable author and timestamp separated by a NUL.
#[no_mangle]
pub unsafe extern "C" fn wb_record_link(index:u32,ptr:*const u8,len:usize)->i32 {
    let fields=input(ptr,len);
    let Some((author,stamp))=fields.split_once('\0') else {return count_or_error(Err("Missing review details.".into()))};
    count_or_error(WB.with(|wb|wb.borrow_mut().record_link(index as usize,author,stamp)))
}

/// # Safety
/// The name and comment are UTF-8 strings separated by one NUL.
#[no_mangle]
pub unsafe extern "C" fn wb_capture_scenario(sheet:u32,r1:u32,c1:u32,r2:u32,c2:u32,ptr:*const u8,len:usize) -> i32 {
    count_or_error(WB.with(|wb| {
        let sheet=u16::try_from(sheet).map_err(|_| "Invalid sheet.")?;
        let (name,comment)=input(ptr,len).split_once('\0').ok_or("Missing scenario label.")?;
        wb.borrow_mut().capture_scenario(workbook::Area{sheet,r1,c1,r2,c2},name,comment)
    }))
}

#[no_mangle]
pub extern "C" fn wb_scenario(sheet:u32, scenario:u32) -> i32 {
    count_or_error(WB.with(|wb| {
        let base=u16::try_from(sheet).map_err(|_| "Invalid sheet.")?;
        let index=u16::try_from(scenario).map_err(|_| "Invalid scenario.")?;
        wb.borrow_mut().switch_scenario(base,index)
    }))
}

#[no_mangle]
pub extern "C" fn wb_solve(sheet:u32,r:u32,c:u32,r1:u32,c1:u32,r2:u32,c2:u32,cr:u32,cc:u32,
    lo:i32,hi:i32,limit:f64,comparison:u32,minimize:u32)->i32 {
    count_or_error(WB.with(|wb|{
        let (values,result,actual)=wb.borrow().solve_integers(area(sheet,r,c,r,c),area(sheet,r1,c1,r2,c2),
            area(sheet,cr,cc,cr,cc),lo,hi,limit,comparison,minimize!=0)?;
        out(format!("{result}\t{actual}\t{}",values.iter().map(i32::to_string).collect::<Vec<_>>().join("\t")).into_bytes());
        Ok(1)
    }))
}

/// # Safety
/// Input contains len bytes of tab-separated TABLE formulas.
#[no_mangle]
pub unsafe extern "C" fn wb_table_preview(sheet:u32,row:u32,col:u32,ptr:*const u8,len:usize)->i32{
    count_or_error(WB.with(|w|{
        let values=w.borrow().preview_table(sheet as u16,row,col,input(ptr,len))?;
        out(format!("{values:?}").into_bytes());
        Ok(values.len())
    }))
}

#[no_mangle]
pub extern "C" fn wb_goal_seek(sheet: u32, r: u32, c: u32, vr: u32, vc: u32, target: f64) -> i32 {
    count_or_error(WB.with(|w| {
        let (x, result) = w.borrow().goal_seek(area(sheet, r, c, r, c), area(sheet, vr, vc, vr, vc), target)?;
        out(format!("{x}\t{result}").into_bytes());
        Ok(1)
    }))
}

#[no_mangle]
pub extern "C" fn wb_sum_proposal(sheet: u32, r1: u32, c1: u32, r2: u32, c2: u32) -> i32 {
    count_or_error(WB.with(|w| {
        let (row, col, text) = w.borrow().sum_proposal(area(sheet, r1, c1, r2, c2))?;
        out(format!("{row}\t{col}\t{text}").into_bytes());
        Ok(1)
    }))
}

#[no_mangle]
pub extern "C" fn wb_function_names() {
    let mut names: Vec<_> = formula::FUNCS.iter().map(|(name, _)| *name).collect();
    names.extend(["EFFECTIVE","CUMIPMT_ADD","CUMPRINC_ADD","EFFECT_ADD","NOMINAL_ADD",
        "GCD_ADD","LCM_ADD","ISEVEN_ADD","ISODD_ADD"]);
    names.sort_unstable();
    names.dedup();
    out(names.join("\n").into_bytes());
}

#[no_mangle]
pub extern "C" fn wb_error_links(sheet:u32,row:u32,col:u32) {
    WB.with(|w| {
        let wb = w.borrow();
        let pending = wb.calculation_pending();
        let error = matches!(wb.value_at(sheet as u16,row,col),value::Value::Err(_));
        let (links,more) = if pending { (Vec::new(),false) } else { wb.error_links(sheet as u16,row,col) };
        let mut json = format!("{{\"more\":{more},\"pending\":{pending},\"error\":{error},\"links\":[");
        for (i,(parent,a)) in links.iter().enumerate() {
            if i>0 {json.push(',');}
            json.push_str(&format!("[{},{},{},{},{},{},{},{}]",a.sheet,a.r1,a.c1,a.r2,a.c2,
                parent.sheet,parent.r1,parent.c1));
        }
        json.push_str("]}");
        out(json.into_bytes());
    });
}

#[no_mangle]
pub extern "C" fn wb_trace_levels(sheet:u32,row:u32,col:u32,downstream:u32,depth:u32) {
    WB.with(|w| {
        let (links,more)=w.borrow().trace_levels(sheet as u16,row,col,downstream!=0,depth);
        let mut json=format!("{{\"more\":{more},\"links\":[");
        for (i,(parent,a)) in links.iter().enumerate() {
            if i>0 {json.push(',');}
            json.push_str(&format!("[{},{},{},{},{},{},{},{}]",a.sheet,a.r1,a.c1,a.r2,a.c2,
                parent.sheet,parent.r1,parent.c1));
        }
        json.push_str("]}");
        out(json.into_bytes());
    });
}

#[no_mangle]
pub extern "C" fn wb_formula_links(sheet: u32, row: u32, col: u32, downstream: u32) {
    WB.with(|w| {
        let (links, more) = w.borrow().formula_links(sheet as u16, row, col, downstream != 0);
        let mut json = format!("{{\"more\":{more},\"links\":[");
        for (i,a) in links.iter().enumerate() {
            if i != 0 { json.push(','); }
            json.push_str(&format!("[{},{},{},{},{}]", a.sheet,a.r1,a.c1,a.r2,a.c2));
        }
        json.push_str("]}");
        out(json.into_bytes());
    });
}

#[no_mangle]
pub extern "C" fn wb_navigation_notes()->i32 {
    WB.with(|w|{
        let (notes,partial)=w.borrow().navigation_notes();
        let mut s=String::from("[");
        for (index,(sheet,r,c,text)) in notes.iter().enumerate() {
            if index>0 {s.push(',');}
            s.push_str(&format!("[{sheet},{r},{c},"));
            json_string(text,&mut s);
            s.push(']');
        }
        s.push(']');
        out(s.into_bytes());
        i32::from(partial)
    })
}

#[no_mangle]
pub extern "C" fn wb_column_choices(sheet:u32,row:u32,col:u32)->i32 {
    count_or_error(WB.with(|w| {
        let wb=w.borrow();
        let values=wb.column_choices(sheet.min(u16::MAX as u32) as u16,row,col)?;
        let mut json=String::from("[");
        for (i,value) in values.iter().enumerate() {
            if i>0 { json.push(','); }
            json_string(value,&mut json);
        }
        json.push(']');
        out(json.into_bytes());
        Ok(values.len())
    }))
}

#[no_mangle]
pub extern "C" fn wb_input(sheet: u32, row: u32, col: u32) {
    out(WB.with(|w| w.borrow().input_text(sheet as u16, row, col)).into_bytes());
}

/// Replace one complete, live array as a single history entry.
/// # Safety
/// The buffer holds a UTF-8 formula.
#[no_mangle]
pub unsafe extern "C" fn wb_replace_matrix(sheet:u32,r1:u32,c1:u32,r2:u32,c2:u32,
    ptr:*const u8,len:usize)->i32 {
    count_or_error(WB.with(|w| {
        let sheet=u16::try_from(sheet).map_err(|_|"Invalid sheet.")?;
        let mut wb=w.borrow_mut();
        sync_now(&mut wb);
        wb.replace_matrix(Area{sheet,r1,c1,r2,c2},input(ptr,len))
    }))
}

// VersionList.xml is an optional OpenOffice file history. Accept only a
// positive numeric identifier, never an arbitrary archive path from XML.
fn version_part(package: &[u8], number: u32) -> Result<Vec<u8>, String> {
    let outer = zip::Zip::open(package)?;
    if number == 0 {
        return outer.read("VersionList.xml", 1 << 20)?
            .ok_or_else(|| "No stored versions in this workbook.".to_string());
    }
    let path = format!("Versions/Version{number}");
    let bytes = outer.read(&path, 64 << 20)?
        .ok_or_else(|| "This version is missing from the workbook.".to_string())?;
    let inner = zip::Zip::open(&bytes)?;
    if inner.read("mimetype", 128)?.as_deref() != Some(b"application/vnd.oasis.opendocument.spreadsheet") ||
        !inner.names().any(|name| name == "content.xml")
    {
        return Err("This version is not an ODS workbook.".to_string());
    }
    Ok(bytes)
}

#[no_mangle]
pub extern "C" fn wb_version_part(number: u32) -> i32 {
    save_result(ORIGINAL.with(|slot| {
        let file = slot.borrow();
        let original = file.as_ref().ok_or("Open a workbook with stored versions first.")?;
        version_part(&original.package, number)
    }))
}

#[cfg(test)]
mod stored_version_tests {
    use super::*;

    #[test]
    fn versions_are_explicitly_selected_and_returned_unchanged() {
        let old = zip::write(&[
            ("mimetype", b"application/vnd.oasis.opendocument.spreadsheet", true),
            ("content.xml", b"<old/>", false),
        ]);
        let book = zip::write(&[
            ("VersionList.xml", b"<index/>", false),
            ("Versions/Version13", &old, false),
            ("Versions/Version2", b"incomplete", true),
            ("Versions/Version0", b"shadow", true),
        ]);
        assert_eq!(version_part(&book, 0).unwrap(), b"<index/>");
        assert_eq!(version_part(&book, 13).unwrap(), old);
        for n in [1, 2, 3, u32::MAX] {
            assert!(version_part(&book, n).is_err());
        }
    }

    #[test]
    fn reject_non_spreadsheets_and_oversized_history() {
        let other = zip::write(&[("mimetype", b"text/plain", true), ("content.xml", b"data", true)]);
        let large = vec![b'x'; (1 << 20) + 1];
        let book = zip::write(&[("VersionList.xml", &large, false), ("Versions/Version1", &other, true)]);
        assert!(version_part(&book, 0).is_err());
        assert!(version_part(&book, 1).is_err());
        assert!(version_part(&other, 0).is_err());
    }
}

/// Returns an XML stream used for display. Reuse the same package reader as load and save.
#[no_mangle]
pub extern "C" fn wb_display_xml(part: u32) -> i32 {
    let name = match part {
        0 | 3 => "content.xml",
        1 => "styles.xml",
        2 => "settings.xml",
        _ => return 0,
    };
    let data = ORIGINAL.with(|o| -> Option<Vec<u8>> {
        let original = o.borrow();
        let pkg = zip::Zip::open(&original.as_ref()?.package).ok()?;
        pkg.read(name, ods::MAX_XML).ok()?
    });
    if let Some(bytes) = data {
        if part == 3 {
            let Ok(xml) = std::str::from_utf8(&bytes) else { return 0 };
            let Ok(metadata) = ods::display_content(xml) else { return 0 };
            out(metadata);
        } else {
            out(bytes);
        }
        1
    } else {
        0
    }
}

/// Return the exact chart document that Finish would insert, without mutating the book.
/// # Safety
/// The input buffer must contain len readable bytes of UTF-8.
#[no_mangle]
pub unsafe extern "C" fn wb_chart_preview(sheet: u32, r1: u32, c1: u32, r2: u32, c2: u32, kind: u32, ptr: *const u8, len: usize) -> i32 {
    count_or_error(WB.with(|wb| {
        let xml = ods::preview_chart(&wb.borrow(), area(sheet, r1, c1, r2, c2), kind, input(ptr, len))?;
        out(xml.into_bytes());
        Ok(1)
    }))
}

/// Insert a column, horizontal bar or line chart over a local cell range.
/// # Safety
/// The input buffer must contain len readable bytes of UTF-8.
#[no_mangle]
pub unsafe extern "C" fn wb_insert_chart(sheet: u32, r1: u32, c1: u32, r2: u32, c2: u32, kind: u32, ptr: *const u8, len: usize) -> i32 {
    count_or_error(ORIGINAL.with(|original| {
        let original = original.borrow();
        let sheet = u16::try_from(sheet).map_err(|_| "No such sheet.")?;
        let source = Area { sheet, r1, c1, r2, c2 };
        WB.with(|wb| ods::insert_chart(original.as_ref(), &mut wb.borrow_mut(), source, kind, input(ptr, len)))
    }))
}

/// Read only local chart XML from a new or existing embedded object.
/// # Safety
/// The input buffer must contain len readable bytes of UTF-8.
#[no_mangle]
pub unsafe extern "C" fn wb_chart_xml(ptr: *const u8, len: usize) -> i32 {
    let path = input(ptr, len);
    let data = ORIGINAL.with(|original| {
        let original = original.borrow();
        WB.with(|wb| ods::read_chart(original.as_ref(), &wb.borrow(), path).ok())
    });
    if let Some(bytes) = data {
        out(bytes);
        1
    } else {
        0
    }
}

/// Set the fill of one bar in a sheet-linked chart.
/// # Safety
/// The buffer contains the UTF-8 chart path and RGB colour on separate lines.
#[no_mangle]
pub unsafe extern "C" fn wb_point_fill(sheet:u32,series:u32,point:u32,ptr:*const u8,len:usize)->i32 {
    let Some((path,settings))=input(ptr,len).split_once('\n') else {
        return count_or_error(Err("Choose a chart and a colour.".into()));
    };
    count_or_error(ORIGINAL.with(|original| {
        let sheet=u16::try_from(sheet).map_err(|_|"No such sheet.")?;
        let (settings,label)=if let Some((options,flag))=settings.split_once("\nlabel=") {
            let label=flag.parse::<u8>().ok().filter(|n|*n<=4).ok_or("Invalid data point label.")?;
            (options,Some(label))
        } else {(settings,None)};
        let mut parts=settings.split('\n');
        let fill=parts.next().unwrap_or_default();
        let border=match (parts.next(),parts.next(),parts.next()) {
            (None,None,None)=>None,
            (Some(colour),Some(width),None)=>Some((colour,width.parse::<u32>().map_err(|_|"Choose a valid outline width.")?)),
            _=>return Err("Invalid chart point options.".into()),
        };
        WB.with(|wb| ods::set_point_appearance(original.borrow().as_ref(), &mut wb.borrow_mut(), sheet,path,series,point,fill,border,label))
    }))
}

/// Set or remove the literal title of a local chart.
/// # Safety
/// The input buffer must contain len readable bytes of UTF-8.
#[no_mangle]
pub unsafe extern "C" fn wb_chart_title(sheet: u32, ptr: *const u8, len: usize) -> i32 {
    let Some((path, title)) = input(ptr, len).split_once('\n') else {
        return count_or_error(Err("Invalid chart title.".into()));
    };
    count_or_error(ORIGINAL.with(|original| {
        let original = original.borrow();
        let sheet = u16::try_from(sheet).map_err(|_| "No such sheet.")?;
        WB.with(|wb| ods::set_chart_title(original.as_ref(), &mut wb.borrow_mut(), sheet, path, title))
    }))
}

/// Relink a chart to a local range with one header column per series.
/// # Safety
/// The buffer contains the local object path and absolute source address separated by a newline.
#[no_mangle]
pub unsafe extern "C" fn wb_chart_data_range(sheet: u32, ptr: *const u8, len: usize) -> i32 {
    let Some((path, range)) = input(ptr, len).split_once('\n') else {
        return count_or_error(Err("Invalid chart data range.".into()));
    };
    count_or_error(ORIGINAL.with(|original| {
        let original = original.borrow();
        let sheet = u16::try_from(sheet).map_err(|_| "No such sheet.")?;
        WB.with(|wb| ods::set_chart_data_range(original.as_ref(), &mut wb.borrow_mut(), sheet, path, range))
    }))
}

/// Relink one chart series to a local label cell and values range.
/// # Safety
/// The buffer contains the object path, absolute label address and absolute values range on separate lines.
#[no_mangle]
pub unsafe extern "C" fn wb_chart_series_range(sheet: u32, index: u32, ptr: *const u8, len: usize) -> i32 {
    let mut fields = input(ptr, len).splitn(3, '\n');
    let (Some(path), Some(label), Some(values)) = (fields.next(), fields.next(), fields.next()) else {
        return count_or_error(Err("Invalid chart series addresses.".into()));
    };
    count_or_error(ORIGINAL.with(|original| {
        let original = original.borrow();
        let sheet = u16::try_from(sheet).map_err(|_| "No such sheet.")?;
        WB.with(|wb| ods::set_chart_series_range(original.as_ref(), &mut wb.borrow_mut(), sheet, path, index, label, values))
    }))
}

/// Append a chart series with a local label cell and values range.
/// # Safety
/// The buffer contains the object path, absolute label address and absolute values range on separate lines.
#[no_mangle]
pub unsafe extern "C" fn wb_add_chart_series(sheet: u32, ptr: *const u8, len: usize) -> i32 {
    let mut fields = input(ptr, len).splitn(3, '\n');
    let (Some(path), Some(label), Some(values)) = (fields.next(), fields.next(), fields.next()) else {
        return count_or_error(Err("Invalid chart series addresses.".into()));
    };
    chart_series_edit(sheet, path, ods::ChartSeriesEdit::Add { label, values })
}

/// Remove a series from a local chart.
/// # Safety
/// The buffer contains the UTF-8 chart object path.
#[no_mangle]
pub unsafe extern "C" fn wb_remove_chart_series(sheet: u32, index: u32, ptr: *const u8, len: usize) -> i32 {
    chart_series_edit(sheet, input(ptr, len), ods::ChartSeriesEdit::Remove(index))
}

fn chart_series_edit(sheet: u32, path: &str, edit: ods::ChartSeriesEdit<'_>) -> i32 {
    count_or_error(ORIGINAL.with(|original| {
        let original = original.borrow();
        let sheet = u16::try_from(sheet).map_err(|_| "No such sheet.")?;
        WB.with(|wb| ods::change_chart_series(original.as_ref(), &mut wb.borrow_mut(), sheet, path, edit))
    }))
}

/// Edit the literal category and value titles of a local chart.
/// # Safety
/// The input buffer contains the path, category title and value title on separate lines.
#[no_mangle]
pub unsafe extern "C" fn wb_chart_axes(sheet: u32, ptr: *const u8, len: usize) -> i32 {
    let fields = input(ptr, len).splitn(3, '\n').collect::<Vec<_>>();
    let [path, category, value] = fields.as_slice() else {
        return count_or_error(Err("Invalid chart axis titles.".into()));
    };
    count_or_error(ORIGINAL.with(|original| {
        let original = original.borrow();
        let sheet = u16::try_from(sheet).map_err(|_| "No such sheet.")?;
        WB.with(|wb| ods::set_chart_axis_titles(original.as_ref(), &mut wb.borrow_mut(), sheet, path, [category, value]))
    }))
}

/// Edit the scale of the primary value axis. An empty value leaves it automatic.
/// # Safety
/// The buffer contains the chart path, minimum, maximum, interval and optional
/// reverse-direction and logarithmic flags on separate lines.
#[no_mangle]
pub unsafe extern "C" fn wb_chart_value_scale(sheet: u32, ptr: *const u8, len: usize) -> i32 {
    let mut fields = input(ptr, len).splitn(6, '\n');
    count_or_error(ORIGINAL.with(|original| {
        let (Some(path), Some(minimum), Some(maximum), Some(interval)) = (fields.next(), fields.next(), fields.next(), fields.next()) else {
            return Err("Invalid chart scale.".into());
        };
        let reversed = fields.next().map(|flag| flag.parse::<bool>().map_err(|_| "Invalid axis direction.")).transpose()?;
        let logarithmic = fields.next().map(|flag| flag.parse::<bool>().map_err(|_| "Invalid logarithmic setting.")).transpose()?;
        let original = original.borrow();
        let sheet = u16::try_from(sheet).map_err(|_| "No such sheet.")?;
        let parse = |text: &str| -> Result<Option<f64>, String> {
            if text.is_empty() { return Ok(None); }
            text.parse::<f64>().ok().filter(|value| value.is_finite()).map(Some)
                .ok_or_else(|| "Enter a finite number or leave the setting automatic.".into())
        };
        let scale = ChartScale { minimum: parse(minimum)?, maximum: parse(maximum)?, interval: parse(interval)?, reversed, logarithmic };
        WB.with(|wb| ods::set_chart_value_scale(original.as_ref(), &mut wb.borrow_mut(), sheet, path, scale))
    }))
}

/// Change a local chart between bar and line presentation.
/// # Safety
/// The input buffer must contain len readable bytes of UTF-8.
#[no_mangle]
pub unsafe extern "C" fn wb_chart_kind(sheet: u32, kind: u32, ptr: *const u8, len: usize) -> i32 {
    let path = input(ptr, len);
    count_or_error(ORIGINAL.with(|original| {
        let original = original.borrow();
        let sheet = u16::try_from(sheet).map_err(|_| "No such sheet.")?;
        WB.with(|wb| ods::set_chart_kind(original.as_ref(), &mut wb.borrow_mut(), sheet, path, kind))
    }))
}

/// Raw numeric value and source style for screen formatting, alongside the normal display text.
#[no_mangle]
pub extern "C" fn wb_screen(sheet: u32, row: u32, col: u32, rows: u32, cols: u32) {
    write_view(sheet, row, col, rows, cols, true, false);
}

/// Screen formatting data with the complete display text encoded as a JSON string.
#[no_mangle]
pub extern "C" fn wb_analysis_screen(sheet: u32, row: u32, col: u32, rows: u32, cols: u32) {
    write_view(sheet, row, col, rows, cols, true, true);
}

fn one_line(s: &str, limit: usize) -> String {
    s.chars().take(limit).map(|c| if c == '\t' || c == '\n' || c == '\r' { ' ' } else { c }).collect()
}

/// Comparison needs the complete expression, including quoted tabs and
/// newlines. Never use the shortened on-screen preview as a comparison key.
#[no_mangle]
pub extern "C" fn wb_compare_formulas(sheet:u32,row:u32,col:u32,rows:u32,cols:u32)->i32 {
    let mut text=String::new();
    let result=WB.with(|w| {
        let wb=w.borrow();
        let sh=wb.sheets.get(sheet as usize).ok_or("No such sheet.")?;
        if sh.protected || rows==0 || cols==0 || rows.saturating_mul(cols)>10_000 {
            return Err("Choose up to 10,000 cells on an unprotected sheet.".into());
        }
        if wb.unreadable_formulas()>0 {
            return Err("A workbook contains unsupported formulas. Compare values only.".into());
        }
        let last=row.saturating_add(rows-1);
        let mut count=0;
        for c in col..col.saturating_add(cols).min(sh.cols.len() as u32) {
            let (rs,cells)=sh.cols[c as usize].slice(row,last);
            for (&r,cell) in rs.iter().zip(cells) {
                if !matches!(cell,workbook::Cell::Formula(_)) {continue;}
                count+=1;
                text.push_str(&format!("{r}\t{c}\t"));
                json_string(&wb.input_text(sheet as u16,r,c),&mut text);
                text.push('\n');
                if text.len()>8*1024*1024 {return Err("Too much formula text. Select a smaller range.".into());}
            }
        }
        Ok(count)
    });
    if result.is_ok(){out(text.into_bytes());}
    count_or_error(result)
}

/// Return formula text only for occupied formula cells in one visible pane.
/// Keep ordinary result, style, chart and analysis reads on the value path.
#[no_mangle]
pub extern "C" fn wb_view_formulas(sheet:u32,row:u32,col:u32,rows:u32,cols:u32) {
    let mut text=String::new();
    WB.with(|w| {
        let wb=w.borrow();
        let Some(sh)=wb.sheets.get(sheet as usize) else { return };
        if sh.protected || rows==0 || cols==0 { return; }
        let last=row.saturating_add(rows-1);
        for c in col..col.saturating_add(cols).min(sh.cols.len() as u32) {
            let (rs,cells)=sh.cols[c as usize].slice(row,last);
            for (&r,cell) in rs.iter().zip(cells) {
                if !matches!(cell,workbook::Cell::Formula(_)) { continue; }
                let source=wb.input_text(sheet as u16,r,c);
                text.push_str(&format!("{r}\t{c}\t"));
                text.push_str(&one_line(&source,256));
                text.push('\n');
            }
        }
    });
    out(text.into_bytes());
}

/// Display text for a window of cells: one `row\tcol\tkind\ttext` line per filled cell.
#[no_mangle]
pub extern "C" fn wb_view(sheet: u32, row: u32, col: u32, rows: u32, cols: u32) {
    write_view(sheet, row, col, rows, cols, false, false);
}

fn write_view(sheet: u32, row: u32, col: u32, rows: u32, cols: u32, screen: bool, full_text: bool) {
    if rows == 0 || cols == 0 {
        out(Vec::new());
        return;
    }
    let mut s = String::new();
    WB.with(|w| {
        let wb = w.borrow();
        let Some(sh) = wb.sheets.get(sheet as usize) else { return };
        let last_row = row.saturating_add(rows.saturating_sub(1));
        for c in col..col.saturating_add(cols).min(sh.cols.len() as u32) {
            let (rs, cells) = sh.cols[c as usize].slice(row, last_row);
            for (r, cell) in rs.iter().zip(cells) {
                let (text, kind) = wb.display_cell(cell);
                s.push_str(&format!("{}\t{}\t{}\t", r, c, kind));
                if screen {
                    if let value::Value::Num(n) = wb.cell_value(cell) {
                        s.push_str(&n.to_string());
                    }
                    s.push('\t');
                    if let Some(name)=wb.formula_style(cell) {
                        s.push('@');
                        s.push_str(name);
                    } else { match wb.style_origin(sheet as u16, *r, c) {
                        None => {}
                        Some(None) => s.push('-'),
                        Some(Some(key)) => s.push_str(&key.to_string()),
                    }}
                    s.push('\t');
                }
                if full_text {
                    json_string(&text, &mut s);
                } else {
                    s.push_str(&one_line(&text, 256));
                }
                s.push('\n');
            }
        }
    });
    out(s.into_bytes());
}

/// Displayed values of a range as tab-separated text.
#[no_mangle]
pub extern "C" fn wb_copy(sheet: u32, r1: u32, c1: u32, r2: u32, c2: u32) {
    let a = area(sheet, r1, c1, r2, c2);
    let mut s = String::new();
    WB.with(|w| {
        let wb = w.borrow();
        let Some(sh) = wb.sheets.get(a.sheet as usize) else { return };
        let (used_rows, used_cols) = sh.extent();
        // Match prepareCopy: trailing blank cells in an explicit rectangle
        // can hold comments, validation or a format. Keep their TSV fields.
        // Continue bounding complete lines and large selections by usage.
        let exact = a.r2 < formula::MAX_ROW && a.c2 < formula::MAX_COL
            && a.c2-a.c1+1 < formula::MAX_COL
            && u64::from(a.r2-a.r1+1)*u64::from(a.c2-a.c1+1) <= 100_000;
        let (last_row, last_col) = if exact { (a.r2,a.c2) } else {
            (a.r2.min(used_rows.max(a.r1 + 1) - 1), a.c2.min(used_cols.max(a.c1 + 1) - 1))
        };
        for r in a.r1..=last_row {
            for c in a.c1..=last_col {
                if c > a.c1 {
                    s.push('\t');
                }
                if let Some(cell) = sh.get(r, c) {
                    s.push_str(&one_line(&wb.display_cell(cell).0, 65535));
                }
            }
            s.push('\n');
        }
    });
    out(s.into_bytes());
}

/// Returns a row mask for the filtered cells in a copied area.
#[no_mangle]
pub extern "C" fn wb_copy_row_mask(sheet: u32, first: u32, last: u32) {
    let mask = WB.with(|w| {
        let wb = w.borrow();
        if sheet as usize >= wb.sheets.len() {
            return Vec::new();
        }
        let first = first.min(formula::MAX_ROW - 1);
        let last = last.min(formula::MAX_ROW - 1);
        (first..=last).map(|row| if wb.filtered_row(sheet as u16, row) { b'0' } else { b'1' }).collect::<Vec<_>>()
    });
    out(if mask.contains(&b'0') { mask } else { Vec::new() });
}

/// Count existing destination values, including formulas that display as blank.
/// An explicit refresh already owns its previous output rectangle.
#[no_mangle]
pub extern "C" fn wb_filter_occupied(
    sheet: u32, r1: u32, c1: u32, r2: u32, c2: u32,
    target: u32, first: u32, left: u32, last: u32, right: u32, refresh: u32,
) -> i32 {
    count_or_error(WB.with(|w| {
        let wb = w.borrow();
        if sheet as usize >= wb.sheets.len() || target as usize >= wb.sheets.len()
            || first > last || left > right || last >= formula::MAX_ROW || right >= formula::MAX_COL {
            return Err("Choose a destination within the workbook.".into());
        }
        let source = area(sheet, r1, c1, r2, c2);
        let output = area(target, first, left, last, right);
        let previous = wb.filter_outputs.iter().find(|saved| {
            refresh != 0 && saved.source == source && saved.destination.same_start(output)
        });
        let columns = &wb.sheets[target as usize].cols;
        let end = (right + 1).min(columns.len() as u32);
        Ok((left..end).map(|column| {
            let rows = columns[column as usize].slice(first, last).0;
            match previous {
                None => rows.len(),
                Some(saved) => rows.iter().filter(|&&row| !saved.destination.contains(row, column)).count(),
            }
        }).sum())
    }))
}

/// Copies the saved visible-row projection, preserving formats and relative formulas.
/// # Safety
/// The buffer must contain the copy-time row mask in UTF-8.
#[no_mangle]
pub unsafe extern "C" fn wb_copy_masked_cells(
    sheet: u32, r1: u32, c1: u32, r2: u32, c2: u32,
    to_sheet: u32, dr1: u32, dc1: u32, dr2: u32, dc2: u32, ptr: *const u8, len: usize,
) -> i32 {
    let mask = input(ptr, len);
    count_or_error(WB.with(|w| {
        let mut wb = w.borrow_mut();
        sync_now(&mut wb);
        wb.copy_masked_range(area(sheet, r1, c1, r2, c2), area(to_sheet, dr1, dc1, dr2, dc2), mask)
    }))
}

/// Record a normal copy, including the source visibility mask.
/// # Safety
/// The caller supplies a readable UTF-8 buffer of len bytes.
#[no_mangle]
pub unsafe extern "C" fn wb_record_copy(
    sheet:u32,r1:u32,c1:u32,r2:u32,c2:u32,to_sheet:u32,dr1:u32,dc1:u32,dr2:u32,dc2:u32,
    ptr:*const u8,len:usize,
)->i32{
    let mut parts=input(ptr,len).splitn(3,'\0');
    let (Some(author),Some(stamp),Some(mask))=(parts.next(),parts.next(),parts.next()) else {
        return count_or_error(Err("Missing recording details.".into()));
    };
    count_or_error(WB.with(|w|{
        let mut wb=w.borrow_mut();
        sync_now(&mut wb);
        wb.record_copy(area(sheet,r1,c1,r2,c2),area(to_sheet,dr1,dc1,dr2,dc2),
            (!mask.is_empty()).then_some(mask),author,stamp)
    }))
}

/// Copies or moves a block of cells. Relative references are adjusted as in OpenOffice.
#[no_mangle]
pub extern "C" fn wb_autofill(sheet:u32,r1:u32,c1:u32,r2:u32,c2:u32,vertical:u32,offset:i32,copy:u32)->i32 {
    count_or_error(WB.with(|w|{
        let sheet=u16::try_from(sheet).map_err(|_|"Invalid sheet.")?;
        w.borrow_mut().autofill(Area{sheet,r1,c1,r2,c2},vertical!=0,offset,copy!=0)
    }))
}

#[no_mangle]
pub extern "C" fn wb_paste_special(source:u32,r1:u32,c1:u32,r2:u32,c2:u32,
    target:u32,row:u32,col:u32,mode:u32,transpose:u32,skip_empty:u32)->i32 {
    count_or_error(WB.with(|w| {
        let from=u16::try_from(source).map_err(|_| "No such source sheet.")?;
        let to=u16::try_from(target).map_err(|_| "No such destination sheet.")?;
        w.borrow_mut().paste_special(Area{sheet:from,r1,c1,r2,c2},(to,row,col),mode,transpose!=0,skip_empty!=0)
    }))
}

/// Preview the projected series, test it as a block, or commit exactly that
/// series. The ordinary autofill entry continues to reject validated targets.
/// # Safety
/// The buffer holds UTF-8 preview data or a set of validation conditions.
#[no_mangle]
pub unsafe extern "C" fn wb_validated_autofill(phase:u32,sheet:u32,r1:u32,c1:u32,r2:u32,c2:u32,
    vertical:u32,offset:i32,copy:u32,ptr:*const u8,len:usize)->i32 {
    if sheet>u16::MAX as u32 || phase>2 {return count_or_error(Err("Invalid fill request.".into()));}
    let src=area(sheet,r1,c1,r2,c2);
    if phase==2 {
        return count_or_error(WB.with(|w|w.borrow_mut().confirmed_autofill(src,vertical!=0,offset,copy!=0,input(ptr,len))));
    }
    let proposed=WB.with(|w|w.borrow().autofill_preview(src,vertical!=0,offset,copy!=0));
    match proposed {
        Err(e)=>count_or_error(Err(e)),
        Ok((_,_,text)) if phase==0=>{out(text.into_bytes());1}
        Ok((trial,dst,_))=>check_paste_inputs(sheet,dst.r1,dst.c1,None,input(ptr,len),Some(Proposal::Special(Box::new(trial)))),
    }
}

/// Paste Special from a filtered source or into a filtered selection.
/// # Safety
/// The optional UTF-8 mask has one 0/1 byte for each source row.
#[no_mangle]
pub unsafe extern "C" fn wb_paste_special_rows(source:u32,r1:u32,c1:u32,r2:u32,c2:u32,
    target:u32,row:u32,col:u32,last:u32,mode:u32,transpose:u32,skip_empty:u32,ptr:*const u8,len:usize)->i32 {
    count_or_error(WB.with(|w| {
        let from=u16::try_from(source).map_err(|_|"No such source sheet.")?;
        let to=u16::try_from(target).map_err(|_|"No such destination sheet.")?;
        w.borrow_mut().paste_special_rows(Area{sheet:from,r1,c1,r2,c2},(to,row,col),last,
            mode,transpose!=0,skip_empty!=0,input(ptr,len))
    }))
}

/// Typed Paste Special. Phase 0 previews, 1 tests workbook criteria, and
/// 2 commits only if the exact preview still matches.
/// # Safety
/// The UTF-8 buffer holds a source mask, then an optional NUL and payload.
#[no_mangle]
pub unsafe extern "C" fn wb_validated_special(phase:u32,source:u32,r1:u32,c1:u32,r2:u32,c2:u32,
    target:u32,row:u32,col:u32,last:u32,mode:u32,transpose:u32,skip_empty:u32,ptr:*const u8,len:usize)->i32 {
    let data=input(ptr,len);
    let (mask,payload)=data.split_once('\0').unwrap_or((data,""));
    if target>u16::MAX as u32 || source>u16::MAX as u32 || phase>2 {
        return count_or_error(Err("Invalid transfer.".into()));
    }
    let src=Area{sheet:source as u16,r1,c1,r2,c2};
    let dst=(target as u16,row,col);
    if phase==2 {
        return count_or_error(WB.with(|w|w.borrow_mut().checked_special(src,dst,last,mode,
            transpose!=0,skip_empty!=0,mask,payload)));
    }
    let proposed=WB.with(|w|w.borrow().special_preview(src,dst,last,mode,transpose!=0,skip_empty!=0,mask));
    match proposed {
        Err(e)=>count_or_error(Err(e)),
        Ok((_,text)) if phase==0=>{out(text.into_bytes());1},
        Ok((trial,_))=>{
            let filtered=if (row..=last.min(formula::MAX_ROW-1)).any(|r|trial.filtered_row(target as u16,r)) {
                Some(last)
            } else {None};
            check_paste_inputs(target,row,col,filtered,payload,Some(Proposal::Special(Box::new(trial))))
        }
    }
}

/// # Safety
/// The input buffer holds author, date, source mask and optional validated preview.
#[no_mangle]
pub unsafe extern "C" fn wb_record_special(checked:u32,source:u32,r1:u32,c1:u32,r2:u32,c2:u32,
    target:u32,row:u32,col:u32,last:u32,mode:u32,transpose:u32,skip_empty:u32,ptr:*const u8,len:usize)->i32 {
    let mut fields=input(ptr,len).splitn(4,'\0');
    let (Some(author),Some(stamp),Some(mask),Some(preview))=(fields.next(),fields.next(),fields.next(),fields.next()) else {
        return count_or_error(Err("Missing special paste details.".into()));
    };
    if target>u16::MAX as u32 || source>u16::MAX as u32 || checked>1 {
        return count_or_error(Err("Invalid special paste.".into()));
    }
    count_or_error(WB.with(|w|{
        let mut wb=w.borrow_mut();
        sync_now(&mut wb);
        wb.record_special(area(source,r1,c1,r2,c2),(target as u16,row,col),last,mode,
            transpose!=0,skip_empty!=0,mask,(checked!=0).then_some(preview),author,stamp)
    }))
}

/// Preview a filtered copy with exactly the mask used by the committed copy.
/// # Safety
/// The input is a readable byte for each copied source row.
#[no_mangle]
pub unsafe extern "C" fn wb_masked_inputs(sheet:u32,r1:u32,c1:u32,r2:u32,c2:u32,
    target:u32,dr1:u32,dc1:u32,dr2:u32,dc2:u32,ptr:*const u8,len:usize) -> i32 {
    count_or_error(WB.with(|w| {
        let data=w.borrow().project_inputs(area(sheet,r1,c1,r2,c2),area(target,dr1,dc1,dr2,dc2),Some(input(ptr,len)))?;
        out(data.into_bytes());
        Ok(1)
    }))
}

#[no_mangle]
pub extern "C" fn wb_copy_inputs(sheet:u32,r1:u32,c1:u32,r2:u32,c2:u32,
    target:u32,dr1:u32,dc1:u32,dr2:u32,dc2:u32) -> i32 {
    count_or_error(WB.with(|w| {
        let data=w.borrow().copy_inputs(area(sheet,r1,c1,r2,c2),area(target,dr1,dc1,dr2,dc2))?;
        out(data.into_bytes());
        Ok(1)
    }))
}

#[no_mangle]
pub extern "C" fn wb_copy_cells(
    sheet: u32,
    r1: u32,
    c1: u32,
    r2: u32,
    c2: u32,
    to_sheet: u32,
    dr1: u32,
    dc1: u32,
    dr2: u32,
    dc2: u32,
    cut: u32,
) -> i32 {
    count_or_error(WB.with(|w| {
        let mut wb = w.borrow_mut();
        sync_now(&mut wb);
        let src = area(sheet, r1, c1, r2, c2);
        if cut != 0 {
            wb.move_to_sheet(src, to_sheet as u16, dr1, dc1)
        } else {
            wb.copy_range(src, area(to_sheet, dr1, dc1, dr2, dc2))
        }
    }))
}

/// Fills a selection from its first row (down) or first column (right). A selection one
/// row high or one column wide is filled from the cells just before it.
#[no_mangle]
pub extern "C" fn wb_fill(sheet: u32, r1: u32, c1: u32, r2: u32, c2: u32, right: u32) -> i32 {
    count_or_error(WB.with(|w| {
        let mut wb = w.borrow_mut();
        sync_now(&mut wb);
        let a = area(sheet, r1, c1, r2, c2);
        if (right == 0 && a.r2 == 0) || (right != 0 && a.c2 == 0) {
            return Ok(0);
        }
        let (src, dst) = if right == 0 {
            let first = if a.r1 == a.r2 { a.r1.saturating_sub(1) } else { a.r1 };
            (Area { r1: first, r2: first, ..a }, Area { r1: first + 1, r2: a.r2.max(first + 1), ..a })
        } else {
            let first = if a.c1 == a.c2 { a.c1.saturating_sub(1) } else { a.c1 };
            (Area { c1: first, c2: first, ..a }, Area { c1: first + 1, c2: a.c2.max(first + 1), ..a })
        };
        wb.copy_range(src, dst)
    }))
}

/// Inserts (`insert` = 1) or deletes `n` rows (`rows` = 1) or columns starting at `at`.
#[no_mangle]
pub extern "C" fn wb_shift_cells(sheet:u32,r1:u32,c1:u32,r2:u32,c2:u32,vertical:u32,insert:u32) -> i32 {
    count_or_error(WB.with(|w| {
        let mut wb=w.borrow_mut();
        sync_now(&mut wb);
        let block=area(sheet,r1,c1,r2,c2);
        if block.r2>=formula::MAX_ROW || block.c2>=formula::MAX_COL { return Err("Choose a range inside the sheet.".into()); }
        ORIGINAL.with(|original| {
            if let Some(file)=original.borrow().as_ref() {
                ods::check_chart_shift(&wb,file,block,vertical!=0,insert!=0)?;
            }
            wb.shift_cells(block,vertical!=0,insert!=0)
        })
    }))
}

#[no_mangle]
pub extern "C" fn wb_lines(sheet: u32, rows: u32, at: u32, n: u32, insert: u32) -> i32 {
    count_or_error(WB.with(|w| {
        let mut wb = w.borrow_mut();
        sync_now(&mut wb);
        wb.edit_lines(workbook::LineOp { sheet: sheet.min(u16::MAX as u32) as u16, rows: rows != 0, at, n, insert: insert != 0 })
    }))
}

/// Sorts the rows of a range by one column.
#[no_mangle]
pub extern "C" fn wb_sort(sheet: u32, r1: u32, c1: u32, r2: u32, c2: u32, key_col: u32, ascending: u32) -> i32 {
    count_or_error(WB.with(|w| {
        let mut wb = w.borrow_mut();
        sync_now(&mut wb);
        wb.sort_range(area(sheet, r1, c1, r2, c2), key_col, ascending != 0)
    }))
}

/// Sort by a primary and optional secondary column as a single undoable operation.
#[no_mangle]
pub extern "C" fn wb_sort_keys(
    sheet: u32, r1: u32, c1: u32, r2: u32, c2: u32,
    first: u32, ascending: u32, second: u32, second_ascending: u32, case_sensitive: u32,
) -> i32 {
    count_or_error(WB.with(|w| {
        let mut wb = w.borrow_mut();
        sync_now(&mut wb);
        let mut keys = vec![(first, ascending != 0)];
        if second < formula::MAX_COL && first != second {
            keys.push((second, second_ascending != 0));
        }
        wb.sort_by_columns(area(sheet, r1, c1, r2, c2), &keys, case_sensitive != 0)
    }))
}

/// Insert one level of live grouped subtotals using newline-separated column and function pairs.
/// # Safety
/// The buffer must contain the column and function pairs in UTF-8.
#[no_mangle]
pub unsafe extern "C" fn wb_group_subtotals(sheet: u32, r1: u32, c1: u32, r2: u32, c2: u32,
    group: u32, ascending: u32, case_sensitive: u32, ptr: *const u8, len: usize,
) -> i32 {
    subtotal_request(area(sheet, r1, c1, r2, c2), &[group], ascending, case_sensitive, input(ptr, len))
}

/// Insert two levels of live grouped subtotals with the same calculations at each level.
/// # Safety
/// The buffer must contain the column and function pairs in UTF-8.
#[no_mangle]
pub unsafe extern "C" fn wb_nested_subtotals(sheet: u32, r1: u32, c1: u32, r2: u32, c2: u32,
    first: u32, second: u32, ascending: u32, case_sensitive: u32, ptr: *const u8, len: usize,
) -> i32 {
    subtotal_request(area(sheet, r1, c1, r2, c2), &[first, second], ascending, case_sensitive, input(ptr, len))
}

fn subtotal_request(area: Area, groups: &[u32], ascending: u32, case_sensitive: u32, wire: &str) -> i32 {
    let fields: Option<Vec<(u32, u8)>> = wire.lines().map(|line| {
        let (col, function) = line.split_once('\t')?;
        Some((col.parse().ok()?, function.parse().ok()?))
    }).collect();
    count_or_error(WB.with(|w| {
        let fields = fields.ok_or("The subtotal calculation fields are invalid.")?;
        let mut wb = w.borrow_mut();
        sync_now(&mut wb);
        wb.insert_subtotals_by(area, groups, &fields, ascending != 0, case_sensitive != 0)
    }))
}

/// Insert live subtotal rows using one to three independent grouping rules.
/// # Safety
/// The UTF-8 buffer contains a line per group, with the group column and `column:calculation` entries separated by tabs.
#[no_mangle]
pub unsafe extern "C" fn wb_subtotal_rules(sheet: u32, r1: u32, c1: u32, r2: u32, c2: u32,
    ascending: u32, case_sensitive: u32, ptr: *const u8, len: usize,
) -> i32 {
    let rules: Option<Vec<_>> = input(ptr, len).lines().map(|line| {
        let mut entries = line.split('\t');
        let group = entries.next()?.parse().ok()?;
        let columns: Option<Vec<_>> = entries.map(|entry| {
            let (column, calculation) = entry.split_once(':')?;
            Some((column.parse().ok()?, calculation.parse().ok()?))
        }).collect();
        Some(SubtotalRule { group, columns: columns? })
    }).collect();
    count_or_error(WB.with(|w| {
        let rules = rules.ok_or("The subtotal calculation fields are invalid.")?;
        let mut wb = w.borrow_mut();
        sync_now(&mut wb);
        wb.insert_subtotal_rules(area(sheet, r1, c1, r2, c2), &rules, ascending != 0, case_sensitive != 0)
    }))
}

/// The block of filled cells around a cell, as `r1\tc1\tr2\tc2\theading`, where heading is 1
/// when the block's first row looks like column headings.
#[no_mangle]
pub extern "C" fn wb_data_edge(sheet:u32,row:u32,col:u32,vertical:u32,forward:u32)->u32{
    WB.with(|w|w.borrow().data_edge(sheet as u16,row,col,vertical!=0,forward!=0))
}

#[no_mangle]
pub extern "C" fn wb_region(sheet: u32, row: u32, col: u32) {
    let (a, heading) = WB.with(|w| {
        let wb = w.borrow();
        let a = wb.region(sheet as u16, row, col);
        (a, wb.has_heading(a))
    });
    out(format!("{}\t{}\t{}\t{}\t{}", a.r1, a.c1, a.r2, a.c2, heading as u8).into_bytes());
}

/// Summarise a sparse selection. The original sum and count lead the reply.
#[no_mangle]
pub extern "C" fn wb_stat(sheet: u32, r1: u32, c1: u32, r2: u32, c2: u32) {
    let a=area(sheet,r1,c1,r2,c2);
    let summary=WB.with(|w|w.borrow().selection_summary(a));
    out(summary.into_bytes());
}

/// Insert one browser-decoded PNG or JPEG. Only package-local members can
/// supply images. No external resource is fetched.
/// # Safety
/// The image buffer contains len readable bytes.
#[no_mangle]
pub unsafe extern "C" fn wb_insert_picture(sheet:u32,row:u32,col:u32,width:u32,height:u32,ptr:*const u8,len:usize) -> i32 {
    insert_picture_data(sheet,row,col,width,height,std::slice::from_raw_parts(ptr,len),"","")
}

/// # Safety
/// The buffer holds two NUL-terminated UTF-8 strings and PNG or JPEG data.
#[no_mangle]
pub unsafe extern "C" fn wb_insert_described_picture(sheet:u32,row:u32,col:u32,width:u32,height:u32,ptr:*const u8,len:usize)->i32 {
    let mut fields=std::slice::from_raw_parts(ptr,len).splitn(3,|&b|b==0);
    let title=fields.next().and_then(|s|std::str::from_utf8(s).ok());
    let description=fields.next().and_then(|s|std::str::from_utf8(s).ok());
    match (title,description,fields.next()) {
        (Some(t),Some(d),Some(bytes))=>insert_picture_data(sheet,row,col,width,height,bytes,t,d),
        _=>count_or_error(Err("Invalid image description.".into())),
    }
}

fn insert_picture_data(sheet:u32,row:u32,col:u32,width:u32,height:u32,data:&[u8],title:&str,description:&str)->i32 {
    count_or_error(ORIGINAL.with(|slot| {
        let original=slot.borrow();
        let reserved=match original.as_ref() {
            Some(src)=>zip::Zip::open(&src.package)?.names().filter(|name|name.starts_with("Pictures/")).map(str::to_owned).collect(),
            None=>Vec::new(),
        };
        let sheet=u16::try_from(sheet).map_err(|_|"Invalid image worksheet.")?;
        WB.with(|w|w.borrow_mut().insert_described_picture(sheet,row,col,width,height,data,&reserved,title,description))
    }))
}

/// # Safety
/// The input is empty for new shapes and a UTF-8 name for saved shapes.
#[no_mangle]
pub unsafe extern "C" fn wb_remove_shape(sheet:u32,id:u32,ptr:*const u8,len:usize)->i32 {
    count_or_error(ORIGINAL.with(|slot|{
        let sheet=u16::try_from(sheet).map_err(|_|"Invalid worksheet.")?;
        let name=if len==0 {""} else {input(ptr,len)};
        WB.with(|book|book.borrow_mut().remove_page_shape(sheet,id,name,slot.borrow().as_ref()))
    }))
}

/// # Safety
/// The input holds the UTF-8 name of an existing page shape.
#[no_mangle]
pub unsafe extern "C" fn wb_move_page_shape(sheet:u32,x:u32,y:u32,w:u32,h:u32,ptr:*const u8,len:usize)->i32 {
    count_or_error(ORIGINAL.with(|slot|{
        let sheet=u16::try_from(sheet).map_err(|_|"Invalid worksheet.")?;
        let original=slot.borrow();
        let src=original.as_ref().ok_or("Reopen the original drawing first.")?;
        WB.with(|book|book.borrow_mut().move_page_shape(sheet,input(ptr,len),[x,y,w,h],src))
    }))
}

/// # Safety
/// The input contains a UTF-8 drawing title.
#[no_mangle]
pub unsafe extern "C" fn wb_page_shape(sheet:u32,id:u32,kind:u32,x:u32,y:u32,w:u32,h:u32,
    fill:u32,stroke:u32,thickness:u32,ptr:*const u8,len:usize)->i32 {
    count_or_error(WB.with(|slot|{
        let sheet=u16::try_from(sheet).map_err(|_|"Invalid drawing worksheet.")?;
        slot.borrow_mut().page_shape(id,workbook::PageShape{
            sheet,kind,geometry:[x,y,w,h],fill,stroke,thickness,title:input(ptr,len).to_owned()
        })
    }))
}

/// # Safety
/// Input contains the embedded picture path as UTF-8.
#[no_mangle]
pub unsafe extern "C" fn wb_picture_crop(sheet:u32,top:u32,right:u32,bottom:u32,left:u32,ptr:*const u8,len:usize)->i32 {
    count_or_error(ORIGINAL.with(|slot|{
        let sheet=u16::try_from(sheet).map_err(|_|"Invalid sheet.")?;
        WB.with(|w|w.borrow_mut().set_picture_crop(sheet,input(ptr,len),[top,right,bottom,left],slot.borrow().as_ref()))
    }))
}

/// # Safety
/// Input is the UTF-8 picture path and six percentages with optional mode and transparency.
#[no_mangle]
pub unsafe extern "C" fn wb_picture_tone(sheet:u32,ptr:*const u8,len:usize)->i32 {
    count_or_error(ORIGINAL.with(|slot|{
        let (path,values)=input(ptr,len).split_once('\0').ok_or("Missing picture settings.")?;
        let values=values.split(',').map(str::parse::<i32>).collect::<Result<Vec<_>,_>>()
            .map_err(|_|"Invalid picture setting.")?;
        let sheet=u16::try_from(sheet).map_err(|_|"Invalid sheet.")?;
        WB.with(|w|{
            let original=slot.borrow();
            let mut book=w.borrow_mut();
            match values.as_slice() {
                &[a,b,c,d,e,f]=>book.set_picture_tone(sheet,path,[a,b,c,d,e,f],original.as_ref()),
                &[a,b,c,d,e,f,m,t] if m>=0=>book.set_picture_appearance(sheet,path,[a,b,c,d,e,f,m,t],original.as_ref()),
                _=>Err("Check the picture settings.".into()),
            }
        })
    }))
}

/// # Safety
/// Input contains a UTF-8 package path, one NUL, then the encoded bitmap.
#[no_mangle]
pub unsafe extern "C" fn wb_replace_picture(sheet:u32,ptr:*const u8,len:usize)->i32 {
    count_or_error(ORIGINAL.with(|slot|{
        let payload=std::slice::from_raw_parts(ptr,len);
        let split=payload.iter().position(|b|*b==0).ok_or("Missing image data.")?;
        let path=std::str::from_utf8(&payload[..split]).map_err(|_|"Invalid image name.")?;
        let sheet=u16::try_from(sheet).map_err(|_|"Invalid sheet.")?;
        WB.with(|w|w.borrow_mut().replace_picture(sheet,path,&payload[split+1..],slot.borrow().as_ref()))
    }))
}

/// # Safety
/// The UTF-8 picture path occupies len readable bytes.
#[no_mangle]
pub unsafe extern "C" fn wb_picture(ptr:*const u8,len:usize) -> i32 {
    let path=input(ptr,len);
    if !path.starts_with("Pictures/") || path.contains(['\\',':']) || path.split('/').any(|p|matches!(p,""|"."|"..")) {return 0;}
    let data=WB.with(|w|{
        let wb=w.borrow();
        wb.raster_edits.get(path).map(|b|b.to_vec())
            .or_else(||wb.pictures.values().find(|p|p.path==path).map(|p|p.bytes.to_vec()))
    })
        .or_else(||ORIGINAL.with(|slot|{
            let src=slot.borrow();
            zip::Zip::open(&src.as_ref()?.package).ok()?.read(path,8<<20).ok().flatten()
        }));
    if let Some(bytes)=data.filter(|b|b.starts_with(b"\x89PNG\r\n\x1a\n") || b.starts_with(&[255,216,255])) {
        out(bytes);
        return 1;
    }
    0
}

/// Move or resize a page-anchored object.
/// # Safety
/// The local object path occupies len readable bytes.
#[no_mangle]
pub unsafe extern "C" fn wb_place_frame(sheet:u32,x:u32,y:u32,width:u32,height:u32,ptr:*const u8,len:usize) -> i32 {
    count_or_error(WB.with(|wb|wb.borrow_mut().place_frame(sheet as u16,input(ptr,len),[x,y,width,height])))
}

/// # Safety
/// The input contains a pivot key and a new name separated by NUL.
#[no_mangle]
pub unsafe extern "C" fn wb_rename_pivot(ptr:*const u8,len:usize)->i32 {
    count_or_error(ORIGINAL.with(|o| WB.with(|w| {
        let (key,title)=input(ptr,len).split_once('\0').ok_or("Choose a pivot name.")?;
        ods::rename_pivot(o.borrow().as_ref(),&mut w.borrow_mut(),key,title.trim())
    })))
}

/// # Safety
/// The input contains the existing pivot name as len readable UTF-8 bytes.
#[no_mangle]
pub unsafe extern "C" fn wb_detach_pivot(ptr:*const u8,len:usize) -> i32 {
    count_or_error(ORIGINAL.with(|o| WB.with(|w| {
        ods::detach_pivot(o.borrow().as_ref(),&mut w.borrow_mut(),input(ptr,len))
    })))
}

/// Rename without changing the sheet's identity or position.
/// # Safety
/// The input must contain len readable UTF-8 bytes.
#[no_mangle]
pub unsafe extern "C" fn wb_rename_sheet(sheet:u32,ptr:*const u8,len:usize) -> i32 {
    count_or_error(WB.with(|w|w.borrow_mut().rename_sheet(sheet as u16,input(ptr,len))))
}

/// # Safety
/// The input buffer must contain len readable bytes of UTF-8.
#[no_mangle]
pub unsafe extern "C" fn wb_page_bands(sheet:u32,ptr:*const u8,len:usize)->i32 {
    count_or_error(WB.with(|w|{
        let mut fields=input(ptr,len).split('\n');
        let bands=std::array::from_fn(|_| fields.next().map(str::to_owned));
        if bands.iter().any(Option::is_none) || fields.next().is_some() {
            return Err("Provide three header and three footer areas.".into());
        }
        w.borrow_mut().set_page_bands(sheet.min(u16::MAX as u32) as u16,bands.map(Option::unwrap))
    }))
}

#[no_mangle]
pub extern "C" fn wb_page_fit_axes(sheet: u32, paper: u32, landscape: u32,
    left: u32, right: u32, top: u32, bottom: u32, width: u32, height: u32, across: u32) -> i32
{
    if width == 0 && height == 0 {
        return count_or_error(Err("Enter a width or a height in pages.".into()));
    }
    let layout = workbook::PageSetup { paper, landscape: landscape != 0,
        margins: [left,right,top,bottom], scale: 100, fit_pages: 0, fit_axes: [width,height], across: across != 0 };
    count_or_error(WB.with(|w| w.borrow_mut().set_page_setup(sheet.min(u16::MAX as u32) as u16,layout)))
}

#[no_mangle]
pub extern "C" fn wb_page_fit(sheet: u32, paper: u32, landscape: u32,
    left: u32, right: u32, top: u32, bottom: u32, pages: u32, across: u32) -> i32
{
    if pages == 0 { return count_or_error(Err("Choose a positive page count.".into())); }
    let layout = workbook::PageSetup { paper, landscape: landscape != 0,
        margins: [left,right,top,bottom], scale: 100, fit_pages: pages, fit_axes: [0,0], across: across != 0 };
    count_or_error(WB.with(|w| w.borrow_mut().set_page_setup(sheet.min(u16::MAX as u32) as u16,layout)))
}

#[no_mangle]
pub extern "C" fn wb_page_setup(sheet: u32, paper: u32, landscape: u32,
    left: u32, right: u32, top: u32, bottom: u32, scale: u32, across: u32) -> i32
{
    let layout = workbook::PageSetup { paper, landscape: landscape != 0,
        margins: [left,right,top,bottom], scale, fit_pages: 0, fit_axes: [0,0], across: across != 0 };
    count_or_error(WB.with(|w| w.borrow_mut().set_page_setup(sheet.min(u16::MAX as u32) as u16,layout)))
}

#[no_mangle]
pub extern "C" fn wb_tab_color(sheet: u32, rgb: u32) -> i32 {
    let color = (rgb != u32::MAX).then_some(rgb);
    count_or_error(WB.with(|w| w.borrow_mut().set_tab_color(sheet.min(u16::MAX as u32) as u16, color)))
}

#[no_mangle]
pub extern "C" fn wb_sheet_visibility(sheet: u32, hidden: u32) -> i32 {
    count_or_error(WB.with(|w| w.borrow_mut().set_tab_hidden(
        sheet.min(u16::MAX as u32) as u16, hidden!=0
    )))
}

#[no_mangle]
pub extern "C" fn wb_protect_sheet(sheet: u32, enabled: u32) -> i32 {
    count_or_error(WB.with(|w| w.borrow_mut().set_sheet_protection(
        sheet.min(u16::MAX as u32) as u16,enabled != 0)))
}

#[no_mangle]
pub extern "C" fn wb_protect_structure(enabled: u32) -> i32 {
    count_or_error(WB.with(|w| w.borrow_mut().set_structure_protection(enabled != 0)))
}

#[no_mangle]
pub extern "C" fn wb_add_sheet() -> i32 {
    count_or_error(WB.with(|w| w.borrow_mut().append_blank_sheets(1, "")))
}

/// Append one named sheet or a batch with generated names.
/// # Safety
/// The buffer must contain len readable UTF-8 bytes.
#[no_mangle]
pub unsafe extern "C" fn wb_append_sheets(count: u32, ptr: *const u8, len: usize) -> i32 {
    count_or_error(WB.with(|w| w.borrow_mut().append_blank_sheets(count as usize, input(ptr, len))))
}

#[no_mangle]
pub extern "C" fn wb_demo(rows: u32) -> i32 {
    // Release the current workbook first so its memory is reused rather than added to.
    wb_new();
    let mut wb = demo(rows);
    sync_now(&mut wb);
    let n = wb.formula_count();
    WB.with(|w| *w.borrow_mut() = wb);
    NOTE.with(|n| *n.borrow_mut() = None);
    n.min(i32::MAX as usize) as i32
}

/// Recalculates changed and volatile formulas along with their dependants.
#[no_mangle]
pub extern "C" fn wb_recalc() -> i32 {
    WB.with(|w| {
        let mut wb = w.borrow_mut();
        sync_now(&mut wb);
        wb.recalc().min(i32::MAX as usize) as i32
    })
}

#[no_mangle]
pub extern "C" fn wb_view_options(grid: u32, zeros: u32, color: u32, tabs: u32) -> i32 {
    WB.with(|w| w.borrow_mut().set_view_options(grid!=0, zeros!=0, Some(color), tabs!=0));
    0
}

#[no_mangle]
pub extern "C" fn wb_grid_options(grid: u32, zeros: u32, color: u32) -> i32 {
    WB.with(|w| w.borrow_mut().set_grid_options(grid != 0, zeros != 0, Some(color)));
    0
}

#[no_mangle]
pub extern "C" fn wb_display_options(grid: u32, zeros: u32) -> i32 {
    WB.with(|w| w.borrow_mut().set_display_options(grid != 0, zeros != 0));
    0
}

#[no_mangle]
pub extern "C" fn wb_set_calculation(enabled: u32, steps: u32, tolerance: f64,
                                    case_sensitive: u32, whole_cell: u32, mode: u32, manual: u32) -> i32 {
    use workbook::{CriteriaPattern, IterationSettings, MatchOptions};
    let pattern = match mode {
        0 => CriteriaPattern::RegularExpression,
        1 => CriteriaPattern::Literal,
        2 => CriteriaPattern::Wildcard,
        _ => return count_or_error(Err("Choose how to match search criteria.".into())),
    };
    WB.with(|w| {
        let mut wb = w.borrow_mut();
        sync_now(&mut wb);
        let iteration = (enabled != 0).then_some(IterationSettings { steps, tolerance });
        let matching = MatchOptions { case_sensitive: case_sensitive != 0, whole_cell: whole_cell != 0, pattern };
        count_or_error(wb.set_calculation_options(iteration, matching, manual == 0))
    })
}

#[no_mangle]
pub extern "C" fn wb_set_iteration(enabled: u32, steps: u32, tolerance: f64) -> i32 {
    WB.with(|w| {
        let mut wb = w.borrow_mut();
        sync_now(&mut wb);
        let settings = (enabled != 0).then_some(workbook::IterationSettings { steps, tolerance });
        count_or_error(wb.set_iteration(settings))
    })
}

/// # Safety
/// The input must contain len readable bytes of UTF-8.
#[no_mangle]
pub unsafe extern "C" fn wb_description(ptr:*const u8,len:usize)->i32 {
    count_or_error(WB.with(|w|{
        let [title,subject,comments,keywords]:[&str;4]=input(ptr,len).split('\0').collect::<Vec<_>>()
            .try_into().map_err(|_|"Invalid document properties.")?;
        w.borrow_mut().set_description(workbook::DocumentDescription {
            title:title.into(),subject:subject.into(),comments:comments.into(),keywords:keywords.into(),
        })
    }))
}

#[no_mangle]
pub extern "C" fn wb_use_openoffice_417(enabled: u32) -> i32 {
    WB.with(|w| {
        let mut wb = w.borrow_mut();
        sync_now(&mut wb);
        wb.set_openoffice_417(enabled != 0).min(i32::MAX as usize) as i32
    })
}

#[no_mangle]
pub extern "C" fn wb_recalc_all() -> i32 {
    WB.with(|w| {
        let mut wb = w.borrow_mut();
        sync_now(&mut wb);
        wb.recalc_all().min(i32::MAX as usize) as i32
    })
}
