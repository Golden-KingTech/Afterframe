# Draws the Crust logo and packs it into app.res with the version from Cargo.toml, which .cargo/config.toml links into the app.
# Run it again after changing the version.
# Icon 1 is the app. Near the clock, 2 is recording, 3 is on and 4 is off. 5 is in the settings window. After changing it, run "cargo clean -p crust" before building.
Add-Type -AssemblyName System.Drawing
function Color($hex) { [Drawing.ColorTranslator]::FromHtml($hex) }
function Fade($from, $to, $start, $end) {
    $b = New-Object Drawing.Drawing2D.LinearGradientBrush (New-Object Drawing.PointF $start), (New-Object Drawing.PointF $end), (Color $from), (Color $to)
    $b.WrapMode = 'TileFlipXY'
    $b
}
function Solid($hex) { New-Object Drawing.SolidBrush (Color $hex) }
# A slice of pizza crust that points right like a play button.
function Draw($size, $kind) {
    $big = New-Object Drawing.Bitmap 1024, 1024
    $g = [Drawing.Graphics]::FromImage($big); $g.SmoothingMode = 'AntiAlias'; $g.ScaleTransform(8, 8)
    $fade = Fade '#FFC04D' '#D92B12' @(24, 24) @(100, 104)
    if ($kind -eq 'app') {
        $tile = New-Object Drawing.Drawing2D.GraphicsPath
        foreach ($c in @(0, 0, 180), @(72, 0, 270), @(72, 72, 0), @(0, 72, 90)) { $tile.AddArc($c[0], $c[1], 56, 56, $c[2], 90) }
        $tile.CloseFigure()
        $g.FillPath((Fade '#2C2E38' '#0C0D10' @(-2, -2) @(130, 130)), $tile)
        $crust = $slice = $fade
    }
    else {
        # No tile, so the slice can fill the space. On uses the accent color of the settings window.
        $g.TranslateTransform(64, 64); $g.ScaleTransform(1.36, 1.36); $g.TranslateTransform(-67, -64)
        if ($kind -eq 'logo') { $crust = $slice = $fade }
        else {
            $crust = Solid @{ on = '#F0702C'; off = '#8E8E94'; recording = '#FFFFFF' }[$kind]
            $slice = Solid @{ on = '#FFFFFF'; off = '#8E8E94'; recording = '#FF3B3B' }[$kind]
        }
    }
    $g.TranslateTransform(64, 64); $g.RotateTransform(-10); $g.TranslateTransform(-64, -64)
    $pen = New-Object Drawing.Pen $crust, 19; $pen.StartCap = 'Round'; $pen.EndCap = 'Round'
    $g.DrawBezier($pen, [float]37, [float]33, [float]32.33, [float]53.67, [float]32.33, [float]74.33, [float]37, [float]95)
    if ($kind -eq 'recording') { $g.FillEllipse($slice, 55, 42, 44, 44) }
    else {
        $points = [Drawing.PointF[]]@((New-Object Drawing.PointF 59, 42), (New-Object Drawing.PointF 103, 64), (New-Object Drawing.PointF 59, 86))
        $pen = New-Object Drawing.Pen $slice, 9; $pen.LineJoin = 'Round'
        $g.FillPolygon($slice, $points); $g.DrawPolygon($pen, $points)
    }
    $g.Dispose()
    $out = New-Object Drawing.Bitmap $size, $size
    $g = [Drawing.Graphics]::FromImage($out); $g.InterpolationMode = 'HighQualityBicubic'; $g.PixelOffsetMode = 'HighQuality'
    $g.DrawImage($big, 0, 0, $size, $size); $g.Dispose(); $big.Dispose()
    $out
}
function Png($b) { $m = New-Object IO.MemoryStream; $b.Save($m, [Drawing.Imaging.ImageFormat]::Png); , $m.ToArray() }
function Dib($b) {
    $n = $b.Width; $m = New-Object IO.MemoryStream; $w = New-Object IO.BinaryWriter $m
    $w.Write([int]40); $w.Write([int]$n); $w.Write([int](2 * $n)); $w.Write([int16]1); $w.Write([int16]32); 1..6 | ForEach-Object { $w.Write([int]0) }
    for ($y = $n - 1; $y -ge 0; $y--) { for ($x = 0; $x -lt $n; $x++) { $w.Write($b.GetPixel($x, $y).ToArgb()) } }
    $w.Write((New-Object byte[] ([int][math]::Ceiling($n / 32) * 4 * $n)))
    , $m.ToArray()
}
$file = New-Object IO.MemoryStream; $res = New-Object IO.BinaryWriter $file
function Resource($type, $id, [byte[]]$data, $flags = 0x1010, $language = 0x409) {
    $res.Write([int]$data.Length); $res.Write([int]32)
    foreach ($v in 0xFFFF, $type, 0xFFFF, $id) { $res.Write([uint16]$v) }
    $res.Write([int]0); $res.Write([uint16]$flags); $res.Write([uint16]$language); $res.Write([int]0); $res.Write([int]0)
    $res.Write($data); while ($file.Length % 4) { $res.Write([byte]0) }
}
Resource 0 0 (New-Object byte[] 0) 0 0
$next = 1
$kinds = 'app', 'recording', 'on', 'off', 'logo'
foreach ($icon in 1..5) {
    $sizes = if ($icon -eq 1) { 16, 20, 24, 32, 40, 48, 64, 256 } else { 16, 20, 24, 32, 40, 48 }
    $m = New-Object IO.MemoryStream; $list = New-Object IO.BinaryWriter $m
    foreach ($v in 0, 1, $sizes.Count) { $list.Write([uint16]$v) }
    foreach ($s in $sizes) {
        $b = Draw $s $kinds[$icon - 1]; [byte[]]$data = if ($s -eq 256) { Png $b } else { Dib $b }
        Resource 3 $next $data
        $list.Write([byte]($s % 256)); $list.Write([byte]($s % 256)); $list.Write([uint16]0); $list.Write([uint16]1); $list.Write([uint16]32)
        $list.Write([int]$data.Length); $list.Write([uint16]$next); $next++
    }
    Resource 14 $icon $m.ToArray()
}
# What Windows shows under Properties, Details.
$version = (Select-String -Path "$PSScriptRoot\..\Cargo.toml" -Pattern '^version = "(.+)"').Matches[0].Groups[1].Value
# One piece of it: its size, the size of its value, whether that is text, its name, the value and the pieces in it.
function Piece($name, $text, [byte[]]$value, $length, $children) {
    $m = New-Object IO.MemoryStream; $w = New-Object IO.BinaryWriter $m
    foreach ($v in 0, $length, $text) { $w.Write([uint16]$v) }
    $w.Write([Text.Encoding]::Unicode.GetBytes("$name`0")); while ($m.Length % 4) { $w.Write([byte]0) }
    $w.Write($value)
    foreach ($c in $children) { while ($m.Length % 4) { $w.Write([byte]0) }; $w.Write([byte[]]$c) }
    $m.Position = 0; $w.Write([uint16]$m.Length)
    , $m.ToArray()
}
$strings = [ordered]@{
    CompanyName = 'Crust'; FileDescription = 'Crust'; FileVersion = $version; InternalName = 'crust'
    LegalCopyright = 'MIT License'; OriginalFilename = 'Crust.exe'; ProductName = 'Crust'; ProductVersion = $version
}
$list = foreach ($s in $strings.GetEnumerator()) { , (Piece $s.Key 1 ([Text.Encoding]::Unicode.GetBytes("$($s.Value)`0")) ($s.Value.Length + 1) @()) }
$table = Piece '040904B0' 1 (New-Object byte[] 0) 0 $list
$texts = Piece 'StringFileInfo' 1 (New-Object byte[] 0) 0 @(, $table)
$languages = Piece 'VarFileInfo' 1 (New-Object byte[] 0) 0 @(, (Piece 'Translation' 0 ([byte[]](9, 4, 0xB0, 4)) 4 @()))
$n = [int[]]$version.Split('.')
$numbers = foreach ($v in 0xFEEF04BDL, 0x10000L, (65536L * $n[0] + $n[1]), (65536L * $n[2]), (65536L * $n[0] + $n[1]), (65536L * $n[2]), 0x3FL, 0L, 0x40004L, 1L, 0L, 0L, 0L) { [BitConverter]::GetBytes([uint32]$v) }
Resource 16 1 (Piece 'VS_VERSION_INFO' 0 ([byte[]]$numbers) 52 @($texts, $languages))
[IO.File]::WriteAllBytes("$PSScriptRoot\app.res", $file.ToArray())
(Draw 512 'app').Save("$PSScriptRoot\logo.png")
