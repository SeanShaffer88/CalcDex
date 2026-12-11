# Developer Notes

## 0.10.6

### Keyboard focus and History

- [PR #31](https://github.com/SeanShaffer88/CalcDex/pull/31) merged as
  `22bcf6c`. A global Enter check treated any nonempty search as a new
  selection, resetting a form even after the user had left Search. With an
  empty search, the same check could calculate while the user was in History.
- Handle Enter on the single-line field that submitted it. Move focus to the
  first input when Search opens a calculator. Keep the Calculate button as
  the keyboard action for multiline forms.
- The test sends keyboard events through the whole projected workspace. It
  checks the Circle result for radius 5 with the search filter still active,
  then checks that Enter in History does not change the saved file.
- The exact PR candidate also passed the native keyboard path in a Windows
  11 x64 VM at 760 × 520 outer size (744 × 481 client). That test needed the
  actual CalcDex window to be active. It did not verify the release installer
  or a screen reader.

### Windows build and release checks

- A later PowerShell command masked earlier nonzero exit codes in one CI
  step. The [prior green run](https://github.com/SeanShaffer88/CalcDex/actions/runs/48712783283)
  still logged format and lint failures. Keep formatting, lint, and tests
  in separate steps so a failure prevents packaging.
- Windows PowerShell 5.1 requires `+` for its nested .NET rectangle type.
  The native harness keeps the fast settings process handle so it can read
  the exit code. It checks the active window before sending keys.
- The tagged release reads the matching public changelog section. The
  workflow keeps a copy of the two installers and their checksum list so
  the downloaded release files can be compared to the build output.
