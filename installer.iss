[Setup]
AppId=Rustidian
AppName=Rustidian
AppVersion={#Version}
; Yönetici izni istemez; uygulama kendini güncelleyebilsin diye kullanıcı klasörüne kurar.
PrivilegesRequired=lowest
DefaultDirName={localappdata}\Programs\Rustidian
DisableDirPage=no
UsePreviousAppDir=yes
DefaultGroupName=Rustidian
OutputDir=.
OutputBaseFilename=RustidianSetup
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible

[Tasks]
Name: desktopicon; Description: "Masaüstü kısayolu oluştur"

[Files]
Source: "target\x86_64-pc-windows-msvc\release\rustidian.exe"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{group}\Rustidian"; Filename: "{app}\rustidian.exe"
Name: "{userdesktop}\Rustidian"; Filename: "{app}\rustidian.exe"; Tasks: desktopicon

[Run]
Filename: "{app}\rustidian.exe"; Description: "Rustidian'ı başlat"; Flags: nowait postinstall skipifsilent
