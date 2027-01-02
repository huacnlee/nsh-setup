// Portions ported from Inno Setup, and altered. See THIRD_PARTY_NOTICES.md.
// Copyright (C) 1997-2026 Jordan Russell. All rights reserved.
// Portions Copyright (C) 2000-2026 Martijn Laan. All rights reserved.

//! Links the resources of the loader.

use std::env;

use setup_format::program::{TABLE_RESOURCE_NAME, TABLE_SIZE};
use setup_resources::{MAIN_ICON, MAIN_ICON_DARK, Resources};

/// Without a requested level, Windows would take the program for an old installer, and ask for elevation.
const MANIFEST: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
  <trustInfo xmlns="urn:schemas-microsoft-com:asm.v3">
    <security>
      <requestedPrivileges>
        <requestedExecutionLevel level="asInvoker" uiAccess="false"/>
      </requestedPrivileges>
    </security>
  </trustInfo>
  <application xmlns="urn:schemas-microsoft-com:asm.v3">
    <windowsSettings>
      <dpiAware xmlns="http://schemas.microsoft.com/SMI/2005/WindowsSettings">true</dpiAware>
      <longPathAware xmlns="http://schemas.microsoft.com/SMI/2016/WindowsSettings">true</longPathAware>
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
</assembly>
"#;

fn main() {
    Resources::new()
        .icons(MAIN_ICON)
        .icons(MAIN_ICON_DARK)
        .data(TABLE_RESOURCE_NAME, &[0; TABLE_SIZE])
        .version([0; 4])
        .manifest(MANIFEST)
        .link();
    if env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        // Windows copies the program into memory first, so that the disk it is on may be changed.
        println!("cargo::rustc-link-arg-bins=/SWAPRUN:CD");
        println!("cargo::rustc-link-arg-bins=/SWAPRUN:NET");
        // Windows looks for the libraries that the program is linked with in its own directory only, as with
        // LOAD_LIBRARY_SEARCH_SYSTEM32, and not beside the installer.
        println!("cargo::rustc-link-arg-bins=/DEPENDENTLOADFLAG:0x800");
    }
}
