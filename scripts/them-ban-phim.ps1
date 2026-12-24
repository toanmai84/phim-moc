# Thêm Phím Mộc vào danh sách bàn phím của người dùng đang đăng nhập (khi phát triển, chưa dùng
# bộ cài). DLL phải được đăng ký trước. Dùng cùng hàm Windows với bộ cài.
#
# Phải chạy từ cửa sổ PowerShell thường. Chạy từ bên trong một ứng dụng đóng gói (MSIX) thì
# danh sách chỉ được ghi vào bản sao registry riêng của ứng dụng đó: gõ được tới khi đăng xuất,
# đăng nhập lại là mất.
#
# Hoàn tác: .\scripts\them-ban-phim.ps1 -Undo
param([switch]$Undo)
$ErrorActionPreference = 'Stop'
$tip = '042a:{470C6CE7-9E50-4E89-95AB-87CB722CA34A}{CC34750A-3A0C-4917-9BB6-1A931D30B740}'
Add-Type -Namespace PhimMoc -Name Kbd -MemberDefinition @'
[DllImport("input.dll", CharSet = CharSet.Unicode)] public static extern bool InstallLayoutOrTip(string id, uint flags);
[DllImport("kernel32.dll")] public static extern int GetCurrentPackageFullName(ref uint len, IntPtr name);
'@
$len = [uint32]0
if ([PhimMoc.Kbd]::GetCurrentPackageFullName([ref]$len, [IntPtr]::Zero) -ne 15700) { Write-Host 'Đang chạy bên trong một ứng dụng đóng gói: mở cửa sổ PowerShell thường rồi chạy lại.'; exit 2 }
$ok = [PhimMoc.Kbd]::InstallLayoutOrTip($tip, [uint32][bool]$Undo)
# Tiếng Việt có thể đã có bàn phím mặc định khác: đặt Phím Mộc làm mặc định của Tiếng Việt, nếu
# không Alt+Shift vẫn chọn bàn phím cũ.
Add-Type -TypeDefinition @'
using System; using System.Runtime.InteropServices;
namespace PhimMoc {
    // Chỉ khai báo tới hàm cần dùng; thứ tự theo msctf.h.
    [ComImport, Guid("1F02B6C5-7842-4EE6-8A0B-9A24183A95CA"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    interface IProfiles {
        void Register(); void Unregister(); void AddLanguageProfile(); void RemoveLanguageProfile(); void EnumInputProcessorInfo(); void GetDefaultLanguageProfile();
        [PreserveSig] int SetDefaultLanguageProfile(ushort lang, ref Guid clsid, ref Guid profile);
    }
    public static class Profiles {
        public static int SetDefault(ushort lang, Guid clsid, Guid profile) {
            var o = Activator.CreateInstance(Type.GetTypeFromCLSID(new Guid("33C53A50-F456-4884-B049-85FD643ECFED")));
            return ((IProfiles)o).SetDefaultLanguageProfile(lang, ref clsid, ref profile);
        }
    }
}
'@
if ($ok -and -not $Undo) { Write-Host ('Mặc định của Tiếng Việt: 0x{0:x8}' -f [PhimMoc.Profiles]::SetDefault(0x042a, '470C6CE7-9E50-4E89-95AB-87CB722CA34A', 'CC34750A-3A0C-4917-9BB6-1A931D30B740')) }
Write-Host "Windows cập nhật danh sách: $ok"
Get-ChildItem 'HKCU:\Control Panel\International\User Profile' | ForEach-Object { Write-Host "  $($_.PSChildName): $(($_.Property | Where-Object { $_ -like '*:*' }) -join ', ')" }
if (-not $ok) { exit 1 }
