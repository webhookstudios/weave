#define AppId "io.github.webhookstudios.Weave"
#define AppName "Weave"
#define AppPublisher "Webhook Studios"
#ifndef AppVersion
  #define AppVersion "1.0.0"
#endif

[Setup]
AppId={{#AppId}}
AppName={#AppName}
AppVersion={#AppVersion}
AppPublisher={#AppPublisher}
AppPublisherURL=https://github.com/webhookstudios/weave
DefaultDirName={autopf}\Weave
DefaultGroupName=Weave
LicenseFile=..\..\LICENSE-MIT
OutputDir=..\..\dist
OutputBaseFilename=Weave-{#AppVersion}-windows-x64-setup
SetupIconFile=..\icons\weave.ico
UninstallDisplayIcon={app}\weave.exe
Compression=lzma2
SolidCompression=yes
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
ChangesAssociations=yes
WizardStyle=modern

[Files]
Source: "..\..\target\release\weave.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\NOTICE"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\LICENSE-MIT"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\LICENSE-APACHE"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\Weave"; Filename: "{app}\weave.exe"
Name: "{autodesktop}\Weave"; Filename: "{app}\weave.exe"; Tasks: desktopicon

[Tasks]
Name: "desktopicon"; Description: "Create a desktop shortcut"; GroupDescription: "Additional shortcuts:"; Flags: unchecked

[Registry]
Root: HKCR; Subkey: ".pdf\OpenWithProgids"; ValueType: string; ValueName: "Weave.PDF"; ValueData: ""; Flags: uninsdeletevalue
Root: HKCR; Subkey: "Weave.PDF"; ValueType: string; ValueName: ""; ValueData: "PDF Document"; Flags: uninsdeletekey
Root: HKCR; Subkey: "Weave.PDF\DefaultIcon"; ValueType: string; ValueName: ""; ValueData: "{app}\weave.exe,0"
Root: HKCR; Subkey: "Weave.PDF\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\weave.exe"" ""%1"""

[Run]
Filename: "{app}\weave.exe"; Description: "Launch Weave"; Flags: nowait postinstall skipifsilent
