# Kiểm thử gõ thật vào ứng dụng thật (Notepad mới, Edge, Chrome, Word, Notepad++, Windows
# Terminal, File Explorer). Notepad++ không biết TSF: đại diện cho phần mềm cũ nhận chữ qua IMM32.
#
# Bộ kiểm thử bấm phím thật (SendInput) vào cửa sổ ứng dụng do chính script mở, rồi đọc
# chữ trong ô soạn thảo bằng UI Automation để so với chữ mong đợi. Phím chỉ được gửi khi
# đúng cửa sổ đó ở tiền cảnh. Notepad chỉ được thử khi không có Notepad nào đang mở
# (Notepad dùng chung một tiến trình cho mọi cửa sổ). Edge và Chrome chạy bằng hồ sơ tạm
# riêng. Word được mở qua COM thành tiến trình riêng, chỉ khi không có Word nào đang mở,
# và đóng không lưu; tự sửa chữ của Word (viết hoa đầu câu) không bị tính là sai.
#
# Các ca thử viết theo Telex: trong lúc chạy, kiểu gõ đã lưu (HKCU\Software\PhimMoc\Config) được
# tạm đặt về Telex rồi trả lại như cũ. Kiểu dấu và chế độ V/E nhớ theo ứng dụng cũng vậy.
#
# Chạy từ cửa sổ PowerShell thường: bên trong ứng dụng đóng gói (MSIX), registry là bản sao
# riêng còn Word (mở qua COM) dùng registry thật, nên các cài đặt tạm ở trên không khớp nhau.
# Phím nóng Ctrl+Shift của Windows phải đang tắt (scripts\tat-phim-nong-windows.ps1).
#
# Cần DLL mới đã nằm trong dist\ (chạy scripts\e2e.ps1 trước).
# Cách chạy: .\scripts\real-apps.ps1
# -Ca 60:7: thay các ca viết sẵn bằng 60 dãy phím ngẫu nhiên, hạt giống 7 (`phimmoc-e2e sinh-ca`). -Kieu vni, don-gian: kiểu
# gõ của các dãy ấy. -DaCai: thử bản đã cài thay cho dist\.
param(
    # Khoảng cách giữa hai lần bấm/nhả phím (ms); nhỏ = gõ nhanh.
    [string[]]$Gaps = @('80', '15', '5'),
    # Ứng dụng cần thử.
    [string[]]$Apps = @('Notepad', 'Edge', 'Chrome', 'Word', 'Notepad++', 'Terminal', 'Explorer'),
    [string]$Ca = '', [string]$Kieu = 'telex', [switch]$DaCai,
    # Chỉ chạy các ca có phím gõ khớp biểu thức này (bỏ qua ca click), để thử nhanh.
    [string]$Only = ''
)
$ErrorActionPreference = 'Stop'
# Gọi bằng powershell -File thì 'Word,Edge' tới đây là một chuỗi: tự tách. Tên lạ là lỗi, không
# được âm thầm bỏ qua rồi báo đều đúng.
$Apps = @($Apps -split ',' | ForEach-Object { $_.Trim() } | Where-Object { $_ })
# '15,40' ép thẳng sang số thành 1540 (dấu phẩy bị coi là dấu phân nhóm) và bài thử đứng im.
$Gaps = @($Gaps -split ',' | ForEach-Object { $_.Trim() } | Where-Object { $_ })
if (-not $Gaps -or $Gaps -notmatch '^\d{1,3}$') { Write-Host "Khoảng cách phím không hợp lệ: $($Gaps -join ', ') (0 tới 999 ms)."; exit 2 }
[int[]]$Gaps = $Gaps
$known = 'Notepad', 'Edge', 'Chrome', 'Word', 'Notepad++', 'Terminal', 'Explorer', 'Brave', 'Electron', 'Code', 'WordPad'
$unknown = @($Apps | Where-Object { $_ -notin $known })
if ($unknown -or -not $Apps) { Write-Host "Không biết ứng dụng: $($unknown -join ', '). Chọn trong: $($known -join ', ')."; exit 2 }
[Console]::OutputEncoding = [Text.Encoding]::UTF8
Set-Location (Split-Path $PSScriptRoot -Parent)
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes

# Màn hình tắt thì Windows ngừng vẽ: trình duyệt cập nhật chữ rất trễ và click bị treo, kết quả
# sai hết. Word và Terminal đọc chữ không qua màn hình nên vẫn thử được.
Add-Type -Namespace PM -Name Box -MemberDefinition '[DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr SendMessageW(IntPtr h, uint m, IntPtr w, System.Text.StringBuilder l);'
Add-Type -Namespace PM -Name Screen -MemberDefinition '[DllImport("kernel32.dll")] public static extern uint SetThreadExecutionState(uint f); [DllImport("dwmapi.dll")] public static extern int DwmFlush(); [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow(); [DllImport("kernel32.dll")] public static extern int GetPackageFullName(IntPtr h, ref uint len, IntPtr name); [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindowEx(IntPtr p, IntPtr after, string cls, IntPtr title); [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr SendMessage(IntPtr h, uint m, IntPtr w, System.Text.StringBuilder l);'
[void][PM.Screen]::SetThreadExecutionState([uint32]2147483651)
$frame = [Diagnostics.Stopwatch]::StartNew(); [void][PM.Screen]::DwmFlush()
$screenOff = $frame.ElapsedMilliseconds -gt 500
if ($screenOff -and $Apps -match 'Notepad|Edge|Chrome|Explorer') { Write-Host "Windows không vẽ được màn hình ($($frame.ElapsedMilliseconds) ms một khung hình): màn hình tắt, hoặc bộ vẽ đang kẹt. Thử lại sau (hoặc chỉ thử -Apps Word,Terminal)."; exit 2 }

$exe = 'target\x86_64-pc-windows-msvc\release\phimmoc-e2e.exe'
$cases = @(
    @('Vieejt Nam', 'Việt Nam'),
    # Gõ tắt (script tạm thêm mục "zqvn" vào bảng gõ tắt thật rồi xoá).
    @('Zqvn, ZQVN zqvn.zqvn ', 'Việt Nam, VIỆT NAM Việt Nam.zqvn '),
    @('tieesng Vieejt', 'tiếng Việt'),
    @('dduwowngf', 'đường'),
    @('Tooi ddi hocj', 'Tôi đi học'),
    @('VIEEJT NAM', 'VIỆT NAM'),
    @('xin chaof, banj!', 'xin chào, bạn!'),
    @('Vieejt⌫c', 'Việc'),
    # Xoá lùi bỏ chữ cuối nhìn thấy; quay lại từ vừa gõ thì dấu vẫn đặt được.
    @('tieengs⌫⌫m', 'tiếm'),
    @('Vieet ⌫j Nam', 'Việt Nam'),
    @('chaof Vieetj,⌫⌫n nhes', 'chào Viện nhé'),
    @('chaof ⇄hello⇄ banj', 'chào hello bạn'),
    @('nguowif ⇄Vieejt⇄ Nam', 'người Vieejt Nam'),
    # ⇆ là Ctrl+Shift hai lần liền: chữa câu gõ sai chế độ rồi gõ tiếp luôn. Từ đã nhớ chỉ thành tiếng Anh khi gõ xong từ.
    @('⇄hoom nay toi ddi hocj⇆, ddepj', 'hôm nay toi đi học, đẹp'),
    @('guwri em cais list⇆ nhes, cais list naof', 'gửi em cái list nhé, cái list nào'),
    @('xin chaof⇆⇆ banj', 'xin chào bạn'),
    # Lỗi người dùng các bộ gõ khác hay báo: Quỳnh, lưu gõ w cuối, thuở, đẹppp, từ tiếng Anh.
    @('Quynhf cuuws thuowr dduwocj', 'Quỳnh cứu thuở được'),
    @('yes, user ddejppp', 'yes, user đẹppp'),
    # Cả câu tiếng Anh mà quên đổi sang E; rồi câu Việt ngay sau nó.
    @('the list is on the last page of this book.', 'the list is on the last page of this book.'),
    # Gõ xong từ sau mới biết từ đầu câu là tiếng Anh: quay lại sửa. "Thí sinh" thì không.
    @('This option is new. If you see it.', 'This option is new. If you see it.'),
    @('This sinh ddoox.', 'Thí sinh đỗ.'),
    # Tên tỉnh không phải chữ viết sai; từ mượn viết liền; chữ viết tắt số nhiều, chữ viết tắt có đ.
    @('thanhf phoos Hwng Yeen tirnh Hwng Yeen ', 'thành phố Hưng Yên tỉnh Hưng Yên '),
    @('aloo baloo patee ', 'alô balô patê '),
    @('cacs CEOs, VIPs ', 'các CEOs, VIPs '),
    @('DDKKD GDDDT HDDBA HDDD ', 'ĐKKD GDĐT HĐBA HDD '),
    # Chữ số rồi lỡ tay gõ dấu cách, xoá đi: "w" vẫn là đơn vị watt.
    @('den 60 ⌫w nhes', 'den 60w nhé'),
    # Tên, chữ viết tắt, đuôi file trùng phím với chữ Việt; cụm văn phòng từng bị sửa nhầm; từ mượn trong sách.
    @('mowr Google Docs, kinhs AR, phims Esc ', 'mở Google Docs, kính AR, phím Esc '),
    @('VAR tuwf choois ', 'VAR từ chối '),
    @('caapj nhaatj bangr gias, cho phesp tawts phims ', 'cập nhật bảng giá, cho phép tắt phím '),
    @('hinhf.gif, toopoo, Peeru ', 'hình.gif, tôpô, Pêru '),
    # Chữ viết sai thật thì vẫn sửa.
    @('nhaf yeen tirnh ', 'nhà yên tĩnh '),
    @('thank you for your email, been em last nuwax goij', 'thank you for your email, bên em lát nữa gọi'),
    # Phím di chuyển giữa lúc gõ dở: chốt từ rồi mới di chuyển (Ⓐ = Ctrl+A, ⏎ = Enter).
    @('Vieej←s', 'Visệ'),
    @('Vieejt←←a', 'Viaệt'),
    @('banj→s', 'bạns'),
    @('xin chaofⒶTooi', 'Tôi'),
    @("Vieejt⏎Nam", "Việt`nNam"),
    # Ctrl+Shift+← bôi đen một từ (⇦): không được lỡ đổi sang tiếng Anh.
    @('xin chaof⇦Vieejt', 'xin Việt'),
    # Ký tự do phần mềm khác bơm vào (Ⓤ): giữ nguyên, không bị coi là phím gõ.
    @('aⓊs Ⓤš Vieejt', 'as š Việt'),
    @('chaof Ⓤš Vieejt', 'chào š Việt')
)
# Click giữa lúc gõ dở: (gõ trước, vị trí ký tự để click vào mép trái, gõ sau, mong đợi).
$clicks = @(
    @('Vieej', 0, 'as', 'áViệ'),
    @('xin chaof banj', 4, 'aa', 'xin âchào bạn')
)

if ($Ca) {
    $count, $seed = $Ca -split ':'
    $cases = @(& $exe sinh-ca $count $seed $Kieu | Where-Object { $_ -match "`t" } | ForEach-Object { $p = $_ -split "`t"; , @($p[0], ($p[1] -replace '⏎', "`n").TrimEnd("`n")) })
    if (-not $cases) { Write-Host "Không sinh được dãy phím nào ($Ca)."; exit 2 }
    Write-Host "$($cases.Count) dãy phím ngẫu nhiên, hạt giống $seed, kiểu $Kieu"
}
if ($Only) {
    $cases = @($cases | Where-Object { $_[0] -match $Only })
    $clicks = @()
}

# Đọc chữ trong ô soạn thảo của cửa sổ `$hwnd`: Notepad (RichEditD2DPT) hoặc ô textarea
# có nhãn "phimmoc-input" của trang thử trên Edge.
function Read-EditText([IntPtr]$hwnd) {
    if ($script:word) { return $script:wordDoc.Content.Text }
    if ($script:textFile) { for ($i = 0; $i -lt 50; $i++) { try { return [IO.File]::ReadAllText($script:textFile) } catch { Start-Sleep -Milliseconds 20 } }; return $null }
    $plainBox = if ($script:scintilla) { $script:scintilla } else { $script:box }
    if ($plainBox) {
        $sb = New-Object Text.StringBuilder 4096
        [void][PM.Screen]::SendMessage($plainBox, 0xD, [IntPtr]4096, $sb)
        return $sb.ToString()
    }
    $win = [Windows.Automation.AutomationElement]::FromHandle($hwnd)
    $cls = New-Object Windows.Automation.PropertyCondition ([Windows.Automation.AutomationElement]::ClassNameProperty), 'RichEditD2DPT'
    $lbl = New-Object Windows.Automation.PropertyCondition ([Windows.Automation.AutomationElement]::NameProperty), 'phimmoc-input'
    $el = $win.FindFirst([Windows.Automation.TreeScope]::Descendants, (New-Object Windows.Automation.OrCondition $cls, $lbl))
    if (-not $el) { return $null }
    $p = $null
    if ($el.TryGetCurrentPattern([Windows.Automation.ValuePattern]::Pattern, [ref]$p)) { return $p.Current.Value }
    if ($el.TryGetCurrentPattern([Windows.Automation.TextPattern]::Pattern, [ref]$p)) { return $p.DocumentRange.GetText(-1) }
    return $null
}

# Toạ độ màn hình ở mép trái ký tự thứ $index của ô soạn thảo (UI Automation).
function Get-CharPoint([IntPtr]$hwnd, [int]$index) {
    if ($script:word) {
        $r = $script:wordDoc.Range($index, $index + 1)
        $l = 0; $t = 0; $w = 0; $h = 0
        $script:wordApp.ActiveWindow.GetPoint([ref]$l, [ref]$t, [ref]$w, [ref]$h, $r)
        return @([int]($l + 1), [int]($t + $h / 2))
    }
    $win = [Windows.Automation.AutomationElement]::FromHandle($hwnd)
    $cls = New-Object Windows.Automation.PropertyCondition ([Windows.Automation.AutomationElement]::ClassNameProperty), 'RichEditD2DPT'
    $lbl = New-Object Windows.Automation.PropertyCondition ([Windows.Automation.AutomationElement]::NameProperty), 'phimmoc-input'
    $el = $win.FindFirst([Windows.Automation.TreeScope]::Descendants, (New-Object Windows.Automation.OrCondition $cls, $lbl))
    $p = $null
    if (-not $el -or -not $el.TryGetCurrentPattern([Windows.Automation.TextPattern]::Pattern, [ref]$p)) { return $null }
    $ep = [Windows.Automation.Text.TextPatternRangeEndpoint]
    $r = $p.DocumentRange.Clone()
    $r.MoveEndpointByRange($ep::End, $r, $ep::Start)
    [void]$r.MoveEndpointByUnit($ep::End, [Windows.Automation.Text.TextUnit]::Character, $index + 1)
    [void]$r.MoveEndpointByUnit($ep::Start, [Windows.Automation.Text.TextUnit]::Character, $index)
    $rects = $r.GetBoundingRectangles()
    if ($rects.Count -eq 0) { return $null }
    return @([int]($rects[0].Left + 1), [int]($rects[0].Top + $rects[0].Height / 2))
}

# Word tự viết hoa chữ đầu câu: chấp nhận bản viết hoa chữ cái đầu.
function Get-WordCaps([string]$s) {
    if (-not $s) { return $s }
    return $s.Substring(0, 1).ToUpper() + $s.Substring(1)
}

function Get-Normalized([string]$s) {
    if ($null -eq $s) { return $null }
    return ($s -replace "`r`n|`r", "`n").TrimEnd("`n") -replace [char]0xA0, ' '
}

$script:failed = 0; $started = Get-Date
function Test-App([string]$name, [IntPtr]$hwnd) {
    $title = "hwnd:$hwnd"
    # Chromium chỉ dựng cây UI Automation khi được hỏi lần đầu: chờ thấy ô soạn thảo.
    for ($i = 0; $i -lt 25 -and $null -eq (Read-EditText $hwnd); $i++) { Start-Sleep -Milliseconds 200 }
    # Chromium tự chèn ký tự bơm lúc đang gõ dở, không đưa tới bộ gõ (đã ghi vết): bỏ ca đó.
    $mine = @($cases | Where-Object { $name -notin 'Edge', 'Chrome', 'Brave', 'Electron', 'Code' -or $_[0] -notmatch '\SⓊ' })
    # Ca sinh ngẫu nhiên: ô nào cũng phải ra như nhau.
    if ($Ca) { $random = $mine }
    # Ô nhận chữ qua IMM32 không cho đọc chữ đứng trước: không mở lại hay sửa lại từ đã chốt được.
    if ($script:scintilla) { $mine = @($mine | Where-Object { $_[0] -notmatch ' ⌫' -and $_[0] -notmatch 'Ⓤ' -and $_[0] -notmatch '^This option|^nhaf yeen|^VAR' }) }
    if ($Ca) { $mine = $random }
    foreach ($want in $Gaps) {
    foreach ($c in $mine) {
        # Notepad mới tự rớt chữ gõ thẳng khi phím cách nhau 5 ms, cả với bàn phím tiếng Anh (đo 11/40 lượt).
        $gap = if ($name -eq 'Notepad' -and $c[0].StartsWith('⇄')) { [Math]::Max(40, $want) } else { $want }
        # Notepad++ hiện từ đang gõ trong ô riêng, chỉ đưa vào văn bản khi chốt: bấm → để chốt.
        $end = if ($script:scintilla -or $script:textFile) { '→' } else { '' }
        & $exe type-window $title ("⌦" + $c[0] + $end) $gap keep
        if ($LASTEXITCODE -ne 0) { Write-Host "  [$name] dừng: không gõ được"; $script:failed++; return }
        # Notepad có lúc khựng 300 ms rồi mới nhận nốt mấy phím cuối: chờ tới 1 giây mới kết luận.
        for ($try = 0; $try -lt 4; $try++) {
            Start-Sleep -Milliseconds 300
            $got = Get-Normalized (Read-EditText $hwnd)
            if ($got -ceq $c[1] -or ($script:word -and (Get-WordCaps $c[1]) -ceq $got)) { break }
        }
        # Có ứng dụng vẫn đang nhận nốt các phím cuối: chữ còn đổi thì đợi tiếp.
        for ($try = 0; $try -lt 12 -and $got -cne $c[1]; $try++) { $old = $got; Start-Sleep -Milliseconds 400; $got = Get-Normalized (Read-EditText $hwnd); if ($got -ceq $old -and $try -gt 1) { break } }
        if ($got -ceq $c[1] -or ($script:word -and (Get-WordCaps $c[1]) -ceq $got)) {
            Write-Host "  [$name $gap ms] đúng: $($c[0]) -> $got"
        } else {
            Write-Host "  [$name $gap ms] SAI : $($c[0]) -> '$got' (mong '$($c[1])')"
            $script:failed++
        }
    }
    }
    if ($Ca) { & $exe type-window $title "⌦" | Out-Null; return }
    foreach ($c in $(if (-not $script:scintilla -and -not $script:box -and -not $script:textFile -and -not $screenOff) { $clicks })) {
        & $exe type-window $title ("⌦" + $c[0]) 40 keep | Out-Null
        Start-Sleep -Milliseconds 300
        # Trình duyệt có lúc chưa kịp trả lời vị trí chữ: hỏi lại, đừng tính là gõ sai.
        $pt = $null
        for ($try = 0; -not $pt -and $try -lt 5; $try++) { if ($try) { Start-Sleep -Milliseconds 400 }; $pt = Get-CharPoint $hwnd $c[1] }
        if (-not $pt) { Write-Host "  [$name click] không hỏi được vị trí chữ, chưa thử được: $($c[0])"; $script:failed++; continue }
        $got = $null
        if ($pt) {
            & $exe click-window $title $pt[0] $pt[1] | Out-Null
            & $exe type-window $title $c[2] 40 keep | Out-Null
            Start-Sleep -Milliseconds 300
            $got = Get-Normalized (Read-EditText $hwnd)
        }
        $what = "$($c[0]), click ký tự $($c[1]), $($c[2])"
        if ($got -ceq $c[3] -or ($script:word -and (Get-WordCaps $c[3]) -ceq $got)) { Write-Host "  [$name click] đúng: $what -> $got" }
        else { Write-Host "  [$name click] SAI : $what -> '$got' (mong '$($c[3])')"; $script:failed++ }
    }
    # Đổi kiểu gõ lúc ứng dụng ở nền: quay lại là dùng ngay (lấy tiền cảnh bằng cửa sổ của bài thử).
    if (-not $script:scintilla) {
        $s = Start-Process $exe -ArgumentList 'host-edit', "`"$env:TEMP\phimmoc-nen.txt`"" -PassThru
        for ($i = 0; $i -lt 30 -and $s.MainWindowHandle -eq 0; $i++) { Start-Sleep -Milliseconds 100; $s.Refresh() }
        foreach ($m in @(2, 'Vie65t'), @(0, 'Vieejt')) {
            & $exe type-window "hwnd:$($s.MainWindowHandle)" '⌫' 40 keep | Out-Null
            Set-ItemProperty $settings -Name InputMethod -Value $m[0] -Type DWord
            & $exe type-window $title "⌦$($m[1])" 40 keep | Out-Null
            Start-Sleep -Milliseconds 300
            $got = Get-Normalized (Read-EditText $hwnd)
            if ($got -ceq 'Việt') { Write-Host "  [$name quay lại] đúng: kiểu gõ $($m[0]), $($m[1]) -> $got" }
            else { Write-Host "  [$name quay lại] SAI : kiểu gõ $($m[0]), $($m[1]) -> '$got' (mong 'Việt')"; $script:failed++ }
        }
        # Phím tắt đổi V/E tự chọn: ␣ là Ctrl+Space, ⇄ Ctrl+Shift, ⎇ Alt+X, ⇅ Alt+Shift, ⑨ F9, ⑩ F10, ⌘ Ctrl+Alt+Z, ⎈ và ⇧ một mình Ctrl, Shift.
        # ◎ ◉ một mình Ctrl, ◍ Ctrl+Shift, đều có lăn chuột nên không được đổi (◉: chuột nằm trên cửa sổ khác).
        foreach ($m in @(1, 'ddi␣ddi␣ddi⇄ ddi', 'điddiđi đi'), @(2, 'ddi⇄ ddi', 'đi đi'), @(600, 'ddi⎇ddi⎇ddi⇄ ddi', 'điddiđi đi'), @(1536, 'ddi⇅ddi⇅ddi', 'điddiđi'), @(120, 'ddi⑨ddi⑨ddi', 'điddiđi'), @(121, 'ddi⑩ddi⑩ddi', 'điddiđi'), @(858, 'ddi⌘ddi⌘ddi', 'điddiđi'), @(256, 'ddi ◎ddi ◉ddi', 'đi đi đi'), @(0, 'ddi ◍ddi ◍ddi', 'đi đi đi'), @(256, 'ddi⎈ddi⎈ddi', 'điddiđi'), @(1024, 'ddi⇧ddi⇧Ddi LAF', 'điddiĐi LÀ'), @(0, 'ddi⇄ddi⇄ddi', 'điddiđi')) {
            & $exe type-window "hwnd:$($s.MainWindowHandle)" '⌫' 40 keep | Out-Null
            Set-ItemProperty $settings -Name ToggleKey -Value $m[0] -Type DWord
            & $exe type-window $title "⌦$($m[1])" 40 keep | Out-Null
            if ($LASTEXITCODE -ne 0) { Write-Host "  [$name phím tắt] không gõ được: $($m[1])"; $script:failed++; continue }
            for ($try = 0; $try -lt 4; $try++) {
                Start-Sleep -Milliseconds 300
                $got = Get-Normalized (Read-EditText $hwnd)
                if ($got -ceq $m[2] -or ($script:word -and (Get-WordCaps $m[2]) -ceq $got)) { break }
            }
            if ($got -ceq $m[2] -or ($script:word -and (Get-WordCaps $m[2]) -ceq $got)) { Write-Host "  [$name phím tắt] đúng: chọn $($m[0]), $($m[1]) -> $got" }
            else { Write-Host "  [$name phím tắt] SAI : chọn $($m[0]), $($m[1]) -> '$got' (mong '$($m[2])')"; $script:failed++ }
        }
        Stop-Process -Id $s.Id -Force -ErrorAction SilentlyContinue
        Remove-Item "$env:TEMP\phimmoc-nen.txt" -ErrorAction SilentlyContinue
    }
    # Để lại ô trống: Notepad không khôi phục tab trống ở lần mở sau.
    & $exe type-window $title "⌦" | Out-Null
}

# Bàn phím đang chọn dùng chung cho mọi ứng dụng, và sau khi đăng nhập là bàn phím đầu danh
# sách (thường là tiếng Anh): chuyển sang Phím Mộc trong một cửa sổ riêng, xong thì trả lại.
function Set-Language([string]$Id) {
    $p = Start-Process $exe -ArgumentList 'host-edit', "`"$env:TEMP\phimmoc-language.txt`"" -WindowStyle Hidden -PassThru
    Start-Sleep 1
    try { $was = & $exe language PhimMocEdit $Id; if ($LASTEXITCODE -eq 0) { $was } }
    finally { Stop-Process -Id $p.Id -Force -ErrorAction SilentlyContinue }
}
$listed = Get-ChildItem 'HKCU:\Control Panel\International\User Profile' | ForEach-Object Property
if (-not ($listed -like '042a:{470C6CE7-*')) { Write-Host 'Phím Mộc chưa có trong danh sách bàn phím: chạy scripts\them-ban-phim.ps1 trước.'; exit 2 }
if (-not $DaCai) { & "$PSScriptRoot\dll-thu.ps1" }
$savedLanguage = Set-Language '042a'
if (-not $savedLanguage) { & "$PSScriptRoot\dll-thu.ps1" -Off; Write-Host 'Không chuyển được sang bàn phím Phím Mộc (đã thêm vào danh sách bàn phím chưa?).'; exit 2 }

# Chế độ V/E đã nhớ của các ứng dụng thử: tạm bỏ (về tiếng Việt), xong thì trả lại.
$appsKey = 'HKCU:\Software\PhimMoc\Modes'
$testExes = 'notepad.exe', 'msedge.exe', 'chrome.exe', 'winword.exe', 'notepad++.exe', 'windowsterminal.exe', 'explorer.exe', 'brave.exe', 'electron.exe', 'code.exe', 'wordpad.exe'
$savedModes = @{}
foreach ($e in $testExes) {
    $v = (Get-ItemProperty $appsKey -Name $e -ErrorAction SilentlyContinue).$e
    if ($null -ne $v) { $savedModes[$e] = $v; Remove-ItemProperty $appsKey -Name $e }
}
$settings = 'HKCU:\Software\PhimMoc\Config'
$savedTone = (Get-ItemProperty $settings -Name OldToneStyle -ErrorAction SilentlyContinue).OldToneStyle
if ($null -ne $savedTone) { Remove-ItemProperty $settings -Name OldToneStyle }
$savedMethod = (Get-ItemProperty $settings -Name InputMethod -ErrorAction SilentlyContinue).InputMethod
# Chỉ tạo khoá khi chưa có (New-Item -Force trên khoá có sẵn sẽ xoá sạch giá trị cũ).
if (-not (Test-Path $settings)) { New-Item $settings -Force | Out-Null }
Set-ItemProperty $settings -Name InputMethod -Value (@{ telex = 0; 'don-gian' = 1; vni = 2 }[$Kieu]) -Type DWord
$savedToggle = (Get-ItemProperty $settings -Name ToggleKey -ErrorAction SilentlyContinue).ToggleKey
Set-ItemProperty $settings -Name ToggleKey -Value 0 -Type DWord

$macros = 'HKCU:\Software\PhimMoc\Macros'
if (-not (Test-Path $macros)) { New-Item $macros -Force | Out-Null }
Set-ItemProperty $macros -Name zqvn -Value 'Việt Nam' -Type String

# Notepad là ứng dụng đóng gói, registry của nó là bản sao riêng: đổi kiểu gõ bằng menu V/E
# trong Notepad vẫn phải tới được cài đặt thật, và cửa sổ cài đặt phải mở ra ở tiền cảnh.
function Test-Menu([IntPtr]$hwnd) {
    $shot = Join-Path $env:TEMP 'phimmoc-menu.bmp'
    foreach ($m in @('↓↓↓⏎', 2, 'VNI', '⌦Vie65t'), @('↓⏎', 0, 'Telex', '⌦Vieejt')) {
        & $exe tray-menu $shot "hwnd:$hwnd" $m[0] | Out-Null
        $got = $null
        for ($i = 0; $i -lt 20 -and $got -ne $m[1]; $i++) { Start-Sleep -Milliseconds 100; $got = (Get-ItemProperty $settings).InputMethod }
        & $exe type-window "hwnd:$hwnd" $m[3] 40 keep | Out-Null
        Start-Sleep -Milliseconds 300
        $text = Get-Normalized (Read-EditText $hwnd)
        if ($got -eq $m[1] -and $text -ceq 'Việt') { Write-Host "  [Notepad menu] đúng: chọn $($m[2]) -> registry thật = $got, gõ ra '$text'" }
        else { Write-Host "  [Notepad menu] SAI : chọn $($m[2]) -> registry thật = $got, gõ ra '$text' (ảnh: $shot)"; $script:failed++ }
    }
    # Ctrl+Shift trong Notepad: chế độ phải được nhớ ở registry thật.
    foreach ($m in @('⌦⇄Vieejt', 1, 'Vieejt'), @('⌦⇄Vieejt', 0, 'Việt')) {
        & $exe type-window "hwnd:$hwnd" $m[0] 40 keep | Out-Null
        $got = $null
        for ($i = 0; $i -lt 40 -and $got -ne $m[1]; $i++) { Start-Sleep -Milliseconds 100; $got = (Get-ItemProperty $appsKey -ErrorAction SilentlyContinue).'notepad.exe' }
        $text = Get-Normalized (Read-EditText $hwnd)
        if ($got -eq $m[1] -and $text -ceq $m[2]) { Write-Host "  [Notepad V/E] đúng: '$text', registry thật = $got" }
        else { Write-Host "  [Notepad V/E] SAI : '$text', registry thật = $got (mong '$($m[2])', $($m[1]))"; $script:failed++ }
    }
    if (Get-Process phimmoc-settings -ErrorAction SilentlyContinue) { Write-Host '  [Notepad menu] bỏ qua mở cài đặt: cửa sổ đang mở sẵn'; return }
    & $exe tray-menu $shot "hwnd:$hwnd" '↑↑⏎' | Out-Null
    $p = $null
    for ($i = 0; $i -lt 30 -and -not $p; $i++) { Start-Sleep -Milliseconds 100; $p = Get-Process phimmoc-settings -ErrorAction SilentlyContinue | Where-Object { $_.MainWindowHandle -and $_.MainWindowHandle -ne 0 } }
    if (-not $p) { Write-Host "  [Notepad menu] SAI : không mở được cửa sổ cài đặt (ảnh: $shot)"; $script:failed++; return }
    $front = [PM.Screen]::GetForegroundWindow() -eq $p.MainWindowHandle
    $len = [uint32]0; $packaged = [PM.Screen]::GetPackageFullName($p.Handle, [ref]$len, [IntPtr]::Zero) -ne 15700
    if ($front -and -not $packaged -and $p.MainWindowTitle -like 'Cài đặt*') { Write-Host '  [Notepad menu] đúng: cửa sổ cài đặt ở tiền cảnh, ngoài gói' }
    else { Write-Host "  [Notepad menu] SAI : tiền cảnh=$front, trong gói=$packaged"; $script:failed++ }
    # Đổi chế độ từ ngoài gói (như bấm trong cửa sổ cài đặt): Notepad dùng theo khi được focus lại.
    foreach ($m in @(1, 'Vieejt'), @(0, 'Việt')) {
        & $exe type-window "hwnd:$($p.MainWindowHandle)" '⌫' 40 keep | Out-Null
        Start-Process dist\phimmoc-settings.exe "--app notepad.exe $($m[0])" -Wait
        & $exe type-window "hwnd:$hwnd" '⌦Vieejt' 40 keep | Out-Null
        Start-Sleep -Milliseconds 300
        $text = Get-Normalized (Read-EditText $hwnd)
        if ($text -ceq $m[1]) { Write-Host "  [Notepad V/E] đúng: đổi từ ngoài thành $($m[0]) -> '$text'" }
        else { Write-Host "  [Notepad V/E] SAI : đổi từ ngoài thành $($m[0]) -> '$text' (mong '$($m[1])')"; $script:failed++ }
    }
    [void]$p.CloseMainWindow(); [void]$p.WaitForExit(3000)
    # Cuối menu lần lượt là: chuyển mã, cài đặt, giới thiệu.
    foreach ($m in @('↑↑↑⏎', 'Chuyển mã'), @('↑⏎', 'Giới thiệu')) {
        & $exe tray-menu $shot "hwnd:$hwnd" $m[0] | Out-Null
        $p = $null
        for ($i = 0; $i -lt 30 -and -not $p; $i++) { Start-Sleep -Milliseconds 100; $p = Get-Process phimmoc-settings -ErrorAction SilentlyContinue | Where-Object { $_.MainWindowHandle -and $_.MainWindowHandle -ne 0 } }
        if ($p -and $p.MainWindowTitle -like "$($m[1])*" -and [PM.Screen]::GetForegroundWindow() -eq $p.MainWindowHandle) { Write-Host "  [Notepad menu] đúng: cửa sổ $($m[1]) ở tiền cảnh" }
        else { Write-Host "  [Notepad menu] SAI : cửa sổ $($m[1]) -> '$($p.MainWindowTitle)' (ảnh: $shot)"; $script:failed++ }
        if ($p) { [void]$p.CloseMainWindow(); [void]$p.WaitForExit(3000) }
    }
}

try {
# Notepad
if ($Apps -notcontains 'Notepad') {
} elseif (@(Get-Process notepad -ErrorAction SilentlyContinue).Count -gt 0) {
    Write-Host '==> Bỏ qua Notepad: đang có Notepad mở'
} else {
    Write-Host '==> Notepad'
    Start-Process notepad.exe
    Start-Sleep 4
    # Máy ARM: Notepad mới mở lần đầu có khi lâu hơn nhiều.
    for ($i = 0; $i -lt 60; $i++) {
        $np = Get-Process notepad -ErrorAction SilentlyContinue | Where-Object { $_.MainWindowHandle -and $_.MainWindowHandle -ne 0 } | Select-Object -First 1
        if ($np) { break }
        Start-Sleep -Milliseconds 500
    }
    # Notepad cổ điển (Windows Server): ô Edit nằm ngay trong cửa sổ, nhận chữ qua IMM32, đọc như Notepad++.
    $script:scintilla = [PM.Screen]::FindWindowEx($np.MainWindowHandle, [IntPtr]::Zero, 'Edit', [IntPtr]::Zero)
    if ($script:scintilla -eq [IntPtr]::Zero) { $script:scintilla = $null }
    try { Test-App 'Notepad' $np.MainWindowHandle }
    finally { $old = $script:scintilla; $script:scintilla = $null }
    if (-not $old -and -not $Ca) { Test-Menu $np.MainWindowHandle }
    Stop-Process -Id $np.Id -Force
}

# Trình duyệt Chromium (hồ sơ tạm, cửa sổ ứng dụng chỉ có một ô textarea)
$tmp = Join-Path $env:TEMP 'phimmoc-real-apps'
New-Item -ItemType Directory -Force $tmp | Out-Null
$page = Join-Path $tmp 'type.html'
Set-Content -Path $page -Encoding utf8 -Value '<!doctype html><meta charset="utf-8"><title>PhimMocTypeTest</title><textarea aria-label="phimmoc-input" autofocus style="width:90vw;height:60vh"></textarea>'
$browsers = @(
    @('Edge', 'msedge', 'C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe', '--inprivate'),
    @('Chrome', 'chrome', 'C:\Program Files\Google\Chrome\Application\chrome.exe', '--incognito'),
    @('Brave', 'brave', 'C:\Program Files\BraveSoftware\Brave-Browser\Application\brave.exe', '--incognito'),
    # Ứng dụng Electron nhỏ nhất: một cửa sổ mở đúng trang thử (`npm install electron`, xem actions-go-that.ps1).
    @('Electron', 'electron', 'C:\electron\node_modules\electron\dist\electron.exe', '')
)
# CalculateNativeWinOcclusion: có lúc Chrome tưởng cửa sổ thử bị che nên không vẽ trang, không có ô để gõ.
foreach ($b in $browsers) {
    $name, $proc, $path, $private = $b
    if ($Apps -notcontains $name) { continue }
    if (-not (Test-Path $path)) { Write-Host "==> Bỏ qua ${name}: chưa cài"; continue }
    Write-Host "==> $name"
    $profileDir = Join-Path $tmp "profile-$proc"
    if ($name -eq 'Electron') {
        New-Item -ItemType Directory -Force $profileDir | Out-Null
        Set-Content "$profileDir\package.json" '{"name":"phimmoc-thu","main":"main.js"}' -Encoding ascii
        Set-Content "$profileDir\main.js" "const {app,BrowserWindow}=require('electron');app.setPath('userData',__dirname+'/du-lieu');app.whenReady().then(()=>{app.setAccessibilitySupportEnabled(true);new BrowserWindow({width:900,height:600}).loadFile(process.argv[2])})" -Encoding ascii
        Start-Process $path -ArgumentList "`"$profileDir`"", "`"$page`""
    } else {
    Start-Process $path -ArgumentList "--user-data-dir=`"$profileDir`"", $private, '--no-first-run', '--no-default-browser-check', '--disable-features=CalculateNativeWinOcclusion', "--app=file:///$($page -replace '\\','/')"
    }
    $win = $null
    # Lần mở đầu tiên trên máy vừa dựng có khi mất hơn nửa phút.
    for ($i = 0; $i -lt 120 -and -not $win; $i++) {
        Start-Sleep -Milliseconds 500
        $win = Get-Process $proc -ErrorAction SilentlyContinue | Where-Object { $_.MainWindowHandle -ne 0 -and $_.MainWindowTitle -like 'PhimMocTypeTest*' } | Select-Object -First 1
    }
    Start-Sleep 1
    if ($win) { Test-App $name $win.MainWindowHandle } else { Write-Host "  [$name] không thấy cửa sổ thử"; $script:failed++ }
    Get-CimInstance Win32_Process -Filter "Name='$proc.exe'" | Where-Object CommandLine -like '*phimmoc-real-apps*' |
        ForEach-Object { Stop-Process -Id $_.ProcessId -Force -ErrorAction SilentlyContinue }
}

# Word (qua COM; đóng tài liệu không lưu)
if ($Apps -notcontains 'Word') {
} elseif (@(Get-Process WINWORD -ErrorAction SilentlyContinue).Count -gt 0) {
    Write-Host '==> Bỏ qua Word: đang có Word mở'
} elseif (-not (Test-Path 'HKLM:\SOFTWARE\Classes\Word.Application')) {
    Write-Host '==> Bỏ qua Word: chưa cài'
} else {
    Write-Host '==> Word'
    $script:wordApp = New-Object -ComObject Word.Application
    # Tiến trình Word do chính script mở (trước đó không có Word nào chạy).
    $wordPid = (Get-Process WINWORD -ErrorAction SilentlyContinue | Select-Object -First 1).Id
    try {
        $script:wordApp.Visible = $true
        $script:wordDoc = $script:wordApp.Documents.Add()
        $script:wordApp.Activate()
        $script:word = $true
        Start-Sleep 2
        Test-App 'Word' ([IntPtr]$script:wordApp.ActiveWindow.Hwnd)
    } finally {
        $script:word = $false
        try { $script:wordDoc.Close(0) } catch {}
        try { $script:wordApp.Quit(0) } catch {}
        try { [void][Runtime.InteropServices.Marshal]::ReleaseComObject($script:wordDoc) } catch {}
        try { [void][Runtime.InteropServices.Marshal]::ReleaseComObject($script:wordApp) } catch {}
        $script:wordDoc = $null; $script:wordApp = $null
        [GC]::Collect(); [GC]::WaitForPendingFinalizers()
        # Word đôi khi vẫn chạy sau Quit: chờ rồi mới dừng đúng tiến trình của script.
        if ($wordPid) {
            $wp = Get-Process -Id $wordPid -ErrorAction SilentlyContinue
            if ($wp -and -not $wp.WaitForExit(10000)) { Stop-Process -Id $wordPid -Force -ErrorAction SilentlyContinue }
        }
    }
}

# Notepad++ (tiến trình riêng, không khôi phục phiên, mở một tệp tạm trống)
$npp = 'C:\Program Files\Notepad++\notepad++.exe'
if ($Apps -notcontains 'Notepad++') {
} elseif (-not (Test-Path $npp)) {
    Write-Host '==> Bỏ qua Notepad++: chưa cài'
} else {
    Write-Host '==> Notepad++'
    $file = Join-Path $tmp 'npp.txt'
    [IO.File]::WriteAllText($file, '')
    $np = Start-Process $npp -ArgumentList '-multiInst', '-nosession', '-noPlugin', "`"$file`"" -PassThru
    for ($i = 0; $i -lt 30 -and $np.MainWindowHandle -eq 0; $i++) { Start-Sleep -Milliseconds 300; $np.Refresh() }
    Start-Sleep 1
    $script:scintilla = [PM.Screen]::FindWindowEx($np.MainWindowHandle, [IntPtr]::Zero, 'Scintilla', [IntPtr]::Zero)
    try { Test-App 'Notepad++' $np.MainWindowHandle }
    finally { $script:scintilla = $null; Stop-Process -Id $np.Id -Force -ErrorAction SilentlyContinue }
}

# WordPad (Windows Server 2022, Windows 10): RichEdit của Windows, có TSF.
if ($Apps -contains 'WordPad') {
    $wp = 'C:\Program Files\Windows NT\Accessories\wordpad.exe'
    if (-not (Test-Path $wp)) { Write-Host '==> Bỏ qua WordPad: Windows này không có' }
    else {
        Write-Host '==> WordPad'
        $p = Start-Process $wp -PassThru
        for ($i = 0; $i -lt 60 -and $p.MainWindowHandle -eq 0; $i++) { Start-Sleep -Milliseconds 300; $p.Refresh() }
        Start-Sleep 2
        $rich = New-Object Windows.Automation.PropertyCondition ([Windows.Automation.AutomationElement]::ClassNameProperty), 'RICHEDIT50W'
        $el = [Windows.Automation.AutomationElement]::FromHandle($p.MainWindowHandle).FindFirst('Descendants', $rich)
        if (-not $el) { Write-Host '  [WordPad] SAI : không thấy ô soạn thảo'; $script:failed++ }
        else {
            $script:box = [IntPtr]$el.Current.NativeWindowHandle
            try { Test-App 'WordPad' $p.MainWindowHandle } finally { $script:box = $null }
        }
        Stop-Process -Id $p.Id -Force -ErrorAction SilentlyContinue
    }
}

# VS Code: ô soạn thảo EditContext của Chromium, tự lưu tệp sau mỗi phím để đọc chữ.
if ($Apps -contains 'Code') {
    $code = @("$env:ProgramFiles\Microsoft VS Code\Code.exe", "$env:LOCALAPPDATA\Programs\Microsoft VS Code\Code.exe") | Where-Object { Test-Path $_ } | Select-Object -First 1
    if (-not $code) { Write-Host '==> Bỏ qua VS Code: chưa cài' }
    else {
        Write-Host "==> VS Code $((Get-Item $code).VersionInfo.ProductVersion)"
        $home2 = Join-Path $tmp 'code'; New-Item -ItemType Directory -Force "$home2\User" | Out-Null
        [IO.File]::WriteAllText("$home2\User\settings.json", '{"files.autoSave":"afterDelay","files.autoSaveDelay":60,"files.eol":"\n","files.encoding":"utf8","editor.quickSuggestions":{"other":"off","comments":"off","strings":"off"},"editor.suggestOnTriggerCharacters":false,"editor.wordBasedSuggestions":"off","editor.inlineSuggest.enabled":false,"editor.acceptSuggestionOnEnter":"off","editor.autoClosingBrackets":"never","editor.autoClosingQuotes":"never","editor.autoSurround":"never","editor.autoIndent":"none","telemetry.telemetryLevel":"off","update.mode":"none","extensions.autoUpdate":false,"extensions.autoCheckUpdates":false,"workbench.startupEditor":"none","workbench.tips.enabled":false,"security.workspace.trust.enabled":false,"chat.disableAIFeatures":true,"window.titleBarStyle":"native"}')
        $file = Join-Path $tmp 'phimmoc-code.txt'; [IO.File]::WriteAllText($file, '')
        Start-Process $code -ArgumentList "--user-data-dir=`"$home2`"", "--extensions-dir=`"$home2\ext`"", '--disable-extensions', '--skip-welcome', '--skip-release-notes', '--disable-workspace-trust', '--new-window', "`"$file`""
        $win = $null
        for ($i = 0; $i -lt 180 -and -not $win; $i++) { Start-Sleep -Milliseconds 500; $win = Get-Process Code -ErrorAction SilentlyContinue | Where-Object { $_.MainWindowHandle -ne 0 -and $_.MainWindowTitle -like '*phimmoc-code*' } | Select-Object -First 1 }
        Start-Sleep 6
        if (-not $win) { Write-Host '  [Code] không thấy cửa sổ thử'; $script:failed++ }
        else {
            $script:textFile = $file
            try { Test-App 'Code' $win.MainWindowHandle } finally { $script:textFile = $null }
        }
        Get-CimInstance Win32_Process -Filter "Name='Code.exe'" | Where-Object CommandLine -like '*phimmoc-real-apps*' | ForEach-Object { Stop-Process -Id $_.ProcessId -Force -ErrorAction SilentlyContinue }
        if ($win) { Stop-Process -Id $win.Id -Force -ErrorAction SilentlyContinue }
    }
}

# Windows Terminal: cửa sổ mới chạy một vòng Read-Host, ghi từng dòng nhận được ra tệp.
if ($Apps -notcontains 'Terminal') {
} elseif (-not (Get-Command wt.exe -ErrorAction SilentlyContinue)) {
    Write-Host '==> Bỏ qua Terminal: chưa cài'
} else {
    Write-Host '==> Terminal'
    $tmp = Join-Path $env:TEMP 'phimmoc-real-apps'
    New-Item -ItemType Directory -Force $tmp | Out-Null
    $out = Join-Path $tmp 'terminal.txt'
    $reader = Join-Path $tmp 'reader.ps1'
    [IO.File]::WriteAllText($out, '')
    Set-Content -Path $reader -Encoding utf8 -Value @'
param([string]$Out)
while (($l = Read-Host) -cne 'q') { [IO.File]::AppendAllText($Out, $l + "`n") }
'@
    $title = 'PhimMocTerm'
    Start-Process wt.exe -ArgumentList '-w', 'new', 'new-tab', '--title', $title, '--suppressApplicationTitle', 'powershell.exe', '-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', "`"$reader`"", '-Out', "`"$out`""
    Start-Sleep 5
    # Bỏ các ca dòng lệnh không hỗ trợ: nhiều dòng, Ctrl+A, bôi đen, → ở cuối dòng (chép ký
    # tự của lệnh trước). Bơm ký tự lúc đang gõ dở: Terminal tự bỏ ký tự đó, không đưa tới
    # bộ gõ (đã ghi vết), nên cũng không thử. Terminal không cho đọc lại chữ: không sửa được từ đầu câu,
    # và bấm Ctrl+Shift hai lần thì chỉ là đổi đi đổi lại.
    $terminal = @($cases | Where-Object { $_[0] -notmatch '[⏎Ⓐ⇦→⇆]|\SⓊ| ⌫|^This option|^VAR' }) + , @('xin chaof⇆ banj', 'xin chào bạn')
    # Ca sinh ngẫu nhiên: Read-Host bỏ dấu cách ở hai đầu thì không so được, và mũi tên lùi quá đầu dòng thì mỗi nơi một kiểu.
    if ($Ca) { $terminal = @($cases | Where-Object { $_[0] -notmatch '[⏎→]' -and $_[1] -ceq $_[1].Trim() -and $_[1] -cne 'q' }) }
    foreach ($gap in $Gaps) {
    foreach ($c in $terminal) {
        $before = @(Get-Content $out -Encoding UTF8).Count
        & $exe type-window $title ($c[0] + '⏎') $gap keep
        if ($LASTEXITCODE -ne 0) { Write-Host '  [Terminal] dừng: không gõ được'; $script:failed++; break }
        $lines = @()
        for ($i = 0; $i -lt 20 -and $lines.Count -le $before; $i++) { Start-Sleep -Milliseconds 100; $lines = @(Get-Content $out -Encoding UTF8) }
        $got = if ($lines.Count -gt $before) { $lines[-1] } else { $null }
        if ($got -ceq $c[1]) { Write-Host "  [Terminal $gap ms] đúng: $($c[0]) -> $got" }
        else { Write-Host "  [Terminal $gap ms] SAI : $($c[0]) -> '$got' (mong '$($c[1])')"; $script:failed++ }
    }
    }
    & $exe type-window $title 'q⏎' 40 | Out-Null
}

# File Explorer: đổi tên thư mục (đổi cả đuôi của file thì Explorer hiện hộp hỏi), ô tìm kiếm và thanh địa chỉ, trong cửa sổ mới mở vào một thư mục
# tạm. Explorer là tiến trình chung của Windows: chỉ đóng đúng cửa sổ do script mở.
if ($Apps -contains 'Explorer' -and -not $Ca) {
    Write-Host '==> Explorer'
    # Không dùng $env:TEMP: có máy ghi nó theo tên rút gọn (RUNNER~1), so với đường dẫn Explorer báo thì không bao giờ khớp.
    $dir = Join-Path $env:PUBLIC "phimmoc-explorer-$PID"
    New-Item -ItemType Directory $dir | Out-Null
    New-Item -ItemType Directory "$dir\goc" | Out-Null
    $shell = New-Object -ComObject Shell.Application
    $win = $null
    try {
        Start-Process explorer.exe "`"$dir`""
        for ($i = 0; $i -lt 40 -and -not $win; $i++) {
            Start-Sleep -Milliseconds 250
            $win = $shell.Windows() | Where-Object { try { $_.Document.Folder.Self.Path -eq $dir } catch { $false } } | Select-Object -First 1
        }
        if (-not $win) { Write-Host '  [Explorer] SAI : không thấy cửa sổ thử'; $script:failed++ }
        else {
            Start-Sleep 1
            $title = "hwnd:$($win.HWND)"
            # Click vào khoảng trống cuối danh sách file để con trỏ nằm trong danh sách.
            $cls = New-Object Windows.Automation.PropertyCondition ([Windows.Automation.AutomationElement]::ClassNameProperty), 'UIItemsView'
            $list = [Windows.Automation.AutomationElement]::FromHandle([IntPtr]$win.HWND).FindFirst([Windows.Automation.TreeScope]::Descendants, $cls)
            $area = $list.Current.BoundingRectangle
            & $exe click-window $title ([int]($area.Right - 60)) ([int]($area.Bottom - 40))
            # Danh sách thư mục không phải ô nhập: gõ chữ phải nhảy tới thư mục có tên bắt đầu như vậy,
            # không được gom chữ vào ô soạn thảo tạm ở góc màn hình.
            $jumps = @(@('v', 'vuon'), @('nu', 'nuoc'), @('aa', 'aab'), @('ne', 'nep')) | Where-Object { $_[0] -match $Only }
            if ($jumps) {
                'aab', 'nep', 'nuoc', 'vuon' | ForEach-Object { New-Item -ItemType Directory "$dir\$_" | Out-Null }
                Start-Sleep 2
                foreach ($c in $jumps) {
                    & $exe type-window $title $c[0] 40 keep | Out-Null
                    # Quá một giây thì Explorer coi phím sau là lần tìm mới.
                    Start-Sleep -Milliseconds 1500
                    $got = @($win.Document.SelectedItems() | ForEach-Object Name) -join ', '
                    if ($got -ceq $c[1]) { Write-Host "  [Explorer nhảy tới] đúng: $($c[0]) -> $got" }
                    else { Write-Host "  [Explorer nhảy tới] SAI : $($c[0]) -> '$got' (mong '$($c[1])')"; $script:failed++ }
                }
                'aab', 'nep', 'nuoc', 'vuon' | ForEach-Object { Remove-Item "$dir\$_" }
                Start-Sleep 1
            }
            $file = 'goc'
            foreach ($gap in $Gaps) { foreach ($c in @(@('Vieejt Nam', 'Việt Nam'), @('tieesng Vieejt', 'tiếng Việt'), @('dduwowngf Zqvn ', 'đường Việt Nam'), @('Vieejt⌫c', 'Việc'), @('baos caos (zqvn)', 'báo cáo (Việt Nam)'), @('nguowif ⇄Vieejt⇄ Nam', 'người Vieejt Nam')) | Where-Object { $_[0] -match $Only }) {
                & $exe type-window $title '⎋' 40 keep | Out-Null
                $item = $win.Document.Folder.ParseName($file)
                $win.Document.SelectItem($item, 1 + 4 + 8 + 16); Start-Sleep -Milliseconds 300
                # Bôi đen cả tên bằng Ctrl+A, không bấm Delete: lỡ chưa vào ô đổi tên thì không xoá gì.
                & $exe type-window $title '✎' 40 keep | Out-Null
                Start-Sleep -Milliseconds 300
                & $exe type-window $title ('Ⓐ' + $c[0] + '⏎') $gap keep
                for ($i = 0; $i -lt 20 -and (Get-ChildItem $dir | Select-Object -First 1).Name -ceq $file; $i++) { Start-Sleep -Milliseconds 100 }
                $got = (Get-ChildItem $dir | Select-Object -First 1).Name
                if ($got -ceq $c[1]) { Write-Host "  [Explorer đổi tên $gap ms] đúng: $($c[0]) -> $got" }
                else { Write-Host "  [Explorer đổi tên $gap ms] SAI : $($c[0]) -> '$got' (mong '$($c[1])')"; $script:failed++ }
                $file = $got
            }
            # Đọc ô đang có con trỏ; không bấm Enter nên không tìm và không đi đâu.
            foreach ($box in @('Ⓔ', 'tìm kiếm'), @('Ⓛ', 'địa chỉ')) { foreach ($c in @(@('Vieejt Nam', 'Việt Nam'), @('tieengs⌫⌫m', 'tiếm'), @('chaof ⇄hello⇄ banj', 'chào hello bạn'), @('Vieet ⌫j Nam', 'Việt Nam')) | Where-Object { $_[0] -match $Only }) {
                # Vừa bỏ lần tìm trước, Explorer vẽ lại trang và có khi bỏ qua phím này: bấm tới khi vào ô.
                for ($i = 0; $i -lt 5; $i++) {
                    & $exe type-window $title $box[0] 40 keep | Out-Null
                    Start-Sleep -Milliseconds 400
                    if ([Windows.Automation.AutomationElement]::FocusedElement.Current.ControlType -eq [Windows.Automation.ControlType]::Edit) { break }
                }
                & $exe type-window $title ("⌦" + $c[0]) $gap keep | Out-Null
                Start-Sleep -Milliseconds 400
                # Lúc ô vừa vẽ lại, UI Automation có thể chỉ thấy khung chứa: đọc lại tới khi thấy ô nhập. Explorer của Windows 10,
                # Server 2022 không báo từ đang ghép: còn thiếu thì bấm → cho từ cuối được chốt rồi đọc lại.
                foreach ($turn in 1, 2) {
                    for ($i = 0; $i -lt 15; $i++) {
                        $el = [Windows.Automation.AutomationElement]::FocusedElement; $p = $null
                        if ($el.TryGetCurrentPattern([Windows.Automation.ValuePattern]::Pattern, [ref]$p)) { $got = $p.Current.Value; break }
                        $native = [IntPtr]$el.Current.NativeWindowHandle
                        if ($el.Current.ClassName -eq 'Edit' -and $native -ne [IntPtr]::Zero) { $s = New-Object Text.StringBuilder 400; [void][PM.Box]::SendMessageW($native, 13, [IntPtr]400, $s); $got = "$s"; break }
                        $got = "(không đọc được: $($el.Current.ClassName))"; Start-Sleep -Milliseconds 100
                    }
                    if ($got -ceq $c[1] -or $turn -eq 2) { break }
                    & $exe type-window $title '→' 40 keep | Out-Null; Start-Sleep -Milliseconds 300
                }
                if ($got -cne $c[1]) {
                    $edit = New-Object Windows.Automation.PropertyCondition ([Windows.Automation.AutomationElement]::ControlTypeProperty), ([Windows.Automation.ControlType]::Edit)
                    foreach ($e in [Windows.Automation.AutomationElement]::FromHandle([IntPtr]$win.HWND).FindAll([Windows.Automation.TreeScope]::Descendants, $edit)) {
                        $v = $null; [void]$e.TryGetCurrentPattern([Windows.Automation.ValuePattern]::Pattern, [ref]$v)
                        Write-Host "    ô '$($e.Current.Name)' [$($e.Current.AutomationId)] con trỏ=$($e.Current.HasKeyboardFocus): '$($v.Current.Value)'"
                    }
                }
                # Thanh địa chỉ của Windows 10, Server 2022 là ô Edit cũ, nhận chữ qua IMM32: từ đã chốt không mở lại được.
                if ($el.Current.ClassName -eq 'Edit' -and $c[0].Contains(' ⌫') -and $got -ceq 'Viêtj Nam') { Write-Host "  [Explorer $($box[1]) $gap ms] bỏ qua: $($c[0]), ô kiểu cũ"; & $exe type-window $title '⌦⎋⎋' 40 keep | Out-Null; continue }
                if ($got -ceq $c[1]) { Write-Host "  [Explorer $($box[1]) $gap ms] đúng: $($c[0]) -> $got" }
                else { Write-Host "  [Explorer $($box[1]) $gap ms] SAI : $($c[0]) -> '$got' (mong '$($c[1])')"; $script:failed++ }
                & $exe type-window $title '⌦⎋⎋' 40 keep | Out-Null
            } } }
        }
    } finally {
        if ($win) { $win.Quit() }
        Start-Sleep 1
        Remove-Item $dir -Recurse -ErrorAction SilentlyContinue
    }
}
} finally {
    if (-not $DaCai) { & "$PSScriptRoot\dll-thu.ps1" -Off }
    if ($savedLanguage -ne '042a') { [void](Set-Language $savedLanguage) }
    Remove-ItemProperty $macros -Name zqvn -ErrorAction SilentlyContinue
    foreach ($e in $testExes) {
        if ($savedModes.ContainsKey($e)) { Set-ItemProperty $appsKey -Name $e -Value $savedModes[$e] -Type DWord }
        else { Remove-ItemProperty $appsKey -Name $e -ErrorAction SilentlyContinue }
    }
    if ($null -ne $savedToggle) { Set-ItemProperty $settings -Name ToggleKey -Value $savedToggle -Type DWord }
    else { Remove-ItemProperty $settings -Name ToggleKey -ErrorAction SilentlyContinue }
    if ($null -ne $savedTone) { Set-ItemProperty $settings -Name OldToneStyle -Value $savedTone -Type DWord }
    if ($null -eq $savedMethod) { Remove-ItemProperty $settings -Name InputMethod -ErrorAction SilentlyContinue }
    else { Set-ItemProperty $settings -Name InputMethod -Value $savedMethod -Type DWord }
}

# Hồ sơ trình duyệt để gõ thử nặng vài trăm MB: không để lại trên máy.
Start-Sleep -Milliseconds 500
Remove-Item (Join-Path $env:TEMP 'phimmoc-real-apps') -Recurse -Force -ErrorAction SilentlyContinue

$crashes = & "$PSScriptRoot\sap.ps1" -Since $started
if ($crashes) { $script:failed += $crashes }
if ($script:failed -gt 0) { Write-Host "`nTHẤT BẠI: $script:failed ca sai"; exit 1 }
if ($screenOff) { Write-Host "`nCác ca đã thử đều đúng, nhưng CHƯA thử click chuột (Windows không vẽ được màn hình)."; exit 0 }
Write-Host "`nGÕ THẬT ĐỀU ĐÚNG ✔"
