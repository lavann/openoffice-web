use crate::value::err;
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

pub const MAX_ROW: u32 = 1_048_576;
pub const MAX_COL: u32 = 1024;
const MAX_DEPTH: u32 = 64;

pub const ABS_COL: u8 = 1;
pub const ABS_ROW: u8 = 2;
pub const ABS_SHEET: u8 = 4;
// The column or row part no longer exists; shown as #REF! in its place.
pub const BAD_COL: u8 = 8;
pub const BAD_ROW: u8 = 16;
pub const SAME_SHEET: i32 = -1;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CRef {
    pub sheet: i32,
    pub col: u32,
    pub row: u32,
    pub flags: u8,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Op {
    Add,
    Sub,
    Mul,
    Div,
    Pow,
    Concat,
    Union,
    Intersect,
    Eq,
    Ne,
    Lt,
    Gt,
    Le,
    Ge,
}

macro_rules! funcs {
    ($($v:ident => $n:expr),* $(,)?) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub enum F { $($v),* }
        pub const FUNCS: &[(&str, F)] = &[ $(($n, F::$v)),* ];
    };
}

funcs! {
    Table => "TABLE",
    Subtotal => "SUBTOTAL", Sum => "SUM", Product => "PRODUCT", Average => "AVERAGE", Min => "MIN", Max => "MAX",
    Count => "COUNT", CountA => "COUNTA", CountBlank => "COUNTBLANK",
    SumIf => "SUMIF", CountIf => "COUNTIF", AverageIf => "AVERAGEIF",
    SumProduct => "SUMPRODUCT", SumSq => "SUMSQ",
    Complex => "COMPLEX", ImReal => "IMREAL", Imaginary => "IMAGINARY", ImAbs => "IMABS",
    ImArgument => "IMARGUMENT", ImConjugate => "IMCONJUGATE", ImCos => "IMCOS", ImCosh => "IMCOSH",
    ImCot => "IMCOT", ImCsc => "IMCSC", ImCsch => "IMCSCH", ImDiv => "IMDIV", ImExp => "IMEXP",
    ImLn => "IMLN", ImLog10 => "IMLOG10", ImLog2 => "IMLOG2", ImPower => "IMPOWER",
    ImProduct => "IMPRODUCT", ImSec => "IMSEC", ImSech => "IMSECH", ImSin => "IMSIN",
    ImSinh => "IMSINH", ImSqrt => "IMSQRT", ImSub => "IMSUB", ImSum => "IMSUM", ImTan => "IMTAN",
    Asc => "ASC", Jis => "JIS", Rot13 => "ROT13", Dollar => "DOLLAR", Fixed => "FIXED",
    LenB => "LENB", LeftB => "LEFTB", RightB => "RIGHTB", MidB => "MIDB",
    Arabic => "ARABIC", Clean => "CLEAN", DateValue => "DATEVALUE", TimeValue => "TIMEVALUE",
    SheetNo => "SHEET", Sheets => "SHEETS", IsRef => "ISREF", Areas => "AREAS",
    BinomDist => "BINOMDIST", CritBinom => "CRITBINOM", BinomialRange => "B",
    HypGeomDist => "HYPGEOMDIST", NegBinomDist => "NEGBINOMDIST", Poisson => "POISSON",
    Prob => "PROB", Multinomial => "MULTINOMIAL", SeriesSum => "SERIESSUM",
    ChiTest => "CHITEST", FTest => "FTEST", TTest => "TTEST", ZTest => "ZTEST",
    Dde => "DDE",
    GetPivotData => "GETPIVOTDATA",
    CellInfo => "CELL", Info => "INFO", Current => "CURRENT", Style => "STYLE",
    RandBetween => "RANDBETWEEN",
    Convert => "CONVERT", ConvertAdd => "CONVERT_ADD", EuroConvert => "EUROCONVERT",
    BahtText => "BAHTTEXT",
    BesselI => "BESSELI", BesselJ => "BESSELJ", BesselK => "BESSELK", BesselY => "BESSELY",
    Gamma => "GAMMA", GammaLn => "GAMMALN", GammaDist => "GAMMADIST", GammaInv => "GAMMAINV",
    ChiDist => "CHIDIST", ChiInv => "CHIINV", ChiSqDist => "CHISQDIST", ChiSqInv => "CHISQINV",
    BetaDist => "BETADIST", BetaInv => "BETAINV", FDist => "FDIST", FInv => "FINV",
    TDist => "TDIST", TInv => "TINV",
    Erf => "ERF", Erfc => "ERFC", Gauss => "GAUSS", Confidence => "CONFIDENCE",
    NormDist => "NORMDIST", NormSDist => "NORMSDIST", NormInv => "NORMINV", NormSInv => "NORMSINV",
    LogNormDist => "LOGNORMDIST", LogInv => "LOGINV", ExponDist => "EXPONDIST", Weibull => "WEIBULL",
    AmorLinc => "AMORLINC", AmorDegrc => "AMORDEGRC", OddLPrice => "ODDLPRICE",
    OddLYield => "ODDLYIELD", OddFPrice => "ODDFPRICE", OddFYield => "ODDFYIELD",
    CoupDayBs => "COUPDAYBS", CoupDays => "COUPDAYS", CoupDaysNc => "COUPDAYSNC",
    CoupNcd => "COUPNCD", CoupPcd => "COUPPCD", CoupNum => "COUPNUM",
    Price => "PRICE", Yield => "YIELD", PriceMat => "PRICEMAT", YieldMat => "YIELDMAT",
    Duration => "DURATION", BondDuration => "DURATION_ADD", MDuration => "MDURATION",
    AccrIntM => "ACCRINTM", AccrInt => "ACCRINT",
    DollarDe => "DOLLARDE", DollarFr => "DOLLARFR", IsPmt => "ISPMT", Rri => "RRI",
    Intrate => "INTRATE", Disc => "DISC", PriceDisc => "PRICEDISC", YieldDisc => "YIELDDISC",
    Received => "RECEIVED", TBillEq => "TBILLEQ", TBillPrice => "TBILLPRICE", TBillYield => "TBILLYIELD",
    FvSchedule => "FVSCHEDULE",
    FactDouble => "FACTDOUBLE", SqrtPi => "SQRTPI", Quotient => "QUOTIENT",
    Delta => "DELTA", GeStep => "GESTEP", MRound => "MROUND",
    Base => "BASE", Decimal => "DECIMAL",
    Bin2Dec => "BIN2DEC", Bin2Oct => "BIN2OCT", Bin2Hex => "BIN2HEX",
    Oct2Bin => "OCT2BIN", Oct2Dec => "OCT2DEC", Oct2Hex => "OCT2HEX",
    Hex2Bin => "HEX2BIN", Hex2Dec => "HEX2DEC", Hex2Oct => "HEX2OCT",
    Dec2Bin => "DEC2BIN", Dec2Oct => "DEC2OCT", Dec2Hex => "DEC2HEX",
    TextFn => "TEXT", Roman => "ROMAN",
    Indirect => "INDIRECT", Offset => "OFFSET",
    Pv => "PV", Fv => "FV", Pmt => "PMT", Ipmt => "IPMT", Ppmt => "PPMT", Nper => "NPER", Rate => "RATE", Npv => "NPV", Irr => "IRR", Mirr => "MIRR", Sln => "SLN", Syd => "SYD",
    Db => "DB", Ddb => "DDB", Vdb => "VDB",
    CumIpmt => "CUMIPMT", CumPrinc => "CUMPRINC",
    Effective => "EFFECT", Nominal => "NOMINAL",
    DSum => "DSUM", DCount => "DCOUNT", DCountA => "DCOUNTA", DAverage => "DAVERAGE",
    DStDev => "DSTDEV", DStDevP => "DSTDEVP", DVar => "DVAR", DVarP => "DVARP",
    DMin => "DMIN", DMax => "DMAX", DProduct => "DPRODUCT", DGet => "DGET",
    Abs => "ABS", Sqrt => "SQRT", Int => "INT", Round => "ROUND", RoundUp => "ROUNDUP",
    RoundDown => "ROUNDDOWN", Trunc => "TRUNC", Mod => "MOD", Power => "POWER", Exp => "EXP",
    Ln => "LN", Log => "LOG", Log10 => "LOG10", Sin => "SIN", Cos => "COS", Tan => "TAN",
    Asin => "ASIN", Acos => "ACOS", Atan => "ATAN", Atan2 => "ATAN2", Pi => "PI",
    Acot => "ACOT", Asinh => "ASINH", Acosh => "ACOSH", Atanh => "ATANH", Acoth => "ACOTH",
    Sinh => "SINH", Cosh => "COSH", Tanh => "TANH", Coth => "COTH", Cot => "COT",
    Csc => "CSC", Csch => "CSCH", Sec => "SEC", Sech => "SECH",
    Sign => "SIGN", Ceiling => "CEILING", Floor => "FLOOR", Even => "EVEN", Odd => "ODD",
    Fact => "FACT", Degrees => "DEGREES", Radians => "RADIANS",
    AveDev => "AVEDEV", DevSq => "DEVSQ", GeoMean => "GEOMEAN", HarMean => "HARMEAN",
    Mode => "MODE", Kurt => "KURT", Skew => "SKEW", TrimMean => "TRIMMEAN",
    Percentile => "PERCENTILE", PercentRank => "PERCENTRANK", Quartile => "QUARTILE",
    Standardize => "STANDARDIZE", Fisher => "FISHER", FisherInv => "FISHERINV", Phi => "PHI",
    Combin => "COMBIN", Combina => "COMBINA", Permut => "PERMUT", PermutationA => "PERMUTATIONA",
    Gcd => "GCD", Lcm => "LCM",
    AverageA => "AVERAGEA", MinA => "MINA", MaxA => "MAXA", VarA => "VARA",
    VarPA => "VARPA", StDevA => "STDEVA", StDevPA => "STDEVPA",
    SumX2MY2 => "SUMX2MY2", SumX2PY2 => "SUMX2PY2", SumXMY2 => "SUMXMY2",
    Median => "MEDIAN", StDev => "STDEV", StDevP => "STDEVP", Var => "VAR", VarP => "VARP",
    Slope => "SLOPE", Intercept => "INTERCEPT", Forecast => "FORECAST", Steyx => "STEYX", Linest => "LINEST",
    Trend => "TREND", Growth => "GROWTH", Logest => "LOGEST",
    Correl => "CORREL", Pearson => "PEARSON", Rsq => "RSQ", Covar => "COVAR",
    Large => "LARGE", Small => "SMALL",
    If => "IF", And => "AND", Or => "OR", Not => "NOT", True => "TRUE", False => "FALSE",
    TypeCode => "TYPE", ErrorType => "ERRORTYPE", Xor => "XOR", MUnit => "MUNIT",
    IsNumber => "ISNUMBER", IsText => "ISTEXT", IsNonText => "ISNONTEXT", IsBlank => "ISBLANK",
    IsError => "ISERROR", IsErr => "ISERR", IsNa => "ISNA", IsLogical => "ISLOGICAL",
    IsFormula => "ISFORMULA", IsEven => "ISEVEN", IsOdd => "ISODD", Na => "NA", N => "N", T => "T",
    Len => "LEN", Left => "LEFT", Right => "RIGHT", Mid => "MID", Upper => "UPPER",
    Lower => "LOWER", Proper => "PROPER", Trim => "TRIM", Concatenate => "CONCATENATE",
    Find => "FIND", Search => "SEARCH", Substitute => "SUBSTITUTE", Replace => "REPLACE",
    Rept => "REPT", Exact => "EXACT", ValueFn => "VALUE", Char => "CHAR", Code => "CODE",
    VLookup => "VLOOKUP", HLookup => "HLOOKUP", Index => "INDEX", Transpose => "TRANSPOSE", MMult => "MMULT", MInverse => "MINVERSE", MDeterm => "MDETERM", Frequency => "FREQUENCY", Match => "MATCH",
    Lookup => "LOOKUP",
    Choose => "CHOOSE", Row => "ROW", Column => "COLUMN", Rows => "ROWS", Columns => "COLUMNS",
    Date => "DATE", Year => "YEAR", Month => "MONTH", Day => "DAY", Today => "TODAY",
    Now => "NOW", Weekday => "WEEKDAY", Hour => "HOUR", Minute => "MINUTE", Second => "SECOND",
    Time => "TIME", Days => "DAYS", Days360 => "DAYS360", YearFrac => "YEARFRAC",
    Rank => "RANK", Address => "ADDRESS", FormulaFn => "FORMULA", Hyperlink => "HYPERLINK",
    Unichar => "UNICHAR", Unicode => "UNICODE", Rand => "RAND",
    Xirr => "XIRR", Xnpv => "XNPV",
    SumIfs => "SUMIFS", CountIfs => "COUNTIFS", AverageIfs => "AVERAGEIFS",
    DaysInMonth => "DAYSINMONTH", DaysInYear => "DAYSINYEAR", IsLeapYear => "ISLEAPYEAR",
    WeeksInYear => "WEEKSINYEAR", Weeks => "WEEKS", Months => "MONTHS", Years => "YEARS",
    EasterSunday => "EASTERSUNDAY", WeekNumAdd => "WEEKNUM_ADD",
    WeekNum => "WEEKNUM",
    EDate => "EDATE", EoMonth => "EOMONTH",
    Workday => "WORKDAY", NetworkDays => "NETWORKDAYS",
}

thread_local! {
    static BY_NAME: RefCell<HashMap<&'static str, F>> = RefCell::new(FUNCS.iter().cloned().collect());
}

pub fn func_by_name(upper: &str) -> Option<F> {
    match upper {
        "MULTIPLE.OPERATIONS" => Some(F::Table),
        "LEGACY.CHIDIST" => Some(F::ChiDist),
        "LEGACY.CHIINV" => Some(F::ChiInv),
        "LEGACY.FDIST" => Some(F::FDist),
        "LEGACY.FINV" => Some(F::FInv),
        "COM.SUN.STAR.SHEET.ADDIN.ANALYSIS.GETMULTINOMIAL" => Some(F::Multinomial),
        "COM.SUN.STAR.SHEET.ADDIN.ANALYSIS.GETSERIESSUM" => Some(F::SeriesSum),
        "LEGACY.CHITEST" => Some(F::ChiTest),
        "ORG.OPENOFFICE.DAYSINMONTH" => Some(F::DaysInMonth),
        "ORG.OPENOFFICE.DAYSINYEAR" => Some(F::DaysInYear),
        "ORG.OPENOFFICE.ISLEAPYEAR" => Some(F::IsLeapYear),
        "ORG.OPENOFFICE.WEEKSINYEAR" => Some(F::WeeksInYear),
        "ORG.OPENOFFICE.WEEKS" => Some(F::Weeks),
        "ORG.OPENOFFICE.MONTHS" => Some(F::Months),
        "ORG.OPENOFFICE.YEARS" => Some(F::Years),
        "ORG.OPENOFFICE.ERRORTYPE" => Some(F::ErrorType),
        "ORG.OPENOFFICE.ROT13" => Some(F::Rot13),
        "COM.SUN.STAR.SHEET.ADDIN.ANALYSIS.GETCOUPDAYBS" => Some(F::CoupDayBs),
        "COM.SUN.STAR.SHEET.ADDIN.ANALYSIS.GETCOUPDAYS" => Some(F::CoupDays),
        "COM.SUN.STAR.SHEET.ADDIN.ANALYSIS.GETCOUPDAYSNC" => Some(F::CoupDaysNc),
        "COM.SUN.STAR.SHEET.ADDIN.ANALYSIS.GETCOUPNCD" => Some(F::CoupNcd),
        "COM.SUN.STAR.SHEET.ADDIN.ANALYSIS.GETCOUPPCD" => Some(F::CoupPcd),
        "COM.SUN.STAR.SHEET.ADDIN.ANALYSIS.GETCOUPNUM" => Some(F::CoupNum),
        "COM.SUN.STAR.SHEET.ADDIN.ANALYSIS.GETPRICE" => Some(F::Price),
        "COM.SUN.STAR.SHEET.ADDIN.ANALYSIS.GETYIELD" => Some(F::Yield),
        "COM.SUN.STAR.SHEET.ADDIN.ANALYSIS.GETPRICEMAT" => Some(F::PriceMat),
        "COM.SUN.STAR.SHEET.ADDIN.ANALYSIS.GETYIELDMAT" => Some(F::YieldMat),
        "COM.SUN.STAR.SHEET.ADDIN.ANALYSIS.GETMDURATION" => Some(F::MDuration),
        "COM.SUN.STAR.SHEET.ADDIN.ANALYSIS.GETACCRINTM" => Some(F::AccrIntM),
        "COM.SUN.STAR.SHEET.ADDIN.ANALYSIS.GETACCRINT" => Some(F::AccrInt),
        "PDURATION" => Some(F::Duration),
        "COM.SUN.STAR.SHEET.ADDIN.ANALYSIS.GETDURATION" => Some(F::BondDuration),
        "COM.SUN.STAR.SHEET.ADDIN.ANALYSIS.GETBESSELI" => Some(F::BesselI),
        "COM.SUN.STAR.SHEET.ADDIN.ANALYSIS.GETBESSELJ" => Some(F::BesselJ),
        "COM.SUN.STAR.SHEET.ADDIN.ANALYSIS.GETBESSELK" => Some(F::BesselK),
        "COM.SUN.STAR.SHEET.ADDIN.ANALYSIS.GETBESSELY" => Some(F::BesselY),
        "ORG.OPENOFFICE.CONVERT" => Some(F::Convert),
        "COM.MICROSOFT.BAHTTEXT" => Some(F::BahtText),
        "COM.SUN.STAR.SHEET.ADDIN.ANALYSIS.GETCONVERT" => Some(F::ConvertAdd),
        "COM.SUN.STAR.SHEET.ADDIN.ANALYSIS.GETAMORLINC" => Some(F::AmorLinc),
        "COM.SUN.STAR.SHEET.ADDIN.ANALYSIS.GETAMORDEGRC" => Some(F::AmorDegrc),
        "COM.SUN.STAR.SHEET.ADDIN.ANALYSIS.GETODDLPRICE" => Some(F::OddLPrice),
        "COM.SUN.STAR.SHEET.ADDIN.ANALYSIS.GETODDLYIELD" => Some(F::OddLYield),
        "COM.SUN.STAR.SHEET.ADDIN.ANALYSIS.GETODDFPRICE" => Some(F::OddFPrice),
        "COM.SUN.STAR.SHEET.ADDIN.ANALYSIS.GETODDFYIELD" => Some(F::OddFYield),
        "COM.SUN.STAR.SHEET.ADDIN.ANALYSIS.GETRANDBETWEEN" => Some(F::RandBetween),
        "ORG.OPENOFFICE.STYLE" => Some(F::Style),
        "ORG.OPENOFFICE.CURRENT" => Some(F::Current),
        "LEGACY.NORMSDIST" => Some(F::NormSDist),
        "LEGACY.NORMSINV" => Some(F::NormSInv),
        "ZGZ" => Some(F::Rri),
        "CUMIPMT_ADD" => Some(F::CumIpmt),
        "CUMPRINC_ADD" => Some(F::CumPrinc),
        "EFFECT_ADD" => Some(F::Effective),
        "NOMINAL_ADD" => Some(F::Nominal),
        "GCD_ADD" => Some(F::Gcd),
        "LCM_ADD" => Some(F::Lcm),
        "ISEVEN_ADD" => Some(F::IsEven),
        "ISODD_ADD" => Some(F::IsOdd),
        "EFFECTIVE" => Some(F::Effective),
        "COM.SUN.STAR.SHEET.ADDIN.ANALYSIS.GETFACTDOUBLE" => Some(F::FactDouble),
        "COM.SUN.STAR.SHEET.ADDIN.ANALYSIS.GETSQRTPI" => Some(F::SqrtPi),
        "COM.SUN.STAR.SHEET.ADDIN.ANALYSIS.GETQUOTIENT" => Some(F::Quotient),
        "COM.SUN.STAR.SHEET.ADDIN.ANALYSIS.GETDELTA" => Some(F::Delta),
        "COM.SUN.STAR.SHEET.ADDIN.ANALYSIS.GETGESTEP" => Some(F::GeStep),
        "COM.SUN.STAR.SHEET.ADDIN.ANALYSIS.GETMROUND" => Some(F::MRound),
        "COM.SUN.STAR.SHEET.ADDIN.ANALYSIS.GETBIN2DEC" => Some(F::Bin2Dec),
        "COM.SUN.STAR.SHEET.ADDIN.ANALYSIS.GETBIN2OCT" => Some(F::Bin2Oct),
        "COM.SUN.STAR.SHEET.ADDIN.ANALYSIS.GETBIN2HEX" => Some(F::Bin2Hex),
        "COM.SUN.STAR.SHEET.ADDIN.ANALYSIS.GETOCT2BIN" => Some(F::Oct2Bin),
        "COM.SUN.STAR.SHEET.ADDIN.ANALYSIS.GETOCT2DEC" => Some(F::Oct2Dec),
        "COM.SUN.STAR.SHEET.ADDIN.ANALYSIS.GETOCT2HEX" => Some(F::Oct2Hex),
        "COM.SUN.STAR.SHEET.ADDIN.ANALYSIS.GETHEX2BIN" => Some(F::Hex2Bin),
        "COM.SUN.STAR.SHEET.ADDIN.ANALYSIS.GETHEX2DEC" => Some(F::Hex2Dec),
        "COM.SUN.STAR.SHEET.ADDIN.ANALYSIS.GETHEX2OCT" => Some(F::Hex2Oct),
        "COM.SUN.STAR.SHEET.ADDIN.ANALYSIS.GETDEC2BIN" => Some(F::Dec2Bin),
        "COM.SUN.STAR.SHEET.ADDIN.ANALYSIS.GETDEC2OCT" => Some(F::Dec2Oct),
        "COM.SUN.STAR.SHEET.ADDIN.ANALYSIS.GETDEC2HEX" => Some(F::Dec2Hex),
        "COM.SUN.STAR.SHEET.ADDIN.ANALYSIS.GETDOLLARDE" => Some(F::DollarDe),
        "COM.SUN.STAR.SHEET.ADDIN.ANALYSIS.GETDOLLARFR" => Some(F::DollarFr),
        "COM.SUN.STAR.SHEET.ADDIN.ANALYSIS.GETINTRATE" => Some(F::Intrate),
        "COM.SUN.STAR.SHEET.ADDIN.ANALYSIS.GETDISC" => Some(F::Disc),
        "COM.SUN.STAR.SHEET.ADDIN.ANALYSIS.GETPRICEDISC" => Some(F::PriceDisc),
        "COM.SUN.STAR.SHEET.ADDIN.ANALYSIS.GETYIELDDISC" => Some(F::YieldDisc),
        "COM.SUN.STAR.SHEET.ADDIN.ANALYSIS.GETRECEIVED" => Some(F::Received),
        "COM.SUN.STAR.SHEET.ADDIN.ANALYSIS.GETTBILLEQ" => Some(F::TBillEq),
        "COM.SUN.STAR.SHEET.ADDIN.ANALYSIS.GETTBILLPRICE" => Some(F::TBillPrice),
        "COM.SUN.STAR.SHEET.ADDIN.ANALYSIS.GETTBILLYIELD" => Some(F::TBillYield),
        "COM.SUN.STAR.SHEET.ADDIN.ANALYSIS.GETFVSCHEDULE" => Some(F::FvSchedule),
        "COM.SUN.STAR.SHEET.ADDIN.ANALYSIS.GETERF" => Some(F::Erf),
        "COM.SUN.STAR.SHEET.ADDIN.ANALYSIS.GETERFC" => Some(F::Erfc),
        "COM.SUN.STAR.SHEET.ADDIN.ANALYSIS.GETXIRR" => Some(F::Xirr),
        "COM.SUN.STAR.SHEET.ADDIN.ANALYSIS.GETXNPV" => Some(F::Xnpv),
        "COM.SUN.STAR.SHEET.ADDIN.ANALYSIS.GETEDATE" => Some(F::EDate),
        "COM.SUN.STAR.SHEET.ADDIN.ANALYSIS.GETEOMONTH" => Some(F::EoMonth),
        "COM.SUN.STAR.SHEET.ADDIN.ANALYSIS.GETYEARFRAC" => Some(F::YearFrac),
        "COM.SUN.STAR.SHEET.ADDIN.ANALYSIS.GETWORKDAY" => Some(F::Workday),
        "COM.SUN.STAR.SHEET.ADDIN.ANALYSIS.GETNETWORKDAYS" => Some(F::NetworkDays),
        _ => BY_NAME.with(|m| m.borrow().get(upper).copied()),
    }
}

pub fn func_name(f: F) -> &'static str {
    FUNCS.iter().find(|x| x.1 == f).map(|x| x.0).unwrap_or("?")
}

#[derive(Clone, Debug)]
pub enum Expr {
    Num(f64),
    Str(Rc<str>),
    Ref(CRef),
    Range(CRef, CRef),
    Name(Rc<str>),
    Neg(Box<Expr>),
    Plus(Box<Expr>),
    Percent(Box<Expr>),
    Paren(Box<Expr>),
    Bin(Op, Box<Expr>, Box<Expr>),
    // The range operator between two reference expressions, e.g. `Name1:Name2`.
    RangeOp(Box<Expr>, Box<Expr>),
    Func(F, Vec<Expr>),
    Unknown(Rc<str>, Vec<Expr>),
    // Syntax this build does not evaluate; kept verbatim so it survives a save.
    Unsupported(Rc<str>),
    Array(Rc<str>),
    Missing,
    Err(u16),
}

impl Expr {
    pub fn walk(&self, visit: &mut dyn FnMut(&Expr)) {
        visit(self);
        match self {
            Expr::Neg(e) | Expr::Plus(e) | Expr::Percent(e) | Expr::Paren(e) => e.walk(visit),
            Expr::Bin(_, a, b) | Expr::RangeOp(a, b) => {
                a.walk(visit);
                b.walk(visit);
            }
            Expr::Func(_, args) | Expr::Unknown(_, args) => args.iter().for_each(|a| a.walk(visit)),
            _ => {}
        }
    }

    // True when the formula uses something this build cannot evaluate.
    pub fn has_unsupported(&self) -> bool {
        let mut found = false;
        self.walk(&mut |e| found |= matches!(e, Expr::Unknown(..) | Expr::Unsupported(_)));
        found
    }

    // True when the result legitimately changes between recalculations.
    pub fn is_volatile(&self) -> bool {
        let mut found = false;
        self.walk(&mut |e| found |= matches!(e, Expr::Func(F::Today | F::Now | F::Rand | F::RandBetween, _)));
        found
    }
}

// What became of a reference after cells were copied, moved, inserted or deleted.
pub enum Moved {
    Same,
    To(CRef, CRef),
    Gone,
}

// Rebuilds an expression, passing every cell and range reference through `f`.
// Returns None when nothing changed. A reference that is gone becomes #REF!.
pub fn rewrite(e: &Expr, f: &mut dyn FnMut(&CRef, &CRef) -> Moved) -> Option<Expr> {
    let gone = || Some(Expr::Err(crate::value::err::NO_REF));
    match e {
        Expr::Ref(r) => match f(r, r) {
            Moved::Same => None,
            Moved::To(a, _) => Some(Expr::Ref(a)),
            Moved::Gone => gone(),
        },
        Expr::Range(a, b) => match f(a, b) {
            Moved::Same => None,
            Moved::To(x, y) => Some(Expr::Range(x, y)),
            Moved::Gone => gone(),
        },
        Expr::Neg(x) => rewrite(x, f).map(|n| Expr::Neg(Box::new(n))),
        Expr::Plus(x) => rewrite(x, f).map(|n| Expr::Plus(Box::new(n))),
        Expr::Percent(x) => rewrite(x, f).map(|n| Expr::Percent(Box::new(n))),
        Expr::Paren(x) => rewrite(x, f).map(|n| Expr::Paren(Box::new(n))),
        Expr::Bin(_, a, b) | Expr::RangeOp(a, b) => {
            let (x, y) = (rewrite(a, f), rewrite(b, f));
            if x.is_none() && y.is_none() {
                return None;
            }
            let (x, y) = (Box::new(x.unwrap_or_else(|| (**a).clone())), Box::new(y.unwrap_or_else(|| (**b).clone())));
            Some(match e {
                Expr::Bin(op, ..) => Expr::Bin(*op, x, y),
                _ => Expr::RangeOp(x, y),
            })
        }
        Expr::Func(_, args) | Expr::Unknown(_, args) => {
            let new: Vec<Option<Expr>> = args.iter().map(|a| rewrite(a, f)).collect();
            if new.iter().all(|n| n.is_none()) {
                return None;
            }
            let args: Vec<Expr> = new.into_iter().zip(args).map(|(n, old)| n.unwrap_or_else(|| old.clone())).collect();
            Some(match e {
                Expr::Func(fun, _) => Expr::Func(*fun, args),
                Expr::Unknown(name, _) => Expr::Unknown(name.clone(), args),
                _ => unreachable!(),
            })
        }
        _ => None,
    }
}

// Moves the relative parts of a reference, as when a formula is copied to another cell.
// A part that would leave the sheet is marked as gone.
fn shift_ref(r: &CRef, rows: i64, cols: i64) -> CRef {
    let mut out = *r;
    if r.flags & (ABS_ROW | BAD_ROW) == 0 {
        match u32::try_from(r.row as i64 + rows).ok().filter(|&v| v < MAX_ROW) {
            Some(v) => out.row = v,
            None => out.flags |= BAD_ROW,
        }
    }
    if r.flags & (ABS_COL | BAD_COL) == 0 {
        match u32::try_from(r.col as i64 + cols).ok().filter(|&v| v < MAX_COL) {
            Some(v) => out.col = v,
            None => out.flags |= BAD_COL,
        }
    }
    out
}

// The expression as it reads when its formula is copied `rows` down and `cols` across.
pub fn shifted(e: &Expr, rows: i64, cols: i64) -> Expr {
    copied(e,rows,cols,0,0)
}

// An omitted sheet binds at the destination. An explicit relative sheet
// moves by the tab offset even when the row or column is absolute.
pub(crate) fn copied(e:&Expr, rows:i64, cols:i64, sheet_delta:i32, sheet_count:i32) -> Expr {
    let copy_ref=|r:&CRef| {
        let mut out=shift_ref(r,rows,cols);
        if sheet_delta!=0 && r.sheet!=SAME_SHEET && r.flags & ABS_SHEET==0 {
            out.sheet+=sheet_delta;
            if !(0..sheet_count).contains(&out.sheet) {return None;}
        }
        Some(out)
    };
    rewrite(e,&mut |a,b|match (copy_ref(a),copy_ref(b)) {
        (Some(x),Some(y)) if x==*a && y==*b => Moved::Same,
        (Some(x),Some(y)) => Moved::To(x,y),
        _ => Moved::Gone,
    }).unwrap_or_else(||e.clone())
}

pub fn col_name(mut col: u32) -> String {
    let mut s = Vec::new();
    loop {
        s.push(b'A' + (col % 26) as u8);
        if col < 26 {
            break;
        }
        col = col / 26 - 1;
    }
    s.reverse();
    String::from_utf8(s).unwrap_or_default()
}

fn is_ident(c: u8) -> bool {
    c.is_ascii_alphanumeric() || c == b'_' || c == b'$' || c >= 0x80
}

fn gone_here(b: &[u8], i: usize) -> bool {
    b.len() >= i + 5 && b[i..i + 5].eq_ignore_ascii_case(b"#REF!")
}

// Parses `$?LETTERS$?DIGITS` starting at `i`; returns the reference and the end offset.
// Either part may be `#REF!`, as OpenOffice writes a reference to a deleted column or row.
fn scan_cell(b: &[u8], mut i: usize) -> Option<(u32, u32, u8, usize)> {
    let mut flags = 0;
    if b.get(i) == Some(&b'$') {
        flags |= ABS_COL;
        i += 1;
    }
    let mut col: u32 = 0;
    let mut n = 0;
    if gone_here(b, i) {
        flags |= BAD_COL;
        col = 1;
        n = 1;
        i += 5;
    }
    while let Some(c) = b.get(i).filter(|c| c.is_ascii_alphabetic() && flags & BAD_COL == 0) {
        col = col * 26 + (c.to_ascii_uppercase() - b'A') as u32 + 1;
        n += 1;
        i += 1;
        if n > 4 {
            return None;
        }
    }
    if n == 0 || col > MAX_COL {
        return None;
    }
    if b.get(i) == Some(&b'$') {
        flags |= ABS_ROW;
        i += 1;
    }
    let mut row: u64 = 0;
    let mut d = 0;
    if gone_here(b, i) {
        flags |= BAD_ROW;
        row = 1;
        d = 1;
        i += 5;
    }
    while let Some(c) = b.get(i).filter(|c| c.is_ascii_digit() && flags & BAD_ROW == 0) {
        row = row * 10 + (c - b'0') as u64;
        d += 1;
        i += 1;
        if d > 8 {
            return None;
        }
    }
    if d == 0 || row == 0 || row > MAX_ROW as u64 {
        return None;
    }
    Some((col - 1, row as u32 - 1, flags, i))
}

pub fn parse_cell(s: &str) -> Option<(u32, u32, u8)> {
    let b = s.as_bytes();
    scan_cell(b, 0).filter(|r| r.3 == b.len()).map(|r| (r.0, r.1, r.2))
}

// A bare column name such as `B` or `amk`, as used in whole-column references.
fn whole_column(e: &Expr) -> Option<u32> {
    let Expr::Name(n) = e else { return None };
    if n.is_empty() || n.len() > 4 || !n.bytes().all(|c| c.is_ascii_alphabetic()) {
        return None;
    }
    let col = n.bytes().fold(0u32, |a, c| a * 26 + (c.to_ascii_uppercase() - b'A') as u32 + 1);
    (col <= MAX_COL).then(|| col - 1)
}

pub struct Parser<'a> {
    src: &'a str,
    b: &'a [u8],
    pos: usize,
    odf: bool,
    depth: u32,
    sheets: &'a dyn Fn(&str) -> Option<u16>,
}

// ODF constant tables use semicolons between columns and pipes between rows.
// Preserve the original spelling for saving, including doubled quotes in text.
pub fn constant_array(raw: &str) -> Option<Vec<Vec<crate::value::Value>>> {
    use crate::value::Value;
    let inner = raw.strip_prefix('{')?.strip_suffix('}')?;
    let mut rows = Vec::new();
    let mut row = Vec::new();
    let mut start = 0;
    let mut quoted = false;
    for (index, ch) in inner.char_indices().chain(std::iter::once((inner.len(), '|'))) {
        if ch == '"' {
            quoted = !quoted;
        }
        if quoted || !matches!(ch, ';' | '|') {
            continue;
        }
        let field = inner[start..index].trim();
        let value = if let Some(s) = field.strip_prefix('"').and_then(|s| s.strip_suffix('"')) {
            Value::Text(s.replace("\"\"", "\"").into())
        } else if field.eq_ignore_ascii_case("TRUE") || field.eq_ignore_ascii_case("FALSE") {
            Value::Bool(field.eq_ignore_ascii_case("TRUE"))
        } else if crate::value::err_from_string(field).is_some() {
            // OpenOffice reports a compilation error for error tokens inside inline arrays.
            Value::Err(err::CODE_OVERFLOW)
        } else {
            Value::Num(field.parse::<f64>().ok().filter(|n| n.is_finite())?)
        };
        row.push(value);
        if ch == '|' {
            rows.push(std::mem::take(&mut row));
        }
        start = index + 1;
    }
    if quoted || rows.is_empty() || rows.iter().any(|row| row.len() != rows[0].len()) {
        return None;
    }
    Some(rows)
}

pub fn parse(src: &str, odf: bool, sheets: &dyn Fn(&str) -> Option<u16>) -> Result<Expr, u16> {
    let mut p = Parser { src, b: src.as_bytes(), pos: 0, odf, depth: 0, sheets };
    let result = p.expr().and_then(|e| {
        p.ws();
        match p.peek() {
            None => Ok(e),
            Some(b')') => Err(err::PAIR),
            Some(_) => Err(err::OPERATOR_EXPECTED),
        }
    });
    // Keep reference expressions outside this grammar intact for round-trip saving.
    if result.is_err() && has_reference_operator(src) {
        return Ok(Expr::Unsupported(src.into()));
    }
    result
}

fn has_reference_operator(src: &str) -> bool {
    let mut quote = 0u8;
    for &c in src.as_bytes() {
        if quote != 0 {
            if c == quote {
                quote = 0;
            }
        } else if c == b'"' || c == b'\'' {
            quote = c;
        } else if c == b'~' || c == b'!' {
            return true;
        }
    }
    false
}

// Parses an ODF cell range address such as `$Sheet1.$A$1:.$B$2`.
pub fn parse_odf_address(addr: &str, sheets: &dyn Fn(&str) -> Option<u16>) -> Option<(CRef, CRef)> {
    let p = Parser { src: addr, b: addr.as_bytes(), pos: 0, odf: true, depth: 0, sheets };
    match p.odf_address(addr) {
        Expr::Ref(a) => Some((a, a)),
        Expr::Range(a, b) => Some((a, b)),
        _ => None,
    }
}

impl<'a> Parser<'a> {
    fn peek(&self) -> Option<u8> {
        self.b.get(self.pos).copied()
    }

    fn ws(&mut self) {
        while matches!(self.peek(), Some(b' ' | b'\t' | b'\n' | b'\r')) {
            self.pos += 1;
        }
    }

    fn eat(&mut self, s: &str) -> bool {
        if self.b[self.pos..].starts_with(s.as_bytes()) {
            self.pos += s.len();
            true
        } else {
            false
        }
    }

    fn enter(&mut self) -> Result<(), u16> {
        self.depth += 1;
        if self.depth > MAX_DEPTH {
            Err(err::CODE_OVERFLOW)
        } else {
            Ok(())
        }
    }

    fn expr(&mut self) -> Result<Expr, u16> {
        self.enter()?;
        let mut l = self.concat()?;
        loop {
            self.ws();
            let op = if self.eat("<=") {
                Op::Le
            } else if self.eat(">=") {
                Op::Ge
            } else if self.eat("<>") {
                Op::Ne
            } else if self.eat("<") {
                Op::Lt
            } else if self.eat(">") {
                Op::Gt
            } else if self.eat("=") {
                Op::Eq
            } else {
                break;
            };
            let r = self.concat()?;
            l = Expr::Bin(op, Box::new(l), Box::new(r));
        }
        self.depth -= 1;
        Ok(l)
    }

    fn concat(&mut self) -> Result<Expr, u16> {
        let mut l = self.add()?;
        loop {
            self.ws();
            if !self.eat("&") {
                return Ok(l);
            }
            let r = self.add()?;
            l = Expr::Bin(Op::Concat, Box::new(l), Box::new(r));
        }
    }

    fn add(&mut self) -> Result<Expr, u16> {
        let mut l = self.mul()?;
        loop {
            self.ws();
            let op = if self.eat("+") {
                Op::Add
            } else if self.eat("-") {
                Op::Sub
            } else {
                return Ok(l);
            };
            let r = self.mul()?;
            l = Expr::Bin(op, Box::new(l), Box::new(r));
        }
    }

    fn mul(&mut self) -> Result<Expr, u16> {
        let mut l = self.pow()?;
        loop {
            self.ws();
            let op = if self.eat("*") {
                Op::Mul
            } else if self.eat("/") {
                Op::Div
            } else {
                return Ok(l);
            };
            let r = self.pow()?;
            l = Expr::Bin(op, Box::new(l), Box::new(r));
        }
    }

    fn pow(&mut self) -> Result<Expr, u16> {
        let mut l = self.unary()?;
        loop {
            self.ws();
            if !self.eat("^") {
                return Ok(l);
            }
            let r = self.unary()?;
            l = Expr::Bin(Op::Pow, Box::new(l), Box::new(r));
        }
    }

    fn unary(&mut self) -> Result<Expr, u16> {
        self.ws();
        if self.eat("-") {
            self.enter()?;
            let e = self.unary()?;
            self.depth -= 1;
            return Ok(Expr::Neg(Box::new(e)));
        }
        if self.eat("+") {
            self.enter()?;
            let e = self.unary()?;
            self.depth -= 1;
            return Ok(Expr::Plus(Box::new(e)));
        }
        let mut e = self.intersection()?;
        loop {
            self.ws();
            if !self.eat("~") {
                break;
            }
            e = Expr::Bin(Op::Union, Box::new(e), Box::new(self.intersection()?));
        }
        Ok(e)
    }

    fn intersection(&mut self) -> Result<Expr, u16> {
        let mut e = self.reference_term()?;
        loop {
            self.ws();
            if !self.eat("!") {
                break;
            }
            e = Expr::Bin(Op::Intersect, Box::new(e), Box::new(self.reference_term()?));
        }
        Ok(e)
    }

    fn reference_term(&mut self) -> Result<Expr, u16> {
        let mut e = self.primary()?;
        loop {
            self.ws();
            if self.eat(":") {
                let rhs = self.primary()?;
                e = match (whole_column(&e), whole_column(&rhs)) {
                    (Some(a), Some(b)) => Expr::Range(
                        CRef { sheet: SAME_SHEET, col: a, row: 0, flags: ABS_ROW },
                        CRef { sheet: SAME_SHEET, col: b, row: MAX_ROW - 1, flags: ABS_ROW },
                    ),
                    _ => Expr::RangeOp(Box::new(e), Box::new(rhs)),
                };
            } else if self.eat("%") {
                e = Expr::Percent(Box::new(e));
            } else {
                return Ok(e);
            }
        }
    }

    fn primary(&mut self) -> Result<Expr, u16> {
        self.ws();
        let c = self.peek().ok_or(err::VARIABLE_EXPECTED)?;
        match c {
            b'(' => {
                self.pos += 1;
                let e = self.expr()?;
                self.ws();
                if !self.eat(")") {
                    return Err(err::PAIR_EXPECTED);
                }
                Ok(Expr::Paren(Box::new(e)))
            }
            b'"' => self.string(),
            b'0'..=b'9' => self.number(),
            b'.' if matches!(self.b.get(self.pos + 1), Some(b'0'..=b'9')) => self.number(),
            b'[' if self.odf => {
                let start = self.pos + 1;
                let mut i = start;
                let mut quoted = false;
                while i < self.b.len() && (quoted || self.b[i] != b']') {
                    if self.b[i] == b'\'' {
                        quoted = !quoted;
                    }
                    i += 1;
                }
                if i >= self.b.len() {
                    return Err(err::PAIR_EXPECTED);
                }
                self.pos = i + 1;
                Ok(self.odf_address(&self.src[start..i]))
            }
            b'{' => {
                let start = self.pos;
                let mut depth = 0;
                let mut quoted = false;
                while let Some(c) = self.peek() {
                    self.pos += 1;
                    match c {
                        b'"' => quoted = !quoted,
                        b'{' if !quoted => depth += 1,
                        b'}' if !quoted => {
                            depth -= 1;
                            if depth == 0 {
                                let raw = &self.src[start..self.pos];
                                return Ok(if constant_array(raw).is_some() {
                                    Expr::Array(raw.into())
                                } else {
                                    Expr::Unsupported(raw.into())
                                });
                            }
                        }
                        _ => {}
                    }
                }
                Err(err::PAIR_EXPECTED)
            }
            b'#' => {
                // `#REF!9`: a reference whose column no longer exists.
                if let Some((col, row, flags, end)) = self.cell_here(self.pos) {
                    self.pos = end;
                    return self.range_tail(CRef { sheet: SAME_SHEET, col, row, flags });
                }
                let rest = self.src[self.pos..].to_ascii_uppercase();
                for (lit, code) in [
                    ("#N/A", err::NA),
                    ("#REF!", err::NO_REF),
                    ("#VALUE!", err::NO_VALUE),
                    ("#DIV/0!", err::DIV_ZERO),
                    ("#NAME?", err::NO_NAME),
                    ("#NUM!", err::ILLEGAL_FP),
                    ("#NULL!", err::NO_CODE),
                ] {
                    if rest.starts_with(lit) {
                        self.pos += lit.len();
                        return Ok(Expr::Err(code));
                    }
                }
                Err(err::ILLEGAL_CHAR)
            }
            b')' | b';' | b',' | b'*' | b'/' | b'^' | b'&' | b'=' | b'<' | b'>' | b'%' => {
                Err(err::VARIABLE_EXPECTED)
            }
            c if c == b'\'' || is_ident(c) => self.word(),
            _ => Err(err::ILLEGAL_CHAR),
        }
    }

    fn string(&mut self) -> Result<Expr, u16> {
        self.pos += 1;
        let mut out = String::new();
        let mut start = self.pos;
        loop {
            match self.peek() {
                None => return Err(err::PAIR_EXPECTED),
                Some(b'"') => {
                    out.push_str(&self.src[start..self.pos]);
                    self.pos += 1;
                    if self.peek() == Some(b'"') {
                        out.push('"');
                        self.pos += 1;
                        start = self.pos;
                    } else {
                        return Ok(Expr::Str(out.into()));
                    }
                }
                Some(_) => self.pos += 1,
            }
        }
    }

    fn number(&mut self) -> Result<Expr, u16> {
        let start = self.pos;
        while matches!(self.peek(), Some(b'0'..=b'9')) {
            self.pos += 1;
        }
        if self.peek() == Some(b'.') {
            self.pos += 1;
            while matches!(self.peek(), Some(b'0'..=b'9')) {
                self.pos += 1;
            }
        }
        if matches!(self.peek(), Some(b'e' | b'E')) {
            let mut j = self.pos + 1;
            if matches!(self.b.get(j), Some(b'+' | b'-')) {
                j += 1;
            }
            if matches!(self.b.get(j), Some(b'0'..=b'9')) {
                while matches!(self.b.get(j), Some(b'0'..=b'9')) {
                    j += 1;
                }
                self.pos = j;
            }
        }
        self.src[start..self.pos]
            .parse::<f64>()
            .ok()
            .filter(|v| v.is_finite())
            .map(Expr::Num)
            .ok_or(err::ILLEGAL_FP)
    }

    fn quoted_name(&mut self) -> Result<String, u16> {
        self.pos += 1;
        let mut out = String::new();
        let mut start = self.pos;
        loop {
            match self.peek() {
                None => return Err(err::PAIR_EXPECTED),
                Some(b'\'') => {
                    out.push_str(&self.src[start..self.pos]);
                    self.pos += 1;
                    if self.peek() == Some(b'\'') {
                        out.push('\'');
                        self.pos += 1;
                        start = self.pos;
                    } else {
                        return Ok(out);
                    }
                }
                Some(_) => self.pos += 1,
            }
        }
    }

    // A cell reference at the current position, not followed by more identifier characters.
    fn cell_here(&self, at: usize) -> Option<(u32, u32, u8, usize)> {
        scan_cell(self.b, at).filter(|r| !matches!(self.b.get(r.3), Some(&c) if is_ident(c) || c == b'(' || c == b'.'))
    }

    fn sheet_ref(&mut self, name: &str, abs: bool) -> Result<Expr, u16> {
        // Caller has positioned us just after the '.'.
        let (col, row, flags, end) = self.cell_here(self.pos).ok_or(err::NO_REF)?;
        self.pos = end;
        match (self.sheets)(name) {
            Some(s) => {
                let r = CRef { sheet: s as i32, col, row, flags: flags | if abs { ABS_SHEET } else { 0 } };
                self.range_tail(r)
            }
            None => {
                // Consume a range tail so the whole reference becomes one error.
                let dummy = CRef { sheet: SAME_SHEET, col, row, flags };
                self.range_tail(dummy)?;
                Ok(Expr::Err(err::NO_REF))
            }
        }
    }

    fn range_tail(&mut self, first: CRef) -> Result<Expr, u16> {
        if self.peek() != Some(b':') {
            return Ok(Expr::Ref(first));
        }
        let save = self.pos;
        self.pos += 1;
        let second = match self.peek() {
            Some(c) if c == b'\'' || is_ident(c) => self.word(),
            _ => Err(err::NO_REF),
        };
        match second {
            Ok(Expr::Ref(mut second)) => {
                if second.sheet == SAME_SHEET {
                    second.sheet = first.sheet;
                }
                Ok(Expr::Range(first, second))
            }
            Ok(Expr::Err(e)) => Ok(Expr::Err(e)),
            _ => {
                // Not a plain cell: leave the ':' for the general range operator.
                self.pos = save;
                Ok(Expr::Ref(first))
            }
        }
    }

    fn word(&mut self) -> Result<Expr, u16> {
        let start = self.pos;
        let abs = self.peek() == Some(b'$') && self.b.get(self.pos + 1) == Some(&b'\'');
        if abs {
            self.pos += 1;
        }
        if self.peek() == Some(b'\'') {
            let name = self.quoted_name()?;
            if !self.eat(".") {
                return Err(err::NO_REF);
            }
            return self.sheet_ref(&name, abs);
        }
        while matches!(self.peek(), Some(c) if is_ident(c)) {
            self.pos += 1;
        }
        if self.peek() == Some(b'.') {
            if self.cell_here(self.pos + 1).is_some() {
                let word = &self.src[start..self.pos];
                let (name, abs) = match word.strip_prefix('$') {
                    Some(n) => (n, true),
                    None => (word, false),
                };
                self.pos += 1;
                return self.sheet_ref(name, abs);
            }
            while matches!(self.peek(), Some(c) if is_ident(c) || c == b'.') {
                self.pos += 1;
            }
        }
        let word = &self.src[start..self.pos];
        let after = self.pos;
        self.ws();
        if self.peek() == Some(b'(') {
            self.pos += 1;
            let args = self.args()?;
            let upper = word.to_ascii_uppercase();
            let function = if self.odf && upper == "ISOWEEKNUM" {
                Some(F::WeekNum)
            } else if self.odf && upper == "CONVERT" {
                Some(F::ConvertAdd)
            } else if self.odf && upper == "DURATION" {
                Some(F::BondDuration)
            } else if self.odf && upper == "WEEKNUM" {
                Some(F::WeekNumAdd)
            } else {
                func_by_name(&upper)
            };
            return Ok(match function {
                Some(f) => Expr::Func(f, args),
                None => Expr::Unknown(upper.into(), args),
            });
        }
        self.pos = after;
        if let Some((col, row, flags)) = parse_cell(word) {
            return self.range_tail(CRef { sheet: SAME_SHEET, col, row, flags });
        }
        if word.eq_ignore_ascii_case("TRUE") {
            return Ok(Expr::Func(F::True, Vec::new()));
        }
        if word.eq_ignore_ascii_case("FALSE") {
            return Ok(Expr::Func(F::False, Vec::new()));
        }
        Ok(Expr::Name(word.into()))
    }

    fn args(&mut self) -> Result<Vec<Expr>, u16> {
        let mut args = Vec::new();
        self.ws();
        if self.eat(")") {
            return Ok(args);
        }
        loop {
            self.ws();
            let c = self.peek().ok_or(err::PAIR_EXPECTED)?;
            let is_sep = c == b';' || (c == b',' && !self.odf);
            if is_sep || c == b')' {
                args.push(Expr::Missing);
            } else {
                args.push(self.expr()?);
            }
            if args.len() > 255 {
                return Err(err::ILLEGAL_PARAMETER);
            }
            self.ws();
            match self.peek() {
                Some(b';') => self.pos += 1,
                Some(b',') if !self.odf => self.pos += 1,
                Some(b')') => {
                    self.pos += 1;
                    return Ok(args);
                }
                // Two names in a row read as an unfinished call; anything else as a missing operator.
                Some(c) if matches!(args.last(), Some(Expr::Name(_))) && c != b'[' && is_ident(c) => {
                    return Err(err::PAIR_EXPECTED)
                }
                Some(_) => return Err(err::OPERATOR_EXPECTED),
                None => return Err(err::PAIR_EXPECTED),
            }
        }
    }

    // Body of an ODF bracket reference: `.A1`, `.A1:.B2`, `$Sheet1.A1`, `'My sheet'.A1:.B2`.
    fn odf_address(&self, inner: &str) -> Expr {
        let mut quoted = false;
        let mut split = None;
        for (i, c) in inner.bytes().enumerate() {
            match c {
                b'\'' => quoted = !quoted,
                b'#' if !quoted => return if inner[i..].starts_with("#REF!") {
                    Expr::Err(err::NO_REF)
                } else {
                    Expr::Unsupported(format!("[{}]", inner).into())
                },
                b':' if !quoted && split.is_none() => split = Some(i),
                _ => {}
            }
        }
        let part = |s: &str| -> Option<CRef> {
            let dot = s.rfind('.')?;
            let (sheet, cell) = (&s[..dot], &s[dot + 1..]);
            let (col, row, flags) = parse_cell(cell)?;
            if sheet.is_empty() {
                return Some(CRef { sheet: SAME_SHEET, col, row, flags });
            }
            let (sheet, abs) = match sheet.strip_prefix('$') {
                Some(n) => (n, ABS_SHEET),
                None => (sheet, 0),
            };
            let name = if sheet.len() >= 2 && sheet.starts_with('\'') && sheet.ends_with('\'') {
                sheet[1..sheet.len() - 1].replace("''", "'")
            } else {
                sheet.to_string()
            };
            let idx = (self.sheets)(&name)?;
            Some(CRef { sheet: idx as i32, col, row, flags: flags | abs })
        };
        match split {
            None => part(inner).map(Expr::Ref).unwrap_or(Expr::Err(err::NO_REF)),
            Some(i) => match (part(&inner[..i]), part(&inner[i + 1..])) {
                (Some(a), Some(mut b)) => {
                    if b.sheet == SAME_SHEET {
                        b.sheet = a.sheet;
                    }
                    Expr::Range(a, b)
                }
                _ => Expr::Err(err::NO_REF),
            },
        }
    }
}

pub(crate) fn sheet_prefix(name: &str, abs: bool, out: &mut String) {
    if abs {
        out.push('$');
    }
    let plain = !name.is_empty()
        && !name.as_bytes()[0].is_ascii_digit()
        && name.chars().all(|c| c.is_alphanumeric() || c == '_');
    if plain {
        out.push_str(name);
    } else {
        out.push('\'');
        out.push_str(&name.replace('\'', "''"));
        out.push('\'');
    }
}

fn print_cell(r: &CRef, out: &mut String) {
    if r.flags & ABS_COL != 0 {
        out.push('$');
    }
    if r.flags & BAD_COL != 0 {
        out.push_str("#REF!");
    } else {
        out.push_str(&col_name(r.col));
    }
    if r.flags & ABS_ROW != 0 {
        out.push('$');
    }
    if r.flags & BAD_ROW != 0 {
        out.push_str("#REF!");
    } else {
        out.push_str(&(r.row + 1).to_string());
    }
}

// A cell address as text, such as `$B$3`.
pub fn cell_text(r: &CRef) -> String {
    let mut out = String::new();
    print_cell(r, &mut out);
    out
}

fn print_ref(r: &CRef, odf: bool, with_sheet: bool, names: &dyn Fn(u16) -> String, out: &mut String) {
    if with_sheet && r.sheet >= 0 {
        sheet_prefix(&names(r.sheet as u16), r.flags & ABS_SHEET != 0, out);
        out.push('.');
    } else if odf {
        out.push('.');
    }
    print_cell(r, out);
}

pub(crate) fn op_str(op: Op) -> &'static str {
    match op {
        Op::Add => "+",
        Op::Sub => "-",
        Op::Mul => "*",
        Op::Div => "/",
        Op::Pow => "^",
        Op::Concat => "&",
        Op::Union => "~",
        Op::Intersect => "!",
        Op::Eq => "=",
        Op::Ne => "<>",
        Op::Lt => "<",
        Op::Gt => ">",
        Op::Le => "<=",
        Op::Ge => ">=",
    }
}

// Writes the formula body (without the leading '=') in display or ODF file grammar.
pub fn print(e: &Expr, odf: bool, names: &dyn Fn(u16) -> String, out: &mut String) {
    match e {
        Expr::Num(n) => out.push_str(&n.to_string()),
        Expr::Str(s) => {
            out.push('"');
            out.push_str(&s.replace('"', "\"\""));
            out.push('"');
        }
        Expr::Ref(r) => {
            if odf {
                out.push('[');
            }
            print_ref(r, odf, true, names, out);
            if odf {
                out.push(']');
            }
        }
        Expr::Range(a, b) => {
            if odf {
                out.push('[');
            }
            print_ref(a, odf, true, names, out);
            out.push(':');
            print_ref(b, odf, a.sheet != b.sheet, names, out);
            if odf {
                out.push(']');
            }
        }
        Expr::Name(n) => out.push_str(n),
        Expr::Neg(x) => {
            out.push('-');
            print(x, odf, names, out);
        }
        Expr::Plus(x) => {
            out.push('+');
            print(x, odf, names, out);
        }
        Expr::Percent(x) => {
            print(x, odf, names, out);
            out.push('%');
        }
        Expr::Paren(x) => {
            out.push('(');
            print(x, odf, names, out);
            out.push(')');
        }
        Expr::Bin(op, a, b) => {
            print(a, odf, names, out);
            out.push_str(op_str(*op));
            print(b, odf, names, out);
        }
        Expr::RangeOp(a, b) => {
            print(a, odf, names, out);
            out.push(':');
            print(b, odf, names, out);
        }
        Expr::Func(F::ChiDist, args) if odf => print_call("LEGACY.CHIDIST", args, odf, names, out),
        Expr::Func(F::ChiInv, args) if odf => print_call("LEGACY.CHIINV", args, odf, names, out),
        Expr::Func(F::FDist, args) if odf => print_call("LEGACY.FDIST", args, odf, names, out),
        Expr::Func(F::FInv, args) if odf => print_call("LEGACY.FINV", args, odf, names, out),
        Expr::Func(F::ChiTest, args) if odf => print_call("LEGACY.CHITEST", args, odf, names, out),
        Expr::Func(F::DaysInMonth, args) if odf => print_call("ORG.OPENOFFICE.DAYSINMONTH", args, odf, names, out),
        Expr::Func(F::DaysInYear, args) if odf => print_call("ORG.OPENOFFICE.DAYSINYEAR", args, odf, names, out),
        Expr::Func(F::IsLeapYear, args) if odf => print_call("ORG.OPENOFFICE.ISLEAPYEAR", args, odf, names, out),
        Expr::Func(F::WeeksInYear, args) if odf => print_call("ORG.OPENOFFICE.WEEKSINYEAR", args, odf, names, out),
        Expr::Func(F::Weeks, args) if odf => print_call("ORG.OPENOFFICE.WEEKS", args, odf, names, out),
        Expr::Func(F::Months, args) if odf => print_call("ORG.OPENOFFICE.MONTHS", args, odf, names, out),
        Expr::Func(F::Years, args) if odf => print_call("ORG.OPENOFFICE.YEARS", args, odf, names, out),
        Expr::Func(F::ErrorType, args) if odf => print_call("ORG.OPENOFFICE.ERRORTYPE", args, odf, names, out),
        Expr::Func(F::Rot13, args) if odf => print_call("ORG.OPENOFFICE.ROT13", args, odf, names, out),
        Expr::Func(F::Convert, args) if odf => print_call("ORG.OPENOFFICE.CONVERT", args, odf, names, out),
        Expr::Func(F::BahtText, args) if odf => print_call("COM.MICROSOFT.BAHTTEXT", args, odf, names, out),
        Expr::Func(F::Style, args) if odf => print_call("ORG.OPENOFFICE.STYLE", args, odf, names, out),
        Expr::Func(F::Current, args) if odf => print_call("ORG.OPENOFFICE.CURRENT", args, odf, names, out),
        Expr::Func(F::NormSDist, args) if odf => print_call("LEGACY.NORMSDIST", args, odf, names, out),
        Expr::Func(F::NormSInv, args) if odf => print_call("LEGACY.NORMSINV", args, odf, names, out),
        Expr::Func(F::Rri, args) if odf => print_call("ZGZ", args, odf, names, out),
        Expr::Func(F::ConvertAdd, args) if odf => print_call("CONVERT", args, odf, names, out),
        Expr::Func(F::Duration, args) if odf => print_call("PDURATION", args, odf, names, out),
        Expr::Func(F::BondDuration, args) if odf => print_call("DURATION", args, odf, names, out),
        Expr::Func(F::WeekNumAdd, args) if odf => print_call("WEEKNUM", args, odf, names, out),
        Expr::Func(F::WeekNum, args) if odf => print_call("ISOWEEKNUM", args, odf, names, out),
        Expr::Func(F::Table,args) if odf=>print_call("MULTIPLE.OPERATIONS",args,true,names,out),
        Expr::Func(f, args) => print_call(func_name(*f), args, odf, names, out),
        Expr::Unknown(n, args) => print_call(n, args, odf, names, out),
        Expr::Unsupported(raw) | Expr::Array(raw) => out.push_str(raw),
        Expr::Missing => {}
        Expr::Err(code) => out.push_str(&crate::value::err_string(*code)),
    }
}

fn print_call(name: &str, args: &[Expr], odf: bool, names: &dyn Fn(u16) -> String, out: &mut String) {
    out.push_str(name);
    out.push('(');
    for (i, a) in args.iter().enumerate() {
        if i > 0 {
            out.push(';');
        }
        print(a, odf, names, out);
    }
    out.push(')');
}
