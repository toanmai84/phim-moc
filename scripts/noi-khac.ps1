# Gõ phím thật vào những nơi KHÔNG phải ô nhập của Windows: cửa sổ tự vẽ (game, trình phát video,
# phần mềm dùng phím tắt một chữ cái), menu đang mở, ô chữ tự vẽ, cửa sổ lệnh cổ điển. Phím phải tới
# đúng nơi như khi không có bộ gõ; ô chữ tự vẽ vẫn phải gõ được tiếng Việt.
# Cách chạy: .\scripts\noi-khac.ps1 [-X86] [-DaCai: thử bản đã cài thay cho dist\] (cần tiền cảnh khoảng một phút, sau scripts\e2e.ps1)
param([string[]]$Kinds = @('game', 'tro-chuyen', 'menu', 've-chu', 'con-tro', 'tu-lo', 'doi-cu', 'bam-chuot', 'chua-cau', 'nhieu', 'lenh'), [int]$Gap = 30, [switch]$X86, [switch]$DaCai)
$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = [Text.Encoding]::UTF8
Set-Location (Split-Path $PSScriptRoot -Parent)
$Kinds = @($Kinds -split ',' | ForEach-Object { $_.Trim() })
$exe = "target\$(if ($X86) { 'i686' } else { 'x86_64' })-pc-windows-msvc\release\phimmoc-e2e.exe"
$tmp = Join-Path $env:TEMP "phimmoc-noi-khac-$PID"; New-Item -ItemType Directory $tmp | Out-Null
$script:failed = 0; $script:passed = 0; $started = Get-Date
function Check([string]$name, [string]$got, [string]$want) {
    if ($got -ceq $want) { $script:passed++; Write-Host "  đúng: $name -> $got" }
    else { $script:failed++; Write-Host "  SAI : $name -> '$got'`n        mong '$want'" }
}
# Ô thử ghi chữ ra tệp sau mỗi phím, ổ đĩa của máy mới có lúc bận nửa giây hay hơn: chưa đúng thì đợi thêm, lâu nhất 5 giây.
function Read-Box([string]$f, [string]$want) {
    for ($i = 0; ; $i++) { $got = $null; try { $got = [IO.File]::ReadAllText($f) } catch { }; if ($got -ceq $want -or $i -ge 50) { return $got }; Start-Sleep -Milliseconds 100 }
}
# Dấu [ghép] ở đầu là câu bộ gõ hỏi xem cửa sổ có nhập chữ không (`places_composition`).
# Cửa sổ thật sự nhận phím "abc": mỗi phím là nhấn, chữ, nhả.
function Plain([string]$keys) { (@($keys.ToCharArray() | ForEach-Object { $v = '{0:X}' -f [int][char]([string]$_).ToUpper(); "+$v '$_' -$v" }) -join ' ') }
function Chars([string]$log) { -join ([regex]::Matches($log, "'((?:\\u\{[0-9a-f]+\}|\\.|[^'])+)'") | ForEach-Object { $c = $_.Groups[1].Value; if ($c -match '^\\u\{(.+)\}$') { [char][Convert]::ToInt32($Matches[1], 16) } else { $c } }) }
# Ô tạm mà Windows hiện chữ đang ghép cho cửa sổ không biết tự hiện.
Add-Type -Namespace PN -Name W -MemberDefinition @'
delegate bool Each(IntPtr h, IntPtr l);
[DllImport("user32.dll")] static extern bool EnumWindows(Each f, IntPtr l);
[DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
[DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetClassNameW(IntPtr h, System.Text.StringBuilder s, int n);
[DllImport("user32.dll")] static extern int GetWindowLong(IntPtr h, int i);
// Phím gỗ V/E: ô Static trong suốt, bỏ qua chuột, không nhận focus.
public static int Keys() { var n = 0; EnumWindows((h, l) => { var s = new System.Text.StringBuilder(99); GetClassNameW(h, s, 99); if (IsWindowVisible(h) && s.ToString() == "Static" && (GetWindowLong(h, -20) & 0x080800A0) == 0x080800A0) n++; return true; }, IntPtr.Zero); return n; }
public static string Boxes() { var found = ""; EnumWindows((h, l) => { var s = new System.Text.StringBuilder(99); GetClassNameW(h, s, 99); if (IsWindowVisible(h) && s.ToString().Contains("MSCTFIME")) found += s + ";"; return true; }, IntPtr.Zero); return found; }
'@
function Get-Boxes { [PN.W]::Boxes() }
$running = @()
function Open-Host([string]$verb, [string]$kind) {
    $file = "$tmp\$kind.txt"
    $si = New-Object Diagnostics.ProcessStartInfo (Resolve-Path $exe).Path, "$verb `"$file`" $kind"
    $si.UseShellExecute = $false; $si.CreateNoWindow = $true
    $script:running += [Diagnostics.Process]::Start($si); Start-Sleep -Milliseconds 1200
    $file
}
function Send([string]$kind, [string]$keys) { & $exe type-window "PhimMocKeys-$kind" $keys $Gap keep | Out-Null; if ($LASTEXITCODE) { throw "không gõ được vào $kind" }; Start-Sleep -Milliseconds 500 }
function Read-Log([string]$f) { ([IO.File]::ReadAllText($f) -replace '\+7B |-7B ', '').Trim() }
# Cửa sổ lệnh cổ điển (conhost, không phải Windows Terminal). `rem` là ghi chú, không chạy gì.
function Test-Console {
    Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes
    $script:running += Start-Process conhost.exe 'cmd.exe /k title PhimMocConsole' -PassThru
    # Chạy quyền quản trị thì tiêu đề là "Administrator: PhimMocConsole".
    $win = $null
    for ($i = 0; $i -lt 20 -and -not $win; $i++) {
        Start-Sleep -Milliseconds 500
        $win = [Windows.Automation.AutomationElement]::RootElement.FindAll('Children', [Windows.Automation.Condition]::TrueCondition) | Where-Object { $_.Current.Name -like '*PhimMocConsole' } | Select-Object -First 1
    }
    if (-not $win) { Check 'cửa sổ lệnh' 'không thấy' 'thấy'; return }
    & $exe type-window "hwnd:$($win.Current.NativeWindowHandle)" 'rem Vieejt Nam dduwowngf.' $Gap keep | Out-Null
    Start-Sleep -Milliseconds 700
    $has = New-Object Windows.Automation.PropertyCondition ([Windows.Automation.AutomationElement]::IsTextPatternAvailableProperty), $true
    $text = $win.FindFirst('Subtree', $has).GetCurrentPattern([Windows.Automation.TextPattern]::Pattern).DocumentRange.GetText(-1)
    Check 'cửa sổ lệnh cổ điển' ([regex]::Match($text, 'rem .*').Value.Trim()) 'rem Việt Nam đường.'
}
# Cửa sổ kiểu ANSI, như trình soạn VBA của Office và phần mềm viết bằng VB6.
function Test-Ansi {
    # Nơi nào nhận đủ chữ thì gõ như thường, nơi nào sẽ mất chữ thì phím đi thẳng.
    foreach ($k in 'edit', 'lop', 'rich', 'rich2', 'rich1', 'tu-ve', 'khong-con-tro', 'doc-w') {
        $want = if ($k -in 'rich', 'rich2', 'rich1', 'doc-w') { 'Việt Nam đường ' } else { 'Vieejt Nam dduwowngf ' }
        $f = Open-Host 'host-ansi' $k
        & $exe type-window "PhimMocAnsi-$k" 'Vieejt Nam dduwowngf ' $Gap keep | Out-Null
        if ($LASTEXITCODE) { throw "không gõ được vào $k" }
        Start-Sleep -Milliseconds 500
        $got = Read-Box $f $want
        Check "cửa sổ kiểu cũ $k ($([IO.File]::ReadAllText("$f.log")))" $got $want
    }
}
# Bấm chuột sang chỗ khác lúc từ còn gõ dở, ở ô nhập cổ điển: từ ở lại chỗ cũ, chữ sau vào chỗ mới.
function Test-Click {
    $f = Open-Host 'host-edit' 'bam'
    foreach ($c in @('mot hai tieens', 'x ', 'x mot hai tiến'), @('mot vieet', 'nam ', 'nam mot viêt'), @('mot hai ', 'ddi ', 'đi mot hai ')) {
        & $exe type-window PhimMocEditbam "⌦$($c[0])" $Gap keep | Out-Null; if ($LASTEXITCODE) { throw 'không gõ được vào ô' }
        & $exe click-window PhimMocEditbam 2 14 | Out-Null; if ($LASTEXITCODE) { throw 'không click được vào ô' }
        & $exe type-window PhimMocEditbam $c[1] $Gap keep | Out-Null; Start-Sleep -Milliseconds 700
        Check "gõ dở `"$($c[0])`", bấm về đầu ô, gõ `"$($c[1])`"" (Read-Box $f $c[2]) $c[2]
    }
}
# Gõ, và đếm phím gỗ V/E nhiều nhất từng hiện cùng lúc trong và ngay sau khi gõ.
function Send-Watching([string]$title, [string]$keys) {
    $si = New-Object Diagnostics.ProcessStartInfo (Resolve-Path $exe).Path, "type-window `"$title`" `"$keys`" $Gap keep"
    $si.UseShellExecute = $false; $si.CreateNoWindow = $true
    $p = [Diagnostics.Process]::Start($si); $most = 0
    while (-not $p.HasExited) { $most = [Math]::Max($most, [PN.W]::Keys()); Start-Sleep -Milliseconds 15 }
    if ($p.ExitCode) { throw "không gõ được vào $title" }
    Start-Sleep -Milliseconds 300
    $most
}
# Ô nhập cổ điển, bộ gõ không đọc được chữ qua TSF: chữa câu bằng cách hỏi thẳng ô ấy.
function Test-Rescue {
    $f = Open-Host 'host-edit' 'chua'
    foreach ($c in @('⇄hoom nay ddi hocj⇆, ddepj ', 'hôm nay đi học, đẹp '), @('guwri em cais list⇆ nhes ', 'gửi em cái list nhé '), @('xin chaof⇆⇆ banj ', 'xin chào bạn '), @('⇄xin chaof⇆⇆ banj⇆', 'xin chào bạn')) {
        $keys = Send-Watching 'PhimMocEditchua' "⌦$($c[0])"
        Check "chữa câu `"$($c[0])`"" (Read-Box $f $c[1]) $c[1]
        Check 'phím gỗ cạnh con trỏ' $keys 1
    }
}
# Gõ xoay vòng ở bốn cửa sổ, một cửa sổ bị tắt ngang lúc từ còn gõ dở: các cửa sổ khác vẫn gõ đúng.
function Test-Many {
    $names = 'xoan', 'lim', 'gu', 'trac'; $files = @{}
    foreach ($n in $names) { $files[$n] = Open-Host 'host-edit' $n }
    $dies = $script:running[-2]
    $type = { param($n, $keys) & $exe type-window "PhimMocEdit$n" $keys $Gap keep | Out-Null; if ($LASTEXITCODE) { throw "không gõ được vào $n" } }
    foreach ($keys in 'Vieejt Nam ', 'dduwowngf ') { foreach ($n in $names) { & $type $n $keys } }
    & $type 'gu' 'nguwow'; Stop-Process -Id $dies.Id -Force; $dies.WaitForExit()
    foreach ($keys in 'quar ', 'nghieengx ') { foreach ($n in $names -ne 'gu') { & $type $n $keys } }
    Start-Sleep -Milliseconds 500
    foreach ($n in $names -ne 'gu') { $want = 'Việt Nam đường quả nghiễng '; Check "bốn cửa sổ, một bị tắt lúc đang gõ: $n" (Read-Box $files[$n] $want) $want }
}
# Bài này đổi V/E bằng Ctrl+Shift, kể cả khi người dùng đã chọn phím khác; xong thì trả lại.
$config = 'HKCU:\Software\PhimMoc\Config'
if (-not (Test-Path $config)) { New-Item $config -Force | Out-Null }
$oldToggle = (Get-ItemProperty $config -ErrorAction SilentlyContinue).ToggleKey
Set-ItemProperty $config -Name ToggleKey -Value 0 -Type DWord
if (-not $DaCai) { & "$PSScriptRoot\dll-thu.ps1" }
try {
    [void](Open-Host 'host-edit' 'ngonngu')
    $saved = & $exe language PhimMocEditngonngu 042a
    if ($LASTEXITCODE -ne 0) { throw 'không chuyển được bàn phím sang VIE (cửa sổ khác giành tiền cảnh?)' }
    foreach ($kind in $Kinds) {
        Write-Host "==> $kind"
        if ($kind -eq 'lenh') { Test-Console; continue }
        if ($kind -eq 'doi-cu') { Test-Ansi; continue }
        if ($kind -eq 'bam-chuot') { Test-Click; continue }
        if ($kind -eq 'chua-cau') { Test-Rescue; continue }
        if ($kind -eq 'nhieu') { Test-Many; continue }
        $f = Open-Host 'host-keys' $kind
        switch ($kind) {
            'game' {
                foreach ($k in 'wasd', 'ddaa', 'ssff', 'f', 'uw') { Send $kind "⌂$k"; Check "phím $k" ((Read-Log $f) -replace '\[ghép\] ', '') (Plain $k); Check "không hiện ô chữ ở góc màn hình" (Get-Boxes) '' }
                # Mỗi lần hỏi là một thông điệp ghép chữ giả gửi cho cửa sổ: chơi liên tục thì không được hỏi mãi.
                Send $kind '⌂wasdwasdwa'; $asked = [regex]::Matches((Read-Log $f), '\[ghép\]').Count
                Check "chạy nhảy nửa giây: hỏi cửa sổ không quá một lần ($asked)" ($asked -le 1) $true
                Check 'đổi V/E trong game: không hiện phím gỗ' (Send-Watching "PhimMocKeys-$kind" '⇄w⇄w') 0
                Send $kind '⌂⇓'; Check 'giữ lì phím w' ((Read-Log $f) -replace '\[ghép\] ', '') ((@("+57 'w'") * 20 + '-57') -join ' ')
            }
            'tro-chuyen' {
                # Vừa chơi xong thì mở khung trò chuyện và gõ ngay; đóng lại thì phím là của game, cũng ngay.
                Send $kind '⌂wasd⏎Vieejt Nam '; Check 'game mở khung trò chuyện' (Chars (Read-Log $f)) 'wasd\rViệt Nam '
                Send $kind '⏎⌂ddaa'; Check 'đóng khung trò chuyện' ((Read-Log $f) -replace '\[ghép\] ', '') (Plain 'ddaa')
            }
            'menu' {
                foreach ($m in @('s', 2), @('d', 1), @('a', 3), @('o', 4)) { Send $kind '⌂'; Send $kind $m[0]; Check "menu, phím $($m[0])" ([regex]::Match((Read-Log $f), '#\d+').Value) "#$($m[1])"; Send $kind '⎋' }
            }
            default {
                foreach ($k in @('Vieejt Nam ', 'Việt Nam '), @('dduwowngf ', 'đường ')) { Send $kind "⌂$($k[0])"; Check "gõ $($k[0])" (Chars (Read-Log $f)) $k[1] }
            }
        }
    }
} finally {
    if ($saved -and $saved -ne '042a') { & $exe language PhimMocEditngonngu $saved | Out-Null }
    $running | ForEach-Object { Stop-Process -Id $_.Id -Force -ErrorAction SilentlyContinue }
    if (-not $DaCai) { & "$PSScriptRoot\dll-thu.ps1" -Off }
    if ($null -ne $oldToggle) { Set-ItemProperty $config -Name ToggleKey -Value $oldToggle -Type DWord } else { Remove-ItemProperty $config -Name ToggleKey }
    Start-Sleep -Milliseconds 300; Remove-Item $tmp -Recurse -ErrorAction SilentlyContinue
}
$crashes = & "$PSScriptRoot\sap.ps1" -Since $started
if ($crashes) { $script:failed += $crashes }
Write-Host "`n$script:passed ca đúng, $script:failed ca sai"
if ($script:failed) { exit 1 }
