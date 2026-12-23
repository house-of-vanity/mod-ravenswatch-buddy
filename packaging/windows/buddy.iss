[Setup]
AppId={{AD860892-56E4-4382-BCED-86E0A72A158D}
AppName=Ravenswatch Buddy
AppVersion={#AppVersion}
VersionInfoVersion={#AppVersion}
AppPublisher=pegasd
AppPublisherURL=https://github.com/pegasd/mod-ravenswatch-buddy
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
DefaultDirName={localappdata}\Programs\Ravenswatch Buddy
DefaultGroupName=Ravenswatch Buddy
DisableProgramGroupPage=yes
SetupIconFile=buddy.ico
UninstallDisplayIcon={app}\ravenswatch-buddy.exe
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
DisableReadyPage=no
AlwaysShowComponentsList=yes

[Types]
Name: "both"; Description: "Desktop Buddy and in-game overlay (recommended)"
Name: "viewer"; Description: "Desktop Buddy only"
Name: "overlay"; Description: "In-game overlay and recording only"
Name: "custom"; Description: "Custom installation"; Flags: iscustom

[Components]
Name: "viewer"; Description: "Desktop Buddy - browse local or remote runs and saves"; Types: viewer both
Name: "overlay"; Description: "Overlay - get suggestions and record runs"; Types: overlay both

[Files]
Source: "{#SourceDir}\BuddyViewer.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#SourceDir}\ravenswatch-buddy.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\target\ThirdPartyNotices.txt"; DestDir: "{app}\licenses"; Flags: ignoreversion
Source: "..\..\data\germania-one\OFL.txt"; DestDir: "{app}\licenses"; DestName: "GermaniaOne-OFL.txt"; Flags: ignoreversion

[Icons]
Name: "{group}\Ravenswatch Buddy"; Filename: "{app}\BuddyViewer.exe"; Components: viewer; Comment: "Browse recorded runs and saves"

Name: "{group}\Ravenswatch with Buddy"; Filename: "{app}\BuddyViewer.exe"; Parameters: "play --launch"; WorkingDir: "{app}"; Components: overlay

[Run]
Filename: "{app}\BuddyViewer.exe"; Description: "Open Desktop Buddy to browse recordings"; Components: viewer; Flags: nowait postinstall skipifsilent

[UninstallDelete]
Type: files; Name: "{app}\game.txt"

[Code]
var
  Paths: TInputDirWizardPage;

function GameDir(Param: String): String;
begin
  Result := RemoveBackslashUnlessRoot(Paths.Values[0]);
end;

function FindGame: String;
var
  SteamDir, Line, Folder, Candidate: String;
  Lines: TArrayOfString;
  I, LastQuote: Integer;
begin
  if not RegQueryStringValue(HKCU, 'Software\Valve\Steam', 'SteamPath', SteamDir) then
    SteamDir := ExpandConstant('{commonpf32}\Steam');
  StringChangeEx(SteamDir, '/', '\', True);
  Result := AddBackslash(SteamDir) + 'steamapps\common\Ravenswatch';
  if FileExists(Result + '\Ravenswatch.exe') then Exit;
  if not LoadStringsFromFile(AddBackslash(SteamDir) + 'steamapps\libraryfolders.vdf', Lines) then Exit;
  for I := 0 to GetArrayLength(Lines) - 1 do begin
    Line := Trim(Lines[I]);
    if CompareText(Copy(Line, 1, 6), '"path"') = 0 then begin
      Folder := Trim(Copy(Line, 7, Length(Line)));
      LastQuote := Length(Folder);
      if (LastQuote > 2) and (Copy(Folder, 1, 1) = '"') and (Copy(Folder, LastQuote, 1) = '"') then begin
        Folder := Copy(Folder, 2, LastQuote - 2);
        StringChangeEx(Folder, '\\', '\', True);
        Candidate := AddBackslash(Folder) + 'steamapps\common\Ravenswatch';
        if FileExists(Candidate + '\Ravenswatch.exe') then begin
          Result := Candidate;
          Exit;
        end;
      end;
    end;
  end;
end;

procedure InitializeWizard;
begin
  Paths := CreateInputDirPage(wpSelectComponents, 'Ravenswatch folder',
    'Where is Ravenswatch installed?', 'Select the folder containing Ravenswatch.exe. ' +
    'In Steam, use Manage > Browse local files.', False, '');
  Paths.Add('Game folder');
  Paths.Values[0] := ExpandConstant('{param:GAME}');
  if Paths.Values[0] = '' then begin
    Paths.Values[0] := GetPreviousData('GameFolder', '');
    if (Paths.Values[0] = '') or
       not FileExists(AddBackslash(Paths.Values[0]) + 'Ravenswatch.exe') then
      Paths.Values[0] := FindGame();
  end;
end;

procedure RegisterPreviousData(PreviousDataKey: Integer);
begin
  if WizardIsComponentSelected('overlay') then
    SetPreviousData(PreviousDataKey, 'GameFolder', GameDir(''));
end;

function ShouldSkipPage(PageID: Integer): Boolean;
begin
  Result := (PageID = Paths.ID) and not WizardIsComponentSelected('overlay');
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
begin
  Result := '';
  if WizardIsComponentSelected('overlay') and
     not FileExists(AddBackslash(GameDir('')) + 'Ravenswatch.exe') then
    Result := 'Select the Steam folder containing Ravenswatch.exe.';
end;

procedure CurStepChanged(CurStep: TSetupStep);
begin
  if (CurStep = ssPostInstall) and WizardIsComponentSelected('overlay') then
    if not SaveStringToFile(ExpandConstant('{app}\game.txt'), Utf8Encode(GameDir('')), False) then
      RaiseException('Could not save the selected game folder.');
end;
