# Chạy TRÊN MÁY DÙNG MỘT LẦN của GitHub Actions (build.yml): cài, nâng cấp từ bộ cài .exe, nâng cấp từ bộ cài MSI cũ,
# hỏng giữa chừng, gỡ. Không chạy trên máy thật.
# C:\phimmoc-in cần có: phimmoc.msi; phimmoc-cu.msi (số phiên bản thấp hơn); phimmoc-hong.msi (bước đăng ký luôn hỏng);
# phimmoc-cu.exe (bản .exe đang phát hành); e2e-*.exe; sandbox-inside.ps1 (dùng chung các hàm trong đó).
$ErrorActionPreference = 'Continue'
[Console]::OutputEncoding = [Text.Encoding]::UTF8
if ($env:GITHUB_ACTIONS -ne 'true' -or $env:RUNNER_ENVIRONMENT -ne 'github-hosted') { Write-Host 'Chỉ chạy trên máy của GitHub Actions.'; exit 2 }
$in = 'C:\phimmoc-in'; $out = 'C:\phimmoc-out'
# Lấy các khai báo và hàm của sandbox-inside.ps1, không chạy phần bài thử của nó.
$tree = [Management.Automation.Language.Parser]::ParseFile("$in\sandbox-inside.ps1", [ref]$null, [ref]$null)
foreach ($s in $tree.EndBlock.Statements) {
    if ($s -is [Management.Automation.Language.TryStatementAst]) { break }
    if ($s -isnot [Management.Automation.Language.IfStatementAst]) { . ([scriptblock]::Create($s.Extent.Text)) }
}
$failed = 0
$uninstall = 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall'
function Entries { @(Get-ChildItem $uninstall | Get-ItemProperty | Where-Object DisplayName -eq 'Phím Mộc') }
function Macro([string]$name) { (Get-ItemProperty 'HKCU:\Software\PhimMoc\Macros' -ErrorAction SilentlyContinue).$name }
# Việc cài hỏng lúc ứng dụng đang giữ DLL: Windows cất bản đang bị giữ thành TBD....tmp ngay trong thư mục, hẹn xoá khi khởi
# động lại. Chỉ bỏ qua đúng những file đã hẹn.
function Hashes {
    $waiting = Pending
    @(Get-ChildItem $dir -Recurse -File -ErrorAction SilentlyContinue | Where-Object {
            $f = $_.FullName
            $_.Name -notmatch '\.old-' -and -not ($_.Name -match '^TBD\w+\.tmp$' -and @($waiting | Where-Object { $_.EndsWith($f) }))
        } | ForEach-Object { "$($_.FullName) $((Get-FileHash $_.FullName).Hash)" })
}
# Chữ trong các cửa sổ của Windows Installer và của phimmoc-settings.exe.
function Texts {
    Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes
    $every = [Windows.Automation.Condition]::TrueCondition
    foreach ($w in [Windows.Automation.AutomationElement]::RootElement.FindAll('Children', $every)) {
        if ((Get-Process -Id $w.Current.ProcessId -ErrorAction SilentlyContinue).ProcessName -notin 'msiexec', 'phimmoc-settings') { continue }
        "[$($w.Current.Name)] $(@($w.FindAll('Descendants', $every) | ForEach-Object { $_.Current.Name } | Where-Object { $_ } | Select-Object -Unique) -join ' | ')"
    }
}
# Chạy msiexec, trả mã thoát. 3010 cũng là xong: DLL cũ còn bị ứng dụng giữ, Windows xoá nó khi khởi động lại. Đứng quá lâu là nó đang hỏi điều gì: chụp lại rồi coi là hỏng.
function Msi([string]$arguments, [string]$name, [scriptblock]$meanwhile) {
    $log = "$out\$name.log"
    $p = Start-Process msiexec.exe "$arguments /l*v `"$log`"" -PassThru; [void]$p.Handle
    if ($meanwhile) { & $meanwhile $p }
    if (-not $p.WaitForExit(150000)) {
        Shot "dung-$name"; Log "      msiexec còn hỏi: $((Texts) -join ' // ')"
        $p | Stop-Process -Force; Start-Sleep 15
        $code = -1
    } else { $code = $p.ExitCode }
    if ($code -notin 0, 3010) { Select-String -Path $log -Pattern 'Return value 3|returned actual error|DEBUG: Error|^Error|Info 1603|RESTART MANAGER' | Select-Object -First 12 | ForEach-Object { Log "      nhật ký: $($_.Line.Trim())" } }
    if ($code -eq 3010) { Log '      (mã 3010)'; $code = 0 }
    $code
}
# Hỏng đúng ở bước đăng ký, không phải vì lẽ khác.
function Broke([string]$name) { [bool](Select-String -Path "$out\$name.log" -Pattern 'CustomAction Add returned actual error') }
# Trang TaskDialog của phimmoc-settings.exe: đợi nó hiện, bấm nút $id.
function Answer([string]$head, [int]$id, [string]$shot, [switch]$tick) {
    for ($i = 0; $i -lt 240; $i++) {
        Start-Sleep -Milliseconds 500
        foreach ($p in @(Get-Process phimmoc-settings -ErrorAction SilentlyContinue | Where-Object { $_.MainWindowHandle -ne [IntPtr]::Zero })) {
            if ($p.MainWindowTitle -ne 'Cài đặt bộ gõ Phím Mộc') { continue }
            $script:front = Front $p.MainWindowHandle
            $ok = Press $p $head $id -shot $shot -tick:$tick
            if (-not $ok) { Log "      bấm không được: $((Texts) -join ' // ')"; if (-not $p.HasExited) { Stop-Process -Id $p.Id -Force } }
            return $ok
        }
    }
    Log "      không thấy trang: $((Texts) -join ' // ')"; Shot "khong-thay-$shot"; $false
}
function Clean-Machine([string]$when) {
    $left = @(Hashes); Check "${when}: hết file" (-not $left) ($left -join ', ')
    Check "${when}: thư mục cũng hết, hay chỉ còn file chờ khởi động lại" (-not (Test-Path $dir) -or (Pending).Count -gt 0) "$(Test-Path $dir), hẹn $((Pending).Count) | $(@(Get-ChildItem $dir -Recurse -Force -ErrorAction SilentlyContinue | ForEach-Object FullName) -join ', ')"
    $left = @(Registered | Where-Object { $_ }); Check "${when}: không sót đăng ký nào" (-not $left) ($left -join ' | ')
    Check "${when}: hết mục gỡ cài đặt, menu Start" (@(Entries).Count -eq 0 -and (StartMenu) -eq 0)
    Check "${when}: bàn phím, phím nóng như trước khi cài" ((Langs) -eq $langs0 -and (Hotkey) -eq $hot0 -and (Base) -eq $base0) "$(Langs) | '$(Hotkey)' | '$(Base)'"
}
function Installed-Well([string]$when, [string]$version) {
    $e = @(Entries); Check "${when}: một mục gỡ cài đặt, đúng số bản" ($e.Count -eq 1 -and $e[0].DisplayVersion -eq $version -and $e[0].WindowsInstaller -eq 1) "$($e.Count) $($e.DisplayVersion)"
    Check "${when}: hai mục trong menu Start" ((StartMenu) -eq 2)
    Check "${when}: có trong danh sách bàn phím, phím nóng đã tắt" ((Langs) -match $clsid -and (Hotkey) -eq '3') "$(Langs) | '$(Hotkey)'"
    Check "${when}: nằm trên bàn phím Mỹ, là mặc định của Tiếng Việt" ((Layouts) -match '0409042a' -and (Layouts) -notmatch '042a042a' -and (ViDefault) -eq $clsid) "$(Layouts) | $(ViDefault)"
    $diff = @(Compare-Object $script:reference (Registered) | ForEach-Object { "$($_.SideIndicator) $("$($_.InputObject)".Trim())" })
    Check "${when}: đăng ký và tác vụ giống hệt bộ cài .exe ghi" ($script:reference.Count -gt 20 -and -not $diff) ($diff -join ' | ')
    Check "${when}: ứng dụng Store đọc được DLL" ((icacls "$dir\$main\phimmoc_tsf.dll" | Out-String) -match 'APPLICATION PACKAGES')
}

try {
    if ($arm) { Close-Welcome }
    $new = "$in\phimmoc.msi"; $old = "$in\phimmoc-cu.msi"; $broken = "$in\phimmoc-hong.msi"
    $langs0 = Langs; $hot0 = Hotkey; $base0 = Base
    Log "Windows $([Environment]::OSVersion.Version) | $langs0 | phím nóng '$hot0'"
    $push = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\PushNotifications'
    if (-not (Test-Path $push)) { New-Item $push -Force | Out-Null }; Set-ItemProperty $push ToastEnabled 0 -Type DWord

    Log '== Cài mới mà bước đăng ký hỏng: phải trả lại như chưa cài'
    $code = Msi "/i `"$broken`" /qn" 'hong-moi'; Check 'báo lỗi' ($code -eq 1603 -and (Broke 'hong-moi')) "mã $code"
    Clean-Machine 'cài hỏng'

    Log '== Bộ cài .exe đang phát hành, ứng dụng đang mở, rồi bấm đúp bộ cài MSI'
    $script:setup = "$in\phimmoc-cu.exe"; Check 'cài bản .exe' ((Setup '--install') -eq 0)
    $script:reference = Registered; Log "      $($script:reference.Count) dòng đăng ký"
    $box = RealTyping 'gõ bằng bản .exe' 'cu'
    Set-ItemProperty 'HKCU:\Software\PhimMoc\Macros' ko 'không'; Set-ItemProperty 'HKCU:\Software\PhimMoc' ToggleKey 858 -Type DWord
    Set-QuickHotkey 'Ctrl+Alt+K'
    Start-Keeper
    $code = Msi "/i `"$new`"" 'tu-exe' { param($p) Start-Sleep 3; Shot 'tien-do'; Check 'trang cài xong' (Answer 'Đã cài xong Phím Mộc' 8 'cai-xong') $script:front }
    Check 'cài xong' ($code -eq 0) "mã $code"
    if ($code) { throw 'cài không xong thì các phần sau không nói lên điều gì' }
    $version = (Get-Item "$dir\phimmoc-settings.exe").VersionInfo.ProductVersion
    Installed-Well 'từ bản .exe' $version
    Check 'hết mục gỡ và chương trình của bộ cài .exe' (-not (Test-Path $un) -and -not (Test-Path "$dir\phimmoc-setup.exe"))
    Check 'còn nguyên gõ tắt và cài đặt' ((Macro ko) -eq 'không' -and (Get-ItemProperty 'HKCU:\Software\PhimMoc').ToggleKey -eq 858)
    Remove-ItemProperty 'HKCU:\Software\PhimMoc' ToggleKey
    Check 'còn phím nóng người dùng đã đổi cho Ô gõ nhanh' ((QuickLink).Hotkey -eq 'Alt+Ctrl+K') (QuickLink).Hotkey
    $h = [P.U]::FindWindowW('PhimMocEditHost', 'PhimMocEditcu')
    & "$in\e2e-x64.exe" type-window "hwnd:$h" '⌦chaof ' 20 keep | Out-Null
    $got = Read-Box "$env:TEMP\cu.txt" 'chào '; Check 'ứng dụng mở từ trước: vẫn gõ được' ($got -clike '*chào ') "-> '$got' $(Lang $h) $(Front $h)"
    $second = RealTyping 'ứng dụng mở sau: gõ được ngay' 'moi'
    $p = Pending; Check 'không hẹn xoá nhầm file chính' (-not ($p -match 'PhimMoc\\.*(phimmoc_tsf\.dll|settings\.exe)$')) ($p -join ', ')
    foreach ($b in $box, $second) { [void]$b.CloseMainWindow(); [void]$b.WaitForExit(5000) }; Start-Sleep 1
    Start-Keeper; Wait-Keeper
    foreach ($a in $archs) { Typing "e2e $a" $a 20 }
    No-Faults

    Log '== Mất một file, chạy lại đúng bộ cài ấy'
    Remove-Item "$dir\phimmoc-settings.exe"; $was = Hashes
    $code = Msi "/i `"$new`" /qn" 'sua'; Check 'chép lại file thiếu' ($code -eq 0 -and @(Hashes).Count -eq $was.Count + 1) "mã $code"
    Installed-Well 'chạy lại' $version
    Check 'chạy lại: còn phím nóng đã đổi' ((QuickLink).Hotkey -eq 'Alt+Ctrl+K') (QuickLink).Hotkey

    Log '== Bộ cài cũ hơn: phải từ chối và không đụng gì'
    $was = Hashes; $code = Msi "/i `"$old`" /qn" 'lui'; $diff = @(Compare-Object $was (Hashes))
    Check 'từ chối' ($code -eq 1603 -and -not $diff) "mã $code"
    Installed-Well 'sau khi từ chối' $version

    Log '== Gỡ như trong Settings (có hỏi), giữ lại gõ tắt, lúc ứng dụng còn giữ DLL'
    $box = RealTyping 'mở một ứng dụng' 'giu'
    $product = @(Entries)[0].PSChildName
    $code = Msi "/x $product /qb" 'go-giu' { param($p) Check 'hỏi giữ hay xoá' (Answer 'Giữ lại bảng gõ tắt' 102 'hoi-giu') $script:front }
    Check 'gỡ thoát mã 0' ($code -eq 0) "mã $code"
    Clean-Machine 'gỡ, giữ gõ tắt'
    Check 'còn gõ tắt' ((Macro ko) -eq 'không')
    [void]$box.CloseMainWindow(); [void]$box.WaitForExit(5000)

    Log '== Bộ cài MSI cũ, rồi nâng cấp với cửa sổ nhỏ nhất, ứng dụng đang mở'
    $code = Msi "/i `"$old`" /qn" 'cai-cu'; Check 'cài ngay sau khi gỡ' ($code -eq 0) "mã $code"
    $oldVersion = @(Entries)[0].DisplayVersion; Installed-Well 'bản MSI cũ' $oldVersion
    Check 'cài mới: Ô gõ nhanh có phím nóng Ctrl+Alt+G' ((QuickLink).Hotkey -eq 'Alt+Ctrl+G') (QuickLink).Hotkey
    Set-QuickHotkey ''
    $box = RealTyping 'gõ bằng bản MSI cũ' 'cu2'; $was = Hashes

    Log '-- nâng cấp mà bước đăng ký hỏng: bản cũ phải còn nguyên'
    $code = Msi "/i `"$broken`" /qn" 'hong-nang-cap'; $diff = @(Compare-Object $was (Hashes) | ForEach-Object { "$($_.SideIndicator) $($_.InputObject)" })
    Check 'báo lỗi, file cũ về chỗ' ($code -eq 1603 -and (Broke 'hong-nang-cap') -and -not $diff) "mã $code $($diff -join ', ')"
    Installed-Well 'sau khi nâng cấp hỏng' $oldVersion
    Check 'sau khi nâng cấp hỏng: phím nóng vẫn bỏ trống như người dùng để' (-not (QuickLink).Hotkey) (QuickLink).Hotkey

    Log '-- nâng cấp thật'
    $code = Msi "/i `"$new`" /qb" 'nang-cap'; Check 'không hỏi gì, mã 0' ($code -eq 0) "mã $code"
    Installed-Well 'nâng cấp' $version
    Check 'nâng cấp: phím nóng vẫn bỏ trống' (-not (QuickLink).Hotkey) (QuickLink).Hotkey
    Check 'không sót khoá tạm' (-not (Test-Path 'HKLM:\SOFTWARE\PhimMocInstalling'))
    Check 'còn gõ tắt' ((Macro ko) -eq 'không')
    $second = RealTyping 'ứng dụng mở sau khi nâng cấp' 'moi2'
    foreach ($b in $box, $second) { [void]$b.CloseMainWindow(); [void]$b.WaitForExit(5000) }; Start-Sleep 1

    Log '== Quay về bộ cài .exe rồi cài lại MSI'
    $script:setup = "$in\phimmoc-cu.exe"; Check 'cài bản .exe đè lên' ((Setup '--install') -eq 0) "$(@(Entries).Count) mục gỡ cài đặt"
    $box = RealTyping 'gõ sau khi quay về bản .exe' 'lui'; [void]$box.CloseMainWindow(); [void]$box.WaitForExit(5000); Start-Sleep 1
    $code = Msi "/i `"$new`" /qn" 'lai-msi'; Check 'cài lại MSI' ($code -eq 0) "mã $code"
    Installed-Well 'cài lại MSI' $version
    Check 'hết mục gỡ và chương trình của bộ cài .exe, còn gõ tắt' (-not (Test-Path $un) -and -not (Test-Path "$dir\phimmoc-setup.exe") -and (Macro ko) -eq 'không')

    Log '== Gỡ im lặng: xoá sạch. Gỡ im lặng với KEEPSETTINGS=1: giữ'
    $code = Msi "/x `"$new`" /qn KEEPSETTINGS=1" 'go-im-giu'; Check 'gỡ, giữ' ($code -eq 0 -and (Macro ko) -eq 'không') "mã $code"
    Clean-Machine 'gỡ im lặng, giữ'
    $builtin = 'C2CB2CF0-AF47-413E-9780-8BC3A3C16068'; $was = Get-WinUserLanguageList
    $list = Get-WinUserLanguageList; $vi = (New-WinUserLanguageList vi)[0]; $vi.InputMethodTips.Clear()
    foreach ($k in '{5FB02EC5-0A77-4684-B4FA-DEF8A2195628}', '{591AE943-56BE-48F6-8966-06B43915CC5A}') { $vi.InputMethodTips.Add("042A:{$builtin}$k") }
    $list.Add($vi); Set-WinUserLanguageList $list -Force; Start-Sleep 1; $before = Langs
    $code = Msi "/i `"$new`" /qn HIDEWINDOWSKEYBOARDS=1" 'an'; Check 'cài, ẩn Telex và VNI của Windows' ($code -eq 0 -and (Langs) -notmatch $builtin -and (Langs) -match $clsid) "mã $code $(Langs)"
    $code = Msi "/x `"$new`" /qn" 'go-sach'; Check 'gỡ thì trả lại chúng, xoá hết cài đặt' ($code -eq 0 -and (Langs) -eq $before -and -not (Test-Path 'HKCU:\Software\PhimMoc')) "mã $code $(Langs)"
    Set-WinUserLanguageList $was -Force; Start-Sleep 1

    Log '== Phần mềm diệt virus đã xoá mất phimmoc-settings.exe rồi mới gỡ'
    $code = Msi "/i `"$new`" /qn" 'cai-mat'; Check 'cài' ($code -eq 0) "mã $code"
    Remove-Item "$dir\phimmoc-settings.exe"
    $code = Msi "/x `"$new`" /qn" 'go-mat'; Check 'vẫn gỡ được' ($code -eq 0 -and @(Entries).Count -eq 0 -and -not @(Hashes)) "mã $code"
    $left = @(Registered | Where-Object { $_ }); Log "      còn sót: $($left -join ' | ')"
    Check 'Windows không còn thấy bộ gõ' (-not (Test-Path "Registry::HKLM\SOFTWARE\Microsoft\CTF\TIP\$clsid") -and -not (Test-Path "Registry::HKLM\SOFTWARE\Classes\CLSID\$clsid"))
} catch { Log "LỖI: $_ $($_.ScriptStackTrace)"; $failed++; Shot 'loi' }
if ($failed) { Log "THẤT BẠI: $failed mục sai" } else { Log 'BỘ CÀI MSI ĐỀU ĐÚNG ✔' }
exit [int]($failed -ne 0)
