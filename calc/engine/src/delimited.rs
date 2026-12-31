// Wayfinder documentation pp. 572 and 816. Parsing and loading use the same
// field boundaries. A cancelled preview never installs a workbook.
use crate::formula::{MAX_ROW, MAX_COL};
use crate::value::Fmt;
use crate::workbook::{areas_overlap, Area, Cell, Workbook};

fn field_value(value: &str, quoted: bool, numeric: bool) -> Option<Cell> {
    if value.is_empty() { return None; }
    let unsigned = value.trim_start_matches(['-', '+']);
    let padded = unsigned.starts_with('0') && unsigned.as_bytes().get(1).is_some_and(u8::is_ascii_digit);
    if numeric && !quoted && !padded && unsigned.bytes().filter(u8::is_ascii_digit).count() <= 15 {
        if let Ok(number) = value.parse::<f64>() {
            if number.is_finite() { return Some(Cell::Num(number, Fmt::General)); }
        }
    }
    // Never interpret text from a delimited file as a formula or a link.
    Some(Cell::Text(value.into()))
}

fn parse(input: &str, separator: char, mut emit: impl FnMut(u32,u32,&str,bool)) -> Result<(u32,u32), String> {
    let input = input.strip_prefix('\u{feff}').unwrap_or(input);
    if input.is_empty() { return Err("There is no data to import.".into()); }
    if input.len() > 32 << 20 { return Err("Choose a text file of 32 MiB or less.".into()); }
    if !matches!(separator, ',' | ';' | '\t' | '|') { return Err("Choose a supported field separator.".into()); }
    let mut chars = input.chars().peekable();
    let (mut row, mut col, mut width, mut fields) = (0,0,0,0usize);
    let (mut quoted,mut open,mut closed) = (false,false,false);
    let mut value = String::new();
    loop {
        let next = chars.next();
        match next {
            Some('\0'..='\u{8}' | '\u{b}' | '\u{c}' | '\u{e}'..='\u{1f}' | '\u{fffe}' | '\u{ffff}') => return Err("Invalid character in delimited text.".into()),
            Some('"') if open => {
                if chars.peek() == Some(&'"') { chars.next(); value.push('"'); }
                else { open = false; closed = true; }
            }
            Some(c) if open => {
                if c == '\r' && chars.peek() == Some(&'\n') { chars.next(); value.push('\n'); }
                else { value.push(c); }
            }
            Some('"') if value.is_empty() && !closed => { quoted = true; open = true; }
            None if open => return Err(format!("Unclosed quoted field in record {}.",row+1)),
            None if value.is_empty() && col == 0 && !quoted => break,
            Some(c) if c != separator && c != '\r' && c != '\n' => {
                if closed { return Err(format!("Unexpected text after a quote in record {}.",row+1)); }
                value.push(c);
            }
            _ => {
                fields += 1;
                if row >= MAX_ROW || col >= MAX_COL || fields > 2_000_000 {
                    return Err("Too many rows, columns or fields to import. The current sheet is unchanged.".into());
                }
                if value.encode_utf16().count() > 32_767 {
                    return Err(format!("Field {} in record {} exceeds 32,767 characters.", col+1,row+1));
                }
                emit(row,col,&value,quoted);
                value.clear();
                quoted = false;
                closed = false;
                col += 1;
                width = width.max(col);
                if next != Some(separator) {
                    if next == Some('\r') && chars.peek() == Some(&'\n') { chars.next(); }
                    row += 1;
                    col = 0;
                }
                if next.is_none() { break; }
            }
        }
    }
    Ok((row,width))
}

// Prepare the exact rectangular input that validation and paste will use.
// Parse each cell separately so an open quote cannot consume the next row.
pub fn split_column(book: &Workbook, source: Area, sep: char, text_only: bool) -> Result<String, String> {
    split_rows(book, source, sep, &[], text_only, &[], true)
}

pub fn split_fixed(book: &Workbook, source: Area, positions: &str, text_only: bool) -> Result<String,String> {
    let ends = breaks(positions)?;
    split_rows(book, source, '\0', &ends, text_only, &[], true)
}

fn breaks(positions: &str) -> Result<Vec<usize>,String> {
    let mut ends = Vec::new();
    for field in positions.split(',') {
        let n = field.trim().parse::<usize>().map_err(|_| "Enter character positions such as 3, 6.")?;
        if n <= ends.last().copied().unwrap_or(0) || n >= 32_767 || ends.len() >= MAX_COL as usize - 1 {
            return Err("Enter increasing positions between 1 and 32,766.".into());
        }
        ends.push(n);
    }
    Ok(ends)
}

// Preview retains all original columns for editing. The final projection
// packs kept fields first, then checks the exact write area.
pub fn split_fields(book:&Workbook, source:Area, sep:char, positions:&str, text_only:bool,
                    modes:&str, project:bool) -> Result<String,String> {
    if modes.len() > MAX_COL as usize || !modes.bytes().all(|b| matches!(b,b'n'|b't'|b'-'|b'.')) {
        return Err("Choose valid column types.".into());
    }
    let ends = if sep == '\0' { breaks(positions)? } else { Vec::new() };
    split_rows(book,source,sep,&ends,text_only,modes.as_bytes(),project)
}

fn split_rows(book: &Workbook, source: Area, sep: char, ends: &[usize], text_only: bool,
              modes:&[u8], project:bool) -> Result<String,String> {
    let Area { sheet, r1, r2, c1, c2 } = source;
    if c1 != c2 || r1 > r2 || r2 >= MAX_ROW || c1 >= MAX_COL || r2 - r1 >= 100_000 {
        return Err("Select one column of up to 100,000 text cells.".into());
    }
    book.check_editable(sheet, r1, c1)?;
    let mut records = Vec::new();
    let mut width = 0;
    let mut bytes = 0;
    for row in r1..=r2 {
        if book.filtered_row(sheet, row) {
            return Err("Clear the filter before splitting these rows.".into());
        }
        let mut fields = Vec::new();
        match book.cell(sheet, row, c1) {
            None => {}
            Some(Cell::Text(value)) if value.is_empty() => {}
            Some(Cell::Text(value)) => {
                bytes += value.len();
                if bytes > 8 << 20 {
                    return Err("Split up to 8 MiB of text at a time.".into());
                }
                if value.contains(['\n', '\r']) || (sep != '\t' && value.contains('\t')) {
                    return Err(format!("Check line breaks or tabs in row {}.", row + 1));
                }
                // An initial byte-order mark in a cell is content, not a file header.
                if value.starts_with('\u{feff}') {
                    return Err(format!("Remove the byte-order mark in row {} first.", row + 1));
                }
                let mut push = |field: &str, quoted: bool| {
                    let numeric = match modes.get(fields.len()) {
                        Some(b'n') => true,
                        Some(b't' | b'-') => false,
                        _ => !text_only,
                    };
                    fields.push(match field_value(field, quoted, numeric) {
                        Some(Cell::Num(n, _)) => n.to_string(),
                        Some(_) => format!("'{field}"),
                        None => String::new(),
                    });
                };
                if ends.is_empty() {
                    parse(value, sep, |_,_,field,quoted| push(field,quoted))
                        .map_err(|e| format!("Row {}. {}", row + 1, e))?;
                } else {
                    // Character offsets are independent of the UTF-8 byte length.
                    // Short records are padded only after the output width is known.
                    let mut begin = 0;
                    let mut cuts = ends.iter().copied().peekable();
                    for (index,(byte,_)) in value.char_indices().enumerate() {
                        if cuts.peek()==Some(&index) {
                            push(&value[begin..byte],false);
                            begin=byte;
                            cuts.next();
                        }
                    }
                    push(&value[begin..],false);
                }
                if fields.iter().any(|field| field.contains('\t')) {
                    return Err(format!("A quoted field contains a tab in row {}.", row + 1));
                }
            }
            _ => return Err(format!("Row {} is not text. Choose text cells only.", row + 1)),
        }
        width = width.max(fields.len());
        if width * (r2 - r1 + 1) as usize > 100_000 {
            return Err("Split into up to 100,000 cells at a time.".into());
        }
        records.push(fields);
    }
    if !ends.is_empty() && width <= ends.len() {
        return Err("The last split must leave text in at least one row.".into());
    }
    if width < 2 {
        return Err("No matching separator. Choose another separator or range.".into());
    }
    if !project {
        let mut preview = Vec::new();
        for mut row in records.into_iter().take(8) {
            row.resize(width,String::new());
            preview.push(row.join("\t"));
        }
        return Ok(preview.join("\n"));
    }
    let kept = (0..width).filter(|&index| modes.get(index)!=Some(&b'-')).count();
    if kept==0 { return Err("Keep at least one column.".into()); }
    if kept<width {
        for row in &mut records {
            let mut index=0;
            row.retain(|_| {
                let keep=modes.get(index)!=Some(&b'-');
                index+=1;
                keep
            });
        }
        width=kept;
    }
    let dest = Area { c2: c1 + width as u32 - 1, ..source };
    if dest.c2 >= MAX_COL {
        return Err("There are too few columns to the right.".into());
    }
    book.check_array_edit(dest)?;
    if book.merged_ranges(sheet).into_iter().any(|area| areas_overlap(area, dest)) {
        return Err("Unmerge the destination cells before splitting.".into());
    }
    let mut result = String::new();
    for (index, fields) in records.iter_mut().enumerate() {
        let row = r1 + index as u32;
        for col in c1 + 1..=dest.c2 {
            if book.cell(sheet, row, col).is_some() {
                return Err(format!("{}{} is occupied. Make space to the right first.",
                    crate::formula::col_name(col), row + 1));
            }
        }
        fields.resize(width, String::new());
        if index > 0 { result.push('\n'); }
        result.push_str(&fields.join("\t"));
    }
    Ok(result)
}

pub fn preview(input: &str, separator: char) -> Result<String,String> {
    let mut data = String::from("[");
    let (rows,cols) = parse(input,separator,|r,c,value,_| {
        if r >= 8 || c >= 12 { return; }
        if c == 0 {
            if r != 0 { data.push_str("],"); }
            data.push('[');
        } else { data.push(','); }
        crate::json_string(&value.chars().take(120).collect::<String>(),&mut data);
    })?;
    data.push_str("]]");
    Ok(format!(r#"{{"rows":{rows},"cols":{cols},"sample":{data}}}"#))
}

pub fn import(input: &str, separator: char, first: u32, types: &str) -> Result<Workbook,String> {
    let mut book = Workbook::new();
    let mut widths = Vec::<u32>::new();
    let mut dest = 0;
    let (rows,_) = parse(input,separator,|row,col,value,quoted| {
        if col == 0 { dest = 0; }
        let mode = types.as_bytes().get(col as usize).copied().unwrap_or(b'n');
        if mode == b'-' || row < first { return; }
        if let Some(cell) = field_value(value,quoted,mode == b'n') {
            book.put_value(0,row-first,dest,cell);
            if widths.len() <= dest as usize { widths.resize(dest as usize+1,96); }
            widths[dest as usize] = widths[dest as usize].max((value.chars().take(36).count() as u32+2)*8);
        }
        dest += 1;
    })?;
    if rows <= first || book.cell_count() == 0 { return Err("Choose at least one nonempty field to import.".into()); }
    for (index,width) in widths.into_iter().enumerate() { book.widths.insert((0,index as u32),width); }
    Ok(book)
}
