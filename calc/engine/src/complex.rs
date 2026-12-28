use crate::formula::F;
use crate::value::err;
use std::ops::{Add, Mul, Sub};

#[derive(Clone, Copy)]
pub struct Number(pub f64, pub f64);

impl Add for Number {
    type Output = Self;
    fn add(self, rhs: Self) -> Self {
        Self(self.0 + rhs.0, self.1 + rhs.1)
    }
}

impl Sub for Number {
    type Output = Self;
    fn sub(self, rhs: Self) -> Self {
        Self(self.0 - rhs.0, self.1 - rhs.1)
    }
}

impl Mul for Number {
    type Output = Self;
    fn mul(self, rhs: Self) -> Self {
        Self(self.0 * rhs.0 - self.1 * rhs.1, self.1 * rhs.0 + self.0 * rhs.1)
    }
}

impl Number {
    pub fn parse(text: &str, suffix: &mut Option<&'static str>) -> Result<Self, u16> {
        let number = |s: &str| s.parse::<f64>().ok().filter(|n| n.is_finite()).ok_or(err::ILLEGAL_ARGUMENT);
        let text = text.trim();
        let Some(body) = text.strip_suffix(['i', 'j']) else {
            return Ok(Self(number(text)?, 0.0));
        };
        let unit = if text.ends_with('j') { "j" } else { "i" };
        if suffix.is_some_and(|old| old != unit) {
            return Err(err::ILLEGAL_ARGUMENT);
        }
        *suffix = Some(unit);
        let split = body.char_indices().skip(1).find(|(i, ch)| {
            matches!(ch, '+' | '-') && !body[..*i].ends_with(['E', 'e'])
        });
        let (real, imaginary) = match split {
            Some((i, _)) => (number(&body[..i])?, &body[i..]),
            None => (0.0, body),
        };
        let imaginary = match imaginary {
            "" | "+" => 1.0,
            "-" => -1.0,
            s => number(s)?,
        };
        Ok(Self(real, imaginary))
    }

    pub fn divide(self, rhs: Self) -> Result<Self, u16> {
        let scale = rhs.0.abs().max(rhs.1.abs());
        if scale == 0.0 {
            return Err(err::DIV_ZERO);
        }
        let (a, b) = (rhs.0 / scale, rhs.1 / scale);
        let norm = a * a + b * b;
        let product = Self(self.0 / scale, self.1 / scale) * Self(a, -b);
        Ok(Self(product.0 / norm, product.1 / norm))
    }

    pub fn power(self, power: f64) -> Self {
        let radius = self.0.hypot(self.1).powf(power);
        let angle = self.1.atan2(self.0) * power;
        Self(radius * angle.cos(), radius * angle.sin())
    }

    pub fn unary(self, f: F) -> Result<Self, u16> {
        use F::*;
        let Self(x, y) = self;
        let one = Self(1.0, 0.0);
        let sin = || Self(x.sin() * y.cosh(), x.cos() * y.sinh());
        let cos = || Self(x.cos() * y.cosh(), -x.sin() * y.sinh());
        let sinh = || Self(x.sinh() * y.cos(), x.cosh() * y.sin());
        let cosh = || Self(x.cosh() * y.cos(), x.sinh() * y.sin());
        Ok(match f {
            ImConjugate => Self(x, -y),
            ImSin => sin(),
            ImCos => cos(),
            ImSinh => sinh(),
            ImCosh => cosh(),
            ImCot | ImTan => {
                // Double-angle form avoids subtracting nearly equal products for large |y|.
                let sign = if f == ImTan { 1.0 } else { -1.0 };
                let denominator = (2.0 * y).cosh() + sign * (2.0 * x).cos();
                if denominator == 0.0 {
                    return if f == ImTan { sin().divide(cos()) } else { cos().divide(sin()) };
                }
                if denominator.is_infinite() {
                    return Ok(Self(0.0, sign * y.signum()));
                }
                Self((2.0 * x).sin() / denominator, sign * (2.0 * y).sinh() / denominator)
            }
            ImCsc => one.divide(sin())?,
            ImCsch => one.divide(sinh())?,
            ImSec => one.divide(cos())?,
            ImSech => one.divide(cosh())?,
            ImExp => Self(x.exp() * y.cos(), x.exp() * y.sin()),
            ImSqrt => self.power(0.5),
            ImLn | ImLog10 | ImLog2 => {
                let base = match f {
                    ImLog10 => std::f64::consts::LN_10,
                    ImLog2 => std::f64::consts::LN_2,
                    _ => 1.0,
                };
                Self(x.hypot(y).ln() / base, y.atan2(x) / base)
            }
            _ => return Err(err::ILLEGAL_ARGUMENT),
        })
    }

    pub fn render(self, suffix: &str) -> Result<String, u16> {
        if !self.0.is_finite() || !self.1.is_finite() {
            return Err(err::ILLEGAL_FP);
        }
        let digits = |n: f64| {
            if n == 0.0 {
                return "0".to_string();
            }
            let exponent = n.abs().log10().floor() as i32;
            if !(-4..15).contains(&exponent) {
                let s = format!("{n:.14e}");
                let (mantissa, e) = s.split_once('e').unwrap();
                format!("{}e{:+03}", mantissa.trim_end_matches('0').trim_end_matches('.'), e.parse::<i32>().unwrap())
            } else {
                let s = format!("{:.*}", (14 - exponent) as usize, n);
                if s.contains('.') { s.trim_end_matches('0').trim_end_matches('.').to_string() } else { s }
            }
        };
        if self.1 == 0.0 {
            return Ok(digits(self.0));
        }
        let mut result = String::new();
        if self.0 != 0.0 {
            result.push_str(&digits(self.0));
            if self.1 > 0.0 {
                result.push('+');
            }
        }
        if self.1 == -1.0 {
            result.push('-');
        } else if self.1 != 1.0 {
            result.push_str(&digits(self.1));
        }
        result.push_str(suffix);
        Ok(result)
    }
}
