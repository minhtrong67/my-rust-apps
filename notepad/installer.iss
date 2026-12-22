[Setup]
AppName=Rust Note
AppVersion=1.0.0
AppPublisher=minhtrong67
DefaultDirName={autopf}\Rust Note
DefaultGroupName=Rust Note
PrivilegesRequired=lowest
OutputDir=dist
OutputBaseFilename=setup
SetupIconFile=assets\icon.ico
UninstallDisplayIcon={app}\notepad.exe

[Files]
Source: "..\target\release\notepad.exe"; DestDir: "{app}"

[Icons]
Name: "{group}\Rust Note"; Filename: "{app}\notepad.exe"
