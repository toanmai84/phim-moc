# Thử việc chọn lại Phím Mộc sau khi mở khoá màn hình, bằng Win+Space thật. Không khoá máy được từ script, nên
# giả lập: đổi bàn phím rồi gọi chương trình như tác vụ của Windows gọi. Máy phải có Phím Mộc (Tiếng Việt đứng
# đầu danh sách) và một bàn phím tiếng Anh; đừng đụng bàn phím trong lúc chạy (khoảng một phút). Xong thì trả
# lại bàn phím đang dùng. Chạy từ cửa sổ PowerShell thường (xem real-apps.ps1).
# Chạy bản debug: nó dùng tên riêng (đuôi Dev) nên không đụng bản đã cài đang chạy.
# Cách chạy: cargo build -p phimmoc-settings; .\scripts\nho-ban-phim.ps1 [-Exe đường-dẫn]
param([string]$Exe = 'target\debug\phimmoc-settings.exe')
$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = [Text.Encoding]::UTF8
Set-Location (Split-Path $PSScriptRoot -Parent)
$path = (Resolve-Path $Exe).Path
$key = 'HKCU:\Software\PhimMoc'
Add-Type -TypeDefinition @'
using System; using System.Threading; using System.Runtime.InteropServices;
public class Kb {
  [DllImport("user32.dll")] static extern IntPtr GetKeyboardLayout(uint t);
  [DllImport("user32.dll")] static extern bool IsGUIThread(bool b);
  [DllImport("user32.dll")] static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, IntPtr p);
  [DllImport("user32.dll")] static extern void keybd_event(byte k, byte s, uint f, IntPtr e);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindowW(string c, IntPtr t);
  [DllImport("user32.dll")] public static extern bool PostMessageW(IntPtr h, uint m, IntPtr w, IntPtr l);
  [DllImport("user32.dll")] static extern bool SystemParametersInfoW(uint a, uint p, ref int v, uint f);
  [DllImport("user32.dll", EntryPoint = "SystemParametersInfoW")] static extern bool SetParameter(uint a, uint p, IntPtr v, uint f);
  // "Mỗi cửa sổ một bàn phím" của Windows. Chỉ đổi trong phiên này, không ghi vào registry.
  public static bool PerWindow {
    get { int v = 0; SystemParametersInfoW(0x104E, 0, ref v, 0); return v != 0; }
    set { SetParameter(0x104F, 0, (IntPtr)(value ? 1 : 0), 0); }
  }
  // Bàn phím của cả phiên (luồng mới nhận gì) và của cửa sổ đang ở trước.
  public static string Now() {
    string r = ""; var t = new Thread(() => { IsGUIThread(true); r = GetKeyboardLayout(0).ToString("x8"); }); t.Start(); t.Join();
    return r + "/" + GetKeyboardLayout(GetWindowThreadProcessId(GetForegroundWindow(), IntPtr.Zero)).ToString("x8");
  }
  public static void Switch() {
    keybd_event(0x5B, 0, 1, IntPtr.Zero); keybd_event(0x20, 0, 0, IntPtr.Zero); keybd_event(0x20, 0, 2, IntPtr.Zero);
    Thread.Sleep(60); keybd_event(0x5B, 0, 3, IntPtr.Zero); Thread.Sleep(400);
  }
}
'@
$z = [IntPtr]::Zero
$script:failed = 0
function Check([string]$name, $ok, $got) {
    if ($ok) { Write-Host "  đúng: $name" } else { Write-Host "  SAI : $name -> '$got'"; $script:failed++ }
}
function Is-Eng { [Kb]::Now() -match '0409/.*0409$' }
function Is-Vie { [Kb]::Now() -match '042a/.*042a$' }
function Set-Eng([bool]$eng) { if ((Is-Eng) -ne $eng) { [Kb]::Switch() } }
function Start-It([string]$how) { $script:p = Start-Process $path $how -PassThru; [void]$p.Handle }
function Gone([int]$ms) { $p.WaitForExit($ms) }
if ([Kb]::FindWindowW('PhimMocKeeperDev', $z) -ne $z) { Write-Host 'Lần thử trước còn chạy: thoát nó trước đã.'; exit 2 }
if ((Get-ItemProperty 'HKCU:\Keyboard Layout\Preload').'1' -notlike '*042a') { Write-Host 'Bỏ qua: Tiếng Việt không đứng đầu danh sách bàn phím.'; exit 2 }
$old = 'LastSignInDev', 'LastUnlockDev', 'LastKeyboardDev'
$p = $null; $was = Is-Eng; $perWindow = [Kb]::PerWindow
try {
    [Kb]::PerWindow = $false
    foreach ($n in $old) { Set-ItemProperty $key $n '04090409' }
    Set-Eng $false; Start-It '--keep-choice'
    Check 'cài xong đang ở VIE: chọn lại rồi thoát' ((Gone 8000) -and (Is-Vie)) ([Kb]::Now())
    Set-Eng $true; Start-It '--keep-choice'
    Check 'cài xong đang ở ENG: để yên' ((Gone 8000) -and (Is-Eng)) ([Kb]::Now())

    Start-It '--sign-in'; Start-Sleep -Milliseconds 1500
    Check 'mở khoá mà Windows đổi sang ENG: chọn lại Phím Mộc' (Is-Vie) ([Kb]::Now())
    $left = @((Get-Item $key).GetValueNames() | Where-Object { $_ -like 'Last*Dev' })
    Check 'xoá những gì bản cũ ghi để nhớ bàn phím' (-not $left) "$left"
    Check 'bản thứ hai tự thoát' ((Start-Process $path '--sign-in' -PassThru).WaitForExit(4000)) ''
    # Bản 0.2.10 đổi ngược lại người dùng sau hơn một giây.
    [Kb]::Switch()
    Check 'người dùng đổi sang ENG: thôi canh, thoát ngay' (Gone 1500) ''
    Start-Sleep 2; Check 'và không bị giành lại' (Is-Eng) ([Kb]::Now())

    # Mở khoá lần sau vẫn về Phím Mộc: không nhớ lần chọn ENG vừa rồi.
    Start-It '--sign-in'; Start-Sleep -Milliseconds 1500
    Check 'lần mở khoá sau: vẫn về Phím Mộc' (Is-Vie) ([Kb]::Now())
    Check 'không ai làm gì: canh xong thì tự thoát' ((Gone 14000) -and $p.ExitCode -eq 0) ''
    Check 'vẫn là Phím Mộc' (Is-Vie) ([Kb]::Now())
    $cpu = $p.TotalProcessorTime.TotalMilliseconds
    Check "tốn $cpu ms CPU cả lần" ($cpu -lt 600) $cpu
    Start-It '--sign-in'; Start-Sleep 1
    [void][Kb]::PostMessageW([Kb]::FindWindowW('PhimMocKeeperDev', $z), 0x10, $z, $z)
    Check 'bộ cài bảo thoát thì thoát' (Gone 2000) ''

    # Mỗi cửa sổ một bàn phím: phiên là VIE, cửa sổ này người dùng để ENG. Mở khoá thì không được đụng tới.
    Set-Eng $false; [Kb]::PerWindow = $true; [Kb]::Switch()
    Check 'mỗi cửa sổ một bàn phím: chỉ cửa sổ này đổi' ([Kb]::Now() -match '042a/.*0409$') ([Kb]::Now())
    Start-It '--sign-in'
    Check 'mở khoá: để yên cửa sổ đang ENG' ((Gone 4000) -and [Kb]::Now() -match '042a/.*0409$') ([Kb]::Now())
    [Kb]::Switch()
} catch {
    Write-Host "LỖI: $_"; $script:failed++
} finally {
    if ($p -and -not $p.HasExited) { $p.Kill() }
    [Kb]::PerWindow = $perWindow
    Set-Eng $was
    foreach ($n in $old) { Remove-ItemProperty $key $n -ErrorAction SilentlyContinue }
}
if ($script:failed) { Write-Host "$($script:failed) ca SAI"; exit 1 }
Write-Host 'CHỌN LẠI BÀN PHÍM ĐỀU ĐÚNG ✔'
