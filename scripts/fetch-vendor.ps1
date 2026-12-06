# Downloads the pinned OpenRGB + PawnIO payloads listed in src-tauri/vendor.json,
# verifies their SHA-256, adds the MSVC runtime OpenRGB needs (app-local) and
# writes src-tauri/vendor/{openrgb-win64.zip,PawnIO_setup.exe}.
$ErrorActionPreference = 'Stop'
$root   = Split-Path -Parent $PSScriptRoot
$tauri  = Join-Path $root 'src-tauri'
$vendor = Join-Path $tauri 'vendor'
$work   = Join-Path ([IO.Path]::GetTempPath()) ("unirgb-vendor-" + [Guid]::NewGuid())
$m = Get-Content (Join-Path $tauri 'vendor.json') -Raw | ConvertFrom-Json
New-Item -ItemType Directory -Force -Path $vendor, $work | Out-Null

function Get-Verified($url, $sha, $out) {
  Write-Host "Downloading $url"
  Invoke-WebRequest -Uri $url -OutFile $out -UseBasicParsing
  $got = (Get-FileHash -Algorithm SHA256 $out).Hash.ToLower()
  if ($got -ne $sha.ToLower()) { throw "SHA-256 mismatch for $url`n expected $sha`n got      $got" }
}

# --- PawnIO (signed upstream installer, shipped unmodified) ---
Get-Verified $m.pawnio.url $m.pawnio.sha256 (Join-Path $vendor 'PawnIO_setup.exe')

# --- USBPcap (signed upstream installer, shipped unmodified; used by learning mode) ---
Get-Verified $m.usbpcap.url $m.usbpcap.sha256 (Join-Path $vendor 'USBPcapSetup.exe')

# --- OpenRGB ---
$zip = Join-Path $work 'openrgb.zip'
Get-Verified $m.openrgb.url $m.openrgb.sha256 $zip
$unz = Join-Path $work 'unz'
Expand-Archive -Path $zip -DestinationPath $unz
$exe = Get-ChildItem -Path $unz -Recurse -Filter 'OpenRGB.exe' | Select-Object -First 1
if (-not $exe) { throw 'OpenRGB.exe not found in archive' }
$payload = $exe.Directory.FullName

# MSVC runtime, app-local (OpenRGB is built with VS and does not ship it).
$crt = @('vcruntime140.dll','vcruntime140_1.dll','msvcp140.dll','msvcp140_1.dll','msvcp140_2.dll',
         'msvcp140_atomic_wait.dll','msvcp140_codecvt_ids.dll','concrt140.dll')
foreach ($dll in $crt) {
  $src = Join-Path $env:SystemRoot "System32\$dll"
  if (Test-Path $src) { Copy-Item $src $payload -Force } else { Write-Warning "missing $dll" }
}

Invoke-WebRequest -Uri $m.openrgb.license -OutFile (Join-Path $payload 'LICENSE-OpenRGB.txt') -UseBasicParsing
@"
OpenRGB $($m.openrgb.version) is free software licensed under the GNU GPL v2.
It is bundled unmodified with UniRGB as a separate program (SDK server).
Upstream binary: $($m.openrgb.url)
Corresponding source code: $($m.openrgb.source)
"@ | Set-Content -Encoding UTF8 (Join-Path $payload 'THIRD_PARTY_OpenRGB.txt')

$out = Join-Path $vendor 'openrgb-win64.zip'
if (Test-Path $out) { Remove-Item $out -Force }
Compress-Archive -Path (Join-Path $payload '*') -DestinationPath $out -CompressionLevel Optimal
Remove-Item $work -Recurse -Force
Get-ChildItem $vendor | Format-Table Name, Length
