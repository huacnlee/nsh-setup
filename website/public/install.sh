#!/usr/bin/env bash
# Installs the published compiler of NSH Setup for the current user, on Linux or macOS. It needs no sudo.
#   curl -fsSL https://huacnlee.github.io/nsh-setup/install.sh | bash
set -euo pipefail

repo=https://github.com/huacnlee/nsh-setup
version="${NSH_SETUP_VERSION:-latest}"
destination="${NSH_SETUP_INSTALL_DIR:-${XDG_DATA_HOME:-$HOME/.local/share}/nsh-setup}"
commands="${NSH_SETUP_BIN_DIR:-$HOME/.local/bin}"
uninstall=0

usage() {
  printf '%s\n' 'Usage: install.sh [--version VERSION] [--dir DIRECTORY] [--uninstall]' \
    'By default, it installs the latest release into ~/.local/share/nsh-setup, and links iscc into ~/.local/bin.'
}
die() { printf 'NSH Setup: %s\n' "$*" >&2; exit 1; }
download() { curl --proto '=https' --tlsv1.2 --fail --silent --show-error --location "$@"; }
digest() { if command -v sha256sum >/dev/null; then sha256sum "$1"; else shasum -a 256 "$1"; fi; }
# Whether a directory holds the compiler, so that nothing else is replaced or removed.
is_ours() { [ -f "$1/Setup.e64" ] && [ -f "$1/SetupLdr.e64" ] && [ -f "$1/iscc" ]; }

# All of it is in a function, so that a download that breaks off runs nothing.
main() {
  while [ "$#" -gt 0 ]; do
    case "$1" in
      --version | --dir)
        [ "$#" -ge 2 ] || { usage >&2; exit 2; }
        if [ "$1" = --version ]; then version="$2"; else destination="$2"; fi
        shift 2 ;;
      --uninstall) uninstall=1; shift ;;
      -h | --help) usage; exit 0 ;;
      *) usage >&2; exit 2 ;;
    esac
  done
  case "$destination" in /*) ;; *) destination="$PWD/$destination" ;; esac
  destination="${destination%/}"

  if [ "$uninstall" = 1 ]; then
    is_ours "$destination" || die "It is not installed in $destination."
    for name in iscc ISCC; do
      if [ "$(readlink "$commands/$name" 2>/dev/null)" = "$destination/iscc" ]; then rm -f "$commands/$name"; fi
    done
    rm -rf "$destination"
    printf 'Removed %s.\n' "$destination"
    exit 0
  fi

  case "$(uname -s):$(uname -m)" in
    Darwin:arm64) asset=nsh-setup-macos-aarch64.tar.gz ;;
    Darwin:*) die 'The releases for macOS are for Apple silicon only.' ;;
    Linux:x86_64 | Linux:amd64) asset=nsh-setup-linux-x86_64.tar.gz ;;
    Linux:*) die 'The releases for Linux are for x86_64 only.' ;;
    *) die 'On Windows, use install.ps1 in PowerShell.' ;;
  esac
  for tool in curl tar awk; do command -v "$tool" >/dev/null || die "The command $tool is missing."; done
  if [ -e "$destination" ] && ! is_ours "$destination"; then
    die "$destination is there and is not NSH Setup. Nothing was replaced."
  fi

  if [ "$version" = latest ]; then
    version="$(download --output /dev/null --write-out '%{url_effective}' "$repo/releases/latest")" \
      || die 'GitHub did not tell the latest release.'
    version="${version##*/}"
  fi
  version="${version#v}"
  [[ "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+(-[0-9A-Za-z.-]+)?$ ]] || die "\"$version\" is no version, such as 0.1.1."

  parent="$(dirname "$destination")"
  mkdir -p "$parent"
  # Beside the directory, so that putting it in place is a rename.
  work="$(mktemp -d "$parent/.nsh-setup.XXXXXXXX")"
  trap 'rm -rf "${work:?}"' EXIT
  printf 'Downloading NSH Setup %s...\n' "$version"
  base="$repo/releases/download/v$version"
  download "$base/$asset" --output "$work/$asset" || die "Could not download $asset of $version."
  download "$base/SHA256SUMS" --output "$work/SHA256SUMS" || die "Could not download the checksums of $version."
  expected="$(awk -v name="$asset" '$2 == name || $2 == "*" name { print $1 }' "$work/SHA256SUMS")"
  [[ "$expected" =~ ^[0-9a-f]{64}$ ]] || die "There is no checksum for $asset."
  actual="$(digest "$work/$asset")"
  [ "${actual%% *}" = "$expected" ] || die 'The checksum is wrong. Nothing was installed.'

  tar -xzf "$work/$asset" -C "$work"
  is_ours "$work/nsh-setup" || die 'The archive is not complete. Nothing was installed.'
  if [ -e "$destination" ]; then mv "$destination" "$work/previous"; fi
  if ! mv "$work/nsh-setup" "$destination"; then
    if [ -e "$work/previous" ]; then mv "$work/previous" "$destination"; fi
    die 'Could not replace the installed version. It was kept.'
  fi

  mkdir -p "$commands"
  for name in iscc ISCC; do
    if [ -e "$commands/$name" ] && [ ! -L "$commands/$name" ]; then
      printf '%s was there already, and was left alone.\n' "$commands/$name"
    else
      ln -sfn "$destination/iscc" "$commands/$name"
    fi
  done
  printf 'Installed NSH Setup %s in %s.\n' "$version" "$destination"
  case ":$PATH:" in
    *":$commands:"*) printf 'Run it with: iscc my-app.iss\n' ;;
    *) printf 'Add %s to your PATH, and run it with: iscc my-app.iss\n' "$commands" ;;
  esac
}

main "$@"
