#!/bin/bash
# Runs the corpus with the original's compiler DLL and with ours, in an environment with Wine. See README.md.
# $1: directory with differential.exe, ISCmplr.dll and cases. $2: directory for the reports. $3: only `ours` or `original`
set -e
INNO=${INNO:-$HOME/.wine/drive_c/Inno}
PARTS=${PARTS:-$(nproc)}
WORK=$(mktemp -d)
z() { echo "Z:${1//\//\\}"; }
mkdir -p "$2"
cd "$1"
wine differential.exe prepare "$(z "$WORK/ours")"
cp -R "$WORK/ours" "$WORK/original"
# The original loads these from the directory of the compiler, and checks their signatures.
cp "$INNO"/ISPP.dll* "$INNO"/islzma-x64.dll* "$WORK/original/"
cp -R "$INNO" "$WORK/installed"

# Runs a part of the cases. When the process ends with one of them, another goes on after it.
# $1: DLL, $2: compiler's directory, $3: start of the names of the output files
run() {
  local part=${3##*-} done=0 before=-1
  : > "$3.txt"
  until timeout "${LIMIT:-900}" wine differential.exe dll "$1" cases "$2" "$(z "$WORK/$part")" "$part/$PARTS+$done" \
    >> "$3.txt" 2> "$3.err" </dev/null; do
    done=$(($(grep -c '^== ' "$3.txt") + 1))
    if [ "$done" = "$before" ]; then
      echo "$3 failed: $(tail -3 "$3.err")"
      return
    fi
    before=$done
  done
}

for name in ${3:-original ours}; do
  if [ "$name" = ours ]; then dll=$(z "$PWD/ISCmplr.dll"); else dll=$(z "$INNO/ISCmplr.dll"); fi
  for dir in "$name" installed; do
    for ((part = 0; part < PARTS; part++)); do
      run "$dll" "$(z "$WORK/$dir")" "$WORK/$name-$dir-$part" &
    done
    wait
  done
  cat "$WORK/$name"-*.txt > "$2/$name.txt"
done
