# Vẽ hai biểu tượng phím gỗ, đủ các cỡ Windows dùng: chữ V (assets\phimmoc.ico, của bộ gõ) và tia
# sét (assets\go-nhanh.ico, của ô gõ nhanh).
# Chỉ cần chạy lại khi đổi hình; file .ico đã có sẵn trong mã nguồn.
param([string]$Preview = '')
$ErrorActionPreference = 'Stop'
Set-Location (Split-Path $PSScriptRoot -Parent)
Add-Type -AssemblyName System.Drawing
function Rounded([float]$x, [float]$y, [float]$w, [float]$h, [float]$r) {
    $p = New-Object Drawing.Drawing2D.GraphicsPath; $d = 2 * $r
    $p.AddArc($x, $y, $d, $d, 180, 90); $p.AddArc($x + $w - $d, $y, $d, $d, 270, 90)
    $p.AddArc($x + $w - $d, $y + $h - $d, $d, $d, 0, 90); $p.AddArc($x, $y + $h - $d, $d, $d, 90, 90)
    $p.CloseFigure(); $p
}
function Rgb([string]$hex) { [Drawing.ColorTranslator]::FromHtml($hex) }
function Draw([int]$n, [switch]$Bolt) {
    # Cỡ nhỏ vẽ lớn gấp 8 rồi thu lại cho mịn.
    $k = if ($n -le 64) { 8 } else { 4 }; $s = $n * $k
    $big = New-Object Drawing.Bitmap $s, $s; $g = [Drawing.Graphics]::FromImage($big)
    $g.SmoothingMode = 'AntiAlias'; $g.PixelOffsetMode = 'HighQuality'
    $u = $s / 256.0; $small = $n -le 24
    # Thân phím: gỗ sẫm.
    $m = if ($small) { 0 } else { 8 * $u }; $side = $s - 2 * $m
    $body = Rounded $m $m $side $side (52 * $u)
    $area = New-Object Drawing.RectangleF 0, 0, $s, $s
    $dark = New-Object Drawing.Drawing2D.LinearGradientBrush $area, (Rgb '#8A5530'), (Rgb '#4E2B14'), 90
    $g.FillPath($dark, $body)
    # Mặt phím: gỗ sáng, lõm nhẹ, lệch lên trên như phím thật.
    $l = if ($small) { 18 * $u } else { 32 * $u }; $t = if ($small) { 10 * $u } else { 20 * $u }
    $w = $s - 2 * $l; $h = $s - $t - $(if ($small) { 32 * $u } else { 48 * $u })
    $face = Rounded $l $t $w $h (38 * $u)
    $light = New-Object Drawing.Drawing2D.LinearGradientBrush $area, (Rgb '#EDC38A'), (Rgb '#CF9350'), 90
    $g.FillPath($light, $face)
    if (-not $small) {
        $g.SetClip($face)
        foreach ($i in 0..8) {
            # Vân gỗ: đường cong mảnh, đậm nhạt xen kẽ.
            $y = $t + (4 + $i * 25) * $u; $a = if ($i % 2) { 38 } else { 62 }
            $pen = New-Object Drawing.Pen ([Drawing.Color]::FromArgb($a, 122, 70, 30)), ((3 + $i % 3) * $u)
            $g.DrawBezier($pen, 0, $y, (90 * $u), ($y - (16 - 3 * $i) * $u), (165 * $u), ($y + (22 - 2 * $i) * $u), $s, ($y + 4 * $u))
        }
        $g.ResetClip()
        $edge = New-Object Drawing.Pen ([Drawing.Color]::FromArgb(130, 255, 236, 200)), (4 * $u); $g.DrawPath($edge, $face)
    }
    # Chữ V vẽ bằng đa giác: không phụ thuộc phông chữ trên máy.
    $cx = $s / 2; $top = $t + $h * 0.17; $bottom = $t + $h * 0.85
    $half = $(if ($small) { 80 } else { 68 }) * $u; $stroke = $(if ($small) { 46 } else { 38 }) * $u; $tip = $stroke * 0.62
    $notch = $bottom - ($bottom - $top) * 0.33
    $v = [Drawing.PointF[]]@(
        (New-Object Drawing.PointF ($cx - $half), $top), (New-Object Drawing.PointF ($cx - $half + $stroke), $top),
        (New-Object Drawing.PointF $cx, $notch),
        (New-Object Drawing.PointF ($cx + $half - $stroke), $top), (New-Object Drawing.PointF ($cx + $half), $top),
        (New-Object Drawing.PointF ($cx + $tip), $bottom), (New-Object Drawing.PointF ($cx - $tip), $bottom))
    if ($Bolt) {
        # Toạ độ tính theo khung chữ V: ngang -1..1, dọc 0..1.
        $v = [Drawing.PointF[]]@(foreach ($q in @(0.30, -0.06), @(-0.78, 0.60), @(-0.08, 0.60), @(-0.30, 1.08), @(0.78, 0.40), @(0.08, 0.40)) {
            New-Object Drawing.PointF ($cx + $half * $q[0]), ($top + ($bottom - $top) * $q[1]) })
    }
    $ink = New-Object Drawing.SolidBrush (Rgb '#3B1D0B'); $g.FillPolygon($ink, $v); $g.Dispose()
    $out = New-Object Drawing.Bitmap $n, $n; $g = [Drawing.Graphics]::FromImage($out)
    $g.InterpolationMode = 'HighQualityBicubic'; $g.PixelOffsetMode = 'HighQuality'; $g.CompositingMode = 'SourceCopy'
    $attr = New-Object Drawing.Imaging.ImageAttributes; $attr.SetWrapMode('TileFlipXY')
    $g.DrawImage($big, (New-Object Drawing.Rectangle 0, 0, $n, $n), 0, 0, $s, $s, 'Pixel', $attr); $g.Dispose(); $big.Dispose(); $out
}
# Cỡ dưới 256 để dạng BMP 32 bit (chương trình cũ chỉ đọc được dạng này), 256 để PNG cho nhẹ.
function Encode([Drawing.Bitmap]$b) {
    $ms = New-Object IO.MemoryStream; $n = $b.Width
    if ($n -ge 256) { $b.Save($ms, [Drawing.Imaging.ImageFormat]::Png); return , $ms.ToArray() }
    $bw = New-Object IO.BinaryWriter $ms; $mask = [int][Math]::Ceiling($n / 32) * 4
    $bw.Write([int]40); $bw.Write([int]$n); $bw.Write([int](2 * $n)); $bw.Write([int16]1); $bw.Write([int16]32); $bw.Write([int]0)
    $bw.Write([int]($n * ($n * 4 + $mask))); foreach ($i in 1..4) { $bw.Write([int]0) }
    for ($y = $n - 1; $y -ge 0; $y--) { for ($x = 0; $x -lt $n; $x++) { $bw.Write($b.GetPixel($x, $y).ToArgb()) } }
    $bw.Write((New-Object byte[] ($n * $mask))); $bw.Flush(); , $ms.ToArray()
}
$sizes = 16, 20, 24, 32, 40, 48, 64, 128, 256
function Save-Icon([string]$path, $bitmaps) {
$data = New-Object Collections.ArrayList; foreach ($b in $bitmaps) { [void]$data.Add((Encode $b)) }
$file = New-Object IO.MemoryStream; $bw = New-Object IO.BinaryWriter $file
$bw.Write([int16]0); $bw.Write([int16]1); $bw.Write([int16]$sizes.Count); $at = 6 + 16 * $sizes.Count
for ($i = 0; $i -lt $sizes.Count; $i++) {
    $n = [byte]($sizes[$i] % 256); $bw.Write($n); $bw.Write($n); $bw.Write([int16]0); $bw.Write([int16]1); $bw.Write([int16]32)
    $bw.Write([int]$data[$i].Length); $bw.Write([int]$at); $at += $data[$i].Length
}
foreach ($d in $data) { $bw.Write([byte[]]$d) }; $bw.Flush()
[IO.File]::WriteAllBytes((Join-Path (Get-Location) $path), $file.ToArray())
Write-Host "$path`: $($file.Length) byte, $($sizes.Count) cỡ"
}
$bitmaps = @($sizes | ForEach-Object { Draw $_ }); Save-Icon 'assets\phimmoc.ico' $bitmaps
$bolts = @($sizes | ForEach-Object { Draw $_ -Bolt }); Save-Icon 'assets\go-nhanh.ico' $bolts
# Ảnh cho README.
$bitmaps[$sizes.IndexOf(128)].Save((Join-Path (Get-Location) 'assets\phimmoc.png'))
if ($Preview) {
    $sheet = New-Object Drawing.Bitmap 700, 280; $g = [Drawing.Graphics]::FromImage($sheet); $g.Clear([Drawing.Color]::White)
    $g.FillRectangle([Drawing.Brushes]::Black, 0, 210, 700, 70); $x = 8
    foreach ($b in $bolts) { $g.DrawImage($b, $x, 4, $b.Width, $b.Height); if ($b.Width -le 48) { $g.DrawImage($b, $x, 220, $b.Width, $b.Height) }; $x += $b.Width + 8 }
    $sheet.Save($Preview)
}

