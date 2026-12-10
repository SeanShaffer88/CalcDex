//! v0.10.0 unit-aware expressions: the Quantity evaluator in
//! src/rigour.rs. Every case from the Phase 1 corpus
//! (goals/calcdex/briefs/unit-expression-corpus.md) is a test
//! here, with the expected value cross-checked against
//! Numbat 1.24.0. Display follows the settled rule (SEAN,
//! 2026-12-09): SI coherent result by default, `-> <unit>`
//! converts. Where Numbat displays a different (equal) unit,
//! the corpus records it; these tests assert the CalcDex
//! display.

use calcdex::rigour::{eval_expression_quantity, has_units, AngleMode};
use calcdex::{find_calc, run_text_calc};

fn q(src: &str) -> (f64, String) {
    let o = eval_expression_quantity(src, AngleMode::Degrees)
        .unwrap_or_else(|e| panic!("'{src}' should evaluate: {e}"));
    (o.value, o.unit)
}

fn approx(a: f64, b: f64) -> bool {
    (a - b).abs() <= b.abs().max(1.0) * 1e-9
}

fn valid(src: &str, want_v: f64, want_u: &str) {
    let (v, u) = q(src);
    assert!(approx(v, want_v), "'{src}': value {v} != {want_v}");
    assert_eq!(u, want_u, "'{src}': unit");
}

fn invalid(src: &str, needles: &[&str]) {
    let e = err_of(eval_expression_quantity(src, AngleMode::Degrees), src);
    for n in needles {
        assert!(e.contains(n), "'{src}': error '{e}' should mention '{n}'");
    }
}

fn err_of<T>(r: Result<T, String>, src: &str) -> String {
    match r {
        Ok(_) => panic!("'{src}' should be refused"),
        Err(e) => e,
    }
}

// ---------- valid corpus cases ----------

#[test]
fn corpus_valid_cases() {
    valid("5 m + 3 m", 8.0, "m"); // V01
    valid("5 m + 50 cm", 5.5, "m"); // V02 (Numbat displays 550 cm; value agrees)
    valid("10 km - 400 m", 9600.0, "m"); // V03
    valid("3 kg - 500 g", 2.5, "kg"); // V04 (Numbat displays 2500 g)
    valid("2 h + 30 min", 9000.0, "s"); // V05 (Numbat displays 150 min)
    valid("5 m * 3 m", 15.0, "m^2"); // V06
    valid("2 * 3 m", 6.0, "m"); // V07
    valid("12 m / 3 s", 4.0, "m/s"); // V08
    valid("60 mi / 2 h", 13.4112, "m/s"); // V09 (Numbat displays 30 mi/h)
    valid("60 mi / 2 h -> km/h", 48.28032, "km/h"); // V10
    valid("5 ft + 9 in -> cm", 175.26, "cm"); // V11
    valid("10 m/s -> km/h", 36.0, "km/h"); // V12
    valid("(2 m + 3 m) * 4 m", 20.0, "m^2"); // V13
    valid("9.8 m/s^2 * 2 s", 19.6, "m/s"); // V14
    valid("5 kg * 9.8 m/s^2", 49.0, "kg\u{b7}m/s^2"); // V15 (Numbat names it 49 N)
    valid("100 kg / (2 m^3)", 50.0, "kg/m^3"); // V16
    valid("sqrt(16 m^2)", 4.0, "m"); // V17
    valid("sqrt(9)", 3.0, ""); // V18
    valid("(5 m)^2", 25.0, "m^2"); // V19
    valid("2^3", 8.0, ""); // V20
    valid("10 m / 2 m", 5.0, ""); // V21
    valid("1 kWh -> J", 3_600_000.0, "j"); // V22 (unit text is the typed name, lowercased)
    valid("sin(90 deg)", 1.0, ""); // V23
    valid("1 atm -> Pa", 101_325.0, "pa"); // V24 (typed name, lowercased)
    valid("50 Hz * 2 s", 100.0, ""); // V25
                                     // V26: the corpus hand value names the ohm; the v1 display
                                     // is the coherent built string (spec section 12).
    valid("12 V / 3 A", 4.0, "kg\u{b7}m^2/(s^3\u{b7}A^2)");
    valid("2 km / 500 m", 4.0, ""); // V27
    valid("3 m + 2 m * 2", 7.0, "m"); // V28
    valid("-5 m + 8 m", 3.0, "m"); // V29
    valid("abs(-5 m)", 5.0, "m"); // V30
    valid("1 week -> h", 168.0, "h"); // V31
    valid("20 \u{b0}C -> \u{b0}F", 68.0, "\u{b0}F"); // V32
                                                     // V33: unit text is the typed name as the tokenizer reads
                                                     // it (lowercased), so mL displays as ml; the value agrees.
    valid("1 L + 500 mL -> mL", 1500.0, "ml");
    valid("c * 1 s -> km", 299_792.458, "km"); // V34 (CalcDex name for the constant is c)
    valid("9.8 m/s^2 * 5 kg * 2 m -> J", 98.0, "j"); // V35
}

// ---------- must-reject corpus cases ----------

#[test]
fn corpus_invalid_cases() {
    invalid("5 m + 2 s", &["length", "time"]); // I01
    invalid("3 kg - 1 m", &["mass", "length"]); // I02
    invalid("sin(5 m)", &["sin", "length"]); // I03
    invalid("(5 m)^(2 s)", &["exponent", "time"]); // I04
    invalid("5 m + 2", &["plain number", "length"]); // I05
    invalid("ln(5 m)", &["ln", "length"]); // I06
    invalid("exp(3 kg)", &["exp", "mass"]); // I07
    invalid("60 mi / 2 h -> kg", &["speed", "mass"]); // I08
                                                      // I09: Numbat ACCEPTS sqrt(5 m) with a fractional
                                                      // dimension. CalcDex v1 rejects it (integer dimension
                                                      // vector; sqrt needs even exponents). SEAN picked the
                                                      // spec rule at Phase 2 (DECISIONS.md records it).
    invalid("sqrt(5 m)", &["sqrt", "even"]); // I09
    invalid("10 m / (2 s + 3 kg)", &["time", "mass"]); // I10
    invalid("5 m -> s", &["length", "time"]); // I11
}

// ---------- rules around the corpus ----------

#[test]
fn detection_routes_only_unit_expressions() {
    assert!(has_units("60 mi / 2 h"));
    assert!(has_units("60 mi / 2 h -> km/h"));
    assert!(has_units("20 \u{b0}C -> \u{b0}F"));
    assert!(!has_units("2*(3+4)^2"));
    assert!(!has_units("sin(30) + sqrt(16)"));
    assert!(!has_units("2^3^2"));
}

#[test]
fn codata_constants_carry_dimensions() {
    // The photon example from the constants library: h*c/lambda
    // is an energy. 500 nm needs the nm unit added in v0.10.0.
    let (v, u) = q("h*c/500 nm");
    assert!(approx(v, 3.972891714e-19), "photon energy {v}");
    assert_eq!(u, "kg\u{b7}m^2/s^2");
    // c alone is a speed.
    valid("c -> km/h", 1_079_252_848.8, "km/h");
}

#[test]
fn temperature_rules() {
    valid("20 degC -> degF", 68.0, "\u{b0}F");
    valid("0 \u{b0}C -> K", 273.15, "K");
    valid("-40 \u{b0}C -> \u{b0}F", -40.0, "\u{b0}F");
    // A lone temperature with no target shows in its own scale.
    valid("20 \u{b0}C", 20.0, "\u{b0}C");
    // Arithmetic on a temperature is refused.
    invalid("20 \u{b0}C + 5 \u{b0}C", &["Temperatures cannot"]);
    invalid("20 \u{b0}C * 2", &["Temperatures cannot"]);
    invalid("20 \u{b0}C -> m", &["temperature", "length"]);
}

#[test]
fn angle_rules() {
    // An angle quantity ignores the angle mode: the unit
    // states the scale.
    let o = eval_expression_quantity("sin(90 deg)", AngleMode::Radians)
        .unwrap_or_else(|e| panic!("sin(90 deg) in radians mode: {e}"));
    assert!(approx(o.value, 1.0));
    // Angle plus length is a mismatch.
    invalid("5 m + 90 deg", &["length", "angle"]);
    // Angle plus a plain number is refused in v1 (strict rule).
    invalid("90 deg + 2", &["plain number", "angle"]);
    // asin answers an angle, displayed per the angle mode.
    valid("asin(1)", 90.0, "deg");
    let o = eval_expression_quantity("asin(1)", AngleMode::Radians)
        .unwrap_or_else(|e| panic!("asin(1): {e}"));
    assert!(approx(o.value, std::f64::consts::FRAC_PI_2));
    assert_eq!(o.unit, "rad");
}

#[test]
fn power_rules() {
    // A 1/2 power works when every unit power is even.
    valid("(25 m^2)^(1/2)", 5.0, "m");
    valid("(5 m)^3", 125.0, "m^3");
    valid("(5 m)^-1", 0.2, "1/m");
    // A 1/2 power on an odd unit power is refused (I09 rule).
    invalid("(5 m)^(1/2)", &["1/2", "even"]);
    // A non-whole, non-half power on a quantity is refused.
    invalid("(5 m)^(1/3)", &["whole-number power"]);
}

#[test]
fn grammar_edges() {
    // A unit after a bracket is not a quantity atom in v1.
    invalid("(2+3) m", &["more input follows"]);
    // Juxtaposition is number-then-unit only.
    invalid("2 (3 m)", &["more input follows"]);
    // Unknown units teach.
    invalid("5 blarg", &["not a unit"]);
    // Division by zero keeps the current wording.
    invalid("5 m / 0 s", &["Division by zero"]);
    // Units and uncertainties do not mix.
    invalid("10 \u{b1} 0.2 m", &["mixes an uncertainty"]);
    // A dimensioned exponent is refused.
    invalid("(5 m)^(2 s)", &["exponent must be a plain number"]);
}

#[test]
fn calc_level_output_and_old_paths() {
    // The registry path (window + CLI share it) formats the
    // quantity result with its unit and working steps.
    let out = run_text_calc("expression-calculator", "60 mi / 2 h -> km/h", true)
        .unwrap_or_else(|e| panic!("calc run: {e}"));
    assert!(out.contains("Result: 48.28032 km/h."), "output: {out}");
    assert!(out.contains("Unit working:"), "output: {out}");
    // The mismatch error reaches the user through the calc.
    let e = err_of(
        run_text_calc("expression-calculator", "5 m + 2 s", true),
        "5 m + 2 s",
    );
    assert!(e.contains("length") && e.contains("time"), "error: {e}");
    // Mixed uncertainty + unit is refused at calc level too.
    let e = err_of(
        run_text_calc("expression-calculator", "10 \u{b1} 0.2 m", true),
        "10 \u{b1} 0.2 m",
    );
    assert!(e.contains("mixes an uncertainty"), "error: {e}");
    // Plain expressions keep the old output shape.
    let out = run_text_calc("expression-calculator", "2*(3+4)^2", true)
        .unwrap_or_else(|e| panic!("plain run: {e}"));
    assert!(out.contains("Result: 98."), "output: {out}");
    assert!(!out.contains("Unit working:"), "output: {out}");
    // The calculator is registered under its known id.
    assert!(find_calc("expression-calculator").is_some());
}
