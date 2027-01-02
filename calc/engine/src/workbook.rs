use crate::eval::{result_fmt, Ctx};
use crate::formula::{self, CRef, Expr, Moved, MAX_COL, MAX_ROW, SAME_SHEET};
use crate::value::{self, err, Fmt, Value};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::hash::{BuildHasherDefault, Hasher};
use std::rc::Rc;

// Positional Unicode width pairs. Do not apply compatibility normalisation
// to unrelated characters, which would also turn e.g. a circled number into a digit.
fn character_width(value: &str, full: bool) -> String {
    const KANA: [char; 63] = [
        '。','「','」','、','・','ヲ','ァ','ィ','ゥ','ェ','ォ','ャ','ュ','ョ','ッ','ー',
        'ア','イ','ウ','エ','オ','カ','キ','ク','ケ','コ','サ','シ','ス','セ','ソ',
        'タ','チ','ツ','テ','ト','ナ','ニ','ヌ','ネ','ノ','ハ','ヒ','フ','ヘ','ホ',
        'マ','ミ','ム','メ','モ','ヤ','ユ','ヨ','ラ','リ','ル','レ','ロ','ワ','ン','゛','゜',
    ];
    const SYMBOLS: [char;7] = ['¢','£','¬','¯','¦','¥','₩'];
    const BASES: &str = "ウカキクケコサシスセソタチツテトハヒフヘホワヰヱヲ";
    const VOICED: &str = "ヴガギグゲゴザジズゼゾダヂヅデドバビブベボヷヸヹヺ";
    const SEMI: &str = "パピプペポ";
    fn paired(ch:char, from:&str, to:&str)->Option<char> {
        to.chars().nth(from.chars().position(|c| c==ch)?)
    }
    let narrow = |ch| KANA.iter().position(|&v| v==ch)
        .and_then(|i| char::from_u32(0xff61+i as u32)).unwrap_or(ch);
    let mut chars = value.chars().peekable();
    let mut out = String::with_capacity(value.len());
    while let Some(ch) = chars.next() {
        let n = ch as u32;
        if full {
            let mapped = match ch {
                ' ' => '\u{3000}',
                // Calc leaves a plain hyphen unchanged on this conversion.
                '!'..='~' if ch!='-' => char::from_u32(n+0xfee0).unwrap_or(ch),
                '\u{ff61}'..='\u{ff9f}' => KANA[(n-0xff61) as usize],
                _ => SYMBOLS.iter().position(|&v|v==ch)
                    .and_then(|i|char::from_u32(0xffe0+i as u32)).unwrap_or(ch),
            };
            let combined = match chars.peek() {
                Some('ﾞ') => paired(mapped, BASES, VOICED),
                Some('ﾟ') => paired(mapped, "ハヒフヘホ", SEMI),
                _ => None,
            };
            if let Some(letter) = combined {
                chars.next();
                out.push(letter);
            } else {out.push(mapped);}
        } else {
            match ch {
                '\u{3000}' => out.push(' '),
                '\u{ff01}'..='\u{ff5e}' => out.push(char::from_u32(n-0xfee0).unwrap_or(ch)),
                '\u{ffe0}'..='\u{ffe6}' => out.push(SYMBOLS[(n-0xffe0) as usize]),
                '\u{3001}'..='\u{30ff}' => {
                    if let Some(letter) = paired(ch, VOICED, BASES) {
                        out.push(narrow(letter));
                        out.push('ﾞ');
                    } else if let Some(letter) = paired(ch, SEMI, "ハヒフヘホ") {
                        out.push(narrow(letter));
                        out.push('ﾟ');
                    } else {out.push(narrow(ch));}
                }
                _ => out.push(ch),
            }
        }
    }
    out
}

// Locale-independent word and sentence starts for plain cell text.
// Keep apostrophes within words and numbers inside alphanumeric tokens.
fn capitalized_text(value: &str, words: bool) -> String {
    let mut result = String::with_capacity(value.len());
    let mut start = true;
    let mut period = false;
    let mut in_word = false;
    let mut previous_lower = false;
    let mut preserve = false;
    let mut chars = value.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch.is_alphanumeric() {
            if preserve {
                result.push(ch);
            } else if start || (period && ch.is_uppercase()) {
                result.extend(ch.to_uppercase());
            } else {
                result.extend(ch.to_lowercase());
            }
            previous_lower = ch.is_lowercase();
            in_word = true;
            period = false;
            start = false;
        } else {
            result.push(ch);
            if matches!(ch, '\u{300}'..='\u{36f}') { continue; }
            // Retain a quoted leading token and lower-to-upper dotted
            // abbreviations. Do not promote a leading symbol to a letter.
            preserve = if words {
                start && matches!(ch, '"' | '“' | '(' | '[' | '=')
            } else {
                ch == '.' && previous_lower && chars.peek().is_some_and(|next| next.is_uppercase())
            };
            if words {
                let apostrophe = matches!(ch, '\'' | '’') && in_word
                    && chars.peek().is_some_and(|next| next.is_alphanumeric());
                start = !apostrophe;
            } else if matches!(ch, '!' | '?' | '\n' | '\r' | '。' | '！' | '？') {
                start = true;
            } else if ch == '.' {
                period = chars.peek().is_some_and(|next| next.is_whitespace());
            }
            if !words && start && !ch.is_whitespace() && !matches!(ch, '!' | '?' | '。' | '！' | '？') {
                start = false;
            }
            previous_lower = false;
            in_word = false;
        }
    }
    result
}

#[derive(Default)]
pub struct Fx(u64);

impl Hasher for Fx {
    fn finish(&self) -> u64 {
        self.0
    }
    fn write(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.write_u64(b as u64);
        }
    }
    fn write_u64(&mut self, i: u64) {
        self.0 = (self.0.rotate_left(5) ^ i).wrapping_mul(0x517c_c1b7_2722_0a95);
    }
}

pub type FxMap<K, V> = HashMap<K, V, BuildHasherDefault<Fx>>;

// Keys below this mark are original cells. Authored styles share the existing
// origin path so that copy, move, sort and structural undo carry them too.
const STYLE_KEY: u64 = 1 << 48;
pub const MAX_SHEETS: usize = 256;
pub(crate) const MAX_NATIVE_ARRAY_CELLS: usize = 4096;
const CLEAN: u8 = 0;
const DIRTY: u8 = 1;
const ON_STACK: u8 = 2;
const NO_FORMULA: u32 = u32::MAX;
const WIDE_BUCKETS: u64 = 20_000;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Area {
    pub sheet: u16,
    pub r1: u32,
    pub c1: u32,
    pub r2: u32,
    pub c2: u32,
}

impl Area {
    pub fn is_cell(&self) -> bool {
        self.r1 == self.r2 && self.c1 == self.c2
    }

    pub(crate) fn same_start(self, other: Area) -> bool {
        (self.sheet, self.r1, self.c1) == (other.sheet, other.r1, other.c1)
    }
    pub fn contains(&self, row: u32, col: u32) -> bool {
        row >= self.r1 && row <= self.r2 && col >= self.c1 && col <= self.c2
    }
}

#[derive(Clone)]
pub(crate) struct NativeArray {
    pub area: Area,
    pub evaluated: bool,
}

pub(crate) fn areas_overlap(a: Area, b: Area) -> bool {
    a.sheet == b.sheet && a.r1 <= b.r2 && b.r1 <= a.r2 && a.c1 <= b.c2 && b.c1 <= a.c2
}

#[derive(PartialEq, Eq, Hash)]
enum RangeListValue {
    Text(String),
    Number(u64),
}

impl RangeListValue {
    fn from(value: Value) -> Option<Self> {
        match value {
            Value::Text(text) => Some(Self::Text(text.to_lowercase())),
            Value::Num(number) if number.is_finite() => {
                Some(Self::Number(if number == 0.0 { 0 } else { number.to_bits() }))
            }
            _ => None,
        }
    }
}

#[derive(Clone, Debug)]
pub enum Cell {
    Num(f64, Fmt),
    Text(Rc<str>),
    Formula(u32),
}

#[derive(Clone, Default)]
pub struct Column {
    pub rows: Vec<u32>,
    pub cells: Vec<Cell>,
}

impl Column {
    fn find(&self, row: u32) -> Result<usize, usize> {
        match self.rows.last() {
            Some(&last) if last < row => Err(self.rows.len()),
            None => Err(0),
            _ => self.rows.binary_search(&row),
        }
    }
    pub fn get(&self, row: u32) -> Option<&Cell> {
        self.find(row).ok().map(|i| &self.cells[i])
    }
    fn set(&mut self, row: u32, cell: Cell) -> Option<Cell> {
        match self.find(row) {
            Ok(i) => Some(std::mem::replace(&mut self.cells[i], cell)),
            Err(i) => {
                self.rows.insert(i, row);
                self.cells.insert(i, cell);
                None
            }
        }
    }
    fn remove(&mut self, row: u32) -> Option<Cell> {
        let i = self.find(row).ok()?;
        self.rows.remove(i);
        Some(self.cells.remove(i))
    }
    pub fn slice(&self, r1: u32, r2: u32) -> (&[u32], &[Cell]) {
        let a = self.rows.partition_point(|&r| r < r1);
        let b = self.rows.partition_point(|&r| r <= r2);
        (&self.rows[a..b], &self.cells[a..b])
    }
}

#[derive(Clone)]
struct Listener {
    area: Area,
    formula: u32,
}

#[derive(Clone)]
pub(crate) struct Scenario {
    pub base: u16,
    pub ranges: Vec<Area>,
    pub active: bool,
    pub copy_back: bool,
    pub copy_styles: bool,
    pub copy_formulas: bool,
    pub comment: String,
}

/// Sheet-local overrides. Paper dimensions and margins use tenths of a millimetre.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PageSetup {
    pub paper: u32,
    pub landscape: bool,
    pub margins: [u32; 4],
    pub scale: u32,
    /// A zero page count and no axis bounds select percentage mode.
    pub fit_pages: u32,
    /// Width and height in pages. Zero leaves that axis unconstrained.
    pub fit_axes: [u32; 2],
    pub across: bool,
}

impl PageSetup {
    pub fn size(self) -> Option<(u32,u32)> {
        let (w,h) = *[(2100,2970),(2159,2794),(2159,3556)].get(self.paper as usize)?;
        Some(if self.landscape { (h,w) } else { (w,h) })
    }
}

#[derive(Clone)]
pub struct Sheet {
    // Original half-open row intervals, with true for filter-hidden rows.
    pub(crate) hidden: Vec<(u32, u32, bool)>,
    pub name: String,
    pub cols: Vec<Column>,
    pub(crate) original_protected: bool,
    pub(crate) protection_fixed: bool,
    pub protected: bool,
    pub tab_hidden: bool,
    pub(crate) excel_very_hidden: bool,
    pub(crate) page_bands: Option<[String;6]>,
    pub(crate) layout_edit: Option<PageSetup>,
    pub(crate) master_page: Option<String>,
    pub tab_color: Option<u32>,
    pub(crate) original_tab_color: Option<u32>,
    pub(crate) original_tab_hidden: bool,
    pub(crate) unlocked: Vec<Area>,
    active_inputs: Option<Vec<Area>>,
    pub(crate) scenario: Option<Scenario>,
    pub protection_key: Option<String>,
    pub(crate) frozen_rows: u32,
    pub(crate) frozen_columns: u32,
    pub(crate) original_bands:[Option<(u32,u32)>;2],
    pub(crate) title_containers:[bool;2],
    pub(crate) structured_columns:bool,
    pub(crate) compact_merges: bool,
    pub(crate) validity_spans: Vec<(Area, Rc<str>)>,
    pub(crate) saved_notes: FxMap<u64, Rc<SavedNote>>,
    pub(crate) imported_notes: Vec<Area>,
    pub(crate) imported_merges: Vec<Area>,
    listeners: Vec<Listener>,
    buckets: FxMap<u64, Vec<u32>>,
    wide: Vec<u32>,
}

// The original ranges survive unprotect, format changes and undo. The
// active projection is built only when turning protection on.
impl Sheet {
    pub(crate) fn input_areas(&self) -> &[Area] {
        self.active_inputs.as_deref().unwrap_or(&self.unlocked)
    }

    fn new(name: &str) -> Sheet {
        Sheet {
            name: name.to_string(),
            cols: Vec::new(),
            hidden: Vec::new(),
            original_protected: false,
            protection_fixed: false,
            protected: false,
            tab_hidden: false,
            excel_very_hidden: false,
            page_bands: None,
            layout_edit: None,
            master_page: None,
            tab_color: None,
            original_tab_color: None,
            original_tab_hidden: false,
            unlocked: Vec::new(),
            active_inputs: None,
            scenario: None,
            protection_key: None,
            frozen_rows: 0,
            frozen_columns: 0,
            original_bands:[None;2],
            title_containers:[false;2],
            structured_columns:false,
            compact_merges: false,
            validity_spans: Vec::new(),
            saved_notes: FxMap::default(),
            imported_notes: Vec::new(),
            imported_merges: Vec::new(),
            listeners: Vec::new(),
            buckets: FxMap::default(),
            wide: Vec::new(),
        }
    }
    pub fn get(&self, row: u32, col: u32) -> Option<&Cell> {
        self.cols.get(col as usize).and_then(|c| c.get(row))
    }
    // Number of rows and columns in use.
    pub fn extent(&self) -> (u32, u32) {
        let mut rows = 0;
        let mut cols = 0;
        for (i, c) in self.cols.iter().enumerate() {
            if let Some(&last) = c.rows.last() {
                rows = rows.max(last + 1);
                cols = i as u32 + 1;
            }
        }
        (rows, cols)
    }
}

#[derive(Clone)]
pub struct FCell {
    pub expr: Expr,
    pub value: Value,
    // Result stored in the file this formula was loaded from.
    pub cached: Option<Value>,
    // Text as typed, kept only when it did not compile.
    pub src: Option<Box<str>>,
    refs: Box<[Area]>,
    pub sheet: u16,
    pub row: u32,
    pub col: u32,
    pub fmt: Fmt,
    // Recalculated since the workbook was opened, so the stored result in the file is stale.
    pub touched: bool,
    // Error decided when the formula was compiled, such as an undefined name.
    fixed_error: u16,
    state: u8,
    circular: bool,
    live: bool,
}

pub enum Input {
    Empty,
    Num(f64, Fmt),
    Text(Rc<str>),
    Formula(Expr, Option<Box<str>>),
}

// Shared by transfers and history so an original note keeps its author,
// date and rich text even when it moves to a different sheet.
pub(crate) struct SavedNote {
    pub key: u64,
    pub text: String,
    pub xml: String,
}

#[derive(Clone)]
pub struct CommentEdit {
    pub text: String,
    pub(crate) preserve_metadata: bool,
    pub(crate) source: Option<Rc<SavedNote>>,
}

#[derive(Clone)]
pub(crate) struct ImportedFont {
    pub name: String,
    pub points: f64,
    pub bold: bool,
    pub italic: bool,
    pub underline:u8,
    pub strike:bool,
    pub foreground: Option<String>,
}

pub(crate) struct ImportedAppearance {
    pub unlocked:bool,
    pub borders:[Option<String>;4],
    pub precision:Option<(u8,bool,bool,Option<char>)>,
    pub font: Option<ImportedFont>,
    pub background: Option<String>,
    pub alignment: Option<ImportedAlignment>,
    pub format: Fmt,
}

#[derive(Default, PartialEq, Eq)]
pub(crate) struct ImportedAlignment {
    pub horizontal: Option<&'static str>,
    pub vertical: Option<&'static str>,
    pub wrap: Option<bool>,
    pub shrink: Option<bool>,
    pub rotation: Option<u16>,
}

pub(crate) struct ImportedNote {
    pub text: String,
    pub author: String,
}

// What a cell held before an edit, for undo.
#[derive(Clone)]
pub(crate) enum Snap {
    Empty,
    Value(Cell),
    Formula { expr: Expr, src: Option<Box<str>>, fmt: Fmt },
}

struct Change {
    sheet: u16,
    row: u32,
    col: u32,
    before: Snap,
    // The cell's entry in `style_from` before the edit (None: it had none).
    style: Option<Option<u64>>,
}

const MAX_UNDO_STEPS: usize = 200;
const MAX_UNDO_CELLS: usize = 1_000_000;

// Inserting or deleting whole rows or columns.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LineOp {
    pub sheet: u16,
    pub rows: bool,
    pub at: u32,
    pub n: u32,
    pub insert: bool,
}

/// A shift affects references whose perpendicular extent lies entirely
/// inside the moved strip. Wider rectangles retain their original address.
#[derive(Clone, Copy, Debug)]
pub(crate) struct RangeCut {
    pub after: usize,
    pub source: Area,
    pub target: Area,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct CellShift {
    pub op: LineOp,
    pub first: u32,
    pub last: u32,
}

impl CellShift {
    pub fn includes(self, a: Area) -> bool {
        let (start,end) = if self.op.rows {(a.c1,a.c2)} else {(a.r1,a.r2)};
        a.sheet == self.op.sheet && start >= self.first && end <= self.last
    }

    fn key(self, key: u64) -> Option<u64> {
        let cross = if self.op.rows { (key >> 20) & 0xfff } else { key & 0xf_ffff };
        if (self.first..=self.last).contains(&(cross as u32)) { self.op.key(key) } else { Some(key) }
    }

    pub fn map(self, mut a: Area) -> Option<Area> {
        if self.includes(a) {
            if self.op.rows { (a.r1,a.r2) = self.op.span(a.r1,a.r2)?; }
            else { (a.c1,a.c2) = self.op.span(a.c1,a.c2)?; }
        }
        Some(a)
    }
}

impl LineOp {
    fn inverse(self) -> LineOp {
        LineOp { insert: !self.insert, ..self }
    }

    fn max(&self) -> u32 {
        if self.rows {
            MAX_ROW
        } else {
            MAX_COL
        }
    }

    // Where a row or column ends up; None when it is deleted or pushed off the sheet.
    fn index(&self, v: u32) -> Option<u32> {
        if v < self.at {
            Some(v)
        } else if self.insert {
            v.checked_add(self.n).filter(|&x| x < self.max())
        } else if v >= self.at + self.n {
            Some(v - self.n)
        } else {
            None
        }
    }

    // Where a span of rows or columns ends up: it grows when lines are inserted inside it
    // and shrinks when some of it is deleted. None when all of it is deleted.
    pub fn span(&self, lo: u32, hi: u32) -> Option<(u32, u32)> {
        let last = self.max() - 1;
        if self.insert {
            return Some((self.index(lo)?, if hi == last { last } else { self.index(hi)? }));
        }
        let end = self.at + self.n;
        if lo >= self.at && hi < end {
            return None;
        }
        let lo2 = if lo >= self.at && lo < end { self.at } else { self.index(lo)? };
        let hi2 = if hi == last {
            last
        } else if hi >= self.at && hi < end {
            self.at - 1
        } else {
            self.index(hi)?
        };
        Some((lo2, hi2))
    }

    // What becomes of a reference held by a formula on sheet `home`.
    pub fn moved(&self, home: u16, a: &CRef, b: &CRef) -> Moved {
        let sheet = if a.sheet == SAME_SHEET { home as i32 } else { a.sheet };
        let bad = if self.rows { formula::BAD_ROW } else { formula::BAD_COL };
        if sheet != self.sheet as i32 || (a.flags | b.flags) & bad != 0 {
            return Moved::Same;
        }
        let get = |r: &CRef| if self.rows { r.row } else { r.col };
        let put = |r: &CRef, v: Option<u32>| {
            let mut out = *r;
            match v {
                Some(v) if self.rows => out.row = v,
                Some(v) => out.col = v,
                None => out.flags |= bad,
            }
            out
        };
        let (va, vb) = (get(a), get(b));
        let (x, y) = if a == b {
            let v = self.index(va);
            (put(a, v), put(b, v))
        } else {
            match self.span(va.min(vb), va.max(vb)) {
                Some((lo, hi)) if va <= vb => (put(a, Some(lo)), put(b, Some(hi))),
                Some((lo, hi)) => (put(a, Some(hi)), put(b, Some(lo))),
                None => (put(a, None), put(b, None)),
            }
        };
        if x == *a && y == *b {
            Moved::Same
        } else {
            Moved::To(x, y)
        }
    }

    // At row zero Calc uses the first existing row. At column zero
    // it has no source. A moved row-zero rule is now at index n.
    fn lends_rule(&self, key: u64, moved: bool) -> bool {
        if !self.insert || (key >> 32) as u16 != self.sheet { return false; }
        let index = if self.rows { key & 0xf_ffff } else { (key >> 20) & 0xfff };
        if self.at == 0 {
            self.rows && index == if moved { u64::from(self.n) } else { 0 }
        } else {
            index + 1 == u64::from(self.at)
        }
    }

    fn key(&self, key: u64) -> Option<u64> {
        let (s, r, c) = ((key >> 32) as u16, (key & 0xf_ffff) as u32, ((key >> 20) & 0xfff) as u32);
        if s != self.sheet {
            Some(key)
        } else if self.rows {
            self.index(r).map(|r| cell_key(s, r, c))
        } else {
            self.index(c).map(|c| cell_key(s, r, c))
        }
    }
}

#[derive(Clone, Copy)]
pub struct RowVisibility {
    pub sheet: u16,
    pub start: u32,
    pub end: u32,
    pub hidden: bool,
}

#[derive(Clone, Copy)]
pub(crate) struct RowOutline {
    pub sheet: u16,
    pub index: u32,
    pub start: u32,
    pub end: u32,
    pub level: usize,
    pub saved_collapsed: bool,
    pub collapsed: bool,
    pub authored: bool,
    pub removed: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum FilterOperator {
    Contains, TextEquals, TextNotEqual, TextLess, TextAtMost, TextGreater, TextAtLeast,
    Equal, NotEqual, Less, AtMost, Greater, AtLeast, Empty, NotEmpty,
}

impl FilterOperator {
    pub(crate) fn parse(operator: &str) -> Option<Self> {
        Some(match operator {
            "match" => Self::Contains,
            "text-not-equal" => Self::TextNotEqual,
            "text-less" => Self::TextLess,
            "text-at-most" => Self::TextAtMost,
            "text-greater" => Self::TextGreater,
            "text-at-least" => Self::TextAtLeast,
            "text-equal" => Self::TextEquals,
            "=" => Self::Equal,
            "!=" => Self::NotEqual,
            "<" => Self::Less,
            "<=" => Self::AtMost,
            ">" => Self::Greater,
            ">=" => Self::AtLeast,
            "empty" => Self::Empty,
            "!empty" => Self::NotEmpty,
            _ => return None,
        })
    }

    pub(crate) fn symbol(self) -> &'static str {
        match self {
            Self::Contains => "match",
            Self::TextNotEqual => "text-not-equal",
            Self::TextLess => "text-less",
            Self::TextAtMost => "text-at-most",
            Self::TextGreater => "text-greater",
            Self::TextAtLeast => "text-at-least",
            Self::TextEquals => "text-equal",
            Self::Equal => "=",
            Self::NotEqual => "!=",
            Self::Less => "<",
            Self::AtMost => "<=",
            Self::Greater => ">",
            Self::AtLeast => ">=",
            Self::Empty => "empty",
            Self::NotEmpty => "!empty",
        }
    }

    // ODS uses the same comparison symbol for numbers and text.
    // Keep the operand type explicit inside the workbook and on the UI wire.
    pub(crate) fn text_comparison(op: &str) -> Option<Self> {
        Some(match op {
            "=" => Self::TextEquals,
            "!=" => Self::TextNotEqual,
            "<" => Self::TextLess,
            "<=" => Self::TextAtMost,
            ">" => Self::TextGreater,
            ">=" => Self::TextAtLeast,
            _ => return None,
        })
    }

    pub(crate) fn ods_operator(self) -> &'static str {
        match self {
            Self::TextEquals => "=",
            Self::TextNotEqual => "!=",
            Self::TextLess => "<",
            Self::TextAtMost => "<=",
            Self::TextGreater => ">",
            Self::TextAtLeast => ">=",
            other => other.symbol(),
        }
    }

    pub(crate) fn requires_value(self) -> bool {
        !matches!(self, Self::Empty | Self::NotEmpty)
    }

    pub(crate) fn numeric(self) -> bool {
        matches!(self, Self::Equal | Self::NotEqual | Self::Less | Self::AtMost | Self::Greater | Self::AtLeast)
    }

    fn matches_number(self, value: Value, limit: f64) -> bool {
        let Value::Num(number) = value else { return self == Self::NotEqual; };
        match self {
            Self::Equal => number == limit,
            Self::NotEqual => number != limit,
            Self::Less => number < limit,
            Self::AtMost => number <= limit,
            Self::Greater => number > limit,
            Self::AtLeast => number >= limit,
            _ => false,
        }
    }
}

#[derive(Clone, PartialEq, Eq)]
pub(crate) enum FilterJoin {
    All,
    Any,
    Groups(Vec<usize>),
}

impl FilterJoin {
    pub(crate) fn symbol(&self) -> &'static str {
        match self {
            Self::All => "and",
            Self::Any => "or",
            Self::Groups(_) => "groups",
        }
    }

    pub(crate) fn from_group_sizes(sizes: Vec<usize>) -> Self {
        if sizes.len() == 1 {
            Self::All
        } else if sizes.iter().all(|&size| size == 1) {
            Self::Any
        } else {
            Self::Groups(sizes)
        }
    }

}

#[derive(Clone, PartialEq, Eq)]
pub(crate) struct FilterClause {
    pub field: Option<u32>,
    pub query: String,
    pub operator: FilterOperator,
    pub case_sensitive: bool,
}

impl FilterClause {
    pub(crate) fn has_criterion(&self) -> bool {
        !self.operator.requires_value() || !self.query.is_empty()
    }
}

#[derive(Clone)]
pub struct FilterCriteria {
    pub name: String,
    pub first_col: u32,
    pub last_col: u32,
    pub(crate) clauses: Vec<FilterClause>,
    pub(crate) join: FilterJoin,
}

impl FilterCriteria {
    pub fn query(&self) -> &str {
        &self.clauses[0].query
    }

    pub(crate) fn validate(first_col: u32, last_col: u32, clauses: &[FilterClause]) -> Result<(), String> {
        if first_col > last_col || last_col >= MAX_COL || clauses.is_empty() {
            return Err("Invalid filter criteria.".into());
        }
        for clause in clauses {
            if clause.operator.numeric() && (clause.field.is_none() || !clause.query.parse::<f64>().is_ok_and(f64::is_finite)) {
                return Err("Choose a column and enter a number for this filter.".into());
            }
            if !clause.operator.requires_value() && clause.field.is_none() {
                return Err("Choose a column to check for empty cells.".into());
            }
            if clause.field.is_some_and(|col| col < first_col || col > last_col) || clause.query.len() > 4096
                || (clauses.len() > 1 && (clause.field.is_none() || !clause.has_criterion()))
            {
                return Err("Choose a column and value for every filter condition.".into());
            }
        }
        Ok(())
    }
}

#[derive(Clone)]
pub(crate) struct FilterOutput {
    pub source: Area,
    pub destination: Area,
    pub original_destination: Option<Area>,
    pub criteria: FilterCriteria,
    pub skip_duplicates: bool,
    pub automatic: bool,
    pub modified: bool,
}

impl FilterOutput {
    fn needs_display_values(&self) -> bool {
        self.skip_duplicates || self.criteria.clauses.iter().any(|clause|
            clause.operator.requires_value() && !clause.operator.numeric())
    }

    fn follow_lines(&mut self, op: LineOp) -> Option<()> {
        if self.source.sheet == op.sheet {
            if op.rows {
                let header = op.index(self.source.r1)?;
                let (_, last) = op.span(self.source.r1, self.source.r2)?;
                if header >= last { return None; }
                (self.source.r1, self.source.r2) = (header, last);
            } else {
                self.modified = true;
                (self.source.c1, self.source.c2) = op.span(self.source.c1, self.source.c2)?;
                self.criteria.first_col = self.source.c1;
                self.criteria.last_col = self.source.c2;
                for clause in &mut self.criteria.clauses {
                    if let Some(column) = clause.field { clause.field = Some(op.index(column)?); }
                }
            }
        }
        let move_output = |mut area: Area| {
            if area.sheet != op.sheet { return Some(area); }
            if op.rows {
                let first = op.index(area.r1)?;
                let (_, last) = op.span(area.r1, area.r2)?;
                (area.r1, area.r2) = (first, last);
            } else {
                let first = op.index(area.c1)?;
                let (_, last) = op.span(area.c1, area.c2)?;
                (area.c1, area.c2) = (first, last);
            }
            Some(area)
        };
        self.destination = move_output(self.destination)?;
        self.original_destination = self.original_destination.and_then(move_output);
        Some(())
    }
}

#[derive(Clone, PartialEq, Eq)]
pub(crate) enum ImportedFilter {
    Named(String),
    Anonymous(usize),
}

#[derive(Clone)]
pub struct GridFilter {
    pub buttons: bool,
    pub start: u32,
    pub matches: Vec<bool>,
    pub active: bool,
    pub criteria: Option<FilterCriteria>,
    pub original_rows: Option<(u32, u32)>,
    pub(crate) imported: Option<ImportedFilter>,
    pub(crate) detached: Option<ImportedFilter>,
    pub(crate) modified: bool,
}

impl GridFilter {
    pub fn at(&self, row: u32) -> Option<bool> {
        row.checked_sub(self.start)
            .and_then(|index| self.matches.get(index as usize)).copied()
            .or_else(|| self.original_rows.filter(|&(start, end)| start <= row && row < end).map(|_| true))
    }

    fn clear(&mut self) {
        self.modified = true;
        self.active = false;
        self.matches.fill(true);
    }

    fn edit_lines(&mut self, op: LineOp) {
        self.modified = true;
        if op.rows {
            self.original_rows = self.original_rows.and_then(|(start, end)| op.span(start, end - 1))
                .map(|(start, end)| (start, end + 1));
        }
        if self.matches.is_empty() {
            return;
        }
        if !op.rows {
            if let Some(criteria) = &mut self.criteria {
                let columns = op.span(criteria.first_col, criteria.last_col);
                if let Some((first, last)) = columns {
                    let moved: Option<Vec<_>> = criteria.clauses.iter().map(|clause| match clause.field {
                        Some(col) => op.index(col).map(Some),
                        None => Some(None),
                    }).collect();
                    if let Some(fields) = moved {
                        (criteria.first_col, criteria.last_col) = (first, last);
                        for (clause, field) in criteria.clauses.iter_mut().zip(fields) {
                            clause.field = field;
                        }
                    } else {
                        self.clear();
                    }
                } else {
                    self.clear();
                }
            }
            return;
        }
        let old_start = self.start;
        let Some((lo, hi)) = op.span(old_start, old_start + self.matches.len() as u32 - 1) else {
            self.matches.clear();
            self.active = false;
            return;
        };
        if self.criteria.is_some() {
            match old_start.checked_sub(1).and_then(|header| op.index(header)) {
                Some(row) => self.start = row + 1,
                None => {
                    self.start = lo;
                    self.clear();
                }
            }
        } else {
            self.start = lo;
        }
        if hi < self.start {
            self.matches.clear();
            self.active = false;
            return;
        }
        let previous = std::mem::replace(&mut self.matches, vec![true; (hi - self.start + 1) as usize]);
        for (offset, visible) in previous.into_iter().enumerate() {
            if let Some(row) = op.index(old_start + offset as u32).filter(|r| *r >= self.start && *r <= hi) {
                self.matches[(row - self.start) as usize] = visible;
            }
        }
    }
}

#[derive(Clone, Copy, Hash, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum ValidationAlert {
    Stop,
    Warning,
    Information,
    Disabled,
}

#[derive(Clone, Copy)]
pub(crate) enum NumericValidationComparison {
    Between, Outside, Equal, Different, Less, AtMost, Greater, AtLeast,
}

pub(crate) type PageBreaks=BTreeMap<(u16,bool,u32),bool>;
pub(crate) type PrintBands=BTreeMap<(u16,bool),Option<(u32,u32)>>;

impl NumericValidationComparison {
    pub(crate) fn from_index(index: u32) -> Option<Self> {
        Some(match index {
            0 => Self::Between,
            1 => Self::Outside,
            2 => Self::Equal,
            3 => Self::Different,
            4 => Self::Less,
            5 => Self::AtMost,
            6 => Self::Greater,
            7 => Self::AtLeast,
            _ => return None,
        })
    }

    fn accepts(self, value: f64, first: f64, second: Option<f64>) -> bool {
        match self {
            Self::Between => second.is_some_and(|last| first <= value && value <= last),
            Self::Outside => second.is_some_and(|last| value < first || value > last),
            Self::Equal => value == first,
            Self::Different => value != first,
            Self::Less => value < first,
            Self::AtMost => value <= first,
            Self::Greater => value > first,
            Self::AtLeast => value >= first,
        }
    }
}

impl ValidationAlert {
    pub(crate) fn from_index(index: u32) -> Option<Self> {
        Some(match index {
            0 => Self::Stop,
            1 => Self::Warning,
            2 => Self::Information,
            3 => Self::Disabled,
            _ => return None,
        })
    }

    pub(crate) fn symbol(self) -> &'static str {
        match self {
            Self::Stop => "stop",
            Self::Warning => "warning",
            Self::Information => "information",
            Self::Disabled => "none",
        }
    }
}

#[derive(Clone, Hash, PartialEq, Eq, PartialOrd, Ord)]
pub struct ValidationRule {
    // A relocated imported rule keeps its original definition (including
    // attributes and messages not editable by this build).
    pub(crate) original_name: Option<Rc<str>>,
    pub condition: String,
    pub(crate) alert: ValidationAlert,
    pub(crate) title: String,
    pub(crate) message: String,
    pub(crate) base: Option<(u16, u32, u32)>,
    pub(crate) allow_empty: bool,
    pub(crate) show_help: bool,
    pub(crate) help_title: String,
    pub(crate) help_text: String,
    pub(crate) list_display: ValidationListDisplay,
}

impl ValidationRule {
    pub(crate) fn reference(original_name: Option<Rc<str>>) -> Self {
        Self {
            original_name, condition: String::new(), alert: ValidationAlert::Stop,
            title: String::new(), message: String::new(), base: None, allow_empty: true,
            show_help: false, help_title: String::new(), help_text: String::new(),
            list_display: ValidationListDisplay::Unsorted,
        }
    }

    /// Parse quoted list members only. An unquoted operand may be a name,
    /// reference or formula and must never be accepted as a literal label.
    pub(crate) fn fixed_choices(&self)->Option<String> {
        let body=self.condition.trim().strip_prefix("cell-content-is-in-list(")?.strip_suffix(')')?;
        let mut chars=body.chars().peekable();
        let mut choices=String::new();
        let mut count=0;
        loop {
            while chars.peek().is_some_and(|c|c.is_whitespace()) {chars.next();}
            if chars.next()?!='"' || count>=4096 {return None;}
            if count!=0 {choices.push('\0');}
            count+=1;
            loop {
                match chars.next()? {
                    '"' if chars.peek()==Some(&'"')=>{chars.next();choices.push('"');}
                    '"'=>break,
                    '\0'=>return None,
                    ch=>choices.push(ch),
                }
            }
            while chars.peek().is_some_and(|c|c.is_whitespace()) {chars.next();}
            match chars.next() {
                None=>return Some(choices),
                Some(';')|Some(',')=>{},
                _=>return None,
            }
        }
    }

    /// Only accept unambiguous constant limits here. Other rules must be
    /// evaluated with their own base cell and potentially a proposed workbook.
    fn fixed_numeric(&self)->Option<(bool,NumericValidationComparison,&str,&str)> {
        let (kind,test)=self.condition.trim().split_once(" and ")?;
        let whole=match kind.trim() {
            "cell-content-is-whole-number()"=>true,
            "cell-content-is-decimal-number()"=>false,
            _=>return None,
        };
        let (op,first,last)=Self::fixed_comparison(test)?;
        Some((whole,op,first,last))
    }

    fn check_text_length(&self,text:&str)->Option<Result<(),String>> {
        let suffix=self.condition.trim().strip_prefix("cell-content-text-length")?;
        let test=format!("cell-content{suffix}");
        let (op,first,last)=Self::fixed_comparison(&test)?;
        let first=first.parse::<u16>().ok()?;
        let last=if last.is_empty() {None} else {Some(last.parse::<u16>().ok()? as f64)};
        // OpenOffice and the single-cell UI count UTF-16 units, including spaces.
        let valid=if text.is_empty() {self.allow_empty} else {
            op.accepts(text.encode_utf16().count() as f64,first as f64,last)
        };
        Some(if valid {Ok(())} else {Err("Enter text of an allowed length.".into())})
    }

    pub(crate) fn fixed_comparison(test:&str)->Option<(NumericValidationComparison,&str,&str)> {
        let (op,first,last)=Self::comparison_parts(test)?;
        let number=|s:&str|s.parse::<f64>().is_ok_and(f64::is_finite);
        (number(first) && (last.is_empty() || number(last))).then_some((op,first,last))
    }

    // Only a separator outside a function call, string, reference or array
    // separates two limits. Preserve the operand spelling for the compiler.
    pub(crate) fn comparison_parts(test:&str)->Option<(NumericValidationComparison,&str,&str)> {
        use NumericValidationComparison::*;
        let test=test.trim();
        for (name,op) in [("cell-content-is-between(",Between),("cell-content-is-not-between(",Outside)] {
            if let Some(args)=test.strip_prefix(name).and_then(|s|s.strip_suffix(')')) {
                let mut quote=None;
                let mut depth=0usize;
                let mut split=None;
                for (i,c) in args.char_indices() {
                    if let Some(end)=quote {
                        if c==end {quote=None;}
                        continue;
                    }
                    match c {
                        '"'|'\'' => quote=Some(c),
                        '('|'['|'{' => depth+=1,
                        ')'|']'|'}' => depth=depth.checked_sub(1)?,
                        ';'|',' if depth==0 => {
                            if split.is_some() {return None;}
                            split=Some(i);
                        }
                        _=>{}
                    }
                }
                if depth!=0 || quote.is_some() {return None;}
                let i=split?;
                let (first,last)=(args[..i].trim(),args[i+1..].trim());
                return (!first.is_empty() && !last.is_empty()).then_some((op,first,last));
            }
        }
        let cmp=test.strip_prefix("cell-content()")?.trim_start();
        for (token,op) in [("<=",AtMost),(">=",AtLeast),("!=",Different),("<>",Different),
                           ("=",Equal),("<",Less),(">",Greater)] {
            if let Some(first)=cmp.strip_prefix(token) {
                let first=first.trim();
                return (!first.is_empty()).then_some((op,first,""));
            }
        }
        None
    }

    pub(crate) fn is_default(&self) -> bool {
        self.alert == ValidationAlert::Stop && self.title.is_empty() && self.message.is_empty()
            && !self.show_help && self.help_title.is_empty() && self.help_text.is_empty()
            && self.base.is_none() && self.allow_empty && self.list_display == ValidationListDisplay::Unsorted
    }
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum ValidationListDisplay {
    Unsorted,
    Sorted,
    Hidden,
}

impl ValidationListDisplay {
    pub(crate) fn symbol(self) -> &'static str {
        match self {
            Self::Unsorted => "unsorted",
            Self::Sorted => "sorted-ascending",
            Self::Hidden => "no",
        }
    }
}

#[derive(Clone)]
pub(crate) struct PivotPageEdit {
    pub field: Option<u64>,
    pub selected: Option<Rc<str>>,
}

#[derive(Clone)]
pub(crate) struct CreatedPivot {
    pub source: Area,
    pub headings: [Rc<str>; 3],
    pub totals: PivotGrandTotals,
}

#[derive(Clone, Copy)]
pub(crate) struct PivotGrandTotals {
    pub bottom: bool,
    pub right: bool,
}

#[derive(Clone, Copy)]
pub(crate) struct PivotLimit {
    pub highest: bool,
    pub count: u32,
    pub measure: u64,
}
pub(crate) type PivotMemberEdits = Vec<(u64, Vec<(String, &'static str)>, Option<PivotLimit>)>;

// Row and column axes, then the ordered list of calculations at each level.
pub(crate) type PivotSubtotals = [Vec<Vec<&'static str>>; 2];

#[derive(Clone)]
pub(crate) struct PivotEdit {
    pub area: Area,
    pub method: Option<u32>,
    pub fields: Option<[u64; 3]>,
    pub page: Option<PivotPageEdit>,
    pub page_fields: Option<Vec<PivotPageEdit>>,
    pub show_filter: Option<bool>,
    pub preserve_axis_fields: bool,
    pub secondary_fields: Option<[Option<u64>; 2]>,
    pub measures: Option<(bool,Vec<(u64,u32)>)>,
    // An empty clause set removes a saved filter. None preserves the input.
    pub source_override: Option<Area>,
    pub source_filter: Option<(u16, FilterCriteria)>,
    pub member_edits: PivotMemberEdits,
    pub axis_fields: Option<[Vec<u64>; 2]>,
    pub measure_subtotals: Option<PivotSubtotals>,
    // Column offset followed by the signed one-based measure index per
    // category. The first two slots on each axis preserve legacy layouts.
    pub measure_sorts: Option<(usize, Vec<i8>)>,
    pub measure_bases: Vec<Option<u64>>,
    pub measure_members: Vec<(&'static str,String)>,
    pub measure_views: Vec<&'static str>,
    pub measure_position: Option<u16>,
    pub totals: Option<PivotGrandTotals>,
    pub created: Option<CreatedPivot>,
}

#[derive(Clone)]
pub(crate) struct SubtotalRule {
    pub group: u32,
    pub columns: Vec<(u32, u8)>,
}

#[derive(Clone)]
pub(crate) struct SubtotalSettings {
    pub database_area: Area,
    pub result_area: Area,
    pub detail_groups: Vec<(u32, u32)>,
    pub outline_ids: Option<std::ops::Range<u32>>,
    pub rules: Vec<SubtotalRule>,
    pub ascending: bool,
    pub case_sensitive: bool,
}

impl SubtotalSettings {
    fn follow_lines(&mut self, op: LineOp) -> Option<()> {
        if self.result_area.sheet != op.sheet {
            return Some(());
        }
        if op.rows {
            for area in [&mut self.database_area, &mut self.result_area] {
                (area.r1, area.r2) = op.span(area.r1, area.r2)?;
            }
            self.detail_groups.retain_mut(|(start, end)| {
                let Some((first, last)) = op.span(*start, *end - 1) else { return false };
                (*start, *end) = (first, last + 1);
                true
            });
        } else {
            for area in [&mut self.database_area, &mut self.result_area] {
                (area.c1, area.c2) = op.span(area.c1, area.c2)?;
            }
            for rule in &mut self.rules {
                rule.group = op.index(rule.group)?;
                rule.columns.retain_mut(|(col, _)| {
                    let Some(new_col) = op.index(*col) else { return false };
                    *col = new_col;
                    true
                });
            }
        }
        (self.rules.iter().all(|rule| !rule.columns.is_empty()) && self.result_area.r1 < self.result_area.r2).then_some(())
    }
}

// One undoable step.
enum Step {
    PageBreak { key:(u16,bool,u32), before:Option<bool> },
    PrintTitles(PrintBands),
    Calculation(Option<IterationSettings>, MatchOptions, bool),
    Description(Box<DocumentDescription>,bool),
    CalculationProfile(bool),
    DisplayOptions(Option<(bool, bool)>, Option<u32>, bool),
    ScenarioPositions {
        op: LineOp,
        ranges: Vec<(u16,Vec<Area>)>,
        removed: Vec<(usize,u32,u32,Cell)>,
    },
    PageBands { sheet:u16, bands:Box<Option<[String;6]>> },
    PageSetup { sheet: u16, layout: Option<PageSetup> },
    TabColor { sheet: u16, color: Option<u32> },
    TabVisibility { sheet: u16, hidden: bool },
    AppendedSheets { first: usize, removed: Vec<Sheet> },
    Capture(Option<Box<Sheet>>),
    Cells(Vec<Change>),
    Group(Vec<Step>),
    SubtotalSettings(Vec<SubtotalSettings>),
    Outline { sheet: u16, index: u32, collapsed: bool },
    OutlineGroups { groups: Vec<RowOutline>, visibility: Option<Vec<RowVisibility>> },
    ArrayCells { changes: Vec<Change>, before: Vec<NativeArray> },
    ColumnGroups(Vec<RowOutline>),
    Visibility(Vec<RowVisibility>),
    Filter { sheet: u16, before: Option<GridFilter> },
    FilterOutput { changes: Vec<Change>, before: Vec<FilterOutput> },
    Picture { key:u64, previous:Option<Picture> },
    PageShape { id:u32, before:Option<PageShape> },
    ShapePosition { key:(u16,String), before:Option<[u32;4]> },
    Raster { path:String, previous:Option<Rc<[u8]>> },
    PictureTone { path:String, previous:Option<[i32;8]> },
    PictureCrop { path:String, previous:Option<[u32;4]> },
    Frame { key: (u16,String), before: Option<[u32;4]> },
    Review { decisions: Vec<(usize, Option<bool>)>, changes: Vec<Change> },
    ChangeComment { index: usize, before: Option<String> },
    RecordLink { parent: Option<usize>, prior: Option<usize>, removed: Option<Box<TrackedEdit>> },
    Scenario { flags: Vec<(u16,bool)>, changes: Vec<Change> },
    SheetProtection(u16, bool, Option<Vec<Area>>),
    StructureProtection(bool),
    RenameSheet { sheet: u16, name: String },
    ShiftNames(Vec<(String,Area,bool)>),
    HeadingNames { names:Vec<(String,Area,bool)>, remove:bool },
    DatabaseRange { key:String, previous:Option<LocalDatabase> },
    RangeName { name: String, previous: Option<Area>, changed: bool },
    StyleDefinition { name: String, before: Option<String> },
    Formats(Vec<(u64, Option<Option<u64>>)>),
    Validation(Vec<(u64, Option<Rc<ValidationRule>>)>),
    Comment { key: u64, before: Option<CommentEdit> },
    RangeCut(RangeCut),
    ShiftObjects { change:CellShift, charts:FxMap<String,ChartChanges>, pictures:BTreeMap<u64,Picture>,
        comments:Option<FxMap<u64,CommentEdit>> },
    Chart { part: String, before: Option<ChartChanges> },
    DetachPivot { key: String, old: Option<Box<PivotEdit>> },
    PivotName { key: String, before: Option<String> },
    Pivot { name: String, before: Option<PivotEdit>, cells: Vec<Change> },
    Merge { redo: Option<(Area, bool)> },
    PrintArea { sheet: u16, before: Option<Option<Area>>, extra: Vec<Area> },
    Panes { sheet: u16, before: Option<(u32, u32)> },
    ColumnVisibility(Vec<((u16,u32),Option<bool>)>),
    Width { key: (u16, u32), before: Option<u32> },
    Dimensions { rows:bool, sheet:u16, previous:Vec<(u32,Option<u32>)> },
    Height { key: (u16, u32), before: Option<u32> },
    // Rows or columns inserted or deleted. To reverse: do the opposite, put back what it
    // destroyed or rewrote (`restore`), and restore the record of edited cells.
    Lines { op: LineOp, arrays: Vec<NativeArray>, restore: Vec<Change>, edited: FxMap<u64, ()>, styles: FxMap<u64, Option<u64>>, comments: FxMap<u64, CommentEdit>, widths: FxMap<(u16, u32), u32>, column_visibility: FxMap<(u16,u32),bool>, validations: FxMap<u64, Rc<ValidationRule>>, visibility: Vec<RowVisibility>, filters: FxMap<u16, GridFilter>, heights: FxMap<(u16, u32), u32>, pivots: FxMap<String, PivotEdit>, charts: FxMap<String, ChartChanges>, subtotals: Vec<SubtotalSettings>, outlines: Vec<RowOutline>, outputs: Vec<FilterOutput>, pictures:BTreeMap<u64,Picture>, merge_edits: Vec<(Area, bool)>, print_areas: BTreeMap<u16, Option<Area>>, extra_print_areas: BTreeMap<u16,Vec<Area>>, column_groups:Vec<RowOutline>, print_titles:PrintBands, page_breaks:PageBreaks },
}

// Most source cells have only one dependent. Store that ID inline instead of
// allocating a separate vector for every cell in a long calculation chain.
#[derive(Clone)]
enum Dependents {
    One(u32),
    Many(Vec<u32>),
}

impl Dependents {
    fn add(&mut self, id: u32) {
        match self {
            Self::One(first) => *self = Self::Many(vec![*first, id]),
            Self::Many(ids) => ids.push(id),
        }
    }

    fn ids(&self) -> &[u32] {
        match self {
            Self::One(id) => std::slice::from_ref(id),
            Self::Many(ids) => ids,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct IterationSettings {
    pub steps: u32,
    pub tolerance: f64,
}

type MatrixResults = FxMap<u64, Result<Vec<Vec<Value>>, u16>>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MatchOptions {
    pub case_sensitive: bool,
    pub whole_cell: bool,
    pub pattern: CriteriaPattern,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CriteriaPattern {
    Literal,
    RegularExpression,
    Wildcard,
}

#[derive(Clone, Copy)]
pub(crate) enum ChartKind {
    Column,
    Line,
    HorizontalBar,
    Area { stacked: bool },
    Pie,
    Scatter,
    Radar,
    Candlestick,
}

#[derive(Clone, Copy)]
pub(crate) struct ChartScale {
    pub minimum: Option<f64>,
    pub maximum: Option<f64>,
    pub interval: Option<f64>,
    pub reversed: Option<bool>,
    pub logarithmic: Option<bool>,
}

#[derive(Clone, Copy)]
pub(crate) struct ChartSeriesRange {
    pub label: Area,
    pub values: Area,
}

#[derive(Clone)]
pub(crate) struct ChartSeries {
    pub original: Option<u32>,
    pub label: Option<Area>,
    pub values: Area,
}

#[derive(Clone)]
pub(crate) struct ChartSeriesLayout {
    pub categories: Area,
    pub series: Vec<ChartSeries>,
}

impl ChartSeriesLayout {
    pub fn ranges(&self) -> impl Iterator<Item = Area> + '_ {
        std::iter::once(self.categories).chain(self.series.iter()
            .flat_map(|series| series.label.into_iter().chain(std::iter::once(series.values))))
    }
}

#[derive(Clone)]
pub(crate) struct ChartOptions {
    pub rows: bool,
    pub categories: bool,
    pub headings: bool,
    pub legend: bool,
    pub grid: bool,
    pub labels: bool,
    pub trend: Option<&'static str>,
    pub error: f64,
}

#[derive(Clone, Default)]
pub(crate) struct ChartChanges {
    // The original page placement is independent of a moved data source.
    pub placement: Option<Area>,
    pub title: Option<String>,
    pub kind: Option<ChartKind>,
    pub source: Option<Area>,
    pub data_range: Option<Area>,
    pub point_fills: BTreeMap<(u32,u32), String>,
    pub point_borders: BTreeMap<(u32,u32),(String,u32)>,
    pub point_labels: BTreeMap<(u32,u32),u8>,
    pub series_ranges: BTreeMap<u32, ChartSeriesRange>,
    pub options: Option<ChartOptions>,
    pub series_layout: Option<ChartSeriesLayout>,
    pub axis_titles: Option<[String; 2]>,
    pub value_scale: Option<ChartScale>,
}

/// An area of zero width and height is never a valid saved shape move.
/// Keep removal in the same undo slot so a previous move can be restored.
pub(crate) const REMOVED_SHAPE:[u32;4]=[0;4];

#[derive(Clone,PartialEq)]
pub struct PageShape {
    pub sheet:u16,
    pub kind:u32,
    pub geometry:[u32;4],
    pub fill:u32,
    pub stroke:u32,
    pub thickness:u32,
    pub title:String,
}

#[derive(Clone)]
pub struct Picture {
    pub path: String,
    pub title: String,
    pub description: String,
    pub media: &'static str,
    pub bytes: Rc<[u8]>,
    pub width:u32,
    pub height:u32,
}

type TransferBefore = (u32,u32,String,Snap,Option<Value>,Option<usize>);

pub(crate) struct TrackedEdit {
    pub comment: Option<String>,
    pub comment_edit: Option<String>,
    pub appended: bool,
    pub original_cell: Snap,
    pub preceding: Option<usize>,
    pub following: Option<usize>,
    pub id: String,
    pub sheet: u16,
    pub row: u32,
    pub col: u32,
    pub author: String,
    pub date: String,
    pub previous: Snap,
    pub previous_result: Option<Value>,
    pub original: String,
    pub accepted: Option<bool>,
}

pub(crate) enum PasteRule<'a> {
    Predicate(u32,u32,&'a str),
    Range(Area),
    Literal(Vec<&'a str>),
    Bounds(bool,NumericValidationComparison,&'a str,&'a str),
    Invalid,
}

#[derive(Clone)]
struct LocalDatabase {
    name: String,
    source: Area,
    headings: bool,
    history: (usize,usize,usize),
}

/// Four descriptive fields in ODS meta.xml. Keywords are one per line.
#[derive(Default, Clone, PartialEq, Eq)]
pub struct DocumentDescription {
    pub title: String,
    pub subject: String,
    pub comments: String,
    pub keywords: String,
}

impl DocumentDescription {
    pub(crate) fn valid(&self) -> bool {
        let allowed = |s:&str, limit, multi| s.encode_utf16().count() <= limit
            && s.chars().all(|c| (!c.is_control() || (multi && matches!(c,'\n'|'\t')))
                && !matches!(c,'\u{fffe}' | '\u{ffff}'));
        allowed(&self.title,512,false) && allowed(&self.subject,512,false) &&
            allowed(&self.comments,8192,true) && allowed(&self.keywords,8192,true) &&
            self.keywords.lines().count()<=128 && self.keywords.lines()
                .all(|k| !k.is_empty() && allowed(k,255,false))
    }
}

// A compact diagnostic snapshot. Addresses refer to the opened file and
// are never reused as edit targets after a structural change.
pub(crate) struct ResultDifference {
    pub sheet: u16,
    pub name: String,
    pub row: u32,
    pub col: u32,
    pub saved: String,
    pub calculated: String,
}

impl ResultDifference {
    pub fn record(items:&mut Vec<Self>,sheet:&Sheet,formula:&FCell,stored:&Value) {
        if items.len()>=200 || sheet.tab_hidden || sheet.protected || sheet.scenario.is_some() {return;}
        let describe=|value:&Value|match value {
            Value::Text(s)=>{
                let mut label=s.chars().take(256).collect::<String>();
                if label.len()<s.len(){label.push('…');}
                format!("“{label}”")
            }
            Value::Num(n)=>n.to_string(),
            Value::Bool(b)=>if *b {"TRUE".into()} else {"FALSE".into()},
            Value::Err(e)=>value::err_string(*e),
            Value::Empty=>"(empty)".into(),
        };
        items.push(Self{sheet:formula.sheet,name:sheet.name.chars().take(128).collect(),
            row:formula.row,col:formula.col,saved:describe(stored),calculated:describe(&formula.value)});
    }
}

/// A history depth can repeat after undo or stay constant at the undo limit.
/// Give each new edit an identity and restore that identity on redo.
#[derive(Default)]
struct UndoHistory {
    entries: Vec<(u64, Step)>,
    base: u64,
    issued: u64,
}

impl UndoHistory {
    fn revision(&self) -> u64 {
        self.entries.last().map_or(self.base, |item| item.0)
    }

    fn push(&mut self, step: Step) {
        self.issued += 1;
        self.entries.push((self.issued, step));
    }

    fn len(&self) -> usize { self.entries.len() }
    fn last(&self) -> Option<&Step> { self.entries.last().map(|item| &item.1) }

    fn drop_oldest(&mut self) {
        self.base = self.entries.remove(0).0;
    }

    // A large transaction cannot be undone but still changes the workbook.
    fn clear(&mut self) {
        self.issued += 1;
        self.base = self.issued;
        self.entries.clear();
    }
}

pub struct Workbook {
    pub(crate) original_structure_protected: bool,
    pub(crate) structure_fixed: bool,
    pub structure_protected: bool,
    pub(crate) opening_results: Vec<ResultDifference>,
    pub description: Option<DocumentDescription>,
    pub(crate) description_changed: bool,
    pub openoffice_417: bool,
    // (grid lines, zero values). Retain imported defaults separately for undo.
    pub display_options: (bool, bool),
    pub display_edit: Option<(bool, bool)>,
    pub grid_color: Option<u32>,
    pub loaded_grid_color: Option<u32>,
    pub sheet_tabs: bool,
    pub loaded_sheet_tabs: bool,
    pub(crate) captures: Vec<Sheet>,
    pub(crate) original_titles: BTreeMap<u16,String>,
    pub sheets: Vec<Sheet>,
    pub formulas: Vec<FCell>,
    free: Vec<u32>,
    pub null_date: i64,
    pub automatic_calculation: bool,
    pub(crate) loaded_automatic: bool,
    pub iteration: Option<IterationSettings>,
    pub(crate) loaded_matching: Option<MatchOptions>,
    pub(crate) loaded_iteration: Option<IterationSettings>,
    pub(crate) edited_names: BTreeSet<String>,
    pub(crate) scoped_names: BTreeSet<String>,
    pub names: Vec<(String, Area)>,
    // Names defined in a loaded file that this build cannot evaluate (upper case).
    pub unsupported_names: Vec<String>,
    name_index: FxMap<String, Area>,
    pub(crate) name_last_sheet: FxMap<String, u16>,
    cell_deps: FxMap<u64, Dependents>,
    pending: Vec<(u16, u32, u32)>,
    dirty: Vec<u32>,
    volatile: BTreeSet<u32>,
    pub now: f64,
    // Whether = < > on text distinguish upper and lower case (document setting).
    pub case_sensitive: bool,
    pub criteria_pattern: CriteriaPattern,
    pub criteria_whole_cell: bool,
    pub rng: std::cell::Cell<u64>,
    // When set, edits are recorded for undo and for saving back into the original file.
    pub(crate) tracked_edits: Vec<TrackedEdit>,
    pub(crate) last_change_id: u32,
    pub(crate) can_record_values: bool,
    pub tracking: bool,
    edited: FxMap<u64, ()>,
    // Formatting travels with copied, moved and sorted cells. For a cell whose content came
    // from elsewhere: the cell of the opened file whose format it now has (None: no format).
    style_from: FxMap<u64, Option<u64>>,
    pub comments: FxMap<u64, CommentEdit>,
    // Position in the whole-line edit log at which the partial edit occurred.
    // Imported list sources start at their saved coordinates. Replay cuts
    // between the corresponding line edits and partial cell shifts.
    pub(crate) has_saved_objects: bool,
    pub(crate) saved_list_rules: Vec<Rc<str>>,
    pub(crate) saved_entry_rules: BTreeMap<String,Rc<ValidationRule>>,
    pub(crate) exchange_rules:BTreeMap<String,Rc<ValidationRule>>,
    pub(crate) range_cuts: Vec<RangeCut>,
    pub(crate) cell_shifts: Vec<(usize,CellShift)>,
    pub(crate) chart_changes: FxMap<String, ChartChanges>,
    pub(crate) dde_values: BTreeMap<(String,String,String,u8), Value>,
    pub(crate) pivot_lookups: Vec<(String,Area,[String;3])>,
    pub(crate) detached_pivots: FxMap<String, ()>,
    pub(crate) pivot_names: FxMap<String, String>,
    pub(crate) resized_pivots: FxMap<String, PivotEdit>,
    pub(crate) imported_appearances: Vec<Option<ImportedAppearance>>,
    pub(crate) imported_cell_styles: FxMap<u64, usize>,
    pub(crate) imported_hidden_columns: FxMap<(u16, u32), ()>,
    pub(crate) imported_notes: FxMap<u64, ImportedNote>,
    pub merge_edits: Vec<(Area, bool)>,
    pub(crate) page_breaks:PageBreaks,
    pub(crate) print_titles:PrintBands,
    pub print_areas: BTreeMap<u16, Option<Area>>,
    pub(crate) extra_print_areas: BTreeMap<u16,Vec<Area>>,
    pub pictures: BTreeMap<u64,Picture>,
    pub page_shapes:BTreeMap<u32,PageShape>,
    pub(crate) shape_positions:BTreeMap<(u16,String),[u32;4]>,
    pub(crate) raster_edits: BTreeMap<String,Rc<[u8]>>,
    pub(crate) picture_tones: BTreeMap<String,[i32;8]>,
    pub(crate) picture_crops: BTreeMap<String,[u32;4]>,
    pub frame_edits: BTreeMap<(u16,String),[u32;4]>,
    pub pane_edits: BTreeMap<u16, (u32, u32)>,
    pub column_visibility: FxMap<(u16,u32),bool>,
    pub widths: FxMap<(u16, u32), u32>,
    pub heights: FxMap<(u16, u32), u32>,
    pub row_visibility: Vec<RowVisibility>,
    pub(crate) column_outlines: Vec<RowOutline>,
    pub(crate) row_outlines: Vec<RowOutline>,
    pub(crate) native_arrays: Vec<NativeArray>,
    pub grid_filters: FxMap<u16, GridFilter>,
    pub(crate) filter_outputs: Vec<FilterOutput>,
    pub(crate) automatic_filter_blocked: bool,
    pub(crate) browser_filter_refresh: bool,
    pub(crate) pending_filter_outputs: Vec<FilterOutput>,
    local_databases: BTreeMap<String,LocalDatabase>,
    pub(crate) database_range_names: Vec<String>,
    pub(crate) subtotal_settings: Vec<SubtotalSettings>,
    pub(crate) user_styles: BTreeMap<String,String>,
    cell_formats: Vec<(String, String)>,
    pub validations: FxMap<u64, Rc<ValidationRule>>,
    // Additional undo actions belonging to the same cell transaction, even
    // when automatic filter refresh finishes it on a later worker call.
    shift_history: Vec<Step>,
    current: Vec<Change>,
    undo: UndoHistory,
    redo: Vec<(u64, Step)>,
    // Rows and columns inserted or deleted since the workbook was opened, net of undo.
    line_ops: Vec<LineOp>,
}

fn sort_number(v: &Value) -> f64 {
    match v {
        Value::Num(n) => *n,
        Value::Bool(true) => 1.0,
        _ => 0.0,
    }
}

fn compare_sort_values(x: &Value, y: &Value, ascending: bool, case_sensitive: bool) -> std::cmp::Ordering {
    let rank = |v: &Value| match v {
        Value::Empty => 2,
        Value::Text(_) => 1,
        _ => 0,
    };
    let (rx, ry) = (rank(x), rank(y));
    if rx == 2 || ry == 2 {
        return rx.cmp(&ry);
    }
    let by_value = match (x, y) {
        (Value::Text(p), Value::Text(q)) => crate::eval::collate(p, q, case_sensitive),
        (Value::Text(_), _) | (_, Value::Text(_)) => rx.cmp(&ry),
        _ => sort_number(x).partial_cmp(&sort_number(y)).unwrap_or(std::cmp::Ordering::Equal),
    };
    if ascending { by_value } else { by_value.reverse() }
}

pub fn cell_key(sheet: u16, row: u32, col: u32) -> u64 {
    (sheet as u64) << 32 | (col as u64) << 20 | row as u64
}

fn bucket_key(row: u32, col: u32) -> u64 {
    ((row >> 7) as u64) << 16 | (col >> 4) as u64
}

impl Default for Workbook {
    fn default() -> Self {
        Workbook::new()
    }
}

impl PivotGrandTotals {
    pub(crate) fn parse(value: &str) -> Result<Self,String> {
        match value {
            "none" | "row" | "column" | "both" => Ok(Self {
                bottom: matches!(value,"row"|"both"),
                right: matches!(value,"column"|"both"),
            }),
            _ => Err("Choose where to show pivot totals.".into()),
        }
    }

    pub(crate) fn as_odf(self) -> &'static str {
        match (self.bottom,self.right) {
            (true,true) => "both",
            (true,false) => "row",
            (false,true) => "column",
            (false,false) => "none",
        }
    }
}

impl Workbook {
    pub fn empty() -> Workbook {
        Workbook {
            original_titles: BTreeMap::new(),
            sheets: Vec::new(),
            formulas: Vec::new(),
            free: Vec::new(),
            null_date: value::NULL_DATE_1899,
            automatic_calculation: true,
            loaded_automatic: true,
            iteration: None,
            loaded_matching: None,
            loaded_iteration: None,
            edited_names: BTreeSet::new(),
            scoped_names: BTreeSet::new(),
            names: Vec::new(),
            unsupported_names: Vec::new(),
            name_index: FxMap::default(),
            name_last_sheet: FxMap::default(),
            cell_deps: FxMap::default(),
            pending: Vec::new(),
            dirty: Vec::new(),
            volatile: BTreeSet::new(),
            now: 0.0,
            opening_results: Vec::new(),
            description: Some(DocumentDescription::default()),
            description_changed: false,
            openoffice_417: false,
            original_structure_protected: false,
            structure_fixed: false,
            structure_protected: false,
            display_options: (true, true),
            display_edit: None,
            grid_color: None,
            loaded_grid_color: None,
            sheet_tabs: true,
            loaded_sheet_tabs: true,
            captures: Vec::new(),
            case_sensitive: true,
            criteria_pattern: CriteriaPattern::RegularExpression,
            criteria_whole_cell: true,
            rng: std::cell::Cell::new(0x9e37_79b9_7f4a_7c15),
            tracked_edits: Vec::new(),
            last_change_id: 0,
            can_record_values: true,
            tracking: false,
            edited: FxMap::default(),
            style_from: FxMap::default(),
            comments: FxMap::default(),
            has_saved_objects: false,
            saved_list_rules: Vec::new(),
            saved_entry_rules: BTreeMap::new(),
            exchange_rules:BTreeMap::new(),
            range_cuts: Vec::new(),
            cell_shifts: Vec::new(),
            chart_changes: FxMap::default(),
            dde_values: BTreeMap::new(),
            pivot_lookups: Vec::new(),
            detached_pivots: FxMap::default(),
            pivot_names: FxMap::default(),
            resized_pivots: FxMap::default(),
            imported_appearances: Vec::new(),
            imported_cell_styles: FxMap::default(),
            imported_hidden_columns: FxMap::default(),
            imported_notes: FxMap::default(),
            merge_edits: Vec::new(),
            page_breaks:BTreeMap::new(),
            print_titles:BTreeMap::new(),
            print_areas: BTreeMap::new(),
            extra_print_areas: BTreeMap::new(),
            pictures: BTreeMap::new(),
            page_shapes:BTreeMap::new(),
            shape_positions:BTreeMap::new(),
            raster_edits: BTreeMap::new(),
            picture_tones: BTreeMap::new(),
            picture_crops: BTreeMap::new(),
            frame_edits: BTreeMap::new(),
            pane_edits: BTreeMap::new(),
            column_visibility: FxMap::default(),
            widths: FxMap::default(),
            heights: FxMap::default(),
            row_visibility: Vec::new(),
            column_outlines: Vec::new(),
            row_outlines: Vec::new(),
            native_arrays: Vec::new(),
            grid_filters: FxMap::default(),
            filter_outputs: Vec::new(),
            automatic_filter_blocked: false,
            browser_filter_refresh: false,
            pending_filter_outputs: Vec::new(),
            local_databases:BTreeMap::new(),
            database_range_names: Vec::new(),
            subtotal_settings: Vec::new(),
            user_styles: BTreeMap::new(),
            cell_formats: Vec::new(),
            validations: FxMap::default(),
            line_ops: Vec::new(),
            shift_history: Vec::new(),
            current: Vec::new(),
            undo: UndoHistory::default(),
            redo: Vec::new(),
        }
    }

    pub fn new() -> Workbook {
        let mut wb = Workbook::empty();
        wb.sheets.push(Sheet::new("Sheet1"));
        wb.tracking = true;
        wb
    }

    pub fn sheet_index(&self, name: &str) -> Option<u16> {
        let lower = name.to_lowercase();
        self.sheets.iter().position(|s| s.name.to_lowercase() == lower).map(|i| i as u16)
    }

    /// Commit only the reviewed literal writes from a local macro preview.
    /// Text is never reparsed as a formula and no script reaches this method.
    pub fn apply_literals(&mut self, sheet:u16, plan:&str) -> Result<usize,String> {
        let invalid="Invalid macro write plan.";
        if plan.len()>65536 {return Err(invalid.into());}
        let mut writes=Vec::new();
        let mut seen=std::collections::HashSet::new();
        let merges=self.merged_ranges(sheet);
        for line in plan.lines() {
            let mut fields=line.splitn(4,'\t');
            let row=fields.next().and_then(|v|v.parse::<u32>().ok()).ok_or(invalid)?;
            let col=fields.next().and_then(|v|v.parse::<u32>().ok()).ok_or(invalid)?;
            let kind=fields.next().ok_or(invalid)?;
            let value=fields.next().ok_or(invalid)?;
            if writes.len()>=100 || !seen.insert((row,col)) {return Err("Choose up to 100 unique cells.".into());}
            self.check_editable(sheet,row,col)?;
            self.check_array_edit(Area{sheet,r1:row,c1:col,r2:row,c2:col})?;
            if merges.iter().any(|a|a.contains(row,col)) || self.validations.contains_key(&cell_key(sheet,row,col))
                || matches!(self.cell(sheet,row,col),Some(Cell::Formula(_))) {
                return Err("Macro writes require unmerged, unvalidated cells without formulas.".into());
            }
            let cell=match kind {
                "number"=>Some(Cell::Num(value.parse::<f64>().ok().filter(|v|v.is_finite()).ok_or(invalid)?,Fmt::General)),
                "text" if value.is_empty()=>None,
                "text" if !value.chars().any(char::is_control)=>Some(Cell::Text(value.into())),
                _=>return Err(invalid.into()),
            };
            writes.push((row,col,cell));
        }
        if writes.is_empty(){return Err(invalid.into());}
        for (row,col,value) in writes {
            self.record(sheet,row,col);
            self.store(sheet,row,col,value);
            self.pending.push((sheet,row,col));
        }
        Ok(self.finish_changes(Step::Cells))
    }

    // Explicitly selected local workbook. Snapshot results only, never formula
    // text or a new link. Stage the complete transfer before the first write.
    pub fn refresh_link(&mut self, dest:Area, from:&Workbook, source:Area) -> Result<usize,String> {
        self.check_editable(dest.sheet,dest.r2,dest.c2)?;
        self.check_array_edit(dest)?;
        if source.r2<source.r1 || source.c2<source.c1 || dest.r2<dest.r1 || dest.c2<dest.c1
            || source.r2>=MAX_ROW || source.c2>=MAX_COL || source.sheet as usize>=from.sheets.len()
            || dest.r2-dest.r1!=source.r2-source.r1 || dest.c2-dest.c1!=source.c2-source.c1 {
            return Err("The source and destination must have the same dimensions.".into());
        }
        let count=u64::from(dest.r2-dest.r1+1)*u64::from(dest.c2-dest.c1+1);
        if count>100_000 || self.merged_ranges(dest.sheet).iter().any(|m|areas_overlap(*m,dest))
            || self.line_ops.iter().any(|op|op.sheet==dest.sheet) {
            return Err("Refresh up to 100,000 unmerged cells before structural edits.".into());
        }
        let mut values=Vec::with_capacity(count as usize);
        for r in 0..=source.r2-source.r1 {
            for c in 0..=source.c2-source.c1 {
                let (row,col)=(dest.r1+r,dest.c1+c);
                if matches!(self.cell(dest.sheet,row,col),Some(Cell::Formula(_))) {
                    return Err("The linked destination contains formulas. Nothing changed.".into());
                }
                let input=from.value_at(source.sheet,source.r1+r,source.c1+c);
                let cell=match input {
                    Value::Num(n) if n.is_finite()=>Some(Cell::Num(n,Fmt::General)),
                    Value::Bool(b)=>Some(Cell::Num(if b {1.0}else{0.0},Fmt::Bool)),
                    Value::Text(t)=>Some(Cell::Text(t)),
                    Value::Empty=>None,
                    _=>return Err("The linked range contains an error. Nothing changed.".into()),
                };
                values.push((row,col,cell));
            }
        }
        for (row,col,cell) in values {
            self.record(dest.sheet,row,col);
            self.store(dest.sheet,row,col,cell);
            self.pending.push((dest.sheet,row,col));
        }
        Ok(self.finish_changes(Step::Cells))
    }

    // Only the newest unresolved entry in a cell's history represents
    // the sheet value. Rejecting it exposes the preceding entry.
    pub(crate) fn reviewable(&self, edit: &TrackedEdit) -> bool {
        edit.accepted.is_none() && edit.following.is_none_or(|next|
            self.tracked_edits[next].accepted == Some(false))
    }

    fn next_review_number(&self, author: &str, stamp: &str) -> Result<u32, String> {
        if !self.can_record_values {
            return Err("This workbook has protected or unsupported change history.".into());
        }
        if author.chars().count()>128 || author.chars().any(char::is_control)
            || stamp.len()!=19 || !stamp.bytes().zip(b"0000-00-00T00:00:00").all(|(c,&p)| if p==b'0' {c.is_ascii_digit()} else {c==p}) {
            return Err("Check the reviewer name and change date.".into());
        }
        if self.tracked_edits.len()>=10_000 { return Err("Too many change records to add another step.".into()); }
        self.last_change_id.checked_add(1).ok_or_else(|| "No more change identifiers are available.".into())
    }

    pub(crate) fn review_formula_supported(expr:&Expr) -> bool {
        let mut supported=true;
        expr.walk(&mut |node| {
            if matches!(node,Expr::Unsupported(_)) {supported=false;}
        });
        supported
    }

    /// An entry and its review records share one undo step.
    pub fn record_value(&mut self, sheet:u16, row:u32, col:u32, text:&str,
                        author:&str, stamp:&str) -> Result<usize,String> {
        self.record_inputs(sheet,&[(row,col,text)],author,stamp)
    }

    /// Use the same destination row mapping as a normal text paste.
    pub fn record_paste(&mut self,sheet:u16,row:u32,col:u32,last:Option<u32>,text:&str,
                        author:&str,stamp:&str)->Result<usize,String> {
        let mut lines=Vec::new();
        for line in text.trim_end_matches(['\r','\n']).split('\n') {
            if lines.len()>=10_000 {return Err("Record up to 10,000 cells in one paste.".into());}
            lines.push(line.trim_end_matches('\r'));
        }
        let targets=self.paste_rows(sheet,row,last.unwrap_or(row),lines.len() as u32)?;
        if targets.is_some()!=last.is_some() {
            return Err("The filter changed. Select the destination again.".into());
        }
        let height=targets.as_ref().map_or(lines.len(),Vec::len);
        let mut entries=Vec::new();
        for i in 0..height {
            let r=targets.as_ref().map_or(row+i as u32,|rows|rows[i]);
            for (j,field) in lines[i%lines.len()].split('\t').enumerate() {
                if entries.len()>=10_000 {return Err("Record up to 10,000 cells in one paste.".into());}
                let c=col.checked_add(j as u32).ok_or("Invalid column.")?;
                entries.push((r,c,field));
            }
        }
        self.record_inputs(sheet,&entries,author,stamp)
    }

    fn record_inputs(&mut self,sheet:u16,entries:&[(u32,u32,&str)],author:&str,stamp:&str)->Result<usize,String> {
        let first=self.next_review_number(author,stamp)?;
        if self.structure_changed() || !self.cell_shifts.is_empty() || !self.range_cuts.is_empty()
            || self.filter_outputs.iter().any(|o|o.automatic) {
            return Err("Recording needs a sheet without structural edits or automatic filter output.".into());
        }
        let parents: FxMap<_,_>=self.tracked_edits.iter().enumerate()
            .filter(|(_,e)|e.sheet==sheet && self.reviewable(e))
            .map(|(i,e)|(cell_key(sheet,e.row,e.col),i)).collect();
        // Entries target distinct cells. Capture the entire old state before
        // applying any value, including formula results from the same block.
        let mut planned=Vec::new();
        for &(row,col,text) in entries {
            self.check_input_cell(sheet,row,col)?;
            self.check_array_edit(Area{sheet,r1:row,c1:col,r2:row,c2:col})?;
            let old=self.input_text(sheet,row,col);
            let parent=parents.get(&cell_key(sheet,row,col)).copied();
            if parent.is_some_and(|i|old!=self.tracked_edits[i].original) {
                return Err("Record the outstanding edit in Changes or undo it first.".into());
            }
            if old==text {continue;}
            let previous = self.snapshot(sheet,row,col);
            let next_input=self.classify(sheet,text);
            let old_formula=matches!(previous,Snap::Formula{..});
            if old_formula || matches!(next_input,Input::Formula(..)) {
                if !self.original_titles.is_empty() {
                    return Err("Save and reopen the renamed workbook before recording formulas.".into());
                }
                if matches!(&previous,Snap::Formula{expr,src,..} if src.is_some() || !Self::review_formula_supported(expr))
                    || matches!(&next_input,Input::Formula(expr,src) if src.is_some() || !Self::review_formula_supported(expr)) {
                    return Err("This formula cannot be recorded safely. Check the expression or stop recording.".into());
                }
            }
            let previous_result=old_formula.then(||self.value_at(sheet,row,col));
            planned.push((row,col,text,parent,previous,previous_result));
        }
        if planned.is_empty(){return Ok(0);}
        if self.tracked_edits.len()+planned.len()>10_000 || first.checked_add(planned.len() as u32-1).is_none(){
            return Err("Too many change records to add this group.".into());
        }
        let mut links=Vec::with_capacity(planned.len());
        for (row,col,text,parent,previous,previous_result) in planned {
            // Protection and array membership were checked above. Cell edits
            // do not change either property.
            self.set_deferred(sheet,row,col,text)?;
            let original_cell=self.snapshot(sheet,row,col);
            let original=self.input_text(sheet,row,col);
            let next=self.tracked_edits.len();
            let prior=parent.and_then(|i|self.tracked_edits[i].following.replace(next));
            self.last_change_id+=1;
            self.tracked_edits.push(TrackedEdit {
                comment:Some(String::new()),comment_edit:None,
                id:format!("ct{}",self.last_change_id),sheet,row,col,author:author.to_owned(),date:stamp.to_owned(),
                previous,previous_result,original,original_cell,appended:true,accepted:None,preceding:parent,following:None,
            });
            links.push(Step::RecordLink{parent,prior,removed:None});
        }
        Ok(self.finish_changes(|changes|{
            links.insert(0,Step::Cells(changes));
            Step::Group(links)
        }))
    }

    /// Add an explicit review step for the current replacement value.
    /// The normal edit stays on the undo stack underneath this decision.
    pub fn record_link(&mut self, index: usize, author: &str, stamp: &str) -> Result<usize,String> {
        let parent = self.tracked_edits.get(index).ok_or("No such pending change.")?;
        let (sheet,row,col) = (parent.sheet,parent.row,parent.col);
        self.check_editable(sheet,row,col)?;
        self.check_array_edit(Area{sheet,r1:row,c1:col,r2:row,c2:col})?;
        if !self.reviewable(parent) || self.line_ops.iter().any(|op| op.sheet==sheet)
            || !self.cell_shifts.is_empty() || !self.range_cuts.is_empty() {
            return Err("Undo structural changes before recording this step.".into());
        }
        let original = self.input_text(sheet,row,col);
        if original == parent.original {
            return Err("There is no later value to record.".into());
        }
        let original_cell = self.snapshot(sheet,row,col);
        for snapshot in [&parent.original_cell,&original_cell] {
            if let Snap::Formula{expr,src,..}=snapshot {
                if src.is_some() || !Self::review_formula_supported(expr) || expr.is_volatile()
                    || self.structure_changed() || !self.original_titles.is_empty() {
                    return Err("Cannot link this formula safely. Undo the replacement before saving.".into());
                }
            }
        }
        // Unlike live recording, a later decision has no result captured
        // at edit time. Evaluate the dormant expression in its own cell
        // against current inputs without changing the sheet or undo stack.
        let previous_result=if matches!(parent.original_cell,Snap::Formula{..}) {
            let mut trial=self.grouped_trial().map_err(|_|"Cannot recalculate the previous formula safely in this workbook.")?;
            trial.restore_snapshot(sheet,row,col,parent.original_cell.clone());
            trial.recalc_all();
            Some(trial.value_at(sheet,row,col))
        } else {None};
        let number=self.next_review_number(author,stamp)?;
        let next=self.tracked_edits.len();
        let item=TrackedEdit { preceding:Some(index), following:None, appended:true,
            comment:Some(String::new()),comment_edit:None,
            id:format!("ct{number}"),sheet,row,col,author:author.to_owned(),date:stamp.to_owned(),
            previous:parent.original_cell.clone(),previous_result,original,original_cell,accepted:None };
        self.last_change_id=number;
        let prior=self.tracked_edits[index].following.replace(next);
        self.tracked_edits.push(item);
        self.undo.push(Step::RecordLink{parent:Some(index),prior,removed:None});
        self.redo.clear();
        if self.undo.len()>MAX_UNDO_STEPS {self.undo.drop_oldest();}
        Ok(0)
    }

    pub fn set_change_comment(&mut self, index:usize, text:&str) -> Result<usize,String> {
        let record=self.tracked_edits.get(index).ok_or("No such pending change.")?;
        self.check_editable(record.sheet,record.row,record.col)?;
        if !self.reviewable(record) || record.comment.is_none() {
            return Err("This change cannot take a comment.".into());
        }
        if text.chars().count()>4096 || text.chars().any(|c|c.is_control() && !matches!(c,'\n'|'\t')) {
            return Err("Use up to 4,096 characters without control codes.".into());
        }
        if record.comment_edit.as_deref().or(record.comment.as_deref())==Some(text) {return Ok(0);}
        let next=(record.comment.as_deref()!=Some(text)).then(||text.to_string());
        let before=std::mem::replace(&mut self.tracked_edits[index].comment_edit,next);
        self.undo.push(Step::ChangeComment{index,before});
        self.redo.clear();
        if self.undo.len()>MAX_UNDO_STEPS {self.undo.drop_oldest();}
        Ok(0)
    }

    pub fn review_edit(&mut self, index: usize, accept: bool) -> Result<usize,String> {
        self.review_edits(&[index],accept)
    }

    pub(crate) fn check_review_references(&self)->Result<(),String> {
        // Dormant history is not in the live expression rewrite pass.
        // Even a move on another sheet can change what a formula refers to.
        if (self.structure_changed() || !self.cell_shifts.is_empty() || !self.range_cuts.is_empty()
            || !self.original_titles.is_empty()) && self.tracked_edits.iter().any(|record|
                record.accepted.is_none() && matches!(record.previous,Snap::Formula{..})) {
            return Err("Undo sheet renames, moves and structural edits before reviewing or saving pending formula history.".into());
        }
        Ok(())
    }

    fn check_review_target(&self, index:usize)->Result<(),String> {
        let record = self.tracked_edits.get(index).ok_or("No such pending change.")?;
        let (sheet,row,col) = (record.sheet,record.row,record.col);
        self.check_editable(sheet,row,col)?;
        self.check_array_edit(Area{sheet,r1:row,c1:col,r2:row,c2:col})?;
        if !self.reviewable(record) || self.line_ops.iter().any(|op| op.sheet == sheet)
            || self.input_text(sheet,row,col) != record.original {
            return Err("The cell has already changed. Undo later edits before reviewing it.".into());
        }
        Ok(())
    }

    pub fn review_edits(&mut self, indices:&[usize], accept:bool)->Result<usize,String>{
        self.decide_edits(indices,accept,accept)
    }

    pub fn reject_chains(&mut self, indices:&[usize])->Result<usize,String>{
        self.decide_edits(indices,false,true)
    }

    fn decide_edits(&mut self,indices:&[usize],accept:bool,all_steps:bool)->Result<usize,String>{
        self.check_review_references()?;
        if indices.is_empty() || indices.len()>self.tracked_edits.len() {
            return Err("Select pending changes to review.".into());
        }
        // Resolve the complete selection before mutating anything. Rejecting
        // a step may expose an older change that was not in the selection.
        let mut seen=std::collections::HashSet::new();
        for &index in indices {
            self.check_review_target(index)?;
            if !seen.insert(index) {return Err("A pending change was selected twice.".into());}
        }
        let mut decisions = Vec::new();
        for &index in indices {
            if !accept {
                let record=&self.tracked_edits[index];
                let (sheet,row,col)=(record.sheet,record.row,record.col);
                // Restore only once per cell. Do not install intermediate
                // formulas or add their results to the undo history.
                let mut first=record;
                if all_steps {
                    while let Some(i)=first.preceding {
                        if self.tracked_edits[i].accepted.is_some(){break;}
                        first=&self.tracked_edits[i];
                    }
                }
                let previous=first.previous.clone();
                self.record(sheet,row,col);
                self.restore_snapshot(sheet,row,col,previous);
                self.pending.push((sheet,row,col));
            }
            let mut cursor = Some(index);
            while let Some(i) = cursor {
                let item = &mut self.tracked_edits[i];
                decisions.push((i, item.accepted.replace(accept)));
                cursor = if all_steps { item.preceding } else { None };
                if cursor.is_some_and(|j|self.tracked_edits[j].accepted.is_some()){break;}
            }
        }
        let changes = std::mem::take(&mut self.current);
        self.undo.push(Step::Review {decisions, changes});
        self.redo.clear();
        if self.undo.len()>MAX_UNDO_STEPS {self.undo.drop_oldest();}
        Ok(self.recalc())
    }

    // Keep new input snapshots separate from the live sheets until ODS
    // serialization. This keeps formula sheet indexes stable during undo.
    pub fn capture_scenario(&mut self, area: Area, name: &str, comment: &str) -> Result<usize,String> {
        self.check_editable(area.sheet, area.r2, area.c2)?;
        if self.sheets.len() + self.captures.len() >= MAX_SHEETS ||
           self.sheets[area.sheet as usize].scenario.is_some() {
            return Err("Choose a normal worksheet with space for another scenario.".into());
        }
        if area.r1>area.r2 || area.c1>area.c2 || (area.r2-area.r1+1) as u64 * (area.c2-area.c1+1) as u64 > 100_000 {
            return Err("Select up to 100,000 input cells.".into());
        }
        let name=name.trim();
        if name.is_empty() || name.chars().count()>31 || name.starts_with('\'') || name.ends_with('\'')
            || name.chars().any(|ch| ch.is_control() || "[]:*?/\\".contains(ch) || matches!(ch,'\u{fffe}'|'\u{ffff}'))
            || self.sheet_index(name).is_some() || self.captures.iter().any(|s|s.name.to_lowercase()==name.to_lowercase()) {
            return Err("Use a unique valid scenario name of up to 31 characters.".into());
        }
        if comment.chars().count()>512 || comment.chars().any(char::is_control) {
            return Err("Keep the description to one line of at most 512 characters.".into());
        }
        if self.merged_ranges(area.sheet).iter().any(|m|areas_overlap(*m,area)) {
            return Err("Use an unmerged range.".into());
        }
        let mut snapshot = Sheet::new(name);
        snapshot.cols.resize_with(area.c2 as usize+1, || Column { rows:Vec::new(), cells:Vec::new() });
        let mut count=0;
        for c in area.c1..=area.c2 {
            for r in area.r1..=area.r2 {
                if let Some(value)=self.cell(area.sheet,r,c) {
                    if matches!(value, Cell::Formula(_)) {
                        return Err("Select input values only. Leave calculated cells outside the scenario.".into());
                    }
                    snapshot.cols[c as usize].set(r,value.clone());
                    count+=1;
                }
            }
        }
        if count==0 { return Err("Select at least one populated input.".into()); }
        snapshot.scenario=Some(Scenario { base:area.sheet, ranges:vec![area], active:false,
            copy_back:false, copy_styles:false, copy_formulas:false, comment:comment.to_string() });
        self.captures.push(snapshot);
        self.undo.push(Step::Capture(None));
        if self.undo.len()>MAX_UNDO_STEPS { self.undo.drop_oldest(); }
        self.redo.clear();
        Ok(self.recalc_all())
    }

    pub(crate) fn sheet_number(&self, index:u16) -> usize {
        // ODS stores captured sheets immediately after their base. Keep SHEET
        // and SHEETS consistent before and after the first save.
        index as usize + 1 + self.captures.iter()
            .filter(|s|s.scenario.as_ref().is_some_and(|case|case.base<index)).count()
    }

    fn scenario_mut(&mut self, index:u16) -> &mut Scenario {
        let i=index as usize;
        let sheet = if i>=MAX_SHEETS { &mut self.captures[i-MAX_SHEETS] } else { &mut self.sheets[i] };
        sheet.scenario.as_mut().unwrap()
    }

    // A scenario stores a rectangular set of inputs on its own adjacent sheet.
    // Check all ranges before touching either the departing or the arriving set.
    pub fn switch_scenario(&mut self, base: u16, index: u16) -> Result<usize, String> {
        let captured = (index as usize).checked_sub(MAX_SHEETS);
        let source = match captured {
            Some(i) => self.captures.get(i),
            None => self.sheets.get(index as usize),
        };
        let selected = source.and_then(|s| s.scenario.clone())
            .filter(|s| s.base == base).ok_or("Choose a saved scenario on this sheet.")?;
        self.check_editable(base, 0, 0)?;
        if selected.ranges.is_empty() { return Err("Cannot resolve this scenario's source ranges.".into()); }
        let mut flags = Vec::new();
        let mut transfers = Vec::new();
        for (i, sh) in self.sheets.iter().enumerate().chain(
            self.captures.iter().enumerate().map(|(i,s)| (MAX_SHEETS+i,s))) {
            let Some(case) = &sh.scenario else { continue };
            if case.base != base || !case.active { continue; }
            if case.ranges.is_empty() { return Err("Cannot resolve the active scenario.".into()); }
            if !case.ranges.iter().any(|a| selected.ranges.iter().any(|b| areas_overlap(*a,*b))) { continue; }
            if i == index as usize { return Ok(0); }
            flags.push((i as u16, false));
            if case.copy_back {
                for &area in &case.ranges {
                    transfers.push((area, i as u16, case.copy_styles, case.copy_formulas));
                }
            }
        }
        flags.push((index, true));
        for &area in &selected.ranges {
            transfers.push((Area { sheet:index, ..area }, base, selected.copy_styles, selected.copy_formulas));
        }
        let mut count = 0u64;
        for &(source, target, _, _) in &transfers {
            count += (source.r2 - source.r1 + 1) as u64 * (source.c2 - source.c1 + 1) as u64;
            if count > 100_000 { return Err("Switch up to 100,000 scenario cells at a time.".into()); }
            let dest = Area {sheet:target, ..source};
            self.check_editable(target, dest.r2, dest.c2)?;
            for area in [source, dest] {
                if area.sheet as usize >= MAX_SHEETS { continue; }
                self.check_array_edit(area)?;
                if self.merged_ranges(area.sheet).iter().any(|range| areas_overlap(*range,area)) {
                    return Err("Switch scenarios on unmerged ranges.".into());
                }
            }
        }
        let mut writes = Vec::with_capacity(count as usize);
        for (source, target, styles, formulas) in transfers {
            for r in source.r1..=source.r2 {
                for c in source.c1..=source.c2 {
                    let content = if let Some(i) = (source.sheet as usize).checked_sub(MAX_SHEETS) {
                        self.captures[i].get(r,c).cloned().map_or(Snap::Empty, Snap::Value)
                    } else { self.snapshot(source.sheet, r, c) };
                    if let Snap::Formula { src, .. } = &content {
                        if !formulas || src.is_some() {
                            return Err("This scenario needs a formula conversion that is unavailable.".into());
                        }
                    }
                    let style = styles.then(|| self.origin(source.sheet, r, c));
                    writes.push((target, r, c, content, style));
                }
            }
        }
        for (target, row, col, content, style) in writes {
            self.record(target, row, col);
            match content {
                Snap::Empty => self.store(target, row, col, None),
                Snap::Value(v) => self.store(target, row, col, Some(v)),
                Snap::Formula { expr, src, fmt } => self.put_formula(target, row, col, expr, src, fmt, None),
            }
            if let Some(origin) = style { self.restyle(target, row, col, origin); }
            self.pending.push((target, row, col));
        }
        for (sheet, flag) in &mut flags {
            let case = self.scenario_mut(*sheet);
            std::mem::swap(&mut case.active, flag);
        }
        Ok(self.finish_changes(|changes| Step::Scenario { flags, changes }))
    }

    pub(crate) fn detach_pivot(&mut self, sheet:u16, key:&str) -> Result<usize,String> {
        self.check_editable(sheet,0,0)?;
        if self.detached_pivots.contains_key(key) {return Err("This report is already detached.".into());}
        let old=self.resized_pivots.remove(key).map(Box::new);
        self.detached_pivots.insert(key.to_owned(),());
        self.undo.push(Step::DetachPivot {key:key.to_owned(),old});
        if self.undo.len()>MAX_UNDO_STEPS {self.undo.drop_oldest();}
        self.redo.clear();
        Ok(1)
    }

    pub(crate) fn set_pivot_name(&mut self, sheet:u16, key:&str, title:&str) -> Result<usize,String> {
        self.check_editable(sheet,0,0)?;
        let current=self.pivot_names.get(key).map(String::as_str).unwrap_or(key);
        if title==current {return Ok(0);}
        let before=if key==title {self.pivot_names.remove(key)}
            else {self.pivot_names.insert(key.to_owned(),title.to_owned())};
        self.undo.push(Step::PivotName{key:key.to_owned(),before});
        if self.undo.len()>MAX_UNDO_STEPS {self.undo.drop_oldest();}
        self.redo.clear();
        Ok(1)
    }

    fn validate_sheet_name(name: &str) -> Result<(), String> {
        if name.is_empty() || name.chars().count()>255 || name.starts_with('\'') || name.ends_with('\'')
            || name.chars().any(|ch| ch.is_control() || "[]:*?/\\".contains(ch) || matches!(ch,'\u{fffe}'|'\u{ffff}')) {
            return Err("Enter a valid sheet name without brackets, slashes, colon, star or question mark.".into());
        }
        Ok(())
    }

    fn projected_inputs(&self, sheet: u16) -> Result<Option<Vec<Area>>, String> {
        // Parse each authored style once. A format without an explicit
        // permission leaves an existing input at the same position alone.
        let mut cache = HashMap::new();
        let mut edits = BTreeMap::<u32, Vec<(u32,bool)>>::new();
        for (key,(name,xml)) in self.formatted_cells() {
            if (key >> 32) as u16 != sheet { continue; }
            if !cache.contains_key(name) {
                let mut reader = crate::xml::Reader::new(xml);
                let mut permission = None;
                while let Some(event) = reader.next()? {
                    if let crate::xml::Ev::Start { name:"style:table-cell-properties",attrs,.. } = event {
                        if let Some(flag) = crate::xml::attr(attrs,"style:cell-protect") {
                            permission = Some(flag == "none");
                            break;
                        }
                    }
                }
                cache.insert(name,permission);
            }
            if let Some(allowed) = cache[name] {
                let row = (key & 0xfffff) as u32;
                let col = ((key >> 20) & 0xfff) as u32;
                edits.entry(row).or_default().push((col,allowed));
            }
        }
        if edits.is_empty() { return Ok(None); }

        // Split repeated row spans only at modified rows. Emit runs in
        // row/column order for the same binary search used after reopening.
        let mut ranges = Vec::new();
        let mut inherited = BTreeMap::<u32,Vec<(u32,u32)>>::new();
        let mut count = 0;
        let limit = "Use fewer than 100,000 distinct editable ranges.";
        for area in &self.sheets[sheet as usize].unlocked {
            let mut start = area.r1;
            for (&row,_) in edits.range(area.r1..=area.r2) {
                if start < row { ranges.push(Area { r1:start, r2:row-1, ..*area }); }
                inherited.entry(row).or_default().push((area.c1,area.c2));
                count += 1;
                if count > 100_000 { return Err(limit.into()); }
                start = row+1;
            }
            if start <= area.r2 { ranges.push(Area { r1:start, ..*area }); }
        }
        for (row,changes) in edits {
            let mut columns = vec![false; MAX_COL as usize];
            for (first,last) in inherited.remove(&row).unwrap_or_default() {
                columns[first as usize..=last as usize].fill(true);
            }
            for (column,allowed) in changes {
                columns[column as usize] = allowed;
            }
            let mut at = 0;
            while at < columns.len() {
                if !columns[at] { at+=1; continue; }
                let first = at;
                while at < columns.len() && columns[at] { at+=1; }
                ranges.push(Area { sheet, r1:row, r2:row, c1:first as u32, c2:at as u32-1 });
            }
            if ranges.len()>100_000 { return Err(limit.into()); }
        }
        ranges.sort_unstable_by_key(|a| (a.r1,a.c1));
        Ok(Some(ranges))
    }

    pub fn set_sheet_protection(&mut self, sheet: u16, enabled: bool) -> Result<usize, String> {
        let tab = self.sheets.get(sheet as usize).ok_or("No such sheet.")?;
        if tab.protection_fixed || tab.protection_key.is_some() || tab.scenario.is_some() {
            return Err("Use the original application to change this sheet's protection.".into());
        }
        if enabled == tab.protected { return Ok(0); }
        if enabled && !tab.unlocked.is_empty() && (self.line_ops.iter().any(|op| op.sheet == sheet)
            || !self.cell_shifts.is_empty() || !self.range_cuts.is_empty()) {
            return Err("Save and reopen to locate the input cells after structural edits.".into());
        }
        let projected = if enabled { self.projected_inputs(sheet)? } else { None };
        let tab = &mut self.sheets[sheet as usize];
        let old = std::mem::replace(&mut tab.active_inputs,projected);
        self.undo.push(Step::SheetProtection(sheet,tab.protected,old));
        if self.undo.len() > MAX_UNDO_STEPS { self.undo.drop_oldest(); }
        self.redo.clear();
        self.sheets[sheet as usize].protected = enabled;
        Ok(1)
    }

    /// Passwordless structure protection restricts sheet operations only.
    pub fn set_structure_protection(&mut self, enabled: bool) -> Result<usize, String> {
        if self.structure_fixed {
            return Err("Use the original application to change this workbook's protection.".into());
        }
        if enabled == self.structure_protected { return Ok(0); }
        self.undo.push(Step::StructureProtection(self.structure_protected));
        if self.undo.len() > MAX_UNDO_STEPS { self.undo.drop_oldest(); }
        self.redo.clear();
        self.structure_protected = enabled;
        Ok(1)
    }

    pub fn rename_sheet(&mut self, sheet:u16, name:&str) -> Result<usize,String> {
        if self.structure_protected { return Err("The workbook structure is protected.".into()); }
        self.check_editable(sheet,0,0)?;
        let name = name.trim();
        Self::validate_sheet_name(name)?;
        if self.sheet_index(name).is_some_and(|at|at!=sheet) || self.captures.iter().any(|s|s.name.to_lowercase()==name.to_lowercase()) {
            return Err("Another sheet already has this name.".into());
        }
        let old=self.sheets[sheet as usize].name.clone();
        if name==old {return Ok(0);}
        self.undo.push(Step::RenameSheet {sheet,name:old});
        if self.undo.len()>MAX_UNDO_STEPS {self.undo.drop_oldest();}
        self.redo.clear();
        Ok(self.change_sheet_title(sheet,name.to_string()))
    }

    fn change_sheet_title(&mut self,sheet:u16,name:String) -> usize {
        let previous = std::mem::replace(&mut self.sheets[sheet as usize].name,name.clone());
        if self.original_titles.entry(sheet).or_insert_with(||previous.clone())==&name {
            self.original_titles.remove(&sheet);
        }
        // Newly authored rules are added after the original XML is patched.
        // They therefore follow this one transition, including undo and redo.
        let mut authorship = Workbook::new();
        authorship.sheets[0].name = name;
        authorship.original_titles.insert(0, previous);
        let mut remapped = FxMap::<Rc<ValidationRule>,Rc<ValidationRule>>::default();
        for rule in self.validations.values_mut() {
            let next=remapped.entry(rule.clone()).or_insert_with(|| {
                let condition=crate::ods::renamed_formula(&rule.condition,&authorship);
                Rc::new(ValidationRule {condition,..(**rule).clone()})
            });
            *rule=next.clone();
        }
        for (_,xml) in &mut self.cell_formats {
            if xml.contains("style:map") {
                *xml=xml.split('\x1f').map(|fragment| {
                    crate::ods::rename_sheet_parts(fragment,&authorship,false,false)
                        .map(|v|v.into_owned()).unwrap_or_else(|_|fragment.to_owned())
                }).collect::<Vec<_>>().join("\x1f");
            }
        }
        self.rebuild_deps();
        self.recalc_moved()
    }

    pub fn add_sheet(&mut self, name: &str) -> Result<u16, String> {
        if self.sheets.len() + self.captures.len() >= MAX_SHEETS {
            return Err(format!("A document can hold at most {} sheets.", MAX_SHEETS));
        }
        let name = name.trim();
        if name.is_empty() || self.sheet_index(name).is_some() || self.captures.iter().any(|s|s.name.to_lowercase()==name.to_lowercase()) {
            return Err("Sheet names must be unique and not empty.".to_string());
        }
        self.sheets.push(Sheet::new(name));
        Ok(self.sheets.len() as u16 - 1)
    }

    /// Keep all six regions together so a replacement, including clearing
    /// both bands, consumes exactly one history step.
    pub fn set_page_bands(&mut self,sheet:u16,bands:[String;6])->Result<usize,String> {
        self.check_editable(sheet,0,0)?;
        let tab=&self.sheets[sheet as usize];
        if tab.scenario.is_some() || bands.iter().any(|s|s.encode_utf16().count()>255 ||
            s.chars().any(|c| c.is_control() || matches!(c,'\u{fffe}' | '\u{ffff}'))) {
            return Err("Use a worksheet and up to 255 characters on one line in each area.".into());
        }
        if tab.page_bands.as_ref()==Some(&bands) {return Ok(0);}
        self.undo.push(Step::PageBands{sheet,bands:Box::new(tab.page_bands.clone())});
        if self.undo.len()>MAX_UNDO_STEPS {self.undo.drop_oldest();}
        self.redo.clear();
        self.sheets[sheet as usize].page_bands=Some(bands);
        Ok(1)
    }

    pub fn set_page_setup(&mut self, sheet: u16, layout: PageSetup) -> Result<usize, String> {
        self.check_editable(sheet,0,0)?;
        let tab = &self.sheets[sheet as usize];
        let (w,h) = layout.size().ok_or("Choose a supported paper size.")?;
        let [left,right,top,bottom] = layout.margins;
        if tab.scenario.is_some() || !(10..=400).contains(&layout.scale) {
            return Err("Choose a worksheet and a scale from 10 to 400%.".into());
        }
        if layout.fit_axes != [0,0] && (layout.scale != 100 || layout.fit_pages != 0 ||
            layout.fit_axes.iter().any(|&bound| bound > 1000)) {
            return Err("Set width and height separately from percentage or total pages.".into());
        }
        if layout.fit_pages > 1000 || (layout.fit_pages > 0 && layout.scale != 100) {
            return Err("Choose either a percentage or a maximum of 1 to 1,000 pages.".into());
        }
        if left.saturating_add(right) >= w || top.saturating_add(bottom) >= h {
            return Err("Reduce the margins to leave space on the page.".into());
        }
        if tab.layout_edit == Some(layout) { return Ok(0); }
        self.undo.push(Step::PageSetup { sheet, layout: tab.layout_edit });
        if self.undo.len() > MAX_UNDO_STEPS { self.undo.drop_oldest(); }
        self.redo.clear();
        self.sheets[sheet as usize].layout_edit = Some(layout);
        Ok(1)
    }

    pub fn set_tab_color(&mut self, sheet: u16, color: Option<u32>) -> Result<usize, String> {
        if self.structure_protected {
            return Err("The workbook structure is protected.".into());
        }
        let tab = self.sheets.get(sheet as usize).ok_or("No such sheet.")?;
        if tab.scenario.is_some() || color.is_some_and(|rgb| rgb > 0xffffff) {
            return Err("Choose a worksheet and an RGB colour.".into());
        }
        if color == tab.tab_color { return Ok(0); }
        self.undo.push(Step::TabColor { sheet, color: tab.tab_color });
        if self.undo.len() > MAX_UNDO_STEPS { self.undo.drop_oldest(); }
        self.redo.clear();
        self.sheets[sheet as usize].tab_color = color;
        Ok(1)
    }

    pub fn set_tab_hidden(&mut self, sheet: u16, hidden: bool) -> Result<usize, String> {
        if self.structure_protected {
            return Err("The workbook structure is protected.".into());
        }
        let tab = self.sheets.get(sheet as usize).ok_or("No such sheet.")?;
        if tab.scenario.is_some() {
            return Err("Use the scenario controls to change scenarios.".into());
        }
        if tab.tab_hidden == hidden { return Ok(0); }
        if hidden && !self.sheets.iter().enumerate().any(|(index, sh)| {
            index != sheet as usize && !sh.tab_hidden && sh.scenario.is_none()
        }) {
            return Err("Keep at least one worksheet visible.".into());
        }
        self.undo.push(Step::TabVisibility { sheet, hidden: tab.tab_hidden });
        if self.undo.len() > MAX_UNDO_STEPS { self.undo.drop_oldest(); }
        self.redo.clear();
        self.sheets[sheet as usize].tab_hidden = hidden;
        Ok(1)
    }

    // Only user-initiated appends belong in history. Importers use add_sheet
    // or add_default_sheet directly while constructing the original document.
    pub fn append_blank_sheets(&mut self, count: usize, name: &str) -> Result<usize, String> {
        if self.structure_protected { return Err("The workbook structure is protected.".into()); }
        let first = self.sheets.len();
        let name = name.trim();
        if count == 0 || count > MAX_SHEETS.saturating_sub(first + self.captures.len()) {
            return Err(format!("Choose at least one sheet and keep the workbook within {MAX_SHEETS} sheets."));
        }
        if !name.is_empty() {
            if count != 1 {
                return Err("Enter a name only when adding one sheet.".into());
            }
            Self::validate_sheet_name(name)?;
            self.add_sheet(name)?;
        } else {
            // Capacity was checked for the entire batch. Generated names skip
            // both worksheet and scenario titles.
            for _ in 0..count {
                self.add_default_sheet()?;
            }
        }
        self.undo.push(Step::AppendedSheets { first, removed: Vec::new() });
        if self.undo.len() > MAX_UNDO_STEPS { self.undo.drop_oldest(); }
        self.redo.clear();
        Ok(first)
    }

    pub fn add_default_sheet(&mut self) -> Result<u16, String> {
        let mut n = self.sheets.len() + 1;
        loop {
            let name = format!("Sheet{}", n);
            if self.sheet_index(&name).is_none() && !self.captures.iter().any(|s|s.name.eq_ignore_ascii_case(&name)) {
                return self.add_sheet(&name);
            }
            n += 1;
        }
    }

    pub fn define_name(&mut self, name: &str, area: Area) {
        let key = name.to_uppercase();
        if self.name_index.insert(key, area).is_none() {
            self.names.push((name.to_string(), area));
        }
    }

    fn check_range_name(&self, name: &str) -> Result<String, String> {
        let key = name.to_uppercase();
        if name.is_empty() || name.len()>255 || !name.chars().next().is_some_and(|c| c=='_' || c.is_alphabetic())
            || !name.chars().all(|c| c=='_' || c.is_alphanumeric()) || formula::parse_cell(name).is_some()
            || matches!(key.as_str(),"TRUE" | "FALSE") || formula::func_by_name(&key).is_some() {
            return Err("Start with a letter or underscore. Avoid cell addresses and function names.".into());
        }
        if self.local_databases.contains_key(&key) || self.database_range_names.iter().any(|n|n.to_uppercase()==key) {
            return Err("This name is already used by a database range.".into());
        }
        if self.name_last_sheet.contains_key(&key) || self.unsupported_names.contains(&key) || self.scoped_names.contains(&key) {
            return Err("This name is reserved by a local, multi-sheet or formula definition.".into());
        }
        Ok(key)
    }

    // Derive complete rectangles from one edge. Validate the entire batch
    // before registering a name or changing the history.
    pub fn heading_names(&self, a: Area, side: u32) -> Result<Vec<(String, Area)>, String> {
        if side > 3 || a.r1 > a.r2 || a.c1 > a.c2 {
            return Err("Select a rectangular range and one heading edge.".into());
        }
        self.check_editable(a.sheet, a.r2, a.c2)?;
        let horizontal = side < 2;
        if (horizontal && a.r1 == a.r2) || (!horizontal && a.c1 == a.c2) {
            return Err("Include both headings and data in the selection.".into());
        }
        let count = if horizontal {a.c2-a.c1+1} else {a.r2-a.r1+1};
        if count > 1024 { return Err("Choose at most 1,024 headings at once.".into()); }
        let mut names = Vec::new();
        let mut seen = BTreeSet::new();
        for i in 0..count {
            let (r,c,range) = match side {
                0 => (a.r1, a.c1+i, Area{r1:a.r1+1, c1:a.c1+i, c2:a.c1+i, ..a}),
                1 => (a.r2, a.c1+i, Area{r2:a.r2-1, c1:a.c1+i, c2:a.c1+i, ..a}),
                2 => (a.r1+i, a.c1, Area{c1:a.c1+1, r1:a.r1+i, r2:a.r1+i, ..a}),
                _ => (a.r1+i, a.c2, Area{c2:a.c2-1, r1:a.r1+i, r2:a.r1+i, ..a}),
            };
            let label = match self.value_at(a.sheet,r,c) {
                Value::Empty => continue,
                Value::Text(label) if label.trim().is_empty() => continue,
                Value::Text(label) => label,
                _ => return Err(format!("Use text for the heading at {}{}.",formula::col_name(c),r+1)),
            };
            let mut name: String = label.chars().map(|ch| if ch.is_alphanumeric() {ch} else {'_'}).collect();
            if name.starts_with(char::is_numeric) || formula::parse_cell(&name).is_some() {name.insert(0,'_');}
            let key = self.check_range_name(&name)?;
            if !seen.insert(key.clone()) {return Err(format!("More than one heading gives the name {name}."));}
            if self.name_index.contains_key(&key) {return Err(format!("{name} already exists. Rename the heading first."));}
            names.push((name,range));
        }
        if names.is_empty() {return Err("No text headings found on this edge.".into());}
        Ok(names)
    }

    pub fn create_heading_names(&mut self, a: Area, side: u32) -> Result<usize, String> {
        let names: Vec<_> = self.heading_names(a,side)?.into_iter().map(|(name,range)| {
            let edited = self.edited_names.contains(&name.to_uppercase());
            (name,range,edited)
        }).collect();
        let count = self.apply_heading_names(&names,false);
        self.undo.push(Step::HeadingNames {names, remove:true});
        if self.undo.len()>MAX_UNDO_STEPS {self.undo.drop_oldest();}
        self.redo.clear();
        Ok(count)
    }

    fn apply_heading_names(&mut self, names:&[(String,Area,bool)], remove:bool) -> usize {
        if remove {
            let keys: BTreeSet<_> = names.iter().map(|(name,_,_)|name.to_uppercase()).collect();
            self.names.retain(|(name,_)| !keys.contains(&name.to_uppercase()));
            for (name,_,edited) in names {
                let key = name.to_uppercase();
                self.name_index.remove(&key);
                if !edited {self.edited_names.remove(&key);}
            }
        } else {
            for (name,range,_) in names {
                self.define_name(name,*range);
                self.edited_names.insert(name.to_uppercase());
            }
        }
        self.rebind_names()
    }

    /// Paste names and addresses as text. An address beginning with "=" must
    /// never run as a formula when the list is opened or moved.
    pub fn paste_name_list(&mut self, sheet:u16, row:u32, col:u32) -> Result<usize,String> {
        let mut entries = Vec::new();
        for (name, range) in &self.names {
            let key = name.to_uppercase();
            if self.scoped_names.contains(&key) || self.name_last_sheet.contains_key(&key) { continue; }
            let Some(source) = self.sheets.get(range.sheet as usize) else {continue;};
            let mut address = String::from("=");
            formula::sheet_prefix(&source.name,true,&mut address);
            address.push_str(&format!(".${}${}",formula::col_name(range.c1),range.r1+1));
            if !range.is_cell() {
                address.push_str(&format!(":${}${}",formula::col_name(range.c2),range.r2+1));
            }
            entries.push((name.clone(),address));
            if entries.len()>10_000 {return Err("List up to 10,000 workbook names at a time.".into());}
        }
        if entries.is_empty() { return Err("Define a workbook name first.".into()); }
        if col>=MAX_COL-1 || row>MAX_ROW-entries.len() as u32 {
            return Err("Choose space for two columns and the full name list.".into());
        }
        let target = Area{sheet,r1:row,c1:col,r2:row+entries.len() as u32-1,c2:col+1};
        self.check_editable(sheet,target.r2,target.c2)?;
        self.check_array_edit(target)?;
        if self.merged_ranges(sheet).iter().any(|a|areas_overlap(*a,target)) ||
            !self.transfer_rules(target,None)?.is_empty() ||
            !self.notes_in_transfer(target,target,None)?.is_empty() ||
            (row..=target.r2).any(|r| self.filtered_row(sheet,r) ||
                self.cell(sheet,r,col).is_some() || self.cell(sheet,r,col+1).is_some()) {
            return Err("Choose two empty columns without merges, comments, validation or filtered rows.".into());
        }
        entries.sort_by(|a,b|crate::eval::collate(&a.0,&b.0,false));
        for (i,(name,address)) in entries.into_iter().enumerate() {
            let r = row+i as u32;
            for (c,text) in [(col,name),(col+1,address)] {
                self.record(sheet,r,c);
                self.store(sheet,r,c,Some(Cell::Text(text.into())));
                self.pending.push((sheet,r,c));
            }
        }
        Ok(self.finish_edit())
    }

    /// Resolve only the moves made after the definition. The edit log and
    /// history cursor already follow undo and redo for cells and lines.
    pub(crate) fn local_database_ranges(&self)->impl Iterator<Item=(&str,Area,bool)> {
        self.local_databases.values().filter_map(move |db| {
            let (lines,mut shifts,mut cuts)=db.history;
            let mut area=db.source;
            for i in lines..=self.line_ops.len() {
                loop {
                    while let Some(m)=self.range_cuts.get(cuts).filter(|m|m.after==i+shifts) {
                        cuts+=1;
                        if m.source.sheet==area.sheet && m.source.contains(area.r1,area.c1) &&
                            m.source.contains(area.r2,area.c2) {
                            area=Area {sheet:m.target.sheet,
                                r1:m.target.r1+(area.r1-m.source.r1),r2:m.target.r1+(area.r2-m.source.r1),
                                c1:m.target.c1+(area.c1-m.source.c1),c2:m.target.c1+(area.c2-m.source.c1)};
                        }
                    }
                    let Some((at,shift))=self.cell_shifts.get(shifts) else {break;};
                    if *at!=i {break;}
                    shifts+=1;
                    area=shift.map(area)?;
                }
                if let Some(op)=self.line_ops.get(i).filter(|op|op.sheet==area.sheet) {
                    if op.rows {(area.r1,area.r2)=op.span(area.r1,area.r2)?;}
                    else {(area.c1,area.c2)=op.span(area.c1,area.c2)?;}
                }
            }
            Some((db.name.as_str(),area,db.headings))
        })
    }

    pub fn define_database(&mut self,name:&str,source:Area,headings:bool)->Result<usize,String> {
        self.check_editable(source.sheet,source.r1,source.c1)?;
        self.check_editable(source.sheet,source.r2,source.c2)?;
        if source.r1>source.r2 || source.c1>source.c2 || (headings && source.r1==source.r2) {
            return Err("Select a rectangle with at least one data row.".into());
        }
        if self.structure_protected || self.sheets[source.sheet as usize].scenario.is_some() {
            return Err("Choose a worksheet in an unprotected workbook.".into());
        }
        let key=self.check_range_name(name)?;
        if self.named(name).is_some() || self.grid_filters.values().any(|f|f.criteria.as_ref().is_some_and(|c|c.name.to_uppercase()==key)) {
            return Err("Choose a name unused by workbook names and database ranges.".into());
        }
        if self.local_databases.len()>=1024 {return Err("Save and reopen before defining more database ranges.".into());}
        let history=(self.line_ops.len(),self.cell_shifts.len(),self.range_cuts.len());
        self.local_databases.insert(key.clone(),LocalDatabase{name:name.to_owned(),source,headings,history});
        self.undo.push(Step::DatabaseRange {key,previous:None});
        if self.undo.len()>MAX_UNDO_STEPS {self.undo.drop_oldest();}
        self.redo.clear();
        Ok(1)
    }

    // Change a workbook-scoped rectangle. Expressions and sheet-local names
    // remain in their original package and cannot be mistaken for these.
    pub fn set_range_name(&mut self, name: &str, next: Option<Area>) -> Result<usize,String> {
        let key = self.check_range_name(name)?;
        let before = self.named(name);
        if before.is_none() && next.is_none() { return Err("Choose an existing range name.".into()); }
        for area in before.into_iter().chain(next) {
            self.check_editable(area.sheet,area.r1,area.c1)?;
            self.check_editable(area.sheet,area.r2,area.c2)?;
            if area.r1>area.r2 || area.c1>area.c2 { return Err("Choose a rectangle.".into()); }
        }
        if before==next { return Ok(0); }
        let label = self.names.iter().find(|(n,_)| n.to_uppercase()==key)
            .map_or_else(||name.to_string(),|(n,_)|n.clone());
        let changed=self.edited_names.contains(&key);
        self.undo.push(Step::RangeName {name:label.clone(),previous:before,changed});
        if self.undo.len()>MAX_UNDO_STEPS { self.undo.drop_oldest(); }
        self.redo.clear();
        Ok(self.install_name(&label,next,true))
    }

    fn install_name(&mut self, name:&str, next:Option<Area>, changed:bool) -> usize {
        let key=name.to_uppercase();
        if changed { self.edited_names.insert(key.clone()); } else { self.edited_names.remove(&key); }
        self.names.retain(|(n,_)| n.to_uppercase()!=key);
        self.name_index.remove(&key);
        if let Some(range)=next { self.define_name(name,range); }
        self.rebind_names()
    }

    fn rebind_names(&mut self) -> usize {
        for i in 0..self.formulas.len() {
            if self.formulas[i].live {
                let missing = self.has_undefined_name(&self.formulas[i].expr);
                self.formulas[i].fixed_error = if missing { err::NO_NAME } else { 0 };
            }
        }
        self.rebuild_deps();
        self.recalc_all()
    }

    // Original cell-anchored drawings follow the interleaved operations.
    // An object on a deleted cell stays with the replacement cell.
    pub(crate) fn drawing_anchor(&self, sheet:u16, r:u32, c:u32) -> (u32,u32) {
        self.mapped_anchor(sheet,r,c,true).unwrap_or((r,c))
    }

    pub(crate) fn note_anchor(&self, sheet:u16, r:u32, c:u32) -> Option<(u32,u32)> {
        self.mapped_anchor(sheet,r,c,false)
    }

    fn mapped_anchor(&self, sheet:u16, mut r:u32, mut c:u32, retain:bool) -> Option<(u32,u32)> {
        let mut shifts=self.cell_shifts.iter().peekable();
        for index in 0..=self.line_ops.len() {
            while let Some(&&(position,shift))=shifts.peek() {
                if position!=index { break; }
                shifts.next();
                if !shift.includes(Area{sheet,r1:r,r2:r,c1:c,c2:c}) {continue;}
                let n=if shift.op.rows {&mut r} else {&mut c};
                *n=shift.op.index(*n).or_else(||retain.then_some(shift.op.at))?;
            }
            if let Some(op)=self.line_ops.get(index).filter(|line|line.sheet==sheet) {
                let n=if op.rows {&mut r} else {&mut c};
                *n=op.index(*n).or_else(||retain.then_some(op.at))?;
            }
        }
        Some((r,c))
    }

    pub fn named(&self, name: &str) -> Option<Area> {
        if self.name_index.is_empty() {
            return None;
        }
        self.name_index.get(&name.to_uppercase()).copied()
    }

    pub fn cell(&self, sheet: u16, row: u32, col: u32) -> Option<&Cell> {
        self.sheets.get(sheet as usize).and_then(|s| s.get(row, col))
    }

    pub fn cell_value(&self, cell: &Cell) -> Value {
        match cell {
            Cell::Num(n, Fmt::Bool) => Value::Bool(*n != 0.0),
            Cell::Num(n, _) => Value::Num(*n),
            Cell::Text(s) => Value::Text(s.clone()),
            Cell::Formula(f) => self.formulas[*f as usize].value.clone(),
        }
    }

    pub fn value_at(&self, sheet: u16, row: u32, col: u32) -> Value {
        match self.cell(sheet, row, col) {
            Some(c) => self.cell_value(c),
            None => Value::Empty,
        }
    }

    // Display text and a kind: n number, t text, b boolean, e error.
    pub fn display_cell(&self, cell: &Cell) -> (String, char) {
        match cell {
            Cell::Num(n, fmt) => {
                (value::format_num(*n, *fmt, self.null_date), if *fmt == Fmt::Bool { 'b' } else { 'n' })
            }
            Cell::Text(s) => (s.to_string(), 't'),
            Cell::Formula(f) => {
                let fc = &self.formulas[*f as usize];
                let kind = match &fc.value {
                    Value::Num(_) => {
                        if fc.fmt == Fmt::Bool {
                            'b'
                        } else {
                            'n'
                        }
                    }
                    Value::Bool(_) => 'b',
                    Value::Err(_) => 'e',
                    _ => 't',
                };
                (value::format_value(&fc.value, fc.fmt, self.null_date), kind)
            }
        }
    }

    pub fn formula_text(&self, f: &FCell, odf: bool) -> String {
        if let Some(src) = &f.src {
            return src.to_string();
        }
        let mut out = String::new();
        let expr = match &f.expr {
            Expr::Func(formula::F::Index, args) if self.evaluated_array_at(f.sheet, f.row, f.col).is_some() => &args[0],
            expr => expr,
        };
        formula::print(expr, odf, &|i| self.sheets.get(i as usize).map(|s| s.name.clone()).unwrap_or_default(), &mut out);
        out
    }

    // The text a user would type to produce this cell.
    /// Resolve a direct STYLE name without evaluating the formula a second time.
    pub(crate) fn formula_style(&self, cell:&Cell)->Option<&str> {
        let Cell::Formula(i)=cell else {return None};
        fn direct(expr:&Expr)->Option<&str>{
            match expr {
                Expr::Func(formula::F::Style,args) if args.len()==1 => match &args[0]{
                    Expr::Str(value) if !value.is_empty() && !value.chars().any(char::is_control)=>Some(value),
                    _=>None,
                },
                Expr::Bin(_,a,b)=>direct(b).or_else(||direct(a)),
                Expr::Paren(e)=>direct(e),
                _=>None,
            }
        }
        direct(&self.formulas[*i as usize].expr)
    }

    pub fn input_text(&self, sheet: u16, row: u32, col: u32) -> String {
        self.cell_input_text(sheet, self.cell(sheet, row, col))
    }

    pub(crate) fn cell_input_text(&self, sheet: u16, cell: Option<&Cell>) -> String {
        match cell {
            None => String::new(),
            Some(Cell::Num(n, fmt)) => match fmt {
                Fmt::General | Fmt::Currency => n.to_string(),
                Fmt::Percent => format!("{}%", value::fmt_general(n * 100.0)),
                Fmt::DateTime => value::fmt_datetime(*n, self.null_date, ' '),
                _ => value::format_num(*n, *fmt, self.null_date),
            },
            Some(Cell::Text(s)) => {
                let as_typed = matches!(self.classify(sheet, s), Input::Text(t) if &*t == &**s);
                if as_typed {
                    s.to_string()
                } else {
                    format!("'{}", s)
                }
            }
            Some(Cell::Formula(f)) => format!("={}", self.formula_text(&self.formulas[*f as usize], false)),
        }
    }

    pub fn compile(&self, body: &str, odf: bool) -> Result<Expr, u16> {
        formula::parse(body, odf, &|name| self.sheet_index(name))
    }

    // Formula-entry rule: '=' always starts a formula; '+' and '-' start one only
    // when the text is not a number and compiles to something meaningful.
    pub fn classify(&self, _sheet: u16, text: &str) -> Input {
        if text.is_empty() {
            return Input::Empty;
        }
        if let Some(rest) = text.strip_prefix('\'') {
            return if rest.is_empty() { Input::Text(text.into()) } else { Input::Text(rest.into()) };
        }
        let first = text.as_bytes()[0];
        if first == b'=' {
            if text.len() == 1 {
                return Input::Text(text.into());
            }
            return match self.compile(&text[1..], false) {
                Ok(e) => Input::Formula(e, None),
                Err(code) => Input::Formula(Expr::Err(code), Some(text[1..].into())),
            };
        }
        if let Some((n, fmt)) = value::recognise(text, self.null_date) {
            return Input::Num(n, fmt);
        }
        if first == b'+' || first == b'-' {
            // A leading sign makes a formula only if the text compiles without any error.
            if let Ok(e) = self.compile(text, false) {
                let mut broken = false;
                e.walk(&mut |x| {
                    broken |= match x {
                        Expr::Name(n) => self.named(n).is_none(),
                        Expr::Unknown(..) | Expr::Unsupported(_) | Expr::Err(_) => true,
                        _ => false,
                    }
                });
                let text_only = matches!(&e, Expr::Neg(x) | Expr::Plus(x) if matches!(**x, Expr::Str(_)));
                if !broken && !text_only {
                    return Input::Formula(e, None);
                }
            }
        }
        Input::Text(text.into())
    }

    pub(crate) fn resolve(&self, r: &CRef, home: u16) -> Option<u16> {
        let s = if r.sheet == SAME_SHEET { home as i32 } else { r.sheet };
        if s >= 0 && (s as usize) < self.sheets.len() {
            Some(s as u16)
        } else {
            None
        }
    }

    pub fn area(&self, a: &CRef, b: &CRef, home: u16) -> Option<Area> {
        if (a.flags | b.flags) & (formula::BAD_COL | formula::BAD_ROW) != 0 {
            return None;
        }
        let sheet = self.resolve(a, home)?;
        Some(Area {
            sheet,
            r1: a.row.min(b.row),
            c1: a.col.min(b.col),
            r2: a.row.max(b.row),
            c2: a.col.max(b.col),
        })
    }

    pub(crate) fn pivot_at(&self, anchor:Area)->Option<(Area,[&str;3])>{
        let contains=|area:Area|area.sheet==anchor.sheet && area.contains(anchor.r1,anchor.c1);
        for edit in self.resized_pivots.values() {
            if let Some(p)=&edit.created {
                if contains(edit.area) {
                    return Some((edit.area,[&p.headings[0],&p.headings[1],&p.headings[2]]));
                }
            }
        }
        for (name,area,headings) in &self.pivot_lookups {
            let current=self.resized_pivots.get(name).map_or(*area,|p|p.area);
            if contains(current) && !self.line_ops.iter().any(|op|op.sheet==current.sheet) {
                return Some((current,[&headings[0],&headings[1],&headings[2]]));
            }
        }
        None
    }

    fn collect_refs(&self, e: &Expr, home: u16, out: &mut Vec<Area>) {
        match e {
            Expr::Ref(r) => out.extend(self.area(r, r, home)),
            Expr::Range(a, b) => {
                if let (Some(area), Some(last)) = (self.area(a, b, home), self.resolve(b, home)) {
                    for sheet in area.sheet.min(last)..=area.sheet.max(last) {
                        out.push(Area { sheet, ..area });
                    }
                }
            }
            Expr::Name(n) => {
                if let Some(area) = self.named(n) {
                    let last = self.name_last_sheet.get(&n.to_uppercase()).copied().unwrap_or(area.sheet);
                    for sheet in area.sheet.min(last)..=area.sheet.max(last) {
                        out.push(Area { sheet, ..area });
                    }
                }
            }
            Expr::Neg(x) | Expr::Plus(x) | Expr::Percent(x) | Expr::Paren(x) => self.collect_refs(x, home, out),
            Expr::Bin(_, a, b) => {
                self.collect_refs(a, home, out);
                self.collect_refs(b, home, out);
            }
            Expr::RangeOp(a, b) => {
                let start = out.len();
                self.collect_refs(a, home, out);
                self.collect_refs(b, home, out);
                // The operator spans everything between its operands.
                if let Some(first) = out.get(start).copied() {
                    if out[start..].iter().all(|x| x.sheet == first.sheet) {
                        let span = out[start..].iter().fold(first, |s, x| Area {
                            sheet: s.sheet,
                            r1: s.r1.min(x.r1),
                            c1: s.c1.min(x.c1),
                            r2: s.r2.max(x.r2),
                            c2: s.c2.max(x.c2),
                        });
                        out.truncate(start);
                        out.push(span);
                    }
                }
            }
            Expr::Func(formula::F::GetPivotData,args)=>{
                for arg in args {self.collect_refs(arg,home,out);}
                if let Some(Expr::Ref(r)|Expr::Range(r,_))=args.get(1) {
                    if let Some((area,_))=self.area(r,r,home).and_then(|a|self.pivot_at(a)){out.push(area);}
                }
            }
            Expr::Func(_, args) | Expr::Unknown(_, args) => {
                for a in args {
                    self.collect_refs(a, home, out);
                }
            }
            _ => {}
        }
    }

    fn register(&mut self, f: u32) {
        let refs = std::mem::take(&mut self.formulas[f as usize].refs);
        for a in refs.iter() {
            if a.is_cell() {
                self.cell_deps.entry(cell_key(a.sheet, a.r1, a.c1))
                    .and_modify(|ids| ids.add(f))
                    .or_insert(Dependents::One(f));
                continue;
            }
            let sh = &mut self.sheets[a.sheet as usize];
            let id = sh.listeners.len() as u32;
            sh.listeners.push(Listener { area: *a, formula: f });
            let (br1, br2, bc1, bc2) = (a.r1 >> 7, a.r2 >> 7, a.c1 >> 4, a.c2 >> 4);
            if (br2 - br1 + 1) as u64 * (bc2 - bc1 + 1) as u64 > WIDE_BUCKETS {
                sh.wide.push(id);
            } else {
                for br in br1..=br2 {
                    for bc in bc1..=bc2 {
                        sh.buckets.entry((br as u64) << 16 | bc as u64).or_default().push(id);
                    }
                }
            }
        }
        self.formulas[f as usize].refs = refs;
    }

    fn unregister(&mut self, f: u32) {
        let refs = std::mem::take(&mut self.formulas[f as usize].refs);
        for a in refs.iter() {
            if a.is_cell() {
                let key = cell_key(a.sheet, a.r1, a.c1);
                match self.cell_deps.get_mut(&key) {
                    Some(Dependents::One(id)) if *id == f => {
                        self.cell_deps.remove(&key);
                    }
                    Some(Dependents::Many(ids)) => {
                        if let Some(index) = ids.iter().position(|&id| id == f) {
                            ids.swap_remove(index);
                            if ids.len() == 1 {
                                let remaining = ids[0];
                                self.cell_deps.insert(key, Dependents::One(remaining));
                            }
                        }
                    }
                    _ => {}
                }
                continue;
            }
            let sh = &mut self.sheets[a.sheet as usize];
            let Sheet { listeners, buckets, wide, .. } = sh;
            let ids = buckets.get(&bucket_key(a.r1, a.c1)).map(|v| v.as_slice()).unwrap_or(&[]);
            for &id in ids.iter().chain(wide.iter()) {
                let l = &mut listeners[id as usize];
                if l.formula == f && l.area == *a {
                    l.formula = NO_FORMULA;
                    break;
                }
            }
        }
    }

    fn drop_formula(&mut self, f: u32) {
        self.volatile.remove(&f);
        self.unregister(f);
        let fc = &mut self.formulas[f as usize];
        fc.live = false;
        fc.state = CLEAN;
        fc.expr = Expr::Missing;
        fc.value = Value::Empty;
        fc.cached = None;
        fc.src = None;
        self.free.push(f);
    }

    fn column_mut(&mut self, sheet: u16, col: u32) -> &mut Column {
        let cols = &mut self.sheets[sheet as usize].cols;
        if cols.len() <= col as usize {
            cols.resize_with(col as usize + 1, Column::default);
        }
        &mut cols[col as usize]
    }

    fn store(&mut self, sheet: u16, row: u32, col: u32, cell: Option<Cell>) {
        let old = match cell {
            Some(c) => self.column_mut(sheet, col).set(row, c),
            None => self.sheets[sheet as usize].cols.get_mut(col as usize).and_then(|c| c.remove(row)),
        };
        if let Some(Cell::Formula(f)) = old {
            self.drop_formula(f);
        }
    }

    pub fn put_value(&mut self, sheet: u16, row: u32, col: u32, cell: Cell) {
        self.store(sheet, row, col, Some(cell));
    }

    pub fn put_formula(
        &mut self,
        sheet: u16,
        row: u32,
        col: u32,
        expr: Expr,
        src: Option<Box<str>>,
        fmt: Fmt,
        cached: Option<Value>,
    ) {
        let mut refs = Vec::new();
        self.collect_refs(&expr, sheet, &mut refs);
        let fixed_error = if self.has_undefined_name(&expr) { err::NO_NAME } else { 0 };
        let volatile = expr.is_volatile();
        let fc = FCell {
            expr,
            value: Value::Empty,
            cached,
            src,
            refs: refs.into_boxed_slice(),
            sheet,
            row,
            col,
            fmt,
            touched: false,
            fixed_error,
            state: DIRTY,
            circular: false,
            live: true,
        };
        let f = match self.free.pop() {
            Some(f) => {
                self.formulas[f as usize] = fc;
                f
            }
            None => {
                self.formulas.push(fc);
                self.formulas.len() as u32 - 1
            }
        };
        self.store(sheet, row, col, Some(Cell::Formula(f)));
        if volatile {
            self.volatile.insert(f);
        }
        self.register(f);
        self.dirty.push(f);
    }

    pub(crate) fn evaluated_array_at(&self, sheet: u16, row: u32, col: u32) -> Option<Area> {
        self.native_arrays.iter().find(|array| {
            array.evaluated && array.area.sheet == sheet && array.area.contains(row, col)
        }).map(|array| array.area)
    }

    pub(crate) fn check_array_edit(&self, target: Area) -> Result<(), String> {
        if self.native_arrays.iter().any(|array| areas_overlap(array.area, target)) {
            return Err("This edit would change part of a native array formula.".into());
        }
        Ok(())
    }

    fn formula_context(&self, fc: &FCell) -> Ctx<'_> {
        let matrix = self.evaluated_array_at(fc.sheet, fc.row, fc.col);
        Ctx {
            wb: self, sheet: fc.sheet,
            row: matrix.map_or(fc.row, |area| area.r1),
            col: matrix.map_or(fc.col, |area| area.c1),
        }
    }

    // Sheet-wide actions always use check_editable. Only content edits can
    // use the narrower, explicitly unlocked rectangles in an imported ODS.
    pub(crate) fn check_input_cell(&self, sheet: u16, row: u32, col: u32) -> Result<(), String> {
        let sh = self.sheets.get(sheet as usize).ok_or("No such sheet.")?;
        if sh.protected && row < MAX_ROW && col < MAX_COL {
            // Import appends row runs in sheet order, with sorted columns.
            let at = sh.input_areas().partition_point(|a| a.r2 < row || (a.r1 <= row && a.c2 < col));
            if sh.input_areas().get(at).is_some_and(|a| a.contains(row, col)) { return Ok(()); }
        }
        self.check_editable(sheet, row, col)
    }

    pub(crate) fn check_input_range(&self, area:Area) -> Result<(),String> {
        let sh = self.sheets.get(area.sheet as usize).ok_or("No such sheet.")?;
        if !sh.protected { return self.check_editable(area.sheet,area.r2,area.c2); }
        if area.r1>area.r2 || area.c1>area.c2 || area.r2>=MAX_ROW || area.c2>=MAX_COL ||
            u64::from(area.r2-area.r1+1)*u64::from(area.c2-area.c1+1)>100_000 {
            return Err("Select up to 100,000 unlocked cells.".into());
        }
        for r in area.r1..=area.r2 {
            for c in area.c1..=area.c2 { self.check_input_cell(area.sheet,r,c)?; }
        }
        Ok(())
    }

    pub(crate) fn check_editable(&self, sheet: u16, row: u32, col: u32) -> Result<(), String> {
        let sh = self.sheets.get(sheet as usize).ok_or("No such sheet.")?;
        if row >= MAX_ROW || col >= MAX_COL {
            return Err("That cell is outside the sheet.".to_string());
        }
        if sh.protected {
            return Err(format!("Sheet \"{}\" is protected; nothing was changed.", sh.name));
        }
        Ok(())
    }

    // Stores typed input without recalculating; call `finish_edit` afterwards.
    /// Place a native ODS array. Its members share the anchor expression and recalculate live.
    /// Preflight the entire target before writing so a collision cannot partially fill it.
    pub fn fill_matrix(&mut self, sheet: u16, row: u32, col: u32, text: &str) -> Result<usize, String> {
        self.write_matrix(sheet,row,col,text,None)
    }

    pub fn replace_matrix(&mut self,old:Area,text:&str)->Result<usize,String> {
        let block=self.evaluated_array_at(old.sheet,old.r1,old.c1)
            .filter(|a|(a.r1,a.c1,a.r2,a.c2)==(old.r1,old.c1,old.r2,old.c2))
            .ok_or("Select one complete live array formula before editing it.")?;
        self.write_matrix(block.sheet,block.r1,block.c1,text,Some(block))
    }

    fn write_matrix(&mut self,sheet:u16,row:u32,col:u32,text:&str,replacing:Option<Area>)->Result<usize,String> {
        self.check_editable(sheet, row, col)?;
        let source = text.strip_prefix('=').ok_or("Enter a matrix formula beginning with =.")?;
        let expr = self.compile(source, false).map_err(|e| value::err_string(e))?;
        if !Ctx::is_native_matrix_expression(&expr) {
            return Err("Enter a matrix expression or a sheet range.".into());
        }
        let ctx = Ctx { wb: self, sheet, row, col };
        let matrix = ctx.native_matrix(&expr).map_err(value::err_string)?;
        let height = matrix.len() as u32;
        let width = matrix[0].len() as u32;
        if height as usize * width as usize > MAX_NATIVE_ARRAY_CELLS {
            return Err(format!("A native array can contain up to {} live result cells.", MAX_NATIVE_ARRAY_CELLS));
        }
        if row + height > MAX_ROW || col + width > MAX_COL {
            return Err("The matrix result extends beyond the sheet.".into());
        }
        let result=Area{sheet,r1:row,c1:col,r2:row+height-1,c2:col+width-1};
        if let Some(old)=replacing {
            if self.native_arrays.iter().any(|other|areas_overlap(other.area,result) &&
                (other.area.r1,other.area.c1)!=(old.r1,old.c1)) {
                return Err("The new result would overlap another array.".into());
            }
            if self.merged_ranges(sheet).iter().any(|m|areas_overlap(*m,result)) {
                return Err("The new result would overlap merged cells.".into());
            }
        } else {self.check_array_edit(result)?;}
        let mut refs = Vec::new();
        self.collect_refs(&expr, sheet, &mut refs);
        Self::collect_computed_ranges(&expr, &ctx, &mut refs);
        if refs.iter().any(|a| a.sheet == sheet && a.r1 < row + height && a.r2 >= row
            && a.c1 < col + width && a.c2 >= col)
        {
            return Err("The result would overwrite a referenced cell.".into());
        }
        if let Some(old)=replacing {
            if refs.iter().any(|a|areas_overlap(*a,old)) {
                return Err("The formula refers to the array being replaced.".into());
            }
        }
        for r in row..row + height {
            for c in col..col + width {
                if self.cell(sheet, r, c).is_some() && !replacing.is_some_and(|old|old.contains(r,c)) {
                    return Err("Clear the matrix output area before filling it.".into());
                }
            }
        }
        let before = self.native_arrays.clone();
        // No writes until the replacement is fully checked. Record each
        // cell once, including members left behind by a smaller result.
        if let Some(old)=replacing {
            self.native_arrays.retain(|a|!areas_overlap(a.area,old));
            for r in old.r1..=old.r2 {
                for c in old.c1..=old.c2 {
                    if result.contains(r,c) {continue;}
                    self.record(sheet,r,c);
                    self.store(sheet,r,c,None);
                    self.pending.push((sheet,r,c));
                }
            }
        }
        self.native_arrays.push(NativeArray {
            area: Area { sheet, r1: row, c1: col, r2: row + height - 1, c2: col + width - 1 },
            evaluated: true,
        });
        let format = Ctx::native_matrix_format(&expr);
        for r in 0..height {
            for c in 0..width {
                let cell_row = row + r;
                let cell_col = col + c;
                let formula = Expr::Func(formula::F::Index, vec![
                    expr.clone(), Expr::Num((r + 1) as f64), Expr::Num((c + 1) as f64),
                ]);
                self.record(sheet, cell_row, cell_col);
                self.put_formula(sheet, cell_row, cell_col, formula, None, format, None);
                self.pending.push((sheet, cell_row, cell_col));
            }
        }
        Ok(self.finish_cells(Some(before)))
    }

    // Sets a cell without recalculating or closing the undo step. Use `finish_edit` afterwards.
    pub(crate) fn replace_for_copy(&mut self, sheet:u16, row:u32, col:u32, expr:Expr, fmt:Fmt) -> Result<(),String>{
        self.check_editable(sheet,row,col)?;
        self.check_array_edit(Area {sheet,r1:row,c1:col,r2:row,c2:col})?;
        self.record(sheet,row,col);
        self.put_formula(sheet,row,col,expr,None,fmt,None);
        self.pending.push((sheet,row,col));
        Ok(())
    }

    pub fn set_deferred(&mut self, sheet: u16, row: u32, col: u32, text: &str) -> Result<(), String> {
        self.check_input_cell(sheet, row, col)?;
        self.check_array_edit(Area { sheet, r1: row, c1: col, r2: row, c2: col })?;
        self.record(sheet, row, col);
        match self.classify(sheet, text) {
            Input::Empty => self.store(sheet, row, col, None),
            Input::Num(n, fmt) => {
                // A cell already shown as a date, currency or the like keeps that format.
                let kept = match self.cell(sheet, row, col) {
                    Some(Cell::Num(_, old)) if *old != Fmt::General => *old,
                    _ => fmt,
                };
                self.store(sheet, row, col, Some(Cell::Num(n, kept)))
            }
            Input::Text(s) => self.store(sheet, row, col, Some(Cell::Text(s))),
            Input::Formula(expr, src) => {
                let fmt = result_fmt(&expr);
                self.put_formula(sheet, row, col, expr, src, fmt, None);
            }
        }
        self.pending.push((sheet, row, col));
        Ok(())
    }

    fn check_group_target(&self, area:Area) -> Result<FxMap<u64,Rc<ValidationRule>>,String> {
        self.check_input_range(area)?;
        let sh=&self.sheets[area.sheet as usize];
        if sh.tab_hidden || sh.scenario.is_some() {
            return Err("Select visible worksheets only.".into());
        }
        if (area.r1..=area.r2).any(|r|self.filtered_row(area.sheet,r)) {
            return Err(format!("{} has a filtered row in this selection.",sh.name));
        }
        self.check_array_edit(area)?;
        if self.merged_ranges(area.sheet).iter().any(|m|areas_overlap(area,*m)) {
            return Err(format!("{} has a merged cell here. Edit it separately.",sh.name));
        }
        self.transfer_rules(area,None)
    }

    fn group_list_range(&self, definition:&ValidationRule, imported:bool,
        sheet:u16, row:u32, col:u32)->Option<Area> {
        let rule=definition.condition.as_str();
        let current;
        let moved;
        let condition=if imported {
            current=crate::ods::renamed_formula(rule,self);
            moved=crate::ods::map_list_history(&current,self,&self.line_ops,&self.cell_shifts,&self.range_cuts);
            moved.as_deref().unwrap_or(&current)
        } else {rule};
        let value=condition.strip_prefix("cell-content-is-in-list(")?.strip_suffix(')')?.trim();
        let Some(addr)=value.strip_prefix('[').and_then(|s|s.strip_suffix(']')) else {
            return self.named(value);
        };
        let (a,b)=formula::parse_odf_address(addr,&|name|self.sheet_index(name))?;
        let fixed=formula::ABS_ROW|formula::ABS_COL;
        if a.sheet==SAME_SHEET && b.sheet==SAME_SHEET {
            if a.flags & b.flags & fixed==fixed {return self.area(&a,&b,sheet);}
            let (owner,br,bc)=definition.base?;
            if owner!=sheet || (imported && (!self.line_ops.is_empty() ||
                !self.cell_shifts.is_empty() || !self.range_cuts.is_empty())) {return None;}
            // A mixed reference may keep the column fixed but change rows.
            let expression=Expr::Range(a,b);
            let Expr::Range(first,last)=formula::shifted(&expression,
                i64::from(row)-i64::from(br),i64::from(col)-i64::from(bc)) else {return None};
            return self.area(&first,&last,sheet);
        }
        if a.flags & b.flags & fixed!=fixed {return None;}
        crate::ods::list_source(self,condition)
    }

    fn group_entry_rule<'a>(&'a self,sheet:u16,assigned:&'a ValidationRule) -> Result<&'a ValidationRule,String> {
        let rule=match assigned.original_name.as_deref() {
            Some(name)=>self.saved_entry_rules.get(name).map(|r|r.as_ref()),
            None=>Some(assigned),
        };
        rule.filter(|rule|rule.alert!=ValidationAlert::Disabled).ok_or_else(||
            format!("{} has a validation rule here. Edit it separately.",self.sheets[sheet as usize].name))
    }

    fn fixed_group_check(&self,sheet:u16,row:u32,col:u32,text:&str,rule:&ValidationRule)
        ->Option<Result<(),String>>
    {
        if let Some((whole,op,first,last))=rule.fixed_numeric() {
            Some(self.check_input_in_numeric_bounds(sheet,row,col,text,first,last,whole,rule.allow_empty,op))
        } else {
            let items=rule.fixed_choices()?;
            Some(self.check_input_in_literal_list(sheet,row,col,text,&items,rule.allow_empty))
        }
    }

    fn group_bound(&self, at:Area, origin:(u32,u32), operand:&str)->Result<f64,String> {
        let invalid="This validation limit needs a separate check.";
        if let Ok(n)=operand.parse::<f64>() {return n.is_finite().then_some(n).ok_or_else(||invalid.into());}
        let parsed=self.compile(operand,true).map_err(|_|invalid)?;
        if parsed.has_unsupported() || parsed.is_volatile() {return Err(invalid.into());}
        let expression=formula::shifted(&parsed,i64::from(at.r1)-i64::from(origin.0),
            i64::from(at.c1)-i64::from(origin.1));
        let context=Ctx{wb:self,sheet:at.sheet,row:at.r1,col:at.c1};
        let value=match context.eval(&expression) {
            crate::eval::Arg::V(value)=>value,
            crate::eval::Arg::R(area) if area.is_cell()=>self.value_at(area.sheet,area.r1,area.c1),
            _=>return Err(invalid.into()),
        };
        match value {
            Value::Empty=>Ok(0.),
            Value::Num(n) if n.is_finite()=>Ok(n),
            Value::Bool(b)=>Ok(b as u8 as f64),
            _=>Err(invalid.into()),
        }
    }

    fn group_issue(&self,sheet:u16,rule:&ValidationRule,reason:&str)->String {
        let message=if rule.message.is_empty() {reason} else {&rule.message};
        let title=if rule.title.is_empty() {String::new()} else {format!(" — {}",rule.title)};
        format!("{}{} — {}",self.sheets[sheet as usize].name,title,message)
    }

    /// Check the complete group before showing any advisory prompt. A Stop
    /// on a later sheet vetoes the proposal without asking for an override.
    pub(crate) fn group_advice(&self,sheets:&[u16],row:u32,col:u32,text:&str)
        ->Result<Vec<(bool,String,String)>,String>
    {
        if sheets.len()<2 || sheets.len()>self.sheets.len() || sheets.windows(2).any(|w|w[0]>=w[1]) {
            return Err("Select at least two distinct sheets in tab order.".into());
        }
        self.entry_advice(sheets,row,col,text)
    }

    /// Recording a validated value uses the same trial and alerts as a
    /// grouped entry, without weakening the group command's selection rule.
    pub(crate) fn recorded_advice(&self,sheet:u16,row:u32,col:u32,text:&str)
        ->Result<Vec<(bool,String,String)>,String>
    {
        self.entry_advice(&[sheet],row,col,text)
    }

    fn entry_advice(&self,sheets:&[u16],row:u32,col:u32,text:&str)
        ->Result<Vec<(bool,String,String)>,String>
    {
        let mut trial=None;
        let mut advice=Vec::new();
        for &sheet in sheets {
            let area=Area {sheet,r1:row,c1:col,r2:row,c2:col};
            let sh=self.sheets.get(sheet as usize).ok_or("No such sheet.")?;
            for assigned in self.check_group_target(area)?.values() {
                let unsupported=||format!("{} has a validation rule here. Edit it separately.",sh.name);
                let rule=self.group_entry_rule(sheet,assigned)?;
                if text.starts_with('=') {return Err(unsupported());}
                let result=if let Some(result)=rule.check_text_length(text) {
                    result
                } else if let Some(result)=self.fixed_group_check(sheet,row,col,text,rule) {
                    result
                } else if let Some((kind,comparison))=rule.condition.split_once(" and ")
                    .filter(|(kind,_)|matches!(kind.trim(),"cell-content-is-whole-number()" |
                        "cell-content-is-decimal-number()" | "cell-content-is-date()" | "cell-content-is-time()")) {
                    let kind=kind.trim();
                    let date=kind=="cell-content-is-date()";
                    let time=kind=="cell-content-is-time()";
                    let whole=kind=="cell-content-is-whole-number()";
                    let (op,first,last)=ValidationRule::comparison_parts(comparison).ok_or_else(unsupported)?;
                    if text.is_empty() && rule.allow_empty {continue;}
                    let (owner,br,bc)=rule.base.ok_or_else(unsupported)?;
                    let imported=assigned.original_name.is_some();
                    if owner!=sheet || (imported && (!self.line_ops.is_empty() ||
                        !self.cell_shifts.is_empty() || !self.range_cuts.is_empty())) {return Err(unsupported());}
                    if trial.is_none() {
                        let mut proposed=self.grouped_trial()?;
                        for &target in sheets {proposed.set_deferred(target,row,col,text)?;}
                        proposed.finish_edit();
                        trial=Some(proposed);
                    }
                    let proposed=trial.as_ref().unwrap();
                    if proposed.live_formulas().any(|f|f.expr.is_volatile()) {return Err(unsupported());}
                    let bound=|s:&str| {
                        let value=if imported {crate::ods::renamed_formula(s,self)} else {s.to_string()};
                        proposed.group_bound(area,(br,bc),&value)
                    };
                    let first=bound(first)?;
                    let last=if last.is_empty() {None} else {Some(bound(last)?)};
                    let failure=if date {"Enter a date within the allowed bounds."}
                        else if time {"Enter a time within the allowed bounds."}
                        else {"Enter a number within the allowed bounds."};
                    let valid=match self.classify(sheet,text) {
                        Input::Num(n,format)=>{
                            let shape=if date {
                                matches!(format,Fmt::Date) && text.len()==10 && text.trim()==text
                            } else if time {
                                let parts=text.split(':').collect::<Vec<_>>();
                                matches!(format,Fmt::Time) && n>=0. && n<1. && (2..=3).contains(&parts.len()) &&
                                    parts.iter().enumerate().all(|(i,s)|s.bytes().all(|b|b.is_ascii_digit()) &&
                                        (s.len()==2 || i==0 && s.len()==1))
                            } else {!whole || n.fract()==0.0};
                            shape && op.accepts(n,first,last)
                        }
                        _=>false,
                    };
                    if valid {Ok(())} else {Err(failure.into())}
                } else if let Some(expr)=rule.condition.strip_prefix("is-true-formula(")
                    .and_then(|s|s.strip_suffix(')')) {
                    if text.is_empty() && rule.allow_empty {continue;}
                    let imported=assigned.original_name.is_some();
                    if imported && (rule.base.is_none() || !self.line_ops.is_empty() ||
                        !self.cell_shifts.is_empty() || !self.range_cuts.is_empty()) {
                        return Err(unsupported());
                    }
                    if rule.base.is_some_and(|(origin,_,_)|origin!=sheet) {return Err(unsupported());}
                    if trial.is_none() {
                        let mut proposed=self.grouped_trial()?;
                        for &target in sheets {proposed.set_deferred(target,row,col,text)?;}
                        proposed.finish_edit();
                        trial=Some(proposed);
                    }
                    let origin=rule.base.map_or((row,col),|(_,r,c)|(r,c));
                    let current;
                    let expr=if imported {
                        current=crate::ods::renamed_formula(expr,self);
                        &current
                    } else {expr};
                    let proposed=trial.as_ref().unwrap();
                    if proposed.live_formulas().any(|f|f.expr.is_volatile()) {
                        return Err("Use separate entry when validation depends on changing formulas.".into());
                    }
                    if proposed.predicate_holds(area,expr,origin)? {Ok(())}
                    else {Err("The validation formula must return TRUE.".into())}
                } else if let Some(list)=self.group_list_range(rule,assigned.original_name.is_some(),sheet,row,col) {
                    if sheets.contains(&list.sheet) && list.contains(row,col) {
                        return Err(format!("{} uses a list containing a group destination. Edit it separately.",sh.name));
                    }
                    if trial.is_none() {
                        if self.cell_count()>250_000 || self.formulas.len()>250_000 {
                            return Err("Use individual entry to check a list in this large workbook.".into());
                        }
                        let mut proposed=self.calculation_copy();
                        for &target in sheets {proposed.set_deferred(target,row,col,text)?;}
                        proposed.finish_edit();
                        trial=Some(proposed);
                    }
                    trial.as_ref().unwrap().check_input_in_range_list(sheet,row,col,text,list,rule.allow_empty)
                } else {return Err(unsupported());};
                if let Err(reason)=result {
                    if rule.alert==ValidationAlert::Stop || !matches!(reason.as_str(),
                        "Enter a date within the allowed bounds." | "Enter a time within the allowed bounds." |
                        "Enter a number within the allowed bounds." | "Enter a value from the allowed list." |
                        "Enter a value from the allowed range." | "Enter text of an allowed length." |
                        "The validation formula must return TRUE.") {
                        return Err(self.group_issue(sheet,rule,&reason));
                    }
                    let warning=rule.alert==ValidationAlert::Warning;
                    let title=if rule.title.is_empty() {
                        if warning {"Validation warning"} else {"Validation information"}
                    } else {&rule.title};
                    let message=if rule.message.is_empty() {reason} else {rule.message.clone()};
                    advice.push((warning,format!("{} — {title}",sh.name),message));
                }
            }
        }
        Ok(advice)
    }

    fn grouped_trial(&self)->Result<Self,String> {
        if self.cell_count()>250_000 || self.formulas.len()>250_000 {
            return Err("Edit validated cells separately in this large workbook.".into());
        }
        if self.live_formulas().any(|f|f.expr.is_volatile()) {
            return Err("Use values or edit these cells separately when formulas can change during validation.".into());
        }
        Ok(self.calculation_copy())
    }

    fn group_result(&self,sheet:u16,r:u32,c:u32)->Result<String,String> {
        match self.value_at(sheet,r,c) {
            Value::Empty=>Ok(String::new()),
            Value::Num(n) if n.is_finite()=>Ok(n.to_string()),
            Value::Text(text)=>Ok(format!("'{text}")),
            _=>Err(format!("Check the formula result at {}.{}{} before filling.",self.sheets[sheet as usize].name,
                formula::col_name(c),r+1)),
        }
    }

    /// Copy contents at identical coordinates. Snapshot values once, including
    /// blanks, so no destination can influence a later one during the fill.
    pub fn fill_sheets(&mut self, src:Area, targets:&[u16], values:bool, skip_empty:bool) -> Result<usize,String> {
        if targets.is_empty() || targets.len()>=self.sheets.len() || targets.contains(&src.sheet) ||
            targets.windows(2).any(|pair|pair[0]>=pair[1]) {
            return Err("Select at least one other worksheet in tab order.".into());
        }
        let sh=self.sheets.get(src.sheet as usize).ok_or("No source sheet.")?;
        if sh.tab_hidden || sh.scenario.is_some() || src.r1>src.r2 || src.c1>src.c2 ||
            src.r2>=MAX_ROW || src.c2>=MAX_COL ||
            u64::from(src.r2-src.r1+1)*u64::from(src.c2-src.c1+1)*targets.len() as u64>100_000 {
            return Err("Select a visible range and fill up to 100,000 destination cells.".into());
        }
        self.check_array_edit(src)?;
        if (src.r1..=src.r2).any(|r|self.filtered_row(src.sheet,r)) ||
            self.merged_ranges(src.sheet).iter().any(|m|areas_overlap(*m,src)) {
            return Err("Select source cells without filtered rows or merged cells.".into());
        }
        let mut checks=Vec::new();
        for &sheet in targets {
            let rules=self.check_group_target(Area {sheet,..src})?;
            if !rules.is_empty() { checks.push((sheet,rules)); }
        }
        let mut cells=Vec::new();
        for row in src.r1..=src.r2 {
            for col in src.c1..=src.c2 {
                let mut snap=self.snapshot(src.sheet,row,col);
                if skip_empty && matches!(snap,Snap::Empty) { continue; }
                if values && matches!(snap,Snap::Formula {..}) {
                    snap=match self.value_at(src.sheet,row,col) {
                        Value::Num(n)=>Snap::Value(Cell::Num(n,Fmt::General)),
                        Value::Bool(b)=>Snap::Value(Cell::Num(u8::from(b) as f64,Fmt::Bool)),
                        Value::Text(t)=>Snap::Value(Cell::Text(t)),
                        Value::Empty=>Snap::Empty,
                        Value::Err(_)=>return Err("Cannot fill a formula error as a literal value.".into()),
                    };
                }
                cells.push((row-src.r1,col-src.c1,snap));
            }
        }
        if cells.is_empty() { return Err("No non-empty source cells to fill.".into()); }
        // The snapshot already excludes skipped blanks and, for a values
        // fill, contains the actual results. Validate exactly these writes.
        let mut trial=None;
        let mut lists=BTreeMap::new();
        let mut remaining=1_000_000usize;
        for (sheet,rules) in checks {
            for (dr,dc,snap) in &cells {
                let (r,c)=(src.r1+*dr,src.c1+*dc);
                let Some(assigned)=rules.get(&cell_key(sheet,r,c)) else {continue;};
                let rule=self.group_entry_rule(sheet,assigned)?;
                if rule.alert!=ValidationAlert::Stop {
                    return Err(format!("{} has a validation alert here. Edit it separately.",self.sheets[sheet as usize].name));
                }
                let input=match snap {
                    Snap::Empty=>String::new(),
                    Snap::Value(Cell::Num(_,Fmt::Bool))=>return Err("Fill a validated boolean separately.".into()),
                    Snap::Value(Cell::Num(n,_))=>n.to_string(),
                    Snap::Value(Cell::Text(label))=>format!("'{label}"),
                    Snap::Formula{src:None,..}=>{
                        if trial.is_none() {
                            let mut proposed=self.grouped_trial()?;
                            proposed.apply_sheet_fill(src,targets,&cells);
                            trial=Some(proposed);
                        }
                        trial.as_ref().unwrap().group_result(sheet,r,c)?
                    }
                    _=>return Err("Choose Values only for this formula in a validated cell.".into()),
                };
                let label=input.strip_prefix('\'').unwrap_or(&input);
                let result=if let Some(check)=rule.check_text_length(label) {
                    check
                } else if let Some(check)=self.fixed_group_check(sheet,r,c,&input,rule) {
                    check
                } else if let Some(area)=self.group_list_range(rule,assigned.original_name.is_some(),sheet,r,c) {
                    if area.sheet==sheet && area.contains(r,c) {
                        return Err("The allowed range includes the cell being checked.".into());
                    }
                    if trial.is_none() {
                        let mut proposed=self.grouped_trial()?;
                        proposed.apply_sheet_fill(src,targets,&cells);
                        trial=Some(proposed);
                    }
                    let proposed=trial.as_ref().unwrap();
                    let key=(area.sheet,area.r1,area.c1,area.r2,area.c2);
                    if let std::collections::btree_map::Entry::Vacant(entry)=lists.entry(key) {
                        let mut choices=std::collections::HashSet::new();
                        for value in proposed.range_list_values(area)? {
                            remaining=remaining.checked_sub(1).ok_or("Choose a smaller set of validation lists.")?;
                            if let Some(value)=RangeListValue::from(value) {choices.insert(value);}
                        }
                        entry.insert(choices);
                    }
                    if (input.is_empty() && rule.allow_empty) ||
                        proposed.list_input_value(sheet,&input).is_some_and(|v| lists[&key].contains(&v)) {
                        Ok(())
                    } else {Err("Enter a value from the allowed range.".into())}
                } else {
                    return Err(format!("{} needs a separate validation check.",self.sheets[sheet as usize].name));
                };
                if let Err(reason)=result {
                    return Err(format!("{}{} — {}",formula::col_name(c),r+1,self.group_issue(sheet,rule,&reason)));
                }
            }
        }
        Ok(self.apply_sheet_fill(src,targets,&cells))
    }

    fn apply_sheet_fill(&mut self,src:Area,targets:&[u16],cells:&[(u32,u32,Snap)])->usize {
        let sheet_count=self.sheets.len() as i32;
        for &sheet in targets {
            let offset=i32::from(sheet)-i32::from(src.sheet);
            self.drop_at(sheet,src.r1,src.c1,cells,&|expr,_,_|{
                formula::copied(expr,0,0,offset,sheet_count)
            });
        }
        self.finish_edit()
    }

    /// Each unqualified formula binds to its own worksheet. Check every
    /// destination before adding any change to the shared undo transaction.
    pub fn set_group_input(&mut self, sheets:&[u16], row:u32, col:u32, text:&str) -> Result<usize,String> {
        self.commit_group(sheets,row,col,text,&[])
    }

    pub(crate) fn commit_group(&mut self,sheets:&[u16],row:u32,col:u32,text:&str,
        accepted:&[(bool,String,String)]) -> Result<usize,String>
    {
        if self.group_advice(sheets,row,col,text)? != accepted {
            return Err("Review the validation alerts for this entry.".into());
        }
        for &sheet in sheets {
            self.set_deferred(sheet,row,col,text)?;
        }
        Ok(self.finish_edit())
    }

    pub fn set_input(&mut self, sheet: u16, row: u32, col: u32, text: &str) -> Result<usize, String> {
        self.set_deferred(sheet, row, col, text)?;
        Ok(self.finish_edit())
    }

    fn range_list_cells(&self, list: Area) -> Result<impl Iterator<Item = &Cell> + '_, String> {
        let source = self.sheets.get(list.sheet as usize).ok_or("The list sheet is missing.")?;
        let end = list.c2.saturating_add(1).min(source.cols.len() as u32);
        let first = list.c1.min(end);
        Ok(source.cols[first as usize..end as usize].iter()
            .flat_map(move |column| column.slice(list.r1, list.r2).1))
    }

    fn range_list_values(&self, list: Area) -> Result<impl Iterator<Item = Value> + '_, String> {
        Ok(self.range_list_cells(list)?.map(|cell| self.cell_value(cell)))
    }

    pub(crate) fn range_list_choices(&self, sheet: u16, list: Area, query: &str, limit: usize)
        -> Result<Vec<(String, String)>, String>
    {
        let needle = query.to_lowercase();
        self.sheets.get(sheet as usize).ok_or("The target sheet is missing.")?;
        let mut seen = std::collections::HashSet::new();
        Ok(self.range_list_cells(list)?.filter_map(|cell| {
            let value = self.cell_value(cell);
            let label = self.display_cell(cell).0;
            if !needle.is_empty() && !label.to_lowercase().contains(&needle) { return None; }
            let key = RangeListValue::from(value.clone())?;
            if !seen.insert(key) { return None; }
            let input = match value {
                Value::Num(value) => value.to_string(),
                Value::Text(text) if !text.is_empty() => {
                    if matches!(self.classify(sheet, &text), Input::Text(parsed) if parsed == text) {
                        text.to_string()
                    } else {
                        format!("'{text}")
                    }
                }
                _ => return None,
            };
            Some((input, label))
        }).take(limit).collect())
    }

    pub(crate) fn check_range_list_members(&self, sheet: u16, list: Area, targets: &[(u32, u32)])
        -> Result<Vec<u8>, String>
    {
        let choices: std::collections::HashSet<_> = self.range_list_values(list)?
            .filter_map(RangeListValue::from).collect();
        self.check_list_members(sheet, targets, &choices)
    }

    fn literal_list_choices(&self, entries: &str) -> std::collections::HashSet<RangeListValue> {
        let mut choices = std::collections::HashSet::new();
        for entry in entries.split('\0') {
            choices.insert(RangeListValue::Text(entry.to_lowercase()));
            if let Some((value, _)) = value::recognise(entry, self.null_date) {
                if let Some(choice) = RangeListValue::from(Value::Num(value)) {
                    choices.insert(choice);
                }
            }
        }
        choices
    }

    pub(crate) fn check_literal_list_members(&self, sheet: u16, entries: &str,
        targets: &[(u32, u32)],
    ) -> Result<Vec<u8>, String> {
        self.check_list_members(sheet, targets, &self.literal_list_choices(entries))
    }

    fn check_list_members(&self, sheet: u16, targets: &[(u32, u32)],
        choices: &std::collections::HashSet<RangeListValue>,
    ) -> Result<Vec<u8>, String> {
        self.sheets.get(sheet as usize).ok_or("The target sheet is missing.")?;
        Ok(targets.iter().map(|&(row, col)| {
            let candidate = RangeListValue::from(self.value_at(sheet, row, col));
            if candidate.is_some_and(|candidate| choices.contains(&candidate)) { b'1' } else { b'0' }
        }).collect())
    }

    pub fn set_input_in_range_list(&mut self, sheet: u16, row: u32, col: u32, text: &str,
        list: Area, allow_empty: bool,
    ) -> Result<usize, String> {
        self.check_input_in_range_list(sheet, row, col, text, list, allow_empty)?;
        self.set_input(sheet, row, col, text)
    }

    pub(crate) fn check_input_in_range_list(&self, sheet: u16, row: u32, col: u32, text: &str,
        list: Area, allow_empty: bool,
    ) -> Result<(), String> {
        self.check_input_cell(sheet, row, col)?;
        if text.is_empty() && allow_empty {
            return Ok(());
        }
        let mut values = self.range_list_values(list)?;
        let candidate = self.list_input_value(sheet, text);
        let found = candidate.is_some_and(|candidate| values.any(|value| RangeListValue::from(value).as_ref() == Some(&candidate)));
        if !found {
            return Err("Enter a value from the allowed range.".into());
        }
        Ok(())
    }

    pub(crate) fn check_input_in_literal_list(&self, sheet: u16, row: u32, col: u32, text: &str,
        entries: &str, allow_empty: bool,
    ) -> Result<(), String> {
        self.check_input_cell(sheet, row, col)?;
        if text.is_empty() && allow_empty {
            return Ok(());
        }
        let choices = self.literal_list_choices(entries);
        if !self.list_input_value(sheet, text).is_some_and(|candidate| choices.contains(&candidate)) {
            return Err("Enter a value from the allowed list.".into());
        }
        Ok(())
    }

    fn list_input_value(&self, sheet: u16, text: &str) -> Option<RangeListValue> {
        match self.classify(sheet, text) {
            Input::Num(value, _) => RangeListValue::from(Value::Num(value)),
            Input::Text(value) => RangeListValue::from(Value::Text(value)),
            _ => None,
        }
    }

    pub(crate) fn validation_formula_text(&self, source: &str, from_file: bool, rows: i32, cols: i32) -> Result<String, String> {
        let mut expression = self.compile(source, from_file)
            .map_err(|_| "Enter a valid worksheet formula.")?;
        if from_file {
            if rows != 0 || cols != 0 {
                expression = formula::shifted(&expression, rows as i64, cols as i64);
            }
        } else {
            if expression.has_unsupported() {
                return Err("Use worksheet functions supported by Calc.".into());
            }
            let absolute = formula::ABS_ROW | formula::ABS_COL;
            let needs_local_base = |address: &CRef| address.flags & absolute != absolute && address.sheet != SAME_SHEET;
            let mut cross_sheet_relative = false;
            expression.walk(&mut |term| cross_sheet_relative |= match term {
                Expr::Ref(cell) => needs_local_base(cell),
                Expr::Range(first, last) => needs_local_base(first) || needs_local_base(last),
                _ => false,
            });
            if cross_sheet_relative {
                return Err("Use absolute cell references for other sheets in a validation formula.".into());
            }
        }
        let mut text = String::new();
        formula::print(&expression, !from_file, &|index| self.sheets[index as usize].name.clone(), &mut text);
        Ok(text)
    }

    pub(crate) fn check_input_in_numeric_bounds(
        &self, sheet: u16, row: u32, col: u32, text: &str, lower: &str, upper: &str,
        whole: bool, allow_empty: bool, comparison: NumericValidationComparison,
    ) -> Result<(), String> {
        self.check_input_cell(sheet, row, col)?;
        let input = self.classify(sheet, text);
        if matches!(input, Input::Empty) && allow_empty {
            return Ok(());
        }
        let bound = |raw: &str| -> Option<f64> {
            if let Ok(value) = raw.parse::<f64>() {
                return value.is_finite().then_some(value);
            }
            let relative = raw.strip_prefix("of-relative:").and_then(|payload| {
                let (base, operand) = payload.split_once(':')?;
                let (r, c) = base.split_once(',')?;
                Some((r.parse::<u32>().ok()?, c.parse::<u32>().ok()?, operand))
            });
            if let Some(operand) = raw.strip_prefix("of:").or_else(|| relative.map(|(_, _, body)| body)) {
                let mut expression = self.compile(operand, true).ok()?;
                if let Some((base_row, base_col, _)) = relative {
                    expression = formula::shifted(&expression, row as i64 - base_row as i64, col as i64 - base_col as i64);
                }
                let context = Ctx { wb: self, sheet, row, col };
                let value = match context.eval(&expression) {
                    crate::eval::Arg::V(value) => value,
                    crate::eval::Arg::R(area) if area.is_cell() => self.value_at(area.sheet, area.r1, area.c1),
                    _ => return None,
                };
                return match value {
                    Value::Empty => Some(0.0),
                    Value::Num(value) => value.is_finite().then_some(value),
                    Value::Bool(value) => Some(value as u8 as f64),
                    _ => None,
                };
            }
            let (first, last) = formula::parse_odf_address(raw, &|name| self.sheet_index(name))?;
            let source = self.area(&first, &last, sheet)?;
            if !source.is_cell() {
                return None;
            }
            match self.value_at(source.sheet, source.r1, source.c1) {
                Value::Empty => Some(0.0),
                Value::Num(value) => Some(value),
                Value::Bool(value) => Some(value as u8 as f64),
                _ => None,
            }
        };
        if let (Input::Num(value, _), Some(first)) = (input, bound(lower)) {
            if (!whole || value.fract() == 0.0) && comparison.accepts(value, first, bound(upper)) {
                return Ok(());
            }
        }
        Err("Enter a number within the allowed bounds.".into())
    }

    // Recalculates after one or more deferred edits and closes them as a single undo step.
    pub fn finish_edit(&mut self) -> usize {
        self.finish_cells(None)
    }

    fn finish_cells(&mut self, array_before: Option<Vec<NativeArray>>) -> usize {
        self.automatic_filter_blocked = false;
        if array_before.is_none() && !self.current.is_empty() && self.filter_outputs.iter().any(|output| output.automatic) {
            self.propagate();
            let sources: Vec<_> = self.filter_outputs.iter().filter(|output| output.automatic && (
                self.current.iter().any(|change| change.sheet == output.source.sheet && output.source.contains(change.row, change.col))
                || self.dirty.iter().map(|&id| &self.formulas[id as usize]).any(|cell| {
                    cell.live && cell.sheet == output.source.sheet && output.source.contains(cell.row, cell.col)
                })
            )).cloned().collect();
            if !sources.is_empty() {
                let before = self.filter_outputs.clone();
                let calculated = self.recalc();
                if self.browser_filter_refresh && sources.iter().any(FilterOutput::needs_display_values) {
                    // Keep the source changes in the current undo step while the browser formats
                    // affected rows. Numeric-only filters can still finish inside the engine.
                    self.pending_filter_outputs = sources;
                    return calculated;
                }
                let mut refreshed = false;
                for output in sources {
                    if !output.needs_display_values() && self.refresh_automatic_filter(output).is_ok() { refreshed = true; }
                    else { self.automatic_filter_blocked = true; }
                }
                if refreshed {
                    let copied = self.recalculate(false);
                    self.record_cell_changes(|changes| Step::FilterOutput { changes, before });
                    return calculated + copied;
                }
                self.record_cell_changes(Step::Cells);
                return calculated;
            }
        }
        self.finish_changes(|changes| match array_before {
            Some(before) => Step::ArrayCells { changes, before },
            None => Step::Cells(changes),
        })
    }

    fn after_cell_edit(&mut self) -> usize {
        if self.automatic_calculation || !self.tracking {
            return self.recalc();
        }
        // Register changed precedents immediately, retaining the previous
        // calculated values until an explicit calculation drains the queue.
        self.propagate();
        0
    }

    pub fn calculation_pending(&self) -> bool {
        !self.automatic_calculation && !self.dirty.is_empty()
    }

    fn finish_changes(&mut self, step: impl FnOnce(Vec<Change>) -> Step) -> usize {
        let n = self.after_cell_edit();
        self.record_cell_changes(step);
        n
    }

    fn record_cell_changes(&mut self, step: impl FnOnce(Vec<Change>) -> Step) {
        if self.current.len() > MAX_UNDO_CELLS {
            self.shift_history.clear();
            self.current.clear();
            self.undo.clear();
            self.redo.clear();
        } else if !self.current.is_empty() {
            let changes = std::mem::take(&mut self.current);
            let action = step(changes);
            if self.shift_history.is_empty() {
                self.undo.push(action);
            } else {
                let mut steps=std::mem::take(&mut self.shift_history);
                steps.push(action);
                self.undo.push(Step::Group(steps));
            }
            self.redo.clear();
            if self.undo.len() > MAX_UNDO_STEPS {
                self.undo.drop_oldest();
            }
        }
    }

    pub(crate) fn insert_pivot(&mut self, name: &str, end: Area, data: &str,
        method: u32, fields: [u64; 3], created: CreatedPivot,
    ) -> Result<usize, String> {
        if areas_overlap(created.source, end) {
            return Err("Choose a pivot destination outside the source range.".into());
        }
        if (end.r2 - end.r1 + 1) as u64 * (end.c2 - end.c1 + 1) as u64 > MAX_UNDO_CELLS as u64 {
            return Err("The pivot output is too large to insert as one edit.".into());
        }
        self.check_editable(end.sheet, end.r1, end.c1)?;
        if self.cell(end.sheet, end.r1, end.c1).is_some() {
            return Err("The pivot destination is occupied.".into());
        }
        let anchor = Area { r2: end.r1, c2: end.c1, ..end };
        let count = self.resize_pivot(name, anchor, end, data, Some(method), Some(fields), None, None, None)?;
        if let Some(edit) = self.resized_pivots.get_mut(name) {
            edit.created = Some(created);
        }
        Ok(count)
    }

    pub(crate) fn resize_pivot(&mut self, name: &str, old: Area, new: Area, data: &str,
        method: Option<u32>, fields: Option<[u64; 3]>, page: Option<PivotPageEdit>, preserve_axis_fields: Option<bool>,
        secondary_fields: Option<[Option<u64>; 2]>,
    ) -> Result<usize, String> {
        if (old.sheet, old.r1, old.c1) != (new.sheet, new.r1, new.c1) {
            return Err("Refresh the pivot at its current anchor cell.".into());
        }
        self.check_editable(new.sheet, new.r2, new.c2)?;
        let report = Area { r2: old.r2.max(new.r2), c2: old.c2.max(new.c2), ..old };
        self.check_array_edit(report)?;
        let sheet = &self.sheets[report.sheet as usize];
        let end = (report.c2 + 1).min(sheet.cols.len() as u32);
        for column in report.c1..end {
            let (rows, _) = sheet.cols[column as usize].slice(report.r1, report.r2);
            if rows.iter().any(|&row| !old.contains(row, column)) {
                return Err("The resized pivot would overwrite cells outside the existing report.".into());
            }
        }
        let rows: Vec<Vec<&str>> = data.split('\n').map(|line| line.split('\t').collect()).collect();
        if rows.len() != (new.r2 - new.r1 + 1) as usize || rows.iter().any(|row| {
            row.len() != (new.c2 - new.c1 + 1) as usize || row.iter().any(|field| {
                !field.is_empty() && *field != "e#VALUE!" && !field.starts_with('t')
                    && !field.strip_prefix(['n','p']).is_some_and(|n| n.parse::<f64>().is_ok_and(f64::is_finite))
            })
        }) {
            return Err("The pivot results do not match the new report dimensions.".into());
        }
        for r in report.r1..=report.r2 {
            for c in report.c1..=report.c2 {
                let field = rows.get((r - report.r1) as usize).and_then(|row| row.get((c - report.c1) as usize))
                    .copied().unwrap_or("");
                if let Some(text) = field.strip_prefix('t') {
                    self.set_deferred(report.sheet, r, c, &format!("'{text}"))?;
                } else if let Some(number) = field.strip_prefix(['n','p']) {
                    // A percentage is a typed result. Keep the raw proportion
                    // and return to a normal number when the view is removed.
                    if field.starts_with('p') || matches!(self.cell(report.sheet,r,c),Some(Cell::Num(_,Fmt::Percent))) {
                        self.record(report.sheet,r,c);
                        let fmt=if field.starts_with('p') {Fmt::Percent} else {Fmt::General};
                        self.store(report.sheet,r,c,Some(Cell::Num(number.parse().expect("checked numeric result"),fmt)));
                        self.pending.push((report.sheet,r,c));
                    } else {
                        self.set_deferred(report.sheet,r,c,number)?;
                    }
                } else if field == "e#VALUE!" {
                    self.set_deferred(report.sheet, r, c, "=#VALUE!")?;
                } else if self.cell(report.sheet, r, c).is_some() {
                    self.set_deferred(report.sheet, r, c, "")?;
                }
            }
        }
        let current = self.resized_pivots.get(name);
        let method = method.or_else(|| current.and_then(|edit| edit.method));
        let fields = fields.or_else(|| current.and_then(|edit| edit.fields));
        let page_fields=if page.is_some() {None} else {current.and_then(|edit|edit.page_fields.clone())};
        let page = page.or_else(|| current.and_then(|edit| edit.page.clone()));
        let preserve_axis_fields = preserve_axis_fields.or_else(|| current.map(|edit| edit.preserve_axis_fields)).unwrap_or(false);
        let secondary_fields = secondary_fields.or_else(|| current.and_then(|edit| edit.secondary_fields));
        let created = current.and_then(|edit| edit.created.clone());
        let source_override = current.and_then(|edit| edit.source_override);
        let source_filter = current.and_then(|edit| edit.source_filter.clone());
        let member_edits=current.map(|edit|edit.member_edits.clone()).unwrap_or_default();
        let axis_fields = current.and_then(|edit| edit.axis_fields.clone());
        let measures = current.and_then(|edit| edit.measures.clone());
        let measure_subtotals = current.and_then(|edit|edit.measure_subtotals.clone());
        let measure_sorts = current.and_then(|edit|edit.measure_sorts.clone());
        let measure_bases=current.map(|edit|edit.measure_bases.clone()).unwrap_or_default();
        let measure_members=current.map(|edit|edit.measure_members.clone()).unwrap_or_default();
        let measure_views=current.map(|edit|edit.measure_views.clone()).unwrap_or_default();
        let measure_position = current.and_then(|edit|edit.measure_position);
        let totals = current.and_then(|edit| edit.totals);
        let show_filter = current.and_then(|edit| edit.show_filter);
        let before = self.resized_pivots.insert(name.to_owned(), PivotEdit {
            totals, measures, source_override, source_filter, member_edits, axis_fields, measure_subtotals, measure_sorts, measure_bases, measure_members, measure_views, measure_position, show_filter,
            area: new, method, fields, page, page_fields, preserve_axis_fields, secondary_fields, created,
        });
        Ok(self.finish_changes(|cells| Step::Pivot { name: name.to_owned(), before, cells }))
    }

    pub(crate) fn pivot_field_name(&self, key: u64) -> Option<Rc<str>> {
        let (sheet, row, col) = ((key >> 32) as u16, (key & 0xf_ffff) as u32, ((key >> 20) & 0xfff) as u32);
        match self.value_at(sheet, row, col) {
            Value::Text(name) if !name.is_empty() => Some(name),
            _ => None,
        }
    }

    pub(crate) fn snapshot(&self, sheet: u16, row: u32, col: u32) -> Snap {
        match self.cell(sheet, row, col) {
            None => Snap::Empty,
            Some(Cell::Formula(f)) => {
                let fc = &self.formulas[*f as usize];
                Snap::Formula { expr: fc.expr.clone(), src: fc.src.clone(), fmt: fc.fmt }
            }
            Some(c) => Snap::Value(c.clone()),
        }
    }

    pub(crate) fn review_text(&self, sheet:u16, snapshot:&Snap, display:bool) -> String {
        match snapshot {
            Snap::Empty => String::new(),
            Snap::Value(cell) if display => self.display_cell(cell).0,
            Snap::Value(cell) => self.cell_input_text(sheet,Some(cell)),
            Snap::Formula {expr,src,..} => {
                let mut text=String::from("=");
                if let Some(body)=src {text.push_str(body);}
                else {formula::print(expr,false,&|i|self.sheets.get(i as usize).map(|s|s.name.clone()).unwrap_or_default(),&mut text);}
                text
            }
        }
    }

    // A historical formula must never refer to a recycled live formula slot.
    // Reinstall the expression just as Undo does, rebuilding dependency edges.
    fn restore_snapshot(&mut self,sheet:u16,row:u32,col:u32,before:Snap) {
        match before {
            Snap::Empty => self.store(sheet,row,col,None),
            Snap::Value(c) => self.store(sheet,row,col,Some(c)),
            Snap::Formula {expr,src,fmt} => self.put_formula(sheet,row,col,expr,src,fmt,None),
        }
    }

    fn record(&mut self, sheet: u16, row: u32, col: u32) {
        if !self.tracking {
            return;
        }
        self.edited.insert(cell_key(sheet, row, col), ());
        if self.current.len() <= MAX_UNDO_CELLS {
            let before = self.snapshot(sheet, row, col);
            let style = self.style_from.get(&cell_key(sheet, row, col)).copied();
            self.current.push(Change { sheet, row, col, before, style });
        }
    }

    // Which cell of the opened file a cell's format comes from.
    fn origin(&self, sheet: u16, row: u32, col: u32) -> Option<u64> {
        let key = cell_key(sheet, row, col);
        self.style_from.get(&key).copied().unwrap_or(Some(key))
    }

    fn restyle(&mut self, sheet: u16, row: u32, col: u32, origin: Option<u64>) {
        if !self.tracking || row >= MAX_ROW || col >= MAX_COL {
            return;
        }
        self.record(sheet, row, col);
        let key = cell_key(sheet, row, col);
        if origin == Some(key) {
            self.style_from.remove(&key);
        } else {
            self.style_from.insert(key, origin);
        }
    }

    // For saving: Some(origin) when the cell's format came from another cell of the file.
    pub fn style_origin(&self, sheet: u16, row: u32, col: u32) -> Option<Option<u64>> {
        self.style_from.get(&cell_key(sheet, row, col)).copied()
    }

    pub fn style_origins(&self) -> impl Iterator<Item = u64> + '_ {
        self.style_from.values().filter_map(|v| *v).filter(|k| *k < STYLE_KEY)
    }

    // Puts back what each cell held, returning the changes that would reverse this.
    fn apply(&mut self, step: Vec<Change>) -> Vec<Change> {
        let mut inverse = Vec::with_capacity(step.len());
        for ch in step.into_iter().rev() {
            let Change { sheet, row, col, before, style } = ch;
            let key = cell_key(sheet, row, col);
            let style_now = self.style_from.get(&key).copied();
            inverse.push(Change { sheet, row, col, before: self.snapshot(sheet, row, col), style: style_now });
            match style {
                Some(origin) => self.style_from.insert(key, origin),
                None => self.style_from.remove(&key),
            };
            self.edited.insert(key, ());
            self.restore_snapshot(sheet,row,col,before);
            self.pending.push((sheet, row, col));
        }
        inverse
    }

    pub(crate) fn set_point_appearance(&mut self,part:String,series:u32,point:u32,fill:&str,border:Option<(&str,u32)>,label:Option<u8>) {
        self.edit_chart(part, |change| {
            if let Some(value)=label {change.point_labels.insert((series,point),value);}
            change.point_fills.insert((series,point), fill.to_owned());
            if let Some((colour,width))=border {
                change.point_borders.insert((series,point),(colour.to_owned(),width));
            }
        });
    }

    pub(crate) fn set_chart_title(&mut self, part: String, title: &str) {
        self.edit_chart(part, |change| change.title = Some(title.to_owned()));
    }

    pub(crate) fn set_chart_data_range(&mut self, part: String, source: Area) {
        self.edit_chart(part, |change| {
            if let Some(layout) = &mut change.series_layout {
                if let Some(options) = &mut change.options {
                    options.rows = false;
                    options.categories = true;
                    options.headings = true;
                    change.source = Some(source);
                }
                layout.categories = Area { r1: source.r1 + 1, c2: source.c1, ..source };
                for (i, series) in layout.series.iter_mut().enumerate() {
                    let column = source.c1 + i as u32 + 1;
                    series.label = Some(Area { c1: column, c2: column, r2: source.r1, ..source });
                    series.values = Area { c1: column, c2: column, r1: source.r1 + 1, ..source };
                }
            } else if change.source.is_some() {
                change.source = Some(source);
            } else {
                change.data_range = Some(source);
            }
            change.series_ranges.clear();
        });
    }

    pub(crate) fn set_chart_series_range(&mut self, part: String, index: u32, range: ChartSeriesRange) {
        self.edit_chart(part, |change| {
            if let Some(layout) = &mut change.series_layout {
                if let Some(series) = layout.series.get_mut(index as usize) {
                    series.label = Some(range.label);
                    series.values = range.values;
                }
            } else {
                change.series_ranges.insert(index, range);
            }
        });
    }

    pub(crate) fn set_chart_series_layout(&mut self, part: String, layout: ChartSeriesLayout) {
        self.edit_chart(part, |change| {
            change.data_range = None;
            change.series_ranges.clear();
            change.series_layout = Some(layout);
        });
    }

    pub(crate) fn set_chart_axis_titles(&mut self, part: String, titles: [&str; 2]) {
        self.edit_chart(part, |change| change.axis_titles = Some(titles.map(str::to_owned)));
    }

    pub(crate) fn set_chart_value_scale(&mut self, part: String, mut scale: ChartScale) {
        self.edit_chart(part, |change| {
            if scale.reversed.is_none() {
                scale.reversed = change.value_scale.and_then(|previous| previous.reversed);
            }
            if scale.logarithmic.is_none() {
                scale.logarithmic = change.value_scale.and_then(|previous| previous.logarithmic);
            }
            change.value_scale = Some(scale);
        });
    }

    pub(crate) fn set_chart_kind(&mut self, part: String, kind: ChartKind) {
        self.edit_chart(part, |change| change.kind = Some(kind));
    }

    pub(crate) fn insert_wizard_chart(&mut self, part: String, chart: ChartChanges) {
        self.edit_chart(part, |change| *change = chart);
    }

    pub(crate) fn insert_chart(&mut self, part: String, source: Area, kind: ChartKind, title: &str) {
        self.edit_chart(part, |change| {
            change.source = Some(source);
            change.kind = Some(kind);
            if matches!(kind, ChartKind::Radar | ChartKind::Candlestick) {
                let categories = Area { r1: source.r1 + 1, c2: source.c1, ..source };
                let series = (source.c1 + 1..=source.c2).enumerate().map(|(index, column)| ChartSeries {
                    original: Some(index as u32),
                    label: Some(Area { c1: column, c2: column, r2: source.r1, ..source }),
                    values: Area { c1: column, c2: column, r1: source.r1 + 1, ..source },
                }).collect();
                change.series_layout = Some(ChartSeriesLayout { categories, series });
            }
            if !title.is_empty() {
                change.title = Some(title.to_owned());
            }
        });
    }

    fn edit_chart(&mut self, part: String, edit: impl FnOnce(&mut ChartChanges)) {
        let before = self.chart_changes.get(&part).cloned();
        let mut change = before.clone().unwrap_or_default();
        edit(&mut change);
        self.chart_changes.insert(part.clone(), change);
        self.undo.push(Step::Chart { part, before });
        self.redo.clear();
        if self.undo.len() > MAX_UNDO_STEPS {
            self.undo.drop_oldest();
        }
    }

    pub(crate) fn format_at(&self, key: u64) -> Option<&(String, String)> {
        let origin = self.style_from.get(&key).copied().flatten()?;
        self.cell_formats.get(origin.checked_sub(STYLE_KEY)? as usize)
    }

    pub(crate) fn formatted_cells(&self) -> impl Iterator<Item = (u64, &(String, String))> + '_ {
        self.style_from.keys().filter_map(|&k| Some((k, self.format_at(k)?)))
    }

    // Named table-cell definitions have a lifetime separate from their uses.
    // Replacing a definition never visits or rewrites the individual cells.
    pub fn define_cell_style(&mut self, sheet: u16, name: &str, xml: &str) -> Result<usize,String> {
        self.check_editable(sheet,0,0)?;
        let invalid = "Invalid named cell style.";
        if !name.starts_with("HartCell_") || name.len()>64 || !name[9..].bytes().all(|b| b.is_ascii_digit())
            || name.len()==9 || xml.len()>16_384 || xml.contains("<!") || xml.contains("<?") {
            return Err(invalid.into());
        }
        let mut reader = crate::xml::Reader::new(xml);
        let Some(crate::xml::Ev::Start { name:"style:style", attrs, empty:false })=reader.next()? else {
            return Err(invalid.into());
        };
        if crate::xml::attr(attrs,"style:name").as_deref()!=Some(name)
            || crate::xml::attr(attrs,"style:family").as_deref()!=Some("table-cell") {
            return Err(invalid.into());
        }
        loop {
            match reader.next()? {
                Some(crate::xml::Ev::Start { name:"style:text-properties" | "style:table-cell-properties" |
                    "style:paragraph-properties", empty:true, .. }) => {}
                Some(crate::xml::Ev::End { name:"style:style" }) => break,
                _ => return Err(invalid.into()),
            }
        }
        if reader.pos()!=xml.len() { return Err(invalid.into()); }
        let before=self.user_styles.insert(name.into(),xml.into());
        if before.as_deref()!=Some(xml) {
            self.undo.push(Step::StyleDefinition { name:name.into(), before });
            self.redo.clear();
            if self.undo.len()>MAX_UNDO_STEPS { self.undo.drop_oldest(); }
        }
        Ok(0)
    }

    // One transaction per selection. The client supplies deduplicated, namespace-
    // complete automatic styles and row-major indices, never replacement cell data.
    pub fn format_cells(&mut self, area: Area, input: &str) -> Result<usize, String> {
        self.check_editable(area.sheet, area.r1, area.c1)?;
        self.check_editable(area.sheet, area.r2, area.c2)?;
        if area.r1 > area.r2 || area.c1 > area.c2 { return Err("Invalid format range.".into()); }
        let width = area.c2 - area.c1 + 1;
        let count = u64::from(width) * u64::from(area.r2 - area.r1 + 1);
        if count > 100_000 || input.len() > 8_388_608 {
            return Err("Format up to 100,000 cells and 8 MiB of styles at a time.".into());
        }
        let mut parts = input.split('\0');
        let indices = parts.next().unwrap_or_default();
        let mut defs = Vec::new();
        let mut names = std::collections::HashSet::new();
        for part in parts {
            let (name, xml) = part.split_once('\n').ok_or("Incomplete cell format.")?;
            if !name.starts_with("hf_") || !name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
                || !names.insert(name) || xml.is_empty() || !xml.contains("<style:style")
                || xml.contains("<!") || xml.contains("<office:") || xml.contains("</office:") {
                return Err("Invalid automatic cell style.".into());
            }
            defs.push((name.to_owned(), xml.to_owned()));
        }
        let ids = indices.split(',').map(|s| s.parse::<usize>().ok().filter(|&i| i < defs.len())
            .ok_or("Missing format for a cell.")).collect::<Result<Vec<_>, _>>()?;
        if ids.len() != count as usize { return Err("Incomplete format selection.".into()); }
        let start = STYLE_KEY + self.cell_formats.len() as u64;
        self.cell_formats.extend(defs);
        let changes = ids.into_iter().enumerate().map(|(n, i)| {
            let key = cell_key(area.sheet, area.r1 + n as u32 / width, area.c1 + n as u32 % width);
            (key, self.style_from.insert(key, Some(start + i as u64)))
        }).collect();
        self.undo.push(Step::Formats(changes));
        self.redo.clear();
        if self.undo.len() > MAX_UNDO_STEPS { self.undo.drop_oldest(); }
        Ok(count as usize)
    }

    // Column suggestions are literal cell text, never a formula result
    // or a formatted number. Scan populated cells without expanding gaps.
    pub fn column_choices(&self, sheet: u16, row: u32, col: u32) -> Result<Vec<&str>,String> {
        self.check_editable(sheet,row,col)?;
        if self.cell(sheet,row,col).is_some() { return Err("Choose a blank cell.".into()); }
        let mut unique = BTreeSet::new();
        let mut bytes = 0;
        if let Some(column) = self.sheets[sheet as usize].cols.get(col as usize) {
            for cell in &column.cells {
                let Cell::Text(label) = cell else { continue };
                if label.is_empty() || label.contains(['\n','\r','\0']) { continue; }
                if unique.insert(label.as_ref()) {
                    bytes += label.len();
                    if unique.len()>10_000 || bytes>4<<20 {
                        return Err("Selection lists support up to 10,000 distinct labels and 4 MiB of text.".into());
                    }
                }
            }
        }
        Ok(unique.into_iter().collect())
    }

    // Search populated cells, in sheet order, without expanding the empty grid.
    fn search_pattern(needle: &str, options: u32) -> Result<regex::Regex, String> {
        if needle.is_empty() || needle.len() > 4096 {
            return Err("Enter a search term up to 4,096 bytes.".into());
        }
        let escaped = regex::escape(needle);
        let pattern = if options & 2 != 0 { format!(r"\A{escaped}\z") } else { escaped };
        regex::RegexBuilder::new(&pattern).case_insensitive(options & 1 == 0)
            .size_limit(1 << 20).build().map_err(|_| "Search term is too complex.".to_string())
    }

    pub fn find_cells(&self, area: Area, needle: &str, options: u32) -> Result<Vec<(u32,u32)>, String> {
        let pattern = Self::search_pattern(needle, options)?;
        let sheet = self.sheets.get(area.sheet as usize).ok_or("No such sheet.")?;
        let mut found = Vec::new();
        for (c, column) in sheet.cols.iter().enumerate().take(area.c2 as usize + 1).skip(area.c1 as usize) {
            let (rows, cells) = column.slice(area.r1, area.r2);
            for (&row, cell) in rows.iter().zip(cells) {
                let matches = match cell {
                    Cell::Text(value) => pattern.is_match(value),
                    _ if options & 4 != 0 => false,
                    _ if options & 8 != 0 => pattern.is_match(&self.display_cell(cell).0),
                    _ => pattern.is_match(&self.input_text(area.sheet, row, c as u32)),
                };
                if matches {
                    if found.len() >= 100_000 { return Err("More than 100,000 matches. Narrow the selection.".into()); }
                    found.push((row,c as u32));
                }
            }
        }
        found.sort_unstable();
        Ok(found)
    }

    // Only literal text is replaceable. Preflight the entire batch before
    // writing. A replacement beginning with '=' must never become a formula.
    pub(crate) fn replacement_updates(&self, area:Area,needle:&str,value:&str,options:u32)->Result<Vec<(u32,u32,String)>,String>{
        if options & 8 != 0 { return Err("Calculated results are read-only in Find.".into()); }
        self.check_editable(area.sheet, area.r1, area.c1)?;
        self.check_editable(area.sheet, area.r2, area.c2)?;
        let pattern = Self::search_pattern(needle, options)?;
        let found = self.find_cells(area, needle, options | 4)?;
        let mut updates = Vec::new();
        let mut total = 0usize;
        for (row,col) in found {
            let cell = Area { sheet:area.sheet, r1:row, r2:row, c1:col, c2:col };
            self.check_array_edit(cell)?;
            let Some(Cell::Text(old)) = self.cell(area.sheet,row,col) else { continue };
            let mut next = String::new();
            let mut last = 0;
            for m in pattern.find_iter(old) {
                next.push_str(&old[last..m.start()]);
                if next.len().saturating_add(value.len()) > 131_068 { return Err("A replacement is too long.".into()); }
                next.push_str(value);
                last = m.end();
            }
            next.push_str(&old[last..]);
            if next.encode_utf16().count() > 32_767 { return Err("A replacement exceeds 32,767 characters.".into()); }
            if next == old.as_ref() { continue; }
            total += next.len();
            if total > 32 << 20 { return Err("Replace a smaller selection at a time.".into()); }
            updates.push((row,col,next));
        }
        Ok(updates)
    }

    // Change only literal text. Formula source and displayed formula results
    // must not be rewritten, even when a result looks exactly like a label.
    pub(crate) fn case_updates(&self, area: Area, mode: u32) -> Result<Vec<(u32,u32,String)>, String> {
        self.check_editable(area.sheet, area.r1, area.c1)?;
        self.check_editable(area.sheet, area.r2, area.c2)?;
        if mode > 8 || area.r1 > area.r2 || area.c1 > area.c2 {
            return Err("Choose a case and a valid cell range.".into());
        }
        let mut updates = Vec::new();
        let mut bytes = 0;
        let columns = &self.sheets[area.sheet as usize].cols;
        for (i, column) in columns.iter().enumerate().take(area.c2 as usize + 1).skip(area.c1 as usize) {
            let col = i as u32;
            let (rows, cells) = column.slice(area.r1, area.r2);
            for (&row, cell) in rows.iter().zip(cells) {
                let Cell::Text(old) = cell else { continue };
                let next = match mode {
                    0 => old.to_uppercase(),
                    1 => old.to_lowercase(),
                    3 => capitalized_text(old, true),
                    // The two syllabaries have aligned Unicode blocks. Keep
                    // unpaired letters, combining marks and half-width text.
                    5 | 6 => old.chars().map(|ch| {
                        let n = ch as u32;
                        let converted = match (mode, n) {
                            (5, 0x30a1..=0x30f6 | 0x30fd..=0x30ff) => n - 0x60,
                            (6, 0x3041..=0x3096 | 0x309d..=0x309f) => n + 0x60,
                            _ => n,
                        };
                        char::from_u32(converted).unwrap_or(ch)
                    }).collect(),
                    7 | 8 => character_width(old, mode == 7),
                    4 => capitalized_text(old, false),
                    _ => {
                        let mut text = String::with_capacity(old.len());
                        for ch in old.chars() {
                            if ch.is_uppercase() { text.extend(ch.to_lowercase()); }
                            else if ch.is_lowercase() { text.extend(ch.to_uppercase()); }
                            else { text.push(ch); }
                        }
                        text
                    }
                };
                if next == old.as_ref() { continue; }
                self.check_array_edit(Area { sheet:area.sheet, r1:row, r2:row, c1:col, c2:col })?;
                if next.encode_utf16().count() > 32_767 {
                    return Err(format!("{}{} would exceed 32,767 characters.",formula::col_name(col),row + 1));
                }
                bytes += next.len();
                if bytes > 16 << 20 || updates.len() >= 100_000 {
                    return Err("Change up to 100,000 text cells and 16 MiB at a time.".into());
                }
                updates.push((row,col,next));
            }
        }
        updates.sort_unstable_by_key(|(r,c,_)| (*r,*c));
        Ok(updates)
    }

    pub fn change_case(&mut self, area: Area, mode: u32) -> Result<usize,String> {
        let updates = self.case_updates(area,mode)?;
        Ok(self.apply_text_updates(area,updates))
    }

    pub fn replace_text(&mut self,area:Area,needle:&str,value:&str,options:u32)->Result<usize,String>{
        let updates=self.replacement_updates(area,needle,value,options)?;
        Ok(self.apply_text_updates(area,updates))
    }

    fn apply_text_updates(&mut self,area:Area,updates:Vec<(u32,u32,String)>)->usize {
        let count = updates.len();
        for (row,col,next) in updates {
            self.record(area.sheet,row,col);
            let value = if next.is_empty() { None } else { Some(Cell::Text(next.into())) };
            self.store(area.sheet,row,col,value);
            self.pending.push((area.sheet,row,col));
        }
        if count > 0 { self.finish_edit(); }
        count
    }

    fn calculation_copy(&self) -> Workbook {
        let mut trial = Workbook::empty();
        trial.openoffice_417 = self.openoffice_417;
        // SHEET/SHEETS use the number and placement of captured input sets.
        // A calculation preview cannot switch scenarios, so it only needs
        // their metadata, not a second copy of all captured cell values.
        trial.captures = self.captures.iter().map(|saved| {
            let mut descriptor = Sheet::new(&saved.name);
            descriptor.scenario = saved.scenario.clone();
            descriptor
        }).collect();
        trial.dde_values = self.dde_values.clone();
        trial.pivot_lookups = self.pivot_lookups.clone();
        trial.resized_pivots = self.resized_pivots.clone();
        trial.sheets = self.sheets.clone();
        trial.formulas = self.formulas.clone();
        trial.cell_deps = self.cell_deps.clone();
        trial.native_arrays = self.native_arrays.clone();
        trial.iteration = self.iteration;
        trial.null_date = self.null_date;
        trial.names = self.names.clone();
        trial.name_index = self.name_index.clone();
        trial.validations = self.validations.clone();
        trial.comments = self.comments.clone();
        trial.scoped_names = self.scoped_names.clone();
        trial.name_last_sheet = self.name_last_sheet.clone();
        trial.unsupported_names = self.unsupported_names.clone();
        trial.grid_filters = self.grid_filters.clone();
        trial.saved_list_rules = self.saved_list_rules.clone();
        trial.saved_entry_rules = self.saved_entry_rules.clone();
        trial.original_titles = self.original_titles.clone();
        trial.range_cuts = self.range_cuts.clone();
        trial.cell_shifts = self.cell_shifts.clone();
        trial.line_ops = self.line_ops.clone();
        trial.row_visibility = self.row_visibility.clone();
        trial.case_sensitive = self.case_sensitive;
        trial.criteria_pattern = self.criteria_pattern;
        trial.criteria_whole_cell = self.criteria_whole_cell;
        trial.now = self.now;
        trial
    }

    pub fn validate_formula(&self, at:Area, predicate:&str, origin:(u32,u32), candidate:&str, allow_empty:bool)
        -> Result<(),String> {
        self.check_input_cell(at.sheet,at.r1,at.c1)?;
        self.check_array_edit(at)?;
        if candidate.is_empty() && allow_empty { return Ok(()); }
        if self.cell_count()>250_000 || self.formulas.len()>250_000 {
            return Err("Custom validation supports up to 250,000 populated cells.".into());
        }
        let mut trial=self.calculation_copy();
        trial.set_input(at.sheet,at.r1,at.c1,candidate)?;
        if trial.predicate_holds(at,predicate,origin)? { Ok(()) }
        else { Err("The validation formula must return TRUE.".into()) }
    }

    fn predicate_holds(&self, at:Area, predicate:&str, origin:(u32,u32)) -> Result<bool,String> {
        let parsed=self.compile(predicate,true).map_err(|_|"Cannot evaluate this validation formula.")?;
        if parsed.has_unsupported() || parsed.is_volatile() {
            return Err("Choose a supported non-volatile validation formula.".into());
        }
        let expr=formula::shifted(&parsed,at.r1 as i64-origin.0 as i64,at.c1 as i64-origin.1 as i64);
        let context=Ctx {wb:self,sheet:at.sheet,row:at.r1,col:at.c1};
        let result=context.final_value(&expr);
        Ok(matches!(result,Value::Bool(true)) || matches!(result,Value::Num(x) if x.is_finite() && x!=0.0))
    }

    // Recalculate the whole proposal once, before testing any relative rule.
    // This path never edits the live document or consumes its undo history.
    pub fn checked_paste_preview(&self, sheet:u16, row:u32, col:u32, text:&str,
        checks:&[(u32,u32,u32,u32,bool,&str)]) -> Result<Vec<u8>,String> {
        let checks:Vec<_>=checks.iter().map(|&(r,c,br,bc,empty,expr)|
            (r,c,empty,PasteRule::Predicate(br,bc,expr))).collect();
        self.check_text_block(sheet,row,col,text,&checks,None)
    }

    pub(crate) fn check_text_block(&self, sheet:u16, row:u32, col:u32, text:&str,
        checks:&[(u32,u32,bool,PasteRule<'_>)],visible_end:Option<u32>) -> Result<Vec<u8>,String> {
        self.check_projected_block(sheet,row,col,text,checks,visible_end,None)
    }

    // Typed transfers already have a recalculated proposal. Re-entering their
    // text would lose type information and leave the old cut source in place.
    pub(crate) fn check_projected_block(&self,sheet:u16,row:u32,col:u32,text:&str,
        checks:&[(u32,u32,bool,PasteRule<'_>)],visible_end:Option<u32>,prepared:Option<Self>) -> Result<Vec<u8>,String> {
        if self.cell_count()>250_000 || self.formulas.len()>250_000 {
            return Err("Batch validation supports up to 250,000 populated cells.".into());
        }
        if text.len()>16<<20 || checks.is_empty() || checks.len()>100_000 {
            return Err("Choose a smaller paste to check the validation rules.".into());
        }
        let projected=prepared.is_some();
        let mut trial=prepared.unwrap_or_else(||self.calculation_copy());
        let mut inputs=std::collections::BTreeMap::new();
        let lines=text.strip_suffix('\n').unwrap_or(text);
        let visible=if let Some(last)=visible_end {
            let n=lines.split('\n').count();
            let rows=self.paste_rows(sheet,row,last,n as u32)?.ok_or("Filter changed during validation.")?;
            if rows.len()!=n {return Err("The visible destination changed during validation.".into());}
            Some(rows)
        } else {None};
        for (dy,line) in lines.split('\n').enumerate() {
            let r=if let Some(rows)=&visible {rows[dy]} else {row.checked_add(dy as u32).ok_or("Paste is outside the sheet.")?};
            for (dx,value) in line.trim_end_matches('\r').split('\t').enumerate() {
                let c=col.checked_add(dx as u32).ok_or("Paste is outside the sheet.")?;
                if r>=MAX_ROW || c>=MAX_COL || inputs.len()>=100_000 {
                    return Err("Paste up to 100,000 cells inside the worksheet.".into());
                }
                if projected {
                    if trial.input_text(sheet,r,c)!=value {
                        return Err("The transfer changed. Select the source again.".into());
                    }
                } else {
                    trial.set_deferred(sheet,r,c,value)?;
                }
                inputs.insert((r,c),value);
            }
        }
        if !projected {trial.finish_edit();}
        trial.check_projected_inputs(sheet,&inputs,checks)
    }

    pub(crate) fn check_text_updates(&self,area:Area,updates:Vec<(u32,u32,String)>,
        checks:&[(u32,u32,bool,PasteRule<'_>)])->Result<Vec<u8>,String>{
        if self.cell_count()>250_000 || self.formulas.len()>250_000 {
            return Err("Batch validation supports up to 250,000 populated cells.".into());
        }
        let mut trial=self.calculation_copy();
        trial.apply_text_updates(area,updates);
        let candidates=checks.iter().map(|(r,c,_,_)|{
            if !area.contains(*r,*c) {return Err("The validation range changed.".to_string());}
            Ok(((*r,*c),trial.input_text(area.sheet,*r,*c)))
        }).collect::<Result<Vec<_>,String>>()?;
        let inputs=candidates.iter().map(|(key,text)|(*key,text.as_str())).collect();
        trial.check_projected_inputs(area.sheet,&inputs,checks)
    }

    fn check_projected_inputs(&self,sheet:u16,inputs:&BTreeMap<(u32,u32),&str>,
        checks:&[(u32,u32,bool,PasteRule<'_>)])->Result<Vec<u8>,String>{
        let trial=self;
        let mut flags=Vec::with_capacity(checks.len());
        let mut lists=std::collections::BTreeMap::new();
        let mut budget=1_000_000u64;
        for &(r,c,empty,ref condition) in checks {
            let candidate=*inputs.get(&(r,c)).ok_or("A validation target is outside the pasted data.")?;
            let at=Area{sheet,r1:r,c1:c,r2:r,c2:c};
            let ok=empty && candidate.is_empty() || match condition {
                PasteRule::Predicate(br,bc,expression) => trial.predicate_holds(at,expression,(*br,*bc))?,
                PasteRule::Invalid => false,
                PasteRule::Bounds(whole,op,lower,upper) => trial.check_input_in_numeric_bounds(
                    sheet,r,c,candidate,lower,upper,*whole,empty,*op).is_ok(),
                PasteRule::Literal(choices) => trial.check_input_in_literal_list(
                    sheet,r,c,candidate,&choices.join("\0"),empty).is_ok(),
                PasteRule::Range(a) => {
                    let key=(a.sheet,a.r1,a.c1,a.r2,a.c2);
                    if let std::collections::btree_map::Entry::Vacant(entry)=lists.entry(key) {
                        let mut choices=std::collections::HashSet::new();
                        for item in trial.range_list_values(*a)? {
                            budget=budget.checked_sub(1).ok_or("Choose a smaller set of validation lists.")?;
                            if let Some(value)=RangeListValue::from(item) { choices.insert(value); }
                        }
                        entry.insert(choices);
                    }
                    trial.list_input_value(sheet,candidate).is_some_and(|v|lists[&key].contains(&v))
                }
            };
            flags.push(if ok { b'1' } else { b'0' });
        }
        Ok(flags)
    }

    /// Exhaustive bounded search on an isolated copy. Return no partial optimum.
    pub fn solve_integers(&self, objective:Area, variables:Area, constraint:Area, lo:i32, hi:i32,
        limit:f64, comparison:u32, minimize:bool) -> Result<(Vec<i32>,f64,f64),String> {
        let sheet=variables.sheet;
        if objective.sheet!=sheet || constraint.sheet!=sheet || !objective.is_cell() || !constraint.is_cell()
            || variables.r1>variables.r2 || variables.c1>variables.c2
            || (variables.r2-variables.r1) as u64+(variables.c2-variables.c1) as u64>1
            || hi<lo || !limit.is_finite() || comparison>2 {
            return Err("Use one or two adjacent inputs, ordered integer bounds and a numeric constraint.".into());
        }
        let span=hi as i64-lo as i64+1;
        if span>10000 || !variables.is_cell() && span*span>10000 {
            return Err("Reduce the bounds to at most 10,000 combinations.".into());
        }
        let trials=if variables.is_cell() {span} else {span*span};
        if self.cell_count()>250_000 || self.formulas.len() as i64*trials>2_000_000 {
            return Err("Reduce the bounds or workbook size for this search.".into());
        }
        let Some(Cell::Formula(_))=self.cell(sheet,objective.r1,objective.c1) else {
            return Err("Choose a formula for the objective.".into());
        };
        let mut inputs=Vec::new();
        self.check_array_edit(variables)?;
        for row in variables.r1..=variables.r2 {
            for col in variables.c1..=variables.c2 {
                self.check_editable(sheet,row,col)?;
                let fmt=match self.cell(sheet,row,col) {
                    Some(Cell::Num(_,f)) if *f!=Fmt::Bool=>*f,
                    None=>Fmt::General,
                    _=>return Err("Changing cells must contain numbers or be empty.".into()),
                };
                inputs.push((row,col,fmt));
            }
        }
        let mut trial=self.calculation_copy();
        let unstable=trial.closure_of(&|f| f.expr.is_volatile() || f.expr.has_unsupported() || f.src.is_some());
        for at in [objective,constraint] {
            if let Some(Cell::Formula(id))=trial.cell(sheet,at.r1,at.c1) {
                if unstable[*id as usize] {return Err("Solver needs stable, supported formulas.".into());}
            }
        }
        let mut best:Option<(Vec<i32>,f64,f64)>=None;
        for i in 0..trials {
            let choice=[lo+(i%span) as i32,lo+(i/span) as i32];
            for (&(row,col,fmt),x) in inputs.iter().zip(choice) {
                trial.store(sheet,row,col,Some(Cell::Num(x as f64,fmt)));
                trial.pending.push((sheet,row,col));
            }
            trial.recalculate(false);
            let (Value::Num(y),Value::Num(value))=(trial.value_at(sheet,objective.r1,objective.c1),trial.value_at(sheet,constraint.r1,constraint.c1))
                else {return Err("The objective and constraint must stay numeric throughout the search.".into());};
            if !y.is_finite() || !value.is_finite(){return Err("Non-finite result. Check the search bounds.".into());}
            let allowed=match comparison {0=>value<=limit,1=>value>=limit,_=>value==limit};
            if allowed && best.as_ref().is_none_or(|b| if minimize {y<b.1} else {y>b.1}) {
                best=Some((choice[..inputs.len()].to_vec(),y,value));
            }
        }
        best.ok_or_else(||"No feasible combination. Nothing changed.".into())
    }

    /// Preview an entire generated table off the live workbook. The same
    /// expressions go through the ordinary group paste and undo on commit.
    pub fn preview_table(&self,sheet:u16,r:u32,c:u32,plan:&str)->Result<Vec<f64>,String>{
        if self.calculation_pending(){return Err("Recalculate the workbook before trying new inputs.".into());}
        if self.cell_count()>250_000 || self.formulas.len()>250_000 || plan.len()>262_144 {
            return Err("Use a smaller workbook or table for this preview.".into());
        }
        let mut trial=self.calculation_copy();
        let mut positions=Vec::new();
        let mut width=None;
        for (dy,line) in plan.split('\n').enumerate(){
            for (dx,text) in line.split('\t').enumerate(){
                let row=r.saturating_add(dy as u32);
                let col=c.saturating_add(dx as u32);
                if row>=MAX_ROW || col>=MAX_COL || positions.len()>=1000 ||
                    !text.starts_with("=TABLE(") || !text.ends_with(')'){
                    return Err("Choose up to 1,000 table results inside the sheet.".into());
                }
                self.check_editable(sheet,row,col)?;
                if self.cell(sheet,row,col).is_some(){return Err("The result area must be empty.".into());}
                trial.set_deferred(sheet,row,col,text)?;
                positions.push((row,col));
            }
            let count=line.split('\t').count();
            if width.replace(count).is_some_and(|n|n!=count){return Err("Use a rectangular table.".into());}
        }
        trial.finish_edit();
        positions.into_iter().map(|(row,col)|{
            if let Some(Cell::Formula(id))=trial.cell(sheet,row,col){
                let formula=&trial.formulas[*id as usize];
                if matches!(formula.expr,Expr::Func(formula::F::Table,_)){
                    if let Value::Num(value)=formula.value{
                        if value.is_finite(){return Ok(value);}
                    }
                }
            }
            Err(format!("No numeric result at {}{}. Check the model, direct input references and intermediate formulas.",formula::col_name(col),row+1))
        }).collect()
    }

    // Goal Seek works on calculation state only. Trials must not consume an undo
    // step, disturb the random stream, or change a workbook that the user cancels.
    pub fn goal_seek(&self, formula: Area, variable: Area, target: f64) -> Result<(f64, f64), String> {
        if !target.is_finite() || !formula.is_cell() || !variable.is_cell() {
            return Err("Choose two single cells and a finite numeric target.".into());
        }
        self.check_editable(variable.sheet, variable.r1, variable.c1)?;
        self.check_array_edit(variable)?;
        let Some(Cell::Formula(id)) = self.cell(formula.sheet, formula.r1, formula.c1) else {
            return Err("The result cell must contain a formula.".into());
        };
        let (start, fmt) = match self.cell(variable.sheet, variable.r1, variable.c1) {
            Some(Cell::Num(x, f)) if *f != Fmt::Bool => (*x, *f),
            None => (0.0, Fmt::General),
            _ => return Err("The changing cell must be a number or blank. Its formula or text was kept.".into()),
        };
        if self.cell_count() > 250_000 || self.formulas.len() > 250_000 {
            return Err("Goal Seek can preview workbooks with up to 250,000 populated cells.".into());
        }
        let mut trial = self.calculation_copy();
        if trial.closure_of(&|f| f.expr.is_volatile() || f.expr.has_unsupported() || f.src.is_some())[*id as usize] {
            return Err("Goal Seek needs a supported formula with a stable result.".into());
        }
        let mut evaluate = |x: f64| -> Option<f64> {
            if !x.is_finite() { return None; }
            trial.store(variable.sheet, variable.r1, variable.c1, Some(Cell::Num(x, fmt)));
            trial.pending.push((variable.sheet, variable.r1, variable.c1));
            trial.recalculate(false);
            match trial.formulas[*id as usize].value {
                Value::Num(y) if y.is_finite() && (y - target).is_finite() => Some(y),
                _ => None,
            }
        };
        let (x, y) = Self::seek_candidate(start, target, &mut evaluate)?;
        // A nearby integer is preferable only when a fresh calculation proves
        // that it reaches the target exactly. Never round the target itself.
        let integer = x.round();
        if (x - integer).abs() <= 1e-10 && integer != x && evaluate(integer) == Some(target) {
            return Ok((integer, target));
        }
        Ok((x, y))
    }

    fn seek_candidate(start: f64, target: f64, evaluate: &mut impl FnMut(f64) -> Option<f64>)
        -> Result<(f64, f64), String>
    {
        let failure = "No solution within tolerance. Check the target and changing cell. Nothing changed.";
        let tolerance = 1e-10 * target.abs().max(1.0);
        let initial = evaluate(start).ok_or("The formula must currently return a finite number.")?;
        if (initial - target).abs() <= tolerance { return Ok((start, initial)); }
        // Search on both sides of the starting value, trying a secant step
        // first. When the residual changes sign, use safeguarded bisection.
        let mut step = start.abs().max(1.0) * 0.01;
        let mut bracket = None;
        'search: for _ in 0..42 {
            for x in [start + step, start - step] {
                let Some(y) = evaluate(x) else { continue };
                if (y - target).abs() <= tolerance { return Ok((x, y)); }
                if (initial < target) != (y < target) {
                    bracket = Some((start, initial, x, y));
                    break 'search;
                }
                if y != initial {
                    let guess = start + (x - start) * (target - initial) / (y - initial);
                    if let Some(result) = evaluate(guess) {
                        if (result - target).abs() <= tolerance { return Ok((guess, result)); }
                        if (initial < target) != (result < target) {
                            bracket = Some((start, initial, guess, result));
                            break 'search;
                        }
                    }
                }
            }
            step *= 2.0;
        }
        let (mut lo, mut left, mut hi, mut right) = bracket.ok_or(failure)?;
        for _ in 0..96 {
            let fraction = (target - left) / (right - left);
            let x = lo + (hi - lo) * if (0.1..=0.9).contains(&fraction) { fraction } else { 0.5 };
            let y = evaluate(x).ok_or(failure)?;
            if (y - target).abs() <= tolerance { return Ok((x, y)); }
            if (left < target) == (y < target) { (lo, left) = (x, y); } else { (hi, right) = (x, y); }
        }
        Err(failure.into())
    }

    // Entry proposals are read-only. The usual input path performs validation,
    // calculation and undo only after the user accepts the formula.
    pub fn sum_proposal(&self, mut a: Area) -> Result<(u32, u32, String), String> {
        let s = a.sheet;
        self.check_editable(s, a.r1, a.c1)?;
        self.check_editable(s, a.r2, a.c2)?;
        let numeric = |r, c| matches!(self.value_at(s, r, c), Value::Num(_));
        let blank = |r, c| self.cell(s, r, c).is_none();
        let (row, col) = if a.is_cell() && blank(a.r1, a.c1) {
            let position = (a.r1, a.c1);
            if a.r1 > 0 && numeric(a.r1 - 1, a.c1) {
                a.r2 -= 1;
                while a.r1 > 0 && numeric(a.r1 - 1, a.c1) { a.r1 -= 1; }
            } else if a.c1 > 0 && numeric(a.r1, a.c1 - 1) {
                a.c2 -= 1;
                while a.c1 > 0 && numeric(a.r1, a.c1 - 1) { a.c1 -= 1; }
            } else {
                return Err("Select a range of numbers or a blank cell below or beside it.".into());
            }
            position
        } else if a.r1 == a.r2 && a.c1 != a.c2 {
            let col = if blank(a.r1, a.c2) { a.c2 -= 1; a.c2 + 1 } else { a.c2 + 1 };
            (a.r1, col)
        } else if a.c1 == a.c2 && a.r1 != a.r2 && blank(a.r2, a.c1) {
            a.r2 -= 1;
            (a.r2 + 1, a.c1)
        } else {
            (a.r2 + 1, a.c1)
        };
        self.check_editable(s, row, col)?;
        if !blank(row, col) { return Err("The total would overwrite a cell. Choose a blank destination.".into()); }
        self.check_array_edit(Area { sheet: s, r1: row, r2: row, c1: col, c2: col })?;
        let address = |r, c| format!("{}{}", formula::col_name(c), r + 1);
        let range = format!("{}:{}", address(a.r1, a.c1), address(a.r2, a.c2));
        let filtered = self.grid_filters.get(&s).is_some_and(|f| f.active && a.r2 >= f.start
            && a.r1 < f.start + f.matches.len() as u32
            && f.criteria.as_ref().is_none_or(|rule| a.c1 <= rule.last_col && a.c2 >= rule.first_col))
            || (a.r1..=a.r2).any(|r| self.filtered_row(s, r));
        let text = if filtered { format!("=SUBTOTAL(9;{range})") } else { format!("=SUM({range})") };
        Ok((row, col, text))
    }

    pub fn set_validation(&mut self, area: Area, condition: &str) -> Result<usize, String> {
        self.set_validation_rule(area, ValidationRule {
            original_name: None,
            condition: condition.into(), alert: ValidationAlert::Stop, title: String::new(), message: String::new(),
            show_help: false, help_title: String::new(), help_text: String::new(),
            base: None, allow_empty: true, list_display: ValidationListDisplay::Unsorted,
        })
    }

    pub(crate) fn set_validation_rule(&mut self, area: Area, rule: ValidationRule) -> Result<usize, String> {
        self.check_editable(area.sheet, area.r1, area.c1)?;
        self.check_editable(area.sheet, area.r2, area.c2)?;
        let count = (area.r2 - area.r1 + 1) as u64 * (area.c2 - area.c1 + 1) as u64;
        if count > 100000 || rule.condition.len() > 4096 {
            return Err("Choose up to 100,000 cells and a validation rule up to 4,096 bytes.".into());
        }
        for (title,text) in [(&rule.title,&rule.message),(&rule.help_title,&rule.help_text)] {
            if title.chars().count() > 255 || text.chars().count() > 4000
                || title.chars().any(|c| c.is_control() || matches!(c, '\u{fffe}' | '\u{ffff}'))
                || text.chars().any(|c| (c.is_control() && c != '\n' && c != '\t') || matches!(c, '\u{fffe}' | '\u{ffff}'))
            {
                return Err("Use a title of up to 255 characters and a message of up to 4,000 characters.".into());
            }
        }
        if rule.alert != ValidationAlert::Stop && !(rule.condition.starts_with("cell-content-is-whole-number()")
            || rule.condition.starts_with("cell-content-is-decimal-number()")
            || rule.condition.starts_with("is-true-formula(")
            || rule.condition.starts_with("cell-content-is-date()")
            || rule.condition.starts_with("cell-content-is-time()")
            || rule.condition.starts_with("cell-content-text-length")
            || rule.condition.starts_with("cell-content-is-in-list(") && rule.condition.ends_with(')'))
        {
            return Err("Choose a supported validation rule for this alert.".into());
        }
        let rule = Rc::new(rule);
        let mut changes = Vec::with_capacity(count as usize);
        for r in area.r1..=area.r2 {
            for c in area.c1..=area.c2 {
                let key = cell_key(area.sheet, r, c);
                changes.push((key, self.validations.insert(key, rule.clone())));
            }
        }
        self.undo.push(Step::Validation(changes));
        self.redo.clear();
        if self.undo.len() > MAX_UNDO_STEPS {
            self.undo.drop_oldest();
        }
        Ok(0)
    }

    pub fn set_row_visibility(&mut self, sheet: u16, start: u32, end: u32, hidden: bool) -> Result<usize, String> {
        self.check_editable(sheet, start, 0)?;
        if end<=start || end>MAX_ROW {return Err("Select rows within the sheet.".into());}
        if hidden && start==0 && end==MAX_ROW {return Err("Keep at least one row visible.".into());}
        let before = self.row_visibility.clone();
        self.row_visibility.retain(|edit| edit.sheet != sheet || edit.start < start || edit.end > end);
        self.row_visibility.push(RowVisibility { sheet, start, end, hidden });
        self.undo.push(Step::Visibility(before));
        self.redo.clear();
        if self.undo.len() > MAX_UNDO_STEPS {
            self.undo.drop_oldest();
        }
        Ok(self.recalc_subtotals())
    }

    pub fn set_filter_buttons(&mut self,sheet:u16,visible:bool)->Result<usize,String> {
        self.check_editable(sheet,0,0)?;
        let filter=self.grid_filters.get_mut(&sheet).filter(|f|f.active && f.criteria.is_some())
            .ok_or("Choose a table with an active grid filter.")?;
        if filter.buttons==visible {return Ok(0);}
        let before=Some(filter.clone());
        filter.buttons=visible;
        filter.modified=true;
        self.undo.push(Step::Filter{sheet,before});
        if self.undo.len()>MAX_UNDO_STEPS {self.undo.drop_oldest();}
        self.redo.clear();
        Ok(1)
    }

    pub fn set_grid_filter(&mut self, sheet: u16, start: u32, matches: Vec<bool>) -> Result<usize, String> {
        self.change_grid_filter(sheet, start, matches, None, None)
    }

    pub fn set_grid_filter_criteria(
        &mut self, sheet: u16, start: u32, matches: Vec<bool>,
        columns: (u32, u32), field: Option<u32>, query: &str,
    ) -> Result<usize, String> {
        self.set_grid_filter_rule(sheet, start, matches, columns, field, FilterOperator::Contains, query, false)
    }

    pub(crate) fn set_grid_filter_rule(
        &mut self, sheet: u16, start: u32, matches: Vec<bool>,
        columns: (u32, u32), field: Option<u32>, operator: FilterOperator, query: &str, case_sensitive: bool,
    ) -> Result<usize, String> {
        let clauses = vec![FilterClause { field, query: query.into(), operator, case_sensitive }];
        self.set_grid_filter_clauses(sheet, start, matches, columns, clauses, FilterJoin::All)
    }

    pub(crate) fn set_grid_filter_clauses(
        &mut self, sheet: u16, start: u32, matches: Vec<bool>,
        columns: (u32, u32), clauses: Vec<FilterClause>, join: FilterJoin,
    ) -> Result<usize, String> {
        let (first_col, last_col) = columns;
        if start == 0 {
            return Err("Invalid filter criteria.".into());
        }
        FilterCriteria::validate(first_col, last_col, &clauses)?;
        let current = self.grid_filters.get(&sheet);
        let same_range = current.is_some_and(|filter| {
            filter.start == start && filter.matches.len() == matches.len()
                && filter.criteria.as_ref().is_some_and(|rule| {
                    rule.first_col == first_col && rule.last_col == last_col
                })
        });
        let imported = current.filter(|_| same_range).and_then(|filter| filter.imported.clone());
        let name = current.filter(|filter| filter.imported.is_none() || same_range)
            .and_then(|filter| filter.criteria.as_ref()).map(|rule| rule.name.clone()).unwrap_or_else(|| {
                let stem = format!("HartOffice_Filter_{}", sheet as u32 + 1);
                let mut name = stem.clone();
                let mut suffix = 2;
                while self.database_range_names.contains(&name) || self.local_databases.contains_key(&name.to_uppercase()) {
                    name = format!("{stem}_{suffix}");
                    suffix += 1;
                }
                name
            });
        let criteria = FilterCriteria { name, first_col, last_col, clauses, join };
        self.change_grid_filter(sheet, start, matches, Some(criteria), imported)
    }

    fn change_grid_filter(
        &mut self, sheet: u16, start: u32, matches: Vec<bool>, criteria: Option<FilterCriteria>,
        imported: Option<ImportedFilter>,
    ) -> Result<usize, String> {
        self.check_editable(sheet, start, 0)?;
        if matches.len() > (MAX_ROW - start) as usize {
            return Err("The filter extends beyond the sheet.".into());
        }
        let before = if matches.is_empty() {
            let Some(filter) = self.grid_filters.get_mut(&sheet) else { return Ok(0) };
            let before = Some(filter.clone());
            filter.clear();
            before
        } else {
            let current = self.grid_filters.get(&sheet);
            let original_rows = current.and_then(|filter| filter.original_rows);
            let detached = current.and_then(|filter| {
                if filter.imported.is_some() && filter.imported != imported {
                    filter.imported.clone()
                } else {
                    filter.detached.clone()
                }
            });
            let buttons=current.filter(|f| f.active && f.start==start && f.matches.len()==matches.len()
                && f.criteria.as_ref().zip(criteria.as_ref()).is_some_and(|(a,b)|
                    a.first_col==b.first_col && a.last_col==b.last_col))
                .is_none_or(|f|f.buttons);
            self.grid_filters.insert(sheet, GridFilter {
                start, matches, buttons, active: true, criteria, original_rows, imported, detached, modified: true,
            })
        };
        self.undo.push(Step::Filter { sheet, before });
        self.redo.clear();
        if self.undo.len() > MAX_UNDO_STEPS {
            self.undo.drop_oldest();
        }
        Ok(self.recalc_subtotals())
    }

    // Resolve a manual hide at current coordinates. Filter visibility is
    // recomputed separately, and outline membership follows its own span.
    fn manual_hide_at(&self, sheet:u16, mut row:u32)->bool {
        if let Some(value)=self.override_row_hidden(sheet,row) {return value;}
        for op in self.line_ops.iter().rev().filter(|op|op.sheet==sheet && op.rows) {
            let Some(original)=op.inverse().index(row) else {return false;};
            row=original;
        }
        let runs=&self.sheets[sheet as usize].hidden;
        let i=runs.partition_point(|(_,end,_)| *end<=row);
        runs.get(i).is_some_and(|&(start,end,filtered)|start<=row && row<end && !filtered)
    }

    pub(crate) fn override_row_hidden(&self, sheet: u16, row: u32) -> Option<bool> {
        self.row_visibility.iter().rev().find(|edit| edit.sheet == sheet && edit.start <= row && row < edit.end)
            .map(|edit| edit.hidden)
    }

    pub(crate) fn group_rows(&mut self, sheet: u16, start: u32, end: u32) -> Result<usize, String> {
        self.check_editable(sheet, start, 0)?;
        if start >= end || end > MAX_ROW {
            return Err("Select rows within the sheet to group.".into());
        }
        self.check_title_overlap(sheet,true,start,end)?;
        let groups = || self.row_outlines.iter().filter(|group| group.sheet == sheet && !group.removed);
        let mut level = 1;
        for group in groups().filter(|group| group.start < end && start < group.end) {
            if (start, end) == (group.start, group.end) {
                return Err("The selected rows already form a group.".into());
            }
            if group.start <= start && end <= group.end {
                level += 1;
            } else {
                let contains_group = start <= group.start && group.end <= end;
                if !contains_group {
                    return Err("Select rows that contain an existing outline or sit within it.".into());
                }
            }
        }
        let index = self.row_outlines.iter().filter(|group| group.sheet == sheet)
            .map(|group| group.index).max().map_or(0, |index| index + 1);
        let before = self.row_outlines.clone();
        for group in &mut self.row_outlines {
            if group.sheet == sheet && !group.removed && start <= group.start && group.end <= end {
                group.level += 1;
            }
        }
        self.row_outlines.push(RowOutline {
            sheet, index, start, end, level, saved_collapsed: false, collapsed: false, authored: true, removed: false,
        });
        self.record_outline_groups(before, None);
        Ok(0)
    }

    pub(crate) fn ungroup_rows(&mut self, sheet: u16, index: u32) -> Result<usize, String> {
        self.check_editable(sheet, 0, 0)?;
        let group = self.row_outlines.iter().find(|group| group.sheet == sheet && group.index == index && !group.removed)
            .copied().ok_or("This outline no longer exists.")?;
        let before = self.row_outlines.clone();
        let visibility = if group.collapsed {
            let before = self.row_visibility.clone();
            self.row_visibility.push(RowVisibility { sheet, start: group.start, end: group.end, hidden: true });
            Some(before)
        } else {
            None
        };
        for outline in self.row_outlines.iter_mut().filter(|outline| outline.sheet == sheet && !outline.removed) {
            if outline.index == index {
                outline.removed = true;
            } else if outline.level > group.level && group.start <= outline.start && outline.end <= group.end {
                outline.level -= 1;
            }
        }
        self.record_outline_groups(before, visibility);
        Ok(0)
    }

    fn record_outline_groups(&mut self, groups: Vec<RowOutline>, visibility: Option<Vec<RowVisibility>>) {
        self.undo.push(Step::OutlineGroups { groups, visibility });
        self.redo.clear();
        if self.undo.len() > MAX_UNDO_STEPS { self.undo.drop_oldest(); }
    }

    /// Build a nested row outline for a selection with trailing summaries.
    /// Use direct, local range operands only. A total outside the selection
    /// must not group unrelated rows just because it references the selection.
    pub fn auto_outline_rows(&mut self, area:Area) -> Result<usize,String> {
        self.outline_from_summaries(area,true)
    }

    pub fn auto_outline_columns(&mut self,area:Area)->Result<usize,String> {
        self.outline_from_summaries(area,false)
    }

    fn outline_from_summaries(&mut self,area:Area,rows:bool)->Result<usize,String> {
        use formula::F;
        let sheet=area.sheet;
        self.check_editable(sheet,area.r2,area.c2)?;
        if rows && (area.r1>=area.r2 || area.c1>area.c2) {
            return Err("Select detail rows and the summary formulas beneath them.".into());
        }
        if !rows {
            if area.c1>=area.c2 || area.r1>area.r2 {
                return Err("Select detail columns and summary formulas on their right.".into());
            }
            if self.sheets[sheet as usize].structured_columns {
                return Err("Keep the existing column headers or group metadata on this sheet.".into());
            }
        }
        let mut proposed = BTreeSet::new();
        for fc in self.live_formulas().filter(|f|f.sheet==sheet && area.contains(f.row,f.col)) {
            let Expr::Func(function,args) = &fc.expr else {continue;};
            let operand = match (function,args.as_slice()) {
                (F::Sum|F::Average|F::Min|F::Max|F::Count|F::CountA|F::Product,[input]) => input,
                (F::Subtotal,[Expr::Num(_),input]) => input,
                _ => continue,
            };
            if !matches!(operand,Expr::Range(..)) || fc.refs.len()!=1 {continue;}
            let a=fc.refs[0];
            if rows && a.sheet==sheet && a.c1==fc.col && a.c2==fc.col &&
                a.r1>=area.r1 && a.r2==fc.row.saturating_sub(1) && a.r1<a.r2 {
                proposed.insert((a.r1,a.r2+1));
            } else if !rows && a.sheet==sheet && a.r1==fc.row && a.r2==fc.row &&
                a.c1>=area.c1 && a.c2+1==fc.col && a.c1<a.c2 {
                proposed.insert((a.c1,a.c2+1));
            }
        }
        if proposed.is_empty() {
            return Err(if rows {"Select a column of values with a range total directly below it."}
                else {"Select a row of values with a range total directly to the right."}.into());
        }
        let mut groups=if rows {self.row_outlines.clone()} else {self.column_outlines.clone()};
        let mut index=groups.iter().filter(|g|g.sheet==sheet).map(|g|g.index).max().map_or(0,|i|i+1);
        for g in groups.iter().filter(|g|g.sheet==sheet && !g.removed) {proposed.remove(&(g.start,g.end));}
        if proposed.is_empty() {return Err("The selection is already outlined.".into());}
        for (start,end) in proposed {
            self.check_title_overlap(sheet,rows,start,end)?;
            groups.push(RowOutline {sheet,index,start,end,level:1,saved_collapsed:false,collapsed:false,
                authored:true,removed:false});
            index+=1;
        }
        // Longer intervals that share a start precede the enclosed intervals.
        let mut ordered: Vec<_> = groups.iter_mut().filter(|g|g.sheet==sheet && !g.removed).collect();
        ordered.sort_by_key(|g|(g.start,std::cmp::Reverse(g.end)));
        let mut ends=Vec::new();
        for g in ordered {
            while ends.last().is_some_and(|&end|end<=g.start) {ends.pop();}
            if ends.last().is_some_and(|&end|end<g.end) {
                return Err("The summary ranges cross. Choose nested or separate groups.".into());
            }
            g.level=ends.len()+1;
            ends.push(g.end);
        }
        if rows {
            let before=std::mem::replace(&mut self.row_outlines,groups);
            self.record_outline_groups(before,None);
        } else {
            let before=std::mem::replace(&mut self.column_outlines,groups);
            self.remember_columns(before);
        }
        Ok(0)
    }

    /// The requested depth counts the levels to show above the collapsed
    /// boundary, so depth zero shows only the summary rows.
    pub fn show_row_level(&mut self, sheet:u16, depth:usize) -> Result<usize, String> {
        self.check_editable(sheet,0,0)?;
        let active = |group:&&RowOutline| group.sheet==sheet && !group.removed;
        let max = self.row_outlines.iter().filter(active).map(|g|g.level).max()
            .ok_or("This worksheet has no row groups.")?;
        if depth > max {return Err("Choose an available row outline level.".into());}
        if self.row_outlines.iter().filter(active).all(|g|g.collapsed==(g.level==depth+1)) {
            return Ok(0);
        }
        let before = self.row_outlines.clone();
        for group in self.row_outlines.iter_mut().filter(|g|g.sheet==sheet && !g.removed) {
            group.collapsed = group.level==depth+1;
        }
        self.record_outline_groups(before,None);
        Ok(0)
    }

    pub fn clear_row_outlines(&mut self, sheet:u16) -> Result<usize,String> {
        self.check_editable(sheet,0,0)?;
        if !self.row_outlines.iter().any(|g| g.sheet==sheet && !g.removed) {return Ok(0);}
        let before = self.row_outlines.clone();
        for group in self.row_outlines.iter_mut().filter(|g| g.sheet==sheet && !g.removed) {
            // Clear outline also reveals collapsed detail. Unlike individual
            // Ungroup it must not create new manually hidden row ranges.
            group.collapsed = false;
            group.removed = true;
        }
        self.record_outline_groups(before,None);
        Ok(0)
    }

    pub(crate) fn set_row_outline(&mut self, sheet: u16, index: u32, collapsed: bool) -> Result<usize, String> {
        self.check_editable(sheet, 0, 0)?;
        let group = self.row_outlines.iter_mut().find(|group| group.sheet == sheet && group.index == index && !group.removed)
            .ok_or("This outline no longer exists.")?;
        if group.collapsed != collapsed {
            let before = std::mem::replace(&mut group.collapsed, collapsed);
            self.undo.push(Step::Outline { sheet, index, collapsed: before });
            self.redo.clear();
            if self.undo.len() > MAX_UNDO_STEPS {
                self.undo.drop_oldest();
            }
        }
        Ok(0)
    }

    pub fn resize_row(&mut self, sheet: u16, row: u32, pixels: u32) -> Result<usize, String> {
        self.check_editable(sheet, row, 0)?;
        if row >= self.sheets[sheet as usize].extent().0 {
            return Err("Select a row within the used area.".into());
        }
        if !(1..=8192).contains(&pixels) {
            return Err("The row height is outside the supported range.".into());
        }
        let key = (sheet, row);
        let before = self.heights.insert(key, pixels);
        if before != Some(pixels) {
            self.undo.push(Step::Height { key, before });
            self.redo.clear();
            if self.undo.len() > MAX_UNDO_STEPS {
                self.undo.drop_oldest();
            }
        }
        Ok(0)
    }

    pub fn merged_ranges(&self, sheet: u16) -> Vec<Area> {
        let mut result: Vec<_> = self.sheets[sheet as usize].imported_merges.iter().filter_map(|src| {
            let mut a = *src;
            for op in self.line_ops.iter().filter(|op| op.sheet == sheet) {
                if op.rows { (a.r1,a.r2) = op.span(a.r1,a.r2)?; }
                else { (a.c1,a.c2) = op.span(a.c1,a.c2)?; }
            }
            (!a.is_cell()).then_some(a)
        }).collect();
        for &(a,add) in &self.merge_edits {
            if a.sheet != sheet { continue; }
            if add && !a.is_cell() { result.push(a); } else { result.retain(|v| *v != a); }
        }
        result
    }

    // No cell is moved or discarded by a merge. Native array fragments and
    // occupied non-anchor cells must be resolved before changing the view.
    pub fn merge_cells(&mut self, mut area: Area, add: bool) -> Result<usize, String> {
        self.check_editable(area.sheet,area.r1,area.c1)?;
        self.check_editable(area.sheet,area.r2,area.c2)?;
        if area.r1 > area.r2 || area.c1 > area.c2 { return Err("Select a rectangle.".into()); }
        if self.sheets[area.sheet as usize].compact_merges {
            return Err("This sheet uses a large repeated merge. Its original layout has been kept.".into());
        }
        let ranges = self.merged_ranges(area.sheet);
        if !add {
            area = *ranges.iter().find(|a| a.contains(area.r1,area.c1))
                .ok_or("Select a merged cell first.")?;
        } else {
            if area.is_cell() { return Err("Select two or more cells to merge.".into()); }
            if ranges.iter().any(|a| areas_overlap(*a,area)) {
                return Err("Unmerge the overlapping cells first.".into());
            }
            self.check_array_edit(area)?;
        }
        if u64::from(area.r2-area.r1+1) * u64::from(area.c2-area.c1+1) > 100_000 {
            return Err("Choose up to 100,000 cells for a merge.".into());
        }
        if add {
            for c in area.c1..=area.c2 {
                if let Some(col) = self.sheets[area.sheet as usize].cols.get(c as usize) {
                    let begin = area.r1 + u32::from(c == area.c1);
                    if begin <= area.r2 && !col.slice(begin,area.r2).0.is_empty() {
                        return Err("Move other values or formulas before merging. Only the top-left cell may contain data.".into());
                    }
                }
            }
        }
        self.merge_edits.push((area,add));
        self.undo.push(Step::Merge {redo:None});
        self.redo.clear();
        if self.undo.len() > MAX_UNDO_STEPS { self.undo.drop_oldest(); }
        Ok(0)
    }

    pub fn set_page_break(&mut self,sheet:u16,rows:bool,index:u32,enabled:bool)->Result<usize,String> {
        self.check_editable(sheet,if rows {index} else {0},if rows {0} else {index})?;
        if index==0 { return Err("Choose a row or column after the first.".into()); }
        let extent=self.sheets[sheet as usize].extent();
        if enabled && index>=if rows {extent.0} else {extent.1} {
            return Err("Choose a break inside the used cells.".into());
        }
        let key=(sheet,rows,index);
        let before=self.page_breaks.insert(key,enabled);
        if before!=Some(enabled) {
            self.undo.push(Step::PageBreak{key,before});
            self.redo.clear();
            if self.undo.len()>MAX_UNDO_STEPS {self.undo.drop_oldest();}
        }
        Ok(0)
    }

    /// Only changed axes get overrides. None in the map explicitly removes
    /// an imported band. A missing key preserves the package declaration.
    pub fn set_print_titles(&mut self,sheet:u16,rows:Option<(u32,u32)>,cols:Option<(u32,u32)>)
        ->Result<usize,String>
    {
        self.check_editable(sheet,0,0)?;
        let mut next=self.print_titles.clone();
        for (vertical,change) in [(true,rows),(false,cols)] {
            let Some((start,end))=change else {continue;};
            if self.sheets[sheet as usize].title_containers[vertical as usize] {
                return Err("This sheet has extra print title metadata. Keep the original headings.".into());
            }
            if (start,end)==(0,0) {next.insert((sheet,vertical),None);continue;}
            if start>=end || end>if vertical {MAX_ROW} else {MAX_COL} {
                return Err("Choose a print title range inside the worksheet.".into());
            }
            let groups=if vertical {&self.row_outlines} else {&self.column_outlines};
            if groups.iter().any(|g|g.sheet==sheet && !g.removed && start<g.end && end>g.start) {
                return Err("Choose headings outside the grouped rows or columns.".into());
            }
            next.insert((sheet,vertical),Some((start,end)));
        }
        if next!=self.print_titles {
            let previous=std::mem::replace(&mut self.print_titles,next);
            self.undo.push(Step::PrintTitles(previous));
            self.redo.clear();
            if self.undo.len()>MAX_UNDO_STEPS {self.undo.drop_oldest();}
        }
        Ok(0)
    }

    fn check_title_overlap(&self,sheet:u16,rows:bool,start:u32,end:u32)->Result<(),String> {
        if self.print_titles.get(&(sheet,rows)).copied().flatten()
            .is_some_and(|(first,last)|first<end && start<last) {
            return Err("Choose a group outside the repeating print titles.".into());
        }
        Ok(())
    }

    pub fn set_print_area(&mut self, sheet: u16, area: Option<Area>) -> Result<usize, String> {
        self.set_print_areas(sheet,area.as_slice())
    }

    /// Keep the original single-range contract and order every additional
    /// rectangle after the first. An empty slice explicitly clears the list.
    pub fn set_print_areas(&mut self,sheet:u16,areas:&[Area])->Result<usize,String> {
        self.check_editable(sheet,0,0)?;
        if areas.len()>256 {return Err("Choose up to 256 print ranges.".into());}
        for (i,a) in areas.iter().enumerate() {
            if a.sheet != sheet || a.r1 > a.r2 || a.c1 > a.c2 { return Err("Choose a local print area.".into()); }
            self.check_editable(sheet, a.r2, a.c2)?;
            if areas[..i].contains(a) {return Err("This print range is already in the list.".into());}
        }
        let area=areas.first().copied();
        let before=self.print_areas.insert(sheet,area);
        let extra=self.extra_print_areas.remove(&sheet).unwrap_or_default();
        let following=areas.get(1..).unwrap_or_default();
        if !following.is_empty() {self.extra_print_areas.insert(sheet,following.to_vec());}
        if before!=Some(area) || extra!=following {
            self.undo.push(Step::PrintArea {sheet,before,extra});
            self.redo.clear();
            if self.undo.len() > MAX_UNDO_STEPS { self.undo.drop_oldest(); }
        }
        Ok(0)
    }

    pub fn remove_page_shape(&mut self,sheet:u16,id:u32,name:&str,source:Option<&crate::ods::Original>)->Result<usize,String>{
        self.check_editable(sheet,0,0)?;
        let step=if id>0 {
            let shape=self.page_shapes.get(&id).ok_or("Drawing no longer available.")?;
            if shape.sheet!=sheet || !name.is_empty(){return Err("Choose a drawing on this sheet.".into());}
            Step::PageShape{id,before:self.page_shapes.remove(&id)}
        } else {
            let key=(sheet,name.to_owned());
            if name.is_empty() || self.shape_positions.get(&key)==Some(&REMOVED_SHAPE){
                return Err("Choose a named drawing that is still on this sheet.".into());
            }
            let original=source.ok_or("No original drawing.")?;
            crate::ods::check_shape_position(original,key.clone(),REMOVED_SHAPE)?;
            let before=self.shape_positions.insert(key.clone(),REMOVED_SHAPE);
            Step::ShapePosition{key,before}
        };
        self.undo.push(step);
        if self.undo.len()>MAX_UNDO_STEPS{self.undo.drop_oldest();}
        self.redo.clear();
        Ok(0)
    }

    pub fn move_page_shape(&mut self,sheet:u16,name:&str,geometry:[u32;4],source:&crate::ods::Original)->Result<usize,String>{
        self.check_editable(sheet,0,0)?;
        let [x,y,w,h]=geometry;
        if name.is_empty() || x>1_000_000 || y>1_000_000 ||
            !(100..=200_000).contains(&w) || !(100..=200_000).contains(&h) {
            return Err("Check the drawing name, dimensions and position.".into());
        }
        let key=(sheet,name.to_owned());
        if self.shape_positions.get(&key)==Some(&REMOVED_SHAPE){return Err("The drawing was removed.".into());}
        if self.shape_positions.get(&key)==Some(&geometry){return Ok(0);}
        crate::ods::check_shape_position(source,key.clone(),geometry)?;
        let before=self.shape_positions.insert(key.clone(),geometry);
        self.undo.push(Step::ShapePosition{key,before});
        if self.undo.len()>MAX_UNDO_STEPS{self.undo.drop_oldest();}
        self.redo.clear();
        Ok(0)
    }

    pub fn page_shape(&mut self,id:u32,item:PageShape)->Result<usize,String>{
        self.check_editable(item.sheet,0,0)?;
        let [x,y,w,h]=item.geometry;
        let line=matches!(item.kind,2|3);
        if item.kind>3 || x>1_000_000 || y>1_000_000 ||
            w>200_000 || h>200_000 || (line && (w.max(h)<100 || item.thickness==0)) ||
            (!line && (w<100 || h<100)) ||
            item.stroke>0xffffff || item.fill>0xffffff || item.thickness>1000 ||
            item.title.chars().count()>256 || item.title.chars().any(|c|c.is_control() || matches!(c,'\u{fffe}'|'\u{ffff}')){
            return Err("Check the drawing, position, dimensions, title and colours.".into());
        }
        let key=if id==0 {
            (1..=4096).find(|i|!self.page_shapes.contains_key(i)).ok_or("No more drawing slots.")?
        } else {
            let prior=self.page_shapes.get(&id).ok_or("Drawing no longer available.")?;
            if prior.sheet!=item.sheet {return Err("Select a drawing on this sheet.".into());}
            if prior==&item {return Ok(0);}
            id
        };
        let before=self.page_shapes.insert(key,item);
        self.undo.push(Step::PageShape{id:key,before});
        if self.undo.len()>MAX_UNDO_STEPS{self.undo.drop_oldest();}
        self.redo.clear();
        Ok(0)
    }

    pub fn insert_picture(&mut self, sheet:u16, row:u32, col:u32, width:u32, height:u32, bytes:&[u8],
        reserved:&[String]) -> Result<usize,String> {
        self.insert_described_picture(sheet,row,col,width,height,bytes,reserved,"","")
    }

    pub fn insert_described_picture(&mut self,sheet:u16,row:u32,col:u32,width:u32,height:u32,
        bytes:&[u8],reserved:&[String],title:&str,description:&str)->Result<usize,String> {
        if title.chars().count()>256 || description.chars().count()>4096 ||
            title.chars().chain(description.chars()).any(|c|c<' ' && !matches!(c,'\n'|'\t'|'\r') || matches!(c,'\u{fffe}'|'\u{ffff}')) {
            return Err("Use up to 256 title characters and 4,096 description characters without control codes.".into());
        }
        self.check_editable(sheet,row,col)?;
        let key=cell_key(sheet,row,col);
        if self.pictures.contains_key(&key) {return Err("Choose another anchor cell for this image.".into());}
        if bytes.len()>8*1024*1024 || width==0 || height==0 || width>100_000 || height>100_000 {
            return Err("Use an image up to 8 MiB and dimensions up to 1,000 mm.".into());
        }
        let (suffix,media)=if bytes.starts_with(b"\x89PNG\r\n\x1a\n") { ("png","image/png") }
            else if bytes.starts_with(&[255,216,255]) { ("jpg","image/jpeg") }
            else {return Err("Choose a PNG or JPEG file.".into());};
        let path=(1..=4096).map(|i|format!("Pictures/HartImage{i}.{suffix}"))
            .find(|name|!reserved.contains(name) && !self.pictures.values().any(|p| p.path==*name))
            .ok_or("No free image slot.")?;
        self.pictures.insert(key,Picture {path,media,bytes:Rc::from(bytes),width,height,title:title.to_owned(),description:description.to_owned()});
        self.undo.push(Step::Picture {key,previous:None});
        if self.undo.len()>MAX_UNDO_STEPS {self.undo.drop_oldest();}
        self.redo.clear();
        Ok(0)
    }

    // Crop values use the ODF order top, right, bottom, left. Store
    // hundredths of a millimetre, independently of display zoom.
    pub fn set_picture_crop(&mut self,sheet:u16,path:&str,crop:[u32;4],source:Option<&crate::ods::Original>)->Result<usize,String>{
        self.check_editable(sheet,0,0)?;
        if !path.starts_with("Pictures/") || path[9..].contains(['/',':','\\','\0']) ||
            crop.iter().any(|v|*v>100_000){return Err("Invalid picture or crop dimensions.".into());}
        self.check_picture_source(sheet,path,source)?;
        if self.picture_crops.get(path)==Some(&crop){return Ok(0);}
        let previous=self.picture_crops.insert(path.to_string(),crop);
        self.undo.push(Step::PictureCrop{path:path.to_string(),previous});
        if self.undo.len()>MAX_UNDO_STEPS {self.undo.drop_oldest();}
        self.redo.clear();
        Ok(0)
    }

    fn check_picture_source(&self,sheet:u16,path:&str,source:Option<&crate::ods::Original>)->Result<(),String>{
        if let Some((&key,_))=self.pictures.iter().find(|(_,p)|p.path==path) {
            if key>>32!=sheet as u64 {return Err("The picture is on another sheet.".into());}
        } else {
            crate::ods::unique_picture(source.ok_or("No such picture.")?,sheet,path)?;
        }
        Ok(())
    }

    /// Keep a frame's colour settings independent of the bitmap.
    pub fn set_picture_tone(&mut self,sheet:u16,path:&str,values:[i32;6],source:Option<&crate::ods::Original>)->Result<usize,String>{
        let mut next=self.picture_tones.get(path).copied().unwrap_or([0,0,0,0,0,100,-1,-1]);
        next[..6].copy_from_slice(&values);
        self.set_picture_appearance(sheet,path,next,source)
    }

    pub fn set_picture_appearance(&mut self,sheet:u16,path:&str,values:[i32;8],source:Option<&crate::ods::Original>)->Result<usize,String>{
        self.check_editable(sheet,0,0)?;
        if (values[6],values[7])!=(-1,-1) && (!(0..=3).contains(&values[6]) || !(0..=100).contains(&values[7])) {
            return Err("Check the graphic mode and transparency.".into());
        }
        if !path.starts_with("Pictures/") || path[9..].contains(['/',':','\\','\0']) ||
            values[..5].iter().any(|v|!(-100..=100).contains(v)) || !(10..=1000).contains(&values[5]) {
            return Err("Check the image name, colour percentages and gamma.".into());
        }
        self.check_picture_source(sheet,path,source)?;
        if self.picture_tones.get(path)==Some(&values){return Ok(0);}
        let previous=self.picture_tones.insert(path.to_string(),values);
        self.undo.push(Step::PictureTone{path:path.to_string(),previous});
        if self.undo.len()>MAX_UNDO_STEPS {self.undo.drop_oldest();}
        self.redo.clear();
        Ok(0)
    }

    pub fn replace_picture(&mut self,sheet:u16,path:&str,bytes:&[u8],source:Option<&crate::ods::Original>)->Result<usize,String> {
        self.check_editable(sheet,0,0)?;
        if !path.starts_with("Pictures/") || path[9..].contains(['/',':','\\','\0']) || bytes.len()>8<<20 {
            return Err("Choose a local picture up to 8 MiB.".into());
        }
        let kind=|b:&[u8]| if b.starts_with(b"\x89PNG\r\n\x1a\n"){1}
            else if b.starts_with(&[255,216,255]){2} else {0};
        if kind(bytes)==0 {return Err("Use PNG or JPEG data.".into());}
        let step=if let Some((&key,pic))=self.pictures.iter().find(|(_,p)|p.path==path) {
            if key>>32!=sheet as u64 || kind(bytes)!=kind(&pic.bytes) {return Err("Picture type or sheet changed.".into());}
            if pic.bytes.as_ref()==bytes {return Ok(0);}
            let mut next=pic.clone();
            next.bytes=Rc::from(bytes);
            Step::Picture{key,previous:self.pictures.insert(key,next)}
        } else {
            let src=source.ok_or("No such picture.")?;
            let original=crate::ods::unique_picture(src,sheet,path)?;
            if kind(bytes)!=kind(&original) {return Err("Keep the original picture format.".into());}
            if bytes==self.raster_edits.get(path).map_or(original.as_slice(),|b|b.as_ref()){return Ok(0);}
            let previous=if bytes==original {self.raster_edits.remove(path)}
                else {self.raster_edits.insert(path.to_string(),Rc::from(bytes))};
            Step::Raster{path:path.to_string(),previous}
        };
        self.undo.push(step);
        if self.undo.len()>MAX_UNDO_STEPS {self.undo.drop_oldest();}
        self.redo.clear();
        Ok(0)
    }

    // A pane change is a view setting. Undoing the first edit restores the
    // document's original settings, including ordinary non-frozen splits.
    // Positions and sizes use hundredths of a millimetre, as in the native view.
    pub fn place_frame(&mut self, sheet:u16, path:&str, geometry:[u32;4]) -> Result<usize,String> {
        self.check_editable(sheet,0,0)?;
        let path=path.strip_prefix("./").unwrap_or(path);
        if path.is_empty() || path.contains([':', '\\','\0']) || path.split('/').any(|part| matches!(part,""|"."|"..")) {
            return Err("Choose a local object.".into());
        }
        let [x,y,w,h]=geometry;
        if x>1_000_000 || y>1_000_000 || !(1200..=200_000).contains(&w) || !(1600..=200_000).contains(&h) {
            return Err("Use positive dimensions of at least 12 × 16 mm and at most 2,000 mm.".into());
        }
        let key=(sheet,path.to_owned());
        let before=self.frame_edits.insert(key.clone(),geometry);
        if before!=Some(geometry) {
            self.undo.push(Step::Frame {key,before});
            if self.undo.len()>MAX_UNDO_STEPS {self.undo.drop_oldest();}
            self.redo.clear();
        }
        Ok(0)
    }

    pub fn freeze_panes(&mut self, sheet: u16, rows: u32, columns: u32) -> Result<usize, String> {
        self.check_editable(sheet, rows, columns)?;
        let before = self.pane_edits.insert(sheet, (rows, columns));
        if before != Some((rows, columns)) {
            self.undo.push(Step::Panes { sheet, before });
            self.redo.clear();
            if self.undo.len() > MAX_UNDO_STEPS { self.undo.drop_oldest(); }
        }
        Ok(0)
    }

    // Manual hides are independent of an outline. Any collapsed ancestor
    // takes precedence. Expanding an imported group must undo its saved hide.
    pub(crate) fn column_display(&self)->FxMap<(u16,u32),bool> {
        let mut visible=self.column_visibility.clone();
        for group in &self.column_outlines {
            if group.collapsed && !group.removed {
                for col in group.start..group.end {visible.insert((group.sheet,col),true);}
            } else if group.saved_collapsed {
                for col in group.start..group.end {visible.entry((group.sheet,col)).or_insert(false);}
            }
        }
        visible
    }

    fn remember_columns(&mut self,previous:Vec<RowOutline>) {
        self.undo.push(Step::ColumnGroups(previous));
        self.redo.clear();
        if self.undo.len()>MAX_UNDO_STEPS {self.undo.drop_oldest();}
    }

    pub fn group_columns(&mut self,sheet:u16,start:u32,end:u32)->Result<usize,String> {
        self.check_editable(sheet,0,start)?;
        if start>=end || end>MAX_COL || (start==0 && end==MAX_COL) {
            return Err("Select a column range smaller than the whole worksheet.".into());
        }
        if self.sheets[sheet as usize].structured_columns {
            return Err("This sheet has column headers or extra group metadata. Keep its existing structure.".into());
        }
        self.check_title_overlap(sheet,false,start,end)?;
        let mut level=1;
        let mut index=0;
        for group in self.column_outlines.iter().filter(|g|g.sheet==sheet) {
            index=index.max(group.index+1);
            if group.removed || start>=group.end || end<=group.start {continue;}
            if (start,end)==(group.start,group.end) {
                return Err("The selected columns already form a group.".into());
            }
            if start>=group.start && end<=group.end {level+=1;}
            else if start>group.start || end<group.end {
                return Err("Choose separate or nested column groups.".into());
            }
        }
        let previous=self.column_outlines.clone();
        for child in self.column_outlines.iter_mut().filter(|g|g.sheet==sheet && !g.removed &&
                start<=g.start && g.end<=end) {
            child.level+=1;
        }
        self.column_outlines.push(RowOutline {sheet,index,start,end,level,
            saved_collapsed:false,collapsed:false,authored:true,removed:false});
        self.remember_columns(previous);
        Ok(0)
    }

    pub fn remove_column_outline(&mut self,sheet:u16,which:Option<u32>)->Result<usize,String> {
        self.check_editable(sheet,0,0)?;
        if self.sheets[sheet as usize].structured_columns {
            return Err("This sheet has column headers or extra group metadata. Keep its existing structure.".into());
        }
        let mut changes=Vec::new();
        let previous=self.column_outlines.clone();
        let active=|g:&&RowOutline|g.sheet==sheet && !g.removed;
        let mut groups=self.column_outlines.iter().filter(active);
        if let Some(index)=which {
            let group=groups.find(|g|g.index==index).copied().ok_or("This column group no longer exists.")?;
            // Ungroup retains folded detail as a manual hide. Clear outlines
            // reveals detail instead, preserving other visibility overrides.
            if group.collapsed {
                for c in group.start..group.end {
                    let key=(sheet,c);
                    let before=self.column_visibility.insert(key,true);
                    if before!=Some(true) {changes.push((key,before));}
                }
            }
            for g in self.column_outlines.iter_mut().filter(|g|g.sheet==sheet && !g.removed) {
                if g.index==index {
                    g.removed=true;
                    g.collapsed=false;
                } else if group.start<=g.start && g.end<=group.end && g.level>group.level {
                    g.level-=1;
                }
            }
        } else {
            if groups.next().is_none() {return Ok(0);}
            for g in self.column_outlines.iter_mut().filter(|g|g.sheet==sheet && !g.removed) {
                g.removed=true;
                g.collapsed=false;
            }
        }
        if changes.is_empty() {
            self.remember_columns(previous);
        } else {
            self.undo.push(Step::Group(vec![Step::ColumnVisibility(changes),Step::ColumnGroups(previous)]));
            self.redo.clear();
            if self.undo.len()>MAX_UNDO_STEPS {self.undo.drop_oldest();}
        }
        Ok(0)
    }

    pub fn show_column_level(&mut self,sheet:u16,depth:usize)->Result<usize,String> {
        self.check_editable(sheet,0,0)?;
        let max=self.column_outlines.iter().filter(|g|g.sheet==sheet && !g.removed)
            .map(|g|g.level).max().ok_or("There are no column groups.")?;
        if depth>max {return Err("Choose an existing outline level.".into());}
        let previous=self.column_outlines.clone();
        let mut changed=false;
        for group in self.column_outlines.iter_mut().filter(|g|g.sheet==sheet && !g.removed) {
            let collapsed=group.level==depth+1;
            changed|=group.collapsed!=collapsed;
            group.collapsed=collapsed;
        }
        if changed {self.commit_column_groups(sheet,previous)?;}
        Ok(0)
    }

    pub fn expand_column_detail(&mut self,sheet:u16,index:u32)->Result<usize,String> {
        self.check_editable(sheet,0,0)?;
        let g=self.column_outlines.iter().find(|g|g.sheet==sheet && g.index==index && !g.removed)
            .ok_or("Choose an existing column group.")?;
        let (first,end)=(g.start,g.end);
        let previous=self.column_outlines.clone();
        let mut changed=false;
        for group in self.column_outlines.iter_mut().filter(|g|g.sheet==sheet && !g.removed &&
                first<=g.start && g.end<=end) {
            changed|=group.collapsed;
            group.collapsed=false;
        }
        if changed { self.remember_columns(previous); }
        Ok(0)
    }

    fn commit_column_groups(&mut self,sheet:u16,previous:Vec<RowOutline>)->Result<(),String> {
        let view=self.column_display();
        if (0..MAX_COL).all(|col|view.get(&(sheet,col)).copied().unwrap_or_else(||
            self.imported_hidden_columns.contains_key(&(sheet,col)))) {
            self.column_outlines=previous;
            return Err("Keep at least one column visible.".into());
        }
        self.remember_columns(previous);
        Ok(())
    }

    pub fn set_column_outline(&mut self,sheet:u16,index:u32,collapsed:bool)->Result<usize,String> {
        self.check_editable(sheet,0,0)?;
        let previous=self.column_outlines.clone();
        let group=self.column_outlines.iter_mut().find(|g|g.sheet==sheet && g.index==index && !g.removed)
            .ok_or("This column group is no longer available.")?;
        if group.collapsed==collapsed {return Ok(0);}
        group.collapsed=collapsed;
        self.commit_column_groups(sheet,previous)?;
        Ok(0)
    }

    pub fn set_column_visibility(&mut self,sheet:u16,start:u32,last:u32,hidden:bool)->Result<usize,String>{
        if last<start || last>=MAX_COL {return Err("Choose columns inside the worksheet.".into());}
        self.check_editable(sheet,0,start)?;
        if hidden && (0..MAX_COL).all(|c|(start..=last).contains(&c) ||
            self.column_visibility.get(&(sheet,c))==Some(&true)){
            return Err("Keep at least one column visible.".into());
        }
        let mut changes=Vec::new();
        for c in start..=last {
            let key=(sheet,c);
            let previous=self.column_visibility.insert(key,hidden);
            if previous!=Some(hidden) {changes.push((key,previous));}
        }
        if !changes.is_empty() {
            self.undo.push(Step::ColumnVisibility(changes));
            self.redo.clear();
            if self.undo.len()>MAX_UNDO_STEPS {self.undo.drop_oldest();}
        }
        Ok(0)
    }

    // Commit a measured selection as one action, after checking every
    // width or height. Undo restores saved sizes as well as automatic ones.
    pub fn resize_selection(&mut self,sheet:u16,rows:bool,items:&[(u32,u32)])->Result<usize,String>{
        if items.is_empty() || items.len()>100_000 || items.windows(2).any(|p|p[1].0<=p[0].0) {
            return Err("Choose an ordered set of up to 100,000 rows or columns.".into());
        }
        for &(index,size) in items {
            self.check_editable(sheet,if rows {index}else{0},if rows {0}else{index})?;
            if !(1..=8192).contains(&size) {return Err("Choose a size between 1 and 8,192 pixels.".into());}
        }
        let sizes=if rows {&mut self.heights}else{&mut self.widths};
        let mut previous=Vec::new();
        for &(index,size) in items {
            let old=sizes.insert((sheet,index),size);
            if old!=Some(size) {previous.push((index,old));}
        }
        if !previous.is_empty() {
            self.undo.push(Step::Dimensions{rows,sheet,previous});
            self.redo.clear();
            if self.undo.len()>MAX_UNDO_STEPS {self.undo.drop_oldest();}
        }
        Ok(0)
    }

    pub fn resize_column(&mut self, sheet: u16, col: u32, pixels: u32) -> Result<usize, String> {
        self.check_editable(sheet, 0, col)?;
        if !(1..=8192).contains(&pixels) {
            return Err("The column width is outside the supported range.".into());
        }
        let key = (sheet, col);
        let before = self.widths.insert(key, pixels);
        if before != Some(pixels) {
            self.undo.push(Step::Width { key, before });
            self.redo.clear();
            if self.undo.len() > MAX_UNDO_STEPS {
                self.undo.drop_oldest();
            }
        }
        Ok(0)
    }

    // Only overrides are stored. An empty override removes the original annotation.
    /// Present the same note locations as the grid, including edits that
    /// override a saved note. Never expand repeated sheet blocks for a menu.
    pub fn navigation_notes(&self) -> (Vec<(u16,u32,u32,String)>,bool) {
        let mut notes=BTreeMap::new();
        let mut partial=false;
        for (index,sh) in self.sheets.iter().enumerate() {
            if sh.tab_hidden || sh.scenario.is_some() {continue;}
            let owner=index as u16;
            for original in &sh.imported_notes {
                if !original.is_cell() {partial=true;continue;}
                let Some((r,c))=self.note_anchor(owner,original.r1,original.c1) else {continue;};
                if self.comments.contains_key(&cell_key(owner,r,c)) {continue;}
                if let Some(note)=sh.saved_notes.get(&cell_key(owner,original.r1,original.c1)) {
                    if !note.text.is_empty() {notes.insert((owner,r,c),note.text.as_str());}
                } else {partial=true;}
            }
        }
        for (&key,note) in &self.comments {
            let owner=(key>>32) as u16;
            let Some(sh)=self.sheets.get(owner as usize) else {continue;};
            if !sh.tab_hidden && sh.scenario.is_none() && !note.text.is_empty() {
                notes.insert((owner,(key&0xfffff) as u32,((key>>20)&0xfff) as u32),note.text.as_str());
            }
        }
        partial|=notes.len()>5000;
        let entries=notes.into_iter().take(5000).map(|((s,r,c),text)|
            (s,r,c,text.chars().take(100).collect())).collect();
        (entries,partial)
    }

    pub fn comment(&mut self, sheet: u16, row: u32, col: u32, text: &str) -> Result<usize, String> {
        self.check_editable(sheet, row, col)?;
        if text.len() > 65535 {
            return Err("The comment is too long.".into());
        }
        let key = cell_key(sheet, row, col);
        let preserve_metadata = self.comments.get(&key)
            .is_none_or(|edit| edit.preserve_metadata && !edit.text.is_empty());
        let source = self.comments.get(&key).and_then(|edit| edit.source.clone())
            .filter(|_| preserve_metadata && !text.is_empty());
        let mut edit = CommentEdit { text:text.into(), preserve_metadata, source };
        crate::ods::transferred_comment(&mut edit)?;
        let before = self.comments.insert(key, edit);
        self.undo.push(Step::Comment { key, before });
        self.redo.clear();
        if self.undo.len() > MAX_UNDO_STEPS {
            self.undo.drop_oldest();
        }
        Ok(0)
    }

    pub fn set_display_options(&mut self, grid: bool, zeros: bool) {
        self.set_grid_options(grid, zeros, self.grid_color);
    }

    pub fn set_grid_options(&mut self, grid: bool, zeros: bool, color: Option<u32>) {
        self.set_view_options(grid, zeros, color, self.sheet_tabs);
    }

    pub fn set_view_options(&mut self, grid: bool, zeros: bool, color: Option<u32>, tabs: bool) {
        let options = (grid, zeros);
        let color = color.filter(|v| *v <= 0xffffff);
        if self.display_edit.unwrap_or(self.display_options) == options && color == self.grid_color && tabs == self.sheet_tabs { return; }
        self.undo.push(Step::DisplayOptions(self.display_edit, self.grid_color, self.sheet_tabs));
        self.grid_color = color;
        self.sheet_tabs = tabs;
        self.display_edit = (options != self.display_options || color != self.loaded_grid_color ||
            tabs != self.loaded_sheet_tabs).then_some(options);
        self.redo.clear();
        if self.undo.len() > MAX_UNDO_STEPS { self.undo.drop_oldest(); }
    }

    pub fn match_options(&self) -> MatchOptions {
        MatchOptions {
            case_sensitive: self.case_sensitive, whole_cell: self.criteria_whole_cell,
            pattern: self.criteria_pattern,
        }
    }

    fn apply_matching(&mut self, options: MatchOptions) {
        self.case_sensitive = options.case_sensitive;
        self.criteria_whole_cell = options.whole_cell;
        self.criteria_pattern = options.pattern;
    }

    pub fn set_iteration(&mut self, next: Option<IterationSettings>) -> Result<usize, String> {
        self.set_calculation(next, self.match_options())
    }

    pub fn set_calculation(&mut self, next: Option<IterationSettings>, matching: MatchOptions) -> Result<usize, String> {
        self.set_calculation_options(next, matching, self.automatic_calculation)
    }

    pub fn set_calculation_options(&mut self, next: Option<IterationSettings>, matching: MatchOptions,
                                   automatic: bool) -> Result<usize, String> {
        if let Some(settings) = next {
            if !(1..=10_000).contains(&settings.steps) {
                return Err("Choose between 1 and 10,000 steps.".into());
            }
            if !settings.tolerance.is_finite() || settings.tolerance < 0.0 {
                return Err("Enter a non-negative minimum change.".into());
            }
        }
        let before = self.match_options();
        if self.iteration == next && matching == before && self.automatic_calculation == automatic { return Ok(0); }
        self.undo.push(Step::Calculation(self.iteration, before, self.automatic_calculation));
        self.automatic_calculation = automatic;
        self.apply_matching(matching);
        self.redo.clear();
        if self.undo.len() > MAX_UNDO_STEPS { self.undo.drop_oldest(); }
        self.iteration = next;
        Ok(self.recalc_all())
    }

    /// Switch the interpretation of existing formula calls, without editing their text.
    pub fn set_openoffice_417(&mut self, enabled: bool) -> usize {
        if self.openoffice_417 == enabled { return 0; }
        self.undo.push(Step::CalculationProfile(self.openoffice_417));
        self.redo.clear();
        if self.undo.len() > MAX_UNDO_STEPS { self.undo.drop_oldest(); }
        self.openoffice_417 = enabled;
        self.recalc_all()
    }

    pub fn set_description(&mut self, next:DocumentDescription) -> Result<usize,String> {
        let old=self.description.as_mut().ok_or("Keep the original document properties in this file.")?;
        if !next.valid() {return Err("Use plain text and one keyword per line, up to 128 keywords of 255 characters.".into());}
        if *old==next {return Ok(0);}
        let prior=std::mem::replace(old,next);
        self.undo.push(Step::Description(Box::new(prior),self.description_changed));
        self.description_changed=true;
        if self.undo.len()>MAX_UNDO_STEPS {self.undo.drop_oldest();}
        self.redo.clear();
        Ok(1)
    }

    // Reverses the last edit; None when there is nothing to undo.
    pub fn undo(&mut self) -> Option<usize> {
        self.automatic_filter_blocked = false;
        let (revision, step) = self.undo.entries.pop()?;
        let (inverse, n) = self.reverse(step, -1);
        self.redo.push((revision, inverse));
        Some(n)
    }

    pub fn redo(&mut self) -> Option<usize> {
        self.automatic_filter_blocked = false;
        let (revision, step) = self.redo.pop()?;
        let (inverse, n) = self.reverse(step, 1);
        self.undo.entries.push((revision, inverse));
        Some(n)
    }

    fn reverse(&mut self, step: Step, direction: i32) -> (Step, usize) {
        match step {
            Step::ArrayCells { changes, before } => {
                let previous = std::mem::replace(&mut self.native_arrays, before);
                let inverse = self.apply(changes);
                (Step::ArrayCells { changes: inverse, before: previous }, self.after_cell_edit())
            }
            Step::Cells(changes) => {
                let inverse = self.apply(changes);
                (Step::Cells(inverse), self.after_cell_edit())
            }
            Step::Group(steps) => {
                let mut inverse = Vec::with_capacity(steps.len());
                let mut recalculated = 0;
                for item in steps.into_iter().rev() {
                    let (item, count) = self.reverse(item, direction);
                    inverse.push(item);
                    recalculated += count;
                }
                (Step::Group(inverse), recalculated)
            }
            Step::SubtotalSettings(settings) => {
                let before = std::mem::replace(&mut self.subtotal_settings, settings);
                (Step::SubtotalSettings(before), 0)
            }
            Step::Outline { sheet, index, collapsed } => {
                let before = self.row_outlines.iter_mut().find(|group| group.sheet == sheet && group.index == index)
                    .map_or(collapsed, |group| std::mem::replace(&mut group.collapsed, collapsed));
                (Step::Outline { sheet, index, collapsed: before }, 0)
            }
            Step::OutlineGroups { groups, visibility } => {
                let groups = std::mem::replace(&mut self.row_outlines, groups);
                let visibility = visibility.map(|value| std::mem::replace(&mut self.row_visibility, value));
                (Step::OutlineGroups { groups, visibility }, 0)
            }
            Step::Filter { sheet, before } => {
                let previous = match before {
                    Some(filter) => self.grid_filters.insert(sheet, filter),
                    None => self.grid_filters.remove(&sheet),
                };
                (Step::Filter { sheet, before: previous }, self.recalc_subtotals())
            }
            Step::FilterOutput { changes, before } => {
                let previous = std::mem::replace(&mut self.filter_outputs, before);
                let inverse = self.apply(changes);
                (Step::FilterOutput { changes: inverse, before: previous }, self.recalc())
            }
            Step::PageBreak {key,before}=>{
                let next=match before {
                    Some(enabled)=>self.page_breaks.insert(key,enabled),
                    None=>self.page_breaks.remove(&key),
                };
                (Step::PageBreak {key,before:next},0)
            }
            Step::PrintTitles(before) => {
                (Step::PrintTitles(std::mem::replace(&mut self.print_titles,before)),0)
            }
            Step::ColumnGroups(before) => {
                let previous=std::mem::replace(&mut self.column_outlines,before);
                (Step::ColumnGroups(previous),0)
            }
            Step::Visibility(before) => {
                let previous = std::mem::replace(&mut self.row_visibility, before);
                (Step::Visibility(previous), self.recalc_subtotals())
            }
            Step::ShapePosition{key,before}=>{
                let current=match before {
                    Some(value)=>self.shape_positions.insert(key.clone(),value),
                    None=>self.shape_positions.remove(&key),
                };
                (Step::ShapePosition{key,before:current},0)
            }
            Step::PageShape{id,before}=>{
                let current=match before {
                    Some(item)=>self.page_shapes.insert(id,item),
                    None=>self.page_shapes.remove(&id),
                };
                (Step::PageShape{id,before:current},0)
            }
            Step::Picture {key,previous} => {
                let current=match previous {
                    Some(p)=>self.pictures.insert(key,p),
                    None=>self.pictures.remove(&key),
                };
                (Step::Picture {key,previous:current},0)
            }
            Step::PictureCrop{path,previous}=>{
                let current=match previous {
                    Some(values)=>self.picture_crops.insert(path.clone(),values),
                    None=>self.picture_crops.remove(&path),
                };
                (Step::PictureCrop{path,previous:current},0)
            }
            Step::PictureTone {path,previous} => {
                let current=match previous {
                    Some(values)=>self.picture_tones.insert(path.clone(),values),
                    None=>self.picture_tones.remove(&path),
                };
                (Step::PictureTone{path,previous:current},0)
            }
            Step::Raster {path,previous} => {
                let current=match previous {
                    Some(data)=>self.raster_edits.insert(path.clone(),data),
                    None=>self.raster_edits.remove(&path),
                };
                (Step::Raster {path,previous:current},0)
            }
            Step::Frame { key,before } => {
                let previous=match before {
                    Some(value)=>self.frame_edits.insert(key.clone(),value),
                    None=>self.frame_edits.remove(&key),
                };
                (Step::Frame {key,before:previous},0)
            }
            Step::RecordLink { parent, prior, removed } => {
                let inverse = if let Some(item) = removed {
                    let next=self.tracked_edits.len();
                    if let Some(i)=parent {self.tracked_edits[i].following=Some(next);}
                    self.tracked_edits.push(*item);
                    None
                } else {
                    if let Some(i)=parent {self.tracked_edits[i].following=prior;}
                    self.tracked_edits.pop().map(Box::new)
                };
                (Step::RecordLink{parent,prior,removed:inverse},0)
            }
            Step::ChangeComment { index, before } => {
                let old=std::mem::replace(&mut self.tracked_edits[index].comment_edit,before);
                (Step::ChangeComment{index,before:old},0)
            }
            Step::Review { mut decisions, changes } => {
                for (index, before) in &mut decisions {
                    std::mem::swap(&mut self.tracked_edits[*index].accepted, before);
                }
                let inverse = self.apply(changes);
                (Step::Review { decisions, changes: inverse }, self.recalc())
            }
            Step::Scenario { mut flags, changes } => {
                for (index, state) in &mut flags {
                    let scenario = self.scenario_mut(*index);
                    std::mem::swap(&mut scenario.active, state);
                }
                let changes = self.apply(changes);
                (Step::Scenario { flags, changes }, self.recalc())
            }
            Step::SheetProtection(sheet,value,inputs) => {
                let tab = &mut self.sheets[sheet as usize];
                let old = std::mem::replace(&mut tab.protected,value);
                let previous = std::mem::replace(&mut tab.active_inputs,inputs);
                (Step::SheetProtection(sheet,old,previous), 0)
            }
            Step::StructureProtection(value) => {
                let old = std::mem::replace(&mut self.structure_protected, value);
                (Step::StructureProtection(old), 0)
            }
            Step::RenameSheet { sheet,name } => {
                let old=self.sheets[sheet as usize].name.clone();
                let n=self.change_sheet_title(sheet,name);
                (Step::RenameSheet { sheet,name:old },n)
            }
            Step::ShiftNames(mut saved) => {
                self.swap_shifted_names(&mut saved);
                self.rebuild_deps();
                (Step::ShiftNames(saved),self.recalc_moved())
            }
            Step::HeadingNames {names,remove} => {
                let n = self.apply_heading_names(&names,remove);
                (Step::HeadingNames {names,remove:!remove},n)
            }
            Step::DatabaseRange {key,previous} => {
                let old=match previous {
                    Some(definition)=>self.local_databases.insert(key.clone(),definition),
                    None=>self.local_databases.remove(&key),
                };
                (Step::DatabaseRange{key,previous:old},0)
            }
            Step::RangeName { name,previous,changed } => {
                let current=self.named(&name);
                let edited=self.edited_names.contains(&name.to_uppercase());
                let n=self.install_name(&name,previous,changed);
                (Step::RangeName {name,previous:current,changed:edited},n)
            }
            Step::StyleDefinition { name,before } => {
                let previous=match before {
                    Some(xml)=>self.user_styles.insert(name.clone(),xml),
                    None=>self.user_styles.remove(&name),
                };
                (Step::StyleDefinition {name,before:previous},0)
            }
            Step::Formats(mut changes) => {
                for (key, old) in &mut changes {
                    *old = match old.take() {
                        Some(style) => self.style_from.insert(*key, style),
                        None => self.style_from.remove(key),
                    };
                }
                (Step::Formats(changes), 0)
            }
            Step::Validation(mut changes) => {
                for (key, value) in &mut changes {
                    *value = match value.take() {
                        Some(rule) => self.validations.insert(*key, rule),
                        None => self.validations.remove(key),
                    };
                }
                (Step::Validation(changes), 0)
            }
            Step::Height { key, before } => {
                let previous = match before {
                    Some(height) => self.heights.insert(key, height),
                    None => self.heights.remove(&key),
                };
                (Step::Height { key, before: previous }, 0)
            }
            Step::Merge { redo } => {
                let redo = if let Some(edit) = redo { self.merge_edits.push(edit); None }
                    else { self.merge_edits.pop() };
                (Step::Merge {redo},0)
            }
            Step::PrintArea { sheet, before, extra } => {
                let old=self.extra_print_areas.remove(&sheet).unwrap_or_default();
                if !extra.is_empty() {self.extra_print_areas.insert(sheet,extra);}
                let previous = match before {
                    Some(range) => self.print_areas.insert(sheet, range),
                    None => self.print_areas.remove(&sheet),
                };
                (Step::PrintArea { sheet, before: previous, extra:old }, 0)
            }
            Step::Panes { sheet, before } => {
                let previous = match before {
                    Some(panes) => self.pane_edits.insert(sheet, panes),
                    None => self.pane_edits.remove(&sheet),
                };
                (Step::Panes { sheet, before: previous }, 0)
            }
            Step::ColumnVisibility(mut changes)=>{
                for (key,before) in &mut changes {
                    *before=match *before {
                        Some(value)=>self.column_visibility.insert(*key,value),
                        None=>self.column_visibility.remove(key),
                    };
                }
                (Step::ColumnVisibility(changes),0)
            }
            Step::ScenarioPositions { op, ranges, removed } => {
                (self.move_scenario_positions(op.inverse(), ranges, removed),0)
            }
            Step::PageBands { sheet, mut bands } => {
                std::mem::swap(&mut self.sheets[sheet as usize].page_bands,&mut bands);
                (Step::PageBands { sheet,bands },0)
            }
            Step::PageSetup { sheet, layout } => {
                let previous = std::mem::replace(&mut self.sheets[sheet as usize].layout_edit, layout);
                (Step::PageSetup { sheet, layout: previous }, 0)
            }
            Step::TabColor { sheet, color } => {
                let previous = std::mem::replace(&mut self.sheets[sheet as usize].tab_color, color);
                (Step::TabColor { sheet, color: previous }, 0)
            }
            Step::TabVisibility { sheet, hidden } => {
                let previous = std::mem::replace(&mut self.sheets[sheet as usize].tab_hidden, hidden);
                (Step::TabVisibility { sheet, hidden: previous }, 0)
            }
            Step::AppendedSheets { first, removed } => {
                let inverse = if removed.is_empty() {
                    self.sheets.split_off(first)
                } else {
                    self.sheets.extend(removed);
                    Vec::new()
                };
                (Step::AppendedSheets { first, removed: inverse }, self.recalc_all())
            }
            Step::Capture(before) => {
                let redo = if let Some(saved) = before {
                    self.captures.push(*saved);
                    None
                } else { self.captures.pop().map(Box::new) };
                (Step::Capture(redo), self.recalc_all())
            }
            Step::DisplayOptions(before,color,tabs) => {
                let old_color = std::mem::replace(&mut self.grid_color,color);
                let old_tabs = std::mem::replace(&mut self.sheet_tabs,tabs);
                (Step::DisplayOptions(std::mem::replace(&mut self.display_edit, before),old_color,old_tabs), 0)
            }
            Step::Calculation(before, matching, automatic) => {
                let previous_mode = std::mem::replace(&mut self.automatic_calculation, automatic);
                let previous = std::mem::replace(&mut self.iteration, before);
                let old_match = self.match_options();
                self.apply_matching(matching);
                (Step::Calculation(previous, old_match, previous_mode), self.recalc_all())
            }
            Step::Description(mut previous,changed) => {
                if let Some(fields)=self.description.as_mut() {
                    std::mem::swap(fields,&mut previous);
                }
                let prior=std::mem::replace(&mut self.description_changed,changed);
                (Step::Description(previous,prior),0)
            }
            Step::CalculationProfile(before) => {
                let previous = std::mem::replace(&mut self.openoffice_417, before);
                (Step::CalculationProfile(previous), self.recalc_all())
            }
            Step::Dimensions{rows,sheet,mut previous}=>{
                let sizes=if rows {&mut self.heights}else{&mut self.widths};
                for (index,old) in &mut previous {
                    *old=match old {
                        Some(size)=>sizes.insert((sheet,*index),*size),
                        None=>sizes.remove(&(sheet,*index)),
                    };
                }
                (Step::Dimensions{rows,sheet,previous},0)
            }
            Step::Width { key, before } => {
                let previous = match before {
                    Some(width) => self.widths.insert(key, width),
                    None => self.widths.remove(&key),
                };
                (Step::Width { key, before: previous }, 0)
            }
            Step::RangeCut(cut) => {
                if direction < 0 { self.range_cuts.pop(); } else { self.range_cuts.push(cut); }
                (Step::RangeCut(cut), 0)
            }
            Step::ShiftObjects {change, charts, pictures, comments} => {
                if direction<0 {self.cell_shifts.pop();}
                else {self.cell_shifts.push((self.line_ops.len(),change));}
                let charts=std::mem::replace(&mut self.chart_changes,charts);
                let pictures=std::mem::replace(&mut self.pictures,pictures);
                let comments=comments.map(|saved| std::mem::replace(&mut self.comments,saved));
                (Step::ShiftObjects {change,charts,pictures,comments},0)
            }
            Step::Chart { part, before } => {
                let previous = match before {
                    Some(change) => self.chart_changes.insert(part.clone(), change),
                    None => self.chart_changes.remove(&part),
                };
                (Step::Chart { part, before: previous }, 0)
            }
            Step::Comment { key, before } => {
                let previous = match before {
                    Some(text) => self.comments.insert(key, text),
                    None => self.comments.remove(&key),
                };
                (Step::Comment { key, before: previous }, 0)
            }
            Step::DetachPivot{key,old}=>{
                let inverse=if self.detached_pivots.remove(&key).is_some(){
                    if let Some(edit)=old {self.resized_pivots.insert(key.clone(),*edit);}
                    None
                } else {
                    self.detached_pivots.insert(key.clone(),());
                    self.resized_pivots.remove(&key).map(Box::new)
                };
                (Step::DetachPivot{key,old:inverse},1)
            }
            Step::PivotName{key,before}=>{
                let previous=match before {
                    Some(title)=>self.pivot_names.insert(key.clone(),title),
                    None=>self.pivot_names.remove(&key),
                };
                (Step::PivotName{key,before:previous},1)
            }
            Step::Pivot { name, before, cells } => {
                let previous = match before {
                    Some(area) => self.resized_pivots.insert(name.clone(), area),
                    None => self.resized_pivots.remove(&name),
                };
                let inverse = self.apply(cells);
                (Step::Pivot { name, before: previous, cells: inverse }, self.recalc())
            }
            Step::Lines { op, arrays, restore, edited, styles, comments, widths, column_visibility, validations, visibility, filters, heights, pivots, charts, subtotals, outlines, outputs, pictures, merge_edits, print_areas, extra_print_areas, column_groups, print_titles, page_breaks } => {
                let current_comments = self.comments.clone();
                let current_columns = self.column_visibility.clone();
                let current_widths = self.widths.clone();
                let current_validations = self.validations.clone();
                let current_visibility = self.row_visibility.clone();
                let current_filters = self.grid_filters.clone();
                let current_heights = self.heights.clone();
                let current_pivots = self.resized_pivots.clone();
                let current_charts = self.chart_changes.clone();
                let current_subtotals = self.subtotal_settings.clone();
                let current_outlines = self.row_outlines.clone();
                let current_pictures = self.pictures.clone();
                let current_merges = self.merge_edits.clone();
                let current_arrays = self.native_arrays.clone();
                let current_print_areas = self.print_areas.clone();
                let current_page_breaks=std::mem::take(&mut self.page_breaks);
                let current_print_titles=std::mem::take(&mut self.print_titles);
                let current_column_groups=self.column_outlines.clone();
                let current_extra=std::mem::take(&mut self.extra_print_areas);
                let current_outputs = self.filter_outputs.clone();
                let back = op.inverse();
                let now = (self.edited.clone(), self.style_from.clone());
                let again = self.do_lines(back);
                self.apply(restore);
                self.edited = edited;
                self.style_from = styles;
                self.comments = comments;
                self.column_visibility = column_visibility;
                self.widths = widths;
                self.validations = validations;
                self.row_visibility = visibility;
                self.grid_filters = filters;
                self.heights = heights;
                self.resized_pivots = pivots;
                self.chart_changes = charts;
                self.subtotal_settings = subtotals;
                self.row_outlines = outlines;
                self.pictures = pictures;
                self.merge_edits = merge_edits;
                self.native_arrays = arrays;
                self.print_areas = print_areas;
                self.page_breaks=page_breaks;
                self.print_titles=print_titles;
                self.column_outlines=column_groups;
                self.extra_print_areas=extra_print_areas;
                self.filter_outputs = outputs;
                if direction < 0 {
                    self.line_ops.pop();
                } else {
                    self.line_ops.push(back);
                }
                (Step::Lines { op: back, arrays: current_arrays, restore: again, edited: now.0, styles: now.1, comments: current_comments, widths: current_widths, column_visibility: current_columns, validations: current_validations, visibility: current_visibility, filters: current_filters, heights: current_heights, pivots: current_pivots, charts: current_charts, subtotals: current_subtotals, outlines: current_outlines, outputs: current_outputs, pictures:current_pictures, merge_edits: current_merges, print_areas: current_print_areas, extra_print_areas:current_extra, column_groups:current_column_groups, print_titles:current_print_titles, page_breaks:current_page_breaks }, self.recalc_moved())
            }
        }
    }

    // True when rows or columns have been inserted or deleted since the workbook was opened.
    pub fn structure_changed(&self) -> bool {
        !self.line_ops.is_empty()
    }

    pub(crate) fn filtered_row(&self, sheet: u16, mut row: u32) -> bool {
        if let Some(matches) = self.grid_filters.get(&sheet).and_then(|filter| filter.at(row)) {
            return !matches;
        }
        if self.override_row_hidden(sheet, row) == Some(false) {
            return false;
        }
        let intervals = &self.sheets[sheet as usize].hidden;
        if intervals.is_empty() {
            return false;
        }
        for op in self.line_ops.iter().rev().filter(|op| op.rows && op.sheet == sheet) {
            if op.insert && row >= op.at && row < op.at + op.n {
                return false;
            }
            let Some(original) = op.inverse().index(row) else { return false };
            row = original;
        }
        let index = intervals.partition_point(|(_, end, _)| *end <= row);
        intervals.get(index).is_some_and(|(start, _, filtered)| row >= *start && *filtered)
    }

    pub fn line_ops(&self) -> &[LineOp] {
        &self.line_ops
    }

    // Formulas kept as text because this build cannot read them. Their references cannot
    // be updated when rows or columns move.
    fn opaque_formulas(&self) -> impl Iterator<Item = &FCell> {
        self.live_formulas().filter(|fc| {
            if fc.src.is_some() {
                return true;
            }
            let mut found = false;
            fc.expr.walk(&mut |x| found |= matches!(x, Expr::Unsupported(text) if !text.starts_with('{')));
            found
        })
    }

    pub fn unreadable_formulas(&self) -> usize {
        self.opaque_formulas().count()
    }

    // Recalculates everything after cells have moved. A stored result that did not change
    // stays marked as untouched, so saving leaves it exactly as the file had it.
    fn recalc_moved(&mut self) -> usize {
        let before: Vec<(bool, Value)> = self.formulas.iter().map(|fc| (fc.touched, fc.value.clone())).collect();
        let n = self.recalc_all();
        for (fc, (touched, value)) in self.formulas.iter_mut().zip(before) {
            fc.touched = touched || fc.value != value;
        }
        n
    }

    // Inserts or deletes whole rows or columns. References everywhere follow the cells.
    pub fn edit_lines(&mut self, op: LineOp) -> Result<usize, String> {
        let step = self.edit_lines_step(op)?;
        if self.tracking {
            self.undo.push(step);
            self.redo.clear();
            if self.undo.len() > MAX_UNDO_STEPS {
                self.undo.drop_oldest();
            }
        }
        Ok(self.recalc_moved())
    }

    // Keep imported scenario tables and newly captured sparse inputs aligned
    // with their base. Preflight every participating sheet before mutating any.
    fn edit_lines_step(&mut self, op: LineOp) -> Result<Step, String> {
        let op = self.checked_line_op(op)?;
        let mut operations = vec![op];
        let mut positions = Vec::new();
        for (i, sh) in self.sheets.iter().enumerate().chain(
            self.captures.iter().enumerate().map(|(i,s)| (MAX_SHEETS+i,s))) {
            let Some(case) = sh.scenario.as_ref().filter(|case|case.base == op.sheet) else { continue };
            if case.ranges.is_empty() {
                return Err("Cannot update an unresolved scenario range.".into());
            }
            let mut ranges = case.ranges.clone();
            let mut size = 0u64;
            for a in &mut ranges {
                let (start, end) = if op.rows { (&mut a.r1,&mut a.r2) } else { (&mut a.c1,&mut a.c2) };
                if op.insert && op.index(*end).is_none() {
                    return Err("This insertion would push a scenario off the sheet.".into());
                }
                (*start,*end) = op.span(*start,*end)
                    .ok_or("This deletion would remove a complete scenario range.")?;
                size += u64::from(a.r2-a.r1+1)*u64::from(a.c2-a.c1+1);
            }
            if size>100_000 && ranges!=case.ranges {
                return Err("Keep each scenario within 100,000 cells.".into());
            }
            if i < MAX_SHEETS {
                operations.push(self.checked_line_op(LineOp { sheet:i as u16, ..op })?);
            }
            positions.push((i as u16,ranges));
        }
        // save_patched cannot relocate opaque references. Check all sheets
        // before the first mutation, excluding formulas actually being deleted.
        if let Some(fc) = self.opaque_formulas().find(|fc| {
            !operations.iter().any(|change| {
                !change.insert && change.sheet == fc.sheet
                    && change.index(if change.rows { fc.row } else { fc.col }).is_none()
            })
        }) {
            return Err(format!(
                "Cannot update references in {}.{}{} safely. Correct or remove that formula first. Nothing changed.",
                self.sheets[fc.sheet as usize].name, formula::col_name(fc.col), fc.row + 1
            ));
        }
        if positions.is_empty() { return Ok(self.apply_line_op(op)); }
        let mut steps = Vec::with_capacity(operations.len()+1);
        for change in operations { steps.push(self.apply_line_op(change)); }
        steps.push(self.move_scenario_positions(op,positions,Vec::new()));
        Ok(Step::Group(steps))
    }

    fn move_scenario_positions(&mut self, op:LineOp, mut ranges:Vec<(u16,Vec<Area>)>,
                               restore:Vec<(usize,u32,u32,Cell)>) -> Step {
        let mut removed = Vec::new();
        for (id,areas) in &mut ranges {
            std::mem::swap(&mut self.scenario_mut(*id).ranges,areas);
            let Some(index) = (*id as usize).checked_sub(MAX_SHEETS) else { continue };
            let cols = &mut self.captures[index].cols;
            // Input snapshots contain literal cells only. Keep just deleted
            // values for undo and move the survivors without cloning them.
            for (c,column) in std::mem::take(cols).into_iter().enumerate() {
                for (r,cell) in column.rows.into_iter().zip(column.cells) {
                    let c = c as u32;
                    if let Some(next) = op.index(if op.rows {r} else {c}) {
                        let (row,col) = if op.rows {(next,c)} else {(r,next)};
                        if col as usize >= cols.len() { cols.resize_with(col as usize+1,Column::default); }
                        cols[col as usize].set(row,cell);
                    } else {
                        removed.push((index,r,c,cell));
                    }
                }
            }
        }
        for (index,r,c,cell) in restore {
            let cols=&mut self.captures[index].cols;
            if c as usize >= cols.len() { cols.resize_with(c as usize+1,Column::default); }
            cols[c as usize].set(r,cell);
        }
        Step::ScenarioPositions {op,ranges,removed}
    }

    fn checked_line_op(&self, op: LineOp) -> Result<LineOp, String> {
        self.check_editable(op.sheet, 0, 0)?;
        // The ODS patcher materialises edited rectangles, including inserted
        // cells. Never turn a bounded merge into an unbounded patch.
        if op.insert && op.n <= op.max() && op.at < op.max() {
            for (area,_) in self.merge_edits.iter().filter(|(a,_)| a.sheet == op.sheet) {
                let (first,last,other) = if op.rows { (area.r1,area.r2,area.c2-area.c1+1) }
                    else { (area.c1,area.c2,area.r2-area.r1+1) };
                if op.at > first && op.at <= last && (u64::from(last-first+1)+u64::from(op.n))*u64::from(other)>100_000 {
                    return Err("Inserting here would expand an edited merge beyond 100,000 cells.".into());
                }
            }
        }
        let what = if op.rows { "rows" } else { "columns" };
        if op.n == 0 || op.at >= op.max() {
            return Err(format!("There are no such {}.", what));
        }
        let op = LineOp { n: op.n.min(op.max() - op.at), ..op };
        if op.insert {
            let drops_authored = self.comments.iter().any(|(&k,edit)| !edit.text.is_empty() && op.key(k).is_none());
            let drops_saved = self.sheets[op.sheet as usize].imported_notes.iter().any(|note| {
                let Some((r,c))=self.note_anchor(op.sheet,note.r2,note.c2) else {return false};
                let key=cell_key(op.sheet,r,c);
                op.key(key).is_none() && !self.comments.contains_key(&key)
            });
            if drops_authored || drops_saved {
                return Err(format!("Inserting these {what} would push a comment off the sheet. Nothing changed."));
            }
        }
        if op.insert {
            let count = self.validations.keys().filter(|key| op.lends_rule(**key,false)).count() as u64;
            if count * u64::from(op.n) > 100_000 {
                return Err("Insert fewer lines to keep inherited validation within 100,000 cells.".into());
            }
        }
        if !op.rows && self.resized_pivots.values().any(|p| p.source_filter.as_ref().is_some_and(|(sheet,filter)|
            *sheet == op.sheet && filter.clauses.iter().filter_map(|c| c.field).any(|col| op.index(col).is_none()))) {
            return Err("This change would remove a filtered pivot column.".into());
        }
        if self.resized_pivots.values().flat_map(|pivot| pivot.fields.into_iter().flatten()
            .chain(pivot.secondary_fields.into_iter().flatten().flatten())
            .chain(pivot.measure_bases.iter().flatten().copied())
            .chain(pivot.member_edits.iter().map(|(key,_,_)|*key))
            .chain(pivot.member_edits.iter().filter_map(|(_,_,limit)|limit.map(|v|v.measure)))
            .chain(pivot.axis_fields.iter().flatten().flatten().copied())
            .chain(pivot.measures.iter().flat_map(|(_,items)|items.iter().map(|&(key,_)|key)))
            .chain(pivot.page_fields.iter().flatten().filter_map(|page|page.field))
            .chain(pivot.page.as_ref().and_then(|page| page.field))).any(|key| op.key(key).is_none()) {
            return Err("This change would remove a selected field of a pivot.".into());
        }
        if self.native_arrays.iter().any(|array| {
            let a = array.area;
            if a.sheet != op.sheet {
                return false;
            }
            let (first, last) = if op.rows { (a.r1, a.r2) } else { (a.c1, a.c2) };
            if op.insert {
                (first < op.at && op.at <= last) || op.index(last).is_none()
            } else {
                let covered = op.at <= first && last < op.at + op.n;
                op.at <= last && first < op.at + op.n && (!covered || !array.evaluated)
            }
        }) {
            return Err("Select whole supported blocks. This change would split a native array formula or remove one that cannot be recalculated.".into());
        }
        if self.chart_changes.values().filter(|change| change.series_layout.is_none())
            .filter_map(|change| change.source.or(change.data_range))
            .filter(|source| source.sheet == op.sheet).any(|source| {
                let (first, last) = if op.rows { (source.r1, source.r2) } else { (source.c1, source.c2) };
                op.index(first).is_none() || !op.span(first, last).is_some_and(|(lo, hi)| lo < hi)
            })
        {
            return Err("This change would remove the headers or data range of a new chart.".into());
        }
        if self.chart_changes.values().flat_map(|change| {
            let edited = change.series_ranges.values().flat_map(|range| [range.label, range.values]);
            edited.chain(change.series_layout.iter().flat_map(ChartSeriesLayout::ranges))
        }).filter(|area| area.sheet == op.sheet).any(|area| {
                let (first, last) = if op.rows { (area.r1, area.r2) } else { (area.c1, area.c2) };
                op.span(first, last).is_none()
            })
        {
            return Err("This change would remove the label or values of an edited chart series.".into());
        }
        let (used_rows, used_cols) = self.sheets[op.sheet as usize].extent();
        let used = if op.rows { used_rows } else { used_cols };
        if op.insert && used > op.at && used + op.n > op.max() {
            return Err(format!("Inserting those {} would push filled cells off the sheet; nothing was changed.", what));
        }
        Ok(op)
    }

    fn apply_line_op(&mut self, op: LineOp) -> Step {
        let (edited, styles) = (self.edited.clone(), self.style_from.clone());
        let comments = self.comments.clone();
        let column_visibility = self.column_visibility.clone();
        let widths = self.widths.clone();
        let validations = self.validations.clone();
        let visibility = self.row_visibility.clone();
        let filters = self.grid_filters.clone();
        let heights = self.heights.clone();
        let pivots = self.resized_pivots.clone();
        let charts = self.chart_changes.clone();
        let subtotals = self.subtotal_settings.clone();
        let outlines = self.row_outlines.clone();
        let outputs = self.filter_outputs.clone();
        let pictures = self.pictures.clone();
        let merge_edits = self.merge_edits.clone();
        let arrays = self.native_arrays.clone();
        let print_areas = self.print_areas.clone();
        let page_breaks=self.page_breaks.clone();
        let print_titles=self.print_titles.clone();
        let column_groups=self.column_outlines.clone();
        let extra_print_areas=self.extra_print_areas.clone();
        let restore = self.do_lines(op);
        // Reuse the preceding cell's rule after translating list references.
        // An empty override matters too, as it suppresses an imported rule.
        // Undo and redo restore their existing snapshots without expanding.
        if op.insert {
            let sources: Vec<_> = self.validations.iter()
                .filter(|(key,_)| op.lends_rule(**key,true))
                .map(|(&key,rule)| (key,rule.clone())).collect();
            let stride = if op.rows { 1 } else { 1 << 20 };
            for (key,rule) in sources {
                let first = if op.at==0 { key-u64::from(op.n) } else { key+stride };
                for i in 0..op.n {
                    self.validations.insert(first + u64::from(i)*stride,rule.clone());
                }
            }
        }
        if self.tracking {
            self.line_ops.push(op);
        }
        Step::Lines { op, arrays, restore, edited, styles, comments, widths, column_visibility, validations, visibility, filters, heights, pivots, charts, subtotals, outlines, outputs, pictures, merge_edits, print_areas, extra_print_areas, column_groups, print_titles, page_breaks }
    }

    // Carries out a row or column operation and returns what is needed to reverse it:
    // the cells it destroyed and the formulas it rewrote, as they were, at their old places.
    fn do_lines(&mut self, op: LineOp) -> Vec<Change> {
        let s = op.sheet as usize;
        let mut restore = Vec::new();
        if !op.insert {
            let (rows, cols) = self.sheets[s].extent();
            let gone = if op.rows {
                Area { sheet: op.sheet, r1: op.at, r2: op.at + op.n - 1, c1: 0, c2: cols.saturating_sub(1) }
            } else {
                Area { sheet: op.sheet, r1: 0, r2: rows.saturating_sub(1), c1: op.at, c2: op.at + op.n - 1 }
            };
            for (dr, dc, before) in self.lift(gone) {
                let (row, col) = (gone.r1 + dr, gone.c1 + dc);
                let style = self.style_from.get(&cell_key(op.sheet, row, col)).copied();
                restore.push(Change { sheet: op.sheet, row, col, before, style });
                self.store(op.sheet, row, col, None);
            }
        }
        let mut rewritten = Vec::new();
        for (i, fc) in self.formulas.iter().enumerate().filter(|(_, fc)| fc.live && fc.src.is_none()) {
            if let Some(expr) = formula::rewrite(&fc.expr, &mut |a, b| op.moved(fc.sheet, a, b)) {
                rewritten.push((i, expr));
            }
        }
        for (i, expr) in &mut rewritten {
            let fc = &mut self.formulas[*i];
            let old = std::mem::replace(&mut fc.expr, std::mem::replace(expr, Expr::Missing));
            let style = self.style_from.get(&cell_key(fc.sheet, fc.row, fc.col)).copied();
            let before = Snap::Formula { expr: old, src: None, fmt: fc.fmt };
            restore.push(Change { sheet: fc.sheet, row: fc.row, col: fc.col, before, style });
        }
        // Move the cells.
        let columns = &mut self.sheets[s].cols;
        if op.rows {
            for column in columns.iter_mut() {
                for r in column.rows.iter_mut() {
                    *r = op.index(*r).unwrap_or(*r);
                }
            }
        } else if op.insert {
            if (op.at as usize) < columns.len() {
                for _ in 0..op.n {
                    columns.insert(op.at as usize, Column::default());
                }
                columns.truncate(MAX_COL as usize);
            }
        } else {
            let from = (op.at as usize).min(columns.len());
            let to = ((op.at + op.n) as usize).min(columns.len());
            columns.drain(from..to);
        }
        for fc in self.formulas.iter_mut().filter(|fc| fc.live && fc.sheet == op.sheet) {
            if op.rows {
                fc.row = op.index(fc.row).unwrap_or(fc.row);
            } else {
                fc.col = op.index(fc.col).unwrap_or(fc.col);
            }
        }
        // Named ranges follow their cells too.
        let follow = |a: &mut Area| {
            if a.sheet != op.sheet {
                return;
            }
            if op.rows {
                if let Some((lo, hi)) = op.span(a.r1, a.r2) {
                    (a.r1, a.r2) = (lo, hi);
                }
            } else if let Some((lo, hi)) = op.span(a.c1, a.c2) {
                (a.c1, a.c2) = (lo, hi);
            }
        };
        self.pictures = std::mem::take(&mut self.pictures).into_iter()
            .filter_map(|(key,picture)|op.key(key).map(|next|(next,picture))).collect();
        self.merge_edits.retain_mut(|(a,_)| {
            if a.sheet != op.sheet { return true; }
            let span = if op.rows { op.span(a.r1,a.r2) } else { op.span(a.c1,a.c2) };
            if span.is_none() { return false; }
            follow(a);
            true
        });
        self.page_breaks=std::mem::take(&mut self.page_breaks).into_iter().filter_map(|((sheet,rows,pos),state)| {
            let index=if sheet==op.sheet && rows==op.rows {op.index(pos)?} else {pos};
            (index>0).then_some(((sheet,rows,index),state))
        }).collect();
        // A package may wrap an insertion placed before the first header.
        // Track the original interval before moving it, just like a new title.
        let axis=op.rows as usize;
        let source=&self.sheets[op.sheet as usize];
        if !source.title_containers[axis] {
            if let Some(band)=source.original_bands[axis] {
                self.print_titles.entry((op.sheet,op.rows)).or_insert(Some(band));
            }
        }
        if let Some(band)=self.print_titles.get_mut(&(op.sheet,op.rows)) {
            *band=band.and_then(|(start,end)|op.span(start,end-1).map(|(first,last)|(first,last+1)));
        }
        if let Some(range) = self.print_areas.get_mut(&op.sheet) {
            let rest=self.extra_print_areas.remove(&op.sheet).unwrap_or_default();
            let mut remaining=range.take().into_iter().chain(rest).filter_map(|mut a| {
                if op.rows { op.span(a.r1, a.r2)?; } else { op.span(a.c1, a.c2)?; }
                follow(&mut a);
                Some(a)
            });
            *range=remaining.next();
            let tail:Vec<_>=remaining.collect();
            if !tail.is_empty() { self.extra_print_areas.insert(op.sheet,tail); }
        }
        // A matrix has a fixed size, even when its last cell is at the
        // worksheet limit. Only intact blocks survive a line deletion.
        self.native_arrays.retain_mut(|array| {
            let a = &mut array.area;
            if a.sheet != op.sheet { return true; }
            let (first, last) = if op.rows { (&mut a.r1, &mut a.r2) } else { (&mut a.c1, &mut a.c2) };
            let (Some(lo), Some(hi)) = (op.index(*first), op.index(*last)) else { return false; };
            (*first, *last) = (lo, hi);
            true
        });
        self.names.iter_mut().for_each(|(_, a)| follow(a));
        self.name_index.values_mut().for_each(follow);
        for edit in self.resized_pivots.values_mut() {
            follow(&mut edit.area);
            if let Some(source)=&mut edit.source_override {follow(source);}
            if let Some(created) = &mut edit.created {
                follow(&mut created.source);
            }
            if let Some(fields) = &mut edit.fields {
                for key in fields {
                    *key = op.key(*key).expect("pivot header removal was checked");
                }
            }
            if let Some(fields) = &mut edit.secondary_fields {
                for key in fields.iter_mut().flatten() {
                    *key = op.key(*key).expect("pivot header removal was checked");
                }
            }
            if let Some((sheet,filter)) = &mut edit.source_filter {
                if *sheet==op.sheet && !op.rows && !filter.clauses.is_empty() {
                    if let Some((a,b))=op.span(filter.first_col,filter.last_col) {
                        filter.first_col=a;
                        filter.last_col=b;
                    }
                    for clause in &mut filter.clauses {
                        clause.field=clause.field.and_then(|col|op.index(col));
                    }
                }
            }
            for key in edit.measure_bases.iter_mut().flatten() {
                *key=op.key(*key).expect("pivot header removal was checked");
            }
            for (key,_,limit) in &mut edit.member_edits {
                if let Some(entry)=limit {
                    entry.measure=op.key(entry.measure).expect("pivot heading removal was checked");
                }
                *key=op.key(*key).expect("pivot header removal was checked");
            }
            for key in edit.axis_fields.iter_mut().flatten().flatten() {
                *key = op.key(*key).expect("pivot header removal was checked");
            }
            if let Some((_,items)) = &mut edit.measures {
                for (key,_) in items {
                    *key=op.key(*key).expect("pivot header removal was checked");
                }
            }
            for page in edit.page_fields.iter_mut().flatten() {
                if let Some(key)=&mut page.field {
                    *key=op.key(*key).expect("pivot header removal was checked");
                }
            }
            if let Some(page) = &mut edit.page {
                if let Some(key) = &mut page.field {
                    *key = op.key(*key).expect("pivot header removal was checked");
                }
            }
        }
        self.subtotal_settings.retain_mut(|settings| settings.follow_lines(op).is_some());
        self.filter_outputs.retain_mut(|output| output.follow_lines(op).is_some());
        for chart in self.chart_changes.values_mut() {
            if let Some(layout) = &mut chart.series_layout {
                if chart.options.is_some() {
                    if let Some(source) = &mut chart.source { follow(source); }
                }
                follow(&mut layout.categories);
                for series in &mut layout.series {
                    if let Some(label) = &mut series.label { follow(label); }
                    follow(&mut series.values);
                }
            } else if let Some(source) = chart.source.as_mut().or(chart.data_range.as_mut()) {
                follow(source);
            }
            for range in chart.series_ranges.values_mut() {
                follow(&mut range.label);
                follow(&mut range.values);
            }
        }
        // The record of edited cells is kept by position, so it moves as well.
        self.edited = self.edited.keys().filter_map(|k| op.key(*k)).map(|k| (k, ())).collect();
        if let Some(filter) = self.grid_filters.get_mut(&op.sheet) {
            filter.edit_lines(op);
        }
        if op.rows {
            self.heights = std::mem::take(&mut self.heights).into_iter().filter_map(|((sheet, row), height)| {
                let moved = if sheet == op.sheet { op.index(row)? } else { row };
                Some(((sheet, moved), height))
            }).collect();
        }
        if op.rows {
            // Native insertion borrows the displaced row's visibility, not
            // the preceding row's style. At the top new rows are visible.
            let inserted=if op.insert {
                let target=self.manual_hide_at(op.sheet,op.at);
                let previous=op.at>0 && self.manual_hide_at(op.sheet,op.at-1);
                (target || previous).then_some(RowVisibility {
                    sheet:op.sheet,start:op.at,end:op.at+op.n,hidden:op.at>0 && target,
                })
            } else {None};
            self.row_visibility.retain_mut(|edit| {
                if edit.sheet != op.sheet {
                    return true;
                }
                if let Some((start, last)) = op.span(edit.start, edit.end - 1) {
                    edit.start = start;
                    edit.end = last + 1;
                    true
                } else {
                    false
                }
            });
            if let Some(edit)=inserted {self.row_visibility.push(edit);}
            self.row_outlines.retain_mut(|group| {
                if group.sheet != op.sheet { return true; }
                let Some((start, end)) = op.span(group.start, group.end - 1) else { return false };
                (group.start, group.end) = (start, end + 1);
                true
            });
        }
        if !op.rows {
            self.column_outlines.retain_mut(|group| {
                if group.sheet!=op.sheet {return true;}
                let Some((start,end))=op.span(group.start,group.end-1) else {return false;};
                (group.start,group.end)=(start,end+1);
                true
            });
            self.column_visibility = std::mem::take(&mut self.column_visibility).into_iter().filter_map(|((sheet,col),hidden)| {
                let moved=if sheet==op.sheet {op.index(col)?} else {col};
                Some(((sheet,moved),hidden))
            }).collect();
            self.widths = std::mem::take(&mut self.widths).into_iter().filter_map(|((sheet, col), width)| {
                let moved = if sheet == op.sheet { op.index(col)? } else { col };
                Some(((sheet, moved), width))
            }).collect();
        }
        let mut mapped_rules = FxMap::<Rc<ValidationRule>, Rc<ValidationRule>>::default();
        let edits = std::mem::take(&mut self.validations);
        self.validations = edits.into_iter().filter_map(|(key, rule)| {
            let key = op.key(key)?;
            let applied = mapped_rules.entry(rule.clone()).or_insert_with(|| {
                match crate::ods::map_validation_list(&rule.condition, self, std::slice::from_ref(&op)) {
                    Some(condition) => Rc::new(ValidationRule { condition, ..(*rule).clone() }),
                    None => rule,
                }
            });
            Some((key, applied.clone()))
        }).collect();
        self.comments = std::mem::take(&mut self.comments).into_iter()
            .filter_map(|(key, text)| op.key(key).map(|moved| (moved, text))).collect();
        self.style_from = self.style_from.iter().filter_map(|(k, v)| op.key(*k).map(|k| (k, *v))).collect();
        if self.tracking {
            for (i, _) in &rewritten {
                let fc = &self.formulas[*i];
                self.edited.insert(cell_key(fc.sheet, fc.row, fc.col), ());
            }
        }
        self.pending.clear();
        self.rebuild_deps();
        restore
    }

    // Recomputes which cells every formula depends on, after cells have moved.
    fn rebuild_deps(&mut self) {
        self.cell_deps.clear();
        for sh in &mut self.sheets {
            sh.listeners.clear();
            sh.buckets.clear();
            sh.wide.clear();
        }
        for f in 0..self.formulas.len() {
            if !self.formulas[f].live {
                continue;
            }
            let mut refs = Vec::new();
            self.collect_refs(&self.formulas[f].expr, self.formulas[f].sheet, &mut refs);
            self.formulas[f].refs = refs.into_boxed_slice();
            self.register(f as u32);
        }
    }

    /// Only a format at the top of the current undo history may be
    /// repeated. History length alone can stay fixed at the undo limit.
    pub fn latest_cell_format(&self)->Option<&str> {
        let Step::Formats(changes)=self.undo.last()? else {return None};
        self.format_at(changes.first()?.0).map(|(name,_)|name.as_str())
    }

    pub fn revision(&self) -> u64 { self.undo.revision() }

    pub fn history(&self) -> (usize, usize) {
        (self.undo.len(), self.redo.len())
    }

    // Cells changed since tracking began, as (sheet, row, column).
    pub fn edited_cells(&self) -> impl Iterator<Item = (u16, u32, u32)> + '_ {
        self.edited.keys().map(|k| ((k >> 32) as u16, (k & 0xf_ffff) as u32, ((k >> 20) & 0xfff) as u32))
    }

    /// Inspect only populated cells, even for a full-column selection.
    /// The protection and array checks still cover the entire rectangle.
    pub fn record_clear(&mut self, a:Area, author:&str, stamp:&str)->Result<usize,String> {
        self.check_input_range(a)?;
        self.check_array_edit(a)?;
        let sh=&self.sheets[a.sheet as usize];
        let mut edits=Vec::new();
        for c in a.c1..=a.c2.min(sh.cols.len().saturating_sub(1) as u32) {
            if let Some(column)=sh.cols.get(c as usize) {
                let rows=column.slice(a.r1,a.r2).0;
                if edits.len()+rows.len()>10_000 {
                    return Err("Select up to 10,000 populated cells to clear with recording on.".into());
                }
                edits.extend(rows.iter().map(|&r|(r,c,"")));
            }
        }
        if edits.is_empty() {return Ok(0);}
        self.record_inputs(a.sheet,&edits,author,stamp)
    }

    pub fn clear_range(&mut self, a: Area) -> Result<usize, String> {
        self.check_input_range(a)?;
        let overlaps = self.native_arrays.iter().filter(|native| areas_overlap(native.area, a));
        let mut removes = false;
        for native in overlaps {
            let array = native.area;
            if !a.contains(array.r1, array.c1) || !a.contains(array.r2, array.c2) {
                return Err("Select the entire native array before clearing it.".into());
            }
            removes = true;
        }
        let before = removes.then(|| self.native_arrays.clone());
        if removes {
            self.native_arrays.retain(|native| !areas_overlap(native.area, a));
        }
        let mut hits = Vec::new();
        let sh = &self.sheets[a.sheet as usize];
        for c in a.c1..=a.c2.min(sh.cols.len().saturating_sub(1) as u32) {
            if let Some(col) = sh.cols.get(c as usize) {
                hits.extend(col.slice(a.r1, a.r2).0.iter().map(|&r| (r, c)));
            }
        }
        for (r, c) in hits {
            self.record(a.sheet, r, c);
            self.store(a.sheet, r, c, None);
            self.pending.push((a.sheet, r, c));
        }
        Ok(self.finish_cells(before))
    }

    // Filled cells of an area as (row offset, column offset, content).
    fn lift(&self, a: Area) -> Vec<(u32, u32, Snap)> {
        let mut at = Vec::new();
        if let Some(sh) = self.sheets.get(a.sheet as usize) {
            for c in a.c1..=a.c2.min(sh.cols.len().saturating_sub(1) as u32) {
                if let Some(col) = sh.cols.get(c as usize) {
                    at.extend(col.slice(a.r1, a.r2).0.iter().map(|&r| (r, c)));
                }
            }
        }
        at.into_iter().map(|(r, c)| (r - a.r1, c - a.c1, self.snapshot(a.sheet, r, c))).collect()
    }

    fn wipe(&mut self, a: Area) {
        for (r, c, _) in self.lift(a) {
            let (r, c) = (a.r1 + r, a.c1 + c);
            self.record(a.sheet, r, c);
            self.store(a.sheet, r, c, None);
            self.pending.push((a.sheet, r, c));
        }
    }

    // Writes lifted content with its top-left corner at the given cell.
    fn drop_at(&mut self, sheet: u16, row: u32, col: u32, cells: &[(u32, u32, Snap)], adjust: &dyn Fn(&Expr, u32, u32) -> Expr) {
        for (dr, dc, snap) in cells {
            let (r, c) = (row.saturating_add(*dr), col.saturating_add(*dc));
            if r >= MAX_ROW || c >= MAX_COL {
                continue;
            }
            self.record(sheet, r, c);
            match snap {
                Snap::Empty => self.store(sheet, r, c, None),
                Snap::Value(cell) => self.store(sheet, r, c, Some(cell.clone())),
                Snap::Formula { expr, src, fmt } => {
                    let expr = if src.is_some() { expr.clone() } else { adjust(expr, *dr, *dc) };
                    self.put_formula(sheet, r, c, expr, src.clone(), *fmt, None);
                }
            }
            self.pending.push((sheet, r, c));
        }
    }

    // Copies cells; relative references move with them. A destination that is a whole
    // multiple of the source is filled by repeating it.
    /// Extend a contiguous source in one direction. The signed offset counts
    /// destination cells from the appropriate edge of the selection.
    pub fn autofill(&mut self, src: Area, vertical: bool, offset: i32, copy: bool) -> Result<usize,String> {
        self.fill_sequence(src,vertical,offset,copy,false)
    }

    pub fn autofill_preview(&self,src:Area,vertical:bool,offset:i32,copy:bool)->Result<(Self,Area,String),String>{
        if self.cell_count()>250_000 || self.formulas.len()>250_000 {
            return Err("Batch validation supports up to 250,000 populated cells.".into());
        }
        if offset==0 {return Err("Drag into at least one destination cell.".into());}
        let mut trial=self.calculation_copy();
        trial.fill_sequence(src,vertical,offset,copy,true)?;
        // The shared writer has already checked the offset and boundaries.
        let (start,end)=if vertical {(src.r1,src.r2)}else{(src.c1,src.c2)};
        let distance=offset.unsigned_abs();
        let (first,last)=if offset>0 {(end+1,end+distance)}else{(start-distance,start-1)};
        let area=if vertical {Area{r1:first,r2:last,..src}}else{Area{c1:first,c2:last,..src}};
        let text=self.transfer_text(&trial,area,area.r2-area.r1+1,area.c2-area.c1+1,None)?;
        Ok((trial,area,text))
    }

    pub fn confirmed_autofill(&mut self,src:Area,vertical:bool,offset:i32,copy:bool,expected:&str)->Result<usize,String>{
        let (_,_,actual)=self.autofill_preview(src,vertical,offset,copy)?;
        if actual!=expected {return Err("The series changed. Drag the handle again.".into());}
        self.fill_sequence(src,vertical,offset,copy,true)
    }

    fn fill_sequence(&mut self,src:Area,vertical:bool,offset:i32,copy:bool,checked:bool)->Result<usize,String>{
        if offset==0 {return Ok(0);}
        if src.r1>src.r2 || src.c1>src.c2 || src.r2>=MAX_ROW || src.c2>=MAX_COL {
            return Err("Choose a range inside this sheet.".into());
        }
        self.check_editable(src.sheet,src.r1,src.c1)?;
        let h=src.r2-src.r1+1;
        let w=src.c2-src.c1+1;
        let (size,lanes)=if vertical {(h,w)} else {(w,h)};
        let (start,limit)=if vertical {(src.r1,MAX_ROW)} else {(src.c1,MAX_COL)};
        let distance=offset.unsigned_abs();
        if distance as u64*lanes as u64>100_000 || size as u64*lanes as u64>100_000 ||
            (offset<0 && distance>start) || (offset>0 && start+size+distance>limit) {
            return Err("Choose up to 100,000 cells inside this sheet.".into());
        }
        let (low,high)=if offset>0 {(start+size,start+size+distance-1)}else{(start-distance,start-1)};
        let target=if vertical {Area{r1:low,r2:high,..src}}else{Area{c1:low,c2:high,..src}};
        self.check_array_edit(target)?;
        if self.merged_ranges(src.sheet).iter().any(|a|areas_overlap(*a,src)||areas_overlap(*a,target)) {
            return Err("Use the fill handle on unmerged cells.".into());
        }
        let mut changes=Vec::new();
        for lane in 0..lanes {
            let at=|index:u32|if vertical {(index,src.c1+lane)}else{(src.r1+lane,index)};
            let source=(start..start+size).map(|i|{
                let (r,c)=at(i);
                (self.snapshot(src.sheet,r,c),self.origin(src.sheet,r,c))
            }).collect::<Vec<_>>();
            let number=|i:usize| match &source[i].0 {
                Snap::Value(Cell::Num(n,fmt)) if *fmt!=Fmt::Bool=>Some(*n),
                _=>None,
            };
            let progression=if !copy && size>1 {
                number(0).zip(number(1)).and_then(|(first,second)|{
                    let step=second-first;
                    (2..size as usize).all(|i|number(i).is_some_and(|x|{
                        let expected=first+step*i as f64;
                        (x-expected).abs()<=1e-12*expected.abs().max(1.0)
                    })).then_some((first,step))
                })
            }else{None};
            for i in low..=high {
                let (r,c)=at(i);
                if !checked && self.validations.contains_key(&cell_key(src.sheet,r,c)) {
                    return Err("Check validation before filling this range.".into());
                }
                let delta=i as i64-start as i64;
                let index=delta.rem_euclid(size as i64) as usize;
                let cycle=delta.div_euclid(size as i64);
                let (old_r,old_c)=at(start+index as u32);
                let (entry,style)=&source[index];
                let next=match entry {
                    Snap::Value(Cell::Num(n,fmt)) if !copy && *fmt!=Fmt::Bool=>{
                        let value=progression.map_or(*n+cycle as f64,|(base,step)|base+step*delta as f64);
                        if !value.is_finite(){return Err("The series is outside the numeric range.".into());}
                        Snap::Value(Cell::Num(value,*fmt))
                    }
                    Snap::Value(Cell::Text(value)) if !copy=>{
                        let prefix=value.trim_end_matches(|c:char|c.is_ascii_digit());
                        let digits=&value[prefix.len()..];
                        if let Ok(n)=digits.parse::<i64>() {
                            let next=n.checked_add(cycle).ok_or("The series is outside the numeric range.")?;
                            Snap::Value(Cell::Text(format!("{prefix}{next:0width$}",width=digits.len()).into()))
                        }else{entry.clone()}
                    }
                    Snap::Formula{expr,src:None,fmt}=>{
                        let expr=formula::shifted(expr,r as i64-old_r as i64,c as i64-old_c as i64);
                        Snap::Formula{expr,src:None,fmt:*fmt}
                    }
                    Snap::Formula{src:Some(_),..}=>return Err("Cannot shift a formula the workbook cannot read.".into()),
                    _=>entry.clone(),
                };
                changes.push((r,c,next,*style));
            }
        }
        for (r,c,entry,style) in changes {
            self.record(src.sheet,r,c);
            match entry {
                Snap::Empty=>self.store(src.sheet,r,c,None),
                Snap::Value(value)=>self.store(src.sheet,r,c,Some(value)),
                Snap::Formula{expr,src:raw,fmt}=>self.put_formula(src.sheet,r,c,expr,raw,fmt,None),
            }
            self.restyle(src.sheet,r,c,style);
            self.pending.push((src.sheet,r,c));
        }
        Ok(self.finish_changes(Step::Cells))
    }

    /// Paste a copied worksheet block without changing destination formatting.
    /// All reads and checks precede all writes, including for overlapping ranges.
    pub fn paste_special(&mut self, src: Area, target: (u16,u32,u32), mode:u32,
        transpose:bool, skip_empty:bool) -> Result<usize,String> {
        self.paste_special_rows(src,target,target.1,mode,transpose,skip_empty,"")
    }

    pub fn paste_special_rows(&mut self,src:Area,target:(u16,u32,u32),last:u32,mode:u32,
        transpose:bool,skip_empty:bool,mask:&str) -> Result<usize,String> {
        self.apply_special(src,target,last,mode,transpose,skip_empty,mask,false,None,None)
    }

    // The final proposal is generated by the same typed operation as the
    // commit. A skipped blank has no validation effect, even in a filtered row.
    pub fn special_preview(&self,src:Area,target:(u16,u32,u32),last:u32,mode:u32,
        transpose:bool,skip_empty:bool,mask:&str) -> Result<(Self,String),String> {
        if self.cell_count()>250_000 || self.formulas.len()>250_000 {
            return Err("Batch validation supports up to 250,000 populated cells.".into());
        }
        let mut trial=self.calculation_copy();
        let mut output=String::new();
        trial.apply_special(src,target,last,mode,transpose,skip_empty,mask,true,Some(&mut output),None)?;
        Ok((trial,output))
    }

    pub fn checked_special(&mut self,src:Area,target:(u16,u32,u32),last:u32,mode:u32,
        transpose:bool,skip_empty:bool,mask:&str,expected:&str) -> Result<usize,String> {
        let (_,actual)=self.special_preview(src,target,last,mode,transpose,skip_empty,mask)?;
        if actual!=expected {return Err("The paste changed. Check the destination again.".into());}
        self.apply_special(src,target,last,mode,transpose,skip_empty,mask,true,None,None)
    }

    pub fn record_special(&mut self,src:Area,target:(u16,u32,u32),last:u32,mode:u32,
        transpose:bool,skip_empty:bool,mask:&str,expected:Option<&str>,author:&str,stamp:&str)->Result<usize,String>{
        if let Some(expected)=expected {
            let (_,actual)=self.special_preview(src,target,last,mode,transpose,skip_empty,mask)?;
            if expected!=actual {return Err("The paste changed. Check the destination again.".into());}
        }
        self.apply_special(src,target,last,mode,transpose,skip_empty,mask,expected.is_some(),None,Some((author,stamp)))
    }

    fn apply_special(&mut self,src:Area,target:(u16,u32,u32),last:u32,mode:u32,
        transpose:bool,skip_empty:bool,mask:&str,checked:bool,preview:Option<&mut String>,
        recorder:Option<(&str,&str)>) -> Result<usize,String> {
        let (sheet,top,left)=target;
        if src.sheet as usize>=self.sheets.len() || src.r2<src.r1 || src.c2<src.c1 ||
            src.r2>=MAX_ROW || src.c2>=MAX_COL || mode>5 {
            return Err("Choose an existing source and a valid paste operation.".into());
        }
        let selected=if mask.is_empty(){None}else{Some(Self::selected_copy_rows(src,mask)?)};
        let h=selected.as_ref().map_or(src.r2-src.r1+1,|v|v.len() as u32);
        if h==0 {return Err("No visible rows to paste.".into());}
        let w=src.c2-src.c1+1;
        let (rows,cols)=if transpose {(w,h)}else{(h,w)};
        if top.saturating_add(rows)>MAX_ROW || left.saturating_add(cols)>MAX_COL ||
            rows as u64*cols as u64>100_000 {
            return Err("Paste up to 100,000 cells within the worksheet.".into());
        }
        let visible=self.paste_rows(sheet,top,last,rows)?;
        if visible.as_ref().is_some_and(|v|v.len()!=rows as usize) {
            return Err("Select exactly one visible destination block for Paste Special.".into());
        }
        let end=visible.as_ref().and_then(|v|v.last().copied()).unwrap_or(top+rows-1);
        let dst=Area{sheet,r1:top,c1:left,r2:end,c2:left+cols-1};
        if let Some(indices)=&visible {
            for &row in indices {
                let line=Area{r1:row,r2:row,..dst};
                self.check_input_range(line)?;
                self.check_array_edit(line)?;
            }
        } else {
            self.check_input_range(dst)?;
            self.check_array_edit(dst)?;
        }
        if mode==1 && areas_overlap(src,dst) {
            return Err("Paste links outside the source to avoid circular references.".into());
        }
        if [src,dst].iter().any(|area| self.merged_ranges(area.sheet).iter().any(|m| areas_overlap(*m,*area))) {
            return Err("Paste Special needs unmerged source and destination cells.".into());
        }
        let mut writes=Vec::new();
        let mut touched=preview.as_ref().map(|_|vec![b'0';(rows*cols) as usize]);
        for dy in 0..h {
            for dx in 0..w {
                let (r,c)=(src.r1+selected.as_ref().map_or(dy,|v|v[dy as usize]),src.c1+dx);
                let (y,x)=if transpose {(dx,dy)}else{(dy,dx)};
                let row=visible.as_ref().map_or(top+y,|v|v[y as usize]);
                let col=left+x;
                let input=self.value_at(src.sheet,r,c);
                if skip_empty && matches!(input,Value::Empty) {continue;}
                if !checked && self.validations.contains_key(&cell_key(sheet,row,col)) {
                    return Err("Check destination validation rules before pasting.".into());
                }
                if let Some(bits)=&mut touched {bits[(y*cols+x) as usize]=b'1';}
                let change=if mode==1 {
                    Snap::Formula{src:None,fmt:Fmt::General,expr:Expr::Ref(CRef {
                        sheet:src.sheet as i32,row:r,col:c,
                        flags:formula::ABS_SHEET | formula::ABS_ROW | formula::ABS_COL,
                    })}
                } else if mode==0 {
                    match input {
                        Value::Num(n)=>Snap::Value(Cell::Num(n,Fmt::General)),
                        Value::Bool(b)=>Snap::Value(Cell::Num(u8::from(b) as f64,Fmt::Bool)),
                        Value::Text(t)=>Snap::Value(Cell::Text(t)),
                        Value::Empty=>Snap::Empty,
                        Value::Err(_)=>return Err("Cannot paste a formula error as a literal value.".into()),
                    }
                } else {
                    let Value::Num(x)=input else {return Err("Arithmetic needs numeric source cells.".into())};
                    let (y,fmt)=match self.cell(sheet,row,col){
                        Some(Cell::Num(n,fmt)) if *fmt!=Fmt::Bool=>(*n,*fmt),
                        None=>(0.0,Fmt::General),
                        _=>return Err("Arithmetic needs numbers or blank cells at the destination.".into()),
                    };
                    let result=match mode {2=>y+x,3=>y-x,4=>y*x,_=>y/x};
                    if !result.is_finite() {return Err("Division by zero or result outside the numeric range. Nothing changed.".into());}
                    Snap::Value(Cell::Num(result,fmt))
                };
                writes.push((row,col,change));
            }
        }
        // Use the staged writes rather than the bounding rectangle. A skipped
        // blank or a filtered row must not create a phantom review record.
        let mut before=Vec::new();
        if let Some((author,stamp))=recorder {
            if writes.is_empty(){return Ok(0);}
            let first=self.next_review_number(author,stamp)?;
            if self.structure_changed() || !self.cell_shifts.is_empty() || !self.range_cuts.is_empty()
                || !self.original_titles.is_empty() || self.filter_outputs.iter().any(|o|o.automatic) {
                return Err("Save and reopen after structural changes before recording a special paste.".into());
            }
            if self.tracked_edits.len()+writes.len()>10_000 || first.checked_add(writes.len() as u32-1).is_none() {
                return Err("Choose a smaller paste within the review limit of 10,000 cells.".into());
            }
            let parents:FxMap<_,_>=self.tracked_edits.iter().enumerate()
                .filter(|(_,e)|e.sheet==sheet && self.reviewable(e))
                .map(|(i,e)|(cell_key(sheet,e.row,e.col),i)).collect();
            for &(row,col,_) in &writes {
                let old=self.snapshot(sheet,row,col);
                if matches!(&old,Snap::Formula{expr,src,..} if src.is_some() || !Self::review_formula_supported(expr)){
                    return Err("A formula at the destination cannot be recorded safely.".into());
                }
                let value=matches!(old,Snap::Formula{..}).then(||self.value_at(sheet,row,col));
                let input=self.input_text(sheet,row,col);
                let parent=parents.get(&cell_key(sheet,row,col)).copied();
                if parent.is_some_and(|i|self.tracked_edits[i].original!=input) {
                    return Err("Record or undo pending edits before pasting here.".into());
                }
                before.push((row,col,input,old,value,parent));
            }
        }
        let revision=self.revision();
        for (row,col,change) in writes {
            self.record(sheet,row,col);
            match change {
                Snap::Empty=>self.store(sheet,row,col,None),
                Snap::Value(cell)=>self.store(sheet,row,col,Some(cell)),
                Snap::Formula{expr,src,fmt}=>self.put_formula(sheet,row,col,expr,src,fmt,None),
            }
            self.pending.push((sheet,row,col));
        }
        let result=self.finish_changes(Step::Cells);
        if let Some((author,stamp))=recorder {
            self.attach_review_to_transfer(sheet,before,author,stamp,revision);
        }
        if let (Some(text),Some(bits))=(preview,touched) {
            text.extend(bits.into_iter().map(char::from));
            text.push('\n');
            text.push_str(&self.transfer_text(self,dst,rows,cols,visible.as_deref())?);
        }
        Ok(result)
    }

    // A filter is different from a manually hidden row. Never guess the
    // user's intended expansion past the last selected visible destination.
    fn paste_rows(&self,sheet:u16,first:u32,last:u32,height:u32)->Result<Option<Vec<u32>>,String> {
        if sheet as usize>=self.sheets.len() || first>last || last>=MAX_ROW || height==0 || height>MAX_ROW-first {
            return Err("The paste would extend beyond the worksheet.".into());
        }
        let through=last.max(first+height-1);
        if !(first..=through).any(|r|self.filtered_row(sheet,r)) {return Ok(None);}
        let rows:Vec<_>=(first..=last).filter(|&r|!self.filtered_row(sheet,r)).collect();
        if rows.is_empty() || rows.len()%height as usize!=0 {
            return Err("Select enough visible rows for a complete copy. Filtered rows were kept.".into());
        }
        Ok(Some(rows))
    }

    pub fn paste_visible_text(&mut self,sheet:u16,first:u32,last:u32,col:u32,text:&str)->Result<usize,String> {
        let lines:Vec<_>=text.trim_end_matches(['\r','\n']).split('\n').collect();
        let targets=self.paste_rows(sheet,first,last,lines.len() as u32)?
            .ok_or("The filter changed. Select the destination again.")?;
        let mut edits=Vec::new();
        for (i,&r) in targets.iter().enumerate() {
            for (offset,value) in lines[i%lines.len()].trim_end_matches('\r').split('\t').enumerate() {
                let c=col.checked_add(offset as u32).ok_or("Invalid column.")?;
                if edits.len()>=100_000 || c>=MAX_COL {return Err("Paste up to 100,000 visible cells.".into());}
                self.check_input_cell(sheet,r,c)?;
                self.check_array_edit(Area{sheet,r1:r,c1:c,r2:r,c2:c})?;
                edits.push((r,c,value));
            }
        }
        for (r,c,value) in edits {self.set_deferred(sheet,r,c,value)?;}
        Ok(self.finish_edit())
    }

    /// Project a regular worksheet copy through the same reference translator
    /// as a real paste, without changing the source, destination or history.
    pub fn copy_inputs(&self, src: Area, dst: Area) -> Result<String,String> {
        self.project_inputs(src,dst,None)
    }

    pub fn project_inputs(&self, src: Area, dst: Area, mask: Option<&str>) -> Result<String,String> {
        if self.cell_count()>250_000 || self.formulas.len()>250_000 {
            return Err("Batch validation supports up to 250,000 populated cells.".into());
        }
        self.check_editable(dst.sheet,dst.r2,dst.c2)?;
        if src.sheet as usize>=self.sheets.len() || src.r2>=MAX_ROW || src.c2>=MAX_COL ||
           src.r1>src.r2 || src.c1>src.c2 || dst.r1>dst.r2 || dst.c1>dst.c2 {
            return Err("Choose valid copy ranges.".into());
        }
        let selected=mask.map(|value|Self::selected_copy_rows(src,value)).transpose()?;
        let h=selected.as_ref().map_or(src.r2-src.r1+1,|rows|rows.len() as u32);
        if h==0 {return Err("No visible rows to copy.".into());}
        let w=src.c2-src.c1+1;
        let (dh,dw)=(dst.r2-dst.r1+1,dst.c2-dst.c1+1);
        let targets=self.paste_rows(dst.sheet,dst.r1,dst.r2,h)?;
        let height=targets.as_ref().map_or_else(||if dh%h==0 {dh} else {h},|rows|rows.len() as u32);
        let width=if dw%w==0 {dw} else {w};
        if height as u64 * width as u64>100_000 || dst.r1+height>MAX_ROW || dst.c1+width>MAX_COL {
            return Err("Copy up to 100,000 cells inside the worksheet.".into());
        }
        let mut trial=self.calculation_copy();
        // Use the original row offsets for formula adjustment, not their
        // positions in the condensed clipboard text.
        if let Some(rows) = selected.as_deref() {
            let rules = trial.copied_rules(src, dst, Some(rows))?;
            let notes = trial.copied_notes(src, dst, Some(rows))?;
            trial.copy_range_rows(src, dst, Some(rows))?;
            trial.apply_transferred_rules(rules);
            trial.apply_transferred_notes(notes);
            trial.finish_edit();
        } else {
            trial.copy_range(src, dst)?;
        }
        self.transfer_text(&trial,dst,height,width,targets.as_deref())
    }

    pub(crate) fn moved_preview(&self,src:Area,target:u16,row:u32,col:u32,last:Option<u32>)->Result<Self,String> {
        if self.cell_count()>250_000 || self.formulas.len()>250_000 {
            return Err("Batch validation supports up to 250,000 populated cells.".into());
        }
        if src.r1>src.r2 || src.c1>src.c2 || src.r2>=MAX_ROW || src.c2>=MAX_COL ||
            (src.r2-src.r1+1) as u64*(src.c2-src.c1+1) as u64>100_000 {
            return Err("Move up to 100,000 cells inside the worksheet.".into());
        }
        let mut trial=self.calculation_copy();
        if let Some(end)=last {trial.move_visible(src,target,row,col,end)?;}
        else {trial.move_to_sheet(src,target,row,col)?;}
        Ok(trial)
    }

    pub fn moved_inputs(&self,src:Area,target:u16,row:u32,col:u32)->Result<String,String> {
        self.move_inputs_for_rows(src,target,row,col,None)
    }

    pub(crate) fn move_inputs_for_rows(&self,src:Area,target:u16,row:u32,col:u32,last:Option<u32>)->Result<String,String> {
        let trial=self.moved_preview(src,target,row,col,last)?;
        let indices=last.map(|end|self.visible_move_rows(src,target,row,end)).transpose()?;
        let dst=Area{sheet:target,r1:row,c1:col,r2:last.unwrap_or(row+(src.r2-src.r1)),c2:col+(src.c2-src.c1)};
        self.transfer_text(&trial,dst,src.r2-src.r1+1,src.c2-src.c1+1,indices.as_deref())
    }

    fn transfer_text(&self,trial:&Self,dst:Area,height:u32,width:u32,targets:Option<&[u32]>)->Result<String,String> {
        let mut text=String::new();
        for i in 0..height {
            let r=targets.map_or(dst.r1+i,|rows|rows[i as usize]);
            if i!=0 { text.push('\n'); }
            for c in dst.c1..dst.c1+width {
                if c!=dst.c1 { text.push('\t'); }
                let input=trial.input_text(dst.sheet,r,c);
                if input.contains(['\0','\r','\n','\t']) {
                    return Err("Copy multiline or tabbed content individually into validated cells.".into());
                }
                if let Some(Cell::Num(value,_))=trial.cell(dst.sheet,r,c) {
                    if !matches!(self.classify(dst.sheet,&input),Input::Num(n,_) if n==*value) {
                        return Err("A numeric input would lose precision in this validation preview.".into());
                    }
                }
                if text.len()+input.len()>16<<20 {return Err("Choose a smaller validated copy.".into());}
                text.push_str(&input);
            }
        }
        Ok(text)
    }

    // Copy annotations by the same source and destination row mapping as
    // the values. A blank source note clears any previous destination note.
    fn copied_notes(&self, src: Area, dst: Area, selected: Option<&[u32]>)
        -> Result<FxMap<u64, CommentEdit>, String>
    {
        let mut changes = FxMap::default();
        let (Some(source), Some(target)) = (self.sheets.get(src.sheet as usize), self.sheets.get(dst.sheet as usize))
            else { return Err("No such sheet.".into()); };
        if source.imported_notes.is_empty() && target.imported_notes.is_empty() && self.comments.is_empty() {
            return Ok(changes);
        }
        let rows = selected.map_or(src.r2-src.r1+1, |v| v.len() as u32);
        let cols = src.c2-src.c1+1;
        let (dh,dw) = (dst.r2-dst.r1+1, dst.c2-dst.c1+1);
        let visible = self.paste_rows(dst.sheet, dst.r1, dst.r2, rows)?;
        let width = if dw%cols == 0 {dw} else {cols};
        let height = visible.as_ref().map_or(if dh%rows == 0 {dh} else {rows}, |v| v.len() as u32);
        if height == 0 {return Ok(changes);}
        let last = visible.as_ref().map_or(dst.r1+height-1, |v|v[v.len()-1]);
        let target = Area {r2:last.min(MAX_ROW-1), c2:(dst.c1+width-1).min(MAX_COL-1), ..dst};
        let original = self.notes_in_transfer(src, target, visible.as_deref())?;
        for &key in original.keys() {
            let (r,c) = ((key&0xfffff) as u32, ((key>>20)&0xfff) as u32);
            if (key>>32) as u16 == dst.sheet && target.contains(r,c) &&
                visible.as_ref().is_none_or(|v| v.binary_search(&r).is_ok()) {
                changes.insert(key,CommentEdit {text:String::new(),preserve_metadata:false,source:None});
            }
        }
        let mut bytes = 0usize;
        for (key, mut note) in original {
            let (r,c) = ((key&0xfffff) as u32, ((key>>20)&0xfff) as u32);
            if (key>>32) as u16 != src.sheet || !src.contains(r,c) {continue;}
            let offset = if let Some(indices) = selected {
                let Ok(i) = indices.binary_search(&(r-src.r1)) else {continue;};
                i as u32
            } else {r-src.r1};
            if let Some(source) = &note.source {
                let mut reader = crate::xml::Reader::new(&source.xml);
                while let Some(event) = reader.next()? {
                    if let crate::xml::Ev::Start { attrs, .. } = event {
                        if crate::xml::attrs(attrs).any(|(key,_)|matches!(key, "xml:id" | "office:name" | "draw:id")) {
                            return Err("Copy values instead of duplicating a named comment.".into());
                        }
                    }
                }
            }
            note.preserve_metadata = note.source.is_some();
            let length = note.text.len() + note.source.as_ref().map_or(0, |n| n.xml.len());
            for i in (offset..height).step_by(rows as usize) {
                let row = visible.as_ref().map_or(dst.r1+i, |v|v[i as usize]);
                for j in ((c-src.c1)..width).step_by(cols as usize) {
                    if row >= MAX_ROW || dst.c1+j >= MAX_COL {
                        return Err("The copy would place a comment beyond the sheet.".into());
                    }
                    bytes = bytes.saturating_add(length);
                    if bytes > 16 * 1024 * 1024 || changes.len() >= 100_000 {
                        return Err("Choose a smaller range when copying comments.".into());
                    }
                    changes.insert(cell_key(dst.sheet,row,dst.c1+j),note.clone());
                }
            }
        }
        Ok(changes)
    }

    /// Let the normal copy path own reference translation, formatting and
    /// validation. Retain only the changed cell contents in review history.
    pub fn record_copy(&mut self,src:Area,dst:Area,mask:Option<&str>,author:&str,stamp:&str)->Result<usize,String>{
        let first=self.next_review_number(author,stamp)?;
        for area in [src,dst] {
            if area.sheet as usize>=self.sheets.len() || area.r1>area.r2 || area.c1>area.c2
                || area.r2>=MAX_ROW || area.c2>=MAX_COL {
                return Err("Select a source and destination inside the workbook.".into());
            }
        }
        if self.structure_changed() || !self.range_cuts.is_empty() || !self.cell_shifts.is_empty()
            || !self.original_titles.is_empty() || self.filter_outputs.iter().any(|o|o.automatic) {
            return Err("Record copies before structural edits or automatic filter output.".into());
        }
        self.check_array_edit(src)?;
        let chosen=mask.map(|m|Self::selected_copy_rows(src,m)).transpose()?;
        let h=chosen.as_ref().map_or(src.r2-src.r1+1,|r|r.len() as u32);
        if h==0 {return Ok(0);}
        let w=src.c2-src.c1+1;
        let dh=dst.r2-dst.r1+1;
        let dw=dst.c2-dst.c1+1;
        let targets=self.paste_rows(dst.sheet,dst.r1,dst.r2,h)?;
        let rows=targets.as_ref().map_or(if dh%h==0 {dh} else {h},|r|r.len() as u32);
        let cols=if dw%w==0 {dw} else {w};
        let size=u64::from(rows)*u64::from(cols);
        if size==0 {return Ok(0);}
        if size>10_000 || self.tracked_edits.len()+size as usize>10_000
            || first.checked_add(size as u32-1).is_none()
            || dst.r1+rows>MAX_ROW || dst.c1+cols>MAX_COL {
            return Err("Choose a smaller range within the sheet and review limit of 10,000 cells.".into());
        }
        let parents:FxMap<_,_>=self.tracked_edits.iter().enumerate()
            .filter(|(_,item)|item.sheet==dst.sheet && self.reviewable(item))
            .map(|(i,e)|(cell_key(dst.sheet,e.row,e.col),i)).collect();
        let sheet=dst.sheet;
        let mut before=Vec::with_capacity(size as usize);
        for y in 0..rows {
            let row=targets.as_ref().map_or(dst.r1+y,|r|r[y as usize]);
            let from=src.r1+chosen.as_ref().map_or(y%h,|r|r[(y%h) as usize]);
            for x in 0..cols {
                let col=dst.c1+x;
                for (s,r,c) in [(src.sheet,from,src.c1+x%w),(sheet,row,col)] {
                    if let Some(Cell::Formula(id))=self.cell(s,r,c) {
                        let f=&self.formulas[*id as usize];
                        if f.src.is_some() || !Self::review_formula_supported(&f.expr) {
                            return Err("A formula in the copy cannot be recorded safely.".into());
                        }
                    }
                }
                let parent=parents.get(&cell_key(sheet,row,col)).copied();
                let input=self.input_text(sheet,row,col);
                if parent.is_some_and(|i|self.tracked_edits[i].original!=input) {
                    return Err("Record or undo pending edits before copying here.".into());
                }
                let old=self.snapshot(sheet,row,col);
                let value=matches!(old,Snap::Formula{..}).then(||self.value_at(sheet,row,col));
                before.push((row,col,input,old,value,parent));
            }
        }
        let revision=self.revision();
        let count=match mask {
            Some(m)=>self.copy_masked_range(src,dst,m)?,
            None=>self.copy_range(src,dst)?,
        };
        self.attach_review_to_transfer(sheet,before,author,stamp,revision);
        Ok(count)
    }

    fn attach_review_to_transfer(&mut self,sheet:u16,before:Vec<TransferBefore>,author:&str,stamp:&str,revision:u64) {
        if self.revision()==revision {return;}
        let mut links=Vec::new();
        for (row,col,input,previous,previous_result,parent) in before {
            let original=self.input_text(sheet,row,col);
            if input==original {continue;}
            let original_cell=self.snapshot(sheet,row,col);
            let index=self.tracked_edits.len();
            let prior=parent.and_then(|i|self.tracked_edits[i].following.replace(index));
            self.last_change_id+=1;
            self.tracked_edits.push(TrackedEdit{
                comment:Some(String::new()),comment_edit:None,appended:true,original_cell,
                preceding:parent,following:None,id:format!("ct{}",self.last_change_id),
                sheet,row,col,author:author.into(),date:stamp.into(),previous,previous_result,original,accepted:None,
            });
            links.push(Step::RecordLink{parent,prior,removed:None});
        }
        if !links.is_empty() {
            // Keep the commit's revision. Undo the history entries first,
            // then the copy including any note and validation changes.
            if let Some((rev,step))=self.undo.entries.pop() {
                links.insert(0,step);
                self.undo.entries.push((rev,Step::Group(links)));
            }
        }
    }

    pub fn copy_range(&mut self, src: Area, dst: Area) -> Result<usize, String> {
        let mut matrices = Vec::new();
        for block in &self.native_arrays {
            let a = block.area;
            if !areas_overlap(src, a) { continue; }
            if !block.evaluated || !src.contains(a.r1,a.c1) || !src.contains(a.r2,a.c2) {
                return Err("Copy the complete native array formula or paste values instead.".into());
            }
            matrices.push(a);
        }
        let rules = self.copied_rules(src, dst, None)?;
        let notes = self.copied_notes(src, dst, None)?;
        if matrices.is_empty() {
            self.copy_range_rows(src, dst, None)?;
            self.apply_transferred_rules(rules);
            self.apply_transferred_notes(notes);
            return Ok(self.finish_edit());
        }
        let (h, w) = (src.r2-src.r1+1, src.c2-src.c1+1);
        let (dh, dw) = (dst.r2-dst.r1+1, dst.c2-dst.c1+1);
        let height = if dh % h == 0 { dh } else { h };
        let width = if dw % w == 0 { dw } else { w };
        if dst.r1+height > MAX_ROW || dst.c1+width > MAX_COL ||
            u64::from(height)*u64::from(width) > 100_000 {
            return Err("Copy up to 100,000 cells within the sheet when copying arrays.".into());
        }
        if self.paste_rows(dst.sheet,dst.r1,dst.r2,h)?.is_some() ||
            self.filter_outputs.iter().any(|output| output.automatic) {
            return Err("Choose a contiguous destination without automatic filter copies for arrays.".into());
        }
        // The ordinary copy path already adjusts relative and absolute references.
        // Keep one matrix record for each translated block before recalculation.
        self.copy_range_rows(src, dst, None)?;
        self.apply_transferred_rules(rules);
        self.apply_transferred_notes(notes);
        let previous = self.native_arrays.clone();
        for row in (dst.r1..dst.r1+height).step_by(h as usize) {
            for col in (dst.c1..dst.c1+width).step_by(w as usize) {
                for a in &matrices {
                    self.native_arrays.push(NativeArray {
                        area: Area { sheet: dst.sheet,
                            r1: row + (a.r1-src.r1), r2: row + (a.r2-src.r1),
                            c1: col + (a.c1-src.c1), c2: col + (a.c2-src.c1) },
                        evaluated: true,
                    });
                }
            }
        }
        Ok(self.finish_cells(Some(previous)))
    }

    fn selected_copy_rows(src: Area, mask: &str) -> Result<Vec<u32>, String> {
        if mask.len() != (src.r2 - src.r1 + 1) as usize || !mask.bytes().all(|byte| matches!(byte, b'0' | b'1')) {
            return Err("The copied row selection is invalid.".into());
        }
        Ok(mask.bytes().enumerate().filter_map(|(index, byte)| (byte == b'1').then_some(index as u32)).collect())
    }

    pub(crate) fn copy_masked_range(&mut self, src: Area, dst: Area, mask: &str) -> Result<usize, String> {
        let rows = Self::selected_copy_rows(src, mask)?;
        if rows.is_empty() {
            return Ok(0);
        }
        let rules = self.copied_rules(src, dst, Some(&rows))?;
        let notes = self.copied_notes(src, dst, Some(&rows))?;
        self.copy_range_rows(src, dst, Some(&rows))?;
        self.apply_transferred_rules(rules);
        self.apply_transferred_notes(notes);
        Ok(self.finish_edit())
    }

    fn filter_copy_rows(&self, source: Area, mask: &str) -> Result<Vec<u32>, String> {
        if source.sheet as usize >= self.sheets.len() {
            return Err("The source sheet does not exist.".into());
        }
        let rows = Self::selected_copy_rows(source, mask)?;
        if rows.first() != Some(&0) {
            return Err("A filter output must include the table headings.".into());
        }
        Ok(rows)
    }

    fn filter_copy_area(source: Area, destination: Area, rows: &[u32]) -> Result<Area, String> {
        let output = Area { r2: destination.r1 + rows.len() as u32 - 1,
            c2: destination.c1 + source.c2 - source.c1, ..destination };
        if output.r2 >= MAX_ROW || output.c2 >= MAX_COL {
            return Err("The copied results would extend past the destination sheet.".into());
        }
        if areas_overlap(source, output) {
            return Err("Choose a destination outside the original table.".into());
        }
        Ok(output)
    }

    pub(crate) fn copy_saved_filter_output(&mut self, source: Area, destination: Area, mask: &str,
        clauses: Vec<FilterClause>, join: FilterJoin, skip_duplicates: bool, automatic: bool,
    ) -> Result<usize, String> {
        FilterCriteria::validate(source.c1, source.c2, &clauses)?;
        if source.r1 == source.r2 || clauses.iter().any(|clause| !clause.has_criterion()) {
            return Err("Add a filter condition before remembering a destination.".into());
        }
        let rows = self.filter_copy_rows(source, mask)?;
        let before = self.filter_outputs.clone();
        self.write_saved_filter_output(source, destination, &rows, clauses, join, skip_duplicates, automatic)?;
        self.automatic_filter_blocked = false;
        Ok(self.finish_changes(|changes| Step::FilterOutput { changes, before }))
    }

    fn write_saved_filter_output(&mut self, source: Area, destination: Area, rows: &[u32],
        clauses: Vec<FilterClause>, join: FilterJoin, skip_duplicates: bool, automatic: bool,
    ) -> Result<(), String> {
        let output = Self::filter_copy_area(source, destination, rows)?;
        let prior = self.filter_outputs.iter().find(|saved| saved.source == source);
        let name = prior.map(|saved| saved.criteria.name.clone()).unwrap_or_default();
        let previous = prior.filter(|saved| saved.destination.same_start(destination));
        let original_destination = previous.and_then(|saved| saved.original_destination);
        let shared = self.filter_outputs.iter().any(|saved| saved.source != source && saved.destination.same_start(destination));
        let mut obsolete = Vec::new();
        if let Some(old) = previous.filter(|_| !shared).map(|saved| saved.destination) {
            if old.r2 > output.r2 {
                obsolete.push(Area { r1: output.r2 + 1, ..old });
            }
            if old.c2 > output.c2 {
                obsolete.push(Area { c1: output.c2 + 1, r2: old.r2.min(output.r2), ..old });
            }
        }
        for &area in &obsolete {
            if areas_overlap(source, area) {
                return Err("The previous output overlaps the original table.".into());
            }
            self.check_array_edit(area)?;
        }
        self.copy_range_rows(source, output, Some(rows))?;
        for area in obsolete { self.wipe(area); }
        self.filter_outputs.retain(|saved| saved.source != source);
        self.filter_outputs.push(FilterOutput { source, destination: output, original_destination, modified: true, skip_duplicates, automatic, criteria: FilterCriteria {
            name, first_col: source.c1, last_col: source.c2, clauses, join,
        } });
        Ok(())
    }

    fn refresh_automatic_filter(&mut self, saved: FilterOutput) -> Result<(), String> {
        let src = saved.source;
        let rules = saved.criteria.clauses.iter().map(|clause| {
            let limit = if clause.operator.requires_value() { Some(clause.query.parse::<f64>().ok()?) } else { None };
            Some((clause.field?, limit, clause.operator))
        }).collect::<Option<Vec<_>>>().ok_or("Invalid automatic filter.")?;
        let mut rows = vec![0];
        for row in src.r1 + 1..=src.r2 {
            let matches = |&(column, limit, operator): &(u32, Option<f64>, FilterOperator)| {
                match limit {
                    Some(limit) => operator.matches_number(self.value_at(src.sheet, row, column), limit),
                    None => self.cell(src.sheet, row, column).is_none() == (operator == FilterOperator::Empty),
                }
            };
            let keep = match &saved.criteria.join {
                FilterJoin::All => rules.iter().all(matches),
                FilterJoin::Any => rules.iter().any(matches),
                FilterJoin::Groups(groups) => {
                    let mut start = 0;
                    groups.iter().any(|size| {
                        let end = start + size;
                        let keep = rules[start..end].iter().all(matches);
                        start = end;
                        keep
                    })
                }
            };
            if keep { rows.push(row - src.r1); }
        }
        self.refresh_saved_filter_rows(saved, &rows)
    }

    pub(crate) fn finish_browser_filter_refresh(&mut self, masks: &[&str]) -> usize {
        let outputs = std::mem::take(&mut self.pending_filter_outputs);
        if outputs.is_empty() { return 0; }
        let before = self.filter_outputs.clone();
        let mut refreshed = false;
        for (index, saved) in outputs.into_iter().enumerate() {
            let rows = masks.get(index).and_then(|mask| self.filter_copy_rows(saved.source, mask).ok());
            if let Some(rows) = rows {
                if self.refresh_saved_filter_rows(saved, &rows).is_ok() {
                    refreshed = true;
                    continue;
                }
            }
            self.automatic_filter_blocked = true;
        }
        if refreshed {
            let calculated = self.recalculate(false);
            self.record_cell_changes(|changes| Step::FilterOutput { changes, before });
            calculated
        } else {
            self.record_cell_changes(Step::Cells);
            0
        }
    }

    fn refresh_saved_filter_rows(&mut self, saved: FilterOutput, rows: &[u32]) -> Result<(), String> {
        let src = saved.source;
        let output = Self::filter_copy_area(src, saved.destination, rows)?;
        let sheet = &self.sheets[output.sheet as usize];
        let end = (output.c2 + 1).min(sheet.cols.len() as u32);
        let occupied = (output.c1..end).any(|column| sheet.cols[column as usize].slice(output.r1, output.r2).0
            .iter().any(|&row| !saved.destination.contains(row, column)));
        let shared = self.filter_outputs.iter().any(|other| other.source != src
            && (areas_overlap(other.source, output) || areas_overlap(other.destination, output)));
        if occupied || shared {
            return Err("The refreshed results would overwrite cells outside the saved output.".into());
        }
        self.write_saved_filter_output(src, saved.destination, rows, saved.criteria.clauses, saved.criteria.join, saved.skip_duplicates, true)
    }

    fn copy_range_rows(&mut self, src: Area, dst: Area, rows: Option<&[u32]>) -> Result<(), String> {
        self.check_editable(dst.sheet, dst.r1, dst.c1)?;
        let sheet_delta=i32::from(dst.sheet)-i32::from(src.sheet);
        let sheet_count=self.sheets.len() as i32;
        let source_height = src.r2 - src.r1 + 1;
        let (h, w) = (rows.map_or(source_height, |rows| rows.len() as u32), src.c2 - src.c1 + 1);
        let (dh, dw) = (dst.r2 - dst.r1 + 1, dst.c2 - dst.c1 + 1);
        if let Some(destinations)=self.paste_rows(dst.sheet,dst.r1,dst.r2,h)? {
            let width=if dw%w==0 {dw} else {w};
            if destinations.len() as u64 * width as u64>100_000 || dst.c1+width>MAX_COL {
                return Err("Copy up to 100,000 visible cells within the sheet.".into());
            }
            for &r in &destinations {
                self.check_array_edit(Area{r1:r,r2:r,c2:dst.c1+width-1,..dst})?;
            }
            // Snapshot before any write. Overlapping copies must read the
            // original rows even when one destination is another source.
            let mut source=Vec::new();
            for y in 0..h {
                let r=src.r1+rows.map_or(y,|list|list[y as usize]);
                let data=(src.c1..=src.c2).map(|c|
                    (self.snapshot(src.sheet,r,c),self.origin(src.sheet,r,c))).collect::<Vec<_>>();
                source.push((r,data));
            }
            for (i,&r) in destinations.iter().enumerate() {
                let (original,fields)=&source[i%source.len()];
                for dx in 0..width {
                    let c=dst.c1+dx;
                    let (cell,style)=&fields[(dx%w) as usize];
                    self.record(dst.sheet,r,c);
                    match cell {
                        Snap::Empty=>self.store(dst.sheet,r,c,None),
                        Snap::Value(v)=>self.store(dst.sheet,r,c,Some(v.clone())),
                        Snap::Formula{expr,src:raw,fmt}=>{
                            let moved=if raw.is_some(){expr.clone()} else {
                                formula::copied(expr,r as i64-*original as i64,c as i64-(src.c1+dx%w) as i64,
                                    sheet_delta,sheet_count)
                            };
                            self.put_formula(dst.sheet,r,c,moved,raw.clone(),*fmt,None);
                        }
                    }
                    self.restyle(dst.sheet,r,c,*style);
                    self.pending.push((dst.sheet,r,c));
                }
            }
            return Ok(());
        }
        let down = if dh % h == 0 { dh / h } else { 1 };
        let across = if dw % w == 0 { dw / w } else { 1 };
        if h as u64 * w as u64 * down as u64 * across as u64 > 5_000_000 {
            return Err("That would fill more than five million cells; nothing was changed.".to_string());
        }
        self.check_array_edit(Area {
            r2: (dst.r1 + down * h - 1).min(MAX_ROW - 1),
            c2: (dst.c1 + across * w - 1).min(MAX_COL - 1),
            ..dst
        })?;
        let cells = self.lift(src);
        let (cells, origins) = if let Some(rows) = rows {
            let mut positions = vec![None; source_height as usize];
            for (index, &row) in rows.iter().enumerate() {
                positions[row as usize] = Some(index as u32);
            }
            let cells = cells.into_iter().filter_map(|(row, col, snap)| {
                Some((positions[row as usize]?, col, snap))
            }).collect();
            let origins = if self.tracking {
                rows.iter().flat_map(|row| (src.c1..=src.c2).map(move |col| (src.r1 + row, col)))
                    .map(|(row, col)| self.origin(src.sheet, row, col)).collect()
            } else {
                Vec::new()
            };
            (cells, origins)
        } else {
            (cells, self.origins(src))
        };
        for i in 0..down {
            for k in 0..across {
                let (r, c) = (dst.r1 + i * h, dst.c1 + k * w);
                if r >= MAX_ROW || c >= MAX_COL {
                    continue;
                }
                self.wipe(Area { sheet: dst.sheet, r1: r, c1: c, r2: (r + h - 1).min(MAX_ROW - 1), c2: (c + w - 1).min(MAX_COL - 1) });
                let columns = c as i64 - src.c1 as i64;
                self.drop_at(dst.sheet, r, c, &cells, &|expr, offset, _| {
                    let source_row = src.r1 + rows.map_or(offset, |rows| rows[offset as usize]);
                    formula::copied(expr, (r + offset) as i64 - source_row as i64, columns, sheet_delta, sheet_count)
                });
                self.restyle_block(dst.sheet, r, c, w, &origins);
            }
        }
        Ok(())
    }

    // Format origins of every cell of an area, row by row; empty when nothing is tracked.
    fn origins(&self, a: Area) -> Vec<Option<u64>> {
        if !self.tracking {
            return Vec::new();
        }
        (a.r1..=a.r2).flat_map(|r| (a.c1..=a.c2).map(move |c| (r, c))).map(|(r, c)| self.origin(a.sheet, r, c)).collect()
    }

    fn restyle_block(&mut self, sheet: u16, row: u32, col: u32, width: u32, origins: &[Option<u64>]) {
        for (i, origin) in origins.iter().enumerate() {
            self.restyle(sheet, row + i as u32 / width, col + i as u32 % width, *origin);
        }
    }

    fn follow_names(&mut self, mut names: Vec<(String, Area, bool)>) {
        if !names.is_empty() {
            self.swap_shifted_names(&mut names);
            if self.tracking { self.shift_history.push(Step::ShiftNames(names)); }
            self.rebuild_deps();
            // A moved or resized name can change a result even when no
            // previously populated cell in the shifted strip was read.
            for (id,fc) in self.formulas.iter_mut().enumerate() {
                if fc.live && fc.state==CLEAN { fc.state=DIRTY; self.dirty.push(id as u32); }
            }
        }
    }

    fn swap_shifted_names(&mut self, changes:&mut [(String,Area,bool)]) {
        for (key,area,edited) in changes {
            let previous = self.edited_names.contains(key);
            if *edited { self.edited_names.insert(key.clone()); }
            else { self.edited_names.remove(key); }
            *edited=previous;
            if let Some(current) = self.name_index.get_mut(key) {
                std::mem::swap(current,area);
            }
        }
        for (label,area) in &mut self.names {
            if let Some(current)=self.name_index.get(&label.to_uppercase()) { *area=*current; }
        }
    }

    fn validity_span(&self, mut a: Area) -> Option<Area> {
        let sheet = a.sheet;
        for line in self.line_ops.iter().filter(|line| line.sheet==sheet) {
            let (lo,hi) = if line.rows { (&mut a.r1,&mut a.r2) } else { (&mut a.c1,&mut a.c2) };
            let last = line.max()-1;
            if line.insert {
                let leading = line.rows && line.at==0 && *lo==0;
                if *lo>=line.at && !leading { *lo=lo.saturating_add(line.n); }
                if hi.saturating_add(1)>=line.at { *hi=hi.saturating_add(line.n).min(last); }
                if *lo>*hi { return None; }
            } else {
                (*lo,*hi)=line.span(*lo,*hi)?;
            }
        }
        Some(a)
    }

    // Collect active rule assignments, never the entire repeated sheet.
    // Updated bindings (including explicit removals) override the package.
    pub(crate) fn transfer_rules(&self, area: Area, visible: Option<&[u32]>)
        -> Result<FxMap<u64, Rc<ValidationRule>>, String>
    {
        let mut rules = FxMap::default();
        let limit = "Choose a transfer affecting up to 100,000 validation bindings.";
        let shown = |r| visible.is_none_or(|rows| rows.binary_search(&r).is_ok());
        let last = visible.and_then(|rows| rows.last().copied()).unwrap_or(area.r2);
        let area = Area { r2:last, ..area };
        let mut visited = 0u64;
        for (saved,name) in &self.sheets[area.sheet as usize].validity_spans {
            let Some(a) = self.validity_span(*saved) else {continue};
            if !areas_overlap(area,a) {continue;}
            let (top,bottom) = (area.r1.max(a.r1),area.r2.min(a.r2));
            let (left,right) = (area.c1.max(a.c1),area.c2.min(a.c2));
            visited += u64::from(bottom-top+1)*u64::from(right-left+1);
            if visited>100_000 {return Err(limit.into());}
            let rule = Rc::new(ValidationRule::reference(Some(name.clone())));
            for row in top..=bottom {
                if !shown(row) {continue;}
                for col in left..=right {rules.insert(cell_key(area.sheet,row,col),rule.clone());}
            }
        }
        for (&key,rule) in &self.validations {
            let (r,c) = ((key&0xfffff) as u32, ((key>>20)&0xfff) as u32);
            if (key>>32) as u16 != area.sheet || !area.contains(r,c) || !shown(r) {continue;}
            if rule.original_name.is_some() || !rule.condition.is_empty() {
                rules.insert(key,rule.clone());
                if rules.len()>100_000 {return Err(limit.into());}
            } else {rules.remove(&key);}
        }
        Ok(rules)
    }

    fn apply_transferred_rules(&mut self, changes: FxMap<u64, Rc<ValidationRule>>) {
        if changes.is_empty() { return; }
        let mut before = Vec::with_capacity(changes.len());
        for (key,rule) in changes {
            before.push((key,self.validations.insert(key,rule)));
        }
        if self.tracking {self.shift_history.push(Step::Validation(before));}
    }

    fn copied_rules(&self, src: Area, dst: Area, selected: Option<&[u32]>)
        -> Result<FxMap<u64, Rc<ValidationRule>>, String>
    {
        let mut changes = FxMap::default();
        let (Some(from), Some(to)) = (self.sheets.get(src.sheet as usize), self.sheets.get(dst.sheet as usize))
            else {return Err("No such sheet.".into());};
        if from.validity_spans.is_empty() && to.validity_spans.is_empty() && self.validations.is_empty() {
            return Ok(changes);
        }
        let rows = selected.map_or(src.r2-src.r1+1, |v| v.len() as u32);
        let cols = src.c2-src.c1+1;
        let (dh,dw) = (dst.r2-dst.r1+1, dst.c2-dst.c1+1);
        let visible = self.paste_rows(dst.sheet, dst.r1, dst.r2, rows)?;
        let width = if dw%cols == 0 {dw} else {cols};
        let height = visible.as_ref().map_or(if dh%rows == 0 {dh} else {rows}, |v|v.len() as u32);
        let target = Area {r2:(dst.r1+height-1).min(MAX_ROW-1), c2:(dst.c1+width-1).min(MAX_COL-1), ..dst};
        let clear = Rc::new(ValidationRule::reference(None));
        for key in self.transfer_rules(target,visible.as_deref())?.keys() {
            changes.insert(*key,clear.clone());
        }
        for (key,rule) in self.transfer_rules(src,None)? {
            let (r,c) = ((key&0xfffff) as u32, ((key>>20)&0xfff) as u32);
            let offset = if let Some(indices) = selected {
                let Ok(i) = indices.binary_search(&(r-src.r1)) else {continue;};
                i as u32
            } else {r-src.r1};
            for i in (offset..height).step_by(rows as usize) {
                let row = visible.as_ref().map_or(dst.r1+i, |v|v[i as usize]);
                for j in ((c-src.c1)..width).step_by(cols as usize) {
                    if row >= MAX_ROW || dst.c1+j >= MAX_COL {
                        return Err("The copy would place validation beyond the sheet.".into());
                    }
                    changes.insert(cell_key(dst.sheet,row,dst.c1+j),rule.clone());
                    if changes.len() > 100_000 {
                        return Err("Copy up to 100,000 validation bindings at once.".into());
                    }
                }
            }
        }
        Ok(changes)
    }

    // A dropdown need not be in either rectangle. Update each authored
    // condition once, after resolving overlapping moves of the assignments.
    fn follow_cut_lists(&self, changes:&mut FxMap<u64,Rc<ValidationRule>>, cuts:&[RangeCut])
        -> Result<(),String>
    {
        let mut cache = FxMap::<Rc<ValidationRule>,Option<Rc<ValidationRule>>>::default();
        let mut mapped = |rule:&Rc<ValidationRule>| {
            cache.entry(rule.clone()).or_insert_with(|| {
                crate::ods::map_list_history(&rule.condition,self,&[],&[],cuts)
                    .map(|condition| Rc::new(ValidationRule {condition, ..(**rule).clone()}))
            }).clone()
        };
        for rule in changes.values_mut() {
            if let Some(revised) = mapped(rule) { *rule = revised; }
        }
        for (&key,rule) in &self.validations {
            if !changes.contains_key(&key) {
                if let Some(revised) = mapped(rule) { changes.insert(key,revised); }
            }
        }
        if changes.len() > 200_000 {return Err("Move a smaller set of validation rules.".into());}
        Ok(())
    }

    // Each contiguous group of visible rows is a different translation.
    // A list running across a gap could admit hidden values, so preflight
    // the current addresses before recording any of those translations.
    fn list_cut_segments(&self, src:Area, dst:Area, visible:Option<&[u32]>)
        -> Result<Vec<RangeCut>,String>
    {
        let Some(rows) = visible else {
            return Ok(vec![RangeCut {after:0,source:src,target:dst}]);
        };
        let mut inputs = BTreeSet::new();
        for rule in self.validations.values() {
            if !rule.condition.is_empty() {inputs.insert(rule.condition.as_str());}
        }
        let mut referenced = BTreeSet::new();
        let mut include = |condition:&str| -> Result<(),String> {
            let Some(area) = crate::ods::list_source(self,condition) else {return Ok(());};
            if area.sheet!=src.sheet || !src.contains(area.r1,area.c1) || !src.contains(area.r2,area.c2) {
                return Ok(());
            }
            let first = rows[(area.r1-src.r1) as usize];
            let last = rows[(area.r2-src.r1) as usize];
            if last-first != area.r2-area.r1 {
                return Err("A validation list would span filtered rows. Choose a contiguous destination.".into());
            }
            referenced.insert(area.r1);
            Ok(())
        };
        for condition in inputs {include(condition)?;}
        for saved in &self.saved_list_rules {
            let current = crate::ods::renamed_formula(saved,self);
            let moved = crate::ods::map_list_history(&current,self,&self.line_ops,&self.cell_shifts,&self.range_cuts);
            include(moved.as_deref().unwrap_or(&current))?;
        }
        let mut cuts = Vec::new();
        let mut start = 0;
        while start<rows.len() {
            let mut end=start;
            while end+1<rows.len() && rows[end+1]==rows[end]+1 {end+=1;}
            let (r1,r2)=(src.r1+start as u32,src.r1+end as u32);
            if referenced.range(r1..=r2).next().is_some() {
                cuts.push(RangeCut {after:0, source:Area{r1,r2,..src},
                    target:Area{r1:rows[start],r2:rows[end],..dst}});
            }
            start=end+1;
        }
        Ok(cuts)
    }

    fn cut_rules(&self, src: Area, dst: Area, visible: Option<&[u32]>)
        -> Result<FxMap<u64, Rc<ValidationRule>>, String>
    {
        let source = self.transfer_rules(src,None)?;
        let target = self.transfer_rules(dst,visible)?;
        let mut changes = FxMap::default();
        let clear = Rc::new(ValidationRule::reference(None));
        for &key in source.keys().chain(target.keys()) { changes.insert(key,clear.clone()); }
        for (key,rule) in source {
            let (r,c) = ((key&0xfffff) as u32, ((key>>20)&0xfff) as u32);
            let row = visible.map_or(dst.r1+r-src.r1, |indices| indices[(r-src.r1) as usize]);
            changes.insert(cell_key(dst.sheet,row,dst.c1+c-src.c1),rule);
        }
        Ok(changes)
    }

    // Materialise only the affected part of the original validity spans.
    // More recent changes (including explicit removals) take precedence.
    fn shifted_rules(&self, shift: CellShift) -> Result<FxMap<u64, Rc<ValidationRule>>, String> {
        let op = shift.op;
        let sheet = op.sheet;
        let from = op.at.saturating_sub(u32::from(op.insert));
        let mut current = FxMap::default();
        let limit = "Choose a shift affecting up to 100,000 validation bindings.";
        let mut visited=0u64;
        for (original,name) in &self.sheets[sheet as usize].validity_spans {
            let Some(mut a)=self.validity_span(*original) else { continue };
            if op.rows {
                a.c1=a.c1.max(shift.first); a.c2=a.c2.min(shift.last); a.r1=a.r1.max(from);
            } else {
                a.r1=a.r1.max(shift.first); a.r2=a.r2.min(shift.last); a.c1=a.c1.max(from);
            }
            if a.r1>a.r2 || a.c1>a.c2 { continue; }
            visited+=u64::from(a.r2-a.r1+1)*u64::from(a.c2-a.c1+1);
            if visited>100_000 { return Err(limit.into()); }
            let rule=Rc::new(ValidationRule::reference(Some(name.clone())));
            for r in a.r1..=a.r2 {
                for c in a.c1..=a.c2 { current.insert(cell_key(sheet,r,c),rule.clone()); }
            }
        }
        for (&key,rule) in &self.validations {
            if (key>>32) as u16!=sheet {continue;}
            let (r,c)=((key&0xf_ffff) as u32,((key>>20)&0xfff) as u32);
            let (cross,along)=if op.rows {(c,r)} else {(r,c)};
            if (shift.first..=shift.last).contains(&cross) && along>=from {
                current.insert(key,rule.clone());
                if current.len()>100_000 {return Err(limit.into());}
            }
        }
        let clear = Rc::new(ValidationRule::reference(None));
        let mut updates = FxMap::default();
        for &key in current.keys() {
            if shift.key(key)!=Some(key) { updates.insert(key,clear.clone()); }
        }
        for (key,rule) in current {
            match shift.key(key) {
                Some(target) if target!=key => { updates.insert(target,rule.clone()); }
                None if op.insert => return Err("This shift would push a validation rule off the sheet.".into()),
                _=>{}
            }
            if op.lends_rule(key,false) {
                let stride=if op.rows {1} else {1<<20};
                let first=if op.at==0 {key} else {key+stride};
                for i in 0..op.n {
                    updates.insert(first+u64::from(i)*stride,rule.clone());
                    if updates.len()>100_000 {return Err(limit.into());}
                }
            }
        }
        // A list can be attached to an unrelated cell on another sheet.
        // Translate each distinct definition once, after resolving moved
        // assignments so a displaced source cell cannot overwrite a target.
        let mut mapped=FxMap::<Rc<ValidationRule>,Option<Rc<ValidationRule>>>::default();
        let mut follow=|rule:&Rc<ValidationRule>| {
            mapped.entry(rule.clone()).or_insert_with(|| {
                crate::ods::map_list_edits(&rule.condition,self,&[],&[(0,shift)])
                    .map(|condition|Rc::new(ValidationRule{condition,..(**rule).clone()}))
            }).clone()
        };
        for rule in updates.values_mut() {
            if let Some(revised)=follow(rule) { *rule=revised; }
        }
        for (&key,rule) in &self.validations {
            if !updates.contains_key(&key) {
                if let Some(revised)=follow(rule) {updates.insert(key,revised);}
            }
        }
        if updates.len()>100_000 {return Err(limit.into());}
        Ok(updates)
    }

    // A faraway cell in another column must not block a vertical edit.
    // Horizontal edits likewise depend only on the participating rows.
    fn strip_extent(&self, shift: CellShift) -> u32 {
        let op=shift.op;
        let mut end=op.at;
        let sheet=&self.sheets[op.sheet as usize];
        for (index,column) in sheet.cols.iter().enumerate() {
            let col=index as u32;
            if op.rows {
                if (shift.first..=shift.last).contains(&col) {
                    if let Some(&row)=column.rows.last() {end=end.max(row+1);}
                }
            } else if col>=op.at && !column.slice(shift.first,shift.last).0.is_empty() {
                end=end.max(col+1);
            }
        }
        // A styled blank can contribute to the affected area.
        for (&key,origin) in &self.style_from {
            if origin.is_none() || (key>>32) as u16!=op.sheet {continue;}
            let (r,c)=((key&0xf_ffff) as u32,((key>>20)&0xfff) as u32);
            let (along,cross)=if op.rows {(r,c)} else {(c,r)};
            if (shift.first..=shift.last).contains(&cross) { end=end.max(along+1); }
        }
        end
    }

    /// Insert or remove a rectangular group of cells. Only references fully
    /// inside the perpendicular band follow the shift, unlike whole-line edits.
    pub fn shift_cells(&mut self, selection: Area, vertical: bool, insert: bool) -> Result<usize,String> {
        let Area{sheet,r1,c1,r2,c2}=selection;
        if r2<r1 || c2<c1 {return Err("Select a rectangular range.".into());}
        self.check_editable(sheet,r2,c2)?;
        let op=LineOp {sheet,rows:vertical,insert,
            at:if vertical {r1} else {c1}, n:if vertical {r2-r1+1} else {c2-c1+1}};
        let shift=CellShift {op, first:if vertical {c1} else {r1}, last:if vertical {c2} else {r2}};
        let occupied=self.strip_extent(shift);
        let end=if insert {
            if occupied>op.at && occupied+op.n>op.max() {
                return Err("The shift would push cells off the sheet.".into());
            }
            occupied.max(op.at)+op.n
        } else { occupied.max(op.at+op.n) };
        let band=if vertical {Area{r2:end-1,..selection}} else {Area{c2:end-1,..selection}};
        let size=u64::from(band.r2-r1+1)*u64::from(band.c2-c1+1);
        if size>100_000 || size*3+self.formula_count() as u64>MAX_UNDO_CELLS as u64 {
            return Err("Choose a smaller shift. Up to 100,000 cells can move at once.".into());
        }
        // Structural objects can extend beyond the final populated cell.
        let strip=if vertical {Area{r2:MAX_ROW-1,..selection}} else {Area{c2:MAX_COL-1,..selection}};
        // A cell shift can translate a complete matrix, but cannot split it.
        // Check even blank matrix members before changing any document state.
        let mut array_moves = Vec::new();
        for (index, array) in self.native_arrays.iter().enumerate() {
            let a = array.area;
            if !areas_overlap(a, strip) { continue; }
            let (first, last) = if vertical { (a.r1, a.r2) } else { (a.c1, a.c2) };
            if !insert && array.evaluated && shift.includes(a) && first >= op.at && last < op.at+op.n {
                array_moves.push((index, None));
                continue;
            }
            if !array.evaluated || !shift.includes(a) || first < op.at
                || (!insert && first < op.at + op.n) || op.index(last).is_none()
            {
                return Err("The shift would split a native array formula or affect a block that cannot move safely.".into());
            }
            let next = shift.map(a).ok_or("The shifted array would leave the worksheet.")?;
            if next.r2 - next.r1 != a.r2 - a.r1 || next.c2 - next.c1 != a.c2 - a.c1 {
                return Err("This shift would resize a native array formula.".into());
            }
            array_moves.push((index, Some(next)));
        }
        if !array_moves.is_empty() && self.filter_outputs.iter().any(|output| output.automatic) {
            return Err("Turn off automatic filter copies before shifting array formulas.".into());
        }
        if self.unreadable_formulas()>0 {
            return Err("Some formulas cannot be updated safely. Nothing was shifted.".into());
        }
        let hits=|a:&Area| areas_overlap(*a,strip);
        let mut names=Vec::new();
        for (label,area) in &self.names {
            let next=shift.map(*area).ok_or_else(||format!("The shift would remove named range {label}."))?;
            if next==*area {continue;}
            let key=label.to_uppercase();
            if self.name_last_sheet.contains_key(&key) || self.scoped_names.contains(&key) {
                return Err(format!("The shift crosses a scoped or multi-sheet name: {label}."));
            }
            names.push((key,next,true));
        }
        if self.merged_ranges(sheet).iter().any(hits)
            || self.resized_pivots.values().any(|p|hits(&p.area) || p.created.as_ref().is_some_and(|v|hits(&v.source)))
            || self.sheets.iter().chain(&self.captures).filter_map(|sh|sh.scenario.as_ref()).any(|s|s.ranges.iter().any(hits)) {
            return Err("The shift crosses a merge, pivot or scenario. Use a whole row or column instead.".into());
        }
        let rules=self.shifted_rules(shift)?;
        // Notes are metadata, and a blank annotated cell can be beyond
        // the last populated value. Check the whole strip, not just band.
        for original in &self.sheets[sheet as usize].imported_notes {
            if !original.is_cell() {
                return Err("This sheet contains repeated comments. Use whole rows or columns.".into());
            }
            if let Some((r,c))=self.note_anchor(sheet,original.r1,original.c1) {
                if insert && shift.key(cell_key(sheet,r,c)).is_none() && !self.comments.contains_key(&cell_key(sheet,r,c)) {
                    return Err("The shift would push a comment off the sheet.".into());
                }
            }
        }
        let move_notes=self.comments.keys().any(|&key|shift.key(key)!=Some(key));
        if insert && move_notes && self.comments.iter().any(|(&key,note)|!note.text.is_empty() && shift.key(key).is_none()) {
            return Err("The shift would push a comment off the sheet.".into());
        }
        let mut pictures=BTreeMap::new();
        for (&key,pic) in &self.pictures {
            let owner=(key>>32) as u16;
            let r=(key&0xf_ffff) as u32;
            let c=((key>>20)&0xfff) as u32;
            let target=if shift.includes(Area{sheet:owner,r1:r,r2:r,c1:c,c2:c}) {
                op.key(key).ok_or("The shift would remove a picture anchor.")?
            } else {key};
            pictures.insert(target,pic.clone());
        }
        let mut charts=self.chart_changes.clone();
        for chart in charts.values_mut() {
            let follow=|area:&mut Area| -> Result<(),String> {
                *area=shift.map(*area).ok_or("The shift would remove a linked chart range.")?;
                Ok(())
            };
            for a in chart.source.iter_mut().chain(chart.data_range.iter_mut()) {
                follow(a)?;
                if a.r1==a.r2 || a.c1==a.c2 {
                    return Err("Keep the headings and data of the chart source.".into());
                }
            }
            if let Some(layout)=chart.series_layout.as_mut() {
                follow(&mut layout.categories)?;
                for series in &mut layout.series {
                    if let Some(label)=series.label.as_mut() {follow(label)?;}
                    follow(&mut series.values)?;
                }
            }
            for series in chart.series_ranges.values_mut() {
                follow(&mut series.label)?;
                follow(&mut series.values)?;
            }
        }
        let within=|p:&CRef| if vertical {(c1..=c2).contains(&p.col)} else {(r1..=r2).contains(&p.row)};
        let follow=|home:u16,a:&CRef,b:&CRef| {
            if within(a) && within(b) {op.moved(home,a,b)} else {Moved::Same}
        };
        let width=band.c2-c1+1;
        let target=|r:u32,c:u32| {
            if vertical { op.index(r).map(|row|(row,c)) }
            else { op.index(c).map(|col|(r,col)) }
        };
        let mut moved=Vec::new();
        for (dr,dc,snap) in self.lift(band) {
            if let Some((r,c))=target(r1+dr,c1+dc) {moved.push((r-r1,c-c1,snap));}
        }
        let mut styles=vec![None;size as usize];
        for r in r1..=band.r2 {
            for c in c1..=band.c2 {
                if let Some((tr,tc))=target(r,c).filter(|&(tr,tc)|band.contains(tr,tc)) {
                    styles[((tr-r1)*width+tc-c1) as usize]=self.origin(sheet,r,c);
                }
            }
        }
        if !rules.is_empty() {
            let mut previous=Vec::with_capacity(rules.len());
            for (key,rule) in rules {
                previous.push((key,self.validations.insert(key,rule)));
            }
            if self.tracking {self.shift_history.push(Step::Validation(previous));}
        }
        let before=std::mem::replace(&mut self.chart_changes,charts);
        self.cell_shifts.push((self.line_ops.len(),shift));
        let pictures=std::mem::replace(&mut self.pictures,pictures);
        let comments=move_notes.then(|| {
            let next=self.comments.iter().filter_map(|(&k,v)|shift.key(k).map(|to|(to,v.clone()))).collect();
            std::mem::replace(&mut self.comments,next)
        });
        if self.tracking {self.shift_history.push(Step::ShiftObjects {change:shift,charts:before,pictures,comments});}
        self.rewrite_formulas(Some(band),&follow);
        self.wipe(band);
        self.drop_at(sheet,r1,c1,&moved,&|expr,_,_| {
            formula::rewrite(expr,&mut |a,b|follow(sheet,a,b)).unwrap_or_else(||expr.clone())
        });
        self.restyle_block(sheet,r1,c1,width,&styles);
        self.follow_names(names);
        let previous = (!array_moves.is_empty()).then(|| self.native_arrays.clone());
        // Reverse index order keeps the unprocessed positions valid.
        for (index, next) in array_moves.into_iter().rev() {
            if let Some(area) = next { self.native_arrays[index].area = area; }
            else { self.native_arrays.swap_remove(index); }
        }
        Ok(self.finish_cells(previous))
    }

    // Moves cells within a sheet. References to the moved cells follow them, wherever
    // the formula is; the moved formulas otherwise keep pointing where they did.
    pub fn move_range(&mut self, src: Area, row: u32, col: u32) -> Result<usize, String> {
        self.move_to_sheet(src, src.sheet, row, col)
    }

    pub fn move_to_sheet(&mut self, src: Area, target: u16, row: u32, col: u32) -> Result<usize, String> {
        self.move_rows_to_sheet(src,target,row,col,None)
    }

    pub fn move_visible(&mut self,src:Area,target:u16,row:u32,col:u32,last:u32)->Result<usize,String>{
        let rows=self.visible_move_rows(src,target,row,last)?;
        self.move_rows_to_sheet(src,target,row,col,Some(&rows))
    }

    fn visible_move_rows(&self,src:Area,target:u16,row:u32,last:u32)->Result<Vec<u32>,String>{
        if src.r2<src.r1 || src.c2<src.c1 || src.r2>=MAX_ROW || src.c2>=MAX_COL ||
           (src.r2-src.r1+1) as u64*(src.c2-src.c1+1) as u64>100_000 {
            return Err("Move up to 100,000 cells within the worksheet.".into());
        }
        let height=src.r2-src.r1+1;
        let rows=self.paste_rows(target,row,last,height)?.ok_or("The destination filter changed.")?;
        if rows.len()!=height as usize {return Err("Select exactly one visible destination block for a cut.".into());}
        Ok(rows)
    }

    // Overlay edited notes on their original XML at the current coordinates.
    // Plan from a snapshot: an overlapping move cannot consume its own output.
    fn notes_in_transfer(&self, src: Area, dst: Area, visible: Option<&[u32]>)
        -> Result<FxMap<u64, CommentEdit>, String>
    {
        let affected = |s, r, c| (s == src.sheet && src.contains(r,c)) ||
            (s == dst.sheet && (dst.c1..=dst.c2).contains(&c) &&
             visible.map_or((dst.r1..=dst.r2).contains(&r), |indices| indices.binary_search(&r).is_ok()));
        let mut notes = FxMap::default();
        for owner in [src.sheet, dst.sheet] {
            let sh = &self.sheets[owner as usize];
            for original in &sh.imported_notes {
                if !original.is_cell() {
                    if areas_overlap(*original,src) || areas_overlap(*original,dst) ||
                        !self.line_ops.is_empty() || !self.cell_shifts.is_empty() || visible.is_some() {
                        return Err("This transfer may split a repeated comment. Move a different range.".into());
                    }
                    continue;
                }
                let Some((r,c)) = self.note_anchor(owner,original.r1,original.c1) else {continue};
                if !affected(owner,r,c) { continue; }
                let key = cell_key(owner,r,c);
                let source = sh.saved_notes.get(&cell_key(owner,original.r1,original.c1))
                    .ok_or("This comment cannot be transferred safely.")?.clone();
                let edit = self.comments.get(&key);
                if edit.is_some_and(|v| v.text.is_empty()) { continue; }
                let mut note = edit.cloned().unwrap_or_else(|| CommentEdit {
                    text:source.text.clone(), preserve_metadata:true, source:None,
                });
                if note.preserve_metadata && note.source.is_none() { note.source = Some(source); }
                crate::ods::transferred_comment(&mut note)?;
                notes.insert(key,note);
            }
            if src.sheet == dst.sheet { break; }
        }
        for (&key, note) in &self.comments {
            if !note.text.is_empty() && affected((key>>32) as u16, (key&0xfffff) as u32, ((key>>20)&0xfff) as u32) {
                notes.entry(key).or_insert_with(|| note.clone());
            }
        }
        Ok(notes)
    }

    fn apply_transferred_notes(&mut self, changes: FxMap<u64, CommentEdit>) {
        for (key,note) in changes {
            let before = self.comments.insert(key,note);
            if self.tracking { self.shift_history.push(Step::Comment { key, before }); }
        }
    }

    fn cut_notes(&self, src: Area, dst: Area, visible: Option<&[u32]>)
        -> Result<FxMap<u64, CommentEdit>, String>
    {
        let notes = self.notes_in_transfer(src,dst,visible)?;
        let mut changes = FxMap::default();
        for &key in notes.keys() {
            changes.insert(key, CommentEdit {text:String::new(), preserve_metadata:false, source:None});
        }
        for (key, mut note) in notes {
            let (r,c) = ((key&0xfffff) as u32, ((key>>20)&0xfff) as u32);
            if (key>>32) as u16 != src.sheet || !src.contains(r,c) { continue; }
            let row = visible.map_or(dst.r1+r-src.r1, |indices| indices[(r-src.r1) as usize]);
            note.preserve_metadata = note.source.is_some();
            changes.insert(cell_key(dst.sheet,row,dst.c1+c-src.c1),note);
        }
        Ok(changes)
    }

    fn cut_chart_ranges(&mut self, src:Area, dst:Area) {
        for (part, chart) in &mut self.chart_changes {
            let before = chart.clone();
            let mut changed = false;
            let mut follow = |area:&mut Area| {
                if area.sheet != src.sheet || !src.contains(area.r1,area.c1) || !src.contains(area.r2,area.c2) {
                    return;
                }
                *area = Area {
                    sheet:dst.sheet, r1:dst.r1+(area.r1-src.r1), r2:dst.r1+(area.r2-src.r1),
                    c1:dst.c1+(area.c1-src.c1), c2:dst.c1+(area.c2-src.c1),
                };
                changed = true;
            };
            for a in chart.source.iter_mut().chain(chart.data_range.iter_mut()) { follow(a); }
            if let Some(layout) = &mut chart.series_layout {
                follow(&mut layout.categories);
                for series in &mut layout.series {
                    if let Some(label) = series.label.as_mut() { follow(label); }
                    follow(&mut series.values);
                }
            }
            for ranges in chart.series_ranges.values_mut() {
                follow(&mut ranges.label);
                follow(&mut ranges.values);
            }
            if !changed { continue; }
            if chart.source != before.source && chart.placement.is_none() {
                chart.placement = before.source;
            }
            if self.tracking {
                self.shift_history.push(Step::Chart {part:part.clone(), before:Some(before)});
            }
        }
    }

    fn move_rows_to_sheet(&mut self,src:Area,target:u16,row:u32,col:u32,visible:Option<&[u32]>) -> Result<usize,String>{
        self.check_editable(src.sheet, src.r1, src.c1)?;
        self.check_editable(target, row, col)?;
        if src.r2 - src.r1 >= MAX_ROW - row || src.c2 - src.c1 >= MAX_COL - col {
            return Err("The moved range would extend beyond the sheet.".into());
        }
        if (src.r2 - src.r1 + 1) as u64 * (src.c2 - src.c1 + 1) as u64 > 5_000_000 {
            return Err("The selection exceeds five million cells.".into());
        }
        let (rows, cols) = (row as i64 - src.r1 as i64, col as i64 - src.c1 as i64);
        if visible.is_none() && target == src.sheet && (rows, cols) == (0, 0) {
            return Ok(0);
        }
        let follow = |home: u16, a: &CRef, b: &CRef| -> Moved {
            let sheet = if a.sheet == SAME_SHEET { home as i32 } else { a.sheet };
            let inside = a.sheet == b.sheet && sheet == src.sheet as i32 && src.contains(a.row, a.col) && src.contains(b.row, b.col);
            if !inside {
                return Moved::Same;
            }
            let destination = if target == src.sheet { a.sheet } else { target as i32 };
            let to = |r: &CRef| CRef {
                sheet: destination,
                row: visible.map_or((r.row as i64+rows) as u32,|indices|indices[(r.row-src.r1) as usize]),
                col: (r.col as i64 + cols) as u32, ..*r
            };
            Moved::To(to(a), to(b))
        };
        let dst = Area {
            sheet: target,
            r1: row,
            c1: col,
            r2: (row + (src.r2 - src.r1)).min(MAX_ROW - 1),
            c2: (col + (src.c2 - src.c1)).min(MAX_COL - 1),
        };
        // Only complete workbook rectangles follow a cut. A name that also
        // covers cells outside the source continues to point at its old area.
        let mut names = Vec::new();
        for (label, a) in &self.names {
            if a.sheet != src.sheet || !src.contains(a.r1,a.c1) || !src.contains(a.r2,a.c2) {
                continue;
            }
            let key = label.to_uppercase();
            if self.scoped_names.contains(&key) || self.name_last_sheet.contains_key(&key) {
                return Err(format!("This move crosses a scoped or multi-sheet name: {label}."));
            }
            let to_row = |r: u32| visible.map_or(row + (r-src.r1), |indices| indices[(r-src.r1) as usize]);
            let (r1, r2) = (to_row(a.r1), to_row(a.r2));
            if r2-r1 != a.r2-a.r1 {
                return Err(format!("The move would split named range {label} across filtered rows."));
            }
            let next = Area { sheet: target, r1, r2, c1: col+(a.c1-src.c1), c2: col+(a.c2-src.c1) };
            names.push((key, next, true));
        }
        // A matrix travels as a unit. Do not turn a partial selection into
        // independently editable INDEX expressions or overwrite another array.
        let mut arrays = Vec::new();
        for (index, array) in self.native_arrays.iter().enumerate() {
            let area = array.area;
            if !areas_overlap(area, src) { continue; }
            if !array.evaluated || !src.contains(area.r1, area.c1) || !src.contains(area.r2, area.c2) {
                return Err("Cut the complete native array formula.".into());
            }
            if visible.is_some() || self.filter_outputs.iter().any(|output| output.automatic) {
                return Err("Move array formulas outside filtered transfers and automatic filter copies.".into());
            }
            arrays.push((index, Area {
                sheet: target, r1: row + (area.r1-src.r1), c1: col + (area.c1-src.c1),
                r2: row + (area.r2-src.r1), c2: col + (area.c2-src.c1),
            }));
        }
        if let Some(indices)=visible {
            if (src.r1..=src.r2).any(|r|self.filtered_row(src.sheet,r)) {
                return Err("Copy instead of cutting a filtered source.".into());
            }
            // A reference to a rectangle cannot be spread across hidden
            // rows without also including their values. Refuse that move
            // before changing either end, including dependants on other sheets.
            if indices.windows(2).any(|p|p[1]!=p[0]+1) {
                for fc in self.formulas.iter().filter(|fc|fc.live && fc.src.is_none()) {
                    let mut split=false;
                    let _=formula::rewrite(&fc.expr,&mut |a,b|{
                        if let Moved::To(first,last)=follow(fc.sheet,a,b) {
                            if first.row.abs_diff(last.row)!=a.row.abs_diff(b.row) {split=true;}
                        }
                        Moved::Same
                    });
                    if split {return Err("A formula range would span filtered rows. Choose a contiguous destination.".into());}
                }
            }
            for &r in indices {
                let line=Area{r1:r,r2:r,..dst};
                if areas_overlap(src,line) {return Err("Move outside the source when pasting into filtered rows.".into());}
                self.check_input_range(line)?;
                self.check_array_edit(line)?;
            }
        } else {self.check_array_edit(dst)?;}
        let mut rules = self.cut_rules(src,dst,visible)?;
        let notes = self.cut_notes(src,dst,visible)?;
        let cuts = self.list_cut_segments(src,dst,visible)?;
        if !cuts.is_empty() {self.follow_cut_lists(&mut rules,&cuts)?;}
        let mut cells = self.lift(src);
        if let Some(indices)=visible {
            for (y,_,_) in &mut cells {*y=indices[*y as usize]-row;}
        }
        let origins = self.origins(src);
        let width = src.c2 - src.c1 + 1;
        self.rewrite_formulas(Some(src), &follow);
        self.wipe(src);
        // The cells left behind lose their format, as in OpenOffice.
        self.restyle_block(src.sheet, src.r1, src.c1, width, &vec![None; origins.len()]);
        if let Some(indices)=visible {
            for &r in indices {self.wipe(Area{r1:r,r2:r,..dst});}
        } else {self.wipe(dst);}
        self.drop_at(target, row, col, &cells, &|e, _, _| {
            formula::rewrite(e, &mut |a, b| {
                let moved = follow(src.sheet, a, b);
                if src.sheet == target {
                    return moved;
                }
                // Inside a moved formula, references outside the moved block keep
                // pointing at the original sheet even if their sheet was implicit.
                let explicit = |r: &CRef| CRef {
                    sheet: if r.sheet == SAME_SHEET { src.sheet as i32 } else { r.sheet },
                    ..*r
                };
                match moved {
                    Moved::Same => Moved::To(explicit(a), explicit(b)),
                    other => other,
                }
            }).unwrap_or_else(|| e.clone())
        });
        if let Some(indices)=visible {
            for (&r,styles) in indices.iter().zip(origins.chunks(width as usize)) {
                self.restyle_block(target,r,col,width,styles);
            }
        } else {self.restyle_block(target, row, col, width, &origins);}
        if visible.is_none() {self.cut_chart_ranges(src,dst);}
        if self.tracking && (!self.saved_list_rules.is_empty() || self.has_saved_objects) {
            for mut cut in cuts {
                cut.after=self.line_ops.len()+self.cell_shifts.len();
                self.range_cuts.push(cut);
                self.shift_history.push(Step::RangeCut(cut));
            }
        }
        self.apply_transferred_rules(rules);
        self.apply_transferred_notes(notes);
        self.follow_names(names);
        let previous = (!arrays.is_empty()).then(|| self.native_arrays.clone());
        for (index, next) in arrays {
            self.native_arrays[index].area = next;
        }
        Ok(self.finish_cells(previous))
    }

    // Passes every reference of every formula outside `skip` through `f`.
    fn rewrite_formulas(&mut self, skip: Option<Area>, f: &dyn Fn(u16, &CRef, &CRef) -> Moved) {
        let mut changed = Vec::new();
        for fc in self.formulas.iter().filter(|fc| fc.live && fc.src.is_none()) {
            if skip.map_or(false, |a| a.sheet == fc.sheet && a.contains(fc.row, fc.col)) {
                continue;
            }
            if let Some(expr) = formula::rewrite(&fc.expr, &mut |a, b| f(fc.sheet, a, b)) {
                changed.push((fc.sheet, fc.row, fc.col, expr, fc.fmt));
            }
        }
        for (sheet, row, col, expr, fmt) in changed {
            self.record(sheet, row, col);
            self.put_formula(sheet, row, col, expr, None, fmt, None);
            self.pending.push((sheet, row, col));
        }
    }

    // Sorts the rows of an area by one of its columns. Numbers come before text and
    // empty cells last, in either direction.
    pub fn sort_range(&mut self, a: Area, key_col: u32, ascending: bool) -> Result<usize, String> {
        self.sort_by_columns(a, &[(key_col, ascending)], false)
    }

    pub fn sort_by_columns(&mut self, a: Area, keys: &[(u32, bool)], case_sensitive: bool) -> Result<usize, String> {
        self.sort_cells(a, keys, case_sensitive)?;
        Ok(self.finish_edit())
    }

    fn sort_cells(&mut self, a: Area, keys: &[(u32, bool)], case_sensitive: bool) -> Result<(), String> {
        if keys.is_empty() || keys.iter().any(|(col, _)| *col < a.c1 || *col > a.c2) {
            return Err("Select sort columns within the selected table.".into());
        }
        self.check_editable(a.sheet, a.r1, a.c1)?;
        let (used, used_cols) = self.sheets[a.sheet as usize].extent();
        if used == 0 || a.r1 >= used || a.c1 >= used_cols {
            return Ok(());
        }
        let a = Area { r2: a.r2.min(used - 1), c2: a.c2.min(used_cols - 1), ..a };
        self.check_array_edit(a)?;
        let width = a.c2 - a.c1 + 1;
        if (a.r2 - a.r1 + 1) as u64 * width as u64 > 5_000_000 {
            return Err("That is more than five million cells to sort; nothing was changed.".to_string());
        }
        let mut order: Vec<u32> = (a.r1..=a.r2).collect();
        // Stable sorting from the last key keeps one key column in memory at a time.
        for &(column, ascending) in keys.iter().rev() {
            let values: Vec<_> = (a.r1..=a.r2).map(|row| self.value_at(a.sheet, row, column)).collect();
            order.sort_by(|x, y| compare_sort_values(&values[(*x - a.r1) as usize], &values[(*y - a.r1) as usize], ascending, case_sensitive));
        }
        // Read every row that moves before writing any of them.
        let moves: Vec<(u32, u32, Vec<(u32, u32, Snap)>, Vec<Option<u64>>)> = order
            .iter()
            .enumerate()
            .map(|(i, from)| (a.r1 + i as u32, *from))
            .filter(|(to, from)| to != from)
            .map(|(to, from)| {
                let line = Area { r1: from, r2: from, ..a };
                (to, from, self.lift(line), self.origins(line))
            })
            .collect();
        for (to, from, cells, origins) in &moves {
            self.wipe(Area { r1: *to, r2: *to, ..a });
            let moved = *to as i64 - *from as i64;
            self.drop_at(a.sheet, *to, a.c1, cells, &|e, _, _| formula::shifted(e, moved, 0));
            self.restyle_block(a.sheet, *to, a.c1, width, origins);
        }
        Ok(())
    }

    /// Sorts the data rows by one field and inserts live subtotal and total formulas.
    pub fn insert_group_subtotals(&mut self, area: Area, group: u32, columns: &[(u32, u8)],
        ascending: bool, case_sensitive: bool,
    ) -> Result<usize, String> {
        self.insert_subtotals_by(area, &[group], columns, ascending, case_sensitive)
    }

    pub(crate) fn insert_subtotals_by(&mut self, area: Area, group_columns: &[u32], columns: &[(u32, u8)],
        ascending: bool, case_sensitive: bool,
    ) -> Result<usize, String> {
        let rules: Vec<_> = group_columns.iter().map(|&group| SubtotalRule { group, columns: columns.to_vec() }).collect();
        self.insert_subtotal_rules(area, &rules, ascending, case_sensitive)
    }

    pub(crate) fn insert_subtotal_rules(&mut self, area: Area, rules: &[SubtotalRule],
        ascending: bool, case_sensitive: bool,
    ) -> Result<usize, String> {
        self.check_editable(area.sheet, area.r2, area.c2)?;
        let in_table = |column| (area.c1..=area.c2).contains(&column);
        let group_columns: Vec<_> = rules.iter().map(|rule| rule.group).collect();
        if area.r1 >= area.r2 || !(1..=3).contains(&rules.len())
            || group_columns.iter().enumerate().any(|(i, &col)| !in_table(col) || group_columns[..i].contains(&col))
            || rules.iter().any(|rule| rule.columns.is_empty() || rule.columns.iter().any(|&(col, function)|
                !in_table(col) || group_columns.contains(&col) || !(1..=11).contains(&function)))
        {
            return Err("Choose distinct groups and at least one calculation for each group.".into());
        }
        let data = Area { r1: area.r1 + 1, ..area };
        let (used_rows, used_cols) = self.sheets[area.sheet as usize].extent();
        if area.r2 >= used_rows || area.c2 >= used_cols {
            return Err("Select a heading row and the populated table below it.".into());
        }
        let cell_count = (data.r2 - data.r1 + 1) as usize * (data.c2 - data.c1 + 1) as usize;
        if cell_count > MAX_UNDO_CELLS / 3 {
            return Err("The selected data is too large to subtotal in one undoable operation.".into());
        }
        if self.subtotal_settings.iter().any(|settings| areas_overlap(settings.result_area, data)) {
            return Err("Select data outside existing subtotal groups.".into());
        }
        if self.live_formulas().any(|fc| fc.sheet == data.sheet && data.contains(fc.row, fc.col)
            && matches!(fc.expr, Expr::Func(formula::F::Subtotal, _)))
        {
            return Err("Select the original data without existing subtotal rows.".into());
        }
        if (data.r1..=data.r2).any(|row| self.filtered_row(data.sheet, row)) {
            return Err("Clear the filter before inserting subtotals.".into());
        }
        if self.unreadable_formulas() != 0 {
            return Err("This workbook contains formulas whose references cannot be updated when subtotal rows are inserted.".into());
        }
        for &group in &group_columns {
            if !matches!(self.value_at(area.sheet, area.r1, group), Value::Text(text) if !text.is_empty()) {
                return Err("Each group column needs a heading.".into());
            }
        }
        self.check_array_edit(data)?;
        let mut keys: Vec<_> = (data.r1..=data.r2).map(|row| {
            group_columns.iter().map(|&group| {
                let value = self.value_at(data.sheet, row, group);
                let label = self.cell(data.sheet, row, group).map(|cell| self.display_cell(cell).0).unwrap_or_default();
                (value, label)
            }).collect::<Vec<_>>()
        }).collect();
        let compare = |x: &Value, y: &Value| compare_sort_values(x, y, ascending, case_sensitive);
        keys.sort_by(|left, right| left.iter().zip(right).map(|((a, _), (b, _))| compare(a, b))
            .find(|ordering| !ordering.is_eq()).unwrap_or(std::cmp::Ordering::Equal));
        struct SubtotalRow<'a> {
            start: u32,
            end: u32,
            level: usize,
            label: &'a str,
        }
        let mut subtotals = Vec::new();
        let mut starts = vec![0; group_columns.len()];
        for end in 1..=keys.len() {
            let shared = keys.get(end).map_or(0, |next| keys[end - 1].iter().zip(next)
                .take_while(|((a, _), (b, _))| compare(a, b).is_eq()).count());
            // Finish inner groups first when several groups end on the same source row.
            for level in (shared..group_columns.len()).rev() {
                let start = std::mem::replace(&mut starts[level], end);
                subtotals.push(SubtotalRow {
                    start: data.r1 + start as u32,
                    end: data.r1 + end as u32,
                    level,
                    label: keys[start][level].1.as_str(),
                });
            }
        }
        if subtotals.len() > MAX_UNDO_STEPS {
            return Err(format!("This operation supports up to {} distinct subtotal groups.", MAX_UNDO_STEPS));
        }
        // Every inserted group row also moves the cells below it and their undo records.
        let changed_cells = cell_count.saturating_add(self.edited.len());
        if changed_cells.saturating_mul(subtotals.len()) > 5 * MAX_UNDO_CELLS {
            return Err("The subtotal rows would move too many cells in one undoable operation.".into());
        }
        if used_rows + subtotals.len() as u32 + 1 > MAX_ROW {
            return Err("The subtotal rows would push populated cells off the sheet.".into());
        }
        let mut steps = Vec::with_capacity(subtotals.len() + 2);
        let sort: Vec<_> = group_columns.iter().map(|&group| (group, ascending)).collect();
        self.sort_cells(data, &sort, case_sensitive)?;
        steps.push(Step::Cells(std::mem::take(&mut self.current)));
        let mut next = subtotals.len();
        while next > 0 {
            let end = subtotals[next - 1].end;
            let first = subtotals[..next].partition_point(|subtotal| subtotal.end < end);
            let count = next - first + usize::from(next == subtotals.len());
            let operation = LineOp { sheet: data.sheet, rows: true, at: end, n: count as u32, insert: true };
            match self.edit_lines_step(operation) {
                Ok(step) => steps.push(step),
                Err(error) => {
                    self.reverse(Step::Group(steps), -1);
                    return Err(error);
                }
            }
            next = first;
        }
        let suffixes = ["", "Average", "Count", "Count", "Max", "Min", "Product",
            "StDev", "StDev", "Sum", "Var", "Var"];
        let mut detail_groups = Vec::with_capacity(subtotals.len());
        for (offset, subtotal) in subtotals.iter().enumerate() {
            let rule = &rules[subtotal.level];
            let suffix = if rule.columns.len() == 1 { suffixes[rule.columns[0].1 as usize] } else { "Result" };
            let start = subtotal.start + subtotals.partition_point(|earlier| earlier.end <= subtotal.start) as u32;
            let end = subtotal.end + offset as u32;
            let group_label = if subtotal.label.is_empty() { "(empty)" } else { subtotal.label };
            let label = format!("{group_label} {suffix}");
            self.write_subtotal_row(data.sheet, end, start, rule.group, &label, &rule.columns);
            detail_groups.push((start, end));
        }
        let last = data.r2 + subtotals.len() as u32 + 1;
        self.write_subtotal_row(data.sheet, last, data.r1, rules[0].group, "Grand Total", &rules[0].columns);
        steps.push(Step::Cells(std::mem::take(&mut self.current)));
        let outline_ids = self.add_subtotal_outlines(data.sheet, data.r1, last, &detail_groups, &mut steps);
        steps.push(Step::SubtotalSettings(self.subtotal_settings.clone()));
        self.subtotal_settings.push(SubtotalSettings {
            // The existing range already follows the data during the insertions.
            // The final subtotal at each level and the grand total follow its last data row.
            database_area: Area { r2: last - group_columns.len() as u32 - 1, ..area },
            result_area: Area { r2: last, ..area },
            detail_groups,
            outline_ids,
            rules: rules.to_vec(),
            ascending,
            case_sensitive,
        });
        if self.tracking {
            self.undo.push(Step::Group(steps));
            self.redo.clear();
            if self.undo.len() > MAX_UNDO_STEPS {
                self.undo.drop_oldest();
            }
        }
        Ok(self.recalc_moved())
    }

    fn add_subtotal_outlines(&mut self, sheet: u16, start: u32, end: u32, details: &[(u32, u32)], steps: &mut Vec<Step>)
        -> Option<std::ops::Range<u32>>
    {
        let existing = self.row_outlines.iter().filter(|group| group.sheet == sheet);
        if existing.clone().any(|group| !group.removed && group.start < end && start < group.end) {
            return None;
        }
        let first = existing.map(|group| group.index).max().map_or(0, |index| index + 1);
        let mut spans = vec![(start, end)];
        spans.extend_from_slice(details);
        spans.sort_unstable_by_key(|&(start, end)| (start, std::cmp::Reverse(end)));
        steps.push(Step::OutlineGroups { groups: self.row_outlines.clone(), visibility: None });
        let mut ends = Vec::new();
        for (offset, (start, end)) in spans.into_iter().enumerate() {
            while ends.last().is_some_and(|&parent_end| parent_end <= start) { ends.pop(); }
            ends.push(end);
            self.row_outlines.push(RowOutline {
                sheet, index: first + offset as u32, start, end, level: ends.len(), saved_collapsed: false,
                collapsed: false, authored: true, removed: false,
            });
        }
        Some(first..first + details.len() as u32 + 1)
    }

    fn write_subtotal_row(&mut self, sheet: u16, row: u32, start: u32, group: u32, label: &str, columns: &[(u32, u8)]) {
        self.record(sheet, row, group);
        self.store(sheet, row, group, Some(Cell::Text(Rc::from(label))));
        self.pending.push((sheet, row, group));
        for &(col, function) in columns {
            let first = CRef { sheet: SAME_SHEET, row: start, col, flags: formula::ABS_ROW | formula::ABS_COL };
            let last = CRef { row: row - 1, ..first };
            let expr = Expr::Func(formula::F::Subtotal, vec![Expr::Num(function.into()), Expr::Range(first, last)]);
            self.record(sheet, row, col);
            self.put_formula(sheet, row, col, expr, None, Fmt::General, None);
            self.pending.push((sheet, row, col));
        }
    }

    // The block of filled cells around a cell: grown until a blank row and column surround it.
    /// Count populated cells and summarise only numeric observations.
    /// Scan the occupied slices, including hidden cells, rather than expand
    /// a selection such as the entire sheet into individual coordinates.
    pub fn selection_summary(&self, area:Area)->String {
        let (mut count,mut populated,mut errors)=(0u64,0u64,0u64);
        let (mut total,mut correction)=(0.0_f64,0.0_f64);
        let (mut min,mut max)=(f64::INFINITY,f64::NEG_INFINITY);
        if let Some(sh)=self.sheets.get(area.sheet as usize){
            for col in area.c1..area.c2.saturating_add(1).min(sh.cols.len() as u32) {
                for cell in sh.cols[col as usize].slice(area.r1,area.r2).1 {
                    populated+=1;
                    match self.cell_value(cell) {
                        Value::Num(n)=>{
                            let next=total+n;
                            correction+=if total.abs()>=n.abs(){(total-next)+n}else{(n-next)+total};
                            total=next;
                            min=min.min(n);
                            max=max.max(n);
                            count+=1;
                        }
                        Value::Err(_)=>errors+=1,
                        _=>{}
                    }
                }
            }
        }
        let total=total+correction;
        let display=|n:f64|if n.is_finite(){value::fmt_general(n)}else{"—".into()};
        let (average,smallest,largest)=if count==0 {("—".into(),"—".into(),"—".into())}
            else {(display(total/count as f64),display(min),display(max))};
        format!("{}\t{count}\t{average}\t{smallest}\t{largest}\t{populated}\t{errors}",display(total))
    }

    /// Ctrl+Arrow walks to the edge of a populated run, or the first
    /// populated cell across a gap. Use the sparse column index vertically.
    pub fn data_edge(&self,sheet:u16,row:u32,col:u32,vertical:bool,forward:bool)->u32 {
        let end=if forward {if vertical {MAX_ROW-1}else{MAX_COL-1}}else{0};
        let Some(sh)=self.sheets.get(sheet as usize) else{return end};
        if vertical {
            let Some(column)=sh.cols.get(col as usize) else{return end};
            let rows=&column.rows;
            let pos=rows.partition_point(|&r|r<row);
            let here=rows.get(pos)==Some(&row);
            if forward {
                let i=pos+usize::from(here);
                let Some(&next)=rows.get(i) else{return end};
                if !here || next!=row+1 {return next;}
                // In a contiguous run, value minus offset stays constant.
                let mut lo=i;
                let mut hi=rows.len();
                while lo+1<hi {
                    let mid=(lo+hi)/2;
                    if rows[mid]-next==(mid-i) as u32 {lo=mid;}else{hi=mid;}
                }
                rows[lo]
            } else {
                if pos==0 {return end;}
                let next=rows[pos-1];
                if !here || next+1!=row {return next;}
                let mut lo=0;
                let mut hi=pos-1;
                while lo<hi {
                    let mid=(lo+hi)/2;
                    if next-rows[mid]==(pos-1-mid) as u32 {hi=mid;}else{lo=mid+1;}
                }
                rows[lo]
            }
        } else {
            if col==end {return end;}
            let advance=|c:u32| if forward {c+1}else{c-1};
            let filled=|c:u32|sh.get(row,c).is_some();
            let mut c=advance(col);
            if filled(col) && filled(c) {
                while c!=end && filled(advance(c)) {c=advance(c);}
            } else {
                while c!=end && !filled(c) {c=advance(c);}
            }
            c
        }
    }

    pub fn region(&self, sheet: u16, row: u32, col: u32) -> Area {
        let mut a = Area { sheet, r1: row, c1: col, r2: row, c2: col };
        let Some(sh) = self.sheets.get(sheet as usize) else { return a };
        let filled = |r1: u32, c1: u32, r2: u32, c2: u32| {
            (c1..=c2).any(|c| sh.cols.get(c as usize).map_or(false, |col| !col.slice(r1, r2).0.is_empty()))
        };
        loop {
            let before = a;
            let (left, right) = (a.c1.saturating_sub(1), (a.c2 + 1).min(MAX_COL - 1));
            let (up, down) = (a.r1.saturating_sub(1), (a.r2 + 1).min(MAX_ROW - 1));
            if a.r1 > 0 && filled(up, left, up, right) {
                a.r1 = up;
            }
            if a.r2 + 1 < MAX_ROW && filled(down, left, down, right) {
                a.r2 = down;
            }
            if a.c1 > 0 && filled(a.r1, left, a.r2, left) {
                a.c1 = left;
            }
            if a.c2 + 1 < MAX_COL && filled(a.r1, right, a.r2, right) {
                a.c2 = right;
            }
            if a == before {
                return a;
            }
        }
    }

    // A first row of text above a row that is not all text is taken to be column headings.
    pub fn has_heading(&self, a: Area) -> bool {
        if a.r1 == a.r2 {
            return false;
        }
        let kinds = |row: u32| -> (usize, usize) {
            let values: Vec<Value> = (a.c1..=a.c2).map(|c| self.value_at(a.sheet, row, c)).collect();
            let text = values.iter().filter(|v| matches!(v, Value::Text(_))).count();
            (text, values.iter().filter(|v| !matches!(v, Value::Empty)).count())
        };
        let (first, second) = (kinds(a.r1), kinds(a.r1 + 1));
        first.1 > 0 && first.0 == first.1 && second.0 < second.1
    }

    /// Inspect the same resolved inputs and range listeners used by recalculation.
    /// Do not expand a whole-column input into individual cells.
    pub fn formula_links(&self, sheet: u16, row: u32, col: u32, downstream: bool) -> (Vec<Area>, bool) {
        const LIMIT: usize = 128;
        let Some(sh) = self.sheets.get(sheet as usize) else { return (Vec::new(), false) };
        let mut results = Vec::new();
        let mut seen = BTreeSet::new();
        let mut add = |area: Area| {
            if seen.insert((area.sheet, area.r1, area.c1, area.r2, area.c2)) {
                if results.len() == LIMIT { return false; }
                results.push(area);
            }
            true
        };
        let complete = if downstream {
            let direct = self.cell_deps.get(&cell_key(sheet, row, col))
                .map_or(&[][..], Dependents::ids);
            let bucket = sh.buckets.get(&bucket_key(row, col)).map_or(&[][..], Vec::as_slice);
            let ranges = bucket.iter().chain(&sh.wide).filter_map(|&id| {
                let listener = &sh.listeners[id as usize];
                (listener.formula != NO_FORMULA && listener.area.contains(row, col))
                    .then_some(listener.formula)
            });
            direct.iter().copied().chain(ranges).all(|id| {
                let f = &self.formulas[id as usize];
                !f.live || add(Area { sheet:f.sheet, r1:f.row, c1:f.col, r2:f.row, c2:f.col })
            })
        } else if let Some(Cell::Formula(id)) = self.cell(sheet, row, col) {
            self.formulas[*id as usize].refs.iter().copied().all(add)
        } else { true };
        results.sort_unstable_by_key(|a| (a.sheet, a.r1, a.c1, a.r2, a.c2));
        (results, !complete)
    }

    /// Expand direct links breadth first without expanding empty rows, while
    /// retaining each parent for arrow placement and keyboard navigation.
    pub fn trace_levels(&self, sheet:u16, row:u32, col:u32, downstream:bool, depth:u32)
        -> (Vec<(Area, Area)>, bool)
    {
        let mut queue = std::collections::VecDeque::from([(sheet,row,col,0)]);
        let mut seen = BTreeSet::from([(sheet,row,col)]);
        let mut links = Vec::new();
        let mut more = false;
        let mut scanned = 0;
        while let Some((s,r,c,level)) = queue.pop_front() {
            if level >= depth.min(32) {continue;}
            let parent = Area{sheet:s,r1:r,r2:r,c1:c,c2:c};
            let (direct, truncated) = self.formula_links(s,r,c,downstream);
            more |= truncated;
            for area in direct {
                if links.len() >= 128 {return (links,true);}
                links.push((parent,area));
                if level+1 >= depth.min(32) {continue;}
                let Some(tab) = self.sheets.get(area.sheet as usize) else {continue;};
                for column in area.c1..=area.c2 {
                    let Some(cells) = tab.cols.get(column as usize) else {break;};
                    let (rows,values) = cells.slice(area.r1,area.r2);
                    for (&row,cell) in rows.iter().zip(values) {
                        scanned += 1;
                        if scanned > 100_000 {return (links,true);}
                        if matches!(cell, Cell::Formula(_)) && seen.insert((area.sheet,row,column)) {
                            if seen.len() > 1024 {return (links,true);}
                            queue.push_back((area.sheet,row,column,level+1));
                        }
                    }
                }
            }
        }
        (links,more)
    }

    /// Error-valued inputs can lie inside an aggregate range. Follow only
    /// those members until the first failing operation, then show its inputs.
    /// Limit occupied cells inspected, edges returned and repeated traversal.
    pub fn error_links(&self, sheet:u16, row:u32, col:u32) -> (Vec<(Area, Area)>, bool) {
        if !matches!(self.value_at(sheet,row,col), Value::Err(_)) {return (Vec::new(),false);}
        let mut queue = std::collections::VecDeque::from([(sheet,row,col)]);
        let mut visited = BTreeSet::new();
        let mut links = Vec::new();
        let mut scanned = 0;
        let mut more = false;
        while let Some((s,r,c)) = queue.pop_front() {
            if !visited.insert((s,r,c)) {continue;}
            let from = Area{sheet:s,r1:r,r2:r,c1:c,c2:c};
            let (inputs, capped) = self.formula_links(s,r,c,false);
            more |= capped;
            let mut failures = BTreeSet::new();
            for area in &inputs {
                let Some(tab) = self.sheets.get(area.sheet as usize) else { continue; };
                for col in area.c1..=area.c2 {
                    let Some(column) = tab.cols.get(col as usize) else {break;};
                    let (rows,cells) = column.slice(area.r1,area.r2);
                    for (&row,cell) in rows.iter().zip(cells) {
                        scanned += 1;
                        if scanned > 100_000 {return (links,true);}
                        if matches!(self.cell_value(cell),Value::Err(_)) {
                            failures.insert((area.sheet,row,col));
                            if failures.len()>128 {break;}
                        }
                    }
                    if failures.len()>128 {break;}
                }
                if failures.len()>128 {break;}
            }
            if failures.is_empty() {
                for input in inputs {
                    if links.len()>=128 {return (links,true);}
                    links.push((from,input));
                }
            } else {
                for (sheet,r,c) in failures {
                    if links.len()>=128 {return (links,true);}
                    links.push((from,Area{sheet,r1:r,r2:r,c1:c,c2:c}));
                    queue.push_back((sheet,r,c));
                }
            }
        }
        (links,more)
    }

    // Dirty-state handling: marks every formula that depends on a changed cell.
    fn propagate(&mut self) {
        let Workbook { sheets, formulas, cell_deps, pending, dirty, .. } = self;
        while let Some((s, r, c)) = pending.pop() {
            let mut mark = |f: u32| {
                let fc = &mut formulas[f as usize];
                if fc.live && fc.state == CLEAN {
                    fc.state = DIRTY;
                    dirty.push(f);
                    pending.push((fc.sheet, fc.row, fc.col));
                }
            };
            if let Some(list) = cell_deps.get(&cell_key(s, r, c)) {
                for &f in list.ids() {
                    mark(f);
                }
            }
            let sh = &sheets[s as usize];
            let ids = sh.buckets.get(&bucket_key(r, c)).map(|v| v.as_slice()).unwrap_or(&[]);
            for &id in ids.iter().chain(sh.wide.iter()) {
                let l = &sh.listeners[id as usize];
                if l.formula != NO_FORMULA && l.area.contains(r, c) {
                    mark(l.formula);
                }
            }
        }
    }

    // Resolve computed addresses after their arguments have recalculated. Register the
    // selected ranges so edits to those cells also invalidate the referring formula.
    fn update_dynamic_refs(&mut self, f: u32) -> bool {
        let fc = &self.formulas[f as usize];
        let mut refs = Vec::new();
        if !Self::collect_computed_ranges(&fc.expr, &self.formula_context(fc), &mut refs) {
            return false;
        }
        self.collect_refs(&fc.expr, fc.sheet, &mut refs);
        self.register_dynamic_refs(f, refs)
    }

    fn collect_computed_ranges(expr: &Expr, ctx: &Ctx<'_>, refs: &mut Vec<Area>) -> bool {
        let mut dynamic = false;
        expr.walk(&mut |part| {
            if matches!(part, Expr::Func(formula::F::Indirect | formula::F::Offset, _)) {
                dynamic = true;
                if let crate::eval::Arg::R(area) = ctx.eval(part) {
                    refs.push(area);
                }
            }
        });
        dynamic
    }

    fn register_dynamic_refs(&mut self, f: u32, refs: Vec<Area>) -> bool {
        if self.formulas[f as usize].refs.as_ref() == refs {
            return false;
        }
        self.unregister(f);
        self.formulas[f as usize].refs = refs.into_boxed_slice();
        self.register(f);
        true
    }

    fn literal_address_operand(expr: &Expr) -> bool {
        match expr {
            Expr::Missing | Expr::Num(_) | Expr::Str(_) => true,
            Expr::Func(formula::F::True | formula::F::False, args) => args.is_empty(),
            Expr::Paren(inner) | Expr::Neg(inner) | Expr::Plus(inner) => Self::literal_address_operand(inner),
            _ => false,
        }
    }

    fn is_static_selector_expression(expr: &Expr) -> bool {
        let mut stable = true;
        expr.walk(&mut |part| {
            stable &= match part {
                Expr::Func(formula::F::Indirect, args) => args.iter().all(Self::literal_address_operand),
                Expr::Func(formula::F::Offset, args) => match args.split_first() {
                    Some((Expr::Ref(_) | Expr::Range(..) | Expr::Name(_), offsets)) => offsets.iter().all(Self::literal_address_operand),
                    _ => false,
                },
                Expr::Func(formula::F::Rand | formula::F::Today | formula::F::Now, _) | Expr::Unknown(..) | Expr::Unsupported(_) => false,
                _ => true,
            };
        });
        stable
    }

    fn prepare_iteration_references(&mut self, dirty: &[u32], settings: IterationSettings) -> Result<usize, usize> {
        let mut computed = Vec::new();
        let mut selector_ranges = Vec::new();
        for &id in dirty {
            let cell = &self.formulas[id as usize];
            let mut dynamic = false;
            let mut stable = true;
            cell.expr.walk(&mut |expr| {
                let args = match expr {
                    Expr::Func(formula::F::Indirect, args) => &args[..],
                    Expr::Func(formula::F::Offset, args) => {
                        if !matches!(args.first(), Some(Expr::Ref(_) | Expr::Range(..) | Expr::Name(_))) {
                            stable = false;
                            return;
                        }
                        &args[1..]
                    }
                    _ => return,
                };
                dynamic = true;
                for arg in args {
                    stable &= Self::is_static_selector_expression(arg);
                    if stable {
                        Self::collect_computed_ranges(arg, &self.formula_context(cell), &mut selector_ranges);
                        self.collect_refs(arg, cell.sheet, &mut selector_ranges);
                    }
                }
            });
            if !stable {
                return Err(0);
            }
            if dynamic {
                computed.push(id);
            }
        }
        // Resolve the fixed references used by selectors before calculating their inputs.
        let mut unchecked: Vec<_> = self.formula_precedents(&selector_ranges).collect();
        let mut seen = FxMap::default();
        let mut dirty_selectors = Vec::new();
        let mut changing_selectors = Vec::new();
        let mut fixed_refs = Vec::new();
        while let Some(id) = unchecked.pop() {
            if seen.insert(id, ()).is_some() { continue; }
            let formula = &self.formulas[id as usize];
            if formula.src.is_some() {
                return Err(0);
            }
            if !Self::is_static_selector_expression(&formula.expr) {
                if formula.expr.has_unsupported() || formula.expr.is_volatile() {
                    return Err(0);
                }
                if formula.state != CLEAN {
                    changing_selectors.push(id);
                }
                continue;
            }
            if formula.state != CLEAN {
                dirty_selectors.push(id);
            }
            let mut refs = Vec::new();
            if Self::collect_computed_ranges(&formula.expr, &self.formula_context(formula), &mut refs) {
                self.collect_refs(&formula.expr, formula.sheet, &mut refs);
                unchecked.extend(self.formula_precedents(&refs));
                fixed_refs.push((id, refs));
            } else {
                unchecked.extend(self.formula_precedents(&formula.refs));
            }
        }
        for (id, refs) in fixed_refs {
            self.register_dynamic_refs(id, refs);
        }
        // Resolve acyclic selectors that read from a computed address using the normal dependency walk.
        // A selector involved in a cycle needs different reference handling, so retain the ordinary fallback.
        let changing = self.recalc_ordered(&changing_selectors, true)?;
        let recalculated = if dirty_selectors.is_empty() { 0 }
            else { self.recalc_iterative_static(&dirty_selectors, settings).0 };
        for id in computed {
            self.update_dynamic_refs(id);
        }
        Ok(changing + recalculated)
    }

    fn formula_precedents<'a>(&'a self, ranges: &'a [Area]) -> impl Iterator<Item = u32> + 'a {
        ranges.iter().flat_map(move |a| {
            let sh = &self.sheets[a.sheet as usize];
            let end = sh.cols.len().min(a.c2 as usize + 1);
            sh.cols[(a.c1 as usize).min(end)..end].iter()
                .flat_map(move |column| column.slice(a.r1, a.r2).1)
                .filter_map(|cell| match cell { Cell::Formula(id) => Some(*id), _ => None })
        })
    }

    fn pending_precedents(&self, f: u32) -> Vec<u32> {
        self.formula_precedents(&self.formulas[f as usize].refs)
            .filter(|&id| self.formulas[id as usize].state != CLEAN).collect()
    }

    fn indirect_uses_circular_selector(&self, id: u32, contains: impl Fn(u32) -> bool) -> bool {
        let formula = &self.formulas[id as usize];
        let mut circular_selector = false;
        formula.expr.walk(&mut |part| {
            if circular_selector { return; }
            if let Expr::Func(formula::F::Indirect, args) = part {
                if let Some(selector) = args.first() {
                    let mut references = Vec::new();
                    self.collect_refs(selector, formula.sheet, &mut references);
                    circular_selector = self.formula_precedents(&references)
                        .any(|precedent| precedent != id && contains(precedent));
                }
            }
        });
        circular_selector
    }

    // Interprets every dirty formula after the formulas it depends on.
    // Formulas on a reference cycle end with the circular-reference error.
    pub fn recalc(&mut self) -> usize {
        self.recalculate(true)
    }

    fn recalculate(&mut self, refresh_volatile: bool) -> usize {
        for &id in self.volatile.iter().filter(|_| refresh_volatile) {
            let formula = &mut self.formulas[id as usize];
            if formula.state == CLEAN {
                formula.state = DIRTY;
                self.dirty.push(id);
                self.pending.push((formula.sheet, formula.row, formula.col));
            }
        }
        self.propagate();
        let list = std::mem::take(&mut self.dirty);
        let prepared = if let Some(settings) = self.iteration {
            match self.prepare_iteration_references(&list, settings) {
                Ok(prepared) => return prepared + self.recalc_iterative_static(&list, settings).0,
                Err(prepared) => {
                    if let Some(calculated) = self.recalc_iterative_changing_addresses(&list, settings) {
                        return prepared + calculated;
                    }
                    prepared
                }
            }
        } else { 0 };
        prepared + self.recalc_ordered(&list, false).unwrap_or_else(|finished| finished)
    }

    fn recalc_ordered(&mut self, list: &[u32], stop_at_cycle: bool) -> Result<usize, usize> {
        let mut matrix_results = MatrixResults::default();
        let mut count = 0;
        let mut stack: Vec<(u32, Vec<u32>, usize)> = Vec::new();
        for &start in list {
            if self.formulas[start as usize].state != DIRTY || !self.formulas[start as usize].live {
                continue;
            }
            self.formulas[start as usize].state = ON_STACK;
            stack.push((start, self.pending_precedents(start), 0));
            while let Some(top) = stack.last_mut() {
                if top.2 < top.1.len() {
                    let g = top.1[top.2];
                    top.2 += 1;
                    match self.formulas[g as usize].state {
                        DIRTY => {
                            self.formulas[g as usize].state = ON_STACK;
                            let pre = self.pending_precedents(g);
                            stack.push((g, pre, 0));
                        }
                        ON_STACK => {
                            if stop_at_cycle {
                                for (id, _, _) in stack {
                                    self.formulas[id as usize].state = DIRTY;
                                }
                                return Err(count);
                            }
                            let start = stack.iter().rposition(|frame| frame.0 == g)
                                .expect("an on-stack formula belongs to the current dependency walk");
                            let cycle = &stack[start..];
                            // Iterative Calc reports an invalid argument when INDIRECT gets
                            // its address from another formula in the same unresolved cycle.
                            let error = if self.iteration.is_some() && cycle.iter().any(|frame| {
                                self.indirect_uses_circular_selector(frame.0,
                                    |precedent| cycle.iter().any(|member| member.0 == precedent))
                            }) { err::ILLEGAL_ARGUMENT } else { err::CIRCULAR };
                            for (id, _, _) in cycle {
                                let cell = &mut self.formulas[*id as usize];
                                if !cell.circular || error == err::ILLEGAL_ARGUMENT {
                                    cell.value = Value::Err(error);
                                }
                                cell.circular = true;
                            }
                        }
                        _ => {}
                    }
                } else {
                    let f = top.0;
                    if !self.formulas[f as usize].circular && self.update_dynamic_refs(f) {
                        top.1 = self.pending_precedents(f);
                        top.2 = 0;
                        continue;
                    }
                    stack.pop();
                    let v = if self.formulas[f as usize].circular {
                        self.formulas[f as usize].value.clone()
                    } else {
                        self.interpret(f, &mut matrix_results)
                    };
                    let fc = &mut self.formulas[f as usize];
                    fc.value = v;
                    fc.state = CLEAN;
                    fc.circular = false;
                    fc.touched |= self.tracking;
                    count += 1;
                }
            }
        }
        Ok(count)
    }

    fn recalc_iterative_changing_addresses(&mut self, dirty: &[u32], settings: IterationSettings) -> Option<usize> {
        let mut computed = Vec::new();
        for &id in dirty {
            let formula = &self.formulas[id as usize];
            if !formula.live { continue; }
            if formula.src.is_some() || formula.expr.has_unsupported() || formula.expr.is_volatile() {
                return None;
            }
            let origin = Area { sheet: formula.sheet, r1: formula.row, c1: formula.col, r2: formula.row, c2: formula.col };
            let mut has_address = false;
            let mut indirect_inputs = Vec::new();
            formula.expr.walk(&mut |part| match part {
                Expr::Func(formula::F::Offset, _) => has_address = true,
                Expr::Func(formula::F::Indirect, args) => {
                    has_address = true;
                    for arg in args {
                        self.collect_refs(arg, formula.sheet, &mut indirect_inputs);
                    }
                }
                _ => {}
            });
            // The iterative walk can re-evaluate an inline selector after its own
            // cell changes. A separately stored selector takes the ordered fallback.
            if indirect_inputs.iter().any(|input| *input != origin) { return None; }
            if has_address { computed.push(id); }
        }
        if computed.is_empty() { return None; }
        for &id in &computed { self.update_dynamic_refs(id); }

        let mut pending = dirty.to_vec();
        let mut steps = settings.steps;
        let mut recalculated = 0;
        loop {
            let (count, used) = self.recalc_iterative_static(&pending, IterationSettings { steps, ..settings });
            recalculated += count;
            if steps == 0 { break; }
            steps = steps.saturating_sub(used.max(1));
            // A newly selected cell may join or leave a cycle. Rebuild only the affected dependencies.
            for &id in &computed {
                if self.update_dynamic_refs(id) {
                    let cell = &mut self.formulas[id as usize];
                    cell.state = DIRTY;
                    self.dirty.push(id);
                    self.pending.push((cell.sheet, cell.row, cell.col));
                }
            }
            if self.dirty.is_empty() { break; }
            self.propagate();
            pending = std::mem::take(&mut self.dirty);
        }
        Some(recalculated)
    }

    // Tarjan's walk visits dependencies first and evaluates each strongly connected
    // component on exit. Use an explicit stack so long workbook chains are safe.
    fn recalc_iterative_static(&mut self, dirty: &[u32], settings: IterationSettings) -> (usize, u32) {
        const UNSEEN: usize = usize::MAX;
        struct Frame {
            id: u32,
            precedents: Vec<u32>,
            next: usize,
        }
        struct Walk {
            sequence: usize,
            order: Vec<usize>,
            low: Vec<usize>,
            on_stack: Vec<bool>,
            active: Vec<u32>,
            frames: Vec<Frame>,
        }
        impl Walk {
            fn enter(&mut self, id: u32, precedents: Vec<u32>) {
                let cell = id as usize;
                self.order[cell] = self.sequence;
                self.low[cell] = self.sequence;
                self.sequence += 1;
                self.on_stack[cell] = true;
                self.active.push(id);
                self.frames.push(Frame { id, precedents, next: 0 });
            }
        }
        let count = self.formulas.len();
        let mut walk = Walk {
            sequence: 0, order: vec![UNSEEN; count], low: vec![0; count],
            on_stack: vec![false; count], active: Vec::new(), frames: Vec::new(),
        };
        let mut recalculated = 0;
        let mut steps = 0;
        let mut matrices = MatrixResults::default();
        for &id in dirty {
            let index = id as usize;
            if walk.order[index] != UNSEEN || !self.formulas[index].live || self.formulas[index].state != DIRTY {
                continue;
            }
            walk.enter(id, self.pending_precedents(id));
            while let Some(frame) = walk.frames.last_mut() {
                let index = frame.id as usize;
                if let Some(&target) = frame.precedents.get(frame.next) {
                    frame.next += 1;
                    let dependency = target as usize;
                    if walk.order[dependency] == UNSEEN {
                        walk.enter(target, self.pending_precedents(target));
                    } else if walk.on_stack[dependency] {
                        walk.low[index] = walk.low[index].min(walk.order[dependency]);
                    }
                    continue;
                }
                let frame = walk.frames.pop().unwrap();
                if walk.low[index] == walk.order[index] {
                    let mut group = Vec::new();
                    loop {
                        let member = walk.active.pop().unwrap();
                        walk.on_stack[member as usize] = false;
                        group.push(member);
                        if member == frame.id {
                            break;
                        }
                    }
                    if group.len() > 1 || frame.precedents.contains(&frame.id) {
                        steps = steps.max(self.calculate_cycle(&mut group, settings));
                    } else {
                        let result = self.interpret(frame.id, &mut matrices);
                        self.formulas[index].value = result;
                    }
                    for member in &group {
                        let formula = &mut self.formulas[*member as usize];
                        formula.state = CLEAN;
                        formula.touched |= self.tracking;
                    }
                    recalculated += group.len();
                }
                if let Some(parent) = walk.frames.last() {
                    let parent = parent.id as usize;
                    walk.low[parent] = walk.low[parent].min(walk.low[index]);
                }
            }
        }
        (recalculated, steps)
    }

    fn calculate_cycle(&mut self, group: &mut [u32], settings: IterationSettings) -> u32 {
        if group.iter().any(|&id| {
            let f = &self.formulas[id as usize];
            self.evaluated_array_at(f.sheet, f.row, f.col).is_some()
        }) {
            for &id in group.iter() {
                self.formulas[id as usize].value = Value::Err(err::CIRCULAR);
            }
            return 0;
        }
        group.sort_unstable_by_key(|&id| {
            let f = &self.formulas[id as usize];
            (f.sheet, f.row, f.col)
        });
        for &id in group.iter() {
            let f = &mut self.formulas[id as usize];
            if !matches!(f.value, Value::Num(_) | Value::Bool(_)) {
                f.value = match &f.cached {
                    Some(value @ (Value::Num(_) | Value::Bool(_))) => value.clone(),
                    _ => Value::Num(0.0),
                };
            }
        }
        let mut matrices = MatrixResults::default();
        for step in 1..=settings.steps {
            let mut stable = true;
            for &id in group.iter() {
                let next = self.interpret(id, &mut matrices);
                let f = &mut self.formulas[id as usize];
                stable &= match (&f.value, &next) {
                    (Value::Num(a), Value::Num(b)) => (a - b).abs() <= settings.tolerance,
                    (a, b) => a == b && !matches!(a, Value::Err(_)),
                };
                f.value = next;
            }
            if stable {
                return step;
            }
        }
        for &id in group.iter() {
            self.formulas[id as usize].value = Value::Err(err::NO_CONVERGENCE);
        }
        settings.steps
    }

    fn interpret(&self, f: u32, matrices: &mut MatrixResults) -> Value {
        let fc = &self.formulas[f as usize];
        if fc.fixed_error != 0 {
            return Value::Err(fc.fixed_error);
        }
        let context = self.formula_context(fc);
        if let Some(area) = self.evaluated_array_at(fc.sheet, fc.row, fc.col) {
            if let Expr::Func(formula::F::Index, args) = &fc.expr {
                let anchor = cell_key(area.sheet, area.r1, area.c1);
                // All members register the anchor's precedents and share one calculation
                // once those precedents are clean. Drop it at the end of the pass.
                let matrix = matrices.entry(anchor).or_insert_with(|| context.native_matrix(&args[0]));
                let result = match matrix {
                    Ok(rows) => rows.get((fc.row - area.r1) as usize)
                        .and_then(|row| row.get((fc.col - area.c1) as usize))
                        .cloned().unwrap_or(Value::Err(err::ILLEGAL_ARGUMENT)),
                    Err(code) => Value::Err(*code),
                };
                return match result {
                    Value::Bool(value) if fc.fmt != Fmt::Bool => Value::Num(u8::from(value) as f64),
                    other => other,
                };
            }
        }
        context.final_value(&fc.expr)
    }

    // An undefined name fails the whole formula, except as an operand of the range operator.
    fn has_undefined_name(&self, e: &Expr) -> bool {
        match e {
            Expr::Name(n) => self.named(n).is_none(),
            Expr::Neg(x) | Expr::Plus(x) | Expr::Percent(x) | Expr::Paren(x) => self.has_undefined_name(x),
            Expr::Bin(_, a, b) => self.has_undefined_name(a) || self.has_undefined_name(b),
            Expr::Func(_, args) | Expr::Unknown(_, args) => args.iter().any(|a| self.has_undefined_name(a)),
            _ => false,
        }
    }

    fn recalc_subtotals(&mut self) -> usize {
        for (i, fc) in self.formulas.iter_mut().enumerate() {
            if !fc.live || fc.state != CLEAN {
                continue;
            }
            let mut subtotal = false;
            fc.expr.walk(&mut |expr| subtotal |= matches!(expr, Expr::Func(formula::F::Subtotal, _)));
            if subtotal {
                fc.state = DIRTY;
                self.dirty.push(i as u32);
                self.pending.push((fc.sheet, fc.row, fc.col));
            }
        }
        self.recalc()
    }

    pub fn recalc_all(&mut self) -> usize {
        for (i, fc) in self.formulas.iter_mut().enumerate() {
            if fc.live && fc.state == CLEAN {
                fc.state = DIRTY;
                self.dirty.push(i as u32);
            }
        }
        self.recalc()
    }

    pub fn formula_count(&self) -> usize {
        self.formulas.len() - self.free.len()
    }

    pub fn live_formulas(&self) -> impl Iterator<Item = &FCell> {
        self.formulas.iter().filter(|f| f.live)
    }

    pub fn is_live(&self, f: usize) -> bool {
        self.formulas.get(f).map_or(false, |fc| fc.live)
    }

    // Flags every formula for which `seed` holds, plus everything that depends on one.
    pub fn closure_of(&mut self, seed: &dyn Fn(&FCell) -> bool) -> Vec<bool> {
        let mut flags = vec![false; self.formulas.len()];
        for (i, f) in self.formulas.iter().enumerate() {
            if f.live && seed(f) {
                flags[i] = true;
                self.pending.push((f.sheet, f.row, f.col));
            }
        }
        self.propagate();
        for f in std::mem::take(&mut self.dirty) {
            flags[f as usize] = true;
            self.formulas[f as usize].state = CLEAN;
        }
        flags
    }

    pub fn cell_count(&self) -> usize {
        self.sheets.iter().map(|s| s.cols.iter().map(|c| c.rows.len()).sum::<usize>()).sum()
    }
}

#[cfg(test)]
mod list_search_tests {
    use super::{Area, Workbook};

    #[test]
    fn search_filters_before_limiting_and_keeps_editable_types() {
        let mut book = Workbook::new();
        for row in 0..501 {
            book.set_input(0, row, 0, &format!("Order {row}")).unwrap();
        }
        for (i, entry) in ["Umeå", "UMEÅ", "'=1+1", "0", "'0"].iter().enumerate() {
            book.set_input(0, 501 + i as u32, 0, entry).unwrap();
        }
        let source = Area { sheet: 0, r1: 0, c1: 0, r2: 505, c2: 0 };
        let choices = |term, n| book.range_list_choices(0, source, term, n).unwrap();
        assert_eq!(choices("", 500).len(), 500);
        assert_eq!(choices("Å", 500), [("Umeå".into(), "Umeå".into())]);
        assert_eq!(choices("1+1", 1)[0].0, "'=1+1");
        let all = choices("", 10001);
        assert_eq!(all.len(), 505);
        assert_eq!(all[503].0, "0");
        assert_eq!(all[504].0, "'0");
        assert!(choices("missing", 1).is_empty());
    }
}
