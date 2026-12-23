// Applies edits to an .ods file through the engine and saves it back into a copy of the
// original, keeping its formatting. Usage: edit IN.ods OUT.ods [EDIT ...]
// With --new in place of IN.ods the edits go into a new, empty workbook. An EDIT is one of:
//   Sheet.A1=text              type into a cell
//   @copy=Sheet.A1:B2>D5:E9    copy a block (the destination may be a multiple of it)
//   @move=Sheet.A1:B2>D5       move a block
//   @sort=Sheet.A1:E10>C+      sort rows by column C, ascending (+) or descending (-)
//   @insrows=Sheet.3>2         insert 2 rows above row 3 (@delrows deletes rows 3 and 4)
//   @inscols=Sheet.C>1         insert 1 column before column C (@delcols deletes column C)
use calc_engine::formula::parse_cell;
use calc_engine::ods;
use calc_engine::workbook::{Area, LineOp, Workbook};

fn range(sheet: u16, text: &str) -> Result<Area, String> {
    let (a, b) = text.split_once(':').unwrap_or((text, text));
    let (c1, r1, _) = parse_cell(a).ok_or_else(|| format!("not a cell: {}", a))?;
    let (c2, r2, _) = parse_cell(b).ok_or_else(|| format!("not a cell: {}", b))?;
    Ok(Area { sheet, r1: r1.min(r2), c1: c1.min(c2), r2: r1.max(r2), c2: c1.max(c2) })
}

fn operation(wb: &mut Workbook, name: &str, spec: &str) -> Result<usize, String> {
    if name == "@undo" {
        return wb.undo().ok_or_else(|| "nothing to undo".to_string());
    }
    let (source, target) = spec.split_once('>').ok_or_else(|| format!("no '>' in: {}", spec))?;
    let (sheet, cells) = source.split_once('.').ok_or_else(|| format!("no sheet in: {}", source))?;
    let s = wb.sheet_index(sheet).ok_or_else(|| format!("no sheet named {}", sheet))?;
    if matches!(name, "@insrows" | "@delrows" | "@inscols" | "@delcols") {
        let rows = name.ends_with("rows");
        let at = if rows {
            cells.parse::<u32>().ok().and_then(|r| r.checked_sub(1))
        } else {
            parse_cell(&format!("{}1", cells)).map(|c| c.0)
        };
        let at = at.ok_or_else(|| format!("not a row or column: {}", cells))?;
        let n = target.parse::<u32>().map_err(|_| format!("not a count: {}", target))?;
        return wb.edit_lines(LineOp { sheet: s, rows, at, n, insert: name.starts_with("@ins") });
    }
    let src = range(s, cells)?;
    match name {
        "@copy" => {
            let dst = range(s, target)?;
            wb.copy_range(src, dst)
        }
        "@move" => {
            let dst = range(s, target)?;
            wb.move_range(src, dst.r1, dst.c1)
        }
        "@sort" => {
            let ascending = !target.ends_with('-');
            let column = target.trim_end_matches(['+', '-']);
            let (key, _, _) = parse_cell(&format!("{}1", column)).ok_or_else(|| format!("not a column: {}", column))?;
            wb.sort_range(src, key, ascending)
        }
        _ => Err(format!("unknown operation: {}", name)),
    }
}

fn run() -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.len() < 2 {
        return Err("usage: edit IN.ods OUT.ods [Sheet.A1=text ...]".to_string());
    }
    let fresh = args[0] == "--new";
    let bytes = if fresh { Vec::new() } else { std::fs::read(&args[0]).map_err(|e| format!("{}: {}", args[0], e))? };
    let mut wb = if fresh { Workbook::new() } else { ods::load(&bytes)?.wb };
    let original = ods::Original { package: bytes, sheets: wb.sheets.len() };
    for edit in &args[2..] {
        let (target, text) = edit.split_once('=').ok_or_else(|| format!("not an edit: {}", edit))?;
        if target.starts_with('@') {
            let n = operation(&mut wb, target, text)?;
            println!("{} {}: {} formulas recalculated", target, text, n);
            continue;
        }
        let (sheet, cell) = target.rsplit_once('.').ok_or_else(|| format!("no sheet in: {}", target))?;
        let s = wb.sheet_index(sheet).ok_or_else(|| format!("no sheet named {}", sheet))?;
        let (c, r, _) = parse_cell(cell).ok_or_else(|| format!("not a cell: {}", cell))?;
        let n = wb.set_input(s, r, c, text)?;
        println!("{} <- {:?}: {} formulas recalculated", target, text, n);
    }
    let rebuilt = fresh || wb.structure_changed();
    if rebuilt && !fresh {
        println!("rows or columns changed: written as a new file, without the original's formatting");
    }
    let out = if rebuilt { ods::save(&wb) } else { ods::save_patched(&mut wb, &original)? };
    std::fs::write(&args[1], &out).map_err(|e| format!("{}: {}", args[1], e))?;
    println!("wrote {} ({} bytes; original {} bytes)", args[1], out.len(), original.package.len());
    Ok(())
}

fn main() {
    if let Err(e) = run() {
        eprintln!("{}", e);
        std::process::exit(1);
    }
}
