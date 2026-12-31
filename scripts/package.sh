#!/usr/bin/env bash
# Puts the compiler and all that it needs into one directory.
#
#   scripts/package.sh <output directory> <directory with Setup.exe and SetupLdr.exe> <compiler> [<ISCmplr.dll>]
set -euo pipefail

[ $# -ge 3 ] || { sed -n '4p' "$0" >&2; exit 2; }
out="$1" programs="$2" compiler="$3" library="${4:-}"
root="$(cd "$(dirname "$0")/.." && pwd)"

rm -rf "$out"
mkdir -p "$out"
cp -R "$root/files/." "$out/"
cp "$root/crates/ispp/src/ISPPBuiltins.iss" "$root/README.md" "$root/LICENSE" "$root/THIRD_PARTY_NOTICES.md" "$out/"
"$(command -v python3 || command -v python)" "$root/scripts/licenses.py" "$out/LICENSES-CRATES.txt"
cp "$programs/Setup.exe" "$out/Setup.e64"
cp "$programs/SetupLdr.exe" "$out/SetupLdr.e64"
case "$compiler" in
  *.exe) cp "$compiler" "$out/ISCC.exe" ;;
  # `nsh package` looks for this name, and the case matters on Linux.
  *) install -m 755 "$compiler" "$out/iscc" ;;
esac
# Build scripts written for Windows call it ISCC.
if [ "$(uname)" = Linux ]; then ln -s iscc "$out/ISCC"; fi
[ -z "$library" ] || cp "$library" "$out/ISCmplr.dll"
