//! Typed-register behavior from the HP-42S manual and Free42 public docs.

use calcdex::rpn::{dec::Dec, number::RpnNumber, value::Value, Session};

fn run<N: RpnNumber>(line: &str) -> Session<Value<N>> {
    let mut s = Session::with_number();
    s.exec_line(line)
        .unwrap_or_else(|error| panic!("{line}: {error}"));
    s
}

#[test]
fn complex_stack_round_trips_rectangular_and_polar() {
    assert_eq!(run::<f64>("3 4 COMPLEX 2 * ALL").display_x(), "(6, 8)");
    assert_eq!(run::<f64>("3 4 COMPLEX SQRT ALL").display_x(), "(2, 1)");
    assert_eq!(
        run::<f64>("3 4 COMPLEX COMPLEX ALL").stack_text(),
        "T: 0\nZ: 0\nY: 3\nX: 4"
    );
    assert_eq!(
        run::<Dec>("0.1 0.2 COMPLEX 0.2 0.1 COMPLEX + ALL").display_x(),
        "(0.3, 0.3)"
    );
    assert_eq!(run::<Dec>("-4 SQRT ALL").display_x(), "(0, 2)");
    // HP-42S Owner's Manual, chapter 6, three-vector example.
    for displayed in [
        run::<f64>("POLAR 185 62 COMPLEX 170 143 COMPLEX + 100 261 COMPLEX +").display_x(),
        run::<Dec>("POLAR 185 62 COMPLEX 170 143 COMPLEX + 100 261 COMPLEX +").display_x(),
    ] {
        assert_eq!(displayed, "178.9372 \u{2220} 111.1489");
    }
}

#[test]
fn typed_values_in_lists_keep_shape_and_report_bad_types() {
    let line = "NEWLIST 1 APPEND 2 APPEND 3 APPEND 2 * ALL";
    assert_eq!(run::<Dec>(line).display_x(), "[2, 4, 6]");
    assert_eq!(
        run::<f64>("NEWLIST NEWLIST 3 APPEND APPEND ALL").display_x(),
        "[[3]]"
    );
    assert_eq!(
        run::<f64>("NEWLIST 1 APPEND NEWLIST 2 APPEND EXTEND ALL").display_x(),
        "[1, 2]"
    );
    assert_eq!(run::<f64>("\"a|b\" REV").display_x(), "b|a");
    assert_eq!(run::<f64>("1 2 3 3 ->LIST ALL").display_x(), "[1, 2, 3]");
    assert_eq!(
        run::<f64>("1 2 3 3 ->LIST LIST-> ALL").stack_text(),
        "T: 1\nZ: 2\nY: 3\nX: 3"
    );
    assert_eq!(
        run::<f64>("ALPHA \"abcdefgh\" ASTO label CLA ARCL label ALENG ALL").display_x(),
        "6"
    );
    let mut s = run::<f64>("NEWLIST 2 APPEND 3");
    let before = s.to_json();
    assert_eq!(s.exec_line("COMPLEX").unwrap_err().code, "RPN-102");
    assert_eq!(s.to_json(), before);
}

#[test]
fn real_cli_reopens_typed_values_without_changing_the_numeric_state() {
    use std::process::Command;

    let temp = std::env::temp_dir().join(format!("calcdex-rpn-p3-{}", std::process::id()));
    std::fs::create_dir(&temp).unwrap();
    struct Fixture(std::path::PathBuf);
    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
    let temp = Fixture(temp);
    let legacy = temp.0.join("rpn-example.txt");
    let original = b"schema_version=1\nstack=8|0|0|0\n";
    std::fs::write(&legacy, original).unwrap();
    let run_cli = |line| {
        let output = Command::new(env!("CARGO_BIN_EXE_CalcDex"))
            .args([
                "rpn",
                "--typed",
                "--number-mode",
                "decimal",
                "--state",
                "example",
                "--json",
                line,
            ])
            .env("CALCDEX_DATA_DIR", &temp.0)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        String::from_utf8(output.stdout).unwrap()
    };
    run_cli("ALPHA \"notes|label\" NEWLIST \"name|value\" APPEND 3 4 COMPLEX APPEND STO A ALL");
    let read_back = run_cli("RCL A");
    assert!(
        read_back.contains(r#""x":"[name|value, (3, 4)]""#),
        "{read_back}"
    );
    assert!(
        read_back.contains(r#""alpha":"notes|label""#),
        "{read_back}"
    );
    assert_eq!(std::fs::read(&legacy).unwrap(), original);
    assert!(
        read_back.contains(r#""type":"complex","real":"3e0","imaginary":"4e0""#),
        "{read_back}"
    );
}
