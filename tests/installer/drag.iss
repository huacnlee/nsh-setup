; Writes down what labels hear while one is dragged. smoke.ps1 moves the mouse, and compares it with drag.txt, which is
; what the original wrote.
#include "architecture.iss"

[Setup]
AppName=Drag
AppVersion=1.0
DefaultDirName={tmp}
Uninstallable=no
PrivilegesRequired=lowest
OutputBaseFilename=drag-setup
SetupArchitecture={#Architecture}
ArchitecturesAllowed=x64compatible

[Code]
var
  Heard, Last: String;

{ How often Windows tells of the same place is up to chance. }
procedure Note(Line: String);
begin
  if Line <> Last then
    Heard := Heard + Line + #13#10;
  Last := Line;
end;

function NameOf(Sender: TObject): String;
begin
  if Sender = nil then
    Result := 'nil'
  else
    Result := TComponent(Sender).Name;
end;

procedure Started(Sender: TObject; var DragObject: TDragObject);
begin
  Note('start ' + NameOf(Sender));
end;

{ One label accepts nothing. }
procedure Over(Sender, Source: TObject; X, Y: Integer; State: TDragState; var Accept: Boolean);
begin
  Note(Format('over %s from %s %d %d %d %d', [NameOf(Sender), NameOf(Source), X, Y, Ord(State), Ord(Accept)]));
  Accept := NameOf(Sender) <> 'Third';
end;

procedure Dropped(Sender, Source: TObject; X, Y: Integer);
begin
  Note(Format('drop %s from %s %d %d', [NameOf(Sender), NameOf(Source), X, Y]));
end;

procedure Ended(Sender, Target: TObject; X, Y: Integer);
begin
  Note(Format('end %s to %s %d %d', [NameOf(Sender), NameOf(Target), X, Y]));
end;

procedure Clicked(Sender: TObject);
begin
  Note('click ' + NameOf(Sender));
end;

function CreateLabel(Form: TSetupForm; Name: String; Left: Integer): TLabel;
begin
  Result := TLabel.Create(Form);
  Result.Parent := Form;
  Result.Name := Name;
  Result.AutoSize := False;
  Result.SetBounds(Left, 20, 60, 30);
  Result.OnStartDrag := @Started;
  Result.OnDragOver := @Over;
  Result.OnDragDrop := @Dropped;
  Result.OnEndDrag := @Ended;
  Result.OnClick := @Clicked;
end;

function InitializeSetup: Boolean;
var
  Form: TSetupForm;
begin
  Form := CreateCustomForm(300, 100, False, False);
  Form.Caption := 'Drag';
  CreateLabel(Form, 'First', 10).DragMode := dmAutomatic;
  CreateLabel(Form, 'Second', 110);
  CreateLabel(Form, 'Third', 210);
  Form.ShowModal;
  Form.Free;
  SaveStringToFile(ExpandConstant('{param:OUT}'), Heard, False);
  Result := False;
end;
