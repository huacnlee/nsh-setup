#!/bin/bash
# Runs the lines of command_line.txt with an ISCC, in an environment with Wine. See README.md.
# $1: directory with command_line.txt. $2: directory of the compiler. $3: file for the results.
set -e
LIST=$1/command_line.txt
WORK=$(mktemp -d)
COMPILER="Z:${2//\//\\}"
cd "$WORK"
mkdir files
cp -R "$1/command_line/." files/
# A new directory for each line, so that no result depends on those before it. cmd.exe passes on the line as it is.
{
  echo '@echo off'
  number=0
  while IFS= read -r line; do
    case $line in '#'*) continue ;; esac
    number=$((number + 1))
    input='<nul'
    if [ "${line:0:1}" = '<' ]; then input='<a.iss' line=${line:1}; fi
    line=${line#'!'}
    cp -R files "$number"
    echo "cd $number"
    echo "\"$COMPILER\\ISCC.exe\" $line >..\\$number.out 2>..\\$number.err $input"
    echo "echo exit %errorlevel% >..\\$number.code"
    echo "cd .."
  done < "$LIST"
} > run.bat
sed -i 's/$/\r/' run.bat
timeout "${LIMIT:-900}" wine cmd /c run.bat > run.log 2>&1 < /dev/null || true
number=0
grep -v '^#' "$LIST" | while IFS= read -r line; do
  number=$((number + 1))
  echo "== $line"
  tr -d '\r' < $number.code
  cat $number.err | sed 's/^/! /'
  # Each has a banner of its own.
  sed -e '1,/^Compiler engine version/{/^Compiler engine version/!{/^$/!{/^[^=]*\(Inno Setup\|Portions\|Copyright\|https:\)/d}}}' \
    $number.out | sed 's/^/> /'
  (cd $number; find . -newer ../run.bat -type f | sort | sed 's/^\.\//+ /')
done | tr -d '\r' | sed -e "/^! {/s/\\\\\\\\/\\\\/g" -e "s/Z:${WORK//\//\\\\}\\\\[0-9]*/<dir>/g" -e "s/${COMPILER//\\/\\\\}/<compiler>/g" \
  -e 's/([0-9.]* sec)/(T sec)/' -e 's/^> Compiler engine version.*/> Compiler engine version/' \
  -e '/^> Non-commercial use only/d' -e '/^> Do not use this preview/d' -e '/^>    Verification successful/d' -e '/^>    Size of resulting EXE/d' \
  -e '/^==/!s/ *$//' > "$3"
rm -rf "$WORK"
