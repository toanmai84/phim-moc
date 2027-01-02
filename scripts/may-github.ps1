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
Get-Process WWAHost -ErrorAction SilentlyContinue | Stop-Process -Force
Write-Host "Đã chặn wsl.exe bằng $stub"
exit 0
