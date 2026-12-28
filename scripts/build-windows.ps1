# Build AVA for Windows and assemble a self-contained zip package.
#
# Run from PowerShell (or pwsh):
#   .\scripts\build-windows.ps1
#   .\scripts\build-windows.ps1 -Target x86_64-pc-windows-gnu -Arch x64
param(
    [string]$Target = "",
    [string]$Arch = "x64"
)

$ErrorActionPreference = "Stop"
$root = (Resolve-Path (Join-Path $PSScriptRoot "..")).Path
$versionLine = Select-String -Path (Join-Path $root "desktop\Cargo.toml") -Pattern '^version = "(.+)"' | Select-Object -First 1
$version = $versionLine.Matches[0].Groups[1].Value
$resources = if ($env:RESOURCES_DIR) { $env:RESOURCES_DIR } else { Join-Path $root "Resources" }

$needed = @("fa.tzf", "en-ru-uk.tzf", "silero_vad.onnx", "tinylid.bin")
$missing = $needed | Where-Object { -not (Test-Path (Join-Path $resources $_)) }
if ($missing.Count -gt 0) {
    Write-Host "[..] models are missing; fetching them first"
    $env:RESOURCES_DIR = $resources
    & bash (Join-Path $root "scripts\download-models.sh")
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
}

$cargoArgs = @("build", "--manifest-path", (Join-Path $root "desktop\Cargo.toml"), "--release", "--locked")
if ($Target) {
    $cargoArgs += @("--target", $Target)
    $bin = Join-Path $root "desktop\target\$Target\release\ava.exe"
} else {
    $bin = Join-Path $root "desktop\target\release\ava.exe"
}

Write-Host "[..] building AVA desktop for Windows ($Arch)"
if (-not $Target -or $Target -like "*-windows-msvc") {
    # Link the C runtime statically so AVA.exe is a self-contained download on
    # a stock Windows 10/11 machine without the Visual C++ Redistributable.
    if (-not $env:RUSTFLAGS) {
        $env:RUSTFLAGS = "-C target-feature=+crt-static"
    } elseif ($env:RUSTFLAGS -notmatch "crt-static") {
        $env:RUSTFLAGS = "$($env:RUSTFLAGS) -C target-feature=+crt-static"
    }
}
& cargo @cargoArgs
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
if (-not (Test-Path $bin)) { throw "Build finished without producing $bin" }

$stage = Join-Path $root "build\windows\AVA-$version-windows-$Arch"
if (Test-Path $stage) { Remove-Item -Recurse -Force $stage }
New-Item -ItemType Directory -Path (Join-Path $stage "resources") -Force | Out-Null
Copy-Item $bin (Join-Path $stage "AVA.exe")
foreach ($file in $needed) {
    Copy-Item (Join-Path $resources $file) (Join-Path $stage "resources\$file")
}
Copy-Item (Join-Path $root "desktop\packaging\windows\README.txt") (Join-Path $stage "README.txt")
Copy-Item (Join-Path $root "LICENSE") (Join-Path $stage "LICENSE")
Copy-Item (Join-Path $root "desktop\assets\fonts\OFL.txt") (Join-Path $stage "OFL-Vazirmatn.txt")

$dist = Join-Path $root "dist"
New-Item -ItemType Directory -Path $dist -Force | Out-Null
$archive = Join-Path $dist "AVA-$version-windows-$Arch.zip"
if (Test-Path $archive) { Remove-Item -Force $archive }
Write-Host "[..] packaging $archive"
Compress-Archive -Path (Join-Path $stage "*") -DestinationPath $archive -CompressionLevel Optimal
Get-Item $archive | Select-Object FullName, Length
