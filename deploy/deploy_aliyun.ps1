# Cross-compile static Linux x86_64 lantern-server on Windows and deploy to Aliyun (`ssh aliyun`).
$ErrorActionPreference = "Stop"
Set-Location (Split-Path $PSScriptRoot -Parent)

if (-not $env:CARGO_HOME -or -not (Test-Path $env:CARGO_HOME)) { $env:CARGO_HOME = "E:\Rust\cargo" }
if (-not $env:RUSTUP_HOME -or -not (Test-Path $env:RUSTUP_HOME)) { $env:RUSTUP_HOME = "E:\Rust\rustup" }
$env:RUSTUP_DIST_SERVER = "https://rsproxy.cn"
$env:RUSTUP_UPDATE_ROOT = "https://rsproxy.cn/rustup"

$lld = (Get-ChildItem "$env:RUSTUP_HOME\toolchains" -Recurse -Filter "rust-lld.exe" | Select-Object -First 1).FullName
if (-not $lld) { throw "rust-lld.exe not found under $env:RUSTUP_HOME" }

Write-Host "[1/4] Cross-compiling static Linux x86_64 lantern-server..."
$env:CARGO_TARGET_X86_64_UNKNOWN_LINUX_MUSL_LINKER = $lld
$env:CARGO_TARGET_X86_64_UNKNOWN_LINUX_MUSL_RUSTFLAGS = "-C linker-flavor=ld.lld -C target-feature=+crt-static"
cargo build --release --no-default-features --features server --bin lantern-server --target x86_64-unknown-linux-musl
if ($LASTEXITCODE -ne 0) { throw "Build failed" }

$bin = "target\x86_64-unknown-linux-musl\release\lantern-server"
Write-Host "[2/4] Uploading $bin and systemd unit to aliyun..."
ssh aliyun "mkdir -p ~/lantern-deploy"
scp $bin "deploy\lantern-server.service" "aliyun:~/lantern-deploy/"

Write-Host "[3/4] Installing /opt/lantern-server and starting systemd service..."
ssh aliyun @"
set -e
sudo mkdir -p /opt/lantern-server
sudo systemctl stop lantern-server 2>/dev/null || true
sudo mv ~/lantern-deploy/lantern-server /opt/lantern-server/lantern-server
sudo chmod +x /opt/lantern-server/lantern-server
sudo chown -R admin:admin /opt/lantern-server
sudo mv ~/lantern-deploy/lantern-server.service /etc/systemd/system/lantern-server.service
sudo systemctl daemon-reload
sudo systemctl enable --now lantern-server
"@

Write-Host "[4/4] Verifying service & UDP 7777 listener..."
ssh aliyun "sudo systemctl status lantern-server --no-pager -l | head -n 20; ss -lunp | grep 7777 || true"
