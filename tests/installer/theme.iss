; An installer with the theme that /DTheme= names. smoke.ps1 opens it.
[Setup]
AppId=nsh-setup-theme
AppName=Theme Test
AppVersion=1.0
CreateAppDir=no
Uninstallable=no
OutputBaseFilename=theme-setup
PrivilegesRequired=lowest
SetupArchitecture=x64
WizardStyle=modern dark
WizardStyleFile={#Theme}
