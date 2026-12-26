# Build a self-contained Windows release archive (run from PowerShell on Windows).
$ErrorActionPreference = "Stop"

Set-Location (Join-Path $PSScriptRoot "..")

cargo build --release
if ($LASTEXITCODE -ne 0) { throw "cargo build --release failed" }

$name = "apex-circuit-windows-x64"
$out = Join-Path "dist" $name

if (Test-Path $out) { Remove-Item -Recurse -Force $out }
New-Item -ItemType Directory -Force -Path $out | Out-Null

Copy-Item "target\release\asphalt-legend.exe" (Join-Path $out "ApexCircuit.exe")
Copy-Item "README.md" (Join-Path $out "README.md")
Copy-Item -Recurse "licenses" (Join-Path $out "licenses")
Copy-Item -Recurse "docs" (Join-Path $out "docs")

$zip = Join-Path "dist" "$name.zip"
if (Test-Path $zip) { Remove-Item -Force $zip }
Compress-Archive -Path $out -DestinationPath $zip

Write-Host "Packaged $zip"
