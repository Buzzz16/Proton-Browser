; Proton Browser — Windows Setup Installer (Inno Setup 6)
; Per-user install (no Admin UAC required), Desktop/Start Menu shortcuts, clean Uninstaller.

#define MyAppName "Proton Browser"
#define MyAppVersion "0.1.0"
#define MyAppPublisher "Proton Browser"
#define MyAppURL "https://github.com/Buzzz16/Proton-Browser"
#define MyAppExeName "proton.exe"

[Setup]
AppId={{8F5E3B21-6B4E-4D1F-9A42-9C7C2E11B010}
AppName={#MyAppName}
AppVersion={#MyAppVersion}
AppVerName={#MyAppName} {#MyAppVersion}
AppPublisher={#MyAppPublisher}
AppPublisherURL={#MyAppURL}
AppSupportURL={#MyAppURL}
AppUpdatesURL={#MyAppURL}/releases
DefaultDirName={autopf}\Proton Browser
DefaultGroupName={#MyAppName}
AllowNoIcons=yes
LicenseFile=..\LICENSE
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
OutputDir=..\dist-release
OutputBaseFilename=ProtonSetup-x64
SetupIconFile=..\assets\proton.ico
UninstallDisplayIcon={app}\{#MyAppExeName}
Compression=lzma2/ultra64
SolidCompression=yes
WizardStyle=modern
DisableProgramGroupPage=yes

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"

[Files]
Source: "..\dist-release\Proton\proton.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\dist-release\Proton\WebView2Loader.dll"; DestDir: "{app}"; Flags: ignoreversion skipifsourcedoesntexist

[Icons]
Name: "{autoprograms}\{#MyAppName}"; Filename: "{app}\{#MyAppExeName}"
Name: "{autodesktop}\{#MyAppName}"; Filename: "{app}\{#MyAppExeName}"; Tasks: desktopicon

[Run]
Filename: "{app}\{#MyAppExeName}"; Description: "{cm:LaunchProgram,{#StringChange(MyAppName, '&', '&&')}}"; Flags: nowait postinstall skipifsilent
