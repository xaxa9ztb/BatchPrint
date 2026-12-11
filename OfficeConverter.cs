using System.Diagnostics;
using System.Runtime.InteropServices;

namespace BatchPrint;

/// <summary>
/// Chuyển Word/Excel/PowerPoint sang PDF để in với đầy đủ thiết lập.
/// Ưu tiên Microsoft Office (nếu đã cài), nếu không có thì dùng LibreOffice
/// (bản cài hoặc bản portable đặt cạnh file .exe).
/// </summary>
public sealed class OfficeConverter : IDisposable
{
    private dynamic _word, _excel, _ppt;
    private readonly Dictionary<string, string> _cache = new(StringComparer.OrdinalIgnoreCase);
    public static readonly string TempDir = Path.Combine(Path.GetTempPath(), "BatchPrint");

    public string ToPdf(string path, FileKind kind)
    {
        var info = new FileInfo(path);
        string key = path + "|" + info.LastWriteTimeUtc.Ticks;
        if (_cache.TryGetValue(key, out var cached) && File.Exists(cached)) return cached;

        Directory.CreateDirectory(TempDir);
        string outPdf = Path.Combine(TempDir, Guid.NewGuid().ToString("N") + ".pdf");
        Exception msErr = null;
        try
        {
            if (ConvertWithMsOffice(path, kind, outPdf) && File.Exists(outPdf))
            {
                _cache[key] = outPdf;
                return outPdf;
            }
        }
        catch (Exception ex) { msErr = ex; }

        var soffice = FindLibreOffice();
        if (soffice != null)
        {
            var pdf = ConvertWithLibreOffice(soffice, path);
            _cache[key] = pdf;
            return pdf;
        }

        if (msErr != null)
            throw new InvalidOperationException("Lỗi khi mở bằng Microsoft Office: " + msErr.Message, msErr);
        throw new InvalidOperationException(
            "Cần Microsoft Office hoặc LibreOffice để in file " + FileKinds.Describe(path) + ".");
    }

    private bool ConvertWithMsOffice(string path, FileKind kind, string outPdf)
    {
        switch (kind)
        {
            case FileKind.Word:
            {
                _word ??= Create("Word.Application");
                if (_word == null) return false;
                _word.Visible = false;
                _word.DisplayAlerts = 0;
                dynamic doc = _word.Documents.Open(path, false, true, false);
                try { doc.ExportAsFixedFormat(outPdf, 17); } // wdExportFormatPDF
                finally { doc.Close(false); Release(doc); }
                return true;
            }
            case FileKind.Excel:
            {
                _excel ??= Create("Excel.Application");
                if (_excel == null) return false;
                _excel.Visible = false;
                _excel.DisplayAlerts = false;
                dynamic wb = _excel.Workbooks.Open(path, 0, true);
                try { wb.ExportAsFixedFormat(0, outPdf); } // xlTypePDF, in toàn bộ sổ tính
                finally { wb.Close(false); Release(wb); }
                return true;
            }
            case FileKind.PowerPoint:
            {
                _ppt ??= Create("PowerPoint.Application");
                if (_ppt == null) return false;
                dynamic pres = _ppt.Presentations.Open(path, -1, 0, 0); // ReadOnly, không cửa sổ
                try { pres.SaveAs(outPdf, 32); } // ppSaveAsPDF
                finally { pres.Close(); Release(pres); }
                return true;
            }
        }
        return false;
    }

    private static dynamic Create(string progId)
    {
        var t = Type.GetTypeFromProgID(progId);
        return t == null ? null : Activator.CreateInstance(t);
    }

    private static void Release(object o)
    {
        try { if (o != null && Marshal.IsComObject(o)) Marshal.FinalReleaseComObject(o); } catch { }
    }

    public static string FindLibreOffice()
    {
        var exeDir = AppContext.BaseDirectory;
        var candidates = new List<string>
        {
            Path.Combine(exeDir, "LibreOfficePortable", "App", "libreoffice", "program", "soffice.exe"),
            Path.Combine(exeDir, "LibreOffice", "program", "soffice.exe"),
        };
        foreach (var pf in new[]
                 {
                     Environment.GetFolderPath(Environment.SpecialFolder.ProgramFiles),
                     Environment.GetFolderPath(Environment.SpecialFolder.ProgramFilesX86)
                 })
        {
            if (!string.IsNullOrEmpty(pf))
                candidates.Add(Path.Combine(pf, "LibreOffice", "program", "soffice.exe"));
        }
        return candidates.FirstOrDefault(File.Exists);
    }

    private static string ConvertWithLibreOffice(string soffice, string path)
    {
        string outDir = Path.Combine(TempDir, Guid.NewGuid().ToString("N"));
        Directory.CreateDirectory(outDir);
        string profile = new Uri(Path.Combine(TempDir, "lo-profile")).AbsoluteUri;
        var psi = new ProcessStartInfo(soffice)
        {
            UseShellExecute = false,
            CreateNoWindow = true,
            WindowStyle = ProcessWindowStyle.Hidden,
        };
        psi.ArgumentList.Add("-env:UserInstallation=" + profile);
        psi.ArgumentList.Add("--headless");
        psi.ArgumentList.Add("--norestore");
        psi.ArgumentList.Add("--convert-to");
        psi.ArgumentList.Add("pdf");
        psi.ArgumentList.Add("--outdir");
        psi.ArgumentList.Add(outDir);
        psi.ArgumentList.Add(path);
        using var p = Process.Start(psi);
        if (!p.WaitForExit(180_000))
        {
            try { p.Kill(true); } catch { }
            throw new TimeoutException("LibreOffice chuyển đổi quá lâu.");
        }
        var pdf = Directory.GetFiles(outDir, "*.pdf").FirstOrDefault();
        if (pdf == null) throw new InvalidOperationException("LibreOffice không chuyển được file sang PDF.");
        return pdf;
    }

    public void Dispose()
    {
        try { if (_word != null) _word.Quit(false); } catch { }
        try { if (_excel != null) _excel.Quit(); } catch { }
        try { if (_ppt != null) _ppt.Quit(); } catch { }
        Release(_word); Release(_excel); Release(_ppt);
        _word = _excel = _ppt = null;
    }

    public static void CleanupTemp()
    {
        try { if (Directory.Exists(TempDir)) Directory.Delete(TempDir, true); } catch { }
    }
}
