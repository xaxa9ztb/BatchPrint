# Chạy BatchPrint trên máy Windows của GitHub và chụp ảnh cửa sổ chính + cửa sổ xem trước
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing, System.Windows.Forms
Add-Type @"
using System; using System.Runtime.InteropServices;
public static class W {
  [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr h, IntPtr dc, uint f);
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
  [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern IntPtr FindWindowW(string c, string t);
  public delegate bool EnumProc(IntPtr h, IntPtr l);
  [DllImport("user32.dll")] public static extern bool EnumWindows(EnumProc f, IntPtr l);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern int GetWindowTextW(IntPtr h, System.Text.StringBuilder s, int n);
  [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
  public struct RECT { public int L, T, R, B; }
}
"@
[W]::SetProcessDPIAware() | Out-Null

function Shot($h, $file) {
  $r = New-Object W+RECT
  [W]::GetWindowRect($h, [ref]$r) | Out-Null
  $w = $r.R - $r.L; $hh = $r.B - $r.T
  $img = New-Object System.Drawing.Bitmap $w, $hh
  $gr = [System.Drawing.Graphics]::FromImage($img)
  $dc = $gr.GetHdc(); [W]::PrintWindow($h, $dc, 2) | Out-Null; $gr.ReleaseHdc($dc); $gr.Dispose()
  $img.Save($file)
  Write-Host "$file : $w x $hh"
}

function Find-Window($prefix) {
  $script:found = [IntPtr]::Zero
  [W]::EnumWindows({ param($h, $l)
    $sb = New-Object System.Text.StringBuilder 256
    [W]::GetWindowTextW($h, $sb, 256) | Out-Null
    if ([W]::IsWindowVisible($h) -and $sb.ToString().StartsWith($prefix)) { $script:found = $h; return $false }
    return $true }, [IntPtr]::Zero) | Out-Null
  return $script:found
}

# PDF mẫu có nội dung (tính đúng bảng xref)
function New-Pdf($path, $title, $landscape) {
  $box = if ($landscape) { '0 0 842 595' } else { '0 0 595 842' }
  $content = "BT /F1 28 Tf 60 750 Td ($title) Tj ET`n0.2 0.4 0.8 rg 60 600 300 100 re f`n0.9 0.3 0.2 rg 380 600 150 100 re f`nBT /F1 14 Tf 0 0 0 rg 60 560 Td (BatchPrint - preview test page) Tj ET"
  if ($landscape) { $content = $content -replace '750 Td', '520 Td' -replace '600 300 100', '380 300 100' -replace '380 600 150', '380 380 150' -replace '560 Td', '340 Td' }
  $objs = @(
    "<< /Type /Catalog /Pages 2 0 R >>",
    "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
    "<< /Type /Page /Parent 2 0 R /MediaBox [$box] /Contents 4 0 R /Resources << /Font << /F1 5 0 R >> >> >>",
    "<< /Length $($content.Length) >>`nstream`n$content`nendstream",
    "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>"
  )
  $sb = New-Object System.Text.StringBuilder
  [void]$sb.Append("%PDF-1.4`n")
  $offs = @()
  for ($i = 0; $i -lt $objs.Count; $i++) { $offs += $sb.Length; [void]$sb.Append("$($i+1) 0 obj`n$($objs[$i])`nendobj`n") }
  $x = $sb.Length
  [void]$sb.Append("xref`n0 $($objs.Count + 1)`n0000000000 65535 f `n")
  foreach ($o in $offs) { [void]$sb.Append(('{0:D10} 00000 n ' -f $o) + "`n") }
  [void]$sb.Append("trailer`n<< /Size $($objs.Count + 1) /Root 1 0 R >>`nstartxref`n$x`n%%EOF")
  [IO.File]::WriteAllText($path, $sb.ToString(), [Text.Encoding]::ASCII)
}

$demo = Join-Path $env:RUNNER_TEMP 'demo'
New-Item -ItemType Directory -Force $demo | Out-Null
New-Pdf (Join-Path $demo 'Hop dong.pdf') 'HOP DONG MUA BAN' $false
New-Pdf (Join-Path $demo 'Bao gia.pdf') 'BAO GIA THANG 12' $true
New-Pdf (Join-Path $demo 'Hoa don thang 12.pdf') 'HOA DON' $false
"Báo cáo tháng 12`r`nDòng thứ hai tiếng Việt có dấu." | Set-Content -Encoding UTF8 (Join-Path $demo 'Ghi chu.txt')
$bmp = New-Object System.Drawing.Bitmap 800, 600
$g = [System.Drawing.Graphics]::FromImage($bmp); $g.Clear([System.Drawing.Color]::SteelBlue); $g.Dispose()
$bmp.Save((Join-Path $demo 'Anh chup.png')); $bmp.Save((Join-Path $demo 'So do.jpg'), [System.Drawing.Imaging.ImageFormat]::Jpeg)

$order = 'Hop dong.pdf','Bao gia.pdf','Hoa don thang 12.pdf','Ghi chu.txt','Anh chup.png','So do.jpg'
$args2 = @($order | ForEach-Object { "`"$(Join-Path $demo $_)`"" }) + '--preview' + '--no-update'
$p = Start-Process -FilePath 'dist\BatchPrint.exe' -ArgumentList $args2 -PassThru
Start-Sleep -Seconds 10
New-Item -ItemType Directory -Force screenshots | Out-Null
$main = Find-Window 'BatchPrint v'
if ($main -eq [IntPtr]::Zero) { throw "Không tìm thấy cửa sổ BatchPrint" }
Shot $main 'screenshots\batchprint.png'
$pv = Find-Window 'Xem tr'
if ($pv -ne [IntPtr]::Zero) { Shot $pv 'screenshots\preview.png' } else { Write-Host 'Không thấy cửa sổ xem trước' }
$b = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
$full = New-Object System.Drawing.Bitmap $b.Width, $b.Height
$g2 = [System.Drawing.Graphics]::FromImage($full); $g2.CopyFromScreen($b.Location, [System.Drawing.Point]::Empty, $b.Size); $g2.Dispose()
$full.Save('screenshots\screen.png')
Stop-Process -Id $p.Id -Force

# Thử in thật: tạo máy in "PDF ra file" rồi in tất cả bằng dòng lệnh
$out = Join-Path $env:RUNNER_TEMP 'printed.pdf'
try {
  Add-PrinterPort -Name $out
  Add-Printer -Name 'BatchPrintTest' -DriverName 'Microsoft Print To PDF' -PortName $out
  $files = @('Hop dong.pdf','Bao gia.pdf','Ghi chu.txt','Anh chup.png') | ForEach-Object { "`"$(Join-Path $demo $_)`"" }
  $p2 = Start-Process -FilePath 'dist\BatchPrint.exe' -ArgumentList (@($files) + '--printer=BatchPrintTest' + '--print' + '--no-update') -PassThru
  $p2.WaitForExit(120000) | Out-Null
  Start-Sleep -Seconds 5
  if (Test-Path 'dist\BatchPrint.log') { Get-Content -Encoding UTF8 'dist\BatchPrint.log' | Write-Host; Copy-Item 'dist\BatchPrint.log' screenshots\print-log.txt }
  if (Test-Path $out) { Write-Host "Đã in ra: $((Get-Item $out).Length) byte"; Copy-Item $out screenshots\printed.pdf } else { Write-Host 'Không có file in ra' }
} catch { Write-Host "Lỗi thử in: $_" }

# Kiểm tra kênh PowerShell điều khiển Office (không cần Office)
$st = Join-Path $env:RUNNER_TEMP 'selftest.txt'
$p3 = Start-Process -FilePath 'dist\BatchPrint.exe' -ArgumentList ('--selftest-office="' + $st + '"') -PassThru
$p3.WaitForExit(60000) | Out-Null
if (Test-Path "$st.result") { $r = Get-Content "$st.result"; Write-Host "Selftest office: $r"; Copy-Item "$st.result" screenshots\selftest-office.txt } else { Write-Host 'Selftest office: no result' }

# In thử file XPS qua XPS Print API (đường in vector dùng cho Word/Excel/PowerPoint)
try {
  Add-Type -AssemblyName ReachFramework, PresentationFramework, PresentationCore, WindowsBase
  $xps = Join-Path $demo 'Tai lieu.xps'
  $doc = New-Object System.Windows.Xps.Packaging.XpsDocument($xps, [IO.FileAccess]::ReadWrite)
  $wr = [System.Windows.Xps.Packaging.XpsDocument]::CreateXpsDocumentWriter($doc)
  $fd = New-Object System.Windows.Documents.FixedDocument
  foreach ($t in 'XPS VECTOR PAGE 1', 'XPS VECTOR PAGE 2') {
    $pc = New-Object System.Windows.Documents.PageContent
    $fp = New-Object System.Windows.Documents.FixedPage; $fp.Width = 793.7; $fp.Height = 1122.5
    $tb = New-Object System.Windows.Controls.TextBlock; $tb.Text = $t; $tb.FontSize = 36
    [System.Windows.Documents.FixedPage]::SetLeft($tb, 60); [System.Windows.Documents.FixedPage]::SetTop($tb, 60)
    $fp.Children.Add($tb) | Out-Null
    ([System.Windows.Markup.IAddChild]$pc).AddChild($fp)
    $fd.Pages.Add($pc) | Out-Null
  }
  $wr.Write($fd); $doc.Close()
  Write-Host "XPS mau: $((Get-Item $xps).Length) byte"
  $out2 = Join-Path $env:RUNNER_TEMP 'printed-xps.pdf'
  Add-PrinterPort -Name $out2
  Add-Printer -Name 'BatchPrintXps' -DriverName 'Microsoft Print To PDF' -PortName $out2
  Remove-Item -ErrorAction SilentlyContinue 'dist\BatchPrint.log'
  $sw = [Diagnostics.Stopwatch]::StartNew()
  $p4 = Start-Process -FilePath 'dist\BatchPrint.exe' -ArgumentList @("`"$xps`"", '--printer=BatchPrintXps', '--print', '--no-update') -PassThru
  $p4.WaitForExit(120000) | Out-Null
  Write-Host "In XPS mat $($sw.ElapsedMilliseconds) ms"
  Start-Sleep -Seconds 5
  if (Test-Path 'dist\BatchPrint.log') { Get-Content -Encoding UTF8 'dist\BatchPrint.log' | Write-Host; Copy-Item 'dist\BatchPrint.log' screenshots\print-xps-log.txt }
  if (Test-Path $out2) { Write-Host "Da in XPS ra: $((Get-Item $out2).Length) byte"; Copy-Item $out2 screenshots\printed-xps.pdf } else { Write-Host 'Khong co file in XPS' }
} catch { Write-Host "Loi thu in XPS: $_" }

