# Kiểm thử đầu-cuối Phím Mộc qua TSF thật (cả x64 và x86).
#
# 1. Build bản release của DLL và chương trình kiểm thử.
# 2. Thay DLL trong dist\ và tạm cho tài khoản này dùng nó (scripts\dll-thu.ps1). DLL cũ đang bị ứng dụng
#    nạp thì được đổi tên thành phimmoc_tsf.old-*.dll, không cần đăng ký lại.
# 3. Chạy phimmoc-e2e: gõ phím qua TSF vào ô RichEdit của chính nó, so kết quả.
#
# Cách chạy: .\scripts\e2e.ps1 [-Cases 2000] [-Seed 123] [-BuildOnly]
param(
    [int]$Cases = 2000,
    [UInt64]$Seed = 0,
    # Chỉ build và thay DLL trong dist\, để chạy tiếp các script khác.
    [switch]$BuildOnly
)

$ErrorActionPreference = 'Stop'
Set-Location (Split-Path $PSScriptRoot -Parent)

$targets = @(
    @{ Arch = 'x64'; Triple = 'x86_64-pc-windows-msvc' },
    @{ Arch = 'x86'; Triple = 'i686-pc-windows-msvc' }
)
$failed = $false
$stamp = Get-Date -Format 'yyyyMMddHHmmss'

# Build cả hai kiến trúc trong một lượt cargo.
Write-Host '==> Build x64 + x86'
# Nhường CPU cho người đang dùng máy (tiến trình con cũng theo mức này).
(Get-Process -Id $PID).PriorityClass = 'BelowNormal'
$ErrorActionPreference = 'Continue'
cargo build --release --target $targets[0].Triple --target $targets[1].Triple -p phimmoc-tsf -p phimmoc-e2e -p phimmoc-settings 2>&1 | Where-Object { "$_" -match '^(error|warning)' }
$code = $LASTEXITCODE
$ErrorActionPreference = 'Stop'
if ($code -ne 0) { Write-Host 'THẤT BẠI: build'; exit 1 }
(Get-Process -Id $PID).PriorityClass = 'Normal'

foreach ($t in $targets) {
    $built = "target\$($t.Triple)\release\phimmoc_tsf.dll"
    $dist = "dist\$($t.Arch)"
    $live = "$dist\phimmoc_tsf.dll"
    New-Item -ItemType Directory -Force $dist | Out-Null
    $same = (Test-Path $live) -and ((Get-FileHash $live).Hash -eq (Get-FileHash $built).Hash)
    if (-not $same) {
        if (Test-Path $live) { Rename-Item $live "phimmoc_tsf.old-$stamp.dll" }
        Copy-Item $built $live
        Write-Host "    Đã thay DLL $($t.Arch) trong $dist"
    }
    # Ứng dụng chạy trong sandbox (UWP, AppContainer) chỉ nạp được DLL mà nhóm
    # "ALL (RESTRICTED) APPLICATION PACKAGES" đọc được.
    icacls $dist /grant '*S-1-15-2-1:(OI)(CI)(RX)' '*S-1-15-2-2:(OI)(CI)(RX)' /T /Q | Out-Null
}

# Cửa sổ cài đặt nằm cạnh hai thư mục DLL, menu của nút V/E mở nó. Đang mở thì đổi tên như DLL.
$exe = 'dist\phimmoc-settings.exe'
$built = "target\$($targets[0].Triple)\release\phimmoc-settings.exe"
if (-not (Test-Path $exe) -or (Get-FileHash $exe).Hash -ne (Get-FileHash $built).Hash) {
    if (Test-Path $exe) { Rename-Item $exe "phimmoc-settings.old-$stamp.exe" }
    Copy-Item $built $exe
}

if ($BuildOnly) { Write-Host 'Đã build và thay DLL.'; exit 0 }

# Chạy lần lượt: TSF chỉ đưa phím cho bộ gõ của ứng dụng đang ở tiền cảnh, hai tiến trình
# cùng chạy sẽ giành tiền cảnh của nhau và báo sai. (check.ps1 thì chạy song song được.)
$argsList = @("$Cases")
if ($Seed -ne 0) { $argsList += "$Seed" }
& "$PSScriptRoot\dll-thu.ps1"
try {
foreach ($t in $targets) {
    Write-Host "==> Kiểm thử đầu-cuối $($t.Arch)"
    & "target\$($t.Triple)\release\phimmoc-e2e.exe" @argsList
    if ($LASTEXITCODE -ne 0) { $failed = $true; Write-Host "THẤT BẠI: kiểm thử $($t.Arch) (mã $LASTEXITCODE)" }
}
} finally { & "$PSScriptRoot\dll-thu.ps1" -Off }

# Dọn các DLL cũ không còn bị ứng dụng nào giữ.
Get-ChildItem dist -Recurse -Include 'phimmoc_tsf.old-*.dll', 'phimmoc-settings.old-*.exe' | ForEach-Object {
    try { Remove-Item $_.FullName -ErrorAction Stop } catch { }
}

if ($failed) { exit 1 }
Write-Host "`nKIỂM THỬ ĐẦU-CUỐI ĐỀU QUA ✔"
