//! Acceptance checks for the shared stack and the public decimal command.

use calcdex::rpn::{dec::Dec, Session};
use std::path::PathBuf;
use std::process::{Command, Output};

fn decimal(line: &str) -> String {
    let mut session = Session::<Dec>::with_number();
    session.exec_line(line).unwrap();
    session.display_x()
}

#[test]
fn decimal_stack_never_round_trips_through_binary() {
    assert_eq!(decimal("0.1 0.2 + ALL"), "0.3");
    assert_eq!(decimal("1 3 / ALL"), "0.3333333333333333333333333333333333");
    assert_eq!(
        decimal("1.234567890123456789012345678901234 0.000000000000000000000000000000001 + ALL"),
        "1.234567890123456789012345678901235"
    );
    assert_eq!(decimal("1e6144 ALL"), "1E6144");
    assert_eq!(decimal("1e-6176 ALL"), "1E-6176");
    assert_eq!(decimal("5e-6177 ALL"), "0");
    assert_eq!(decimal("6e-6177 ALL"), "1E-6176");
    assert_eq!(decimal("1e-6176 2 / ALL"), "0");
    assert_eq!(decimal("3e-6176 2 / ALL"), "2E-6176");
    assert_eq!(decimal("1e-6176 1e6144 / ALL"), "0");
}

#[test]
fn decimal_uses_the_shared_stack_and_display() {
    for (tokens, result) in [
        ("5 ENTER 3 - ALL", "2"),
        ("0.1 STO A 0.2 STO+ A RCL A ALL", "0.3"),
        ("3 4 SQRT LASTX + ALL", "6"),
        ("2 10 Y^X ALL", "1024"),
        ("2 -3 Y^X ALL", "0.125"),
        ("9 0.5 Y^X ALL", "3"),
        ("-7 3 MOD ALL", "2"),
        ("4 1/X ALL", "0.25"),
        ("200 15 % ALL", "30"),
        ("50 60 %CH ALL", "20"),
        ("100 LOG ALL", "2"),
        ("210 3 PERM ALL", "9129120"),
        ("10 5 COMB ALL", "252"),
        ("90 SIN ALL", "1"),
        ("-90 COS ALL", "0"),
        (
            "-1e-100 SIN ALL",
            "-1.745329251994329576923690768488613E-102",
        ),
        ("GRAD 100 SIN ALL", "1"),
        ("1 ASIN ALL", "90"),
        ("RAD 0.5 SIN ALL", "0.4794255386042030002732879352155714"),
        ("-0.00001 FIX 4", "0.0000"),
        ("2 SQRT FIX 4", "1.4142"),
        ("2.5 FIX 0", "3"),
        ("1234.5678 SCI 3", "1.235E3"),
        ("12345.678 ENG 2", "12.3E3"),
    ] {
        assert_eq!(decimal(tokens), result, "{tokens}");
    }
}

#[test]
fn decimal_domain_failures_keep_the_stack() {
    let mut session = Session::<Dec>::with_number();
    for (before, op, code) in [
        ("4 0", "/", "RPN-103"),
        ("-1", "SQRT", "RPN-102"),
        ("90", "TAN", "RPN-102"),
        ("0", "LN", "RPN-102"),
        ("1e6144 10", "*", "RPN-104"),
        ("1e6144", "E^X", "RPN-104"),
        ("RAD 1e1000", "SIN", "RPN-104"),
        ("4", "1e100001", "RPN-104"),
    ] {
        session.exec_line(before).unwrap();
        let stack = session.stack.clone();
        let lastx = session.lastx.clone();
        assert_eq!(session.exec_line(op).unwrap_err().code, code, "{op}");
        assert_eq!(session.stack, stack);
        assert_eq!(session.lastx, lastx);
    }
}

struct Fixture(PathBuf);
impl Fixture {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!("calcdex-rpn-p2-{}", std::process::id()));
        std::fs::create_dir(&path).unwrap();
        Self(path)
    }
    fn run(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_CalcDex"))
            .arg("rpn")
            .args(args)
            .env("CALCDEX_DATA_DIR", &self.0)
            .output()
            .unwrap()
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn stdout(output: Output) -> String {
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap()
}

#[test]
fn real_cli_keeps_binary_state_and_persists_decimal_exactly() {
    let fixture = Fixture::new();
    let legacy = fixture.0.join("rpn-work.txt");
    let original = b"schema_version=1\nstack=2e0|3e0|0e0|0e0\nvar=A|5e0\n";
    std::fs::write(&legacy, original).unwrap();

    let output = stdout(fixture.run(&[
        "--number-mode",
        "decimal",
        "--state",
        "work",
        "--json",
        "0.1 0.2 + STO A ALL",
    ]));
    assert!(output.contains(r#""x":"0.3""#) && output.contains(r#""number_mode":"decimal""#));
    let decimal_path = fixture.0.join("rpn-work.decimal.txt");
    let saved = std::fs::read_to_string(&decimal_path).unwrap();
    assert!(saved.contains("number_mode=decimal") && saved.contains("var=A|"));
    assert_eq!(std::fs::read(&legacy).unwrap(), original);
    assert_eq!(
        stdout(fixture.run(&["--number-mode", "decimal", "--state", "work", "RCL A 0.1 +"])).trim(),
        "0.4"
    );
    assert_eq!(
        stdout(fixture.run(&["--state", "work", "--number-mode", "binary", "RCL A ALL"])).trim(),
        "5"
    );
    let output = fixture.run(&[
        "--stateless",
        "--state",
        "work",
        "--number-mode",
        "decimal",
        "--json",
        "4",
    ]);
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stdout).contains("RPN-106"));
    let future = b"schema_version=9\nstack=new_value\n";
    std::fs::write(&decimal_path, future).unwrap();
    let output = fixture.run(&["--number-mode", "decimal", "--state", "work", "4"]);
    assert!(
        output.status.success()
            && String::from_utf8_lossy(&output.stderr).contains("newer CalcDex")
    );
    assert_eq!(std::fs::read(&decimal_path).unwrap(), future);
}
