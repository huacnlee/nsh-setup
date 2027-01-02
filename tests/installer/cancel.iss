; A script that stops its own installation. smoke.ps1 runs it with /Mode=.
#include "architecture.iss"

[Setup]
AppId=nsh-setup-cancel
AppName=Cancel Test
AppVersion=1.0
DefaultDirName={autopf}\Cancel Test
DefaultGroupName=Cancel Test
OutputBaseFilename=cancel-setup
PrivilegesRequired=lowest
SetupArchitecture={#Architecture}
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible

[Files]
Source: "cancel.iss"; DestDir: "{app}"; BeforeInstall: Fail('before'); AfterInstall: Fail('after')

[Icons]
Name: "{group}\{code:IconName}"; Filename: "{app}\cancel.iss"

[Registry]
Root: HKA; Subkey: "Software\nsh-setup-cancel"; ValueType: string; ValueName: "Dir"; ValueData: "{app}"; Flags: uninsdeletekey

[Code]
var
  HasFailed: Boolean;

function Mode: String;
begin
  Result := ExpandConstant('{param:Mode}');
end;

procedure Fail(Place: String);
begin
  // An exception does not leave BeforeInstall and AfterInstall.
  if Mode = Place + ' abort' then
    Abort;
  if Mode = Place + ' close' then
  begin
    HasFailed := True;
    WizardForm.Close;
  end;
  HasFailed := HasFailed or (Mode = Place + ' constant');
end;

function IconName(Param: String): String;
begin
  // One in a constant does stop the installation.
  if Mode = 'after constant' then
    if HasFailed then
      Abort;
  Result := 'Cancel Test';
end;

procedure CancelButtonClick(CurPageID: Integer; var Cancel, Confirm: Boolean);
begin
  Confirm := not HasFailed;
end;
