# Builds and tests the UniRGB.Fans service (.NET Framework 4.7.2, preinstalled
# on Windows 10/11) and packs it into src-tauri/vendor/fans.zip.
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$fans = Join-Path $root 'fans'
dotnet test (Join-Path $fans 'UniRGB.Fans.Tests') -c Release
if ($LASTEXITCODE -ne 0) { throw 'fan service tests failed' }
dotnet build (Join-Path $fans 'UniRGB.Fans') -c Release
if ($LASTEXITCODE -ne 0) { throw 'fan service build failed' }
$out = Join-Path $fans 'UniRGB.Fans\bin\Release\net472'
$vendor = Join-Path $root 'src-tauri\vendor'
New-Item -ItemType Directory -Force -Path $vendor | Out-Null
$zip = Join-Path $vendor 'fans.zip'
if (Test-Path $zip) { Remove-Item $zip -Force }
$files = Get-ChildItem $out -File | Where-Object { $_.Extension -in '.exe', '.dll', '.config' }
Compress-Archive -Path $files.FullName -DestinationPath $zip -CompressionLevel Optimal
Get-Item $zip | Format-Table Name, Length
