; The Windows installer: for this user only, so Windows asks for no administrator.
; iscc /DVersion=0.1.0 tools\windows.iss
[Setup]
AppId={{7E0E2B0B-5B52-4C53-9C39-0F3B6C1E5A11}
AppName=ScriptAI
AppVersion={#Version}
AppPublisher=ScriptAI
DefaultDirName={localappdata}\Programs\ScriptAI
DisableProgramGroupPage=yes
DisableDirPage=yes
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
SetupIconFile=brand\ScriptAI.ico
UninstallDisplayIcon={app}\ScriptAI.exe
OutputDir=..\dist
OutputBaseFilename=ScriptAI-Setup-{#Version}
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
ChangesAssociations=yes
CloseApplications=yes

[Tasks]
Name: desktop; Description: "{cm:CreateDesktopIcon}"

[Files]
Source: "..\dist\app\ScriptAI.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\NOTICE"; DestDir: "{app}"; DestName: "NOTICE.txt"; Flags: ignoreversion

[Icons]
Name: "{userprograms}\ScriptAI"; Filename: "{app}\ScriptAI.exe"
Name: "{userdesktop}\ScriptAI"; Filename: "{app}\ScriptAI.exe"; Tasks: desktop

[Registry]
Root: HKCU; Subkey: "Software\Classes\.scriptai"; ValueType: string; ValueData: "ScriptAI.Script"; Flags: uninsdeletevalue
Root: HKCU; Subkey: "Software\Classes\ScriptAI.Script"; ValueType: string; ValueData: "ScriptAI Script"; Flags: uninsdeletekey
Root: HKCU; Subkey: "Software\Classes\ScriptAI.Script\DefaultIcon"; ValueType: string; ValueData: "{app}\ScriptAI.exe,0"
Root: HKCU; Subkey: "Software\Classes\ScriptAI.Script\shell\open\command"; ValueType: string; ValueData: """{app}\ScriptAI.exe"" ""%1"""
; offered, not taken: Final Draft and Fountain files keep the app they have
Root: HKCU; Subkey: "Software\Classes\.fdx\OpenWithProgids"; ValueType: string; ValueName: "ScriptAI.Script"; ValueData: ""; Flags: uninsdeletevalue
Root: HKCU; Subkey: "Software\Classes\.fountain\OpenWithProgids"; ValueType: string; ValueName: "ScriptAI.Script"; ValueData: ""; Flags: uninsdeletevalue

[Run]
Filename: "{app}\ScriptAI.exe"; Description: "{cm:LaunchProgram,ScriptAI}"; Flags: nowait postinstall skipifsilent
