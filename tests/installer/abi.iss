; Calls a 32-bit DLL with each calling convention, lets it call this script, and runs 32-bit and 64-bit programs.
; smoke.ps1 builds abi.dll from abi.rs, and compares the answers with abi.txt, which is what the original wrote.
[Setup]
AppName=Abi
AppVersion=1.0
DefaultDirName={tmp}
Uninstallable=no
PrivilegesRequired=lowest
OutputBaseFilename=abi-setup
SetupArchitecture=x86

[Files]
Source: "{#Library}"; DestName: "abi.dll"; Flags: dontcopy

[Code]
type
  TRec8 = record A, B: Integer; end;
  TRec12 = record A, B, C: Integer; end;
  TRec4 = record A, B: SmallInt; end;
  TMethod2 = function(A, B, C, D: Integer): Integer;
function StdMix(A: Integer; B: Byte; C: SmallInt; D, E: Integer): Integer; external 'StdMix@files:abi.dll stdcall';
function StdWide(A: Integer; B: Int64; C: Integer): Int64; external 'StdWide@files:abi.dll stdcall';
function StdReal(A: Integer; B: Double; C: Single): Double; external 'StdReal@files:abi.dll stdcall';
function StdRec(R: TRec8; T: Integer): Integer; external 'StdRec@files:abi.dll stdcall';
function StdRet(A, B: Integer): TRec12; external 'StdRet@files:abi.dll stdcall';
function StdRet4(A, B: Integer): TRec4; external 'StdRet4@files:abi.dll stdcall';
function StdExt(V: Extended): Extended; external 'StdExt@files:abi.dll stdcall';
function StdSingle(V: Single): Single; external 'StdSingle@files:abi.dll stdcall';
function StdCur(V: Currency): Currency; external 'StdCur@files:abi.dll stdcall';
function CMix(A: Integer; B: Byte; C: SmallInt; D, E: Integer): Integer; external 'CMix@files:abi.dll cdecl';
function CWide(A: Integer; B: Int64; C: Integer): Int64; external 'CWide@files:abi.dll cdecl';
function CReal(A: Integer; B: Double; C: Single): Double; external 'CReal@files:abi.dll cdecl';
function CRec(R: TRec8; T: Integer): Integer; external 'CRec@files:abi.dll cdecl';
function CRet(A, B: Integer): TRec12; external 'CRet@files:abi.dll cdecl';
function CRet4(A, B: Integer): TRec4; external 'CRet4@files:abi.dll cdecl';
function CExt(V: Extended): Extended; external 'CExt@files:abi.dll cdecl';
function CSingle(V: Single): Single; external 'CSingle@files:abi.dll cdecl';
function RegMix(A: Integer; B: Byte; C: SmallInt; D, E: Integer): Integer; external 'RegMix@files:abi.dll register';
function RegWide(A: Integer; B: Int64; C: Integer): Int64; external 'RegWide@files:abi.dll register';
function RegReal(A: Integer; B: Double; C: Single): Double; external 'RegReal@files:abi.dll register';
function RegRec(R: TRec8; T: Integer): Integer; external 'RegRec@files:abi.dll register';
function RegRet(A, B: Integer): TRec12; external 'RegRet@files:abi.dll register';
function RegVar(var A: Integer; const S: String): Integer; external 'RegVar@files:abi.dll register';
function PasMix(A: Integer; B: Byte; C: SmallInt; D, E: Integer): Integer; external 'PasMix@files:abi.dll pascal';
function PasRet(A, B: Integer): TRec12; external 'PasRet@files:abi.dll pascal';
function CallMix(F: Longword; A: Integer): Integer; external 'CallMix@files:abi.dll stdcall';
function CallWide(F: Longword): Int64; external 'CallWide@files:abi.dll stdcall';
function CallReal(F: Longword): Double; external 'CallReal@files:abi.dll stdcall';
function CallVar(F: Longword; V: Integer): Integer; external 'CallVar@files:abi.dll stdcall';
function CallMethod(F: TMethod2; A, B: Integer): Integer; external 'CallMethod@files:abi.dll stdcall';

var
  Answers: String;

function CbMix(A, B, C, D, E: Integer): Integer;
begin
  Result := A + B * 10 + C * 100 + D * 1000 + E * 10000;
end;

function CbWide(A, B: Integer): Int64;
begin
  Result := Int64(A) * 10000000000 + B;
end;

function CbReal(A, B: Integer): Double;
begin
  Result := A + B / 4;
end;

procedure CbVar(var A: Integer; B: Integer);
begin
  A := A * B;
end;

function Method2(A, B, C, D: Integer): Integer;
begin
  Result := A + B * 10 + C * 100 + D * 1000;
end;

procedure L(Name, Value: String);
begin
  Answers := Answers + Name + ' ' + Value + #13#10;
end;

procedure R12(N: String; R: TRec12);
begin
  L(N, Format('%d %d %d', [R.A, R.B, R.C]));
end;

function InitializeSetup: Boolean;
var
  R: TRec8; R4: TRec4; I: Integer; E: Extended; S: String; C: Currency;
begin
  L('bits', Format('%d %d %d', [Ord(IsWin64), Ord(Is64BitInstallMode), Ord(IsCurrentProcess64Bit)]));
  L('sizes', Format('%d %d %d', [SizeOf(E), SizeOf(S), SizeOf(R)]));
  L('StdMix', IntToStr(StdMix(1, 2, 3, 4, 5)));
  L('StdWide', IntToStr(StdWide(1, 20000000000, 3)));
  L('StdReal', FloatToStr(StdReal(1, 2.5, 3.25)));
  R.A := 1; R.B := 2;
  L('StdRec', IntToStr(StdRec(R, 3)));
  R12('StdRet', StdRet(5, 6));
  R4 := StdRet4(7, 8); L('StdRet4', Format('%d %d', [R4.A, R4.B]));
  E := 1.1; L('StdExt', FloatToStr(StdExt(E)));
  L('StdSingle', FloatToStr(StdSingle(1.25)));
  C := 12.3456; C := StdCur(C);
  L('StdCur', FloatToStr(C));
  L('CMix', IntToStr(CMix(1, 2, 3, 4, 5)));
  L('CWide', IntToStr(CWide(1, 20000000000, 3)));
  L('CReal', FloatToStr(CReal(1, 2.5, 3.25)));
  L('CRec', IntToStr(CRec(R, 3)));
  R12('CRet', CRet(5, 6));
  R4 := CRet4(7, 8); L('CRet4', Format('%d %d', [R4.A, R4.B]));
  L('CExt', FloatToStr(CExt(E)));
  L('CSingle', FloatToStr(CSingle(1.25)));
  L('RegMix', IntToStr(RegMix(1, 2, 3, 4, 5)));
  L('RegWide', IntToStr(RegWide(1, 20000000000, 3)));
  L('RegReal', FloatToStr(RegReal(1, 2.5, 3.25)));
  L('RegRec', IntToStr(RegRec(R, 3)));
  R12('RegRet', RegRet(5, 6));
  I := 1; L('RegVar', IntToStr(RegVar(I, 'hello')) + ' ' + IntToStr(I));
  L('PasMix', IntToStr(PasMix(1, 2, 3, 4, 5)));
  R12('PasRet', PasRet(5, 6));
  L('CallMix', IntToStr(CallMix(CreateCallback(@CbMix), 1)));
  L('CallWide', IntToStr(CallWide(CreateCallback(@CbWide))));
  L('CallReal', FloatToStr(CallReal(CreateCallback(@CbReal))));
  L('CallVar', IntToStr(CallVar(CreateCallback(@CbVar), 9)));
  L('CallMethod', IntToStr(CallMethod(@Method2, 3, 4)));
  Exec('>', 'cmd.exe /c exit 7', '', 0, ewWaitUntilTerminated, I); L('exec', IntToStr(I));
  ExecWithNativeSysDir('>', ExpandConstant('{win}\system32\cmd.exe') + ' /c if "%PROCESSOR_ARCHITECTURE%"=="AMD64" (exit 64) else (exit 32)', '', 0, ewWaitUntilTerminated, I); L('native', IntToStr(I));
  Exec(ExpandConstant('{cmd}'), '/c if "%PROCESSOR_ARCHITECTURE%"=="AMD64" (exit 64) else (exit 32)', '', 0, ewWaitUntilTerminated, I); L('wow', IntToStr(I));
  SaveStringToFile(ExpandConstant('{param:OUT}'), Answers, False);
  Result := False;
end;
