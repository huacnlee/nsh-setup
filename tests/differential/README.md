# Differential tests

Small scripts and command lines that the original Inno Setup 7.2.0-preview-1 and our compiler have to treat in the same
way. The results of the original are recorded, so most of the comparison needs neither Windows nor the original:

```sh
cargo test -p differential -p iss-compiler
```

| File | Content |
| --- | --- |
| `cases/*.txt` | The scripts. `src/case.rs` describes the format. |
| `expected.txt` | For each case, a checksum of what the original reported (log, warnings, included files, preprocessed script, ending), and how the compile ended |
| `differences.txt` | The cases that differ, each with the reason |
| `command_line.txt`, `command_line/` | Command lines for `ISCC`, and the files that they use |
| `command_line_expected.txt` | For each command line, a checksum of the output, and the exit code |

To see the script of a case, run `cargo run -p differential -- show tests/differential/cases "NAME"`.

## With the original

New or changed cases have to be recorded again. That needs Wine and the original compiler, which is not in this
repository, in the directory `$INNO` (by default `~/.wine/drive_c/Inno`). Build the Windows programs and put them into
one directory with the scripts and cases:

```sh
export RUSTFLAGS="-C target-feature=+crt-static"
cargo xwin build --release -p iscmplr -p differential -p iss-compiler --target x86_64-pc-windows-msvc
D=/tmp/diff; mkdir -p $D
cp target/x86_64-pc-windows-msvc/release/{ISCmplr.dll,differential.exe} $D
cp -R tests/differential/{cases,command_line,command_line.txt} $D
```

Then, where Wine runs:

- `compare.sh $D $D/out` compiles all cases with both DLLs, and writes `original.txt` and `ours.txt`. With a third
  argument, `original` or `ours`, it runs only one of them. Compare the two files, and record the first one with
  `differential record $D/out/original.txt tests/differential/expected.txt`.
- `command_line.sh $D COMPILER_DIR FILE` runs the command lines with the `ISCC.exe` in a directory. Record the result of
  the original with `differential record-lines FILE tests/differential/command_line_expected.txt`.
- `protocol.sh $D $D/out` calls both DLLs in usual and unusual ways, and prints where they differ. It also needs our
  `Setup.e64` and `SetupLdr.e64` in `$D`.

The original's process ends at some mistakes, such as a division by zero under Wine on ARM. `compare.sh` goes on with
the next case, and records `crashed`. For those cases, our compiler has to report an error.
