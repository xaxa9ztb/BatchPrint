using System.ComponentModel;
using System.Runtime.CompilerServices;
using System.Text.Json.Serialization;

namespace BatchPrint;

public enum OrientationMode { Auto, Portrait, Landscape }
public enum DuplexMode { Default, Simplex, LongEdge, ShortEdge }
public enum ColorMode { Default, Color, Grayscale }
public enum ScaleMode { Fit, ShrinkOnly, Actual }
public enum PaperChoice { Default, A3, A4, A5, B4, B5, Letter, Legal }

public sealed class Choice
{
    public object Value { get; set; }
    public string Text { get; set; }
    public override string ToString() => Text;
}

public static class Choices
{
    public static readonly Choice[] Orientation =
    {
        new() { Value = OrientationMode.Auto, Text = "Tự động" },
        new() { Value = OrientationMode.Portrait, Text = "Dọc" },
        new() { Value = OrientationMode.Landscape, Text = "Ngang" },
    };
    public static readonly Choice[] Duplex =
    {
        new() { Value = DuplexMode.Default, Text = "Theo máy in" },
        new() { Value = DuplexMode.Simplex, Text = "Một mặt" },
        new() { Value = DuplexMode.LongEdge, Text = "2 mặt - lật cạnh dài" },
        new() { Value = DuplexMode.ShortEdge, Text = "2 mặt - lật cạnh ngắn" },
    };
    public static readonly Choice[] Color =
    {
        new() { Value = ColorMode.Default, Text = "Theo máy in" },
        new() { Value = ColorMode.Color, Text = "Màu" },
        new() { Value = ColorMode.Grayscale, Text = "Đen trắng" },
    };
    public static readonly Choice[] Scale =
    {
        new() { Value = ScaleMode.Fit, Text = "Vừa trang giấy" },
        new() { Value = ScaleMode.ShrinkOnly, Text = "Chỉ thu nhỏ nếu quá khổ" },
        new() { Value = ScaleMode.Actual, Text = "Kích thước thực" },
    };
    public static readonly Choice[] Paper =
    {
        new() { Value = PaperChoice.Default, Text = "Theo máy in" },
        new() { Value = PaperChoice.A3, Text = "A3" },
        new() { Value = PaperChoice.A4, Text = "A4" },
        new() { Value = PaperChoice.A5, Text = "A5" },
        new() { Value = PaperChoice.B4, Text = "B4" },
        new() { Value = PaperChoice.B5, Text = "B5" },
        new() { Value = PaperChoice.Letter, Text = "Letter" },
        new() { Value = PaperChoice.Legal, Text = "Legal" },
    };
}

public sealed class PrintJob : INotifyPropertyChanged
{
    private string _printer = "";
    private int _copies = 1;
    private PaperChoice _paper = PaperChoice.Default;
    private OrientationMode _orientation = OrientationMode.Auto;
    private DuplexMode _duplex = DuplexMode.Default;
    private ColorMode _color = ColorMode.Default;
    private ScaleMode _scale = ScaleMode.Fit;
    private string _pages = "";
    private string _status = "Chờ in";

    public string FilePath { get; set; } = "";

    [JsonIgnore] public string FileName => Path.GetFileName(FilePath);
    [JsonIgnore] public string Kind => FileKinds.Describe(FilePath);

    public string Printer { get => _printer; set => Set(ref _printer, value ?? ""); }
    public int Copies { get => _copies; set => Set(ref _copies, Math.Clamp(value, 1, 999)); }
    public PaperChoice Paper { get => _paper; set => Set(ref _paper, value); }
    public OrientationMode Orientation { get => _orientation; set => Set(ref _orientation, value); }
    public DuplexMode Duplex { get => _duplex; set => Set(ref _duplex, value); }
    public ColorMode Color { get => _color; set => Set(ref _color, value); }
    public ScaleMode Scale { get => _scale; set => Set(ref _scale, value); }
    public string Pages { get => _pages; set => Set(ref _pages, value ?? ""); }

    /// <summary>Thiết lập riêng từ hộp thoại driver máy in (DEVMODE), nếu có.</summary>
    public byte[] DevMode { get; set; }
    public string DevModePrinter { get; set; }

    [JsonIgnore] public string Advanced => DevMode != null && DevModePrinter == Printer ? "Có" : "";
    [JsonIgnore] public string Status { get => _status; set => Set(ref _status, value); }

    public void CopySettingsFrom(PrintJob o)
    {
        Printer = o.Printer; Copies = o.Copies; Paper = o.Paper; Orientation = o.Orientation;
        Duplex = o.Duplex; Color = o.Color; Scale = o.Scale; Pages = o.Pages;
        DevMode = o.DevMode == null ? null : (byte[])o.DevMode.Clone();
        DevModePrinter = o.DevModePrinter;
        OnChanged(nameof(Advanced));
    }

    public event PropertyChangedEventHandler PropertyChanged;
    public void OnChanged([CallerMemberName] string name = null) =>
        PropertyChanged?.Invoke(this, new PropertyChangedEventArgs(name));

    private void Set<T>(ref T field, T value, [CallerMemberName] string name = null)
    {
        if (EqualityComparer<T>.Default.Equals(field, value)) return;
        field = value;
        OnChanged(name);
        if (name == nameof(Printer)) OnChanged(nameof(Advanced));
    }
}

public enum FileKind { Unknown, Pdf, Image, Text, Word, Excel, PowerPoint }

public static class FileKinds
{
    private static readonly Dictionary<string, FileKind> Map = new(StringComparer.OrdinalIgnoreCase)
    {
        [".pdf"] = FileKind.Pdf,
        [".jpg"] = FileKind.Image, [".jpeg"] = FileKind.Image, [".png"] = FileKind.Image,
        [".bmp"] = FileKind.Image, [".gif"] = FileKind.Image, [".tif"] = FileKind.Image,
        [".tiff"] = FileKind.Image,
        [".txt"] = FileKind.Text, [".log"] = FileKind.Text, [".csv"] = FileKind.Text,
        [".doc"] = FileKind.Word, [".docx"] = FileKind.Word, [".rtf"] = FileKind.Word,
        [".odt"] = FileKind.Word, [".docm"] = FileKind.Word,
        [".xls"] = FileKind.Excel, [".xlsx"] = FileKind.Excel, [".xlsm"] = FileKind.Excel,
        [".ods"] = FileKind.Excel, [".xlsb"] = FileKind.Excel,
        [".ppt"] = FileKind.PowerPoint, [".pptx"] = FileKind.PowerPoint, [".odp"] = FileKind.PowerPoint,
    };

    public static FileKind Of(string path) =>
        Map.TryGetValue(Path.GetExtension(path) ?? "", out var k) ? k : FileKind.Unknown;

    public static bool Supported(string path) => Of(path) != FileKind.Unknown;

    public static string Describe(string path) => Of(path) switch
    {
        FileKind.Pdf => "PDF",
        FileKind.Image => "Ảnh",
        FileKind.Text => "Văn bản",
        FileKind.Word => "Word",
        FileKind.Excel => "Excel",
        FileKind.PowerPoint => "PowerPoint",
        _ => "?"
    };

    public const string DialogFilter =
        "Tất cả file hỗ trợ|*.pdf;*.jpg;*.jpeg;*.png;*.bmp;*.gif;*.tif;*.tiff;*.txt;*.log;*.csv;*.doc;*.docx;*.docm;*.rtf;*.odt;*.xls;*.xlsx;*.xlsm;*.xlsb;*.ods;*.ppt;*.pptx;*.odp" +
        "|PDF|*.pdf|Ảnh|*.jpg;*.jpeg;*.png;*.bmp;*.gif;*.tif;*.tiff|Word|*.doc;*.docx;*.docm;*.rtf;*.odt" +
        "|Excel|*.xls;*.xlsx;*.xlsm;*.xlsb;*.ods|PowerPoint|*.ppt;*.pptx;*.odp|Văn bản|*.txt;*.log;*.csv|Tất cả|*.*";
}

public static class PageRange
{
    /// <summary>Phân tích "1-3,5,8-" thành danh sách trang (bắt đầu từ 0). Rỗng = tất cả.</summary>
    public static List<int> Parse(string text, int pageCount)
    {
        var result = new List<int>();
        if (string.IsNullOrWhiteSpace(text))
        {
            for (int i = 0; i < pageCount; i++) result.Add(i);
            return result;
        }
        foreach (var raw in text.Split(new[] { ',', ';', ' ' }, StringSplitOptions.RemoveEmptyEntries))
        {
            var part = raw.Trim();
            int dash = part.IndexOf('-');
            int a, b;
            if (dash < 0)
            {
                if (!int.TryParse(part, out a)) throw new FormatException($"Trang không hợp lệ: \"{part}\"");
                b = a;
            }
            else
            {
                var left = part[..dash].Trim();
                var right = part[(dash + 1)..].Trim();
                a = left.Length == 0 ? 1 : int.Parse(left);
                b = right.Length == 0 ? pageCount : int.Parse(right);
            }
            if (a > b) (a, b) = (b, a);
            for (int p = Math.Max(1, a); p <= Math.Min(pageCount, b); p++) result.Add(p - 1);
        }
        return result;
    }

    public static bool IsValid(string text)
    {
        try { Parse(text, 100000); return true; } catch { return false; }
    }
}
