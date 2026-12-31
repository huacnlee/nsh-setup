; Writes down what a form of [Code] hears of the keyboard. smoke.ps1 presses the keys.
[Setup]
AppName=Keys
AppVersion=1.0
DefaultDirName={tmp}
Uninstallable=no
PrivilegesRequired=lowest
OutputBaseFilename=keys-setup
SetupArchitecture=x64
ArchitecturesAllowed=x64compatible

[Code]
var
  Heard: String;
  Timed: TSetupForm;

function SetTimer(Window: HWND; Id: UINT_PTR; Milliseconds: Cardinal; Proc: NativeInt): UINT_PTR;
  external 'SetTimer@user32.dll stdcall';
function KillTimer(Window: HWND; Id: UINT_PTR): BOOL;
  external 'KillTimer@user32.dll stdcall';

procedure Tick(Window: HWND; Message: Cardinal; Id: UINT_PTR; Time: DWORD);
begin
  Heard := Heard + Format('tick %d %d %d', [Message, Id, Ord(Window = Timed.Handle)]) + #13#10;
  KillTimer(Window, Id);
  Timed.Close;
end;

{ A timer of a window. }
procedure ShowWithTimer;
begin
  Timed := CreateCustomForm(300, 200, False, False);
  Heard := Heard + Format('timer %d', [SetTimer(Timed.Handle, 77, 200, CreateCallback(@Tick))]) + #13#10;
  Timed.ShowModal;
  Timed.Free;
end;

procedure Note(What: String; Sender: TObject; Key: Integer);
begin
  Heard := Heard + What + ' ' + TComponent(Sender).Name + ' ' + IntToStr(Key) + #13#10;
end;

procedure KeyDown(Sender: TObject; var Key: Word; Shift: TShiftState);
begin
  if ssShift in Shift then
    Note('shift down', Sender, Key)
  else
    Note('down', Sender, Key);
end;

procedure KeyUp(Sender: TObject; var Key: Word; Shift: TShiftState);
begin
  Note('up', Sender, Key);
end;

procedure KeyPress(Sender: TObject; var Key: Char);
begin
  Note('press', Sender, Ord(Key));
  if Key = 'q' then
    Key := #0;
end;

procedure Show(Title: String; Previews: Boolean; Style: TFormBorderStyle; InMemo: Boolean);
var
  Form: TSetupForm;
  Edit: TNewEdit;
  Memo: TNewMemo;
  Button: TNewButton;
begin
  Form := CreateCustomForm(300, 200, False, False);
  Form.Name := 'Form';
  Form.Caption := Title;
  Form.BorderStyle := Style;
  Form.KeyPreview := Previews;
  Form.OnKeyDown := @KeyDown;
  Form.OnKeyUp := @KeyUp;
  Form.OnKeyPress := @KeyPress;
  Edit := TNewEdit.Create(Form);
  Edit.Parent := Form;
  Edit.Name := 'Edit';
  Edit.Text := 'before';
  Edit.OnKeyDown := @KeyDown;
  Edit.OnKeyUp := @KeyUp;
  Edit.OnKeyPress := @KeyPress;
  Memo := TNewMemo.Create(Form);
  Memo.Parent := Form;
  Memo.Name := 'Memo';
  Memo.Text := '';
  Memo.Top := 40;
  Memo.Height := 80;
  Memo.OnKeyDown := @KeyDown;
  Memo.OnKeyUp := @KeyUp;
  Memo.OnKeyPress := @KeyPress;
  Button := TNewButton.Create(Form);
  Button.Parent := Form;
  Button.Name := 'Button';
  Button.Top := 150;
  Button.Cancel := True;
  Button.ModalResult := mrCancel;
  Button.Default := InMemo;
  // The memo takes the Tab key as a letter, and leaves the Enter key to the button.
  Memo.WantTabs := InMemo;
  Memo.WantReturns := not InMemo;
  if InMemo then
    Form.ActiveControl := Memo
  else
    Form.ActiveControl := Edit;
  Form.ShowModal;
  Heard := Heard + Edit.Text + '|' + Memo.Text + #13#10;
  Form.Free;
end;

function InitializeSetup: Boolean;
begin
  ShowWithTimer;
  Show('Keys', False, bsDialog, False);
  // The second window must not hear of the last key of the first.
  Sleep(1000);
  Show('Previewed keys', True, bsToolWindow, False);
  Sleep(1000);
  Show('Keys with tabs', False, bsDialog, True);
  SaveStringToFile(ExpandConstant('{param:OUT}'), Heard, False);
  Result := False;
end;
