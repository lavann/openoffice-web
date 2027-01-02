// SpreadsheetML import. Build the local workbook model and save it as ODS.
use crate::eval::result_fmt;
use crate::formula::{self, Expr, MAX_COL, MAX_ROW};
use crate::ods::{self, Loaded};
use crate::value::{self, Fmt, Value};
use crate::workbook::{cell_key, Area, Cell, ImportedAlignment, ImportedAppearance, ImportedFont, ImportedNote, RowVisibility, ValidationAlert, ValidationListDisplay, ValidationRule, Workbook};
use std::rc::Rc;
use crate::xml::{self, Ev, Reader};
use crate::zip::Zip;
use std::borrow::Cow;
use std::collections::{BTreeMap, HashMap};

const MAX_CELLS: usize = 5_000_000;
const PIXELS_PER_POINT: f64 = 96.0 / 72.0;
const PIXELS_PER_HUNDREDTH_MM: f64 = 96.0 / 2540.0;

struct SheetStyles {
    unsupported_permissions:bool,
    cell_formats: Vec<Fmt>,
    appearances: Vec<Option<ImportedAppearance>>,
    digit_width: f64,
}

pub(crate) fn normal_digit_width(name: &str, point_size: f64) -> f64 {
    // SpreadsheetML expresses a column's width in the Normal font's maximum digit widths.
    // These physical widths match the common default fonts on the OpenOffice reference platform.
    let base = if name.eq_ignore_ascii_case("Arial") || name.eq_ignore_ascii_case("Liberation Sans") {
        216.0
    } else {
        197.0
    };
    base * (point_size / 11.0) * PIXELS_PER_HUNDREDTH_MM
}

fn rgb_colour(attrs: &str) -> Option<String> {
    let value = xml::attr(attrs, "rgb")?;
    let rgb = match value.len() {
        6 => value.as_ref(),
        8 if value.get(..2).is_some_and(|alpha| alpha.eq_ignore_ascii_case("ff")) => value.get(2..)?,
        _ => return None,
    };
    rgb.bytes().all(|byte| byte.is_ascii_hexdigit()).then(|| format!("#{}", rgb.to_ascii_lowercase()))
}

fn enabled(attrs: &str, name: &str) -> bool {
    !matches!(xml::attr(attrs, name).as_deref(), Some("0" | "false"))
}

fn font_properties(reader: &mut Reader<'_>, empty: bool) -> Result<ImportedFont, String> {
    let mut font = ImportedFont { name: String::new(), points: 11.0, bold: false, italic: false, foreground: None,underline:0,strike:false };
    if !empty {
        loop {
            match reader.next()? {
                Some(Ev::Start { name: element, attrs, empty }) => {
                    match tag(element) {
                        "name" => font.name = xml::attr(attrs, "val").unwrap_or_default().into_owned(),
                        "sz" => {
                            font.points = dimension(attrs, "val").filter(|size| (1.0..=409.0).contains(size))
                                .unwrap_or(font.points);
                        }
                        "b" => font.bold = enabled(attrs, "val"),
                        "i" => font.italic = enabled(attrs, "val"),
                        "strike" => font.strike=enabled(attrs,"val"),
                        "u" => font.underline=match xml::attr(attrs,"val").as_deref(){
                            None|Some("single")=>1,
                            Some("double")=>2,
                            _=>0,
                        },
                        "color" => font.foreground = rgb_colour(attrs),
                        _ => {}
                    }
                    if !empty { reader.skip()?; }
                }
                Some(Ev::End { name }) if tag(name) == "font" => break,
                None => return Err("An Excel font is incomplete.".into()),
                _ => {}
            }
        }
    }
    Ok(font)
}

fn fill_colour(reader: &mut Reader<'_>, empty: bool) -> Result<Option<String>, String> {
    let mut solid = false;
    let mut colour = None;
    if !empty {
        loop {
            match reader.next()? {
                Some(Ev::Start { name, attrs, .. }) if tag(name) == "patternFill" =>
                    solid = xml::attr(attrs, "patternType").as_deref() == Some("solid"),
                Some(Ev::Start { name, attrs, .. }) if tag(name) == "fgColor" && solid =>
                    colour = rgb_colour(attrs),
                Some(Ev::End { name }) if tag(name) == "patternFill" => solid = false,
                Some(Ev::End { name }) if tag(name) == "fill" => break,
                None => return Err("An Excel fill is incomplete.".into()),
                _ => {}
            }
        }
    }
    Ok(colour)
}

struct Part {
    kind: String,
    path: String,
}

fn tag(name: &str) -> &str {
    name.rsplit(':').next().unwrap_or(name)
}

fn part_text(package: &Zip<'_>, path: &str) -> Result<String, String> {
    let bytes = package.read(path, ods::MAX_XML)?
        .ok_or_else(|| format!("The Excel package is missing {}.", path))?;
    String::from_utf8(bytes).map_err(|_| format!("Invalid XML text in {}.", path))
}

fn internal_path(folder: &str, target: &str) -> Option<String> {
    if target.contains([':', '\\', '\0', '#', '?']) {
        return None;
    }
    let mut components: Vec<_> = if target.starts_with('/') || folder.is_empty() {
        Vec::new()
    } else {
        folder.split('/').collect()
    };
    for component in target.trim_start_matches('/').split('/') {
        match component {
            "" => return None,
            "." => {}
            ".." => { components.pop()?; }
            value => components.push(value),
        }
    }
    (!components.is_empty()).then(|| components.join("/"))
}

fn relationships(package: &Zip<'_>, path: &str, folder: &str, only_kind: Option<&str>)
    -> Result<HashMap<String, Part>, String>
{
    let text = part_text(package, path)?;
    let mut reader = Reader::new(&text);
    let mut parts = HashMap::new();
    while let Some(event) = reader.next()? {
        let Ev::Start { name, attrs, .. } = event else { continue };
        if tag(name) != "Relationship" || xml::attr(attrs, "TargetMode").as_deref() == Some("External") {
            continue;
        }
        let (Some(id), Some(kind), Some(target)) = (
            xml::attr(attrs, "Id"), xml::attr(attrs, "Type"), xml::attr(attrs, "Target"),
        ) else { continue };
        let kind = kind.rsplit('/').next().unwrap_or(&kind);
        if only_kind.is_some_and(|only| kind != only) {
            continue;
        }
        let path = internal_path(folder, &target).ok_or("An Excel package relationship leaves the workbook.")?;
        if parts.insert(id.into_owned(), Part { kind: kind.to_owned(), path }).is_some() {
            return Err("An Excel package relationship is duplicated.".into());
        }
    }
    Ok(parts)
}

fn read_text(reader: &mut Reader<'_>, empty: bool) -> Result<String, String> {
    let mut text = String::new();
    if empty {
        return Ok(text);
    }
    loop {
        match reader.next()? {
            Some(Ev::Text(value)) => text.push_str(&xml::unescape(value)),
            Some(Ev::CData(value)) => text.push_str(value),
            Some(Ev::End { .. }) => break,
            Some(Ev::Start { empty: false, .. }) => reader.skip()?,
            Some(Ev::Start { .. }) => {}
            None => return Err("Excel text has an incomplete element.".into()),
        }
    }
    Ok(text)
}

fn string_runs(reader: &mut Reader<'_>, empty: bool) -> Result<String, String> {
    let mut text = String::new();
    let mut depth = usize::from(!empty);
    while depth != 0 {
        match reader.next()? {
            Some(Ev::Start { name, empty, .. }) if tag(name) == "t" => text.push_str(&read_text(reader, empty)?),
            Some(Ev::Start { name, empty: false, .. }) if tag(name) == "rPh" => reader.skip()?,
            Some(Ev::Start { empty: false, .. }) => depth += 1,
            Some(Ev::End { .. }) => depth -= 1,
            None => return Err("An Excel string has an incomplete element.".into()),
            _ => {}
        }
    }
    Ok(text)
}

fn read_notes(package: &Zip<'_>, worksheet: &str, wb: &mut Workbook, sheet: u16) -> Result<(), String> {
    let (folder, file) = worksheet.rsplit_once('/').unwrap_or(("", worksheet));
    let relationship_path = if folder.is_empty() { format!("_rels/{file}.rels") }
        else { format!("{folder}/_rels/{file}.rels") };
    if !package.names().any(|name| name == relationship_path) {
        return Ok(());
    }
    let parts = relationships(package, &relationship_path, folder, Some("comments"))?;
    let mut comments = parts.values().filter(|part| part.kind == "comments");
    let Some(part) = comments.next() else { return Ok(()); };
    if comments.next().is_some() {
        return Err("An Excel sheet has more than one notes part.".into());
    }
    let text = part_text(package, &part.path)?;
    let mut reader = Reader::new(&text);
    let mut authors = Vec::new();
    while let Some(event) = reader.next()? {
        let Ev::Start { name, attrs, empty } = event else { continue };
        match tag(name) {
            "author" => authors.push(read_text(&mut reader, empty)?),
            "comment" => {
                let reference = xml::attr(attrs, "ref").ok_or("An Excel note has no cell address.")?;
                let (row, column) = position(&reference).ok_or("An Excel note has an invalid cell address.")?;
                if row >= MAX_ROW || column >= MAX_COL {
                    return Err("An Excel note is outside Calc's supported worksheet area.".into());
                }
                let author = integer(attrs, "authorId").and_then(|index| authors.get(index as usize))
                    .cloned().unwrap_or_default();
                let text = string_runs(&mut reader, empty)?;
                let key = cell_key(sheet, row, column);
                if wb.imported_notes.insert(key, ImportedNote { text, author }).is_some() {
                    return Err("An Excel cell has more than one note.".into());
                }
            }
            _ => {}
        }
    }
    Ok(())
}

fn shared_strings(package: &Zip<'_>, parts: &HashMap<String, Part>) -> Result<Vec<String>, String> {
    let Some(part) = parts.values().find(|part| part.kind == "sharedStrings") else {
        return Ok(Vec::new());
    };
    let text = part_text(package, &part.path)?;
    let mut reader = Reader::new(&text);
    let mut strings = Vec::new();
    while let Some(event) = reader.next()? {
        if let Ev::Start { name, empty, .. } = event {
            if tag(name) == "si" {
                strings.push(string_runs(&mut reader, empty)?);
            }
        }
    }
    Ok(strings)
}

fn number_precision(code:&str)->Option<(u8,bool,bool,Option<char>)> {
    let mut currency=None;
    let mut code=code;
    for symbol in ['£','$','€','¥'] {
        if let Some(tail)=code.strip_prefix(&format!("\"{symbol}\"")).or_else(||code.strip_prefix(symbol)){
            currency=Some(symbol);
            code=tail;
            break;
        }
    }
    let percent=code.ends_with('%');
    if percent && currency.is_some(){return None;}
    let pattern=code.strip_suffix('%').unwrap_or(code);
    let (whole,places)=pattern.split_once('.').unwrap_or((pattern,""));
    if places.len()>20 || !places.bytes().all(|c|c==b'0') || pattern.ends_with('.') {return None;}
    match whole {
        "0"|"#,##0"=>Some((places.len() as u8,whole.contains(','),percent,currency)),
        _=>None,
    }
}

fn basic_format(code: &str) -> Fmt {
    let mut plain = String::new();
    let mut quoted = false;
    let mut chars = code.chars();
    while let Some(ch) = chars.next() {
        match ch {
            '"' => quoted = !quoted,
            '\\' | '_' | '*' if !quoted => { chars.next(); }
            '[' if !quoted => {
                let part: String = chars.by_ref().take_while(|&c| c != ']').collect();
                if matches!(part.to_ascii_lowercase().as_str(), "h" | "hh" | "m" | "mm" | "s" | "ss") {
                    plain.push('h');
                }
            }
            ch if !quoted => plain.push(ch.to_ascii_lowercase()),
            _ => {}
        }
    }
    let date = plain.contains(['y', 'd']);
    let time = plain.contains(['h', 's']);
    match (date, time) {
        (true, true) => Fmt::DateTime,
        (true, false) => Fmt::Date,
        (false, true) => Fmt::Time,
        (false, false) if plain.contains('%') => Fmt::Percent,
        _ => Fmt::General,
    }
}

fn cell_border(reader:&mut Reader<'_>,empty:bool)->Result<[Option<String>;4],String>{
    let mut sides:[Option<String>;4]=Default::default();
    if empty{return Ok(sides);}
    let mut edge=None;
    while let Some(event)=reader.next()? {
        match event {
            Ev::Start{name,attrs,empty}=>{
                if let Some(i)=["left","right","top","bottom"].iter().position(|side|*side==tag(name)){
                    let line=match xml::attr(attrs,"style").as_deref(){
                        Some("thin")=>Some("0.75pt solid"),
                        Some("medium")=>Some("1.5pt solid"),
                        Some("thick")=>Some("2.25pt solid"),
                        Some("double")=>Some("2.25pt double"),
                        _=>None,
                    };
                    if let Some(stroke)=line{sides[i]=Some(format!("{stroke} #000000"));}
                    edge=line.filter(|_|!empty).map(|stroke|(i,stroke));
                }else if tag(name)=="color" {
                    if let (Some((i,line)),Some(rgb))=(edge,rgb_colour(attrs)){
                        sides[i]=Some(format!("{line} {rgb}"));
                    }
                }
            }
            Ev::End{name} if tag(name)=="border"=>return Ok(sides),
            Ev::End{name} if matches!(tag(name),"left"|"right"|"top"|"bottom")=>edge=None,
            _=>{}
        }
    }
    Err("An Excel border is incomplete.".into())
}

fn cell_alignment(reader: &mut Reader<'_>, empty: bool) -> Result<Option<ImportedAlignment>, String> {
    if empty {
        return Ok(None);
    }
    let mut alignment = ImportedAlignment::default();
    loop {
        match reader.next()? {
            Some(Ev::Start { name, attrs, empty }) => {
                if tag(name) == "alignment" {
                    alignment.horizontal = match xml::attr(attrs, "horizontal").as_deref() {
                        Some("left") => Some("start"),
                        Some("center") => Some("center"),
                        Some("right") => Some("end"),
                        Some("justify") => Some("justify"),
                        _ => None,
                    };
                    alignment.vertical = match xml::attr(attrs, "vertical").as_deref() {
                        Some("top") => Some("top"),
                        Some("center") => Some("middle"),
                        Some("bottom") => Some("bottom"),
                        _ => None,
                    };
                    let flag = |name| match xml::attr(attrs, name).as_deref() {
                        Some("0" | "false") => Some(false),
                        Some("1" | "true") => Some(true),
                        _ => None,
                    };
                    alignment.wrap = flag("wrapText");
                    alignment.shrink = flag("shrinkToFit");
                    // Excel encodes downward rotation after 90, while ODS uses a full turn.
                    alignment.rotation = match integer(attrs, "textRotation") {
                        Some(degrees @ 0..=90) => Some(degrees as u16),
                        Some(degrees @ 91..=180) => Some((450 - degrees) as u16),
                        _ => None,
                    };
                }
                if !empty { reader.skip()?; }
            }
            Some(Ev::End { name }) if tag(name) == "xf" => break,
            None => return Err("An Excel cell format is incomplete.".into()),
            _ => {}
        }
    }
    Ok((alignment != ImportedAlignment::default()).then_some(alignment))
}

// Only an explicitly applied cell XF can grant an input exception.
// The normal XF, named styles and unsupported protection cannot do so.
fn input_formats(text:&str)->Result<Option<Vec<bool>>,String>{
    if !text.contains("protection"){return Ok(Some(Vec::new()));}
    let mut reader=Reader::new(text);
    let mut inputs=Vec::new();
    let mut in_cells=false;
    let mut applied=None;
    let mut protected_xf=false;
    let mut seen=false;
    while let Some(event)=reader.next()?{
        match event{
            Ev::Start{name,empty,..} if tag(name)=="cellXfs"=>{
                if seen{return Ok(None);}
                seen=true;
                in_cells=!empty;
            }
            Ev::End{name} if tag(name)=="cellXfs"=>{in_cells=false;applied=None;}
            Ev::Start{name,attrs,empty} if in_cells && tag(name)=="xf"=>{
                if applied.is_some(){return Ok(None);}
                inputs.push(false);
                protected_xf=false;
                if !empty{applied=Some(matches!(xml::attr(attrs,"applyProtection").as_deref(),Some("1"|"true")));}
            }
            Ev::End{name} if tag(name)=="xf"=>applied=None,
            Ev::Start{name,attrs,..} if tag(name)=="protection"=>{
                if applied.is_some() && protected_xf{return Ok(None);}
                protected_xf=true;
                let mut unlocked=false;
                let mut lock_seen=false;
                for (key,v) in xml::attrs(attrs){
                    if key=="locked"{
                        if lock_seen{return Ok(None);}
                        lock_seen=true;
                    }
                    match (key,v){
                        ("locked","0"|"false")=>unlocked=true,
                        ("locked","1"|"true")|("hidden","0"|"false")=>{},
                        _=>return Ok(None),
                    }
                }
                if unlocked{
                    if !in_cells || applied!=Some(true) || inputs.len()<=1{return Ok(None);}
                    *inputs.last_mut().unwrap()=true;
                }
                if applied.is_some(){applied=Some(false);}
            }
            _=>{}
        }
    }
    Ok(Some(inputs))
}

fn styles(package: &Zip<'_>, parts: &HashMap<String, Part>) -> Result<SheetStyles, String> {
    let Some(part) = parts.values().find(|part| part.kind == "styles") else {
        return Ok(SheetStyles { unsupported_permissions:false,cell_formats: Vec::new(), appearances: Vec::new(),
            digit_width: normal_digit_width("", 11.0) });
    };
    let text = part_text(package, &part.path)?;
    let mut reader = Reader::new(&text);
    let mut custom = HashMap::new();
    let mut cell_formats = Vec::new();
    let mut precision=HashMap::new();
    let mut style_ids = Vec::new();
    let mut fonts = Vec::new();
    let mut fills = Vec::new();
    let mut base_fonts = Vec::new();
    let mut borders=Vec::new();
    let mut inside_borders=false;
    let mut normal_style = 0;
    let mut inside_fonts = false;
    let mut inside_fills = false;
    let mut base_styles = false;
    let mut cell_styles = false;
    // A cell XF can contain both alignment and protection. The display
    // parser consumes each XF, so inspect permissions independently.
    let permissions=input_formats(&text)?;
    while let Some(event) = reader.next()? {
        match event {
            Ev::Start { name, attrs, empty } => match tag(name) {
                "numFmt" => {
                    if let (Some(id), Some(code)) = (integer(attrs, "numFmtId"), xml::attr(attrs, "formatCode")) {
                        custom.insert(id, basic_format(&code));
                        precision.insert(id,number_precision(&code));
                    }
                }
                "fonts" => inside_fonts = !empty,
                "font" if inside_fonts => fonts.push(font_properties(&mut reader, empty)?),
                "fills" => inside_fills = !empty,
                "fill" if inside_fills => fills.push(fill_colour(&mut reader, empty)?),
                "cellStyleXfs" => base_styles = !empty,
                "xf" if base_styles => base_fonts.push((integer(attrs, "fontId").unwrap_or(0),
                    integer(attrs, "fillId").unwrap_or(0))),
                "cellStyle" if integer(attrs, "builtinId") == Some(0)
                    || xml::attr(attrs, "name").is_some_and(|name| name.eq_ignore_ascii_case("Normal")) =>
                {
                    normal_style = integer(attrs, "xfId").unwrap_or(0);
                }
                "cellXfs" => cell_styles = !empty,
                "borders"=>inside_borders=!empty,
                "border" if inside_borders=>borders.push(cell_border(&mut reader,empty)?),
                "xf" if cell_styles => {
                    let id = integer(attrs, "numFmtId").unwrap_or(0);
                    let alignment = if enabled(attrs, "applyAlignment") {
                        cell_alignment(&mut reader, empty)?
                    } else {
                        if !empty { reader.skip()?; }
                        None
                    };
                    style_ids.push((
                        integer(attrs,"borderId").filter(|_|enabled(attrs,"applyBorder")),
                        precision.get(&id).copied().unwrap_or_else(||match id {
                            // Built-in 10 already uses the two-place ODS percentage style.
                            1..=4|9=>Some((if id%2==0 {2} else {0},matches!(id,3|4),id>=9,None)),
                            _=>None,
                        }),
                        integer(attrs, "fontId").filter(|_| enabled(attrs, "applyFont")),
                        integer(attrs, "fillId").filter(|_| enabled(attrs, "applyFill")),
                        alignment,
                    ));
                    cell_formats.push(custom.get(&id).copied().unwrap_or(match id {
                        5..=8 => Fmt::Currency,
                        9..=10 => Fmt::Percent,
                        14..=17 => Fmt::Date,
                        18..=21 | 45..=47 => Fmt::Time,
                        22 => Fmt::DateTime,
                        _ => Fmt::General,
                    }));
                }
                _ => {}
            },
            Ev::End { name } if tag(name) == "cellXfs" => cell_styles = false,
            Ev::End { name } if tag(name) == "borders"=>inside_borders=false,
            Ev::End { name } if tag(name) == "cellStyleXfs" => base_styles = false,
            Ev::End { name } if tag(name) == "fonts" => inside_fonts = false,
            Ev::End { name } if tag(name) == "fills" => inside_fills = false,
            _ => {}
        }
    }
    let (normal_font, normal_fill) = base_fonts.get(normal_style as usize).copied().unwrap_or_default();
    let digit_width = fonts.get(normal_font as usize).map_or_else(|| normal_digit_width("", 11.0),
        |font| normal_digit_width(&font.name, font.points));
    let unsupported_permissions=permissions.as_ref().is_none_or(|v|!v.is_empty() && v.len()!=style_ids.len());
    let inputs=permissions.unwrap_or_default();
    let appearances = style_ids.into_iter().zip(&cell_formats).enumerate().map(|(index,((border,precision,font, fill, alignment), &format))| {
        let unlocked=!unsupported_permissions && inputs.get(index)==Some(&true);
        let borders=border.and_then(|i|borders.get(i as usize)).cloned().unwrap_or_default();
        let font = font.filter(|&id| id != normal_font).and_then(|id| fonts.get(id as usize)).cloned();
        let background = fill.filter(|&id| id != normal_fill).and_then(|id| fills.get(id as usize)).cloned().flatten();
        (unlocked || borders.iter().any(Option::is_some) || precision.is_some() || font.is_some() || background.is_some() || alignment.is_some())
            .then_some(ImportedAppearance { unlocked,borders,precision,font, background, alignment, format })
    }).collect();
    Ok(SheetStyles { unsupported_permissions,cell_formats, appearances, digit_width })
}

fn integer(attrs: &str, name: &str) -> Option<u32> {
    xml::attr(attrs, name)?.parse().ok()
}

fn dimension(attrs: &str, name: &str) -> Option<f64> {
    xml::attr(attrs, name)?.parse().ok()
}

fn layout_pixels(value: f64, pixels_per_unit: f64) -> Option<u32> {
    let pixels = value * pixels_per_unit;
    (pixels > 0.0 && pixels <= 8192.0).then(|| pixels.round().max(1.0) as u32)
}

fn frozen_count(attrs: &str, name: &str, limit: u32) -> u32 {
    dimension(attrs, name)
        .filter(|count| *count >= 0.0 && *count < limit as f64 && count.fract() == 0.0)
        .map_or(0, |count| count as u32)
}

fn convert_formula(source: &str) -> String {
    let mut output = String::with_capacity(source.len());
    let mut quote = None;
    let mut array = false;
    let mut chars = source.chars().peekable();
    while let Some(ch) = chars.next() {
        if let Some(delimiter) = quote {
            output.push(ch);
            if ch == delimiter {
                if chars.peek() == Some(&delimiter) {
                    output.push(chars.next().unwrap());
                } else {
                    quote = None;
                }
            }
            continue;
        }
        output.push(match ch {
            '"' | '\'' => { quote = Some(ch); ch }
            '{' => { array = true; ch }
            '}' => { array = false; ch }
            '!' => '.',
            ',' => ';',
            ';' if array => '|',
            _ => ch,
        });
    }
    output
}

enum ExcelFormula {
    Expression(String),
    Shared(u32, String),
    Unsupported,
}

struct Pending {
    row: u32,
    column: u32,
    style: Fmt,
    formula: ExcelFormula,
    cached: Option<Value>,
}

fn position(reference: &str) -> Option<(u32, u32)> {
    let split = reference.find(|ch: char| ch.is_ascii_digit())?;
    let column = reference[..split].bytes().try_fold(0u32, |number, byte| {
        let byte = byte.to_ascii_uppercase();
        if !byte.is_ascii_uppercase() { return None; }
        number.checked_mul(26)?.checked_add((byte - b'A' + 1) as u32)
    })?.checked_sub(1)?;
    let row = reference[split..].parse::<u32>().ok()?.checked_sub(1)?;
    Some((row, column))
}

fn cached_cell(kind: &str, raw: &str, inline: String, strings: &[String], style: Fmt, null_date: i64)
    -> Result<(Option<Value>, Fmt), String>
{
    if raw.is_empty() && kind != "inlineStr" {
        return Ok((None, style));
    }
    let (value, style) = match kind {
        "s" => {
            let index = raw.trim().parse::<usize>().map_err(|_| "An Excel shared string index is invalid.")?;
            let value = strings.get(index).ok_or("An Excel shared string is missing.")?;
            (Value::Text(value.as_str().into()), Fmt::General)
        }
        "inlineStr" => (Value::Text(inline.into()), Fmt::General),
        "str" => (Value::Text(raw.into()), Fmt::General),
        "b" => {
            let value = match raw.trim() {
                "1" | "true" => true,
                "0" | "false" => false,
                _ => return Err("An Excel Boolean is invalid.".into()),
            };
            (Value::Bool(value), Fmt::Bool)
        }
        "e" => (Value::Err(value::err_from_string(raw).unwrap_or(value::err::NO_VALUE)), Fmt::General),
        "d" => value::parse_iso_date(raw, null_date).map(|(number, fmt)| (Value::Num(number), fmt))
            .ok_or("An Excel date is invalid.")?,
        _ => {
            let value = raw.trim().parse::<f64>().ok().filter(|n| n.is_finite()).ok_or("An Excel number is invalid.")?;
            (Value::Num(value), style)
        }
    };
    Ok((Some(value), style))
}

fn store_cached(wb: &mut Workbook, sheet: u16, row: u32, column: u32, value: Option<Value>, style: Fmt) {
    let cell = match value {
        Some(Value::Num(value)) => Cell::Num(value, style),
        Some(Value::Bool(value)) => Cell::Num(if value { 1.0 } else { 0.0 }, Fmt::Bool),
        Some(Value::Text(value)) => Cell::Text(value),
        Some(Value::Err(error)) => {
            wb.put_formula(sheet, row, column, Expr::Err(error), None, style, None);
            return;
        }
        _ => return,
    };
    wb.put_value(sheet, row, column, cell);
}

fn compile_formula(wb: &Workbook, source: &str) -> Option<Expr> {
    let expression = wb.compile(&convert_formula(source), false).ok()?;
    if expression.has_unsupported() {
        return None;
    }
    let mut unknown_name = false;
    expression.walk(&mut |term| {
        if let Expr::Name(name) = term {
            unknown_name |= wb.named(name).is_none();
        }
    });
    (!unknown_name).then_some(expression)
}

fn read_merge(sheet: u16, reference: &str) -> Result<Option<Area>, String> {
    let (first, last) = reference.split_once(':').unwrap_or((reference, reference));
    let (r1, c1) = position(first).ok_or("An Excel merge starts at an invalid cell.")?;
    let (r2, c2) = position(last).ok_or("An Excel merge ends at an invalid cell.")?;
    if r1 > r2 || c1 > c2 || r2 >= MAX_ROW || c2 >= MAX_COL {
        return Err("An Excel merge is outside Calc's supported worksheet area.".into());
    }
    Ok((r1 != r2 || c1 != c2).then_some(Area { sheet, r1, c1, r2, c2 }))
}

#[cfg(test)]
mod input_permission_tests{
    use super::input_formats;

    #[test]
    fn only_explicit_unambiguous_nondefault_inputs_can_be_unlocked(){
        let sample=|attrs:&str,children:&str|format!(r#"<cellXfs><xf/><xf {attrs}>{children}</xf></cellXfs>"#);
        let yes=r#"applyProtection="1""#;
        let open=r#"<protection locked="0"/>"#;
        assert_eq!(input_formats(&sample(yes,open)).unwrap(),Some(vec![false,true]));
        assert_eq!(input_formats(&sample(yes,r#"<alignment wrapText="1"/><protection locked="false" hidden="0"/>"#)).unwrap(),Some(vec![false,true]));
        for xml in [
            sample("",open),sample(r#"applyProtection="0""#,open),
            sample(yes,r#"<protection locked="0" hidden="1"/>"#),
            sample(yes,r#"<protection locked="0"/><protection locked="1"/>"#),
            format!("<cellXfs><xf {yes}>{open}</xf></cellXfs>"),
            format!("<cellStyleXfs><xf {yes}>{open}</xf></cellStyleXfs>"),
        ]{assert!(input_formats(&xml).unwrap().is_none(),"{xml}");}
    }
}

fn validate_merges(areas: &[Area]) -> Result<(), String> {
    let mut edges: Vec<_> = areas.iter().flat_map(|area| [
        (area.r1, true, area.c1, area.c2),
        (area.r2 + 1, false, area.c1, area.c2),
    ]).collect();
    edges.sort_unstable();
    let mut active = BTreeMap::new();
    for (_, starts, first, last) in edges {
        if !starts {
            active.remove(&first);
            continue;
        }
        if active.range(..=first).next_back().is_some_and(|(_, end)| *end >= first)
            || active.range(first..).next().is_some_and(|(start, _)| *start <= last) {
            return Err("The Excel worksheet contains overlapping merged cells.".into());
        }
        active.insert(first, last);
    }
    Ok(())
}

fn validation_operand(wb: &Workbook, source: &str) -> Option<String> {
    let formula = source.trim().trim_start_matches('=');
    if formula.is_empty() {
        return None;
    }
    wb.validation_formula_text(&convert_formula(formula), false, 0, 0).ok()
}

fn validation_condition(wb: &Workbook, attrs: &str, first: &str, last: &str) -> Option<String> {
    let kind = xml::attr(attrs, "type")?;
    if kind=="custom" {
        let raw=convert_formula(first.trim().trim_start_matches('='));
        let expr=wb.compile(&raw,false).ok()?;
        if expr.is_volatile() || expr.has_unsupported(){return None;}
        let condition=wb.validation_formula_text(&raw,false,0,0).ok()?;
        return Some(format!("is-true-formula({condition})"));
    }
    if kind == "list" {
        let first = first.trim();
        if let Some(list) = first.strip_prefix('"').and_then(|value| value.strip_suffix('"')) {
            let entries = list.split(',').map(|value| {
                format!("\"{}\"", value.replace("\"\"", "\"").replace('"', "\"\""))
            }).collect::<Vec<_>>().join(";");
            return Some(format!("cell-content-is-in-list({entries})"));
        }
        let formula = convert_formula(first.trim_start_matches('='));
        match wb.compile(&formula, false).ok()? {
            Expr::Ref(_) | Expr::Range(_, _) => {}
            Expr::Name(name) if wb.named(&name).is_some() => {}
            _ => return None,
        }
        let list = wb.validation_formula_text(&formula, false, 0, 0).ok()?;
        return Some(format!("cell-content-is-in-list({list})"));
    }

    let subject = if kind == "textLength" { "cell-content-text-length" } else { "cell-content" };
    let requirement = match kind.as_ref() {
        "whole" => "cell-content-is-whole-number() and ",
        "decimal" => "cell-content-is-decimal-number() and ",
        "date" => "cell-content-is-date() and ",
        "time" => "cell-content-is-time() and ",
        "textLength" => "",
        _ => return None,
    };
    let operand = |raw: &str| {
        if kind == "textLength" {
            raw.trim().parse::<u32>().ok().map(|value| value.to_string())
        } else {
            validation_operand(wb, raw)
        }
    };
    let first = operand(first)?;
    let comparison = xml::attr(attrs, "operator");
    let operator = match comparison.as_deref().unwrap_or("between") {
        interval @ ("between" | "notBetween") => {
            let last = operand(last)?;
            let relation = if interval == "between" { "between" } else { "not-between" };
            return Some(format!("{requirement}{subject}-is-{relation}({first},{last})"));
        }
        "equal" => "=",
        "notEqual" => "!=",
        "lessThan" => "<",
        "lessThanOrEqual" => "<=",
        "greaterThan" => ">",
        "greaterThanOrEqual" => ">=",
        _ => return None,
    };
    Some(format!("{requirement}{subject}(){operator}{first}"))
}

fn read_validation(
    reader: &mut Reader<'_>, attrs: &str, empty: bool, wb: &mut Workbook, sheet: u16,
) -> Result<(), String> {
    let (mut first, mut last) = (String::new(), String::new());
    if !empty {
        loop {
            match reader.next()? {
                Some(Ev::Start { name, empty, .. }) if tag(name) == "formula1" => first = read_text(reader, empty)?,
                Some(Ev::Start { name, empty, .. }) if tag(name) == "formula2" => last = read_text(reader, empty)?,
                Some(Ev::Start { empty: false, .. }) => reader.skip()?,
                Some(Ev::End { name }) if tag(name) == "dataValidation" => break,
                Some(_) => {}
                None => return Err("An Excel validation has an incomplete element.".into()),
            }
        }
    }
    let Some(condition) = validation_condition(wb, attrs, &first, &last) else { return Ok(()); };
    let Some(reference) = xml::attr(attrs, "sqref") else { return Ok(()); };
    let areas = reference.split_ascii_whitespace().map(|range| {
        let (first, last) = range.split_once(':').unwrap_or((range, range));
        let ((r1, c1), (r2, c2)) = (position(first)?, position(last)?);
        (r1 <= r2 && c1 <= c2 && r2 < MAX_ROW && c2 < MAX_COL).then_some(Area { sheet, r1, c1, r2, c2 })
    }).collect::<Option<Vec<_>>>().ok_or("An Excel validation is outside Calc's supported worksheet area.")?;
    let Some(first_area) = areas.first() else { return Ok(()); };
    let flag = |name| matches!(xml::attr(attrs, name).as_deref(), Some("1" | "true"));
    let alert = if flag("showErrorMessage") {
        match xml::attr(attrs, "errorStyle").as_deref() {
            Some("warning") => ValidationAlert::Warning,
            Some("information") => ValidationAlert::Information,
            _ => ValidationAlert::Stop,
        }
    } else {
        ValidationAlert::Disabled
    };
    let rule = Rc::new(ValidationRule {
        original_name: None,
        condition,
        alert,
        show_help: flag("showInputMessage"),
        help_title: xml::attr(attrs, "promptTitle").unwrap_or_default().into_owned(),
        help_text: xml::attr(attrs, "prompt").unwrap_or_default().into_owned(),
        title: xml::attr(attrs, "errorTitle").unwrap_or_default().into_owned(),
        message: xml::attr(attrs, "error").unwrap_or_default().into_owned(),
        base: Some((sheet, first_area.r1, first_area.c1)),
        allow_empty: flag("allowBlank"),
        list_display: if flag("showDropDown") { ValidationListDisplay::Hidden } else { ValidationListDisplay::Unsorted },
    });
    for area in areas {
        for row in area.r1..=area.r2 {
            for column in area.c1..=area.c2 {
                wb.validations.insert(cell_key(sheet, row, column), rule.clone());
                if wb.validations.len() > MAX_CELLS {
                    return Err("This Excel workbook validates more cells than Calc can open.".into());
                }
            }
        }
    }
    Ok(())
}

fn printed_areas(raw:&str)->Option<[String;3]>{
    if raw.encode_utf16().count()>255 || raw.chars().any(char::is_control) ||
        ["{page}","{pages}","{sheet}"].iter().any(|s|raw.contains(s)){return None;}
    let mut fields:[String;3]=Default::default();
    let mut region=1;
    let mut chars=raw.chars().peekable();
    while let Some(c)=chars.next(){
        if c!='&'{fields[region].push(c);continue;}
        match chars.next()? {
            'L'=>region=0,'C'=>region=1,'R'=>region=2,
            '&'=>fields[region].push('&'),
            'A'=>fields[region].push_str("{sheet}"),
            'P' if !matches!(chars.peek(),Some('+'|'-'))=>fields[region].push_str("{page}"),
            'N'=>fields[region].push_str("{pages}"),
            _=>return None,
        }
    }
    fields.iter().all(|s|s.encode_utf16().count()<=255).then_some(fields)
}

fn read_sheet(text: &str, wb: &mut Workbook, sheet: u16, strings: &[String], styles: &SheetStyles,
    total_cells: &mut usize,
) -> Result<usize, String> {
    let mut reader = Reader::new(text);
    let mut pending = Vec::new();
    let (mut row, mut column) = (0u32, 0u32);
    let mut saw_row = false;
    let mut inside_columns = false;
    let mut sheet_properties=false;
    let permits=|index:usize|styles.appearances.get(index).and_then(Option::as_ref).is_some_and(|style|style.unlocked);
    let mut editable=std::collections::BTreeSet::new();
    let mut inherited_input=false;
    let mut in_bands=false;
    let mut bands:Option<[String;6]>=None;
    let mut setup=None;
    let mut margins=Some([127u32;4]);
    let mut fit=false;
    let mut breaks=None;
    let mut saw_view = false;
    let mut primary_view = false;
    while let Some(event) = reader.next()? {
        let Ev::Start { name, attrs, empty } = event else {
            if matches!(event, Ev::End { name } if tag(name) == "cols") {
                inside_columns = false;
            }
            if matches!(event, Ev::End { name } if tag(name) == "sheetView") {
                primary_view = false;
            }
            if matches!(event,Ev::End{name} if tag(name)=="sheetPr"){sheet_properties=false;}
            if matches!(event,Ev::End{name} if tag(name)=="headerFooter"){in_bands=false;}
            if matches!(event,Ev::End{name} if matches!(tag(name),"rowBreaks"|"colBreaks")){breaks=None;}
            continue;
        };
        if matches!(tag(name),"rowBreaks"|"colBreaks") && !empty {breaks=Some(tag(name)=="rowBreaks");}
        if let Some(rows)=breaks.filter(|_|tag(name)=="brk") {
            let axis=if rows{MAX_ROW}else{MAX_COL};
            let across=if rows{MAX_COL}else{MAX_ROW};
            if matches!(xml::attr(attrs,"man").as_deref(),Some("1"|"true")) &&
                integer(attrs,"min").unwrap_or(0)==0 && integer(attrs,"max").is_none_or(|n|n>=across-1) {
                if let Some(pos)=integer(attrs,"id").filter(|n|*n>0 && *n<axis){
                    wb.page_breaks.insert((sheet,rows,pos),true);
                }
            }
        }
        if tag(name)=="sheetPr" {sheet_properties=!empty;}
        if tag(name)=="protectedRange" {
            return Err("Open this workbook in its original application to retain Excel range permissions.".into());
        }
        if tag(name)=="sheetProtection" {
            let unsupported="This Excel worksheet uses protection that cannot be preserved. Open it in the original application.";
            for (key,v) in xml::attrs(attrs) {
                match (key,xml::unescape(v).as_ref()){
                    ("sheet","true"|"1")=>wb.sheets[sheet as usize].protected=true,
                    ("sheet","false"|"0")|("objects"|"scenarios","1"|"true"|"0"|"false")=>{},
                    _=>return Err(unsupported.into()),
                }
            }
            if styles.unsupported_permissions && wb.sheets[sheet as usize].protected {return Err(unsupported.into());}
        }
        if tag(name)=="headerFooter" {
            in_bands=!empty && !["differentOddEven","differentFirst"].iter()
                .any(|k|matches!(xml::attr(attrs,k).as_deref(),Some("1"|"true")));
            if in_bands{bands=Some(Default::default());}
        }
        if in_bands && matches!(tag(name),"oddHeader"|"oddFooter") {
            let offset=if tag(name)=="oddHeader"{0}else{3};
            let raw=read_text(&mut reader,empty)?;
            match (bands.as_mut(),printed_areas(&raw)){
                (Some(values),Some(parts))=>values[offset..offset+3].clone_from_slice(&parts),
                _=>bands=None,
            }
            continue;
        }
        if sheet_properties && tag(name)=="pageSetUpPr" {
            fit=matches!(xml::attr(attrs,"fitToPage").as_deref(),Some("1"|"true"));
        }
        if tag(name)=="pageMargins" {
            let inches=|side:&str|xml::attr(attrs,side)?.parse::<f64>().ok()
                .filter(|v|(0.0..=14.0).contains(v)).map(|v|(v*254.).round() as u32);
            margins=(||Some([inches("left")?,inches("right")?,inches("top")?,inches("bottom")?]))();
        }
        if tag(name)=="pageSetup" {
            setup=(||{
                let paper=match integer(attrs,"paperSize")?{9=>0,1=>1,5=>2,_=>return None};
                let landscape=xml::attr(attrs,"orientation").as_deref()==Some("landscape");
                let across=xml::attr(attrs,"pageOrder").as_deref()==Some("overThenDown");
                let scale=if fit{100}else{integer(attrs,"scale").unwrap_or(100)};
                let fit_axes=if fit {
                    // An omitted axis defaults to one page. An explicit zero is automatic.
                    let limits=["fitToWidth","fitToHeight"].map(|key|integer(attrs,key).unwrap_or(1));
                    if limits.iter().any(|&n|n>1000){return None;}
                    limits
                }else{[0,0]};
                (10..=400).contains(&scale).then_some(crate::workbook::PageSetup{
                    paper,landscape,across,scale,margins:[0;4],fit_pages:0,fit_axes})
            })();
        }
        if sheet_properties && tag(name)=="tabColor" && xml::attr(attrs,"tint").is_none() {
            if let Some(colour)=rgb_colour(attrs) {
                wb.sheets[sheet as usize].tab_color=u32::from_str_radix(&colour[1..],16).ok();
            }
        }
        if tag(name) == "sheetView" {
            primary_view = !saw_view && !empty;
            saw_view = true;
        } else if tag(name) == "pane" && primary_view
            && matches!(xml::attr(attrs, "state").as_deref(), Some("frozen" | "frozenSplit")) {
            let target = &mut wb.sheets[sheet as usize];
            target.frozen_columns = frozen_count(attrs, "xSplit", MAX_COL);
            target.frozen_rows = frozen_count(attrs, "ySplit", MAX_ROW);
        }
        if tag(name) == "cols" {
            inside_columns = !empty;
        } else if tag(name) == "col" && inside_columns {
            inherited_input |= integer(attrs,"style").is_some_and(|n|permits(n as usize));
            let first = integer(attrs, "min").and_then(|index| index.checked_sub(1));
            let last = integer(attrs, "max").and_then(|index| index.checked_sub(1));
            let width = dimension(attrs, "width").and_then(|width| layout_pixels(width, styles.digit_width));
            let hidden = matches!(xml::attr(attrs, "hidden").as_deref(), Some("1" | "true"));
            if let (Some(first), Some(last)) = (first, last) {
                for column in first..=last.min(MAX_COL - 1) {
                    if let Some(width) = width {
                        wb.widths.insert((sheet, column), width);
                    }
                    if hidden {
                        wb.imported_hidden_columns.insert((sheet, column), ());
                    }
                }
            }
        }
        if tag(name) == "dataValidation" {
            read_validation(&mut reader, attrs, empty, wb, sheet)?;
        }
        if tag(name) == "mergeCell" {
            let reference = xml::attr(attrs, "ref").ok_or("An Excel merge has no cell address.")?;
            if let Some(area) = read_merge(sheet, &reference)? {
                wb.sheets[sheet as usize].imported_merges.push(area);
            }
        }
        if tag(name) == "row" {
            inherited_input |= integer(attrs,"s").is_some_and(|n|permits(n as usize));
            row = integer(attrs, "r").and_then(|index| index.checked_sub(1))
                .unwrap_or_else(|| row.saturating_add(u32::from(saw_row)));
            saw_row = true;
            column = 0;
            if row < MAX_ROW {
                if let Some(height) = dimension(attrs, "ht").and_then(|height| layout_pixels(height, PIXELS_PER_POINT)) {
                    wb.heights.insert((sheet, row), height);
                }
                if matches!(xml::attr(attrs, "hidden").as_deref(), Some("1" | "true")) {
                    if let Some(previous) = wb.row_visibility.last_mut()
                        .filter(|previous| previous.sheet == sheet && previous.end == row && previous.hidden)
                    {
                        previous.end += 1;
                    } else {
                        wb.row_visibility.push(RowVisibility { sheet, start: row, end: row + 1, hidden: true });
                    }
                }
            }
        }
        if tag(name) != "c" {
            continue;
        }
        if let Some(reference) = xml::attr(attrs, "r") {
            (row, column) = position(&reference).ok_or("An Excel cell address is invalid.")?;
        }
        if row >= MAX_ROW || column >= MAX_COL {
            return Err("This Excel worksheet exceeds Calc's supported row or column limit.".into());
        }
        *total_cells += 1;
        if *total_cells > MAX_CELLS {
            return Err("This Excel workbook exceeds Calc's cell limit.".into());
        }
        let kind = xml::attr(attrs, "t").unwrap_or(Cow::Borrowed("n"));
        let style_index = integer(attrs, "s").unwrap_or(0) as usize;
        if editable.contains(&(row,column)) || (permits(style_index) && wb.sheets[sheet as usize].get(row,column).is_some()){
            return Err("Ambiguous Excel cell input permissions.".into());
        }
        if permits(style_index) {
            if editable.len()>=100_000 {return Err("Too many explicit editable Excel cells.".into());}
            editable.insert((row,column));
        }
        if styles.appearances.get(style_index).is_some_and(Option::is_some) {
            wb.imported_cell_styles.insert(cell_key(sheet, row, column), style_index);
        }
        let style = styles.cell_formats.get(style_index)
            .copied().unwrap_or(Fmt::General);
        let (mut raw, mut inline) = (String::new(), String::new());
        let mut formula = None;
        if !empty {
            loop {
                match reader.next()? {
                    Some(Ev::Start { name, attrs, empty }) => match tag(name) {
                        "v" => raw = read_text(&mut reader, empty)?,
                        "is" => inline = string_runs(&mut reader, empty)?,
                        "f" => {
                            let body = read_text(&mut reader, empty)?;
                            formula = Some(match xml::attr(attrs, "t").as_deref() {
                                Some("shared") => integer(attrs, "si").map_or(ExcelFormula::Unsupported,
                                    |id| ExcelFormula::Shared(id, body)),
                                Some("array" | "dataTable") => ExcelFormula::Unsupported,
                                _ => ExcelFormula::Expression(body),
                            });
                        }
                        _ if !empty => reader.skip()?,
                        _ => {}
                    },
                    Some(Ev::End { name }) if tag(name) == "c" => break,
                    None => return Err("An Excel cell is incomplete.".into()),
                    _ => {}
                }
            }
        }
        let (cached, style) = cached_cell(&kind, &raw, inline, strings, style, wb.null_date)?;
        if let Some(formula) = formula {
            pending.push(Pending { row, column, style, formula, cached });
        } else {
            store_cached(wb, sheet, row, column, cached, style);
        }
        column += 1;
    }
    validate_merges(&wb.sheets[sheet as usize].imported_merges)?;
    if inherited_input && wb.sheets[sheet as usize].protected{
        return Err("Open this workbook in the original application to keep row or column input permissions.".into());
    }
    let inputs=&mut wb.sheets[sheet as usize].unlocked;
    for (r,c) in editable {
        if let Some(last)=inputs.last_mut().filter(|a|a.r1==r && a.c2+1==c){last.c2=c;}
        else{inputs.push(Area{sheet,r1:r,r2:r,c1:c,c2:c});}
    }
    wb.sheets[sheet as usize].page_bands=bands.filter(|v|v.iter().any(|s|!s.is_empty()));
    if let (Some(mut page),Some([l,r,t,b]))=(setup,margins){
        if page.size().is_some_and(|(w,h)|l+r<w && t+b<h){
            page.margins=[l,r,t,b];
            wb.sheets[sheet as usize].layout_edit=Some(page);
        }
    }
    let shared: HashMap<_, _> = pending.iter().filter_map(|cell| {
        let ExcelFormula::Shared(id, body) = &cell.formula else { return None; };
        if body.is_empty() { None } else { Some((*id, (cell.row, cell.column, compile_formula(wb, body)?))) }
    }).collect();
    let mut unsupported = 0;
    for cell in pending {
        let expr = match &cell.formula {
            ExcelFormula::Expression(body) => compile_formula(wb, body),
            ExcelFormula::Shared(id, _) => shared.get(id).map(|(r, c, expression)| {
                formula::shifted(expression, i64::from(cell.row) - i64::from(*r), i64::from(cell.column) - i64::from(*c))
            }),
            ExcelFormula::Unsupported => None,
        };
        if let Some(expr) = expr {
            let style = if cell.style == Fmt::General { result_fmt(&expr) } else { cell.style };
            wb.put_formula(sheet, cell.row, cell.column, expr, None, style, cell.cached);
        } else {
            unsupported += 1;
            store_cached(wb, sheet, cell.row, cell.column, cell.cached, cell.style);
        }
    }
    Ok(unsupported)
}

// Worksheet names may contain commas and escaped apostrophes. Split
// the union outside quotes before compiling each area independently.
fn print_parts(source:&str)->Option<Vec<&str>> {
    let mut quoted=false;
    let mut first=0;
    let mut parts=Vec::new();
    let body=source.trim().trim_start_matches('=');
    for (i,b) in body.bytes().enumerate() {
        match b {
            b'\''=>quoted=!quoted,
            b',' if !quoted=>{
                if parts.len()>=255{return None;}
                parts.push(body[first..i].trim());
                first=i+1;
            }
            _=>{}
        }
    }
    if quoted{return None;}
    parts.push(body[first..].trim());
    Some(parts)
}

fn repeated_headings(wb:&Workbook,sheet:u16,definition:&str)->Option<[Option<(u32,u32)>;2]>{
    let mut bands=[None,None];
    for piece in print_parts(definition)? {
        let (name,span)=piece.rsplit_once('!')?;
        let label=if name.starts_with('\'') {
            name.strip_prefix('\'')?.strip_suffix('\'')?.replace("''","'")
        } else {name.to_string()};
        if wb.sheet_index(&label)?!=sheet {return None;}
        let (start,end)=span.split_once(':')?;
        let start=start.trim_start_matches('$');
        let end=end.trim_start_matches('$');
        let rows=start.as_bytes().first()?.is_ascii_digit();
        let parse=|s:&str|->Option<u32>{
            if rows {
                let n=s.parse::<u32>().ok()?;
                return (n>=1 && n<=MAX_ROW).then_some(n);
            }
            if s.is_empty() || s.len()>3 || !s.bytes().all(|b|b.is_ascii_alphabetic()){return None;}
            let n=s.bytes().fold(0u32,|v,b|v*26+u32::from(b.to_ascii_uppercase()-b'A'+1));
            (n<=MAX_COL).then_some(n)
        };
        let (first,last)=(parse(start)?,parse(end)?);
        if first>last || bands[rows as usize].is_some(){return None;}
        bands[rows as usize]=Some((first-1,last));
    }
    Some(bands)
}

fn print_ranges(wb:&Workbook,sheet:u16,source:&str)->Option<Vec<Area>>{
    let mut areas=Vec::new();
    for part in print_parts(source)? {
        let (first,last)=match wb.compile(&convert_formula(part),false).ok()? {
            Expr::Ref(a)=>(a,a),
            Expr::Range(a,b)=>(a,b),
            _=>return None,
        };
        let area=wb.area(&first,&last,sheet)?;
        if area.sheet!=sheet || first.sheet!=sheet as i32 ||
            last.sheet!=sheet as i32 && last.sheet!=crate::formula::SAME_SHEET {return None;}
        areas.push(area);
    }
    Some(areas)
}

pub fn load(bytes: &[u8]) -> Result<(Loaded, usize), String> {
    let package = Zip::open(bytes)?;
    let root = relationships(&package, "_rels/.rels", "", None)?;
    let mut documents = root.values().filter(|part| part.kind == "officeDocument");
    let book = &documents.next().ok_or("This package has no Excel workbook.")?.path;
    if documents.next().is_some() {
        return Err("This Excel package has more than one main document.".into());
    }
    let (folder, name) = book.rsplit_once('/').unwrap_or(("", book));
    let folder_prefix = if folder.is_empty() { String::new() } else { format!("{folder}/") };
    let parts = relationships(&package, &format!("{folder_prefix}_rels/{name}.rels"), folder, None)?;
    let text = part_text(&package, book)?;
    let mut reader = Reader::new(&text);
    let mut wb = Workbook::empty();
    let mut sheets = Vec::new();
    let mut tab_indices=Vec::new();
    let mut print_names=Vec::new();
    let mut title_names=Vec::new();
    let mut names = Vec::new();
    while let Some(event) = reader.next()? {
        let Ev::Start { name, attrs, empty } = event else { continue };
        match tag(name) {
            "workbookPr" if matches!(xml::attr(attrs, "date1904").as_deref(), Some("true" | "1")) => {
                wb.null_date = value::days_from_civil(1904, 1, 1);
            }
            "workbookProtection" => {
                for (key,raw) in xml::attrs(attrs) {
                    match (key,xml::unescape(raw).as_ref()) {
                        ("lockStructure","1"|"true")=>wb.structure_protected=true,
                        ("lockStructure"|"lockWindows"|"lockRevision","0"|"false")=>{},
                        _=>return Err("This Excel workbook uses protection that cannot be preserved. Open it in the original application.".into()),
                    }
                }
            }
            "sheet" => {
                let name = xml::attr(attrs, "name").ok_or("An Excel sheet has no name.")?;
                let id = xml::attrs(attrs).find(|(name, _)| tag(name) == "id")
                    .map(|(_, value)| xml::unescape(value)).ok_or("An Excel sheet has no package relationship.")?;
                let part = parts.get(id.as_ref()).ok_or("An Excel sheet part is missing.")?;
                if part.kind == "worksheet" {
                    let index=wb.add_sheet(&name)?;
                    let sh=&mut wb.sheets[index as usize];
                    match xml::attr(attrs,"state").as_deref() {
                        None | Some("visible")=>{},
                        Some("hidden")=>sh.tab_hidden=true,
                        Some("veryHidden")=>{sh.tab_hidden=true;sh.excel_very_hidden=true;}
                        _=>return Err("This workbook uses an unknown worksheet visibility setting.".into()),
                    }
                    sheets.push((index, part));
                    tab_indices.push(Some(index));
                } else {
                    tab_indices.push(None);
                }
            }
            "definedName" => {
                let name = xml::attr(attrs, "name");
                let expression = read_text(&mut reader, empty)?;
                if name.as_deref()==Some("_xlnm.Print_Titles") {
                    if let Some(index)=integer(attrs,"localSheetId"){title_names.push((index,expression));}
                    continue;
                }
                if name.as_deref()==Some("_xlnm.Print_Area") {
                    if let Some(index)=integer(attrs,"localSheetId"){
                        print_names.push((index,expression));
                    }
                    continue;
                }
                if let Some(name) = name.filter(|name| !name.starts_with("_xlnm.")) {
                    if xml::attr(attrs, "localSheetId").is_none() { names.push((name.into_owned(), expression)); }
                }
            }
            _ => {}
        }
    }
    if sheets.is_empty() { return Err("The Excel workbook contains no worksheets.".into()); }
    if wb.sheets.iter().all(|s|s.tab_hidden) {
        return Err("The Excel workbook has no visible worksheet.".into());
    }
    for (name, expression) in names {
        let (first, last) = match wb.compile(&convert_formula(&expression), false) {
            Ok(Expr::Ref(cell)) => (cell, cell),
            Ok(Expr::Range(first, last)) => (first, last),
            _ => continue,
        };
        if let Ok(sheet) = u16::try_from(first.sheet) {
            if let Some(area) = wb.area(&first, &last, sheet) {
                wb.define_name(&name, area);
            }
        }
    }
    for (index,definition) in title_names {
        let Some(&Some(sheet))=tab_indices.get(index as usize) else {continue};
        if let Some(bands)=repeated_headings(&wb,sheet,&definition) {
            for (axis,band) in bands.into_iter().enumerate(){
                if band.is_some(){wb.print_titles.insert((sheet,axis==1),band);}
            }
        }
    }
    for (index,definition) in print_names {
        let Some(&Some(sheet))=tab_indices.get(index as usize) else {continue};
        if let Some(areas)=print_ranges(&wb,sheet,&definition) {
            wb.print_areas.insert(sheet,areas.first().copied());
            if areas.len()>1 {wb.extra_print_areas.insert(sheet,areas[1..].to_vec());}
        }
    }
    let strings = shared_strings(&package, &parts)?;
    let styles = styles(&package, &parts)?;
    let mut cells = 0;
    let mut unsupported = 0;
    for (sheet, part) in sheets {
        let sheet_text = part_text(&package, &part.path)?;
        unsupported += read_sheet(&sheet_text, &mut wb, sheet, &strings, &styles, &mut cells)?;
        read_notes(&package, &part.path, &mut wb, sheet)?;
    }
    wb.imported_appearances = styles.appearances;
    let replaced_formulas = unsupported;
    wb.recalc_all();
    let excluded = ods::not_comparable(&mut wb);
    let mut compared = 0;
    let mut differing = 0;
    for (index, formula) in wb.formulas.iter().enumerate() {
        if excluded[index] {
            unsupported += 1;
        } else if let Some(cached) = &formula.cached {
            compared += 1;
            if !ods::same_result(cached,&formula.value) {
                differing+=1;
                crate::workbook::ResultDifference::record(&mut wb.opening_results,
                    &wb.sheets[formula.sheet as usize],formula,cached);
            }
        }
    }
    Ok((Loaded { wb, compared, differing, unsupported }, replaced_formulas))
}
