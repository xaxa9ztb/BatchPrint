#![windows_subsystem = "windows"]
//! BatchPrint - in nhiều file cùng lúc, mỗi file một máy in và thiết lập riêng.

mod model;
mod office;
mod printer;
mod render;

use model::*;
use native_windows_gui as nwg;
use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

const TITLE: &str = "BatchPrint";
const COLS: [(&str, i32); 11] = [
    ("Tên file", 230), ("Loại", 70), ("Máy in", 170), ("Số bản", 55), ("Khổ giấy", 75),
    ("Hướng", 70), ("In 2 mặt", 140), ("Màu", 85), ("Trang", 70), ("Driver", 50), ("Trạng thái", 220),
];

enum Msg {
    Status(usize, String),
    Progress(usize, String),
    Done(usize, usize, bool),
}

#[derive(Default)]
struct App {
    window: nwg::Window,
    layout: nwg::GridLayout,
    notice: nwg::Notice,

    btn_add: nwg::Button,
    btn_folder: nwg::Button,
    btn_up: nwg::Button,
    btn_down: nwg::Button,
    btn_remove: nwg::Button,
    btn_clear: nwg::Button,
    btn_save: nwg::Button,
    btn_load: nwg::Button,
    btn_reset: nwg::Button,
    btn_help: nwg::Button,

    list: nwg::ListView,

    lbl_title: nwg::Label,
    lbl_sel: nwg::Label,
    lbls: [nwg::Label; 8],
    cb_printer: nwg::ComboBox<String>,
    txt_copies: nwg::TextInput,
    cb_paper: nwg::ComboBox<&'static str>,
    cb_orient: nwg::ComboBox<&'static str>,
    cb_duplex: nwg::ComboBox<&'static str>,
    cb_color: nwg::ComboBox<&'static str>,
    cb_scale: nwg::ComboBox<&'static str>,
    txt_pages: nwg::TextInput,
    lbl_hint: nwg::Label,
    btn_driver: nwg::Button,
    btn_nodriver: nwg::Button,
    btn_apply_all: nwg::Button,
    lbl_note: nwg::Label,

    progress: nwg::ProgressBar,
    lbl_status: nwg::Label,
    btn_stop: nwg::Button,
    btn_print_sel: nwg::Button,
    btn_print_all: nwg::Button,
    btn_print_all_font: nwg::Font,

    dlg_open: nwg::FileDialog,
    dlg_folder: nwg::FileDialog,
    dlg_save: nwg::FileDialog,
    dlg_load: nwg::FileDialog,

    jobs: RefCell<Vec<Job>>,
    printers: RefCell<Vec<String>>,
    default_printer: RefCell<String>,
    loading: Cell<bool>,
    busy: Cell<bool>,
    cancel: Arc<AtomicBool>,
    inbox: Arc<Mutex<VecDeque<Msg>>>,
}

fn main() {
    nwg::init().expect("Không khởi tạo được giao diện");
    let mut font = nwg::Font::default();
    let _ = nwg::Font::builder().family("Segoe UI").size(17).build(&mut font);
    nwg::Font::set_global_default(Some(font));

    let mut app = App::default();
    if let Err(e) = build(&mut app) {
        nwg::simple_message(TITLE, &format!("Lỗi khởi tạo: {e:?}"));
        return;
    }
    let app = Rc::new(app);
    let weak = Rc::downgrade(&app);
    let handler = nwg::full_bind_event_handler(&app.window.handle, move |evt, data, handle| {
        if let Some(app) = weak.upgrade() {
            app.on_event(evt, &data, handle);
        }
    });
    app.init();
    nwg::dispatch_thread_events();
    nwg::unbind_event_handler(&handler);
    office::cleanup();
}

fn choices<T: Copy>(t: &[(T, &'static str)]) -> Vec<&'static str> {
    t.iter().map(|(_, s)| *s).collect()
}

fn build(a: &mut App) -> Result<(), nwg::NwgError> {
    let mut icon = nwg::Icon::default();
    if let Ok(res) = nwg::EmbedResource::load(None) {
        let _ = nwg::Icon::builder().source_embed(Some(&res)).source_embed_id(1).build(&mut icon);
    }
    nwg::Window::builder()
        .size((1280, 720))
        .center(true)
        .title("BatchPrint - in nhiều file cùng lúc")
        .flags(nwg::WindowFlags::MAIN_WINDOW | nwg::WindowFlags::VISIBLE)
        .accept_files(true)
        .icon(Some(&icon))
        .build(&mut a.window)?;
    std::mem::forget(icon);
    nwg::Notice::builder().parent(&a.window).build(&mut a.notice)?;

    let w = a.window.handle;
    let btn = |b: &mut nwg::Button, t: &str| nwg::Button::builder().text(t).parent(w).build(b);
    btn(&mut a.btn_add, "➕ Thêm file")?;
    btn(&mut a.btn_folder, "📁 Thêm thư mục")?;
    btn(&mut a.btn_up, "▲ Lên")?;
    btn(&mut a.btn_down, "▼ Xuống")?;
    btn(&mut a.btn_remove, "✖ Xóa file")?;
    btn(&mut a.btn_clear, "Xóa hết")?;
    btn(&mut a.btn_save, "💾 Lưu danh sách")?;
    btn(&mut a.btn_load, "📂 Mở danh sách")?;
    btn(&mut a.btn_reset, "↻ Đặt lại")?;
    btn(&mut a.btn_help, "❔ Trợ giúp")?;

    nwg::ListView::builder()
        .parent(w)
        .list_style(nwg::ListViewStyle::Detailed)
        .ex_flags(nwg::ListViewExFlags::GRID | nwg::ListViewExFlags::FULL_ROW_SELECT)
        .flags(nwg::ListViewFlags::VISIBLE | nwg::ListViewFlags::TAB_STOP | nwg::ListViewFlags::ALWAYS_SHOW_SELECTION)
        .build(&mut a.list)?;
    for (i, (name, width)) in COLS.iter().enumerate() {
        a.list.insert_column(nwg::InsertListViewColumn {
            index: Some(i as i32), fmt: None, width: Some(*width), text: Some(name.to_string()),
        });
    }
    a.list.set_headers_enabled(true);

    let lbl = |l: &mut nwg::Label, t: &str| nwg::Label::builder().text(t).parent(w).build(l);
    lbl(&mut a.lbl_title, "CÀI ĐẶT IN CHO FILE ĐANG CHỌN")?;
    let mut bold = nwg::Font::default();
    if nwg::Font::builder().family("Segoe UI").size(17).weight(700).build(&mut bold).is_ok() {
        a.lbl_title.set_font(Some(&bold));
        a.btn_print_all_font = bold;
    }
    lbl(&mut a.lbl_sel, "Chưa chọn file nào")?;
    for (l, t) in a.lbls.iter_mut().zip(["Máy in", "Số bản", "Khổ giấy", "Hướng giấy", "In 2 mặt", "Màu", "Co giãn", "Trang in"]) {
        lbl(l, t)?;
    }
    nwg::ComboBox::builder().parent(w).build(&mut a.cb_printer)?;
    nwg::TextInput::builder().parent(w).text("1").limit(3).build(&mut a.txt_copies)?;
    let cb = |c: &mut nwg::ComboBox<&'static str>, items: Vec<&'static str>| {
        nwg::ComboBox::builder().parent(w).collection(items).selected_index(Some(0)).build(c)
    };
    cb(&mut a.cb_paper, choices(&PAPERS))?;
    cb(&mut a.cb_orient, choices(&ORIENTATIONS))?;
    cb(&mut a.cb_duplex, choices(&DUPLEXES))?;
    cb(&mut a.cb_color, choices(&COLORS))?;
    cb(&mut a.cb_scale, choices(&SCALES))?;
    nwg::TextInput::builder().parent(w).placeholder_text(Some("Để trống = in tất cả")).build(&mut a.txt_pages)?;
    lbl(&mut a.lbl_hint, "VD: 1-3,5,8- = trang 1-3, trang 5, từ trang 8")?;
    btn(&mut a.btn_driver, "Thuộc tính máy in (khay giấy, chất lượng…)")?;
    btn(&mut a.btn_nodriver, "Bỏ thiết lập driver riêng")?;
    btn(&mut a.btn_apply_all, "Áp dụng cài đặt này cho TẤT CẢ file")?;
    lbl(&mut a.lbl_note, "Thay đổi ở đây áp dụng ngay cho các dòng đang chọn.\r\nGiữ Ctrl hoặc Shift để chọn nhiều dòng.\r\nKéo thả file hoặc thư mục vào cửa sổ để thêm.")?;

    nwg::ProgressBar::builder().parent(w).range(0..1).build(&mut a.progress)?;
    lbl(&mut a.lbl_status, "Kéo thả file vào đây hoặc bấm \"Thêm file\".")?;
    btn(&mut a.btn_stop, "Dừng")?;
    btn(&mut a.btn_print_sel, "In file đã chọn")?;
    btn(&mut a.btn_print_all, "🖨  IN TẤT CẢ")?;
    a.btn_print_all.set_font(Some(&a.btn_print_all_font));

    nwg::FileDialog::builder().title("Chọn các file cần in").action(nwg::FileDialogAction::Open)
        .multiselect(true).filters(OPEN_FILTER).build(&mut a.dlg_open)?;
    nwg::FileDialog::builder().title("Chọn thư mục (lấy cả thư mục con)").action(nwg::FileDialogAction::OpenDirectory)
        .build(&mut a.dlg_folder)?;
    nwg::FileDialog::builder().title("Lưu danh sách in").action(nwg::FileDialogAction::Save)
        .filters("Danh sách in(*.bpl)").build(&mut a.dlg_save)?;
    nwg::FileDialog::builder().title("Mở danh sách in").action(nwg::FileDialogAction::Open)
        .filters("Danh sách in(*.bpl)|Tất cả(*.*)").build(&mut a.dlg_load)?;

    // Bố cục lưới 24 cột x 20 hàng
    use nwg::GridLayoutItem as I;
    let mut g = nwg::GridLayout::builder().parent(w).spacing(4).margin([6, 6, 6, 6]).max_column(Some(24)).max_row(Some(20))
        .child_item(I::new(&a.btn_add, 0, 0, 3, 1))
        .child_item(I::new(&a.btn_folder, 3, 0, 3, 1))
        .child_item(I::new(&a.btn_up, 6, 0, 2, 1))
        .child_item(I::new(&a.btn_down, 8, 0, 2, 1))
        .child_item(I::new(&a.btn_remove, 10, 0, 2, 1))
        .child_item(I::new(&a.btn_clear, 12, 0, 2, 1))
        .child_item(I::new(&a.btn_save, 14, 0, 3, 1))
        .child_item(I::new(&a.btn_load, 17, 0, 3, 1))
        .child_item(I::new(&a.btn_reset, 20, 0, 2, 1))
        .child_item(I::new(&a.btn_help, 22, 0, 2, 1))
        .child_item(I::new(&a.list, 0, 1, 16, 18))
        .child_item(I::new(&a.lbl_title, 16, 1, 8, 1))
        .child_item(I::new(&a.lbl_sel, 16, 2, 8, 1));
    let ctrls: [nwg::ControlHandle; 8] = [
        a.cb_printer.handle, a.txt_copies.handle, a.cb_paper.handle, a.cb_orient.handle,
        a.cb_duplex.handle, a.cb_color.handle, a.cb_scale.handle, a.txt_pages.handle,
    ];
    for (i, c) in ctrls.iter().enumerate() {
        let row = 3 + i as u32;
        g = g.child_item(I::new(&a.lbls[i], 16, row, 3, 1)).child_item(I::new(*c, 19, row, 5, 1));
    }
    g = g
        .child_item(I::new(&a.lbl_hint, 16, 11, 8, 1))
        .child_item(I::new(&a.btn_driver, 16, 12, 8, 1))
        .child_item(I::new(&a.btn_nodriver, 16, 13, 8, 1))
        .child_item(I::new(&a.btn_apply_all, 16, 14, 8, 1))
        .child_item(I::new(&a.lbl_note, 16, 15, 8, 3))
        .child_item(I::new(&a.progress, 0, 19, 5, 1))
        .child_item(I::new(&a.lbl_status, 5, 19, 11, 1))
        .child_item(I::new(&a.btn_stop, 16, 19, 2, 1))
        .child_item(I::new(&a.btn_print_sel, 18, 19, 3, 1))
        .child_item(I::new(&a.btn_print_all, 21, 19, 3, 1));
    g.build(&a.layout)?;
    Ok(())
}

impl App {
    fn init(&self) {
        let printers = printer::list_printers();
        let mut def = printer::default_printer().unwrap_or_default();
        if !printers.contains(&def) {
            def = printers.first().cloned().unwrap_or_default();
        }
        self.cb_printer.set_collection(printers.clone());
        if let Some(i) = printers.iter().position(|p| *p == def) {
            self.cb_printer.set_selection(Some(i));
        }
        *self.printers.borrow_mut() = printers;
        *self.default_printer.borrow_mut() = def;
        self.update_buttons();
        if self.printers.borrow().is_empty() {
            nwg::modal_info_message(&self.window, TITLE, "Máy tính chưa cài máy in nào.");
        }
        // Mở file truyền qua dòng lệnh (kéo thả file vào biểu tượng exe)
        let args: Vec<String> = std::env::args().skip(1).collect();
        if !args.is_empty() {
            self.add_paths(args);
        }
    }

    fn on_event(&self, evt: nwg::Event, data: &nwg::EventData, h: nwg::ControlHandle) {
        use nwg::Event as E;
        match evt {
            E::OnWindowClose if h == self.window.handle => {
                if self.busy.get() {
                    let p = nwg::MessageParams { title: TITLE, content: "Đang in. Thoát luôn?", buttons: nwg::MessageButtons::YesNo, icons: nwg::MessageIcons::Warning };
                    if nwg::modal_message(&self.window, &p) != nwg::MessageChoice::Yes {
                        if let nwg::EventData::OnWindowClose(c) = data { c.close(false); }
                        return;
                    }
                }
                self.cancel.store(true, Ordering::SeqCst);
                nwg::stop_thread_dispatch();
            }
            E::OnFileDrop => {
                if let nwg::EventData::OnFileDrop(d) = data { self.add_paths(d.files()); }
            }
            E::OnNotice if h == self.notice.handle => self.drain_inbox(),
            E::OnButtonClick => self.on_click(h),
            E::OnListViewItemChanged if h == self.list.handle => self.load_panel(),
            E::OnKeyPress if h == self.list.handle => {
                if let nwg::EventData::OnKey(k) = data {
                    if *k == 0x2E { self.remove_selected(); } // phím Delete
                }
            }
            E::OnComboxBoxSelection => self.on_combo(h),
            E::OnTextInput if h == self.txt_copies.handle => {
                if let Ok(n) = self.txt_copies.text().trim().parse::<u32>() {
                    if (1..=999).contains(&n) { self.apply_field(|j| j.copies = n); }
                }
            }
            E::OnTextInput if h == self.txt_pages.handle => {
                let t = self.txt_pages.text();
                if pages_valid(&t) { self.apply_field(|j| j.pages = t.trim().to_string()); }
            }
            _ => {}
        }
    }

    fn on_click(&self, h: nwg::ControlHandle) {
        if h == self.btn_add.handle { self.add_files_dialog(); }
        else if h == self.btn_folder.handle { self.add_folder_dialog(); }
        else if h == self.btn_up.handle { self.move_selected(-1); }
        else if h == self.btn_down.handle { self.move_selected(1); }
        else if h == self.btn_remove.handle { self.remove_selected(); }
        else if h == self.btn_clear.handle {
            if !self.busy.get() { self.jobs.borrow_mut().clear(); self.refresh_all(); }
        }
        else if h == self.btn_save.handle { self.save_list(); }
        else if h == self.btn_load.handle { self.load_list(); }
        else if h == self.btn_reset.handle {
            if !self.busy.get() {
                for j in self.jobs.borrow_mut().iter_mut() { j.status = "Chờ in".into(); }
                self.refresh_all();
            }
        }
        else if h == self.btn_help.handle { self.show_help(); }
        else if h == self.btn_driver.handle { self.driver_dialog(); }
        else if h == self.btn_nodriver.handle {
            self.apply_field(|j| { j.devmode = None; j.devmode_printer.clear(); });
        }
        else if h == self.btn_apply_all.handle { self.apply_all(); }
        else if h == self.btn_stop.handle {
            self.cancel.store(true, Ordering::SeqCst);
            self.lbl_status.set_text("Đang dừng…");
        }
        else if h == self.btn_print_sel.handle { let s = self.selected(); self.start_print(s); }
        else if h == self.btn_print_all.handle { let n = self.jobs.borrow().len(); self.start_print((0..n).collect()); }
    }

    fn on_combo(&self, h: nwg::ControlHandle) {
        if h == self.cb_printer.handle {
            if let Some(p) = self.cb_printer.selection_string() { self.apply_field(|j| j.printer = p.clone()); }
        } else if h == self.cb_paper.handle {
            let v = PAPERS[self.cb_paper.selection().unwrap_or(0)].0;
            self.apply_field(|j| j.paper = v);
        } else if h == self.cb_orient.handle {
            let v = ORIENTATIONS[self.cb_orient.selection().unwrap_or(0)].0;
            self.apply_field(|j| j.orientation = v);
        } else if h == self.cb_duplex.handle {
            let v = DUPLEXES[self.cb_duplex.selection().unwrap_or(0)].0;
            self.apply_field(|j| j.duplex = v);
        } else if h == self.cb_color.handle {
            let v = COLORS[self.cb_color.selection().unwrap_or(0)].0;
            self.apply_field(|j| j.color = v);
        } else if h == self.cb_scale.handle {
            let v = SCALES[self.cb_scale.selection().unwrap_or(0)].0;
            self.apply_field(|j| j.scale = v);
        }
    }

    // ------------------------------------------------------------ danh sách

    fn selected(&self) -> Vec<usize> {
        let mut v = self.list.selected_items();
        v.sort();
        v
    }

    fn row_texts(j: &Job) -> [String; 11] {
        [
            j.file_name(),
            kind_label(&j.path).to_string(),
            j.printer.clone(),
            j.copies.to_string(),
            label(&PAPERS, j.paper).to_string(),
            label(&ORIENTATIONS, j.orientation).to_string(),
            label(&DUPLEXES, j.duplex).to_string(),
            label(&COLORS, j.color).to_string(),
            if j.pages.is_empty() { "Tất cả".into() } else { j.pages.clone() },
            if j.has_devmode() { "Có".into() } else { String::new() },
            j.status.clone(),
        ]
    }

    fn refresh_row(&self, i: usize) {
        let jobs = self.jobs.borrow();
        let Some(j) = jobs.get(i) else { return };
        for (c, t) in Self::row_texts(j).into_iter().enumerate() {
            self.list.update_item(i, nwg::InsertListViewItem { index: Some(i as i32), column_index: c as i32, text: Some(t) });
        }
    }

    fn refresh_all(&self) {
        let sel = self.selected();
        self.list.set_redraw(false);
        self.list.clear();
        {
            let jobs = self.jobs.borrow();
            for (i, j) in jobs.iter().enumerate() {
                let t = Self::row_texts(j);
                self.list.insert_items_row(Some(i as i32), &t);
            }
        }
        for i in sel { if i < self.list.len() { self.list.select_item(i, true); } }
        self.list.set_redraw(true);
        self.update_buttons();
    }

    fn add_paths(&self, paths: Vec<String>) {
        if self.busy.get() { return; }
        let mut files = Vec::new();
        let mut skipped = 0;
        for p in paths {
            let path = std::path::Path::new(&p);
            if path.is_dir() {
                let mut found = Vec::new();
                walk(path, &mut found);
                found.sort_by_key(|s| s.to_lowercase());
                for f in found { if kind_of(&f).is_some() { files.push(f) } else { skipped += 1 } }
            } else if path.is_file() {
                if kind_of(&p).is_some() { files.push(p) } else { skipped += 1 }
            }
        }
        let template = {
            let jobs = self.jobs.borrow();
            self.selected().first().and_then(|&i| jobs.get(i).cloned()).or_else(|| jobs.last().cloned())
        };
        let def = self.default_printer.borrow().clone();
        let n = files.len();
        {
            let mut jobs = self.jobs.borrow_mut();
            for f in files {
                let mut j = Job::new(f, def.clone());
                if let Some(t) = &template { j.copy_settings(t); }
                jobs.push(j);
            }
        }
        let was_empty_sel = self.selected().is_empty();
        self.refresh_all();
        // Chọn sẵn file đầu tiên vừa thêm để hiện cài đặt ở khung bên phải
        if was_empty_sel && n > 0 {
            let first = self.jobs.borrow().len() - n;
            self.list.select_item(first, true);
            self.list.set_focus();
            self.load_panel();
        }
        let mut msg = format!("Đã thêm {n} file.");
        if skipped > 0 { msg += &format!(" Bỏ qua {skipped} file không hỗ trợ."); }
        self.lbl_status.set_text(&msg);
    }

    fn add_files_dialog(&self) {
        if self.dlg_open.run(Some(&self.window)) {
            if let Ok(items) = self.dlg_open.get_selected_items() {
                self.add_paths(items.into_iter().map(|s| s.to_string_lossy().into_owned()).collect());
            }
        }
    }

    fn add_folder_dialog(&self) {
        if self.dlg_folder.run(Some(&self.window)) {
            if let Ok(d) = self.dlg_folder.get_selected_item() {
                self.add_paths(vec![d.to_string_lossy().into_owned()]);
            }
        }
    }

    fn remove_selected(&self) {
        if self.busy.get() { return; }
        let sel = self.selected();
        {
            let mut jobs = self.jobs.borrow_mut();
            for &i in sel.iter().rev() { if i < jobs.len() { jobs.remove(i); } }
        }
        for i in 0..self.list.len() { self.list.select_item(i, false); }
        self.refresh_all();
    }

    fn move_selected(&self, dir: i32) {
        if self.busy.get() { return; }
        let sel = self.selected();
        if sel.is_empty() { return; }
        let mut new_sel = Vec::new();
        {
            let mut jobs = self.jobs.borrow_mut();
            let n = jobs.len() as i32;
            let order: Vec<usize> = if dir < 0 { sel.clone() } else { sel.iter().rev().cloned().collect() };
            let mut taken: Vec<usize> = sel.clone();
            for i in order {
                let t = i as i32 + dir;
                if t < 0 || t >= n || taken.contains(&(t as usize)) { new_sel.push(i); continue; }
                jobs.swap(i, t as usize);
                taken.retain(|&x| x != i);
                taken.push(t as usize);
                new_sel.push(t as usize);
            }
        }
        for i in 0..self.list.len() { self.list.select_item(i, false); }
        self.refresh_all();
        for i in new_sel { self.list.select_item(i, true); }
    }

    // ------------------------------------------------------------ bảng cài đặt

    fn load_panel(&self) {
        let sel = self.selected();
        let jobs = self.jobs.borrow();
        let text = match sel.len() {
            0 => "Chưa chọn file nào".to_string(),
            1 => jobs.get(sel[0]).map(|j| j.file_name()).unwrap_or_default(),
            n => format!("Đang chọn {n} file"),
        };
        self.lbl_sel.set_text(&text);
        let Some(j) = sel.first().and_then(|&i| jobs.get(i)) else { return };
        self.loading.set(true);
        if let Some(i) = self.printers.borrow().iter().position(|p| *p == j.printer) {
            self.cb_printer.set_selection(Some(i));
        }
        self.txt_copies.set_text(&j.copies.to_string());
        self.cb_paper.set_selection(Some(index_of(&PAPERS, j.paper)));
        self.cb_orient.set_selection(Some(index_of(&ORIENTATIONS, j.orientation)));
        self.cb_duplex.set_selection(Some(index_of(&DUPLEXES, j.duplex)));
        self.cb_color.set_selection(Some(index_of(&COLORS, j.color)));
        self.cb_scale.set_selection(Some(index_of(&SCALES, j.scale)));
        self.txt_pages.set_text(&j.pages);
        self.loading.set(false);
    }

    fn apply_field(&self, f: impl Fn(&mut Job)) {
        if self.loading.get() || self.busy.get() { return; }
        let sel = self.selected();
        {
            let mut jobs = self.jobs.borrow_mut();
            for &i in &sel { if let Some(j) = jobs.get_mut(i) { f(j); } }
        }
        for i in sel { self.refresh_row(i); }
    }

    fn apply_all(&self) {
        if self.busy.get() { return; }
        let printer = self.cb_printer.selection_string().unwrap_or_default();
        let copies = self.txt_copies.text().trim().parse::<u32>().unwrap_or(1).clamp(1, 999);
        let pages = self.txt_pages.text();
        let pages = if pages_valid(&pages) { pages.trim().to_string() } else { String::new() };
        let src = {
            let jobs = self.jobs.borrow();
            self.selected().first().and_then(|&i| jobs.get(i).cloned())
        };
        {
            let mut jobs = self.jobs.borrow_mut();
            for j in jobs.iter_mut() {
                if !printer.is_empty() { j.printer = printer.clone(); }
                j.copies = copies;
                j.paper = PAPERS[self.cb_paper.selection().unwrap_or(0)].0;
                j.orientation = ORIENTATIONS[self.cb_orient.selection().unwrap_or(0)].0;
                j.duplex = DUPLEXES[self.cb_duplex.selection().unwrap_or(0)].0;
                j.color = COLORS[self.cb_color.selection().unwrap_or(0)].0;
                j.scale = SCALES[self.cb_scale.selection().unwrap_or(0)].0;
                j.pages = pages.clone();
                if let Some(s) = &src {
                    if s.has_devmode() && s.printer == j.printer {
                        j.devmode = s.devmode.clone();
                        j.devmode_printer = s.devmode_printer.clone();
                    }
                }
            }
        }
        self.refresh_all();
        let n = self.jobs.borrow().len();
        self.lbl_status.set_text(&format!("Đã áp dụng cài đặt cho {n} file."));
    }

    fn driver_dialog(&self) {
        if self.busy.get() { return; }
        let sel = self.selected();
        if sel.is_empty() {
            nwg::modal_info_message(&self.window, TITLE, "Hãy chọn ít nhất 1 file.");
            return;
        }
        let (printer, saved) = {
            let jobs = self.jobs.borrow();
            let first = &jobs[sel[0]];
            if sel.iter().any(|&i| jobs[i].printer != first.printer) {
                nwg::modal_info_message(&self.window, TITLE, "Các file đang chọn dùng máy in khác nhau. Hãy chọn các file cùng một máy in.");
                return;
            }
            (first.printer.clone(), if first.has_devmode() { first.devmode.clone() } else { None })
        };
        let hwnd = self.window.handle.hwnd().map(|p| windows::Win32::Foundation::HWND(p as _));
        match printer::get_devmode(&printer, saved.as_deref(), hwnd) {
            Ok(Some(mut dm)) => {
                let bytes = dm.bytes();
                {
                    let mut jobs = self.jobs.borrow_mut();
                    for &i in &sel {
                        let j = &mut jobs[i];
                        j.devmode = Some(bytes.clone());
                        j.devmode_printer = printer.clone();
                        printer::read_back(j, &mut dm);
                    }
                }
                for i in sel { self.refresh_row(i); }
                self.load_panel();
            }
            Ok(None) => {}
            Err(e) => { nwg::modal_error_message(&self.window, TITLE, &format!("Không mở được thuộc tính máy in: {e}")); }
        }
    }

    // ------------------------------------------------------------ in

    fn update_buttons(&self) {
        let has = !self.jobs.borrow().is_empty();
        let ok = has && !self.busy.get() && !self.printers.borrow().is_empty();
        self.btn_print_all.set_enabled(ok);
        self.btn_print_sel.set_enabled(ok);
        self.btn_stop.set_enabled(self.busy.get());
    }

    fn start_print(&self, idx: Vec<usize>) {
        if self.busy.get() { return; }
        if idx.is_empty() {
            nwg::modal_info_message(&self.window, TITLE, "Chưa chọn file nào.");
            return;
        }
        let jobs: Vec<(usize, Job)> = {
            let all = self.jobs.borrow();
            idx.iter().filter_map(|&i| all.get(i).map(|j| (i, j.clone()))).collect()
        };
        let printers = self.printers.borrow().clone();
        if let Some((_, j)) = jobs.iter().find(|(_, j)| !printers.contains(&j.printer)) {
            nwg::modal_info_message(&self.window, TITLE, &format!("Chưa chọn máy in hợp lệ cho \"{}\".", j.file_name()));
            return;
        }
        if let Some((_, j)) = jobs.iter().find(|(_, j)| !pages_valid(&j.pages)) {
            nwg::modal_info_message(&self.window, TITLE, &format!("Khoảng trang của \"{}\" không hợp lệ.", j.file_name()));
            return;
        }
        let total: u32 = jobs.iter().map(|(_, j)| j.copies).sum();
        let content = format!("In {} file ({} lượt in tính cả số bản)?", jobs.len(), total);
        let p = nwg::MessageParams { title: TITLE, content: &content, buttons: nwg::MessageButtons::OkCancel, icons: nwg::MessageIcons::Question };
        if nwg::modal_message(&self.window, &p) != nwg::MessageChoice::Ok { return; }

        self.busy.set(true);
        self.cancel.store(false, Ordering::SeqCst);
        self.update_buttons();
        self.progress.set_range(0..jobs.len() as u32);
        self.progress.set_pos(0);
        {
            let mut all = self.jobs.borrow_mut();
            for (i, _) in &jobs { all[*i].status = "Chờ in".into(); }
        }
        for (i, _) in &jobs { self.refresh_row(*i); }

        let inbox = self.inbox.clone();
        let cancel = self.cancel.clone();
        let sender = self.notice.sender();
        std::thread::spawn(move || {
            unsafe {
                use windows::Win32::System::Com::{CoInitializeEx, COINIT_MULTITHREADED};
                let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            }
            let send = |m: Msg| { inbox.lock().unwrap().push_back(m); sender.notice(); };
            let mut office = office::Office::default();
            let (mut ok, mut fail) = (0, 0);
            let total = jobs.len();
            for (n, (i, job)) in jobs.into_iter().enumerate() {
                if cancel.load(Ordering::SeqCst) {
                    send(Msg::Status(i, "Đã hủy".into()));
                    continue;
                }
                send(Msg::Status(i, "Đang in…".into()));
                send(Msg::Progress(n, format!("Đang in {}/{}: {}", n + 1, total, job.file_name())));
                let c = cancel.clone();
                let r = printer::print_job(&job, &mut office, &|| c.load(Ordering::SeqCst));
                match r {
                    Ok((pages, warns)) => {
                        ok += 1;
                        let mut s = format!("Đã gửi in ({pages} trang × {} bản)", job.copies);
                        if !warns.is_empty() { s += &format!(" ⚠ {}", warns.join("; ")); }
                        send(Msg::Status(i, s));
                    }
                    Err(e) => {
                        fail += 1;
                        send(Msg::Status(i, format!("Lỗi: {e}")));
                    }
                }
                send(Msg::Progress(n + 1, String::new()));
            }
            send(Msg::Done(ok, fail, cancel.load(Ordering::SeqCst)));
        });
    }

    fn drain_inbox(&self) {
        let msgs: Vec<Msg> = self.inbox.lock().unwrap().drain(..).collect();
        for m in msgs {
            match m {
                Msg::Status(i, s) => {
                    if let Some(j) = self.jobs.borrow_mut().get_mut(i) { j.status = s; }
                    self.refresh_row(i);
                }
                Msg::Progress(n, s) => {
                    self.progress.set_pos(n as u32);
                    if !s.is_empty() { self.lbl_status.set_text(&s); }
                }
                Msg::Done(ok, fail, cancelled) => {
                    self.busy.set(false);
                    self.update_buttons();
                    let mut s = if cancelled { format!("Đã dừng. Gửi in thành công {ok} file") } else { format!("Hoàn tất: gửi in thành công {ok} file") };
                    if fail > 0 { s += &format!(", lỗi {fail} file"); }
                    s.push('.');
                    self.lbl_status.set_text(&s);
                }
            }
        }
    }

    // ------------------------------------------------------------ lưu / mở

    fn save_list(&self) {
        if !self.dlg_save.run(Some(&self.window)) { return; }
        let Ok(p) = self.dlg_save.get_selected_item() else { return };
        let mut path = p.to_string_lossy().into_owned();
        if !path.to_lowercase().ends_with(".bpl") { path += ".bpl"; }
        let json = serde_json::to_string_pretty(&*self.jobs.borrow()).unwrap_or_default();
        match std::fs::write(&path, json) {
            Ok(_) => self.lbl_status.set_text(&format!("Đã lưu danh sách: {path}")),
            Err(e) => { nwg::modal_error_message(&self.window, TITLE, &format!("Không lưu được: {e}")); }
        }
    }

    fn load_list(&self) {
        if self.busy.get() || !self.dlg_load.run(Some(&self.window)) { return; }
        let Ok(p) = self.dlg_load.get_selected_item() else { return };
        let r = std::fs::read_to_string(&p).map_err(|e| e.to_string())
            .and_then(|s| serde_json::from_str::<Vec<Job>>(&s).map_err(|e| e.to_string()));
        match r {
            Ok(mut list) => {
                let printers = self.printers.borrow().clone();
                let def = self.default_printer.borrow().clone();
                let mut missing = 0;
                for j in list.iter_mut() {
                    if !printers.contains(&j.printer) { j.printer = def.clone(); }
                    if std::path::Path::new(&j.path).exists() { j.status = "Chờ in".into(); }
                    else { j.status = "Lỗi: không tìm thấy file".into(); missing += 1; }
                }
                let n = list.len();
                *self.jobs.borrow_mut() = list;
                self.refresh_all();
                let mut s = format!("Đã mở {n} file");
                if missing > 0 { s += &format!(", {missing} file không còn tồn tại"); }
                s.push('.');
                self.lbl_status.set_text(&s);
            }
            Err(e) => { nwg::modal_error_message(&self.window, TITLE, &format!("Không mở được danh sách: {e}")); }
        }
    }

    fn show_help(&self) {
        nwg::modal_info_message(&self.window, "Hướng dẫn",
            "1. Kéo thả file/thư mục vào cửa sổ, hoặc bấm \"Thêm file\" / \"Thêm thư mục\".\n\
             2. Chọn một hoặc nhiều dòng (Ctrl/Shift), chỉnh máy in, số bản, khổ giấy, hướng, in 2 mặt, màu, trang ở khung bên phải.\n\
             3. \"Thuộc tính máy in\" mở hộp thoại riêng của máy in (khay giấy, chất lượng…) cho các file đang chọn.\n\
             4. Bấm \"In tất cả\" hoặc \"In file đã chọn\".\n\n\
             Hỗ trợ: PDF, ảnh (JPG, PNG, BMP, GIF, TIFF nhiều trang), TXT/CSV, Word, Excel, PowerPoint.\n\
             Word/Excel/PowerPoint cần Microsoft Office hoặc LibreOffice (có thể đặt LibreOfficePortable cạnh file exe).\n\n\
             Khoảng trang: \"1-3,5,8-\" = trang 1 đến 3, trang 5 và từ trang 8 đến hết.");
    }
}

fn walk(dir: &std::path::Path, out: &mut Vec<String>) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let p = e.path();
        if p.is_dir() { walk(&p, out); }
        else if !e.file_name().to_string_lossy().starts_with("~$") {
            out.push(p.to_string_lossy().into_owned());
        }
    }
}
