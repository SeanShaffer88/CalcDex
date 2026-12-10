CalcDex Portable — PortableApps.com Format source tree
=======================================================

This folder holds the PortableApps.com Format source for the
CalcDex portable build. The release pipeline stages it with
packaging/build-paf.ps1: the payload goes into App\CalcDex,
the icon frames and help.html are added, the version is
stamped into App\AppInfo\appinfo.ini, and the shared DevTools
PAF build (pinned in packaging/portableapps.json) compiles
CalcDexPortable_<version>.paf.exe from the staged tree.

The launcher (App\AppInfo\Launcher\CalcDexPortable.ini) sets
CALCDEX_DATA_DIR to the package's Data folder, so the
program's settings, calculation log and class examples live
in Data — the folder an upgrade preserves.
