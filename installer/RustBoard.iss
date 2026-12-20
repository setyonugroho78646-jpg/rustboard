#ifndef AppVersion
  #define AppVersion "0.1.0"
#endif

[Setup]
AppId={{7C1E5B0A-4D2E-4B8F-9A77-2F3D6C8E1B90}
AppName=RustBoard
AppVersion={#AppVersion}
AppVerName=RustBoard {#AppVersion}
AppPublisher=RustBoard
AppPublisherURL=https://github.com/setyonugroho78646-jpg/rustboard
AppSupportURL=https://github.com/setyonugroho78646-jpg/rustboard
AppUpdatesURL=https://github.com/setyonugroho78646-jpg/rustboard/releases
DefaultDirName={autopf}\RustBoard
DefaultGroupName=RustBoard
DisableProgramGroupPage=yes
OutputDir=..\dist
OutputBaseFilename=RustBoard-Setup-{#AppVersion}
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
PrivilegesRequired=admin
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
UninstallDisplayIcon={app}\RustBoard.exe
UninstallDisplayName=RustBoard
VersionInfoVersion=0.1.0.0
VersionInfoProductName=RustBoard
VersionInfoDescription=RustBoard Setup

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "driver"; Description: "Install the RustBoard virtual audio driver (RustBoard Virtual Output + RustBoard Input Device)"; GroupDescription: "Virtual microphone:"
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked

[Files]
Source: "stage\RustBoard.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "stage\driver\*"; DestDir: "{app}\driver"; Flags: ignoreversion

[Icons]
Name: "{group}\RustBoard"; Filename: "{app}\RustBoard.exe"
Name: "{autodesktop}\RustBoard"; Filename: "{app}\RustBoard.exe"; Tasks: desktopicon

[Run]
Filename: "{app}\RustBoard.exe"; Description: "Launch RustBoard"; Flags: nowait postinstall skipifsilent

[Code]
var
  NeedRebootForDriver: Boolean;

function IsSecureBootEnabled(): Boolean;
var
  Value: Cardinal;
begin
  Result := RegQueryDWordValue(HKEY_LOCAL_MACHINE, 'SYSTEM\CurrentControlSet\Control\SecureBoot\State', 'UEFISecureBootEnabled', Value) and (Value <> 0);
end;

function RunHidden(const FileName, Params, WorkingDir: String): Integer;
var
  Code: Integer;
begin
  if not Exec(FileName, Params, WorkingDir, SW_HIDE, ewWaitUntilTerminated, Code) then
    Code := -1;
  Result := Code;
end;

procedure InstallVirtualDriver();
var
  DriverDir, DevconExe, InfFile, CertFile: String;
  Code: Integer;
begin
  if not WizardIsTaskSelected('driver') then
    Exit;
  if IsSecureBootEnabled() then
  begin
    MsgBox('Secure Boot is enabled on this PC. The virtual audio driver in this build is test-signed and cannot load while Secure Boot is on, so the driver was not installed. RustBoard itself was installed. Disable Secure Boot or use a production-signed driver, then run this installer again.', mbError, MB_OK);
    Exit;
  end;

  DriverDir := ExpandConstant('{app}\driver');
  DevconExe := DriverDir + '\devcon.exe';
  InfFile := DriverDir + '\RustBoardAudio.inf';
  CertFile := DriverDir + '\RustBoardDevTest.cer';
  if (not FileExists(DevconExe)) or (not FileExists(InfFile)) or (not FileExists(CertFile)) then
  begin
    MsgBox('Driver files are missing from the installation folder. The driver was not installed.', mbError, MB_OK);
    Exit;
  end;

  // Trust the dev/test-signing certificate in the machine stores.
  Code := RunHidden('certutil.exe', '-addstore -f Root "' + CertFile + '"', DriverDir);
  if Code <> 0 then
  begin
    MsgBox('Failed to import the RustBoard test certificate into Trusted Root (certutil code ' + IntToStr(Code) + '). The driver was not installed.', mbError, MB_OK);
    Exit;
  end;
  Code := RunHidden('certutil.exe', '-addstore -f TrustedPublisher "' + CertFile + '"', DriverDir);
  if Code <> 0 then
  begin
    MsgBox('Failed to import the RustBoard test certificate into Trusted Publishers (certutil code ' + IntToStr(Code) + '). The driver was not installed.', mbError, MB_OK);
    Exit;
  end;

  // Test signing must be enabled before the test-signed kernel driver can load.
  Code := RunHidden('bcdedit.exe', '/set testsigning on', DriverDir);
  if Code <> 0 then
  begin
    MsgBox('Failed to enable Windows test signing (bcdedit code ' + IntToStr(Code) + '). The driver was not installed.', mbError, MB_OK);
    Exit;
  end;

  // Create the root-enumerated audio adapter and install its driver.
  Code := RunHidden(DevconExe, 'install "' + InfFile + '" Root\RustBoardAudio', DriverDir);
  if Code <> 0 then
    Code := RunHidden(DevconExe, 'update "' + InfFile + '" Root\RustBoardAudio', DriverDir);
  if Code <> 0 then
  begin
    MsgBox('Failed to install the RustBoard virtual audio driver (devcon code ' + IntToStr(Code) + '). You can retry from an elevated Command Prompt with install-dev.cmd inside the RustBoard installation folder.', mbError, MB_OK);
    Exit;
  end;

  NeedRebootForDriver := True;
end;

procedure CurStepChanged(CurStep: TSetupStep);
begin
  if CurStep = ssPostInstall then
    InstallVirtualDriver();
end;

function NeedRestart(): Boolean;
begin
  Result := NeedRebootForDriver;
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
var
  DriverDir, DevconExe, CertFile: String;
  Code: Integer;
begin
  if CurUninstallStep = usUninstall then
  begin
    DriverDir := ExpandConstant('{app}\driver');
    DevconExe := DriverDir + '\devcon.exe';
    CertFile := DriverDir + '\RustBoardDevTest.cer';
    if FileExists(DevconExe) then
    begin
      Code := RunHidden(DevconExe, 'remove Root\RustBoardAudio', DriverDir);
      Log('RustBoard driver remove exit code: ' + IntToStr(Code));
    end;
    if FileExists(CertFile) then
    begin
      Code := RunHidden('certutil.exe', '-delstore Root "RustBoard Dev Test Signing"', '');
      Log('certutil delstore Root exit code: ' + IntToStr(Code));
      Code := RunHidden('certutil.exe', '-delstore TrustedPublisher "RustBoard Dev Test Signing"', '');
      Log('certutil delstore TrustedPublisher exit code: ' + IntToStr(Code));
    end;
  end;
end;
