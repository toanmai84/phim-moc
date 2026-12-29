# Cổng quyền riêng tư, xem file chạy: không được có đường nào ra mạng.
# Cách chạy: .\scripts\khong-mang.ps1 [-Files a.dll,b.exe]
param([string[]]$Files = @('target\x86_64-pc-windows-msvc\release\phimmoc_tsf.dll', 'target\i686-pc-windows-msvc\release\phimmoc_tsf.dll',
        'target\x86_64-pc-windows-msvc\release\phimmoc-settings.exe', 'target\x86_64-pc-windows-msvc\release\phimmoc-setup.exe'))
$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = [Text.Encoding]::UTF8
Set-Location (Split-Path $PSScriptRoot -Parent)
$failed = 0
function Fail([string]$why) { Write-Host "SAI: $why"; $script:failed++ }

# Khai những gì được dùng, không phải những gì bị cấm: thư viện lạ nào cũng phải có người xem rồi mới thêm vào đây.
$allowed = 'advapi32', 'api-ms-win-core-synch-l1-2-0', 'bcryptprimitives', 'combase', 'comctl32', 'comdlg32', 'dwmapi', 'gdi32', 'imm32',
    'kernel32', 'ntdll', 'ole32', 'oleaut32', 'shell32', 'user32', 'uxtheme', 'wtsapi32'
# Nạp lúc đang chạy thì không có trong bảng import: tìm tên trong cả file. Bộ cài mang ba file kia trong mình nên được xét hết.
$network = 'ws2_32', 'wsock32', 'mswsock', 'winhttp', 'wininet', 'urlmon', 'dnsapi', 'iphlpapi', 'webio', 'httpapi', 'websocket.dll', 'netapi32',
    'rasapi32', 'qmgr', 'msxml', 'WinHttpRequest', 'XMLHTTP', 'Windows.Web', 'Windows.Networking', 'InternetOpen', 'URLDownload', 'WSAStartup', 'getaddrinfo'
# Địa chỉ web duy nhất: trang của dự án, mở bằng trình duyệt khi người dùng bấm. Còn lại là tên lược đồ trong manifest.
$addresses = '^https://github\.com/toanmai84/phim-moc(/|$)', '^http://schemas\.microsoft\.com/'

function Get-Imports([byte[]]$d) {
    $u16 = { param($o) [BitConverter]::ToUInt16($d, $o) }; $u32 = { param($o) [BitConverter]::ToUInt32($d, $o) }
    $pe = & $u32 60; $optional = $pe + 24
    $dirs = $optional + $(if ((& $u16 $optional) -eq 0x20b) { 112 } else { 96 })
    $table = $optional + (& $u16 ($pe + 20))
    $sections = for ($i = 0; $i -lt (& $u16 ($pe + 6)); $i++) {
        $s = $table + 40 * $i
        [pscustomobject]@{ Size = [Math]::Max((& $u32 ($s + 8)), (& $u32 ($s + 16))); At = & $u32 ($s + 12); Raw = & $u32 ($s + 20) }
    }
    $place = { param($rva) foreach ($s in $sections) { if ($rva -ge $s.At -and $rva -lt $s.At + $s.Size) { return $rva - $s.At + $s.Raw } }; throw "RVA $rva" }
    # Import thường (mục 1) và import trễ (mục 13): (mục, cỡ một dòng, chỗ ghi tên).
    foreach ($kind in @(1, 20, 12), @(13, 32, 4)) {
        $rva = & $u32 ($dirs + 8 * $kind[0]); if (-not $rva) { continue }
        for ($row = & $place $rva; $name = & $u32 ($row + $kind[2]); $row += $kind[1]) {
            $at = & $place $name; $end = [Array]::IndexOf($d, [byte]0, [int]$at)
            [Text.Encoding]::ASCII.GetString($d, $at, $end - $at).ToLower() -replace '\.dll$'
        }
    }
}

foreach ($f in $Files) {
    if (-not (Test-Path $f)) { Fail "không có file $f"; continue }
    $bytes = [IO.File]::ReadAllBytes((Resolve-Path $f).Path)
    $imports = @(Get-Imports $bytes | Sort-Object -Unique)
    if (-not $imports) { Fail "$f không đọc được bảng import" }
    foreach ($i in $imports) { if ($i -notin $allowed) { Fail "$f dùng thư viện chưa khai: $i" } }
    # Mỗi byte một ký tự; bỏ byte 0 thì chữ UTF-16 hiện ra như chữ thường.
    $text = [Text.Encoding]::GetEncoding(28591).GetString($bytes)
    foreach ($t in $text, $text.Replace("`0", '')) {
        foreach ($n in $network) { if ($t.IndexOf($n, [StringComparison]::OrdinalIgnoreCase) -ge 0) { Fail "$f có chữ '$n'" } }
        foreach ($m in [regex]::Matches($t, '(?i)\b(https?|ftp|wss?)://[\w.-]+[\w./#?=&%-]*')) {
            if (-not ($addresses | Where-Object { $m.Value -match $_ })) { Fail "$f có địa chỉ lạ: $($m.Value)" }
        }
    }
    Write-Host "  $f`: $($imports.Count) thư viện"
}

# Thư viện Rust có mặt trong bản phát hành (không tính công cụ build và bài thử).
$ErrorActionPreference = 'Continue'
$crates = @(cargo tree --locked --workspace --exclude phimmoc-e2e -e normal --prefix none --target all -f '{p}' 2>$null | ForEach-Object { ($_ -split ' ')[0] } | Where-Object { $_ } | Sort-Object -Unique)
if ($LASTEXITCODE -or -not $crates) { Fail 'cargo tree không chạy được' }
foreach ($c in $crates) { if ($c -notmatch '^(phimmoc-(config|engine|keyboard|resource|settings|setup|tsf)|windows(-\w+)*|unicode-normalization|tinyvec|proc-macro2|quote|syn|unicode-ident)$') { Fail "thư viện Rust chưa khai: $c" } }
foreach ($m in Select-String -Path crates\*\Cargo.toml -Pattern 'Win32_Network|Win32_Web|"Networking|"Web') { Fail "$($m.Path):$($m.LineNumber) xin phần mạng của Windows" }
Write-Host "  Rust: $($crates -join ', ')"
if ($failed) { Write-Host "THẤT BẠI: $failed chỗ"; exit 1 }
Write-Host 'Không có đường nào ra mạng.'
