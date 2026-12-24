# Đóng gói mã nguồn của lần commit mới nhất thành dist\PhimMoc-<phiên bản>-ma-nguon.zip.
# Chỉ gồm file do git quản lý: không có target\, dist\, lịch sử git hay khoá ký.
# Cách chạy: .\scripts\dong-goi-nguon.ps1
$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = [Text.Encoding]::UTF8
Set-Location (Split-Path $PSScriptRoot -Parent)
if (git status --porcelain) { Write-Host 'Còn thay đổi chưa commit: commit trước rồi đóng gói.'; exit 1 }
$version = [regex]::Match([IO.File]::ReadAllText("$PWD\Cargo.toml"), '(?m)^version = "([^"]+)"').Groups[1].Value
$name = "PhimMoc-$version"
New-Item -ItemType Directory -Force dist | Out-Null
$zip = "dist\$name-ma-nguon.zip"
git archive --format=zip --prefix="$name/" -o $zip HEAD
if ($LASTEXITCODE -ne 0) { exit 1 }
Get-Item $zip | ForEach-Object { Write-Host "Xong: $($_.FullName) ($([int]($_.Length / 1KB)) KB)" }
