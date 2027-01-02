# Dựng hai bộ cài MSI chỉ để thử (build.yml), sau khi build-setup.ps1 đã chạy. Không bao giờ phát hành chúng.
#   phimmoc-cu.msi:   mang số phiên bản thấp hơn, DLL khác một byte, để thử nâng cấp và cài lùi;
#   phimmoc-hong.msi: bước đăng ký luôn báo lỗi, để thử việc trả lại.
# Cách chạy: .\scripts\msi-thu.ps1 -Out thư-mục
param([Parameter(Mandatory)][string]$Out)
$ErrorActionPreference = 'Stop'
Set-Location (Split-Path $PSScriptRoot -Parent)
function Build-Msi([string]$name, [scriptblock]$change) {
    $dir = "target\msi-thu\$name"
    Remove-Item $dir -Recurse -Force -ErrorAction SilentlyContinue
    New-Item -ItemType Directory -Force target\msi-thu | Out-Null
    Copy-Item target\dong-goi $dir -Recurse
    & $change (Resolve-Path $dir).Path
    & target\msi\release\phimmoc-msi.exe $dir "$Out\phimmoc-$name.msi"
    if ($LASTEXITCODE) { throw "không dựng được phimmoc-$name.msi" }
}
# Ghi 2.2.9 vào chỗ số phiên bản trong tài nguyên của file (VS_FIXEDFILEINFO).
function Set-OldVersion([string]$file) {
    $b = [IO.File]::ReadAllBytes($file); $mark = 0xbd, 0x04, 0xef, 0xfe, 0, 0, 1, 0
    for ($i = 0; $i -lt $b.Length - 32; $i++) {
        if ($b[$i] -ne 0xbd -or $b[$i + 1] -ne 4) { continue }
        if (Compare-Object $mark $b[$i..($i + 7)] -SyncWindow 0) { continue }
        foreach ($at in 8, 16) { [BitConverter]::GetBytes([uint32]0x00020002).CopyTo($b, $i + $at); [BitConverter]::GetBytes([uint32]0x00090000).CopyTo($b, $i + $at + 4) }
        [IO.File]::WriteAllBytes($file, $b); return
    }
    throw "$file không có số phiên bản"
}
Build-Msi 'cu' {
    param($dir)
    foreach ($f in Get-ChildItem $dir -Recurse -Include *.dll, *.exe) { Set-OldVersion $f.FullName }
}
# where.exe không hiểu "--msi add" nên luôn thoát với mã lỗi; số phiên bản của nó cao hơn nên được coi là bản mới.
Build-Msi 'hong' { param($dir) Copy-Item "$env:SystemRoot\System32\where.exe" "$dir\phimmoc-settings.exe" -Force }
