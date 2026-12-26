# Trả về số lần ứng dụng thử hay chính Phím Mộc bị sập, bị treo từ lúc $Since, theo nhật ký của Windows. Gõ đúng
# chữ chưa đủ: có lần Notepad++ sập mà bài thử chỉ thấy "không gõ được".
param([Parameter(Mandatory)][datetime]$Since)
$apps = 'phimmoc|notepad|msedge|chrome|firefox|winword|excel|powerpnt|WindowsTerminal|explorer|powershell|soffice|java'
# Windows ghi nhật ký chậm hơn lúc sập một chút.
Start-Sleep -Seconds 2
$found = @(Get-WinEvent -FilterHashtable @{ LogName = 'Application'; ProviderName = 'Application Error', 'Application Hang'; StartTime = $Since } -ErrorAction SilentlyContinue |
    Where-Object { $_.Message -match $apps })
foreach ($e in $found) { Write-Host "  SẬP $($e.TimeCreated.ToString('HH:mm:ss')): $(($e.Message -split "`r?`n")[0..3] -join ' | ')" }
$found.Count
