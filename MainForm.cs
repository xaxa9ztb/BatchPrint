using System.ComponentModel;
using System.Drawing;
using System.Drawing.Printing;
using System.Text.Json;

namespace BatchPrint;

public sealed class MainForm : Form
{
    private readonly BindingList<PrintJob> _jobs = new();
    private readonly DataGridView _grid = new();
    private readonly List<string> _printers;
    private readonly string _defaultPrinter;

    // Bảng cài đặt bên phải
    private readonly ComboBox _cbPrinter = NewCombo();
    private readonly NumericUpDown _numCopies = new() { Minimum = 1, Maximum = 999, Value = 1, Width = 80 };
    private readonly ComboBox _cbPaper = NewCombo(Choices.Paper);
    private readonly ComboBox _cbOrientation = NewCombo(Choices.Orientation);
    private readonly ComboBox _cbDuplex = NewCombo(Choices.Duplex);
    private readonly ComboBox _cbColor = NewCombo(Choices.Color);
    private readonly ComboBox _cbScale = NewCombo(Choices.Scale);
    private readonly TextBox _txtPages = new() { PlaceholderText = "Để trống = in tất cả. VD: 1-3,5,8-" };
    private readonly Label _lblSelection = new() { AutoSize = true, ForeColor = SystemColors.GrayText };

    private readonly ProgressBar _progress = new() { Dock = DockStyle.Fill };
    private readonly Label _lblStatus = new() { AutoSize = true, Anchor = AnchorStyles.Left, Text = "Kéo thả file vào đây hoặc bấm \"Thêm file\"." };
    private readonly Button _btnPrintAll = new() { Text = "🖨  In tất cả", AutoSize = true, Font = new Font(SystemFonts.MessageBoxFont, FontStyle.Bold) };
    private readonly Button _btnPrintSel = new() { Text = "In file đã chọn", AutoSize = true };
    private readonly Button _btnStop = new() { Text = "Dừng", AutoSize = true, Enabled = false };
    private readonly Button _btnPreview = new() { Text = "Xem trước", AutoSize = true };

    private volatile bool _cancel;
    private bool _busy;
    private bool _loadingPanel;
    private OfficeConverter _previewOffice;

    public MainForm()
    {
        Text = "BatchPrint - in nhiều file cùng lúc";
        Font = new Font("Segoe UI", 9.5f);
        Size = new Size(1280, 720);
        MinimumSize = new Size(980, 520);
        StartPosition = FormStartPosition.CenterScreen;
        AllowDrop = true;
        try { Icon = Icon.ExtractAssociatedIcon(Application.ExecutablePath); } catch { }

        _printers = PrinterSettings.InstalledPrinters.Cast<string>().ToList();
        _defaultPrinter = new PrinterSettings().PrinterName;
        if (!_printers.Contains(_defaultPrinter) && _printers.Count > 0) _defaultPrinter = _printers[0];
        _cbPrinter.Items.AddRange(_printers.Cast<object>().ToArray());
        _cbPrinter.SelectedItem = _defaultPrinter;

        BuildLayout();
        WireEvents();
        UpdateButtons();

        if (_printers.Count == 0)
            Shown += (_, _) => MessageBox.Show(this, "Máy tính chưa cài máy in nào.", Text, MessageBoxButtons.OK, MessageBoxIcon.Warning);
    }

    private static ComboBox NewCombo(Choice[] items = null)
    {
        var cb = new ComboBox { DropDownStyle = ComboBoxStyle.DropDownList, Dock = DockStyle.Fill };
        if (items != null) { cb.Items.AddRange(items); cb.SelectedIndex = 0; }
        return cb;
    }

    // ---------------------------------------------------------------- Giao diện

    private void BuildLayout()
    {
        // Thanh công cụ
        var tools = new ToolStrip { GripStyle = ToolStripGripStyle.Hidden, Padding = new Padding(6, 4, 6, 4), ImageScalingSize = new Size(20, 20) };
        tools.Items.Add(Btn("➕ Thêm file", (_, _) => AddFilesDialog()));
        tools.Items.Add(Btn("📁 Thêm thư mục", (_, _) => AddFolderDialog()));
        tools.Items.Add(new ToolStripSeparator());
        tools.Items.Add(Btn("⬆ Lên", (_, _) => MoveSelected(-1)));
        tools.Items.Add(Btn("⬇ Xuống", (_, _) => MoveSelected(1)));
        tools.Items.Add(Btn("✖ Xóa khỏi danh sách", (_, _) => RemoveSelected()));
        tools.Items.Add(Btn("Xóa hết", (_, _) => { if (!_busy) _jobs.Clear(); UpdateButtons(); }));
        tools.Items.Add(new ToolStripSeparator());
        tools.Items.Add(Btn("💾 Lưu danh sách", (_, _) => SaveList()));
        tools.Items.Add(Btn("📂 Mở danh sách", (_, _) => LoadList()));
        tools.Items.Add(new ToolStripSeparator());
        tools.Items.Add(Btn("↻ Đặt lại trạng thái", (_, _) => { foreach (var j in _jobs) j.Status = "Chờ in"; }));
        var help = Btn("❔ Hướng dẫn", (_, _) => ShowHelp());
        help.Alignment = ToolStripItemAlignment.Right;
        tools.Items.Add(help);

        // Bảng danh sách file
        _grid.Dock = DockStyle.Fill;
        _grid.AutoGenerateColumns = false;
        _grid.AllowUserToAddRows = false;
        _grid.AllowUserToResizeRows = false;
        _grid.RowHeadersWidth = 46;
        _grid.SelectionMode = DataGridViewSelectionMode.FullRowSelect;
        _grid.EditMode = DataGridViewEditMode.EditOnKeystrokeOrF2;
        _grid.BackgroundColor = SystemColors.Window;
        _grid.BorderStyle = BorderStyle.None;
        _grid.ColumnHeadersHeightSizeMode = DataGridViewColumnHeadersHeightSizeMode.AutoSize;
        _grid.RowTemplate.Height = 28;
        _grid.AllowDrop = true;

        _grid.Columns.Add(new DataGridViewTextBoxColumn { HeaderText = "Tên file", DataPropertyName = nameof(PrintJob.FileName), ReadOnly = true, AutoSizeMode = DataGridViewAutoSizeColumnMode.Fill, MinimumWidth = 160 });
        _grid.Columns.Add(new DataGridViewTextBoxColumn { HeaderText = "Loại", DataPropertyName = nameof(PrintJob.Kind), ReadOnly = true, Width = 75 });
        var printerCol = new DataGridViewComboBoxColumn { HeaderText = "Máy in", DataPropertyName = nameof(PrintJob.Printer), Width = 190, FlatStyle = FlatStyle.Flat };
        printerCol.Items.AddRange(_printers.Cast<object>().ToArray());
        _grid.Columns.Add(printerCol);
        _grid.Columns.Add(new DataGridViewTextBoxColumn { HeaderText = "Số bản", DataPropertyName = nameof(PrintJob.Copies), Width = 60 });
        _grid.Columns.Add(EnumCol("Khổ giấy", nameof(PrintJob.Paper), Choices.Paper, 95));
        _grid.Columns.Add(EnumCol("Hướng", nameof(PrintJob.Orientation), Choices.Orientation, 80));
        _grid.Columns.Add(EnumCol("In 2 mặt", nameof(PrintJob.Duplex), Choices.Duplex, 150));
        _grid.Columns.Add(EnumCol("Màu", nameof(PrintJob.Color), Choices.Color, 100));
        _grid.Columns.Add(EnumCol("Co giãn", nameof(PrintJob.Scale), Choices.Scale, 150));
        _grid.Columns.Add(new DataGridViewTextBoxColumn { HeaderText = "Trang", DataPropertyName = nameof(PrintJob.Pages), Width = 80, ToolTipText = "Để trống = tất cả. VD: 1-3,5,8-" });
        _grid.Columns.Add(new DataGridViewTextBoxColumn { HeaderText = "Driver", DataPropertyName = nameof(PrintJob.Advanced), ReadOnly = true, Width = 50, ToolTipText = "Có thiết lập riêng từ hộp thoại thuộc tính máy in" });
        _grid.Columns.Add(new DataGridViewTextBoxColumn { HeaderText = "Trạng thái", DataPropertyName = nameof(PrintJob.Status), ReadOnly = true, Width = 170 });
        _grid.DataSource = _jobs;

        // Bảng cài đặt bên phải
        var side = new TableLayoutPanel { Dock = DockStyle.Fill, ColumnCount = 2, Padding = new Padding(8), AutoScroll = true };
        side.ColumnStyles.Add(new ColumnStyle(SizeType.AutoSize));
        side.ColumnStyles.Add(new ColumnStyle(SizeType.Percent, 100));
        var title = new Label { Text = "Cài đặt in cho file đã chọn", AutoSize = true, Font = new Font(Font, FontStyle.Bold), Margin = new Padding(0, 0, 0, 2) };
        side.Controls.Add(title, 0, 0); side.SetColumnSpan(title, 2);
        side.Controls.Add(_lblSelection, 0, 1); side.SetColumnSpan(_lblSelection, 2);
        int row = 2;
        void AddRow(string label, Control c)
        {
            side.Controls.Add(new Label { Text = label, AutoSize = true, Anchor = AnchorStyles.Left, Margin = new Padding(0, 8, 8, 0) }, 0, row);
            c.Margin = new Padding(0, 4, 0, 0);
            if (c is not NumericUpDown) c.Dock = DockStyle.Fill;
            side.Controls.Add(c, 1, row++);
        }
        AddRow("Máy in", _cbPrinter);
        AddRow("Số bản", _numCopies);
        AddRow("Khổ giấy", _cbPaper);
        AddRow("Hướng giấy", _cbOrientation);
        AddRow("In 2 mặt", _cbDuplex);
        AddRow("Màu", _cbColor);
        AddRow("Co giãn", _cbScale);
        AddRow("Trang in", _txtPages);

        var btnDriver = new Button { Text = "Thuộc tính máy in (khay giấy, chất lượng…)", Dock = DockStyle.Fill, Height = 32, Margin = new Padding(0, 14, 0, 0) };
        btnDriver.Click += (_, _) => ShowDriverDialog();
        side.Controls.Add(btnDriver, 0, row); side.SetColumnSpan(btnDriver, 2); row++;
        var btnClearDriver = new Button { Text = "Bỏ thiết lập driver riêng", Dock = DockStyle.Fill, Height = 30, Margin = new Padding(0, 4, 0, 0) };
        btnClearDriver.Click += (_, _) => { foreach (var j in SelectedJobs()) { j.DevMode = null; j.DevModePrinter = null; j.OnChanged(nameof(PrintJob.Advanced)); } };
        side.Controls.Add(btnClearDriver, 0, row); side.SetColumnSpan(btnClearDriver, 2); row++;

        var btnApplyAll = new Button { Text = "Áp dụng cài đặt này cho TẤT CẢ file", Dock = DockStyle.Fill, Height = 32, Margin = new Padding(0, 14, 0, 0) };
        btnApplyAll.Click += (_, _) => ApplyPanelTo(_jobs.ToList(), true);
        side.Controls.Add(btnApplyAll, 0, row); side.SetColumnSpan(btnApplyAll, 2); row++;

        var note = new Label
        {
            AutoSize = true, MaximumSize = new Size(300, 0), ForeColor = SystemColors.GrayText, Margin = new Padding(0, 12, 0, 0),
            Text = "Thay đổi ở đây áp dụng ngay cho các dòng đang chọn (giữ Ctrl hoặc Shift để chọn nhiều). " +
                   "Bạn cũng có thể sửa trực tiếp trong bảng."
        };
        side.Controls.Add(note, 0, row); side.SetColumnSpan(note, 2);

        var split = new SplitContainer { Dock = DockStyle.Fill, FixedPanel = FixedPanel.Panel2, SplitterWidth = 6 };
        split.Panel1.Controls.Add(_grid);
        split.Panel2.Controls.Add(side);
        Load += (_, _) =>
        {
            split.Panel2MinSize = 300;
            split.SplitterDistance = Math.Max(400, split.Width - 340);
        };

        // Thanh dưới cùng
        var bottom = new TableLayoutPanel { Dock = DockStyle.Bottom, Height = 52, ColumnCount = 6, Padding = new Padding(8, 8, 8, 8) };
        bottom.ColumnStyles.Add(new ColumnStyle(SizeType.Percent, 40));
        bottom.ColumnStyles.Add(new ColumnStyle(SizeType.Percent, 60));
        for (int k = 0; k < 4; k++) bottom.ColumnStyles.Add(new ColumnStyle(SizeType.AutoSize));
        bottom.Controls.Add(_progress, 0, 0);
        bottom.Controls.Add(_lblStatus, 1, 0);
        bottom.Controls.Add(_btnPreview, 2, 0);
        bottom.Controls.Add(_btnStop, 3, 0);
        bottom.Controls.Add(_btnPrintSel, 4, 0);
        bottom.Controls.Add(_btnPrintAll, 5, 0);

        Controls.Add(split);
        Controls.Add(bottom);
        Controls.Add(tools);
    }

    private static ToolStripButton Btn(string text, EventHandler click)
    {
        var b = new ToolStripButton(text) { DisplayStyle = ToolStripItemDisplayStyle.Text, Margin = new Padding(2, 1, 2, 1) };
        b.Click += click;
        return b;
    }

    private static DataGridViewComboBoxColumn EnumCol(string header, string prop, Choice[] items, int width)
    {
        var c = new DataGridViewComboBoxColumn
        {
            HeaderText = header, DataPropertyName = prop, Width = width, FlatStyle = FlatStyle.Flat,
            DataSource = items.ToList(), ValueMember = nameof(Choice.Value), DisplayMember = nameof(Choice.Text),
        };
        return c;
    }

    private void WireEvents()
    {
        DragEnter += OnDragEnter; DragDrop += OnDragDrop;
        _grid.DragEnter += OnDragEnter; _grid.DragDrop += OnDragDrop;

        _grid.SelectionChanged += (_, _) => LoadPanelFromSelection();
        _grid.DataError += (_, e) => { e.ThrowException = false; };
        _grid.CurrentCellDirtyStateChanged += (_, _) =>
        {
            if (_grid.IsCurrentCellDirty && _grid.CurrentCell is DataGridViewComboBoxCell)
                _grid.CommitEdit(DataGridViewDataErrorContexts.Commit);
        };
        _grid.CellValidating += (_, e) =>
        {
            var prop = _grid.Columns[e.ColumnIndex].DataPropertyName;
            if (prop == nameof(PrintJob.Pages) && !PageRange.IsValid(e.FormattedValue?.ToString()))
            {
                MessageBox.Show(this, "Khoảng trang không hợp lệ. Ví dụ đúng: 1-3,5,8-", Text, MessageBoxButtons.OK, MessageBoxIcon.Warning);
                e.Cancel = true;
            }
            if (prop == nameof(PrintJob.Copies) && (!int.TryParse(e.FormattedValue?.ToString(), out var n) || n < 1 || n > 999))
            {
                MessageBox.Show(this, "Số bản phải từ 1 đến 999.", Text, MessageBoxButtons.OK, MessageBoxIcon.Warning);
                e.Cancel = true;
            }
        };
        _grid.CellEndEdit += (_, _) => LoadPanelFromSelection();
        // Bấm 1 lần vào ô (không giữ Ctrl/Shift) để sửa ngay; combo tự mở
        _grid.CellClick += (_, e) =>
        {
            if (e.RowIndex < 0 || e.ColumnIndex < 0 || _busy || ModifierKeys != Keys.None) return;
            if (_grid.Columns[e.ColumnIndex].ReadOnly || _grid.SelectedRows.Count > 1) return;
            _grid.BeginEdit(true);
            if (_grid.EditingControl is ComboBox cb) cb.DroppedDown = true;
        };
        _grid.RowPostPaint += (_, e) =>
        {
            var s = (e.RowIndex + 1).ToString();
            var r = new Rectangle(e.RowBounds.Left, e.RowBounds.Top, _grid.RowHeadersWidth - 6, e.RowBounds.Height);
            TextRenderer.DrawText(e.Graphics, s, _grid.Font, r, SystemColors.GrayText, TextFormatFlags.Right | TextFormatFlags.VerticalCenter);
        };
        _grid.CellToolTipTextNeeded += (_, e) =>
        {
            if (e.RowIndex >= 0 && e.RowIndex < _jobs.Count && e.ColumnIndex == 0) e.ToolTipText = _jobs[e.RowIndex].FilePath;
        };
        _grid.CellFormatting += (_, e) =>
        {
            if (e.RowIndex < 0 || e.RowIndex >= _jobs.Count) return;
            if (_grid.Columns[e.ColumnIndex].DataPropertyName != nameof(PrintJob.Status)) return;
            var s = _jobs[e.RowIndex].Status ?? "";
            e.CellStyle.ForeColor = s.StartsWith("Lỗi") ? Color.Firebrick
                : s.StartsWith("Đã") ? (s.Contains('⚠') ? Color.DarkOrange : Color.ForestGreen)
                : s.StartsWith("Đang") ? Color.RoyalBlue : SystemColors.ControlText;
        };
        _grid.KeyDown += (_, e) => { if (e.KeyCode == Keys.Delete && !_grid.IsCurrentCellInEditMode) RemoveSelected(); };
        _jobs.ListChanged += (_, _) => UpdateButtons();

        // Thay đổi ở bảng bên phải -> áp dụng ngay cho các dòng đang chọn
        _cbPrinter.SelectedIndexChanged += (_, _) => ApplyPanelField(j => j.Printer = _cbPrinter.SelectedItem as string ?? j.Printer);
        _numCopies.ValueChanged += (_, _) => ApplyPanelField(j => j.Copies = (int)_numCopies.Value);
        _cbPaper.SelectedIndexChanged += (_, _) => ApplyPanelField(j => j.Paper = (PaperChoice)Val(_cbPaper));
        _cbOrientation.SelectedIndexChanged += (_, _) => ApplyPanelField(j => j.Orientation = (OrientationMode)Val(_cbOrientation));
        _cbDuplex.SelectedIndexChanged += (_, _) => ApplyPanelField(j => j.Duplex = (DuplexMode)Val(_cbDuplex));
        _cbColor.SelectedIndexChanged += (_, _) => ApplyPanelField(j => j.Color = (ColorMode)Val(_cbColor));
        _cbScale.SelectedIndexChanged += (_, _) => ApplyPanelField(j => j.Scale = (ScaleMode)Val(_cbScale));
        _txtPages.Leave += (_, _) => ApplyPagesFromPanel();
        _txtPages.KeyDown += (_, e) => { if (e.KeyCode == Keys.Enter) { ApplyPagesFromPanel(); e.SuppressKeyPress = true; } };

        _btnPrintAll.Click += (_, _) => StartPrinting(_jobs.ToList());
        _btnPrintSel.Click += (_, _) => StartPrinting(SelectedJobs());
        _btnStop.Click += (_, _) => { _cancel = true; _lblStatus.Text = "Đang dừng sau file hiện tại…"; };
        _btnPreview.Click += (_, _) => Preview();
        FormClosing += OnClosing;
    }

    private static object Val(ComboBox cb) => ((Choice)cb.SelectedItem).Value;

    private static void Select(ComboBox cb, object value)
    {
        for (int k = 0; k < cb.Items.Count; k++)
            if (cb.Items[k] is Choice c && c.Value.Equals(value)) { cb.SelectedIndex = k; return; }
    }

    // ---------------------------------------------------------------- Danh sách file

    private List<PrintJob> SelectedJobs() =>
        _grid.SelectedRows.Cast<DataGridViewRow>().OrderBy(r => r.Index)
            .Select(r => r.DataBoundItem as PrintJob).Where(j => j != null).ToList();

    private void OnDragEnter(object s, DragEventArgs e)
    {
        if (e.Data?.GetDataPresent(DataFormats.FileDrop) == true) e.Effect = DragDropEffects.Copy;
    }

    private void OnDragDrop(object s, DragEventArgs e)
    {
        if (e.Data?.GetData(DataFormats.FileDrop) is string[] paths) AddPaths(paths);
    }

    private void AddFilesDialog()
    {
        using var dlg = new OpenFileDialog { Multiselect = true, Filter = FileKinds.DialogFilter, Title = "Chọn các file cần in" };
        if (dlg.ShowDialog(this) == DialogResult.OK) AddPaths(dlg.FileNames);
    }

    private void AddFolderDialog()
    {
        using var dlg = new FolderBrowserDialog { Description = "Chọn thư mục (lấy cả thư mục con)", UseDescriptionForTitle = true };
        if (dlg.ShowDialog(this) == DialogResult.OK) AddPaths(new[] { dlg.SelectedPath });
    }

    private void AddPaths(IEnumerable<string> paths)
    {
        if (_busy) return;
        var files = new List<string>();
        int skipped = 0;
        foreach (var p in paths)
        {
            if (Directory.Exists(p))
            {
                var all = Directory.EnumerateFiles(p, "*", SearchOption.AllDirectories)
                    .Where(f => !Path.GetFileName(f).StartsWith("~$")).OrderBy(f => f, StringComparer.CurrentCultureIgnoreCase);
                foreach (var f in all) if (FileKinds.Supported(f)) files.Add(f); else skipped++;
            }
            else if (File.Exists(p))
            {
                if (FileKinds.Supported(p)) files.Add(p); else skipped++;
            }
        }
        var template = SelectedJobs().FirstOrDefault() ?? _jobs.LastOrDefault();
        foreach (var f in files)
        {
            var job = new PrintJob { FilePath = Path.GetFullPath(f) };
            if (template != null) job.CopySettingsFrom(template);
            else job.Printer = _defaultPrinter;
            job.Pages = "";
            job.Status = "Chờ in";
            _jobs.Add(job);
        }
        _lblStatus.Text = $"Đã thêm {files.Count} file." + (skipped > 0 ? $" Bỏ qua {skipped} file không hỗ trợ." : "");
        UpdateButtons();
    }

    private void RemoveSelected()
    {
        if (_busy) return;
        foreach (var j in SelectedJobs()) _jobs.Remove(j);
    }

    private void MoveSelected(int dir)
    {
        if (_busy) return;
        var sel = SelectedJobs();
        if (sel.Count == 0) return;
        var ordered = dir < 0 ? sel : Enumerable.Reverse(sel).ToList();
        foreach (var j in ordered)
        {
            int i = _jobs.IndexOf(j), n = i + dir;
            if (n < 0 || n >= _jobs.Count || sel.Contains(_jobs[n])) continue;
            _jobs.RemoveAt(i);
            _jobs.Insert(n, j);
        }
        _grid.ClearSelection();
        foreach (var j in sel) _grid.Rows[_jobs.IndexOf(j)].Selected = true;
    }

    // ---------------------------------------------------------------- Bảng cài đặt

    private void LoadPanelFromSelection()
    {
        var sel = SelectedJobs();
        _lblSelection.Text = sel.Count switch
        {
            0 => "Chưa chọn file nào",
            1 => sel[0].FileName,
            _ => $"Đang chọn {sel.Count} file"
        };
        if (sel.Count == 0) return;
        var j = sel[0];
        _loadingPanel = true;
        try
        {
            if (_printers.Contains(j.Printer)) _cbPrinter.SelectedItem = j.Printer;
            _numCopies.Value = Math.Clamp(j.Copies, 1, 999);
            Select(_cbPaper, j.Paper);
            Select(_cbOrientation, j.Orientation);
            Select(_cbDuplex, j.Duplex);
            Select(_cbColor, j.Color);
            Select(_cbScale, j.Scale);
            _txtPages.Text = j.Pages;
        }
        finally { _loadingPanel = false; }
    }

    private void ApplyPanelField(Action<PrintJob> set)
    {
        if (_loadingPanel || _busy) return;
        foreach (var j in SelectedJobs()) set(j);
        _grid.Invalidate();
    }

    private void ApplyPagesFromPanel()
    {
        if (_loadingPanel || _busy) return;
        if (!PageRange.IsValid(_txtPages.Text))
        {
            MessageBox.Show(this, "Khoảng trang không hợp lệ. Ví dụ đúng: 1-3,5,8-", Text, MessageBoxButtons.OK, MessageBoxIcon.Warning);
            return;
        }
        ApplyPanelField(j => j.Pages = _txtPages.Text.Trim());
    }

    private void ApplyPanelTo(List<PrintJob> targets, bool includePages)
    {
        if (_busy || targets.Count == 0) return;
        var src = SelectedJobs().FirstOrDefault();
        foreach (var j in targets)
        {
            j.Printer = _cbPrinter.SelectedItem as string ?? j.Printer;
            j.Copies = (int)_numCopies.Value;
            j.Paper = (PaperChoice)Val(_cbPaper);
            j.Orientation = (OrientationMode)Val(_cbOrientation);
            j.Duplex = (DuplexMode)Val(_cbDuplex);
            j.Color = (ColorMode)Val(_cbColor);
            j.Scale = (ScaleMode)Val(_cbScale);
            if (includePages && PageRange.IsValid(_txtPages.Text)) j.Pages = _txtPages.Text.Trim();
            if (src != null && src != j && src.DevMode != null && src.DevModePrinter == j.Printer)
            {
                j.DevMode = (byte[])src.DevMode.Clone();
                j.DevModePrinter = src.DevModePrinter;
                j.OnChanged(nameof(PrintJob.Advanced));
            }
        }
        _grid.Invalidate();
        _lblStatus.Text = $"Đã áp dụng cài đặt cho {targets.Count} file.";
    }

    private void ShowDriverDialog()
    {
        var sel = SelectedJobs();
        if (sel.Count == 0) { MessageBox.Show(this, "Hãy chọn ít nhất 1 file.", Text); return; }
        var first = sel[0];
        if (sel.Any(j => j.Printer != first.Printer))
        {
            MessageBox.Show(this, "Các file đang chọn dùng máy in khác nhau. Hãy chọn các file cùng một máy in.", Text);
            return;
        }
        var current = first.DevModePrinter == first.Printer ? first.DevMode : null;
        byte[] dm;
        try { dm = DevModeHelper.ShowDialog(this, first.Printer, current); }
        catch (Exception ex) { MessageBox.Show(this, "Không mở được thuộc tính máy in: " + ex.Message, Text); return; }
        if (dm == null) return;
        foreach (var j in sel)
        {
            j.DevMode = (byte[])dm.Clone();
            j.DevModePrinter = first.Printer;
            DevModeHelper.ReadBack(j);
            j.OnChanged(nameof(PrintJob.Advanced));
        }
        LoadPanelFromSelection();
        _grid.Invalidate();
    }

    // ---------------------------------------------------------------- In

    private void UpdateButtons()
    {
        bool has = _jobs.Count > 0;
        _btnPrintAll.Enabled = has && !_busy && _printers.Count > 0;
        _btnPrintSel.Enabled = has && !_busy && _printers.Count > 0;
        _btnPreview.Enabled = has && !_busy && _printers.Count > 0;
        _btnStop.Enabled = _busy;
    }

    private void StartPrinting(List<PrintJob> jobs)
    {
        _grid.EndEdit();
        if (jobs.Count == 0 || _busy) return;
        var bad = jobs.FirstOrDefault(j => !PageRange.IsValid(j.Pages));
        if (bad != null) { MessageBox.Show(this, $"Khoảng trang của \"{bad.FileName}\" không hợp lệ.", Text); return; }
        var noPrinter = jobs.FirstOrDefault(j => !_printers.Contains(j.Printer));
        if (noPrinter != null) { MessageBox.Show(this, $"Chưa chọn máy in hợp lệ cho \"{noPrinter.FileName}\".", Text); return; }

        int totalSheets = jobs.Sum(j => j.Copies);
        if (MessageBox.Show(this, $"In {jobs.Count} file ({totalSheets} lượt in tính cả số bản)?", Text,
                MessageBoxButtons.OKCancel, MessageBoxIcon.Question) != DialogResult.OK) return;

        _busy = true; _cancel = false;
        UpdateButtons();
        _grid.ReadOnly = true;
        _progress.Maximum = jobs.Count; _progress.Value = 0;
        foreach (var j in jobs) j.Status = "Chờ in";

        var t = new Thread(() => PrintWorker(jobs)) { IsBackground = true, Name = "PrintWorker" };
        t.SetApartmentState(ApartmentState.STA); // cần cho Office (COM)
        t.Start();
    }

    private void PrintWorker(List<PrintJob> jobs)
    {
        int ok = 0, fail = 0;
        using var office = new OfficeConverter();
        for (int n = 0; n < jobs.Count; n++)
        {
            var job = jobs[n];
            if (_cancel) { Ui(() => job.Status = "Đã hủy"); continue; }
            Ui(() =>
            {
                job.Status = "Đang in…";
                _lblStatus.Text = $"Đang in {n + 1}/{jobs.Count}: {job.FileName}";
            });
            try
            {
                var warnings = new List<string>();
                var ps = JobPrinter.BuildSettings(job, warnings);
                using var src = JobPrinter.OpenSource(job, ps, office);
                using var doc = JobPrinter.CreateDocument(job, ps, src, () => _cancel);
                doc.PrintController = new StandardPrintController();
                int pages = PageRange.Parse(job.Pages, src.PageCount).Count;
                doc.Print();
                string msg = _cancel ? "Đã hủy giữa chừng" : $"Đã gửi in ({pages} trang × {job.Copies} bản)";
                if (warnings.Count > 0) msg += " ⚠ " + string.Join("; ", warnings);
                Ui(() => job.Status = msg);
                ok++;
            }
            catch (Exception ex)
            {
                fail++;
                var m = ex is InvalidPrinterException ? "máy in không hợp lệ" : ex.Message;
                Ui(() => job.Status = "Lỗi: " + m);
            }
            Ui(() => _progress.Value = n + 1);
        }
        Ui(() =>
        {
            _busy = false;
            _grid.ReadOnly = false;
            UpdateButtons();
            _lblStatus.Text = _cancel ? $"Đã dừng. Gửi in thành công {ok} file, lỗi {fail}."
                : $"Hoàn tất: gửi in thành công {ok} file" + (fail > 0 ? $", lỗi {fail} file." : ".");
        });
    }

    private void Ui(Action a)
    {
        if (IsDisposed) return;
        try { Invoke(a); } catch (ObjectDisposedException) { } catch (InvalidOperationException) { }
    }

    private void Preview()
    {
        _grid.EndEdit();
        var job = SelectedJobs().FirstOrDefault() ?? _jobs.FirstOrDefault();
        if (job == null) return;
        Cursor = Cursors.WaitCursor;
        try
        {
            _previewOffice ??= new OfficeConverter();
            var warnings = new List<string>();
            var ps = JobPrinter.BuildSettings(job, warnings);
            using var src = JobPrinter.OpenSource(job, ps, _previewOffice);
            if (src is PdfPageSource pdf) pdf.RenderDpi = 150;
            using var doc = JobPrinter.CreateDocument(job, ps, src, () => false);
            using var dlg = new PrintPreviewDialog
            {
                Document = doc, Width = 900, Height = 800, UseAntiAlias = true, ShowIcon = false,
                Text = "Xem trước - " + job.FileName + (warnings.Count > 0 ? "  (⚠ " + string.Join("; ", warnings) + ")" : ""),
                StartPosition = FormStartPosition.CenterParent,
            };
            Cursor = Cursors.Default;
            dlg.ShowDialog(this);
        }
        catch (Exception ex)
        {
            Cursor = Cursors.Default;
            MessageBox.Show(this, "Không xem trước được: " + ex.Message, Text, MessageBoxButtons.OK, MessageBoxIcon.Error);
        }
    }

    // ---------------------------------------------------------------- Lưu / mở danh sách

    private static readonly JsonSerializerOptions JsonOpts = new() { WriteIndented = true };

    private void SaveList()
    {
        _grid.EndEdit();
        using var dlg = new SaveFileDialog { Filter = "Danh sách in (*.inds)|*.inds", FileName = "danh-sach-in.inds" };
        if (dlg.ShowDialog(this) != DialogResult.OK) return;
        File.WriteAllText(dlg.FileName, JsonSerializer.Serialize(_jobs.ToList(), JsonOpts));
        _lblStatus.Text = "Đã lưu danh sách: " + dlg.FileName;
    }

    private void LoadList()
    {
        if (_busy) return;
        using var dlg = new OpenFileDialog { Filter = "Danh sách in (*.inds)|*.inds" };
        if (dlg.ShowDialog(this) != DialogResult.OK) return;
        try
        {
            var list = JsonSerializer.Deserialize<List<PrintJob>>(File.ReadAllText(dlg.FileName)) ?? new();
            _jobs.Clear();
            int missing = 0;
            foreach (var j in list)
            {
                if (!_printers.Contains(j.Printer)) j.Printer = _defaultPrinter;
                j.Status = File.Exists(j.FilePath) ? "Chờ in" : "Lỗi: không tìm thấy file";
                if (!File.Exists(j.FilePath)) missing++;
                _jobs.Add(j);
            }
            _lblStatus.Text = $"Đã mở {list.Count} file" + (missing > 0 ? $", {missing} file không còn tồn tại." : ".");
        }
        catch (Exception ex)
        {
            MessageBox.Show(this, "Không mở được danh sách: " + ex.Message, Text);
        }
    }

    private void ShowHelp()
    {
        MessageBox.Show(this,
            "1. Kéo thả file/thư mục vào bảng, hoặc bấm \"Thêm file\" / \"Thêm thư mục\".\n" +
            "2. Chọn một hoặc nhiều dòng (Ctrl/Shift), chỉnh máy in, số bản, khổ giấy, hướng, in 2 mặt, màu, trang ở bảng bên phải " +
            "(hoặc sửa trực tiếp trong bảng).\n" +
            "3. \"Thuộc tính máy in\" mở hộp thoại riêng của máy in để chọn khay giấy, chất lượng in… cho các file đang chọn.\n" +
            "4. Bấm \"Xem trước\" để kiểm tra, rồi \"In tất cả\" hoặc \"In file đã chọn\".\n\n" +
            "Hỗ trợ: PDF, ảnh (JPG, PNG, BMP, GIF, TIFF nhiều trang), TXT/CSV, Word, Excel, PowerPoint.\n" +
            "Word/Excel/PowerPoint cần Microsoft Office hoặc LibreOffice trên máy (có thể đặt LibreOfficePortable cạnh file .exe).\n\n" +
            "Khoảng trang: \"1-3,5,8-\" = trang 1 đến 3, trang 5 và từ trang 8 đến hết.",
            "Hướng dẫn", MessageBoxButtons.OK, MessageBoxIcon.Information);
    }

    private void OnClosing(object s, FormClosingEventArgs e)
    {
        if (_busy && MessageBox.Show(this, "Đang in. Thoát luôn?", Text, MessageBoxButtons.YesNo, MessageBoxIcon.Warning) != DialogResult.Yes)
        {
            e.Cancel = true;
            return;
        }
        _cancel = true;
        _previewOffice?.Dispose();
        OfficeConverter.CleanupTemp();
    }
}
