#ifndef AppVersion
  #define AppVersion "0.1.0"
#endif
#ifndef BundleDir
  #define BundleDir "dist"
#endif

[Setup]
AppId={{7D5D2E49-9A41-4A1D-8B6E-3A5F0E2E4C91}
AppName=Chiselith
AppVersion={#AppVersion}
AppPublisher=Light01ongithub
AppPublisherURL=https://github.com/Light01ongithub/Chiselith
AppSupportURL=https://github.com/Light01ongithub/Chiselith/issues
DefaultDirName={localappdata}\Programs\Chiselith
DefaultGroupName=Chiselith
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
AppMutex=Local\ChiselithSingleInstance
CloseApplications=force
RestartApplications=no
OutputDir=dist
OutputBaseFilename=Chiselith-Setup-v{#AppVersion}
SetupIconFile=assets\chiselith.ico
UninstallDisplayIcon={app}\chiselith.exe
Compression=lzma2/ultra64
SolidCompression=yes
WizardStyle=modern
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "autostart"; Description: "Start Chiselith when Windows starts"; GroupDescription: "Startup:"; Flags: unchecked

[Files]
Source: "{#BundleDir}\chiselith.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#BundleDir}\ffmpeg.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#BundleDir}\ffprobe.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#BundleDir}\LICENSE.txt"; DestDir: "{app}"; DestName: "FFMPEG-LICENSE.txt"; Flags: ignoreversion

[Icons]
Name: "{group}\Chiselith"; Filename: "{app}\chiselith.exe"

[Registry]
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: string; ValueName: "Chiselith"; ValueData: """{app}\chiselith.exe"" --minimized"; Flags: uninsdeletevalue; Tasks: autostart

[UninstallDelete]
Type: filesandordirs; Name: "{userappdata}\chiselith"
Type: filesandordirs; Name: "{app}"

[Run]
Filename: "{app}\chiselith.exe"; Description: "Launch Chiselith"; Flags: nowait postinstall skipifsilent

[Code]
procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
begin
  if CurUninstallStep = usPostUninstall then
  begin
    RegDeleteValue(HKEY_CURRENT_USER, 'Software\Microsoft\Windows\CurrentVersion\Run', 'Chiselith');
  end;
end;
