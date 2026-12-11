# Chạy BatchPrint trên máy Windows của GitHub và chụp ảnh cửa sổ
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing
Add-Type @"
using System; using System.Runtime.InteropServices;
public static class W {
  [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr h, IntPtr dc, uint f);
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
  [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
  public struct RECT { public int L, T, R, B; }
}
"@
[W]::SetProcessDPIAware() | Out-Null

$demo = Join-Path $env:RUNNER_TEMP 'demo'
New-Item -ItemType Directory -Force $demo | Out-Null
# File mẫu
"Báo cáo tháng 12`r`nDòng thứ hai tiếng Việt có dấu." | Set-Content -Encoding UTF8 (Join-Path $demo 'Ghi chu.txt')
$bmp = New-Object System.Drawing.Bitmap 800, 600
$g = [System.Drawing.Graphics]::FromImage($bmp); $g.Clear([System.Drawing.Color]::SteelBlue); $g.Dispose()
$bmp.Save((Join-Path $demo 'Anh chup.png')); $bmp.Save((Join-Path $demo 'So do.jpg'), [System.Drawing.Imaging.ImageFormat]::Jpeg)
# PDF tối giản 1 trang
$pdf = "%PDF-1.4`n1 0 obj<</Type/Catalog/Pages 2 0 R>>endobj`n2 0 obj<</Type/Pages/Kids[3 0 R]/Count 1>>endobj`n3 0 obj<</Type/Page/Parent 2 0 R/MediaBox[0 0 595 842]>>endobj`ntrailer<</Root 1 0 R>>`n%%EOF"
foreach ($n in 'Hop dong.pdf','Hoa don thang 12.pdf','Bao gia.pdf') { Set-Content -Encoding Ascii (Join-Path $demo $n) $pdf }
Copy-Item (Join-Path $demo 'Ghi chu.txt') (Join-Path $demo 'Danh sach.docx')

$files = Get-ChildItem $demo | ForEach-Object { $_.FullName }
$p = Start-Process -FilePath 'dist\BatchPrint.exe' -ArgumentList ($files | ForEach-Object { "`"$_`"" }) -PassThru
Start-Sleep -Seconds 6
$p.Refresh()
$h = $p.MainWindowHandle
if ($h -eq [IntPtr]::Zero) { throw "Không tìm thấy cửa sổ BatchPrint" }
[W]::SetForegroundWindow($h) | Out-Null
Start-Sleep -Seconds 1
$r = New-Object W+RECT
[W]::GetWindowRect($h, [ref]$r) | Out-Null
$w = $r.R - $r.L; $hh = $r.B - $r.T
$img = New-Object System.Drawing.Bitmap $w, $hh
$gr = [System.Drawing.Graphics]::FromImage($img)
$dc = $gr.GetHdc(); [W]::PrintWindow($h, $dc, 2) | Out-Null; $gr.ReleaseHdc($dc); $gr.Dispose()
New-Item -ItemType Directory -Force screenshots | Out-Null
$img.Save('screenshots\batchprint.png')
# Ảnh toàn màn hình để đối chiếu
$scr = [System.Windows.Forms.Screen]
Add-Type -AssemblyName System.Windows.Forms
$b = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
$full = New-Object System.Drawing.Bitmap $b.Width, $b.Height
$g2 = [System.Drawing.Graphics]::FromImage($full); $g2.CopyFromScreen($b.Location, [System.Drawing.Point]::Empty, $b.Size); $g2.Dispose()
$full.Save('screenshots\screen.png')
Write-Host "Kích thước cửa sổ: $w x $hh; màn hình: $($b.Width) x $($b.Height)"
Stop-Process -Id $p.Id -Force
