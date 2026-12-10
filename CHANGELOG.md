# Changelog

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
