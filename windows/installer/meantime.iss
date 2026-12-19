; Builds Meantime-Windows-<version>-Setup.exe: one Setup program for ARM64 and x64 PCs, installed for the current
; user. Needs Inno Setup 6.3 or later, with rustc (for the Rust standard library's licence page) and Windows
; PowerShell (powershell.exe, for the icon) on PATH. From this folder, on one line:
;
;   ISCC.exe "/DArm64Dir=..\target\aarch64-pc-windows-msvc\release" "/DX64Dir=..\target\x86_64-pc-windows-msvc\release" "/DOutDir=<folder for the Setup program>" meantime.iss
;
; Arm64Dir and X64Dir each hold one release build of meantime.exe.

#if !Defined(Arm64Dir) || !Defined(X64Dir) || !Defined(OutDir)
  #error Pass /DArm64Dir, /DX64Dir and /DOutDir: see the top of this file
#endif
#define AppVersion ReadIni(SourcePath + "..\Cargo.toml", "workspace.package", "version")
#if AppVersion == ""
  #error No version under [workspace.package] in ..\Cargo.toml
#endif
#define RustDoc ExecAndGetFirstLine("rustc.exe", "--print sysroot") + "\share\doc\rust\COPYRIGHT-library.html"
#define Icon GetEnv("TEMP") + "\meantime-setup.ico"
#if Exec("powershell.exe", "-NoProfile -ExecutionPolicy Bypass -File """ + SourcePath + "icon.ps1"" """ + SourcePath + "..\app\assets\meantime-icon.png"" """ + Icon + """") != 0
  #error icon.ps1 could not make the icon
#endif

[Setup]
AppId={{8E3C6B14-4F92-4A7D-9D1E-73B85C2A9F41}
AppName=Meantime
AppVersion={#AppVersion}
UninstallDisplayName=Meantime
UninstallDisplayIcon={app}\meantime.ico
SetupIconFile={#Icon}
WizardStyle=modern
; For the current user, with no administrator prompt: {autopf} is then %LOCALAPPDATA%\Programs.
PrivilegesRequired=lowest
DefaultDirName={autopf}\Meantime
DisableDirPage=yes
DisableProgramGroupPage=yes
; 32-bit x86 Setup runs on both x64 and ARM64 Windows. 32-bit Windows is refused.
ArchitecturesAllowed=x64compatible or arm64
ArchitecturesInstallIn64BitMode=x64compatible or arm64
MinVersion=10.0
CloseApplications=no
OutputDir={#OutDir}
OutputBaseFilename=Meantime-Windows-{#AppVersion}-Setup
Compression=lzma2
SolidCompression=yes

[Files]
Source: "{#Arm64Dir}\meantime.exe"; DestDir: "{app}"; Check: IsArm64; Flags: ignoreversion
Source: "{#X64Dir}\meantime.exe"; DestDir: "{app}"; Check: not IsArm64; Flags: ignoreversion
Source: "..\THIRD-PARTY-NOTICES.txt"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#RustDoc}"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Icon}"; DestDir: "{app}"; DestName: "meantime.ico"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\Meantime"; Filename: "{app}\meantime.exe"; IconFilename: "{app}\meantime.ico"

[Run]
Filename: "{app}\meantime.exe"; Description: "{cm:LaunchProgram,Meantime}"; Flags: nowait postinstall skipifsilent

[Code]
const
  RunKey = 'Software\Microsoft\Windows\CurrentVersion\Run';

procedure StopMeantime;
var
  Path: String;
  ResultCode: Integer;
begin
  Path := ExpandConstant('{app}\meantime.exe');
  StringChangeEx(Path, '''', '''''', True);
  Exec(ExpandConstant('{sys}\WindowsPowerShell\v1.0\powershell.exe'),
    '-NoProfile -Command "Get-Process meantime -ErrorAction SilentlyContinue | Where-Object { $_.Path -eq ''' + Path +
    ''' } | ForEach-Object { $_.Kill(); [void]$_.WaitForExit(10000) }"',
    '', SW_HIDE, ewWaitUntilTerminated, ResultCode);
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
begin
  StopMeantime;
  Result := '';
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
var
  Command: String;
  AppPrefix: String;
begin
  if CurUninstallStep = usUninstall then
  begin
    StopMeantime;
    AppPrefix := Lowercase(ExpandConstant('{app}\'));
    if RegQueryStringValue(HKCU, RunKey, 'Meantime', Command) then
    begin
      Command := Lowercase(Trim(Command));
      if (Length(Command) > 0) and (Command[1] = '"') then
        Delete(Command, 1, 1);
      if Pos(AppPrefix, Command) = 1 then
        RegDeleteValue(HKCU, RunKey, 'Meantime');
    end;
  end;
end;
