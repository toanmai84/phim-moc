# Hàm ký số dùng chung (build-setup.ps1 và tao-chung-chi.ps1 nạp bằng dấu chấm).
$CertName = 'Phím Mộc - ký mã'

# Chứng chỉ để ký: thumbprint trong PHIMMOC_CERT, không có thì chứng chỉ tự ký của Phím Mộc.
function Get-PhimMocCert {
    $all = @(Get-ChildItem Cert:\CurrentUser\My -CodeSigningCert | Where-Object { $_.HasPrivateKey -and $_.NotAfter -gt (Get-Date) })
    if ($env:PHIMMOC_CERT) {
        $found = $all | Where-Object Thumbprint -eq $env:PHIMMOC_CERT
        if (-not $found) { throw "Không thấy chứng chỉ $env:PHIMMOC_CERT trong kho của người dùng." }
        return $found
    }
    $all | Where-Object FriendlyName -eq $CertName | Sort-Object NotAfter | Select-Object -Last 1
}

# Ký rồi đọc lại để chắc chữ ký nằm trong file. PHIMMOC_TIMESTAMP: máy chủ đóng dấu thời gian (nên
# dùng với chứng chỉ mua, vì hạn ngắn); máy chủ đó chỉ nhận mã băm, không nhận file.
function Set-PhimMocSignature($cert, [string[]]$files) {
    foreach ($f in $files) {
        $more = @{}; if ($env:PHIMMOC_TIMESTAMP) { $more.TimestampServer = $env:PHIMMOC_TIMESTAMP }
        [void](Set-AuthenticodeSignature -FilePath $f -Certificate $cert -HashAlgorithm SHA256 @more)
        $s = Get-AuthenticodeSignature $f
        # Tự ký thì trạng thái là "UnknownError" (gốc chưa được tin cậy); sai nội dung mới là hỏng.
        if ($s.SignerCertificate.Thumbprint -ne $cert.Thumbprint -or $s.Status -in 'NotSigned', 'HashMismatch') {
            throw "Không ký được $f ($($s.Status))"
        }
    }
}
