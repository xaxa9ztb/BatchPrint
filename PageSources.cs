using System.Drawing;
using System.Drawing.Drawing2D;
using System.Drawing.Imaging;
using System.Drawing.Printing;
using System.Text;
using WinPdf = global::Windows.Data.Pdf;
using WinStreams = global::Windows.Storage.Streams;

namespace BatchPrint;

/// <summary>Nguồn trang để in: PDF, ảnh hoặc văn bản.</summary>
public interface IPageSource : IDisposable
{
    int PageCount { get; }
    /// <summary>Kích thước trang gốc tính bằng inch (dùng để chọn hướng tự động và in kích thước thực).</summary>
    SizeF PageSizeInches(int index);
    /// <summary>Vẽ trang vào vùng in (đơn vị 1/100 inch).</summary>
    void Draw(Graphics g, int index, RectangleF area, ScaleMode scale, bool grayscale);
}

internal static class Placement
{
    public static RectangleF Compute(SizeF contentInches, RectangleF area, ScaleMode mode)
    {
        float w = contentInches.Width * 100f, h = contentInches.Height * 100f;
        if (w <= 0 || h <= 0) return area;
        float fit = Math.Min(area.Width / w, area.Height / h);
        float s = mode switch
        {
            ScaleMode.Fit => fit,
            ScaleMode.ShrinkOnly => Math.Min(1f, fit),
            _ => 1f
        };
        w *= s; h *= s;
        return new RectangleF(area.X + (area.Width - w) / 2f, area.Y + (area.Height - h) / 2f, w, h);
    }

    public static ImageAttributes GrayAttributes()
    {
        var m = new ColorMatrix(new[]
        {
            new[] { 0.299f, 0.299f, 0.299f, 0, 0 },
            new[] { 0.587f, 0.587f, 0.587f, 0, 0 },
            new[] { 0.114f, 0.114f, 0.114f, 0, 0 },
            new float[] { 0, 0, 0, 1, 0 },
            new float[] { 0, 0, 0, 0, 1 },
        });
        var a = new ImageAttributes();
        a.SetColorMatrix(m);
        return a;
    }

    public static void DrawImage(Graphics g, Image img, RectangleF dest, bool grayscale)
    {
        g.InterpolationMode = InterpolationMode.HighQualityBicubic;
        g.PixelOffsetMode = PixelOffsetMode.HighQuality;
        var dst = new[] { dest.Location, new PointF(dest.Right, dest.Top), new PointF(dest.Left, dest.Bottom) };
        using var attr = grayscale ? GrayAttributes() : new ImageAttributes();
        attr.SetWrapMode(WrapMode.TileFlipXY); // tránh viền mờ
        g.DrawImage(img, dst, new RectangleF(0, 0, img.Width, img.Height), GraphicsUnit.Pixel, attr);
    }
}

/// <summary>PDF dựng bằng thư viện PDF có sẵn của Windows 10/11 (Windows.Data.Pdf).</summary>
public sealed class PdfPageSource : IPageSource
{
    private readonly FileStream _file;
    private readonly WinStreams.IRandomAccessStream _ras;
    private readonly WinPdf.PdfDocument _doc;
    public int RenderDpi { get; set; } = 300;

    public PdfPageSource(string path)
    {
        _file = new FileStream(path, FileMode.Open, FileAccess.Read, FileShare.ReadWrite);
        _ras = _file.AsRandomAccessStream();
        try
        {
            _doc = Run(() => WinPdf.PdfDocument.LoadFromStreamAsync(_ras).AsTask());
        }
        catch (Exception ex)
        {
            Dispose();
            if (ex.HResult == unchecked((int)0x8007052B))
                throw new InvalidOperationException("File PDF có mật khẩu, không mở được.");
            throw new InvalidOperationException("Không đọc được file PDF: " + ex.Message, ex);
        }
    }

    private static T Run<T>(Func<Task<T>> f) => Task.Run(f).GetAwaiter().GetResult();

    public int PageCount => (int)_doc.PageCount;

    public SizeF PageSizeInches(int index)
    {
        using var page = _doc.GetPage((uint)index);
        var s = page.Size; // DIP = 1/96 inch, đã tính góc xoay
        return new SizeF((float)s.Width / 96f, (float)s.Height / 96f);
    }

    public void Draw(Graphics g, int index, RectangleF area, ScaleMode scale, bool grayscale)
    {
        var inches = PageSizeInches(index);
        var dest = Placement.Compute(inches, area, scale);
        uint pw = (uint)Math.Max(1, Math.Round(dest.Width / 100f * RenderDpi));
        uint ph = (uint)Math.Max(1, Math.Round(dest.Height / 100f * RenderDpi));
        // Giới hạn kích thước ảnh dựng để tránh tràn bộ nhớ với khổ giấy rất lớn
        const uint maxSide = 7000;
        if (pw > maxSide || ph > maxSide)
        {
            double k = (double)maxSide / Math.Max(pw, ph);
            pw = (uint)(pw * k); ph = (uint)(ph * k);
        }
        using var bmp = RenderBitmap(index, pw, ph);
        Placement.DrawImage(g, bmp, dest, grayscale);
    }

    public Bitmap RenderBitmap(int index, uint width, uint height)
    {
        return Run(async () =>
        {
            using var page = _doc.GetPage((uint)index);
            using var mem = new WinStreams.InMemoryRandomAccessStream();
            var opt = new WinPdf.PdfPageRenderOptions
            {
                DestinationWidth = width,
                DestinationHeight = height,
                BackgroundColor = global::Windows.UI.Color.FromArgb(255, 255, 255, 255),
            };
            await page.RenderToStreamAsync(mem, opt);
            mem.Seek(0);
            using var s = mem.AsStreamForRead();
            var ms = new MemoryStream();
            await s.CopyToAsync(ms);
            ms.Position = 0;
            return new Bitmap(ms);
        });
    }

    public void Dispose()
    {
        try { _ras?.Dispose(); } catch { }
        try { _file?.Dispose(); } catch { }
    }
}

public sealed class ImagePageSource : IPageSource
{
    private readonly Image _img;
    private readonly FrameDimension _dim;
    private readonly int _frames;

    public ImagePageSource(string path)
    {
        // Đọc vào bộ nhớ để không khóa file
        var bytes = File.ReadAllBytes(path);
        _img = Image.FromStream(new MemoryStream(bytes));
        _dim = new FrameDimension(_img.FrameDimensionsList[0]);
        _frames = Path.GetExtension(path).StartsWith(".tif", StringComparison.OrdinalIgnoreCase)
            ? _img.GetFrameCount(_dim) : 1;
        ApplyExifRotation(_img);
    }

    private static void ApplyExifRotation(Image img)
    {
        const int orientationId = 0x0112;
        if (Array.IndexOf(img.PropertyIdList, orientationId) < 0) return;
        var v = img.GetPropertyItem(orientationId).Value[0];
        var r = v switch
        {
            3 => RotateFlipType.Rotate180FlipNone,
            6 => RotateFlipType.Rotate90FlipNone,
            8 => RotateFlipType.Rotate270FlipNone,
            _ => RotateFlipType.RotateNoneFlipNone
        };
        if (r != RotateFlipType.RotateNoneFlipNone) img.RotateFlip(r);
    }

    public int PageCount => _frames;

    public SizeF PageSizeInches(int index)
    {
        Select(index);
        float dx = _img.HorizontalResolution > 1 ? _img.HorizontalResolution : 96f;
        float dy = _img.VerticalResolution > 1 ? _img.VerticalResolution : 96f;
        return new SizeF(_img.Width / dx, _img.Height / dy);
    }

    private void Select(int index)
    {
        if (_frames > 1) _img.SelectActiveFrame(_dim, index);
    }

    public void Draw(Graphics g, int index, RectangleF area, ScaleMode scale, bool grayscale)
    {
        var inches = PageSizeInches(index);
        Select(index);
        Placement.DrawImage(g, _img, Placement.Compute(inches, area, scale), grayscale);
    }

    public void Dispose() => _img.Dispose();
}

public sealed class TextPageSource : IPageSource
{
    private readonly List<string> _pages = new();
    private readonly Font _font = new("Consolas", 10f);

    public TextPageSource(string path, PrinterSettings ps, PageSettings page)
    {
        string text = ReadText(path).Replace("\r\n", "\n").Replace('\t', ' ');
        text = text.Replace("\n", "\r\n");
        using var g = ps.CreateMeasurementGraphics(page);
        var area = Area(page);
        using var fmt = Format();
        int pos = 0;
        while (pos < text.Length)
        {
            g.MeasureString(text.Substring(pos), _font, area.Size, fmt, out int chars, out _);
            if (chars <= 0) chars = 1;
            _pages.Add(text.Substring(pos, chars));
            pos += chars;
        }
        if (_pages.Count == 0) _pages.Add("");
    }

    private static StringFormat Format() => new(StringFormat.GenericTypographic)
    {
        Trimming = StringTrimming.Word,
        FormatFlags = StringFormatFlags.LineLimit
    };

    private const float Inset = 40f; // thêm 0,4 inch lề bên trong vùng in được

    private static RectangleF Area(PageSettings p)
    {
        var pa = p.PrintableArea;
        float w = p.Landscape ? pa.Height : pa.Width;
        float h = p.Landscape ? pa.Width : pa.Height;
        return new RectangleF(0, 0, w - 2 * Inset, h - 2 * Inset);
    }

    private static string ReadText(string path)
    {
        var bytes = File.ReadAllBytes(path);
        try
        {
            return new UTF8Encoding(false, true).GetString(bytes).TrimStart('﻿');
        }
        catch (DecoderFallbackException)
        {
            if (bytes.Length >= 2 && bytes[0] == 0xFF && bytes[1] == 0xFE) return Encoding.Unicode.GetString(bytes, 2, bytes.Length - 2);
            Encoding.RegisterProvider(CodePagesEncodingProvider.Instance);
            return Encoding.GetEncoding(1258).GetString(bytes); // tiếng Việt Windows-1258
        }
    }

    public int PageCount => _pages.Count;
    public SizeF PageSizeInches(int index) => new(8.27f, 11.69f);

    public void Draw(Graphics g, int index, RectangleF area, ScaleMode scale, bool grayscale)
    {
        using var fmt = Format();
        var r = RectangleF.Inflate(area, -Inset, -Inset);
        r.Height += 2; // tránh mất dòng cuối do làm tròn
        g.DrawString(_pages[index], _font, Brushes.Black, r, fmt);
    }

    public void Dispose() => _font.Dispose();
}
