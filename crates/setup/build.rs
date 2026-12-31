// Portions ported from Inno Setup, and altered. See THIRD_PARTY_NOTICES.md.
// Copyright (C) 1997-2026 Jordan Russell. All rights reserved.
// Portions Copyright (C) 2000-2026 Martijn Laan. All rights reserved.

//! Links the resources of the installer program. The compiler replaces the icons and the texts of the version.

use std::{fs, path::Path};

use setup_resources::{MAIN_ICON, MAIN_ICON_DARK, PAGE_ICONS, PAGE_ICONS_DARK, Resources};

/// Just above that of the original, as older installers compare it before they replace an uninstaller.
const FILE_VERSION: [u16; 4] = [51, 1055, 1, 0];

const MANIFEST: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
  <dependency>
    <dependentAssembly>
      <assemblyIdentity type="win32" name="Microsoft.Windows.Common-Controls" version="6.0.0.0" processorArchitecture="*" publicKeyToken="6595b64144ccf1df" language="*"/>
    </dependentAssembly>
  </dependency>
  <trustInfo xmlns="urn:schemas-microsoft-com:asm.v3">
    <security>
      <requestedPrivileges>
        <requestedExecutionLevel level="asInvoker" uiAccess="false"/>
      </requestedPrivileges>
    </security>
  </trustInfo>
  <application xmlns="urn:schemas-microsoft-com:asm.v3">
    <windowsSettings>
      <dpiAware xmlns="http://schemas.microsoft.com/SMI/2005/WindowsSettings">true/pm</dpiAware>
      <dpiAwareness xmlns="http://schemas.microsoft.com/SMI/2016/WindowsSettings">PerMonitorV2</dpiAwareness>
    </windowsSettings>
  </application>
  <compatibility xmlns="urn:schemas-microsoft-com:compatibility.v1">
    <application>
      <supportedOS Id="{35138b9a-5d96-4fbd-8e2d-a2440225f93a}"/>
      <supportedOS Id="{4a2f28e3-53b9-4441-ba9c-d69d4a4a6e38}"/>
      <supportedOS Id="{1f676c76-80e1-4239-95bb-83d0f6d0da78}"/>
      <supportedOS Id="{8e0f7a12-bfb3-4fe8-b9a5-48fd50a15a9a}"/>
    </application>
  </compatibility>
  <file name="mpr.dll" loadFrom="%SystemRoot%\system32\" />
  <file name="netapi32.dll" loadFrom="%SystemRoot%\system32\" />
  <file name="netutils.dll" loadFrom="%SystemRoot%\system32\" />
  <file name="sspicli.dll" loadFrom="%SystemRoot%\system32\" />
  <file name="textshaping.dll" loadFrom="%SystemRoot%\system32\" />
  <file name="version.dll" loadFrom="%SystemRoot%\system32\" />
  <file name="winhttp.dll" loadFrom="%SystemRoot%\system32\" />
  <file name="winspool.drv" loadFrom="%SystemRoot%\system32\" />
  <file name="wtsapi32.dll" loadFrom="%SystemRoot%\system32\" />
</assembly>
"#;

/// Takes the compiled TSX, which `nsh build` writes.
fn take_bundle() {
    let root = std::env::var_os("CARGO_MANIFEST_DIR").expect("Cargo sets it");
    let bundle = Path::new(&root).join("../../.nsh/out/bundle.nshc");
    println!("cargo::rerun-if-changed={}", bundle.display());
    let target = std::env::var_os("OUT_DIR").expect("Cargo sets it");
    if let Err(error) = fs::copy(&bundle, Path::new(&target).join("bundle.nshc")) {
        println!(
            "cargo::error=The windows are not built ({error}). Run `nsh build --release` in the root of the repository."
        );
    }
}

fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        take_bundle();
    }
    Resources::new()
        .icons(MAIN_ICON)
        .icons(MAIN_ICON_DARK)
        .icons(PAGE_ICONS)
        .icons(PAGE_ICONS_DARK)
        .version(FILE_VERSION)
        .manifest(MANIFEST)
        .link();
}
