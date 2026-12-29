# Chụp mọi cửa sổ của Phím Mộc ở nhiều độ phân giải, mức phóng, cỡ chữ và giao diện tương phản cao, rồi kiểm cửa sổ
# nằm gọn trong màn hình và nút Đóng luôn thấy. ĐỔI CÀI ĐẶT MÀN HÌNH nên chỉ chạy trên máy dùng một lần của
# GitHub Actions (xem actions-go-that.ps1).
# Cách chạy: .\scripts\man-hinh.ps1 -Out <thư mục ảnh> [-Setup <bộ cài>]
param([Parameter(Mandatory)][string]$Out, [string]$Exe = 'dist\phimmoc-settings.exe', [string]$Setup = '')
$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = [Text.Encoding]::UTF8
Set-Location (Split-Path $PSScriptRoot -Parent)
if ($env:GITHUB_ACTIONS -ne 'true' -or $env:RUNNER_ENVIRONMENT -ne 'github-hosted') { Write-Host 'Chỉ chạy trên máy của GitHub Actions.'; exit 2 }
New-Item -ItemType Directory -Force $Out | Out-Null
Add-Type -AssemblyName System.Drawing
Add-Type -ReferencedAssemblies System.Drawing @'
using System; using System.Drawing; using System.Runtime.InteropServices;
public static class MH {
    [StructLayout(LayoutKind.Sequential)] public struct RECT { public int L, T, R, B; }
    [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)] struct DEVMODE {
        [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 32)] public string Name; public short Spec, Driver, Size, Extra; public int Fields;
        public int X, Y, Orientation, FixedOutput; public short Color, Duplex, YRes, TTOption, Collate;
        [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 32)] public string Form; public short LogPixels; public int Bits, Width, Height, Flags, Frequency;
        public int a, b, c, d, e, f, g, h;
    }
    [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)] struct LOGFONT {
        public int Height, Width, Esc, Orient, Weight; public byte Italic, Under, Strike, Charset, OutP, Clip, Quality, Pitch;
        [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 32)] public string Face;
    }
    [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)] struct METRICS {
        public int Size, Border, ScrollW, ScrollH, CaptionW, CaptionH; public LOGFONT Caption; public int SmW, SmH; public LOGFONT Small;
        public int MenuW, MenuH; public LOGFONT Menu, Status, Message; public int Padded;
    }
    [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)] struct CONTRAST { public int Size, Flags; public string Scheme; }
    [DllImport("user32", CharSet = CharSet.Unicode)] static extern bool EnumDisplaySettingsW(string d, int n, ref DEVMODE m);
    [DllImport("user32", CharSet = CharSet.Unicode)] static extern int ChangeDisplaySettingsW(ref DEVMODE m, int flags);
    [DllImport("user32", CharSet = CharSet.Unicode)] static extern bool SystemParametersInfoW(int what, int n, ref METRICS m, int flags);
    [DllImport("user32", CharSet = CharSet.Unicode)] static extern bool SystemParametersInfoW(int what, int n, ref CONTRAST m, int flags);
    [DllImport("user32")] static extern bool SystemParametersInfoW(int what, int n, out RECT r, int flags);
    [DllImport("user32")] public static extern IntPtr SetThreadDpiAwarenessContext(IntPtr c);
    [DllImport("user32", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindowW(string c, string t);
    [DllImport("user32")] public static extern IntPtr GetDlgItem(IntPtr h, int id);
    [DllImport("user32")] static extern IntPtr SendMessageW(IntPtr h, int m, IntPtr w, ref RECT l);
    [DllImport("user32", EntryPoint = "SendMessageW")] public static extern IntPtr Send(IntPtr h, int m, IntPtr w, IntPtr l);
    [DllImport("user32")] static extern bool GetWindowRect(IntPtr h, out RECT r);
    [DllImport("user32")] public static extern bool SetForegroundWindow(IntPtr h);
    [DllImport("user32")] static extern bool SetWindowPos(IntPtr h, IntPtr after, int x, int y, int w, int t, int flags);
    [DllImport("user32")] public static extern bool IsWindowVisible(IntPtr h);
    [DllImport("user32")] static extern int GetWindowThreadProcessId(IntPtr h, out int pid);
    delegate bool Each(IntPtr h, IntPtr l);
    [DllImport("user32")] static extern bool EnumWindows(Each f, IntPtr l);
    static DEVMODE Now(int n) { var m = new DEVMODE(); m.Size = (short)Marshal.SizeOf(typeof(DEVMODE)); if (!EnumDisplaySettingsW(null, n, ref m)) m.Bits = 0; return m; }
    public static bool Resize(int w, int h) {
        for (int n = 0; ; n++) { var m = Now(n); if (m.Bits == 0) return false; if (m.Width == w && m.Height == h && m.Bits == 32) return ChangeDisplaySettingsW(ref m, 0) == 0; }
    }
    // Cỡ chữ của Windows (Trợ năng > Cỡ chữ) sửa đúng các phông này.
    public static bool Text(double times) {
        var m = new METRICS(); m.Size = Marshal.SizeOf(typeof(METRICS)); if (!SystemParametersInfoW(0x29, m.Size, ref m, 0)) return false;
        Func<int, int> s = v => (int)Math.Round(v * times);
        m.Message.Height = s(m.Message.Height); m.Caption.Height = s(m.Caption.Height); m.Menu.Height = s(m.Menu.Height); m.Status.Height = s(m.Status.Height); m.Small.Height = s(m.Small.Height);
        return SystemParametersInfoW(0x2A, m.Size, ref m, 2);
    }
    public static bool Contrast(bool on) { var c = new CONTRAST(); c.Size = Marshal.SizeOf(typeof(CONTRAST)); c.Flags = on ? 0x7F : 0x7E; c.Scheme = "High Contrast Black"; return SystemParametersInfoW(0x43, c.Size, ref c, 2); }
    public static RECT Work() { RECT r; SystemParametersInfoW(0x30, 0, out r, 0); return r; }
    public static RECT Box(IntPtr h) { RECT r; GetWindowRect(h, out r); return r; }
    public static void Zoom(IntPtr h, int percent) { int d = 96 * percent / 100; var r = Box(h); SendMessageW(h, 0x02E0, (IntPtr)(d | d << 16), ref r); }
    public static void Raise(IntPtr h) { SetWindowPos(h, (IntPtr)(-1), 0, 0, 0, 0, 3); SetForegroundWindow(h); }
    public static IntPtr Of(int pid) { IntPtr f = IntPtr.Zero; EnumWindows((h, l) => { int p; GetWindowThreadProcessId(h, out p); if (p == pid && IsWindowVisible(h)) { f = h; return false; } return true; }, IntPtr.Zero); return f; }
    public static void Shot(int w, int h, string path) { using (var b = new Bitmap(w, h)) { using (var g = Graphics.FromImage(b)) g.CopyFromScreen(0, 0, 0, 0, b.Size); b.Save(path); } }
}
'@
$script:failed = 0; $script:passed = 0
function Check([string]$name, [bool]$ok, [string]$why) {
    if ($ok) { $script:passed++; Write-Host "  đúng: $name" } else { $script:failed++; Write-Host "  SAI : $name ($why)" }
}
function Show($r) { "$($r.L),$($r.T)..$($r.R),$($r.B)" }
$z = [IntPtr]::Zero
[void][MH]::SetThreadDpiAwarenessContext([IntPtr](-4))
$env:PHIMMOC_SETTINGS_KEY = "Software\PhimMoc\ManHinh-$PID"
# Tên lớp, tham số, các trang.
$windows = @('PhimMocSettings', '', @(0, 1, 2, 3)), @('PhimMocAbout', '--about', @(-1)), @('PhimMocConvert', '--convert', @(-1))
function Try-Screen([int]$w, [int]$h, [int]$zoom, [string]$note) {
    $name = "$($w)x$($h)-$zoom$note"
    Write-Host "==> $name"
    if (-not [MH]::Resize($w, $h)) { Check $name $false 'không đổi được độ phân giải'; return }
    Start-Sleep 2
    foreach ($win in $windows) {
        $a = @{ FilePath = $Exe; PassThru = $true }; if ($win[1]) { $a.ArgumentList = $win[1] }
        $p = Start-Process @a
        try {
            for ($i = 0; $i -lt 80 -and ($hwnd = [MH]::FindWindowW($win[0], [NullString]::Value)) -eq $z; $i++) { Start-Sleep -Milliseconds 100 }
            if ($hwnd -eq $z) { Check "$name $($win[0])" $false 'không thấy cửa sổ'; continue }
            Start-Sleep -Milliseconds 400
            if ($zoom -ne 100) { [MH]::Zoom($hwnd, $zoom) }
            [MH]::Raise($hwnd)
            foreach ($page in $win[2]) {
                if ($page -ge 0) { [void][MH]::Send([MH]::GetDlgItem($hwnd, 160), 0x1330, [IntPtr]$page, $z) }
                Start-Sleep -Milliseconds 500
                $work = [MH]::Work(); $box = [MH]::Box($hwnd); $close = [MH]::Box([MH]::GetDlgItem($hwnd, 2))
                $at = "$name $($win[0])" + $(if ($page -ge 0) { " trang $($page + 1)" })
                # Viền trong suốt của cửa sổ được lấn ra ngoài vài điểm.
                $in = $box.L -ge $work.L - 16 -and $box.T -ge $work.T -and $box.R -le $work.R + 16 -and $box.B -le $work.B + 16
                Check "$at nằm trong màn hình" $in "$(Show $box) ngoài $(Show $work)"
                $seen = $close.L -ge $box.L -and $close.R -le $box.R -and $close.B -le $box.B -and $close.B -le $work.B -and $close.B -gt $close.T
                Check "$at thấy nút Đóng" $seen "$(Show $close) trong $(Show $box)"
                [MH]::Shot($w, $h, "$Out\$name-$($win[0] -replace 'PhimMoc')$(if ($page -ge 0) { $page + 1 }).png")
            }
        } finally { if (-not $p.HasExited) { Stop-Process -Id $p.Id -Force } }
    }
}
Try-Screen 1024 768 100
Try-Screen 1024 768 150
Try-Screen 1280 720 150
Try-Screen 1366 768 125
Try-Screen 1920 1080 175
if ([MH]::Text(1.5)) { Try-Screen 1366 768 100 '-chu150'; [void][MH]::Text(1 / 1.5) } else { Check 'đổi cỡ chữ' $false 'Windows từ chối' }
if ([MH]::Contrast($true)) { Start-Sleep 4; Try-Screen 1366 768 100 '-tuongphan' } else { Check 'tương phản cao' $false 'Windows từ chối' }
# Trang đầu của bộ cài: đang ở giao diện tương phản cao, rồi trở lại bình thường. Không bấm gì, đóng luôn.
if ($Setup) {
    foreach ($look in 'tuongphan', 'thuong') {
        if ($look -eq 'thuong') { [void][MH]::Contrast($false); Start-Sleep 4; [void][MH]::Resize(1024, 768); Start-Sleep 2 }
        $p = Start-Process $Setup -PassThru
        for ($i = 0; $i -lt 100 -and ($hwnd = [MH]::Of($p.Id)) -eq $z; $i++) { Start-Sleep -Milliseconds 100 }
        Start-Sleep 1
        Check "bộ cài hiện trang đầu ($look)" ($hwnd -ne $z) 'không thấy cửa sổ'
        if ($hwnd -ne $z) { [MH]::Raise($hwnd); Start-Sleep 1; [MH]::Shot(1024, 768, "$Out\bo-cai-$look.png") }
        if (-not $p.HasExited) { Stop-Process -Id $p.Id -Force }
    }
}
Remove-Item "HKCU:\$env:PHIMMOC_SETTINGS_KEY" -Recurse -Force -ErrorAction SilentlyContinue
Write-Host ''; Write-Host "$script:passed đúng, $script:failed sai"
if ($script:failed) { exit 1 }
