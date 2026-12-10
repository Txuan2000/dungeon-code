; dng-code Inno Setup installer script
; Script for Windows packaging

[Setup]
AppName=dng-code
AppVersion=1.0.0-beta
AppPublisher=Txuan2000
AppPublisherURL=https://github.com/Txuan2000/dungeon-code
AppSupportURL=https://github.com/Txuan2000/dungeon-code/issues
AppUpdatesURL=https://github.com/Txuan2000/dungeon-code/releases
DefaultDirName={pf}\dng-code
DefaultGroupName=dng-code
AllowNoIcons=yes
LicenseFile=LICENSE
OutputDir=packaging/windows/output
OutputBaseFilename=dng-code-setup-1.0.0-beta
Compression=lzma
SolidCompression=yes
WizardStyle=modern

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked
Name: "quicklaunchicon"; Description: "{cm:CreateQuickLaunchIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked

[Files]
Source: "target\release\dng-code.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "LICENSE"; DestDir: "{app}"; Flags: ignoreversion
Source: "README.md"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{group}\dng-code"; Filename: "{app}\dng-code.exe"
Name: "{group}\{cm:UninstallProgram,dng-code}"; Filename: "{uninstallexe}"
Name: "{autodesktop}\dng-code"; Filename: "{app}\dng-code.exe"; Tasks: desktopicon
Name: "{userappdata}\Microsoft\Internet Explorer\Quick Launch\dng-code"; Filename: "{app}\dng-code.exe"; Tasks: quicklaunchicon

[Run]
Filename: "{app}\dng-code.exe"; Description: "{cm:LaunchProgram,dng-code}"; Flags: nowait postinstall skipifsilent