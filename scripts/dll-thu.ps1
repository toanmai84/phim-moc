# Tạm cho tài khoản này dùng DLL trong dist\ thay cho bản đã cài, để thử bản đang phát triển mà
# không cần quyền quản trị và không đụng bản đã cài. COM ưu tiên khai báo ở HKCU hơn HKLM.
# Cách dùng: .\scripts\dll-thu.ps1 (bật), .\scripts\dll-thu.ps1 -Off (trả lại như cũ)
param([switch]$Off)
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
$clsid = '{470C6CE7-9E50-4E89-95AB-87CB722CA34A}'
foreach ($k in @(@{ Arch = 'x64'; Key = "HKCU:\Software\Classes\CLSID\$clsid" }, @{ Arch = 'x86'; Key = "HKCU:\Software\Classes\WOW6432Node\CLSID\$clsid" })) {
    if ($Off) {
        if (Test-Path $k.Key) { Remove-Item $k.Key -Recurse }
        continue
    }
    $dll = "$root\dist\$($k.Arch)\phimmoc_tsf.dll"
    if (-not (Test-Path $dll)) { throw "Chưa có $dll" }
    if (-not (Test-Path "$($k.Key)\InprocServer32")) { New-Item "$($k.Key)\InprocServer32" -Force | Out-Null }
    Set-Item "$($k.Key)\InprocServer32" $dll
    Set-ItemProperty "$($k.Key)\InprocServer32" -Name ThreadingModel -Value Apartment
}
