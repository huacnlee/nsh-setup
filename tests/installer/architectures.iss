; A script that names the kinds of computers it is for. architectures.ps1 passes the values, and a name for each case, so
; that installers can run at the same time.
#include "architecture.iss"
#ifndef Name
#define Name "Architectures Test"
#endif

[Setup]
AppId={#Name}
AppName={#Name}
AppVersion=1.0
DefaultDirName={autopf}\{#Name}
SetupArchitecture={#Architecture}
#ifdef Allowed
ArchitecturesAllowed={#Allowed}
#endif
ArchitecturesInstallIn64BitMode=x64compatible
OutputBaseFilename={#Name}

[Files]
Source: "architectures.iss"; DestDir: "{app}"
