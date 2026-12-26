# Gõ dồn phím thật vào ô chat của ứng dụng đang khựng: Enter gửi tin rồi cả ứng dụng đứng một lúc mà người dùng
# vẫn gõ. Chữ phải vào đúng tin, đúng thứ tự, đủ dấu.
# Cách chạy: .\scripts\cham.ps1 [-X86] [-DaCai: thử bản đã cài thay cho dist\] (cần tiền cảnh khoảng một phút, sau scripts\e2e.ps1)
param([string[]]$Kinds = @('edit-0', 'edit-700', 'rich-0', 'rich-700', 'doi-300'), [int[]]$Gaps = @(4, 25), [switch]$X86, [switch]$DaCai)
$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = [Text.Encoding]::UTF8
Set-Location (Split-Path $PSScriptRoot -Parent)
$Kinds = @($Kinds -split ',' | ForEach-Object { $_.Trim() })
$exe = "target\$(if ($X86) { 'i686' } else { 'x86_64' })-pc-windows-msvc\release\phimmoc-e2e.exe"
# File do ứng dụng thử ghi, có khi đang ghi dở đúng lúc này.
function Read-Box([string]$f) { for ($i = 0; ; $i++) { try { return [IO.File]::ReadAllText($f) } catch { if ($i -ge 20) { throw }; Start-Sleep -Milliseconds 20 } } }
$tmp = Join-Path $env:TEMP "phimmoc-cham-$PID"; New-Item -ItemType Directory $tmp | Out-Null
$script:failed = 0; $script:passed = 0; $started = Get-Date
$running = @()
function Open-Host([string]$verb, [string]$kind) {
    $file = "$tmp\$kind.txt"
    $si = New-Object Diagnostics.ProcessStartInfo (Resolve-Path $exe).Path, "$verb `"$file`" $kind"
    $si.UseShellExecute = $false; $si.CreateNoWindow = $true
    $script:running += [Diagnostics.Process]::Start($si); Start-Sleep -Milliseconds 1000
    $file
}
if (-not $DaCai) { & "$PSScriptRoot\dll-thu.ps1" }
try {
    [void](Open-Host 'host-edit' 'ngonngu')
    $saved = & $exe language PhimMocEditngonngu 042a
    foreach ($kind in $Kinds) {
        foreach ($gap in $Gaps) {
            $f = Open-Host 'host-cham' $kind
            $sent = ''
            foreach ($c in @('chaof banj⏎DDi hocj⏎', 'chào bạn|Đi học|'), @('Vieejt⏎ok⏎dduwowngf ddi⏎', 'Việt|ok|đường đi|'), @('hoom nay⏎mai⏎nuwax nhes ', 'hôm nay|mai|nữa nhé ')) {
                & $exe type-window "PhimMocCham-$kind" $c[0] $gap keep | Out-Null; if ($LASTEXITCODE) { throw "không gõ được vào $kind" }
                $sent += $c[1]; $got = ''
                for ($i = 0; $i -lt 40; $i++) { Start-Sleep -Milliseconds 150; $got = Read-Box $f; if ($got -ceq $sent) { break } }
                if ($got -ceq $sent) { $script:passed++; Write-Host "  đúng: [$kind, cách $gap ms] $($c[0])" }
                else { $script:failed++; Write-Host "  SAI : [$kind, cách $gap ms] $($c[0]) -> '$got'`n        mong '$sent'"; break }
            }
            Stop-Process -Id $running[-1].Id -Force -ErrorAction SilentlyContinue; Start-Sleep -Milliseconds 200
        }
    }
} finally {
    if ($saved -and $saved -ne '042a') { & $exe language PhimMocEditngonngu $saved | Out-Null }
    $running | ForEach-Object { Stop-Process -Id $_.Id -Force -ErrorAction SilentlyContinue }
    if (-not $DaCai) { & "$PSScriptRoot\dll-thu.ps1" -Off }
    Start-Sleep -Milliseconds 300; Remove-Item $tmp -Recurse -ErrorAction SilentlyContinue
}
$crashes = & "$PSScriptRoot\sap.ps1" -Since $started
if ($crashes) { $script:failed += $crashes }
Write-Host "`n$script:passed ca đúng, $script:failed ca sai"
if ($script:failed) { exit 1 }
