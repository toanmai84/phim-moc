# Tạo chứng chỉ tự ký để ký bộ cài và các file của Phím Mộc. Chỉ cần chạy một lần.
#
# Khoá riêng nằm trong kho chứng chỉ của người dùng hiện tại và KHÔNG xuất ra được: không chép đi
# máy khác, không nằm trong mã nguồn. Chữ ký tự ký cho biết file có bị sửa hay không và do cùng
# một người ký; Windows chưa coi là "nhà phát hành tin cậy" như chứng chỉ mua của tổ chức cấp.
# Có chứng chỉ mua thì không cần script này: đặt PHIMMOC_CERT = thumbprint của nó rồi đóng gói.
#
# Phải chạy từ cửa sổ PowerShell thường (không phải từ trong ứng dụng đóng gói MSIX).
$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = [Text.Encoding]::UTF8
. "$PSScriptRoot\ky-so.ps1"
$old = Get-PhimMocCert
if ($old) { Write-Host "Đã có chứng chỉ: $($old.Subject), hạn $($old.NotAfter.ToString('yyyy-MM-dd')), $($old.Thumbprint)"; exit 0 }
$new = New-SelfSignedCertificate -Type CodeSigningCert -Subject 'CN=Mai Mỹ Toàn, O=Phím Mộc' -FriendlyName $CertName `
    -KeyAlgorithm RSA -KeyLength 3072 -HashAlgorithm SHA256 -KeyExportPolicy NonExportable `
    -CertStoreLocation Cert:\CurrentUser\My -NotAfter (Get-Date).AddYears(10)
Write-Host "Đã tạo: $($new.Subject), hạn $($new.NotAfter.ToString('yyyy-MM-dd')), $($new.Thumbprint)"
