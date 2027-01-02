# Chạy TRÊN MÁY DÙNG MỘT LẦN của GitHub Actions, trước mọi bài gõ phím thật: không cho cửa sổ nào của chính máy đó nhảy ra
# giành tiền cảnh. Máy Windows 11 ARM cứ 30 giây lại mở `wsl.exe --update` trong một cửa sổ Terminal, và mở sẵn trang chào
# "Microsoft account"; bài thử nào đang gõ dở lúc đó là sai oan.
$ErrorActionPreference = 'Continue'
if ($env:GITHUB_ACTIONS -ne 'true' -or $env:RUNNER_ENVIRONMENT -ne 'github-hosted') { Write-Host 'Chỉ chạy trên máy của GitHub Actions.'; exit 2 }
# Windows chạy chương trình này thay cho wsl.exe; gọi không có tham số nó hiểu thì nó thoát ngay, không mở cửa sổ nào.
$stub = @("$env:SystemRoot\System32\systray.exe", "$env:SystemRoot\System32\svchost.exe") | Where-Object { Test-Path $_ } | Select-Object -First 1
$key = 'HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Image File Execution Options\wsl.exe'
New-Item $key -Force | Out-Null; Set-ItemProperty $key Debugger $stub
foreach ($p in Get-CimInstance Win32_Process -Filter "Name='wsl.exe'") {
    $up = Get-CimInstance Win32_Process -Filter "ProcessId=$($p.ParentProcessId)"
    Write-Host "wsl.exe đang chạy: $($p.CommandLine) (do $($up.Name) $($up.CommandLine) mở)"
    Stop-Process -Id $p.ProcessId -Force -ErrorAction SilentlyContinue
}
$push = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\PushNotifications'
if (-not (Test-Path $push)) { New-Item $push -Force | Out-Null }; Set-ItemProperty $push ToastEnabled 0 -Type DWord
Get-Process WWAHost -ErrorAction SilentlyContinue | Stop-Process -Force; Start-Sleep 3
# Đóng trang chào thì tới lượt menu Start hiện ra, và nó không nhường tiền cảnh cho cửa sổ nào: bấm Esc cho nó đóng.
Add-Type -Namespace M -Name U -MemberDefinition @'
[DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
[DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetClassNameW(IntPtr h, System.Text.StringBuilder s, int n);
[DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetWindowTextW(IntPtr h, System.Text.StringBuilder s, int n);
[DllImport("user32.dll")] public static extern void keybd_event(byte vk, byte scan, int flags, IntPtr extra);
public static string Front() {
    var c = new System.Text.StringBuilder(200); var t = new System.Text.StringBuilder(200); var h = GetForegroundWindow();
    GetClassNameW(h, c, 200); GetWindowTextW(h, t, 200); return c + " '" + t + "'";
}
'@
for ($i = 0; $i -lt 6 -and [M.U]::Front() -match 'Windows\.UI\.Core\.CoreWindow'; $i++) {
    Write-Host "Đang chiếm tiền cảnh: $([M.U]::Front())"
    [M.U]::keybd_event(0x1B, 1, 0, [IntPtr]::Zero); [M.U]::keybd_event(0x1B, 1, 2, [IntPtr]::Zero); Start-Sleep 2
}
Write-Host "Cửa sổ ở tiền cảnh: $([M.U]::Front())"
Write-Host "Đã chặn wsl.exe bằng $stub"
exit 0
