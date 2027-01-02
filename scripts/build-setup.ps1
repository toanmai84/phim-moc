# Đóng gói bộ cài: build DLL x64, x86, ARM64 và cửa sổ cài đặt, rồi dựng dist\phimmoc.msi (Windows Installer tự cài,
# không có chương trình cài riêng) và dist\phimmoc-setup.exe (một chương trình chứa hết mọi file).
# Máy build chưa có đồ nghề ARM64 (rustup target add aarch64-pc-windows-msvc, công cụ C++ ARM64 của Visual Studio) thì
# bộ cài thiếu phần đó và từ chối máy ARM64; trên GitHub Actions thì thiếu là trượt.
# Cách chạy: .\scripts\build-setup.ps1
$ErrorActionPreference = 'Stop'
Set-Location (Split-Path $PSScriptRoot -Parent)
# Nhường CPU cho người đang dùng máy (tiến trình con cũng theo mức này).
(Get-Process -Id $PID).PriorityClass = 'BelowNormal'
$x64 = 'x86_64-pc-windows-msvc'; $x86 = 'i686-pc-windows-msvc'; $arm64 = 'aarch64-pc-windows-msvc'
$arm = @(rustup target list --installed) -contains $arm64
if (-not $arm -and $env:GITHUB_ACTIONS) { Write-Host 'THẤT BẠI: thiếu Rust cho ARM64'; exit 1 }

function Invoke-Cargo {
    $ErrorActionPreference = 'Continue'
    cargo @args 2>&1 | Where-Object { "$_" -match '^(error|warning)|-->' }
    if ($LASTEXITCODE -ne 0) { Write-Host 'THẤT BẠI: build'; exit 1 }
}
# Trình biên dịch ghi đường dẫn mã nguồn vào thông báo lỗi, tức là ghi cả tên tài khoản Windows
# của người build: thay bằng tên chung. Biến này thay hẳn rustflags trong .cargo\config.toml.
$cargoHome = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { "$env:USERPROFILE\.cargo" }
$oldFlags = $env:CARGO_ENCODED_RUSTFLAGS
$env:CARGO_ENCODED_RUSTFLAGS = @('-C', 'target-feature=+crt-static', "--remap-path-prefix=$env:USERPROFILE=~",
    "--remap-path-prefix=$cargoHome=cargo", "--remap-path-prefix=$PWD=phimmoc") -join [char]0x1f
try {
    Invoke-Cargo build --locked --release --target $x64 --target $x86 -p phimmoc-tsf -p phimmoc-e2e -p phimmoc-settings
    if ($arm) { Invoke-Cargo build --locked --release --target $arm64 -p phimmoc-tsf -p phimmoc-e2e }
    # Ký trên bản sao: sửa file trong target\ thì cargo không biết và lần sau dùng nhầm.
    . "$PSScriptRoot\ky-so.ps1"
    $cert = Get-PhimMocCert
    $pack = 'target\dong-goi'
    # Không để sót file của lần build trước: bộ cài MSI lấy mọi thứ có trong thư mục này.
    Remove-Item $pack -Recurse -Force -ErrorAction SilentlyContinue
    New-Item -ItemType Directory -Force "$pack\x64", "$pack\x86" | Out-Null
    Copy-Item "target\$x64\release\phimmoc_tsf.dll" "$pack\x64"
    Copy-Item "target\$x86\release\phimmoc_tsf.dll" "$pack\x86"
    Copy-Item "target\$x64\release\phimmoc-settings.exe" $pack
    $inner = [ordered]@{ PHIMMOC_DLL_X64 = "$pack\x64\phimmoc_tsf.dll"; PHIMMOC_DLL_X86 = "$pack\x86\phimmoc_tsf.dll"; PHIMMOC_SETTINGS_EXE = "$pack\phimmoc-settings.exe" }
    if ($arm) {
        New-Item -ItemType Directory -Force "$pack\arm64" | Out-Null
        Copy-Item "target\$arm64\release\phimmoc_tsf.dll" "$pack\arm64\phimmoc_arm64.dll"
        & "$PSScriptRoot\arm64x.ps1" -Out "$pack\arm64\phimmoc_tsf.dll"
        $inner.PHIMMOC_DLL_ARM64 = "$pack\arm64\phimmoc_arm64.dll"; $inner.PHIMMOC_DLL_ARM64X = "$pack\arm64\phimmoc_tsf.dll"
    }
    if ($cert) { Set-PhimMocSignature $cert @($inner.Values) }
    New-Item -ItemType Directory -Force dist | Out-Null
    Invoke-Cargo build --locked --release --manifest-path tools\msi\Cargo.toml --target-dir target\msi
    & target\msi\release\phimmoc-msi.exe $pack dist\phimmoc.msi
    if ($LASTEXITCODE) { Write-Host 'THẤT BẠI: dựng bộ cài MSI'; exit 1 }
    foreach ($name in $inner.Keys) { Set-Item "Env:$name" (Resolve-Path $inner[$name]).Path }
    Invoke-Cargo build --locked --release --target $x64 -p phimmoc-setup
} finally {
    $env:CARGO_ENCODED_RUSTFLAGS = $oldFlags
    Remove-Item Env:PHIMMOC_DLL_*, Env:PHIMMOC_SETTINGS_EXE -ErrorAction SilentlyContinue
}

# Windows mới cài không có thư viện chạy Visual C++: không file nào được cần tới nó.
$made = @("target\$x64\release\phimmoc_tsf.dll", "target\$x86\release\phimmoc_tsf.dll", "target\$x64\release\phimmoc-settings.exe", "target\$x64\release\phimmoc-setup.exe")
if ($arm) { $made += "target\$arm64\release\phimmoc_tsf.dll" }
foreach ($f in $made) {
    $bytes = [Text.Encoding]::ASCII.GetString([IO.File]::ReadAllBytes($f))
    if ($bytes.IndexOf($env:USERPROFILE, [StringComparison]::OrdinalIgnoreCase) -ge 0 -or $bytes.IndexOf($cargoHome, [StringComparison]::OrdinalIgnoreCase) -ge 0) {
        Write-Host "THẤT BẠI: $f còn chứa đường dẫn riêng của máy này"; exit 1
    }
    if ($bytes -match 'VCRUNTIME140|api-ms-win-crt') {
        Write-Host "THẤT BẠI: $f còn cần thư viện Visual C++"; exit 1
    }
}
& "$PSScriptRoot\khong-mang.ps1" -Files $made
if ($LASTEXITCODE) { exit 1 }
Copy-Item "target\$x64\release\phimmoc-setup.exe" dist\phimmoc-setup.exe
if ($cert) { Set-PhimMocSignature $cert 'dist\phimmoc-setup.exe', 'dist\phimmoc.msi'; Write-Host "Đã ký: $($cert.Subject)" }
else { Write-Host 'CHƯA KÝ SỐ: chạy .\scripts\tao-chung-chi.ps1 một lần để có chứng chỉ.' }
if (-not $arm) { Write-Host 'Bộ cài này không có phần cho máy ARM64.' }
Get-Item dist\phimmoc.msi, dist\phimmoc-setup.exe | ForEach-Object { Write-Host "Xong: $($_.FullName) ($([int]($_.Length / 1KB)) KB)" }
