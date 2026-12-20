@echo off
rem Removes the RustBoardAudio dev/test-signed driver and its test certificate.
setlocal
cd /d "%~dp0"
if not exist "devcon.exe" (
  echo devcon.exe not found next to this script.
  exit /b 1
)
net session >nul 2>&1
if errorlevel 1 (
  echo Please run this script from an elevated Command Prompt ^(Run as administrator^).
  exit /b 1
)
devcon.exe remove Root\RustBoardAudio
certutil -delstore Root "RustBoard Dev Test Signing"
certutil -delstore TrustedPublisher "RustBoard Dev Test Signing"
echo.
echo RustBoardAudio removed. Test signing is left as-is; disable it with: bcdedit /set testsigning off
exit /b 0
