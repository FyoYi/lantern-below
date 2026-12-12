$ErrorActionPreference = 'Stop'

$root = Split-Path -Parent $PSScriptRoot
Set-Location $root

if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) {
    Write-Host "`n[ERROR] 'cargo' not found in PATH. Please install Rust (https://rustup.rs) or add Cargo to PATH." -ForegroundColor Red
    Read-Host "Press Enter to exit"
    exit 1
}
Remove-Item Env:CARGO_TARGET_DIR -ErrorAction SilentlyContinue

$botsRoot = Join-Path $root 'bots'
$pkgs = @()
if (Test-Path $botsRoot) {
    $pkgs = Get-ChildItem -Path $botsRoot -Directory |
        Where-Object {
            $n = $_.Name
            -not ($n.StartsWith('_') -or $n.StartsWith('.')) -and (
                (Test-Path (Join-Path $_.FullName 'elim.rs')) -or
                (Test-Path (Join-Path $_.FullName 'loot.rs')) -or
                (Test-Path (Join-Path $_.FullName 'loadout.rs'))
            )
        } |
        Select-Object -ExpandProperty Name |
        Sort-Object
}

Write-Host "=== Lantern Below: Syncing AI Bots ($($pkgs.Count) detected) ===" -ForegroundColor Cyan
if ($pkgs.Count -gt 0) {
    Write-Host ("Bots: " + ($pkgs -join ', ')) -ForegroundColor Gray
}

cargo build --release
if ($LASTEXITCODE -ne 0) {
    Write-Host "`n[ERROR] Build failed! Check which bot under bots\ caused the compile error above." -ForegroundColor Red
    Read-Host "Press Enter to exit"
    exit $LASTEXITCODE
}

$exe = Join-Path $root 'target\release\lantern-below.exe'
if (-not (Test-Path $exe)) {
    Write-Host "`n[ERROR] Executable not found: $exe" -ForegroundColor Red
    Read-Host "Press Enter to exit"
    exit 1
}

Write-Host "Launching game: $exe" -ForegroundColor Green
Start-Process -FilePath $exe -WorkingDirectory $root
