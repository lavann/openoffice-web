//! Produce a separate ODS whose sensitive calls use ordinary worksheet formulas.
//! The editing session, its undo history and the normal Save path are untouched.
use crate::formula::{self, CRef, Expr, F, Moved, ABS_COL, ABS_ROW, ABS_SHEET, SAME_SHEET};
use crate::ods::{self, Original};
use crate::value::{Fmt, Value};
use crate::workbook::{Cell, Workbook};

const MAX_CALLS: u32 = 200;
fn convertible(f: F) -> bool {
    matches!(f, F::BesselK | F::OddFPrice | F::OddFYield)
}

pub(crate) fn profile_features(wb: &Workbook) -> (bool,bool) {
    let (mut copy,mut tables)=(false,false);
    for f in &wb.formulas {
        let (mut convertible_call,mut table)=(false,false);
        f.expr.walk(&mut |e| {
            if let Expr::Func(kind,args)=e {
                convertible_call |= convertible(*kind);
                table |= *kind==F::Table && args.len()==3 && f.sheet==0;
            }
        });
        if (convertible_call || table) && matches!(wb.cell(f.sheet, f.row, f.col), Some(Cell::Formula(i))
            if std::ptr::eq(&wb.formulas[*i as usize], f)) {
            copy |= convertible_call;
            tables |= table;
            if copy && tables {break;}
        }
    }
    (copy,tables)
}

struct CopyBuilder<'a> {
    wb: &'a mut Workbook,
    helper: u16,
    calls: u32,
}

impl CopyBuilder<'_> {
    fn write(&mut self, col: u32, line: u32, input: &str) -> Result<(), String> {
        self.wb.set_deferred(self.helper, line - 1, col, input)?;
        if input.starts_with('=') {
            let Some(Cell::Formula(index)) = self.wb.cell(self.helper, line - 1, col)
                else {return Err("Could not create the calculation sheet.".into())};
            let formula = &self.wb.formulas[*index as usize];
            if formula.src.is_some() || formula.expr.has_unsupported() {
                return Err("Cannot represent this formula on the calculation sheet.".into());
            }
        }
        Ok(())
    }

    // Make previously local references point to their original sheet.
    // A relative address keeps its original coordinates, not the helper's.
    fn input(&mut self, col: u32, line: u32, expr: &Expr, home: u16) -> Result<(), String> {
        let mut unsafe_move = expr.is_volatile() || expr.has_unsupported();
        expr.walk(&mut |part| {
            unsafe_move |= matches!(part,
                Expr::Func(F::Indirect | F::Current | F::Style | F::Dde | F::CellInfo, _)
                | Expr::Array(_) | Expr::Missing);
            if let Expr::Func(F::Row | F::Column | F::SheetNo, args) = part {
                unsafe_move |= args.is_empty();
            }
        });
        if unsafe_move {
            return Err("Use stable numeric inputs or explicit cell references for this copy.".into());
        }
        let qualify = |reference:&CRef| {
            let mut r = *reference;
            if r.sheet == SAME_SHEET { r.sheet = home as i32; }
            r.flags |= ABS_SHEET | ABS_ROW | ABS_COL;
            r
        };
        let adjusted = formula::rewrite(expr, &mut |a,b| Moved::To(qualify(a), qualify(b)))
            .unwrap_or_else(|| expr.clone());
        self.wb.put_formula(self.helper, line-1, col, adjusted, None, Fmt::General, None);
        Ok(())
    }

    // K_n(x) = integral from 0 to infinity of exp(-x cosh t) cosh(n t) dt.
    // Pair the exponents before evaluation to avoid overflow in cosh(n t).
    // Evaluate the even integrand at the midpoints of equal panels and
    // retain cell references so edits in the receiving spreadsheet recalculate.
    fn bessel_k(&mut self, col:u32, args:&[Expr], home:u16) -> Result<u32,String> {
        if args.len()!=2 {return Err("BESSELK needs two inputs.".into());}
        self.input(col,2,&args[0],home)?;
        self.input(col,3,&args[1],home)?;
        let c = formula::col_name(col);
        self.write(col,4,&format!("=INT({c}3)"))?;
        self.write(col,5,&format!("=(LN(2*({c}4+80)/{c}2)+2)/256"))?;
        self.write(col,6,&format!("=IF(AND({c}2>=0.000001;{c}2<=100;{c}4>=0;{c}4<=50);SUM({c}7:{c}262)*{c}5;BESSELK({c}2;{c}3))"))?;
        for i in 0..256 {
            let t = format!("({i}.5*{c}5)");
            let z = format!("{c}2*COSH({t})");
            self.write(col, 7+i, &format!("=(EXP({c}4*{t}-{z})+EXP(-{c}4*{t}-{z}))/2"))?;
        }
        Ok(6)
    }

    // A single column per call. Rows 2..10 contain the user arguments;
    // rows 11..16 describe the coupon schedule. PV evaluates the ordinary
    // payments after the first coupon, then we discount to settlement.
    fn odd_first(&mut self, col:u32, args:&[Expr], home:u16, inverse:bool) -> Result<u32,String> {
        if !(8..=9).contains(&args.len()) {return Err("Invalid first-coupon arguments.".into());}
        for (i,arg) in args.iter().enumerate() {
            self.input(col,i as u32+2,arg,home)?;
        }
        if args.len()==8 {self.write(col,10,"0")?;}
        let c=formula::col_name(col);
        let units=|start:u32| {
            let args=format!("{c}{start};{c}5;{c}9;{c}10");
            format!("=COUPNUM({args})-1+COUPDAYSNC({args})/COUPDAYS({args})")
        };
        self.write(col,11,&format!("=COUPNUM({c}5;{c}3;{c}9;{c}10)"))?;
        self.write(col,12,&units(4))?;
        self.write(col,13,&units(2))?;
        self.write(col,14,&format!("=100*{c}6/{c}9"))?;
        self.write(col,15,&format!("=({c}12-{c}13)*{c}14"))?;
        let valid_quote=if inverse {">0"} else {">=0"};
        self.write(col,16,&format!("=AND({c}4<{c}2;{c}2<{c}5;{c}5<{c}3;{c}6>=0;{c}7{valid_quote};{c}8>0;COUPPCD({c}5;{c}3;{c}9;{c}10)={c}5)"))?;
        let price=|v:&str|format!("({c}12*{c}14+PV(1/{v}-1;{c}11;-{c}14;-{c}8))*{v}^{c}13-{c}15");
        if !inverse {
            self.write(col,18,&format!("=1/(1+{c}7/{c}9)"))?;
            self.write(col,17,&format!("=IF({c}16;{};NA())",price(&format!("{c}18"))))?;
        } else {
            // Solve for the per-period discount factor. Prices increase
            // monotonically. Redemption alone bounds the upper endpoint.
            self.write(col,20,&format!("=MAX(1;(({c}7+{c}15)/{c}8)^(1/({c}11+{c}13)))"))?;
            self.write(col,21,"0")?;
            for i in 0..56 {
                let row=20+4*i;
                let (hi,lo,mid,value)=(row,row+1,row+2,row+3);
                self.write(col,mid,&format!("=({c}{hi}+{c}{lo})/2"))?;
                self.write(col,value,&format!("={}",price(&format!("{c}{mid}"))))?;
                if i==55 {
                    self.write(col,17,&format!("=IF({c}16;{c}9*(1/{c}{mid}-1);NA())"))?;
                } else {
                    self.write(col,row+4,&format!("=IF({c}{value}>{c}7;{c}{mid};{c}{hi})"))?;
                    self.write(col,row+5,&format!("=IF({c}{value}>{c}7;{c}{lo};{c}{mid})"))?;
                }
            }
        }
        Ok(17)
    }

    fn convert(&mut self, expr:&mut Expr, home:u16, address:&str) -> Result<(),String> {
        match expr {
            Expr::Neg(e) | Expr::Plus(e) | Expr::Percent(e) | Expr::Paren(e) => self.convert(e,home,address)?,
            Expr::Bin(_,a,b) | Expr::RangeOp(a,b) => {
                self.convert(a,home,address)?;
                self.convert(b,home,address)?;
            }
            Expr::Func(kind,args) => {
                for child in args.iter_mut() { self.convert(child,home,address)?; }
                if !convertible(*kind) {return Ok(());}
                if self.calls>=MAX_CALLS {return Err("Export up to 200 compatible calls at once.".into());}
                let col=self.calls;
                self.calls+=1;
                self.write(col,1,&format!("'{} · {}",address,formula::func_name(*kind)))?;
                let line=match kind {
                    F::BesselK=>self.bessel_k(col,args,home)?,
                    F::OddFPrice | F::OddFYield=>self.odd_first(col,args,home,*kind==F::OddFYield)?,
                    _=>unreachable!(),
                };
                *expr=Expr::Ref(CRef {sheet:self.helper as i32, col, row:line-1, flags:ABS_SHEET|ABS_ROW|ABS_COL});
            }
            _=>{}
        }
        Ok(())
    }
}

pub fn export(package:Vec<u8>)->Result<Vec<u8>,String>{
    let mut wb=ods::load(&package)?.wb;
    // The equivalent-formula copy always targets the full-precision results.
    wb.set_openoffice_417(false);
    let original=Original {package,sheets:wb.sheets.len()};
    let mut jobs=Vec::new();
    for f in &wb.formulas {
        let mut found=false;
        let mut sheet_count=false;
        f.expr.walk(&mut |e|{
            found |= matches!(e,Expr::Func(kind,_) if convertible(*kind));
            sheet_count |= matches!(e,Expr::Func(F::Sheets,a) if a.is_empty());
        });
        if sheet_count {return Err("A calculation sheet would change SHEETS(). Use normal Save.".into());}
        if !found {continue;}
        if f.src.is_some() || f.expr.has_unsupported() || f.expr.is_volatile() {
            return Err("A formula contains a changing or unsupported input. Use normal Save.".into());
        }
        if jobs.len()>=MAX_CALLS as usize {return Err("Too many formulas for this copy.".into());}
        jobs.push((f.sheet,f.row,f.col,f.fmt,f.expr.clone(),f.value.clone()));
    }
    if jobs.is_empty(){return Err("No formulas need conversion in this workbook.".into());}
    let mut name="HartCalculations".to_string();
    for n in 2.. {
        if wb.sheet_index(&name).is_none(){break;}
        name=format!("HartCalculations{n}");
    }
    let helper=wb.add_sheet(&name)?;
    let mut builder=CopyBuilder {wb:&mut wb,helper,calls:0};
    for (sheet,row,col,fmt,expr,_) in &mut jobs {
        let address=format!("{}.{}{}",builder.wb.sheets[*sheet as usize].name,formula::col_name(*col),*row+1);
        builder.convert(expr,*sheet,&address)?;
        builder.wb.replace_for_copy(*sheet,*row,*col,expr.clone(),*fmt)?;
    }
    wb.recalc_all();
    for (sheet,row,col,_,_,before) in jobs {
        let after=wb.value_at(sheet,row,col);
        let agrees=match (&before,&after) {
            (Value::Num(a), Value::Num(b)) => (a-b).abs()<=1e-10*a.abs().max(1.0),
            _=>ods::same_result(&before,&after),
        };
        if !agrees || matches!(after,Value::Err(_)) {
            return Err(format!("Cannot verify {}{}. Use normal Save.",formula::col_name(col),row+1));
        }
    }
    ods::save_patched(&mut wb,&original)
}
