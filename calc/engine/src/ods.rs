// OpenDocument Spreadsheet (.ods) reading and writing.
use crate::eval::result_fmt;
use crate::formula::{self, Expr, MAX_COL, MAX_ROW};
use crate::value::{self, Fmt, Value};
use crate::workbook::{Area, Cell, Workbook};
use crate::xml::{self, Ev, Reader};
use crate::zip;
use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};

const MAX_XML: usize = 384 << 20;
const MAX_CELLS: usize = 5_000_000;
const MIME: &str = "application/vnd.oasis.opendocument.spreadsheet";
// Sections whose tables and rows are not sheet content; the reader and the patcher must agree.
const SKIPPED: &[&str] = &[
    "table:tracked-changes",
    "table:shapes",
    "office:forms",
    "table:data-pilot-tables",
    "table:database-ranges",
    "table:content-validations",
    "table:dde-links",
    "office:automatic-styles",
    "office:font-face-decls",
    "office:scripts",
];

pub struct Loaded {
    pub wb: Workbook,
    // Formulas whose stored result could be compared with this engine's result.
    pub compared: usize,
    pub differing: usize,
    // Formulas not compared: they use or depend on something this build does not
    // evaluate, or on a value that changes with every calculation (such as today's date).
    pub unsupported: usize,
}

enum Data {
    Value(Cell),
    Formula { body: String, odf: bool, fmt: Fmt, cached: Option<Value> },
}

struct RowCell {
    col: u32,
    repeat: u32,
    data: Data,
}

struct Pending {
    sheet: u16,
    row: u32,
    col: u32,
    body: String,
    odf: bool,
    fmt: Fmt,
    cached: Option<Value>,
}

pub fn load(bytes: &[u8]) -> Result<Loaded, String> {
    let pkg = zip::Zip::open(bytes).map_err(|e| format!("This is not an OpenDocument file: {}.", e))?;
    if let Some(m) = pkg.read("META-INF/manifest.xml", 16 << 20)? {
        if String::from_utf8_lossy(&m).contains("encryption-data") {
            return Err("This document is password-protected. Encrypted documents cannot be opened here yet.".to_string());
        }
    }
    if let Some(m) = pkg.read("mimetype", 1024)? {
        let kind = String::from_utf8_lossy(&m).trim().to_string();
        if !kind.starts_with(MIME) {
            return Err(format!("This is an OpenDocument file, but not a spreadsheet ({}).", kind));
        }
    }
    let content = pkg.read("content.xml", MAX_XML)?.ok_or("This package has no content.xml, so it is not an OpenDocument file.")?;
    let text = std::str::from_utf8(&content).map_err(|_| "The document content is not valid UTF-8.")?;
    parse_content(text)
}

fn parse_date(s: &str) -> Option<i64> {
    let date = s.split('T').next()?;
    let (negative, date) = match date.strip_prefix('-') {
        Some(d) => (true, d),
        None => (false, date),
    };
    let mut p = date.split('-');
    let y: i64 = p.next()?.parse().ok()?;
    let m: i64 = p.next()?.parse().ok()?;
    let d: i64 = p.next()?.parse().ok()?;
    if p.next().is_none() && y <= 32767 && (1..=12).contains(&m) && (1..=31).contains(&d) {
        Some(value::days_from_civil(if negative { -y } else { y }, m, d))
    } else {
        None
    }
}

// ISO 8601 duration as written for time cells, e.g. PT12H30M15.5S.
fn parse_duration(s: &str) -> Option<f64> {
    let mut rest = s.strip_prefix("PT")?;
    let mut secs = 0.0;
    for (unit, scale) in [('H', 3600.0), ('M', 60.0), ('S', 1.0)] {
        if let Some(i) = rest.find(unit) {
            secs += rest[..i].parse::<f64>().ok()? * scale;
            rest = &rest[i + 1..];
        }
    }
    if rest.is_empty() && secs.is_finite() {
        Some(secs / 86400.0)
    } else {
        None
    }
}

#[derive(Default)]
struct CellAttrs<'a> {
    repeat: u32,
    kind: Option<&'a str>,
    value: Option<&'a str>,
    date: Option<&'a str>,
    time: Option<&'a str>,
    boolean: Option<&'a str>,
    string: Option<&'a str>,
    formula: Option<&'a str>,
}

fn build(a: &CellAttrs, text: String, null_date: i64) -> Result<Option<Data>, String> {
    let number = |fmt: Fmt| -> Result<Option<(Value, Fmt)>, String> {
        let raw = a.value.unwrap_or("");
        match raw.parse::<f64>() {
            Ok(n) if n.is_finite() => Ok(Some((Value::Num(n), fmt))),
            _ => Err(format!("A cell holds \"{}\" where a number is required.", raw)),
        }
    };
    let typed: Option<(Value, Fmt)> = match a.kind {
        Some("float") => number(Fmt::General)?,
        Some("percentage") => number(Fmt::Percent)?,
        Some("currency") => number(Fmt::Currency)?,
        Some("boolean") => Some((Value::Bool(a.boolean == Some("true")), Fmt::Bool)),
        Some("date") => {
            let raw = a.date.unwrap_or("");
            let day = parse_date(raw).ok_or_else(|| format!("A cell holds \"{}\" where a date is required.", raw))?;
            let serial = (day - null_date) as f64;
            match raw.split_once('T') {
                Some((_, t)) => {
                    let frac = value::parse_time(t.trim_end_matches('Z')).unwrap_or(0.0);
                    Some((Value::Num(serial + frac), Fmt::DateTime))
                }
                None => Some((Value::Num(serial), Fmt::Date)),
            }
        }
        Some("time") => {
            let raw = a.time.unwrap_or("");
            let frac = parse_duration(raw).ok_or_else(|| format!("A cell holds \"{}\" where a time is required.", raw))?;
            Some((Value::Num(frac), Fmt::Time))
        }
        Some("string") => {
            let s = match a.string {
                Some(s) => xml::unescape(s).into_owned(),
                None => text.clone(),
            };
            Some((Value::Text(s.into()), Fmt::General))
        }
        _ => {
            if text.is_empty() {
                None
            } else {
                Some((Value::Text(text.as_str().into()), Fmt::General))
            }
        }
    };
    if let Some(raw) = a.formula {
        let f = xml::unescape(raw);
        let (body, odf) = if let Some(b) = f.strip_prefix("of:=").or_else(|| f.strip_prefix("oooc:=")) {
            (b, true)
        } else if let Some(b) = f.strip_prefix('=') {
            (b, true)
        } else if let Some(i) = f.find(":=") {
            (&f[i + 2..], false)
        } else {
            (&*f, true)
        };
        // An error result is stored as its display text, not as a typed value.
        let cached = match value::err_from_string(&text) {
            Some(code) => Some(Value::Err(code)),
            None => typed.as_ref().map(|t| t.0.clone()),
        };
        let fmt = typed.map(|t| t.1).unwrap_or(Fmt::General);
        return Ok(Some(Data::Formula { body: body.to_string(), odf, fmt, cached }));
    }
    Ok(match typed {
        Some((Value::Num(n), fmt)) => Some(Data::Value(Cell::Num(n, fmt))),
        Some((Value::Bool(b), fmt)) => Some(Data::Value(Cell::Num(b as u8 as f64, fmt))),
        Some((Value::Text(s), _)) if !s.is_empty() => Some(Data::Value(Cell::Text(s))),
        _ => None,
    })
}

// Reads the text paragraphs of a cell up to its end tag.
fn read_cell_text(rd: &mut Reader) -> Result<String, String> {
    let mut depth = 1;
    let mut text = String::new();
    let mut paragraphs = 0;
    loop {
        match rd.next()?.ok_or("The document ends inside a cell.")? {
            Ev::Start { name, attrs, empty } => match name {
                "text:p" | "text:h" => {
                    if depth == 1 {
                        if paragraphs > 0 {
                            text.push('\n');
                        }
                        paragraphs += 1;
                    }
                    if !empty {
                        depth += 1;
                    }
                }
                "text:s" => {
                    let n = xml::attr(attrs, "text:c").and_then(|c| c.parse::<usize>().ok()).unwrap_or(1);
                    text.extend(std::iter::repeat(' ').take(n.min(65535)));
                    if !empty {
                        depth += 1;
                    }
                }
                "text:tab" | "text:line-break" => {
                    text.push(if name == "text:tab" { '\t' } else { '\n' });
                    if !empty {
                        depth += 1;
                    }
                }
                n if n.starts_with("text:") && depth > 1 => {
                    if !empty {
                        depth += 1;
                    }
                }
                _ => {
                    if !empty {
                        rd.skip()?;
                    }
                }
            },
            Ev::End { .. } => {
                depth -= 1;
                if depth == 0 {
                    return Ok(text);
                }
            }
            Ev::Text(t) => {
                if depth > 1 {
                    text.push_str(&xml::unescape(t));
                }
            }
            Ev::CData(t) => {
                if depth > 1 {
                    text.push_str(t);
                }
            }
        }
    }
}

fn read_row(rd: &mut Reader, null_date: i64) -> Result<Vec<RowCell>, String> {
    let mut out = Vec::new();
    let mut col: u32 = 0;
    loop {
        match rd.next()?.ok_or("The document ends inside a table row.")? {
            Ev::Start { name, attrs, empty } if name == "table:table-cell" || name == "table:covered-table-cell" => {
                let mut a = CellAttrs { repeat: 1, ..Default::default() };
                for (k, v) in xml::attrs(attrs) {
                    match k {
                        "table:number-columns-repeated" => a.repeat = v.parse().unwrap_or(1).max(1),
                        "office:value-type" => a.kind = Some(v),
                        "office:value" => a.value = Some(v),
                        "office:date-value" => a.date = Some(v),
                        "office:time-value" => a.time = Some(v),
                        "office:boolean-value" => a.boolean = Some(v),
                        "office:string-value" => a.string = Some(v),
                        "table:formula" => a.formula = Some(v),
                        _ => {}
                    }
                }
                let text = if empty { String::new() } else { read_cell_text(rd)? };
                if let Some(data) = build(&a, text, null_date)? {
                    out.push(RowCell { col, repeat: a.repeat, data });
                }
                col = col.saturating_add(a.repeat);
            }
            Ev::Start { empty: false, .. } => rd.skip()?,
            Ev::End { name } if name == "table:table-row" => return Ok(out),
            Ev::End { .. } => return Err("The document's table structure is damaged.".to_string()),
            _ => {}
        }
    }
}

fn parse_content(text: &str) -> Result<Loaded, String> {
    let mut wb = Workbook::empty();
    let mut rd = Reader::new(text);
    let mut pending: Vec<Pending> = Vec::new();
    let mut names: Vec<(String, String)> = Vec::new();
    let mut sheet: Option<u16> = None;
    let mut row: u32 = 0;
    let mut cells = 0usize;

    while let Some(ev) = rd.next()? {
        match ev {
            Ev::Start { name, attrs, empty } => match name {
                "table:null-date" => {
                    if let Some(day) = xml::attr(attrs, "table:date-value").and_then(|v| parse_date(&v)) {
                        wb.null_date = day;
                    }
                }
                "table:calculation-settings" => {
                    wb.case_sensitive = xml::attr(attrs, "table:case-sensitive").as_deref() != Some("false");
                }
                "table:table" => {
                    if sheet.is_some() {
                        if !empty {
                            rd.skip()?;
                        }
                        continue;
                    }
                    let wanted = xml::attr(attrs, "table:name").unwrap_or_default();
                    let idx = match wb.add_sheet(&wanted) {
                        Ok(i) => i,
                        Err(_) => wb.add_default_sheet()?,
                    };
                    let sh = &mut wb.sheets[idx as usize];
                    sh.protected = xml::attr(attrs, "table:protected").as_deref() == Some("true");
                    sh.protection_key = xml::attr(attrs, "table:protection-key").map(|k| k.into_owned());
                    row = 0;
                    if !empty {
                        sheet = Some(idx);
                    }
                }
                "table:table-row" if sheet.is_some() => {
                    let repeat: u32 = xml::attr(attrs, "table:number-rows-repeated")
                        .and_then(|v| v.parse().ok())
                        .unwrap_or(1)
                        .max(1);
                    if !empty {
                        let s = sheet.unwrap_or(0);
                        let row_cells = read_row(&mut rd, wb.null_date)?;
                        let copies = if row_cells.is_empty() { 0 } else { repeat };
                        'rows: for rr in 0..copies {
                            let r = match row.checked_add(rr) {
                                Some(r) if r < MAX_ROW => r,
                                _ => break 'rows,
                            };
                            for rc in &row_cells {
                                for k in 0..rc.repeat {
                                    let c = match rc.col.checked_add(k) {
                                        Some(c) if c < MAX_COL => c,
                                        _ => break,
                                    };
                                    cells += 1;
                                    if cells > MAX_CELLS {
                                        return Err(format!(
                                            "This document has more than {} filled cells, which is more than this build opens.",
                                            MAX_CELLS
                                        ));
                                    }
                                    match &rc.data {
                                        Data::Value(cell) => wb.put_value(s, r, c, cell.clone()),
                                        Data::Formula { body, odf, fmt, cached } => pending.push(Pending {
                                            sheet: s,
                                            row: r,
                                            col: c,
                                            body: body.clone(),
                                            odf: *odf,
                                            fmt: *fmt,
                                            cached: cached.clone(),
                                        }),
                                    }
                                }
                            }
                        }
                    }
                    row = row.saturating_add(repeat);
                }
                "table:named-range" => {
                    if let (Some(n), Some(a)) = (xml::attr(attrs, "table:name"), xml::attr(attrs, "table:cell-range-address")) {
                        names.push((n.into_owned(), a.into_owned()));
                    }
                }
                "table:named-expression" => {
                    if let Some(n) = xml::attr(attrs, "table:name") {
                        wb.unsupported_names.push(n.to_uppercase());
                    }
                }
                n if SKIPPED.contains(&n) => {
                    if !empty {
                        rd.skip()?;
                    }
                }
                _ => {}
            },
            Ev::End { name: "table:table" } => sheet = None,
            _ => {}
        }
    }
    if wb.sheets.is_empty() {
        return Err("This document contains no sheets.".to_string());
    }

    for (name, addr) in names {
        let area = match formula::parse_odf_address(&addr, &|n| wb.sheet_index(n)) {
            Some((a, b)) if a.sheet >= 0 => wb.area(&a, &b, a.sheet as u16),
            _ => None,
        };
        match area {
            Some(area) => wb.define_name(&name, area),
            None => wb.unsupported_names.push(name.to_uppercase()),
        }
    }

    for p in pending {
        let (expr, src) = match wb.compile(&p.body, p.odf) {
            Ok(e) => (e, None),
            Err(code) => (Expr::Err(code), Some(p.body.into_boxed_str())),
        };
        let fmt = if p.fmt == Fmt::General { result_fmt(&expr) } else { p.fmt };
        wb.put_formula(p.sheet, p.row, p.col, expr, src, fmt, p.cached);
    }
    wb.recalc_all();

    let (mut compared, mut differing, mut unsupported) = (0, 0, 0);
    let excluded = not_comparable(&mut wb);
    for (i, f) in wb.formulas.iter().enumerate() {
        if !excluded[i] {
            if let Some(stored) = &f.cached {
                compared += 1;
                if !same_result(stored, &f.value) {
                    differing += 1;
                }
            }
        } else {
            unsupported += 1;
        }
    }
    wb.tracking = true;
    Ok(Loaded { wb, compared, differing, unsupported })
}

// Formulas whose result cannot fairly be compared with the stored one: they use, or
// depend on, a feature this build lacks or a value that changes on every calculation.
pub fn not_comparable(wb: &mut Workbook) -> Vec<bool> {
    let names = wb.unsupported_names.clone();
    wb.closure_of(&|f| {
        let mut lacking = f.expr.has_unsupported() || f.expr.is_volatile();
        if !names.is_empty() {
            f.expr.walk(&mut |e| {
                if let Expr::Name(n) = e {
                    lacking |= names.contains(&n.to_uppercase());
                }
            });
        }
        lacking
    })
}

// Whether a recalculated result agrees with the result stored in the file.
pub fn same_result(stored: &Value, ours: &Value) -> bool {
    let as_num = |v: &Value| match v {
        Value::Num(n) => Some(*n),
        Value::Bool(b) => Some(*b as u8 as f64),
        _ => None,
    };
    match (stored, ours) {
        (Value::Text(a), Value::Text(b)) => a == b,
        (Value::Err(a), Value::Err(b)) => a == b,
        _ => match (as_num(stored), as_num(ours)) {
            (Some(a), Some(b)) => a == b || (a - b).abs() <= 1e-9 * a.abs().max(b.abs()).max(1e-3),
            _ => false,
        },
    }
}

fn write_text(text: &str, out: &mut String) {
    for para in text.split('\n') {
        out.push_str("<text:p>");
        let chars: Vec<char> = para.chars().collect();
        let mut i = 0;
        while i < chars.len() {
            let c = chars[i];
            if c == ' ' {
                let mut n = 1;
                while i + n < chars.len() && chars[i + n] == ' ' {
                    n += 1;
                }
                // A single space between words is literal; edge or repeated spaces need text:s.
                if n == 1 && i > 0 && i + 1 < chars.len() {
                    out.push(' ');
                } else if i > 0 && i + n < chars.len() {
                    out.push(' ');
                    out.push_str(&format!("<text:s text:c=\"{}\"/>", n - 1));
                } else {
                    out.push_str(&format!("<text:s text:c=\"{}\"/>", n));
                }
                i += n;
            } else if c == '\t' {
                out.push_str("<text:tab/>");
                i += 1;
            } else {
                let mut buf = [0u8; 4];
                xml::escape(c.encode_utf8(&mut buf), out);
                i += 1;
            }
        }
        out.push_str("</text:p>");
    }
}

fn attr(name: &str, value: &str, out: &mut String) {
    out.push(' ');
    out.push_str(name);
    out.push_str("=\"");
    xml::escape(value, out);
    out.push('"');
}

fn duration(serial: f64) -> String {
    let total = (serial.abs() * 86400.0).round() as i64;
    format!("PT{:02}H{:02}M{:02}S", total / 3600, (total / 60) % 60, total % 60)
}

fn style_attr(wanted: bool, name: &str, out: &mut String) {
    if wanted {
        attr("table:style-name", name, out);
    }
}

// Writes the typed-value attributes and display text of one cell. `style` adds one of
// this writer's own cell styles so dates, times and percentages display as such.
fn write_value(v: &Value, fmt: Fmt, null_date: i64, style: bool, out: &mut String) {
    match v {
        Value::Num(n) => {
            let n = *n;
            match fmt {
                Fmt::Bool => {
                    style_attr(style, "ow_bool", out);
                    attr("office:value-type", "boolean", out);
                    attr("office:boolean-value", if n != 0.0 { "true" } else { "false" }, out);
                }
                Fmt::Date | Fmt::DateTime if value::serial_to_ymd(n, null_date).is_some() => {
                    let iso = if fmt == Fmt::Date {
                        value::fmt_date(n, null_date)
                    } else {
                        value::fmt_datetime(n, null_date, 'T')
                    };
                    style_attr(style, if fmt == Fmt::Date { "ow_date" } else { "ow_datetime" }, out);
                    attr("office:value-type", "date", out);
                    attr("office:date-value", &iso, out);
                }
                Fmt::Time => {
                    style_attr(style, "ow_time", out);
                    attr("office:value-type", "time", out);
                    attr("office:time-value", &duration(n), out);
                }
                Fmt::Percent => {
                    style_attr(style, "ow_percent", out);
                    attr("office:value-type", "percentage", out);
                    attr("office:value", &n.to_string(), out);
                }
                Fmt::Currency => {
                    style_attr(style, "ow_currency", out);
                    attr("office:value-type", "currency", out);
                    attr("office:value", &n.to_string(), out);
                }
                _ => {
                    attr("office:value-type", "float", out);
                    attr("office:value", &n.to_string(), out);
                }
            }
            out.push('>');
            write_text(&value::format_num(n, fmt, null_date), out);
        }
        Value::Bool(b) => {
            style_attr(style, "ow_bool", out);
            attr("office:value-type", "boolean", out);
            attr("office:boolean-value", if *b { "true" } else { "false" }, out);
            out.push('>');
            write_text(if *b { "TRUE" } else { "FALSE" }, out);
        }
        Value::Text(s) => {
            attr("office:value-type", "string", out);
            out.push('>');
            write_text(s, out);
        }
        Value::Err(code) => {
            // OpenOffice stores an error result as the number 0 with the error as display text.
            attr("office:value-type", "float", out);
            attr("office:value", "0", out);
            out.push('>');
            write_text(&value::err_string(*code), out);
        }
        Value::Empty => out.push('>'),
    }
}

const NAMESPACES: &str = concat!(
    " xmlns:office=\"urn:oasis:names:tc:opendocument:xmlns:office:1.0\"",
    " xmlns:style=\"urn:oasis:names:tc:opendocument:xmlns:style:1.0\"",
    " xmlns:text=\"urn:oasis:names:tc:opendocument:xmlns:text:1.0\"",
    " xmlns:table=\"urn:oasis:names:tc:opendocument:xmlns:table:1.0\"",
    " xmlns:number=\"urn:oasis:names:tc:opendocument:xmlns:datastyle:1.0\"",
    " xmlns:meta=\"urn:oasis:names:tc:opendocument:xmlns:meta:1.0\"",
    " xmlns:of=\"urn:oasis:names:tc:opendocument:xmlns:of:1.2\"",
    " office:version=\"1.2\""
);

// This writer's own number formats and cell styles, prefixed so they cannot clash with a document's.
const STYLE_DEFS: &str = concat!(
    "<number:date-style style:name=\"owN_date\"><number:year number:style=\"long\"/><number:text>-</number:text>",
    "<number:month number:style=\"long\"/><number:text>-</number:text><number:day number:style=\"long\"/></number:date-style>",
    "<number:date-style style:name=\"owN_datetime\"><number:year number:style=\"long\"/><number:text>-</number:text>",
    "<number:month number:style=\"long\"/><number:text>-</number:text><number:day number:style=\"long\"/><number:text> </number:text>",
    "<number:hours number:style=\"long\"/><number:text>:</number:text><number:minutes number:style=\"long\"/>",
    "<number:text>:</number:text><number:seconds number:style=\"long\"/></number:date-style>",
    "<number:time-style style:name=\"owN_time\" number:truncate-on-overflow=\"false\"><number:hours number:style=\"long\"/>",
    "<number:text>:</number:text><number:minutes number:style=\"long\"/><number:text>:</number:text>",
    "<number:seconds number:style=\"long\"/></number:time-style>",
    "<number:percentage-style style:name=\"owN_percent\"><number:number number:decimal-places=\"2\" number:min-integer-digits=\"1\"/>",
    "<number:text>%</number:text></number:percentage-style>",
    "<number:number-style style:name=\"owN_currency\"><number:number number:decimal-places=\"2\" number:min-integer-digits=\"1\"/>",
    "</number:number-style>",
    "<number:boolean-style style:name=\"owN_bool\"><number:boolean/></number:boolean-style>",
    "<style:style style:name=\"ow_date\" style:family=\"table-cell\" style:parent-style-name=\"Default\" style:data-style-name=\"owN_date\"/>",
    "<style:style style:name=\"ow_datetime\" style:family=\"table-cell\" style:parent-style-name=\"Default\" style:data-style-name=\"owN_datetime\"/>",
    "<style:style style:name=\"ow_time\" style:family=\"table-cell\" style:parent-style-name=\"Default\" style:data-style-name=\"owN_time\"/>",
    "<style:style style:name=\"ow_percent\" style:family=\"table-cell\" style:parent-style-name=\"Default\" style:data-style-name=\"owN_percent\"/>",
    "<style:style style:name=\"ow_currency\" style:family=\"table-cell\" style:parent-style-name=\"Default\" style:data-style-name=\"owN_currency\"/>",
    "<style:style style:name=\"ow_bool\" style:family=\"table-cell\" style:parent-style-name=\"Default\" style:data-style-name=\"owN_bool\"/>"
);

fn address(wb: &Workbook, a: &Area, out: &mut String) {
    let name = &wb.sheets[a.sheet as usize].name;
    out.push_str(&format!("$'{}'.${}${}", name.replace('\'', "''"), formula::col_name(a.c1), a.r1 + 1));
    if !a.is_cell() {
        out.push_str(&format!(":.${}${}", formula::col_name(a.c2), a.r2 + 1));
    }
}

// Writes one sheet from the model alone (no formatting beyond this writer's own styles).
fn write_table(wb: &Workbook, sheet: usize, prefix: &str, out: &mut String) {
    let sh = &wb.sheets[sheet];
    out.push_str("<table:table");
    attr("table:name", &sh.name, out);
    if sh.protected {
        attr("table:protected", "true", out);
        if let Some(key) = &sh.protection_key {
            attr("table:protection-key", key, out);
        }
    }
    out.push('>');
    let (_, used_cols) = sh.extent();
    out.push_str(&format!("<table:table-column table:number-columns-repeated=\"{}\"/>", used_cols.max(1)));

    let mut cells: Vec<(u32, u32, &Cell)> = Vec::new();
    for (c, col) in sh.cols.iter().enumerate() {
        cells.extend(col.rows.iter().zip(&col.cells).map(|(r, cell)| (*r, c as u32, cell)));
    }
    cells.sort_by_key(|x| (x.0, x.1));

    let mut next_row = 0;
    let mut i = 0;
    while i < cells.len() {
        let r = cells[i].0;
        if r > next_row {
            out.push_str(&format!(
                "<table:table-row table:number-rows-repeated=\"{}\"><table:table-cell/></table:table-row>",
                r - next_row
            ));
        }
        out.push_str("<table:table-row>");
        let mut next_col = 0;
        while i < cells.len() && cells[i].0 == r {
            let (_, c, cell) = cells[i];
            if c > next_col {
                out.push_str(&format!("<table:table-cell table:number-columns-repeated=\"{}\"/>", c - next_col));
            }
            out.push_str("<table:table-cell");
            write_cell(wb, cell, prefix, true, true, out);
            out.push_str("</table:table-cell>");
            next_col = c + 1;
            i += 1;
        }
        out.push_str("</table:table-row>");
        next_row = r + 1;
    }
    if cells.is_empty() {
        out.push_str("<table:table-row><table:table-cell/></table:table-row>");
    }
    out.push_str("</table:table>");
}

// Attributes, closing '>' and text of a cell; `with_result` is false when the engine's
// result for a formula should not be stored (it uses something not supported here).
fn write_cell(wb: &Workbook, cell: &Cell, prefix: &str, style: bool, with_result: bool, out: &mut String) {
    match cell {
        Cell::Num(n, fmt) => write_value(&Value::Num(*n), *fmt, wb.null_date, style, out),
        Cell::Text(s) => write_value(&Value::Text(s.clone()), Fmt::General, wb.null_date, style, out),
        Cell::Formula(f) => {
            let fc = &wb.formulas[*f as usize];
            attr("table:formula", &format!("{}{}", prefix, wb.formula_text(fc, true)), out);
            if with_result {
                write_value(&fc.value, fc.fmt, wb.null_date, style, out);
            } else {
                out.push('>');
            }
        }
    }
}

fn content_xml(wb: &Workbook) -> String {
    let mut out = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<office:document-content");
    out.push_str(NAMESPACES);
    out.push_str("><office:automatic-styles>");
    out.push_str(STYLE_DEFS);
    out.push_str("</office:automatic-styles>");
    out.push_str("<office:body><office:spreadsheet><table:calculation-settings");
    if !wb.case_sensitive {
        attr("table:case-sensitive", "false", &mut out);
    }
    out.push_str("><table:null-date");
    let (y, m, d) = value::civil_from_days(wb.null_date);
    attr("table:date-value", &format!("{:04}-{:02}-{:02}", y, m, d), &mut out);
    out.push_str("/></table:calculation-settings>");

    for s in 0..wb.sheets.len() {
        write_table(wb, s, "of:=", &mut out);
    }

    if !wb.names.is_empty() {
        out.push_str("<table:named-expressions>");
        for (name, area) in &wb.names {
            out.push_str("<table:named-range");
            attr("table:name", name, &mut out);
            let mut base = String::new();
            address(wb, &Area { r2: area.r1, c2: area.c1, ..*area }, &mut base);
            attr("table:base-cell-address", &base, &mut out);
            let mut range = String::new();
            address(wb, area, &mut range);
            attr("table:cell-range-address", &range, &mut out);
            out.push_str("/>");
        }
        out.push_str("</table:named-expressions>");
    }
    out.push_str("</office:spreadsheet></office:body></office:document-content>");
    out
}

pub fn save(wb: &Workbook) -> Vec<u8> {
    let content = content_xml(wb);
    let styles = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<office:document-styles{}><office:styles>\
         <style:style style:name=\"Default\" style:family=\"table-cell\"/></office:styles></office:document-styles>",
        NAMESPACES
    );
    let meta = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<office:document-meta{}><office:meta>\
         <meta:generator>openoffice-web calc slice/0.1</meta:generator></office:meta></office:document-meta>",
        NAMESPACES
    );
    let manifest = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <manifest:manifest xmlns:manifest=\"urn:oasis:names:tc:opendocument:xmlns:manifest:1.0\" manifest:version=\"1.2\">\
         <manifest:file-entry manifest:full-path=\"/\" manifest:version=\"1.2\" manifest:media-type=\"{}\"/>\
         <manifest:file-entry manifest:full-path=\"content.xml\" manifest:media-type=\"text/xml\"/>\
         <manifest:file-entry manifest:full-path=\"styles.xml\" manifest:media-type=\"text/xml\"/>\
         <manifest:file-entry manifest:full-path=\"meta.xml\" manifest:media-type=\"text/xml\"/>\
         </manifest:manifest>",
        MIME
    );
    zip::write(&[
        ("mimetype", MIME.as_bytes(), true),
        ("content.xml", content.as_bytes(), false),
        ("styles.xml", styles.as_bytes(), false),
        ("meta.xml", meta.as_bytes(), false),
        ("META-INF/manifest.xml", manifest.as_bytes(), false),
    ])
}

// The package a workbook was opened from, kept so that saving changes only what was edited.
pub struct Original {
    pub package: Vec<u8>,
    pub sheets: usize,
}

#[derive(Clone, Copy, PartialEq)]
enum Mode {
    // The user changed the cell: replace its content.
    Edited,
    // A formula whose result changed: keep the formula, store the new result.
    Refresh,
    // A formula this build cannot evaluate whose inputs changed: drop the stale stored result.
    Strip,
}

const VALUE_ATTRS: &[&str] = &[
    "office:value-type",
    "office:value",
    "office:date-value",
    "office:time-value",
    "office:boolean-value",
    "office:string-value",
    "office:currency",
    "calcext:value-type",
    "table:number-columns-repeated",
];
const FORMULA_ATTRS: &[&str] =
    &["table:formula", "table:number-matrix-columns-spanned", "table:number-matrix-rows-spanned"];
const BEFORE_TEXT: &[&str] = &["table:cell-range-source", "office:annotation", "table:detective"];

// Writes `<name` and the attributes not rejected by `drop`, leaving the tag open.
fn start_tag(name: &str, attrs: &str, drop: &dyn Fn(&str) -> bool, out: &mut String) {
    out.push('<');
    out.push_str(name);
    for (k, v) in xml::attrs(attrs) {
        if drop(k) {
            continue;
        }
        out.push(' ');
        out.push_str(k);
        out.push_str("=\"");
        if v.contains('"') {
            out.push_str(&v.replace('"', "&quot;"));
        } else {
            out.push_str(v);
        }
        out.push('"');
    }
}

fn repeat_attr(name: &str, n: u32, out: &mut String) {
    if n > 1 {
        attr(name, &n.to_string(), out);
    }
}

fn copy_row(attrs: &str, n: u32, inner: &str, out: &mut String) {
    start_tag("table:table-row", attrs, &|k| k == "table:number-rows-repeated", out);
    repeat_attr("table:number-rows-repeated", n, out);
    out.push('>');
    out.push_str(inner);
    out.push_str("</table:table-row>");
}

fn copy_cell(name: &str, attrs: &str, inner: &str, empty: bool, n: u32, out: &mut String) {
    start_tag(name, attrs, &|k| k == "table:number-columns-repeated", out);
    repeat_attr("table:number-columns-repeated", n, out);
    if empty {
        out.push_str("/>");
    } else {
        out.push('>');
        out.push_str(inner);
        out.push_str("</");
        out.push_str(name);
        out.push('>');
    }
}

// Copies a cell's child elements that are not its text: comments, drawings and the like.
fn keep_children(inner: &str, before_text: bool, out: &mut String) -> Result<(), String> {
    let mut rd = Reader::new(inner);
    loop {
        let at = rd.pos();
        let Some(ev) = rd.next()? else { return Ok(()) };
        if let Ev::Start { name, empty, .. } = ev {
            if !empty {
                rd.skip()?;
            }
            if !name.starts_with("text:") && BEFORE_TEXT.contains(&name) == before_text {
                out.push_str(&inner[at..rd.pos()]);
            }
        }
    }
}

// Content between an element's start tag (ending at `body`) and its end tag (ending at `end`).
fn element_body(text: &str, body: usize, end: usize, empty: bool) -> &str {
    if empty {
        ""
    } else {
        &text[body..text[..end].rfind("</").unwrap_or(end).max(body)]
    }
}

// Which cell styles show their number as a date, time, percentage, currency or truth value.
// OpenOffice drops such a format on loading when the stored value is of another type, so an
// edited cell has to be written in the type its style expects.
fn style_kinds(sources: &[&str]) -> HashMap<String, Fmt> {
    let mut data: HashMap<String, Fmt> = HashMap::new();
    // Cell style -> (its number style, its parent style).
    let mut cells: HashMap<String, (Option<String>, Option<String>)> = HashMap::new();
    for src in sources {
        let mut rd = Reader::new(src);
        while let Ok(Some(ev)) = rd.next() {
            let Ev::Start { name, attrs, empty } = ev else { continue };
            let kind = match name {
                "number:currency-style" => Some(Fmt::Currency),
                "number:percentage-style" => Some(Fmt::Percent),
                "number:date-style" => Some(Fmt::Date),
                "number:time-style" => Some(Fmt::Time),
                "number:boolean-style" => Some(Fmt::Bool),
                _ => None,
            };
            if let Some(kind) = kind {
                if let Some(n) = xml::attr(attrs, "style:name") {
                    data.insert(n.into_owned(), kind);
                }
                if !empty && rd.skip().is_err() {
                    break;
                }
            } else if name == "style:style" && xml::attr(attrs, "style:family").as_deref() == Some("table-cell") {
                if let Some(n) = xml::attr(attrs, "style:name") {
                    let number = xml::attr(attrs, "style:data-style-name").map(|v| v.into_owned());
                    let parent = xml::attr(attrs, "style:parent-style-name").map(|v| v.into_owned());
                    cells.insert(n.into_owned(), (number, parent));
                }
            }
        }
    }
    let mut kinds = HashMap::new();
    for name in cells.keys() {
        let mut current = name;
        for _ in 0..16 {
            let Some((number, parent)) = cells.get(current) else { break };
            if let Some(number) = number {
                if let Some(kind) = data.get(number) {
                    kinds.insert(name.clone(), *kind);
                }
                break;
            }
            let Some(parent) = parent else { break };
            current = parent;
        }
    }
    kinds
}

// Finds the cell style (its own, or its column's default) of each cell of the original file
// whose format now belongs to another cell.
fn collect_styles(xml: &str, wb: &Workbook) -> HashMap<u64, String> {
    let mut wanted: HashMap<u16, BTreeMap<u32, Vec<u32>>> = HashMap::new();
    for key in wb.style_origins() {
        let (s, r, c) = ((key >> 32) as u16, (key & 0xf_ffff) as u32, ((key >> 20) & 0xfff) as u32);
        wanted.entry(s).or_default().entry(r).or_default().push(c);
    }
    let mut found = HashMap::new();
    if wanted.is_empty() {
        return found;
    }
    let mut rd = Reader::new(xml);
    let mut sheet: Option<u16> = None;
    let mut seen = 0u16;
    let mut row = 0u32;
    let mut columns: Vec<(u32, String)> = Vec::new();
    let repeated = |attrs: &str, name: &str| -> u32 { xml::attr(attrs, name).and_then(|v| v.parse().ok()).unwrap_or(1).max(1) };
    while let Ok(Some(ev)) = rd.next() {
        match ev {
            Ev::Start { name: "table:table", empty, .. } => {
                if sheet.is_some() {
                    if !empty && rd.skip().is_err() {
                        break;
                    }
                    continue;
                }
                if !empty {
                    sheet = Some(seen);
                }
                seen += 1;
                row = 0;
                columns.clear();
            }
            Ev::End { name: "table:table" } => sheet = None,
            Ev::Start { name: "table:table-column", attrs, .. } if sheet.is_some() => {
                let end = columns.last().map_or(0, |c| c.0).saturating_add(repeated(attrs, "table:number-columns-repeated"));
                columns.push((end, xml::attr(attrs, "table:default-cell-style-name").map_or(String::new(), |s| s.into_owned())));
            }
            Ev::Start { name: "table:table-row", attrs, empty } if sheet.is_some() => {
                let repeat = repeated(attrs, "table:number-rows-repeated");
                let body = rd.pos();
                if !empty && rd.skip().is_err() {
                    break;
                }
                let last = row.saturating_add(repeat - 1);
                let rows = wanted.get(&sheet.unwrap_or(0)).filter(|rows| rows.range(row..=last).next().is_some());
                if let Some(rows) = rows {
                    // (first column after the cell, its own style)
                    let mut cells: Vec<(u32, Option<String>)> = Vec::new();
                    let mut inner = Reader::new(element_body(xml, body, rd.pos(), empty));
                    while let Ok(Some(ev)) = inner.next() {
                        let Ev::Start { name, attrs, empty } = ev else { continue };
                        if !empty && inner.skip().is_err() {
                            break;
                        }
                        if name == "table:table-cell" || name == "table:covered-table-cell" {
                            let end = cells.last().map_or(0, |c| c.0).saturating_add(repeated(attrs, "table:number-columns-repeated"));
                            cells.push((end, xml::attr(attrs, "table:style-name").map(|s| s.into_owned())));
                        }
                    }
                    for (&r, cols) in rows.range(row..=last) {
                        for &c in cols {
                            // Only a cell the file contains has a format; see `patch_cell`.
                            let Some((_, own)) = cells.iter().find(|(end, _)| c < *end) else { continue };
                            let style = own.as_deref().or_else(|| columns.iter().find(|(end, _)| c < *end).map(|(_, s)| s.as_str()));
                            if let Some(style) = style.filter(|s| !s.is_empty()) {
                                found.insert(crate::workbook::cell_key(sheet.unwrap_or(0), r, c), style.to_string());
                            }
                        }
                    }
                }
                row = row.saturating_add(repeat);
            }
            Ev::Start { name, empty: false, .. } if SKIPPED.contains(&name) => {
                if rd.skip().is_err() {
                    break;
                }
            }
            _ => {}
        }
    }
    found
}

// The type the original file stored for a cell's value.
fn stored_kind(attrs: &str) -> Option<Fmt> {
    Some(match xml::attr(attrs, "office:value-type")?.as_ref() {
        "float" => Fmt::General,
        "currency" => Fmt::Currency,
        "percentage" => Fmt::Percent,
        "date" => Fmt::Date,
        "time" => Fmt::Time,
        "boolean" => Fmt::Bool,
        _ => return None,
    })
}

struct Patch<'a> {
    wb: &'a Workbook,
    excluded: &'a [bool],
    // Per sheet: row -> column -> what to do with that cell.
    plan: Vec<BTreeMap<u32, BTreeMap<u32, Mode>>>,
    prefix: &'static str,
    can_style: bool,
    styled: std::cell::Cell<bool>,
    kinds: HashMap<String, Fmt>,
    // The current sheet's columns: (first column after this group, default cell style).
    columns: RefCell<Vec<(u32, String)>>,
    has_default: bool,
    // Style of each cell of the original file whose format has travelled to another cell.
    origin_styles: HashMap<u64, String>,
}

impl<'a> Patch<'a> {
    fn new(xml: &str, styles: &str, wb: &'a Workbook, excluded: &'a [bool]) -> Patch<'a> {
        let mut plan: Vec<BTreeMap<u32, BTreeMap<u32, Mode>>> = vec![BTreeMap::new(); wb.sheets.len()];
        for (s, r, c) in wb.edited_cells() {
            if let Some(rows) = plan.get_mut(s as usize) {
                rows.entry(r).or_default().insert(c, Mode::Edited);
            }
        }
        for (i, f) in wb.formulas.iter().enumerate() {
            if wb.is_live(i) && f.touched {
                let mode = if excluded[i] { Mode::Strip } else { Mode::Refresh };
                plan[f.sheet as usize].entry(f.row).or_default().entry(f.col).or_insert(mode);
            }
        }
        // Formulas are written in whichever formula namespace the document already declares.
        let prefix = if xml.contains("xmlns:of=") {
            "of:="
        } else if xml.contains("xmlns:oooc=") {
            "oooc:="
        } else {
            "="
        };
        Patch {
            wb,
            excluded,
            plan,
            prefix,
            can_style: xml.contains("xmlns:number=") && xml.contains("xmlns:style="),
            styled: std::cell::Cell::new(false),
            kinds: style_kinds(&[styles, &xml[..xml.find("<office:body").unwrap_or(xml.len())]]),
            columns: RefCell::new(Vec::new()),
            has_default: styles.contains("style:name=\"Default\""),
            origin_styles: collect_styles(xml, wb),
        }
    }

    // OpenOffice gives every cell a file contains its column's default style. Cells added
    // where the file had none must say they are plain, or they would take on that style.
    fn plain_attr(&self, out: &mut String) {
        if self.has_default && self.columns.borrow().iter().any(|(_, s)| !s.is_empty() && s != "Default") {
            attr("table:style-name", "Default", out);
        }
    }

    fn filler(&self, n: u32, out: &mut String) {
        out.push_str("<table:table-cell");
        self.plain_attr(out);
        repeat_attr("table:number-columns-repeated", n, out);
        out.push_str("/>");
    }

    // How the cell's own style, or failing that its column's default style, shows numbers.
    fn style_kind(&self, own: Option<&str>, c: u32) -> Fmt {
        let columns = self.columns.borrow();
        let name = own.or_else(|| columns.iter().find(|(end, _)| c < *end).map(|(_, s)| s.as_str()));
        name.and_then(|n| self.kinds.get(n)).copied().unwrap_or(Fmt::General)
    }

    // Writes a value in the given type; `style` adds one of this writer's own cell styles.
    fn typed(&self, v: &Value, fmt: Fmt, attrs: &str, style: bool, out: &mut String) {
        let mut fmt = fmt;
        if let Value::Num(n) = v {
            fmt = match fmt {
                Fmt::Date | Fmt::DateTime if !style => {
                    if n.fract() == 0.0 {
                        Fmt::Date
                    } else {
                        Fmt::DateTime
                    }
                }
                // A truth-value cell can only store true or false: keep any other number.
                Fmt::Bool if *n != 0.0 && *n != 1.0 => Fmt::General,
                f => f,
            };
            if fmt == Fmt::Currency {
                if let Some(code) = xml::attr(attrs, "office:currency") {
                    attr("office:currency", &code, out);
                }
            }
        }
        write_value(v, fmt, self.wb.null_date, style, out);
        if out.contains("table:style-name=\"ow_") {
            self.styled.set(true);
        }
    }

    fn has_rows_from(&self, sheet: usize, row: u32) -> bool {
        self.plan.get(sheet).map_or(false, |rows| rows.range(row..).next().is_some())
    }

    // Rows that lie beyond the last row the original sheet declares.
    fn new_rows(&self, sheet: usize, from: u32, out: &mut String) -> Result<(), String> {
        let mut next = from;
        for (&r, cols) in self.plan[sheet].range(from..) {
            if r > next {
                out.push_str("<table:table-row");
                repeat_attr("table:number-rows-repeated", r - next, out);
                out.push('>');
                self.filler(1, out);
                out.push_str("</table:table-row>");
            }
            self.patch_row("", "", sheet, r, cols, out)?;
            next = r + 1;
        }
        Ok(())
    }

    fn patch_row(
        &self,
        row_attrs: &str,
        inner: &str,
        sheet: usize,
        r: u32,
        cols: &BTreeMap<u32, Mode>,
        out: &mut String,
    ) -> Result<(), String> {
        start_tag("table:table-row", row_attrs, &|k| k == "table:number-rows-repeated", out);
        out.push('>');
        let mut changes = cols.iter().peekable();
        let mut col = 0u32;
        let mut rd = Reader::new(inner);
        loop {
            let at = rd.pos();
            let Some(ev) = rd.next()? else { break };
            let Ev::Start { name, attrs, empty } = ev else { continue };
            let body = rd.pos();
            if !empty {
                rd.skip()?;
            }
            let end = rd.pos();
            if name != "table:table-cell" && name != "table:covered-table-cell" {
                out.push_str(&inner[at..end]);
                continue;
            }
            let cell_inner = element_body(inner, body, end, empty);
            let repeat: u32 =
                xml::attr(attrs, "table:number-columns-repeated").and_then(|v| v.parse().ok()).unwrap_or(1).max(1);
            let stop = col.saturating_add(repeat);
            let mut next = col;
            while let Some(&(&c, &mode)) = changes.peek() {
                if c >= stop {
                    break;
                }
                changes.next();
                if c > next {
                    copy_cell(name, attrs, cell_inner, empty, c - next, out);
                }
                self.patch_cell(name, attrs, cell_inner, sheet, r, c, mode, true, out)?;
                next = c + 1;
            }
            if next == col {
                out.push_str(&inner[at..end]);
            } else if next < stop {
                copy_cell(name, attrs, cell_inner, empty, stop - next, out);
            }
            col = stop;
        }
        for (&c, &mode) in changes {
            if c > col {
                self.filler(c - col, out);
            }
            self.patch_cell("table:table-cell", "", "", sheet, r, c, mode, false, out)?;
            col = c + 1;
        }
        out.push_str("</table:table-row>");
        Ok(())
    }

    // Rewrites one cell's value, keeping its style, merge, validation, comment and drawings.
    #[allow(clippy::too_many_arguments)]
    fn patch_cell(
        &self,
        name: &str,
        attrs: &str,
        inner: &str,
        sheet: usize,
        r: u32,
        c: u32,
        mode: Mode,
        // Whether the original file has a cell here. OpenOffice applies a column's default
        // style only to the cells a file contains, not to ones added outside them.
        in_file: bool,
        out: &mut String,
    ) -> Result<(), String> {
        let cell = self.wb.cell(sheet as u16, r, c);
        let replace_formula = mode == Mode::Edited || !matches!(cell, Some(Cell::Formula(_)));
        // A cell whose content was copied, moved or sorted here takes the format of the
        // cell it came from, as in OpenOffice.
        let carried: Option<Option<&str>> = self
            .wb
            .style_origin(sheet as u16, r, c)
            .map(|origin| origin.and_then(|k| self.origin_styles.get(&k)).map(|s| s.as_str()));
        start_tag(
            name,
            attrs,
            &|k| {
                VALUE_ATTRS.contains(&k)
                    || (replace_formula && FORMULA_ATTRS.contains(&k))
                    || (carried.is_some() && k == "table:style-name")
            },
            out,
        );
        let kept = xml::attr(attrs, "table:style-name");
        let (own_style, in_file): (Option<&str>, bool) = match carried {
            Some(Some(style)) => {
                attr("table:style-name", style, out);
                (Some(style), true)
            }
            Some(None) => (None, false),
            None => (kept.as_deref(), in_file),
        };
        let styled_as = if in_file { self.style_kind(own_style, c) } else { Fmt::General };
        let mut value = String::new();
        match (mode, cell) {
            (Mode::Strip, Some(Cell::Formula(_))) | (_, None) => value.push('>'),
            (Mode::Refresh, Some(Cell::Formula(f))) => {
                // The formula is unchanged, so its result keeps the type the file gave it.
                let fc = &self.wb.formulas[*f as usize];
                let fmt = stored_kind(attrs).unwrap_or(if fc.fmt != Fmt::General { fc.fmt } else { styled_as });
                self.typed(&fc.value, fmt, attrs, false, &mut value);
            }
            (_, Some(cell)) => {
                let (v, own) = match cell {
                    Cell::Num(n, fmt) => (Value::Num(*n), *fmt),
                    Cell::Text(s) => (Value::Text(s.clone()), Fmt::General),
                    Cell::Formula(f) => {
                        let fc = &self.wb.formulas[*f as usize];
                        attr("table:formula", &format!("{}{}", self.prefix, self.wb.formula_text(fc, true)), &mut value);
                        if self.excluded.get(*f as usize).copied().unwrap_or(true) {
                            (Value::Empty, Fmt::General)
                        } else {
                            (fc.value.clone(), fc.fmt)
                        }
                    }
                };
                // A cell whose style already says date, currency and so on keeps showing that way.
                let fmt = if styled_as != Fmt::General { styled_as } else { own };
                let add_style = self.can_style && own_style.is_none() && styled_as == Fmt::General;
                self.typed(&v, fmt, attrs, add_style, &mut value);
            }
        }
        // `value` is the remaining attributes, the closing '>' and the text paragraphs.
        let close = value.find('>').map_or(value.len(), |i| i + 1);
        if !in_file && !value[..close].contains("table:style-name=") {
            self.plain_attr(out);
        }
        out.push_str(&value[..close]);
        keep_children(inner, true, out)?;
        out.push_str(&value[close..]);
        keep_children(inner, false, out)?;
        out.push_str("</");
        out.push_str(name);
        out.push('>');
        Ok(())
    }
}

fn add_style_defs(out: &mut String) {
    const EMPTY: &str = "<office:automatic-styles/>";
    if out.contains("style:name=\"ow_date\"") {
        return;
    }
    let wrapped = format!("<office:automatic-styles>{}</office:automatic-styles>", STYLE_DEFS);
    if let Some(i) = out.find("</office:automatic-styles>") {
        out.insert_str(i, STYLE_DEFS);
    } else if let Some(i) = out.find(EMPTY) {
        out.replace_range(i..i + EMPTY.len(), &wrapped);
    } else if let Some(i) = out.find("<office:body") {
        out.insert_str(i, &wrapped);
    }
}

// Rewrites the original content so that only edited cells and stale formula results change.
fn patch_content(
    xml: &str,
    styles: &str,
    wb: &Workbook,
    excluded: &[bool],
    original_sheets: usize,
) -> Result<String, String> {
    let p = Patch::new(xml, styles, wb, excluded);
    let mut out = String::with_capacity(xml.len() + 4096);
    let mut rd = Reader::new(xml);
    let mut copied = 0usize;
    let mut sheet: Option<usize> = None;
    let mut seen = 0usize;
    let mut row = 0u32;
    // Where rows added below the existing ones go: just after the last row or row group.
    let mut rows_end: Option<usize> = None;
    loop {
        let at = rd.pos();
        let Some(ev) = rd.next()? else { break };
        let mut table_done = false;
        match ev {
            Ev::Start { name: "table:table", attrs, empty } => {
                if sheet.is_some() {
                    if !empty {
                        rd.skip()?;
                    }
                    continue;
                }
                let idx = seen;
                seen += 1;
                row = 0;
                rows_end = None;
                p.columns.borrow_mut().clear();
                if !empty {
                    sheet = Some(idx);
                } else {
                    if p.has_rows_from(idx, 0) {
                        out.push_str(&xml[copied..at]);
                        start_tag("table:table", attrs, &|_| false, &mut out);
                        out.push('>');
                        p.new_rows(idx, 0, &mut out)?;
                        out.push_str("</table:table>");
                        copied = rd.pos();
                    }
                    table_done = true;
                }
            }
            Ev::Start { name: "table:table-column", attrs, .. } if sheet.is_some() => {
                let repeat: u32 =
                    xml::attr(attrs, "table:number-columns-repeated").and_then(|v| v.parse().ok()).unwrap_or(1).max(1);
                let style = xml::attr(attrs, "table:default-cell-style-name").map_or(String::new(), |s| s.into_owned());
                let mut columns = p.columns.borrow_mut();
                let end = columns.last().map_or(0, |c| c.0).saturating_add(repeat);
                columns.push((end, style));
            }
            Ev::Start { name: "table:table-row", attrs, empty } if sheet.is_some() => {
                let s = sheet.unwrap_or(0);
                let repeat: u32 =
                    xml::attr(attrs, "table:number-rows-repeated").and_then(|v| v.parse().ok()).unwrap_or(1).max(1);
                let body = rd.pos();
                if !empty {
                    rd.skip()?;
                }
                let end = rd.pos();
                let last = row.saturating_add(repeat - 1);
                let rows = &p.plan[s];
                if rows.range(row..=last).next().is_some() {
                    let inner = element_body(xml, body, end, empty);
                    out.push_str(&xml[copied..at]);
                    let mut next = row;
                    for (&r, cols) in rows.range(row..=last) {
                        if r > next {
                            copy_row(attrs, r - next, inner, &mut out);
                        }
                        p.patch_row(attrs, inner, s, r, cols, &mut out)?;
                        next = r + 1;
                    }
                    if next <= last {
                        copy_row(attrs, last - next + 1, inner, &mut out);
                    }
                    copied = end;
                }
                row = row.saturating_add(repeat);
                rows_end = Some(end);
            }
            Ev::End { name: "table:table-header-rows" | "table:table-rows" | "table:table-row-group" }
                if sheet.is_some() =>
            {
                rows_end = Some(rd.pos());
            }
            Ev::End { name: "table:table" } if sheet.is_some() => {
                let s = sheet.take().unwrap_or(0);
                if p.has_rows_from(s, row) {
                    let insert_at = rows_end.unwrap_or(at).max(copied);
                    out.push_str(&xml[copied..insert_at]);
                    p.new_rows(s, row, &mut out)?;
                    copied = insert_at;
                }
                table_done = true;
            }
            Ev::Start { name, empty: false, .. } if SKIPPED.contains(&name) => rd.skip()?,
            _ => {}
        }
        // Sheets added since the file was opened go straight after its last sheet.
        if table_done && seen == original_sheets && wb.sheets.len() > original_sheets {
            out.push_str(&xml[copied..rd.pos()]);
            copied = rd.pos();
            for extra in original_sheets..wb.sheets.len() {
                write_table(wb, extra, p.prefix, &mut out);
            }
            p.styled.set(true);
        }
    }
    out.push_str(&xml[copied..]);
    if p.styled.get() && p.can_style {
        add_style_defs(&mut out);
    }
    Ok(out)
}

// Saves into a copy of the original package: every part other than the edited cells,
// including styles, column widths, charts and images, is carried over unchanged.
pub fn save_patched(wb: &mut Workbook, original: &Original) -> Result<Vec<u8>, String> {
    if wb.structure_changed() {
        // The saved file is the original with edited cells replaced in place, and that cannot
        // yet follow rows or columns that have moved. Refusing is better than a wrong file.
        return Err("Rows or columns have been inserted or deleted in this file, and saving that while \
                    keeping the file's formatting is not built yet. Undo those steps to save."
            .to_string());
    }
    let pkg = zip::Zip::open(&original.package).map_err(|e| format!("The original file can no longer be read: {}.", e))?;
    let content = pkg.read("content.xml", MAX_XML)?.ok_or("The original file has no content.xml.")?;
    let xml = std::str::from_utf8(&content).map_err(|_| "The original content is not valid UTF-8.")?;
    let xml = xml.strip_prefix('\u{feff}').unwrap_or(xml);
    let styles = pkg.read("styles.xml", MAX_XML)?.unwrap_or_default();
    let styles = std::str::from_utf8(&styles).unwrap_or("");
    let excluded = not_comparable(wb);
    let mut patched = Some(patch_content(xml, styles, wb, &excluded, original.sheets)?.into_bytes());

    let mut entries: Vec<(String, Vec<u8>, bool)> = Vec::new();
    for name in pkg.names() {
        let data = match name {
            "content.xml" => patched.take().unwrap_or_default(),
            _ => pkg.read(name, MAX_XML)?.unwrap_or_default(),
        };
        let entry = (name.to_string(), data, name == "mimetype");
        if name == "mimetype" {
            entries.insert(0, entry);
        } else {
            entries.push(entry);
        }
    }
    let refs: Vec<(&str, &[u8], bool)> = entries.iter().map(|e| (e.0.as_str(), e.1.as_slice(), e.2)).collect();
    Ok(zip::write(&refs))
}
