; Inno Setup script for the Windows installer.
;
; Build the app first, then compile this script with Inno Setup 6:
;
;   cargo build --release --locked -p riftlight
;   iscc /DAppVersion=0.2.0 installer\riftlight.iss
;
; The installer lands in dist\Riftlight-<version>-setup.exe. The release
; workflow (.github/workflows/release.yml) does the same on every push to
; main and on version tags.
;
; It installs for the current user only, so it never asks for admin rights:
; the app goes to %LOCALAPPDATA%\Programs\Riftlight, with a Start menu
; shortcut, an optional desktop shortcut and an entry in "Installed apps".
; Running a newer installer updates the app in place and closes a running
; Riftlight first. The app's own updater (rl_engine::update) runs it with
; /SILENT /RELAUNCH=1, which shows only a progress window and starts the
; new Riftlight when it is done. Uninstalling keeps the settings and caches in
; %APPDATA%\riftlight and %LOCALAPPDATA%\riftlight.

#ifndef AppVersion
  #define AppVersion "0.0.0"
#endif
#ifndef AppExe
  #define AppExe "..\target\release\riftlight.exe"
#endif

#define ProjectUrl "https://github.com/hideoneric/riftlight"

[Setup]
; Never change the AppId: Windows uses it to find the installed copy when
; updating or uninstalling.
AppId={{6C1B7F3E-2D5A-4E8B-9F41-7A3C0D9E5B12}
AppName=Riftlight
AppVersion={#AppVersion}
AppVerName=Riftlight {#AppVersion}
AppPublisher=Riftlight
AppPublisherURL={#ProjectUrl}
AppSupportURL={#ProjectUrl}/issues
AppUpdatesURL={#ProjectUrl}/releases
VersionInfoVersion={#AppVersion}
DefaultDirName={autopf}\Riftlight
DefaultGroupName=Riftlight
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0
; Fewer pages: no folder, Start menu folder or "ready" page. The installer
; shows the shortcut choice, installs and offers to start Riftlight.
DisableDirPage=yes
DisableProgramGroupPage=yes
DisableReadyPage=yes
CloseApplications=yes
WizardStyle=modern
SetupIconFile=..\crates\app\assets\riftlight.ico
UninstallDisplayIcon={app}\riftlight.exe
UninstallDisplayName=Riftlight
OutputDir=..\dist
OutputBaseFilename=Riftlight-{#AppVersion}-setup
Compression=lzma2/max
SolidCompression=yes

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked

[Files]
Source: "{#AppExe}"; DestDir: "{app}"; DestName: "riftlight.exe"; Flags: ignoreversion
Source: "..\LICENSE-MIT"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\LICENSE-APACHE"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\Riftlight"; Filename: "{app}\riftlight.exe"
Name: "{autodesktop}\Riftlight"; Filename: "{app}\riftlight.exe"; Tasks: desktopicon

[Run]
Filename: "{app}\riftlight.exe"; Description: "{cm:LaunchProgram,Riftlight}"; Flags: nowait postinstall skipifsilent

[Code]
// After an update from inside the app, which runs the installer silently
// and has already quit: start Riftlight again however setup ends. That is
// the new copy after an install, or the old one after a cancel or an error
// (setup rolls the files back first).
procedure DeinitializeSetup;
var
  ResultCode: Integer;
begin
  if WizardSilent and (ExpandConstant('{param:RELAUNCH|0}') = '1') then
  try
    Exec(ExpandConstant('{app}\riftlight.exe'), '', '', SW_SHOWNORMAL, ewNoWait, ResultCode);
  except
    // {app} is not known yet when setup stops before it starts.
  end;
end;
