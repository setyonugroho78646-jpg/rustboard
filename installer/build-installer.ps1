param(
    [Parameter(Mandatory = $true)][string]$DriverDir,
    [string]$AppExe = '',
    [string]$Iscc = '',
    [string]$Version = ''
)

$ErrorActionPreference = 'Stop'
if (-not $AppExe) { $AppExe = Join-Path $PSScriptRoot '..\target\x86_64-pc-windows-gnu\release\RustBoard.exe' }
if (-not $Iscc) { $Iscc = 'C:\Program Files (x86)\Inno Setup 6\ISCC.exe' }

if (-not $Version) {
    $cargo = Get-Content (Join-Path $PSScriptRoot '..\Cargo.toml') -Raw
    if ($cargo -match '(?m)^version\s*=\s*"([^"]+)"') { $Version = $Matches[1] } else { throw 'Cannot read version from Cargo.toml' }
}
if (-not (Test-Path $AppExe)) { throw "RustBoard.exe not found: $AppExe" }
if (-not (Test-Path $Iscc)) {
    $cmd = Get-Command ISCC.exe -ErrorAction SilentlyContinue
    if ($cmd) { $Iscc = $cmd.Source } else { throw "ISCC.exe not found: $Iscc" }
}

$required = 'RustBoardAudio.sys', 'RustBoardAudio.inf', 'RustBoardAudio.cat', 'RustBoardDevTest.cer', 'devcon.exe'
$driverFiles = @{}
foreach ($name in $required) {
    if ($name -eq 'RustBoardAudio.cat') {
        $found = Get-ChildItem $DriverDir -Filter '*.cat' -File | Select-Object -First 1
        if (-not $found) { throw "Missing $name in $DriverDir" }
        $driverFiles[$name] = $found.FullName
    } else {
        $path = Join-Path $DriverDir $name
        if (-not (Test-Path $path)) { throw "Missing $name in $DriverDir" }
        $driverFiles[$name] = $path
    }
}

$stage = Join-Path $PSScriptRoot 'stage'
$stageDriver = Join-Path $stage 'driver'
if (Test-Path $stage) { Remove-Item -Recurse -Force $stage }
New-Item -ItemType Directory -Force -Path $stageDriver | Out-Null

Copy-Item $AppExe (Join-Path $stage 'RustBoard.exe')
foreach ($name in $driverFiles.Keys) {
    Copy-Item $driverFiles[$name] (Join-Path $stageDriver $name)
}
foreach ($script in 'install-dev.cmd', 'uninstall-dev.cmd') {
    Copy-Item (Join-Path $PSScriptRoot "..\driver\$script") (Join-Path $stageDriver $script)
}

$dist = Join-Path $PSScriptRoot '..\dist'
New-Item -ItemType Directory -Force -Path $dist | Out-Null

& $Iscc "/DAppVersion=$Version" (Join-Path $PSScriptRoot 'RustBoard.iss')
if ($LASTEXITCODE -ne 0) { throw "ISCC failed with exit code $LASTEXITCODE" }

$out = Join-Path $dist "RustBoard-Setup-$Version.exe"
if (-not (Test-Path $out)) { throw "Installer not produced: $out" }
Get-Item $out | Select-Object FullName, Length, LastWriteTime | Format-List
