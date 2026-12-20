@echo off
rem Installs the RustBoardAudio dev/test-signed driver package.
rem Run from an elevated Command Prompt. Test signing must already be enabled:
rem   bcdedit /set testsigning on   (then reboot)
setlocal
cd /d "%~dp0"
if not exist "RustBoardAudio.inf" goto :missing
if not exist "devcon.exe" goto :missing
net session >nul 2>&1
if errorlevel 1 (
  echo Please run this script from an elevated Command Prompt ^(Run as administrator^).
  exit /b 1
)
certutil -addstore -f Root RustBoardDevTest.cer || exit /b 1
certutil -addstore -f TrustedPublisher RustBoardDevTest.cer || exit /b 1
devcon.exe install RustBoardAudio.inf Root\RustBoardAudio || exit /b 1
echo.
echo RustBoardAudio installed. Test signing must be on ^(bcdedit /set testsigning on + reboot^).
exit /b 0
:missing
echo RustBoardAudio.inf / devcon.exe not found next to this script.
exit /b 1
