# Gõ phím thật vào các ứng dụng nhận chữ theo cách riêng của chúng: Firefox, LibreOffice Writer, Java Swing
# (IntelliJ, Android Studio…), GTK (GIMP, Inkscape…), Qt (Telegram, VLC, Anki, OBS…), Tk (phần mềm Python).
# Cách chạy: .\scripts\khung-khac.ps1 [-Python <python.exe có PySide6 hoặc PyQt6>] [-Java <java.exe 11 trở lên>]
# [-Gtk <python.exe của MSYS2 có gobject>]. Cần tiền cảnh, chạy sau scripts\e2e.ps1. Thiếu gì thì bỏ qua và nói rõ.
# Firefox và LibreOffice chạy bằng hồ sơ tạm; Firefox bị chặn mạng.
# -DoiVe 60: thay các ca bằng 60 lần "gõ một chữ, đổi sang E, gõ, đổi về V", có ghi vết, ca nào sai thì in vết của nó.
# -Ca 60:7, -Kieu vni, -DaCai: như real-apps.ps1. firefox-diachi: thanh địa chỉ của Firefox.
param([string]$Python = '', [string]$Java = '', [string]$Gtk = '',
    [string[]]$Kinds = @('qt-doan', 'qt-dong', 'qt-lag', 'tk-doan', 'tk-dong', 'tk-lag', 'swing-doan', 'swing-dong', 'swing-lag', 'gtk3-doan', 'gtk3-dong', 'gtk4-doan', 'gtk4-dong', 'gtk3-lag', 'gtk4-lag', 'firefox-doan', 'firefox-dong', 'firefox-ce', 'writer-doan'),
    [int]$Gap = 20, [string]$Only = '', [string]$Ca = '', [string]$Kieu = 'telex', [switch]$DaCai, [int]$DoiVe = 0)
$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = [Text.Encoding]::UTF8
Set-Location (Split-Path $PSScriptRoot -Parent)
$Kinds = @($Kinds -split ',' | ForEach-Object { $_.Trim() })
$exe = 'target\x86_64-pc-windows-msvc\release\phimmoc-e2e.exe'
$tmp = Join-Path $env:TEMP "phimmoc-khung-$PID"; New-Item -ItemType Directory $tmp | Out-Null
$script:failed = 0; $script:passed = 0; $started = Get-Date
Add-Type @"
using System; using System.Text; using System.Runtime.InteropServices;
public static class Khung {
    delegate bool Each(IntPtr h, IntPtr l);
    [DllImport("user32")] static extern bool EnumWindows(Each e, IntPtr l);
    [DllImport("user32")] static extern bool IsWindowVisible(IntPtr h);
    [DllImport("user32", CharSet = CharSet.Unicode)] static extern int GetWindowTextW(IntPtr h, StringBuilder s, int n);
    public static string Title(IntPtr h) { var s = new StringBuilder(8000); GetWindowTextW(h, s, s.Capacity); return s.ToString(); }
    public static IntPtr Find(string part) {
        IntPtr found = IntPtr.Zero;
        EnumWindows((h, l) => { if (IsWindowVisible(h) && Title(h).Contains(part)) { found = h; return false; } return true; }, IntPtr.Zero);
        return found;
    }
}
"@
function Check([string]$name, [string]$got, [string]$want) {
    if ($got -ceq $want) { $script:passed++; Write-Host "  đúng: $name -> $($got -replace "`n", '⏎')" }
    else { $script:failed++; Write-Host "  SAI : $name -> '$($got -replace "`n", '⏎')'`n        mong '$($want -replace "`n", '⏎')'" }
}
function Set-Language([string]$Id) {
    $p = Start-Process $exe -ArgumentList 'host-edit', "`"$tmp\ngon-ngu.txt`"" -WindowStyle Hidden -PassThru
    Start-Sleep 1
    try { $was = & $exe language PhimMocEdit $Id; if ($LASTEXITCODE -eq 0) { $was } }
    finally { Stop-Process -Id $p.Id -Force -ErrorAction SilentlyContinue }
}
# Cửa sổ thử ghi chữ của ô nhập ra tệp mỗi 50 ms.
$app = @'
import sys, os, time
kind, out = sys.argv[1], sys.argv[2]
title = "PhimMocKhung-" + kind
lag = kind.endswith("-lag")
m = lag or kind.endswith("-doan")
def write(text):
    with open(out + ".moi", "w", encoding="utf-8", errors="backslashreplace", newline="") as f: f.write(text)
    os.replace(out + ".moi", out)
def save(text, last=[None]):
    if text != last[0]:
        try: write(text); last[0] = text
        except OSError: pass
if kind.startswith("qt"):
    try: from PySide6 import QtWidgets as W, QtCore as C
    except ImportError: from PyQt6 import QtWidgets as W, QtCore as C
    a = W.QApplication([]); w = W.QPlainTextEdit() if m else W.QLineEdit()
    w.setWindowTitle(title); w.resize(700, 200); w.show(); w.activateWindow()
    t = C.QTimer(); t.timeout.connect(lambda: save(w.toPlainText() if m else w.text())); t.start(50)
    # Ứng dụng bận từng hồi: chữ do bộ gõ chốt không được vượt lên trước các phím nó chưa xử lý.
    if lag: s = C.QTimer(); s.timeout.connect(lambda: time.sleep(0.15)); s.start(200)
    (a.exec if hasattr(a, "exec") else a.exec_)()
elif kind.startswith("gtk"):
    import gi
    gi.require_version("Gtk", kind[3] + ".0")
    from gi.repository import Gtk, GLib
    def fill(win):
        win.set_title(title); win.set_default_size(700, 200)
        w = Gtk.TextView() if m else Gtk.Entry()
        if kind[3] == "3": win.add(w); win.show_all()
        else: win.set_child(w); win.present()
        w.grab_focus()
        def tick():
            if m: b = w.get_buffer(); save(b.get_text(b.get_start_iter(), b.get_end_iter(), False))
            else: save(w.get_text())
            return True
        GLib.timeout_add(50, tick)
        if lag: GLib.timeout_add(200, lambda: time.sleep(0.15) or True)
    if kind[3] == "3":
        win = Gtk.Window(); fill(win); Gtk.main()
    else:
        a = Gtk.Application(); a.connect("activate", lambda a: fill(Gtk.ApplicationWindow(application=a))); a.run([])
else:
    import tkinter as T
    r = T.Tk(); r.title(title); w = T.Text(r, height=6) if m else T.Entry(r, width=80)
    w.pack(); w.focus_force()
    def tick(): save(w.get("1.0", "end-1c") if m else w.get()); r.after(50, tick)
    def stall(): time.sleep(0.15); r.after(50, stall)
    if lag: stall()
    tick(); r.mainloop()
'@
# LibreOffice: chính Python kèm theo nó mở Writer bằng hồ sơ tạm rồi đọc văn bản qua UNO.
$office = "$env:ProgramFiles\LibreOffice\program\python.exe"
$writer = @'
import sys, os, time, subprocess, pathlib, uno
from com.sun.star.beans import PropertyValue
kind, out = sys.argv[1], sys.argv[2]
home = pathlib.Path(out).with_suffix(".office")
office = subprocess.Popen([os.path.join(os.path.dirname(sys.executable), "soffice.exe"), "-env:UserInstallation=" + home.as_uri(), "--norestore", "--nologo", "--nodefault", "--accept=pipe,name=phimmockhung;urp;"])
ctx = None
for _ in range(120):
    try:
        local = uno.getComponentContext()
        ctx = local.ServiceManager.createInstanceWithContext("com.sun.star.bridge.UnoUrlResolver", local).resolve("uno:pipe,name=phimmockhung;urp;StarOffice.ComponentContext")
        break
    except Exception: time.sleep(0.5)
make = lambda name: ctx.ServiceManager.createInstanceWithContext(name, ctx)
def prop(name, value): p = PropertyValue(); p.Name = name; p.Value = value; return p
def setting(path, name, value):
    try:
        node = make("com.sun.star.configuration.ConfigurationProvider").createInstanceWithArguments("com.sun.star.configuration.ConfigurationUpdateAccess", (prop("nodepath", path),))
        node.setPropertyValue(name, value); node.commitChanges()
    except Exception as e: print(name, e, file=sys.stderr)
setting("/org.openoffice.Office.Common/Misc", "ShowTipOfTheDay", False)
desktop = make("com.sun.star.frame.Desktop")
doc = desktop.loadComponentFromURL("private:factory/swriter", "_blank", 0, ())
doc.getCurrentController().getFrame().setTitle("PhimMocKhung-" + kind)
last = None
try:
    while True:
        text = doc.Text.String.replace("\r\n", "\n")
        if text != last:
            with open(out + ".moi", "w", encoding="utf-8", newline="") as f: f.write(text)
            os.replace(out + ".moi", out); last = text
        time.sleep(0.05)
except Exception: pass
'@
$swing = @'
import java.nio.file.*; import javax.swing.*; import javax.swing.text.JTextComponent;
public class O {
    static String last;
    public static void main(String[] a) {
        SwingUtilities.invokeLater(() -> {
            JFrame f = new JFrame("PhimMocKhung-" + a[0]);
            JTextComponent t = !a[0].endsWith("-dong") ? new JTextArea(6, 60) : new JTextField(60);
            f.add(t); f.pack(); f.setDefaultCloseOperation(JFrame.EXIT_ON_CLOSE); f.setVisible(true); t.requestFocusInWindow();
            new Timer(50, e -> {
                String s = t.getText(); if (s.equals(last)) return;
                try { Path p = Paths.get(a[1]), n = Paths.get(a[1] + ".moi"); Files.write(n, s.getBytes("UTF-8")); Files.move(n, p, StandardCopyOption.REPLACE_EXISTING); last = s; } catch (Exception x) { }
            }).start();
            if (a[0].endsWith("-lag")) new Timer(200, e -> { try { Thread.sleep(150); } catch (Exception x) { } }).start();
        });
    }
}
'@
# Trang của Firefox không ghi được tệp: để chữ của ô trên tiêu đề cửa sổ.
$page = @'
<!doctype html><meta charset="utf-8"><style>textarea,input,div{display:block;width:80vw;min-height:40px;border:1px solid}</style><body><script>
// Mỗi khối là một dòng; innerText thì đếm dư một dòng cho mỗi khối trống.
const lines=b=>{let t='';for(const n of b.childNodes){if(n.nodeName=='DIV'&&n.previousSibling)t+='\n';if(n.nodeName!='BR')t+=n.textContent;else if(n.nextSibling&&n.nextSibling.nodeName!='DIV')t+='\n'}return t.replace(/\u00a0/g,' ')};
const k=location.hash.slice(1),b=document.createElement(k=='doan'?'textarea':k=='dong'?'input':'div');if(k=='ce')b.contentEditable=true;
document.body.append(b);b.focus();addEventListener('focus',()=>b.focus());
setInterval(()=>{document.title='PhimMocKhung-firefox-'+k+'|'+encodeURIComponent(k=='ce'?lines(b):b.value)+'|'},40)
</script>
'@
$prefs = @{ 'browser.shell.checkDefaultBrowser' = 'false'; 'browser.aboutwelcome.enabled' = 'false'; 'browser.preonboarding.enabled' = 'false'
    'browser.startup.homepage_override.mstone' = '"ignore"'; 'datareporting.policy.dataSubmissionEnabled' = 'false'; 'toolkit.telemetry.enabled' = 'false'
    'browser.urlbar.autoFill' = 'false'; 'browser.urlbar.suggest.searches' = 'false'; 'browser.urlbar.trimURLs' = 'false'
    'termsofuse.bypassNotification' = 'true'; 'browser.translations.enable' = 'false'; 'app.update.enabled' = 'false'; 'network.proxy.type' = '1'
    'network.proxy.http' = '"127.0.0.1"'; 'network.proxy.http_port' = '9'; 'network.proxy.ssl' = '"127.0.0.1"'; 'network.proxy.ssl_port' = '9' }
$utf8 = New-Object Text.UTF8Encoding $false
[IO.File]::WriteAllText("$tmp\o.py", $app, $utf8); [IO.File]::WriteAllText("$tmp\w.py", $writer, $utf8); [IO.File]::WriteAllText("$tmp\O.java", $swing, $utf8); [IO.File]::WriteAllText("$tmp\o.html", $page, $utf8)
# Mũi tên cuối mỗi câu chốt từ đang gõ: có khung không kể chữ đang ghép là nội dung của ô.
$cases = @(
    @('Vieejt Nam', 'Việt Nam'), @('Tooi ddi hocj, banj!', 'Tôi đi học, bạn!'), @('VIEEJT NAM', 'VIỆT NAM'),
    @('Quynhf cuuws thuowr dduwocj', 'Quỳnh cứu thuở được'), @('yes, user ddejppp', 'yes, user đẹppp'),
    @('Vieejt⌫c', 'Việc'), @('Vieej←s', 'Visệ'), @('xin chaofⒶTooi', 'Tôi'), @('1. Vieejt 65w', '1. Việt 65w'),
    @('the list is on the last page of this book. ', 'the list is on the last page of this book. '),
    @('Thank you for your email, been em last nuwax goij', 'Thank you for your email, bên em lát nữa gọi'),
    # Gõ xong từ sau mới biết từ đầu câu là tiếng Anh: quay lại sửa. "Thí sinh" thì không.
    @('This option is new. If you see it, ok ', 'This option is new. If you see it, ok '), @('This sinh ddoox, there loaij ', 'Thí sinh đỗ, thể loại '),
    @("There's more ", "There's more "), @('12⏎⏎34', "12`n`n34"),
    @('team been em last nuwax ', 'team bên em lát nữa '), @("Vieejt⏎Nam", "Việt`nNam"), @('Vieejt⏎⏎Nam ddi', "Việt`n`nNam đi"),
    # Ứng dụng khựng thì Ctrl+Shift bấm ngay sau Enter tới trước nó: đừng thành Ctrl+Enter.
    @('Vieejt⏎⇄Nam⇄ ddi', "Việt`nNam đi"),
    # Dấu nháy sau dấu chấm: phím bộ gõ còn giữ được phát lại đúng lúc Shift đang bấm, chữ sau không được thành chữ hoa.
    @('Quaf). "pqr" ab). "cde" gh). "klm" uw).', 'Quà). "pqr" ab). "cde" gh). "klm" ư).'),
    # Tk từng coi mã của chữ là mã phím: "y" là F10, "t" là F5, "." là Delete, "!" là Page Up.
    @('try: type(xyz). "pqr" - quaf, quyf!', 'try: type(xyz). "pqr" - quà, quỳ!'), @('Vox vix nif, ys ow!', 'Võ vĩ nì, ý ơ!'), @('VieejtⒶ', 'Việt')
)
if ($Ca) {
    $count, $seed = $Ca -split ':'
    $cases = @(& $exe sinh-ca $count $seed $Kieu | Where-Object { $_ -match "`t" } | ForEach-Object { $p = $_ -split "`t"; , @($p[0], ($p[1] -replace '⏎', "`n")) })
    if (-not $cases) { Write-Host "Không sinh được dãy phím nào ($Ca)."; exit 2 }
    Write-Host "$($cases.Count) dãy phím ngẫu nhiên, hạt giống $seed, kiểu $Kieu"
}
if ($DoiVe) { $cases = @(1..$DoiVe | ForEach-Object { , @('as⇄as ⇄as ', 'áas á ') }) }
$trace = Join-Path $env:LOCALAPPDATA 'phimmoc-trace.log'
$running = @(); $skipped = @()
# Mở cửa sổ thử của một loại. Trả về cửa sổ và cách đọc chữ trong ô; không mở được thì trả về lý do.
function Open-Kind([string]$kind) {
    $file = "$tmp\$kind.txt"
    if ($kind -like 'firefox-*') {
        $path = "$env:ProgramFiles\Mozilla Firefox\firefox.exe"; if (-not (Test-Path $path)) { return 'chưa cài Firefox' }
        $home2 = "$tmp\$kind"; New-Item -ItemType Directory $home2 | Out-Null
        [IO.File]::WriteAllLines("$home2\user.js", @($prefs.GetEnumerator() | ForEach-Object { "user_pref(`"$($_.Key)`", $($_.Value));" }), $utf8)
        if ($kind -eq 'firefox-diachi') {
            Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes
            $script:running += Start-Process $path -ArgumentList '-no-remote', '-profile', "`"$home2`"", 'about:blank' -PassThru
            for ($i = 0; $i -lt 300 -and -not ($h = [Khung]::Find('Mozilla Firefox')).ToInt64(); $i++) { Start-Sleep -Milliseconds 100 }
            if (-not $h.ToInt64()) { return 'không thấy cửa sổ Firefox' }
            Start-Sleep 4; & $exe type-window "hwnd:$h" 'Ⓛ' 40 keep | Out-Null
            return @{ Window = $h; Read = { $p = $null; try { $el = [Windows.Automation.AutomationElement]::FocusedElement; if ($el.TryGetCurrentPattern([Windows.Automation.ValuePattern]::Pattern, [ref]$p)) { $p.Current.Value } else { "(không đọc được: $($el.Current.Name))" } } catch { '(không đọc được)' } }.GetNewClosure() }
        }
        $script:running += Start-Process $path -ArgumentList '-no-remote', '-profile', "`"$home2`"", "`"file:///$($tmp -replace '\\', '/')/o.html#$($kind -replace '.*-')`"" -PassThru
        for ($i = 0; $i -lt 300 -and -not ($h = [Khung]::Find("PhimMocKhung-$kind|")).ToInt64(); $i++) { Start-Sleep -Milliseconds 100 }
        if (-not $h.ToInt64()) { return 'không thấy cửa sổ Firefox' }
        Start-Sleep 3
        return @{ Window = $h; Read = { [Uri]::UnescapeDataString(([Khung]::Title($h) -split '\|')[1]) }.GetNewClosure() }
    }
    $program, $line = switch -Wildcard ($kind) {
        'swing-*' { $Java, "`"$tmp\O.java`"" }
        'gtk*' { $Gtk, "-B `"$tmp\o.py`"" }
        'writer-*' { $(if (Test-Path $office) { $office } else { $null }), "-B `"$tmp\w.py`"" }
        default { $Python, "-B `"$tmp\o.py`"" }
    }
    if (-not $program) { return 'chưa chỉ chương trình chạy nó' }
    $si = New-Object Diagnostics.ProcessStartInfo (Resolve-Path $program).Path, "$line $kind `"$file`""
    $si.UseShellExecute = $false; $si.CreateNoWindow = $true; $si.RedirectStandardError = $true
    $p = [Diagnostics.Process]::Start($si); $script:running += $p
    for ($i = 0; $i -lt 200 -and -not (Test-Path $file) -and -not $p.HasExited; $i++) { Start-Sleep -Milliseconds 100 }
    if ($p.HasExited) { return ($p.StandardError.ReadToEnd().Trim() -split "`n")[-1] }
    Start-Sleep -Milliseconds 700
    for ($i = 0; $i -lt 100 -and -not ($h = [Khung]::Find("PhimMocKhung-$kind")).ToInt64(); $i++) { Start-Sleep -Milliseconds 100 }
    if (-not $h.ToInt64()) { return 'không thấy cửa sổ thử' }
    if ($kind -like 'writer-*') { Start-Sleep 3 }
    # Tệp có khi đang được ghi dở đúng lúc này.
    @{ Window = $h; Read = { for ($i = 0; ; $i++) { try { return [IO.File]::ReadAllText($file) } catch { if ($i -ge 150) { throw }; Start-Sleep -Milliseconds 20 } } }.GetNewClosure() }
}
if (-not $DaCai) { & "$PSScriptRoot\dll-thu.ps1" }
$config = 'HKCU:\Software\PhimMoc\Config'; if (-not (Test-Path $config)) { New-Item $config -Force | Out-Null }
$oldMethod = (Get-ItemProperty $config -Name InputMethod -ErrorAction SilentlyContinue).InputMethod
Set-ItemProperty $config -Name InputMethod -Value (@{ telex = 0; 'don-gian' = 1; vni = 2 }[$Kieu]) -Type DWord
if ($DoiVe -or $Ca) { Set-ItemProperty $config -Name Trace -Value 1 -Type DWord }
try {
    $saved = Set-Language 042a
    foreach ($kind in $Kinds) {
        Write-Host "==> $kind"
        $to = Open-Kind $kind
        if ($to -is [string]) { Write-Host "  (bỏ qua: $to)"; $skipped += $kind; continue }
        # Firefox vừa mở trên máy chậm có khi chưa nhận phím nào. Thử bằng chữ số, bộ gõ không đụng tới; ca đầu sẽ xoá.
        for ($i = 0; $kind -like 'firefox-*' -and $i -lt 15; $i++) {
            & $exe type-window "hwnd:$($to.Window)" '0' $Gap keep | Out-Null; Start-Sleep 1
            if ("$(& $to.Read)".Contains('0')) { if ($i) { Write-Host "  (cửa sổ nhận phím ở lần thử $($i + 1))" }; break }
        }
        foreach ($c in $cases) {
            if ($Only -and $c[0] -notmatch $Only) { continue }
            $want = $c[1]
            # Thanh địa chỉ: Enter là mở trang. Ô một dòng bỏ Enter nên mũi tên đi qua chỗ xuống dòng thì lệch.
            if (($kind -eq 'firefox-diachi' -and $c[0].Contains('⏎')) -or ($Ca -and $kind -like '*-dong' -and $c[0] -match '⏎.*[←→]')) { continue }
            if ($kind -like '*-dong') { $want = $want -replace "`n", '' }
            # Trừ Firefox, các khung này nhận chữ qua IMM32, không cho đọc lại chữ đã gõ: từ đầu câu Anh không sửa lại được.
            if ($kind -notlike 'firefox-*') { $want = $want -creplace '^This option', 'Thí option' }
            # Câu Anh, câu viết sai chính tả thì hai loại ô ra khác nhau; dãy sinh ngẫu nhiên đã bỏ những dãy ấy.
            # Writer tự đổi dấu nháy thẳng thành nháy cong.
            if ($kind -like 'writer-*' -and $want.Contains('"')) { continue }
            if ($kind -like 'writer-*') { $want = $want -replace "'", [string][char]0x2019 }
            $clear = '→Ⓐ⌫'
            if ($kind -like '*-lag') {
                & $exe type-window "hwnd:$($to.Window)" $clear $Gap keep | Out-Null; Start-Sleep -Milliseconds 700; $clear = ''
            }
            & $exe type-window "hwnd:$($to.Window)" "$clear$($c[0] -replace '"', '\"')→" $Gap keep | Out-Null
            if ($LASTEXITCODE) { Check $c[0] 'không gõ được vào cửa sổ thử' $want; continue }
            # Ứng dụng thử ghi tệp ngay trong luồng của ô nhập: ổ đĩa bận thì cả ô khựng theo, chữ tới muộn vài giây.
            for ($i = 0; $i -lt 50; $i++) {
                Start-Sleep -Milliseconds 100; $got = & $to.Read
                # Writer tự viết hoa chữ đầu câu.
                if ($got -ceq $want -or $kind -like 'writer-*' -and $got -and $got.Substring(1) -ceq $want.Substring(1) -and $got[0] -eq $want[0]) { $got = $want; break }
            }
            if ($i -in 15..49) { Write-Host "  (đợi chữ $(($i + 1) * 100) ms)" }
            Check $c[0] $got $want
            if ($DoiVe -or $Ca) {
                # Vết chỉ có tên sự kiện và phím bổ trợ, không có chữ đã gõ. Lần đổi V/E cuối một ca chỉ lộ ra ở ca sau, nên in
                # cả vết của ca trước. Sai thì đổi lại một lần cho ca sau bắt đầu đúng.
                if ($got -cne $want) {
                    # Lỡ một lần đổi V/E thì mọi ca sau đều sai theo: ba vết đầu là đủ.
                    if ($script:failed -le 3) { foreach ($t in "$trace.truoc", $trace) { Write-Host "      -- vết"; Get-Content $t -Encoding UTF8 -Tail 150 -ErrorAction SilentlyContinue | ForEach-Object { Write-Host "      $_" } } }
                    if ($DoiVe) { & $exe type-window "hwnd:$($to.Window)" '⇄' $Gap keep | Out-Null }
                }
                Move-Item $trace "$trace.truoc" -Force -ErrorAction SilentlyContinue
            }
        }
    }
} finally {
    Remove-ItemProperty $config -Name Trace -ErrorAction SilentlyContinue
    Remove-Item $trace, "$trace.truoc" -ErrorAction SilentlyContinue
    if ($saved -and $saved -ne '042a') { Set-Language $saved | Out-Null }
    $running | ForEach-Object { if (-not $_.HasExited) { Stop-Process -Id $_.Id -Force -ErrorAction SilentlyContinue } }
    # Firefox và LibreOffice tự mở lại mình bằng tiến trình khác: tìm theo thư mục hồ sơ tạm.
    $leaf = Split-Path $tmp -Leaf
    @(Get-CimInstance Win32_Process -Filter "Name='firefox.exe' OR Name='soffice.exe' OR Name='soffice.bin'") | Where-Object { "$($_.CommandLine)".Contains($leaf) } | ForEach-Object { Stop-Process -Id $_.ProcessId -Force -ErrorAction SilentlyContinue }
    if (-not $DaCai) { & "$PSScriptRoot\dll-thu.ps1" -Off }
    if ($null -eq $oldMethod) { Remove-ItemProperty $config -Name InputMethod -ErrorAction SilentlyContinue } else { Set-ItemProperty $config -Name InputMethod -Value $oldMethod -Type DWord }
    Start-Sleep -Milliseconds 800; Remove-Item $tmp -Recurse -Force -ErrorAction SilentlyContinue
}
$crashes = & "$PSScriptRoot\sap.ps1" -Since $started
if ($crashes) { $script:failed += $crashes }
Write-Host "`n$script:passed ca đúng, $script:failed ca sai$(if ($skipped) { ", bỏ qua: $($skipped -join ', ')" })"
if ($script:failed -or -not $script:passed) { exit 1 }
