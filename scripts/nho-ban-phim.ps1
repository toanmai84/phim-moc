# Thử việc nhớ bàn phím (Phím Mộc hay tiếng Anh) qua khoá màn hình, bằng Win+Space thật. Không khoá máy
# được từ script, nên giả lập: đổi bàn phím lúc chương trình chưa chạy, rồi gọi nó như lúc mở khoá.
# Máy phải có Phím Mộc và một bàn phím tiếng Anh; đừng đụng bàn phím trong lúc chạy (khoảng một phút).
# Xong thì trả lại bàn phím, lựa chọn và nhật ký cũ. Chạy từ cửa sổ PowerShell thường (xem real-apps.ps1).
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
  public static void Shift() { keybd_event(0xA0, 0, 0, IntPtr.Zero); keybd_event(0xA0, 0, 2, IntPtr.Zero); }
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
function Saved { (Get-Item $key).GetValue('LastKeyboardDev') }
function Logged { (Get-Item $key).GetValue('LastUnlockDev') }
function Is-Eng { [Kb]::Now() -match '0409/.*0409$' }
function Is-Vie { [Kb]::Now() -match '042a/.*042a$' }
function Set-Eng([bool]$eng) { if ((Is-Eng) -ne $eng) { [Kb]::Switch() } }
function Tell([uint32]$msg) { [void][Kb]::PostMessageW([Kb]::FindWindowW('PhimMocKeeperDev', $z), $msg, $z, $z) }
function Stop-Keeper { Tell 0x10; $script:p.WaitForExit(3000) }
function Start-Keeper([string]$how) { $script:p = Start-Process $path $how -PassThru }
if ([Kb]::FindWindowW('PhimMocKeeperDev', $z) -ne $z) { Write-Host 'Lần thử trước còn chạy: thoát nó trước đã.'; exit 2 }
$p = $null; $was = Is-Eng; $perWindow = [Kb]::PerWindow; $old = @{}
foreach ($n in 'LastKeyboardDev', 'LastUnlockDev') { $old[$n] = (Get-Item $key).GetValue($n) }
try {
    [Kb]::PerWindow = $false
    Set-Eng $false; Remove-ItemProperty $key LastKeyboardDev -ErrorAction SilentlyContinue
    Start-Keeper '--keep-choice'; Start-Sleep 2
    Check 'lần đầu: ghi bàn phím đang dùng' ((Saved) -like '*042a') (Saved)
    # Vừa cài xong đang ở VIE: đổi đi rồi đổi về, để ứng dụng mở sau đó gõ được ngay.
    Check 'sau khi cài: chọn lại Phím Mộc' ((Logged) -match 'đi=true, về=true' -and (Is-Vie)) "$(Logged) $([Kb]::Now())"
    [Kb]::Switch(); $t = [Diagnostics.Stopwatch]::StartNew()
    while ((Saved) -notlike '*0409' -and $t.ElapsedMilliseconds -lt 2000) { Start-Sleep -Milliseconds 20 }
    Check "nhớ kịp trước khi khoá máy ngay: $($t.ElapsedMilliseconds + 400) ms" ($t.ElapsedMilliseconds -lt 600) $t.ElapsedMilliseconds
    Check 'đổi sang ENG thì nhớ' ((Saved) -like '*0409') (Saved)
    Check 'không giành lại' (Is-Eng) ([Kb]::Now())
    Check 'bản thứ hai tự thoát' ((Start-Process $path '--sign-in' -PassThru).WaitForExit(3000)) ''
    $p.Refresh(); $c = $p.TotalProcessorTime.TotalMilliseconds; Start-Sleep 10; $p.Refresh()
    $ms = $p.TotalProcessorTime.TotalMilliseconds - $c
    Check "không ai bấm gì: $ms ms CPU trong 10 giây, $([int]($p.PrivateMemorySize64 / 1KB)) KB" ($ms -lt 100) $ms
    # Shift không gõ ra gì nhưng vẫn là có người đang dùng máy.
    $p.Refresh(); $c = $p.TotalProcessorTime.TotalMilliseconds
    for ($i = 0; $i -lt 40; $i++) { [Kb]::Shift(); Start-Sleep -Milliseconds 250 }
    $p.Refresh(); $ms = $p.TotalProcessorTime.TotalMilliseconds - $c
    Check "đang bấm phím liên tục: $ms ms CPU trong 10 giây" ($ms -lt 100) $ms
    # Đang tắt máy (WM_QUERYENDSESSION) thì bàn phím đổi không phải do người dùng; có ứng dụng xin dừng
    # việc tắt máy (WM_ENDSESSION, 0) thì lại nhớ như thường.
    Tell 0x11; Start-Sleep -Milliseconds 300; [Kb]::Switch(); Start-Sleep 2
    Check 'đang tắt máy: không ghi nhầm' ((Saved) -like '*0409') (Saved)
    Tell 0x16; Start-Sleep 2
    Check 'huỷ tắt máy: nhớ tiếp' ((Saved) -like '*042a') (Saved)
    [Kb]::Switch(); Start-Sleep 2
    Check 'lại nhớ ENG' ((Saved) -like '*0409') (Saved)
    Check 'bảo thoát thì thoát' (Stop-Keeper) ''

    Set-Eng $false
    Check 'giả lập Windows đổi sang VIE' (Is-Vie) ([Kb]::Now())
    Start-Keeper '--sign-in'; Start-Sleep -Milliseconds 1500
    Check 'mở khoá: trả lại ENG' (Is-Eng) ([Kb]::Now())
    # Bản 0.2.10 đổi ngược lại người dùng sau hơn một giây.
    Start-Sleep -Milliseconds 3500; [Kb]::Switch(); Start-Sleep -Milliseconds 3500
    Check 'đổi sang VIE ngay sau mở khoá: không bị giành lại' (Is-Vie) ([Kb]::Now())
    Check 'và được nhớ' ((Saved) -like '*042a') (Saved)
    [void](Stop-Keeper)

    Set-Eng $true
    Start-Keeper '--sign-in'; Start-Sleep -Milliseconds 1500
    Check 'mở khoá: trả lại VIE' (Is-Vie) ([Kb]::Now())
    Start-Sleep -Milliseconds 2500; [Kb]::Switch(); Start-Sleep -Milliseconds 3500
    Check 'đổi sang ENG ngay sau mở khoá: không bị giành lại' (Is-Eng) ([Kb]::Now())
    [void](Stop-Keeper)

    # Đang ở ENG mà cài đè thì để yên.
    Start-Keeper '--keep-choice'; Start-Sleep 2
    Check 'cài đè lúc đang ENG: vẫn ENG' ((Is-Eng) -and (Logged) -notmatch 'chọn lại') "$(Logged) $([Kb]::Now())"
    [void](Stop-Keeper)

    # Mỗi cửa sổ một bàn phím: phiên là VIE, cửa sổ này người dùng để ENG. Mở khoá thì không được đụng tới.
    [Kb]::Switch(); Start-Sleep -Milliseconds 500; Set-ItemProperty $key LastKeyboardDev '0409042a'
    [Kb]::PerWindow = $true; [Kb]::Switch()
    Check 'mỗi cửa sổ một bàn phím: chỉ cửa sổ này đổi' ([Kb]::Now() -match '042a/.*0409$') ([Kb]::Now())
    Start-Keeper '--sign-in'; Start-Sleep 3
    Check 'mở khoá: để yên cửa sổ đang ENG' ([Kb]::Now() -match '042a/.*0409$') ([Kb]::Now())
    Check 'và không ghi nhầm' ((Saved) -eq '0409042a') (Saved)
    [void](Stop-Keeper); [Kb]::Switch()
} catch {
    Write-Host "LỖI: $_"; $script:failed++
} finally {
    if ($p -and -not $p.HasExited) { $p.Kill() }
    [Kb]::PerWindow = $perWindow
    Set-Eng $was
    foreach ($n in $old.Keys) {
        if ($null -ne $old[$n]) { Set-ItemProperty $key $n $old[$n] } else { Remove-ItemProperty $key $n -ErrorAction SilentlyContinue }
    }
}
if ($script:failed) { Write-Host "$($script:failed) ca SAI"; exit 1 }
Write-Host 'NHỚ BÀN PHÍM ĐỀU ĐÚNG ✔'
