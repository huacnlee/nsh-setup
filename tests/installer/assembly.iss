; An installer for administrators that puts an assembly into the global assembly cache. smoke.ps1 gives it the assembly.
#include "architecture.iss"

[Setup]
AppId=nsh-setup-smoke-assembly
AppName=Smoke Assembly
AppVersion=1.0
DefaultDirName={autopf}\Smoke Assembly
OutputBaseFilename=assembly-setup
SetupArchitecture={#Architecture}
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible

[Files]
Source: "{#Library}"; DestDir: "{app}"; Flags: gacinstall; StrongAssemblyName: "{#StrongName}"
