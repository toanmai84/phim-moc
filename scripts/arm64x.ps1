# Dựng DLL chuyển tiếp cho máy ARM64. Ứng dụng ARM64 và ứng dụng x64 giả lập nạp bộ gõ từ cùng một chỗ đăng ký, mà
# mỗi loại cần một DLL riêng. DLL kiểu ARM64X này không có mã, chỉ chỉ đường: ứng dụng ARM64 tới phimmoc_arm64.dll,
# ứng dụng x64 tới phimmoc_x64.dll, cả hai nằm cạnh nó. Cần bộ công cụ C++ cho ARM64 của Visual Studio.
# Cách chạy: .\scripts\arm64x.ps1 -Out đường-dẫn.dll
param([Parameter(Mandatory)][string]$Out)
$ErrorActionPreference = 'Stop'
$Out = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($Out)
$vs = & "${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer\vswhere.exe" -latest -products * -requires Microsoft.VisualStudio.Component.VC.Tools.ARM64 -property installationPath
if (-not $vs) { throw 'Không có bộ công cụ C++ cho ARM64 của Visual Studio.' }
$work = "$Out.tam"
New-Item -ItemType Directory -Force $work | Out-Null
Push-Location $work
try {
    Set-Content rong.cpp '' -Encoding ascii
    foreach ($a in 'arm64', 'x64') {
        @('EXPORTS') + ('DllGetClassObject', 'DllCanUnloadNow', 'DllRegisterServer', 'DllUnregisterServer' | ForEach-Object { "    $_ = phimmoc_$a.$_" }) | Set-Content "$a.def" -Encoding ascii
    }
    # Theo tài liệu "Build Arm64X Binaries" của Microsoft, phần DLL chỉ để chuyển tiếp.
    @"
@call "$vs\VC\Auxiliary\Build\vcvarsall.bat" amd64_arm64 >nul || exit /b 1
cl /nologo /c /Forong_arm64.obj rong.cpp || exit /b 1
cl /nologo /c /arm64EC /Forong_x64.obj rong.cpp || exit /b 1
link /lib /nologo /machine:x64 /def:x64.def /out:x64.lib || exit /b 1
link /lib /nologo /machine:arm64 /def:arm64.def /out:arm64.lib || exit /b 1
link /nologo /dll /noentry /machine:arm64x /defArm64Native:arm64.def /def:x64.def rong_arm64.obj rong_x64.obj /out:ra.dll arm64.lib x64.lib || exit /b 1
"@ | Set-Content dung.cmd -Encoding ascii
    $ErrorActionPreference = 'Continue'
    $said = cmd /d /c dung.cmd 2>&1 | ForEach-Object { "$_" }
    if ($LASTEXITCODE) { $said | Write-Host; throw 'Không dựng được DLL chuyển tiếp cho ARM64.' }
    Copy-Item ra.dll $Out -Force
} finally { Pop-Location }
