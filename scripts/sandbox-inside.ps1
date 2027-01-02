# Chạy BÊN TRONG một Windows sạch: cài, gõ thử, nâng cấp, gỡ. Windows đó là Windows Sandbox (do sandbox.ps1
# gọi) hoặc máy dùng một lần của GitHub Actions (do build.yml gọi). Không chạy trên máy thật.
$ErrorActionPreference = 'Continue'
[Console]::OutputEncoding = [Text.Encoding]::UTF8
$hosted = $env:GITHUB_ACTIONS -eq 'true' -and $env:RUNNER_ENVIRONMENT -eq 'github-hosted'
if ($env:USERNAME -ne 'WDAGUtilityAccount' -and -not $hosted) { Write-Host 'Chỉ chạy trong Windows Sandbox hoặc GitHub Actions.'; exit 2 }
$out = 'C:\phimmoc-out'; $in = 'C:\phimmoc-in'
$failed = 0
function Log([string]$s) { Add-Content -Path "$out\log.txt" -Value $s -Encoding utf8; if ($hosted) { Write-Host $s } }
function Check([string]$name, [bool]$ok, [string]$more = '') {
    if ($ok) { Log "  đúng: $name $more" } else { Log "  SAI : $name $more"; $script:failed++ }
}
Add-Type -Namespace P -Name U -MemberDefinition '[DllImport("user32.dll")] public static extern bool SetProcessDPIAware(); [DllImport("user32.dll")] public static extern int GetKeyboardLayoutList(int n, System.IntPtr[] l); [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern System.IntPtr FindWindowW(string c, string t); [DllImport("user32.dll")] public static extern System.IntPtr GetForegroundWindow(); [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern int GetClassNameW(System.IntPtr h, System.Text.StringBuilder s, int n); [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern int GetWindowTextW(System.IntPtr h, System.Text.StringBuilder s, int n); [DllImport("user32.dll")] public static extern void keybd_event(byte k, byte s, uint f, System.IntPtr e); [DllImport("user32.dll")] public static extern System.IntPtr GetKeyboardLayout(uint t); [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(System.IntPtr h, out uint p);'
[void][P.U]::SetProcessDPIAware()
$clsid = '{470C6CE7-9E50-4E89-95AB-87CB722CA34A}'
$dir = 'C:\Program Files\PhimMoc'
# Máy ARM64: bộ gõ 64-bit nằm ở thư mục khác, và có thêm một loại ứng dụng để gõ thử.
$arm = $env:PROCESSOR_ARCHITECTURE -eq 'ARM64'; $main = if ($arm) { 'arm64' } else { 'x64' }
$archs = @('x64', 'x86') + @(if ($arm) { 'arm64' })
$un = 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\PhimMoc'
function Hotkey { (Get-ItemProperty 'HKCU:\Keyboard Layout\Toggle' -ErrorAction SilentlyContinue).'Layout Hotkey' }
function ViDefault { "$((Get-ItemProperty 'HKCU:\Software\Microsoft\CTF\Assemblies\0x0000042a\{34745C63-B2F0-4784-8B67-5E12C8701A31}' -ErrorAction SilentlyContinue).Default)" }
function Langs { (Get-WinUserLanguageList | ForEach-Object { "$($_.LanguageTag)=$($_.InputMethodTips -join ',')" }) -join '; ' }
# Bàn phím của phiên làm việc, và bàn phím nền Windows ghi cho Tiếng Việt.
function Layouts { $l = New-Object IntPtr[] 32; $n = [P.U]::GetKeyboardLayoutList(32, $l); ($l[0..($n - 1)] | ForEach-Object { '{0:x8}' -f ($_.ToInt64() -band 0xffffffffL) }) -join ' ' }
function Base { "$((Get-ItemProperty 'HKCU:\Keyboard Layout\Substitutes' -ErrorAction SilentlyContinue).'0000042a')" }
function Setup([string]$a) { $p = Start-Process $script:setup -ArgumentList "$a --silent" -PassThru -Wait; $p.ExitCode }
# File .old-*: DLL cũ còn bị ứng dụng giữ. Tên chính không bao giờ được hẹn xoá.
function Pending { @((Get-ItemProperty 'HKLM:\SYSTEM\CurrentControlSet\Control\Session Manager' -ErrorAction SilentlyContinue).PendingFileRenameOperations | Where-Object { $_ -match 'PhimMoc' }) }
function Typing([string]$name, [string]$arch = 'x64', [int]$cases = 5) {
    # Windows vừa khởi động hay mở cửa sổ của nó giữa chừng: chỉ khi đó mới thử lại, một lần.
    foreach ($try in 1, 2) {
        $r = @(& "$in\e2e-$arch.exe" $cases 2>&1 | ForEach-Object { "$_" })
        $ok = $LASTEXITCODE -eq 0
        $thief = @($r -match 'cướp tiền cảnh')
        if ($ok -or -not $thief) { break }
        Log "  ($name lần $try`: $($thief[0].Trim()))"
    }
    Check $name $ok $r[-1]
    if (-not $ok) { $r | Select-Object -First 20 | ForEach-Object { Log "      $_" } }
}
function Lang([IntPtr]$h) { $id = 0; $t = [P.U]::GetWindowThreadProcessId($h, [ref]$id); '{0:x8}' -f ([P.U]::GetKeyboardLayout($t).ToInt64() -band 0xffffffffL) }
# Bấm rồi thả một tổ hợp hai phím (mã phím, mã quét), như tay người.
function Chord($a, $b) {
    foreach ($k in @($a, 0), @($b, 0), @($b, 2), @($a, 2)) { [P.U]::keybd_event($k[0][0], $k[0][1], $k[1], [IntPtr]::Zero); Start-Sleep -Milliseconds 80 }
    Start-Sleep -Milliseconds 700
}
# Rỗng nếu cửa sổ đang ở tiền cảnh, không thì tên cửa sổ đang chiếm chỗ.
function Front([IntPtr]$h) {
    $f = [P.U]::GetForegroundWindow(); if ($f -eq $h) { return '' }
    $c = New-Object Text.StringBuilder 100; $t = New-Object Text.StringBuilder 100
    [void][P.U]::GetClassNameW($f, $c, 100); [void][P.U]::GetWindowTextW($f, $t, 100); "(tiền cảnh: $c '$t')"
}
function Shot([string]$name) {
    # Ảnh màn hình Sandbox (không phải máy thật) để xem khi có lỗi.
    Add-Type -AssemblyName System.Drawing, System.Windows.Forms
    $b = [Windows.Forms.Screen]::PrimaryScreen.Bounds; $bmp = New-Object Drawing.Bitmap $b.Width, $b.Height
    [Drawing.Graphics]::FromImage($bmp).CopyFromScreen(0, 0, 0, 0, $bmp.Size); $bmp.Save("$out\$name.png")
}
# Bấm nút $id của bộ cài khi trang có tiêu đề $head đã hiện (thông điệp TDM_* của TaskDialog).
function Press([Diagnostics.Process]$p, [string]$head, [int]$id, [switch]$tick, [string]$shot) {
    Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes
    if (-not ('P.T' -as [type])) { Add-Type -Namespace P -Name T -MemberDefinition '[DllImport("user32.dll")] public static extern bool PostMessageW(System.IntPtr h, uint m, System.IntPtr w, System.IntPtr l);' }
    for ($i = 0; $i -lt 160; $i++) {
        Start-Sleep -Milliseconds 250; $p.Refresh()
        if ($p.HasExited) { return $false }; if ($p.MainWindowHandle -eq [IntPtr]::Zero) { continue }
        try {
            $w = [Windows.Automation.AutomationElement]::FromHandle($p.MainWindowHandle)
            $names = @($w.FindAll('Descendants', [Windows.Automation.Condition]::TrueCondition) | ForEach-Object { $_.Current.Name })
        } catch { continue } # cửa sổ vừa mở hay vừa đổi trang
        if (-not ($names -like "$head*")) { continue }
        Start-Sleep -Milliseconds 300
        # Như người dùng: ô bị khoá thì đánh dấu không được.
        if ($tick) {
            $isBox = New-Object Windows.Automation.PropertyCondition ([Windows.Automation.AutomationElement]::ControlTypeProperty), ([Windows.Automation.ControlType]::CheckBox)
            $toggle = $w.FindFirst('Descendants', $isBox).GetCurrentPattern([Windows.Automation.TogglePattern]::Pattern)
            $toggle.Toggle(); Start-Sleep -Milliseconds 300
            if ("$($toggle.Current.ToggleState)" -ne 'On') { return $false }
        }
        if ($shot) { Shot $shot }
        return [P.T]::PostMessageW($p.MainWindowHandle, 0x466, [IntPtr]$id, [IntPtr]::Zero)
    }
    $false
}
# Chương trình chọn lại bàn phím, do tác vụ của Windows chạy.
function Keeper { @(Get-CimInstance Win32_Process -Filter "Name='phimmoc-settings.exe'" | Where-Object CommandLine -match '--(sign-in|keep-choice)') }
function Start-Keeper {
    Start-ScheduledTask PhimMoc -ErrorAction SilentlyContinue
    for ($i = 0; $i -lt 40 -and -not (Keeper); $i++) { Start-Sleep -Milliseconds 250 }
    Check 'tác vụ của Windows chạy được chương trình chọn bàn phím' (@(Keeper).Count -eq 1) "$((Keeper).CommandLine)"
}
# Bộ gõ chặn mọi panic để ứng dụng không chết theo, nên phải hỏi riêng xem có lỗi bên trong không.
function No-Faults { $f = (Get-ItemProperty 'HKCU:\Software\PhimMoc' -ErrorAction SilentlyContinue).Faults; Check 'không có lỗi nội bộ nào' (-not $f) $f }
# Lúc đầu nó còn canh: bàn phím đổi mà không ai bấm phím nào thì nó đổi lại. e2e đổi bàn phím đúng kiểu đó.
function Wait-Keeper {
    for ($i = 0; $i -lt 300 -and (Keeper); $i++) { Start-Sleep -Milliseconds 250 }
    Check 'chương trình chọn bàn phím xong việc thì thoát' (-not (Keeper))
}
function Leftovers { $k = Get-Item 'HKCU:\Software\PhimMoc' -ErrorAction SilentlyContinue; if ($k) { @($k.GetValueNames() | Where-Object { $_ -like 'Last*' }) -join ', ' } }
# Máy chỉ có Phím Mộc mà Windows tắt nó lúc mở khoá: vẫn hiện "VIE" nhưng gõ không ra dấu. Bản 2.1.0 nhìn thấy
# "VIE" thì tưởng là xong.
function OnlyVietnamese([switch]$old) {
    $list = Get-WinUserLanguageList; $only = $list | Where-Object { "$($_.InputMethodTips)" -match $clsid } | Select-Object -First 1
    Set-WinUserLanguageList $only -Force; Start-Sleep 1
    Log "      $(Langs) | $((& "$in\e2e-x64.exe" ban-phim tat) -join ' | ')"
    Start-Keeper
    if ($old) { Start-Sleep 5 } else { Wait-Keeper }
    $said = (& "$in\e2e-x64.exe" ban-phim) -join ' | '
    if ($old) { Log "      bản cũ: $said" } else { Check 'chỉ còn VIE: mở khoá xong Phím Mộc bật lại' ($said -match 'đang bật: Phím Mộc') $said }
    Set-WinUserLanguageList $list -Force; Start-Sleep 1
}
# Ô thử ghi chữ ra tệp sau mỗi phím. Ổ đĩa của máy mới có lúc bận nửa giây hay hơn: đợi tới khi đúng một trong các
# chữ `$want`, lâu nhất 5 giây, và ghi lại nếu phải đợi quá 1 giây.
function Read-Box([string]$file, [string[]]$want) {
    $w = [Diagnostics.Stopwatch]::StartNew(); $got = $null; Start-Sleep -Milliseconds 300
    do { Start-Sleep -Milliseconds 100; try { $got = [IO.File]::ReadAllText($file) } catch { } } until ($want -ccontains $got -or $w.ElapsedMilliseconds -gt 5000)
    if ($w.ElapsedMilliseconds -gt 1000) { Log "      đợi chữ $($w.ElapsedMilliseconds) ms" }
    $got
}
# Mở một ô nhập trong tiến trình mới, chọn Phím Mộc rồi gõ phím thật. Gõ tắt chỉ Phím Mộc mới có: Telex sẵn
# của Windows cũng gõ ra được "Việt".
function RealTyping([string]$name, [string]$tag, [switch]$old) {
    # `New-Item -Force` tạo lại khoá, mất các mục khác đang chờ kiểm.
    if (-not (Test-Path 'HKCU:\Software\PhimMoc\Macros')) { New-Item 'HKCU:\Software\PhimMoc\Macros' -Force | Out-Null }
    Set-ItemProperty 'HKCU:\Software\PhimMoc\Macros' vn 'Việt Nam'
    $file = "$env:TEMP\$tag.txt"
    $si = New-Object Diagnostics.ProcessStartInfo "$in\e2e-x64.exe", "host-edit `"$file`" $tag"
    $si.UseShellExecute = $false; $si.CreateNoWindow = $true
    $box = [Diagnostics.Process]::Start($si); Start-Sleep 2
    $h = [P.U]::FindWindowW('PhimMocEditHost', "PhimMocEdit$tag")
    & "$in\e2e-x64.exe" type-window "hwnd:$h" '⌦' 10 keep | Out-Null
    for ($i = 0; $i -lt 3 -and (Lang $h) -notlike '*042a'; $i++) { AltShift }
    & "$in\e2e-x64.exe" type-window "hwnd:$h" 'vn Vieejt 123 ' 20 keep | Out-Null
    $got = Read-Box $file $(if ($old) { 'Việt Nam Việt 123 ', 'vn Vieejt 123 ' } else { 'Việt Nam Việt 123 ' })
    # Bản trước 1.0.0 cài xong có lúc hiện VIE mà không ra dấu, đổi bàn phím rồi đổi lại thì được.
    if ($old -and $got -ceq 'vn Vieejt 123 ') {
        Log "      ${name}: '$got', đổi bàn phím rồi gõ lại"
        do { AltShift } until ((Lang $h) -like '*042a' -or ++$i -gt 6)
        & "$in\e2e-x64.exe" type-window "hwnd:$h" ('⌫' * 14 + 'vn Vieejt 123 ') 20 keep | Out-Null
        $got = Read-Box $file 'Việt Nam Việt 123 '
    }
    # Số: Phím Mộc phải nằm trên bàn phím Mỹ. Bàn phím Tiếng Việt gốc của Windows gõ hàng số ra "ăâê".
    Check $name ($got -ceq 'Việt Nam Việt 123 ') "-> '$got' $(Lang $h) $(Front $h)"
    $box
}
# Cấm (hay thôi cấm) tài khoản đang chạy ghi vào khoá phím nóng của Windows.
function Lock-Hotkey([bool]$on) {
    $k = [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey('Keyboard Layout\Toggle', 'ReadWriteSubTree', 'ReadPermissions, ChangePermissions')
    $acl = $k.GetAccessControl('Access')
    $rule = New-Object Security.AccessControl.RegistryAccessRule ([Security.Principal.WindowsIdentity]::GetCurrent().User), 'SetValue', 'Deny'
    if ($on) { $acl.AddAccessRule($rule) } else { [void]$acl.RemoveAccessRule($rule) }
    $k.SetAccessControl($acl); $k.Close()
}
function Saved { (Get-ItemProperty 'HKCU:\Software\PhimMoc' -ErrorAction SilentlyContinue).PreviousLayoutHotkey }
# Gỡ mà có bước hỏng: không được quên những gì cần để trả Windows lại như cũ, và lần gỡ sau phải làm nốt được.
function BrokenRemovals {
    $toggle = 'HKCU:\Keyboard Layout\Toggle'; $was = Hotkey; $langs = Langs
    if (-not (Test-Path $toggle)) { New-Item $toggle | Out-Null }
    Set-ItemProperty $toggle 'Layout Hotkey' '1'
    Log '== Gỡ mà không trả lại được phím nóng của Windows'
    $script:setup = "$in\phimmoc-setup.exe"; Check 'cài' ((Setup '--install') -eq 0 -and (Saved) -eq '1') "'$(Saved)'"
    New-Item 'HKCU:\Software\PhimMoc\Macros' -Force | Out-Null; Set-ItemProperty 'HKCU:\Software\PhimMoc\Macros' vn 'Việt Nam'
    $script:setup = "$dir\phimmoc-setup.exe"; Lock-Hotkey $true; $code = Setup '--uninstall'; Lock-Hotkey $false
    Check 'gỡ báo lỗi' ($code -eq 1 -and (Hotkey) -eq '3') "mã $code, phím nóng '$(Hotkey)'"
    Check 'còn nhớ phím nóng cũ, gõ tắt thì xoá như đã chọn' ((Saved) -eq '1' -and -not (Test-Path 'HKCU:\Software\PhimMoc\Macros')) "'$(Saved)'"
    $script:setup = "$in\phimmoc-setup.exe"; Check 'cài lại' ((Setup '--install') -eq 0)
    $script:setup = "$dir\phimmoc-setup.exe"; Check 'gỡ lần nữa' ((Setup '--uninstall') -eq 0)
    Check 'phím nóng về như trước khi cài lần đầu' ((Hotkey) -eq '1' -and -not (Test-Path 'HKCU:\Software\PhimMoc')) "'$(Hotkey)'"

    Log '== Gỡ mà có file không gỡ được'
    $script:setup = "$in\phimmoc-setup.exe"; Check 'cài' ((Setup '--install') -eq 0)
    New-Item 'HKCU:\Software\PhimMoc\Macros' -Force | Out-Null; Set-ItemProperty 'HKCU:\Software\PhimMoc\Macros' vn 'Việt Nam'
    $held = [IO.File]::Open("$dir\phimmoc-settings.exe", 'Open', 'Read', 'Read')
    $script:setup = "$dir\phimmoc-setup.exe"; $code = Setup '--uninstall'; $held.Close()
    Check 'gỡ báo lỗi, còn mục gỡ cài đặt để gỡ lại' ($code -eq 1 -and (Test-Path $un) -and (Test-Path "$dir\phimmoc-setup.exe")) "mã $code"
    Check 'còn gõ tắt' ((Get-ItemProperty 'HKCU:\Software\PhimMoc\Macros' -ErrorAction SilentlyContinue).vn -eq 'Việt Nam')
    if (Test-Path "$dir\phimmoc-setup.exe") { Check 'gỡ lại' ((Setup '--uninstall') -eq 0) }
    Check 'gỡ lại thì sạch' (-not (Test-Path $un) -and -not (Test-Path 'HKCU:\Software\PhimMoc') -and (Hotkey) -eq '1') "'$(Hotkey)'"

    Log '== Phần mềm diệt virus đã xoá mất DLL rồi mới gỡ'
    $script:setup = "$in\phimmoc-setup.exe"; Check 'cài' ((Setup '--install') -eq 0)
    foreach ($a in $main, 'x86') { Get-Item "$dir\$a\phimmoc_tsf.dll" | Rename-Item -NewName 'mat.old-thu' }
    $script:setup = "$dir\phimmoc-setup.exe"; Check 'gỡ thoát mã 0' ((Setup '--uninstall') -eq 0)
    $left = @(Registered | Where-Object { $_ }); Check 'không sót đăng ký nào' (-not $left) ($left -join ' | ')

    Log '== Windows không cho tạo và xoá tác vụ'
    # Thư mục trùng tên trong Task Scheduler, bên trong có tác vụ khác, làm cả hai việc cùng hỏng.
    schtasks.exe /Create /F /TN 'PhimMoc\giu' /TR cmd.exe /SC ONCE /ST 00:00 2>&1 | Out-Null
    $script:setup = "$in\phimmoc-setup.exe"; $code = Setup '--install'
    Check 'cài xong, báo thiếu tác vụ' ($code -eq 3 -and (Test-Path $un) -and (Langs) -match $clsid) "mã $code"
    $script:setup = "$dir\phimmoc-setup.exe"; $code = Setup '--uninstall'
    Check 'gỡ xong, báo còn tác vụ' ($code -eq 3 -and -not (Test-Path $un) -and -not (Test-Path 'HKCU:\Software\PhimMoc')) "mã $code"
    schtasks.exe /Delete /F /TN 'PhimMoc\giu' 2>&1 | Out-Null; schtasks.exe /Delete /F /TN PhimMoc 2>&1 | Out-Null
    Check 'dọn xong thư mục thử' (-not (Test-Path C:\Windows\System32\Tasks\PhimMoc))

    Log '== Người dùng đã tự bỏ Phím Mộc khỏi danh sách bàn phím rồi mới gỡ'
    $script:setup = "$in\phimmoc-setup.exe"; Check 'cài' ((Setup '--install') -eq 0)
    $list = Get-WinUserLanguageList; foreach ($x in $list) { [void]$x.InputMethodTips.RemoveAll([Predicate[string]] { param($t) $t -match $clsid }) }
    Set-WinUserLanguageList $list -Force; Start-Sleep 1; Log "      $(Langs)"
    $script:setup = "$dir\phimmoc-setup.exe"; $code = Setup '--uninstall'
    Check 'gỡ thoát mã 0, sạch' ($code -eq 0 -and -not (Test-Path 'HKCU:\Software\PhimMoc') -and (Hotkey) -eq '1') "mã $code, phím nóng '$(Hotkey)'"
    if ($null -eq $was) { Remove-ItemProperty $toggle 'Layout Hotkey' } else { Set-ItemProperty $toggle 'Layout Hotkey' $was }
    Log "      $(Langs) (trước đó: $langs)"
}
function RefusedRemoval {
    Log '== Bấm Gỡ sạch nhưng không xin được quyền quản trị: mọi thứ phải còn nguyên'
    # Chạy với quyền thường, rồi giấu file để bước xin quyền chắc chắn hỏng (như bấm No ở UAC).
    Set-Content C:\go.cmd "@start `"`" `"$dir\phimmoc-setup.exe`" --uninstall" -Encoding ascii
    $r = @(runas.exe /trustlevel:0x20000 C:\go.cmd 2>&1) -join ' '
    for ($i = 0; $i -lt 40 -and -not ($gui = Get-Process phimmoc-setup -ErrorAction SilentlyContinue); $i++) { Start-Sleep -Milliseconds 250 }
    if (-not $gui) { throw "không mở được bộ gỡ bằng quyền thường: $r" }
    Rename-Item "$dir\phimmoc-setup.exe" 'giau.exe'
    Check 'bấm Gỡ sạch' (Press $gui 'Gỡ Phím Mộc khỏi máy' 103)
    Start-Sleep 5; Shot 'khong-quyen'
    Check 'bộ gỡ chưa thoát, đang báo lỗi' (-not $gui.HasExited)
    $gui | Stop-Process -Force; Start-Sleep 1; Rename-Item "$dir\giau.exe" 'phimmoc-setup.exe'
    Check 'còn nguyên gõ tắt' ((Get-ItemProperty 'HKCU:\Software\PhimMoc\Macros' -ErrorAction SilentlyContinue).vn -eq 'Việt Nam')
    Check 'còn nguyên bàn phím, phím nóng, đăng ký' ((Langs) -match $clsid -and (Hotkey) -eq '3' -and (Test-Path $un)) "$(Langs) | '$(Hotkey)'"
}
# Bàn phím Telex, VNI có sẵn của Windows: chỉ ẩn khi người dùng đồng ý, gỡ thì trả lại đúng như cũ.
function Builtin {
    Log '== Ẩn bàn phím Telex, VNI của Windows'
    $was = Get-WinUserLanguageList
    $list = Get-WinUserLanguageList; [void]$list.RemoveAll([Predicate[Microsoft.InternationalSettings.Commands.WinUserLanguage]] { param($x) $x.LanguageTag -like 'vi*' })
    # Tiếng Việt đứng đầu: ẩn, gỡ xong phải còn đứng đầu.
    $list.Insert(0, (New-WinUserLanguageList vi)[0]); $list[0].InputMethodTips.Clear()
    foreach ($k in '{5FB02EC5-0A77-4684-B4FA-DEF8A2195628}', '{591AE943-56BE-48F6-8966-06B43915CC5A}') { $list[0].InputMethodTips.Add("042A:{C2CB2CF0-AF47-413E-9780-8BC3A3C16068}$k") }
    Set-WinUserLanguageList $list -Force; Start-Sleep 1
    $start = { (Get-ItemProperty 'HKCU:\Keyboard Layout\Preload').'1' }
    $before = Langs; $first = & $start; $builtin = 'C2CB2CF0-AF47-413E-9780-8BC3A3C16068'
    Check 'có sẵn hai bàn phím của Windows' (([regex]::Matches($before, $builtin)).Count -eq 2) "$before | '$first'"

    $script:setup = "$in\phimmoc-setup.exe"
    Check 'cài mà không ai đồng ý thì để yên' ((Setup '--install') -eq 0 -and ([regex]::Matches((Langs), $builtin)).Count -eq 2) (Langs)
    $gui = Start-Process $setup -PassThru
    Check 'đánh dấu ô hỏi rồi cài' (Press $gui "Phím Mộc $((Get-Item $setup).VersionInfo.ProductVersion)" 101 -tick -shot 'hoi-an')
    Check 'cài xong' (Press $gui 'Đã cài xong' 8); [void]$gui.WaitForExit(10000)
    $memory = { (Get-ItemProperty 'HKCU:\Software\PhimMoc' -ErrorAction SilentlyContinue).HiddenKeyboards }
    Check 'đã ẩn cả hai, còn Phím Mộc' ((Langs) -notmatch $builtin -and (Langs) -match $clsid) "$(Langs) | nhớ: $(& $memory)"
    Check 'vẫn nằm trên bàn phím Mỹ' ((Layouts) -match '0409042a' -and (Layouts) -notmatch '042a042a') "$(Layouts) | '$(& $start)'"
    $box = RealTyping 'gõ sau khi ẩn' 'an'; [void]$box.CloseMainWindow(); [void]$box.WaitForExit(5000); Start-Sleep 1
    Check 'cài đè: vẫn ẩn, vẫn nhớ' ((Setup '--install') -eq 0 -and (Langs) -notmatch $builtin -and (& $memory) -match $builtin) (Langs)
    RefusedRemoval
    Check 'không xin được quyền: hai bàn phím kia vẫn ẩn' ((Langs) -notmatch $builtin -and (& $memory) -match $builtin) (Langs)
    $script:setup = "$dir\phimmoc-setup.exe"; Check 'gỡ' ((Setup '--uninstall') -eq 0)
    Check 'danh sách bàn phím về đúng như trước khi cài' ((Langs) -eq $before) (Langs)
    Check 'bàn phím lúc đăng nhập về như cũ' ((& $start) -eq $first) "'$(& $start)'"
    Check 'không sót cài đặt' (-not (Test-Path 'HKCU:\Software\PhimMoc'))

    # Gỡ chỉ cài bằng tham số, và người dùng tự thêm lại Telex trong lúc đó.
    $script:setup = "$in\phimmoc-setup.exe"
    Check 'cài lặng lẽ, có tham số ẩn' ((Setup '--install --hide-windows-keyboards') -eq 0 -and (Langs) -notmatch $builtin) (Langs)
    $list = Get-WinUserLanguageList; ($list | Where-Object LanguageTag -like 'vi*').InputMethodTips.Add('042A:{C2CB2CF0-AF47-413E-9780-8BC3A3C16068}{5FB02EC5-0A77-4684-B4FA-DEF8A2195628}')
    Set-WinUserLanguageList $list -Force; Start-Sleep 1
    $script:setup = "$dir\phimmoc-setup.exe"; Check 'gỡ' ((Setup '--uninstall') -eq 0)
    Check 'đủ hai bàn phím, không cái nào lặp' (([regex]::Matches((Langs), $builtin)).Count -eq 2) (Langs)
    Set-WinUserLanguageList $was -Force; Start-Sleep 1
}
# Mọi thứ bộ cài ghi để Windows biết bộ gõ: đăng ký COM cho ứng dụng 64 và 32 bit, đăng ký TSF, tác vụ.
function Registered {
    $keys = "SOFTWARE\Classes\CLSID\$clsid", "SOFTWARE\Classes\WOW6432Node\CLSID\$clsid", "SOFTWARE\Microsoft\CTF\TIP\$clsid"
    $lines = foreach ($k in $keys) {
        foreach ($i in @(Get-Item "Registry::HKLM\$k" -ErrorAction SilentlyContinue) + @(Get-ChildItem "Registry::HKLM\$k" -Recurse -ErrorAction SilentlyContinue)) {
            $i.Name.ToUpper(); foreach ($v in $i.GetValueNames() | Sort-Object) { "  $v = $($i.GetValue($v))" }
        }
    }
    $lines; "$(Export-ScheduledTask PhimMoc -ErrorAction SilentlyContinue)" -split '\r?\n'
}
function StartMenu { @(Get-ChildItem 'C:\ProgramData\Microsoft\Windows\Start Menu\Programs' -Filter '*Phím Mộc.lnk').Count }
# Phím nóng của mục Ô gõ nhanh trong menu Start; người dùng đổi được trong Properties của nó.
$quickLink = 'C:\ProgramData\Microsoft\Windows\Start Menu\Programs\Ô gõ nhanh Phím Mộc.lnk'
# WScript.Shell không lưu được vào tên có chữ "ộ": làm trên bản chép tên không dấu.
function QuickLink { $copy = "$env:TEMP\o-go-nhanh.lnk"; Copy-Item -LiteralPath $quickLink $copy -Force; (New-Object -ComObject WScript.Shell).CreateShortcut($copy) }
function Set-QuickHotkey([string]$keys) { $l = QuickLink; $l.Hotkey = $keys; $l.Save(); Copy-Item "$env:TEMP\o-go-nhanh.lnk" $quickLink -Force }
function AltShift { Chord @(0xA4, 0x38) @(0xA0, 0x2A) }

# Máy ARM64 của GitHub mở sẵn trang chào "Microsoft account" chiếm tiền cảnh; đóng nó thì tới lượt menu Start.
function Close-Welcome {
    Get-Process WWAHost -ErrorAction SilentlyContinue | Stop-Process -Force; Start-Sleep 3
    for ($i = 0; $i -lt 6 -and (Front ([IntPtr]::Zero)) -match 'Windows\.UI\.Core\.CoreWindow'; $i++) {
        [P.U]::keybd_event(0x1B, 1, 0, [IntPtr]::Zero); [P.U]::keybd_event(0x1B, 1, 2, [IntPtr]::Zero); Start-Sleep 2
    }
    Log "      sau khi đóng trang chào: $(Front ([IntPtr]::Zero))"
}

try {
    $script:setup = "$in\phimmoc-setup.exe"
    if ($hosted -and $arm) { Close-Welcome }
    Log "Windows $([Environment]::OSVersion.Version); vcruntime140 có sẵn: $(Test-Path C:\Windows\System32\vcruntime140.dll)"
    $langs0 = Langs; $hot0 = Hotkey; $base0 = Base
    Log "Trước: $langs0 | phím nóng '$hot0'"

    # Thêm ngôn ngữ mới thì Windows hiện thông báo và thông báo đó giành tiền cảnh: tắt đi.
    $push = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\PushNotifications'
    if (-not (Test-Path $push)) { New-Item $push -Force | Out-Null }; Set-ItemProperty $push ToastEnabled 0 -Type DWord
    Log '== Cài'
    # Lần đầu cài bằng giao diện như người dùng; các lần sau cài lặng lẽ (--silent).
    $gui = Start-Process $setup -PassThru; Start-Sleep 2; Shot 'cai-1'
    if (-not (Press $gui "Phím Mộc $((Get-Item $setup).VersionInfo.ProductVersion)" 101)) { throw 'không bấm được nút Cài đặt' }
    Check 'tới trang cài xong' (Press $gui 'Đã cài xong' 104); Shot 'cai-2'
    [void]$gui.WaitForExit(10000); Check 'bộ cài thoát mã 0' ($gui.HasExited -and $gui.ExitCode -eq 0)
    for ($i = 0; $i -lt 20 -and -not ($s = Get-Process phimmoc-settings -ErrorAction SilentlyContinue); $i++) { Start-Sleep -Milliseconds 250 }
    Check 'nút Mở cài đặt mở đúng cửa sổ' ([bool]$s); Start-Sleep 1; $s | ForEach-Object { [void]$_.CloseMainWindow(); [void]$_.WaitForExit(3000) }
    # Bản build trên GitHub chưa có chữ ký.
    $signed = (Get-AuthenticodeSignature $setup).Status -ne 'NotSigned'; Log "      bộ cài có chữ ký: $signed"
    if ($signed) { foreach ($f in "$in\phimmoc-setup.exe", "$dir\phimmoc-setup.exe", "$dir\phimmoc-settings.exe", "$dir\$main\phimmoc_tsf.dll", "$dir\x86\phimmoc_tsf.dll") {
        $sig = Get-AuthenticodeSignature $f; Check "chữ ký số $(Split-Path $f -Leaf)" ($sig.SignerCertificate -and $sig.Status -notin 'NotSigned', 'HashMismatch') "$($sig.Status) $($sig.SignerCertificate.Subject)"
    } }
    Check 'hai mục trong menu Start' ((StartMenu) -eq 2)
    Chord @(0x5B, 0x5B) @(0x5B, 0x5B); Start-Sleep 2; Shot 'menu-start'; Chord @(0x5B, 0x5B) @(0x5B, 0x5B)
    foreach ($a in $main, 'x86') { Check "DLL $a" (Test-Path "$dir\$a\phimmoc_tsf.dll") }
    Check 'cửa sổ cài đặt' (Test-Path "$dir\phimmoc-settings.exe")
    Check 'mục gỡ cài đặt' ((Get-ItemProperty $un -ErrorAction SilentlyContinue).DisplayName -eq 'Phím Mộc')
    Check 'ứng dụng Store đọc được DLL' ((icacls "$dir\$main\phimmoc_tsf.dll" | Out-String) -match 'APPLICATION PACKAGES')
    Check 'phím nóng Ctrl+Shift đã tắt' ((Hotkey) -eq '3')
    $l = Langs; Check 'có Phím Mộc trong danh sách bàn phím' ($l -match $clsid) $l
    # Windows 10 có lúc nạp thừa bàn phím Tiếng Việt gốc: hàng số ra "ăâê" tới khi đăng xuất.
    Check 'Phím Mộc nằm trên bàn phím Mỹ' ((Layouts) -match '0409042a' -and (Layouts) -notmatch '042a042a') "$(Layouts) | '$(Base)'"

    Check 'không khai biểu tượng bộ gõ (tránh hai chữ V cạnh nhau trên khay)' (-not (Get-ChildItem "Registry::HKLM\SOFTWARE\Microsoft\CTF\TIP\$clsid\LanguageProfile" -Recurse | Get-ItemProperty).IconFile)

    Start-Keeper

    Log '== Gõ qua TSF'
    Wait-Keeper
    if (-not (Test-Path "$in\nhanh.txt")) { foreach ($a in $archs) { Typing "e2e $a" $a 100 } }

    Log '== Chỉ còn mỗi Phím Mộc trong danh sách bàn phím'
    OnlyVietnamese

    Log '== Cửa sổ cài đặt, kèm sửa bàn phím bị gỡ và phím nóng bị bật lại'
    $list = Get-WinUserLanguageList; foreach ($x in $list) { [void]$x.InputMethodTips.RemoveAll([Predicate[string]] { param($t) $t -match $clsid }) }
    Set-WinUserLanguageList $list -Force; Remove-ItemProperty 'HKCU:\Keyboard Layout\Toggle' 'Layout Hotkey' -ErrorAction SilentlyContinue
    Check 'đã gỡ khỏi danh sách để thử' ((Langs) -notmatch $clsid) (Langs)
    $r = @(powershell.exe -NoProfile -ExecutionPolicy Bypass -File "$in\settings-ui.ps1" -Exe "$dir\phimmoc-settings.exe" -Clipboard -Repair 2>&1 | ForEach-Object { "$_" })
    Check 'thêm, sửa, xoá, lưu' ($LASTEXITCODE -eq 0) $r[-1]
    Check 'nút Kiểm tra bộ gõ đã sửa được' ((Langs) -match $clsid -and (Hotkey) -eq '3') "$(Langs) | phím nóng '$(Hotkey)'"
    if ($r[-1] -notmatch 'ĐỀU ĐÚNG') { $r | ForEach-Object { Log "      $_" } }
    New-Item 'HKCU:\Software\PhimMoc\Macros' -Force | Out-Null
    Set-ItemProperty 'HKCU:\Software\PhimMoc\Macros' vn 'Việt Nam'

    Log '== Ô gõ nhanh, mở bằng phím nóng Ctrl+Alt+G'
    $r = @(powershell.exe -NoProfile -ExecutionPolicy Bypass -File "$in\quick-ui.ps1" -Exe "$dir\phimmoc-settings.exe" -E2e "$in\e2e-x64.exe" -Hotkey 2>&1 | ForEach-Object { "$_" })
    Check 'gõ, gửi, trả lại bàn phím' ($LASTEXITCODE -eq 0) $r[-1]
    if ($r[-1] -notmatch 'ĐỀU ĐÚNG') { $r | ForEach-Object { Log "      $_" }; Shot 'go-nhanh' }

    # Đang để ENG, và ô mở lên lúc còn nằm sau cửa sổ khác (không dùng phím nóng): Windows 10 từng trả ô về ENG.
    $si = New-Object Diagnostics.ProcessStartInfo "$in\e2e-x64.exe", "host-edit `"$env:TEMP\eng.txt`" eng"
    $si.UseShellExecute = $false; $si.CreateNoWindow = $true; $eng = [Diagnostics.Process]::Start($si); Start-Sleep 2
    $was = @(& "$in\e2e-x64.exe" language PhimMocEditeng 0409); Check 'chuyển được sang ENG' ($LASTEXITCODE -eq 0)
    foreach ($way in @(), @('-Hotkey')) {
        $r = @(powershell.exe -NoProfile -ExecutionPolicy Bypass -File "$in\quick-ui.ps1" -Exe "$dir\phimmoc-settings.exe" -E2e "$in\e2e-x64.exe" @way 2>&1 | ForEach-Object { "$_" })
        Check "ô gõ nhanh khi đang để ENG $way" ($LASTEXITCODE -eq 0) $r[-1]
        if ($r[-1] -notmatch 'ĐỀU ĐÚNG') { $r | ForEach-Object { Log "      $_" } }
    }
    if ("$was" -match '042a') { & "$in\e2e-x64.exe" language PhimMocEditeng 042a | Out-Null }
    [void]$eng.CloseMainWindow(); [void]$eng.WaitForExit(5000)

    # Sandbox không có Notepad: dùng ô nhập Win32 cổ điển (EDIT) trong một tiến trình riêng.
    Log '== Gõ phím thật vào ô nhập cổ điển'
    # Mở ô sau trong khi ô trước còn đó: đóng ô trước thì màn hình nền giành tiền cảnh.
    $edits = @(); $h = [IntPtr]::Zero
    foreach ($a in 'x86', 'x64') {
    $before = $h
    $si = New-Object Diagnostics.ProcessStartInfo "$in\e2e-$a.exe", "host-edit `"$env:TEMP\edit.txt`""
    $si.UseShellExecute = $false; $si.CreateNoWindow = $true
    $edits += [Diagnostics.Process]::Start($si)
    for ($i = 0; $i -lt 40; $i++) {
        Start-Sleep -Milliseconds 500
        $h = [P.U]::FindWindowW('PhimMocEditHost', 'PhimMocEdit')
        if ($h -ne [IntPtr]::Zero -and $h -ne $before) { break }
    }
    if ($h -ne [IntPtr]::Zero) {
        & "$in\e2e-x64.exe" type-window "hwnd:$h" '⌦' 40 keep | Out-Null
        # Cài xong, Alt+Shift phải qua lại được giữa tiếng Anh và Phím Mộc.
        if ($a -eq 'x86') {
            # Windows mở cửa sổ của nó giữa chừng (máy ARM64 của GitHub: wsl.exe): chỉ khi đó mới thử lại, một lần.
            foreach ($try in 1, 2) {
                $seen = @(Lang $h); foreach ($i in 1..6) { AltShift; $seen += (Lang $h) + (Front $h) }
                $bad = @(1..6 | Where-Object { $seen[$_] -eq $seen[$_ - 1] })
                $thief = @($seen -match 'tiền cảnh')
                if (-not $bad -or -not $thief -or $try -eq 2) { break }
                Log "  (Alt+Shift lần $try`: $($thief[0]))"
                & "$in\e2e-x64.exe" type-window "hwnd:$h" '⌦' 40 keep | Out-Null
            }
            Check 'Alt+Shift đổi ngôn ngữ qua lại' ($bad.Count -eq 0) ($seen -join ' -> ')
            if ($bad) { Shot 'alt-shift' }
        }
        for ($i = 0; $i -lt 6 -and (Lang $h) -ne '0409042a'; $i++) {
            & "$in\e2e-x64.exe" type-window "hwnd:$h" '⌦' 10 keep | Out-Null; AltShift
        }
        Check "$a`: ô nhập đang dùng Phím Mộc" ((Lang $h) -eq '0409042a'); Shot "khay-$a"
        foreach ($gap in $(if ($a -eq 'x86') { 40, 8 } else { 8 })) { foreach ($c in @('Vieejt Nam ', 'Việt Nam '), @('chaof ⇄hello⇄ banj ', 'chào hello bạn '), @('dduwowngf, ', 'đường, '), @('mootj⏎hai ', "một`r`nhai "), @('quas←ddi ', 'quđi á'), @('chaofⒶbajn ', 'bạn '), @('xin chaof⇦bajn ', 'xin bạn '), @('nawm 2026 ', 'năm 2026 '), @('VN vn, vn⏎a.vn ', "VIỆT NAM Việt Nam, Việt Nam`r`na.vn "), @('Ddi ddaau? ', 'Đi đâu? '), @('Hwng Yeen tirnh Hwng Yeen ', 'Hưng Yên tỉnh Hưng Yên '), @('aloo baloo ', 'alô balô '), @('cacs CEOs, VIPs ', 'các CEOs, VIPs '), @('DDKKD GDDDT ', 'ĐKKD GDĐT ')) {
            & "$in\e2e-x64.exe" type-window "hwnd:$h" ('⌦' + $c[0]) $gap keep | Out-Null
            $got = Read-Box "$env:TEMP\edit.txt" $c[1]
            Check "$a $gap ms: $($c[0])" ($got -ceq $c[1]) "-> '$got' $(Front $h)"
            if ($got -cne $c[1]) { Log "      $((Get-Content "$env:TEMP\edit.txt.log" -Raw) -replace '^.*KEYDOWN\(2e,1\)', '')" }
        } }
    } else { Check 'mở được ô nhập' $false }
    }

    Log '== Ô mật khẩu: giữ nguyên phím gõ'
    foreach ($kind in 'password', 'scope') {
        $file = "$env:TEMP\$kind.txt"
        $si = New-Object Diagnostics.ProcessStartInfo "$in\e2e-x64.exe", "host-edit `"$file`" $kind"
        $si.UseShellExecute = $false; $si.CreateNoWindow = $true
        $edits += [Diagnostics.Process]::Start($si); Start-Sleep 2
        $h = [P.U]::FindWindowW('PhimMocEditHost', "PhimMocEdit$kind")
        & "$in\e2e-x64.exe" type-window "hwnd:$h" '⌦' 10 keep | Out-Null
        for ($i = 0; $i -lt 3 -and (Lang $h) -ne '0409042a'; $i++) { AltShift }
        $said = & "$in\e2e-x64.exe" type-window "hwnd:$h" 'Vieejtddaaus1 ' 20 keep
        $got = Read-Box $file 'Vieejtddaaus1 '
        Check "ô $kind" ($got -ceq 'Vieejtddaaus1 ' -and (Lang $h) -eq '0409042a') "-> '$got' $(Lang $h) $(Front $h) hwnd=$h $said"
    }
    Log '== Cài đè lúc ứng dụng đang giữ DLL'
    Start-Keeper
    Check 'cài đè thoát mã 0' ((Setup '--install') -eq 0)
    Check 'cài đè đã tắt chương trình chọn bàn phím cũ' (@(Keeper).Count -eq 0); Start-Keeper
    foreach ($a in $main, 'x86') { Check "DLL $a còn nguyên" (Test-Path "$dir\$a\phimmoc_tsf.dll") }
    $p = Pending; Check 'không hẹn xoá nhầm file chính' (-not ($p -match 'phimmoc_tsf\.dll$|phimmoc-setup\.exe$')) "(hẹn: $($p.Count))"
    # Ô nhập đang giữ tiền cảnh: đóng nó thì TSF mới đưa phím cho chương trình thử.
    foreach ($e in $edits) { [void]$e.CloseMainWindow(); [void]$e.WaitForExit(5000) }; Start-Sleep 1
    Wait-Keeper
    Typing 'gõ sau khi cài đè'
    No-Faults
    Check 'không ghi lại bàn phím đã dùng' (-not (Leftovers)) (Leftovers)

    RefusedRemoval

    Log '== Gỡ bằng giao diện, giữ lại gõ tắt, rồi cài lại'
    $script:setup = "$dir\phimmoc-setup.exe"
    $gui = Start-Process $setup '--uninstall' -PassThru
    Check 'bấm Gỡ, giữ lại gõ tắt' (Press $gui 'Gỡ Phím Mộc khỏi máy' 105)
    Check 'gỡ xong thì đóng được' (Press $gui 'Đã gỡ' 8); [void]$gui.WaitForExit(5000)
    Check 'gỡ rồi vẫn còn gõ tắt' ((Get-ItemProperty 'HKCU:\Software\PhimMoc\Macros' -ErrorAction SilentlyContinue).vn -eq 'Việt Nam')
    Check 'gỡ rồi hết đăng ký, phím nóng như cũ' (-not (Test-Path $un) -and (Hotkey) -eq $hot0)
    $script:setup = "$in\phimmoc-setup.exe"; Check 'cài lại' ((Setup '--install') -eq 0)

    Log '== Gỡ bằng chương trình trong Program Files'
    $script:setup = "$dir\phimmoc-setup.exe"
    Check 'mục trong menu Start không bị nhân đôi' ((StartMenu) -eq 2)
    Check 'gỡ thoát mã 0' ((Setup '--uninstall') -eq 0)
    Check 'hết mục gỡ cài đặt' (-not (Test-Path $un))
    Check 'hết chương trình chọn bàn phím và tác vụ' (@(Keeper).Count -eq 0 -and -not (Get-ScheduledTask PhimMoc -ErrorAction SilentlyContinue))
    Check 'hết đăng ký COM' (-not ((Test-Path "Registry::HKLM\SOFTWARE\Classes\CLSID\$clsid") -or (Test-Path "Registry::HKLM\SOFTWARE\Classes\WOW6432Node\CLSID\$clsid")))
    Check 'hết đăng ký TSF' (-not (Test-Path "Registry::HKLM\SOFTWARE\Microsoft\CTF\TIP\$clsid")) ((Get-ChildItem "Registry::HKLM\SOFTWARE\Microsoft\CTF\TIP\$clsid" -Recurse -ErrorAction SilentlyContinue | ForEach-Object PSChildName) -join ', ')
    Check 'hết mục trong menu Start' ((StartMenu) -eq 0)
    Check 'hết cài đặt' (-not (Test-Path 'HKCU:\Software\PhimMoc'))
    Check 'phím nóng trả lại như cũ' ((Hotkey) -eq $hot0) "'$(Hotkey)'"
    $l = Langs; Check 'hết Phím Mộc trong danh sách bàn phím' ($l -notmatch $clsid) $l
    # Còn bàn phím Tiếng Việt khác (Telex của Windows) thì bàn phím nền là của nó.
    $want = if ($l -match '042A:\{') { '00000409' } else { $base0 }
    Check 'bàn phím nền: chỉ còn khi có bàn phím khác cần' ((Base) -eq $want) "'$(Base)' (trước khi cài: '$base0')"
    Check 'Tiếng Việt không còn mặc định là Phím Mộc' ((ViDefault) -ne $clsid) (ViDefault)
    $left = @(Get-ChildItem $dir -Recurse -File -ErrorAction SilentlyContinue | ForEach-Object { $_.FullName })
    Check 'chỉ còn file cũ chờ xoá' (-not ($left -notmatch '\.old-')) ($left -join ', ')

    BrokenRemovals
    Builtin

    Log '== Cài lại ngay sau khi gỡ (chưa khởi động lại), máy đã có sẵn Tiếng Việt với bàn phím khác'
    $list = Get-WinUserLanguageList; $list.Add('vi'); Set-WinUserLanguageList $list -Force; Start-Sleep 1
    Log "      $(Langs) | mặc định của Tiếng Việt: '$(ViDefault)'"
    $script:setup = "$in\phimmoc-setup.exe"
    Check 'cài lại thoát mã 0' ((Setup '--install') -eq 0)
    Check 'không hẹn xoá nhầm file chính' (-not ((Pending) -match 'phimmoc_tsf\.dll$|phimmoc-setup\.exe$'))
    Check 'Phím Mộc là mặc định của Tiếng Việt' ((ViDefault) -eq $clsid) "$(ViDefault) | $(Langs)"
    $last = RealTyping 'gõ phím thật sau khi cài lại' 'lai'
    [void]$last.CloseMainWindow(); [void]$last.WaitForExit(5000); Start-Sleep 1
    Typing 'gõ sau khi cài lại'

    # Bộ cài tới 2.2.1 không nhận máy ARM64: không có bản cũ nào để nâng cấp.
    $previous = Get-Item "$in\phimmoc-cu.exe" -ErrorAction SilentlyContinue
    if ($previous -and $arm -and [version]$previous.VersionInfo.ProductVersion -le [version]'2.2.1') { Log "== Bản cũ $($previous.VersionInfo.ProductVersion) không có cho máy ARM64: bỏ qua phần nâng cấp"; $previous = $null }
    if ($previous) {
        $version = { (Get-ItemProperty $un -ErrorAction SilentlyContinue).DisplayVersion }
        Log "== Nâng cấp từ bản đang phát hành ($((Get-Item "$in\phimmoc-cu.exe").VersionInfo.ProductVersion)), ứng dụng đang mở"
        $mineNow = Registered
        Check 'gỡ để cài bản cũ' ((Setup '--uninstall') -eq 0)
        $script:setup = "$in\phimmoc-cu.exe"; Check 'cài bản cũ' ((Setup '--install') -eq 0) (& $version)
        # Bản tới 2.3.0 đăng ký bằng regsvr32, tạo tác vụ bằng schtasks: cách mới phải ghi ra đúng như vậy.
        $diff = @(Compare-Object (Registered) $mineNow | ForEach-Object { "$($_.SideIndicator) $("$($_.InputObject)".Trim())" })
        Check 'đăng ký và tác vụ giống hệt bản cũ' ($mineNow.Count -gt 20 -and -not $diff) ($diff -join ' | ')
        $first = RealTyping 'gõ bằng bản cũ' 'cu' -old
        Set-ItemProperty 'HKCU:\Software\PhimMoc\Macros' ko 'không'; Start-Keeper; Start-Sleep 2; Log "      bản cũ ghi: $(Leftovers)"
        $script:setup = "$in\phimmoc-setup.exe"; Check 'nâng cấp thoát mã 0' ((Setup '--install') -eq 0) (& $version)
        Check 'đúng phiên bản mới' ((& $version) -eq (Get-Item $setup).VersionInfo.ProductVersion)
        Check 'còn nguyên gõ tắt' ((Get-ItemProperty 'HKCU:\Software\PhimMoc\Macros').ko -eq 'không')
        Check 'xoá những gì bản cũ ghi để nhớ bàn phím' (-not (Leftovers)) (Leftovers)
        $second = RealTyping 'ứng dụng mở sau khi nâng cấp: gõ được ngay' 'moi'
        $file = "$env:TEMP\cu.txt"; $h = [P.U]::FindWindowW('PhimMocEditHost', 'PhimMocEditcu')
        & "$in\e2e-x64.exe" type-window "hwnd:$h" '⌦chaof ' 20 keep | Out-Null
        $got = Read-Box $file 'chào '; Check 'ứng dụng mở từ trước: vẫn gõ được' ($got -clike '*chào ') "-> '$got' $(Lang $h) $(Front $h)"
        foreach ($b in $first, $second) { [void]$b.CloseMainWindow(); [void]$b.WaitForExit(5000) }
        No-Faults

        Log '== Quay về bản cũ rồi nâng cấp lại'
        # 858: Ctrl+Alt+Z, bản 2.1.0 chưa biết kiểu phím này.
        $mine = { $s = Get-ItemProperty 'HKCU:\Software\PhimMoc'; "$($s.ToggleKey) $((Get-ItemProperty 'HKCU:\Software\PhimMoc\Macros').ko)" }
        Set-ItemProperty 'HKCU:\Software\PhimMoc' ToggleKey 858 -Type DWord
        $script:setup = "$in\phimmoc-cu.exe"; Check 'cài bản cũ đè lên bản mới' ((Setup '--install') -eq 0) (& $version)
        Check 'đúng phiên bản cũ' ((& $version) -eq (Get-Item $setup).VersionInfo.ProductVersion)
        $old = RealTyping 'gõ bằng bản cũ sau khi quay về' 've' -old
        [void]$old.CloseMainWindow(); [void]$old.WaitForExit(5000)
        Check 'bản cũ để yên phím tắt và gõ tắt' ((& $mine) -eq '858 không') (& $mine)
        $script:setup = "$in\phimmoc-setup.exe"; Check 'nâng cấp lại' ((Setup '--install') -eq 0) (& $version)
        Check 'còn nguyên phím tắt và gõ tắt' ((& $mine) -eq '858 không') (& $mine)
        Set-ItemProperty 'HKCU:\Software\PhimMoc' ToggleKey 0 -Type DWord
        $again = RealTyping 'gõ sau khi nâng cấp lại' 'lai2'
        [void]$again.CloseMainWindow(); [void]$again.WaitForExit(5000)
        No-Faults
    }
} catch { Log "LỖI: $_ $($_.ScriptStackTrace)"; $failed++ }
if ($failed) { Log "THẤT BẠI: $failed mục sai" } else { Log 'SANDBOX ĐỀU ĐÚNG ✔' }
Set-Content "$out\done.txt" $failed
if ($hosted) { exit [int]($failed -ne 0) }
Start-Sleep 2
if (-not (Test-Path "$in\giu-mo.txt")) { shutdown.exe /s /t 0 }
