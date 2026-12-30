# Thử ô gõ nhanh: mở một ô nhập của bộ kiểm thử, mở ô gõ nhanh trên nó, gõ, Enter, rồi xem chữ có
# sang đúng ô kia và bàn phím có trở lại như cũ không. Cần tiền cảnh khoảng 30 giây.
# Cách chạy: .\scripts\quick-ui.ps1 [-Exe phimmoc-settings.exe] [-E2e phimmoc-e2e.exe] [-Hotkey]
# -Hotkey: mở bằng phím nóng Ctrl+Alt+G của lối tắt trong Start thay vì chạy thẳng.
param([string]$Exe = 'dist\phimmoc-settings.exe', [string]$E2e = 'target\x86_64-pc-windows-msvc\release\phimmoc-e2e.exe', [switch]$Hotkey, [string]$Shot = '')
$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = [Text.Encoding]::UTF8
Add-Type -Namespace PQ -Name W -MemberDefinition @'
[DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
[DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindowW(string c, string t);
[DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
[DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
[DllImport("user32.dll")] public static extern IntPtr GetDlgItem(IntPtr h, int id);
[DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr SendDlgItemMessageW(IntPtr h, int id, uint m, IntPtr w, System.Text.StringBuilder l);
[DllImport("user32.dll")] public static extern void keybd_event(byte k, byte s, uint f, IntPtr e);
[DllImport("user32.dll")] public static extern IntPtr GetKeyboardLayout(uint t);
[DllImport("user32.dll")] public static extern int GetKeyboardLayoutList(int n, IntPtr[] l);
[DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, IntPtr p);
[DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out R r);
public struct R { public int a, b, c, d; }
'@
[void][PQ.W]::SetProcessDPIAware()
$z = [IntPtr]::Zero; $failed = 0
function Check([string]$name, $got, $want) {
    if ("$got" -ceq "$want") { Write-Host "  đúng: $name" } else { Write-Host "  SAI : $name -> '$got' (cần '$want')"; $script:failed++ }
}
function Lang($h) { '{0:x8}' -f ([PQ.W]::GetKeyboardLayout([PQ.W]::GetWindowThreadProcessId($h, $z)).ToInt64() -band 0xffffffffL) }
function Wait-Until([scriptblock]$done) { for ($i = 0; $i -lt 60; $i++) { if (& $done) { return $true }; Start-Sleep -Milliseconds 100 }; $false }
function Open-Quick {
    if ($Hotkey) {
        foreach ($k in @(0x11, 0), @(0x12, 0), @(0x47, 0), @(0x47, 2), @(0x12, 2), @(0x11, 2)) { [PQ.W]::keybd_event($k[0], 0, $k[1], $z); Start-Sleep -Milliseconds 40 }
    } else { Start-Process $Exe '--quick' }
    [void](Wait-Until { $h = [PQ.W]::FindWindowW('PhimMocQuick', [NullString]::Value); $h -ne $z -and [PQ.W]::GetForegroundWindow() -eq $h })
    $h = [PQ.W]::FindWindowW('PhimMocQuick', [NullString]::Value)
    # Script chạy nền lâu thì Windows không cho cửa sổ nó mở lên trước. Người dùng mở bằng phím nóng hay
    # menu thì luôn được, nên với -Hotkey không giúp: ô không lên là lỗi thật.
    if (-not $Hotkey -and $h -ne $z -and [PQ.W]::GetForegroundWindow() -ne $h) {
        Write-Host '  (Windows không cho script đưa ô lên trước, đưa lên giúp)'
        & $E2e type-window "hwnd:$h" 'Ⓤ' 20 keep | Out-Null
    }
    Start-Sleep -Milliseconds 300; $h
}
$file = Join-Path $env:TEMP "phimmoc-quick-$PID.txt"; $file2 = "$file.2"
$edits = foreach ($o in @($file, 'nhanh'), @($file2, 'hai')) {
    $si = New-Object Diagnostics.ProcessStartInfo (Resolve-Path $E2e).Path, "host-edit `"$($o[0])`" $($o[1])"
    $si.UseShellExecute = $false; $si.CreateNoWindow = $true
    [Diagnostics.Process]::Start($si)
}
function Text($f) { for ($i = 0; (Test-Path $f) -and $i -lt 20; $i++) { try { return [IO.File]::ReadAllText($f) } catch { Start-Sleep -Milliseconds 20 } } }
# Các ô nằm trong khung cuộn của cửa sổ (bản 2.1.0 trở về trước thì nằm ngay trong cửa sổ).
function Inside($q) { $in = [PQ.W]::GetDlgItem($q, 161); if ($in -ne $z) { $in } else { $q } }
function Note($q) { $t = New-Object Text.StringBuilder 300; [void][PQ.W]::SendDlgItemMessageW((Inside $q), 301, 0xD, [IntPtr]300, $t); "$t" }
# Người dùng mở cửa sổ khác giữa bài thử thì ô gõ nhanh nhắm sang cửa sổ đó: dừng ngay, không được
# gửi chữ thử vào ứng dụng của họ.
function Guard($q) { if ((Note $q) -notmatch 'PhimMocEdit(nhanh|hai)”') { throw 'Có cửa sổ khác chen vào giữa bài thử, đã dừng. Chạy lại lúc không dùng máy.' } }
function Submit($q, $text) {
    & $E2e type-window "hwnd:$q" $text 20 keep | Out-Null; Guard $q
    & $E2e type-window "hwnd:$q" '⏎' 20 keep | Out-Null
}
function Closed { [void](Wait-Until { [PQ.W]::FindWindowW('PhimMocQuick', [NullString]::Value) -eq $z }); Start-Sleep -Milliseconds 500 }
try {
    if (-not (Wait-Until { [PQ.W]::FindWindowW('PhimMocEditHost', 'PhimMocEditnhanh') -ne $z -and [PQ.W]::FindWindowW('PhimMocEditHost', 'PhimMocEdithai') -ne $z })) { throw 'Không mở được ô nhập' }
    $h2 = [PQ.W]::FindWindowW('PhimMocEditHost', 'PhimMocEdithai')
    $h = [PQ.W]::FindWindowW('PhimMocEditHost', 'PhimMocEditnhanh')
    # Cửa sổ thứ hai có thể tự lên trước trễ một nhịp sau khi hiện: cho nó lên trước xong rồi mới về cửa sổ đầu.
    & $E2e type-window "hwnd:$h2" 'Ⓤ' 20 keep | Out-Null
    & $E2e type-window "hwnd:$h" '⌦' 20 keep | Out-Null; Start-Sleep -Milliseconds 500
    if ([PQ.W]::GetForegroundWindow() -ne $h) { throw 'Cửa sổ thử không giữ được tiền cảnh, đã dừng.' }
    $lang = Lang $h; $layouts = [PQ.W]::GetKeyboardLayoutList(0, $null)
    # Mở lần đầu Explorer có thể cần vài giây mới nhận phím nóng của lối tắt vừa tạo.
    for ($i = 0; $i -lt 10; $i++) { $q = Open-Quick; if ($q -ne $z -or -not $Hotkey) { break }; Start-Sleep 1 }
    Check 'ô gõ nhanh mở lên' ($q -ne $z) 'True'
    if ($q -eq $z) { throw 'không mở được ô gõ nhanh' }
    Check 'ô nhắm đúng cửa sổ đang dùng' (Note $q) 'Enter: gửi vào “PhimMocEditnhanh”.  Esc: đóng.'
    if ($Shot) {
        Add-Type -AssemblyName System.Drawing; $r = New-Object PQ.W+R; [void][PQ.W]::GetWindowRect($q, [ref]$r)
        $b = New-Object Drawing.Bitmap ($r.c - $r.a), ($r.d - $r.b); [Drawing.Graphics]::FromImage($b).CopyFromScreen($r.a, $r.b, 0, 0, $b.Size); $b.Save($Shot)
    }
    Submit $q 'chaof ddoongf ddooij, 5 phuts nuwxa'
    [void](Wait-Until { [PQ.W]::FindWindowW('PhimMocQuick', [NullString]::Value) -eq $z }); Start-Sleep -Milliseconds 500
    Check 'Enter gửi chữ sang ô kia' ([IO.File]::ReadAllText($file)) 'chào đồng đội, 5 phút nữa'
    Check 'trở lại cửa sổ cũ' ([PQ.W]::GetForegroundWindow() -eq $h) 'True'
    Check 'bàn phím của cửa sổ cũ không đổi' (Lang $h) $lang
    $q = Open-Quick; & $E2e type-window "hwnd:$q" 'thooi⎋⎋' 20 keep | Out-Null
    [void](Wait-Until { [PQ.W]::FindWindowW('PhimMocQuick', [NullString]::Value) -eq $z }); Start-Sleep -Milliseconds 500
    Check 'Esc thì không gửi gì' ([IO.File]::ReadAllText($file)) 'chào đồng đội, 5 phút nữa'
    Check 'Esc cũng trả lại bàn phím' (Lang $h) $lang
    # Tới bản 0.2.13, ô này nạp thêm bàn phím Tiếng Việt gốc: Win+Space có mục VIE không gõ được dấu.
    Check 'không thêm bàn phím nào vào Win+Space' ([PQ.W]::GetKeyboardLayoutList(0, $null)) $layouts

    # 'Ⓤ' đứng một mình: chỉ đưa cửa sổ lên trước, không bấm phím nào.
    # Ô còn mở mà người dùng sang cửa sổ khác rồi mở lại: chữ phải tới cửa sổ mới, chữ đang gõ dở còn nguyên.
    $q = Open-Quick; & $E2e type-window "hwnd:$q" 'gowri ' 20 keep | Out-Null
    & $E2e type-window "hwnd:$h2" '⌦' 20 keep | Out-Null
    Check 'ô báo sẽ gửi vào cửa sổ vừa dùng' (Note $q) 'Enter: gửi vào “PhimMocEdithai”.  Esc: đóng.'
    $q2 = Open-Quick; Check 'mở lại vẫn là ô cũ' ($q2 -eq $q) 'True'
    Check 'mở lại thì ô vẫn báo đúng cửa sổ' (Note $q) 'Enter: gửi vào “PhimMocEdithai”.  Esc: đóng.'
    Submit $q 'sang ddaay'; Closed
    Check 'mở lại ở cửa sổ khác thì gửi vào cửa sổ đó' (Text $file2) 'gởi sang đây'
    Check 'cửa sổ đầu không bị gõ nhầm' (Text $file) 'chào đồng đội, 5 phút nữa'

    # Sang cửa sổ khác rồi quay lại ô bằng Alt+Tab.
    $q = Open-Quick; & $E2e type-window "hwnd:$h" 'Ⓤ' 20 keep | Out-Null
    foreach ($k in @(0x12, 0), @(0x09, 0), @(0x09, 2), @(0x12, 2)) { [PQ.W]::keybd_event($k[0], 0, $k[1], $z); Start-Sleep -Milliseconds 300 }
    Check 'Alt+Tab về lại ô' (Wait-Until { [PQ.W]::GetForegroundWindow() -eq $q }) 'True'
    Submit $q ' nhes'; Closed
    Check 'về bằng Alt+Tab thì cũng gửi vào cửa sổ vừa dùng' (Text $file) 'chào đồng đội, 5 phút nữa nhé'
    & $E2e type-window "hwnd:$h2" 'Ⓤ' 20 keep | Out-Null

    # Ứng dụng nhận chữ dùng font cũ. Mở bằng phím nóng thì Explorer chạy ô, không theo cài đặt riêng của bài thử.
    if (-not $Hotkey) {
        $own = "Software\PhimMocThu-nhanh-$PID"; New-Item "HKCU:\$own\Output" -Force | Out-Null
        Set-ItemProperty "HKCU:\$own\Output" -Name (Split-Path $E2e -Leaf).ToLower() -Value 3 -Type DWord
        & $E2e type-window "hwnd:$h2" '⌦' 20 keep | Out-Null
        $env:PHIMMOC_SETTINGS_KEY = $own
        try { $q = Open-Quick; Submit $q 'chaof banj'; Closed } finally { $env:PHIMMOC_SETTINGS_KEY = $null; Remove-Item "HKCU:\$own" -Recurse }
        Check 'ứng dụng dùng bảng mã VNI thì gửi chữ VNI' (Text $file2) 'chaøo baïn'
    }

    # Đang gửi một đoạn dài mà cửa sổ khác lên trước: dừng lại, phần chưa gửi còn trong ô.
    $long = 'abcdefgh ' * 200
    # Có lúc chen vào không kịp, cả đoạn đã sang đủ rồi ô mới đóng: khi đó gửi lại từ đầu.
    foreach ($try in 1..5) {
        & $E2e type-window "hwnd:$h2" '⌦' 20 keep | Out-Null; [void](Wait-Until { -not (Text $file2) })
        $q = Open-Quick; [void][PQ.W]::SendDlgItemMessageW((Inside $q), 300, 0xC, $z, (New-Object Text.StringBuilder $long))
        Guard $q; if ([PQ.W]::GetForegroundWindow() -ne $q) { throw 'Ô gõ nhanh mất tiền cảnh, đã dừng.' }
        foreach ($k in @(0x0D, 0), @(0x0D, 2)) { [PQ.W]::keybd_event($k[0], 0, $k[1], $z); Start-Sleep -Milliseconds 40 }
        [void](Wait-Until { (Text $file2).Length -gt 60 })
        & $E2e type-window "hwnd:$h" 'Ⓤ' 20 keep | Out-Null; $cut = [PQ.W]::GetForegroundWindow() -eq $h
        $dlg = Wait-Until { [PQ.W]::IsWindowVisible($q) }; Start-Sleep -Milliseconds 500
        if ($dlg -or $cut -and (Text $file2) -cne $long) { break }
        # Windows không cho cửa sổ kia lên trước: chưa ai chen ngang cả, đợi gửi nốt.
        Closed; Write-Host "  (lần $try`: chưa chen ngang được, thử lại)"
    }
    Check 'bị chen ngang thì hiện lại ô' $dlg 'True'
    $line = New-Object Text.StringBuilder 2000; [void][PQ.W]::SendDlgItemMessageW((Inside $q), 300, 0xD, [IntPtr]2000, $line)
    # Ba đoạn 8 chữ gửi sau cùng được giữ lại, nên có thể trùng nhưng không được mất chữ nào.
    $sent = "$(Text $file2)".Length; $twice = $sent + $line.Length - $long.Length
    Check 'phần còn lại là đoạn cuối của câu' ($line.Length -gt 0 -and $long.EndsWith("$line")) 'True'
    Check "không mất chữ, trùng tối đa 24 (trùng $twice)" ($twice -ge 0 -and $twice -le 24) 'True'
    Check 'không gõ nhầm vào cửa sổ chen ngang' (Text $file) 'chào đồng đội, 5 phút nữa nhé'
} finally {
    foreach ($p in Get-Process phimmoc-settings -ErrorAction SilentlyContinue) { if ($p.MainWindowHandle -eq $q -and $q -ne $z) { $p.Kill() } }
    foreach ($edit in $edits) { if (-not $edit.HasExited) { [void]$edit.CloseMainWindow(); if (-not $edit.WaitForExit(3000)) { $edit.Kill() } } }
    Remove-Item $file, "$file.log", $file2, "$file2.log" -ErrorAction SilentlyContinue
}
if ($failed) { Write-Host "THẤT BẠI: $failed mục sai"; exit 1 }
Write-Host 'Ô GÕ NHANH ĐỀU ĐÚNG ✔'
