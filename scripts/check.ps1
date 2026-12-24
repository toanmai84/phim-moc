# Kiểm tra toàn bộ dự án Phím Mộc ngay trên máy.
# Cách dùng:  .\scripts\check.ps1            (đầy đủ)
#             .\scripts\check.ps1 -Quick     (bỏ qua build 32-bit và cargo-deny)
param([switch]$Quick)

$ErrorActionPreference = 'Stop'
Set-Location (Split-Path $PSScriptRoot -Parent)
# Nhường CPU cho người đang dùng máy (tiến trình con cũng theo mức này).
(Get-Process -Id $PID).PriorityClass = 'BelowNormal'

function Invoke-Step([string]$Name, [scriptblock]$Cmd) {
    Write-Host "`n==> $Name" -ForegroundColor Cyan
    # PowerShell 5.1 coi dòng stderr của lệnh ngoài là lỗi khi đặt 'Stop'; chỉ xét mã thoát.
    $ErrorActionPreference = 'Continue'
    & $Cmd
    if ($LASTEXITCODE -ne 0) {
        Write-Host "THẤT BẠI: $Name" -ForegroundColor Red
        exit $LASTEXITCODE
    }
}

Invoke-Step 'Định dạng (cargo fmt)'   { cargo fmt --all -- --check }
Invoke-Step 'Lint (cargo clippy)'      { cargo clippy --workspace --all-targets -- -D warnings }

if (Get-Command cargo-nextest -ErrorAction SilentlyContinue) {
    Invoke-Step 'Test (cargo nextest)' { cargo nextest run --workspace }
} else {
    Invoke-Step 'Test (cargo test)'    { cargo test --workspace }
}
Invoke-Step 'Doc test'                 { cargo test --workspace --doc }

if (-not $Quick) {
    Invoke-Step 'Build x64 release'    { cargo build --workspace --release --target x86_64-pc-windows-msvc }
    Invoke-Step 'Build x86 release'    { cargo build --workspace --release --target i686-pc-windows-msvc }
    if (Get-Command cargo-deny -ErrorAction SilentlyContinue) {
        Invoke-Step 'Giấy phép & bảo mật (cargo deny)' { cargo deny check }
    } else {
        Write-Host "`n(bỏ qua cargo deny: chưa cài — cargo install cargo-deny)" -ForegroundColor Yellow
    }
}

Write-Host "`nTẤT CẢ ĐỀU QUA ✔" -ForegroundColor Green
