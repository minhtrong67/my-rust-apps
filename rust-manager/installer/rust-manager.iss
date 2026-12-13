; Inno Setup script for Rust Manager
; Build: powershell -File installer\build-installer.ps1
#ifndef BuildDir
  #define BuildDir "..\..\target\release"
#endif
#define AppName "Rust Manager"
#define AppVersion "0.1.0"
#define AppExe "rust-manager.exe"

[Setup]
AppId={{B7C4A3D2-5E1F-4A6B-9C8D-2F3E4A5B6C7D}
AppName={#AppName}
AppVersion={#AppVersion}
AppPublisher=minhtrong67
DefaultDirName={autopf}\{#AppName}
DefaultGroupName={#AppName}
UninstallDisplayIcon={app}\{#AppExe}
SetupIconFile=..\ui\logo.ico
LicenseFile=..\LICENSE
OutputDir=..\dist
OutputBaseFilename=RustManager-Setup-{#AppVersion}
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; Flags: unchecked

[Files]
Source: "{#BuildDir}\{#AppExe}"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{group}\{#AppName}"; Filename: "{app}\{#AppExe}"
Name: "{autodesktop}\{#AppName}"; Filename: "{app}\{#AppExe}"; Tasks: desktopicon

[Run]
Filename: "{app}\{#AppExe}"; Description: "{cm:LaunchProgram,{#AppName}}"; Flags: nowait postinstall skipifsilent

[UninstallDelete]
Type: files; Name: "{userappdata}\RustManager.cfg"
