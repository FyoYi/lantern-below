[CmdletBinding()]
param(
 [Parameter(Mandatory)][string]$Key,
 [switch]$Generate,
 [string]$Version,
 [string]$Notes,
 [UInt64]$Build = [DateTimeOffset]::UtcNow.ToUnixTimeSeconds(),
 [string]$Origin = 'http://47.108.134.79/updates',
 [switch]$VerifyOnly
)
$ErrorActionPreference = 'Stop'
$Key = [IO.Path]::GetFullPath($Key)
$root = [IO.Path]::GetFullPath((Join-Path $PSScriptRoot '..'))
if ($Key.StartsWith($root + '\',[StringComparison]::OrdinalIgnoreCase)) {throw 'Keep signing keys outside the repository'}
Push-Location $root
try {
 $env:CARGO_BUILD_JOBS='2'
 cargo build --bin release-sign
 if ($LASTEXITCODE) {throw 'Signer build failed'}
 $tool = Join-Path $root 'target\debug\release-sign.exe'
 if ($Generate) { & $tool generate $Key; if ($LASTEXITCODE) {throw 'Key generation failed'}; return }
 $env:LANTERN_PUBLIC_KEY = & $tool public $Key
 if ($LASTEXITCODE -or $env:LANTERN_PUBLIC_KEY -notmatch '^[0-9a-f]{64}$') {throw 'Invalid signing key'}
 $out=Join-Path $root 'target\publish'
 $manifest=Join-Path $out 'version.json'
 if (!$VerifyOnly) {
 if (!$Version) {$Version=Read-Host 'Version (x.y.z)'}
 if (!$Notes) {$Notes=Read-Host 'Release notes'}
 if ($Version -notmatch '^(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)$' -or $Notes.Length -gt 2048 -or $Origin -notmatch '^http://[0-9.]+(:[0-9]+)?/[A-Za-z0-9_/-]+$') {throw 'Invalid release metadata'}
 $utf8=[Text.UTF8Encoding]::new($false)
 $toml=Join-Path $root 'Cargo.toml'
 $raw=[IO.File]::ReadAllText($toml)
 [IO.File]::WriteAllText($toml,($raw -replace '(?m)^version = "[^"]+"',('version = "'+$Version+'"')),$utf8)
 $env:LANTERN_BUILD="$Build"
 $env:LANTERN_COMMIT=git rev-parse --short HEAD
 cargo build --release --bin lantern-below
 if ($LASTEXITCODE) {throw 'Client build failed'}
 New-Item -ItemType Directory -Force $out | Out-Null
 $name="lantern-below-$Version-$Build.exe"
 $exe=Join-Path $out $name
 Copy-Item -LiteralPath 'target\release\lantern-below.exe' -Destination $exe
 $data=[ordered]@{version=$Version;build=$Build;protocol_version=18;notes=$Notes;download_url="$Origin/$name";sha256=(Get-FileHash -LiteralPath $exe -Algorithm SHA256).Hash.ToLowerInvariant()}
 [IO.File]::WriteAllText($manifest,($data | ConvertTo-Json -Compress),$utf8)
 & $tool sign $Key $manifest
 if ($LASTEXITCODE) {throw 'Signing failed'}
 }
 & $tool verify $Key $manifest
 if ($LASTEXITCODE) {throw 'Verification failed'}
 $release=Get-Content -Raw -Encoding UTF8 -LiteralPath $manifest | ConvertFrom-Json
 $binary=Join-Path $out ([IO.Path]::GetFileName($release.download_url))
 if ((Get-FileHash -LiteralPath $binary -Algorithm SHA256).Hash -ne $release.sha256){throw 'Hash mismatch'}
 Write-Output "Verified $out"
} finally {Pop-Location}
