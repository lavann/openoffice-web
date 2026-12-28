// Validation against the original: opens spreadsheets saved by OpenOffice,
// recalculates every formula and compares with the result OpenOffice stored.
use calc_engine::formula::{col_name, Expr};
use calc_engine::ods;
use std::collections::BTreeMap;

fn main() {
    let (mut files, mut failed, mut compared, mut differing, mut unsupported) = (0, 0, 0, 0, 0);
    let mut reasons = [0usize; 3];
    let mut missing: BTreeMap<String, usize> = BTreeMap::new();
    let limit: usize = std::env::var("SHOW").ok().and_then(|v| v.parse().ok()).unwrap_or(8);
    for path in std::env::args().skip(1) {
        files += 1;
        let bytes = match std::fs::read(&path) {
            Ok(b) => b,
            Err(e) => {
                failed += 1;
                println!("FAILED   {}: {}", path, e);
                continue;
            }
        };
        let started = std::time::Instant::now();
        let mut loaded = match ods::load(&bytes) {
            Ok(l) => l,
            Err(e) => {
                failed += 1;
                println!("FAILED   {}: {}", path, e);
                continue;
            }
        };
        println!(
            "{:8} {}: {} cells, {} formulas, {} compared, {} differ, {} excluded, {:.0} ms",
            if loaded.differing == 0 { "OK" } else { "DIFFERS" },
            path,
            loaded.wb.cell_count(),
            loaded.wb.formula_count(),
            loaded.compared,
            loaded.differing,
            loaded.unsupported,
            started.elapsed().as_secs_f64() * 1000.0
        );
        compared += loaded.compared;
        differing += loaded.differing;
        unsupported += loaded.unsupported;
        let mut shown = 0;
        let excluded = ods::not_comparable(&mut loaded.wb);
        for (i, f) in loaded.wb.formulas.iter().enumerate() {
            if excluded[i] {
                let mut unsupported_name = false;
                f.expr.walk(&mut |expr| {
                    if let Expr::Name(name) = expr {
                        unsupported_name |= loaded.wb.unsupported_names.contains(&name.to_uppercase());
                    }
                });
                if f.expr.has_unsupported() || unsupported_name {
                    reasons[0] += 1;
                } else if f.expr.is_volatile() {
                    reasons[1] += 1;
                } else {
                    reasons[2] += 1;
                }
            }
            f.expr.walk(&mut |e| match e {
                Expr::Unknown(name, _) => *missing.entry(name.to_string()).or_default() += 1,
                Expr::Unsupported(raw) => {
                    let kind = if raw.starts_with('{') { "{inline array}" } else { "[external or 3D reference]" };
                    *missing.entry(kind.to_string()).or_default() += 1
                }
                _ => {}
            });
            let Some(stored) = &f.cached else { continue };
            if excluded[i] || ods::same_result(stored, &f.value) {
                continue;
            }
            shown += 1;
            if shown <= limit {
                println!(
                    "           {}.{}{}  ={}  stored {:?}, ours {:?}",
                    loaded.wb.sheets[f.sheet as usize].name,
                    col_name(f.col),
                    f.row + 1,
                    loaded.wb.formula_text(f, false),
                    stored,
                    f.value
                );
            }
        }
    }
    println!(
        "\n{} files, {} failed to open; {} formulas compared, {} differ, {} excluded",
        files, failed, compared, differing, unsupported
    );
    println!("Excluded formulas: {} unsupported directly, {} volatile, {} dependent",
        reasons[0], reasons[1], reasons[2]);
    if !missing.is_empty() {
        let mut list: Vec<_> = missing.into_iter().collect();
        list.sort_by(|a, b| b.1.cmp(&a.1));
        println!("Not yet supported (uses): {}", list.iter().map(|(n, c)| format!("{} ({})", n, c)).collect::<Vec<_>>().join(", "));
    }
}
