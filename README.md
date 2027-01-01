<div align="center">

<h1>NSH Setup</h1>

<p><strong>Modern Windows installers from your Inno Setup script.</strong></p>

<p>
  <a href="#switch-from-inno-setup">Switch from Inno Setup</a> ·
  <a href="#your-first-installer">Your first installer</a> ·
  <a href="#your-own-style">Your own style</a> ·
  <a href="#differences-from-inno-setup">Differences</a> ·
  <a href="https://nsh.dev">Native Shell</a>
</p>

<img width="1000" alt="Four pages of an installer: the welcome page, the folder, the components and the installation" src="docs/images/wizard.png">

</div>

NSH Setup builds Windows installers from the scripts of [Inno Setup](https://jrsoftware.org/isinfo.php). Keep your
`.iss` file and your build command, and replace only the compiler. The wizard asks the same questions in the same order,
with windows drawn by [Native Shell](https://nsh.dev).

> [!WARNING]
> NSH Setup is new. On real Windows, only a small installer has been tested so far, the rest in Wine. Try your installer
> on the versions of Windows that you support before you ship it.

## Install

On Windows, in PowerShell:

```powershell
irm https://huacnlee.github.io/nsh-setup/install.ps1 | iex
```

On Linux and macOS:

```sh
curl -fsSL https://huacnlee.github.io/nsh-setup/install.sh | bash
```

Both install the latest release for your user, without an administrator, check its checksum, and make `ISCC` a command of
your shell. Run them again to update. If Inno Setup is in the `PATH` of a Windows computer, `ISCC` stays that of Inno Setup,
and the script tells you the path of the new one. `NSH_SETUP_VERSION` and `NSH_SETUP_INSTALL_DIR` choose another version and
directory, and both scripts have a parameter to uninstall:

```sh
curl -fsSL https://huacnlee.github.io/nsh-setup/install.sh | bash -s -- --uninstall
```

```powershell
& ([scriptblock]::Create((irm https://huacnlee.github.io/nsh-setup/install.ps1))) -Uninstall
```

You can also download an archive from the [latest release](https://github.com/huacnlee/nsh-setup/releases/latest), unpack
it, keep its files together, and add their directory to your `PATH`:

| System | File |
|---|---|
| Windows | `nsh-setup-windows-x86_64.zip` |
| Linux | `nsh-setup-linux-x86_64.tar.gz` |
| macOS with Apple silicon | `nsh-setup-macos-aarch64.tar.gz` |

The programs are not signed.

## Switch from Inno Setup

Run `ISCC` of NSH Setup in place of that of Inno Setup. Your script and your parameters stay the same:

```bat
ISCC /Odist /DMyAppVersion=1.2.0 my-app.iss
```

Linux and macOS take the same command, so you can build installers where you build everything else.

People who deploy your app change nothing either:

```bat
my-app-setup.exe /VERYSILENT /DIR="C:\Apps\My App" /LOG="install.log"
```

## Your first installer

Save this as `my-app.iss` next to `MyApp.exe`:

```ini
[Setup]
AppName=My App
AppVersion=1.0
DefaultDirName={autopf}\My App
OutputBaseFilename=my-app-setup
SetupArchitecture=x64
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible

[Files]
Source: "MyApp.exe"; DestDir: "{app}"

[Icons]
Name: "{autoprograms}\My App"; Filename: "{app}\MyApp.exe"

[Run]
Filename: "{app}\MyApp.exe"; Description: "Start My App"; Flags: postinstall nowait skipifsilent
```

Compile it, and find the installer in `Output`:

```sh
ISCC my-app.iss
```

The [help of Inno Setup](https://jrsoftware.org/ishelp/) describes everything else that a script can do.

## Test your installer

`Test-Setup.ps1` of NSH Setup goes through the windows of an installer as a user does. It fails if no window comes, a
message box opens, the progress goes back or Setup does not end well. Run it in CI before you publish, as a silent
installation shows none of that:

```powershell
& "$env:LOCALAPPDATA\Programs\nsh-setup\Test-Setup.ps1" my-app-setup.exe
```

It installs the app for real. With `-OpenOnly`, it only looks for the window.

## Your own style

Give the wizard a theme of [nsh-ui](https://ui.nsh.dev), in the format that apps made with Native Shell use. Name only
what you change:

```json
{
  "cssVars": {
    "theme": { "radius": "12px" },
    "light": { "primary": "#0f766e", "ring": "#14b8a6" },
    "dark": { "primary": "#5eead4", "primary-foreground": "#042f2e", "ring": "#14b8a6" }
  }
}
```

Save it as `theme.json` next to your script, and add it to `[Setup]`:

```ini
WizardStyle=modern dynamic
WizardStyleFile=theme.json
```

The installer and the uninstaller both use it. `Themes/default.json` of NSH Setup lists every token with its default,
and the [gallery of nsh-ui](https://ui.nsh.dev) shows what they do. The compiler refuses a theme with a mistake: a token
that does not exist, a value of the wrong kind, or tokens that name each other. If the
same script also has to compile with Inno Setup, which takes only `.vsf` files there, put the line between
`#if FileExists(CompilerPath + "Themes\default.json")` and `#endif`.

Set your own pictures with `WizardImageFile` and `WizardSmallImageFile`, as in Inno Setup. A square `WizardImageFile`, such as
the icon of your app, stands above the heading. A tall one stands at the left.

## Features

- **The scripts you have.** Sections, the preprocessor, `[Code]` with its pages and forms, and `.isl` language files
  work as in Inno Setup 7.
- **A wizard people know.** Pages, buttons, texts and keyboard shortcuts are those of Inno Setup.
- **A modern look.** Windows are drawn with [nsh-ui](https://ui.nsh.dev), sharp on every display. With
  `WizardStyle=modern dynamic`, they follow the light or dark mode of Windows.
- **Your own style.** A `theme.json` gives the wizard your colors, corners and font.
- **Silent installs.** `/SILENT`, `/VERYSILENT`, `/TASKS`, `/LOADINF` and the other parameters are the same.
- **Any build machine.** The compiler runs on Windows, Linux and macOS, without Wine.
- **No surprises.** What NSH Setup cannot do is an error that names it. It never skips a part of your script silently.

## Package a Native Shell app

`nsh package` uses the `ISCC` that it finds on your `PATH`. With that of NSH Setup there, one command makes the
installer of your app:

```sh
nsh package --target windows
```

## Differences from Inno Setup

| | Inno Setup | NSH Setup |
|---|---|---|
| Build on | Windows | Windows, Linux and macOS |
| Installers run on | 32-bit and 64-bit Windows | 64-bit Windows |
| DLLs that `[Code]` can call | 32-bit, or 64-bit with a 64-bit Setup | 64-bit |
| `Handle` in `[Code]` | Of forms and controls | The same, but controls only answer the common messages |
| Custom styles | `.vsf` files | `theme.json` |
| Size of a small installer | 2.3 MB | 4.6 MB |

A script that does not set `SetupArchitecture` gets a 32-bit Setup program from Inno Setup. NSH Setup makes a 64-bit one
and warns you.

The [design document](docs/design.md#differences-from-the-original) lists the smaller differences. If your script
behaves in another way than with Inno Setup, please [open an issue](https://github.com/huacnlee/nsh-setup/issues) with
the script.

## Contributing

[CONTRIBUTING.md](CONTRIBUTING.md) explains how to build, test and change NSH Setup.

## License

[MIT](LICENSE), except for parts from other projects, whose licenses are in
[THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).

NSH Setup is a separate project, and is not made or endorsed by the authors of Inno Setup. Parts of it are ported from
Inno Setup, Copyright (C) 1997-2026 Jordan Russell, portions Copyright (C) 2000-2026 Martijn Laan, and altered. `[Code]`
is made using RemObjects Pascal Script, which can be found at <https://github.com/remobjects/pascalscript>.
