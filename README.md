# nsh-setup

Builds Windows installers from [Inno Setup](https://jrsoftware.org/isinfo.php) scripts, with windows drawn by
[NSH](https://nsh.dev). Existing `.iss` scripts, `ISCC` command lines and installer parameters are meant to keep working
when only the command is replaced, and the compiler also runs on Linux and macOS.

nsh-setup is a separate project. It is not Inno Setup, and it is not made or endorsed by the authors of Inno Setup.

## Status

In development; there is no release yet. Compatibility is measured against Inno Setup 7.2.0.

| Part | State |
| --- | --- |
| Preprocessor, sections, `ISCC` and `ISCmplr.dll` | Work, and are compared with the original |
| Install, uninstall and their parameters | Work in Wine. **Not tested on real Windows yet** |
| Wizard | Follows the original's pages, buttons and texts |
| `[Code]` | Functions, classes, custom pages and forms, DLL calls, COM objects, downloads and archives work. Handlers for keys, the mouse and drag and drop do not yet |
| 32-bit Setup program | Not possible yet. A script that asks for it, which is the default, gets the 64-bit one and a warning: the installer needs 64-bit Windows, and its `[Code]` cannot call 32-bit DLLs |

A feature that is missing is an error that names it, and never ignored. The
[design](docs/superpowers/specs/2026-12-31-nsh-setup-design.md) lists the known differences.

## Build

You need Rust, the [`nsh`](https://nsh.dev) command and, on systems other than Windows,
[`cargo-xwin`](https://github.com/rust-cross/cargo-xwin).

```sh
(cd app && nsh build --release)    # The windows; Setup includes them
RUSTFLAGS="-C target-feature=+crt-static" \
  cargo xwin build --profile stub -p setup -p setup-ldr --target x86_64-pc-windows-msvc
cargo build --release -p iss-compiler
```

Put the programs for Windows and the messages in one directory, under the names that the compiler looks for, and name
that directory in `NSH_SETUP_DIR`. Without the variable, it is the directory of `ISCC`.

```sh
mkdir -p dist
cp -R files/ dist/
cp target/x86_64-pc-windows-msvc/stub/Setup.exe dist/Setup.e64
cp target/x86_64-pc-windows-msvc/stub/SetupLdr.exe dist/SetupLdr.e64
NSH_SETUP_DIR=$PWD/dist target/release/ISCC my-app.iss
```

## Layout

- `crates/`: the compiler, the `[Code]` virtual machine, the install engine and the programs in each installer
- `app/`: the windows, in TSX
- `files/`: the messages of the installer in each language
- `tests/differential`: cases whose results were recorded from the original

`cargo test --workspace` runs the tests of the crates, and `nsh test` in `app` those of the windows. See
[CONTRIBUTING.md](CONTRIBUTING.md).

## License

[MIT](LICENSE), except for parts that come from other projects. Those keep the licenses in
[THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).

- Parts are ported from Inno Setup, Copyright (C) 1997-2026 Jordan Russell, portions Copyright (C) 2000-2026 Martijn
  Laan, and altered.
- `[Code]` is made using RemObjects Pascal Script, which can be found at
  <https://github.com/remobjects/pascalscript>.
