# Changelog

## Unreleased

- Choose 34-digit decimal math in the RPN calculator.
  For example, 0.1 plus 0.2 gives exactly 0.3.
- Decimal and binary modes keep separate saved stacks. Existing stacks do
  not change when you use decimal mode.
- Use complex numbers, text, and lists in the RPN calculator. Save them
  without changing your existing numeric stacks.
- Build and edit matrices in the RPN calculator. Find determinants and
  inverses, or solve a set of linear equations.

## [0.10.6] - 2026-12-11

- Press Enter in Search to open the calculator with its first input ready.
- Press Enter in a number or date field to calculate.
- Press Enter in History without changing the result or saving a new
  calculation.

## [0.10.5] - 2026-12-10

- GUI-only layout patch: CalcDex now opens directly to the Expression
  Calculator with Search and Favourites still visible; History starts
  closed and no longer replaces the calculator at narrow window sizes.
- Added a TOOLS menu for Batch and classroom tools, keeping the primary
  header focused on navigation and the current calculation.
- Moved answer precision controls and worked-solution export beside the
  result, made the answer the strongest visual element, and corrected the
  proportional-versus-monospace typography split.
- Preserved the charcoal-and-green palette and all calculator and CLI
  behavior.

## [0.10.4] - 2026-12-10

- Desktop solution exports are now tied to the successful Calculate run:
  the saved inputs/expression, answer, angle mode, and custom constants stay
  together even when the expression is edited before exporting.
- Added a real Windows PortableApps old-package-to-new-package acceptance
  test that verifies settings and history survive an in-place upgrade.

## [0.10.3] - 2026-12-10

- Generic and expression Spec Checks now rerun calculators in a private
  full-precision mode, so selected and legacy checks do not depend on
  rounded display text. The normal screen, log, and export formatting is
  unchanged.
- Exported calculation records preserve formula version, angle mode, and
  custom-constant snapshots. Reopen and compare restore that context and
  warn when a record is stale or predates the replay metadata.
- Added regression coverage for raw circle and expression boundaries,
  radians, custom constants, stale formula records, and masked demo exports.
- Added a real Windows PortableApps package-to-package upgrade test and a
  manually dispatched workflow for verifying that settings and history
  survive an old-to-new upgrade.

## [0.10.2] - 2026-12-10

- History restore now validates the complete backup before replacing
  the current log and reports missing, unreadable, or malformed backups.
- Spec Check can target a selected result and unit, uses raw beam values,
  and carries the same verdict details into JSON automation.
- Demo worksheets hide real answers in screen/text and JSON export paths.
- Old portable ZIP settings and history migrate copy-only into PortableApps
  Data, while existing Data files survive upgrades.
- Ctrl+K search shows each calculator's purpose, required inputs, and an
  example; Enter opens the top result.
- Exported calculations include formula version, assumptions, inputs/units,
  and results, and can be reopened or compared without retyping.
- Added Windows migration coverage and a failure-only cleanup diagnostic;
  the intermittent historical cleanup error remains under investigation.

## [0.10.1] - 2026-12-10

- The portable build is now a real PortableApps.com package.
- The file is `CalcDexPortable_0.10.1.paf.exe`.
- It replaces the portable zip.
- Run the package once to install the portable copy.
- Start `CalcDexPortable.exe` after the install.
- Your settings and log live in the package `Data` folder.
- An upgrade keeps the `Data` folder.
- The installer build does not change.

## [0.10.0] - 2026-12-09

- The Expression Calculator now carries units through a full expression.
- `60 mi / 2 h` gives a speed in SI units.
- Add `-> km/h` at the end to see the result in that unit.
- Mismatched units are refused.
- The error names both units.
- The error gives one fix.
- The physical constants carry their units too.
- New units: nm, µm, and ns.
- A lone temperature converts between scales.
- Units and uncertainties do not mix in one expression.

## [0.9.1] - 2026-11-28

- Scripts can find calculators and see their inputs in a format they can read.
- Run calculations without reading or saving personal settings or history.
- Scripts can also read calculation sweeps, plots, and practice questions.
