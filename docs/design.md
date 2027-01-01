# NSH Setup design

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
| Compiler API | The exports and callback structures of `ISCmplr.dll`, for tools that call the compiler directly (our reading of "API") | A test program calls both DLLs in the same ways and gets the same results. The original `ISCC.exe` refuses a DLL that its authors did not sign |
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
| `setup-forms` | The tree of controls, the layout of each window and what the user can do to it | All |
| `setup-win` | Safe functions over the Windows API | Windows |
| `setup-engine` | Constant expansion, install, uninstall log, uninstall, registry, shortcuts, Restart Manager | Windows; the pure logic is testable everywhere |
| `App.tsx`, `src/` | The NSH app, in TSX: the wizard, the uninstaller's window and the dialogs of Setup | All, for development; ships on Windows |
| `ext/setup-native` | The bridge between the TSX and the Rust crates: an nshm that exports modules, and no components | All |
| `setup` | The program `Setup.e64`: embeds the compiled TSX, and runs very silent installs without it | Windows |
| `setup-ldr` | The small loader in front of each installer, `SetupLdr.e64` | Windows |
| `iscmplr` | `ISCmplr.dll` | Windows |
| `setup-resources` | Icons, versions and manifests of the programs, for their build scripts | All |

The NSH app is the root of the repository, laid out as other NSH apps with Rust of their own are:

```text
App.tsx            the root: which windows are shown
src/forms/         a window of the control tree, and each kind of control
src/state/         signals that mirror the tree
src/ui/            the styled controls and tokens; windows are composed only from these
ext/setup-native/  the bridge
```

### Key decisions

- **Form object model.** `[Code]` can read and write the position, size, text and visibility of any control, and can
  create controls and pages. The wizard is therefore a retained tree of controls with VCL property names and absolute
  coordinates, which TSX renders. TSX components hold no business state. The controls and their names are
  those of the original `WizardForm`; their places are our own. `WizardForm.Handle` returns the real HWND: a form whose handle a script has asked for
  has the same window until it is freed, and hides it in place of closing it.
- **The boundary between TSX and Rust.** TSX has everything that is seen: windows, pages, controls, styles, motion,
  focus and keyboard. Rust has what must work without a window or be right at once for `[Code]`: the control tree's
  values, the order of pages, the install engine and the script VM. Rust publishes the tree as signals, TSX draws
  it and reports what the user did. `[Code]` runs synchronously and never waits for TSX, except in modal dialogs.
- **Message boxes stay those of Windows.** They are used before and without NSH, and `[Code]` waits for them.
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

- **The look is that of nsh-ui.** `src/ui` places its controls where the installer wants them, and gives them no look of
  their own. The default theme has the look of Nex, another app made with NSH.
- **Themes.** `WizardStyleFile` accepts a theme of nsh-ui in a `.json` file. It is the original's directive for custom
  styles, so there is no new one. The compiler checks each value, and gives a color that is set for one of light and
  dark its default for the other. Setup carries the result, also in the uninstaller, and the TSX lays it over
  `theme.json` before the first window. Layout and texts stay as they are, since `[Code]` relies on them.
  `WizardBackColor`, the images and the colors that `[Code]` sets go before the theme.

## Differences from the original

### Preprocessor, on all systems

- Without `ISPPBuiltins.iss` in the compiler's directory, the embedded copy is used. The original only warns.
- Recursion that is too deep is the error `Stack overflow`, and an array has at most 2^24 elements, so that a script
  cannot crash the compiler. An invalid handle is an error too, where the original has an access violation.
- A plain value for a parameter whose default is `@Foo` is a type error.
- `FindFirst` does not match short 8.3 names.
- Dots and spaces at the ends of the parts of a path are kept.
- Half of a UTF-16 surrogate pair becomes U+FFFD, as texts are UTF-8 inside the compiler.

### Preprocessor, on systems other than Windows

- `SysPath`, `ReadReg` and running a Windows program with `Exec` are errors that say so. `IsWin64` is 0.
- Paths with a drive or on a server do not exist. Scripts always see paths with backslashes.
- ANSI text is read as Windows-1252, and dates have the format of en-US.

### The `[Code]` section, on all systems

- `Extended` is calculated with the 64 bits of a `Double`, as in the original's 64-bit Setup. The 32-bit one calculates
  with 80 bits. A DLL gets and returns the 80 bits that it expects, and `SizeOf` is that of the original.
- Numbers and dates become text in the format of en-US, and ANSI text is Windows-1252 unless the host sets another
  code page, as the installer does with that of the system.
- Parameters by reference are copied into functions of the host and back, operands of a comparison are evaluated from
  left to right, and the `Result` of a function starts with its default value.
- Records compare by the content of their strings. The original compares pointers.
- Nesting, arrays, strings and the stack have limits. `Include` and `Exclude` outside of a set are errors. The
  original overwrites memory, or crashes.
- The position in a runtime error counts our instructions, and the line of the script follows it.
- Where the compiler's directory has no 32-bit Setup program, the installer gets the 64-bit one, and the compiler warns.

### Windows and classes of `[Code]`

- After Escape ends a drag, the label below the mouse does not hear `OnMouseUp` when the button comes up.
- Controls are drawn and are no windows. A hidden window stands for each one whose `Handle` a script asks for, and is where
  the control was at that time. It does what the common messages and functions of Windows ask to the control: its text,
  place, state, selection and items, the hint in an empty field, and a click. The log names messages without an effect.
  `Enabled` and `Visible` follow such calls, which they do not in the original. Another window or a drawing within such a
  window is not seen.
- The windows belong to another thread than `[Code]`. A timer with a procedure for the `Handle` of a form works, and so
  does a procedure that replaces that of a form with `SetWindowLong`: messages go to the script and back to the window.
  If the script is busy for more than two seconds, a message goes to the window alone. `SetWindowSubclass`, and DLLs that
  replace a procedure themselves, do not work across threads.
- The arrow keys pass by the rows of a check list that cannot be checked.
- A hook of the thread with the windows tells of the keys, as the fields of NSH do not. While a script hears of one of the
  keys that `OnKeyDown` can take from a control, that key and those after it wait, and go to the window afterwards.
- The title bar of a tool window is as high as that of any other.
- `TLabel` has the events of the mouse. Those of the right and the middle button come when the button comes up.
- Properties that only change the look, and that our controls do not have, such as `Flat`, are kept without an effect.
  The log names each of them once.
- `except` catches the use of an object that is `nil`. In the original that error goes past it. The use of an object
  that was freed is an error too.
- An `ItemIndex` of a combo box that is out of range becomes -1.
- Controls with an alignment are placed at once, `ComponentIndex` and `TabOrder` can differ by one, and the size of
  some controls by a few pixels.
- With `CharCase`, the case of text that is already there can differ.

### Starting programs, and windows that do not come

- A program of `[Run]` that Windows only runs as administrator starts through the shell, which asks the user. The
  original shows the error 740 of `CreateProcess`, which a script can only avoid with `shellexec`. If the user does not
  allow it, the log says so. Silent installations show the error, as in the original, since nobody is there to answer.
- If no window comes up within a minute, a box of Windows says so and the program ends. It would stay in the background.
- A theme that the windows cannot take does not stop them. They keep their own, and the log has the reason. The compiler
  refuses such a theme in the first place.

### The look

- **The layout is our own.** Only the pages, their order, the buttons and the keys are those of the original. Margins are
  24 in the wizard and 16 in dialogs, controls 26 high, and titles, texts and buttons share their edges. The windows are
  as large as those of the original, but the pages of the wizard are 449 x 237 units and not 417 x 237, so what a script
  places on a page fits. Scripts read the places that are shown. Those that place controls beside others by fixed numbers
  can look different.
- Each window draws its own title bar, 32 high. It is not a part of the size of a form that scripts read.
- The pictures beside the folder pages are hidden, and `Next` and `Finish` take the place of `Cancel` while that is
  hidden. The captions of `Back` and `Next` are shown without `<` and `>`; `[Code]` reads the text of the messages.
- A large image that is a square, as the default one is, stands above the heading of the first and the last page, and
  their texts are centered. Other images stand at the left, as in the original.
- Controls are those of nsh-ui, and the default pictures of the wizard and the colors behind them are our own.
- `WizardStyleFile` also takes a theme in a `.json` file. A `.vsf` file gives its colors: those of the window, the text,
  the borders, the fields and the buttons. Its pictures of controls are not used. The styles that are built in, such as
  `slate`, have colors of our own. Each of these styles the title bar too, with and without `includetitlebar`.
- The width of texts is measured with the font of the language, so a theme with a wider `font-sans` can cut them.

### The compiler and its DLL

- The banner, the title and the version of the compiler name NSH Setup, and `--version` prints `7.2.0`. `Ver` is
  `0x07020001`, from the source that we follow, while 7.2.0-preview-1 has `0x07020000`. The constants `mrAll`,
  `mrNoToAll` and `mrYesToAll`, and the error for an empty `{code:}`, are those of that source too.
- The log has the size of the resulting EXE, as in that source, and no `Verification successful` for the programs of
  the compiler, whose signatures we do not check.
- `ArchiveExtraction=basic` reads 7-Zip archives in Rust. The other values need the original's `is7z.dll`, `is7zxa.dll`
  or `is7zxr.dll` in the compiler's directory. NSH Setup does not come with these files, which contain LGPL code.
- The log shows source files without the `\\?\` in front of their paths.
- `ISCmplr.dll` has the exports, structures and results of the original, but the debug information for the editor is
  empty. The original `ISCC.exe` and editor only load a DLL that is signed by its authors, so they refuse ours.
- A static array has at most 2^26 elements.
- On other systems than Windows, `LanguageCodePage` only takes the code pages that are common on the web. Others are an
  error that says so.
- `with` before a token that is not a name can report another error than the original. Both refuse the script.

`tests/differential/differences.txt` lists the cases of the corpus that show these differences.

## Verification

- Unit and library tests run on macOS, Linux and Windows.
- Differential tests compare scripts, command lines and calls of the DLL with the original in Wine. Its results are
  recorded in `tests/differential`, so most of them run on all systems.
- Silent install and uninstall run in Wine, comparing file and registry snapshots.
- The windows are tested headless with NSH, and looked at in screenshots on macOS. Wine cannot draw them. There, Setup
  built with the feature `testing` takes the steps of a user from a file, so the engine and the control tree run as
  they do for a user, without the drawing.
- GitHub Actions installs and uninstalls `tests/installer/smoke.iss` on real Windows for each push, silently and with
  windows, and keeps pictures of each page. **Nothing else has been checked on real Windows.** Report it as such.

## Open risks

- The 32-bit programs are built with a patch for `nsh-platform-windows` 0.12.0, in `patches/`, until NSH compiles for
  `i686-pc-windows-msvc`. They run on 64-bit Windows in the tests. **They have not been tried on 32-bit Windows.**
- The NSH runtime is added to every installer. `Setup.e64` is 12.2 MB, and a small installer 4.6 MB,
  where the original makes one of 2.3 MB.
- Installing over an app that the original installed: the uninstall key can be reused, but the old `unins000.dat` has
  to be read or kept side by side.
- Tools may match on the original's banner or version output, while our output must not claim to be the original.

## License

The implementation is written with reference to the source of Inno Setup and UniPs/PascalScript. Ported parts keep
their copyright notices, collected in `THIRD_PARTY_NOTICES.md`.
