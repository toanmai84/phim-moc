# Dựng DLL chuyển tiếp cho máy ARM64. Ứng dụng ARM64 và ứng dụng x64 giả lập nạp bộ gõ từ cùng một chỗ đăng ký, mà
# mỗi loại cần một DLL riêng. DLL kiểu ARM64X này không có mã, chỉ chỉ đường: ứng dụng ARM64 tới phimmoc_arm64.dll,
# ứng dụng x64 tới phimmoc_x64.dll, cả hai nằm cạnh nó. Cần bộ công cụ C++ cho ARM64 của Visual Studio.
# Cách chạy: .\scripts\arm64x.ps1 -Out đường-dẫn.dll
param([Parameter(Mandatory)][string]$Out)
$ErrorActionPreference = 'Stop'
$Out = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($Out)
$vs = & "${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer\vswhere.exe" -latest -products * -requires Microsoft.VisualStudio.Component.VC.Tools.ARM64 -property installationPath
if (-not $vs) { throw 'Không có bộ công cụ C++ cho ARM64 của Visual Studio.' }
$version = (Select-String -Path "$PSScriptRoot\..\Cargo.toml" -Pattern '^version = "(.+)"').Matches[0].Groups[1].Value
$work = "$Out.tam"
New-Item -ItemType Directory -Force $work | Out-Null
Push-Location $work
try {
    Set-Content rong.cpp '' -Encoding ascii
    foreach ($a in 'arm64', 'x64') {
        @('EXPORTS') + ('DllGetClassObject', 'DllCanUnloadNow', 'DllRegisterServer', 'DllUnregisterServer' | ForEach-Object { "    $_ = phimmoc_$a.$_" }) | Set-Content "$a.def" -Encoding ascii
    }
    # Tên và số bản trong thẻ Details, như các file khác (crates\resource). UTF-16 thì rc.exe đọc đúng tiếng Việt.
    $numbers = "$(($version -split '[-+]')[0] -replace '\.', ','),0"
    @"
1 VERSIONINFO
FILEVERSION $numbers
PRODUCTVERSION $numbers
FILEFLAGSMASK 0x3fL
FILEFLAGS 0
FILEOS 0x40004L
FILETYPE 2
BEGIN
  BLOCK "StringFileInfo"
  BEGIN
    BLOCK "042A04B0"
    BEGIN
      VALUE "CompanyName", "Mai Mỹ Toàn\0"
      VALUE "FileDescription", "Bộ gõ tiếng Việt Phím Mộc: chỉ đường cho ứng dụng ARM64 và x64\0"
      VALUE "FileVersion", "$version\0"
      VALUE "InternalName", "phimmoc_tsf.dll\0"
      VALUE "LegalCopyright", "© Mai Mỹ Toàn. MIT OR Apache-2.0\0"
      VALUE "OriginalFilename", "phimmoc_tsf.dll\0"
      VALUE "ProductName", "Phím Mộc\0"
      VALUE "ProductVersion", "$version\0"
    END
  END
  BLOCK "VarFileInfo"
  BEGIN
    VALUE "Translation", 0x042A, 1200
  END
END
"@ | Set-Content ban.rc -Encoding Unicode
    # Theo tài liệu "Build Arm64X Binaries" của Microsoft, phần DLL chỉ để chuyển tiếp.
    @"
@call "$vs\VC\Auxiliary\Build\vcvarsall.bat" amd64_arm64 >nul || exit /b 1
cl /nologo /c /Forong_arm64.obj rong.cpp || exit /b 1
cl /nologo /c /arm64EC /Forong_x64.obj rong.cpp || exit /b 1
rc /nologo /fo ban.res ban.rc || exit /b 1
link /lib /nologo /machine:x64 /def:x64.def /out:x64.lib || exit /b 1
link /lib /nologo /machine:arm64 /def:arm64.def /out:arm64.lib || exit /b 1
link /nologo /dll /noentry /machine:arm64x /defArm64Native:arm64.def /def:x64.def rong_arm64.obj rong_x64.obj ban.res /out:ra.dll arm64.lib x64.lib || exit /b 1
"@ | Set-Content dung.cmd -Encoding ascii
    $ErrorActionPreference = 'Continue'
    $said = cmd /d /c dung.cmd 2>&1 | ForEach-Object { "$_" }
    if ($LASTEXITCODE) { $said | Write-Host; throw 'Không dựng được DLL chuyển tiếp cho ARM64.' }
    $said = (Get-Item ra.dll).VersionInfo
    if ($said.FileVersion -ne $version -or $said.ProductName -ne 'Phím Mộc') { throw "DLL chuyển tiếp ghi sai thông tin: '$($said.ProductName)' '$($said.FileVersion)'" }
    Copy-Item ra.dll $Out -Force
} finally { Pop-Location }
