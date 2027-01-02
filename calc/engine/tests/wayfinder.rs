// Each test states a behaviour taken from the Wayfinder documentation or
// specification for OpenOffice; the name carries the evidence reference.
use calc_engine::formula::parse_cell;
use calc_engine::value::Value;
use calc_engine::workbook::{Area, Cell, Workbook};
use calc_engine::{demo, ods, zip};

#[test]
fn table_operation_recalculates_with_new_assumptions_and_leaves_model_untouched(){
    let mut wb=Workbook::new();
    for (a,v) in [("A1","2"),("B1","10"),("C1","=A1*B1+1"),("E2","3"),("F1","7"),
        ("F2","=TABLE(C$1;$A$1;$E2)"),("G2","=TABLE($C$1;$A$1;$E2;$B$1;F$1)")]{
        set(&mut wb,a,v);
    }
    assert_eq!(show(&wb,"F2"),"31");
    assert_eq!(show(&wb,"G2"),"22");
    set(&mut wb,"E2","5");
    assert_eq!(show(&wb,"F2"),"51");
    assert_eq!(show(&wb,"G2"),"36");
    assert_eq!(show(&wb,"C1"),"21");
    wb.undo().unwrap();
    let mut copy=ods::load(&ods::save(&wb)).unwrap().wb;
    copy.recalc_all();
    assert_eq!(show(&copy,"F2"),"31");
    assert_eq!(show(&copy,"G2"),"22");
    set(&mut copy,"C1","=A1*B1+2");
    assert_eq!(show(&copy,"F2"),"32");
    assert_eq!(show(&copy,"G2"),"23");
    assert_eq!(show(&copy,"A1"),"2");
    set(&mut copy,"H2","=TABLE(G2;A1;E2)");
    assert!(matches!(copy.cell_value(copy.cell(0,1,7).unwrap()),Value::Err(_)));
}

#[test]
fn one_input_table_origin_rule_is_specific_to_the_first_sheet_and_profile(){
    let mut wb=Workbook::new();
    wb.add_sheet("Later").unwrap();
    for sheet in 0..=1 {
        for (a,v) in [("A1","1"),("A2","1"),("A3","1"),("C3","2"),("D3","1"),
            ("J1","7"),("K1","11"),("G2","=SUM(A1:A2)*C3+D3"),
            ("G3","=TABLE(G2;C3;J1)"),("G4","=TABLE(G2;C3;J1;D3;K1)")] {
            let (r,c)=at(a);
            wb.set_input(sheet,r,c,v).unwrap();
        }
    }
    assert_eq!(show(&wb,"G3"),"15");
    wb.set_openoffice_417(true);
    assert!(matches!(wb.cell_value(wb.cell(0,2,6).unwrap()),Value::Err(504)));
    assert_eq!(show(&wb,"G4"),"25");
    assert!(matches!(wb.cell_value(wb.cell(1,2,6).unwrap()),Value::Num(15.0)));
    wb.undo().unwrap();
    assert_eq!(show(&wb,"G3"),"15");
    wb.set_openoffice_417(true);
    for (expr,expected) in [("=SUM(A2:A3)*C3+D3","15"),("=A1*C3+D3","8"),("=SUM(A1:A1)*C3+D3","8")] {
        set(&mut wb,"G2",expr);
        assert_eq!(show(&wb,"G3"),expected);
    }
}

#[test]
fn named_what_if_inputs_follow_the_current_assumption(){
    let mut wb=Workbook::new();
    set(&mut wb,"A1","2");set(&mut wb,"A2","3");set(&mut wb,"B1","10");set(&mut wb,"E2","4");
    wb.define_name("Units",ar("A1"));
    wb.define_name("Costs",ar("A1:A2"));
    wb.define_name("Price",ar("B1"));
    set(&mut wb,"C1","=SUM(Costs)*Price");
    set(&mut wb,"F2","=TABLE(C1;Price;E2)");
    assert_eq!(show(&wb,"F2"),"20");
    set(&mut wb,"A2","4");
    assert_eq!(show(&wb,"F2"),"24");
    assert_eq!(show(&wb,"C1"),"60");
}

#[test]
fn what_if_aggregates_substitute_only_the_requested_cells(){
    let mut wb=Workbook::new();
    for (ref_,v) in [("A1","2"),("A2","3"),("A3","5"),("E2","10"),("F1","12")] {set(&mut wb,ref_,v);}
    for op in ["SUM","AVERAGE","PRODUCT","MIN","MAX"]{
        set(&mut wb,"C1",&format!("={op}(A1:A3)"));
        set(&mut wb,"F2","=TABLE(C1;A1;E2;A3;F1)");
        assert!(matches!(wb.cell_value(wb.cell(0,1,5).unwrap()),Value::Err(504)));
        set(&mut wb,"C1",&format!("={op}(A2:A3)+A1"));
        set(&mut wb,"F2","=TABLE(C1;A1;E2)");
        let expected=match op{"SUM"=>18.,"AVERAGE"=>14.,"PRODUCT"=>25.,"MIN"=>13.,_=>15.};
        assert!(matches!(wb.cell_value(wb.cell(0,1,5).unwrap()),Value::Num(n) if n==expected));
    }
    set(&mut wb,"C1","=SUM(A2:A300)+A1");
    assert!(matches!(wb.cell_value(wb.cell(0,1,5).unwrap()),Value::Err(_)));
    assert_eq!(show(&wb,"A1"),"2");
}

#[test]
fn what_if_tables_recompute_bounded_scalar_dependency_chains() {
    let mut wb=Workbook::new();
    for (a,v) in [("A1","2"),("B1","10"),("C1","=A1*B1"),("D1","=C1+ROUND(C1*0.2;2)"),
        ("E2","3"),("F1","7"),("F2","=TABLE(D1;A1;E2)"),("G2","=TABLE(D1;A1;E2;B1;F1)")]{
        set(&mut wb,a,v);
    }
    assert_eq!(show(&wb,"D1"),"24");
    assert_eq!(show(&wb,"F2"),"36");
    assert_eq!(show(&wb,"G2"),"25.2");
    set(&mut wb,"C1","=A1*B1+5");
    assert_eq!(show(&wb,"F2"),"42");
    assert_eq!(show(&wb,"G2"),"31.2");
    wb.undo().unwrap();
    let mut copy=ods::load(&ods::save(&wb)).unwrap().wb;
    copy.recalc_all();
    assert_eq!(show(&copy,"F2"),"36");
    assert_eq!(show(&copy,"C1"),"20");
    set(&mut copy,"H2","=TABLE(F2;A1;E2)");
    assert!(matches!(copy.cell_value(copy.cell(0,1,7).unwrap()),Value::Err(_)));
}

#[test]
fn multiple_operations_preview_rejects_occupied_cells_and_preserves_undo(){
    let mut wb=Workbook::new();
    for (a,v) in [("A1","2"),("B1","10"),("C1","=A1*B1+1"),("E2","3"),("E3","4")] {
        set(&mut wb,a,v);
    }
    let formulas="=TABLE($C$1;$A$1;$E2)\n=TABLE($C$1;$A$1;$E3)";
    assert_eq!(wb.preview_table(0,1,5,formulas).unwrap(),[31.,41.]);
    assert_eq!(show(&wb,"F2"),"");
    assert_eq!(show(&wb,"C1"),"21");
    assert!(wb.preview_table(0,0,0,formulas).is_err());
    assert!(wb.preview_table(0,1,5,"=TABLE(C1;D1;E2)").is_err());
    assert!(wb.preview_table(0,1,5,"=SUM(A1:B1)").is_err());
    wb.undo().unwrap();
    assert_eq!(show(&wb,"E3"),"");
}

fn at(a: &str) -> (u32, u32) {
    let (c, r, _) = parse_cell(a).expect("cell address");
    (r, c)
}

fn set(wb: &mut Workbook, a: &str, text: &str) -> usize {
    let (r, c) = at(a);
    wb.set_input(0, r, c, text).expect("editable")
}

fn show(wb: &Workbook, a: &str) -> String {
    let (r, c) = at(a);
    wb.cell(0, r, c).map(|cell| wb.display_cell(cell).0).unwrap_or_default()
}

fn is_formula(wb: &Workbook, a: &str) -> bool {
    let (r, c) = at(a);
    matches!(wb.cell(0, r, c), Some(Cell::Formula(_)))
}

fn package(content: &str) -> Vec<u8> {
    zip::write(&[
        ("mimetype", &b"application/vnd.oasis.opendocument.spreadsheet"[..], true),
        ("content.xml", content.as_bytes(), false),
    ])
}

fn sheet_xml(rows: &str) -> String {
    format!(
        "<?xml version=\"1.0\"?><office:document-content><office:body><office:spreadsheet>\
         <table:table table:name=\"Data\">{}</table:table></office:spreadsheet></office:body></office:document-content>",
        rows
    )
}

// Documentation ch.2 and ch.5 (E4849, E4928): input beginning with =, + or - is
// only a formula candidate; number recognition decides.
#[test]
fn e4928_formula_entry_rule() {
    let mut wb = Workbook::new();
    set(&mut wb, "A1", "+5");
    set(&mut wb, "A2", "-5");
    set(&mut wb, "A3", "=5");
    set(&mut wb, "A4", "+A1");
    set(&mut wb, "A5", "-A1*2");
    set(&mut wb, "A6", "-abc");
    set(&mut wb, "A7", "=");
    set(&mut wb, "A8", "+44 20 7946 0000");
    assert!(!is_formula(&wb, "A1") && show(&wb, "A1") == "5");
    assert!(!is_formula(&wb, "A2") && show(&wb, "A2") == "-5");
    assert!(is_formula(&wb, "A3"));
    assert!(is_formula(&wb, "A4") && show(&wb, "A4") == "5");
    assert!(is_formula(&wb, "A5") && show(&wb, "A5") == "-10");
    assert!(!is_formula(&wb, "A6") && show(&wb, "A6") == "-abc");
    assert!(!is_formula(&wb, "A7") && show(&wb, "A7") == "=");
    assert!(!is_formula(&wb, "A8") && show(&wb, "A8") == "+44 20 7946 0000");
}

// Documentation ch.2 (E4849, E4928): text, number, Boolean, date, formula,
// error and empty are different representations and are not interchangeable.
#[test]
fn e4849_representations_stay_distinct() {
    let mut wb = Workbook::new();
    set(&mut wb, "A1", "5");
    set(&mut wb, "A2", "'5");
    set(&mut wb, "A3", "TRUE");
    set(&mut wb, "A4", "2026-12-23");
    set(&mut wb, "B1", "=ISNUMBER(A1)");
    set(&mut wb, "B2", "=ISTEXT(A2)");
    set(&mut wb, "B3", "=ISLOGICAL(A3)");
    set(&mut wb, "B4", "=A4+1");
    set(&mut wb, "B5", "=ISBLANK(A5)");
    set(&mut wb, "B6", "=SUM(A1:A2)");
    assert_eq!(show(&wb, "B1"), "TRUE");
    assert_eq!(show(&wb, "B2"), "TRUE");
    assert_eq!(show(&wb, "B3"), "TRUE");
    assert_eq!(show(&wb, "A4"), "2026-12-23");
    assert_eq!(show(&wb, "B4"), "46380");
    assert_eq!(show(&wb, "B5"), "TRUE");
    assert_eq!(show(&wb, "B6"), "5", "text that looks like a number is not summed");
    assert_eq!(wb.input_text(0, 1, 0), "'5", "text keeps its text marker when edited again");
}

// Documentation ch.6 (E4743, E4731, E4747): a cell is addressed by sheet,
// column and row; ranges are rectangles; sheet names are separate identifiers.
#[test]
fn e4743_sheet_column_row_addressing() {
    let mut wb = Workbook::new();
    let second = wb.add_sheet("Rates 2026").unwrap();
    wb.set_input(second, 0, 0, "0.2").unwrap();
    set(&mut wb, "A1", "100");
    set(&mut wb, "B2", "50");
    set(&mut wb, "C1", "=A1*'Rates 2026'.A1");
    set(&mut wb, "C2", "=SUM(A1:B2)");
    set(&mut wb, "C3", "=SUM(B2:A1)");
    set(&mut wb, "C4", "=Missing.A1");
    assert_eq!(show(&wb, "C1"), "20");
    assert_eq!(show(&wb, "C2"), "150");
    assert_eq!(show(&wb, "C3"), "150");
    assert_eq!(show(&wb, "C4"), "#REF!");
    assert_eq!(wb.input_text(0, 0, 2), "=A1*'Rates 2026'.A1");
}

// Documentation ch.5 and ch.6 (E4928, E3221): a formula error is kept in the
// formula cell as an error value and flows to the cells that use it.
#[test]
fn e3221_formula_cells_carry_errors() {
    let mut wb = Workbook::new();
    set(&mut wb, "A1", "=1/0");
    set(&mut wb, "A2", "=A1+1");
    set(&mut wb, "A3", "=NOSUCHFUNCTION(1)");
    set(&mut wb, "A4", "=SUM(1;2");
    set(&mut wb, "A5", "=ISERROR(A1)");
    assert_eq!(show(&wb, "A1"), "#DIV/0!");
    assert_eq!(show(&wb, "A2"), "#DIV/0!");
    assert_eq!(show(&wb, "A3"), "#NAME?");
    assert_eq!(show(&wb, "A4"), "Err:508");
    assert_eq!(show(&wb, "A5"), "TRUE");
    assert_eq!(wb.input_text(0, 3, 0), "=SUM(1;2", "a formula that does not compile keeps its text");
}

// Documentation ch.11 (E3982 group): #N/A is a registered error; other codes
// display as Err: followed by the code.
#[test]
fn e3982_error_strings() {
    let mut wb = Workbook::new();
    set(&mut wb, "A1", "=NA()");
    set(&mut wb, "A2", "=ISNA(A1)");
    set(&mut wb, "A3", "=VLOOKUP(9;B1:C2;2;0)");
    set(&mut wb, "A4", "=SQRT(-1)");
    assert_eq!(show(&wb, "A1"), "#N/A");
    assert_eq!(show(&wb, "A2"), "TRUE");
    assert_eq!(show(&wb, "A3"), "#N/A");
    assert_eq!(show(&wb, "A4"), "Err:502");
}

// Documentation ch.11 (E3982 group): dates depend on an 1899 or 1904 origin.
#[test]
fn e3982_date_origins() {
    let mut wb = Workbook::new();
    set(&mut wb, "A1", "=DATE(1900;1;1)");
    set(&mut wb, "A2", "=YEAR(A1)&\"-\"&MONTH(A1)&\"-\"&DAY(A1)");
    assert_eq!(wb.value_at(0, 0, 0), Value::Num(2.0));
    assert_eq!(show(&wb, "A2"), "1900-1-1");

    let xml = sheet_xml(
        "<table:table-row><table:table-cell office:value-type=\"date\" office:date-value=\"1904-01-02\"/>\
         <table:table-cell table:formula=\"of:=YEAR([.A1])\" office:value-type=\"float\" office:value=\"1904\"/></table:table-row>",
    )
    .replace(
        "<table:table ",
        "<table:calculation-settings><table:null-date table:date-value=\"1904-01-01\"/></table:calculation-settings><table:table ",
    );
    let loaded = ods::load(&package(&xml)).unwrap();
    assert_eq!(loaded.wb.value_at(0, 0, 0), Value::Num(1.0));
    assert_eq!(loaded.wb.value_at(0, 0, 1), Value::Num(1904.0));
    assert_eq!(loaded.differing, 0);
}

// Specification, "Calculation, charts, and presentation" (E4015, E4658, E4846):
// dirty-state handling is its own stage - an edit recalculates its dependents only.
#[test]
fn spec_dirty_state_recalculates_dependents_only() {
    let mut wb = Workbook::new();
    set(&mut wb, "A1", "1");
    set(&mut wb, "B1", "=A1*2");
    set(&mut wb, "C1", "=B1+1");
    set(&mut wb, "D1", "=SUM(A1:C1)");
    set(&mut wb, "A5", "10");
    set(&mut wb, "B5", "=A5*2");
    assert_eq!(set(&mut wb, "A1", "2"), 3, "B1, C1 and D1 depend on A1; B5 does not");
    assert_eq!(show(&wb, "D1"), "11");
    assert_eq!(set(&mut wb, "A9", "7"), 0);
    assert_eq!(set(&mut wb, "A5", ""), 1);
    assert_eq!(show(&wb, "B5"), "0");
}

// Specification, same section: "Iteration may not converge" - a circular
// reference must end in an error, never in a hang.
#[test]
fn spec_circular_references_end_with_an_error() {
    let mut wb = Workbook::new();
    set(&mut wb, "A1", "=B1+1");
    set(&mut wb, "B1", "=C1+1");
    set(&mut wb, "C1", "=A1+1");
    set(&mut wb, "D1", "=D1");
    set(&mut wb, "E1", "=A1*2");
    for a in ["A1", "B1", "C1", "D1", "E1"] {
        assert_eq!(show(&wb, a), "Err:522", "{}", a);
    }
    set(&mut wb, "C1", "5");
    assert_eq!(show(&wb, "A1"), "7");
    assert_eq!(show(&wb, "E1"), "14");
}

// Documentation ch.5 (E4788) and ch.13 proposed test: on a protected sheet a
// requested deletion or edit changes nothing and is reported as refused.
#[test]
fn e4788_protected_sheet_refuses_changes() {
    let mut wb = Workbook::new();
    set(&mut wb, "A1", "keep");
    wb.sheets[0].protected = true;
    assert!(wb.set_input(0, 0, 0, "changed").is_err());
    assert!(wb.clear_range(calc_engine::workbook::Area { sheet: 0, r1: 0, c1: 0, r2: 9, c2: 9 }).is_err());
    assert_eq!(show(&wb, "A1"), "keep");
    let reopened = ods::load(&ods::save(&wb)).unwrap().wb;
    assert!(reopened.sheets[0].protected, "protection survives a save");
}

// Specification, "State, persistence, and lifecycle" ([ZipFile.cxx]): normal
// package parsing checks layout and duplicate names.
#[test]
fn spec_package_layout_and_duplicate_names_are_checked() {
    let good = package(&sheet_xml("<table:table-row><table:table-cell/></table:table-row>"));
    assert!(ods::load(&good).is_ok());

    let twice = zip::write(&[("content.xml", &b"a"[..], true), ("content.xml", &b"b"[..], true)]);
    assert!(ods::load(&twice).err().unwrap().contains("twice"));

    let mut moved = good.clone();
    let name_at = moved.windows(11).position(|w| w == b"content.xml").unwrap();
    moved[name_at] = b'k';
    assert!(ods::load(&moved).is_err(), "a local name that disagrees with the directory is refused");

    assert!(ods::load(b"not a package at all").is_err());
}

// Documentation ch.6 (E4075): manifests record encryption data; an encrypted
// document must be refused with a clear reason rather than misread.
#[test]
fn e4075_encrypted_documents_are_refused() {
    let pkg = zip::write(&[
        ("mimetype", &b"application/vnd.oasis.opendocument.spreadsheet"[..], true),
        ("content.xml", &b"\x01\x02\x03"[..], false),
        ("META-INF/manifest.xml", &b"<manifest:manifest><manifest:encryption-data/></manifest:manifest>"[..], false),
    ]);
    assert!(ods::load(&pkg).err().unwrap().contains("password"));
}

// Documentation ch.11 (E4046): the original can read incomplete numeric text
// as zero. Here a value that is not a number fails the open instead.
#[test]
fn e4046_bad_numbers_are_not_read_as_zero() {
    let xml = sheet_xml("<table:table-row><table:table-cell office:value-type=\"float\" office:value=\"12abc\"/></table:table-row>");
    assert!(ods::load(&package(&xml)).err().unwrap().contains("12abc"));
}

// Documentation ch.13 and ch.16 (E4731, E4047): an import must not report
// success after a failure, and stored formula results are not taken on trust.
#[test]
fn e4731_stored_results_are_recalculated_and_compared() {
    let xml = sheet_xml(
        "<table:table-row>\
         <table:table-cell office:value-type=\"float\" office:value=\"2\"/>\
         <table:table-cell office:value-type=\"float\" office:value=\"3\"/>\
         <table:table-cell table:formula=\"of:=[.A1]+[.B1]\" office:value-type=\"float\" office:value=\"5\"/>\
         <table:table-cell table:formula=\"of:=[.A1]*[.B1]\" office:value-type=\"float\" office:value=\"99\"/>\
         <table:table-cell table:formula=\"oooc:=SUM([.A1:.B1])\" office:value-type=\"float\" office:value=\"5\"/>\
         <table:table-cell table:formula=\"of:=FANCYNEWFUNCTION([.A1])\" office:value-type=\"float\" office:value=\"1\"/>\
         </table:table-row>",
    );
    let loaded = ods::load(&package(&xml)).unwrap();
    assert_eq!(loaded.wb.value_at(0, 0, 3), Value::Num(6.0), "the engine's own result is shown");
    assert_eq!((loaded.compared, loaded.differing, loaded.unsupported), (3, 1, 1));

    let truncated = &xml[..xml.len() - 60];
    assert!(ods::load(&package(truncated)).is_err(), "a damaged document is a failed open");
}

// Documentation ch.12 (E2981, E4389): saving is a distinct, checkable step -
// what was saved must read back as the same values, types and formulas.
#[test]
fn e2981_save_reads_back_identically() {
    let mut wb = Workbook::new();
    let inputs = [
        ("A1", "1234.5"),
        ("A2", "Text with  two spaces & <markup>"),
        ("A3", "TRUE"),
        ("A4", "2026-12-23"),
        ("A5", "12.5%"),
        ("A6", "=SUM(A1;A5)*2"),
        ("A7", "=IF(A3;\"yes\";\"no\")&\" \"&A2"),
        ("A8", "=A1/0"),
        ("A9", "13:45:30"),
        ("AMJ1048576", "last cell"),
    ];
    for (a, text) in inputs {
        set(&mut wb, a, text);
    }
    wb.add_sheet("Second sheet").unwrap();
    wb.set_input(1, 0, 0, "=Sheet1.A1*2").unwrap();

    let loaded = ods::load(&ods::save(&wb)).unwrap();
    assert_eq!(loaded.differing, 0);
    let back = loaded.wb;
    assert_eq!(back.sheets.len(), 2);
    for (a, _) in inputs {
        let (r, c) = at(a);
        assert_eq!(back.input_text(0, r, c), wb.input_text(0, r, c), "input of {}", a);
        assert_eq!(show(&back, a), show(&wb, a), "display of {}", a);
    }
    assert_eq!(back.value_at(1, 0, 0), Value::Num(2469.0));
}

// Documentation ch.12 (E2981, E3708): saving must not silently lose what it did not change.
// A file opened and edited is saved into a copy of itself; styles, widths, comments and
// merged cells survive, and only edited cells and stale formula results are rewritten.
#[test]
fn e2981_saving_an_opened_file_keeps_its_formatting() {
    let xml = concat!(
        "<?xml version=\"1.0\"?><office:document-content xmlns:office=\"o\" xmlns:style=\"s\" xmlns:number=\"n\" xmlns:of=\"f\">",
        "<office:automatic-styles><style:style style:name=\"co1\" style:family=\"table-column\">",
        "<style:table-column-properties style:column-width=\"4cm\"/></style:style></office:automatic-styles>",
        "<office:body><office:spreadsheet><table:table table:name=\"Data\" table:style-name=\"ta1\">",
        "<table:table-column table:style-name=\"co1\" table:number-columns-repeated=\"3\"/>",
        "<table:table-row table:style-name=\"ro1\">",
        "<table:table-cell table:style-name=\"ce1\" office:value-type=\"float\" office:value=\"10\">",
        "<office:annotation><text:p>note</text:p></office:annotation><text:p>10</text:p></table:table-cell>",
        "<table:table-cell table:style-name=\"ce1\" office:value-type=\"float\" office:value=\"20\"><text:p>20</text:p></table:table-cell>",
        "<table:table-cell table:style-name=\"ce2\" table:formula=\"of:=[.A1]+[.B1]\" office:value-type=\"float\" office:value=\"30\">",
        "<text:p>30</text:p></table:table-cell></table:table-row>",
        "<table:table-row table:style-name=\"ro1\" table:number-rows-repeated=\"5\">",
        "<table:table-cell table:style-name=\"ce9\" table:number-columns-repeated=\"3\"/></table:table-row>",
        "<table:table-row table:style-name=\"ro2\"><table:table-cell table:number-columns-spanned=\"2\" office:value-type=\"string\">",
        "<text:p>merged</text:p></table:table-cell><table:covered-table-cell/>",
        "<table:table-cell table:formula=\"of:=NOSUCH([.A1])\" office:value-type=\"float\" office:value=\"7\"><text:p>7</text:p></table:table-cell>",
        "</table:table-row></table:table></office:spreadsheet></office:body></office:document-content>"
    );
    let package = package(xml);
    let mut wb = ods::load(&package).unwrap().wb;
    let original = ods::Original { package, sheets: 1 };
    set(&mut wb, "A1", "15");
    set(&mut wb, "B4", "hello");
    set(&mut wb, "E10", "=A1*2");

    let saved = ods::save_patched(&mut wb, &original).unwrap();
    let pkg = zip::Zip::open(&saved).unwrap();
    let out = String::from_utf8(pkg.read("content.xml", 1 << 20).unwrap().unwrap()).unwrap();
    for kept in [
        "<style:table-column-properties style:column-width=\"4cm\"/>",
        "<table:table-column table:style-name=\"co1\" table:number-columns-repeated=\"3\"/>",
        "table:style-name=\"ce1\" office:value-type=\"float\" office:value=\"15\"><office:annotation><text:p>note</text:p></office:annotation><text:p>15</text:p>",
        "table:style-name=\"ce2\" table:formula=\"of:=[.A1]+[.B1]\" office:value-type=\"float\" office:value=\"35\"",
        "table:style-name=\"ce9\" office:value-type=\"string\"><text:p>hello</text:p>",
        "<table:table-row table:style-name=\"ro2\"><table:table-cell table:number-columns-spanned=\"2\" office:value-type=\"string\">",
        "table:formula=\"of:=NOSUCH([.A1])\"></table:table-cell>",
        "table:formula=\"of:=[.A1]*2\" office:value-type=\"float\" office:value=\"30\"",
    ] {
        assert!(out.contains(kept), "missing: {}\nin: {}", kept, out);
    }
    assert_eq!(out.matches("table:style-name=\"ro1\" table:number-rows-repeated=\"2\"").count(), 2, "{}", out);
    assert!(!out.contains("ow_"), "no styles of our own were needed");

    let reopened = ods::load(&saved).unwrap();
    assert_eq!(reopened.differing, 0);
    for (a, want) in [("A1", "15"), ("B1", "20"), ("C1", "35"), ("B4", "hello"), ("A7", "merged"), ("E10", "30")] {
        assert_eq!(show(&reopened.wb, a), want, "{}", a);
    }
}

// Found by opening saved files in OpenOffice 4.1.17: a cell styled as currency or a date
// loses that format on loading unless its value is stored in the matching type.
#[test]
fn e2981_edited_cells_keep_their_number_format() {
    let xml = concat!(
        "<?xml version=\"1.0\"?><office:document-content xmlns:office=\"o\" xmlns:style=\"s\" xmlns:number=\"n\" xmlns:of=\"f\">",
        "<office:automatic-styles>",
        "<number:currency-style style:name=\"N1\"><number:currency-symbol>$</number:currency-symbol>",
        "<number:number number:decimal-places=\"2\"/></number:currency-style>",
        "<number:date-style style:name=\"N2\"><number:year/></number:date-style>",
        "<style:style style:name=\"ce1\" style:family=\"table-cell\" style:parent-style-name=\"Default\" style:data-style-name=\"N1\"/>",
        "<style:style style:name=\"ce2\" style:family=\"table-cell\" style:data-style-name=\"N2\"/>",
        "<style:style style:name=\"ce3\" style:family=\"table-cell\" style:parent-style-name=\"ce1\"/>",
        "</office:automatic-styles>",
        "<office:body><office:spreadsheet><table:table table:name=\"Data\">",
        "<table:table-column table:default-cell-style-name=\"ce1\"/>",
        "<table:table-column table:number-columns-repeated=\"4\" table:default-cell-style-name=\"Default\"/>",
        "<table:table-row>",
        "<table:table-cell office:value-type=\"currency\" office:currency=\"USD\" office:value=\"200\"><text:p>$200.00</text:p></table:table-cell>",
        "<table:table-cell table:style-name=\"ce3\" table:formula=\"of:=[.A1]*2\" office:value-type=\"currency\" office:currency=\"USD\" office:value=\"400\">",
        "<text:p>$400.00</text:p></table:table-cell>",
        "<table:table-cell table:style-name=\"ce2\" office:value-type=\"date\" office:date-value=\"2004-07-08\"><text:p>2004</text:p></table:table-cell>",
        "<table:table-cell table:style-name=\"ce3\" office:value-type=\"string\"><text:p>label</text:p></table:table-cell>",
        "</table:table-row>",
        "<table:table-row><table:table-cell table:number-columns-repeated=\"4\"/></table:table-row>",
        "</table:table></office:spreadsheet></office:body></office:document-content>"
    );
    let package = zip::write(&[
        ("mimetype", &b"application/vnd.oasis.opendocument.spreadsheet"[..], true),
        ("content.xml", xml.as_bytes(), false),
        ("styles.xml", &b"<office:styles><style:style style:name=\"Default\" style:family=\"table-cell\"/></office:styles>"[..], false),
    ]);
    let mut wb = ods::load(&package).unwrap().wb;
    let original = ods::Original { package, sheets: 1 };
    set(&mut wb, "A1", "250");
    set(&mut wb, "C1", "2026-12-25");
    set(&mut wb, "D1", "7");
    set(&mut wb, "A2", "5");
    set(&mut wb, "E2", "2026-01-02");
    set(&mut wb, "A5", "9");

    let saved = ods::save_patched(&mut wb, &original).unwrap();
    let pkg = zip::Zip::open(&saved).unwrap();
    let out = String::from_utf8(pkg.read("content.xml", 1 << 20).unwrap().unwrap()).unwrap();
    for kept in [
        // Styled by its column: still currency, in the same currency.
        "<table:table-cell office:currency=\"USD\" office:value-type=\"currency\" office:value=\"250\">",
        // A formula that was not edited keeps the type of its stored result.
        "table:style-name=\"ce3\" table:formula=\"of:=[.A1]*2\" office:currency=\"USD\" office:value-type=\"currency\" office:value=\"500\"",
        "table:style-name=\"ce2\" office:value-type=\"date\" office:date-value=\"2026-12-25\"",
        // A number typed over text in a currency cell, where the style is inherited.
        "table:style-name=\"ce3\" office:value-type=\"currency\" office:value=\"7\"",
        "<table:table-cell office:value-type=\"currency\" office:value=\"5\">",
        // No format of its own or from its column: the date gets one of this writer's styles.
        "table:style-name=\"ow_date\" office:value-type=\"date\" office:date-value=\"2026-01-02\"",
        // OpenOffice applies a column's style only to cells the file contains: a number typed
        // below them is plain, and has to say so once it is in the file.
        "<table:table-row table:number-rows-repeated=\"2\"><table:table-cell table:style-name=\"Default\"/></table:table-row>",
        "<table:table-cell table:style-name=\"Default\" office:value-type=\"float\" office:value=\"9\">",
    ] {
        assert!(out.contains(kept), "missing: {}\nin: {}", kept, out);
    }
    assert_eq!(ods::load(&saved).unwrap().differing, 0);
}

fn ar(range: &str) -> calc_engine::workbook::Area {
    let (a, b) = range.split_once(':').unwrap_or((range, range));
    let ((r1, c1), (r2, c2)) = (at(a), at(b));
    calc_engine::workbook::Area { sheet: 0, r1, c1, r2, c2 }
}

fn typed(wb: &Workbook, a: &str) -> String {
    let (r, c) = at(a);
    wb.input_text(0, r, c)
}

// Specification, "Calculation, charts, and presentation": reference updates are a distinct
// stage. Each expectation below was confirmed by OpenOffice 4.1.17 doing the same operation.
#[test]
fn spec_reference_updates_on_copy_move_and_sort() {
    let mut wb = Workbook::new();
    for (a, v) in [
        ("A1", "5"), ("A2", "3"), ("A3", "9"),
        ("B1", "=A1*2"), ("B2", "=$A$1+A2"), ("B3", "=SUM(A1:A3)"),
        ("C1", "=A1+A2"), ("C2", "x"), ("C3", "=A3"),
    ] {
        set(&mut wb, a, v);
    }
    // Copying moves relative references and leaves absolute ones.
    wb.copy_range(ar("B1:B2"), ar("D1")).unwrap();
    assert_eq!((typed(&wb, "D1"), typed(&wb, "D2")), ("=C1*2".to_string(), "=$A$1+C2".to_string()));
    // Filling a larger destination repeats the source.
    wb.copy_range(ar("B1"), ar("B5:B7")).unwrap();
    assert_eq!(typed(&wb, "B7"), "=A7*2");
    // A reference pushed off the sheet keeps its shape and becomes an error.
    wb.copy_range(ar("B1"), ar("A9")).unwrap();
    assert_eq!((typed(&wb, "A9"), show(&wb, "A9")), ("=#REF!9*2".to_string(), "#REF!".to_string()));
    wb.undo().unwrap();
    assert_eq!(show(&wb, "A9"), "");

    // Moving cells: references to them follow; a range only partly moved does not.
    wb.move_range(ar("A1:A2"), 0, 5).unwrap();
    assert_eq!((typed(&wb, "C1"), show(&wb, "C1")), ("=F1+F2".to_string(), "8".to_string()));
    assert_eq!((typed(&wb, "B1"), typed(&wb, "B2")), ("=F1*2".to_string(), "=$F$1+F2".to_string()));
    assert_eq!((typed(&wb, "B3"), show(&wb, "B3")), ("=SUM(A1:A3)".to_string(), "9".to_string()));
    wb.undo().unwrap();
    assert_eq!((typed(&wb, "C1"), show(&wb, "B3")), ("=A1+A2".to_string(), "17".to_string()));

    // Sorting rows: numbers ascending, formulas keep pointing at their own row.
    wb.sort_range(ar("A1:C3"), 0, true).unwrap();
    assert_eq!((show(&wb, "A1"), show(&wb, "A2"), show(&wb, "A3")), ("3".to_string(), "5".to_string(), "9".to_string()));
    assert_eq!((typed(&wb, "B2"), show(&wb, "C1")), ("=A2*2".to_string(), "x".to_string()));
    wb.sort_range(ar("A1:C3"), 2, false).unwrap();
    assert_eq!(show(&wb, "C1"), "x", "text sorts after numbers, so first when descending");
    assert_eq!(wb.region(0, 1, 1), ar("A1:D3"));
}

// Check the E2981 save constraint before moving references, including when a formula cannot compile.
#[test]
fn spec_line_edit_keeps_unreadable_formulas_savable() {
    use calc_engine::workbook::LineOp;
    let xml = sheet_xml(r#"<table:table-row>
        <table:table-cell office:value-type="float" office:value="7"/>
        <table:table-cell table:formula="of:=[.A1]+" office:value-type="float" office:value="8"/>
        <table:table-cell table:formula="of:=[.A1]+2" office:value-type="float" office:value="9"/>
        </table:table-row>"#);
    let original = ods::Original { package: package(&xml), sheets: 1 };
    let mut wb = ods::load(&original.package).unwrap().wb;
    assert_eq!(wb.unreadable_formulas(), 1);
    set(&mut wb, "A2", "12");
    wb.undo().unwrap();
    for (rows, insert, at) in [(true, true, 0), (false, true, 1), (true, false, 1), (false, false, 0)] {
        let failure = wb.edit_lines(LineOp { sheet: 0, rows, at, n: 1, insert }).unwrap_err();
        assert!(failure.contains("Data.B1"), "{}", failure);
        assert!(!wb.structure_changed());
        assert_eq!(show(&wb, "A1"), "7");
    }
    wb.redo().unwrap();
    assert_eq!(show(&wb, "A2"), "12");
    let saved = ods::save_patched(&mut wb, &original).unwrap();
    assert_eq!(ods::load(&saved).unwrap().wb.unreadable_formulas(), 1);
    wb.edit_lines(LineOp { sheet: 0, rows: false, at: 1, n: 1, insert: false }).unwrap();
    assert_eq!(wb.unreadable_formulas(), 0);
    assert_eq!(show(&wb, "B1"), "9");
    let saved = ods::save_patched(&mut wb, &original).unwrap();
    assert_eq!(show(&ods::load(&saved).unwrap().wb, "B1"), "9");
    wb.undo().unwrap();
    assert_eq!(wb.unreadable_formulas(), 1);
    assert!(!wb.structure_changed());
    wb.redo().unwrap();
    assert_eq!(wb.unreadable_formulas(), 0);
}

// Specification, "Calculation, charts, and presentation": reference updates when rows and
// columns are inserted or deleted. Formula texts confirmed against OpenOffice 4.1.17.
#[test]
fn spec_reference_updates_on_insert_and_delete() {
    use calc_engine::workbook::LineOp;
    let line = |rows: bool, at: u32, n: u32, insert: bool| LineOp { sheet: 0, rows, at, n, insert };
    let mut wb = Workbook::new();
    for (a, v) in [("A1", "1"), ("A2", "2"), ("A3", "3"), ("A4", "4"), ("B1", "=SUM(A1:A4)"), ("B2", "=A3*10"), ("C1", "=A4"), ("D1", "=$A$2")] {
        set(&mut wb, a, v);
    }
    // Rows inserted inside a range widen it; references below move down.
    wb.edit_lines(line(true, 1, 2, true)).unwrap();
    assert_eq!((typed(&wb, "B1"), show(&wb, "B1")), ("=SUM(A1:A6)".to_string(), "10".to_string()));
    assert_eq!((typed(&wb, "B4"), typed(&wb, "C1"), typed(&wb, "D1")), ("=A5*10".to_string(), "=A6".to_string(), "=$A$4".to_string()));
    wb.undo().unwrap();
    assert_eq!((typed(&wb, "B1"), typed(&wb, "B2")), ("=SUM(A1:A4)".to_string(), "=A3*10".to_string()));

    // Deleting rows narrows ranges; a reference to a deleted cell becomes #REF!.
    wb.edit_lines(line(true, 1, 2, false)).unwrap();
    assert_eq!((typed(&wb, "B1"), show(&wb, "B1")), ("=SUM(A1:A2)".to_string(), "5".to_string()));
    assert_eq!((typed(&wb, "C1"), typed(&wb, "D1"), show(&wb, "D1")), ("=A2".to_string(), "=$A$#REF!".to_string(), "#REF!".to_string()));
    assert_eq!(show(&wb, "B2"), "", "the formula in a deleted row is gone");
    wb.undo().unwrap();
    assert_eq!((typed(&wb, "B2"), show(&wb, "B2"), typed(&wb, "D1")), ("=A3*10".to_string(), "30".to_string(), "=$A$2".to_string()));
    wb.redo().unwrap();
    assert_eq!(typed(&wb, "B1"), "=SUM(A1:A2)");
    assert!(wb.structure_changed());

    // Columns behave the same way.
    wb.edit_lines(line(false, 0, 1, true)).unwrap();
    assert_eq!((typed(&wb, "C1"), show(&wb, "B2")), ("=SUM(B1:B2)".to_string(), "4".to_string()));
    wb.edit_lines(line(false, 0, 1, false)).unwrap();
    assert_eq!((typed(&wb, "B1"), show(&wb, "B1")), ("=SUM(A1:A2)".to_string(), "5".to_string()));
    for _ in 0..3 {
        wb.undo().unwrap();
    }
    assert_eq!((typed(&wb, "B1"), show(&wb, "B1"), show(&wb, "A4")), ("=SUM(A1:A4)".to_string(), "10".to_string(), "4".to_string()));
    assert!(!wb.structure_changed());
}

// Documentation ch.12 (E2981): a save must write what the user sees. After rows and columns
// are inserted or deleted, the saved file keeps its formatting and its addresses follow.
// The rules for what an inserted row or column looks like were read off OpenOffice 4.1.17.
#[test]
fn e2981_saving_follows_inserted_and_deleted_rows_and_columns() {
    use calc_engine::workbook::LineOp;
    let xml = concat!(
        "<?xml version=\"1.0\"?><office:document-content xmlns:office=\"o\" xmlns:style=\"s\" xmlns:number=\"n\" xmlns:of=\"f\">",
        "<office:body><office:spreadsheet><table:table table:name=\"Data\" table:print-ranges=\"Data.A1:Data.C2\">",
        "<table:table-column table:style-name=\"narrow\"/><table:table-column table:style-name=\"wide\" table:number-columns-repeated=\"2\"/>",
        "<table:table-row table:style-name=\"ro1\">",
        "<table:table-cell table:style-name=\"ce1\" office:value-type=\"float\" office:value=\"10\"><text:p>10</text:p></table:table-cell>",
        "<table:table-cell table:style-name=\"ce1\" office:value-type=\"float\" office:value=\"20\"><text:p>20</text:p></table:table-cell>",
        "<table:table-cell table:style-name=\"ce2\" table:formula=\"of:=[.A1]+[.B1]\" office:value-type=\"float\" office:value=\"30\">",
        "<text:p>30</text:p></table:table-cell></table:table-row>",
        "<table:table-row table:style-name=\"ro2\">",
        "<table:table-cell office:value-type=\"string\"><text:p>gone</text:p><draw:frame draw:name=\"chart\"/></table:table-cell>",
        "<table:table-cell table:number-columns-repeated=\"2\"/></table:table-row>",
        "<table:table-row table:style-name=\"ro3\">",
        "<table:table-cell table:formula=\"of:=SUM([.A1:.A2])\" office:value-type=\"float\" office:value=\"10\"><text:p>10</text:p></table:table-cell>",
        "<table:table-cell table:number-columns-repeated=\"2\"/></table:table-row>",
        "</table:table></office:spreadsheet></office:body></office:document-content>"
    );
    let package = package(xml);
    let mut wb = ods::load(&package).unwrap().wb;
    let original = ods::Original { package, sheets: 1 };
    let line = |rows: bool, at: u32, n: u32, insert: bool| LineOp { sheet: 0, rows, at, n, insert };
    wb.edit_lines(line(false, 1, 1, true)).unwrap(); // a column before B
    wb.edit_lines(line(true, 1, 1, false)).unwrap(); // delete row 2
    wb.edit_lines(line(true, 1, 2, true)).unwrap(); // two rows above the new row 2

    let saved = ods::save_patched(&mut wb, &original).unwrap();
    let pkg = zip::Zip::open(&saved).unwrap();
    let out = String::from_utf8(pkg.read("content.xml", 1 << 20).unwrap().unwrap()).unwrap();
    for kept in [
        // The print range follows the cells.
        "table:print-ranges=\"Data.A1:Data.D1\"",
        // The new column has the width of the column it pushed along.
        "<table:table-column table:style-name=\"narrow\"/><table:table-column table:style-name=\"wide\"/>\
         <table:table-column table:style-name=\"wide\" table:number-columns-repeated=\"2\"/>",
        // Its cells are formatted like the cell to their left, and formulas are updated.
        "office:value=\"10\"><text:p>10</text:p></table:table-cell><table:table-cell table:style-name=\"ce1\"/>",
        "table:style-name=\"ce2\" table:formula=\"of:=[.A1]+[.C1]\" office:value-type=\"float\" office:value=\"30\"",
        // The new rows are formatted like the row above them.
        "<table:table-row table:style-name=\"ro1\" table:number-rows-repeated=\"2\">\
         <table:table-cell table:style-name=\"ce1\"/><table:table-cell table:style-name=\"ce1\"/>\
         <table:table-cell table:style-name=\"ce1\"/><table:table-cell table:style-name=\"ce2\"/></table:table-row>",
        // The chart anchored in the deleted row moves to the row that took its place.
        "table:formula=\"of:=SUM([.A1:.A1])\" office:value-type=\"float\" office:value=\"10\"><text:p>10</text:p><draw:frame draw:name=\"chart\"/>",
    ] {
        assert!(out.contains(kept), "missing: {}\nin: {}", kept, out);
    }
    assert!(!out.contains("gone"));
    let reopened = ods::load(&saved).unwrap();
    assert_eq!(reopened.differing, 0);
    for (a, want) in [("A1", "10"), ("C1", "20"), ("D1", "30"), ("A4", "10"), ("B1", "")] {
        assert_eq!(show(&reopened.wb, a), want, "{}", a);
    }
}

// Documentation ch.4 and ch.11: an edit is a recorded change that can be reversed as one step.
#[test]
fn edits_can_be_undone_and_redone() {
    let mut wb = Workbook::new();
    set(&mut wb, "A1", "1");
    set(&mut wb, "B1", "=A1*10");
    set(&mut wb, "A1", "5");
    assert_eq!(show(&wb, "B1"), "50");
    assert_eq!(wb.undo(), Some(1));
    assert_eq!((show(&wb, "A1"), show(&wb, "B1")), ("1".to_string(), "10".to_string()));
    assert_eq!(wb.undo(), Some(0));
    assert_eq!(show(&wb, "B1"), "", "the formula itself is undone");
    assert_eq!(wb.redo(), Some(1));
    assert_eq!(wb.redo(), Some(1));
    assert_eq!(show(&wb, "B1"), "50");
    assert_eq!(wb.redo(), None);
    wb.clear_range(calc_engine::workbook::Area { sheet: 0, r1: 0, c1: 0, r2: 0, c2: 1 }).unwrap();
    assert_eq!(wb.cell_count(), 0);
    assert_eq!(wb.undo(), Some(1), "clearing a range is undone as one step");
    assert_eq!(show(&wb, "B1"), "50");
    assert_eq!(wb.input_text(0, 0, 1), "=A1*10");
}

// The demonstration workbook must be internally consistent at any size, and an
// edit at the top must flow down the whole running-total chain.
#[test]
fn demo_workbook_is_consistent() {
    let mut wb = demo(20_000);
    assert_eq!(wb.formula_count(), 60_006);
    assert_eq!(show(&wb, "I1"), "20000");
    assert_eq!(show(&wb, "I6"), "0", "the SUM and the running total agree");
    let before = wb.value_at(0, 20_000, 5);
    let recalculated = set(&mut wb, "B2", "1000");
    assert!(recalculated >= 20_000, "recalculated {}", recalculated);
    assert_ne!(wb.value_at(0, 20_000, 5), before);
    assert_eq!(show(&wb, "I6"), "0");
}

#[test]
fn common_functions() {
    let mut wb = Workbook::new();
    for (i, v) in ["3", "1", "4", "1", "5", "apple", "Banana"].iter().enumerate() {
        wb.set_input(0, i as u32, 0, v).unwrap();
    }
    let cases = [
        ("=SUM(A1:A5)", "14"),
        ("=AVERAGE(A1:A5)", "2.8"),
        ("=MIN(A1:A5)&\"/\"&MAX(A1:A5)", "1/5"),
        ("=COUNT(A1:A7)&\"/\"&COUNTA(A1:A7)", "5/7"),
        ("=COUNTIF(A1:A5;\">1\")", "3"),
        ("=SUMIF(A1:A5;1)", "2"),
        ("=MEDIAN(A1:A5)", "3"),
        ("=ROUND(2.675;2)", "2.68"),
        ("=ROUND(-1.5)", "-2"),
        ("=ROUNDUP(1.1;0)&ROUNDDOWN(2.3*100;0)", "2230"),
        ("=INT(-1.5)&\"|\"&MOD(-7;3)", "-2|2"),
        ("=-2^2", "4"),
        ("=2^3^2", "64"),
        ("=10%+1", "1.1"),
        ("=1+2*3", "7"),
        ("=(1+2)*3", "9"),
        ("=\"a\"&1&TRUE()", "a11"),
        ("=1=1", "TRUE"),
        ("=\"abc\"=\"ABC\"", "FALSE"),
        ("=\"A\">\"a\"", "TRUE"),
        ("=\"@\"<\"&\"", "TRUE"),
        ("=\"\"&PI()", "3.14159265358979"),
        ("=(-2)^0.5", "#VALUE!"),
        ("=COUNTA(A1:A2:A5)", "5"),
        ("=RANK(4;A1:A5)", "2"),
        ("=1<\"a\"", "TRUE"),
        ("=IF(A1>2;\"big\";\"small\")", "big"),
        ("=AND(A1>2;A2>2)", "FALSE"),
        ("=LEN(A6)&UPPER(LEFT(A7;3))&MID(A6;2;3)&RIGHT(A6;2)", "5BANpplle"),
        ("=FIND(\"an\";A7)&\"/\"&SEARCH(\"B\";A7)", "2/1"),
        ("=SUBSTITUTE(A7;\"an\";\"AN\";2)", "BanANa"),
        ("=TRIM(\"  a   b \")", "a b"),
        ("=VLOOKUP(4;A1:A5;1;0)", "4"),
        ("=MATCH(\"banana\";A1:A7;0)", "7"),
        ("=INDEX(A1:A7;6)", "apple"),
        ("=WEEKDAY(DATE(2026;12;23))", "4"),
        ("=TEXTJOIN(1)", "#NAME?"),
        ("=\"3\"+1", "4"),
        ("=\"3.5\"+1", "#VALUE!"),
        ("=\"x\"+1", "#VALUE!"),
        ("=0.1+0.2", "0.3"),
        ("=1/3", "0.3333333333"),
        ("=1E+20*10", "1E+021"),
        ("=sum(a1,a2)", "4"),
    ];
    for (i, (formula, want)) in cases.iter().enumerate() {
        wb.set_input(0, i as u32, 2, formula).unwrap();
        let got = wb.cell(0, i as u32, 2).map(|c| wb.display_cell(c).0).unwrap_or_default();
        assert_eq!(&got, want, "{}", formula);
    }
}

#[test]
fn financial_formulas_recalculate_and_roundtrip() {
    let mut wb = Workbook::new();
    for (cell, formula, expected) in [
        ("A1", "=PMT(0;12;1200)", "-100"),
        ("A2", "=FV(0.1;2;-100;0;1)", "231"),
        ("A3", "=PV(0.1;2;0;-121)", "100"),
        ("A4", "=NPER(0;A1;1200)", "12"),
        ("A5", "=NPV(0.1;110;121)", "200"),
        ("A6", "=SLN(1000;100;3)", "300"),
        ("A7", "=SYD(1000;100;3;1)", "450"),
    ] {
        set(&mut wb, cell, formula);
        assert_eq!(show(&wb, cell), expected, "{formula}");
    }
    set(&mut wb, "A1", "-200");
    let loaded = ods::load(&ods::save(&wb)).unwrap();
    assert_eq!(show(&loaded.wb, "A4"), "6");
    assert_eq!(loaded.differing, 0);
}

#[test]
fn database_criteria_combine_fields_and_alternative_rows() {
    let mut wb = Workbook::new();
    for (cell, input) in [
        ("A1", "Type"), ("B1", "Amount"), ("A2", "Red"), ("B2", "2"),
        ("A3", "Red"), ("B3", "7"), ("A4", "Blue"), ("B4", "12"),
        ("D1", "Type"), ("E1", "Amount"), ("D2", "Red"), ("E2", ">3"), ("D3", "Blue"),
        ("F1", "=DSUM(A1:B4;2;D1:E3)"), ("F2", r#"=DGET(A1:B4;"Amount";D1:E2)"#),
        ("F3", "=DAVERAGE(A1:B4;2;D1:E3)"), ("F4", "=DCOUNT(A1:B4;2;D1:E3)"),
    ] {
        set(&mut wb, cell, input);
    }
    assert_eq!(show(&wb, "F1"), "19");
    assert_eq!(show(&wb, "F2"), "7");
    assert_eq!(show(&wb, "F3"), "9.5");
    assert_eq!(show(&wb, "F4"), "2");
    set(&mut wb, "E2", ">0");
    assert_eq!(show(&wb, "F1"), "21");
    assert_eq!(show(&wb, "F4"), "3");
}

#[test]
fn computed_references_follow_address_and_target_edits() {
    let mut wb = Workbook::new();
    for (cell, input) in [
        ("A1", "3"), ("A2", "5"), ("A3", "7"), ("B1", "A2"), ("B2", "1"),
        ("C1", "=INDIRECT(B1)"), ("C2", "=SUM(OFFSET(A1;B2;0;2;1))"), ("C3", "=C1+C2"),
    ] {
        set(&mut wb, cell, input);
    }
    assert_eq!(show(&wb, "C3"), "17");
    set(&mut wb, "A2", "10");
    assert_eq!(show(&wb, "C3"), "27");
    set(&mut wb, "B1", "A3");
    set(&mut wb, "B2", "0");
    assert_eq!(show(&wb, "C3"), "20");
    set(&mut wb, "A3", "9");
    assert_eq!(show(&wb, "C3"), "22");
    let loaded = ods::load(&ods::save(&wb)).unwrap();
    assert_eq!(show(&loaded.wb, "C3"), "22");
}

#[test]
fn indirect_accepts_excel_sheet_separator_and_quoted_names() {
    let mut wb = Workbook::new();
    wb.add_sheet("Other tab").unwrap();
    wb.set_input(1, 0, 0, "27").unwrap();
    set(&mut wb, "A1", r#"=INDIRECT("'Other tab'!A$1")"#);
    assert_eq!(show(&wb, "A1"), "27");
    wb.set_input(1, 0, 0, "42").unwrap();
    assert_eq!(show(&wb, "A1"), "42");
}

#[test]
fn lookup_constant_tables_preserve_quoted_delimiters() {
    let mut wb = Workbook::new();
    set(&mut wb, "A1", r#"=VLOOKUP(3;{1;"low"|2;"a;b|c"|4;"high"};2)"#);
    set(&mut wb, "A2", r#"=HLOOKUP("b";{"a";"b"|7;9};2;0)"#);
    assert_eq!(show(&wb, "A1"), "a;b|c");
    assert_eq!(show(&wb, "A2"), "9");
    let loaded = ods::load(&ods::save(&wb)).unwrap();
    assert_eq!(show(&loaded.wb, "A1"), "a;b|c");
}

#[test]
fn text_masks_use_live_values_and_calendar_dates() {
    let mut wb = Workbook::new();
    for (formula, expected) in [
        (r#"=TEXT(DATE(2026;12;28);"aaa")"#, "Mon"),
        (r#"=TEXT(DATE(2026;12;28);"yyyy-mm-dd")"#, "2026-12-28"),
        (r#"=TEXT(0.125;"0.0%")"#, "12.5%"),
        (r##"=TEXT(1234.5;"#,##0.00")"##, "1,234.50"),
        ("=ROMAN(1994)", "MCMXCIV"),
        ("=ROMAN(499;4)", "ID"),
    ] {
        set(&mut wb, "A1", formula);
        assert_eq!(show(&wb, "A1"), expected);
    }
}

#[test]
fn complex_numbers_roundtrip_and_parse_exponent_signs() {
    let mut wb = Workbook::new();
    for (formula, expected) in [
        (r#"=IMREAL("1.2e-3-5i")"#, "0.0012"),
        (r#"=IMAGINARY("2-j")"#, "-1"),
        (r#"=IMDIV("3+4i";"i")"#, "4-3i"),
        (r#"=IMPRODUCT("2+j";"2-j")"#, "5"),
        (r#"=IMSQRT("-5+12i")"#, "2+3i"),
        (r#"=IMABS(COMPLEX(3;4))"#, "5"),
    ] {
        set(&mut wb, "A1", formula);
        assert_eq!(show(&wb, "A1"), expected);
    }
}

#[test]
fn cancellation_and_complex_trigonometry_keep_small_components() {
    let mut wb = Workbook::new();
    set(&mut wb, "A1", "=0.3-0.1-0.2");
    assert_eq!(show(&wb, "A1"), "0");
    set(&mut wb, "A1", r#"=IMREAL(IMTAN("-5+12i"))*1E11"#);
    let Value::Num(v) = wb.value_at(0, 0, 0) else { panic!("numeric result expected") };
    assert!((v - 4.10750577733132).abs() < 1e-12);
}

#[test]
fn aggregates_span_sheets_and_constant_arrays() {
    let mut wb = Workbook::new();
    wb.add_sheet("Middle").unwrap();
    wb.add_sheet("Last").unwrap();
    for index in 0..3 {
        wb.set_input(index, 0, 0, "3").unwrap();
    }
    set(&mut wb, "C1", "=SUM(Sheet1.A1:Last.A1)");
    assert_eq!(show(&wb, "C1"), "9");
    wb.set_input(1, 0, 0, "8").unwrap();
    assert_eq!(show(&wb, "C1"), "14");
    set(&mut wb, "C2", "=SUM({1;2|3;4})");
    assert_eq!(show(&wb, "C2"), "10");
    let loaded = ods::load(&ods::save(&wb)).unwrap();
    assert_eq!(show(&loaded.wb, "C1"), "14");
    assert_eq!(show(&loaded.wb, "C2"), "10");
}

#[test]
fn quoted_hash_sheet_names_keep_references_when_lines_move() {
    use calc_engine::workbook::LineOp;

    let mut wb = Workbook::new();
    wb.sheets[0].name = "Report".into();
    for (name, first, second) in [
        ("Ops #1", "11", "12"), ("Plan #REF!", "21", "22"), ("Road #2's figures", "31", "32"),
    ] {
        let sheet = wb.add_sheet(name).unwrap();
        wb.set_input(sheet, 1, 1, first).unwrap();
        wb.set_input(sheet, 2, 1, second).unwrap();
    }
    for (address, text) in [
        ("A1", "='Ops #1'.B2+'Plan #REF!'.B2"),
        ("A2", "=SUM('Ops #1'.B2:B3)"),
        ("A3", "='Road #2''s figures'.B2"),
        ("A4", "='Ops #1'.$B$3+'Road #2''s figures'.B3"),
    ] {
        set(&mut wb, address, text);
    }
    let original = ods::Original { package: ods::save(&wb), sheets: 4 };
    let mut loaded = ods::load(&original.package).unwrap().wb;
    for (address, displayed) in [("A1", "32"), ("A2", "23"), ("A3", "31"), ("A4", "44")] {
        assert_eq!(show(&loaded, address), displayed);
    }
    loaded.edit_lines(LineOp { sheet: 1, rows: true, at: 0, n: 1, insert: true }).unwrap();
    loaded.edit_lines(LineOp { sheet: 3, rows: false, at: 0, n: 1, insert: true }).unwrap();
    loaded.set_input(1, 2, 1, "15").unwrap();
    let saved = ods::save_patched(&mut loaded, &original).unwrap();
    let reopened = ods::load(&saved).unwrap().wb;
    for (address, displayed) in [("A1", "36"), ("A2", "27"), ("A3", "31"), ("A4", "44")] {
        assert_eq!(show(&reopened, address), displayed);
    }
}

#[test]
fn annotations_survive_edits_and_preserve_the_formula() {
    let mut wb = Workbook::new();
    set(&mut wb, "A1", "=2+3");
    wb.comment(0, 0, 0, "Original note").unwrap();
    wb.comment(0, 4, 3, "Empty cell").unwrap();
    let bytes = ods::save(&wb);
    let mut loaded = ods::load(&bytes).unwrap().wb;
    assert_eq!(show(&loaded, "A1"), "5");
    loaded.comment(0, 0, 0, "Updated & verified").unwrap();
    loaded.comment(0, 4, 3, "").unwrap();
    loaded.undo().unwrap();
    assert_eq!(loaded.comments.len(), 1);
    loaded.redo().unwrap();
    let original = ods::Original { package: bytes, sheets: 1 };
    let changed = ods::save_patched(&mut loaded, &original).unwrap();
    let archive = zip::Zip::open(&changed).unwrap();
    let xml = String::from_utf8(archive.read("content.xml", 100000).unwrap().unwrap()).unwrap();
    assert!(xml.contains("Updated &amp; verified"));
    assert!(!xml.contains("Original note") && !xml.contains("Empty cell"));
    let reopened = ods::load(&changed).unwrap().wb;
    assert!(is_formula(&reopened, "A1"));
    assert_eq!(show(&reopened, "A1"), "5");
}

#[test]
fn sumproduct_matches_array_and_range_shapes() {
    let mut wb = Workbook::new();
    set(&mut wb, "A1", "3");
    set(&mut wb, "B1", "2");
    set(&mut wb, "C1", "1");
    set(&mut wb, "A2", "=SUMPRODUCT({1;2;3};{3;2;1})");
    set(&mut wb, "B2", "=SUMPRODUCT(A1:C1;{1;2;3})");
    set(&mut wb, "C2", "=SUMPRODUCT(A1:C1;{1|2|3})");
    assert_eq!(show(&wb, "A2"), "10");
    assert_eq!(show(&wb, "B2"), "10");
    assert_eq!(show(&wb, "C2"), "#VALUE!");
    set(&mut wb, "A1", "4");
    assert_eq!(show(&wb, "B2"), "11");
    let saved = ods::save(&wb);
    let loaded = ods::load(&saved).unwrap();
    assert_eq!(show(&loaded.wb, "B2"), "11");
}

#[test]
fn multikey_sort_is_stable_and_undoes_as_one_edit() {
    use calc_engine::workbook::Area;
    let mut wb = Workbook::new();
    for (address, value) in [
        ("A1", "B"), ("B1", "10"), ("A2", "A"), ("B2", "2"), ("A3", "A"), ("B3", "9"),
        ("C2", "=B2*2"), ("C3", "=B3*2"),
    ] {
        set(&mut wb, address, value);
    }
    let area = Area { sheet: 0, r1: 0, c1: 0, r2: 2, c2: 2 };
    wb.sort_by_columns(area, &[(0, true), (1, false)], false).unwrap();
    assert_eq!(show(&wb, "C1"), "18");
    assert_eq!(show(&wb, "A3"), "B");
    wb.undo().unwrap();
    assert_eq!(show(&wb, "A1"), "B");
    assert_eq!(show(&wb, "C3"), "18");
}

#[test]
fn manual_width_splits_column_runs_and_survives_an_edited_save() {
    let mut wb = Workbook::new();
    set(&mut wb, "D1", "unchanged");
    wb.resize_column(0, 1, 192).unwrap();
    let bytes = ods::save(&wb);
    let mut loaded = ods::load(&bytes).unwrap().wb;
    loaded.resize_column(0, 5, 96).unwrap();
    loaded.undo().unwrap();
    assert!(loaded.widths.is_empty());
    loaded.redo().unwrap();
    let original = ods::Original { package: bytes, sheets: 1 };
    let output = ods::save_patched(&mut loaded, &original).unwrap();
    let xml = zip::Zip::open(&output).unwrap().read("content.xml", 100000).unwrap().unwrap();
    let xml = String::from_utf8(xml).unwrap();
    assert!(xml.contains("2.000000in") && xml.contains("1.000000in"));
    assert_eq!(show(&ods::load(&output).unwrap().wb, "D1"), "unchanged");
}

#[test]
fn indirect_r1c1_tracks_relative_absolute_and_invalid_coordinates() {
    let mut wb = Workbook::new();
    set(&mut wb, "A1", "5");
    set(&mut wb, "A2", "7");
    set(&mut wb, "B2", r#"=SUM(INDIRECT("R[-1]C[-1]:RC[-1]";0))"#);
    assert_eq!(show(&wb, "B2"), "12");
    set(&mut wb, "A2", "10");
    assert_eq!(show(&wb, "B2"), "15");
    set(&mut wb, "B2", r#"=INDIRECT("R1C1";0)"#);
    assert_eq!(show(&wb, "B2"), "5");
    set(&mut wb, "B2", r#"=INDIRECT("R0C1";0)"#);
    assert_eq!(show(&wb, "B2"), "#REF!");
}

#[test]
fn chart_export_embeds_a_local_series_with_live_cell_addresses() {
    let mut wb = Workbook::new();
    wb.sheets[0].name = "Analysis".into();
    set(&mut wb, "A1", "Category");
    set(&mut wb, "B1", "Value");
    set(&mut wb, "A2", "North");
    set(&mut wb, "B2", "12");
    let package = ods::save_chart(&wb, 0).unwrap();
    let archive = zip::Zip::open(&package).unwrap();
    let chart = String::from_utf8(archive.read("Chart1/content.xml", 100000).unwrap().unwrap()).unwrap();
    assert!(chart.contains("Analysis.B2:.B2"));
    assert_eq!(show(&ods::load(&package).unwrap().wb, "B2"), "12");
}

#[test]
fn frequency_preserves_bin_order_and_recalculates_the_native_array() {
    let mut wb = Workbook::new();
    for (address, value) in [
        ("A1", "-1"), ("A2", "2"), ("A3", "2"), ("A4", "4"),
        ("A5", "7"), ("A6", "9"), ("A7", "Skip"), ("A9", "=TRUE()"),
        ("B1", "5"), ("B2", "2"), ("B3", "5"), ("B4", "8"), ("B5", "Skip bin"),
    ] {
        set(&mut wb, address, value);
    }
    wb.fill_matrix(0, 0, 3, "=FREQUENCY(A1:A9;B1:B5)").unwrap();
    let result = |wb: &Workbook| ["D1", "D2", "D3", "D4", "D5"].map(|address| show(wb, address));
    assert_eq!(result(&wb), ["1", "4", "0", "1", "1"]);
    set(&mut wb, "A4", "9");
    assert_eq!(result(&wb), ["0", "4", "0", "1", "2"]);
    let bytes = ods::save(&wb);
    assert_eq!(result(&ods::load(&bytes).unwrap().wb), ["0", "4", "0", "1", "2"]);
    set(&mut wb, "E1", "=INDEX(FREQUENCY({0;5;8};{5;2;5});2)");
    assert_eq!(show(&wb, "E1"), "1");
    set(&mut wb, "E2", "=FREQUENCY(A15:A19;B1:B4)");
    assert_eq!(show(&wb, "E2"), "#VALUE!");
    set(&mut wb, "A8", "=1/0");
    assert_eq!(result(&wb), ["#DIV/0!"; 5]);
}

#[test]
fn relinking_one_new_chart_series_survives_save_and_undo() {
    calc_engine::wb_new();
    let title = b"Revenue";
    assert_eq!(unsafe { calc_engine::wb_insert_chart(0, 0, 0, 2, 2, 0, title.as_ptr(), title.len()) }, 0);
    let rebind = |index, label, values| {
        let input = format!("HartChart1\n{label}\n{values}");
        unsafe { calc_engine::wb_chart_series_range(0, index, input.as_ptr(), input.len()) }
    };
    assert_eq!(rebind(1, "Sheet1.F1", "Sheet1.E2"), -1);
    assert_eq!(rebind(2, "Sheet1.F1", "Sheet1.E2:.E3"), -1);
    assert_eq!(rebind(1, "Sheet1.F1", "Sheet1.E2:.E3"), 0);
    let saved_xml = |part| {
        assert_eq!(calc_engine::wb_save(), 1);
        let saved = unsafe { std::slice::from_raw_parts(calc_engine::out_ptr(), calc_engine::out_len()) };
        let package = zip::Zip::open(saved).unwrap();
        String::from_utf8(package.read(part, 1 << 20).unwrap().unwrap()).unwrap()
    };
    let chart = saved_xml("HartChart1/content.xml");
    assert!(chart.contains("chart:values-cell-range-address=\"Sheet1.B2:.B3\""));
    assert!(chart.contains("chart:label-cell-address=\"Sheet1.F1\""));
    assert!(chart.contains("chart:values-cell-range-address=\"Sheet1.E2:.E3\""));
    assert!(saved_xml("content.xml").contains("draw:notify-on-update-of-ranges=\"Sheet1.A2:.A3 Sheet1.B1 Sheet1.B2:.B3 Sheet1.F1 Sheet1.E2:.E3\""));
    assert_eq!(calc_engine::wb_lines(0, 0, 5, 1, 0), -1);
    assert!(calc_engine::wb_lines(0, 0, 4, 1, 1) >= 0);
    let chart = saved_xml("HartChart1/content.xml");
    assert!(chart.contains("chart:label-cell-address=\"Sheet1.G1\""));
    assert!(chart.contains("chart:values-cell-range-address=\"Sheet1.F2:.F3\""));
    assert!(calc_engine::wb_undo() >= 0);
    assert!(calc_engine::wb_undo() >= 0);
    assert!(saved_xml("HartChart1/content.xml").contains("chart:values-cell-range-address=\"Sheet1.C2:.C3\""));
}

#[test]
fn chart_series_can_be_added_removed_and_rebound_after_a_count_change() {
    calc_engine::wb_new();
    let title = b"Revenue";
    assert_eq!(unsafe { calc_engine::wb_insert_chart(0, 0, 0, 2, 2, 0, title.as_ptr(), title.len()) }, 0);
    let object = b"HartChart1";
    let add = |input: &[u8]| unsafe { calc_engine::wb_add_chart_series(0, input.as_ptr(), input.len()) };
    let remove = |index| unsafe { calc_engine::wb_remove_chart_series(0, index, object.as_ptr(), object.len()) };
    let save = || {
        assert_eq!(calc_engine::wb_save(), 1);
        unsafe { std::slice::from_raw_parts(calc_engine::out_ptr(), calc_engine::out_len()).to_vec() }
    };
    let chart = |saved: &[u8]| {
        String::from_utf8(zip::Zip::open(saved).unwrap().read("HartChart1/content.xml", 1 << 20).unwrap().unwrap()).unwrap()
    };
    let forecast = b"HartChart1\nSheet1.F1\nSheet1.E2:.E3";
    assert_eq!(add(b"HartChart1\nSheet1.F1\nSheet1.E2"), -1);
    assert_eq!(add(forecast), 0);
    assert_eq!(chart(&save()).matches("<chart:series ").count(), 3);
    assert_eq!(remove(1), 0);
    let edited = chart(&save());
    assert_eq!(edited.matches("<chart:series ").count(), 2);
    assert!(!edited.contains("chart:values-cell-range-address=\"Sheet1.C2:.C3\""));
    assert!(edited.contains("chart:values-cell-range-address=\"Sheet1.E2:.E3\""));
    let rectangular = b"HartChart1\nSheet1.A1:.C3";
    assert_eq!(unsafe { calc_engine::wb_chart_data_range(0, rectangular.as_ptr(), rectangular.len()) }, 0);
    assert!(chart(&save()).contains("chart:values-cell-range-address=\"Sheet1.C2:.C3\""));
    assert!(calc_engine::wb_undo() >= 0);
    assert!(chart(&save()).contains("chart:values-cell-range-address=\"Sheet1.E2:.E3\""));
    assert_eq!(remove(1), 0);
    assert_eq!(remove(0), 0);
    let empty = save();
    assert_eq!(chart(&empty).matches("<chart:series ").count(), 0);
    assert_eq!(unsafe { calc_engine::wb_load(empty.as_ptr(), empty.len()) }, 1);
    assert_eq!(add(forecast), 0);
    assert_eq!(chart(&save()).matches("<chart:series ").count(), 1);
}

#[test]
fn chart_title_edit_is_undoable_and_preserves_linked_series() {
    let mut wb = Workbook::new();
    wb.sheets[0].name = "Analysis".into();
    set(&mut wb, "A1", "Category");
    set(&mut wb, "B1", "Value");
    set(&mut wb, "A2", "North");
    set(&mut wb, "B2", "12");
    let package = ods::save_chart(&wb, 0).unwrap();
    let mut wb = ods::load(&package).unwrap().wb;
    let original = ods::Original { package, sheets: 1 };
    let before = ods::read_chart(&original, &wb, "Chart1").unwrap();
    assert!(ods::set_chart_title(&original, &mut wb, 0, "../Chart1", "Refused").is_err());
    wb.sheets[0].protected = true;
    assert!(ods::set_chart_title(&original, &mut wb, 0, "Chart1", "Refused").is_err());
    wb.sheets[0].protected = false;
    ods::set_chart_title(&original, &mut wb, 0, "./Chart1", "Revenue & supply").unwrap();
    wb.undo().unwrap();
    assert_eq!(ods::read_chart(&original, &wb, "Chart1").unwrap(), before);
    wb.redo().unwrap();
    let saved = ods::save_patched(&mut wb, &original).unwrap();
    let chart = zip::Zip::open(&saved).unwrap().read("Chart1/content.xml", 100000).unwrap().unwrap();
    let chart = std::str::from_utf8(&chart).unwrap();
    assert!(chart.contains("Revenue &amp; supply</text:p></chart:title>"));
    assert!(chart.contains("Analysis.B2:.B2"));
    assert_eq!(show(&ods::load(&saved).unwrap().wb, "B2"), "12");
    ods::set_chart_title(&original, &mut wb, 0, "Chart1", "").unwrap();
    let cleared = ods::read_chart(&original, &wb, "Chart1").unwrap();
    assert!(!std::str::from_utf8(&cleared).unwrap().contains("<chart:title"));
}

#[test]
fn editing_a_saved_note_preserves_its_metadata_through_undo() {
    let xml = concat!(
        "<office:document-content><office:body><office:spreadsheet><table:table table:name=\"Sheet1\">",
        "<table:table-row><table:table-cell office:value-type=\"float\" office:value=\"10\">",
        "<office:annotation office:display=\"true\" svg:width=\"2cm\">",
        "<dc:creator>Reviewer</dc:creator><dc:date>2026-12-29T00:00:00</dc:date>",
        "<text:p>Original note</text:p></office:annotation><text:p>10</text:p>",
        "</table:table-cell></table:table-row></table:table></office:spreadsheet></office:body></office:document-content>"
    );
    let original = ods::Original { package: package(xml), sheets: 1 };
    let mut wb = ods::load(&original.package).unwrap().wb;
    let sheet_xml = |book: &mut Workbook| {
        let bytes = ods::save_patched(book, &original).unwrap();
        let zip = zip::Zip::open(&bytes).unwrap();
        String::from_utf8(zip.read("content.xml", 100_000).unwrap().unwrap()).unwrap()
    };

    wb.comment(0, 0, 0, "Edited note").unwrap();
    assert!(sheet_xml(&mut wb).contains("<dc:creator>Reviewer</dc:creator>"));
    set(&mut wb, "A1", "12");
    let edited = sheet_xml(&mut wb);
    assert!(edited.contains("office:display=\"true\" svg:width=\"2cm\""));
    assert!(edited.contains("<dc:date>2026-12-29T00:00:00</dc:date>"));
    assert!(edited.contains("<text:p>Edited note</text:p>") && edited.contains("office:value=\"12\""));
    wb.comment(0, 0, 0, "").unwrap();
    wb.comment(0, 0, 0, "New note").unwrap();
    let replaced = sheet_xml(&mut wb);
    assert!(replaced.contains("<office:annotation><text:p>New note</text:p>"));
    assert!(!replaced.contains("<dc:creator>"));
    wb.undo().unwrap();
    assert!(!sheet_xml(&mut wb).contains("<office:annotation"));
    wb.undo().unwrap();
    assert!(sheet_xml(&mut wb).contains("<dc:creator>Reviewer</dc:creator>"));
}

#[test]
fn validation_on_empty_cells_roundtrips_and_can_be_removed() {
    use calc_engine::workbook::Area;
    let mut wb = Workbook::new();
    let range = Area { sheet: 0, r1: 1, r2: 3, c1: 1, c2: 1 };
    wb.set_validation(range, "cell-content-is-whole-number() and cell-content-is-between(1;10)").unwrap();
    wb.undo().unwrap();
    assert!(wb.validations.is_empty());
    wb.redo().unwrap();
    let bytes = ods::save(&wb);
    let mut book = ods::load(&bytes).unwrap().wb;
    book.set_validation(Area { r2: 1, ..range }, "").unwrap();
    set(&mut book, "B2", "8");
    let saved = ods::save_patched(&mut book, &ods::Original { package: bytes, sheets: 1 }).unwrap();
    let content = zip::Zip::open(&saved).unwrap().read("content.xml", 100000).unwrap().unwrap();
    let text = String::from_utf8(content).unwrap();
    let alert = text.split_once("<table:error-message").unwrap().1.split_once("</table:error-message>").unwrap().0;
    assert!(alert.contains("table:message-type=\"stop\""));
    assert!(!alert.contains("<text:p>"), "an unnamed Stop rule must not acquire an alert on save");
    assert_eq!(text.matches("table:content-validation-name=").count(), 2);
    assert_eq!(show(&ods::load(&saved).unwrap().wb, "B2"), "8");
}

#[test]
fn subtotal_skips_nested_results_and_obeys_row_visibility() {
    let xml = sheet_xml(r#"
       <table:table-row><table:table-cell office:value-type="float" office:value="2"/></table:table-row>
       <table:table-row table:visibility="filter"><table:table-cell office:value-type="float" office:value="5"/></table:table-row>
       <table:table-row table:visibility="collapse"><table:table-cell office:value-type="float" office:value="7"/></table:table-row>"#);
    let mut wb = ods::load(&package(&xml)).unwrap().wb;
    set(&mut wb, "A4", "=SUBTOTAL(9;A1:A3)");
    set(&mut wb, "A5", "=SUBTOTAL(109;A1:A4)");
    set(&mut wb, "A6", "=SUBTOTAL(1;A1:A5)");
    assert_eq!(show(&wb, "A4"), "9");
    assert_eq!(show(&wb, "A5"), "Err:502");
    assert_eq!(show(&wb, "A6"), "4.5");
    set(&mut wb, "A1", "9");
    assert_eq!(show(&wb, "A6"), "8");
}

#[test]
fn reference_unions_and_intersections_survive_reopen() {
    let mut wb = Workbook::new();
    set(&mut wb, "A1", "2");
    set(&mut wb, "A2", "3");
    set(&mut wb, "A3", "4");
    set(&mut wb, "B1", "=SUM((A1:A2~A2:A3))");
    set(&mut wb, "B2", "=SUM(A1:A2!A2:A3)");
    assert_eq!(show(&wb, "B1"), "12");
    assert_eq!(show(&wb, "B2"), "3");
    set(&mut wb, "A2", "6");
    let reopened = ods::load(&ods::save(&wb)).unwrap().wb;
    assert_eq!(show(&reopened, "B1"), "18");
    assert_eq!(show(&reopened, "B2"), "6");
}

#[test]
fn moving_between_sheets_preserves_internal_and_external_dependencies() {
    use calc_engine::workbook::Area;
    let mut wb = Workbook::new();
    wb.add_sheet("Destination").unwrap();
    set(&mut wb, "A1", "3");
    set(&mut wb, "B1", "=A1+D1");
    set(&mut wb, "C1", "=B1*2");
    set(&mut wb, "D1", "7");
    let area = Area { sheet: 0, r1: 0, c1: 0, r2: 0, c2: 1 };
    wb.move_to_sheet(area, 1, 1, 1).unwrap();
    assert_eq!(wb.value_at(1, 1, 2), Value::Num(10.0));
    assert_eq!(show(&wb, "C1"), "20");
    assert_eq!(show(&wb, "A1"), "");
    wb.undo().unwrap();
    assert_eq!(show(&wb, "B1"), "10");
    wb.redo().unwrap();
    wb.set_input(1, 1, 1, "5").unwrap();
    assert_eq!(show(&wb, "C1"), "24");
    let reopened = ods::load(&ods::save(&wb)).unwrap().wb;
    assert_eq!(show(&reopened, "C1"), "24");
}

#[test]
fn mirr_keeps_percentage_format_after_reopening() {
    let mut wb = Workbook::new();
    set(&mut wb, "A1", "-100");
    set(&mut wb, "A2", "0");
    set(&mut wb, "A3", "121");
    set(&mut wb, "B1", "=MIRR(A1:A3;0.05;0.1)");
    assert_eq!(show(&wb, "B1"), "10.00%");
    let reopened = ods::load(&ods::save(&wb)).unwrap().wb;
    assert_eq!(show(&reopened, "B1"), "10.00%");
}

#[test]
fn transpose_matrices_are_consumed_by_index_and_sumproduct() {
    let mut wb = Workbook::new();
    set(&mut wb, "A1", "1");
    set(&mut wb, "B1", "2");
    set(&mut wb, "A2", "3");
    set(&mut wb, "B2", "4");
    set(&mut wb, "D1", "=INDEX(TRANSPOSE(A1:B2);1;2)");
    set(&mut wb, "D2", "=SUMPRODUCT(TRANSPOSE(A1:B2);{1;2|3;4})");
    assert_eq!(show(&wb, "D1"), "3");
    assert_eq!(show(&wb, "D2"), "29");
    set(&mut wb, "A2", "5");
    assert_eq!(show(&wb, "D1"), "5");
    assert_eq!(show(&wb, "D2"), "33");
}

#[test]
fn matrix_multiplication_supports_rectangles_and_nested_consumers() {
    let mut wb = Workbook::new();
    set(&mut wb, "A1", "=INDEX(MMULT({1;2;3|4;5;6};{7;8|9;10|11;12});2;2)");
    assert_eq!(show(&wb, "A1"), "154");
    set(&mut wb, "A2", "=SUMPRODUCT(MMULT({1;2|3;4};{1;0|0;1});{4;3|2;1})");
    assert_eq!(show(&wb, "A2"), "20");
}

#[test]
fn display_metadata_compacts_plain_cells_and_preserves_notes_and_styles() {
    let source = sheet_xml(r#"<table:table-row>
        <table:table-cell office:value="1"><text:p>discard</text:p></table:table-cell>
        <table:table-cell/>
        <table:table-cell table:style-name="keep"><office:annotation><text:p>note</text:p></office:annotation></table:table-cell>
        <table:table-cell office:value-type="currency" office:currency="USD" office:value="12.25"><text:p>$12.25</text:p></table:table-cell>
        </table:table-row>"#);
    let compact = String::from_utf8(ods::display_content(&source).unwrap()).unwrap();
    assert!(compact.contains(r#"table:number-columns-repeated="2""#));
    assert!(compact.contains(r#"table:style-name="keep""#));
    assert!(compact.contains("<text:p>note</text:p>"));
    assert!(compact.contains(r#"office:currency="USD""#));
    assert!(!compact.contains("12.25"));
    assert!(!compact.contains("discard"));
}

#[test]
fn display_metadata_combines_equivalent_rows_without_repeating_notes_or_merges() {
    let source = sheet_xml(r#"<table:table-row table:style-name="tall" table:number-rows-repeated="2">
        <table:table-cell table:style-name="money" office:value-type="float" office:value="9"/>
        </table:table-row>
        <table:table-row table:style-name="tall">
        <table:table-cell table:style-name="money" office:value-type="float" office:value="12"/>
        </table:table-row>
        <table:table-row table:visibility="filter">
        <table:table-cell table:style-name="money"/>
        </table:table-row>
        <table:table-row><table:table-cell table:number-rows-spanned="2"/></table:table-row>
        <table:table-row><table:table-cell table:number-rows-spanned="2"/></table:table-row>
        <table:table-row><table:table-cell><office:annotation><text:p>note</text:p>
        </office:annotation></table:table-cell></table:table-row>
        <table:table-row><table:table-cell><office:annotation><text:p>note</text:p>
        </office:annotation></table:table-cell></table:table-row>"#);
    let compact = String::from_utf8(ods::display_content(&source).unwrap()).unwrap();
    assert!(compact.contains(r#"<table:table-row table:style-name="tall" table:number-rows-repeated="3">"#));
    assert!(compact.contains(r#"<table:table-row table:visibility="filter">"#));
    assert_eq!(compact.matches(r#"table:number-rows-spanned="2""#).count(), 2);
    assert_eq!(compact.matches("<text:p>note</text:p>").count(), 2);
    assert_eq!(compact.matches("<table:table-row").count(), 6);
    assert!(!compact.contains("office:value="));
}

#[test]
fn matrix_arguments_work_with_match_dimensions_and_aggregates() {
    let mut wb = Workbook::new();
    set(&mut wb, "A1", "=MATCH(20;TRANSPOSE({10;20;30});0)");
    set(&mut wb, "A2", "=ROWS(TRANSPOSE({1;2;3|4;5;6}))");
    set(&mut wb, "A3", "=COLUMNS(TRANSPOSE({1;2;3|4;5;6}))");
    set(&mut wb, "A4", "=SUM(TRANSPOSE({1;2|3;4}))");
    assert_eq!(show(&wb, "A1"), "2");
    assert_eq!(show(&wb, "A2"), "3");
    assert_eq!(show(&wb, "A3"), "2");
    assert_eq!(show(&wb, "A4"), "10");
}

#[test]
fn blank_planning_rows_beyond_saved_content_keep_sparse_layout() {
    let mut base=Workbook::new();
    set(&mut base,"A1","=6*7");
    let original=ods::Original{package:ods::try_save(&base).unwrap(),sheets:1};
    let mut wb=ods::load(&original.package).unwrap().wb;
    assert!(wb.set_row_visibility(0,0,1_048_576,true).is_err());
    wb.set_row_visibility(0,99999,100009,true).unwrap();
    wb.heights.insert((0,100005),36);
    let first=ods::save_patched(&mut wb,&original).unwrap();
    let read=|data:&[u8]|{
        let z=zip::Zip::open(data).unwrap();
        String::from_utf8(z.read("content.xml",100000).unwrap().unwrap()).unwrap()
    };
    let xml=read(&first);
    assert!(xml.contains("table:visibility=\"collapse\"") && xml.contains("table:number-rows-repeated=\"99998\""));
    assert_eq!(ods::load(&first).unwrap().wb.cell_count(),1);
    wb.undo().unwrap();
    assert!(!read(&ods::save_patched(&mut wb,&original).unwrap()).contains("table:visibility=\"collapse\""));
    wb.redo().unwrap();
    assert_eq!(show(&wb,"A1"),"42");
    assert_eq!(read(&ods::save_patched(&mut wb,&original).unwrap()),xml);
}

#[test]
fn row_visibility_undo_and_ods_roundtrip_preserve_calculation() {
    let xml = sheet_xml(r#"<table:table-row><table:table-cell office:value-type="float" office:value="1"/></table:table-row>
       <table:table-row table:visibility="filter"><table:table-cell office:value-type="float" office:value="2"/></table:table-row>"#);
    let bytes = package(&xml);
    let mut wb = ods::load(&bytes).unwrap().wb;
    set(&mut wb, "B1", "=SUBTOTAL(9;A1:A2)");
    set(&mut wb, "B2", "=B1*2");
    assert_eq!(show(&wb, "B2"), "2");
    wb.set_row_visibility(0, 1, 2, false).unwrap();
    assert_eq!(show(&wb, "B2"), "6");
    wb.undo().unwrap();
    assert_eq!(show(&wb, "B2"), "2");
    wb.redo().unwrap();
    let saved = ods::save_patched(&mut wb, &ods::Original { package: bytes, sheets: 1 }).unwrap();
    let reopened = ods::load(&saved).unwrap().wb;
    assert_eq!(show(&reopened, "B2"), "6");
}

#[test]
fn grid_filter_recalculates_subtotals_and_roundtrips_filtered_rows() {
    let mut wb = Workbook::new();
    set(&mut wb, "A1", "2");
    set(&mut wb, "A2", "7");
    set(&mut wb, "B1", "=SUBTOTAL(9;A1:A2)");
    wb.set_grid_filter(0, 0, vec![true, false]).unwrap();
    assert_eq!(show(&wb, "B1"), "2");
    wb.undo().unwrap();
    assert_eq!(show(&wb, "B1"), "9");
    wb.redo().unwrap();
    let reopened = ods::load(&ods::save(&wb)).unwrap().wb;
    assert_eq!(show(&reopened, "B1"), "2");
}

#[test]
fn matrix_fill_is_atomic_recalculates_and_undoes_as_one_edit() {
    let mut wb = Workbook::new();
    set(&mut wb, "A1", "2");
    set(&mut wb, "B1", "3");
    set(&mut wb, "D2", "occupied");
    assert!(wb.fill_matrix(0, 0, 3, "=TRANSPOSE(A1:B1)").is_err());
    assert_eq!(show(&wb, "D1"), "");
    set(&mut wb, "D2", "");
    wb.fill_matrix(0, 0, 3, "=TRANSPOSE(A1:B1)").unwrap();
    assert_eq!(show(&wb, "D2"), "3");
    wb.undo().unwrap();
    assert_eq!(show(&wb, "D1"), "");
    assert_eq!(show(&wb, "D2"), "");
    wb.redo().unwrap();
    set(&mut wb, "B1", "9");
    let reopened = ods::load(&ods::save(&wb)).unwrap().wb;
    assert_eq!(show(&reopened, "D2"), "9");
}

#[test]
fn loan_payment_splits_into_interest_and_principal() {
    let mut wb = Workbook::new();
    set(&mut wb, "A1", "=IPMT(0.1;1;2;100)");
    assert_eq!(show(&wb, "A1"), "-10");
    set(&mut wb, "A2", "=IPMT(0.1;1;2;100;0;1)");
    assert_eq!(show(&wb, "A2"), "0");
    set(&mut wb, "A3", "=PPMT(0;2;2;100)");
    assert_eq!(show(&wb, "A3"), "-50");
    set(&mut wb, "A4", "=ROUND(IPMT(0.1;2;2;100)+PPMT(0.1;2;2;100)-PMT(0.1;2;100);8)");
    assert_eq!(show(&wb, "A4"), "0");
}

#[test]
fn matrix_inverse_and_determinant_handle_pivots_and_singular_matrices() {
    let mut wb = Workbook::new();
    set(&mut wb, "A1", "=MDETERM({0;2|1;3})");
    assert_eq!(show(&wb, "A1"), "-2");
    set(&mut wb, "A2", "=INDEX(MINVERSE({0;2|1;3});2;1)");
    assert_eq!(show(&wb, "A2"), "0.5");
    set(&mut wb, "A3", "=INDEX(MMULT({0;2|1;3};MINVERSE({0;2|1;3}));2;2)");
    assert_eq!(show(&wb, "A3"), "1");
    set(&mut wb, "A4", "=MDETERM({1;2|2;4})");
    assert_eq!(show(&wb, "A4"), "0");
}

#[test]
fn changed_row_height_preserves_a_row_style_property() {
    let xml = r##"<office:document-content><office:automatic-styles>
      <style:style style:name="original" style:family="table-row">
        <style:table-row-properties style:row-height="0.4in" fo:background-color="#ffaabb"/>
      </style:style></office:automatic-styles><office:body><office:spreadsheet>
      <table:table table:name="Data"><table:table-row table:style-name="original"><table:table-cell
      office:value-type="float" office:value="2"/></table:table-row></table:table>
      </office:spreadsheet></office:body></office:document-content>"##;
    let package = package(xml);
    let mut wb = ods::load(&package).unwrap().wb;
    wb.resize_row(0, 0, 72).unwrap();
    wb.undo().unwrap();
    assert!(wb.heights.is_empty());
    wb.redo().unwrap();
    let saved = ods::save_patched(&mut wb, &ods::Original {package, sheets:1}).unwrap();
    let file = zip::Zip::open(&saved).unwrap().read("content.xml", 100000).unwrap().unwrap();
    let result = String::from_utf8(file).unwrap();
    assert_eq!(result.matches(r##"fo:background-color="#ffaabb""##).count(), 2);
    assert!(result.contains("0.750000in"));
    assert_eq!(show(&ods::load(&saved).unwrap().wb, "A1"), "2");
}

#[test]
fn matrix_arithmetic_broadcasts_scalars_and_combines_equal_shapes() {
    let mut wb = Workbook::new();
    set(&mut wb, "A1", "=SUM({1;2|3;4}*2)");
    set(&mut wb, "A2", "=INDEX(TRANSPOSE({1;2|3;4})+{10;20|30;40};1;2)");
    set(&mut wb, "A3", "=SUMPRODUCT(({1;2;3}+{3;2;1});{1;2;3})");
    assert_eq!(show(&wb, "A1"), "20");
    assert_eq!(show(&wb, "A2"), "23");
    assert_eq!(show(&wb, "A3"), "24");
}

#[test]
fn annuity_rate_matches_native_roots_errors_and_percent_display() {
    let mut workbook = Workbook::new();
    for (address, input) in [
        ("B1", "1150"),
        ("A1", "=RATE(12;-100;B1)"),
        ("A2", "=RATE(12;-100;1200)"),
        ("A3", "=RATE(1.5;-100;140)"),
        ("A4", "=RATE(12;-100;1250;0;0;-1)"),
        ("A5", "=RATE(1200;0;-1000;999)"),
        ("A6", "=RATE(12;100;1000)"),
        ("A7", "=RATE(0;100;1000)"),
        ("A8", "=RATE(12;-100;1150;;1;0)"),
        ("A9", "=RATE(12;0;1000;0)"),
        ("A10", "=RATE(12;0;1000;0;0;-1)"),
        ("A11", "=RATE(24;PMT(0.008125;24;18000);18000)"),
        ("A12", "=RATE(30;PMT(0.00425;30;2500;100;1);2500;100;1)"),
        ("A13", "=RATE(12;-100;1250;0;0;-0.1)"),
        ("A14", "=RATE(12;-100;1250;0;2)"),
    ] {
        set(&mut workbook, address, input);
    }
    for (address, expected) in [
        ("A1", 0.006609153389988453), ("A2", 0.0), ("A3", 0.056880672139789264),
        ("A4", -1.7697186782341916), ("A5", -8.337499303863702e-7), ("A8", 0.007834617177656222),
        ("A9", -0.9630479267217983), ("A10", -1.0),
        ("A11", 0.008125), ("A12", 0.00425), ("A13", -0.00622510674178571), ("A14", -0.008942592890880712),
    ] {
        let (row, col) = at(address);
        let value = workbook.value_at(0, row, col);
        assert!(matches!(value, Value::Num(number) if (number - expected).abs() < 1e-8), "{address}: {value:?}");
    }
    assert_eq!(show(&workbook, "A5"), "0.00%");
    assert_eq!(show(&workbook, "A6"), "Err:523");
    assert_eq!(show(&workbook, "A7"), "Err:502");
    let bytes = ods::save(&workbook);
    let mut reopened = ods::load(&bytes).unwrap().wb;
    assert_eq!(show(&reopened, "A1"), "0.66%");
    set(&mut reopened, "B1", "1250");
    assert_eq!(show(&reopened, "A1"), "-0.62%");
}

#[test]
fn irr_handles_positive_and_negative_rates_and_displays_percent() {
    let mut wb = Workbook::new();
    set(&mut wb, "B1", "-100");
    set(&mut wb, "B2", "0");
    set(&mut wb, "B3", "121");
    set(&mut wb, "C1", "-100");
    set(&mut wb, "C2", "81");
    set(&mut wb, "A1", "=IRR(B1:B3)");
    set(&mut wb, "A2", "=IRR(C1:C2;-0.1)");
    set(&mut wb, "A3", "=IRR({-100;0;121})");
    assert_eq!(show(&wb, "A3"), "Err:504");
    assert_eq!(show(&wb, "A1"), "10.00%");
    assert_eq!(show(&wb, "A2"), "-19.00%");
}

#[test]
fn matrix_unary_operations_apply_to_each_element() {
    let mut wb = Workbook::new();
    set(&mut wb, "D2", "=SUM(-({1;2|3;4}%))");
    assert_eq!(show(&wb, "D2"), "-0.1");
}

#[test]
fn native_array_roundtrip_keeps_anchor_and_live_members() {
    use calc_engine::workbook::{Area, LineOp};
    let xml = sheet_xml(r#"
      <table:table-row>
        <table:table-cell office:value-type="float" office:value="2"/>
        <table:table-cell office:value-type="float" office:value="3"/>
        <table:table-cell/>
        <table:table-cell table:formula="of:=TRANSPOSE([.A1:.B1])"
          table:number-matrix-rows-spanned="2" table:number-matrix-columns-spanned="1"
          office:value-type="float" office:value="2"/>
      </table:table-row>
      <table:table-row><table:table-cell table:number-columns-repeated="3"/>
        <table:table-cell office:value-type="float" office:value="3"/></table:table-row>
      "#);
    let source = package(&xml);
    let loaded = ods::load(&source).unwrap();
    assert_eq!((loaded.compared, loaded.differing), (2, 0));
    let mut wb = loaded.wb;
    assert_eq!(wb.input_text(0, 0, 3), "=TRANSPOSE(A1:B1)");
    assert!(wb.set_input(0, 1, 3, "100").is_err());
    let touching = Area {sheet:0,r1:0,c1:2,r2:0,c2:3};
    assert!(wb.clear_range(touching).is_err());
    assert!(wb.edit_lines(LineOp {sheet:0,rows:true,at:1,n:1,insert:true}).is_err());
    wb.edit_lines(LineOp {sheet:0,rows:true,at:0,n:1,insert:true}).unwrap();
    set(&mut wb, "B2", "9");
    assert_eq!(show(&wb, "D3"), "9");
    let output = ods::save_patched(&mut wb, &ods::Original { package: source, sheets: 1 }).unwrap();
    let saved = zip::Zip::open(&output).unwrap().read("content.xml", 100000).unwrap().unwrap();
    let xml = String::from_utf8(saved).unwrap();
    assert_eq!(xml.matches("table:formula=").count(), 1);
    assert!(xml.contains(r#"table:number-matrix-rows-spanned="2""#));
    let reopened = ods::load(&output).unwrap();
    assert_eq!(reopened.differing, 0);
    assert_eq!(show(&reopened.wb, "D3"), "9");
    assert_eq!(reopened.wb.input_text(0, 1, 3), "=TRANSPOSE(A2:B2)");
}

#[test]
fn authored_array_saves_as_a_native_block_and_clears_as_one_edit() {
    use calc_engine::workbook::Area;
    let mut wb = Workbook::new();
    set(&mut wb, "A1", "2");
    set(&mut wb, "B1", "3");
    wb.fill_matrix(0, 0, 3, "=TRANSPOSE(A1:B1)").unwrap();
    let bytes = ods::save(&wb);
    let archive = zip::Zip::open(&bytes).unwrap();
    let xml = String::from_utf8(archive.read("content.xml", 100000).unwrap().unwrap()).unwrap();
    assert_eq!(xml.matches("table:formula=").count(), 1);
    assert!(xml.contains(r#"table:number-matrix-rows-spanned="2""#));
    assert!(xml.contains("TRANSPOSE"));
    let area = Area {sheet:0,r1:0,c1:3,r2:1,c2:3};
    assert!(wb.clear_range(Area {r2:0,..area}).is_err());
    wb.clear_range(area).unwrap();
    assert_eq!(show(&wb, "D2"), "");
    wb.undo().unwrap();
    assert_eq!(show(&wb, "D2"), "3");
    wb.redo().unwrap();
    assert_eq!(show(&wb, "D2"), "");
    let mut reopened = ods::load(&bytes).unwrap().wb;
    set(&mut reopened, "B1", "8");
    assert_eq!(show(&reopened,"D2"), "8");
}

#[test]
fn native_matrix_functions_evaluate_corresponding_argument_cells() {
    let mut wb = Workbook::new();
    for (cell, value) in [("A1", "1.235"), ("A2", "-2.375"), ("B1", "2"), ("B2", "1"),
        ("C1", "North"), ("C2", "Western"), ("D1", "2"), ("D2", "3"), ("E1", "1"), ("E2", "2")]
    {
        set(&mut wb, cell, value);
    }
    wb.fill_matrix(0, 0, 5, "=ROUND(A1:A2;B1:B2)").unwrap();
    wb.fill_matrix(0, 0, 6, "=MID(C1:C2;E1:E2;D1:D2)").unwrap();
    wb.fill_matrix(0, 0, 7, "=MID(C1:C2;{1;2};D1:D2)").unwrap();
    wb.fill_matrix(0, 0, 9, "=LEFT(C1:C2)").unwrap();
    wb.fill_matrix(0, 0, 10, "=LEFT(C1:C2;D3)").unwrap();
    assert_eq!(show(&wb, "F1"), "1.24");
    assert_eq!(show(&wb, "F2"), "-2.4");
    assert_eq!(show(&wb, "G1"), "No");
    assert_eq!(show(&wb, "G2"), "est");
    assert_eq!(show(&wb, "H1"), "No");
    for cell in ["I1", "H2", "I2"] {
        assert_eq!(show(&wb, cell), "#VALUE!");
    }
    assert_eq!(show(&wb, "J2"), "W");
    assert_eq!(show(&wb, "K2"), "");
    set(&mut wb, "L1", "45292.5625");
    set(&mut wb, "L2", "45351.125");
    wb.fill_matrix(0, 0, 12, "=MONTH(L1:L2)").unwrap();
    wb.fill_matrix(0, 0, 13, "=LOWER(C1:C2)").unwrap();
    wb.fill_matrix(0, 0, 14, "=FIND(\"o\";C1:C2)").unwrap();
    wb.fill_matrix(0, 0, 15, "=WEEKDAY(L1:L2;2)").unwrap();
    wb.fill_matrix(0, 0, 16, "=TEXT(L1:L2;\"0.00\")").unwrap();
    for (cell, value) in [("M1", "1"), ("M2", "2"), ("N2", "western"), ("O1", "2"), ("O2", "#VALUE!"),
        ("P1", "1"), ("Q1", "45292.56"), ("Q2", "45351.13")]
    {
        assert_eq!(show(&wb, cell), value, "{cell}");
    }
    let saved = ods::save(&wb);
    let mut reopened = ods::load(&saved).unwrap().wb;
    set(&mut reopened, "D1", "4");
    assert_eq!(show(&reopened, "G1"), "Nort");
    assert_eq!(show(&reopened, "I1"), "#VALUE!");
    set(&mut reopened, "L1", "45351.375");
    assert_eq!(show(&reopened, "M1"), "2");
    assert_eq!(show(&reopened, "P1"), "4");
    assert_eq!(show(&reopened, "Q1"), "45351.38");
    for (input, expected) in [(-2.625, "-2.63"), (2.625, "2.63"), (2.62499, "2.62")] {
        assert_eq!(calc_engine::value::format_pattern(input, "0.00", reopened.null_date).unwrap(), expected);
    }
}

#[test]
fn native_information_arrays_distinguish_blank_text_and_error_values() {
    let mut workbook = Workbook::new();
    for (cell, value) in [("A2", "=\"\""), ("A3", "=NA()"), ("A4", "=1/0"), ("A5", "0")] {
        set(&mut workbook, cell, value);
    }
    for (offset, formula) in ["=ISBLANK(A1:A5)", "=ISTEXT(A1:A5)", "=ISNONTEXT(A1:A5)",
        "=ISERROR(A1:A5)", "=ISERR(A1:A5)", "=ISNA(A1:A5)", "=ISBLANK(A1:A5+0)"]
        .into_iter().enumerate()
    {
        workbook.fill_matrix(0, 0, offset as u32 + 1, formula).unwrap();
    }
    let report = ods::load(&ods::save(&workbook)).unwrap();
    assert_eq!(report.differing, 0);
    let mut reopened = report.wb;
    for cell in ["B1", "C2", "D1", "E3", "E4", "F4", "G3"] {
        assert_eq!(show(&reopened, cell), "TRUE", "{cell}");
    }
    for cell in ["B2", "B5", "C3", "D2", "E2", "F3", "G4", "H1", "H4"] {
        assert_eq!(show(&reopened, cell), "FALSE", "{cell}");
    }
    set(&mut reopened, "A1", "0");
    set(&mut reopened, "A3", "=1/0");
    assert_eq!(show(&reopened, "B1"), "FALSE");
    assert_eq!(show(&reopened, "G3"), "FALSE");
    assert_eq!(show(&reopened, "F3"), "TRUE");
}

#[test]
fn native_math_arrays_roundtrip_domain_errors_and_negative_zero() {
    let mut workbook = Workbook::new();
    for (cell, value) in [("A1", "-0.05"), ("A2", "0.5"), ("C1", "2"), ("C2", "1"),
        ("E1", "=LN(0)"), ("E2", "=0/-2"), ("F1", "-0")]
    {
        set(&mut workbook, cell, value);
    }
    workbook.fill_matrix(0, 0, 1, "=TRUNC(A1:A2;1)").unwrap();
    workbook.fill_matrix(0, 0, 3, "=ASIN(C1:C2)").unwrap();
    let saved = ods::save(&workbook);
    let mut reopened = ods::load(&saved).unwrap().wb;
    for cell in ["B1", "E2", "F1"] {
        assert_eq!(show(&reopened, cell), "-0", "{cell}");
    }
    assert_eq!(show(&reopened, "D1"), "#VALUE!");
    assert_eq!(show(&reopened, "E1"), "Err:502");
    set(&mut reopened, "C1", "0");
    assert_eq!(show(&reopened, "D1"), "0");
}

#[test]
fn native_array_over_256_cells_recalculates_and_roundtrips() {
    let mut wb = Workbook::new();
    for row in 0..512 {
        wb.set_deferred(0, row, 0, &(row + 1).to_string()).unwrap();
    }
    wb.finish_edit();
    wb.fill_matrix(0, 0, 1, "=A1:A512").unwrap();
    wb.set_input(0, 511, 0, "2048").unwrap();
    assert_eq!(show(&wb, "B512"), "2048");
    let reopened = ods::load(&ods::save(&wb)).unwrap();
    assert_eq!(reopened.differing, 0);
    assert_eq!(reopened.compared, 512);
    assert_eq!(show(&reopened.wb, "B512"), "2048");
}

#[test]
fn iterative_ods_cycles_converge_and_propagate_to_dependants() {
    let xml = sheet_xml(r#"<table:table-row>
        <table:table-cell table:formula="of:=([.B1]+10)/2"/>
        <table:table-cell table:formula="of:=[.A1]/2"/>
        <table:table-cell table:formula="of:=[.A1]+[.B1]"/>
        <table:table-cell table:formula="of:=[.D1]+1"/>
        </table:table-row>"#)
        .replace("<office:spreadsheet>", r#"<office:spreadsheet><table:calculation-settings>
           <table:iteration table:status="enable" table:steps="200" table:maximum-difference="0.000000001"/>
          </table:calculation-settings>"#);
    let loaded = ods::load(&package(&xml)).unwrap();
    let Value::Num(total) = loaded.wb.value_at(0, 0, 2) else {panic!("numeric result expected")};
    assert!((total - 10.0).abs() < 1e-8);
    assert_eq!(show(&loaded.wb, "D1"), "Err:523");
    let saved = ods::save(&loaded.wb);
    let reopened = ods::load(&saved).unwrap();
    assert_eq!(reopened.wb.iteration.unwrap().steps, 200);
    let Value::Num(total) = reopened.wb.value_at(0, 0, 2) else {panic!("numeric result expected")};
    assert!((total - 10.0).abs() < 1e-8);
}

#[test]
fn saved_filter_criterion_reopens_and_can_be_cleared_without_unhiding_collapsed_rows() {
    let base = sheet_xml(r#"
       <table:table-row><table:table-cell office:value-type="string"><text:p>Header</text:p></table:table-cell></table:table-row>
       <table:table-row><table:table-cell office:value-type="string"><text:p>Keep + item</text:p></table:table-cell></table:table-row>
       <table:table-row><table:table-cell office:value-type="string"><text:p>Skip item</text:p></table:table-cell></table:table-row>
       <table:table-row table:visibility="collapse"><table:table-cell office:value-type="string"><text:p>Keep + item</text:p></table:table-cell></table:table-row>
       "#);
    let source = package(&base);
    let mut wb = ods::load(&source).unwrap().wb;
    wb.set_grid_filter_criteria(0, 1, vec![true,false,true], (0,0), Some(0), "Keep +").unwrap();
    let bytes = ods::save_patched(&mut wb, &ods::Original { package: source, sheets: 1 }).unwrap();
    let mut reopened = ods::load(&bytes).unwrap().wb;
    let filter = reopened.grid_filters.get(&0).unwrap();
    assert_eq!(filter.matches, vec![true,false,true]);
    assert_eq!(filter.criteria.as_ref().unwrap().query(), "Keep +");
    reopened.set_grid_filter(0,0,Vec::new()).unwrap();
    let cleared = ods::save_patched(&mut reopened, &ods::Original { package: bytes, sheets: 1 }).unwrap();
    assert!(ods::load(&cleared).unwrap().wb.grid_filters.is_empty());
    let xml = zip::Zip::open(&cleared).unwrap().read("content.xml", 100000).unwrap().unwrap();
    let xml = String::from_utf8(xml).unwrap();
    assert!(!xml.contains("table:filter-condition"));
    assert!(!xml.contains(r#"table:visibility="filter""#));
    assert!(xml.contains(r#"table:visibility="collapse""#));
}

#[test]
fn replacing_a_reopened_filter_reveals_its_former_rows() {
    let mut wb = Workbook::new();
    for (address, value) in [
        ("A1", "Group"), ("A2", "Keep"), ("A3", "Drop"), ("A4", "Keep"),
        ("B2", "2"), ("B3", "3"), ("B4", "4"), ("A6", "Group"),
        ("A7", "Keep"), ("A8", "Drop"), ("A9", "Keep"),
        ("B7", "7"), ("B8", "8"), ("B9", "9"), ("D1", "=SUBTOTAL(9;B2:B9)"),
    ] {
        set(&mut wb, address, value);
    }
    wb.set_grid_filter_criteria(0, 1, vec![true, false, true], (0, 1), Some(0), "Keep").unwrap();
    assert_eq!(show(&wb, "D1"), "30");
    let original = ods::Original { package: ods::save(&wb), sheets: 1 };
    let mut wb = ods::load(&original.package).unwrap().wb;
    wb.set_grid_filter_criteria(0, 6, vec![true, false, true], (0, 1), Some(0), "Keep").unwrap();
    assert_eq!(show(&wb, "D1"), "25");
    wb.undo().unwrap();
    assert_eq!(show(&wb, "D1"), "30");
    wb.redo().unwrap();
    let saved = ods::save_patched(&mut wb, &original).unwrap();
    assert_eq!(show(&ods::load(&saved).unwrap().wb, "D1"), "25");
    wb.set_grid_filter(0, 0, Vec::new()).unwrap();
    assert_eq!(show(&wb, "D1"), "33");
}

#[test]
fn diagnose_live_range_list_values_without_changing_the_targets() {
    let mut workbook = Workbook::new();
    let source = workbook.add_sheet("Allowed Values").unwrap();
    for (row, entry) in ["Red", "'12", "42", "Blue"].into_iter().enumerate() {
        workbook.set_input(source, row as u32, 0, entry).unwrap();
    }
    for (address, input) in [("A1", "red"), ("A2", "12"), ("A3", "42"), ("A4", "'42"), ("A5", "=\"Blue\"")] {
        set(&mut workbook, address, input);
    }
    let bytes = ods::save(&workbook);
    assert_eq!(unsafe { calc_engine::wb_load(bytes.as_ptr(), bytes.len()) }, 1);
    let targets = b"0,0\n1,0\n2,0\n3,0\n4,0";
    let check = || {
        assert_eq!(unsafe {
            calc_engine::wb_check_range_members(0, source as u32, 0, 0, 3, 0, targets.as_ptr(), targets.len())
        }, 1);
        unsafe { std::slice::from_raw_parts(calc_engine::out_ptr(), calc_engine::out_len()).to_vec() }
    };
    assert_eq!(check(), b"10101");
    let replacement = b"Amber";
    assert!(unsafe { calc_engine::wb_set(source as u32, 0, 0, replacement.as_ptr(), replacement.len()) } >= 0);
    assert_eq!(check(), b"00101");
    assert_eq!(calc_engine::wb_save(), 1);
    let saved = unsafe { std::slice::from_raw_parts(calc_engine::out_ptr(), calc_engine::out_len()) };
    let reopened = ods::load(saved).unwrap().wb;
    assert_eq!(show(&reopened, "A1"), "red");
    assert_eq!(show(&reopened, "A5"), "Blue");
}

#[test]
fn range_list_validation_uses_live_values_and_refuses_formula_entries() {
    use calc_engine::workbook::Area;
    let mut wb = Workbook::new();
    let sheet = wb.add_sheet("Allowed Values").unwrap();
    wb.set_input(sheet, 0, 0, "Blue").unwrap();
    wb.set_input(sheet, 1, 0, "Amber").unwrap();
    let source = Area { sheet, r1: 0, r2: 1, c1: 0, c2: 0 };
    wb.set_input_in_range_list(0, 0, 2, "blue", source, true).unwrap();
    assert!(wb.set_input_in_range_list(0, 0, 2, "Green", source, true).is_err());
    assert!(wb.set_input_in_range_list(0, 0, 2, r#"="Blue""#, source, true).is_err());
    assert_eq!(show(&wb, "C1"), "blue");
    wb.set_input(sheet, 0, 0, "Green").unwrap();
    wb.set_input_in_range_list(0, 0, 2, "Green", source, true).unwrap();
    assert!(wb.set_input_in_range_list(0, 0, 2, "", source, false).is_err());
    assert_eq!(show(&wb, "C1"), "Green");
}

#[test]
fn structural_save_moves_the_source_of_a_native_range_list() {
    use calc_engine::workbook::{Area, LineOp};
    let mut wb = Workbook::new();
    let list = wb.add_sheet("Allowed Values").unwrap();
    wb.set_input(list, 0, 0, "Red").unwrap();
    wb.set_input(list, 1, 0, "Blue").unwrap();
    wb.set_input(list, 2, 0, "Amber").unwrap();
    let guarded_cell = Area { sheet: 0, r1: 0, r2: 0, c1: 2, c2: 2 };
    let condition = "cell-content-is-in-list([$'Allowed Values'.$A$1:.$A$3])";
    wb.set_validation(guarded_cell, condition).unwrap();
    let original = ods::Original { package: ods::save(&wb), sheets: 2 };
    let mut wb = ods::load(&original.package).unwrap().wb;
    wb.edit_lines(LineOp {sheet:list,rows:true,at:0,n:1,insert:true}).unwrap();
    let saved = ods::save_patched(&mut wb, &original).unwrap();
    let content = zip::Zip::open(&saved).unwrap().read("content.xml", 100000).unwrap().unwrap();
    let content = std::str::from_utf8(&content).unwrap();
    assert!(content.contains("cell-content-is-in-list([$'Allowed Values'.$A$2:.$A$4])"));
    assert!(!content.contains(condition));
    assert_eq!(ods::load(&saved).unwrap().wb.input_text(list, 1, 0), "Red");
}

#[test]
fn authored_range_list_tracks_a_source_moved_before_saving() {
    use calc_engine::workbook::{Area, LineOp};
    let mut wb = Workbook::new();
    let list = wb.add_sheet("Allowed Values").unwrap();
    wb.set_input(list, 0, 0, "Red").unwrap();
    wb.set_input(list, 1, 0, "Blue").unwrap();
    wb.set_input(list, 2, 0, "Amber").unwrap();
    let area = Area { sheet: 0, r1: 0, r2: 0, c1: 2, c2: 2 };
    wb.set_validation(area, "cell-content-is-in-list([$'Allowed Values'.$A$1:.$A$3])").unwrap();
    wb.edit_lines(LineOp {sheet:list,rows:true,at:0,n:1,insert:true}).unwrap();
    let validated = calc_engine::workbook::cell_key(0,0,2);
    assert_eq!(wb.validations[&validated].condition, "cell-content-is-in-list([$'Allowed Values'.$A$2:.$A$4])");
    wb.undo().unwrap();
    assert_eq!(wb.validations[&validated].condition, "cell-content-is-in-list([$'Allowed Values'.$A$1:.$A$3])");
}

#[test]
fn irregular_finance_pairs_payments_with_their_original_dates() {
    let mut wb = Workbook::new();
    for (address, value) in [
        ("A1", "-1000"), ("A2", "400"), ("A3", "800"),
        ("B1", "=DATE(2024;1;1)"), ("B2", "=DATE(2024;7;1)"), ("B3", "=DATE(2025;3;1)"),
        ("D1", "=XIRR(A1:A3;B1:B3)"),
        ("D2", "=XNPV(0.1;A1:A3;B1:B3)"),
        ("D3", "=XNPV(D1;A1:A3;B1:B3)"),
        ("D4", "=XNPV(0.1;A1:A3;B1:B2)"),
        ("D5", "=COM.SUN.STAR.SHEET.ADDIN.ANALYSIS.GETXIRR(A1:A3;B1:B3;-0.3)"),
    ] {
        set(&mut wb, address, value);
    }
    let result = |address| show(&wb, address).parse::<f64>().unwrap();
    assert!((result("D1") - 0.2158898738157778).abs() < 1e-10);
    assert!((result("D2") - 97.40186518460098).abs() < 1e-8);
    assert!(result("D3").abs() < 1e-8);
    assert!((result("D5") - result("D1")).abs() < 1e-10);
    assert_eq!(show(&wb, "D4"), "Err:502");
    set(&mut wb, "A2", "");
    assert!((show(&wb, "D2").parse::<f64>().unwrap() + 284.03296811553264).abs() < 1e-8);
    let reopened = ods::load(&ods::save(&wb)).unwrap().wb;
    assert_eq!(show(&reopened, "D2"), show(&wb, "D2"));
}

#[test]
fn multiple_criteria_combine_positions_and_ignore_blank_cells() {
    let mut wb = Workbook::new();
    for (address, value) in [
        ("A1", "North"), ("A2", "South"), ("A3", "North"), ("A4", "North"),
        ("B1", "3"), ("B2", "10"), ("B3", "7"), ("B4", "20"),
        ("C1", "4"), ("C2", "8"), ("C3", "5"), ("C5", "100"),
        ("E1", r#"=SUMIFS(C1:C5;A1:A5;"North";B1:B5;">=7")"#),
        ("E2", r#"=COUNTIFS(A1:A5;"north";B1:B5;">=5")"#),
        ("E3", r#"=AVERAGEIFS(C1:C5;A1:A5;"North";B1:B5;">=5")"#),
        ("E4", r#"=COUNTIFS(A1:A5;"";B1:B5;"")"#),
        ("E5", r#"=SUMIFS(C1:C5;A1:A4;"North")"#),
        ("E6", r#"=AVERAGEIFS(C1:C5;A1:A5;"West")"#),
    ] {
        set(&mut wb, address, value);
    }
    assert_eq!(["E1","E2","E3","E4","E5","E6"].map(|a| show(&wb,a)),
        ["5","2","5","0","Err:502","#DIV/0!"]);
    set(&mut wb,"C3","9");
    assert_eq!(show(&wb,"E1"),"9");
    assert_eq!(show(&ods::load(&ods::save(&wb)).unwrap().wb,"E3"),"9");
}

#[test]
fn explicit_matrix_if_selects_each_branch_without_exposing_unused_errors() {
    let mut wb = Workbook::new();
    for (address,value) in [("A1","-3"),("A2","0"),("A3","4"),("A4","7"),("B1","10"),("B2","20")] {
        set(&mut wb,address,value);
    }
    wb.fill_matrix(0,0,3,"=IF(A1:A4>0;1/A1:A4;0)").unwrap();
    wb.fill_matrix(0,0,4,"=IF(A1:A4>=0;B1:B2;0)").unwrap();
    set(&mut wb,"F1","=IF(A1:A4>0;1/A1:A4;0)");
    assert_eq!(["D1","D2","D3","D4","F1"].map(|a| show(&wb,a)),["0","0","0.25","0.1428571429","0"]);
    assert_eq!(["E1","E2","E3","E4"].map(|a| show(&wb,a)),["0","20","#N/A","#N/A"]);
    set(&mut wb,"A2","5");
    assert_eq!(show(&wb,"D2"),"0.2");
    let reopened = ods::load(&ods::save(&wb)).unwrap().wb;
    assert_eq!(show(&reopened,"D2"),"0.2");
    assert_eq!(show(&reopened,"E4"),"#N/A");
}

#[test]
fn sumproduct_accepts_range_comparisons_and_numeric_expressions() {
    let mut wb = Workbook::new();
    for (address,value) in [
        ("A1","-3"),("A2","0"),("A3","4"),("A4","7"),
        ("B1","10"),("B2","20"),("B3","30"),("B4","40"),
        ("D1","=SUMPRODUCT((A1:A4>0);B1:B4)"),
        ("D2","=SUMPRODUCT((A1:A4>0)*(A1:A4<7);B1:B4)"),
        ("D3","=SUMPRODUCT(A1:A4+1;B1:B4)"),
        ("D4","=SUMPRODUCT(1;B1:B4)"),
        ("D5","=SUMPRODUCT(IF(A1:A4>0;1;0);B1:B4)"),
    ] {
        set(&mut wb,address,value);
    }
    assert_eq!(["D1","D2","D3","D4","D5"].map(|a| show(&wb,a)),["70","30","470","#VALUE!","#VALUE!"]);
    set(&mut wb,"A2","5");
    assert_eq!(["D1","D2","D3"].map(|a| show(&wb,a)),["90","50","570"]);
}

#[test]
fn iterative_cycles_follow_computed_addresses_with_fixed_inputs() {
    use calc_engine::workbook::IterationSettings;
    let mut wb = Workbook::new();
    wb.iteration = Some(IterationSettings { steps: 200, tolerance: 1e-9 });
    for (address,value) in [
        ("D1","10"),("E1","B1"),("F1","18"),
        ("A1","=(INDIRECT(E1)+D1)/2"),("B1","=A1/2"),("C1","=A1+B1"),
        ("H1","=(OFFSET(H1;0;1)+D1)/2"),("I1","=H1/2"),
        ("G1",r#"=INDIRECT("G1")+1"#),
    ] {
        set(&mut wb,address,value);
    }
    let close = |wb: &Workbook, address: &str, expected: f64| {
        assert!((show(wb,address).parse::<f64>().unwrap()-expected).abs()<1e-7);
    };
    close(&wb,"A1",20.0/3.0);
    close(&wb,"H1",20.0/3.0);
    assert_eq!(show(&wb,"G1"),"Err:523");
    set(&mut wb,"D1","18");
    close(&wb,"A1",12.0);
    close(&wb,"B1",6.0);
    set(&mut wb,"E1","F1");
    close(&wb,"A1",18.0);
    set(&mut wb,"F1","20");
    close(&wb,"A1",19.0);
    close(&ods::load(&ods::save(&wb)).unwrap().wb,"A1",19.0);
}

#[test]
fn iterative_references_use_recalculated_formula_selectors() {
    use calc_engine::workbook::IterationSettings;
    let mut wb = Workbook::new();
    wb.iteration = Some(IterationSettings { steps: 200, tolerance: 1e-9 });
    for (address, value) in [
        ("D1", "10"), ("F1", "1"), ("H1", "18"), ("G1", "=F1+0"),
        ("E1", r#"=IF(G1>0;"B1";"H1")"#), ("A1", "=(INDIRECT(E1)+D1)/2"),
        ("B1", "=A1/2"), ("C1", "=A1+B1"),
        ("D2", "10"), ("F2", "0"), ("H2", "18"), ("G2", "=F2+0"), ("E2", "=G2+1"),
        ("A2", "=(OFFSET(A2;0;E2)+D2)/2"), ("B2", "=A2/2"), ("C2", "=A2+B2"),
    ] {
        set(&mut wb, address, value);
    }
    let check = |wb: &Workbook, address: &str, expected: f64| {
        let (r, c) = at(address);
        let actual = wb.value_at(0, r, c);
        assert!(matches!(actual, Value::Num(n) if (n - expected).abs() < 1e-7), "{address}: {actual:?}");
    };
    for address in ["A1", "A2"] { check(&wb, address, 20.0 / 3.0); }
    set(&mut wb, "F1", "0");
    set(&mut wb, "F2", "6");
    for address in ["A1", "A2"] { check(&wb, address, 14.0); }
    for address in ["C1", "C2"] { check(&wb, address, 21.0); }
    let mut reopened = ods::load(&ods::save(&wb)).unwrap().wb;
    set(&mut reopened, "F1", "1");
    set(&mut reopened, "F2", "0");
    for address in ["A1", "A2"] { check(&reopened, address, 20.0 / 3.0); }
}

#[test]
fn iterative_selectors_follow_fixed_indirect_and_offset_inputs() {
    use calc_engine::workbook::IterationSettings;
    let mut wb = Workbook::new();
    wb.iteration = Some(IterationSettings { steps: 200, tolerance: 1e-9 });
    for (address, value) in [
        ("D1", "10"), ("F1", "1"), ("H1", "18"), ("G1", r#"=INDIRECT("F1")+0"#),
        ("E1", r#"=IF(G1>0;"B1";"H1")"#), ("A1", "=(INDIRECT(E1)+D1)/2"),
        ("B1", "=A1/2"), ("C1", "=A1+B1"),
        ("D2", "10"), ("F2", "0"), ("H2", "18"), ("G2", "=OFFSET(F2;0;0)+0"), ("E2", "=G2+1"),
        ("A2", "=(OFFSET(A2;0;E2)+D2)/2"), ("B2", "=A2/2"), ("C2", "=A2+B2"),
    ] {
        set(&mut wb, address, value);
    }
    let check = |wb: &Workbook, address: &str, expected: f64| {
        let (r, c) = at(address);
        let actual = wb.value_at(0, r, c);
        assert!(matches!(actual, Value::Num(n) if (n - expected).abs() < 1e-7), "{address}: {actual:?}");
    };
    for address in ["A1", "A2"] { check(&wb, address, 20.0 / 3.0); }
    set(&mut wb, "F1", "0");
    set(&mut wb, "F2", "6");
    for address in ["A1", "A2"] { check(&wb, address, 14.0); }
    for address in ["C1", "C2"] { check(&wb, address, 21.0); }
    let mut reopened = ods::load(&ods::save(&wb)).unwrap().wb;
    set(&mut reopened, "F1", "1");
    set(&mut reopened, "F2", "0");
    for address in ["A1", "A2"] { check(&reopened, address, 20.0 / 3.0); }
}

#[test]
fn iterative_references_follow_selectors_with_moving_acyclic_inputs() {
    use calc_engine::workbook::IterationSettings;
    let cases = [
        ("=(INDIRECT(E1)+D1)/2", r#"=IF(INDIRECT("G"&F1)>0;"B1";"H1")"#, "1", "2", "1", "-1", "1"),
        ("=(OFFSET(A1;0;E1)+D1)/2", "=OFFSET(G1;F1;0)+1", "0", "1", "0", "6", "0"),
    ];
    let check = |workbook: &Workbook, cell: &str, expected: f64| {
        let (row, col) = at(cell);
        let result = workbook.value_at(0, row, col);
        assert!(matches!(result, Value::Num(value) if (value - expected).abs() < 1e-7), "{cell}: {result:?}");
    };
    for (expression, selector, initial, redirected, first, second, restored) in cases {
        let mut workbook = Workbook::new();
        workbook.iteration = Some(IterationSettings { steps: 200, tolerance: 1e-9 });
        for (cell, input) in [("A1", expression), ("B1", "=A1/2"), ("C1", "=A1+B1"), ("D1", "10"),
            ("E1", selector), ("F1", initial), ("G1", first), ("G2", second), ("H1", "18")]
        {
            let (row, col) = at(cell);
            workbook.set_deferred(0, row, col, input).unwrap();
        }
        workbook.finish_edit();
        check(&workbook, "A1", 20.0 / 3.0);
        set(&mut workbook, "F1", redirected);
        check(&workbook, "A1", 14.0);
        check(&workbook, "C1", 21.0);
        let mut reopened = ods::load(&ods::save(&workbook)).unwrap().wb;
        set(&mut reopened, "G2", restored);
        check(&reopened, "A1", 20.0 / 3.0);
        set(&mut reopened, "G2", second);
        check(&reopened, "A1", 14.0);
        set(&mut reopened, "F1", initial);
        check(&reopened, "A1", 20.0 / 3.0);
    }
}

#[test]
fn circular_indirect_selector_reports_native_error_and_recovers() {
    use calc_engine::workbook::IterationSettings;
    for (iteration, code) in [(false, "Err:522"), (true, "Err:502")] {
        let mut workbook = Workbook::new();
        workbook.iteration = iteration.then_some(IterationSettings { steps: 200, tolerance: 1e-9 });
        for (address, value) in [("A1", "=(INDIRECT(E1)+D1)/2"), ("B1", "=A1/2"), ("C1", "=A1+B1"),
            ("D1", "10"), ("E1", r#"=IF(A1>5;"H1";"B1")"#), ("F1", "=20+1"), ("H1", "4"), ("J1", "8")]
        {
            let (row, col) = at(address);
            workbook.set_deferred(0, row, col, value).unwrap();
        }
        workbook.finish_edit();
        let mut reopened = ods::load(&ods::save(&workbook)).unwrap().wb;
        for address in ["A1", "B1", "C1", "E1"] {
            assert_eq!(show(&reopened, address), code, "{address}");
        }
        assert_eq!(show(&reopened, "F1"), "21");
        set(&mut reopened, "E1", "H1");
        assert_eq!(show(&reopened, "A1"), "7");
        assert_eq!(show(&reopened, "C1"), "10.5");
        set(&mut reopened, "E1", "J1");
        assert_eq!(show(&reopened, "A1"), "9");
        assert_eq!(show(&reopened, "C1"), "13.5");
    }
}

#[test]
fn iterative_inline_indirect_changes_the_selected_cell() {
    use calc_engine::workbook::IterationSettings;
    for expression in [r#"=(INDIRECT(IF(A1>5;"H1";"B1"))+D1)/2"#,
        r#"=(INDIRECT(IF(A1>5;"H";"B")&ROW())+D1)/2"#]
    {
        let mut workbook = Workbook::new();
        workbook.iteration = Some(IterationSettings { steps: 200, tolerance: 1e-9 });
        for (cell, value) in [("A1", expression), ("B1", "=A1/2"), ("C1", "=A1+B1"), ("D1", "10"), ("H1", "4")] {
            let (row, col) = at(cell);
            workbook.set_deferred(0, row, col, value).unwrap();
        }
        workbook.finish_edit();
        for (input, expected) in [("10", 7.0), ("1", 2.0 / 3.0), ("10", 7.0)] {
            set(&mut workbook, "D1", input);
            workbook = ods::load(&ods::save(&workbook)).unwrap().wb;
            for (col, reference) in [expected, expected / 2.0, 1.5 * expected].into_iter().enumerate() {
                let result = workbook.value_at(0, 0, col as u32);
                assert!(matches!(result, Value::Num(number) if (number - reference).abs() < 1e-7),
                    "{expression}, D1={input}, column={col}: {result:?}");
            }
        }
    }
}

#[test]
fn iterative_offset_cycles_update_the_graph_when_the_selector_changes() {
    use calc_engine::workbook::IterationSettings;
    let mut workbook = Workbook::new();
    workbook.iteration = Some(IterationSettings { steps: 200, tolerance: 1e-9 });
    for (cell, input) in [("A1", "=(OFFSET(A1;0;E1)+D1)/2"), ("B1", "=A1/2"), ("C1", "=A1+B1"),
        ("D1", "10"), ("E1", "=IF(A1>5;7;1)"), ("H1", "4")]
    {
        let (row, col) = at(cell);
        workbook.set_deferred(0, row, col, input).unwrap();
    }
    workbook.finish_edit();
    assert_eq!(show(&workbook, "A1"), "7");
    assert_eq!(show(&workbook, "E1"), "7");
    set(&mut workbook, "D1", "1");
    assert!(matches!(workbook.value_at(0, 0, 0), Value::Num(n) if (n - 2.0 / 3.0).abs() < 1e-7));
    assert_eq!(show(&workbook, "E1"), "1");
    let mut reopened = ods::load(&ods::save(&workbook)).unwrap().wb;
    set(&mut reopened, "D1", "10");
    assert_eq!(show(&reopened, "A1"), "7");
    assert_eq!(show(&reopened, "C1"), "10.5");
    set(&mut reopened, "D1", "8");
    set(&mut reopened, "H1", "0");
    assert_eq!(show(&reopened, "A1"), "Err:523");
}

#[test]
fn formula_validation_bounds_recalculate_at_saved_coordinates_after_insertion() {
    let mut wb = Workbook::new();
    for (address, value) in [("A1", "15"), ("A2", "17"), ("F1", "10"), ("G1", "2"), ("H1", "4")] {
        set(&mut wb, address, value);
    }
    let file = ods::save(&wb);
    assert_eq!(unsafe { calc_engine::wb_load(file.as_ptr(), file.len()) }, 1);
    let compare = |row, whole, operator, lower: &str, upper: &str, value: &str| {
        let input = format!("{lower}\n{upper}\n{value}");
        unsafe { calc_engine::wb_set_in_numeric_comparison(0, row, 0, whole, 0, operator, input.as_ptr(), input.len()) }
    };
    let limit = "of:SUM([.$F$1];[.$G$1])";
    let upper = "of:[.$F$1]+2*[.$H$1]";
    assert_eq!(compare(0, 1, 6, limit, "", "12"), -1);
    assert!(compare(0, 1, 6, limit, "", "13") >= 0);
    assert_eq!(compare(1, 0, 0, limit, upper, "11"), -1);
    assert!(compare(1, 0, 0, limit, upper, "18") >= 0);
    assert!(calc_engine::wb_lines(0, 1, 0, 1, 1) >= 0);
    assert_eq!(compare(1, 1, 6, limit, "", "0"), -1);
    assert!(compare(1, 1, 6, limit, "", "1") >= 0);
    assert_eq!(compare(1, 1, 6, "of:[.$F$1]", "", "0"), -1);
    assert!(compare(1, 1, 6, "of:[.$F$1]", "", "1") >= 0);
    let new_source = b"5";
    assert!(unsafe { calc_engine::wb_set(0, 0, 6, new_source.as_ptr(), new_source.len()) } >= 0);
    assert_eq!(compare(1, 1, 6, limit, "", "5"), -1);
    assert!(compare(1, 1, 6, limit, "", "6") >= 0);
}

#[test]
fn validation_formula_editor_translates_absolute_references_and_closed_strings() {
    let file = ods::save(&Workbook::new());
    assert_eq!(unsafe { calc_engine::wb_load(file.as_ptr(), file.len()) }, 1);
    let translate = |format, rows, cols, body: &str| {
        let result = unsafe { calc_engine::wb_validation_formula(format, rows, cols, body.as_ptr(), body.len()) };
        let raw = unsafe { std::slice::from_raw_parts(calc_engine::out_ptr(), calc_engine::out_len()) };
        (result, std::str::from_utf8(raw).unwrap().to_owned())
    };
    let native = "SUM([.$F$1:.$F$3])+LEN(\"[.$A$1]\")";
    assert_eq!(translate(0, 0, 0, "SUM($F$1:$F$3)+LEN(\"[.$A$1]\")"), (1, native.into()));
    assert_eq!(translate(0, 0, 0, "SUM(F1:$F$3)"), (1, "SUM([.F1:.$F$3])".into()));
    assert_eq!(translate(0, 0, 0, "SUM(").0, -1);
    assert_eq!(translate(0, 0, 0, "IMPORTEDMACRO($F$1)").0, -1);
    assert!(calc_engine::wb_lines(0, 1, 0, 1, 1) >= 0);
    assert_eq!(translate(1, 0, 0, native), (1, "SUM($F$1:$F$3)+LEN(\"[.$A$1]\")".into()));
    assert_eq!(translate(1, 2, 1, "SUM([.G4];[.$H$4])"), (1, "SUM(H6;$H$4)".into()));
}

#[test]
fn relative_validity_uses_each_targets_offset_from_a_saved_base() {
    let mut workbook = Workbook::new();
    for (cell, text) in [("C4", "15"), ("C5", "25"), ("C6", "35"), ("G4", "10"), ("G5", "20"), ("G6", "30"), ("H4", "2")] {
        set(&mut workbook, cell, text);
    }
    let bytes = ods::save(&workbook);
    assert_eq!(unsafe { calc_engine::wb_load(bytes.as_ptr(), bytes.len()) }, 1);
    let check = |row, value| {
        let payload = format!("of-relative:3,2:SUM([.G4];[.$H$4])\n\n{value}");
        unsafe { calc_engine::wb_check_numeric_comparison(0, row, 2, 1, 0, 6, payload.as_ptr(), payload.len()) }
    };
    for (row, boundary) in [(3, 12), (4, 22), (5, 32)] {
        assert_eq!(check(row, boundary), -1);
        assert_eq!(check(row, boundary + 1), 0);
    }
    let condition = b"cell-content-is-whole-number() and cell-content()>SUM([.G4];[.$H$4])\n\n";
    assert_eq!(unsafe { calc_engine::wb_numeric_validation(0, 3, 2, 5, 2, 4, condition.as_ptr(), condition.len()) }, 0);
    assert!(calc_engine::wb_lines(0, 1, 3, 1, 1) >= 0);
    assert_eq!(check(4, 10), -1);
    assert_eq!(check(4, 11), 0);
    assert_eq!(calc_engine::wb_save(), 1);
    let saved = unsafe { std::slice::from_raw_parts(calc_engine::out_ptr(), calc_engine::out_len()) };
    let xml = zip::Zip::open(saved).unwrap().read("content.xml", 1 << 20).unwrap().unwrap();
    let content = std::str::from_utf8(&xml).unwrap();
    assert!(content.contains("table:base-cell-address=\"$'Sheet1'.$C$4\""));
    assert!(content.contains("SUM([.G4];[.$H$4])"));
    assert!(content.contains("table:allow-empty-cell=\"false\""));
}

#[test]
fn imported_formula_validation_preserves_its_saved_coordinates() {
    use calc_engine::workbook::{Area, LineOp};
    let mut workbook = Workbook::new();
    let condition = "cell-content-is-whole-number() and cell-content()>SUM([.$F$1:.$G$1])+LEN(\"[.$A$1]\")";
    let target = Area { sheet: 0, r1: 0, c1: 0, r2: 0, c2: 0 };
    workbook.set_validation(target, condition).unwrap();
    let initial = ods::save(&workbook);
    let content = zip::Zip::open(&initial).unwrap().read("content.xml", 1 << 20).unwrap().unwrap();
    let xml = String::from_utf8(content).unwrap().replace("<table:content-validation ",
        "<table:content-validation table:base-cell-address=\"Sheet1.A1\" ");
    let original = ods::Original { package: package(&xml), sheets: 1 };
    let mut workbook = ods::load(&original.package).unwrap().wb;
    workbook.edit_lines(LineOp { sheet: 0, rows: true, at: 0, n: 1, insert: true }).unwrap();
    let output = ods::save_patched(&mut workbook, &original).unwrap();
    let content = zip::Zip::open(&output).unwrap().read("content.xml", 1 << 20).unwrap().unwrap();
    let xml = std::str::from_utf8(&content).unwrap();
    assert!(xml.contains("table:base-cell-address=\"Sheet1.A1\""));
    assert!(xml.contains("SUM([.$F$1:.$G$1])+LEN(&quot;[.$A$1]&quot;)"));
}

#[test]
fn numeric_validity_comparisons_follow_live_cells_and_interval_edges() {
    let mut wb = Workbook::new();
    set(&mut wb, "A1", "12");
    set(&mut wb, "B1", "10");
    let source = ods::save(&wb);
    assert_eq!(unsafe { calc_engine::wb_load(source.as_ptr(), source.len()) }, 1);
    let set_comparison = |col, whole, comparison, payload: &[u8]| unsafe {
        calc_engine::wb_set_in_numeric_comparison(0, 0, col, whole, 1, comparison, payload.as_ptr(), payload.len())
    };
    assert_eq!(set_comparison(0, 1, 6, b"$'Sheet1'.$B$1\n\n10"), -1);
    assert!(set_comparison(0, 1, 6, b"$'Sheet1'.$B$1\n\n11") >= 0);
    let threshold = b"12";
    assert!(unsafe { calc_engine::wb_set(0, 0, 1, threshold.as_ptr(), threshold.len()) } >= 0);
    assert_eq!(set_comparison(0, 1, 6, b"$'Sheet1'.$B$1\n\n11"), -1);
    assert!(set_comparison(0, 1, 6, b"$'Sheet1'.$B$1\n\n13") >= 0);

    assert_eq!(set_comparison(2, 0, 1, b"1\n10\n1"), -1);
    assert_eq!(set_comparison(2, 0, 1, b"1\n10\n10"), -1);
    assert!(set_comparison(2, 0, 1, b"1\n10\n10.5") >= 0);
    let verdict = b"12\n\n11";
    assert_eq!(unsafe { calc_engine::wb_check_numeric_comparison(0, 0, 0, 1, 1, 6, verdict.as_ptr(), verdict.len()) }, -1);
    assert_eq!(calc_engine::wb_save(), 1);
    let saved = unsafe { std::slice::from_raw_parts(calc_engine::out_ptr(), calc_engine::out_len()).to_vec() };
    let wb = ods::load(&saved).unwrap().wb;
    assert_eq!(show(&wb, "A1"), "13");
    assert_eq!(show(&wb, "C1"), "10.5");
}

#[test]
fn changing_a_chart_type_preserves_the_title_and_data_and_can_be_undone() {
    let mut wb = Workbook::new();
    wb.sheets[0].name = "Analysis".into();
    for (address,value) in [("A1","Month"),("B1","Amount"),("A2","Jan"),("B2","9")] {
        set(&mut wb,address,value);
    }
    let original = ods::Original { package: ods::save_chart(&wb,0).unwrap(), sheets: 1 };
    let mut wb = ods::load(&original.package).unwrap().wb;
    let bar = ods::read_chart(&original,&wb,"Chart1").unwrap();
    ods::set_chart_title(&original,&mut wb,0,"Chart1","Monthly amounts").unwrap();
    ods::set_chart_kind(&original,&mut wb,0,"Chart1",1).unwrap();
    let line = String::from_utf8(ods::read_chart(&original,&wb,"Chart1").unwrap()).unwrap();
    assert_eq!(line.matches(r#"chart:class="chart:line""#).count(),2);
    assert!(line.contains("Monthly amounts") && line.contains("Analysis.B2:.B2"));
    wb.undo().unwrap();
    let restored = String::from_utf8(ods::read_chart(&original,&wb,"Chart1").unwrap()).unwrap();
    assert_eq!(restored.matches(r#"chart:class="chart:bar""#).count(),2);
    assert!(restored.contains("Monthly amounts"));
    wb.undo().unwrap();
    assert_eq!(ods::read_chart(&original,&wb,"Chart1").unwrap(),bar);
}

#[test]
fn chart_value_axis_scale_roundtrips_and_can_return_to_automatic() {
    let mut wb = Workbook::new();
    for (cell, text) in [("A1", "Quarter"), ("B1", "Amount"), ("A2", "Q1"), ("B2", "8"), ("A3", "Q2"), ("B3", "16")] {
        set(&mut wb, cell, text);
    }
    let source = ods::save_chart(&wb, 0).unwrap();
    assert_eq!(unsafe { calc_engine::wb_load(source.as_ptr(), source.len()) }, 1);
    let axes = b"Chart1\nPeriod\nRevenue";
    assert_eq!(unsafe { calc_engine::wb_chart_axes(0, axes.as_ptr(), axes.len()) }, 0);
    let set_scale = |change: &[u8]| unsafe { calc_engine::wb_chart_value_scale(0, change.as_ptr(), change.len()) };
    let read_chart = || {
        assert_eq!(calc_engine::wb_save(), 1);
        let data = unsafe { std::slice::from_raw_parts(calc_engine::out_ptr(), calc_engine::out_len()) };
        let package = zip::Zip::open(data).unwrap();
        String::from_utf8(package.read("Chart1/content.xml", 1 << 20).unwrap().unwrap()).unwrap()
    };
    assert_eq!(set_scale(b"Chart1\n2\n24\n5"), 0);
    assert_eq!(set_scale(b"Chart1\n24\n2\n5"), -1);
    let scaled = read_chart();
    assert!(scaled.contains("chart:minimum=\"2\"") && scaled.contains("chart:maximum=\"24\"")
        && scaled.contains("chart:interval-major=\"5\""));
    assert!(scaled.contains("<text:p>Revenue</text:p>"));
    assert!(calc_engine::wb_undo() >= 0);
    assert!(!read_chart().contains("chart:maximum"));
    assert!(calc_engine::wb_redo() >= 0);
    assert!(read_chart().contains("chart:maximum=\"24\""));
    assert_eq!(set_scale(b"Chart1\n2\n24\n5\ntrue"), 0);
    assert_eq!(set_scale(b"Chart1\n2\n30\n5"), 0);
    let reversed = read_chart();
    assert!(reversed.contains("chart:reverse-direction=\"true\"") && reversed.contains("chart:maximum=\"30\""));
    assert_eq!(set_scale(b"Chart1\n\n\n\nfalse"), 0);
    let automatic = read_chart();
    assert!(!automatic.contains("chart:minimum") && !automatic.contains("chart:maximum")
        && !automatic.contains("chart:interval-major"));
    assert!(!automatic.contains("chart:reverse-direction=\"true\""));
    assert!(automatic.contains("<text:p>Revenue</text:p>"));
    assert_eq!(set_scale(b"Chart1\n0\n100\n1\nfalse\ntrue"), -1);
    assert_eq!(set_scale(b"Chart1\n1\n100\n1\nfalse\ntrue"), 0);
    let logarithmic = read_chart();
    assert!(logarithmic.contains("chart:logarithmic=\"true\"") && logarithmic.contains("chart:maximum=\"100\""));
    assert_eq!(set_scale(b"Chart1\n1\n1000\n1"), 0);
    assert!(read_chart().contains("chart:logarithmic=\"true\""));
}

#[test]
fn xlsx_validation_is_available_to_the_editor_without_imported_styles() {
    let input = zip::write(&[
        ("_rels/.rels", br#"<Relationships><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="xl/workbook.xml"/></Relationships>"#, false),
        ("xl/_rels/workbook.xml.rels", br#"<Relationships><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet1.xml"/></Relationships>"#, false),
        ("xl/workbook.xml", br#"<workbook><sheets><sheet name="Rules" sheetId="1" r:id="rId1"/></sheets></workbook>"#, false),
        ("xl/worksheets/sheet1.xml", br#"<worksheet><sheetData/><dataValidations count="1"><dataValidation type="whole" operator="between" showErrorMessage="1" sqref="A1 A3:A4"><formula1>1</formula1><formula2>10</formula2></dataValidation></dataValidations></worksheet>"#, false),
    ]);
    assert_eq!(unsafe { calc_engine::wb_load_xlsx(input.as_ptr(), input.len()) }, 1);
    assert_eq!(calc_engine::wb_display_xml(3), 1);
    let xml = unsafe { std::slice::from_raw_parts(calc_engine::out_ptr(), calc_engine::out_len()) };
    let xml = std::str::from_utf8(xml).unwrap();
    assert!(xml.contains("of:cell-content-is-whole-number() and cell-content-is-between(1,10)"));
    assert!(xml.contains("table:content-validation-name="));
}

#[test]
fn xlsx_import_keeps_shared_formulas_and_saves_an_independent_ods() {
    let input = zip::write(&[
        ("_rels/.rels", br#"<Relationships><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="xl/workbook.xml"/></Relationships>"#, false),
        ("xl/_rels/workbook.xml.rels", br#"<Relationships><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet1.xml"/><Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet2.xml"/><Relationship Id="rId3" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/sharedStrings" Target="sharedStrings.xml"/><Relationship Id="rId4" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.xml"/></Relationships>"#, false),
        ("xl/workbook.xml", br#"<workbook><sheets><sheet name="Source Data" sheetId="1" r:id="rId1"/><sheet name="Report" sheetId="2" r:id="rId2"/></sheets><definedNames><definedName name="Prices">'Source Data'!$A$2:$A$3</definedName></definedNames></workbook>"#, false),
        ("xl/sharedStrings.xml", br#"<sst><si><r><t>North</t></r><r><t> coast</t></r></si></sst>"#, false),
        ("xl/worksheets/_rels/sheet1.xml.rels", br##"<Relationships><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/comments" Target="../comments1.xml"/><Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/hyperlink" Target="#A1"/></Relationships>"##, false),
        ("xl/comments1.xml", br#"<comments><authors><author>Synthetic &amp; team</author></authors><commentList><comment ref="F10" authorId="0"><text><r><t>Keep  note</t></r><r><t>&#10;Review</t></r></text></comment></commentList></comments>"#, false),
        ("xl/styles.xml", br#"<styleSheet><fonts><font><name val="Calibri"/><sz val="11"/></font><font><name val="Arial"/><sz val="11"/></font><font><name val="Arial"/><sz val="14"/><b/><i/><color rgb="FF123456"/></font></fonts><fills><fill/><fill><patternFill patternType="solid"><fgColor rgb="FFE0F3FA"/></patternFill></fill></fills><cellStyleXfs><xf fontId="0"/><xf fontId="1"/></cellStyleXfs>
            <cellXfs><xf fontId="1" numFmtId="0" fillId="0"/><xf fontId="2" numFmtId="10" fillId="1" applyAlignment="1"><alignment horizontal="right" vertical="top" wrapText="1" shrinkToFit="0" textRotation="135"/></xf>
            <xf xfId="0" fontId="1" numFmtId="0" fillId="0" applyAlignment="0"><alignment horizontal="right"/></xf></cellXfs>
            <cellStyles><cellStyle name="Normal" builtinId="0" xfId="1"/></cellStyles></styleSheet>"#, false),
        ("xl/worksheets/sheet1.xml", br#"<worksheet><sheetViews><sheetView workbookViewId="0"><pane xSplit="1" ySplit="2" topLeftCell="B3" state="frozen"/></sheetView></sheetViews><cols><col min="1" max="1" width="12.5" customWidth="1"/><col min="2" max="2" width="12.5" customWidth="1" hidden="1"/></cols><sheetData><row r="1" ht="27"><c r="A1" s="1" t="s"><v>0</v></c></row><row r="2"><c r="A2" s="2"><v>2</v></c></row><row r="3" hidden="1"><c r="A3"><v>3</v></c></row><row r="7" ht="30"><c r="A7" t="inlineStr"><is><t>Notes</t></is></c></row><row r="9" hidden="1"/></sheetData><mergeCells count="2"><mergeCell ref="C2:D3"/><mergeCell ref="A7:B7"/></mergeCells></worksheet>"#, false),
        ("xl/worksheets/sheet2.xml", br#"<worksheet><sheetData><row r="1"><c r="A1"><f t="shared" si="0" ref="A1:A2">'Source Data'!A2*2</f><v>4</v></c><c r="B1"><f>SUM(Prices)</f><v>5</v></c></row><row r="2"><c r="A2"><f t="shared" si="0"/><v>6</v></c><c r="B2"><f>_xlfn.UNKNOWN(A1)</f><v>17</v></c></row></sheetData><dataValidations count="4"><dataValidation type="whole" operator="between" allowBlank="0" showErrorMessage="1" errorTitle="Quantity" sqref="A4 A6:A7"><formula1>1</formula1><formula2>10</formula2></dataValidation><dataValidation type="decimal" operator="lessThanOrEqual" errorStyle="warning" allowBlank="1" showErrorMessage="1" sqref="B4"><formula1>2.5</formula1></dataValidation><dataValidation type="list" showErrorMessage="1" sqref="D4"><formula1>"North,South"</formula1></dataValidation><dataValidation type="list" showErrorMessage="0" showDropDown="1" sqref="E4"><formula1>$A$2:$A$3</formula1></dataValidation></dataValidations></worksheet>"#, false),
    ]);
    assert_eq!(unsafe { calc_engine::wb_load_xlsx(input.as_ptr(), input.len()) }, 1);
    let invalid = b"bad copy";
    assert_eq!(unsafe { calc_engine::wb_load_xlsx(invalid.as_ptr(), invalid.len()) }, 0);
    let replacement = b"5";
    assert!(unsafe { calc_engine::wb_set(0, 2, 0, replacement.as_ptr(), replacement.len()) } >= 0);
    assert_eq!(calc_engine::wb_save(), 1);
    let bytes = unsafe { std::slice::from_raw_parts(calc_engine::out_ptr(), calc_engine::out_len()) };
    let zip = zip::Zip::open(bytes).unwrap();
    let settings = zip.read("settings.xml", 100_000).unwrap().unwrap();
    let settings = std::str::from_utf8(&settings).unwrap();
    assert!(settings.contains("config:name=\"HorizontalSplitPosition\" config:type=\"int\">1"));
    assert!(settings.contains("config:name=\"VerticalSplitPosition\" config:type=\"int\">2"));
    assert!(settings.contains("<config:config-item-map-entry config:name=\"Source Data\">"));
    let xml = zip.read("content.xml", 100_000).unwrap().unwrap();
    let xml = std::str::from_utf8(&xml).unwrap();
    assert!(xml.contains("style:column-width=\"1.062500in\""));
    assert!(xml.contains("style:row-height=\"0.375000in\""));
    assert!(xml.contains("style:row-height=\"0.416667in\""));
    assert!(xml.contains("of:cell-content-is-whole-number() and cell-content-is-between(1,10)"));
    assert!(xml.contains("of:cell-content-is-decimal-number() and cell-content()&lt;=2.5"));
    assert!(xml.contains("of:cell-content-is-in-list(&quot;North&quot;;&quot;South&quot;)"));
    assert!(xml.contains("of:cell-content-is-in-list([.$A$2:.$A$3])"));
    assert!(xml.contains("table:title=\"Quantity\""));
    assert!(xml.contains("table:allow-empty-cell=\"false\""));
    assert!(xml.contains("table:display-list=\"no\""));
    assert!(xml.contains("table:message-type=\"warning\""));
    assert!(xml.contains("table:display=\"false\" table:message-type=\"stop\""));
    assert!(xml.contains("table:number-columns-spanned=\"2\" table:number-rows-spanned=\"2\""));
    assert!(xml.contains("table:number-columns-spanned=\"2\" office:value-type=\"string\"><text:p>Notes"));
    assert!(xml.contains("<table:covered-table-cell"));
    assert!(xml.contains("style:name=\"ow_excel_1_percent\" style:data-style-name=\"owN_percent\""));
    assert!(xml.contains("xmlns:fo=\"urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0\""));
    assert!(xml.contains("fo:background-color=\"#e0f3fa\""));
    assert!(xml.contains("fo:font-family=\"Arial\" fo:font-size=\"14pt\" fo:font-weight=\"bold\" fo:font-style=\"italic\" fo:color=\"#123456\""));
    assert!(xml.contains("style:text-align-source=\"fix\" style:vertical-align=\"top\" fo:wrap-option=\"wrap\" style:shrink-to-fit=\"false\" style:rotation-angle=\"315\""));
    assert!(xml.contains("<style:paragraph-properties fo:text-align=\"end\"/>"));
    assert!(!xml.contains("ow_excel_2_"));
    assert_eq!(xml.matches("<table:table-column table:visibility=\"collapse\"").count(), 1);
    assert_eq!(xml.matches("table:visibility=\"collapse\"").count(), 3);
    assert!(xml.contains("xmlns:dc=\"http://purl.org/dc/elements/1.1/\""));
    assert!(xml.contains("<dc:creator>Synthetic &amp; team</dc:creator>"));
    assert!(xml.contains("<text:p>Keep <text:s text:c=\"1\"/>note</text:p><text:p>Review</text:p>"));
    let saved = ods::load(bytes).unwrap().wb;
    assert!(matches!(saved.value_at(0, 0, 0), Value::Text(text) if text.as_ref() == "North coast"));
    assert!(matches!(saved.value_at(1, 0, 0), Value::Num(4.0)));
    assert!(matches!(saved.value_at(1, 1, 0), Value::Num(10.0)));
    assert!(matches!(saved.value_at(1, 0, 1), Value::Num(7.0)));
    assert!(matches!(saved.value_at(1, 1, 1), Value::Num(17.0)));
    assert_eq!(saved.formula_count(), 3);
}

#[test]
fn native_pivot_insertion_is_atomic_and_saves_its_source_and_result() {
    let mut workbook = Workbook::new();
    let report = workbook.add_sheet("Report").unwrap();
    for (address, value) in [("A1", "Region"), ("B1", "Quarter"), ("C1", "Revenue"),
        ("A2", "North"), ("B2", "Q1"), ("C2", "12"), ("A3", "South"), ("B3", "Q2"), ("C3", "9")]
    {
        set(&mut workbook, address, value);
    }
    workbook.set_input(report, 0, 0, "Keep").unwrap();
    let original = ods::save(&workbook);
    assert_eq!(unsafe { calc_engine::wb_load(original.as_ptr(), original.len()) }, 1);
    let payload = b"Sales report\0Region\0Quarter\0Revenue\0tSum - Revenue\ttQuarter\t\ntRegion\ttQ1\ttQ2\ntNorth\tn12\t\ntSouth\t\tn9";
    let insert = |row, col| unsafe {
        calc_engine::wb_insert_pivot(0, 0, 0, 2, 2, 1, row, col, row + 3, col + 2, 0, payload.as_ptr(), payload.len())
    };
    let save = || {
        assert_eq!(calc_engine::wb_save(), 1);
        unsafe { std::slice::from_raw_parts(calc_engine::out_ptr(), calc_engine::out_len()).to_vec() }
    };
    let xml = |bytes: &[u8]| {
        String::from_utf8(zip::Zip::open(bytes).unwrap().read("content.xml", 1 << 20).unwrap().unwrap()).unwrap()
    };
    assert_eq!(insert(0, 0), -1);
    assert!(!xml(&save()).contains("table:data-pilot-table"));
    assert!(insert(2, 2) >= 0);
    assert_eq!(insert(8, 2), -1);
    assert!(calc_engine::wb_undo() >= 0);
    let undone = save();
    assert!(!xml(&undone).contains("table:data-pilot-table"));
    assert!(matches!(ods::load(&undone).unwrap().wb.value_at(report, 2, 2), Value::Empty));
    assert!(calc_engine::wb_redo() >= 0);
    let saved = save();
    let definition = xml(&saved);
    assert!(definition.contains(r#"table:name="Sales report""#));
    assert!(definition.contains(r#"table:source-field-name="Revenue" table:orientation="data" table:function="sum""#));
    let reopened = ods::load(&saved).unwrap().wb;
    assert_eq!(show(&reopened, "C2"), "12");
    assert!(matches!(reopened.value_at(report, 0, 0), Value::Text(value) if value.as_ref() == "Keep"));
    assert!(matches!(reopened.value_at(report, 4, 3), Value::Num(12.0)));
    assert!(matches!(reopened.value_at(report, 5, 4), Value::Num(9.0)));

    let q3 = b"Q3";
    assert!(unsafe { calc_engine::wb_set(0, 1, 1, q3.as_ptr(), q3.len()) } >= 0);
    let blocker = b"Occupied";
    assert!(unsafe { calc_engine::wb_set(1, 3, 5, blocker.as_ptr(), blocker.len()) } >= 0);
    let expanded = b"Sales report\ntSum - Revenue\ttQuarter\t\t\ntRegion\ttQ1\ttQ2\ttQ3\ntNorth\t\t\tn12\ntSouth\t\tn9\t";
    let resize = || unsafe {
        calc_engine::wb_resize_pivot(1, 2, 2, 5, 4, 5, 5, expanded.as_ptr(), expanded.len())
    };
    assert_eq!(resize(), -1);
    let blocked = ods::load(&save()).unwrap().wb;
    assert!(matches!(blocked.value_at(report, 3, 5), Value::Text(value) if value.as_ref() == "Occupied"));
    assert!(matches!(blocked.value_at(report, 4, 3), Value::Num(12.0)));
    assert!(calc_engine::wb_undo() >= 0);
    assert!(resize() >= 0);
    let grown = save();
    let grown_book = ods::load(&grown).unwrap().wb;
    assert!(xml(&grown).contains(":.$F$6"));
    assert!(matches!(grown_book.value_at(report, 4, 5), Value::Num(12.0)));
    assert!(matches!(grown_book.value_at(report, 4, 3), Value::Empty));
}

#[test]
fn pivot_resize_checks_collisions_and_undoes_its_cells_and_native_target() {
    use calc_engine::workbook::Area;
    let mut wb = Workbook::new();
    wb.sheets[0].name = "Analysis".into();
    let input = wb.add_sheet("Source").unwrap();
    for (address,value) in [
        ("A1","Region"),("B1","Q1"),("C1","Q2"),("A2","North"),("B2","15"),("C2","12"),
        ("A3","South"),("B3","7"),("C3","6"),
    ] {
        set(&mut wb,address,value);
    }
    for (r,row) in [["Region","Quarter","Revenue"],["North","Q1","15"],["West","Q3","6"]].iter().enumerate() {
        for (c,value) in row.iter().enumerate() {
            wb.set_input(input,r as u32,c as u32,value).unwrap();
        }
    }
    let original = ods::Original { package: ods::save_pivot(&wb,0).unwrap(), sheets: 2 };
    let mut wb = ods::load(&original.package).unwrap().wb;
    let previous = Area {sheet:0,r1:0,c1:0,r2:2,c2:2};
    let expanded = Area {r2:4,c2:3,..previous};
    let values = [
        "tSum - Revenue\ttQuarter\t\t", "tRegion\ttQ1\ttQ2\ttQ3", "tNorth\tn15\tn12\t",
        "tSouth\tn7\te#VALUE!\t", "tWest\t\t\tn6",
    ].join("\n");
    set(&mut wb,"D5","Keep");
    assert!(ods::resize_pivot(&original,&mut wb,"AnalysisPivot",previous,expanded,&values).is_err());
    assert_eq!(show(&wb,"A1"),"Region");
    assert_eq!(show(&wb,"D5"),"Keep");
    set(&mut wb,"D5","");
    ods::resize_pivot(&original,&mut wb,"AnalysisPivot",previous,expanded,&values).unwrap();
    assert_eq!(show(&wb,"D5"),"6");
    assert_eq!(show(&wb,"C4"),"#VALUE!");
    let saved = ods::save_patched(&mut wb,&original).unwrap();
    let xml = zip::Zip::open(&saved).unwrap().read("content.xml",100000).unwrap().unwrap();
    assert!(std::str::from_utf8(&xml).unwrap().contains("$'Analysis'.$A$1:.$D$5"));
    assert!(std::str::from_utf8(&xml).unwrap().contains(r#"table:formula="of:#VALUE!""#));
    assert_eq!(show(&ods::load(&saved).unwrap().wb,"C4"),"#VALUE!");
    wb.undo().unwrap();
    assert_eq!(show(&wb,"A1"),"Region");
    assert_eq!(show(&wb,"D5"),"");
    let restored = ods::save_patched(&mut wb,&original).unwrap();
    let xml = zip::Zip::open(&restored).unwrap().read("content.xml",100000).unwrap().unwrap();
    assert!(std::str::from_utf8(&xml).unwrap().contains("Analysis.A1:.C3"));
    wb.redo().unwrap();
    assert_eq!(show(&wb,"D5"),"6");
    assert_eq!(show(&wb,"C4"),"#VALUE!");
}

#[test]
fn changing_pivot_fields_updates_saved_layout_and_undoes() {
    let mut wb = Workbook::new();
    wb.sheets[0].name = "Analysis".into();
    let source = wb.add_sheet("Source").unwrap();
    for (cell, text) in [("A1", "Sum - Revenue"), ("B1", "Quarter"), ("A2", "Region"), ("B2", "Q1"),
        ("C2", "Q2"), ("A3", "North"), ("B3", "5"), ("C3", "15"), ("A4", "South"), ("B4", "9"), ("C4", "11")]
    {
        set(&mut wb, cell, text);
    }
    for (r, row) in [["Region", "Quarter", "Revenue"], ["North", "Q1", "5"], ["North", "Q2", "15"],
        ["South", "Q1", "9"], ["South", "Q2", "11"]].iter().enumerate()
    {
        for (c, value) in row.iter().enumerate() { wb.set_input(source, r as u32, c as u32, value).unwrap(); }
    }
    let read_xml = |file: &[u8]| {
        String::from_utf8(zip::Zip::open(file).unwrap().read("content.xml", 1 << 20).unwrap().unwrap()).unwrap()
    };
    let pivot = read_xml(&ods::save_pivot(&wb, 0).unwrap());
    let (start, end) = (pivot.find("<table:data-pilot-tables>").unwrap(), pivot.find("</table:data-pilot-tables>").unwrap());
    let definitions = pivot[start..end + "</table:data-pilot-tables>".len()].replace("Source.A1:.C5", "Source.A1:.D5")
        .replace("</table:data-pilot-table>", r#"<table:data-pilot-field table:source-field-name="Cost" table:orientation="hidden" table:function="auto"/></table:data-pilot-table>"#);
    for (r, value) in ["Cost", "2", "7", "4", "5"].iter().enumerate() { wb.set_input(source, r as u32, 3, value).unwrap(); }
    let xml = read_xml(&ods::save(&wb)).replace("</office:spreadsheet>", &(definitions.clone() + "</office:spreadsheet>"));
    let original = zip::write(&[
        ("mimetype", b"application/vnd.oasis.opendocument.spreadsheet", true),
        ("content.xml", xml.as_bytes(), false),
    ]);
    assert_eq!(unsafe { calc_engine::wb_load(original.as_ptr(), original.len()) }, 1);
    let data = "\nAnalysisPivot\ntSum - Cost\ttQuarter\t\ntRegion\ttQ1\ttQ2\ntNorth\tn2\tn7\ntSouth\tn4\tn5";
    let choose = |name: &str| {
        let request = format!("{name}{data}");
        unsafe { calc_engine::wb_pivot_value_field(0, 0, 0, 3, 2, 3, 2, 0, 0, request.as_ptr(), request.len()) }
    };
    assert_eq!(choose("Region"), -1);
    assert!(choose("Cost") >= 0);
    assert_eq!(calc_engine::wb_lines(source.into(), 0, 3, 1, 0), -1);
    let save = || {
        assert_eq!(calc_engine::wb_save(), 1);
        unsafe { std::slice::from_raw_parts(calc_engine::out_ptr(), calc_engine::out_len()).to_vec() }
    };
    let saved = save();
    let xml = read_xml(&saved);
    let field = |name| xml.split("<table:data-pilot-field ")
        .find(|tag| tag.split('>').next().is_some_and(|attrs| attrs.contains(&format!("table:source-field-name=\"{name}\""))))
        .unwrap().split('>').next().unwrap();
    assert!(field("Region").contains("table:orientation=\"row\""));
    assert!(field("Quarter").contains("table:orientation=\"column\""));
    assert!(field("Revenue").contains("table:orientation=\"hidden\""));
    assert!(field("Cost").contains("table:orientation=\"data\" table:function=\"sum\""));
    assert_eq!(show(&ods::load(&saved).unwrap().wb, "B3"), "2");
    assert!(calc_engine::wb_undo() >= 0);
    assert_eq!(show(&ods::load(&save()).unwrap().wb, "A1"), "Sum - Revenue");
    assert!(calc_engine::wb_redo() >= 0);
    assert_eq!(show(&ods::load(&save()).unwrap().wb, "A1"), "Sum - Cost");

    let change_layout = |row: &str, column: &str, value: &str| {
        let report = "AnalysisPivot\ntSum - Revenue\ttRegion\t\ntQuarter\ttNorth\ttSouth\ntQ1\tn5\tn9\ntQ2\tn15\tn11";
        let input = format!("{row}\0{column}\0{value}\0{report}");
        unsafe { calc_engine::wb_pivot_layout(0, 0, 0, 3, 2, 3, 2, 0, input.as_ptr(), input.len()) }
    };
    assert_eq!(change_layout("Quarter", "Quarter", "Revenue"), -1);
    assert_eq!(change_layout("Quarter", "Missing", "Revenue"), -1);
    assert!(change_layout("Quarter", "Region", "Revenue") >= 0);
    assert_eq!(calc_engine::wb_lines(source.into(), 0, 0, 1, 0), -1);
    assert!(calc_engine::wb_lines(source.into(), 0, 0, 1, 1) >= 0);
    let revised = save();
    let xml = read_xml(&revised);
    assert!(xml.contains("table:source-field-name=\"Quarter\" table:orientation=\"row\""));
    assert!(xml.contains("table:source-field-name=\"Region\" table:orientation=\"column\""));
    assert!(xml.contains("table:source-field-name=\"Revenue\" table:orientation=\"data\""));
    assert_eq!(show(&ods::load(&revised).unwrap().wb, "C3"), "9");
    assert!(calc_engine::wb_undo() >= 0);
    assert!(calc_engine::wb_undo() >= 0);
    assert_eq!(show(&ods::load(&save()).unwrap().wb, "A1"), "Sum - Cost");

    for (row, channel) in ["Channel", "Direct", "Direct", "Partner", "Partner"].iter().enumerate() {
        wb.set_input(source, row as u32, 4, channel).unwrap();
    }
    let multiple_fields = definitions.replace("Source.A1:.D5", "Source.A1:.E5")
        .replace("</table:data-pilot-table>", r#"<table:data-pilot-field table:source-field-name="Channel" table:orientation="row" table:function="auto"/></table:data-pilot-table>"#);
    let xml = read_xml(&ods::save(&wb)).replace("</office:spreadsheet>", &(multiple_fields + "</office:spreadsheet>"));
    let multi = package(&xml);
    assert_eq!(unsafe { calc_engine::wb_load(multi.as_ptr(), multi.len()) }, 1);
    let choose_multi = |name: &str| {
        let data = format!("{name}\nAnalysisPivot\ntSum - Cost\t\ttQuarter\t\ntRegion\ttChannel\ttQ1\ttQ2\ntNorth\ttDirect\tn2\tn7\ntSouth\ttPartner\tn4\tn5");
        unsafe { calc_engine::wb_pivot_value_field(0, 0, 0, 3, 2, 3, 3, 0, 0, data.as_ptr(), data.len()) }
    };
    assert_eq!(choose_multi("Channel"), -1);
    assert!(choose_multi("Cost") >= 0);
    let xml = read_xml(&save());
    assert!(xml.contains(r#"table:source-field-name="Channel" table:orientation="row""#));
    assert!(xml.contains(r#"table:source-field-name="Cost" table:orientation="data" table:function="sum""#));

    let second = |row: &str, column: &str| {
        let report = "AnalysisPivot\ntSum - Cost\ttQuarter\ttChannel\t\n\ttQ1\t\ttQ2\ntRegion\ttDirect\ttPartner\ttDirect\ntNorth\tn2\t\tn7";
        let data = format!("Region\0Quarter\0Cost\0{row}\0{column}\0{report}");
        unsafe { calc_engine::wb_pivot_secondary_fields(0, 0, 0, 3, 3, 3, 3, 0, data.as_ptr(), data.len()) }
    };
    assert_eq!(second("Channel", "Channel"), -1);
    assert!(second("", "Channel") >= 0);
    let xml = read_xml(&save());
    let quarter = xml.find(r#"table:source-field-name="Quarter" table:orientation="column""#).unwrap();
    let channel = xml.find(r#"table:source-field-name="Channel" table:orientation="column""#).unwrap();
    assert!(quarter < channel);
    assert!(calc_engine::wb_undo() >= 0);
    assert!(read_xml(&save()).contains(r#"table:source-field-name="Channel" table:orientation="row""#));
}

#[test]
fn selecting_a_saved_pivot_page_is_undoable_and_persists() {
    let mut wb = Workbook::new();
    wb.sheets[0].name = "Analysis".into();
    let source = wb.add_sheet("Source").unwrap();
    for (cell, text) in [("A1", "Filter"), ("A2", "Channel"), ("B2", "- all -"), ("A4", "Sum - Revenue"), ("B4", "Quarter"),
        ("A5", "Region"), ("B5", "Q1"), ("C5", "Q2"), ("D5", "Total Result"), ("A6", "North"), ("A7", "South"),
        ("A8", "Total Result"), ("D8", "40")]
    {
        set(&mut wb, cell, text);
    }
    for (row, record) in [["Region", "Quarter", "Revenue"], ["North", "Q1", "5"], ["North", "Q2", "15"],
        ["South", "Q1", "9"], ["South", "Q2", "11"]].iter().enumerate()
    {
        for (col, value) in record.iter().enumerate() { wb.set_input(source, row as u32, col as u32, value).unwrap(); }
    }
    let content = |file: &[u8]| {
        String::from_utf8(zip::Zip::open(file).unwrap().read("content.xml", 1 << 20).unwrap().unwrap()).unwrap()
    };
    let generated = content(&ods::save_pivot(&wb, 0).unwrap());
    let (_, definition) = generated.split_once("<table:data-pilot-tables>").unwrap();
    let (definition, _) = definition.split_once("</table:data-pilot-tables>").unwrap();
    let definition = definition.replace("Source.A1:.C5", "Source.A1:.D5")
        .replace("table:grand-total=\"none\"", "table:grand-total=\"both\"")
        .replace("</table:data-pilot-table>", r#"<table:data-pilot-field table:source-field-name="Channel" table:orientation="page"/></table:data-pilot-table>"#);
    for (row, value) in ["Channel", "Direct", "Partner", "Partner", "Direct"].iter().enumerate() {
        wb.set_input(source, row as u32, 3, value).unwrap();
    }
    let xml = content(&ods::save(&wb)).replace("</office:spreadsheet>",
        &format!("<table:data-pilot-tables>{definition}</table:data-pilot-tables></office:spreadsheet>"));
    let original = zip::write(&[("mimetype", b"application/vnd.oasis.opendocument.spreadsheet", true),
        ("content.xml", xml.as_bytes(), false)]);
    assert_eq!(unsafe { calc_engine::wb_load(original.as_ptr(), original.len()) }, 1);
    let choose = |old_r2, item: &str, total: u32| {
        let report = format!("AnalysisPivot\ntFilter\t\t\t\ntChannel\tt{}\t\t\n\t\t\t\ntSum - Revenue\ttQuarter\t\t\ntRegion\ttQ1\ttQ2\ttTotal Result\ntNorth\t\t\t\ntSouth\t\t\t\ntTotal Result\t\t\tn{total}",
            if item.is_empty() { "- all -" } else { item });
        let input = format!("Region\0Quarter\0Revenue\0Channel\0{item}\0{report}");
        unsafe { calc_engine::wb_pivot_page(0, 0, 0, old_r2, 3, 7, 3, 0, input.as_ptr(), input.len()) }
    };
    let save = || {
        assert_eq!(calc_engine::wb_save(), 1);
        unsafe { std::slice::from_raw_parts(calc_engine::out_ptr(), calc_engine::out_len()).to_vec() }
    };
    assert_eq!(choose(7, "Missing", 0), -1);
    assert!(choose(7, "Direct", 16) >= 0);
    let direct = save();
    assert!(content(&direct).contains("table:selected-page=\"Direct\""));
    assert_eq!(show(&ods::load(&direct).unwrap().wb, "D8"), "16");
    assert!(calc_engine::wb_undo() >= 0);
    assert!(!content(&save()).contains("table:selected-page="));
    assert!(calc_engine::wb_redo() >= 0);
    assert!(choose(7, "", 40) >= 0);
    assert!(!content(&save()).contains("table:selected-page="));
    let remove = b"Region\0Quarter\0Revenue\0\0\0AnalysisPivot\ntFilter\t\t\t\n\t\t\t\ntSum - Revenue\ttQuarter\t\t\ntRegion\ttQ1\ttQ2\ttTotal Result\ntNorth\t\t\t\ntSouth\t\t\t\ntTotal Result\t\t\tn40";
    assert!(unsafe { calc_engine::wb_pivot_page(0, 0, 0, 7, 3, 6, 3, 0, remove.as_ptr(), remove.len()) } >= 0);
    let removed = save();
    assert!(content(&removed).contains("table:source-field-name=\"Channel\" table:orientation=\"hidden\""));
    assert_eq!(unsafe { calc_engine::wb_load(removed.as_ptr(), removed.len()) }, 1);
    assert!(choose(6, "Direct", 16) >= 0);
    assert!(content(&save()).contains("table:orientation=\"page\" table:selected-page=\"Direct\""));
}

#[test]
fn criteria_use_the_workbooks_pattern_and_whole_cell_settings() {
    use calc_engine::workbook::CriteriaPattern;
    let mut wb = Workbook::new();
    for (address,value) in [
        ("A1","North"),("A2","northwest"),("A3","Beta north"),("A4","A+B"),("A5","("),
        ("D1",r#"=COUNTIF(A1:A5;"N.*")"#),
        ("D2",r#"=COUNTIF(A1:A5;"north")"#),
        ("D3",r#"=COUNTIF(A1:A5;"(")"#),
    ] {
        set(&mut wb,address,value);
    }
    assert_eq!(["D1","D2","D3"].map(|a| show(&wb,a)),["2","1","1"]);
    wb.criteria_whole_cell = false;
    let wb_partial = ods::load(&ods::save(&wb)).unwrap().wb;
    assert_eq!(["D1","D2","D3"].map(|a| show(&wb_partial,a)),["3","3","1"]);
    wb.criteria_pattern = CriteriaPattern::Literal;
    let wb_literal = ods::load(&ods::save(&wb)).unwrap().wb;
    assert_eq!(["D1","D2","D3"].map(|a| show(&wb_literal,a)),["0","3","1"]);
    wb.criteria_pattern = CriteriaPattern::Wildcard;
    wb.criteria_whole_cell = true;
    set(&mut wb,"D4",r#"=COUNTIF(A1:A5;"N*")"#);
    assert_eq!(show(&ods::load(&ods::save(&wb)).unwrap().wb,"D4"),"2");
}

#[test]
fn weeknum_matches_openoffice_modes_at_the_year_boundary() {
    let mut wb = Workbook::new();
    for (address,formula,result) in [
        ("A1","=WEEKNUM(DATE(2021;1;3))","Err:511"),
        ("A2","=WEEKNUM(DATE(2021;1;3);1)","1"),
        ("A3","=WEEKNUM(DATE(2021;1;3);2)","53"),
        ("A4","=WEEKNUM(DATE(2021;1;3);21)","53"),
        ("A5","=WEEKNUM(DATE(2021;1;4);2)","1"),
        ("A6","=WEEKNUM(DATE(2023;1;1);2)","52"),
    ] {
        set(&mut wb,address,formula);
        assert_eq!(show(&wb,address),result);
    }
    let package = ods::save(&wb);
    let xml = zip::Zip::open(&package).unwrap().read("content.xml", 100000).unwrap().unwrap();
    assert!(std::str::from_utf8(&xml).unwrap().contains("of:=ISOWEEKNUM("));
    let saved = ods::load(&package).unwrap().wb;
    assert_eq!(show(&saved,"A3"),"53");
    assert_eq!(show(&saved,"A5"),"1");
}

#[test]
fn chart_orientation_updates_the_plot_style_without_changing_series() {
    let mut wb = Workbook::new();
    wb.sheets[0].name = "Analysis".into();
    for (address,value) in [("A1","Month"),("B1","Amount"),("A2","Jan"),("B2","9")] {
        set(&mut wb,address,value);
    }
    let original = ods::Original { package: ods::save_chart(&wb,0).unwrap(), sheets: 1 };
    let mut wb = ods::load(&original.package).unwrap().wb;
    let initial = ods::read_chart(&original,&wb,"Chart1").unwrap();
    let text = |wb: &Workbook| String::from_utf8(ods::read_chart(&original,wb,"Chart1").unwrap()).unwrap();
    ods::set_chart_kind(&original,&mut wb,0,"Chart1",2).unwrap();
    let horizontal = text(&wb);
    let plot = horizontal.split_once("<chart:plot-area").unwrap().1.split_once('>').unwrap().0;
    assert!(plot.contains(r#"chart:style-name="HartOfficePlotOrientation""#), "{plot}");
    assert!(horizontal.contains(r#"chart:vertical="true""#));
    assert!(horizontal.contains("Analysis.B2:.B2"));
    ods::set_chart_kind(&original,&mut wb,0,"Chart1",0).unwrap();
    assert!(!text(&wb).contains(r#"chart:vertical="true""#));
    wb.undo().unwrap();
    assert_eq!(text(&wb),horizontal);
    wb.undo().unwrap();
    assert_eq!(ods::read_chart(&original,&wb,"Chart1").unwrap(),initial);
}

#[test]
fn month_offsets_clip_dates_and_keep_calendar_month_ends() {
    let mut wb = Workbook::new();
    for (a, formula, display) in [
        ("A1", "=EDATE(DATE(2024;1;31);1)", "45351"),
        ("A2", r#"=EDATE("2024-02-29";-12)"#, "44985"),
        ("A3", "=EOMONTH(DATE(2023;12;15);1)", "45322"),
        ("A4", "=EDATE(DATE(2023;12;15);-1.9)", "45245"),
        ("A5", "=EOMONTH(DATE(2024;1;31)+0.75;0.9)", "45322"),
        ("A6", "=EDATE(DATE(2023;12;15))", "Err:504"),
    ] {
        set(&mut wb,a,formula);
        assert_eq!(show(&wb,a),display);
    }
    let book = ods::load(&ods::save(&wb)).unwrap().wb;
    assert_eq!(show(&book,"A3"),"45322");
}

#[test]
fn business_days_count_weekdays_and_unique_holidays_in_both_directions() {
    let mut wb = Workbook::new();
    for (address, value) in [
        ("A1","=DATE(2024;1;6)"),("A2","=DATE(2024;1;1)"),("A3","=DATE(2024;1;12)"),
        ("B1","=DATE(2024;1;8)"),("B2","=DATE(2024;1;8)"),("B3","=DATE(2024;1;7)"),("B4","=DATE(2024;1;3)"),
        ("D1","=WORKDAY(A1;0;B1:B4)"),("D2","=WORKDAY(A1;1;B1:B4)"),("D3","=WORKDAY(A1;-1;B1:B4)"),
        ("D4","=NETWORKDAYS(A2;A3;B1:B4)"),("D5","=NETWORKDAYS(A3;A2;B1:B4)"),
    ] {
        set(&mut wb,address,value);
    }
    assert_eq!(["D1","D2","D3","D4","D5"].map(|a| show(&wb,a)),["45297","45300","45296","8","-8"]);
    set(&mut wb,"B2","=DATE(2024;1;9)");
    assert_eq!(show(&wb,"D2"),"45301");
    assert_eq!(show(&ods::load(&ods::save(&wb)).unwrap().wb,"D4"),"7");
}

#[test]
fn inserted_charts_survive_save_and_follow_structural_edits() {
    use calc_engine::workbook::{Area, LineOp};

    let mut wb = Workbook::new();
    wb.sheets[0].name = "Analysis".into();
    for (address, value) in [
        ("A1", "Category"), ("B1", "Value"), ("A2", "North"), ("B2", "12"),
        ("A3", "South"), ("B3", "9"),
    ] {
        set(&mut wb, address, value);
    }
    let source = Area { sheet: 0, r1: 0, c1: 0, r2: 2, c2: 1 };
    assert!(ods::insert_chart(None, &mut wb, Area { r2: 0, ..source }, 1, "").is_err());
    ods::insert_chart(None, &mut wb, source, 1, "Sales & volume").unwrap();
    assert!(ods::read_chart(None, &wb, "HartChart1").is_ok());
    wb.undo().unwrap();
    assert!(ods::read_chart(None, &wb, "HartChart1").is_err());
    wb.redo().unwrap();
    let blank_saved = ods::save(&wb);
    let pkg = zip::Zip::open(&blank_saved).unwrap();
    let before = pkg.read("HartChart1/content.xml", 100_000).unwrap().unwrap();
    assert!(std::str::from_utf8(&before).unwrap().contains("Sales &amp; volume"));
    assert!(std::str::from_utf8(&before).unwrap().contains("Analysis.B2:.B3"));

    let original = ods::Original { package: blank_saved, sheets: 1 };
    let mut loaded = ods::load(&original.package).unwrap().wb;
    ods::insert_chart(Some(&original), &mut loaded, source, 2, "Count").unwrap();
    let op = LineOp { sheet: 0, rows: true, at: 0, n: 1, insert: true };
    assert!(loaded.edit_lines(LineOp { insert: false, ..op }).is_err());
    loaded.edit_lines(op).unwrap();
    let preview = String::from_utf8(ods::read_chart(&original, &loaded, "HartChart2").unwrap()).unwrap();
    assert!(preview.contains("Analysis.B3:.B4"));
    loaded.undo().unwrap();
    assert!(String::from_utf8(ods::read_chart(&original, &loaded, "HartChart2").unwrap()).unwrap().contains("Analysis.B2:.B3"));
    loaded.redo().unwrap();

    let saved = ods::save_patched(&mut loaded, &original).unwrap();
    let pkg = zip::Zip::open(&saved).unwrap();
    for path in ["HartChart1/content.xml", "HartChart2/content.xml"] {
        let chart = pkg.read(path, 100_000).unwrap().unwrap();
        assert!(std::str::from_utf8(&chart).unwrap().contains("Analysis.B3:.B4"));
    }
    let content = pkg.read("content.xml", 100_000).unwrap().unwrap();
    let content = std::str::from_utf8(&content).unwrap();
    assert_eq!(content.matches("<table:shapes>").count(), 1);
    assert!(content.contains("./HartChart1") && content.contains("./HartChart2"));
    let manifest = pkg.read("META-INF/manifest.xml", 100_000).unwrap().unwrap();
    assert!(std::str::from_utf8(&manifest).unwrap().contains("HartChart2/content.xml"));
}

#[test]
fn area_chart_authoring_preserves_sheet_links_and_saved_stacking() {
    use calc_engine::workbook::Area;

    let mut wb = Workbook::new();
    wb.sheets[0].name = "Source".into();
    for (address, value) in [
        ("A1", "Period"), ("B1", "Income"), ("C1", "Cost"),
        ("A2", "First"), ("B2", "12"), ("C2", "-4"),
        ("A3", "Second"), ("B3", "8"), ("C3", "3"),
    ] {
        set(&mut wb, address, value);
    }
    let source = Area { sheet: 0, r1: 0, c1: 0, r2: 2, c2: 2 };
    ods::insert_chart(None, &mut wb, source, 4, "Income and cost").unwrap();
    let original = ods::Original { package: ods::save(&wb), sheets: 1 };
    let mut loaded = ods::load(&original.package).unwrap().wb;
    let read = |book: &Workbook| {
        String::from_utf8(ods::read_chart(&original, book, "HartChart1").unwrap()).unwrap()
    };
    let stacked = read(&loaded);
    assert_eq!(stacked.matches("chart:class=\"chart:area\"").count(), 3);
    assert!(stacked.contains("chart:stacked=\"true\""));
    assert!(stacked.contains("Source.C2:.C3"));

    ods::set_chart_kind(&original, &mut loaded, 0, "HartChart1", 3).unwrap();
    assert!(read(&loaded).contains("chart:stacked=\"false\""));
    loaded.undo().unwrap();
    assert_eq!(read(&loaded), stacked);

    ods::set_chart_kind(&original, &mut loaded, 0, "HartChart1", 1).unwrap();
    let line = read(&loaded);
    assert_eq!(line.matches("chart:class=\"chart:line\"").count(), 3);
    assert!(line.contains("chart:stacked=\"false\""));
    assert!(line.contains("Source.C2:.C3"));

    let exported = ods::save_chart(&wb, 3).unwrap();
    let zip = zip::Zip::open(&exported).unwrap();
    let chart = zip.read("Chart1/content.xml", 100_000).unwrap().unwrap();
    let text = std::str::from_utf8(&chart).unwrap();
    assert_eq!(text.matches("chart:class=\"chart:area\"").count(), 3);
    assert!(!text.contains("chart:stacked=\"true\""));
}

#[test]
fn pie_chart_keeps_one_series_when_its_value_column_moves() {
    use calc_engine::workbook::{Area, LineOp};

    let mut wb = Workbook::new();
    wb.sheets[0].name = "Source".into();
    for (address, value) in [
        ("A1", "Region"), ("B1", "Units"), ("A2", "East"), ("B2", "-4"), ("A3", "West"), ("B3", "8"),
    ] {
        set(&mut wb, address, value);
    }
    let source = Area { sheet: 0, r1: 0, c1: 0, r2: 2, c2: 1 };
    let history = wb.history();
    assert!(ods::insert_chart(None, &mut wb, Area { c2: 2, ..source }, 5, "").is_err());
    assert_eq!(wb.history(), history);
    ods::insert_chart(None, &mut wb, source, 5, "Regional share").unwrap();
    assert!(ods::save_chart(&wb, 5).is_ok());
    wb.edit_lines(LineOp { sheet: 0, rows: false, at: 1, n: 1, insert: true }).unwrap();
    let xml = String::from_utf8(ods::read_chart(None, &wb, "HartChart1").unwrap()).unwrap();
    assert_eq!(xml.matches("<chart:series").count(), 1);
    assert_eq!(xml.matches("chart:class=\"chart:circle\"").count(), 2);
    assert!(xml.contains("Source.A2:.A3") && xml.contains("Source.C2:.C3"));
    assert!(ods::save_chart(&wb, 5).is_err());
}

#[test]
fn scatter_chart_persists_separate_x_and_y_links() {
    use calc_engine::workbook::{Area, LineOp};

    let mut wb = Workbook::new();
    wb.sheets[0].name = "Source".into();
    for (address, value) in [
        ("A1", "Distance"), ("B1", "Response"), ("A2", "0"), ("B2", "2"),
        ("A3", "9"), ("B3", "3"),
    ] {
        set(&mut wb, address, value);
    }
    let source = Area { sheet: 0, r1: 0, c1: 0, r2: 2, c2: 1 };
    let history = wb.history();
    assert!(ods::insert_chart(None, &mut wb, Area { c2: 2, ..source }, 6, "").is_err());
    assert_eq!(wb.history(), history);
    ods::insert_chart(None, &mut wb, source, 6, "Response by distance").unwrap();
    wb.edit_lines(LineOp { sheet: 0, rows: false, at: 1, n: 1, insert: true }).unwrap();
    let original = ods::Original { package: ods::save(&wb), sheets: 1 };
    let read = ods::load(&original.package).unwrap().wb;
    let xml = String::from_utf8(ods::read_chart(&original, &read, "HartChart1").unwrap()).unwrap();
    assert_eq!(xml.matches("<chart:series").count(), 1);
    assert_eq!(xml.matches("chart:class=\"chart:scatter\"").count(), 2);
    assert!(xml.contains("<chart:domain table:cell-range-address=\"Source.A2:.A3\"/>"));
    assert!(xml.contains("chart:values-cell-range-address=\"Source.C2:.C3\""));
    assert!(xml.contains("draw:stroke=\"none\""));
}

#[test]
fn radar_chart_keeps_its_categories_and_series_when_saved() {
    use calc_engine::workbook::{Area, LineOp};
    let mut wb = Workbook::new();
    wb.sheets[0].name = "Scores".into();
    for (address, value) in [
        ("A1", "Direction"), ("B1", "Score"), ("C1", "Comparison"),
        ("A2", "North"), ("B2", "12"), ("C2", "3"),
        ("A3", "East"), ("B3", "7"), ("C3", "7"),
        ("A4", "South"), ("B4", "9"), ("C4", "4"),
    ] {
        set(&mut wb, address, value);
    }
    let source = Area { sheet: 0, r1: 0, c1: 0, r2: 3, c2: 1 };
    assert!(ods::insert_chart(None, &mut wb, Area { c2: 0, ..source }, 7, "Scores").is_err());
    assert!(ods::insert_chart(None, &mut wb, Area { c2: 25, ..source }, 7, "Scores").is_err());
    ods::insert_chart(None, &mut wb, source, 7, "Scores").unwrap();
    ods::insert_chart(None, &mut wb, Area { c2: 2, ..source }, 7, "Compare").unwrap();
    wb.edit_lines(LineOp { sheet: 0, rows: false, at: 1, n: 1, insert: true }).unwrap();
    let original = ods::Original { package: ods::save(&wb), sheets: 1 };
    let reopened = ods::load(&original.package).unwrap().wb;
    let xml = String::from_utf8(ods::read_chart(&original, &reopened, "HartChart1").unwrap()).unwrap();
    assert_eq!(xml.matches("chart:class=\"chart:radar\"").count(), 2);
    assert!(xml.contains("<chart:categories table:cell-range-address=\"Scores.A2:.A4\"/>"));
    assert!(xml.contains("chart:values-cell-range-address=\"Scores.C2:.C4\""));
    assert!(xml.contains("chart:symbol-name=\"square\""));
    assert!(xml.contains("chart:treat-empty-cells=\"leave-gap\""));
    let multi = String::from_utf8(ods::read_chart(&original, &reopened, "HartChart2").unwrap()).unwrap();
    assert_eq!(multi.matches("<chart:series").count(), 2);
    assert!(multi.contains("chart:values-cell-range-address=\"Scores.C2:.C4\""));
    assert!(multi.contains("chart:values-cell-range-address=\"Scores.D2:.D4\""));
    assert!(multi.contains("chart:symbol-name=\"diamond\""));
}

#[test]
fn candlestick_chart_keeps_four_roles_after_a_column_is_inserted() {
    use calc_engine::workbook::{Area, LineOp};
    let mut wb = Workbook::new();
    wb.sheets[0].name = "Prices".into();
    for (address, value) in [
        ("A1", "Period"), ("B1", "Open"), ("C1", "Low"), ("D1", "High"), ("E1", "Close"),
        ("A2", "Mon"), ("B2", "10"), ("C2", "8"), ("D2", "16"), ("E2", "14"),
        ("A3", "Tue"), ("B3", "14"), ("C3", "11"), ("D3", "18"), ("E3", "12"),
    ] {
        set(&mut wb, address, value);
    }
    let source = Area { sheet: 0, r1: 0, c1: 0, r2: 2, c2: 4 };
    assert!(ods::insert_chart(None, &mut wb, Area { c2: 3, ..source }, 8, "Prices").is_err());
    ods::insert_chart(None, &mut wb, source, 8, "Prices").unwrap();
    wb.edit_lines(LineOp { sheet: 0, rows: false, at: 2, n: 1, insert: true }).unwrap();
    let original = ods::Original { package: ods::save(&wb), sheets: 1 };
    let reopened = ods::load(&original.package).unwrap().wb;
    let xml = String::from_utf8(ods::read_chart(&original, &reopened, "HartChart1").unwrap()).unwrap();
    assert_eq!(xml.matches("<chart:series").count(), 4);
    assert!(xml.contains("chart:class=\"chart:stock\"") && xml.contains("chart:japanese-candle-stick=\"true\""));
    assert!(xml.contains("chart:stock-loss-marker"));
    assert!(!xml.contains("chart:values-cell-range-address=\"Prices.C2:.C3\""));
    for column in ["B", "D", "E", "F"] {
        assert!(xml.contains(&format!("chart:values-cell-range-address=\"Prices.{column}2:.{column}3\"")));
    }
}

#[test]
fn cumulative_loan_functions_share_the_native_inclusive_payment_rules() {
    let mut wb = Workbook::new();
    set(&mut wb, "F1", "1000");
    for (address, formula, expected) in [
        ("A1", "=CUMIPMT(.01;12;$F$1;1;6;0)", -48.01379665024966),
        ("A2", "=CUMPRINC(.01;12;$F$1;1;6;0)", -485.0789354198006),
        ("A3", "=CUMPRINC(.01;12;1000;1;1;1)", -87.96909770132841),
        ("A4", "=CUMIPMT(.01;12.5;1000;2.75;6.4;0)", -38.52241311785257),
        ("A5", "=CUMPRINC(.01;12;1000;2.9;2.1;0)", -79.63727656512512),
        ("A6", "=CUMIPMT(.01;12;1000;1;6;.25)", -37.63742242598978),
        ("A7", "=CUMIPMT(.01;12;1000;1;6;-1)", -48.01379665024966),
        ("A8", "=CUMIPMT(0.000000001;3600;10000;2;12;0)", -0.00010981666698140577),
    ] {
        set(&mut wb, address, formula);
        let (row, col) = at(address);
        let Value::Num(value) = wb.value_at(0, row, col) else { panic!("{formula} did not return a number"); };
        assert!((value - expected).abs() <= value.abs().max(1.0) * 1e-12, "{formula}: {value}");
    }
    assert_eq!(show(&wb, "A1"), "-48.01");
    for (address, formula, expected) in [
        ("B1", "=CUMPRINC(0;12;1000;1;6;0)", "Err:502"),
        ("B2", "=CUMIPMT(.01;12;1000;.9;6;0)", "Err:502"),
        ("B3", "=CUMPRINC(.01;12;1000;1;6)", "Err:511"),
        ("B4", "=CUMPRINC(;12;1000;1;6;0)", "Err:511"),
        ("B5", "=CUMPRINC(.01;;1000;1;6;0)", "Err:502"),
    ] {
        set(&mut wb, address, formula);
        assert_eq!(show(&wb, address), expected, "{formula}");
    }
    set(&mut wb, "F1", "2400");
    let saved = ods::save(&wb);
    let reopened = ods::load(&saved).unwrap();
    assert_eq!(reopened.differing, 0);
    assert_eq!(show(&reopened.wb, "A1"), "-115.23");
    assert_eq!(show(&reopened.wb, "A2"), "-1164.19");
}

#[test]
fn effective_and_nominal_rates_keep_native_periods_and_openformula_names() {
    let mut wb = Workbook::new();
    set(&mut wb, "F1", "0.05");
    for (address, formula, expected) in [
        ("A1", "=EFFECTIVE($F$1;12.8)", 0.051161897881732976),
        ("A2", "=EFFECT(6%;4)", 0.06136355062499921),
        ("A3", "=NOMINAL($F$1;12)", 0.04888948540378024),
        ("A4", "=NOMINAL(.02;1000000000)", 0.019802604001029067),
    ] {
        set(&mut wb, address, formula);
        let (row, column) = at(address);
        let Value::Num(value) = wb.value_at(0, row, column) else { panic!("{formula} did not return a number"); };
        assert!((value - expected).abs() < 1e-13, "{formula}: {value}");
    }
    for (address, formula, expected) in [
        ("B1", "=EFFECTIVE(.05;.9)", "Err:502"),
        ("B2", "=NOMINAL(0;12)", "Err:502"),
        ("B3", "=NOMINAL(.05;)", "Err:511"),
        ("B4", "=EFFECTIVE(.05;12;1)", "Err:504"),
    ] {
        set(&mut wb, address, formula);
        assert_eq!(show(&wb, address), expected, "{formula}");
    }
    set(&mut wb, "F1", "0.125");
    let saved = ods::save(&wb);
    let xml = zip::Zip::open(&saved).unwrap().read("content.xml", 1 << 20).unwrap().unwrap();
    let xml = std::str::from_utf8(&xml).unwrap();
    assert!(xml.contains("table:formula=\"of:=EFFECT("));
    let reopened = ods::load(&saved).unwrap();
    assert_eq!(reopened.differing, 0);
    assert_eq!(show(&reopened.wb, "A1"), "13.24%");
    assert_eq!(show(&reopened.wb, "A3"), "11.84%");
}

#[test]
fn explicit_date_and_time_arrays_use_native_serials_and_clock_rollover() {
    let mut wb = Workbook::new();
    for (address, entry) in [
        ("A1", "2024"), ("B1", "2"), ("C1", "29"), ("A2", "2023"), ("B2", "2"), ("C2", "29"),
        ("D1", "23"), ("E1", "59"), ("F1", "61"), ("D2", "0"), ("E2", "0"), ("F2", "2.75"),
        ("D3", "-1"), ("E3", "30"), ("F3", "0"),
    ] {
        set(&mut wb, address, entry);
    }
    wb.fill_matrix(0, 0, 7, "=DATE(A1:A2;B1:B2;C1:C2)").unwrap();
    wb.fill_matrix(0, 0, 8, "=TIME(D1:D3;E1:E3;F1:F3)").unwrap();
    assert_eq!(show(&wb, "H1"), "45351");
    assert_eq!(show(&wb, "H2"), "44986");
    assert_eq!(show(&wb, "I3"), "Err:502");
    set(&mut wb, "J1", "=TIME(1.5;2.25;3.75)");
    set(&mut wb, "J2", "=TIME(1;;3)");
    set(&mut wb, "J3", "=TIME(;2;3)");
    assert_eq!(show(&wb, "J3"), "Err:511");
    for (address, expected) in [("I1", 1.0), ("I2", 2.75), ("J1", 5538.75), ("J2", 3603.0)] {
        let (row, column) = at(address);
        let Value::Num(serial) = wb.value_at(0, row, column) else { panic!("{address} is not numeric"); };
        assert!((serial * 86400.0 - expected).abs() < 1e-9, "{address}: {serial}");
    }
    set(&mut wb, "B2", "3");
    set(&mut wb, "D1", "22");
    let saved = ods::save(&wb);
    let xml = zip::Zip::open(&saved).unwrap().read("content.xml", 1 << 20).unwrap().unwrap();
    assert!(std::str::from_utf8(&xml).unwrap().contains("office:time-value=\"PT01H32M18.75S\""));
    let reopened = ods::load(&saved).unwrap();
    assert_eq!(reopened.differing, 0);
    assert_eq!(show(&reopened.wb, "H2"), "45014");
    assert_eq!(reopened.wb.value_at(0, 0, 8), Value::Num(82801.0 / 86400.0));
}

#[test]
fn explicit_index_arrays_keep_whole_selected_rows_and_columns() {
    let mut wb = Workbook::new();
    for (row, fields) in [[1, 2, 3], [4, 5, 6], [7, 8, 9]].iter().enumerate() {
        for (column, value) in fields.iter().enumerate() {
            wb.set_input(0, row as u32, column as u32, &value.to_string()).unwrap();
        }
    }
    for (anchor, formula) in [
        ("E1", "=INDEX(A1:C3;2;0)"),
        ("E3", "=INDEX(A1:C3;0;2)"),
        ("G3", "=INDEX(A1:C3;0;0)"),
        ("J1", "=INDEX({1;2;3|4;5;6};2;0)"),
        ("J3", "=INDEX({1;2;3|4;5;6};0;2)"),
        ("K3", "=INDEX({1;2;3|4;5;6};0;0)"),
        ("N1", "=INDEX(A1:C1;0)"),
    ] {
        let (row, column) = at(anchor);
        wb.fill_matrix(0, row, column, formula).unwrap();
    }
    set(&mut wb, "N3", "=INDEX({1;2;3|4;5;6};0;0)");
    for (address, expected) in [
        ("E1", "4"), ("F1", "5"), ("G1", "6"),
        ("E3", "2"), ("E4", "5"), ("E5", "8"), ("I5", "9"),
        ("J1", "4"), ("L1", "6"), ("J4", "5"), ("M4", "6"), ("P1", "3"), ("N3", "1"),
    ] {
        assert_eq!(show(&wb, address), expected, "{address}");
    }
    set(&mut wb, "B2", "55");
    let reopened = ods::load(&ods::save(&wb)).unwrap();
    assert_eq!(reopened.differing, 0);
    for address in ["F1", "E4", "H4"] {
        assert_eq!(show(&reopened.wb, address), "55", "{address}");
    }
    assert_eq!(show(&reopened.wb, "J4"), "5");
}

#[test]
fn explicit_arrays_follow_indirect_and_offset_range_changes() {
    let mut wb = Workbook::new();
    for (row, values) in [[1, 2, 3], [4, 5, 6], [7, 8, 9]].iter().enumerate() {
        for (column, input) in values.iter().enumerate() {
            wb.set_input(0, row as u32, column as u32, &input.to_string()).unwrap();
        }
    }
    set(&mut wb, "F1", "A1:B2");
    set(&mut wb, "F2", "0");
    wb.fill_matrix(0, 0, 6, "=INDIRECT(F1)").unwrap();
    wb.fill_matrix(0, 3, 6, "=OFFSET(A1;F2;0;2;3)").unwrap();
    assert_eq!(show(&wb, "H2"), "5");
    assert_eq!(show(&wb, "I5"), "6");
    set(&mut wb, "F1", "B2:C3");
    set(&mut wb, "F2", "1");
    assert_eq!(show(&wb, "H2"), "9");
    assert_eq!(show(&wb, "I5"), "9");
    set(&mut wb, "C3", "99");
    assert_eq!(show(&wb, "H2"), "99");
    assert_eq!(show(&wb, "I5"), "99");
    let error = wb.fill_matrix(0, 9, 12, r#"=INDIRECT("M10:N11")"#).unwrap_err();
    assert_eq!(error, "The result would overwrite a referenced cell.");
    assert!(wb.cell(0, 9, 12).is_none());
    let reopened = ods::load(&ods::save(&wb)).unwrap();
    assert_eq!(reopened.differing, 0);
    assert_eq!(show(&reopened.wb, "H2"), "99");
    assert_eq!(show(&reopened.wb, "I5"), "99");
}

#[test]
fn days360_distinguishes_us_and_european_month_end_conventions() {
    let mut wb = Workbook::new();
    for (cell, formula, expected) in [
        ("A1", "=DAYS360(DATE(2024;1;1);DATE(2024;1;31))", "30"),
        ("A2", "=DAYS360(DATE(2024;1;1);DATE(2024;1;31);1)", "29"),
        ("A3", "=DAYS360(DATE(2024;2;29);DATE(2024;3;31);0)", "30"),
        ("A4", "=DAYS360(DATE(2024;2;29);DATE(2024;3;31);1)", "31"),
        ("A5", "=DAYS360(DATE(2024;3;31);DATE(2024;2;29);0)", "-31"),
        ("A6", "=DAYS360(DATE(2024;2;29);DATE(2025;2;28);0)", "358"),
        ("A7", "=DAYS360(DATE(2024;1;31)+0.75;DATE(2024;1;31)+0.25)", "0"),
        ("A8", "=DAYS360(DATE(2024;1;31))", "Err:511"),
    ] {
        set(&mut wb, cell, formula);
        assert_eq!(show(&wb, cell), expected, "{formula}");
    }
}

#[test]
fn yearfrac_keeps_annual_basis_and_leap_anniversary_rules() {
    let mut wb = Workbook::new();
    for (cell, formula, expected) in [
        ("A1", "=YEARFRAC(DATE(2024;1;1);DATE(2024;12;31);0)", 1.0),
        ("A2", "=YEARFRAC(DATE(2024;1;1);DATE(2024;12;31);1)", 365.0 / 366.0),
        ("A3", "=YEARFRAC(DATE(2024;1;1);DATE(2024;12;31);2)", 365.0 / 360.0),
        ("A4", "=YEARFRAC(DATE(2024;1;1);DATE(2024;12;31);3)", 1.0),
        ("A5", "=YEARFRAC(DATE(2024;1;1);DATE(2024;12;31);4)", 359.0 / 360.0),
        ("A6", "=YEARFRAC(DATE(2025;3;1);DATE(2024;2;29);1)", 1.0),
        ("A7", "=YEARFRAC(DATE(2024;7;1);DATE(2026;5;15);1)", 2.0 - 47.0 / 366.0),
        ("A8", "=YEARFRAC(DATE(2023;7;1);DATE(2024;6;30);1)", 1.0),
        ("A9", "=YEARFRAC(DATE(2024;7;1);DATE(2025;6;30);1)", 364.0 / 366.0),
    ] {
        set(&mut wb, cell, formula);
        let actual = show(&wb, cell).parse::<f64>().unwrap();
        assert!((actual - expected).abs() < 1e-9, "{formula}: {actual}");
    }
    set(&mut wb, "A10", "=YEARFRAC(DATE(2024;1;1);DATE(2024;12;31);5)");
    assert_eq!(show(&wb, "A10"), "Err:502");
    let saved = ods::save(&wb);
    assert_eq!(show(&ods::load(&saved).unwrap().wb, "A7"), show(&wb, "A7"));
}

#[test]
fn volatile_cells_and_dependants_recalculate_after_an_unrelated_edit() {
    let mut wb = Workbook::new();
    wb.now = 45_290.25;
    set(&mut wb, "A1", "=RAND()");
    set(&mut wb, "B1", "=A1*2");
    set(&mut wb, "A2", "=NOW()");
    set(&mut wb, "B2", "=TODAY()");
    let random = wb.value_at(0, 0, 0);
    wb.now = 45_291.75;

    assert_eq!(set(&mut wb, "D1", "9"), 4);
    let current = wb.value_at(0, 0, 0);
    assert_ne!(current, random);
    let Value::Num(n) = current else { panic!("RAND did not return a number") };
    assert!((0.0..1.0).contains(&n));
    assert_eq!(wb.value_at(0, 0, 1), Value::Num(2.0 * n));
    assert_eq!(wb.value_at(0, 1, 0), Value::Num(45_291.75));
    assert_eq!(wb.value_at(0, 1, 1), Value::Num(45_291.0));

    set(&mut wb, "A1", "17");
    set(&mut wb, "A3", "=7");
    assert_eq!(set(&mut wb, "D1", "10"), 2);
    assert_eq!(wb.value_at(0, 0, 1), Value::Num(34.0));
}


#[test]
fn native_chart_axis_titles_preserve_literal_spaces_and_series_links() {
    let mut wb = Workbook::new();
    wb.sheets[0].name = "Analysis".into();
    for (address, value) in [("A1", "Period"), ("B1", "Revenue"), ("A2", "Q1"), ("B2", "4")] {
        set(&mut wb, address, value);
    }
    let package = ods::save_chart(&wb, 0).unwrap();
    assert_eq!(unsafe { calc_engine::wb_load(package.as_ptr(), package.len()) }, 1);
    let labels = b"Chart1\nCalendar  quarter\nRevenue & cost";
    assert_eq!(unsafe { calc_engine::wb_chart_axes(0, labels.as_ptr(), labels.len()) }, 0);
    assert_eq!(calc_engine::wb_save(), 1);
    let saved = unsafe {
        std::slice::from_raw_parts(calc_engine::out_ptr(), calc_engine::out_len()).to_vec()
    };
    let package = zip::Zip::open(&saved).unwrap();
    let data = package.read("Chart1/content.xml", 100_000).unwrap().unwrap();
    let chart = std::str::from_utf8(&data).unwrap();
    assert!(chart.contains("<text:p>Calendar  quarter</text:p>"));
    assert!(chart.contains("<text:p>Revenue &amp; cost</text:p>"));
    assert!(chart.contains("Analysis.B2:.B2"));
}

#[test]
fn paired_statistics_use_numeric_pairs_and_openoffice_shape_rules() {
    let mut wb = Workbook::new();
    for (cell, value) in [
        ("A1", "1"), ("A2", "2"), ("A3", "4"), ("A4", "missing"),
        ("B1", "2"), ("B2", "3"), ("B3", "7"), ("B4", "12"),
    ] {
        set(&mut wb, cell, value);
    }
    set(&mut wb, "C1", "=SLOPE(B1:B4;A1:A4)");
    let slope = show(&wb, "C1").parse::<f64>().unwrap();
    assert!((slope - 12.0 / 7.0).abs() < 1e-9);
    set(&mut wb, "C2", "=FORECAST(4;{3;5;7};{1;2;3})");
    assert_eq!(show(&wb, "C2"), "9");
    set(&mut wb, "C3", "=COVAR(B1:B2;A1:A3)");
    assert_eq!(show(&wb, "C3"), "Err:502");
    set(&mut wb, "C4", "=STEYX(B1:B2;A1:A2)");
    assert_eq!(show(&wb, "C4"), "#VALUE!");
    set(&mut wb, "C5", "=SLOPE(2;1)");
    assert_eq!(show(&wb, "C5"), "#DIV/0!");
    set(&mut wb, "C6", "=COVAR(TRUE();9)");
    assert_eq!(show(&wb, "C6"), "0");
}


#[test]
fn authored_numeric_limits_keep_their_coordinates_after_column_insertion() {
    use calc_engine::workbook::{Area, LineOp};

    let mut wb = Workbook::new();
    let condition = "cell-content-is-whole-number() and cell-content-is-between([Sheet1.$B$1],[Sheet1.$C$1])";
    let target = Area { sheet: 0, r1: 0, c1: 0, r2: 0, c2: 0 };
    wb.set_validation(target, condition).unwrap();
    set(&mut wb, "B1", "1");
    set(&mut wb, "C1", "10");
    wb.edit_lines(LineOp { sheet: 0, rows: false, at: 1, n: 1, insert: true }).unwrap();
    assert_eq!(wb.validations[&0].condition, condition);
    wb.undo().unwrap();
    assert_eq!(wb.validations[&0].condition, condition);
}

#[test]
fn trend_and_growth_predict_live_native_array_results() {
    let mut wb = Workbook::new();
    for (address, text) in [
        ("A1", "1"), ("A2", "2"), ("A3", "3"), ("A4", "4"), ("A5", "5"),
        ("B1", "5"), ("B2", "7"), ("B3", "9"), ("B4", "11"), ("B5", "13"),
        ("C1", "2"), ("C2", "4"), ("C3", "8"), ("C4", "16"), ("C5", "32"),
        ("D1", "12"), ("D2", "15"), ("D3", "19"), ("D4", "23"), ("D5", "27"),
        ("E1", "1"), ("E2", "2"), ("E3", "3"), ("E4", "4"), ("E5", "5"),
        ("F1", "1"), ("F2", "3"), ("F3", "0"), ("F4", "4"), ("F5", "2"),
        ("G1", "7"), ("G2", "8"), ("G3", "9"), ("H1", "4"), ("H2", "1"), ("H3", "3"),
    ] {
        set(&mut wb, address, text);
    }
    wb.fill_matrix(0, 0, 9, "=TREND(B1:B5;A1:A5;G1:H2)").unwrap();
    wb.fill_matrix(0, 3, 9, "=GROWTH(C1:C5;A1:A5;G1:G3;0)").unwrap();
    wb.fill_matrix(0, 7, 9, "=TREND(D1:D5;E1:F5;G1:H3)").unwrap();
    set(&mut wb, "J12", "=TREND(B1:B5;A1:A4;G1:G3)");
    set(&mut wb, "J13", "=GROWTH({0;1})");
    set(&mut wb, "J14", "=TREND({5;7;9};{2;2;2};4)");

    for (address, expected) in [
        ("J1", "17"), ("K1", "11"), ("J2", "19"), ("K2", "5"),
        ("J4", "128"), ("J5", "256"), ("J6", "512"),
        ("J12", "Err:502"), ("J13", "Err:502"), ("J14", "#VALUE!"),
    ] {
        assert_eq!(show(&wb, address), expected, "{address}");
    }
    assert!((show(&wb, "J8").parse::<f64>().unwrap() - 34.36483516483516).abs() < 1e-8);

    let mut reopened = ods::load(&ods::save(&wb)).unwrap().wb;
    set(&mut reopened, "G1", "10");
    assert_eq!(show(&reopened, "J1"), "23");
    assert_eq!(show(&reopened, "J4"), "1024");
    assert_eq!(show(&reopened, "K1"), "11");
}

#[test]
fn declining_balance_depreciation_preserves_native_periods_and_saved_formulas() {
    let mut wb = Workbook::new();
    set(&mut wb, "F1", "1000");
    for (address, formula, expected) in [
        ("A1", "=DB(F1;100;5;1)", 369.0),
        ("A2", "=DB(F1;100;5;2.5)", 232.839),
        ("A3", "=DB(F1;100;5;1;6.7)", 184.5),
        ("A4", "=DB(F1;100;5;6;6)", 23.85271245878818),
        ("A5", "=DB(F1;100;5;6)", 0.0),
        ("A6", "=DB(F1;0;5;2)", 0.0),
        ("B1", "=DDB(F1;100;5;1)", 400.0),
        ("B2", "=DDB(F1;100;5;2.5)", 185.90320061795603),
        ("B3", "=DDB(F1;100;5;4.99)", 30.263723800740934),
        ("B4", "=DDB(F1;100;5;1;6.7)", 900.0),
        ("B5", "=DDB(F1;100;5.5;3)", 147.25770097670926),
        ("B6", "=DDB(F1;100;5;5)", 29.6),
    ] {
        set(&mut wb, address, formula);
        let (row, col) = at(address);
        let Value::Num(actual) = wb.value_at(0, row, col) else { panic!("{formula}"); };
        assert!((actual - expected).abs() < 1e-9, "{formula}: {actual} vs {expected}");
    }
    for (address, formula, expected) in [
        ("A8", "=DB(F1;100;5;1;)", "Err:511"),
        ("A9", "=DB(F1;100;5;1;13)", "Err:502"),
        ("B8", "=DDB(F1;100;5;1;)", "Err:511"),
        ("B9", "=DDB(F1;100;5;6)", "Err:502"),
    ] {
        set(&mut wb, address, formula);
        assert_eq!(show(&wb, address), expected);
    }
    let mut reopened = ods::load(&ods::save(&wb)).unwrap();
    assert_eq!(reopened.differing, 0);
    set(&mut reopened.wb, "F1", "2100");
    assert_eq!(show(&reopened.wb, "A1"), "957.60");
    assert_eq!(show(&reopened.wb, "B1"), "840.00");
}

#[test]
fn variable_depreciation_switches_rates_and_matches_native_fractional_intervals() {
    let mut wb = Workbook::new();
    set(&mut wb, "F1", "1000");
    for (address, formula, expected) in [
        ("A1", "=VDB(F1;0;5;3;4)", 108.0),
        ("A2", "=VDB(F1;0;5;3;4;2;TRUE())", 86.4),
        ("A3", "=VDB(F1;0;5;0.5;2)", 416.0),
        ("A4", "=VDB(F1;0;5;0.5;2;2;TRUE())", 440.0),
        ("A5", "=VDB(F1;0;5;4.5;5;1.5)", 83.3),
        ("A6", "=VDB(F1;0;5;2.7;4;1)", 260.0),
        ("A7", "=VDB(F1;100;5.5;4;5.5)", 63.99153063315339),
        ("A8", "=VDB(F1;300;5;1.5;2.5;1)", 144.0),
        ("A9", "=VDB(F1;0;5;0;5;2;TRUE())", 922.24),
        ("A10", "=VDB(F1;0;5;3;3)", 0.0),
        ("A11", "=VDB(F1;0;1000000000;0;1000000000)", 1000.0),
    ] {
        set(&mut wb, address, formula);
        let (row, col) = at(address);
        let Value::Num(actual) = wb.value_at(0, row, col) else { panic!("{formula}"); };
        assert!((actual - expected).abs() < 1e-8, "{formula}: {actual} vs {expected}");
    }
    let mut reopened = ods::load(&ods::save(&wb)).unwrap();
    assert_eq!(reopened.differing, 0);
    set(&mut reopened.wb, "F1", "2100");
    assert_eq!(show(&reopened.wb, "A1"), "226.80");
}

#[test]
fn lookup_matches_sorted_vectors_and_native_matrix_orientation() {
    use calc_engine::workbook::CriteriaPattern;
    let mut wb = Workbook::new();
    wb.criteria_pattern = CriteriaPattern::RegularExpression;
    wb.criteria_whole_cell = true;
    for (address, value) in [
        ("A1", "1"), ("A2", "2"), ("A3", "2"), ("A4", "5"), ("A5", "9"),
        ("B1", "one"), ("B2", "two-first"), ("B3", "two-last"), ("B4", "five"), ("B5", "nine"),
        ("D1", "Amber"), ("D2", "Blue"), ("D3", "Green"), ("D4", "Red"),
        ("E1", "1"), ("E2", "2"), ("E3", "3"), ("E4", "4"),
    ] {
        set(&mut wb, address, value);
    }
    for (address, formula, expected) in [
        ("G1", "=LOOKUP(4;A1:A5;B1:B5)", "two-last"),
        ("G2", "=LOOKUP(2;A1:A5;B1:B5)", "two-last"),
        ("G3", "=LOOKUP(4;A1:A5;B1:B2)", "two-last"),
        ("G4", "=LOOKUP(0;A1:A5;B1:B5)", "#N/A"),
        ("G5", "=LOOKUP(5;{1;7|4;33})", "33"),
        ("G6", "=LOOKUP(4;{1|2|5};{10;20;50})", "20"),
        ("G7", "=LOOKUP(4;{1;2;2;5};{10;20})", "#N/A"),
        ("G8", r#"=LOOKUP("Bl.e";D1:D4;E1:E4)"#, "2"),
        ("G9", r#"=LOOKUP("lu";D1:D4;E1:E4)"#, "3"),
    ] {
        set(&mut wb, address, formula);
        assert_eq!(show(&wb, address), expected, "{formula}");
    }
}

#[test]
fn lookup_keys_keep_their_array_shape_and_recalculate_per_cell() {
    let mut wb = Workbook::new();
    for (address, value) in [
        ("A1", "10"), ("A2", "20"), ("A3", "30"), ("A4", "40"),
        ("B1", "100"), ("B2", "200"), ("B3", "300"), ("B4", "400"),
        ("D1", "10"), ("D2", "32"), ("D3", "40"), ("E1", "20"), ("E2", "30"), ("E3", "=NA()"),
        ("A7", "10"), ("B7", "20"), ("C7", "30"), ("D7", "40"),
        ("A8", "100"), ("B8", "200"), ("C8", "300"), ("D8", "400"),
    ] {
        set(&mut wb, address, value);
    }
    for (anchor, formula) in [
        ("G1", "=MATCH(D1:D3;$A$1:$A$4;0)"),
        ("H1", "=VLOOKUP(D1:E3;$A$1:$B$4;2;0)"),
        ("J1", "=HLOOKUP(D1:D3;$A$7:$D$8;2;0)"),
        ("K1", "=LOOKUP(D1:D3;$A$1:$A$4;$B$1:$B$4)"),
        ("L1", "=MATCH(D1:D3;$A$1:$A$4;1)"),
    ] {
        let (row, col) = at(anchor);
        wb.fill_matrix(0, row, col, formula).unwrap();
    }
    for (address, expected) in [
        ("G1", "1"), ("G2", "#N/A"), ("G3", "4"),
        ("H1", "100"), ("H2", "#N/A"), ("H3", "400"),
        ("I1", "200"), ("I2", "300"), ("I3", "#N/A"),
        ("J2", "#N/A"), ("K2", "300"), ("L2", "3"),
    ] {
        assert_eq!(show(&wb, address), expected, "{address}");
    }
    set(&mut wb, "G5", "=MATCH(32;A1:A4;0)");
    assert_eq!(show(&wb, "G5"), "#N/A");
    set(&mut wb, "D2", "20");
    let reopened = ods::load(&ods::save(&wb)).unwrap();
    assert_eq!(reopened.differing, 0);
    for (address, expected) in [("G2", "2"), ("H2", "200"), ("J2", "200"), ("K2", "200"), ("L2", "2")] {
        assert_eq!(show(&reopened.wb, address), expected, "{address}");
    }
}

#[test]
fn text_lookups_use_saved_search_settings_for_scalar_and_array_keys() {
    use calc_engine::workbook::CriteriaPattern;
    for (pattern, whole_cell, expected) in [
        (CriteriaPattern::RegularExpression, true, ["2", "#N/A", "2", "2", "5", "1", "#N/A", "2"]),
        (CriteriaPattern::RegularExpression, false, ["2", "2", "3", "3", "5", "1", "2", "2"]),
        (CriteriaPattern::Literal, true, ["#N/A", "#N/A", "1", "2", "3", "6", "#N/A", "2"]),
        (CriteriaPattern::Literal, false, ["#N/A", "2", "1", "3", "3", "6", "2", "2"]),
    ] {
        let mut wb = Workbook::new();
        wb.criteria_pattern = pattern;
        wb.criteria_whole_cell = whole_cell;
        let names = ["Amber", "Blue", "Blue jay", "Green", "Red", "Red berry"];
        for (index, name) in names.iter().enumerate() {
            let row = index + 1;
            let column = char::from(b'A' + index as u8);
            set(&mut wb, &format!("A{row}"), name);
            set(&mut wb, &format!("B{row}"), &row.to_string());
            set(&mut wb, &format!("{column}9"), name);
            set(&mut wb, &format!("{column}10"), &row.to_string());
            set(&mut wb, &format!("G{row}"), names[names.len() - row]);
        }
        for (index, formula) in [
            r#"=MATCH("bl.e";A1:A6;0)"#,
            r#"=VLOOKUP("lu";A1:B6;2;0)"#,
            r#"=VLOOKUP("Bl.e";A1:B6;2;1)"#,
            r#"=MATCH("Blue";A1:A6;1)"#,
            r#"=MATCH("Blue.*";G1:G6;-1)"#,
            r#"=MATCH("Red|Amber";A1:A6;1)"#,
            r#"=HLOOKUP("lu";A9:F10;2;0)"#,
            r#"=HLOOKUP("blue";A9:F10;2;0)"#,
        ].into_iter().enumerate() {
            let address = format!("J{}", index + 1);
            set(&mut wb, &address, formula);
            assert_eq!(show(&wb, &address), expected[index], "{formula}");
        }
        set(&mut wb, "K1", "bl.e");
        set(&mut wb, "K2", "blue");
        let (row, col) = at("L1");
        wb.fill_matrix(0, row, col, "=HLOOKUP(K1:K2;A9:F10;2;0)").unwrap();

        let mut reopened = ods::load(&ods::save(&wb)).unwrap().wb;
        assert_eq!(show(&reopened, "L1"), expected[0]);
        assert_eq!(show(&reopened, "L2"), "2");
        set(&mut reopened, "K2", "Green");
        assert_eq!(show(&reopened, "L2"), "4");
    }
}

#[test]
fn array_if_propagates_selected_computed_errors_and_keeps_reference_errors_local() {
    let mut wb = Workbook::new();
    for (address, value) in [
        ("A1", "10"), ("A2", "20"), ("A3", "30"), ("A4", "40"),
        ("C1", "1"), ("C2", "1"), ("C3", "1"), ("C4", "1"),
        ("D1", "10"), ("D2", "32"), ("D3", "20"), ("D4", "40"),
        ("E1", "1"), ("E2", "=NA()"), ("E3", "3"), ("E4", "4"),
    ] {
        set(&mut wb, address, value);
    }
    for (anchor, formula) in [
        ("F1", "=IF(C1:C4=1;MATCH(D1:D4;$A$1:$A$4;0);0)"),
        ("G1", "=IF(C1:C4=1;1/(D1:D4-32);0)"),
        ("H1", "=IF(C1:C4=1;+E1:E4;0)"),
        ("I1", "=IF(C1:C4=1;NA();0)"),
        ("J1", "=IF(C1:C4=1;ABS(E1:E2);0)"),
        ("K1", "=IF(TRUE();MATCH(D1:D4;$A$1:$A$4;0);0)"),
    ] {
        let (row, col) = at(anchor);
        wb.fill_matrix(0, row, col, formula).unwrap();
    }
    for (address, expected) in [
        ("F1", "#N/A"), ("F4", "#N/A"), ("G1", "#DIV/0!"), ("G4", "#DIV/0!"),
        ("H1", "1"), ("H2", "#N/A"), ("H4", "4"), ("I4", "#N/A"),
        ("J1", "#N/A"), ("K1", "1"), ("K2", "#N/A"), ("K4", "4"),
    ] {
        assert_eq!(show(&wb, address), expected, "{address}");
    }
    set(&mut wb, "C2", "0");
    let reopened = ods::load(&ods::save(&wb)).unwrap();
    assert_eq!(reopened.differing, 0);
    for (address, expected) in [
        ("F1", "1"), ("F2", "0"), ("F3", "2"), ("F4", "4"), ("G2", "0"),
        ("H2", "0"), ("I1", "#N/A"), ("I2", "0"),
        ("J1", "1"), ("J2", "0"), ("J3", "#N/A"), ("J4", "#N/A"),
    ] {
        assert_eq!(show(&reopened.wb, address), expected, "{address}");
    }
}

#[test]
fn logest_returns_exponential_coefficients_and_log_scale_statistics() {
    let mut wb = Workbook::new();
    for (row, value) in [6, 11, 24, 51, 95].into_iter().enumerate() {
        set(&mut wb, &format!("A{}", row + 1), &(row + 1).to_string());
        set(&mut wb, &format!("B{}", row + 1), &value.to_string());
        set(&mut wb, &format!("C{}", row + 1), &(1 << (row + 1)).to_string());
    }
    wb.fill_matrix(0, 0, 6, "=LOGEST(B1:B5;A1:A5;1;1)").unwrap();
    wb.fill_matrix(0, 0, 9, "=LOGEST(C1:C5;A1:A5;0)").unwrap();
    set(&mut wb, "G7", "=LOGEST(C1:C5)");
    set(&mut wb, "G8", "=LOGEST(C1:C5;A1:A4)");
    set(&mut wb, "G9", "=LOGEST({0;1})");
    for (address, expected) in [
        ("G1", 2.0254998720015385), ("H1", 2.8669038740755544),
        ("G2", 0.017775589662817646), ("H2", 0.05895496133888619),
        ("G3", 0.9981008464806328), ("H3", 0.056211350087048216),
        ("G4", 1576.65112846676), ("H4", 3.0),
        ("G5", 4.981769605642739), ("H5", 0.009479147635826086),
        ("J1", 2.0), ("K1", 1.0), ("G7", 2.0),
    ] {
        let actual = show(&wb, address).parse::<f64>().unwrap();
        assert!((actual - expected).abs() < 1e-8, "{address}: {actual}");
    }
    assert_eq!(show(&wb, "G8"), "Err:502");
    assert_eq!(show(&wb, "G9"), "Err:502");
}

#[test]
fn linest_records_native_two_column_statistics() {
    let mut wb = Workbook::new();
    for (cell, value) in [
        ("A1", "1"), ("A2", "2"), ("A3", "4"), ("A4", "8"),
        ("B1", "2"), ("B2", "3"), ("B3", "7"), ("B4", "16"),
    ] {
        set(&mut wb, cell, value);
    }
    wb.fill_matrix(0, 0, 3, "=LINEST(B1:B4;A1:A4;1;1)").unwrap();
    assert_eq!(show(&wb, "D1"), "2.052173913");
    assert_eq!(show(&wb, "E4"), "2");
    let saved = ods::save(&wb);
    let reopened = ods::load(&saved).unwrap().wb;
    assert_eq!(show(&reopened, "D2"), "0.1266106068");
    assert_eq!(show(&reopened, "E5"), "0.9217391304");
    wb.fill_matrix(0, 0, 6, "=LINEST(B1:B2;A1:A2;1;1)").unwrap();
    assert_eq!(show(&wb, "G4"), "#N/A");
    assert_eq!(show(&wb, "H4"), "0");
    set(&mut wb, "I1", "=ISTEXT(G4)");
    assert_eq!(show(&wb, "I1"), "TRUE");
}


#[test]
fn linest_fits_multiple_predictors_in_both_orientations() {
    let mut wb = Workbook::new();
    for (row, x1, x2, y) in [
        (1, 1, 2, "-3"), (2, 2, 2, "-1"), (3, 4, 0, "9"),
        (4, 5, 1, "8.5"), (5, 7, 3, "6"), (6, 9, 4, "7"),
    ] {
        set(&mut wb, &format!("A{row}"), &x1.to_string());
        set(&mut wb, &format!("B{row}"), &x2.to_string());
        set(&mut wb, &format!("C{row}"), y);
        set(&mut wb, &format!("D{row}"), &x1.to_string());
        set(&mut wb, &format!("E{row}"), &(2 * x1).to_string());
    }

    wb.fill_matrix(0, 0, 6, "=LINEST(C1:C6;A1:B6;1;1)").unwrap();
    for (address, expected) in [
        ("G1", -3.0797413793), ("H1", 2.0247844828), ("I1", 1.1271551724),
        ("G2", 0.0895974754), ("H2", 0.0420810866), ("I2", 0.2003460455),
        ("G4", 1196.1524590164),
    ] {
        let actual = show(&wb, address).parse::<f64>().unwrap();
        assert!((actual - expected).abs() < 1e-8, "{address}: {actual}");
    }
    assert_eq!(show(&wb, "I3"), "#N/A");

    set(&mut wb, "K1", "=LINEST(TRANSPOSE(C1:C6);TRANSPOSE(A1:B6))");
    assert_eq!(show(&wb, "K1"), show(&wb, "G1"));
    set(&mut wb, "K2", "=LINEST(C1:C6;D1:E6)");
    assert_eq!(show(&wb, "K2"), "#VALUE!");
}


#[test]
fn clearing_an_imported_filter_preserves_the_named_database_range() {
    let mut wb = Workbook::new();
    set(&mut wb, "A1", "Region");
    set(&mut wb, "A2", "North");
    set(&mut wb, "A3", "West");
    wb.set_grid_filter_criteria(0, 1, vec![true, false], (0, 0), Some(0), "North").unwrap();
    let source = ods::save(&wb);
    let zip = zip::Zip::open(&source).unwrap();
    let content = zip.read("content.xml", 1 << 20).unwrap().unwrap();
    let content = String::from_utf8(content).unwrap()
        .replace("HartOffice_Filter_1", "SalesData")
        .replace("</table:database-range>", r#"<table:sort table:bind-styles-to-content="true"/></table:database-range>"#);
    let original = ods::Original {
        package: zip::write(&[
            ("mimetype", b"application/vnd.oasis.opendocument.spreadsheet", true),
            ("content.xml", content.as_bytes(), false),
        ]),
        sheets: 1,
    };
    let mut loaded = ods::load(&original.package).unwrap().wb;
    assert_eq!(loaded.grid_filters[&0].at(2), Some(false));
    loaded.set_grid_filter(0, 0, Vec::new()).unwrap();
    let saved = ods::save_patched(&mut loaded, &original).unwrap();
    let zip = zip::Zip::open(&saved).unwrap();
    let content = zip.read("content.xml", 1 << 20).unwrap().unwrap();
    let content = std::str::from_utf8(&content).unwrap();
    assert!(content.contains(r#"table:name="SalesData""#));
    assert!(content.contains(r#"<table:sort table:bind-styles-to-content="true"/>"#));
    assert!(!content.contains("<table:filter-condition"));
}


#[test]
fn compound_filter_conditions_survive_native_save_and_reopen() {
    let mut wb = Workbook::new();
    for (cell, value) in [
        ("A1", "Region"), ("B1", "Revenue"), ("A2", "North"), ("B2", "5"),
        ("A3", "North"), ("B3", "12"), ("A4", "South"), ("B4", "17"),
    ] {
        set(&mut wb, cell, value);
    }
    let source = ods::save(&wb);
    assert_eq!(unsafe { calc_engine::wb_load(source.as_ptr(), source.len()) }, 1);
    let request = b"0\ttext-equal\tfalse\tNorth\n1\t>=\tfalse\t10\n\n010";
    assert_eq!(unsafe { calc_engine::wb_grid_filter_clauses(0, 1, 0, 1, 0, request.as_ptr(), request.len()) }, 0);
    assert_eq!(calc_engine::wb_save(), 1);
    let saved = unsafe {
        std::slice::from_raw_parts(calc_engine::out_ptr(), calc_engine::out_len()).to_vec()
    };
    let zip = zip::Zip::open(&saved).unwrap();
    let content = zip.read("content.xml", 1 << 20).unwrap().unwrap();
    let content = std::str::from_utf8(&content).unwrap();
    assert!(content.contains("<table:filter-and>"));
    assert!(content.contains(r#"table:value="North""#));
    assert!(content.contains(r#"table:value="10""#));
    let reopened = ods::load(&saved).unwrap().wb;
    let filter = &reopened.grid_filters[&0];
    assert_eq!(filter.matches, [false, true, false]);
    assert_eq!(filter.criteria.as_ref().unwrap().query(), "North");
}


#[test]
fn filter_groups_survive_native_save_and_reopen() {
    let mut wb = Workbook::new();
    for (cell, value) in [
        ("A1", "Region"), ("B1", "Revenue"), ("A2", "North"), ("B2", "5"),
        ("A3", "North"), ("B3", "12"), ("A4", "South"), ("B4", "7"),
    ] {
        set(&mut wb, cell, value);
    }
    let source = ods::save(&wb);
    assert_eq!(unsafe { calc_engine::wb_load(source.as_ptr(), source.len()) }, 1);
    let filter = |sizes| {
        let request = format!("{sizes}\n0\ttext-equal\tfalse\tNorth\n1\t>\tfalse\t10\n0\ttext-equal\tfalse\tSouth\n\n011");
        unsafe { calc_engine::wb_grid_filter_clauses(0, 1, 0, 1, 2, request.as_ptr(), request.len()) }
    };
    assert_eq!(filter("2,0,1"), -1);
    assert_eq!(filter("2,2"), -1);
    assert_eq!(filter("2,1"), 0);
    assert_eq!(calc_engine::wb_save(), 1);
    let saved = unsafe { std::slice::from_raw_parts(calc_engine::out_ptr(), calc_engine::out_len()).to_vec() };
    let package = zip::Zip::open(&saved).unwrap();
    let content = package.read("content.xml", 1 << 20).unwrap().unwrap();
    let xml = std::str::from_utf8(&content).unwrap();
    assert!(xml.contains("<table:filter-or><table:filter-and>"));
    assert!(xml.contains("</table:filter-and><table:filter-condition"));
    assert_eq!(unsafe { calc_engine::wb_load(saved.as_ptr(), saved.len()) }, 1);
    calc_engine::wb_info();
    let info = unsafe { std::slice::from_raw_parts(calc_engine::out_ptr(), calc_engine::out_len()) };
    let info = std::str::from_utf8(info).unwrap();
    assert!(info.contains(r#""011",true,[0,1"#));
    assert!(info.contains("\"groups\",[[0,\"North\",\"text-equal\",false],[1,\"10\",\">\",false],[0,\"South\",\"text-equal\",false]],[2, 1]"));
}

#[test]
fn copying_visible_rows_compacts_values_and_shifts_formulas() {
    let mut wb = Workbook::new();
    for (cell, value) in [
        ("A1", "10"), ("A2", "50"), ("A3", "30"),
        ("B1", "=A1*2"), ("B2", "=A2*2"), ("B3", "=A3*2"),
    ] {
        set(&mut wb, cell, value);
    }
    let original = ods::save(&wb);
    assert_eq!(unsafe { calc_engine::wb_load(original.as_ptr(), original.len()) }, 1);
    let mask = b"101";
    assert!(unsafe {
        calc_engine::wb_copy_masked_cells(0, 0, 0, 2, 1, 0, 0, 3, 0, 3, mask.as_ptr(), mask.len())
    } >= 0);
    assert_eq!(calc_engine::wb_save(), 1);
    let saved = unsafe {
        std::slice::from_raw_parts(calc_engine::out_ptr(), calc_engine::out_len()).to_vec()
    };
    let copied = ods::load(&saved).unwrap().wb;
    assert_eq!(show(&copied, "D1"), "10");
    assert_eq!(show(&copied, "D2"), "30");
    assert_eq!(show(&copied, "E1"), "20");
    assert_eq!(show(&copied, "E2"), "60");
    assert_eq!(show(&copied, "D3"), "");
}

#[test]
fn filter_copy_and_native_destination_undo_together() {
    let mut wb = Workbook::new();
    wb.add_sheet("Review").unwrap();
    for (cell, value) in [("A1", "Region"), ("B1", "Revenue"), ("A2", "North"), ("B2", "5"),
        ("A3", "East"), ("B3", "15")]
    {
        set(&mut wb, cell, value);
    }
    let content = |file: &[u8]| {
        let pkg = zip::Zip::open(file).unwrap();
        String::from_utf8(pkg.read("content.xml", 1 << 20).unwrap().unwrap()).unwrap()
    };
    let source = content(&ods::save(&wb)).replace("</office:spreadsheet>", concat!(
        r#"<table:database-ranges><table:database-range table:name="SalesData" table:target-range-address="Sheet1.A1:Sheet1.B3">"#,
        r#"<table:sort table:bind-styles-to-content="true"/></table:database-range></table:database-ranges></office:spreadsheet>"#));
    let package = |content: &str| zip::write(&[
        ("mimetype", b"application/vnd.oasis.opendocument.spreadsheet", true),
        ("content.xml", content.as_bytes(), false),
    ]);
    let load = |file: &[u8]| assert_eq!(unsafe { calc_engine::wb_load(file.as_ptr(), file.len()) }, 1);
    let save = || {
        assert_eq!(calc_engine::wb_save(), 1);
        unsafe { std::slice::from_raw_parts(calc_engine::out_ptr(), calc_engine::out_len()).to_vec() }
    };
    let request = b"1\t>=\tfalse\t10\n\n101";
    let copy = || assert!(unsafe {
        calc_engine::wb_copy_saved_filter(0, 0, 0, 2, 1, 1, 1, 1, 0, request.as_ptr(), request.len())
    } >= 0);

    load(&package(&source));
    copy();
    let saved = save();
    let xml = content(&saved);
    assert_eq!(xml.matches("<table:database-range ").count(), 2);
    assert!(xml.contains("table:name=\"SalesData\""));
    assert!(xml.contains("<table:filter table:target-range-address=\"$'Review'.$B$2\">"));
    assert!(xml.contains("</table:filter><table:sort table:bind-styles-to-content=\"true\"/>"));
    // A new copy would replace all four cells. A refresh can reuse the same output.
    assert_eq!(calc_engine::wb_filter_occupied(0,0,0,2,1, 1,1,1,2,2, 0), 4);
    assert_eq!(calc_engine::wb_filter_occupied(0,0,0,2,1, 1,1,1,2,2, 1), 0);
    assert_eq!(calc_engine::wb_filter_occupied(0,0,0,2,1, 1,2,1,3,2, 1), 2);
    assert_eq!(calc_engine::wb_filter_occupied(0,0,0,2,1, 9,2,1,3,2, 0), -1);
    assert_eq!(ods::load(&saved).unwrap().wb.input_text(1, 2, 1), "East");
    assert!(calc_engine::wb_undo() >= 0);
    let undone = save();
    assert!(!content(&undone).contains("<table:filter "));
    assert_eq!(ods::load(&undone).unwrap().wb.input_text(1, 2, 1), "");
    assert!(calc_engine::wb_redo() >= 0);
    assert!(calc_engine::wb_lines(1, 1, 1, 1, 1) >= 0);
    assert!(content(&save()).contains("<table:filter table:target-range-address=\"$'Review'.$B$3\">"));

    let in_place = source.replace("<table:sort", concat!("<table:filter>",
        r#"<table:filter-condition table:field-number="1" table:data-type="number" table:value="4" table:operator="&gt;"/>"#,
        "</table:filter><table:sort"));
    load(&package(&in_place));
    copy();
    let saved = content(&save());
    assert_eq!(saved.matches("<table:database-range ").count(), 3);
    assert!(saved.contains("table:name=\"HartOffice_FilterOutput_1\""));
    assert!(saved.contains("table:value=\"4\""));

    let native_address = xml.replace("$'Review'.$B$2", "Review.B2");
    let native = package(&native_address);
    assert!(ods::load(&native).unwrap().wb.grid_filters.is_empty());
    load(&native);
    calc_engine::wb_info();
    let info = unsafe { std::slice::from_raw_parts(calc_engine::out_ptr(), calc_engine::out_len()) };
    let info = std::str::from_utf8(info).unwrap();
    assert!(info.contains(concat!(r#""filterOutputs":[{"sheet":0,"range":{"r1":0,"c1":0,"r2":2,"c2":1},"#,
        r#""target":{"sheet":1,"row":1,"col":1},"join":"and","unique":false,"clauses":[[1,"10",">=",false]]}]"#)));
    let unchanged = content(&save());
    assert_eq!(unchanged.matches("<table:filter ").count(), 1);
    assert!(unchanged.contains("<table:filter table:target-range-address=\"Review.B2\">"));
}

#[test]
fn remembered_filter_refresh_clears_only_the_previous_output_bounds() {
    let mut wb = Workbook::new();
    let review = wb.add_sheet("Review").unwrap();
    wb.set_input(review, 5, 1, "Keep below").unwrap();
    for (cell, value) in [("A1", "Region"), ("B1", "Revenue"), ("A2", "West"), ("B2", "10"),
        ("A3", "East"), ("B3", "15"), ("A4", "South"), ("B4", "20")]
    {
        set(&mut wb, cell, value);
    }
    let load = |file: &[u8]| assert_eq!(unsafe { calc_engine::wb_load(file.as_ptr(), file.len()) }, 1);
    let save = || {
        assert_eq!(calc_engine::wb_save(), 1);
        unsafe { std::slice::from_raw_parts(calc_engine::out_ptr(), calc_engine::out_len()).to_vec() }
    };
    let copy = |request: &[u8]| assert!(unsafe {
        calc_engine::wb_copy_saved_filter(0, 0, 0, 3, 1, 1, 1, 1, 0, request.as_ptr(), request.len())
    } >= 0);
    load(&ods::save(&wb));
    copy(b"1\t>=\tfalse\t10\n\n1111");
    let first = save();
    load(&first);
    copy(b"1\t>=\tfalse\t20\n\n1001");
    let smaller = save();
    let content = String::from_utf8(zip::Zip::open(&smaller).unwrap().read("content.xml", 1 << 20).unwrap().unwrap()).unwrap();
    assert!(content.contains("<table:database-range table:target-range-address=\"$'Review'.$B$2:.$C$3\"/>"));
    assert!(!content.contains("<table:database-range table:target-range-address=\"$'Review'.$B$2:.$C$5\"/>"));
    let read = ods::load(&smaller).unwrap().wb;
    assert_eq!(read.input_text(review, 2, 1), "South");
    assert_eq!(read.input_text(review, 3, 1), "");
    assert_eq!(read.input_text(review, 4, 2), "");
    assert_eq!(read.input_text(review, 5, 1), "Keep below");
    assert!(calc_engine::wb_undo() >= 0);
    let restored = ods::load(&save()).unwrap().wb;
    assert_eq!(restored.input_text(review, 3, 1), "East");
    assert_eq!(restored.input_text(review, 4, 1), "South");
    assert!(calc_engine::wb_redo() >= 0);
    assert_eq!(ods::load(&save()).unwrap().wb.input_text(review, 4, 1), "");
}

#[test]
fn browser_filter_masks_share_the_source_edit_undo_step() {
    let mut workbook = Workbook::new();
    let target = workbook.add_sheet("Review").unwrap();
    for (cell, value) in [("A1", "Status"), ("A2", "Open"), ("A3", "Closed")] {
        set(&mut workbook, cell, value);
    }
    let package = ods::save(&workbook);
    calc_engine::wb_enable_browser_filter_refresh();
    assert_eq!(unsafe { calc_engine::wb_load(package.as_ptr(), package.len()) }, 1);
    let request = b"0\ttext-equal\tfalse\tOpen\n\n110";
    assert!(unsafe {
        calc_engine::wb_copy_saved_filter(0, 0, 0, 2, 0, 1, 0, 1, 10, request.as_ptr(), request.len())
    } >= 0);

    let save = || {
        assert_eq!(calc_engine::wb_save(), 1);
        let data = unsafe { std::slice::from_raw_parts(calc_engine::out_ptr(), calc_engine::out_len()) };
        ods::load(data).unwrap().wb
    };
    let edit = |row, value: &[u8]| assert!(unsafe {
        calc_engine::wb_set(0, row, 0, value.as_ptr(), value.len())
    } >= 0);
    let finish = |mask: &[u8]| assert!(unsafe {
        calc_engine::wb_finish_filter_refresh(mask.as_ptr(), mask.len())
    } >= 0);
    edit(1, b"Closed");
    assert_eq!(calc_engine::wb_filter_refresh_pending(), 1);
    finish(b"100");
    let after = save();
    assert_eq!(show(&after, "A2"), "Closed");
    assert_eq!(after.input_text(target, 1, 1), "");

    assert!(calc_engine::wb_undo() >= 0);
    let undone = save();
    assert_eq!(show(&undone, "A2"), "Open");
    assert_eq!(undone.input_text(target, 1, 1), "Open");

    edit(2, b"Open");
    assert_eq!(calc_engine::wb_filter_refresh_pending(), 1);
    finish(b"");
    let rejected = save();
    assert_eq!(show(&rejected, "A3"), "Open");
    assert_eq!(rejected.input_text(target, 1, 1), "Open");
    assert_eq!(rejected.input_text(target, 2, 1), "");
    assert!(calc_engine::wb_undo() >= 0);
    assert_eq!(show(&save(), "A3"), "Closed");
}

#[test]
fn unique_filter_setting_survives_alongside_the_copied_rows() {
    let mut wb = Workbook::new();
    let review = wb.add_sheet("Review").unwrap();
    for (cell, value) in [("A1", "Region"), ("B1", "Revenue"), ("C1", "Notes"),
        ("A2", "West"), ("B2", "10"), ("C2", "X\nY"), ("A3", "West"), ("B3", "10"), ("C3", "X\nY"),
        ("A4", "west"), ("B4", "10"), ("C4", "X\nY"), ("A5", "West"), ("B5", "10"), ("C5", "X Y"),
        ("A6", "West"), ("B6", "11"), ("C6", "X\nY")]
    {
        set(&mut wb, cell, value);
    }
    let source = ods::save(&wb);
    assert_eq!(unsafe { calc_engine::wb_load(source.as_ptr(), source.len()) }, 1);
    calc_engine::wb_analysis_screen(0, 1, 2, 1, 1);
    let screen = unsafe { std::slice::from_raw_parts(calc_engine::out_ptr(), calc_engine::out_len()) };
    assert!(std::str::from_utf8(screen).unwrap().ends_with("\t\"X\\u000aY\"\n"));
    let request = b"1\t>=\tfalse\t10\n\n110111";
    assert!(unsafe {
        calc_engine::wb_copy_saved_filter(0, 0, 0, 5, 2, 1, 1, 1, 2, request.as_ptr(), request.len())
    } >= 0);
    assert_eq!(calc_engine::wb_save(), 1);
    let saved = unsafe { std::slice::from_raw_parts(calc_engine::out_ptr(), calc_engine::out_len()).to_vec() };
    let xml = String::from_utf8(zip::Zip::open(&saved).unwrap().read("content.xml", 1 << 20).unwrap().unwrap()).unwrap();
    assert!(xml.contains("table:display-duplicates=\"false\""));
    let reopened = ods::load(&saved).unwrap().wb;
    assert_eq!(reopened.input_text(review, 2, 1), "West");
    assert_eq!(reopened.input_text(review, 3, 1), "west");
    assert_eq!(reopened.input_text(review, 4, 3), "X Y");
    assert_eq!(reopened.input_text(review, 5, 2), "11");
    assert_eq!(reopened.input_text(review, 6, 1), "");
    assert_eq!(unsafe { calc_engine::wb_load(saved.as_ptr(), saved.len()) }, 1);
    calc_engine::wb_info();
    let info = unsafe { std::slice::from_raw_parts(calc_engine::out_ptr(), calc_engine::out_len()) };
    assert!(std::str::from_utf8(info).unwrap().contains("\"unique\":true"));
}

#[test]
fn grouped_subtotals_recalculate_and_undo_as_one_edit() {
    let mut wb = Workbook::new();
    for (cell, value) in [
        ("B2", "Region"), ("C2", "Revenue"), ("D2", "Count"),
        ("B3", "West"), ("C3", "10"), ("D3", "1"),
        ("B4", "East"), ("C4", "15"), ("D4", "2"),
        ("B5", "West"), ("C5", "3"), ("D5", "1"),
        ("B6", "East"), ("C6", "8"), ("D6", "2"),
        ("F6", "adjacent"), ("B7", "below"), ("G1", "=C3+C6"),
    ] {
        set(&mut wb, cell, value);
    }
    let range = Area { sheet: 0, r1: 1, c1: 1, r2: 5, c2: 3 };
    wb.insert_group_subtotals(range, 1, &[(2, 9), (3, 2)], true, false).unwrap();
    assert_eq!(show(&wb, "B5"), "East Result");
    assert_eq!(show(&wb, "C5"), "23");
    assert_eq!(show(&wb, "B8"), "West Result");
    assert_eq!(show(&wb, "C8"), "13");
    assert_eq!(show(&wb, "B9"), "Grand Total");
    assert_eq!(show(&wb, "C9"), "36");
    assert_eq!(show(&wb, "D9"), "4");
    assert_eq!(show(&wb, "F7"), "adjacent");
    assert_eq!(show(&wb, "B10"), "below");
    assert_eq!(wb.input_text(0, 8, 2), "=SUBTOTAL(9;$C$3:$C$8)");
    assert_eq!(wb.input_text(0, 0, 6), "=C3+C7");
    wb.undo().unwrap();
    assert_eq!(show(&wb, "B3"), "West");
    assert_eq!(show(&wb, "B7"), "below");
    assert_eq!(show(&wb, "C9"), "");
    assert_eq!(wb.input_text(0, 0, 6), "=C3+C6");
    wb.redo().unwrap();
    assert_eq!(show(&wb, "C9"), "36");
    set(&mut wb, "C3", "100");
    assert_eq!(show(&wb, "C5"), "108");
    assert_eq!(show(&wb, "C9"), "121");
    let saved = ods::save(&wb);
    let reopened = ods::load(&saved).unwrap().wb;
    assert_eq!(show(&reopened, "C9"), "121");
    assert_eq!(show(&reopened, "D9"), "4");
}

#[test]
fn grouped_subtotal_labels_follow_openoffice_defaults() {
    for (code, name) in ["Average", "Count", "Count", "Max", "Min", "Product", "StDev", "StDev", "Sum", "Var", "Var"].iter().enumerate() {
        let mut wb = Workbook::new();
        for (cell, value) in [("A1", "Mixed"), ("B1", "Amount"), ("A2", "X"), ("A3", "x"),
            ("B2", "10"), ("B3", "20"), ("B4", "3"), ("B5", "8")]
        {
            set(&mut wb, cell, value);
        }
        let range = Area { sheet: 0, r1: 0, c1: 0, r2: 4, c2: 1 };
        let function = code as u8 + 1;
        wb.insert_group_subtotals(range, 0, &[(1, function)], true, false).unwrap();
        assert_eq!(show(&wb, "A4"), format!("X {name}"));
        assert_eq!(show(&wb, "A7"), format!("(empty) {name}"));
        assert_eq!(show(&wb, "A8"), "Grand Total");
        assert_eq!(wb.input_text(0, 7, 1), format!("=SUBTOTAL({function};$B$2:$B$7)"));
    }
}

#[test]
fn new_row_groups_roundtrip_with_nested_and_empty_rows() {
    calc_engine::wb_new();
    let heading = b"Items";
    assert!(unsafe { calc_engine::wb_set(0, 0, 0, heading.as_ptr(), heading.len()) } >= 0);
    assert_eq!(calc_engine::wb_group_rows(0, 2, 4), 0);
    assert_eq!(calc_engine::wb_group_rows(0, 2, 7), 0);
    assert_eq!(calc_engine::wb_group_rows(0, 5, 8), -1);
    assert_eq!(calc_engine::wb_set_row_outline(0, 0, 1), 0);
    assert!(calc_engine::wb_undo() >= 0);
    assert!(calc_engine::wb_undo() >= 0);
    assert!(calc_engine::wb_redo() >= 0);
    assert!(calc_engine::wb_redo() >= 0);
    assert_eq!(calc_engine::wb_save(), 1);
    let saved = unsafe { std::slice::from_raw_parts(calc_engine::out_ptr(), calc_engine::out_len()).to_vec() };
    let file = zip::Zip::open(&saved).unwrap();
    let xml = file.read("content.xml", 1 << 20).unwrap().unwrap();
    let xml = std::str::from_utf8(&xml).unwrap();
    assert!(xml.contains("<table:table-row-group><table:table-row-group table:display=\"false\">"));
    assert!(xml.contains("table:number-rows-repeated=\"2\" table:visibility=\"collapse\""));
    assert_eq!(unsafe { calc_engine::wb_load(saved.as_ptr(), saved.len()) }, 1);
    calc_engine::wb_info();
    let info = unsafe { std::slice::from_raw_parts(calc_engine::out_ptr(), calc_engine::out_len()) };
    assert!(std::str::from_utf8(info).unwrap().contains("\"rowOutlines\":[[0,0,2,7,1,false,false],[0,1,2,4,2,true,true]]"));
}

#[test]
fn automatic_numeric_filter_refresh_shares_the_source_edit_undo_and_protects_other_cells() {
    let mut workbook = Workbook::new();
    for (cell, value) in [("A1", "Region"), ("B1", "Revenue"), ("A2", "North"), ("B2", "=$H$1"),
        ("A3", "West"), ("B3", "10"), ("A4", "East"), ("B4", "15"), ("H1", "5")]
    {
        set(&mut workbook, cell, value);
    }
    let file = ods::save(&workbook);
    assert_eq!(unsafe { calc_engine::wb_load(file.as_ptr(), file.len()) }, 1);
    let rule = b"1\t>=\tfalse\t10\n\n1011";
    assert!(unsafe { calc_engine::wb_copy_saved_filter(0, 0, 0, 3, 1, 0, 0, 4, 8, rule.as_ptr(), rule.len()) } >= 0);
    let save = || {
        assert_eq!(calc_engine::wb_save(), 1);
        unsafe { std::slice::from_raw_parts(calc_engine::out_ptr(), calc_engine::out_len()).to_vec() }
    };
    let value = |cell, input: &str| {
        let (row, col) = at(cell);
        assert!(unsafe { calc_engine::wb_set(0, row, col, input.as_ptr(), input.len()) } >= 0);
    };
    value("F4", "Keep");
    value("H1", "13");
    let blocked = ods::load(&save()).unwrap().wb;
    assert_eq!(show(&blocked, "E2"), "West");
    assert_eq!(show(&blocked, "F4"), "Keep");
    assert!(calc_engine::wb_undo() >= 0);
    value("F4", "");
    value("H1", "13");
    let updated = ods::load(&save()).unwrap().wb;
    assert_eq!(show(&updated, "E2"), "North");
    assert_eq!(show(&updated, "F2"), "13");
    assert!(calc_engine::wb_undo() >= 0);
    let undone = ods::load(&save()).unwrap().wb;
    assert_eq!(show(&undone, "H1"), "5");
    assert_eq!(show(&undone, "E2"), "West");
    assert!(calc_engine::wb_redo() >= 0);
    let saved = save();
    let xml = zip::Zip::open(&saved).unwrap().read("content.xml", 1 << 20).unwrap().unwrap();
    assert!(std::str::from_utf8(&xml).unwrap().contains("hart:automatic-output=\"true\""));
    assert_eq!(unsafe { calc_engine::wb_load(saved.as_ptr(), saved.len()) }, 1);
    value("H1", "4");
    let shrunken = ods::load(&save()).unwrap().wb;
    assert_eq!(show(&shrunken, "E2"), "West");
    assert_eq!(show(&shrunken, "E4"), "");
}

#[test]
fn ungrouping_preserves_visibility_and_promotes_nested_groups() {
    calc_engine::wb_new();
    assert_eq!(calc_engine::wb_group_rows(0, 2, 8), 0);
    assert_eq!(calc_engine::wb_group_rows(0, 3, 5), 0);
    assert_eq!(calc_engine::wb_group_rows(0, 8, 10), 0);
    assert_eq!(calc_engine::wb_set_row_outline(0, 1, 1), 0);
    let save = || {
        assert_eq!(calc_engine::wb_save(), 1);
        unsafe { std::slice::from_raw_parts(calc_engine::out_ptr(), calc_engine::out_len()).to_vec() }
    };
    let xml = |saved: &[u8]| {
        String::from_utf8(zip::Zip::open(saved).unwrap().read("content.xml", 1 << 20).unwrap().unwrap()).unwrap()
    };
    let info = || {
        calc_engine::wb_info();
        let out = unsafe { std::slice::from_raw_parts(calc_engine::out_ptr(), calc_engine::out_len()) };
        std::str::from_utf8(out).unwrap().to_string()
    };
    let source = save();
    assert_eq!(unsafe { calc_engine::wb_load(source.as_ptr(), source.len()) }, 1);
    assert_eq!(calc_engine::wb_ungroup_rows(0, 0), 0);
    assert!(info().contains("\"rowOutlines\":[[0,1,3,5,1,true,true],[0,2,8,10,1,false,false]]"));
    assert_eq!(xml(&save()).matches("<table:table-row-group").count(), 2);
    assert!(calc_engine::wb_undo() >= 0);
    assert_eq!(calc_engine::wb_ungroup_rows(0, 1), 0);
    let collapsed = xml(&save());
    assert!(collapsed.contains("table:visibility=\"collapse\""));
    assert_eq!(collapsed.matches("<table:table-row-group").count(), 2);
    assert!(calc_engine::wb_undo() >= 0);
    assert_eq!(calc_engine::wb_set_row_outline(0, 1, 0), 0);
    assert_eq!(calc_engine::wb_ungroup_rows(0, 1), 0);
    let expanded = xml(&save());
    assert!(!expanded.contains("table:visibility=\"collapse\""));
    assert_eq!(expanded.matches("<table:table-row-group").count(), 2);
}

#[test]
fn conditional_style_formulas_use_target_context_without_editing_cells() {
    let mut workbook = Workbook::new();
    set(&mut workbook, "A1", "3");
    set(&mut workbook, "A2", "4");
    set(&mut workbook, "F1", "Hide");
    let source = ods::save(&workbook);
    assert_eq!(unsafe { calc_engine::wb_load(source.as_ptr(), source.len()) }, 1);
    let payload = concat!(
        "IF([.$F$1]=\"Hide\";1;0)\0", "0,1,0,1\n1,1,1,1\0",
        "[.A1]>3\0", "0,2,0,2\n1,2,1,2\0",
        "UNKNOWN_CONDITION()\0", "0,1,0,0"
    );
    let relative = concat!("[.A1]>3\0", "0,0,0,0\n1,0,1,0");
    let evaluate = |input: &str| {
        assert_eq!(unsafe { calc_engine::wb_style_formulas(0, input.as_ptr(), input.len()) }, 1);
        unsafe { std::slice::from_raw_parts(calc_engine::out_ptr(), calc_engine::out_len()).to_vec() }
    };
    assert_eq!(evaluate(payload), b"11000");
    assert_eq!(evaluate(relative), b"01");
    assert_eq!(calc_engine::wb_save(), 1);
    let saved = unsafe { std::slice::from_raw_parts(calc_engine::out_ptr(), calc_engine::out_len()) };
    let reopened = ods::load(saved).unwrap().wb;
    assert_eq!(reopened.formula_count(), 0);
    assert_eq!(show(&reopened, "F1"), "Hide");
}

#[test]
fn conditional_style_rule_coordinates_survive_row_insertion() {
    use calc_engine::workbook::LineOp;
    let styles = r#"<office:automatic-styles><style:style style:name="ce1" style:family="table-cell"><style:map style:base-cell-address="Data.A1" style:condition="cell-content()&lt;[.$F$1]" style:apply-style-name="Alert"/></style:style></office:automatic-styles>"#;
    let rows = r#"<table:table-row><table:table-cell table:style-name="ce1" office:value-type="float" office:value="-10"/></table:table-row>"#;
    let name = r#"<table:named-expressions><table:named-range table:name="StoredRange" table:base-cell-address="Data.A1" table:cell-range-address="Data.A1"/></table:named-expressions>"#;
    let xml = sheet_xml(rows).replace("<office:body>", &(styles.to_owned() + "<office:body>"))
        .replace("</office:spreadsheet>", &(name.to_owned() + "</office:spreadsheet>"));
    let original = ods::Original { package: package(&xml), sheets: 1 };
    let mut workbook = ods::load(&original.package).unwrap().wb;
    workbook.edit_lines(LineOp { sheet: 0, rows: true, at: 0, n: 1, insert: true }).unwrap();
    let saved = ods::save_patched(&mut workbook, &original).unwrap();
    let content = zip::Zip::open(&saved).unwrap().read("content.xml", 1 << 20).unwrap().unwrap();
    let output = std::str::from_utf8(&content).unwrap();
    assert!(output.contains(r#"style:base-cell-address="Data.A1" style:condition="cell-content()&lt;[.$F$1]""#));
    assert!(output.contains(r#"table:base-cell-address="Data.A2""#));
    assert_eq!(show(&ods::load(&saved).unwrap().wb, "A2"), "-10");
}

#[test]
fn row_groups_can_cross_the_end_of_print_title_rows() {
    let xml = sheet_xml(concat!(
        r#"<table:table-row table:number-rows-repeated="2"><table:table-cell/></table:table-row>"#,
        r#"<table:table-header-rows><table:table-row table:number-rows-repeated="3"><table:table-cell office:value-type="string"><text:p>Title</text:p></table:table-cell></table:table-row></table:table-header-rows>"#,
        r#"<table:table-row table:number-rows-repeated="6"><table:table-cell/></table:table-row>"#,
    ));
    let source = package(&xml);
    assert_eq!(unsafe { calc_engine::wb_load(source.as_ptr(), source.len()) }, 1);
    assert_eq!(calc_engine::wb_group_rows(0, 3, 8), 0);
    assert_eq!(calc_engine::wb_set_row_outline(0, 0, 1), 0);
    assert_eq!(calc_engine::wb_save(), 1);
    let saved = unsafe { std::slice::from_raw_parts(calc_engine::out_ptr(), calc_engine::out_len()).to_vec() };
    let content = zip::Zip::open(&saved).unwrap().read("content.xml", 1 << 20).unwrap().unwrap();
    let xml = std::str::from_utf8(&content).unwrap();
    let segments = xml.match_indices("<table:table-header-rows>").map(|(at, _)| at).collect::<Vec<_>>();
    let group = xml.find("<table:table-row-group").unwrap();
    assert_eq!(segments.len(), 2);
    assert!(segments[0] < group && group < segments[1]);
    assert!(xml.contains("table:visibility=\"collapse\""));
    let reopened = ods::load(&saved).unwrap().wb;
    for cell in ["A3", "A4", "A5"] { assert_eq!(show(&reopened, cell), "Title"); }
    assert_eq!(unsafe { calc_engine::wb_load(saved.as_ptr(), saved.len()) }, 1);
    calc_engine::wb_info();
    let json = unsafe { std::slice::from_raw_parts(calc_engine::out_ptr(), calc_engine::out_len()) };
    assert!(std::str::from_utf8(json).unwrap().contains("\"rowOutlines\":[[0,0,3,8,1,true,true]]"));
}

#[test]
fn a_new_parent_can_share_either_boundary_with_a_saved_row_group() {
    let mut workbook = Workbook::new();
    for row in 0..10 { workbook.set_input(0, row, 0, &(row + 1).to_string()).unwrap(); }
    let source = ods::save(&workbook);
    assert_eq!(unsafe { calc_engine::wb_load(source.as_ptr(), source.len()) }, 1);
    assert_eq!(calc_engine::wb_group_rows(0, 2, 5), 0);
    assert_eq!(calc_engine::wb_set_row_outline(0, 0, 1), 0);
    let save = || {
        assert_eq!(calc_engine::wb_save(), 1);
        unsafe { std::slice::from_raw_parts(calc_engine::out_ptr(), calc_engine::out_len()).to_vec() }
    };
    let child = save();
    for (start, end) in [(2, 8), (1, 5)] {
        assert_eq!(unsafe { calc_engine::wb_load(child.as_ptr(), child.len()) }, 1);
        assert_eq!(calc_engine::wb_group_rows(0, start, end), 0);
        let file = save();
        assert_eq!(unsafe { calc_engine::wb_load(file.as_ptr(), file.len()) }, 1);
        calc_engine::wb_info();
        let info = unsafe { std::slice::from_raw_parts(calc_engine::out_ptr(), calc_engine::out_len()) };
        let expected = format!("\"rowOutlines\":[[0,0,{start},{end},1,false,false],[0,1,2,5,2,true,true]]");
        assert!(std::str::from_utf8(info).unwrap().contains(&expected));
    }
}

#[test]
fn nested_subtotals_write_two_native_levels_and_keep_a_live_grand_total() {
    let mut wb = Workbook::new();
    let input = [
        ["Region", "Channel", "Revenue", "Units"],
        ["South", "Direct", "5", "2"], ["North", "Partner", "7", "1"],
        ["North", "Direct", "2", "1"], ["South", "Partner", "4", "2"],
        ["North", "Direct", "8", "3"], ["South", "Direct", "9", "1"],
    ];
    for (row, values) in input.iter().enumerate() {
        for (col, value) in values.iter().enumerate() {
            wb.set_input(0, row as u32, col as u32, value).unwrap();
        }
    }
    set(&mut wb, "A8", "Below the original table");
    let source = ods::save(&wb);
    assert_eq!(unsafe { calc_engine::wb_load(source.as_ptr(), source.len()) }, 1);
    let request = b"2\t9\n3\t9";
    assert!(unsafe { calc_engine::wb_nested_subtotals(0, 0, 0, 6, 3, 0, 1, 1, 0, request.as_ptr(), request.len()) } >= 0);
    let save = || {
        assert_eq!(calc_engine::wb_save(), 1);
        unsafe { std::slice::from_raw_parts(calc_engine::out_ptr(), calc_engine::out_len()).to_vec() }
    };
    let saved = save();
    let xml = String::from_utf8(zip::Zip::open(&saved).unwrap().read("content.xml", 1 << 20).unwrap().unwrap()).unwrap();
    assert_eq!(xml.matches("<table:subtotal-rule table:group-by-field-number=").count(), 2);
    assert_eq!(xml.matches("<table:table-row-group").count(), 7);
    let mut reopened = ods::load(&saved).unwrap().wb;
    assert_eq!(show(&reopened, "B4"), "Direct Result");
    assert_eq!(show(&reopened, "A7"), "North Result");
    assert_eq!(show(&reopened, "C7"), "17");
    assert_eq!(show(&reopened, "C14"), "35");
    assert_eq!(show(&reopened, "D14"), "10");
    assert_eq!(show(&reopened, "A15"), "Below the original table");
    set(&mut reopened, "C2", "12");
    assert_eq!(show(&reopened, "C4"), "20");
    assert_eq!(show(&reopened, "C7"), "27");
    assert_eq!(show(&reopened, "C14"), "45");
    assert!(calc_engine::wb_undo() >= 0);
    let restored = ods::load(&save()).unwrap().wb;
    assert_eq!(show(&restored, "A2"), "South");
    assert_eq!(show(&restored, "A8"), "Below the original table");
}

#[test]
fn subtotal_rules_keep_calculations_separate_by_level() {
    let mut wb = Workbook::new();
    let table = [
        ["Region", "Channel", "Product", "Revenue", "Units"],
        ["South", "Direct", "Book", "5", "2"], ["North", "Partner", "Book", "7", "1"],
        ["North", "Direct", "Paper", "2", "1"], ["South", "Partner", "Pen", "4", "2"],
        ["North", "Direct", "Pen", "8", "3"], ["South", "Direct", "Book", "9", "1"],
    ];
    for (row, values) in table.iter().enumerate() {
        for (col, value) in values.iter().enumerate() {
            wb.set_input(0, row as u32, col as u32, value).unwrap();
        }
    }
    let original = ods::save(&wb);
    assert_eq!(unsafe { calc_engine::wb_load(original.as_ptr(), original.len()) }, 1);
    let rules = b"0\t3:9\n1\t3:1\t4:9\n2\t3:2";
    assert!(unsafe { calc_engine::wb_subtotal_rules(0, 0, 0, 6, 4, 1, 0, rules.as_ptr(), rules.len()) } >= 0);
    assert_eq!(calc_engine::wb_save(), 1);
    let saved = unsafe { std::slice::from_raw_parts(calc_engine::out_ptr(), calc_engine::out_len()).to_vec() };
    let xml = String::from_utf8(zip::Zip::open(&saved).unwrap().read("content.xml", 1 << 20).unwrap().unwrap()).unwrap();
    assert_eq!(xml.matches("<table:subtotal-rule table:group-by-field-number=").count(), 3);
    assert_eq!(xml.matches("<table:table-row-group").count(), 12);
    let mut reopened = ods::load(&saved).unwrap().wb;
    assert_eq!(show(&reopened, "C3"), "Paper Count");
    assert_eq!(show(&reopened, "D3"), "1");
    assert_eq!(show(&reopened, "D6"), "5");
    assert_eq!(show(&reopened, "E6"), "4");
    assert_eq!(show(&reopened, "D10"), "17");
    assert_eq!(show(&reopened, "D19"), "35");
    assert_eq!(show(&reopened, "E19"), "");
    set(&mut reopened, "D2", "12");
    assert_eq!(show(&reopened, "D3"), "1");
    assert_eq!(show(&reopened, "D6"), "10");
    assert_eq!(show(&reopened, "D10"), "27");
    assert_eq!(show(&reopened, "D19"), "45");
}

#[test]
fn subtotal_outlines_can_collapse_before_the_workbook_is_saved() {
    let mut wb = Workbook::new();
    for (cell, value) in [("A1", "Region"), ("B1", "Sales"), ("A2", "East"), ("B2", "4"),
        ("A3", "West"), ("B3", "9"), ("A4", "East"), ("B4", "2")]
    {
        set(&mut wb, cell, value);
    }
    let bytes = ods::save(&wb);
    assert_eq!(unsafe { calc_engine::wb_load(bytes.as_ptr(), bytes.len()) }, 1);
    let fields = b"1\t9";
    assert!(unsafe { calc_engine::wb_group_subtotals(0, 0, 0, 3, 1, 0, 1, 0, fields.as_ptr(), fields.len()) } >= 0);
    let outlines = || {
        calc_engine::wb_info();
        let out = unsafe { std::slice::from_raw_parts(calc_engine::out_ptr(), calc_engine::out_len()) };
        std::str::from_utf8(out).unwrap().to_string()
    };
    assert!(outlines().contains("\"rowOutlines\":[[0,0,1,6,1,false,false],[0,1,1,3,2,false,false],[0,2,4,5,2,false,false]]"));
    assert_eq!(calc_engine::wb_set_row_outline(0, 0, 1), 0);
    assert_eq!(calc_engine::wb_save(), 1);
    let collapsed = unsafe { std::slice::from_raw_parts(calc_engine::out_ptr(), calc_engine::out_len()).to_vec() };
    let xml = String::from_utf8(zip::Zip::open(&collapsed).unwrap().read("content.xml", 1 << 20).unwrap().unwrap()).unwrap();
    assert_eq!(xml.matches("<table:table-row-group").count(), 3);
    assert_eq!(xml.matches("<table:table-row-group table:display=\"false\">").count(), 1);
    assert!(xml.contains("table:visibility=\"collapse\""));
    assert_eq!(show(&ods::load(&collapsed).unwrap().wb, "B7"), "15");
    assert!(calc_engine::wb_undo() >= 0);
    assert!(outlines().contains("\"rowOutlines\":[[0,0,1,6,1,false,false]"));
    assert!(calc_engine::wb_undo() >= 0);
    assert!(outlines().contains("\"rowOutlines\":[]"));
    assert!(calc_engine::wb_redo() >= 0);
    assert!(outlines().contains("\"rowOutlines\":[[0,0,1,6,1,false,false]"));
}

#[test]
fn subtotal_settings_survive_named_ranges_line_edits_and_undo() {
    use calc_engine::workbook::LineOp;
    let mut wb = Workbook::new();
    for (cell, value) in [
        ("A1", "Group"), ("B1", "Revenue"), ("C1", "Orders"),
        ("A2", "East"), ("B2", "9"), ("C2", "1"),
        ("A3", "West"), ("B3", "12"), ("C3", "1"),
    ] {
        set(&mut wb, cell, value);
    }
    let content = |file: &[u8]| {
        let pkg = zip::Zip::open(file).unwrap();
        String::from_utf8(pkg.read("content.xml", 1 << 20).unwrap().unwrap()).unwrap()
    };
    let range = Area { sheet: 0, r1: 0, c1: 0, r2: 2, c2: 2 };
    let source = content(&ods::save(&wb)).replace("</office:spreadsheet>", concat!(
        r#"<table:database-ranges><table:database-range table:name="SalesData" table:target-range-address="Sheet1.A1:Sheet1.C3" table:display-filter-buttons="true">"#,
        r#"<table:sort table:bind-styles-to-content="true"/></table:database-range></table:database-ranges></office:spreadsheet>"#));
    let original = ods::Original {
        package: zip::write(&[
            ("mimetype", b"application/vnd.oasis.opendocument.spreadsheet", true),
            ("content.xml", source.as_bytes(), false),
        ]),
        sheets: 1,
    };
    let mut named = ods::load(&original.package).unwrap().wb;
    named.insert_group_subtotals(range, 0, &[(1, 9), (2, 2)], false, true).unwrap();
    let grouped = content(&ods::save_patched(&mut named, &original).unwrap());
    assert_eq!(grouped.matches("<table:database-range ").count(), 1);
    assert!(grouped.contains("table:name=\"SalesData\""));
    assert!(grouped.contains("table:target-range-address=\"$'Sheet1'.$A$1:.$C$6\""));
    assert!(grouped.contains("<table:sort table:bind-styles-to-content=\"true\"/>"));
    assert!(grouped.contains("<table:sort-groups table:order=\"descending\"/>"));
    assert!(grouped.contains("table:case-sensitive=\"true\""));
    assert!(grouped.contains("table:field-number=\"1\" table:function=\"sum\""));
    assert!(grouped.contains("table:field-number=\"2\" table:function=\"countnums\""));
    assert_eq!(grouped.matches("<table:table-row-group>").count(), 3);
    assert!(grouped.contains("<table:table-row-group><table:table-row-group>"));

    named.edit_lines(LineOp { sheet: 0, rows: false, at: 1, n: 1, insert: true }).unwrap();
    let shifted = content(&ods::save_patched(&mut named, &original).unwrap());
    assert_eq!(shifted.matches("<table:database-range ").count(), 1);
    assert!(shifted.contains("table:target-range-address=\"$'Sheet1'.$A$1:.$D$6\""));
    assert!(shifted.contains("table:field-number=\"2\" table:function=\"sum\""));
    named.undo().unwrap();
    named.undo().unwrap();
    let restored = content(&ods::save_patched(&mut named, &original).unwrap());
    assert!(!restored.contains("<table:subtotal-rules"));
    assert!(!restored.contains("<table:table-row-group"));
    named.redo().unwrap();
    let redone = content(&ods::save_patched(&mut named, &original).unwrap());
    assert!(redone.contains("table:field-number=\"1\" table:function=\"sum\""));
    assert_eq!(redone.matches("<table:table-row-group>").count(), 3);

    wb.insert_group_subtotals(range, 0, &[(1, 9)], true, false).unwrap();
    let fresh = content(&ods::save(&wb));
    assert!(fresh.contains("table:name=\"HartOffice_Subtotals_1\""));
    assert!(fresh.contains("<table:subtotal-rules"));
}

#[test]
fn reopening_an_outline_keeps_children_collapsed_and_totals_live() {
    let mut wb = Workbook::new();
    for (cell, value) in [
        ("A1", "Group"), ("B1", "Amount"), ("A2", "East"), ("B2", "5"),
        ("A3", "East"), ("B3", "7"), ("A4", "West"), ("B4", "9"), ("A5", "West"), ("B5", "11"),
    ] {
        set(&mut wb, cell, value);
    }
    let source = Area { sheet: 0, r1: 0, c1: 0, r2: 4, c2: 1 };
    wb.insert_group_subtotals(source, 0, &[(1, 9)], true, false).unwrap();
    let load = |data: &[u8]| assert_eq!(unsafe { calc_engine::wb_load(data.as_ptr(), data.len()) }, 1);
    let save = || {
        assert_eq!(calc_engine::wb_save(), 1);
        unsafe { std::slice::from_raw_parts(calc_engine::out_ptr(), calc_engine::out_len()).to_vec() }
    };
    let content = |data: &[u8]| String::from_utf8(zip::Zip::open(data).unwrap().read("content.xml", 1 << 20).unwrap().unwrap()).unwrap();
    let expanded = ods::save(&wb);
    load(&expanded);
    assert_eq!(calc_engine::wb_set_row_outline(0, 1, 1), 0);
    let first_hidden = save();
    let xml = content(&first_hidden);
    assert_eq!(xml.matches("<table:table-row-group table:display=\"false\">").count(), 1);
    assert_eq!(xml.matches("table:visibility=\"collapse\"").count(), 2);

    load(&first_hidden);
    assert_eq!(calc_engine::wb_set_row_outline(0, 0, 1), 0);
    assert_eq!(content(&save()).matches("table:visibility=\"collapse\"").count(), 6);
    assert_eq!(calc_engine::wb_undo(), 0);
    assert_eq!(content(&save()).matches("table:visibility=\"collapse\"").count(), 2);
    assert_eq!(calc_engine::wb_set_row_outline(0, 1, 0), 0);
    let expanded_again = save();
    let xml = content(&expanded_again);
    assert!(!xml.contains("table:display=\"false\""));
    assert!(!xml.contains("table:visibility=\"collapse\""));
    let reopened = ods::load(&expanded_again).unwrap().wb;
    assert_eq!(show(&reopened, "B8"), "32");
}

#[test]
fn explicit_arrays_join_text_using_native_shapes_and_errors() {
    let mut wb = Workbook::new();
    for (cell, value) in [("A2", "North"), ("B2", "One"), ("C2", "5"), ("B3", "Two"),
        ("C3", "7"), ("A4", "5"), ("C4", "11"), ("A5", "=1/0"), ("B5", "Late"), ("C5", "13")]
    {
        set(&mut wb, cell, value);
    }
    for (anchor, formula) in [("D2", "=A2:A5&\"/\"&B2:B5"), ("F2", "=A2:A3&{\"x\";\"y\"}"),
        ("I2", "=\"id=\"&A2:A5"), ("K2", "=A2:A5&B2:C5")]
    {
        let (r, c) = at(anchor);
        wb.fill_matrix(0, r, c, formula).unwrap();
    }
    set(&mut wb, "N2", "=SUMPRODUCT((A2:A4&\"/\"&B2:B4)=\"North/One\";C2:C4)");
    for (cell, expected) in [("D2", "North/One"), ("D3", "/Two"), ("D4", "5/"), ("D5", "#DIV/0!"),
        ("F2", "Northx"), ("G2", "Northy"), ("F3", "x"), ("G3", "y"), ("I3", "id="),
        ("K4", "5"), ("L4", "511"), ("L5", "#DIV/0!"), ("N2", "5")]
    {
        assert_eq!(show(&wb, cell), expected, "{cell}");
    }
    set(&mut wb, "B2", "New");
    assert_eq!(show(&wb, "D2"), "North/New");
    assert_eq!(show(&wb, "N2"), "0");
    let reopened = ods::load(&ods::save(&wb)).unwrap();
    assert_eq!(reopened.differing, 0);
    assert_eq!(show(&reopened.wb, "D2"), "North/New");
    assert_eq!(show(&reopened.wb, "L5"), "#DIV/0!");
}

#[test]
fn matrix_functions_apply_scalar_rules_to_each_cell() {
    let mut wb = Workbook::new();
    for (cell, value) in [("A2", "-9"), ("A3", "4"), ("A5", "word"), ("A6", "=1/0"), ("B2", "North"),
        ("B4", "12.5"), ("B5", "=TRUE()"), ("B6", "error")]
    {
        set(&mut wb, cell, value);
    }
    for (anchor, formula) in [("D2", "=ABS(A2:A4)"), ("F2", "=SQRT(A2:A4)"), ("H2", "=LEN(B2:B6)"),
        ("J2", "=COS({0;1|2;3})"), ("L2", "=ABS(A2:A3-1)"),
        ("N2", "=IF(ISNUMBER(A2:A6);ABS(A2:A6);0)"), ("P2", "=LEN(A2:A6&\"-\"&B2:B6)")]
    {
        let (row, col) = at(anchor);
        wb.fill_matrix(0, row, col, formula).unwrap();
    }
    for (cell, expected) in [("D2", "9"), ("D3", "4"), ("D4", "0"), ("F2", "Err:502"), ("F3", "2"),
        ("F4", "0"), ("H2", "5"), ("H3", "0"), ("H4", "4"), ("H5", "1"), ("L2", "10"),
        ("N5", "0"), ("N6", "0"), ("P2", "8"), ("P6", "#DIV/0!")]
    {
        assert_eq!(show(&wb, cell), expected, "{cell}");
    }
    for (cell, arg) in [("J2", 0.0_f64), ("K2", 1.0), ("J3", 2.0), ("K3", 3.0)] {
        let (r, c) = at(cell);
        assert_eq!(wb.value_at(0, r, c), Value::Num(arg.cos()), "{cell}");
    }
    set(&mut wb, "A2", "16");
    assert_eq!(show(&wb, "F2"), "4");
    assert_eq!(show(&wb, "N2"), "16");
    let reopened = ods::load(&ods::save(&wb)).unwrap();
    assert_eq!(reopened.differing, 0);
    assert_eq!(show(&reopened.wb, "F2"), "4");
    assert_eq!(show(&reopened.wb, "P6"), "#DIV/0!");
}

// Wayfinder documentation pp. 392, 445, 452. Style, formula and value have separate lifetimes.
#[test]
fn format_cells_is_atomic_and_survives_ods_patch() {
    let mut wb = Workbook::new();
    set(&mut wb, "A1", "=6*7");
    let area = Area { sheet: 0, r1: 0, r2: 1, c1: 0, c2: 0 };
    let edit = "0,0\0hf_1\n<style:style style:name=\"hf_1\" style:family=\"table-cell\"/>";
    assert!(wb.format_cells(area, "0,1").is_err());
    assert_eq!(wb.format_cells(area, edit).unwrap(), 2);
    assert!(is_formula(&wb, "A1"));
    assert_eq!(show(&wb, "A1"), "42");
    wb.undo().unwrap();
    assert_eq!(wb.style_origin(0, 0, 0), None);
    wb.redo().unwrap();
    let bytes = ods::save(&wb);
    let xml = String::from_utf8(zip::Zip::open(&bytes).unwrap().read("content.xml", 100000).unwrap().unwrap()).unwrap();
    assert_eq!(xml.matches("table:style-name=\"hf_1\"").count(), 2);
    let original = ods::Original { package: bytes.clone(), sheets: 1 };
    let mut book = ods::load(&bytes).unwrap().wb;
    book.format_cells(area, &edit.replace("hf_1", "hf_2")).unwrap();
    let patch = ods::save_patched(&mut book, &original).unwrap();
    let xml = String::from_utf8(zip::Zip::open(&patch).unwrap().read("content.xml", 100000).unwrap().unwrap()).unwrap();
    assert_eq!(xml.matches("table:style-name=\"hf_2\"").count(), 2);
    assert!(is_formula(&ods::load(&patch).unwrap().wb, "A1"));
    book.sheets[0].protected = true;
    assert!(book.format_cells(area, edit).is_err());
}

#[test]
fn percentages_and_money_use_typed_ods_values() {
    let mut wb = Workbook::new();
    set(&mut wb, "A1", "0.125");
    set(&mut wb, "B1", "=A1*2");
    let area = Area { sheet: 0, r1: 0, r2: 0, c1: 0, c2: 1 };
    let edit = concat!("0,1\0hf_1\n<number:percentage-style style:name=\"p\"/>",
        "<style:style style:name=\"hf_1\" style:family=\"table-cell\" style:data-style-name=\"p\"/>",
        "\0hf_2\n<number:currency-style style:name=\"c\"><number:currency-symbol>£</number:currency-symbol></number:currency-style>",
        "<style:style style:name=\"hf_2\" style:family=\"table-cell\" style:data-style-name=\"c\"/>");
    let original = ods::Original { package: ods::save(&wb), sheets: 1 };
    wb.format_cells(area, edit).unwrap();
    for bytes in [ods::save(&wb), ods::save_patched(&mut wb, &original).unwrap()] {
        let xml = String::from_utf8(zip::Zip::open(&bytes).unwrap().read("content.xml", 100000).unwrap().unwrap()).unwrap();
        assert!(xml.contains("office:value-type=\"percentage\" office:value=\"0.125\""));
        assert!(xml.contains("office:currency=\"GBP\" office:value-type=\"currency\" office:value=\"0.25\""));
        assert!(is_formula(&ods::load(&bytes).unwrap().wb, "B1"));
    }
}

// Wayfinder documentation pp. 445, 452, 1017. Conditional targets are named styles.
#[test]
fn conditional_targets_are_shared_and_undoable() {
    let mut book = Workbook::new();
    set(&mut book, "A1", "5");
    let original = ods::Original { package: ods::save(&book), sheets: 1 };
    let area = Area { sheet: 0, r1: 0, r2: 1, c1: 0, c2: 0 };
    let edit = concat!("0,0\0hf_1\n<style:style style:name=\"hf_1\" style:family=\"table-cell\">",
        "<style:map style:condition=\"cell-content()&gt;0\" style:apply-style-name=\"Good\"/>",
        "</style:style>\x1f<style:style style:name=\"Good\" style:family=\"table-cell\"/>");
    book.format_cells(area, edit).unwrap();
    for bytes in [ods::save(&book), ods::save_patched(&mut book, &original).unwrap()] {
        let package = zip::Zip::open(&bytes).unwrap();
        let content = String::from_utf8(package.read("content.xml", 100000).unwrap().unwrap()).unwrap();
        let styles = String::from_utf8(package.read("styles.xml", 100000).unwrap().unwrap()).unwrap();
        assert_eq!(styles.matches("style:name=\"Good\"").count(), 1);
        assert!(content.contains("style:apply-style-name=\"Good\""));
        assert!(!content.contains("style:name=\"Good\""));
        assert!(!content.contains('\x1f'));
    }
    book.undo().unwrap();
    let bytes = ods::save(&book);
    let xml = zip::Zip::open(&bytes).unwrap().read("styles.xml", 100000).unwrap().unwrap();
    assert!(!String::from_utf8(xml).unwrap().contains("Good"));
}

// Wayfinder pp. 157–158, E0327/E0333/E0334/E0336. One preview, one insertion.
#[test]
fn wizard_preview_and_insert_share_orientation_order_and_elements() {
    let mut book = Workbook::new();
    let area = Area { sheet: 0, r1: 0, c1: 0, r2: 2, c2: 3 };
    let input = ["Sales", "Quarter", "Amount", "rtlvgdf", "2,1", "1.5"].join("\0");
    let links = ["Sheet1.B1:.D1", "Sheet1.A3", "Sheet1.B3:.D3", "", "Sheet1.B4:.D4"];
    let linked = format!("{input}\0{}", links.join("\0"));
    let custom = ods::preview_chart(&book, area, 1, &linked).unwrap();
    assert!(custom.contains("Sheet1.B4:.D4"));
    assert_eq!(custom.matches("chart:label-cell-address").count(), 1);
    assert!(ods::preview_chart(&book, area, 1, &linked.replace(".D4", ".C4")).is_err());
    let xml = ods::preview_chart(&book, area, 1, &input).unwrap();
    assert!(xml.contains("chart:series-source=\"rows\""));
    assert!(xml.find("Sheet1.B3:.D3").unwrap() < xml.find("Sheet1.B2:.D2").unwrap());
    assert!(xml.contains("chart:label-cell-address=\"Sheet1.A3\""));
    for tag in ["chart:legend", "chart:grid", "chart:regression-curve", "chart:error-indicator", "chart:data-label-number"] {
        assert!(xml.contains(tag), "{tag}");
    }
    assert!(book.undo().is_none());
    assert!(ods::insert_chart(None, &mut book, area, 1, &["Bad", "", "", "rtl", "1,1", "0"].join("\0")).is_err());
    assert!(book.undo().is_none());
    ods::insert_chart(None, &mut book, area, 1, &input).unwrap();
    let package = ods::save(&book);
    let saved = zip::Zip::open(&package).unwrap().read("HartChart1/content.xml", 100000).unwrap().unwrap();
    assert_eq!(xml.as_bytes(), saved);
    book.undo().unwrap();
    assert!(zip::Zip::open(&ods::save(&book)).unwrap().read("HartChart1/content.xml", 100000).unwrap().is_none());
    book.redo().unwrap();
    let single = Area { r2: 2, c2: 0, ..area };
    let plain = ods::preview_chart(&book, single, 0, &["", "", "", "", "0", "0"].join("\0")).unwrap();
    assert!(plain.contains("Sheet1.A1:.A3"));
    assert!(!plain.contains("chart:categories") && !plain.contains("chart:label-cell-address") && !plain.contains("chart:legend"));
}

// Input window and automatic formulas, Wayfinder documentation pp. 212 and 270.
#[test]
fn automatic_sum_suggests_adjacent_cells_without_mutating_the_book() {
    let mut book = Workbook::new();
    for (cell, text) in [("A1","Cost"),("A2","7"),("A3","=A2*2"),("B2","5")] {
        set(&mut book, cell, text);
    }
    let below = Area { sheet:0, r1:3, r2:3, c1:0, c2:0 };
    for a in [below, Area {r1:1,..below}, Area {r1:1,r2:2,..below}] {
        assert_eq!(book.sum_proposal(a).unwrap(), (3,0,"=SUM(A2:A3)".into()));
    }
    let across = Area { sheet:0, r1:1, r2:1, c1:0, c2:1 };
    assert_eq!(book.sum_proposal(across).unwrap(), (1,2,"=SUM(A2:B2)".into()));
    assert_eq!(show(&book, "A4"), "");
    book.undo().unwrap();
    assert_eq!(show(&book, "B2"), "");
    set(&mut book, "A4", "keep");
    assert!(book.sum_proposal(Area {r1:1,r2:2,..below}).is_err());
    assert_eq!(show(&book, "A4"), "keep");
    book.sheets[0].protected = true;
    assert!(book.sum_proposal(across).is_err());
}

#[test]
fn automatic_sum_keeps_filtered_rows_out_of_the_result() {
    let mut book = Workbook::new();
    set(&mut book, "A1", "10");
    set(&mut book, "A2", "20");
    book.set_grid_filter(0, 0, vec![true, false]).unwrap();
    let (_, _, text) = book.sum_proposal(Area { sheet:0, r1:0, r2:1, c1:0, c2:0 }).unwrap();
    assert_eq!(text, "=SUBTOTAL(9;A1:A2)");
    set(&mut book, "A3", &text);
    assert_eq!(show(&book, "A3"), "10");
}

// Wayfinder documentation pp. 11 and 212. The specification (pp. 13 and
// 33) distinguishes search, writeback and restoration.
#[test]
fn goal_seek_trials_preserve_input_history_and_dependants() {
    let mut wb = Workbook::new();
    let a = Area {sheet:0, r1:0, r2:0, c1:0, c2:0};
    let b = Area {c1:1,c2:1,..a};
    set(&mut wb,"A1","3");
    set(&mut wb,"A2","=A1*2");
    set(&mut wb,"B1","=A2+5");
    set(&mut wb,"C1","redo");
    wb.undo().unwrap();
    let before = (wb.history(), ods::save(&wb));
    let (x,y) = wb.goal_seek(b,a,25.0).unwrap();
    assert_eq!((x, y), (10.0, 25.0));
    assert_eq!(before, (wb.history(), ods::save(&wb)));
    assert_eq!(show(&wb,"B1"),"11");
    assert!(wb.goal_seek(a,b,25.0).is_err());
    assert!(wb.goal_seek(b,b,25.0).is_err());
    assert!(wb.goal_seek(b,a,f64::NAN).is_err());
    wb.sheets[0].protected=true;
    assert!(wb.goal_seek(b,a,25.0).is_err());
}

#[test]
fn goal_seek_checks_the_actual_residual_and_rejects_volatile_results() {
    let mut wb = Workbook::new();
    let a = Area {sheet:0, r1:0, r2:0, c1:0, c2:0};
    let b = Area {c1:1,c2:1,..a};
    set(&mut wb,"A1","2");
    set(&mut wb,"B1","=A1^2");
    let (x,y) = wb.goal_seek(b,a,81.0).unwrap();
    assert_eq!((x, y), (9.0, 81.0));
    let (root, _) = wb.goal_seek(b,a,2.0).unwrap();
    assert!((root - 2.0_f64.sqrt()).abs() < 1e-8);
    assert!(wb.goal_seek(b,a,-1.0).is_err());
    set(&mut wb,"B1","=IF(A1>3;9;0)");
    assert!(wb.goal_seek(b,a,4.0).is_err());
    set(&mut wb,"C1","=RAND()");
    set(&mut wb,"B1","=C1+A1");
    assert!(wb.goal_seek(b,a,10.0).is_err());
    assert_eq!(show(&wb,"A1"),"2");
}

// Specification p. 12. A failed batch must not leave a prefix of the edits.
#[test]
fn find_and_replace_are_ordered_scoped_and_one_undo() {
    let mut wb=Workbook::new();
    for (cell,value) in [("B1","Blue"),("A2","Blue blue"),("C3","Blue"),("B2","=LEN(A2)")] {
        set(&mut wb,cell,value);
    }
    let area=Area {sheet:0,r1:0,c1:0,r2:1,c2:1};
    assert_eq!(wb.find_cells(area,"blue",0).unwrap(),[(0,1),(1,0)]);
    assert_eq!(wb.find_cells(area,"blue",1).unwrap(),[(1,0)]);
    assert_eq!(wb.find_cells(area,"blue",2).unwrap(),[(0,1)]);
    assert_eq!(wb.find_cells(area,"len",0).unwrap(),[(1,1)]);
    assert_eq!(wb.replace_text(area,"blue","=1+1",0).unwrap(),2);
    assert_eq!(show(&wb,"B1"),"=1+1");
    assert!(!is_formula(&wb,"B1"));
    assert_eq!(show(&wb,"A2"),"=1+1 =1+1");
    assert_eq!(show(&wb,"B2"),"9");
    assert_eq!(show(&wb,"C3"),"Blue");
    wb.undo().unwrap();
    assert_eq!(show(&wb,"A2"),"Blue blue");
    assert_eq!(show(&wb,"B1"),"Blue");
    assert!(wb.replace_text(area,"blue",&"x".repeat(20000),0).is_err());
    assert_eq!(show(&wb,"B1"),"Blue");
    wb.sheets[0].protected=true;
    assert!(wb.replace_text(area,"blue","",0).is_err());
}

// Wayfinder specification p. 13. OpenFormula section 6.16.
#[test]
fn real_trigonometry_keeps_quadrants_and_array_shapes() {
    let mut wb = Workbook::new();
    for (expression,expected) in [
        ("=ACOT(-1)", std::f64::consts::PI*0.75), ("=SINH(ASINH(-2))", -2.0),
        ("=COSH(ACOSH(2))", 2.0), ("=ACOTH(COTH(-2))", -2.0),
        ("=ATANH(TANH(1))", 1.0), ("=COT(PI()/4)",1.0),
        ("=CSCH(1)*SINH(1)",1.0), ("=SECH(1)*COSH(1)",1.0), ("=SEC(1)*COS(1)",1.0),
    ] {
        set(&mut wb,"A1",expression);
        assert!(matches!(wb.value_at(0,0,0),Value::Num(v) if (v-expected).abs()<1e-12),"{expression}");
    }
    set(&mut wb,"A1","=CSCH(0)");
    assert_eq!(show(&wb,"A1"),"#NUM!");
    set(&mut wb,"A1","0");
    set(&mut wb,"A2","1");
    wb.fill_matrix(0,0,1,"=COSH(A1:A2)").unwrap();
    assert_eq!(show(&wb,"B1"),"1");
    assert!(matches!(wb.value_at(0,1,1),Value::Num(v) if (v-1.0_f64.cosh()).abs()<1e-12));
}

// Wayfinder specification p. 13 and OpenFormula 6.18.
#[test]
fn descriptive_statistics_interpolate_and_propagate_range_edits() {
    let mut wb = Workbook::new();
    for (cell, x) in [("A1","1"),("A2","2"),("A3","3"),("A4","4"),("A5","9")] {
        set(&mut wb,cell,x);
    }
    for (expr, expected) in [
        ("=PERCENTILE(A1:A4;0.25)",1.75), ("=PERCENTRANK(A1:A4;2.5)",0.5),
        ("=QUARTILE(A1:A4;3)",3.25), ("=TRIMMEAN(A1:A5;0.4)",3.0),
        ("=DEVSQ(A1:A4)",5.0), ("=AVEDEV(A1:A4)",1.0), ("=SKEW(A1:A4)",0.0),
        ("=KURT(A1:A4)",-1.2), ("=MODE(9;7;9;7)",7.0), ("=GEOMEAN(1;4)",2.0),
        ("=HARMEAN(1;2;4)",12.0/7.0), ("=STANDARDIZE(9;3;2)",3.0),
        ("=FISHERINV(FISHER(0.4))",0.4), ("=PHI(0)",0.3989422804014327)
    ] {
        set(&mut wb,"B1",expr);
        assert!(matches!(wb.value_at(0,0,1),Value::Num(v) if (v-expected).abs()<1e-10),"{expr}");
    }
    set(&mut wb,"B1","=PERCENTILE(A1:A4;0.5)");
    set(&mut wb,"A3","7");
    assert_eq!(show(&wb,"B1"),"3");
    set(&mut wb,"B2","=MODE(A1:A4)");
    assert_eq!(show(&wb,"B2"),"#VALUE!");
}

// Wayfinder pp. 572 and 816. Parsing the preview and importing must agree.
#[test]
fn delimited_import_respects_quotes_types_and_skipped_columns() {
    use calc_engine::delimited;
    let csv = "\u{feff}intro\r\nCode;Ignore;Price;Note;Raw\r\n0012;q;3.50;\"x;\"\"y\"\"\r\nz\";=2+3\r\n\"23\";v;5;;\r\n";
    assert!(delimited::preview(csv,';').unwrap().contains("\"rows\":4,\"cols\":5"));
    let mut book = delimited::import(csv,';',1,"n-nnn").unwrap();
    assert_eq!(show(&book,"A2"),"0012");
    assert_eq!(show(&book,"A3"),"23");
    assert_eq!(show(&book,"C2"),"x;\"y\"\nz");
    assert_eq!(show(&book,"D2"),"=2+3");
    assert!(!is_formula(&book,"D2"));
    set(&mut book,"B4","=SUM(B2:B3)");
    assert_eq!(show(&book,"B4"),"8.5");
    let copy=ods::load(&ods::save(&book)).unwrap().wb;
    assert_eq!(show(&copy,"C2"),"x;\"y\"\nz");
    assert!(!is_formula(&copy,"D2"));
    let tsv = delimited::import("12\t13\t99",'\t',0,"tn-").unwrap();
    assert!(matches!(tsv.cell(0,0,0),Some(Cell::Text(_))));
    assert!(matches!(tsv.cell(0,0,1),Some(Cell::Num(_, _))));
    assert!(tsv.cell(0,0,2).is_none());
}

#[test]
fn malformed_or_oversized_delimited_records_cannot_be_installed() {
    use calc_engine::delimited;
    for text in ["\"not closed", "\"q\"suffix", "bad\0text", &"a,".repeat(1025)] {
        assert!(delimited::preview(text,',').is_err());
        assert!(delimited::import(text,',',0,"").is_err());
    }
    assert!(delimited::import("1,2,3",',',0,"---").is_err());
}

// Wayfinder pp. 205, 265, 385 and 815. Preserve unrelated view and document properties.
#[test]
fn panes_can_be_added_repositioned_undone_and_removed_in_ods() {
    fn settings(bytes:&[u8]) -> String {
        let pkg=zip::Zip::open(bytes).unwrap();
        String::from_utf8(pkg.read("settings.xml",100000).unwrap().unwrap_or_default()).unwrap()
    }
    let mut wb = Workbook::new();
    set(&mut wb,"B2","=5+6");
    let original = ods::Original {package:ods::save(&wb), sheets:1};
    wb.freeze_panes(0,1,1).unwrap();
    let first=ods::save_patched(&mut wb,&original).unwrap();
    assert!(settings(&first).contains("VerticalSplitPosition\" config:type=\"int\">1<"));
    let manifest=zip::Zip::open(&first).unwrap().read("META-INF/manifest.xml",100000).unwrap().unwrap();
    assert!(String::from_utf8(manifest).unwrap().contains("settings.xml"));
    wb.undo().unwrap();
    assert!(settings(&ods::save(&wb)).is_empty());
    wb.redo().unwrap();
    let mut reopened=ods::load(&first).unwrap().wb;
    let saved=ods::Original {package:first,sheets:1};
    reopened.freeze_panes(0,2,0).unwrap();
    let changed=ods::save_patched(&mut reopened,&saved).unwrap();
    let xml=settings(&changed);
    assert_eq!(xml.matches("HorizontalSplitMode").count(),1);
    assert!(xml.contains("VerticalSplitPosition\" config:type=\"int\">2<"));
    reopened.freeze_panes(0,0,0).unwrap();
    let clear=ods::save_patched(&mut reopened,&saved).unwrap();
    assert!(settings(&clear).contains("VerticalSplitMode\" config:type=\"short\">0<"));
    assert!(is_formula(&ods::load(&clear).unwrap().wb,"B2"));
    assert!(wb.freeze_panes(0,1048576,0).is_err());
}

// Wayfinder documentation pp. 212 and 510. Changes to print ranges
// must survive save and follow the cells across structural edits.
#[test]
fn print_area_tracks_rows_and_can_be_cleared_after_reopen() {
    use calc_engine::workbook::LineOp;
    let mut wb=Workbook::new();
    set(&mut wb,"A1","Report");
    let area=Area {sheet:0,r1:0,c1:0,r2:2,c2:2};
    wb.set_print_area(0,Some(area)).unwrap();
    let save=ods::save(&wb);
    let read=|bytes:&[u8]| String::from_utf8(zip::Zip::open(bytes).unwrap().read("content.xml",100000).unwrap().unwrap()).unwrap();
    assert!(read(&save).contains(":.$C$3"));
    wb.edit_lines(LineOp {sheet:0,rows:true,at:1,n:1,insert:true}).unwrap();
    assert!(read(&ods::save(&wb)).contains(":.$C$4"));
    wb.undo().unwrap();
    assert!(read(&ods::save(&wb)).contains(":.$C$3"));
    let mut opened=ods::load(&save).unwrap().wb;
    let original=ods::Original {package:save,sheets:1};
    opened.set_print_area(0,None).unwrap();
    assert!(!read(&ods::save_patched(&mut opened,&original).unwrap()).contains("table:print-ranges"));
    opened.undo().unwrap();
    assert!(read(&ods::save_patched(&mut opened,&original).unwrap()).contains(":.$C$3"));
}

#[test]
fn combinations_and_permutations_observe_repetition_and_input_order() {
    let mut wb = Workbook::new();
    for (expr,expected) in [
        ("=COMBIN(52;5)","2598960"),("=COMBINA(5;2)","15"),
        ("=PERMUT(5;2)","20"),("=PERMUTATIONA(5;2)","25"),
        ("=COMBIN(2;4)","Err:502"),("=PERMUT(2;0)","1"),
        ("=COMBINA(2;3)","Err:502"),("=PERMUTATIONA(2;3)","Err:502"),
        ("=GCD(0;24;18)","6"),("=LCM(4;6;9)","36"),("=LCM(0;0)","0")
    ] {
        set(&mut wb,"A1",expr);
        assert_eq!(show(&wb,"A1"),expected,"{expr}");
    }
}

// Wayfinder pages 212 and 392. The edited ODS must contain a single anchor
// and covered cells, with no lost input when a request is rejected.
#[test]
fn merging_unmerging_and_reopening_keep_the_anchor_and_undo() {
    let mut wb=Workbook::new();
    set(&mut wb,"B2","=3*4");
    let region=Area {sheet:0,r1:1,c1:1,r2:2,c2:3};
    let before=ods::save(&wb);
    wb.merge_cells(region,true).unwrap();
    assert!(wb.merge_cells(region,true).is_err());
    wb.undo().unwrap();
    assert!(wb.merged_ranges(0).is_empty());
    wb.redo().unwrap();
    let original=ods::Original {package:before,sheets:1};
    for bytes in [ods::save(&wb),ods::save_patched(&mut wb,&original).unwrap()] {
        let xml=String::from_utf8(zip::Zip::open(&bytes).unwrap().read("content.xml",100000).unwrap().unwrap()).unwrap();
        assert!(xml.contains("table:covered-table-cell"));
        let mut loaded=ods::load(&bytes).unwrap().wb;
        assert_eq!(loaded.merged_ranges(0),[region]);
        loaded.merge_cells(region,false).unwrap();
        let clear=ods::save_patched(&mut loaded,&ods::Original {package:bytes,sheets:1}).unwrap();
        let book=ods::load(&clear).unwrap().wb;
        assert!(book.merged_ranges(0).is_empty());
        assert!(is_formula(&book,"B2"));
    }
    wb.merge_cells(region,false).unwrap();
    set(&mut wb,"D3","Keep");
    assert!(wb.merge_cells(region,true).is_err());
    assert_eq!(show(&wb,"D3"),"Keep");
    wb.sheets[0].protected=true;
    assert!(wb.merge_cells(region,true).is_err());
}

#[test]
fn insertion_follows_a_merge_without_unbounded_expansion() {
    use calc_engine::workbook::LineOp;
    let mut wb = Workbook::new();
    let a=Area {sheet:0,r1:0,c1:0,r2:1,c2:2};
    wb.merge_cells(a,true).unwrap();
    let insert=LineOp {sheet:0,rows:true,at:1,n:2,insert:true};
    wb.edit_lines(insert).unwrap();
    assert_eq!(wb.merged_ranges(0),[Area {r2:3,..a}]);
    assert!(wb.edit_lines(LineOp {n:50_000,..insert}).is_err());
    wb.undo().unwrap();
    assert_eq!(wb.merged_ranges(0),[a]);
    wb.undo().unwrap();
    assert!(wb.merged_ranges(0).is_empty());
}

// Wayfinder documentation pp. 445 and 452. Named styles are shared
// by references, and changing one must not duplicate its definition.
#[test]
fn cell_styles_update_once_and_survive_an_ods_patch() {
    let mut wb=Workbook::new();
    set(&mut wb,"A1","=6*7");
    let style=r##"<style:style style:name="HartCell_1" style:display-name="Total" style:family="table-cell"><style:text-properties xmlns:fo="urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0" fo:color="#226644"/></style:style>"##;
    wb.define_cell_style(0,"HartCell_1",style).unwrap();
    let area=Area {sheet:0,r1:0,c1:0,r2:1,c2:0};
    wb.format_cells(area,"0,0\0hf_1\n<style:style style:name=\"hf_1\" style:family=\"table-cell\" style:parent-style-name=\"HartCell_1\"/>").unwrap();
    let bytes=ods::save(&wb);
    let mut loaded=ods::load(&bytes).unwrap().wb;
    let original=ods::Original {package:bytes,sheets:1};
    loaded.define_cell_style(0,"HartCell_1",&style.replace("226644","003366")).unwrap();
    let saved=ods::save_patched(&mut loaded,&original).unwrap();
    let styles=String::from_utf8(zip::Zip::open(&saved).unwrap().read("styles.xml",100000).unwrap().unwrap()).unwrap();
    assert_eq!(styles.matches("HartCell_1").count(),1);
    assert!(styles.contains("003366") && !styles.contains("226644"));
    assert!(is_formula(&ods::load(&saved).unwrap().wb,"A1"));
    assert!(loaded.define_cell_style(0,"HartCell_1",&format!("{style}<extra/>")).is_err());
    loaded.undo().unwrap();
    let restored=ods::save_patched(&mut loaded,&original).unwrap();
    assert!(String::from_utf8(zip::Zip::open(&restored).unwrap().read("styles.xml",100000).unwrap().unwrap()).unwrap().contains("226644"));
}

// Wayfinder pp. 212 and 452. Rebinding updates live dependencies and the package.
#[test]
fn editing_a_named_range_updates_formulas_history_and_ods() {
    let mut wb=Workbook::new();
    let first=Area {sheet:0,r1:0,c1:0,r2:1,c2:0};
    let second=Area {r2:2,..first};
    set(&mut wb,"A1","5"); set(&mut wb,"A2","7"); set(&mut wb,"A3","10");
    set(&mut wb,"B1","=SUM(Orders)");
    assert_eq!(show(&wb,"B1"),"#NAME?");
    wb.set_range_name("Orders",Some(first)).unwrap();
    assert_eq!(show(&wb,"B1"),"12");
    let original=ods::Original { package:ods::save(&wb),sheets:1 };
    wb.set_range_name("ORDERS",Some(second)).unwrap();
    assert_eq!(show(&wb,"B1"),"22");
    set(&mut wb,"A3","16");
    assert_eq!(show(&wb,"B1"),"28");
    let saved=ods::save_patched(&mut wb,&original).unwrap();
    assert_eq!(ods::load(&saved).unwrap().wb.named("orders"),Some(second));
    wb.set_range_name("Orders",None).unwrap();
    assert_eq!(show(&wb,"B1"),"#NAME?");
    wb.undo().unwrap();
    assert_eq!(show(&wb,"B1"),"28");
    wb.redo().unwrap();
    assert!(wb.named("Orders").is_none());
    assert!(wb.set_range_name("B2",Some(second)).is_err());
    assert!(wb.set_range_name("SUM",Some(second)).is_err());
}

// The ODS tokens are sheet-qualified, while compiled references use stable indices.
#[test]
fn sheet_rename_keeps_ranges_literals_and_cross_sheet_formulas() {
    let mut wb=Workbook::new();
    wb.add_sheet("Totals").unwrap();
    set(&mut wb,"A1","17");
    wb.set_input(1,0,0,"=Sheet1.A1*3").unwrap();
    wb.set_input(1,1,0,"=\"[Sheet1.A1]\"").unwrap();
    let area=Area {sheet:0,r1:0,c1:0,r2:0,c2:0};
    wb.set_range_name("Revenue",Some(area)).unwrap();
    let original=ods::Original {package:ods::save(&wb), sheets:2};
    let mut loaded=ods::load(&original.package).unwrap().wb;
    assert!(loaded.rename_sheet(0,"totals").is_err());
    assert!(loaded.rename_sheet(0,"Bad/Name").is_err());
    loaded.rename_sheet(0,"O'Brien sales").unwrap();
    loaded.undo().unwrap();
    assert_eq!(loaded.sheets[0].name,"Sheet1");
    loaded.redo().unwrap();
    let copy=ods::save_patched(&mut loaded,&original).unwrap();
    let mut book=ods::load(&copy).unwrap().wb;
    assert_eq!(book.sheets[0].name,"O'Brien sales");
    assert_eq!(book.named("Revenue"),Some(area));
    assert_eq!(book.input_text(1,1,0),"=\"[Sheet1.A1]\"");
    set(&mut book,"A1","19");
    assert!(matches!(book.value_at(1,0,0),Value::Num(x) if x==57.0));
}

#[test]
fn newly_authored_range_validation_tracks_rename_and_undo() {
    let mut wb = Workbook::new();
    wb.add_sheet("Entry").unwrap();
    let target=Area {sheet:1,r1:0,c1:0,r2:0,c2:0};
    wb.set_validation(target,"cell-content-is-in-list([$Sheet1.$A$1:.$A$3])").unwrap();
    wb.rename_sheet(0,"Inputs 2").unwrap();
    let condition=|wb:&Workbook|wb.validations.values().next().unwrap().condition.clone();
    assert_eq!(condition(&wb),"cell-content-is-in-list([$'Inputs 2'.$A$1:.$A$3])");
    wb.undo().unwrap();
    assert!(condition(&wb).contains("Sheet1"));
    wb.redo().unwrap();
    assert!(condition(&wb).contains("Inputs 2"));
}

#[test]
fn chart_position_and_size_follow_undo_and_patch_saves() {
    let mut wb=Workbook::new();
    for (k,v) in [("A1","Region"),("B1","Sales"),("A2","North"),("B2","17")] {set(&mut wb,k,v);}
    ods::insert_chart(None,&mut wb,Area{sheet:0,r1:0,c1:0,r2:1,c2:1},0,"Sales").unwrap();
    let source=ods::save(&wb);
    let read=|bytes:&[u8],part:&str|zip::Zip::open(bytes).unwrap().read(part,100000).unwrap().unwrap();
    assert!(wb.place_frame(0,"HartChart1",[0,0,0,5000]).is_err());
    wb.place_frame(0,"./HartChart1",[2500,4000,11250,7000]).unwrap();
    let moved=ods::save(&wb);
    assert!(String::from_utf8(read(&moved,"content.xml")).unwrap().contains("svg:width=\"112.5mm\""));
    assert_eq!(read(&source,"HartChart1/content.xml"),read(&moved,"HartChart1/content.xml"));
    wb.undo().unwrap();
    assert_eq!(read(&ods::save(&wb),"content.xml"),read(&source,"content.xml"));
    let mut existing=ods::load(&source).unwrap().wb;
    existing.place_frame(0,"HartChart1",[2000,3000,15000,8000]).unwrap();
    let saved=ods::save_patched(&mut existing,&ods::Original{package:source,sheets:1}).unwrap();
    assert!(String::from_utf8(read(&saved,"content.xml")).unwrap().contains("svg:y=\"30mm\""));
}

#[test]
fn worksheet_lines_need_length_and_export_ordered_endpoints() {
    use calc_engine::workbook::PageShape;
    let mut wb=Workbook::new();
    let mut line=PageShape{sheet:0,kind:2,geometry:[100,200,0,0],fill:0,stroke:0x0033ff,thickness:70,title:"Line".into()};
    assert!(wb.page_shape(0,line.clone()).is_err());
    line.geometry[2]=1000;
    wb.page_shape(0,line.clone()).unwrap();
    line.kind=3;
    line.geometry[3]=700;
    wb.page_shape(0,line.clone()).unwrap();
    line.thickness=0;
    assert!(wb.page_shape(0,line).is_err());
    let doc=ods::try_save(&wb).unwrap();
    let xml=String::from_utf8(zip::Zip::open(&doc).unwrap().read("content.xml",300000).unwrap().unwrap()).unwrap();
    assert_eq!(xml.matches("<draw:line ").count(),2);
    assert!(xml.contains("svg:x1=\"1mm\" svg:y1=\"9mm\" svg:x2=\"11mm\" svg:y2=\"2mm\""));
    wb.undo().unwrap();
    assert_eq!(wb.page_shapes.len(),1);
}

#[test]
fn removing_a_named_shape_preserves_the_move_underneath_and_revives_on_undo() {
    let make=|attrs:&str|{
        let xml=sheet_xml(&format!(r##"<table:shapes><draw:rect draw:name="Safe" {attrs} svg:x="1mm" svg:y="1mm" svg:width="10mm" svg:height="10mm"><svg:title>First</svg:title></draw:rect><draw:ellipse draw:name="Other" svg:x="12mm" svg:y="1mm" svg:width="10mm" svg:height="12mm"/></table:shapes><table:table-row><table:table-cell/></table:table-row>"##));
        ods::Original{package:package(&xml),sheets:1}
    };
    let original=make("");
    let mut wb=ods::load(&original.package).unwrap().wb;
    assert!(wb.remove_page_shape(0,0,"Safe",Some(&make("draw:id=\"ref1\""))).is_err());
    assert!(wb.remove_page_shape(0,0,"Safe",Some(&make("draw:protected=\"true\""))).is_err());
    let xml=|book:&mut Workbook|{
        let file=ods::save_patched(book,&original).unwrap();
        String::from_utf8(zip::Zip::open(&file).unwrap().read("content.xml",200000).unwrap().unwrap()).unwrap()
    };
    wb.move_page_shape(0,"Safe",[200,300,500,700],&original).unwrap();
    wb.remove_page_shape(0,0,"Safe",Some(&original)).unwrap();
    let saved=xml(&mut wb);
    assert!(saved.contains("Other") && !saved.contains("<draw:rect") && !saved.contains("First"));
    assert!(wb.move_page_shape(0,"Safe",[200,300,500,700],&original).is_err());
    wb.undo().unwrap();
    assert!(xml(&mut wb).contains("svg:height=\"7mm\""));
    wb.redo().unwrap();
    assert_eq!(saved,xml(&mut wb));
}

#[test]
fn saved_shape_geometry_requires_a_unique_unprotected_target_and_preserves_children() {
    let make=|extra:&str,repeat:bool|{
        let frame=format!(r##"<draw:rect draw:name="Area" {extra} svg:x="1mm" svg:y="1mm" svg:width="10mm" svg:height="10mm"><svg:title>Keep this</svg:title><text:p>Original text</text:p></draw:rect>"##);
        let body=format!("<table:shapes>{frame}{}</table:shapes><table:table-row><table:table-cell/></table:table-row>",if repeat{&frame}else{""});
        ods::Original{package:package(&sheet_xml(&body)),sheets:1}
    };
    let original=make("",false);
    let mut wb=ods::load(&original.package).unwrap().wb;
    let rect=[400,500,1200,1500];
    for rejected in [make("",true),make("draw:protected=\"true\"",false),make("draw:transform=\"rotate(1)\"",false)] {
        assert!(wb.move_page_shape(0,"Area",rect,&rejected).is_err());
    }
    wb.move_page_shape(0,"Area",rect,&original).unwrap();
    let inspect=|wb:&mut Workbook|{
        let bytes=ods::save_patched(wb,&original).unwrap();
        let z=zip::Zip::open(&bytes).unwrap();
        let doc=String::from_utf8(z.read("content.xml",300000).unwrap().unwrap()).unwrap();
        assert!(doc.contains("<text:p>Original text</text:p>") && doc.contains("Keep this"));
        doc
    };
    assert!(inspect(&mut wb).contains("svg:width=\"12mm\""));
    wb.undo().unwrap();
    assert!(inspect(&mut wb).contains("svg:width=\"10mm\""));
    wb.redo().unwrap();
    assert!(inspect(&mut wb).contains("svg:height=\"15mm\""));
}

#[test]
fn page_shapes_survive_reopen_and_do_not_rewrite_the_cell_grid() {
    use calc_engine::workbook::PageShape;
    let mut wb=Workbook::new();
    set(&mut wb,"A1","=6*7");
    let original=ods::Original{package:ods::try_save(&wb).unwrap(),sheets:1};
    let mut shape=PageShape{sheet:0,kind:0,geometry:[100,200,3000,1600],fill:0xabc123,stroke:0x112233,thickness:50,title:"Start & end".to_string()};
    wb.page_shape(0,shape.clone()).unwrap();
    shape.kind=1;
    shape.geometry[0]=4000;
    wb.page_shape(0,shape.clone()).unwrap();
    shape.geometry[2]=0;
    assert!(wb.page_shape(0,shape).is_err());
    wb.undo().unwrap();
    assert_eq!(wb.page_shapes.len(),1);
    wb.redo().unwrap();
    for bytes in [ods::try_save(&wb).unwrap(),ods::save_patched(&mut wb,&original).unwrap()] {
        let z=zip::Zip::open(&bytes).unwrap();
        let s=String::from_utf8(z.read("content.xml",300000).unwrap().unwrap()).unwrap();
        assert_eq!(s.matches("<draw:rect ").count(),1);
        assert_eq!(s.matches("<draw:ellipse ").count(),1);
        assert!(s.contains("Start &amp; end") && s.contains("#abc123"));
        let mut back=ods::load(&bytes).unwrap().wb;
        assert_eq!(show(&back,"A1"),"42");
        let again=ods::save_patched(&mut back,&ods::Original{package:bytes,sheets:1}).unwrap();
        let z=zip::Zip::open(&again).unwrap();
        let s=String::from_utf8(z.read("content.xml",300000).unwrap().unwrap()).unwrap();
        assert_eq!(s.matches("<draw:rect ").count(),1);
        assert_eq!(s.matches("<draw:ellipse ").count(),1);
    }
}

#[test]
fn crop_keeps_colour_settings_and_bitmap_bytes_in_the_same_frame() {
    let mut wb=Workbook::new();
    let path="Pictures/HartImage1.png";
    let png=b"\x89PNG\r\n\x1a\nimage";
    wb.insert_picture(0,1,1,4000,2000,png,&[]).unwrap();
    assert!(wb.set_picture_crop(0,path,[0,0,0,100001],None).is_err());
    wb.set_picture_appearance(0,path,[0,0,0,0,0,100,1,23],None).unwrap();
    wb.set_picture_crop(0,path,[100,300,200,500],None).unwrap();
    let check=|data:&[u8]|{
        let z=zip::Zip::open(data).unwrap();
        assert_eq!(z.read(path,200).unwrap().unwrap(),png);
        let xml=String::from_utf8(z.read("content.xml",300000).unwrap().unwrap()).unwrap();
        assert!(xml.contains("draw:image-opacity=\"77%\""));
        xml
    };
    let file=ods::try_save(&wb).unwrap();
    assert!(check(&file).contains("fo:clip=\"rect(1mm, 3mm, 2mm, 5mm)\""));
    wb.undo().unwrap();
    assert!(!check(&ods::try_save(&wb).unwrap()).contains("fo:clip="));
    wb.redo().unwrap();
    let original=ods::Original{package:ods::try_save(&wb).unwrap(),sheets:1};
    let mut copy=ods::load(&original.package).unwrap().wb;
    copy.set_picture_crop(0,path,[0;4],Some(&original)).unwrap();
    assert!(check(&ods::save_patched(&mut copy,&original).unwrap()).contains("fo:clip=\"rect(0mm, 0mm, 0mm, 0mm)\""));
}

#[test]
fn picture_mode_and_transparency_are_separate_from_colour_and_image_bytes() {
    let mut wb=Workbook::new();
    let path="Pictures/HartImage1.png";
    let png=b"\x89PNG\r\n\x1a\nfirst";
    wb.insert_picture(0,0,0,2000,2000,png,&[]).unwrap();
    for (mode,transparency) in [(4,0),(-1,5),(0,101),(2,-1)] {
        assert!(wb.set_picture_appearance(0,path,[0,0,0,0,0,100,mode,transparency],None).is_err());
    }
    wb.set_picture_appearance(0,path,[0,0,0,0,0,100,1,23],None).unwrap();
    wb.set_picture_tone(0,path,[5,0,0,0,0,100],None).unwrap();
    let data=ods::try_save(&wb).unwrap();
    let z=zip::Zip::open(&data).unwrap();
    let xml=String::from_utf8(z.read("content.xml",300000).unwrap().unwrap()).unwrap();
    assert_eq!(z.read(path,100).unwrap().unwrap(),png);
    assert!(xml.contains("draw:image-opacity=\"77%\"") && xml.contains("draw:color-mode=\"greyscale\""));
    assert!(xml.contains("draw:luminance=\"5%\""));
    wb.undo().unwrap();
    wb.undo().unwrap();
    let restored=ods::try_save(&wb).unwrap();
    let z=zip::Zip::open(&restored).unwrap();
    assert!(!String::from_utf8(z.read("content.xml",300000).unwrap().unwrap()).unwrap().contains("draw:image-opacity"));
}

#[test]
fn picture_tones_keep_original_bytes_and_reuse_the_frame_on_reopen() {
    let mut wb=Workbook::new();
    let png=b"\x89PNG\r\n\x1a\nsource";
    let name="Pictures/HartImage1.png";
    wb.insert_described_picture(0,0,0,4000,2000,png,&[],"A","First").unwrap();
    wb.insert_described_picture(0,0,1,3000,2000,png,&[],"B","Second").unwrap();
    assert!(wb.set_picture_tone(0,name,[0,0,0,0,0,0],None).is_err());
    wb.set_picture_tone(0,name,[10,25,20,-15,30,140],None).unwrap();
    let first=ods::try_save(&wb).unwrap();
    let inspect=|data:&[u8]|{
        let z=zip::Zip::open(data).unwrap();
        assert_eq!(z.read(name,200).unwrap().unwrap(),png);
        let xml=String::from_utf8(z.read("content.xml",300000).unwrap().unwrap()).unwrap();
        assert_eq!(xml.matches("<draw:frame ").count(),2);
        assert!(xml.contains("First") && xml.contains("Second"));
        xml
    };
    let xml=inspect(&first);
    assert_eq!(xml.matches("draw:style-name=\"HartPictureTone").count(),1);
    assert!(xml.contains("draw:green=\"-15%\"") && xml.contains("draw:gamma=\"140%\""));
    wb.undo().unwrap();
    assert!(!inspect(&ods::try_save(&wb).unwrap()).contains("HartPictureTone"));
    wb.redo().unwrap();
    assert_eq!(inspect(&ods::try_save(&wb).unwrap()),xml);
    let mut back=ods::load(&first).unwrap().wb;
    let src=ods::Original{package:first,sheets:1};
    back.set_picture_tone(0,name,[15,0,0,0,0,100],Some(&src)).unwrap();
    let saved=ods::save_patched(&mut back,&src).unwrap();
    let xml=inspect(&saved);
    assert!(xml.contains("draw:luminance=\"15%\""));
    assert_eq!(xml.matches("draw:style-name=\"HartPictureTone").count(),1);
}

#[test]
fn filtering_an_embedded_picture_survives_undo_reopen_and_a_second_edit() {
    let mut wb=Workbook::new();
    let png=b"\x89PNG\r\n\x1a\nfirst";
    let second=b"\x89PNG\r\n\x1a\nsecond";
    let path="Pictures/HartImage1.png";
    wb.insert_described_picture(0,1,1,4000,2000,png,&[],"Signal","Alternative text").unwrap();
    wb.replace_picture(0,path,second,None).unwrap();
    assert_eq!(wb.pictures.values().next().unwrap().bytes.as_ref(),second);
    wb.undo().unwrap();
    let file=ods::save(&wb);
    let original=ods::Original{package:file,sheets:1};
    let mut book=ods::load(&original.package).unwrap().wb;
    assert!(book.replace_picture(0,"Pictures/../content.xml",second,Some(&original)).is_err());
    assert!(book.replace_picture(0,path,&[255,216,255],Some(&original)).is_err());
    book.replace_picture(0,path,second,Some(&original)).unwrap();
    let check=|book:&mut Workbook,expected:&[u8]|{
        let out=ods::save_patched(book,&original).unwrap();
        let z=zip::Zip::open(&out).unwrap();
        assert_eq!(z.read(path,100).unwrap().unwrap(),expected);
        let xml=String::from_utf8(z.read("content.xml",100000).unwrap().unwrap()).unwrap();
        assert!(xml.contains("Alternative text") && xml.contains("Signal"));
    };
    check(&mut book,second);
    book.undo().unwrap();
    check(&mut book,png);
    book.redo().unwrap();
    check(&mut book,second);
    book.replace_picture(0,path,png,Some(&original)).unwrap();
    check(&mut book,png);
}

#[test]
fn package_pictures_keep_their_anchor_and_undo_without_replacing_a_formula() {
    use calc_engine::workbook::LineOp;
    let mut wb=Workbook::new();
    set(&mut wb,"A1","=7*6");
    let original=ods::Original{package:ods::save(&wb),sheets:1};
    assert!(wb.insert_picture(0,0,0,2000,1500,b"bad",&[]).is_err());
    let bytes=b"\x89PNG\r\n\x1a\n";
    wb.insert_picture(0,0,0,2000,1500,bytes,&[]).unwrap();
    wb.edit_lines(LineOp{sheet:0,rows:true,at:0,n:1,insert:true}).unwrap();
    assert!(wb.pictures.contains_key(&1));
    wb.undo().unwrap();
    for file in [ods::save(&wb),ods::save_patched(&mut wb,&original).unwrap()] {
        let zip=zip::Zip::open(&file).unwrap();
        assert_eq!(zip.read("Pictures/HartImage1.png",100).unwrap().unwrap(),bytes);
        assert!(String::from_utf8(zip.read("content.xml",100000).unwrap().unwrap()).unwrap().contains("<draw:image"));
        assert!(is_formula(&ods::load(&file).unwrap().wb,"A1"));
    }
    wb.undo().unwrap();
    assert!(wb.pictures.is_empty());
    wb.redo().unwrap();
    assert_eq!(wb.pictures.len(),1);
}

#[test]
fn a_boolean_validation_formula_sees_the_candidate_and_relative_dependants() {
    let mut wb=Workbook::new();
    set(&mut wb,"A1","10");
    set(&mut wb,"A2","20");
    set(&mut wb,"B2","12");
    set(&mut wb,"C2","=B2*2");
    let target=Area{sheet:0,r1:1,r2:1,c1:1,c2:1};
    let history=wb.history();
    assert!(wb.validate_formula(target,"[.B1]>[.A1]",(0,1),"15",false).is_err());
    assert!(wb.validate_formula(target,"[.B1]>[.A1]",(0,1),"22",false).is_ok());
    assert!(wb.validate_formula(target,"[.C1]=44",(0,1),"22",false).is_ok());
    assert!(wb.validate_formula(target,"[.B1]>[.$A$1]",(0,1),"15",false).is_ok());
    assert_eq!(wb.history(),history);
    assert_eq!(show(&wb,"C2"),"24");
    assert!(wb.validate_formula(target,"RAND()",(0,1),"22",false).is_err());
}

#[test]
fn point_colours_keep_neighbouring_bars_and_survive_reopen() {
    let mut wb=Workbook::new();
    for (k,v) in [("A1","Region"),("B1","Value"),("A2","North"),("B2","8"),("A3","South"),("B3","7"),("A4","West"),("B4","14")] { set(&mut wb,k,v); }
    ods::insert_chart(None,&mut wb,Area{sheet:0,r1:0,c1:0,r2:3,c2:1},0,"Sales").unwrap();
    let read=|bytes:&[u8]|String::from_utf8(zip::Zip::open(bytes).unwrap().read("HartChart1/content.xml",100000).unwrap().unwrap()).unwrap();
    let original=read(&ods::save(&wb));
    assert!(ods::set_point_fill(None,&mut wb,0,"HartChart1",0,3,"#661122").is_err());
    assert!(ods::set_point_fill(None,&mut wb,0,"HartChart1",0,1,"<style>").is_err());
    ods::set_point_fill(None,&mut wb,0,"HartChart1",0,2,"#cc1122").unwrap();
    let data=ods::save(&wb);
    assert!(read(&data).contains("chart:style-name=\"HartSeries0\""));
    assert!(read(&data).contains("chart:repeated=\"2\""));
    wb.undo().unwrap();
    assert_eq!(read(&ods::save(&wb)),original);
    wb.redo().unwrap();
    assert_eq!(read(&ods::save(&wb)),read(&data));
    let mut wb=ods::load(&data).unwrap().wb;
    let source=ods::Original{package:data,sheets:1};
    ods::set_point_fill(Some(&source),&mut wb,0,"HartChart1",0,1,"#11aa33").unwrap();
    let update=read(&ods::save_patched(&mut wb,&source).unwrap());
    assert!(update.contains("HartFillcc1122") && update.contains("HartFill11aa33"));
    assert_eq!(update.matches("<chart:data-point").count(),3);
}

#[test]
fn constrained_integer_preview_is_exhaustive_and_does_not_change_the_workbook() {
    let mut wb=Workbook::new();
    for (a,v) in [("A1","1"),("B1","1"),("C1","=A1*5+B1*4"),("D1","=A1*3+B1*2")] {set(&mut wb,a,v);}
    let inputs=Area{sheet:0,r1:0,c1:0,r2:0,c2:1};
    let objective=Area{c1:2,c2:2,..inputs};
    let limit=Area{c1:3,c2:3,..inputs};
    let before=wb.history();
    assert_eq!(wb.solve_integers(objective,inputs,limit,0,4,11.0,0,false).unwrap(),(vec![1,4],21.0,11.0));
    assert_eq!(wb.solve_integers(objective,inputs,limit,0,4,6.0,1,true).unwrap().1,10.0);
    assert!(wb.solve_integers(objective,inputs,limit,0,4,-1.0,0,false).is_err());
    assert!(wb.solve_integers(objective,inputs,limit,-500,500,8.0,0,false).is_err());
    assert_eq!(wb.history(),before);
    assert_eq!(show(&wb,"C1"),"9");
    set(&mut wb,"D1","=RAND()");
    assert!(wb.solve_integers(objective,inputs,limit,0,4,8.0,0,false).is_err());
}

#[test]
fn engineering_radices_preserve_width_sign_and_invalid_input_errors() {
    let mut wb=Workbook::new();
    for (formula,expected) in [
        ("=BASE(45745;36)","ZAP"),("=DECIMAL(\"0xFA\";16)","250"),
        ("=DEC2BIN(-512)","1000000000"),("=HEX2DEC(\"FFFFFFFFFF\")","-1"),
        ("=BIN2HEX(\"1111111111\")","FFFFFFFFFF"),("=OCT2BIN(7;6)","000111"),
        ("=DEC2OCT(32;3)","040"),("=HEX2OCT(\"2A\")","52"),
    ] {
        set(&mut wb,"A1",formula);
        assert_eq!(show(&wb,"A1"),expected,"{formula}");
    }
}

#[test]
fn engineering_scalars_keep_sign_and_boundary_values() {
    let mut wb=Workbook::new();
    for (formula,expected) in [
        ("=FACTDOUBLE(0)","1"),("=FACTDOUBLE(9)","945"),
        ("=QUOTIENT(-17;4)","-4"),("=MROUND(-15;-10)","-20"),
        ("=MROUND(-5;2)","-6"),("=QUOTIENT(12;0)","Err:502"),
        ("=DELTA(3;3)","1"),("=GESTEP(-1)","0"),("=SQRTPI(0)","0")
    ] {
        set(&mut wb,"A1",formula);
        assert_eq!(show(&wb,"A1"),expected,"{formula}");
    }
}

#[test]
fn saved_scenarios_switch_recalculate_and_restore_the_active_flag() {
    let xml=r#"<office:document-content><office:body><office:spreadsheet>
        <table:table table:name="Budget"><table:table-row>
        <table:table-cell office:value-type="float" office:value="2"/>
        <table:table-cell table:formula="of:=[.A1]*3" office:value-type="float" office:value="6"/>
        </table:table-row></table:table>
        <table:table table:name="Low"><table:scenario table:is-active="true" table:scenario-ranges="Low.A1" table:copy-back="true"/>
        <table:table-row><table:table-cell office:value-type="float" office:value="2"/></table:table-row></table:table>
        <table:table table:name="High"><table:scenario table:is-active="false" table:scenario-ranges="High.A1" table:copy-back="false"/>
        <table:table-row><table:table-cell office:value-type="float" office:value="7"/></table:table-row></table:table>
        </office:spreadsheet></office:body></office:document-content>"#;
    let data=package(xml);
    let mut wb=ods::load(&data).unwrap().wb;
    set(&mut wb,"A1","4");
    assert!(wb.switch_scenario(1,2).is_err());
    wb.switch_scenario(0,2).unwrap();
    assert_eq!(show(&wb,"B1"),"21");
    wb.undo().unwrap();
    assert_eq!(show(&wb,"B1"),"12");
    wb.redo().unwrap();
    let out=ods::save_patched(&mut wb,&ods::Original{package:data,sheets:3}).unwrap();
    let mut saved=ods::load(&out).unwrap().wb;
    saved.switch_scenario(0,1).unwrap();
    assert_eq!(show(&saved,"B1"),"12");
    saved.switch_scenario(0,2).unwrap();
    assert_eq!(show(&saved,"B1"),"21");
}

#[test]
fn only_explicitly_unlocked_sheet_inputs_accept_edits() {
    let xml=r#"<office:document-content><office:automatic-styles>
        <style:style style:name="entry" style:family="table-cell"><style:table-cell-properties style:cell-protect="none"/></style:style>
        <style:style style:name="child" style:family="table-cell" style:parent-style-name="entry"/>
        <style:style style:name="locked" style:family="table-cell" style:parent-style-name="entry"><style:table-cell-properties style:cell-protect="protected"/></style:style>
        </office:automatic-styles><office:body><office:spreadsheet>
        <table:table table:name="Sheet1" table:protected="true">
        <table:table-column table:default-cell-style-name="entry"/>
        <table:table-row table:number-rows-repeated="3"><table:table-cell/>
        <table:table-cell table:style-name="child" table:number-columns-repeated="2"/>
        <table:table-cell table:style-name="locked"/></table:table-row>
        <table:table-row table:default-cell-style-name="locked"><table:table-cell/></table:table-row>
        </table:table></office:spreadsheet></office:body></office:document-content>"#;
    let data=package(xml);
    let mut wb=ods::load(&data).unwrap().wb;
    set(&mut wb,"A1","3");
    set(&mut wb,"C3","=A1+2");
    assert!(wb.set_input(0,2,3,"4").is_err());
    assert!(wb.set_input(0,3,0,"7").is_err());
    assert!(wb.rename_sheet(0,"Another").is_err());
    assert!(wb.clear_range(Area{sheet:0,r1:0,c1:0,r2:2,c2:3}).is_err());
    assert_eq!(show(&wb,"C3"),"5");
    let out=ods::save_patched(&mut wb,&ods::Original{package:data,sheets:1}).unwrap();
    let mut reopened=ods::load(&out).unwrap().wb;
    assert!(reopened.set_input(0,2,3,"4").is_err());
    set(&mut reopened,"A1","6");
    assert_eq!(show(&reopened,"C3"),"8");
}

#[test]
fn rejecting_a_formula_step_registers_live_dependencies_instead_of_its_cached_value() {
    let xml=sheet_xml(r#"<table:table-row><table:table-cell office:value-type="float" office:value="4"/>
        <table:table-cell office:value-type="float" office:value="20"/>
        <table:table-cell table:formula="of:=[.B1]+3" office:value-type="float" office:value="23"/></table:table-row>"#);
    let history=r#"<table:tracked-changes>
      <table:cell-content-change table:id="ct1"><table:cell-address table:table="0" table:row="0" table:column="1"/>
      <table:previous><table:change-track-table-cell table:cell-address="Data.B1" table:formula="of:=[.A1]*7" office:value-type="float" office:value="777"/></table:previous>
      </table:cell-content-change>
      <table:cell-content-change table:id="ct2"><table:cell-address table:table="0" table:row="0" table:column="1"/>
      <table:previous table:id="ct1"><table:change-track-table-cell table:cell-address="Data.B1" table:formula="of:=[.A1]*8" office:value-type="float" office:value="888"/></table:previous>
      </table:cell-content-change></table:tracked-changes>"#;
    let xml=xml.replace("<office:spreadsheet>",&format!("<office:spreadsheet>{history}"));
    let original=ods::Original{package:package(&xml),sheets:1};
    let mut wb=ods::load(&original.package).unwrap().wb;
    wb.rename_sheet(0,"New name").unwrap();
    assert!(wb.review_edit(1,false).is_err());
    assert!(ods::save_patched(&mut wb,&original).is_err());
    wb.undo().unwrap();
    wb.review_edit(1,false).unwrap();
    assert_eq!(wb.input_text(0,0,1),"=A1*8");
    assert_eq!(show(&wb,"C1"),"35");
    wb.undo().unwrap();
    assert_eq!(show(&wb,"C1"),"23");
    wb.redo().unwrap();
    set(&mut wb,"A1","5");
    assert_eq!(show(&wb,"C1"),"43");
    let saved=ods::save_patched(&mut wb,&original).unwrap();
    let mut back=ods::load(&saved).unwrap().wb;
    back.review_edit(0,false).unwrap();
    assert_eq!(show(&back,"C1"),"38");
    set(&mut back,"A1","6");
    assert_eq!(show(&back,"C1"),"45");
    for bad in [xml.replace("Data.B1","Data.B2"),xml.replace("Data.B1","Other.B1"),
        xml.replace("of:=[.A1]*7","of:=1+("),xml.replace("table:cell-address=\"Data.B1\"","table:number-matrix-rows-spanned=\"2\"")] {
        let mut invalid=ods::load(&package(&bad)).unwrap().wb;
        assert!(invalid.review_edit(1,false).is_err());
        assert_eq!(show(&invalid,"B1"),"20");
    }
}

#[test]
fn matching_decisions_are_atomic_even_if_one_target_has_an_unrecorded_edit() {
    let mut wb=Workbook::new();
    let stamp="2027-01-02T03:00:00";
    set(&mut wb,"A1","1");
    set(&mut wb,"B1","2");
    set(&mut wb,"C1","=A1+B1");
    wb.record_value(0,0,0,"4","Reviewer",stamp).unwrap();
    wb.record_value(0,0,0,"8","Reviewer",stamp).unwrap();
    wb.record_value(0,0,1,"6","Reviewer",stamp).unwrap();
    assert!(wb.review_edits(&[1,1],false).is_err());
    assert!(wb.review_edits(&[1,0],false).is_err());
    assert!(wb.review_edits(&[1,20],false).is_err());
    set(&mut wb,"B1","12");
    assert!(wb.review_edits(&[1,2],false).is_err());
    assert_eq!(show(&wb,"C1"),"20");
    wb.undo().unwrap();
    wb.review_edits(&[1,2],false).unwrap();
    assert_eq!(show(&wb,"C1"),"6");
    wb.undo().unwrap();
    assert_eq!(show(&wb,"C1"),"14");
    wb.redo().unwrap();
    assert_eq!(show(&wb,"C1"),"6");
    wb.review_edit(0,false).unwrap();
    assert_eq!(show(&wb,"C1"),"3");
    wb.undo().unwrap();
    wb.undo().unwrap();
    wb.review_edits(&[1,2],true).unwrap();
    assert!(wb.review_edit(0,false).is_err());
    assert_eq!(show(&wb,"C1"),"14");
    wb.undo().unwrap();
    wb.review_edits(&[1,2],false).unwrap();
    assert_eq!(show(&wb,"C1"),"6");
}

#[test]
fn review_comments_follow_their_own_record_and_survive_decisions() {
    let mut wb=Workbook::new();
    set(&mut wb,"A1","4");
    wb.record_value(0,0,0,"8","Witness","2027-01-02T03:00:00").unwrap();
    wb.set_change_comment(0,"Tax & cost\nSecond line").unwrap();
    let first=ods::try_save(&wb).unwrap();
    let content=|bytes:&[u8]|{
        let z=zip::Zip::open(bytes).unwrap();
        String::from_utf8(z.read("content.xml",1<<20).unwrap().unwrap()).unwrap()
    };
    assert!(content(&first).contains("Tax &amp; cost"));
    let original=ods::Original{package:first,sheets:1};
    let mut wb=ods::load(&original.package).unwrap().wb;
    assert!(wb.set_change_comment(0,&"x".repeat(4097)).is_err());
    wb.set_change_comment(0,"Keep <this>").unwrap();
    wb.undo().unwrap();
    let restored=content(&ods::save_patched(&mut wb,&original).unwrap());
    assert!(restored.contains("Second line"));
    wb.redo().unwrap();
    wb.review_edit(0,false).unwrap();
    assert_eq!(show(&wb,"A1"),"4");
    assert!(wb.set_change_comment(0,"Too late").is_err());
    let saved=content(&ods::save_patched(&mut wb,&original).unwrap());
    assert!(saved.contains("Keep &lt;this&gt;") && !saved.contains("Second line"));
    assert!(saved.contains("Witness") && saved.contains("2027-01-02T03:00:00"));
    wb.undo().unwrap();
    wb.set_change_comment(0,"").unwrap();
    let cleared=content(&ods::save_patched(&mut wb,&original).unwrap());
    assert!(!cleared.contains("Keep &lt;this") && !cleared.contains("Second line"));
    assert!(cleared.contains("Witness"));
}

#[test]
fn rejecting_chains_restores_first_formula_and_does_not_touch_unselected_cells() {
    let mut wb=Workbook::new();
    let stamp="2027-01-02T05:40:00";
    set(&mut wb,"A1","4");
    set(&mut wb,"B1","=A1*2");
    set(&mut wb,"C1","=B1+1");
    for (col,value) in [(1,"=A1*4"),(1,"7"),(0,"5")] {
        wb.record_value(0,0,col,value,"Sample",stamp).unwrap();
    }
    assert!(wb.reject_chains(&[1,0]).is_err());
    assert_eq!(show(&wb,"C1"),"8");
    wb.reject_chains(&[1]).unwrap();
    assert_eq!(show(&wb,"C1"),"11");
    assert!(wb.review_edit(0,false).is_err());
    wb.undo().unwrap();
    assert_eq!(show(&wb,"C1"),"8");
    wb.redo().unwrap();
    assert_eq!(show(&wb,"C1"),"11");
    wb.review_edit(2,false).unwrap();
    assert_eq!(show(&wb,"C1"),"9");
}

#[test]
fn manual_review_link_recalculates_a_previous_formula_off_sheet() {
    let mut wb=Workbook::new();
    let stamp="2027-01-02T05:22:00";
    set(&mut wb,"A1","4");
    set(&mut wb,"B1","6");
    set(&mut wb,"C1","=B1+1");
    wb.record_value(0,0,1,"=A1*3","First",stamp).unwrap();
    set(&mut wb,"B1","=A1*5");
    set(&mut wb,"A1","7");
    wb.record_link(0,"Second",stamp).unwrap();
    assert_eq!(show(&wb,"C1"),"36");
    wb.undo().unwrap();
    assert_eq!(show(&wb,"C1"),"36");
    assert!(ods::try_save(&wb).is_err());
    wb.redo().unwrap();
    let mut back=ods::load(&ods::try_save(&wb).unwrap()).unwrap().wb;
    back.review_edit(1,false).unwrap();
    assert_eq!(show(&back,"C1"),"22");
    back.review_edit(0,false).unwrap();
    assert_eq!(show(&back,"C1"),"7");
    let mut volatile=Workbook::new();
    volatile.record_value(0,0,0,"=RAND()","First",stamp).unwrap();
    set(&mut volatile,"A1","8");
    assert!(volatile.record_link(0,"Second",stamp).is_err());
    assert_eq!(show(&volatile,"A1"),"8");
}

#[test]
fn recorded_entry_requires_valid_input_and_exact_confirmation() {
    calc_engine::wb_new();
    let rule="cell-content-is-whole-number() and cell-content-is-between(1,10)";
    assert!(unsafe{calc_engine::wb_validation(0,0,0,0,0,rule.as_ptr(),rule.len())}>=0);
    let check=|reply:&str,value:&str|{
        let p=format!("{reply}\0Author\x002027-01-02T05:10:00\0{value}");
        unsafe{calc_engine::wb_record_checked(0,0,0,p.as_ptr(),p.len())}
    };
    assert!(check("","12")<0);
    assert!(check("[]","12")<0);
    assert_eq!(check("","5"),0);
    assert!(check("[true]","5")<0);
    assert!(check("[]","5")>=0);
}

#[test]
fn recorded_special_uses_only_touched_cells_and_rechecks_the_approved_projection() {
    let mut wb=Workbook::new();
    let stamp="2027-01-02T05:00:00";
    set(&mut wb,"A1","3");
    set(&mut wb,"A3","7");
    set(&mut wb,"C1","10");
    set(&mut wb,"D1","5");
    set(&mut wb,"E1","20");
    set(&mut wb,"F1","=SUM(C1:E1)");
    let src=Area{sheet:0,r1:0,r2:2,c1:0,c2:0};
    let at=(0,0,2);
    let (_,preview)=wb.special_preview(src,at,0,2,true,true,"").unwrap();
    assert!(wb.record_special(src,at,0,2,true,true,"",Some("bad"),"A",stamp).is_err());
    assert_eq!(show(&wb,"F1"),"35");
    wb.record_special(src,at,0,2,true,true,"",Some(&preview),"A",stamp).unwrap();
    assert_eq!(show(&wb,"F1"),"45");
    assert_eq!(show(&wb,"D1"),"5");
    assert!(wb.review_edit(2,true).is_err());
    wb.undo().unwrap();
    assert_eq!(show(&wb,"F1"),"35");
    wb.redo().unwrap();
    let mut back=ods::load(&ods::try_save(&wb).unwrap()).unwrap().wb;
    back.review_edits(&[0,1],false).unwrap();
    assert_eq!(show(&back,"F1"),"35");
}

#[test]
fn recorded_copy_translates_relative_references_and_restores_old_dependencies() {
    let mut wb=Workbook::new();
    let stamp="2027-01-02T05:00:00";
    set(&mut wb,"A1","4");
    set(&mut wb,"B1","=A1*7");
    set(&mut wb,"A2","5");
    set(&mut wb,"B2","=A2+1");
    set(&mut wb,"A3","8");
    set(&mut wb,"C1","=B2+B3");
    let src=Area{sheet:0,r1:0,r2:0,c1:1,c2:1};
    let dst=Area{r1:1,r2:2,..src};
    wb.record_copy(src,dst,None,"Reviewer",stamp).unwrap();
    assert_eq!(wb.input_text(0,1,1),"=A2*7");
    assert_eq!(show(&wb,"C1"),"91");
    wb.undo().unwrap();
    assert_eq!(show(&wb,"C1"),"6");
    assert!(wb.review_edit(0,true).is_err());
    wb.redo().unwrap();
    assert_eq!(show(&wb,"C1"),"91");
    let mut back=ods::load(&ods::try_save(&wb).unwrap()).unwrap().wb;
    back.review_edits(&[0,1],false).unwrap();
    assert_eq!(show(&back,"C1"),"6");
    set(&mut back,"A2","12");
    assert_eq!(show(&back,"C1"),"13");
    assert!(wb.record_copy(src,Area{r2:10_001,..dst},None,"Reviewer",stamp).is_err());
    assert_eq!(show(&wb,"C1"),"91");
}

#[test]
fn recorded_copy_uses_original_rows_for_masked_sources_and_overlaps() {
    let mut wb=Workbook::new();
    let stamp="2027-01-02T05:00:00";
    for i in 1..=4 {set(&mut wb,&format!("A{i}"),&i.to_string());}
    let src=Area{sheet:0,r1:0,r2:2,c1:0,c2:0};
    let dst=Area{r1:1,r2:2,..src};
    wb.record_copy(src,dst,Some("101"),"Tester",stamp).unwrap();
    assert_eq!(show(&wb,"A2"),"1");
    assert_eq!(show(&wb,"A3"),"3");
    assert!(wb.review_edit(1,false).is_err());
    wb.undo().unwrap();
    assert_eq!(show(&wb,"A2"),"2");
    wb.record_copy(src,Area{r1:1,r2:3,..src},None,"Tester",stamp).unwrap();
    assert_eq!(show(&wb,"A4"),"3");
    wb.undo().unwrap();
    assert_eq!(show(&wb,"A4"),"4");
}

#[test]
fn recorded_clear_uses_only_occupied_cells_and_restores_references() {
    let mut wb=Workbook::new();
    let stamp="2027-01-02T05:00:00";
    set(&mut wb,"A1","4");
    set(&mut wb,"A3","=A1*7");
    set(&mut wb,"B1","=A3+1");
    let scope=Area{sheet:0,r1:0,r2:100_000,c1:0,c2:0};
    wb.record_clear(scope,"Morgan",stamp).unwrap();
    assert_eq!(show(&wb,"B1"),"1");
    assert!(wb.review_edit(2,true).is_err());
    wb.undo().unwrap();
    assert_eq!(show(&wb,"B1"),"29");
    wb.redo().unwrap();
    assert_eq!(show(&wb,"B1"),"1");
    let mut back=ods::load(&ods::try_save(&wb).unwrap()).unwrap().wb;
    back.review_edits(&[0,1],false).unwrap();
    assert_eq!(show(&back,"B1"),"29");
    set(&mut back,"A1","6");
    assert_eq!(show(&back,"B1"),"43");
}

#[test]
fn record_pasted_cells_checks_the_whole_block_and_unwinds_history_as_one_step() {
    let stamp="2027-01-02T05:00:00";
    let mut wb=Workbook::new();
    set(&mut wb,"A1","4");
    set(&mut wb,"B1","=A1*7");
    set(&mut wb,"C1","=A1+B1");
    wb.record_value(0,0,0,"5","First",stamp).unwrap();
    assert!(wb.record_paste(0,0,0,None,"10\t=1+(","Next",stamp).is_err());
    assert_eq!(show(&wb,"C1"),"40");
    wb.record_paste(0,0,0,None,"6\t=A1*8\r\nText\t9\r\n","Next",stamp).unwrap();
    assert_eq!(show(&wb,"C1"),"54");
    assert_eq!(show(&wb,"A2"),"Text");
    wb.undo().unwrap();
    assert_eq!(show(&wb,"C1"),"40");
    assert_eq!(show(&wb,"A2"),"");
    assert!(wb.review_edit(1,false).is_err());
    wb.redo().unwrap();
    assert_eq!(show(&wb,"C1"),"54");
    let bytes=ods::try_save(&wb).unwrap();
    let mut saved=ods::load(&bytes).unwrap().wb;
    saved.review_edits(&[1,2,3,4],false).unwrap();
    assert_eq!(show(&saved,"C1"),"40");
    saved.review_edit(0,false).unwrap();
    assert_eq!(show(&saved,"C1"),"32");
    let large="1\t".repeat(10_000);
    assert!(wb.record_paste(0,0,0,None,&large,"Next",stamp).is_err());
    assert_eq!(show(&wb,"C1"),"54");
}

#[test]
fn recording_a_filtered_text_paste_keeps_hidden_rows_and_skips_unchanged_values() {
    let stamp="2027-01-02T05:00:00";
    let mut wb=Workbook::new();
    for i in 1..=4 {set(&mut wb,&format!("A{i}"),&i.to_string());}
    wb.set_grid_filter(0,0,vec![true,false,true,false]).unwrap();
    assert!(wb.record_paste(0,0,0,None,"10\n30","Test",stamp).is_err());
    wb.record_paste(0,0,0,Some(3),"1\n30","Test",stamp).unwrap();
    assert_eq!(show(&wb,"A2"),"2");
    assert_eq!(show(&wb,"A3"),"30");
    assert_eq!(show(&wb,"A4"),"4");
    assert!(wb.review_edit(1,false).is_err());
    wb.review_edit(0,false).unwrap();
    assert_eq!(show(&wb,"A3"),"3");
}

#[test]
fn recorded_formulas_keep_prior_expression_and_result_when_live_slots_are_reused() {
    let mut wb=Workbook::new();
    let stamp="2027-01-02T04:30:00";
    set(&mut wb,"A1","4");
    set(&mut wb,"B1","=A1*7");
    set(&mut wb,"C1","=B1+3");
    wb.record_value(0,0,1,"=A1*8","First",stamp).unwrap();
    wb.record_value(0,0,1,"20","Second",stamp).unwrap();
    assert_eq!(show(&wb,"C1"),"23");
    wb.undo().unwrap();
    assert_eq!(show(&wb,"C1"),"35");
    wb.redo().unwrap();
    set(&mut wb,"D1","=1+1");
    let bytes=ods::try_save(&wb).unwrap();
    let xml=String::from_utf8(zip::Zip::open(&bytes).unwrap().read("content.xml",1<<20).unwrap().unwrap()).unwrap();
    assert!(xml.contains("of:=[.A1]*7") && xml.contains("of:=[.A1]*8"));
    assert!(xml.contains("office:value=\"28\"") && xml.contains("office:value=\"32\""));
    assert_eq!(xml.matches("table:previous table:id=").count(),1);
    let mut back=ods::load(&bytes).unwrap().wb;
    back.review_edit(1,false).unwrap();
    assert_eq!(back.input_text(0,0,1),"=A1*8");
    set(&mut back,"A1","5");
    assert_eq!(show(&back,"C1"),"43");
    back.review_edit(0,false).unwrap();
    assert_eq!(show(&back,"C1"),"38");
    assert_eq!(show(&back,"D1"),"2");
}

#[test]
fn recording_formulas_restores_a_blank_and_preserves_quoted_sheet_names() {
    let mut wb=Workbook::new();
    wb.rename_sheet(0,"Joe's work").unwrap();
    let original=ods::Original{package:ods::try_save(&wb).unwrap(),sheets:1};
    let mut sheet=ods::load(&original.package).unwrap().wb;
    let stamp="2027-01-02T04:31:00";
    sheet.record_value(0,0,0,"=1+1","Test",stamp).unwrap();
    assert_eq!(show(&sheet,"A1"),"2");
    sheet.record_value(0,0,0,"=3+4","Test",stamp).unwrap();
    let bytes=ods::save_patched(&mut sheet,&original).unwrap();
    let mut back=ods::load(&bytes).unwrap().wb;
    assert_eq!(show(&back,"A1"),"7");
    back.review_edit(1,false).unwrap();
    assert_eq!(show(&back,"A1"),"2");
    back.review_edit(0,false).unwrap();
    assert_eq!(show(&back,"A1"),"");
}

#[test]
fn record_value_history_is_atomic_and_survives_new_and_existing_ods() {
    let mut wb = Workbook::new();
    let stamp="2027-01-02T02:00:00";
    set(&mut wb,"A1","4");
    set(&mut wb,"B1","=A1*7");
    assert!(wb.record_value(0,0,1,"=1+(","Test",stamp).is_err());
    assert!(wb.record_value(0,0,0,"=2+(","Test",stamp).is_err());
    assert!(wb.record_value(0,0,0,"7","Test","bad").is_err());
    assert_eq!(show(&wb,"B1"),"28");
    wb.record_value(0,0,0,"8","A & B",stamp).unwrap();
    wb.record_value(0,0,0,"9","Second",stamp).unwrap();
    assert_eq!(show(&wb,"B1"),"63");
    wb.undo().unwrap();
    assert_eq!(show(&wb,"B1"),"56");
    let once=ods::try_save(&wb).unwrap();
    let mut copy=ods::load(&once).unwrap().wb;
    copy.review_edit(0,false).unwrap();
    assert_eq!(show(&copy,"B1"),"28");
    wb.redo().unwrap();
    assert_eq!(show(&wb,"B1"),"63");
    wb.record_value(0,0,2,"Note & text","Third",stamp).unwrap();
    let twice=ods::try_save(&wb).unwrap();
    let mut copy=ods::load(&twice).unwrap().wb;
    copy.review_edit(2,false).unwrap();
    assert_eq!(show(&copy,"C1"),"");
    copy.review_edit(1,false).unwrap();
    assert_eq!(show(&copy,"B1"),"56");
    copy.review_edit(0,false).unwrap();
    assert_eq!(show(&copy,"B1"),"28");
    set(&mut wb,"A1","11");
    assert!(ods::try_save(&wb).is_err());
    assert!(wb.record_value(0,0,0,"12","Other",stamp).is_err());
    assert_eq!(show(&wb,"A1"),"11");
    for marker in ["","<table:tracked-changes/>"] {
        let xml=sheet_xml("<table:table-row/>").replace("<office:spreadsheet>",&format!("<office:spreadsheet>{marker}"));
        let original=ods::Original{package:package(&xml),sheets:1};
        let mut wb=ods::load(&original.package).unwrap().wb;
        wb.record_value(0,0,0,"8","One",stamp).unwrap();
        let saved=ods::save_patched(&mut wb,&original).unwrap();
        let mut back=ods::load(&saved).unwrap().wb;
        assert_eq!(show(&back,"A1"),"8");
        back.review_edit(0,false).unwrap();
        assert_eq!(show(&back,"A1"),"");
    }
}

#[test]
fn record_value_refuses_protected_or_unparsed_histories() {
    for marker in [r#"<table:tracked-changes table:protection-key="locked"/>"#,
        "<table:tracked-changes><table:deletion/></table:tracked-changes>"] {
        let xml=sheet_xml("<table:table-row/>").replace("<office:spreadsheet>",&format!("<office:spreadsheet>{marker}"));
        let mut wb=ods::load(&package(&xml)).unwrap().wb;
        assert!(wb.record_value(0,0,0,"8","A","2027-01-02T02:00:00").is_err());
        assert_eq!(show(&wb,"A1"),"");
    }
}

#[test]
fn explicit_link_preserves_typed_previous_value_and_undo() {
    let sheet = sheet_xml(r#"<table:table-row><table:table-cell office:value-type="float" office:value="8"/></table:table-row>"#);
    let history = r#"<table:tracked-changes><table:cell-content-change table:id="ct1">
      <table:cell-address table:table="0" table:row="0" table:column="0"/>
      <table:previous><table:change-track-table-cell office:value-type="float" office:value="1"/></table:previous>
      </table:cell-content-change></table:tracked-changes>"#;
    let xml = sheet.replace("<office:spreadsheet>", &format!("<office:spreadsheet>{history}"));
    let original = ods::Original { package: package(&xml), sheets: 1 };
    let stamp="2026-12-01T12:30:00";
    let mut wb = ods::load(&original.package).unwrap().wb;
    assert!(wb.record_link(0,"Example",stamp).is_err());
    set(&mut wb,"C1","=A1*5+24");
    set(&mut wb,"A1","9");
    assert!(wb.record_link(0,"Example","").is_err());
    wb.record_link(0,"Example & Co",stamp).unwrap();
    let copy=ods::save_patched(&mut wb,&original).unwrap();
    let again=ods::save_patched(&mut wb,&original).unwrap();
    assert_eq!(copy,again);
    wb.undo().unwrap();
    assert!(ods::save_patched(&mut wb,&original).is_err());
    assert_eq!(show(&wb,"C1"),"69");
    wb.redo().unwrap();
    set(&mut wb,"A1","10");
    wb.record_link(1,"Another",stamp).unwrap();
    let saved=ods::save_patched(&mut wb,&original).unwrap();
    let mut back=ods::load(&saved).unwrap().wb;
    for (index,total) in [(2,"69"),(1,"64"),(0,"29")] {
        back.review_edit(index,false).unwrap();
        assert_eq!(show(&back,"C1"),total);
    }
    let mut earlier=ods::load(&copy).unwrap().wb;
    earlier.review_edit(1,false).unwrap();
    assert_eq!(show(&earlier,"A1"),"8");
    let mut other=ods::load(&original.package).unwrap().wb;
    set(&mut other,"A1","Text & <value>");
    other.record_link(0,"Reviewer",stamp).unwrap();
    set(&mut other,"A1","");
    other.record_link(1,"Reviewer",stamp).unwrap();
    let blank=ods::save_patched(&mut other,&original).unwrap();
    let mut back=ods::load(&blank).unwrap().wb;
    back.review_edit(2,false).unwrap();
    assert_eq!(show(&back,"A1"),"Text & <value>");
    back.review_edit(1,false).unwrap();
    assert_eq!(show(&back,"A1"),"8");
}

#[test]
fn linked_review_exposes_one_value_at_a_time_and_roundtrips_decisions() {
    let sheet = sheet_xml(r#"<table:table-row><table:table-cell office:value-type="float" office:value="9"/></table:table-row>"#);
    let history = r#"<table:tracked-changes>
        <table:cell-content-change table:id="ct1">
        <table:cell-address table:table="0" table:row="0" table:column="0"/>
        <table:previous><table:change-track-table-cell office:value-type="float" office:value="1"/></table:previous>
        </table:cell-content-change>
        <table:cell-content-change table:id="ct2">
        <table:cell-address table:table="0" table:row="0" table:column="0"/>
        <table:previous table:id="ct1"><table:change-track-table-cell office:value-type="float" office:value="8"/></table:previous>
        </table:cell-content-change></table:tracked-changes>"#;
    let xml = sheet.replace("<office:spreadsheet>", &format!("<office:spreadsheet>{history}"));
    let original = ods::Original { package: package(&xml), sheets: 1 };
    let mut wb = ods::load(&original.package).unwrap().wb;
    set(&mut wb, "C1", "=A1*5+24");
    assert!(wb.review_edit(0, false).is_err());
    wb.review_edit(1, false).unwrap();
    assert_eq!(show(&wb, "C1"), "64");
    let saved = ods::save_patched(&mut wb, &original).unwrap();
    let mut reopened = ods::load(&saved).unwrap().wb;
    reopened.review_edit(0, false).unwrap();
    assert_eq!(show(&reopened, "C1"), "29");
    wb.undo().unwrap();
    assert_eq!(show(&wb, "C1"), "69");
    wb.redo().unwrap();
    assert_eq!(show(&wb, "C1"), "64");
    wb.undo().unwrap();
    wb.review_edit(1, true).unwrap();
    assert!(wb.review_edit(0, false).is_err());
    let accepted = ods::save_patched(&mut wb, &original).unwrap();
    let mut copy = ods::load(&accepted).unwrap().wb;
    assert!(copy.review_edit(0, false).is_err());
    assert_eq!(show(&copy, "C1"), "69");
    wb.undo().unwrap();
    wb.review_edit(1, false).unwrap();
    wb.review_edit(0, false).unwrap();
    assert_eq!(show(&wb, "C1"), "29");
    for link in ["",r#" table:id="ct2""#,r#" table:id="missing""#] {
        let invalid = xml.replace(r#"<table:previous table:id="ct1">"#,&format!("<table:previous{link}>"));
        let mut copy = ods::load(&package(&invalid)).unwrap().wb;
        assert!(copy.review_edit(0, false).is_err());
        assert!(copy.review_edit(1, true).is_err());
    }
}

#[test]
fn pending_review_does_not_absorb_a_later_edit_on_save() {
    let sheet = sheet_xml(r#"<table:table-row><table:table-cell office:value-type="float" office:value="8"/></table:table-row>"#);
    let history = r#"<table:tracked-changes><table:cell-content-change table:id="ct1">
        <table:cell-address table:table="0" table:row="0" table:column="0"/>
        <table:previous><table:change-track-table-cell office:value-type="float" office:value="1"/></table:previous>
        </table:cell-content-change></table:tracked-changes>"#;
    let xml = sheet.replace("<office:spreadsheet>", &format!("<office:spreadsheet>{history}"));
    let original = ods::Original { package: package(&xml), sheets: 1 };
    let mut wb = ods::load(&original.package).unwrap().wb;
    set(&mut wb, "B1", "6");
    set(&mut wb, "C1", "=A1*5+B1*4");
    let independent = ods::save_patched(&mut wb, &original).unwrap();
    assert_eq!(show(&ods::load(&independent).unwrap().wb, "C1"), "64");
    set(&mut wb, "A1", "9");
    for template in [false, true] {
        let result = ods::save_patched_as(&mut wb, &original, template);
        assert!(matches!(result, Err(ref msg) if msg.contains("pending tracked change")));
    }
    assert_eq!(show(&wb, "C1"), "69");
    wb.undo().unwrap();
    assert_eq!(show(&wb, "A1"), "8");
    assert!(ods::save_patched(&mut wb, &original).is_ok());
    wb.redo().unwrap();
    assert!(ods::save_patched(&mut wb, &original).is_err());
    wb.undo().unwrap();
    wb.review_edit(0, true).unwrap();
    set(&mut wb, "A1", "9");
    let saved = ods::save_patched(&mut wb, &original).unwrap();
    let mut reopened = ods::load(&saved).unwrap().wb;
    assert_eq!(show(&reopened, "C1"), "69");
    assert!(reopened.review_edit(0, false).is_err());
}

#[test]
fn tracked_edits_restore_typed_values_and_retain_the_decision() {
    let sheet=sheet_xml(r#"<table:table-row><table:table-cell office:value-type="float" office:value="9"/></table:table-row>"#);
    let history=r#"<table:tracked-changes><table:cell-content-change table:id="ct1">
        <table:cell-address table:table="0" table:row="0" table:column="0"/>
        <table:previous><table:change-track-table-cell office:value-type="float" office:value="5"/></table:previous>
        </table:cell-content-change></table:tracked-changes>"#;
    let source=sheet.replace("<office:spreadsheet>",&format!("<office:spreadsheet>{history}"));
    let data=package(&source);
    let mut wb=ods::load(&data).unwrap().wb;
    wb.review_edit(0,false).unwrap();
    assert_eq!(show(&wb,"A1"),"5");
    wb.undo().unwrap();
    assert_eq!(show(&wb,"A1"),"9");
    wb.redo().unwrap();
    let saved=ods::save_patched(&mut wb,&ods::Original{package:data,sheets:1}).unwrap();
    let mut reopened=ods::load(&saved).unwrap().wb;
    assert_eq!(show(&reopened,"A1"),"5");
    assert!(reopened.review_edit(0,true).is_err());
    let protected=source.replace("<table:tracked-changes>",r#"<table:tracked-changes table:protection-key="locked">"#);
    let mut wb=ods::load(&package(&protected)).unwrap().wb;
    assert!(wb.review_edit(0,false).is_err());
}

#[test]
fn local_area_refresh_copies_results_and_never_interprets_external_text() {
    let mut wb=Workbook::new();
    let mut source=Workbook::new();
    set(&mut source,"A1","'=2+3");
    set(&mut source,"B1","=3*7");
    set(&mut wb,"A1","old");
    set(&mut wb,"B1","4");
    set(&mut wb,"C1","=B1*2");
    let a=Area{sheet:0,r1:0,r2:0,c1:0,c2:1};
    wb.refresh_link(a,&source,a).unwrap();
    assert_eq!(show(&wb,"A1"),"=2+3");
    assert_eq!(show(&wb,"C1"),"42");
    wb.undo().unwrap();
    assert_eq!(show(&wb,"C1"),"8");
    set(&mut source,"B1","=1/0");
    assert!(wb.refresh_link(a,&source,a).is_err());
    assert_eq!(show(&wb,"A1"),"old");
}

#[test]
fn approved_literal_writes_are_atomic_and_never_execute_text() {
    let mut wb=Workbook::new();
    set(&mut wb,"B2","=A1*3");
    assert!(wb.apply_literals(0,"0\t0\tnumber\t5\n1\t1\tnumber\t6").is_err());
    assert_eq!(show(&wb,"A1"),"");
    wb.apply_literals(0,"0\t0\tnumber\t8\n1\t0\ttext\t=2+2").unwrap();
    assert_eq!(show(&wb,"B2"),"24");
    assert_eq!(show(&wb,"A2"),"=2+2");
    wb.undo().unwrap();
    assert_eq!(show(&wb,"A2"),"");
    assert_eq!(show(&wb,"B2"),"0");
}

#[test]
fn mixed_statistics_count_text_as_zero_and_skip_blanks() {
    let mut wb=Workbook::new();
    for (a,x) in [("A1","3"),("A2","label"),("A3","6"),("B1","=AVERAGEA(A1:A4)"),("B2","=VARPA(A1:A4)"),
                  ("B3","=SUMXMY2({1;2;3};{3;2;1})")] {set(&mut wb,a,x);}
    assert_eq!(show(&wb,"B1"),"3");
    assert_eq!(show(&wb,"B2"),"6");
    assert_eq!(show(&wb,"B3"),"8");
    set(&mut wb,"C1","=SUMXMY2(A1:A3;B1:B2)");
    assert_eq!(show(&wb,"C1"),"#VALUE!");
    set(&mut wb,"A2","12");
    assert_eq!(show(&wb,"B1"),"7");
}

#[test]
fn financial_quotes_and_schedules_recalculate() {
    let mut wb=Workbook::new();
    set(&mut wb,"A1","1.02");
    set(&mut wb,"B1","=DOLLARDE(A1;16)");
    set(&mut wb,"C1","=DOLLARFR(B1;16)");
    assert_eq!(show(&wb,"B1"),"1.125");
    assert_eq!(show(&wb,"C1"),"1.02");
    set(&mut wb,"A1","2.08");
    assert_eq!(show(&wb,"B1"),"2.5");
    set(&mut wb,"D1","=RRI(0;100;200)");
    assert_eq!(show(&wb,"D1"),"#NUM!");
    set(&mut wb,"D2","=ROUND(TBILLPRICE(DATE(2025;1;15);DATE(2025;4;15);0.05);4)");
    assert_eq!(show(&wb,"D2"),"98.7361");
    set(&mut wb,"B2","=FVSCHEDULE(100;{0.1;0.2})");
    assert_eq!(show(&wb,"B2"),"132");
}

#[test]
fn normal_probability_roundtrip_and_tails() {
    let mut wb=Workbook::new();
    for (expr,expected) in [
        ("=NORMDIST(10;10;2;1)",0.5),("=NORMSINV(0.975)",1.959963984540054),
        ("=NORMSDIST(-8)",6.22096057427178e-16),("=ERFC(5)",1.537459794428035e-12),
        ("=LOGINV(LOGNORMDIST(2;0;1);0;1)",2.0),("=WEIBULL(3;2;3;1)",1.0-(-1.0f64).exp())
    ] {
        set(&mut wb,"A1",expr);
        let calc_engine::value::Value::Num(value)=wb.value_at(0,0,0) else {panic!("{expr}")};
        assert!((value-expected).abs()<expected.abs()*1e-12,"{expr} = {value}");
    }
}

#[test]
fn standard_normal_uses_openformula_legacy_tokens() {
    let mut wb=Workbook::new();
    set(&mut wb,"A1","=NORMSINV(NORMSDIST(1))");
    let data=ods::save(&wb);
    let xml=zip::Zip::open(&data).unwrap().read("content.xml",100000).unwrap().unwrap();
    assert!(String::from_utf8(xml).unwrap().contains("LEGACY.NORMSINV(LEGACY.NORMSDIST("));
    assert_eq!(ods::load(&data).unwrap().wb.input_text(0,0,0),"=NORMSINV(NORMSDIST(1))");
}

#[test]
fn roman_text_dates_and_sheet_queries_are_typed() {
    let mut wb=Workbook::new();
    for (expr,expected) in [("=ARABIC(ROMAN(1999))","1999"),("=CLEAN(\"a\"&CHAR(10)&\"b\")","ab"),
        ("=SHEET()","1"),("=SHEETS()","1"),("=ISREF(A3)","TRUE"),("=AREAS(A2:B4)","1"),
        ("=YEAR(DATEVALUE(\"2024-02-29\"))","2024"),("=HOUR(TIMEVALUE(\"14:15:00\"))","14")] {
        set(&mut wb,"A1",expr);
        assert_eq!(show(&wb,"A1"),expected,"{expr}");
    }
}

#[test]
fn continuous_distribution_quantiles_reverse_their_probabilities() {
    let mut wb=Workbook::new();
    for (expr,expected) in [
        ("=GAMMAINV(GAMMADIST(6;3;2;1);3;2)",6.0),
        ("=CHIINV(CHIDIST(5;7);7)",5.0),
        ("=CHISQINV(CHISQDIST(4;6;1);6)",4.0),
        ("=BETAINV(BETADIST(0.8;2;3);2;3)",0.8),
        ("=TINV(TDIST(1.2;20;2);20)",1.2),
        ("=FINV(FDIST(2;7;5);7;5)",2.0),
    ] {
        set(&mut wb,"A1",expr);
        let calc_engine::value::Value::Num(v)=wb.value_at(0,0,0) else {panic!("{expr}")};
        assert!((v-expected).abs()<1e-9,"{expr} = {v}");
    }
}

#[test]
fn counting_distributions_and_boundary_mass() {
    let mut wb=Workbook::new();
    for (expr,expected) in [("=BINOMDIST(1;2;0.5;0)",0.5),("=CRITBINOM(10;0.5;0.6)",5.0),
        ("=POISSON(0;0;0)",1.0),("=MULTINOMIAL(2;3;4)",1260.0),
        ("=SERIESSUM(2;0;1;{1;2;3})",17.0)] {
        set(&mut wb,"A1",expr);
        let calc_engine::value::Value::Num(v)=wb.value_at(0,0,0) else {panic!("{expr}")};
        assert!((v-expected).abs()<1e-10,"{expr} = {v}");
    }
}

#[test]
fn hypothesis_tests_support_paired_arrays_and_sample_ranges(){
    let mut wb=Workbook::new();
    for (a,v) in [("A1","1"),("A2","2"),("A3","3"),("B1","=ZTEST(A1:A3;2)"),
        ("B2","=FTEST(A1:A3;A1:A3)"),("B3","=TTEST(A1:A3;A1:A3;2;2)"),
        ("B4","=CHITEST({1;2;3};{1;2;3})")] {set(&mut wb,a,v);}
    for (a,expected) in [("B1","0.5"),("B2","1"),("B3","1"),("B4","1")] {assert_eq!(show(&wb,a),expected);}
}

#[test]
fn calendar_addins_preserve_ordinal_and_whole_intervals() {
    let mut wb=Workbook::new();
    for (expr,expected) in [("=DAYSINMONTH(DATE(2000;2;1))","29"),("=DAYSINYEAR(DATE(2100;3;1))","365"),
        ("=WEEKSINYEAR(DATE(2020;6;1))","53"),("=MONTHS(DATE(2024;1;31);DATE(2024;3;1);0)","1"),
        ("=YEARS(DATE(2024;12;31);DATE(2025;1;1);1)","1"),("=DAY(EASTERSUNDAY(2025))","20"),
        ("=WEEKNUM_ADD(DATE(2021;1;1);2)","1")] {
        set(&mut wb,"A1",expr);
        assert_eq!(show(&wb,"A1"),expected,"{expr}");
    }
}

#[test]
fn addon_aliases_and_reference_types_recalculate() {
    let mut wb=Workbook::new();
    set(&mut wb,"A1","=2+2");
    for (expr,expected) in [("=TYPE(A1)","8"),("=TYPE(TRUE())","1"),("=XOR(1;0;1)","FALSE"),("=ERRORTYPE(1/0)","532"),
        ("=INDEX(MUNIT(3);2;2)","1"),("=INDEX(MUNIT(3);2;1)","0"),("=GCD_ADD(12;9)","3")] {
        set(&mut wb,"B1",expr);
        assert_eq!(show(&wb,"B1"),expected,"{expr}");
    }
}

#[test]
fn width_and_byte_strings_preserve_kana_and_ascii(){
    let mut wb=Workbook::new();
    for (expr,expected) in [(r#"=JIS("ABC123")"#,"ＡＢＣ１２３"),(r#"=ASC("ガパ")"#,"ｶﾞﾊﾟ"),
        (r#"=LENB("A東京")"#,"5"),(r#"=MIDB("A東京";2;2)"#,"東"),
        (r#"=ROT13("Hello")"#,"Uryyb"),("=FIXED(12345.125;2;0)","12,345.13")] {
        set(&mut wb,"A1",expr);
        assert_eq!(show(&wb,"A1"),expected,"{expr}");
    }
}

#[test]
fn coupon_dates_and_bond_prices_follow_the_schedule() {
    let mut wb=Workbook::new();
    for (expr,expected) in [("=COUPNUM(DATE(2024;3;15);DATE(2026;1;15);2;0)","4"),
        ("=MONTH(COUPPCD(DATE(2024;3;15);DATE(2026;1;15);2;0))","1"),
        ("=DAY(COUPNCD(DATE(2024;1;2);DATE(2025;8;31);2;1))","29"),
        ("=ROUND(PRICE(DATE(2024;1;1);DATE(2029;1;1);0.05;0.05;100;2;0);6)","100"),
        ("=ROUND(YIELD(DATE(2024;1;1);DATE(2029;1;1);0.05;100;100;2;0)*100;5)","5")] {
        set(&mut wb,"A1",expr);
        assert_eq!(show(&wb,"A1"),expected,"{expr}");
    }
}

#[test]
fn integer_order_bessel_values_and_recurrence() {
    let mut wb=Workbook::new();
    for (expr,expected) in [
        ("=BESSELJ(1;0)",0.7651976865579666),("=BESSELY(1;0)",0.08825696421567696),
        ("=BESSELI(1;0)",1.2660658777520082),("=BESSELK(1;0)",0.4210244382407083),
        ("=BESSELJ(12;0)+BESSELJ(12;2)-BESSELJ(12;1)/6",0.0),
        ("=BESSELK(3;2)-BESSELK(3;0)-2*BESSELK(3;1)/3",0.0)] {
        set(&mut wb,"A1",expr);
        let calc_engine::value::Value::Num(v)=wb.value_at(0,0,0) else {panic!("{expr}")};
        assert!((v-expected).abs()<1e-11,"{expr} = {v}");
    }
}

#[test]
fn units_and_currency_are_distinct_and_thai_text_is_typed(){
    let mut wb=Workbook::new();
    for (expr,expected) in [(r#"=CONVERT_ADD(2;"km";"m")"#,"2000"),
        (r#"=CONVERT(1;"EUR";"DEM")"#,"1.95583"),(r#"=EUROCONVERT(1;"EUR";"DEM")"#,"1.96"),
        (r#"=CONVERT_ADD(5;"kg";"m")"#,"Err:502"),("=BAHTTEXT(-21)","ลบยี่สิบเอ็ดบาทถ้วน")] {
        set(&mut wb,"A1",expr);
        assert_eq!(show(&wb,"A1"),expected,"{expr}");
    }
}

#[test]
fn irregular_coupons_price_and_yield_are_inverse_and_assets_stop_depreciating(){
    let mut wb=Workbook::new();
    let dates="DATE(2024;4;15);DATE(2027;1;15);DATE(2024;1;1);DATE(2024;7;15)";
    set(&mut wb,"A1",&format!("=ODDFPRICE({dates};0.06;0.05;100;2;0)"));
    set(&mut wb,"A2",&format!("=ROUND(ODDFYIELD({dates};0.06;A1;100;2;0)*100;5)"));
    assert_eq!(show(&wb,"A2"),"5");
    set(&mut wb,"A3","=AMORLINC(1000;DATE(2024;4;1);DATE(2025;1;1);100;5;0.2;0)");
    assert_eq!(show(&wb,"A3"),"0");
}

#[test]
fn worksheet_queries_random_bounds_and_running_operand() {
    let mut wb=Workbook::new();
    set(&mut wb,"A1","9");
    set(&mut wb,"B1",r#"=CELL("address";A1)"#);
    set(&mut wb,"B2","=5+CURRENT()");
    set(&mut wb,"B3","=RANDBETWEEN(-3;3)");
    assert_eq!(show(&wb,"B1"),"$A$1");
    assert_eq!(show(&wb,"B2"),"10");
    for _ in 0..50 {
        wb.recalc_all();
        let n=show(&wb,"B3").parse::<i32>().unwrap();
        assert!((-3..=3).contains(&n));
    }
}

#[test]
fn formula_style_and_current_roundtrip_as_native_extensions() {
    let mut wb=Workbook::new();
    set(&mut wb,"A1",r#"=5+STYLE("Default")"#);
    set(&mut wb,"A2","=2+CURRENT()");
    let data=ods::save(&wb);
    let xml=String::from_utf8(zip::Zip::open(&data).unwrap().read("content.xml",100000).unwrap().unwrap()).unwrap();
    assert!(xml.contains("ORG.OPENOFFICE.CURRENT(") && xml.contains("ORG.OPENOFFICE.STYLE("));
    assert_eq!(show(&ods::load(&data).unwrap().wb,"A2"),"4");
}

#[test]
fn pivot_lookup_uses_the_saved_axis_names_and_tracks_result_edits() {
    let source=sheet_xml(r#"<table:table-row><table:table-cell/><table:table-cell office:value-type="string"><text:p>Q1</text:p></table:table-cell></table:table-row><table:table-row><table:table-cell office:value-type="string"><text:p>West</text:p></table:table-cell><table:table-cell office:value-type="float" office:value="14"/></table:table-row>"#);
    let content=source.replace("</office:spreadsheet>",r#"<table:data-pilot-tables><table:data-pilot-table table:name="Summary" table:target-range-address="Data.A1:.B2"><table:data-pilot-field table:source-field-name="Region" table:orientation="row"/><table:data-pilot-field table:source-field-name="Quarter" table:orientation="column"/><table:data-pilot-field table:source-field-name="Sales" table:orientation="data"/></table:data-pilot-table></table:data-pilot-tables></office:spreadsheet>"#);
    let mut wb=ods::load(&package(&content)).unwrap().wb;
    set(&mut wb,"E1",r#"=GETPIVOTDATA("Sales";A1;"Region";"West";"Quarter";"Q1")"#);
    assert_eq!(show(&wb,"E1"),"14");
    set(&mut wb,"B2","27");
    assert_eq!(show(&wb,"E1"),"27");
}

#[test]
fn cached_dde_reads_exact_keys_and_does_not_resolve_external_requests(){
    let xml=sheet_xml("<table:table-row/>").replace("</office:spreadsheet>",r#"<table:dde-links><table:dde-link>
        <office:dde-source office:dde-application="Sample" office:dde-topic="Local" office:dde-item="Score"/>
        <table:table><table:table-row><table:table-cell office:value-type="float" office:value="17"/></table:table-row></table:table>
        </table:dde-link></table:dde-links></office:spreadsheet>"#);
    let mut wb=ods::load(&package(&xml)).unwrap().wb;
    set(&mut wb,"A1",r#"=DDE("Sample";"Local";"Score")*2"#);
    assert_eq!(show(&wb,"A1"),"34");
    set(&mut wb,"A2",r#"=DDE("Sample";"Local";"Absent")"#);
    assert_eq!(show(&wb,"A2"),"#N/A");
}

#[test]
fn portable_bessel_preserves_live_inputs_without_replacing_the_workbook(){
    use calc_engine::portable;
    let mut wb=Workbook::new();
    set(&mut wb,"A1","1");
    set(&mut wb,"B1","=BESSELK(A1;0)");
    set(&mut wb,"C1","=B1*2");
    set(&mut wb,"D1","=ROUND(BESSELK(A1*2;2);8)");
    let history=wb.history();
    let data=portable::export(ods::save(&wb)).unwrap();
    assert_eq!(wb.history(),history);
    assert_eq!(wb.input_text(0,0,1),"=BESSELK(A1;0)");
    let mut copy=ods::load(&data).unwrap().wb;
    assert_eq!(copy.sheets.len(),2);
    for x in ["0.5","1","3.5","12","60"] {
        set(&mut wb,"A1",x);
        set(&mut copy,"A1",x);
        for c in 1..=3 {
            let calc_engine::value::Value::Num(before)=wb.value_at(0,0,c) else {panic!("source")};
            let calc_engine::value::Value::Num(after)=copy.value_at(0,0,c) else {panic!("copy")};
            assert!((before-after).abs()<1e-10*before.abs().max(1.0),"{x} {c} {before} {after}");
        }
    }
    set(&mut wb,"E1","=SHEETS()");
    assert!(portable::export(ods::save(&wb)).is_err());
}

#[test]
fn portable_odd_first_coupons_reprice_after_a_yield_edit() {
    use calc_engine::portable;
    let mut wb=Workbook::new();
    let dates="DATE(2024;4;15);DATE(2027;1;15);DATE(2024;1;1);DATE(2024;7;15)";
    set(&mut wb,"A1","0.05");
    set(&mut wb,"B1",&format!("=ODDFPRICE({dates};0.06;A1;100;2;0)"));
    set(&mut wb,"C1",&format!("=ODDFYIELD({dates};0.06;B1;100;2;0)"));
    let old=ods::save(&wb);
    let data=portable::export(old).unwrap();
    let mut copy=ods::load(&data).unwrap().wb;
    for rate in ["0.01","0.073","0.095"] {
        set(&mut copy,"A1",rate);
        set(&mut wb,"A1",rate);
        for col in 1..=2 {
            let calc_engine::value::Value::Num(expected)=wb.value_at(0,0,col) else{panic!("input")};
            let calc_engine::value::Value::Num(actual)=copy.value_at(0,0,col) else{panic!("copy")};
            assert!((expected-actual).abs()<1e-9,"{rate} {col} {actual} {expected}");
        }
    }
}

#[test]
fn nonlinear_trends_reach_the_plot_and_each_series(){
    let mut book=Workbook::new();
    let area=Area{sheet:0,r1:0,c1:0,r2:3,c2:1};
    for (cell,value) in [("A1","x"),("B1","y"),("A2","a"),("A3","b"),("A4","c"),("B2","2"),("B3","4"),("B4","8")] {
        set(&mut book,cell,value);
    }
    for (flag,kind) in [("h","logarithmic"),("e","exponential"),("p","power"),("f","linear")] {
        let flags=format!("tl{flag}");
        let packet=["Growth","","",&flags,"1","0"].join("\0");
        let xml=ods::preview_chart(&book,area,1,&packet).unwrap();
        assert_eq!(xml.matches(&format!("chart:regression-type=\"{kind}\"")).count(),2);
        assert!(xml.contains("chart:regression-curve"));
    }
    assert!(ods::preview_chart(&book,area,1,&["Bad","","","tlph","1","0"].join("\0")).is_err());
}

#[test]
fn paste_special_stages_overlaps_and_checks_every_destination(){
    let mut wb=Workbook::new();
    for (a,v) in [("A1","3"),("A2","=A1*4"),("A3","0"),("B1","10"),("B2","20"),("B3","30")] {set(&mut wb,a,v);}
    let src=Area{sheet:0,r1:0,c1:0,r2:2,c2:0};
    let history=wb.history();
    assert!(wb.paste_special(src,(0,0,1),5,false,false).is_err());
    assert_eq!(wb.history(),history);
    assert_eq!(show(&wb,"B1"),"10");
    wb.paste_special(src,(0,1,0),0,false,false).unwrap();
    assert_eq!(show(&wb,"A3"),"12");
    wb.undo().unwrap();
    assert_eq!(show(&wb,"A2"),"12");
    wb.paste_special(src,(0,3,0),1,true,false).unwrap();
    set(&mut wb,"A1","4");
    assert_eq!(show(&wb,"B4"),"16");
    assert!(wb.paste_special(src,(0,1,0),1,false,false).is_err());
    set(&mut wb,"C1","'=1+2");
    wb.paste_special(Area{c1:2,c2:2,r2:0,..src},(0,5,1),0,false,false).unwrap();
    assert_eq!(show(&wb,"B6"),"=1+2");
}

#[test]
fn hidden_columns_survive_resize_line_edits_and_history() {
    use calc_engine::workbook::LineOp;
    let mut wb=Workbook::new();
    set(&mut wb,"B1","7");
    set(&mut wb,"C1","=B1*6");
    wb.resize_column(0,1,120).unwrap();
    wb.set_column_visibility(0,1,2,true).unwrap();
    assert!(wb.set_column_visibility(0,0,1023,true).is_err());
    wb.edit_lines(LineOp {sheet:0,rows:false,at:0,n:1,insert:true}).unwrap();
    assert_eq!(wb.column_visibility.get(&(0,2)),Some(&true));
    assert_eq!(show(&wb,"D1"),"42");
    wb.undo().unwrap();
    assert_eq!(wb.column_visibility.get(&(0,1)),Some(&true));
    wb.undo().unwrap();
    assert!(wb.column_visibility.is_empty());
    wb.redo().unwrap();
    let data=ods::save(&wb);
    let mut reopened=ods::load(&data).unwrap().wb;
    assert_eq!(show(&reopened,"C1"),"42");
    reopened.set_column_visibility(0,1,2,false).unwrap();
    let copy=ods::save_patched(&mut reopened,&ods::Original{package:data,sheets:1}).unwrap();
    let xml=String::from_utf8(zip::Zip::open(&copy).unwrap().read("content.xml",100000).unwrap().unwrap()).unwrap();
    assert!(!xml.contains("table:visibility=\"collapse\""));
    assert!(xml.contains("style:column-width"));
}

#[test]
fn data_edges_jump_over_gaps_in_both_directions() {
    let mut wb=Workbook::new();
    for i in [0,1,2,5,7,8] {
        wb.set_input(0,i,6,"1").unwrap();
        wb.set_input(0,14,i,"1").unwrap();
    }
    for (i,forward,expected) in [(0,true,2),(2,true,5),(3,true,5),(5,true,7),(7,true,8),
        (8,false,7),(7,false,5),(5,false,2),(2,false,0),(0,false,0)] {
        assert_eq!(wb.data_edge(0,i,6,true,forward),expected);
        assert_eq!(wb.data_edge(0,14,i,false,forward),expected);
    }
    assert_eq!(wb.data_edge(0,8,6,true,true),1048575);
    assert_eq!(wb.data_edge(0,14,8,false,true),1023);
}

#[test]
fn handle_series_stage_numeric_text_and_relative_formula_changes() {
    let mut wb=Workbook::new();
    for (a,x) in [("A1","1"),("A2","3"),("B1","=A1*2"),("B2","=A2*2"),("C1","Unit 01")] {set(&mut wb,a,x);}
    let block=Area{sheet:0,r1:0,c1:0,r2:1,c2:1};
    wb.autofill(block,true,3,false).unwrap();
    assert_eq!(show(&wb,"A5"),"9");
    assert_eq!(show(&wb,"B5"),"18");
    assert_eq!(wb.input_text(0,4,1),"=A5*2");
    wb.undo().unwrap();
    assert_eq!(show(&wb,"A3"),"");
    wb.redo().unwrap();
    wb.autofill(Area{c1:2,c2:2,r2:0,..block},true,3,false).unwrap();
    assert_eq!(show(&wb,"C4"),"Unit 04");
    wb.autofill(Area{c1:0,c2:0,r2:0,..block},false,2,true).unwrap();
    assert_eq!(show(&wb,"C1"),"1");
    assert!(wb.autofill(block,true,-1,false).is_err());
    set(&mut wb,"D6","12");
    set(&mut wb,"D7","15");
    wb.autofill(Area{r1:5,r2:6,c1:3,c2:3,..block},true,-5,false).unwrap();
    assert_eq!(show(&wb,"D1"),"-3");
}

#[test]
fn sparse_selection_summary_tracks_edits_errors_and_empty_ranges() {
    let mut wb=Workbook::new();
    let area=Area{sheet:0,r1:0,r2:1048575,c1:0,c2:1023};
    assert_eq!(wb.selection_summary(area),"0\t0\t—\t—\t—\t0\t0");
    for (a,v) in [("A1","-1"),("A2","10"),("B1","=A2+A1"),("B2","label"),("C2","=1/0")] {set(&mut wb,a,v);}
    assert_eq!(wb.selection_summary(area),"18\t3\t6\t-1\t10\t5\t1");
    set(&mut wb,"A1","2");
    assert!(wb.selection_summary(area).starts_with("24\t3\t8\t2\t12"));
    wb.undo().unwrap();
    assert!(wb.selection_summary(area).starts_with("18\t3\t"));
}

#[test]
fn s13_native_calculation_profile_recalculates_references_and_keeps_formulas() {
    let mut wb = Workbook::new();
    set(&mut wb, "A1", "1");
    set(&mut wb, "B1", "=BESSELK(A1;0)");
    set(&mut wb, "C1", "=B1*2");
    set(&mut wb, "A2", "=ODDFPRICE(DATE(2024;4;15);DATE(2027;1;15);DATE(2024;1;1);DATE(2024;7;15);0.06;0.05;100;2;0)");
    set(&mut wb, "B2", "=ISERROR(A2)");
    set(&mut wb, "D2", "=ODDFYIELD(DATE(2024;4;15);DATE(2027;1;15);DATE(2024;1;1);DATE(2024;7;15);0.06;102;100;2;0)");
    let normal = wb.value_at(0,1,0);
    assert!(matches!(normal, Value::Num(_)));
    assert!(wb.set_openoffice_417(true)>0);
    assert_eq!(show(&wb,"A2"),"#VALUE!");
    assert_eq!(show(&wb,"D2"),"#VALUE!");
    assert_eq!(show(&wb,"B2"),"TRUE");
    assert!(matches!(wb.value_at(0,0,2),Value::Num(n) if (n-0.8420488833643824).abs()<1e-13));
    wb.undo().unwrap();
    assert!(!wb.openoffice_417);
    assert_eq!(wb.value_at(0,1,0),normal);
    wb.redo().unwrap();
    let package=ods::save(&wb);
    let mut reopened=ods::load(&package).unwrap().wb;
    assert!(reopened.openoffice_417);
    assert_eq!(reopened.input_text(0,0,1),"=BESSELK(A1;0)");
    assert_eq!(show(&reopened,"A2"),"#VALUE!");
    for (x,expected) in [("0.125",2.207869091140929),("1.999999",0.11389401986590304),
        ("2",0.11389388),("2.000001",0.11389373255674057),("7.8",0.00018111394840741152)] {
        set(&mut reopened,"A1",x);
        assert!(matches!(reopened.value_at(0,0,1),Value::Num(n) if (n-expected).abs()<1e-12),"{x}");
    }
    reopened.set_openoffice_417(false);
    let original=ods::Original { package, sheets:1 };
    let saved=ods::save_patched(&mut reopened,&original).unwrap();
    let back=ods::load(&saved).unwrap().wb;
    assert!(!back.openoffice_417);
    assert_eq!(back.value_at(0,1,0),normal);
    assert_eq!(show(&back,"B2"),"FALSE");
}

#[test]
fn d212_generator_detection_and_legacy_function_errors() {
    let mut wb=Workbook::new();
    set(&mut wb,"A1","=BESSELK(2;2)");
    set(&mut wb,"A2","=BESSELK(-1;0)");
    set(&mut wb,"A3","=ODDFPRICE(100;300;5;200;-0.1;0.05;100;2;0)");
    let package=ods::save(&wb);
    let archive=zip::Zip::open(&package).unwrap();
    let source=archive.read("content.xml",1<<20).unwrap().unwrap();
    let original=zip::write(&[
        ("content.xml",source.as_slice(),false),
        ("meta.xml",br#"<office:document-meta><office:meta><meta:generator>OpenOffice/4.1.17$Unix OpenOffice.org_project/4117m2$Build-9818</meta:generator><meta:user-defined meta:name="Keep">text</meta:user-defined></office:meta></office:document-meta>"#,false)
    ]);
    let mut imported=ods::load(&original).unwrap().wb;
    assert!(imported.openoffice_417);
    assert!(matches!(imported.value_at(0,0,0),Value::Num(n) if (n-0.25375976).abs()<1e-12));
    assert_eq!(show(&imported,"A2"),"Err:502");
    assert_eq!(show(&imported,"A3"),"Err:502");
    imported.set_openoffice_417(false);
    let saved=ods::save_patched(&mut imported,&ods::Original{package:original,sheets:1}).unwrap();
    assert!(!ods::load(&saved).unwrap().wb.openoffice_417);
    let xml=zip::Zip::open(&saved).unwrap().read("meta.xml",1<<20).unwrap().unwrap();
    assert!(String::from_utf8(xml).unwrap().contains("Keep"));
}

#[test]
fn d212_grid_and_zero_display_round_trip_with_panes_and_undo() {
    let mut wb=Workbook::new();
    set(&mut wb,"A1","0");
    set(&mut wb,"B1","=A1*12");
    wb.set_display_options(false,false);
    assert_eq!(show(&wb,"B1"),"0");
    wb.undo().unwrap();
    assert_eq!(wb.display_edit,None);
    wb.redo().unwrap();
    let bytes=ods::save(&wb);
    let mut loaded=ods::load(&bytes).unwrap().wb;
    assert_eq!(loaded.display_options,(false,false));
    loaded.freeze_panes(0,1,1).unwrap();
    loaded.set_display_options(true,false);
    let saved=ods::save_patched(&mut loaded,&ods::Original{package:bytes,sheets:1}).unwrap();
    let settings=zip::Zip::open(&saved).unwrap().read("settings.xml",1<<20).unwrap().unwrap();
    let settings=String::from_utf8(settings).unwrap();
    assert_eq!(settings.matches("ShowZeroValues").count(),1);
    assert!(settings.contains("VerticalSplitMode"));
    let mut reopened=ods::load(&saved).unwrap().wb;
    assert_eq!(reopened.display_options,(true,false));
    assert_eq!(show(&reopened,"B1"),"0");
    set(&mut reopened,"A1","2");
    assert_eq!(show(&reopened,"B1"),"24");
}

#[test]
fn d212_preserve_unrelated_configuration_when_hiding_grid() {
    let mut wb=Workbook::new();
    set(&mut wb,"A1","8");
    let template=ods::save(&wb);
    let archive=zip::Zip::open(&template).unwrap();
    let content=archive.read("content.xml",1<<20).unwrap().unwrap();
    let source=zip::write(&[
        ("content.xml",content.as_slice(),false),
        ("settings.xml",br#"<office:document-settings><office:settings>
        <config:config-item-set config:name="other"><config:config-item config:name="ShowGrid">true</config:config-item></config:config-item-set>
        <config:config-item-set config:name="ooo:configuration-settings"><config:config-item config:name="PrintNotes">true</config:config-item></config:config-item-set>
        </office:settings></office:document-settings>"#,false)
    ]);
    let mut opened=ods::load(&source).unwrap().wb;
    opened.set_display_options(false,true);
    let output=ods::save_patched(&mut opened,&ods::Original{package:source,sheets:1}).unwrap();
    let settings=zip::Zip::open(&output).unwrap().read("settings.xml",1<<20).unwrap().unwrap();
    let settings=String::from_utf8(settings).unwrap();
    assert!(settings.contains("PrintNotes"));
    assert_eq!(settings.matches("ShowGrid").count(),2);
    assert_eq!(ods::load(&output).unwrap().wb.display_options,(false,true));
}

#[test]
fn s13_formula_links_follow_edits_undo_and_live_ranges() {
    let mut wb=Workbook::new();
    set(&mut wb,"A1","12");
    set(&mut wb,"A3","2");
    set(&mut wb,"B1","=SUM(A1:A3)+A1+A1");
    set(&mut wb,"C1","=B1*2");
    set(&mut wb,"D1","=SUM(A1:A1048576)");
    let sheet=wb.add_sheet("Totals").unwrap();
    wb.set_input(sheet,0,0,"=Sheet1.A1*2").unwrap();
    let (links, more)=wb.formula_links(0,0,0,true);
    assert!(!more);
    assert_eq!(links.iter().map(|a|(a.sheet,a.c1)).collect::<Vec<_>>(),[(0,1),(0,3),(sheet,0)]);
    assert_eq!(wb.formula_links(0,0,1,false).0.len(),2);
    assert_eq!(wb.formula_links(0,1,0,true).0.len(),2);
    assert_eq!(wb.formula_links(0,0,3,false).0[0].r2,1048575);
    set(&mut wb,"B1","=A3");
    assert_eq!(wb.formula_links(0,0,0,true).0.len(),2);
    wb.undo().unwrap();
    assert_eq!(wb.formula_links(0,0,0,true).0.len(),3);
    set(&mut wb,"E1","=INDIRECT(F1)");
    set(&mut wb,"F1","A1");
    assert!(wb.formula_links(0,0,0,true).0.iter().any(|a| a.c1==4));
    set(&mut wb,"F1","A3");
    assert!(!wb.formula_links(0,0,0,true).0.iter().any(|a| a.c1==4));
    assert!(wb.formula_links(0,2,0,true).0.iter().any(|a| a.c1==4));
}

#[test]
fn s13_link_list_reports_truncation_without_losing_calculation() {
    let mut wb=Workbook::new();
    set(&mut wb,"A1","5");
    for r in 0..140 { wb.set_input(0,r,1,"=A1+2").unwrap(); }
    let (items,more)=wb.formula_links(0,0,0,true);
    assert!(more);
    assert_eq!(items.len(),128);
    set(&mut wb,"A1","8");
    assert_eq!(show(&wb,"B140"),"10");
}

#[test]
fn d212_capture_inputs_before_and_after_reopening_two_worksheets() {
    use calc_engine::workbook::MAX_SHEETS;
    let mut wb=Workbook::new();
    set(&mut wb,"A1","2");
    set(&mut wb,"B1","7");
    set(&mut wb,"C1","=A1+B1");
    let second=wb.add_sheet("Report").unwrap();
    wb.set_input(second,0,0,"=Sheet1.C1*2").unwrap();
    let area=Area{sheet:0,r1:0,c1:0,r2:0,c2:1};
    set(&mut wb,"D1","=SHEETS()");
    set(&mut wb,"E1","=SHEET(Report.A1)");
    assert_eq!(show(&wb,"D1"),"2");
    wb.capture_scenario(area,"Base case","Before & after").unwrap();
    wb.undo().unwrap();
    assert_eq!(show(&wb,"D1"),"2");
    assert_eq!(show(&wb,"E1"),"2");
    assert_eq!(ods::load(&ods::save(&wb)).unwrap().wb.sheets.len(),2);
    wb.redo().unwrap();
    assert!(wb.capture_scenario(area,"Base case","").is_err());
    set(&mut wb,"A1","14");
    wb.capture_scenario(area,"Higher","New").unwrap();
    assert_eq!(show(&wb,"D1"),"4");
    assert_eq!(show(&wb,"E1"),"4");
    wb.switch_scenario(0,MAX_SHEETS as u16).unwrap();
    assert_eq!(show(&wb,"C1"),"9");
    wb.undo().unwrap();
    assert_eq!(show(&wb,"C1"),"21");
    wb.redo().unwrap();
    let bytes=ods::save(&wb);
    let mut saved=ods::load(&bytes).unwrap().wb;
    assert_eq!(saved.sheets.len(),4);
    assert_eq!(saved.sheets[3].name,"Report");
    assert_eq!(saved.value_at(3,0,0),Value::Num(18.0));
    saved.switch_scenario(0,2).unwrap();
    assert_eq!(saved.value_at(3,0,0),Value::Num(42.0));
    set(&mut saved,"A1","20");
    saved.capture_scenario(area,"Third","").unwrap();
    let updated=ods::save_patched(&mut saved,&ods::Original{package:bytes,sheets:4}).unwrap();
    let mut back=ods::load(&updated).unwrap().wb;
    back.switch_scenario(0,1).unwrap();
    assert_eq!(show(&back,"C1"),"27");
    back.switch_scenario(0,2).unwrap();
    assert_eq!(show(&back,"C1"),"9");
    assert!(back.capture_scenario(Area{c2:2,..area},"Computed","").is_err());
}

#[test]
fn s13_preview_calculations_share_the_document_profile_and_scenario_positions() {
    let mut wb=Workbook::new();
    let a=Area { sheet:0,r1:0,r2:0,c1:0,c2:0 };
    let b=Area { c1:1,c2:1,..a };
    set(&mut wb,"A1","5");
    set(&mut wb,"B1","=A1+SHEETS()+(ROUND(BESSELK(1;0)*1000000000;0)-421024442)");
    wb.set_openoffice_417(true);
    wb.capture_scenario(a,"Initial","").unwrap();
    let history=wb.history();
    assert_eq!(show(&wb,"B1"),"7");
    assert!(wb.validate_formula(a,"[.B1]=12",(0,0),"10",false).is_ok());
    assert!(wb.validate_formula(a,"[.B1]=12",(0,0),"15",false).is_err());
    let (input,result)=wb.goal_seek(b,a,12.0).unwrap();
    assert!((input-10.0).abs()<1e-9 && (result-12.0).abs()<1e-9);
    assert_eq!(show(&wb,"A1"),"5");
    assert_eq!(wb.history(),history);
    wb.set_openoffice_417(false);
    let (input,result)=wb.goal_seek(b,a,12.0).unwrap();
    assert!((input-14.0).abs()<1e-9 && (result-12.0).abs()<1e-9);
}

#[test]
fn d212_search_recalculated_results_without_replacing_expressions() {
    let mut wb=Workbook::new();
    let range=Area{sheet:0,r1:0,c1:0,r2:1048575,c2:1023};
    set(&mut wb,"A1","7");
    set(&mut wb,"B1","=A1*6");
    set(&mut wb,"B2","=1/0");
    set(&mut wb,"C1","'42");
    assert_eq!(wb.find_cells(range,"42",2).unwrap(),vec![(0,2)]);
    assert_eq!(wb.find_cells(range,"42",10).unwrap(),vec![(0,1),(0,2)]);
    assert_eq!(wb.find_cells(range,"#div/0!",10).unwrap(),vec![(1,1)]);
    assert!(wb.find_cells(range,"#div/0!",11).unwrap().is_empty());
    assert!(wb.replace_text(range,"42","100",8).is_err());
    set(&mut wb,"A1","8");
    assert_eq!(wb.find_cells(range,"42",10).unwrap(),vec![(0,2)]);
    assert_eq!(wb.find_cells(range,"48",10).unwrap(),vec![(0,1)]);
    assert_eq!(wb.input_text(0,0,1),"=A1*6");
    wb.undo().unwrap();
    assert_eq!(wb.find_cells(range,"42",10).unwrap().len(),2);
}

#[test]
fn scenario_inputs_follow_structural_edits_and_undo_before_and_after_ods_save() {
    use calc_engine::workbook::{LineOp,MAX_SHEETS};
    let mut wb=Workbook::new();
    let a=Area{sheet:0,r1:0,c1:0,r2:0,c2:1};
    set(&mut wb,"A1","2");
    set(&mut wb,"B1","7");
    set(&mut wb,"C1","=A1+B1");
    let report=wb.add_sheet("Report").unwrap();
    wb.set_input(report,0,0,"=Sheet1.C1*2").unwrap();
    wb.capture_scenario(a,"Base case","").unwrap();
    set(&mut wb,"A1","14");
    wb.capture_scenario(a,"Higher","").unwrap();
    let row=LineOp{sheet:0,rows:true,insert:true,at:0,n:1};
    let col=LineOp{rows:false,..row};
    wb.edit_lines(row).unwrap();
    wb.edit_lines(col).unwrap();
    wb.undo().unwrap();
    assert_eq!(show(&wb,"C2"),"21");
    wb.redo().unwrap();
    wb.switch_scenario(0,MAX_SHEETS as u16).unwrap();
    assert_eq!(show(&wb,"D2"),"9");
    assert_eq!(wb.value_at(report,0,0),Value::Num(18.0));
    wb.edit_lines(LineOp{insert:false,at:1,..col}).unwrap();
    wb.undo().unwrap();
    wb.switch_scenario(0,MAX_SHEETS as u16+1).unwrap();
    assert_eq!(show(&wb,"D2"),"21");
    let bytes=ods::save(&wb);
    let mut loaded=ods::load(&bytes).unwrap().wb;
    let before=loaded.history();
    assert!(loaded.edit_lines(LineOp{at:1,insert:false,..row}).is_err());
    assert_eq!(loaded.history(),before);
    loaded.edit_lines(LineOp{insert:false,..row}).unwrap();
    loaded.edit_lines(LineOp{at:2,..col}).unwrap();
    loaded.switch_scenario(0,1).unwrap();
    assert_eq!(show(&loaded,"E1"),"9");
    assert_eq!(show(&loaded,"C1"),"");
    let saved=ods::save_patched(&mut loaded,&ods::Original{package:bytes,sheets:4}).unwrap();
    let mut back=ods::load(&saved).unwrap().wb;
    back.switch_scenario(0,2).unwrap();
    assert_eq!(show(&back,"E1"),"21");
    assert_eq!(back.value_at(3,0,0),Value::Num(42.0));
}

#[test]
fn d212_pivot_total_flags_resize_and_undo_as_one_edit() {
    use calc_engine::*;
    let data=include_bytes!("../../validate/fixtures/sales-pivot.ods");
    unsafe { assert_eq!(wb_load(data.as_ptr(),data.len()),1); }
    let json=|| {
        wb_info();
        unsafe {String::from_utf8_lossy(std::slice::from_raw_parts(out_ptr(),out_len())).into_owned()}
    };
    let report="AnalysisPivot\n\0both\0tSum - Sales\ttQuarter\t\t\ntRegion\ttQ1\ttQ2\ttTotal Result\ntNorth\tn15\tn24\tn39\ntSouth\t\tn6\tn6\ntTotal Result\tn15\tn30\tn45";
    let invalid=report.replace("both","unknown");
    assert!(unsafe{wb_resize_pivot(0,0,0,2,2,4,3,invalid.as_ptr(),invalid.len())}<0);
    assert!(json().contains("\"pivotTotals\":[]"));
    assert!(unsafe{wb_resize_pivot(0,0,0,2,2,4,3,report.as_ptr(),report.len())}>=0);
    assert!(json().contains("[\"AnalysisPivot\",true,true]"));
    assert_eq!(wb_save(),1);
    let bytes=unsafe {std::slice::from_raw_parts(out_ptr(),out_len()).to_vec()};
    let xml=zip::Zip::open(&bytes).unwrap().read("content.xml",1<<20).unwrap().unwrap();
    assert!(String::from_utf8(xml).unwrap().contains("table:grand-total=\"both\""));
    assert_eq!(show(&ods::load(&bytes).unwrap().wb,"D5"),"45");
    assert!(wb_undo()>=0);
    assert!(json().contains("\"pivotTotals\":[]"));
    assert!(wb_redo()>=0);
    assert!(json().contains("[\"AnalysisPivot\",true,true]"));
}

#[test]
fn d212_custom_paste_checks_all_new_inputs_and_recalculated_dependents_together() {
    let mut wb=Workbook::new();
    set(&mut wb,"A1","100");
    set(&mut wb,"A2","5");
    set(&mut wb,"C1","=A1*2");
    set(&mut wb,"C2","=A2*2");
    let history=wb.history();
    let checks=[(0,1,0,1,false,"[.B1]>[.C1]"),(1,1,0,1,false,"[.B1]>[.C1]")];
    assert_eq!(wb.checked_paste_preview(0,0,0,"3\t8\n20\t15",&checks).unwrap(),b"10");
    assert_eq!(wb.checked_paste_preview(0,0,0,"3\t8\n20\t41",&checks).unwrap(),b"11");
    assert_eq!(wb.checked_paste_preview(0,0,0,"3\t=A1*4\n20\t41",&checks).unwrap(),b"11");
    assert_eq!(wb.checked_paste_preview(0,0,0,"3\t\n20\t",&checks).unwrap(),b"00");
    assert_eq!(wb.checked_paste_preview(0,0,0,"3\t",&[(0,1,0,1,true,"[.B1]>0")]).unwrap(),b"1");
    assert!(wb.checked_paste_preview(0,0,0,"3\t8",&checks).is_err());
    assert!(wb.checked_paste_preview(0,0,0,"3\t8",&[(0,1,0,1,false,"RAND()")]).is_err());
    assert_eq!(show(&wb,"A1"),"100");
    assert_eq!(show(&wb,"C1"),"200");
    assert_eq!(wb.history(),history);
}

#[test]
fn d212_selection_help_and_error_alert_are_distinct_and_undo_together() {
    use calc_engine::*;
    wb_new();
    let payload = b"cell-content-is-whole-number() and cell-content-is-between(1,10)\nInvalid\nEnter 1-10\0Units & stock\0Use whole units.\nCheck <stock>.";
    let info = || {
        wb_info();
        unsafe { String::from_utf8_lossy(std::slice::from_raw_parts(out_ptr(),out_len())).into_owned() }
    };
    assert!(unsafe { wb_numeric_validation(0,0,0,2,0,32|64,payload.as_ptr(),payload.len()) }>=0);
    assert!(info().contains("Units & stock"));
    assert!(wb_undo()>=0);
    assert!(!info().contains("Units & stock"));
    assert!(wb_redo()>=0);
    assert_eq!(wb_save(),1);
    let bytes=unsafe {std::slice::from_raw_parts(out_ptr(),out_len()).to_vec()};
    let xml=zip::Zip::open(&bytes).unwrap().read("content.xml",1<<20).unwrap().unwrap();
    let text=String::from_utf8(xml).unwrap();
    assert!(text.contains("table:help-message table:display=\"true\" table:title=\"Units &amp; stock\""));
    assert!(text.contains("<text:p>Use whole units.</text:p><text:p>Check &lt;stock&gt;.</text:p>"));
    assert!(text.contains("table:title=\"Invalid\""));
    assert_eq!(text.matches("<table:help-message").count(),1);
}

#[test]
fn d212_new_pivot_reassigns_fields_and_preserves_hidden_headings() {
    use calc_engine::*;
    wb_new();
    let source = b"Region\tQuarter\tSales\tUnits\nEast\tQ1\t15\t3\nWest\tQ1\t20\t5";
    assert!(unsafe{wb_paste(0,0,0,source.as_ptr(),source.len())}>=0);
    let data = b"Review\0Region\0Quarter\0Sales\0none\0tSum - Sales\ttQuarter\ntRegion\ttQ1\ntEast\tn15\ntWest\tn20";
    assert!(unsafe{wb_insert_pivot(0,0,0,2,3,0,0,5,3,6,0,data.as_ptr(),data.len())}>=0);
    let change=b"Quarter\0Region\0Units\0Review\ntSum - Units\ttRegion\t\ntQuarter\ttEast\ttWest\ntQ1\tn3\tn5";
    let invalid=b"Quarter\0Region\0Bad\0Review\ntSum - Bad\ttRegion\t\ntQuarter\ttEast\ttWest\ntQ1\tn3\tn5";
    assert!(unsafe{wb_pivot_layout(0,0,5,3,6,2,7,0,invalid.as_ptr(),invalid.len())}<0);
    assert!(unsafe{wb_pivot_layout(0,0,5,3,6,2,7,0,change.as_ptr(),change.len())}>=0);
    let verify=|title:&str,number:&str| {
        assert_eq!(wb_save(),1);
        let pkg=unsafe{std::slice::from_raw_parts(out_ptr(),out_len()).to_vec()};
        let wb=ods::load(&pkg).unwrap().wb;
        assert_eq!(show(&wb,"F1"),title);
        assert_eq!(show(&wb,"G3"),number);
        let part=zip::Zip::open(&pkg).unwrap().read("content.xml",1<<20).unwrap().unwrap();
        let xml=String::from_utf8(part).unwrap();
        assert_eq!(xml.matches("<table:data-pilot-field ").count(),4);
        assert_eq!(xml.matches("table:orientation=\"hidden\"").count(),1);
    };
    verify("Sum - Units","3");
    wb_undo();
    verify("Sum - Sales","15");
    wb_redo();
    verify("Sum - Units","3");
}

#[test]
fn d212_shift_band_moves_formulas_and_contained_references_only() {
    let mut wb=Workbook::new();
    for (cell,text) in [("A1","1"),("A2","2"),("A3","3"),("A4","=A3+1"),("B1","10"),("B2","20"),
        ("B3","30"),("B4","40"),("F1","=A2"),("F2","=SUM(A1:A4)"),("F3","=SUM(A1:B4)"),
        ("F4","=SUM(A2:B2)"),("F5","=A3+B2"),("F6","=B2")] { set(&mut wb,cell,text); }
    let report=wb.add_sheet("Report").unwrap();
    wb.set_input(report,0,0,"=Sheet1.$A$2*2").unwrap();
    let a=Area{sheet:0,r1:1,c1:0,r2:1,c2:0};
    wb.shift_cells(a,true,true).unwrap();
    assert_eq!(show(&wb,"A2"),"");
    assert_eq!(wb.input_text(0,4,0),"=A4+1");
    assert_eq!(wb.input_text(0,1,5),"=SUM(A1:A5)");
    assert_eq!(wb.input_text(0,2,5),"=SUM(A1:B4)");
    assert_eq!(show(&wb,"F3"),"106");
    assert_eq!(show(&wb,"F4"),"20");
    assert_eq!(wb.value_at(report,0,0),Value::Num(4.0));
    wb.undo().unwrap();
    assert_eq!(show(&wb,"A2"),"2");
    assert_eq!(show(&wb,"F3"),"110");
    wb.redo().unwrap();
    wb.shift_cells(a,true,false).unwrap();
    wb.shift_cells(a,false,true).unwrap();
    assert_eq!(show(&wb,"B2"),"2");
    assert_eq!(show(&wb,"C2"),"20");
    // F2 moved to G2 but the wider A1:A4 reference stays put.
    // Its inputs are now 1, blank, 3 and 4.
    assert_eq!(wb.input_text(0,1,6),"=SUM(A1:A4)");
    assert_eq!(show(&wb,"G2"),"8");
    assert_eq!(wb.input_text(0,3,5),"=SUM(B2:C2)");
    assert_eq!(show(&wb,"F3"),"90");
    wb.shift_cells(Area{c1:1,c2:1,..a},false,false).unwrap();
    assert_eq!(show(&wb,"F1"),"#REF!");
    assert_eq!(show(&wb,"F3"),"108");
    wb.undo().unwrap();
    assert_eq!(show(&wb,"F1"),"2");
    let data=ods::save(&wb);
    let reloaded=ods::load(&data).unwrap();
    assert_eq!(reloaded.differing,0);
    assert_eq!(show(&reloaded.wb,"F3"),"90");
}

#[test]
fn d212_shift_preflight_is_atomic_for_protected_regions_and_arrays() {
    let mut wb=Workbook::new();
    set(&mut wb,"A1","7");
    let a=Area{sheet:0,r1:0,c1:0,r2:0,c2:0};
    wb.set_validation(a,"cell-content-is-whole-number() and cell-content-is-between(1,10)").unwrap();
    // A rule now moves with a cell. An off-sheet rule still refuses
    // the entire shift before values or history change.
    wb.set_validation(ar("AMJ1:AMJ1"),"cell-content-is-between(1,5)").unwrap();
    let history=wb.history();
    assert!(wb.shift_cells(a,false,true).is_err());
    assert_eq!(wb.history(),history);
    assert_eq!(show(&wb,"A1"),"7");
    let mut other=Workbook::new();
    other.fill_matrix(0,0,0,"=TRANSPOSE(D1:E1)").unwrap();
    assert!(other.shift_cells(a,true,false).is_err());
    set(&mut other,"B1048576","9");
    assert!(other.shift_cells(Area{c1:1,c2:1,..a},true,true).is_err());
    assert_eq!(show(&other,"B1048576"),"9");
}

#[test]
fn d212_paste_validates_dynamic_numeric_limits_and_choices_in_one_preview() {
    use calc_engine::*;
    wb_new();
    fn preview(text:&str)->String {
        let payload=format!("{text}\00,1,0,0,0,1,7\0bounds\0of:[.A1]\0\00,2,0,0,0,0,0,0,0,0\0range-list\00,3,0,0,0,2\0literal-list\0Blue\04");
        let n=unsafe {wb_check_paste(0,0,0,payload.as_ptr(),payload.len())};
        let reply=unsafe {String::from_utf8_lossy(std::slice::from_raw_parts(out_ptr(),out_len())).into_owned()};
        assert_eq!(n,3,"{reply}");
        reply
    }
    assert_eq!(preview("10\t11\t10\tblue"),"111");
    assert_eq!(preview("20\t15\t10\tred"),"000");
    assert_eq!(preview("20\t20\t20\t04"),"111");
    wb_input(0,0,0);
    assert_eq!(out_len(),0);
}

#[test]
fn d212_validation_copy_preview_preserves_relatives_and_undo() {
    let mut wb=Workbook::new();
    set(&mut wb,"A1","5");
    set(&mut wb,"B1","=A1*2");
    set(&mut wb,"D2","30");
    let src=Area{sheet:0,r1:0,r2:0,c1:0,c2:1};
    let dst=Area{sheet:0,r1:1,r2:2,c1:3,c2:4};
    let old=wb.history();
    let text=wb.copy_inputs(src,dst).unwrap();
    assert_eq!(text,"5\t=D2*2\n5\t=D3*2");
    assert_eq!(wb.checked_paste_preview(0,1,3,&text,&[(1,4,1,4,false,"[.E2]>[.D2]"),(2,4,1,4,false,"[.E2]>[.D2]")]).unwrap(),b"11");
    assert_eq!(show(&wb,"D2"),"30");
    assert_eq!(wb.history(),old);
    wb.copy_range(src,dst).unwrap();
    assert_eq!(show(&wb,"E3"),"10");
    wb.undo().unwrap();
    assert_eq!(show(&wb,"D2"),"30");
    set(&mut wb,"A1","multi\nline");
    assert!(wb.copy_inputs(src,dst).is_err());
}

#[test]
fn d212_created_pivot_can_add_or_remove_a_page_without_reloading() {
    use calc_engine::*;
    wb_new();
    let source=b"Region\tQuarter\tSales\tTeam\nNorth\tQ1\t4\tAlpha\nSouth\tQ2\t9\tBeta";
    assert!(unsafe{wb_paste(0,0,0,source.as_ptr(),source.len())}>=0);
    let data=b"Summary\0Region\0Quarter\0Sales\0none\0tSum - Sales\ttQuarter\t\ntRegion\ttQ1\ttQ2\ntNorth\tn4\t\ntSouth\t\tn9";
    assert!(unsafe{wb_insert_pivot(0,0,0,2,3,0,0,5,3,7,0,data.as_ptr(),data.len())}>=0);
    let report="Region\0Quarter\0Sales\0Team\0Alpha\0Summary\ntTeam\ttAlpha\n\t\ntSum - Sales\ttQuarter\ntRegion\ttQ1\ntNorth\tn4";
    let invalid=report.replace("Alpha","Other");
    assert!(unsafe{wb_pivot_page(0,0,5,3,7,4,6,0,invalid.as_ptr(),invalid.len())}<0);
    assert!(unsafe{wb_pivot_page(0,0,5,3,7,4,6,0,report.as_ptr(),report.len())}>=0);
    let read=|| {
        assert_eq!(wb_save(),1);
        let bytes=unsafe{std::slice::from_raw_parts(out_ptr(),out_len()).to_vec()};
        let part=zip::Zip::open(&bytes).unwrap().read("content.xml",1<<20).unwrap().unwrap();
        String::from_utf8(part).unwrap()
    };
    let xml=read();
    assert!(xml.contains("table:selected-page=\"Alpha\""));
    assert_eq!(xml.matches("table:source-field-name=\"Team\"").count(),1);
    wb_undo();
    assert!(!read().contains("table:selected-page="));
    wb_redo();
    assert!(read().contains("table:selected-page=\"Alpha\""));
}

#[test]
fn d212_new_pivots_keep_secondary_orientations_and_refuse_duplicate_keys() {
    use calc_engine::*;
    wb_new();
    let source=b"Region\tQuarter\tSales\tTeam\tChannel\nNorth\tQ1\t10\tAlpha\tStore\nSouth\tQ2\t6\tBeta\tOnline";
    assert!(unsafe {wb_paste(0,0,0,source.as_ptr(),source.len())}>=0);
    let first=b"SalesData\0Region\0Quarter\0Sales\0none\0tSum - Sales\ttQuarter\t\ntRegion\ttQ1\ttQ2\ntNorth\tn10\t\ntSouth\t\tn6";
    assert!(unsafe {wb_insert_pivot(0,0,0,2,4,0,0,6,3,8,0,first.as_ptr(),first.len())}>=0);
    let report="Region\0Quarter\0Sales\0Team\0Channel\0SalesData\ntSum - Sales\t\ttQuarter\ttChannel\n\t\ttQ1\ttQ2\ntRegion\ttTeam\ttStore\ttOnline\ntNorth\ttAlpha\tn10\t\ntSouth\ttBeta\t\tn6";
    let invalid=report.replace("Channel","Team");
    assert!(unsafe{wb_pivot_secondary_fields(0,0,6,3,8,4,9,0,invalid.as_ptr(),invalid.len())}<0);
    assert!(unsafe{wb_pivot_secondary_fields(0,0,6,3,8,4,9,0,report.as_ptr(),report.len())}>=0);
    let verify=|n| {
        assert_eq!(wb_save(),1);
        let package=unsafe{std::slice::from_raw_parts(out_ptr(),out_len()).to_vec()};
        let part=zip::Zip::open(&package).unwrap().read("content.xml",1<<20).unwrap().unwrap();
        let xml=String::from_utf8(part).unwrap();
        assert_eq!(xml.matches("table:orientation=\"row\"").count(),n);
        assert_eq!(xml.matches("table:orientation=\"column\"").count(),n);
        assert_eq!(xml.matches("<table:data-pilot-field ").count(),5);
    };
    verify(2);
    wb_undo();
    verify(1);
    wb_redo();
    verify(2);
}

#[test]
fn d212_shift_named_inputs_rebuilds_dependencies_and_keeps_wider_ranges() {
    let mut wb=Workbook::new();
    for (a,v) in [("A1","5"),("A2","7"),("A3","16"),("B1","9")] { set(&mut wb,a,v); }
    let a=Area{sheet:0,r1:0,r2:2,c1:0,c2:0};
    wb.set_range_name("Orders",Some(a)).unwrap();
    wb.set_range_name("WholeBlock",Some(Area{c2:1,..a})).unwrap();
    set(&mut wb,"D1","=SUM(Orders)");
    let sh=wb.add_sheet("Other").unwrap();
    wb.set_input(sh,0,0,"=SUM(Orders)*2").unwrap();
    let position=Area{r1:1,r2:1,..a};
    wb.shift_cells(position,true,true).unwrap();
    assert_eq!(wb.named("Orders"),Some(Area{r2:3,..a}));
    assert_eq!(wb.named("WholeBlock"),Some(Area{c2:1,..a}));
    assert_eq!(show(&wb,"D1"),"28");
    wb.undo().unwrap();
    assert_eq!(wb.named("Orders"),Some(a));
    wb.redo().unwrap();
    set(&mut wb,"A4","20");
    assert_eq!(wb.value_at(sh,0,0),Value::Num(64.0));
    let package=ods::save(&wb);
    let mut saved=ods::load(&package).unwrap().wb;
    saved.shift_cells(Area{r2:0,..a},true,true).unwrap();
    assert_eq!(saved.named("orders"),Some(Area{r1:1,r2:4,..a}));
    saved.shift_cells(position,true,false).unwrap();
    assert_eq!(show(&saved,"D1"),"27");
    let history=saved.history();
    assert!(saved.shift_cells(Area{r1:1,r2:3,..a},true,false).is_err());
    assert_eq!(history,saved.history());
    let out=ods::save_patched(&mut saved,&ods::Original{package,sheets:2}).unwrap();
    let loaded=ods::load(&out).unwrap();
    assert_eq!(loaded.wb.named("Orders"),Some(Area{r1:1,r2:3,..a}));
    assert_eq!(loaded.wb.value_at(sh,0,0),Value::Num(54.0));
}

#[test]
fn s13_horizontal_shift_updates_an_empty_named_range_and_rejects_its_removal() {
    let mut wb=Workbook::new();
    let range=Area{sheet:0,r1:1,r2:1,c1:2,c2:3};
    wb.set_range_name("FutureData",Some(range)).unwrap();
    wb.shift_cells(Area{c1:0,c2:0,..range},false,true).unwrap();
    let shifted=Area{c1:3,c2:4,..range};
    assert_eq!(wb.named("FutureData"),Some(shifted));
    assert!(wb.shift_cells(shifted,false,false).is_err());
    wb.undo().unwrap();
    assert_eq!(wb.named("FutureData"),Some(range));
}

#[test]
fn d212_partial_shifts_keep_linked_chart_vectors_in_order_with_whole_rows() {
    use calc_engine::workbook::LineOp;
    let mut wb=Workbook::new();
    for (a,v) in [("A1","Month"),("B1","Sales"),("A2","May"),("B2","10"),("A3","June"),("B3","20")] {set(&mut wb,a,v);}
    let source=Area{sheet:0,r1:0,r2:2,c1:0,c2:1};
    ods::insert_chart(None,&mut wb,source,1,"Sales").unwrap();
    let top=Area{r2:0,..source};
    wb.shift_cells(top,true,true).unwrap();
    let bytes=ods::save(&wb);
    let mut loaded=ods::load(&bytes).unwrap().wb;
    let base=ods::Original{package:bytes,sheets:1};
    let read=|book:&Workbook| String::from_utf8(ods::read_chart(&base,book,"HartChart1").unwrap()).unwrap();
    assert!(read(&loaded).contains("Sheet1.B3:.B4"));
    loaded.shift_cells(Area{r1:3,r2:3,c1:1,..source},true,true).unwrap();
    assert!(read(&loaded).contains("Sheet1.B3:.B5"));
    assert!(read(&loaded).contains("Sheet1.A3:.A4"));
    loaded.edit_lines(LineOp{sheet:0,rows:true,at:0,n:1,insert:true}).unwrap();
    assert!(read(&loaded).contains("Sheet1.B4:.B6"));
    loaded.undo().unwrap();
    loaded.undo().unwrap();
    assert!(read(&loaded).contains("Sheet1.B3:.B4"));
    loaded.redo().unwrap();
    loaded.redo().unwrap();
    let out=ods::save_patched(&mut loaded,&base).unwrap();
    let zip=zip::Zip::open(&out).unwrap();
    let object=zip.read("HartChart1/content.xml",1<<20).unwrap().unwrap();
    assert!(String::from_utf8(object).unwrap().contains("Sheet1.B4:.B6"));
}

#[test]
fn d212_partial_and_whole_line_edits_relocate_existing_cell_drawings_once() {
    use calc_engine::workbook::LineOp;
    let bytes=package(r#"<office:document-content><office:body><office:spreadsheet><table:table table:name="Sheet1"><table:table-row/><table:table-row><table:table-cell/><table:table-cell><draw:frame draw:name="Logo"><draw:image xlink:href="Pictures/logo.png"/></draw:frame></table:table-cell></table:table-row></table:table></office:spreadsheet></office:body></office:document-content>"#);
    let mut wb=ods::load(&bytes).unwrap().wb;
    let base=ods::Original{package:bytes,sheets:1};
    let b1=Area{sheet:0,r1:0,r2:0,c1:1,c2:1};
    wb.shift_cells(b1,true,true).unwrap();
    wb.edit_lines(LineOp{sheet:0,rows:true,at:0,n:1,insert:true}).unwrap();
    wb.shift_cells(Area{r1:3,r2:3,c1:0,c2:0,..b1},false,true).unwrap();
    let out=ods::save_patched(&mut wb,&base).unwrap();
    let part=zip::Zip::open(&out).unwrap().read("content.xml",1<<20).unwrap().unwrap();
    let xml=String::from_utf8(part).unwrap();
    assert_eq!(xml.matches("draw:name=\"Logo\"").count(),1);
    assert_eq!(xml.matches("Pictures/logo.png").count(),1);
    wb.undo().unwrap();
    wb.redo().unwrap();
    assert_eq!(ods::save_patched(&mut wb,&base).unwrap(),out);
}

#[test]
fn d212_two_measure_layout_rejects_duplicates_and_restores_the_report_and_roles_on_undo() {
    use calc_engine::*;
    wb_new();
    let src=b"Region\tQuarter\tSales\tUnits\nWest\tQ1\t10\t4";
    assert!(unsafe{wb_paste(0,0,0,src.as_ptr(),src.len())}>=0);
    let first=b"Review\0Region\0Quarter\0Sales\0none\0tSum - Sales\ttQuarter\ntRegion\ttQ1\ntWest\tn10";
    assert!(unsafe{wb_insert_pivot(0,0,0,1,3,0,0,5,2,6,0,first.as_ptr(),first.len())}>=0);
    let block="Review\0\x30\0Sales\0\x30\0Units\0\t\ttQuarter\ntRegion\ttData\ttQ1\ntWest\ttSum - Sales\tn10\n\ttSum - Units\tn4";
    let write=|data:&str| unsafe{wb_pivot_measures(0,0,0,1,3,0,0,5,2,6,3,7,0,data.as_ptr(),data.len())};
    assert!(write(&block.replace("Units","Sales"))<0);
    assert!(write(block)>=0);
    let read=||{
        assert_eq!(wb_save(),1);
        let pkg=unsafe{std::slice::from_raw_parts(out_ptr(),out_len()).to_vec()};
        let xml=zip::Zip::open(&pkg).unwrap().read("content.xml",1<<20).unwrap().unwrap();
        String::from_utf8(xml).unwrap()
    };
    let xml=read();
    assert_eq!(xml.matches("table:orientation=\"data\"").count(),2);
    assert_eq!(xml.matches("table:is-data-layout-field=\"true\"").count(),1);
    wb_undo();
    assert_eq!(read().matches("table:orientation=\"data\"").count(),1);
    wb_redo();
    assert_eq!(read(),xml);
    let empty=b"";
    assert!(unsafe{wb_set(0,0,3,empty.as_ptr(),0)}>=0);
    assert_eq!(wb_save(),0);
    wb_undo();
    assert_eq!(wb_save(),1);
}

#[test]
fn d212_filtered_copy_validates_compacted_rows_with_original_formula_offsets() {
    let mut wb=Workbook::new();
    for (a,v) in [("B2","3"),("B3","-6"),("B4","7"),("B5","-10"),
        ("C2","=B2*2"),("C3","=B3*2"),("C4","=B4*2"),("C5","=B5*2")] {set(&mut wb,a,v);}
    let src=Area{sheet:0,r1:1,c1:1,r2:4,c2:2};
    let dst=Area{sheet:0,r1:6,c1:4,r2:9,c2:5};
    let old=wb.history();
    for invalid in ["0000","111","11x1"] {assert!(wb.project_inputs(src,dst,Some(invalid)).is_err());}
    let projected=wb.project_inputs(src,dst,Some("1010")).unwrap();
    assert_eq!(projected,"3\t=E7*2\n7\t=E8*2\n3\t=E9*2\n7\t=E10*2");
    assert_eq!(wb.checked_paste_preview(0,6,4,&projected,
        &[(6,5,6,5,false,"[.F7]>[.E7]"),(7,5,6,5,false,"[.F7]>[.E7]")]).unwrap(),b"11");
    assert_eq!(show(&wb,"E7"),"");
    assert_eq!(wb.history(),old);
    unsafe {
        use calc_engine::*;
        let bytes=ods::save(&wb);
        assert_eq!(wb_load(bytes.as_ptr(),bytes.len()),1);
        let mask=b"1010";
        assert!(wb_copy_masked_cells(0,1,1,4,2,0,6,4,9,5,mask.as_ptr(),mask.len())>=0);
        assert_eq!(wb_save(),1);
        let saved=ods::load(std::slice::from_raw_parts(out_ptr(),out_len())).unwrap().wb;
        assert_eq!(saved.input_text(0,9,5),"=E10*2");
        assert_eq!(show(&saved,"F10"),"14");
    }
}

#[test]
fn d212_filtered_targets_keep_unselected_cells_and_adjust_for_nonadjacent_rows() {
    let mut wb=Workbook::new();
    for (a,v) in [("A1","Team"),("A2","Show"),("A3","Hide"),("A4","Show"),("A5","Hide"),
        ("E3","88"),("E5","99"),("H7","3"),("H8","7"),("I7","=H7*2"),("I8","=H8*2")] {set(&mut wb,a,v);}
    wb.set_grid_filter_criteria(0,1,vec![true,false,true,false],(0,0),Some(0),"Show").unwrap();
    let source=Area{sheet:0,r1:6,r2:7,c1:7,c2:8};
    let dest=Area{sheet:0,r1:1,r2:4,c1:4,c2:5};
    let history=wb.history();
    assert!(wb.copy_range(source,Area{r2:2,..dest}).is_err());
    assert_eq!(wb.history(),history);
    assert_eq!(wb.copy_inputs(source,dest).unwrap(),"3\t=E2*2\n7\t=E4*2");
    wb.copy_range(source,dest).unwrap();
    assert_eq!(show(&wb,"F2"),"6");
    assert_eq!(show(&wb,"F4"),"14");
    assert_eq!(show(&wb,"E3"),"88");
    assert_eq!(show(&wb,"E5"),"99");
    wb.undo().unwrap();
    assert_eq!(show(&wb,"E2"),"");
    wb.redo().unwrap();
    wb.paste_visible_text(0,1,4,4,"20\n40").unwrap();
    assert_eq!(show(&wb,"F4"),"80");
    assert_eq!(show(&wb,"E3"),"88");
    wb.undo().unwrap();
    assert_eq!(show(&wb,"F4"),"14");
}

#[test]
fn d212_paste_special_skips_filtered_sources_and_targets_without_retargeting_links() {
    let mut wb=Workbook::new();
    for (a,v) in [("A1","Group"),("A2","Y"),("A3","N"),("A4","Y"),("A5","N"),
        ("B2","3"),("B3","12"),("B4","7"),("B5","14"),("E2","20"),("E3","70"),("E4","40"),("E5","90")] {set(&mut wb,a,v);}
    wb.set_grid_filter_criteria(0,1,vec![true,false,true,false],(0,0),Some(0),"Y").unwrap();
    let src=Area{sheet:0,r1:1,c1:1,r2:4,c2:1};
    let h=wb.history();
    assert!(wb.paste_special_rows(src,(0,1,4),2,2,false,false,"1010").is_err());
    assert_eq!(wb.history(),h);
    wb.paste_special_rows(src,(0,1,4),4,2,false,false,"1010").unwrap();
    for (a,v) in [("E2","23"),("E3","70"),("E4","47"),("E5","90")] {assert_eq!(show(&wb,a),v);}
    wb.undo().unwrap();
    assert_eq!(show(&wb,"E2"),"20");
    wb.paste_special_rows(src,(0,6,0),6,1,true,false,"1010").unwrap();
    assert_eq!(show(&wb,"A7"),"3");
    assert_eq!(show(&wb,"B7"),"7");
    set(&mut wb,"B4","11");
    assert_eq!(show(&wb,"B7"),"11");
    assert_eq!(show(&wb,"C7"),"");
}

#[test]
fn d212_cut_validation_previews_the_move_without_mutating_the_workbook() {
    let mut wb=Workbook::new();
    set(&mut wb,"A1","8");
    set(&mut wb,"B1","=A1*3");
    set(&mut wb,"C1","=B1+1");
    let src=Area{sheet:0,r1:0,c1:0,r2:0,c2:1};
    let before=wb.history();
    assert_eq!(wb.moved_inputs(src,0,2,3).unwrap(),"8\t=D3*3");
    assert_eq!(show(&wb,"C1"),"25");
    assert_eq!(show(&wb,"A1"),"8");
    assert_eq!(show(&wb,"D3"),"");
    assert!(wb.moved_inputs(src,0,0,16383).is_err());
    assert_eq!(wb.history(),before);
    wb.move_range(src,2,3).unwrap();
    assert_eq!(wb.input_text(0,0,2),"=E3+1");
    assert_eq!(show(&wb,"E3"),"24");
    wb.undo().unwrap();
    assert_eq!(wb.input_text(0,0,2),"=B1+1");
}

#[test]
fn d212_special_proposals_keep_the_real_inputs_skip_mask_and_undo_history() {
    let mut wb=Workbook::new();
    for (a,v) in [("A1","4"),("A3","6"),("C2","5"),("D2","11"),("E2","3")] {set(&mut wb,a,v);}
    let src=Area{sheet:0,r1:0,c1:0,r2:2,c2:0};
    let end=(0,1,2);
    let before=wb.history();
    let (trial,preview)=wb.special_preview(src,end,1,2,true,true,"").unwrap();
    assert_eq!(preview,"101\n9\t11\t9");
    assert_eq!(show(&trial,"E2"),"9");
    assert_eq!(show(&wb,"E2"),"3");
    assert_eq!(before,wb.history());
    set(&mut wb,"A1","2");
    assert!(wb.checked_special(src,end,1,2,true,true,"",&preview).is_err());
    assert_eq!(show(&wb,"C2"),"5");
    let (_,updated)=wb.special_preview(src,end,1,2,true,true,"").unwrap();
    wb.checked_special(src,end,1,2,true,true,"",&updated).unwrap();
    assert_eq!(show(&wb,"C2"),"7");
    assert_eq!(show(&wb,"D2"),"11");
    wb.undo().unwrap();
    assert_eq!(show(&wb,"E2"),"3");
}

#[test]
fn d146_picture_description_follows_the_image_through_undo() {
    let mut book=Workbook::new();
    let png=b"\x89PNG\r\n\x1a\n";
    assert!(book.insert_described_picture(0,0,0,200,100,png,&[],"bad\0","").is_err());
    book.insert_described_picture(0,0,0,200,100,png,&[],"Revenue & costs","Sales < target").unwrap();
    book.undo().unwrap();
    assert!(book.pictures.is_empty());
    book.redo().unwrap();
    let image=book.pictures.values().next().unwrap();
    assert_eq!(image.title,"Revenue & costs");
    assert_eq!(image.description,"Sales < target");
}

#[test]
fn d212_filtered_cut_rewrites_links_to_visible_cells_but_refuses_split_ranges() {
    let mut wb=Workbook::new();
    for (a,v) in [("A1","Flag"),("A2","Y"),("A3","N"),("A4","Y"),("A5","N"),
        ("B7","3"),("B8","7"),("C7","=B7*2"),("C8","=B8*2"),("E3","999"),
        ("A10","=B7+B8"),("A11","=SUM(B7:B8)"),("A12","=C8")] {set(&mut wb,a,v);}
    wb.set_grid_filter_criteria(0,1,vec![true,false,true,false],(0,0),Some(0),"Y").unwrap();
    let src=Area{sheet:0,r1:6,c1:1,r2:7,c2:2};
    let before=wb.history();
    assert!(wb.move_visible(src,0,1,4,4).unwrap_err().contains("formula range"));
    assert_eq!(wb.history(),before);
    assert_eq!(show(&wb,"B7"),"3");
    set(&mut wb,"A11","");
    assert!(wb.move_visible(src,0,1,4,2).is_err());
    wb.move_visible(src,0,1,4,4).unwrap();
    assert_eq!(show(&wb,"E3"),"999");
    assert_eq!(wb.input_text(0,3,5),"=E4*2");
    assert_eq!(wb.input_text(0,9,0),"=E2+E4");
    assert_eq!(wb.input_text(0,11,0),"=F4");
    assert_eq!(show(&wb,"A12"),"14");
    wb.undo().unwrap();
    assert_eq!(show(&wb,"B8"),"7");
    assert_eq!(wb.input_text(0,11,0),"=C8");
    assert_eq!(show(&wb,"E4"),"");
}

#[test]
fn s13_annuity_arrays_follow_periods_rates_and_each_formula_dependency() {
    let mut wb=Workbook::new();
    for (a,v) in [("A1","1"),("A2","2"),("A3","3"),("B1","0.01"),("B2","0.02"),("B3","0.03")] {
        set(&mut wb,a,v);
    }
    for (i,f) in ["=PV(B1:B3;12;-100)","=FV(B1:B3;12;-100)","=PMT(B1:B3;12;1000)",
        "=IPMT(0.01;A1:A3;12;1000)","=PPMT(0.01;A1:A3;12;1000)","=NPER(B1:B3;-100;1000)",
        "=RATE(12;-100;A1:A3*300)","=ISPMT(0.01;A1:A3;12;1000)"].iter().enumerate() {
        wb.fill_matrix(0,0,2+i as u32,f).unwrap();
    }
    for (a,n) in [("C2",1057.5341220917),("D3",1419.2029561539),("E1",-88.8487886783),
        ("F2",-9.2115121132),("G2",-79.6372765651),("H3",12.066623709),("I1",-1.8548684352824116),("I3",0.0472956594),("J3",-7.5)] {
        let (r,c)=at(a);
        assert!(matches!(wb.value_at(0,r,c),Value::Num(v) if (v-n).abs()<1e-8),"{a} {}",show(&wb,a));
    }
    set(&mut wb,"B2","0");
    assert_eq!(wb.value_at(0,1,2),Value::Num(1200.0));
    wb.undo().unwrap();
    let reopened=ods::load(&ods::save(&wb)).unwrap();
    assert_eq!(reopened.differing,0);
    assert_eq!(reopened.wb.value_at(0,2,9),Value::Num(-7.5));
}

#[test]
fn s13_rate_can_cross_the_negative_unit_boundary_with_integer_periods() {
    let mut wb=Workbook::new();
    for (formula,expected) in [
        ("=RATE(6;-100;120)",-1.8242434214460057),
        ("=RATE(8;-100;150)",-1.8471248758961076),
        ("=RATE(11;-100;300)",0.317243478876159),
        ("=RATE(12;-100;300;0;0;0.5)",0.32159222651368147),
        ("=RATE(12;-100;300;0;1)",-1.0),
        ("=RATE(12;-100;300;-50)",-1.9022244482309512),
        ("=RATE(24;100;-300)",-1.9234036250792443),
    ] {
        set(&mut wb,"B1",formula);
        assert!(matches!(wb.value_at(0,0,1),Value::Num(n) if (n-expected).abs()<1e-8),
            "{formula} {}",show(&wb,"B1"));
    }
}

#[test]
fn s13_array_conversions_keep_text_distinct_from_values_and_errors_local() {
    let mut wb=Workbook::new();
    for (a,v) in [("A1","1"),("A2","2"),("A3","3"),("B1","'17"),("B2","word"),("B3","'39")] {
        set(&mut wb,a,v);
    }
    for (i,f) in ["=VALUE(B1:B3)","=CHAR(A1:A3+64)","=CODE(D1:D3)","=ROMAN(A1:A3)",
        "=ARABIC(F1:F3)","=CLEAN(CHAR(9)&D1:D3)","=FIXED(A1:A3;2)","=DOLLAR(A1:A3;1)"].iter().enumerate(){
        wb.fill_matrix(0,0,2+i as u32,f).unwrap();
    }
    assert!(matches!(wb.value_at(0,1,2),Value::Err(_)));
    for (a,t) in [("C1","17"),("C3","39"),("E2","66"),("F3","III"),("G3","3"),("H2","B"),("I2","2.00"),("J3","$3.0")] {
        assert_eq!(show(&wb,a),t,"{a}");
    }
    set(&mut wb,"A2","4");
    assert_eq!(show(&wb,"H2"),"D");
    let mut loaded=ods::load(&ods::save(&wb)).unwrap().wb;
    set(&mut loaded,"A2","5");
    assert_eq!(show(&loaded,"G2"),"5");
    assert_eq!(show(&loaded,"H2"),"E");
}

#[test]
fn s13_calendar_arrays_observe_leap_days_and_day_count_basis() {
    let mut wb=Workbook::new();
    for (a,v) in [("A1","2023"),("A2","2024"),("A3","2025")] {set(&mut wb,a,v);}
    for (i,f) in ["=DATE(A1:A3;2;1)","=EOMONTH(B1:B3;0)","=DAYS(C1:C3;B1:B3)",
        "=DAYSINMONTH(B1:B3)","=DAYSINYEAR(B1:B3)","=ISLEAPYEAR(B1:B3)","=EDATE(B1:B3;1)",
        "=DAYS360(B1:B3;H1:H3;1)","=MONTHS(B1:B3;H1:H3;0)","=YEARS(B1:B3;H1:H3;1)"].iter().enumerate(){
        wb.fill_matrix(0,0,1+i as u32,f).unwrap();
    }
    for (a,t) in [("D1","27"),("D2","28"),("E2","29"),("F2","366"),("G3","0"),("I2","30"),("J1","1"),("K3","0")] {
        assert_eq!(show(&wb,a),t,"{a}");
    }
    let mut book=ods::load(&ods::save(&wb)).unwrap().wb;
    set(&mut book,"A1","2028");
    assert_eq!(show(&book,"D1"),"28");
    assert_eq!(show(&book,"E1"),"29");
    assert_eq!(show(&book,"F1"),"366");
}

#[test]
fn s13_rounding_factorials_and_radix_array_functions_compose() {
    let mut wb=Workbook::new();
    for (a,v) in [("A1","1"),("A2","2"),("A3","3")] {set(&mut wb,a,v);}
    for (i,f) in ["=CEILING(A1:A3;2)","=FLOOR(A1:A3;2)","=FACT(A1:A3)","=FACTDOUBLE(A1:A3)",
        "=QUOTIENT(A1:A3;2)","=MRound(A1:A3;2)","=DELTA(A1:A3;2)","=GESTEP(A1:A3;2)",
        "=BASE(A1:A3;2;4)","=DECIMAL(J1:J3;2)","=SQRTPI(A1:A3)"].iter().enumerate(){
        wb.fill_matrix(0,0,1+i as u32,f).unwrap();
    }
    for (a,t) in [("B3","4"),("C1","0"),("D3","6"),("E3","3"),("F1","0"),("G3","4"),
        ("H2","1"),("I3","1"),("J3","0011"),("K2","2")] {assert_eq!(show(&wb,a),t,"{a}");}
    set(&mut wb,"A2","-1");
    assert!(matches!(wb.value_at(0,1,3),Value::Err(_)));
    assert_eq!(show(&wb,"D3"),"6");
    wb.undo().unwrap();
    let mut book=ods::load(&ods::save(&wb)).unwrap().wb;
    set(&mut book,"A2","5");
    assert_eq!(show(&book,"D2"),"120");
    assert_eq!(show(&book,"K2"),"5");
}

#[test]
fn s13_distribution_arrays_keep_local_errors_and_recalculate_inverse_pairs() {
    let mut wb=Workbook::new();
    for (a,v) in [("A1","1"),("A2","2"),("A3","3"),("B1","0.1"),("B2","0.5"),("B3","0.9")] {
        set(&mut wb,a,v);
    }
    for (i,f) in ["=NORMSDIST(A1:A3)","=NORMSINV(C1:C3)","=NORMDIST(A1:A3;0;1;1)",
        "=NORMINV(E1:E3;0;1)","=BINOMDIST(A1:A3;4;0.5;0)","=POISSON(A1:A3;2;1)",
        "=NORMSINV(B1:B3)"].iter().enumerate() {wb.fill_matrix(0,0,2+i as u32,f).unwrap();}
    for (a,v) in [("C1",0.841344746068),("D3",3.0),("F2",2.0),("G2",0.375),("H1",0.40600584971)]{
        let (r,c)=at(a);
        assert!(matches!(wb.value_at(0,r,c),Value::Num(n) if (n-v).abs()<1e-8),"{a} {}",show(&wb,a));
    }
    set(&mut wb,"B1","-1");
    assert!(matches!(wb.value_at(0,0,8),Value::Err(_)));
    assert_eq!(show(&wb,"I2"),"0");
    let mut loaded=ods::load(&ods::save(&wb)).unwrap().wb;
    set(&mut loaded,"A2","1");
    assert_eq!(show(&loaded,"G2"),"0.25");
}

#[test]
fn s13_condition_arrays_keep_aggregate_ranges_fixed_and_zip_criteria() {
    let mut wb=Workbook::new();
    for (a,v) in [("A1","West"),("A2","East"),("A3","East"),("A4","West"),("A5","South"),
        ("B1","12"),("B2","5"),("B3","3"),("B4","9"),("B5","1"),
        ("C1","1"),("C2","2"),("C3","1"),("C4","2"),("C5","1"),
        ("D1","West"),("D2","East"),("D3","South"),("E1","1"),("E2","2"),("E3","1")] {set(&mut wb,a,v);}
    for (i,f) in ["=COUNTIF(A1:A5;D1:D3)","=SUMIF(A1:A5;D1:D3;B1:B5)","=AVERAGEIF(A1:A5;D1:D3;B1:B5)",
        "=COUNTIFS(A1:A5;D1:D3;C1:C5;E1:E3)","=SUMIFS(B1:B5;A1:A5;D1:D3;C1:C5;E1:E3)",
        "=AVERAGEIFS(B1:B5;A1:A5;D1:D3;C1:C5;E1:E3)","=COUNTIF(B1:B5;\">\"&E1:E3)"].iter().enumerate() {
        wb.fill_matrix(0,0,6+i as u32,f).unwrap();
    }
    for (a,t) in [("G1","2"),("G3","1"),("H1","21"),("I1","10.5"),("J2","1"),("K1","12"),("L2","5"),("M1","4")] {
        assert_eq!(show(&wb,a),t,"{a}");
    }
    set(&mut wb,"E2","1");
    assert_eq!(show(&wb,"K2"),"3");
    set(&mut wb,"D2","Unlisted");
    assert!(matches!(wb.value_at(0,1,8),Value::Err(_)));
    assert_eq!(show(&wb,"H1"),"21");
    wb.undo().unwrap();
    let mut loaded=ods::load(&ods::save(&wb)).unwrap().wb;
    set(&mut loaded,"B3","8");
    assert_eq!(show(&loaded,"L2"),"8");
}

#[test]
fn s13_edit_one_complete_array_and_resize_without_clobbering_neighbours() {
    let mut wb=Workbook::new();
    for (a,v) in [("A1","1"),("A2","2"),("A3","3"),("C3","keep"),("E1","=SUM(C1:C3)")] {set(&mut wb,a,v);}
    wb.fill_matrix(0,0,2,"=A1:A2*3").unwrap();
    let base=Area{sheet:0,r1:0,c1:2,r2:1,c2:2};
    let before=wb.history();
    assert!(wb.replace_matrix(Area{r2:0,..base},"=A1:A2").is_err());
    assert!(wb.replace_matrix(base,"=A1:A3*4").is_err());
    assert!(wb.replace_matrix(base,"=C1:C2*4").is_err());
    assert_eq!(show(&wb,"C3"),"keep");
    assert_eq!(wb.history(),before);
    set(&mut wb,"C3","");
    wb.replace_matrix(base,"=A1:A3*4").unwrap();
    assert_eq!(show(&wb,"E1"),"24");
    wb.replace_matrix(Area{r2:2,..base},"=A1:A2*5").unwrap();
    assert_eq!(show(&wb,"C3"),"");
    assert_eq!(show(&wb,"E1"),"15");
    wb.undo().unwrap();
    assert_eq!(show(&wb,"E1"),"24");
    wb.undo().unwrap();
    assert_eq!(show(&wb,"E1"),"9");
    wb.redo().unwrap();
    let loaded=ods::load(&ods::save(&wb)).unwrap();
    assert_eq!(show(&loaded.wb,"E1"),"24");
}

#[test]
fn d452_measured_widths_are_one_atomic_and_reversible_choice() {
    let mut wb=Workbook::new();
    wb.resize_column(0,0,76).unwrap();
    let before=wb.history();
    assert!(wb.resize_selection(0,false,&[(0,160),(1,8193)]).is_err());
    assert!(wb.resize_selection(0,false,&[(0,160),(0,80)]).is_err());
    assert_eq!(wb.history(),before);
    assert_eq!(wb.widths[&(0,0)],76);
    wb.resize_selection(0,false,&[(0,240),(1,120)]).unwrap();
    assert_eq!(wb.widths[&(0,0)],240);
    assert_eq!(wb.widths[&(0,1)],120);
    wb.undo().unwrap();
    assert_eq!(wb.widths[&(0,0)],76);
    assert!(!wb.widths.contains_key(&(0,1)));
    wb.redo().unwrap();
    assert_eq!(wb.widths[&(0,1)],120);
}

#[test]
fn d212_autofill_checks_an_exact_preview_in_both_directions() {
    let mut wb=Workbook::new();
    for (a,t) in [("B3","6"),("B4","8"),("C3","=B3+1"),("C4","=B4+1")]{set(&mut wb,a,t);}
    let src=Area{sheet:0,r1:2,c1:1,r2:3,c2:2};
    let before=wb.history();
    let (trial,dst,text)=wb.autofill_preview(src,true,-2,false).unwrap();
    assert_eq!(text,"2\t=B1+1\n4\t=B2+1");
    assert_eq!(dst.r1,0);
    assert_eq!(show(&trial,"C2"),"5");
    assert_eq!(show(&wb,"C2"),"");
    assert!(wb.confirmed_autofill(src,true,-2,false,"other").is_err());
    assert_eq!(wb.history(),before);
    wb.confirmed_autofill(src,true,-2,false,&text).unwrap();
    assert_eq!(show(&wb,"B1"),"2");
    wb.undo().unwrap();
    assert_eq!(show(&wb,"B1"),"");
    let (_,_,copy)=wb.autofill_preview(src,false,2,true).unwrap();
    assert_eq!(copy,"6\t=D3+1\n8\t=D4+1");
    assert!(wb.autofill_preview(src,true,-5,false).is_err());
}

#[test]
fn d212_replacement_proposal_keeps_sparse_matches_literal_and_atomic() {
    let mut wb=Workbook::new();
    for (a,t) in [("A1","blue"),("C3","Blue"),("D3","=LEN(C3)"),("E1","unchanged")] {set(&mut wb,a,t);}
    let area=Area{sheet:0,r1:0,c1:0,r2:2,c2:2};
    let history=wb.history();
    assert!(wb.replace_text(area,"blue",&"x".repeat(32_768),4).is_err());
    assert_eq!(wb.history(),history);
    assert_eq!(wb.replace_text(area,"blue","=2+3",4).unwrap(),2);
    assert_eq!(show(&wb,"A1"),"=2+3");
    assert_eq!(show(&wb,"D3"),"4");
    wb.undo().unwrap();
    assert_eq!(show(&wb,"C3"),"Blue");
    assert_eq!(show(&wb,"E1"),"unchanged");
}

// Wayfinder Documentation pp. 572 and 816. Column preview and paste share the same field boundaries.
#[test]
fn text_to_columns_preserves_literal_fields_and_checks_the_entire_destination() {
    use calc_engine::delimited::split_column;
    let mut book = Workbook::new();
    set(&mut book, "A1", r#"North,"West, coast",003,12"#);
    set(&mut book, "A3", r#"South,"He said ""Hi""",=2+2,"9""#);
    let input = ar("A1:A3");
    let data = split_column(&book, input, ',', false).unwrap();
    assert_eq!(data, "'North\t'West, coast\t'003\t12\n\t\t\t\n'South\t'He said \"Hi\"\t'=2+2\t'9");
    assert!(split_column(&book, input, ',', true).unwrap().contains("\t'12\n"));
    assert!(split_column(&book, input, ';', false).is_err());
    set(&mut book, "D3", "keep");
    assert!(split_column(&book, input, ',', false).unwrap_err().contains("D3"));
    assert_eq!(show(&book, "D3"), "keep");
    book.undo().unwrap();
    for (r, line) in data.split('\n').enumerate() {
        for (c, field) in line.split('\t').enumerate() {
            book.set_deferred(0, r as u32, c as u32, field).unwrap();
        }
    }
    book.finish_edit();
    assert_eq!(show(&book, "C1"), "003");
    assert_eq!(show(&book, "C3"), "=2+2");
    assert!(!is_formula(&book, "C3"));
    assert!(matches!(book.cell(0, 0, 3), Some(Cell::Num(..))));
    assert!(matches!(book.cell(0, 2, 3), Some(Cell::Text(..))));
    book.undo().unwrap();
    assert_eq!(show(&book, "A1"), r#"North,"West, coast",003,12"#);
    for invalid in ["=1+1", "4", "a,\"unclosed", "a,\nnext", "a,\"b\"x"] {
        set(&mut book, "A2", invalid);
        assert!(split_column(&book, input, ',', false).is_err(), "{invalid}");
    }
}

#[test]
fn sheet_append_is_atomic_and_does_not_consume_the_previous_cell_edit() {
    let mut wb = Workbook::new();
    set(&mut wb, "A1", "7");
    for (n, name) in [(0, ""), (256, ""), (1, "Sheet1"), (1, "bad/name"), (2, "ambiguous")] {
        assert!(wb.append_blank_sheets(n, name).is_err());
        assert_eq!(wb.sheets.len(), 1);
    }
    assert_eq!(wb.append_blank_sheets(1, "Costs 2026").unwrap(), 1);
    wb.set_input(1, 0, 0, "=Sheet1.A1+2").unwrap();
    assert_eq!(wb.input_text(1, 0, 0), "=Sheet1.A1+2");
    wb.undo().unwrap();
    wb.undo().unwrap();
    assert_eq!(wb.sheets.len(), 1);
    assert_eq!(show(&wb, "A1"), "7");
    wb.redo().unwrap();
    wb.redo().unwrap();
    assert_eq!(wb.sheets[1].name, "Costs 2026");
    assert_eq!(wb.display_cell(wb.cell(1, 0, 0).unwrap()).0, "9");
    assert_eq!(wb.append_blank_sheets(2, "").unwrap(), 2);
    assert_eq!(wb.sheets[3].name, "Sheet4");
    wb.undo().unwrap();
    assert_eq!(wb.sheets.len(), 2);
    assert!(wb.append_blank_sheets(1, "costs 2026").is_err());
    wb.redo().unwrap();
    assert_eq!(wb.sheets.len(), 4);
    wb.undo().unwrap();
    wb.append_blank_sheets(1, "Summary").unwrap();
    assert!(wb.redo().is_none());
    let reopened = ods::load(&ods::save(&wb)).unwrap().wb;
    assert_eq!(reopened.sheets.len(), 3);
    assert_eq!(reopened.sheets[2].name, "Summary");
    assert_eq!(reopened.display_cell(reopened.cell(1, 0, 0).unwrap()).0, "9");
}

#[test]
fn template_download_and_ordinary_save_set_only_the_root_package_type() {
    let mime = "application/vnd.oasis.opendocument.spreadsheet";
    let template = format!("{mime}-template");
    let mut wb = Workbook::new();
    set(&mut wb, "A1", "7");
    set(&mut wb, "B1", "=A1+2");
    let bytes = ods::save_new_as(&wb, true).unwrap();
    let pkg = zip::Zip::open(&bytes).unwrap();
    assert_eq!(pkg.read("mimetype", 1024).unwrap().unwrap(), template.as_bytes());
    let content = pkg.read("content.xml", 1 << 20).unwrap().unwrap();
    let manifest = format!(r#"<manifest:manifest>
        <manifest:file-entry manifest:media-type="{template}" manifest:full-path="Object/"/>
        <manifest:file-entry manifest:media-type='{template}' manifest:full-path='/'/>
        </manifest:manifest>"#);
    let package = zip::write(&[
        ("mimetype", template.as_bytes(), true),
        ("META-INF/manifest.xml", manifest.as_bytes(), false),
        ("content.xml", &content, false),
        ("Object/readme.txt", b"keep", false),
    ]);
    let original = ods::Original { package, sheets: 1 };
    let mut book = ods::load(&original.package).unwrap().wb;
    set(&mut book, "A1", "9");
    let doc = ods::save_patched(&mut book, &original).unwrap();
    let pkg = zip::Zip::open(&doc).unwrap();
    assert_eq!(pkg.names().next(), Some("mimetype"));
    assert_eq!(pkg.read("mimetype", 1024).unwrap().unwrap(), mime.as_bytes());
    let xml = String::from_utf8(pkg.read("META-INF/manifest.xml", 1 << 20).unwrap().unwrap()).unwrap();
    assert!(xml.contains(&format!("media-type='{mime}'")));
    assert!(xml.contains(&format!("media-type=\"{template}\"")));
    assert_eq!(pkg.read("Object/readme.txt", 100).unwrap().unwrap(), b"keep");
    assert_eq!(show(&ods::load(&doc).unwrap().wb,"B1"), "11");
}

#[test]
fn change_case_keeps_formula_like_text_literal_and_recalculates_dependants() {
    let mut book = Workbook::new();
    set(&mut book, "A1", "Straße");
    set(&mut book, "A2", "'=sum(1;2)");
    set(&mut book, "A3", "8");
    set(&mut book, "B1", "=LEN(A1)");
    let area = ar("A1:B4");
    assert_eq!(book.change_case(area,0).unwrap(), 2);
    assert_eq!(show(&book,"A1"), "STRASSE");
    assert_eq!(show(&book,"A2"), "=SUM(1;2)");
    assert!(!is_formula(&book,"A2"));
    assert_eq!(show(&book,"A3"), "8");
    assert_eq!(show(&book,"B1"), "7");
    assert_eq!(book.change_case(area,0).unwrap(), 0);
    book.undo().unwrap();
    assert_eq!(show(&book,"B1"), "6");
    book.redo().unwrap();
    assert_eq!(show(&book,"B1"), "7");
    assert!(book.change_case(area,99).is_err());
    set(&mut book,"A1","Mixed");
    assert_eq!(book.change_case(ar("A1:A2"),2).unwrap(), 2);
    assert_eq!(show(&book,"A1"),"mIXED");
    set(&mut book,"A2",&"ß".repeat(16_384));
    assert!(book.change_case(area,0).is_err());
    assert_eq!(show(&book,"A1"),"mIXED");
}

#[test]
fn capitalization_uses_word_or_sentence_boundaries_without_changing_punctuation() {
    let mut book = Workbook::new();
    let original = "  aMY’s TWO-WAY BIKE! nEXT stop?";
    set(&mut book, "A1", original);
    let cell = ar("A1:A1");
    book.change_case(cell, 3).unwrap();
    assert_eq!(show(&book,"A1"),"  Amy’s Two-Way Bike! Next Stop?");
    book.undo().unwrap();
    book.change_case(cell, 4).unwrap();
    assert_eq!(show(&book,"A1"),"  Amy’s two-way bike! Next stop?");
    book.undo().unwrap();
    assert_eq!(show(&book,"A1"),original);
    set(&mut book,"A1","abc 23AB. ÉCOLE!");
    book.change_case(cell,4).unwrap();
    assert_eq!(show(&book,"A1"),"Abc 23ab. École!");
}

#[test]
fn sheet_visibility_preserves_shared_styles_and_formula_indices() {
    let body = r#"<office:document-content><office:automatic-styles>
        <style:style style:name="shared" style:family="table" style:master-page-name="Custom">
        <style:table-properties style:writing-mode="lr-tb" table:display="true"/></style:style>
        </office:automatic-styles><office:body><office:spreadsheet>
        <table:table table:name="Inputs" table:style-name="shared"><table:table-row><table:table-cell office:value-type="float" office:value="8"/></table:table-row></table:table>
        <table:table table:name="Report" table:style-name="shared"><table:table-row><table:table-cell table:formula="of:=[Inputs.A1]+1" office:value-type="float" office:value="9"/></table:table-row></table:table>
        </office:spreadsheet></office:body></office:document-content>"#;
    let original = ods::Original { package: package(body), sheets: 2 };
    let mut wb = ods::load(&original.package).unwrap().wb;
    assert!(wb.set_tab_hidden(0,true).is_ok());
    assert!(wb.set_tab_hidden(1,true).is_err());
    wb.undo().unwrap();
    assert!(!wb.sheets[0].tab_hidden);
    wb.redo().unwrap();
    let bytes = ods::save_patched(&mut wb,&original).unwrap();
    let saved = zip::Zip::open(&bytes).unwrap().read("content.xml",1<<20).unwrap().unwrap();
    assert_eq!(String::from_utf8(saved).unwrap().matches("style:master-page-name=\"Custom\"").count(),2);
    let mut copy = ods::load(&bytes).unwrap().wb;
    assert!(copy.sheets[0].tab_hidden && !copy.sheets[1].tab_hidden);
    assert_eq!(copy.display_cell(copy.cell(1,0,0).unwrap()).0,"9");
    copy.set_tab_hidden(0,false).unwrap();
    let again = ods::save_patched(&mut copy,&ods::Original{ package:bytes, sheets:2 }).unwrap();
    assert!(!ods::load(&again).unwrap().wb.sheets[0].tab_hidden);
    let protected = body.replace("<office:spreadsheet>",r#"<office:spreadsheet table:structure-protected="true">"#);
    let mut locked = ods::load(&package(&protected)).unwrap().wb;
    assert!(locked.set_tab_hidden(0,true).is_err());
    assert!(locked.append_blank_sheets(1,"").is_err());
    assert!(locked.rename_sheet(1,"Budget").is_err());
}

#[test]
fn tab_color_round_trips_on_a_hidden_sheet_and_can_be_cleared() {
    let mut wb = Workbook::new();
    wb.add_sheet("Other").unwrap();
    wb.set_tab_color(0,Some(0)).unwrap();
    wb.set_tab_color(1,Some(0x126ac9)).unwrap();
    wb.set_tab_hidden(1,true).unwrap();
    assert!(wb.set_tab_color(1,Some(0x1000000)).is_err());
    let original = ods::Original { package:ods::save(&wb), sheets:2 };
    let mut copy=ods::load(&original.package).unwrap().wb;
    assert_eq!(copy.sheets[0].tab_color,Some(0));
    assert_eq!(copy.sheets[1].tab_color,Some(0x126ac9));
    assert!(copy.sheets[1].tab_hidden);
    copy.set_tab_color(1,None).unwrap();
    copy.undo().unwrap();
    assert_eq!(copy.sheets[1].tab_color,Some(0x126ac9));
    copy.redo().unwrap();
    let bytes=ods::save_patched(&mut copy,&original).unwrap();
    let reopened=ods::load(&bytes).unwrap().wb;
    assert_eq!(reopened.sheets[0].tab_color,Some(0));
    assert_eq!(reopened.sheets[1].tab_color,None);
    assert!(reopened.sheets[1].tab_hidden);
}

#[test]
fn fixed_positions_count_characters_and_validate_all_breaks() {
    use calc_engine::delimited::split_fixed;
    let mut wb = Workbook::new();
    set(&mut wb,"A1","Å⚙𐐀00327");
    set(&mut wb,"A2","OK");
    set(&mut wb,"A3","ABCxyz=1+3");
    let area=ar("A1:A3");
    let fields = split_fixed(&wb,area,"3, 6",false).unwrap();
    assert_eq!(fields,"'Å⚙𐐀\t'003\t27\n'OK\t\t\n'ABC\t'xyz\t'=1+3");
    assert!(split_fixed(&wb,area,"3,6",true).unwrap().contains("\t'27\n"));
    for invalid in ["", "0", "2,2", "2,1", "4,", "3,x", "99", "32767"] {
        assert!(split_fixed(&wb,area,invalid,false).is_err());
    }
    set(&mut wb,"C3","keep");
    assert!(split_fixed(&wb,area,"3,6",false).unwrap_err().contains("C3"));
    assert_eq!(show(&wb,"C3"),"keep");
}

#[test]
fn split_field_modes_check_only_the_projected_columns() {
    use calc_engine::delimited::split_fields;
    let mut wb = Workbook::new();
    set(&mut wb,"A1","abc,742,7");
    set(&mut wb,"A2","def,42,");
    set(&mut wb,"C1","keep");
    let src=ar("A1:A2");
    let run=|modes,project| split_fields(&wb,src,',',"",false,modes,project);
    assert_eq!(run("ntn",false).unwrap(),"'abc\t'742\t7\n'def\t'42\t");
    assert!(run("ntn",true).unwrap_err().contains("C1"));
    assert_eq!(run("-tn",true).unwrap(),"'742\t7\n'42\t");
    assert_eq!(run("--n",true).unwrap(),"7\n");
    assert!(run("---",true).is_err());
    assert_eq!(show(&wb,"C1"),"keep");
}

#[test]
fn selection_list_uses_only_distinct_text_in_the_current_column() {
    let mut wb=Workbook::new();
    for (cell,value) in [("A1","Zulu"),("A2","Alpha"),("A3","Alpha"),("A4","7"),
                         ("A5","=\"Ignore\""),("B1","Outside"),("A50000","'=A4+1")] {
        set(&mut wb,cell,value);
    }
    assert_eq!(wb.column_choices(0,7,0).unwrap(),vec!["=A4+1","Alpha","Zulu"]);
    assert!(wb.column_choices(0,1,0).is_err());
    assert!(wb.column_choices(0,7,2).unwrap().is_empty());
    wb.sheets[0].protected=true;
    assert!(wb.column_choices(0,7,0).is_err());
}

#[test]
fn inserted_lines_keep_authored_and_imported_validation_when_saved() {
    use calc_engine::workbook::{LineOp,cell_key};
    let rule = "cell-content-is-whole-number() and cell-content-is-between(1,10)";
    let mut wb=Workbook::new();
    set(&mut wb,"A1","3");
    wb.set_validation(ar("A1:A1"),rule).unwrap();
    let original=ods::Original {package:ods::save(&wb),sheets:1};
    let insert=|rows| LineOp {sheet:0,rows,at:1,n:2,insert:true};
    wb.edit_lines(insert(true)).unwrap();
    wb.edit_lines(insert(false)).unwrap();
    assert_eq!(wb.validations.len(),9);
    wb.undo().unwrap();
    assert_eq!(wb.validations.len(),3);
    wb.redo().unwrap();
    assert_eq!(wb.validations[&cell_key(0,2,2)].condition,rule);
    let mut loaded=ods::load(&original.package).unwrap().wb;
    loaded.edit_lines(insert(true)).unwrap();
    loaded.edit_lines(insert(false)).unwrap();
    set(&mut loaded,"B2","4");
    let result=ods::save_patched(&mut loaded,&original).unwrap();
    let zip=zip::Zip::open(&result).unwrap();
    let xml=String::from_utf8(zip.read("content.xml",1<<20).unwrap().unwrap()).unwrap();
    assert!(xml.matches("table:content-validation-name=").count()>=6, "{}",xml);
    let history=wb.history();
    assert!(wb.edit_lines(LineOp {n:100_000,..insert(true)}).is_err());
    assert_eq!(wb.history(),history);
    assert_eq!(show(&wb,"A1"),"3");
}

#[test]
fn d212_notes_follow_partial_and_whole_line_edits_without_copying() {
    use calc_engine::workbook::{cell_key,LineOp};
    let mut wb=Workbook::new();
    wb.comment(0,10,2,"Empty input").unwrap();
    wb.shift_cells(ar("C3:C4"),true,true).unwrap();
    assert_eq!(wb.comments[&cell_key(0,12,2)].text,"Empty input");
    wb.undo().unwrap();
    assert!(wb.comments.contains_key(&cell_key(0,10,2)));
    wb.redo().unwrap();
    wb.comment(0,1048575,2,"Edge").unwrap();
    assert!(wb.shift_cells(ar("C1:C1"),true,true).is_err());
    let input=sheet_xml(r#"<table:table-row><table:table-cell office:value-type="float" office:value="4">
        <office:annotation><dc:creator>Sam</dc:creator><dc:date>2026-10-01</dc:date><text:p>Original</text:p></office:annotation>
        <text:p>4</text:p></table:table-cell></table:table-row>"#);
    let original=ods::Original{package:package(&input),sheets:1};
    let mut copy=ods::load(&original.package).unwrap().wb;
    copy.shift_cells(ar("A1:A1"),true,true).unwrap();
    copy.edit_lines(LineOp{sheet:0,rows:false,at:0,n:1,insert:true}).unwrap();
    copy.comment(0,1,1,"Revised").unwrap();
    let xml=|wb:&mut Workbook|{
        let bytes=ods::save_patched(wb,&original).unwrap();
        String::from_utf8(zip::Zip::open(&bytes).unwrap().read("content.xml",1<<20).unwrap().unwrap()).unwrap()
    };
    let saved=xml(&mut copy);
    assert_eq!(saved.matches("<office:annotation").count(),1);
    assert!(saved.contains("<dc:creator>Sam</dc:creator>") && saved.contains("Revised"));
    assert!(!saved.contains("Original"));
    copy.shift_cells(ar("B2:B2"),false,false).unwrap();
    assert!(!xml(&mut copy).contains("office:annotation"));
    copy.undo().unwrap();
    assert!(xml(&mut copy).contains("Revised"));
}

#[test]
fn leading_rows_inherit_validity_but_leading_columns_do_not() {
    use calc_engine::workbook::{LineOp,cell_key};
    let mut wb=Workbook::new();
    wb.set_validation(ar("A1:B1"),"cell-content-is-between(1,10)").unwrap();
    wb.comment(0,0,0,"Keep with A1").unwrap();
    wb.edit_lines(LineOp{sheet:0,rows:true,at:0,n:2,insert:true}).unwrap();
    assert_eq!(wb.validations.len(),6);
    assert_eq!(wb.comments.len(),1);
    assert!(wb.comments.contains_key(&cell_key(0,2,0)));
    wb.edit_lines(LineOp{sheet:0,rows:false,at:0,n:1,insert:true}).unwrap();
    assert_eq!(wb.validations.len(),6);
    assert!(!wb.validations.contains_key(&cell_key(0,0,0)));
    assert!(wb.validations.contains_key(&cell_key(0,0,1)));
    wb.undo().unwrap();
    wb.undo().unwrap();
    assert_eq!(wb.validations.len(),2);
    wb.redo().unwrap();
    assert_eq!(wb.validations.len(),6);
}

#[test]
fn validity_moves_with_shifted_cells_and_reuses_the_original_definition() {
    use calc_engine::workbook::cell_key;
    let mut wb=Workbook::new();
    let rule="cell-content-is-whole-number() and cell-content-is-between(1,10)";
    wb.set_validation(ar("A1:A3"),rule).unwrap();
    wb.set_validation(ar("A20:A20"),rule).unwrap();
    set(&mut wb,"A1","2");
    set(&mut wb,"A2","4");
    let original=ods::Original{package:ods::save(&wb),sheets:1};
    wb.shift_cells(ar("A2:A2"),true,true).unwrap();
    for r in [0,1,2,3,20] {
        assert_eq!(wb.validations[&cell_key(0,r,0)].condition,rule);
    }
    wb.undo().unwrap();
    assert_eq!(wb.validations.len(),4);
    wb.redo().unwrap();
    assert_eq!(show(&wb,"A3"),"4");
    let mut input=ods::load(&original.package).unwrap().wb;
    input.shift_cells(ar("A2:A2"),true,true).unwrap();
    input.shift_cells(ar("A3:A3"),false,true).unwrap();
    let saved=ods::save_patched(&mut input,&original).unwrap();
    let xml=String::from_utf8(zip::Zip::open(&saved).unwrap().read("content.xml",1<<20).unwrap().unwrap()).unwrap();
    assert_eq!(xml.matches("<table:content-validation ").count(),1);
    assert_eq!(xml.matches("table:content-validation-name=").count(),5);
    assert_eq!(show(&ods::load(&saved).unwrap().wb,"B3"),"4");
}

#[test]
fn line_insertion_does_not_drop_notes_beyond_the_last_data_value() {
    use calc_engine::workbook::LineOp;
    let mut wb=Workbook::new();
    wb.comment(0,1048575,3,"Last row").unwrap();
    wb.comment(0,1,1023,"Last column").unwrap();
    let original=ods::Original { package:ods::save(&wb),sheets:1 };
    let mut opened=ods::load(&original.package).unwrap().wb;
    let line=|rows|LineOp{sheet:0,rows,at:0,n:1,insert:true};
    for book in [&mut wb,&mut opened] {
        let history=book.history();
        for rows in [true,false] {
            assert!(book.edit_lines(line(rows)).unwrap_err().contains("comment"));
            assert_eq!(book.history(),history);
            assert!(!book.structure_changed());
        }
        book.comment(0,1048575,3,"").unwrap();
        book.edit_lines(line(true)).unwrap();
        book.undo().unwrap();
        book.undo().unwrap();
        assert!(book.edit_lines(line(true)).is_err());
    }
    let mut shifted=Workbook::new();
    shifted.comment(0,1048574,3,"Moved to edge").unwrap();
    let raw=ods::save(&shifted);
    let mut copy=ods::load(&raw).unwrap().wb;
    copy.shift_cells(ar("D1:D1"),true,true).unwrap();
    assert!(copy.edit_lines(line(true)).is_err());
}

#[test]
fn list_sources_expand_and_follow_shifts_even_if_the_target_is_on_another_sheet() {
    use calc_engine::workbook::{cell_key,LineOp};
    let mut book=Workbook::new();
    book.add_sheet("Review").unwrap();
    for (a,v) in [("A1","Red"),("A2","Blue"),("A3","Green")] { set(&mut book,a,v); }
    let target=Area {sheet:1,..ar("D2:D2")};
    let key=cell_key(1,1,3);
    let initial="cell-content-is-in-list([$Sheet1.$A$1:.$A$3])";
    book.set_validation(target,initial).unwrap();
    let file=ods::Original{package:ods::save(&book),sheets:2};
    book.shift_cells(ar("A2:A2"),true,true).unwrap();
    assert!(book.validations[&key].condition.ends_with(".$A$4])"));
    book.undo().unwrap();
    assert_eq!(book.validations[&key].condition,initial);
    book.redo().unwrap();
    book.shift_cells(ar("A1:A1"),true,false).unwrap();
    assert_eq!(book.validations[&key].condition,initial);
    let mut loaded=ods::load(&file.package).unwrap().wb;
    loaded.shift_cells(ar("A2:A2"),true,true).unwrap();
    loaded.edit_lines(LineOp{sheet:0,rows:false,at:0,n:1,insert:true}).unwrap();
    loaded.shift_cells(ar("B1:B1"),true,true).unwrap();
    let saved=ods::save_patched(&mut loaded,&file).unwrap();
    let xml=String::from_utf8(zip::Zip::open(&saved).unwrap().read("content.xml",1<<20).unwrap().unwrap()).unwrap();
    assert!(xml.contains("cell-content-is-in-list([$Sheet1.$B$2:.$B$5])"));
    let mut broken=Workbook::new();
    broken.set_validation(ar("C1:C1"),"cell-content-is-in-list([$'Sheet1'.$A$1:.$A$2])").unwrap();
    broken.shift_cells(ar("A1:A2"),true,false).unwrap();
    assert_eq!(broken.validations[&cell_key(0,0,2)].condition,
        "cell-content-is-in-list([$Sheet1.$A$#REF!:.$A$#REF!])");
}

#[test]
fn sparse_shift_limits_are_local_to_the_affected_columns_or_rows() {
    let mut book=Workbook::new();
    for (cell,value) in [("A1","4"),("A2","8"),("A3","=A2+3"),("B1048576","99"),("AMJ6","120"),("D1","=A2+1")] {
        set(&mut book,cell,value);
    }
    book.shift_cells(ar("A2:A2"),true,true).unwrap();
    book.shift_cells(ar("A1:A1"),false,true).unwrap();
    assert_eq!(show(&book,"A4"),"11");
    assert_eq!(typed(&book,"E1"),"=A3+1");
    assert_eq!(show(&book,"B1048576"),"99");
    assert_eq!(show(&book,"AMJ6"),"120");
    let history=book.history();
    assert!(book.shift_cells(ar("B1:B1"),true,true).is_err());
    assert!(book.shift_cells(ar("B6:B6"),false,true).is_err());
    assert_eq!(book.history(),history);
    book.undo().unwrap();
    book.undo().unwrap();
    assert_eq!(show(&book,"A2"),"8");
    assert_eq!(typed(&book,"D1"),"=A2+1");
}

#[test]
fn logical_array_functions_keep_boolean_results_and_refresh_each_member() {
    let mut wb=Workbook::new();
    for (a,value) in [("A1","0"),("A2","1"),("A3","2.75"),("A4","-3")] {set(&mut wb,a,value);}
    for (i,f) in ["=NOT(A1:A4)","=ISEVEN(A1:A4)","=ISODD(A1:A4)","=NOT(A1:A4>1)"].iter().enumerate(){
        wb.fill_matrix(0,0,i as u32+1,f).unwrap();
    }
    for (a,v) in [("B1","TRUE"),("B2","FALSE"),("C3","TRUE"),("D4","TRUE"),("E3","FALSE")] {
        assert_eq!(show(&wb,a),v,"{a}");
    }
    set(&mut wb,"A2","4");
    assert_eq!(show(&wb,"C2"),"TRUE");
    wb.undo().unwrap();
    assert_eq!(show(&wb,"C2"),"FALSE");
    let mut reopened=ods::load(&ods::save(&wb)).unwrap().wb;
    set(&mut reopened,"A4","2");
    assert_eq!(show(&reopened,"D4"),"FALSE");
}

#[test]
fn choose_matrix_selects_only_the_requested_cell_or_branch() {
    let mut book=Workbook::new();
    for (cell,value) in [("A1","1"),("A2","2"),("A3","4"),("A4","0"),("B1","East"),("B2","West")] {
        set(&mut book,cell,value);
    }
    book.fill_matrix(0,0,2,"=CHOOSE(A1:A4;B1:B4;42;1/0)").unwrap();
    assert_eq!(show(&book,"C1"),"East");
    assert_eq!(show(&book,"C2"),"42");
    for n in ["C3","C4"] {assert_eq!(show(&book,n),"Err:502");}
    set(&mut book,"A2","1");
    assert_eq!(show(&book,"C2"),"West");
    book.undo().unwrap();
    assert_eq!(show(&book,"C2"),"42");
    book.fill_matrix(0,0,3,"=CHOOSE(1;A1:A4;1/0)").unwrap();
    assert_eq!(show(&book,"D2"),"2");
    let mut saved=ods::load(&ods::save(&book)).unwrap().wb;
    set(&mut saved,"A2","3");
    assert!(matches!(saved.value_at(0,1,2),Value::Err(_)));
    assert_eq!(show(&saved,"C1"),"East");
}

#[test]
fn order_statistics_accept_selector_arrays_without_slicing_the_population() {
    let mut wb=Workbook::new();
    for (i,v) in ["40","10","30","50","20"].iter().enumerate(){
        wb.set_input(0,i as u32,0,v).unwrap();
    }
    for (i,v) in ["1","2","3","4"].iter().enumerate(){
        wb.set_input(0,i as u32,1,v).unwrap();
    }
    for (col,f) in ["=LARGE(A1:A5;B1:B4)","=SMALL(A1:A5;B1:B4)","=QUARTILE(A1:A5;B1:B4)",
                    "=PERCENTILE(A1:A5;B1:B4/4)","=PERCENTRANK(A1:A5;B1:B4*10)"].iter().enumerate(){
        wb.fill_matrix(0,0,col as u32+2,f).unwrap();
    }
    for (a,v) in [("C1","50"),("D2","20"),("E4","50"),("F3","40"),("G2","0.25")] {
        assert_eq!(show(&wb,a),v,"{a}");
    }
    set(&mut wb,"B2","9");
    assert!(matches!(wb.value_at(0,1,2),Value::Err(_)));
    assert_eq!(show(&wb,"C3"),"30");
    wb.undo().unwrap();
    let mut saved=ods::load(&ods::save(&wb)).unwrap().wb;
    set(&mut saved,"A4","90");
    assert_eq!(show(&saved,"C1"),"90");
    assert_eq!(show(&saved,"F4"),"90");
}

#[test]
fn row_and_column_native_arrays_use_single_axes_and_broadcast_crosswise() {
    let mut book=Workbook::new();
    set(&mut book,"A1","10");
    book.fill_matrix(0,0,5,"=ROW(B2:D4)").unwrap();
    book.fill_matrix(0,0,10,"=COLUMN(B2:D4)").unwrap();
    book.fill_matrix(0,0,15,"=ROW(B2:D4)+COLUMN(B2:D4)").unwrap();
    book.fill_matrix(0,0,20,"=ROW(B2:D4)+A1").unwrap();
    for (at,v) in [("F1","2"),("F3","4"),("G1",""),("K1","2"),("M1","4"),("K2",""),
        ("P1","4"),("P3","6"),("R1","6"),("R3","8"),("U3","14")] {
        assert_eq!(show(&book,at),v,"{at}");
    }
    let mut saved=ods::load(&ods::save(&book)).unwrap().wb;
    set(&mut saved,"A1","20");
    assert_eq!(show(&saved,"U2"),"23");
    saved.undo().unwrap();
    assert_eq!(show(&saved,"U2"),"13");
}

#[test]
fn depreciation_arrays_recalculate_periods_and_keep_invalid_entries_local() {
    let mut book=Workbook::new();
    for (i,n) in ["1","2","3"].iter().enumerate() {
        book.set_input(0,i as u32,0,n).unwrap();
    }
    for (index,f) in ["=SLN(A1:A3*1000;0;10)","=SYD(2000;20;10;A1:A3)",
        "=DB(2000;20;10;A1:A3)","=DDB(2000;20;10;A1:A3;2)","=VDB(2000;20;10;0;A1:A3;2;1)"].iter().enumerate() {
        book.fill_matrix(0,0,index as u32+1,f).unwrap();
    }
    for (col,row,n) in [(1,1,200.0),(2,1,324.0),(3,1,465.678),(4,1,320.0),(5,1,720.0)] {
        assert!(matches!(book.value_at(0,row,col),Value::Num(v) if (v-n).abs()<1e-8));
    }
    set(&mut book,"A2","0");
    assert!(matches!(book.value_at(0,1,4),Value::Err(_)));
    assert_eq!(show(&book,"E1"),"400");
    book.undo().unwrap();
    let mut copy=ods::load(&ods::save(&book)).unwrap().wb;
    set(&mut copy,"A1","2");
    assert_eq!(show(&copy,"C1"),"324");
}

#[test]
fn conversion_arrays_keep_leading_zeroes_and_do_not_spread_bad_digits() {
    let mut wb=Workbook::new();
    for (a,x) in [("A1","7"),("A2","15"),("A3","-1"),("B1","'00101"),("B2","'201"),("B3","'1111111111")] {
        set(&mut wb,a,x);
    }
    for (i,f) in ["=DEC2BIN(A1:A3;8)","=DEC2HEX(A1:A3;4)","=BIN2DEC(B1:B3)","=OCT2DEC(DEC2OCT(A1:A3))"].iter().enumerate() {
        wb.fill_matrix(0,0,2+i as u32,f).unwrap();
    }
    for (a,x) in [("C1","00000111"),("C3","1111111111"),("D2","000F"),("D3","FFFFFFFFFF"),
                  ("E1","5"),("E3","-1"),("F1","7"),("F3","-1")] {
        assert_eq!(show(&wb,a),x,"{a}");
    }
    assert!(matches!(wb.value_at(0,1,4),Value::Err(_)));
    set(&mut wb,"B2","'101");
    assert_eq!(show(&wb,"E2"),"5");
    let mut loaded=ods::load(&ods::save(&wb)).unwrap().wb;
    set(&mut loaded,"A2","10");
    assert_eq!(show(&loaded,"D2"),"000A");
}

#[test]
fn rank_arrays_share_ties_and_support_per_row_order_and_missing_keys() {
    let mut book=Workbook::new();
    for (i,value) in ["50","30","30","40","-10"].iter().enumerate() {
        book.set_input(0,i as u32,0,value).unwrap();
        book.set_input(0,i as u32,1,if i%2==0 {"1"} else {"0"}).unwrap();
    }
    set(&mut book,"A6","35");
    book.fill_matrix(0,0,2,"=RANK(A1:A6;A1:A5)").unwrap();
    book.fill_matrix(0,0,3,"=RANK(A1:A5;A1:A5;B1:B5)").unwrap();
    for (a,v) in [("C1","1"),("C2","3"),("C3","3"),("C5","5"),("C6","#N/A"),("D1","5"),("D2","3"),("D3","2"),("D5","1")] {
        assert_eq!(show(&book,a),v,"{a}");
    }
    set(&mut book,"A2","70");
    assert_eq!(show(&book,"C2"),"1");
    assert_eq!(show(&book,"C3"),"4");
    book.undo().unwrap();
    assert_eq!(show(&book,"C2"),"3");
    let mut saved=ods::load(&ods::save(&book)).unwrap().wb;
    set(&mut saved,"B2","1");
    assert_eq!(show(&saved,"D2"),"2");
}

#[test]
fn forecast_array_uses_one_model_for_all_targets_and_refreshes_the_fit() {
    let mut wb=Workbook::new();
    for i in 0..5 {
        wb.set_input(0,i,0,&(i+1).to_string()).unwrap();
        wb.set_input(0,i,1,&(i*3+5).to_string()).unwrap();
    }
    wb.fill_matrix(0,0,2,"=FORECAST(A1:A5+1;B1:B5;A1:A5)").unwrap();
    assert_eq!(show(&wb,"C1"),"8");
    assert_eq!(show(&wb,"C5"),"20");
    set(&mut wb,"B5","22");
    assert_eq!(show(&wb,"C5"),"24");
    wb.undo().unwrap();
    assert_eq!(show(&wb,"C5"),"20");
    let mut copy=ods::load(&ods::save(&wb)).unwrap().wb;
    set(&mut copy,"B5","22");
    assert_eq!(show(&copy,"C3"),"16");
    set(&mut copy,"E1","5");
    set(&mut copy,"E2","5");
    copy.fill_matrix(0,0,5,"=FORECAST(A1:A5;B1:B2;E1:E2)").unwrap();
    for r in 0..5 {assert!(matches!(copy.value_at(0,r,5),Value::Err(_)));}
}

#[test]
fn concatenate_arrays_share_operator_coercion_and_keep_text_typed() {
    let mut wb=Workbook::new();
    for (a,v) in [("A1","7"),("A2","9"),("A3","=1/0"),("B1","Blue"),("B2","'002"),("B3","Keep")] {
        set(&mut wb,a,v);
    }
    wb.fill_matrix(0,0,2,"=CONCATENATE(B1:B3;\"-\";A1:A3)").unwrap();
    wb.fill_matrix(0,0,3,"=B1:B3&\"-\"&A1:A3").unwrap();
    assert_eq!(show(&wb,"C1"),"Blue-7");
    assert_eq!(show(&wb,"C2"),"002-9");
    assert!(matches!(wb.value_at(0,2,2),Value::Err(_)));
    for r in 1..=3 {assert_eq!(show(&wb,&format!("C{r}")),show(&wb,&format!("D{r}")));}
    let mut loaded=ods::load(&ods::save(&wb)).unwrap().wb;
    set(&mut loaded,"B1","Purple");
    assert_eq!(show(&loaded,"C1"),"Purple-7");
}

#[test]
fn address_uses_r1c1_offsets_and_escapes_sheet_names() {
    let mut wb=Workbook::new();
    for (expr,value) in [
        ("=ADDRESS(2;3;1;0)","R2C3"),("=ADDRESS(2;3;2;0)","R2C[3]"),
        ("=ADDRESS(2;3;3;0)","R[2]C3"),("=ADDRESS(2;3;4;0)","R[2]C[3]"),
        ("=ADDRESS(0;0;4;0)","RC"),("=ADDRESS(-2;-1;4;0)","R[-2]C[-1]"),
        ("=ADDRESS(2;3;1;0;\"North west\")","'North west'!R2C3"),
        ("=ADDRESS(2;3;4;1;\"O'Brien\")","'O''Brien'.C2"),
        ("=ADDRESS(2;3;1;1;\"\")","$C$2"),
        ("=ADDRESS(2;3;8;0)","R[2]C[3]"),("=ADDRESS(2;3;9;0)","#VALUE!"),
    ] {
        set(&mut wb,"D4",expr);
        assert_eq!(show(&wb,"D4"),value,"{expr}");
    }
    set(&mut wb,"C2","9");
    set(&mut wb,"D4","=INDIRECT(ADDRESS(-2;-1;4;0);0)");
    assert_eq!(show(&wb,"D4"),"9");
    let mut saved=ods::load(&ods::save(&wb)).unwrap().wb;
    set(&mut saved,"C2","15");
    assert_eq!(show(&saved,"D4"),"15");
}

#[test]
fn distribution_arrays_reuse_scalar_rules_and_report_member_errors() {
    let mut wb = Workbook::new();
    for (cell, value) in [("A1","1"),("A2","2"),("A3","3"),("B1","2"),("B2","0"),("B3","4")] {
        set(&mut wb, cell, value);
    }
    wb.fill_matrix(0, 0, 2, "=CHIDIST(A1:A3;B1:B3)").unwrap();
    assert_eq!(show(&wb, "C2"), "Err:502");
    assert!(matches!(wb.value_at(0, 2, 2), Value::Num(_)));
    set(&mut wb, "B2", "2");
    assert!(matches!(wb.value_at(0, 1, 2), Value::Num(p) if (p - (-1.0_f64).exp()).abs() < 1e-10));
    wb.undo().unwrap();
    assert_eq!(show(&wb, "C2"), "Err:502");
    wb.redo().unwrap();
    let mut reopened = ods::load(&ods::save(&wb)).unwrap().wb;
    set(&mut reopened, "A2", "4");
    assert!(matches!(reopened.value_at(0, 1, 2), Value::Num(p) if (p - (-2.0_f64).exp()).abs() < 1e-10));
}

#[test]
fn iteration_setting_is_one_reversible_recalculation_and_validates_before_change() {
    use calc_engine::workbook::IterationSettings;
    let mut wb = Workbook::new();
    set(&mut wb, "A1", "=(B1+10)/2");
    set(&mut wb, "B1", "=A1/2");
    set(&mut wb, "C1", "=A1+B1");
    assert_eq!(show(&wb, "C1"), "Err:522");
    let enabled = Some(IterationSettings { steps: 200, tolerance: 1e-9 });
    let history = wb.history();
    assert!(wb.set_iteration(enabled).unwrap() >= 3);
    assert!(matches!(wb.value_at(0, 0, 2), Value::Num(x) if (x-10.0).abs() < 1e-7));
    assert_eq!(wb.set_iteration(enabled).unwrap(), 0);
    assert_eq!(wb.history().0, history.0+1);
    wb.undo().unwrap();
    assert_eq!(show(&wb, "A1"), "Err:522");
    for (steps, tolerance) in [(0,0.1),(10001,0.1),(4,-1.0),(4,f64::NAN),(4,f64::INFINITY)] {
        assert!(wb.set_iteration(Some(IterationSettings { steps, tolerance })).is_err());
    }
    wb.redo().unwrap();
    let reopened = ods::load(&ods::save(&wb)).unwrap();
    assert_eq!(reopened.wb.iteration, enabled);
    wb.set_iteration(None).unwrap();
    assert_eq!(show(&wb, "B1"), "Err:522");
}

#[test]
fn imported_iteration_edits_preserve_other_calculation_settings() {
    use calc_engine::workbook::IterationSettings;
    for settings in [
        "",
        r#"<table:calculation-settings table:case-sensitive="false"/>"#,
        r#"<table:calculation-settings table:case-sensitive="false"><table:null-date table:date-value="1904-01-01"/></table:calculation-settings>"#,
        r#"<table:calculation-settings table:case-sensitive="false"><!--keep--><table:iteration table:status="enable" table:steps="4" ext:a="1"></table:iteration></table:calculation-settings>"#,
    ] {
        let body = sheet_xml("<table:table-row/>").replace("<table:table ", &format!("{settings}<table:table "));
        let original = ods::Original { package: package(&body), sheets: 1 };
        let mut wb = ods::load(&original.package).unwrap().wb;
        let old = (wb.iteration,wb.case_sensitive,wb.null_date);
        let next = Some(IterationSettings { steps: 220, tolerance: 0.005 });
        wb.set_iteration(next).unwrap();
        let saved = ods::save_patched(&mut wb, &original).unwrap();
        let reopened = ods::load(&saved).unwrap().wb;
        assert_eq!((reopened.iteration,reopened.case_sensitive,reopened.null_date), (next,old.1,old.2));
        let bytes = zip::Zip::open(&saved).unwrap().read("content.xml",1_000_000).unwrap().unwrap();
        let xml = String::from_utf8(bytes).unwrap();
        assert_eq!(xml.matches("<table:iteration ").count(),1);
        if settings.contains("ext:a") { assert!(xml.contains("<!--keep-->") && xml.contains("ext:a=\"1\"")); }
        wb.undo().unwrap();
        assert_eq!(ods::load(&ods::save_patched(&mut wb,&original).unwrap()).unwrap().wb.iteration, old.0);
        wb.redo().unwrap();
        wb.set_iteration(None).unwrap();
        assert!(ods::load(&ods::save_patched(&mut wb,&original).unwrap()).unwrap().wb.iteration.is_none());
    }
}

#[test]
fn comparison_and_criteria_options_recalculate_and_undo_together() {
    use calc_engine::workbook::{CriteriaPattern, IterationSettings, MatchOptions};
    let mut wb = Workbook::new();
    for (a,v) in [("A1","Red"), ("A2","red"), ("A3","Redwood"), ("A4","red.*"),
        ("B1","=A1=A2"), ("B2","=EXACT(A1;A2)"), ("B3",r#"=COUNTIF(A1:A4;"red")"#),
        ("B4",r#"=COUNTIF(A1:A4;"Red.*")"#)] { set(&mut wb,a,v); }
    let values = |w:&Workbook| ["B1","B2","B3","B4"].map(|a| show(w,a));
    let defaults = values(&wb);
    assert_eq!(defaults,["FALSE","FALSE","2","4"]);
    let literal = MatchOptions {case_sensitive:false, whole_cell:false, pattern:CriteriaPattern::Literal};
    let cycles = Some(IterationSettings {steps:120, tolerance:0.002});
    wb.set_calculation(cycles, literal).unwrap();
    assert_eq!(values(&wb),["TRUE","FALSE","4","1"]);
    wb.undo().unwrap();
    assert_eq!(values(&wb),defaults);
    assert!(wb.iteration.is_none());
    wb.redo().unwrap();
    let original = ods::Original {package:ods::save(&wb),sheets:1};
    let mut loaded = ods::load(&original.package).unwrap().wb;
    assert_eq!(loaded.match_options(),literal);
    assert_eq!(loaded.iteration,cycles);
    loaded.set_calculation(cycles,Workbook::new().match_options()).unwrap();
    let again = ods::load(&ods::save_patched(&mut loaded,&original).unwrap()).unwrap().wb;
    assert_eq!(values(&again), defaults);
    assert_eq!(again.iteration,cycles);
}

#[test]
fn match_options_preserve_foreign_attributes_and_work_without_a_settings_element() {
    use calc_engine::workbook::{CriteriaPattern, MatchOptions};
    for attrs in ["",r#"<table:calculation-settings ext:keep="yes" table:use-wildcards="true"/>"#] {
        let body = sheet_xml("<table:table-row/>").replace("<table:table ",&format!("{attrs}<table:table "));
        let original = ods::Original {package:package(&body),sheets:1};
        let mut wb = ods::load(&original.package).unwrap().wb;
        let next = MatchOptions {case_sensitive:false,whole_cell:false,pattern:CriteriaPattern::Literal};
        wb.set_calculation(None,next).unwrap();
        let bytes = ods::save_patched(&mut wb,&original).unwrap();
        assert_eq!(ods::load(&bytes).unwrap().wb.match_options(),next);
        if !attrs.is_empty() {
            let data = zip::Zip::open(&bytes).unwrap().read("content.xml",1_000_000).unwrap().unwrap();
            assert!(String::from_utf8(data).unwrap().contains("ext:keep=\"yes\""));
        }
    }
}

#[test]
fn shift_intact_array_and_dependants_but_never_split_the_block() {
    let mut wb = Workbook::new();
    for (cell,value) in [("A1","10"),("B1","11"),("A2","20"),("B2","21")] {
        set(&mut wb, cell, value);
    }
    wb.fill_matrix(0,2,2,"=A1:B2*2").unwrap();
    set(&mut wb,"H6","=SUM(C3:D4)");
    let down = Area {sheet:0,r1:1,r2:1,c1:2,c2:3};
    let right = Area {sheet:0,r1:3,r2:4,c1:1,c2:1};
    let prior = wb.history();
    for (bad,insert) in [(Area{c2:2,..down},true),(Area{r1:3,r2:3,..down},true),
        (Area{r2:2,..down},false),(Area{r1:2,r2:3,c2:2,..down},false)] {
        assert!(wb.shift_cells(bad,true,insert).is_err());
        assert_eq!(show(&wb,"D4"),"42");
        assert_eq!(wb.history(),prior);
    }
    wb.shift_cells(down,true,true).unwrap();
    assert_eq!(show(&wb,"C3"),"");
    assert_eq!(show(&wb,"D5"),"42");
    wb.shift_cells(right,false,true).unwrap();
    assert_eq!(show(&wb,"E5"),"42");
    assert!(wb.set_input(0,4,4,"5").is_err());
    wb.undo().unwrap();
    assert_eq!(show(&wb,"D5"),"42");
    wb.undo().unwrap();
    assert_eq!(show(&wb,"D4"),"42");
    assert!(wb.set_input(0,2,2,"5").is_err());
    wb.redo().unwrap();
    wb.redo().unwrap();
    let mut saved = ods::load(&ods::save(&wb)).unwrap().wb;
    set(&mut saved,"A1","15");
    assert_eq!(show(&saved,"D4"),"30");
    assert_eq!(show(&saved,"H6"),"134");
    saved.shift_cells(right,false,false).unwrap();
    saved.shift_cells(down,true,false).unwrap();
    assert_eq!(show(&saved,"C3"),"30");
    assert_eq!(show(&saved,"D4"),"42");
    assert_eq!(show(&saved,"H6"),"134");
}

#[test]
fn shifting_a_matrix_and_its_inputs_updates_both_ranges() {
    let mut wb = Workbook::new();
    set(&mut wb,"B1","5");
    set(&mut wb,"B2","7");
    wb.fill_matrix(0,3,1,"=B1:B2+1").unwrap();
    set(&mut wb,"F1","=SUM(B4:B5)");
    wb.shift_cells(Area{sheet:0,r1:0,r2:0,c1:1,c2:1},true,true).unwrap();
    set(&mut wb,"B3","13");
    assert_eq!(show(&wb,"B6"),"14");
    assert_eq!(show(&wb,"F1"),"20");
    wb.undo().unwrap();
    wb.undo().unwrap();
    assert_eq!(show(&wb,"F1"),"14");
}

#[test]
fn cut_an_intact_native_array_across_sheets_and_keep_external_inputs() {
    let mut wb = Workbook::new();
    wb.add_sheet("Other").unwrap();
    for (cell, value) in [("A1","10"),("A2","20"),("B1","11"),("B2","21")] {
        set(&mut wb,cell,value);
    }
    wb.fill_matrix(0,2,2,"=A1:B2*2").unwrap();
    set(&mut wb,"H6","=SUM(C3:D4)");
    let prior = wb.history();
    assert!(wb.move_range(ar("C3:D3"),1,4).is_err());
    assert!(wb.move_range(ar("C3:D4"),3,3).is_err());
    assert_eq!(wb.history(),prior);
    wb.move_to_sheet(ar("C3:D4"),1,1,2).unwrap();
    assert_eq!(wb.value_at(1,2,3),Value::Num(42.0));
    assert!(wb.set_input(1,1,2,"99").is_err());
    assert_eq!(show(&wb,"H6"),"124");
    wb.undo().unwrap();
    assert_eq!(show(&wb,"C3"),"20");
    assert!(wb.set_input(0,3,3,"99").is_err());
    wb.redo().unwrap();
    let mut again = ods::load(&ods::save(&wb)).unwrap().wb;
    set(&mut again,"A1","15");
    assert_eq!(again.value_at(1,1,2),Value::Num(30.0));
    assert_eq!(show(&again,"H6"),"134");
}

#[test]
fn cut_surrounding_cells_preserves_several_arrays_and_rejects_a_matrix_destination() {
    let mut wb = Workbook::new();
    set(&mut wb,"A1","5");
    set(&mut wb,"A2","7");
    wb.fill_matrix(0,2,2,"=A1:A2*2").unwrap();
    wb.fill_matrix(0,2,4,"=A1:A2*3").unwrap();
    assert!(wb.move_range(ar("C3:C4"),2,4).is_err());
    wb.move_range(ar("B2:F5"),5,2).unwrap();
    assert_eq!(show(&wb,"D7"),"10");
    assert_eq!(show(&wb,"F8"),"21");
    assert!(wb.set_input(0,6,3,"0").is_err());
    assert!(wb.set_input(0,7,5,"0").is_err());
    set(&mut wb,"A2","9");
    assert_eq!(show(&wb,"F8"),"27");
}

#[test]
fn copy_matrix_formulas_into_independent_tiles_and_keep_their_extent_on_reopen() {
    let mut wb = Workbook::new();
    for (a,v) in [("A1","10"),("A2","20"),("B1","11"),("B2","21"),
                  ("D1","3"),("D2","5"),("E1","4"),("E2","6"),
                  ("F1","7"),("F2","8"),("G1","9"),("G2","10")] {set(&mut wb,a,v);}
    wb.fill_matrix(0,2,2,"=A1:B2*2").unwrap();
    let before = wb.history();
    assert!(wb.copy_range(ar("C3:D4"),ar("AMJ4:AMJ4")).is_err());
    assert!(wb.copy_range(ar("C3:C4"),ar("F3:F4")).is_err());
    assert_eq!(wb.history(), before);
    wb.copy_range(ar("C3:D4"),ar("F3:I4")).unwrap();
    assert_eq!(show(&wb,"F3"),"6");
    assert_eq!(show(&wb,"G4"),"12");
    assert_eq!(show(&wb,"I4"),"20");
    assert!(wb.set_input(0,3,8,"0").is_err());
    wb.undo().unwrap();
    assert_eq!(show(&wb,"F3"),"");
    assert_eq!(show(&wb,"I4"),"");
    wb.redo().unwrap();
    let mut again = ods::load(&ods::save(&wb)).unwrap().wb;
    set(&mut again,"D1","12");
    assert_eq!(show(&again,"C3"),"20");
    assert_eq!(show(&again,"F3"),"24");
    assert_eq!(show(&again,"H3"),"14");
    assert!(again.set_input(0,2,6,"0").is_err());
}

#[test]
fn copy_matrix_to_another_sheet_uses_local_and_absolute_inputs() {
    let mut wb = Workbook::new();
    wb.add_sheet("Other").unwrap();
    set(&mut wb,"A1","3");
    set(&mut wb,"A2","4");
    wb.set_input(1,0,0,"10").unwrap();
    wb.set_input(1,1,0,"11").unwrap();
    wb.fill_matrix(0,2,2,"=$A$1:$A$2+1").unwrap();
    let mut to = ar("F3:F4");
    to.sheet=1;
    wb.copy_range(ar("C3:C4"),to).unwrap();
    assert_eq!(wb.value_at(1,2,5), Value::Num(11.0));
    assert_eq!(wb.value_at(1,3,5), Value::Num(12.0));
    assert_eq!(show(&wb,"C3"),"4");
}

#[test]
fn whole_matrix_deletion_restores_array_coordinates_and_formula_history() {
    use calc_engine::workbook::LineOp;
    for (whole, rows, at) in [(true,true,"H4"),(true,false,"F6"),(false,true,"H6"),(false,false,"H6")] {
        let mut wb=Workbook::new();
        for (a,v) in [("A1","10"),("A2","20"),("B1","11"),("B2","21"),("C6","70"),("F3","80")] {
            set(&mut wb,a,v);
        }
        wb.fill_matrix(0,2,2,"=A1:B2*2").unwrap();
        set(&mut wb,"H6","=SUM(C3:D4)");
        let op=LineOp {sheet:0,rows,at:2,n:2,insert:false};
        let history=wb.history();
        assert!(wb.edit_lines(LineOp {n:1,..op}).is_err());
        assert!(wb.shift_cells(ar("C3:C4"),true,false).is_err());
        assert_eq!(wb.history(),history);
        if whole { wb.edit_lines(op).unwrap(); }
        else { wb.shift_cells(ar("C3:D4"),rows,false).unwrap(); }
        assert_eq!(show(&wb,at),"#REF!");
        if rows {assert_eq!(show(&wb,"C4"),"70");}
        else {assert_eq!(show(&wb,"D3"),"80");}
        wb.undo().unwrap();
        assert_eq!(show(&wb,"H6"),"124");
        assert!(wb.set_input(0,3,3,"5").is_err());
        wb.redo().unwrap();
        assert_eq!(show(&wb,at),"#REF!");
        set(&mut wb,"C3","5");
        assert_eq!(show(&wb,"C3"),"5");
    }
}

#[test]
fn deleting_one_matrix_translates_the_next_intact_block() {
    let mut wb=Workbook::new();
    set(&mut wb,"A1","3");
    set(&mut wb,"A2","7");
    wb.fill_matrix(0,1,2,"=A1:A2*2").unwrap();
    wb.fill_matrix(0,4,2,"=A1:A2*3").unwrap();
    wb.shift_cells(ar("C2:C3"),true,false).unwrap();
    assert_eq!(show(&wb,"C4"),"21");
    assert!(wb.set_input(0,2,2,"9").is_err());
    wb.undo().unwrap();
    assert_eq!(show(&wb,"C3"),"14");
    assert_eq!(show(&wb,"C6"),"21");
}

#[test]
fn a_matrix_ending_at_the_sheet_limit_keeps_its_height_when_rows_above_are_deleted() {
    use calc_engine::workbook::LineOp;
    let mut wb=Workbook::new();
    set(&mut wb,"A2","2");
    set(&mut wb,"A3","7");
    wb.fill_matrix(0,1048574,2,"=A2:A3+1").unwrap();
    wb.edit_lines(LineOp {sheet:0,rows:true,at:5,n:1,insert:false}).unwrap();
    assert_eq!(show(&wb,"C1048575"),"8");
    assert!(wb.set_input(0,1048574,2,"1").is_err());
    set(&mut wb,"C1048576","15");
    assert_eq!(show(&wb,"C1048576"),"15");
}

#[test]
fn cut_moves_contained_names_rebinds_formula_dependants_and_preserves_wider_ranges() {
    let mut wb = Workbook::new();
    for (a,v) in [("A1","3"),("A2","5"),("A3","7")] { set(&mut wb,a,v); }
    for (label,cells) in [("Inputs","A1:A3"),("UnitCost","A2:A2"),("Wider","A1:B3")] {
        wb.set_range_name(label,Some(ar(cells))).unwrap();
    }
    set(&mut wb,"F1","=SUM(Inputs)");
    set(&mut wb,"F2","=UnitCost*2");
    set(&mut wb,"F3","=SUM(Wider)");
    wb.move_range(ar("A1:A3"),1,2).unwrap();
    assert_eq!(wb.named("inputs"),Some(ar("C2:C4")));
    assert_eq!(wb.named("UnitCost"),Some(ar("C3:C3")));
    assert_eq!(wb.named("Wider"),Some(ar("A1:B3")));
    assert_eq!(show(&wb,"F3"),"0");
    assert_eq!(show(&wb,"F2"),"10");
    wb.undo().unwrap();
    assert_eq!(show(&wb,"F3"),"15");
    assert_eq!(wb.named("Inputs"),Some(ar("A1:A3")));
    wb.redo().unwrap();
    set(&mut wb,"C3","9");
    assert_eq!(show(&wb,"F1"),"19");
    assert_eq!(show(&wb,"F2"),"18");
    set(&mut wb,"A2","40");
    assert_eq!(show(&wb,"F2"),"18");
    assert_eq!(show(&wb,"F3"),"40");
}

#[test]
fn moving_a_blank_name_to_a_new_sheet_records_a_future_dependency() {
    let mut wb = Workbook::new();
    wb.add_sheet("Future Data").unwrap();
    wb.set_range_name("Reserve",Some(ar("B4:B5"))).unwrap();
    set(&mut wb,"F1","=SUM(Reserve)");
    let original = ods::Original {package:ods::save(&wb),sheets:2};
    let mut loaded = ods::load(&original.package).unwrap().wb;
    loaded.move_to_sheet(ar("B4:B5"),1,5,3).unwrap();
    let mut dest = ar("D6:D7");
    dest.sheet=1;
    assert_eq!(loaded.named("Reserve"),Some(dest));
    loaded.undo().unwrap();
    assert_eq!(loaded.named("Reserve"),Some(ar("B4:B5")));
    loaded.redo().unwrap();
    let content=ods::save_patched(&mut loaded,&original).unwrap();
    let mut again=ods::load(&content).unwrap().wb;
    assert_eq!(again.named("Reserve"),Some(dest));
    again.set_input(1,6,3,"17").unwrap();
    assert_eq!(show(&again,"F1"),"17");
}

#[test]
fn cut_transfers_blank_notes_and_preserves_attribution_over_an_existing_comment() {
    let xml=sheet_xml(r#"<table:table-row><table:table-cell><office:annotation><dc:creator>Ada</dc:creator><dc:date>2026-10-15</dc:date><text:p><text:span>From A</text:span></text:p></office:annotation></table:table-cell><table:table-cell><office:annotation><dc:creator>Ben</dc:creator><text:p>From B</text:p></office:annotation></table:table-cell></table:table-row>"#);
    let original=ods::Original {package:package(&xml),sheets:1};
    let mut wb=ods::load(&original.package).unwrap().wb;
    wb.move_range(ar("A1:A1"),0,1).unwrap();
    let check=|wb: &mut Workbook| {
        let saved=ods::save_patched(wb,&original).unwrap();
        String::from_utf8(zip::Zip::open(&saved).unwrap().read("content.xml",1_000_000).unwrap().unwrap()).unwrap()
    };
    let saved=check(&mut wb);
    assert!(saved.contains("<text:span>From A</text:span>"));
    assert!(!saved.contains("Ben"));
    assert_eq!(saved.matches("<office:annotation").count(),1);
    wb.undo().unwrap();
    assert!(check(&mut wb).contains("Ben"));
    wb.redo().unwrap();
    wb.comment(0,0,1,"Edited").unwrap();
    let saved=check(&mut wb);
    assert!(saved.contains("Ada") && saved.contains("Edited") && !saved.contains("Ben"));
    wb.comment(0,0,1,"").unwrap();
    assert!(!check(&mut wb).contains("office:annotation"));
}

#[test]
fn cut_overlapping_authored_notes_is_reversible() {
    use calc_engine::workbook::cell_key;
    let mut wb=Workbook::new();
    wb.comment(0,0,0,"Alpha").unwrap();
    wb.comment(0,1,0,"Beta").unwrap();
    wb.move_range(ar("A1:A2"),1,0).unwrap();
    let text=|book:&Workbook,r|book.comments.get(&cell_key(0,r,0)).map(|e|e.text.clone()).unwrap_or_default();
    assert_eq!(text(&wb,0),"");
    assert_eq!(text(&wb,1),"Alpha");
    assert_eq!(text(&wb,2),"Beta");
    wb.undo().unwrap();
    assert_eq!(text(&wb,0),"Alpha");
    assert_eq!(text(&wb,1),"Beta");
    assert_eq!(text(&wb,2),"");
}

#[test]
fn a_note_edited_before_cut_keeps_authorship_on_a_new_sheet() {
    let xml=sheet_xml(r#"<table:table-row><table:table-cell><office:annotation><dc:creator>Ada</dc:creator><dc:date>2026-10-15</dc:date><text:p>Original</text:p></office:annotation></table:table-cell></table:table-row>"#);
    let original=ods::Original {package:package(&xml),sheets:1};
    let mut wb=ods::load(&original.package).unwrap().wb;
    wb.add_sheet("Other").unwrap();
    wb.comment(0,0,0,"Before").unwrap();
    wb.move_to_sheet(ar("A1:A1"),1,3,2).unwrap();
    for text in ["Before","After"] {
        if text=="After" { wb.comment(1,3,2,text).unwrap(); }
        let saved=ods::save_patched(&mut wb,&original).unwrap();
        let xml=String::from_utf8(zip::Zip::open(&saved).unwrap().read("content.xml",1_000_000).unwrap().unwrap()).unwrap();
        let other=xml.split("table:name=\"Other\"").nth(1).unwrap();
        assert_eq!(xml.matches("<office:annotation").count(),1);
        assert!(other.contains(text) && other.contains("Ada") && other.contains("2026-10-15"));
    }
}

#[test]
fn copy_comments_in_independent_tiles_and_restore_empty_destinations() {
    use calc_engine::workbook::cell_key;
    let mut wb=Workbook::new();
    wb.comment(0,0,0,"North").unwrap();
    wb.comment(0,1,1,"Old").unwrap();
    wb.copy_range(ar("A1:A2"), ar("B1:C4")).unwrap();
    let text=|book:&Workbook,r,c| book.comments.get(&cell_key(0,r,c)).map(|e|e.text.clone()).unwrap_or_default();
    assert_eq!(text(&wb,1,1),"");
    assert_eq!(text(&wb,2,2),"North");
    wb.undo().unwrap();
    assert_eq!(text(&wb,1,1),"Old");
    assert_eq!(text(&wb,2,2),"");
    wb.redo().unwrap();
    wb.comment(0,0,1,"Changed").unwrap();
    assert_eq!(text(&wb,0,0),"North");
    assert_eq!(text(&wb,0,2),"North");
}

#[test]
fn copy_notes_to_filtered_rows_uses_the_visible_projection() {
    use calc_engine::workbook::cell_key;
    let mut wb=Workbook::new();
    wb.comment(0,0,0,"First").unwrap();
    wb.comment(0,1,0,"Second").unwrap();
    wb.comment(0,4,1,"Hidden").unwrap();
    wb.set_grid_filter(0,3,vec![true,false,true]).unwrap();
    wb.copy_range(ar("A1:A2"),ar("B4:B6")).unwrap();
    for (r,label) in [(3,"First"),(4,"Hidden"),(5,"Second")] {
        assert_eq!(wb.comments[&cell_key(0,r,1)].text,label);
    }
}

#[test]
fn copying_an_annotation_with_an_xml_identity_stops_before_mutation() {
    let xml=sheet_xml(r#"<table:table-row><table:table-cell><office:annotation office:name = "NoteA"><text:p>One</text:p></office:annotation></table:table-cell></table:table-row>"#);
    let mut wb=ods::load(&package(&xml)).unwrap().wb;
    set(&mut wb,"E5","51");
    let history=wb.history();
    assert!(wb.copy_range(ar("A1:A1"),ar("E5:E5")).is_err());
    assert_eq!(wb.history(),history);
    assert_eq!(show(&wb,"E5"),"51");
}

#[test]
fn cut_overlapping_validations_applies_all_rules_as_one_edit() {
    use calc_engine::workbook::cell_key;
    let mut wb = Workbook::new();
    let rule = |lo| format!("cell-content-is-whole-number() and cell-content-is-between({lo},10)");
    for (i,a) in ["A1:A1","A2:A2","A4:A4"].iter().enumerate() {
        wb.set_validation(ar(a),&rule(i+1)).unwrap();
    }
    let at=|book:&Workbook,r| book.validations.get(&cell_key(0,r,0)).map(|x|x.condition.clone()).unwrap_or_default();
    wb.move_range(ar("A1:A3"),1,0).unwrap();
    assert_eq!(at(&wb,0),"");
    assert_eq!(at(&wb,1),rule(1));
    assert_eq!(at(&wb,2),rule(2));
    assert_eq!(at(&wb,3),"");
    wb.undo().unwrap();
    assert_eq!(at(&wb,0),rule(1));
    assert_eq!(at(&wb,1),rule(2));
    assert_eq!(at(&wb,3),rule(3));
    wb.redo().unwrap();
    assert_eq!(at(&wb,2),rule(2));
}

#[test]
fn cut_validation_uses_visible_rows_without_changing_hidden_ones() {
    use calc_engine::workbook::cell_key;
    let mut wb = Workbook::new();
    wb.set_validation(ar("A1:A2"),"cell-content-is-between(1,10)").unwrap();
    wb.set_validation(ar("C5:C5"),"cell-content-is-between(20,30)").unwrap();
    wb.set_grid_filter(0,3,vec![true,false,true]).unwrap();
    wb.move_visible(ar("A1:A2"),0,3,2,5).unwrap();
    for row in [3,5] {assert_eq!(wb.validations[&cell_key(0,row,2)].condition,"cell-content-is-between(1,10)");}
    assert_eq!(wb.validations[&cell_key(0,4,2)].condition,"cell-content-is-between(20,30)");
    wb.undo().unwrap();
    assert!(!wb.validations.contains_key(&cell_key(0,3,2)));
}

#[test]
fn copying_a_rule_repeats_the_source_and_restores_replaced_bindings() {
    use calc_engine::workbook::cell_key;
    let mut wb=Workbook::new();
    wb.set_validation(ar("A1:A1"),"cell-content-is-between(1,10)").unwrap();
    wb.set_validation(ar("B1:C4"),"cell-content-is-between(3,4)").unwrap();
    let at=|book:&Workbook,r,c| book.validations[&cell_key(0,r,c)].condition.clone();
    wb.copy_range(ar("A1:A2"),ar("B1:C4")).unwrap();
    for r in 0..4 {
        for c in 1..3 {
            assert_eq!(at(&wb,r,c),if r%2==0 {"cell-content-is-between(1,10)"} else {""});
        }
    }
    wb.undo().unwrap();
    assert_eq!(at(&wb,1,2),"cell-content-is-between(3,4)");
    wb.redo().unwrap();
    assert_eq!(at(&wb,2,2),"cell-content-is-between(1,10)");
    assert_eq!(at(&wb,0,0),"cell-content-is-between(1,10)");
}

#[test]
fn filtered_copy_preserves_the_rule_on_a_hidden_destination() {
    use calc_engine::workbook::cell_key;
    let mut wb=Workbook::new();
    wb.set_validation(ar("A1:A2"),"cell-content-is-between(1,10)").unwrap();
    wb.set_validation(ar("C5:C5"),"cell-content-is-between(20,30)").unwrap();
    wb.set_grid_filter(0,3,vec![true,false,true]).unwrap();
    wb.copy_range(ar("A1:A2"),ar("C4:C6")).unwrap();
    for r in [3,5] {assert_eq!(wb.validations[&cell_key(0,r,2)].condition,"cell-content-is-between(1,10)");}
    assert_eq!(wb.validations[&cell_key(0,4,2)].condition,"cell-content-is-between(20,30)");
    let history = wb.history();
    assert!(wb.copy_range(ar("A1:A2"),ar("C1048576:C1048576")).is_err());
    assert_eq!(history,wb.history());
}

#[test]
fn heading_names_bind_dependants_in_one_step_and_round_trip() {
    let mut wb=Workbook::new();
    for (a,v) in [("A1","Unit Cost"),("B1","A1"),("D1","2026 year"),("A2","4"),("A3","7"),
                  ("F1","=SUM(Unit_Cost)")] {set(&mut wb,a,v);}
    let before=wb.history();
    let plan=wb.heading_names(ar("A1:D3"),0).unwrap();
    assert_eq!(plan.len(),3);
    assert_eq!(plan[1].0,"_A1");
    assert_eq!(plan[2].0,"_2026_year");
    assert_eq!(wb.history(),before);
    wb.create_heading_names(ar("A1:D3"),0).unwrap();
    assert_eq!(show(&wb,"F1"),"11");
    assert_eq!(wb.history().0,before.0+1);
    assert_eq!(wb.named("Unit_Cost"),Some(ar("A2:A3")));
    assert!(wb.create_heading_names(ar("A1:B3"),0).is_err());
    wb.undo().unwrap();
    assert!(wb.named("Unit_Cost").is_none());
    assert_eq!(show(&wb,"F1"),"#NAME?");
    wb.redo().unwrap();
    let mut loaded=ods::load(&ods::save(&wb)).unwrap().wb;
    set(&mut loaded,"A3","12");
    assert_eq!(show(&loaded,"F1"),"16");
}

#[test]
fn headings_on_other_edges_and_collisions_are_checked_before_writes() {
    let mut wb=Workbook::new();
    set(&mut wb,"B2","North");
    set(&mut wb,"B3","north");
    let before=wb.history();
    assert!(wb.create_heading_names(ar("B2:D3"),2).is_err());
    assert_eq!(wb.history(),before);
    assert!(wb.named("North").is_none());
    set(&mut wb,"B3","South");
    assert_eq!(wb.heading_names(ar("B2:D3"),2).unwrap()[1].1,ar("C3:D3"));
    assert_eq!(wb.heading_names(ar("A2:B3"),3).unwrap()[0].1,ar("A2:A2"));
    assert_eq!(wb.heading_names(ar("B1:B2"),1).unwrap()[0].1,ar("B1:B1"));
    assert!(wb.heading_names(ar("B2:B2"),1).is_err());
    assert!(wb.heading_names(ar("C1:D3"),0).is_err());
}

#[test]
fn paste_name_list_quotes_addresses_without_creating_executable_formulas() {
    let mut wb=Workbook::new();
    wb.rename_sheet(0,"O'Brien Ltd").unwrap();
    wb.set_range_name("Units",Some(ar("A2:A6"))).unwrap();
    wb.set_range_name("PriceEach",Some(ar("B4:B4"))).unwrap();
    set(&mut wb,"G1","=COUNTA(C1:C2)");
    wb.paste_name_list(0,0,2).unwrap();
    assert_eq!(show(&wb,"C1"),"PriceEach");
    assert_eq!(show(&wb,"D1"),"=$'O''Brien Ltd'.$B$4");
    assert_eq!(show(&wb,"G1"),"2");
    assert!(!is_formula(&wb,"D2"));
    wb.undo().unwrap();
    assert_eq!(show(&wb,"G1"),"0");
    wb.redo().unwrap();
    let again=ods::load(&ods::save(&wb)).unwrap().wb;
    assert_eq!(show(&again,"D2"),"=$'O''Brien Ltd'.$A$2:$A$6");
    assert!(!is_formula(&again,"D2"));
}

#[test]
fn paste_name_list_preflights_all_rows_and_both_columns() {
    let mut wb=Workbook::new();
    wb.set_range_name("Units",Some(ar("A1:A2"))).unwrap();
    wb.set_range_name("YearsTable",Some(ar("A3:A4"))).unwrap();
    set(&mut wb,"C2","old");
    wb.comment(0,1,4,"Keep").unwrap();
    wb.set_validation(ar("G2:G2"),"cell-content-is-between(1,10)").unwrap();
    let before=wb.history();
    for (r,c) in [(0,1),(0,3),(0,5),(0,1023),(1048575,1)] {
        assert!(wb.paste_name_list(0,r,c).is_err());
    }
    assert_eq!(wb.history(),before);
    assert_eq!(show(&wb,"B1"),"");
    assert_eq!(show(&wb,"C2"),"old");
}

#[test]
fn manual_calculation_retains_results_until_recalc_and_auto_resumes() {
    let mut wb=Workbook::new();
    set(&mut wb,"A1","7");
    set(&mut wb,"B1","=A1+1");
    set(&mut wb,"C1","=A1+2");
    wb.set_calculation_options(None,wb.match_options(),false).unwrap();
    set(&mut wb,"A1","21");
    assert!(wb.calculation_pending());
    assert_eq!(show(&wb,"B1"),"8");
    assert_eq!(show(&wb,"C1"),"9");
    set(&mut wb,"D1","=B1*2");
    wb.recalc();
    assert!(!wb.calculation_pending());
    assert_eq!(show(&wb,"D1"),"44");
    set(&mut wb,"A1","32");
    assert_eq!(show(&wb,"D1"),"44");
    wb.set_calculation_options(None,wb.match_options(),true).unwrap();
    assert_eq!(show(&wb,"D1"),"66");
    wb.undo().unwrap();
    assert!(!wb.automatic_calculation);
    wb.redo().unwrap();
    set(&mut wb,"A1","6");
    assert_eq!(show(&wb,"D1"),"14");
}

#[test]
fn auto_calculation_switch_persists_beside_grid_options_and_panes() {
    let mut wb=Workbook::new();
    wb.set_display_options(false,true);
    wb.freeze_panes(0,1,2).unwrap();
    wb.set_calculation_options(None,wb.match_options(),false).unwrap();
    let original=ods::Original{package:ods::save(&wb),sheets:1};
    let mut loaded=ods::load(&original.package).unwrap().wb;
    assert!(!loaded.automatic_calculation);
    loaded.set_calculation_options(None,loaded.match_options(),true).unwrap();
    let bytes=ods::save_patched(&mut loaded,&original).unwrap();
    let again=ods::load(&bytes).unwrap().wb;
    assert!(again.automatic_calculation);
    let xml=String::from_utf8(zip::Zip::open(&bytes).unwrap().read("settings.xml",1_000_000).unwrap().unwrap()).unwrap();
    assert!(xml.contains("HorizontalSplitPosition") && xml.contains("ShowGrid"));
    assert_eq!(xml.matches("AutoCalculate").count(),1);
}

#[test]
fn trace_error_edges_follow_a_failing_range_member_to_its_own_inputs() {
    let mut wb=Workbook::new();
    for (a,f) in [("A1","0"),("A2","3"),("B1","=10/A1"),("B2","=A2*2"),
                  ("C1","=SUM(B1:B2)"),("D1","=C1+1")] {set(&mut wb,a,f);}
    let (edges,more)=wb.error_links(0,0,3);
    assert!(!more);
    assert_eq!(edges,vec![(ar("D1:D1"),ar("C1:C1")),(ar("C1:C1"),ar("B1:B1")),(ar("B1:B1"),ar("A1:A1"))]);
    assert_eq!(wb.error_links(0,0,1).0.len(),1);
    assert!(wb.error_links(0,1,1).0.is_empty());
    set(&mut wb,"A1","2");
    assert_eq!(show(&wb,"D1"),"12");
    assert!(wb.error_links(0,0,3).0.is_empty());
}

#[test]
fn trace_errors_stop_at_cycles_and_bound_large_fan_in() {
    let mut wb=Workbook::new();
    set(&mut wb,"A1","=B1+1");
    set(&mut wb,"B1","=A1+1");
    assert_eq!(wb.error_links(0,0,0).0.len(),2);
    for r in 0..140 {wb.set_input(0,r,3,"=1/0").unwrap();}
    set(&mut wb,"E1","=SUM(D1:D1048576)");
    let (links,more)=wb.error_links(0,0,4);
    assert_eq!(links.len(),128);
    assert!(more);
}

#[test]
fn trace_levels_expand_retract_and_handle_branching() {
    let mut wb=Workbook::new();
    for (a,f) in [("A1","3"),("B1","=A1+1"),("C1","=B1*2"),("D1","=C1+1"),("E1","=C1*4")] {
        set(&mut wb,a,f);
    }
    for (down,col,counts) in [(false,3,[0,1,2,3]),(true,0,[0,1,2,4])] {
        for depth in [1,2,3,2,1,0] {
            let (links,more)=wb.trace_levels(0,0,col,down,depth);
            assert!(!more);
            assert_eq!(links.len(),counts[depth as usize]);
        }
    }
    assert_eq!(show(&wb,"E1"),"32");
}

#[test]
fn trace_levels_reach_formula_members_of_a_large_range_and_stop_at_a_cycle() {
    let mut wb=Workbook::new();
    set(&mut wb,"A1","3");
    set(&mut wb,"B1048576","=A1+2");
    set(&mut wb,"C1","=SUM(B1:B1048576)");
    let (links,more)=wb.trace_levels(0,0,2,false,3);
    assert_eq!(links.len(),2);
    assert!(!more);
    assert_eq!(links[1],(ar("B1048576:B1048576"),ar("A1:A1")));
    set(&mut wb,"A1","=C1");
    assert_eq!(wb.trace_levels(0,0,2,false,32).0.len(),3);
}

#[test]
fn paired_kana_conversion_preserves_other_scripts_and_dependants() {
    let mut book=Workbook::new();
    set(&mut book,"A1","ヴァイオリン ッヵヶヽヾヿー");
    set(&mut book,"A2","ｶﾅ 漢字 12 abc 😀 ヷヸヹヺ");
    set(&mut book,"A3","55");
    set(&mut book,"A4","=A1");
    let range=ar("A1:A4");
    assert_eq!(book.change_case(range,5).unwrap(),1);
    assert_eq!(show(&book,"A1"),"ゔぁいおりん っゕゖゝゞゟー");
    assert_eq!(show(&book,"A2"),"ｶﾅ 漢字 12 abc 😀 ヷヸヹヺ");
    assert_eq!(show(&book,"A3"),"55");
    assert!(is_formula(&book,"A4"));
    assert_eq!(show(&book,"A4"),show(&book,"A1"));
    book.undo().unwrap();
    assert_eq!(show(&book,"A1"),"ヴァイオリン ッヵヶヽヾヿー");
    book.redo().unwrap();
    let mut reopened=ods::load(&ods::save(&book)).unwrap().wb;
    reopened.change_case(range,6).unwrap();
    assert_eq!(show(&reopened,"A4"),"ヴァイオリン ッヵヶヽヾヿー");
}

#[test]
fn character_width_conversion_only_changes_recognised_pairs() {
    let mut book=Workbook::new();
    set(&mut book,"A1","AB 12-ｶﾞｷﾞﾊﾟｳﾞｧｯﾗｰ｡｢｣､･");
    set(&mut book,"A2","漢字＋あいう②🙂");
    set(&mut book,"A3","8");
    set(&mut book,"A4","=LEN(A1)");
    let range=ar("A1:A4");
    book.change_case(range,7).unwrap();
    assert_eq!(show(&book,"A1"),"ＡＢ　１２-ガギパヴァッラー。「」、・");
    assert_eq!(show(&book,"A2"),"漢字＋あいう②🙂");
    assert_eq!(show(&book,"A3"),"8");
    assert!(is_formula(&book,"A4"));
    let mut saved=ods::load(&ods::save(&book)).unwrap().wb;
    saved.change_case(range,8).unwrap();
    assert_eq!(show(&saved,"A1"),"AB 12-ｶﾞｷﾞﾊﾟｳﾞｧｯﾗｰ｡｢｣､･");
    assert_eq!(show(&saved,"A2"),"漢字+あいう②🙂");
    saved.undo().unwrap();
    assert_eq!(show(&saved,"A2"),"漢字＋あいう②🙂");
}

#[test]
fn clipboard_keeps_trailing_fields_but_still_bounds_whole_lines() {
    use calc_engine::{wb_new,wb_copy,wb_set,out_ptr,out_len};
    let read = |r,c,r2,c2| {
        wb_copy(0,r,c,r2,c2);
        unsafe {String::from_utf8(std::slice::from_raw_parts(out_ptr(),out_len()).to_vec()).unwrap()}
    };
    wb_new();
    unsafe {wb_set(0,0,0,b"x".as_ptr(),1);}
    assert_eq!(read(0,0,2,2),"x\t\t\n\t\t\n\t\t\n");
    assert_eq!(read(4,3,5,4),"\t\n\t\n");
    assert_eq!(read(0,0,0,1023),"x\n");
    assert_eq!(read(0,0,1048575,0),"x\n");
    assert_eq!(read(0,0,999,99).len(),100_001);
    assert_eq!(read(0,0,1000,99),"x\n");
}

#[test]
fn cut_moves_an_independent_validation_list_source_and_undo_restores_it() {
    use calc_engine::workbook::cell_key;
    let mut wb=Workbook::new();
    for (a,v) in [("A1","Red"),("A2","Blue"),("A3","Green")] {set(&mut wb,a,v);}
    let condition="cell-content-is-in-list([$Sheet1.$A$1:.$A$3])";
    wb.set_validation(ar("F1:F1"),condition).unwrap();
    let rule=|wb:&Workbook| wb.validations[&cell_key(0,0,5)].condition.clone();
    wb.move_range(ar("A1:A3"),3,1).unwrap();
    assert!(rule(&wb).contains("$B$4:.$B$6"));
    wb.undo().unwrap();
    assert_eq!(rule(&wb),condition);
    wb.redo().unwrap();
    wb.shift_cells(ar("B5:B5"),true,true).unwrap();
    assert!(rule(&wb).contains("$B$4:.$B$7"));
    wb.move_range(ar("B4:B7"),7,3).unwrap();
    assert!(rule(&wb).contains("$D$8:.$D$11"));
}

#[test]
fn cut_list_routes_saved_addresses_across_sheets_then_through_line_edits() {
    use calc_engine::workbook::LineOp;
    let mut wb=Workbook::new();
    wb.add_sheet("More colors").unwrap();
    set(&mut wb,"A1","Red");
    set(&mut wb,"A2","Blue");
    wb.set_validation(ar("F1:F1"),"cell-content-is-in-list([$Sheet1.$A$1:.$A$2])").unwrap();
    let original=ods::Original { package:ods::save(&wb),sheets:2 };
    let mut wb=ods::load(&original.package).unwrap().wb;
    let content=|w:&mut Workbook| {
        let saved=ods::save_patched(w,&original).unwrap();
        String::from_utf8(zip::Zip::open(&saved).unwrap().read("content.xml",1_000_000).unwrap().unwrap()).unwrap()
    };
    wb.move_to_sheet(ar("A1:A2"),1,0,2).unwrap();
    assert!(content(&mut wb).contains("More colors&apos;.$C$1:.$C$2") ||
        content(&mut wb).contains("More colors'.$C$1:.$C$2"));
    wb.edit_lines(LineOp{sheet:1,rows:true,at:1,n:1,insert:true}).unwrap();
    assert!(content(&mut wb).contains("$C$1:.$C$3"));
    wb.undo().unwrap();
    wb.undo().unwrap();
    assert!(content(&mut wb).contains("$A$1:.$A$2"));
    wb.redo().unwrap();
    assert!(content(&mut wb).contains("$C$1:.$C$2"));
}

#[test]
fn separate_horizontal_lists_follow_visible_rows_but_one_vertical_range_cannot_split() {
    use calc_engine::workbook::cell_key;
    for split in [false,true] {
        let mut wb=Workbook::new();
        for (at,v) in [("H7","Red"),("I7","Blue"),("H8","Green"),("I8","Grey"),("E3","Retain")] {
            set(&mut wb,at,v);
        }
        wb.set_validation(ar("K1:K1"),"cell-content-is-in-list([$Sheet1.$H$7:.$I$7])").unwrap();
        wb.set_validation(ar("K2:K2"),"cell-content-is-in-list([$Sheet1.$H$8:.$I$8])").unwrap();
        if split {wb.set_validation(ar("K6:K6"),"cell-content-is-in-list([$Sheet1.$H$7:.$H$8])").unwrap();}
        let mut imported=ods::load(&ods::save(&wb)).unwrap().wb;
        for (i,book) in [&mut wb,&mut imported].into_iter().enumerate() {
            book.set_grid_filter(0,1,vec![true,false,true,false]).unwrap();
            let history=book.history();
            let moved=book.move_visible(ar("H7:I8"),0,1,4,4);
            if split {
                assert!(moved.unwrap_err().contains("validation list"));
                assert_eq!(book.history(),history);
                assert_eq!(show(book,"H7"),"Red");
                assert_eq!(show(book,"E2"),"");
            } else {
                moved.unwrap();
                assert_eq!(show(book,"E2"),"Red");
                assert_eq!(show(book,"E4"),"Green");
                if i==0 {
                    assert!(book.validations[&cell_key(0,0,10)].condition.contains("$E$2:.$F$2"));
                    assert!(book.validations[&cell_key(0,1,10)].condition.contains("$E$4:.$F$4"));
                }
                book.undo().unwrap();
                assert_eq!(show(book,"H8"),"Green");
                book.redo().unwrap();
                assert_eq!(show(book,"F4"),"Grey");
            }
            assert_eq!(show(book,"E3"),"Retain");
        }
    }
}

#[test]
fn cutting_a_chart_source_retargets_saved_series_and_keeps_its_frame_on_the_first_sheet() {
    let mut wb=Workbook::new();
    wb.add_sheet("Other").unwrap();
    for (a,v) in [("A1","Period"),("B1","Orders"),("A2","East"),("A3","West"),("B2","4"),("B3","8")] {
        set(&mut wb,a,v);
    }
    ods::insert_chart(None,&mut wb,ar("A1:B3"),1,"Sales").unwrap();
    let source = ods::save(&wb);
    let original = ods::Original {package:source,sheets:2};
    let mut loaded = ods::load(&original.package).unwrap().wb;
    for (i,book) in [&mut wb,&mut loaded].into_iter().enumerate() {
        let save=|b:&mut Workbook| if i==0 {ods::save(b)} else {ods::save_patched(b,&original).unwrap()};
        let xml=|file:&[u8],part:&str| String::from_utf8(zip::Zip::open(file).unwrap()
            .read(part,1_000_000).unwrap().unwrap()).unwrap();
        book.move_to_sheet(ar("A1:B3"),1,2,5).unwrap();
        let bytes=save(book);
        let chart=xml(&bytes,"HartChart1/content.xml");
        assert!(chart.contains("Other.G4:.G5") && chart.contains("Other.F4:.F5"),"{chart}");
        let root=xml(&bytes,"content.xml");
        assert!(root.find("draw:notify-on-update-of-ranges").unwrap()<root.find("table:name=\"Other\"").unwrap());
        book.undo().unwrap();
        assert!(xml(&save(book),"HartChart1/content.xml").contains("Sheet1.B2:.B3"));
        book.redo().unwrap();
        assert!(xml(&save(book),"HartChart1/content.xml").contains("Other.G4:.G5"));
    }
}

#[test]
fn clear_outlines_reveals_saved_detail_and_preserves_other_worksheets() {
    let rows=r#"<table:table-row-group><table:table-row/><table:table-row-group table:display="false"><table:table-row table:visibility="collapse"><table:table-cell office:value-type="float" office:value="42"/></table:table-row></table:table-row-group></table:table-row-group><table:table-row table:visibility="collapse"/>"#;
    let body=sheet_xml(rows).replace("</office:spreadsheet>",&format!(r#"<table:table table:name="Second">{rows}</table:table></office:spreadsheet>"#));
    let original=ods::Original {package:package(&body),sheets:2};
    let mut wb=ods::load(&original.package).unwrap().wb;
    let groups = |book:&mut Workbook| {
        let bytes=ods::save_patched(book,&original).unwrap();
        let xml=String::from_utf8(zip::Zip::open(&bytes).unwrap().read("content.xml",1_000_000).unwrap().unwrap()).unwrap();
        (xml.matches("<table:table-row-group").count(),xml.matches("table:visibility=\"collapse\"").count())
    };
    let history=wb.history();
    assert_eq!(groups(&mut wb),(4,4));
    wb.clear_row_outlines(0).unwrap();
    wb.clear_row_outlines(0).unwrap();
    assert_eq!(wb.history().0,history.0+1);
    assert_eq!(groups(&mut wb),(2,3));
    assert_eq!(show(&wb,"A2"),"42");
    wb.undo().unwrap();
    assert_eq!(groups(&mut wb),(4,4));
    wb.redo().unwrap();
    assert_eq!(groups(&mut wb),(2,3));
}

#[test]
fn nested_outline_depth_is_a_single_reversible_change() {
    let xml=sheet_xml(r#"<table:table-row-group><table:table-row-group><table:table-row table:number-rows-repeated="2"><table:table-cell office:value-type="float" office:value="42"/></table:table-row></table:table-row-group><table:table-row/></table:table-row-group>"#);
    let original=ods::Original{package:package(&xml),sheets:1};
    let mut wb=ods::load(&original.package).unwrap().wb;
    let saved=|book:&mut Workbook| {
        let file=ods::save_patched(book,&original).unwrap();
        String::from_utf8(zip::Zip::open(&file).unwrap().read("content.xml",1_000_000).unwrap().unwrap()).unwrap()
    };
    let history=wb.history();
    assert!(wb.show_row_level(0,3).is_err());
    wb.show_row_level(0,2).unwrap();
    assert_eq!(wb.history(),history);
    wb.show_row_level(0,0).unwrap();
    assert_eq!(wb.history().0,history.0+1);
    let outer=saved(&mut wb);
    wb.show_row_level(0,1).unwrap();
    let inner=saved(&mut wb);
    assert_ne!(outer,inner);
    wb.undo().unwrap();
    assert_eq!(saved(&mut wb),outer);
    wb.redo().unwrap();
    assert_eq!(saved(&mut wb),inner);
    wb.show_row_level(0,2).unwrap();
    assert!(!saved(&mut wb).contains("table:display=\"false\""));
    assert_eq!(show(&wb,"A2"),"42");
}

#[test]
fn auto_outline_detects_nested_local_summary_ranges_in_a_single_step() {
    let mut wb = Workbook::new();
    for (a,f) in [("B1","1"),("B2","2"),("B3","3"),("B4","=SUM(B1:B3)"),("B5","5"),("B6","6"),
                  ("B7","=SUM(B5:B6)"),("B8","=SUM(B1:B7)"),("C4","=MAX(C1:C3)")] {
        set(&mut wb,a,f);
    }
    let count=|w:&Workbook| {
        let bytes=ods::save(w);
        String::from_utf8(zip::Zip::open(&bytes).unwrap().read("content.xml",1_000_000).unwrap().unwrap())
            .unwrap().matches("<table:table-row-group").count()
    };
    let before=wb.history();
    assert!(wb.auto_outline_rows(ar("B1:B3")).is_err());
    wb.auto_outline_rows(ar("A1:C8")).unwrap();
    assert_eq!(count(&wb),3);
    assert_eq!(wb.history().0,before.0+1);
    assert!(wb.auto_outline_rows(ar("A1:C8")).is_err());
    wb.undo().unwrap();
    assert_eq!(count(&wb),0);
    wb.redo().unwrap();
    assert_eq!(count(&wb),3);
    assert_eq!(show(&wb,"B8"),"34");
    wb.show_row_level(0,2).unwrap();
}
#[test]
fn auto_outline_rejects_crossing_formulas_without_partial_groups() {
    let mut wb=Workbook::new();
    set(&mut wb,"B4","=SUM(B1:B3)");
    set(&mut wb,"C6","=SUM(C2:C5)");
    let history=wb.history();
    assert!(wb.auto_outline_rows(ar("B1:C6")).is_err());
    assert_eq!(wb.history(),history);
    assert!(wb.show_row_level(0,0).is_err());
}

#[test]
fn group_input_resolves_local_references_and_undoes_all_sheets_together() {
    let mut wb=Workbook::new();
    wb.append_blank_sheets(3,"").unwrap();
    for i in 0..4 { wb.set_input(i,0,0,&((i+1)*11).to_string()).unwrap(); }
    wb.set_group_input(&[0,1,3],0,1,"=A1*2").unwrap();
    let values=|wb:&Workbook| (0..4).map(|s|wb.cell(s,0,1).map(|cell|wb.display_cell(cell).0).unwrap_or_default()).collect::<Vec<_>>();
    assert_eq!(values(&wb),["22","44","","88"]);
    wb.undo().unwrap();
    assert_eq!(values(&wb),["","","",""]);
    wb.redo().unwrap();
    assert_eq!(values(&wb),["22","44","","88"]);
    wb.set_group_input(&[0,3],0,0,"7").unwrap();
    assert_eq!(values(&wb),["14","44","","14"]);
    wb.undo().unwrap();
    assert_eq!(values(&wb),["22","44","","88"]);
}

#[test]
fn group_input_rejects_an_ineligible_last_destination_before_writing() {
    let mut wb=Workbook::new();
    wb.append_blank_sheets(2,"").unwrap();
    set(&mut wb,"A1","before");
    let invalid=|wb:&mut Workbook,ids:&[u16]| {
        assert!(wb.set_group_input(ids,0,0,"new").is_err());
        assert_eq!(show(wb,"A1"),"before");
    };
    for ids in [&[0,0][..],&[0],&[1,0],&[0,128]] {invalid(&mut wb,ids);}
    wb.sheets[2].protected=true;
    invalid(&mut wb,&[0,2]);
    wb.sheets[2].protected=false;
    wb.set_tab_hidden(2,true).unwrap();
    invalid(&mut wb,&[0,2]);
    wb.set_tab_hidden(2,false).unwrap();
    wb.set_validation(Area {sheet:2,..ar("A1:A1")},"cell-content-is-between(1,10)").unwrap();
    invalid(&mut wb,&[0,2]);
    wb.undo().unwrap();
    wb.set_group_input(&[0,2],0,0,"ok").unwrap();
    wb.undo().unwrap();
    assert_eq!(show(&wb,"A1"),"before");
    assert!(wb.cell(2,0,0).is_none());
}

#[test]
fn fill_sheets_local_formula_values_and_blanks_are_one_edit() {
    let mut wb=Workbook::new();
    wb.append_blank_sheets(3,"").unwrap();
    for i in 0..4 {
        wb.set_input(i,0,0,&((i+1)*11).to_string()).unwrap();
        if i>0 { wb.set_input(i,0,2,"keep").unwrap(); }
    }
    set(&mut wb,"B1","=A1*2");
    set(&mut wb,"D1","Sales");
    let shown=|wb:&Workbook,s,c| wb.cell(s,0,c).map(|v|wb.display_cell(v).0).unwrap_or_default();
    wb.fill_sheets(ar("B1:D1"),&[1,2],false,false).unwrap();
    assert_eq!(shown(&wb,1,1),"44");
    assert_eq!(shown(&wb,2,1),"66");
    assert_eq!(shown(&wb,2,2),"");
    assert_eq!(shown(&wb,2,3),"Sales");
    assert_eq!(shown(&wb,3,3),"");
    wb.undo().unwrap();
    assert_eq!(shown(&wb,1,1),"");
    assert_eq!(shown(&wb,2,2),"keep");
    wb.redo().unwrap();
    assert_eq!(shown(&wb,2,1),"66");
    wb.undo().unwrap();
    wb.fill_sheets(ar("B1:D1"),&[1,3],true,true).unwrap();
    wb.set_input(3,0,0,"17").unwrap();
    assert_eq!(shown(&wb,3,1),"22");
    assert_eq!(shown(&wb,3,2),"keep");
    assert_eq!(shown(&wb,2,3),"");
}

#[test]
fn fill_sheets_does_not_write_an_earlier_target_on_a_late_problem() {
    let mut wb=Workbook::new();
    wb.append_blank_sheets(2,"").unwrap();
    set(&mut wb,"A1","source");
    set(&mut wb,"B1","=1/0");
    let block=ar("A1:B1");
    for ids in [&[1,1][..],&[0,2],&[1,42],&[2,1],&[]] {
        assert!(wb.fill_sheets(block,ids,false,false).is_err());
    }
    assert!(wb.fill_sheets(block,&[1,2],true,false).is_err());
    wb.sheets[2].protected=true;
    assert!(wb.fill_sheets(block,&[1,2],false,false).is_err());
    wb.sheets[2].protected=false;
    assert!(wb.fill_sheets(ar("A1:A50001"),&[1,2],false,false).is_err());
    wb.set_validation(Area {sheet:2,..block},"cell-content-is-between(1,10)").unwrap();
    assert!(wb.fill_sheets(block,&[1,2],false,false).is_err());
    assert!(wb.cell(1,0,0).is_none());
    assert!(wb.cell(2,0,0).is_none());
}

#[test]
fn ordered_print_ranges_follow_lines_and_undo_as_one_list() {
    use calc_engine::workbook::LineOp;
    let mut wb=Workbook::new();
    let a=ar("A1:B2");
    let b=ar("E5:F6");
    let xml=|wb:&Workbook|String::from_utf8(zip::Zip::open(&ods::save(wb)).unwrap()
        .read("content.xml",100000).unwrap().unwrap()).unwrap();
    wb.set_print_areas(0,&[a,b]).unwrap();
    let saved=xml(&wb);
    assert!(saved.contains(":.$B$2 ") && saved.contains(":.$F$6"));
    for ranges in [vec![a,a],vec![a,Area {sheet:1,..b}],vec![a;257]] {
        assert!(wb.set_print_areas(0,&ranges).is_err());
        assert_eq!(saved,xml(&wb));
    }
    wb.edit_lines(LineOp {sheet:0,rows:true,at:0,n:2,insert:false}).unwrap();
    assert!(!xml(&wb).contains(":.$B$2"));
    assert!(xml(&wb).contains(":.$F$4"));
    wb.undo().unwrap();
    assert_eq!(saved,xml(&wb));
    wb.redo().unwrap();
    assert!(xml(&wb).contains(":.$F$4"));
    wb.undo().unwrap();
    assert_eq!(saved,xml(&wb));
    wb.set_print_area(0,None).unwrap();
    assert!(!xml(&wb).contains("table:print-ranges"));
    wb.undo().unwrap();
    assert_eq!(saved,xml(&wb));
    wb.redo().unwrap();
    assert!(!xml(&wb).contains("table:print-ranges"));
}

#[test]
fn inserted_rows_inherit_manual_hiding_from_the_displaced_row_except_at_the_top() {
    use calc_engine::workbook::LineOp;
    for (first,last) in [(1,1),(1,2),(0,2),(2,5)] {
        for at in 0..7 {
            let mut wb=Workbook::new();
            for i in 0..7 {wb.set_input(0,i,0,"item").unwrap();}
            wb.set_row_visibility(0,first,last+1,true).unwrap();
            let hidden=|wb:&Workbook,r|wb.row_visibility.iter().rev()
                .find(|edit|edit.start<=r && r<edit.end).is_some_and(|edit|edit.hidden);
            let mut expected:Vec<bool>=(0..7).map(|r|first<=r && r<=last).collect();
            let inherit=at>0 && expected[at as usize];
            expected.splice(at as usize..at as usize,[inherit;2]);
            wb.edit_lines(LineOp {sheet:0,rows:true,at,n:2,insert:true}).unwrap();
            for r in 0..9 {assert_eq!(hidden(&wb,r),expected[r as usize]);}
            wb.undo().unwrap();
            for r in 0..7 {assert_eq!(hidden(&wb,r),first<=r && r<=last);}
            wb.redo().unwrap();
            for r in 0..9 {assert_eq!(hidden(&wb,r),expected[r as usize]);}
        }
    }
}

#[test]
fn navigation_notes_resolve_current_addresses_and_ignore_deleted_and_hidden_notes() {
    use calc_engine::workbook::LineOp;
    let mut wb=Workbook::new();
    wb.add_sheet("More").unwrap();
    wb.comment(1,0,0,"Hidden later").unwrap();
    wb.comment(0,3,4,"Replace").unwrap();
    wb.comment(0,1,5,"First").unwrap();
    let saved=ods::save(&wb);
    let mut opened=ods::load(&saved).unwrap().wb;
    assert_eq!(opened.navigation_notes().0,vec![(0,1,5,"First".into()),(0,3,4,"Replace".into()),(1,0,0,"Hidden later".into())]);
    opened.comment(0,3,4,"After").unwrap();
    opened.comment(0,1,5,"").unwrap();
    opened.set_tab_hidden(1,true).unwrap();
    opened.edit_lines(LineOp{sheet:0,rows:true,at:2,n:2,insert:true}).unwrap();
    assert_eq!(opened.navigation_notes(),(vec![(0,5,4,"After".into())],false));
    opened.undo().unwrap();
    assert_eq!(opened.navigation_notes().0,vec![(0,3,4,"After".into())]);
}

#[test]
fn fill_sheets_distinguishes_explicit_relative_and_fixed_sheet_references() {
    let mut wb=Workbook::new();
    wb.append_blank_sheets(3,"").unwrap();
    for i in 0..4 {wb.set_input(i,0,0,&(11*(i+1)).to_string()).unwrap();}
    set(&mut wb,"B1","=Sheet1.A1*2");
    set(&mut wb,"C1","=$Sheet1.A1*2");
    set(&mut wb,"D1","=SUM(Sheet2.$A$1:A2)");
    set(&mut wb,"E1","=Sheet4.A1");
    let display=|w:&Workbook,s,c|w.display_cell(w.cell(s,0,c).unwrap()).0;
    wb.fill_sheets(ar("B1:E1"),&[2],false,false).unwrap();
    assert_eq!(display(&wb,2,1),"66");
    assert_eq!(display(&wb,2,2),"22");
    assert_eq!(display(&wb,2,3),"44");
    assert!(wb.input_text(2,0,4).contains("#REF!"));
    wb.undo().unwrap();
    assert!(wb.cell(2,0,1).is_none());
    wb.redo().unwrap();
    assert_eq!(display(&wb,2,1),"66");
    wb.fill_sheets(Area{sheet:2,..ar("B1:C1")},&[1],false,false).unwrap();
    assert_eq!(display(&wb,1,1),"44");
    assert_eq!(display(&wb,1,2),"22");
}

#[test]
fn copy_between_tabs_shifts_explicit_sheet_names_and_cell_anchors_independently() {
    let mut wb=Workbook::new();
    wb.append_blank_sheets(3,"").unwrap();
    for i in 0..4 {
        wb.set_input(i,0,0,&(11*(i+1)).to_string()).unwrap();
        wb.set_input(i,1,0,&(101*(i+1)).to_string()).unwrap();
    }
    let formulas=["=A1*2","=Sheet1.A1*2","=$Sheet1.A1*2","=Sheet2.A1+1","=$Sheet2.A1+1",
        "=Sheet2.$A$1+2","=SUM(Sheet1.A1:A2)","=Sheet4.A1"];
    for (i,formula) in formulas.iter().enumerate(){wb.set_input(0,0,i as u32+1,formula).unwrap();}
    let src=ar("B1:I1");
    let dst=Area{sheet:2,..ar("B2:I2")};
    wb.copy_range(src,dst).unwrap();
    let results=|w:&Workbook| (1..8).map(|col|w.display_cell(w.cell(2,1,col).unwrap()).0).collect::<Vec<_>>();
    assert_eq!(results(&wb),["606","606","202","405","203","46","303"]);
    assert!(wb.input_text(2,1,8).contains("#REF!"));
    wb.undo().unwrap();
    assert!(wb.cell(2,1,1).is_none());
    wb.redo().unwrap();
    assert_eq!(results(&wb)[1],"606");
    wb.copy_range(Area{sheet:2,..ar("B2:H2")},Area{sheet:1,..ar("B1:H1")}).unwrap();
    assert_eq!(wb.input_text(1,0,2),"=Sheet2.A1*2");
    assert_eq!(wb.input_text(1,0,3),"=$Sheet1.A1*2");
    wb.set_input(2,1,0,"6").unwrap();
    assert_eq!(results(&wb),["12","12","202","405","203","46","6"]);
}

#[test]
fn copying_to_visible_rows_moves_relative_worksheet_references_per_destination() {
    let mut wb=Workbook::new();
    wb.append_blank_sheets(2,"").unwrap();
    set(&mut wb,"B1","=Sheet1.$A1");
    set(&mut wb,"B2","=Sheet1.$A2");
    wb.set_grid_filter(2,2,vec![true,false,true]).unwrap();
    wb.set_input(2,3,1,"unchanged").unwrap();
    wb.copy_range(ar("B1:B2"),Area{sheet:2,..ar("B3:B5")}).unwrap();
    assert_eq!(wb.input_text(2,2,1),"=Sheet3.$A3");
    assert_eq!(wb.input_text(2,3,1),"unchanged");
    assert_eq!(wb.input_text(2,4,1),"=Sheet3.$A5");
}

#[test]
fn grouped_numeric_stop_rules_check_every_sheet_before_one_edit_and_survive_ods() {
    let mut wb=Workbook::new();
    wb.append_blank_sheets(2,"").unwrap();
    let a=ar("A1:A1");
    wb.set_validation(Area{sheet:1,..a},"cell-content-is-decimal-number() and cell-content-is-between(2,8)").unwrap();
    wb.set_validation(Area{sheet:2,..a},"cell-content-is-whole-number() and cell-content()<=5").unwrap();
    let mut imported=ods::load(&ods::save(&wb)).unwrap().wb;
    for w in [&mut wb,&mut imported] {
        w.set_group_input(&[0,1,2],0,0,"4").unwrap();
        for rejected in ["1","7","4.5","text","=2+2"] {
            assert!(w.set_group_input(&[0,1,2],0,0,rejected).is_err());
            for s in 0..3 {assert_eq!(w.input_text(s,0,0),"4");}
        }
        w.undo().unwrap();
        for s in 0..3 {assert_eq!(w.input_text(s,0,0),"");}
        w.redo().unwrap();
        for s in 0..3 {assert_eq!(w.input_text(s,0,0),"4");}
        w.set_group_input(&[0,1,2],0,0,"").unwrap();
    }
}

#[test]
fn grouped_numeric_rules_distinguish_strict_edges_and_reject_unknown_bounds() {
    let mut w=Workbook::new();
    w.append_blank_sheets(1,"").unwrap();
    for (test,yes,no) in [("cell-content-is-not-between(2,5)","6","2"),("cell-content()>=4","4","3"),
        ("cell-content()<4","3.5","4"),("cell-content()>4","4.5","4"),("cell-content()=3","3","4"),
        ("cell-content()!=4","3","4")] {
        w.set_validation(ar("A1:A1"),&format!("cell-content-is-decimal-number() and {test}")).unwrap();
        w.set_group_input(&[0,1],0,0,yes).unwrap();
        assert!(w.set_group_input(&[0,1],0,0,no).is_err());
        assert_eq!(w.input_text(1,0,0),yes);
    }
    w.set_validation(ar("A1:A1"),"cell-content-is-whole-number() and cell-content()>[.B1]").unwrap();
    assert!(w.set_group_input(&[0,1],0,0,"7").is_err());
}

#[test]
fn grouped_literal_choices_check_every_cell_including_punctuation_after_reopen() {
    let mut wb=Workbook::new();
    wb.append_blank_sheets(2,"").unwrap();
    let a=ar("A1:A1");
    wb.set_validation(Area{sheet:1,..a},r#"cell-content-is-in-list("North";"A;B";"D,E";"Say ""Yes""";"3")"#).unwrap();
    wb.set_validation(Area{sheet:2,..a},r#"cell-content-is-in-list("South";"A;B";"D,E";"Say ""Yes""";"3")"#).unwrap();
    let mut opened=ods::load(&ods::save(&wb)).unwrap().wb;
    for w in [&mut wb,&mut opened] {
        for label in ["A;B","D,E","3.0",r#"Say "Yes""#] {
            w.set_group_input(&[0,1,2],0,0,label).unwrap();
        }
        for value in ["North","South","A","B","E","=3"] {
            assert!(w.set_group_input(&[0,1,2],0,0,value).is_err());
            for s in 0..3 {assert_eq!(w.input_text(s,0,0),r#"Say "Yes""#);}
        }
        w.undo().unwrap();
        for s in 0..3 {assert_eq!(w.input_text(s,0,0),"3");}
        w.redo().unwrap();
        for s in 0..3 {assert_eq!(w.input_text(s,0,0),r#"Say "Yes""#);}
    }
}

#[test]
fn grouped_entry_never_interprets_a_nonliteral_list_as_a_label() {
    let mut w=Workbook::new();
    w.append_blank_sheets(1,"").unwrap();
    for label in ["Allowed","[.A2:.A4]"] {
        w.set_validation(ar("A1:A1"),&format!("cell-content-is-in-list({label})")).unwrap();
        assert!(w.set_group_input(&[0,1],0,0,label).is_err());
        assert!(w.cell(1,0,0).is_none());
    }
}

#[test]
fn group_range_lists_use_the_proposed_values_and_keep_the_current_group_on_rejection() {
    let mut wb=Workbook::new();
    wb.append_blank_sheets(2,"").unwrap();
    set(&mut wb,"A1","Base");
    set(&mut wb,"B1",r#"=IF(A1="Green";"Red";"Green")"#);
    set(&mut wb,"B2","Blue");
    wb.set_validation(Area{sheet:2,..ar("A1:A1")},"cell-content-is-in-list([$Sheet1.$B$1:.$B$2])").unwrap();
    let mut imported=ods::load(&ods::save(&wb)).unwrap().wb;
    for w in [&mut wb,&mut imported] {
        assert_eq!(show(w,"B1"),"Green");
        assert!(w.set_group_input(&[0,1,2],0,0,"Green").is_err());
        assert_eq!(show(w,"A1"),"Base");
        assert!(w.cell(2,0,0).is_none());
        w.set_group_input(&[0,1,2],0,0,"Blue").unwrap();
        assert_eq!(w.input_text(2,0,0),"Blue");
        w.undo().unwrap();
        assert_eq!(show(w,"A1"),"Base");
        w.redo().unwrap();
        assert_eq!(show(w,"A1"),"Blue");
    }
}

#[test]
fn grouped_list_validation_tracks_named_ranges_but_refuses_self_assignment() {
    let mut wb=Workbook::new();
    wb.append_blank_sheets(1,"").unwrap();
    set(&mut wb,"B1","Oslo");
    wb.set_range_name("Cities",Some(ar("B1:B2"))).unwrap();
    wb.set_validation(Area{sheet:1,..ar("A1:A1")},"cell-content-is-in-list(Cities)").unwrap();
    wb.set_group_input(&[0,1],0,0,"Oslo").unwrap();
    set(&mut wb,"B1","York");
    assert!(wb.set_group_input(&[0,1],0,0,"Oslo").is_err());
    wb.set_group_input(&[0,1],0,0,"York").unwrap();
    wb.set_range_name("Cities",Some(ar("A1:A2"))).unwrap();
    assert!(wb.set_group_input(&[0,1],0,0,"York").is_err());
}

#[test]
fn validated_fill_checks_frozen_results_and_typed_text_before_any_change() {
    let mut wb=Workbook::new();
    wb.append_blank_sheets(2,"").unwrap();
    for s in [1,2] {
        wb.set_input(s,0,0,"4").unwrap();
        wb.set_input(s,0,1,"Old").unwrap();
    }
    set(&mut wb,"A1","=2+3");
    set(&mut wb,"B1","New");
    wb.set_validation(Area{sheet:2,..ar("A1:A1")},"cell-content-is-whole-number() and cell-content-is-between(1,5)").unwrap();
    wb.set_validation(Area{sheet:1,..ar("B1:B1")},r#"cell-content-is-in-list("Old";"New")"#).unwrap();
    let block=ar("A1:B1");
    wb.fill_sheets(block,&[1,2],false,false).unwrap();
    assert_eq!(wb.input_text(2,0,0),"=2+3");
    wb.undo().unwrap();
    wb.fill_sheets(block,&[1,2],true,false).unwrap();
    for s in [1,2] {
        assert_eq!(wb.input_text(s,0,0),"5");
        assert_eq!(wb.input_text(s,0,1),"New");
    }
    wb.undo().unwrap();
    assert_eq!(wb.input_text(1,0,1),"Old");
    for rejected in ["6","'5","=8+1"] {
        set(&mut wb,"A1",rejected);
        assert!(wb.fill_sheets(block,&[1,2],true,false).is_err());
        assert_eq!(wb.input_text(1,0,0),"4");
        assert_eq!(wb.input_text(2,0,1),"Old");
    }
}

#[test]
fn skipped_blanks_leave_unsupported_validation_untouched() {
    let mut wb=Workbook::new();
    wb.append_blank_sheets(1,"").unwrap();
    set(&mut wb,"A1","New");
    wb.set_input(1,0,1,"keep").unwrap();
    wb.set_validation(Area{sheet:1,..ar("B1:B1")},"is-true-formula([.A1]>0)").unwrap();
    assert!(wb.fill_sheets(ar("A1:B1"),&[1],true,false).is_err());
    wb.fill_sheets(ar("A1:B1"),&[1],true,true).unwrap();
    assert_eq!(wb.input_text(1,0,1),"keep");
}

#[test]
fn validated_formula_fill_checks_the_target_value_and_commits_once() {
    let mut w=Workbook::new();
    w.append_blank_sheets(2,"").unwrap();
    for (sheet,input) in [(0,"1"),(1,"2"),(2,"4")] {
        w.set_input(sheet,0,0,input).unwrap();
    }
    set(&mut w,"B1","=A1*2");
    w.set_validation(Area{sheet:2,..ar("B1:B1")},"cell-content-is-whole-number() and cell-content()<=6").unwrap();
    let copy=|w:&mut Workbook|w.fill_sheets(ar("B1:B1"),&[1,2],false,false);
    assert!(copy(&mut w).is_err());
    assert!(w.cell(1,0,1).is_none());
    w.set_input(2,0,0,"3").unwrap();
    copy(&mut w).unwrap();
    assert_eq!(w.display_cell(w.cell(2,0,1).unwrap()).0,"6");
    w.undo().unwrap();
    assert!(w.cell(1,0,1).is_none());
    w.redo().unwrap();
    w.set_input(1,0,0,"8").unwrap();
    assert_eq!(w.display_cell(w.cell(1,0,1).unwrap()).0,"16");
    for bad in ["=1/0","=RAND()","=99"] {
        set(&mut w,"B1",bad);
        assert!(copy(&mut w).is_err());
        assert_eq!(w.input_text(1,0,1),"=A1*2");
    }
}

#[test]
fn validated_formula_fill_uses_both_new_cells_even_if_previous_values_disagree() {
    let mut w=Workbook::new();
    w.append_blank_sheets(2,"").unwrap();
    w.set_input(2,0,0,"99").unwrap();
    set(&mut w,"A1","2");
    set(&mut w,"B1","=A1+1");
    w.set_validation(Area{sheet:2,..ar("B1:B1")},"cell-content-is-whole-number() and cell-content()=3").unwrap();
    w.fill_sheets(ar("A1:B1"),&[1,2],false,false).unwrap();
    assert_eq!(w.display_cell(w.cell(2,0,1).unwrap()).0,"3");
}

#[test]
fn fill_live_lists_observe_writes_to_other_target_sheets_before_checking() {
    let mut w=Workbook::new();
    w.append_blank_sheets(2,"").unwrap();
    w.set_input(1,0,0,"Red").unwrap();
    w.set_input(2,0,0,"Green").unwrap();
    w.set_validation(Area{sheet:1,..ar("A1:A1")},"cell-content-is-in-list([$Sheet3.$B$1:.$B$2])").unwrap();
    set(&mut w,"A1","Blue");
    set(&mut w,"B1","Blue");
    w.fill_sheets(ar("A1:B1"),&[1,2],true,false).unwrap();
    assert_eq!(w.input_text(1,0,0),"Blue");
    assert_eq!(w.input_text(2,0,1),"Blue");
    w.undo().unwrap();
    assert_eq!(w.input_text(1,0,0),"Red");
    assert_eq!(w.input_text(2,0,1),"");
    w.redo().unwrap();
    set(&mut w,"B1","Yellow");
    assert!(w.fill_sheets(ar("A1:B1"),&[1,2],true,false).is_err());
    assert_eq!(w.input_text(2,0,1),"Blue");
}

#[test]
fn filled_formula_must_belong_to_current_named_list_and_not_itself() {
    let mut w=Workbook::new();
    w.append_blank_sheets(1,"").unwrap();
    set(&mut w,"A1","=B1*2");
    set(&mut w,"C1","4");
    w.set_input(1,0,1,"2").unwrap();
    w.set_range_name("Allowed",Some(ar("C1:C2"))).unwrap();
    w.set_validation(Area{sheet:1,..ar("A1:A1")},"cell-content-is-in-list(Allowed)").unwrap();
    w.fill_sheets(ar("A1:A1"),&[1],false,false).unwrap();
    assert_eq!(w.input_text(1,0,0),"=B1*2");
    set(&mut w,"C1","7");
    assert!(w.fill_sheets(ar("A1:A1"),&[1],false,false).is_err());
    w.set_range_name("Allowed",Some(Area{sheet:1,..ar("A1:A2")})).unwrap();
    assert!(w.fill_sheets(ar("A1:A1"),&[1],false,false).is_err());
}

#[test]
fn open_column_groups_keep_nested_detail_and_survive_edit_history() {
    use calc_engine::workbook::LineOp;
    let bytes=package(&sheet_xml(r#"<table:table-column/><table:table-column-group><table:table-column/>
        <table:table-column-group table:display="false"><table:table-column table:number-columns-repeated="2" table:visibility="collapse"/></table:table-column-group>
        <table:table-column table:number-columns-repeated="3"/></table:table-column-group>
        <table:table-column table:visibility="collapse"/><table:table-row><table:table-cell/></table:table-row>"#));
    let mut wb=ods::load(&bytes).unwrap().wb;
    let source=ods::Original{package:bytes,sheets:1};
    let text=|w:&mut Workbook|String::from_utf8(zip::Zip::open(&ods::save_patched(w,&source).unwrap())
        .unwrap().read("content.xml",100000).unwrap().unwrap()).unwrap();
    wb.set_column_outline(0,0,true).unwrap();
    assert_eq!(text(&mut wb).matches("table:display=\"false\"").count(),2);
    wb.undo().unwrap();
    assert_eq!(text(&mut wb).matches("table:display=\"false\"").count(),1);
    wb.redo().unwrap();
    wb.set_column_outline(0,0,false).unwrap();
    wb.set_column_outline(0,1,false).unwrap();
    assert_eq!(text(&mut wb).matches("table:visibility=\"collapse\"").count(),1);
    wb.edit_lines(LineOp{sheet:0,rows:false,at:0,n:1,insert:true}).unwrap();
    wb.undo().unwrap();
    assert_eq!(text(&mut wb).matches("table:visibility=\"collapse\"").count(),1);
    assert!(wb.set_column_outline(0,42,true).is_err());
    wb.sheets[0].protected=true;
    assert!(wb.set_column_outline(0,0,true).is_err());
}

#[test]
fn column_levels_are_reversible_and_show_detail_opens_only_the_requested_subtree() {
    let xml=sheet_xml(r#"<table:table-column-group><table:table-column/>
        <table:table-column-group><table:table-column/></table:table-column-group>
        </table:table-column-group><table:table-column-group><table:table-column/></table:table-column-group>
        <table:table-row><table:table-cell/></table:table-row>"#);
    let original=package(&xml);
    let mut wb=ods::load(&original).unwrap().wb;
    let source=ods::Original{package:original,sheets:1};
    let hidden=|w:&mut Workbook|String::from_utf8(zip::Zip::open(&ods::save_patched(w,&source).unwrap())
        .unwrap().read("content.xml",100000).unwrap().unwrap()).unwrap().matches("table:display=\"false\"").count();
    wb.show_column_level(0,0).unwrap();
    assert_eq!(hidden(&mut wb),2);
    wb.set_column_outline(0,1,true).unwrap();
    assert_eq!(hidden(&mut wb),3);
    wb.expand_column_detail(0,0).unwrap();
    assert_eq!(hidden(&mut wb),1);
    wb.undo().unwrap();
    assert_eq!(hidden(&mut wb),3);
    wb.show_column_level(0,1).unwrap();
    assert_eq!(hidden(&mut wb),1);
    wb.show_column_level(0,2).unwrap();
    assert_eq!(hidden(&mut wb),0);
    assert!(wb.show_column_level(0,3).is_err());
    assert!(wb.expand_column_detail(0,999).is_err());
    wb.undo().unwrap();
    assert_eq!(hidden(&mut wb),1);
}

#[test]
fn column_group_creation_splits_repeated_declarations_and_preserves_nested_states() {
    use calc_engine::workbook::LineOp;
    let mut wb=Workbook::new();
    set(&mut wb,"J1","Summary");
    wb.group_columns(0,2,4).unwrap();
    wb.group_columns(0,1,7).unwrap();
    assert!(wb.group_columns(0,1,7).is_err());
    assert!(wb.group_columns(0,3,8).is_err());
    assert!(wb.group_columns(0,0,1024).is_err());
    wb.set_column_outline(0,0,true).unwrap();
    let saved=ods::save(&wb);
    let mut imported=ods::load(&saved).unwrap().wb;
    imported.set_column_outline(0,1,false).unwrap();
    imported.group_columns(0,4,7).unwrap();
    let source=ods::Original{package:saved,sheets:1};
    let changed=ods::save_patched(&mut imported,&source).unwrap();
    let mut reopened=ods::load(&changed).unwrap().wb;
    assert!(reopened.group_columns(0,4,7).is_err());
    assert!(reopened.group_columns(0,2,4).is_err());
    assert!(reopened.group_columns(0,1,7).is_err());
    wb.edit_lines(LineOp{sheet:0,rows:false,at:0,n:1,insert:true}).unwrap();
    let mut shifted=ods::load(&ods::save(&wb)).unwrap().wb;
    assert!(shifted.group_columns(0,2,8).is_err());
}

#[test]
fn column_group_creation_preserves_header_containers_and_undo_state() {
    let bytes=package(&sheet_xml(r#"<table:table-header-columns><table:table-column/></table:table-header-columns>
        <table:table-row><table:table-cell/></table:table-row>"#));
    let mut imported=ods::load(&bytes).unwrap().wb;
    assert!(imported.group_columns(0,0,4).is_err());
    let mut w=Workbook::new();
    w.group_columns(0,6,9).unwrap();
    w.undo().unwrap();
    assert!(w.show_column_level(0,0).is_err());
    w.redo().unwrap();
    let mut copy=ods::load(&ods::save(&w)).unwrap().wb;
    assert!(copy.group_columns(0,6,9).is_err());
}

#[test]
fn ungrouping_folded_columns_retains_hides_but_clear_outlines_reveals_detail() {
    let mut w=Workbook::new();
    set(&mut w,"J1","Total");
    w.group_columns(0,1,7).unwrap();
    w.group_columns(0,2,4).unwrap();
    w.set_column_outline(0,1,true).unwrap();
    w.set_column_visibility(0,8,8,true).unwrap();
    w.remove_column_outline(0,Some(1)).unwrap();
    assert_eq!(w.column_visibility.get(&(0,2)),Some(&true));
    assert!(w.set_column_outline(0,1,false).is_err());
    w.undo().unwrap();
    assert!(!w.column_visibility.contains_key(&(0,2)));
    w.redo().unwrap();
    assert_eq!(w.column_visibility.get(&(0,3)),Some(&true));
    w.undo().unwrap();
    w.remove_column_outline(0,None).unwrap();
    assert_eq!(w.column_visibility.len(),1);
    assert!(w.show_column_level(0,0).is_err());
    let mut opened=ods::load(&ods::save(&w)).unwrap().wb;
    assert!(opened.show_column_level(0,0).is_err());
    w.undo().unwrap();
    w.show_column_level(0,2).unwrap();
}

#[test]
fn removing_a_parent_promotes_nested_columns_on_reopen() {
    let mut w=Workbook::new();
    w.group_columns(0,1,7).unwrap();
    w.group_columns(0,2,4).unwrap();
    w.remove_column_outline(0,Some(0)).unwrap();
    let mut opened=ods::load(&ods::save(&w)).unwrap().wb;
    assert!(opened.show_column_level(0,2).is_err());
    opened.show_column_level(0,1).unwrap();
    assert!(opened.group_columns(0,2,4).is_err());
    opened.group_columns(0,1,7).unwrap();
}

#[test]
fn horizontal_summary_detection_deduplicates_nested_groups_without_changing_rows() {
    let mut w=Workbook::new();
    set(&mut w,"D1","=SUM(A1:C1)");
    set(&mut w,"D2","=SUM(A2:C2)");
    set(&mut w,"G1","=AVERAGE(E1:F1)");
    set(&mut w,"H1","=MAX(A1:G1)");
    set(&mut w,"A4","=SUM(A1:A3)");
    w.auto_outline_rows(ar("A1:H4")).unwrap();
    w.auto_outline_columns(ar("A1:H4")).unwrap();
    assert!(w.auto_outline_columns(ar("A1:H4")).is_err());
    let mut loaded=ods::load(&ods::save(&w)).unwrap().wb;
    loaded.show_column_level(0,2).unwrap();
    assert!(loaded.show_column_level(0,3).is_err());
    for (start,end) in [(0,3),(4,6),(0,7)] {assert!(loaded.group_columns(0,start,end).is_err());}
    w.undo().unwrap();
    assert!(w.show_column_level(0,0).is_err());
    assert!(w.auto_outline_rows(ar("A1:H4")).is_err());
    w.redo().unwrap();
    w.show_column_level(0,2).unwrap();
}

#[test]
fn crossing_or_disconnected_summary_columns_leave_the_sheet_untouched() {
    let mut w=Workbook::new();
    set(&mut w,"D1","=SUM(A1:C1)");
    set(&mut w,"F2","=MAX(C2:E2)");
    set(&mut w,"J1","=SUM(G1:H1)");
    assert!(w.auto_outline_columns(ar("A1:J2")).is_err());
    assert!(w.auto_outline_columns(ar("G1:J2")).is_err());
    assert!(w.show_column_level(0,1).is_err());
    w.auto_outline_columns(ar("A1:D1")).unwrap();
}

#[test]
fn repeat_print_titles_split_runs_and_survive_clear_and_undo() {
    let mut w=Workbook::new();
    set(&mut w,"A1","Header");
    set(&mut w,"F8","Last");
    w.set_print_titles(0,Some((0,2)),Some((0,2))).unwrap();
    let saved=ods::save(&w);
    let content=|bytes:&[u8]|String::from_utf8(zip::Zip::open(bytes).unwrap().read("content.xml",100000).unwrap().unwrap()).unwrap();
    assert_eq!(content(&saved).matches("<table:table-header-").count(),2);
    let mut opened=ods::load(&saved).unwrap().wb;
    assert_eq!(show(&opened,"F8"),"Last");
    let source=ods::Original {package:saved,sheets:1};
    opened.set_print_titles(0,Some((0,0)),None).unwrap();
    let cleared=ods::save_patched(&mut opened,&source).unwrap();
    assert_eq!(content(&cleared).matches("<table:table-header-").count(),1);
    opened.undo().unwrap();
    let restored=ods::save_patched(&mut opened,&source).unwrap();
    assert_eq!(content(&restored).matches("<table:table-header-").count(),2);
}

#[test]
fn print_title_rules_check_worksheet_bounds_before_editing_either_axis() {
    let mut w=Workbook::new();
    set(&mut w,"A1","A");
    assert!(w.set_print_titles(0,Some((0,1)),Some((1,1025))).is_err());
    assert!(w.set_print_titles(0,Some((3,1)),None).is_err());
    w.set_print_titles(0,Some((2,5)),Some((1,5))).unwrap();
    assert!(w.group_columns(0,1,4).is_err());
    let mut opened=ods::load(&ods::save(&w)).unwrap().wb;
    assert_eq!(show(&opened,"A1"),"A");
    opened.sheets[0].protected=true;
    assert!(opened.set_print_titles(0,Some((0,0)),None).is_err());
}

#[test]
fn imported_print_titles_move_instead_of_expanding_on_a_leading_insertion() {
    use calc_engine::workbook::LineOp;
    let mut w=Workbook::new();
    set(&mut w,"A1","Title");
    set(&mut w,"D5","Last");
    w.set_print_titles(0,Some((0,2)),Some((0,2))).unwrap();
    let data=ods::save(&w);
    let mut w=ods::load(&data).unwrap().wb;
    let source=ods::Original{package:data,sheets:1};
    for rows in [true,false] { w.edit_lines(LineOp{sheet:0,rows,at:0,n:1,insert:true}).unwrap(); }
    let bytes=ods::save_patched(&mut w,&source).unwrap();
    let text=String::from_utf8(zip::Zip::open(&bytes).unwrap().read("content.xml",100000).unwrap().unwrap()).unwrap();
    assert!(text.find("<table:table-row>").unwrap()<text.find("<table:table-header-rows>").unwrap());
    assert!(text.find("<table:table-column").unwrap()<text.find("<table:table-header-columns>").unwrap());
    let opened=ods::load(&bytes).unwrap().wb;
    assert_eq!(show(&opened,"B2"),"Title");
    assert_eq!(show(&opened,"E6"),"Last");
}

#[test]
fn manual_page_breaks_split_repeated_lines_and_restore_on_undo() {
    use calc_engine::workbook::LineOp;
    let mut w=Workbook::new();
    set(&mut w,"A1","Start");
    set(&mut w,"G10","Finish");
    let output=|w:&Workbook|String::from_utf8(zip::Zip::open(&ods::save(w)).unwrap()
        .read("content.xml",100000).unwrap().unwrap()).unwrap();
    assert!(w.set_page_break(0,true,0,true).is_err());
    assert!(w.set_page_break(0,false,7,true).is_err());
    w.set_page_break(0,true,3,true).unwrap();
    w.set_page_break(0,true,5,true).unwrap();
    w.set_page_break(0,false,3,true).unwrap();
    let xml=output(&w);
    assert_eq!(xml.matches("fo:break-before=\"page\"").count(),3);
    assert_eq!(show(&ods::load(&ods::save(&w)).unwrap().wb,"G10"),"Finish");
    w.edit_lines(LineOp{sheet:0,rows:true,at:3,n:1,insert:true}).unwrap();
    assert!(output(&w).contains("ow_break_1_1_4"));
    w.undo().unwrap();
    assert_eq!(output(&w),xml);
    w.set_page_break(0,false,3,false).unwrap();
    assert_eq!(output(&w).matches("fo:break-before=\"page\"").count(),2);
    w.undo().unwrap();
    assert_eq!(output(&w),xml);
    w.redo().unwrap();
    assert!(output(&w).contains("fo:break-before=\"auto\""));
}

#[test]
fn page_break_styles_keep_existing_row_height_and_other_formatting() {
    let xml=sheet_xml(r#"<table:table-row table:style-name="size" table:number-rows-repeated="3"><table:table-cell office:value-type="string"><text:p>X</text:p></table:table-cell></table:table-row>"#)
        .replace("<office:body>",r##"<office:automatic-styles><style:style style:name="size" style:family="table-row"><style:table-row-properties style:row-height="1cm" fo:background-color="#123456"/></style:style></office:automatic-styles><office:body>"##);
    let bytes=package(&xml);
    let mut w=ods::load(&bytes).unwrap().wb;
    w.set_page_break(0,true,1,true).unwrap();
    let saved=ods::save_patched(&mut w,&ods::Original{package:bytes,sheets:1}).unwrap();
    let out=String::from_utf8(zip::Zip::open(&saved).unwrap().read("content.xml",100000).unwrap().unwrap()).unwrap();
    assert_eq!(out.matches("style:row-height=\"1cm\"").count(),2);
    assert_eq!(out.matches("#123456").count(),2);
    assert_eq!(show(&ods::load(&saved).unwrap().wb,"A3"),"X");
}

#[test]
fn inserted_rows_do_not_clone_the_manual_page_break_on_the_previous_row() {
    use calc_engine::workbook::LineOp;
    let mut w=Workbook::new();
    set(&mut w,"A1","Start");
    set(&mut w,"E8","End");
    w.set_page_break(0,true,3,true).unwrap();
    w.set_page_break(0,false,2,true).unwrap();
    let bytes=ods::save(&w);
    let mut copy=ods::load(&bytes).unwrap().wb;
    copy.edit_lines(LineOp{sheet:0,rows:true,at:4,n:2,insert:true}).unwrap();
    copy.edit_lines(LineOp{sheet:0,rows:false,at:2,n:2,insert:true}).unwrap();
    let saved=ods::save_patched(&mut copy,&ods::Original{package:bytes,sheets:1}).unwrap();
    let out=String::from_utf8(zip::Zip::open(&saved).unwrap().read("content.xml",100000).unwrap().unwrap()).unwrap();
    assert_eq!(out.matches("table:style-name=\"ow_break_1_1_3\"").count(),1);
    assert_eq!(out.matches("table:style-name=\"ow_break_1_0_2\"").count(),1);
    assert_eq!(show(&ods::load(&saved).unwrap().wb,"G10"),"End");
}

#[test]
fn print_axes_are_optional_mutually_exclusive_and_reversible() {
    use calc_engine::workbook::PageSetup;
    let mut wb = Workbook::new();
    let page = PageSetup { paper: 0, margins: [120;4], landscape: true,
        across: true, scale: 100, fit_pages: 0, fit_axes: [1,2] };
    for invalid in [
        PageSetup { fit_axes:[0,1001], ..page }, PageSetup { scale:95, ..page },
        PageSetup { fit_pages:1, ..page }
    ] {
        assert!(wb.set_page_setup(0,invalid).is_err());
    }
    for bounds in [[1,0],[0,2],[1,2]] {
        wb.set_page_setup(0,PageSetup { fit_axes:bounds, ..page }).unwrap();
        let bytes=ods::save(&wb);
        let zip=zip::Zip::open(&bytes).unwrap();
        let xml=String::from_utf8(zip.read("styles.xml",1_000_000).unwrap().unwrap()).unwrap();
        assert_eq!(xml.contains("style:scale-to-X=\"1\""),bounds[0]>0);
        assert_eq!(xml.contains("style:scale-to-Y=\"2\""),bounds[1]>0);
        assert!(!xml.contains("style:scale-to-pages="));
        wb.undo().unwrap();
        wb.redo().unwrap();
        assert_eq!(bytes,ods::save(&wb));
    }
}

#[test]
fn page_fit_replaces_scale_and_keeps_siblings_and_history() {
    use calc_engine::workbook::PageSetup;
    let mut wb = Workbook::new();
    wb.add_sheet("Fixed").unwrap();
    let fixed = PageSetup { paper: 0, landscape: false, margins: [120; 4],
        scale: 85, fit_pages: 0, fit_axes: [0,0], across: false };
    let fit = PageSetup { scale: 100, fit_pages: 2, ..fixed };
    let styles = |book: &Workbook| {
        let pkg = ods::save(book);
        let zip = zip::Zip::open(&pkg).unwrap();
        String::from_utf8(zip.read("styles.xml", 1_000_000).unwrap().unwrap()).unwrap()
    };
    assert!(wb.set_page_setup(0, PageSetup { fit_pages: 2, ..fixed }).is_err());
    assert!(wb.set_page_setup(0, PageSetup { fit_pages: 1001, ..fit }).is_err());
    wb.set_page_setup(1, fixed).unwrap();
    wb.set_page_setup(0, fit).unwrap();
    let saved = styles(&wb);
    assert_eq!(saved.matches("style:scale-to-pages=\"2\"").count(), 1);
    assert_eq!(saved.matches("style:scale-to=\"85%\"").count(), 1);
    wb.undo().unwrap();
    assert!(!styles(&wb).contains("style:scale-to-pages"));
    wb.redo().unwrap();
    assert_eq!(styles(&wb), saved);
}

#[test]
fn worksheet_page_setup_has_history_and_private_master_pages() {
    use calc_engine::workbook::PageSetup;
    let mut wb = Workbook::new();
    wb.add_sheet("Second").unwrap();
    let page = PageSetup {paper:1,landscape:true,margins:[100,121,130,140],scale:125,fit_pages:0,fit_axes:[0,0],across:true};
    assert!(wb.set_page_setup(1,PageSetup{margins:[u32::MAX;4],..page}).is_err());
    assert!(wb.set_page_setup(1,PageSetup{scale:401,..page}).is_err());
    wb.sheets[1].protected=true;
    assert!(wb.set_page_setup(1,page).is_err());
    wb.sheets[1].protected=false;
    let before=ods::save(&wb);
    assert_eq!(wb.set_page_setup(1,page).unwrap(),1);
    assert_eq!(wb.set_page_setup(1,page).unwrap(),0);
    wb.undo().unwrap();
    assert_eq!(before,ods::save(&wb));
    wb.redo().unwrap();
    let original=ods::Original{package:ods::save(&wb),sheets:2};
    let mut copy=ods::load(&original.package).unwrap().wb;
    copy.set_page_setup(1,PageSetup{paper:0,landscape:false,..page}).unwrap();
    copy.set_tab_color(1,Some(0x21ab45)).unwrap();
    let bytes=ods::save_patched(&mut copy,&original).unwrap();
    let zip=zip::Zip::open(&bytes).unwrap();
    let styles=String::from_utf8(zip.read("styles.xml",1000000).unwrap().unwrap()).unwrap();
    assert!(styles.contains("279.4mm") && styles.contains("297.0mm"));
    assert_eq!(styles.matches("<style:master-page ").count(),2);
    assert_eq!(ods::load(&bytes).unwrap().wb.sheets[1].tab_color,Some(0x21ab45));
}

#[test]
fn grouped_entry_does_not_assume_consent_to_an_imported_warning() {
    let mut wb=Workbook::new();
    wb.add_sheet("Other").unwrap();
    let area=Area{sheet:1,..ar("A1:A1")};
    wb.set_validation(area,"cell-content-is-whole-number() and cell-content()<=5").unwrap();
    let doc=ods::save(&wb);
    let zip=zip::Zip::open(&doc).unwrap();
    let xml=String::from_utf8(zip.read("content.xml",1_000_000).unwrap().unwrap()).unwrap();
    for alert in ["warning","information"] {
        let edited=xml.replace("table:message-type=\"stop\"",&format!("table:message-type=\"{alert}\""));
        assert_ne!(xml,edited);
        let mut book=ods::load(&package(&edited)).unwrap().wb;
        book.set_group_input(&[0,1],0,0,"5").unwrap();
        assert!(book.set_group_input(&[0,1],0,0,"6").is_err());
        for sheet in [0,1] {assert_eq!(book.input_text(sheet,0,0),"5");}
        book.undo().unwrap();
        for sheet in [0,1] {assert_eq!(book.input_text(sheet,0,0),"");}
    }
}

#[test]
fn grouped_predicate_sees_the_combined_recalculated_values() {
    let mut wb=Workbook::new();
    wb.add_sheet("Other").unwrap();
    set(&mut wb,"B1","=Other.A1*2");
    wb.set_validation(ar("A1:A1"),"is-true-formula(AND([.A1]>0;[.B1]=2*[.A1]))").unwrap();
    wb.set_group_input(&[0,1],0,0,"6").unwrap();
    assert_eq!(show(&wb,"B1"),"12");
    assert!(wb.set_group_input(&[0,1],0,0,"-1").is_err());
    assert_eq!(show(&wb,"B1"),"12");
    assert_eq!(wb.input_text(1,0,0),"6");
    wb.undo().unwrap();
    for s in 0..2 {assert_eq!(wb.input_text(s,0,0),"");}
    wb.set_validation(ar("A1:A1"),"is-true-formula(RAND()>0)").unwrap();
    assert!(wb.set_group_input(&[0,1],0,0,"7").is_err());
    for s in 0..2 {assert_eq!(wb.input_text(s,0,0),"");}
}

#[test]
fn grouped_text_length_and_sheet_fill_use_utf16_without_internal_quotes() {
    let mut w=Workbook::new();
    w.add_sheet("Other").unwrap();
    let area=ar("A1:A1");
    w.set_validation(Area{sheet:1,..area},"cell-content-text-length-is-between(2,3)").unwrap();
    let mut w=ods::load(&ods::save(&w)).unwrap().wb;
    for value in ["𐐀","A ","e\u{301}","A𐐀"] {
        w.set_group_input(&[0,1],0,0,value).unwrap();
        assert_eq!(w.input_text(1,0,0),value);
    }
    for value in ["A","𐐀𐐀","1234"] {
        assert!(w.set_group_input(&[0,1],0,0,value).is_err());
    }
    set(&mut w,"A1","XYZ");
    w.fill_sheets(area,&[1],false,false).unwrap();
    assert_eq!(w.input_text(1,0,0),"XYZ");
    set(&mut w,"A1","Z");
    assert!(w.fill_sheets(area,&[1],false,false).is_err());
    assert_eq!(w.input_text(1,0,0),"XYZ");
}

#[test]
fn local_validation_lists_shift_each_axis_from_the_saved_origin() {
    let mut wb=Workbook::new();
    wb.add_sheet("Other").unwrap();
    for (cell,value) in [("C1","old"),("C2","current"),("E2","mixed")] {
        set(&mut wb,cell,value);
    }
    wb.set_validation(ar("A1:B2"),"cell-content-is-in-list([.$C1:.D1])").unwrap();
    let bytes=ods::save(&wb);
    let zip=zip::Zip::open(&bytes).unwrap();
    let xml=String::from_utf8(zip.read("content.xml",1_000_000).unwrap().unwrap()).unwrap();
    let xml=xml.replace("<table:content-validation ","<table:content-validation table:base-cell-address=\"Sheet1.A1\" ");
    let mut copy=ods::load(&package(&xml)).unwrap().wb;
    assert!(copy.set_group_input(&[0,1],1,1,"old").is_err());
    copy.set_group_input(&[0,1],1,1,"mixed").unwrap();
    copy.set_group_input(&[0,1],1,1,"current").unwrap();
    assert_eq!(copy.input_text(1,1,1),"current");
    assert!(copy.set_group_input(&[0,1],1,0,"mixed").is_err());
    assert_eq!(copy.input_text(1,1,0),"");
}

#[test]
fn page_regions_preserve_literal_text_and_undo_together() {
    let mut wb=Workbook::new();
    set(&mut wb,"A1","Report");
    let original=ods::save(&wb);
    let fields=["A & B","{sheet}","<tag>","","{page} of {pages}",""].map(str::to_owned);
    let mut invalid=fields.clone();
    invalid[0]="a\nb".into();
    assert!(wb.set_page_bands(0,invalid).is_err());
    wb.set_page_bands(0,fields).unwrap();
    wb.undo().unwrap();
    assert_eq!(ods::save(&wb),original);
    wb.redo().unwrap();
    let bytes=ods::save(&wb);
    let zip=zip::Zip::open(&bytes).unwrap();
    let styles=String::from_utf8(zip.read("styles.xml",1_000_000).unwrap().unwrap()).unwrap();
    assert_eq!(styles.matches("fo:min-height=\"10mm\"").count(),2);
    for expected in ["A &amp; B","&lt;tag","<text:sheet-name","<text:page-number","<text:page-count"] {
        assert!(styles.contains(expected),"{expected}");
    }
    let mut reopened=ods::load(&bytes).unwrap().wb;
    reopened.set_page_bands(0,Default::default()).unwrap();
    let cleared=ods::save_patched(&mut reopened,&ods::Original{package:bytes,sheets:1}).unwrap();
    let zip=zip::Zip::open(&cleared).unwrap();
    let styles=String::from_utf8(zip.read("styles.xml",1_000_000).unwrap().unwrap()).unwrap();
    assert!(styles.contains(r#"<style:header style:display="false"/>"#));
}

#[test]
fn grouped_whole_bounds_shift_nested_arguments_and_refuse_unsupported_operands() {
    let mut wb=Workbook::new();
    wb.add_sheet("Other").unwrap();
    set(&mut wb,"C1","1");
    set(&mut wb,"C2","6");
    wb.set_validation(ar("A1:A2"),"cell-content-is-whole-number() and cell-content-is-between(MIN(1;2),MAX(2;[.C1]))").unwrap();
    let package_bytes=ods::save(&wb);
    let zip=zip::Zip::open(&package_bytes).unwrap();
    let xml=String::from_utf8(zip.read("content.xml",1_000_000).unwrap().unwrap()).unwrap();
    let xml=xml.replace("<table:content-validation ","<table:content-validation table:base-cell-address=\"Sheet1.A1\" ");
    let mut copy=ods::load(&package(&xml)).unwrap().wb;
    copy.set_group_input(&[0,1],1,0,"6").unwrap();
    assert!(copy.set_group_input(&[0,1],1,0,"5.5").is_err());
    assert!(copy.set_group_input(&[0,1],0,0,"6").is_err());
    assert_eq!(copy.input_text(1,1,0),"6");
    for operand in ["RAND()","[.C1:.C2]","1/0"] {
        let unsafe_xml=xml.replace("MAX(2;[.C1])",operand);
        let mut blocked=ods::load(&package(&unsafe_xml)).unwrap().wb;
        assert!(blocked.set_group_input(&[0,1],1,0,"2").is_err());
        assert_eq!(blocked.input_text(1,1,0),"");
    }
}

#[test]
fn database_definitions_follow_only_new_edits_and_survive_save() {
    let mut wb=Workbook::new();
    set(&mut wb,"A1","Label");
    set(&mut wb,"B2","12");
    wb.edit_lines(calc_engine::workbook::LineOp{sheet:0,rows:true,at:0,n:1,insert:true}).unwrap();
    assert!(wb.define_database("A2",ar("A2:B3"),true).is_err());
    wb.define_database("Orders",ar("A2:B3"),true).unwrap();
    assert!(wb.define_database("orders",ar("A2:B3"),false).is_err());
    assert!(wb.set_range_name("ORDERS",Some(ar("A2:B3"))).is_err());
    wb.edit_lines(calc_engine::workbook::LineOp{sheet:0,rows:true,at:0,n:1,insert:true}).unwrap();
    let bytes=ods::save(&wb);
    let read=|data:&[u8]|String::from_utf8(zip::Zip::open(data).unwrap().read("content.xml",1_000_000).unwrap().unwrap()).unwrap();
    assert!(read(&bytes).contains("$A$3:.$B$4"));
    wb.undo().unwrap();
    assert!(read(&ods::save(&wb)).contains("$A$2:.$B$3"));
    wb.undo().unwrap();
    assert!(!read(&ods::save(&wb)).contains("table:database-range"));
    wb.redo().unwrap();
    assert!(read(&ods::save(&wb)).contains("Orders"));
    let mut reopened=ods::load(&bytes).unwrap().wb;
    assert!(reopened.define_database("Orders",ar("A1:B4"),true).is_err());
    reopened.define_database("Lines",ar("A3:B4"),false).unwrap();
    let saved=ods::save_patched(&mut reopened,&ods::Original{package:bytes,sheets:1}).unwrap();
    assert_eq!(read(&saved).matches("<table:database-range ").count(),2);
}

#[test]
fn hiding_filter_buttons_keeps_rows_criteria_and_history() {
    let mut wb=Workbook::new();
    for (cell,value) in [("A1","Region"),("A2","North"),("A3","South")] {set(&mut wb,cell,value);}
    assert!(wb.set_filter_buttons(0,false).is_err());
    wb.set_grid_filter_criteria(0,1,vec![true,false],(0,0),Some(0),"North").unwrap();
    let visible=ods::save(&wb);
    wb.set_filter_buttons(0,false).unwrap();
    let hidden=ods::save(&wb);
    assert_ne!(hidden,visible);
    wb.undo().unwrap();
    assert_eq!(ods::save(&wb),visible);
    wb.redo().unwrap();
    let mut copy=ods::load(&hidden).unwrap().wb;
    assert_eq!(copy.set_filter_buttons(0,false).unwrap(),0);
    assert_eq!(copy.set_filter_buttons(0,true).unwrap(),1);
    let bytes=ods::save_patched(&mut copy,&ods::Original{package:hidden,sheets:1}).unwrap();
    let xml=String::from_utf8(zip::Zip::open(&bytes).unwrap().read("content.xml",1_000_000).unwrap().unwrap()).unwrap();
    assert!(xml.contains("table:display-filter-buttons=\"true\"") && xml.contains("table:visibility=\"filter\""));
}

#[test]
fn group_date_and_time_rules_require_calendar_and_clock_entries() {
    let mut wb=Workbook::new();
    wb.add_sheet("Other").unwrap();
    wb.set_validation(ar("A1:A1"),"cell-content-is-date() and cell-content-is-between(DATE(2024;2;27),DATE(2024;2;29))").unwrap();
    wb.set_validation(ar("A2:A2"),"cell-content-is-time() and cell-content-is-between(TIME(8;0;0),TIME(17;30;0))").unwrap();
    let bytes=ods::save(&wb);
    let zip=zip::Zip::open(&bytes).unwrap();
    let xml=String::from_utf8(zip.read("content.xml",1_000_000).unwrap().unwrap()).unwrap();
    let xml=xml.replace("<table:content-validation ","<table:content-validation table:base-cell-address=\"Sheet1.A1\" ");
    let mut w=ods::load(&package(&xml)).unwrap().wb;
    for v in ["2024-02-27","2024-02-29"] {w.set_group_input(&[0,1],0,0,v).unwrap();}
    for v in ["2024-02-30","2023-02-29","2024-02-28T00:00:00","45351"] {
        assert!(w.set_group_input(&[0,1],0,0,v).is_err());
    }
    for v in ["8:00","17:30:00"] {w.set_group_input(&[0,1],1,0,v).unwrap();}
    for v in ["8:1","8:00:00.5","08:60","24:00","0.5","17:30:01"] {
        assert!(w.set_group_input(&[0,1],1,0,v).is_err());
    }
}

#[test]
fn a_painted_cell_can_reuse_a_percentage_style_from_an_open_document() {
    let mut w=Workbook::new();
    set(&mut w,"A1","0.125");
    let base=r#"<number:percentage-style style:name="share"><number:number number:decimal-places="2"/><number:text>%</number:text></number:percentage-style><style:style style:name="hf_original" style:family="table-cell" style:data-style-name="share"/>"#;
    w.format_cells(ar("A1:A1"),&format!("0\0hf_original\n{base}")).unwrap();
    let bytes=ods::save(&w);
    let mut loaded=ods::load(&bytes).unwrap().wb;
    set(&mut loaded,"D3","0.55");
    set(&mut loaded,"E3","=D3+0.1");
    loaded.format_cells(ar("D3:E3"),"0,0\0hf_painted\n<style:style style:name=\"hf_painted\" style:family=\"table-cell\" style:data-style-name=\"share\"/>").unwrap();
    let saved=ods::save_patched(&mut loaded,&ods::Original{package:bytes,sheets:1}).unwrap();
    let xml=String::from_utf8(zip::Zip::open(&saved).unwrap().read("content.xml",1_000_000).unwrap().unwrap()).unwrap();
    assert_eq!(xml.matches("office:value-type=\"percentage\"").count(),3);
    let mut copy=ods::load(&saved).unwrap().wb;
    assert_eq!(show(&mut copy,"D3"),"55.00%");
}

#[test]
fn len_counts_utf16_units_for_supplementary_and_combining_text() {
    let mut wb=Workbook::new();
    set(&mut wb,"C1","=LEN(A1)");
    for (sample,expected) in [("𐐀","2"),("a𐐀b","4"),("e\u{301}","2"),("é","1"),("","0"),("🙂🙂","4")] {
        set(&mut wb,"A1",sample);
        assert_eq!(show(&wb,"C1"),expected);
        let mut copy=ods::load(&ods::save(&wb)).unwrap().wb;
        assert_eq!(show(&mut copy,"C1"),expected);
    }
}

#[test]
fn immediate_save_refreshes_supported_mismatches_and_preserves_excluded_caches() {
    let xml=sheet_xml(r#"<table:table-row>
      <table:table-cell table:formula="of:=LEN(&quot;𐐀&quot;)" office:value-type="float" office:value="1"><text:p>1</text:p></table:table-cell>
      <table:table-cell table:formula="of:=[.A1]+3" office:value-type="float" office:value="4"><text:p>4</text:p></table:table-cell>
      <table:table-cell table:formula="of:=UNSUPPORTEDX(2)" office:value-type="float" office:value="71"><text:p>71</text:p></table:table-cell>
      <table:table-cell table:formula="of:=[.C1]+1" office:value-type="float" office:value="72"><text:p>72</text:p></table:table-cell>
      <table:table-cell table:formula="of:=RAND()" office:value-type="float" office:value="0.625"><text:p>0.625</text:p></table:table-cell>
      <table:table-cell table:formula="of:=1/0" office:value-type="float" office:value="93"><text:p>93</text:p></table:table-cell>
    </table:table-row>"#);
    let original=ods::Original{package:package(&xml),sheets:1};
    let mut loaded=ods::load(&original.package).unwrap();
    assert_eq!(show(&loaded.wb,"A1"),"2");
    assert_eq!(show(&loaded.wb,"B1"),"5");
    assert_eq!(loaded.differing,3);
    assert_eq!(loaded.unsupported,3);
    let bytes=ods::save_patched(&mut loaded.wb,&original).unwrap();
    let out=String::from_utf8(zip::Zip::open(&bytes).unwrap().read("content.xml",100_000).unwrap().unwrap()).unwrap();
    for value in ["2","5","71","72","0.625","93"] {
        assert!(out.contains(&format!("office:value=\"{value}\"")),"{value} missing in {out}");
    }
    assert!(out.contains("of:=[.A1]+3") && out.contains("of:=UNSUPPORTEDX(2)"));
    let next=ods::load(&bytes).unwrap();
    assert_eq!(next.differing,1);
    assert_eq!(next.unsupported,3);
}

#[test]
fn search_and_find_use_original_utf16_positions() {
    let mut w=Workbook::new();
    set(&mut w,"A1","a𐐀b");
    for (expr,result) in [
        ("=FIND(\"b\";A1)","4"),("=SEARCH(\"B\";A1;4)","4"),
        ("=FIND(\"𐐀\";A1;2)","2"),("=FIND(\"𐐀\";A1;3)","#VALUE!"),
        ("=FIND(\"b\";A1;3)","4"),("=FIND(\"\";A1)","#VALUE!"),
        ("=SEARCH(\"\";\"\")","#VALUE!"),("=SEARCH(\"x\";\"İx\")","2"),
        ("=FIND(\"z\";\"e\u{301}z\")","3"),("=FIND(\"q\";\"🙂🙂q\")","5"),
    ] {
        set(&mut w,"B1",expr);
        assert_eq!(show(&w,"B1"),result,"{expr}");
    }
    set(&mut w,"B1","=FIND(\"b\";A1)");
    set(&mut w,"A1","𐐀𐐀b");
    assert_eq!(show(&w,"B1"),"5");
    w.undo().unwrap();
    assert_eq!(show(&w,"B1"),"4");
    assert_eq!(show(&ods::load(&ods::save(&w)).unwrap().wb,"B1"),"4");
}

#[test]
fn left_right_and_mid_index_utf16_without_emitting_broken_text() {
    let mut w=Workbook::new();
    set(&mut w,"A1","a𐐀b");
    for (expr,want) in [
        ("=LEFT(A1;3)","a𐐀"),("=RIGHT(A1;3)","𐐀b"),
        ("=MID(A1;2;2)","𐐀"),("=MID(A1;4;5)","b"),
        ("=LEFT(A1;2)","a�"),("=RIGHT(A1;2)","�b"),
        ("=LEN(MID(A1;3;1))","1"),("=MID(A1;99;2)",""),
        ("=LEFT(A1;0)",""),("=RIGHT(A1;1000)","a𐐀b"),
        ("=MID(\"e\u{301}Z\";2;1)","\u{301}"),("=MID(\"abc\";2;1e20)","bc"),
        ("=LEFT(A1;FIND(\"b\";A1)-1)","a𐐀")
    ] {
        set(&mut w,"B1",expr);
        assert_eq!(show(&w,"B1"),want,"{expr}");
    }
    let copy=ods::load(&ods::save(&w)).unwrap().wb;
    assert_eq!(show(&copy,"B1"),"a𐐀");
}

#[test]
fn replace_uses_the_same_positions_as_find_and_len() {
    let mut w=Workbook::new();
    set(&mut w,"A1","a𐐀b");
    for (expr,want) in [
        ("=REPLACE(A1;2;2;\"XY\")","aXYb"),
        ("=REPLACE(A1;FIND(\"b\";A1);1;\"!\")","a𐐀!"),
        ("=REPLACE(A1;2;LEN(\"𐐀\");\"🙂\")","a🙂b"),
        ("=REPLACE(A1;4;0;\"c\")","a𐐀cb"),
        ("=REPLACE(A1;3;0;\"\")","a𐐀b"),
        ("=REPLACE(A1;2;1;\"x\")","ax�b"),
        ("=REPLACE(A1;6;2;\"!\")","a𐐀b!"),
        ("=REPLACE(A1;2;1e20;\"X\")","aX")
    ] {
        set(&mut w,"B1",expr);
        assert_eq!(show(&w,"B1"),want,"{expr}");
    }
}

#[test]
fn descriptive_properties_and_profile_survive_creation_edit_and_clear() {
    use calc_engine::workbook::DocumentDescription;
    let mut w=Workbook::new();
    set(&mut w,"A1","=2+5");
    let details=DocumentDescription {
        title:"Q1 <sales> & costs".into(),subject:"Actuals".into(),
        comments:"First line\nSecond line".into(),keywords:"Sales\nMarch".into(),
    };
    let empty=ods::save(&w);
    w.set_description(details.clone()).unwrap();
    assert_eq!(w.set_description(details.clone()).unwrap(),0);
    w.undo().unwrap();
    assert_eq!(ods::save(&w),empty);
    w.redo().unwrap();
    w.set_openoffice_417(true);
    let original=ods::Original{package:ods::save(&w),sheets:1};
    let mut loaded=ods::load(&original.package).unwrap().wb;
    assert!(loaded.description.as_ref()==Some(&details));
    assert!(loaded.openoffice_417);
    assert!(loaded.set_description(DocumentDescription{title:"bad\nline".into(),..details.clone()}).is_err());
    loaded.set_description(DocumentDescription::default()).unwrap();
    let saved=ods::save_patched(&mut loaded,&original).unwrap();
    let copy=ods::load(&saved).unwrap().wb;
    assert!(copy.description==Some(DocumentDescription::default()));
    assert!(copy.openoffice_417);
    assert_eq!(show(&copy,"A1"),"7");
}

#[test]
fn document_properties_preserve_unrelated_fields_and_decline_ambiguous_metadata() {
    use calc_engine::workbook::DocumentDescription;
    let base=sheet_xml("<table:table-row><table:table-cell/></table:table-row>");
    for (title,can_edit) in [("<dc:title>Old</dc:title>",true),
        ("<dc:title>First</dc:title><dc:title>Second</dc:title>",false),
        ("<dc:title><text:span>Rich</text:span></dc:title>",false)] {
        let extra="<meta:user-defined meta:name=\"Colour\">blue</meta:user-defined><dc:creator>Owner</dc:creator>";
        let raw=format!("<office:document-meta><office:meta>{extra}{title}</office:meta></office:document-meta>");
        let original=ods::Original{package:zip::write(&[("content.xml",base.as_bytes(),true),("meta.xml",raw.as_bytes(),true)]),sheets:1};
        let mut copy=ods::load(&original.package).unwrap().wb;
        let result=copy.set_description(DocumentDescription{title:"New".into(),..Default::default()});
        assert_eq!(result.is_ok(),can_edit);
        let saved=ods::save_patched(&mut copy,&original).unwrap();
        let meta=String::from_utf8(zip::Zip::open(&saved).unwrap().read("meta.xml",100000).unwrap().unwrap()).unwrap();
        assert!(meta.contains(extra));
        if can_edit {assert!(meta.contains(">New</dc:title>"));} else {assert_eq!(raw,meta);}
    }
}

#[test]
fn result_diagnostics_keep_original_totals_and_leave_history_untouched() {
    let formula=r#"<table:table-cell table:formula="of:=1+1" office:value-type="float" office:value="99"/>"#;
    let xml=sheet_xml(&format!("<table:table-row>{}</table:table-row>",formula.repeat(240)));
    let mut load=ods::load(&package(&xml)).unwrap();
    assert_eq!((load.compared,load.differing),(240,240));
    assert!(load.wb.undo().is_none());
    set(&mut load.wb,"A1","11");
    load.wb.undo().unwrap();
    assert_eq!(show(&load.wb,"A1"),"2");
}

#[test]
fn last_format_is_available_only_on_the_current_history_branch() {
    let mut w=Workbook::new();
    let style="0\0hf_bold\n<style:style style:name=\"hf_bold\" style:family=\"table-cell\"/>";
    assert_eq!(w.latest_cell_format(),None);
    w.format_cells(ar("A1:A1"),style).unwrap();
    assert_eq!(w.latest_cell_format(),Some("hf_bold"));
    set(&mut w,"B1","12");
    assert_eq!(w.latest_cell_format(),None);
    w.undo().unwrap();
    assert_eq!(w.latest_cell_format(),Some("hf_bold"));
    w.redo().unwrap();
    assert_eq!(w.latest_cell_format(),None);
    w.undo().unwrap();
    w.undo().unwrap();
    assert_eq!(w.latest_cell_format(),None);
    set(&mut w,"C1","1");
    assert!(w.redo().is_none());
    assert_eq!(w.latest_cell_format(),None);
}

#[test]
fn passwordless_structure_protection_roundtrips_without_locking_cells() {
    let mut wb=Workbook::new();
    set(&mut wb,"A1","3");
    set(&mut wb,"B1","=A1*2");
    assert_eq!(wb.set_structure_protection(true).unwrap(),1);
    assert_eq!(wb.set_structure_protection(true).unwrap(),0);
    assert!(wb.rename_sheet(0,"Changed").is_err());
    assert!(wb.append_blank_sheets(1,"").is_err());
    assert!(wb.set_tab_color(0,Some(42)).is_err());
    assert!(wb.set_tab_hidden(0,true).is_err());
    wb.undo().unwrap();
    assert!(!wb.structure_protected);
    wb.redo().unwrap();
    set(&mut wb,"A1","6");
    assert_eq!(show(&wb,"B1"),"12");
    let original=ods::Original {package:ods::save(&wb),sheets:1};
    let mut book=ods::load(&original.package).unwrap().wb;
    assert!(book.structure_protected);
    book.set_structure_protection(false).unwrap();
    let bytes=ods::save_patched(&mut book,&original).unwrap();
    let mut restored=ods::load(&bytes).unwrap().wb;
    assert!(!restored.structure_protected);
    restored.rename_sheet(0,"Changed").unwrap();
    restored.set_structure_protection(true).unwrap();
    let exported=ods::save_patched(&mut restored,&ods::Original{package:bytes,sheets:1}).unwrap();
    assert!(ods::load(&exported).unwrap().wb.structure_protected);
}

#[test]
fn sheet_structure_with_existing_key_is_left_to_the_original_application() {
    let src=ods::save(&Workbook::new());
    let zip=zip::Zip::open(&src).unwrap();
    let text=String::from_utf8(zip.read("content.xml",1_000_000).unwrap().unwrap()).unwrap();
    let text=text.replace("<office:spreadsheet>",r#"<office:spreadsheet table:structure-protected="true" table:protection-key="existing">"#);
    let bytes=zip::write(&[("mimetype",b"application/vnd.oasis.opendocument.spreadsheet",true),("content.xml",text.as_bytes(),false)]);
    let mut loaded=ods::load(&bytes).unwrap().wb;
    assert!(loaded.set_structure_protection(false).is_err());
    assert!(loaded.structure_protected);
    assert!(loaded.append_blank_sheets(1,"").is_err());
}

#[test]
fn sheet_protection_and_structure_history_are_independent() {
    let mut wb=Workbook::new();
    wb.add_sheet("Other").unwrap();
    set(&mut wb,"A1","10");
    set(&mut wb,"B1","=A1*2");
    assert_eq!(wb.set_sheet_protection(0,true).unwrap(),1);
    assert_eq!(wb.set_sheet_protection(0,true).unwrap(),0);
    assert!(!wb.structure_protected);
    assert!(!wb.sheets[1].protected);
    wb.undo().unwrap();
    assert!(!wb.sheets[0].protected);
    wb.redo().unwrap();
    let original=ods::Original{package:ods::save(&wb),sheets:2};
    let mut copy=ods::load(&original.package).unwrap().wb;
    assert!(copy.sheets[0].protected);
    copy.set_sheet_protection(0,false).unwrap();
    set(&mut copy,"A1","15");
    copy.set_sheet_protection(1,true).unwrap();
    let saved=ods::save_patched(&mut copy,&original).unwrap();
    let restored=ods::load(&saved).unwrap().wb;
    assert!(!restored.sheets[0].protected && restored.sheets[1].protected);
    assert_eq!(show(&restored,"B1"),"30");
    copy.sheets[1].protection_key=Some("existing".into());
    assert!(copy.set_sheet_protection(1,false).is_err());
    assert!(copy.sheets[1].protected);
}

#[test]
fn unlocked_format_follows_protection_history_and_survives_reopen() {
    let mut w=Workbook::new();
    set(&mut w,"A1","2");
    set(&mut w,"B1","=A1*2");
    let style="0,0\0hf_editable\n<style:style style:name=\"hf_editable\" style:family=\"table-cell\"><style:table-cell-properties style:cell-protect=\"none\"/></style:style>";
    w.format_cells(ar("A1:A2"),style).unwrap();
    w.set_sheet_protection(0,true).unwrap();
    set(&mut w,"A1","4");
    assert_eq!(show(&w,"B1"),"8");
    set(&mut w,"A2","5");
    let mut opened=ods::load(&ods::save(&w)).unwrap().wb;
    set(&mut opened,"A1","8");
    assert_eq!(show(&opened,"B1"),"16");
    w.undo().unwrap();
    w.undo().unwrap();
    w.undo().unwrap();
    assert!(!w.sheets[0].protected);
    w.redo().unwrap();
    set(&mut w,"A2","9");
    assert_eq!(show(&w,"A2"),"9");
}

#[test]
fn revision_identifies_undo_redo_branches_and_truncated_history() {
    let mut w = Workbook::new();
    let empty = w.revision();
    set(&mut w,"A1","2");
    let saved = w.revision();
    assert_ne!(saved, empty);
    w.undo().unwrap();
    assert_eq!(w.revision(),empty);
    w.redo().unwrap();
    assert_eq!(w.revision(),saved);
    w.undo().unwrap();
    set(&mut w,"B1","4");
    assert_ne!(w.revision(),saved);
    for i in 1..=1024 {
        let before=w.revision();
        set(&mut w,"A1",&i.to_string());
        assert_ne!(w.revision(),before);
    }
    let tip=w.revision();
    let depth=w.history().0;
    assert!(depth<1024);
    for _ in 0..depth {w.undo().unwrap();}
    assert_ne!(w.revision(),empty);
    for _ in 0..depth {w.redo().unwrap();}
    assert_eq!(w.revision(),tip);
    w.set_structure_protection(true).unwrap();
    assert_ne!(w.revision(),tip);
}
