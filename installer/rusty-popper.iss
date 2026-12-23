; Rusty Popper installer (Inno Setup 6.3 or newer).
;
; Built by .github/workflows/installer-build.yml (called by release.yml for
; each release) from the release's rusty-popper-vX-windows-x64.zip, so it
; installs exactly the files the zip (and the in-app updater) ships. To build it by hand, unzip a release and run:
;
;   ISCC /DAppVersion=0.2.59 /DSourceDir=C:\path\to\rusty-popper /DOutputDir=C:\out installer\rusty-popper.iss
;
; What it does:
; - asks which tables to show: PinUP Popper's, Visual Pinball X 10.9's, or both
;   (10.9's as a playlist on Popper's Home); or /SOURCE=both|popper|vpx
; - finds PinUP Popper the way the app does (the default C:\vPinball\PinUPSystem,
;   then PinUpPlayer's registration, then the usual folders on every drive);
;   the folder can be changed on its own page, or with /POPPER=<dir>
; - finds VPX 10.9 (from its own settings' table folders, then the top two
;   folder levels of every drive); its folder and tables folder can be
;   changed on their own page, or with /VPX=<dir> /VPXTABLES=<dir>
; - saves those choices under [paths] in rusty-popper.toml
; - installs to a RustyPopper folder beside PinUPSystem (C:\vPinball\RustyPopper),
;   or beside VPX 10.9's folder when there's no Popper
; - upgrades in place: program files are replaced, rusty-popper.toml is kept
; - closes a running Rusty Popper first
; - optional: desktop shortcut (on), start at boot instead of Popper (off)
;   (says so if setting up start at boot didn't work)
; - doesn't offer to start Rusty Popper while Popper's own menu is running

#ifndef AppVersion
  #define AppVersion "0.0.0"
#endif
#ifndef SourceDir
  #define SourceDir "..\dist\rusty-popper"
#endif
#ifndef OutputDir
  #define OutputDir "..\dist"
#endif

#define AppName "Rusty Popper"
#define AppExe "rusty-popper.exe"
#define RepoUrl "https://github.com/bca3244/rusty-popper"

[Setup]
AppId={{D9D36780-25DF-497C-B3F9-84DE07204371}
AppName={#AppName}
AppVersion={#AppVersion}
AppVerName={#AppName} {#AppVersion}
AppPublisher=Rusty Popper contributors
AppPublisherURL={#RepoUrl}
AppSupportURL={#RepoUrl}/issues
AppUpdatesURL={#RepoUrl}/releases
VersionInfoVersion={#AppVersion}
DefaultDirName={code:DefaultInstallDir}
UsePreviousAppDir=yes
; Skip the folder page when upgrading an install made by this setup.
DisableDirPage=auto
DisableProgramGroupPage=yes
DefaultGroupName={#AppName}
; The app writes next to its exe (settings, logo cache, updates), so it has
; to live in a folder the user can write to: no admin install.
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0
OutputDir={#OutputDir}
OutputBaseFilename=RustyPopper-Setup
SetupIconFile=..\crates\rp-app\assets\rusty-popper.ico
UninstallDisplayIcon={app}\{#AppExe}
UninstallDisplayName={#AppName}
Compression=lzma2/ultra64
SolidCompression=yes
WizardStyle=modern
; Setup closes Rusty Popper itself (PrepareToInstall), not via Restart Manager.
CloseApplications=no

[Tasks]
Name: "desktopicon"; Description: "Create a &desktop shortcut"
Name: "startup"; Description: "&Start Rusty Popper at boot instead of PinUP Popper (asks for administrator rights)"; Flags: unchecked

[InstallDelete]
; A previous in-app update's leftovers: the fresh files replace them.
Type: files; Name: "{app}\update-pending.json"
Type: filesandordirs; Name: "{app}\rollback"
Type: filesandordirs; Name: "{app}\update"

[Files]
Source: "{#SourceDir}\*"; Excludes: "rusty-popper.toml"; DestDir: "{app}"; Flags: ignoreversion
; Settings: only on a fresh install, and left behind on uninstall.
Source: "{#SourceDir}\rusty-popper.toml"; DestDir: "{app}"; Flags: onlyifdoesntexist uninsneveruninstall

[Icons]
Name: "{autoprograms}\{#AppName}"; Filename: "{app}\{#AppExe}"; WorkingDir: "{app}"
Name: "{autodesktop}\{#AppName}"; Filename: "{app}\{#AppExe}"; WorkingDir: "{app}"; Tasks: desktopicon

[Run]
Filename: "powershell.exe"; Parameters: "-NoProfile -ExecutionPolicy Bypass -File ""{app}\Enable-RustyPopperStartup.ps1"" -ExePath ""{app}\{#AppExe}"""; WorkingDir: "{app}"; Tasks: startup; Flags: runhidden waituntilterminated; StatusMsg: "Setting Rusty Popper to start at boot..."; AfterInstall: CheckStartupTask
; Not offered while PinUP Popper's own menu is running: two front ends would fight over the screens.
Filename: "{app}\{#AppExe}"; WorkingDir: "{app}"; Description: "Start Rusty Popper now"; Flags: postinstall nowait skipifsilent; Check: CanStartNow

[UninstallDelete]
; What the app makes next to itself. rusty-popper.toml and backups\ stay.
Type: filesandordirs; Name: "{app}\cache"
Type: filesandordirs; Name: "{app}\remote-certificate"
Type: filesandordirs; Name: "{app}\rollback"
Type: filesandordirs; Name: "{app}\update"
Type: files; Name: "{app}\update-pending.json"
Type: files; Name: "{app}\rusty-popper.log"
Type: files; Name: "{app}\rusty-popper.old.log"
Type: files; Name: "{app}\vpx-10.9-wheel.png"

[Code]
const
  DefaultPopperDir = 'C:\vPinball\PinUPSystem';
  InstanceMutex = 'Local\RustyPopperMenu';
  StartupTask = 'Run Rusty Popper';

  ModeBoth = 0;
  ModePopper = 1;
  ModeVpx = 2;

var
  ChoicePage: TInputOptionWizardPage;
  PopperPage, VpxPage: TInputDirWizardPage;
  PopperDir: String;
  { VPX 10.9 as found: its folder and the tables folder its settings name. }
  FoundVpx, FoundVpxTables: String;
  { The install folder Setup last suggested. }
  AutoDir: String;
  ChoiceShown: Boolean;
  MenuChecked, MenuRunning: Boolean;

function HasDb(const Dir: String): Boolean;
begin
  Result := (Dir <> '') and FileExists(AddBackslash(Dir) + 'PUPDatabase.db');
end;

{ The folder of PinUpPlayer.exe as registered with Windows (Popper's installer
  registers it as a COM server), as discover.rs does. }
function RegisteredPopperDir: String;
var
  Clsid, Server, Exe: String;
  P: Integer;
begin
  Result := '';
  if not RegQueryStringValue(HKCR, 'PinUpPlayer.PinDisplay\Clsid', '', Clsid) then
    Exit;
  if not RegQueryStringValue(HKCR, 'WOW6432Node\CLSID\' + Clsid + '\LocalServer32', '', Server) then
    if not RegQueryStringValue(HKCR, 'CLSID\' + Clsid + '\LocalServer32', '', Server) then
      Exit;
  Server := Trim(Server);
  if Copy(Server, 1, 1) = '"' then begin
    Exe := Copy(Server, 2, Length(Server));
    P := Pos('"', Exe);
    if P > 0 then
      Exe := Copy(Exe, 1, P - 1);
  end else begin
    P := Pos('.exe', Lowercase(Server));
    if P > 0 then
      Exe := Copy(Server, 1, P + 3)
    else
      Exe := Server;
  end;
  Result := ExtractFileDir(Trim(Exe));
end;

{ The usual PinUPSystem locations on every drive, then any top-level folder
  with a PinUPSystem inside it. }
function ScanDrives: String;
var
  Letter, I, Count: Integer;
  Root: String;
  Usual: array of String;
  Rec: TFindRec;
begin
  Result := '';
  SetArrayLength(Usual, 7);
  Usual[0] := 'vPinball\PinUPSystem';
  Usual[1] := 'PinUPSystem';
  Usual[2] := 'Pinball\PinUPSystem';
  Usual[3] := 'Visual Pinball\PinUPSystem';
  Usual[4] := 'PinUP\PinUPSystem';
  Usual[5] := 'Games\PinUPSystem';
  Usual[6] := 'Games\vPinball\PinUPSystem';
  for Letter := Ord('C') to Ord('Z') do begin
    Root := Chr(Letter) + ':\';
    if not DirExists(Root) then
      Continue;
    for I := 0 to GetArrayLength(Usual) - 1 do
      if HasDb(Root + Usual[I]) then begin
        Result := Root + Usual[I];
        Exit;
      end;
    if FindFirst(Root + '*', Rec) then begin
      try
        Count := 0;
        repeat
          if (Rec.Attributes and FILE_ATTRIBUTE_DIRECTORY <> 0) and HasDb(Root + Rec.Name + '\PinUPSystem') then begin
            Result := Root + Rec.Name + '\PinUPSystem';
            Exit;
          end;
          Count := Count + 1;
        until (Count >= 400) or not FindNext(Rec);
      finally
        FindClose(Rec);
      end;
    end;
  end;
end;

function DetectPopper: String;
begin
  Result := RemoveBackslashUnlessRoot(Trim(ExpandConstant('{param:POPPER|}')));
  if Result <> '' then
    Exit;
  Result := DefaultPopperDir;
  if HasDb(Result) then
    Exit;
  Result := RegisteredPopperDir;
  if HasDb(Result) then
    Exit;
  Result := ScanDrives;
end;

{ The VPinballX exe in Dir, or ''. When Strict (a folder found by
  searching, not one the user named), only if it looks like VPX 10.9: VPX's
  own frontend assets (new in 10.9) or "10.9" in the folder name, as the app
  checks (discover.rs). }
function VpxExe(const Dir: String; Strict: Boolean): String;
var
  Rec: TFindRec;
  Name: String;
begin
  Result := '';
  if (Dir = '') or not DirExists(Dir) then
    Exit;
  if FileExists(AddBackslash(Dir) + 'VPinballX_BGFX64.exe') then
    Result := 'VPinballX_BGFX64.exe'
  else if FindFirst(AddBackslash(Dir) + 'VPinballX*.exe', Rec) then begin
    Result := Rec.Name;
    FindClose(Rec);
  end;
  Name := Lowercase(ExtractFileName(RemoveBackslashUnlessRoot(Dir)));
  if (Result <> '') and Strict and not DirExists(AddBackslash(Dir) + 'assets\frontend')
     and (Pos('10.9', Name) = 0) and (Pos('10_9', Name) = 0) then
    Result := '';
end;

{ VPX's settings: a portable install keeps them next to the exe, else
  %APPDATA%\VPinballX\10.9. }
function VpxIni(const Root: String): String;
begin
  Result := AddBackslash(Root) + 'VPinballX.ini';
  if (Root = '') or not FileExists(Result) then
    Result := ExpandConstant('{userappdata}\VPinballX\10.9\VPinballX.ini');
end;

{ The first of the table folders VPX's settings name ([Frontend] TableFolders,
  ; between them), else a Tables folder in its own. }
function VpxTablesFor(const Root: String): String;
var
  P: Integer;
begin
  Result := Trim(GetIniString('Frontend', 'TableFolders', '', VpxIni(Root)));
  P := Pos(';', Result);
  if P > 0 then
    Result := Trim(Copy(Result, 1, P - 1));
  Result := RemoveBackslashUnlessRoot(Result);
  if (Result = '') or not DirExists(Result) then begin
    Result := AddBackslash(Root) + 'Tables';
    if (Root = '') or not DirExists(Result) then
      Result := '';
  end;
end;

{ Every drive's top-level folders, and one level inside those that sound like
  pinball (C:\VPinballX_BGFX-10.9.0, C:\vPinball\VPX109). }
function ScanDrivesForVpx: String;
var
  Letter, Count, Count2: Integer;
  Root, Dir, Lower: String;
  Rec, Rec2: TFindRec;
begin
  Result := '';
  for Letter := Ord('C') to Ord('Z') do begin
    Root := Chr(Letter) + ':\';
    if not DirExists(Root) then
      Continue;
    if FindFirst(Root + '*', Rec) then begin
      try
        Count := 0;
        repeat
          if (Rec.Attributes and FILE_ATTRIBUTE_DIRECTORY <> 0) and (Rec.Name <> '.') and (Rec.Name <> '..') then begin
            Dir := Root + Rec.Name;
            if VpxExe(Dir, True) <> '' then begin
              Result := Dir;
              Exit;
            end;
            Lower := Lowercase(Rec.Name);
            if (Pos('pinball', Lower) > 0) or (Pos('vpx', Lower) > 0) or (Pos('games', Lower) > 0) then
              if FindFirst(Dir + '\*', Rec2) then begin
                try
                  Count2 := 0;
                  repeat
                    if (Rec2.Attributes and FILE_ATTRIBUTE_DIRECTORY <> 0) and (Rec2.Name <> '.') and (Rec2.Name <> '..')
                       and (VpxExe(Dir + '\' + Rec2.Name, True) <> '') then begin
                      Result := Dir + '\' + Rec2.Name;
                      Exit;
                    end;
                    Count2 := Count2 + 1;
                  until (Count2 >= 200) or not FindNext(Rec2);
                finally
                  FindClose(Rec2);
                end;
              end;
          end;
          Count := Count + 1;
        until (Count >= 400) or not FindNext(Rec);
      finally
        FindClose(Rec);
      end;
    end;
  end;
end;

{ VPX 10.9's folder: /VPX, else the folders around the table folders its
  settings name, else a search of the drives. }
function DetectVpx: String;
var
  Tables: String;
  P: Integer;
begin
  Result := RemoveBackslashUnlessRoot(Trim(ExpandConstant('{param:VPX|}')));
  if Result <> '' then
    Exit;
  Tables := Trim(GetIniString('Frontend', 'TableFolders', '', VpxIni('')));
  P := Pos(';', Tables);
  if P > 0 then
    Tables := Trim(Copy(Tables, 1, P - 1));
  Tables := RemoveBackslashUnlessRoot(Tables);
  if Tables <> '' then begin
    Result := ExtractFileDir(Tables);
    if VpxExe(Result, True) <> '' then
      Exit;
    Result := ExtractFileDir(Result);
    if VpxExe(Result, True) <> '' then
      Exit;
  end;
  Result := ScanDrivesForVpx;
end;

function CurMode: Integer;
begin
  Result := ChoicePage.SelectedValueIndex;
end;

function UsesPopper: Boolean;
begin
  Result := CurMode <> ModeVpx;
end;

function UsesVpx: Boolean;
begin
  Result := CurMode <> ModePopper;
end;

function VpxDir: String;
begin
  Result := RemoveBackslashUnlessRoot(Trim(VpxPage.Values[0]));
end;

function VpxTables: String;
begin
  Result := RemoveBackslashUnlessRoot(Trim(VpxPage.Values[1]));
end;

{ A RustyPopper folder beside PinUPSystem, or beside VPX 10.9's folder when
  Popper isn't used. }
function InstallDirFor(const Popper, Vpx: String): String;
begin
  if Popper <> '' then
    Result := AddBackslash(ExtractFileDir(RemoveBackslashUnlessRoot(Popper))) + 'RustyPopper'
  else if Vpx <> '' then
    Result := AddBackslash(ExtractFileDir(RemoveBackslashUnlessRoot(Vpx))) + 'RustyPopper'
  else
    Result := ExpandConstant('{sd}') + '\vPinball\RustyPopper';
end;

function DefaultInstallDir(Param: String): String;
begin
  if (PopperDir = '') or (Lowercase(ExpandConstant('{param:SOURCE|}')) = 'vpx') then
    AutoDir := InstallDirFor('', FoundVpx)
  else
    AutoDir := InstallDirFor(PopperDir, '');
  Result := AutoDir;
end;

{ Points the install folder at the folders chosen so far, unless it was
  changed by hand. }
procedure UpdateInstallDir;
var
  Dir: String;
begin
  if WizardForm.PrevAppDir <> '' then
    Exit;
  if UsesPopper then
    Dir := InstallDirFor(PopperDir, '')
  else
    Dir := InstallDirFor('', VpxDir);
  if (CompareText(WizardForm.DirEdit.Text, AutoDir) = 0) or (WizardForm.DirEdit.Text = '') then
    WizardForm.DirEdit.Text := Dir;
  AutoDir := Dir;
end;

function IsUpgrade: Boolean;
begin
  Result := (WizardForm.PrevAppDir <> '') or FileExists(AddBackslash(WizardDirValue) + '{#AppExe}');
end;

{ Whether Line (lower case, trimmed) sets Key. }
function IsKey(const Line, Key: String): Boolean;
begin
  Result := (Copy(Line, 1, Length(Key)) = Key) and (Copy(Trim(Copy(Line, Length(Key) + 1, Length(Line))), 1, 1) = '=');
end;

{ What the [paths] table of a rusty-popper.toml (its bytes in Raw) holds.
  PathsEnd: where the line after its [paths] header starts (0 if there's
  none). InlinePaths: paths is an inline table instead, which Setup leaves
  alone. }

procedure ScanToml(const Raw: AnsiString; var PathsEnd: Integer; var InlinePaths, HasPopperDir, HasSource, HasVpxDir, HasVpxTables: Boolean);
var
  I, Start, Len: Integer;
  Line: String;
  InPaths: Boolean;
begin
  PathsEnd := 0;
  InlinePaths := False;
  HasPopperDir := False;
  HasSource := False;
  HasVpxDir := False;
  HasVpxTables := False;
  InPaths := False;
  Len := Length(Raw);
  Start := 1;
  while Start <= Len do begin
    I := Start;
    while (I <= Len) and (Raw[I] <> #10) do
      I := I + 1;
    Line := Lowercase(Trim(String(Copy(Raw, Start, I - Start))));
    if Copy(Line, 1, 1) = '[' then begin
      InPaths := (Copy(Line, 1, 7) = '[paths]');
      if InPaths and (PathsEnd = 0) then
        PathsEnd := I + 1;
    end else if InPaths then begin
      if IsKey(Line, 'popper_dir') then HasPopperDir := True;
      if IsKey(Line, 'source') then HasSource := True;
      if IsKey(Line, 'vpx_dir') then HasVpxDir := True;
      if IsKey(Line, 'vpx_tables') then HasVpxTables := True;
    end else if (PathsEnd = 0) and IsKey(Line, 'paths') then
      InlinePaths := True;
    Start := I + 1;
  end;
end;

{ On an upgrade: whether to ask about VPX 10.9 (it's here now, and the
  settings say nothing yet about where the tables come from). }
function UpgradeAsksVpx: Boolean;
var
  Raw: AnsiString;
  PathsEnd: Integer;
  InlinePaths, HasPopperDir, HasSource, HasVpxDir, HasVpxTables: Boolean;
begin
  Result := False;
  if FoundVpx = '' then
    Exit;
  if not LoadStringFromFile(AddBackslash(WizardForm.PrevAppDir) + 'rusty-popper.toml', Raw) then
    Raw := '';
  ScanToml(Raw, PathsEnd, InlinePaths, HasPopperDir, HasSource, HasVpxDir, HasVpxTables);
  Result := not InlinePaths and not HasSource and not HasVpxDir;
end;

function InitializeSetup: Boolean;
begin
  PopperDir := DetectPopper;
  FoundVpx := DetectVpx;
  if FoundVpx <> '' then
    FoundVpxTables := VpxTablesFor(FoundVpx);
  Result := True;
end;

procedure InitializeWizard;
var
  Intro, Found, Param: String;
  Mode: Integer;
begin
  if (PopperDir <> '') and (FoundVpx <> '') then
    Found := 'Setup found both PinUP Popper and Visual Pinball X 10.9.'
  else if PopperDir <> '' then
    Found := 'Setup found PinUP Popper, but not Visual Pinball X 10.9.'
  else if FoundVpx <> '' then
    Found := 'Setup found Visual Pinball X 10.9, but not PinUP Popper.'
  else
    Found := 'Setup couldn''t find PinUP Popper or Visual Pinball X 10.9: pick the one you use, and Setup asks for its folder next.';
  ChoicePage := CreateInputOptionPage(wpWelcome, 'Tables', 'Which tables should Rusty Popper show?',
    Found + ' This can be changed later under [paths] in rusty-popper.toml.', True, False);
  ChoicePage.Add('PinUP Popper''s and Visual Pinball X 10.9''s (10.9''s tables are a "VPX 10.9" playlist on Popper''s Home)');
  ChoicePage.Add('PinUP Popper''s only');
  ChoicePage.Add('Visual Pinball X 10.9''s only (one A-Z wheel)');
  Param := Lowercase(Trim(ExpandConstant('{param:SOURCE|}')));
  if Param = 'both' then
    Mode := ModeBoth
  else if Param = 'popper' then
    Mode := ModePopper
  else if Param = 'vpx' then
    Mode := ModeVpx
  else if (FoundVpx <> '') and (PopperDir <> '') then
    Mode := ModeBoth
  else if (FoundVpx <> '') then
    Mode := ModeVpx
  else
    Mode := ModePopper;
  ChoicePage.SelectedValueIndex := Mode;

  if PopperDir <> '' then
    Intro := 'Setup found PinUP Popper in the folder below. Change it if that''s not the one.'
  else
    Intro := 'Setup couldn''t find PinUP Popper. Pick its PinUPSystem folder (the one holding PUPDatabase.db).';
  PopperPage := CreateInputDirPage(ChoicePage.ID, 'PinUP Popper', 'Where is PinUP Popper installed?',
    Intro + #13#10#13#10 + 'Rusty Popper uses Popper''s games, media and controller setup, and installs into a RustyPopper folder beside it.',
    False, '');
  PopperPage.Add('PinUPSystem folder:');
  PopperPage.Values[0] := PopperDir;

  if FoundVpx <> '' then
    Intro := 'Setup found Visual Pinball X 10.9 in the folder below. Change it if that''s not the one.'
  else
    Intro := 'Setup couldn''t find Visual Pinball X 10.9. Pick its folder (the one holding VPinballX_BGFX64.exe).';
  VpxPage := CreateInputDirPage(PopperPage.ID, 'Visual Pinball X 10.9', 'Where is Visual Pinball X 10.9 installed?',
    Intro + #13#10#13#10 + 'Rusty Popper shows the tables in the tables folder (and the folders inside it), with the media in each table''s medias folder, and uses VPX''s own button setup.',
    False, '');
  VpxPage.Add('VPX 10.9 folder:');
  VpxPage.Add('Tables folder:');
  VpxPage.Values[0] := FoundVpx;
  VpxPage.Values[1] := RemoveBackslashUnlessRoot(Trim(ExpandConstant('{param:VPXTABLES|}')));
  if VpxPage.Values[1] = '' then
    VpxPage.Values[1] := FoundVpxTables;
end;

function ShouldSkipPage(PageID: Integer): Boolean;
begin
  Result := False;
  { An upgrade of this setup's install already knows where Popper is; it
    asks about VPX 10.9 only if that's new. }
  if PageID = ChoicePage.ID then
    Result := (WizardForm.PrevAppDir <> '') and not UpgradeAsksVpx
  else if PageID = PopperPage.ID then
    Result := (WizardForm.PrevAppDir <> '') or not UsesPopper
  else if PageID = VpxPage.ID then
    Result := not UsesVpx or ((WizardForm.PrevAppDir <> '') and not ChoiceShown);
end;

function NextButtonClick(CurPageID: Integer): Boolean;
var
  Dir, Tables: String;
begin
  Result := True;
  if CurPageID = ChoicePage.ID then
    UpdateInstallDir
  else if CurPageID = PopperPage.ID then begin
    Dir := RemoveBackslashUnlessRoot(Trim(PopperPage.Values[0]));
    if Dir = '' then begin
      SuppressibleMsgBox('Pick PinUP Popper''s PinUPSystem folder, or go back and choose Visual Pinball X 10.9''s tables only.', mbError, MB_OK, IDOK);
      Result := False;
      Exit;
    end;
    if not HasDb(Dir) then
      if SuppressibleMsgBox('There''s no PUPDatabase.db in "' + Dir + '", so this doesn''t look like PinUP Popper''s PinUPSystem folder.' + #13#10#13#10 +
           'Continue anyway?', mbConfirmation, MB_YESNO or MB_DEFBUTTON2, IDYES) <> IDYES then begin
        Result := False;
        Exit;
      end;
    PopperDir := Dir;
    UpdateInstallDir;
  end else if CurPageID = VpxPage.ID then begin
    Dir := VpxDir;
    Tables := VpxTables;
    if Dir = '' then begin
      SuppressibleMsgBox('Pick Visual Pinball X 10.9''s folder, or go back and choose PinUP Popper''s tables only.', mbError, MB_OK, IDOK);
      Result := False;
      Exit;
    end;
    if VpxExe(Dir, False) = '' then
      if SuppressibleMsgBox('There''s no VPinballX exe in "' + Dir + '", so this doesn''t look like Visual Pinball X 10.9''s folder.' + #13#10#13#10 +
           'Continue anyway?', mbConfirmation, MB_YESNO or MB_DEFBUTTON2, IDYES) <> IDYES then begin
        Result := False;
        Exit;
      end;
    if Tables = '' then begin
      { Picked a different VPX folder: its own tables folder, if any. }
      Tables := VpxTablesFor(Dir);
      VpxPage.Values[1] := Tables;
      if Tables = '' then begin
        SuppressibleMsgBox('Pick the folder with your Visual Pinball X 10.9 tables.', mbError, MB_OK, IDOK);
        Result := False;
        Exit;
      end;
    end;
    if not DirExists(Tables) then
      if SuppressibleMsgBox('"' + Tables + '" doesn''t exist.' + #13#10#13#10 + 'Continue anyway?',
           mbConfirmation, MB_YESNO or MB_DEFBUTTON2, IDYES) <> IDYES then begin
        Result := False;
        Exit;
      end;
    UpdateInstallDir;
  end;
end;

function UpdateReadyMemo(Space, NewLine, MemoUserInfoInfo, MemoDirInfo, MemoTypeInfo,
  MemoComponentsInfo, MemoGroupInfo, MemoTasksInfo: String): String;
begin
  Result := MemoDirInfo + NewLine;
  if (WizardForm.PrevAppDir = '') and UsesPopper then
    Result := Result + NewLine + 'PinUP Popper:' + NewLine + Space + PopperDir + NewLine;
  if ((WizardForm.PrevAppDir = '') or ChoiceShown) and UsesVpx then
    Result := Result + NewLine + 'Visual Pinball X 10.9:' + NewLine + Space + VpxDir + NewLine +
      Space + 'Tables: ' + VpxTables + NewLine;
  if ((WizardForm.PrevAppDir = '') or ChoiceShown) and (CurMode = ModeBoth) then
    Result := Result + Space + '(a "VPX 10.9" playlist on Popper''s Home)' + NewLine;
  if IsUpgrade then
    Result := Result + NewLine + 'Upgrade:' + NewLine + Space +
      'The program files are replaced; your rusty-popper.toml settings are kept.' + NewLine;
  if MemoTasksInfo <> '' then
    Result := Result + NewLine + MemoTasksInfo + NewLine;
end;

procedure CloseRustyPopper;
var
  Code, I: Integer;
begin
  Exec(ExpandConstant('{sys}\taskkill.exe'), '/F /IM {#AppExe}', '', SW_HIDE, ewWaitUntilTerminated, Code);
  { Wait for the files to be let go. }
  for I := 1 to 20 do begin
    if not CheckForMutexes(InstanceMutex) then
      Break;
    Sleep(250);
  end;
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
begin
  Result := '';
  if CheckForMutexes(InstanceMutex) then begin
    if SuppressibleMsgBox('Rusty Popper is running. Setup will close it (and any game it started keeps running).',
         mbInformation, MB_OKCANCEL, IDOK) <> IDOK then begin
      Result := 'Rusty Popper is still running. Close it and run Setup again.';
      Exit;
    end;
    CloseRustyPopper;
  end;
end;

{ True when the "Run Rusty Popper" logon task exists and is enabled. }
function StartupTaskEnabled: Boolean;
var
  Code: Integer;
begin
  Result := Exec('powershell.exe',
    '-NoProfile -Command "if ((Get-ScheduledTask -TaskName ''' + StartupTask + ''' -ErrorAction SilentlyContinue).State -in ''Ready'',''Running'') { exit 0 } else { exit 1 }"',
    '', SW_HIDE, ewWaitUntilTerminated, Code) and (Code = 0);
end;

{ After the [Run] step that sets up start at boot: say so if it didn't work
  (the administrator prompt was declined, say), instead of finishing as if
  all were well. }
procedure CheckStartupTask;
begin
  if not StartupTaskEnabled then
    SuppressibleMsgBox('Rusty Popper couldn''t be set to start at boot (was the administrator prompt declined?).' + #13#10#13#10 +
      'PinUP Popper still starts at boot. To try again, right-click Enable-RustyPopperStartup.ps1 in ' +
      ExpandConstant('{app}') + ' and choose Run with PowerShell.', mbError, MB_OK, IDOK);
end;

{ True while PinUP Popper's own menu (PinUpMenu.exe) is running. }
function PopperMenuRunning: Boolean;
var
  Code: Integer;
begin
  if not MenuChecked then begin
    MenuRunning := Exec('powershell.exe',
      '-NoProfile -Command "if (Get-Process -Name PinUpMenu -ErrorAction SilentlyContinue) { exit 0 } else { exit 1 }"',
      '', SW_HIDE, ewWaitUntilTerminated, Code) and (Code = 0);
    MenuChecked := True;
  end;
  Result := MenuRunning;
end;

function CanStartNow: Boolean;
begin
  Result := not PopperMenuRunning;
end;

procedure CurPageChanged(CurPageID: Integer);
begin
  if CurPageID = ChoicePage.ID then
    ChoiceShown := True;
  if (CurPageID = wpFinished) and PopperMenuRunning then
    WizardForm.FinishedLabel.Caption := WizardForm.FinishedLabel.Caption + #13#10#13#10 +
      'PinUP Popper''s menu (PinUpMenu.exe) is running. Close it before you start Rusty Popper, so the two menus don''t fight over the screens.';
  if CurPageID = wpFinished then
    WizardForm.AdjustLabelHeight(WizardForm.FinishedLabel);
end;

{ S as a TOML basic string ("..." with \ and " escaped), so any folder name
  can be written, including one with a ' in it. }
function TomlString(S: String): String;
begin
  StringChangeEx(S, '\', '\\', True);
  StringChangeEx(S, '"', '\"', True);
  Result := '"' + S + '"';
end;

{ Text as UTF-8 bytes (by way of a temporary file: Pascal Script has no
  encoder), as the app reads the toml. }
function Utf8Bytes(const Lines: TArrayOfString): AnsiString;
var
  Tmp: String;
begin
  Result := '';
  Tmp := ExpandConstant('{tmp}\paths.txt');
  if SaveStringsToUTF8FileWithoutBOM(Tmp, Lines, False) then
    LoadStringFromFile(Tmp, Result);
  DeleteFile(Tmp);
end;

procedure AddLine(var Lines: TArrayOfString; const Line: String);
begin
  SetArrayLength(Lines, GetArrayLength(Lines) + 1);
  Lines[GetArrayLength(Lines) - 1] := Line;
end;

{ Saves the choices under [paths] in rusty-popper.toml: only keys it doesn't
  have yet, so nothing set by hand is changed. On an upgrade only when the
  VPX 10.9 question was asked. }
procedure SaveChoices;
var
  Toml: String;
  Raw, Block: AnsiString;
  Lines: TArrayOfString;
  PathsEnd: Integer;
  InlinePaths, HasPopperDir, HasSource, HasVpxDir, HasVpxTables: Boolean;
begin
  if (WizardForm.PrevAppDir <> '') and not ChoiceShown then
    Exit;
  Toml := ExpandConstant('{app}\rusty-popper.toml');
  if not LoadStringFromFile(Toml, Raw) then
    Raw := '';
  ScanToml(Raw, PathsEnd, InlinePaths, HasPopperDir, HasSource, HasVpxDir, HasVpxTables);
  if InlinePaths then begin
    Log('rusty-popper.toml has paths = { ... }; not changing it');
    Exit;
  end;
  SetArrayLength(Lines, 0);
  { The app finds Popper's default folder straight away anyway. }
  if UsesPopper and (WizardForm.PrevAppDir = '') and not HasPopperDir and (PopperDir <> '')
     and (CompareText(PopperDir, DefaultPopperDir) <> 0) then
    AddLine(Lines, 'popper_dir = ' + TomlString(PopperDir));
  if not HasSource then
    if CurMode = ModeVpx then
      AddLine(Lines, 'source = "vpx"')
    else if (CurMode = ModePopper) and (FoundVpx <> '') then
      { Turned down: otherwise the app would find VPX 10.9 and show it. }
      AddLine(Lines, 'source = "popper"');
  if UsesVpx then begin
    if not HasVpxDir and (VpxDir <> '') then
      AddLine(Lines, 'vpx_dir = ' + TomlString(VpxDir));
    { VPX's own settings name every table folder; only a different one needs saving. }
    if not HasVpxTables and (VpxTables <> '') and (CompareText(VpxTables, VpxTablesFor(VpxDir)) <> 0) then
      AddLine(Lines, 'vpx_tables = ' + TomlString(VpxTables));
  end;
  if GetArrayLength(Lines) = 0 then
    Exit;
  Block := Utf8Bytes(Lines);
  if Block = '' then begin
    Log('Couldn''t write the [paths] settings');
    Exit;
  end;
  if PathsEnd > 0 then begin
    if PathsEnd > Length(Raw) then
      Raw := Raw + #13#10;
    Raw := Copy(Raw, 1, PathsEnd - 1) + Block + Copy(Raw, PathsEnd, Length(Raw));
  end else begin
    if (Raw <> '') and (Raw[Length(Raw)] <> #10) then
      Raw := Raw + #13#10;
    Raw := Raw + #13#10 + '[paths]' + #13#10 + Block;
  end;
  if not SaveStringToFile(Toml, Raw, False) then
    Log('Couldn''t save ' + Toml);
end;

procedure CurStepChanged(CurStep: TSetupStep);
begin
  if CurStep = ssPostInstall then
    SaveChoices;
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
var
  Code: Integer;
  Script: String;
begin
  if CurUninstallStep <> usUninstall then
    Exit;
  if CheckForMutexes(InstanceMutex) then
    CloseRustyPopper;
  { Don't leave the cabinet starting a front end that's gone: hand boot back
    to Popper, and put back any Popper Startup folder shortcuts the enable
    script moved aside (the script asks for administrator rights). }
  Script := ExpandConstant('{app}\Disable-RustyPopperStartup.ps1');
  if FileExists(Script) and (StartupTaskEnabled or FileExists(ExpandConstant('{app}\disabled-startup\startup-items.json'))) then
    Exec('powershell.exe', '-NoProfile -ExecutionPolicy Bypass -File "' + Script + '"', ExpandConstant('{app}'),
      SW_HIDE, ewWaitUntilTerminated, Code);
end;
