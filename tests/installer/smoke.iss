; A small installer that shows most pages of the wizard. smoke.ps1 installs it.
#include "architecture.iss"

[Setup]
AppId=nsh-setup-smoke
AppName=Smoke Test
AppVersion=1.0
DefaultDirName={autopf}\Smoke Test
DefaultGroupName=Smoke Test
DisableWelcomePage=no
DisableDirPage=no
DisableProgramGroupPage=no
OutputBaseFilename=smoke-setup
PrivilegesRequired=lowest
SetupArchitecture={#Architecture}
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
WizardStyle=modern dynamic

[Types]
Name: "full"; Description: "Full installation"
Name: "custom"; Description: "Custom installation"; Flags: iscustom

[Components]
Name: "main"; Description: "Main files"; Types: full custom; Flags: fixed
Name: "extra"; Description: "Extra files"; Types: full

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; Flags: unchecked

[Files]
Source: "smoke.iss"; DestDir: "{app}"; Components: main
Source: "smoke.iss"; DestDir: "{app}"; DestName: "edited.iss"; Components: main; AfterInstall: EditCopy
Source: "smoke.iss"; DestDir: "{app}"; DestName: "copy.iss"; Components: main
Source: "smoke.ps1"; DestDir: "{app}\extra"; Components: extra

[Icons]
Name: "{group}\Smoke Test"; Filename: "{app}\smoke.iss"

[Run]
; Setup starts itself again, and the first process runs these.
Filename: "{cmd}"; Parameters: "/c cd > user.txt"; WorkingDir: "{app}"; Flags: runasoriginaluser runhidden
Filename: "{cmd}"; Parameters: "/c cd > post.txt"; WorkingDir: "{app}"; Description: "Write a file"; Flags: postinstall runhidden

[Registry]
Root: HKA; Subkey: "Software\nsh-setup-smoke"; ValueType: string; ValueName: "Dir"; ValueData: "{app}"; Flags: uninsdeletekey

[Code]
function IsWindowVisible(Wnd: HWND): BOOL; external 'IsWindowVisible@user32.dll stdcall';

var
  Page: TInputQueryWizardPage;
  Window: HWND;

procedure EditCopy;
begin
  SaveStringToFile(ExpandConstant('{app}\edited.iss'), 'edited', False);
end;

procedure InitializeWizard;
begin
  Page := CreateInputQueryPage(wpSelectDir, 'A page of [Code]', 'What is your name?', 'Setup only writes it down.');
  Page.Add('Name:', False);
  Page.Values[0] := 'Nobody';
  // The window is there before anybody sees it, and stays the same.
  Window := WizardForm.Handle;
end;

function InitializeSetup: Boolean;
var
  Code: Integer;
begin
  // Runs in the first process as well.
  Result := ExecAsOriginalUser(ExpandConstant('{cmd}'), '/c exit 7', '', SW_HIDE, ewWaitUntilTerminated, Code) and (Code = 7);
end;

procedure CurStepChanged(CurStep: TSetupStep);
begin
  if CurStep <> ssPostInstall then
    Exit;
  if (Window = 0) or (WizardForm.Handle <> Window) or (Ord(IsWindowVisible(Window)) <> Ord(WizardForm.Visible)) then
    SaveStringToFile(ExpandConstant('{app}\name.txt'), 'The window is another one.', False)
  else
    SaveStringToFile(ExpandConstant('{app}\name.txt'), Page.Values[0], False);
end;

[UninstallDelete]
Type: files; Name: "{app}\name.txt"
Type: files; Name: "{app}\user.txt"
Type: files; Name: "{app}\post.txt"
