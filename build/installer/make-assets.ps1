[CmdletBinding()]
param(
    [string]$OutputDir = ""
)

$ErrorActionPreference = "Stop"
Add-Type -AssemblyName System.Drawing

$scriptDir = Split-Path -Parent $MyInvocation.MyCommand.Path
$root = Split-Path -Parent (Split-Path -Parent $scriptDir)
if ([string]::IsNullOrWhiteSpace($OutputDir)) { $OutputDir = Join-Path $scriptDir "assets" }
New-Item -ItemType Directory -Force -Path $OutputDir | Out-Null

$logoPath = Join-Path $root "public\assets\img\logo-grape.png"
$previewPath = Join-Path $scriptDir "wizard-preview.png"
$fontDir = Join-Path $root "public\assets\fonts"
$regular = Join-Path $fontDir "PlusJakartaSans-Regular.ttf"
$semibold = Join-Path $fontDir "PlusJakartaSans-SemiBold.ttf"
foreach ($path in @($logoPath, $previewPath, $regular, $semibold)) {
    if (-not (Test-Path -LiteralPath $path)) { throw "Asset ausente: $path" }
}

$fonts = New-Object System.Drawing.Text.PrivateFontCollection
$fonts.AddFontFile($regular)
$fonts.AddFontFile($semibold)
$ui = $fonts.Families[0]
$strong = $fonts.Families | Where-Object { $_.Name -like "*SemiBold*" } | Select-Object -First 1
if ($null -eq $strong) { $strong = $ui }

function New-Canvas([int]$width, [int]$height) {
    $bmp = New-Object System.Drawing.Bitmap($width, $height, [System.Drawing.Imaging.PixelFormat]::Format24bppRgb)
    $g = [System.Drawing.Graphics]::FromImage($bmp)
    $g.SmoothingMode = [System.Drawing.Drawing2D.SmoothingMode]::AntiAlias
    $g.InterpolationMode = [System.Drawing.Drawing2D.InterpolationMode]::HighQualityBicubic
    $g.PixelOffsetMode = [System.Drawing.Drawing2D.PixelOffsetMode]::HighQuality
    $g.TextRenderingHint = [System.Drawing.Text.TextRenderingHint]::AntiAliasGridFit
    return @($bmp, $g)
}

function Add-Glow($g, [int]$width, [int]$height) {
    $path = New-Object System.Drawing.Drawing2D.GraphicsPath
    $path.AddEllipse([int]($width * 0.10), [int]($height * 0.10), [int]($width * 0.80), [int]($height * 0.58))
    $brush = New-Object System.Drawing.Drawing2D.PathGradientBrush($path)
    $brush.CenterColor = [System.Drawing.Color]::FromArgb(90, 124, 58, 237)
    $brush.SurroundColors = @([System.Drawing.Color]::FromArgb(0, 124, 58, 237))
    $brush.CenterPoint = New-Object System.Drawing.PointF(($width * 0.5), ($height * 0.32))
    $g.FillPath($brush, $path)
    $brush.Dispose()
    $path.Dispose()
}

function Add-Grid($g, [int]$width, [int]$height) {
    $dot = New-Object System.Drawing.SolidBrush([System.Drawing.Color]::FromArgb(14, 246, 241, 255))
    $step = 28
    for ($y = 0; $y -le $height; $y += $step) {
        for ($x = 0; $x -le $width; $x += $step) {
            $g.FillEllipse($dot, ($x - 1), ($y - 1), 2, 2)
        }
    }
    $dot.Dispose()
}

function Add-Rings($g, [int]$width, [int]$height) {
    $cx = $width / 2
    $cy = $height * 0.31
    $pen = New-Object System.Drawing.Pen([System.Drawing.Color]::FromArgb(34, 167, 139, 250), 1)
    $radius = $width * 0.36
    $g.DrawEllipse($pen, ($cx - $radius), ($cy - $radius), ($radius * 2), ($radius * 2))
    $pen.Color = [System.Drawing.Color]::FromArgb(22, 110, 231, 183)
    $radius = $width * 0.44
    $g.DrawArc($pen, ($cx - $radius), ($cy - $radius), ($radius * 2), ($radius * 2), 205, 95)
    $pen.Dispose()
}

function Draw-Logo($g, [string]$path, [int]$x, [int]$y, [int]$width, [float]$opacity = 1) {
    $image = [System.Drawing.Image]::FromFile($path)
    try {
        $height = [int]($width * ($image.Height / $image.Width))
        $matrix = New-Object System.Drawing.Imaging.ColorMatrix
        $matrix.Matrix33 = $opacity
        $attributes = New-Object System.Drawing.Imaging.ImageAttributes
        $attributes.SetColorMatrix($matrix, [System.Drawing.Imaging.ColorMatrixFlag]::Default, [System.Drawing.Imaging.ColorAdjustType]::Bitmap)
        $rect = New-Object System.Drawing.Rectangle($x, $y, $width, $height)
        $g.DrawImage($image, $rect, 0, 0, $image.Width, $image.Height, [System.Drawing.GraphicsUnit]::Pixel, $attributes)
        $attributes.Dispose()
    }
    finally { $image.Dispose() }
}

function Draw-Wordmark($g, [int]$width, [float]$top) {
    $font = New-Object System.Drawing.Font($strong, 46, [System.Drawing.FontStyle]::Regular, [System.Drawing.GraphicsUnit]::Pixel)
    $brush = New-Object System.Drawing.SolidBrush([System.Drawing.Color]::FromArgb(246, 241, 255))
    $format = New-Object System.Drawing.StringFormat
    $format.Alignment = [System.Drawing.StringAlignment]::Center
    $format.LineAlignment = [System.Drawing.StringAlignment]::Center
    $rect = New-Object System.Drawing.RectangleF(0, $top, $width, 64)
    $g.DrawString("grape", $font, $brush, $rect, $format)
    $format.Dispose()
    $brush.Dispose()
    $font.Dispose()
}

function Draw-PlatformLabel($g, [int]$width, [int]$height) {
    $font = New-Object System.Drawing.Font($ui, 12, [System.Drawing.FontStyle]::Regular, [System.Drawing.GraphicsUnit]::Pixel)
    $brush = New-Object System.Drawing.SolidBrush([System.Drawing.Color]::FromArgb(118, 161, 161, 168))
    $format = New-Object System.Drawing.StringFormat
    $format.Alignment = [System.Drawing.StringAlignment]::Center
    $rect = New-Object System.Drawing.RectangleF(0, ($height - 58), $width, 24)
    $g.DrawString("para Windows", $font, $brush, $rect, $format)
    $format.Dispose()
    $brush.Dispose()
    $font.Dispose()
}

function Get-RoundedPath([single]$x, [single]$y, [single]$w, [single]$h, [single]$radius) {
    $path = New-Object System.Drawing.Drawing2D.GraphicsPath
    $diameter = $radius * 2
    $path.AddArc($x, $y, $diameter, $diameter, 180, 90)
    $path.AddArc(($x + $w - $diameter), $y, $diameter, $diameter, 270, 90)
    $path.AddArc(($x + $w - $diameter), ($y + $h - $diameter), $diameter, $diameter, 0, 90)
    $path.AddArc($x, ($y + $h - $diameter), $diameter, $diameter, 90, 90)
    $path.CloseFigure()
    return $path
}

function Draw-Preview($g, [string]$path, [int]$x, [int]$y, [int]$w, [int]$h) {
    $image = [System.Drawing.Image]::FromFile($path)
    try {
        $radius = 18
        $shadowPath = Get-RoundedPath ($x - 2) ($y + 12) ($w + 4) ($h + 4) $radius
        $shadow = New-Object System.Drawing.SolidBrush([System.Drawing.Color]::FromArgb(82, 4, 2, 12))
        $g.FillPath($shadow, $shadowPath)
        $shadow.Dispose()
        $shadowPath.Dispose()

        $clip = Get-RoundedPath $x $y $w $h $radius
        $g.SetClip($clip)
        $rect = New-Object System.Drawing.Rectangle($x, $y, $w, $h)
        $g.DrawImage($image, $rect, 0, 0, $image.Width, $image.Height, [System.Drawing.GraphicsUnit]::Pixel)
        $g.ResetClip()

        $pen = New-Object System.Drawing.Pen([System.Drawing.Color]::FromArgb(74, 206, 176, 255), 1.4)
        $g.DrawPath($pen, $clip)
        $pen.Dispose()
        $clip.Dispose()
    }
    finally {
        $image.Dispose()
    }
}

function Draw-Tagline($g, [int]$width, [float]$top, [string]$text, [single]$size, [System.Drawing.Color]$color) {
    $font = New-Object System.Drawing.Font($ui, $size, [System.Drawing.FontStyle]::Regular, [System.Drawing.GraphicsUnit]::Pixel)
    $brush = New-Object System.Drawing.SolidBrush($color)
    $format = New-Object System.Drawing.StringFormat
    $format.Alignment = [System.Drawing.StringAlignment]::Center
    $format.LineAlignment = [System.Drawing.StringAlignment]::Center
    $rect = New-Object System.Drawing.RectangleF(0, $top, $width, 34)
    $g.DrawString($text, $font, $brush, $rect, $format)
    $format.Dispose()
    $brush.Dispose()
    $font.Dispose()
}

function Draw-FeatureRow($g, [string]$icon, [string]$label, [float]$top, [System.Drawing.Color]$accent) {
    $cx = 67
    $cy = $top + 19
    $fill = New-Object System.Drawing.SolidBrush([System.Drawing.Color]::FromArgb(30, $accent.R, $accent.G, $accent.B))
    $g.FillEllipse($fill, ($cx - 19), ($cy - 19), 38, 38)
    $fill.Dispose()

    $pen = New-Object System.Drawing.Pen([System.Drawing.Color]::FromArgb(220, $accent.R, $accent.G, $accent.B), 2.0)
    $pen.StartCap = [System.Drawing.Drawing2D.LineCap]::Round
    $pen.EndCap = [System.Drawing.Drawing2D.LineCap]::Round
    $pen.LineJoin = [System.Drawing.Drawing2D.LineJoin]::Round

    if ($icon -eq 'video') {
        $g.DrawRectangle($pen, ($cx - 11), ($cy - 8), 15, 16)
        $lens = @(
            (New-Object System.Drawing.PointF(($cx + 4), ($cy - 3))),
            (New-Object System.Drawing.PointF(($cx + 11), ($cy - 8))),
            (New-Object System.Drawing.PointF(($cx + 11), ($cy + 8))),
            (New-Object System.Drawing.PointF(($cx + 4), ($cy + 3)))
        )
        $g.DrawPolygon($pen, $lens)
    }
    elseif ($icon -eq 'screen') {
        $g.DrawRectangle($pen, ($cx - 12), ($cy - 9), 24, 15)
        $g.DrawLine($pen, ($cx - 4), ($cy + 10), ($cx + 4), ($cy + 10))
        $g.DrawLine($pen, $cx, ($cy + 6), $cx, ($cy + 10))
    }
    else {
        $g.DrawRectangle($pen, ($cx - 8), ($cy - 2), 16, 12)
        $g.DrawArc($pen, ($cx - 5), ($cy - 10), 10, 14, 180, 180)
        $key = New-Object System.Drawing.SolidBrush($accent)
        $g.FillEllipse($key, ($cx - 1.5), ($cy + 3), 3, 3)
        $key.Dispose()
        $g.DrawLine($pen, $cx, ($cy + 5), $cx, ($cy + 7))
    }

    $pen.Dispose()

    $font = New-Object System.Drawing.Font($strong, 24, [System.Drawing.FontStyle]::Regular, [System.Drawing.GraphicsUnit]::Pixel)
    $brush = New-Object System.Drawing.SolidBrush([System.Drawing.Color]::FromArgb(246, 241, 255))
    $format = New-Object System.Drawing.StringFormat
    $format.Alignment = [System.Drawing.StringAlignment]::Near
    $format.LineAlignment = [System.Drawing.StringAlignment]::Center
    $format.FormatFlags = [System.Drawing.StringFormatFlags]::NoWrap
    $rect = New-Object System.Drawing.RectangleF(104, $top, 340, 38)
    $g.DrawString($label, $font, $brush, $rect, $format)
    $format.Dispose()
    $brush.Dispose()
    $font.Dispose()
}

function Draw-WizardFooter($g, [int]$width) {
    $line = New-Object System.Drawing.Pen([System.Drawing.Color]::FromArgb(34, 246, 241, 255), 1)
    $g.DrawLine($line, 48, 812, ($width - 48), 812)
    $line.Dispose()

    $font = New-Object System.Drawing.Font($ui, 16, [System.Drawing.FontStyle]::Regular, [System.Drawing.GraphicsUnit]::Pixel)
    $brush = New-Object System.Drawing.SolidBrush([System.Drawing.Color]::FromArgb(154, 161, 161, 168))
    $format = New-Object System.Drawing.StringFormat
    $format.Alignment = [System.Drawing.StringAlignment]::Center
    $format.LineAlignment = [System.Drawing.StringAlignment]::Center
    $rect = New-Object System.Drawing.RectangleF(0, 828, $width, 24)
    $platformLabel = "Windows 10/11 " + [char]0x00B7 + " x64"
    $g.DrawString($platformLabel, $font, $brush, $rect, $format)
    $format.Dispose()
    $brush.Dispose()
    $font.Dispose()
}

function New-Large([int]$width, [int]$height, [string]$fileName) {
    $pair = New-Canvas $width $height
    $bmp = $pair[0]
    $g = $pair[1]
    try {
        $rect = New-Object System.Drawing.Rectangle(0, 0, $width, $height)
        $bg = New-Object System.Drawing.Drawing2D.LinearGradientBrush($rect, [System.Drawing.Color]::FromArgb(9, 8, 13), [System.Drawing.Color]::FromArgb(20, 11, 34), 90)
        $g.FillRectangle($bg, $rect)
        $bg.Dispose()
        Add-Glow $g $width $height
        Add-Grid $g $width $height

        $logoWidth = 156
        $logoHeight = [int]($logoWidth * 499 / 512)
        $logoX = [int](($width - $logoWidth) / 2)
        Draw-Logo $g $logoPath $logoX 46 $logoWidth 1

        Draw-Wordmark $g $width 198
        $tagline = "Voz, v" + [char]0x00ED + "deo e tela para o seu grupo."
        Draw-Tagline $g $width 262 $tagline 22 ([System.Drawing.Color]::FromArgb(238, 236, 246, 241))
        Draw-Tagline $g $width 298 "Uma sala privada no seu computador." 16 ([System.Drawing.Color]::FromArgb(150, 161, 161, 168))

        $margin = 36
        $previewWidth = $width - ($margin * 2)
        $previewHeight = [int]($previewWidth * 800 / 1280)
        $previewTop = 344
        Draw-Preview $g $previewPath $margin $previewTop $previewWidth $previewHeight

        $featuresTop = $previewTop + $previewHeight + 30
        Draw-FeatureRow $g 'video' 'Chamadas em grupo' $featuresTop ([System.Drawing.Color]::FromArgb(207, 171, 255))
        Draw-FeatureRow $g 'screen' 'Tela e chat' ($featuresTop + 58) ([System.Drawing.Color]::FromArgb(127, 231, 224))
        Draw-FeatureRow $g 'lock' 'Dados no seu PC' ($featuresTop + 116) ([System.Drawing.Color]::FromArgb(156, 232, 180))

        Draw-WizardFooter $g $width

        $png = [System.IO.Path]::ChangeExtension($fileName, ".png")
        $bmp.Save($fileName, [System.Drawing.Imaging.ImageFormat]::Bmp)
        $bmp.Save($png, [System.Drawing.Imaging.ImageFormat]::Png)
    }
    finally {
        $g.Dispose()
        $bmp.Dispose()
    }
}

function New-Small([int]$size, [string]$fileName) {
    $pair = New-Canvas $size $size
    $bmp = $pair[0]
    $g = $pair[1]
    try {
        $rect = New-Object System.Drawing.Rectangle(0, 0, $size, $size)
        $bg = New-Object System.Drawing.Drawing2D.LinearGradientBrush($rect, [System.Drawing.Color]::FromArgb(13, 10, 19), [System.Drawing.Color]::FromArgb(22, 16, 37), 90)
        $g.FillRectangle($bg, $rect)
        $bg.Dispose()

        $glow = New-Object System.Drawing.SolidBrush([System.Drawing.Color]::FromArgb(55, 124, 58, 237))
        $g.FillEllipse($glow, [int]($size * 0.12), [int]($size * 0.10), [int]($size * 0.76), [int]($size * 0.76))
        $glow.Dispose()

        $logoWidth = [int]($size * 0.64)
        $logoHeight = [int]($logoWidth * 499 / 512)
        $logoX = [int](($size - $logoWidth) / 2)
        $logoY = [int](($size - $logoHeight) / 2)
        Draw-Logo $g $logoPath $logoX $logoY $logoWidth 1

        $pen = New-Object System.Drawing.Pen([System.Drawing.Color]::FromArgb(55, 246, 241, 255), 1)
        $g.DrawRectangle($pen, 0, 0, ($size - 1), ($size - 1))
        $pen.Dispose()

        $png = [System.IO.Path]::ChangeExtension($fileName, ".png")
        $bmp.Save($fileName, [System.Drawing.Imaging.ImageFormat]::Bmp)
        $bmp.Save($png, [System.Drawing.Imaging.ImageFormat]::Png)
    }
    finally {
        $g.Dispose()
        $bmp.Dispose()
    }
}

function Resize-Image([string]$source, [int]$width, [int]$height, [string]$target) {
    $input = [System.Drawing.Image]::FromFile($source)
    try {
        $bmp = New-Object System.Drawing.Bitmap($width, $height, [System.Drawing.Imaging.PixelFormat]::Format24bppRgb)
        $g = [System.Drawing.Graphics]::FromImage($bmp)
        try {
            $g.InterpolationMode = [System.Drawing.Drawing2D.InterpolationMode]::HighQualityBicubic
            $g.SmoothingMode = [System.Drawing.Drawing2D.SmoothingMode]::HighQuality
            $g.PixelOffsetMode = [System.Drawing.Drawing2D.PixelOffsetMode]::HighQuality
            $g.DrawImage($input, 0, 0, $width, $height)
            $bmp.Save($target, [System.Drawing.Imaging.ImageFormat]::Bmp)
        }
        finally {
            $g.Dispose()
            $bmp.Dispose()
        }
    }
    finally { $input.Dispose() }
}

$large2x = Join-Path $OutputDir "wizard-large@2x.bmp"
$large = Join-Path $OutputDir "wizard-large.bmp"
$small2x = Join-Path $OutputDir "wizard-small@2x.bmp"
$small = Join-Path $OutputDir "wizard-small.bmp"

New-Large 480 918 $large2x
Resize-Image $large2x 240 459 $large
New-Small 294 $small2x
Resize-Image $small2x 147 147 $small

$iconSource = Join-Path $root "build\grape.ico"
$iconTarget = Join-Path $OutputDir "grape.ico"
if (Test-Path -LiteralPath $iconSource) { Copy-Item -LiteralPath $iconSource -Destination $iconTarget -Force }

$fonts.Dispose()
Write-Host ("Assets gerados em: " + $OutputDir)
Get-ChildItem -LiteralPath $OutputDir -File | Select-Object Name,Length | Format-Table -AutoSize