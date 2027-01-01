# Contributing Guide

Contributions are welcome. If you find a bug or have an idea, please open an issue or submit a pull request.

Please write clean code that follows the style and organization of the existing code, and make sure all tests pass.

Please submit **one PR that does one thing**. It makes your change easier to review and faster to merge.

These conventions are adapted from those of [NSH](https://github.com/longbridge/nsh), which draws the installer's
interface.

## Scope

NSH Setup is a compatible replacement for Inno Setup. Existing scripts, build commands and installer command lines
keep working when only the command is replaced. That goal decides what is accepted:

- **Compatibility fixes** come first: a script, parameter or `[Code]` function that behaves differently from the
  original.
- **Bug fixes and performance**, in the compiler or in installers.
- **Features the original does not have** need an issue first, and a maintainer's agreement. They must not change what
  an existing script does.

The interaction of the wizard, the uninstaller and their dialogs follows the original: page order, buttons, texts and
keyboard operation. A change to it is accepted only when it brings us closer to the original.

## Compatibility rules

- **The original is the specification.** Compare with its documented and observed behavior before changing ours. When
  you state how the original behaves, say how you know: a run of the original, its source, or its documentation.
- **Never ignore silently.** A directive, flag, function or option that is not implemented is an error that names it.
  Accepting it and doing nothing is a bug.
- **Keep the error text and line.** Tools and people match on compiler messages, so they stay the same as the
  original's.
- **Write intended differences down.** A difference that is deliberate goes in the design document, with its reason.
- **Do not pose as the original.** Do not use Inno Setup's name as the name of this product.
- **Keep notices.** A file with code or texts ported from another project starts with that project's copyright notice and
  says that it was altered. The license is in `THIRD_PARTY_NOTICES.md`.

## Build

You need Rust, the [`nsh`](https://nsh.dev) command and, on systems other than Windows,
[`cargo-xwin`](https://github.com/rust-cross/cargo-xwin).

```sh
nsh build --release    # The windows; Setup includes them
RUSTFLAGS="-C target-feature=+crt-static" \
  cargo xwin build --profile stub -p setup -p setup-ldr --target x86_64-pc-windows-msvc
cargo build --release -p iss-compiler
```

These are the 64-bit programs. Releases use `scripts/programs.sh <directory>`, which also makes the 32-bit ones,
`Setup.e32` and `SetupLdr.e32`, that most installers have. It needs a nightly Rust and takes longer, and makes the
programs about a tenth smaller. NSH 0.12.0 does not compile for 32-bit Windows, so the script builds them with a patched
copy of one of its crates, from `patches/`.

Put the programs for Windows and the messages in one directory, under the names that the compiler looks for, and name
that directory in `NSH_SETUP_DIR`. Without the variable, it is the directory of `ISCC`.

```sh
mkdir -p dist
cp -R files/ dist/
cp target/x86_64-pc-windows-msvc/stub/Setup.exe dist/Setup.e64
cp target/x86_64-pc-windows-msvc/stub/SetupLdr.exe dist/SetupLdr.e64
NSH_SETUP_DIR=$PWD/dist target/release/ISCC my-app.iss
```

Without the 32-bit programs, the compiler warns and takes the 64-bit ones.

`cargo test --workspace` runs the tests of the crates, and `nsh test` those of the windows.

### Layout

- `crates/`: the compiler, the `[Code]` virtual machine, the install engine and the programs in each installer
- `App.tsx`, `src/`: the windows, in TSX, with their bridge to Rust in `ext/`
- `files/`: the messages of the installer in each language
- `tests/differential`: cases whose results were recorded from the original
- `docs/design.md`: how it is built and why, and how it differs from the original

## Code

- Documents, comments, logs and commit messages are in English.
- Public API is documented. In private modules, use `pub(crate)`. Every unsafe block has a `// SAFETY:` comment.
- Dependencies are declared in the workspace's dependencies, and new crates inherit the workspace's lints.
- Code that does not need Windows must not depend on it. The compiler builds and runs on Windows, Linux and macOS.
- Reproduce a defect and trace the faulty state to its origin. Do not hide a fault behind a retry, a swallowed error or
  a guard. Avoid unrelated refactoring, cleanup and formatting.
- Comments explain constraints and why code exists, not what the next line does.

### API design

- Before adding a name, check whether existing API can do it, or can be extended.
- Use short, accurate names that say what an item does, not how it works today. Names from the Inno Setup language keep
  their original spelling where scripts see them.
- Parameters that may grow are one options struct, `#[non_exhaustive]` with a `Default`.

### Testing Setup

Wine cannot draw NSH windows. Setup built with `--features setup/testing` can do without them: it takes what the user
does from the file in `NSH_SETUP_STEPS`, or in `NSH_SETUP_INPUTS` where the times of the inputs matter. The comments in
`crates/setup/src/steps.rs` and `crates/setup/src/scripted.rs` describe the files. Never ship such a build.

## AI-assisted contributions

Contributions written with AI are welcome, including those that are entirely generated. What matters is whether the
change is thoughtful, focused and validated. The contributor is always responsible for the final result.

Before opening a pull request, make sure that:

- The problem is real and the change is within the scope above.
- You have reviewed the code, and tests cover it at the layer that owns the behavior.
- The description says what was checked and on which system, and names what was not. A cross-compile or a run in Wine
  does not show that something works on real Windows.

## Commits and pull requests

Commit subjects and pull request titles name the area first, then say what changed as an imperative sentence:

```
<area>: <What the change does>
```

- The area is in lower case, and there is only one: a crate (`ispp`, `pascal-script`, `iss`, `setup-format`,
  `iss-compiler`), or `docs` or `ci`. When a change spans several, name the part it is mostly about.
- The sentence starts with a capital letter, uses the imperative mood, has no trailing period and fits in about 72
  characters with its area. It says what changes for a user, not which files moved.
- Do not use conventional prefixes (`fix:`, `feat:`, `chore:`).
- The body, optional for small changes, explains why, wrapped at 72 columns.

Examples:

```
iss: Report the line of an unclosed constant
ispp: Accept a comment after a line continuation
```

A pull request that adds, changes or removes public API lists it under `## Public API`, with each signature and what it
is for. Changes to existing items also go under `## Breaking Changes`, with a `diff` block of the old and new usage. The
compiler's command line, the installer's command line and the script language are public API.

A pull request that changes the interface includes screenshots or a recording, in light and dark.

## Checks

Formatting uses the nightly toolchain. Run these before opening a pull request:

```sh
cargo test --workspace
cargo +nightly fmt --all
cargo clippy --workspace --all-targets
```

Windows-only code is empty on other systems, so check it for its real target. From Linux or macOS, `cargo xwin` can do
that:

```sh
cargo xwin clippy --workspace --all-targets --target x86_64-pc-windows-msvc
```
