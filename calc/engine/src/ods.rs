// OpenDocument Spreadsheet (.ods) reading and writing.
use crate::eval::{result_fmt, Ctx};
use crate::formula::{self, CRef, Expr, MAX_COL, MAX_ROW};
use crate::value::{self, Fmt, Value};
use crate::workbook::Snap;
use crate::workbook::{areas_overlap, Area, Cell, ChartChanges, ChartKind, ChartOptions, ChartScale, ChartSeries, ChartSeriesLayout, ChartSeriesRange, CriteriaPattern, FCell, FilterClause, FilterCriteria, FilterJoin, FilterOperator, FilterOutput, GridFilter, ImportedFilter, IterationSettings, LineOp, NativeArray, PivotPageEdit, RowOutline, SubtotalSettings, ValidationAlert, ValidationRule, Workbook, MAX_NATIVE_ARRAY_CELLS};
use crate::xml::{self, Ev, Reader};
use crate::zip;
use std::borrow::Cow;
use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};

pub(crate) const MAX_XML: usize = 384 << 20;
const MAX_CELLS: usize = 5_000_000;
const TEMPLATE_MIME: &str = "application/vnd.oasis.opendocument.spreadsheet-template";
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
    matrix: Option<(u32, u32)>,
    displayed_number_error: Option<u16>,
    data: Data,
}

struct Pending {
    sheet: u16,
    row: u32,
    col: u32,
    matrix: Option<(u32, u32)>,
    body: String,
    odf: bool,
    fmt: Fmt,
    cached: Option<Value>,
}

// ODF user-defined document metadata records an explicit choice across saves.
const PROFILE_NAME: &str = "HartOffice.CalculationProfile";

fn read_profile(meta: &str) -> Result<(bool, Option<std::ops::Range<usize>>), String> {
    let mut rd = Reader::new(meta);
    let mut detected = false;
    while let Some(event) = rd.next()? {
        let Ev::Start { name, attrs, empty } = event else { continue };
        let property = name == "meta:user-defined"
            && xml::attr(attrs, "meta:name").as_deref() == Some(PROFILE_NAME);
        if !property && name != "meta:generator" { continue; }
        let start = rd.pos();
        let tag = meta[..start].rfind('<').ok_or("Invalid document metadata.")?;
        if !empty { rd.skip()?; }
        let value = element_body(meta, start, rd.pos(), empty).trim();
        if property {
            return Ok((value == "OpenOffice/4.1.17", Some(tag..rd.pos())));
        }
        detected = value.starts_with("OpenOffice/4.1.17$") || value == "OpenOffice/4.1.17";
    }
    Ok((detected, None))
}

fn profile_property(enabled: bool) -> String {
    let value = if enabled { "OpenOffice/4.1.17" } else { "HartOffice" };
    format!(r#"<meta:user-defined xmlns:meta="urn:oasis:names:tc:opendocument:xmlns:meta:1.0" meta:name="{PROFILE_NAME}" meta:value-type="string">{value}</meta:user-defined>"#)
}

use crate::workbook::DocumentDescription;

fn description_xml(fields:&DocumentDescription) -> String {
    let mut xml=String::new();
    let mut add=|tag:&str,value:&str| {
        if value.is_empty() {return;}
        let ns=if tag.starts_with("dc:") {r#"xmlns:dc="http://purl.org/dc/elements/1.1/""#}
            else {r#"xmlns:meta="urn:oasis:names:tc:opendocument:xmlns:meta:1.0""#};
        xml.push_str(&format!("<{tag} {ns}>"));
        xml::escape(value,&mut xml);
        xml.push_str(&format!("</{tag}>"));
    };
    add("dc:title",&fields.title);
    add("dc:subject",&fields.subject);
    add("dc:description",&fields.comments);
    for keyword in fields.keywords.lines() {add("meta:keyword",keyword);}
    xml
}

// Locate only direct children of office:meta. A nested extension can use
// the same tag names and must remain byte-for-byte intact.
fn document_description(source:&str, replace:Option<&DocumentDescription>)
    -> Result<(DocumentDescription,String),String>
{
    let source=source.trim_start_matches('\u{feff}');
    let invalid="This metadata layout cannot be edited safely.";
    let mut rd=Reader::new(source);
    let mut fields=DocumentDescription::default();
    let mut seen=std::collections::HashSet::new();
    let mut output=String::new();
    let mut copied=0;
    let mut inside=false;
    let mut found=false;
    while let Some(event)=rd.next()? {
        match event {
            Ev::Start {name:"office:document-meta",..} if !inside=>{},
            Ev::Start {name:"office:meta",attrs,empty}=>{
                if found {return Err(invalid.into());}
                found=true;
                inside=!empty;
                if empty {
                    if let Some(data)=replace {
                        let start=source[..rd.pos()].rfind('<').ok_or(invalid)?;
                        output.push_str(&source[..start]);
                        start_tag("office:meta",attrs,&|_|false,&mut output);
                        output.push('>');
                        output.push_str(&description_xml(data));
                        output.push_str("</office:meta>");
                        copied=rd.pos();
                    }
                }
            }
            Ev::Start {name,attrs,empty}=>{
                let body=rd.pos();
                if !empty {rd.skip()?;}
                if !inside {continue;}
                if !matches!(name,"dc:title"|"dc:subject"|"dc:description"|"meta:keyword") {
                    if matches!(name.rsplit(':').next(),Some("title"|"subject"|"description"|"keyword")) {
                        return Err(invalid.into());
                    }
                    continue;
                }
                if xml::attrs(attrs).any(|(k,_)|!k.starts_with("xmlns:")) ||
                    (name!="meta:keyword" && !seen.insert(name)) {return Err(invalid.into());}
                let raw=element_body(source,body,rd.pos(),empty);
                if raw.contains('<') || raw.len()>50000 {return Err(invalid.into());}
                let text=xml::unescape(raw).into_owned();
                match name {
                    "dc:title"=>fields.title=text,
                    "dc:subject"=>fields.subject=text,
                    "dc:description"=>fields.comments=text,
                    _=>{
                        if text.is_empty() || text.contains(['\r','\n']) || fields.keywords.len()>32768 {return Err(invalid.into());}
                        if !fields.keywords.is_empty() {fields.keywords.push('\n');}
                        fields.keywords.push_str(&text);
                    }
                }
                if replace.is_some() {
                    let start=source[..body].rfind('<').ok_or(invalid)?;
                    output.push_str(&source[copied..start]);
                    copied=rd.pos();
                }
            }
            Ev::End{name:"office:meta"} if inside=>{
                inside=false;
                if let Some(data)=replace {
                    let end=source[..rd.pos()].rfind("</").ok_or(invalid)?;
                    output.push_str(&source[copied..end]);
                    output.push_str(&description_xml(data));
                    copied=end;
                }
            }
            _=>{}
        }
    }
    if !found || inside || !fields.valid() {return Err(invalid.into());}
    if replace.is_some() {output.push_str(&source[copied..]);}
    Ok((fields,output))
}

fn new_metadata(enabled:bool,fields:Option<&DocumentDescription>)->String {
    let details=fields.map(description_xml).unwrap_or_default();
    let property = if enabled { profile_property(true) } else { String::new() };
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<office:document-meta{}><office:meta>\
         <meta:generator>openoffice-web calc slice/0.1</meta:generator>{property}{details}</office:meta></office:document-meta>",
        NAMESPACES
    )
}

fn saved_metadata(bytes: Vec<u8>, enabled: bool) -> Result<Vec<u8>, String> {
    let Ok(raw) = std::str::from_utf8(&bytes) else {
        return if enabled { Err("Cannot update non-UTF-8 document metadata.".into()) } else { Ok(bytes) };
    };
    let xml = raw.trim_start_matches('\u{feff}');
    let (was_enabled, range) = match read_profile(xml) {
        Ok(value) => value,
        Err(_) if !enabled => return Ok(bytes),
        Err(e) => return Err(e),
    };
    if enabled == was_enabled { return Ok(bytes); }
    let property = profile_property(enabled);
    let mut updated = xml.to_string();
    if let Some(range) = range {
        updated.replace_range(range, &property);
    } else if let Some(end) = xml.rfind("</office:meta>") {
        updated.insert_str(end, &property);
    } else if let Some(start) = xml.find("<office:meta/>") {
        updated.replace_range(start..start + "<office:meta/>".len(), &format!("<office:meta>{property}</office:meta>"));
    } else {
        return Err("Cannot save a calculation setting in this metadata document.".into());
    }
    Ok(updated.into_bytes())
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
    let styles = if text.contains("table:protected") || text.contains("table:style-name") {
        pkg.read("styles.xml",MAX_XML)?.unwrap_or_default()
    } else {Vec::new()};
    let metadata=pkg.read("meta.xml",MAX_XML)?;
    let profile = metadata.as_deref()
        .and_then(|bytes| std::str::from_utf8(bytes).ok())
        .and_then(|text| read_profile(text.trim_start_matches('\u{feff}')).ok())
        .is_some_and(|(enabled, _)| enabled);
    let mut loaded = parse_content(text,std::str::from_utf8(&styles).unwrap_or(""),profile)?;
    if let Some(bytes)=metadata {
        loaded.wb.description=std::str::from_utf8(&bytes).ok()
            .and_then(|doc|document_description(doc,None).ok()).map(|parsed|parsed.0);
    }
    if let Some(settings) = pkg.read("settings.xml", MAX_XML)? {
        if let Ok(raw) = std::str::from_utf8(&settings) {
            if let Ok(display) = display_settings(raw.trim_start_matches('\u{feff}')) {
                loaded.wb.loaded_automatic = display.automatic;
                loaded.wb.automatic_calculation = display.automatic;
                loaded.wb.display_options = display.values;
                loaded.wb.grid_color = display.grid_color;
                loaded.wb.loaded_grid_color = display.grid_color;
                loaded.wb.sheet_tabs = display.sheet_tabs;
                loaded.wb.loaded_sheet_tabs = display.sheet_tabs;
            }
        }
    }
    if text.contains("<table:tracked-changes") {
        loaded.wb.can_record_values=false;
        load_tracked_edits(text, &mut loaded.wb)?;
    }
    Ok(loaded)
}

// Check the formula origin against the numeric address of its history record.
fn review_origin(wb:&Workbook,address:&str,at:(u16,u32,u32))->bool {
    let Some((name,cell))=address.rsplit_once('.') else {return false};
    let name=name.trim_start_matches('$');
    let name=name.strip_prefix('\'').and_then(|s|s.strip_suffix('\'')).map_or_else(
        ||name.to_owned(),|s|s.replace("''","'"));
    let Some((col,row,_))=formula::parse_cell(cell) else {return false};
    wb.sheet_index(&name)==Some(at.0) && (row,col)==(at.1,at.2)
}

// Review scalar values, formulas and unambiguous chronological chains.
// Protected histories and structural dependencies stay in the source XML.
fn load_tracked_edits(xml_text:&str,wb:&mut Workbook)->Result<(),String> {
    let mut reader=Reader::new(xml_text);
    let mut found=false;
    let mut ids=std::collections::HashSet::new();
    let mut latest=HashMap::new();
    let mut records: Vec<crate::workbook::TrackedEdit> = Vec::new();
    while let Some(event)=reader.next()? {
        match event {
            Ev::Start{name:"table:tracked-changes",attrs,empty}=>{
                if found || xml::attr(attrs,"table:protection-key").is_some(){return Ok(());}
                found=true;
                if empty {break;}
            }
            Ev::End{name:"table:tracked-changes"}=>break,
            Ev::Start{name:"table:cell-content-change",attrs,empty:false} if found=>{
                let Some(id)=xml::attr(attrs,"table:id") else {return Ok(())};
                if !ids.insert(id.to_string()) || records.len()>=10000 {return Ok(());}
                if !matches!(xml::attr(attrs,"table:acceptance-state").as_deref(),None|Some("pending")) {
                    reader.skip()?;
                    continue;
                }
                let mut author=String::new();
                let mut date=String::new();
                let mut comment=None;
                let mut at=None;
                let mut previous=Snap::Empty;
                let mut value_seen=false;
                let mut link = None;
                let mut saw_previous = false;
                while let Some(part)=reader.next()? {
                    match part {
                        Ev::End{name:"table:cell-content-change"}=>break,
                        Ev::Start{name:"table:cell-address",attrs,..}=>{
                            let pos=|key|xml::attr(attrs,key).and_then(|s|s.parse::<u32>().ok());
                            let (Some(sheet),Some(row),Some(col))=(pos("table:table"),pos("table:row"),pos("table:column")) else{return Ok(())};
                            if at.is_some() || sheet as usize>=wb.sheets.len() || row>=MAX_ROW || col>=MAX_COL {return Ok(());}
                            at=Some((sheet as u16,row,col));
                        }
                        Ev::Start{name:"office:change-info",empty,..}=>{
                            if comment.is_some(){return Ok(());}
                            // Only text paragraphs form the comment. Keep the main
                            // cursor in place to read the author and date separately.
                            comment=Some(if empty {String::new()} else {
                                read_cell_text(&mut Reader::new(&xml_text[reader.pos()..]))?
                            });
                        }
                        Ev::Start{name:name @ ("dc:creator"|"dc:date"),empty:false,..}=>{
                            let value=match reader.next()? {Some(Ev::Text(text))=>xml::unescape(text).to_string(),_=>String::new()};
                            if name=="dc:creator"{author=value;}else{date=value;}
                        }
                        Ev::Start{name:"table:previous",attrs,..}=>{
                            if saw_previous { return Ok(()); }
                            saw_previous = true;
                            link = xml::attr(attrs,"table:id").map(|v| v.into_owned());
                        }
                        Ev::Start{name:"table:change-track-table-cell",attrs,empty}=>{
                            if value_seen || xml::attr(attrs,"table:number-matrix-columns-spanned").is_some()
                                || xml::attr(attrs,"table:number-matrix-rows-spanned").is_some() {return Ok(());}
                            value_seen=true;
                            let mut cell=CellAttrs::default();
                            for (k,v) in xml::attrs(attrs) {
                                match k {
                                    "table:formula"=>cell.formula=Some(v),
                                    "office:value-type"=>cell.kind=Some(v),
                                    "office:value"=>cell.value=Some(v),
                                    "office:date-value"=>cell.date=Some(v),
                                    "office:time-value"=>cell.time=Some(v),
                                    "office:boolean-value"=>cell.boolean=Some(v),
                                    "office:string-value"=>cell.string=Some(v),
                                    _=>{}
                                }
                            }
                            if !matches!(cell.kind,None|Some("float"|"percentage"|"currency"|"boolean"|"string"|"time"|"date")) {return Ok(());}
                            let text=if empty {String::new()} else {read_cell_text(&mut reader)?};
                            previous=match build(&cell,text,wb.null_date) {
                                Ok(Some(Data::Value(v)))=>Snap::Value(v),
                                Ok(None)=>Snap::Empty,
                                Ok(Some(Data::Formula{body,odf,fmt,..}))=>{
                                    let (Some(coord),Some(address))=(at,xml::attr(attrs,"table:cell-address")) else {return Ok(())};
                                    if !odf || !review_origin(wb,&address,coord) {return Ok(());}
                                    let Ok(expr)=wb.compile(&body,true) else {return Ok(())};
                                    if !Workbook::review_formula_supported(&expr) {return Ok(());}
                                    Snap::Formula{expr,src:None,fmt}
                                }
                                Err(_)=>return Ok(()),
                            };
                        }
                        Ev::Start{name,..} if name.starts_with("table:")=>return Ok(()),
                        _=>{}
                    }
                }
                let Some((sheet,row,col))=at else{return Ok(())};
                if !value_seen || !saw_previous { return Ok(()); }
                let preceding = latest.insert((sheet,row,col),records.len());
                match (preceding, link) {
                    (None, None) => {}
                    (Some(i), Some(ref parent)) if records[i].id == *parent => {
                        let next = records.len();
                        records[i].following = Some(next);
                        records[i].original = wb.review_text(sheet,&previous,false);
                        records[i].original_cell = previous.clone();
                    }
                    _ => return Ok(()),
                }
                records.push(crate::workbook::TrackedEdit {preceding,following:None,id:id.into_owned(),sheet,row,col,author,date,previous,
                    previous_result:None,
                    comment,comment_edit:None,
                    appended:false,original_cell:wb.snapshot(sheet,row,col),
                    original:wb.input_text(sheet,row,col),accepted:None});
            }
            Ev::Start{name,..} if found && name.starts_with("table:")=>return Ok(()),
            _=>{}
        }
    }
    // Include resolved records when allocating the next ID.
    wb.last_change_id=ids.iter().filter_map(|id|id.strip_prefix("ct")?.parse::<u32>().ok()).max().unwrap_or(0);
    wb.tracked_edits=records;
    wb.can_record_values=found;
    Ok(())
}

fn append_review_step(wb:&Workbook,edit:&crate::workbook::TrackedEdit,out:&mut String)->Result<(),String>{
    out.push_str("<table:cell-content-change");
    attr("table:id",&edit.id,out);
    if let Some(accepted)=edit.accepted {
        attr("table:acceptance-state",if accepted {"accepted"} else {"rejected"},out);
    }
    out.push_str("><table:cell-address");
    attr("table:column",&edit.col.to_string(),out);
    attr("table:row",&edit.row.to_string(),out);
    attr("table:table",&edit.sheet.to_string(),out);
    out.push_str("/><office:change-info xmlns:dc=\"http://purl.org/dc/elements/1.1/\"><dc:creator>");
    xml::escape(&edit.author,out);
    out.push_str("</dc:creator><dc:date>");
    xml::escape(&edit.date,out);
    out.push_str("</dc:date>");
    if let Some(text)=edit.comment_edit.as_ref().filter(|t|!t.is_empty()) {write_text(text,out);}
    out.push_str("</office:change-info><table:previous");
    if let Some(i)=edit.preceding {
        let parent=wb.tracked_edits.get(i).ok_or("Missing earlier change.")?;
        attr("table:id",&parent.id,out);
    }
    out.push_str("><table:change-track-table-cell");
    match &edit.previous {
        Snap::Empty=>out.push_str("/>"),
        Snap::Formula{expr,src:None,fmt}=>{
            let cached=edit.previous_result.as_ref().ok_or("No result for the previous formula.")?;
            let name=&wb.sheets.get(edit.sheet as usize).ok_or("Missing formula worksheet.")?.name;
            let mut body=String::new();
            formula::print(expr,true,&|i|wb.sheets.get(i as usize).map(|s|s.name.clone()).unwrap_or_default(),&mut body);
            attr("xmlns:of","urn:oasis:names:tc:opendocument:xmlns:of:1.2",out);
            attr("table:cell-address",&format!("'{}'.{}{}",name.replace('\'',"''"),formula::col_name(edit.col),edit.row+1),out);
            attr("table:formula",&format!("of:={body}"),out);
            write_value(cached,*fmt,wb.null_date,false,out);
            out.push_str("</table:change-track-table-cell>");
        }
        Snap::Formula{..}=>return Err("Cannot save an unreadable formula in change history.".into()),
        Snap::Value(cell)=>{
            match cell {
                Cell::Num(n,fmt)=>write_value(&Value::Num(*n),*fmt,wb.null_date,false,out),
                Cell::Text(s)=>write_value(&Value::Text(s.clone()),Fmt::General,wb.null_date,false,out),
                Cell::Formula(_)=>return Err("Cannot save a formula as the previous value.".into()),
            }
            out.push_str("</table:change-track-table-cell>");
        }
    }
    out.push_str("</table:previous></table:cell-content-change>");
    Ok(())
}

fn save_review(xml:String, wb:&Workbook)->Result<String,String>{
    check_pending_values(wb)?;
    let decisions:HashMap<_,_>=wb.tracked_edits.iter().filter(|e|!e.appended).filter_map(|e|e.accepted.map(|a|(e.id.as_str(),a))).collect();
    let mut added=wb.tracked_edits.iter().filter(|e|e.appended).peekable();
    let mut comments:HashMap<_,_>=wb.tracked_edits.iter().filter(|e|!e.appended)
        .filter_map(|e|e.comment_edit.as_deref().map(|t|(e.id.as_str(),t))).collect();
    if decisions.is_empty() && comments.is_empty() && added.peek().is_none(){return Ok(xml);}
    let mut comment=None;
    let existing=xml.contains("<table:tracked-changes");
    let mut output=String::new();
    let mut reader=Reader::new(&xml);
    let mut copied=0;
    let mut updated=0;
    loop {
        let pos=reader.pos();
        match reader.next()? {
            Some(Ev::Start{name:"office:spreadsheet",empty:false,..}) if !existing=>{
                copied=reader.pos();
                output.push_str(&xml[..copied]);
                output.push_str("<table:tracked-changes>");
                for edit in added.by_ref() {append_review_step(wb,edit,&mut output)?;}
                output.push_str("</table:tracked-changes>");
                break;
            }
            Some(Ev::Start{name:"table:tracked-changes",attrs,empty:true})=>{
                output.push_str(&xml[..pos]);
                start_tag("table:tracked-changes",attrs,&|_|false,&mut output);
                output.push('>');
                for edit in added.by_ref() {append_review_step(wb,edit,&mut output)?;}
                output.push_str("</table:tracked-changes>");
                copied=reader.pos();
                break;
            }
            Some(Ev::Start{name:"table:cell-content-change",attrs,empty:false})=>{
                let id=xml::attr(attrs,"table:id").unwrap_or_default();
                comment=comments.remove(id.as_ref());
                if let Some(&accept)=decisions.get(id.as_ref()) {
                    output.push_str(&xml[copied..pos]);
                    start_tag("table:cell-content-change",attrs,&|k|k=="table:acceptance-state",&mut output);
                    attr("table:acceptance-state",if accept {"accepted"} else {"rejected"},&mut output);
                    output.push('>');
                    copied=reader.pos();
                    updated+=1;
                }
            }
            Some(Ev::Start{name:"office:change-info",attrs,empty}) if comment.is_some()=>{
                let value=comment.take().unwrap();
                if empty {
                    output.push_str(&xml[copied..pos]);
                    start_tag("office:change-info",attrs,&|_|false,&mut output);
                    output.push('>');
                    if !value.is_empty(){write_text(value,&mut output);}
                    output.push_str("</office:change-info>");
                    copied=reader.pos();
                } else {
                    // Preserve creator, timestamp and unrelated metadata verbatim.
                    loop {
                        let at=reader.pos();
                        match reader.next()? {
                            Some(Ev::Start{name:"text:p"|"text:h",empty,..})=>{
                                output.push_str(&xml[copied..at]);
                                if !empty {reader.skip()?;}
                                copied=reader.pos();
                            }
                            Some(Ev::Start{empty:false,..})=>reader.skip()?,
                            Some(Ev::End{name:"office:change-info"})=>{
                                output.push_str(&xml[copied..at]);
                                if !value.is_empty(){write_text(value,&mut output);}
                                copied=at;
                                break;
                            }
                            None=>return Err("Incomplete change details.".into()),
                            _=>{}
                        }
                    }
                }
            }
            Some(Ev::End{name:"table:cell-content-change"}) if comment.is_some()=>{
                return Err("Missing change details.".into());
            }
            Some(Ev::End{name:"table:tracked-changes"})=>{
                output.push_str(&xml[copied..pos]);
                for edit in added.by_ref() {append_review_step(wb,edit,&mut output)?;}
                copied=pos;
                break;
            }
            None=>break,
            _=>{}
        }
    }
    if updated!=decisions.len() || added.peek().is_some() || !comments.is_empty(){return Err("Cannot match the tracked changes to their source records.".into());}
    output.push_str(&xml[copied..]);
    Ok(output)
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
    let (sign,body)=s.strip_prefix('-').map_or((1.0,s),|body|(-1.0,body));
    let mut rest = body.strip_prefix("PT")?;
    let mut secs = 0.0;
    for (unit, scale) in [('H', 3600.0), ('M', 60.0), ('S', 1.0)] {
        if let Some(i) = rest.find(unit) {
            secs += rest[..i].parse::<f64>().ok()? * scale;
            rest = &rest[i + 1..];
        }
    }
    if rest.is_empty() && secs.is_finite() {
        Some(sign * secs / 86400.0)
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
        } else if let Some(b) = f.strip_prefix("of:").or_else(|| f.strip_prefix("oooc:"))
            .filter(|body| value::err_from_string(body).is_some())
        {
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
    read_cell_body(rd).map(|(text,_)|text)
}

fn read_cell_body<'a>(rd: &mut Reader<'a>) -> Result<(String,Option<&'a str>), String> {
    let mut note=None;
    let mut depth = 1;
    let mut text = String::new();
    let mut paragraphs = 0;
    loop {
        match rd.next()?.ok_or("The document ends inside a cell.")? {
            Ev::Start { name, attrs, empty } => match name {
                "office:annotation" if depth==1 => {
                    let start = rd.pos() - name.len() - attrs.len() - if empty {3} else {2};
                    if !empty { rd.skip()?; }
                    if note.is_none() { note = Some(rd.since(start)); }
                }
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
                    return Ok((text,note));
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

// Resolve ODF table-cell protection without expanding repeated rows. Missing
// styles, cycles and ambiguous declarations remain locked.
#[derive(Default)]
struct InputStyles {
    rules: HashMap<String,(String,Option<bool>)>,
    columns: Vec<bool>,
}

impl InputStyles {
    fn read(&mut self, source:&str) -> Result<(),String> {
        let mut rd=Reader::new(source);
        while let Some(ev)=rd.next()? {
            match ev {
                Ev::Start {name:"office:body",..} => break,
                Ev::Start {name:"style:style",attrs,empty}
                    if xml::attr(attrs,"style:family").as_deref()==Some("table-cell") => {
                    let Some(name)=xml::attr(attrs,"style:name") else {continue};
                    let parent=xml::attr(attrs,"style:parent-style-name").unwrap_or_default().into_owned();
                    let mut unlocked=None;
                    if !empty {
                        while let Some(part)=rd.next()? {
                            match part {
                                Ev::End { name:"style:style" } => break,
                                Ev::Start { name,attrs,empty } => {
                                    if name=="style:table-cell-properties" {
                                        if let Some(value)=xml::attr(attrs,"style:cell-protect") {
                                            unlocked=Some(unlocked.is_none() && value=="none");
                                        }
                                    }
                                    if !empty {rd.skip()?;}
                                }
                                _=>{}
                            }
                        }
                    }
                    let entry=if self.rules.contains_key(name.as_ref()) {(String::new(),Some(false))}
                        else {(parent,unlocked)};
                    self.rules.insert(name.into_owned(),entry);
                }
                _=>{}
            }
        }
        Ok(())
    }

    fn permits(&self,name:&str)->bool {
        let mut rule=self.rules.get(name);
        for _ in 0..32 {
            let Some((parent,allowed))=rule else {return false};
            if let Some(value)=allowed {return *value;}
            if parent.is_empty(){return false;}
            rule=self.rules.get(parent);
        }
        false
    }
}

fn read_row(rd: &mut Reader, null_date: i64, sheet:u16, row:u32, copies:u32, target:&mut crate::workbook::Sheet, styles:&InputStyles, row_default:Option<bool>) -> Result<Vec<RowCell>, String> {
    let mut out = Vec::new();
    let mut col: u32 = 0;
    loop {
        match rd.next()?.ok_or("The document ends inside a table row.")? {
            Ev::Start { name, attrs, empty } if name == "table:table-cell" || name == "table:covered-table-cell" => {
                let mut a = CellAttrs { repeat: 1, ..Default::default() };
                let (mut matrix_rows, mut matrix_cols) = (None, None);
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
                        "table:number-matrix-rows-spanned" => matrix_rows = v.parse::<u32>().ok(),
                        "table:number-matrix-columns-spanned" => matrix_cols = v.parse::<u32>().ok(),
                        _ => {}
                    }
                }
                if row<MAX_ROW && col<MAX_COL {
                    if let Some(id)=xml::attr(attrs,"table:content-validation-name").filter(|id|!id.is_empty()) {
                        target.validity_spans.push((Area {sheet,r1:row,c1:col,
                            r2:row.saturating_add(copies).min(MAX_ROW)-1,
                            c2:col.saturating_add(a.repeat).min(MAX_COL)-1},id.as_ref().into()));
                    }
                }
                if !styles.rules.is_empty() && name=="table:table-cell" && row<MAX_ROW && col<MAX_COL {
                    let explicit=xml::attr(attrs,"table:style-name").map(|v| styles.permits(&v)).or(row_default);
                    let end=col.saturating_add(a.repeat).min(MAX_COL);
                    let mut c=col;
                    while c<end {
                        let allowed=explicit.unwrap_or_else(|| styles.columns.get(c as usize).copied().unwrap_or(false));
                        let first=c;
                        c+=1;
                        if explicit.is_some() { c=end; }
                        else {
                            while c<end && styles.columns.get(c as usize).copied().unwrap_or(false)==allowed {c+=1;}
                        }
                        if !allowed {continue;}
                        if target.unlocked.len()>=100_000 {return Err("Too many distinct unlocked ranges on this sheet.".into());}
                        target.unlocked.push(Area{sheet,r1:row,r2:row.saturating_add(copies).min(MAX_ROW)-1,c1:first,c2:c-1});
                    }
                }
                if name == "table:table-cell" && attrs.contains("-spanned") {
                    let span = |key| xml::attr(attrs,key).and_then(|s| s.parse::<u32>().ok()).unwrap_or(1).max(1);
                    let (down,across) = (span("table:number-rows-spanned"),span("table:number-columns-spanned"));
                    if down>1 || across>1 {
                        // Repeated spans remain compact in the display model. Do not
                        // expand unbounded runs from an untrusted package.
                        if u64::from(copies)*u64::from(a.repeat) + target.imported_merges.len() as u64 > 100_000 {
                            target.compact_merges = true;
                        } else {
                            for r in row..row.saturating_add(copies).min(MAX_ROW) {
                                for c in col..col.saturating_add(a.repeat).min(MAX_COL) {
                                    target.imported_merges.push(Area {sheet,r1:r,c1:c,r2:r.saturating_add(down-1).min(MAX_ROW-1),
                                        c2:c.saturating_add(across-1).min(MAX_COL-1)});
                                }
                            }
                        }
                    }
                }
                let (text,note) = if empty { (String::new(),None) } else { read_cell_body(rd)? };
                if let Some(raw) = note.filter(|_| row<MAX_ROW && col<MAX_COL) {
                    if copies == 1 && a.repeat == 1 {
                        let key = crate::workbook::cell_key(sheet,row,col);
                        let mut annotation = Reader::new(raw);
                        let note_text = match annotation.next()? {
                            Some(Ev::Start {empty:false,..}) => read_cell_text(&mut annotation)?,
                            _ => String::new(),
                        };
                        target.saved_notes.insert(key, std::rc::Rc::new(crate::workbook::SavedNote {
                            key, text:note_text, xml:raw.to_owned(),
                        }));
                    }
                    target.imported_notes.push(Area {sheet,r1:row,c1:col,
                        r2:row.saturating_add(copies).min(MAX_ROW)-1,
                        c2:col.saturating_add(a.repeat).min(MAX_COL)-1});
                }
                let displayed_number_error = if a.formula.is_none() && a.kind == Some("float") && a.value == Some("0")
                    && matches!(text.as_bytes().first(), Some(b'#' | b'E' | b'e'))
                {
                    value::err_from_string(&text)
                } else {
                    None
                };
                if let Some(data) = build(&a, text, null_date)? {
                    out.push(RowCell { col, repeat: a.repeat, matrix: matrix_rows.zip(matrix_cols), displayed_number_error, data });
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

fn parse_content(text: &str, styles:&str, profile:bool) -> Result<Loaded, String> {
    let head = text.split_once("<office:body").map_or(text, |v| v.0);
    let tabs = style_templates(&[styles, head], "table")?;
    let mut inputs=InputStyles::default();
    if text.contains("table:protected") || head.contains("style:cell-protect") || styles.contains("style:cell-protect") {
        inputs.read(styles)?;
        inputs.read(text)?;
    }
    let mut wb = Workbook::empty();
    wb.has_saved_objects = text.contains("<draw:object");
    wb.openoffice_417 = profile;
    let mut rd = Reader::new(text);
    let mut pending: Vec<Pending> = Vec::new();
    let mut displayed_number_errors = HashMap::new();
    let mut validation_bases = HashMap::new();
    let mut names: Vec<(String, String)> = Vec::new();
    let mut sheet: Option<u16> = None;
    let mut row: u32 = 0;
    let mut cells = 0usize;
    let mut outline_index = 0u32;
    let mut col_stack=Vec::new();
    let mut title_starts=[None;2];
    let mut col_cursor=0u32;
    let mut col_group_index=0u32;
    let mut outline_stack = Vec::new();

    while let Some(ev) = rd.next()? {
        match ev {
            Ev::Start { name, attrs, empty } => match name {
                "office:spreadsheet" => {
                    let flag = xml::attr(attrs, "table:structure-protected");
                    let known = matches!(flag.as_deref(), None | Some("0" | "false" | "1" | "true"));
                    wb.structure_fixed = !known || xml::attr(attrs, "table:protection-key").is_some()
                        || xml::attr(attrs, "table:protection-key-digest-algorithm").is_some();
                    wb.structure_protected = !known || matches!(flag.as_deref(), Some("true" | "1"));
                    wb.original_structure_protected = wb.structure_protected;
                }
                "table:content-validations" if !empty => {
                    // Keep the original XML for saving. Group input needs
                    // validation messages even on tabs that are not displayed.
                    while let Some(item) = rd.next()? {
                        match item {
                            Ev::Start{name,attrs,empty} => {
                                if name=="table:content-validation" {
                                    if let Some(rule)=xml::attr(attrs,"table:condition") {
                                        if rule.contains("cell-content-is-in-list([") {
                                            wb.saved_list_rules.push(rule.as_ref().into());
                                        }
                                        if let Some(id)=xml::attr(attrs,"table:name").filter(|_|!empty) {
                                            if let Some(address)=xml::attr(attrs,"table:base-cell-address") {
                                                validation_bases.insert(id.to_string(),address.into_owned());
                                            }
                                            let mut definition=ValidationRule::reference(None);
                                            definition.condition=rule.strip_prefix("of:").or_else(||rule.strip_prefix("oooc:"))
                                                .unwrap_or(rule.as_ref()).to_owned();
                                            definition.allow_empty=matches!(xml::attr(attrs,"table:allow-empty-cell").as_deref(),Some("true"|"1"));
                                            definition.alert=crate::workbook::ValidationAlert::Disabled;
                                            definition.list_display=match xml::attr(attrs,"table:display-list").as_deref(){
                                                Some("no")=>crate::workbook::ValidationListDisplay::Hidden,
                                                Some("sorted-ascending")=>crate::workbook::ValidationListDisplay::Sorted,
                                                _=>crate::workbook::ValidationListDisplay::Unsorted,
                                            };
                                            let mut exchange=true;
                                            while let Some(child)=rd.next()? {
                                                match child {
                                                    Ev::Start{name:"table:help-message",attrs,empty}=>{
                                                        definition.show_help=matches!(xml::attr(attrs,"table:display").as_deref(),Some("true"|"1"));
                                                        definition.help_title=xml::attr(attrs,"table:title").unwrap_or_default().into_owned();
                                                        if !empty {definition.help_text=read_cell_text(&mut rd)?;}
                                                    }
                                                    Ev::Start{name:"table:error-message",attrs,empty} => {
                                                        let enabled=matches!(xml::attr(attrs,"table:display").as_deref(),Some("true"|"1"));
                                                        let alert=match xml::attr(attrs,"table:message-type").as_deref() {
                                                            None | Some("stop") => Some(crate::workbook::ValidationAlert::Stop),
                                                            Some("warning") => Some(crate::workbook::ValidationAlert::Warning),
                                                            Some("information") => Some(crate::workbook::ValidationAlert::Information),
                                                            _ => None,
                                                        };
                                                        if enabled && alert.is_none(){exchange=false;}
                                                        if let Some(mode)=alert.filter(|_|enabled) {
                                                            definition.alert=mode;
                                                            definition.title=xml::attr(attrs,"table:title").unwrap_or_default().into_owned();
                                                            if !empty {definition.message=read_cell_text(&mut rd)?;}
                                                            wb.saved_entry_rules.insert(id.to_string(),definition.clone().into());
                                                        } else if !empty {rd.skip()?;}
                                                    }
                                                    Ev::Start{empty:false,..}=>rd.skip()?,
                                                    Ev::End{name:"table:content-validation"}=>break,
                                                    _=>{}
                                                }
                                            }
                                            if exchange {wb.exchange_rules.insert(id.to_string(),definition.into());}
                                            continue;
                                        }
                                    }
                                }
                                if !empty {rd.skip()?;}
                            }
                            Ev::End{name:"table:content-validations"} => break,
                            _ => {}
                        }
                    }
                }
                "table:null-date" => {
                    if let Some(day) = xml::attr(attrs, "table:date-value").and_then(|v| parse_date(&v)) {
                        wb.null_date = day;
                    }
                }
                "table:calculation-settings" => {
                    wb.case_sensitive = xml::attr(attrs, "table:case-sensitive").as_deref() != Some("false");
                    wb.criteria_whole_cell = xml::attr(attrs, "table:search-criteria-must-apply-to-whole-cell")
                        .as_deref() != Some("false");
                    wb.criteria_pattern = if xml::attr(attrs, "table:use-wildcards").as_deref() == Some("true") {
                        CriteriaPattern::Wildcard
                    } else if xml::attr(attrs, "table:use-regular-expressions").as_deref() == Some("false") {
                        CriteriaPattern::Literal
                    } else {
                        CriteriaPattern::RegularExpression
                    };
                }
                "table:iteration" if sheet.is_none() => {
                    if xml::attr(attrs, "table:status").as_deref() == Some("enable") {
                        let steps = xml::attr(attrs, "table:steps").and_then(|s| s.parse::<u32>().ok()).unwrap_or(100);
                        let tolerance = xml::attr(attrs, "table:maximum-difference")
                            .and_then(|s| s.parse::<f64>().ok()).unwrap_or(0.001);
                        if !(1..=10000).contains(&steps) || !tolerance.is_finite() || tolerance < 0.0 {
                            return Err("Invalid iterative calculation settings.".into());
                        }
                        wb.iteration = Some(IterationSettings { steps, tolerance });
                    }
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
                    if let Some(style) = xml::attr(attrs, "table:style-name").and_then(|id| tabs.get(id.as_ref())) {
                        wb.sheets[idx as usize].master_page = xml::attr(style.0,"style:master-page-name")
                            .map(|s| s.into_owned());
                        let mut properties = Reader::new(style.1);
                        while let Some(event) = properties.next()? {
                            if let Ev::Start { name: "style:table-properties", attrs, .. } = event {
                                let sh = &mut wb.sheets[idx as usize];
                                sh.tab_hidden = matches!(xml::attr(attrs,"table:display").as_deref(), Some("false" | "0"));
                                sh.tab_color = xml::attr(attrs,"table:tab-color")
                                    .or_else(|| xml::attr(attrs,"tableooo:tab-color"))
                                    .and_then(|value| value.strip_prefix('#').filter(|hex| hex.len()==6)
                                        .and_then(|hex| u32::from_str_radix(hex,16).ok()));
                                sh.original_tab_color = sh.tab_color;
                                sh.original_tab_hidden = sh.tab_hidden;
                                break;
                            }
                        }
                    }
                    let sh = &mut wb.sheets[idx as usize];
                    inputs.columns.clear();
                    let flag = xml::attr(attrs,"table:protected");
                    let known = matches!(flag.as_deref(), None | Some("0" | "false" | "1" | "true"));
                    sh.protection_fixed = !known || xml::attr(attrs,"table:protection-key-digest-algorithm").is_some();
                    sh.protected = !known || matches!(flag.as_deref(),Some("true"|"1"));
                    sh.original_protected = sh.protected;
                    sh.protection_key = xml::attr(attrs, "table:protection-key").map(|k| k.into_owned());
                    row = 0;
                    outline_index = 0;
                    title_starts=[None;2];
                    col_cursor=0;
                    col_group_index=0;
                    col_stack.clear();
                    outline_stack.clear();
                    if !empty {
                        sheet = Some(idx);
                    }
                }
                "table:scenario" if sheet.is_some_and(|i| i > 0) => {
                    let index = sheet.unwrap();
                    let base = wb.sheets[index as usize - 1].scenario.as_ref().map_or(index - 1, |s| s.base);
                    let source = xml::attr(attrs,"table:scenario-ranges").unwrap_or_default();
                    let ranges = split_outside_quotes(&source,' ').into_iter().filter(|s| !s.is_empty())
                        .map(|value| chart_local_area(&wb,value).filter(|a| a.sheet == index)
                            .map(|a| Area {sheet:base,..a})).collect::<Option<Vec<_>>>().unwrap_or_default();
                    let flag = |name:&str, default:bool| xml::attr(attrs,name).map_or(default, |v| matches!(&*v,"1"|"true"));
                    wb.sheets[index as usize].scenario = Some(crate::workbook::Scenario {
                        base, ranges, active:flag("table:is-active",false),
                        copy_back:flag("table:copy-back",true),
                        copy_styles:flag("table:copy-styles",true),
                        copy_formulas:flag("table:copy-formulas",true),
                        comment:xml::attr(attrs,"table:comment").unwrap_or_default().into_owned(),
                    });
                    if !empty {rd.skip()?;}
                }
                "table:table-rows" | "table:table-header-rows" if sheet.is_some()=>{
                    if !empty && name=="table:table-header-rows" {title_starts[1]=Some(row);}
                    if name=="table:table-rows" || !attrs.trim().is_empty() {
                        wb.sheets[sheet.unwrap() as usize].title_containers[1]=true;
                    }
                }
                "table:table-columns" | "table:table-header-columns" if sheet.is_some()=>{
                    let target=&mut wb.sheets[sheet.unwrap() as usize];
                    if !empty && name=="table:table-header-columns" {title_starts[0]=Some(col_cursor);}
                    target.structured_columns=true;
                    target.title_containers[0]=name=="table:table-columns" || !attrs.trim().is_empty() || target.title_containers[0];
                }
                "table:table-column-group" if sheet.is_some()=>{
                    if empty || xml::attrs(attrs).any(|(key,_)|key!="table:display") {
                        wb.sheets[sheet.unwrap() as usize].structured_columns=true;
                    }
                    if !empty {
                        let collapsed=matches!(xml::attr(attrs,"table:display").as_deref(),Some("false"|"0"));
                        col_stack.push(wb.column_outlines.len());
                        wb.column_outlines.push(RowOutline {sheet:sheet.unwrap(),index:col_group_index,
                            start:col_cursor,end:col_cursor,level:col_stack.len(),saved_collapsed:collapsed,
                            collapsed,authored:false,removed:false});
                    }
                    col_group_index+=1;
                }
                "table:table-column" if sheet.is_some() => {
                    let n=xml::attr(attrs,"table:number-columns-repeated")
                        .and_then(|v|v.parse::<u32>().ok()).unwrap_or(1).max(1);
                    if !empty || col_cursor.saturating_add(n)>MAX_COL {
                        wb.sheets[sheet.unwrap() as usize].structured_columns=true;
                    }
                    col_cursor=col_cursor.saturating_add(n).min(MAX_COL);
                    if inputs.rules.is_empty() {
                        if !empty {rd.skip()?;}
                        continue;
                    }
                    let copies=xml::attr(attrs,"table:number-columns-repeated")
                        .and_then(|v| v.parse::<usize>().ok()).unwrap_or(1).max(1);
                    let unlocked=xml::attr(attrs,"table:default-cell-style-name").is_some_and(|v|inputs.permits(&v));
                    inputs.columns.resize(inputs.columns.len().saturating_add(copies).min(MAX_COL as usize),unlocked);
                    if !empty {rd.skip()?;}
                }
                "table:table-row" if sheet.is_some() => {
                    let repeat: u32 = xml::attr(attrs, "table:number-rows-repeated")
                        .and_then(|v| v.parse().ok())
                        .unwrap_or(1)
                        .max(1);
                    if let Some(visibility) = xml::attr(attrs, "table:visibility") {
                        if matches!(visibility.as_ref(), "filter" | "collapse") {
                            wb.sheets[sheet.unwrap_or(0) as usize].hidden.push((
                                row, row.saturating_add(repeat), visibility == "filter",
                            ));
                        }
                    }
                    if !empty {
                        let s = sheet.unwrap_or(0);
                        let row_default=xml::attr(attrs,"table:default-cell-style-name").map(|v|inputs.permits(&v));
                        let row_cells = read_row(&mut rd, wb.null_date, s, row, repeat, &mut wb.sheets[s as usize],&inputs,row_default)?;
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
                                        Data::Value(cell) => {
                                            wb.put_value(s, r, c, cell.clone());
                                            if let Some(code) = rc.displayed_number_error {
                                                displayed_number_errors.insert(crate::workbook::cell_key(s, r, c), code);
                                            }
                                        }
                                        Data::Formula { body, odf, fmt, cached } => pending.push(Pending {
                                            sheet: s,
                                            row: r,
                                            col: c,
                                            matrix: rc.matrix,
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
                "table:table-row-group" if sheet.is_some() => {
                    if !empty {
                        let collapsed = xml::attr(attrs, "table:display").as_deref() == Some("false");
                        let level = outline_stack.len() + 1;
                        outline_stack.push(wb.row_outlines.len());
                        wb.row_outlines.push(RowOutline {
                            sheet: sheet.unwrap_or_default(), index: outline_index,
                            start: row.min(MAX_ROW), end: row.min(MAX_ROW), level,
                            saved_collapsed: collapsed, collapsed, authored: false, removed: false,
                        });
                    }
                    outline_index += 1;
                }
                "table:named-range" => {
                    if let (Some(n), Some(a)) = (xml::attr(attrs, "table:name"), xml::attr(attrs, "table:cell-range-address")) {
                        if sheet.is_some() { wb.scoped_names.insert(n.to_uppercase()); }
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
            Ev::End {name} if sheet.is_some() && matches!(name,"table:table-header-rows"|"table:table-header-columns")=>{
                let axis=(name=="table:table-header-rows") as usize;
                let end=if axis==1 {row.min(MAX_ROW)} else {col_cursor};
                if let Some(start)=title_starts[axis].take().filter(|&i|i<end) {
                    let sh=&mut wb.sheets[sheet.unwrap() as usize];
                    if sh.original_bands[axis].is_some() {sh.title_containers[axis]=true;}
                    sh.original_bands[axis]=Some((start,end));
                }
            }
            Ev::End {name:"table:table-column-group"} if sheet.is_some()=>{
                if let Some(i)=col_stack.pop() {wb.column_outlines[i].end=col_cursor;}
            }
            Ev::End { name: "table:table-row-group" } if sheet.is_some() => {
                if let Some(index) = outline_stack.pop() {
                    wb.row_outlines[index].end = row.min(MAX_ROW);
                }
            }
            Ev::End { name: "table:table" } => sheet = None,
            _ => {}
        }
    }
    if wb.sheets.is_empty() {
        return Err("This document contains no sheets.".to_string());
    }
    wb.column_outlines.retain(|group|group.start<group.end);
    wb.row_outlines.retain(|group| group.start < group.end);

    // Validation definitions precede the worksheets they reference. Resolve
    // the saved origin only after the complete sheet list is available.
    for (id,address) in validation_bases {
        if let Some((a,b))=formula::parse_odf_address(&address,&|name|wb.sheet_index(name)) {
            if a==b && a.sheet>=0 && (a.sheet as usize)<wb.sheets.len() {
                if let Some(rule)=wb.saved_entry_rules.get_mut(&id) {
                    std::rc::Rc::make_mut(rule).base=Some((a.sheet as u16,a.row,a.col));
                }
                if let Some(rule)=wb.exchange_rules.get_mut(&id) {
                    std::rc::Rc::make_mut(rule).base=Some((a.sheet as u16,a.row,a.col));
                }
            }
        }
    }
    for (name, addr) in names {
        let area = match formula::parse_odf_address(&addr, &|n| wb.sheet_index(n)) {
            Some((a, b)) if a.sheet >= 0 => {
                if b.sheet >= 0 && b.sheet != a.sheet {
                    wb.name_last_sheet.insert(name.to_uppercase(), b.sheet as u16);
                }
                wb.area(&a, &b, a.sheet as u16)
            }
            _ => None,
        };
        match area {
            Some(area) => wb.define_name(&name, area),
            None => wb.unsupported_names.push(name.to_uppercase()),
        }
    }

    let formula_positions: std::collections::HashSet<_> = if pending.iter().any(|p| p.matrix.is_some()) {
        pending.iter().map(|p| (p.sheet, p.row, p.col)).collect()
    } else {
        Default::default()
    };
    if text.contains("<table:dde-links") {load_dde_values(text,&mut wb)?;}
    if text.contains("<table:data-pilot-table") {load_pivot_lookups(text,&mut wb)?;}
    for p in pending {
        let (expr, src) = match wb.compile(&p.body, p.odf) {
            Ok(e) => (e, None),
            Err(code) => (Expr::Err(code), Some(p.body.into_boxed_str())),
        };
        if let Some((rows, cols)) = p.matrix.filter(|&(rows, cols)| {
            rows > 0 && cols > 0 && rows <= MAX_ROW - p.row && cols <= MAX_COL - p.col
        }) {
            let area = Area {
                sheet: p.sheet, r1: p.row, c1: p.col, r2: p.row + rows - 1, c2: p.col + cols - 1,
            };
            if !wb.native_arrays.iter().any(|saved| areas_overlap(saved.area, area)) {
                let positions = || (area.r1..=area.r2).flat_map(|r| (area.c1..=area.c2).map(move |c| (r, c)));
                let size = rows as usize * cols as usize;
                let supported = src.is_none() && size <= MAX_NATIVE_ARRAY_CELLS && cells + size <= MAX_CELLS
                    && Ctx::is_native_matrix_expression(&expr)
                    && positions().skip(1).all(|(r, c)| !formula_positions.contains(&(p.sheet, r, c)));
                wb.native_arrays.push(NativeArray { area, evaluated: supported });
                if supported {
                    cells += size;
                    for (r, c) in positions() {
                        let (fmt, cached) = if (r, c) == (p.row, p.col) {
                            (p.fmt, p.cached.clone())
                        } else if let Some(&code) = displayed_number_errors.get(&crate::workbook::cell_key(p.sheet, r, c)) {
                            // OpenOffice writes covered matrix errors as numeric zero with an error display string.
                            (Fmt::General, Some(Value::Err(code)))
                        } else {
                            match wb.cell(p.sheet, r, c) {
                                Some(cell) => {
                                    let fmt = match cell { Cell::Num(_, fmt) => *fmt, _ => Fmt::General };
                                    (fmt, Some(wb.cell_value(cell)))
                                }
                                None => (Fmt::General, None),
                            }
                        };
                        let member = Expr::Func(formula::F::Index, vec![
                            expr.clone(), Expr::Num((r - p.row + 1) as f64), Expr::Num((c - p.col + 1) as f64),
                        ]);
                        wb.put_formula(p.sheet, r, c, member, None, fmt, cached);
                    }
                    continue;
                }
            }
        }
        let fmt = if p.fmt == Fmt::General { result_fmt(&expr) } else { p.fmt };
        wb.put_formula(p.sheet, p.row, p.col, expr, src, fmt, p.cached);
    }
    load_filter_definitions(text, &mut wb)?;
    wb.recalc_all();

    let (mut compared, mut differing, mut unsupported) = (0, 0, 0);
    let excluded = not_comparable(&mut wb);
    for (i, f) in wb.formulas.iter_mut().enumerate() {
        if !excluded[i] {
            if let Some(stored) = &f.cached {
                compared += 1;
                if !same_result(stored, &f.value) {
                    differing += 1;
                    crate::workbook::ResultDifference::record(&mut wb.opening_results,
                        &wb.sheets[f.sheet as usize],f,stored);
                    // Opening recalculates before edit tracking starts. Keep
                    // the original comparison, but write the new result on
                    // an explicit save even if the user made no other edits.
                    // Do not replace a stored value on an evaluation failure.
                    if matches!(f.value, Value::Num(_) | Value::Text(_) | Value::Bool(_)) {
                        f.touched = true;
                    }
                }
            }
        } else {
            unsupported += 1;
        }
    }
    wb.tracking = true;
    if wb.sheets.iter().all(|sh| sh.tab_hidden || sh.scenario.is_some()) {
        return Err("This file has no visible worksheet.".into());
    }
    wb.loaded_matching = Some(wb.match_options());
    wb.loaded_iteration = wb.iteration;
    Ok(Loaded { wb, compared, differing, unsupported })
}

// Formulas whose result cannot fairly be compared with the stored one: they use, or
// depend on, a feature this build lacks or a value that changes on every calculation.
pub fn not_comparable(wb: &mut Workbook) -> Vec<bool> {
    result_exclusions(wb, true)
}

fn result_exclusions(wb: &mut Workbook, include_volatile: bool) -> Vec<bool> {
    let names = wb.unsupported_names.clone();
    wb.closure_of(&|f| {
        let mut lacking = f.expr.has_unsupported() || (include_volatile && f.expr.is_volatile());
        // A successful cache read is not an independent recalculation.
        f.expr.walk(&mut |term| lacking |= matches!(term,Expr::Func(formula::F::Dde,_)));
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
    let total = serial.abs() * 86400.0;
    let whole = total.floor() as i64;
    let fraction = if total.is_finite() { total.fract() } else { 0.0 };
    let seconds = (whole % 60) as f64 + fraction;
    let sign=if serial<0.0 {"-"} else {""};
    format!("{sign}PT{:02}H{:02}M{seconds:02}S", whole / 3600, (whole / 60) % 60)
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

pub(crate) fn adopt_excel_rules(wb:&mut Workbook) {
    let mut names=HashMap::new();
    for (key,rule) in std::mem::take(&mut wb.validations) {
        let (sheet,r,c)=((key>>32) as u16,(key&0xfffff) as u32,((key>>20)&0xfff) as u32);
        let id=names.entry(std::rc::Rc::as_ptr(&rule)).or_insert_with(||{
            let name=validation_name(&rule);
            wb.exchange_rules.insert(name.clone(),rule.clone());
            if rule.alert!=crate::workbook::ValidationAlert::Disabled {
                wb.saved_entry_rules.insert(name.clone(),rule.clone());
            }
            std::rc::Rc::<str>::from(name)
        });
        wb.sheets[sheet as usize].validity_spans.push((Area{sheet,r1:r,c1:c,r2:r,c2:c},id.clone()));
    }
}

fn validation_name(rule: &ValidationRule) -> String {
    use std::hash::{Hash, Hasher};
    let mut hash = std::collections::hash_map::DefaultHasher::new();
    if rule.is_default() {
        rule.condition.hash(&mut hash);
    } else {
        rule.hash(&mut hash);
    }
    format!("ow_rule_{:016x}", hash.finish())
}

fn validation_attr(wb: &Workbook, key: u64, out: &mut String) {
    if let Some(rule)=wb.validations.get(&key) {
        if let Some(name)=&rule.original_name {
            attr("table:content-validation-name",name,out);
        } else if !rule.condition.is_empty() {
            attr("table:content-validation-name",&validation_name(rule),out);
        }
    }
}

fn add_validations(xml: &mut String, wb: &Workbook) {
    if wb.validations.is_empty() {
        return;
    }
    let rules: std::collections::BTreeSet<_> = wb.validations.values().filter(|rule| !rule.condition.is_empty()).collect();
    let mut definitions = String::new();
    for rule in rules {
        let name = validation_name(rule);
        if xml.contains(&format!("table:name=\"{name}\"")) {
            continue;
        }
        definitions.push_str("<table:content-validation");
        attr("table:name", &name, &mut definitions);
        attr("table:condition", &format!("of:{}", rule.condition), &mut definitions);
        if let Some((sheet, row, col)) = rule.base {
            let mut base = String::new();
            address(wb, &Area { sheet, r1: row, c1: col, r2: row, c2: col }, &mut base);
            attr("table:base-cell-address", &base, &mut definitions);
        }
        definitions.push_str(r#" xmlns:of="urn:oasis:names:tc:opendocument:xmlns:of:1.2""#);
        attr("table:allow-empty-cell", if rule.allow_empty { "true" } else { "false" }, &mut definitions);
        attr("table:display-list", rule.list_display.symbol(), &mut definitions);
        definitions.push('>');
        if rule.show_help || !rule.help_title.is_empty() || !rule.help_text.is_empty() {
            definitions.push_str("<table:help-message");
            attr("table:display",if rule.show_help {"true"} else {"false"},&mut definitions);
            if !rule.help_title.is_empty() { attr("table:title",&rule.help_title,&mut definitions); }
            definitions.push('>');
            for paragraph in rule.help_text.split('\n') {
                definitions.push_str("<text:p>");
                xml::escape(paragraph,&mut definitions);
                definitions.push_str("</text:p>");
            }
            definitions.push_str("</table:help-message>");
        }
        definitions.push_str("<table:error-message");
        let disabled = rule.alert == ValidationAlert::Disabled;
        attr("table:display", if disabled { "false" } else { "true" }, &mut definitions);
        attr("table:message-type", if disabled { "stop" } else { rule.alert.symbol() }, &mut definitions);
        if !rule.title.is_empty() {
            attr("table:title", &rule.title, &mut definitions);
        }
        definitions.push('>');
        // An omitted alert lets the client describe the failed criterion.
        // Persist only user-authored text, including explicit default wording.
        for paragraph in rule.message.split('\n').filter(|_| !rule.message.is_empty()) {
            definitions.push_str("<text:p>");
            xml::escape(paragraph, &mut definitions);
            definitions.push_str("</text:p>");
        }
        definitions.push_str("</table:error-message></table:content-validation>");
    }
    if definitions.is_empty() {
        return;
    }
    if let Some(i) = xml.find("</table:content-validations>") {
        xml.insert_str(i, &definitions);
    } else {
        let wrapper = format!("<table:content-validations>{definitions}</table:content-validations>");
        if let Some(i) = xml.find("<table:content-validations/>") {
            xml.replace_range(i..i + "<table:content-validations/>".len(), &wrapper);
        } else if let Some(i) = xml.find("<table:table ").or_else(|| xml.find("<table:table>")) {
            xml.insert_str(i, &wrapper);
        }
    }
}

const FILTER_NAME_PREFIX: &str = "HartOffice_Filter_";
const REGEX_META: &str = ".^$*+?()[]{}|";
const BACKSLASH: char = 92 as char;

fn filter_pattern(query: &str) -> String {
    let mut pattern = String::from(".*");
    for ch in query.chars() {
        if REGEX_META.contains(ch) || ch == BACKSLASH {
            pattern.push(BACKSLASH);
        }
        pattern.push(ch);
    }
    pattern.push_str(".*");
    pattern
}

fn literal_substring(pattern: &str) -> Option<String> {
    let mut body = pattern.strip_prefix(".*")?.strip_suffix(".*")?.chars();
    let mut query = String::new();
    while let Some(ch) = body.next() {
        if ch == BACKSLASH {
            let escaped = body.next()?;
            if !REGEX_META.contains(escaped) && escaped != BACKSLASH {
                return None;
            }
            query.push(escaped);
        } else if REGEX_META.contains(ch) {
            return None;
        } else {
            query.push(ch);
        }
    }
    if query.is_empty() || query.len() > 4096 { None } else { Some(query) }
}

fn parse_filter_clause(attrs: &str, area: Area) -> Option<FilterClause> {
    let datatype = xml::attr(attrs, "table:data-type");
    let raw = xml::attr(attrs, "table:operator")?;
    let operator = match (raw.as_ref(), datatype.as_deref().unwrap_or("text")) {
        ("empty" | "!empty" | "match", _) => FilterOperator::parse(&raw)?,
        (_, "text") => FilterOperator::text_comparison(&raw)?,
        (_, "number") => FilterOperator::parse(&raw).filter(|op| op.numeric())?,
        _ => return None,
    };
    let numeric = operator.numeric();
    let col = xml::attr(attrs, "table:field-number")?.parse::<u32>().ok()?;
    if col > area.c2 - area.c1 {
        return None;
    }
    let query = match operator {
        FilterOperator::Empty | FilterOperator::NotEmpty => String::new(),
        FilterOperator::Contains => literal_substring(&xml::attr(attrs, "table:value")?)?,
        _ if !numeric => xml::attr(attrs, "table:value")?.into_owned(),
        _ if datatype.as_deref() == Some("number") => xml::attr(attrs, "table:value")?
            .parse::<f64>().ok().filter(|n| n.is_finite())?.to_string(),
        _ => return None,
    };
    let case_sensitive = !numeric && operator.requires_value()
        && xml::attr(attrs, "table:case-sensitive").as_deref() == Some("true");
    Some(FilterClause { field: Some(area.c1 + col), query, operator, case_sensitive })
}

#[cfg(test)]
#[test]
fn string_filter_operators_retain_operand_type_case_and_comparison() {
    let area = Area { sheet: 0, r1: 0, r2: 5, c1: 1, c2: 3 };
    for (name, symbol) in [
        ("text-equal", "="), ("text-not-equal", "!="), ("text-less", "<"),
        ("text-at-most", "<="), ("text-greater", ">"), ("text-at-least", ">="),
    ] {
        let op = FilterOperator::parse(name).unwrap();
        let clause = FilterClause { field: Some(2), operator: op,
            query: "007 & North".into(), case_sensitive: true };
        let criteria = FilterCriteria { name: "Compare".into(), first_col: 1, last_col: 3,
            clauses: vec![clause], join: FilterJoin::All };
        let output = filter_condition_xml(&criteria, None, false, false);
        let attrs = output.split("<table:filter-condition").nth(1).unwrap();
        assert_eq!(xml::attr(attrs, "table:operator").as_deref(), Some(symbol));
        let parsed = parse_filter_clause(attrs, area).unwrap();
        assert!(parsed.case_sensitive && !parsed.operator.numeric());
        assert_eq!(parsed.query, "007 & North");
        assert_eq!(parsed.field, Some(2));
        assert_eq!(parsed.operator.symbol(), name);
        assert!(FilterOperator::parse(symbol).unwrap().numeric());
    }
}

#[cfg(test)]
#[test]
fn standard_blank_filter_operators_roundtrip_without_changing_numeric_equality() {
    let source = Area { sheet: 0, r1: 0, r2: 8, c1: 2, c2: 4 };
    for symbol in ["empty", "!empty"] {
        let raw = format!(r#"table:field-number="1" table:operator="{symbol}""#);
        let parsed = parse_filter_clause(&raw, source).unwrap();
        assert_eq!(parsed.field, Some(3));
        assert_eq!(parsed.operator.symbol(), symbol);
        assert!(parsed.has_criterion());
        assert!(parsed.query.is_empty());
        let criteria = FilterCriteria { name: "Blanks".into(), first_col: source.c1,
            last_col: source.c2, clauses: vec![parsed], join: FilterJoin::All };
        let output = filter_condition_xml(&criteria, None, false, false);
        assert!(output.contains(&format!(r#"table:operator="{symbol}" table:value="""#)));
    }
    for number in ["66", "67"] {
        let raw = format!(r#"table:field-number="1" table:data-type="number" table:operator="=" table:value="{number}""#);
        let parsed = parse_filter_clause(&raw, source).unwrap();
        assert_eq!(parsed.operator.symbol(), "=");
        assert_eq!(parsed.query, number);
    }
}

struct FilterElement<'a> {
    name: &'a str,
    attrs: &'a str,
    body: &'a str,
}

fn filter_children(xml: &str) -> Result<Vec<FilterElement<'_>>, String> {
    let mut reader = Reader::new(xml);
    let mut nodes = Vec::new();
    while let Some(event) = reader.next()? {
        if let Ev::Start { name, attrs, empty } = event {
            let body = reader.pos();
            if !empty { reader.skip()?; }
            nodes.push(FilterElement { name, attrs, body: element_body(xml, body, reader.pos(), empty) });
        }
    }
    Ok(nodes)
}

fn filter_term(node: &FilterElement<'_>, area: Area) -> Option<FilterClause> {
    (node.name == "table:filter-condition").then(|| parse_filter_clause(node.attrs, area)).flatten()
}

fn parse_filter_group(xml: &str, area: Area) -> Result<Option<(Vec<FilterClause>, FilterJoin)>, String> {
    let nodes = filter_children(xml)?;
    let [root] = nodes.as_slice() else { return Ok(None) };
    let (clauses, join) = match root.name {
        "table:filter-condition" => {
            let Some(clause) = filter_term(root, area) else { return Ok(None) };
            (vec![clause], FilterJoin::All)
        }
        "table:filter-and" => {
            let Some(clauses) = filter_children(root.body)?.iter().map(|node| filter_term(node, area)).collect() else { return Ok(None) };
            (clauses, FilterJoin::All)
        }
        "table:filter-or" => {
            let mut clauses = Vec::new();
            let mut sizes = Vec::new();
            for node in filter_children(root.body)? {
                if node.name == "table:filter-and" {
                    let Some(group): Option<Vec<_>> = filter_children(node.body)?.iter().map(|node| filter_term(node, area)).collect()
                        else { return Ok(None) };
                    if group.is_empty() { return Ok(None); }
                    sizes.push(group.len());
                    clauses.extend(group);
                } else {
                    let Some(clause) = filter_term(&node, area) else { return Ok(None) };
                    sizes.push(1);
                    clauses.push(clause);
                }
            }
            (clauses, FilterJoin::from_group_sizes(sizes))
        }
        _ => return Ok(None),
    };
    if clauses.is_empty() { return Ok(None); }

    if join == FilterJoin::Any {
        let first = &clauses[0];
        if !first.operator.numeric() && first.operator.requires_value() && clauses.iter().all(|clause| clause.operator == first.operator
            && clause.query == first.query && clause.case_sensitive == first.case_sensitive)
        {
            let mut fields: Vec<_> = clauses.iter().filter_map(|clause| clause.field).collect();
            fields.sort_unstable();
            fields.dedup();
            if fields.into_iter().eq(area.c1..=area.c2) {
                let mut clause = first.clone();
                clause.field = None;
                return Ok(Some((vec![clause], FilterJoin::All)));
            }
        }
    }
    Ok(Some((clauses, join)))
}

fn database_area(attrs: &str, wb: &Workbook) -> Option<Area> {
    let address = xml::attr(attrs, "table:target-range-address")?;
    let (start, end) = formula::parse_odf_address(&address, &|name| wb.sheet_index(name))?;
    if start.sheet < 0 || (end.sheet >= 0 && end.sheet != start.sheet) {
        return None;
    }
    wb.area(&start, &end, start.sheet as u16)
}

fn insert_local_databases(mut content:String,wb:&Workbook)->Result<String,String> {
    let mut entries=String::new();
    for (name,source,headings) in wb.local_database_ranges() {
        let mut target=String::new();
        address(wb,&source,&mut target);
        entries.push_str("<table:database-range");
        attr("table:name",name,&mut entries);
        attr("table:target-range-address",&target,&mut entries);
        attr("table:contains-header",if headings {"true"} else {"false"},&mut entries);
        entries.push_str("/>");
    }
    if entries.is_empty() {return Ok(content);}
    if let Some(pos)=content.find("</table:database-ranges>") {
        content.insert_str(pos,&entries);
    } else {
        let section=format!("<table:database-ranges>{entries}</table:database-ranges>");
        let empty="<table:database-ranges/>";
        if let Some(pos)=content.find(empty) {
            content.replace_range(pos..pos+empty.len(),&section);
        } else if content.contains("<table:database-ranges") {
            return Err("This database range container cannot be extended safely.".into());
        } else {
            let at=content.find("<table:data-pilot-tables").or_else(||content.rfind("</office:spreadsheet>"))
                .ok_or("Spreadsheet body missing")?;
            content.insert_str(at,&section);
        }
    }
    Ok(content)
}

fn is_plain_database_range(attrs: &str, inner: &str) -> bool {
    inner.trim().is_empty() && xml::attrs(attrs).all(|(key, _)| key == "table:target-range-address" || key.starts_with("xmlns"))
}

fn fits_filter_output(area: Area, source: Area) -> bool {
    area.c2 - area.c1 == source.c2 - source.c1 && area.r2 - area.r1 <= source.r2 - source.r1
}

fn load_filter_definitions(xml: &str, wb: &mut Workbook) -> Result<(), String> {
    let Some(start) = xml.find("<table:database-ranges") else { return Ok(()) };
    let mut reader = Reader::new(&xml[start..]);
    if matches!(reader.next()?, Some(Ev::Start { empty: true, .. })) {
        return Ok(());
    }
    let mut range_count = 0;
    let mut plain_ranges = Vec::new();
    while let Some(event) = reader.next()? {
        match event {
            Ev::Start { name: "table:database-range", attrs, empty } => {
                let index = range_count;
                range_count += 1;
                let body = reader.pos();
                if !empty {
                    reader.skip()?;
                }
                let name = xml::attr(attrs, "table:name").filter(|name| !name.is_empty()).map(Cow::into_owned);
                if let Some(name) = &name {
                    wb.database_range_names.push(name.clone());
                }
                let Some(area) = database_area(attrs, wb) else { continue };
                let content = element_body(&xml[start..], body, reader.pos(), empty);
                if is_plain_database_range(attrs, content) {
                    plain_ranges.push(area);
                }
                if empty || xml::attr(attrs, "table:contains-header").as_deref() == Some("false") {
                    continue;
                }
                let imported = match name.as_ref() {
                    Some(name) if name.starts_with(FILTER_NAME_PREFIX) => None,
                    Some(name) => Some(ImportedFilter::Named(name.clone())),
                    None => Some(ImportedFilter::Anonymous(index)),
                };
                let sheet = area.sheet;
                if area.r1 == area.r2 {
                    continue;
                }
                let mut children = Reader::new(content);
                let mut parsed = None;
                let mut destination = None;
                let mut skip_duplicates = false;
                let mut automatic = false;
                while let Some(event) = children.next()? {
                    if let Ev::Start { name, attrs, empty } = event {
                        let inner = children.pos();
                        if !empty {
                            children.skip()?;
                        }
                        if name != "table:filter" {
                            continue;
                        }
                        if xml::attr(attrs, "table:condition-source-range-address").is_some() {
                            break;
                        }
                        skip_duplicates = xml::attr(attrs, "table:display-duplicates").as_deref() == Some("false");
                        automatic = xml::attr(attrs, "hart:automatic-output").as_deref() == Some("true");
                        if let Some(target) = xml::attr(attrs, "table:target-range-address") {
                            let Some((first, last)) = formula::parse_odf_address(&target, &|name| wb.sheet_index(name)) else { break };
                            let Some(home) = wb.resolve(&first, sheet) else { break };
                            if wb.resolve(&last, home) != Some(home) { break; }
                            let Some(output) = wb.area(&first, &last, sheet) else { break };
                            destination = Some(if fits_filter_output(output, area) { output }
                                else { Area { r2: output.r1, c2: output.c1, ..output } });
                        }
                        if destination.is_none() && (skip_duplicates || wb.grid_filters.contains_key(&sheet)) { break; }
                        parsed = parse_filter_group(element_body(content, inner, children.pos(), empty), area)?;
                        break;
                    }
                }
                let Some((clauses, join)) = parsed else { continue };
                let criteria = FilterCriteria { name: name.unwrap_or_default(), first_col: area.c1, last_col: area.c2, clauses, join };
                if let Some(destination) = destination {
                    wb.filter_outputs.push(FilterOutput { source: area, destination, original_destination: None,
                        criteria, skip_duplicates, automatic, modified: false });
                    continue;
                }
                let matches = (area.r1 + 1..=area.r2).map(|row| !wb.filtered_row(sheet, row)).collect();
                wb.grid_filters.insert(sheet, GridFilter {
                    buttons:matches!(xml::attr(attrs,"table:display-filter-buttons").as_deref(),Some("true"|"1")),
                    start: area.r1 + 1, matches, active: true,
                    original_rows: Some((area.r1 + 1, area.r2 + 1)),
                    criteria: Some(criteria),
                    imported, detached: None, modified: false,
                });
            }
            Ev::End { name: "table:database-ranges" } => break,
            _ => {}
        }
    }
    // A native copy-out filter stores its starting cell in the filter, then
    // records the exact size of the copied table as an anonymous database range.
    let starts: Vec<_> = wb.filter_outputs.iter().map(|filter| filter.destination).collect();
    for output in &mut wb.filter_outputs {
        if starts.iter().filter(|area| area.same_start(output.destination)).count() != 1 { continue; }
        let mut candidates = plain_ranges.iter().copied().filter(|area| area.same_start(output.destination)
            && fits_filter_output(*area, output.source));
        if let (Some(saved), None) = (candidates.next(), candidates.next()) {
            output.destination = saved;
            output.original_destination = Some(saved);
        }
    }
    Ok(())
}

fn filter_condition_xml(criteria: &FilterCriteria, destination: Option<&str>, skip_duplicates: bool, automatic: bool) -> String {
    let mut output = String::from("<table:filter");
    if let Some(destination) = destination {
        attr("table:target-range-address", destination, &mut output);
    }
    if skip_duplicates {
        attr("table:display-duplicates", "false", &mut output);
    }
    if automatic {
        attr("xmlns:hart", "urn:harten:office:spreadsheet:1", &mut output);
        attr("hart:automatic-output", "true", &mut output);
    }
    output.push('>');
    if let FilterJoin::Groups(sizes) = &criteria.join {
        output.push_str("<table:filter-or>");
        let mut first = 0;
        for &size in sizes {
            let end = first + size;
            write_filter_group(&mut output, criteria, &criteria.clauses[first..end], (size > 1).then_some("table:filter-and"));
            first = end;
        }
        output.push_str("</table:filter-or>");
    } else {
        let grouped = criteria.clauses.len() > 1
            || (criteria.clauses[0].field.is_none() && criteria.first_col != criteria.last_col);
        let group = if criteria.clauses.len() == 1 || criteria.join == FilterJoin::Any { "table:filter-or" } else { "table:filter-and" };
        write_filter_group(&mut output, criteria, &criteria.clauses, grouped.then_some(group));
    }
    output.push_str("</table:filter>");
    output
}

fn write_filter_group(output: &mut String, criteria: &FilterCriteria, clauses: &[FilterClause], group: Option<&str>) {
    if let Some(group) = group {
        output.push('<');
        output.push_str(group);
        output.push('>');
    }
    for clause in clauses {
        let first = clause.field.unwrap_or(criteria.first_col);
        let last = clause.field.unwrap_or(criteria.last_col);
        let operator = clause.operator;
        let operand = if operator == FilterOperator::Contains { filter_pattern(&clause.query) }
            else if operator.requires_value() { clause.query.clone() } else { String::new() };
        for col in first..=last {
            output.push_str("<table:filter-condition");
            attr("table:field-number", &(col - criteria.first_col).to_string(), output);
            attr("table:data-type", if operator.numeric() { "number" } else { "text" }, output);
            if !operator.numeric() && operator.requires_value() {
                attr("table:case-sensitive", if clause.case_sensitive { "true" } else { "false" }, output);
            }
            attr("table:operator", operator.ods_operator(), output);
            attr("table:value", &operand, output);
            output.push_str("/>");
        }
    }
    if let Some(group) = group {
        output.push_str("</");
        output.push_str(group);
        output.push('>');
    }
}

fn write_database_child(body: &str, child: &str, replacement: &str, insert_before: Option<&[&str]>, out: &mut String) -> Result<(), String> {
    let mut reader = Reader::new(body);
    let mut insert_at = body.len();
    loop {
        let start = reader.pos();
        let Some(event) = reader.next()? else { break };
        if let Ev::Start { name, empty, .. } = event {
            if !empty {
                reader.skip()?;
            }
            if name == child {
                out.push_str(&body[..start]);
                out.push_str(replacement);
                out.push_str(&body[reader.pos()..]);
                return Ok(());
            }
            if insert_before.is_some_and(|tags| tags.contains(&name)) {
                insert_at = insert_at.min(start);
            }
        }
    }
    if insert_before.is_some() {
        out.push_str(&body[..insert_at]);
        out.push_str(replacement);
        out.push_str(&body[insert_at..]);
    } else {
        out.push_str(body);
    }
    Ok(())
}

fn apply_filter_definitions(mut xml: String, wb: &Workbook) -> Result<String, String> {
    let mut filters: Vec<_> = wb.grid_filters.iter().filter(|(_, filter)| filter.modified).collect();
    if filters.is_empty() {
        return Ok(xml);
    }
    filters.sort_unstable_by_key(|(sheet, _)| **sheet);
    let mut managed = Vec::new();
    let mut imported = Vec::new();
    let mut entries = String::new();
    for (&sheet, filter) in filters {
        if let Some(detached) = &filter.detached {
            imported.push((detached.clone(), String::new(),None));
        }
        let Some(criteria) = &filter.criteria else { continue };
        let include = filter.active && filter.start != 0 && criteria.clauses.iter().all(FilterClause::has_criterion)
            && !filter.matches.is_empty();
        if let Some(original) = &filter.imported {
            imported.push((original.clone(), if include { filter_condition_xml(criteria, None, false, false) }
                else { String::new() },Some(filter.buttons)));
            continue;
        }
        managed.push(criteria.name.as_str());
        if !include {
            continue;
        }
        let header = filter.start - 1;
        let last = header + filter.matches.len() as u32;
        let mut target = String::new();
        address(wb, &Area { sheet, r1: header, r2: header, c1: criteria.first_col, c2: criteria.first_col }, &mut target);
        target.push(':');
        address(wb, &Area { sheet, r1: last, r2: last, c1: criteria.last_col, c2: criteria.last_col }, &mut target);
        entries.push_str("<table:database-range");
        attr("table:name", &criteria.name, &mut entries);
        attr("table:target-range-address", &target, &mut entries);
        attr("table:display-filter-buttons", if filter.buttons {"true"} else {"false"}, &mut entries);
        entries.push('>');
        entries.push_str(&filter_condition_xml(criteria, None, false, false));
        entries.push_str("</table:database-range>");
    }
    if let Some(start) = xml.find("<table:database-ranges") {
        let header = &xml[start..];
        let mut reader = Reader::new(header);
        let Some(Ev::Start { attrs, empty, .. }) = reader.next()? else {
            return Err("Invalid database ranges".into());
        };
        let body = reader.pos();
        let mut retained = String::new();
        if !empty {
            let mut copied = body;
            let mut index = 0;
            loop {
                let next = reader.pos();
                match reader.next()?.ok_or("Unterminated database ranges")? {
                    Ev::Start { name: "table:database-range", attrs, empty } => {
                        let body = reader.pos();
                        if !empty { reader.skip()?; }
                        let end = reader.pos();
                        let name = xml::attr(attrs, "table:name").filter(|name| !name.is_empty());
                        if name.as_deref().is_some_and(|name| managed.contains(&name)) {
                            retained.push_str(&header[copied..next]);
                            copied = end;
                        } else {
                            let origin = match name {
                                Some(name) => ImportedFilter::Named(name.into_owned()),
                                None => ImportedFilter::Anonymous(index),
                            };
                            if let Some((_,filter,buttons)) = imported.iter().find(|(saved,_,_)| *saved==origin) {
                                if !empty {
                                    let inner = element_body(header,body,end,false);
                                    let visible=matches!(xml::attr(attrs,"table:display-filter-buttons").as_deref(),Some("true"|"1"));
                                    if let Some(show)=buttons.filter(|v| *v!=visible) {
                                        let offset=attrs.as_ptr() as usize-header.as_ptr() as usize-"<table:database-range".len();
                                        retained.push_str(&header[copied..offset]);
                                        start_tag("table:database-range",attrs,&|key|key=="table:display-filter-buttons",&mut retained);
                                        attr("table:display-filter-buttons",if show {"true"} else {"false"},&mut retained);
                                        retained.push('>');
                                    } else {retained.push_str(&header[copied..body]);}
                                    write_database_child(inner, "table:filter", filter, None, &mut retained)?;
                                    retained.push_str(&header[body + inner.len()..end]);
                                    copied = end;
                                }
                            }
                        }
                        index += 1;
                    }
                    Ev::End { name: "table:database-ranges" } => {
                        retained.push_str(&header[copied..next]);
                        break;
                    }
                    _ => {}
                }
            }
        }
        let mut replacement = String::new();
        start_tag("table:database-ranges", attrs, &|_| false, &mut replacement);
        replacement.push('>');
        replacement.push_str(&retained);
        replacement.push_str(&entries);
        replacement.push_str("</table:database-ranges>");
        xml.replace_range(start..start + reader.pos(), &replacement);
    } else if !entries.is_empty() {
        let at = xml.find("<table:data-pilot-tables").or_else(|| xml.rfind("</office:spreadsheet>"))
            .ok_or("Spreadsheet body missing")?;
        xml.insert_str(at, &format!("<table:database-ranges>{entries}</table:database-ranges>"));
    }
    Ok(xml)
}

fn subtotal_rules_xml(settings: &SubtotalSettings) -> String {
    let mut output = String::from("<table:subtotal-rules table:bind-styles-to-content=\"false\"");
    if settings.case_sensitive {
        attr("table:case-sensitive", "true", &mut output);
    }
    output.push_str("><table:sort-groups");
    if !settings.ascending {
        attr("table:order", "descending", &mut output);
    }
    output.push_str("/>");
    let first = settings.result_area.c1;
    let functions = ["average", "countnums", "count", "max", "min", "product", "stdev", "stdevp", "sum", "var", "varp"];
    for rule in &settings.rules {
        output.push_str("<table:subtotal-rule");
        attr("table:group-by-field-number", &(rule.group - first).to_string(), &mut output);
        output.push('>');
        for &(column, code) in &rule.columns {
            output.push_str("<table:subtotal-field");
            attr("table:field-number", &(column - first).to_string(), &mut output);
            attr("table:function", functions[code as usize - 1], &mut output);
            output.push_str("/>");
        }
        output.push_str("</table:subtotal-rule>");
    }
    output.push_str("</table:subtotal-rules>");
    output
}

struct DatabaseRangeUpdate {
    source: Area,
    range: Area,
    body: String,
    original_name: Option<String>,
}

fn write_database_range(out: &mut String, wb: &Workbook, update: &DatabaseRangeUpdate,
    attrs: &str, inner: &str, name: Option<&str>,
    child: &str, insert_before: &[&str],
) -> Result<(), String> {
    start_tag("table:database-range", attrs, &|key| key == "table:target-range-address", out);
    if let Some(name) = name {
        attr("table:name", name, out);
    }
    let mut target = String::new();
    address(wb, &update.range, &mut target);
    attr("table:target-range-address", &target, out);
    out.push('>');
    write_database_child(inner, child, &update.body, Some(insert_before), out)?;
    out.push_str("</table:database-range>");
    Ok(())
}

fn has_in_place_filter(inner: &str) -> Result<bool, String> {
    let mut reader = Reader::new(inner);
    while let Some(event) = reader.next()? {
        if let Ev::Start { name, attrs, empty } = event {
            if name == "table:filter" {
                return Ok(xml::attr(attrs, "table:target-range-address").is_none());
            }
            if !empty { reader.skip()?; }
        }
    }
    Ok(false)
}

fn apply_database_range_updates(mut xml: String, wb: &Workbook, updates: &[DatabaseRangeUpdate],
    prefix: &str, child: &str, insert_before: &[&str],
) -> Result<String, String> {
    if updates.is_empty() {
        return Ok(xml);
    }
    let mut used = vec![false; updates.len()];
    let mut entries = String::new();
    let mut saved_section = None;
    if let Some(start) = xml.find("<table:database-ranges") {
        let body = &xml[start..];
        let mut reader = Reader::new(body);
        let Some(Ev::Start { attrs, empty, .. }) = reader.next()? else {
            return Err("Invalid database ranges".into());
        };
        start_tag("table:database-ranges", attrs, &|_| false, &mut entries);
        entries.push('>');
        let mut copied = reader.pos();
        if !empty {
            loop {
                let next = reader.pos();
                match reader.next()?.ok_or("Unterminated database ranges")? {
                    Ev::Start { name: "table:database-range", attrs, empty } => {
                        let inner_start = reader.pos();
                        if !empty { reader.skip()?; }
                        if let Some(area) = database_area(attrs, wb) {
                            let name = xml::attr(attrs, "table:name");
                            if let Some(index) = updates.iter().enumerate().position(|(index, update)| {
                                !used[index] && update.source == area && update.original_name.as_deref()
                                    .is_none_or(|original| name.as_deref() == Some(original))
                            }) {
                                let end = reader.pos();
                                let inner = element_body(body, inner_start, end, empty);
                                if child == "table:filter" && has_in_place_filter(inner)? { continue; }
                                entries.push_str(&body[copied..next]);
                                write_database_range(&mut entries, wb, &updates[index], attrs, inner, None, child, insert_before)?;
                                used[index] = true;
                                copied = end;
                            }
                        }
                    }
                    Ev::End { name: "table:database-ranges" } => {
                        entries.push_str(&body[copied..next]);
                        break;
                    }
                    _ => {}
                }
            }
        }
        saved_section = Some(start..start + reader.pos());
    } else {
        entries.push_str("<table:database-ranges>");
    }
    let mut next_name = 1;
    for (update, found) in updates.iter().zip(used) {
        if found { continue; }
        let name = loop {
            let name = format!("{prefix}{next_name}");
            next_name += 1;
            if !wb.database_range_names.iter().any(|used| used.eq_ignore_ascii_case(&name)) {
                break name;
            }
        };
        write_database_range(&mut entries, wb, update, "", "", Some(&name), child, insert_before)?;
    }
    entries.push_str("</table:database-ranges>");
    if let Some(section) = saved_section {
        xml.replace_range(section, &entries);
    } else {
        let at = xml.find("<table:data-pilot-tables").or_else(|| xml.rfind("</office:spreadsheet>"))
            .ok_or("Spreadsheet body missing")?;
        xml.insert_str(at, &entries);
    }
    Ok(xml)
}

fn apply_subtotal_settings(xml: String, wb: &Workbook) -> Result<String, String> {
    let updates: Vec<_> = wb.subtotal_settings.iter().map(|settings| DatabaseRangeUpdate {
        source: settings.database_area, range: settings.result_area, body: subtotal_rules_xml(settings), original_name: None,
    }).collect();
    apply_database_range_updates(xml, wb, &updates, "HartOffice_Subtotals_", "table:subtotal-rules", &[])
}

fn apply_filter_output_settings(xml: String, wb: &Workbook) -> Result<String, String> {
    let updates: Vec<_> = wb.filter_outputs.iter().filter(|output| output.modified).map(|output| {
        let mut destination = String::new();
        let area = output.destination;
        address(wb, &Area { r2: area.r1, c2: area.c1, ..area }, &mut destination);
        DatabaseRangeUpdate { source: output.source, range: output.source,
            body: filter_condition_xml(&output.criteria, Some(&destination), output.skip_duplicates, output.automatic),
            original_name: (!output.criteria.name.is_empty()).then(|| output.criteria.name.clone()) }
    }).collect();
    let xml = apply_database_range_updates(xml, wb, &updates, "HartOffice_FilterOutput_", "table:filter", &["table:sort", "table:subtotal-rules"])?;
    write_filter_output_ranges(xml, wb)
}

fn write_filter_output_ranges(mut xml: String, wb: &Workbook) -> Result<String, String> {
    let mut reports: Vec<_> = wb.filter_outputs.iter().enumerate().filter_map(|(index, output)| {
        (output.modified && !wb.filter_outputs[index + 1..].iter().any(|later| later.destination.same_start(output.destination)))
            .then_some(output)
    }).collect();
    if reports.is_empty() { return Ok(xml); }
    let start = xml.find("<table:database-ranges").ok_or("Saved database ranges are missing.")?;
    let content = &xml[start..];
    let mut reader = Reader::new(content);
    reader.next()?;
    let mut copied = 0;
    let mut replacement = String::new();
    loop {
        let next = reader.pos();
        match reader.next()?.ok_or("Unterminated database ranges")? {
            Ev::Start { name: "table:database-range", attrs, empty } => {
                let begin = reader.pos();
                if !empty { reader.skip()?; }
                let end = reader.pos();
                let inner = element_body(content, begin, end, empty);
                if !is_plain_database_range(attrs, inner) { continue; }
                let Some(area) = database_area(attrs, wb) else { continue };
                if let Some(index) = reports.iter().position(|output| output.original_destination == Some(area)
                    || (output.original_destination.is_none() && output.destination == area))
                {
                    let filter = reports.remove(index);
                    replacement.push_str(&content[copied..next]);
                    write_plain_database_range(wb, filter.destination, attrs, &mut replacement);
                    copied = end;
                }
            }
            Ev::End { name: "table:database-ranges" } => {
                replacement.push_str(&content[copied..next]);
                for output in reports {
                    write_plain_database_range(wb, output.destination, "", &mut replacement);
                }
                replacement.push_str(&content[next..reader.pos()]);
                break;
            }
            _ => {}
        }
    }
    xml.replace_range(start..start + reader.pos(), &replacement);
    Ok(xml)
}

fn write_plain_database_range(wb: &Workbook, area: Area, attrs: &str, out: &mut String) {
    start_tag("table:database-range", attrs, &|key| key == "table:target-range-address", out);
    let mut range = String::new();
    address(wb, &area, &mut range);
    attr("table:target-range-address", &range, out);
    out.push_str("/>");
}

/// The generated ODS becomes the source for future edits. Keep its
/// original note anchors for navigation, transfers and separate exports.
pub(crate) fn adopt_excel_notes(wb:&mut Workbook){
    for (key,note) in std::mem::take(&mut wb.imported_notes) {
        let (sheet,r,c)=((key>>32) as u16,(key&0xfffff) as u32,((key>>20)&0xfff) as u32);
        let mut raw=String::new();
        write_comment(&note.text,Some(&note.author),&mut raw);
        let sh=&mut wb.sheets[sheet as usize];
        sh.saved_notes.insert(key,std::rc::Rc::new(crate::workbook::SavedNote{key,text:note.text,xml:raw}));
        sh.imported_notes.push(Area{sheet,r1:r,r2:r,c1:c,c2:c});
    }
}

fn write_comment(text: &str, author: Option<&str>, out: &mut String) {
    if !text.is_empty() || author.is_some() {
        out.push_str("<office:annotation>");
        if let Some(author) = author {
            out.push_str("<dc:creator>");
            xml::escape(author, out);
            out.push_str("</dc:creator>");
        }
        write_text(text, out);
        out.push_str("</office:annotation>");
    }
}

pub(crate) fn transferred_comment(edit: &mut crate::workbook::CommentEdit) -> Result<(), String> {
    let Some(source) = &edit.source else { return Ok(()); };
    if edit.text == source.text { return Ok(()); }
    let mut xml = String::new();
    update_comment(&source.xml, edit, &mut xml)?;
    edit.source = Some(std::rc::Rc::new(crate::workbook::SavedNote {
        key:source.key, text:edit.text.clone(), xml,
    }));
    Ok(())
}

fn update_comment(inner: &str, edit: &crate::workbook::CommentEdit, annotation: &mut String) -> Result<String, String> {
    let mut reader = Reader::new(inner);
    let mut kept = String::new();
    let mut copied = 0;
    loop {
        let start = reader.pos();
        let Some(event) = reader.next()? else { break };
        if let Ev::Start { name, attrs, empty } = event {
            let body = reader.pos();
            if !empty {
                reader.skip()?;
            }
            if name == "office:annotation" {
                if edit.preserve_metadata && annotation.is_empty() && !edit.text.is_empty() {
                    start_tag(name, attrs, &|_| false, annotation);
                    annotation.push('>');
                    let contents = element_body(inner, body, reader.pos(), empty);
                    let mut children = Reader::new(contents);
                    loop {
                        let start = children.pos();
                        let Some(child) = children.next()? else { break };
                        if let Ev::Start { name, empty, .. } = child {
                            if !empty { children.skip()?; }
                            if !name.starts_with("text:") {
                                annotation.push_str(&contents[start..children.pos()]);
                            }
                        }
                    }
                    write_text(&edit.text, annotation);
                    annotation.push_str("</office:annotation>");
                }
                kept.push_str(&inner[copied..start]);
                copied = reader.pos();
            }
        }
    }
    kept.push_str(&inner[copied..]);
    if annotation.is_empty() {
        write_comment(&edit.text, None, annotation);
    }
    Ok(kept)
}

// Writes one sheet from the model alone (no formatting beyond this writer's own styles).
type SheetCell<'a> = (u32, u32, Option<&'a Cell>);

// A name edit must leave unrelated expressions, named print ranges and
// sheet-level names in place. Structural address rewriting runs first.
fn patch_names(content:String, wb:&Workbook) -> Result<String,String> {
    if wb.edited_names.is_empty() { return Ok(content); }
    let mut reader=Reader::new(&content);
    let mut out=String::new();
    let mut copied=0;
    let mut block=false;
    let mut insert=None;
    let mut remaining=wb.edited_names.clone();
    loop {
        let start=reader.pos();
        let Some(event)=reader.next()? else {break};
        match event {
            Ev::Start {name:"table:table",empty:false,..} => reader.skip()?,
            Ev::Start {name:"table:named-expressions",empty,..} => {
                block=!empty;
                if empty {
                    out.push_str(&content[copied..start]);
                    copied=reader.pos();
                }
            }
            Ev::Start {name:"table:named-range",attrs,empty} if block => {
                let Some(label)=xml::attr(attrs,"table:name") else {continue};
                let key=label.to_uppercase();
                if !remaining.remove(&key) {continue;}
                if !empty { reader.skip()?; }
                out.push_str(&content[copied..start]);
                if let Some(area)=wb.named(&label) {
                    let mut target=String::new();
                    address(wb,&area,&mut target);
                    start_tag("table:named-range",attrs,&|k| k=="table:cell-range-address",&mut out);
                    attr("table:cell-range-address",&target,&mut out);
                    out.push_str("/>");
                }
                copied=reader.pos();
            }
            Ev::End {name:"table:named-expressions"} if block => {
                block=false;
                out.push_str(&content[copied..start]);
                insert=Some(out.len());
                copied=start;
            }
            _ => {}
        }
    }
    out.push_str(&content[copied..]);
    let mut added=String::new();
    for (name,a) in &wb.names {
        if !remaining.contains(&name.to_uppercase()) {continue;}
        let (mut base,mut target)=(String::new(),String::new());
        address(wb,&Area {r2:a.r1,c2:a.c1,..*a},&mut base);
        address(wb,a,&mut target);
        added.push_str("<table:named-range");
        attr("table:name",name,&mut added);
        attr("table:base-cell-address",&base,&mut added);
        attr("table:cell-range-address",&target,&mut added);
        added.push_str("/>");
    }
    if !added.is_empty() {
        if let Some(at)=insert { out.insert_str(at,&added); }
        else {
            let at=out.rfind("</office:spreadsheet>").ok_or("Missing spreadsheet body for named ranges.")?;
            out.insert_str(at,&format!("<table:named-expressions>{added}</table:named-expressions>"));
        }
    }
    Ok(out)
}

/// Package members can be shared between frames. Editing a bitmap must
/// never silently change another image or a chart's replacement graphic.
pub(crate) fn unique_picture(source:&Original,sheet:u16,path:&str)->Result<Vec<u8>,String> {
    let pkg=zip::Zip::open(&source.package)?;
    let mut found=false;
    for part in ["content.xml","styles.xml"] {
        let Some(data)=pkg.read(part,MAX_XML)? else {continue};
        let text=std::str::from_utf8(&data).map_err(|_|"Invalid drawing XML.")?;
        let mut rd=Reader::new(text);
        let mut index=0usize;
        let mut inside=false;
        let mut frame=false;
        let mut image=false;
        let mut other=false;
        while let Some(ev)=rd.next()? {
            match ev {
                Ev::Start{name,attrs,empty}=>{
                    if name=="table:table" {inside=!empty && part=="content.xml" && index==sheet as usize;index+=1;}
                    if name=="draw:frame" {
                        if frame{return Err("Nested picture frames cannot be filtered.".into());}
                        frame=!empty;other=false;image=false;
                    }
                    if matches!(name,"draw:object"|"draw:object-ole"|"draw:plugin") {other=true;}
                    if let Some(href)=xml::attr(attrs,"xlink:href") {
                        if href.strip_prefix("./").unwrap_or(&href)==path {
                            if found || name!="draw:image" || !frame || !inside {
                                return Err("Choose a picture used in only one frame on this sheet.".into());
                            }
                            image=true;
                            found=true;
                        }
                    }
                }
                Ev::End{name:"table:table"}=>inside=false,
                Ev::End{name:"draw:frame"}=>{
                    if image && other{return Err("A preview of an embedded object cannot be filtered.".into());}
                    frame=false;
                }
                _=>{}
            }
        }
    }
    if !found || pkg.names().filter(|n|*n==path).count()!=1 {return Err("The picture could not be identified uniquely.".into());}
    pkg.read(path,8<<20)?.ok_or_else(||"Missing embedded picture.".into())
}

fn write_picture(wb:&Workbook,key:u64,out:&mut String) {
    if let Some(pic)=wb.pictures.get(&key) {
        out.push_str(r#"<draw:frame xmlns:draw="urn:oasis:names:tc:opendocument:xmlns:drawing:1.0" xmlns:svg="urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0" xmlns:xlink="http://www.w3.org/1999/xlink" svg:x="0mm" svg:y="0mm""#);
        attr("draw:name",&pic.path,out);
        attr("svg:width",&format!("{}mm",pic.width as f64/100.0),out);
        attr("svg:height",&format!("{}mm",pic.height as f64/100.0),out);
        out.push_str(r#"><draw:image xlink:type="simple" xlink:show="embed" xlink:actuate="onLoad""#);
        attr("xlink:href",&pic.path,out);
        out.push_str("/>");
        if !pic.title.is_empty() {
            out.push_str("<svg:title>");
            xml::escape(&pic.title,out);
            out.push_str("</svg:title>");
        }
        if !pic.description.is_empty() {
            out.push_str("<svg:desc>");
            xml::escape(&pic.description,out);
            out.push_str("</svg:desc>");
        }
        out.push_str("</draw:frame>");
    }
}

fn add_picture_manifest(xml:&mut String, wb:&Workbook) -> Result<(),String> {
    if wb.pictures.is_empty() {return Ok(());}
    let at=xml.rfind("</manifest:manifest>").ok_or("Missing manifest for pictures.")?;
    let mut entries=String::new();
    for p in wb.pictures.values() {
        entries.push_str("<manifest:file-entry");
        attr("manifest:full-path",&p.path,&mut entries);
        attr("manifest:media-type",p.media,&mut entries);
        entries.push_str("/>");
    }
    xml.insert_str(at,&entries);
    Ok(())
}

fn print_range_attr(wb: &Workbook, sheet: usize, out: &mut String) {
    if let Some(Some(range)) = wb.print_areas.get(&(sheet as u16)) {
        let mut target = String::new();
        address(wb, range, &mut target);
        if let Some(extra)=wb.extra_print_areas.get(&(sheet as u16)) {
            for a in extra {
                target.push(' ');
                address(wb,a,&mut target);
            }
        }
        attr("table:print-ranges", &target, out);
        attr("table:print", "true", out);
    }
}

fn write_table(wb: &Workbook, sheet: usize, prefix: &str, out: &mut String) {
    let sh = &wb.sheets[sheet];
    out.push_str("<table:table");
    attr("table:name", &sh.name, out);
    print_range_attr(wb,sheet,out);
    if sh.protected {
        attr("table:protected", "true", out);
        if let Some(key) = &sh.protection_key {
            attr("table:protection-key", key, out);
        }
    }
    out.push('>');
    let (_, used_cols) = sh.extent();
    out.push_str(&format!("<table:table-column table:number-columns-repeated=\"{}\"/>", used_cols.max(1)));

    let mut cells: Vec<SheetCell<'_>> = Vec::new();
    for (c, col) in sh.cols.iter().enumerate() {
        cells.extend(col.rows.iter().zip(&col.cells).map(|(r, cell)| (*r, c as u32, Some(cell))));
    }
    for (&key, comment) in &wb.comments {
        let (r, c) = ((key & 0xfffff) as u32, ((key >> 20) & 0xfff) as u32);
        if key >> 32 == sheet as u64 && !comment.text.is_empty() && sh.get(r, c).is_none() {
            cells.push((r, c, None));
        }
    }
    for (&key, rule) in &wb.validations {
        let (r, c) = ((key & 0xfffff) as u32, ((key >> 20) & 0xfff) as u32);
        if key >> 32 == sheet as u64 && !rule.condition.is_empty() && sh.get(r, c).is_none()
            && !wb.comments.get(&key).is_some_and(|comment| !comment.text.is_empty()) {
            cells.push((r, c, None));
        }
    }
    for &key in wb.imported_cell_styles.keys().chain(wb.imported_notes.keys()
        .filter(|key| !wb.imported_cell_styles.contains_key(*key))) {
        let (r, c) = ((key & 0xfffff) as u32, ((key >> 20) & 0xfff) as u32);
        if key >> 32 == sheet as u64 && sh.get(r, c).is_none() {
            cells.push((r, c, None));
        }
    }
    for key in wb.formatted_cells().map(|(k,_)|k).chain(wb.pictures.keys().copied()) {
        let (r, c) = ((key & 0xfffff) as u32, ((key >> 20) & 0xfff) as u32);
        if key >> 32 == sheet as u64 && sh.get(r, c).is_none() {
            cells.push((r, c, None));
        }
    }
    cells.sort_by_key(|x| (x.0, x.1));
    cells.dedup_by_key(|x| (x.0, x.1));

    let ranges = wb.merged_ranges(sheet as u16);
    let next_row = if ranges.is_empty() {
        let mut next = 0;
        let mut offset = 0;
        while offset < cells.len() {
            let row = cells[offset].0;
            if row > next {
                write_empty_rows(row - next, out);
            }
            let end = offset + cells[offset..].partition_point(|cell| cell.0 == row);
            out.push_str("<table:table-row>");
            write_plain_cells(wb, sheet as u16, &cells[offset..end], prefix, out);
            out.push_str("</table:table-row>");
            offset = end;
            next = row + 1;
        }
        next
    } else {
        write_merged_rows(wb, sheet as u16, &cells, &ranges, prefix, out)
    };
    let last_sized_row = wb.heights.keys().filter(|(index, _)| *index as usize == sheet)
        .map(|(_, row)| row + 1).max().unwrap_or(0);
    let last_hidden_row = wb.row_visibility.iter().filter(|edit| edit.sheet as usize == sheet && edit.hidden)
        .map(|edit| edit.end).max().unwrap_or(0);
    let layout_end = last_sized_row.max(last_hidden_row);
    if layout_end > next_row {
        write_empty_rows(layout_end - next_row, out);
    } else if next_row == 0 {
        out.push_str("<table:table-row><table:table-cell/></table:table-row>");
    }
    out.push_str("</table:table>");
}

fn write_empty_rows(count: u32, out: &mut String) {
    out.push_str(&format!("<table:table-row table:number-rows-repeated=\"{count}\"><table:table-cell/></table:table-row>"));
}

#[derive(Default)]
struct CellLayout {
    repeated: u32,
    covered: bool,
    merge: Option<Area>,
}

fn excel_currency(symbol:char)->(&'static str,&'static str,&'static str){
    match symbol {
        '£'=>("GBP","en","GB"),
        '€'=>("EUR","en","IE"),
        '¥'=>("JPY","ja","JP"),
        _=>("USD","en","US"),
    }
}

fn write_sheet_cell(wb: &Workbook, key: u64, cell: Option<&Cell>, prefix: &str, layout: CellLayout, out: &mut String) {
    let tag = if layout.covered { "table:covered-table-cell" } else { "table:table-cell" };
    out.push('<');
    out.push_str(tag);
    repeat_attr("table:number-columns-repeated", layout.repeated, out);
    if let Some(area) = layout.merge {
        repeat_attr("table:number-columns-spanned", area.c2 - area.c1 + 1, out);
        repeat_attr("table:number-rows-spanned", area.r2 - area.r1 + 1, out);
    }
    validation_attr(wb, key, out);
    let appearance = imported_style_key(wb, key, cell);
    let direct = wb.format_at(key);
    if let Some((name, _)) = direct {
        attr("table:style-name", name, out);
    } else if let Some((index, format)) = appearance {
        attr("table:style-name", &format!("ow_excel_{index}_{format}"), out);
    }
    let start = out.len();
    if let Some(cell) = cell {
        let number=if let Some((_,xml))=direct{
            authored_number(xml)
        }else{
            appearance.and_then(|(index,_)|wb.imported_appearances[index].as_ref()?.precision?.3)
                .map(|symbol|(Fmt::Currency,Some(excel_currency(symbol).0)))
        };
        write_cell(wb, cell, prefix, direct.is_none() && appearance.is_none(), number, out);
    } else {
        out.push('>');
    }
    if wb.imported_notes.contains_key(&key) || wb.comments.contains_key(&key) {
        let mut annotation = String::new();
        if let Some(note) = wb.imported_notes.get(&key) {
            write_comment(&note.text, (!note.author.is_empty()).then_some(note.author.as_str()), &mut annotation);
        } else if let Some(edit) = wb.comments.get(&key) {
            if let Some(source) = &edit.source {
                annotation.push_str(&source.xml);
            } else {
                write_comment(&edit.text, None, &mut annotation);
            }
        }
        if let Some(close) = out[start..].find('>') {
            out.insert_str(start + close + 1, &annotation);
        }
    }
    write_picture(wb,key,out);
    out.push_str("</");
    out.push_str(tag);
    out.push('>');
}

fn imported_style_key(wb: &Workbook, key: u64, cell: Option<&Cell>) -> Option<(usize, &'static str)> {
    let index = *wb.imported_cell_styles.get(&key)?;
    let appearance = wb.imported_appearances.get(index)?.as_ref()?;
    let format = match cell {
        Some(Cell::Num(_, fmt)) => *fmt,
        Some(Cell::Formula(id)) => wb.formulas[*id as usize].fmt,
        _ => appearance.format,
    };
    Some((index, match format {
        Fmt::General => "general",
        Fmt::Bool => "bool",
        Fmt::Date => "date",
        Fmt::DateTime => "datetime",
        Fmt::Time => "time",
        Fmt::Percent => "percent",
        Fmt::Currency => "currency",
    }))
}

fn write_imported_cell_styles(wb: &Workbook, out: &mut String) {
    let styles: std::collections::BTreeSet<_> = wb.imported_cell_styles.keys().filter_map(|&key| {
        let sheet = (key >> 32) as u16;
        let row = (key & 0xfffff) as u32;
        let col = ((key >> 20) & 0xfff) as u32;
        imported_style_key(wb, key, wb.cell(sheet, row, col))
    }).collect();
    for (index, format) in styles {
        let appearance = wb.imported_appearances[index].as_ref().expect("an imported cell style");
        let custom=format!("ow_excel_num_{index}_{format}");
        if let Some((places,group,percent,currency))=appearance.precision{
            let tag=if currency.is_some(){"currency-style"}else if percent{"percentage-style"}else{"number-style"};
            let prefix=currency.map(|c|{
                let (_,language,country)=excel_currency(c);
                format!(r#"<number:currency-symbol number:language="{language}" number:country="{country}">{c}</number:currency-symbol>"#)
            }).unwrap_or_default();
            let unit=if percent{"<number:text>%</number:text>"}else{""};
            out.push_str(&format!(r#"<number:{tag} style:name="{custom}">{prefix}<number:number number:min-integer-digits="1" number:decimal-places="{places}" number:grouping="{group}"/>{unit}</number:{tag}>"#));
        }
        out.push_str(r#"<style:style style:family="table-cell" style:parent-style-name="Default""#);
        attr("style:name", &format!("ow_excel_{index}_{format}"), out);
        if appearance.precision.is_some(){
            attr("style:data-style-name",&custom,out);
        } else if format != "general" {
            attr("style:data-style-name", &format!("owN_{format}"), out);
        }
        out.push('>');
        let alignment = appearance.alignment.as_ref();
        if appearance.unlocked || appearance.background.is_some() || alignment.is_some() || appearance.borders.iter().any(Option::is_some) {
            out.push_str("<style:table-cell-properties");
            if appearance.unlocked {attr("style:cell-protect","none",out);}
            for (side,line) in ["left","right","top","bottom"].iter().zip(&appearance.borders) {
                if let Some(line)=line{attr(&format!("fo:border-{side}"),line,out);}
            }
            if let Some(background) = &appearance.background {
                attr("fo:background-color", background, out);
            }
            if let Some(alignment) = alignment {
                if alignment.horizontal.is_some() { attr("style:text-align-source", "fix", out); }
                if let Some(vertical) = alignment.vertical { attr("style:vertical-align", vertical, out); }
                if let Some(wrap) = alignment.wrap { attr("fo:wrap-option", if wrap { "wrap" } else { "no-wrap" }, out); }
                if let Some(shrink) = alignment.shrink { attr("style:shrink-to-fit", if shrink { "true" } else { "false" }, out); }
                if let Some(angle) = alignment.rotation { attr("style:rotation-angle", &angle.to_string(), out); }
            }
            out.push_str("/>");
        }
        if let Some(horizontal) = alignment.and_then(|style| style.horizontal) {
            out.push_str("<style:paragraph-properties");
            attr("fo:text-align", horizontal, out);
            out.push_str("/>");
        }
        if let Some(font) = &appearance.font {
            out.push_str("<style:text-properties");
            if !font.name.is_empty() {
                attr("fo:font-family", &font.name, out);
            }
            attr("fo:font-size", &format!("{}pt", font.points), out);
            if font.bold { attr("fo:font-weight", "bold", out); }
            if font.italic { attr("fo:font-style", "italic", out); }
            if font.underline>0 {
                attr("style:text-underline-style","solid",out);
                attr("style:text-underline-type",if font.underline==2{"double"}else{"single"},out);
            }
            if font.strike {attr("style:text-line-through-style","solid",out);}
            if let Some(foreground) = &font.foreground { attr("fo:color", foreground, out); }
            out.push_str("/>");
        }
        out.push_str("</style:style>");
    }
}

fn write_plain_cells(wb: &Workbook, sheet: u16, cells: &[SheetCell<'_>], prefix: &str, out: &mut String) {
    let mut next_col = 0;
    for &(row, col, cell) in cells {
        if col > next_col {
            out.push_str(&format!("<table:table-cell table:number-columns-repeated=\"{}\"/>", col - next_col));
        }
        write_sheet_cell(wb, crate::workbook::cell_key(sheet, row, col), cell, prefix, CellLayout::default(), out);
        next_col = col + 1;
    }
}

fn write_merged_rows(wb: &Workbook, sheet: u16, cells: &[SheetCell<'_>], merges: &[Area], prefix: &str, out: &mut String) -> u32 {
    let mut edges = vec![0];
    for &(row, _, _) in cells {
        if edges.last() != Some(&(row + 1)) {
            edges.extend([row, row + 1]);
        }
    }
    let mut merges = merges.to_vec();
    merges.sort_unstable_by_key(|area| (area.r1, area.c1));
    for area in &merges {
        edges.extend([area.r1, area.r1 + 1, area.r2 + 1]);
    }
    edges.sort_unstable();
    edges.dedup();
    let (mut next_cell, mut next_merge) = (0, 0);
    let mut active = Vec::<Area>::new();
    for pair in edges.windows(2) {
        let (row, repeats) = (pair[0], pair[1] - pair[0]);
        active.retain(|area| area.r2 >= row);
        let merge_end = next_merge + merges[next_merge..].partition_point(|area| area.r1 <= row);
        if merge_end != next_merge {
            active.extend_from_slice(&merges[next_merge..merge_end]);
            active.sort_unstable_by_key(|area| area.c1);
            next_merge = merge_end;
        }
        let cell_end = next_cell + cells[next_cell..].partition_point(|cell| cell.0 == row);
        let row_cells = &cells[next_cell..cell_end];
        next_cell = cell_end;
        if active.is_empty() && row_cells.is_empty() {
            write_empty_rows(repeats, out);
            continue;
        }
        out.push_str("<table:table-row");
        repeat_attr("table:number-rows-repeated", repeats, out);
        out.push('>');
        if active.is_empty() {
            write_plain_cells(wb, sheet, row_cells, prefix, out);
        } else {
            write_merged_cells(wb, sheet, row, row_cells, &active, prefix, out);
        }
        out.push_str("</table:table-row>");
    }
    edges.last().copied().unwrap_or(0)
}

fn write_merged_cells(wb: &Workbook, sheet: u16, row: u32, cells: &[SheetCell<'_>],
    merges: &[Area], prefix: &str, out: &mut String,
) {
    let mut edges = vec![0];
    for &(_, col, _) in cells {
        edges.extend([col, col + 1]);
    }
    for area in merges {
        edges.extend([area.c1, area.c2 + 1]);
        if row == area.r1 { edges.push(area.c1 + 1); }
    }
    edges.sort_unstable();
    edges.dedup();
    let mut active = 0;
    for pair in edges.windows(2) {
        let col = pair[0];
        while merges.get(active).is_some_and(|area| area.c2 < col) {
            active += 1;
        }
        let span = merges.get(active).filter(|area| area.c1 <= col);
        let anchor = span.filter(|area| area.r1 == row && area.c1 == col).copied();
        let layout = CellLayout { repeated: pair[1] - col, covered: span.is_some() && anchor.is_none(), merge: anchor };
        let cell = cells.binary_search_by_key(&col, |cell| cell.1).ok().and_then(|index| cells[index].2);
        write_sheet_cell(wb, crate::workbook::cell_key(sheet, row, col), cell, prefix, layout, out);
    }
}

// Attributes, closing '>' and text of a cell; `with_result` is false when the engine's
// result for a formula should not be stored (it uses something not supported here).
// Native array formulas belong to the anchor. The other cells carry only results.
fn write_formula_attributes(wb: &Workbook, fc: &FCell, prefix: &str, out: &mut String) {
    if let Some(array) = wb.native_arrays.iter().find(|array| {
        let a = array.area;
        a.sheet == fc.sheet && (if array.evaluated { a.contains(fc.row, fc.col) }
        else { (fc.row, fc.col) == (a.r1, a.c1) })
    }) {
        let area = array.area;
        if (fc.row, fc.col) != (area.r1, area.c1) {
            return;
        }
        attr("table:number-matrix-rows-spanned", &(area.r2 - area.r1 + 1).to_string(), out);
        attr("table:number-matrix-columns-spanned", &(area.c2 - area.c1 + 1).to_string(), out);
    }
    let body = wb.formula_text(fc, true);
    // Native pivot error cells have a formula namespace and a literal error, without '='.
    let prefix = if body == "#VALUE!" && matches!(prefix, "of:=" | "oooc:=") {
        prefix.trim_end_matches('=')
    } else {
        prefix
    };
    attr("table:formula", &format!("{prefix}{body}"), out);
}

// Calc uses the ODF value type as well as the number style. Preserve the
// fractional part of a date serial even when the style shows only the day.
fn authored_number(xml: &str) -> Option<(Fmt, Option<&'static str>)> {
    if xml.contains("<number:currency-style") {
        let iso = if xml.contains(">£<") { "GBP" } else if xml.contains(">€<") { "EUR" }
            else if xml.contains(">¥<") { "JPY" } else { "USD" };
        Some((Fmt::Currency, Some(iso)))
    } else if xml.contains("<number:percentage-style") { Some((Fmt::Percent, None)) }
    else if xml.contains("<number:date-style") { Some((Fmt::DateTime, None)) }
    else if xml.contains("<number:time-style") { Some((Fmt::Time, None)) }
    else if xml.contains("<number:number-style") { Some((Fmt::General, None)) }
    else { None }
}

fn write_cell(wb: &Workbook, cell: &Cell, prefix: &str, style: bool,
    number: Option<(Fmt, Option<&str>)>, out: &mut String) {
    let write = |v: &Value, mut fmt: Fmt, out: &mut String| {
        if let (Value::Num(_), Some((kind, currency))) = (v, number) {
            fmt = kind;
            if let Some(code) = currency { attr("office:currency", code, out); }
        }
        write_value(v, fmt, wb.null_date, style, out);
    };
    match cell {
        Cell::Num(n, fmt) => write(&Value::Num(*n), *fmt, out),
        Cell::Text(s) => write_value(&Value::Text(s.clone()), Fmt::General, wb.null_date, style, out),
        Cell::Formula(f) => {
            let fc = &wb.formulas[*f as usize];
            write_formula_attributes(wb, fc, prefix, out);
            write(&fc.value, fc.fmt, out);
        }
    }
}

fn content_xml(wb: &Workbook) -> String {
    let mut out = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<office:document-content");
    out.push_str(NAMESPACES);
    if !wb.imported_cell_styles.is_empty() {
        out.push_str(" xmlns:fo=\"urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0\"");
    }
    if !wb.imported_notes.is_empty() {
        out.push_str(" xmlns:dc=\"http://purl.org/dc/elements/1.1/\"");
    }
    out.push_str("><office:automatic-styles>");
    out.push_str(STYLE_DEFS);
    write_imported_cell_styles(wb, &mut out);
    out.push_str("</office:automatic-styles>");
    out.push_str("<office:body><office:spreadsheet");
    if wb.structure_protected { attr("table:structure-protected", "true", &mut out); }
    out.push_str("><table:calculation-settings");
    write_matching(wb, &mut out);
    out.push_str("><table:null-date");
    let (y, m, d) = value::civil_from_days(wb.null_date);
    attr("table:date-value", &format!("{:04}-{:02}-{:02}", y, m, d), &mut out);
    out.push_str("/>");
    if let Some(iteration) = wb.iteration {
        write_iteration("", true, Some(iteration), &mut out);
    }
    out.push_str("</table:calculation-settings>");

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
            if let Some(&last) = wb.name_last_sheet.get(&name.to_uppercase()) {
                range.push_str(&base);
                range.push(':');
                address(wb, &Area { sheet: last, r1: area.r2, c1: area.c2, ..*area }, &mut range);
            } else {
                address(wb, area, &mut range);
            }
            attr("table:cell-range-address", &range, &mut out);
            out.push_str("/>");
        }
        out.push_str("</table:named-expressions>");
    }
    out.push_str("</office:spreadsheet></office:body></office:document-content>");
    add_validations(&mut out, wb);
    add_cell_formats(&mut out, wb);
    out
}

// Extract the sheet metadata consumed by the grid. Cell values remain in WebAssembly.
pub fn display_content(xml: &str) -> Result<Vec<u8>, String> {
    let xml = xml.strip_prefix('\u{feff}').unwrap_or(xml);
    let mut reader = Reader::new(xml);
    let mut output = String::new();
    let mut copied = 0;
    let mut previous: Option<DisplayRow> = None;
    loop {
        let start = reader.pos();
        let Some(event) = reader.next()? else { break };
        let Ev::Start { name: "table:table-row", attrs, empty } = event else { continue };
        let gap = &xml[copied..start];
        let row = DisplayRow::read(xml, &mut reader, attrs, empty)?;
        copied = reader.pos();
        if let Some(prev) = &mut previous {
            if gap.trim().is_empty() && prev.repeatable && row.repeatable
                && prev.tag == row.tag && prev.body == row.body
            {
                prev.count = prev.count.saturating_add(row.count);
                continue;
            }
            prev.write(&mut output);
        }
        output.push_str(gap);
        previous = Some(row);
    }
    if let Some(row) = previous {
        row.write(&mut output);
    }
    output.push_str(&xml[copied..]);
    Ok(output.into_bytes())
}

struct DisplayRow {
    tag: String,
    body: String,
    count: u32,
    repeatable: bool,
}

impl DisplayRow {
    fn read(xml: &str, reader: &mut Reader<'_>, attrs: &str, empty: bool) -> Result<Self, String> {
        let mut tag = String::new();
        let repeat_attr = "table:number-rows-repeated";
        start_tag("table:table-row", attrs, &|key| key == repeat_attr, &mut tag);
        let count = xml::attr(attrs, repeat_attr).and_then(|v| v.parse::<u32>().ok()).unwrap_or(1).max(1);
        let mut row = Self { tag, body: String::new(), count, repeatable: true };
        if empty {
            return Ok(row);
        }
        let mut plain = 0u32;
        loop {
            let start = reader.pos();
            match reader.next()?.ok_or("Incomplete display row")? {
                Ev::End { name: "table:table-row" } => break,
                Ev::Start { name: name @ ("table:table-cell" | "table:covered-table-cell"), attrs, empty } => {
                    let body_start = reader.pos();
                    let mut metadata = String::new();
                    if !empty {
                        loop {
                            let start = reader.pos();
                            match reader.next()?.ok_or("Incomplete display cell")? {
                                Ev::End { name: end } if end == name => break,
                                Ev::Start { name, empty, .. } => {
                                    if !empty {
                                        reader.skip()?;
                                    }
                                    if !name.starts_with("text:") {
                                        metadata.push_str(&xml[start..reader.pos()]);
                                    }
                                }
                                _ => {}
                            }
                        }
                    }
                    let keep = |key: &str| matches!(key,
                        "table:style-name" | "table:content-validation-name" | "office:currency" |
                        "table:number-rows-spanned" | "table:number-columns-spanned" |
                        "table:number-columns-repeated") || key.starts_with("xmlns");
                    let plain_cell = name == "table:table-cell" && metadata.is_empty()
                        && !xml::attrs(attrs).any(|(key, _)| keep(key) && key != "table:number-columns-repeated");
                    if plain_cell {
                        let count = xml::attr(attrs, "table:number-columns-repeated")
                            .and_then(|s| s.parse().ok()).unwrap_or(1u32).max(1);
                        plain = plain.saturating_add(count);
                        continue;
                    }
                    row.flush_plain(&mut plain);
                    if metadata.is_empty() {
                        start_tag(name, attrs, &|key| !keep(key), &mut row.body);
                        row.body.push_str("/>");
                        if xml::attr(attrs, "table:number-rows-spanned").is_some() {
                            row.repeatable = false;
                        }
                    } else {
                        // Keep local declarations needed by notes and drawing objects.
                        row.repeatable = false;
                        row.body.push_str(&xml[start..body_start]);
                        row.body.push_str(&metadata);
                        row.body.push_str("</");
                        row.body.push_str(name);
                        row.body.push('>');
                    }
                }
                Ev::Text(text) if text.trim().is_empty() => {}
                event => {
                    if matches!(event, Ev::Start { empty: false, .. }) {
                        reader.skip()?;
                    }
                    row.flush_plain(&mut plain);
                    row.repeatable = false;
                    row.body.push_str(&xml[start..reader.pos()]);
                }
            }
        }
        row.flush_plain(&mut plain);
        Ok(row)
    }

    fn flush_plain(&mut self, plain: &mut u32) {
        if *plain != 0 {
            self.body.push_str("<table:table-cell");
            repeat_attr("table:number-columns-repeated", *plain, &mut self.body);
            self.body.push_str("/>");
            *plain = 0;
        }
    }

    fn write(&self, out: &mut String) {
        out.push_str(&self.tag);
        repeat_attr("table:number-rows-repeated", self.count, out);
        if self.body.is_empty() {
            out.push_str("/>");
        } else {
            out.push('>');
            out.push_str(&self.body);
            out.push_str("</table:table-row>");
        }
    }
}

// Never mutate a shared source style. Clone just the attributes and
// properties of the edited line, changing only its leading page break.
fn break_style(name:&str,rows:bool,enabled:bool,source:Option<(&str,&str)>,out:&mut String)->Result<(),String>{
    let family=if rows {"table-row"} else {"table-column"};
    let property=if rows {"style:table-row-properties"} else {"style:table-column-properties"};
    let (attrs,inner)=source.unwrap_or(("",""));
    start_tag("style:style",attrs,&|k|matches!(k,"style:name"|"style:family"),out);
    attr("style:name",name,out);
    attr("style:family",family,out);
    out.push('>');
    let write=|attrs:&str,body:&str,out:&mut String|{
        start_tag(property,attrs,&|k|matches!(k,"fo:break-before"|"xmlns:fo"),out);
        attr("xmlns:fo","urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0",out);
        attr("fo:break-before",if enabled {"page"} else {"auto"},out);
        if body.is_empty() {out.push_str("/>");}
        else {out.push('>');out.push_str(body);out.push_str(&format!("</{property}>"));}
    };
    let mut rd=Reader::new(inner);
    loop {
        let pos=rd.pos();
        let Some(ev)=rd.next()? else {write("","",out);out.push_str(inner);break;};
        if let Ev::Start{name,attrs,empty}=ev {
            if name!=property {continue;}
            out.push_str(&inner[..pos]);
            let start=rd.pos();
            if !empty {rd.skip()?;}
            write(attrs,element_body(inner,start,rd.pos(),empty),out);
            out.push_str(&inner[rd.pos()..]);
            break;
        }
    }
    out.push_str("</style:style>");
    Ok(())
}

fn apply_page_breaks(xml:String,styles:&str,wb:&Workbook)->Result<String,String>{
    // Inserted lines inherit dimensions and formatting, but not manual
    // breaks. A repeated declaration may span old and new lines.
    let mut inserted=BTreeMap::new();
    if xml.contains("break-before") || styles.contains("break-before") {
        for op in wb.line_ops().iter().filter(|op|op.insert) {
            inserted.entry((op.sheet,op.rows)).or_insert_with(|| {
                let mut spans=Vec::new();
                let mut start=0;
                for run in layout(wb.line_ops(),op.sheet,op.rows) {
                    if let Run::New(n)=run {spans.push((start,start+n));}
                    start+=run.len();
                }
                spans
            });
        }
    }
    if wb.page_breaks.is_empty() && inserted.is_empty(){return Ok(xml);}
    let head=xml.split_once("<office:body").map_or(&xml[..],|v|v.0);
    let row_styles=style_templates(&[styles,head],"table-row")?;
    let col_styles=style_templates(&[styles,head],"table-column")?;
    let mut prefix=String::from("ow_break_");
    while xml.contains(&prefix) || styles.contains(&prefix){prefix.push('_');}
    let mut defs=String::new();
    let mut out=String::with_capacity(xml.len());
    let mut rd=Reader::new(&xml);
    let mut copied=0;
    let mut offsets=[0u32;2];
    let mut sheet=0u16;
    let mut inside=false;
    loop {
        let pos=rd.pos();
        let Some(event)=rd.next()? else {break;};
        match event {
            Ev::Start{name:"table:table",empty,..}=>{
                sheet+=1;
                inside=!empty;
                offsets=[0,0];
            }
            Ev::End{name:"table:table"}=>inside=false,
            Ev::Start{name,attrs,empty} if inside && matches!(name,"table:table-row"|"table:table-column")=>{
                let rows=name=="table:table-row";
                let repeat=if rows {"table:number-rows-repeated"} else {"table:number-columns-repeated"};
                let body=rd.pos();
                if !empty {rd.skip()?;}
                let begin=offsets[rows as usize];
                let end=begin.saturating_add(xml::attr(attrs,repeat).and_then(|n|n.parse::<u32>().ok()).unwrap_or(1).max(1));
                offsets[rows as usize]=end;
                let part=|count:u32,style:Option<&str>,out:&mut String|{
                    if count==0 {return;}
                    start_tag(name,attrs,&|k|k==repeat || (style.is_some() && k=="table:style-name"),out);
                    if let Some(value)=style {attr("table:style-name",value,out);}
                    repeat_attr(repeat,count,out);
                    if empty {out.push_str("/>");}
                    else {out.push('>');out.push_str(&xml[body..rd.pos()]);}
                };
                let mut edges=Vec::new();
                let owner=sheet-1;
                for (&(_,_,index),_) in wb.page_breaks.range((owner,rows,begin)..(owner,rows,end)) {
                    edges.extend([index,index+1]);
                }
                let templates=if rows {&row_styles} else {&col_styles};
                let template=xml::attr(attrs,"table:style-name").and_then(|id|templates.get(id.as_ref()).copied());
                let bands=inserted.get(&(owner,rows)).filter(|_|template.is_some_and(|(_,body)|body.contains("break-before")));
                if let Some(spans)=bands {
                    let first=spans.partition_point(|&(_,b)|b<=begin);
                    for &(a,b) in &spans[first..] {
                        if a>=end {break;}
                        edges.extend([a.max(begin),b.min(end)]);
                    }
                }
                if edges.is_empty() {continue;}
                edges.extend([begin,end]);
                edges.sort_unstable();
                edges.dedup();
                out.push_str(&xml[copied..pos]);
                for pair in edges.windows(2) {
                    let (index,n)=(pair[0],pair[1]-pair[0]);
                    let extra=bands.is_some_and(|spans|{
                        let i=spans.partition_point(|&(_,end)|end<=index);
                        spans.get(i).is_some_and(|&(start,_)|start<=index)
                    });
                    if let Some(enabled)=wb.page_breaks.get(&(owner,rows,index)).copied().or_else(||extra.then_some(false)) {
                        let label=format!("{prefix}{}_{}_{}",sheet,rows as u8,index);
                        break_style(&label,rows,enabled,template,&mut defs)?;
                        part(n,Some(&label),&mut out);
                    } else {part(n,None,&mut out);}
                }
                copied=rd.pos();
            }
            Ev::Start{name,empty:false,..} if SKIPPED.contains(&name)=>rd.skip()?,
            _=>{}
        }
    }
    out.push_str(&xml[copied..]);
    add_automatic_styles(&mut out,&defs);
    Ok(out)
}

// Split repeated declarations at print title boundaries without expanding the sheet.
fn apply_print_titles(mut xml:String,wb:&Workbook)->Result<String,String> {
    for rows in [false,true] {
        if !wb.print_titles.keys().any(|&(_,axis)|axis==rows) {continue;}
        let (tag,repeat,wrapper)=if rows {
            ("table:table-row","table:number-rows-repeated","table:table-header-rows")
        } else {
            ("table:table-column","table:number-columns-repeated","table:table-header-columns")
        };
        let mut out=String::with_capacity(xml.len());
        let mut rd=Reader::new(&xml);
        let mut copied=0;
        let mut sheet=0u16;
        let mut change=None;
        let mut offset=0u32;
        let mut insertion=None;
        let mut boundary=false;
        loop {
            let pos=rd.pos();
            let Some(event)=rd.next()? else {break;};
            match event {
                Ev::Start{name:"table:table",empty,..}=>{
                    change=if empty {None} else {wb.print_titles.get(&(sheet,rows)).copied()};
                    sheet+=1;
                    offset=0;
                    insertion=None;
                    boundary=false;
                }
                Ev::Start{name,..} | Ev::End{name} if change.is_some() && name==wrapper=>{
                    out.push_str(&xml[copied..pos]);
                    copied=rd.pos();
                }
                Ev::Start{name,attrs,empty} if name==tag && change.is_some()=>{
                    let inner=rd.pos();
                    if !empty {rd.skip()?;}
                    let count=xml::attr(attrs,repeat).and_then(|n|n.parse::<u32>().ok()).unwrap_or(1).max(1);
                    let end=offset.saturating_add(count);
                    if let Some(Some((first,last)))=change {
                        if offset<last && first<end {
                            out.push_str(&xml[copied..pos]);
                            while offset<end {
                                if offset==first {out.push_str(&format!("<{wrapper}>"));}
                                let next=if offset<first {first.min(end)} else if offset<last {last.min(end)} else {end};
                                start_tag(tag,attrs,&|key|key==repeat,&mut out);
                                repeat_attr(repeat,next-offset,&mut out);
                                if empty {out.push_str("/>");}
                                else {out.push('>');out.push_str(&xml[inner..rd.pos()]);}
                                if next==last {out.push_str(&format!("</{wrapper}>"));}
                                offset=next;
                            }
                            copied=rd.pos();
                        }
                    }
                    offset=end;
                    insertion=Some(rd.pos());
                }
                Ev::Start{name:"table:table-row",empty,..}=>{
                    if !rows && !boundary {insertion=Some(pos);boundary=true;}
                    if !empty {rd.skip()?;}
                }
                Ev::End{name:"table:table"} if change.is_some()=>{
                    if let Some(Some((first,last)))=change {
                        if offset<last {
                            let at=insertion.unwrap_or(pos).max(copied);
                            out.push_str(&xml[copied..at]);
                            copied=at;
                            let blank=|n:u32,buf:&mut String| {
                                buf.push('<');buf.push_str(tag);
                                repeat_attr(repeat,n,buf);
                                if rows {buf.push_str("><table:table-cell/></table:table-row>");}
                                else {buf.push_str("/>");}
                            };
                            if first>offset {blank(first-offset,&mut out);}
                            if first>=offset {out.push_str(&format!("<{wrapper}>"));}
                            blank(last-offset.max(first),&mut out);
                            out.push_str(&format!("</{wrapper}>"));
                        }
                    }
                    change=None;
                }
                Ev::Start{name,empty:false,..} if SKIPPED.contains(&name)=>rd.skip()?,
                _=>{}
            }
        }
        out.push_str(&xml[copied..]);
        xml=out;
    }
    Ok(xml)
}

fn apply_widths(xml: String, wb: &Workbook) -> Result<String, String> {
    let visibility_edits=wb.column_display();
    // Recreate outline boundaries on edited sheets only. The source must
    // contain plain column declarations and unadorned outline wrappers.
    let rebuild:std::collections::BTreeSet<_>=wb.column_outlines.iter()
        .filter(|g|g.authored || g.removed).map(|g|g.sheet).collect();
    let mut opens:BTreeMap<(u16,u32),Vec<_>>=BTreeMap::new();
    let mut closes:BTreeMap<(u16,u32),usize>=BTreeMap::new();
    for g in wb.column_outlines.iter().filter(|g|rebuild.contains(&g.sheet) && !g.removed) {
        opens.entry((g.sheet,g.start)).or_default().push(g);
        *closes.entry((g.sheet,g.end)).or_default()+=1;
    }
    for groups in opens.values_mut() { groups.sort_by_key(|g|g.level); }
    let mut group_index=0u32;
    if rebuild.is_empty() && wb.widths.is_empty() && wb.imported_hidden_columns.is_empty() && visibility_edits.is_empty() {
        return Ok(xml);
    }
    let mut prefix = String::from("ow_width_");
    while xml.contains(&prefix) {
        prefix.push('_');
    }
    let mut styles = String::new();
    let mut output = String::with_capacity(xml.len());
    let mut reader = Reader::new(&xml);
    let mut copied = 0;
    let mut sheet = 0u16;
    let mut column = 0u32;
    let mut in_columns = false;
    let mut last = 0u32;
    let mut declarations = |sheet: u16, start: u32, end: u32, attrs: &str, out: &mut String| {
        let mut c = start;
        while c < end {
            if let Some(groups)=opens.get(&(sheet,c)) {
                for group in groups {
                    out.push_str("<table:table-column-group");
                    if group.collapsed {attr("table:display","false",out);}
                    out.push('>');
                }
            }
            let size = wb.widths.get(&(sheet, c));
            let visibility=|index| visibility_edits.get(&(sheet,index)).copied()
                .or_else(||wb.imported_hidden_columns.contains_key(&(sheet,index)).then_some(true));
            let hidden=visibility(c);
            let mut next = c + 1;
            while next < end && wb.widths.get(&(sheet, next)) == size
                && visibility(next)==hidden && !opens.contains_key(&(sheet,next)) && !closes.contains_key(&(sheet,next)) {
                next += 1;
            }
            start_tag("table:table-column", attrs, &|key| {
                key == "table:number-columns-repeated" || (size.is_some() && key == "table:style-name")
                    || (hidden.is_some() && key == "table:visibility")
            }, out);
            if hidden==Some(true) {
                attr("table:visibility", "collapse", out);
            }
            if let Some(pixels) = size {
                let name = format!("{prefix}{sheet}_{c}");
                attr("table:style-name", &name, out);
                styles.push_str("<style:style style:family=\"table-column\"");
                attr("style:name", &name, &mut styles);
                styles.push_str("><style:table-column-properties");
                attr("style:column-width", &format!("{:.6}in", *pixels as f64 / 96.0), &mut styles);
                styles.push_str("/></style:style>");
            }
            repeat_attr("table:number-columns-repeated", next - c, out);
            out.push_str("/>");
            for _ in 0..closes.get(&(sheet,next)).copied().unwrap_or(0) {
                out.push_str("</table:table-column-group>");
            }
            c = next;
        }
    };
    loop {
        let start = reader.pos();
        let Some(event) = reader.next()? else { break };
        match event {
            Ev::Start { name: "table:table", empty, .. } => {
                column = 0;
                group_index=0;
                last = wb.widths.keys().chain(wb.imported_hidden_columns.keys()).chain(visibility_edits.keys())
                    .filter(|(s, _)| *s == sheet).map(|(_, c)| *c + 1).max().unwrap_or(0);
                if rebuild.contains(&sheet) {
                    last=last.max(wb.column_outlines.iter().filter(|g|g.sheet==sheet && !g.removed)
                        .map(|g|g.end).max().unwrap_or(1));
                }
                in_columns = !empty && last > 0;
                sheet += 1;
            }
            Ev::Start {name:"table:table-column-group",..} | Ev::End {name:"table:table-column-group"}
                    if in_columns && rebuild.contains(&(sheet-1)) => {
                output.push_str(&xml[copied..start]);
                copied=reader.pos();
            }
            Ev::Start {name:"table:table-column-group",attrs,empty} if in_columns => {
                if !empty {
                    if let Some(g)=wb.column_outlines.iter().find(|g|g.sheet==sheet-1 &&
                        g.index==group_index && !g.authored && g.saved_collapsed!=g.collapsed) {
                        output.push_str(&xml[copied..start]);
                        start_tag("table:table-column-group",attrs,&|key|key=="table:display",&mut output);
                        attr("table:display",if g.collapsed {"false"} else {"true"},&mut output);
                        output.push('>');
                        copied=reader.pos();
                    }
                }
                group_index+=1;
            }
            Ev::Start { name: "table:table-column", attrs, empty } if in_columns => {
                let n = xml::attr(attrs, "table:number-columns-repeated").and_then(|v| v.parse().ok()).unwrap_or(1u32).max(1);
                let end = column.saturating_add(n);
                if rebuild.contains(&(sheet-1)) || (column..end.min(last)).any(|c| wb.widths.contains_key(&(sheet - 1, c))
                    || wb.imported_hidden_columns.contains_key(&(sheet - 1, c)) || visibility_edits.contains_key(&(sheet - 1, c))) {
                    if !empty {
                        reader.skip()?;
                    }
                    output.push_str(&xml[copied..start]);
                    declarations(sheet - 1, column, end.min(MAX_COL), attrs, &mut output);
                    copied = reader.pos();
                }
                column = end;
            }
            Ev::Start { name: "table:table-row" | "table:table-rows" | "table:table-header-rows" | "table:table-row-group", .. }
            | Ev::End { name: "table:table" } if in_columns => {
                if column < last {
                    output.push_str(&xml[copied..start]);
                    declarations(sheet - 1, column, last, "", &mut output);
                    copied = start;
                }
                in_columns = false;
            }
            Ev::Start { name: "table:table-row", empty: false, .. } => reader.skip()?,
            Ev::Start { name, empty: false, .. } if SKIPPED.contains(&name) => reader.skip()?,
            _ => {}
        }
    }
    output.push_str(&xml[copied..]);
    if let Some(i) = output.find("</office:automatic-styles>") {
        output.insert_str(i, &styles);
    } else {
        let wrapper = format!("<office:automatic-styles>{styles}</office:automatic-styles>");
        if let Some(i) = output.find("<office:automatic-styles/>") {
            output.replace_range(i..i + "<office:automatic-styles/>".len(), &wrapper);
        } else if let Some(i) = output.find("<office:body") {
            output.insert_str(i, &wrapper);
        }
    }
    Ok(output)
}

fn style_templates<'a>(sources: &[&'a str], family: &str) -> Result<HashMap<String, (&'a str, &'a str)>, String> {
    let mut result = HashMap::new();
    for source in sources {
        let mut rd = Reader::new(source);
        while let Some(event) = rd.next()? {
            if let Ev::Start { name: "style:style", attrs, empty } = event {
                let body = rd.pos();
                if !empty {
                    rd.skip()?;
                }
                if xml::attr(attrs, "style:family").as_deref() == Some(family) {
                    if let Some(name) = xml::attr(attrs, "style:name") {
                        result.insert(name.into_owned(), (attrs, element_body(source, body, rd.pos(), empty)));
                    }
                }
            }
        }
    }
    Ok(result)
}

fn page_name(styles: &str, index: usize) -> String {
    let mut name = format!("owPage{index}_");
    while styles.contains(&name) { name.push('_'); }
    name
}

// With an enabled band but no dimensions, OpenOffice can give it the
// height of the whole sheet of paper. Supply a minimum only where the
// original page layout has no band style. Keep existing typography and spacing.
fn finish_page_layout(out:&mut String, start:usize, bands:Option<&[String;6]>) {
    if let Some(fields)=bands {
        for (name,side,offset) in [("header","bottom",0),("footer","top",3)] {
            if !fields[offset..offset+3].iter().any(|s|!s.is_empty()) {continue;}
            let tag=format!("style:{name}-style");
            let style=format!(r#"<{tag}><style:header-footer-properties fo:min-height="10mm" fo:margin-{side}="3mm"/></{tag}>"#);
            let empty=format!("<{tag}/>");
            if let Some(pos)=out[start..].find(&empty) {
                out.replace_range(start+pos..start+pos+empty.len(),&style);
            } else if !out[start..].contains(&format!("<{tag}")) {
                let pos=if offset==0 {out[start..].find("<style:footer-style")} else {None};
                out.insert_str(pos.map_or(out.len(),|p|start+p),&style);
            }
        }
    }
    out.push_str("</style:page-layout>");
}

fn page_regions(original:&str, bands:&[String;6], out:&mut String) -> Result<(),String> {
    // Never silently discard a drawing, rich text or an alternate page.
    let mut rd=Reader::new(original);
    while let Some(event)=rd.next()? {
        if let Ev::Start { name,attrs,empty }=event {
            if matches!(name,"style:header-left"|"style:footer-left") && empty &&
                xml::attr(attrs,"style:display").as_deref()==Some("false") {continue;}
            if !matches!(name,"style:header"|"style:footer"|"style:region-left"|
                "style:region-center"|"style:region-right"|"text:p"|"text:s"|
                "text:page-number"|"text:page-count"|"text:sheet-name") ||
                xml::attr(attrs,"text:style-name").is_some() {
                return Err("Keep this header or footer in the original editor to preserve its layout.".into());
            }
        }
    }
    for (name,fields) in [("header",&bands[..3]),("footer",&bands[3..])] {
        if fields.iter().all(String::is_empty) {
            out.push_str(&format!("<style:{name} style:display=\"false\"/>"));
            continue;
        }
        out.push_str(&format!("<style:{name}>"));
        for (position,value) in ["left","center","right"].iter().zip(fields) {
            if value.is_empty() {continue;}
            out.push_str(&format!("<style:region-{position}>"));
            let mut text=String::new();
            write_text(value,&mut text);
            // Only these three placeholders become fields. User XML was escaped above.
            out.push_str(&text.replace("{page}","<text:page-number>1</text:page-number>")
                .replace("{pages}","<text:page-count>1</text:page-count>")
                .replace("{sheet}","<text:sheet-name/>"));
            out.push_str(&format!("</style:region-{position}>"));
        }
        out.push_str(&format!("</style:{name}>"));
    }
    Ok(())
}

// Each sheet points at its own master and layout. Preserve unchanged regions,
// print flags and other style content in the copy. Never alter shared originals.
fn page_definitions(styles: &str, wb: &Workbook) -> Result<(String,String),String> {
    let mut masters = HashMap::new();
    let mut layouts = HashMap::new();
    let mut rd = Reader::new(styles);
    while let Some(event) = rd.next()? {
        let Ev::Start { name,attrs,empty } = event else {continue};
        if !matches!(name,"style:master-page" | "style:page-layout") {continue;}
        let body = rd.pos();
        if !empty {rd.skip()?;}
        if let Some(id) = xml::attr(attrs,"style:name") {
            let map = if name=="style:master-page" { &mut masters } else { &mut layouts };
            map.insert(id.into_owned(),(attrs,element_body(styles,body,rd.pos(),empty)));
        }
    }
    let mut pages = String::new();
    let mut copies = String::new();
    for (i,sh) in wb.sheets.iter().enumerate() {
        if sh.layout_edit.is_none() && sh.page_bands.is_none() {continue;}
        let original = sh.master_page.as_deref().filter(|id| !id.is_empty()).unwrap_or("Default");
        let (master,regions) = masters.get(original).copied().unwrap_or_default();
        if !styles.is_empty() && original!="Default" && master.is_empty() {
            return Err("The original page style could not be found.".into());
        }
        let (layout,body) = match xml::attr(master,"style:page-layout-name") {
            Some(key) => *layouts.get(key.as_ref()).ok_or("The original page layout could not be found.")?,
            None => ("",""),
        };
        let name = page_name(styles,i+1);
        start_tag("style:master-page",master,&|k| matches!(k,"style:name" | "style:display-name" | "style:page-layout-name"),&mut copies);
        attr("style:name",&name,&mut copies);
        attr("style:page-layout-name",&name,&mut copies);
        copies.push('>');
        if let Some(bands)=&sh.page_bands {
            page_regions(regions,bands,&mut copies)?;
        } else {copies.push_str(regions);}
        copies.push_str("</style:master-page>");

        start_tag("style:page-layout",layout,&|k| matches!(k,"style:name" | "style:display-name" | "xmlns:fo"),&mut pages);
        attr("style:name",&name,&mut pages);
        attr("xmlns:fo","urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0",&mut pages);
        pages.push('>');
        let start=pages.len();
        if sh.layout_edit.is_none() && !layout.is_empty() {
            pages.push_str(body);
            finish_page_layout(&mut pages,start,sh.page_bands.as_ref());
            if pages.len()+copies.len()>MAX_XML {return Err("Page styles are too large to save.".into());}
            continue;
        }
        let page=sh.layout_edit.unwrap_or(crate::workbook::PageSetup {
            paper:0, landscape:false, margins:[127;4], scale:100, fit_pages:0, fit_axes:[0,0], across:false,
        });
        let mut props = Reader::new(body);
        let mut previous = "";
        let mut rest = 0;
        while let Some(event) = props.next()? {
            if let Ev::Start {name:"style:page-layout-properties",attrs,empty} = event {
                previous = attrs;
                let start = attrs.as_ptr() as usize - body.as_ptr() as usize - "<style:page-layout-properties".len();
                pages.push_str(&body[..start]);
                rest = props.pos();
                if !empty { props.skip()?; }
                break;
            }
        }
        start_tag("style:page-layout-properties",previous,&|k| matches!(k,
            "fo:page-width" | "fo:page-height" | "fo:margin" | "fo:margin-left" | "fo:margin-right" |
            "fo:margin-top" | "fo:margin-bottom" | "style:print-orientation" | "style:scale-to" |
            "style:scale-to-pages" | "style:print-page-order" | "style:scale-to-X" | "style:scale-to-Y" |
            "loext:scale-to-X" | "loext:scale-to-Y"),&mut pages);
        let (width,height) = page.size().ok_or("Unknown paper size.")?;
        let mm = |v:u32| format!("{}.{}mm",v/10,v%10);
        attr("fo:page-width",&mm(width),&mut pages);
        attr("fo:page-height",&mm(height),&mut pages);
        attr("style:print-orientation",if page.landscape {"landscape"} else {"portrait"},&mut pages);
        attr("style:print-page-order",if page.across {"ltr"} else {"ttb"},&mut pages);
        if page.fit_axes != [0,0] {
            for (field, bound) in ["style:scale-to-X", "style:scale-to-Y"].into_iter().zip(page.fit_axes) {
                if bound > 0 { attr(field,&bound.to_string(),&mut pages); }
            }
        } else if page.fit_pages > 0 {
            attr("style:scale-to-pages",&page.fit_pages.to_string(),&mut pages);
        } else {
            attr("style:scale-to",&format!("{}%",page.scale),&mut pages);
        }
        for (side,value) in ["left","right","top","bottom"].iter().zip(page.margins) {
            attr(&format!("fo:margin-{side}"),&mm(value),&mut pages);
        }
        pages.push_str(if rest==0 || body[..rest].ends_with("/>") {"/>" } else {">"});
        pages.push_str(&body[rest..]);
        finish_page_layout(&mut pages,start,sh.page_bands.as_ref());
        if pages.len()+copies.len()>MAX_XML {return Err("Page styles are too large to save.".into());}
    }
    Ok((pages,copies))
}

fn add_page_sections(out: &mut String, (layouts,masters): &(String,String)) -> Result<(),String> {
    if layouts.is_empty() {return Ok(());}
    for (name,defs) in [("office:master-styles",masters),("office:automatic-styles",layouts)] {
        if let Some(i) = out.find(&format!("</{name}>")) {
            out.insert_str(i,defs);
        } else {
            let section = format!("<{name}>{defs}</{name}>");
            let empty = format!("<{name}/>");
            if let Some(i) = out.find(&empty) {
                out.replace_range(i..i+empty.len(),&section);
            } else if out.contains(&format!("<{name}")) {
                return Err("This page style container cannot be edited safely.".into());
            } else {
                let i = out.find("<office:master-styles").or_else(||out.find("</office:document-styles>"))
                    .ok_or("This file has no editable page styles.".to_owned())?;
                out.insert_str(i,&section);
            }
        }
    }
    Ok(())
}

// A sheet style can be shared. Derive a private style for an edited tab
// and retain the page style, writing direction and unrelated properties.
fn apply_tab_styles(xml: String, styles: &str, wb: &Workbook, fresh: bool) -> Result<String,String> {
    let color_changed = |sh: &crate::workbook::Sheet| sh.tab_color != if fresh { None } else { sh.original_tab_color };
    let changed = |sh: &crate::workbook::Sheet| sh.tab_hidden != (!fresh && sh.original_tab_hidden) || color_changed(sh) || sh.layout_edit.is_some() || sh.page_bands.is_some();
    if !wb.sheets.iter().any(changed) { return Ok(xml); }
    let head = xml.split_once("<office:body").map_or(&xml[..], |v| v.0);
    let templates = style_templates(&[styles,head],"table")?;
    let mut reader = Reader::new(&xml);
    let mut output = String::with_capacity(xml.len());
    let mut copied = 0;
    let mut defs = String::new();
    let mut index = 0;
    while let Some(event) = reader.next()? {
        let Ev::Start { name:"table:table",attrs,empty } = event else { continue };
        let end = reader.pos();
        if !empty { reader.skip()?; }
        let Some(tab) = wb.sheets.get(index) else { break };
        index += 1;
        if !changed(tab) { continue; }
        let prior = xml::attr(attrs,"table:style-name");
        let (properties,body) = match prior {
            Some(name) => *templates.get(name.as_ref()).ok_or("The original sheet style could not be found.")?,
            None => ("",""),
        };
        let mut name = format!("owSheet{index}");
        while templates.contains_key(&name) { name.push('_'); }
        start_tag("style:style",properties,&|k| matches!(k,"style:name" | "style:family" | "style:display-name")
            || ((tab.layout_edit.is_some() || tab.page_bands.is_some()) && k=="style:master-page-name"),&mut defs);
        if tab.layout_edit.is_some() || tab.page_bands.is_some() {
            attr("style:master-page-name",&page_name(styles,index),&mut defs);
        }
        attr("style:name",&name,&mut defs);
        attr("style:family","table",&mut defs);
        defs.push('>');
        let write_properties = |attrs: &str, out: &mut String| {
            // Keep unrelated attributes intact when only visibility changed.
            let update = color_changed(tab);
            start_tag("style:table-properties",attrs,&|key| key=="table:display" ||
                (update && matches!(key,"table:tab-color" | "tableooo:tab-color")),out);
            attr("table:display",if tab.tab_hidden { "false" } else { "true" },out);
            if let Some(rgb) = tab.tab_color.filter(|_| update) {
                let hex = format!("#{rgb:06x}");
                if xml::attr(attrs,"xmlns:tableooo").is_none() {
                    attr("xmlns:tableooo","http://openoffice.org/2009/table",out);
                }
                attr("tableooo:tab-color",&hex,out);
                if head.contains("office:version=\"1.3\"") || xml::attr(attrs,"table:tab-color").is_some() {
                    attr("table:tab-color",&hex,out);
                }
            }
        };
        let mut props = Reader::new(body);
        let mut rest = 0;
        while let Some(part) = props.next()? {
            let Ev::Start { name:"style:table-properties",attrs,empty } = part else {continue};
            let start = attrs.as_ptr() as usize - body.as_ptr() as usize - "<style:table-properties".len();
            defs.push_str(&body[..start]);
            write_properties(attrs, &mut defs);
            defs.push_str(if empty { "/>" } else { ">" });
            rest = props.pos();
            break;
        }
        if rest==0 {
            write_properties("", &mut defs);
            defs.push_str("/>");
        }
        defs.push_str(&body[rest..]);
        defs.push_str("</style:style>");
        let start = attrs.as_ptr() as usize - xml.as_ptr() as usize - "<table:table".len();
        output.push_str(&xml[copied..start]);
        start_tag("table:table",attrs,&|key| key=="table:style-name",&mut output);
        attr("table:style-name",&name,&mut output);
        output.push_str(if empty { "/>" } else { ">" });
        copied = end;
    }
    if index < wb.sheets.len() { return Err("Sheet layout changed during save.".into()); }
    output.push_str(&xml[copied..]);
    add_automatic_styles(&mut output,&defs);
    Ok(output)
}

fn resized_row_style(name: &str, pixels: u32, template: Option<(&str, &str)>, out: &mut String) -> Result<(), String> {
    let (attrs, inner) = template.unwrap_or(("", ""));
    start_tag("style:style", attrs, &|key| matches!(key, "style:name" | "style:family"), out);
    attr("style:name", name, out);
    attr("style:family", "table-row", out);
    out.push('>');
    let write_height = |props, body: &str, out: &mut String| {
        start_tag("style:table-row-properties", props, &|key| {
            matches!(key, "style:row-height" | "style:use-optimal-row-height")
        }, out);
        attr("style:use-optimal-row-height", "false", out);
        attr("style:row-height", &format!("{:.6}in", pixels as f64 / 96.0), out);
        if body.is_empty() {
            out.push_str("/>");
        } else {
            out.push('>');
            out.push_str(body);
            out.push_str("</style:table-row-properties>");
        }
    };
    let mut reader = Reader::new(inner);
    let mut copied = 0;
    while let Some(event) = {
        let at = reader.pos();
        reader.next()?.map(|event| (at, event))
    } {
        if let (at, Ev::Start { name: "style:table-row-properties", attrs, empty }) = event {
            out.push_str(&inner[..at]);
            let body = reader.pos();
            if !empty {
                reader.skip()?;
            }
            copied = reader.pos();
            write_height(attrs, element_body(inner, body, copied, empty), out);
            break;
        }
    }
    if copied == 0 {
        write_height("", "", out);
    }
    out.push_str(&inner[copied..]);
    out.push_str("</style:style>");
    Ok(())
}

#[derive(Clone, Copy)]
struct RowOutlineEdge {
    row: u32,
    open: bool,
    span: u32,
    collapsed: bool,
}

fn add_outline_edges(edges: &mut Vec<RowOutlineEdge>, start: u32, end: u32, collapsed: bool) {
    edges.extend([
        RowOutlineEdge { row: start, open: true, span: end - start, collapsed },
        RowOutlineEdge { row: end, open: false, span: end - start, collapsed },
    ]);
}

fn write_outline_edge(edge: RowOutlineEdge, output: &mut String) {
    if edge.open {
        output.push_str("<table:table-row-group");
        if edge.collapsed { attr("table:display", "false", output); }
        output.push('>');
    } else {
        output.push_str("</table:table-row-group>");
    }
}

fn outline_fits_containers(start: u32, end: u32, containers: &[(u32, u32)]) -> bool {
    containers.iter().all(|&(first, last)| end <= first || last <= start
        || (first <= start && end <= last) || (start <= first && last <= end))
}

fn can_close_outline(edge: RowOutlineEdge, saved: &[Option<&RowOutline>]) -> bool {
    !edge.open && !saved.iter().flatten().any(|group| {
        !group.removed && group.end == edge.row && edge.row - edge.span < group.start
    })
}

#[derive(Clone, PartialEq, Eq)]
struct RowContainer {
    name: &'static str,
    opening: String,
    start: u32,
    end: u32,
    position: usize,
}

fn movable_row_containers(xml: String, wb: &Workbook) -> Result<(String, Vec<Vec<RowContainer>>), String> {
    let mut authored = vec![false; wb.sheets.len()];
    for group in wb.row_outlines.iter().filter(|group| group.authored && !group.removed) {
        authored[group.sheet as usize] = true;
    }
    let mut containers = vec![Vec::new(); wb.sheets.len()];
    if !authored.contains(&true) || (!xml.contains("<table:table-header-rows") && !xml.contains("<table:table-rows")) {
        return Ok((xml, containers));
    }
    let mut reader = Reader::new(&xml);
    let mut output = String::new();
    let mut copied = 0;
    let mut row = 0u32;
    let mut sheet = 0;
    let mut active = Vec::<(RowContainer, usize)>::new();
    loop {
        let at = reader.pos();
        let Some(event) = reader.next()? else { break };
        match event {
            Ev::Start { name: "table:table", empty, .. } => {
                row = 0;
                active.clear();
                if empty { sheet += 1; }
            }
            Ev::End { name: "table:table" } => sheet += 1,
            Ev::Start { name: "table:table-row", attrs, empty } => {
                let repeat = xml::attr(attrs, "table:number-rows-repeated").and_then(|n| n.parse().ok()).unwrap_or(1u32);
                row = row.saturating_add(repeat.max(1));
                if !empty { reader.skip()?; }
            }
            Ev::Start { name, empty: false, .. } if matches!(name, "table:table-rows" | "table:table-header-rows")
                && authored.get(sheet).copied().unwrap_or(false) =>
            {
                let name = if name == "table:table-rows" { "table:table-rows" } else { "table:table-header-rows" };
                output.push_str(&xml[copied..at]);
                copied = reader.pos();
                let section = RowContainer { name, opening: xml[at..copied].into(), start: row, end: row, position: at };
                active.push((section, output.len()));
            }
            Ev::End { name: "table:table-rows" | "table:table-header-rows" } if !active.is_empty() => {
                let (mut section, output_start) = active.pop().unwrap();
                section.end = row;
                output.push_str(&xml[copied..at]);
                copied = reader.pos();
                if section.start < section.end {
                    containers[sheet].push(section);
                } else {
                    output.insert_str(output_start, &section.opening);
                    output.push_str(&xml[at..copied]);
                }
            }
            Ev::Start { name, empty: false, .. } if SKIPPED.contains(&name) => reader.skip()?,
            _ => {}
        }
    }
    if copied == 0 {
        return Ok((xml, containers));
    }
    for sheet in &mut containers {
        sheet.sort_unstable_by_key(|section| section.position);
    }
    output.push_str(&xml[copied..]);
    Ok((output, containers))
}

fn close_row_containers(open: &mut Vec<&RowContainer>, keep: usize, output: &mut String) {
    for section in open.drain(keep..).rev() {
        output.push_str("</");
        output.push_str(section.name);
        output.push('>');
    }
}

fn restore_row_containers(xml: String, containers: &[Vec<RowContainer>]) -> Result<String, String> {
    if containers.iter().all(Vec::is_empty) {
        return Ok(xml);
    }
    let mut reader = Reader::new(&xml);
    let mut output = String::new();
    let mut copied = 0;
    let mut sheet = 0;
    let mut row = 0u32;
    let mut sections: &[RowContainer] = &[];
    let mut active = Vec::<&RowContainer>::new();
    let mut open = Vec::<&RowContainer>::new();
    loop {
        let at = reader.pos();
        let Some(event) = reader.next()? else { break };
        match event {
            Ev::Start { name: "table:table", empty, .. } => {
                sections = if empty { &[] } else { containers.get(sheet).map_or(&[], Vec::as_slice) };
                sheet += 1;
                row = 0;
                active.clear();
            }
            Ev::Start { name: "table:table-row-group", .. } | Ev::End { name: "table:table-row-group" | "table:table" } => {
                if !open.is_empty() {
                    output.push_str(&xml[copied..at]);
                    close_row_containers(&mut open, 0, &mut output);
                    copied = at;
                }
            }
            Ev::Start { name: "table:table-row", attrs, empty } => {
                active.retain(|section| row < section.end);
                while let Some((section, rest)) = sections.split_first() {
                    if section.start > row { break; }
                    sections = rest;
                    if row < section.end { active.push(section); }
                }
                let keep = open.iter().zip(&active).take_while(|(old, new)| old == new).count();
                if keep != open.len() || keep != active.len() {
                    output.push_str(&xml[copied..at]);
                    close_row_containers(&mut open, keep, &mut output);
                    for section in &active[keep..] { output.push_str(&section.opening); }
                    open.extend_from_slice(&active[keep..]);
                    copied = at;
                }
                let repeat = xml::attr(attrs, "table:number-rows-repeated").and_then(|n| n.parse().ok()).unwrap_or(1u32);
                row = row.saturating_add(repeat.max(1));
                if !empty { reader.skip()?; }
            }
            Ev::Start { name, empty: false, .. } if SKIPPED.contains(&name) => reader.skip()?,
            _ => {}
        }
    }
    output.push_str(&xml[copied..]);
    Ok(output)
}

fn row_outline_edges(xml: &str, wb: &Workbook) -> Result<Vec<Vec<RowOutlineEdge>>, String> {
    let mut edges = vec![Vec::new(); wb.sheets.len()];
    let authored = || wb.row_outlines.iter().filter(|group| group.authored && !group.removed
        && !wb.subtotal_settings.iter().any(|subtotal| subtotal.result_area.sheet == group.sheet
            && subtotal.outline_ids.as_ref().is_some_and(|ids| ids.contains(&group.index))));
    if wb.subtotal_settings.is_empty() && authored().next().is_none() {
        return Ok(edges);
    }
    // An authored row group must fit between existing row containers. An
    // overlapping outline belongs to the original document and stays intact.
    let mut occupied = vec![Vec::new(); wb.sheets.len()];
    let mut reader = Reader::new(xml);
    let mut sheet = 0usize;
    let mut row = 0u32;
    let mut open_rows = Vec::new();
    let mut group_index = 0;
    while let Some(event) = reader.next()? {
        match event {
            Ev::Start { name: "table:table", empty, .. } => {
                row = 0;
                group_index = 0;
                open_rows.clear();
                if empty { sheet += 1; }
            }
            Ev::End { name: "table:table" } => sheet += 1,
            Ev::Start { name: "table:table-row", attrs, empty } => {
                let repeat = xml::attr(attrs, "table:number-rows-repeated").and_then(|n| n.parse().ok()).unwrap_or(1u32);
                row = row.saturating_add(repeat.max(1));
                if !empty { reader.skip()?; }
            }
            Ev::Start { name: "table:table-row-group", empty, .. } => {
                if !empty {
                    let removed = wb.row_outlines.iter().any(|group| !group.authored && group.removed
                        && group.sheet as usize == sheet && group.index == group_index && group.start == row);
                    open_rows.push((!removed).then_some(row));
                }
                group_index += 1;
            }
            Ev::Start { name: "table:table-rows" | "table:table-header-rows", empty: false, .. } => {
                open_rows.push(Some(row));
            }
            Ev::End { name: "table:table-row-group" | "table:table-rows" | "table:table-header-rows" } => {
                if let (Some(start), Some(containers)) = (open_rows.pop().flatten(), occupied.get_mut(sheet)) {
                    if start < row { containers.push((start, row)); }
                }
            }
            Ev::Start { name, empty: false, .. } if SKIPPED.contains(&name) => reader.skip()?,
            _ => {}
        }
    }
    let mut subtotal_areas = vec![Vec::new(); wb.sheets.len()];
    for subtotal in &wb.subtotal_settings {
        let area = subtotal.result_area;
        let sheet = area.sheet as usize;
        let (start, end) = (area.r1 + 1, area.r2);
        if start >= end || subtotal.detail_groups.is_empty() || subtotal_areas[sheet].iter().any(|&(a, b)| a < end && start < b) {
            continue;
        }
        if let Some(ids) = &subtotal.outline_ids {
            let groups = || wb.row_outlines.iter().filter(|group| group.sheet == area.sheet && ids.contains(&group.index) && !group.removed);
            if !groups().all(|group| outline_fits_containers(group.start, group.end, &occupied[sheet])) {
                continue;
            }
            for group in groups() {
                add_outline_edges(&mut edges[sheet], group.start, group.end, group.collapsed);
            }
        } else {
            if occupied[sheet].iter().any(|&(a, b)| a < end && start < b) { continue; }
            add_outline_edges(&mut edges[sheet], start, end, false);
            for &(first, last) in &subtotal.detail_groups {
                if start <= first && first < last && last <= end {
                    add_outline_edges(&mut edges[sheet], first, last, false);
                }
            }
        }
        subtotal_areas[sheet].push((start, end));
    }
    for group in authored() {
        let sheet = group.sheet as usize;
        if !outline_fits_containers(group.start, group.end, &occupied[sheet]) {
            return Err("The selected outline crosses a saved row container.".into());
        }
        add_outline_edges(&mut edges[sheet], group.start, group.end, group.collapsed);
    }
    for positions in &mut edges {
        positions.sort_unstable_by_key(|edge| (edge.row, edge.open, if edge.open { u32::MAX - edge.span } else { edge.span }));
        let mut ends = Vec::new();
        for edge in positions {
            if edge.open {
                let end = edge.row + edge.span;
                if ends.last().is_some_and(|&parent| end > parent) {
                    return Err("The selected outline crosses a subtotal group.".into());
                }
                ends.push(end);
            } else {
                ends.pop();
            }
        }
    }
    Ok(edges)
}

// An existing ODS can end before the last row the user sized or hid.
// Supply one repeated blank run so the ordinary row writer can apply the
// same layout rules as for populated rows, without materialising cells.
fn extend_row_layout(text:String,wb:&Workbook)->Result<String,String>{
    let mut needed=vec![0u32;wb.sheets.len()];
    for edit in wb.row_visibility.iter().filter(|e|e.hidden){
        if let Some(end)=needed.get_mut(edit.sheet as usize){*end=(*end).max(edit.end);}
    }
    for &(sheet,row) in wb.heights.keys(){
        if let Some(end)=needed.get_mut(sheet as usize){*end=(*end).max(row+1);}
    }
    if needed.iter().all(|&end|end==0){return Ok(text);}
    let mut reader=Reader::new(&text);
    let mut result=String::new();
    let (mut copied,mut index,mut end,mut row,mut insert)=(0,0,0u32,0u32,0);
    while let Some(event)=reader.next()?{
        match event{
            Ev::Start{name:"table:table",empty,attrs}=>{
                end=needed.get(index).copied().unwrap_or(0);
                index+=1;
                row=0;
                insert=reader.pos();
                if empty && end!=0 {
                    let start=text[..insert].rfind('<').ok_or("Missing worksheet start.")?;
                    result.push_str(&text[copied..start]);
                    start_tag("table:table",attrs,&|_|false,&mut result);
                    result.push('>');
                    write_empty_rows(end,&mut result);
                    result.push_str("</table:table>");
                    copied=insert;
                    end=0;
                }else if !empty && end==0 {reader.skip()?;}
            }
            Ev::Start{name:"table:table-row",attrs,empty} if end>0=>{
                let n=xml::attr(attrs,"table:number-rows-repeated").and_then(|s|s.parse().ok()).unwrap_or(1u32).max(1);
                row=row.saturating_add(n);
                if !empty{reader.skip()?;}
                insert=reader.pos();
            }
            Ev::End{name:"table:table"} if end>0=>{
                if end>row{
                    result.push_str(&text[copied..insert]);
                    write_empty_rows(end-row,&mut result);
                    copied=insert;
                }
                end=0;
            }
            Ev::End{name:"table:table-header-rows"|"table:table-rows"|"table:table-row-group"|"table:table-column-group"|"table:table-columns"|"table:table-header-columns"} if end>0=>insert=reader.pos(),
            Ev::Start{name:"table:table-column"|"table:shapes"|"office:forms"|"table:table-source",empty,..} if end>0=>{
                if !empty{reader.skip()?;}
                insert=reader.pos();
            }
            Ev::Start{name,empty:false,..} if SKIPPED.contains(&name)=>reader.skip()?,
            _=>{}
        }
    }
    if copied==0 {return Ok(text);}
    result.push_str(&text[copied..]);
    Ok(result)
}

fn apply_row_layout(xml: String, style_xml: &str, wb: &Workbook) -> Result<String, String> {
    let outline_changes = wb.row_outlines.iter().any(|group| group.removed || group.collapsed != group.saved_collapsed);
    let authored_outlines = wb.row_outlines.iter().any(|group| group.authored && !group.removed);
    if wb.row_visibility.is_empty() && wb.grid_filters.is_empty() && wb.heights.is_empty()
        && wb.subtotal_settings.is_empty() && !outline_changes && !authored_outlines
    {
        return Ok(xml);
    }
    // OpenOffice splits repeat-title and row containers at outline edges, preserving their row spans.
    let xml=extend_row_layout(xml,wb)?;
    let (xml, containers) = movable_row_containers(xml, wb)?;
    let outlines = row_outline_edges(&xml, wb)?;
    let templates = if wb.heights.is_empty() { HashMap::new() } else {
        let before_body = xml.find("<office:body").unwrap_or(xml.len());
        style_templates(&[style_xml, &xml[..before_body]], "table-row")?
    };
    let mut prefix = String::from("ow_height_");
    while xml.contains(&prefix) {
        prefix.push('_');
    }
    let mut styles = String::new();
    let mut heights = Vec::new();
    let mut reader = Reader::new(&xml);
    let mut output = String::new();
    let mut copied = 0;
    let mut sheets = 0u16;
    let mut row = 0u32;
    let mut edits = Vec::new();
    let mut filter = None;
    let mut outline: &[RowOutlineEdge] = &[];
    let mut row_groups: Vec<&RowOutline> = Vec::new();
    let mut saved_groups = Vec::<Option<&RowOutline>>::new();
    let mut group_index = 0u32;
    loop {
        let start = reader.pos();
        let Some(event) = reader.next()? else { break };
        match event {
            Ev::Start { name: "table:table", empty, .. } => {
                edits = if empty { Vec::new() } else {
                    wb.row_visibility.iter().filter(|edit| edit.sheet == sheets).collect()
                };
                filter = if empty { None } else { wb.grid_filters.get(&sheets) };
                heights = wb.heights.iter().filter(|((sheet, _), _)| *sheet == sheets)
                    .map(|((_, row), _)| *row).collect();
                heights.sort_unstable();
                outline = if empty { &[] } else { outlines.get(sheets as usize).map_or(&[], Vec::as_slice) };
                row_groups.clear();
                if !empty && outline_changes {
                    row_groups.extend(wb.row_outlines.iter().filter(|group| group.sheet == sheets));
                    if !row_groups.iter().any(|group| group.removed || group.collapsed != group.saved_collapsed) {
                        row_groups.clear();
                    }
                }
                saved_groups.clear();
                group_index = 0;
                sheets += 1;
                row = 0;
            }
            Ev::End { name: "table:table" } => {
                if !outline.is_empty() {
                    output.push_str(&xml[copied..start]);
                    for &edge in outline {
                        if edge.row > row {
                            output.push_str("<table:table-row");
                            repeat_attr("table:number-rows-repeated", edge.row - row, &mut output);
                            if row_groups.iter().any(|group| !group.removed && group.collapsed && group.start <= row && row < group.end) {
                                attr("table:visibility", "collapse", &mut output);
                            }
                            output.push_str("><table:table-cell/></table:table-row>");
                            row = edge.row;
                        }
                        write_outline_edge(edge, &mut output);
                    }
                    copied = start;
                }
                edits.clear();
                filter = None;
                outline = &[];
                row_groups.clear();
            }
            Ev::Start { name: "table:table-row-group", attrs, empty } => {
                let group = wb.row_outlines.iter().find(|group| !group.authored && sheets.checked_sub(1) == Some(group.sheet)
                    && group.index == group_index && group.start == row);
                let removed = group.is_some_and(|group| group.removed);
                if !empty {
                    if let Some(group) = group.filter(|group| !group.removed) {
                        let count = outline.partition_point(|edge| edge.open && edge.row == row && row + edge.span > group.end);
                        if count != 0 {
                            output.push_str(&xml[copied..start]);
                            for &edge in &outline[..count] { write_outline_edge(edge, &mut output); }
                            outline = &outline[count..];
                            copied = start;
                        }
                    }
                    saved_groups.push(group);
                }
                if removed {
                    output.push_str(&xml[copied..start]);
                    copied = reader.pos();
                } else if let Some(group) = group.filter(|group| group.collapsed != group.saved_collapsed) {
                    output.push_str(&xml[copied..start]);
                    start_tag("table:table-row-group", attrs, &|key| key == "table:display", &mut output);
                    if group.collapsed { attr("table:display", "false", &mut output); }
                    output.push_str(if empty { "/>" } else { ">" });
                    copied = reader.pos();
                }
                group_index += 1;
            }
            Ev::End { name: "table:table-row-group" } => {
                if saved_groups.pop().flatten().is_some_and(|group| group.removed) {
                    output.push_str(&xml[copied..start]);
                    copied = reader.pos();
                }
                let count = outline.partition_point(|&edge| edge.row == row && can_close_outline(edge, &saved_groups));
                if count != 0 {
                    output.push_str(&xml[copied..reader.pos()]);
                    for &edge in &outline[..count] { write_outline_edge(edge, &mut output); }
                    outline = &outline[count..];
                    copied = reader.pos();
                }
            }
            Ev::Start { name: "table:table-row", attrs, empty } => {
                let count = xml::attr(attrs, "table:number-rows-repeated")
                    .and_then(|n| n.parse().ok()).unwrap_or(1u32).max(1);
                let end = row.saturating_add(count);
                let body = reader.pos();
                if !empty {
                    reader.skip()?;
                }
                let original_filter = filter.and_then(|active| active.original_rows)
                    .filter(|&(start, finish)| start < end && row < finish);
                let overlaps_filter = filter.is_some_and(|active| active.start < end
                    && row < active.start + active.matches.len() as u32);
                let first_height = heights.partition_point(|&item| item < row);
                let new_heights = &heights[first_height..heights.partition_point(|&item| item < end)];
                // Close inner groups inside their parent. A group ending at the same row as its saved child closes after that child.
                let (events, remaining_outline) = outline.split_at(outline.partition_point(|edge| {
                    edge.row < end || (edge.row == end && can_close_outline(*edge, &saved_groups))
                }));
                outline = remaining_outline;
                let overlaps_outline_change = row_groups.iter().any(|group| {
                    group.collapsed != group.saved_collapsed && group.start < end && row < group.end
                });
                if !new_heights.is_empty() || overlaps_filter || original_filter.is_some()
                    || !events.is_empty() || overlaps_outline_change || edits.iter().any(|edit| edit.start < end && row < edit.end)
                {
                    let mut cuts = vec![row, end];
                    for edit in &edits {
                        cuts.extend([edit.start, edit.end].into_iter().filter(|at| row < *at && *at < end));
                    }
                    if let Some((start, finish)) = original_filter {
                        cuts.extend([row.max(start), end.min(finish)]);
                    }
                    if let Some(active) = filter.filter(|_| overlaps_filter) {
                        let from = row.max(active.start);
                        let to = end.min(active.start + active.matches.len() as u32);
                        cuts.extend([from, to]);
                        for at in from + 1..to {
                            if active.at(at) != active.at(at - 1) {
                                cuts.push(at);
                            }
                        }
                    }
                    for &r in new_heights { cuts.extend([r, r + 1]); }
                    cuts.extend(events.iter().map(|edge| edge.row).filter(|&at| row < at && at < end));
                    if overlaps_outline_change {
                        cuts.extend(row_groups.iter().flat_map(|group| [group.start, group.end]).filter(|at| row < *at && *at < end));
                    }
                    cuts.sort_unstable();
                    cuts.dedup();
                    let old = xml::attr(attrs, "table:visibility");
                    let inner = element_body(&xml, body, reader.pos(), empty);
                    output.push_str(&xml[copied..start]);
                    let mut pending = events.iter().peekable();
                    for range in cuts.windows(2) {
                        while let Some(&&edge) = pending.peek() {
                            if edge.row > range[0] { break; }
                            write_outline_edge(edge, &mut output);
                            pending.next();
                        }
                        let hidden = wb.override_row_hidden(sheets - 1, range[0]);
                        let manual = match hidden {
                            None => old.as_deref(),
                            Some(true) if old.as_deref() == Some("filter") => Some("filter"),
                            Some(true) => Some("collapse"),
                            Some(false) => None,
                        };
                        let visibility = match filter.and_then(|active| active.at(range[0])) {
                            Some(false) => Some("filter"),
                            Some(true) if manual == Some("filter") => None,
                            _ => manual,
                        };
                        let covering = || row_groups.iter().filter(|group| group.start <= range[0] && range[0] < group.end);
                        let visibility = if visibility == Some("filter") || !covering().any(|group| group.collapsed != group.saved_collapsed) {
                            visibility
                        } else if covering().any(|group| group.collapsed && !group.removed) || hidden == Some(true) {
                            Some("collapse")
                        } else {
                            None
                        };
                        let height = wb.heights.get(&(sheets - 1, range[0]));
                        start_tag("table:table-row", attrs, &|key| {
                            matches!(key, "table:number-rows-repeated" | "table:visibility")
                                || (height.is_some() && key == "table:style-name")
                        }, &mut output);
                        if let Some(pixels) = height {
                            let name = format!("{prefix}{}_{}", sheets - 1, range[0]);
                            attr("table:style-name", &name, &mut output);
                            let template = xml::attr(attrs, "table:style-name").and_then(|style| templates.get(style.as_ref()).copied());
                            resized_row_style(&name, *pixels, template, &mut styles)?;
                        }
                        repeat_attr("table:number-rows-repeated", range[1] - range[0], &mut output);
                        if let Some(value) = visibility {
                            attr("table:visibility", value, &mut output);
                        }
                        output.push('>');
                        output.push_str(inner);
                        output.push_str("</table:table-row>");
                    }
                    for &edge in pending { write_outline_edge(edge, &mut output); }
                    copied = reader.pos();
                }
                row = end;
            }
            Ev::Start { name, empty: false, .. } if SKIPPED.contains(&name) => reader.skip()?,
            _ => {}
        }
    }
    output.push_str(&xml[copied..]);
    if !styles.is_empty() {
        if let Some(i) = output.find("</office:automatic-styles>") {
            output.insert_str(i, &styles);
        } else {
            let wrapper = format!("<office:automatic-styles>{styles}</office:automatic-styles>");
            if let Some(i) = output.find("<office:automatic-styles/>") {
                output.replace_range(i..i + "<office:automatic-styles/>".len(), &wrapper);
            } else if let Some(i) = output.find("<office:body") {
                output.insert_str(i, &wrapper);
            }
        }
    }
    restore_row_containers(output, &containers)
}

// New scenario storage must immediately follow its base sheet. Insert it
// after the ordinary sheet, style and chart patches have used stable indexes.
fn insert_captures(xml: String, wb: &Workbook) -> Result<String,String> {
    if wb.captures.is_empty() { return Ok(xml); }
    let mut reader = Reader::new(&xml);
    let mut out = String::new();
    let mut copied=0;
    let mut sheet=0;
    let mut included=0;
    while let Some(event) = reader.next()? {
        let Ev::Start { name,empty,.. }=event else { continue };
        if SKIPPED.contains(&name) {
            if !empty { reader.skip()?; }
            continue;
        }
        if name!="table:table" { continue; }
        if !empty { reader.skip()?; }
        for saved in &wb.captures {
            let case=saved.scenario.as_ref().ok_or("Missing captured input set.")?;
            if case.base!=sheet { continue; }
            let mut temp=Workbook::empty();
            temp.sheets.push(saved.clone());
            let mut table=String::new();
            write_table(&temp,0,"of:=",&mut table);
            let mut start=Reader::new(&table);
            start.next()?;
            let mut descriptor=String::from(r##"<table:scenario table:border-color="#c0c0c0" table:copy-back="false" table:copy-styles="false" table:copy-formulas="false" table:protected="true""##);
            attr("table:is-active",if case.active {"true"} else {"false"},&mut descriptor);
            attr("table:scenario-ranges",&chart_address(&temp,Area {sheet:0,..case.ranges[0]},false),&mut descriptor);
            attr("table:comment",&case.comment,&mut descriptor);
            descriptor.push_str("/>");
            table.insert_str(start.pos(),&descriptor);
            out.push_str(&xml[copied..reader.pos()]);
            copied=reader.pos();
            out.push_str(&table);
            included+=1;
        }
        sheet+=1;
    }
    if included!=wb.captures.len() { return Err("A captured scenario lost its worksheet.".into()); }
    out.push_str(&xml[copied..]);
    Ok(out)
}

pub fn save(wb: &Workbook) -> Vec<u8> {
    try_save(wb).expect("valid workbook for generated ODS")
}

// Interactive saves must report a missing source heading to the editor
// instead of failing the worker when a referenced cell has been cleared.
pub fn try_save(wb: &Workbook) -> Result<Vec<u8>,String> {
    save_new_as(wb, false)
}

pub fn save_new_as(wb: &Workbook, template: bool) -> Result<Vec<u8>,String> {
    let content = apply_widths(save_review(content_xml(wb),wb)?, wb)?;
    let content = apply_row_layout(content, "", wb)?;
    let content = apply_print_titles(content,wb)?;
    let content = apply_page_breaks(content,"",wb)?;
    let content = apply_filter_definitions(content, wb)?;
    let content = apply_subtotal_settings(content, wb)?;
    let content = apply_filter_output_settings(content, wb)?;
    let content = apply_created_pivots(content, wb)?;
    let content = save_measure_fields(content,wb)?;
    let content = save_page_fields(content,wb)?;
    let content = save_pivot_filters(content,wb)?;
    let content = save_pivot_members(content,wb)?;
    let content = save_pivot_sources(content,wb)?;
    let content = save_pivot_names(content,wb)?;
    let charts = inserted_charts(wb)?;
    let content = apply_page_drawings(content, "", wb, &charts)?;
    let content = if wb.frame_edits.is_empty() {content} else {place_frames(content.clone(),wb).unwrap_or(content)};
    let content = apply_picture_tones(content,"",wb)?;
    let content = apply_tab_styles(content,"",wb,true)?;
    let content = insert_local_databases(content,wb)?;
    let content = insert_captures(content,wb)?;
    let settings = frozen_view_settings(wb);
    Ok(package_with_charts(&content, &charts, settings.as_deref(), &named_formats(wb), Some(wb), template, &page_definitions("",wb)?))
}

// Append only. The browser sends the index of the selected method.
const PIVOT_METHODS: [&str; 11] = [
    "sum", "countnums", "average", "min", "max", "count", "product",
    "stdev", "stdevp", "var", "varp",
];

pub fn save_pivot(wb: &Workbook, method: u32) -> Result<Vec<u8>, String> {
    let aggregate = PIVOT_METHODS.get(method as usize).ok_or("No such aggregation.")?;
    let (height, width) = wb.sheets[0].extent();
    let (source_rows, source_cols) = wb.sheets[1].extent();
    if height < 2 || width < 2 || source_rows < 2 || source_cols != 3 {
        return Err("Select a row field, column field and numeric values to export a pivot.".into());
    }
    let mut content = apply_widths(content_xml(wb), wb)?;
    let mut pivot = String::from("<table:data-pilot-tables><table:data-pilot-table table:name=\"AnalysisPivot\" table:grand-total=\"none\" table:show-filter-button=\"false\"");
    attr("table:target-range-address", &format!("Analysis.A1:.{}{height}", formula::col_name(width - 1)), &mut pivot);
    pivot.push_str("><table:source-cell-range");
    attr("table:cell-range-address", &format!("Source.A1:.C{source_rows}"), &mut pivot);
    pivot.push_str("/>");
    for (col, orientation) in ["row", "column", "data"].iter().enumerate() {
        pivot.push_str("<table:data-pilot-field");
        attr("table:source-field-name", &wb.input_text(1, 0, col as u32), &mut pivot);
        attr("table:orientation", orientation, &mut pivot);
        if col == 2 {
            attr("table:function", aggregate, &mut pivot);
        }
        pivot.push_str("><table:data-pilot-level table:show-empty=\"false\"/></table:data-pilot-field>");
    }
    pivot.push_str("<table:data-pilot-field table:is-data-layout-field=\"true\" table:orientation=\"row\"/>");
    pivot.push_str("</table:data-pilot-table></table:data-pilot-tables>");
    let index = content.rfind("</office:spreadsheet>").ok_or("Missing spreadsheet body.")?;
    content.insert_str(index, &pivot);
    Ok(package_content(&content))
}

fn package_content(content: &str) -> Vec<u8> {
    package_with_charts(content, &[], None, "", None, false, &Default::default())
}

struct ChartPart {
    path: String,
    sheet: u16,
    frame: String,
    content: String,
}

fn chart_kind(kind: u32) -> Result<ChartKind, String> {
    match kind {
        0 => Ok(ChartKind::Column),
        1 => Ok(ChartKind::Line),
        2 => Ok(ChartKind::HorizontalBar),
        3 => Ok(ChartKind::Area { stacked: false }),
        4 => Ok(ChartKind::Area { stacked: true }),
        5 => Ok(ChartKind::Pie),
        6 => Ok(ChartKind::Scatter),
        7 => Ok(ChartKind::Radar),
        8 => Ok(ChartKind::Candlestick),
        _ => Err("Choose a supported chart type.".into()),
    }
}

fn chart_address(wb: &Workbook, source: Area, single: bool) -> String {
    let sheet = &wb.sheets[source.sheet as usize].name;
    let name = if sheet.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_') {
        sheet.clone()
    } else {
        format!("'{}'", sheet.replace('\'', "''"))
    };
    let first = format!("{name}.{}{}", formula::col_name(source.c1), source.r1 + 1);
    if single {
        first
    } else {
        format!("{first}:.{}{}", formula::col_name(source.c2), source.r2 + 1)
    }
}

fn write_chart_title(title: &str, chart: &mut String) {
    if !title.is_empty() {
        chart.push_str(r#"<chart:title xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0">"#);
        write_chart_paragraph(title, chart);
        chart.push_str("</chart:title>");
    }
}

fn write_chart_paragraph(title: &str, chart: &mut String) {
    chart.push_str("<text:p>");
    xml::escape(title, chart);
    chart.push_str("</text:p>");
}

fn radar_series_styles(count: usize) -> String {
    let colours = ["#004586", "#ff420e", "#ffd320", "#579d1c", "#7e0021", "#83caff", "#314004", "#aecf00"];
    let symbols = ["square", "diamond", "circle"];
    let mut xml = String::new();
    for index in 0..count {
        let colour_index = index % colours.len();
        let colour = colours[colour_index];
        let symbol = symbols[(colour_index + index / colours.len()) % symbols.len()];
        xml.push_str(&format!(r#"<style:style style:name="points-{index}" style:family="chart">
          <style:chart-properties chart:symbol-type="named-symbol" chart:symbol-name="{symbol}"
            chart:symbol-width="0.25cm" chart:symbol-height="0.25cm"/>
          <style:graphic-properties draw:stroke="solid" draw:fill="solid" draw:fill-color="{colour}"
            svg:stroke-color="{colour}" svg:stroke-width="0.08cm"/>
        </style:style>"#));
    }
    xml
}

fn chart_content(wb: &Workbook, source: Area, kind: ChartKind, title: &str, axes: Option<&[String; 2]>, scale: Option<ChartScale>,
    wizard: Option<(&ChartOptions, &ChartSeriesLayout)>) -> String {
    let options = wizard.map(|(options, _)| options);
    let (class, vertical) = match kind {
        ChartKind::Column => ("bar", false),
        ChartKind::HorizontalBar => ("bar", true),
        ChartKind::Line => ("line", false),
        ChartKind::Area { .. } => ("area", false),
        ChartKind::Pie => ("circle", false),
        ChartKind::Scatter => ("scatter", false),
        ChartKind::Radar => ("radar", false),
        ChartKind::Candlestick => ("stock", false),
    };
    let plot_properties = match kind {
        ChartKind::Area { stacked: true } => " chart:stacked=\"true\"",
        ChartKind::Radar => " chart:treat-empty-cells=\"leave-gap\"",
        ChartKind::Candlestick => " chart:japanese-candle-stick=\"true\"",
        _ => "",
    };
    let scatter = matches!(kind, ChartKind::Scatter);
    let radar = matches!(kind, ChartKind::Radar);
    let candlestick = matches!(kind, ChartKind::Candlestick);
    let series_style = if scatter {
        Cow::Borrowed(r##"<style:style style:name="points" style:family="chart">
          <style:chart-properties chart:symbol-type="named-symbol" chart:symbol-name="square"/>
          <style:graphic-properties draw:stroke="none" draw:fill="solid" draw:fill-color="#185abc"/>
        </style:style>"##)
    } else if radar {
        Cow::Owned(radar_series_styles(wizard.map_or((source.c2 - source.c1) as usize, |(_, layout)| layout.series.len())))
    } else if candlestick {
        Cow::Borrowed(r##"<style:style style:name="gain" style:family="chart">
          <style:graphic-properties draw:fill="solid" draw:fill-color="#ffffff"/>
        </style:style>
        <style:style style:name="loss" style:family="chart">
          <style:graphic-properties draw:fill="solid" draw:fill-color="#000000" svg:stroke-color="#b3b3b3"/>
        </style:style>
        <style:style style:name="wick" style:family="chart">
          <style:graphic-properties draw:stroke="solid" svg:stroke-color="#004586"/>
        </style:style>"##)
    } else {
        Cow::Borrowed("")
    };
    let orientation = if options.is_some_and(|o| o.rows) { "rows" } else { "columns" };
    let mut extras = String::new();
    if let Some(o) = options {
        // OpenOffice reads the statistical settings from the series style.
        // Child elements carry the separate line appearance.
        if o.labels || o.trend.is_some() || o.error > 0.0 {
            extras.push_str(r#"<style:style style:name="series" style:family="chart"><style:chart-properties"#);
            if o.labels { attr("chart:data-label-number", "value", &mut extras); }
            if let Some(kind)=o.trend { attr("chart:regression-type", kind, &mut extras); }
            if o.error > 0.0 {
                attr("chart:error-category", "constant", &mut extras);
                for side in ["upper", "lower"] {
                    attr(&format!("chart:error-{side}-indicator"), "true", &mut extras);
                    attr(&format!("chart:error-{side}-limit"), &o.error.to_string(), &mut extras);
                }
            }
            extras.push_str("/></style:style>");
        }
        if let Some(kind)=o.trend {
            extras.push_str(&format!(r##"<style:style style:name="trend" style:family="chart"><style:chart-properties chart:regression-type="{kind}"/><style:graphic-properties draw:stroke="solid" svg:stroke-color="#526575"/></style:style>"##));
        }
        if o.error > 0.0 {
            extras.push_str(&format!(r#"<style:style style:name="errors" style:family="chart"><style:chart-properties chart:error-category="constant" chart:error-upper-indicator="true" chart:error-lower-indicator="true" chart:error-upper-limit="{0}" chart:error-lower-limit="{0}"/></style:style>"#, o.error));
        }
    }
    let mut chart = format!(r#"<?xml version="1.0" encoding="UTF-8"?>
      <office:document-content{NAMESPACES} xmlns:chart="urn:oasis:names:tc:opendocument:xmlns:chart:1.0"
        xmlns:svg="urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0"
        xmlns:draw="urn:oasis:names:tc:opendocument:xmlns:drawing:1.0">
        <office:automatic-styles>
          <style:style style:name="plot" style:family="chart">
            <style:chart-properties chart:series-source="{orientation}" chart:vertical="{vertical}"{plot_properties}/>
          </style:style>
          {series_style}{extras}
        </office:automatic-styles>
        <office:body><office:chart>
          <chart:chart chart:class="chart:{class}" svg:width="16cm" svg:height="9cm">
    "#);
    write_chart_title(title, &mut chart);
    if options.is_none_or(|o| o.legend) { chart.push_str(r#"<chart:legend chart:legend-position="end"/>"#); }
    chart.push_str(r#"<chart:plot-area chart:style-name="plot""#);
    let labels = if let Some(o) = options {
        match (o.headings, o.categories) {
            (true, true) => "both", (false, false) => "none",
            (headings, _) => if headings == o.rows { "column" } else { "row" },
        }
    } else if scatter { "row" } else { "both" };
    attr("chart:data-source-has-labels", labels, &mut chart);
    attr("table:cell-range-address", &chart_address(wb, source, false), &mut chart);
    chart.push_str(r#"><chart:axis chart:dimension="x" chart:name="primary-x">"#);
    if let Some(titles) = axes { write_chart_title(&titles[0], &mut chart); }
    let categories = wizard.map_or(Area { r1: source.r1 + 1, c2: source.c1, ..source }, |(_, layout)| layout.categories);
    if !scatter && options.is_none_or(|o| o.categories) {
        chart.push_str("<chart:categories");
        attr("table:cell-range-address", &chart_address(wb, categories, false), &mut chart);
        chart.push_str("/>");
    }
    chart.push_str(r#"</chart:axis><chart:axis chart:dimension="y" chart:name="primary-y">"#);
    if let Some(titles) = axes { write_chart_title(&titles[1], &mut chart); }
    if options.is_some_and(|o| o.grid) { chart.push_str(r#"<chart:grid chart:class="major"/>"#); }
    chart.push_str("</chart:axis>");
    // Scatter and pie use their final column for values when columns are inserted between inputs.
    let first_series = if scatter || matches!(kind, ChartKind::Pie) { source.c2 } else { source.c1 + 1 };
    let defaults;
    let series = if let Some((_, layout)) = wizard { &layout.series } else {
        defaults = (first_series..=source.c2).map(|col| ChartSeries {
            original: None, label: Some(Area { c1: col, c2: col, r2: source.r1, ..source }),
            values: Area { c1: col, c2: col, r1: source.r1 + 1, ..source },
        }).collect::<Vec<_>>();
        &defaults
    };
    for (index, item) in series.iter().enumerate() {
        chart.push_str("<chart:series");
        if candlestick {
            attr("chart:attached-axis", "primary-y", &mut chart);
        } else {
            attr("chart:class", &format!("chart:{class}"), &mut chart);
        }
        if let Some(label) = item.label {
            attr("chart:label-cell-address", &chart_address(wb, label, true), &mut chart);
        }
        attr("chart:values-cell-range-address", &chart_address(wb, item.values, false), &mut chart);
        if scatter {
            attr("chart:style-name", "points", &mut chart);
        } else if radar {
            attr("chart:style-name", &format!("points-{index}"), &mut chart);
        } else if options.is_some_and(|o| o.labels || o.trend.is_some() || o.error > 0.0) {
            attr("chart:style-name", "series", &mut chart);
        }
        if let Some(o) = options.filter(|o| o.trend.is_some() || o.error > 0.0) {
            chart.push('>');
            if o.trend.is_some() { chart.push_str(r#"<chart:regression-curve chart:style-name="trend"/>"#); }
            if o.error > 0.0 { chart.push_str(r#"<chart:error-indicator chart:style-name="errors"/>"#); }
            chart.push_str("</chart:series>");
        } else if scatter {
            chart.push_str("><chart:domain");
            attr("table:cell-range-address", &chart_address(wb, categories, false), &mut chart);
            chart.push_str("/></chart:series>");
        } else {
            chart.push_str("/>");
        }
    }
    if candlestick {
        chart.push_str(r#"<chart:stock-gain-marker chart:style-name="gain"/>
          <chart:stock-loss-marker chart:style-name="loss"/>
          <chart:stock-range-line chart:style-name="wick"/>"#);
    }
    chart.push_str("</chart:plot-area></chart:chart></office:chart></office:body></office:document-content>");
    if let Some(scale) = scale {
        rewrite_chart_value_scale(chart, scale).expect("generated chart has an editable value axis")
    } else {
        chart
    }
}

pub(crate) fn inserted_chart_geometry(source: Area, order: usize) -> [u32; 4] {
    [((source.c2 + 2) * 30).max(120), order as u32 * 100 + 5, 160, 90]
}

fn chart_part_document(path: &str, source: Area, content: String, name: &str, order: usize, ranges: &str) -> ChartPart {
    let object = path.strip_suffix("/content.xml").expect("chart part name");
    let mut frame = String::from(r#"<draw:frame xmlns:draw="urn:oasis:names:tc:opendocument:xmlns:drawing:1.0"
        xmlns:svg="urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0"
        xmlns:xlink="http://www.w3.org/1999/xlink""#);
    let [x, y, width, height] = inserted_chart_geometry(source, order).map(|millimetres| millimetres as f64 / 10.0);
    attr("svg:width", &format!("{width}cm"), &mut frame);
    attr("svg:height", &format!("{height}cm"), &mut frame);
    attr("draw:name", name, &mut frame);
    attr("svg:x", &format!("{x}cm"), &mut frame);
    attr("svg:y", &format!("{y}cm"), &mut frame);
    frame.push_str(r#"><draw:object xlink:type="simple" xlink:show="embed" xlink:actuate="onLoad""#);
    attr("xlink:href", &format!("./{object}"), &mut frame);
    attr("draw:notify-on-update-of-ranges", ranges, &mut frame);
    frame.push_str("/></draw:frame>");
    ChartPart { path: path.into(), sheet: source.sheet, frame, content }
}

fn authored_chart(wb: &Workbook, change: &ChartChanges, source: Area, kind: ChartKind) -> Result<(String, String), String> {
    let (xml, ranges) = chart_with_layout(wb, change, source, kind)?;
    Ok((apply_point_fills(xml, change)?, ranges))
}

fn chart_with_layout(wb: &Workbook, change: &ChartChanges, source: Area, kind: ChartKind) -> Result<(String, String), String> {
    let wizard = change.options.as_ref().zip(change.series_layout.as_ref());
    let xml = chart_content(wb, source, kind, change.title.as_deref().unwrap_or(""), change.axis_titles.as_ref(), change.value_scale, wizard);
    if let Some((_, layout)) = wizard {
        let ranges = layout.ranges().map(|area| chart_address(wb, area, area.is_cell())).collect::<Vec<_>>().join(" ");
        return Ok((xml, ranges));
    }
    if let Some(layout) = &change.series_layout {
        read_linked_chart(xml.as_bytes())?.rewrite(wb, layout)
    } else if !change.series_ranges.is_empty() {
        let updated = rewrite_chart_series_ranges(xml.as_bytes(), wb, &change.series_ranges)?;
        Ok(updated)
    } else {
        Ok((xml, chart_address(wb, source, false)))
    }
}

fn inserted_charts(wb: &Workbook) -> Result<Vec<ChartPart>, String> {
    let mut authored: Vec<_> = wb.chart_changes.iter().filter_map(|(path, change)| Some((path, change, change.source?, change.kind?))).collect();
    authored.sort_unstable_by_key(|(path, change, area, _)| (change.placement.unwrap_or(*area).sheet, path.as_str()));
    let mut by_sheet = HashMap::<u16, usize>::new();
    authored.into_iter().map(|(path, change, source, kind)| {
        let placement = change.placement.unwrap_or(source);
        let order = by_sheet.entry(placement.sheet).or_default();
        let name = path.trim_end_matches("/content.xml");
        let (content, ranges) = authored_chart(wb, change, source, kind)?;
        let part = chart_part_document(path, placement, content, name, *order, &ranges);
        *order += 1;
        Ok(part)
    }).collect()
}

// Change only the outer frame geometry. The linked object, chart contents
// and range notifications remain byte-for-byte intact.
/// Isolate the changed picture from every other use of its original style.
/// Only replace the requested graphic properties. Keep the rest of the
/// template including parent, border, wrap, shadow and accessibility data.
fn apply_picture_tones(content:String,styles:&str,wb:&Workbook)->Result<String,String>{
    if wb.picture_tones.is_empty() && wb.picture_crops.is_empty(){return Ok(content);}
    let templates=style_templates(&[styles,&content],"graphic")?;
    let mut rd=Reader::new(&content);
    let mut output=String::with_capacity(content.len());
    let mut added=String::new();
    let mut found=std::collections::BTreeSet::new();
    let mut copied=0;
    let mut number=0;
    let keys=["draw:luminance","draw:contrast","draw:red","draw:green","draw:blue","draw:gamma"];
    loop {
        let start=rd.pos();
        let Some(ev)=rd.next()? else {break};
        let Ev::Start{name:"draw:frame",attrs,empty:false}=ev else {continue};
        let end=rd.pos();
        let mut member=None;
        loop {
            match rd.next()? {
                Some(Ev::Start{name,attrs,empty})=>{
                    if name=="draw:image" {
                        if let Some(href)=xml::attr(attrs,"xlink:href"){
                            let path=href.strip_prefix("./").unwrap_or(&href);
                            if wb.picture_tones.contains_key(path) || wb.picture_crops.contains_key(path){member=Some(path.to_string());}
                        }
                    }
                    if !empty {rd.skip()?;}
                }
                Some(Ev::End{name:"draw:frame"})=>break,
                None=>return Err("Incomplete picture frame.".into()),
                _=>{}
            }
        }
        let Some(path)=member else {continue};
        if !found.insert(path.clone()){return Err("Picture appears in several frames.".into());}
        let tone=wb.picture_tones.get(&path);
        let crop=wb.picture_crops.get(&path);
        let name=loop {
            number+=1;
            let n=format!("HartPictureTone{number}");
            if !templates.contains_key(&n){break n;}
        };
        let (style,body)=match xml::attr(attrs,"draw:style-name") {
            Some(n) if !n.is_empty()=>*templates.get(n.as_ref()).ok_or("Missing original picture style. Undo the adjustment.")?,
            _=>("",""),
        };
        start_tag("style:style",style,&|k|matches!(k,"style:name"|"style:display-name"|"style:family"|"xmlns:style"|"xmlns:draw"),&mut added);
        added.push_str(r#" xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0" xmlns:draw="urn:oasis:names:tc:opendocument:xmlns:drawing:1.0" style:family="graphic""#);
        attr("style:name",&name,&mut added);
        added.push('>');
        let mut props=Reader::new(body);
        let mut original="";
        let mut from=0;
        let mut to=0;
        loop {
            let pos=props.pos();
            let Some(ev)=props.next()? else {break};
            if let Ev::Start{name:"style:graphic-properties",attrs,empty}=ev {
                from=pos;to=props.pos();original=attrs;
                if !empty {
                    props.skip()?;
                    if !element_body(body,to,props.pos(),false).trim().is_empty() {
                        return Err("Nested picture properties cannot be edited safely.".into());
                    }
                    to=props.pos();
                }
                break;
            }
        }
        added.push_str(&body[..from]);
        start_tag("style:graphic-properties",original,&|k|
            crop.is_some() && matches!(k,"fo:clip"|"xmlns:fo") ||
            tone.is_some_and(|values|keys.contains(&k) ||
            values[6]>=0 && matches!(k,"draw:color-mode"|"draw:image-opacity")),&mut added);
        if let Some([top,right,bottom,left])=crop {
            attr("xmlns:fo","urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0",&mut added);
            let mm=|v:&u32|format!("{}mm",*v as f64/100.0);
            attr("fo:clip",&format!("rect({}, {}, {}, {})",mm(top),mm(right),mm(bottom),mm(left)),&mut added);
        }
        if let Some(values)=tone {
            for (k,v) in keys.iter().zip(values){attr(k,&format!("{v}%"),&mut added);}
        }
        if let Some(values)=tone.filter(|v|v[6]>=0) {
            let mode=["standard","greyscale","mono","watermark"][values[6] as usize];
            attr("draw:color-mode",mode,&mut added);
            attr("draw:image-opacity",&format!("{}%",100-values[7]),&mut added);
        }
        added.push_str("/>");
        added.push_str(&body[to..]);
        added.push_str("</style:style>");
        output.push_str(&content[copied..start]);
        start_tag("draw:frame",attrs,&|k|k=="draw:style-name",&mut output);
        attr("draw:style-name",&name,&mut output);
        output.push('>');
        copied=end;
    }
    if wb.picture_tones.keys().chain(wb.picture_crops.keys()).any(|p|!found.contains(p)){
        return Err("Could not locate an adjusted picture. Undo its adjustment.".into());
    }
    output.push_str(&content[copied..]);
    if let Some(end)=output.find("</office:automatic-styles>"){
        output.insert_str(end,&added);
    } else {
        let block=format!("<office:automatic-styles>{added}</office:automatic-styles>");
        if let Some(start)=output.find("<office:automatic-styles/>"){
            output.replace_range(start..start+"<office:automatic-styles/>".len(),&block);
        } else if let Some(start)=output.find("<office:body"){
            output.insert_str(start,&block);
        } else {return Err("Cannot add the picture style.".into());}
    }
    Ok(output)
}

fn place_frames(xml:String,wb:&Workbook) -> Result<String,String> {
    if wb.frame_edits.is_empty() {return Ok(xml);}
    let mut out=String::with_capacity(xml.len());
    let mut rd=Reader::new(&xml);
    let (mut copied,mut sheet,mut page)=(0,None,false);
    let mut found=std::collections::BTreeSet::new();
    loop {
        let start=rd.pos();
        let Some(event)=rd.next()? else {break};
        match event {
            Ev::Start {name:"table:table",attrs,empty:false} => {
                sheet=xml::attr(attrs,"table:name").and_then(|name|wb.sheet_index(&name));
            }
            Ev::End {name:"table:table"} => sheet=None,
            Ev::Start {name:"table:shapes",empty:false,..} => page=true,
            Ev::End {name:"table:shapes"} => page=false,
            Ev::Start {name:"draw:frame",attrs,empty:false} if page => {
                let Some(index)=sheet else {continue};
                let end=rd.pos();
                let mut key=None;
                loop {
                    match rd.next()? {
                        Some(Ev::Start {name,attrs,empty}) => {
                            if key.is_none() && matches!(name,"draw:object"|"draw:image") {
                                if let Some(path)=xml::attr(attrs,"xlink:href") {
                                    key=Some((index,path.strip_prefix("./").unwrap_or(&path).to_string()));
                                }
                            }
                            if !empty {rd.skip()?;}
                        }
                        Some(Ev::End {name:"draw:frame"})=>break,
                        None=>return Err("Incomplete drawing frame.".into()),
                        _=>{}
                    }
                }
                let Some(key)=key else {continue};
                let Some(values)=wb.frame_edits.get(&key) else {continue};
                if !found.insert(key) {return Err("A repeated object cannot be moved independently.".into());}
                let fields=["svg:x","svg:y","svg:width","svg:height"];
                out.push_str(&xml[copied..start]);
                start_tag("draw:frame",attrs,&|k|fields.contains(&k),&mut out);
                for (k,v) in fields.iter().zip(values) {
                    attr(k,&format!("{}mm",*v as f64 / 100.0),&mut out);
                }
                out.push('>');
                copied=end;
            }
            _=>{}
        }
    }
    if found.len()!=wb.frame_edits.len() {return Err("Unable to locate a changed frame. Undo the position change before saving.".into());}
    out.push_str(&xml[copied..]);
    Ok(out)
}

pub(crate) fn check_shape_position(source:&Original,key:(u16,String),rect:[u32;4])->Result<(),String>{
    let pkg=zip::Zip::open(&source.package)?;
    let content=pkg.read("content.xml",MAX_XML)?.ok_or("Missing original sheet.")?;
    let styles=pkg.read("styles.xml",MAX_XML)?.unwrap_or_default();
    let xml=std::str::from_utf8(&content).map_err(|_|"Unsupported sheet encoding.")?;
    let styles=std::str::from_utf8(&styles).map_err(|_|"Unsupported style encoding.")?;
    position_shapes(xml,styles,&std::collections::BTreeMap::from([(key,rect)]))?;
    Ok(())
}

fn position_shapes(xml:&str,styles:&str,edits:&std::collections::BTreeMap<(u16,String),[u32;4]>)->Result<String,String>{
    let mut output=String::with_capacity(xml.len());
    let mut reader=Reader::new(xml);
    let mut copied=0;
    let mut found=std::collections::BTreeSet::new();
    let templates=style_templates(&[styles,xml],"graphic")?;
    let mut sheet=None;
    let mut count=0usize;
    let mut page=false;
    loop {
        let start=reader.pos();
        let Some(ev)=reader.next()? else {break};
        match ev {
            Ev::Start{name:"table:table",empty,..}=>{
                sheet=if empty{None}else{u16::try_from(count).ok()};
                count+=1;
            }
            Ev::End{name:"table:table"}=>sheet=None,
            Ev::Start{name:"table:shapes",empty:false,..}=>page=true,
            Ev::End{name:"table:shapes"}=>page=false,
            Ev::Start{name,attrs,empty} if page=>{
                let after=reader.pos();
                if !empty {reader.skip()?;}
                let (Some(index),Some(label))=(sheet,xml::attr(attrs,"draw:name")) else {continue};
                let key=(index,label.into_owned());
                let Some(geometry)=edits.get(&key) else {continue};
                if !found.insert(key) || !matches!(name,"draw:rect"|"draw:ellipse") ||
                    xml::attr(attrs,"draw:transform").is_some() || xml::attr(attrs,"draw:protected").as_deref()==Some("true"){
                    return Err("Choose a unique, unprotected page rectangle or ellipse without rotation.".into());
                }
                let mut current=xml::attr(attrs,"draw:style-name").map(|n|n.into_owned()).unwrap_or_default();
                let mut seen=std::collections::HashSet::new();
                while !current.is_empty() {
                    if !seen.insert(current.clone()){return Err("Cyclic graphic style.".into());}
                    let Some((style,body))=templates.get(&current) else {return Err("Unresolved drawing style.".into())};
                    let mut properties=Reader::new(body);
                    while let Some(ev)=properties.next()? {
                        if let Ev::Start{name:"style:graphic-properties",attrs,..}=ev {
                            if xml::attr(attrs,"style:protect").is_some_and(|s|s!="none"){
                                return Err("This drawing is protected.".into());
                            }
                        }
                    }
                    current=xml::attr(style,"style:parent-style-name").map(|n|n.into_owned()).unwrap_or_default();
                }
                if *geometry==crate::workbook::REMOVED_SHAPE {
                    if ["draw:id","xml:id","draw:chain-next-name","xlink:href"].iter().any(|k|xml::attr(attrs,k).is_some()){
                        return Err("A drawing with possible object links cannot be removed safely.".into());
                    }
                    output.push_str(&xml[copied..start]);
                    copied=reader.pos();
                    continue;
                }
                let keys=["svg:x","svg:y","svg:width","svg:height"];
                output.push_str(&xml[copied..start]);
                start_tag(name,attrs,&|k|keys.contains(&k),&mut output);
                for (k,v) in keys.iter().zip(geometry){attr(k,&format!("{}mm",*v as f64/100.),&mut output);}
                output.push_str(if empty{"/>"}else{">"});
                copied=after;
            }
            Ev::Start{name,empty:false,..} if SKIPPED.contains(&name) && name!="table:shapes"=>reader.skip()?,
            _=>{}
        }
    }
    if found.len()!=edits.len(){return Err("Cannot locate a unique drawing on this sheet.".into());}
    output.push_str(&xml[copied..]);
    Ok(output)
}

fn apply_page_drawings(mut xml:String,styles:&str,wb:&Workbook,charts:&[ChartPart])->Result<String,String>{
    if !wb.shape_positions.is_empty(){xml=position_shapes(&xml,styles,&wb.shape_positions)?;}
    let mut drawings=Vec::new();
    let mut graphic=String::new();
    if !wb.page_shapes.is_empty(){
        let mut names=std::collections::HashSet::new();
        for source in [&*xml,styles] {
            let mut reader=Reader::new(source);
            while let Some(ev)=reader.next()? {
                if let Ev::Start{attrs,..}=ev {
                    for key in ["style:name","draw:name"] {
                        if let Some(name)=xml::attr(attrs,key){names.insert(name.into_owned());}
                    }
                }
            }
        }
        let mut seq=0;
        for item in wb.page_shapes.values(){
            let name=loop{
                seq+=1;
                let n=format!("HartShape{seq}");
                if names.insert(n.clone()){break n;}
            };
            if item.sheet as usize>=wb.sheets.len(){return Err("Missing drawing worksheet.".into());}
            let ns=r#" xmlns:draw="urn:oasis:names:tc:opendocument:xmlns:drawing:1.0" xmlns:svg="urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0""#;
            graphic.push_str("<style:style");
            graphic.push_str(ns);
            graphic.push_str(r#" xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0" style:family="graphic""#);
            attr("style:name",&name,&mut graphic);
            graphic.push_str("><style:graphic-properties");
            attr("draw:fill",if item.kind>=2{"none"}else{"solid"},&mut graphic);
            attr("draw:fill-color",&format!("#{:06x}",item.fill),&mut graphic);
            attr("draw:stroke",if item.thickness==0{"none"}else{"solid"},&mut graphic);
            attr("svg:stroke-width",&format!("{}mm",item.thickness as f64/100.),&mut graphic);
            attr("svg:stroke-color",&format!("#{:06x}",item.stroke),&mut graphic);
            graphic.push_str("/></style:style>");
            let tag=match item.kind {0=>"draw:rect",1=>"draw:ellipse",_=>"draw:line"};
            let mut frame=format!("<{tag}{ns}");
            attr("draw:name",&name,&mut frame);
            attr("draw:style-name",&name,&mut frame);
            let (keys,values)=if item.kind>=2 {
                let [x,y,w,h]=item.geometry;
                (["svg:x1","svg:y1","svg:x2","svg:y2"],if item.kind==2{[x,y,x+w,y+h]}else{[x,y+h,x+w,y]})
            } else {(["svg:x","svg:y","svg:width","svg:height"],item.geometry)};
            for (key,n) in keys.iter().zip(values){
                attr(key,&format!("{}mm",n as f64/100.),&mut frame);
            }
            frame.push('>');
            if !item.title.is_empty(){frame.push_str("<svg:title>");xml::escape(&item.title,&mut frame);frame.push_str("</svg:title>");}
            frame.push_str(&format!("</{tag}>"));
            drawings.push((item.sheet,frame));
        }
        if let Some(end)=xml.find("</office:automatic-styles>"){
            xml.insert_str(end,&graphic);
        } else {
            let block=format!("<office:automatic-styles>{graphic}</office:automatic-styles>");
            if let Some(start)=xml.find("<office:automatic-styles/>"){
                xml.replace_range(start..start+"<office:automatic-styles/>".len(),&block);
            } else if let Some(start)=xml.find("<office:body"){
                xml.insert_str(start,&block);
            } else {return Err("Cannot add drawing styles.".into());}
        }
    }
    write_page_frames(xml,charts,&drawings)
}

fn apply_chart_frames(xml:String,charts:&[ChartPart])->Result<String,String>{
    write_page_frames(xml,charts,&[])
}

fn write_page_frames(xml: String, charts: &[ChartPart],drawings:&[(u16,String)]) -> Result<String, String> {
    if charts.is_empty() && drawings.is_empty() {
        return Ok(xml);
    }
    let mut output = String::with_capacity(xml.len());
    let mut reader = Reader::new(&xml);
    let mut copied = 0;
    let mut sheet = 0;
    let mut frames = String::new();
    loop {
        let start = reader.pos();
        let Some(event) = reader.next()? else { break };
        match event {
            Ev::Start { name: "table:table", attrs, empty } => {
                for chart in charts.iter().filter(|chart| chart.sheet == sheet) {
                    frames.push_str(&chart.frame);
                }
                for (_,frame) in drawings.iter().filter(|(owner,_)|*owner==sheet){
                    frames.push_str(frame);
                }
                sheet += 1;
                if frames.is_empty() && !empty {
                    reader.skip()?;
                } else if !frames.is_empty() && empty {
                    output.push_str(&xml[copied..start]);
                    start_tag("table:table", attrs, &|_| false, &mut output);
                    output.push_str("><table:shapes>");
                    output.push_str(&std::mem::take(&mut frames));
                    output.push_str("</table:shapes></table:table>");
                    copied = reader.pos();
                }
            }
            Ev::Start { name: "table:shapes", attrs, empty } if !frames.is_empty() => {
                output.push_str(&xml[copied..start]);
                start_tag("table:shapes", attrs, &|_| false, &mut output);
                output.push('>');
                output.push_str(&std::mem::take(&mut frames));
                if empty {
                    output.push_str("</table:shapes>");
                }
                copied = reader.pos();
            }
            Ev::Start { name: "table:table-column" | "table:table-columns" | "table:table-header-columns"
                | "table:table-column-group" | "table:table-row" | "table:table-rows"
                | "table:table-header-rows" | "table:table-row-group", .. }
            | Ev::End { name: "table:table" } if !frames.is_empty() => {
                output.push_str(&xml[copied..start]);
                output.push_str("<table:shapes>");
                output.push_str(&std::mem::take(&mut frames));
                output.push_str("</table:shapes>");
                copied = start;
            }
            Ev::Start { name, empty: false, .. } if SKIPPED.contains(&name) => reader.skip()?,
            _ => {}
        }
    }
    output.push_str(&xml[copied..]);
    Ok(output)
}

fn add_chart_manifest(manifest: &str, charts: &[ChartPart]) -> Result<String, String> {
    if charts.is_empty() {
        return Ok(manifest.into());
    }
    let end = manifest.rfind("</manifest:manifest>").ok_or("Missing manifest root for embedded charts.")?;
    let mut result = String::with_capacity(manifest.len());
    result.push_str(&manifest[..end]);
    for chart in charts {
        result.push_str("<manifest:file-entry");
        let object = chart.path.strip_suffix("content.xml").expect("chart part name");
        attr("manifest:full-path", object, &mut result);
        result.push_str(r#" manifest:media-type="application/vnd.oasis.opendocument.chart"/><manifest:file-entry"#);
        attr("manifest:full-path", &chart.path, &mut result);
        result.push_str(r#" manifest:media-type="text/xml"/>"#);
    }
    result.push_str(&manifest[end..]);
    Ok(result)
}

// Export an Analysis sheet with one chart using the same writer as Insert chart.
pub fn save_chart(wb: &Workbook, kind: u32) -> Result<Vec<u8>, String> {
    let kind = chart_kind(match kind { 1 => 2, 2 => 1, other => other })?;
    let (height, width) = wb.sheets[0].extent();
    if height < 2 || width < 2 {
        return Err("Select categories and at least one numeric series.".into());
    }
    if matches!(kind, ChartKind::Pie) && width != 2 {
        return Err("A pie chart needs one category column and one value column.".into());
    }
    if matches!(kind, ChartKind::Scatter) {
        return Err("Use Insert chart and select an X column and a Y column for an XY scatter chart.".into());
    }
    if matches!(kind, ChartKind::Radar) {
        return Err("Use Insert chart and select a category column and at least one value column for a radar chart.".into());
    }
    if matches!(kind, ChartKind::Candlestick) {
        return Err("Use Insert chart to create a candlestick chart from its five source columns.".into());
    }
    let source = Area { sheet: 0, r1: 0, c1: 0, r2: height - 1, c2: width - 1 };
    let content = chart_content(wb, source, kind, "", None, None, None);
    let charts = [chart_part_document("Chart1/content.xml", source, content, "Analysis chart", 0, &chart_address(wb, source, false))];
    let content = apply_chart_frames(apply_widths(content_xml(wb), wb)?, &charts)?;
    Ok(package_with_charts(&content, &charts, None, "", None, false, &Default::default()))
}

fn pane_properties(rows: u32, columns: u32) -> [(&'static str,&'static str,u32);9] {
    [
            ("HorizontalSplitMode", "short", if columns > 0 { 2 } else { 0 }),
            ("VerticalSplitMode", "short", if rows > 0 { 2 } else { 0 }),
            ("HorizontalSplitPosition", "int", columns),
            ("VerticalSplitPosition", "int", rows),
            ("ActiveSplitRange", "short", u32::from(columns > 0) + 2 * u32::from(rows > 0)),
            ("PositionLeft", "int", 0),
            ("PositionRight", "int", columns),
            ("PositionTop", "int", 0),
            ("PositionBottom", "int", rows),
    ]
}

fn pane_items(rows:u32, cols:u32) -> String {
    let mut items = String::new();
    for (name, kind, value) in pane_properties(rows, cols) {
        items.push_str(&format!(r#"<config:config-item config:name="{name}" config:type="{kind}">{value}</config:config-item>"#));
    }
    items
}

fn pane_table(name: &str, rows: u32, columns: u32) -> String {
    let mut entry = String::from("<config:config-item-map-entry");
    attr("config:name", name, &mut entry);
    entry.push('>');
    entry.push_str(&pane_items(rows, columns));
    entry.push_str("</config:config-item-map-entry>");
    entry
}

// Replace only pane and scroll keys inside a sheet's saved view. Keep cursor,
// zoom, printing, calculation options and the other sheets byte for byte.
fn patch_pane_settings(xml: &str, wb: &Workbook) -> Result<String,String> {
    let mut rd = Reader::new(xml);
    let mut pending: BTreeMap<_,_> = wb.pane_edits.iter()
        .map(|(&i,&p)| (wb.sheets[i as usize].name.as_str(),p)).collect();
    let mut out = String::new();
    let mut copied = 0;
    let mut tables = false;
    loop {
        let at = rd.pos();
        let Some(ev) = rd.next()? else { break };
        match ev {
            Ev::Start { name:"config:config-item-map-named", attrs, empty:false }
                if xml::attr(attrs,"config:name").as_deref()==Some("Tables") => tables=true,
            Ev::Start { name:"config:config-item-map-entry", attrs, empty } if tables => {
                let name = xml::attr(attrs,"config:name").unwrap_or_default();
                let Some((rows,cols)) = pending.remove(name.as_ref()) else {
                    if !empty { rd.skip()?; }
                    continue;
                };
                out.push_str(&xml[copied..at]);
                if empty {
                    out.push_str(&pane_table(&name,rows,cols));
                } else {
                    out.push_str(&xml[at..rd.pos()]);
                    let mut keep = rd.pos();
                    loop {
                        let pos = rd.pos();
                        match rd.next()? {
                            Some(Ev::Start {name,attrs,empty}) => {
                                if !empty { rd.skip()?; }
                                if name == "config:config-item" && xml::attr(attrs,"config:name")
                                    .is_some_and(|k| pane_properties(rows,cols).iter().any(|p| p.0 == k.as_ref())) {
                                    out.push_str(&xml[keep..pos]);
                                    keep = rd.pos();
                                }
                            }
                            Some(Ev::End { name:"config:config-item-map-entry" }) => {
                                out.push_str(&xml[keep..pos]);
                                out.push_str(&pane_items(rows,cols));
                                out.push_str(&xml[pos..rd.pos()]);
                                break;
                            }
                            None => return Err("The saved sheet view is incomplete.".into()),
                            _ => {}
                        }
                    }
                }
                copied = rd.pos();
            }
            Ev::End { name:"config:config-item-map-named" } if tables => {
                out.push_str(&xml[copied..at]);
                for (name,(rows,cols)) in pending { out.push_str(&pane_table(name,rows,cols)); }
                out.push_str(&xml[at..]);
                return Ok(out);
            }
            _ => {}
        }
    }
    if !xml.contains("ooo:view-settings") {
        if let Some(i) = xml.find("</office:settings>") {
            if let Some(template) = frozen_view_settings(wb) {
                let body = template.split_once("<office:settings>").unwrap().1.split_once("</office:settings>").unwrap().0;
                let mut out = xml.to_string();
                let body = body.replacen("<config:config-item-set ",r#"<config:config-item-set xmlns:config="urn:oasis:names:tc:opendocument:xmlns:config:1.0" xmlns:ooo="http://openoffice.org/2004/office" "#,1);
                out.insert_str(i,&body);
                return Ok(out);
            }
            return Ok(xml.into());
        }
    }
    Err("Cannot safely change this saved view. Undo the pane change to save.".into())
}

// OpenOffice stores these booleans in the document configuration, not in
// the current cursor or pane. Limit replacement to that configuration set.
struct DisplaySettings {
    automatic: bool,
    grid_color: Option<u32>,
    sheet_tabs: bool,
    values: (bool, bool),
    set: Option<std::ops::Range<usize>>,
    entries: Vec<std::ops::Range<usize>>,
}

fn display_settings(xml: &str) -> Result<DisplaySettings, String> {
    let mut result = DisplaySettings { automatic:true, grid_color:None, sheet_tabs:true, values: (true, true), set: None, entries: Vec::new() };
    let mut reader = Reader::new(xml);
    while let Some(event) = reader.next()? {
        let Ev::Start { name: "config:config-item-set", attrs, empty } = event else { continue };
        if xml::attr(attrs, "config:name").as_deref() != Some("ooo:configuration-settings") { continue; }
        let start = xml[..reader.pos()].rfind('<').ok_or("Missing configuration start.")?;
        if !empty {
            while let Some(item) = reader.next()? {
                match item {
                    Ev::Start { name, attrs, empty } => {
                        let body = reader.pos();
                        let at = xml[..body].rfind('<').ok_or("Missing setting start.")?;
                        if !empty { reader.skip()?; }
                        if name != "config:config-item" { continue; }
                        let key = xml::attr(attrs, "config:name");
                        let value = match key.as_deref() {
                            Some("HasSheetTabs") => {
                                result.sheet_tabs = !matches!(element_body(xml,body,reader.pos(),empty).trim(),"false"|"0");
                                continue;
                            }
                            Some("GridColor") => {
                                result.grid_color = element_body(xml, body, reader.pos(), empty)
                                    .trim().parse::<u32>().ok().filter(|c| *c <= 0xffffff);
                                continue;
                            }
                            Some("AutoCalculate") => &mut result.automatic,
                            Some("ShowGrid") => &mut result.values.0,
                            Some("ShowZeroValues") => &mut result.values.1,
                            _ => continue,
                        };
                        *value = !matches!(element_body(xml,body,reader.pos(),empty).trim(),"false"|"0");
                        result.entries.push(at..reader.pos());
                    }
                    Ev::End { name: "config:config-item-set" } => break,
                    _ => {}
                }
            }
        }
        result.set = Some(start..reader.pos());
        break;
    }
    Ok(result)
}

fn write_grid_color(xml: &str, color: Option<u32>) -> Result<String,String> {
    write_view_item(xml,"GridColor","long",color.map(|c|c.to_string()))
}

// Keep repeated entries in saved views aligned with the edited workbook setting.
fn write_view_item(xml: &str, key:&str, kind:&str, value:Option<String>) -> Result<String,String> {
    let mut reader=Reader::new(xml);
    let mut output=String::new();
    let mut offset=0;
    let mut section=None;
    let mut configured=false;
    let item=value.map(|v| format!(r#"<config:config-item config:name="{key}" config:type="{kind}">{v}</config:config-item>"#))
        .unwrap_or_default();
    while let Some(event)=reader.next()? {
        match event {
            Ev::Start { name:"config:config-item-set", attrs, empty:false } => {
                section=xml::attr(attrs,"config:name").map(|v|v.into_owned());
            }
            Ev::End { name:"config:config-item-set" } => {
                if section.as_deref()==Some("ooo:configuration-settings") && !configured {
                    let end=xml[..reader.pos()].rfind('<').ok_or("Missing configuration end.")?;
                    output.push_str(&xml[offset..end]);
                    output.push_str(&item);
                    offset=end;
                    configured=true;
                }
                section=None;
            }
            Ev::Start { name:"config:config-item", attrs, empty }
                if matches!(section.as_deref(),Some("ooo:view-settings"|"ooo:configuration-settings"))
                    && xml::attr(attrs,"config:name").as_deref()==Some(key) => {
                let start=xml[..reader.pos()].rfind('<').ok_or("Missing view setting start.")?;
                output.push_str(&xml[offset..start]);
                if section.as_deref()==Some("ooo:view-settings") {output.push_str(&item);}
                if !empty { reader.skip()?; }
                offset=reader.pos();
            }
            _ => {}
        }
    }
    if !configured {return Err("Missing grid configuration.".into());}
    output.push_str(&xml[offset..]);
    Ok(output)
}

fn save_display_settings(xml: &str, options: (bool, bool), automatic: bool) -> Result<String,String> {
    let xml = xml.trim_start_matches('\u{feff}');
    let existing = display_settings(xml)?;
    let mut items = String::new();
    for (key, value) in [("ShowGrid", options.0), ("ShowZeroValues", options.1), ("AutoCalculate", automatic)] {
        items.push_str(&format!(r#"<config:config-item config:name="{key}" config:type="boolean">{value}</config:config-item>"#));
    }
    let mut out = xml.to_string();
    if let Some(range) = existing.set {
        let section = &xml[range.clone()];
        if section.ends_with("/>") {
            out.replace_range(range.end-2..range.end, &format!(">{items}</config:config-item-set>"));
        } else {
            let end = section.rfind("</config:config-item-set>").ok_or("Incomplete view settings.")?;
            out.insert_str(range.start + end, &items);
            for row in existing.entries.into_iter().rev() { out.replace_range(row, ""); }
        }
    } else {
        let end = xml.rfind("</office:settings>").ok_or("Cannot update this document's view settings.")?;
        out.insert_str(end, &format!(r#"<config:config-item-set xmlns:config="urn:oasis:names:tc:opendocument:xmlns:config:1.0" xmlns:ooo="http://openoffice.org/2004/office" config:name="ooo:configuration-settings">{items}</config:config-item-set>"#));
    }
    Ok(out)
}

fn frozen_view_settings(wb: &Workbook) -> Option<String> {
    let mut tables = String::new();
    for (index,sheet) in wb.sheets.iter().enumerate() {
        let (rows,columns) = wb.pane_edits.get(&(index as u16)).copied().unwrap_or((sheet.frozen_rows,sheet.frozen_columns));
        if rows != 0 || columns != 0 { tables.push_str(&pane_table(&sheet.name,rows,columns)); }
    }
    if tables.is_empty() && wb.display_edit.is_none() && wb.display_options == (true,true) && wb.automatic_calculation && wb.sheet_tabs {
        return None;
    }
    let mut settings = format!(r#"<?xml version="1.0" encoding="UTF-8"?>
      <office:document-settings{NAMESPACES} xmlns:config="urn:oasis:names:tc:opendocument:xmlns:config:1.0"
        xmlns:ooo="http://openoffice.org/2004/office">
      <office:settings><config:config-item-set config:name="ooo:view-settings">
        <config:config-item-map-indexed config:name="Views"><config:config-item-map-entry>
        <config:config-item config:name="ActiveTable" config:type="string">"#);
    xml::escape(&wb.sheets[0].name, &mut settings);
    settings.push_str(r#"</config:config-item><config:config-item-map-named config:name="Tables">"#);
    settings.push_str(&tables);
    settings.push_str("</config:config-item-map-named></config:config-item-map-entry></config:config-item-map-indexed>\
        </config:config-item-set></office:settings></office:document-settings>");
    let options = wb.display_edit.unwrap_or(wb.display_options);
    if options != (true,true) || !wb.automatic_calculation || wb.grid_color.is_some() || !wb.sheet_tabs {
        settings = save_display_settings(&settings, options, wb.automatic_calculation).expect("generated display settings");
        if wb.grid_color.is_some() {
            settings = write_grid_color(&settings,wb.grid_color).expect("generated grid settings");
        }
        if !wb.sheet_tabs {
            settings=write_view_item(&settings,"HasSheetTabs","boolean",Some("false".into())).expect("generated sheet tabs");
        }
    }
    Some(settings)
}

fn package_with_charts(content: &str, charts: &[ChartPart], settings: Option<&str>, named: &str, workbook:Option<&Workbook>, template: bool, pages: &(String,String)) -> Vec<u8> {
    let media_type = if template { TEMPLATE_MIME } else { MIME };
    let mut styles = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<office:document-styles{}><office:styles>\
         <style:style style:name=\"Default\" style:family=\"table-cell\"/>{named}</office:styles></office:document-styles>",
        NAMESPACES
    );
    // This generated document always has the two insertion points.
    add_page_sections(&mut styles,pages).expect("generated style document");
    let meta = new_metadata(workbook.is_some_and(|wb| wb.openoffice_417),workbook.and_then(|w|w.description.as_ref()));
    let settings_entry = if settings.is_some() {
        r#"<manifest:file-entry manifest:full-path="settings.xml" manifest:media-type="text/xml"/>"#
    } else {
        ""
    };
    let manifest = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <manifest:manifest xmlns:manifest=\"urn:oasis:names:tc:opendocument:xmlns:manifest:1.0\" manifest:version=\"1.2\">\
         <manifest:file-entry manifest:full-path=\"/\" manifest:version=\"1.2\" manifest:media-type=\"{}\"/>\
         <manifest:file-entry manifest:full-path=\"content.xml\" manifest:media-type=\"text/xml\"/>\
         <manifest:file-entry manifest:full-path=\"styles.xml\" manifest:media-type=\"text/xml\"/>\
         <manifest:file-entry manifest:full-path=\"meta.xml\" manifest:media-type=\"text/xml\"/>\
         {settings_entry}\
         </manifest:manifest>",
        media_type
    );
    let mut manifest = add_chart_manifest(&manifest, charts).expect("generated ODS manifest");
    if let Some(wb)=workbook { add_picture_manifest(&mut manifest,wb).expect("generated picture manifest"); }
    let mut entries = vec![
        ("mimetype", media_type.as_bytes(), true),
        ("content.xml", content.as_bytes(), false),
        ("styles.xml", styles.as_bytes(), false),
        ("meta.xml", meta.as_bytes(), false),
        ("META-INF/manifest.xml", manifest.as_bytes(), false),
    ];
    if let Some(wb)=workbook {
        entries.extend(wb.pictures.values().map(|p| (p.path.as_str(),p.bytes.as_ref(),false)));
    }
    entries.extend(charts.iter().map(|chart| (chart.path.as_str(), chart.content.as_bytes(), false)));
    if let Some(settings) = settings {
        entries.push(("settings.xml", settings.as_bytes(), false));
    }
    zip::write(&entries)
}

// The package a workbook was opened from, kept so that saving changes only what was edited.
pub struct Original {
    pub package: Vec<u8>,
    pub sheets: usize,
}

#[derive(Clone, Copy, PartialEq)]
enum Mode {
    Metadata,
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

// A stretch of a sheet's rows (or columns) after rows have been inserted and deleted:
// either lines of the original file, or newly inserted ones.
#[derive(Clone, Copy, PartialEq)]
enum Run {
    Orig(u32, u32),
    New(u32),
}

impl Run {
    fn len(&self) -> u32 {
        match self {
            Run::Orig(_, n) | Run::New(n) => *n,
        }
    }
}

fn split_runs(runs: Vec<Run>, at: u32) -> (Vec<Run>, Vec<Run>) {
    let (mut before, mut after) = (Vec::new(), Vec::new());
    let mut pos = 0u32;
    for run in runs {
        let n = run.len();
        if pos + n <= at {
            before.push(run);
        } else if pos >= at {
            after.push(run);
        } else {
            let k = at - pos;
            match run {
                Run::Orig(start, _) => {
                    before.push(Run::Orig(start, k));
                    after.push(Run::Orig(start + k, n - k));
                }
                Run::New(_) => {
                    before.push(Run::New(k));
                    after.push(Run::New(n - k));
                }
            }
        }
        pos += n;
    }
    (before, after)
}

// How a sheet's original rows (or columns) are laid out after the operations on it.
fn layout(ops: &[LineOp], sheet: u16, rows: bool) -> Vec<Run> {
    let max = if rows { MAX_ROW } else { MAX_COL };
    let mut runs = vec![Run::Orig(0, max)];
    for op in ops.iter().filter(|o| o.sheet == sheet && o.rows == rows) {
        let (before, rest) = split_runs(runs, op.at);
        runs = before;
        if op.insert {
            runs.push(Run::New(op.n));
            runs.extend(rest);
            runs = split_runs(runs, max).0;
        } else {
            runs.extend(split_runs(rest, op.n).1);
        }
    }
    runs
}

fn unmoved(runs: &[Run]) -> bool {
    runs.len() == 1 && matches!(runs[0], Run::Orig(0, _))
}

// What to write for part of an original element: `at` is its place in the new numbering.
enum Piece {
    New { at: u32, n: u32 },
    Kept { orig: u32, at: u32, n: u32 },
}

// Walks a layout alongside the original elements, which arrive in their original order.
struct Cursor<'r> {
    runs: &'r [Run],
    i: usize,
    used: u32,
    next: u32,
}

impl<'r> Cursor<'r> {
    fn new(runs: &'r [Run]) -> Cursor<'r> {
        Cursor { runs, i: 0, used: 0, next: 0 }
    }

    // A new line immediately after the last stored record still inherits
    // its neighbour's style and validity, even without a following record.
    fn trailing_insertions(&mut self) -> u32 {
        let start = self.next;
        while let Some(Run::New(n)) = self.runs.get(self.i) {
            self.next += n - self.used;
            self.used = 0;
            self.i += 1;
        }
        self.next - start
    }

    // Pieces for original lines `from..to`: the lines that survive, with any inserted
    // lines that come before or between them. Deleted lines produce nothing.
    fn take(&mut self, from: u32, to: u32) -> Vec<Piece> {
        let mut out = Vec::new();
        while let Some(run) = self.runs.get(self.i) {
            match *run {
                Run::New(n) => {
                    out.push(Piece::New { at: self.next, n: n - self.used });
                    self.next += n - self.used;
                    self.i += 1;
                    self.used = 0;
                }
                Run::Orig(start, n) => {
                    let cur = start + self.used;
                    if cur >= to {
                        break;
                    }
                    let first = cur.max(from);
                    let k = (start + n).min(to) - first;
                    out.push(Piece::Kept { orig: first, at: self.next + (first - cur), n: k });
                    self.next += first - cur + k;
                    self.used += first - cur + k;
                    if self.used < n {
                        break;
                    }
                    self.i += 1;
                    self.used = 0;
                    if start + n >= to {
                        // Lines inserted just after this element are written with the next
                        // one, which is their neighbour on the other side.
                        break;
                    }
                }
            }
        }
        out
    }
}

// Attributes outside cell formulas that hold cell addresses: chart data, named ranges,
// print ranges, database ranges, validation and conditional-format base cells, anchors.
const ADDRESS_ATTRS: &[&str] = &[
    "table:cell-range-address",
    "table:base-cell-address",
    "table:target-range-address",
    "table:target-cell-address",
    "table:source-cell-range-addresses",
    "table:print-ranges",
    "table:end-cell-address",
    "table:cell-address",
    "style:base-cell-address",
    "draw:notify-on-update-of-ranges",
    "chart:values-cell-range-address",
    "chart:label-cell-address",
];

fn split_outside_quotes(text: &str, sep: char) -> Vec<&str> {
    let (mut parts, mut start, mut quoted) = (Vec::new(), 0, false);
    for (i, ch) in text.char_indices() {
        if ch == '\'' {
            quoted = !quoted;
        } else if ch == sep && !quoted {
            parts.push(&text[start..i]);
            start = i + ch.len_utf8();
        }
    }
    parts.push(&text[start..]);
    parts
}

// One address such as `$Sheet1.$A$1:.$B$3`, moved by the row and column operations.
// With `collapse`, an area whose cells are all deleted shrinks onto the place they were,
// as OpenOffice does for chart data and print ranges; otherwise it becomes #REF!.
fn map_address(entry: &str, wb: &Workbook, moves: &[LineOp], collapse: bool) -> Option<String> {
    map_address_ordered(entry,wb,moves,collapse,false)
}

fn map_address_ordered(entry:&str, wb:&Workbook, moves:&[LineOp], collapse:bool, linked:bool) -> Option<String> {
    map_address_history(entry,wb,moves,collapse,if linked { &wb.cell_shifts } else { &[] },&[])
}

fn map_address_history(entry:&str, wb:&Workbook, moves:&[LineOp], collapse:bool,
                       partial:&[(usize,crate::workbook::CellShift)],
                       cuts:&[crate::workbook::RangeCut]) -> Option<String> {
    let parts = split_outside_quotes(entry, ':');
    if parts.len() > 2 {
        return None;
    }
    let read = |part: &str| -> Option<(usize, Option<u16>, CRef)> {
        let dot = split_outside_quotes(part, '.').last().map(|cell| part.len() - cell.len())?;
        let (col, row, flags) = formula::parse_cell(&part[dot..])?;
        let name = part[..dot].trim_end_matches('.').trim_start_matches('$');
        let name = name.strip_prefix('\'').and_then(|n| n.strip_suffix('\'')).map_or(name.to_string(), |n| n.replace("''", "'"));
        let sheet = if name.is_empty() { None } else { Some(wb.sheet_index(&name)?) };
        Some((dot, sheet, CRef { sheet: 0, col, row, flags }))
    };
    let (dot1, sheet1, mut a) = read(parts[0])?;
    let mut sheet = sheet1?;
    let second = match parts.get(1) {
        Some(part) => {
            let (dot2, sheet2, b) = read(part)?;
            if sheet2.map_or(false, |s| s != sheet) {
                return None;
            }
            Some((dot2, b))
        }
        None => None,
    };
    let mut b = second.map_or(a, |(_, b)| b);
    (a.sheet, b.sheet) = (sheet as i32, sheet as i32);
    let mut changed = false;
    let (mut shift_index,mut cut_index)=(0,0);
    for index in 0..=moves.len() {
        loop {
            while let Some(cut) = cuts.get(cut_index).filter(|cut| cut.after==index+shift_index) {
                cut_index+=1;
                let (src,dst)=(cut.source,cut.target);
                if src.sheet!=sheet || (a.flags|b.flags)&(formula::BAD_ROW|formula::BAD_COL)!=0 ||
                    !src.contains(a.row,a.col) || !src.contains(b.row,b.col) {continue;}
                for p in [&mut a,&mut b] {
                    p.sheet=dst.sheet as i32;
                    p.row=dst.r1+(p.row-src.r1);
                    p.col=dst.c1+(p.col-src.c1);
                }
                sheet=dst.sheet;
                changed=true;
            }
            let Some(&(position,shift))=partial.get(shift_index) else {break};
            if position!=index {break;}
            shift_index+=1;
            let range=Area{sheet,r1:a.row.min(b.row),r2:a.row.max(b.row),c1:a.col.min(b.col),c2:a.col.max(b.col)};
            if !shift.includes(range) {continue;}
            if let formula::Moved::To(x,y)=shift.op.moved(sheet,&a,&b) {
                (a,b,changed)=(x,y,true);
            }
        }
        let Some(op)=moves.get(index).filter(|op|op.sheet==sheet) else {continue};
        if collapse {
            let (lo, hi) = if op.rows { (a.row.min(b.row), a.row.max(b.row)) } else { (a.col.min(b.col), a.col.max(b.col)) };
            let (new_lo, new_hi) = op.span(lo, hi).unwrap_or((op.at, op.at));
            changed |= (new_lo, new_hi) != (lo, hi);
            if op.rows {
                (a.row, b.row) = (new_lo, new_hi);
            } else {
                (a.col, b.col) = (new_lo, new_hi);
            }
        } else if let formula::Moved::To(x, y) = op.moved(sheet, &a, &b) {
            (a, b, changed) = (x, y, true);
        }
    }
    if !changed {
        return None;
    }
    let mut out = String::new();
    if Some(sheet) != sheet1 || a.flags & (formula::BAD_ROW | formula::BAD_COL) != 0 {
        // Once a reference is broken, Calc displays the sheet token
        // verbatim. Keep required quotes but remove redundant ones.
        formula::sheet_prefix(&wb.sheets[sheet as usize].name,parts[0].starts_with('$'),&mut out);
        out.push('.');
    } else {
        out.push_str(&parts[0][..dot1]);
    }
    out.push_str(&formula::cell_text(&a));
    if let Some((dot2, _)) = second {
        out.push(':');
        if Some(sheet) != sheet1 && dot2>1 {
            formula::sheet_prefix(&wb.sheets[sheet as usize].name,parts[1].starts_with('$'),&mut out);
            out.push('.');
        } else { out.push_str(&parts[1][..dot2]); }
        out.push_str(&formula::cell_text(&b));
    }
    Some(out)
}

pub(crate) fn map_validation_list(condition: &str, wb: &Workbook, moves: &[LineOp]) -> Option<String> {
    map_list_edits(condition,wb,moves,&[])
}

// A saved list follows interleaved edits. Newly authored lists already
// use current coordinates, so only the new operation applies to them.
pub(crate) fn map_list_edits(condition:&str, wb:&Workbook, moves:&[LineOp],
                             partial:&[(usize,crate::workbook::CellShift)]) -> Option<String> {
    map_list_history(condition,wb,moves,partial,&[])
}

pub(crate) fn list_source(wb:&Workbook,condition:&str) -> Option<Area> {
    let expression=condition.strip_prefix("of:").or_else(||condition.strip_prefix("oooc:")).unwrap_or(condition);
    let argument=expression.strip_prefix("cell-content-is-in-list(")?.strip_suffix(')')?.trim();
    chart_local_area(wb,argument.strip_prefix('[')?.strip_suffix(']')?)
}

pub(crate) fn map_list_history(condition:&str,wb:&Workbook,moves:&[LineOp],
                               partial:&[(usize,crate::workbook::CellShift)],
                               cuts:&[crate::workbook::RangeCut]) -> Option<String> {
    let expression = condition.strip_prefix("of:").or_else(|| condition.strip_prefix("oooc:"))
        .unwrap_or(condition);
    let argument = expression.strip_prefix("cell-content-is-in-list(")?.strip_suffix(')')?.trim();
    let range = argument.strip_prefix('[')?.strip_suffix(']')?;
    let moved = map_address_history(range,wb,moves,false,partial,cuts)?;
    let prefix = &condition[..condition.len() - expression.len()];
    Some(format!("{prefix}cell-content-is-in-list([{moved}])"))
}

// Updates every address-holding attribute of a document for the rows and columns that moved.
// `chart` is true for an embedded chart's own document.
fn rewrite_addresses<'a>(xml: &'a str, wb: &Workbook, chart: bool) -> Cow<'a, str> {
    // Drawings anchored to the page, not to a cell, stay where they are.
    let mut page_anchored: Vec<(usize, usize)> = Vec::new();
    let mut from = 0;
    while let Some(i) = xml[from..].find("<table:shapes") {
        let end = xml[from + i..].find("</table:shapes>").map_or(xml.len(), |e| from + i + e);
        page_anchored.push((from + i, end));
        from = end;
    }
    enum Mapping {
        Addresses { collapse: bool, linked:bool, chart_link:bool },
        ValidationCondition,
    }
    let mut spots = Vec::new();
    for name in ADDRESS_ATTRS.iter().copied().chain((!chart).then_some("table:condition")) {
        // Named ranges and base cells behave like formula references.
        let collapse = chart || !name.ends_with("cell-range-address") && !name.ends_with("base-cell-address");
        let pattern = format!(" {}=\"", name);
        let mut from = 0;
        while let Some(i) = xml[from..].find(&pattern) {
            let start = from + i + pattern.len();
            let Some(len) = xml[start..].find('"') else { break };
            // Calc keeps the origins of validation and conditional style rules at their saved addresses.
            let rule_tag = match name {
                "table:base-cell-address" => Some("table:content-validation"),
                "style:base-cell-address" => Some("style:map"),
                _ => None,
            };
            let rule_base = rule_tag.is_some_and(|rule| xml[..start].rfind('<').is_some_and(|tag| {
                matches!(Reader::new(&xml[tag..]).next(), Ok(Some(Ev::Start { name, .. })) if name == rule)
            }));
            if !rule_base && !(name == "table:end-cell-address" && page_anchored.iter().any(|(a, b)| start > *a && start < *b)) {
                let mapping = if name == "table:condition" { Mapping::ValidationCondition } else { Mapping::Addresses { collapse,
                    linked:chart || matches!(name,"draw:notify-on-update-of-ranges"|"table:end-cell-address"),
                    chart_link:chart || name=="draw:notify-on-update-of-ranges" } };
                spots.push((start, start + len, mapping));
            }
            from = start + len;
        }
    }
    spots.sort_unstable_by_key(|entry| entry.0);
    let mut out = String::new();
    let mut copied = 0;
    for (start, end, mapping) in spots {
        let value = xml::unescape(&xml[start..end]);
        let replacement = match mapping {
            Mapping::Addresses { collapse, linked, chart_link } => {
                let entries = split_outside_quotes(&value, ' ');
                let mapped: Vec<Option<String>> = entries.iter().map(|e| {
                    if chart_link {
                        map_address_history(e,wb,wb.line_ops(),collapse,&wb.cell_shifts,&wb.range_cuts)
                    } else {
                        map_address_ordered(e,wb,wb.line_ops(),collapse,linked)
                    }
                }).collect();
                if mapped.iter().all(|m| m.is_none()) {
                    continue;
                }
                let joined: Vec<&str> = mapped.iter().zip(&entries).map(|(m, e)| m.as_deref().unwrap_or(e)).collect();
                joined.join(" ")
            }
            Mapping::ValidationCondition => {
                let Some(moved) = map_list_history(&value,wb,wb.line_ops(),&wb.cell_shifts,&wb.range_cuts) else { continue };
                moved
            }
        };
        out.push_str(&xml[copied..start]);
        xml::escape(&replacement, &mut out);
        copied = end;
    }
    if copied == 0 {
        return Cow::Borrowed(xml);
    }
    out.push_str(&xml[copied..]);
    Cow::Owned(out)
}

// The charts, images and shapes anchored in a cell, as raw XML.
fn drawings(cell_inner: &str) -> String {
    let mut found = String::new();
    if cell_inner.contains("<draw:") || cell_inner.contains("<dr3d:") {
        let mut rd = Reader::new(cell_inner);
        loop {
            let at = rd.pos();
            let Ok(Some(ev)) = rd.next() else { break };
            if let Ev::Start { name, empty, .. } = ev {
                if !empty && rd.skip().is_err() {
                    break;
                }
                if name.starts_with("draw:") || name.starts_with("dr3d:") {
                    found.push_str(&cell_inner[at..rd.pos()]);
                }
            }
        }
    }
    found
}

// Adds child elements to the single cell element written at `out[start..]`.
fn inject(out: &mut String, start: usize, extra: &str) {
    if out.ends_with("/>") {
        let name: String = out[start + 1..].chars().take_while(|c| !c.is_whitespace() && *c != '/' && *c != '>').collect();
        out.truncate(out.len() - 2);
        out.push('>');
        out.push_str(extra);
        out.push_str("</");
        out.push_str(&name);
        out.push('>');
    } else if let Some(close) = out[start..].rfind("</") {
        out.insert_str(start + close, extra);
    }
}

// A chart and its fallback bitmap share one anchor. Only move the
// embedded, range-linked object. Other embedded formats stay guarded.
fn movable_template(frame:&str)->Result<bool,String> {
    let mut reader=Reader::new(frame);
    let mut image=false;
    while let Some(event)=reader.next()? {
        if let Ev::Start{name,attrs,..}=event {
            match name {
                "draw:object"=>{
                    let chart=xml::attr(attrs,"xlink:href").and_then(|href|local_chart_part_from_href(&href));
                    return Ok(chart.is_some() && xml::attr(attrs,"draw:notify-on-update-of-ranges").is_some());
                }
                "draw:object-ole"|"draw:plugin"|"draw:applet"=>return Ok(false),
                "draw:image"=>image=true,
                _=>{}
            }
        }
    }
    Ok(image)
}

// A repeated cell describes one frame, not one per expanded cell. Native
// Calc uses the first column and last row of the run. Detach these frames
// before a cell edit splits the run, then move each anchor exactly once.
fn shifted_drawings<'a>(xml:&'a str,wb:&Workbook,notes:&mut BTreeMap<u64,String>) -> Result<(Cow<'a,str>,BTreeMap<u64,String>),String> {
    let mut anchors=BTreeMap::<u64,String>::new();
    let moving_notes=!wb.cell_shifts.is_empty() && xml.contains("<office:annotation");
    if !xml.contains("<draw:frame") && !moving_notes {
        return Ok((Cow::Borrowed(xml),anchors));
    }
    let mut rd=Reader::new(xml);
    let mut sheet=None;
    let mut count=0;
    let mut row=0u32;
    let mut col=0u32;
    let mut repeated=false;
    let mut removed=Vec::new();
    while let Some(event)=rd.next()? {
        match event {
            Ev::Start{name:"table:table",empty,..} => {
                sheet=(!empty).then_some(count);
                count+=1;
                row=0;
            }
            Ev::End{name:"table:table"} => sheet=None,
            Ev::Start{name:"table:table-row",attrs,..} if sheet.is_some() => {
                let n=xml::attr(attrs,"table:number-rows-repeated").and_then(|x|x.parse().ok()).unwrap_or(1u32);
                row=row.saturating_add(n);
                repeated=n!=1;
                col=0;
            }
            Ev::Start{name:"table:table-cell"|"table:covered-table-cell",attrs,empty} if sheet.is_some() => {
                let n=xml::attr(attrs,"table:number-columns-repeated").and_then(|x|x.parse().ok()).unwrap_or(1u32);
                let c=col;
                col=col.saturating_add(n);
                if empty {continue;}
                let body=rd.pos();
                rd.skip()?;
                let content=element_body(xml,body,rd.pos(),false);
                if !content.contains("<draw:frame") && !(moving_notes && content.contains("<office:annotation")) {continue;}
                let s=sheet.unwrap();
                let shifted=wb.cell_shifts.iter().any(|(_,m)|m.op.sheet==s);
                let template=repeated || n!=1;
                if !shifted && !template {continue;}
                if row==0 || row>MAX_ROW || c>=MAX_COL || n==0 || col>MAX_COL {
                    return Err("The drawing anchor is outside this worksheet.".into());
                }
                let note_target=wb.note_anchor(s,row-1,c);
                let (r,c)=wb.drawing_anchor(s,row-1,c);
                let mut inner=Reader::new(content);
                while let Some(child)=inner.next()? {
                    if let Ev::Start{name,empty,..}=child {
                        let start=content[..inner.pos()].rfind('<').ok_or("Invalid drawing tag.")?;
                        if !empty {inner.skip()?;}
                        if name=="office:annotation" && shifted && !template {
                            if let Some((nr,nc))=note_target {
                                notes.entry(crate::workbook::cell_key(s,nr,nc)).or_default()
                                    .push_str(&content[start..inner.pos()]);
                            }
                            removed.push((body+start,body+inner.pos()));
                        }
                        if name=="draw:frame" {
                            let raw=&content[start..inner.pos()];
                            if template && !movable_template(raw)? {
                                if shifted {return Err("Cannot safely shift a repeated embedded object.".into());}
                                continue;
                            }
                            anchors.entry(crate::workbook::cell_key(s,r,c)).or_default().push_str(raw);
                            removed.push((body+start,body+inner.pos()));
                        }
                    }
                }
            }
            Ev::Start{name,empty:false,..} if SKIPPED.contains(&name) => rd.skip()?,
            _=>{}
        }
    }
    if removed.is_empty() {return Ok((Cow::Borrowed(xml),anchors));}
    let mut stripped=String::with_capacity(xml.len());
    let mut copied=0;
    for (start,end) in removed {
        stripped.push_str(&xml[copied..start]);
        copied=end;
    }
    stripped.push_str(&xml[copied..]);
    Ok((Cow::Owned(stripped),anchors))
}

struct Patch<'a> {
    anchors:BTreeMap<u64,String>,
    notes:BTreeMap<u64,String>,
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
    // Per sheet: how its rows and columns are laid out after insertions and deletions.
    row_runs: Vec<Vec<Run>>,
    col_runs: Vec<Vec<Run>>,
    // Merged areas of the current sheet in the new numbering: (row, last row, column, last column).
    merges: RefCell<Vec<(u32, u32, u32, u32)>>,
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
        for key in wb.comments.keys().chain(wb.validations.keys()).copied().chain(wb.formatted_cells().map(|(k, _)| k)).chain(wb.pictures.keys().copied()) {
            let (sheet, r, c) = ((key >> 32) as usize, (key & 0xfffff) as u32, ((key >> 20) & 0xfff) as u32);
            plan[sheet].entry(r).or_default().entry(c).or_insert(Mode::Metadata);
        }
        for &(a,_) in &wb.merge_edits {
            for r in a.r1..=a.r2 {
                let cells = plan[a.sheet as usize].entry(r).or_default();
                for c in a.c1..=a.c2 { cells.entry(c).or_insert(Mode::Metadata); }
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
            anchors:BTreeMap::new(),
            notes:BTreeMap::new(),
            wb,
            excluded,
            plan,
            prefix,
            can_style: xml.contains("xmlns:number=") && xml.contains("xmlns:style="),
            styled: std::cell::Cell::new(false),
            // A newly derived cell style can point to a number style from
            // the original package. Resolve both before choosing value types.
            kinds: {
                let active:BTreeMap<_,_>=wb.formatted_cells().map(|(_, (name,xml))|
                    (name,xml.split('\x1f').next().unwrap_or_default())).collect();
                let mut sources=vec![styles,&xml[..xml.find("<office:body").unwrap_or(xml.len())]];
                sources.extend(active.into_values());
                style_kinds(&sources)
            },
            columns: RefCell::new(Vec::new()),
            has_default: styles.contains("style:name=\"Default\""),
            origin_styles: collect_styles(xml, wb),
            row_runs: (0..wb.sheets.len()).map(|s| layout(wb.line_ops(), s as u16, true)).collect(),
            col_runs: (0..wb.sheets.len()).map(|s| layout(wb.line_ops(), s as u16, false)).collect(),
            merges: RefCell::new(Vec::new()),
        }
    }

    fn moved(&self, sheet: usize) -> bool {
        self.row_runs.get(sheet).map_or(false, |r| !unmoved(r)) || self.col_runs.get(sheet).map_or(false, |c| !unmoved(c))
    }

    // A merged cell's attributes with its spans adjusted for rows and columns inserted
    // into, or deleted from, the merged area.
    fn respan<'t>(&self, attrs: &'t str, sheet: usize, orow: Option<u32>, ocol: u32, r: u32, c: u32) -> Cow<'t, str> {
        if !attrs.contains("-spanned") {
            return Cow::Borrowed(attrs);
        }
        let count = |name: &str| -> u32 { xml::attr(attrs, name).and_then(|v| v.parse().ok()).unwrap_or(1).max(1) };
        let after = |rows: bool, lo: u32, n: u32| -> u32 {
            let ops = self.wb.line_ops().iter().filter(|o| o.sheet == sheet as u16 && o.rows == rows);
            ops.fold(Some((lo, lo + n - 1)), |span, op| span.and_then(|(a, b)| op.span(a, b))).map_or(1, |(a, b)| b - a + 1)
        };
        let across = after(false, ocol, count("table:number-columns-spanned"));
        let down = orow.map_or(count("table:number-rows-spanned"), |o| after(true, o, count("table:number-rows-spanned")));
        if across > 1 || down > 1 {
            self.merges.borrow_mut().push((r, r + down - 1, c, c + across - 1));
        }
        let mut out = String::new();
        start_tag("", attrs, &|k| k == "table:number-columns-spanned" || k == "table:number-rows-spanned", &mut out);
        out.remove(0);
        if across > 1 || attrs.contains("table:number-columns-spanned") {
            attr("table:number-columns-spanned", &across.to_string(), &mut out);
        }
        if down > 1 || attrs.contains("table:number-rows-spanned") {
            attr("table:number-rows-spanned", &down.to_string(), &mut out);
        }
        Cow::Owned(out)
    }

    // Empty cells, styled like a neighbour, for inserted rows and columns. Cells inside a
    // merged area are written as covered.
    fn blank_cells(&self, r: u32, c: u32, n: u32, style: &str, out: &mut String) {
        let merges = self.merges.borrow();
        let covered = |col: u32| merges.iter().any(|m| r >= m.0 && r <= m.1 && col >= m.2 && col <= m.3 && (r, col) != (m.0, m.2));
        let mut at = c;
        while at < c + n {
            let kind = covered(at);
            let mut end = if merges.is_empty() { c + n } else { at + 1 };
            while end < c + n && covered(end) == kind {
                end += 1;
            }
            out.push_str(if kind { "<table:covered-table-cell" } else { "<table:table-cell" });
            out.push_str(style);
            repeat_attr("table:number-columns-repeated", end - at, out);
            out.push_str("/>");
            at = end;
        }
    }

    // Inserted cells at new columns `c..c+n`, formatted like `like` (a style and the
    // original column it belongs to); planned edits among them are written in place.
    #[allow(clippy::too_many_arguments)]
    fn new_cells(
        &self,
        sheet: usize,
        r: u32,
        c: u32,
        n: u32,
        like: Option<&(Option<String>, Option<String>, u32)>,
        changes: &mut std::iter::Peekable<std::collections::btree_map::Iter<'_, u32, Mode>>,
        extra: &mut BTreeMap<u32, String>,
        out: &mut String,
    ) -> Result<(), String> {
        let mut style = String::new();
        if let Some(name) = like.and_then(|(s, _, _)| s.as_deref()) {
            attr("table:style-name", name, &mut style);
        }
        if let Some(rule) = like.and_then(|(_, v, _)| v.as_deref()) {
            attr("table:content-validation-name", rule, &mut style);
        }
        let ocol = like.map(|(_, _, o)| *o);
        let mut next = c;
        loop {
            let planned = changes.peek().map(|(&k, _)| k).filter(|&k| k < c + n);
            let anchored = extra.range(next..c + n).next().map(|(&k, _)| k);
            let Some(col) = planned.into_iter().chain(anchored).min() else { break };
            if col > next {
                self.blank_cells(r, next, col - next, &style, out);
            }
            let start = out.len();
            match changes.next_if(|(k, _)| **k == col) {
                Some((_, &mode)) => self.patch_cell("table:table-cell", &style, "", sheet, r, col, mode, ocol, out)?,
                None => self.blank_cells(r, col, 1, &style, out),
            }
            if let Some(x) = extra.remove(&col) {
                inject(out, start, &x);
            }
            next = col + 1;
        }
        if next < c + n {
            self.blank_cells(r, next, c + n - next, &style, out);
        }
        Ok(())
    }

    // Writes one original row (or `repeat` identical ones) of a sheet whose rows or columns
    // have moved, at new row `r`. With `blank`, writes an inserted row instead: empty
    // cells formatted like the given row, which is the one above it.
    #[allow(clippy::too_many_arguments)]
    fn moved_row(
        &self,
        row_attrs: &str,
        inner: &str,
        sheet: usize,
        orow: Option<u32>,
        r: u32,
        plan: Option<&BTreeMap<u32, Mode>>,
        repeat: u32,
        blank: bool,
        // Drawings to anchor in this row, by new column: those of deleted rows above it.
        mut extra: BTreeMap<u32, String>,
        out: &mut String,
    ) -> Result<(), String> {
        start_tag("table:table-row", row_attrs, &|k| k == "table:number-rows-repeated", out);
        repeat_attr("table:number-rows-repeated", repeat, out);
        out.push('>');
        let none = BTreeMap::new();
        let mut changes = plan.unwrap_or(&none).iter().peekable();
        let mut cursor = Cursor::new(&self.col_runs[sheet]);
        let mut col = 0u32;
        let mut left: Option<(Option<String>, Option<String>, u32)> = None;
        let before = out.len();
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
                if !blank {
                    out.push_str(&inner[at..end]);
                }
                continue;
            }
            let cell_inner = element_body(inner, body, end, empty);
            let width: u32 = xml::attr(attrs, "table:number-columns-repeated").and_then(|v| v.parse().ok()).unwrap_or(1).max(1);
            let style = xml::attr(attrs, "table:style-name").map(|s| s.into_owned());
            let validation = xml::attr(attrs,"table:content-validation-name").map(|v| v.into_owned());
            let pieces = cursor.take(col, col.saturating_add(width));
            if !blank && !pieces.iter().any(|p| matches!(p, Piece::Kept { orig, .. } if *orig == col)) {
                // The cell's column was deleted: what was anchored in it moves to the cell
                // that takes its place.
                let anchored = drawings(cell_inner);
                if !anchored.is_empty() {
                    let to = pieces.iter().find_map(|p| if let Piece::Kept { at, .. } = p { Some(*at) } else { None });
                    extra.entry(to.unwrap_or(cursor.next)).or_default().push_str(&anchored);
                }
            }
            for piece in pieces {
                match piece {
                    Piece::New { at: c, n } => self.new_cells(sheet, r, c, n, left.as_ref(), &mut changes, &mut extra, out)?,
                    Piece::Kept { orig, at: c, n } if blank => {
                        self.new_cells(sheet, r, c, n, Some(&(style.clone(), validation.clone(), orig)), &mut changes, &mut extra, out)?;
                        left = Some((style.clone(), validation.clone(), orig + n - 1));
                    }
                    Piece::Kept { orig, at: c, n } => {
                        let attrs = self.respan(attrs, sheet, orow, orig, r, c);
                        let mut next = c;
                        loop {
                            let planned = changes.peek().map(|(&k, _)| k).filter(|&k| k < c + n);
                            let anchored = extra.range(next..c + n).next().map(|(&k, _)| k);
                            let Some(stop) = planned.into_iter().chain(anchored).min() else { break };
                            if stop > next {
                                copy_cell(name, &attrs, cell_inner, empty, stop - next, out);
                            }
                            let start = out.len();
                            match changes.next_if(|(k, _)| **k == stop) {
                                Some((_, &mode)) => {
                                    self.patch_cell(name, &attrs, cell_inner, sheet, r, stop, mode, Some(orig + (stop - c)), out)?
                                }
                                None => copy_cell(name, &attrs, cell_inner, empty, 1, out),
                            }
                            if let Some(x) = extra.remove(&stop) {
                                inject(out, start, &x);
                            }
                            next = stop + 1;
                        }
                        if next < c + n {
                            copy_cell(name, &attrs, cell_inner, empty, c + n - next, out);
                        }
                        left = Some((style.clone(), validation.clone(), orig + n - 1));
                    }
                }
            }
            col = col.saturating_add(width);
        }
        let edge=cursor.next;
        let inserted=cursor.trailing_insertions();
        if inserted>0 {
            self.new_cells(sheet,r,edge,inserted,left.as_ref(),&mut changes,&mut extra,out)?;
        }
        // Cells beyond the row's last one: planned edits, and anything still to anchor.
        let mut next = cursor.next;
        loop {
            let planned = changes.peek().map(|(&k, _)| k);
            let anchored = extra.keys().next().copied();
            let Some(c) = planned.into_iter().chain(anchored).min() else { break };
            if c > next {
                self.filler(c - next, out);
            }
            let start = out.len();
            match changes.next_if(|(k, _)| **k == c) {
                Some((_, &mode)) => self.patch_cell("table:table-cell", "", "", sheet, r, c, mode, None, out)?,
                None => self.filler(1, out),
            }
            if let Some(x) = extra.remove(&c) {
                inject(out, start, &x);
            }
            next = c.max(next) + 1;
        }
        if out.len() == before {
            self.filler(1, out);
        }
        out.push_str("</table:table-row>");
        Ok(())
    }

    // Writes new rows `at..at+n` from one original row element: either that row itself
    // (`orig` is its first original row) or, with `blank`, inserted rows formatted like it.
    #[allow(clippy::too_many_arguments)]
    fn moved_rows(
        &self,
        attrs: &str,
        inner: &str,
        sheet: usize,
        orig: Option<u32>,
        at: u32,
        n: u32,
        blank: bool,
        // Drawings to anchor in the first of these rows, by new column.
        mut extra: BTreeMap<u32, String>,
        out: &mut String,
    ) -> Result<(), String> {
        // A row with no moved columns and no merged cells can be copied as it stands.
        let as_is = !blank && unmoved(&self.col_runs[sheet]) && !inner.contains("-spanned");
        let orow = |r: u32| orig.map(|o| o + (r - at));
        let mut next = at;
        loop {
            let planned = self.plan[sheet].range(next..at + n).next();
            let first = if extra.is_empty() { None } else { Some(next) };
            let Some(r) = planned.map(|(&r, _)| r).into_iter().chain(first).min() else { break };
            if r > next {
                if as_is {
                    copy_row(attrs, r - next, inner, out);
                } else {
                    self.moved_row(attrs, inner, sheet, orow(next), next, None, r - next, blank, BTreeMap::new(), out)?;
                }
            }
            let cols = planned.filter(|(&p, _)| p == r).map(|(_, cols)| cols);
            self.moved_row(attrs, inner, sheet, orow(r), r, cols, 1, blank, std::mem::take(&mut extra), out)?;
            next = r + 1;
        }
        if next < at + n {
            if as_is {
                copy_row(attrs, at + n - next, inner, out);
            } else {
                self.moved_row(attrs, inner, sheet, orow(next), next, None, at + n - next, blank, BTreeMap::new(), out)?;
            }
        }
        Ok(())
    }

    // What is anchored in the cells of a deleted row, by the new column it moves to.
    fn row_drawings(&self, inner: &str, sheet: usize, into: &mut BTreeMap<u32, String>) {
        if !inner.contains("<draw:") && !inner.contains("<dr3d:") {
            return;
        }
        let mut cursor = Cursor::new(&self.col_runs[sheet]);
        let mut col = 0u32;
        let mut rd = Reader::new(inner);
        while let Ok(Some(ev)) = rd.next() {
            let Ev::Start { name, attrs, empty } = ev else { continue };
            let body = rd.pos();
            if !empty && rd.skip().is_err() {
                return;
            }
            if name != "table:table-cell" && name != "table:covered-table-cell" {
                continue;
            }
            let width: u32 = xml::attr(attrs, "table:number-columns-repeated").and_then(|v| v.parse().ok()).unwrap_or(1).max(1);
            let pieces = cursor.take(col, col.saturating_add(width));
            let anchored = drawings(element_body(inner, body, rd.pos(), empty));
            if !anchored.is_empty() {
                let to = pieces.iter().find_map(|p| if let Piece::Kept { at, .. } = p { Some(*at) } else { None });
                into.entry(to.unwrap_or(cursor.next)).or_default().push_str(&anchored);
            }
            col = col.saturating_add(width);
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
    fn typed(&self, v: &Value, fmt: Fmt, attrs: &str, style: bool,
        number: Option<(Fmt, Option<&str>)>, out: &mut String) {
        let mut fmt = fmt;
        if let Value::Num(n) = v {
            fmt = match number.map_or(fmt, |(f, _)| f) {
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
                if let Some((_, Some(code))) = number {
                    attr("office:currency", code, out);
                } else if let Some(code) = xml::attr(attrs, "office:currency") {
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
                self.patch_cell(name, attrs, cell_inner, sheet, r, c, mode, Some(c), out)?;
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
            self.patch_cell("table:table-cell", "", "", sheet, r, c, mode, None, out)?;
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
        // The cell's column in the original file, or None when the file has no cell here.
        // OpenOffice applies a column's default style only to the cells a file contains.
        ocol: Option<u32>,
        out: &mut String,
    ) -> Result<(), String> {
        let key = crate::workbook::cell_key(sheet as u16, r, c);
        let edited_span = self.wb.merge_edits.iter().rev()
            .find(|(a,_)| a.sheet as usize == sheet && a.contains(r,c));
        let mut replacement = String::new();
        let (name,attrs) = if let Some((a,add)) = edited_span {
            start_tag("",attrs,&|k| matches!(k,"table:number-columns-spanned"|"table:number-rows-spanned"),&mut replacement);
            replacement.remove(0);
            let anchor = r==a.r1 && c==a.c1;
            if *add && anchor {
                repeat_attr("table:number-columns-spanned",a.c2-a.c1+1,&mut replacement);
                repeat_attr("table:number-rows-spanned",a.r2-a.r1+1,&mut replacement);
            }
            (if *add && !anchor { "table:covered-table-cell" } else { "table:table-cell" },replacement.as_str())
        } else { (name,attrs) };
        let mut annotation = String::new();
        write_picture(self.wb,key,&mut annotation);
        if let Some(frame)=self.anchors.get(&key) {annotation.push_str(frame);}
        let with_note;
        let inner = if let Some(raw)=self.notes.get(&key) {
            with_note=format!("{raw}{inner}");
            with_note.as_str()
        } else { inner };
        let filtered;
        let inner = if let Some(comment) = self.wb.comments.get(&key) {
            // Drawings in this cell must not suppress a newly edited note.
            let mut edited=String::new();
            if let Some(source) = &comment.source {
                // Discard destination metadata, then carry or edit the source note.
                let mut discard = String::new();
                filtered = update_comment(inner, comment, &mut discard)?;
                edited.push_str(&source.xml);
            } else {
                filtered = update_comment(inner, comment, &mut edited)?;
            }
            annotation.push_str(&edited);
            &filtered
        } else {
            inner
        };
        let changed_rule = self.wb.validations.contains_key(&key);
        let direct = self.wb.format_at(key).map(|(name, _)| name.as_str());
        let number = self.wb.format_at(key).and_then(|(_, xml)| authored_number(xml));
        let numeric = match self.wb.cell(sheet as u16, r, c) {
            Some(Cell::Num(_, _)) => true,
            Some(Cell::Formula(f)) => matches!(self.wb.formulas[*f as usize].value, Value::Num(_))
                && !self.excluded.get(*f as usize).copied().unwrap_or(true),
            _ => false,
        };
        let mode = if mode == Mode::Metadata && number.is_some() && numeric { Mode::Refresh } else { mode };
        if mode == Mode::Metadata {
            start_tag(name, attrs, &|k| k == "table:number-columns-repeated"
                || (changed_rule && k == "table:content-validation-name")
                || (direct.is_some() && k == "table:style-name"), out);
            if let Some(style) = direct { attr("table:style-name", style, out); }
            validation_attr(self.wb, key, out);
            out.push('>');
            out.push_str(&annotation);
            out.push_str(inner);
            out.push_str("</");
            out.push_str(name);
            out.push('>');
            return Ok(());
        }
        let in_file = ocol.is_some();
        let cell = self.wb.cell(sheet as u16, r, c);
        let replace_formula = mode == Mode::Edited || !matches!(cell, Some(Cell::Formula(_)));
        // A cell whose content was copied, moved or sorted here takes the format of the
        // cell it came from, as in OpenOffice.
        let carried: Option<Option<&str>> = self
            .wb
            .style_origin(sheet as u16, r, c)
            .map(|origin| direct.or_else(|| origin.and_then(|k| self.origin_styles.get(&k)).map(|s| s.as_str())));
        start_tag(
            name,
            attrs,
            &|k| {
                VALUE_ATTRS.contains(&k)
                    || (changed_rule && k == "table:content-validation-name")
                    || (replace_formula && FORMULA_ATTRS.contains(&k))
                    || (carried.is_some() && k == "table:style-name")
            },
            out,
        );
        validation_attr(self.wb, key, out);
        let kept = xml::attr(attrs, "table:style-name");
        let (own_style, in_file): (Option<&str>, bool) = match carried {
            Some(Some(style)) => {
                attr("table:style-name", style, out);
                (Some(style), true)
            }
            Some(None) => (None, false),
            None => (kept.as_deref(), in_file),
        };
        let styled_as = if in_file { self.style_kind(own_style, ocol.unwrap_or(c)) } else { Fmt::General };
        let mut value = String::new();
        match (mode, cell) {
            (Mode::Strip, Some(Cell::Formula(_))) | (_, None) => value.push('>'),
            (Mode::Refresh, Some(Cell::Formula(f))) => {
                // The formula is unchanged, so its result keeps the type the file gave it.
                let fc = &self.wb.formulas[*f as usize];
                let fmt = stored_kind(attrs).unwrap_or(if fc.fmt != Fmt::General { fc.fmt } else { styled_as });
                self.typed(&fc.value, fmt, attrs, false, number, &mut value);
            }
            (_, Some(cell)) => {
                let (v, own) = match cell {
                    Cell::Num(n, fmt) => (Value::Num(*n), *fmt),
                    Cell::Text(s) => (Value::Text(s.clone()), Fmt::General),
                    Cell::Formula(f) => {
                        let fc = &self.wb.formulas[*f as usize];
                        write_formula_attributes(self.wb, fc, self.prefix, &mut value);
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
                self.typed(&v, fmt, attrs, add_style, number, &mut value);
            }
        }
        // `value` is the remaining attributes, the closing '>' and the text paragraphs.
        let close = value.find('>').map_or(value.len(), |i| i + 1);
        if !in_file && !value[..close].contains("table:style-name=") {
            self.plain_attr(out);
        }
        out.push_str(&value[..close]);
        out.push_str(&annotation);
        keep_children(inner, true, out)?;
        out.push_str(&value[close..]);
        keep_children(inner, false, out)?;
        out.push_str("</");
        out.push_str(name);
        out.push('>');
        Ok(())
    }
}

// U+001F is not an XML 1.0 character. It separates the automatic cell
// style from named conditional targets which belong in styles.xml.
fn named_formats(wb: &Workbook) -> String {
    let active: BTreeMap<_, _> = wb.formatted_cells().map(|(_, (name, xml))| (name, xml)).collect();
    let named: std::collections::BTreeSet<_> = active.values()
        .flat_map(|xml| xml.split('\x1f').skip(1)).collect();
    named.into_iter().chain(wb.user_styles.values().map(String::as_str)).collect()
}

// Remove only definitions deliberately replaced in the editor. Their new
// versions are inserted alongside other named styles in the same package.
fn keep_other_styles<'a>(styles:&'a str, wb:&Workbook) -> Result<Cow<'a,str>,String> {
    if wb.user_styles.is_empty() { return Ok(Cow::Borrowed(styles)); }
    let mut rd=Reader::new(styles);
    let mut out=String::new();
    let mut copied=0;
    loop {
        let at=rd.pos();
        let Some(event)=rd.next()? else { break };
        if let Ev::Start { name:"style:style",attrs,empty }=event {
            if xml::attr(attrs,"style:family").as_deref()==Some("table-cell")
                && xml::attr(attrs,"style:name").is_some_and(|n|wb.user_styles.contains_key(n.as_ref())) {
                if !empty { rd.skip()?; }
                out.push_str(&styles[copied..at]);
                copied=rd.pos();
            }
        }
    }
    out.push_str(&styles[copied..]);
    Ok(Cow::Owned(out))
}

fn add_cell_formats(out: &mut String, wb: &Workbook) {
    let active: BTreeMap<_, _> = wb.formatted_cells().map(|(_, (name, xml))| (name, xml)).collect();
    if active.is_empty() { return; }
    let mut defs = String::new();
    for xml in active.values() { defs.push_str(xml.split('\x1f').next().unwrap_or_default()); }
    add_automatic_styles(out,&defs);
}

fn add_automatic_styles(out:&mut String, defs:&str) {
    if let Some(i) = out.find("</office:automatic-styles>") {
        out.insert_str(i, &defs);
    } else {
        let section = format!("<office:automatic-styles>{defs}</office:automatic-styles>");
        if let Some(i) = out.find("<office:automatic-styles/>") {
            out.replace_range(i..i + "<office:automatic-styles/>".len(), &section);
        } else if let Some(i) = out.find("<office:body") {
            out.insert_str(i, &section);
        }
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
    let mut notes=BTreeMap::new();
    let (clean,anchors)=shifted_drawings(xml,wb,&mut notes)?;
    let xml=clean.as_ref();
    let mut p = Patch::new(xml, styles, wb, excluded);
    for key in anchors.keys().chain(notes.keys()).copied() {
        let (s,r,c)=((key>>32) as usize,(key&0xf_ffff) as u32,((key>>20)&0xfff) as u32);
        let rows=p.plan.get_mut(s).ok_or("A drawing lost its worksheet.")?;
        rows.entry(r).or_default().entry(c).or_insert(Mode::Metadata);
    }
    p.anchors=anchors;
    p.notes=notes;
    let mut out = String::with_capacity(xml.len() + 4096);
    let mut rd = Reader::new(xml);
    let mut copied = 0usize;
    let mut sheet: Option<usize> = None;
    let mut seen = 0usize;
    let mut row = 0u32;
    // Where rows added below the existing ones go: just after the last row or row group.
    let mut rows_end: Option<usize> = None;
    // For a sheet whose rows or columns have moved: where we are in its new layout, the
    // last original row and column written (inserted ones are formatted like them).
    let mut row_cursor = Cursor::new(&[]);
    let mut col_cursor = Cursor::new(&[]);
    let mut above: (&str, &str) = ("", "");
    let mut left_column: &str = "";
    let mut declared = 0u32;
    // Drawings anchored in deleted rows, waiting for the next row to be written.
    let mut adrift: BTreeMap<u32, String> = BTreeMap::new();
    // The current sheet's column declarations: (first column after the group, attributes).
    let mut declarations: Vec<(u32, &str)> = Vec::new();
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
                p.merges.borrow_mut().clear();
                row_cursor = Cursor::new(p.row_runs.get(idx).map_or(&[], |r| r.as_slice()));
                col_cursor = Cursor::new(p.col_runs.get(idx).map_or(&[], |c| c.as_slice()));
                (above, left_column, declared) = (("", ""), "", 0);
                declarations.clear();
                if !empty && p.col_runs.get(idx).map_or(false, |c| !unmoved(c)) {
                    // Read this sheet's column declarations ahead: an inserted column takes
                    // the width of the column it pushes along, which may be declared later.
                    let mut ahead = Reader::new(&xml[rd.pos()..]);
                    while let Ok(Some(ev)) = ahead.next() {
                        match ev {
                            Ev::Start { name: "table:table-column", attrs, .. } => {
                                let n: u32 =
                                    xml::attr(attrs, "table:number-columns-repeated").and_then(|v| v.parse().ok()).unwrap_or(1).max(1);
                                let end = declarations.last().map_or(0, |d: &(u32, &str)| d.0).saturating_add(n);
                                declarations.push((end, attrs));
                            }
                            Ev::Start { name: "table:table-row", .. } | Ev::End { name: "table:table" } => break,
                            _ => {}
                        }
                    }
                }
                let print_edit = wb.print_areas.contains_key(&(idx as u16));
                let changed = wb.sheets.get(idx).filter(|tab| tab.protected != tab.original_protected);
                let edit_tag = print_edit || changed.is_some();
                if edit_tag {
                    if changed.is_some() && xml::attr(attrs,"table:protection-key").is_some() {
                        return Err("Cannot replace existing sheet protection.".into());
                    }
                    out.push_str(&xml[copied..at]);
                    start_tag("table:table",attrs,&|k|
                        (print_edit && matches!(k,"table:print" | "table:print-ranges")) ||
                        (changed.is_some() && k=="table:protected"),&mut out);
                    if print_edit { print_range_attr(wb,idx,&mut out); }
                    if changed.is_some_and(|tab| tab.protected) { attr("table:protected","true",&mut out); }
                    out.push('>');
                    copied = rd.pos();
                }
                if !empty {
                    sheet = Some(idx);
                } else {
                    if p.has_rows_from(idx, 0) || edit_tag {
                        if !edit_tag {
                            out.push_str(&xml[copied..at]);
                            start_tag("table:table", attrs, &|_| false, &mut out);
                            out.push('>');
                        }
                        p.new_rows(idx, 0, &mut out)?;
                        out.push_str("</table:table>");
                        copied = rd.pos();
                    }
                    table_done = true;
                }
            }
            Ev::Start { name: "table:scenario", attrs, empty } if sheet.is_some() => {
                if let Some(case) = wb.sheets.get(sheet.unwrap()).and_then(|sh| sh.scenario.as_ref()) {
                    let active = matches!(xml::attr(attrs,"table:is-active").as_deref(),Some("true"|"1"));
                    let moved = wb.line_ops().iter().any(|op| op.sheet == case.base);
                    if active != case.active || moved {
                        out.push_str(&xml[copied..at]);
                        start_tag("table:scenario",attrs,&|k| k=="table:is-active" || (moved && k=="table:scenario-ranges"),&mut out);
                        if moved {
                            let ranges = case.ranges.iter().map(|a|
                                chart_address(wb,Area{sheet:sheet.unwrap() as u16,..*a},false))
                                .collect::<Vec<_>>().join(" ");
                            attr("table:scenario-ranges",&ranges,&mut out);
                        }
                        attr("table:is-active",if case.active {"true"} else {"false"},&mut out);
                        out.push_str(if empty {"/>" } else {">"});
                        copied = rd.pos();
                    }
                }
            }
            Ev::Start { name: "table:table-column", attrs, empty } if sheet.is_some() => {
                let repeat: u32 =
                    xml::attr(attrs, "table:number-columns-repeated").and_then(|v| v.parse().ok()).unwrap_or(1).max(1);
                let style = xml::attr(attrs, "table:default-cell-style-name").map_or(String::new(), |s| s.into_owned());
                {
                    let mut columns = p.columns.borrow_mut();
                    let end = columns.last().map_or(0, |c| c.0).saturating_add(repeat);
                    columns.push((end, style));
                }
                if !unmoved(&p.col_runs[sheet.unwrap_or(0)]) {
                    // Columns were inserted or deleted: declare them again in their new order.
                    // An inserted column takes its width from the column it pushed along and
                    // its cell format from the column to its left, as in OpenOffice.
                    if !empty {
                        rd.skip()?;
                    }
                    out.push_str(&xml[copied..at]);
                    let pieces = col_cursor.take(declared, declared.saturating_add(repeat));
                    for (j, piece) in pieces.iter().enumerate() {
                        match *piece {
                            Piece::New { n, .. } => {
                                // The original column these new ones were inserted before.
                                let pushed = pieces[j..].iter().find_map(|p| if let Piece::Kept { orig, .. } = p { Some(*orig) } else { None });
                                let width_of = |i: u32| -> &str {
                                    let col = pushed.unwrap_or(declared).saturating_add(i);
                                    declarations.iter().find(|d| col < d.0).or(declarations.last()).map_or(attrs, |d| d.1)
                                };
                                let own = |k: &str| k == "table:number-columns-repeated" || k == "table:default-cell-style-name";
                                let mut i = 0;
                                while i < n {
                                    let like = width_of(i);
                                    let mut k = 1;
                                    while i + k < n && width_of(i + k) == like {
                                        k += 1;
                                    }
                                    start_tag("table:table-column", like, &own, &mut out);
                                    if let Some(format) = xml::attr(left_column, "table:default-cell-style-name") {
                                        attr("table:default-cell-style-name", &format, &mut out);
                                    }
                                    repeat_attr("table:number-columns-repeated", k, &mut out);
                                    out.push_str("/>");
                                    i += k;
                                }
                            }
                            Piece::Kept { n, .. } => {
                                left_column = attrs;
                                start_tag("table:table-column", attrs, &|k| k == "table:number-columns-repeated", &mut out);
                                repeat_attr("table:number-columns-repeated", n, &mut out);
                                out.push_str("/>");
                            }
                        }
                    }
                    copied = rd.pos();
                }
                declared = declared.saturating_add(repeat);
            }
            Ev::Start { name: "table:table-row", attrs, empty } if sheet.is_some() && p.moved(sheet.unwrap_or(0)) => {
                let s = sheet.unwrap_or(0);
                let repeat: u32 =
                    xml::attr(attrs, "table:number-rows-repeated").and_then(|v| v.parse().ok()).unwrap_or(1).max(1);
                let body = rd.pos();
                if !empty {
                    rd.skip()?;
                }
                let end = rd.pos();
                let inner = element_body(xml, body, end, empty);
                out.push_str(&xml[copied..at]);
                let pieces = row_cursor.take(row, row.saturating_add(repeat));
                if !pieces.iter().any(|p| matches!(p, Piece::Kept { .. })) {
                    // The row was deleted: what was anchored in it moves to the next row.
                    p.row_drawings(inner, s, &mut adrift);
                }
                for piece in pieces {
                    match piece {
                        // A leading insertion inherits the first stored row's
                        // cell properties. Values and notes stay with the original.
                        Piece::New { at: r, n } => {
                            let template = if r==0 { inner } else { above.1 };
                            p.moved_rows(above.0, template, s, None, r, n, true, BTreeMap::new(), &mut out)?;
                        }
                        Piece::Kept { orig, at: r, n } => {
                            p.moved_rows(attrs, inner, s, Some(orig), r, n, false, std::mem::take(&mut adrift), &mut out)?;
                            above = (attrs, inner);
                        }
                    }
                }
                copied = end;
                row = row.saturating_add(repeat);
                rows_end = Some(end);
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
                // First row, in the new numbering, that the file's rows did not reach.
                let edge = row_cursor.next;
                let inserted = if p.moved(s) { row_cursor.trailing_insertions() } else { 0 };
                let tail = if p.moved(s) { row_cursor.next } else { row };
                if inserted>0 || !adrift.is_empty() || p.has_rows_from(s, tail) {
                    let insert_at = rows_end.unwrap_or(at).max(copied);
                    out.push_str(&xml[copied..insert_at]);
                    if inserted>0 {
                        p.moved_rows(above.0,above.1,s,None,edge,inserted,true,BTreeMap::new(),&mut out)?;
                    }
                    let mut from = tail;
                    if !adrift.is_empty() {
                        // No row followed the deleted ones: the drawings go in the next row.
                        p.moved_row("", "", s, None, tail, p.plan[s].get(&tail), 1, true, std::mem::take(&mut adrift), &mut out)?;
                        from = tail + 1;
                    }
                    if p.has_rows_from(s, from) {
                        p.new_rows(s, from, &mut out)?;
                    }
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
    add_validations(&mut out, wb);
    add_cell_formats(&mut out, wb);
    if p.styled.get() && p.can_style {
        add_style_defs(&mut out);
    }
    Ok(out)
}

fn chart_part(path: &str) -> Option<String> {
    let path = path.trim_start_matches("./");
    if path.is_empty() || path.contains([':', '/', '\\', '\n', '\r', '\0']) || path == ".." || path == "." {
        return None;
    }
    Some(format!("{path}/content.xml"))
}

// ODF uses sheet names in qualified addresses. Keep literal strings, file
// references, chart caches and text untouched. Resolve each original name
// once, so a sequence of renames can also exchange two sheets.
fn renamed_range(value:&str, wb:&Workbook) -> String {
    if value.contains('#') && value.contains("'#") { return value.to_string(); }
    split_outside_quotes(value,' ').iter().map(|range| {
        split_outside_quotes(range,':').iter().map(|component| {
            let parts=split_outside_quotes(component,'.');
            if parts.len()!=2 {return component.to_string();}
            let key=parts[0].trim_start_matches('$');
            let key=key.strip_prefix('\'').and_then(|n|n.strip_suffix('\'')).unwrap_or(key).replace("''","'");
            if let Some((&index,_))=wb.original_titles.iter().find(|(_,old)| old.to_lowercase()==key.to_lowercase()) {
                let label=wb.sheets[index as usize].name.replace('\'',"''");
                return format!("{}'{label}'.{}",if component.starts_with('$') {"$"} else {""},parts[1]);
            }
            component.to_string()
        }).collect::<Vec<_>>().join(":")
    }).collect::<Vec<_>>().join(" ")
}

pub(crate) fn renamed_formula(value:&str,wb:&Workbook) -> String {
    let mut out=String::new();
    let (mut literal,mut start,mut copied)=(false,None,0);
    for (i,ch) in value.char_indices() {
        match ch {
            '"' if start.is_none()=>literal=!literal,
            '[' if !literal && start.is_none()=>start=Some(i+1),
            ']' if !literal=>{
                if let Some(at)=start.take() {
                    out.push_str(&value[copied..at]);
                    out.push_str(&renamed_range(&value[at..i],wb));
                    copied=i;
                }
            }
            _=>{}
        }
    }
    out.push_str(&value[copied..]);
    out
}

pub(crate) fn rename_sheet_parts<'a>(xml:&'a str,wb:&Workbook,settings:bool,chart:bool) -> Result<Cow<'a,str>,String> {
    if wb.original_titles.is_empty() {return Ok(Cow::Borrowed(xml));}
    let mut rd=Reader::new(xml);
    let mut out=String::new();
    let mut copied=0;
    let rename=|name:&str| wb.original_titles.iter().find(|(_,old)|old.as_str()==name)
        .map(|(&i,_)|wb.sheets[i as usize].name.clone());
    while let Some(event)=rd.next()? {
        let Ev::Start { name,attrs,empty }=event else {continue};
        if settings && name=="config:config-item" && xml::attr(attrs,"config:name").as_deref()==Some("ActiveTable") && !empty {
            let start=rd.pos();
            if let Some(Ev::Text(text))=rd.next()? {
                if let Some(new)=rename(&xml::unescape(text)) {
                    out.push_str(&xml[copied..start]);
                    xml::escape(&new,&mut out);
                    copied=rd.pos();
                }
            }
            continue;
        }
        if !attrs.contains('.') && name!="table:table" && name!="config:config-item-map-entry" {continue;}
        for (key,raw) in xml::attrs(attrs) {
            let value=xml::unescape(raw);
            let mapped = if (!chart && name=="table:table" && key=="table:name")
                || (settings && name=="config:config-item-map-entry" && key=="config:name") {
                rename(&value)
            } else if ADDRESS_ATTRS.contains(&key) || key=="table:cell-range" {
                Some(renamed_range(&value,wb))
            } else if matches!(key,"table:formula"|"table:expression"|"table:condition"|"style:condition") {
                Some(renamed_formula(&value,wb))
            } else {None};
            if let Some(new)=mapped.filter(|s|s.as_str()!=value.as_ref()) {
                let start=raw.as_ptr() as usize - xml.as_ptr() as usize;
                out.push_str(&xml[copied..start]);
                let mut encoded=String::new();
                xml::escape(&new,&mut encoded);
                out.push_str(&encoded.replace('\'',"&apos;"));
                copied=start+raw.len();
            }
        }
    }
    out.push_str(&xml[copied..]);
    Ok(Cow::Owned(out))
}

/// A partial deletion cannot leave a series with no data. Resolve each
/// saved local link through earlier edits before touching worksheet cells.
pub(crate) fn check_chart_shift(wb:&Workbook, original:&Original, selection:Area, rows:bool, insert:bool) -> Result<(),String> {
    let a=selection;
    let op=LineOp{sheet:a.sheet,rows,insert,at:if rows {a.r1} else {a.c1},
        n:if rows {a.r2-a.r1+1} else {a.c2-a.c1+1}};
    let shift=crate::workbook::CellShift { op,first:if rows {a.c1}else{a.r1},last:if rows {a.c2}else{a.r2} };
    let pkg=zip::Zip::open(&original.package)?;
    for part in pkg.names().filter(|name| name.ends_with("/content.xml")) {
        let Some(path)=part.strip_suffix("/content.xml") else {continue};
        let Some(data)=pkg.read(part,16<<20)? else {continue};
        if !data.windows(12).any(|b|b==b"<chart:chart") {continue;}
        let data=read_chart(original,wb,path)?;
        let xml=std::str::from_utf8(&data).map_err(|_|"Cannot read the linked chart.")?;
        let mut rd=Reader::new(xml);
        while let Some(ev)=rd.next()? {
            let Ev::Start{name,attrs,..}=ev else {continue};
            if !name.starts_with("chart:") {continue;}
            for key in ["chart:values-cell-range-address","chart:label-cell-address","table:cell-range-address"] {
                if let Some(raw)=xml::attr(attrs,key) {
                    for entry in split_outside_quotes(&raw,' ') {
                        if let Some(range)=chart_local_area(wb,entry) {
                            if shift.map(range).is_none() {return Err("The shift would remove a linked chart range.".into());}
                        }
                    }
                }
            }
        }
    }
    Ok(())
}

fn chart_after_line_changes(wb: &Workbook, data: Vec<u8>) -> Vec<u8> {
    let data = if wb.original_titles.is_empty() {data} else {
        let renamed=std::str::from_utf8(&data).ok().and_then(|xml|rename_sheet_parts(xml,wb,false,true).ok())
            .map(|s|s.into_owned().into_bytes());
        renamed.unwrap_or(data)
    };
    if wb.structure_changed() || !wb.cell_shifts.is_empty() || !wb.range_cuts.is_empty() {
        if let Ok(Cow::Owned(text)) = std::str::from_utf8(&data).map(|xml| rewrite_addresses(xml, wb, true)) {
            return text.into_bytes();
        }
    }
    data
}

pub fn read_chart<'a>(original: impl Into<Option<&'a Original>>, wb: &Workbook, object: &str) -> Result<Vec<u8>, String> {
    let part = chart_part(object).ok_or("Invalid local chart path.")?;
    if let Some(change) = wb.chart_changes.get(&part) {
        if let (Some(source), Some(kind)) = (change.source, change.kind) {
            return Ok(authored_chart(wb, change, source, kind)?.0.into_bytes());
        }
    }
    let original = original.into().ok_or("Embedded chart not found.")?;
    let package = zip::Zip::open(&original.package)?;
    let data = package.read(&part, 16 << 20)?.ok_or("Embedded chart not found.")?;
    let data = chart_after_line_changes(wb, data);
    match wb.chart_changes.get(&part) {
        Some(change) => apply_chart_changes(data, change, wb),
        None => Ok(data),
    }
}

fn check_chart_title(title: &str) -> Result<(), String> {
    if title.chars().count() > 255 || title.chars().any(|c| c.is_control() || matches!(c, '\u{fffe}' | '\u{ffff}')) {
        return Err("Use a chart title of up to 255 printable characters.".into());
    }
    Ok(())
}

// Wayfinder documentation pp. 157–158. Preview and Finish compile the same
// linked ranges. Only Finish allocates an object and enters the undo stack.
fn wizard_definition(wb: &Workbook, source: Area, kind: ChartKind, input: &str) -> Result<ChartChanges, String> {
    wb.check_editable(source.sheet, source.r1, source.c1)?;
    wb.check_editable(source.sheet, source.r2, source.c2)?;
    if source.r2 < source.r1 || source.c2 < source.c1 {
        return Err("Choose a rectangular range.".into());
    }
    let fields: Vec<_> = input.split('\0').collect();
    let [title, x, y, flags, order, error, links @ ..] = fields.as_slice() else { return Err("Incomplete chart settings.".into()); };
    for field in [title, x, y] { check_chart_title(field)?; }
    let rows = flags.contains('r');
    let first_row = flags.contains('t');
    let first_column = flags.contains('l');
    let headings = if rows { first_column } else { first_row };
    let categories = if rows { first_row } else { first_column };
    let scatter = matches!(kind, ChartKind::Scatter);
    let available = if rows { source.r2 - source.r1 } else { source.c2 - source.c1 } + 1;
    let length = if rows { source.c2 - source.c1 } else { source.r2 - source.r1 } + 1;
    let skip = u32::from(categories || scatter);
    let points = length - u32::from(headings);
    if !(1..=500).contains(&points) || available <= skip || available - skip > 24 {
        return Err("Choose 1–500 points and 1–24 data series after labels.".into());
    }
    let indices = order.split(',').map(|n| n.parse::<u32>().ok()
        .filter(|i| *i >= skip && *i < available).ok_or("Select at least one value series.")).collect::<Result<Vec<_>, _>>()?;
    if indices.iter().collect::<std::collections::BTreeSet<_>>().len() != indices.len() {
        return Err("Each series can be selected once.".into());
    }
    if (matches!(kind, ChartKind::Pie) || scatter) && indices.len() != 1 {
        return Err("Choose one value series for pie or XY scatter.".into());
    }
    if matches!(kind, ChartKind::Candlestick) && (indices.len() != 4 || !categories) {
        return Err("Choose a category axis and four series in open, low, high, close order.".into());
    }
    let error = error.parse::<f64>().ok().filter(|v| v.is_finite() && *v >= 0.0)
        .ok_or("Choose a non-negative error amount.")?;
    let mut trends=flags.chars().filter_map(|flag|match flag {
        'f'=>Some("linear"), 'h'=>Some("logarithmic"),
        'e'=>Some("exponential"), 'p'=>Some("power"), _=>None,
    });
    let trend=trends.next();
    if trends.next().is_some(){return Err("Choose one trendline type.".into());}
    if !matches!(kind, ChartKind::Line | ChartKind::Column) && (error > 0.0 || flags.contains('d') || trend.is_some()) {
        return Err("Choose a line or column chart for labels, trendlines and error bars.".into());
    }
    let options = ChartOptions { rows, categories: categories && !scatter, headings, error,
        legend: flags.contains('v'), grid: flags.contains('g'), labels: flags.contains('d'), trend };
    let range = |index, label| {
        let (start, end) = if label { (0, 0) } else { (u32::from(headings), length - 1) };
        if rows {
            Area { sheet: source.sheet, r1: source.r1 + index, r2: source.r1 + index,
                c1: source.c1 + start, c2: source.c1 + end }
        } else {
            Area { sheet: source.sheet, r1: source.r1 + start, r2: source.r1 + end,
                c1: source.c1 + index, c2: source.c1 + index }
        }
    };
    let mut series: Vec<_> = indices.into_iter().enumerate().map(|(i, index)| ChartSeries {
        original: Some(i as u32), values: range(index, false), label: headings.then(|| range(index, true)),
    }).collect();
    let mut categories = range(0, false);
    if !links.is_empty() {
        if links.len() != 1 + series.len() * 2 { return Err("Incomplete chart series.".into()); }
        let vector = |address: &str| chart_local_area(wb, address)
            .filter(|a| a.sheet == source.sheet && (a.r1 == a.r2 || a.c1 == a.c2)
                && a.r2 - a.r1 + a.c2 - a.c1 + 1 == points)
            .ok_or("Each linked series needs one cell per point on this sheet.");
        if options.categories || scatter { categories = vector(links[0])?; }
        for (item, pair) in series.iter_mut().zip(links[1..].chunks_exact(2)) {
            item.label = if pair[0].is_empty() { None } else {
                Some(chart_local_area(wb, pair[0]).filter(|a| a.sheet == source.sheet && a.is_cell())
                    .ok_or("Choose a single cell for the series label.")?)
            };
            item.values = vector(pair[1])?;
        }
    }
    let layout = ChartSeriesLayout { categories, series };
    Ok(ChartChanges { source: Some(source), kind: Some(kind), title: Some(title.to_string()),
        axis_titles: Some([x.to_string(), y.to_string()]), options: Some(options),
        series_layout: Some(layout), ..Default::default() })
}

pub fn preview_chart(wb: &Workbook, source: Area, kind: u32, input: &str) -> Result<String, String> {
    let kind = chart_kind(kind)?;
    let change = wizard_definition(wb, source, kind, input)?;
    Ok(authored_chart(wb, &change, source, kind)?.0)
}

pub fn insert_chart(original: Option<&Original>, wb: &mut Workbook, source: Area, kind: u32, title: &str) -> Result<usize, String> {
    wb.check_editable(source.sheet, source.r1, source.c1)?;
    wb.check_editable(source.sheet, source.r2, source.c2)?;
    let kind = chart_kind(kind)?;
    let wizard = if title.contains('\0') {
        Some(wizard_definition(wb, source, kind, title)?)
    } else {
        check_chart_title(title)?;
        None
    };
    if wizard.is_none() && (source.r2 <= source.r1 || source.c2 <= source.c1) {
        return Err("Select headings, categories and at least one series of values.".into());
    }
    if wizard.is_none() && matches!(kind, ChartKind::Pie) && source.c2 - source.c1 != 1 {
        return Err("A pie chart needs one category column and one value column.".into());
    }
    if wizard.is_none() && matches!(kind, ChartKind::Scatter) && source.c2 - source.c1 != 1 {
        return Err("Select one X column and one Y column for an XY scatter chart.".into());
    }
    if wizard.is_none() && matches!(kind, ChartKind::Candlestick) && source.c2 - source.c1 != 4 {
        return Err("Select the category, open, low, high and close columns for a candlestick chart.".into());
    }
    if wizard.is_none() && (source.r2 - source.r1 > 500 || source.c2 - source.c1 > 24) {
        return Err("Select up to 500 categories and 24 series.".into());
    }
    let package = original.map(|file| zip::Zip::open(&file.package)).transpose()?;
    for index in 1..=1000 {
        let object = format!("HartChart{index}/");
        let part = format!("{object}content.xml");
        if !wb.chart_changes.contains_key(&part)
            && !package.as_ref().is_some_and(|zip| zip.names().any(|name| name.starts_with(&object)))
        {
            if let Some(chart) = wizard { wb.insert_wizard_chart(part, chart); }
            else { wb.insert_chart(part, source, kind, title); }
            return Ok(0);
        }
    }
    Err("This workbook has reached the chart insertion limit.".into())
}

pub fn set_chart_title<'a>(original: impl Into<Option<&'a Original>>, wb: &mut Workbook, sheet: u16, object: &str, title: &str) -> Result<usize, String> {
    wb.check_editable(sheet, 0, 0)?;
    check_chart_title(title)?;
    let part = chart_part(object).ok_or("Invalid local chart path.")?;
    let existing = read_chart(original, wb, object)?;
    rewrite_chart_title(&existing, title)?;
    wb.set_chart_title(part, title);
    Ok(0)
}

pub(crate) fn set_chart_data_range(
    original: Option<&Original>, wb: &mut Workbook, sheet: u16, object: &str, range: &str,
) -> Result<usize, String> {
    wb.check_editable(sheet, 0, 0)?;
    let source = chart_local_area(wb, range).ok_or("Choose a data range in this workbook.")?;
    if source.r2 <= source.r1 || source.c2 <= source.c1 {
        return Err("Select headings, categories and at least one series of values.".into());
    }
    if source.r2 - source.r1 > 500 || source.c2 - source.c1 > 24 {
        return Err("Select up to 500 categories and 24 series.".into());
    }
    let part = chart_part(object).ok_or("Invalid local chart path.")?;
    let existing = read_chart(original, wb, object)?;
    rewrite_chart_data(&existing, wb, source)?;
    wb.set_chart_data_range(part, source);
    Ok(0)
}

pub(crate) fn linked_source(wb:&Workbook,name:&str)->Result<Area,String>{
    wb.names.iter().find(|(label,_)|label.eq_ignore_ascii_case(name)).map(|(_,area)|*area)
        .or_else(||chart_local_area(wb,name))
        .or_else(|| {
            // Area-link names use Calc A1 grammar, e.g. Sheet1.A1:D1.
            // A range in an ODF formula uses a dot before the second cell.
            let parts=split_outside_quotes(name,':');
            match parts.as_slice() {
                [first,last] if !last.contains('.')=>chart_local_area(wb,&format!("{first}:.{last}")),
                _=>None,
            }
        }).ok_or_else(||"Choose an ODS with the requested sheet range or workbook name.".into())
}

fn chart_local_area(wb: &Workbook, range: &str) -> Option<Area> {
    let (first, last) = formula::parse_odf_address(range, &|name| wb.sheet_index(name))?;
    if first.sheet < 0 || (last.sheet >= 0 && first.sheet != last.sheet) {
        return None;
    }
    wb.area(&first, &last, first.sheet as u16)
}

fn chart_series_cells(wb: &Workbook, categories: Area, label: &str, values: &str) -> Result<ChartSeriesRange, String> {
    let label = chart_local_area(wb, label).filter(Area::is_cell).ok_or("Choose a single cell for the series name.")?;
    let values = chart_local_area(wb, values).filter(|area| area.r1 == area.r2 || area.c1 == area.c2)
        .ok_or("Choose one row or column for the series values.")?;
    let length = |area: Area| area.r2 - area.r1 + area.c2 - area.c1 + 1;
    if length(values) != length(categories) { return Err("Choose one value per chart category.".into()); }
    Ok(ChartSeriesRange { label, values })
}

pub(crate) fn set_chart_series_range(original: Option<&Original>, wb: &mut Workbook, sheet: u16, object: &str,
    index: u32, label: &str, values: &str,
) -> Result<usize, String> {
    wb.check_editable(sheet, 0, 0)?;
    let part = chart_part(object).ok_or("Invalid local chart path.")?;
    let existing = read_chart(original, wb, object)?;
    let layout = read_linked_chart(&existing)?.layout(wb)?;
    if index as usize >= layout.series.len() { return Err("Choose an existing chart series.".into()); }
    let range = chart_series_cells(wb, layout.categories, label, values)?;
    wb.set_chart_series_range(part, index, range);
    Ok(0)
}

pub(crate) enum ChartSeriesEdit<'a> {
    Add { label: &'a str, values: &'a str },
    Remove(u32),
}

pub(crate) fn change_chart_series(original: Option<&Original>, wb: &mut Workbook, sheet: u16, object: &str,
    edit: ChartSeriesEdit<'_>,
) -> Result<usize, String> {
    wb.check_editable(sheet, 0, 0)?;
    let part = chart_part(object).ok_or("Invalid local chart path.")?;
    let mut layout = if let Some(layout) = wb.chart_changes.get(&part).and_then(|change| change.series_layout.clone()) {
        layout
    } else {
        let data = read_chart(original, wb, object)?;
        read_linked_chart(&data)?.layout(wb)?
    };
    match edit {
        ChartSeriesEdit::Add { label, values } => {
            if layout.series.len() >= 24 { return Err("A chart can contain up to 24 series.".into()); }
            let range = chart_series_cells(wb, layout.categories, label, values)?;
            layout.series.push(ChartSeries { original: None, label: Some(range.label), values: range.values });
        }
        ChartSeriesEdit::Remove(index) => {
            if index as usize >= layout.series.len() { return Err("Choose an existing chart series.".into()); }
            if wb.chart_changes.get(&part).is_some_and(|c| !c.point_fills.is_empty()) {
                return Err("Save and reopen point formatting before removing a series.".into());
            }
            layout.series.remove(index as usize);
        }
    }
    wb.set_chart_series_layout(part, layout);
    Ok(0)
}

pub(crate) fn set_chart_axis_titles(
    original: Option<&Original>, wb: &mut Workbook, sheet: u16, object: &str, titles: [&str; 2],
) -> Result<usize, String> {
    wb.check_editable(sheet, 0, 0)?;
    for title in titles { check_chart_title(title)?; }
    let part = chart_part(object).ok_or("Invalid local chart path.")?;
    let existing = read_chart(original, wb, object)?;
    rewrite_chart_axes(&existing, titles)?;
    wb.set_chart_axis_titles(part, titles);
    Ok(0)
}

pub(crate) fn set_chart_value_scale(
    original: Option<&Original>, wb: &mut Workbook, sheet: u16, object: &str, scale: ChartScale,
) -> Result<usize, String> {
    wb.check_editable(sheet, 0, 0)?;
    if [scale.minimum, scale.maximum, scale.interval].into_iter().flatten().any(|value| !value.is_finite()) {
        return Err("Enter a finite number or leave the setting automatic.".into());
    }
    if let (Some(minimum), Some(maximum)) = (scale.minimum, scale.maximum) {
        if maximum <= minimum || !(maximum - minimum).is_finite() {
            return Err("The maximum must be greater than the minimum within a finite range.".into());
        }
    }
    if scale.interval.is_some_and(|interval| interval <= 0.0) {
        return Err("The major interval must be positive.".into());
    }
    let part = chart_part(object).ok_or("Invalid local chart path.")?;
    let existing = String::from_utf8(read_chart(original, wb, object)?)
        .map_err(|_| "The embedded chart is not valid UTF-8.")?;
    rewrite_chart_value_scale(existing, scale)?;
    wb.set_chart_value_scale(part, scale);
    Ok(0)
}

pub fn set_chart_kind<'a>(original: impl Into<Option<&'a Original>>, wb: &mut Workbook, sheet: u16, object: &str, kind: u32) -> Result<usize, String> {
    wb.check_editable(sheet, 0, 0)?;
    let kind = chart_kind(kind)?;
    let part = chart_part(object).ok_or("Invalid local chart path.")?;
    let existing = read_chart(original, wb, object)?;
    rewrite_chart_kind(&existing, kind)?;
    wb.set_chart_kind(part, kind);
    Ok(0)
}

pub fn set_point_fill(original:Option<&Original>, wb:&mut Workbook, sheet:u16, object:&str,
    series:u32, point:u32, fill:&str) -> Result<usize,String> {
    set_point_appearance(original,wb,sheet,object,series,point,fill,None,None)
}

pub fn set_point_appearance(original:Option<&Original>,wb:&mut Workbook,sheet:u16,object:&str,
    series:u32,point:u32,fill:&str,border:Option<(&str,u32)>,label:Option<u8>)->Result<usize,String>{
    wb.check_editable(sheet,0,0)?;
    if label.is_some_and(|v|v>4) {return Err("Invalid data point label.".into());}
    let rgb=|s:&str|s.len()==7 && s.starts_with('#') && s[1..].bytes().all(|b| b.is_ascii_hexdigit());
    if !rgb(fill) || border.is_some_and(|(c,_)| !rgb(c)) {return Err("Choose an RGB colour.".into());}
    if border.is_some_and(|(_,width)|width>500) {return Err("Choose an outline up to 5 mm wide.".into());}
    let part=chart_part(object).ok_or("Invalid local chart path.")?;
    let bytes=read_chart(original,wb,object)?;
    let chart=read_linked_chart(&bytes)?;
    if chart.class!="chart:bar" { return Err("Choose a column or bar chart.".into()); }
    let layout=chart.layout(wb)?;
    let range=layout.series.get(series as usize).ok_or("Choose a series.")?.values;
    if point>=500 || point>(range.r2-range.r1).max(range.c2-range.c1) {
        return Err("Choose a plotted point in the series.".into());
    }
    if wb.chart_changes.get(&part).is_some_and(|c| c.point_fills.len()>=500 && !c.point_fills.contains_key(&(series,point))) {
        return Err("Format up to 500 points per chart before saving and reopening.".into());
    }
    let mut test=ChartChanges::default();
    test.point_fills.insert((series,point),fill.to_string());
    if let Some((colour,width))=border {
        test.point_borders.insert((series,point),(colour.to_owned(),width));
    }
    if let Some(value)=label {test.point_labels.insert((series,point),value);}
    apply_point_fills(chart.xml.to_string(),&test)?;
    wb.set_point_appearance(part,series,point,fill,border,label);
    Ok(0)
}

// Keep repeated data-point runs compact. Split only the run being edited,
// preserving the surrounding point styles and unrelated series children.
fn point_body(body:&str, point:u32, style:&str) -> Result<String,String> {
    let mut reader=Reader::new(body);
    let mut index=0u32;
    let mut out=String::new();
    let run=|attrs:&str,n:u32,new:bool,out:&mut String| {
        if n==0 { return; }
        start_tag("chart:data-point",attrs,&|k| k=="chart:repeated" || new && k=="chart:style-name",out);
        repeat_attr("chart:repeated",n,out);
        if new { attr("chart:style-name",style,out); }
        out.push_str("/>");
    };
    loop {
        let pos=reader.pos();
        match reader.next()? {
            Some(Ev::Start{name:"chart:data-point",attrs,empty})=>{
                let count=xml::attr(attrs,"chart:repeated").map_or(Some(1),|v|v.parse::<u32>().ok())
                    .filter(|n| *n>0).ok_or("Invalid chart point count.")?;
                if point-index<count {
                    if !empty {return Err("This point has nested formatting.".into());}
                    out.push_str(&body[..pos]);
                    run(attrs,point-index,false,&mut out);
                    run(attrs,1,true,&mut out);
                    run(attrs,count-(point-index)-1,false,&mut out);
                    out.push_str(&body[reader.pos()..]);
                    return Ok(out);
                }
                index+=count;
                if !empty {reader.skip()?;}
            }
            Some(Ev::Start{empty:false,..})=>reader.skip()?,
            None=>break,
            _=>{}
        }
    }
    out.push_str(body);
    run("",point-index,false,&mut out);
    run("",1,true,&mut out);
    Ok(out)
}

fn point_style_key(body:&str,point:u32)->Result<Option<String>,String>{
    let mut rd=Reader::new(body);
    let mut next=0u32;
    while let Some(event)=rd.next()? {
        if let Ev::Start{name,attrs,empty}=event {
            if name=="chart:data-point" {
                next=next.saturating_add(xml::attr(attrs,"chart:repeated").and_then(|n|n.parse().ok()).unwrap_or(1));
                if point<next {return Ok(xml::attr(attrs,"chart:style-name").map(|v|v.into_owned()));}
            }
            if !empty {rd.skip()?;}
        }
    }
    Ok(None)
}

fn point_style_body(xml:&str,old:Option<&str>,fill:&str,border:Option<&(String,u32)>)->Result<String,String>{
    let mut original="";
    if let Some(style)=old {
        let mut rd=Reader::new(xml);
        while let Some(event)=rd.next()? {
            if let Ev::Start{name:"style:style",attrs,empty}=event {
                let begin=rd.pos();
                if !empty {rd.skip()?;}
                if xml::attr(attrs,"style:name").as_deref()==Some(style) {
                    original=element_body(xml,begin,rd.pos(),empty);
                    break;
                }
            }
        }
    }
    let mut out=String::new();
    let mut reader=Reader::new(original);
    let mut attrs="";
    let mut tail=original.len();
    while let Some(event)=reader.next()? {
        if let Ev::Start{name:"style:graphic-properties",attrs:a,empty}=event {
            if !empty {return Err("This chart point has nested graphic properties.".into());}
            let start=original[..reader.pos()].rfind('<').ok_or("Missing graphic style.")?;
            out.push_str(&original[..start]);
            tail=reader.pos();
            attrs=a;
            break;
        }
    }
    if attrs.is_empty() && tail==original.len() && out.is_empty() && !original.contains("<style:graphic-properties") {
        out.push_str(original);
    }
    start_tag("style:graphic-properties",attrs,&|key|matches!(key,"xmlns:draw"|"xmlns:svg"|"draw:fill"|"draw:fill-color")
        || border.is_some() && matches!(key,"draw:stroke"|"svg:stroke-color"|"svg:stroke-width"|"draw:stroke-dash"),&mut out);
    out.push_str(r#" xmlns:draw="urn:oasis:names:tc:opendocument:xmlns:drawing:1.0" xmlns:svg="urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0" draw:fill="solid""#);
    attr("draw:fill-color",fill,&mut out);
    if let Some((colour,width))=border {
        attr("draw:stroke",if *width==0 {"none"}else{"solid"},&mut out);
        attr("svg:stroke-color",colour,&mut out);
        attr("svg:stroke-width",&format!("{}mm",*width as f64/100.0),&mut out);
    }
    out.push_str("/>");
    out.push_str(&original[tail..]);
    Ok(out)
}

// 0 explicitly hides the label. Bits 1 and 2 request the value and
// category respectively. 4 restores inheritance from the series.
fn point_label_properties(body:&str,label:u8)->Result<String,String>{
    let mut reader=Reader::new(body);
    let mut replace=0..0;
    let mut attrs="";
    let mut empty=true;
    while let Some(event)=reader.next()? {
        if let Ev::Start{name:"style:chart-properties",attrs:current,empty:closed}=event {
            replace=body[..reader.pos()].rfind('<').ok_or("Invalid chart point label.")?..reader.pos();
            attrs=current;
            empty=closed;
            break;
        }
    }
    let mut out=body[..replace.start].to_owned();
    start_tag("style:chart-properties",attrs,&|k|matches!(k,"chart:data-label-number"|"chart:data-label-text"),&mut out);
    if label!=4 {
        attr("chart:data-label-number",if label&1!=0 {"value"}else{"none"},&mut out);
        attr("chart:data-label-text",if label&2!=0 {"true"}else{"false"},&mut out);
    }
    out.push_str(if empty {"/>"} else {">"});
    out.push_str(&body[replace.end..]);
    Ok(out)
}

fn apply_point_fills(xml:String,change:&ChartChanges)->Result<String,String>{
    if change.point_fills.is_empty(){return Ok(xml);}
    let chart=read_linked_chart(xml.as_bytes())?;
    let mut edits=Vec::new();
    let mut styles=String::new();
    let mut names=BTreeMap::new();
    for (i,tag) in chart.series.iter().enumerate() {
        let n=i as u32;
        let inner=element_body(chart.xml,tag.open_end,tag.end,tag.empty);
        let mut body=inner.to_string();
        for (&(_,point),fill) in change.point_fills.range((n,0)..=(n,u32::MAX)) {
            let border=change.point_borders.get(&(n,point));
            let old=point_style_key(inner,point)?;
            let label=change.point_labels.get(&(n,point));
            let key=(fill,border,old.clone(),label);
            if !names.contains_key(&key) {
                let mut name=format!("HartFill{}",&fill[1..]);
                while chart.xml.contains(&name) || styles.contains(&name) {name.push('_');}
                let mut properties=point_style_body(chart.xml,old.as_deref(),fill,border)?;
                if let Some(&label)=label {properties=point_label_properties(&properties,label)?;}
                styles.push_str(&format!(r#"<style:style style:name="{name}" style:family="chart">{properties}</style:style>"#));
                names.insert(key.clone(),name);
            }
            let name=&names[&key];
            body=point_body(&body,point,name)?;
        }
        if body!=inner {
            let mut out=String::new();
            start_tag("chart:series",tag.attrs,&|_|false,&mut out);
            // OpenOffice 4.1.17 ignores point styles on an unstyled series.
            // Supply a neutral parent and retain any existing series style.
            if xml::attr(tag.attrs,"chart:style-name").is_none() {
                let mut parent=format!("HartSeries{i}");
                while chart.xml.contains(&parent) {parent.push('_');}
                styles.push_str(&format!(r#"<style:style style:name="{parent}" style:family="chart"><style:chart-properties chart:link-data-style-to-source="true"/></style:style>"#));
                attr("chart:style-name",&parent,&mut out);
            }
            out.push('>');
            out.push_str(&body);
            out.push_str("</chart:series>");
            edits.push((tag.start,tag.end,out));
        }
    }
    let mut result=chart.xml.to_string();
    for (start,end,series) in edits.into_iter().rev() {result.replace_range(start..end,&series);}
    let pos=result.find("</office:automatic-styles>").ok_or("Chart has no editable styles.")?;
    result.insert_str(pos,&styles);
    Ok(result)
}

fn apply_chart_changes(mut data: Vec<u8>, change: &ChartChanges, wb: &Workbook) -> Result<Vec<u8>, String> {
    if let Some(kind) = change.kind {
        data = rewrite_chart_kind(&data, kind)?.into_bytes();
    }
    if let Some(title) = &change.title {
        data = rewrite_chart_title(&data, title)?.into_bytes();
    }
    if let Some(titles) = &change.axis_titles {
        data = rewrite_chart_axes(&data, [&titles[0], &titles[1]])?.into_bytes();
    }
    if let Some(scale) = change.value_scale {
        let xml = String::from_utf8(data).map_err(|_| "The embedded chart is not valid UTF-8.")?;
        data = rewrite_chart_value_scale(xml, scale)?.into_bytes();
    }
    if let Some(source) = change.data_range {
        data = rewrite_chart_data(&data, wb, source)?.into_bytes();
    }
    if let Some(layout) = &change.series_layout {
        data = read_linked_chart(&data)?.rewrite(wb, layout)?.0.into_bytes();
    } else if !change.series_ranges.is_empty() {
        data = rewrite_chart_series_ranges(&data, wb, &change.series_ranges)?.0.into_bytes();
    }
    if !change.point_fills.is_empty() {
        let xml = String::from_utf8(data).map_err(|_| "Invalid chart text.")?;
        data = apply_point_fills(xml, change)?.into_bytes();
    }
    Ok(data)
}

fn rewrite_chart_data(bytes: &[u8], wb: &Workbook, source: Area) -> Result<String, String> {
    let xml = std::str::from_utf8(bytes).map_err(|_| "The embedded chart is not valid UTF-8.")?;
    let xml = xml.strip_prefix('\u{feff}').unwrap_or(xml);
    let mut reader = Reader::new(xml);
    let mut output = String::with_capacity(xml.len());
    let mut copied = 0;
    let mut columns = source.c1 + 1..=source.c2;
    let mut categories = false;
    let mut plot = false;
    loop {
        let from = reader.pos();
        let Some(event) = reader.next()? else { break };
        match event {
            Ev::Start { name: "chart:chart", attrs, .. } => {
                let class = xml::attr(attrs, "chart:class");
                if !matches!(class.as_deref(), Some("chart:bar" | "chart:line" | "chart:area")) {
                    return Err("Choose a sheet-linked column, bar, line or area chart.".into());
                }
            }
            Ev::Start { name: "chart:plot-area", attrs, empty } => {
                if plot {
                    return Err("The chart uses more than one plot area.".into());
                }
                plot = true;
                output.push_str(&xml[copied..from]);
                start_tag("chart:plot-area", attrs,
                    &|key| matches!(key, "table:cell-range-address" | "chart:data-source-has-labels"), &mut output);
                attr("table:cell-range-address", &chart_address(wb, source, false), &mut output);
                attr("chart:data-source-has-labels", "both", &mut output);
                output.push_str(if empty { "/>" } else { ">" });
                copied = reader.pos();
            }
            Ev::Start { name: "chart:categories", attrs, empty } => {
                if categories || xml::attr(attrs, "table:cell-range-address").is_none() {
                    return Err("The chart needs one sheet-linked category range.".into());
                }
                categories = true;
                let category_range = Area { r1: source.r1 + 1, c2: source.c1, ..source };
                output.push_str(&xml[copied..from]);
                start_tag("chart:categories", attrs, &|key| key == "table:cell-range-address", &mut output);
                attr("table:cell-range-address", &chart_address(wb, category_range, false), &mut output);
                output.push_str(if empty { "/>" } else { ">" });
                copied = reader.pos();
            }
            Ev::Start { name: "chart:series", attrs, empty } => {
                let column = columns.next().ok_or("Select one data column for each existing series.")?;
                let class = xml::attr(attrs, "chart:class");
                if !matches!(class.as_deref(), None | Some("chart:bar" | "chart:line" | "chart:area"))
                    || xml::attr(attrs, "chart:values-cell-range-address").is_none()
                {
                    return Err("The chart contains an unsupported series.".into());
                }
                let label = Area { c1: column, c2: column, r2: source.r1, ..source };
                let values = Area { c1: column, c2: column, r1: source.r1 + 1, ..source };
                output.push_str(&xml[copied..from]);
                start_tag("chart:series", attrs,
                    &|key| matches!(key, "chart:label-cell-address" | "chart:values-cell-range-address"), &mut output);
                attr("chart:label-cell-address", &chart_address(wb, label, true), &mut output);
                attr("chart:values-cell-range-address", &chart_address(wb, values, false), &mut output);
                output.push_str(if empty { "/>" } else { ">" });
                copied = reader.pos();
            }
            Ev::Start { name: "chart:domain", .. } => return Err("The chart uses separate series domains.".into()),
            Ev::Start { name: "table:table", empty, .. } => {
                // Discard the embedded cache so the chart uses its new worksheet cells.
                if !empty { reader.skip()?; }
                output.push_str(&xml[copied..from]);
                copied = reader.pos();
            }
            _ => {}
        }
    }
    if columns.next().is_some() {
        return Err("Select one data column for each existing series.".into());
    }
    if !plot || !categories {
        return Err("The chart needs one sheet-linked plot and category range.".into());
    }
    output.push_str(&xml[copied..]);
    Ok(output)
}

struct ChartXmlTag<'a> {
    start: usize,
    open_end: usize,
    end: usize,
    attrs: &'a str,
    empty: bool,
}

struct LinkedChartXml<'a> {
    xml: &'a str,
    class: Cow<'a, str>,
    plot: ChartXmlTag<'a>,
    plot_end: usize,
    categories: ChartXmlTag<'a>,
    series: Vec<ChartXmlTag<'a>>,
    caches: Vec<(usize, usize)>,
}

fn read_linked_chart(bytes: &[u8]) -> Result<LinkedChartXml<'_>, String> {
    let xml = std::str::from_utf8(bytes).map_err(|_| "The embedded chart is not valid UTF-8.")?;
    let xml = xml.strip_prefix('\u{feff}').unwrap_or(xml);
    let mut reader = Reader::new(xml);
    let mut plot = None;
    let mut plot_end = None;
    let mut class = None;
    let mut categories = None;
    let mut series = Vec::new();
    let mut caches = Vec::new();
    loop {
        let start = reader.pos();
        let Some(event) = reader.next()? else { break };
        let open_end = reader.pos();
        match event {
            Ev::Start { name: "chart:chart", attrs, .. } => {
                class = xml::attr(attrs, "chart:class").filter(|class| matches!(class.as_ref(),
                    "chart:bar" | "chart:line" | "chart:area" | "chart:radar" | "chart:stock"));
            }
            Ev::Start { name: "chart:plot-area", attrs, empty } => {
                if plot.replace(ChartXmlTag { start, open_end, end: open_end, attrs, empty }).is_some() {
                    return Err("The chart uses more than one plot area.".into());
                }
            }
            Ev::End { name: "chart:plot-area" } => plot_end = Some(start),
            Ev::Start { name: "chart:categories", attrs, empty } => {
                if categories.replace(ChartXmlTag { start, open_end, end: open_end, attrs, empty }).is_some() {
                    return Err("The chart uses more than one category range.".into());
                }
            }
            Ev::Start { name: "chart:series", attrs, empty } => {
                if xml::attr(attrs, "chart:class").is_some_and(|kind| Some(kind.as_ref()) != class.as_deref()) {
                    return Err("The chart uses mixed series types.".into());
                }
                if !empty { reader.skip()?; }
                let end = reader.pos();
                let mut body = Reader::new(element_body(xml, open_end, end, empty));
                while let Some(item) = body.next()? {
                    if matches!(item, Ev::Start { name: "chart:domain", .. }) {
                        return Err("The chart uses separate series domains.".into());
                    }
                }
                series.push(ChartXmlTag { start, open_end, end, attrs, empty });
            }
            Ev::Start { name: "chart:domain", .. } => return Err("The chart uses separate series domains.".into()),
            Ev::Start { name: "table:table", empty, .. } => {
                if !empty { reader.skip()?; }
                caches.push((start, reader.pos()));
            }
            _ => {}
        }
    }
    let Some(class) = class else { return Err("Choose a supported sheet-linked chart.".into()); };
    let (Some(plot), Some(plot_end), Some(categories)) = (plot, plot_end, categories) else {
        return Err("The chart needs one plot and one sheet-linked category range.".into());
    };
    Ok(LinkedChartXml { xml, class, plot, plot_end, categories, series, caches })
}

impl LinkedChartXml<'_> {
    fn layout(&self, wb: &Workbook) -> Result<ChartSeriesLayout, String> {
        let categories = xml::attr(self.categories.attrs, "table:cell-range-address")
            .and_then(|address| chart_local_area(wb, &address)).filter(|area| area.r1 == area.r2 || area.c1 == area.c2)
            .ok_or("The chart needs a sheet-linked row or column of categories.")?;
        let series = self.series.iter().enumerate().map(|(index, tag)| {
            let values = xml::attr(tag.attrs, "chart:values-cell-range-address").and_then(|address| chart_local_area(wb, &address))
                .ok_or("Every chart series needs a range in this workbook.")?;
            let label = xml::attr(tag.attrs, "chart:label-cell-address").map(|address| {
                chart_local_area(wb, &address).ok_or("Every chart series name needs a cell in this workbook.")
            }).transpose()?;
            Ok::<_, &str>(ChartSeries { original: Some(index as u32), label, values })
        }).collect::<Result<Vec<_>, _>>()?;
        Ok(ChartSeriesLayout { categories, series })
    }

    fn rewrite(&self, wb: &Workbook, layout: &ChartSeriesLayout) -> Result<(String, String), String> {
        let mut patches: Vec<_> = self.caches.iter().map(|&(start, end)| (start, end, String::new())).collect();
        let category = chart_address(wb, layout.categories, false);
        let mut links = vec![category.clone()];
        let mut additions = String::new();
        let mut used = vec![false; self.series.len()];
        for series in &layout.series {
            let label = series.label.map(|area| chart_address(wb, area, area.is_cell()));
            let values = chart_address(wb, series.values, false);
            let mut tag = String::new();
            let saved = if let Some(index) = series.original {
                let index = index as usize;
                let original = self.series.get(index).ok_or("An original chart series is missing.")?;
                used[index] = true;
                start_tag("chart:series", original.attrs,
                    &|key| matches!(key, "chart:label-cell-address" | "chart:values-cell-range-address"), &mut tag);
                Some(original)
            } else {
                tag.push_str("<chart:series");
                attr("chart:class", &self.class, &mut tag);
                None
            };
            if let Some(label) = label {
                attr("chart:label-cell-address", &label, &mut tag);
                links.push(label);
            }
            attr("chart:values-cell-range-address", &values, &mut tag);
            links.push(values);
            if let Some(original) = saved {
                tag.push_str(if original.empty { "/>" } else { ">" });
                patches.push((original.start, original.open_end, tag));
            } else {
                tag.push_str("/>");
                additions.push_str(&tag);
            }
        }
        for (index, tag) in self.series.iter().enumerate() {
            if !used[index] { patches.push((tag.start, tag.end, String::new())); }
        }
        if !additions.is_empty() {
            let position = self.series.last().map_or(self.plot_end, |tag| tag.end);
            patches.push((position, position, additions));
        }
        let ranges = links.join(" ");
        for (name, tag, link) in [("chart:plot-area", &self.plot, ranges.as_str()), ("chart:categories", &self.categories, category.as_str())] {
            let mut output = String::new();
            start_tag(name, tag.attrs, &|key| key == "table:cell-range-address", &mut output);
            attr("table:cell-range-address", link, &mut output);
            output.push_str(if tag.empty { "/>" } else { ">" });
            patches.push((tag.start, tag.open_end, output));
        }
        patches.sort_unstable_by_key(|(start, end, _)| (*start, *end));
        let mut output = String::with_capacity(self.xml.len());
        let mut copied = 0;
        for (start, end, replacement) in patches {
            output.push_str(&self.xml[copied..start]);
            output.push_str(&replacement);
            copied = end;
        }
        output.push_str(&self.xml[copied..]);
        Ok((output, ranges))
    }
}

fn rewrite_chart_series_ranges(bytes: &[u8], wb: &Workbook, changes: &BTreeMap<u32, ChartSeriesRange>) -> Result<(String, String), String> {
    let chart = read_linked_chart(bytes)?;
    let mut layout = chart.layout(wb)?;
    for (&index, range) in changes {
        let series = layout.series.get_mut(index as usize).ok_or("Choose an existing chart series.")?;
        series.label = Some(range.label);
        series.values = range.values;
    }
    chart.rewrite(wb, &layout)
}

fn local_chart_part_from_href(href: &str) -> Option<String> {
    let mut bytes = href.bytes();
    let mut decoded = Vec::with_capacity(href.len());
    while let Some(byte) = bytes.next() {
        let byte = if byte == b'%' {
            let high = (bytes.next()? as char).to_digit(16)?;
            let low = (bytes.next()? as char).to_digit(16)?;
            (16 * high + low) as u8
        } else {
            byte
        };
        decoded.push(byte);
    }
    chart_part(std::str::from_utf8(&decoded).ok()?)
}

fn update_chart_notifications(xml: String, wb: &Workbook, original: &Original) -> Result<String, String> {
    if !wb.chart_changes.values().any(|change| change.data_range.is_some() || !change.series_ranges.is_empty() || change.series_layout.is_some()) {
        return Ok(xml);
    }
    let mut reader = Reader::new(&xml);
    let mut output = String::with_capacity(xml.len());
    let mut copied = 0;
    loop {
        let from = reader.pos();
        let Some(event) = reader.next()? else { break };
        if let Ev::Start { name: "draw:object", attrs, empty } = event {
            let Some(path) = xml::attr(attrs, "xlink:href").and_then(|href| local_chart_part_from_href(&href)) else { continue };
            let Some(change) = wb.chart_changes.get(&path) else { continue };
            let addresses = if !change.series_ranges.is_empty() || change.series_layout.is_some() {
                let object = path.trim_end_matches("/content.xml");
                let data = read_chart(original, wb, object)?;
                chart_plot_ranges(&data)?
            } else if let Some(source) = change.data_range {
                chart_address(wb, source, false)
            } else {
                continue;
            };
            output.push_str(&xml[copied..from]);
            start_tag("draw:object", attrs, &|key| key == "draw:notify-on-update-of-ranges", &mut output);
            attr("draw:notify-on-update-of-ranges", &addresses, &mut output);
            output.push_str(if empty { "/>" } else { ">" });
            copied = reader.pos();
        }
    }
    output.push_str(&xml[copied..]);
    Ok(output)
}

fn chart_plot_ranges(bytes: &[u8]) -> Result<String, String> {
    let xml = std::str::from_utf8(bytes).map_err(|_| "The embedded chart is not valid UTF-8.")?;
    let mut reader = Reader::new(xml);
    while let Some(event) = reader.next()? {
        if let Ev::Start { name: "chart:plot-area", attrs, .. } = event {
            return xml::attr(attrs, "table:cell-range-address").map(Cow::into_owned)
                .ok_or_else(|| "The chart has no linked plot ranges.".into());
        }
    }
    Err("The chart has no plot area.".into())
}

fn rewrite_chart_kind(bytes: &[u8], target: ChartKind) -> Result<String, String> {
    let xml = std::str::from_utf8(bytes).map_err(|_| "The embedded chart is not valid UTF-8.")?;
    let xml = xml.strip_prefix('\u{feff}').unwrap_or(xml);
    let mut reader = Reader::new(xml);
    let mut output = String::with_capacity(xml.len());
    let mut kind = None;
    let mut copied = 0;
    let replacement = match target {
        ChartKind::Column | ChartKind::HorizontalBar => "chart:bar",
        ChartKind::Line => "chart:line",
        ChartKind::Area { .. } => "chart:area",
        ChartKind::Pie => return Err("Use Insert chart to create a pie chart.".into()),
        ChartKind::Scatter => return Err("Use Insert chart to create an XY scatter chart.".into()),
        ChartKind::Radar => return Err("Use Insert chart to create a radar chart.".into()),
        ChartKind::Candlestick => return Err("Use Insert chart to create a candlestick chart.".into()),
    };
    let mut series = 0;
    loop {
        let start = reader.pos();
        match reader.next()? {
            Some(Ev::Start { name: "chart:chart", attrs, empty: false }) if kind.is_none() => {
                kind = match xml::attr(attrs, "chart:class") {
                    Some(value) if matches!(&*value, "chart:bar" | "chart:line" | "chart:area") => Some(value),
                    _ => return Err("Choose an existing column, bar, line or area chart.".into()),
                };
                output.push_str(&xml[copied..start]);
                start_tag("chart:chart", attrs, &|key| key == "chart:class", &mut output);
                attr("chart:class", replacement, &mut output);
                output.push('>');
                copied = reader.pos();
            }
            Some(Ev::Start { name: "chart:series", attrs, empty }) if kind.is_some() => {
                let series_kind = xml::attr(attrs, "chart:class");
                if series_kind.as_deref().is_some_and(|series| Some(series) != kind.as_deref()) {
                    return Err("A chart with mixed series types needs a separate layout edit.".into());
                }
                series += 1;
                output.push_str(&xml[copied..start]);
                start_tag("chart:series", attrs, &|key| key == "chart:class", &mut output);
                attr("chart:class", replacement, &mut output);
                output.push_str(if empty { "/>" } else { ">" });
                copied = reader.pos();
            }
            Some(Ev::End { name: "chart:chart" }) if kind.is_some() => break,
            Some(_) => {}
            None => return Err("Incomplete embedded chart.".into()),
        }
    }
    if series == 0 {
        return Err("This chart has no series.".into());
    }
    output.push_str(&xml[copied..]);
    let stacking = match target {
        ChartKind::Area { stacked } => Some(stacked),
        _ if kind.as_deref() == Some("chart:area") => Some(false),
        _ => None,
    };
    rewrite_chart_plot_type(output, matches!(target, ChartKind::HorizontalBar), stacking)
}

fn chart_style_template<'a>(xml: &'a str, previous: &str) -> Result<(&'a str, &'a str), String> {
    if previous.is_empty() { return Ok(("", "")); }
    let mut source = Reader::new(xml);
    while let Some(event) = source.next()? {
        if let Ev::Start { name: "style:style", attrs, empty } = event {
            let matching = xml::attr(attrs, "style:name").as_deref() == Some(previous);
            let from = source.pos();
            if !empty {
                source.skip()?;
            }
            if matching {
                return Ok((attrs, element_body(xml, from, source.pos(), empty)));
            }
        }
    }
    Ok(("", ""))
}

fn chart_style_with_properties(template: (&str, &str), previous: &str, name: &str,
    write_properties: impl Fn(&str, &mut String) -> Result<(), String>,
) -> Result<String, String> {
    let (attributes, body) = template;
    let mut output = String::new();
    start_tag("style:style", attributes, &|key| matches!(key, "style:name" | "style:display-name"), &mut output);
    attr("style:name", name, &mut output);
    if attributes.is_empty() {
        attr("style:family", "chart", &mut output);
        if !previous.is_empty() {
            attr("style:parent-style-name", previous, &mut output);
        }
    }
    output.push('>');
    let mut properties = Reader::new(body);
    let mut copied = 0;
    loop {
        let from = properties.pos();
        match properties.next()? {
            Some(Ev::Start { name: "style:chart-properties", attrs, empty }) => {
                output.push_str(&body[..from]);
                write_properties(attrs, &mut output)?;
                output.push_str(if empty { "/>" } else { ">" });
                copied = properties.pos();
                break;
            }
            Some(_) => {}
            None => {
                write_properties("", &mut output)?;
                output.push_str("/>");
                break;
            }
        }
    }
    output.push_str(&body[copied..]);
    output.push_str("</style:style>");
    Ok(output)
}

fn insert_chart_style(xml: &mut String, style: &str) -> Result<(), String> {
    if let Some(at) = xml.find("</office:automatic-styles>") {
        xml.insert_str(at, style);
    } else {
        let wrapped = format!("<office:automatic-styles>{style}</office:automatic-styles>");
        if let Some(at) = xml.find("<office:automatic-styles") {
            let mut empty = Reader::new(&xml[at..]);
            if !matches!(empty.next()?, Some(Ev::Start { empty: true, .. })) {
                return Err("The chart's automatic styles are incomplete.".into());
            }
            let end = at + empty.pos();
            xml.replace_range(at..end, &wrapped);
        } else {
            let at = xml.find("<office:body").ok_or("The embedded chart has no document body.")?;
            xml.insert_str(at, &wrapped);
        }
    }
    Ok(())
}

fn rewrite_chart_plot_type(mut xml: String, horizontal: bool, stacking: Option<bool>) -> Result<String, String> {
    let mut reader = Reader::new(&xml);
    let mut name = String::from("HartOfficePlotOrientation");
    while xml.contains(&name) {
        name.push('_');
    }
    loop {
        let start = reader.pos();
        match reader.next()?.ok_or("The chart has no plot area.")? {
            Ev::Start { name: "chart:plot-area", attrs, empty } => {
                let previous = xml::attr(attrs, "chart:style-name").unwrap_or_default();
                let template = chart_style_template(&xml, &previous)?;
                let style = chart_style_with_properties(template, &previous, &name, |attrs, out| {
                    start_tag("style:chart-properties", attrs, &|key| key == "chart:vertical"
                        || stacking.is_some() && matches!(key, "chart:stacked" | "chart:percentage"), out);
                    attr("chart:vertical", if horizontal { "true" } else { "false" }, out);
                    if let Some(stacked) = stacking {
                        attr("chart:stacked", if stacked { "true" } else { "false" }, out);
                    }
                    Ok(())
                })?;
                let mut plot = String::new();
                start_tag("chart:plot-area", attrs, &|key| key == "chart:style-name", &mut plot);
                attr("chart:style-name", &name, &mut plot);
                plot.push_str(if empty { "/>" } else { ">" });
                let end = reader.pos();
                xml.replace_range(start..end, &plot);
                insert_chart_style(&mut xml, &style)?;
                return Ok(xml);
            }
            _ => {}
        }
    }
}

fn rewrite_chart_value_scale(mut xml: String, scale: ChartScale) -> Result<String, String> {
    let mut reader = Reader::new(&xml);
    let mut supported = false;
    let mut name = String::from("HartOfficeValueAxisScale");
    while xml.contains(&name) { name.push('_'); }
    loop {
        let start = reader.pos();
        match reader.next()?.ok_or("The chart has no editable primary value axis.")? {
            Ev::Start { name: "chart:chart", attrs, .. } => {
                supported = matches!(xml::attr(attrs, "chart:class").as_deref(), Some("chart:bar" | "chart:line" | "chart:area"));
                if !supported { return Err("Choose a column, bar, line or area chart.".into()); }
            }
            Ev::Start { name: "chart:axis", attrs, empty } if supported
                && xml::attr(attrs, "chart:dimension").as_deref() == Some("y")
                && !xml::attr(attrs, "chart:name").is_some_and(|axis| axis.starts_with("secondary-")) =>
            {
                let previous = xml::attr(attrs, "chart:style-name").unwrap_or_default();
                let template = chart_style_template(&xml, &previous)?;
                if !previous.is_empty() && template.0.is_empty() {
                    return Err("The primary value axis style is unavailable.".into());
                }
                if previous.is_empty() && scale.minimum.is_none() && scale.maximum.is_none() && scale.interval.is_none()
                    && scale.reversed != Some(true) && scale.logarithmic != Some(true)
                {
                    return Ok(xml);
                }
                let style = chart_style_with_properties(template, &previous, &name, |attrs, out| {
                    let logarithmic = scale.logarithmic.unwrap_or_else(|| {
                        matches!(xml::attr(attrs, "chart:logarithmic").as_deref(), Some("true" | "1"))
                    });
                    if logarithmic && [scale.minimum, scale.maximum].into_iter().flatten().any(|bound| bound <= 0.0) {
                        return Err("Logarithmic axis bounds must be positive.".into());
                    }
                    let changes = [("chart:minimum", scale.minimum), ("chart:maximum", scale.maximum),
                        ("chart:interval-major", scale.interval)];
                    start_tag("style:chart-properties", attrs, &|key| changes.iter().any(|(name, _)| *name == key)
                        || (key == "chart:reverse-direction" && scale.reversed.is_some())
                        || (key == "chart:logarithmic" && scale.logarithmic.is_some()), out);
                    for (key, value) in changes {
                        if let Some(value) = value { attr(key, &value.to_string(), out); }
                    }
                    if let Some(reversed) = scale.reversed {
                        attr("chart:reverse-direction", if reversed { "true" } else { "false" }, out);
                    }
                    if let Some(logarithmic) = scale.logarithmic {
                        attr("chart:logarithmic", if logarithmic { "true" } else { "false" }, out);
                    }
                    Ok(())
                })?;
                let mut axis = String::new();
                start_tag("chart:axis", attrs, &|key| key == "chart:style-name", &mut axis);
                attr("chart:style-name", &name, &mut axis);
                axis.push_str(if empty { "/>" } else { ">" });
                let end = reader.pos();
                xml.replace_range(start..end, &axis);
                insert_chart_style(&mut xml, &style)?;
                return Ok(xml);
            }
            Ev::End { name: "chart:chart" } => return Err("The chart has no editable primary value axis.".into()),
            _ => {}
        }
    }
}

fn rewrite_chart_title(bytes: &[u8], title: &str) -> Result<String, String> {
    let xml = std::str::from_utf8(bytes).map_err(|_| "The embedded chart is not valid UTF-8.")?;
    let xml = xml.strip_prefix('\u{feff}').unwrap_or(xml);
    let mut reader = Reader::new(xml);
    loop {
        match reader.next()? {
            Some(Ev::Start { name: "chart:chart", empty: false, .. }) => break,
            Some(_) => {}
            None => return Err("This object is not a readable local chart.".into()),
        }
    }
    rewrite_title_below(xml, &mut reader, "chart:chart", title)
}

fn rewrite_title_below(xml: &str, reader: &mut Reader<'_>, parent: &str, title: &str) -> Result<String, String> {
    let insert = reader.pos();
    let mut range = insert..insert;
    let mut old_attrs = "";
    loop {
        let start = reader.pos();
        match reader.next()?.ok_or("Incomplete embedded chart.")? {
            Ev::Start { name: "chart:title", attrs, empty } => {
                if xml::attr(attrs, "table:cell-range").is_some() {
                    return Err("This chart title is linked to cells.".into());
                }
                if !empty {
                    reader.skip()?;
                }
                old_attrs = attrs;
                range = start..reader.pos();
                break;
            }
            Ev::Start { empty: false, .. } => reader.skip()?,
            Ev::End { name } if name == parent => break,
            _ => {}
        }
    }
    let mut result = String::with_capacity(xml.len() + title.len());
    result.push_str(&xml[..range.start]);
    if !title.is_empty() {
        start_tag("chart:title", old_attrs, &|key| key == "xmlns:text", &mut result);
        attr("xmlns:text", "urn:oasis:names:tc:opendocument:xmlns:text:1.0", &mut result);
        result.push('>');
        if parent == "chart:axis" {
            write_chart_paragraph(title, &mut result);
        } else {
            write_text(title, &mut result);
        }
        result.push_str("</chart:title>");
    }
    result.push_str(&xml[range.end..]);
    Ok(result)
}

fn rewrite_chart_axis(xml: &str, dimension: &str, title: &str) -> Result<String, String> {
    let mut reader = Reader::new(xml);
    let Some((start, attrs, empty)) = (loop {
        let start = reader.pos();
        let Some(event) = reader.next()? else { break None };
        if let Ev::Start { name: "chart:axis", attrs, empty } = event {
            let name = xml::attr(attrs, "chart:name");
            if xml::attr(attrs, "chart:dimension").as_deref() == Some(dimension)
                && !name.as_deref().is_some_and(|name| name.starts_with("secondary-"))
            {
                break Some((start, attrs, empty));
            }
        }
    }) else {
        return Err("The chart has no editable primary axis.".into());
    };
    if !empty {
        return rewrite_title_below(xml, &mut reader, "chart:axis", title);
    }
    if title.is_empty() {
        return Ok(xml.into());
    }
    let mut output = String::with_capacity(xml.len() + title.len());
    output.push_str(&xml[..start]);
    start_tag("chart:axis", attrs, &|_| false, &mut output);
    output.push('>');
    write_chart_title(title, &mut output);
    output.push_str("</chart:axis>");
    output.push_str(&xml[reader.pos()..]);
    Ok(output)
}

fn rewrite_chart_axes(bytes: &[u8], titles: [&str; 2]) -> Result<String, String> {
    let xml = std::str::from_utf8(bytes).map_err(|_| "The embedded chart is not valid UTF-8.")?;
    let xml = xml.strip_prefix('\u{feff}').unwrap_or(xml);
    let category = rewrite_chart_axis(xml, "x", titles[0])?;
    rewrite_chart_axis(&category, "y", titles[1])
}

pub fn resize_pivot(original: &Original, wb: &mut Workbook, name: &str, old: Area, new: Area,
    data: &str,
) -> Result<usize, String> {
    update_pivot(original, wb, name, old, new, data, None, None)
}

pub(crate) enum PivotLayout<'a> {
    OriginalAxes { swapped: bool, value: Option<&'a str> },
    Assigned([&'a str; 3]),
    Secondary { fields: [&'a str; 3], extra: [Option<&'a str>; 2] },
    Page { fields: [&'a str; 3], name: Option<&'a str>, selected: Option<&'a str> },
}

const PIVOT_AXES: [&str; 3] = ["row", "column", "data"];

pub(crate) fn update_pivot<'a>(original: impl Into<Option<&'a Original>>, wb: &mut Workbook, name: &str, old: Area, new: Area,
    data: &str, method: Option<u32>, layout: Option<PivotLayout<'_>>,
) -> Result<usize, String> {
    if method.is_some_and(|index| index as usize >= PIVOT_METHODS.len()) {
        return Err("No such pivot aggregation.".into());
    }
    let original = original.into();
    if let Some((area, source)) = wb.resized_pivots.get(name)
        .and_then(|edit| Some((edit.area, edit.created.as_ref()?.source)))
    {
        if area != old {
            return Err("The new pivot area no longer matches this report.".into());
        }
        let mut page = None;
        let mut secondary = None;
        let fields = match layout {
            None => None,
            Some(PivotLayout::Assigned(names)) => Some(pivot_source_fields(
                wb,source,names,&pivot_headings(wb,source))?),
            Some(PivotLayout::Page { fields, name, selected }) => {
                page = Some(if let Some(key)=name {
                    if fields.contains(&key) { return Err("Choose a separate source field for the pivot page.".into()); }
                    pivot_page_selection(wb,source,key,selected)?
                } else {
                    if selected.is_some() { return Err("Choose a page field before selecting an item.".into()); }
                    PivotPageEdit { field:None, selected:None }
                });
                Some(pivot_source_fields(wb,source,fields,&pivot_headings(wb,source))?)
            }
            Some(PivotLayout::Secondary { fields,extra }) => {
                let choices = pivot_headings(wb,source);
                let primary = pivot_source_fields(wb,source,fields,&choices)?;
                let mut selected = [None;2];
                for (i, label) in extra.into_iter().enumerate() {
                    let Some(label)=label else { continue };
                    let col = pivot_heading_column(wb,source,label)
                        .ok_or("Choose a unique source column for the secondary field.")?;
                    let key = crate::workbook::cell_key(source.sheet,source.r1,col);
                    if primary.contains(&key) || selected.contains(&Some(key)) {
                        return Err("Select different fields on each pivot axis.".into());
                    }
                    selected[i]=Some(key);
                }
                secondary=Some(selected);
                Some(primary)
            }
            Some(PivotLayout::OriginalAxes { swapped, value }) => {
                let mut keys = wb.resized_pivots.get(name).and_then(|e|e.fields)
                    .ok_or("The current pivot field headings are missing.")?;
                if swapped { keys.swap(0,1); }
                if let Some(label)=value {
                    let col=pivot_heading_column(wb,source,label).ok_or("Choose a unique data field.")?;
                    keys[2]=crate::workbook::cell_key(source.sheet,source.r1,col);
                    if keys[..2].contains(&keys[2]) { return Err("Choose a different data field.".into()); }
                }
                Some(keys)
            }
        };
        let extra=secondary.or_else(||wb.resized_pivots.get(name)?.secondary_fields).unwrap_or_default();
        if fields.is_some_and(|keys| extra.iter().flatten().any(|k|keys.contains(k))) {
            return Err("The data field cannot also be a secondary field.".into());
        }
        if let Some(active) = page.as_ref().or_else(|| wb.resized_pivots.get(name)?.page.as_ref()).and_then(|p|p.field) {
            if fields.is_some_and(|f| f.contains(&active)) || extra.contains(&Some(active)) {
                return Err("Choose separate page, row, column and value fields.".into());
            }
        }
        let footprint = Area { r2: old.r2.max(new.r2), c2: old.c2.max(new.c2), ..old };
        if areas_overlap(source, footprint) {
            return Err("The resized report would overlap its source range.".into());
        }
        check_pivot_destination(original, wb, name, footprint, false)?;
        return wb.resize_pivot(name, old, new, data, method, fields, page, None, secondary);
    }
    let original = original.ok_or("This workbook has no saved native pivot.")?;
    let package = zip::Zip::open(&original.package)?;
    let content = package.read("content.xml", MAX_XML)?.ok_or("The original workbook has no sheet content.")?;
    let xml = std::str::from_utf8(&content).map_err(|_| "The original content is not valid UTF-8.")?;
    let start = xml.find("<table:data-pilot-tables").ok_or("The workbook has no native pivot tables.")?;
    let mut reader = Reader::new(&xml[start..]);
    let mut source_area = None;
    let mut current = None;
    let mut fields = None;
    let mut page = None;
    let mut preserve_axis_fields = None;
    let mut secondary_fields = None;
    let resolve = |raw: &str, collapse: bool| {
        let moved = map_address(raw, wb, wb.line_ops(), collapse);
        let (begin, end) = formula::parse_odf_address(moved.as_deref().unwrap_or(raw), &|s| wb.sheet_index(s))?;
        if begin.sheet < 0 || (end.sheet >= 0 && end.sheet != begin.sheet) {
            return None;
        }
        wb.area(&begin, &end, begin.sheet as u16)
    };
    let footprint = Area { r2: old.r2.max(new.r2), c2: old.c2.max(new.c2), ..old };
    while let Some(event) = reader.next()? {
        match event {
            Ev::Start { name: "table:data-pilot-table", attrs, empty } => {
                let body = reader.pos();
                if !empty {
                    reader.skip()?;
                }
                let table_name = xml::attr(attrs, "table:name").ok_or("A native pivot is missing its name.")?;
                let target = wb.resized_pivots.get(table_name.as_ref()).map(|edit| edit.area).or_else(||
                    xml::attr(attrs, "table:target-range-address").and_then(|raw| resolve(&raw, true)))
                    .ok_or("A native pivot has an unreadable output range.")?;
                if table_name == name {
                    if current.replace(target).is_some() {
                        return Err("More than one pivot has this name.".into());
                    }
                    let contents = element_body(&xml[start..], body, reader.pos(), empty);
                    let mut children = Reader::new(contents);
                    let mut axes = [Vec::new(), Vec::new(), Vec::new()];
                    let mut choices = Vec::new();
                    let mut pages = Vec::new();
                    while let Some(child) = children.next()? {
                        if let Ev::Start { name, attrs, empty } = child {
                            if name == "table:source-cell-range" {
                                source_area = wb.resized_pivots.get(table_name.as_ref()).and_then(|edit| edit.source_override)
                                    .or_else(||xml::attr(attrs, "table:cell-range-address").and_then(|raw| resolve(&raw, false)));
                                if method.is_none() && layout.is_none() { break; }
                            } else if name == "table:data-pilot-field"
                                && xml::attr(attrs, "table:is-data-layout-field").as_deref() != Some("true")
                            {
                                let orientation = xml::attr(attrs, "table:orientation");
                                if layout.is_some() && orientation.as_deref().is_some_and(|axis| !matches!(axis, "hidden" | "page") && !PIVOT_AXES.contains(&axis)) {
                                    return Err("This native pivot has an unsupported field orientation.".into());
                                }
                                let field = xml::attr(attrs, "table:source-field-name");
                                if let Some(index) = PIVOT_AXES.iter().position(|axis| Some(*axis) == orientation.as_deref()) {
                                    if index == 2 && !xml::attr(attrs, "table:function").as_deref().is_some_and(|name| PIVOT_METHODS.contains(&name)) {
                                        return Err("This native pivot uses an unsupported aggregation.".into());
                                    }
                                    axes[index].push(field.clone());
                                }
                                if orientation.as_deref() == Some("page") {
                                    pages.push(field);
                                } else if let Some(field) = field {
                                    choices.push(field);
                                }
                            }
                            if !empty { children.skip()?; }
                        }
                    }
                    if method.is_some() && axes[2].len() != 1 {
                        return Err("Changing the aggregation requires one numeric pivot field.".into());
                    }
                    if let Some(layout) = &layout {
                        let [[Some(row), ..], [Some(column), ..], [Some(value)]] = axes.each_ref().map(Vec::as_slice) else {
                            return Err("Changing the layout requires both axes and one value field.".into());
                        };
                        let current_edit = wb.resized_pivots.get(table_name.as_ref());
                        let saved_secondary = current_edit.and_then(|edit| edit.secondary_fields);
                        let current_fields = current_edit.and_then(|edit| edit.fields)
                            .map(|keys| keys.map(|key| wb.pivot_field_name(key)));
                        let multi = saved_secondary.map_or(axes[0].len() > 1 || axes[1].len() > 1,
                            |fields| fields.iter().any(Option::is_some));
                        let has_page = current_edit.and_then(|edit| edit.page.as_ref()).map_or(!pages.is_empty(),
                            |page| page.field.is_some());
                        let changes_secondary = matches!(layout, PivotLayout::Secondary { .. });
                        let active_fields = current_fields.as_ref().map(|fields| fields.each_ref().map(Option::as_deref))
                            .unwrap_or([Some(row.as_ref()), Some(column.as_ref()), Some(value.as_ref())]);
                        let changes_only_page = matches!(layout, PivotLayout::Page { fields, .. } if fields.map(Some) == active_fields);
                        let supported_layout = changes_only_page || (!has_page && matches!(layout,
                            PivotLayout::OriginalAxes { swapped: false, value: Some(_) } | PivotLayout::Secondary { .. }));
                        if (multi || changes_secondary) && (!supported_layout || axes[0].len() > 2 || axes[1].len() > 2)
                        {
                            return Err("This layout supports up to two fields per axis and a separate page field.".into());
                        }
                        let is_secondary = |candidate: &str| saved_secondary.map_or_else(
                            || axes[..2].iter().flat_map(|fields| fields.iter().skip(1)).flatten().any(|name| name.as_ref() == candidate),
                            |fields| fields.into_iter().flatten().filter_map(|key| wb.pivot_field_name(key))
                                .any(|name| name.as_ref() == candidate));
                        if !has_page {
                            choices.extend(pages.iter().flatten().cloned());
                        }
                        let source = source_area.ok_or("The native pivot has an unreadable source range.")?;
                        let requested = match layout {
                            PivotLayout::Assigned(names) => *names,
                            PivotLayout::Secondary { fields, extra } => {
                                let mut selected = [None; 2];
                                for (index, name) in extra.iter().copied().enumerate() {
                                    let Some(name) = name else { continue };
                                    if fields.contains(&name) || extra[..index].contains(&Some(name))
                                        || choices.iter().filter(|field| field.as_ref() == name).count() != 1
                                    {
                                        return Err("Choose distinct fields defined by this pivot.".into());
                                    }
                                    let column = pivot_heading_column(wb, source, name).ok_or("Choose pivot fields with unique source headings.")?;
                                    selected[index] = Some(crate::workbook::cell_key(source.sheet, source.r1, column));
                                }
                                secondary_fields = Some(selected);
                                *fields
                            }
                            PivotLayout::Page { fields, name, selected } => {
                                if pages.len() > 1 { return Err("This pivot uses several page fields.".into()); }
                                page = Some(if let Some(name) = name {
                                    if fields.contains(name) || is_secondary(name)
                                        || !choices.iter().chain(pages.iter().flatten()).any(|field| field.as_ref() == *name) {
                                        return Err("Choose a separate source field for the pivot page.".into());
                                    }
                                    pivot_page_selection(wb, source, name, *selected)?
                                } else {
                                    if selected.is_some() { return Err("Choose a page field before selecting an item.".into()); }
                                    PivotPageEdit { field: None, selected: None }
                                });
                                *fields
                            }
                            PivotLayout::OriginalAxes { swapped, value: new_value } => {
                                let (row, column) = match current_fields.as_ref() {
                                    Some([Some(row), Some(column), _]) if saved_secondary.is_some() => (row.as_ref(), column.as_ref()),
                                    _ => (row.as_ref(), column.as_ref()),
                                };
                                let (row, column) = if *swapped { (column, row) } else { (row, column) };
                                let current_value = current_fields.as_ref().and_then(|fields| fields[2].as_deref());
                                [row, column, new_value.or(current_value).unwrap_or(value)]
                            }
                        };
                        if let Some(page) = page.as_ref().or_else(|| current_edit.and_then(|edit| edit.page.as_ref())) {
                            if has_page { choices.extend(pages.into_iter().flatten()); }
                            if let Some(active) = page.field.and_then(|key| wb.pivot_field_name(key)) {
                                choices.retain(|field| field.as_ref() != active.as_ref());
                            }
                        }
                        if multi && !changes_secondary && is_secondary(requested[2]) {
                            return Err("Choose a value field that is not already on a pivot axis.".into());
                        }
                        fields = Some(pivot_source_fields(wb, source, requested, &choices)?);
                        preserve_axis_fields = Some(multi && !changes_secondary && saved_secondary.is_none());
                    }
                } else if areas_overlap(target, footprint) {
                    return Err("The resized report would overlap another pivot.".into());
                }
            }
            Ev::End { name: "table:data-pilot-tables" } => break,
            _ => {}
        }
    }
    if current != Some(old) {
        return Err("The saved pivot area no longer matches this report.".into());
    }
    let source = source_area.ok_or("The native pivot has an unreadable source range.")?;
    if areas_overlap(source, footprint) {
        return Err("The resized report would overlap its source range.".into());
    }
    wb.resize_pivot(name, old, new, data, method, fields, page, preserve_axis_fields, secondary_fields)
}

// A local cache lookup only. Never contact the named server or reinterpret
// a cached string as input. Multiple-cell DDE tables require array support.
fn load_dde_values(text:&str,wb:&mut Workbook)->Result<(),String>{
    let mut rd=Reader::new(text);
    let mut links=false;
    while let Some(event)=rd.next()? {
        match event {
            Ev::Start{name:"table:dde-links",empty:false,..}=>links=true,
            Ev::End{name:"table:dde-links"}=>break,
            Ev::Start{name:"table:dde-link",empty:false,..} if links=>{
                let (mut key,mut stored,mut unsupported)=(None,None,false);
                while let Some(item)=rd.next()? {
                    match item {
                        Ev::End{name:"table:dde-link"}=>break,
                        Ev::Start{name:"office:dde-source",attrs,..}=>{
                            let field=|s|xml::attr(attrs,s).unwrap_or_default().into_owned();
                            let mode=match field("table:conversion-mode").as_str(){
                                "into-english-number"=>1,"keep-text"=>2,_=>0
                            };
                            key=Some((field("office:dde-application"),field("office:dde-topic"),field("office:dde-item"),mode));
                        }
                        Ev::Start{name:"table:table-cell",attrs,empty}=>{
                            if stored.is_some() || xml::attr(attrs,"table:formula").is_some() {unsupported=true;}
                            let body=if empty {String::new()} else {read_cell_text(&mut rd)?};
                            stored=match xml::attr(attrs,"office:value-type").as_deref() {
                                Some("float")=>xml::attr(attrs,"office:value").and_then(|v|v.parse::<f64>().ok())
                                    .filter(|v|v.is_finite()).map(Value::Num),
                                Some("string")=>Some(Value::Text(xml::attr(attrs,"office:string-value")
                                    .map(|v|v.into_owned()).unwrap_or(body).into())),
                                _=>{unsupported=true;None},
                            };
                        }
                        _=>{}
                    }
                }
                if let (Some(id),Some(value))=(key,stored) {
                    if !unsupported && !id.0.is_empty() && !id.1.is_empty() && !id.2.is_empty() {
                        wb.dde_values.insert(id,value);
                    }
                }
            }
            _=>{}
        }
    }
    Ok(())
}

// Index the layout of a saved two-axis pivot without recalculating or
// rewriting the original report. Unknown or nested axes stay unsupported.
fn load_pivot_lookups(text:&str,wb:&mut Workbook)->Result<(),String>{
    let mut reader=Reader::new(text);
    while let Some(event)=reader.next()? {
        let Ev::Start{name:"table:data-pilot-table",attrs,empty:false}=event else {continue};
        let title=xml::attr(attrs,"table:name").unwrap_or_default().into_owned();
        let target=xml::attr(attrs,"table:target-range-address").and_then(|s|chart_local_area(wb,&s));
        let mut fields=[String::new(),String::new(),String::new()];
        let mut supported=true;
        while let Some(item)=reader.next()? {
            match item {
                Ev::End{name:"table:data-pilot-table"}=>break,
                Ev::Start{name:"table:data-pilot-field",attrs,..}=>{
                    if xml::attr(attrs,"table:is-data-layout-field").as_deref()==Some("true") {continue;}
                    let index=match xml::attr(attrs,"table:orientation").as_deref(){
                        Some("row")=>0,Some("column")=>1,Some("data")=>2,_=>continue,
                    };
                    if !fields[index].is_empty(){supported=false;}
                    fields[index]=xml::attr(attrs,"table:source-field-name").unwrap_or_default().into_owned();
                }
                _=>{}
            }
        }
        if let Some(area)=target.filter(|_|supported && fields.iter().all(|s|!s.is_empty())){
            wb.pivot_lookups.push((title,area,fields));
        }
    }
    Ok(())
}

pub(crate) fn pivot_heading_column(wb: &Workbook, source: Area, name: &str) -> Option<u32> {
    let mut matches = (source.c1..=source.c2).filter(|&col| {
        matches!(wb.value_at(source.sheet, source.r1, col), Value::Text(text) if text.as_ref() == name)
    });
    match (matches.next(), matches.next()) {
        (Some(column), None) => Some(column),
        _ => None,
    }
}

fn pivot_page_selection(wb: &Workbook, source: Area, name: &str, selected: Option<&str>) -> Result<PivotPageEdit, String> {
    let column = pivot_heading_column(wb, source, name).ok_or("Choose a pivot page field with a unique source heading.")?;
    if let Some(item) = selected {
        let matches = source.r1 < source.r2 && wb.sheets[source.sheet as usize].cols.get(column as usize).is_some_and(|col| {
            col.slice(source.r1 + 1, source.r2).1.iter()
                .any(|cell| match wb.cell_value(cell) {
                    Value::Text(text)=>text.as_ref()==item,
                    Value::Num(number)=>number.is_finite() && number.to_string()==item,
                    _=>false,
                })
        });
        if item.is_empty() || !matches { return Err("Choose an existing text or numeric item from the pivot page field.".into()); }
    }
    Ok(PivotPageEdit { field: Some(crate::workbook::cell_key(source.sheet, source.r1, column)), selected: selected.map(Into::into) })
}

// Retain every unique text heading as a potential field. Inactive fields
// are native hidden fields, available for reassignment after ODS reopen.
fn pivot_headings(wb: &Workbook, source: Area) -> Vec<Cow<'static,str>> {
    (source.c1..=source.c2).filter_map(|column| {
        let key = crate::workbook::cell_key(source.sheet,source.r1,column);
        wb.pivot_field_name(key).map(|text| Cow::Owned(text.to_string()))
    }).collect()
}

fn pivot_source_fields(wb: &Workbook, source: Area, names: [&str; 3], choices: &[Cow<'_, str>]) -> Result<[u64; 3], String> {
    let mut fields = [0; 3];
    for (index, name) in names.into_iter().enumerate() {
        if name.is_empty() || names[..index].contains(&name) || choices.iter().filter(|field| field.as_ref() == name).count() != 1 {
            return Err("Choose three distinct fields defined by this pivot.".into());
        }
        let column = pivot_heading_column(wb, source, name).ok_or("Choose pivot fields with unique source headings.")?;
        fields[index] = crate::workbook::cell_key(source.sheet, source.r1, column);
    }
    Ok(fields)
}

pub(crate) fn insert_pivot(original: Option<&Original>, wb: &mut Workbook, name: &str,
    source: Area, target: Area, names: [&str; 3], method: u32, totals: crate::workbook::PivotGrandTotals, report: &str,
) -> Result<usize, String> {
    if name.trim().is_empty() || name.chars().count() > 255 || name.chars().any(char::is_control) {
        return Err("Enter a pivot name of up to 255 printable characters.".into());
    }
    if method as usize >= PIVOT_METHODS.len() || source.sheet as usize >= wb.sheets.len()
        || source.r2 >= MAX_ROW || source.c2 >= MAX_COL || source.r1 == source.r2 || source.c2 - source.c1 < 2
        || target.r1 == target.r2 || target.c1 == target.c2 || !report.starts_with('t')
    {
        return Err("Select headings, data and three fields for a native pivot.".into());
    }
    check_pivot_destination(original, wb, name, target, true)?;
    let choices = pivot_headings(wb,source);
    let fields = pivot_source_fields(wb, source, names, &choices)?;
    let created = crate::workbook::CreatedPivot { source, headings: names.map(Into::into), totals };
    wb.insert_pivot(name, target, report, method, fields, created)
}

fn check_pivot_destination(original: Option<&Original>, wb: &Workbook, name: &str, target: Area, inserting: bool)
    -> Result<(), String>
{
    if inserting && wb.detached_pivots.keys().any(|key|key.eq_ignore_ascii_case(name)) {
        return Err("Save and reopen the sheet before reusing that report name.".into());
    }
    if inserting && wb.pivot_names.values().any(|label|label.to_lowercase()==name.to_lowercase()) {
        return Err("A pivot with that name already exists.".into());
    }
    let check = |existing: &str, area: Option<Area>| -> Result<(), String> {
        if existing.eq_ignore_ascii_case(name) {
            return if inserting { Err("A pivot with that name already exists.".into()) } else { Ok(()) };
        }
        if area.is_some_and(|area| areas_overlap(area, target)) {
            return Err("The report would overlap another pivot.".into());
        }
        Ok(())
    };
    visit_pivot_targets(original,wb,check)
}

pub(crate) fn detach_pivot(original:Option<&Original>,wb:&mut Workbook,key:&str)->Result<usize,String>{
    let mut target=None;
    visit_pivot_targets(original,wb,|name,area|{
        if name==key {target=area;}
        Ok(())
    })?;
    wb.detach_pivot(target.ok_or("The report has no editable target.")?.sheet,key)
}

pub(crate) fn rename_pivot(original:Option<&Original>,wb:&mut Workbook,key:&str,title:&str)->Result<usize,String>{
    if title.is_empty() || title.chars().count()>255 ||
        title.chars().any(|c|c.is_control() || matches!(c,'\u{fffe}'|'\u{ffff}')) {
        return Err("Enter a pivot name of up to 255 printable characters.".into());
    }
    let mut owner=None;
    let folded=title.to_lowercase();
    visit_pivot_targets(original,wb,|existing,area|{
        if existing==key {owner=area.map(|a|a.sheet);}
        else if existing.to_lowercase()==folded || wb.pivot_names.get(existing).is_some_and(|s|s.to_lowercase()==folded) {
            return Err("A pivot with that name already exists.".into());
        }
        Ok(())
    })?;
    wb.set_pivot_name(owner.ok_or("The pivot has no editable target.")?,key,title)
}

fn visit_pivot_targets(original:Option<&Original>,wb:&Workbook,
    mut check:impl FnMut(&str,Option<Area>)->Result<(),String>)->Result<(),String>{
    for (existing, edit) in &wb.resized_pivots {
        check(existing, Some(edit.area))?;
    }
    let Some(original) = original else { return Ok(()); };
    let pkg = zip::Zip::open(&original.package)?;
    let content = pkg.read("content.xml", MAX_XML)?.ok_or("The original workbook has no content.xml.")?;
    let content = std::str::from_utf8(&content).map_err(|_| "The original workbook has invalid XML text.")?;
    let Some(at) = content.find("<table:data-pilot-tables") else { return Ok(()); };
    let mut reader = Reader::new(&content[at..]);
    while let Some(event) = reader.next()? {
        match event {
            Ev::Start { name: "table:data-pilot-table", attrs, .. } => {
                let Some(existing) = xml::attr(attrs, "table:name") else { continue };
                if wb.resized_pivots.contains_key(existing.as_ref()) || wb.detached_pivots.contains_key(existing.as_ref()) { continue; }
                let area = xml::attr(attrs, "table:target-range-address").and_then(|raw| {
                    let moved = map_address(&raw, wb, wb.line_ops(), true);
                    let (begin, end) = formula::parse_odf_address(moved.as_deref().unwrap_or(&raw), &|sheet| wb.sheet_index(sheet))?;
                    wb.area(&begin, &end, u16::try_from(begin.sheet).ok()?)
                });
                check(&existing, area)?;
            }
            Ev::End { name: "table:data-pilot-tables" } => break,
            _ => {}
        }
    }
    Ok(())
}

pub(crate) fn set_pivot_pages(original:Option<&Original>,wb:&mut Workbook,name:&str,source:Area,
    old:Area,new:Area,items:&[(&str,Option<&str>)],data:&str)->Result<usize,String>{
    if source.sheet as usize>=wb.sheets.len() || source.r1>=source.r2 || source.r2>=MAX_ROW ||
       source.c1>source.c2 || source.c2>=MAX_COL || items.len() as u32>source.c2-source.c1+1 ||
       areas_overlap(new,source) {
        return Err("Choose a valid page field source and a separate result range.".into());
    }
    let mut pages=Vec::new();
    let mut fields=std::collections::HashSet::new();
    for &(field,selected) in items {
        if field.is_empty() || !fields.insert(field) {return Err("Choose each page field once.".into());}
        let page=pivot_page_selection(wb,source,field,selected)?;
        if let Some(edit)=wb.resized_pivots.get(name) {
            if page.field.is_some_and(|key|edit.axis_fields.as_ref().map_or_else(
                || edit.fields.iter().flatten().any(|&f|f==key) || edit.secondary_fields.iter().flatten().flatten().any(|&f|f==key),
                |axes| axes.iter().flatten().any(|&f|f==key))
                || edit.measures.iter().any(|(_,list)|list.iter().any(|&(f,_)|f==key))) {
                return Err("Page fields must be separate from categories and measures.".into());
            }
        }
        pages.push(page);
    }
    let n=update_pivot(original,wb,name,old,new,data,None,None)?;
    let edit=wb.resized_pivots.get_mut(name).expect("successful pivot update");
    edit.page=None;
    edit.page_fields=Some(pages);
    Ok(n)
}

pub(crate) fn set_pivot_measures(original:Option<&Original>,wb:&mut Workbook,name:&str,
    source:Area,old:Area,new:Area,items:&[(&str,u32)],across:bool,page:Option<(&str,Option<&str>)>,subtotals:Option<crate::workbook::PivotSubtotals>,sorting:Option<(usize, Vec<i8>)>,axes:Option<[Vec<&str>;2]>,data:&str) -> Result<usize,String> {
    if !(1..=8).contains(&items.len()) || source.sheet as usize>=wb.sheets.len()
        || source.r2>=MAX_ROW || source.c2>=MAX_COL || source.r1>=source.r2 || source.c1>source.c2 {
        return Err("Choose one to eight pivot measures.".into());
    }
    let mut measures=Vec::new();
    for &(title,method) in items {
        let col=pivot_heading_column(wb,source,title).ok_or("Choose a unique source heading for each measure.")?;
        let key=crate::workbook::cell_key(source.sheet,source.r1,col);
        if method as usize>=PIVOT_METHODS.len() || measures.contains(&(key,method)) {
            return Err("Use each field and calculation pair only once.".into());
        }
        measures.push((key,method));
    }
    if sorting.as_ref().is_some_and(|(_,order)|order.iter().any(|v|v.unsigned_abs() as usize>measures.len())) {
        return Err("Sort using a measure in this report.".into());
    }
    let filter=match page {
        Some(("",None))=>Some(PivotPageEdit{field:None,selected:None}),
        Some((field,choice))=>{
            if items.iter().any(|&(title,_)|title==field) {
                return Err("Choose a page field separate from the measures.".into());
            }
            Some(pivot_page_selection(wb,source,field,choice)?)
        }
        None=>None,
    };
    let chosen = if let Some(axes) = axes {
        let mut used: std::collections::HashSet<u64> = measures.iter().map(|&(k,_)|k).collect();
        if let Some(edit) = wb.resized_pivots.get(name) {
            used.extend(edit.page_fields.iter().flatten().filter_map(|p|p.field));
            used.extend(edit.page.as_ref().and_then(|p|p.field));
        }
        let mut keys = [Vec::new(),Vec::new()];
        for (index,fields) in axes.iter().enumerate() {
            for heading in fields {
                let col=pivot_heading_column(wb,source,heading).ok_or("Choose unique category headings.")?;
                let key=crate::workbook::cell_key(source.sheet,source.r1,col);
                if !used.insert(key) {return Err("Choose a different source field for each category, filter and value.".into());}
                keys[index].push(key);
            }
        }
        Some(keys)
    } else {None};
    let count=update_pivot(original,wb,name,old,new,data,None,None)?;
    let edit=wb.resized_pivots.get_mut(name).expect("successful pivot update");
    if chosen.is_some() {edit.axis_fields=chosen;}
    edit.measures=Some((across,measures));
    if subtotals.is_some() {edit.measure_subtotals=subtotals;}
    if sorting.is_some() {edit.measure_sorts=sorting;}
    if filter.is_some() {edit.page=filter;edit.page_fields=None;}
    Ok(count)
}

pub(crate) fn subtotal_levels(value: &str) -> Result<Vec<Vec<&'static str>>, String> {
    if value.split('|').count() > MAX_COL as usize {
        return Err("Too many pivot subtotal levels.".into());
    }
    value.split('|').map(subtotal_methods).collect()
}

pub(crate) fn subtotal_methods(value:&str)->Result<Vec<&'static str>,String>{
    const NAMES:[&str;12]=["auto","sum","count","average","max","min","product","countnums","stdev","stdevp","var","varp"];
    if value.is_empty() || value=="0" {return Ok(Vec::new());}
    if value=="1" {return Ok(vec!["auto"]);}
    let mut chosen=Vec::new();
    for item in value.split(',') {
        let code=NAMES.iter().copied().find(|&x|x==item).ok_or("Invalid subtotal calculation.")?;
        if chosen.contains(&code) || !chosen.is_empty() && (code=="auto" || chosen.contains(&"auto")) {
            return Err("Choose automatic subtotals or distinct custom calculations.".into());
        }
        chosen.push(code);
    }
    Ok(chosen)
}

// Only edit the subtotal block of an outer level. Keep member order,
// sorting, labels and the rest of the original field verbatim.
fn measure_subtotal_xml(field:&str,methods:&[&str])->Result<String,String> {
    let mut entries=String::new();
    if !methods.is_empty() {
        entries.push_str("<table:data-pilot-subtotals>");
        for method in methods {
            entries.push_str("<table:data-pilot-subtotal");
            attr("table:function",method,&mut entries);
            entries.push_str("/>");
        }
        entries.push_str("</table:data-pilot-subtotals>");
    }
    replace_level_child(field,"table:data-pilot-subtotals",&entries)
}

fn replace_level_child(field:&str, child:&str, entries:&str) -> Result<String,String> {
    let enabled=!entries.is_empty();
    let mut rd=Reader::new(field);
    let mut level=None;
    while let Some(event)=rd.next()? {
        if let Ev::Start{name,empty,..}=event {
            let end=rd.pos();
            if name=="table:data-pilot-level" {
                level=Some((end,empty));
            } else if name==child {
                let start=field[..end].rfind('<').ok_or("Invalid subtotal element.")?;
                if !empty {rd.skip()?;}
                return Ok(format!("{}{}{}",&field[..start],entries,&field[rd.pos()..]));
            }
        }
    }
    if !enabled {return Ok(field.to_owned());}
    let mut out=field.to_owned();
    if let Some((end,empty))=level {
        if empty {
            let cut=field[..end].rfind('/').ok_or("Invalid field level.")?;
            out.replace_range(cut..end,&format!(">{entries}</table:data-pilot-level>"));
        } else {
            out.insert_str(end,entries);
        }
    } else {
        let node=format!("<table:data-pilot-level>{entries}</table:data-pilot-level>");
        if let Some(end)=field.rfind("</table:data-pilot-field") {
            out.insert_str(end,&node);
        } else if let Some(end)=field.rfind("/>") {
            out.replace_range(end..,&format!(">{node}</table:data-pilot-field>"));
        } else {return Err("Invalid category field.".into());}
    }
    Ok(out)
}

fn save_measure_sort(field:&str,measure:Option<&str>,descending:bool)->Result<String,String> {
    let mut sort=String::new();
    if let Some(label)=measure {
        sort.push_str("<table:data-pilot-sort-info");
        attr("table:order",if descending {"descending"}else{"ascending"},&mut sort);
        attr("table:data-field",label,&mut sort);
        sort.push_str(r#" table:sort-mode="data"/>"#);
    }
    let mut reader=Reader::new(field);
    let mut level=None;
    while let Some(event)=reader.next()? {
        if let Ev::Start{name,attrs,empty}=event {
            if name=="table:data-pilot-level" {level=Some((reader.pos(),empty));}
            if name=="table:data-pilot-sort-info" {
                let mode=xml::attr(attrs,"table:sort-mode");
                if measure.is_none() && mode.as_deref()!=Some("data") {return Ok(field.to_owned());}
                let start=field[..reader.pos()].rfind('<').ok_or("Invalid sort metadata.")?;
                if !empty {reader.skip()?;}
                return Ok(format!("{}{}{}",&field[..start],sort,&field[reader.pos()..]));
            }
        }
    }
    if sort.is_empty() {return Ok(field.to_owned());}
    let mut out=field.to_owned();
    if let Some((end,empty))=level {
        if empty {
            let start=field[..end].rfind('/').ok_or("Invalid pivot level.")?;
            out.replace_range(start..end,&format!(">{sort}</table:data-pilot-level>"));
        } else {
            let close=field.rfind("</table:data-pilot-level").ok_or("Missing pivot level.")?;
            out.insert_str(close,&sort);
        }
    } else {
        let node=format!("<table:data-pilot-level>{sort}</table:data-pilot-level>");
        if let Some(end)=field.rfind("</table:data-pilot-field") {out.insert_str(end,&node);}
        else if let Some(end)=field.rfind("/>") {out.replace_range(end..,&format!(">{node}</table:data-pilot-field>"));}
        else {return Err("Invalid pivot category.".into());}
    }
    Ok(out)
}

// Keep the filter order chosen by the user. Move only page and hidden
// fields. The source, axes, subtotals and Data dimension retain their XML.
fn save_page_fields(xml:String,wb:&Workbook)->Result<String,String>{
    if !wb.resized_pivots.values().any(|edit|edit.page_fields.is_some()) {return Ok(xml);}
    let mut rd=Reader::new(&xml);
    let mut out=String::new();
    let mut saved=0;
    while let Some(ev)=rd.next()? {
        let Ev::Start{name:"table:data-pilot-table",attrs,empty:false}=ev else {continue};
        let name=xml::attr(attrs,"table:name").unwrap_or_default();
        let Some(edit)=wb.resized_pivots.get(name.as_ref()) else {continue};
        let Some(pages)=edit.page_fields.as_ref() else {continue};
        let begin=rd.pos();
        let start=xml[..begin].rfind('<').ok_or("Invalid pivot table.")?;
        rd.skip()?;
        let content=element_body(&xml,begin,rd.pos(),false);
        let mut order=BTreeMap::new();
        let mut labels=Vec::new();
        for (i,p) in pages.iter().enumerate() {
            let label=p.field.and_then(|k|wb.pivot_field_name(k)).ok_or("A page filter lost its source heading.")?;
            if order.insert(label.to_string(),i).is_some(){return Err("A page heading is no longer unique.".into());}
            labels.push(label);
        }
        let mut chosen=vec![String::new();pages.len()];
        let mut fields=String::new();
        let mut input=Reader::new(content);
        let mut from=0;
        let mut slot=None;
        let (mut rows,mut cols)=(0u32,0u32);
        while let Some(event)=input.next()? {
            let Ev::Start{name:"table:data-pilot-field",attrs,empty}=event else {continue};
            let head=input.pos();
            let at=content[..head].rfind('<').ok_or("Invalid pivot field.")?;
            if !empty {input.skip()?;}
            slot.get_or_insert(at);
            let role=xml::attr(attrs,"table:orientation").unwrap_or_default();
            let title=xml::attr(attrs,"table:source-field-name").unwrap_or_default();
            let index=order.get(title.as_ref()).copied();
            match role.as_ref() {
                "row"=>rows+=1,
                "column"=>cols+=1,
                _=>{}
            }
            if index.is_none() && role!="page" {continue;}
            if !matches!(role.as_ref(),"page"|"hidden"|"") {
                return Err("A page field conflicts with another pivot field.".into());
            }
            fields.push_str(&content[from..at]);
            let target=if let Some(i)=index {
                if !chosen[i].is_empty(){return Err("The page source heading is ambiguous.".into());}
                &mut chosen[i]
            }else{&mut fields};
            start_tag("table:data-pilot-field",attrs,&|k|matches!(k,"table:orientation"|"table:selected-page"|"table:function"),target);
            attr("table:orientation",if index.is_some(){"page"}else{"hidden"},target);
            attr("table:function","auto",target);
            if let Some(item)=index.and_then(|i|pages[i].selected.as_deref()) {attr("table:selected-page",item,target);}
            if empty {target.push_str("/>");}
            else {target.push('>');target.push_str(&content[head..input.pos()]);}
            from=input.pos();
        }
        fields.push_str(&content[from..]);
        for (i,field) in chosen.iter_mut().enumerate() {
            if !field.is_empty() {continue;}
            field.push_str("<table:data-pilot-field");
            attr("table:source-field-name",&labels[i],field);
            attr("table:orientation","page",field);
            attr("table:function","auto",field);
            if let Some(choice)=&pages[i].selected {attr("table:selected-page",choice,field);}
            field.push_str(r#"><table:data-pilot-level table:show-empty="false"/></table:data-pilot-field>"#);
        }
        let pos=slot.ok_or("This pivot has no fields.")?;
        fields.insert_str(pos,&chosen.concat());
        let a=edit.area;
        // OpenOffice puts the optional Filter button ahead of page fields.
        // A single spacer separates all buttons from the result header.
        let button_rows=pages.len() as u32+u32::from(!matches!(
            xml::attr(attrs,"table:show-filter-button").as_deref(),Some("false"|"0")));
        let header=a.r1+button_rows+u32::from(button_rows!=0);
        let mut buttons=Vec::new();
        let mut button=|r,c|{
            let mut cell=String::new();
            address(wb,&Area{r1:r,r2:r,c1:c,c2:c,..a},&mut cell);
            buttons.push(cell);
        };
        for i in 0..button_rows {button(a.r1+i,a.c1);}
        for i in 0..rows {button(header+cols,a.c1+i);}
        for i in 0..cols {button(header,a.c1+rows+i);}
        out.push_str(&xml[saved..start]);
        start_tag("table:data-pilot-table",attrs,&|key|key=="table:buttons",&mut out);
        attr("table:buttons",&buttons.join(" "),&mut out);
        out.push('>');
        out.push_str(&fields);
        out.push_str("</table:data-pilot-table>");
        saved=rd.pos();
    }
    out.push_str(&xml[saved..]);
    Ok(out)
}

// Build an ordered category list before regenerating measure metadata.
// Reuse each named field's level, member ordering and extension markup.
// ODS permits unused source fields to be omitted entirely.
fn ordered_pivot_axes(content:&str,wb:&Workbook,axes:&[Vec<u64>;2]) -> Result<String,String> {
    let mut order=Vec::new();
    let mut chosen=BTreeMap::new();
    for (axis,keys) in axes.iter().enumerate() {
        for &key in keys {
            let name=wb.pivot_field_name(key).ok_or("A pivot category lost its source heading.")?;
            let role=if axis==0 {"row"} else {"column"};
            if chosen.insert(name.to_string(),(order.len(),role)).is_some() {
                return Err("Two pivot categories now share a source heading.".into());
            }
            order.push((name,role,String::new()));
        }
    }
    let mut rd=Reader::new(content);
    let mut untouched=String::new();
    let mut last=0;
    let mut slot=None;
    while let Some(event)=rd.next()? {
        let Ev::Start{name:"table:data-pilot-field",attrs,empty}=event else {continue};
        let body=rd.pos();
        let start=content[..body].rfind('<').ok_or("Invalid pivot category.")?;
        if !empty {rd.skip()?;}
        slot.get_or_insert(untouched.len()+start-last);
        if xml::attr(attrs,"table:is-data-layout-field").as_deref()==Some("true") {continue;}
        let title=xml::attr(attrs,"table:source-field-name").unwrap_or_default();
        let orientation=xml::attr(attrs,"table:orientation").unwrap_or_default();
        let wanted=chosen.get(title.as_ref()).copied();
        if wanted.is_none() && !matches!(orientation.as_ref(),"row"|"column") {continue;}
        untouched.push_str(&content[last..start]);
        let (target,role)=if let Some((index,role))=wanted {
            let field=&mut order[index].2;
            if !field.is_empty() { return Err("Ambiguous repeated pivot field.".into()); }
            (field,role)
        } else {(&mut untouched,"hidden")};
        start_tag("table:data-pilot-field",attrs,&|k|
            matches!(k,"table:orientation"|"table:function"|"table:selected-page"),target);
        attr("table:orientation",role,target);
        attr("table:function","auto",target);
        if empty {target.push_str("/>");} else {
            target.push('>');
            target.push_str(&content[body..rd.pos()]);
        }
        last=rd.pos();
    }
    untouched.push_str(&content[last..]);
    let mut arranged=String::new();
    for (name,role,field) in order {
        if !field.is_empty() {arranged.push_str(&field); continue;}
        arranged.push_str("<table:data-pilot-field");
        attr("table:source-field-name",&name,&mut arranged);
        attr("table:orientation",role,&mut arranged);
        arranged.push_str(r#" table:function="auto"><table:data-pilot-level table:show-empty="false"/></table:data-pilot-field>"#);
    }
    untouched.insert_str(slot.ok_or("Missing category fields.")?,&arranged);
    Ok(untouched)
}


// Preserve the source and categorical fields. Replace only the measure roles,
// the Data dimension and the addresses of the field buttons in this report.
fn save_measure_fields(xml:String,wb:&Workbook) -> Result<String,String> {
    if !wb.resized_pivots.values().any(|e|e.measures.is_some()) {return Ok(xml);}
    let mut reader=Reader::new(&xml);
    let mut out=String::with_capacity(xml.len());
    let mut copied=0;
    while let Some(event)=reader.next()? {
        let Ev::Start{name:"table:data-pilot-table",attrs,empty:false}=event else {continue};
        let key=xml::attr(attrs,"table:name").unwrap_or_default();
        let Some(edit)=wb.resized_pivots.get(key.as_ref()) else {continue};
        let Some((across,values))=&edit.measures else {continue};
        let body=reader.pos();
        let start=xml[..body].rfind('<').ok_or("Unreadable pivot definition.")?;
        reader.skip()?;
        let content=element_body(&xml,body,reader.pos(),false);
        let arranged;
        let content=if let Some(axes)=&edit.axis_fields {
            arranged=ordered_pivot_axes(content,wb,axes)?;
            arranged.as_str()
        } else {content};
        let names=values.iter().map(|&(k,_)|wb.pivot_field_name(k).ok_or("A measure lost its source heading."))
            .collect::<Result<Vec<_>,_>>()?;
        let mut fields=String::new();
        let mut rd=Reader::new(content);
        let mut saved=0;
        let (mut rows,mut cols)=(0u32,0u32);
        let mut page_count=0;
        let mut data_slot=None;
        while let Some(ev)=rd.next()? {
            let Ev::Start{name:"table:data-pilot-field",attrs,empty}=ev else {continue};
            let from=content[..rd.pos()].rfind('<').ok_or("Missing pivot field.")?;
            if !empty {rd.skip()?;}
            let layout=xml::attr(attrs,"table:is-data-layout-field").as_deref()==Some("true");
            let role=xml::attr(attrs,"table:orientation").unwrap_or_default();
            let title=xml::attr(attrs,"table:source-field-name").unwrap_or_default();
            if !layout && role=="page" {page_count+=1;continue;}
            if !layout && (role=="row" || role=="column") {
                let level=if role=="row" {rows}else{cols};
                if (role=="column")==*across && edit.measure_position.map(u32::from)==Some(level) {
                    data_slot=Some(fields.len()+from-saved);
                }
                if role=="row" {rows+=1;} else {cols+=1;}
                let mut field=Cow::Borrowed(&content[from..rd.pos()]);
                if let Some(methods)=edit.measure_subtotals.as_ref()
                    .and_then(|axes| axes[usize::from(role=="column")].get(level as usize)) {
                    field=Cow::Owned(measure_subtotal_xml(&field,methods)?);
                } else if edit.axis_fields.is_some() {
                    field=Cow::Owned(measure_subtotal_xml(&field,&[])?);
                }
                if let Some((offset,order))=&edit.measure_sorts {
                    let axis=if role=="row" {&order[..*offset]} else {&order[*offset..]};
                    let sort=*axis.get(level as usize).ok_or("Too many pivot levels.")?;
                    let measure=if sort==0 {None} else {
                        Some(names.get(sort.unsigned_abs() as usize-1).ok_or("Missing sort measure.")?.as_ref())
                    };
                    field=Cow::Owned(save_measure_sort(&field,measure,sort<0)?);
                }
                if let Cow::Owned(value)=field {
                    fields.push_str(&content[saved..from]);
                    fields.push_str(&value);
                    saved=rd.pos();
                }
                continue;
            }
            let selected=names.iter().any(|v|v.as_ref()==title.as_ref());
            if !layout && !selected && role!="data" {continue;}
            fields.push_str(&content[saved..from]);
            if !layout && !selected {
                fields.push_str("<table:data-pilot-field");
                attr("table:source-field-name",&title,&mut fields);
                fields.push_str(r#" table:orientation="hidden" table:function="auto"><table:data-pilot-level table:show-empty="false"/></table:data-pilot-field>"#);
            }
            saved=rd.pos();
        }
        fields.push_str(&content[saved..]);
        for (i,(heading,(_,method))) in names.iter().zip(values).enumerate() {
            fields.push_str("<table:data-pilot-field");
            attr("table:source-field-name",heading,&mut fields);
            attr("table:orientation","data",&mut fields);
            attr("table:function",PIVOT_METHODS[*method as usize],&mut fields);
            fields.push_str(r#"><table:data-pilot-level table:show-empty="false"/>"#);
            if let Some(view)=edit.measure_views.get(i).filter(|v|!v.is_empty()) {
                fields.push_str("<table:data-pilot-field-reference");
                attr("table:type",view,&mut fields);
                if let Some(Some(key))=edit.measure_bases.get(i) {
                    let name=wb.pivot_field_name(*key).ok_or("The pivot reference field lost its heading.")?;
                    attr("table:field-name",&name,&mut fields);
                }
                if view.starts_with("member-") {
                    let (kind,label)=edit.measure_members.get(i).ok_or("Missing pivot comparison item.")?;
                    attr("table:member-type",kind,&mut fields);
                    if *kind=="named" {attr("table:member-name",label,&mut fields);}
                }
                fields.push_str("/>");
            }
            fields.push_str("</table:data-pilot-field>");
        }
        // A single value is the report caption. Only a repeated value
        // dimension occupies a row or column field and needs a button.
        if values.len()>1 {
            let mut data_field=String::from(r#"<table:data-pilot-field table:source-field-name="" table:is-data-layout-field="true""#);
            attr("table:orientation",if *across {"column"} else {"row"},&mut data_field);
            data_field.push_str(r#" table:function="auto"><table:data-pilot-level table:show-empty="false"/></table:data-pilot-field>"#);
            if let Some(index)=data_slot {fields.insert_str(index,&data_field);}
            else {fields.push_str(&data_field);}
            rows+=u32::from(!*across);
            cols+=u32::from(*across);
        }
        let mut buttons=Vec::new();
        let a=edit.area;
        let button_rows=page_count+u32::from(!matches!(
            xml::attr(attrs,"table:show-filter-button").as_deref(),Some("false"|"0")));
        let header=a.r1+button_rows+u32::from(button_rows!=0);
        for offset in 0..button_rows {
            let mut cell=String::new();
            address(wb,&Area{r1:a.r1+offset,r2:a.r1+offset,c2:a.c1,..a},&mut cell);
            buttons.push(cell);
        }
        for i in 0..rows+cols {
            let (r,c)=if i<rows {(header+cols,a.c1+i)}else{(header,a.c1+i)};
            let mut cell=String::new();
            address(wb,&Area{r1:r,r2:r,c1:c,c2:c,..a},&mut cell);
            buttons.push(cell);
        }
        out.push_str(&xml[copied..start]);
        start_tag("table:data-pilot-table",attrs,&|k|k=="table:buttons",&mut out);
        attr("table:buttons",&buttons.join(" "),&mut out);
        out.push('>');
        out.push_str(&fields);
        out.push_str("</table:data-pilot-table>");
        copied=reader.pos();
    }
    out.push_str(&xml[copied..]);
    Ok(out)
}

fn save_pivot_sources(xml:String, wb:&Workbook)->Result<String,String>{
    if !wb.resized_pivots.values().any(|e|e.source_override.is_some()) {return Ok(xml);}
    let mut rd=Reader::new(&xml);
    let mut active=None;
    let mut out=String::with_capacity(xml.len());
    let mut from=0;
    while let Some(event)=rd.next()? {
        match event {
            Ev::Start{name:"table:data-pilot-table",attrs,..}=>{
                let key=xml::attr(attrs,"table:name").unwrap_or_default();
                active=wb.resized_pivots.get(key.as_ref()).and_then(|edit|edit.source_override);
            }
            Ev::End{name:"table:data-pilot-table"}=>active=None,
            Ev::Start{name:"table:source-cell-range",attrs,empty}=>{
                let Some(area)=active.take() else {continue};
                let mut range=String::new();
                address(wb,&area,&mut range);
                let start=xml[..rd.pos()].rfind('<').ok_or("Invalid pivot source.")?;
                out.push_str(&xml[from..start]);
                start_tag("table:source-cell-range",attrs,&|k|k=="table:cell-range-address",&mut out);
                attr("table:cell-range-address",&range,&mut out);
                out.push_str(if empty {"/>"}else{">"});
                from=rd.pos();
            }
            _=>{}
        }
    }
    out.push_str(&xml[from..]);
    Ok(out)
}

// Apply display names last so earlier edits always find their original key.
fn save_pivot_names(xml:String,wb:&Workbook) -> Result<String,String> {
    if wb.pivot_names.is_empty() && wb.detached_pivots.is_empty(){return Ok(xml);}
    let mut reader=Reader::new(&xml);
    let mut out=String::with_capacity(xml.len());
    let mut from=0;
    while let Some(ev)=reader.next()? {
        let Ev::Start{name:"table:data-pilot-table",attrs,empty}=ev else {continue};
        let key=xml::attr(attrs,"table:name").unwrap_or_default();
        if wb.detached_pivots.contains_key(key.as_ref()) {
            let start=xml[..reader.pos()].rfind('<').ok_or("Invalid pivot header.")?;
            out.push_str(&xml[from..start]);
            if !empty {reader.skip()?;}
            from=reader.pos();
            continue;
        }
        let Some(title)=wb.pivot_names.get(key.as_ref()) else {continue};
        let start=xml[..reader.pos()].rfind('<').ok_or("Invalid pivot header.")?;
        out.push_str(&xml[from..start]);
        start_tag("table:data-pilot-table",attrs,&|k|k=="table:name",&mut out);
        attr("table:name",title,&mut out);
        out.push_str(if empty {"/>"}else{">"});
        from=reader.pos();
    }
    out.push_str(&xml[from..]);
    Ok(out)
}

fn save_pivot_members(xml:String,wb:&Workbook) -> Result<String,String> {
    if !wb.resized_pivots.values().any(|e| !e.member_edits.is_empty()) {return Ok(xml);}
    let mut reader=Reader::new(&xml);
    let mut out=String::with_capacity(xml.len());
    let mut from=0;
    let mut active=BTreeMap::new();
    while let Some(event)=reader.next()? {
        match event {
            Ev::Start{name:"table:data-pilot-table",attrs,..}=>{
                active.clear();
                let name=xml::attr(attrs,"table:name").unwrap_or_default();
                if let Some(edit)=wb.resized_pivots.get(name.as_ref()) {
                    for (key,items,limit) in &edit.member_edits {
                        let field=wb.pivot_field_name(*key).ok_or("A pivot item field lost its source heading.")?;
                        active.insert(field.to_string(),(items,limit));
                    }
                }
            }
            Ev::End{name:"table:data-pilot-table"}=>active.clear(),
            Ev::Start{name:"table:data-pilot-field",attrs,empty} if !active.is_empty()=>{
                if !matches!(xml::attr(attrs,"table:orientation").as_deref(),Some("row"|"column")) {continue;}
                let name=xml::attr(attrs,"table:source-field-name").unwrap_or_default();
                let Some((items,limit))=active.remove(name.as_ref()) else {continue};
                let start=xml[..reader.pos()].rfind('<').ok_or("Invalid pivot field.")?;
                if !empty {reader.skip()?;}
                let mut members=String::from("<table:data-pilot-members>");
                for (label,mode) in items {
                    members.push_str("<table:data-pilot-member");
                    attr("table:name",label,&mut members);
                    attr("table:display",if *mode=="hidden" {"false"} else {"true"},&mut members);
                    attr("table:show-details",if *mode=="collapsed" {"false"} else {"true"},&mut members);
                    members.push_str("/>");
                }
                members.push_str("</table:data-pilot-members>");
                out.push_str(&xml[from..start]);
                let field=replace_level_child(&xml[start..reader.pos()],"table:data-pilot-members",&members)?;
                let mut display=String::new();
                if let Some(rule)=limit {
                    let measure=wb.pivot_field_name(rule.measure).ok_or("The ranking measure lost its heading.")?;
                    display.push_str("<table:data-pilot-display-info");
                    attr("table:enabled","true",&mut display);
                    attr("table:display-member-mode",if rule.highest {"from-top"} else {"from-bottom"},&mut display);
                    attr("table:member-count",&rule.count.to_string(),&mut display);
                    attr("table:data-field",&measure,&mut display);
                    display.push_str("/>");
                }
                out.push_str(&replace_level_child(&field,"table:data-pilot-display-info",&display)?);
                from=reader.pos();
            }
            _=>{}
        }
    }
    out.push_str(&xml[from..]);
    Ok(out)
}

// Only the filter element inside the selected pivot source is replaced.
// A worksheet database filter and other pivot sources remain independent.
fn save_pivot_filters(xml:String,wb:&Workbook)->Result<String,String> {
    if !wb.resized_pivots.values().any(|edit|edit.source_filter.is_some()) {return Ok(xml);}
    let mut rd=Reader::new(&xml);
    let mut out=String::with_capacity(xml.len());
    let mut copied=0;
    let mut active=None;
    while let Some(ev)=rd.next()? {
        match ev {
            Ev::Start{name:"table:data-pilot-table",attrs,empty:false}=>{
                let name=xml::attr(attrs,"table:name").unwrap_or_default();
                active=wb.resized_pivots.get(name.as_ref()).and_then(|edit|edit.source_filter.as_ref());
            }
            Ev::End{name:"table:data-pilot-table"}=>active=None,
            Ev::Start{name:"table:source-cell-range",attrs,empty} if active.is_some()=>{
                let (_,criteria)=active.take().unwrap();
                let body=rd.pos();
                let start=xml[..body].rfind('<').ok_or("Invalid pivot source.")?;
                if !empty {rd.skip()?;}
                let saved=element_body(&xml,body,rd.pos(),empty);
                out.push_str(&xml[copied..start]);
                start_tag("table:source-cell-range",attrs,&|_|false,&mut out);
                out.push('>');
                let mut fields=Reader::new(saved);
                let mut from=0;
                while let Some(item)=fields.next()? {
                    if let Ev::Start{name:"table:filter",empty,..}=item {
                        let index=saved[..fields.pos()].rfind('<').ok_or("Invalid pivot filter.")?;
                        out.push_str(&saved[from..index]);
                        if !empty {fields.skip()?;}
                        from=fields.pos();
                    }
                }
                if !criteria.clauses.is_empty() {
                    out.push_str(&filter_condition_xml(criteria,None,false,false));
                }
                out.push_str(&saved[from..]);
                out.push_str("</table:source-cell-range>");
                copied=rd.pos();
            }
            _=>{}
        }
    }
    out.push_str(&xml[copied..]);
    Ok(out)
}

fn apply_created_pivots(mut xml: String, wb: &Workbook) -> Result<String, String> {
    let mut definitions = String::new();
    let mut pivots: Vec<_> = wb.resized_pivots.iter().filter_map(|(name, edit)| Some((name, edit, edit.created.as_ref()?))).collect();
    pivots.sort_unstable_by_key(|(name, _, _)| name.as_str());
    for (name, edit, created) in pivots {
        let target = edit.area;
        let mut target_address = String::new();
        address(wb, &target, &mut target_address);
        let mut source_address = String::new();
        address(wb, &created.source, &mut source_address);
        let page = edit.page.as_ref().filter(|item|item.field.is_some());
        let header = target.r1 + if page.is_some() {2} else {0};
        let mut buttons = String::new();
        if page.is_some() {
            address(wb,&Area{r2:target.r1,c2:target.c1,..target},&mut buttons);
            buttons.push(' ');
        }
        let extra = edit.secondary_fields.unwrap_or_default();
        let row_count = 1+u32::from(extra[0].is_some());
        let col_count = 1+u32::from(extra[1].is_some());
        for n in 0..row_count {
            address(wb,&Area {r1:header+col_count,r2:header+col_count,c1:target.c1+n,c2:target.c1+n,..target},&mut buttons);
            buttons.push(' ');
        }
        for n in 0..col_count {
            if n!=0 { buttons.push(' '); }
            let col=target.c1+row_count+n;
            address(wb,&Area {r1:header,r2:header,c1:col,c2:col,..target},&mut buttons);
        }
        definitions.push_str("<table:data-pilot-table");
        attr("table:show-filter-button", if edit.show_filter.unwrap_or(false) {"true"} else {"false"}, &mut definitions);
        let totals = created.totals.as_odf();
        attr("table:grand-total", totals, &mut definitions);
        attr("table:name", name, &mut definitions);
        attr("table:target-range-address", &target_address, &mut definitions);
        attr("table:buttons", &buttons, &mut definitions);
        definitions.push_str("><table:source-cell-range");
        attr("table:cell-range-address", &source_address, &mut definitions);
        definitions.push_str("/>");
        let mut used = std::collections::HashSet::new();
        if let Some(item) = page {
            let label = item.field.and_then(|key|wb.pivot_field_name(key))
                .ok_or("The pivot page no longer has a heading.")?;
            used.insert(label.to_string());
            definitions.push_str("<table:data-pilot-field");
            attr("table:source-field-name",&label,&mut definitions);
            attr("table:orientation","page",&mut definitions);
            attr("table:function","auto",&mut definitions);
            if let Some(choice)=&item.selected { attr("table:selected-page",choice,&mut definitions); }
            definitions.push_str("><table:data-pilot-level table:show-empty=\"false\"/></table:data-pilot-field>");
        }
        for (index, orientation) in ["row", "column", "data"].into_iter().enumerate() {
            let heading = edit.fields.and_then(|keys| wb.pivot_field_name(keys[index]))
                .unwrap_or_else(|| created.headings[index].clone());
            used.insert(heading.to_string());
            let method = if index == 2 { PIVOT_METHODS[edit.method.unwrap_or(0) as usize] } else { "auto" };
            definitions.push_str("<table:data-pilot-field");
            attr("table:source-field-name", &heading, &mut definitions);
            attr("table:orientation", orientation, &mut definitions);
            attr("table:function", method, &mut definitions);
            definitions.push_str("><table:data-pilot-level table:show-empty=\"false\"/></table:data-pilot-field>");
            if let Some(key)=extra.get(index).copied().flatten() {
                let second=wb.pivot_field_name(key).ok_or("A secondary pivot field lost its heading.")?;
                if !used.insert(second.to_string()) { return Err("Duplicate secondary pivot field.".into()); }
                definitions.push_str("<table:data-pilot-field");
                attr("table:source-field-name",&second,&mut definitions);
                attr("table:orientation",orientation,&mut definitions);
                definitions.push_str(r#" table:function="auto"><table:data-pilot-level table:show-empty="false"/></table:data-pilot-field>"#);
            }
        }
        let choices = pivot_headings(wb,created.source);
        for heading in &choices {
            if heading.trim().is_empty() || used.contains(heading.as_ref()) ||
                choices.iter().filter(|candidate| *candidate==heading).count()!=1 { continue; }
            definitions.push_str("<table:data-pilot-field");
            attr("table:source-field-name",heading,&mut definitions);
            definitions.push_str(r#" table:orientation="hidden" table:function="auto"><table:data-pilot-level table:show-empty="false"/></table:data-pilot-field>"#);
        }
        definitions.push_str("</table:data-pilot-table>");
    }
    if definitions.is_empty() {
        return Ok(xml);
    }
    const CLOSE: &str = "</table:data-pilot-tables>";
    if let Some(at) = xml.find(CLOSE) {
        xml.insert_str(at, &definitions);
    } else if let Some(at) = xml.find("<table:data-pilot-tables") {
        let mut reader = Reader::new(&xml[at..]);
        let Some(Ev::Start { attrs, empty: true, .. }) = reader.next()? else {
            return Err("The workbook has an incomplete pivot table collection.".into());
        };
        let mut replacement = String::new();
        start_tag("table:data-pilot-tables", attrs, &|_| false, &mut replacement);
        replacement.push('>');
        replacement.push_str(&definitions);
        replacement.push_str(CLOSE);
        let end = at + reader.pos();
        xml.replace_range(at..end, &replacement);
    } else {
        let at = xml.rfind("</office:spreadsheet>").ok_or("Spreadsheet body missing.")?;
        xml.insert_str(at, &format!("<table:data-pilot-tables>{definitions}{CLOSE}"));
    }
    Ok(xml)
}

fn apply_pivot_targets(xml: String, wb: &Workbook) -> Result<String, String> {
    if wb.resized_pivots.values().all(|edit| edit.created.is_some()) {
        return Ok(xml);
    }
    let start = xml.find("<table:data-pilot-tables").ok_or("The saved pivot definitions are missing.")?;
    let mut reader = Reader::new(&xml[start..]);
    let mut copied = start;
    let mut output = String::with_capacity(xml.len());
    output.push_str(&xml[..start]);
    while let Some(event) = {
        let at = start + reader.pos();
        reader.next()?.map(|item| (at, item))
    } {
        match event {
            (at, Ev::Start { name: "table:data-pilot-table", attrs, empty }) => {
                let name = xml::attr(attrs, "table:name");
                let edit = name.as_deref().and_then(|name| wb.resized_pivots.get(name)).filter(|edit| edit.created.is_none());
                if let Some(edit) = edit {
                    output.push_str(&xml[copied..at]);
                    start_tag("table:data-pilot-table", attrs, &|key| key == "table:target-range-address"
                        || (edit.show_filter.is_some() && key == "table:show-filter-button")
                        || (edit.totals.is_some() && key == "table:grand-total"), &mut output);
                    if let Some(visible) = edit.show_filter {
                        attr("table:show-filter-button", if visible {"true"} else {"false"}, &mut output);
                    }
                    if let Some(totals) = edit.totals {
                        attr("table:grand-total", totals.as_odf(), &mut output);
                    }
                    let mut target = String::new();
                    address(wb, &edit.area, &mut target);
                    attr("table:target-range-address", &target, &mut output);
                    output.push_str(if empty { "/>" } else { ">" });
                    copied = start + reader.pos();
                }
                if !empty {
                    if let Some(edit) = edit.filter(|edit| edit.method.is_some() || edit.fields.is_some() || edit.page.is_some()) {
                        let names = edit.fields.map(|keys| keys.map(|key| wb.pivot_field_name(key)));
                        if names.as_ref().is_some_and(|names| names.iter().any(Option::is_none)) {
                            return Err("A selected pivot field no longer has a source heading.".into());
                        }
                        let extra_keys = edit.secondary_fields.unwrap_or_default();
                        let extra_names = extra_keys.map(|key| key.and_then(|key| wb.pivot_field_name(key)));
                        if extra_keys.iter().zip(&extra_names).any(|(key, name)| key.is_some() && name.is_none()) {
                            return Err("A second pivot field no longer has a source heading.".into());
                        }
                        let page_name = edit.page.as_ref().and_then(|page| page.field).map(|key| wb.pivot_field_name(key)
                            .ok_or("The pivot page field no longer has a source heading.")).transpose()?;
                        let selection = edit.page.as_ref().and_then(|page| page.selected.as_deref());
                        let mut written = [false; 3];
                        let mut page_written = false;
                        let mut second_written = [false; 2];
                        let mut second_fields = String::new();
                        let mut last_field_end = copied;
                        loop {
                            let child = start + reader.pos();
                            match reader.next()? {
                                Some(Ev::Start { name, attrs, empty }) => {
                                    if name == "table:data-pilot-field"
                                        && xml::attr(attrs, "table:is-data-layout-field").as_deref() != Some("true")
                                    {
                                        let old_axis = xml::attr(attrs, "table:orientation");
                                        let field_name = xml::attr(attrs, "table:source-field-name");
                                        let second_axis = extra_names.iter().position(|name| name.is_some()
                                            && name.as_deref() == field_name.as_deref());
                                        if let Some(index) = second_axis {
                                            if second_written[index] {
                                                return Err("A second pivot field matches multiple saved fields.".into());
                                            }
                                            second_written[index] = true;
                                            output.push_str(&xml[copied..child]);
                                            start_tag(name, attrs, &|key| matches!(key, "table:orientation" | "table:function"), &mut second_fields);
                                            attr("table:orientation", PIVOT_AXES[index], &mut second_fields);
                                            attr("table:function", "auto", &mut second_fields);
                                            if empty {
                                                second_fields.push_str("/>");
                                            } else {
                                                second_fields.push('>');
                                                let body = start + reader.pos();
                                                reader.skip()?;
                                                second_fields.push_str(&xml[body..start + reader.pos()]);
                                            }
                                            copied = start + reader.pos();
                                            last_field_end = copied;
                                            continue;
                                        }
                                        let selected_page = page_name.is_some() && field_name.as_deref() == page_name.as_deref();
                                        let retired_page = edit.page.is_some() && old_axis.as_deref() == Some("page") && !selected_page;
                                        if selected_page {
                                            if page_written { return Err("The pivot page field matches multiple saved fields.".into()); }
                                            page_written = true;
                                        }
                                        let selected_axis = names.as_ref().and_then(|names| names.iter()
                                            .position(|name| name.as_deref() == field_name.as_deref()))
                                            .filter(|&index| !edit.preserve_axis_fields || index == 2);
                                        let replace_old_axis = names.is_some() && old_axis.as_deref().is_some_and(|axis| {
                                            axis == "data" || (!edit.preserve_axis_fields && PIVOT_AXES.contains(&axis))
                                        });
                                        let new_axis = if selected_page {
                                            Some("page")
                                        } else if let Some(index) = selected_axis {
                                            if written[index] { return Err("A selected pivot field matches multiple saved fields.".into()); }
                                            written[index] = true;
                                            Some(PIVOT_AXES[index])
                                        } else if retired_page || replace_old_axis {
                                            Some("hidden")
                                        } else {
                                            None
                                        };
                                        let method = edit.method.filter(|_| new_axis.or(old_axis.as_deref()) == Some("data"));
                                        if new_axis.is_some() || method.is_some() || selected_page {
                                            output.push_str(&xml[copied..child]);
                                            start_tag(name, attrs, &|key| {
                                                (new_axis.is_some() && key == "table:orientation")
                                                    || (method.is_some() && key == "table:function")
                                                    || ((selected_page || retired_page) && key == "table:selected-page")
                                            }, &mut output);
                                            if let Some(axis) = new_axis {
                                                attr("table:orientation", axis, &mut output);
                                            }
                                            if let Some(method) = method {
                                                attr("table:function", PIVOT_METHODS[method as usize], &mut output);
                                            }
                                            if let Some(item) = selection.filter(|_| selected_page) {
                                                attr("table:selected-page", item, &mut output);
                                            }
                                            output.push_str(if empty { "/>" } else { ">" });
                                            copied = start + reader.pos();
                                        }
                                    }
                                    if !empty { reader.skip()?; }
                                    if name == "table:data-pilot-field" { last_field_end = start + reader.pos(); }
                                }
                                Some(Ev::End { name: "table:data-pilot-table" }) | None => break,
                                _ => {}
                            }
                        }
                        let required = if edit.preserve_axis_fields { written[2] } else { written == [true; 3] };
                        if names.is_some() && !required {
                            return Err("A selected pivot field no longer matches its saved source heading.".into());
                        }
                        if page_name.is_some() && !page_written {
                            return Err("The pivot page field no longer matches its saved source heading.".into());
                        }
                        if extra_names.iter().zip(second_written).any(|(name, written)| name.is_some() && !written) {
                            return Err("A second pivot field no longer matches its saved source heading.".into());
                        }
                        if !second_fields.is_empty() {
                            // Put second fields after the original field slots so the primary field on each axis comes first.
                            output.push_str(&xml[copied..last_field_end]);
                            output.push_str(&second_fields);
                            copied = last_field_end;
                        }
                    } else {
                        reader.skip()?;
                    }
                }
            }
            (_, Ev::End { name: "table:data-pilot-tables" }) => break,
            _ => {}
        }
    }
    output.push_str(&xml[copied..]);
    Ok(output)
}

// ODF Packages §3.3. The root entry and the first, uncompressed
// mimetype file must agree. Embedded ODF files have their own types.
fn set_root_media_type(manifest: &mut String, media_type: &str) -> Result<(), String> {
    let mut reader = xml::Reader::new(manifest);
    let mut root = None;
    while let Some(event) = reader.next()? {
        let Ev::Start { name: "manifest:file-entry", attrs, .. } = event else { continue };
        if xml::attr(attrs, "manifest:full-path").as_deref() != Some("/") { continue; }
        if root.is_some() { return Err("The manifest has more than one root entry.".into()); }
        let (_, raw) = xml::attrs(attrs).find(|(key,_)| *key == "manifest:media-type")
            .ok_or("The manifest root has no media type.")?;
        let offset = raw.as_ptr() as usize - manifest.as_ptr() as usize;
        root = Some(offset..offset + raw.len());
    }
    manifest.replace_range(root.ok_or("The manifest has no root entry.")?, media_type);
    Ok(())
}

fn write_matching(wb: &Workbook, out: &mut String) {
    if !wb.case_sensitive {
        attr("table:case-sensitive", "false", out);
    }
    if !wb.criteria_whole_cell {
        attr("table:search-criteria-must-apply-to-whole-cell", "false", out);
    }
    if wb.criteria_pattern != CriteriaPattern::RegularExpression {
        attr("table:use-regular-expressions", "false", out);
        if wb.criteria_pattern == CriteriaPattern::Wildcard {
            attr("table:use-wildcards", "true", out);
        }
    }
}

// Preserve the settings body, including iteration and date information.
fn patch_matching(mut content: String, wb: &Workbook) -> Result<String, String> {
    if wb.loaded_matching.is_none_or(|before| before == wb.match_options()) {
        return Ok(content);
    }
    let mut rd = Reader::new(&content);
    let mut spreadsheet = None;
    while let Some(event) = rd.next()? {
        let Ev::Start { name, attrs, empty } = event else { continue; };
        match name {
            "office:spreadsheet" if !empty => spreadsheet = Some(rd.pos()),
            "table:calculation-settings" if spreadsheet.is_some() => {
                let end = rd.pos();
                let start = end - attrs.len() - name.len() - if empty { 3 } else { 2 };
                let mut replacement = String::new();
                start_tag(name, attrs, &|k| matches!(k, "table:case-sensitive" |
                    "table:search-criteria-must-apply-to-whole-cell" |
                    "table:use-wildcards" | "table:use-regular-expressions"), &mut replacement);
                write_matching(wb, &mut replacement);
                replacement.push_str(if empty { "/>" } else { ">" });
                content.replace_range(start..end, &replacement);
                return Ok(content);
            }
            "table:table" if spreadsheet.is_some() => break,
            _ => {}
        }
    }
    let mut tag = String::from("<table:calculation-settings");
    write_matching(wb, &mut tag);
    tag.push_str("/>");
    content.insert_str(spreadsheet.ok_or("Missing spreadsheet for search settings.")?, &tag);
    Ok(content)
}

fn write_iteration(attrs: &str, empty: bool, settings: Option<IterationSettings>, out: &mut String) {
    start_tag("table:iteration", attrs, &|k| matches!(k,
        "table:status" | "table:steps" | "table:maximum-difference"), out);
    attr("table:status", if settings.is_some() { "enable" } else { "disable" }, out);
    if let Some(value) = settings {
        attr("table:steps", &value.steps.to_string(), out);
        attr("table:maximum-difference", &value.tolerance.to_string(), out);
    }
    out.push_str(if empty { "/>" } else { ">" });
}

// Patch only the affected opening tag. Keep null dates, other options,
// comments, extension attributes and the rest of the original XML intact.
fn patch_calculation_settings(mut content: String, wb: &Workbook) -> Result<String, String> {
    if wb.iteration == wb.loaded_iteration { return Ok(content); }
    let mut reader = Reader::new(&content);
    let mut spreadsheet = None;
    let mut replacement = String::new();
    while let Some(event) = reader.next()? {
        let Ev::Start { name, attrs, empty } = event else { continue; };
        let end = reader.pos();
        let start = end - attrs.len() - name.len() - if empty { 3 } else { 2 };
        match name {
            "office:spreadsheet" if !empty => spreadsheet = Some(end),
            "table:calculation-settings" if spreadsheet.is_some() => {
                if empty {
                    start_tag(name, attrs, &|_| false, &mut replacement);
                    replacement.push('>');
                    write_iteration("", true, wb.iteration, &mut replacement);
                    replacement.push_str("</table:calculation-settings>");
                    content.replace_range(start..end, &replacement);
                    return Ok(content);
                }
                while let Some(child) = reader.next()? {
                    match child {
                        Ev::Start { name: "table:iteration", attrs, empty } => {
                            let end = reader.pos();
                            let start = end - attrs.len() - "table:iteration".len() - if empty { 3 } else { 2 };
                            write_iteration(attrs, empty, wb.iteration, &mut replacement);
                            content.replace_range(start..end, &replacement);
                            return Ok(content);
                        }
                        Ev::Start { empty: false, .. } => reader.skip()?,
                        Ev::End { name: "table:calculation-settings" } => {
                            let at = content[..reader.pos()].rfind('<').ok_or("Missing settings end tag.")?;
                            write_iteration("", true, wb.iteration, &mut replacement);
                            content.insert_str(at, &replacement);
                            return Ok(content);
                        }
                        _ => {}
                    }
                }
                return Err("The workbook calculation settings are incomplete.".into());
            }
            "table:table" if spreadsheet.is_some() => break,
            _ => {}
        }
    }
    let at = spreadsheet.ok_or("Missing spreadsheet for calculation settings.")?;
    replacement.push_str("<table:calculation-settings>");
    write_iteration("", true, wb.iteration, &mut replacement);
    replacement.push_str("</table:calculation-settings>");
    content.insert_str(at, &replacement);
    Ok(content)
}

// Saves into a copy of the original package, patching cells and authored document changes.
fn patch_structure_protection(mut content: String, wb: &Workbook) -> Result<String, String> {
    if wb.structure_protected == wb.original_structure_protected { return Ok(content); }
    if wb.structure_fixed { return Err("Cannot replace existing structure protection.".into()); }
    let mut reader = Reader::new(&content);
    while let Some(event) = reader.next()? {
        let Ev::Start { name: "office:spreadsheet", attrs, empty: false } = event else { continue; };
        let name = "office:spreadsheet";
        let end = reader.pos();
        let start = end - attrs.len() - name.len() - 2;
        if xml::attr(attrs, "table:protection-key").is_some() {
            return Err("Cannot replace existing structure protection.".into());
        }
        let mut replacement = String::new();
        start_tag(name, attrs, &|key| key == "table:structure-protected", &mut replacement);
        if wb.structure_protected { attr("table:structure-protected", "true", &mut replacement); }
        replacement.push('>');
        content.replace_range(start..end, &replacement);
        return Ok(content);
    }
    Err("Missing spreadsheet body for structure protection.".into())
}

pub fn save_patched(wb: &mut Workbook, original: &Original) -> Result<Vec<u8>, String> {
    save_patched_as(wb, original, false)
}

// A dedicated export leaves the normal Save path and its source package
// unchanged. Only the top-level OpenOffice version streams are omitted.
pub(crate) fn history_member(path: &str) -> Result<bool, String> {
    if matches!(path, "VersionList.xml" | "Versions/") {
        return Ok(true);
    }
    if let Some(id) = path.strip_prefix("Versions/Version") {
        if id.parse::<u32>().is_ok_and(|n| n > 0 && n.to_string() == id) {
            return Ok(true);
        }
    }
    let canonical = path.trim_start_matches("./").trim_start_matches('/');
    if canonical.eq_ignore_ascii_case("VersionList.xml")
        || canonical.split(['/', '\\']).next().is_some_and(|n| n.eq_ignore_ascii_case("Versions")) {
        return Err("The version directory contains an unrecognised item. No copy was made.".into());
    }
    Ok(false)
}

pub(crate) fn manifest_without_history(source: &str) -> Result<String, String> {
    filter_history_manifest(source, None)
}

pub(crate) fn filter_history_manifest(source: &str, omit: Option<&str>) -> Result<String, String> {
    let source = source.strip_prefix('\u{feff}').unwrap_or(source);
    let mut reader = Reader::new(source);
    let mut kept = String::with_capacity(source.len());
    let mut position = 0;
    let mut root = false;
    let mut closed = false;
    let mut seen = std::collections::HashSet::new();
    while let Some(event) = reader.next()? {
        if let Ev::End { name: "manifest:manifest" } = event {
            closed = true;
            continue;
        }
        let Ev::Start { name, attrs, empty } = event else { continue };
        if closed { return Err("Unexpected data after the package manifest.".into()); }
        if !root {
            if name != "manifest:manifest" || empty {
                return Err("The package manifest is not supported for this export.".into());
            }
            root = true;
            continue;
        }
        if name.rsplit(':').next() != Some("file-entry") { continue; }
        let path = xml::attr(attrs, "manifest:full-path")
            .ok_or("An entry in the package manifest has no supported path.")?;
        if !history_member(&path)? || omit.is_some_and(|target| target != path.as_ref()) { continue; }
        if !seen.insert(path.into_owned()) {
            return Err("A version appears twice in the package manifest.".into());
        }
        // Use the tag's own offset. The XML reader skips comments and instructions.
        let start = name.as_ptr() as usize - source.as_ptr() as usize - 1;
        kept.push_str(&source[position..start]);
        if !empty {
            loop {
                match reader.next()? {
                    Some(Ev::Text(text)) if text.trim().is_empty() => continue,
                    Some(Ev::End { name: end }) if end == name => break,
                    _ => return Err("Unexpected data in a version manifest entry.".into()),
                }
            }
        }
        position = reader.pos();
    }
    if !root || !closed { return Err("The package manifest is incomplete.".into()); }
    kept.push_str(&source[position..]);
    Ok(kept)
}

pub(crate) fn save_current_only(wb: &mut Workbook, original: &Original) -> Result<Vec<u8>, String> {
    save_package(wb, original, false, true)
}

pub fn save_patched_as(wb: &mut Workbook, original: &Original, template: bool) -> Result<Vec<u8>, String> {
    save_package(wb, original, template, false)
}

fn check_pending_values(wb:&Workbook)->Result<(),String>{
    wb.check_review_references()?;
    // A pending record stores the previous value. Its current value is the
    // sheet cell itself. Replacing it without a linked record rewrites history.
    for edit in wb.tracked_edits.iter().filter(|e| wb.reviewable(e)) {
        if wb.sheets.get(edit.sheet as usize).is_none()
            || wb.line_ops().iter().any(|op| op.sheet == edit.sheet)
            || wb.input_text(edit.sheet, edit.row, edit.col) != edit.original
        {
            return Err("A later edit affects a pending tracked change. Open Review → Changes to record the next value, or undo the later edit and resolve the pending change first. Your edits remain open.".into());
        }
    }
    Ok(())
}

fn save_package(wb: &mut Workbook, original: &Original, template: bool, omit_history: bool) -> Result<Vec<u8>, String> {
    let moved = wb.structure_changed();
    if moved && wb.unreadable_formulas() > 0 {
        // Their references cannot be updated, so the saved file would calculate wrongly.
        return Err(format!(
            "Rows or columns have been inserted or deleted, and this file has {} formulas this build cannot \
             read and so cannot update to match. Undo those steps to save.",
            wb.unreadable_formulas()
        ));
    }
    let pkg = zip::Zip::open(&original.package).map_err(|e| format!("The original file can no longer be read: {}.", e))?;
    if omit_history {
        if !pkg.names().any(|n| n == "META-INF/manifest.xml") {
            return Err("The package manifest is missing. No copy was made.".into());
        }
        if pkg.names().any(|n| n.starts_with("META-INF/") && n.ends_with("signatures.xml")) {
            return Err("This export does not support signed spreadsheets.".into());
        }
    }
    let content = pkg.read("content.xml", MAX_XML)?.ok_or("The original file has no content.xml.")?;
    let xml = std::str::from_utf8(&content).map_err(|_| "The original content is not valid UTF-8.")?;
    let xml = xml.strip_prefix('\u{feff}').unwrap_or(xml);
    let styles = pkg.read("styles.xml", MAX_XML)?.unwrap_or_default();
    let styles = std::str::from_utf8(&styles).unwrap_or("");
    // Supported volatile formulas may differ from the input cache. Save the current results.
    let excluded = result_exclusions(wb, false);
    // Addresses held outside formulas (charts, named and print ranges) follow moved cells.
    let titles = rename_sheet_parts(xml,wb,false,false)?;
    let xml = if moved || !wb.cell_shifts.is_empty() || !wb.range_cuts.is_empty() { rewrite_addresses(&titles, wb, false) } else { titles };
    let content = patch_content(&xml, styles, wb, &excluded, original.sheets)?;
    let content = patch_structure_protection(content, wb)?;
    let content = patch_matching(content, wb)?;
    let content = patch_calculation_settings(content, wb)?;
    let content = save_review(content,wb)?;
    let content = patch_names(content, wb)?;
    let content = apply_widths(content, wb)?;
    let content = apply_row_layout(content, styles, wb)?;
    let content = apply_print_titles(content,wb)?;
    let content = apply_page_breaks(content,styles,wb)?;
    let content = apply_pivot_targets(content, wb)?;
    let content = apply_created_pivots(content, wb)?;
    let content = save_measure_fields(content,wb)?;
    let content = save_page_fields(content,wb)?;
    let content = save_pivot_filters(content,wb)?;
    let content = save_pivot_members(content,wb)?;
    let content = save_pivot_sources(content,wb)?;
    let content = save_pivot_names(content,wb)?;
    let charts = inserted_charts(wb)?;
    let content = apply_filter_definitions(content, wb)?;
    let content = apply_subtotal_settings(content, wb)?;
    let content = apply_filter_output_settings(content, wb)?;
    let content = update_chart_notifications(content, wb, original)?;
    let content = apply_page_drawings(content,styles,wb,&charts)?;
    let content = place_frames(content,wb)?;
    let content = apply_picture_tones(content,styles,wb)?;
    let named = named_formats(wb);
    if !named.is_empty() && !styles.contains("</office:styles>") && !styles.contains("<office:styles/>") {
        return Err("This file lacks a writable named style section for conditional formatting.".into());
    }
    let new_view = if (!wb.pane_edits.is_empty() || wb.display_edit.is_some() || !wb.automatic_calculation) && !pkg.names().any(|n| n=="settings.xml") {
        frozen_view_settings(wb)
    } else { None };
    if new_view.is_some() && !pkg.names().any(|name| name=="META-INF/manifest.xml") {
        return Err("No manifest for adding the saved view.".into());
    }
    let new_meta = (wb.openoffice_417 || wb.description_changed) && !pkg.names().any(|n| n == "meta.xml");
    if new_meta && !pkg.names().any(|n|n=="META-INF/manifest.xml") {
        return Err("A package manifest is needed to add document properties.".into());
    }
    let pages = if wb.sheets.iter().any(|s| s.layout_edit.is_some() || s.page_bands.is_some()) {
        if styles.is_empty() {return Err("No styles.xml for worksheet page settings.".into());}
        Some(page_definitions(styles,wb)?)
    } else {None};
    let content = apply_tab_styles(content,styles,wb,false)?;
    let content = insert_local_databases(content,wb)?;
    let content = insert_captures(content,wb)?;
    let mut patched = Some(content.into_bytes());
    if (!charts.is_empty() || !wb.pictures.is_empty()) && !pkg.names().any(|name| name == "META-INF/manifest.xml") {
        return Err("The workbook has no manifest for new embedded charts.".into());
    }

    let converting = template || pkg.read("mimetype", 1024)?.is_some_and(|bytes| bytes.trim_ascii() == TEMPLATE_MIME.as_bytes());
    if converting && !pkg.names().any(|name| name=="META-INF/manifest.xml") {
        return Err("The spreadsheet has no manifest for template conversion.".into());
    }
    let media_type = if template { TEMPLATE_MIME } else { MIME };
    let mut entries: Vec<(String, Vec<u8>, bool)> = Vec::new();
    if converting {
        entries.push(("mimetype".into(), media_type.as_bytes().to_vec(), true));
    }
    for name in pkg.names() {
        if converting && name == "mimetype" { continue; }
        if omit_history && history_member(name)? { continue; }
        let data = match name {
            path if wb.raster_edits.contains_key(path)=>wb.raster_edits[path].to_vec(),
            "meta.xml" => {
                let bytes=saved_metadata(pkg.read(name,MAX_XML)?.unwrap_or_default(),wb.openoffice_417)?;
                if wb.description_changed {
                    let raw=std::str::from_utf8(&bytes).map_err(|_|"Non-UTF-8 document properties.")?;
                    document_description(raw,wb.description.as_ref())?.1.into_bytes()
                } else {bytes}
            }
            "settings.xml" if wb.display_edit.is_some() || wb.automatic_calculation != wb.loaded_automatic || !wb.pane_edits.is_empty() || !wb.original_titles.is_empty() => {
                let bytes = pkg.read(name, MAX_XML)?.unwrap_or_default();
                let xml = std::str::from_utf8(&bytes).map_err(|_| "The saved view is not UTF-8.")?;
                let xml=rename_sheet_parts(xml,wb,true,false)?;
                let mut settings = if wb.pane_edits.is_empty() { xml.into_owned() }
                    else { patch_pane_settings(&xml, wb)? };
                if wb.display_edit.is_some() || wb.automatic_calculation != wb.loaded_automatic {
                    settings = save_display_settings(&settings, wb.display_edit.unwrap_or(wb.display_options), wb.automatic_calculation)?;
                    if wb.grid_color != wb.loaded_grid_color {
                        settings = write_grid_color(&settings,wb.grid_color)?;
                    }
                    if wb.sheet_tabs != wb.loaded_sheet_tabs {
                        settings=write_view_item(&settings,"HasSheetTabs","boolean",Some(wb.sheet_tabs.to_string()))?;
                    }
                }
                settings.into_bytes()
            }
            "styles.xml" if !named.is_empty() || !wb.original_titles.is_empty() || pages.is_some() => {
                let titles=rename_sheet_parts(styles,wb,false,false)?;
                let mut styles=keep_other_styles(&titles,wb)?;
                if let Some(defs) = &pages {add_page_sections(styles.to_mut(),defs)?;}
                if styles.contains("</office:styles>") {
                    styles.replacen("</office:styles>", &format!("{named}</office:styles>"), 1).into_bytes()
                } else {
                    styles.replacen("<office:styles/>", &format!("<office:styles>{named}</office:styles>"), 1).into_bytes()
                }
            }
            "content.xml" => patched.take().unwrap_or_default(),
            "META-INF/manifest.xml" if omit_history || converting || !charts.is_empty() || !wb.pictures.is_empty() || new_view.is_some() || new_meta => {
                let bytes = pkg.read(name, MAX_XML)?.unwrap_or_default();
                let manifest = std::str::from_utf8(&bytes).map_err(|_| "The manifest is not valid UTF-8.")?;
                let mut xml = add_chart_manifest(manifest, &charts)?;
                if omit_history { xml = manifest_without_history(&xml)?; }
                if converting { set_root_media_type(&mut xml, media_type)?; }
                add_picture_manifest(&mut xml,wb)?;
                if new_meta && !xml.contains("meta.xml") {
                    let end = xml.rfind("</manifest:manifest>").ok_or("The manifest is incomplete.")?;
                    xml.insert_str(end,r#"<manifest:file-entry manifest:full-path="meta.xml" manifest:media-type="text/xml"/>"#);
                }
                if new_view.is_some() && !xml.contains("settings.xml") {
                    let end = xml.rfind("</manifest:manifest>").ok_or("The manifest is incomplete.")?;
                    xml.insert_str(end,r#"<manifest:file-entry manifest:full-path="settings.xml" manifest:media-type="text/xml"/>"#);
                }
                xml.into_bytes()
            }
            // Embedded charts keep the addresses of their data in their own content.
            _ if name.ends_with("/content.xml") && (moved || !wb.cell_shifts.is_empty() || !wb.range_cuts.is_empty() || !wb.original_titles.is_empty() || wb.chart_changes.contains_key(name)) => {
                let data = chart_after_line_changes(wb, pkg.read(name, MAX_XML)?.unwrap_or_default());
                if let Some(change) = wb.chart_changes.get(name) {
                    apply_chart_changes(data, change, wb)?
                } else {
                    data
                }
            }
            _ => pkg.read(name, MAX_XML)?.unwrap_or_default(),
        };
        let entry = (name.to_string(), data, name == "mimetype");
        if name == "mimetype" {
            entries.insert(0, entry);
        } else {
            entries.push(entry);
        }
    }
    let mut refs: Vec<(&str, &[u8], bool)> = entries.iter().map(|e| (e.0.as_str(), e.1.as_slice(), e.2)).collect();
    let added_meta = new_meta.then(|| new_metadata(wb.openoffice_417,wb.description.as_ref()));
    if let Some(meta) = &added_meta { refs.push(("meta.xml", meta.as_bytes(), false)); }
    if let Some(view) = &new_view { refs.push(("settings.xml", view.as_bytes(), false)); }
    refs.extend(wb.pictures.values().map(|p|(p.path.as_str(),p.bytes.as_ref(),false)));
    refs.extend(charts.iter().map(|chart| (chart.path.as_str(), chart.content.as_bytes(), false)));
    Ok(zip::write(&refs))
}

#[cfg(test)]
mod grid_color_tests {
    use super::*;

    #[test]
    fn tabs_and_grid_are_a_single_view_edit() {
        let mut wb=Workbook::new();
        wb.set_view_options(true, false,Some(0x285e82),false);
        let loaded=load(&try_save(&wb).unwrap()).unwrap();
        assert!(!loaded.wb.sheet_tabs);
        assert_eq!(loaded.wb.grid_color,Some(0x285e82));
        wb.undo().unwrap();
        assert!(wb.sheet_tabs && wb.grid_color.is_none());
        wb.redo().unwrap();
        assert!(!wb.sheet_tabs);
    }

    #[test]
    fn grid_and_visibility_undo_together() {
        let mut wb=Workbook::new();
        wb.set_grid_options(false,false,Some(0x285e82));
        wb.undo().unwrap();
        assert_eq!(wb.grid_color,None);
        assert_eq!(wb.display_edit,None);
        wb.redo().unwrap();
        let saved=try_save(&wb).unwrap();
        let loaded=load(&saved).unwrap();
        assert_eq!(loaded.wb.grid_color,Some(0x285e82));
        assert_eq!(loaded.wb.display_options,(false,false));
    }

    #[test]
    fn update_duplicate_grid_settings_without_touching_other_sections() {
        let view="<config:config-item config:name='GridColor' config:type='long'>12</config:config-item>";
        let source=format!("<doc><config:config-item-set config:name='ooo:view-settings'>{view}</config:config-item-set><config:config-item-set config:name='ooo:configuration-settings'>{view}</config:config-item-set><config:config-item-set config:name='other'>{view}</config:config-item-set></doc>");
        let changed=write_grid_color(&source,Some(1)).unwrap();
        assert_eq!(changed.matches(">1<").count(),2);
        assert_eq!(changed.matches(">12<").count(),1);
        assert_eq!(display_settings(&changed).unwrap().grid_color,Some(1));
        assert_eq!(write_grid_color(&source,None).unwrap().matches("GridColor").count(),1);
    }
}

#[cfg(test)]
mod current_copy_tests {
    use super::*;

    #[test]
    fn history_is_limited_to_top_level_version_streams() {
        for name in ["Versions/", "Versions/Version1", "VersionList.xml", "Versions/Version1234"] {
            assert_eq!(history_member(name), Ok(true));
        }
        for name in ["Pictures/Versions.png", "Object 1/VersionList.xml", "content.xml"] {
            assert_eq!(history_member(name), Ok(false));
        }
        for name in ["Versions/notes", "Versions/Version0", "Versions/Version-1", "./VersionList.xml", "versions/Version1"] {
            assert!(history_member(name).is_err());
        }
    }

    #[test]
    fn history_manifest_keeps_unrelated_content() {
        let prefix = "<manifest:manifest><!--keep-->";
        let suffix = "<manifest:file-entry manifest:full-path='content.xml'/></manifest:manifest>";
        let versions = "<manifest:file-entry manifest:full-path='VersionList.xml'/><manifest:file-entry manifest:full-path='Versions/Version1'> </manifest:file-entry>";
        assert_eq!(manifest_without_history(&format!("{prefix}{versions}{suffix}")).unwrap(), format!("{prefix}{suffix}"));
        assert!(manifest_without_history(&format!("{prefix}{versions}{versions}{suffix}")).is_err());
        assert!(manifest_without_history(&format!("{prefix}{versions}")).is_err());
        assert!(manifest_without_history("<manifest:manifest><manifest:file-entry/></manifest:manifest>").is_err());
    }
}

#[cfg(test)]
mod link_tests {
    use super::*;
    #[test]
    fn local_sheet_links_accept_native_range_names() {
        let mut wb=Workbook::new();
        assert_eq!(linked_source(&wb,"Sheet1.A1:D1").unwrap().c2,3);
        wb.rename_sheet(0,"Order history").unwrap();
        assert_eq!(linked_source(&wb,"'Order history'.A1:D1").unwrap().c2,3);
        assert!(linked_source(&wb,"Missing.A1:D1").is_err());
    }
}

#[cfg(test)]
mod measure_subtotal_tests {
    use super::{measure_subtotal_xml,subtotal_methods};
    fn auto_measure_subtotal(field:&str,enabled:bool)->Result<String,String>{
        measure_subtotal_xml(field,if enabled { &["auto"] } else { &[] })
    }

    #[test]
    fn subtotal_methods_reject_malformed_or_conflicting_choices() {
        for invalid in ["sum,sum","auto,average","min,auto","average,","<tag>","unknown"] {
            assert!(subtotal_methods(invalid).is_err());
        }
        for (flag,want) in [("0",vec![]),("1",vec!["auto"]),("sum,average",vec!["sum","average"])] {
            assert_eq!(subtotal_methods(flag).unwrap(),want);
        }
        let field=r#"<table:data-pilot-field table:orientation="row"><table:data-pilot-level><table:data-pilot-sort-info table:sort-mode="name"/></table:data-pilot-level></table:data-pilot-field>"#;
        let methods=subtotal_methods("average,min,max").unwrap();
        let xml=measure_subtotal_xml(field,&methods).unwrap();
        assert!(xml.find("average").unwrap()<xml.find("min").unwrap());
        assert_eq!(xml.matches("table:data-pilot-subtotal ").count(),3);
        assert_eq!(measure_subtotal_xml(&xml,&[]).unwrap(),field);
    }

    #[test]
    fn changing_the_outer_subtotal_retains_manual_members_and_sorting() {
        let input=r#"<table:data-pilot-field table:orientation="row"><table:data-pilot-level><table:data-pilot-members/><table:data-pilot-sort-info table:order="descending"/></table:data-pilot-level></table:data-pilot-field>"#;
        let on=auto_measure_subtotal(input,true).unwrap();
        assert_eq!(on.matches("table:function=\"auto\"").count(),1);
        assert_eq!(auto_measure_subtotal(&on,true).unwrap(),on);
        assert_eq!(auto_measure_subtotal(&on,false).unwrap(),input);
        for xml in ["<table:data-pilot-field/>","<table:data-pilot-field><table:data-pilot-level/></table:data-pilot-field>"] {
            let expanded=auto_measure_subtotal(xml,true).unwrap();
            assert!(expanded.contains("table:data-pilot-subtotal "));
            assert!(expanded.ends_with("</table:data-pilot-level></table:data-pilot-field>"));
        }
    }
}

#[cfg(test)]
mod repeated_picture_tests {
    use super::{shifted_drawings,Workbook};
    use crate::workbook::cell_key;

    #[test]
    fn repeated_cell_has_one_picture_at_the_last_row_and_first_column() {
        let xml=r#"<table:table><table:table-row table:number-rows-repeated="3"><table:table-cell/><table:table-cell table:number-columns-repeated="4"><text:p>Text</text:p><draw:frame><draw:image xlink:href="Pictures/p.png"/></draw:frame></table:table-cell></table:table-row></table:table>"#;
        let (remaining,pictures)=shifted_drawings(xml,&Workbook::new(),&mut Default::default()).unwrap();
        assert_eq!(pictures.len(),1);
        assert!(pictures[&cell_key(0,2,1)].contains("Pictures/p.png"));
        assert!(!remaining.contains("draw:frame"));
        assert!(remaining.contains("<text:p>Text</text:p>"));
    }
}

#[cfg(test)]
mod pivot_measure_sort_tests {
    use super::save_measure_sort;
    #[test]
    fn replace_only_the_data_sort_and_escape_measure_names() {
        let field=r#"<table:data-pilot-field table:orientation="row"><table:data-pilot-level><table:data-pilot-subtotals/></table:data-pilot-level></table:data-pilot-field>"#;
        let sorted=save_measure_sort(field,Some("A&B"),true).unwrap();
        assert!(sorted.contains("A&amp;B") && sorted.contains("descending"));
        let swapped=save_measure_sort(&sorted,Some("Qty"),false).unwrap();
        assert!(!swapped.contains("A&amp;B") && swapped.contains("ascending"));
        assert_eq!(save_measure_sort(&swapped,None,false).unwrap(),field);
        let original=r#"<table:data-pilot-field><table:data-pilot-level><table:data-pilot-sort-info table:sort-mode="name"/></table:data-pilot-level></table:data-pilot-field>"#;
        assert_eq!(save_measure_sort(original,None,false).unwrap(),original);
    }
}

#[cfg(test)]
mod chart_template_tests {
    use super::movable_template;

    #[test]
    fn a_repeated_chart_and_its_preview_have_one_local_anchor() {
        let frame=r#"<draw:frame><draw:object xlink:href="./Object%201" draw:notify-on-update-of-ranges="Sheet1.A1:A4"/><draw:image xlink:href="ObjectReplacements/Object 1"/></draw:frame>"#;
        assert!(movable_template(frame).unwrap());
        assert!(!movable_template(&frame.replace("./Object%201","https://example.invalid/object")).unwrap());
        assert!(!movable_template(&frame.replace("draw:object ","draw:object-ole ")).unwrap());
        assert!(!movable_template(&frame.replace("draw:notify-on-update-of-ranges","draw:name")).unwrap());
    }
}

#[cfg(test)]
mod chart_outline_tests {
    use super::{point_style_body,point_style_key};
    #[test]
    fn point_outlines_keep_the_label_and_unrelated_graphic_settings() {
        let run=r#"<chart:data-point chart:repeated="2"/><chart:data-point chart:style-name="p"/>"#;
        assert_eq!(point_style_key(run,1).unwrap(),None);
        let name=point_style_key(run,2).unwrap();
        let source=r#"<style:style style:name="p"><style:chart-properties chart:data-label-number="value"/><style:graphic-properties draw:opacity="80%" svg:stroke-width="1mm"/></style:style>"#;
        let xml=point_style_body(source,name.as_deref(),"#102030",Some(&("#123456".into(),85))).unwrap();
        assert!(xml.contains("data-label-number=\"value\"") && xml.contains("opacity=\"80%\""));
        assert_eq!(xml.matches("stroke-width").count(),1);
        assert!(xml.contains("stroke-width=\"0.85mm\"") && xml.contains("stroke-color=\"#123456\""));
    }
}

#[cfg(test)]
mod point_label_tests {
    use super::point_label_properties;
    #[test]
    fn value_category_and_inheritance_are_independent_of_point_graphics() {
        let old=r#"<style:chart-properties chart:data-label-text="true" chart:solid-type="cuboid"/><style:graphic-properties svg:stroke-width="1mm"/>"#;
        let value=point_label_properties(old,1).unwrap();
        assert!(value.contains("data-label-number=\"value\"") && value.contains("data-label-text=\"false\""));
        let inherited=point_label_properties(&value,4).unwrap();
        assert!(!inherited.contains("chart:data-label-"));
        assert!(inherited.contains("cuboid") && inherited.contains("1mm"));
    }
}

#[cfg(test)]
mod elapsed_tests {
    use super::{duration,parse_duration};
    #[test]
    fn retain_negative_elapsed_time_and_fractional_seconds() {
        assert_eq!(duration(-1.25),"-PT30H00M00S");
        assert_eq!(parse_duration("-PT30H00M00S"),Some(-1.25));
        for v in [-0.5/86400.0,0.0,0.125,1.5,-3.75] {
            assert_eq!(parse_duration(&duration(v)),Some(v));
        }
    }
}

#[cfg(test)]
mod numeric_page_tests {
    use super::{Area,Workbook,pivot_page_selection};
    #[test]
    fn page_choice_preserves_zero_and_distinguishes_a_missing_item() {
        let mut wb=Workbook::new();
        for (r,input) in ["Period","0","12.5","-3"].iter().enumerate() {
            wb.set_input(0,r as u32,0,input).unwrap();
        }
        let area=Area{sheet:0,r1:0,c1:0,r2:3,c2:0};
        for name in ["0","12.5","-3"] {
            let selected=pivot_page_selection(&wb,area,"Period",Some(name)).unwrap();
            assert_eq!(selected.selected.as_deref(),Some(name));
        }
        assert!(pivot_page_selection(&wb,area,"Period",Some("9")).is_err());
    }
}

#[cfg(test)]
mod subtotal_level_tests {
    use super::subtotal_levels;

    #[test]
    fn keep_level_boundaries_and_reject_conflicting_functions() {
        let levels = subtotal_levels("sum||max,average|auto").unwrap();
        assert_eq!(levels[0], ["sum"]);
        assert!(levels[1].is_empty());
        assert_eq!(levels[2], ["max", "average"]);
        assert_eq!(levels[3], ["auto"]);
        assert!(subtotal_levels("max|auto,sum").is_err());
        assert!(subtotal_levels("sum|sum,sum").is_err());
    }
}
