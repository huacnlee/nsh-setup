; Writes down what Windows answers for the handles of controls. smoke.ps1 compares it with handles.txt, which is what
; the original wrote.
#include "architecture.iss"

[Setup]
AppName=Handles
AppVersion=1.0
DefaultDirName={tmp}
Uninstallable=no
PrivilegesRequired=lowest
OutputBaseFilename=handles-setup
SetupArchitecture={#Architecture}
ArchitecturesAllowed=x64compatible

[Code]
function SendText(Window: HWND; Message: UINT; W: WPARAM; L: String): LRESULT;
  external 'SendMessageW@user32.dll stdcall';
function GetWindowText(Window: HWND; Text: String; Count: Integer): Integer;
  external 'GetWindowTextW@user32.dll stdcall';
function SetWindowText(Window: HWND; Text: String): BOOL;
  external 'SetWindowTextW@user32.dll stdcall';
function EnableWindow(Window: HWND; IsEnabled: BOOL): BOOL;
  external 'EnableWindow@user32.dll stdcall';
function IsWindow(Window: HWND): BOOL;
  external 'IsWindow@user32.dll stdcall';
function IsWindowEnabled(Window: HWND): BOOL;
  external 'IsWindowEnabled@user32.dll stdcall';
function IsWindowVisible(Window: HWND): BOOL;
  external 'IsWindowVisible@user32.dll stdcall';
function ShowWindow(Window: HWND; Command: Integer): BOOL;
  external 'ShowWindow@user32.dll stdcall';
function GetParent(Window: HWND): HWND;
  external 'GetParent@user32.dll stdcall';
function GetWindowRect(Window: HWND; var Rect: TRect): BOOL;
  external 'GetWindowRect@user32.dll stdcall';
function MoveWindow(Window: HWND; X, Y, Width, Height: Integer; Repaints: BOOL): BOOL;
  external 'MoveWindow@user32.dll stdcall';

var
  Answers: String;

procedure Note(What: String; Value: Int64);
begin
  Answers := Answers + What + ' ' + IntToStr(Value) + #13#10;
end;

procedure NoteText(What, Value: String);
begin
  Answers := Answers + What + ' "' + Value + '"' + #13#10;
end;

procedure Clicked(Sender: TObject);
begin
  NoteText('clicked', TComponent(Sender).Name);
end;

function TextOf(Window: HWND): String;
begin
  Result := StringOfChar(' ', 100);
  SetLength(Result, GetWindowText(Window, Result, 100));
end;

procedure NoteControls(Form: TSetupForm);
var
  Button: TNewButton;
  Check: TNewCheckBox;
  Edit: TNewEdit;
  Memo: TNewMemo;
  Combo: TNewComboBox;
  List: TNewListBox;
  Bar: TNewProgressBar;
  First, Second: TRect;
  Window: HWND;
  Text: String;
begin
  Button := TNewButton.Create(Form);
  Button.Parent := Form;
  Button.Name := 'Button';
  Button.SetBounds(10, 20, 75, 25);
  Button.Caption := 'Press';
  Window := Button.Handle;
  Note('same', Ord(Window = Button.Handle));
  Note('window', Ord(IsWindow(Window)));
  Note('parent', Ord(GetParent(Window) = Form.Handle));
  NoteText('text', TextOf(Window));
  SetWindowText(Window, 'New');
  NoteText('caption', Button.Caption);
  Note('length', SendMessage(Window, $0E, 0, 0));
  EnableWindow(Window, False);
  Note('enabled', Ord(IsWindowEnabled(Window)));
  EnableWindow(Window, True);
  Note('enabled', Ord(IsWindowEnabled(Button.Handle)));
  Note('visible', Ord(IsWindowVisible(Window)));
  ShowWindow(Window, SW_HIDE);
  Note('visible', Ord(IsWindowVisible(Window)));
  ShowWindow(Window, SW_SHOW);
  Note('visible', Ord(IsWindowVisible(Window)));

  Check := TNewCheckBox.Create(Form);
  Check.Parent := Form;
  Check.Name := 'Check';
  Check.SetBounds(10, 60, 100, 17);
  GetWindowRect(Button.Handle, First);
  GetWindowRect(Check.Handle, Second);
  Note('width', First.Right - First.Left);
  Note('height', First.Bottom - First.Top);
  Note('between', Second.Top - First.Top);
  MoveWindow(Button.Handle, 30, 25, 90, 30, True);
  Note('left', Button.Left);
  Note('top', Button.Top);
  Note('width', Button.Width);
  Note('height', Button.Height);
  Check.OnClick := @Clicked;
  SendMessage(Check.Handle, $F5, 0, 0);
  Note('checked', Ord(Check.Checked));
  Note('checked', SendMessage(Check.Handle, $F0, 0, 0));
  SendMessage(Check.Handle, $F1, 0, 0);
  Note('checked', SendMessage(Check.Handle, $F0, 0, 0));

  Edit := TNewEdit.Create(Form);
  Edit.Parent := Form;
  Edit.Text := 'one two';
  SendMessage(Edit.Handle, $B1, 4, -1);
  NoteText('selected', Edit.SelText);
  SendText(Edit.Handle, $C2, 1, 'three');
  NoteText('replaced', Edit.Text);
  Note('selection', SendMessage(Edit.Handle, $B0, 0, 0));
  SendMessage(Edit.Handle, $C5, 20, 0);
  Note('limit', SendMessage(Edit.Handle, $D5, 0, 0));
  SendMessage(Edit.Handle, $CF, 1, 0);
  Note('cue', SendText(Edit.Handle, $1501, 0, 'Your name'));

  Memo := TNewMemo.Create(Form);
  Memo.Parent := Form;
  Memo.Width := 200;
  Memo.Text := 'a' + #13#10 + 'b' + #13#10 + 'c';
  Note('lines', SendMessage(Memo.Handle, $BA, 0, 0));

  Combo := TNewComboBox.Create(Form);
  Combo.Parent := Form;
  Combo.Style := csDropDownList;
  Note('add', SendText(Combo.Handle, $143, 0, 'first'));
  Note('add', SendText(Combo.Handle, $143, 0, 'second'));
  Note('insert', SendText(Combo.Handle, $14A, 1, 'between'));
  Note('count', Combo.Items.Count);
  NoteText('item', Combo.Items[1]);
  Note('select', SendMessage(Combo.Handle, $14E, 2, 0));
  Note('index', Combo.ItemIndex);
  Note('select', SendMessage(Combo.Handle, $14E, 9, 0));
  Note('delete', SendMessage(Combo.Handle, $144, 0, 0));

  List := TNewListBox.Create(Form);
  List.Parent := Form;
  List.Items.Add('x');
  List.Items.Add('long');
  Note('count', SendMessage(List.Handle, $18B, 0, 0));
  Note('length', SendMessage(List.Handle, $18A, 1, 0));
  Text := StringOfChar(' ', 10);
  SetLength(Text, SendText(List.Handle, $189, 1, Text));
  NoteText('item', Text);
  Note('select', SendMessage(List.Handle, $186, 1, 0));
  Note('index', List.ItemIndex);
  Note('wrong', SendMessage(List.Handle, $18A, 7, 0));
  SendMessage(List.Handle, $184, 0, 0);
  Note('count', List.Items.Count);

  Bar := TNewProgressBar.Create(Form);
  Bar.Parent := Form;
  SendMessage(Bar.Handle, $406, 0, 50);
  SendMessage(Bar.Handle, $402, 20, 0);
  Note('position', SendMessage(Bar.Handle, $408, 0, 0));
  Button.Free;
  Note('window', Ord(IsWindow(Window)));
end;

function InitializeSetup: Boolean;
var
  Form: TSetupForm;
begin
  Form := CreateCustomForm(400, 300, False, False);
  Form.Show;
  NoteControls(Form);
  Form.Free;
  SaveStringToFile(ExpandConstant('{param:OUT}'), Answers, False);
  Result := False;
end;
