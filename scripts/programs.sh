#!/usr/bin/env bash
# Builds the programs in each installer, Setup.exe and SetupLdr.exe, as small as they get.
#
#   scripts/programs.sh <output directory>
#
# They are built for 64-bit and for 32-bit processes, as Setup.e64, Setup.e32, SetupLdr.e64 and SetupLdr.e32.
#
# They are linked with a standard library that is compiled for size, without the texts of panics. Only a nightly Rust can
# do that, so its version is fixed here: rustup toolchain install nightly-2026-12-16 --component rust-src
#
# NIGHTLY names another toolchain, and TARGETS fewer processes, such as TARGETS=x86_64. `-Zfmt-debug=none` would make
# the programs smaller still, but NSH reads some of these texts.
set -euo pipefail

[ $# -eq 1 ] || { sed -n '4p' "$0" >&2; exit 2; }
mkdir -p "$1"
out="$(cd "$1" && pwd)"
cd "$(dirname "$0")/.."

case "$(uname)" in
  MINGW* | MSYS* | CYGWIN*) build=(build) ;;
  *) build=(xwin build) ;;
esac
# The code of the windows. Its Rust is built with the usual toolchain, which does not know the flags below.
nsh build --release
crate=nsh-platform-windows
source="$(cargo metadata --locked --format-version 1 | "$(command -v python3 || command -v python)" -c "
import json, os, sys
print(next(os.path.dirname(p['manifest_path']) for p in json.load(sys.stdin)['packages'] if p['name'] == '$crate'))")"
# A new Windows has no Visual C++ runtime.
export RUSTFLAGS="-C target-feature=+crt-static -Zunstable-options -Cpanic=immediate-abort -Zlocation-detail=none"
export XWIN_ARCH=x86,x86_64,aarch64

build_for() {
  local target="$1-pc-windows-msvc" extension="$2"
  shift 2
  cargo "+${NIGHTLY:-nightly-2026-12-16}" "${build[@]}" --profile stub -p setup -p setup-ldr --target "$target" \
    -Zbuild-std=std,panic_abort -Zbuild-std-features=optimize_for_size "$@"
  for program in Setup SetupLdr; do
    cp "${CARGO_TARGET_DIR:-target}/$target/stub/$program.exe" "$out/$program.$extension"
  done
}

for architecture in ${TARGETS:-x86_64 i686}; do
  case "$architecture" in
    x86_64) build_for x86_64 e64 --locked ;;
    i686)
      # NSH 0.12.0 is made for 64-bit Windows, so a copy of its crate gets the casts that 32-bit Windows needs, and the
      # calling convention that its rich edit control has there.
      copy="target/patched/$crate"
      rm -rf "$copy"
      mkdir -p "$copy"
      cp -R "$source/." "$copy/"
      chmod -R u+w "$copy"
      patch -s -p1 -d "$copy" < "patches/$crate-x86.patch"
      # The copy has no place in the lock file.
      cp Cargo.lock target/patched/Cargo.lock
      trap 'cp target/patched/Cargo.lock Cargo.lock' EXIT
      build_for i686 e32 --config "patch.crates-io.$crate.path='$copy'"
      ;;
    *) echo "No installer can be built for $architecture." >&2; exit 2 ;;
  esac
done
