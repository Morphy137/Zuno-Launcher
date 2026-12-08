# Captures a screen rectangle (physical px) to a PNG, optionally magnified (nearest neighbour).
param([string]$Out, [int]$X = 0, [int]$Y = 0, [int]$W = 1920, [int]$H = 1080, [int]$Zoom = 1)
Add-Type -AssemblyName System.Drawing
Add-Type -TypeDefinition 'using System.Runtime.InteropServices; public static class Dpi { [DllImport("user32.dll")] public static extern bool SetProcessDpiAwarenessContext(System.IntPtr c); }'
[Dpi]::SetProcessDpiAwarenessContext([IntPtr]::new(-4)) | Out-Null
$bmp = [System.Drawing.Bitmap]::new($W, $H)
$g = [System.Drawing.Graphics]::FromImage($bmp)
$g.CopyFromScreen($X, $Y, 0, 0, $bmp.Size)
if ($Zoom -gt 1) {
    $big = [System.Drawing.Bitmap]::new($W * $Zoom, $H * $Zoom)
    $gb = [System.Drawing.Graphics]::FromImage($big)
    $gb.InterpolationMode = [System.Drawing.Drawing2D.InterpolationMode]::NearestNeighbor
    $gb.PixelOffsetMode = [System.Drawing.Drawing2D.PixelOffsetMode]::Half
    $gb.DrawImage($bmp, 0, 0, $W * $Zoom, $H * $Zoom)
    $bmp = $big
}
$bmp.Save($Out, [System.Drawing.Imaging.ImageFormat]::Png)
