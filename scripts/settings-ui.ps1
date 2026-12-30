# Thử cửa sổ cài đặt: bấm nút, thêm/sửa/xoá gõ tắt bằng thông điệp (không cần tiền cảnh, không
# đụng bàn phím), rồi so với registry. Dùng khoá registry riêng, xoá khi xong.
# Cách chạy: .\scripts\settings-ui.ps1 [-Exe đường-dẫn] [-Shot ảnh.png] [-Clipboard]
# -Clipboard: thử cả nút Dán, Chép (ghi đè khay nhớ tạm, nên chỉ dùng trong Sandbox).
# -Repair: bấm "Kiểm tra bộ gõ…" rồi sửa thật danh sách bàn phím, cũng chỉ dùng trong Sandbox.
param([string]$Exe = 'dist\phimmoc-settings.exe', [string]$Shot = '', [switch]$Clipboard, [switch]$Repair)
$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = [Text.Encoding]::UTF8
Set-Location (Split-Path $PSScriptRoot -Parent)
Add-Type -AssemblyName System.Drawing
Add-Type -Namespace PM -Name W -MemberDefinition @'
[DllImport("user32.dll")] public static extern IntPtr GetWindowDC(IntPtr h);
[DllImport("user32.dll")] public static extern int ReleaseDC(IntPtr h, IntPtr dc);
[DllImport("gdi32.dll")] public static extern bool BitBlt(IntPtr d, int x, int y, int w, int h, IntPtr s, int sx, int sy, uint r);
[DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindowW(string c, string t);
[DllImport("user32.dll")] public static extern IntPtr GetDlgItem(IntPtr h, int id);
[DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr SendMessageW(IntPtr h, uint m, IntPtr w, string l);
[DllImport("user32.dll", EntryPoint = "SendMessageW")] public static extern IntPtr Send(IntPtr h, uint m, IntPtr w, IntPtr l);
[DllImport("user32.dll", EntryPoint = "PostMessageW")] public static extern bool Post(IntPtr h, uint m, IntPtr w, IntPtr l);
[DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
[DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
[DllImport("user32.dll")] public static extern bool IsWindowEnabled(IntPtr h);
[DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
[DllImport("user32.dll")] public static extern int GetWindowThreadProcessId(IntPtr h, out int pid);
[DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetClassNameW(IntPtr h, System.Text.StringBuilder s, int n);
delegate bool Each(IntPtr h, IntPtr l);
[DllImport("user32.dll")] static extern bool EnumWindows(Each f, IntPtr l);
[DllImport("user32.dll")] static extern bool EnumChildWindows(IntPtr p, Each f, IntPtr l);
[DllImport("user32.dll")] static extern int GetDlgCtrlID(IntPtr h);
static string Class(IntPtr h) { var s = new System.Text.StringBuilder(64); GetClassNameW(h, s, 64); return s.ToString(); }
// Hộp thoại đang hiện của tiến trình (hộp chọn file, hộp thông báo).
public static IntPtr Dialog(int pid) {
    IntPtr found = IntPtr.Zero;
    EnumWindows((h, l) => { int p; GetWindowThreadProcessId(h, out p); if (p == pid && IsWindowVisible(h) && Class(h) == "#32770") { found = h; return false; } return true; }, IntPtr.Zero);
    return found;
}
// Ô nhập tên file (1148 khi mở, 1001 khi lưu).
public static IntPtr NameBox(IntPtr d) {
    IntPtr found = IntPtr.Zero;
    EnumChildWindows(d, (h, l) => { int id = GetDlgCtrlID(h); if (Class(h) == "Edit" && (id == 1148 || id == 1001) && IsWindowVisible(h)) { found = h; return false; } return true; }, IntPtr.Zero);
    return found;
}
public struct RECT { public int L, T, R, B; }
'@
[void][PM.W]::SetProcessDPIAware()
$key = "Software\PhimMoc\UI-$PID"; $reg = "HKCU:\$key"
$env:PHIMMOC_SETTINGS_KEY = $key
$script:failed = 0; $script:names = @()
function Check([string]$name, $got, $want) {
    if ("$got" -ceq "$want") { Write-Host "  đúng: $name" } else { Write-Host "  SAI : $name -> '$got' (mong '$want')"; $script:failed++; $script:names += $name }
}
function Value([string]$sub, [string]$name) { if (Test-Path "$reg\$sub") { (Get-Item "$reg\$sub").GetValue($name) } }
$z = [IntPtr]::Zero
# Nội dung các trang nằm trong khung cuộn (161), hàng nút cuối nằm ngay trong cửa sổ.
function Item([int]$id) {
    $i = [PM.W]::GetDlgItem($script:h, $id)
    if ($i -eq $z) { $i = [PM.W]::GetDlgItem([PM.W]::GetDlgItem($script:h, 161), $id) }
    if ($i -eq $z) { throw "Không có ô số $id" }
    $i
}
# Chọn trang như bấm vào thẻ: 0 kiểu gõ, 1 phím tắt V/E, 2 gõ tắt, 3 từng ứng dụng.
function Page([int]$page) { [void][PM.W]::Send((Item 160), 0x1330, [IntPtr]$page, $z); Start-Sleep -Milliseconds 80 }
function Click([int]$id) { [void][PM.W]::Send((Item $id), 0xF5, $z, $z); Start-Sleep -Milliseconds 80 }
function Put([int]$id, [string]$t) { [void][PM.W]::SendMessageW((Item $id), 0xC, $z, $t) }
function Read-Text([IntPtr]$h) { $n = [PM.W]::Send($h, 0xE, $z, $z).ToInt64(); $p = [Runtime.InteropServices.Marshal]::AllocHGlobal(2 * $n + 2); [void][PM.W]::Send($h, 0xD, [IntPtr]($n + 1), $p); $s = [Runtime.InteropServices.Marshal]::PtrToStringUni($p); [Runtime.InteropServices.Marshal]::FreeHGlobal($p); $s }
function Text([int]$id) { Read-Text (Item $id) }
function Rows([int]$id = 120) { [PM.W]::Send((Item $id), 0x1004, $z, $z).ToInt64() }
function Save-Shot([string]$path) {
    Start-Sleep -Milliseconds 500 # nút đổi trạng thái có hiệu ứng mờ dần
    $r = New-Object PM.W+RECT; [void][PM.W]::GetWindowRect($script:h, [ref]$r)
    $bmp = New-Object Drawing.Bitmap ($r.R - $r.L), ($r.B - $r.T); $g = [Drawing.Graphics]::FromImage($bmp); $dc = $g.GetHdc()
    # Đọc thẳng bề mặt cửa sổ: PrintWindow ép vẽ lại nên có lúc chụp trúng khi tiêu đề khung chưa vẽ xong.
    $src = [PM.W]::GetWindowDC($script:h); [void][PM.W]::BitBlt($dc, 0, 0, $bmp.Width, $bmp.Height, $src, 0, 0, 0xCC0020); [void][PM.W]::ReleaseDC($script:h, $src)
    $g.ReleaseHdc($dc); $bmp.Save($path)
}
if ([PM.W]::FindWindowW('PhimMocSettings', [NullString]::Value) -ne $z -or [PM.W]::FindWindowW('PhimMocConvert', [NullString]::Value) -ne $z) { Write-Host 'Cửa sổ cài đặt đang mở: đóng nó trước đã.'; exit 2 }
$p = $null
try {
    $set = Start-Process $Exe '--set InputMethod=2' -PassThru -Wait
    Check '--set lưu kiểu gõ' "$($set.ExitCode) $(Value 'Config' 'InputMethod')" '0 2'
    Check '--set từ chối giá trị lạ' (Start-Process $Exe '--set InputMethod=9' -PassThru -Wait).ExitCode 1
    $set = Start-Process $Exe '--app "C:\X\My App.exe" 1' -PassThru -Wait
    Check '--app nhớ chế độ của ứng dụng' "$($set.ExitCode) $(Value 'Modes' 'my app.exe')" '0 1'
    Check '--app từ chối tên hỏng' (Start-Process $Exe '--app "a|b" 1' -PassThru -Wait).ExitCode 1
    $p = Start-Process $Exe -PassThru
    for ($i = 0; $i -lt 50 -and ($script:h = [PM.W]::FindWindowW('PhimMocSettings', [NullString]::Value)) -eq $z; $i++) { Start-Sleep -Milliseconds 100 }
    if ($script:h -eq $z) { throw 'Không thấy cửa sổ cài đặt' }
    Start-Sleep -Milliseconds 500
    Check 'mở ở trang kiểu gõ' "$([PM.W]::IsWindowVisible((Item 100))) $([PM.W]::IsWindowVisible((Item 120)))" 'True False'
    Check 'hiện VNI đang chọn' ([PM.W]::Send((Item 102), 0xF0, $z, $z)) 1
    Click 100; Check 'chọn Telex' (Value 'Config' 'InputMethod') 0
    Click 110; Check 'bật dấu kiểu cũ' (Value 'Config' 'OldToneStyle') 1
    Click 110; Check 'tắt dấu kiểu cũ' (Value 'Config' 'OldToneStyle') 0
    Click 111; Check 'tắt chính tả' (Value 'Config' 'SpellCheck') 0
    Click 111; Check 'bật chính tả' (Value 'Config' 'SpellCheck') 1
    Check 'phím ngoặc mặc định là ngoặc' ([PM.W]::Send((Item 114), 0xF0, $z, $z)) 0
    Click 100; Click 114; Check 'phím ngoặc ra ơ, ư' (Value 'Config' 'BracketVowels') 1
    Click 114; Check 'phím ngoặc lại là ngoặc' (Value 'Config' 'BracketVowels') 0
    Click 102; Check 'VNI thì không chọn được phím ngoặc' ([PM.W]::IsWindowEnabled((Item 114))) 'False'
    Check 'gõ nhanh phụ âm mặc định tắt' ([PM.W]::Send((Item 115), 0xF0, $z, $z)) 0
    Click 115; Check 'bật gõ nhanh phụ âm' (Value 'Config' 'QuickConsonants') 1
    Click 115; Check 'tắt gõ nhanh phụ âm' (Value 'Config' 'QuickConsonants') 0
    Check 'Esc bỏ dấu mặc định tắt' ([PM.W]::Send((Item 116), 0xF0, $z, $z)) 0
    Click 116; Check 'bật Esc bỏ dấu' (Value 'Config' 'EscUndoesMarks') 1
    Click 116; Check 'tắt Esc bỏ dấu' (Value 'Config' 'EscUndoesMarks') 0
    Check 'ô mật khẩu gõ thẳng theo mặc định' ([PM.W]::Send((Item 113), 0xF0, $z, $z)) 1
    Click 113; Check 'cho gõ tiếng Việt ở ô mật khẩu' (Value 'Config' 'VietnameseInPassword') 1
    Click 113; Check 'gõ thẳng ở ô mật khẩu' (Value 'Config' 'VietnameseInPassword') 0
    if ($Shot) { Save-Shot ($Shot -replace '\.png$', '-1.png') }
    Page 1
    foreach ($o in @(118, 'TwiceRescues', 'chữa câu khi bấm hai lần'), @(119, 'ShowModeAtCaret', 'phím gỗ cạnh con trỏ')) {
        Check "$($o[2]): mặc định bật" ([PM.W]::Send((Item $o[0]), 0xF0, $z, $z)) 1
        Click $o[0]; $off = Value 'Config' $o[1]; Click $o[0]
        Check "$($o[2]): tắt rồi bật" "$off $(Value 'Config' $o[1])" '0 1'
    }
    # Phím tắt đổi V/E.
    function Combo { "$([PM.W]::Send((Item 151), 0xF0, $z, $z))$([PM.W]::Send((Item 152), 0xF0, $z, $z))$([PM.W]::Send((Item 153), 0xF0, $z, $z)) $([PM.W]::Send((Item 112), 0x147, $z, $z))" }
    function Pick([int]$row) { [void][PM.W]::Send((Item 112), 0x14E, [IntPtr]$row, $z); [void][PM.W]::Send($script:h, 0x111, [IntPtr](112 + 0x10000), (Item 112)) }
    # -Repair: phím nóng Ctrl+Shift của Windows đang bị bật lại, cửa sổ phải nhắc.
    Check 'phím tắt mặc định Ctrl+Shift' "$(Combo) $(Text 154)" $(if ($Repair) { '101 0 Đang dùng Ctrl+Shift. Windows cũng dùng phím này: bấm Kiểm tra bộ gõ…' } else { '101 0 Đang dùng Ctrl+Shift: bấm rồi thả, không kèm phím khác.' })
    Click 153; Check 'một mình Ctrl' "$(Value 'Config' 'ToggleKey') $(Text 154)" '256 Đang dùng Ctrl: bấm một mình rồi thả nhanh.'
    Pick 1; Check 'Ctrl+Space' "$(Value 'Config' 'ToggleKey') $(Text 154)" '1 Đang dùng Ctrl+Space.'
    Click 152; Check 'Ctrl+Alt+Space' (Value 'Config' 'ToggleKey') 800
    Click 151; Check 'Alt+Space không dùng được, giữ phím cũ' "$(Value 'Config' 'ToggleKey') $(Text 154)" '800 Không dùng được: Windows dùng phím này cho cửa sổ. Vẫn là Ctrl+Alt+Space.'
    Pick 45; Check 'Alt+Z' "$(Value 'Config' 'ToggleKey') $(Text 154)" '602 Đang dùng Alt+Z.'
    Click 152; Check 'một mình Z không dùng được' (Value 'Config' 'ToggleKey') 602
    Pick 0; Check 'không dùng phím tắt' "$(Value 'Config' 'ToggleKey') $(Text 154)" '2 Không dùng phím tắt, chỉ bấm nút V/E.'
    Pick 16; Check 'một mình F9' "$(Value 'Config' 'ToggleKey') $(Text 154)" '120 Đang dùng F9.'
    Pick 0; Click 151; Click 152; Pick 41; if ($Shot) { Save-Shot ($Shot -replace '\.png$', '-2.png') }; Click 152; Pick 0; Click 153; Check 'lại là Ctrl+Shift' (Value 'Config' 'ToggleKey') 0
    Page 0
    Check 'sửa chữ viết sai mặc định bật' ([PM.W]::Send((Item 150), 0xF0, $z, $z)) 1
    Click 150; $off = Value 'Config' 'FixSpelling'; Click 150; Check 'tắt rồi bật sửa chữ viết sai' "$off $(Value 'Config' 'FixSpelling')" '0 1'
    Check 'viết hoa đầu câu mặc định tắt' ([PM.W]::Send((Item 155), 0xF0, $z, $z)) 0
    Click 155; $on = Value 'Config' 'Capitalize'; Click 155; Check 'bật rồi tắt viết hoa đầu câu' "$on $(Value 'Config' 'Capitalize')" '1 0'
    Click 111; $off = [PM.W]::IsWindowEnabled((Item 150)); Click 111; Check 'tắt chính tả thì không sửa chữ' "$off $([PM.W]::IsWindowEnabled((Item 150)))" 'False True'
    # V/E từng ứng dụng.
    Page 3
    Check 'đổi trang thì chỉ hiện trang đó' "$([PM.W]::IsWindowVisible((Item 100))) $([PM.W]::IsWindowVisible((Item 130)))" 'False True'
    Check 'hiện ứng dụng đã nhớ' (Rows 130) 1
    Check 'chưa chọn ứng dụng thì không đổi được' "$([PM.W]::IsWindowEnabled((Item 133))) $([PM.W]::IsWindowEnabled((Item 137)))" 'False False'
    foreach ($a in 'Code', 'zed.exe') { Put 131 $a; Click 132 }
    Check 'thêm hai ứng dụng dùng E' "$(Rows 130) $(Value 'Modes' 'code.exe') $(Value 'Modes' 'zed.exe') [$(Text 131)]" '3 1 1 []'
    Click 133; Check 'đổi ứng dụng vừa thêm sang V' "$(Value 'Modes' 'zed.exe') $([PM.W]::IsWindowEnabled((Item 133)))" '0 True'
    Click 133; Check 'đổi lại sang E' (Value 'Modes' 'zed.exe') 1
    # Viết hoa đầu câu ở ứng dụng đang chọn: nơi viết mã thì mặc định không.
    function Plain { "$([PM.W]::Send((Item 137), 0xF0, $z, $z))[$(Value 'Capitals' 'zed.exe')$(Value 'Capitals' 'sach.exe')]" }
    $code = Plain; Click 137; Check 'cho viết hoa đầu câu ở nơi viết mã' "$code $(Plain)" '1[] 0[1]'
    Click 137; Check 'lại không viết hoa đầu câu ở đó' (Plain) '1[]'
    Put 131 'sach'; Click 132; $book = Plain; Click 137; Check 'không viết hoa đầu câu ở một ứng dụng' "$book $(Plain)" '0[] 1[0]'
    Click 134; Check 'quên ứng dụng thì quên cả viết hoa đầu câu' "$(Value 'Capitals' 'sach.exe') $(Rows 130)" ' 3'
    Put 131 'zed.exe'; Click 132
    # Cách gõ của ứng dụng đang chọn: 0 như thường, 1 gõ thẳng, 2 TCVN3, 3 VNI Windows.
    function Output([int]$row) { [void][PM.W]::Send((Item 136), 0x14E, [IntPtr]$row, $z); [void][PM.W]::Send($script:h, 0x111, [IntPtr](136 + 0x10000), (Item 136)) }
    Output 1; Check 'chọn gõ thẳng' "$(Value 'Output' 'zed.exe') $([PM.W]::Send((Item 136), 0x147, $z, $z)) $([PM.W]::IsWindowEnabled((Item 136)))" '1 1 True'
    if ($Shot) { Save-Shot ($Shot -replace '\.png$', '-4b.png') }
    Click 133; Check 'đổi V/E không mất cách gõ' "$(Value 'Modes' 'zed.exe') $(Value 'Output' 'zed.exe')" '0 1'
    Output 2; $tcvn3 = Value 'Output' 'zed.exe'; Output 3; Check 'chọn bảng mã cũ' "$tcvn3 $(Value 'Output' 'zed.exe') $([PM.W]::Send((Item 136), 0x147, $z, $z))" '2 3 3'
    if ($Shot) { Save-Shot ($Shot -replace '\.png$', '-4c.png') }
    Output 0; Check 'về như thường thì không để lại gì' "[$(Value 'Output' 'zed.exe')] $(Rows 130)" '[] 3'
    Put 131 'game'; Click 135; Output 1; Check 'thêm ứng dụng dùng V rồi chọn gõ thẳng' "$(Value 'Modes' 'game.exe') $(Value 'Output' 'game.exe') $(Rows 130)" '0 1 4'
    Click 134; Check 'quên ứng dụng thì quên cả cách gõ' "[$(Value 'Modes' 'game.exe')$(Value 'Output' 'game.exe')] $(Rows 130) $([PM.W]::IsWindowEnabled((Item 136)))" '[] 3 False'
    Put 131 'zed.exe'; Click 132
    Click 134; Check 'quên ứng dụng' "$(Rows 130) $(Value 'Modes' 'zed.exe')" '2 '
    [void][PM.W]::Send((Item 131), 0x14F, [IntPtr]1, $z)
    Check 'danh sách ứng dụng đang mở' ([PM.W]::Send((Item 131), 0x146, $z, $z).ToInt64() -gt 0) 'True'
    [void][PM.W]::Send((Item 131), 0x14F, $z, $z); Put 131 ''
    if ($Shot) { Save-Shot ($Shot -replace '\.png$', '-4.png') }
    Page 2
    Check 'chưa chọn dòng nào thì không xoá được' ([PM.W]::IsWindowEnabled((Item 123))) 'False'
    foreach ($m in @('vn', 'Việt Nam'), @('Đc', 'được'), @('ko', 'khong'), @('ko', 'không')) { Put 121 $m[0]; Put 122 $m[1]; Click 1 }
    Check 'gõ tắt mặc định bật' ([PM.W]::Send((Item 117), 0xF0, $z, $z)) 1
    Click 117; $off = Value 'Config' 'UseMacros'; Click 117
    Check 'tắt rồi bật gõ tắt' "$off $(Value 'Config' 'UseMacros')" '0 1'
    Check 'ba mục, "ko" được sửa' "$(Rows) $(Value 'Macros' 'ko') $(Value 'Macros' 'đc')" '3 không được'
    Check 'thêm xong thì hai ô trống' "$(Text 121)$(Text 122)" ''
    # Mũi tên xuống trong danh sách: chọn dòng đầu, hai ô nhập hiện nội dung của nó.
    [void][PM.W]::Send((Item 120), 0x100, [IntPtr]0x28, $z); [void][PM.W]::Send((Item 120), 0x100, [IntPtr]0x24, $z); Start-Sleep -Milliseconds 100
    Check 'chọn dòng thì điền hai ô' "$(Text 121)=$(Text 122)" 'ko=không'
    Check 'đã chọn dòng thì xoá được' ([PM.W]::IsWindowEnabled((Item 123))) 'True'
    if ($Shot) { Save-Shot ($Shot -replace '\.png$', '-3.png') }
    Click 123; Check 'xoá dòng đang chọn' "$(Rows) $(Value 'Macros' 'ko')" '2 '
    # Xuất rồi nhập lại qua hộp chọn file thật. Hộp thoại chặn cửa sổ nên bấm bằng PostMessage.
    function Wait-Dialog([bool]$file) {
        for ($i = 0; $i -lt 80; $i++) {
            Start-Sleep -Milliseconds 100
            $d = [PM.W]::Dialog($p.Id)
            if ($d -ne $z -and (([PM.W]::NameBox($d) -ne $z) -eq $file)) { Start-Sleep -Milliseconds 300; return $d }
        }
        throw 'Không thấy hộp thoại'
    }
    # Bấm nút mở hộp chọn file, nhập đường dẫn, rồi trả lời các hộp thông báo tiếp theo.
    function Transfer([int]$button, [string]$path, [int[]]$answers) {
        [void][PM.W]::Post((Item $button), 0xF5, $z, $z)
        $d = Wait-Dialog $true
        # Máy chậm thì hộp thoại còn điền tên mặc định sau khi đã hiện: nhập tới khi tên đứng yên.
        for ($i = 0; $i -lt 20; $i++) {
            if ((Read-Text ([PM.W]::NameBox($d))) -ceq $path) { break }
            # EM_SETSEL + EM_REPLACESEL: hộp thoại được báo là chữ đã đổi, như khi gõ tay (WM_SETTEXT thì không).
            $box = [PM.W]::NameBox($d); [void][PM.W]::Send($box, 0xB1, $z, [IntPtr](-1)); [void][PM.W]::SendMessageW($box, 0xC2, $z, $path); Start-Sleep -Milliseconds 400
        }
        [void][PM.W]::Post($d, 0x111, [IntPtr]1, $z)
        foreach ($a in $answers) {
            $d = Wait-Dialog $false
            $said = Read-Text ([PM.W]::GetDlgItem($d, 65535))
            [void][PM.W]::Post($d, 0x111, [IntPtr]$a, $z)
            for ($i = 0; $i -lt 30 -and [PM.W]::IsWindowVisible($d); $i++) { Start-Sleep -Milliseconds 50 }
        }
        Start-Sleep -Milliseconds 200
        $said
    }
    $file = Join-Path $env:TEMP "phimmoc-go-tat-$PID.txt"
    $said = Transfer 125 $file @(2)
    if (-not (Test-Path $file)) { throw "Không xuất ra đúng file: $said" }
    Check 'xuất ra file' "$($said -like 'Đã xuất 2 mục*') $([IO.File]::ReadAllLines($file)[1..2] -join '|')" 'True vn:Việt Nam|đc:được'
    [IO.File]::WriteAllText($file, "vn:Việt Nam`r`nđc:đặc`r`nkg:kí lô gam`r`nmột hai:số`r`ntab:a`tb`r`ndài:$('a' * 501)`r`n")
    $said = Transfer 124 $file @(7, 2)
    Check 'nhập, giữ mục đang có' "$(Rows) $(Value 'Macros' 'đc') $(Value 'Macros' 'kg')" '3 được kí lô gam'
    Check 'báo cáo khi nhập' ($said -replace '\s+', ' ') 'Đã thêm 1 mục, thay 0 mục. Bỏ qua 3 dòng: • 1 dòng chữ tắt không dùng được: phải viết liền, không quá 16 ký tự, không có dấu hai chấm • 1 dòng nội dung quá 500 ký tự • 1 dòng nội dung có phím Tab hay ký tự điều khiển.'
    [void](Transfer 124 $file @(6, 2)); Check 'nhập, thay mục đang có' (Value 'Macros' 'đc') 'đặc'
    [IO.File]::WriteAllBytes($file, [byte[]](0x6B, 0x3A, 0xE8, 0x20))
    $said = Transfer 124 $file @(2); Check 'từ chối file không phải Unicode' "$($said -like 'Không đọc được file*') $(Rows)" 'True 3'
    # Kết quả tuỳ máy, và không bao giờ bấm "Sửa" ở đây: Sandbox mới thử sửa thật.
    [void][PM.W]::Post((Item 140), 0xF5, $z, $z); $d = Wait-Dialog $false
    $said = Read-Text ([PM.W]::GetDlgItem($d, 65535))
    if ($Repair) {
        [void][PM.W]::Post($d, 0x111, [IntPtr]6, $z); for ($i = 0; $i -lt 30 -and [PM.W]::IsWindowVisible($d); $i++) { Start-Sleep -Milliseconds 50 }
        Write-Host "      $($said -replace '\s+', ' ')"; $d = Wait-Dialog $false; $said = Read-Text ([PM.W]::GetDlgItem($d, 65535))
        Check 'sửa bộ gõ' ($said -like 'Đã sửa xong*') 'True'
    }
    foreach ($a in 7, 2) { [void][PM.W]::Post($d, 0x111, [IntPtr]$a, $z) }
    Check 'kiểm tra bộ gõ' ($said -match 'Phím Mộc') 'True'; Write-Host "      $($said -replace '\s+', ' ')"; Start-Sleep -Milliseconds 300
    $second = Start-Process $Exe -PassThru
    Check 'mở lần hai thì không thêm cửa sổ' $second.WaitForExit(5000) 'True'
    Click 2; Check 'nút Đóng' $p.WaitForExit(5000) 'True'
    # Cửa sổ giới thiệu, mở như từ menu của nút V/E.
    $p = Start-Process $Exe '--about' -PassThru
    for ($i = 0; $i -lt 50 -and ($script:h = [PM.W]::FindWindowW('PhimMocAbout', [NullString]::Value)) -eq $z; $i++) { Start-Sleep -Milliseconds 100 }
    if ($script:h -eq $z) { throw 'Không thấy cửa sổ giới thiệu' }
    Start-Sleep -Milliseconds 500
    $version = (Get-Item $Exe).VersionInfo.ProductVersion
    Check 'giới thiệu có phiên bản và tác giả' "$((Text 301) -like "*Mai Mỹ Toàn*đang dùng bản $version.*") $((Text 302) -like '*QUYỀN RIÊNG TƯ*')" 'True True'
    if ($Shot) { Save-Shot ($Shot -replace '\.png$', '-about.png') }
    # Chỉ xem có nút: bấm thì mở trình duyệt.
    Check 'giới thiệu có nút xem bản mới' (Text 305) '&Xem bản mới…'
    if ($Clipboard) { Click 303; Check 'chép thông tin báo lỗi' ((Get-Clipboard -Raw) -like "Phím Mộc $version*") 'True' }
    Click 2; Check 'đóng cửa sổ giới thiệu' $p.WaitForExit(5000) 'True'
    # Cửa sổ chuyển mã.
    if ($Clipboard) { Set-Clipboard "Tieáng`nVieät" }
    $p = Start-Process $Exe '--convert' -PassThru
    for ($i = 0; $i -lt 50 -and ($script:h = [PM.W]::FindWindowW('PhimMocConvert', [NullString]::Value)) -eq $z; $i++) { Start-Sleep -Milliseconds 100 }
    if ($script:h -eq $z) { throw 'Không thấy cửa sổ chuyển mã' }
    Start-Sleep -Milliseconds 500
    if ($Clipboard) {
        Check 'mở lên có sẵn đoạn vừa chép' (Text 203) "Tiếng`r`nViệt"
        Click 206; Check 'chép kết quả' (Get-Clipboard -Raw) "Tiếng`r`nViệt"
        Set-Clipboard 'ViÖt'; Click 205; Check 'dán đoạn khác' (Text 203) 'Việt'
    }
    function Pick([int]$id, [int]$row) { [void][PM.W]::Send((Item $id), 0x14E, [IntPtr]$row, $z); [void][PM.W]::Send($script:h, 0x111, [IntPtr]($id + 0x10000), (Item $id)) }
    # WM_SETTEXT vào ô nhiều dòng không báo EN_CHANGE: báo giúp như khi gõ.
    function Source([string]$t) { Put 202 $t; [void][PM.W]::Send($script:h, 0x111, [IntPtr](202 + 0x3000000), (Item 202)) }
    Source 'TiÕng ViÖt'; Check 'tự nhận TCVN3' "$(Text 203)|$(Text 204)" 'Tiếng Việt|Nhận ra: TCVN3 (font .VnTime). '
    Source 'Tieáng Vieät'; Check 'tự nhận VNI' "$(Text 203)|$(Text 204)" 'Tiếng Việt|Nhận ra: VNI (font VNI-Times). '
    if ($Shot) { Save-Shot ($Shot -replace '\.png$', '-convert.png') }
    Pick 200 2; Check 'chọn tay TCVN3' ((Text 203) -ceq 'Tiếng Việt') 'False'
    Pick 200 1; Pick 201 2; Source 'Tiếng Việt'; Check 'Unicode sang VNI' (Text 203) 'Tieáng Vieät'
    Pick 201 1; Check 'Unicode sang TCVN3' (Text 203) 'TiÕng ViÖt'
    Pick 201 0; Pick 207 1; Check 'bỏ dấu' (Text 203) 'Tieng Viet'
    Pick 207 2; Check 'chữ hoa' (Text 203) 'TIẾNG VIỆT'
    Pick 201 2; Pick 207 3; Check 'chữ thường, sang VNI' (Text 203) 'tieáng vieät'; Pick 207 0
    $long = 'Tiếng Việt ' * 20000; Source $long; Pick 201 0
    Check 'đoạn dài 220 nghìn chữ' ((Text 203) -ceq $long) 'True'
    Click 2; Check 'đóng cửa sổ chuyển mã' $p.WaitForExit(5000) 'True'
} finally {
    if ($p -and -not $p.HasExited) { Stop-Process -Id $p.Id }
    if ($file -and (Test-Path $file)) { Remove-Item $file }
    if (Test-Path $reg) { Remove-Item $reg -Recurse }
    Remove-Item Env:PHIMMOC_SETTINGS_KEY
}
if ($script:failed) { Write-Host "THẤT BẠI: $script:failed mục sai: $($script:names -join '; ')"; exit 1 }
Write-Host 'CỬA SỔ CÀI ĐẶT ĐỀU ĐÚNG ✔'
