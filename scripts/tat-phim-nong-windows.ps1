# Tắt phím nóng Ctrl+Shift của Windows (đổi bàn phím trong cùng ngôn ngữ), vì Phím Mộc dùng
# Ctrl+Shift để đổi Việt / Anh: để cả hai cùng bật thì mỗi lần bấm Windows chuyển sang bàn
# phím Vietnamese có sẵn và tắt Phím Mộc. Alt+Shift (đổi ngôn ngữ) giữ nguyên.
#
# Phải chạy từ cửa sổ PowerShell thường. Chạy từ bên trong một ứng dụng đóng gói (MSIX) thì
# lệnh chỉ ghi vào bản sao registry riêng của ứng dụng đó, không có tác dụng thật.
#
# Hoàn tác: .\scripts\tat-phim-nong-windows.ps1 -Undo
param([switch]$Undo)
$ErrorActionPreference = 'Stop'
$key = 'HKCU:\Keyboard Layout\Toggle'
if (-not (Test-Path $key)) { New-Item $key | Out-Null }
if ($Undo) { Remove-ItemProperty $key -Name 'Layout Hotkey' -ErrorAction SilentlyContinue }
else { Set-ItemProperty $key -Name 'Layout Hotkey' -Value '3' -Type String }
# SPI_SETLANGTOGGLE: Windows đọc lại ngay, không cần đăng xuất.
Add-Type -Namespace PhimMoc -Name Spi -MemberDefinition '[DllImport("user32.dll", SetLastError = true)] public static extern bool SystemParametersInfo(uint action, uint param, IntPtr data, uint flags);'
$ok = [PhimMoc.Spi]::SystemParametersInfo(0x5B, 0, [IntPtr]::Zero, 0)
Write-Host "Layout Hotkey = $((Get-ItemProperty $key).'Layout Hotkey'); Windows đọc lại: $ok"
