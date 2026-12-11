# Developer Notes

## Unreleased

### RPN decimal mode

- [PR #33](https://github.com/SeanShaffer88/CalcDex/pull/33) merged as
  `1b39b54`. It connects the existing decimal engine to the same stack
  dispatcher as binary mode. Do not convert decimal values to binary floats
  for calculations, formatting, or state files.
- Global `--stateless` checks must let RPN reach its own command handler.
  That handler rejects named states when `--stateless` is active. Older
  binary files remain separate from decimal files and retain their format.
- Use independent decimal arithmetic and scientific vectors plus tests
  against the actual executable. Include the subnormal boundary and
  preserve the sign when reducing a small negative degree angle.

### RPN typed stack

- [PR #34](https://github.com/SeanShaffer88/CalcDex/pull/34) merged as
  `1d09122`. Keep real and imaginary parts in the selected number
  engine. The HP-42S three-vector example tests both number modes.
- The saved typed format uses length-delimited values rather than
  splitting at punctuation in a list or text value. Keep the unrounded
  JSON values separate from display text. Bound list depth, encoded
  value size, and state file reads before processing them.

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
