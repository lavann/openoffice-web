// Applies edits to an .ods file through the engine and saves it back into a copy of the
// original, keeping its formatting. Usage: edit IN.ods OUT.ods [Sheet.A1=text ...]
// With --new in place of IN.ods the edits go into a new, empty workbook.
use calc_engine::formula::parse_cell;
use calc_engine::ods;
use calc_engine::workbook::Workbook;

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
        let (sheet, cell) = target.rsplit_once('.').ok_or_else(|| format!("no sheet in: {}", target))?;
        let s = wb.sheet_index(sheet).ok_or_else(|| format!("no sheet named {}", sheet))?;
        let (c, r, _) = parse_cell(cell).ok_or_else(|| format!("not a cell: {}", cell))?;
        let n = wb.set_input(s, r, c, text)?;
        println!("{} <- {:?}: {} formulas recalculated", target, text, n);
    }
    let out = if fresh { ods::save(&wb) } else { ods::save_patched(&mut wb, &original)? };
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
