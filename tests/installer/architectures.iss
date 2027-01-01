; A script that names the kinds of computers it is for. architectures.ps1 passes the values.
#include "architecture.iss"
[Setup]
AppId=nsh-setup-architectures
AppName=Architectures Test
AppVersion=1.0
DefaultDirName={autopf}\Architectures Test
SetupArchitecture={#Architecture}
#ifdef Allowed
ArchitecturesAllowed={#Allowed}
#endif
ArchitecturesInstallIn64BitMode=x64compatible
OutputBaseFilename=architectures-setup

[Files]
Source: "architectures.iss"; DestDir: "{app}"
