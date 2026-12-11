use calcdex::rpn::{dec::Dec, number::RpnNumber, value::Value, Session};

const A: &str = "2 2 NEWMAT STO A 1 1 4 PUTMI A 1 2 7 PUTMI A 2 1 2 PUTMI A 2 2 6 PUTMI A ";

fn matrix<N: RpnNumber>(line: &str) -> Session<Value<N>> {
    let mut session = Session::with_number();
    session
        .exec_line(line)
        .unwrap_or_else(|error| panic!("{line}: {error}"));
    session
}

#[test]
fn real_matrix_operations_match_known_results() {
    for actual in [
        matrix::<f64>(&format!("{A} RCL A INVRT")).display_x(),
        matrix::<Dec>(&format!("{A} RCL A INVRT")).display_x(),
    ] {
        assert_eq!(actual, "[[0.6000, -0.7000], [-0.2000, 0.4000]]");
    }
    let lines = [
        ("RCL A DET ALL", "10"),
        ("RCL A TRANS ALL", "[[4, 2], [7, 6]]"),
        ("RCL A RCL A * ALL", "[[30, 70], [20, 50]]"),
        (
            "2 1 NEWMAT STO B 1 1 1 PUTMI B RCL A RCL B MSOLVE",
            "[[0.6000], [-0.2000]]",
        ),
        (
            "1 2 2 MADDROW A 1 0.5 MSCALEROW A 1 2 MSWAPROW A RCL A ALL",
            "[[10, 20], [2, 3.5]]",
        ),
    ];
    for (line, expected) in lines {
        let actual = matrix::<Dec>(&format!("{A} {line}")).display_x();
        assert_eq!(actual, expected, "{line}");
    }
}

#[test]
fn complex_matrices_bound_shape_and_keep_input_on_error() {
    let a = "2 2 NEWMAT STO A 1 1 1 1 COMPLEX PUTMI A 2 2 2 PUTMI A ";
    assert_eq!(
        matrix::<Dec>(&format!("{a} RCL A DET ALL")).display_x(),
        "(2, 2)"
    );
    assert_eq!(
        matrix::<Dec>(&format!("{a} RCL A INVRT")).display_x(),
        "[[(0.5000, -0.5000), (0.0000, 0.0000)], [0.0000, 0.5000]]"
    );
    let mut singular = matrix::<f64>("2 2 NEWMAT");
    let before = singular.to_json();
    assert_eq!(singular.exec_line("INVRT").unwrap_err().code, "RPN-114");
    assert_eq!(singular.to_json(), before);
    assert_eq!(matrix::<Dec>("2 2 NEWMAT DET ALL").display_x(), "0");
    let mut near = matrix::<f64>(
        "2 2 NEWMAT STO A 1 1 1 PUTMI A 1 2 1 PUTMI A 2 1 1 PUTMI A 2 2 1.000000000000001 PUTMI A RCL A",
    );
    let near_before = near.to_json();
    assert_eq!(near.exec_line("INVRT").unwrap_err().code, "RPN-114");
    assert_eq!(near.to_json(), near_before);
    assert_eq!(
        matrix::<f64>("2 3 NEWMAT")
            .exec_line("DET")
            .unwrap_err()
            .code,
        "RPN-112"
    );
    let mut invalid = matrix::<f64>(&format!("{a} 9 1 4"));
    let before = invalid.to_json();
    assert_eq!(invalid.exec_line("PUTMI A").unwrap_err().code, "RPN-113");
    assert_eq!(invalid.to_json(), before);
    assert_eq!(invalid.exec_line("9 1 NEWMAT").unwrap_err().code, "RPN-113");
}

#[test]
fn real_cli_migrates_a_typed_v1_file_and_reopens_the_matrix() {
    use std::process::Command;
    let path = std::env::temp_dir().join(format!("calcdex-rpn-p4-{}", std::process::id()));
    std::fs::create_dir(&path).unwrap();
    struct Fixture(std::path::PathBuf);
    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
    let fixture = Fixture(path);
    let state = fixture.0.join("rpn-work.typed.txt");
    std::fs::write(&state, "schema_version=1\nstack=7|0|0|0\nvar=keep|3e0\n").unwrap();
    let run = |line| {
        let output = Command::new(env!("CARGO_BIN_EXE_CalcDex"))
            .args(["rpn", "--typed", "--state", "work", "--json", line])
            .env("CALCDEX_DATA_DIR", &fixture.0)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        String::from_utf8(output.stdout).unwrap()
    };
    run(A);
    assert!(std::fs::read_to_string(&state)
        .unwrap()
        .starts_with("schema_version=2\n"));
    let data = run("RCL A ALL");
    assert!(data.contains(r#""x":"[[4, 7], [2, 6]]""#), "{data}");
    assert!(
        data.contains(r#""type":"matrix","rows":2,"columns":2"#),
        "{data}"
    );
    let keep = run("RCL keep ALL");
    assert!(keep.contains(r#""x":"3""#), "{keep}");
    let cell = run("2 1 GETMI A ALL");
    assert!(cell.contains(r#""x":"2""#), "{cell}");
}
