# Thử bộ cài trên Windows sạch trong Windows Sandbox: cài, gõ, cài đè, gỡ, cài lại.
# Sandbox không có mạng; chỉ thấy bản sao của bộ cài và chương trình thử (chỉ đọc) cùng một
# thư mục nhận kết quả. Mã nguồn không được chia sẻ vào. Xong thì Sandbox tự tắt.
# Cách chạy: .\scripts\sandbox.ps1 [-NoBuild] [-Keep] [-Quick]
# -Keep: không tắt Sandbox khi xong. -Quick: bỏ phần gõ qua TSF, chỉ cài, gõ phím thật và gỡ.
param([switch]$NoBuild, [switch]$Keep, [switch]$Quick, [int]$TimeoutSec = 420, [string]$Inside = 'scripts\sandbox-inside.ps1')
$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = [Text.Encoding]::UTF8
Set-Location (Split-Path $PSScriptRoot -Parent)
if (Get-Process WindowsSandbox*, vmmemWindowsSandbox -ErrorAction SilentlyContinue) { Write-Host 'Đang có Windows Sandbox mở: đóng nó trước đã.'; exit 2 }
# Màn hình của máy đang vẽ chậm (bình thường một khung hình khoảng 16 ms) thì đừng chạy thêm gì nặng.
Add-Type -Namespace PM -Name Frame -MemberDefinition '[DllImport("dwmapi.dll")] public static extern int DwmFlush();'
$frame = [Diagnostics.Stopwatch]::StartNew(); [void][PM.Frame]::DwmFlush()
if ($frame.ElapsedMilliseconds -gt 500) { Write-Host "Windows đang vẽ màn hình rất chậm ($($frame.ElapsedMilliseconds) ms một khung hình): không mở Sandbox lúc này."; exit 2 }
if (-not $NoBuild) { & .\scripts\build-setup.ps1; if ($LASTEXITCODE -ne 0) { exit 1 } }

$root = Join-Path (Get-Location) 'target\sandbox'
$in = Join-Path $root 'in'; $out = Join-Path $root 'out'
New-Item -ItemType Directory -Force $in, $out | Out-Null
Get-ChildItem $out -File | Remove-Item
Copy-Item dist\phimmoc-setup.exe $in
Copy-Item $Inside "$in\sandbox-inside.ps1"
Copy-Item scripts\settings-ui.ps1, scripts\quick-ui.ps1 $in
Copy-Item target\x86_64-pc-windows-msvc\release\phimmoc-e2e.exe "$in\e2e-x64.exe"
Copy-Item target\i686-pc-windows-msvc\release\phimmoc-e2e.exe "$in\e2e-x86.exe"
Remove-Item "$in\giu-mo.txt", "$in\nhanh.txt" -ErrorAction SilentlyContinue
if ($Quick) { Set-Content "$in\nhanh.txt" '' }
if ($Keep) { Set-Content "$in\giu-mo.txt" '' }
$wsb = Join-Path $root 'phimmoc.wsb'
@"
<Configuration>
  <!-- Không dùng chung card đồ hoạ với máy thật: tránh làm nghẽn màn hình của người dùng. -->
  <VGpu>Disable</VGpu>
  <Networking>Disable</Networking>
  <ClipboardRedirection>Disable</ClipboardRedirection>
  <AudioInput>Disable</AudioInput>
  <PrinterRedirection>Disable</PrinterRedirection>
  <MappedFolders>
    <MappedFolder><HostFolder>$in</HostFolder><SandboxFolder>C:\phimmoc-in</SandboxFolder><ReadOnly>true</ReadOnly></MappedFolder>
    <MappedFolder><HostFolder>$out</HostFolder><SandboxFolder>C:\phimmoc-out</SandboxFolder><ReadOnly>false</ReadOnly></MappedFolder>
  </MappedFolders>
  <LogonCommand><Command>powershell.exe -NoProfile -ExecutionPolicy Bypass -WindowStyle Minimized -File C:\phimmoc-in\sandbox-inside.ps1</Command></LogonCommand>
</Configuration>
"@ | Set-Content $wsb -Encoding utf8
$launched = Get-Date
Start-Process WindowsSandbox.exe -ArgumentList "`"$wsb`""
Write-Host '==> Windows Sandbox đang chạy bài thử'
$sw = [Diagnostics.Stopwatch]::StartNew()
while (-not (Test-Path "$out\done.txt") -and $sw.Elapsed.TotalSeconds -lt $TimeoutSec) { Start-Sleep 2 }
Get-Content "$out\log.txt" -Encoding UTF8 -ErrorAction SilentlyContinue
if (-not $Keep) {
    # Máy ảo tự tắt; cửa sổ của nó ở lại báo "đã kết thúc". Đóng đúng cửa sổ do lần chạy này mở.
    for ($i = 0; $i -lt 30 -and (Get-Process vmmemWindowsSandbox -ErrorAction SilentlyContinue); $i++) { Start-Sleep 1 }
    Get-Process WindowsSandboxRemoteSession -ErrorAction SilentlyContinue | Where-Object StartTime -ge $launched | Stop-Process -Force
}
if (-not (Test-Path "$out\done.txt")) { Write-Host "THẤT BẠI: quá $TimeoutSec giây chưa xong"; exit 1 }
Write-Host "($([int]$sw.Elapsed.TotalSeconds) giây)"
if ((Get-Content "$out\done.txt").Trim() -ne '0') { exit 1 }
