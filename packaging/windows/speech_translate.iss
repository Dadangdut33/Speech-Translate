#ifndef AppVersion
  #define AppVersion "2.0.0-alpha.1"
#endif
#ifndef StageDir
  #define StageDir "..\..\dist\speech-translate-windows-x64"
#endif

[Setup]
AppId={{A7C1D499-BD63-4938-8DF4-52DA5EC2DCAB}
AppName=Speech Translate
AppVersion={#AppVersion}
AppPublisher=Dadangdut33
AppPublisherURL=https://github.com/Dadangdut33/Speech-Translate
AppSupportURL=https://github.com/Dadangdut33/Speech-Translate/issues
DefaultDirName={autopf}\Speech Translate
DefaultGroupName=Speech Translate
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
OutputDir=..\..\dist
OutputBaseFilename=speech-translate-windows-x64-setup
SetupIconFile=..\..\assets\icon.ico
UninstallDisplayIcon={app}\speech-translate.exe
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
CloseApplications=yes
RestartApplications=no

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked

[Files]
Source: "{#StageDir}\*"; DestDir: "{app}"; Flags: ignoreversion recursesubdirs createallsubdirs
Source: "installed.txt"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\Speech Translate"; Filename: "{app}\speech-translate.exe"
Name: "{autodesktop}\Speech Translate"; Filename: "{app}\speech-translate.exe"; Tasks: desktopicon

[Run]
Filename: "{app}\speech-translate.exe"; WorkingDir: "{app}"; Description: "{cm:LaunchProgram,Speech Translate}"; Flags: nowait postinstall skipifsilent runasoriginaluser
Filename: "{app}\speech-translate.exe"; WorkingDir: "{app}"; Flags: nowait skipifnotsilent runasoriginaluser; Check: IsUpgrade

[Code]
function IsUpgrade: Boolean;
begin
  Result := ExpandConstant('{param:STUPDATE|0}') = '1';
end;
