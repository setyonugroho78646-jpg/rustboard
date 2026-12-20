@echo off
rem Build RustBoardAudio.sys (x64 WDM PortCls driver).
rem Usage: build.cmd <wdk_root> <sdk_root> <out_dir>
rem   Run from a Developer Command Prompt / after vcvars64.bat.
setlocal
if "%~3"=="" (
  echo usage: build.cmd ^<wdk_root^> ^<sdk_root^> ^<out_dir^>
  exit /b 2
)
set "WDK=%~1"
set "SDK=%~2"
set "OUT=%~3"
set "SRC=%~dp0src"
set "VER=10.0.26100.0"
set "WDKINC=%WDK%\c\Include\%VER%"
set "SDKINC=%SDK%\c\Include\%VER%"
set "KMLIB=%WDK%\c\Lib\%VER%\km\x64"
if not exist "%OUT%" mkdir "%OUT%"

cl /nologo /c /kernel /GS- /GR- /O2 /W3 ^
  /D_AMD64_=1 /DAMD64=1 /D_WIN64=1 /DWINNT=1 ^
  /D_WIN32_WINNT=0x0A00 /DWINVER=0x0A00 /DNTDDI_VERSION=0x0A00000C ^
  /DWIN32_LEAN_AND_MEAN=1 /D_KERNEL_MODE=1 /DUNICODE /D_UNICODE ^
  /I"%WDKINC%\km\crt" /I"%WDKINC%\km" /I"%SDKINC%\shared" /I"%WDKINC%\shared" /I"%SDKINC%\um" /I"%SDKINC%\ucrt" /I"%WDKINC%\um" ^
  /Fo"%OUT%\rustboard.obj" "%SRC%\rustboard.cpp"
if errorlevel 1 exit /b 1

link /nologo /DRIVER /SUBSYSTEM:NATIVE /ENTRY:GsDriverEntry /NODEFAULTLIB /VERSION:1.0 ^
  /OUT:"%OUT%\RustBoardAudio.sys" ^
  "%OUT%\rustboard.obj" ^
  "%KMLIB%\BufferOverflowFastFailK.lib" "%KMLIB%\ntoskrnl.lib" "%KMLIB%\hal.lib" "%KMLIB%\wmilib.lib" ^
  "%KMLIB%\portcls.lib" "%KMLIB%\ks.lib" "%KMLIB%\ksguid.lib" "%KMLIB%\drmk.lib" "%KMLIB%\wdmsec.lib" ^
  "%KMLIB%\ntstrsafe.lib" "%KMLIB%\stdunk.lib"
if errorlevel 1 exit /b 1
echo Built %OUT%\RustBoardAudio.sys
