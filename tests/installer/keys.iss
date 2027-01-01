; Writes down what a form of [Code] hears of the keyboard. smoke.ps1 presses the keys.
#include "architecture.iss"

[Setup]
AppName=Keys
AppVersion=1.0
DefaultDirName={tmp}
Uninstallable=no
PrivilegesRequired=lowest
OutputBaseFilename=keys-setup
SetupArchitecture={#Architecture}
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

{ Takes the arrows and the space bar from the controls with a tag, which the form does for those without the event. }
procedure KeyTaken(Sender: TObject; var Key: Word; Shift: TShiftState);
var
  Control: TControl;
begin
  Note('down', Sender, Key);
  if Sender is TSetupForm then
    Control := TSetupForm(Sender).ActiveControl
  else
    Control := TControl(Sender);
  if (Key >= 32) and (Key <= 40) and (Control.Tag = 1) then
    Key := 0;
end;

procedure Clicked(Sender: TObject);
begin
  Heard := Heard + 'click ' + TComponent(Sender).Name + #13#10;
end;

procedure Prepare(Control: TWinControl; Form: TSetupForm; Name: String; Top, Tag: Integer);
begin
  Control.Parent := Form;
  Control.Name := Name;
  Control.Top := Top;
  Control.Tag := Tag;
end;

procedure ShowTaken;
var
  Form: TSetupForm;
  Button: TNewButton;
  Check: TNewCheckBox;
  Lists: array[0..1] of TListBox;
  Boxes: TNewCheckListBox;
  Edits: array[0..1] of TNewEdit;
  I: Integer;
begin
  Form := CreateCustomForm(300, 420, False, False);
  Form.Name := 'Form';
  Form.Caption := 'Taken keys';
  Form.KeyPreview := True;
  Form.OnKeyDown := @KeyTaken;
  for I := 0 to 1 do begin
    Button := TNewButton.Create(Form);
    Prepare(Button, Form, Format('Button%d', [I]), I * 30, I);
    Button.OnClick := @Clicked;
  end;
  // Escape closes the window.
  Button.Cancel := True;
  Button.ModalResult := mrCancel;
  for I := 0 to 1 do begin
    Check := TNewCheckBox.Create(Form);
    Prepare(Check, Form, Format('Check%d', [I]), 60 + I * 20, I);
    Check.OnClick := @Clicked;
  end;
  for I := 0 to 1 do begin
    Lists[I] := TListBox.Create(Form);
    Prepare(Lists[I], Form, Format('List%d', [I]), 110 + I * 65, I);
    Lists[I].Height := 60;
    Lists[I].Items.Add('a');
    Lists[I].Items.Add('b');
    Lists[I].Items.Add('c');
    Lists[I].ItemIndex := 0;
    Lists[I].OnKeyDown := @KeyTaken;
  end;
  // More than there is room for.
  for I := 1 to 12 do
    Lists[1].Items.Add(Format('item %d', [I]));
  Boxes := TNewCheckListBox.Create(Form);
  Prepare(Boxes, Form, 'Boxes', 240, 1);
  Boxes.Height := 60;
  Boxes.AddCheckBox('a', '', 0, False, True, False, False, nil);
  Boxes.AddCheckBox('b', '', 0, False, True, False, False, nil);
  Boxes.ItemIndex := 0;
  Boxes.OnKeyDown := @KeyTaken;
  for I := 0 to 1 do begin
    Edits[I] := TNewEdit.Create(Form);
    Prepare(Edits[I], Form, Format('Edit%d', [I]), 320 + I * 30, I);
    Edits[I].OnKeyDown := @KeyTaken;
  end;
  Form.ShowModal;
  Heard := Heard + Format('%d %d %d %d', [Lists[0].ItemIndex, Lists[1].ItemIndex, Boxes.ItemIndex, Ord(Boxes.Checked[0])]) + #13#10;
  Heard := Heard + Edits[0].Text + '|' + Edits[1].Text + #13#10;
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
  Sleep(1000);
  ShowTaken;
  SaveStringToFile(ExpandConstant('{param:OUT}'), Heard, False);
  Result := False;
end;
