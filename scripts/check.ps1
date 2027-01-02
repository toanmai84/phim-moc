# Kiểm tra toàn bộ dự án Phím Mộc ngay trên máy.
# Cách dùng:  .\scripts\check.ps1            (đầy đủ)
#             .\scripts\check.ps1 -Quick     (bỏ qua các bản release, cargo-deny và cổng mạng)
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
Invoke-Step 'Lint (cargo clippy)'      { cargo clippy --locked --workspace --all-targets -- -D warnings }

if (Get-Command cargo-nextest -ErrorAction SilentlyContinue) {
    Invoke-Step 'Test (cargo nextest)' { cargo nextest run --locked --workspace }
} else {
    Invoke-Step 'Test (cargo test)'    { cargo test --locked --workspace }
}
Invoke-Step 'Doc test'                 { cargo test --locked --workspace --doc }
# Trình dựng bộ cài MSI đứng riêng: workspace khác, Cargo.lock khác.
Invoke-Step 'Trình dựng MSI: định dạng' { cargo fmt --manifest-path tools\msi\Cargo.toml -- --check }
Invoke-Step 'Trình dựng MSI: lint'      { cargo clippy --locked --manifest-path tools\msi\Cargo.toml --all-targets -- -D warnings }
Invoke-Step 'Trình dựng MSI: test'      { cargo test --locked --manifest-path tools\msi\Cargo.toml }

if (-not $Quick) {
    Invoke-Step 'Build x64 release'    { cargo build --locked --workspace --release --target x86_64-pc-windows-msvc }
    Invoke-Step 'Build x86 release'    { cargo build --locked --workspace --release --target i686-pc-windows-msvc }
    # Thiếu cargo-deny là trượt: cổng im lặng bỏ qua thì không phải là cổng (cargo install --locked cargo-deny).
    Invoke-Step 'Giấy phép & bảo mật (cargo deny)' {
        if (Get-Command cargo-deny -ErrorAction SilentlyContinue) { cargo deny --locked check; if (-not $LASTEXITCODE) { cargo deny --locked --manifest-path tools\msi\Cargo.toml check } }
        else { Write-Host 'Chưa cài cargo-deny.'; cmd /c 'exit 1' }
    }
    Invoke-Step 'Không có đường ra mạng'          { & "$PSScriptRoot\khong-mang.ps1" }
}

Write-Host "`nTẤT CẢ ĐỀU QUA ✔" -ForegroundColor Green
