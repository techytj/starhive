; Inno Setup script. Build: ISCC /DMyAppVersion=x.y.z packaging\windows\starhive.iss
#ifndef MyAppVersion
  #define MyAppVersion "0.0.0"
#endif

[Setup]
AppId={{8E3A6F2C-5B1D-4C7A-9F0E-2D4B6A8C1E3F}
AppName=STARHIVE
AppVersion={#MyAppVersion}
AppVerName=STARHIVE {#MyAppVersion}
AppPublisher=techytj
AppPublisherURL=https://github.com/techytj/starhive
DefaultDirName={autopf}\STARHIVE
DefaultGroupName=STARHIVE
DisableProgramGroupPage=yes
OutputDir=..\..\dist
OutputBaseFilename=STARHIVE-{#MyAppVersion}-windows-x64-setup
SetupIconFile=..\icons\starhive.ico
UninstallDisplayIcon={app}\starhive.exe
Compression=lzma2/max
SolidCompression=yes
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
WizardStyle=modern
PrivilegesRequiredOverridesAllowed=dialog

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"

[Files]
Source: "..\..\target\release\starhive.exe"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\STARHIVE"; Filename: "{app}\starhive.exe"
Name: "{autodesktop}\STARHIVE"; Filename: "{app}\starhive.exe"; Tasks: desktopicon

[Run]
Filename: "{app}\starhive.exe"; Description: "{cm:LaunchProgram,STARHIVE}"; Flags: nowait postinstall skipifsilent
