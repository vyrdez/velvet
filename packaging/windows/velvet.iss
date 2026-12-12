; Velvet Windows Installer (Inno Setup 6)
; Override version from CLI: ISCC.exe /DMyAppVersion=1.0.0 packaging\windows\velvet.iss

#define MyAppName "Velvet"
#ifndef MyAppVersion
  #define MyAppVersion "0.1.0"
#endif
#define MyAppPublisher "Vyrde"
#define MyAppExeName "Velvet.exe"

[Setup]
AppId={{7E8B6F6C-3A4A-4B2C-9E71-5E8D9B7E4A10}
AppName={#MyAppName}
AppVersion={#MyAppVersion}
AppVerName={#MyAppName} {#MyAppVersion}
AppPublisher={#MyAppPublisher}
DefaultDirName={autopf}\{#MyAppName}
DefaultGroupName={#MyAppName}
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
OutputDir=..\..\dist
OutputBaseFilename=Velvet-Setup-{#MyAppVersion}
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
SetupIconFile=..\..\crates\velvet-native\assets\velvet.ico
UninstallDisplayIcon={app}\{#MyAppExeName}
CloseApplications=yes
CloseApplicationsFilter=Velvet.exe
RestartApplications=no

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked

[Files]
; User data in %APPDATA%\Velvet is never overwritten or removed during upgrade.
Source: "..\..\dist\Velvet.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\dist\libmpv-2.dll"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\dist\yt-dlp.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\dist\assets\*"; DestDir: "{app}\assets"; Flags: ignoreversion recursesubdirs createallsubdirs skipifsourcedoesntexist

[Icons]
Name: "{autoprograms}\{#MyAppName}"; Filename: "{app}\{#MyAppExeName}"
Name: "{autodesktop}\{#MyAppName}"; Filename: "{app}\{#MyAppExeName}"; Tasks: desktopicon

[Run]
Filename: "{app}\{#MyAppExeName}"; Description: "{cm:LaunchProgram,{#StringChange(MyAppName, '&', '&&')}}"; Flags: nowait postinstall skipifsilent

[Code]
function HasRemoveCacheParam(): Boolean;
var
  I: Integer;
begin
  Result := False;
  for I := 1 to ParamCount do
  begin
    if CompareText(ParamStr(I), '/REMOVECACHE=1') = 0 then
    begin
      Result := True;
      Exit;
    end;
  end;
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
var
  CacheDir: String;
  PromptText: String;
begin
  if CurUninstallStep = usPostUninstall then
  begin
    CacheDir := ExpandConstant('{%TEMP}\velvet-cache');
    if DirExists(CacheDir) then
    begin
      if HasRemoveCacheParam() then
      begin
        DelTree(CacheDir, True, True, True);
      end
      else if not UninstallSilent then
      begin
        PromptText := 'Remove Velvet temporary stream cache?' + #13#10 +
          CacheDir + #13#10#13#10 +
          'Your profiles, library, and settings in %APPDATA%\Velvet will be preserved.';
        if MsgBox(PromptText, mbConfirmation, MB_YESNO or MB_DEFBUTTON2) = IDYES then
        begin
          DelTree(CacheDir, True, True, True);
        end;
      end;
    end;
  end;
end;
