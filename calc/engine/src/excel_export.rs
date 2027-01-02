//! Build a separate SpreadsheetML download without changing the ODS document.
use crate::formula::{self, Expr, Op};
use crate::value::{self, Fmt, Value};
use crate::workbook::{Cell, Workbook};
use crate::{xml, zip};
use std::fmt::Write;

const NS: &str = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
const REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const PKG: &str = "http://schemas.openxmlformats.org/package/2006/relationships";
const TYPE: &str = "application/vnd.openxmlformats-officedocument.spreadsheetml";

fn quoted(name: &str) -> String { format!("'{}'!", name.replace('\'', "''")) }
fn addr(r:u32,c:u32)->String {format!("{}{}",formula::col_name(c),r+1)}
fn esc(value:&str)->String {
    let mut text=String::new();
    xml::escape(value,&mut text);
    text
}

fn expression(wb:&Workbook,e:&Expr,out:&mut String)->Result<(),String>{
    match e {
        Expr::Ref(a)|Expr::Range(a,_)=>{
            if a.sheet>=0 {out.push_str(&quoted(&wb.sheets[a.sheet as usize].name));}
            out.push_str(&formula::cell_text(a));
            if let Expr::Range(_,b)=e {
                if a.sheet!=b.sheet {return Err("Use a single sheet per Excel range.".into());}
                out.push(':');
                out.push_str(&formula::cell_text(b));
            }
        }
        Expr::Func(f,args)=>{
            let name=formula::func_name(*f);
            if !matches!(name,"IF"|"IFERROR"|"AND"|"OR"|"NOT"|"TRUE"|"FALSE"|"SUM"|"AVERAGE"|"MIN"|"MAX"|
                "COUNT"|"COUNTIF"|"COUNTIFS"|"COUNTA"|"COUNTBLANK"|"SUMIF"|"SUMIFS"|"SUMPRODUCT"|"SUBTOTAL"|
                "PRODUCT"|"AVERAGEIF"|"AVERAGEIFS"|"ABS"|"INT"|"ROUND"|"ROUNDDOWN"|"ROUNDUP"|"MOD"|
                "POWER"|"SQRT"|"SIGN"|"SIN"|"COS"|"TAN"|"PI"|"EXP"|"LN"|"LOG"|"LOG10"|"FACT"|
                "VLOOKUP"|"HLOOKUP"|"MATCH"|"INDEX"|"ROW"|"COLUMN"|"ROWS"|"COLUMNS"|"CHOOSE"|
                "LEFT"|"RIGHT"|"MID"|"LEN"|"UPPER"|"LOWER"|"TRIM"|"TEXT"|"CONCATENATE"|"REPLACE"|"SUBSTITUTE"|
                "DATE"|"DAY"|"YEAR"|"MONTH"|"HOUR"|"MINUTE"|"SECOND"|"TIME"|"TODAY"|"NOW"|
                "ISNUMBER"|"ISTEXT"|"ISBLANK"|"ISERROR"|"NA"|"PMT"|"PV"|"FV"|"RATE"|"NPV"|"IRR") {
                return Err(format!("{name} has no verified Excel translation. Choose values only."));
            }
            out.push_str(name);
            out.push('(');
            for (i,arg) in args.iter().enumerate(){
                if i>0 {out.push(',');}
                expression(wb,arg,out)?;
            }
            out.push(')');
        }
        Expr::Bin(op,a,b)=>{
            expression(wb,a,out)?;
            out.push_str(match op {Op::Union=>",",Op::Intersect=>" ",_=>formula::op_str(*op)});
            expression(wb,b,out)?;
        }
        Expr::RangeOp(a,b)=>{expression(wb,a,out)?;out.push(':');expression(wb,b,out)?;}
        Expr::Neg(a)|Expr::Plus(a)|Expr::Percent(a)|Expr::Paren(a)=>{
            match e {Expr::Neg(_)=>out.push('-'),Expr::Plus(_)=>out.push('+'),Expr::Paren(_)=>out.push('('),_=>{}}
            expression(wb,a,out)?;
            match e {Expr::Percent(_)=>out.push('%'),Expr::Paren(_)=>out.push(')'),_=>{}}
        }
        Expr::Num(_)|Expr::Str(_)|Expr::Missing=>formula::print(e,false,&|_|String::new(),out),
        Expr::Name(n) if wb.names.iter().any(|(key,_)|key.eq_ignore_ascii_case(n))=>out.push_str(n),
        _=>return Err("This formula needs an Excel translation. Choose values only.".into()),
    }
    if out.len()>8192 {return Err("An Excel formula exceeds 8,192 bytes.".into());}
    Ok(())
}

#[derive(Default)]
struct Layout {
    appearance:std::collections::BTreeMap<(u32,u32),u32>,
    bands:[String;6],
    paper:Option<crate::workbook::PageSetup>,
    print:Vec<[u32;4]>,
    headings:[Option<(u32,u32)>;2],
    breaks:[std::collections::BTreeSet<u32>;2],
    rules:String,
    notes:std::collections::BTreeMap<(u32,u32),(String,String)>,
    // Zero width denotes an unspecified width, independent of visibility.
    columns:std::collections::BTreeMap<u32,(u32,bool)>,
    rows:Vec<(u32,u32,u32,bool)>,
}

#[derive(Default,Clone)]
struct CellLooks {
    unlocked:bool,
    border:u32,
    number:Option<u32>,
    alignment:Option<[u32;4]>,
    fill:u32,
    font:u32,
}

#[derive(Default)]
struct ExcelStyles {
    borders:Vec<String>,
    numbers:Vec<String>,
    fonts:Vec<String>,
    looks:Vec<CellLooks>,
    fills:Vec<u32>,
    formats:std::collections::BTreeMap<(usize,u32),usize>,
    xml:String,
}

impl ExcelStyles {
    fn index(&mut self,base:usize,id:Option<&u32>)->Result<usize,String>{
        let Some(&id)=id else{return Ok(base)};
        if let Some(&index)=self.formats.get(&(base,id)){return Ok(index);}
        let item=self.looks.get(id as usize).ok_or("Unknown Excel style.")?;
        let index=self.formats.len()+5;
        if index>=64000{return Err("Too many different Excel cell formats.".into());}
        let number=item.number.unwrap_or([0,14,21,22,10][base]);
        write!(self.xml,r#"<xf numFmtId="{number}" xfId="0" applyNumberFormat="1" fillId="{}" applyFill="1" fontId="{}" applyFont="1""#,item.fill,item.font).unwrap();
        if item.border>0 {write!(self.xml,r#" borderId="{}" applyBorder="1""#,item.border).unwrap();}
        if item.unlocked{self.xml.push_str(r#" applyProtection="1""#);}
        if let Some([x,y,flags,degrees])=item.alignment {
            self.xml.push_str(r#" applyAlignment="1"><alignment"#);
            if x!=0 {write!(self.xml,r#" horizontal="{}""#,["general","left","center","right","justify"][x as usize]).unwrap();}
            if y!=0 {write!(self.xml,r#" vertical="{}""#,["bottom","top","center","bottom"][y as usize]).unwrap();}
            if flags&1!=0 {self.xml.push_str(r#" wrapText="1""#);}
            if flags&2!=0 {self.xml.push_str(r#" shrinkToFit="1""#);}
            if degrees!=0 {write!(self.xml,r#" textRotation="{degrees}""#).unwrap();}
            self.xml.push_str("/>");
        }else if item.unlocked {self.xml.push('>');}
        if item.unlocked{self.xml.push_str(r#"<protection locked="0" hidden="0"/>"#);}
        if item.unlocked || item.alignment.is_some(){self.xml.push_str("</xf>");}
        else{self.xml.push_str("/>");}
        self.formats.insert((base,id),index);
        Ok(index)
    }

    fn document(&self)->String{
        let mut fills=String::new();
        for colour in &self.fills {
            write!(fills,r#"<fill><patternFill patternType="solid"><fgColor rgb="FF{colour:06X}"/><bgColor indexed="64"/></patternFill></fill>"#).unwrap();
        }
        let fill_count=self.fills.len()+2;
        let font_count=self.fonts.len()+1;
        let fonts=self.fonts.concat();
        let xf_count=self.formats.len()+5;
        let xfs=&self.xml;
        let mut numbers=String::new();
        if !self.numbers.is_empty(){
            write!(numbers,r#"<numFmts count="{}">"#,self.numbers.len()).unwrap();
            for (i,code) in self.numbers.iter().enumerate(){
                write!(numbers,r#"<numFmt numFmtId="{}" formatCode="{}"/>"#,164+i,esc(code)).unwrap();
            }
            numbers.push_str("</numFmts>");
        }
        let border_count=self.borders.len()+1;
        let borders=self.borders.concat();
        format!(r#"<styleSheet xmlns="{NS}">{numbers}<fonts count="{font_count}"><font><sz val="11"/><name val="Arial"/></font>{fonts}</fonts><fills count="{fill_count}"><fill><patternFill patternType="none"/></fill><fill><patternFill patternType="gray125"/></fill>{fills}</fills><borders count="{border_count}"><border/>{borders}</borders><cellStyleXfs count="1"><xf numFmtId="0" fontId="0" fillId="0" borderId="0"/></cellStyleXfs><cellXfs count="{xf_count}"><xf numFmtId="0" xfId="0"/><xf numFmtId="14" xfId="0" applyNumberFormat="1"/><xf numFmtId="21" xfId="0" applyNumberFormat="1"/><xf numFmtId="22" xfId="0" applyNumberFormat="1"/><xf numFmtId="10" xfId="0" applyNumberFormat="1"/>{xfs}</cellXfs><cellStyles count="1"><cellStyle name="Normal" xfId="0" builtinId="0"/></cellStyles></styleSheet>"#)
    }
}

fn layouts(wb:&Workbook,records:&str,styles:&mut ExcelStyles)->Result<Vec<Layout>,String>{
    let mut sheets:Vec<Layout>=wb.sheets.iter().map(|_|Layout::default()).collect();
    for (&(s,c),&pixels) in &wb.widths {
        if let Some(sh)=sheets.get_mut(s as usize) {sh.columns.insert(c,(pixels,false));}
    }
    for &(s,c) in wb.imported_hidden_columns.keys() {
        if let Some(sh)=sheets.get_mut(s as usize) {sh.columns.entry(c).or_default().1=true;}
    }
    for ((s,c),hide) in wb.column_display() {
        if let Some(sh)=sheets.get_mut(s as usize) {sh.columns.entry(c).or_default().1=hide;}
    }
    if records.len()>16<<20 {return Err("Too many Excel layout records.".into());}
    let mut count=0u32;
    let mut cells=0usize;
    let mut saved=0u64;
    let mut colours=std::collections::BTreeMap::new();
    let mut borders=std::collections::BTreeMap::new();
    let mut fonts=std::collections::BTreeMap::new();
    for line in records.lines() {
        let (kind,record)=line.split_once(',').ok_or("Missing layout type.")?;
        if kind=="G" {
            let invalid="Invalid Excel font.";
            let mut fields=record.splitn(4,',');
            let mut number=||fields.next()?.parse::<u32>().ok();
            let size=number().filter(|v|(100..=40900).contains(v)).ok_or(invalid)?;
            let flags=number().filter(|&v|v<=31 && v&12!=12).ok_or(invalid)?;
            let colour=number().filter(|&v|v<=0xffffff || v==u32::MAX).ok_or(invalid)?;
            let name=fields.next().filter(|v|!v.is_empty() && v.encode_utf16().count()<=31 && !v.chars().any(char::is_control)).ok_or(invalid)?;
            let mut font=format!(r#"<font><sz val="{}"/><name val="{}"/>"#,size as f64/100.,esc(name));
            if flags&1!=0 {font.push_str("<b/>");}
            if flags&2!=0 {font.push_str("<i/>");}
            if flags&4!=0 {font.push_str("<u/>");}
            if flags&8!=0 {font.push_str(r#"<u val="double"/>"#);}
            if flags&16!=0 {font.push_str("<strike/>");}
            if colour!=u32::MAX {write!(font,r#"<color rgb="FF{colour:06X}"/>"#).unwrap();}
            font.push_str("</font>");
            let item=styles.looks.last_mut().filter(|look|look.font==0).ok_or(invalid)?;
            item.font=*fonts.entry(font.clone()).or_insert_with(||{
                styles.fonts.push(font);
                styles.fonts.len() as u32
            });
            if item.font>=512 {return Err("Excel copies support up to 511 distinct custom fonts.".into());}
            continue;
        }
        if kind=="H" {
            let mut parts=record.splitn(3,',');
            let sheet=parts.next().and_then(|n|n.parse::<usize>().ok()).and_then(|i|sheets.get_mut(i));
            let pos=parts.next().and_then(|n|n.parse::<usize>().ok());
            let target=sheet.zip(pos).and_then(|(sh,i)|sh.bands.get_mut(i)).ok_or("Invalid header or footer position.")?;
            let value=parts.next().filter(|v|v.encode_utf16().count()<=255 && !v.chars().any(char::is_control))
                .ok_or("Use one line of text in each header or footer area.")?;
            *target=value.to_owned();
            continue;
        }
        let fields=record.split(',').map(str::parse::<u32>).collect::<Result<Vec<_>,_>>().map_err(|_|"Invalid layout number.")?;
        match (kind,fields.as_slice()) {
            ("J",sides) if sides.len()==8=>{
                let item=styles.looks.last_mut().ok_or("Missing Excel border style.")?;
                let mut xml=String::from("<border>");
                for (name,edge) in ["left","right","top","bottom"].into_iter().zip(sides.chunks_exact(2)){
                    let style=["","thin","medium","thick","double"].get(edge[0] as usize).ok_or("Invalid border line.")?;
                    let rgb=edge[1];
                    if rgb>0xffffff{return Err("Invalid border colour.".into());}
                    if style.is_empty(){write!(xml,"<{name}/>").unwrap();}
                    else {write!(xml,r#"<{name} style="{style}"><color rgb="FF{rgb:06X}"/></{name}>"#).unwrap();}
                }
                xml.push_str("<diagonal/></border>");
                item.border=*borders.entry(xml.clone()).or_insert_with(||{
                    styles.borders.push(xml);
                    styles.borders.len() as u32
                });
            }
            ("D",&[places,group,kind]) if places<=20 && group<=1 && kind<=5=>{
                let item=styles.looks.last_mut().ok_or("Missing Excel number style.")?;
                let mut code=if group==1{"#,##0"}else{"0"}.to_owned();
                if places>0 {code.push('.');code.push_str(&"0".repeat(places as usize));}
                if kind==1 {code.push('%');}
                if kind>=2 {code=format!("\"{}\"{code}",['£','$','€','¥'][(kind-2) as usize]);}
                let index=styles.numbers.iter().position(|x|*x==code).unwrap_or_else(||{
                    styles.numbers.push(code);
                    styles.numbers.len()-1
                });
                item.number=Some(164+index as u32);
            }
            ("A",&[x,y,flags,angle]) if x<=4 && y<=3 && flags<=3 && angle<=180=>{
                let item=styles.looks.last_mut().ok_or("Missing Excel cell style.")?;
                item.alignment=Some([x,y,flags,angle]);
            }
            ("F",&[u32::MAX]) if styles.looks.len()<64000=>styles.looks.push(CellLooks::default()),
            ("F",&[fill]) if fill<=0xffffff && styles.looks.len()<64000=>{
                let index=*colours.entry(fill).or_insert_with(||{
                    styles.fills.push(fill);
                    styles.fills.len() as u32+1
                });
                styles.looks.push(CellLooks{fill:index,..Default::default()});
            }
            ("Z",&[s,r,end,c,right,id]) if r<end && end<=1_048_576 && c<right && right<=1024 && (id as usize)<styles.looks.len()=>{
                let target=sheets.get_mut(s as usize).ok_or("Invalid Excel style worksheet.")?;
                saved+=u64::from(end-r)*u64::from(right-c);
                if saved>1_000_000{return Err("Too many saved cell styles for an Excel copy.".into());}
                for row in r..end {for col in c..right {
                    if wb.cell(s as u16,row,col).is_none() && wb.style_origin(s as u16,row,col).is_none(){
                        target.appearance.insert((row,col),id);
                    }
                }}
            }
            ("X",&[s,c,start,end,id]) if c<1024 && start<end && end<=1_048_576 && (id as usize)<styles.looks.len()=>{
                let sheet=sheets.get_mut(s as usize).ok_or("Invalid Excel style worksheet.")?;
                cells+=(end-start) as usize;
                if cells>1_000_000{return Err("Too many styled Excel cells.".into());}
                for row in start..end{sheet.appearance.insert((row,c),id);}
            }
            ("S",&[s,paper,landscape,l,r,t,b,scale,across,ref limits @ ..]) if landscape<=1 && across<=1 && (10..=400).contains(&scale)=>{
                let fit_axes=match limits {
                    []=>[0,0],
                    &[x,y] if x<=1000 && y<=1000 && (x+y==0 || scale==100)=>[x,y],
                    _=>return Err("Invalid page width or height limit.".into()),
                };
                let page=crate::workbook::PageSetup{paper,landscape:landscape!=0,margins:[l,r,t,b],scale,fit_pages:0,fit_axes,across:across!=0};
                let (w,h)=page.size().ok_or("Unsupported paper size.")?;
                if l.saturating_add(r)>=w || t.saturating_add(b)>=h{return Err("Margins leave no printable area.".into());}
                sheets.get_mut(s as usize).ok_or("Invalid page worksheet.")?.paper=Some(page);
            }
            ("B",&[s,axis,at]) if axis<=1 && at>0 && at<(if axis==1{1_048_576}else{1024})=>{
                sheets.get_mut(s as usize).ok_or("Invalid page break worksheet.")?.breaks[axis as usize].insert(at);
            }
            ("T",&[s,axis,start,end]) if axis<=1 && start<end && end<=(if axis==1 {1_048_576} else {1024})=>{
                let sh=sheets.get_mut(s as usize).ok_or("Invalid heading worksheet.")?;
                sh.headings[axis as usize]=Some((start,end));
            }
            ("P",&[s,r,c,last,edge]) if r<=last && c<=edge && last<1_048_576 && edge<1024=>{
                let sh=sheets.get_mut(s as usize).ok_or("Invalid print worksheet.")?;
                if sh.print.len()>=256{return Err("Use up to 256 print areas per worksheet.".into());}
                sh.print.push([r,c,last,edge]);
            }
            ("C",&[s,c,w,hidden]) if c<1024 && w<=8192 && hidden<=1=>{
                let sh=sheets.get_mut(s as usize).ok_or("Invalid layout worksheet.")?;
                sh.columns.insert(c,(w,hidden!=0));
            }
            ("R",&[s,start,end,height,hidden]) if start<end && end<=1_048_576 && height<=819200 && hidden<=1=>{
                let sh=sheets.get_mut(s as usize).ok_or("Invalid row worksheet.")?;
                if sh.rows.last().is_some_and(|&(_,to,_,_)|to>start) {return Err("Overlapping Excel row layouts.".into());}
                count+=end-start;
                if count>2_000_000 {return Err("Keep the ODS workbook for more than two million explicitly sized or hidden rows.".into());}
                sh.rows.push((start,end,height,hidden!=0));
            }
            _=>return Err("Unsupported Excel layout record.".into()),
        }
    }
    // The engine-only export can still carry explicit user heights.
    for (&(sheet,rows,at),&enabled) in &wb.page_breaks {
        let set=&mut sheets.get_mut(sheet as usize).ok_or("Invalid page break worksheet.")?.breaks[rows as usize];
        if enabled {set.insert(at);} else {set.remove(&at);}
    }
    for (s,sh) in sheets.iter_mut().enumerate() {
        for axis in 0..2 {
            if sh.headings[axis].is_none(){
                sh.headings[axis]=wb.print_titles.get(&(s as u16,axis==1)).copied()
                    .unwrap_or(wb.sheets[s].original_bands[axis]);
            }
        }
        if sh.print.is_empty(){
            if let Some(Some(area))=wb.print_areas.get(&(s as u16)){
                sh.print.push([area.r1,area.c1,area.r2,area.c2]);
                if let Some(extra)=wb.extra_print_areas.get(&(s as u16)){
                    for a in extra {sh.print.push([a.r1,a.c1,a.r2,a.c2]);}
                }
            }
        }
        if sh.rows.is_empty() {
            sh.rows=wb.heights.iter().filter(|((owner,_),_)|*owner as usize==s)
                .map(|(&(_,r),&h)|(r,r+1,h*100,wb.override_row_hidden(s as u16,r)==Some(true))).collect();
            sh.rows.sort_unstable();
        }
    }
    Ok(sheets)
}

fn temporal_limit(wb:&Workbook,domain:&str,raw:&str)->Option<String>{
    if let Ok(number)=raw.parse::<f64>() {
        if !number.is_finite(){return None;}
        return match domain {
            "date"=>{
                let mut n=number+(wb.null_date-value::NULL_DATE_1899) as f64;
                if n<61.0 {n-=1.0;}
                (1.0..=2958465.).contains(&n).then(||n.to_string())
            }
            "time"=>(0.0..1.).contains(&number).then(||number.to_string()),
            _=>None,
        };
    }
    let expr=wb.compile(raw,true).ok()?;
    let Expr::Func(f,args)=&expr else{return None;};
    if formula::func_name(*f)!=if domain=="date" {"DATE"} else {"TIME"} ||
        args.len()!=3 || !args.iter().all(|v|matches!(v,Expr::Num(n) if n.is_finite() && *n>=0. && n.fract()==0.)) {return None;}
    let mut translated=String::new();
    expression(wb,&expr,&mut translated).ok()?;
    Some(translated)
}

fn list_source(wb:&Workbook,sheet:u16,raw:&str)->Option<String>{
    let reference=raw.trim();
    if let Some(area)=wb.named(reference) {
        if (area.r1!=area.r2 && area.c1!=area.c2) || !wb.names.iter().any(|(name,_)|name.eq_ignore_ascii_case(reference)){
            return None;
        }
        return Some(reference.to_string());
    }
    // A moved range needs the same reference history as the original
    // worksheet. Do not export stale coordinates after structural edits.
    if wb.structure_changed() || !wb.cell_shifts.is_empty() || !wb.range_cuts.is_empty(){return None;}
    let expr=wb.compile(reference,true).ok()?;
    let (a,b)=match &expr {
        Expr::Ref(a)=>(a,a),
        Expr::Range(a,b)=>(a,b),
        _=>return None,
    };
    let fixed=formula::ABS_ROW|formula::ABS_COL;
    if [a,b].iter().any(|v|(v.sheet!=formula::SAME_SHEET && v.sheet!=sheet as i32) || v.flags&fixed!=fixed)
        || (a.row!=b.row && a.col!=b.col){return None;}
    if a.row==b.row && a.col==b.col {Some(formula::cell_text(a))}
    else {Some(format!("{}:{}",formula::cell_text(a),formula::cell_text(b)))}
}

fn validation_expression(wb:&Workbook,sheet:u16,base:Option<(u16,u32,u32)>,at:(u32,u32),source:&str)->Option<String>{
    if wb.structure_changed() || !wb.cell_shifts.is_empty() || !wb.range_cuts.is_empty() || !wb.original_titles.is_empty(){
        return None;
    }
    let expr=wb.compile(source,true).ok()?;
    let mut local=true;
    let mut relative=false;
    let fixed=formula::ABS_ROW|formula::ABS_COL;
    let mut visit=|r:&formula::CRef|{
        local &= r.sheet==formula::SAME_SHEET;
        relative |= r.flags&fixed!=fixed;
    };
    expr.walk(&mut |token|match token {
        Expr::Ref(a)=>visit(a),
        Expr::Range(a,b)=>{visit(a);visit(b);}
        _=>{}
    });
    if !local || expr.has_unsupported() || expr.is_volatile() {return None;}
    let moved=if relative {
        let (owner,row,col)=base?;
        if owner!=sheet{return None;}
        formula::shifted(&expr,at.0 as i64-row as i64,at.1 as i64-col as i64)
    }else{expr};
    let mut out=String::new();
    expression(wb,&moved,&mut out).ok()?;
    (!out.is_empty() && out.encode_utf16().count()<=255).then_some(out)
}

fn validation_export(wb:&Workbook,sheet:u16)->Result<String,String>{
    use crate::workbook::{Area,ValidationRule,ValidationAlert,ValidationListDisplay,NumericValidationComparison::*};
    let all=Area{sheet,r1:0,c1:0,r2:1_048_575,c2:1023};
    let rules=wb.transfer_rules(all,None).map_err(|_|"Excel copies support up to 100,000 validated cells per sheet.")?;
    if rules.is_empty(){return Ok(String::new());}
    let mut grouped=std::collections::BTreeMap::new();
    for (&key,assignment) in &rules {
        let row=(key&0xfffff) as u32;
        let col=((key>>20)&0xfff) as u32;
        let rule=match &assignment.original_name {
            Some(name)=>wb.exchange_rules.get(name.as_ref()).ok_or("A saved validation cannot be translated to Excel.")?,
            None=>assignment,
        };
        grouped.entry(rule).or_insert_with(Vec::new).push((row,col));
    }
    let mut body=String::new();
    let mut count=0;
    for (rule,mut cells) in grouped {
        cells.sort_unstable();
        let unsupported=||format!("Check validation on {}.{} or clear Include validation before downloading.",
            wb.sheets[sheet as usize].name,addr(cells[0].0,cells[0].1));
        let custom=rule.condition.trim().strip_prefix("is-true-formula(").and_then(|s|s.strip_suffix(')'));
        let (kind,op,first,last)=if custom.is_some(){
            ("custom","",String::new(),String::new())
        }else if let Some(choices)=rule.fixed_choices(){
            if choices.contains([',','\r','\n']) || choices.split('\0').any(str::is_empty)
                || rule.list_display==ValidationListDisplay::Sorted {return Err(unsupported());}
            let text=choices.replace('"',"\"\"").replace('\0',",");
            if text.encode_utf16().count()>255 {return Err(unsupported());}
            ("list","",format!("\"{text}\""),String::new())
        }else if let Some(source)=rule.condition.trim().strip_prefix("cell-content-is-in-list(").and_then(|s|s.strip_suffix(')')){
            if rule.list_display==ValidationListDisplay::Sorted{return Err(unsupported());}
            let value=list_source(wb,sheet,source).ok_or_else(unsupported)?;
            ("list","",value,String::new())
        }else{
            let condition=rule.condition.trim();
            let (domain,test)=if let Some(suffix)=condition.strip_prefix("cell-content-text-length"){
                ("textLength",format!("cell-content{suffix}"))
            }else{
                let (prefix,rest)=condition.split_once(" and ").ok_or_else(unsupported)?;
                let kind=match prefix.trim(){
                    "cell-content-is-whole-number()"=>"whole",
                    "cell-content-is-decimal-number()"=>"decimal",
                    "cell-content-is-date()"=>"date",
                    "cell-content-is-time()"=>"time",
                    _=>return Err(unsupported()),
                };
                (kind,rest.to_string())
            };
            let temporal=matches!(domain,"date"|"time");
            let (cmp,a,b)=if temporal {ValidationRule::comparison_parts(&test)}
                else {ValidationRule::fixed_comparison(&test)}.ok_or_else(unsupported)?;
            let op=match cmp {Between=>"between",Outside=>"notBetween",Equal=>"equal",Different=>"notEqual",
                Less=>"lessThan",AtMost=>"lessThanOrEqual",Greater=>"greaterThan",AtLeast=>"greaterThanOrEqual"};
            let translate=|s:&str|if temporal && !s.is_empty(){temporal_limit(wb,domain,s).ok_or_else(unsupported)}
                else {Ok(s.to_owned())};
            (domain,op,translate(a)?,translate(b)?)
        };
        if rule.title.encode_utf16().count()>32 || rule.help_title.encode_utf16().count()>32 ||
            rule.message.encode_utf16().count()>225 || rule.help_text.encode_utf16().count()>255{return Err(unsupported());}
        let mut head=format!(r#"<dataValidation type="{kind}""#);
        if !op.is_empty(){write!(head,r#" operator="{op}""#).unwrap();}
        if rule.allow_empty {head.push_str(r#" allowBlank="1""#);}
        if kind=="list" && rule.list_display==ValidationListDisplay::Hidden {head.push_str(r#" showDropDown="1""#);}
        if rule.show_help {head.push_str(r#" showInputMessage="1""#);}
        if rule.alert!=ValidationAlert::Disabled {
            write!(head,r#" showErrorMessage="1" errorStyle="{}""#,rule.alert.symbol()).unwrap();
        }
        for (name,value) in [("errorTitle",&rule.title),("error",&rule.message),("promptTitle",&rule.help_title),("prompt",&rule.help_text)] {
            if !value.is_empty(){write!(head," {name}=\"{}\"",esc(value)).unwrap();}
        }
        for group in cells.chunks(256) {
            let translated;
            let first=if let Some(predicate)=custom {
                translated=validation_expression(wb,sheet,rule.base,group[0],predicate).ok_or_else(unsupported)?;
                &translated
            }else{&first};
            let refs=group.iter().map(|&(r,c)|addr(r,c)).collect::<Vec<_>>().join(" ");
            write!(body,r#"{head} sqref="{refs}"><formula1>{}</formula1>"#,esc(&first)).unwrap();
            if !last.is_empty(){write!(body,"<formula2>{}</formula2>",esc(&last)).unwrap();}
            body.push_str("</dataValidation>");
            count+=1;
            if count>65534 || body.len()>16<<20 {return Err("Too many rules for an Excel copy.".into());}
        }
    }
    Ok(format!(r#"<dataValidations count="{count}">{body}</dataValidations>"#))
}

fn author(raw:&str)->Result<String,String>{
    let mut reader=xml::Reader::new(raw);
    let mut value=String::new();
    let mut reading=false;
    while let Some(ev)=reader.next()? {
        match ev {
            xml::Ev::Start{name:"dc:creator",empty,..}=>reading=!empty,
            xml::Ev::End{name:"dc:creator"}=>break,
            xml::Ev::Text(t) if reading=>value.push_str(&xml::unescape(t)),
            xml::Ev::CData(t) if reading=>value.push_str(t),
            _=>{}
        }
    }
    Ok(value)
}

fn collect_notes(wb:&Workbook,sheets:&mut [Layout])->Result<(),String>{
    for (index,sh) in wb.sheets.iter().enumerate() {
        let owner=index as u16;
        let notes=&mut sheets[index].notes;
        for area in &sh.imported_notes {
            if !area.is_cell(){return Err("Repeated notes need the original ODS. Clear Include notes to continue.".into());}
            let Some((r,c))=wb.note_anchor(owner,area.r1,area.c1) else {continue};
            let note=sh.saved_notes.get(&crate::workbook::cell_key(owner,area.r1,area.c1)).ok_or("Missing source note.")?;
            if notes.insert((r,c),(author(&note.xml)?,note.text.clone())).is_some(){
                return Err("Overlapping notes need the original ODS.".into());
            }
        }
    }
    for (&key,note) in &wb.imported_notes {
        let owner=(key>>32) as usize;
        sheets[owner].notes.insert(((key&0xfffff) as u32,((key>>20)&0xfff) as u32),(note.author.clone(),note.text.clone()));
    }
    for (&key,edit) in &wb.comments {
        let notes=&mut sheets[(key>>32) as usize].notes;
        let at=((key&0xfffff) as u32,((key>>20)&0xfff) as u32);
        let prior=notes.remove(&at);
        if edit.text.is_empty(){continue;}
        let by=if let Some(src)=&edit.source {author(&src.xml)?}
            else if edit.preserve_metadata {prior.map(|v|v.0).unwrap_or_default()}
            else {String::new()};
        notes.insert(at,(by,edit.text.clone()));
    }
    let mut total=0usize;
    for sh in sheets {
        if sh.notes.len()>10_000 {return Err("Export at most 10,000 notes on each Excel sheet.".into());}
        for (name,text) in sh.notes.values(){
            total+=name.len()+text.len();
            if total>16<<20 || text.encode_utf16().count()>32767 || name.encode_utf16().count()>255 {
                return Err("Note or author too long for Excel. Keep the original ODS.".into());
            }
        }
    }
    Ok(())
}

fn note_parts(n:usize,layout:&Layout,types:&mut String,files:&mut Vec<(String,String)>){
    let mut authors=std::collections::HashMap::new();
    let mut names=String::new();
    let mut list=String::new();
    let mut drawing=String::from(r##"<xml xmlns:v="urn:schemas-microsoft-com:vml" xmlns:o="urn:schemas-microsoft-com:office:office" xmlns:x="urn:schemas-microsoft-com:office:excel"><v:shapetype id="_x0000_t202" coordsize="21600,21600" o:spt="202" path="m,l,21600r21600,l21600,xe"><v:stroke joinstyle="miter"/><v:path gradientshapeok="t" o:connecttype="rect"/></v:shapetype>"##);
    for (i,(&(r,c),(by,text))) in layout.notes.iter().enumerate() {
        let next=authors.len();
        let id=*authors.entry(by).or_insert_with(||{
            write!(names,"<author>{}</author>",esc(by)).unwrap();
            next
        });
        write!(list,r#"<comment ref="{}" authorId="{id}"><text><t xml:space="preserve">{}</t></text></comment>"#,addr(r,c),esc(text)).unwrap();
        let x=c+1;
        let y=r.min(1_048_570);
        write!(drawing,r##"<v:shape id="_x0000_s{}" type="#_x0000_t202" style="position:absolute;width:108pt;height:60pt;visibility:hidden" fillcolor="#ffffe1" o:insetmode="auto"><v:fill color2="#ffffe1"/><v:shadow on="t" color="black" obscured="t"/><v:path o:connecttype="none"/><v:textbox style="mso-direction-alt:auto"><div/></v:textbox><x:ClientData ObjectType="Note"><x:MoveWithCells/><x:SizeWithCells/><x:Anchor>{x}, 2, {y}, 2, {}, 2, {}, 2</x:Anchor><x:AutoFill>False</x:AutoFill><x:Row>{r}</x:Row><x:Column>{c}</x:Column></x:ClientData></v:shape>"##,1025+i,x+2,y+4).unwrap();
    }
    drawing.push_str("</xml>");
    write!(types,r#"<Override PartName="/xl/comments{n}.xml" ContentType="{TYPE}.comments+xml"/><Override PartName="/xl/drawings/vmlDrawing{n}.vml" ContentType="application/vnd.openxmlformats-officedocument.vmlDrawing"/>"#).unwrap();
    files.push((format!("xl/comments{n}.xml"),format!(r#"<comments xmlns="{NS}"><authors>{names}</authors><commentList>{list}</commentList></comments>"#)));
    files.push((format!("xl/drawings/vmlDrawing{n}.vml"),drawing));
    files.push((format!("xl/worksheets/_rels/sheet{n}.xml.rels"),format!(r#"<Relationships xmlns="{PKG}"><Relationship Id="notes" Type="{REL}/comments" Target="../comments{n}.xml"/><Relationship Id="vml" Type="{REL}/vmlDrawing" Target="../drawings/vmlDrawing{n}.vml"/></Relationships>"#)));
}

fn row_start(out:&mut String,row:u32,layout:Option<(u32,bool)>,empty:bool)->Result<(),String>{
    write!(out,r#"<row r="{}""#,row+1).unwrap();
    if let Some((height,hidden))=layout {
        if height>0 {
            // Export hundredths of a CSS pixel as points.
            let points=(height as f64*0.0075).min(409.);
            write!(out,r#" ht="{points}" customHeight="1""#).unwrap();
        }
        if hidden {out.push_str(r#" hidden="1""#);}
    }
    out.push_str(if empty{"/>"}else{">"});
    if out.len()>128*1024*1024 {return Err("This sheet is too large for an Excel copy.".into());}
    Ok(())
}

fn printed_line(fields:&[String])->Result<String,String>{
    let mut line=String::new();
    for (pos,text) in ["&L","&C","&R"].into_iter().zip(fields){
        if text.is_empty(){continue;}
        line.push_str(pos);
        line.push_str(&text.replace('&',"&&").replace("{page}","&P").replace("{pages}","&N").replace("{sheet}","&A"));
    }
    if line.encode_utf16().count()>255 {
        return Err("Shorten the printed header or footer to 255 characters including Excel field codes, or leave headers and footers out.".into());
    }
    Ok(esc(&line))
}

fn worksheet(wb:&Workbook,sheet:u16,values_only:bool,layout:&Layout,styles:&mut ExcelStyles)->Result<String,String>{
    let sh=&wb.sheets[sheet as usize];
    let mut out=format!(r#"<worksheet xmlns="{NS}">"#);
    let setup=sh.layout_edit.or(layout.paper);
    let fit=setup.is_some_and(|page|page.fit_axes!=[0,0]);
    if sh.tab_color.is_some() || fit {
        out.push_str("<sheetPr>");
        if let Some(colour)=sh.tab_color {write!(out,r#"<tabColor rgb="FF{colour:06X}"/>"#).unwrap();}
        if fit{out.push_str(r#"<pageSetUpPr fitToPage="1"/>"#);}
        out.push_str("</sheetPr>");
    }
    let (down,across)=wb.pane_edits.get(&sheet).copied().unwrap_or((sh.frozen_rows,sh.frozen_columns));
    if down+across>0 {
        let active=if down==0 {"topRight"} else if across==0 {"bottomLeft"} else {"bottomRight"};
        write!(out,r#"<sheetViews><sheetView workbookViewId="0"><pane xSplit="{across}" ySplit="{down}" topLeftCell="{}" activePane="{active}" state="frozen"/></sheetView></sheetViews>"#,addr(down,across)).unwrap();
    }
    if layout.columns.values().any(|&(width,hidden)|width>0 || hidden) {
        let digit=crate::xlsx::normal_digit_width("Arial",11.);
        out.push_str("<cols>");
        for (&c,&(w,hidden)) in &layout.columns {
            if w==0 && !hidden {continue;}
            let i=c+1;
            write!(out,r#"<col min="{i}" max="{i}""#).unwrap();
            if w>0 {
                let width=((w as f64/digit*256.).round()/256.).min(255.);
                write!(out,r#" width="{width}" customWidth="1""#).unwrap();
            }
            if hidden {out.push_str(r#" hidden="1""#);}
            out.push_str("/>");
        }
        out.push_str("</cols>");
    }
    out.push_str("<sheetData>");
    let mut cells=Vec::new();
    for (c,column) in sh.cols.iter().enumerate() {
        for (&r,cell) in column.rows.iter().zip(&column.cells) {cells.push((r,c as u32,Some(cell)));}
    }
    for &(r,c) in layout.appearance.keys(){
        if sh.get(r,c).is_none(){cells.push((r,c,None));}
    }
    cells.sort_unstable_by_key(|&(r,c,_)|(r,c));
    let mut rows=layout.rows.iter().flat_map(|&(start,end,height,hidden)|
        (start..end).map(move |r|(r,(height,hidden)))).peekable();
    let mut last=None;
    for (r,c,cell) in cells {
        if last!=Some(r) {
            if last.is_some(){out.push_str("</row>");}
            while let Some((index,props))=rows.next_if(|&(index,_)|index<r) {
                row_start(&mut out,index,Some(props),true)?;
            }
            let props=rows.next_if(|&(index,_)|index==r).map(|(_,props)|props);
            row_start(&mut out,r,props,false)?;
            last=Some(r);
        }
        let Some(cell)=cell else{
            let style=styles.index(0,layout.appearance.get(&(r,c)))?;
            write!(out,r#"<c r="{}" s="{style}"/>"#,addr(r,c)).unwrap();
            continue;
        };
        let (fmt,body)=match cell {
            Cell::Num(_,fmt)=>(*fmt,None),
            Cell::Formula(id)=>{
                let f=&wb.formulas[*id as usize];
                if values_only {(f.fmt,None)}else{
                    if f.src.is_some() {return Err("Unreadable formula. Choose values only.".into());}
                    let mut source=String::new();
                    expression(wb,&f.expr,&mut source)?;
                    (f.fmt,Some(source))
                }
            }
            _=>(Fmt::General,None),
        };
        let style=match fmt {Fmt::Date=>1,Fmt::Time=>2,Fmt::DateTime=>3,Fmt::Percent=>4,_=>0};
        let style=styles.index(style,layout.appearance.get(&(r,c)))?;
        let value=wb.cell_value(cell);
        let kind=match &value {
            Value::Text(_) if body.is_some()=>"str",Value::Text(_)=>"inlineStr",
            Value::Bool(_)=>"b",Value::Err(_)=>"e",_=>"n",
        };
        write!(out,r#"<c r="{}" t="{kind}" s="{style}">"#,addr(r,c)).unwrap();
        if let Some(f)=body {write!(out,"<f>{}</f>",esc(&f)).unwrap();}
        match value {
            Value::Text(t)=>{
                if t.chars().count()>32767 {return Err("An Excel text cell exceeds 32,767 characters.".into());}
                if kind=="inlineStr" {write!(out,r#"<is><t xml:space="preserve">{}</t></is>"#,esc(&t)).unwrap();}
                else {write!(out,"<v>{}</v>",esc(&t)).unwrap();}
            }
            Value::Num(mut n)=>{
                if matches!(fmt,Fmt::Date|Fmt::DateTime) {
                    n+=(wb.null_date-value::NULL_DATE_1899) as f64;
                    if n<61.0 {n-=1.0;}
                }
                write!(out,"<v>{n}</v>").unwrap();
            }
            Value::Bool(b)=>write!(out,"<v>{}</v>",u8::from(b)).unwrap(),
            Value::Err(code)=>{
                let error=value::err_string(code);
                let shown=match error.as_str() {"#DIV/0!"|"#N/A"|"#NAME?"|"#NUM!"|"#REF!"|"#NULL!"=>error.as_str(),_=>"#VALUE!"};
                write!(out,"<v>{shown}</v>").unwrap();
            }
            Value::Empty=>{}
        }
        out.push_str("</c>");
        if out.len()>128*1024*1024 {return Err("This sheet is too large for an Excel copy.".into());}
    }
    if last.is_some(){out.push_str("</row>");}
    for (r,props) in rows {row_start(&mut out,r,Some(props),true)?;}
    out.push_str("</sheetData>");
    if sh.protected {out.push_str(r#"<sheetProtection sheet="1" objects="1" scenarios="1"/>"#);}
    let merges=wb.merged_ranges(sheet);
    if !merges.is_empty(){
        write!(out,r#"<mergeCells count="{}">"#,merges.len()).unwrap();
        for m in merges {write!(out,r#"<mergeCell ref="{}:{}"/>"#,addr(m.r1,m.c1),addr(m.r2,m.c2)).unwrap();}
        out.push_str("</mergeCells>");
    }
    out.push_str(&layout.rules);
    let header=printed_line(&layout.bands[..3])?;
    let footer=printed_line(&layout.bands[3..])?;
    if let Some(page)=setup {
        let [l,r,t,b]=page.margins.map(|n|n as f64/254.);
        let paper=[9,1,5][page.paper as usize];
        let orientation=if page.landscape{"landscape"}else{"portrait"};
        let order=if page.across{"overThenDown"}else{"downThenOver"};
        let head=if header.is_empty(){0.}else{(t/2.).min(0.3)};
        let foot=if footer.is_empty(){0.}else{(b/2.).min(0.3)};
        write!(out,r#"<pageMargins left="{l:.6}" right="{r:.6}" top="{t:.6}" bottom="{b:.6}" header="{head:.6}" footer="{foot:.6}"/>"#).unwrap();
        write!(out,r#"<pageSetup paperSize="{paper}" orientation="{orientation}" pageOrder="{order}" "#).unwrap();
        if fit {
            let [wide,tall]=page.fit_axes;
            write!(out,r#"fitToWidth="{wide}" fitToHeight="{tall}"/>"#).unwrap();
        } else {
            write!(out,r#"scale="{}"/>"#,page.scale).unwrap();
        }
    }
    if !header.is_empty() || !footer.is_empty() {
        out.push_str("<headerFooter>");
        if !header.is_empty(){write!(out,"<oddHeader>{header}</oddHeader>").unwrap();}
        if !footer.is_empty(){write!(out,"<oddFooter>{footer}</oddFooter>").unwrap();}
        out.push_str("</headerFooter>");
    }
    for (tag,rows,max) in [("rowBreaks",1,16383),("colBreaks",0,1048575)] {
        let breaks=&layout.breaks[rows];
        if breaks.is_empty(){continue;}
        let count=breaks.len();
        if count>1026{return Err("Use at most 1,026 manual page breaks per axis in an Excel worksheet.".into());}
        write!(out,r#"<{tag} count="{count}" manualBreakCount="{count}">"#).unwrap();
        for at in breaks {write!(out,r#"<brk id="{at}" min="0" max="{max}" man="1"/>"#).unwrap();}
        write!(out,"</{tag}>").unwrap();
    }
    if !layout.notes.is_empty(){
        write!(out,r#"<legacyDrawing xmlns:r="{REL}" r:id="vml"/>"#).unwrap();
    }
    out.push_str("</worksheet>");
    Ok(out)
}

pub fn export(wb:&Workbook, values_only:bool) -> Result<Vec<u8>,String>{
    with_layout(wb,values_only,"")
}

pub(crate) fn with_layout(wb:&Workbook, values_only:bool,records:&str) -> Result<Vec<u8>,String>{
    if wb.calculation_pending(){return Err("Update pending formula results before downloading an Excel copy.".into());}
    if wb.cell_count()>1_000_000 || wb.sheets.len()>255 {return Err("Export up to one million populated cells and 255 sheets.".into());}
    let include_notes=records.starts_with("N\n");
    let records=records.strip_prefix("N\n").unwrap_or(records);
    let include_validation=records.starts_with("V\n");
    let mut styles=ExcelStyles::default();
    let mut layout=layouts(wb,records.strip_prefix("V\n").unwrap_or(records),&mut styles)?;
    if include_validation{
        for (i,sh) in layout.iter_mut().enumerate(){sh.rules=validation_export(wb,i as u16)?;}
    }
    if include_notes {collect_notes(wb,&mut layout)?;}
    if !values_only && !wb.native_arrays.is_empty(){return Err("Matrix formulas need values-only export.".into());}
    let mut files=Vec::new();
    let mut types=format!(r#"<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/xl/workbook.xml" ContentType="{TYPE}.sheet.main+xml"/><Override PartName="/xl/styles.xml" ContentType="{TYPE}.styles+xml"/>"#);
    let root=format!(r#"<Relationships xmlns="{PKG}"><Relationship Id="rId1" Type="{REL}/officeDocument" Target="xl/workbook.xml"/></Relationships>"#);
    let mut links=format!(r#"<Relationships xmlns="{PKG}"><Relationship Id="style" Type="{REL}/styles" Target="styles.xml"/>"#);
    let active=wb.sheets.iter().position(|sh|!sh.tab_hidden).ok_or("Keep at least one visible worksheet.")?;
    if wb.structure_fixed {return Err("Keep workbook protection managed by the original application in ODS.".into());}
    let mut book=format!(r#"<workbook xmlns="{NS}" xmlns:r="{REL}">"#);
    if wb.structure_protected {book.push_str(r#"<workbookProtection lockStructure="1"/>"#);}
    write!(book,r#"<bookViews><workbookView activeTab="{active}"/></bookViews><sheets>"#).unwrap();
    let mut editable_styles=std::collections::BTreeMap::new();
    let mut input_count=0u64;
    let mut total=0;
    for (i,sh) in wb.sheets.iter().enumerate(){
        if sh.scenario.is_some() || sh.protection_fixed || sh.protection_key.is_some() {
            return Err("Keep password-bound sheets and saved scenarios in ODS.".into());
        }
        // Only project the active input areas. A shared source style must
        // never unlock other cells that happen to have the same appearance.
        if sh.protected {
            for area in sh.input_areas() {
                if area.sheet as usize!=i || area.r1>area.r2 || area.c1>area.c2 ||
                    area.r2>=formula::MAX_ROW || area.c2>=formula::MAX_COL {
                    return Err("Invalid editable area in this sheet.".into());
                }
                input_count+=u64::from(area.r2-area.r1+1)*u64::from(area.c2-area.c1+1);
                if input_count>100_000{return Err("Export up to 100,000 editable inputs per workbook.".into());}
                for r in area.r1..=area.r2 {for c in area.c1..=area.c2{
                    let original=layout[i].appearance.get(&(r,c)).copied();
                    let id=*editable_styles.entry(original).or_insert_with(||{
                        let mut item=original.map(|n|styles.looks[n as usize].clone()).unwrap_or_default();
                        item.unlocked=true;
                        styles.looks.push(item);
                        (styles.looks.len()-1) as u32
                    });
                    layout[i].appearance.insert((r,c),id);
                }}
            }
        }
        if sh.name.encode_utf16().count()>31 || sh.name.contains(['[',']',':','*','?','/','\\']) || sh.name.starts_with('\'') || sh.name.ends_with('\'') {
            return Err("Use sheet names valid in Excel, up to 31 characters.".into());
        }
        let n=i+1;
        let path=format!("worksheets/sheet{n}.xml");
        let body=worksheet(wb,i as u16,values_only,&layout[i],&mut styles)?;
        if !layout[i].notes.is_empty(){note_parts(n,&layout[i],&mut types,&mut files);}
        total+=body.len();
        if total>160*1024*1024 {return Err("This workbook is too large for an Excel copy.".into());}
        files.push((format!("xl/{path}"),body));
        write!(types,r#"<Override PartName="/xl/{path}" ContentType="{TYPE}.worksheet+xml"/>"#).unwrap();
        write!(links,r#"<Relationship Id="rId{n}" Type="{REL}/worksheet" Target="{path}"/>"#).unwrap();
        let state=if !sh.tab_hidden {""} else if sh.excel_very_hidden {r#" state="veryHidden""#} else {r#" state="hidden""#};
        write!(book,r#"<sheet name="{}" sheetId="{n}"{state} r:id="rId{n}"/>"#,esc(&sh.name)).unwrap();
    }
    book.push_str("</sheets>");
    if !wb.names.is_empty() || layout.iter().any(|sh|!sh.print.is_empty() || sh.headings.iter().any(Option::is_some)){
        book.push_str("<definedNames>");
        for (sheet,settings) in layout.iter().enumerate(){
            let mut titles=Vec::new();
            let title_sheet=quoted(&wb.sheets[sheet].name);
            for (axis,band) in settings.headings.iter().enumerate(){
                if let Some(&(first,end))=band.as_ref(){
                    let title=if axis==1{format!("{}${}:${}",title_sheet,first+1,end)}
                        else {format!("{}${}:${}",title_sheet,formula::col_name(first),formula::col_name(end-1))};
                    titles.push(title);
                }
            }
            if !titles.is_empty(){
                write!(book,r#"<definedName name="_xlnm.Print_Titles" localSheetId="{sheet}">{}</definedName>"#,esc(&titles.join(","))).unwrap();
            }
            if settings.print.is_empty(){continue;}
            let owner=quoted(&wb.sheets[sheet].name);
            let ranges=settings.print.iter().map(|&[r,c,last,edge]|{
                format!("{}${}${}:${}${}",owner,formula::col_name(c),r+1,formula::col_name(edge),last+1)
            }).collect::<Vec<_>>().join(",");
            write!(book,r#"<definedName name="_xlnm.Print_Area" localSheetId="{sheet}">{}</definedName>"#,esc(&ranges)).unwrap();
        }
        for (label,a) in &wb.names {
            let absolute=|r,c|format!("{}{}{}{}","$",formula::col_name(c),"$",r+1);
            let reference=format!("{}{}:{}",quoted(&wb.sheets[a.sheet as usize].name),absolute(a.r1,a.c1),absolute(a.r2,a.c2));
            write!(book,r#"<definedName name="{}">{}</definedName>"#,esc(label),esc(&reference)).unwrap();
        }
        book.push_str("</definedNames>");
    }
    book.push_str("<calcPr calcId=\"0\" fullCalcOnLoad=\"1\"/></workbook>");
    links.push_str("</Relationships>");
    types.push_str("</Types>");
    let styles=styles.document();
    files.extend([("[Content_Types].xml".into(),types),("_rels/.rels".into(),root),
        ("xl/workbook.xml".into(),book),("xl/_rels/workbook.xml.rels".into(),links),("xl/styles.xml".into(),styles)]);
    Ok(zip::write(&files.iter().map(|(path,data)|(path.as_str(),data.as_bytes(),false)).collect::<Vec<_>>()))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn excel_empty_styles_do_not_manufacture_cell_values(){
        let mut wb=Workbook::new();
        wb.set_input(0,0,0,"42").unwrap();
        let bytes=with_layout(&wb,false,"F,1193046\nZ,0,0,2,0,2,0").unwrap();
        let copy=crate::xlsx::load(&bytes).unwrap().0.wb;
        assert_eq!(copy.cell_count(),1);
        assert!(copy.cell(0,1,1).is_none());
        assert_eq!(copy.imported_cell_styles.len(),3);
        assert!(!copy.imported_cell_styles.contains_key(&0));
        assert!(with_layout(&wb,false,"F,0\nZ,0,0,1048576,0,1024,0").is_err());
    }

    #[test]
    fn excel_edges_reuse_a_border_and_preserve_colour(){
        let mut wb=Workbook::new();
        wb.set_input(0,0,0,"Sales").unwrap();
        wb.set_input(0,1,0,"=7*6").unwrap();
        let spec="F,4294967295\nJ,1,1193046,0,0,3,0,4,16711680\nX,0,0,0,2,0";
        let copy=crate::xlsx::load(&with_layout(&wb,false,spec).unwrap()).unwrap().0.wb;
        for key in [0,1] {
            let look=copy.imported_appearances[copy.imported_cell_styles[&key]].as_ref().unwrap();
            assert_eq!(look.borders[0].as_deref(),Some("0.75pt solid #123456"));
            assert!(look.borders[1].is_none());
            assert_eq!(look.borders[2].as_deref(),Some("2.25pt solid #000000"));
            assert_eq!(look.borders[3].as_deref(),Some("2.25pt double #ff0000"));
        }
        assert!(with_layout(&wb,true,"F,0\nJ,1,0,0,0,0,0,7,0").is_err());
    }

    #[test]
    fn currency_format_round_trips_without_changing_the_numeric_value(){
        let mut wb=Workbook::new();
        wb.set_input(0,0,0,"1234.125").unwrap();
        for (i,ch) in ['£','$','€','¥'].into_iter().enumerate(){
            let spec=format!("F,4294967295\nD,3,1,{}\nX,0,0,0,1,0",i+2);
            let copy=crate::xlsx::load(&with_layout(&wb,true,&spec).unwrap()).unwrap().0.wb;
            let style=copy.imported_appearances[copy.imported_cell_styles[&0]].as_ref().unwrap();
            assert_eq!(style.precision,Some((3,true,false,Some(ch))));
            assert!(matches!(copy.cell(0,0,0),Some(Cell::Num(n,_)) if *n==1234.125));
        }
    }

    #[test]
    fn excel_decimal_places_keep_formula_results_and_underlying_numbers(){
        let mut wb=Workbook::new();
        wb.set_input(0,0,0,"1234.56789").unwrap();
        wb.set_input(0,1,0,"=1/8").unwrap();
        let records="F,1193046\nD,3,1,0\nX,0,0,0,1,0\nF,4294967295\nD,1,0,1\nX,0,0,1,2,1";
        for fixed in [true,false]{
            let copy=crate::xlsx::load(&with_layout(&wb,fixed,records).unwrap()).unwrap().0.wb;
            for (r,want) in [(0,(3,true,false,None)),(1,(1,false,true,None))]{
                let look=copy.imported_appearances[copy.imported_cell_styles[&r]].as_ref().unwrap();
                assert_eq!(look.precision,Some(want));
            }
            assert!(matches!(copy.cell(0,0,0),Some(Cell::Num(n,_)) if *n==1234.56789));
        }
        assert!(with_layout(&wb,false,"F,0\nD,21,1,0").is_err());
    }

    #[test]
    fn excel_text_layout_preserves_justification_and_downward_angles(){
        let mut wb=Workbook::new();
        wb.set_input(0,0,0,"Label").unwrap();
        let bytes=with_layout(&wb,false,"F,4294967295\nA,4,2,1,120\nX,0,0,0,1,0").unwrap();
        let copy=crate::xlsx::load(&bytes).unwrap().0.wb;
        let look=copy.imported_appearances[copy.imported_cell_styles[&0]].as_ref().unwrap();
        let aligned=look.alignment.as_ref().unwrap();
        assert_eq!(aligned.horizontal,Some("justify"));
        assert_eq!(aligned.vertical,Some("middle"));
        assert_eq!(aligned.rotation,Some(330));
        assert_eq!(aligned.wrap,Some(true));
        assert!(with_layout(&wb,false,"F,0\nA,1,2,1,181").is_err());
    }

    #[test]
    fn excel_decorations_are_independent_and_reject_conflicting_underline_types(){
        let mut wb=Workbook::new();
        wb.set_input(0,0,0,"Label").unwrap();
        for flags in [4,8,16,20,24] {
            let bytes=with_layout(&wb,true,&format!("F,4294967295\nG,1100,{flags},0,Arial\nX,0,0,0,1,0")).unwrap();
            let copy=crate::xlsx::load(&bytes).unwrap().0.wb;
            let appearance=copy.imported_appearances[copy.imported_cell_styles[&0]].as_ref().unwrap();
            let font=appearance.font.as_ref().unwrap();
            assert_eq!(font.underline,(flags&12)>>2);
            assert_eq!(font.strike,flags&16!=0);
            assert!(appearance.background.is_none());
        }
        assert!(with_layout(&wb,false,"F,0\nG,1100,12,0,Arial").is_err());
    }

    #[test]
    fn font_faces_and_foreground_keep_the_fill(){
        let mut wb=Workbook::new();
        wb.set_input(0,0,0,"21").unwrap();
        let bytes=with_layout(&wb,false,"F,1193046\nG,1450,3,0,R & D\nX,0,0,0,1,0").unwrap();
        let copy=crate::xlsx::load(&bytes).unwrap().0.wb;
        let look=copy.imported_appearances[copy.imported_cell_styles[&0]].as_ref().unwrap();
        let font=look.font.as_ref().unwrap();
        assert_eq!(look.background.as_deref(),Some("#123456"));
        assert_eq!(font.name,"R & D");
        assert_eq!(font.points,14.5);
        assert!(font.italic && font.bold);
        assert_eq!(font.foreground.as_deref(),Some("#000000"));
        assert!(with_layout(&wb,false,"F,1\nG,0,1,0,Arial").is_err());
    }

    #[test]
    fn excel_solid_backgrounds_share_styles_and_keep_formulas(){
        let mut wb=Workbook::new();
        wb.set_input(0,0,0,"21").unwrap();
        wb.set_input(0,1,0,"=A1*2").unwrap();
        for flat in [false,true] {
            let bytes=with_layout(&wb,flat,"F,1193046\nX,0,0,0,2,0").unwrap();
            let copy=crate::xlsx::load(&bytes).unwrap().0.wb;
            let ids=&copy.imported_cell_styles;
            assert_eq!(ids.len(),2);
            assert_eq!(ids[&0],ids[&1]);
            let look=copy.imported_appearances[ids[&0]].as_ref().unwrap();
            assert_eq!(look.background.as_deref(),Some("#123456"));
        }
        assert!(with_layout(&wb,false,"X,0,0,0,1,0").is_err());
        assert!(with_layout(&wb,false,"F,16777216").is_err());
    }

    #[test]
    fn pending_calculations_cannot_be_frozen_in_an_excel_copy(){
        let mut wb=Workbook::new();
        wb.set_input(0,0,0,"21").unwrap();
        wb.set_input(0,0,1,"=A1*2").unwrap();
        wb.automatic_calculation=false;
        wb.set_input(0,0,0,"24").unwrap();
        for fixed in [false,true]{
            assert!(export(&wb,fixed).unwrap_err().contains("Update pending"));
        }
        wb.recalc();
        assert!(!wb.automatic_calculation);
        for fixed in [false,true] {assert!(export(&wb,fixed).is_ok());}
    }

    #[test]
    fn whole_sheet_guards_keep_the_other_worksheet_editable(){
        let mut wb=Workbook::new();
        wb.add_sheet("Other").unwrap();
        wb.set_input(0,0,0,"10").unwrap();
        wb.set_sheet_protection(0,true).unwrap();
        let mut back=crate::xlsx::load(&export(&wb,true).unwrap()).unwrap().0.wb;
        assert!(!back.structure_protected);
        assert!(back.set_input(0,0,0,"12").is_err());
        back.set_input(1,0,0,"8").unwrap();
        back.set_sheet_protection(0,false).unwrap();
        back.set_input(0,0,0,"12").unwrap();
        wb.sheets[0].unlocked.push(crate::workbook::Area{sheet:0,r1:0,r2:0,c1:0,c2:0});
        let mut inputs=crate::xlsx::load(&export(&wb,false).unwrap()).unwrap().0.wb;
        inputs.set_input(0,0,0,"12").unwrap();
        assert!(inputs.set_input(0,0,1,"13").is_err());
        wb.sheets[0].unlocked.clear();
        wb.sheets[0].protection_fixed=true;
        assert!(export(&wb,true).is_err());
    }

    #[test]
    fn input_exceptions_do_not_unlock_other_cells_with_the_same_style(){
        let mut wb=Workbook::new();
        wb.set_input(0,0,0,"5").unwrap();
        wb.set_input(0,1,0,"=A1*4").unwrap();
        wb.sheets[0].unlocked.push(crate::workbook::Area{sheet:0,r1:0,r2:0,c1:0,c2:1});
        wb.set_sheet_protection(0,true).unwrap();
        for flat in [true,false]{
            let bytes=with_layout(&wb,flat,"F,1193046\nX,0,0,0,2,0").unwrap();
            let mut copy=crate::xlsx::load(&bytes).unwrap().0.wb;
            assert_eq!(copy.sheets[0].input_areas().len(),1);
            copy.set_input(0,0,0,"6").unwrap();
            copy.set_input(0,0,1,"3").unwrap();
            assert!(copy.set_input(0,1,0,"1").is_err());
            assert!(copy.set_input(0,0,2,"2").is_err());
        }
        wb.sheets[0].unlocked[0].r2=100_000;
        assert!(export(&wb,false).is_err());
    }

    #[test]
    fn excel_structure_protection_survives_conversion_without_locking_cells(){
        let mut wb=Workbook::new();
        wb.set_structure_protection(true).unwrap();
        for flat in [true,false] {
            let mut back=crate::xlsx::load(&export(&wb,flat).unwrap()).unwrap().0.wb;
            assert!(back.structure_protected);
            assert!(back.append_blank_sheets(1,"Other").is_err());
            assert!(back.rename_sheet(0,"Other").is_err());
            back.set_input(0,0,0,"42").unwrap();
            back.set_structure_protection(false).unwrap();
            assert!(!crate::xlsx::load(&export(&back,false).unwrap()).unwrap().0.wb.structure_protected);
            back.undo().unwrap();
            assert!(back.structure_protected);
        }
        wb.structure_fixed=true;
        assert!(export(&wb,true).is_err());
    }

    #[test]
    fn excel_bands_escape_literal_fields_and_require_opt_in(){
        let wb=Workbook::new();
        let text="H,0,0,East, R&D <Q>\nH,0,1,{sheet}\nH,0,2,Page {page} of {pages}\nH,0,5,&&P";
        let bytes=with_layout(&wb,false,text).unwrap();
        let copy=crate::xlsx::load(&bytes).unwrap().0.wb;
        assert_eq!(copy.sheets[0].page_bands.as_ref().unwrap(),&["East, R&D <Q>","{sheet}","Page {page} of {pages}","","","&&P"]);
        let clean=crate::xlsx::load(&export(&copy,false).unwrap()).unwrap().0.wb;
        assert!(clean.sheets[0].page_bands.is_none());
        assert!(with_layout(&wb,false,&format!("H,0,3,{}","A".repeat(254))).is_err());
        assert!(with_layout(&wb,false,"H,0,6,Value").is_err());
    }

    #[test]
    fn excel_fit_limits_keep_automatic_axes_and_colour(){
        let mut wb=Workbook::new();
        wb.sheets[0].tab_color=Some(0x11abce);
        for (x,y) in [(1,0),(0,2),(3,4),(0,0)]{
            let bytes=with_layout(&wb,false,&format!("S,0,0,0,100,100,100,100,100,0,{x},{y}")).unwrap();
            let copy=crate::xlsx::load(&bytes).unwrap().0.wb;
            assert_eq!(copy.sheets[0].tab_color,Some(0x11abce));
            assert_eq!(copy.sheets[0].layout_edit.unwrap().fit_axes,[x,y]);
        }
        assert!(with_layout(&wb,false,"S,0,0,0,0,0,0,0,80,0,0,1").is_err());
        assert!(with_layout(&wb,false,"S,0,0,0,0,0,0,0,100,0,1001,0").is_err());
    }

    #[test]
    fn excel_paper_settings_respect_sheet_margins_and_limits(){
        let mut wb=Workbook::new();
        wb.add_sheet("Second").unwrap();
        for paper in 0..=2 {
            let bytes=with_layout(&wb,true,&format!("S,0,{paper},1,110,147,211,105,85,1")).unwrap();
            let copy=crate::xlsx::load(&bytes).unwrap().0.wb;
            let page=copy.sheets[0].layout_edit.unwrap();
            assert_eq!(page.paper,paper);
            assert_eq!(page.margins,[110,147,211,105]);
            assert!(page.across && page.landscape);
            assert_eq!(page.scale,85);
            assert!(copy.sheets[1].layout_edit.is_none());
        }
        for record in ["S,0,0,0,2100,0,0,0,100,1","S,0,1,0,0,0,0,0,401,0","S,0,3,0,0,0,0,0,50,0"]{
            assert!(with_layout(&wb,false,record).is_err());
        }
    }

    #[test]
    fn manual_excel_breaks_are_sorted_unique_and_reversible(){
        let mut wb=Workbook::new();
        wb.set_input(0,9,4,"42").unwrap();
        wb.set_page_break(0,true,7,true).unwrap();
        wb.set_page_break(0,false,2,true).unwrap();
        let bytes=with_layout(&wb,false,"B,0,1,7\nB,0,1,3").unwrap();
        let mut back=crate::xlsx::load(&bytes).unwrap().0.wb;
        assert_eq!(back.page_breaks.len(),3);
        assert_eq!(back.page_breaks.get(&(0,true,3)),Some(&true));
        back.set_page_break(0,true,7,false).unwrap();
        let copy=with_layout(&back,false,"B,0,1,7").unwrap();
        let imported=crate::xlsx::load(&copy).unwrap().0.wb;
        assert!(!imported.page_breaks.contains_key(&(0,true,7)));
        back.undo().unwrap();
        assert_eq!(back.page_breaks.get(&(0,true,7)),Some(&true));
        assert!(with_layout(&wb,false,"B,0,1,0").is_err());
    }

    #[test]
    fn excel_repeated_headings_are_local_to_one_sheet_and_clear_independently(){
        let mut wb=Workbook::new();
        wb.rename_sheet(0,"East, O'Brien").unwrap();
        wb.set_input(0,4,3,"18").unwrap();
        wb.set_print_titles(0,Some((1,3)),Some((0,2))).unwrap();
        let excel=export(&wb,false).unwrap();
        let mut rebuilt=crate::xlsx::load(&excel).unwrap().0.wb;
        assert_eq!(rebuilt.print_titles[&(0,true)],Some((1,3)));
        assert_eq!(rebuilt.print_titles[&(0,false)],Some((0,2)));
        rebuilt.set_print_titles(0,Some((0,0)),None).unwrap();
        let out=export(&rebuilt,true).unwrap();
        let back=crate::xlsx::load(&out).unwrap().0.wb;
        assert!(!back.print_titles.contains_key(&(0,true)));
        assert_eq!(back.print_titles[&(0,false)],Some((0,2)));
    }

    #[test]
    fn sheet_print_names_keep_order_and_quoted_separators(){
        use crate::workbook::Area;
        let mut wb=Workbook::new();
        wb.rename_sheet(0,"Sales, O'Brien").unwrap();
        wb.add_sheet("Other").unwrap();
        wb.set_input(0,0,0,"42").unwrap();
        let first=Area{sheet:0,r1:5,c1:3,r2:6,c2:5};
        let second=Area{sheet:0,r1:0,c1:0,r2:2,c2:1};
        wb.set_print_areas(0,&[first,second]).unwrap();
        wb.set_print_area(1,Some(Area{sheet:1,..second})).unwrap();
        let data=export(&wb,false).unwrap();
        let mut copy=crate::xlsx::load(&data).unwrap().0.wb;
        assert!(copy.print_areas.get(&0).copied().flatten()==Some(first));
        assert!(copy.extra_print_areas[&0]==[second]);
        assert_eq!(copy.print_areas[&1].unwrap().sheet,1);
        copy.set_print_areas(0,&[]).unwrap();
        let file=export(&copy,true).unwrap();
        let again=crate::xlsx::load(&file).unwrap().0.wb;
        assert!(!again.print_areas.contains_key(&0));
        assert_eq!(again.print_areas[&1].unwrap().sheet,1);
    }

    #[test]
    fn excel_predicate_rebases_a_fragmented_selection_without_executing_unknown_functions(){
        use crate::workbook::{Area,ValidationRule};
        let mut wb=Workbook::new();
        let mut rule=ValidationRule::reference(None);
        rule.condition="is-true-formula([.B1]>[.$A1])".to_string();
        rule.base=Some((0,0,1));
        let rect=Area{sheet:0,r1:0,c1:1,r2:259,c2:1};
        wb.set_validation_rule(rect,rule).unwrap();
        wb.set_validation(Area{r2:0,..rect},"").unwrap();
        let data=with_layout(&wb,false,"V\n").unwrap();
        let doc=String::from_utf8(zip::Zip::open(&data).unwrap().read("xl/worksheets/sheet1.xml",100000).unwrap().unwrap()).unwrap();
        assert!(doc.contains("B2&gt;$A2") && doc.contains("B258&gt;$A258"));
        let back=crate::xlsx::load(&data).unwrap().0.wb;
        assert_eq!(back.validations.len(),259);
        let from_ods=crate::ods::load(&crate::ods::try_save(&wb).unwrap()).unwrap().wb;
        assert!(with_layout(&from_ods,false,"V\n").is_ok());
        for unsupported in ["RAND()>0","[.C1]+UNKNOWN(1)"] {
            assert!(validation_expression(&wb,0,Some((0,0,1)),(0,1),unsupported).is_none());
        }
    }

    #[test]
    fn dropdown_sources_keep_workbook_names_and_fixed_column_references() {
        use crate::workbook::Area;
        let mut wb=Workbook::new();
        let area=Area{sheet:0,r1:0,c1:0,r2:2,c2:0};
        wb.define_name("Allowed",area);
        assert_eq!(list_source(&wb,0,"Allowed").as_deref(),Some("Allowed"));
        assert_eq!(list_source(&wb,0,"[.$A$1:.$A$3]").as_deref(),Some("$A$1:$A$3"));
        assert!(list_source(&wb,0,"[.$A$1:.$B$3]").is_none());
        assert!(list_source(&wb,0,"[.A1:.A3]").is_none());
        let b=Area{sheet:0,r1:0,c1:1,r2:0,c2:1};
        wb.set_validation(b,"cell-content-is-in-list([.$A$1:.$A$3])").unwrap();
        wb.set_validation(Area{c1:2,c2:2,..b},"cell-content-is-in-list(Allowed)").unwrap();
        let bytes=with_layout(&wb,false,"V\n").unwrap();
        assert_eq!(crate::xlsx::load(&bytes).unwrap().0.wb.validations.len(),2);
    }

    #[test]
    fn temporal_validation_keeps_calendar_and_clock_expressions_in_excel(){
        use crate::workbook::Area;
        let mut wb=Workbook::new();
        let a=Area{sheet:0,r1:0,r2:0,c1:0,c2:0};
        wb.set_validation(a,"cell-content-is-date() and cell-content-is-between(DATE(2024;2;29);DATE(2024;3;2))").unwrap();
        wb.set_validation(Area{c1:1,c2:1,..a},"cell-content-is-time() and cell-content()>=TIME(9;5;10)").unwrap();
        let bytes=with_layout(&wb,false,"V\n").unwrap();
        let parts=zip::Zip::open(&bytes).unwrap();
        let text=String::from_utf8(parts.read("xl/worksheets/sheet1.xml",100000).unwrap().unwrap()).unwrap();
        assert!(text.contains("DATE(2024,2,29)") && text.contains("TIME(9,5,10)"));
        assert_eq!(crate::xlsx::load(&bytes).unwrap().0.wb.validations.len(),2);
        assert_eq!(temporal_limit(&wb,"time","0.5").unwrap(),"0.5");
        assert!(temporal_limit(&wb,"time","1.1").is_none());
        assert!(temporal_limit(&wb,"date","TIME(1;2;3)").is_none());
    }

    #[test]
    fn validation_copy_handles_fixed_rules_and_refuses_ambiguous_literal_lists(){
        use crate::workbook::{Area,ValidationRule,ValidationAlert};
        let mut wb=Workbook::new();
        let cells=Area{sheet:0,r1:0,r2:2,c1:1,c2:1};
        let mut rule=ValidationRule::reference(None);
        rule.condition="cell-content-is-whole-number() and cell-content-is-between(1,10)".into();
        rule.alert=ValidationAlert::Warning;
        rule.message="Choose 1 & up".into();
        rule.help_title="Score".into();
        rule.help_text="Enter a value".into();
        rule.show_help=true;
        wb.set_validation_rule(cells,rule).unwrap();
        let file=with_layout(&wb,false,"V\n").unwrap();
        let mut back=crate::xlsx::load(&file).unwrap().0.wb;
        let saved=&back.validations[&crate::workbook::cell_key(0,2,1)];
        assert_eq!(saved.alert.symbol(),"warning");
        assert_eq!(saved.message,"Choose 1 & up");
        assert_eq!(saved.help_title,"Score");
        assert!(saved.show_help && saved.allow_empty);
        crate::ods::adopt_excel_rules(&mut back);
        assert!(with_layout(&back,false,"N\nV\n").is_ok());
        let file=crate::ods::try_save(&wb).unwrap();
        let mut reopened=crate::ods::load(&file).unwrap().wb;
        let excel=with_layout(&reopened,true,"V\n").unwrap();
        let loaded=crate::xlsx::load(&excel).unwrap().0.wb;
        assert_eq!(loaded.validations.len(),3);
        assert_eq!(loaded.validations.values().next().unwrap().help_text,"Enter a value");
        reopened.set_validation(cells,"cell-content-is-in-list(\"a,b\";\"c\")").unwrap();
        assert!(with_layout(&reopened,false,"V\n").is_err());
        assert!(export(&reopened,false).is_ok());
    }

    #[test]
    fn excel_classic_notes_are_opt_in_and_preserve_blank_cells_and_edits(){
        let mut wb=Workbook::new();
        wb.set_input(0,0,0,"=6*7").unwrap();
        wb.comment(0,0,0,"calculated\namount & <value>").unwrap();
        wb.comment(0,2,1,"blank").unwrap();
        let plain=export(&wb,false).unwrap();
        assert!(!zip::Zip::open(&plain).unwrap().names().any(|p|p.contains("comments")));
        for flat in [false,true] {
            let annotated=with_layout(&wb,flat,"N\n").unwrap();
            let mut copy=crate::xlsx::load(&annotated).unwrap().0.wb;
            assert_eq!(copy.imported_notes.len(),2);
            assert_eq!(copy.imported_notes[&0].text,"calculated\namount & <value>");
            copy.imported_notes.get_mut(&0).unwrap().author="A & B".into();
            crate::ods::adopt_excel_notes(&mut copy);
            assert_eq!(copy.navigation_notes().0.len(),2);
            copy.comment(0,0,0,"updated").unwrap();
            copy.comment(0,2,1,"").unwrap();
            let changed=with_layout(&copy,flat,"N\n").unwrap();
            let final_book=crate::xlsx::load(&changed).unwrap().0.wb;
            assert_eq!(final_book.imported_notes.len(),1);
            assert_eq!(final_book.imported_notes[&0].author,"A & B");
            assert_eq!(final_book.imported_notes[&0].text,"updated");
            assert!(matches!(final_book.value_at(0,0,0),Value::Num(n) if n==42.));
        }
    }

    #[test]
    fn excel_rows_merge_cell_and_layout_streams_without_duplicates() {
        let mut book=Workbook::new();
        book.set_input(0,1,0,"5").unwrap();
        book.set_input(0,1,1,"9").unwrap();
        book.set_input(0,4,0,"=SUM(A2:B2)").unwrap();
        let file=with_layout(&book,false,"R,0,0,3,3000,1\nR,0,5,6,1800,0").unwrap();
        let z=zip::Zip::open(&file).unwrap();
        let xml=String::from_utf8(z.read("xl/worksheets/sheet1.xml",100000).unwrap().unwrap()).unwrap();
        assert_eq!(xml.matches("<row ").count(),5);
        assert_eq!(xml.matches("hidden=\"1\"").count(),3);
        let wb=crate::xlsx::load(&file).unwrap().0.wb;
        assert_eq!(wb.heights.get(&(0,2)),Some(&30));
        assert_eq!(wb.heights.get(&(0,5)),Some(&18));
        assert_eq!(wb.override_row_hidden(0,1),Some(true));
        assert!(matches!(wb.value_at(0,4,0),Value::Num(n) if n==14.));
        assert!(with_layout(&book,false,"R,0,0,2,0,1\nR,0,1,3,0,0").is_err());
        assert!(with_layout(&book,false,"R,0,2,1048577,0,1").is_err());
    }

    #[test]
    fn column_layout_handles_empty_columns_and_is_stable_under_excel_round_trips() {
        let mut wb=Workbook::new();
        wb.add_sheet("Second").unwrap();
        wb.set_input(0,0,0,"11").unwrap();
        wb.widths.insert((0,4),157);
        wb.set_column_visibility(0,4,4,true).unwrap();
        let data=with_layout(&wb,false,"C,1,12,134,1\nC,0,7,0,1").unwrap();
        let (loaded,_)=crate::xlsx::load(&data).unwrap();
        assert_eq!(loaded.wb.widths.get(&(1,12)),Some(&134));
        assert_eq!(loaded.wb.widths.get(&(0,4)),Some(&157));
        for key in [(0,4),(1,12),(0,7)] {assert!(loaded.wb.imported_hidden_columns.contains_key(&key));}
        let back=export(&loaded.wb,true).unwrap();
        let (again,_)=crate::xlsx::load(&back).unwrap();
        assert_eq!(again.wb.widths,loaded.wb.widths);
        assert_eq!(again.wb.imported_hidden_columns,loaded.wb.imported_hidden_columns);
        for invalid in ["C,2,0,15,1","C,0,1024,50,0","C,1,0,99,2","C,1,0,30000,0"] {
            assert!(with_layout(&wb,false,invalid).is_err());
        }
    }

    #[test]
    fn xlsx_tab_colours_are_separate_per_sheet_and_do_not_expose_hidden_tabs() {
        let mut wb=Workbook::new();
        wb.add_sheet("Notes").unwrap();
        wb.set_tab_color(0,Some(0x0a633f)).unwrap();
        wb.set_tab_color(1,Some(0x1155ee)).unwrap();
        wb.set_tab_hidden(1,true).unwrap();
        for flat in [false,true] {
            let file=export(&wb,flat).unwrap();
            let (loaded,_)=crate::xlsx::load(&file).unwrap();
            let mut copy=loaded.wb;
            assert_eq!(copy.sheets[0].tab_color,Some(0x0a633f));
            assert_eq!(copy.sheets[1].tab_color,Some(0x1155ee));
            assert!(copy.sheets[1].tab_hidden);
            copy.set_tab_color(1,None).unwrap();
            assert_eq!(crate::xlsx::load(&export(&copy,flat).unwrap()).unwrap().0.wb.sheets[1].tab_color,None);
            copy.undo().unwrap();
            let ods=crate::ods::try_save(&copy).unwrap();
            let saved=crate::ods::load(&ods).unwrap().wb;
            assert!(saved.sheets[1].tab_hidden);
            assert_eq!(saved.sheets[1].tab_color,Some(0x1155ee));
        }
    }

    #[test]
    fn excel_sheet_states_do_not_change_order_or_break_hidden_references() {
        let mut wb=Workbook::new();
        wb.add_sheet("Summary").unwrap();
        wb.add_sheet("Private").unwrap();
        wb.set_input(0,0,0,"6").unwrap();
        wb.set_input(2,0,0,"7").unwrap();
        wb.set_input(1,0,0,"=Sheet1.A1*Private.A1").unwrap();
        wb.set_tab_hidden(0,true).unwrap();
        wb.set_tab_hidden(2,true).unwrap();
        wb.sheets[2].excel_very_hidden=true;
        for values in [false,true] {
            let file=export(&wb,values).unwrap();
            let (loaded,_)=crate::xlsx::load(&file).unwrap();
            let mut imported=loaded.wb;
            assert!(imported.sheets[0].tab_hidden && !imported.sheets[1].tab_hidden);
            assert!(imported.sheets[2].tab_hidden && imported.sheets[2].excel_very_hidden);
            assert!(matches!(imported.value_at(1,0,0),Value::Num(n) if n==42.));
            assert!(imported.set_tab_hidden(1,true).is_err());
            imported.set_tab_hidden(0,false).unwrap();
            imported.undo().unwrap();
            let ods=crate::ods::try_save(&imported).unwrap();
            let back=crate::ods::load(&ods).unwrap().wb;
            assert!(back.sheets[0].tab_hidden && back.sheets[2].tab_hidden);
            assert!(!back.sheets[2].excel_very_hidden);
        }
        wb.sheets[1].tab_hidden=true;
        assert!(export(&wb,true).is_err());
    }

    #[test]
    fn xlsx_export_recovers_live_formulas_and_literal_text() {
        let mut wb=Workbook::new();
        wb.rename_sheet(0,"Sales & costs").unwrap();
        wb.set_input(0,0,0,"8").unwrap();
        wb.set_input(0,1,0,"'=untrusted text").unwrap();
        wb.set_input(0,0,1,"=IF(A1>0;A1*4;0)").unwrap();
        let data=export(&wb,false).unwrap();
        let (mut result,_)=crate::xlsx::load(&data).unwrap();
        assert_eq!(result.wb.input_text(0,1,0),"'=untrusted text");
        result.wb.set_input(0,0,0,"10").unwrap();
        assert!(matches!(result.wb.value_at(0,0,1),Value::Num(n) if n==40.0));
        wb.set_input(0,2,0,"=BASE(32;8)").unwrap();
        assert!(export(&wb,false).is_err());
        assert!(export(&wb,true).is_ok());
    }
}
