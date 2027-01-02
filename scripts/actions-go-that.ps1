# Chạy TRÊN MÁY DÙNG MỘT LẦN của GitHub Actions (build.yml): cài bộ cài vừa build rồi gõ phím thật vào các ứng dụng,
# hoặc đo độ trễ cạnh bản đang phát hành. Bộ cài và chương trình gõ thử nằm sẵn trong thư mục in\.
# -Bai: man-hinh (chụp cửa sổ ở nhiều cỡ màn hình), notepad, o-nhap, noi-khac, cham, trinh-duyet, firefox, java, gtk, writer, qt-tk, tra-tan
# Thử rộng (thu-rong.yml): explorer, terminal, electron, code, brave, wordpad, viet-hoa, khay, may-arm, và các bài gõ dãy phím ngẫu
# nhiên nn-co-dien, nn-web, nn-electron, nn-firefox, nn-khung; doi-ve (Ctrl+Shift nhiều lần, có vết). -Hat: hạt giống. -Ban cu: cài bản đang phát hành để so.
param([Parameter(Mandatory)][string]$Bai, [string]$Hat = '7', [ValidateSet('moi', 'cu')][string]$Ban = 'moi')
$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = [Text.Encoding]::UTF8
Set-Location (Split-Path $PSScriptRoot -Parent)
if ($env:GITHUB_ACTIONS -ne 'true' -or $env:RUNNER_ENVIRONMENT -ne 'github-hosted') { Write-Host 'Chỉ chạy trên máy của GitHub Actions.'; exit 2 }
$dir = 'C:\Program Files\PhimMoc'
$e2e = 'target\x86_64-pc-windows-msvc\release\phimmoc-e2e.exe'
function Install([string]$setup) {
    $p = Start-Process $setup '--install --silent' -PassThru -Wait
    if ($p.ExitCode) { throw "$setup không cài được (mã $($p.ExitCode))" }
    Write-Host "Đã cài $((Get-Item "$dir\phimmoc-settings.exe").VersionInfo.ProductVersion)"
}
New-Item -ItemType Directory -Force target\x86_64-pc-windows-msvc\release, target\i686-pc-windows-msvc\release, dist\x64, dist\x86 | Out-Null
Copy-Item in\e2e-x64.exe $e2e
Copy-Item in\e2e-x86.exe target\i686-pc-windows-msvc\release\phimmoc-e2e.exe
# Bài tra tấn: dist\ giữ bản đang phát hành, dll-thu.ps1 bật tắt nó cạnh bản mới đã cài.
$arm = $env:PROCESSOR_ARCHITECTURE -eq 'ARM64'
if ($Bai -eq 'tra-tan' -or $Ban -eq 'cu') { Install in\phimmoc-cu.exe } else { Install in\phimmoc-setup.exe }
# Máy ARM64 không có DLL x64 riêng: các bài ở đó chỉ thử bản đã cài (-DaCai).
if (-not $arm) { foreach ($a in 'x64', 'x86') { Copy-Item "$dir\$a\phimmoc_tsf.dll" "dist\$a" } }
Copy-Item "$dir\phimmoc-settings.exe" dist
icacls dist /grant '*S-1-15-2-1:(OI)(CI)(RX)' '*S-1-15-2-2:(OI)(CI)(RX)' /T /Q | Out-Null
if ($Bai -eq 'tra-tan') { Install in\phimmoc-setup.exe }
Start-Sleep 15
# Máy vừa bật có khi chưa đưa phím tới cửa sổ nào. Đợi một ô nhập thường nhận được chữ số rồi mới bắt đầu.
$probe = "$env:TEMP\phimmoc-mo-dau.txt"; $box = Start-Process $e2e -ArgumentList 'host-edit', "`"$probe`"", 'modau' -PassThru
for ($i = 1; $i -le 30; $i++) {
    if ($i % 10 -eq 0) { & "$PSScriptRoot\may-github.ps1" }
    Start-Sleep 1; & $e2e type-window PhimMocEditmodau '0' 20 keep | Out-Null; Start-Sleep -Milliseconds 500
    if ((Get-Content $probe -Raw -ErrorAction SilentlyContinue) -like '*0*') { break }
}
Write-Host "Máy nhận phím ở lần thử $i"
Stop-Process -Id $box.Id -Force -ErrorAction SilentlyContinue; Remove-Item $probe -ErrorAction SilentlyContinue
if ($i -gt 30) { throw 'máy này không đưa phím tới cửa sổ nào' }

# Độ trễ ở giữa và ở phím thứ 99/100 của từng phần, trung vị của các vòng.
function Middle($numbers) { $s = @($numbers | Sort-Object); $s[[int][Math]::Floor($s.Count / 2)] }
function Compare-Latency {
    $seen = @{ cu = @{}; moi = @{} }
    foreach ($round in 1..5) {
        foreach ($ban in 'cu', 'moi') {
            if ($ban -eq 'cu') { & "$PSScriptRoot\dll-thu.ps1" } else { & "$PSScriptRoot\dll-thu.ps1" -Off }
            foreach ($line in @(& $e2e stress do-tre)) {
                if ("$line" -match '^\s+(.+?): \d+ phím, giữa ([\d.]+)(ms|µs), 99% dưới ([\d.]+)(ms|µs)') {
                    $n = $Matches; $ms = { param($v, $u) [double]::Parse($v, [Globalization.CultureInfo]::InvariantCulture) / $(if ($u -eq 'ms') { 1 } else { 1000 }) }
                    if (-not $seen[$ban][$n[1]]) { $seen[$ban][$n[1]] = @{ giua = @(); p99 = @() } }
                    $seen[$ban][$n[1]].giua += & $ms $n[2] $n[3]; $seen[$ban][$n[1]].p99 += & $ms $n[4] $n[5]
                }
            }
        }
    }
    & "$PSScriptRoot\dll-thu.ps1" -Off
    if ($seen.moi.Count -lt 3 -or $seen.cu.Count -lt 3) { Write-Host '  SAI : không đo được độ trễ'; return 1 }
    $slow = 0
    foreach ($part in $seen.moi.Keys) {
        foreach ($what in @('giua', 1.25, 0.5), @('p99', 1.5, 2)) {
            $old = Middle $seen.cu[$part][$what[0]]; $new = Middle $seen.moi[$part][$what[0]]
            # Máy GitHub nhanh chậm thất thường: ngưỡng rộng, nhưng đo xen kẽ trên cùng một máy.
            $ok = $new -le $old * $what[1] + $what[2]
            Write-Host ('  {0}: {1}, {2}: bản đang phát hành {3:N2} ms, bản này {4:N2} ms' -f $(if ($ok) { 'đúng' } else { 'SAI ' }), $part, $what[0], $old, $new)
            if (-not $ok) { $slow++ }
        }
    }
    $slow
}

$ErrorActionPreference = 'Continue'
$bad = 0
# Tiến trình riêng: script không gọi `exit` thì $LASTEXITCODE còn lại từ một lệnh bên trong nó.
function Run([string]$name, [string[]]$with) {
    powershell.exe -NoProfile -ExecutionPolicy Bypass -File "$PSScriptRoot\$name.ps1" @with | Out-Host
    if ($LASTEXITCODE) { $script:bad++ }
}
function Get-Electron { New-Item -ItemType Directory -Force C:\electron | Out-Null; npm install electron --prefix C:\electron --no-fund --no-audit 2>&1 | Select-Object -Last 3 | Out-Host
    # npm không còn chạy bước tải của gói này.
    node C:\electron\node_modules\electron\install.js 2>&1 | Select-Object -Last 3 | Out-Host
    if (-not (Test-Path C:\electron\node_modules\electron\dist\electron.exe)) { throw 'không tải được Electron' }
}
function Get-Brave {
    choco install brave -y --no-progress | Select-Object -Last 3
    $want = 'C:\Program Files\BraveSoftware'
    foreach ($i in 1..60) {
        $found = "$env:ProgramFiles", "${env:ProgramFiles(x86)}", "$env:LOCALAPPDATA" | ForEach-Object { "$_\BraveSoftware" } | Where-Object { Test-Path "$_\Brave-Browser\Application\brave.exe" } | Select-Object -First 1
        if ($found) { break }; Start-Sleep 2
    }
    if (-not $found) { throw 'không cài được Brave' }
    if ($found -ne $want) { if (Test-Path $want) { Rename-Item $want "BraveSoftware-cu" }; New-Item -ItemType Junction $want -Target $found | Out-Null }
}
switch ($Bai) {
    'man-hinh' { Run man-hinh '-Out', 'C:\anh', '-Setup', 'in\phimmoc-setup.exe' }
    'notepad' { choco install notepadplusplus.install -y --no-progress | Select-Object -Last 3; Run real-apps '-Apps', 'Notepad,Notepad++' }
    'o-nhap' { Run o-nhap '-Apps', 'WinForms,WPF,Edge,Chrome', '-DaCai' }
    'noi-khac' { Run noi-khac '-DaCai'; Run noi-khac '-DaCai', '-X86' }
    'cham' { Run cham '-DaCai'; Run cham '-DaCai', '-X86' }
    'trinh-duyet' { Run real-apps '-Apps', 'Edge,Chrome' }
    'firefox' { Run khung-khac '-Kinds', 'firefox-doan,firefox-dong,firefox-ce' }
    'java' { Run khung-khac '-Kinds', 'swing-doan,swing-dong,swing-lag', '-Java', "$env:JAVA_HOME_21_X64\bin\java.exe" }
    'gtk' {
        C:\msys64\usr\bin\bash.exe -lc 'pacman -Sy --noconfirm --needed mingw-w64-ucrt-x86_64-gtk3 mingw-w64-ucrt-x86_64-gtk4 mingw-w64-ucrt-x86_64-python-gobject' | Select-Object -Last 3
        Run khung-khac '-Kinds', 'gtk3-doan,gtk3-dong,gtk4-doan,gtk4-dong,gtk3-lag,gtk4-lag', '-Gtk', 'C:\msys64\ucrt64\bin\python.exe'
    }
    'writer' { choco install libreoffice-fresh -y --no-progress | Select-Object -Last 5; Run khung-khac '-Kinds', 'writer-doan' }
    'qt-tk' { python -m pip install -q PySide6-Essentials; Run khung-khac '-Kinds', 'qt-doan,qt-dong,qt-lag,tk-doan,tk-dong,tk-lag', '-Python', (Get-Command python).Source }
    'explorer' { Run real-apps '-Apps', 'Explorer', '-DaCai', '-Gaps', '40,12' }
    'terminal' {
        if (-not (Get-Command wt.exe -ErrorAction SilentlyContinue)) { choco install microsoft-windows-terminal -y --no-progress | Select-Object -Last 3 }
        Run real-apps '-Apps', 'Terminal', '-DaCai'
        Run real-apps '-Apps', 'Terminal', '-DaCai', '-Gaps', '12', '-Ca', "120:$Hat"
    }
    'electron' { Get-Electron; Run real-apps '-Apps', 'Electron', '-DaCai' }
    'code' { choco install vscode -y --no-progress | Select-Object -Last 3; Run real-apps '-Apps', 'Code', '-DaCai' }
    'brave' { Get-Brave; Run real-apps '-Apps', 'Brave', '-DaCai'; Run o-nhap '-Apps', 'Brave', '-DaCai', '-Only', 'mail,text,ce,ta,chat,muon,chude,diachi' }
    'an-danh' { Run o-nhap '-Apps', 'Edge,Chrome', '-DaCai', '-AnDanh', '-Only', 'mail,thu,pw,text,ce' }
    'wordpad' { Run real-apps '-Apps', 'WordPad', '-DaCai'; Run real-apps '-Apps', 'WordPad', '-DaCai', '-Gaps', '12', '-Ca', "100:$Hat" }
    'viet-hoa' { Run o-nhap '-Apps', 'WPF,Edge,Chrome', '-VietHoa', '-DaCai' }
    'khay' { Run khay }
    'may-arm' {
        Run real-apps '-Apps', 'Notepad,Edge,Terminal,Explorer', '-DaCai'
        Run real-apps '-Apps', 'Notepad,Edge,Terminal', '-DaCai', '-Gaps', '40', '-Ca', "60:$Hat"
        Run noi-khac '-DaCai'
    }
    'nn-co-dien' {
        choco install notepadplusplus.install -y --no-progress | Select-Object -Last 3
        Run real-apps '-Apps', 'Notepad,Notepad++', '-DaCai', '-Gaps', '4,25', '-Ca', "120:$Hat"
        Run real-apps '-Apps', 'Notepad,Notepad++', '-DaCai', '-Gaps', '12', '-Ca', "80:$Hat", '-Kieu', 'vni'
    }
    'nn-web' {
        Run real-apps '-Apps', 'Edge,Chrome', '-DaCai', '-Gaps', '4,25', '-Ca', "100:$Hat"
        Run real-apps '-Apps', 'Chrome', '-DaCai', '-Gaps', '12', '-Ca', "80:$Hat", '-Kieu', 'vni'
    }
    'nn-electron' {
        Get-Electron; Get-Brave; choco install vscode -y --no-progress | Select-Object -Last 3
        Run real-apps '-Apps', 'Electron,Code,Brave', '-DaCai', '-Gaps', '4,25', '-Ca', "80:$Hat"
    }
    'nn-firefox' {
        Run khung-khac '-Kinds', 'firefox-diachi', '-DaCai'
        Run khung-khac '-Kinds', 'firefox-doan,firefox-dong,firefox-ce', '-DaCai', '-Gap', '12', '-Ca', "80:$Hat"
        Run khung-khac '-Kinds', 'firefox-doan,firefox-diachi', '-DaCai', '-Gap', '4', '-Ca', "60:1$Hat", '-Kieu', 'vni'
    }
    'doi-ve' {
        python -m pip install -q PySide6-Essentials
        C:\msys64\usr\bin\bash.exe -lc 'pacman -Sy --noconfirm --needed mingw-w64-ucrt-x86_64-gtk3 mingw-w64-ucrt-x86_64-python-gobject' | Select-Object -Last 3
        Run khung-khac '-Kinds', 'qt-doan,qt-lag,tk-doan,gtk3-doan,swing-doan', '-DaCai', '-Gap', '12', '-DoiVe', '120', '-Python', (Get-Command python).Source, '-Java', "$env:JAVA_HOME_21_X64\bin\java.exe", '-Gtk', 'C:\msys64\ucrt64\bin\python.exe'
    }
    'nn-khung' {
        python -m pip install -q PySide6-Essentials
        C:\msys64\usr\bin\bash.exe -lc 'pacman -Sy --noconfirm --needed mingw-w64-ucrt-x86_64-gtk3 mingw-w64-ucrt-x86_64-gtk4 mingw-w64-ucrt-x86_64-python-gobject' | Select-Object -Last 3
        Run khung-khac '-Kinds', 'qt-doan,qt-lag,tk-doan,swing-doan,swing-lag,gtk3-doan,gtk4-doan', '-DaCai', '-Gap', '12', '-Ca', "50:$Hat", '-Python', (Get-Command python).Source, '-Java', "$env:JAVA_HOME_21_X64\bin\java.exe", '-Gtk', 'C:\msys64\ucrt64\bin\python.exe'
    }
    'tra-tan' {
        Write-Host '==> Độ trễ, đo xen kẽ hai bản'; $bad += Compare-Latency
        foreach ($part in 'ro', 'ngam', 'chua-cau', 'go-tat') { & $e2e stress $part; if ($LASTEXITCODE) { $bad++ } }
    }
    default { Write-Host "Không có bài $Bai"; $bad = 1 }
}
$faults = (Get-ItemProperty HKCU:\Software\PhimMoc -ErrorAction SilentlyContinue).Faults
if ($faults) { Write-Host "SAI : lỗi nội bộ của bộ gõ: $faults"; $bad++ }
if ($bad) { exit 1 }
