# Đóng gói bộ cài: build DLL x64 + x86 và cửa sổ cài đặt rồi nhúng hết vào một file dist\phimmoc-setup.exe.
# Cách chạy: .\scripts\build-setup.ps1
$ErrorActionPreference = 'Stop'
Set-Location (Split-Path $PSScriptRoot -Parent)
# Nhường CPU cho người đang dùng máy (tiến trình con cũng theo mức này).
(Get-Process -Id $PID).PriorityClass = 'BelowNormal'
$x64 = 'x86_64-pc-windows-msvc'; $x86 = 'i686-pc-windows-msvc'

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
    # Ký trên bản sao: sửa file trong target\ thì cargo không biết và lần sau dùng nhầm.
    . "$PSScriptRoot\ky-so.ps1"
    $cert = Get-PhimMocCert
    $pack = 'target\dong-goi'
    New-Item -ItemType Directory -Force "$pack\x64", "$pack\x86" | Out-Null
    Copy-Item "target\$x64\release\phimmoc_tsf.dll" "$pack\x64"
    Copy-Item "target\$x86\release\phimmoc_tsf.dll" "$pack\x86"
    Copy-Item "target\$x64\release\phimmoc-settings.exe" $pack
    $inner = "$pack\x64\phimmoc_tsf.dll", "$pack\x86\phimmoc_tsf.dll", "$pack\phimmoc-settings.exe"
    if ($cert) { Set-PhimMocSignature $cert $inner }
    $env:PHIMMOC_DLL_X64, $env:PHIMMOC_DLL_X86, $env:PHIMMOC_SETTINGS_EXE = $inner | ForEach-Object { (Resolve-Path $_).Path }
    Invoke-Cargo build --locked --release --target $x64 -p phimmoc-setup
} finally {
    $env:CARGO_ENCODED_RUSTFLAGS = $oldFlags
    Remove-Item Env:PHIMMOC_DLL_X64, Env:PHIMMOC_DLL_X86, Env:PHIMMOC_SETTINGS_EXE -ErrorAction SilentlyContinue
}

# Windows mới cài không có thư viện chạy Visual C++: không file nào được cần tới nó.
foreach ($f in "target\$x64\release\phimmoc_tsf.dll", "target\$x86\release\phimmoc_tsf.dll", "target\$x64\release\phimmoc-settings.exe", "target\$x64\release\phimmoc-setup.exe" | Where-Object { $_ }) {
    $bytes = [Text.Encoding]::ASCII.GetString([IO.File]::ReadAllBytes($f))
    if ($bytes.IndexOf($env:USERPROFILE, [StringComparison]::OrdinalIgnoreCase) -ge 0 -or $bytes.IndexOf($cargoHome, [StringComparison]::OrdinalIgnoreCase) -ge 0) {
        Write-Host "THẤT BẠI: $f còn chứa đường dẫn riêng của máy này"; exit 1
    }
    if ($bytes -match 'VCRUNTIME140|api-ms-win-crt') {
        Write-Host "THẤT BẠI: $f còn cần thư viện Visual C++"; exit 1
    }
}
& "$PSScriptRoot\khong-mang.ps1"
if ($LASTEXITCODE) { exit 1 }
New-Item -ItemType Directory -Force dist | Out-Null
Copy-Item "target\$x64\release\phimmoc-setup.exe" dist\phimmoc-setup.exe
if ($cert) { Set-PhimMocSignature $cert 'dist\phimmoc-setup.exe'; Write-Host "Đã ký: $($cert.Subject)" }
else { Write-Host 'CHƯA KÝ SỐ: chạy .\scripts\tao-chung-chi.ps1 một lần để có chứng chỉ.' }
Get-Item dist\phimmoc-setup.exe | ForEach-Object { Write-Host "Xong: $($_.FullName) ($([int]($_.Length / 1KB)) KB)" }
