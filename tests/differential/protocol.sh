#!/bin/bash
# Calls the original's compiler DLL and ours in the same ways, in an environment with Wine. See README.md.
# $1: directory with differential.exe, ISCmplr.dll, and our Setup.e64 and SetupLdr.e64. $2: directory for the reports.
set -e
INNO=${INNO:-$HOME/.wine/drive_c/Inno}
WORK=$(mktemp -d)
z() { echo "Z:${1//\//\\}"; }
mkdir -p "$2"
for name in original ours; do
  # A DLL that gets no directory for the compiler's files uses its own, so both have a complete one.
  dir=$WORK/$name
  cp -R "$INNO" "$dir"
  if [ "$name" = ours ]; then
    rm "$dir"/ISCmplr.dll* "$dir"/ISPP.dll*
    cp "$1/ISCmplr.dll" "$1/Setup.e64" "$1/SetupLdr.e64" "$dir/"
  fi
  timeout "${LIMIT:-300}" wine "$(z "$1/differential.exe")" protocol "$(z "$dir/ISCmplr.dll")" "$(z "$dir")" \
    "$(z "$WORK/work")" > "$2/protocol-$name.txt" 2> "$2/protocol-$name.err" < /dev/null || echo "$name failed"
done
# Ours checks other signatures, and has a line of a later version.
show() { grep -v -e "Verification successful" -e "Size of resulting EXE" "$2/protocol-$1.txt"; }
diff <(show original "$2") <(show ours "$2") && echo "The DLLs do the same."
