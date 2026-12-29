use std::rc::Rc;

pub mod err {
    pub const ILLEGAL_CHAR: u16 = 501;
    pub const ILLEGAL_ARGUMENT: u16 = 502;
    pub const ILLEGAL_FP: u16 = 503;
    pub const ILLEGAL_PARAMETER: u16 = 504;
    pub const PAIR: u16 = 507;
    pub const PAIR_EXPECTED: u16 = 508;
    pub const OPERATOR_EXPECTED: u16 = 509;
    pub const VARIABLE_EXPECTED: u16 = 510;
    pub const PARAMETER_EXPECTED: u16 = 511;
    pub const CODE_OVERFLOW: u16 = 512;
    pub const STRING_OVERFLOW: u16 = 513;
    pub const NO_VALUE: u16 = 519;
    pub const NO_CODE: u16 = 521;
    pub const CIRCULAR: u16 = 522;
    pub const NO_CONVERGENCE: u16 = 523;
    pub const NO_REF: u16 = 524;
    pub const NO_NAME: u16 = 525;
    pub const DIV_ZERO: u16 = 532;
    pub const NA: u16 = 0x7fff;
}

#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Empty,
    Num(f64),
    Bool(bool),
    Text(Rc<str>),
    Err(u16),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fmt {
    General,
    Bool,
    Date,
    DateTime,
    Time,
    Percent,
    Currency,
}

pub const NULL_DATE_1899: i64 = -25569;

pub fn err_string(code: u16) -> String {
    match code {
        err::NA => "#N/A".into(),
        err::NO_REF => "#REF!".into(),
        err::NO_NAME => "#NAME?".into(),
        err::NO_VALUE => "#VALUE!".into(),
        err::DIV_ZERO => "#DIV/0!".into(),
        err::ILLEGAL_FP => "#NUM!".into(),
        err::NO_CODE => "#NULL!".into(),
        c => format!("Err:{}", c),
    }
}

pub fn err_from_string(s: &str) -> Option<u16> {
    let t = s.trim();
    match t.to_ascii_uppercase().as_str() {
        "#N/A" => Some(err::NA),
        "#REF!" => Some(err::NO_REF),
        "#NAME?" => Some(err::NO_NAME),
        "#VALUE!" => Some(err::NO_VALUE),
        "#DIV/0!" => Some(err::DIV_ZERO),
        "#NUM!" => Some(err::ILLEGAL_FP),
        "#NULL!" => Some(err::NO_CODE),
        u => u.strip_prefix("ERR:").and_then(|n| n.parse::<u16>().ok()),
    }
}

fn trim_zeros(s: &str) -> String {
    if s.contains('.') {
        s.trim_end_matches('0').trim_end_matches('.').to_string()
    } else {
        s.to_string()
    }
}

pub fn fmt_general(v: f64) -> String {
    if v == 0.0 && v.is_sign_negative() {
        return "-0".to_string();
    }
    fmt_digits(v, 10, 1e-9)
}

// Number as text inside formulas: up to 15 significant digits.
pub fn fmt_precise(v: f64) -> String {
    fmt_digits(v, 15, 1e-4)
}

fn fmt_digits(v: f64, max_decimals: i32, smallest_fixed: f64) -> String {
    if !v.is_finite() {
        return err_string(err::ILLEGAL_FP);
    }
    if v == 0.0 {
        return "0".to_string();
    }
    let a = v.abs();
    if a >= 1e15 || a < smallest_fixed {
        let s = format!("{:.14E}", v);
        let (m, e) = s.split_once('E').unwrap_or((&s, "0"));
        let e: i32 = e.parse().unwrap_or(0);
        return format!("{}E{}{:03}", trim_zeros(m), if e < 0 { '-' } else { '+' }, e.abs());
    }
    let mag = a.log10().floor() as i32;
    let dec = (14 - mag).clamp(0, max_decimals) as usize;
    let s = trim_zeros(&format!("{:.*}", dec, v));
    if s == "-0" {
        "0".to_string()
    } else {
        s
    }
}

pub fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = (if y >= 0 { y } else { y - 399 }) / 400;
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}

pub fn civil_from_days(z: i64) -> (i64, i64, i64) {
    let z = z + 719468;
    let era = (if z >= 0 { z } else { z - 146096 }) / 146097;
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (if m <= 2 { y + 1 } else { y }, m, d)
}

pub fn days_in_month(y: i64, m: i64) -> i64 {
    match m {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        _ => {
            if (y % 4 == 0 && y % 100 != 0) || y % 400 == 0 {
                29
            } else {
                28
            }
        }
    }
}

// Serial day number -> (year, month, day), or None when outside years 1..=9999.
pub fn serial_to_ymd(serial: f64, null_date: i64) -> Option<(i64, i64, i64)> {
    if !serial.is_finite() || serial.abs() > 4.0e6 {
        return None;
    }
    let (y, m, d) = civil_from_days(serial.floor() as i64 + null_date);
    if (1..=9999).contains(&y) {
        Some((y, m, d))
    } else {
        None
    }
}

// Seconds within the day, rounded, with the day carry.
pub fn serial_to_dhms(serial: f64) -> (i64, i64, i64, i64) {
    let total = (serial * 86400.0).round() as i64;
    let day = total.div_euclid(86400);
    let s = total.rem_euclid(86400);
    (day, s / 3600, (s / 60) % 60, s % 60)
}

pub fn fmt_date(serial: f64, null_date: i64) -> String {
    match serial_to_ymd(serial, null_date) {
        Some((y, m, d)) => format!("{:04}-{:02}-{:02}", y, m, d),
        None => fmt_general(serial),
    }
}

pub fn fmt_datetime(serial: f64, null_date: i64, sep: char) -> String {
    if !serial.is_finite() || serial.abs() > 4.0e6 {
        return fmt_general(serial);
    }
    let (day, h, mi, s) = serial_to_dhms(serial);
    let (y, m, d) = civil_from_days(day + null_date);
    if !(1..=9999).contains(&y) {
        return fmt_general(serial);
    }
    format!("{:04}-{:02}-{:02}{}{:02}:{:02}:{:02}", y, m, d, sep, h, mi, s)
}

pub fn fmt_time(serial: f64) -> String {
    if !serial.is_finite() || serial.abs() > 1.0e9 {
        return fmt_general(serial);
    }
    let total = (serial.abs() * 86400.0).round() as i64;
    format!(
        "{}{:02}:{:02}:{:02}",
        if serial < 0.0 && total != 0 { "-" } else { "" },
        total / 3600,
        (total / 60) % 60,
        total % 60
    )
}

pub fn format_num(n: f64, fmt: Fmt, null_date: i64) -> String {
    match fmt {
        Fmt::General => fmt_general(n),
        Fmt::Bool => (if n != 0.0 { "TRUE" } else { "FALSE" }).to_string(),
        Fmt::Date => fmt_date(n, null_date),
        Fmt::DateTime => fmt_datetime(n, null_date, ' '),
        Fmt::Time => fmt_time(n),
        Fmt::Percent => {
            if n.is_finite() {
                let number = format!("{:.2}", n * 100.0);
                if number == "-0.00" { "0.00%".to_string() } else { format!("{number}%") }
            } else {
                fmt_general(n)
            }
        }
        Fmt::Currency => {
            if n.is_finite() {
                format!("{:.2}", n)
            } else {
                fmt_general(n)
            }
        }
    }
}

pub fn format_value(v: &Value, fmt: Fmt, null_date: i64) -> String {
    match v {
        Value::Empty => String::new(),
        Value::Num(n) => format_num(*n, fmt, null_date),
        Value::Bool(b) => (if *b { "TRUE" } else { "FALSE" }).to_string(),
        Value::Text(s) => s.to_string(),
        Value::Err(e) => err_string(*e),
    }
}

// Plain decimal number: sign, digits, optional fraction and exponent.
// `grouping` also accepts thousands separators in strict groups of three.
pub fn parse_plain(s: &str, grouping: bool) -> Option<f64> {
    let b = s.as_bytes();
    let mut i = 0;
    let mut clean = String::with_capacity(b.len());
    if i < b.len() && (b[i] == b'+' || b[i] == b'-') {
        if b[i] == b'-' {
            clean.push('-');
        }
        i += 1;
    }
    let int_start = i;
    let mut group_len = 0usize;
    let mut groups = 0usize;
    let mut first_group = 0usize;
    while i < b.len() && (b[i].is_ascii_digit() || (grouping && b[i] == b',')) {
        if b[i] == b',' {
            if group_len == 0 || (groups > 0 && group_len != 3) {
                return None;
            }
            if groups == 0 {
                first_group = group_len;
            }
            groups += 1;
            group_len = 0;
        } else {
            clean.push(b[i] as char);
            group_len += 1;
        }
        i += 1;
    }
    if groups > 0 && (group_len != 3 || first_group > 3) {
        return None;
    }
    let int_digits = i - int_start - groups;
    let mut frac_digits = 0;
    if i < b.len() && b[i] == b'.' {
        clean.push('.');
        i += 1;
        while i < b.len() && b[i].is_ascii_digit() {
            clean.push(b[i] as char);
            frac_digits += 1;
            i += 1;
        }
    }
    if int_digits + frac_digits == 0 {
        return None;
    }
    if i < b.len() && (b[i] == b'e' || b[i] == b'E') {
        let mut j = i + 1;
        let mut exp = String::from("e");
        if j < b.len() && (b[j] == b'+' || b[j] == b'-') {
            exp.push(b[j] as char);
            j += 1;
        }
        let digits_start = j;
        while j < b.len() && b[j].is_ascii_digit() {
            exp.push(b[j] as char);
            j += 1;
        }
        if j == digits_start {
            return None;
        }
        clean.push_str(&exp);
        i = j;
    }
    if i != b.len() {
        return None;
    }
    clean.parse::<f64>().ok().filter(|v| v.is_finite())
}

fn digits(s: &str, min: usize, max: usize) -> Option<i64> {
    if s.len() < min || s.len() > max || !s.bytes().all(|c| c.is_ascii_digit()) {
        return None;
    }
    s.parse().ok()
}

// H:MM or H:MM:SS(.fff) -> fraction of a day.
pub fn parse_time(s: &str) -> Option<f64> {
    let mut parts = s.split(':');
    let h = digits(parts.next()?, 1, 6)?;
    let m = digits(parts.next()?, 1, 2)?;
    let sec = match parts.next() {
        Some(p) => {
            let v = parse_plain(p, false)?;
            if p.starts_with(['+', '-']) || p.contains(['e', 'E']) {
                return None;
            }
            v
        }
        None => 0.0,
    };
    if parts.next().is_some() || m > 59 || sec >= 60.0 {
        return None;
    }
    Some((h as f64 * 3600.0 + m as f64 * 60.0 + sec) / 86400.0)
}

// YYYY-MM-DD, optionally followed by 'T' or a space and a time.
pub fn parse_iso_date(s: &str, null_date: i64) -> Option<(f64, Fmt)> {
    if s.len() < 10 || !s.is_char_boundary(10) {
        return None;
    }
    let (date, rest) = s.split_at(10);
    let mut p = date.split('-');
    let y = digits(p.next()?, 4, 4)?;
    let m = digits(p.next()?, 2, 2)?;
    let d = digits(p.next()?, 2, 2)?;
    if p.next().is_some() || !(1..=12).contains(&m) || d < 1 || d > days_in_month(y, m) || y < 1 {
        return None;
    }
    let day = (days_from_civil(y, m, d) - null_date) as f64;
    if rest.is_empty() {
        return Some((day, Fmt::Date));
    }
    let t = rest.strip_prefix('T').or_else(|| rest.strip_prefix(' '))?;
    let frac = parse_time(t)?;
    if frac >= 1.0 {
        return None;
    }
    Some((day + frac, Fmt::DateTime))
}

// Number recognition for typed input.
pub fn recognise(s: &str, null_date: i64) -> Option<(f64, Fmt)> {
    let t = s.trim();
    if t.is_empty() {
        return None;
    }
    if t.eq_ignore_ascii_case("true") {
        return Some((1.0, Fmt::Bool));
    }
    if t.eq_ignore_ascii_case("false") {
        return Some((0.0, Fmt::Bool));
    }
    if let Some(p) = t.strip_suffix('%') {
        return parse_plain(p.trim_end(), true).map(|v| (v / 100.0, Fmt::Percent));
    }
    if let Some(v) = parse_plain(t, true) {
        return Some((v, Fmt::General));
    }
    if let Some(r) = parse_iso_date(t, null_date) {
        return Some(r);
    }
    parse_time(t).map(|v| (v, Fmt::Time))
}

// TEXT uses the workbook date origin, as do typed dates and formula results.
pub fn format_pattern(value: f64, pattern: &str, null_date: i64) -> Result<String, u16> {
    let section = pattern.split(';').nth(if value < 0.0 { 1 } else { 0 });
    let pattern = section.unwrap_or_else(|| pattern.split(';').next().unwrap_or(""));
    if pattern.is_empty() {
        return Ok(String::new());
    }
    if pattern.eq_ignore_ascii_case("general") {
        return Ok(fmt_general(value));
    }
    let lower = pattern.to_ascii_lowercase();
    if lower.contains(['y', 'd', 'h', 's']) || matches!(lower.as_str(), "aaa" | "aaaa" | "mmm" | "mmmm") {
        let (year, month, day) = serial_to_ymd(value, null_date).ok_or(err::ILLEGAL_ARGUMENT)?;
        let (_, hour, minute, second) = serial_to_dhms(value);
        let weekday = (value.floor() as i64 + null_date + 4).rem_euclid(7) as usize;
        let day_name = ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"][weekday];
        let month_name = ["January", "February", "March", "April", "May", "June", "July", "August",
            "September", "October", "November", "December"][month as usize - 1];
        let mut output = String::new();
        let mut chars = lower.chars().peekable();
        let mut clock = false;
        while let Some(ch) = chars.next() {
            if !ch.is_ascii_alphabetic() {
                output.push(ch);
                continue;
            }
            let mut len = 1;
            while chars.peek() == Some(&ch) {
                chars.next();
                len += 1;
            }
            let piece = match (ch, len) {
                ('d' | 'a', 3) => day_name[..3].to_string(),
                ('d' | 'a', 4) => day_name.to_string(),
                ('y', 4) => format!("{year:04}"),
                ('y', 2) => format!("{:02}", year % 100),
                ('m', 3) => month_name[..3].to_string(),
                ('m', 4) => month_name.to_string(),
                ('d', 1 | 2) => format!("{day:0len$}"),
                ('m', 1 | 2) if clock => format!("{minute:0len$}"),
                ('m', 1 | 2) => format!("{month:0len$}"),
                ('h', 1 | 2) => {
                    clock = true;
                    format!("{hour:0len$}")
                }
                ('s', 1 | 2) => format!("{second:0len$}"),
                _ => return Err(err::ILLEGAL_ARGUMENT),
            };
            output.push_str(&piece);
        }
        return Ok(output);
    }
    let first = pattern.find(['0', '#']).ok_or(err::ILLEGAL_ARGUMENT)?;
    let end = pattern.rfind(['0', '#']).unwrap() + 1;
    let mask = &pattern[first..end];
    let (whole, decimals) = mask.split_once('.').unwrap_or((mask, ""));
    if !whole.chars().all(|c| matches!(c, '#' | '0' | ',')) || !decimals.chars().all(|c| matches!(c, '#' | '0'))
        || decimals.len() > 20 || whole.len() > 255 {
        return Err(err::ILLEGAL_ARGUMENT);
    }
    let amount = value.abs() * if pattern.contains('%') { 100.0 } else { 1.0 };
    // Calc rounds decimal ties away from zero. Detect a half after scaling, within binary rounding noise.
    let scale = 10_f64.powi(decimals.len() as i32);
    let scaled = amount * scale;
    let tolerance = (scaled * f64::EPSILON).min(1e-7);
    let amount = if (scaled.fract() - 0.5).abs() <= tolerance { scaled.ceil() / scale } else { amount };
    let rounded = format!("{:.*}", decimals.len(), amount);
    let (integer, fraction) = rounded.split_once('.').unwrap_or((&rounded, ""));
    let width = whole.matches('0').count();
    let integer = format!("{integer:0>width$}");
    let mut out = String::new();
    if value < 0.0 && section.is_none() {
        out.push('-');
    }
    out.push_str(&pattern[..first].replace('"', ""));
    for (i, digit) in integer.chars().enumerate() {
        if i > 0 && whole.contains(',') && (integer.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(digit);
    }
    let digits = fraction.trim_end_matches('0').len().max(decimals.matches('0').count());
    if digits > 0 && digits <= fraction.len() {
        out.push('.');
        out.push_str(&fraction[..digits]);
    }
    out.push_str(&pattern[end..].replace('"', ""));
    Ok(out)
}
