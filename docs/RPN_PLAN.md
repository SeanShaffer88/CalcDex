# RPN / Programmable Mode — Architecture & UX Plan

Status: P1 is in the 0.10.6 release. The development branch adds
P2 decimal, the P3 typed stack, and P4 matrices. P5–P13 are open; no full
HP-42S or Plus42 compatibility claim is made.
Decision: scope (b) — an HP-42S-compatible RPN/programmable mode
inside CalcDex, then the Plus42-style extras. Recorded in DECISIONS.md.

## Goal
Offer the functionality of Free42 (HP-42S simulator) and Plus42
(Free42 + algebraic equations, units, directories, TVM, plotting)
as a new **RPN** mode of CalcDex, alongside the 316 registry
calculators. Targets: HP-42S program compatibility and Plus42
feature coverage, claimed only as far as tests prove.

## Clean-room rule
Free42/Plus42 are GPLv2. CalcDex is MIT. No Free42/Plus42 source is
read, copied or translated. Behaviour comes from the published
HP-42S Owner's Manual, HP-42S Programming Examples, the Free42 /
Plus42 public documentation pages, and black-box comparison of
program results. Test programs must be public-domain or written
here. Any contributor who has read Free42 source is asked to say so
in the PR.

## Why a new engine
The registry signature `Fn(&[f64]) -> Result<String,String>` is
stateless, scalar and f64-only. The RPN machine is stateful (stack,
registers, programs, flags) and typed (real, complex, string,
matrix, list, later unit/equation). It lives beside the registry:

```
src/rpn/
  mod.rs       public API: Session, Key/Op dispatch, text front end
  num.rs       Num (real) — f64-backed first, 34-digit decimal later
  value.rs     enum Value { Real, Complex, Str, Matrix, List, ... }
  stack.rs     4-level stack + LASTX, optional growing "big stack"
  ops/         one file per family: arith, trig, stats, base, time,
               matrix, complex, string, list, flags, control
  display.rs   FIX/SCI/ENG/ALL, RDX./RDX, separators, base views
  prog.rs      program memory, labels, listing parse/print
  run.rs       interpreter: GTO/XEQ/RTN, flags, local vars, SST/BST
  solve.rs     SOLVE, integrator (programmable + equation based)
  state.rs     versioned state file, atomic save, import/export
  eqn.rs       (Plus42 phase) equation parser/evaluator
  units.rs     (Plus42 phase) attached units
```

`src/main.rs` stays shell-only. The registry is untouched except for
one new text entry point, `run_rpn(session, line)`, so the window
and CLI share one dispatch (AGENTS.md invariant).

## Invariants (inherit AGENTS.md)
- No `unwrap()`/`expect()` on user input or file content; every
  error is a plain-words message with a stable code.
- State, programs and settings live under `data/`, versioned
  (`schema_version`), written atomically, with a migration fixture
  for every bump. Unparseable state is quarantined, never reset.
- Interpreter is bounded: step/time limit with a cancel check
  (abort < 50 ms), recursion depth cap, memory cap.
- Offline, zero telemetry, idle RAM < 40 MB, UI thread < 16 ms
  (long programs run on a worker thread).
- Every capability reachable from the CLI.

## CLI surface
```
CalcDex rpn "2 3 + 4 *"            one-shot, prints X (and stack with --stack)
CalcDex rpn --state NAME ...       use/save a named state
CalcDex rpn --number-mode decimal "0.1 0.2 + ALL"
CalcDex rpn --typed "3 4 COMPLEX ABS"
CalcDex rpn --json ...             machine-readable result
```
Binary is the default. Named decimal states use `rpn-NAME.decimal.txt`,
so a binary state with the same name stays readable by older CalcDex.
`ALL` shows up to 34 significant digits in decimal mode. Program
listing input, export, and execution below are planned for P5; they
are not available yet.

Input tokens: numbers (incl. `1.5e-3`), HP-42S mnemonics (`ENTER`,
`STO 01`, `RCL "A"`). Program tokens such as `XEQ "NAME"`
and `PRGM` lines are part of P5.

### Typed stack (P3)

- `--typed` enables complex numbers, text, and lists. It works with
  either number mode. Numeric-only invocations and state files do not change.
- Enter real and imaginary parts, then `COMPLEX`. Use `RECT` or `POLAR`
  for the presentation and the interpretation of new pairs. The core
  supports addition, subtraction, multiplication, division, square,
  square root, reciprocal, conjugate, magnitude and component extraction.
  Complex powers, logarithms and trigonometry are not implemented.
- Quoted text is a stack value. `ALPHA "label"` sets the text register;
  `ASTO name` stores its first six characters, `ARCL name` appends
  a stored value, `ALENG` gives the length, and `CLA` clears it.
- Create a list with `NEWLIST` or `->LIST`. Append or join items
  with `APPEND` and `EXTEND`. Use `LENGTH` and `REV` on lists
  or text. Basic arithmetic works on numeric items. The four-level
  stack can pack or unpack three items with `->LIST` or `LIST->`;
  larger lists use append operations. The current list and text limits
  are safety bounds, not hardware or simulator parity claims.
- Named typed stacks use `rpn-NAME.typed.txt` or
  `rpn-NAME.typed-decimal.txt`. JSON keeps the display strings and adds
  exact values in `values`, including both complex components and
  each list item. The native window remains planned under P9.

Clean-room behavior sources: the published [HP-42S Owner’s Manual](https://literature.hpcalc.org/items/929),
chapter 6, and the [public Free42 feature documentation](https://thomasokken.com/free42/).

### Matrices (P4)

Use `--typed` with either number engine. The four-level stack uses
the following command inputs:

| Command | Stack inputs, oldest first |
|---|---|
| `NEWMAT` | Row count, column count |
| `GETMI name` | Row, column. Pushes the stored cell. |
| `PUTMI name` | Row, column, real or complex value. Changes the named matrix without popping arguments. |
| `MSWAPROW name` | First row, second row |
| `MSCALEROW name` | Row, multiplier |
| `MADDROW name` | Source row, destination row, multiplier |
| `TRANS`, `DET`, `INVRT` | Matrix in X |
| `MSOLVE` | Coefficient matrix, right-hand-side matrix |

Rows and columns start at 1. Matrices have up to 8 rows and 8 columns.
Arithmetic supports same-size addition/subtraction, matrix multiplication,
and scalar multiplication/division. A singular matrix has no inverse or
unique solution. The solver also refuses a pivot too small relative
to the input to report a reliable answer.

`--json` includes dimensions and exact scalar entries in row order.
Typed schema 2 can read typed schema 1. Older numeric state files stay
unchanged. Named matrices and row commands are covered by the real CLI;
no matrix editor window or compatibility with every source command is claimed.

## Numbers
- Phase 1: `Num` wraps f64 (Free42 "Binary" equivalent). Documented
  difference: 0.1 inexact.
- P2: the same stack machine can use pure-Rust, finite 34-digit
  decimal numbers. It uses round-to-nearest with ties to even for
  numerical results, supports a largest leading exponent of 6144,
  and rounds below the smallest nonzero magnitude of 1E-6176.
  This is not a decimal128 interchange format; it does not expose
  infinities, NaNs, signed zeros, or status bits.
- Transcendental operations use extra digits and independent
  high-precision reference vectors. Correct rounding for every
  input is not claimed. Very large radian angles are rejected if
  the engine cannot reduce them accurately. Binary remains
  available through the same command.

## Phases (each = one PR, full gate green before merge)
| # | Scope | Done when |
|---|---|---|
| P1 | RPN core: stack, LASTX, entry, arithmetic and scientific functions, STO/RCL + named variables, FIX/SCI/ENG/ALL, `rpn` CLI | HP-42S manual chapter 2–3 examples pass |
| P2 | 34-digit decimal, binary/decimal switch | independent arithmetic and scientific vectors, exact 0.1 + 0.2, both modes from the executable, separate state round trips, and boundary/overflow tests |
| P3 | Complex (rect/polar), strings/ALPHA, lists | independent rectangular/polar examples; typed values survive stack, variables, and state; bad types preserve the stack |
| P4 | Matrices: edit, inverse, det, transpose, row ops, linear solve, complex matrices | known answers for real and complex cases, plus singular and size-limit errors |
| P5 | Programming: memory, labels, GTO/XEQ/RTN, tests, flags, loops (ISG/DSE), local vars (LSTO), SST/BST, listing import/export + clipboard | original or public-domain listings round trip; examples reach expected outputs; bounded loop, recursion and cancel tests |
| P6 | Numerical SOLVE and integrator (programmable) | reference roots/areas pass through program input; invalid domains and nonconvergence are explicit |
| P7 | Statistics (Σ+, regressions, forecasts), BASE (word size, bit ops), time/date functions | known answers, word-size and sign boundaries, date bounds 1582-10-15..4320-09-10 |
| P8 | State files, states manager, full copy/paste formats (scalars, matrices tab-delimited, programs) | state and clipboard round trips; old-version migration, new-version refusal, and corrupt file preservation |
| P9 | GUI: keypad + display + program view + variables, as a mode on the mode rail | approved wireframe before implementation; native Windows keyboard, visual, and accessible-control checks |
| P10 | Plus42: EQN parser/evaluator, direct+numeric solver, equation integration | equation suite with known solutions, integrals, invalid syntax, and ambiguous roots |
| P11 | Plus42: attached units + catalog, TVM/amortization, directories | independent conversion and amortization values; reject incompatible dimensions; directory save/reopen |
| P12 | Plus42: XY plotting + plot viewer, big display options | validate samples and gaps in exported points; open and resize plots on native Windows |
| P13 | Compatibility pass: corpus of 42S programs, verification matrix, docs | independent program corpus comparison; versions, deviations and unverified cases documented |

Out of scope unless asked: HP-82240 printer emulation, skin files,
accelerometer/GPS/compass, Android/iOS builds (CalcDex is
windows-x64).

## UX
- New **RPN** mode on the mode rail (same Terminal theme, radius 0,
  Cascadia Mono). Centre: display (stack levels, X highlighted,
  annunciators: RAD/DEG, FIX/SCI, shift, PRGM, flags), keypad,
  menu row (soft keys), optional program/variables panes. History
  rail shows the tape.
- Keyboard first: physical keys map to RPN keys; Enter = ENTER;
  Esc = cancel/abort program; Tab order logical; every key has a
  tooltip (action + side effects).
- Window geometry and splitters persist (already supported).
- Accessibility: focus visuals, accessible names on every key,
  contrast measured to WCAG AA, no colour-only annunciators.
- Wireframe sign-off is required before P9 (AGENTS.md gate); P1–P8
  have no UI work.

## Testing / verification
- Known-answer vectors per op; property tests for stack invariants.
- Program corpus with expected outputs (written here or
  public-domain).
- Failure drills: bad state file, truncated listing, runaway loop,
  deep recursion, huge matrix, cancel mid-run.
- Evidence labels (Verified / Partially verified / Unverified) in
  QUALITY.md; on-Windows GUI checks stay Unverified until run.

## Open questions
1. Wireframe approval (P9).
2. Decimal precision fallback acceptable per the risk note above?
3. Keep Free42-compatible `.f42` state files? Default: no — own
   versioned format, with listing import/export for programs.

## Known limitations after P1 (Unverified against real HP-42S)
- SQRT of a negative real, LN of 0 or less, etc. give Invalid Data;
  real hardware/Free42 may return complex results. Revisit in P3.
- `0 0 Y^X` returns 1 (IEEE); hardware behaviour not checked.
- `MOD` with divisor 0 is an error here; hardware not checked.
- ENG n shows n+1 significant digits and no trailing point
  (`12E-3`); the HP-42S look may differ.
- No registers 00-99 limit, no SIZE, no complex/strings/matrices yet.
- Behaviour checked only by this repo's tests, not by running an
  HP-42S or Free42.
