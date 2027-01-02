# Bấm chuột phải nút V trên taskbar khi đang gõ dở một từ trong ô kiểu cũ (không biết phóng to màn hình):
# menu phải hiện đúng chỗ con trỏ, không tự chọn mục nào, và từ đang gõ vẫn vào đủ ô nhập. Rồi bấm đúp nút ấy
# để chữa câu gõ sai chế độ.
# Cần tiền cảnh khoảng 15 giây, đừng đụng chuột và bàn phím.
# Cách chạy: .\scripts\khay.ps1 [-E2e phimmoc-e2e.exe]
param([string]$E2e = 'target\x86_64-pc-windows-msvc\release\phimmoc-e2e.exe')
$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = [Text.Encoding]::UTF8
Set-Location (Split-Path $PSScriptRoot -Parent)
Add-Type -Namespace PK -Name W -MemberDefinition @'
[DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
[DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindowW(string c, string t);
[DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out R r);
[DllImport("user32.dll")] public static extern bool GetCursorPos(out P p);
public struct R { public int a, b, c, d; }
public struct P { public int x, y; }
'@
[void][PK.W]::SetProcessDPIAware()
$z = [IntPtr]::Zero; $none = [NullString]::Value; $failed = 0
$config = 'HKCU:\Software\PhimMoc\Config'
$exe = (Resolve-Path $E2e).Path
$file = Join-Path $env:TEMP "phimmoc-khay-$PID"
function Check([string]$name, $got, $want) {
    if ("$got" -ceq "$want") { Write-Host "  đúng: $name" } else { Write-Host "  SAI : $name -> '$got' (cần '$want')"; $script:failed++ }
}
function Method { "$((Get-ItemProperty $config -ErrorAction SilentlyContinue).InputMethod)" }
function Start-Quiet([string]$arguments) {
    $si = New-Object Diagnostics.ProcessStartInfo $exe, $arguments
    $si.UseShellExecute = $false; $si.CreateNoWindow = $true; $si.RedirectStandardError = $true
    [Diagnostics.Process]::Start($si)
}
$before = Method
& "$PSScriptRoot\dll-thu.ps1"
$edit = Start-Quiet "host-edit `"$file.txt`" khay"
try {
    $h = $z
    for ($i = 0; $i -lt 60 -and $h -eq $z; $i++) { Start-Sleep -Milliseconds 100; $h = [PK.W]::FindWindowW('PhimMocEditHost', 'PhimMocEditkhay') }
    if ($h -eq $z) { throw 'Không mở được ô nhập' }
    # Máy của GitHub đang để bàn phím tiếng Anh.
    & $exe language PhimMocEditkhay 042a | Out-Null
    & $exe type-window "hwnd:$h" 'vieetj' 20 keep | Out-Null
    $click = Start-Quiet "tray-menu `"$file.bmp`" hwnd:$h"
    $r = $null
    while (-not $click.HasExited) {
        $menu = [PK.W]::FindWindowW('#32768', $none)
        if ($menu -ne $z -and -not $r) {
            Start-Sleep -Milliseconds 300
            $r = New-Object PK.W+R; $p = New-Object PK.W+P
            [void][PK.W]::GetWindowRect($menu, [ref]$r); [void][PK.W]::GetCursorPos([ref]$p)
        }
        Start-Sleep -Milliseconds 30
    }
    Check 'thấy nút V và bấm được' $click.ExitCode 0
    Check 'menu ở lại chờ chọn' ($null -ne $r) $true
    # Sát mép phải màn hình thì Windows đẩy menu sang trái cho vừa.
    Add-Type -AssemblyName System.Windows.Forms; $right = [Windows.Forms.Screen]::PrimaryScreen.Bounds.Right
    if ($r) { Check 'menu nằm ngay trên con trỏ' "$($r.a),$($r.d)" "$([Math]::Min($p.x, $right - ($r.c - $r.a))),$($p.y)" }
    Check 'không tự đổi kiểu gõ' (Method) $before
    Check 'từ đang gõ vào đủ ô' ([IO.File]::ReadAllText("$file.txt")) 'việt'
    # Bấm trái nút V/E: một lần là đổi chế độ, bấm đúp là chữa câu vừa gõ.
    function Press([string]$keys, [int]$clicks) {
        if ($keys) { & $exe type-window "hwnd:$h" $keys 20 keep | Out-Null }
        & $exe tray-menu "$file.bmp" "hwnd:$h" ('◉' * $clicks) | Out-Null
        if ($LASTEXITCODE) { Write-Host '  SAI : không bấm được nút V/E'; $script:failed++ }
        Start-Sleep -Milliseconds 300
        [IO.File]::ReadAllText("$file.txt")
    }
    Check 'bấm đúp nút V: chữa từ tiếng Anh' (Press '⌦guwri em cais list' 2) 'gửi em cái list'
    Check 'bấm đúp lần nữa: trả lại như cũ' (Press '' 2) 'gửi em cái lít'
    [void](Press '⌦' 1)
    Check 'bấm đúp nút E: chữa câu Việt' (Press 'hoom nay ddi hocj' 2) 'hôm nay đi học'
    & $exe type-window "hwnd:$h" ' nhes ' 20 keep | Out-Null; Start-Sleep -Milliseconds 300
    Check 'chữa xong gõ tiếp bằng V' ([IO.File]::ReadAllText("$file.txt")) 'hôm nay đi học nhé '
} finally {
    if (-not $edit.HasExited) { $edit.Kill() }
    & "$PSScriptRoot\dll-thu.ps1" -Off
    if ((Method) -ne $before -and $before) { Set-ItemProperty $config InputMethod ([int]$before) }
    Remove-Item "$file.txt", "$file.txt.log", "$file.bmp" -ErrorAction SilentlyContinue
}
Write-Host "$failed ca sai"
exit [int]($failed -gt 0)
