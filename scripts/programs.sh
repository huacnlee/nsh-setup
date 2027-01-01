#!/usr/bin/env bash
# Builds the programs in each installer, Setup.exe and SetupLdr.exe, as small as they get.
#
#   scripts/programs.sh <output directory>
#
# They are linked with a standard library that is compiled for size, without the texts of panics. Only a nightly Rust can
# do that, so its version is fixed here: rustup toolchain install nightly-2026-12-16 --component rust-src
#
# NIGHTLY names another toolchain. `-Zfmt-debug=none` would make them smaller still, but NSH reads some of these texts.
set -euo pipefail

[ $# -eq 1 ] || { sed -n '4p' "$0" >&2; exit 2; }
mkdir -p "$1"
out="$(cd "$1" && pwd)"
cd "$(dirname "$0")/.."
target=x86_64-pc-windows-msvc

case "$(uname)" in
  MINGW* | MSYS* | CYGWIN*) build=(build) ;;
  *) build=(xwin build) ;;
esac
# The code of the windows. Its Rust is built with the usual toolchain, which does not know the flags below.
nsh build --release
# A new Windows has no Visual C++ runtime.
export RUSTFLAGS="-C target-feature=+crt-static -Zunstable-options -Cpanic=immediate-abort -Zlocation-detail=none"
cargo "+${NIGHTLY:-nightly-2026-12-16}" "${build[@]}" --locked --profile stub -p setup -p setup-ldr --target "$target" \
  -Zbuild-std=std,panic_abort -Zbuild-std-features=optimize_for_size
cp "${CARGO_TARGET_DIR:-target}/$target"/stub/{Setup,SetupLdr}.exe "$out/"
