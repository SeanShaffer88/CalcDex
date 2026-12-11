//! Number operations used by the shared RPN stack, in binary or decimal mode.

use super::dec::{Dec, ParseErr, Rnd};
use super::display::{format_decimal, format_num, Disp};
use super::{
    comb_perm, dec_math, div0, fact, finite, invalid, is_int, looks_numeric, parse_number,
};
use super::{cos_a, range, sin_a, tan_a, to_angle_units, Angle, RpnError};
use std::cmp::Ordering::{Equal, Greater, Less};

type Math<N> = Option<Result<N, RpnError>>;

pub enum MatrixEdit<'a, V> {
    Put(&'a V, &'a V, &'a V),
    Swap(&'a V, &'a V),
    Scale(&'a V, &'a V),
    Add(&'a V, &'a V, &'a V),
}

pub trait RpnNumber: Clone + Sized {
    const MODE: &'static str;
    const STATE_SUFFIX: &'static str;
    const DECIMAL: bool = false;
    const TYPED: bool = false;
    const STATE_SCHEMA: u32 = 1;

    fn zero() -> Self;
    fn pi() -> Self;
    fn parse_input(text: &str) -> Result<Option<Self>, RpnError>;
    fn state_text(&self) -> String;
    fn render(&self, display: Disp) -> String;
    fn arith(op: char, left: &Self, right: &Self) -> Result<Self, RpnError>;
    fn binary(op: &str, y: &Self, x: &Self) -> Math<Self>;
    fn unary(op: &str, x: &Self, angle: Angle) -> Math<Self>;

    fn sign(&self) -> std::cmp::Ordering;

    fn parse_state(text: &str) -> Option<Self> {
        Self::parse_input(text).ok().flatten()
    }

    fn quoted(_text: &str) -> Result<Option<Self>, RpnError> {
        Ok(None)
    }

    fn render_in(&self, display: Disp, _angle: Angle, _polar: bool) -> String {
        self.render(display)
    }

    fn from_complex(_y: &Self, _x: &Self, _angle: Angle, _polar: bool) -> Result<Self, RpnError> {
        Err(invalid())
    }

    fn complex_parts(&self, _angle: Angle, _polar: bool) -> Result<Option<(Self, Self)>, RpnError> {
        Ok(None)
    }

    fn list_from(_items: Vec<Self>) -> Result<Self, RpnError> {
        Err(invalid())
    }

    fn list_items(&self) -> Option<&[Self]> {
        None
    }

    fn list_count(&self) -> Option<usize> {
        None
    }

    fn exact_json(&self) -> Option<String> {
        None
    }

    fn matrix_cell(&self, _row: &Self, _column: &Self) -> Result<Self, RpnError> {
        Err(invalid())
    }

    fn edit_matrix(&self, _edit: MatrixEdit<'_, Self>) -> Result<Self, RpnError> {
        Err(invalid())
    }
}

fn arithmetic(op: &str) -> Option<char> {
    match op {
        "+" => Some('+'),
        "-" => Some('-'),
        "*" | "X" => Some('*'),
        "/" | "\u{00f7}" => Some('/'),
        _ => None,
    }
}

impl RpnNumber for f64 {
    const MODE: &'static str = "binary";
    const STATE_SUFFIX: &'static str = ".txt";

    fn zero() -> Self {
        0.0
    }
    fn pi() -> Self {
        std::f64::consts::PI
    }
    fn parse_input(text: &str) -> Result<Option<Self>, RpnError> {
        Ok(parse_number(text))
    }
    fn state_text(&self) -> String {
        format!("{self:e}")
    }
    fn render(&self, display: Disp) -> String {
        format_num(*self, display)
    }
    fn sign(&self) -> std::cmp::Ordering {
        self.partial_cmp(&0.0).unwrap_or(Equal)
    }

    fn arith(op: char, left: &Self, right: &Self) -> Result<Self, RpnError> {
        finite(match op {
            '+' => left + right,
            '-' => left - right,
            '*' => left * right,
            '/' if *right != 0.0 => left / right,
            '/' => return Err(div0()),
            _ => return Err(invalid()),
        })
    }

    fn binary(op: &str, y: &Self, x: &Self) -> Math<Self> {
        if let Some(op) = arithmetic(op) {
            return Some(Self::arith(op, y, x));
        }
        let (y, x) = (*y, *x);
        Some(match op {
            "Y^X" if y == 0.0 && x < 0.0 => Err(div0()),
            "Y^X" if y < 0.0 && !is_int(x) => Err(invalid()),
            "Y^X" => finite(y.powf(x)),
            "MOD" if x == 0.0 => Err(div0()),
            "MOD" => finite(y - x * (y / x).floor()),
            "COMB" | "PERM" => comb_perm(y, x, op == "PERM"),
            "%" => finite(y * x / 100.0),
            "%CH" if y == 0.0 => Err(div0()),
            "%CH" => finite((x - y) / y * 100.0),
            _ => return None,
        })
    }

    fn unary(op: &str, x: &Self, angle: Angle) -> Math<Self> {
        let x = *x;
        let value = match op {
            "1/X" if x == 0.0 => return Some(Err(div0())),
            "1/X" => 1.0 / x,
            "X^2" => x * x,
            "SQRT" | "\u{221a}X" if x < 0.0 => return Some(Err(invalid())),
            "SQRT" | "\u{221a}X" => x.sqrt(),
            "E^X" => x.exp(),
            "10^X" => 10f64.powf(x),
            "E^X-1" => x.exp_m1(),
            "LN" | "LOG" if x <= 0.0 => return Some(Err(invalid())),
            "LN" => x.ln(),
            "LOG" => x.log10(),
            "LN1+X" if x <= -1.0 => return Some(Err(invalid())),
            "LN1+X" => x.ln_1p(),
            "ABS" => x.abs(),
            "CHS" | "+/-" => -x,
            "IP" => x.trunc(),
            "FP" => x.fract(),
            "FACT" => return Some(fact(x)),
            "SIN" => sin_a(x, angle),
            "COS" => cos_a(x, angle),
            "TAN" => return Some(tan_a(x, angle).and_then(finite)),
            "ASIN" | "ACOS" if x.abs() > 1.0 => return Some(Err(invalid())),
            "ASIN" => to_angle_units(x.asin(), angle),
            "ACOS" => to_angle_units(x.acos(), angle),
            "ATAN" => to_angle_units(x.atan(), angle),
            "SINH" => x.sinh(),
            "COSH" => x.cosh(),
            "TANH" => x.tanh(),
            "ASINH" => x.asinh(),
            "ACOSH" if x < 1.0 => return Some(Err(invalid())),
            "ACOSH" => x.acosh(),
            "ATANH" if x.abs() >= 1.0 => return Some(Err(invalid())),
            "ATANH" => x.atanh(),
            "D-R" | "\u{2192}RAD" => x.to_radians(),
            "R-D" | "\u{2192}DEG" => x.to_degrees(),
            _ => return None,
        };
        Some(finite(value))
    }
}

const DIGITS: usize = 34;
const WORK: usize = 80;
const MIN_EXP: i32 = -6176;
const MAX_ADJUSTED_EXP: i32 = 6144;

fn rounded(x: Dec) -> Result<Dec, RpnError> {
    if x.is_zero() {
        return Ok(x);
    }
    let exp = x.adj_exp();
    if exp < MIN_EXP {
        let half_min = Dec::from_parts(false, 5, MIN_EXP - 1);
        return Ok(if x.cmp_abs(&half_min) == Greater {
            Dec::from_parts(x.neg, 1, MIN_EXP)
        } else {
            Dec::zero()
        });
    }
    let digits = DIGITS.min((exp - MIN_EXP + 1) as usize);
    let x = x.round(digits, Rnd::HalfEven);
    if x.adj_exp() > MAX_ADJUSTED_EXP {
        Err(range())
    } else {
        Ok(x)
    }
}

fn d(n: i64) -> Dec {
    Dec::from_i64(n)
}

fn divide(y: &Dec, x: &Dec) -> Result<Dec, RpnError> {
    y.div(x, WORK).ok_or_else(div0)
}

fn bounded_exp(x: &Dec, minus_one: bool) -> Result<Dec, RpnError> {
    if x.cmp_abs(&d(15_000)) == Greater {
        if !x.neg {
            return Err(range());
        }
        return Ok(if minus_one { d(-1) } else { Dec::zero() });
    }
    Ok(if minus_one {
        dec_math::expm1(x, WORK)
    } else {
        dec_math::exp(x, WORK)
    })
}

fn integer(x: &Dec) -> Result<i64, RpnError> {
    if !x.is_int() {
        return Err(invalid());
    }
    x.to_i64().ok_or_else(range)
}

fn power(y: &Dec, x: &Dec) -> Result<Dec, RpnError> {
    if x.is_zero() {
        return Ok(Dec::one());
    }
    if y.is_zero() {
        return if x.neg { Err(div0()) } else { Ok(Dec::zero()) };
    }
    if x.is_int() {
        if let Some(n) = x.to_i64().filter(|n| n.unsigned_abs() <= 10_000) {
            let base = if n < 0 {
                divide(&Dec::one(), y)?
            } else {
                y.clone()
            };
            return dec_math::powi(&base, n.abs(), WORK).ok_or_else(range);
        }
    }
    if y.neg && !x.is_int() {
        return Err(invalid());
    }
    let value = bounded_exp(&dec_math::ln(&y.abs(), WORK).mul(x, WORK), false)?;
    let odd =
        y.neg && x.exp < 1 && dec_math::modulo(&x.abs(), &d(2)).is_some_and(|rest| !rest.is_zero());
    Ok(if odd { value.neg() } else { value })
}

fn degrees_per_half_turn(angle: Angle) -> Option<Dec> {
    match angle {
        Angle::Deg => Some(d(180)),
        Angle::Grad => Some(d(200)),
        Angle::Rad => None,
    }
}

fn to_units(x: Dec, angle: Angle) -> Result<Dec, RpnError> {
    match degrees_per_half_turn(angle) {
        Some(half) => divide(&x.mul(&half, WORK), &dec_math::pi(WORK)),
        None => Ok(x),
    }
}

fn trig(x: &Dec, angle: Angle, op: &str) -> Result<Dec, RpnError> {
    let radians = if let Some(half) = degrees_per_half_turn(angle) {
        // Reduce the magnitude first. Mapping a tiny negative input to
        // just short of a full turn would round away the entire input.
        let small = dec_math::modulo(&x.abs(), &half.mul(&d(2), WORK)).ok_or_else(range)?;
        let small = if x.neg { small.neg() } else { small };
        let q = divide(&small.mul(&d(2), WORK), &half)?;
        if let Some(q) = q.to_i64().filter(|_| q.is_int()) {
            return Ok(match op {
                "SIN" => d([0, 1, 0, -1][q.rem_euclid(4) as usize]),
                "COS" => d([1, 0, -1, 0][q.rem_euclid(4) as usize]),
                _ if q % 2 == 0 => Dec::zero(),
                _ => return Err(invalid()),
            });
        }
        divide(&small, &half)?.mul(&dec_math::pi(WORK), WORK)
    } else {
        x.clone()
    };
    let (sin, cos) = dec_math::sin_cos(&radians, WORK).ok_or_else(range)?;
    match op {
        "SIN" => Ok(sin),
        "COS" => Ok(cos),
        _ => divide(&sin, &cos),
    }
}

impl RpnNumber for Dec {
    const MODE: &'static str = "decimal";
    const STATE_SUFFIX: &'static str = ".decimal.txt";
    const DECIMAL: bool = true;

    fn zero() -> Self {
        Dec::zero()
    }
    fn pi() -> Self {
        dec_math::pi(DIGITS)
    }
    fn parse_input(text: &str) -> Result<Option<Self>, RpnError> {
        if !looks_numeric(text) {
            return Ok(None);
        }
        if text.len() > 256 {
            return Err(range());
        }
        match Dec::parse(text) {
            Ok(value) => rounded(value).map(Some),
            Err(ParseErr::Syntax) => Ok(None),
            Err(ParseErr::Range) => Err(range()),
        }
    }
    fn state_text(&self) -> String {
        self.to_sci_string()
    }
    fn render(&self, display: Disp) -> String {
        format_decimal(self, display)
    }
    fn sign(&self) -> std::cmp::Ordering {
        self.cmp_val(&Self::zero())
    }

    fn arith(op: char, left: &Self, right: &Self) -> Result<Self, RpnError> {
        rounded(match op {
            '+' => left.add(right, WORK),
            '-' => left.sub(right, WORK),
            '*' => left.mul(right, WORK),
            '/' => divide(left, right)?,
            _ => return Err(invalid()),
        })
    }

    fn binary(op: &str, y: &Self, x: &Self) -> Math<Self> {
        if let Some(op) = arithmetic(op) {
            return Some(Self::arith(op, y, x));
        }
        let value = match op {
            "Y^X" => power(y, x),
            "MOD" if x.is_zero() => Err(div0()),
            "MOD" => dec_math::modulo(y, x).ok_or_else(range),
            "COMB" | "PERM" => (|| {
                let (n, k) = (integer(y)?, integer(x)?);
                if k < 0 || n < k {
                    return Err(invalid());
                }
                dec_math::comb_perm(n as u64, k as u64, op == "PERM").ok_or_else(range)
            })(),
            "%" => divide(&y.mul(x, WORK), &d(100)),
            "%CH" => divide(&x.sub(y, WORK), y).map(|v| v.mul(&d(100), WORK)),
            _ => return None,
        };
        Some(value.and_then(rounded))
    }

    fn unary(op: &str, x: &Self, angle: Angle) -> Math<Self> {
        let value = match op {
            "1/X" => divide(&Dec::one(), x),
            "X^2" => Ok(x.mul(x, WORK)),
            "SQRT" | "\u{221a}X" => x.sqrt(WORK).ok_or_else(invalid),
            "E^X" => bounded_exp(x, false),
            "10^X" => {
                if let Some(n) = x
                    .to_i64()
                    .filter(|n| x.is_int() && n.unsigned_abs() <= 15_000)
                {
                    Ok(Dec::pow10(n as i32))
                } else {
                    bounded_exp(&x.mul(&dec_math::ln10(WORK), WORK), false)
                }
            }
            "E^X-1" => bounded_exp(x, true),
            "LN" | "LOG" if x.neg || x.is_zero() => Err(invalid()),
            "LN" => Ok(dec_math::ln(x, WORK)),
            "LOG" => {
                // A power of ten returns its exact exponent.
                let exp = x.adj_exp();
                if x.cmp_val(&Dec::pow10(exp)) == Equal {
                    Ok(d(i64::from(exp)))
                } else {
                    divide(&dec_math::ln(x, WORK), &dec_math::ln10(WORK))
                }
            }
            "LN1+X" if x.cmp_val(&d(-1)) != Greater => Err(invalid()),
            "LN1+X" => Ok(dec_math::ln1p(x, WORK)),
            "ABS" => Ok(x.abs()),
            "CHS" | "+/-" => Ok(x.neg()),
            "IP" => Ok(x.trunc()),
            "FP" => Ok(x.fract()),
            "FACT" => integer(x).and_then(|n| {
                let n = u64::try_from(n).map_err(|_| invalid())?;
                dec_math::fact(n).ok_or_else(range)
            }),
            "SIN" | "COS" | "TAN" => trig(x, angle, op),
            "ASIN" | "ACOS" if x.cmp_abs(&Dec::one()) == Greater => Err(invalid()),
            "ASIN" => to_units(dec_math::asin(x, WORK), angle),
            "ACOS" => to_units(dec_math::acos(x, WORK), angle),
            "ATAN" => to_units(dec_math::atan(x, WORK), angle),
            "SINH" | "COSH" if x.cmp_abs(&d(15_000)) == Greater => Err(range()),
            "SINH" => Ok(dec_math::sinh(x, WORK)),
            "COSH" => Ok(dec_math::cosh(x, WORK)),
            "TANH" => Ok(dec_math::tanh(x, WORK)),
            "ASINH" => Ok(dec_math::asinh(x, WORK)),
            "ACOSH" if x.cmp_val(&Dec::one()) == Less => Err(invalid()),
            "ACOSH" => Ok(dec_math::acosh(x, WORK)),
            "ATANH" if x.cmp_abs(&Dec::one()) != Less => Err(invalid()),
            "ATANH" => Ok(dec_math::atanh(x, WORK)),
            "D-R" | "\u{2192}RAD" => divide(&x.mul(&dec_math::pi(WORK), WORK), &d(180)),
            "R-D" | "\u{2192}DEG" => to_units(x.clone(), Angle::Deg),
            _ => return None,
        };
        Some(value.and_then(rounded))
    }
}
