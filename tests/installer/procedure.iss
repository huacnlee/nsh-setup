; Gives the wizard a window procedure of this script, and writes down what it hears. smoke.ps1 compares it with
; procedure.txt, which is what the original wrote.
#include "architecture.iss"

[Setup]
AppName=Procedure
AppVersion=1.0
DefaultDirName={tmp}
Uninstallable=no
PrivilegesRequired=lowest
OutputBaseFilename=procedure-setup
SetupArchitecture={#Architecture}

[Code]
const
  GWL_WNDPROC = -4;
  WM_GETTEXTLENGTH = $E;
  WM_QUESTION = $8001;
#if Architecture == "x64"
type
  TAddress = Int64;
function SetWindowProcedure(Window: HWND; Index: Integer; New: TAddress): TAddress;
  external 'SetWindowLongPtrW@user32.dll stdcall';
function GetWindowProcedure(Window: HWND; Index: Integer): TAddress;
  external 'GetWindowLongPtrW@user32.dll stdcall';
#else
type
  TAddress = Longword;
function SetWindowProcedure(Window: HWND; Index: Integer; New: TAddress): TAddress;
  external 'SetWindowLongW@user32.dll stdcall';
function GetWindowProcedure(Window: HWND; Index: Integer): TAddress;
  external 'GetWindowLongW@user32.dll stdcall';
#endif
function CallWindowProc(Before: TAddress; Window: HWND; Message: UINT; W: WPARAM; L: LPARAM): LRESULT;
  external 'CallWindowProcW@user32.dll stdcall';
function SendMessage(Window: HWND; Message: UINT; W: WPARAM; L: LPARAM): LRESULT;
  external 'SendMessageW@user32.dll stdcall';

var
  Before: TAddress;
  Answers: String;
  Questions, Others: Integer;

procedure Note(What: String; Value: Int64);
begin
  Answers := Answers + What + ' ' + IntToStr(Value) + #13#10;
end;

function Hear(Window: HWND; Message: UINT; W: WPARAM; L: LPARAM): LRESULT;
begin
  if Message = WM_QUESTION then
  begin
    Questions := Questions + 1;
    Result := W * 2 + L;
  end
  else
  begin
    Others := Others + 1;
    Result := CallWindowProc(Before, Window, Message, W, L);
  end;
end;

procedure InitializeWizard;
var
  Window: HWND;
  Mine: TAddress;
begin
  Window := WizardForm.Handle;
  Note('no answer', SendMessage(Window, WM_QUESTION, 20, 2));
  Mine := CreateCallback(@Hear);
  Before := SetWindowProcedure(Window, GWL_WNDPROC, Mine);
  Note('had one', Ord(Before <> 0));
  Note('is mine', Ord(GetWindowProcedure(Window, GWL_WNDPROC) = Mine));
  Note('answer', SendMessage(Window, WM_QUESTION, 20, 2));
  WizardForm.Caption := 'Twelve chars';
  Note('length of the title', SendMessage(Window, WM_GETTEXTLENGTH, 0, 0));
  Note('questions', Questions);
  Note('others', Ord(Others > 0));
end;

procedure CurStepChanged(Step: TSetupStep);
begin
  if Step <> ssPostInstall then
    Exit;
  Note('hears while it installs', Ord(Others > 5));
  Note('puts back mine', Ord(SetWindowProcedure(WizardForm.Handle, GWL_WNDPROC, Before) <> 0));
  Note('no answer', SendMessage(WizardForm.Handle, WM_QUESTION, 20, 2));
  Note('questions', Questions);
  SaveStringToFile(ExpandConstant('{param:OUT}'), Answers, False);
end;
