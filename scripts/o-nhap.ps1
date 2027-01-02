# Gõ thật vào các loại ô nhập mà người dùng bộ gõ khác hay báo lỗi: Excel, PowerPoint, ô WinForms
# và WPF, ô email/mật khẩu/contenteditable/EditContext của trình duyệt, thanh địa chỉ.
# -AnDanh: cửa sổ ẩn danh. -VietHoa: thử tự viết hoa đầu câu ở WPF và trình duyệt, thay cho các ca thường. -Only: chỉ các ô này; -Keys: chỉ các ca trình duyệt có dãy phím khớp biểu thức này.
# Trình duyệt chạy bằng hồ sơ tạm và bị chặn mạng: chữ gõ thử không đi đâu cả. Office đóng không lưu.
# Chạy từ cửa sổ PowerShell thường (xem real-apps.ps1), sau scripts\e2e.ps1.
param([string[]]$Apps = @('WinForms', 'WPF', 'Settings', 'Excel', 'PowerPoint', 'Edge', 'Chrome'), [int]$Gap = 20, [string]$Only = '', [string]$Keys = '', [switch]$DaCai, [switch]$VietHoa, [switch]$AnDanh)
$ErrorActionPreference = 'Stop'
$Apps = @($Apps -split ',' | ForEach-Object { $_.Trim() })
[Console]::OutputEncoding = [Text.Encoding]::UTF8
Set-Location (Split-Path $PSScriptRoot -Parent)
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes
$exe = 'target\x86_64-pc-windows-msvc\release\phimmoc-e2e.exe'
# File do ứng dụng thử ghi, có khi đang ghi dở đúng lúc này.
function Read-Box([string]$f) { for ($i = 0; ; $i++) { try { return [IO.File]::ReadAllText($f) } catch { if ($i -ge 150) { throw }; Start-Sleep -Milliseconds 20 } } }
$tmp = Join-Path $env:TEMP "phimmoc-o-nhap-$PID"
New-Item -ItemType Directory $tmp | Out-Null
$script:failed = 0; $script:passed = 0; $started = Get-Date

function Send([string]$to, [string]$keys, [int]$gap = $Gap) {
    & $exe type-window $to $keys $gap keep | Out-Null
    # Cửa sổ vừa mở có khi chưa nhận tiền cảnh. Dãy phím bắt đầu bằng xoá trắng ô (⌦) thì gõ lại được.
    if ($LASTEXITCODE -ne 0 -and $keys.StartsWith('⌦')) {
        Write-Host "  (chưa gõ được vào ${to}, thử lại một lần)"; Start-Sleep 2
        & $exe type-window $to $keys $gap keep | Out-Null
    }
    if ($LASTEXITCODE -ne 0) { throw "không gõ được vào $to (cửa sổ khác giành tiền cảnh?)" }
    Start-Sleep -Milliseconds 250
}
# Phím tắt đổi V/E mà dãy phím này dùng: ⎇ Alt+X, ⇅ Alt+Shift, ⑨ F9, ⑩ F10, ⌘ Ctrl+Alt+Z, ␣ Ctrl+Space, ⎈ và ⇧ một mình Ctrl, Shift;
# ◎ ◉: một mình Ctrl, có lăn chuột (trên ô đang gõ, trên cửa sổ khác) nên không được đổi; ◍ Ctrl+Shift và lăn chuột; mặc định Ctrl+Shift.
function Set-Toggle([string]$keys) {
    $code = switch -regex ($keys) { '⎇' { 600 } '⇅' { 1536 } '⑨' { 120 } '⑩' { 121 } '⌘' { 858 } '[⎈◎◉]' { 256 } '⇧' { 1024 } '␣' { 1 } default { 0 } }
    Set-ItemProperty $config -Name ToggleKey -Value $code -Type DWord
}
function Check([string]$where, [string]$keys, [string]$got, [string]$want) {
    $got = ($got -replace "`r`n|`r", "`n") -replace [char]0xA0, ' '
    if ($got -ceq $want) { $script:passed++; Write-Host "  [$where] đúng: $keys -> $got" }
    else { $script:failed++; Write-Host "  [$where] SAI : $keys -> '$got' (mong '$want')" }
}
function Set-Language([string]$Id) {
    $p = Start-Process $exe -ArgumentList 'host-edit', "`"$tmp\ngon-ngu.txt`"" -WindowStyle Hidden -PassThru
    Start-Sleep 1
    try { $was = & $exe language PhimMocEdit $Id; if ($LASTEXITCODE -eq 0) { $was } }
    finally { Stop-Process -Id $p.Id -Force -ErrorAction SilentlyContinue }
}
$plain = @(
    @('Vieejt Nam', 'Việt Nam'), @('Quynhf cuuws thuowr', 'Quỳnh cứu thuở'), @('yes, user ddejppp', 'yes, user đẹppp'),
    @('Vieejt⌫c', 'Việc'), @('Vieet ⌫j Nam', 'Việt Nam'), @('xin chaof⊠Vieejt', 'xin Việt'), @('xin chaofⒶTooi', 'Tôi'),
    @('Vieejt←←a', 'Viaệt'), @('xin chaof⇦Vieejt', 'xin Việt'), @('ANH em DDi', 'ANH em Đi'),
    @('This option is ', 'This option is '),
    @('Hwng Yeen tirnh Hwng Yeen ', 'Hưng Yên tỉnh Hưng Yên '), @('aloo baloo ', 'alô balô '), @('cacs CEOs, VIPs ', 'các CEOs, VIPs '), @('DDKKD GDDDT ', 'ĐKKD GDĐT '), @('den 60 ⌫w ', 'den 60w '), @('mowr Google Docs, kinhs AR ', 'mở Google Docs, kính AR '), @('caapj nhaatj bangr gias ', 'cập nhật bảng giá '),
    # ⇆ là Ctrl+Shift hai lần liền: chữa câu gõ lúc quên bật V, rồi gõ tiếp.
    @('⇄hoom nay ddi hocj⇆, ddepj', 'hôm nay đi học, đẹp')
)
# Như trên, khi bật tự viết hoa đầu câu.
$capital = @(
    @('xin chaof. hoom nay', 'Xin chào. Hôm nay'), @('cuxa em. suy nghir ', 'Của em. Suy nghĩ '), @('⇄one. two⇄ ba? boons', 'One. Two ba? Bốn'),
    @('a⌫nh. em', 'anh. Em'), @('⇄a⌫ dog. it⇄', 'a dog. It'), @('TP. hues, v.v. nhes', 'TP. huế, v.v. nhé')
)
if ($VietHoa) { $plain = $capital }

# Cửa sổ .NET: chạy trong tiến trình riêng, ghi chữ của ô đang có con trỏ ra file.
$hostScript = @'
param([string]$Kind, [string]$Out)
[Threading.Thread]::CurrentThread.CurrentUICulture = 'en-US'
Add-Type -AssemblyName System.Windows.Forms, PresentationFramework, PresentationCore, WindowsBase
# Bài thử đang đọc tệp thì Windows từ chối lần ghi này: ghi lại, không thì mất chữ cuối.
function Save([string]$t) { for ($i = 0; $i -lt 50; $i++) { try { [IO.File]::WriteAllText($Out, $t); return } catch { Start-Sleep -Milliseconds 5 } } }
if ($Kind -like 'WPF*') {
    $w = New-Object Windows.Window; $w.Title = 'PhimMocNet'; $w.Width = 500; $w.Height = 200
    $b = New-Object Windows.Controls.TextBox; $w.Content = $b
    # "Cham": ô tìm kiếm lọc lại cả danh sách sau mỗi phím.
    $b.Add_TextChanged({ if ($Kind -like '*Cham') { Start-Sleep -Milliseconds 70 }; Save $b.Text })
    $w.Add_Activated({ [void]$b.Focus() })
    [void]$w.ShowDialog()
} elseif ($Kind -like 'Menu*') {
    # Có thanh menu: Alt thả ra mà ứng dụng không biết có phím đi kèm thì con trỏ nhảy lên đó.
    $w = New-Object Windows.Forms.Form; $w.Text = 'PhimMocNet'; $w.Width = 500
    $b = New-Object Windows.Forms.RichTextBox; $b.Dock = 'Fill'; $w.Controls.Add($b)
    $m = New-Object Windows.Forms.MainMenu; [void]$m.MenuItems.Add('&Tep').MenuItems.Add('&Mo'); [void]$m.MenuItems.Add('&Dich'); $w.Menu = $m
    $b.Add_TextChanged({ Save $b.Text })
    [void]$w.ShowDialog()
} elseif ($Kind -in 'ListView', 'TreeView', 'ListBox', 'ComboBox') {
    # Không phải ô nhập: gõ chữ là để nhảy tới mục.
    $w = New-Object Windows.Forms.Form; $w.Text = 'PhimMocNet'; $w.Width = 500
    $b = New-Object "Windows.Forms.$Kind"; $b.Dock = 'Fill'
    $names = 'aab', 'nep', 'nuoc', 'vuon'
    if ($Kind -eq 'ListView') { $b.View = 'List'; $names | ForEach-Object { [void]$b.Items.Add($_) }; $b.Add_ItemSelectionChanged({ if ($_.IsSelected) { Save $_.Item.Text } }) }
    elseif ($Kind -eq 'TreeView') { $names | ForEach-Object { [void]$b.Nodes.Add($_) }; $b.Add_AfterSelect({ Save $_.Node.Text }) }
    else { if ($Kind -eq 'ComboBox') { $b.DropDownStyle = 'DropDownList' }; $names | ForEach-Object { [void]$b.Items.Add($_) }; $b.Add_SelectedIndexChanged({ Save "$($b.SelectedItem)" }) }
    $w.Controls.Add($b)
    [void]$w.ShowDialog()
} elseif ($Kind -eq 'DataGridView') {
    # Bảng của phần mềm bán hàng, kế toán: gõ chữ đầu là mở ô, Enter là lưu ô rồi xuống dòng.
    $w = New-Object Windows.Forms.Form; $w.Text = 'PhimMocNet'; $w.Width = 500
    $b = New-Object Windows.Forms.DataGridView; $b.Dock = 'Fill'; $b.ColumnCount = 1; $b.RowCount = 6; $b.AllowUserToAddRows = $false
    $b.Add_CellValueChanged({ Save (@($b.Rows | ForEach-Object { $_.Cells[0].Value } | Where-Object { $_ }) -join '|') })
    $w.Controls.Add($b)
    [void]$w.ShowDialog()
} elseif ($Kind -eq 'DoiTen') {
    # F2 đổi tên mục đang chọn, như File Explorer: tên cũ bôi đen, gõ đè lên rồi Enter ngay.
    $w = New-Object Windows.Forms.Form; $w.Text = 'PhimMocNet'; $w.Width = 500
    $b = New-Object Windows.Forms.ListView; $b.Dock = 'Fill'; $b.View = 'List'; $b.LabelEdit = $true; $b.HideSelection = $false
    [void]$b.Items.Add('ten cu.txt'); $b.Items[0].Selected = $true; $b.Items[0].Focused = $true
    $b.Add_KeyDown({ if ($_.KeyCode -eq 'F2') { $b.Items[0].BeginEdit() } })
    $b.Add_AfterLabelEdit({ Save "$($_.Label)" })
    $w.Controls.Add($b)
    [void]$w.ShowDialog()
} else {
    $w = New-Object Windows.Forms.Form; $w.Text = 'PhimMocNet'; $w.Width = 500
    $b = if ($Kind -eq 'RichTextBox') { New-Object Windows.Forms.RichTextBox } else { New-Object Windows.Forms.TextBox }
    $b.Dock = 'Fill'; $w.Controls.Add($b)
    # TextBox đời cũ không tự hiểu Ctrl+A.
    if ($Kind -like 'TextBox*') { $b.Add_KeyDown({ if ($_.Control -and $_.KeyCode -eq 'A') { $b.SelectAll(); $_.SuppressKeyPress = $true } }) }
    $b.Add_TextChanged({ if ($Kind -like '*Cham') { Start-Sleep -Milliseconds 70 }; Save $b.Text })
    [void]$w.ShowDialog()
}
'@
function Test-Net([string]$kind, [switch]$Again) {
    Set-Toggle $kind; $bad = $script:failed; $reopen = $false
    $file = "$tmp\net.ps1"; Set-Content $file $hostScript -Encoding utf8
    $out = "$tmp\$kind.txt"; [IO.File]::WriteAllText($out, '')
    $p = Start-Process powershell.exe -ArgumentList '-NoProfile', '-STA', '-ExecutionPolicy', 'Bypass', '-WindowStyle', 'Hidden', '-File', "`"$file`"", $kind, "`"$out`"" -PassThru
    try {
        Start-Sleep 4
        if ($kind -in 'ListView', 'TreeView', 'ListBox', 'ComboBox') {
            foreach ($c in @('v', 'vuon'), @('n', 'nep'), @('a', 'aab')) {
                Send 'PhimMocNet' $c[0]
                Start-Sleep -Milliseconds 1300 # gõ liền thì thành một lần tìm
                Check $kind $c[0] (Read-Box $out) $c[1]
            }
            return
        }
        if ($kind -like 'Menu*') {
            $c = @{ '⎇' = 'ddi⎇ddi⎇ddi'; '⇅' = 'ddi⇅ddi⇅ddi'; '⑨' = 'ddi⑨ddi⑨ddi'; '⎈' = 'ddi⎈ddi⎈ddi'; '⇧' = 'ddi⇧ddi⇧ddi'; '⑩' = 'ddi⑩ddi⑩ddi'; '⌘' = 'ddi⌘ddi⌘ddi'; '◎' = 'ddi ◎ddi ◎ddi '; '◉' = 'ddi ◉ddi ◉ddi '; '◍' = 'ddi ◍ddi ◍ddi ' }[$kind.Substring(4)]
            Send 'PhimMocNet' "$c→"; Check 'có menu' $c (Read-Box $out) $(if ($c -match '[◎◉◍]') { 'đi đi đi ' } else { 'điddiđi' })
            return
        }
        if ($kind -eq 'DataGridView') {
            Send 'PhimMocNet' 'Vieejt Nam⏎xin chaof⏎ddi⏎uwr⏎'
            Check $kind 'Vieejt Nam⏎xin chaof⏎ddi⏎uwr⏎' (Read-Box $out) 'Việt Nam|xin chào|đi|ử'
            return
        }
        if ($kind -eq 'DoiTen') {
            foreach ($c in @('Vieejt', 'Việt'), @('baos caos quys', 'báo cáo quý'), @('ddaay', 'đây')) {
                Send 'PhimMocNet' "✎$($c[0])⏎"
                # Bộ gõ có sai thì cũng ra chữ gì đó. Trống trơn là danh sách chưa có con trỏ vì cửa sổ mở chậm.
                if (-not $Again -and (Read-Box $out) -eq '') { Write-Host "  [$kind] ô chưa nhận phím nào, mở lại cửa sổ một lần"; $reopen = $true; return }
                Check $kind $c[0] (Read-Box $out) $c[1]
            }
            return
        }
        foreach ($c in $plain) {
            # Ô nhận chữ qua IMM32 không cho đọc chữ đứng trước nên không mở lại hay sửa lại từ đã chốt được.
            if ($c[0] -match ' ⌫|^This' -and $kind -notlike 'WPF*') { continue }
            # TextBox đời cũ cũng không có Ctrl+Backspace.
            if ($c[0] -match '⊠' -and $kind -like 'TextBox*') { continue }
            Send 'PhimMocNet' ('⌦' + $c[0] + '→')
            # Máy chậm thì cửa sổ mới mở còn khựng vài giây, chữ tới sau: đọc ngay là đọc phải chữ của ca trước.
            for ($i = 0; $i -lt 50 -and (Read-Box $out) -cne $c[1]; $i++) { Start-Sleep -Milliseconds 100 }
            Check $kind $c[0] (Read-Box $out) $c[1]
            if ($p.HasExited) { $script:failed++; Write-Host "  [$kind] SAI : ứng dụng bị tắt giữa chừng"; break }
        }
    } finally {
        Stop-Process -Id $p.Id -Force -ErrorAction SilentlyContinue
        if ($reopen) { Test-Net $kind -Again }
        # Alt+Shift lọt ra ngoài thì Windows đổi bàn phím, mọi ca sau sai theo.
        elseif ($script:failed -gt $bad) { [void](Set-Language '042a') }
    }
}

function Test-Office([string]$name, [string]$progId, [string]$proc, [scriptblock]$body) {
    if (Get-Process $proc -ErrorAction SilentlyContinue) { Write-Host "==> Bỏ qua ${name}: đang mở"; return }
    if (-not (Test-Path "HKLM:\SOFTWARE\Classes\$progId")) { Write-Host "==> Bỏ qua ${name}: chưa cài"; return }
    Write-Host "==> $name"
    $app = New-Object -ComObject $progId
    $id = (Get-Process $proc | Select-Object -First 1).Id
    try { & $body $app }
    finally {
        try { $app.Quit() } catch {}
        [void][Runtime.InteropServices.Marshal]::ReleaseComObject($app); $app = $null
        [GC]::Collect(); [GC]::WaitForPendingFinalizers()
        $p = Get-Process -Id $id -ErrorAction SilentlyContinue
        if ($p -and -not $p.WaitForExit(5000)) { Stop-Process -Id $id -Force -ErrorAction SilentlyContinue }
    }
}

$page = @'
<!doctype html><meta charset="utf-8"><title>PhimMocO</title><style>input,div,canvas{display:block;width:80vw;min-height:30px;border:1px solid;margin:3px}</style>
<input id=mail type=email aria-label="email" list=goi><datalist id=goi><option value="vietnam@a.vn"><option value="vieng"></datalist>
<input id=pw type=password aria-label="pw"><input id=text aria-label="text" value="abc"><input id=thu aria-label="thu" inputmode=email>
<input id=hoa aria-label="hoa"><input id=so aria-label="so" inputmode=numeric><input id=goiy aria-label="goiy"><input id=muon aria-label="muon"><input id=tre aria-label="tre"><input id=nhan aria-label="nhan"><input id=do aria-label="do">
<div id=ce contenteditable aria-label="ce"></div><div id=chat contenteditable aria-label="chat"></div><textarea id=ta aria-label="ta"></textarea><textarea id=moi></textarea><textarea id=cham></textarea><div id=lag contenteditable></div><canvas id=ec tabindex=0 height=30></canvas><input id=thua aria-label="thua"><input id=nghi aria-label="nghi"><input id=chude aria-label="chude"><input id=lech aria-label="lech"><input id=lien aria-label="lien"><input id=nang aria-label="nang"><input id=dungtay aria-label="dungtay"><textarea id=quen aria-label="quen"></textarea><input id=kq aria-label="phimmoc-kq" readonly>
<script>
const $=i=>document.getElementById(i),ec=new EditContext();$('ec').editContext=ec;let ect='',sent=[],keys=[],hien=[],luc=0;
ec.addEventListener('textupdate',e=>{ect=ect.slice(0,e.updateRangeStart)+e.text+ect.slice(e.updateRangeEnd)});
let line='';const toi=[],tags=[],typed=i=>$(i).value.slice(0,$(i).selectionStart);const show=()=>{$('kq').value=JSON.stringify({focus:document.activeElement.id,toi:toi.length+' phím, mở từ '+Math.round(performance.now())+' ms, phím đầu lúc '+Math.round(toi[0]||0)+(document.hasFocus()?'':', trang không có tiền cảnh'),mail:$('mail').value,thu:$('thu').value,pw:$('pw').value,text:$('text').value,hoa:$('hoa').value,so:$('so').value,goiy:$('goiy').value,muon:$('muon').value,tre:$('tre').value,nhan:$('nhan').value,thua:$('thua').value,nghi:$('nghi').value,chude:typed('chude'),lech:typed('lech'),lien:$('lien').value,nang:$('nang').value,quen:line,dungtay:tags.concat(typed('dungtay')||[]).join('|'),tav:$('ta').value,ce:$('ce').innerText,ec:ect,chat:sent.join('|'),ta:sent.join('|'),moi:sent.join('|'),cham:sent.join('|'),lag:sent.join('|'),do:$('do').value,phim:keys.join(''),hien:hien.join(' ')})};
// Chỉ báo kết quả từ lúc đã vẽ khung hình đầu: phím tới trước đó thì trình duyệt bỏ đi, bàn phím nào cũng vậy.
requestAnimationFrame(()=>requestAnimationFrame(()=>setInterval(show,50)));
const go=()=>{const i=location.hash.slice(1);if(!i)return;$('mail').value=$('pw').value='';$('text').value='abc';$('ce').innerText='';ect='';ec.updateText(0,1e6,'');ec.updateSelection(0,0);if(i=='phim'){$('text').focus();setTimeout(()=>$('text').blur(),300);return}if(i=='bam'){$('text').value='';$('text').focus();return}$(i).focus();if(i=='text')$(i).setSelectionRange(0,0)};
// Trang tự sửa chữ sau mỗi phím, kể cả lúc đang ghép: ép viết hoa, chỉ nhận số, tự điền tiếp phần còn lại.
$('hoa').addEventListener('input',e=>{e.target.value=e.target.value.toUpperCase()});
$('so').addEventListener('input',e=>{e.target.value=e.target.value.replace(/\D/g,'').replace(/^(\d{4})(?=\d)/,'$1 ')});
$('goiy').addEventListener('input',e=>{const b=e.target,n=b.value.length,g='việt nam';if(/^insert/.test(e.inputType)&&n&&g.startsWith(b.value)){b.value=g;b.setSelectionRange(n,g.length)}});
// Ô tên đăng nhập: bỏ mọi dấu cách. Bộ gõ đợi dấu cách ấy hiện ra thì đợi hụt, chữ vẫn phải đủ và đúng thứ tự.
$('lien').addEventListener('input',e=>{const b=e.target,v=b.value.replace(/\s/g,'');if(v!=b.value)b.value=v});
// Trang kiểu React (ô Topics của GitHub): ghi lại cả giá trị muộn hơn một nhịp, lúc từ còn đang ghép. `nhan` còn ép chữ thường.
const again=(i,ms,fix)=>$(i).addEventListener('input',e=>{const b=e.target,v=fix(b.value);setTimeout(()=>{b.value='';b.value=v},ms)});
again('muon',0,v=>v);again('tre',25,v=>v);again('nhan',0,v=>v.toLowerCase());
// `nang`: trang nặng, mỗi lần ô đổi chữ mất 70 ms. Nhanh tới mức trang không lúc nào rảnh thì chính nó làm mất chữ của bàn phím
// thường (gõ ENG 70 ms một phím sai 32 trong 264 lần), nên gõ 160 ms một phím.
$('nang').addEventListener('input',()=>busy(70));again('nang',0,v=>v);
// Chỉ gán lại khi có kết quả gợi ý: `thua` cứ năm phím một lần, `nghi` khi người gõ ngừng tay một chút.
let fifth=0;$('thua').addEventListener('input',e=>{if(++fifth%5)return;const b=e.target;setTimeout(()=>{const v=b.value;b.value='';b.value=v},0)});
let rest=0;$('nghi').addEventListener('input',e=>{const b=e.target;clearTimeout(rest);rest=setTimeout(()=>{const v=b.value;b.value='';b.value=v},150)});
// Ô Topics của GitHub (Autocomplete của Primer): chữ đổi thì gán lại chữ, còn khi gợi ý đổi mà khớp phần đã gõ thì điền cả
// gợi ý rồi bôi đen phần dư. Danh sách gợi ý về muộn theo mạng. Ở đây chỉ tính phần đứng trước con trỏ.
// `lech`: gợi ý về đúng trước phím cuối. `dungtay`: chỉ hỏi gợi ý khi người gõ ngừng tay; Enter chốt nhãn.
for(const[i,late,idle]of[['chude',90],['lech',130],['dungtay',60,150]]){const b=$(i),all=['tieng-anh','tiengtrung','vietcong','viet-hoa','việt-ngữ','the-list','musical'];let typed='',tip='',list=[],fill=true,ask=0;
const effect=()=>{if(!tip)b.value=typed;else if(document.activeElement==b&&fill&&typed){b.value=tip;if(tip.startsWith(typed))b.setSelectionRange(typed.length,tip.length)}};
const pick=()=>{const t=list.find(x=>x.startsWith(typed)&&typed)||'';if(t!=tip){tip=t;effect()}};
b.addEventListener('keydown',e=>{if(e.key=='Backspace')fill=false});b.addEventListener('keyup',e=>{if(e.key=='Backspace')fill=true});
b.addEventListener('input',()=>{const v=b.value;if(v==typed)return;typed=v;setTimeout(effect,0);setTimeout(pick,8);if(idle)clearTimeout(ask);ask=setTimeout(()=>{list=all.filter(x=>x.startsWith(v.slice(0,2)));pick()},late+(idle||0))});
if(idle)b.addEventListener('keydown',e=>{if(e.key!='Enter'||e.isComposing||e.keyCode==229)return;e.preventDefault();clearTimeout(ask);tags.push(typed);b.value=typed=tip='';list=[]})}
// Cửa sổ lệnh trong trang (xterm.js của VS Code): lấy chữ ra rồi xoá trắng ô ngay, nên ô lúc nào cũng trống.
{const b=$('quen');let on=false;const take=()=>{line+=b.value;b.value=''};b.addEventListener('compositionstart',()=>on=true);b.addEventListener('compositionend',()=>{on=false;setTimeout(take,0)});
b.addEventListener('input',()=>{if(!on)take()});b.addEventListener('keydown',e=>{if(e.isComposing||e.keyCode==229)return;if(e.key=='Enter'){e.preventDefault();take();line+='$ '}})}
// Khung chat: Enter gửi tin, nhưng Enter lúc đang ghép chữ thì thuộc về bộ gõ (cách Teams, Messenger… làm).
for(const i of['chat','ta'])$(i).addEventListener('keydown',e=>{if(e.key!='Enter'||e.isComposing||e.keyCode==229)return;e.preventDefault();const b=$(i);sent.push((i=='ta'?b.value:b.innerText).trim());if(i=='ta')b.value='';else b.innerText=''});
// Khung chat dựng lại ô nhập sau mỗi lần gửi: ô cũ biến mất, ô mới nhận con trỏ ngay.
const renew=b=>b.addEventListener('keydown',e=>{if(e.key!='Enter'||e.isComposing||e.keyCode==229)return;e.preventDefault();sent.push(b.value.trim());const n=b.cloneNode();n.value='';b.blur();b.replaceWith(n);renew(n);n.focus()});renew($('moi'));
// Trang nặng: khựng 400 ms sau khi gửi tin ("cham"), hoặc 70 ms sau mỗi phím ("lag"). Chữ gõ dồn không được rơi, không đảo chỗ.
const busy=ms=>{const t=performance.now();while(performance.now()-t<ms);};
for(const[i,ms]of[['cham',400],['lag',0]])$(i).addEventListener('keydown',e=>{if(e.key!='Enter'||e.isComposing||e.keyCode==229)return;e.preventDefault();const b=$(i);sent.push((i=='cham'?b.value:b.innerText).trim());if(i=='cham')b.value='';else b.innerText='';busy(ms)});
$('lag').addEventListener('input',()=>busy(70));
// Rời ô nhập rồi: trang nghe phím tắt một chữ cái (YouTube, Gmail, Vimium…) phải nhận nguyên phím.
addEventListener('keydown',e=>{if(document.activeElement==document.body)keys.push(e.keyCode==229?'?':e.key)});
// Ctrl+F7: trang đứng khựng 400 ms, các phím gõ tiếp dồn lại.
addEventListener('keydown',e=>{if(e.key.match(/^F[5-9]$/)&&e.ctrlKey){e.preventDefault();if(e.key=='F7')busy(400)}});
// Từ lúc phím tới trình duyệt tới khung hình có chữ của nó (mili giây).
addEventListener('keydown',e=>{luc=e.timeStamp;toi.push(performance.now())},true);
$('do').addEventListener('input',()=>{const t=luc;requestAnimationFrame(()=>setTimeout(()=>hien.push((performance.now()-t).toFixed(1))))});
window.go=go;addEventListener('hashchange',go);go();
</script>
'@
function Test-Browser([string]$name, [string]$proc, [string]$path) {
    if (-not (Test-Path $path)) { Write-Host "==> Bỏ qua ${name}: chưa cài"; return }
    Write-Host "==> $name"
    $html = "$tmp\o.html"; Set-Content $html $page -Encoding utf8
    $url = "file:///$($html -replace '\\','/')"
    $lbl = New-Object Windows.Automation.PropertyCondition ([Windows.Automation.AutomationElement]::NameProperty), 'phimmoc-kq'
    $edit = New-Object Windows.Automation.PropertyCondition ([Windows.Automation.AutomationElement]::ControlTypeProperty), ([Windows.Automation.ControlType]::Edit)
    $slowText = 'tieengs vieejt ddepj quas, nguwowif vieejt gox raats nhanh '
    $capital = @(
        @('ce', 'xin chaof. hoom nay ddi hocj', 'ce', 'Xin chào. Hôm nay đi học'), @('ce', 'xin chaof⏎tooi laf', 'ce', "Xin chào`nTôi là"), @('ce', '⇄one. two is⏎three⇄', 'ce', "One. Two is`nThree"),
        @('ce', 'a⌫nh, em. ddi', 'ce', 'anh, em. Đi'), @('ce', '⇄a⌫ dog. it is⇄', 'ce', 'a dog. It is'), @('ce', 'cuxa em. suwr lys ', 'ce', 'Của em. Xử lý '), @('ce', 'this option is new. this is ', 'ce', 'This option is new. This is '),
        @('text', 'ddi. ddaau ', 'text', 'Đi. Đâu abc'), @('ec', 'xin chaof. hoom nay', 'ec', 'Xin chào. Hôm nay'), @('ec', '⇄one. two is⇄', 'ec', 'One. Two is'),
        @('chat', 'xin chaof⏎vieejt. nam⏎ok⏎', 'chat', 'Xin chào|Việt. Nam|Ok'), @('chat', '⇄hello. this is⏎ok⏎⇄', 'chat', 'Hello. This is|Ok'), @('ta', 'xin chaof⏎vieejt. nam⏎⇄ok. yes⏎⇄', 'ta', 'Xin chào|Việt. Nam|Ok. Yes'),
        @('moi', 'xin chaof⏎vieejt. nam⏎⇄ok. yes⏎⇄', 'moi', 'Xin chào|Việt. Nam|Ok. Yes'), @('cham', 'xin chaof⏎vieejt. nam⏎⇄ok. yes⏎⇄', 'cham', 'Xin chào|Việt. Nam|Ok. Yes', 'Xin chào|việt. Nam|Ok. Yes'),
        @('muon', 'tieengs vieejt. nam nhes', 'muon', 'Tiếng việt. Nam nhé'), @('muon', '⇄this is. music of ⇄', 'muon', 'This is. Music of '), @('muon', 'a⌫nh. ddi', 'muon', 'anh. Đi'),
        @('tre', 'tieengs vieejt. nam nhes', 'tre', 'Tiếng việt. Nam nhé'), @('nghi', 'tieengs… vieejt. nam', 'nghi', 'Tiếng việt. Nam'),
        # Trang chậm hơn tay gõ thì có chữ không kịp viết hoa, nhưng không được viết hoa nhầm chỗ.
        @('lag', 'xin chaof. ddi hocj⏎', 'lag', 'Xin chào. Đi học', 'Xin chào. đi học'), @('lag', '⇄this works. yes it is⏎⇄', 'lag', 'This works. Yes it is', 'This works. yes it is'), @('nang', '⇄this is. music of ⇄', 'nang', 'This is. Music of '),
        # Ⓚ: trang khựng ngay trước phím đầu, các phím dồn lại một lượt.
        @('ta', 'Ⓚxin chaof. nam⏎', 'ta', 'Xin chào. Nam'), @('ta', '⇄Ⓚthis is. music⏎⇄', 'ta', 'This is. Music'),
        # Ô luôn trông trống (cửa sổ lệnh trong trang): chỉ từ đầu tiên có thể thành chữ hoa.
        @('quen', 'vieejt nam ddi hocj⏎', 'quen', 'Việt nam đi học$ ', 'việt nam đi học$ '), @('quen', '⇄git add. now⏎⇄', 'quen', 'Git add. now$ ', 'git add. now$ '),
        @('mail', 'vieejt⇥', 'mail', 'vieejt'), @('mail', '⇄an.ba⇥⇄', 'mail', 'an.ba'), @('thu', 'an@a.vn', 'thu', 'an@a.vn'), @('pw', 'vieejt', 'pw', 'vieejt'), @('pw', '⇄abc⇄', 'pw', 'abc'),
        @('phim', 'jkddaawf', 'phim', 'jkddaawf'), @('diachi', 'gox tieengs', '', 'gõ tiếng'), @('diachi', '⇄abc. now⇄', '', 'abc. now')
    )
    $usual = @(
        # Ô `autocomplete=username` thì không thử: Edge và Chrome báo nó là ô thường, bộ gõ không phân biệt được.
        @('mail', 'vieejtnam@a.vn⇥', 'focus', 'pw'), @('mail', 'vieejt⇥', 'mail', 'vieejt'), @('mail', 'suy nghir ⇥', 'mail', 'suy nghir'),
        @('thu', 'vieejt.nam@a.vn', 'thu', 'vieejt.nam@a.vn'),
        @('pw', 'vieejt', 'pw', 'vieejt'),
        @('text', 'Vieejt', 'text', 'Việtabc'), @('text', 'yes Quynhf ', 'text', 'yes Quỳnh abc'), @('text', 'Vieejt⌫c', 'text', 'Việcabc'),
        @('ce', 'Vieejt Nam', 'ce', 'Việt Nam'), @('ce', 'Vieet ⌫j Nam', 'ce', 'Việt Nam'), @('ce', 'xin chaof⏎Tooi', 'ce', "xin chào`nTôi"),
        @('ce', 'xin chaof! Tooi?', 'ce', 'xin chào! Tôi?'), @('ce', 'Vieejt ⌫, Nam', 'ce', 'Việt, Nam'),
        # Ⓤ: ký tự do phần mềm gõ tắt bơm vào, xen giữa các phím thường. Nó không được vượt lên trước phím bộ gõ còn giữ.
        # Các ca này gõ 10 ms một phím. Ô `muon` ghi đè lên chữ nên chữ đầu phải nghỉ tay một nhịp: máy chậm thì trình
        # duyệt chưa kịp cho bộ gõ biết ô vừa bị ghi đè, bản nào cũng vậy.
        @('ce', 'chaof Ⓤš Vieejt', 'ce', 'chào š Việt'), @('ce', 'xin 12 Ⓤš Vieejt', 'ce', 'xin 12 š Việt'), @('chude', 'xin 12 Ⓤš Vieejt', 'chude', 'xin 12 š Việt'), @('muon', 'chaof… Ⓤš Vieejt', 'muon', 'chào š Việt'),
        @('hoa', 'vieejt nam quoocs', 'hoa', 'VIỆT NAM QUỐC'), @('so', '0945123', 'so', '0945 123'), @('goiy', 'vieejt', 'goiy', 'việt nam'), @('goiy', 'vieejt ⌫mowis', 'goiy', 'việt mới'),
        @('thua', 'tiengviet', 'thua', 'tiengviet'), @('thua', 'tieengs vieejt nam', 'thua', 'tiếng việt nam'), @('thua', 'em suy nghir cungx vaayj ', 'thua', 'em suy nghĩ cũng vậy '), @('thua', 'this is music of the list ', 'thua', 'this is music of the list '),
        @('chude', 'tiengviet', 'chude', 'tiengviet'), @('chude', 'vieejt', 'chude', 'việt'), @('chude', 'tieengs vieejt nam', 'chude', 'tiếng việt nam'), @('chude', 'bo-go-tieengs-vieejt', 'chude', 'bo-go-tiếng-việt'), @('chude', 'vietnam', 'chude', 'vietnam'), @('chude', 'tienga⌫viet', 'chude', 'tiengviet', 'tieng-anviet'),
        # Từ gõ dính liền sau chữ có sẵn: nhận gợi ý, xoá một chữ rồi gõ tiếp; gõ thêm vào cuối một từ.
        @('chude', 'tieng…→⌫viet', 'chude', 'tieng-anviet'), @('chude', 'tieng…→⌫vieejt nam', 'chude', 'tieng-anviệt nam'), @('chude', 'tieng…→⌫dd', 'chude', 'tieng-anđ'), @('muon', 'tieng→viet', 'muon', 'tiengviet'), @('muon', 'tieng→ddi hocj', 'muon', 'tiengđi học'), @('tre', 'tieng→ddi hocj', 'tre', 'tiengđi học'), @('goiy', 'vi→vieejt', 'goiy', 'việt namviệt'),
        @('chude', 'tieng⌫⌫viet', 'chude', 'tienviet', 'tieviet'), @('chude', 'vieejt⌫⌫⌫e tieng ', 'chude', 'vie tieng ', 've tieng '), @('chude', 'the music of vieejt', 'chude', 'the music of việt'),
        @('lech', 'vieejt', 'lech', 'việt'), @('lech', 'tieengs vieejt ', 'lech', 'tiếng việt '), @('lech', 'the ', 'lech', 'the '), @('muon', 'vi', 'muon', 'vi'), @('thua', 'vieej', 'thua', 'việ'),
        # … là ngừng tay cho gợi ý hiện ra.
        @('quen', 'vieejt…⏎nam… ddi…⏎hocj tieengs… ddaay…⏎', 'quen', 'việt$ nam đi$ học tiếng đây$ '), @('quen', 'vieejt nam⏎ddi⏎', 'quen', 'việt nam$ đi$ '),
        @('dungtay', 'vieejt…⏎tieng…⏎vi…⏎', 'dungtay', 'việt|tieng|vi'), @('dungtay', 'tieng…viet…⏎', 'dungtay', 'tiengviet'), @('dungtay', 'vieejt… nam…⏎', 'dungtay', 'việt nam'), @('dungtay', 'the… vieejt…⏎', 'dungtay', 'the việt'), @('dungtay', 'vieet…j…⏎', 'dungtay', 'việt'),
        @('chat', 'vieejt…⏎nam…⏎', 'chat', 'việt|nam'), @('ta', 'vieejt…⏎nam…⏎', 'ta', 'việt|nam'), @('ce', 'vieejt…⏎nam…⏎hai', 'ce', "việt`nnam`nhai"), @('ec', 'vieejt… nam', 'ec', 'việt nam'), @('goiy', 'vieej…t', 'goiy', 'việt nam'),
        @('nghi', 'tiengviet', 'nghi', 'tiengviet'), @('nghi', 'tieengs vieejt nam', 'nghi', 'tiếng việt nam'),
        @('muon', 'tiengviet', 'muon', 'tiengviet'), @('muon', 'tieengs vieejt nam', 'muon', 'tiếng việt nam'), @('muon', 'em suy nghir cungx vaayj ', 'muon', 'em suy nghĩ cũng vậy '), @('muon', 'this is music of the list ', 'muon', 'this is music of the list '), @('muon', 'Vieejt⌫c Vieet ⌫j', 'muon', 'Việc Việt'),
        @('tre', 'tiengviet', 'tre', 'tiengviet'), @('tre', 'tieengs vieejt nam', 'tre', 'tiếng việt nam'), @('tre', 'em suy nghir cungx vaayj ', 'tre', 'em suy nghĩ cũng vậy '),
        @('nhan', 'Tieengs VieejT', 'nhan', 'tiếng việt'), @('nhan', 'TiengViet', 'nhan', 'tiengviet'),
        @('bam', 'Vieejt', 'text', 'Việt'), @('do', $slowText, 'do', 'tiếng việt đẹp quá, người việt gõ rất nhanh '),
        @('chat', 'xin chaof⏎Vieejt⏎ok⏎', 'chat', 'xin chào|Việt|ok'), @('ta', 'xin chaof⏎Vieejt⏎ok⏎', 'ta', 'xin chào|Việt|ok'),
        @('moi', 'xin chaof⏎Vieejt⏎ok⏎', 'moi', 'xin chào|Việt|ok'), @('moi', 'This works⏎this nghieemj⏎dduwowngf⏎', 'moi', 'This works|thí nghiệm|đường'),
        @('cham', 'xin chaof⏎Vieejt Nam⏎ok⏎ddi hocj⏎', 'cham', 'xin chào|Việt Nam|ok|đi học'), @('cham', 'yes⏎ddaay⏎uwf⏎as⏎', 'cham', 'yes|đây|ừ|á'),
        @('lien', 'xin chaof em yeeu quys ddeer nhes', 'lien', 'xinchàoemyêuquýđểnhé'),
        @('nang', '⇄this music of the list ⇄', 'nang', 'this music of the list '), @('nang', 'tieengs vieejt nam ', 'nang', 'tiếng việt nam '), @('nang', 'xin chaof em yeeu', 'nang', 'xin chào em yêu'), @('nang', 'this music of the list ', 'nang', 'this music of the list '),
        # Từ sau tới lúc trang chưa kịp báo dấu cách đứng trước nó: vẫn phải biết đó là từ mới và sửa lại được từ trước.
        @('lag', 'This works⏎', 'lag', 'This works'), @('lag', 'anh nois this works, this option⏎', 'lag', 'anh nói this works, this option'),
        @('lag', 'Quynhf cuuws thuowr⏎ddi hocj⏎', 'lag', 'Quỳnh cứu thuở|đi học'), @('lag', 'Vieejt⌫c hnafg khoogn⏎', 'lag', 'Việc hàng không'), @('lag', 'xin Vieet ⌫j Nam tieengs ⌫⌫⌫m⏎', 'lag', 'xin Việt Nam tiếm'), @('lag', 'Vieetj⌫⌫⌫nh Vieet ⌫⌫⌫⌫⌫xin⏎', 'lag', 'Vnh xin'),
        # Đổi V/E lúc các phím trước còn phải đợi trang: phím nào vẫn ở chế độ nấy, mỗi lần bấm đổi đúng một lần.
        @('muon', 'nghieeng 1234567⇄nghieeng 1234567⇄nghieeng ', 'muon', 'nghiêng 1234567nghieeng 1234567nghiêng '), @('muon', 'nghieeng 1234567␣nghieeng 1234567␣nghieeng ', 'muon', 'nghiêng 1234567nghieeng 1234567nghiêng '), @('ce', 'nghieeng 1234567⇄nghieeng 1234567⇄nghieeng ', 'ce', 'nghiêng 1234567nghieeng 1234567nghiêng '),
        # Ⓚ: trang khựng ngay trước phím đầu, các phím dồn lại một lượt. Từ cuối, từ bị xoá lùi cũng không được lặp.
        @('chude', 'Ⓚvieejt⌫⌫⌫e tieng ', 'chude', 'vie tieng ', 've tieng '), @('thua', 'Ⓚtiengviet', 'thua', 'tiengviet'), @('thua', 'Ⓚanh nghix⌫r vaayj', 'thua', 'anh nghr vậy'), @('thua', 'Ⓚem suy nghir cungx vaayj ', 'thua', 'em suy nghĩ cũng vậy '), @('muon', 'Ⓚtieengs vieejt nam', 'muon', 'tiếng việt nam'), @('hoa', 'Ⓚvieejt', 'hoa', 'VIỆT'), @('goiy', 'Ⓚvieejt', 'goiy', 'việt nam'),
        # Đổi sang ENG rồi gõ lại đúng chữ vừa gõ: chữ của người dùng, không phải trang làm lặp.
        @('ce', 'ha⇄ha… ⇄', 'ce', 'haha '), @('ta', 'the⇄the…⇄ ddi', 'tav', 'thethe đi'), @('muon', 'ha⇄ha… ⇄', 'muon', 'haha '),
        @('phim', 'jkddaawf', 'phim', 'jkddaawf'), @('ec', 'Vieejt Nam', 'ec', 'Việt Nam'), @('ec', 'Quynhf user ', 'ec', 'Quỳnh user '),
        @('ec', 'with this list of tests, been em ', 'ec', 'with this list of tests, bên em '), @('ce', 'with this list of tests, been em ', 'ce', 'with this list of tests, bên em '),
        @('ec', 'This option is new. This sinh ', 'ec', 'This option is new. Thí sinh '), @('ce', 'If you see it as is ', 'ce', 'If you see it as is '), @('ec', 'Vieet ⌫j Nam', 'ec', 'Việt Nam'),
        @('ec', 'anh nois this is most of his work, vieejt ', 'ec', 'anh nói this is most of his work, việt '), @('ce', 'anh nois this is most of his work, vieejt', 'ce', 'anh nói this is most of his work, việt'),
        @('text', "There's a way. how to do ", 'text', "There's a way. how to do abc"), @('chat', 'This works⏎this nghieemj⏎', 'chat', 'This works|thí nghiệm'),
        @('ce', '⇄hoom nay ddi hocj⇆, ddepj', 'ce', 'hôm nay đi học, đẹp'), @('text', '⇄hoom nay ddi hocj⇆, ddepj ', 'text', 'hôm nay đi học, đẹp abc'), @('ec', '⇄hoom nay ddi hocj⇆, ddepj ', 'ec', 'hôm nay đi học, đẹp '),
        @('ce', 'guwri em cais list⇆ nhes, cais list naof', 'ce', 'gửi em cái list nhé, cái list nào'), @('chat', '⇄xin chaof⇆⏎hoom nay⏎', 'chat', 'xin chào|hôm nay'), @('pw', '⇄vieejt⇆⇄', 'pw', 'vieejt'),
        @('ce', 'ddi⎇ddi⎇ddi nhes', 'ce', 'điddiđi nhé'), @('text', 'ddi⎇ddi⎇ddi ', 'text', 'điddiđi abc'), @('ce', 'ddi⇅ddi⇅ddi nhes', 'ce', 'điddiđi nhé'),
        @('ce', 'ddi⑨ddi⑨ddi', 'ce', 'điddiđi'), @('ce', 'ddi⑩ddi⑩ddi', 'ce', 'điddiđi'), @('ce', 'ddi⌘ddi⌘ddi', 'ce', 'điddiđi'), @('ce', 'ddi ◎ddi ◉ddi ', 'ce', 'đi đi đi '), @('ce', 'ddi ◍ddi ◍ddi ', 'ce', 'đi đi đi '), @('ce', 'ddi⎈ddi⎈ddi', 'ce', 'điddiđi'), @('text', 'ddi⇧ddi⇧Ddi LAF ', 'text', 'điddiĐi LÀ abc'),
        @('ce', 'em suy nghir cungx vaayj, suwax chuwax xong', 'ce', 'em suy nghĩ cũng vậy, sửa chữa xong'), @('text', 'suwr lys cuxa em ', 'text', 'xử lý của em abc'),
        @('diachi', 'Vieejt Nam', '', 'Việt Nam'), @('diachi', 'gox tieengs', '', 'gõ tiếng')
    )
    foreach ($t in $(if ($VietHoa) { $capital } else { $usual })) {
        if ($Only -and $t[0] -notin ($Only -split ',')) { continue }
        if ($Keys -and $t[1] -notmatch $Keys) { continue }
        # Cửa sổ ẩn danh, và mọi cửa sổ Brave, chỉ khai mỗi ô là riêng tư (IS_PRIVATE): bộ gõ không biết đó là ô email.
        if (($AnDanh -or $name -eq 'Brave') -and $t[0] -in 'mail', 'thu' -and $t[2] -ne 'focus') { Write-Host "  [$name $($t[0])] bỏ qua: trình duyệt không cho biết là ô email"; continue }
        Set-Toggle $t[1]
        # Mỗi ca một cửa sổ mới, chặn mạng: mọi tên miền đều không phân giải được.
        # Thanh địa chỉ dùng hồ sơ riêng: chung hồ sơ thì Edge mở lại cửa sổ trang thử của ca trước.
        $data = "$tmp\$proc$(if ($t[0] -eq 'diachi') { '-diachi' })"
        $flags = @("--user-data-dir=`"$data`"", '--no-first-run', '--no-default-browser-check', '--disable-sync', '--disable-features=CalculateNativeWinOcclusion', '--disable-background-networking', '--proxy-server=127.0.0.1:9', '--host-resolver-rules="MAP * ~NOTFOUND"', '--window-size=900,600')
        if ($AnDanh) { $flags += if ($proc -eq 'msedge') { '--inprivate' } else { '--incognito' } }
        $flags += if ($t[0] -eq 'diachi') { 'about:blank' } else { "--app=$url#$($t[0])" }
        Start-Process $path -ArgumentList $flags
        $mine = $null
        # Lần đầu trên máy mới, trình duyệt có khi mất hơn mười giây mới hiện cửa sổ.
        for ($i = 0; $i -lt 160 -and -not $mine; $i++) {
            Start-Sleep -Milliseconds 250
            $ids = @(Get-CimInstance Win32_Process -Filter "Name='$proc.exe'" | Where-Object CommandLine -like "*phimmoc-o-nhap-$PID*" | ForEach-Object ProcessId)
            $mine = if ($ids) { Get-Process -Id $ids -ErrorAction SilentlyContinue | Where-Object { $_.MainWindowHandle -and $_.MainWindowHandle -ne 0 } | Select-Object -First 1 }
        }
        if (-not $mine) { $script:failed++; Write-Host "  [$name] SAI : không mở được cửa sổ thử"; return }
        Start-Sleep -Milliseconds 1200
        $h = $mine.MainWindowHandle; $win = [Windows.Automation.AutomationElement]::FromHandle($h)
        try {
            if ($t[0] -eq 'diachi') {
                Send "hwnd:$h" ('Ⓛ' + $t[1])
                $got = '(không đọc được)'
                for ($i = 0; $i -lt 40; $i++) {
                    $el = [Windows.Automation.AutomationElement]::FocusedElement; $p = $null
                    if ($el.TryGetCurrentPattern([Windows.Automation.ValuePattern]::Pattern, [ref]$p)) { $got = $p.Current.Value; if ($got -ceq $t[3]) { break } }
                    Start-Sleep -Milliseconds 100
                }
                Check "$name thanh địa chỉ" $t[1] $got $t[3]
                Send "hwnd:$h" 'Ⓐ⎋'
            } else {
                $p = $null; $ready = $false
                for ($i = 0; $i -lt 150 -and -not $ready; $i++) {
                    $el = $win.FindFirst('Descendants', $lbl)
                    $ready = $el -and $el.TryGetCurrentPattern([Windows.Automation.ValuePattern]::Pattern, [ref]$p) -and $p.Current.Value
                    if (-not $ready) { Start-Sleep -Milliseconds 200 }
                }
                if (-not $ready) { $script:failed++; Write-Host "  [$name $($t[0])] SAI : trang thử không mở được"; continue }
                # Xoá lùi liền tay nhanh hơn 80 ms một phím ở ô `chude` thì chính trang điền gợi ý đè lên, kết quả tuỳ lúc.
                $fast = $t[0] -eq 'chude' -and $t[1] -match '⌫⌫'
                # Ngón tay còn đè phím lúc bộ gõ phát lại nó.
                $slow = $t[0] -in 'ce', 'tav' -and $t[1] -match '…⏎'
                Send "hwnd:$h" $t[1] $(if ($t[0] -eq 'lag') { 35 } elseif ($t[0] -eq 'tre') { 60 } elseif ($t[0] -eq 'nang') { 80 } elseif ($fast) { [Math]::Max(40, $Gap) } elseif ($slow) { 80 } elseif ($t[1] -match 'Ⓤ|7[⇄␣]') { 5 } else { $Gap })
                # Edge vừa mở trên máy chậm có lúc khựng gần 1 giây ở phím đầu tiên (đã ghi vết), các phím sau vẫn
                # tới đủ: chờ tới 3 giây mới kết luận.
                for ($i = 0; $i -lt 12; $i++) {
                    $j = $p.Current.Value | ConvertFrom-Json
                    # Kết quả thứ hai (nếu có) cũng đúng: gợi ý của trang bật ra ngay trước phím xoá lùi thì phím ấy chỉ bỏ gợi ý,
                    # hay xoá một chữ của gợi ý. Bàn phím tiếng Anh cũng vậy.
                    if ((("$($j.($t[2]))" -replace "`r`n|`r", "`n") -replace [char]0xA0, ' ') -cin $t[3..4]) { break }
                    Start-Sleep -Milliseconds 250
                }
                if ($i -in 1..11) { Write-Host "  [$name $($t[0])] chữ tới chậm khoảng $($i * 250) ms" }
                if ($i -ge 12) {
                    $at = [Windows.Automation.AutomationElement]::FocusedElement.Current
                    Write-Host "  [$name $($t[0])] con trỏ đang ở '$($at.Name)' ($($at.ClassName)), trang báo '$($j.focus)', trang nhận $($j.toi)"
                }
                Check "$name $($t[0])" $t[1] $j.($t[2]) $(if ($t[4] -and $j.($t[2]) -ceq $t[4]) { $t[4] } else { $t[3] })
                if ($t[0] -eq 'do') {
                    # Chữ có dấu phải hiện nhanh như gõ tiếng Anh: hơn không quá một khung hình.
                    $middle = { Start-Sleep -Milliseconds 300; $n = @(("$(($p.Current.Value | ConvertFrom-Json).hien)" -split ' ') | Where-Object { $_ } | ForEach-Object { [double]::Parse($_, [Globalization.CultureInfo]::InvariantCulture) }); $n }
                    $v = @(& $middle); Send "hwnd:$h" "⇄$slowText⇄"; $all = @(& $middle); $e = @($all | Select-Object -Skip $v.Count)
                    $mid = { param($n) $s = @($n | Sort-Object); if ($s.Count) { $s[[int][Math]::Floor($s.Count / 2)] } else { 999 } }
                    $a = & $mid $v; $b = & $mid $e
                    Write-Host "  [$name] phím tới lúc chữ hiện: chế độ V $a ms ($($v.Count) phím), chế độ E $b ms ($($e.Count) phím)"
                    Check "$name chữ hiện kịp" "V $a ms, E $b ms" $(if ($v.Count -ge 40 -and $e.Count -ge 40 -and $a -le $b + 17) { 'kịp' } else { 'CHẬM' }) 'kịp'
                }
                if ($t[0] -eq 'bam') {
                    # Đang gõ dở thì bấm chuột: về đầu ô (chữ mới nằm đó, từ cũ còn nguyên), rồi sang ô khác.
                    foreach ($c in @('text', 'as', 'text', 'áViệt'), @('ta', 'Tooi', 'tav', 'Tôi')) {
                        $r = $win.FindFirst('Descendants', (New-Object Windows.Automation.PropertyCondition ([Windows.Automation.AutomationElement]::NameProperty), $c[0])).Current.BoundingRectangle
                        & $exe click-window "hwnd:$h" ([int]$r.Left + 3) ([int]($r.Top + $r.Height / 2)) | Out-Null; Start-Sleep -Milliseconds 300
                        Send "hwnd:$h" $c[1]
                        $j = $p.Current.Value | ConvertFrom-Json
                        Check "$name bấm chuột" $c[1] $j.($c[2]) $c[3]
                    }
                    Check "$name bấm chuột" 'ô cũ' $j.text 'áViệt'
                }
            }
        } finally {
            Get-CimInstance Win32_Process -Filter "Name='$proc.exe'" | Where-Object CommandLine -like "*phimmoc-o-nhap-$PID*" | ForEach-Object { Stop-Process -Id $_.ProcessId -Force -ErrorAction SilentlyContinue }
            # Chờ thoát hẳn: không thì ca sau có thể lấy nhầm cửa sổ sắp đóng của ca này.
            for ($i = 0; $i -lt 25; $i++) {
                Start-Sleep -Milliseconds 200
                if (-not (Get-CimInstance Win32_Process -Filter "Name='$proc.exe'" | Where-Object CommandLine -like "*phimmoc-o-nhap-$PID*")) { break }
            }
        }
    }
}

# Ứng dụng kiểu Windows 11 (XAML): ô tìm của Settings. Không thử ô tìm của menu Start: nó gửi chữ lên mạng.
function Test-Settings {
    if (Get-Process SystemSettings -ErrorAction SilentlyContinue | Where-Object { $_.Responding -and $_.MainWindowHandle -ne 0 }) { Write-Host '==> Bỏ qua Settings: đang mở'; return }
    Write-Host '==> Settings'
    $UIA = [Windows.Automation.AutomationElement]
    $isSettings = New-Object Windows.Automation.AndCondition (New-Object Windows.Automation.PropertyCondition $UIA::ClassNameProperty, 'ApplicationFrameWindow'), (New-Object Windows.Automation.OrCondition (New-Object Windows.Automation.PropertyCondition $UIA::NameProperty, 'Settings'), (New-Object Windows.Automation.PropertyCondition $UIA::NameProperty, 'Cài đặt'))
    $isEdit = New-Object Windows.Automation.PropertyCondition $UIA::ControlTypeProperty, ([Windows.Automation.ControlType]::Edit)
    if ($UIA::RootElement.FindFirst('Children', $isSettings)) { Write-Host '==> Bỏ qua Settings: đang mở'; return }
    Start-Process 'ms-settings:about'
    $win = $box = $null
    for ($i = 0; $i -lt 40 -and -not $box; $i++) {
        Start-Sleep -Milliseconds 250
        if (-not $win) { $win = $UIA::RootElement.FindFirst('Children', $isSettings) }
        if ($win) { $box = $win.FindFirst('Descendants', $isEdit) }
    }
    if (-not $box) { $script:failed++; Write-Host '  [Settings] SAI : không thấy ô tìm'; return }
    try {
        $h = $win.Current.NativeWindowHandle
        foreach ($c in $plain) {
            # Ô tìm một dòng của XAML xoá từ theo cách riêng của nó.
            if ($c[0] -match '⊠|⇦') { continue }
            # Ứng dụng này chỉ nạp được bộ gõ đã cài, không nạp bản trong dist\.
            if ($c[0] -match '^This|⇆') {
                $dll = (Get-Process SystemSettings).Modules | Where-Object ModuleName -eq 'phimmoc_tsf.dll'
                Write-Host "  [Settings] đang nạp $($dll.FileName) $($dll.FileVersionInfo.ProductVersion)"
                if ([version]$dll.FileVersionInfo.ProductVersion -lt $(if ($c[0] -match '⇆') { '2.0.0' } else { '1.2.0' })) { continue }
            }
            & $exe type-window "hwnd:$h" '→' $Gap keep | Out-Null
            $box.SetFocus(); Start-Sleep -Milliseconds 200
            Send "hwnd:$h" ('Ⓐ⌫' + $c[0])
            $p = $null; [void]$box.TryGetCurrentPattern([Windows.Automation.ValuePattern]::Pattern, [ref]$p)
            Check 'Settings' $c[0] $p.Current.Value $c[1]
        }
    } finally {
        $w = $null
        if ($win.TryGetCurrentPattern([Windows.Automation.WindowPattern]::Pattern, [ref]$w)) { $w.Close() }
    }
}

# Kiểu gõ Telex, chế độ V cho các ứng dụng thử; xong thì trả lại như cũ.
$config = 'HKCU:\Software\PhimMoc\Config'; $modes = 'HKCU:\Software\PhimMoc\Modes'
if (-not (Test-Path $config)) { New-Item $config -Force | Out-Null }
$oldMethod = (Get-ItemProperty $config).InputMethod
$oldToggle = (Get-ItemProperty $config).ToggleKey
$oldCapital = (Get-ItemProperty $config).Capitalize
Set-ItemProperty $config -Name Capitalize -Value ([int][bool]$VietHoa) -Type DWord
$oldModes = @{}
foreach ($e in 'powershell.exe', 'systemsettings.exe', 'excel.exe', 'powerpnt.exe', 'msedge.exe', 'chrome.exe', 'brave.exe') {
    $v = (Get-ItemProperty $modes -Name $e -ErrorAction SilentlyContinue).$e
    if ($null -ne $v) { $oldModes[$e] = $v; Remove-ItemProperty $modes -Name $e }
}
Set-ItemProperty $config -Name InputMethod -Value 0 -Type DWord
Set-ItemProperty $config -Name ToggleKey -Value 0 -Type DWord
if (-not $DaCai) { & "$PSScriptRoot\dll-thu.ps1" } # -DaCai: thử bản đã cài, để so với bản đang phát triển
$lang = $null
try {
    $lang = Set-Language '042a'
    if (-not $lang) { throw 'không chuyển được sang Phím Mộc' }
    if ($Apps -contains 'WinForms') { Write-Host '==> WinForms'; foreach ($k in 'TextBox', 'RichTextBox', 'ListView', 'TreeView', 'ListBox', 'ComboBox', 'DataGridView', 'DoiTen', 'TextBoxCham', 'Menu⎇', 'Menu⇅', 'Menu⑨', 'Menu⎈', 'Menu⇧', 'Menu⑩', 'Menu⌘', 'Menu◎', 'Menu◉', 'Menu◍') { if (-not $Only -or ($k -replace '\W') -in ($Only -split ',')) { Test-Net $k } } }
    if ($Apps -contains 'WPF') { Write-Host '==> WPF'; foreach ($k in 'WPF', 'WPFCham') { if (-not $Only -or $k -in ($Only -split ',')) { Test-Net $k } } }
    if ($Apps -contains 'Settings') { Test-Settings }
    if ($Apps -contains 'Excel') { Test-Office 'Excel' 'Excel.Application' 'EXCEL' {
        param($x)
        $x.Visible = $true; $x.DisplayAlerts = $false
        $book = $x.Workbooks.Add(); $sheet = $book.ActiveSheet; $to = "hwnd:$($x.Hwnd)"
        Start-Sleep 2
        $row = 1; $sep = $x.International(5) # dấu ngăn tham số theo vùng của Windows
        # Cột mới cho mỗi ca, trừ nhóm gợi ý (cùng cột để Excel tự điền theo ô phía trên).
        foreach ($c in @(
            # Excel không cho đọc chữ đứng trước, nên từ đầu câu tiếng Anh không sửa lại được.
            @('Vieejt Nam⏎', 'Việt Nam', 1), @('Vieets⏎', 'Viết', 1), @('Vieetj⌫⌫⌫nh⏎', 'Vnh', 1), @('Quynhf cuuws⏎', 'Quỳnh cứu', 1), @('Quyts⏎', 'Quýt', 1), @('This option is⏎', 'Thí option is', 1),
            @('NGUWOWIF⏎', 'NGƯỜI', 2), @("=sum(1${sep}2)⏎", '3', 2), @("=if(1>0${sep}5${sep}6)⏎", '5', 2), @("=max(4${sep}9)⏎", '9', 2),
            @('user yes⏎', 'user yes', 3), @('Vieejt✎⌫c⏎', 'Việc', 3), @('Tooi⇥', 'Tôi', 4),
            # Tên ô trong công thức không phải chữ Việt, chữ trong nháy kép thì có; ô sau lại là chữ thường.
            @('=as5+2⏎', '2', 5), @("=if(as1=0${sep}\""DDungs\""${sep}\""Sai\"")⏎", 'Đúng', 5), @('=sum(as1:ax3)+7⌫8⏎', '8', 5), @('as quys⏎', 'á quý', 5)
        )) {
            $sheet.Cells.Item($row, $c[2]).Select() | Out-Null
            Send $to $c[0]
            $cell = $sheet.Cells.Item($row, $c[2])
            if ($cell.Text -like '#*') { Write-Host "  [Excel] công thức hỏng: $($cell.Formula)" }
            Check 'Excel' $c[0] $cell.Text $c[1]
            $at = $x.ActiveCell
            $moved = if ($c[0].EndsWith('⇥')) { $at.Column -eq $c[2] + 1 -and $at.Row -eq $row } else { $at.Row -eq $row + 1 -and $at.Column -eq $c[2] }
            if (-not $moved) { $script:failed++; Write-Host "  [Excel] SAI : $($c[0]) không sang ô kế (đang ở $($at.Address($false, $false)))"; Send $to '⎋' }
            $row++
        }
        # Đang gõ dở thì click sang ô khác: chữ phải nằm lại ô cũ, từ mới bắt đầu sạch ở ô mới.
        $from = $sheet.Range('F3'); $next = $sheet.Range('H6'); $pane = $x.ActiveWindow.ActivePane
        $dpi = $pane.PointsToScreenPixelsX(72) - $pane.PointsToScreenPixelsX(0)
        $cx = $pane.PointsToScreenPixelsX(0) + [int](($next.Left + $next.Width / 2) * $dpi / 72)
        $cy = $pane.PointsToScreenPixelsY(0) + [int](($next.Top + $next.Height / 2) * $dpi / 72)
        $from.Select() | Out-Null
        Send $to 'Vieejt'
        & $exe click-window $to $cx $cy | Out-Null; Start-Sleep -Milliseconds 400
        Check 'Excel' 'click sang ô khác' $x.ActiveCell.Address($false, $false) 'H6'
        Send $to 'Tooi⏎'
        Check 'Excel' 'ô cũ sau khi click' $from.Text 'Việt'
        Check 'Excel' 'ô mới sau khi click' $next.Text 'Tôi'
        $book.Close($false)
    } }
    if ($Apps -contains 'PowerPoint') { Test-Office 'PowerPoint' 'PowerPoint.Application' 'POWERPNT' {
        param($x)
        $x.Visible = -1
        $deck = $x.Presentations.Add(-1); $slide = $deck.Slides.Add(1, 12); $to = "hwnd:$($x.HWND)"
        Start-Sleep 2
        foreach ($c in $plain) {
            # Xoá cả từ thì PowerPoint tự bỏ luôn dấu cách trước nó, bàn phím thường cũng vậy.
            if ($c[0] -match '⊠|⇦') { continue }
            $box = $slide.Shapes.AddTextbox(1, 50, 50, 500, 60); $box.TextFrame.TextRange.Text = 'x'
            $x.Activate(); $box.TextFrame.TextRange.Select()
            Send $to ('Ⓐ' + $c[0] + '→')
            # PowerPoint tự viết hoa đầu câu.
            $got = $box.TextFrame.TextRange.Text; $cap = $c[1].Substring(0, 1).ToUpper() + $c[1].Substring(1)
            Check 'PowerPoint' $c[0] $got $(if ($got -ceq $cap) { $cap } else { $c[1] })
            $box.Delete()
        }
        $deck.Saved = -1; $deck.Close()
    } }
    if ($Apps -contains 'Edge') { Test-Browser 'Edge' 'msedge' 'C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe' }
    if ($Apps -contains 'Chrome') { Test-Browser 'Chrome' 'chrome' 'C:\Program Files\Google\Chrome\Application\chrome.exe' }
    if ($Apps -contains 'Brave') { Test-Browser 'Brave' 'brave' 'C:\Program Files\BraveSoftware\Brave-Browser\Application\brave.exe' }
} catch { $script:failed++; Write-Host "DỪNG: $_ ($($_.InvocationInfo.ScriptLineNumber))" }
finally {
    & "$PSScriptRoot\dll-thu.ps1" -Off
    if ($lang -and $lang -ne '042a') { [void](Set-Language $lang) }
    if ($null -eq $oldToggle) { Remove-ItemProperty $config -Name ToggleKey -ErrorAction SilentlyContinue } else { Set-ItemProperty $config -Name ToggleKey -Value $oldToggle -Type DWord }
    if ($null -eq $oldCapital) { Remove-ItemProperty $config -Name Capitalize -ErrorAction SilentlyContinue } else { Set-ItemProperty $config -Name Capitalize -Value $oldCapital -Type DWord }
    if ($null -eq $oldMethod) { Remove-ItemProperty $config -Name InputMethod -ErrorAction SilentlyContinue } else { Set-ItemProperty $config -Name InputMethod -Value $oldMethod -Type DWord }
    foreach ($e in $oldModes.Keys) { Set-ItemProperty $modes -Name $e -Value $oldModes[$e] -Type DWord }
    Remove-Item $tmp -Recurse -Force -ErrorAction SilentlyContinue
}
$crashes = & "$PSScriptRoot\sap.ps1" -Since $started
if ($crashes) { $script:failed += $crashes }
Write-Host "`n$script:passed ca đúng, $script:failed ca sai"
if ($script:failed) { exit 1 }
