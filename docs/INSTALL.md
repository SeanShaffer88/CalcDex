# Install

Every release ships the same three files (Windows 10/11,
64-bit):

- `CalcDex-v{version}-x64-Setup.exe` — the installer.
- `CalcDexPortable_{version}.paf.exe` — the portable build, a
  PortableApps.com package.
- `SHA256SUMS.txt` — the SHA-256 checksum of both downloads.

## Check the download

Compare the SHA-256 of your downloaded file with the line
for it in `SHA256SUMS.txt` (for example with
`Get-FileHash <file>` in PowerShell). The program is
unsigned — there is no code-signing certificate — so Windows
may warn on first run; choose **More info**, then **Run
anyway**, only if the checksum matches and you trust the
source.

## Installer

Run `CalcDex-v{version}-x64-Setup.exe`. It installs per-user
(no administrator rights) to
`%LOCALAPPDATA%\Programs\CalcDex`, adds Start Menu and
desktop shortcuts, and registers an uninstaller. Upgrades
install over the top; your files are kept (they live in the
`data` folder, see [MIGRATION.md](MIGRATION.md)).

**Uninstall:** Settings → Apps, or run the installer's
`Uninstall.exe`. To also delete your settings, log and
examples, run `CalcDex.exe --uninstall` before removing the
program (it removes the data files and explains the rest),
or delete the `data` folder afterwards.

## Portable

Run `CalcDexPortable_{version}.paf.exe` and pick a folder.
The package installs a portable copy there: start it with
`CalcDexPortable.exe`. Nothing is written to the registry.
The program keeps its files in the package's `Data` folder
(the launcher points it there), and installing a newer
package over the copy keeps that folder. To remove it, run
the program's `--clean` from `App\CalcDex\CalcDex.exe` if
you want the data gone first, then delete the folder.
