# nsh-setup design

## Goal

Build a compatible replacement for Inno Setup. Existing `.iss` scripts compile unchanged, the installers they
produce behave as the originals do, and the interface is drawn with NSH. It is also the preferred installer output
of `nsh package --target windows`.

The compatibility baseline is Inno Setup 7.2.0, including all syntax that 6.x scripts can use.

### Requirements set by the project owner

- Do not change Inno Setup's interaction: page order, buttons, texts, keyboard operation, dialogs and command-line
  behavior stay as they are.
- Be the first choice for `nsh package --target windows`.
- Be 100% compatible with the original executable's API and parameters, so that existing users migrate by replacing
  the command, without editing their build scripts.
- Write the interface in TSX, and keep the amount of Rust down.
- Preferably, build Windows installers on Linux too. This is a wish, not a hard requirement.

### What "100% compatible" is measured by

This breakdown is the design's own proposal.

| Surface | Contents | How it is checked |
| --- | --- | --- |
| Script syntax | Every section, directive, parameter, flag and constant, and ISPP | Differential runs against the original ISCC: the same script succeeds or fails the same way |
| `[Code]` | The Pascal Script language, support functions and classes, event functions, external DLLs | The original examples, and the function list item by item |
| Compiler command line | Every `ISCC.exe` parameter, exit code, and stdout and stderr output; on Windows the file is named `ISCC.exe` | Differential runs |
| Compiler API | The exports and callback structures of `ISCmplr.dll`, for tools that call the compiler directly (our reading of "API") | The original `ISCC.exe` loads our DLL |
| Installer command line | `/SILENT`, `/VERYSILENT`, `/DIR=`, `/LOG` and the rest, and exit codes | Tests on Windows |
| System footprint | The `{AppId}_is1` uninstall key, `unins000.exe`, shared file counts, replacing files on restart | File and registry snapshots after an install |
| Language files | Every `.isl` file | Loading each one |

### Non-goals

- The Inno Setup IDE (Compil32).
- Compatibility with the internal binary format of the original Setup.exe.
- Appending to an `unins000.dat` written by the original. Upgrading an app that the original installed needs a
  design of its own; see "Open risks".

### Anti-goals

- Silently ignoring a feature that is not implemented. It must be an error that names the feature.
- Passing ourselves off as the original. The product name, About text and version information do not use Inno
  Setup's name. Where a caller parses output, such as the `ISCC` banner, compatibility and this rule have to be
  reconciled; see "Open risks".

## Approaches

1. **Rewrite in Rust, with NSH for the interface (chosen).** Compiler and install engine are Rust, and the interface
   is TSX. The compiler runs on
   every platform and can be embedded in the `nsh` CLI as a library. It is the most work.
2. **Keep the original Delphi engine and replace the interface.** Compatibility is easiest to keep, but it needs the
   Delphi toolchain, ties the compiler to Windows, and cannot be embedded in NSH.
3. **Translate `.iss` to NSIS or WiX.** `[Code]` and the WizardForm object model cannot be translated, so it does not
   reach the goal.

## Structure

| Crate | Responsibility | Platforms |
| --- | --- | --- |
| `ispp` | The preprocessor | All |
| `pascal-script` | Compiler, bytecode and VM for `[Code]`; host functions and classes are registered through traits | All |
| `iss` | The stateless parts of the script language: text and constant helpers, expressions, versions, message texts | All |
| `setup-format` | The setup data model, and its serialization, compression, encryption and disk slices | All |
| `iss-compiler` | Section parsing and the compile pipeline, as a library, the `ISCC` command and the compiler DLL; edits PE resources in pure Rust | All; the DLL on Windows |
| `setup-engine` | Constant expansion, install, uninstall log, uninstall, registry, shortcuts, Restart Manager | Windows; the pure logic is testable everywhere |
| `app/` | The NSH app, in TSX: the wizard, the uninstaller's windows and the message boxes | All, for development; ships on Windows |
| `app/ext/setup-native` | The bridge between `app/` and the Rust crates: an nshm that exports modules, and no components | All |
| `setup` | The program `Setup.e64`: embeds the compiled TSX, and runs very silent installs without it | Windows |
| `setup-ldr` | The small loader in front of each installer, `SetupLdr.e64` | Windows |
| `setup-resources` | Icons, versions and manifests of the programs, for their build scripts | All |

`app/` is laid out as other NSH apps with Rust of their own are:

```text
app/App.tsx            the root: which window is shown
app/src/wizard/        the wizard form and its pages
app/src/uninstall/     the uninstaller's progress window
app/src/dialogs/       message boxes, language selection, folder selection
app/src/state/         signals that mirror the engine, and the calls to it
app/src/ui/            the styled controls and tokens; screens are composed only from these
app/ext/setup-native/  the bridge
```

### Key decisions

- **Form object model.** `[Code]` can read and write the position, size, text and visibility of any control, and can
  create controls and pages. The wizard is therefore a retained tree of controls with VCL property names and absolute
  coordinates, which TSX renders. TSX components hold no business state. The initial layout comes from the original
  `WizardForm`. `WizardForm.Handle` returns the real HWND.
- **The boundary between TSX and Rust.** TSX has everything that is seen: windows, pages, controls, styles, motion,
  focus and keyboard. Rust has what must work without a window or be right at once for `[Code]`: the control tree's
  values, the order of pages, the install engine and the script VM. Rust publishes the tree as signals, TSX draws
  it and reports what the user did. `[Code]` runs synchronously and never waits for TSX, except in modal dialogs.
- **One file.** `nsh package` writes a program with its bundle beside it, which an installer cannot use. `setup` has a
  `main` of its own that embeds the bytecode of `nsh build --release` and passes it to `run_app`. A trial of this
  cross-compiles from macOS to one executable of 12.1 MB, 4.39 MB after `xz -9e`, which is 0.27 MB more than the same
  trial in Rust alone.
- **Very silent installs create no window.** `/VERYSILENT` does not initialize NSH, so it starts faster and can be
  tested where there is no GUI.
- **The compiler does not depend on the platform.** Features that need Windows, such as `ReadReg` or running an `.exe`
  through `Exec`, are errors on other systems.
- **Path case.** On a case-sensitive file system, `Source:` is matched exactly first and then without regard to case.
  More than one match is an error.
- **Signing.** The compiler runs the user's `SignTool` command, so `osslsigncode` works on Linux.
- **NSH integration.** The command takes the original's parameters, and NSH's existing `find_iscc` finds an `iscc` on
  `PATH`, so NSH does not have to change first. `iss-compiler` is also a library that NSH can embed later.

## Differences from the original

### Preprocessor, on all systems

- Without `ISPPBuiltins.iss` in the compiler's directory, the embedded copy is used. The original only warns.
- Recursion that is too deep is the error `Stack overflow`, and an array has at most 2^24 elements, so that a script
  cannot crash the compiler. An invalid handle is an error too, where the original has an access violation.
- A plain value for a parameter whose default is `@Foo` is a type error.
- `FindFirst` does not match short 8.3 names, and the search for an `#include` never finds a directory.
- Dots and spaces at the ends of the parts of a path are kept.
- Half of a UTF-16 surrogate pair becomes U+FFFD, as texts are UTF-8 inside the compiler.

### Preprocessor, on systems other than Windows

- `SysPath`, `ReadReg` and running a Windows program with `Exec` are errors that say so. `IsWin64` is 0.
- Paths with a drive or on a server do not exist. Scripts always see paths with backslashes.
- ANSI text is read as Windows-1252, and dates have the format of en-US.

### The `[Code]` section, on all systems

- `Extended` has the 64 bits of a `Double`, as it has in the original's 64-bit Setup. The 32-bit one has 80 bits.
- Numbers and dates become text in the format of en-US, and ANSI text is Windows-1252 unless the host sets another
  code page. *To do: the installer has to use the system's.*
- Parameters by reference are copied into functions of the host and back, operands of a comparison are evaluated from
  left to right, and the `Result` of a function starts with its default value.
- Records compare by the content of their strings. The original compares pointers.
- Nesting, arrays, strings and the stack have limits. `Include` and `Exclude` outside of a set are errors. The
  original overwrites memory, or crashes.
- The position in a runtime error counts our instructions, and the line of the script follows it.
- With no 32-bit Setup program, `[Code]` is compiled for the 64-bit one, and the compiler warns.

## Verification

- Unit and library tests run on macOS, Linux and Windows.
- Differential tests run the original ISCC in a Wine container and compare success, failure and error lines.
- Silent install and uninstall run in Wine, comparing file and registry snapshots.
- The interface is tested headless with NSH and by screenshots on real Windows. **No Windows machine is available to
  development so far.** Whatever has not been checked on real Windows must be reported as such.

## Open risks

- `[Code]` that calls a 32-bit DLL needs an x86 stub. Whether NSH supports `i686-pc-windows-msvc` is not known yet.
- The NSH runtime is added to every installer. A minimal NSH app built for size is an 11 MB executable, 4.1 MB after
  `xz -9e`.
- Installing over an app that the original installed: the uninstall key can be reused, but the old `unins000.dat` has
  to be read or kept side by side.
- Custom VCL styles (`.vsf`) have no counterpart.
- Tools may match on the original's banner or version output, while our output must not claim to be the original.

## License

The implementation is written with reference to the source of Inno Setup and UniPs/PascalScript. Ported parts keep
their copyright notices, collected in `THIRD_PARTY_NOTICES.md`.
