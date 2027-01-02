use crate::probability;
use crate::formula::{CRef, Expr, Op, F};
use crate::value::{self, err, Fmt, Value};
use crate::workbook::{Area, Cell, Workbook};
use std::cmp::Ordering;
use std::rc::Rc;

thread_local! {
    // CURRENT reads the previous arithmetic operand only within this evaluation.
    static PREVIOUS_OPERAND: std::cell::Cell<Option<f64>>=const {std::cell::Cell::new(None)};
}

const MAX_STRING: usize = 65535;

pub enum Arg {
    V(Value),
    R(Area),
}

pub struct Ctx<'a> {
    pub wb: &'a Workbook,
    pub sheet: u16,
    pub row: u32,
    pub col: u32,
}

// Display format a formula result takes when the file does not say.
pub fn result_fmt(e: &Expr) -> Fmt {
    match e {
        Expr::Func(F::Today | F::Date | F::DateValue | F::EasterSunday | F::CoupNcd | F::CoupPcd, _) => Fmt::Date,
        Expr::Func(F::Now, _) => Fmt::DateTime,
        Expr::Func(F::Time | F::TimeValue, _) => Fmt::Time,
        Expr::Func(F::Irr | F::Mirr | F::Rate | F::Effective | F::Nominal | F::Rri | F::Intrate | F::Disc | F::YieldDisc | F::Yield | F::OddLYield | F::OddFYield | F::YieldMat | F::TBillYield | F::TBillEq, _) => Fmt::Percent,
        Expr::Func(F::CumIpmt | F::CumPrinc | F::Db | F::Ddb | F::Vdb | F::IsPmt, _) => Fmt::Currency,
        Expr::Paren(x) | Expr::Plus(x) => result_fmt(x),
        Expr::Bin(Op::Add | Op::Sub, a, b) => match (result_fmt(a), result_fmt(b)) {
            (Fmt::General, f) | (f, Fmt::General) => f,
            _ => Fmt::General,
        },
        _ => Fmt::General,
    }
}

// The regularised half-gamma integral gives erf and erfc. Use the
// lower series near zero and the upper continued fraction in the tail.
fn error_functions(x: f64) -> (f64, f64) {
    let z = x*x;
    let (lower,upper) = if z > 750.0 {
        (1.0,0.0)
    } else {
        let scale = (-z).exp() * x.abs() / std::f64::consts::PI.sqrt();
        if z < 1.5 {
            let (mut term,mut sum) = (2.0,2.0);
            for k in 1..=80 {
                term *= z / (k as f64 + 0.5);
                sum += term;
                if term <= f64::EPSILON * sum { break; }
            }
            let lower = scale*sum;
            (lower,1.0-lower)
        } else {
            let mut b = z+0.5;
            let (mut c,mut d) = (1e300,1.0/b);
            let mut h = d;
            for k in 1..=160 {
                let i = k as f64;
                let a = i*(0.5-i);
                b += 2.0;
                d = 1.0/(a*d+b);
                c = b+a/c;
                let step = c*d;
                h *= step;
                if (step-1.0).abs() < 2.0*f64::EPSILON { break; }
            }
            let upper = scale*h;
            (1.0-upper,upper)
        }
    };
    if x < 0.0 {(-lower,2.0-upper)} else {(lower,upper)}
}

fn normal_cdf(x:f64)->f64 {
    0.5*error_functions(-x*std::f64::consts::FRAC_1_SQRT_2).1
}

fn normal_quantile(p:f64)->Result<f64,u16>{
    if !(p>0.0 && p<1.0){return Err(err::ILLEGAL_ARGUMENT);}
    if p==0.5 {return Ok(0.0);}
    let tail=p.min(1.0-p);
    let (mut low,mut high)=(-40.0,0.0);
    for _ in 0..64 {
        let mid=(low+high)*0.5;
        if normal_cdf(mid)<tail {low=mid;}else{high=mid;}
    }
    Ok(if p>0.5 { -high }else{ high })
}

// OpenFormula ASC/JIS conversion. Voiced katakana can correspond to two
// half-width characters. Do not normalise unrelated text.
fn convert_width(source:&str, full:bool)->String {
    const KANA:&str="。「」、・ヲァィゥェォャュョッーアイウエオカキクケコサシスセソタチツテトナニヌネノハヒフヘホマミムメモヤユヨラリルレロワン゛゜";
    const VOICED:&str="ガギグゲゴザジズゼゾダヂヅデドバビブベボヴ";
    const SIMPLE:&str="カキクケコサシスセソタチツテトハヒフヘホウ";
    const SEMI:&str="パピプペポ";
    const H:&str="ハヒフヘホ";
    let mut input=source.chars().peekable();
    let mut out=String::new();
    let lookup=|from:&str,to:&str,c|from.chars().position(|v|v==c).and_then(|i|to.chars().nth(i));
    while let Some(ch)=input.next() {
        if full {
            let mut converted=match ch {
                '"'=>'”', '\\'=>'￥','\u{60}'=>'‘','\''=>'’','!'..='~'=>char::from_u32(ch as u32+0xfee0).unwrap(),
                '｡'..='ﾟ'=>KANA.chars().nth(ch as usize-0xff61).unwrap_or(ch),
                _=>ch,
            };
            if ('｡'..='ﾟ').contains(&ch) {
                let combined=match input.peek() {
                    Some('ﾞ')=>lookup(SIMPLE,VOICED,converted),
                    Some('ﾟ')=>lookup(H,SEMI,converted),
                    _=>None,
                };
                if let Some(value)=combined {input.next();converted=value;}
            }
            out.push(converted);
        } else {
            let (base,accent)=if let Some(base)=lookup(VOICED,SIMPLE,ch) {(base,Some('ﾞ'))}
                else if let Some(base)=lookup(SEMI,H,ch) {(base,Some('ﾟ'))} else {(ch,None)};
            out.push(match base {
                '”'=>'"', '￥'=>'\\','‘'=>'\u{60}','’'=>'\'',
                '！'..='～'=>char::from_u32(base as u32-0xfee0).unwrap(),
                _=>KANA.chars().position(|c|c==base).and_then(|i|char::from_u32(0xff61+i as u32)).unwrap_or(base),
            });
            if let Some(mark)=accent {out.push(mark);}
        }
    }
    out
}

fn legacy_bytes(c:char)->usize {
    if matches!(c as u32,0x1100..=0x11ff|0x2e80..=0xa4cf|0xac00..=0xd7af|0xf900..=0xfaff|
        0xfe30..=0xfe6f|0xff01..=0xff60|0xffe0..=0xffe6|0x20000..=0x3fffd){2}else{c.len_utf16()}
}

// The OpenOffice 4.1.17 profile uses the two polynomial regions in
// Abramowitz & Stegun, Handbook of Mathematical Functions, 9.8.5–9.8.8.
// Use the existing I series in the near region, then the integer recurrence.
fn legacy_bessel_k(x: f64, n: usize) -> Result<f64, u16> {
    fn poly(t: f64, coefficients: [f64; 7]) -> f64 {
        coefficients.iter().rev().fold(0.0, |v, c| v * t + c)
    }
    let (mut prev, mut cur) = if x <= 2.0 {
        let t = x * x / 4.0;
        let log = (x / 2.0).ln();
        let a = poly(t, [-0.57721566, 0.42278420, 0.23069756, 0.03488590,
                        0.00262698, 0.00010750, 0.00000740]);
        let b = poly(t, [1.0, 0.15443144, -0.67278579, -0.18156897,
                        -0.01919402, -0.00110404, -0.00004686]);
        (a - log * bessel(F::BesselI, x, 0.0)?, b / x + log * bessel(F::BesselI, x, 1.0)?)
    } else {
        let scale = (-x).exp() / x.sqrt();
        let t = 2.0 / x;
        (scale * poly(t, [1.25331414, -0.07832358, 0.02189568, -0.01062446,
                          0.00587872, -0.00251540, 0.00053208]),
         scale * poly(t, [1.25331414, 0.23498619, -0.03655620, 0.01504268,
                          -0.00780353, 0.00325614, -0.00068245]))
    };
    if n == 0 { return Ok(prev); }
    for i in 1..n {
        (prev, cur) = (cur, prev + (2.0 * i as f64 / x) * cur);
    }
    if cur.is_finite() { Ok(cur) } else { Err(err::ILLEGAL_FP) }
}

fn bessel(kind:F, x:f64, order:f64)->Result<f64,u16>{
    use F::*;
    let n=order.trunc();
    if n<0.0 || (matches!(kind,BesselK|BesselY) && x<=0.0){return Err(err::ILLEGAL_ARGUMENT);}
    if n>512.0 || x.abs()>4096.0 {return Err(err::NO_CONVERGENCE);}
    if x==0.0 {return Ok(if n==0.0 {1.0}else{0.0});}
    let odd=n as u32%2==1;
    let sign=if x<0.0 && odd {-1.0}else{1.0};
    let x=x.abs();
    if kind==BesselI || kind==BesselJ && x<10.0 {
        let mut term=(n*(x/2.0).ln()-probability::log_gamma(n+1.0)).exp();
        let mut sum=term;
        let ratio=if kind==BesselI {x*x/4.0}else{-x*x/4.0};
        for i in 1..=2048 {
            let k=i as f64;
            term*=ratio/(k*(n+k));
            sum+=term;
            if !sum.is_finite(){return Err(err::ILLEGAL_FP);}
            if term.abs()<=sum.abs()*1e-16 {return Ok(sign*sum);}
        }
        return Err(err::NO_CONVERGENCE);
    }
    // Integral representations for integer order. Stop after the decaying
    // contribution has fallen below the precision of the worksheet result.
    let pi=std::f64::consts::PI;
    let integrate=|limit:f64,steps:usize,fun:&dyn Fn(f64)->f64|->Result<f64,u16>{
        let mut count=steps.next_power_of_two().max(32);
        let mut previous=f64::NAN;
        while count<=65536 {
            let h=limit/count as f64;
            let mut sum=fun(0.0)+fun(limit);
            for i in 1..count {sum+=fun(i as f64*h)*if i%2==0 {2.0}else{4.0};}
            let result=sum*h/3.0;
            if !result.is_finite(){return Err(err::ILLEGAL_FP);}
            if (previous-result).abs()<=1e-13*result.abs().max(1.0){return Ok(result);}
            previous=result;
            count*=2;
        }
        Err(err::NO_CONVERGENCE)
    };
    let steps=((x+n)*2.0) as usize+32;
    if kind==BesselJ {return Ok(sign*integrate(pi,steps,&|t|(x*t.sin()-n*t).cos())?/pi);}
    let mut end=1.0_f64;
    while end<710.0 && n*end-x*end.sinh()>-44.0 {end+=1.0;}
    if kind==BesselK {
        return integrate(end,64,&|t|{
            let z=x*t.cosh();
            0.5*((n*t-z).exp()+(-n*t-z).exp())
        });
    }
    let waves=integrate(pi,steps,&|t|(x*t.sin()-n*t).sin())?;
    let decay=integrate(end,64,&|t|{
        let z=x*t.sinh();
        (n*t-z).exp()+(if odd {-1.0}else{1.0})*(-n*t-z).exp()
    })?;
    Ok((waves-decay)/pi)
}

fn euro_rate(code:&str)->Option<(f64,f64)> {
    Some(match code {
        "EUR"=>(1.0,2.0),"ATS"=>(13.7603,2.0),"BEF"|"LUF"=>(40.3399,0.0),
        "DEM"=>(1.95583,2.0),"ESP"=>(166.386,0.0),"FIM"=>(5.94573,2.0),
        "FRF"=>(6.55957,2.0),"IEP"=>(0.787564,2.0),"ITL"=>(1936.27,0.0),
        "NLG"=>(2.20371,2.0),"PTE"=>(200.482,2.0),"GRD"=>(340.750,2.0),
        "SIT"=>(239.640,2.0),"MTL"=>(0.429300,2.0),"CYP"=>(0.585274,2.0),
        "SKK"=>(30.126,2.0),"EEK"=>(15.6466,2.0),"LVL"=>(0.702804,2.0),
        "LTL"=>(3.4528,2.0), _=>return None,
    })
}

fn unit_scale(name:&str)->Option<(u8,f64,f64)>{
    // Each dimension uses one common unit. Temperature is affine.
    fn base(s:&str)->Option<(u8,f64,f64)>{
        let (k,factor)=match s {
            "m"=>(0,1.0),"in"=>(0,0.0254),"ft"=>(0,0.3048),"yd"=>(0,0.9144),"mi"=>(0,1609.344),
            "Nmi"=>(0,1852.0),"ang"=>(0,1e-10),"Pica"=>(0,0.0254/72.0),"ly"=>(0,9.4607304725808e15),
            "g"=>(1,1.0),"lbm"=>(1,453.59237),"ozm"=>(1,28.349523125),"u"=>(1,1.6605390666e-24),
            "stone"=>(1,6350.29318),"ton"=>(1,907184.74),
            "s"|"sec"=>(2,1.0),"mn"|"min"=>(2,60.0),"hr"=>(2,3600.0),"day"=>(2,86400.0),"yr"=>(2,31557600.0),
            "l"|"L"|"lt"=>(3,1.0),"gal"=>(3,3.785411784),"qt"=>(3,0.946352946),"pt"|"us_pt"=>(3,0.473176473),
            "uk_pt"=>(3,0.56826125),"cup"=>(3,0.2365882365),"oz"=>(3,0.0295735295625),
            "tbs"=>(3,0.01478676478125),"tsp"=>(3,0.00492892159375),"m3"|"m^3"=>(3,1000.0),
            "Pa"=>(4,1.0),"atm"|"at"=>(4,101325.0),"mmHg"=>(4,133.322387415),"psi"=>(4,6894.757293168),
            "N"=>(5,1.0),"dyn"|"dy"=>(5,1e-5),"lbf"=>(5,4.44822161526),
            "J"=>(6,1.0),"e"=>(6,1e-7),"cal"=>(6,4.1868),"c"=>(6,4.184),"Wh"|"wh"=>(6,3600.0),
            "BTU"|"btu"=>(6,1055.05585262),"W"|"w"=>(7,1.0),"HP"|"h"=>(7,745.69987158),
            "T"=>(8,1.0),"ga"=>(8,1e-4),"m2"|"m^2"=>(9,1.0),"ha"=>(9,10000.0),
            "m/s"=>(10,1.0),"mph"=>(10,0.44704),"kn"=>(10,1852.0/3600.0),
            "bit"=>(11,1.0),"byte"=>(11,8.0),
            "K"|"kel"=>(12,1.0),"C"|"cel"=>return Some((12,1.0,273.15)),
            "F"|"fah"=>return Some((12,5.0/9.0,459.67*5.0/9.0)),
            _=>return None,
        };
        Some((k,factor,0.0))
    }
    if let Some(v)=base(name) {return Some(v);}
    for (prefix,scale) in [("da",10.0_f64),("Y",1e24),("Z",1e21),("E",1e18),("P",1e15),("T",1e12),
        ("G",1e9),("M",1e6),("k",1e3),("h",100.0),("e",10.0),("d",0.1),("c",0.01),("m",0.001),
        ("u",1e-6),("n",1e-9),("p",1e-12),("f",1e-15),("a",1e-18),("z",1e-21),("y",1e-24)] {
        if let Some(rest)=name.strip_prefix(prefix) {
            if !matches!(rest,"m"|"g"|"s"|"sec"|"l"|"L"|"lt"|"Pa"|"N"|"J"|"Wh"|"W"|"T"|"m2"|"m^2"|"m3"|"m^3"|"m/s"|"bit"|"byte"){continue;}
            let (dim,factor,offset)=base(rest)?;
            let power=match rest {"m2"|"m^2"=>2,"m3"|"m^3"=>3,_=>1};
            return Some((dim,factor*scale.powi(power),offset));
        }
    }
    None
}

fn baht_text(amount:f64)->Result<String,u16>{
    fn write_group(n:u64, out:&mut String){
        let digits=["","หนึ่ง","สอง","สาม","สี่","ห้า","หก","เจ็ด","แปด","เก้า"];
        if n>=1_000_000 {write_group(n/1_000_000,out);out.push_str("ล้าน");}
        for place in (0..6).rev(){
            let digit=((n/10u64.pow(place))%10) as usize;
            if digit==0 {continue;}
            out.push_str(match (place,digit) {
                (1,1)=>"", (1,2)=>"ยี่", (0,1) if n>10=>"เอ็ด", _=>digits[digit],
            });
            out.push_str(["","สิบ","ร้อย","พัน","หมื่น","แสน"][place as usize]);
        }
    }
    if amount.abs()>9e13 {return Err(err::ILLEGAL_ARGUMENT);}
    let units=(amount.abs()*100.0).round() as u64;
    let mut result=String::new();
    if units>0 && amount<0.0 {result.push_str("ลบ");}
    if units==0 {result.push_str("ศูนย์");}
    if units>=100 || units==0 {write_group(units/100,&mut result);result.push_str("บาท");}
    if units%100==0 {result.push_str("ถ้วน");}
    else {write_group(units%100,&mut result);result.push_str("สตางค์");}
    Ok(result)
}

fn approx_eq(a: f64, b: f64) -> bool {
    a == b || (a - b).abs() < a.abs().max(b.abs()) * 3.552713678800501e-15
}

fn truthy(n: f64) -> bool {
    n != 0.0
}

fn num(v: f64) -> Result<Arg, u16> {
    finite(v).map(|v| Arg::V(Value::Num(v)))
}

#[derive(Default)]
struct PairedStats {
    count: usize,
    mean_x: f64,
    mean_y: f64,
    xx: f64,
    yy: f64,
    xy: f64,
}

impl PairedStats {
    fn push(&mut self, x: f64, y: f64) {
        self.count += 1;
        let n = self.count as f64;
        let dx = x - self.mean_x;
        let dy = y - self.mean_y;
        self.mean_x += dx / n;
        self.mean_y += dy / n;
        self.xx += dx * (x - self.mean_x);
        self.yy += dy * (y - self.mean_y);
        self.xy += dx * (y - self.mean_y);
    }
}

fn statistic_number(value: Value) -> Result<f64, u16> {
    match value {
        Value::Num(number) => Ok(number),
        Value::Bool(flag) => Ok(flag as u8 as f64),
        Value::Err(code) => Err(code),
        _ => Err(err::ILLEGAL_ARGUMENT),
    }
}

fn log_response(values: &mut [f64]) -> Result<(), u16> {
    for value in values {
        if *value <= 0.0 {
            return Err(err::ILLEGAL_ARGUMENT);
        }
        *value = value.ln();
    }
    Ok(())
}

fn fit_paired_line(stats: &PairedStats, fit_intercept: bool) -> Result<(f64, f64, f64, f64), u16> {
    let count = stats.count as f64;
    let (xx, xy) = if fit_intercept {
        (stats.xx, stats.xy)
    } else {
        (stats.xx + count * stats.mean_x.powi(2), stats.xy + count * stats.mean_x * stats.mean_y)
    };
    if xx == 0.0 {
        return Err(err::NO_VALUE);
    }
    let slope = finite(xy / xx)?;
    let intercept = if fit_intercept { finite(stats.mean_y - slope * stats.mean_x)? } else { 0.0 };
    Ok((xx, xy, slope, intercept))
}

fn linest_unavailable() -> Value {
    Value::Text("#N/A".into())
}

// Solve the triangular factor stored in the first rows of the predictor columns.
fn solve_upper(columns: &[Vec<f64>], mut right: Vec<f64>) -> Result<Vec<f64>, u16> {
    for row in (0..columns.len()).rev() {
        let known: f64 = (row + 1..columns.len()).map(|col| columns[col][row] * right[col]).sum();
        right[row] = finite((right[row] - known) / columns[row][row])?;
    }
    Ok(right)
}

fn linest_multiple(
    mut columns: Vec<Vec<f64>>, mut ys: Vec<f64>, fit_intercept: bool, verbose: bool,
) -> Result<Vec<Vec<Value>>, u16> {
    let predictors = columns.len();
    let count = ys.len();
    let parameters = predictors + usize::from(fit_intercept);
    if count < parameters {
        return Err(err::ILLEGAL_PARAMETER);
    }
    let mean = |values: &[f64]| if fit_intercept {
        values.iter().sum::<f64>() / count as f64
    } else {
        0.0
    };
    let y_mean = mean(&ys);
    ys.iter_mut().for_each(|y| *y -= y_mean);
    let means: Vec<f64> = columns.iter_mut().map(|column| {
        let x_mean = mean(column);
        column.iter_mut().for_each(|x| *x -= x_mean);
        x_mean
    }).collect();
    let norm = |values: &[f64]| values.iter().fold(0.0_f64, |n, value| n.hypot(*value));
    let norms: Vec<_> = columns.iter().map(|column| norm(column)).collect();
    let total: f64 = ys.iter().map(|y| y * y).sum();

    // Householder QR fits the model without forming the less stable normal equations.
    for (i, initial_norm) in norms.into_iter().enumerate() {
        let (column, remaining) = columns[i..].split_first_mut().unwrap();
        let reflector = &mut column[i..];
        let length = finite(norm(reflector))?;
        if length <= initial_norm * f64::EPSILON * count as f64 {
            return Err(err::NO_VALUE);
        }
        let sign = if reflector[0] < 0.0 { -1.0 } else { 1.0 };
        reflector.iter_mut().for_each(|value| *value /= length);
        reflector[0] += sign;
        let denominator: f64 = reflector.iter().map(|value| value * value).sum();
        let reflect = |target: &mut [f64]| {
            let product: f64 = reflector.iter().zip(target.iter()).map(|(a, b)| a * b).sum();
            let factor = 2.0 * product / denominator;
            for (value, component) in target.iter_mut().zip(reflector.iter()) {
                *value -= factor * component;
            }
        };
        for target in remaining {
            reflect(&mut target[i..]);
        }
        reflect(&mut ys[i..]);
        column[i] = -sign * length;
    }

    let coefficients = solve_upper(&columns, ys[..predictors].to_vec())?;
    let intercept = finite(y_mean - coefficients.iter().zip(&means).map(|(b, x)| b * x).sum::<f64>())?;
    let mut first: Vec<Value> = coefficients.into_iter().rev().map(Value::Num).collect();
    first.push(Value::Num(intercept));
    let mut result = vec![first];
    if !verbose {
        return Ok(result);
    }

    let residual = finite(ys[predictors..].iter().map(|y| y * y).sum())?;
    let residual = if approx_eq(total - residual, total) { 0.0 } else { residual };
    let fitted = finite(total - residual)?.max(0.0);
    let degrees = count - parameters;
    let variance = if degrees == 0 { 0.0 } else { residual / degrees as f64 };
    let standard_error = variance.sqrt();
    let (mut intercept_variance, mut diagonal) = (1.0 / count as f64, vec![0.0; predictors]);
    for col in 0..predictors {
        let mut unit = vec![0.0; predictors];
        unit[col] = 1.0;
        let inverse_column = solve_upper(&columns, unit)?;
        for (item, coefficient) in diagonal.iter_mut().zip(&inverse_column) {
            *item += coefficient * coefficient;
        }
        let projection: f64 = means.iter().zip(inverse_column).map(|(mean, value)| mean * value).sum();
        intercept_variance += projection * projection;
    }
    let mut errors: Vec<Value> = diagonal.into_iter().rev()
        .map(|value| Value::Num(standard_error * value.sqrt())).collect();
    errors.push(if fit_intercept { Value::Num(standard_error * intercept_variance.sqrt()) } else { linest_unavailable() });
    result.push(errors);

    let r_squared = if residual == 0.0 { 1.0 } else { fitted / total };
    let f_value = if variance == 0.0 { linest_unavailable() } else { Value::Num((fitted / predictors as f64) / variance) };
    for values in [
        [Value::Num(r_squared), Value::Num(standard_error)],
        [f_value, Value::Num(degrees as f64)],
        [Value::Num(fitted), Value::Num(residual)],
    ] {
        let mut row = values.to_vec();
        row.resize(predictors + 1, linest_unavailable());
        result.push(row);
    }
    Ok(result)
}

fn days_360(start: (i64, i64, i64), end: (i64, i64, i64), european: bool) -> i64 {
    let (first_year, first_month, first_day) = start;
    let (last_year, last_month, last_day) = end;
    // The US convention also starts a last-of-February interval on day 30.
    let first_day = if first_day == 31
        || (!european && first_month == 2 && first_day == value::days_in_month(first_year, first_month))
    {
        30
    } else {
        first_day
    };
    let last_day = if last_day == 31 && (european || first_day == 30) { 30 } else { last_day };
    (last_year - first_year) * 360 + (last_month - first_month) * 30 + last_day - first_day
}

struct CouponPeriod {
    previous:i64, next:i64, periods:i64, days:f64, elapsed:f64, remaining:f64,
}

// Work back from maturity, preserving month-end contracts and avoiding
// accumulated clipping when a schedule crosses a shorter month.
fn coupon_period(start:(i64,i64,i64),end:(i64,i64,i64),frequency:i64,basis:i64)->Result<CouponPeriod,u16>{
    if start>=end || !matches!(frequency,1|2|4) || !(0..=4).contains(&basis) {return Err(err::ILLEGAL_ARGUMENT);}
    let step=12/frequency;
    let last=end.2==value::days_in_month(end.0,end.1);
    let date=|periods:i64|{
        let index=end.0*12+end.1-1-step*periods;
        let (y,m)=(index.div_euclid(12),index.rem_euclid(12)+1);
        let days=value::days_in_month(y,m);
        (y,m,if last {days}else{days.min(end.2)})
    };
    let mut n=((end.0-start.0)*12+end.1-start.1)/step;
    if date(n)>start {n+=1;}
    let (before,after)=(date(n),date(n-1));
    let day=|(y,m,d)|value::days_from_civil(y,m,d);
    let (previous,next)=(day(before),day(after));
    let days=match basis {1=>(next-previous) as f64,3=>365.0/frequency as f64,_=>360.0/frequency as f64};
    let elapsed=if basis==0||basis==4 {days_360(before,start,basis==4) as f64}else{(day(start)-previous) as f64};
    let remaining=if basis==0||basis==4 {days-elapsed}else{(next-day(start)) as f64};
    Ok(CouponPeriod {previous,next,periods:n,days,elapsed,remaining})
}

fn declining_book_value(cost: f64, salvage: f64, rate: f64, period: f64) -> f64 {
    let whole = period.floor();
    let balance = (cost * (1.0 - rate).powf(whole)).max(salvage);
    balance - (balance * rate).min(balance - salvage) * (period - whole)
}

fn depreciation_before(cost: f64, salvage: f64, life: f64, rate: f64, period: f64) -> f64 {
    if period <= 0.0 || cost <= salvage {
        return 0.0;
    }
    if rate == 0.0 {
        return (cost - salvage) * (period / life);
    }

    let book = |completed: f64| declining_book_value(cost, salvage, rate, completed);
    let straight_line = |completed: f64| {
        let balance = book(completed);
        (balance - salvage) / (life - completed) > (balance * rate).min(balance - salvage)
    };
    let last_full_year = (life - 1.0).floor().min(period.ceil() - 1.0);
    let mut switch = None;
    if last_full_year >= 0.0 && rate < 1.0 {
        // On whole years, the straight-line test is positive on a single interval.
        // Find its peak, then search toward the first year in that interval.
        let decay = -(-rate).ln_1p();
        let peak = if salvage == 0.0 {
            last_full_year
        } else {
            (rate.ln() + cost.ln() - salvage.ln() - decay.ln()) / decay
        };
        let lower_peak = peak.floor().clamp(0.0, last_full_year);
        let mut upper = if straight_line(lower_peak) {
            lower_peak
        } else {
            (lower_peak + 1.0).min(last_full_year)
        };
        if straight_line(upper) {
            let mut lower = -1.0;
            while upper - lower > 1.0 {
                let middle = (lower + (upper - lower) / 2.0).floor();
                if middle <= lower || middle >= upper {
                    break;
                }
                if straight_line(middle) { upper = middle; }
                else { lower = middle; }
            }
            switch = Some(upper);
        }
    }
    let final_year = life.floor();
    if switch.is_none() && final_year < period && straight_line(final_year) {
        switch = Some(final_year);
    }
    if let Some(year) = switch {
        let balance = book(year);
        return cost - balance + (balance - salvage) * ((period - year) / (life - year));
    }
    cost - book(period)
}

fn is_weekday(day: i64) -> bool {
    (day + 3).rem_euclid(7) < 5
}

fn working_days_between(first: i64, last: i64, holidays: &[i64]) -> i64 {
    let days = last - first + 1;
    let weekday_count = days / 7 * 5 + (0..days % 7).filter(|&offset| is_weekday(first + offset)).count() as i64;
    let low = holidays.partition_point(|&day| day < first);
    let high = holidays.partition_point(|&day| day <= last);
    weekday_count - (high - low) as i64
}

// The population is fixed for every selector. Callers sort it once.
fn ordered_sample(function:F, data:&[f64], selector:f64) -> Result<f64,u16> {
    if matches!(function,F::Small | F::Large) {
        let k=selector.floor();
        if k<1.0 || k>data.len() as f64 {return Err(err::ILLEGAL_ARGUMENT);}
        let i=k as usize-1;
        return Ok(if function==F::Small {data[i]} else {data[data.len()-1-i]});
    }
    if data.is_empty() {return Err(err::NO_VALUE);}
    let last=data.len()-1;
    if function==F::PercentRank {
        if selector<data[0] || selector>data[last] {return Err(err::NO_VALUE);}
        if last==0 {return Ok(1.0);}
        let i=data.partition_point(|&x|x<selector);
        let rank=if data[i]==selector {i as f64} else {
            (i-1) as f64 + (selector-data[i-1])/(data[i]-data[i-1])
        };
        return Ok(rank/last as f64);
    }
    let fraction=if function==F::Quartile {selector.floor()/4.0} else {selector};
    if !(0.0..=1.0).contains(&fraction) {return Err(err::ILLEGAL_ARGUMENT);}
    let position=fraction*last as f64;
    let left=position.floor() as usize;
    finite(data[left]+position.fract()*(data[position.ceil() as usize]-data[left]))
}

fn matrix_item(values: &[Vec<Value>], row: usize, col: usize) -> Value {
    matrix_value_at(values, row, col).cloned().unwrap_or(Value::Err(err::NA))
}

fn matrix_value_at(values: &[Vec<Value>], row: usize, col: usize) -> Option<&Value> {
    let row = if values.len() == 1 { 0 } else { row };
    let col = if values[0].len() == 1 { 0 } else { col };
    values.get(row).and_then(|items| items.get(col))
}

fn concatenate_text(left: &str, right: &str) -> Result<Value, u16> {
    if left.len().saturating_add(right.len()) > MAX_STRING {
        return Err(err::STRING_OVERFLOW);
    }
    let mut joined = String::with_capacity(left.len() + right.len());
    joined.push_str(left);
    joined.push_str(right);
    Ok(Value::Text(joined.into()))
}

fn solve_return(flows: &[f64], period: impl Fn(usize) -> f64,
    guess: impl FnOnce() -> Result<f64, u16>,
) -> Result<Arg, u16> {
    if !flows.iter().any(|&n| n < 0.0) || !flows.iter().any(|&n| n > 0.0) {
        return Err(err::ILLEGAL_ARGUMENT);
    }
    let guess = guess()?;
    if guess <= -1.0 {
        return Err(err::ILLEGAL_ARGUMENT);
    }
    let mut scale = 0.0_f64;
    let (mut first, mut last) = (f64::INFINITY, f64::NEG_INFINITY);
    for (index, amount) in flows.iter().enumerate().filter(|&(_, &n)| n != 0.0) {
        scale = scale.max(amount.abs());
        let t = period(index);
        first = first.min(t);
        last = last.max(t);
    }
    // In log(1 + rate), all trial rates stay above -100%.
    solve_log_rate(guess.ln_1p(), f64::exp_m1, err::ILLEGAL_FP, |point| {
        let (mut sum, mut gradient, mut absolute_sum) = (0.0, 0.0, 0.0);
        // Factor out the largest exponential to keep extreme discount terms finite.
        let offset = if point < 0.0 { last } else { first };
        for (index, &amount) in flows.iter().enumerate() {
            if amount == 0.0 {
                continue;
            }
            let distance = offset - period(index);
            let term = amount / scale * (distance * point).exp();
            absolute_sum += term.abs();
            sum += term;
            gradient += distance * term;
        }
        (sum, gradient, absolute_sum)
    })
}

fn solve_log_rate(mut point: f64, rate: impl Fn(f64) -> f64, failure: u16,
    evaluate: impl Fn(f64) -> (f64, f64, f64),
) -> Result<Arg, u16> {
    for _ in 0..100 {
        let (sum, gradient, magnitude) = evaluate(point);
        if magnitude > 0.0 && magnitude.is_finite() && sum.abs() <= magnitude * 1e-12 {
            return num(rate(point));
        }
        if gradient == 0.0 || !gradient.is_finite() {
            break;
        }
        let next = point - (sum / gradient).clamp(-1.0, 1.0);
        if !next.is_finite() {
            break;
        }
        point = next;
    }
    Err(failure)
}

fn solve_annuity_return(initial: f64, rate: impl Fn(f64) -> f64,
    evaluate: impl Fn(f64) -> (f64, f64, f64),
) -> Result<Arg, u16> {
    let converged = |sum: f64, magnitude: f64| magnitude > 0.0 && magnitude.is_finite() && sum.abs() <= magnitude * 1e-14;
    let initial_sum = evaluate(initial).0;
    let (mut left, mut right) = (initial, initial);
    let (mut left_sum, mut right_sum) = (initial_sum, initial_sum);
    let mut distance = 0.01;
    for _ in 0..14 {
        // Search adjoining intervals so a distant root does not steal the
        // solution from the neighborhood of the supplied guess.
        let next_left = initial - distance;
        let next_right = initial + distance;
        let (a, _, a_scale) = evaluate(next_left);
        let (b, _, b_scale) = evaluate(next_right);
        if converged(a, a_scale) { return num(rate(next_left)); }
        if converged(b, b_scale) { return num(rate(next_right)); }
        let crosses = |a: f64, b: f64| a.is_finite() && b.is_finite() && a.is_sign_negative() != b.is_sign_negative();
        let bracket = if crosses(a, left_sum) { Some((next_left, left, a)) }
            else if crosses(right_sum, b) { Some((right, next_right, right_sum)) }
            else { None };
        if let Some((mut low, mut high, mut low_sum)) = bracket {
            let mut point = (low + high) / 2.0;
            for _ in 0..100 {
                let (sum, gradient, magnitude) = evaluate(point);
                if !sum.is_finite() { break; }
                if converged(sum, magnitude) || high - low <= 2.0 * f64::EPSILON {
                    return num(rate(point));
                }
                if crosses(low_sum, sum) { high = point; }
                else { low = point; low_sum = sum; }
                let next = point - sum / gradient;
                point = if next > low && next < high { next } else { (low + high) / 2.0 };
            }
            break;
        }
        (left, right, left_sum, right_sum) = (next_left, next_right, a, b);
        distance *= 2.0;
    }
    solve_log_rate(initial, rate, err::NO_CONVERGENCE, evaluate)
}

// Not-a-number becomes #VALUE!, overflow becomes #NUM!.
fn finite(v: f64) -> Result<f64, u16> {
    if v.is_finite() {
        Ok(v)
    } else if v.is_nan() {
        Err(err::NO_VALUE)
    } else {
        Err(err::ILLEGAL_FP)
    }
}

// Approximates the Unicode collation order the original uses, for ASCII text.
fn collation_weight(c: char) -> u32 {
    const PUNCTUATION: &str = " _-,;:!?.'\"()[]{}@*/\\&#%`^+<=>|~$";
    if let Some(i) = PUNCTUATION.find(c) {
        return i as u32 + 1;
    }
    if c.is_ascii_digit() {
        return 100 + (c as u32 - '0' as u32);
    }
    let lower = c.to_lowercase().next().unwrap_or(c);
    if lower.is_ascii_lowercase() {
        200 + (lower as u32 - 'a' as u32)
    } else {
        1000 + lower as u32
    }
}

pub(crate) fn collate(a: &str, b: &str, case_sensitive: bool) -> Ordering {
    match a.chars().map(collation_weight).cmp(b.chars().map(collation_weight)) {
        // Lower case sorts before upper case when all else is equal.
        Ordering::Equal if case_sensitive => a.chars().map(char::is_uppercase).cmp(b.chars().map(char::is_uppercase)),
        o => o,
    }
}

fn boolean(b: bool) -> Result<Arg, u16> {
    Ok(Arg::V(Value::Bool(b)))
}

fn radix_text(mut n:u64, base:u32, width:usize)->String {
    let mut reversed=Vec::new();
    loop {
        reversed.push(b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ"[(n%base as u64) as usize] as char);
        n/=base as u64;
        if n==0 {break;}
    }
    reversed.resize(width.max(reversed.len()),'0');
    reversed.into_iter().rev().collect()
}

// XML and the UTF-8 workbook cannot store an isolated surrogate.
// Decode only the selected units, substituting U+FFFD at a split pair.
fn utf16_fragment(source: &str, start: usize, count: usize) -> String {
    if source.is_ascii() {
        let from = start.min(source.len());
        return source[from..from + count.min(source.len() - from)].to_owned();
    }
    char::decode_utf16(source.encode_utf16().skip(start).take(count))
        .map(|ch| ch.unwrap_or(char::REPLACEMENT_CHARACTER)).collect()
}

// Offsets in Calc are one-based UTF-16 positions, even though the
// workbook stores UTF-8. A starting offset inside a pair cannot match
// the complete character that began before it.
fn text_position(value: &str, query: &str, start: usize, fold: bool) -> Option<usize> {
    if query.is_empty() { return None; }
    let mut units = 0;
    let mut tail = value;
    while units < start {
        let ch = tail.chars().next()?;
        units += ch.len_utf16();
        tail = &tail[ch.len_utf8()..];
    }
    if !fold {
        let byte = tail.find(query)?;
        return Some(units + tail[..byte].encode_utf16().count() + 1);
    }
    // Lowercasing can expand a character. Count the original positions
    // occupied by the folded prefix, not the positions in the new text.
    let byte = tail.to_lowercase().find(&query.to_lowercase())?;
    let mut folded = 0;
    for ch in tail.chars() {
        folded += ch.to_lowercase().map(char::len_utf8).sum::<usize>();
        if folded > byte { return Some(units + 1); }
        units += ch.len_utf16();
    }
    None
}

fn text(s: String) -> Result<Arg, u16> {
    if s.len() > MAX_STRING {
        Err(err::STRING_OVERFLOW)
    } else {
        Ok(Arg::V(Value::Text(s.into())))
    }
}

fn argc(a: &[Expr], min: usize, max: usize) -> Result<(), u16> {
    if a.len() < min {
        Err(err::PARAMETER_EXPECTED)
    } else if a.len() > max {
        Err(err::ILLEGAL_PARAMETER)
    } else {
        Ok(())
    }
}

fn round_to(x: f64, digits: f64, mode: u8) -> f64 {
    let p = 10f64.powi(digits.clamp(-300.0, 300.0) as i32);
    let y = x * p;
    // Nudge past binary representation noise so 2.675 rounds as the decimal it was typed as.
    let nudge = (y.abs() * 8.9e-16).copysign(y);
    let y = if mode == 1 { y - nudge } else { y + nudge };
    let r = match mode {
        0 => y.round(),
        1 => {
            if y >= 0.0 {
                y.ceil()
            } else {
                y.floor()
            }
        }
        _ => y.trunc(),
    };
    let out = r / p;
    if out.is_finite() {
        out
    } else {
        x
    }
}

enum Crit {
    Num(Op, f64),
    Text(Op, String),
    Pattern(Op, regex::Regex),
}

fn criterion_pattern(text: &str, mode: crate::workbook::CriteriaPattern, whole_cell: bool) -> Option<regex::Regex> {
    use crate::workbook::CriteriaPattern;
    let pattern = match mode {
        CriteriaPattern::RegularExpression if text.contains(
            ['.', '^', '$', '+', '*', '?', '(', ')', '[', ']', '{', '}', '|', '\\'],
        ) => std::borrow::Cow::Borrowed(text),
        CriteriaPattern::Wildcard if text.contains(['*', '?', '~']) => {
            let mut pattern = String::new();
            let mut chars = text.chars().peekable();
            while let Some(c) = chars.next() {
                match c {
                    '*' => pattern.push_str(".*"),
                    '?' => pattern.push('.'),
                    '~' if chars.peek().is_some_and(|c| matches!(c, '*' | '?' | '~')) => {
                        pattern.push_str(&regex::escape(&chars.next().unwrap().to_string()));
                    }
                    _ => pattern.push_str(&regex::escape(&c.to_string())),
                }
            }
            std::borrow::Cow::Owned(pattern)
        }
        _ => return None,
    };
    let delimited;
    let expression = if whole_cell {
        delimited = format!(r"\A(?:{pattern})\z");
        delimited.as_str()
    } else {
        pattern.as_ref()
    };
    regex::RegexBuilder::new(expression)
        .case_insensitive(true)
        .dot_matches_new_line(mode == CriteriaPattern::Wildcard)
        .size_limit(1 << 20)
        .build().ok()
}

fn op_holds(op: Op, o: Ordering) -> bool {
    match op {
        Op::Eq => o == Ordering::Equal,
        Op::Ne => o != Ordering::Equal,
        Op::Lt => o == Ordering::Less,
        Op::Gt => o == Ordering::Greater,
        Op::Le => o != Ordering::Greater,
        Op::Ge => o != Ordering::Less,
        _ => false,
    }
}

fn cmp_num(a: f64, b: f64) -> Ordering {
    if approx_eq(a, b) {
        Ordering::Equal
    } else if a < b {
        Ordering::Less
    } else {
        Ordering::Greater
    }
}

impl<'a> Ctx<'a> {
    // Finalisation: turns the interpreted result into the value stored in the cell.
    pub fn final_value(&self, e: &Expr) -> Value {
        match self.val(e) {
            Value::Empty => Value::Num(0.0),
            Value::Num(n) if !n.is_finite() => Value::Err(finite(n).err().unwrap_or(err::ILLEGAL_FP)),
            v => v,
        }
    }

    fn area(&self, a: &CRef, b: &CRef) -> Arg {
        match self.wb.area(a, b, self.sheet) {
            Some(area) => Arg::R(area),
            None => Arg::V(Value::Err(err::NO_REF)),
        }
    }

    pub fn eval(&self, e: &Expr) -> Arg {
        match e {
            Expr::Num(n) => Arg::V(Value::Num(*n)),
            Expr::Str(s) => Arg::V(Value::Text(s.clone())),
            Expr::Ref(r) => self.area(r, r),
            Expr::Range(a, b) => self.area(a, b),
            Expr::Name(n) => match self.wb.named(n) {
                Some(area) => Arg::R(area),
                None => Arg::V(Value::Err(err::NO_NAME)),
            },
            Expr::Paren(x) | Expr::Plus(x) => self.eval(x),
            Expr::Neg(x) => Arg::V(match self.num(x) {
                Ok(n) => Value::Num(-n),
                Err(e) => Value::Err(e),
            }),
            Expr::Percent(x) => Arg::V(match self.num(x) {
                Ok(n) => Value::Num(n / 100.0),
                Err(e) => Value::Err(e),
            }),
            Expr::Bin(Op::Intersect, a, b) => match (self.range(a), self.range(b)) {
                (Ok(x), Ok(y)) if x.sheet == y.sheet => {
                    let overlap = Area {
                        sheet: x.sheet,
                        r1: x.r1.max(y.r1), r2: x.r2.min(y.r2),
                        c1: x.c1.max(y.c1), c2: x.c2.min(y.c2),
                    };
                    if overlap.r1 > overlap.r2 || overlap.c1 > overlap.c2 {
                        Arg::V(Value::Err(err::NO_CODE))
                    } else {
                        Arg::R(overlap)
                    }
                }
                (Err(code), _) | (_, Err(code)) => Arg::V(Value::Err(code)),
                _ => Arg::V(Value::Err(err::NO_REF)),
            },
            Expr::Bin(Op::Union, _, _) => Arg::V(Value::Err(err::NO_VALUE)),
            Expr::Bin(op, a, b) => Arg::V(match self.binary(*op, a, b) {
                Ok(v) => v,
                Err(e) => Value::Err(e),
            }),
            Expr::RangeOp(a, b) => match (self.eval(a), self.eval(b)) {
                (Arg::R(x), Arg::R(y)) if x.sheet == y.sheet => Arg::R(Area {
                    sheet: x.sheet,
                    r1: x.r1.min(y.r1),
                    c1: x.c1.min(y.c1),
                    r2: x.r2.max(y.r2),
                    c2: x.c2.max(y.c2),
                }),
                (Arg::V(Value::Err(e)), _) | (_, Arg::V(Value::Err(e))) => Arg::V(Value::Err(e)),
                _ => Arg::V(Value::Err(err::NO_REF)),
            },
            Expr::Func(f, args) => match self.call(*f, args) {
                Ok(a) => a,
                Err(e) => Arg::V(Value::Err(e)),
            },
            Expr::Array(raw) => {
                let value = crate::formula::constant_array(raw)
                    .and_then(|rows| rows.into_iter().next()?.into_iter().next())
                    .unwrap_or(Value::Err(err::ILLEGAL_ARGUMENT));
                Arg::V(value)
            }
            Expr::Unknown(..) | Expr::Unsupported(_) => Arg::V(Value::Err(err::NO_NAME)),
            Expr::Missing => Arg::V(Value::Empty),
            Expr::Err(code) => Arg::V(Value::Err(*code)),
        }
    }

    // A single value from an argument; a range is narrowed to the formula's own row or column.
    fn scalar(&self, a: Arg) -> Value {
        match a {
            Arg::V(v) => v,
            Arg::R(area) => {
                if area.is_cell() {
                    self.wb.value_at(area.sheet, area.r1, area.c1)
                } else if area.c1 == area.c2 && self.row >= area.r1 && self.row <= area.r2 {
                    self.wb.value_at(area.sheet, self.row, area.c1)
                } else if area.r1 == area.r2 && self.col >= area.c1 && self.col <= area.c2 {
                    self.wb.value_at(area.sheet, area.r1, self.col)
                } else {
                    Value::Err(err::NO_VALUE)
                }
            }
        }
    }

    fn val(&self, e: &Expr) -> Value {
        self.scalar(self.eval(e))
    }

    fn to_num(&self, v: &Value) -> Result<f64, u16> {
        match v {
            Value::Num(n) => Ok(*n),
            Value::Bool(b) => Ok(*b as u8 as f64),
            Value::Empty => Ok(0.0),
            Value::Err(e) => Err(*e),
            Value::Text(s) => {
                // Only whole numbers (with an optional exponent), ISO dates and times convert.
                let t = s.trim_matches(' ');
                let whole = !t.contains('.');
                value::parse_plain(t, false)
                    .filter(|_| whole)
                    .or_else(|| value::parse_iso_date(t, self.wb.null_date).map(|r| r.0))
                    .or_else(|| value::parse_time(t))
                    .ok_or(err::NO_VALUE)
            }
        }
    }

    fn to_text(&self, v: &Value) -> Result<Rc<str>, u16> {
        match v {
            Value::Text(s) => Ok(s.clone()),
            Value::Num(n) => Ok(value::fmt_precise(*n).into()),
            Value::Bool(b) => Ok((if *b { "1" } else { "0" }).into()),
            Value::Empty => Ok("".into()),
            Value::Err(e) => Err(*e),
        }
    }

    fn num(&self, e: &Expr) -> Result<f64, u16> {
        self.to_num(&self.val(e))
    }

    fn opt_num(&self, a: &[Expr], i: usize, default: f64) -> Result<f64, u16> {
        match a.get(i) {
            None | Some(Expr::Missing) => Ok(default),
            Some(e) => self.num(e),
        }
    }

    fn text(&self, e: &Expr) -> Result<Rc<str>, u16> {
        self.to_text(&self.val(e))
    }

    fn range(&self, e: &Expr) -> Result<Area, u16> {
        match self.eval(e) {
            Arg::R(a) => Ok(a),
            Arg::V(Value::Err(e)) => Err(e),
            Arg::V(_) => Err(err::ILLEGAL_PARAMETER),
        }
    }

    fn compare(&self, a: &Value, b: &Value, case_sensitive: bool) -> Result<Ordering, u16> {
        if let Value::Err(e) = a {
            return Err(*e);
        }
        if let Value::Err(e) = b {
            return Err(*e);
        }
        let is_text = |v: &Value| matches!(v, Value::Text(_));
        Ok(match (is_text(a), is_text(b)) {
            (false, false) => cmp_num(self.to_num(a)?, self.to_num(b)?),
            (true, true) => collate(&self.to_text(a)?, &self.to_text(b)?, case_sensitive),
            (true, false) => {
                if matches!(b, Value::Empty) {
                    collate(&self.to_text(a)?, "", case_sensitive)
                } else {
                    Ordering::Greater
                }
            }
            (false, true) => {
                if matches!(a, Value::Empty) {
                    collate("", &self.to_text(b)?, case_sensitive)
                } else {
                    Ordering::Less
                }
            }
        })
    }

    fn arithmetic(&self, op: Op, x: f64, y: f64) -> Result<f64, u16> {
        let result = match op {
            Op::Add => x + y,
            Op::Sub if approx_eq(x, y) => 0.0,
            Op::Sub => x - y,
            Op::Mul => x * y,
            Op::Div if y == 0.0 => return Err(err::DIV_ZERO),
            Op::Div => x / y,
            Op::Pow if x == 0.0 && y < 0.0 => return Err(err::DIV_ZERO),
            Op::Pow => x.powf(y),
            _ => return Err(err::ILLEGAL_ARGUMENT),
        };
        finite(result)
    }

    fn binary(&self, op: Op, a: &Expr, b: &Expr) -> Result<Value, u16> {
        match op {
            Op::Add | Op::Sub | Op::Mul | Op::Div | Op::Pow => {
                let x = self.num(a)?;
                let y = PREVIOUS_OPERAND.with(|slot| {
                    let prior=slot.replace(Some(x));
                    let y=self.num(b);
                    slot.set(prior);
                    y
                })?;
                self.arithmetic(op, x, y).map(Value::Num)
            }
            Op::Concat => {
                let left = self.text(a)?;
                let right = self.text(b)?;
                concatenate_text(&left, &right)
            }
            _ => {
                let o = self.compare(&self.val(a), &self.val(b), self.wb.case_sensitive)?;
                Ok(Value::Bool(op_holds(op, o)))
            }
        }
    }

    // Visits every non-empty cell of an area, column by column.
    fn each_cell(&self, a: &Area, f: &mut dyn FnMut(u32, u32, &Cell) -> Result<(), u16>) -> Result<(), u16> {
        let sh = &self.wb.sheets[a.sheet as usize];
        let last = (sh.cols.len() as u32).min(a.c2 + 1);
        for c in a.c1..last {
            let (rows, cells) = sh.cols[c as usize].slice(a.r1, a.r2);
            for (r, cell) in rows.iter().zip(cells) {
                f(*r, c, cell)?;
            }
        }
        Ok(())
    }

    // Numbers from arguments: text inside ranges is skipped, text given directly must convert.
    fn each_num(&self, args: &[Expr], f: &mut dyn FnMut(f64)) -> Result<(), u16> {
        for a in args {
            match self.eval(a) {
                Arg::V(Value::Empty) => {}
                Arg::V(v) => f(self.to_num(&v)?),
                Arg::R(area) => self.each_cell(&area, &mut |_, _, cell| {
                    match cell {
                        Cell::Num(n, _) => f(*n),
                        Cell::Text(_) => {}
                        Cell::Formula(i) => match &self.wb.formulas[*i as usize].value {
                            Value::Num(n) => f(*n),
                            Value::Bool(b) => f(*b as u8 as f64),
                            Value::Err(e) => return Err(*e),
                            _ => {}
                        },
                    }
                    Ok(())
                })?,
            }
        }
        Ok(())
    }

    fn nums(&self, args: &[Expr]) -> Result<Vec<f64>, u16> {
        let mut v = Vec::new();
        self.each_num(args, &mut |n| v.push(n))?;
        Ok(v)
    }

    fn criterion(&self, v: &Value) -> Result<Crit, u16> {
        Ok(match v {
            Value::Err(e) => return Err(*e),
            Value::Num(n) => Crit::Num(Op::Eq, *n),
            Value::Bool(b) => Crit::Num(Op::Eq, *b as u8 as f64),
            Value::Empty => Crit::Num(Op::Eq, 0.0),
            Value::Text(s) => {
                let s: &str = s;
                let (op, rest) = [("<=", Op::Le), (">=", Op::Ge), ("<>", Op::Ne), ("<", Op::Lt), (">", Op::Gt), ("=", Op::Eq)]
                    .iter()
                    .find_map(|(p, op)| s.strip_prefix(p).map(|r| (*op, r)))
                    .unwrap_or((Op::Eq, s));
                match value::recognise(rest, self.wb.null_date) {
                    Some((n, _)) => Crit::Num(op, n),
                    None => {
                        let pattern = if matches!(op, Op::Eq | Op::Ne) {
                            criterion_pattern(rest, self.wb.criteria_pattern, self.wb.criteria_whole_cell)
                        } else {
                            None
                        };
                        match pattern {
                            Some(regex) => Crit::Pattern(op, regex),
                            None => Crit::Text(op, rest.to_lowercase()),
                        }
                    }
                }
            }
        })
    }

    fn crit_match(&self, c: &Crit, v: &Value) -> bool {
        match (c, v) {
            (Crit::Num(op, n), Value::Num(x)) => op_holds(*op, cmp_num(*x, *n)),
            (Crit::Num(op, n), Value::Bool(b)) => op_holds(*op, cmp_num(*b as u8 as f64, *n)),
            (Crit::Text(op, s), Value::Text(t)) => {
                let t = t.to_lowercase();
                if !self.wb.criteria_whole_cell && !s.is_empty() && matches!(op, Op::Eq | Op::Ne) {
                    t.contains(s.as_str()) == (*op == Op::Eq)
                } else {
                    op_holds(*op, t.as_str().cmp(s.as_str()))
                }
            }
            (Crit::Pattern(op, regex), Value::Text(t)) => regex.is_match(t) == (*op == Op::Eq),
            (Crit::Num(op, _), _) | (Crit::Text(op, _), _) | (Crit::Pattern(op, _), _) =>
                *op == Op::Ne && !matches!(v, Value::Err(_)),
        }
    }

    // Shared by SUMIF, COUNTIF and AVERAGEIF: returns (sum, count) of matching cells.
    fn conditional(&self, a: &[Expr], with_sum: bool) -> Result<(f64, f64), u16> {
        argc(a, 2, if with_sum { 3 } else { 2 })?;
        let test = self.range(&a[0])?;
        let crit = self.criterion(&self.val(&a[1]))?;
        let target = match a.get(2) {
            Some(e) if !matches!(e, Expr::Missing) => Some(self.range(e)?),
            _ => None,
        };
        let (mut sum, mut count) = (0.0, 0.0);
        self.each_cell(&test, &mut |r, c, cell| {
            let v = self.wb.cell_value(cell);
            if !self.crit_match(&crit, &v) {
                return Ok(());
            }
            let picked = match &target {
                None => v,
                Some(t) => self.wb.value_at(t.sheet, t.r1 + (r - test.r1), t.c1 + (c - test.c1)),
            };
            match picked {
                Value::Num(n) => {
                    sum += n;
                    count += 1.0;
                }
                Value::Bool(b) => {
                    sum += b as u8 as f64;
                    count += 1.0;
                }
                Value::Err(e) if with_sum => return Err(e),
                _ => {
                    if !with_sum {
                        count += 1.0;
                    }
                }
            }
            Ok(())
        })?;
        Ok((sum, count))
    }

    // Values of a one-dimensional area with their 1-based positions.
    fn vector(&self, a: &Area) -> Result<Vec<(u32, Value)>, u16> {
        if a.r1 != a.r2 && a.c1 != a.c2 {
            return Err(err::NA);
        }
        let mut out = Vec::new();
        self.each_cell(a, &mut |r, c, cell| {
            out.push(((r - a.r1) + (c - a.c1) + 1, self.wb.cell_value(cell)));
            Ok(())
        })?;
        Ok(out)
    }

    // Position of a key in a vector, with the workbook's text search settings.
    fn lookup(&self, key: &Value, items: &[(u32, Value)], mode: i32) -> Result<u32, u16> {
        let mut substring = None;
        let contains = |value: &Value, needle: &str| {
            matches!(value, Value::Text(candidate) if candidate.to_lowercase().contains(needle))
        };
        if let Value::Text(text) = key {
            if let Some(pattern) = criterion_pattern(text, self.wb.criteria_pattern, self.wb.criteria_whole_cell) {
                let matches = |value: &Value| {
                    matches!(value, Value::Text(candidate) if pattern.is_match(candidate))
                };
                let mut group = items.iter().skip_while(|(_, value)| !matches(value));
                let matched = if mode == 0 {
                    group.next()
                } else {
                    // A sorted regex lookup uses the last entry in the first matching group.
                    group.take_while(|(_, value)| matches(value)).last()
                };
                if let Some((position, _)) = matched {
                    return Ok(*position);
                }
                if mode == 0 {
                    return Err(err::NA);
                }
            } else if !self.wb.criteria_whole_cell && !text.is_empty() {
                let needle = text.to_lowercase();
                if mode == 0 {
                    return items.iter().find(|(_, value)| contains(value, &needle))
                        .map(|(position, _)| *position).ok_or(err::NA);
                }
                substring = Some(needle);
            }
        }

        let same_kind = |v: &Value| matches!(v, Value::Text(_)) == matches!(key, Value::Text(_)) && !matches!(v, Value::Err(_));
        let mut found = None;
        for (index, (pos, v)) in items.iter().enumerate() {
            if !same_kind(v) {
                continue;
            }
            let o = self.compare(v, key, false)?;
            match mode {
                0 => {
                    if o == Ordering::Equal {
                        return Ok(*pos);
                    }
                }
                1 => {
                    if o == Ordering::Greater {
                        break;
                    }
                    found = Some(index);
                }
                _ => {
                    if o == Ordering::Less {
                        break;
                    }
                    found = Some(index);
                }
            }
        }

        let index = found.ok_or(err::NA)?;
        // A partial literal match extends the ordered hit only when that hit contains the key.
        if let Some(needle) = substring {
            let group = items[index..].iter().take_while(|(_, value)| contains(value, &needle));
            if let Some((position, _)) = group.last() {
                return Ok(*position);
            }
        }
        Ok(items[index].0)
    }

    pub(crate) fn is_matrix_expression(expr: &Expr) -> bool {
        match expr {
            Expr::Array(_) | Expr::Func(F::Transpose | F::MMult | F::MInverse | F::MUnit | F::Frequency |
                F::Linest | F::Trend | F::Growth | F::Logest, _) => true,
            Expr::Paren(inner) | Expr::Neg(inner) | Expr::Plus(inner) | Expr::Percent(inner) =>
                Self::is_matrix_expression(inner),
            Expr::Bin(Op::Add | Op::Sub | Op::Mul | Op::Div | Op::Pow, a, b) =>
                Self::is_matrix_expression(a) || Self::is_matrix_expression(b),
            _ => false,
        }
    }

    // Evaluate matrix expressions used as arguments without changing scalar or
    // reference behaviour for callers that work directly with a sheet range.
    pub(crate) fn matrix(&self, expr: &Expr) -> Result<Option<Vec<Vec<Value>>>, u16> {
        match expr {
            Expr::Paren(inner) => self.matrix(inner),
            Expr::Array(raw) => crate::formula::constant_array(raw).map(Some).ok_or(err::ILLEGAL_ARGUMENT),
            Expr::Neg(inner) | Expr::Plus(inner) | Expr::Percent(inner) if Self::is_matrix_expression(inner) => {
                let factor = match expr {
                    Expr::Neg(_) => -1.0,
                    Expr::Percent(_) => 0.01,
                    _ => 1.0,
                };
                let mut matrix = self.matrix(inner)?.ok_or(err::NO_VALUE)?;
                for row in &mut matrix {
                    for cell in row {
                        *cell = match self.to_num(cell).and_then(|n| finite(n * factor)) {
                            Ok(value) => Value::Num(value),
                            Err(code) => Value::Err(code),
                        };
                    }
                }
                Ok(Some(matrix))
            }
            Expr::Bin(op @ (Op::Add | Op::Sub | Op::Mul | Op::Div | Op::Pow), a, b)
                if Self::is_matrix_expression(expr) =>
            {
                let left = self.matrix(a)?;
                let right = self.matrix(b)?;
                let shape = |m: &[Vec<Value>]| (m.len(), m[0].len());
                let (rows, cols) = shape(left.as_deref().or(right.as_deref()).ok_or(err::NO_VALUE)?);
                if left.as_deref().is_some_and(|m| shape(m) != (rows, cols))
                    || right.as_deref().is_some_and(|m| shape(m) != (rows, cols))
                {
                    return Err(err::NO_VALUE);
                }
                let left_scalar = left.is_none().then(|| self.val(a));
                let right_scalar = right.is_none().then(|| self.val(b));
                let result = (0..rows).map(|r| (0..cols).map(|c| {
                    let x = left.as_ref().map_or_else(|| left_scalar.as_ref().unwrap(), |m| &m[r][c]);
                    let y = right.as_ref().map_or_else(|| right_scalar.as_ref().unwrap(), |m| &m[r][c]);
                    let value = self.to_num(x).and_then(|x| self.to_num(y).and_then(|y| self.arithmetic(*op, x, y)));
                    match value {
                        Ok(value) => Value::Num(value),
                        Err(code) => Value::Err(code),
                    }
                }).collect()).collect();
                Ok(Some(result))
            }
            Expr::Func(F::Frequency, args) => Ok(Some(self.frequency(args)?.into_iter()
                .map(|count| vec![Value::Num(count as f64)]).collect())),
            Expr::Func(function @ (F::Linest | F::Logest), args) =>
                self.regression_coefficients(args, *function == F::Logest).map(Some),
            Expr::Func(function @ (F::Trend | F::Growth), args) =>
                self.regression_predictions(args, *function == F::Growth).map(Some),
            Expr::Func(F::MMult, args) => self.multiply_matrices(args).map(Some),
            Expr::Func(F::MUnit, args) => {
                let n=self.unit_order(args)?;
                let mut matrix=vec![vec![Value::Num(0.0); n]; n];
                for (i,row) in matrix.iter_mut().enumerate(){row[i]=Value::Num(1.0);}
                Ok(Some(matrix))
            }
            Expr::Func(F::MInverse, args) => {
                let (_, inverse) = self.square_matrix(args, true)?;
                inverse.map(Some).ok_or(err::ILLEGAL_ARGUMENT)
            }
            Expr::Func(F::Transpose, args) => {
                argc(args, 1, 1)?;
                let rows = self.matrix_argument(&args[0])?;
                let mut columns = (0..rows[0].len()).map(|_| Vec::with_capacity(rows.len())).collect::<Vec<_>>();
                for row in rows {
                    for (column, value) in columns.iter_mut().zip(row) {
                        column.push(value);
                    }
                }
                Ok(Some(columns))
            }
            _ => Ok(None),
        }
    }

    pub(crate) fn matrix_argument(&self, expr: &Expr) -> Result<Vec<Vec<Value>>, u16> {
        if let Some(matrix) = self.matrix(expr)? {
            return Ok(matrix);
        }
        self.matrix_range(self.range(expr)?)
    }

    fn statistic_values(&self, expr: &Expr) -> Result<Vec<Vec<Value>>, u16> {
        if let Some(matrix) = self.matrix(expr)? {
            return Ok(matrix);
        }
        match self.eval(expr) {
            Arg::R(area) => self.matrix_range(area),
            Arg::V(value) => Ok(vec![vec![value]]),
        }
    }

    fn paired_data(&self,y:&Expr,x:&Expr) -> Result<PairedStats,u16> {
        let ys = self.statistic_values(y)?;
        let xs = self.statistic_values(x)?;
        if ys.len() != xs.len() || ys.first().map(Vec::len) != xs.first().map(Vec::len) {
            return Err(err::ILLEGAL_ARGUMENT);
        }
        let number = |value| match value {
            Value::Num(value) => Ok(Some(value)),
            Value::Bool(value) => Ok(Some(value as u8 as f64)),
            Value::Err(code) => Err(code),
            _ => Ok(None),
        };
        let mut stats = PairedStats::default();
        for (y, x) in ys.into_iter().flatten().zip(xs.into_iter().flatten()) {
            if let (Some(y), Some(x)) = (number(y)?, number(x)?) {
                stats.push(x, y);
            }
        }
        Ok(stats)
    }

    fn paired_statistic(&self, function: F, args: &[Expr]) -> Result<Arg, u16> {
        use F::*;
        let count = if function == Forecast { 3 } else { 2 };
        argc(args, count, count)?;
        let target = if function == Forecast { self.num(&args[0])? } else { 0.0 };
        let stats=self.paired_data(&args[count-2],&args[count-1])?;
        if stats.count == 0 || (function == Steyx && stats.count < 3) {
            return Err(err::NO_VALUE);
        }
        if function == Covar {
            return num(stats.xy / stats.count as f64);
        }
        if stats.xx == 0.0 {
            return Err(err::DIV_ZERO);
        }
        if matches!(function, Correl | Pearson | Rsq) {
            if stats.yy == 0.0 {
                return Err(err::DIV_ZERO);
            }
            let r = finite(stats.xy / stats.xx.sqrt() / stats.yy.sqrt())?.clamp(-1.0, 1.0);
            return num(if function == Rsq { r * r } else { r });
        }
        let slope = stats.xy / stats.xx;
        num(match function {
            Slope => slope,
            Intercept => stats.mean_y - slope * stats.mean_x,
            Forecast => stats.mean_y + slope * (target - stats.mean_x),
            Steyx => {
                let residual = finite(stats.yy - slope * stats.xy)?;
                (residual.max(0.0) / (stats.count - 2) as f64).sqrt()
            }
            _ => unreachable!("paired statistic"),
        })
    }

    fn regression_coefficients(&self, args: &[Expr], exponential: bool) -> Result<Vec<Vec<Value>>, u16> {
        argc(args, 1, 4)?;
        let fit_intercept = truthy(self.opt_num(args, 2, 1.0)?);
        let verbose = truthy(self.opt_num(args, 3, 0.0)?);
        let ys = self.statistic_values(&args[0])?;
        let shape = (ys.len(), ys.first().map_or(0, Vec::len));
        if shape.0 > 1 && shape.1 > 1 {
            return Err(err::ILLEGAL_ARGUMENT);
        }
        let xm = match args.get(1) {
            None | Some(Expr::Missing) => None,
            Some(expr) => Some(self.statistic_values(expr)?),
        };

        let mut ys: Vec<f64> = ys.into_iter().flatten().map(statistic_number).collect::<Result<_, _>>()?;
        if exponential {
            log_response(&mut ys)?;
        }
        let coefficient = |value: f64| finite(if exponential { value.exp() } else { value }).map(Value::Num);
        let xs: Vec<f64> = match xm {
            Some(matrix) => {
                let column_response = shape.1 == 1;
                let width = matrix.first().map_or(0, Vec::len);
                let (observations, predictors) = if column_response { (matrix.len(), width) } else { (width, matrix.len()) };
                if observations != ys.len() || predictors == 0 {
                    return Err(err::ILLEGAL_ARGUMENT);
                }
                if predictors > 1 {
                    if predictors > 256 || observations as u64 * (predictors as u64).pow(2) > 10_000_000 {
                        return Err(err::ILLEGAL_ARGUMENT);
                    }
                    let mut columns: Vec<Vec<f64>> = (0..predictors).map(|_| Vec::with_capacity(observations)).collect();
                    for (row, values) in matrix.into_iter().enumerate() {
                        for (column, item) in values.into_iter().enumerate() {
                            let index = if column_response { column } else { row };
                            columns[index].push(statistic_number(item)?);
                        }
                    }
                    let mut result = linest_multiple(columns, ys, fit_intercept, verbose)?;
                    if exponential {
                        for value in &mut result[0] {
                            *value = coefficient(statistic_number(value.clone())?)?;
                        }
                    }
                    return Ok(result);
                }
                matrix.into_iter().flatten().map(statistic_number).collect::<Result<_, _>>()?
            }
            None => (1..=ys.len()).map(|i| i as f64).collect(),
        };
        let parameters = if fit_intercept { 2 } else { 1 };
        if ys.len() < parameters {
            return Err(err::ILLEGAL_PARAMETER);
        }

        let mut stats = PairedStats::default();
        for (&x, &y) in xs.iter().zip(&ys) {
            stats.push(x, y);
        }
        let count = stats.count as f64;
        let (xx, xy, slope, intercept) = fit_paired_line(&stats, fit_intercept)?;
        let mut result = vec![vec![coefficient(slope)?, coefficient(intercept)?]];
        if !verbose {
            return Ok(result);
        }

        let fitted_sum = finite(slope * xy)?;
        let residual = finite(xs.iter().zip(&ys).map(|(&x, &y)| {
            let error = if fit_intercept {
                (y - stats.mean_y) - slope * (x - stats.mean_x)
            } else {
                y - slope * x
            };
            error * error
        }).sum())?;
        let residual = if approx_eq(fitted_sum + residual, fitted_sum) { 0.0 } else { residual };
        let df = stats.count - parameters;
        let variance = if df == 0 { 0.0 } else { residual / df as f64 };
        let standard_error = variance.sqrt();
        let r_squared = if residual == 0.0 { 1.0 } else { fitted_sum / (fitted_sum + residual) };
        let f_value = if variance == 0.0 { linest_unavailable() } else { Value::Num(fitted_sum / variance) };
        result.push(vec![Value::Num(standard_error / xx.sqrt()),
            if fit_intercept {
                Value::Num(standard_error * (1.0 / count + stats.mean_x.powi(2) / xx).sqrt())
            } else {
                linest_unavailable()
            }]);
        result.push(vec![Value::Num(r_squared), Value::Num(standard_error)]);
        result.push(vec![f_value, Value::Num(df as f64)]);
        result.push(vec![Value::Num(fitted_sum), Value::Num(residual)]);
        Ok(result)
    }

    fn regression_predictions(&self, args: &[Expr], exponential: bool) -> Result<Vec<Vec<Value>>, u16> {
        argc(args, 1, 4)?;
        let fit_intercept = truthy(self.opt_num(args, 3, 1.0)?);
        let read_grid = |expr: &Expr| -> Result<Vec<Vec<f64>>, u16> {
            self.statistic_values(expr)?.into_iter()
                .map(|row| row.into_iter().map(statistic_number).collect())
                .collect()
        };
        let response = read_grid(&args[0])?;
        let shape = (response.len(), response[0].len());
        let known = match args.get(1) {
            Some(expr) if !matches!(expr, Expr::Missing) => read_grid(expr)?,
            _ => (0..shape.0).map(|row| {
                (0..shape.1).map(|column| (row * shape.1 + column + 1) as f64).collect()
            }).collect(),
        };
        let observations = shape.0 * shape.1;
        let mut response: Vec<_> = response.into_iter().flatten().collect();
        if exponential {
            log_response(&mut response)?;
        }
        let new_points = match args.get(2) {
            Some(expr) if !matches!(expr, Expr::Missing) => Some(read_grid(expr)?),
            _ => None,
        };
        let predict = |y: f64| finite(if exponential { y.exp() } else { y }).map(Value::Num);
        let known_shape = (known.len(), known[0].len());
        if known_shape == shape {
            let parameters = 1 + usize::from(fit_intercept);
            if observations < parameters {
                return Err(err::ILLEGAL_PARAMETER);
            }
            let mut stats = PairedStats::default();
            for (&x, y) in known.iter().flatten().zip(response) {
                stats.push(x, y);
            }
            let (_, _, slope, intercept) = fit_paired_line(&stats, fit_intercept)?;
            return new_points.unwrap_or(known).into_iter()
                .map(|row| row.into_iter().map(|x| predict(intercept + slope * x)).collect())
                .collect();
        }

        // A column of responses takes a design matrix with one predictor per column.
        // For a row of responses the observations and their predictors are transposed.
        let by_column = shape.1 == 1 && known_shape.0 == observations;
        let predictors = if by_column {
            known_shape.1
        } else if shape.0 == 1 && known_shape.1 == observations {
            known_shape.0
        } else {
            return Err(err::ILLEGAL_ARGUMENT);
        };
        if predictors > 256 || observations as u64 * (predictors as u64).pow(2) > 10_000_000 {
            return Err(err::ILLEGAL_ARGUMENT);
        }
        let columns = if by_column {
            (0..predictors).map(|column| known.iter().map(|row| row[column]).collect()).collect()
        } else {
            known.clone()
        };
        let mut coefficients = linest_multiple(columns, response, fit_intercept, false)?
            .remove(0).into_iter().map(statistic_number).collect::<Result<Vec<_>, _>>()?;
        let intercept = coefficients.pop().ok_or(err::NO_VALUE)?;
        coefficients.reverse();
        let points = new_points.unwrap_or(known);
        if by_column {
            if points[0].len() != predictors { return Err(err::ILLEGAL_ARGUMENT); }
            points.iter().map(|row| {
                let value = coefficients.iter().zip(row).map(|(coef, x)| coef * x).sum::<f64>();
                Ok(vec![predict(intercept + value)?])
            }).collect()
        } else {
            if points.len() != predictors { return Err(err::ILLEGAL_ARGUMENT); }
            let row = (0..points[0].len()).map(|column| {
                let value = coefficients.iter().zip(&points).map(|(coef, row)| coef * row[column]).sum::<f64>();
                predict(intercept + value)
            }).collect::<Result<Vec<_>, _>>()?;
            Ok(vec![row])
        }
    }

    fn matrix_range(&self, area: Area) -> Result<Vec<Vec<Value>>, u16> {
        let cells = (area.r2 - area.r1 + 1) as u64 * (area.c2 - area.c1 + 1) as u64;
        if cells > 1_000_000 {
            return Err(err::ILLEGAL_ARGUMENT);
        }
        Ok((area.r1..=area.r2).map(|r| (area.c1..=area.c2)
            .map(|c| self.wb.value_at(area.sheet, r, c)).collect()).collect())
    }

    pub(crate) fn is_native_matrix_expression(expr: &Expr) -> bool {
        if Self::is_matrix_expression(expr) {
            return true;
        }
        match expr {
            Expr::Ref(_) | Expr::Range(..) | Expr::RangeOp(..) | Expr::Name(_)
            | Expr::Func(F::Row | F::Column, _)
            | Expr::Func(F::Concatenate, _)
            | Expr::Func(F::Forecast, _)
            | Expr::Func(F::Rank, _)
            | Expr::Func(F::Large | F::Small | F::Quartile | F::Percentile | F::PercentRank, _)
            | Expr::Func(F::If | F::Choose | F::Index | F::Indirect | F::Offset | F::CountIf | F::SumIf |
                F::AverageIf | F::CountIfs | F::SumIfs | F::AverageIfs, _) => true,
            Expr::Func(function, _) => Self::array_cell_arity(*function).is_some()
                || Self::lookup_arity(*function).is_some(),
            Expr::Paren(inner) | Expr::Neg(inner) | Expr::Plus(inner) | Expr::Percent(inner) =>
                Self::is_native_matrix_expression(inner),
            Expr::Bin(Op::Add | Op::Sub | Op::Mul | Op::Div | Op::Pow | Op::Concat |
                Op::Eq | Op::Ne | Op::Lt | Op::Le | Op::Gt | Op::Ge, a, b) =>
                Self::is_native_matrix_expression(a) || Self::is_native_matrix_expression(b),
            _ => false,
        }
    }

    fn array_information_predicate(function: F) -> bool {
        matches!(function, F::IsNumber | F::IsText | F::IsNonText | F::IsBlank
            | F::IsError | F::IsErr | F::IsNa | F::Not | F::IsEven | F::IsOdd)
    }

    pub(crate) fn native_matrix_format(expr: &Expr) -> Fmt {
        match expr {
            Expr::Func(function, _) if Self::array_information_predicate(*function) => Fmt::Bool,
            Expr::Paren(inner) => Self::native_matrix_format(inner),
            _ => Fmt::General,
        }
    }

    fn array_cell_arity(function: F) -> Option<(usize, usize)> {
        match function {
            function if Self::array_information_predicate(function) => Some((1, 1)),
            F::Abs | F::Sqrt | F::Cos | F::Len | F::Upper | F::Lower | F::Proper | F::Trim
            | F::Year | F::Month | F::Day | F::Hour | F::Minute | F::Second | F::Sin | F::Tan | F::Asin
            | F::Acos | F::Atan | F::Exp | F::Ln | F::Log10 | F::Degrees | F::Radians | F::Sign | F::Int
            | F::Acot | F::Asinh | F::Acosh | F::Atanh | F::Acoth | F::Sinh | F::Cosh | F::Tanh
            | F::Coth | F::Cot | F::Csc | F::Csch | F::Sec | F::Sech
            | F::Fisher | F::FisherInv | F::Phi
            | F::Even | F::Odd => Some((1, 1)),
            F::Round | F::RoundUp | F::RoundDown | F::Left | F::Right | F::Weekday | F::Log | F::Trunc => Some((1, 2)),
            F::DaysInMonth | F::DaysInYear | F::IsLeapYear | F::WeeksInYear | F::EasterSunday
            | F::DateValue | F::TimeValue => Some((1, 1)),
            F::WeekNumAdd => Some((1, 2)),
            F::Days | F::EDate | F::EoMonth | F::WeekNum => Some((2, 2)),
            F::Days360 | F::YearFrac => Some((2, 3)),
            F::Weeks | F::Months | F::Years => Some((3, 3)),
            F::Fact | F::FactDouble | F::SqrtPi => Some((1, 1)),
            F::Ceiling | F::Floor => Some((1, 3)),
            F::Quotient | F::MRound | F::Decimal => Some((2, 2)),
            F::Delta | F::GeStep => Some((1, 2)),
            F::Bin2Dec | F::Oct2Dec | F::Hex2Dec => Some((1,1)),
            F::Dec2Bin | F::Dec2Oct | F::Dec2Hex | F::Bin2Oct | F::Bin2Hex
            | F::Oct2Bin | F::Oct2Hex | F::Hex2Bin | F::Hex2Oct => Some((1,2)),
            F::Base => Some((2, 3)),
            F::Erfc | F::Gauss | F::NormSDist | F::NormSInv => Some((1, 1)),
            F::Erf => Some((1, 2)),
            F::ChiDist | F::ChiInv | F::TInv => Some((2, 2)),
            F::TDist | F::FDist | F::FInv | F::GammaInv => Some((3, 3)),
            F::GammaDist => Some((3, 4)),
            F::BetaDist => Some((3, 6)),
            F::BetaInv => Some((3, 5)),
            F::LogNormDist => Some((1, 4)),
            F::LogInv => Some((1, 3)),
            F::Poisson | F::ExponDist => Some((2, 3)),
            F::NormInv | F::Confidence | F::NegBinomDist | F::CritBinom => Some((3, 3)),
            F::NormDist => Some((3, 4)),
            F::BinomDist | F::Weibull => Some((4, 4)),
            F::HypGeomDist => Some((4, 5)),
            F::ValueFn | F::Code | F::Char | F::Arabic | F::Clean => Some((1, 1)),
            F::Roman | F::Dollar => Some((1, 2)),
            F::Fixed => Some((1, 3)),
            F::Sln => Some((3, 3)),
            F::Syd => Some((4, 4)),
            F::Db | F::Ddb => Some((4, 5)),
            F::Vdb => Some((5, 7)),
            F::Pv | F::Fv | F::Pmt | F::Nper => Some((3, 5)),
            F::Rate => Some((3, 6)),
            F::Ipmt | F::Ppmt => Some((4, 6)),
            F::IsPmt => Some((4, 4)),
            F::Combin | F::Combina | F::Permut | F::PermutationA => Some((2, 2)),
            F::Mod | F::Power | F::Rept | F::Exact | F::TextFn | F::Atan2 => Some((2, 2)),
            F::Find | F::Search => Some((2, 3)),
            F::Mid | F::Date | F::Time | F::Standardize => Some((3, 3)),
            F::Substitute => Some((3, 4)),
            F::Replace => Some((4, 4)),
            _ => None,
        }
    }

    fn apply_array_cell_function(&self, function: F, args: &[Expr]) -> Result<Vec<Vec<Value>>, u16> {
        let inputs = args.iter().map(|arg| {
            if matches!(arg, Expr::Missing) { Ok(None) } else { self.native_matrix(arg).map(Some) }
        }).collect::<Result<Vec<_>, u16>>()?;
        let (mut rows, mut cols) = (1, 1);
        let (mut common_rows, mut common_cols) = (usize::MAX, usize::MAX);
        // Single-cell operands apply to every cell. Multi-cell operands share their overlapping positions.
        for input in inputs.iter().flatten() {
            let (height, width) = (input.len(), input[0].len());
            if height == 1 && width == 1 { continue; }
            rows = rows.max(height);
            cols = cols.max(width);
            common_rows = common_rows.min(height);
            common_cols = common_cols.min(width);
        }
        if rows.saturating_mul(cols) > 1_000_000 {
            return Err(err::ILLEGAL_ARGUMENT);
        }
        let mut arguments = Vec::with_capacity(args.len());
        let mut output = Vec::with_capacity(rows);
        for row in 0..rows {
            let mut values = Vec::with_capacity(cols);
            for col in 0..cols {
                if row >= common_rows || col >= common_cols {
                    values.push(Value::Err(err::NO_VALUE));
                    continue;
                }
                arguments.clear();
                arguments.extend(inputs.iter().map(|input| match input.as_ref().map(|input| matrix_item(input, row, col)) {
                    None => Expr::Missing,
                    // Parentheses preserve a supplied empty value in functions with optional arguments.
                    Some(Value::Empty) => Expr::Paren(Box::new(Expr::Missing)),
                    Some(Value::Num(number)) => Expr::Num(number),
                    Some(Value::Text(text)) => Expr::Str(text),
                    Some(Value::Bool(value)) => Expr::Func(if value { F::True } else { F::False }, Vec::new()),
                    Some(Value::Err(error)) => Expr::Err(error),
                }));
                values.push(match self.call(function, &arguments) {
                    Ok(Arg::V(value)) => value,
                    Err(error) => Value::Err(error),
                    Ok(Arg::R(_)) => Value::Err(err::ILLEGAL_ARGUMENT),
                });
            }
            output.push(values);
        }
        Ok(output)
    }

    // An explicit array formula evaluates its operators against all cells in a range.
    // Scalar consumers keep the normal implicit-intersection behavior.
    // The input and sum ranges remain references. Only the criteria are
    // expanded. Reuse the scalar comparison, wildcard and case rules.
    fn native_criteria(&self,function:F,args:&[Expr])->Result<Vec<Vec<Value>>,u16>{
        let (first,repeat)=match function {
            F::CountIf=>{argc(args,2,2)?;(1,false)},
            F::SumIf | F::AverageIf=>{argc(args,2,3)?;(1,false)},
            F::CountIfs=>{argc(args,2,255)?;(1,true)},
            F::SumIfs | F::AverageIfs=>{argc(args,3,255)?;(2,true)},
            _=>return Err(err::ILLEGAL_ARGUMENT),
        };
        if repeat && (args.len()-first)%2!=1 {return Err(err::ILLEGAL_ARGUMENT);}
        let mut filters=Vec::new();
        let mut rows=1;
        let mut cols=1;
        for index in (first..args.len()).step_by(2) {
            let values=self.native_matrix(&args[index])?;
            rows=rows.max(values.len());
            cols=cols.max(values[0].len());
            filters.push((index,values));
            if !repeat {break;}
        }
        if rows.saturating_mul(cols)>1_000_000 {return Err(err::ILLEGAL_ARGUMENT);}
        let mut proposed=args.to_vec();
        let mut result=Vec::with_capacity(rows);
        for r in 0..rows {
            let mut line=Vec::with_capacity(cols);
            for c in 0..cols {
                let mut invalid=None;
                for (index,values) in &filters {
                    proposed[*index]=match matrix_item(values,r,c) {
                        Value::Num(n)=>Expr::Num(n),
                        Value::Text(s)=>Expr::Str(s),
                        Value::Bool(v)=>Expr::Func(if v {F::True}else{F::False},Vec::new()),
                        Value::Empty=>Expr::Paren(Box::new(Expr::Missing)),
                        Value::Err(e)=>{invalid=Some(e);break;}
                    };
                }
                line.push(if let Some(e)=invalid {Value::Err(e)} else {
                    match self.call(function,&proposed) {
                        Ok(Arg::V(v))=>v,
                        Err(e)=>Value::Err(e),
                        Ok(Arg::R(_))=>Value::Err(err::ILLEGAL_ARGUMENT),
                    }
                });
            }
            result.push(line);
        }
        Ok(result)
    }

    fn native_pair(&self, op:Op, left:&[Vec<Value>], right:&[Vec<Value>]) -> Result<Vec<Vec<Value>>,u16> {
        let rows = left.len().max(right.len());
        let cols = left[0].len().max(right[0].len());
        if rows.saturating_mul(cols) > 1_000_000 {
            return Err(err::ILLEGAL_ARGUMENT);
        }
        Ok((0..rows).map(|row| (0..cols).map(|col| {
            let a = matrix_item(left, row, col);
            let b = matrix_item(right, row, col);
            let result = match op {
                Op::Add | Op::Sub | Op::Mul | Op::Div | Op::Pow =>
                    self.to_num(&a).and_then(|a| self.to_num(&b)
                        .and_then(|b| self.arithmetic(op, a, b))).map(Value::Num),
                Op::Concat => self.to_text(&a).and_then(|a| self.to_text(&b)
                    .and_then(|b| concatenate_text(&a, &b))),
                _ => self.compare(&a, &b, self.wb.case_sensitive).map(|order| Value::Bool(op_holds(op, order))),
            };
            result.unwrap_or_else(Value::Err)
        }).collect()).collect())
    }

    pub(crate) fn native_matrix(&self, expr: &Expr) -> Result<Vec<Vec<Value>>, u16> {
        if let Expr::Func(function, args) = expr {
            if matches!(function,F::Row | F::Column) {
                argc(args,0,1)?;
                if let Some(arg)=args.first().filter(|arg|!matches!(arg,Expr::Missing)) {
                    // The shape is one axis of the reference. Do not expand
                    // the Cartesian product or read the cells themselves.
                    let area=self.range(arg)?;
                    if *function==F::Row {
                        if area.r2-area.r1>=1_000_000 {return Err(err::ILLEGAL_ARGUMENT);}
                        return Ok((area.r1..=area.r2).map(|r|vec![Value::Num(f64::from(r)+1.0)]).collect());
                    }
                    return Ok(vec![(area.c1..=area.c2).map(|c|Value::Num(f64::from(c)+1.0)).collect()]);
                }
            }
            if *function==F::Concatenate {
                argc(args,1,255)?;
                // Reuse the & operator's scalar expansion and error rules,
                // retaining only the running result and one argument.
                let mut result=vec![vec![Value::Text("".into())]];
                for arg in args {
                    let next=self.native_matrix(arg)?;
                    result=self.native_pair(Op::Concat,&result,&next)?;
                }
                return Ok(result);
            }
            if *function==F::Forecast {
                argc(args,3,3)?;
                let mut targets=self.native_matrix(&args[0])?;
                let model=self.paired_data(&args[1],&args[2]).and_then(|stats| {
                    if stats.count==0 {return Err(err::NO_VALUE);}
                    if stats.xx==0.0 {return Err(err::DIV_ZERO);}
                    Ok((stats.mean_y,stats.mean_x,stats.xy/stats.xx))
                });
                for point in targets.iter_mut().flatten() {
                    let prediction=self.to_num(point).and_then(|x| {
                        let (mean_y,mean_x,slope)=model?;
                        finite(mean_y+slope*(x-mean_x))
                    });
                    *point = prediction.map(Value::Num).unwrap_or_else(Value::Err);
                }
                return Ok(targets);
            }
            if *function==F::Rank {
                return self.native_ranks(args);
            }
            if matches!(function,F::Large | F::Small | F::Quartile | F::Percentile | F::PercentRank) {
                argc(args,2,2)?;
                let mut data=self.nums(&args[..1])?;
                data.sort_by(f64::total_cmp);
                let mut keys=self.native_matrix(&args[1])?;
                for key in keys.iter_mut().flatten() {
                    *key=match self.to_num(key).and_then(|n|ordered_sample(*function,&data,n)) {
                        Ok(result)=>Value::Num(result),
                        Err(code)=>Value::Err(code),
                    };
                }
                return Ok(keys);
            }
            if matches!(function,F::CountIf|F::SumIf|F::AverageIf|F::CountIfs|F::SumIfs|F::AverageIfs) {
                return self.native_criteria(*function,args);
            }
            if let Some((minimum, maximum)) = Self::array_cell_arity(*function) {
                argc(args, minimum, maximum)?;
                return self.apply_array_cell_function(*function, args);
            }
            if let Some((minimum, maximum)) = Self::lookup_arity(*function) {
                argc(args, minimum, maximum)?;
                let keys = self.native_matrix(&args[0])?;
                return self.lookup_keys(*function, args, keys);
            }
        }
        match expr {
            Expr::Paren(value) | Expr::Plus(value) => self.native_matrix(value),
            Expr::Neg(value) | Expr::Percent(value) => {
                let factor = if matches!(expr, Expr::Neg(_)) { -1.0 } else { 0.01 };
                let mut values = self.native_matrix(value)?;
                for cell in values.iter_mut().flatten() {
                    *cell = match self.to_num(cell).and_then(|number| finite(number * factor)) {
                        Ok(number) => Value::Num(number),
                        Err(error) => Value::Err(error),
                    };
                }
                Ok(values)
            }
            Expr::Bin(op @ (Op::Add | Op::Sub | Op::Mul | Op::Div | Op::Pow | Op::Concat |
                Op::Eq | Op::Ne | Op::Lt | Op::Le | Op::Gt | Op::Ge), left, right) => {
                let left = self.native_matrix(left)?;
                let right = self.native_matrix(right)?;
                self.native_pair(*op,&left,&right)
            }
            Expr::Func(F::Choose, args) => self.native_choose(args),
            Expr::Func(F::If, args) => self.native_if(args),
            Expr::Func(F::Index, args) => self.native_index(args),
            _ => {
                if let Some(values) = self.matrix(expr)? {
                    return Ok(values);
                }
                match self.eval(expr) {
                    Arg::R(area) => self.matrix_range(area),
                    Arg::V(value) => Ok(vec![vec![value]]),
                }
            }
        }
    }

    fn index_position(&self, args: &[Expr], rows: usize, columns: usize) -> Result<(usize, usize), u16> {
        let mut row = self.opt_num(args, 1, 0.0)?.floor();
        let mut column = self.opt_num(args, 2, 0.0)?.floor();
        if args.len() == 2 && rows == 1 && columns > 1 {
            column = row;
            row = 0.0;
        }
        if row < 0.0 || column < 0.0 || row > rows as f64 || column > columns as f64 {
            return Err(err::ILLEGAL_ARGUMENT);
        }
        Ok((row as usize, column as usize))
    }

    fn index_range(&self, args: &[Expr]) -> Result<Area, u16> {
        let source = self.range(&args[0])?;
        let rows = (source.r2 - source.r1 + 1) as usize;
        let columns = (source.c2 - source.c1 + 1) as usize;
        let (row, column) = self.index_position(args, rows, columns)?;
        let mut output = source;
        if row > 0 {
            output.r1 = source.r1 + row as u32 - 1;
            output.r2 = output.r1;
        }
        if column > 0 {
            output.c1 = source.c1 + column as u32 - 1;
            output.c2 = output.c1;
        }
        Ok(output)
    }

    fn native_index(&self, args: &[Expr]) -> Result<Vec<Vec<Value>>, u16> {
        argc(args, 1, 3)?;
        let Some(matrix) = self.matrix(&args[0])? else {
            return self.matrix_range(self.index_range(args)?);
        };
        let rows = matrix.len();
        let columns = matrix[0].len();
        let (row, column) = self.index_position(args, rows, columns)?;
        let row_count = if row == 0 { rows } else { 1 };
        let column_count = if column == 0 { columns } else { 1 };
        Ok(matrix.into_iter().skip(row.saturating_sub(1)).take(row_count).map(|items| {
            items.into_iter().skip(column.saturating_sub(1)).take(column_count).collect()
        }).collect())
    }

    fn computed_matrix(expr: &Expr) -> bool {
        match expr {
            Expr::Paren(inner) | Expr::Plus(inner) => Self::computed_matrix(inner),
            Expr::Neg(_) | Expr::Percent(_) | Expr::Bin(..) => true,
            Expr::Func(function, _) => Self::is_matrix_expression(expr) || *function == F::If
                || Self::array_cell_arity(*function).is_some() || Self::lookup_arity(*function).is_some(),
            _ => false,
        }
    }

    fn native_ranks(&self, args:&[Expr]) -> Result<Vec<Vec<Value>>,u16> {
        argc(args,2,3)?;
        let keys=self.native_matrix(&args[0])?;
        let order=match args.get(2) {
            None | Some(Expr::Missing)=>vec![vec![Value::Num(0.0)]],
            Some(arg)=>self.native_matrix(arg)?,
        };
        let rows=keys.len().max(order.len());
        let cols=keys[0].len().max(order[0].len());
        if rows.saturating_mul(cols)>1_000_000 {return Err(err::ILLEGAL_ARGUMENT);}
        let mut values=self.nums(&args[1..2])?;
        values.sort_by(f64::total_cmp);
        // The interval of equal scores has a single rank at either end.
        // Keep the scalar comparison tolerance and sort the population once.
        let rank=|r,c| -> Result<Value,u16> {
            let x=self.to_num(&matrix_item(&keys,r,c))?;
            let ascending=truthy(self.to_num(&matrix_item(&order,r,c))?);
            let first=values.partition_point(|&d|d<x && !approx_eq(d,x));
            if !values.get(first).is_some_and(|&d|approx_eq(d,x)) {return Err(err::NA);}
            let ahead=if ascending {first} else {
                values.len()-values.partition_point(|&d| d<x || approx_eq(d,x))
            };
            Ok(Value::Num(ahead as f64+1.0))
        };
        Ok((0..rows).map(|r|(0..cols).map(|c|rank(r,c).unwrap_or_else(Value::Err)).collect()).collect())
    }

    // A scalar selector forwards its entire chosen array. With a selector
    // matrix each member chooses one position. Evaluate only used branches
    // and release one result before evaluating the next.
    fn native_choose(&self, args: &[Expr]) -> Result<Vec<Vec<Value>>,u16> {
        argc(args,2,255)?;
        let mut values=self.native_matrix(&args[0])?;
        let pick=|v:&Value| -> Result<usize,u16> {
            let index=self.to_num(v)?.floor();
            if !(1.0..args.len() as f64).contains(&index) {return Err(err::ILLEGAL_ARGUMENT);}
            Ok(index as usize)
        };
        if values.len()==1 && values[0].len()==1 {
            return match pick(&values[0][0]) {
                Ok(i)=>self.native_matrix(&args[i]),
                Err(code)=>Ok(vec![vec![Value::Err(code)]]),
            };
        }
        let mut positions=vec![Vec::new();args.len()];
        for (r,row) in values.iter_mut().enumerate() {
            for (c,v) in row.iter_mut().enumerate() {
                match pick(v) {
                    Ok(i)=>positions[i].push((r,c)),
                    Err(code)=>*v=Value::Err(code),
                }
            }
        }
        for (i,cells) in positions.into_iter().enumerate() {
            if cells.is_empty() {continue;}
            let choice=self.native_matrix(&args[i]);
            for (r,c) in cells {
                values[r][c]=match &choice {
                    Ok(matrix)=>matrix_item(matrix,r,c),
                    Err(code)=>Value::Err(*code),
                };
            }
        }
        Ok(values)
    }

    fn native_if(&self, args: &[Expr]) -> Result<Vec<Vec<Value>>, u16> {
        argc(args, 1, 3)?;
        let condition: Vec<Vec<_>> = self.native_matrix(&args[0])?.into_iter()
            .map(|row| row.into_iter().map(|value| self.to_num(&value).map(truthy)).collect())
            .collect();
        let branch = |pass: bool| match args.get(if pass { 1 } else { 2 }) {
            Some(argument) => self.native_matrix(argument),
            None => Ok(vec![vec![Value::Bool(pass)]]),
        };
        if condition.len() == 1 && condition[0].len() == 1 {
            return match condition[0][0] {
                Ok(pass) => branch(pass),
                Err(error) => Ok(vec![vec![Value::Err(error)]]),
            };
        }
        let selected_true = condition.iter().flatten().any(|value| *value == Ok(true));
        let selected_false = condition.iter().flatten().any(|value| *value == Ok(false));
        let yes = selected_true.then(|| branch(true));
        let no = selected_false.then(|| branch(false));
        let propagates = |index: usize, result: &Option<Result<Vec<Vec<Value>>, u16>>| {
            args.get(index).is_some_and(Self::computed_matrix)
                && matches!(result, Some(Ok(values)) if values.len() > 1 || values[0].len() > 1)
        };
        let propagate_yes = propagates(1, &yes);
        let propagate_no = propagates(2, &no);
        let mut branch_error = None;
        let mut output: Vec<Vec<Value>> = condition.into_iter().enumerate().map(|(row, tests)| {
            tests.into_iter().enumerate().map(|(col, test)| {
                let (selected, propagate) = match test {
                    Ok(true) => (yes.as_ref(), propagate_yes),
                    Ok(false) => (no.as_ref(), propagate_no),
                    Err(error) => return Value::Err(error),
                };
                match selected {
                    Some(Ok(values)) => {
                        let item = matrix_value_at(values, row, col);
                        // A selected error from a computed matrix is propagated by Calc's array IF.
                        // A range's stored errors and missing positions remain local.
                        if let (true, Some(Value::Err(error))) = (propagate, item) {
                            branch_error.get_or_insert(*error);
                        }
                        item.cloned().unwrap_or(Value::Err(err::NA))
                    }
                    Some(Err(error)) => Value::Err(*error),
                    None => Value::Err(err::NA),
                }
            }).collect()
        }).collect();
        if let Some(error) = branch_error {
            for cell in output.iter_mut().flatten() {
                *cell = Value::Err(error);
            }
        }
        Ok(output)
    }

    fn workday_date(&self, serial: f64) -> Result<i64, u16> {
        let (year, month, day) = value::serial_to_ymd(serial.trunc(), self.wb.null_date)
            .ok_or(err::ILLEGAL_ARGUMENT)?;
        Ok(value::days_from_civil(year, month, day))
    }

    fn business_days(&self, method: F, args: &[Expr]) -> Result<Arg, u16> {
        if !(2..=3).contains(&args.len()) {
            return Err(err::ILLEGAL_PARAMETER);
        }
        let start = self.workday_date(self.num(&args[0])?)?;
        let mut holidays = Vec::new();
        if let Some(arg) = args.get(2) {
            for serial in self.nums(std::slice::from_ref(arg))? {
                let day = self.workday_date(serial)?;
                if is_weekday(day) {
                    holidays.push(day);
                }
            }
            holidays.sort_unstable();
            holidays.dedup();
        }
        let other = self.num(&args[1])?;
        if method == F::NetworkDays {
            let end = self.workday_date(other)?;
            let days = if start <= end { working_days_between(start, end, &holidays) }
                else { -working_days_between(end, start, &holidays) };
            return num(days as f64);
        }
        let offset = other.trunc();
        if offset.abs() > 4.0e6 {
            return Err(err::ILLEGAL_ARGUMENT);
        }
        if offset == 0.0 {
            return num((start - self.wb.null_date) as f64);
        }
        let days = offset.abs() as i64;
        let direction = if offset < 0.0 { -1 } else { 1 };
        // Whole weeks skip weekends. Including every holiday in the upper bound
        // gives the search room even when several holidays are consecutive.
        let (mut low, mut high) = (1, ((days + holidays.len() as i64) / 5 + 1) * 7);
        while low < high {
            let mid = low + (high - low) / 2;
            let count = if direction > 0 { working_days_between(start + 1, start + mid, &holidays) }
                else { working_days_between(start - mid, start - 1, &holidays) };
            if count >= days {
                high = mid;
            } else {
                low = mid + 1;
            }
        }
        let result = (start + direction * low - self.wb.null_date) as f64;
        self.workday_date(result)?;
        num(result)
    }

    fn dated_flows(&self, values: &Expr, dates: &Expr) -> Result<(Vec<f64>, Vec<f64>), u16> {
        let amounts: Vec<f64> = self.matrix_argument(values)?.into_iter().flatten()
            .map(|cell| self.to_num(&cell)).collect::<Result<_, _>>()?;
        let mut dates: Vec<f64> = self.matrix_argument(dates)?.into_iter().flatten()
            .map(|cell| match cell {
                Value::Num(date) => Ok(date.floor()),
                Value::Err(error) => Err(error),
                _ => Err(err::ILLEGAL_ARGUMENT),
            }).collect::<Result<_, _>>()?;
        if amounts.len() != dates.len() || dates.is_empty() {
            return Err(err::ILLEGAL_ARGUMENT);
        }
        let first = dates[0];
        for date in &mut dates {
            *date = (*date - first) / 365.0;
        }
        Ok((amounts, dates))
    }

    fn aggregate_criteria(&self, method: F, args: &[Expr]) -> Result<Arg, u16> {
        let count_only = method == F::CountIfs;
        let start = usize::from(!count_only);
        argc(args, start + 2, 255)?;
        let mut pairs = args[start..].chunks_exact(2);
        if !pairs.remainder().is_empty() {
            return Err(err::ILLEGAL_ARGUMENT);
        }
        let criteria = pairs.by_ref().map(|pair| {
            Ok((self.range(&pair[0])?, self.criterion(&self.val(&pair[1]))?))
        }).collect::<Result<Vec<_>, u16>>()?;
        let base = if count_only { criteria[0].0 } else { self.range(&args[0])? };
        if criteria.iter().any(|(area, _)| area.r2 - area.r1 != base.r2 - base.r1
            || area.c2 - area.c1 != base.c2 - base.c1)
        {
            return Err(err::ILLEGAL_ARGUMENT);
        }
        let (mut sum, mut count) = (0.0, 0.0);
        self.each_cell(&base, &mut |row, col, cell| {
            let matched = criteria.iter().all(|(area, criterion)| {
                let value = self.wb.value_at(area.sheet, area.r1 + row - base.r1, area.c1 + col - base.c1);
                !matches!(value, Value::Empty) && self.crit_match(criterion, &value)
            });
            if matched {
                if count_only {
                    count += 1.0;
                } else {
                    match self.wb.cell_value(cell) {
                        Value::Num(value) => { sum += value; count += 1.0; }
                        Value::Bool(value) => { sum += value as u8 as f64; count += 1.0; }
                        Value::Err(error) => return Err(error),
                        _ => {}
                    }
                }
            }
            Ok(())
        })?;
        match method {
            F::CountIfs => num(count),
            F::AverageIfs if count == 0.0 => Err(err::DIV_ZERO),
            F::AverageIfs => num(sum / count),
            _ => num(sum),
        }
    }

    fn frequency_numbers(&self, expr: &Expr) -> Result<Vec<f64>, u16> {
        let Some(matrix) = self.matrix(expr)? else {
            return self.nums(std::slice::from_ref(expr));
        };
        let mut result = Vec::new();
        for cell in matrix.into_iter().flatten() {
            match cell {
                Value::Num(number) => result.push(number),
                Value::Bool(logical) => result.push(logical as u8 as f64),
                Value::Err(error) => return Err(error),
                _ => {}
            }
        }
        Ok(result)
    }

    fn frequency(&self, args: &[Expr]) -> Result<Vec<usize>, u16> {
        argc(args, 2, 2)?;
        let data = self.frequency_numbers(&args[0])?;
        let bins = self.frequency_numbers(&args[1])?;
        // OpenOffice reports a value error when either sequence has no numeric entries.
        if data.is_empty() || bins.is_empty() {
            return Err(err::NO_VALUE);
        }
        let overflow = bins.len();
        let mut bins: Vec<_> = bins.into_iter().enumerate().collect();
        bins.sort_by(|a, b| a.1.partial_cmp(&b.1).unwrap());
        let mut counts = vec![0; overflow + 1];
        for value in data {
            let bin = bins.partition_point(|&(_, upper)| cmp_num(upper, value) == Ordering::Less);
            // Count in sorted order while leaving the result in the caller's bin order.
            let target = bins.get(bin).map_or(overflow, |&(original, _)| original);
            counts[target] += 1;
        }
        Ok(counts)
    }

    fn unit_order(&self, args:&[Expr])->Result<usize,u16>{
        argc(args,1,1)?;
        let n=self.num(&args[0])?.floor();
        if !(1.0..=1000.0).contains(&n){return Err(err::ILLEGAL_ARGUMENT);}
        Ok(n as usize)
    }

    fn numeric_matrix(&self, expr: &Expr) -> Result<Vec<Vec<f64>>, u16> {
        self.matrix_argument(expr)?.into_iter().map(|row| row.into_iter().map(|value| {
            match value {
                Value::Num(n) => Ok(n),
                Value::Bool(b) => Ok(b as u8 as f64),
                Value::Err(e) => Err(e),
                _ => Err(err::NO_VALUE),
            }
        }).collect()).collect()
    }

    // Eliminate with partial pivoting and, when requested, apply the same row
    // operations to an identity matrix to obtain the inverse.
    fn square_matrix(&self, args: &[Expr], invert: bool) -> Result<(f64, Option<Vec<Vec<Value>>>), u16> {
        argc(args, 1, 1)?;
        let mut left = self.numeric_matrix(&args[0])?;
        let size = left.len();
        if left[0].len() != size || size > 256 {
            return Err(err::ILLEGAL_ARGUMENT);
        }
        let mut right = invert.then(|| (0..size).map(|r|
            (0..size).map(|c| if r == c { 1.0 } else { 0.0 }).collect::<Vec<_>>()
        ).collect::<Vec<_>>());
        let mut determinant = 1.0;
        for col in 0..size {
            let pivot = (col..size).max_by(|&r, &s| left[r][col].abs().total_cmp(&left[s][col].abs())).unwrap();
            let divisor = left[pivot][col];
            if divisor == 0.0 {
                return Ok((0.0, None));
            }
            if pivot != col {
                left.swap(col, pivot);
                if let Some(ref mut rhs) = right {
                    rhs.swap(col, pivot);
                }
                determinant = -determinant;
            }
            determinant *= divisor;
            for c in col..size {
                left[col][c] /= divisor;
            }
            if let Some(ref mut rhs) = right {
                for value in &mut rhs[col] {
                    *value /= divisor;
                }
            }
            for r in if invert { 0 } else { col + 1 }..size {
                if r == col {
                    continue;
                }
                let multiplier = left[r][col];
                if multiplier == 0.0 {
                    continue;
                }
                for c in col..size {
                    left[r][c] -= multiplier * left[col][c];
                }
                if let Some(ref mut rhs) = right {
                    for c in 0..size {
                        rhs[r][c] -= multiplier * rhs[col][c];
                    }
                }
            }
        }
        let inverse = right.map(|rows| rows.into_iter().map(|row| row.into_iter()
            .map(|n| finite(n).map(Value::Num)).collect()).collect::<Result<Vec<_>, _>>()).transpose()?;
        Ok((determinant, inverse))
    }

    fn multiply_matrices(&self, args: &[Expr]) -> Result<Vec<Vec<Value>>, u16> {
        argc(args, 2, 2)?;
        let left = self.numeric_matrix(&args[0])?;
        let right = self.numeric_matrix(&args[1])?;
        let width = right[0].len();
        if left[0].len() != right.len()
            || left.len() as u64 * width as u64 * right.len() as u64 > 10_000_000
        {
            return Err(err::ILLEGAL_ARGUMENT);
        }
        left.iter().map(|row| (0..width).map(|col| {
            let result = row.iter().zip(&right).map(|(a, b)| a * b[col]).sum();
            finite(result).map(Value::Num)
        }).collect()).collect()
    }

    fn lookup_arity(function: F) -> Option<(usize, usize)> {
        match function {
            F::VLookup | F::HLookup => Some((3, 4)),
            F::Lookup | F::Match => Some((2, 3)),
            _ => None,
        }
    }

    fn lookup_keys(&self, function: F, args: &[Expr], keys: Vec<Vec<Value>>) -> Result<Vec<Vec<Value>>, u16> {
        match function {
            F::VLookup | F::HLookup => self.table_lookup(args, keys, function == F::VLookup),
            F::Lookup => self.vector_lookup(args, keys),
            F::Match => self.match_keys(args, keys),
            _ => Err(err::ILLEGAL_ARGUMENT),
        }
    }

    fn map_lookup_keys(keys: Vec<Vec<Value>>, mut find: impl FnMut(&Value) -> Result<Value, u16>) -> Vec<Vec<Value>> {
        keys.into_iter().map(|row| row.into_iter().map(|key| match key {
            Value::Err(_) => key,
            _ => find(&key).unwrap_or_else(Value::Err),
        }).collect()).collect()
    }

    fn match_keys(&self, args: &[Expr], keys: Vec<Vec<Value>>) -> Result<Vec<Vec<Value>>, u16> {
        let items = if let Some(matrix) = self.matrix(&args[1])? {
            if matrix.len() > 1 && matrix[0].len() > 1 {
                return Err(err::ILLEGAL_ARGUMENT);
            }
            matrix.into_iter().flatten().enumerate().map(|(i, value)| (i as u32 + 1, value)).collect()
        } else {
            self.vector(&self.range(&args[1])?)?
        };
        let mode = self.opt_num(args, 2, 1.0)?;
        let mode = if mode > 0.0 {
            1
        } else if mode < 0.0 {
            -1
        } else {
            0
        };
        Ok(Self::map_lookup_keys(keys, |key| {
            self.lookup(key, &items, mode).map(|position| Value::Num(position as f64))
        }))
    }

    fn vector_lookup(&self, args: &[Expr], keys: Vec<Vec<Value>>) -> Result<Vec<Vec<Value>>, u16> {

        enum Table {
            Range(Area),
            Values(Vec<Vec<Value>>),
        }
        let table = |expr: &Expr| -> Result<Table, u16> {
            if let Some(values) = self.matrix(expr)? {
                return Ok(Table::Values(values));
            }
            Ok(match self.eval(expr) {
                Arg::R(area) => Table::Range(area),
                Arg::V(value) => Table::Values(vec![vec![value]]),
            })
        };
        let shape = |table: &Table| match table {
            Table::Range(area) => ((area.r2 - area.r1 + 1) as usize, (area.c2 - area.c1 + 1) as usize),
            Table::Values(values) => (values.len(), values[0].len()),
        };
        let search = table(&args[1])?;
        let (rows, columns) = shape(&search);
        let vertical = rows >= columns;
        let result = match args.get(2) {
            Some(expr) if !matches!(expr, Expr::Missing) => {
                let result = table(expr)?;
                let (height, width) = shape(&result);
                if rows > 1 && columns > 1 || height > 1 && width > 1 {
                    return Err(err::ILLEGAL_PARAMETER);
                }
                Some((result, if height == 1 && width == 1 { vertical } else { width == 1 }))
            }
            _ => None,
        };

        let items = match &search {
            Table::Range(area) => {
                let first = if vertical { Area { c2: area.c1, ..*area } }
                    else { Area { r2: area.r1, ..*area } };
                self.vector(&first)?
            }
            Table::Values(values) if vertical =>
                values.iter().enumerate().map(|(i, row)| (i as u32 + 1, row[0].clone())).collect(),
            Table::Values(values) =>
                values[0].iter().enumerate().map(|(i, value)| (i as u32 + 1, value.clone())).collect(),
        };
        Ok(Self::map_lookup_keys(keys, |key| {
            let mut position = None;
            if let Value::Text(text) = key {
                if let Some(regex) = criterion_pattern(text, self.wb.criteria_pattern, self.wb.criteria_whole_cell) {
                    position = items.iter().rev().find_map(|(index, value)| {
                        matches!(value, Value::Text(candidate) if regex.is_match(candidate)).then_some(*index)
                    });
                } else if !self.wb.criteria_whole_cell && !text.is_empty() {
                    let needle = text.to_lowercase();
                    position = items.iter().rev().find_map(|(index, value)| {
                        matches!(value, Value::Text(candidate) if candidate.to_lowercase().contains(&needle)).then_some(*index)
                    });
                }
            }
            if position.is_none() {
                for (index, value) in &items {
                    if !matches!(value, Value::Err(_)) && self.compare(value, key, false)? == Ordering::Greater {
                        break;
                    }
                    position = Some(*index);
                }
            }
            let index = position.ok_or(err::NA)? as usize - 1;
            let (result, row, column) = if let Some((result, result_vertical)) = &result {
                let (row, column) = if *result_vertical { (index, 0) } else { (0, index) };
                (result, row, column)
            } else {
                let (row, column) = if vertical { (index, columns - 1) } else { (rows - 1, index) };
                (&search, row, column)
            };
            match result {
                Table::Range(area) => {
                    let row = area.r1 as usize + row;
                    let column = area.c1 as usize + column;
                    if row >= crate::formula::MAX_ROW as usize || column >= crate::formula::MAX_COL as usize {
                        return Err(err::NA);
                    }
                    Ok(self.wb.value_at(area.sheet, row as u32, column as u32))
                }
                Table::Values(values) => values.get(row).and_then(|row| row.get(column)).cloned().ok_or(err::NA),
            }
        }))
    }

    fn table_lookup(&self, a: &[Expr], keys: Vec<Vec<Value>>, vertical: bool) -> Result<Vec<Vec<Value>>, u16> {
        let idx = self.num(&a[2])?.floor();
        if let Some(table) = self.matrix(&a[1])? {
            let span = if vertical { table[0].len() } else { table.len() };
            if idx < 1.0 || idx > span as f64 {
                return Err(err::ILLEGAL_ARGUMENT);
            }
            let count = if vertical { table.len() } else { table[0].len() };
            let item = |i: usize, j: usize| if vertical { &table[i][j] } else { &table[j][i] };
            let first: Vec<_> = (0..count).map(|i| (i as u32, item(i, 0).clone())).collect();
            let sorted = truthy(self.opt_num(a, 3, 1.0)?);
            return Ok(Self::map_lookup_keys(keys, |key| {
                let pos = self.lookup(key, &first, sorted as i32)?;
                Ok(item(pos as usize, idx as usize - 1).clone())
            }));
        }
        let t = self.range(&a[1])?;
        let span = if vertical { t.c2 - t.c1 } else { t.r2 - t.r1 } as f64 + 1.0;
        if idx < 1.0 || idx > span {
            return Err(err::ILLEGAL_ARGUMENT);
        }
        let sorted = truthy(self.opt_num(a, 3, 1.0)?);
        let first = if vertical { Area { c2: t.c1, ..t } } else { Area { r2: t.r1, ..t } };
        let first = self.vector(&first)?;
        let off = idx as u32 - 1;
        Ok(Self::map_lookup_keys(keys, |key| {
            let pos = self.lookup(key, &first, sorted as i32)? - 1;
            Ok(if vertical {
                self.wb.value_at(t.sheet, t.r1 + pos, t.c1 + off)
            } else {
                self.wb.value_at(t.sheet, t.r1 + off, t.c1 + pos)
            })
        }))
    }

    fn indirect_r1c1(&self, reference: &str) -> Result<Arg, u16> {
        let (sheet, cells) = match reference.rsplit_once(['!', '.']) {
            Some((name, cells)) => {
                let name = name.trim_start_matches('$');
                let name = name.strip_prefix('\'').and_then(|s| s.strip_suffix('\'')).unwrap_or(name);
                let sheet = self.wb.sheet_index(&name.replace("''", "'")).ok_or(err::NO_REF)?;
                (sheet, cells)
            }
            None => (self.sheet, reference),
        };
        let axis = |s: &str, home: u32, limit: u32| {
            let index = if s.is_empty() {
                home as i64
            } else if let Some(offset) = s.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
                home as i64 + offset.parse::<i32>().map_err(|_| err::NO_REF)? as i64
            } else {
                s.parse::<u32>().map_err(|_| err::NO_REF)? as i64 - 1
            };
            if (0..limit as i64).contains(&index) { Ok(index as u32) } else { Err(err::NO_REF) }
        };
        let endpoint = |address: &str| -> Result<(u32, u32), u16> {
            let (r, c) = address.strip_prefix('R').and_then(|s| s.split_once('C')).ok_or(err::NO_REF)?;
            Ok((axis(r, self.row, crate::formula::MAX_ROW)?, axis(c, self.col, crate::formula::MAX_COL)?))
        };
        let cells = cells.to_ascii_uppercase();
        let (first, last) = cells.split_once(':').unwrap_or((&cells, &cells));
        let (r, c) = endpoint(first)?;
        let (rr, cc) = endpoint(last)?;
        Ok(Arg::R(Area { sheet, r1: r.min(rr), c1: c.min(cc), r2: r.max(rr), c2: c.max(cc) }))
    }

    fn serial_parts(&self, e: &Expr) -> Result<(i64, i64, i64), u16> {
        value::serial_to_ymd(self.num(e)?, self.wb.null_date).ok_or(err::ILLEGAL_ARGUMENT)
    }

    fn complex(&self, f: F, args: &[Expr]) -> Result<Arg, u16> {
        use F::*;
        use crate::complex::Number;
        if f == Complex {
            argc(args, 2, 3)?;
            let suffix = if args.len() == 3 { self.text(&args[2])? } else { "i".into() };
            if !matches!(&*suffix, "i" | "j") {
                return Err(err::ILLEGAL_ARGUMENT);
            }
            return text(Number(self.num(&args[0])?, self.num(&args[1])?).render(&suffix)?);
        }
        match f {
            ImSum | ImProduct => argc(args, 1, 255)?,
            ImPower | ImDiv | ImSub => argc(args, 2, 2)?,
            _ => argc(args, 1, 1)?,
        }
        let mut suffix = None;
        let mut read = |v: Value| {
            let raw = self.to_text(&v)?;
            Number::parse(&raw, &mut suffix)
        };
        let result = if matches!(f, ImSum | ImProduct) {
            let mut total = Number(if f == ImSum { 0.0 } else { 1.0 }, 0.0);
            let mut add = |v: Value| -> Result<(), u16> {
                let number = read(v)?;
                total = if f == ImSum { total + number } else { total * number };
                Ok(())
            };
            for arg in args {
                match self.eval(arg) {
                    Arg::R(area) => self.each_cell(&area, &mut |_, _, cell| add(self.wb.cell_value(cell)))?,
                    Arg::V(v) => add(v)?,
                }
            }
            total
        } else {
            let z = read(self.val(&args[0]))?;
            match f {
                ImReal => return num(z.0),
                Imaginary => return num(z.1),
                ImAbs => return num(z.0.hypot(z.1)),
                ImArgument if z.0 == 0.0 && z.1 == 0.0 => return Err(err::DIV_ZERO),
                ImArgument => return num(z.1.atan2(z.0)),
                ImDiv => z.divide(read(self.val(&args[1]))?)?,
                ImSub => z - read(self.val(&args[1]))?,
                ImPower => z.power(self.num(&args[1])?),
                _ => z.unary(f)?,
            }
        };
        text(result.render(suffix.unwrap_or("i"))?)
    }

    fn subtotal(&self, args: &[Expr]) -> Result<Arg, u16> {
        use F::*;
        argc(args, 2, 255)?;
        let code = self.num(&args[0])?;
        if code != code.trunc() || !(1.0..=11.0).contains(&code) {
            return Err(err::ILLEGAL_ARGUMENT);
        }
        let methods = [Average, Count, CountA, Max, Min, Product, StDev, StDevP, Sum, Var, VarP];
        let method = *methods.get(code as usize - 1).ok_or(err::ILLEGAL_ARGUMENT)?;
        let mut values = Vec::new();
        for arg in &args[1..] {
            let area = self.range(arg)?;
            self.each_cell(&area, &mut |row, _, cell| {
                if self.wb.filtered_row(area.sheet, row) {
                    return Ok(());
                }
                if let Cell::Formula(id) = cell {
                    let mut nested = false;
                    self.wb.formulas[*id as usize].expr.walk(&mut |e| {
                        nested |= matches!(e, Expr::Func(Subtotal, _));
                    });
                    if nested {
                        return Ok(());
                    }
                }
                match self.wb.cell_value(cell) {
                    Value::Num(n) => values.push(Expr::Num(n)),
                    Value::Bool(b) => values.push(Expr::Num(b as u8 as f64)),
                    Value::Text(t) if method == CountA => values.push(Expr::Str(t)),
                    Value::Err(e) => values.push(Expr::Err(e)),
                    _ => {}
                }
                Ok(())
            })?;
        }
        if values.is_empty() && method == Product {
            return num(0.0);
        }
        self.call(method, &values)
    }

    fn database(&self, f: F, args: &[Expr]) -> Result<Arg, u16> {
        use F::*;
        argc(args, 3, 3)?;
        let db = self.range(&args[0])?;
        let criteria = self.range(&args[2])?;
        if db.r1 == db.r2 || criteria.r1 == criteria.r2 {
            return Err(err::ILLEGAL_ARGUMENT);
        }
        let header = |name: &Value| {
            (db.c1..=db.c2).find(|&col| {
                self.compare(&self.wb.value_at(db.sheet, db.r1, col), name, false) == Ok(Ordering::Equal)
            }).ok_or(err::ILLEGAL_ARGUMENT)
        };
        let field = match self.val(&args[1]) {
            Value::Num(n) if n >= 1.0 && n <= (db.c2 - db.c1 + 1) as f64 => db.c1 + n as u32 - 1,
            Value::Text(name) => header(&Value::Text(name))?,
            Value::Err(e) => return Err(e),
            _ => return Err(err::ILLEGAL_ARGUMENT),
        };
        // Conditions on one row are ANDed. Each further row is an alternative.
        let mut alternatives = std::collections::BTreeMap::<u32, Vec<(u32, Crit)>>::new();
        self.each_cell(&criteria, &mut |row, col, cell| {
            if row != criteria.r1 {
                let field = header(&self.wb.value_at(criteria.sheet, criteria.r1, col))?;
                alternatives.entry(row).or_default().push((field, self.criterion(&self.wb.cell_value(cell))?));
            }
            Ok(())
        })?;
        let mut count = 0;
        let mut total = 0.0;
        let mut selected = None;
        let mut samples = Vec::new();
        let end = db.r2.min(self.wb.sheets[db.sheet as usize].extent().0.saturating_sub(1));
        for row in db.r1 + 1..=end {
            if !alternatives.is_empty() && !alternatives.values().any(|conditions| {
                conditions.iter().all(|(col, test)| self.crit_match(test, &self.wb.value_at(db.sheet, row, *col)))
            }) {
                continue;
            }
            let value = self.wb.value_at(db.sheet, row, field);
            if f == DGet {
                if selected.replace(value).is_some() {
                    return Err(err::ILLEGAL_ARGUMENT);
                }
                continue;
            }
            match value {
                Value::Empty => {}
                _ if f == DCountA => count += 1,
                Value::Err(e) if f != DCount => return Err(e),
                Value::Num(x) => {
                    if matches!(f, DStDev | DStDevP | DVar | DVarP) {
                        samples.push(Expr::Num(x));
                    }
                    total = match f {
                        DMin | DMax | DProduct if count == 0 => x,
                        DMin => f64::min(total, x),
                        DMax => f64::max(total, x),
                        DProduct => total * x,
                        _ => total + x,
                    };
                    count += 1;
                }
                _ => {}
            }
        }
        match f {
            DStDev => self.call(StDev, &samples),
            DStDevP => self.call(StDevP, &samples),
            DVar => self.call(Var, &samples),
            DVarP => self.call(VarP, &samples),
            DGet => selected.map(Arg::V).ok_or(err::NO_VALUE),
            DCount | DCountA => num(count as f64),
            DAverage if count == 0 => Err(err::DIV_ZERO),
            DAverage => num(total / count as f64),
            _ => num(total),
        }
    }

    fn loan_components(&self, f: F, args: &[Expr]) -> Result<Arg, u16> {
        argc(args, 4, 6)?;
        let rate = self.num(&args[0])?;
        let period = self.num(&args[1])?;
        let periods = self.num(&args[2])?;
        let principal = self.num(&args[3])?;
        let future = self.opt_num(args, 4, 0.0)?;
        let timing = self.opt_num(args, 5, 0.0)?;
        if rate <= -1.0 || period < 1.0 || period > periods || period.fract() != 0.0
            || (timing != 0.0 && timing != 1.0)
        {
            return Err(err::ILLEGAL_ARGUMENT);
        }
        if rate == 0.0 {
            return num(if f == F::Ipmt { 0.0 } else { -(principal + future) / periods });
        }
        let growth = |n| n * rate.ln_1p();
        let factor = 1.0 + rate * timing;
        let payment = -(future + principal * growth(periods).exp()) / (growth(periods).exp_m1() / rate * factor);
        let previous = growth(period - 1.0);
        let balance = principal * previous.exp() + payment * factor * (previous.exp_m1() / rate);
        let interest = if timing == 1.0 && period == 1.0 { 0.0 } else { -balance * rate / factor };
        num(if f == F::Ipmt { interest } else { payment - interest })
    }

    fn cumulative_loan(&self, function: F, args: &[Expr]) -> Result<Arg, u16> {
        argc(args, 6, 6)?;
        if matches!(args[0], Expr::Missing) || matches!(args[5], Expr::Missing) {
            return Err(err::PARAMETER_EXPECTED);
        }
        let rate = self.num(&args[0])?;
        let periods = self.num(&args[1])?;
        let principal = self.num(&args[2])?;
        let start = self.num(&args[3])?.floor();
        let end = self.num(&args[4])?.floor();
        let advance = self.num(&args[5])? > 0.0;
        if rate <= 0.0 || periods <= 0.0 || principal <= 0.0 || start < 1.0 || end < start || end > periods {
            return Err(err::ILLEGAL_ARGUMENT);
        }

        let growth = rate.ln_1p();
        let timing = if advance { 1.0 + rate } else { 1.0 };
        let payment = -(principal / timing) * (rate / -(-growth * periods).exp_m1());
        let count = end - start + 1.0;
        // The first advance payment repays principal only. For later payments,
        // the principal is the change in the discounted value of remaining payments.
        let immediate = if advance && start == 1.0 { 1.0 } else { 0.0 };
        let discounted = (-growth * (periods - end)).exp();
        let principal_paid = payment * immediate
            - payment * discounted * ((-growth * (count - immediate)).exp_m1() / rate);
        num(if function == F::CumIpmt { payment * count - principal_paid } else { principal_paid })
    }

    fn interest_conversion(&self, function: F, args: &[Expr]) -> Result<Arg, u16> {
        argc(args, 2, 2)?;
        if args.iter().any(|argument| matches!(argument, Expr::Missing)) {
            return Err(err::PARAMETER_EXPECTED);
        }
        let rate = self.num(&args[0])?;
        let periods = self.num(&args[1])?.floor();
        if rate <= 0.0 || periods < 1.0 {
            return Err(err::ILLEGAL_ARGUMENT);
        }
        if function == F::Effective {
            num((1.0 + rate / periods).powf(periods) - 1.0)
        } else {
            num(periods * ((1.0 + rate).powf(1.0 / periods) - 1.0))
        }
    }

    fn annuity(&self, f: F, args: &[Expr]) -> Result<Arg, u16> {
        argc(args, 3, 5)?;
        let rate = self.num(&args[0])?;
        let second = self.num(&args[1])?;
        let third = self.num(&args[2])?;
        let fourth = self.opt_num(args, 3, 0.0)?;
        let timing = if self.opt_num(args, 4, 0.0)? == 0.0 { 1.0 } else { 1.0 + rate };
        if f == F::Nper {
            if rate == 0.0 {
                return if second == 0.0 { Err(err::DIV_ZERO) } else { num(-(third + fourth) / second) };
            }
            let payment = second * timing;
            return num(((payment - fourth * rate) / (payment + third * rate)).ln() / rate.ln_1p());
        }
        let growth = (1.0 + rate).powf(second);
        let factor = if rate == 0.0 {
            second
        } else if rate > -1.0 {
            (second * rate.ln_1p()).exp_m1() / rate
        } else {
            (growth - 1.0) / rate
        } * timing;
        match f {
            F::Fv => num(-(fourth * growth + third * factor)),
            F::Pv if growth == 0.0 => Err(err::DIV_ZERO),
            F::Pv => num(-(fourth + third * factor) / growth),
            _ if factor == 0.0 => Err(err::DIV_ZERO),
            _ => num(-(fourth + third * growth) / factor),
        }
    }

    fn annuity_rate(&self, args: &[Expr]) -> Result<Arg, u16> {
        argc(args, 3, 6)?;
        let periods = self.num(&args[0])?;
        let payment = self.num(&args[1])?;
        let principal = self.num(&args[2])?;
        let future = self.opt_num(args, 3, 0.0)?;
        let advance = self.opt_num(args, 4, 0.0)?;
        let guess = self.opt_num(args, 5, 0.1)?;
        if periods <= 0.0 {
            return Err(err::ILLEGAL_ARGUMENT);
        }
        let scale = payment.abs().max(principal.abs()).max(future.abs());
        if scale == 0.0 {
            return num(guess);
        }
        // An integral period count permits the rate iteration to pass
        // through -100%. A log-domain step alone cannot reach that root.
        // Use the direct balance for branch selection and keep the scaled
        // solver for the ordinary branch and ill-conditioned iterations.
        if periods.fract()==0.0 && periods>=2.0 && payment!=0.0 && guess> -1.0 {
            let mut rate=guess;
            for _ in 0..100 {
                let base=1.0+rate;
                let growth=base.powf(periods);
                let derivative=periods*base.powf(periods-1.0);
                let (factor,change)=if rate.abs()*periods<1e-5 {
                    let linear=periods*(periods-1.0)*0.5;
                    let quadratic=linear*(periods-2.0)/3.0;
                    (periods+rate*(linear+rate*quadratic),linear+2.0*rate*quadratic)
                } else {
                    let factor=(growth-1.0)/rate;
                    (factor,(derivative-factor)/rate)
                };
                let timing=1.0+advance*rate;
                let balance=principal*growth+payment*timing*factor+future;
                let slope=principal*derivative+payment*(advance*factor+timing*change);
                let magnitude=(principal*growth).abs()+(payment*timing*factor).abs()+future.abs();
                if !balance.is_finite() || !magnitude.is_finite() {break;}
                if balance==0.0 || balance.abs()<=1e-13*magnitude {
                    if rate<= -1.0 {return num(rate);}
                    break;
                }
                if slope==0.0 || !slope.is_finite() {break;}
                let next=rate-balance/slope;
                if !next.is_finite() || next==rate {break;}
                rate=next;
            }
        }
        // Explicit starting guesses at or below -100% already select
        // the other real branch of an integral annuity.
        let negative = guess <= -1.0;
        if negative && periods.fract() != 0.0 {
            return Err(err::NO_CONVERGENCE);
        }
        let factor = if negative && periods.rem_euclid(2.0) == 1.0 { -1.0 } else { 1.0 };
        let initial = if !negative { guess.ln_1p() }
            else if guess == -1.0 { 0.0 }
            else { (1.0 + guess).abs().ln() };
        let rate_at = |point: f64| if negative { -point.exp() - 1.0 } else { point.exp_m1() };
        if payment == 0.0 {
            if principal == 0.0 {
                return Err(err::NO_CONVERGENCE);
            }
            if future == 0.0 {
                if periods < 1.0 { return Err(err::NO_CONVERGENCE); }
                // At this endpoint the native iteration reduces the balance
                // below an absolute tolerance, approaching a total loss.
                let mut growth = 1.0 + guess;
                let step = 1.0 - 1.0 / periods;
                let limit = 1e-14_f64.ln() - principal.abs().ln();
                for _ in 0..=100 {
                    if periods * growth.abs().ln() <= limit { return num(growth - 1.0); }
                    growth *= step;
                }
                return Err(err::NO_CONVERGENCE);
            }
            if (factor > 0.0) != (principal.signum() != future.signum()) {
                return Err(err::NO_CONVERGENCE);
            }
            return num(rate_at((future.abs().ln() - principal.abs().ln()) / periods));
        }
        let (payment, principal, future) = (payment / scale, principal / scale, future / scale);
        let evaluate = |point| {
            let rate = rate_at(point);
            let growth_per_period = if negative { -point.exp() } else { point.exp() };
            // Discount when the trial has growth above one in magnitude. This
            // gives the same roots without forming a large power.
            let discount = point > 0.0;
            let exponent = if discount { -periods * point } else { periods * point };
            let growth = factor * exponent.exp();
            let (annuity, change) = if !negative && rate.abs() * periods.max(1.0) < 0.0001 {
                let adjacent = if discount { -periods - 1.0 } else { periods - 1.0 };
                let first = periods * adjacent / 2.0;
                let second = first * (adjacent - 1.0) / 3.0;
                (periods + rate * (first + rate * second), (first + 2.0 * rate * second) * growth_per_period)
            } else {
                let change = if factor == 1.0 { exponent.exp_m1() } else { growth - 1.0 };
                let factor_change = if discount { -change } else { change };
                let annuity = factor_change / rate;
                (annuity, (periods * growth - annuity * growth_per_period) / rate)
            };
            let timing = 1.0 + rate * advance;
            let timing_change = growth_per_period * advance;
            let transfers = payment * timing * annuity;
            let transfer_change = payment * (timing * change + timing_change * annuity);
            let (first, last, endpoint_change) = if discount {
                (principal, future * growth, -periods * future * growth)
            } else {
                (principal * growth, future, periods * principal * growth)
            };
            (first + transfers + last, endpoint_change + transfer_change, first.abs() + transfers.abs() + last.abs())
        };
        let (sum, _, magnitude) = evaluate(initial);
        if magnitude > 0.0 && sum.abs() <= magnitude * 1e-14 { return num(guess); }
        solve_annuity_return(initial, rate_at, evaluate)
    }

    // Evaluate the model with substitute references. The workbook and
    // dependency graph stay intact, including on error or manual recalc.
    fn table_operation(&self,args:&[Expr])->Result<Arg,u16>{
        use crate::formula::SAME_SHEET;
        if !matches!(args.len(),3|5){return Err(err::ILLEGAL_PARAMETER);}
        let address=|arg:&Expr|->Result<CRef,u16>{
            if !matches!(arg,Expr::Ref(_)|Expr::Name(_)){return Err(err::ILLEGAL_PARAMETER);}
            if matches!(arg,Expr::Name(n) if self.wb.name_last_sheet.contains_key(&n.to_uppercase())){
                return Err(err::ILLEGAL_PARAMETER);
            }
            let reference=self.range(arg)?;
            if reference.sheet!=self.sheet || !reference.is_cell(){return Err(err::ILLEGAL_PARAMETER);}
            Ok(CRef{sheet:SAME_SHEET,row:reference.r1,col:reference.c1,flags:0})
        };
        let model=address(&args[0])?;
        let Some(Cell::Formula(id))=self.wb.cell(self.sheet,model.row,model.col) else{return Err(err::ILLEGAL_PARAMETER)};
        let formula=&self.wb.formulas[*id as usize];
        let mut inputs=Vec::new();
        for pair in args[1..].chunks_exact(2){
            let input=address(&pair[0])?;
            let value=address(&pair[1])?;
            if inputs.iter().any(|(p,_,_):&(CRef,CRef,bool)|p.row==input.row && p.col==input.col){
                return Err(err::ILLEGAL_PARAMETER);
            }
            inputs.push((input,value,false));
        }
        if formula.src.is_some(){return Err(err::ILLEGAL_PARAMETER);}
        let mut budget=4096;
        let expression=self.table_expression(&formula.expr,&mut inputs,&mut budget,0)?;
        if inputs.iter().any(|(_,_,used)|!*used){return Err(err::ILLEGAL_PARAMETER);}
        let trial=Ctx{wb:self.wb,sheet:self.sheet,row:model.row,col:model.col};
        Ok(Arg::V(trial.val(&expression)))
    }

    // Expand only position-independent scalar models. Both the depth
    // and total work are bounded so cycles and repeated fan-out fail closed.
    fn table_expression(&self,e:&Expr,inputs:&mut [(CRef,CRef,bool)],budget:&mut usize,depth:u8)->Result<Expr,u16>{
        use crate::formula::SAME_SHEET;
        use Expr::{Ref,Num,Str,Missing,Paren,Neg,Plus,Percent,Bin,Func};
        if *budget==0 || depth>=48{return Err(err::ILLEGAL_PARAMETER);}
        *budget-=1;
        let next=|child:&Expr,inputs:&mut [(CRef,CRef,bool)],budget:&mut usize|
            self.table_expression(child,inputs,budget,depth+1);
        Ok(match e{
            Ref(r)=>{
                if r.sheet!=SAME_SHEET && r.sheet!=self.sheet as i32{return Err(err::ILLEGAL_PARAMETER);}
                if let Some((_,value,used))=inputs.iter_mut().find(|(i,_,_)|i.row==r.row && i.col==r.col){
                    *used=true;
                    Ref(*value)
                }else if let Some(Cell::Formula(id))=self.wb.cell(self.sheet,r.row,r.col){
                    let child=&self.wb.formulas[*id as usize];
                    if child.src.is_some(){return Err(err::ILLEGAL_PARAMETER);}
                    next(&child.expr,inputs,budget)?
                }else{Ref(*r)}
            }
            Expr::Name(n)=>{
                let area=self.range(e)?;
                if !area.is_cell() || area.sheet!=self.sheet || self.wb.name_last_sheet.contains_key(&n.to_uppercase()){
                    return Err(err::ILLEGAL_PARAMETER);
                }
                next(&Ref(CRef{sheet:SAME_SHEET,row:area.r1,col:area.c1,flags:0}),inputs,budget)?
            }
            Num(_)|Str(_)|Expr::Err(_)|Missing=>e.clone(),
            Paren(x)=>Paren(Box::new(next(x,inputs,budget)?)),
            Neg(x)=>Neg(Box::new(next(x,inputs,budget)?)),
            Plus(x)=>Plus(Box::new(next(x,inputs,budget)?)),
            Percent(x)=>Percent(Box::new(next(x,inputs,budget)?)),
            Bin(op,l,r)=>Bin(*op,Box::new(next(l,inputs,budget)?),Box::new(next(r,inputs,budget)?)),
            Func(f,args) if matches!(f,F::Sum|F::Product|F::Average|F::Min|F::Max)=>{
                let mut expanded=Vec::new();
                for arg in args {
                    if matches!(arg,Expr::Range(..)|Expr::Name(_)) {
                        if matches!(arg,Expr::Range(a,b) if a.sheet!=b.sheet) ||
                           matches!(arg,Expr::Name(n) if self.wb.name_last_sheet.contains_key(&n.to_uppercase())) {
                            return Err(err::ILLEGAL_PARAMETER);
                        }
                        let area=self.range(arg)?;
                        if area.sheet!=self.sheet{return Err(err::ILLEGAL_PARAMETER);}
                        // In 4.1.17, a one-input table treats the document
                        // origin like a second input for multi-cell ranges.
                        // A scalar reference, or a range on a later sheet,
                        // does not trigger the compatibility error.
                        if self.wb.openoffice_417 && inputs.len()==1 && area.sheet==0
                            && !area.is_cell() && area.contains(0,0) {
                            return Err(err::ILLEGAL_PARAMETER);
                        }
                        // Calc returns Err:504 when a trial substitutes a member
                        // of a multi-cell range instead of a scalar reference.
                        if inputs.iter().any(|(input,_,_)|area.contains(input.row,input.col)){
                            return Err(err::ILLEGAL_PARAMETER);
                        }
                        let count=u64::from(area.r2-area.r1+1)*u64::from(area.c2-area.c1+1);
                        if count>256 || count>*budget as u64 {return Err(err::ILLEGAL_PARAMETER);}
                        for row in area.r1..=area.r2 {
                            for col in area.c1..=area.c2 {
                                let cell=Ref(CRef{sheet:SAME_SHEET,row,col,flags:0});
                                expanded.push(next(&cell,inputs,budget)?);
                            }
                        }
                    }else{expanded.push(next(arg,inputs,budget)?);}
                }
                Func(*f,expanded)
            }
            Func(f,args) if matches!(f,F::Abs|F::Round|F::If)=>
                Func(*f,args.iter().map(|arg|next(arg,inputs,budget)).collect::<Result<_,_>>()?),
            _=>return Err(err::ILLEGAL_PARAMETER),
        })
    }

    fn call(&self, f: F, a: &[Expr]) -> Result<Arg, u16> {
        use F::*;
        // Preserve duplicate references in unions. A cell in two input areas
        // contributes once for each area, just as it would in separate arguments.
        fn unwrapped(mut expr: &Expr) -> &Expr {
            while let Expr::Paren(inner) = expr {
                expr = inner;
            }
            expr
        }
        fn append_union(expr: &Expr, out: &mut Vec<Expr>) {
            match unwrapped(expr) {
                Expr::Bin(Op::Union, left, right) => {
                    append_union(left, out);
                    append_union(right, out);
                }
                term => out.push(term.clone()),
            }
        }
        if matches!(f, Sum | Product | Average | Min | Max | Count | CountA | SumSq | Median | StDev | StDevP | Var | VarP
            | AveDev | DevSq | GeoMean | HarMean | Mode | Kurt | Skew | Gcd | Lcm
            | AverageA | MinA | MaxA | VarA | VarPA | StDevA | StDevPA)
            && a.iter().any(|e| matches!(unwrapped(e), Expr::Bin(Op::Union, _, _)))
        {
            let mut references = Vec::new();
            for expr in a {
                append_union(expr, &mut references);
            }
            return self.call(f, &references);
        }
        // Scalar aggregates consume each sheet of a 3D range and every entry of
        // a constant array. Other functions retain their own argument semantics.
        if matches!(f, Sum | Product | Average | Min | Max | Count | CountA | SumSq | Median | StDev | StDevP | Var | VarP
            | AveDev | DevSq | GeoMean | HarMean | Mode | Kurt | Skew | Gcd | Lcm
            | AverageA | MinA | MaxA | VarA | VarPA | StDevA | StDevPA)
            && a.iter().any(|e| Self::is_matrix_expression(e)
                || matches!(e, Expr::Range(x, y) if x.sheet != y.sheet)
                || matches!(e, Expr::Name(name) if self.wb.name_last_sheet.contains_key(&name.to_uppercase())))
        {
            let mut expanded = Vec::new();
            for expr in a {
                match expr {
                    Expr::Name(name) if self.wb.name_last_sheet.contains_key(&name.to_uppercase()) => {
                        let area = self.wb.named(name).ok_or(err::NO_NAME)?;
                        let last = self.wb.name_last_sheet[&name.to_uppercase()];
                        for sheet in area.sheet.min(last)..=area.sheet.max(last) {
                            let cell = |row, col| CRef { sheet: sheet as i32, row, col, flags: 0 };
                            expanded.push(Expr::Range(cell(area.r1, area.c1), cell(area.r2, area.c2)));
                        }
                    }
                    Expr::Range(x, y) if x.sheet != y.sheet => {
                        let first = self.wb.resolve(x, self.sheet).ok_or(err::NO_REF)?;
                        let last = self.wb.resolve(y, self.sheet).ok_or(err::NO_REF)?;
                        for index in first.min(last)..=first.max(last) {
                            let sheet = index as i32;
                            expanded.push(Expr::Range(CRef { sheet, ..*x }, CRef { sheet, ..*y }));
                        }
                    }
                    expression if Self::is_matrix_expression(expression) => {
                        let rows = self.matrix(expression)?.ok_or(err::ILLEGAL_ARGUMENT)?;
                        for value in rows.into_iter().flatten() {
                            match value {
                                Value::Num(n) => expanded.push(Expr::Num(n)),
                                Value::Bool(b) => expanded.push(Expr::Num(b as u8 as f64)),
                                Value::Text(t) if f == CountA => expanded.push(Expr::Str(t)),
                                Value::Err(code) => expanded.push(Expr::Err(code)),
                                _ => {}
                            }
                        }
                    }
                    _ => expanded.push(expr.clone()),
                }
            }
            return self.call(f, &expanded);
        }
        match f {
            Table=>self.table_operation(a),
            Subtotal => self.subtotal(a),
            Complex | ImReal | Imaginary | ImAbs | ImArgument | ImConjugate | ImCos | ImCosh | ImCot
            | ImCsc | ImCsch | ImDiv | ImExp | ImLn | ImLog10 | ImLog2 | ImPower | ImProduct | ImSec
            | ImSech | ImSin | ImSinh | ImSqrt | ImSub | ImSum | ImTan => self.complex(f, a),
            TextFn => {
                argc(a, 2, 2)?;
                let pattern = self.text(&a[1])?;
                text(value::format_pattern(self.num(&a[0])?, &pattern, self.wb.null_date)?)
            }
            FactDouble | SqrtPi => {
                argc(a,1,1)?;
                let x=self.num(&a[0])?;
                if x<0.0 {return Err(err::ILLEGAL_ARGUMENT);}
                if f==SqrtPi {return num((x*std::f64::consts::PI).sqrt());}
                if x>=301.0 {return Err(err::ILLEGAL_ARGUMENT);}
                let n=x.trunc() as u32;
                num((1..=n).rev().step_by(2).fold(1.0,|v,k|v*k as f64))
            }
            Delta | GeStep => {
                argc(a,1,2)?;
                let x=self.num(&a[0])?;
                let y=self.opt_num(a,1,0.0)?;
                let yes=if f==Delta {x==y} else {x>=y};
                num(if yes {1.0} else {0.0})
            }
            Quotient | MRound => {
                argc(a,2,2)?;
                let x=self.num(&a[0])?;
                let y=self.num(&a[1])?;
                if f==Quotient {
                    if y==0.0 {return Err(err::ILLEGAL_ARGUMENT);}
                    return num((x/y).trunc());
                }
                if y==0.0 {return num(0.0);}
                num((x/y).round()*y)
            }
            Base | Decimal => {
                argc(a,2,if f==Base {3} else {2})?;
                let base=self.num(&a[1])?.floor() as u32;
                if !(2..=36).contains(&base) {return Err(err::ILLEGAL_ARGUMENT);}
                if f==Base {
                    let n=self.num(&a[0])?.floor();
                    let width=self.opt_num(a,2,0.0)?.floor();
                    if !(0.0..=32767.0).contains(&width) || !(0.0..18446744073709551616.0).contains(&n) {
                        return Err(err::ILLEGAL_ARGUMENT);
                    }
                    return text(radix_text(n as u64,base,width as usize));
                }
                let raw=self.text(&a[0])?;
                let mut digits=raw.trim_start_matches([' ','\t']);
                if base==16 {
                    digits=digits.strip_prefix("0x").or_else(||digits.strip_prefix("0X"))
                        .or_else(||digits.strip_prefix(['x','X'])).unwrap_or(digits);
                    digits=digits.strip_suffix(['h','H']).unwrap_or(digits);
                } else if base==2 {digits=digits.strip_suffix(['b','B']).unwrap_or(digits);}
                let mut value=0.0;
                for c in digits.chars() {value=value*base as f64+c.to_digit(base).ok_or(err::ILLEGAL_ARGUMENT)? as f64;}
                num(value)
            }
            Bin2Dec | Bin2Oct | Bin2Hex | Oct2Bin | Oct2Dec | Oct2Hex |
            Hex2Bin | Hex2Dec | Hex2Oct | Dec2Bin | Dec2Oct | Dec2Hex => {
                let from=match f {Bin2Dec|Bin2Oct|Bin2Hex=>2,Oct2Bin|Oct2Dec|Oct2Hex=>8,Hex2Bin|Hex2Dec|Hex2Oct=>16,_=>10};
                let to=match f {Dec2Bin|Oct2Bin|Hex2Bin=>2,Dec2Oct|Bin2Oct|Hex2Oct=>8,Dec2Hex|Bin2Hex|Oct2Hex=>16,_=>10};
                argc(a,1,if to==10 {1} else {2})?;
                // The sign bit is the highest bit in ten digits of the source base.
                let value=if from==10 {
                    self.num(&a[0])?.trunc() as i64
                } else {
                    let digits=self.text(&a[0])?;
                    if digits.len()>10 || !digits.chars().all(|c|c.is_digit(from)) {return Err(err::ILLEGAL_ARGUMENT);}
                    let n=if digits.is_empty(){0}else{i64::from_str_radix(&digits,from).map_err(|_|err::ILLEGAL_ARGUMENT)?};
                    let modulus=(from as i64).pow(10);
                    if n>=modulus/2 {n-modulus} else {n}
                };
                if to==10 {return num(value as f64);}
                let modulus=(to as i64).pow(10);
                if !(-modulus/2..modulus/2).contains(&value){return Err(err::ILLEGAL_ARGUMENT);}
                let places=self.opt_num(a,1,1.0)?.trunc() as i32;
                if !(1..=10).contains(&places) {return Err(err::ILLEGAL_ARGUMENT);}
                let digits=radix_text(value.rem_euclid(modulus) as u64,to,places as usize);
                if a.len()>1 && value>=0 && digits.len()>places as usize {return Err(err::ILLEGAL_ARGUMENT);}
                text(digits)
            }
            Asc | Jis | Rot13 => {
                argc(a,1,1)?;
                let s=self.text(&a[0])?;
                if f==Rot13 {
                    return text(s.chars().map(|c|match c {
                        'a'..='m'|'A'..='M'=>(c as u8+13) as char,
                        'n'..='z'|'N'..='Z'=>(c as u8-13) as char,
                        _=>c,
                    }).collect());
                }
                text(convert_width(&s,f==Jis))
            }
            LenB | LeftB | RightB | MidB=>{
                argc(a,if f==MidB {3}else{1},if f==MidB {3}else if f==LenB {1}else{2})?;
                let s=self.text(&a[0])?;
                let len=s.chars().map(legacy_bytes).sum::<usize>();
                if f==LenB {return num(len as f64);}
                let count=self.opt_num(a,if f==MidB {2}else{1},1.0)?.trunc();
                if count<0.0 {return Err(err::ILLEGAL_ARGUMENT);}
                let start=if f==MidB {
                    let at=self.num(&a[1])?.trunc();
                    if at<1.0 {return Err(err::ILLEGAL_ARGUMENT);}
                    (at as usize)-1
                }else if f==RightB {len.saturating_sub(count as usize)}else{0};
                let end=start.saturating_add(count as usize);
                let mut pos=0;
                let mut out=String::new();
                for c in s.chars() {
                    let next=pos+legacy_bytes(c);
                    if pos>=end {break;}
                    if next>start && start<end {out.push(if pos<start || next>end {' '}else{c});}
                    pos=next;
                }
                text(out)
            }
            Fixed | Dollar=>{
                argc(a,1,if f==Fixed {3}else{2})?;
                let x=self.num(&a[0])?;
                let places=self.opt_num(a,1,2.0)?.trunc();
                if !(-99.0..=99.0).contains(&places){return Err(err::ILLEGAL_ARGUMENT);}
                let group=!truthy(self.opt_num(a,2,0.0)?);
                let rounded=round_to(x,places,0);
                let formatted=format!("{:.*}",places.max(0.0) as usize,rounded.abs());
                let (whole,frac)=formatted.split_once('.').unwrap_or((&formatted,""));
                let mut out=String::new();
                if rounded<0.0 {out.push('-');}
                if f==Dollar {out.push('$');}
                for (i,c) in whole.chars().enumerate() {
                    if group && i!=0 && (whole.len()-i)%3==0 {out.push(',');}
                    out.push(c);
                }
                if !frac.is_empty(){out.push('.');out.push_str(frac);}
                text(out)
            }
            Arabic => {
                argc(a,1,1)?;
                let source=self.text(&a[0])?;
                let (mut highest,mut sum)=(0,0i64);
                for symbol in source.chars().rev() {
                    let part=match symbol.to_ascii_uppercase(){
                        'M'=>1000,'D'=>500,'C'=>100,'L'=>50,'X'=>10,'V'=>5,'I'=>1,
                        _=>return Err(err::ILLEGAL_ARGUMENT),
                    };
                    sum+=if part<highest {-part} else {part};
                    highest=highest.max(part);
                }
                if !(0..=3999).contains(&sum){return Err(err::ILLEGAL_ARGUMENT);}
                num(sum as f64)
            }
            Clean => {
                argc(a,1,1)?;
                text(self.text(&a[0])?.chars().filter(|c|!c.is_control()).collect())
            }
            DateValue | TimeValue => {
                argc(a,1,1)?;
                let source=self.text(&a[0])?;
                let value=value::parse_iso_date(source.trim(),self.wb.null_date).map(|v|v.0);
                if f==DateValue {return num(value.ok_or(err::NO_VALUE)?.floor());}
                let clock=value::parse_time(source.trim()).or(value).ok_or(err::NO_VALUE)?;
                num(clock-clock.floor())
            }
            SheetNo | Sheets => {
                argc(a,0,1)?;
                if a.is_empty() {
                    return num(if f==Sheets {(self.wb.sheets.len()+self.wb.captures.len()) as f64} else {self.wb.sheet_number(self.sheet) as f64});
                }
                if f==Sheets {
                    if let Expr::Name(name)=&a[0] {
                        if let (Some(first),Some(last))=(self.wb.named(name),self.wb.name_last_sheet.get(&name.to_uppercase())) {
                            return num(self.wb.sheet_number(first.sheet).abs_diff(self.wb.sheet_number(*last)) as f64+1.0);
                        }
                    }
                }
                match self.eval(&a[0]) {
                    Arg::R(area)=>num(if f==Sheets {1.0} else {self.wb.sheet_number(area.sheet) as f64}),
                    Arg::V(Value::Text(name)) if f==SheetNo=>num(self.wb.sheet_number(self.wb.sheet_index(&name).ok_or(err::ILLEGAL_ARGUMENT)?) as f64),
                    Arg::V(Value::Err(code))=>Err(code),
                    _=>Err(err::ILLEGAL_ARGUMENT),
                }
            }
            Areas | IsRef => {
                argc(a,1,1)?;
                let mut items=Vec::new();
                append_union(&a[0],&mut items);
                let refs=items.iter().all(|e|matches!(self.eval(e),Arg::R(_)));
                if f==IsRef {boolean(refs)} else if refs {num(items.len() as f64)} else {Err(err::ILLEGAL_ARGUMENT)}
            }
            Roman => {
                argc(a, 1, 2)?;
                let mut n = self.num(&a[0])?.trunc() as i32;
                let mode = self.opt_num(a, 1, 0.0)?.trunc() as i32;
                if !(0..=3999).contains(&n) || !(0..=4).contains(&mode) {
                    return Err(err::ILLEGAL_ARGUMENT);
                }
                let symbols = [(1000, 'M'), (500, 'D'), (100, 'C'), (50, 'L'), (10, 'X'), (5, 'V'), (1, 'I')];
                let mut result = String::new();
                for (index, &(unit, symbol)) in symbols.iter().enumerate() {
                    while n >= unit {
                        n -= unit;
                        result.push(symbol);
                    }
                    let start = index + 2 - index % 2;
                    if start < symbols.len() && n >= unit - symbols[start].0 {
                        let mut smaller = start;
                        while smaller < (start + mode as usize).min(symbols.len() - 1) && n >= unit - symbols[smaller + 1].0 {
                            smaller += 1;
                        }
                        result.push(symbols[smaller].1);
                        result.push(symbol);
                        n -= unit - symbols[smaller].0;
                    }
                }
                text(result)
            }
            Indirect => {
                argc(a, 1, 2)?;
                let address = self.text(&a[0])?;
                if self.opt_num(a, 1, 1.0)? == 0.0 {
                    return self.indirect_r1c1(address.trim());
                }
                let address = address.trim();
                let normalized;
                let target = if let Some((sheet, cell)) = address.rsplit_once('!') {
                    let sheet = sheet.strip_prefix('$').unwrap_or(sheet);
                    let quoted = if sheet.starts_with('\'') && sheet.ends_with('\'') {
                        sheet.to_string()
                    } else {
                        format!("'{}'", sheet.replace('\'', "''"))
                    };
                    normalized = format!("{quoted}.{cell}");
                    normalized.as_str()
                } else {
                    address
                };
                let target = self.wb.compile(target, false).map_err(|_| err::NO_REF)?;
                match target {
                    Expr::Ref(_) | Expr::Range(..) | Expr::Name(_) => {
                        self.range(&target).map(Arg::R).map_err(|_| err::NO_REF)
                    }
                    _ => Err(err::NO_REF),
                }
            }
            Offset => {
                argc(a, 3, 5)?;
                let base = self.range(&a[0])?;
                let axis = |first: u32, last: u32, delta: f64, size: usize, limit: u32| {
                    let start = first as f64 + delta.trunc();
                    let length = self.opt_num(a, size, (last - first + 1) as f64)?.trunc();
                    if start < 0.0 || length < 1.0 || start + length > limit as f64 {
                        return Err(err::NO_REF);
                    }
                    Ok((start as u32, (start + length - 1.0) as u32))
                };
                let (r1, r2) = axis(base.r1, base.r2, self.num(&a[1])?, 3, crate::formula::MAX_ROW)?;
                let (c1, c2) = axis(base.c1, base.c2, self.num(&a[2])?, 4, crate::formula::MAX_COL)?;
                Ok(Arg::R(Area { sheet: base.sheet, r1, r2, c1, c2 }))
            }
            DSum | DCount | DCountA | DAverage | DMin | DMax | DProduct | DGet | DStDev | DStDevP | DVar | DVarP => self.database(f, a),
            Pv | Fv | Pmt | Nper => self.annuity(f, a),
            Rate => self.annuity_rate(a),
            Ipmt | Ppmt => self.loan_components(f, a),
            CumIpmt | CumPrinc => self.cumulative_loan(f, a),
            Effective | Nominal => self.interest_conversion(f, a),
            Irr => {
                argc(a, 1, 2)?;
                self.range(&a[0])?;
                let flows = self.nums(&a[..1])?;
                solve_return(&flows, |index| index as f64, || self.opt_num(a, 1, 0.1))
            }
            Xirr => {
                argc(a, 2, 3)?;
                let (flows, periods) = self.dated_flows(&a[0], &a[1])?;
                if periods.iter().any(|&period| period < 0.0) {
                    return Err(err::ILLEGAL_ARGUMENT);
                }
                solve_return(&flows, |index| periods[index], || self.opt_num(a, 2, 0.1))
            }
            Xnpv => {
                argc(a, 3, 3)?;
                let rate = self.num(&a[0])?;
                if rate <= -1.0 {
                    return Err(err::ILLEGAL_ARGUMENT);
                }
                let (flows, periods) = self.dated_flows(&a[1], &a[2])?;
                let log_rate = rate.ln_1p();
                let (mut value, mut magnitude) = (0.0, 0.0);
                for (amount, period) in flows.into_iter().zip(periods) {
                    let term = amount * (-period * log_rate).exp();
                    value += term;
                    magnitude += term.abs();
                }
                if magnitude.is_finite() && value.abs() <= magnitude * (4.0 * f64::EPSILON) {
                    return num(0.0);
                }
                num(value)
            }
            Mirr => {
                argc(a, 3, 3)?;
                let flows = self.nums(&a[..1])?;
                let financing = 1.0 + self.num(&a[1])?;
                let reinvestment = 1.0 + self.num(&a[2])?;
                if financing <= 0.0 || reinvestment <= 0.0 {
                    return Err(err::ILLEGAL_ARGUMENT);
                }
                let mut present_cost = 0.0;
                let mut future_return = 0.0;
                let mut discount = 1.0;
                for flow in &flows {
                    future_return = future_return * reinvestment + flow.max(0.0);
                    present_cost -= flow.min(0.0) * discount;
                    discount /= financing;
                }
                if flows.len() < 2 || present_cost == 0.0 || future_return == 0.0 {
                    return Err(err::DIV_ZERO);
                }
                num(((future_return.ln() - present_cost.ln()) / (flows.len() - 1) as f64).exp_m1())
            }
            AmorLinc | AmorDegrc=>{
                argc(a,6,7)?;
                let cost=self.num(&a[0])?;
                let salvage=self.num(&a[3])?;
                let period=self.num(&a[4])?.trunc();
                let rate=self.num(&a[5])?;
                let basis=self.opt_num(a,6,0.0)?.trunc();
                if cost<0.0 || salvage<0.0 || salvage>cost || rate<=0.0 || !(0.0..=100000.0).contains(&period)
                    || self.serial_parts(&a[1])?>self.serial_parts(&a[2])? {return Err(err::ILLEGAL_ARGUMENT);}
                let fraction=match self.call(YearFrac,&[a[1].clone(),a[2].clone(),Expr::Num(basis)])? {
                    Arg::V(Value::Num(x))=>x,_=>return Err(err::ILLEGAL_ARGUMENT),
                };
                if f==AmorLinc {
                    let annual=cost*rate;
                    let first=annual*fraction;
                    return num(if period==0.0 {first.min(cost-salvage)}
                        else {(cost-salvage-first-(period-1.0)*annual).clamp(0.0,annual)});
                }
                let life=rate.recip();
                let multiplier=if life<3.0 {1.0}else if life<5.0 {1.5}else if life<=6.0 {2.0}else{2.5};
                let factor=rate*multiplier;
                let first=round_to(cost*factor*fraction,0.0,0);
                if period==0.0 {return num(first);}
                let mut balance=cost-first;
                for i in 1..=period as u32 {
                    let amount=round_to(balance*factor,0.0,0);
                    if balance-amount<salvage {
                        return num(if i==period as u32 {round_to(balance*0.5,0.0,0)}else{0.0});
                    }
                    if i==period as u32 {return num(amount);}
                    if amount==0.0 {break;}
                    balance-=amount;
                }
                num(0.0)
            }
            OddLPrice | OddLYield | OddFPrice | OddFYield=>{
                let first=matches!(f,OddFPrice|OddFYield);
                let required=if first {8}else{7};
                argc(a,required,required+1)?;
                let (settlement,maturity,origin)=(self.serial_parts(&a[0])?,self.serial_parts(&a[1])?,self.serial_parts(&a[2])?);
                let (rate,quote)=(self.num(&a[required-4])?,self.num(&a[required-3])?);
                let redemption=self.num(&a[required-2])?;
                let freq=self.num(&a[required-1])?.trunc();
                let basis=self.opt_num(a,required,0.0)?.trunc();
                if settlement>=maturity || origin>settlement || rate<0.0 || quote<0.0 || redemption<=0.0 ||
                    !matches!(freq as i64,1|2|4) || !(0.0..=4.0).contains(&basis){return Err(err::ILLEGAL_ARGUMENT);}
                let fraction=|i:usize,j:usize|->Result<f64,u16>{
                    match self.call(YearFrac,&[a[i].clone(),a[j].clone(),Expr::Num(basis)])?{
                        Arg::V(Value::Num(y))=>Ok(y),_=>Err(err::ILLEGAL_ARGUMENT)
                    }
                };
                if !first {
                    let due=redemption+rate*100.0*fraction(2,1)?;
                    let accrued=rate*100.0*fraction(2,0)?;
                    let term=fraction(0,1)?;
                    if term==0.0{return Err(err::DIV_ZERO);}
                    return num(if f==OddLPrice {due/(1.0+term*quote)-accrued}
                        else {(due/(quote+accrued)-1.0)/term});
                }
                let initial=self.serial_parts(&a[3])?;
                if initial<=settlement || initial>=maturity || origin==settlement {return Err(err::ILLEGAL_ARGUMENT);}
                // The 4.1.17 Analysis add-in accepts the arguments but returns
                // #VALUE! for both first-coupon functions. Preserve argument
                // errors above and keep the normal cash-flow engine available.
                if self.wb.openoffice_417 {
                    if f == OddFYield && quote == 0.0 { return Err(err::ILLEGAL_ARGUMENT); }
                    return Err(err::NO_VALUE);
                }
                let regular=coupon_period(initial,maturity,freq as i64,basis as i64)?;
                if regular.previous!=value::days_from_civil(initial.0,initial.1,initial.2) {return Err(err::ILLEGAL_ARGUMENT);}
                // Accumulate fractional coupon periods for short or long first coupons.
                let units=|start:(i64,i64,i64)|->Result<f64,u16>{
                    let p=coupon_period(start,initial,freq as i64,basis as i64)?;
                    Ok((p.periods-1) as f64+p.remaining/p.days)
                };
                let (paid,remaining)=(units(origin)?,units(settlement)?);
                let coupon=100.0*rate/freq;
                let periods=regular.periods as f64;
                let price=|yield_rate:f64|{
                    let k=(yield_rate/freq).ln_1p();
                    let stream=if k==0.0 {periods}else{-(-periods*k).exp_m1()/k.exp_m1()};
                    (paid*coupon+coupon*stream+redemption*(-periods*k).exp())*(-remaining*k).exp()
                        -(paid-remaining)*coupon
                };
                if f==OddFPrice{return num(price(quote));}
                if quote<=0.0 {return Err(err::ILLEGAL_ARGUMENT);}
                let (mut lo,mut hi)=(-freq+1e-9,1.0);
                while price(hi)>quote {hi*=2.0;if hi>1e10{return Err(err::NO_CONVERGENCE);}}
                for _ in 0..100 {
                    let mid=(lo+hi)/2.0;
                    if price(mid)>quote {lo=mid;}else{hi=mid;}
                }
                num((lo+hi)/2.0)
            }
            CoupDayBs | CoupDays | CoupDaysNc | CoupNcd | CoupPcd | CoupNum => {
                argc(a,3,4)?;
                let (start,end)=(self.serial_parts(&a[0])?,self.serial_parts(&a[1])?);
                let frequency=self.num(&a[2])?.trunc() as i64;
                let basis=self.opt_num(a,3,0.0)?.trunc() as i64;
                let schedule=coupon_period(start,end,frequency,basis)?;
                num(match f {
                    CoupDayBs=>schedule.elapsed,
                    CoupDays=>schedule.days,
                    CoupDaysNc=>schedule.remaining,
                    CoupNcd=>(schedule.next-self.wb.null_date) as f64,
                    CoupPcd=>(schedule.previous-self.wb.null_date) as f64,
                    _=>schedule.periods as f64,
                })
            }
            Duration=>{
                argc(a,3,3)?;
                let (rate,pv,fv)=(self.num(&a[0])?,self.num(&a[1])?,self.num(&a[2])?);
                if rate<=0.0 || pv<=0.0 || fv<=0.0 {return Err(err::ILLEGAL_ARGUMENT);}
                num((fv/pv).ln()/rate.ln_1p())
            }
            BondDuration | MDuration | Price | Yield=>{
                let duration=matches!(f,BondDuration|MDuration);
                let required=if duration {5}else{6};
                argc(a,required,required+1)?;
                let (start,end)=(self.serial_parts(&a[0])?,self.serial_parts(&a[1])?);
                let (rate,quote)=(self.num(&a[2])?,self.num(&a[3])?);
                let redemption=if duration {100.0}else{self.num(&a[4])?};
                let freq=self.num(&a[required-1])?.trunc();
                let basis=self.opt_num(a,required,0.0)?.trunc();
                if rate<0.0 || quote<0.0 || redemption<=0.0 {return Err(err::ILLEGAL_ARGUMENT);}
                let p=coupon_period(start,end,freq as i64,basis as i64)?;
                let coupon=100.0*rate/freq;
                let n=p.periods as f64;
                if duration {
                    let years=match self.call(YearFrac,&[a[0].clone(),a[1].clone(),Expr::Num(basis)])? {
                        Arg::V(Value::Num(y))=>y, _=>return Err(err::ILLEGAL_ARGUMENT),
                    };
                    let factor=1.0+quote/freq;
                    let (mut price,mut weighted)=(0.0,0.0);
                    for i in 1..=p.periods {
                        let period=years*freq-n+i as f64;
                        let amount=if i==p.periods {coupon+redemption}else{coupon};
                        let discounted=amount/factor.powf(period);
                        price+=discounted;
                        weighted+=period*discounted;
                    }
                    return num(weighted/price/freq/if f==MDuration {factor}else{1.0});
                }
                let clean_price=|y:f64|{
                    let k=(y/freq).ln_1p();
                    let stream=if k==0.0 {n}else{(-k*n).exp_m1()/(-k).exp_m1()};
                    (redemption*(-k*(n-1.0)).exp()+coupon*stream)*(-k*p.remaining/p.days).exp()
                        -coupon*p.elapsed/p.days
                };
                if f==Price {return num(clean_price(quote));}
                if quote<=0.0 {return Err(err::ILLEGAL_ARGUMENT);}
                if n==1.0 {
                    return num(((redemption+coupon)/(quote+coupon*p.elapsed/p.days)-1.0)*freq*p.days/p.remaining);
                }
                let (mut lo,mut hi)=(-freq+1e-10,1.0);
                while clean_price(hi)>quote {
                    hi*=2.0;
                    if hi>1e10 {return Err(err::NO_CONVERGENCE);}
                }
                for _ in 0..100 {
                    let mid=(lo+hi)/2.0;
                    if clean_price(mid)>quote {lo=mid;}else{hi=mid;}
                }
                num((lo+hi)/2.0)
            }
            AccrInt | AccrIntM | PriceMat | YieldMat => {
                let required=match f {AccrInt=>6,AccrIntM=>4,_=>5};
                argc(a,required,required+1)?;
                let basis=self.opt_num(a,required,0.0)?.trunc();
                let years=|first:usize,last:usize|->Result<f64,u16>{
                    if self.num(&a[first])?>self.num(&a[last])? {return Err(err::ILLEGAL_ARGUMENT);}
                    match self.call(YearFrac,&[a[first].clone(),a[last].clone(),Expr::Num(basis)])? {
                        Arg::V(Value::Num(y))=>Ok(y),_=>Err(err::ILLEGAL_ARGUMENT),
                    }
                };
                if matches!(f,AccrInt|AccrIntM) {
                    let end=if f==AccrInt {2}else{1};
                    let (rate,par)=(self.num(&a[end+1])?,self.opt_num(a,end+2,1000.0)?);
                    if rate<=0.0 || par<=0.0 {return Err(err::ILLEGAL_ARGUMENT);}
                    if f==AccrInt {
                        self.serial_parts(&a[1])?;
                        if !matches!(self.num(&a[5])? as i64,1|2|4) {return Err(err::ILLEGAL_ARGUMENT);}
                    }
                    return num(par*rate*years(0,end)?);
                }
                let (rate,amount)=(self.num(&a[3])?,self.num(&a[4])?);
                if rate<0.0 || amount<0.0 {return Err(err::ILLEGAL_ARGUMENT);}
                let (issue_end,issue_start,term)=(years(2,1)?,years(2,0)?,years(0,1)?);
                if term<=0.0 {return Err(err::ILLEGAL_ARGUMENT);}
                if f==PriceMat {num(100.0*((1.0+issue_end*rate)/(1.0+term*amount)-issue_start*rate))}
                else {num(((1.0+issue_end*rate)/(amount/100.0+issue_start*rate)-1.0)/term)}
            }
            DollarDe | DollarFr => {
                argc(a,2,2)?;
                let amount=self.num(&a[0])?;
                let denominator=self.num(&a[1])?.trunc();
                if denominator<1.0 {return Err(err::ILLEGAL_ARGUMENT);}
                let scale=10f64.powf(denominator.log10().ceil());
                let factor=if f==DollarDe {scale/denominator} else {denominator/scale};
                num(amount.trunc()+amount.fract()*factor)
            }
            IsPmt => {
                argc(a,4,4)?;
                let (rate,period,count,principal)=(self.num(&a[0])?,self.num(&a[1])?,self.num(&a[2])?,self.num(&a[3])?);
                if count==0.0 {return Err(err::DIV_ZERO);}
                num(rate*principal*(period/count-1.0))
            }
            Rri => {
                argc(a,3,3)?;
                let (periods,pv,fv)=(self.num(&a[0])?,self.num(&a[1])?,self.num(&a[2])?);
                if periods<=0.0 || pv==0.0 || fv/pv<0.0 {return Err(err::ILLEGAL_FP);}
                num((fv/pv).powf(1.0/periods)-1.0)
            }
            FvSchedule => {
                argc(a,2,2)?;
                let mut amount=self.num(&a[0])?;
                for v in self.statistic_values(&a[1])?.into_iter().flatten() {
                    match v {
                        Value::Num(x)=>amount*=1.0+x,
                        Value::Empty=>{},
                        Value::Err(code)=>return Err(code),
                        _=>return Err(err::ILLEGAL_ARGUMENT),
                    }
                }
                num(amount)
            }
            Intrate | Disc | PriceDisc | YieldDisc | Received => {
                argc(a,4,5)?;
                let start=self.num(&a[0])?.floor();
                let end=self.num(&a[1])?.floor();
                let (x,y)=(self.num(&a[2])?,self.num(&a[3])?);
                let basis=self.opt_num(a,4,0.0)?.trunc();
                if start>=end || x<=0.0 || y<=0.0 {return Err(err::ILLEGAL_ARGUMENT);}
                let fraction=match self.call(YearFrac,&[Expr::Num(start),Expr::Num(end),Expr::Num(basis)])? {
                    Arg::V(Value::Num(v)) if v>0.0=>v,
                    _=>return Err(err::ILLEGAL_ARGUMENT),
                };
                num(match f {
                    Intrate | YieldDisc=>(y-x)/x/fraction,
                    Disc=>(y-x)/y/fraction,
                    PriceDisc=>y*(1.0-x*fraction),
                    _ if y*fraction>=1.0=>return Err(err::ILLEGAL_ARGUMENT),
                    _=>x/(1.0-y*fraction),
                })
            }
            TBillPrice | TBillYield | TBillEq => {
                argc(a,3,3)?;
                let start=self.serial_parts(&a[0])?;
                let maturity=self.num(&a[1])?.floor();
                let elapsed=maturity-self.num(&a[0])?.floor();
                let input=self.num(&a[2])?;
                if !(1.0..=365.0).contains(&elapsed) || input<=0.0 {return Err(err::ILLEGAL_ARGUMENT);}
                // The OpenOffice analysis add-in includes the maturity day
                // in the 30/360 interval, including at month boundaries.
                let after=value::serial_to_ymd(maturity+1.0,self.wb.null_date).ok_or(err::ILLEGAL_ARGUMENT)?;
                let days=days_360(start,after,false) as f64;
                num(match f {
                    TBillPrice=>100.0*(1.0-input*days/360.0),
                    TBillYield=>(100.0-input)/input*360.0/days,
                    _=>365.0*input/(360.0-input*days),
                })
            }
            Npv => {
                argc(a, 2, 255)?;
                let base = 1.0 + self.num(&a[0])?;
                if base == 0.0 {
                    return Err(err::DIV_ZERO);
                }
                let mut discount = 1.0;
                let mut total = 0.0;
                self.each_num(&a[1..], &mut |cash| {
                    discount /= base;
                    total += cash * discount;
                })?;
                num(total)
            }
            Db | Ddb => {
                argc(a, 4, 5)?;
                if a.iter().any(|arg| matches!(arg, Expr::Missing)) {
                    return Err(err::PARAMETER_EXPECTED);
                }
                let cost = self.num(&a[0])?;
                let salvage = self.num(&a[1])?;
                let life = self.num(&a[2])?;
                let period = self.num(&a[3])?;
                if salvage < 0.0 || cost < salvage || life <= 0.0 || period < 1.0 {
                    return Err(err::ILLEGAL_ARGUMENT);
                }

                if f == Db {
                    let months = self.opt_num(a, 4, 12.0)?.floor();
                    let period = period.floor();
                    if !(1.0..=12.0).contains(&months) || period > life + 1.0 {
                        return Err(err::ILLEGAL_ARGUMENT);
                    }
                    if cost == 0.0 {
                        return num(0.0);
                    }
                    let rate = round_to(1.0 - (salvage / cost).powf(1.0 / life), 3.0, 0);
                    let first = cost * rate * (months / 12.0);
                    if period == 1.0 {
                        return num(first);
                    }
                    let prior_balance = (cost - first) * (1.0 - rate).powf(period - 2.0);
                    let fraction = if period > life { (12.0 - months) / 12.0 } else { 1.0 };
                    num(prior_balance * rate * fraction)
                } else {
                    let factor = self.opt_num(a, 4, 2.0)?;
                    if factor <= 0.0 || period > life {
                        return Err(err::ILLEGAL_ARGUMENT);
                    }
                    let rate = (factor / life).min(1.0);
                    let prior_balance = cost * (1.0 - rate).powf(period - 1.0);
                    num((prior_balance * rate).min((prior_balance - salvage).max(0.0)))
                }
            }
            Vdb => {
                argc(a, 5, 7)?;
                if a.iter().any(|arg| matches!(arg, Expr::Missing)) {
                    return Err(err::PARAMETER_EXPECTED);
                }
                let cost = self.num(&a[0])?;
                let salvage = self.num(&a[1])?;
                let life = self.num(&a[2])?;
                let start = self.num(&a[3])?;
                let end = self.num(&a[4])?;
                let factor = self.opt_num(a, 5, 2.0)?;
                let no_switch = truthy(self.opt_num(a, 6, 0.0)?);
                if salvage < 0.0 || cost < salvage || life <= 0.0 || start < 0.0
                    || end < start || end > life || factor <= 0.0 {
                    return Err(err::ILLEGAL_ARGUMENT);
                }
                if start == end {
                    return num(0.0);
                }

                let rate = (factor / life).min(1.0);
                let book = |period| declining_book_value(cost, salvage, rate, period);
                if no_switch {
                    return num(book(start) - book(end));
                }

                // Calc restarts late fractional intervals at half of the asset's life.
                let half_life = life / 2.0;
                let (balance, elapsed) = if start.fract() != 0.0 && factor > 1.0 && start >= half_life {
                    (book(half_life), half_life)
                } else {
                    (cost - depreciation_before(cost, salvage, life, rate, start), start)
                };
                num(depreciation_before(balance, salvage, life - elapsed, rate, end - start))
            }
            Sln | Syd => {
                let size = if f == Sln { 3 } else { 4 };
                argc(a, size, size)?;
                let amount = self.num(&a[0])? - self.num(&a[1])?;
                let life = self.num(&a[2])?;
                if life == 0.0 {
                    return Err(err::DIV_ZERO);
                }
                if f == Sln {
                    num(amount / life)
                } else {
                    let period = self.num(&a[3])?;
                    num(amount * 2.0 * (life - period + 1.0) / (life * (life + 1.0)))
                }
            }
            Sum => {
                let mut s = 0.0;
                self.each_num(a, &mut |n| s += n)?;
                num(s)
            }
            Product => {
                let (mut p, mut any) = (1.0, false);
                self.each_num(a, &mut |n| {
                    p *= n;
                    any = true;
                })?;
                num(if any { p } else { 0.0 })
            }
            Average => {
                let v = self.nums(a)?;
                if v.is_empty() {
                    return Err(err::DIV_ZERO);
                }
                num(v.iter().sum::<f64>() / v.len() as f64)
            }
            Min | Max => {
                let v = self.nums(a)?;
                let pick: fn(f64, f64) -> f64 = if f == Min { f64::min } else { f64::max };
                num(v.into_iter().reduce(pick).unwrap_or(0.0))
            }
            Count => {
                let mut n = 0.0;
                for e in a {
                    match self.eval(e) {
                        Arg::V(v) => {
                            if !matches!(v, Value::Empty | Value::Err(_)) && self.to_num(&v).is_ok() {
                                n += 1.0;
                            }
                        }
                        Arg::R(area) => self.each_cell(&area, &mut |_, _, cell| {
                            if matches!(self.wb.cell_value(cell), Value::Num(_) | Value::Bool(_)) {
                                n += 1.0;
                            }
                            Ok(())
                        })?,
                    }
                }
                num(n)
            }
            CountA => {
                let mut n = 0.0;
                for e in a {
                    match self.eval(e) {
                        Arg::V(Value::Empty) => {}
                        Arg::V(_) => n += 1.0,
                        Arg::R(area) => self.each_cell(&area, &mut |_, _, _| {
                            n += 1.0;
                            Ok(())
                        })?,
                    }
                }
                num(n)
            }
            CountBlank => {
                argc(a, 1, 1)?;
                let area = self.range(&a[0])?;
                let mut filled = 0.0;
                self.each_cell(&area, &mut |_, _, cell| {
                    if !matches!(self.wb.cell_value(cell), Value::Text(s) if s.is_empty()) {
                        filled += 1.0;
                    }
                    Ok(())
                })?;
                num((area.r2 - area.r1 + 1) as f64 * (area.c2 - area.c1 + 1) as f64 - filled)
            }
            SumIfs | CountIfs | AverageIfs => self.aggregate_criteria(f, a),
            SumIf => num(self.conditional(a, true)?.0),
            CountIf => num(self.conditional(a, false)?.1),
            AverageIf => {
                let (s, n) = self.conditional(a, true)?;
                if n == 0.0 {
                    return Err(err::DIV_ZERO);
                }
                num(s / n)
            }
            SumProduct => {
                argc(a, 1, 255)?;
                enum Grid {
                    Range(Area),
                    Values(Vec<Vec<Value>>),
                }
                let mut grids = Vec::new();
                let mut shape = None;
                for expr in a {
                    let mut operation = expr;
                    while let Expr::Paren(inner) = operation {
                        operation = inner;
                    }
                    let matrix = match operation {
                        Expr::Bin(Op::Add | Op::Sub | Op::Mul | Op::Div | Op::Pow | Op::Concat |
                            Op::Eq | Op::Ne | Op::Lt | Op::Le | Op::Gt | Op::Ge, _, _) =>
                            Some(self.native_matrix(operation)?),
                        _ => self.matrix(expr)?,
                    };
                    let (grid, dimensions) = if let Some(rows) = matrix {
                        let dimensions = (rows.len() as u32, rows[0].len() as u32);
                        (Grid::Values(rows), dimensions)
                    } else {
                        match self.eval(expr) {
                            Arg::R(area) => (Grid::Range(area), (area.r2 - area.r1 + 1, area.c2 - area.c1 + 1)),
                            Arg::V(Value::Err(error)) => return Err(error),
                            Arg::V(value) => (Grid::Values(vec![vec![value]]), (1, 1)),
                        }
                    };
                    if shape.replace(dimensions).is_some_and(|previous| previous != dimensions) {
                        return Err(err::NO_VALUE);
                    }
                    grids.push(grid);
                }
                let mut total = 0.0;
                let mut accumulate = |row: u32, col: u32| -> Result<(), u16> {
                    let mut product = 1.0;
                    for grid in &grids {
                        let value = match grid {
                            Grid::Range(area) => self.wb.value_at(area.sheet, area.r1 + row, area.c1 + col),
                            Grid::Values(rows) => rows[row as usize][col as usize].clone(),
                        };
                        match value {
                            Value::Num(n) => product *= n,
                            Value::Bool(b) => product *= b as u8 as f64,
                            Value::Err(e) => return Err(e),
                            _ => product = 0.0,
                        }
                    }
                    total += product;
                    Ok(())
                };
                match &grids[0] {
                    Grid::Range(area) => self.each_cell(area, &mut |r, c, _| accumulate(r - area.r1, c - area.c1))?,
                    Grid::Values(rows) => {
                        for r in 0..rows.len() {
                            for c in 0..rows[r].len() {
                                accumulate(r as u32, c as u32)?;
                            }
                        }
                    }
                }
                num(total)
            }
            // OpenFormula 6.16 and 6.18. Use a multiplicative recurrence
            // to avoid overflowing the factorial before division.
            Combin | Combina | Permut | PermutationA => {
                argc(a,2,2)?;
                let mut n = self.num(&a[0])?.floor();
                let k = self.num(&a[1])?.floor();
                // OpenOffice 4.1.17 applies k <= n even for repeated selections.
                if n < 0.0 || k < 0.0 || k > n { return Err(err::ILLEGAL_ARGUMENT); }
                if f == PermutationA { return num(n.powf(k)); }
                if f == Combina {
                    if n == 0.0 && k == 0.0 { return num(0.0); }
                    n += k - 1.0;
                }
                let steps = if f == Permut { k } else { k.min(n-k) };
                let mut answer = 1.0;
                for i in 0..steps as u64 {
                    let denominator = if f == Permut { 1.0 } else { i as f64 + 1.0 };
                    answer = finite(answer * ((n - i as f64) / denominator))?;
                }
                num(answer.round())
            }
            Gcd | Lcm => {
                argc(a,1,usize::MAX)?;
                let mut result = if f == Gcd { 0_u64 } else { 1_u64 };
                for v in self.nums(a)? {
                    if !(0.0..=9_007_199_254_740_991.0).contains(&v) { return Err(err::ILLEGAL_ARGUMENT); }
                    let item = v.floor() as u64;
                    let (mut x,mut y) = (result,item);
                    while y != 0 { (x,y) = (y,x%y); }
                    result = if f == Gcd { x } else if x == 0 { 0 }
                        else { (result/x).checked_mul(item).ok_or(err::ILLEGAL_FP)? };
                }
                num(result as f64)
            }
            SumSq => {
                let mut s = 0.0;
                self.each_num(a, &mut |n| s += n * n)?;
                num(s)
            }
            Abs | Sqrt | Int | Exp | Ln | Log10 | Sin | Cos | Tan | Asin | Acos | Atan | Sign | Even | Odd | Fact
            | Acot | Asinh | Acosh | Atanh | Acoth | Sinh | Cosh | Tanh | Coth | Cot | Csc | Csch | Sec | Sech
            | Degrees | Radians => {
                argc(a, 1, 1)?;
                let x = self.num(&a[0])?;
                let domain = |ok: bool| if ok { Ok(()) } else { Err(err::ILLEGAL_ARGUMENT) };
                num(match f {
                    Abs => x.abs(),
                    Sqrt => {
                        domain(x >= 0.0)?;
                        x.sqrt()
                    }
                    Int => x.floor(),
                    Exp => x.exp(),
                    Ln => {
                        domain(x > 0.0)?;
                        x.ln()
                    }
                    Log10 => {
                        domain(x > 0.0)?;
                        x.log10()
                    }
                    Sin => x.sin(),
                    Cos => x.cos(),
                    Tan => x.tan(),
                    Asin => x.asin(),
                    Acos => x.acos(),
                    Atan => x.atan(),
                    // OpenFormula 6.16. ACOT is in (0, pi), including negative arguments.
                    Acot => 1.0_f64.atan2(x),
                    Asinh => x.asinh(),
                    Acosh => { domain(x >= 1.0)?; x.acosh() }
                    Atanh => { domain(x.abs() < 1.0)?; x.atanh() }
                    Acoth => { domain(x.abs() > 1.0)?; x.recip().atanh() }
                    Sinh => x.sinh(),
                    Cosh => x.cosh(),
                    Tanh => x.tanh(),
                    Coth | Cot | Csc | Csch | Sec | Sech => {
                        let denominator = match f {
                            Coth => x.tanh(), Cot => x.tan(), Csc => x.sin(),
                            Csch => x.sinh(), Sec => x.cos(), _ => x.cosh(),
                        };
                        if denominator == 0.0 { return Err(err::ILLEGAL_FP); }
                        denominator.recip()
                    }
                    Sign => {
                        if x > 0.0 {
                            1.0
                        } else if x < 0.0 {
                            -1.0
                        } else {
                            0.0
                        }
                    }
                    Even => {
                        let m = (x.abs() / 2.0).ceil() * 2.0;
                        m.copysign(x)
                    }
                    Odd => {
                        let m = ((x.abs() + 1.0) / 2.0).ceil() * 2.0 - 1.0;
                        if x < 0.0 {
                            -m
                        } else {
                            m
                        }
                    }
                    Fact => {
                        domain(x >= 0.0 && x <= 170.0)?;
                        (1..=x.floor() as u32).fold(1.0, |p, i| p * i as f64)
                    }
                    Degrees => x.to_degrees(),
                    _ => x.to_radians(),
                })
            }
            Round | RoundUp | RoundDown | Trunc => {
                argc(a, 1, 2)?;
                let x = self.num(&a[0])?;
                let d = self.opt_num(a, 1, 0.0)?.trunc();
                num(round_to(x, d, match f {
                    Round => 0,
                    RoundUp => 1,
                    _ => 2,
                }))
            }
            Mod => {
                argc(a, 2, 2)?;
                let (x, y) = (self.num(&a[0])?, self.num(&a[1])?);
                if y == 0.0 {
                    return Err(err::DIV_ZERO);
                }
                num(x - y * (x / y).floor())
            }
            Power => {
                argc(a, 2, 2)?;
                Ok(Arg::V(self.binary(Op::Pow, &a[0], &a[1])?))
            }
            Log => {
                argc(a, 1, 2)?;
                let x = self.num(&a[0])?;
                let base = self.opt_num(a, 1, 10.0)?;
                if x <= 0.0 || base <= 0.0 || base == 1.0 {
                    return Err(err::ILLEGAL_ARGUMENT);
                }
                num(x.ln() / base.ln())
            }
            Atan2 => {
                argc(a, 2, 2)?;
                let (x, y) = (self.num(&a[0])?, self.num(&a[1])?);
                num(y.atan2(x))
            }
            Pi => {
                argc(a, 0, 0)?;
                num(std::f64::consts::PI)
            }
            Ceiling | Floor => {
                argc(a, 1, 3)?;
                let x = self.num(&a[0])?;
                let sig = self.opt_num(a, 1, if x < 0.0 { -1.0 } else { 1.0 })?;
                let mode = truthy(self.opt_num(a, 2, 0.0)?);
                if x == 0.0 || sig == 0.0 {
                    return num(0.0);
                }
                if (x < 0.0) != (sig < 0.0) {
                    return Err(err::ILLEGAL_ARGUMENT);
                }
                let q = x / sig;
                let q = if approx_eq(q, q.round()) { q.round() } else { q };
                let up = f == Ceiling;
                // Without the mode flag, negative numbers round in the arithmetic direction, not by magnitude.
                let steps = if x < 0.0 && !mode {
                    if up {
                        q.floor()
                    } else {
                        q.ceil()
                    }
                } else if up {
                    q.ceil()
                } else {
                    q.floor()
                };
                num(steps * sig)
            }
            Slope | Intercept | Forecast | Steyx | Correl | Pearson | Rsq | Covar =>
                self.paired_statistic(f, a),
            AveDev | DevSq | GeoMean | HarMean | Mode | Kurt | Skew => {
                argc(a, 1, usize::MAX)?;
                let mut data = self.nums(a)?;
                let n = data.len() as f64;
                if data.is_empty() { return Err(err::NO_VALUE); }
                if f == Mode {
                    data.sort_by(f64::total_cmp);
                    let (mut best, mut count, mut freq) = (data[0], 1, 1);
                    for pair in data.windows(2) {
                        count = if pair[0] == pair[1] { count + 1 } else { 1 };
                        if count > freq { best = pair[1]; freq = count; }
                    }
                    return if freq == 1 { Err(err::NO_VALUE) } else { num(best) };
                }
                if matches!(f, GeoMean | HarMean) {
                    if data.iter().any(|&x| x <= 0.0) { return Err(err::ILLEGAL_ARGUMENT); }
                    return num(if f == GeoMean {
                        (data.iter().map(|x| x.ln()).sum::<f64>() / n).exp()
                    } else { n / data.iter().map(|x| x.recip()).sum::<f64>() });
                }
                let mean = data.iter().sum::<f64>() / n;
                if f == AveDev { return num(data.iter().map(|x| (x-mean).abs()).sum::<f64>() / n); }
                let ss = data.iter().map(|x| (x-mean).powi(2)).sum::<f64>();
                if f == DevSq { return num(ss); }
                if n < if f == Kurt { 4.0 } else { 3.0 } { return Err(err::NO_VALUE); }
                if ss == 0.0 { return Err(if f == Kurt { err::DIV_ZERO } else { err::ILLEGAL_ARGUMENT }); }
                let stdev = (ss/(n-1.0)).sqrt();
                if f == Skew {
                    let sum = data.iter().map(|x| ((x-mean)/stdev).powi(3)).sum::<f64>();
                    return num(n*sum/((n-1.0)*(n-2.0)));
                }
                let sum = data.iter().map(|x| ((x-mean)/stdev).powi(4)).sum::<f64>();
                num(n*(n+1.0)*sum/((n-1.0)*(n-2.0)*(n-3.0)) - 3.0*(n-1.0).powi(2)/((n-2.0)*(n-3.0)))
            }
            Percentile | PercentRank | Quartile | TrimMean => {
                argc(a, 2, 2)?;
                let mut data = self.nums(&a[..1])?;
                if data.is_empty() { return Err(err::NO_VALUE); }
                data.sort_by(f64::total_cmp);
                let t = self.num(&a[1])?;
                if f == TrimMean {
                    if !(0.0..1.0).contains(&t) { return Err(err::ILLEGAL_ARGUMENT); }
                    let skip = (data.len() as f64 * t / 2.0).floor() as usize;
                    let kept = &data[skip..data.len()-skip];
                    return num(kept.iter().sum::<f64>() / kept.len() as f64);
                }
                num(ordered_sample(f,&data,t)?)
            }
            BinomDist | CritBinom | BinomialRange => {
                let range=f==BinomialRange;
                let critical=f==CritBinom;
                argc(a,if f==BinomDist {4} else {3},if critical {3}else{4})?;
                let n=self.num(&a[usize::from(f==BinomDist)])?.trunc();
                let p=self.num(&a[if f==BinomDist {2}else{1}])?;
                let k=self.num(&a[if f==BinomDist {0}else{2}])?;
                if !(0.0..=1e9).contains(&n) || !(0.0..=1.0).contains(&p) {return Err(err::ILLEGAL_ARGUMENT);}
                let cdf=|x:f64|->Result<f64,u16>{
                    if x<0.0 {Ok(0.0)} else if x>=n {Ok(1.0)}
                    else {probability::beta(1.0-p,n-x,x+1.0)}
                };
                if critical {
                    if !(0.0..=1.0).contains(&k) {return Err(err::ILLEGAL_ARGUMENT);}
                    let (mut lo,mut hi)=(0.0,n);
                    while lo<hi {
                        let mid=((lo+hi)/2.0).floor();
                        if cdf(mid)?<k {lo=mid+1.0;}else{hi=mid;}
                    }
                    return num(lo);
                }
                let k=k.trunc();
                if k<0.0 || k>n {return Err(err::ILLEGAL_ARGUMENT);}
                if range && a.len()>3 {
                    let last=self.num(&a[3])?.trunc();
                    if last<k || last>n {return Err(err::ILLEGAL_ARGUMENT);}
                    return num(if k>n*p && k>0.0 {
                        probability::beta(p,k,n-k+1.0)? - if last==n {0.0}else{probability::beta(p,last+1.0,n-last)?}
                    }else{cdf(last)?-cdf(k-1.0)?});
                }
                if !range && truthy(self.num(&a[3])?) {return num(cdf(k)?);}
                if p==0.0 || p==1.0 {return num(if k==n*p {1.0}else{0.0});}
                num((probability::log_choose(n,k)+k*p.ln()+(n-k)*(-p).ln_1p()).exp())
            }
            HypGeomDist => {
                argc(a,4,5)?;
                let (k,n,m,total)=(self.num(&a[0])?.trunc(),self.num(&a[1])?.trunc(),
                    self.num(&a[2])?.trunc(),self.num(&a[3])?.trunc());
                let min=(n-total+m).max(0.0);
                if n<0.0 || m<0.0 || n>total || m>total || k<min || k>n.min(m) || total>1e9 {return Err(err::ILLEGAL_ARGUMENT);}
                let first=if truthy(self.opt_num(a,4,0.0)?) {min}else{k};
                if k-first>100000.0{return Err(err::NO_CONVERGENCE);}
                let denominator=probability::log_choose(total,n);
                let mut sum=0.0;
                for i in first as u32..=k as u32 {
                    let x=i as f64;
                    sum+=(probability::log_choose(m,x)+probability::log_choose(total-m,n-x)-denominator).exp();
                }
                num(sum.min(1.0))
            }
            NegBinomDist=>{
                argc(a,3,3)?;
                let (k,r,p)=(self.num(&a[0])?.trunc(),self.num(&a[1])?.trunc(),self.num(&a[2])?);
                if k<0.0 || r<1.0 || !(0.0..=1.0).contains(&p) {return Err(err::ILLEGAL_ARGUMENT);}
                if p==0.0 || p==1.0 {return num(if p==1.0 && k==0.0 {1.0}else{0.0});}
                num((probability::log_choose(k+r-1.0,k)+k*(-p).ln_1p()+r*p.ln()).exp())
            }
            Poisson=>{
                argc(a,2,3)?;
                let (k,rate)=(self.num(&a[0])?.trunc(),self.num(&a[1])?);
                if k<0.0 || rate<0.0 {return Err(err::ILLEGAL_ARGUMENT);}
                if truthy(self.opt_num(a,2,1.0)?) {return num(probability::gamma_tails(k+1.0,rate)?.1);}
                if rate==0.0 {return num(if k==0.0 {1.0}else{0.0});}
                num((k*rate.ln()-rate-probability::log_gamma(k+1.0)).exp())
            }
            Prob=>{
                argc(a,3,4)?;
                let x=self.statistic_values(&a[0])?;
                let p=self.statistic_values(&a[1])?;
                if x.len()!=p.len() || x.iter().zip(&p).any(|(a,b)|a.len()!=b.len()){return Err(err::NA);}
                let lo=self.num(&a[2])?;
                let hi=self.opt_num(a,3,lo)?;
                let (mut total,mut sum)=(0.0,0.0);
                for (event,chance) in x.into_iter().flatten().zip(p.into_iter().flatten()) {
                    let chance=statistic_number(chance)?;
                    let event=statistic_number(event)?;
                    if !(0.0..=1.0).contains(&chance){return Err(err::ILLEGAL_ARGUMENT);}
                    total+=chance;
                    if event>=lo.min(hi) && event<=lo.max(hi) {sum+=chance;}
                }
                if (total-1.0).abs()>1e-7{return Err(err::ILLEGAL_ARGUMENT);}
                num(sum)
            }
            Multinomial=>{
                argc(a,1,255)?;
                let (mut total,mut answer)=(0.0,1.0);
                for expr in a {
                    for x in self.frequency_numbers(expr)? {
                        let x=x.trunc();
                        if x<0.0 || total+x>1e9 {return Err(err::ILLEGAL_ARGUMENT);}
                        total+=x;
                        let k=x.min(total-x);
                        if k>1024.0 {return Err(err::ILLEGAL_FP);}
                        for i in 1..=k as u32 {answer*=(total-k+i as f64)/i as f64;}
                    }
                }
                num(answer.round())
            }
            SeriesSum=>{
                argc(a,4,4)?;
                let (x,n,m)=(self.num(&a[0])?,self.num(&a[1])?,self.num(&a[2])?);
                let mut sum=0.0;
                for (i,coefficient) in self.frequency_numbers(&a[3])?.into_iter().enumerate(){
                    sum+=coefficient*x.powf(n+i as f64*m);
                }
                num(sum)
            }
            ChiTest => {
                argc(a,2,2)?;
                let observed=self.statistic_values(&a[0])?;
                let expected=self.statistic_values(&a[1])?;
                let rows=observed.len();
                let cols=observed.first().map_or(0,Vec::len);
                if rows!=expected.len() || observed.iter().zip(&expected).any(|(x,y)|x.len()!=y.len()) {return Err(err::ILLEGAL_ARGUMENT);}
                if rows*cols<2 {return Err(err::ILLEGAL_ARGUMENT);}
                let df=if rows==1 || cols==1 {rows*cols-1}else{(rows-1)*(cols-1)};
                let mut total=0.0;
                for (x,y) in observed.into_iter().flatten().zip(expected.into_iter().flatten()){
                    let (x,y)=(statistic_number(x)?,statistic_number(y)?);
                    if y==0.0 {return Err(err::DIV_ZERO);}
                    if y<0.0 {return Err(err::ILLEGAL_ARGUMENT);}
                    total+=(x-y)*(x-y)/y;
                }
                num(probability::gamma_tails(df as f64/2.0,total/2.0)?.1)
            }
            FTest | TTest | ZTest => {
                let size=if f==TTest {4}else{2};
                argc(a,size,if f==ZTest {3}else{size})?;
                let moments=|data:&[f64]|->Result<(f64,f64,f64),u16>{
                    if data.len()<2 {return Err(err::DIV_ZERO);}
                    let n=data.len() as f64;
                    let mean=data.iter().sum::<f64>()/n;
                    let var=data.iter().map(|x|(x-mean)*(x-mean)).sum::<f64>()/(n-1.0);
                    Ok((n,mean,var))
                };
                if f==ZTest {
                    let sample=self.frequency_numbers(&a[0])?;
                    let (n,mean,var)=moments(&sample)?;
                    let sigma=self.opt_num(a,2,var.sqrt())?;
                    if sigma<=0.0 {return Err(err::DIV_ZERO);}
                    return num(normal_cdf((self.num(&a[1])?-mean)*n.sqrt()/sigma));
                }
                let tails=if f==TTest {self.num(&a[2])?.trunc()}else{2.0};
                let kind=if f==TTest {self.num(&a[3])?.trunc()}else{0.0};
                if !(1.0..=2.0).contains(&tails) || f==TTest && !(1.0..=3.0).contains(&kind) {
                    return Err(err::ILLEGAL_ARGUMENT);
                }
                if kind==1.0 {
                    let x=self.statistic_values(&a[0])?;
                    let y=self.statistic_values(&a[1])?;
                    if x.len()!=y.len() || x.iter().zip(&y).any(|(u,v)|u.len()!=v.len()) {return Err(err::ILLEGAL_ARGUMENT);}
                    let mut differences=Vec::new();
                    for (u,v) in x.into_iter().flatten().zip(y.into_iter().flatten()){
                        if matches!(u,Value::Empty|Value::Text(_)) || matches!(v,Value::Empty|Value::Text(_)) {continue;}
                        differences.push(statistic_number(u)?-statistic_number(v)?);
                    }
                    let (n,mean,var)=moments(&differences)?;
                    if var==0.0{return Err(err::DIV_ZERO);}
                    return num(probability::t_tail(mean.abs()*(n/var).sqrt(),n-1.0)?*tails/2.0);
                }
                let (u,m,s)=moments(&self.frequency_numbers(&a[0])?)?;
                let (v,n,t)=moments(&self.frequency_numbers(&a[1])?)?;
                if f==FTest {
                    if s==0.0 || t==0.0 {return Err(err::DIV_ZERO);}
                    let p=probability::f_tail(s/t,u-1.0,v-1.0)?;
                    return num(2.0*p.min(1.0-p));
                }
                let (variance,df)=if kind==2.0 {
                    let df=u+v-2.0;
                    (((u-1.0)*s+(v-1.0)*t)/df*(1.0/u+1.0/v),df)
                }else{
                    let (l,r)=(s/u,t/v);
                    (l+r,(l+r).powi(2)/(l*l/(u-1.0)+r*r/(v-1.0)))
                };
                if variance==0.0{return Err(err::DIV_ZERO);}
                num(probability::t_tail((m-n).abs()/variance.sqrt(),df)?*tails/2.0)
            }
            Convert | ConvertAdd | EuroConvert=>{
                argc(a,3,if f==EuroConvert {5}else{3})?;
                let value=self.num(&a[0])?;
                let (source,target)=(self.text(&a[1])?,self.text(&a[2])?);
                if f==ConvertAdd {
                    let (s,k,b)=unit_scale(&source).ok_or(err::NA)?;
                    let (t,m,c)=unit_scale(&target).ok_or(err::NA)?;
                    if s!=t {return Err(err::ILLEGAL_ARGUMENT);}
                    return num((value*k+b-c)/m);
                }
                let (from,_)=euro_rate(&source.to_ascii_uppercase()).ok_or(err::NA)?;
                let (to,digits)=euro_rate(&target.to_ascii_uppercase()).ok_or(err::NA)?;
                if source.eq_ignore_ascii_case(&target) {return num(value);}
                let mut eur=value/from;
                if f==EuroConvert && a.len()==5 {
                    let places=self.num(&a[4])?.trunc();
                    if places<3.0 {return Err(err::ILLEGAL_ARGUMENT);}
                    if from!=1.0 && to!=1.0 {eur=round_to(eur,places,0);}
                }
                let amount=eur*to;
                num(if f==EuroConvert && !truthy(self.opt_num(a,3,0.0)?) {round_to(amount,digits,0)}else{amount})
            }
            BahtText=>{
                argc(a,1,1)?;
                text(baht_text(self.num(&a[0])?)?)
            }
            BesselI | BesselJ | BesselK | BesselY => {
                argc(a,2,2)?;
                let (x, order) = (self.num(&a[0])?, self.num(&a[1])?);
                if self.wb.openoffice_417 && f == BesselK && x > 0.0 && x <= 4096.0
                    && (0.0..=512.0).contains(&order.trunc()) {
                    num(legacy_bessel_k(x, order.trunc() as usize)?)
                } else {
                    num(bessel(f,x,order)?)
                }
            }
            Gamma | GammaLn => {
                argc(a,1,1)?;
                let x=self.num(&a[0])?;
                if f==Gamma {return num(probability::gamma(x)?);}
                if x<=0.0 {return Err(err::ILLEGAL_ARGUMENT);}
                num(probability::log_gamma(x))
            }
            GammaDist | GammaInv | ChiSqDist | ChiSqInv | ChiDist | ChiInv => {
                let chi=!matches!(f,GammaDist|GammaInv);
                let inverse=matches!(f,GammaInv|ChiSqInv|ChiInv);
                let upper=matches!(f,ChiDist|ChiInv);
                let required=if chi {2}else{3};
                argc(a,required,required+usize::from(!inverse && !upper))?;
                let x=self.num(&a[0])?;
                let shape=self.num(&a[1])?;
                let (shape,scale)=if chi {(shape.trunc()/2.0,2.0)}else{(shape,self.num(&a[2])?)};
                if shape<=0.0 || scale<=0.0 {return Err(err::ILLEGAL_ARGUMENT);}
                if inverse {
                    let root=probability::quantile(x,upper,shape.max(1.0),|z|{
                        let (p,q)=probability::gamma_tails(shape,z)?;
                        Ok(if upper {q}else{p})
                    })?;
                    return num(root*scale);
                }
                if x<0.0 {return if upper {Err(err::ILLEGAL_ARGUMENT)}else{num(0.0)};}
                let z=x/scale;
                if !upper && !truthy(self.opt_num(a,required,1.0)?) {
                    if z==0.0 {return if shape<1.0 {Err(err::DIV_ZERO)}else{num(if shape==1.0 {1.0/scale}else{0.0})};}
                    return num(((shape-1.0)*z.ln()-z-probability::log_gamma(shape)).exp()/scale);
                }
                let (p,q)=probability::gamma_tails(shape,z)?;
                num(if upper {q}else{p})
            }
            BetaDist | BetaInv => {
                argc(a,3,if f==BetaInv {5}else{6})?;
                let (x,p,q)=(self.num(&a[0])?,self.num(&a[1])?,self.num(&a[2])?);
                let (lo,hi)=(self.opt_num(a,3,0.0)?,self.opt_num(a,4,1.0)?);
                if p<=0.0 || q<=0.0 || hi<=lo {return Err(err::ILLEGAL_ARGUMENT);}
                if f==BetaInv {
                    if x==1.0 {return num(hi);}
                    return num(lo+(hi-lo)*probability::quantile(x,false,1.0,|z|probability::beta(z,p,q))?);
                }
                let z=(x-lo)/(hi-lo);
                if truthy(self.opt_num(a,5,1.0)?) {return num(probability::beta(z,p,q)?);}
                if !(0.0..=1.0).contains(&z){return num(0.0);}
                if z==0.0 {return if p<1.0 {Err(err::DIV_ZERO)} else {num(if p==1.0 {q/(hi-lo)}else{0.0})};}
                if z==1.0 {return if q<1.0 {Err(err::DIV_ZERO)} else {num(if q==1.0 {p/(hi-lo)}else{0.0})};}
                num(((p-1.0)*z.ln()+(q-1.0)*(-z).ln_1p()-probability::log_beta(p,q)).exp()/(hi-lo))
            }
            FDist | FInv => {
                argc(a,3,3)?;
                let (x,u,v)=(self.num(&a[0])?,self.num(&a[1])?.trunc(),self.num(&a[2])?.trunc());
                if f==FDist {return num(probability::f_tail(x,u,v)?);}
                if u<1.0 || v<1.0 {return Err(err::ILLEGAL_ARGUMENT);}
                num(probability::quantile(x,true,1.0,|z|probability::f_tail(z,u,v))?)
            }
            TDist | TInv => {
                argc(a,if f==TDist {3}else{2},if f==TDist {3}else{2})?;
                let (x,dof)=(self.num(&a[0])?,self.num(&a[1])?.trunc());
                if dof<1.0 {return Err(err::ILLEGAL_ARGUMENT);}
                if f==TInv {return num(probability::quantile(x,true,1.0,|z|probability::t_tail(z,dof))?);}
                let tails=self.num(&a[2])?.trunc();
                if tails!=1.0 && tails!=2.0 {return Err(err::ILLEGAL_ARGUMENT);}
                num(probability::t_tail(x,dof)?*tails/2.0)
            }
            Erf | Erfc | Gauss | NormSDist | NormSInv => {
                argc(a,1,if f==Erf {2} else {1})?;
                let x=self.num(&a[0])?;
                num(match f {
                    Erf if a.len()==2 => {
                        let y=self.num(&a[1])?;
                        if x>0.0 && y>0.0 {error_functions(x).1-error_functions(y).1}
                        else {error_functions(y).0-error_functions(x).0}
                    }
                    Erf=>error_functions(x).0,
                    Erfc=>error_functions(x).1,
                    Gauss=>0.5*error_functions(x*std::f64::consts::FRAC_1_SQRT_2).0,
                    NormSDist=>normal_cdf(x),
                    _=>normal_quantile(x)?,
                })
            }
            NormDist | LogNormDist | NormInv | LogInv => {
                let log=matches!(f,LogNormDist|LogInv);
                let inverse=matches!(f,NormInv|LogInv);
                argc(a,if log {1}else{3},if inverse {3}else{4})?;
                let x=self.num(&a[0])?;
                let mean=self.opt_num(a,1,0.0)?;
                let stddev=self.opt_num(a,2,1.0)?;
                if stddev<=0.0 {return Err(err::ILLEGAL_ARGUMENT);}
                if inverse {
                    let point=mean+stddev*normal_quantile(x)?;
                    return num(if log {point.exp()} else {point});
                }
                let cumulative=truthy(self.opt_num(a,3,1.0)?);
                if log && x<=0.0 {return if cumulative {num(0.0)}else{Err(err::ILLEGAL_ARGUMENT)};}
                let z=((if log {x.ln()} else {x})-mean)/stddev;
                if cumulative {return num(normal_cdf(z));}
                let density=(-0.5*z*z).exp()/(std::f64::consts::TAU.sqrt()*stddev);
                num(if log {density/x} else {density})
            }
            Confidence=>{
                argc(a,3,3)?;
                let (alpha,sigma,n)=(self.num(&a[0])?,self.num(&a[1])?,self.num(&a[2])?.floor());
                if alpha<=0.0 || alpha>=1.0 || sigma<=0.0 || n<1.0 {return Err(err::ILLEGAL_ARGUMENT);}
                num(-normal_quantile(alpha*0.5)?*sigma/n.sqrt())
            }
            ExponDist=>{
                argc(a,2,3)?;
                let x=self.num(&a[0])?;
                let rate=self.num(&a[1])?;
                if rate<=0.0 {return Err(err::ILLEGAL_ARGUMENT);}
                let cumulative=truthy(self.opt_num(a,2,1.0)?);
                if x<0.0 {return num(0.0);}
                num(if cumulative {-(-rate*x).exp_m1()} else {rate*(-rate*x).exp()})
            }
            Weibull=>{
                argc(a,4,4)?;
                let (x,shape,scale)=(self.num(&a[0])?,self.num(&a[1])?,self.num(&a[2])?);
                if x<0.0 || shape<=0.0 || scale<=0.0 {return Err(err::ILLEGAL_ARGUMENT);}
                let z=x/scale;
                let power=z.powf(shape);
                num(if truthy(self.num(&a[3])?) {-(-power).exp_m1()}
                    else {shape/scale*z.powf(shape-1.0)*(-power).exp()})
            }
            Fisher | FisherInv | Phi => {
                argc(a, 1, 1)?;
                let x = self.num(&a[0])?;
                match f {
                    Fisher if x.abs() >= 1.0 => Err(err::ILLEGAL_ARGUMENT),
                    Fisher => num(x.atanh()),
                    FisherInv => num(x.tanh()),
                    _ => num((-0.5 * x * x).exp() / (2.0 * std::f64::consts::PI).sqrt()),
                }
            }
            Standardize => {
                argc(a, 3, 3)?;
                let x = self.num(&a[0])?;
                let mean = self.num(&a[1])?;
                let sigma = self.num(&a[2])?;
                if sigma == 0.0 { return Err(err::DIV_ZERO); }
                if sigma < 0.0 { return Err(err::ILLEGAL_ARGUMENT); }
                num((x - mean)/sigma)
            }
            AverageA | MinA | MaxA | StDevA | StDevPA | VarA | VarPA => {
                argc(a,1,255)?;
                // Empty references are absent observations. Text in a populated
                // reference contributes zero, and logical values contribute 0 or 1.
                let mut n=0usize;
                let (mut low,mut high)=(f64::INFINITY,f64::NEG_INFINITY);
                let (mut mean,mut squares)=(0.0,0.0);
                let mut push=|v:Value|->Result<(),u16> {
                    let x=match v {
                        Value::Empty=>return Ok(()),
                        Value::Text(_)=>0.0,
                        Value::Num(x)=>x,
                        Value::Bool(b)=>if b {1.0} else {0.0},
                        Value::Err(e)=>return Err(e),
                    };
                    n+=1;
                    low=low.min(x);
                    high=high.max(x);
                    let delta=x-mean;
                    mean+=delta/(n as f64);
                    squares+=delta*(x-mean);
                    Ok(())
                };
                for arg in a {
                    if let Some(matrix)=self.matrix(arg)? {
                        for v in matrix.into_iter().flatten(){push(v)?;}
                    } else {
                        match self.eval(arg) {
                            Arg::V(v)=>push(v)?,
                            Arg::R(area)=>self.each_cell(&area,&mut |_,_,cell|push(self.wb.cell_value(cell)))?,
                        }
                    }
                }
                if matches!(f,MinA|MaxA){return num(if n==0 {0.0} else if f==MinA {low} else {high});}
                let correction=usize::from(matches!(f,StDevA|VarA));
                if n<=correction {return Err(err::DIV_ZERO);}
                if f==AverageA {return num(mean);}
                let variance=squares/((n-correction) as f64);
                num(if matches!(f,StDevA|StDevPA){variance.sqrt()}else{variance})
            }
            SumX2MY2 | SumX2PY2 | SumXMY2 => {
                argc(a,2,2)?;
                let left=self.statistic_values(&a[0])?;
                let right=self.statistic_values(&a[1])?;
                if left.len()!=right.len() || left.iter().zip(&right).any(|(x,y)|x.len()!=y.len()) {
                    return Err(err::NO_VALUE);
                }
                let numeric=|v:Value|match v {
                    Value::Num(x)=>Ok(Some(x)),
                    Value::Bool(b)=>Ok(Some(if b {1.0} else {0.0})),
                    Value::Err(code)=>Err(code),
                    _=>Ok(None),
                };
                let mut total=0.0;
                for (x,y) in left.into_iter().flatten().zip(right.into_iter().flatten()) {
                    if let (Some(x),Some(y))=(numeric(x)?,numeric(y)?) {
                        total+=match f {SumX2MY2=>x*x-y*y,SumX2PY2=>x*x+y*y,_=>(x-y)*(x-y)};
                    }
                }
                num(total)
            }
            Median | StDev | StDevP | Var | VarP => {
                let mut v = self.nums(a)?;
                let n = v.len() as f64;
                if f == Median {
                    if v.is_empty() {
                        return Err(err::ILLEGAL_ARGUMENT);
                    }
                    v.sort_by(|x, y| x.partial_cmp(y).unwrap_or(Ordering::Equal));
                    let mid = v.len() / 2;
                    return num(if v.len() % 2 == 1 { v[mid] } else { (v[mid - 1] + v[mid]) / 2.0 });
                }
                let sample = matches!(f, StDev | Var);
                if n < if sample { 2.0 } else { 1.0 } {
                    return Err(err::DIV_ZERO);
                }
                let mean = v.iter().sum::<f64>() / n;
                let ss = v.iter().map(|x| (x - mean) * (x - mean)).sum::<f64>();
                let var = ss / if sample { n - 1.0 } else { n };
                num(if matches!(f, StDev | StDevP) { var.sqrt() } else { var })
            }
            Large | Small => {
                argc(a, 2, 2)?;
                let mut v = self.nums(&a[..1])?;
                let k = self.num(&a[1])?;
                v.sort_by(f64::total_cmp);
                num(ordered_sample(f,&v,k)?)
            }
            If => {
                argc(a, 1, 3)?;
                if truthy(self.num(&a[0])?) {
                    match a.get(1) {
                        Some(e) => Ok(self.eval(e)),
                        None => boolean(true),
                    }
                } else {
                    match a.get(2) {
                        Some(e) => Ok(self.eval(e)),
                        None => boolean(false),
                    }
                }
            }
            And | Or | Xor => {
                argc(a, 1, 255)?;
                let want_all = f == And;
                let (mut result, mut any) = (want_all, false);
                self.each_num(a, &mut |n| {
                    any = true;
                    if f==Xor {
                        result ^= truthy(n);
                    } else if want_all {
                        result &= truthy(n);
                    } else {
                        result |= truthy(n);
                    }
                })?;
                if !any {
                    return Err(err::NO_VALUE);
                }
                boolean(result)
            }
            Not => {
                argc(a, 1, 1)?;
                boolean(!truthy(self.num(&a[0])?))
            }
            True | False => {
                argc(a, 0, 0)?;
                boolean(f == True)
            }
            TypeCode | ErrorType => {
                argc(a,1,1)?;
                if f==ErrorType {
                    return match self.val(&a[0]) {
                        Value::Err(code) if code!=err::NA=>num(code as f64),
                        _=>Err(err::NA),
                    };
                }
                if Self::is_matrix_expression(&a[0]) {return num(64.0);}
                if let Arg::R(r)=self.eval(&a[0]) {
                    if r.is_cell() && matches!(self.wb.cell(r.sheet,r.r1,r.c1),Some(Cell::Formula(_))) {
                        return num(8.0);
                    }
                }
                num(match self.val(&a[0]) {
                    // Calc 4.1.17 treats a logical expression as a number here.
                    Value::Text(_)=>2.0,Value::Err(_)=>16.0,_=>1.0,
                })
            }
            IsNumber | IsText | IsNonText | IsError | IsErr | IsNa | IsLogical => {
                argc(a, 1, 1)?;
                let v = self.val(&a[0]);
                boolean(match f {
                    IsNumber => matches!(v, Value::Num(_) | Value::Bool(_)),
                    IsText => matches!(v, Value::Text(_)),
                    IsNonText => !matches!(v, Value::Text(_)),
                    IsError => matches!(v, Value::Err(_)),
                    IsErr => matches!(v, Value::Err(e) if e != err::NA),
                    IsNa => matches!(v, Value::Err(err::NA)),
                    _ => matches!(v, Value::Bool(_)),
                })
            }
            IsBlank => {
                argc(a, 1, 1)?;
                boolean(matches!(self.val(&a[0]), Value::Empty))
            }
            IsFormula => {
                argc(a, 1, 1)?;
                let r = self.range(&a[0])?;
                boolean(matches!(self.wb.cell(r.sheet, r.r1, r.c1), Some(Cell::Formula(_))))
            }
            IsEven | IsOdd => {
                argc(a, 1, 1)?;
                let even = self.num(&a[0])?.trunc().abs() % 2.0 == 0.0;
                boolean(even == (f == IsEven))
            }
            Na => {
                argc(a, 0, 0)?;
                Err(err::NA)
            }
            N => {
                argc(a, 1, 1)?;
                match self.val(&a[0]) {
                    Value::Text(_) => num(0.0),
                    v => num(self.to_num(&v)?),
                }
            }
            T => {
                argc(a, 1, 1)?;
                match self.val(&a[0]) {
                    Value::Text(s) => Ok(Arg::V(Value::Text(s))),
                    Value::Err(e) => Err(e),
                    _ => text(String::new()),
                }
            }
            Len => {
                argc(a, 1, 1)?;
                // Calc counts UTF-16 code units, including both halves of
                // a supplementary character. Do not normalise combining marks.
                num(self.text(&a[0])?.encode_utf16().count() as f64)
            }
            Left | Right => {
                argc(a, 1, 2)?;
                let s = self.text(&a[0])?;
                let n = self.opt_num(a, 1, 1.0)?;
                if n < 0.0 {
                    return Err(err::ILLEGAL_ARGUMENT);
                }
                let len = s.encode_utf16().count();
                let n = (n.floor() as usize).min(len);
                text(utf16_fragment(&s, if f == Left { 0 } else { len - n }, n))
            }
            Mid => {
                argc(a, 3, 3)?;
                let s = self.text(&a[0])?;
                let (start, n) = (self.num(&a[1])?, self.num(&a[2])?);
                if start < 1.0 || n < 0.0 {
                    return Err(err::ILLEGAL_ARGUMENT);
                }
                text(utf16_fragment(&s, (start.floor() as usize).saturating_sub(1), n.floor() as usize))
            }
            Upper => {
                argc(a, 1, 1)?;
                text(self.text(&a[0])?.to_uppercase())
            }
            Lower => {
                argc(a, 1, 1)?;
                text(self.text(&a[0])?.to_lowercase())
            }
            Proper => {
                argc(a, 1, 1)?;
                let mut start = true;
                let mut out = String::new();
                for c in self.text(&a[0])?.chars() {
                    if start {
                        out.extend(c.to_uppercase());
                    } else {
                        out.extend(c.to_lowercase());
                    }
                    start = !c.is_alphabetic();
                }
                text(out)
            }
            Trim => {
                argc(a, 1, 1)?;
                text(self.text(&a[0])?.split(' ').filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" "))
            }
            Concatenate => {
                argc(a, 1, 255)?;
                let mut out = String::new();
                for e in a {
                    out.push_str(&self.text(e)?);
                    if out.len() > MAX_STRING {
                        return Err(err::STRING_OVERFLOW);
                    }
                }
                text(out)
            }
            Find | Search => {
                argc(a, 2, 3)?;
                let needle = self.text(&a[0])?;
                let hay = self.text(&a[1])?;
                let start = self.opt_num(a, 2, 1.0)?;
                if start < 1.0 {
                    return Err(err::ILLEGAL_ARGUMENT);
                }
                let from = (start.floor() as usize).saturating_sub(1);
                text_position(&hay, &needle, from, f == Search)
                    .map(|position| num(position as f64))
                    .unwrap_or(Err(err::NO_VALUE))
            }
            Substitute => {
                argc(a, 3, 4)?;
                let (s, old, new) = (self.text(&a[0])?, self.text(&a[1])?, self.text(&a[2])?);
                if old.is_empty() {
                    return Ok(Arg::V(Value::Text(s)));
                }
                match a.get(3) {
                    None | Some(Expr::Missing) => text(s.replace(&*old, &new)),
                    Some(e) => {
                        let which = self.num(e)?.floor();
                        if which < 1.0 {
                            return Err(err::ILLEGAL_ARGUMENT);
                        }
                        match s.match_indices(&*old).nth(which as usize - 1) {
                            Some((i, _)) => text(format!("{}{}{}", &s[..i], new, &s[i + old.len()..])),
                            None => Ok(Arg::V(Value::Text(s))),
                        }
                    }
                }
            }
            Replace => {
                argc(a, 4, 4)?;
                let s = self.text(&a[0])?;
                let (pos, n) = (self.num(&a[1])?, self.num(&a[2])?);
                let new = self.text(&a[3])?;
                if pos < 1.0 || n < 0.0 {
                    return Err(err::ILLEGAL_ARGUMENT);
                }
                let length = s.encode_utf16().count();
                let start = (pos.floor() as usize).saturating_sub(1).min(length);
                let end = start + (n.floor() as usize).min(length - start);
                // Preserve the original pair if a zero-width replacement
                // inserts nothing between its halves.
                if start == end && new.is_empty() { return text(s.to_string()); }
                let mut out = utf16_fragment(&s, 0, start);
                out.push_str(&new);
                out.push_str(&utf16_fragment(&s, end, length - end));
                text(out)
            }
            Rept => {
                argc(a, 2, 2)?;
                let s = self.text(&a[0])?;
                let n = self.num(&a[1])?;
                if n < 0.0 {
                    return Err(err::ILLEGAL_ARGUMENT);
                }
                if n.floor() * s.len() as f64 > MAX_STRING as f64 {
                    return Err(err::STRING_OVERFLOW);
                }
                text(s.repeat(n.floor() as usize))
            }
            Exact => {
                argc(a, 2, 2)?;
                boolean(self.text(&a[0])? == self.text(&a[1])?)
            }
            ValueFn => {
                argc(a, 1, 1)?;
                match self.val(&a[0]) {
                    Value::Text(s) => {
                        num(value::recognise(&s, self.wb.null_date).ok_or(err::NO_VALUE)?.0)
                    }
                    v => num(self.to_num(&v)?),
                }
            }
            Char => {
                argc(a, 1, 1)?;
                let n = self.num(&a[0])?.floor();
                if !(1.0..=255.0).contains(&n) {
                    return Err(err::ILLEGAL_ARGUMENT);
                }
                text(char::from_u32(n as u32).map(String::from).unwrap_or_default())
            }
            Code => {
                argc(a, 1, 1)?;
                num(self.text(&a[0])?.chars().next().map(|c| c as u32 as f64).unwrap_or(0.0))
            }
            VLookup | HLookup | Lookup | Match => {
                let (minimum, maximum) = Self::lookup_arity(f).unwrap();
                argc(a, minimum, maximum)?;
                let key = self.val(&a[0]);
                if let Value::Err(e) = key {
                    return Err(e);
                }
                let values = self.lookup_keys(f, a, vec![vec![key]])?;
                Ok(Arg::V(values.into_iter().flatten().next().ok_or(err::NO_VALUE)?))
            }
            MMult => Ok(Arg::V(self.multiply_matrices(a)?[0][0].clone())),
            MInverse => {
                let (_, inverse) = self.square_matrix(a, true)?;
                Ok(Arg::V(inverse.ok_or(err::ILLEGAL_ARGUMENT)?[0][0].clone()))
            }
            MUnit => {
                self.unit_order(a)?;
                num(1.0)
            }
            MDeterm => num(self.square_matrix(a, false)?.0),
            Frequency => num(self.frequency(a)?[0] as f64),
            Linest | Logest => Ok(Arg::V(self.regression_coefficients(a, f == Logest)?[0][0].clone())),
            Trend | Growth => Ok(Arg::V(self.regression_predictions(a, f == Growth)?[0][0].clone())),
            Transpose => {
                let matrix = self.matrix(&Expr::Func(Transpose, a.to_vec()))?.ok_or(err::ILLEGAL_ARGUMENT)?;
                Ok(Arg::V(matrix.into_iter().next().unwrap().into_iter().next().unwrap()))
            }
            Index => {
                argc(a, 1, 3)?;
                if let Some(matrix) = self.matrix(&a[0])? {
                    let (row, column) = self.index_position(a, matrix.len(), matrix[0].len())?;
                    return Ok(Arg::V(matrix[row.saturating_sub(1)][column.saturating_sub(1)].clone()));
                }
                self.index_range(a).map(Arg::R)
            }
            Choose => {
                argc(a, 2, 255)?;
                let i = self.num(&a[0])?.floor();
                if i < 1.0 || i >= a.len() as f64 {
                    return Err(err::ILLEGAL_ARGUMENT);
                }
                Ok(self.eval(&a[i as usize]))
            }
            Row | Column => {
                argc(a, 0, 1)?;
                let (r, c) = match a.first() {
                    Some(e) if !matches!(e, Expr::Missing) => {
                        let t = self.range(e)?;
                        (t.r1, t.c1)
                    }
                    _ => (self.row, self.col),
                };
                num(if f == Row { r } else { c } as f64 + 1.0)
            }
            Rows | Columns => {
                argc(a, 1, 1)?;
                if let Some(matrix) = self.matrix(&a[0])? {
                    return num(if f == Rows { matrix.len() } else { matrix[0].len() } as f64);
                }
                let t = self.range(&a[0])?;
                num(if f == Rows { t.r2 - t.r1 } else { t.c2 - t.c1 } as f64 + 1.0)
            }
            Date => {
                argc(a, 3, 3)?;
                let (mut y, m, d) = (self.num(&a[0])?.floor(), self.num(&a[1])?.floor(), self.num(&a[2])?.floor());
                if (0.0..100.0).contains(&y) {
                    y += if y < 30.0 { 2000.0 } else { 1900.0 };
                }
                if !(0.0..=9999.0).contains(&y) || m.abs() > 120000.0 || d.abs() > 4.0e6 {
                    return Err(err::ILLEGAL_ARGUMENT);
                }
                let months = y as i64 * 12 + (m as i64 - 1);
                let (yy, mm) = (months.div_euclid(12), months.rem_euclid(12) + 1);
                let days = value::days_from_civil(yy, mm, 1) + d as i64 - 1;
                let (cy, _, _) = value::civil_from_days(days);
                if !(1..=9999).contains(&cy) {
                    return Err(err::ILLEGAL_ARGUMENT);
                }
                num((days - self.wb.null_date) as f64)
            }
            Year | Month | Day => {
                argc(a, 1, 1)?;
                let (y, m, d) = self.serial_parts(&a[0])?;
                num(match f {
                    Year => y,
                    Month => m,
                    _ => d,
                } as f64)
            }
            Today => {
                argc(a, 0, 0)?;
                num(self.wb.now.floor())
            }
            Now => {
                argc(a, 0, 0)?;
                num(self.wb.now)
            }
            Workday | NetworkDays => self.business_days(f, a),
            EDate | EoMonth => {
                if a.len() != 2 {
                    return Err(err::ILLEGAL_PARAMETER);
                }
                let start = self.num(&a[0])?.trunc();
                let offset = self.num(&a[1])?.trunc() as i64;
                let (year, month, day) = value::serial_to_ymd(start, self.wb.null_date)
                    .ok_or(err::ILLEGAL_ARGUMENT)?;
                let absolute_month = (year * 12 + month - 1).checked_add(offset).ok_or(err::ILLEGAL_ARGUMENT)?;
                let year = absolute_month.div_euclid(12);
                let month = absolute_month.rem_euclid(12) + 1;
                if !(1..=9999).contains(&year) {
                    return Err(err::ILLEGAL_ARGUMENT);
                }
                let last = value::days_in_month(year, month);
                let day = if f == EoMonth { last } else { day.min(last) };
                num((value::days_from_civil(year, month, day) - self.wb.null_date) as f64)
            }
            DaysInMonth | DaysInYear | IsLeapYear | WeeksInYear | WeekNumAdd => {
                argc(a,1,if f==WeekNumAdd {2}else{1})?;
                let (year,month,day)=self.serial_parts(&a[0])?;
                let leap=value::days_in_month(year,2)==29;
                let jan=value::days_from_civil(year,1,1);
                let weekday=(jan+3).rem_euclid(7);
                if f==WeekNumAdd {
                    let mode=self.opt_num(a,1,1.0)?.trunc() as i64;
                    if mode!=1 && mode!=2 {return Err(err::ILLEGAL_ARGUMENT);}
                    let offset=if mode==1 {(weekday+1)%7}else{weekday};
                    return num((1+(value::days_from_civil(year,month,day)-jan+offset)/7) as f64);
                }
                num(match f {
                    DaysInMonth=>value::days_in_month(year,month) as f64,
                    DaysInYear=>if leap {366.0}else{365.0},
                    IsLeapYear=>if leap {1.0}else{0.0},
                    _=>if weekday==3 || weekday==2 && leap {53.0}else{52.0},
                })
            }
            Weeks | Months | Years=>{
                argc(a,3,3)?;
                let (y1,m1,d1)=self.serial_parts(&a[0])?;
                let (y2,m2,d2)=self.serial_parts(&a[1])?;
                let mode=self.num(&a[2])?.trunc();
                if mode!=0.0 && mode!=1.0 {return Err(err::ILLEGAL_ARGUMENT);}
                let first=value::days_from_civil(y1,m1,d1);
                let last=value::days_from_civil(y2,m2,d2);
                if f==Weeks {
                    let weeks=if mode==0.0 {(last-first)/7}
                        else {(last+3).div_euclid(7)-(first+3).div_euclid(7)};
                    return num(weeks as f64);
                }
                let mut months=(y2-y1)*12+m2-m1;
                if mode==0.0 {
                    if first<last && d2<d1 {months-=1;}
                    if first>last && d2>d1 {months+=1;}
                }
                num(if f==Months {months as f64} else if mode==1.0 {(y2-y1) as f64}else{(months/12) as f64})
            }
            EasterSunday=>{
                argc(a,1,1)?;
                let year=self.num(&a[0])?.trunc() as i64;
                if !(1583..=9956).contains(&year){return Err(err::ILLEGAL_ARGUMENT);}
                // Gregorian computus: epact and the Sunday following the paschal full moon.
                let a=year%19;
                let (b,c)=(year/100,year%100);
                let h=(19*a+b-b/4-(b-(b+8)/25+1)/3+15)%30;
                let l=(32+2*(b%4)+2*(c/4)-h-c%4)%7;
                let pos=h+l-7*((a+11*h+22*l)/451)+114;
                num((value::days_from_civil(year,pos/31,pos%31+1)-self.wb.null_date) as f64)
            }
            Weekday | WeekNum => {
                argc(a, if f == WeekNum { 2 } else { 1 }, 2)?;
                let serial = self.num(&a[0])?;
                let kind = self.opt_num(a, 1, 1.0)?.floor();
                if !serial.is_finite() || serial.abs() > 4.0e6 {
                    return Err(err::ILLEGAL_ARGUMENT);
                }
                let date = serial.floor() as i64 + self.wb.null_date;
                if f == WeekNum {
                    // OpenOffice's WEEKNUM uses four days for the opening week.
                    let first_day = i64::from(kind != 1.0);
                    let (year, _, _) = value::civil_from_days(date);
                    let week_start = |year| {
                        let january = value::days_from_civil(year, 1, 1);
                        let preceding = (january + 4 - first_day).rem_euclid(7);
                        january - preceding + if preceding > 3 { 7 } else { 0 }
                    };
                    let start = week_start(year);
                    let next = week_start(year + 1);
                    let base = if date < start { week_start(year - 1) } else if date >= next { next } else { start };
                    return num((1 + (date - base) / 7) as f64);
                }
                // 1970-01-01 was a Thursday; 0 = Monday here.
                let monday0 = (date + 3).rem_euclid(7);
                num(match kind as i64 {
                    1 => (monday0 + 1) % 7 + 1,
                    2 => monday0 + 1,
                    3 => monday0,
                    _ => return Err(err::ILLEGAL_ARGUMENT),
                } as f64)
            }
            Hour | Minute | Second => {
                argc(a, 1, 1)?;
                let serial = self.num(&a[0])?;
                if !serial.is_finite() || serial.abs() > 4.0e6 {
                    return Err(err::ILLEGAL_ARGUMENT);
                }
                let (_, h, m, s) = value::serial_to_dhms(serial);
                num(match f {
                    Hour => h,
                    Minute => m,
                    _ => s,
                } as f64)
            }
            Time => {
                argc(a, 3, 3)?;
                if matches!(a[0], Expr::Missing) || matches!(a[2], Expr::Missing) {
                    return Err(err::PARAMETER_EXPECTED);
                }
                let (h, m, s) = (self.num(&a[0])?, self.num(&a[1])?, self.num(&a[2])?);
                let seconds = h * 3600.0 + m * 60.0 + s;
                if seconds < 0.0 {
                    return Err(err::ILLEGAL_ARGUMENT);
                }
                num((seconds % 86400.0) / 86400.0)
            }
            Days => {
                argc(a, 2, 2)?;
                num(self.num(&a[0])? - self.num(&a[1])?)
            }
            Days360 => {
                argc(a, 2, 3)?;
                let start = self.serial_parts(&a[0])?;
                let end = self.serial_parts(&a[1])?;
                let european = truthy(self.opt_num(a, 2, 0.0)?);
                num(days_360(start, end, european) as f64)
            }
            YearFrac => {
                argc(a, 2, 3)?;
                let first = self.serial_parts(&a[0])?;
                let second = self.serial_parts(&a[1])?;
                let (start, end) = if first <= second { (first, second) } else { (second, first) };
                let start_day = value::days_from_civil(start.0, start.1, start.2);
                let end_day = value::days_from_civil(end.0, end.1, end.2);
                let elapsed = (end_day - start_day) as f64;
                let basis = self.opt_num(a, 2, 0.0)?.trunc() as i64;
                num(match basis {
                    0 | 4 => days_360(start, end, basis == 4) as f64 / 360.0,
                    2 => elapsed / 360.0,
                    3 => elapsed / 365.0,
                    1 => {
                        let length = (337 + value::days_in_month(start.0, 2)) as f64;
                        let years = end.0 - start.0;
                        // An anniversary of 29 February falls on 1 March in a common year.
                        let anniversary = value::days_from_civil(end.0, start.1, 1) + start.2 - 1;
                        if years == 1 && end_day < anniversary {
                            elapsed / length
                        } else {
                            years as f64 + (end_day - anniversary) as f64 / length
                        }
                    }
                    _ => return Err(err::ILLEGAL_ARGUMENT),
                })
            }
            Rank => {
                argc(a, 2, 3)?;
                let x = self.num(&a[0])?;
                let data = self.nums(&a[1..2])?;
                let ascending = truthy(self.opt_num(a, 2, 0.0)?);
                if !data.iter().any(|&d| approx_eq(d, x)) {
                    return Err(err::NA);
                }
                let ahead = data.iter().filter(|&&d| !approx_eq(d, x) && if ascending { d < x } else { d > x }).count();
                num(ahead as f64 + 1.0)
            }
            Address => {
                argc(a, 2, 5)?;
                let (row, col) = (self.num(&a[0])?.floor(), self.num(&a[1])?.floor());
                let kind = self.opt_num(a, 2, 1.0)?.floor();
                if !(1.0..=8.0).contains(&kind) { return Err(err::NO_VALUE); }
                let kind = (kind as u32-1)%4;
                let (abs_row,abs_col) = (kind<2,kind%2==0);
                let a1=truthy(self.opt_num(a,3,1.0)?);
                let valid=|v:f64, absolute:bool, origin:u32, limit:u32| {
                    let index=if a1 || absolute {v-1.0} else {f64::from(origin)+v};
                    (0.0..f64::from(limit)).contains(&index)
                };
                if !valid(row,abs_row,self.row,crate::formula::MAX_ROW)
                    || !valid(col,abs_col,self.col,crate::formula::MAX_COL) {
                    return Err(err::ILLEGAL_ARGUMENT);
                }
                let mut out=String::new();
                if let Some(e)=a.get(4).filter(|e|!matches!(e,Expr::Missing)) {
                    let sheet=self.text(e)?;
                    if !sheet.is_empty() {
                        crate::formula::sheet_prefix(&sheet,false,&mut out);
                        out.push(if a1 {'.'} else {'!'});
                    }
                }
                if a1 {
                    if abs_col { out.push('$'); }
                    out.push_str(&crate::formula::col_name(col as u32 - 1));
                    if abs_row { out.push('$'); }
                    out.push_str(&(row as u32).to_string());
                } else {
                    for (axis,value,absolute) in [('R',row,abs_row),('C',col,abs_col)] {
                        out.push(axis);
                        if absolute { out.push_str(&(value as i64).to_string()); }
                        else if value!=0.0 { out.push_str(&format!("[{}]",value as i64)); }
                    }
                }
                text(out)
            }
            FormulaFn => {
                argc(a, 1, 1)?;
                let r = self.range(&a[0])?;
                match self.wb.cell(r.sheet, r.r1, r.c1) {
                    Some(Cell::Formula(i)) => text(format!("={}", self.wb.formula_text(&self.wb.formulas[*i as usize], false))),
                    _ => Err(err::NA),
                }
            }
            Hyperlink => {
                argc(a, 1, 2)?;
                Ok(Arg::V(self.val(a.get(1).filter(|e| !matches!(e, Expr::Missing)).unwrap_or(&a[0]))))
            }
            Unichar => {
                argc(a, 1, 1)?;
                let n = self.num(&a[0])?.floor();
                match char::from_u32(n.clamp(0.0, 4.0e9) as u32).filter(|_| n >= 1.0) {
                    Some(c) => text(c.to_string()),
                    None => Err(err::ILLEGAL_ARGUMENT),
                }
            }
            Unicode => {
                argc(a, 1, 1)?;
                match self.text(&a[0])?.chars().next() {
                    Some(c) => num(c as u32 as f64),
                    None => Err(err::ILLEGAL_ARGUMENT),
                }
            }
            Current=>{
                argc(a,0,0)?;
                num(PREVIOUS_OPERAND.with(|slot|slot.get()).ok_or(518u16)?)
            }
            Style=>{
                argc(a,1,3)?;
                self.text(&a[0])?;
                if a.len()>1 {return Err(err::ILLEGAL_ARGUMENT);}
                num(0.0)
            }
            Dde=>{
                argc(a,3,4)?;
                let mode=self.opt_num(a,3,0.0)?;
                if !matches!(mode,0.0|1.0|2.0){return Err(err::ILLEGAL_ARGUMENT);}
                let key=(self.text(&a[0])?.to_string(),self.text(&a[1])?.to_string(),
                    self.text(&a[2])?.to_string(),mode as u8);
                let value=self.wb.dde_values.get(&key).cloned().ok_or(err::NA)?;
                Ok(Arg::V(if mode==2.0 {Value::Text(self.to_text(&value)?)}else{value}))
            }
            GetPivotData=>{
                argc(a,6,6)?;
                let field=self.text(&a[0])?;
                let anchor=self.range(&a[1])?;
                let (area,names)=self.wb.pivot_at(anchor).ok_or(err::NO_REF)?;
                if !field.eq_ignore_ascii_case(names[2]) {return Err(err::NO_REF);}
                let mut filters=[None,None];
                for pair in a[2..].chunks_exact(2) {
                    let label=self.text(&pair[0])?;
                    let index=names[..2].iter().position(|s|s.eq_ignore_ascii_case(&label)).ok_or(err::NO_REF)?;
                    if filters[index].is_some() {return Err(err::NO_REF);}
                    filters[index]=Some(self.text(&pair[1])?);
                }
                let matches=|r,c,label:&str|self.wb.cell(area.sheet,r,c)
                    .is_some_and(|cell|self.wb.display_cell(cell).0.eq_ignore_ascii_case(label));
                let (Some(row),Some(column))=(&filters[0],&filters[1]) else{return Err(err::NO_REF)};
                let r=(area.r1+1..=area.r2).find(|&r|matches(r,area.c1,row)).ok_or(err::NO_REF)?;
                let c=(area.c1+1..=area.c2).find(|&c|matches(area.r1,c,column)).ok_or(err::NO_REF)?;
                Ok(Arg::V(self.wb.value_at(area.sheet,r,c)))
            }
            CellInfo=>{
                argc(a,1,2)?;
                let field=self.text(&a[0])?.to_ascii_uppercase();
                let loc=if a.len()==2 {self.range(&a[1])?} else {
                    Area{sheet:self.sheet,r1:self.row,r2:self.row,c1:self.col,c2:self.col}
                };
                let (sheet,r,c)=(loc.sheet,loc.r1,loc.c1);
                let cell=self.wb.cell(sheet,r,c);
                match field.as_str(){
                    "ROW"=>num((r+1) as f64),"COL"=>num((c+1) as f64),
                    "SHEET"=>num((sheet+1) as f64),
                    "ADDRESS"=>{
                        let mut s=String::new();
                        if sheet!=self.sheet {
                            let name=&self.wb.sheets[sheet as usize].name;
                            s.push('$');
                            if name.chars().all(|ch|ch.is_ascii_alphanumeric()||ch=='_'){s.push_str(name);}
                            else {s.push_str(&format!("'{}'",name.replace(char::from(39),"''")));}
                            s.push('.');
                        }
                        s.push('$');s.push_str(&crate::formula::col_name(c));s.push('$');s.push_str(&(r+1).to_string());
                        text(s)
                    }
                    "CONTENTS"=>Ok(Arg::V(self.wb.value_at(sheet,r,c))),
                    "TYPE"=>text(match cell {None=>"b",Some(Cell::Text(_))=>"l",_=>"v"}.to_owned()),
                    "PROTECT"=>num(if self.wb.sheets[sheet as usize].unlocked.iter().any(|a|a.contains(r,c)){0.0}else{1.0}),
                    "WIDTH"=>self.wb.widths.get(&(sheet,c)).map_or(Err(err::NO_VALUE), |v|num((*v as f64/7.0).round())),
                    "FORMAT"=>text(match cell {
                        Some(Cell::Num(_,Fmt::Date))=>"D4",Some(Cell::Num(_,Fmt::Time))=>"D9",
                        Some(Cell::Num(_,Fmt::Percent))=>"P2", Some(Cell::Num(_,Fmt::Currency))=>"C2",_=>"G",
                    }.into()),
                    "PREFIX"=>text(if matches!(cell,Some(Cell::Text(_))){"'"}else{""}.to_string()),
                    _=>Err(err::ILLEGAL_ARGUMENT),
                }
            }
            Info=>{
                argc(a,1,1)?;
                match self.text(&a[0])?.to_ascii_lowercase().as_str(){
                    "recalc"=>text("Automatic".into()),
                    "numfile"=>num(1.0),
                    "system"=>text(if cfg!(target_arch="wasm32") {"WEB".into()}else{std::env::consts::OS.to_uppercase()}),
                    "release"=>text(env!("CARGO_PKG_VERSION").to_owned()),
                    "osversion"=>text(format!("{} {}",std::env::consts::OS,std::env::consts::ARCH)),
                    _=>Err(err::ILLEGAL_ARGUMENT),
                }
            }
            RandBetween=>{
                argc(a,2,2)?;
                let (lo,hi)=(self.num(&a[0])?.ceil(),self.num(&a[1])?.floor());
                if lo>hi || lo.abs()>9e15 || hi.abs()>9e15 {return Err(err::ILLEGAL_ARGUMENT);}
                let Arg::V(Value::Num(sample))=self.call(Rand,&[])? else {return Err(err::ILLEGAL_ARGUMENT)};
                num((lo+((hi-lo+1.0)*sample).floor()).min(hi))
            }
            Rand => {
                argc(a, 0, 0)?;
                let mut x = self.wb.rng.get();
                x ^= x << 13;
                x ^= x >> 7;
                x ^= x << 17;
                self.wb.rng.set(x);
                num((x >> 11) as f64 / (1u64 << 53) as f64)
            }
        }
    }
}
