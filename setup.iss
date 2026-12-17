[Setup]
AppId=chenxueping613-hue.AI-Guard
AppName=AI Guard
AppVersion=0.2.0-beta.1
AppPublisher=chenxueping613-hue
AppPublisherURL=https://github.com/chenxueping613-hue/AI-Guard
DefaultDirName={localappdata}\Programs\AI Guard
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
OutputDir=dist
OutputBaseFilename=AI-Guard-0.2.0-beta.1-windows-x64
Compression=lzma2/fast
SolidCompression=yes
UninstallDisplayIcon={app}\AI-Guard.exe
WizardStyle=modern
[Files]
Source: "dist\AI-Guard\*"; DestDir: "{app}"; Flags: recursesubdirs ignoreversion
Source: "LICENSE"; DestDir: "{app}"
Source: "PRIVACY.md"; DestDir: "{app}"
[Icons]
Name: "{userprograms}\AI Guard"; Filename: "{app}\AI-Guard.exe"; WorkingDir: "{app}"
