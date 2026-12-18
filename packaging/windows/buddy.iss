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

[Files]
Source: "{#SourceDir}\ravenswatch-buddy.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\target\ThirdPartyNotices.txt"; DestDir: "{app}\licenses"; Flags: ignoreversion
Source: "..\..\data\germania-one\OFL.txt"; DestDir: "{app}\licenses"; DestName: "GermaniaOne-OFL.txt"; Flags: ignoreversion

[Icons]
Name: "{group}\Ravenswatch Buddy"; Filename: "{app}\ravenswatch-buddy.exe"

[Run]
Filename: "{app}\ravenswatch-buddy.exe"; Description: "Open Ravenswatch Buddy"; Flags: nowait postinstall skipifsilent
