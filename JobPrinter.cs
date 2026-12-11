using System.Drawing;
using System.Drawing.Printing;
using System.Runtime.InteropServices;

namespace BatchPrint;

/// <summary>Tạo PrintDocument cho từng file theo thiết lập riêng của file đó.</summary>
public static class JobPrinter
{
    public static PrinterSettings BuildSettings(PrintJob job, List<string> warnings)
    {
        var ps = new PrinterSettings { PrinterName = job.Printer };
        if (!ps.IsValid) throw new InvalidOperationException($"Không tìm thấy máy in \"{job.Printer}\".");

        if (job.DevMode != null && job.DevModePrinter == job.Printer)
            DevModeHelper.Apply(ps, job.DevMode);

        ps.Copies = (short)Math.Clamp(job.Copies, 1, Math.Max(1, (int)ps.MaximumCopies));
        if (job.Copies > ps.MaximumCopies && ps.MaximumCopies > 0)
            warnings.Add($"máy in chỉ hỗ trợ tối đa {ps.MaximumCopies} bản");
        ps.Collate = true;

        if (job.Duplex != DuplexMode.Default)
        {
            if (job.Duplex == DuplexMode.Simplex) { if (ps.CanDuplex) ps.Duplex = Duplex.Simplex; }
            else if (ps.CanDuplex)
                ps.Duplex = job.Duplex == DuplexMode.LongEdge ? Duplex.Vertical : Duplex.Horizontal;
            else warnings.Add("máy in không hỗ trợ in 2 mặt tự động");
        }

        var page = ps.DefaultPageSettings;
        if (job.Color != ColorMode.Default)
        {
            if (job.Color == ColorMode.Color && !ps.SupportsColor) warnings.Add("máy in không in màu");
            page.Color = job.Color == ColorMode.Color && ps.SupportsColor;
        }

        if (job.Paper != PaperChoice.Default)
        {
            var size = FindPaper(ps, job.Paper);
            if (size != null) page.PaperSize = size;
            else warnings.Add($"máy in không có khổ {job.Paper}");
        }

        if (job.Orientation != OrientationMode.Auto)
            page.Landscape = job.Orientation == OrientationMode.Landscape;
        return ps;
    }

    private static PaperSize FindPaper(PrinterSettings ps, PaperChoice choice)
    {
        var kind = choice switch
        {
            PaperChoice.A3 => PaperKind.A3,
            PaperChoice.A4 => PaperKind.A4,
            PaperChoice.A5 => PaperKind.A5,
            PaperChoice.B4 => PaperKind.B4,
            PaperChoice.B5 => PaperKind.B5,
            PaperChoice.Letter => PaperKind.Letter,
            PaperChoice.Legal => PaperKind.Legal,
            _ => PaperKind.Custom
        };
        var sizes = ps.PaperSizes.Cast<PaperSize>().ToList();
        return sizes.FirstOrDefault(p => p.Kind == kind)
               ?? sizes.FirstOrDefault(p => p.PaperName.StartsWith(choice.ToString(), StringComparison.OrdinalIgnoreCase));
    }

    /// <summary>Mở file thành nguồn trang. Word/Excel/PowerPoint được chuyển sang PDF trước.</summary>
    public static IPageSource OpenSource(PrintJob job, PrinterSettings ps, OfficeConverter office)
    {
        var kind = FileKinds.Of(job.FilePath);
        if (!File.Exists(job.FilePath)) throw new FileNotFoundException("Không tìm thấy file.");
        switch (kind)
        {
            case FileKind.Pdf: return new PdfPageSource(job.FilePath);
            case FileKind.Image: return new ImagePageSource(job.FilePath);
            case FileKind.Text:
            {
                var page = (PageSettings)ps.DefaultPageSettings.Clone();
                if (job.Orientation == OrientationMode.Auto) page.Landscape = false;
                return new TextPageSource(job.FilePath, ps, page);
            }
            case FileKind.Word:
            case FileKind.Excel:
            case FileKind.PowerPoint:
                return new PdfPageSource(office.ToPdf(job.FilePath, kind));
            default:
                throw new NotSupportedException("Định dạng file chưa được hỗ trợ.");
        }
    }

    public static PrintDocument CreateDocument(PrintJob job, PrinterSettings ps, IPageSource src, Func<bool> cancelled)
    {
        var pages = PageRange.Parse(job.Pages, src.PageCount);
        if (pages.Count == 0) throw new InvalidOperationException("Khoảng trang không có trang nào để in.");

        var doc = new PrintDocument
        {
            PrinterSettings = ps,
            DefaultPageSettings = (PageSettings)ps.DefaultPageSettings.Clone(),
            DocumentName = job.FileName,
            OriginAtMargins = false,
        };
        bool gray = job.Color == ColorMode.Grayscale;
        int i = 0;

        doc.BeginPrint += (_, _) => i = 0;
        doc.QueryPageSettings += (_, e) =>
        {
            if (job.Orientation == OrientationMode.Auto && i < pages.Count)
            {
                var sz = src.PageSizeInches(pages[i]);
                e.PageSettings.Landscape = sz.Width > sz.Height;
            }
        };
        doc.PrintPage += (_, e) =>
        {
            if (cancelled())
            {
                e.Cancel = true;
                return;
            }
            var g = e.Graphics;
            g.PageUnit = GraphicsUnit.Display; // 1/100 inch
            // Vùng in được: gốc toạ độ tại lề cứng của máy in
            var clip = g.VisibleClipBounds;
            var area = new RectangleF(0, 0, clip.Width, clip.Height);
            if (area.Width <= 1 || area.Height <= 1)
            {
                var b = e.PageBounds;
                area = new RectangleF(0, 0, b.Width - 2 * e.PageSettings.HardMarginX, b.Height - 2 * e.PageSettings.HardMarginY);
            }
            src.Draw(g, pages[i], area, job.Scale, gray);
            i++;
            e.HasMorePages = i < pages.Count;
        };
        return doc;
    }
}

/// <summary>Mở hộp thoại thuộc tính của driver máy in và lưu lại DEVMODE.</summary>
public static class DevModeHelper
{
    [DllImport("winspool.drv", CharSet = CharSet.Unicode, SetLastError = true)]
    private static extern int DocumentProperties(IntPtr hWnd, IntPtr hPrinter, string pDeviceName,
        IntPtr pDevModeOutput, IntPtr pDevModeInput, int fMode);

    [DllImport("kernel32.dll")] private static extern IntPtr GlobalLock(IntPtr h);
    [DllImport("kernel32.dll")] private static extern bool GlobalUnlock(IntPtr h);
    [DllImport("kernel32.dll")] private static extern IntPtr GlobalFree(IntPtr h);
    [DllImport("kernel32.dll")] private static extern IntPtr GlobalAlloc(uint flags, UIntPtr bytes);
    [DllImport("kernel32.dll")] private static extern UIntPtr GlobalSize(IntPtr h);

    private const int DM_OUT_BUFFER = 2, DM_IN_PROMPT = 4, DM_IN_BUFFER = 8;
    private const int IDOK = 1;

    /// <summary>Trả về DEVMODE mới nếu người dùng bấm OK, ngược lại null.</summary>
    public static byte[] ShowDialog(IWin32Window owner, string printer, byte[] current)
    {
        var ps = new PrinterSettings { PrinterName = printer };
        if (!ps.IsValid) return null;
        if (current != null) Apply(ps, current);

        IntPtr hIn = ps.GetHdevmode(ps.DefaultPageSettings);
        try
        {
            int needed = DocumentProperties(owner.Handle, IntPtr.Zero, printer, IntPtr.Zero, IntPtr.Zero, 0);
            if (needed <= 0) return null;
            IntPtr pIn = GlobalLock(hIn);
            IntPtr pOut = Marshal.AllocHGlobal(needed);
            try
            {
                int r = DocumentProperties(owner.Handle, IntPtr.Zero, printer, pOut, pIn,
                    DM_IN_BUFFER | DM_IN_PROMPT | DM_OUT_BUFFER);
                if (r != IDOK) return null;
                var bytes = new byte[needed];
                Marshal.Copy(pOut, bytes, 0, needed);
                return bytes;
            }
            finally
            {
                Marshal.FreeHGlobal(pOut);
                GlobalUnlock(hIn);
            }
        }
        finally { GlobalFree(hIn); }
    }

    public static void Apply(PrinterSettings ps, byte[] devMode)
    {
        IntPtr h = GlobalAlloc(0x0042 /*GHND*/, (UIntPtr)devMode.Length);
        try
        {
            IntPtr p = GlobalLock(h);
            Marshal.Copy(devMode, 0, p, devMode.Length);
            GlobalUnlock(h);
            ps.SetHdevmode(h);
            ps.DefaultPageSettings.SetHdevmode(h);
        }
        catch { /* DEVMODE không hợp lệ với driver hiện tại: bỏ qua */ }
        finally { GlobalFree(h); }
    }

    /// <summary>Đọc lại các thiết lập cơ bản từ DEVMODE để hiện trong bảng.</summary>
    public static void ReadBack(PrintJob job)
    {
        var ps = new PrinterSettings { PrinterName = job.Printer };
        if (!ps.IsValid || job.DevMode == null) return;
        Apply(ps, job.DevMode);
        var page = ps.DefaultPageSettings;
        job.Copies = ps.Copies;
        job.Duplex = ps.Duplex switch
        {
            Duplex.Simplex => DuplexMode.Simplex,
            Duplex.Vertical => DuplexMode.LongEdge,
            Duplex.Horizontal => DuplexMode.ShortEdge,
            _ => DuplexMode.Default
        };
        if (ps.SupportsColor) job.Color = page.Color ? ColorMode.Color : ColorMode.Grayscale;
        job.Orientation = page.Landscape ? OrientationMode.Landscape : OrientationMode.Portrait;
        job.Paper = page.PaperSize.Kind switch
        {
            PaperKind.A3 => PaperChoice.A3,
            PaperKind.A4 => PaperChoice.A4,
            PaperKind.A5 => PaperChoice.A5,
            PaperKind.B4 => PaperChoice.B4,
            PaperKind.B5 => PaperChoice.B5,
            PaperKind.Letter => PaperChoice.Letter,
            PaperKind.Legal => PaperChoice.Legal,
            _ => PaperChoice.Default
        };
    }
}
