# Chạy TRÊN MÁY DÙNG MỘT LẦN của GitHub Actions: từ một bản cũ đã phát hành lên bản mới, lùi về 2.3.0, rồi lên lại. Người
# dùng phải còn nguyên gõ tắt, kiểu gõ, kiểu dấu, V/E từng ứng dụng, phím tắt; ứng dụng đang mở không được hỏng.
# C:\phimmoc-in cần có: phimmoc-setup.exe, phimmoc.msi, phimmoc-doi.exe (bản cũ), phimmoc-cu.exe (2.3.0), e2e-*.exe,
# sandbox-inside.ps1, msi-inside.ps1 (dùng chung các hàm trong đó). -Msi: nâng cấp bằng bộ cài MSI.
param([Parameter(Mandatory)][string]$Doi, [switch]$Msi)
$ErrorActionPreference = 'Continue'
[Console]::OutputEncoding = [Text.Encoding]::UTF8
if ($env:GITHUB_ACTIONS -ne 'true' -or $env:RUNNER_ENVIRONMENT -ne 'github-hosted') { Write-Host 'Chỉ chạy trên máy của GitHub Actions.'; exit 2 }
foreach ($file in 'sandbox-inside', 'msi-inside') {
    $tree = [Management.Automation.Language.Parser]::ParseFile("C:\phimmoc-in\$file.ps1", [ref]$null, [ref]$null)
    foreach ($s in $tree.EndBlock.Statements) {
        if ($s -is [Management.Automation.Language.TryStatementAst]) { break }
        if ($s -isnot [Management.Automation.Language.IfStatementAst] -and $s -isnot [Management.Automation.Language.ForEachStatementAst]) { . ([scriptblock]::Create($s.Extent.Text)) }
    }
}
$failed = 0; $root = 'HKCU:\Software\PhimMoc'
function Put([string]$key, [string]$name, $value) {
    if (-not (Test-Path "$root\$key")) { New-Item "$root\$key" -Force | Out-Null }
    Set-ItemProperty "$root\$key" $name $value -Type $(if ($value -is [int]) { 'DWord' } else { 'String' })
}
function Chosen { $c = Get-ItemProperty "$root\Config" -ErrorAction SilentlyContinue; $m = Get-ItemProperty "$root\Modes" -ErrorAction SilentlyContinue; "$($c.InputMethod) $($c.OldToneStyle) $($c.BracketVowels) $($c.QuickConsonants) $($c.ToggleKey) $($m.'notepad.exe') $($m.'zalo.exe') $(Macro vn) $(Macro hn)" }
# Mở một ô nhập mới, gõ thử bằng chính các cài đặt đã chọn: VNI, dấu kiểu cũ, gõ tắt.
function Try-Typing([string]$when, [string]$tag) {
    $file = "$env:TEMP\$tag.txt"
    $si = New-Object Diagnostics.ProcessStartInfo "$in\e2e-x64.exe", "host-edit `"$file`" $tag"
    $si.UseShellExecute = $false; $si.CreateNoWindow = $true
    $box = [Diagnostics.Process]::Start($si); Start-Sleep 2
    $h = [P.U]::FindWindowW('PhimMocEditHost', "PhimMocEdit$tag")
    & "$in\e2e-x64.exe" type-window "hwnd:$h" '⌦' 10 keep | Out-Null
    for ($i = 0; $i -lt 3 -and (Lang $h) -notlike '*042a'; $i++) { AltShift }
    Again $when $tag $h
    $box
}
function Again([string]$when, [string]$tag, $h) {
    & "$in\e2e-x64.exe" type-window "hwnd:$h" '⌦vn Vie65t hoa2 hn ' 20 keep | Out-Null
    $want = 'Việt Nam Việt hòa Hà Nội '; $got = Read-Box "$env:TEMP\$tag.txt" $want
    Check "${when}: gõ đúng theo cài đặt cũ" ($got -ceq $want) "-> '$got' $(Lang $h) $(Front $h)"
}
function Close-All($boxes) { foreach ($b in $boxes) { [void]$b.CloseMainWindow(); [void]$b.WaitForExit(5000) }; Start-Sleep 1 }
function Newer { (Get-Item "$dir\phimmoc-settings.exe" -ErrorAction SilentlyContinue).VersionInfo.ProductVersion }
# Lên bản mới bằng bộ cài đang thử. Trả mã thoát.
function Upgrade([string]$name) {
    if ($Msi) { return Msi "/i `"$in\phimmoc.msi`" /qn" $name }
    $script:setup = "$in\phimmoc-setup.exe"; Setup '--install'
}

try {
    if ($arm) { Close-Welcome }
    $langs0 = Langs; $hot0 = Hotkey; $base0 = Base
    $before = @(Registered | Where-Object { $_ })
    Log "== Cài $Doi, chọn cài đặt như một người dùng lâu năm"
    $script:setup = "$in\phimmoc-doi.exe"; $code = Setup '--install'; Check "cài $Doi" ($code -eq 0) "mã $code, bản $(Newer)"
    $was = Newer
    Put 'Config' InputMethod 2; Put 'Config' OldToneStyle 1; Put 'Config' BracketVowels 1; Put 'Config' QuickConsonants 1; Put 'Config' ToggleKey 1
    Put 'Modes' 'notepad.exe' 1; Put 'Modes' 'zalo.exe' 0; Put 'Macros' vn 'Việt Nam'; Put 'Macros' hn 'Hà Nội'
    # Các bản tới 2.1.0 từng ghi lại bàn phím đã dùng.
    Set-ItemProperty $root LastSignIn 'thử' -Type String
    $quick = Test-Path 'C:\ProgramData\Microsoft\Windows\Start Menu\Programs\Ô gõ nhanh Phím Mộc.lnk'; if ($quick) { Set-QuickHotkey 'Ctrl+Alt+K' }
    $chosen = Chosen; Log "      $chosen"
    $old = Try-Typing "$Doi" 'doicu'; $oldWindow = [P.U]::FindWindowW('PhimMocEditHost', 'PhimMocEditdoicu')

    Log '== Lên bản mới lúc ứng dụng đang giữ DLL cũ'
    $code = Upgrade 'len'; Check 'cài bản mới' ($code -eq 0) "mã $code, $was -> $(Newer)"
    Check 'số bản đã đổi' ((Newer) -ne $was -or $was -eq '2.3.0') "$(Newer)"
    Check 'còn nguyên cài đặt, gõ tắt, V/E từng ứng dụng' ((Chosen) -eq $chosen) (Chosen)
    Check 'một mục gỡ cài đặt' (@(Entries).Count -eq 1) "$(@(Entries).Count)"
    Check 'hai mục trong menu Start' ((StartMenu) -eq 2)
    Check 'phím nóng Ctrl+Shift của Windows vẫn tắt, có trong danh sách bàn phím' ((Hotkey) -eq '3' -and (Langs) -match $clsid) "$(Langs) | '$(Hotkey)'"
    if ($quick) { Check 'còn phím nóng người dùng đã đổi cho Ô gõ nhanh' ((QuickLink).Hotkey -eq 'Alt+Ctrl+K') (QuickLink).Hotkey }
    Again 'ứng dụng mở từ trước' 'doicu' $oldWindow
    $new = Try-Typing 'ứng dụng mở sau' 'doimoi'
    $p = Pending; Check 'không hẹn xoá nhầm file chính' (-not ($p -match 'PhimMoc\\.*(phimmoc_tsf\.dll|settings\.exe|setup\.exe)$')) ($p -join ', ')
    Close-All @($old, $new)
    Start-Keeper; Wait-Keeper
    Check 'dọn chỗ bản cũ từng ghi bàn phím đã dùng' (-not (Leftovers)) (Leftovers)

    Log '== Cài 2.3.0 đè lên bản mới'
    $script:setup = "$in\phimmoc-cu.exe"; $code = Setup '--install'; Check 'cài 2.3.0' ($code -eq 0) "mã $code, $(Newer)"
    Check 'còn nguyên cài đặt' ((Chosen) -eq $chosen) (Chosen)
    $box = Try-Typing 'sau khi lùi về 2.3.0' 'lui'

    Log '== Lên bản mới lần nữa'
    $code = Upgrade 'lai'; Check 'cài bản mới' ($code -eq 0) "mã $code, $(Newer)"
    Check 'còn nguyên cài đặt' ((Chosen) -eq $chosen) (Chosen)
    Check 'một mục gỡ cài đặt' (@(Entries).Count -eq 1) "$(@(Entries).Count)"
    $box2 = Try-Typing 'sau khi lên lại' 'lenlai'; Close-All @($box, $box2)
    Start-Keeper; Wait-Keeper
    # e2e đọc cài đặt ở khoá riêng của nó.
    foreach ($a in $archs) { Typing "e2e $a" $a 20 }
    No-Faults

    Log '== Gỡ'
    if ($Msi) { $code = Msi "/x `"$in\phimmoc.msi`" /qn" 'go' } else { $script:setup = "$dir\phimmoc-setup.exe"; $code = Setup '--uninstall' }
    Check 'gỡ thoát mã 0' ($code -eq 0) "mã $code"
    $left = @(Registered | Where-Object { $_ }); Check 'không sót đăng ký, tác vụ' ($left.Count -le $before.Count) ($left -join ' | ')
    Check 'không sót cài đặt' (-not (Test-Path $root)) (@(Get-ChildItem $root -ErrorAction SilentlyContinue | ForEach-Object PSChildName) -join ', ')
    Check 'bàn phím, phím nóng như trước khi cài' ((Langs) -eq $langs0 -and (Hotkey) -eq $hot0 -and (Base) -eq $base0) "$(Langs) | '$(Hotkey)' | '$(Base)' (trước: $langs0 | '$hot0' | '$base0')"
    Check 'hết mục gỡ, menu Start' (@(Entries).Count -eq 0 -and (StartMenu) -eq 0)
} catch { Log "LỖI: $_ $($_.ScriptStackTrace)"; $failed++; Shot 'loi' }
if ($failed) { Log "THẤT BẠI: $failed mục sai" } else { Log "TỪ $Doi LÊN BẢN MỚI ĐỀU ĐÚNG ✔" }
exit [int]($failed -ne 0)
