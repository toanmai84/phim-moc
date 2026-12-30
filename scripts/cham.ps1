# Gõ dồn phím thật vào ô chat của ứng dụng đang khựng: Enter gửi tin rồi cả ứng dụng đứng một lúc mà người dùng
# vẫn gõ. Chữ phải vào đúng tin, đúng thứ tự, đủ dấu.
# Cách chạy: .\scripts\cham.ps1 [-X86] [-DaCai: thử bản đã cài thay cho dist\] (cần tiền cảnh khoảng một phút, sau scripts\e2e.ps1)
param([string[]]$Kinds = @('edit-0', 'edit-700', 'rich-0', 'rich-700', 'doi-300', 'phim-0', 'phim-700'), [int[]]$Gaps = @(4, 25), [switch]$X86, [switch]$DaCai, [string]$Only)
$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = [Text.Encoding]::UTF8
Set-Location (Split-Path $PSScriptRoot -Parent)
$Kinds = @($Kinds -split ',' | ForEach-Object { $_.Trim() })
$exe = "target\$(if ($X86) { 'i686' } else { 'x86_64' })-pc-windows-msvc\release\phimmoc-e2e.exe"
# File do ứng dụng thử ghi, có khi đang ghi dở đúng lúc này.
function Read-Box([string]$f) { for ($i = 0; ; $i++) { try { return [IO.File]::ReadAllText($f) } catch { if ($i -ge 150) { throw }; Start-Sleep -Milliseconds 20 } } }
$tmp = Join-Path $env:TEMP "phimmoc-cham-$PID"; New-Item -ItemType Directory $tmp | Out-Null
$script:failed = 0; $script:passed = 0; $started = Get-Date
$running = @()
function Open-Host([string]$verb, [string]$kind) {
    $file = "$tmp\$kind.txt"
    $si = New-Object Diagnostics.ProcessStartInfo (Resolve-Path $exe).Path, "$verb `"$file`" $kind"
    $si.UseShellExecute = $false; $si.CreateNoWindow = $true
    $script:running += [Diagnostics.Process]::Start($si); Start-Sleep -Milliseconds 1000
    # Ứng dụng ghi tệp ngay khi vòng lặp của nó chạy lượt đầu. Máy mới cài đọc đĩa chậm có khi mất vài giây.
    for ($i = 0; $i -lt 200 -and -not (Test-Path $file); $i++) { Start-Sleep -Milliseconds 100 }
    $file
}
if (-not $DaCai) { & "$PSScriptRoot\dll-thu.ps1" }
try {
    [void](Open-Host 'host-edit' 'ngonngu')
    $saved = & $exe language PhimMocEditngonngu 042a
    if ($LASTEXITCODE -ne 0) { throw 'không chuyển được bàn phím sang VIE (cửa sổ khác giành tiền cảnh?)' }
    foreach ($kind in $Kinds) {
        foreach ($gap in $Gaps) {
            $f = Open-Host 'host-cham' $kind
            $sent = ''
            # Ứng dụng lấy phím trước mọi thông điệp thì hai từ liền nhau trong một câu đã hỏng ở tầng Windows (từ sau
            # ghi đè chữ chốt của từ trước), bộ gõ nào cũng vậy: ở đó chỉ thử các phím đứng sau Enter.
            $cases = @(if ($kind -like 'phim-*') { @('chaof⏎⏎DDi⏎', 'chào||Đi|'), @('Vieejt⏎ok⏎⏎⏎dduwowngf⏎', 'Việt|ok|||đường|'), @('maf⏎⏎1⏎nuwax⏎', 'mà||1|nữa|')
                # Thả Shift đúng lúc bộ gõ tạm nhả nó để phát lại Enter đang chờ.
                if ($kind -eq 'phim-700') { , @('a⏎roofi⏎⏎⏎Ⓢddi⏎', 'a|rồi|||đi|') } } else { @('chaof banj⏎DDi hocj⏎', 'chào bạn|Đi học|'), @('Vieejt⏎ok⏎dduwowngf ddi⏎', 'Việt|ok|đường đi|'), @('hoom nay⏎mai⏎⏎nuwax⏎⏎Roofi⏎ddax nhes ', 'hôm nay|mai||nữa||Rồi|đã nhé ') })
            foreach ($c in @($cases | Where-Object { -not $Only -or $_[0] -match $Only })) {
                & $exe type-window "PhimMocCham-$kind" $c[0] $gap keep | Tee-Object -Variable why | Out-Null; if ($LASTEXITCODE) { $script:failed++; Write-Host "  SAI : [$kind, cách $gap ms] $($c[0]) -> $why"; break }
                $sent += $c[1]; $got = ''
                for ($i = 0; $i -lt 100; $i++) { Start-Sleep -Milliseconds 150; $got = Read-Box $f; if ($got -ceq $sent) { break } }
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
