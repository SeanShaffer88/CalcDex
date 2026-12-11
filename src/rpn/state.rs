//! Versioned, atomic state file for the RPN session.
//! Format (text, `schema_version=1`): angle, disp, lift, stack, lastx, var lines.

use super::display::Disp;
use super::number::RpnNumber;
use super::{Angle, RpnError, Session, MAX_VARS};
use crate::paths::{atomic_write, data_file};
use std::fmt::Write;
use std::io::Read;

pub const STATE_SCHEMA_VERSION: u32 = 1;
const MAX_STATE_BYTES: usize = 8 * 1024 * 1024;

pub fn valid_state_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 32
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

pub fn state_file_name(name: &str) -> String {
    number_file_name::<f64>(name)
}

fn number_file_name<N: RpnNumber>(name: &str) -> String {
    format!("rpn-{name}{}", N::STATE_SUFFIX)
}

pub fn serialize(s: &Session) -> String {
    serialize_number(s)
}

fn serialize_number<N: RpnNumber>(s: &Session<N>) -> String {
    let mut out = format!("schema_version={}\n", N::STATE_SCHEMA);
    if N::MODE != "binary" {
        out.push_str(&format!("number_mode={}\n", N::MODE));
    }
    out.push_str(&format!("angle={}\n", s.angle.label()));
    out.push_str(&format!("disp={}\n", s.disp.to_file()));
    out.push_str(&format!("lift={}\n", u8::from(s.lift)));
    if N::TYPED {
        out.push_str(&format!("polar={}\nalpha=", u8::from(s.polar)));
        for byte in s.alpha.bytes() {
            let _ = write!(out, "{byte:02x}");
        }
        out.push('\n');
    }
    let stack = s.stack.each_ref().map(N::state_text).join("|");
    out.push_str(&format!("stack={stack}\n"));
    out.push_str(&format!("lastx={}\n", s.lastx.state_text()));
    for (k, v) in &s.vars {
        out.push_str(&format!("var={k}|{}\n", v.state_text()));
    }
    out
}

pub enum ParseOutcome<N = f64> {
    Ok(Box<Session<N>>),
    /// Written by a newer CalcDex: must not be overwritten.
    Newer(u32),
    Bad(String),
}

fn num<N: RpnNumber>(s: &str) -> Option<N> {
    N::parse_state(s)
}

pub fn parse(text: &str) -> ParseOutcome {
    parse_number_state(text)
}

fn parse_number_state<N: RpnNumber>(text: &str) -> ParseOutcome<N> {
    if text.len() > MAX_STATE_BYTES {
        return ParseOutcome::Bad("state file is too large".into());
    }
    // Check the schema before reading any values. A future writer may use
    // fields the current parser cannot interpret and must not overwrite.
    let version = match text
        .lines()
        .find_map(|line| line.strip_prefix("schema_version="))
    {
        Some(value) => match value.trim_end_matches('\r').parse::<u32>() {
            Ok(n) if n > N::STATE_SCHEMA => return ParseOutcome::Newer(n),
            Ok(n) if n == STATE_SCHEMA_VERSION || n == N::STATE_SCHEMA => n,
            _ => return ParseOutcome::Bad("bad schema_version".into()),
        },
        None => return ParseOutcome::Bad("no schema_version line".into()),
    };
    let mut s = Session::with_number();
    let mut seen_schema = false;
    let mut seen_stack = false;
    let mut seen_mode = false;
    for (i, line) in text.lines().enumerate() {
        let line = line.trim_end_matches('\r');
        if line.is_empty() {
            continue;
        }
        let Some((k, v)) = line.split_once('=') else {
            return ParseOutcome::Bad(format!("line {} has no '='", i + 1));
        };
        match k {
            "schema_version" if !seen_schema && v.parse() == Ok(version) => seen_schema = true,
            "schema_version" => return ParseOutcome::Bad("repeated or bad schema_version".into()),
            "number_mode" if !seen_mode && v == N::MODE => seen_mode = true,
            "number_mode" => return ParseOutcome::Bad("wrong number mode".into()),
            "angle" => match Angle::from_label(v) {
                Some(a) => s.angle = a,
                None => return ParseOutcome::Bad(format!("bad angle '{v}'")),
            },
            "disp" => match Disp::from_file(v) {
                Some(d) => s.disp = d,
                None => return ParseOutcome::Bad(format!("bad disp '{v}'")),
            },
            "lift" => s.lift = v == "1",
            "polar" if N::TYPED => match v {
                "0" => s.polar = false,
                "1" => s.polar = true,
                _ => return ParseOutcome::Bad("bad coordinate mode".into()),
            },
            "alpha" if N::TYPED => {
                if v.len() > super::MAX_ALPHA * 2
                    || v.len() % 2 != 0
                    || !v.bytes().all(|b| b.is_ascii_hexdigit())
                {
                    return ParseOutcome::Bad("bad ALPHA text".into());
                }
                let bytes = (0..v.len())
                    .step_by(2)
                    .map(|i| u8::from_str_radix(&v[i..i + 2], 16))
                    .collect::<Result<Vec<_>, _>>();
                s.alpha = match bytes.ok().and_then(|bytes| String::from_utf8(bytes).ok()) {
                    Some(text) => text,
                    None => return ParseOutcome::Bad("bad ALPHA text".into()),
                };
            }
            "stack" => {
                let parts: Vec<&str> = v.split('|').collect();
                if parts.len() != 4 {
                    return ParseOutcome::Bad("stack needs 4 values".into());
                }
                for (j, p) in parts.iter().enumerate() {
                    match num(p) {
                        Some(x) => s.stack[j] = x,
                        None => return ParseOutcome::Bad(format!("bad stack value '{p}'")),
                    }
                }
                seen_stack = true;
            }
            "lastx" => match num(v) {
                Some(x) => s.lastx = x,
                None => return ParseOutcome::Bad("bad lastx".into()),
            },
            "var" => {
                let Some((name, val)) = v.rsplit_once('|') else {
                    return ParseOutcome::Bad("var line needs name|value".into());
                };
                let Some(x) = num(val) else {
                    return ParseOutcome::Bad(format!("bad value for variable '{name}'"));
                };
                if !super::valid_var_name(name) || s.vars.len() >= MAX_VARS {
                    return ParseOutcome::Bad(format!("bad variable '{name}'"));
                }
                s.vars.insert(name.to_string(), x);
            }
            _ => {} // unknown keys from a same-version writer are ignored
        }
    }
    if !seen_stack {
        return ParseOutcome::Bad("no stack line".into());
    }
    if N::MODE == "decimal" && !seen_mode {
        return ParseOutcome::Bad("missing decimal mode".into());
    }
    ParseOutcome::Ok(Box::new(s))
}

pub struct Loaded<N = f64> {
    pub session: Session<N>,
    pub note: Option<String>,
    /// True when the file must not be written back (newer version).
    pub read_only: bool,
}

/// Load named state from the data folder. Missing file = fresh
/// session. Unparseable file is quarantined (renamed `.bad`), never
/// silently reset.
pub fn load(name: &str) -> Result<Loaded, RpnError> {
    load_number(name)
}

pub fn load_number<N: RpnNumber>(name: &str) -> Result<Loaded<N>, RpnError> {
    if !valid_state_name(name) {
        return Err(RpnError::new(
            "RPN-106",
            "State names use letters, digits, '_' and '-' (max 32).",
        ));
    }
    let path = data_file(&number_file_name::<N>(name));
    let file = match std::fs::File::open(&path) {
        Ok(file) => file,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return Ok(Loaded {
                session: Session::with_number(),
                note: None,
                read_only: false,
            })
        }
        Err(e) => {
            return Err(RpnError::new(
                "RPN-107",
                format!("Cannot read state '{name}': {e}"),
            ))
        }
    };
    let mut text = String::new();
    file.take(MAX_STATE_BYTES as u64 + 1)
        .read_to_string(&mut text)
        .map_err(|error| {
            RpnError::new("RPN-107", format!("Cannot read state '{name}': {error}"))
        })?;
    if text.len() > MAX_STATE_BYTES {
        return Err(RpnError::new(
            "RPN-107",
            format!("State '{name}' is too large to read. The file was not changed."),
        ));
    }
    match parse_number_state(&text) {
        ParseOutcome::Ok(s) => Ok(Loaded {
            session: *s,
            note: None,
            read_only: false,
        }),
        ParseOutcome::Newer(n) => Ok(Loaded {
            session: Session::with_number(),
            note: Some(format!(
                "State '{name}' was written by a newer CalcDex (schema {n}); using defaults and not overwriting it."
            )),
            read_only: true,
        }),
        ParseOutcome::Bad(why) => {
            let bad = path.with_extension("txt.bad");
            let moved = !bad.exists() && std::fs::rename(&path, &bad).is_ok();
            Ok(Loaded {
                session: Session::with_number(),
                note: Some(format!(
                    "State '{name}' could not be read ({why}); {} Starting fresh.",
                    if moved {
                        "the file was kept as a .bad copy."
                    } else {
                        "it could not be moved aside."
                    }
                )),
                read_only: !moved,
            })
        }
    }
}

pub fn save(name: &str, s: &Session) -> Result<(), RpnError> {
    save_number(name, s)
}

pub fn save_number<N: RpnNumber>(name: &str, s: &Session<N>) -> Result<(), RpnError> {
    if !valid_state_name(name) {
        return Err(RpnError::new(
            "RPN-106",
            "State names use letters, digits, '_' and '-' (max 32).",
        ));
    }
    atomic_write(
        &data_file(&number_file_name::<N>(name)),
        serialize_number(s).as_bytes(),
    )
    .map_err(|e| RpnError::new("RPN-107", format!("Cannot save state '{name}': {e}")))
}
