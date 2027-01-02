; smoke.ps1 installs both versions with the same AppId before running the uninstaller once.
#include "architecture.iss"

[Setup]
AppId={#Id}
AppName=Upgrade Test
AppVersion={#Version}.0
DefaultDirName={src}\{#Id}-default
OutputBaseFilename=upgrade-{#Version}
PrivilegesRequired=lowest
SetupArchitecture={#Architecture}
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible

[Tasks]
Name: "extra"; Description: "Install the extra file"; Flags: unchecked

[Files]
Source: "{#Payload}"; DestDir: "{app}"; DestName: "current.txt"; Flags: ignoreversion
Source: "upgrade.iss"; DestDir: "{app}"; DestName: "extra-{#Version}.iss"; Tasks: extra

[Registry]
Root: HKCU; Subkey: "Software\{#Id}"; ValueType: string; ValueName: "Version"; ValueData: "{#Version}"; Flags: uninsdeletekey

[UninstallRun]
Filename: "{cmd}"; Parameters: "/d /c >>..\{#Id}.txt echo {#Version}"; WorkingDir: "{app}"; RunOnceId: "version"; Flags: runhidden
