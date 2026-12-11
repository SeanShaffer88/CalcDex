//! RPN / programmable mode — P1: the HP-42S-style stack machine.
//!
//! Clean-room (see docs/RPN_PLAN.md): behaviour comes from the
//! published HP-42S manual and public Free42 docs, not upstream
//! source. Binary and 34-digit decimal use the same stack and command dispatch.
//!
//! Errors never panic: every failure is an `RpnError` with a stable
//! code and plain-words message, and a failing operation leaves the
//! stack untouched.

pub mod bigint;
pub mod consts;
pub mod dec;
pub mod dec_math;
pub mod display;
pub mod matrix;
pub mod number;
pub mod state;
pub mod value;
use number::{MatrixEdit, RpnNumber};

use display::Disp;
use std::collections::BTreeMap;
use std::f64::consts::TAU;
use std::fmt;

/// Upper bounds (memory / runtime caps, AGENTS.md).
pub const MAX_VARS: usize = 1000;
pub const MAX_TOKENS: usize = 100_000;
pub const MAX_NAME_LEN: usize = 32;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Angle {
    Deg,
    Rad,
    Grad,
}

impl Angle {
    pub fn label(self) -> &'static str {
        match self {
            Angle::Deg => "DEG",
            Angle::Rad => "RAD",
            Angle::Grad => "GRAD",
        }
    }
    pub fn from_label(s: &str) -> Option<Angle> {
        match s {
            "DEG" => Some(Angle::Deg),
            "RAD" => Some(Angle::Rad),
            "GRAD" => Some(Angle::Grad),
            _ => None,
        }
    }
    /// Units in a full circle.
    fn full(self) -> f64 {
        match self {
            Angle::Deg => 360.0,
            Angle::Rad => TAU,
            Angle::Grad => 400.0,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RpnError {
    pub code: &'static str,
    pub msg: String,
}

impl RpnError {
    pub fn new(code: &'static str, msg: impl Into<String>) -> Self {
        RpnError {
            code,
            msg: msg.into(),
        }
    }
}

impl fmt::Display for RpnError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} [{}]", self.msg, self.code)
    }
}

fn invalid() -> RpnError {
    RpnError::new(
        "RPN-102",
        "Invalid Data: the function is not defined for this value.",
    )
}
fn div0() -> RpnError {
    RpnError::new("RPN-103", "Divide by 0.")
}
fn range() -> RpnError {
    RpnError::new(
        "RPN-104",
        "Out of Range: the result is too large to represent.",
    )
}

pub fn valid_var_name(name: &str) -> bool {
    !name.is_empty()
        && name.chars().count() <= MAX_NAME_LEN
        && !name.chars().any(|c| c == '|' || c.is_control())
}

fn finite(x: f64) -> Result<f64, RpnError> {
    if x.is_finite() {
        Ok(x)
    } else {
        Err(range())
    }
}

#[derive(Clone, Debug)]
pub struct Session<N = f64> {
    /// stack[0] = X, 1 = Y, 2 = Z, 3 = T.
    pub stack: [N; 4],
    pub lastx: N,
    /// Stack lift enabled (a number entry lifts the stack).
    pub lift: bool,
    pub angle: Angle,
    pub disp: Disp,
    pub vars: BTreeMap<String, N>,
    pub polar: bool,
    pub alpha: String,
}

impl Default for Session {
    fn default() -> Self {
        Self::new()
    }
}

struct Tok {
    text: String,
    quoted: bool,
}

fn tokenize(line: &str) -> Result<Vec<Tok>, RpnError> {
    if line.len() > 1_000_000 {
        return Err(RpnError::new("RPN-109", "The input is too long."));
    }
    let mut out = Vec::new();
    let mut chars = line.chars().peekable();
    while let Some(&c) = chars.peek() {
        if c.is_whitespace() {
            chars.next();
        } else if c == '"' {
            chars.next();
            let mut s = String::new();
            let mut closed = false;
            for ch in chars.by_ref() {
                if ch == '"' {
                    closed = true;
                    break;
                }
                s.push(ch);
            }
            if !closed {
                return Err(RpnError::new(
                    "RPN-108",
                    "A quoted name is missing its closing quote.",
                ));
            }
            out.push(Tok {
                text: s,
                quoted: true,
            });
        } else {
            let mut s = String::new();
            while let Some(&ch) = chars.peek() {
                if ch.is_whitespace() {
                    break;
                }
                s.push(ch);
                chars.next();
            }
            out.push(Tok {
                text: s,
                quoted: false,
            });
        }
        if out.len() > MAX_TOKENS {
            return Err(RpnError::new("RPN-109", "Too many tokens in one line."));
        }
    }
    Ok(out)
}

const MAX_ALPHA: usize = 128;

fn json_quote(s: &str) -> String {
    use std::fmt::Write;
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            c if c.is_control() => {
                let _ = write!(out, "\\u{:04x}", u32::from(c));
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// A number token: digits with optional sign, point and exponent.
/// Rejects words like "inf" / "nan" that Rust's parser would accept.
fn looks_numeric(t: &str) -> bool {
    let b = t.as_bytes();
    let Some(&first) = b.first() else {
        return false;
    };
    let starts_ok = first.is_ascii_digit()
        || first == b'.'
        || ((first == b'-' || first == b'+')
            && b.get(1).is_some_and(|c| c.is_ascii_digit() || *c == b'.'));
    starts_ok
        && t.bytes()
            .all(|c| c.is_ascii_digit() || b".+-eE".contains(&c))
}

fn parse_number(t: &str) -> Option<f64> {
    if !looks_numeric(t) {
        return None;
    }
    t.parse::<f64>().ok().filter(|v| v.is_finite())
}

fn to_angle_units(rad: f64, a: Angle) -> f64 {
    rad * a.full() / TAU
}

/// Exact results at quarter-turn multiples (sin 180° = 0, not 1.2e-16).
fn quarter(x: f64, a: Angle) -> Option<i64> {
    let q = x / a.full() * 4.0;
    if q.fract() == 0.0 && q.abs() < 1e15 {
        Some((q as i64).rem_euclid(4))
    } else {
        None
    }
}

fn sin_a(x: f64, a: Angle) -> f64 {
    match quarter(x, a) {
        Some(k) => [0.0, 1.0, 0.0, -1.0][k as usize],
        None => (x * TAU / a.full()).sin(),
    }
}
fn cos_a(x: f64, a: Angle) -> f64 {
    match quarter(x, a) {
        Some(k) => [1.0, 0.0, -1.0, 0.0][k as usize],
        None => (x * TAU / a.full()).cos(),
    }
}
fn tan_a(x: f64, a: Angle) -> Result<f64, RpnError> {
    match quarter(x, a) {
        Some(k) if k % 2 == 0 => Ok(0.0),
        Some(_) => Err(invalid()),
        None => Ok((x * TAU / a.full()).tan()),
    }
}

fn is_int(x: f64) -> bool {
    x.fract() == 0.0
}

fn fact(x: f64) -> Result<f64, RpnError> {
    if !is_int(x) || x < 0.0 {
        return Err(invalid());
    }
    if x > 170.0 {
        return Err(range());
    }
    let mut r = 1.0f64;
    let mut i = 2.0;
    while i <= x {
        r *= i;
        i += 1.0;
    }
    Ok(r)
}

fn comb_perm(n: f64, k: f64, perm: bool) -> Result<f64, RpnError> {
    if !is_int(n) || !is_int(k) || n < 0.0 || k < 0.0 || k > n {
        return Err(invalid());
    }
    let steps = if perm { k } else { k.min(n - k) };
    if steps > 1.0e6 {
        return Err(range());
    }
    let mut r = 1.0f64;
    let mut i = 0.0;
    while i < steps {
        r = if perm {
            r * (n - i)
        } else {
            r * (n - i) / (i + 1.0)
        };
        i += 1.0;
    }
    finite(if perm { r } else { r.round() })
}

impl Session {
    pub fn new() -> Self {
        Self::with_number()
    }
}

impl<N: RpnNumber> Session<N> {
    pub fn with_number() -> Self {
        Session {
            stack: std::array::from_fn(|_| N::zero()),
            lastx: N::zero(),
            lift: true,
            angle: Angle::Deg,
            disp: Disp::Fix(4),
            vars: BTreeMap::new(),
            polar: false,
            alpha: String::new(),
        }
    }

    pub fn x(&self) -> N {
        self.stack[0].clone()
    }

    pub fn display_x(&self) -> String {
        self.render_value(&self.stack[0])
    }

    fn render_value(&self, value: &N) -> String {
        value.render_in(self.disp, self.angle, self.polar)
    }

    /// Four lines, T first, X last.
    pub fn stack_text(&self) -> String {
        ["T", "Z", "Y", "X"]
            .iter()
            .zip([3usize, 2, 1, 0])
            .map(|(n, i)| format!("{n}: {}", self.render_value(&self.stack[i])))
            .collect::<Vec<_>>()
            .join("\n")
    }

    pub fn to_json(&self) -> String {
        let f = |i: usize| json_quote(&self.render_value(&self.stack[i]));
        let typed = if N::TYPED {
            let raw = |v: &N| v.exact_json().unwrap_or_else(|| "null".into());
            format!(
                ",\"typed\":true,\"coordinates\":\"{}\",\"alpha\":{},\"values\":{{\"x\":{},\"y\":{},\"z\":{},\"t\":{},\"lastx\":{}}}",
                if self.polar { "polar" } else { "rectangular" },
                json_quote(&self.alpha),
                raw(&self.stack[0]),
                raw(&self.stack[1]),
                raw(&self.stack[2]),
                raw(&self.stack[3]),
                raw(&self.lastx),
            )
        } else {
            String::new()
        };
        format!(
            "{{\"ok\":true,\"x\":{},\"y\":{},\"z\":{},\"t\":{},\"lastx\":{},\"angle\":\"{}\",\"disp\":\"{}\",\"number_mode\":\"{}\"{typed}}}",
            f(0),
            f(1),
            f(2),
            f(3),
            json_quote(&self.render_value(&self.lastx)),
            self.angle.label(),
            self.disp.label(),
            N::MODE
        )
    }

    fn push_value(&mut self, x: N) {
        if self.lift {
            self.stack[3] = self.stack[2].clone();
            self.stack[2] = self.stack[1].clone();
            self.stack[1] = self.stack[0].clone();
        }
        self.stack[0] = x;
        self.lift = true;
    }

    fn apply_unary(&mut self, r: N) {
        self.lastx = std::mem::replace(&mut self.stack[0], r);
        self.lift = true;
    }

    fn apply_binary(&mut self, r: N, drops_stack: bool) {
        self.apply_unary(r);
        if drops_stack {
            self.stack[1] = self.stack[2].clone();
            self.stack[2] = self.stack[3].clone();
        }
    }

    fn name_arg(toks: &[Tok], i: &mut usize, cmd: &str) -> Result<String, RpnError> {
        let t = toks.get(*i).ok_or_else(|| {
            RpnError::new(
                "RPN-101",
                format!("{cmd} needs a name or register number after it."),
            )
        })?;
        *i += 1;
        if !valid_var_name(&t.text) {
            return Err(RpnError::new(
                "RPN-101",
                format!(
                    "'{}' is not a valid name (1-{MAX_NAME_LEN} characters, no '|').",
                    t.text
                ),
            ));
        }
        Ok(t.text.clone())
    }

    fn digits_arg(toks: &[Tok], i: &mut usize, cmd: &str) -> Result<u8, RpnError> {
        let t = toks.get(*i).ok_or_else(|| {
            RpnError::new(
                "RPN-101",
                format!("{cmd} needs a digit count 0-11 after it."),
            )
        })?;
        *i += 1;
        match t.text.parse::<u8>() {
            Ok(n) if n <= 11 => Ok(n),
            _ => Err(RpnError::new(
                "RPN-102",
                format!("{cmd} takes a whole number from 0 to 11, not '{}'.", t.text),
            )),
        }
    }

    fn store(&mut self, name: String, v: N) -> Result<(), RpnError> {
        if !self.vars.contains_key(&name) && self.vars.len() >= MAX_VARS {
            return Err(RpnError::new("RPN-110", "Too many variables."));
        }
        self.vars.insert(name, v);
        Ok(())
    }

    fn var(&self, name: &str) -> Result<N, RpnError> {
        self.vars.get(name).cloned().ok_or_else(|| {
            RpnError::new(
                "RPN-105",
                format!("Nonexistent: no variable named '{name}'."),
            )
        })
    }

    /// Run one line of tokens. On error the failing operation has
    /// changed nothing; earlier tokens in the line stay applied.
    pub fn exec_line(&mut self, line: &str) -> Result<(), RpnError> {
        let toks = tokenize(line)?;
        let mut i = 0;
        while i < toks.len() {
            let t = &toks[i];
            i += 1;
            if !t.quoted {
                if let Some(n) = N::parse_input(&t.text)? {
                    self.push_value(n);
                    continue;
                }
            } else if let Some(value) = N::quoted(&t.text)? {
                self.push_value(value);
                continue;
            } else {
                return Err(RpnError::new(
                    "RPN-100",
                    format!(
                        "Unexpected name \"{}\": names follow STO, RCL, CLV and friends.",
                        t.text
                    ),
                ));
            }
            let w = t.text.to_uppercase();
            match w.as_str() {
                "PI" | "\u{03a0}" => self.push_value(N::pi()),
                "LASTX" => {
                    let l = self.lastx.clone();
                    self.push_value(l);
                }
                "ENTER" | "ENTER^" | "↑" => {
                    self.stack[3] = self.stack[2].clone();
                    self.stack[2] = self.stack[1].clone();
                    self.stack[1] = self.stack[0].clone();
                    self.lift = false;
                }
                "CLX" => {
                    self.stack[0] = N::zero();
                    self.lift = false;
                }
                "CLST" => {
                    self.stack = std::array::from_fn(|_| N::zero());
                    self.lift = false;
                }
                "X<>Y" | "SWAP" => {
                    self.stack.swap(0, 1);
                    self.lift = true;
                }
                "RDN" | "R↓" => {
                    self.stack.rotate_left(1);
                    self.lift = true;
                }
                "RUP" | "R↑" => {
                    self.stack.rotate_right(1);
                    self.lift = true;
                }
                "DEG" => self.angle = Angle::Deg,
                "RAD" => self.angle = Angle::Rad,
                "GRAD" => self.angle = Angle::Grad,
                "RECT" if N::TYPED => self.polar = false,
                "POLAR" if N::TYPED => self.polar = true,
                "COMPLEX" | "RCOMPLX" | "PCOMPLX" if N::TYPED => {
                    let polar = w == "PCOMPLX" || (w == "COMPLEX" && self.polar);
                    if let Some((y, x)) = self.stack[0].complex_parts(self.angle, polar)? {
                        self.apply_unary(y);
                        self.push_value(x);
                    } else {
                        let value =
                            N::from_complex(&self.stack[1], &self.stack[0], self.angle, polar)?;
                        self.apply_binary(value, true);
                    }
                }
                "NEWLIST" if N::TYPED => self.push_value(N::list_from(Vec::new())?),
                "->LIST" | "\u{2192}LIST" if N::TYPED => {
                    let count = self.stack[0].list_count().ok_or_else(|| {
                        RpnError::new(
                            "RPN-102",
                            "Enter a list length from 0 to 3 in X for the four-level stack.",
                        )
                    })?;
                    let items = self.stack[1..count + 1].iter().rev().cloned().collect();
                    let list = N::list_from(items)?;
                    self.apply_unary(list);
                    for i in 1..4 {
                        self.stack[i] = self.stack[(i + count).min(3)].clone();
                    }
                }
                "LIST->" | "LIST\u{2192}" if N::TYPED => {
                    let items = self.stack[0].list_items().ok_or_else(invalid)?.to_vec();
                    if items.len() > 3 {
                        return Err(RpnError::new(
                            "RPN-104",
                            "The four-level stack can unpack lists with at most three items.",
                        ));
                    }
                    let count = N::parse_input(&items.len().to_string())?.ok_or_else(invalid)?;
                    if let Some((first, rest)) = items.split_first() {
                        self.apply_unary(first.clone());
                        for item in rest {
                            self.push_value(item.clone());
                        }
                        self.push_value(count);
                    } else {
                        self.apply_unary(count);
                    }
                }
                "ALPHA" if N::TYPED => {
                    let text = toks
                        .get(i)
                        .filter(|t| t.quoted)
                        .ok_or_else(|| RpnError::new("RPN-101", "ALPHA needs text in quotes."))?;
                    if text.text.len() > MAX_ALPHA {
                        return Err(range());
                    }
                    if text.text.chars().any(char::is_control) {
                        return Err(invalid());
                    }
                    self.alpha.clone_from(&text.text);
                    i += 1;
                }
                "CLA" if N::TYPED => self.alpha.clear(),
                "ASTO" if N::TYPED => {
                    let name = Self::name_arg(&toks, &mut i, "ASTO")?;
                    let first: String = self.alpha.chars().take(6).collect();
                    self.store(name, N::quoted(&first)?.ok_or_else(invalid)?)?;
                }
                "ARCL" if N::TYPED => {
                    let name = Self::name_arg(&toks, &mut i, "ARCL")?;
                    let extra = self.render_value(&self.var(&name)?);
                    if self.alpha.len() + extra.len() > MAX_ALPHA {
                        return Err(range());
                    }
                    self.alpha.push_str(&extra);
                }
                "ALENG" if N::TYPED => {
                    let length = self.alpha.chars().count().to_string();
                    self.push_value(N::parse_input(&length)?.ok_or_else(invalid)?);
                }
                "GETMI" if N::TYPED => {
                    let name = Self::name_arg(&toks, &mut i, "GETMI")?;
                    let cell = self
                        .var(&name)?
                        .matrix_cell(&self.stack[1], &self.stack[0])?;
                    self.push_value(cell);
                }
                "PUTMI" | "MSWAPROW" | "MSCALEROW" | "MADDROW" if N::TYPED => {
                    let name = Self::name_arg(&toks, &mut i, &w)?;
                    let [x, y, z, _] = &self.stack;
                    let edit = match w.as_str() {
                        "PUTMI" => MatrixEdit::Put(z, y, x),
                        "MSWAPROW" => MatrixEdit::Swap(y, x),
                        "MSCALEROW" => MatrixEdit::Scale(y, x),
                        _ => MatrixEdit::Add(z, y, x),
                    };
                    let value = self.var(&name)?.edit_matrix(edit)?;
                    self.store(name, value)?;
                }
                "ALL" => self.disp = Disp::All,
                "FIX" => self.disp = Disp::Fix(Self::digits_arg(&toks, &mut i, "FIX")?),
                "SCI" => self.disp = Disp::Sci(Self::digits_arg(&toks, &mut i, "SCI")?),
                "ENG" => self.disp = Disp::Eng(Self::digits_arg(&toks, &mut i, "ENG")?),
                "STO" => {
                    let n = Self::name_arg(&toks, &mut i, "STO")?;
                    self.store(n, self.stack[0].clone())?;
                }
                "RCL" => {
                    let n = Self::name_arg(&toks, &mut i, "RCL")?;
                    let v = self.var(&n)?;
                    self.push_value(v);
                }
                "CLV" => {
                    let n = Self::name_arg(&toks, &mut i, "CLV")?;
                    self.var(&n)?;
                    self.vars.remove(&n);
                }
                "STO+" | "STO-" | "STO*" | "STO/" => {
                    let op = w.chars().nth(3).unwrap_or('+');
                    let n = Self::name_arg(&toks, &mut i, &w)?;
                    let v = N::arith(op, &self.var(&n)?, &self.stack[0])?;
                    self.store(n, v)?;
                }
                "RCL+" | "RCL-" | "RCL*" | "RCL/" => {
                    let op = w.chars().nth(3).unwrap_or('+');
                    let n = Self::name_arg(&toks, &mut i, &w)?;
                    let v = self.var(&n)?;
                    let r = N::arith(op, &self.stack[0], &v)?;
                    self.apply_unary(r);
                }
                _ => {
                    if let Some(value) = N::binary(&w, &self.stack[1], &self.stack[0]) {
                        self.apply_binary(value?, !matches!(w.as_str(), "%" | "%CH"));
                        continue;
                    }
                    if let Some(value) = N::unary(&w, &self.stack[0], self.angle) {
                        self.apply_unary(value?);
                        continue;
                    }
                    return Err(RpnError::new(
                        "RPN-100",
                        format!("Unknown token '{}'. Numbers, operators and HP-42S names such as ENTER, SIN, STO are accepted.", t.text),
                    ));
                }
            }
        }
        Ok(())
    }
}
