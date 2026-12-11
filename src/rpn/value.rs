//! Typed RPN registers. Complex components use the selected real-number
//! engine, so decimal mode never silently converts them to binary floats.

use super::matrix::{Matrix, MAX_AXIS};
use super::number::{MatrixEdit, RpnNumber};
use super::{display::Disp, div0, invalid, json_quote, range, Angle, RpnError};
use std::cmp::Ordering::{self, Equal, Greater, Less};
use std::fmt::Write;

const MAX_TEXT: usize = 1024;
const MAX_ITEMS: usize = 64;
const MAX_DEPTH: usize = 16;
const MAX_STATE_VALUE: usize = 8192;

#[derive(Clone, Debug)]
pub enum Value<N> {
    Real(N),
    Complex(N, N),
    Text(String),
    List(Vec<Self>),
    Matrix(Matrix<N>),
}

fn small<N: RpnNumber>(value: i64) -> Result<N, RpnError> {
    N::parse_input(&value.to_string())?.ok_or_else(invalid)
}

fn unary<N: RpnNumber>(op: &str, x: &N, angle: Angle) -> Result<N, RpnError> {
    N::unary(op, x, angle).unwrap_or_else(|| Err(invalid()))
}

fn abs<N: RpnNumber>(x: &N) -> Result<N, RpnError> {
    unary("ABS", x, Angle::Rad)
}

fn neg<N: RpnNumber>(x: &N) -> Result<N, RpnError> {
    unary("CHS", x, Angle::Rad)
}

fn sqrt<N: RpnNumber>(x: &N) -> Result<N, RpnError> {
    unary("SQRT", x, Angle::Rad)
}

fn magnitude<N: RpnNumber>(x: &N, y: &N) -> Result<N, RpnError> {
    let (x, y) = (abs(x)?, abs(y)?);
    let (big, smaller) = if N::arith('-', &x, &y)?.sign() == Less {
        (y, x)
    } else {
        (x, y)
    };
    if big.sign() == Equal {
        return Ok(N::zero());
    }
    let r = N::arith('/', &smaller, &big)?;
    let v = N::arith('+', &square(&r)?, &small(1)?)?;
    N::arith('*', &big, &sqrt(&v)?)
}

fn square<N: RpnNumber>(x: &N) -> Result<N, RpnError> {
    N::arith('*', x, x)
}

fn argument<N: RpnNumber>(x: &N, y: &N, angle: Angle) -> Result<N, RpnError> {
    let half = match angle {
        Angle::Deg => small(180)?,
        Angle::Grad => small(200)?,
        Angle::Rad => N::pi(),
    };
    let quarter = N::arith('/', &half, &small(2)?)?;
    if x.sign() == Equal {
        return match y.sign() {
            Equal => Ok(N::zero()),
            Less => neg(&quarter),
            Greater => Ok(quarter),
        };
    }
    let angle0 = match N::arith('/', y, x) {
        Ok(ratio) => unary("ATAN", &ratio, angle)?,
        Err(_) if x.sign() == y.sign() => quarter,
        Err(_) => neg(&quarter)?,
    };
    if x.sign() == Less {
        N::arith(if y.sign() == Less { '-' } else { '+' }, &angle0, &half)
    } else {
        Ok(angle0)
    }
}

fn complex_sqrt<N: RpnNumber>(re: &N, im: &N) -> Result<Value<N>, RpnError> {
    if re.sign() == Equal && im.sign() == Equal {
        return Ok(Value::Complex(N::zero(), N::zero()));
    }
    let two = small(2)?;
    let r2 = N::arith('/', &magnitude(re, im)?, &two)?;
    let re2 = N::arith('/', &abs(re)?, &two)?;
    let t = sqrt(&N::arith('+', &r2, &re2)?)?;
    let two_t = N::arith('*', &two, &t)?;
    if re.sign() != Less {
        Ok(Value::Complex(t, N::arith('/', im, &two_t)?))
    } else {
        let re = N::arith('/', &abs(im)?, &two_t)?;
        let im = if im.sign() == Less { neg(&t)? } else { t };
        Ok(Value::Complex(re, im))
    }
}

impl<N: RpnNumber> Value<N> {
    fn real(&self) -> Result<&N, RpnError> {
        match self {
            Self::Real(value) => Ok(value),
            _ => Err(invalid()),
        }
    }

    fn as_pair(&self) -> Result<(N, N), RpnError> {
        match self {
            Self::Real(x) => Ok((x.clone(), N::zero())),
            Self::Complex(re, im) => Ok((re.clone(), im.clone())),
            _ => Err(invalid()),
        }
    }

    pub(crate) fn is_scalar(&self) -> bool {
        matches!(self, Self::Real(_) | Self::Complex(..))
    }

    pub(crate) fn scalar_magnitude(&self) -> Result<N, RpnError> {
        match self {
            Self::Real(x) => abs(x),
            Self::Complex(x, y) => magnitude(x, y),
            _ => Err(invalid()),
        }
    }

    fn matrix_index(&self) -> Result<usize, RpnError> {
        let value = self.real()?;
        (1..=MAX_AXIS)
            .find(|n| {
                small(*n as i64)
                    .and_then(|n| N::arith('-', value, &n))
                    .is_ok_and(|result| result.sign() == Equal)
            })
            .ok_or_else(|| {
                RpnError::new("RPN-113", "Enter a whole matrix row or column from 1 to 8.")
            })
    }

    fn decode_items(mut body: &str, depth: usize) -> Option<Vec<Self>> {
        let mut items = Vec::new();
        while !body.is_empty() {
            if items.len() == MAX_ITEMS {
                return None;
            }
            let (length, tail) = body.split_once(':')?;
            let len: usize = length.parse().ok()?;
            items.push(Self::decode(tail.get(..len)?, depth + 1)?);
            body = tail.get(len..)?;
        }
        Some(items)
    }

    fn encode_items<'a>(mut out: String, items: impl IntoIterator<Item = &'a Self>) -> String
    where
        N: 'a,
    {
        for value in items {
            let text = value.state_text();
            let _ = write!(out, "{}:{text}", text.len());
        }
        out
    }

    fn text(text: String) -> Result<Self, RpnError> {
        if text.len() > MAX_TEXT {
            return Err(range());
        }
        if text.chars().any(char::is_control) {
            return Err(invalid());
        }
        Ok(Self::Text(text))
    }

    fn list(values: Vec<Self>) -> Result<Self, RpnError> {
        if values.len() > MAX_ITEMS {
            return Err(range());
        }
        let list = Self::List(values);
        if list.depth() > MAX_DEPTH || list.state_text().len() > MAX_STATE_VALUE {
            return Err(range());
        }
        Ok(list)
    }

    fn depth(&self) -> usize {
        match self {
            Self::List(list) => 1 + list.iter().map(Self::depth).max().unwrap_or(0),
            Self::Matrix(_) => 1,
            _ => 0,
        }
    }

    fn decode(text: &str, depth: usize) -> Option<Self> {
        if depth > MAX_DEPTH || text.len() > MAX_STATE_VALUE {
            return None;
        }
        if let Some(pair) = text.strip_prefix("C:") {
            let (x, y) = pair.split_once(':')?;
            return Some(Self::Complex(N::parse_state(x)?, N::parse_state(y)?));
        }
        if let Some(hex) = text.strip_prefix("S:") {
            if hex.len() % 2 != 0 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
                return None;
            }
            let bytes = (0..hex.len())
                .step_by(2)
                .map(|i| u8::from_str_radix(&hex[i..i + 2], 16))
                .collect::<Result<Vec<_>, _>>()
                .ok()?;
            return Self::text(String::from_utf8(bytes).ok()?).ok();
        }
        if let Some(body) = text.strip_prefix("L:") {
            return Self::list(Self::decode_items(body, depth)?).ok();
        }
        if let Some(body) = text.strip_prefix("M:") {
            let (rows, body) = body.split_once(':')?;
            let (cols, body) = body.split_once(':')?;
            return Matrix::new(
                rows.parse().ok()?,
                cols.parse().ok()?,
                Self::decode_items(body, depth)?,
            )
            .ok()
            .map(Self::Matrix);
        }
        Some(Self::Real(N::parse_state(text)?))
    }

    fn complex_arithmetic(op: char, left: &Self, right: &Self) -> Result<Self, RpnError> {
        let (a, b) = left.as_pair()?;
        let (c, d) = right.as_pair()?;
        let op2 = N::arith;
        match op {
            '+' | '-' => Ok(Self::Complex(op2(op, &a, &c)?, op2(op, &b, &d)?)),
            '*' => Ok(Self::Complex(
                op2('-', &op2('*', &a, &c)?, &op2('*', &b, &d)?)?,
                op2('+', &op2('*', &a, &d)?, &op2('*', &b, &c)?)?,
            )),
            '/' => {
                // Divide by a scaled denominator to avoid squaring values
                // at the ends of the range.
                let (c_abs, d_abs) = (abs(&c)?, abs(&d)?);
                let scale = if op2('-', &c_abs, &d_abs)?.sign() == Less {
                    d_abs
                } else {
                    c_abs
                };
                if scale.sign() == Equal {
                    return Err(div0());
                }
                let (a, b, c, d) = (
                    op2('/', &a, &scale)?,
                    op2('/', &b, &scale)?,
                    op2('/', &c, &scale)?,
                    op2('/', &d, &scale)?,
                );
                let den = op2('+', &square(&c)?, &square(&d)?)?;
                let re = op2('+', &op2('*', &a, &c)?, &op2('*', &b, &d)?)?;
                let im = op2('-', &op2('*', &b, &c)?, &op2('*', &a, &d)?)?;
                Ok(Self::Complex(op2('/', &re, &den)?, op2('/', &im, &den)?))
            }
            _ => Err(invalid()),
        }
    }
}

impl<N: RpnNumber> RpnNumber for Value<N> {
    const MODE: &'static str = N::MODE;
    const STATE_SUFFIX: &'static str = if N::DECIMAL {
        ".typed-decimal.txt"
    } else {
        ".typed.txt"
    };
    const DECIMAL: bool = N::DECIMAL;
    const TYPED: bool = true;
    const STATE_SCHEMA: u32 = 2;

    fn zero() -> Self {
        Self::Real(N::zero())
    }
    fn pi() -> Self {
        Self::Real(N::pi())
    }
    fn parse_input(text: &str) -> Result<Option<Self>, RpnError> {
        N::parse_input(text).map(|v| v.map(Self::Real))
    }
    fn parse_state(text: &str) -> Option<Self> {
        Self::decode(text, 0)
    }
    fn quoted(text: &str) -> Result<Option<Self>, RpnError> {
        Self::text(text.to_owned()).map(Some)
    }
    fn list_from(items: Vec<Self>) -> Result<Self, RpnError> {
        Self::list(items)
    }

    fn list_items(&self) -> Option<&[Self]> {
        match self {
            Self::List(list) => Some(list),
            _ => None,
        }
    }

    fn list_count(&self) -> Option<usize> {
        let x = self.real().ok()?;
        (0..=3).find(|n| {
            small(*n as i64)
                .and_then(|n| N::arith('-', x, &n))
                .is_ok_and(|d| d.sign() == Equal)
        })
    }

    fn exact_json(&self) -> Option<String> {
        Some(match self {
            Self::Real(number) => format!(
                "{{\"type\":\"real\",\"value\":{}}}",
                json_quote(&number.state_text())
            ),
            Self::Complex(re, im) => format!(
                "{{\"type\":\"complex\",\"real\":{},\"imaginary\":{}}}",
                json_quote(&re.state_text()),
                json_quote(&im.state_text())
            ),
            Self::Text(text) => format!("{{\"type\":\"text\",\"value\":{}}}", json_quote(text)),
            Self::List(values) => format!(
                "{{\"type\":\"list\",\"items\":[{}]}}",
                values
                    .iter()
                    .filter_map(Self::exact_json)
                    .collect::<Vec<_>>()
                    .join(",")
            ),
            Self::Matrix(matrix) => format!(
                "{{\"type\":\"matrix\",\"rows\":{},\"columns\":{},\"cells\":[{}]}}",
                matrix.rows,
                matrix.columns,
                matrix
                    .cells
                    .iter()
                    .filter_map(Self::exact_json)
                    .collect::<Vec<_>>()
                    .join(",")
            ),
        })
    }

    fn state_text(&self) -> String {
        match self {
            Self::Real(value) => value.state_text(),
            Self::Complex(re, im) => format!("C:{}:{}", re.state_text(), im.state_text()),
            Self::Text(value) => {
                let mut out = String::from("S:");
                for byte in value.bytes() {
                    let _ = write!(out, "{byte:02x}");
                }
                out
            }
            Self::List(list) => Self::encode_items("L:".into(), list),
            Self::Matrix(matrix) => Self::encode_items(
                format!("M:{}:{}:", matrix.rows, matrix.columns),
                &matrix.cells,
            ),
        }
    }

    fn render(&self, display: Disp) -> String {
        self.render_in(display, Angle::Deg, false)
    }

    fn render_in(&self, display: Disp, angle: Angle, polar: bool) -> String {
        match self {
            Self::Real(value) => value.render(display),
            Self::Complex(re, im) if polar => {
                let r = magnitude(re, im);
                let theta = argument(re, im, angle);
                match (r, theta) {
                    (Ok(r), Ok(t)) => {
                        format!("{} \u{2220} {}", r.render(display), t.render(display))
                    }
                    _ => "Out of Range".into(),
                }
            }
            Self::Complex(re, im) => format!("({}, {})", re.render(display), im.render(display)),
            Self::Text(value) => value.clone(),
            Self::List(list) => format!(
                "[{}]",
                list.iter()
                    .map(|v| v.render_in(display, angle, polar))
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
            Self::Matrix(matrix) => format!(
                "[{}]",
                matrix
                    .cells
                    .chunks(matrix.columns)
                    .map(|row| format!(
                        "[{}]",
                        row.iter()
                            .map(|v| v.render_in(display, angle, polar))
                            .collect::<Vec<_>>()
                            .join(", ")
                    ))
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
        }
    }

    fn sign(&self) -> Ordering {
        self.real().map_or(Equal, N::sign)
    }

    fn from_complex(y: &Self, x: &Self, angle: Angle, polar: bool) -> Result<Self, RpnError> {
        let (y, x) = (y.real()?, x.real()?);
        if !polar {
            return Ok(Self::Complex(y.clone(), x.clone()));
        }
        Ok(Self::Complex(
            N::arith('*', y, &unary("COS", x, angle)?)?,
            N::arith('*', y, &unary("SIN", x, angle)?)?,
        ))
    }

    fn complex_parts(&self, angle: Angle, polar: bool) -> Result<Option<(Self, Self)>, RpnError> {
        match self {
            Self::Complex(x, y) => Ok(Some(if polar {
                (
                    Self::Real(magnitude(x, y)?),
                    Self::Real(argument(x, y, angle)?),
                )
            } else {
                (Self::Real(x.clone()), Self::Real(y.clone()))
            })),
            _ => Ok(None),
        }
    }

    fn arith(op: char, left: &Self, right: &Self) -> Result<Self, RpnError> {
        match (left, right) {
            (Self::Real(y), Self::Real(x)) => N::arith(op, y, x).map(Self::Real),
            (Self::Matrix(y), Self::Matrix(x)) => match op {
                '+' | '-' => y.add_sub(x, op).map(Self::Matrix),
                '*' => y.multiply(x).map(Self::Matrix),
                _ => Err(invalid()),
            },
            (Self::Matrix(m), scalar) if matches!(op, '*' | '/') => {
                m.scale(scalar, op).map(Self::Matrix)
            }
            (scalar, Self::Matrix(m)) if op == '*' => m.scale(scalar, op).map(Self::Matrix),
            (Self::List(y), Self::List(x)) if y.len() != x.len() => Err(invalid()),
            (Self::List(y), Self::List(x)) => Self::list(
                y.iter()
                    .zip(x)
                    .map(|(y, x)| Self::arith(op, y, x))
                    .collect::<Result<_, _>>()?,
            ),
            (Self::List(y), x) => Self::list(
                y.iter()
                    .map(|y| Self::arith(op, y, x))
                    .collect::<Result<_, _>>()?,
            ),
            (y, Self::List(x)) => Self::list(
                x.iter()
                    .map(|x| Self::arith(op, y, x))
                    .collect::<Result<_, _>>()?,
            ),
            _ => Self::complex_arithmetic(op, left, right),
        }
    }

    fn binary(op: &str, y: &Self, x: &Self) -> Option<Result<Self, RpnError>> {
        if op == "NEWMAT" {
            return Some((|| {
                Matrix::zeros(y.matrix_index()?, x.matrix_index()?).map(Self::Matrix)
            })());
        }
        if op == "MSOLVE" {
            return Some(match (y, x) {
                (Self::Matrix(a), Self::Matrix(b)) => a.solve(b.clone()).map(Self::Matrix),
                _ => Err(invalid()),
            });
        }
        let math = match op {
            "+" => Some('+'),
            "-" => Some('-'),
            "*" | "X" => Some('*'),
            "/" | "\u{00f7}" => Some('/'),
            _ => None,
        };
        if let Some(op) = math {
            return Some(Self::arith(op, y, x));
        }
        if matches!(op, "APPEND" | "EXTEND") {
            return Some(match y {
                Self::Text(left) => Self::text(format!("{left}{}", x.render(Disp::All))),
                Self::List(items) => {
                    let mut items = items.clone();
                    match (op, x) {
                        ("EXTEND", Self::List(rhs)) => items.extend_from_slice(rhs),
                        _ => items.push(x.clone()),
                    }
                    Self::list(items)
                }
                _ => Err(invalid()),
            });
        }
        match (y, x) {
            (Self::Real(y), Self::Real(x)) => N::binary(op, y, x).map(|out| out.map(Self::Real)),
            (_, _) => None,
        }
    }

    fn unary(op: &str, x: &Self, angle: Angle) -> Option<Result<Self, RpnError>> {
        if op == "LENGTH" {
            let len = match x {
                Self::Text(text) => text.chars().count(),
                Self::List(items) => items.len(),
                _ => return Some(Err(invalid())),
            };
            return Some(small(len as i64).map(Self::Real));
        }
        if op == "REV" {
            return Some(match x {
                Self::Text(text) => Self::text(text.chars().rev().collect()),
                Self::List(items) => Self::list(items.iter().rev().cloned().collect()),
                _ => Err(invalid()),
            });
        }
        match x {
            Self::Real(value) => match op {
                "RE" | "CONJ" => Some(Ok(x.clone())),
                "IM" => Some(Ok(Self::zero())),
                "ARG" => Some(argument(value, &N::zero(), angle).map(Self::Real)),
                "SQRT" | "\u{221a}X" if value.sign() == Less => Some(
                    abs(value)
                        .and_then(|v| sqrt(&v))
                        .map(|im| Self::Complex(N::zero(), im)),
                ),
                _ => N::unary(op, value, angle).map(|out| out.map(Self::Real)),
            },
            Self::Complex(re, im) => Some(match op {
                "RE" => Ok(Self::Real(re.clone())),
                "IM" => Ok(Self::Real(im.clone())),
                "ARG" => argument(re, im, angle).map(Self::Real),
                "ABS" => magnitude(re, im).map(Self::Real),
                "CONJ" => neg(im).map(|im| Self::Complex(re.clone(), im)),
                "SQRT" | "\u{221a}X" => complex_sqrt(re, im),
                "CHS" | "+/-" => (|| Ok(Self::Complex(neg(re)?, neg(im)?)))(),
                "X^2" => Self::arith('*', x, x),
                "1/X" => small(1).and_then(|one| Self::arith('/', &Self::Real(one), x)),
                _ => return None,
            }),
            Self::Matrix(matrix) => Some(match op {
                "TRANS" => matrix.transpose().map(Self::Matrix),
                "DET" => matrix.determinant(),
                "INVRT" => matrix.inverse().map(Self::Matrix),
                _ => return None,
            }),
            _ => None,
        }
    }

    fn matrix_cell(&self, row: &Self, column: &Self) -> Result<Self, RpnError> {
        match self {
            Self::Matrix(matrix) => matrix
                .get(row.matrix_index()? - 1, column.matrix_index()? - 1)
                .cloned(),
            _ => Err(invalid()),
        }
    }

    fn edit_matrix(&self, edit: MatrixEdit<'_, Self>) -> Result<Self, RpnError> {
        let Self::Matrix(matrix) = self else {
            return Err(invalid());
        };
        let mut matrix = matrix.clone();
        match edit {
            MatrixEdit::Put(row, column, value) => matrix.put(
                row.matrix_index()? - 1,
                column.matrix_index()? - 1,
                value.clone(),
            )?,
            MatrixEdit::Swap(a, b) => {
                matrix.swap_rows(a.matrix_index()? - 1, b.matrix_index()? - 1)?
            }
            MatrixEdit::Scale(row, factor) => {
                matrix.scale_row(row.matrix_index()? - 1, factor, '*')?
            }
            MatrixEdit::Add(from, dest, factor) => {
                matrix.add_row(dest.matrix_index()? - 1, from.matrix_index()? - 1, factor)?
            }
        }
        Ok(Self::Matrix(matrix))
    }
}
