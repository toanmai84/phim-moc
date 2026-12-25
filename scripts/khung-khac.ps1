# Gõ phím thật vào ô nhập của các bộ khung giao diện khác Windows: Qt (Telegram, VLC, Anki, OBS…) và
# Tk (phần mềm Python). Cả hai nhận chữ qua IMM32 theo cách riêng.
# Cách chạy: .\scripts\khung-khac.ps1 -Python <python.exe có PySide6 hoặc PyQt6> (cần tiền cảnh khoảng
# một phút, sau scripts\e2e.ps1). Khung nào Python đó không có thì bỏ qua và nói rõ.
param([Parameter(Mandatory)][string]$Python, [string[]]$Kinds = @('qt-doan', 'qt-dong', 'tk-doan', 'tk-dong'), [int]$Gap = 20, [string]$Only = '')
$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = [Text.Encoding]::UTF8
Set-Location (Split-Path $PSScriptRoot -Parent)
$Kinds = @($Kinds -split ',' | ForEach-Object { $_.Trim() })
$exe = 'target\x86_64-pc-windows-msvc\release\phimmoc-e2e.exe'
$tmp = Join-Path $env:TEMP "phimmoc-khung-$PID"; New-Item -ItemType Directory $tmp | Out-Null
$script:failed = 0; $script:passed = 0
function Check([string]$name, [string]$got, [string]$want) {
    if ($got -ceq $want) { $script:passed++; Write-Host "  đúng: $name -> $($got -replace "`n", '⏎')" }
    else { $script:failed++; Write-Host "  SAI : $name -> '$($got -replace "`n", '⏎')'`n        mong '$($want -replace "`n", '⏎')'" }
}
# Cửa sổ thử ghi chữ của ô nhập ra tệp mỗi 50 ms.
$app = @'
import sys, os
kind, out = sys.argv[1], sys.argv[2]
title = "PhimMocKhung-" + kind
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
    a = W.QApplication([]); m = kind == "qt-doan"; w = W.QPlainTextEdit() if m else W.QLineEdit()
    w.setWindowTitle(title); w.resize(700, 200); w.show(); w.activateWindow()
    t = C.QTimer(); t.timeout.connect(lambda: save(w.toPlainText() if m else w.text())); t.start(50)
    (a.exec if hasattr(a, "exec") else a.exec_)()
else:
    import tkinter as T
    r = T.Tk(); r.title(title); m = kind == "tk-doan"; w = T.Text(r, height=6) if m else T.Entry(r, width=80)
    w.pack(); w.focus_force()
    def tick(): save(w.get("1.0", "end-1c") if m else w.get()); r.after(50, tick)
    tick(); r.mainloop()
'@
[IO.File]::WriteAllText("$tmp\o.py", $app)
# Mũi tên cuối mỗi câu chốt từ đang gõ: hai khung này không kể chữ đang ghép là nội dung của ô.
$cases = @(
    @('Vieejt Nam', 'Việt Nam'), @('Tooi ddi hocj, banj!', 'Tôi đi học, bạn!'), @('VIEEJT NAM', 'VIỆT NAM'),
    @('Quynhf cuuws thuowr dduwocj', 'Quỳnh cứu thuở được'), @('yes, user ddejppp', 'yes, user đẹppp'),
    @('Vieejt⌫c', 'Việc'), @('Vieej←s', 'Visệ'), @('xin chaofⒶTooi', 'Tôi'), @('1. Vieejt 65w', '1. Việt 65w'),
    @('the list is on the last page of this book. ', 'the list is on the last page of this book. '),
    @('Thank you for your email, been em last nuwax goij', 'Thank you for your email, bên em lát nữa gọi'),
    @('team been em last nuwax ', 'team bên em lát nữa '), @("Vieejt⏎Nam", "Việt`nNam"),
    # Tk từng coi mã của chữ là mã phím: "y" là F10, "t" là F5, "." là Delete, "!" là Page Up.
    @('try: type(xyz). "pqr" - quaf, quyf!', 'try: type(xyz). "pqr" - quà, quỳ!'), @('Vox vix nif, ys ow!', 'Võ vĩ nì, ý ơ!'), @('VieejtⒶ', 'Việt')
)
$running = @()
& "$PSScriptRoot\dll-thu.ps1"
try {
    foreach ($kind in $Kinds) {
        Write-Host "==> $kind"
        $file = "$tmp\$kind.txt"
        $si = New-Object Diagnostics.ProcessStartInfo (Resolve-Path $Python).Path, "-B `"$tmp\o.py`" $kind `"$file`""
        $si.UseShellExecute = $false; $si.CreateNoWindow = $true; $si.RedirectStandardError = $true
        $p = [Diagnostics.Process]::Start($si); $running += $p
        for ($i = 0; $i -lt 100 -and -not (Test-Path $file) -and -not $p.HasExited; $i++) { Start-Sleep -Milliseconds 100 }
        if ($p.HasExited) { Write-Host "  (bỏ qua: $(($p.StandardError.ReadToEnd().Trim() -split "`n")[-1]))"; continue }
        Start-Sleep -Milliseconds 700
        if (-not $saved) { $saved = & $exe language "PhimMocKhung-$kind" 042a }
        foreach ($c in $cases) {
            if ($Only -and $c[0] -notmatch $Only) { continue }
            $want = $c[1]
            if ($kind -like '*-dong') { $want = $want -replace "`n", '' }
            & $exe type-window "PhimMocKhung-$kind" "→Ⓐ⌫$($c[0] -replace '"', '\"')→" $Gap keep | Out-Null
            if ($LASTEXITCODE) { Check $c[0] 'không gõ được vào cửa sổ thử' $want; continue }
            for ($i = 0; $i -lt 15; $i++) { Start-Sleep -Milliseconds 100; $got = [IO.File]::ReadAllText($file); if ($got -ceq $want) { break } }
            Check $c[0] $got $want
        }
    }
} finally {
    if ($saved -and $saved -ne '042a' -and $kind) { & $exe language "PhimMocKhung-$kind" $saved | Out-Null }
    $running | ForEach-Object { if (-not $_.HasExited) { Stop-Process -Id $_.Id -Force -ErrorAction SilentlyContinue } }
    & "$PSScriptRoot\dll-thu.ps1" -Off
    Start-Sleep -Milliseconds 300; Remove-Item $tmp -Recurse -ErrorAction SilentlyContinue
}
Write-Host "`n$script:passed ca đúng, $script:failed ca sai"
if ($script:failed -or -not $script:passed) { exit 1 }
