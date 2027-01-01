; Every language, with the pages that hold most of the texts. languages.ps1 takes pictures of them.

[Setup]
AppId=nsh-setup-languages
AppName=Language Test
AppVersion=1.0
DefaultDirName={autopf}\Language Test
DefaultGroupName=Language Test
PrivilegesRequired=lowest
DisableWelcomePage=no
DisableDirPage=no
DisableProgramGroupPage=no
LicenseFile=languages.iss
UserInfoPage=yes
DefaultUserInfoName=Nobody
OutputBaseFilename=languages-setup

[Languages]
Name: English; MessagesFile: "compiler:Default.isl"
#define Found
#define Handle
#sub Language
  #define Stem Copy(Found, 1, Len(Found) - 4)
Name: {#Stem}; MessagesFile: "compiler:Languages\{#Found}"
#endsub
#for {Handle = FindFirst(AddBackslash(CompilerPath) + "Languages\*.isl", 0), Found = Handle ? FindGetFileName(Handle) : ""; \
  Found != ""; Found = FindNext(Handle) ? FindGetFileName(Handle) : ""} Language

[Types]
Name: full; Description: {code:Text|FullInstallation}
Name: custom; Description: {code:Text|CustomInstallation}; Flags: iscustom

[Components]
Name: main; Description: Language Test; Types: full custom; Flags: fixed
Name: extra; Description: {cm:AdditionalIcons}; Types: full

[Tasks]
Name: desktop; Description: {cm:CreateDesktopIcon}; GroupDescription: {cm:AdditionalIcons}; Flags: unchecked

[Files]
Source: languages.iss; DestDir: {app}; Components: main
Source: languages.ps1; DestDir: {app}; Components: extra

[Icons]
Name: {group}\Language Test; Filename: {app}\languages.iss
Name: {autodesktop}\Language Test; Filename: {app}\languages.iss; Tasks: desktop

[Run]
Filename: {app}\languages.iss; Description: {cm:LaunchProgram,Language Test}; Flags: postinstall shellexec skipifsilent unchecked

[Code]
function Text(Name: String): String;
begin
  if Name = 'FullInstallation' then
    Result := SetupMessage(msgFullInstallation)
  else
    Result := SetupMessage(msgCustomInstallation);
end;
