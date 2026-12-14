//! In bằng Win32 GDI: DEVMODE cho từng file, hộp thoại driver, khả năng máy in.

use crate::model::*;
use crate::office::{Converted, Orient};
use crate::render::{ImageSource, PageSource, PdfSource, TextSource};
use windows::core::{HSTRING, PCWSTR, PWSTR};
use windows::Win32::Foundation::{HANDLE, HWND};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Graphics::Printing::*;
use windows::Win32::Storage::Xps::*;

fn h(s: &str) -> HSTRING { HSTRING::from(s) }

pub fn list_printers() -> Vec<String> {
    unsafe {
        let flags = PRINTER_ENUM_LOCAL | PRINTER_ENUM_CONNECTIONS;
        let (mut needed, mut returned) = (0u32, 0u32);
        let _ = EnumPrintersW(flags, PCWSTR::null(), 4, None, &mut needed, &mut returned);
        if needed == 0 { return vec![]; }
        let mut buf = vec![0u64; (needed as usize + 7) / 8];
        let bytes = std::slice::from_raw_parts_mut(buf.as_mut_ptr() as *mut u8, needed as usize);
        if EnumPrintersW(flags, PCWSTR::null(), 4, Some(bytes), &mut needed, &mut returned).is_err() {
            return vec![];
        }
        let infos = std::slice::from_raw_parts(buf.as_ptr() as *const PRINTER_INFO_4W, returned as usize);
        let mut v: Vec<String> = infos.iter().filter_map(|i| i.pPrinterName.to_string().ok()).collect();
        v.sort_by_key(|s| s.to_lowercase());
        v
    }
}

pub fn default_printer() -> Option<String> {
    unsafe {
        let mut n = 0u32;
        let _ = GetDefaultPrinterW(PWSTR::null(), &mut n);
        if n == 0 { return None; }
        let mut buf = vec![0u16; n as usize];
        if GetDefaultPrinterW(PWSTR(buf.as_mut_ptr()), &mut n).as_bool() {
            let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
            Some(String::from_utf16_lossy(&buf[..len]))
        } else { None }
    }
}

struct PrinterHandle(HANDLE);
impl PrinterHandle {
    fn open(name: &str) -> Result<Self, String> {
        let mut hp = HANDLE::default();
        unsafe { OpenPrinterW(&h(name), &mut hp, None) }
            .map_err(|_| format!("Không mở được máy in \"{name}\""))?;
        Ok(PrinterHandle(hp))
    }
}
impl Drop for PrinterHandle {
    fn drop(&mut self) { unsafe { let _ = ClosePrinter(self.0); } }
}

/// Bộ đệm DEVMODE (căn lề 8 byte).
pub struct DevMode { buf: Vec<u64>, len: usize }
impl DevMode {
    fn new(len: usize) -> Self { DevMode { buf: vec![0u64; (len + 7) / 8], len } }
    pub fn ptr(&self) -> *const DEVMODEW { self.buf.as_ptr() as *const DEVMODEW }
    fn mut_ptr(&mut self) -> *mut DEVMODEW { self.buf.as_mut_ptr() as *mut DEVMODEW }
    pub fn dm(&mut self) -> &mut DEVMODEW { unsafe { &mut *self.mut_ptr() } }
    pub fn bytes(&self) -> Vec<u8> {
        unsafe { std::slice::from_raw_parts(self.buf.as_ptr() as *const u8, self.len).to_vec() }
    }
}

/// Lấy DEVMODE của máy in, gộp với DEVMODE đã lưu (nếu có). `prompt` = hiện hộp thoại driver.
pub fn get_devmode(printer: &str, saved: Option<&[u8]>, prompt: Option<HWND>) -> Result<Option<DevMode>, String> {
    unsafe {
        let hp = PrinterHandle::open(printer)?;
        let name = h(printer);
        let size = DocumentPropertiesW(HWND::default(), hp.0, &name, None, None, 0);
        if size <= 0 { return Err("Driver máy in không trả về thiết lập".into()); }
        let mut out = DevMode::new(size as usize);
        let mut input: Option<DevMode> = None;
        if let Some(s) = saved {
            let mut d = DevMode::new(s.len().max(size as usize));
            std::ptr::copy_nonoverlapping(s.as_ptr(), d.mut_ptr() as *mut u8, s.len());
            input = Some(d);
        }
        let mut mode = DM_OUT_BUFFER.0;
        if input.is_some() { mode |= DM_IN_BUFFER.0; }
        if prompt.is_some() { mode |= DM_IN_PROMPT.0; }
        let r = DocumentPropertiesW(
            prompt.unwrap_or_default(), hp.0, &name, Some(out.mut_ptr()),
            input.as_ref().map(|d| d.ptr()), mode);
        if prompt.is_some() {
            if r == 1 { Ok(Some(out)) } else { Ok(None) } // IDOK = 1
        } else if r < 0 {
            Err("Driver máy in báo lỗi thiết lập".into())
        } else {
            Ok(Some(out))
        }
    }
}

/// Gửi DEVMODE đã chỉnh qua driver để kiểm tra và gộp.
fn merge_devmode(printer: &str, dm: &DevMode) -> Result<DevMode, String> {
    unsafe {
        let hp = PrinterHandle::open(printer)?;
        let name = h(printer);
        let mut out = DevMode::new(dm.len);
        let r = DocumentPropertiesW(HWND::default(), hp.0, &name, Some(out.mut_ptr()), Some(dm.ptr()), DM_IN_BUFFER.0 | DM_OUT_BUFFER.0);
        if r < 0 { Err("Driver máy in không chấp nhận thiết lập".into()) } else { Ok(out) }
    }
}

pub struct Caps { pub duplex: bool, pub color: bool, pub max_copies: u32, pub papers: Vec<u16> }

pub fn caps(printer: &str) -> Caps {
    unsafe {
        let name = h(printer);
        let dc = |c: PRINTER_DEVICE_CAPABILITIES| DeviceCapabilitiesW(&name, PCWSTR::null(), c, PWSTR::null(), None);
        let n = dc(DC_PAPERS).max(0) as usize;
        let mut papers = vec![0u16; n];
        if n > 0 {
            DeviceCapabilitiesW(&name, PCWSTR::null(), DC_PAPERS, PWSTR(papers.as_mut_ptr()), None);
        }
        Caps {
            duplex: dc(DC_DUPLEX) == 1,
            color: dc(DC_COLORDEVICE) == 1,
            max_copies: dc(DC_COPIES).max(1) as u32,
            papers,
        }
    }
}

fn paper_code(p: Paper) -> i16 {
    (match p {
        Paper::A3 => DMPAPER_A3,
        Paper::A4 => DMPAPER_A4,
        Paper::A5 => DMPAPER_A5,
        Paper::B4 => DMPAPER_B4,
        Paper::B5 => DMPAPER_B5,
        Paper::Letter => DMPAPER_LETTER,
        Paper::Legal => DMPAPER_LEGAL,
        Paper::Default => 0,
    }) as i16
}

/// Đọc lại thiết lập cơ bản từ DEVMODE (sau khi người dùng chỉnh trong hộp thoại driver).
pub fn read_back(job: &mut Job, dm: &mut DevMode) {
    let d = dm.dm();
    unsafe {
        let a = &d.Anonymous1.Anonymous1;
        job.copies = (a.dmCopies.max(1)) as u32;
        job.orientation = if a.dmOrientation as u32 == DMORIENT_LANDSCAPE as u32 { Orientation::Landscape } else { Orientation::Portrait };
        let ps = a.dmPaperSize;
        job.paper = [Paper::A3, Paper::A4, Paper::A5, Paper::B4, Paper::B5, Paper::Letter, Paper::Legal]
            .into_iter().find(|p| paper_code(*p) == ps).unwrap_or(Paper::Default);
    }
    job.duplex = match d.dmDuplex {
        DMDUP_SIMPLEX => Duplex::Simplex,
        DMDUP_VERTICAL => Duplex::LongEdge,
        DMDUP_HORIZONTAL => Duplex::ShortEdge,
        _ => Duplex::Default,
    };
    job.color = match d.dmColor {
        DMCOLOR_COLOR => ColorMode::Color,
        DMCOLOR_MONOCHROME => ColorMode::Gray,
        _ => ColorMode::Default,
    };
}

/// Tạo DEVMODE cho file theo thiết lập của file.
pub fn build_devmode(job: &Job, warnings: &mut Vec<String>) -> Result<DevMode, String> {
    let saved = if job.has_devmode() { job.devmode.as_deref() } else { None };
    let mut dm = get_devmode(&job.printer, saved, None)?.ok_or("Không lấy được thiết lập máy in")?;
    let c = caps(&job.printer);
    let d = dm.dm();
    unsafe {
        let a = &mut d.Anonymous1.Anonymous1;
        let copies = job.copies.clamp(1, c.max_copies.max(1));
        if job.copies > c.max_copies { warnings.push(format!("máy in chỉ in tối đa {} bản/lần", c.max_copies)); }
        a.dmCopies = copies as i16;
        d.dmFields |= DM_COPIES;
        d.dmCollate = DMCOLLATE_TRUE;
        d.dmFields |= DM_COLLATE;

        if job.paper != Paper::Default {
            let code = paper_code(job.paper);
            if c.papers.is_empty() || c.papers.contains(&(code as u16)) {
                a.dmPaperSize = code;
                d.dmFields |= DM_PAPERSIZE;
                d.dmFields &= !(DM_PAPERLENGTH | DM_PAPERWIDTH);
            } else {
                warnings.push(format!("máy in không có khổ {}", label(&PAPERS, job.paper)));
            }
        }
        if job.orientation != Orientation::Auto {
            a.dmOrientation = if job.orientation == Orientation::Landscape { DMORIENT_LANDSCAPE as i16 } else { DMORIENT_PORTRAIT as i16 };
            d.dmFields |= DM_ORIENTATION;
        }
    }
    match job.duplex {
        Duplex::Default => {}
        Duplex::Simplex => { if c.duplex { d.dmDuplex = DMDUP_SIMPLEX; d.dmFields |= DM_DUPLEX; } }
        Duplex::LongEdge | Duplex::ShortEdge => {
            if c.duplex {
                d.dmDuplex = if job.duplex == Duplex::LongEdge { DMDUP_VERTICAL } else { DMDUP_HORIZONTAL };
                d.dmFields |= DM_DUPLEX;
            } else {
                warnings.push("máy in không hỗ trợ in 2 mặt tự động".into());
            }
        }
    }
    match job.color {
        ColorMode::Default => {}
        ColorMode::Color => {
            if c.color { d.dmColor = DMCOLOR_COLOR; d.dmFields |= DM_COLOR; } else { warnings.push("máy in không in màu".into()); }
        }
        ColorMode::Gray => { d.dmColor = DMCOLOR_MONOCHROME; d.dmFields |= DM_COLOR; }
    }
    merge_devmode(&job.printer, &dm)
}

fn set_orientation(dm: &mut DevMode, landscape: bool) {
    let d = dm.dm();
    {
        d.Anonymous1.Anonymous1.dmOrientation = if landscape { DMORIENT_LANDSCAPE as i16 } else { DMORIENT_PORTRAIT as i16 };
    }
    d.dmFields |= DM_ORIENTATION;
}

fn is_landscape(dm: &mut DevMode) -> bool {
    unsafe { dm.dm().Anonymous1.Anonymous1.dmOrientation as u32 == DMORIENT_LANDSCAPE as u32 }
}

pub fn open_source(job: &Job, office: &mut crate::office::Office) -> Result<Box<dyn PageSource>, String> {
    if !std::path::Path::new(&job.path).exists() {
        return Err("Không tìm thấy file".into());
    }
    Ok(match kind_of(&job.path) {
        Some(Kind::Pdf) => Box::new(PdfSource::open(&job.path)?),
        Some(Kind::Image) => Box::new(ImageSource::open(&job.path)?),
        Some(Kind::Text) => Box::new(TextSource::open(&job.path)?),
        Some(k @ (Kind::Word | Kind::Excel | Kind::PowerPoint)) => {
            let pdf = office.to_pdf(&job.path, k)?;
            Box::new(PdfSource::open(&pdf)?)
        }
        Some(Kind::Xps) => return Err("Chưa hỗ trợ xem trước file XPS".into()),
        None => return Err("Định dạng file chưa hỗ trợ".into()),
    })
}

fn is_office(k: Option<Kind>) -> bool {
    matches!(k, Some(Kind::Word | Kind::Excel | Kind::PowerPoint))
}

/// Kết quả chuẩn bị file trước khi in (chạy ở luồng riêng để chuyển đổi file sau trong lúc in file trước).
pub enum Prepared {
    /// In thẳng file gốc (PDF, ảnh, văn bản)
    Direct,
    /// In dạng vector qua XPS (nhanh như in từ Word)
    Xps(Converted),
    /// In bằng ảnh trang từ PDF đã chuyển
    Pdf(String),
    Failed(String),
}

/// Chuyển file Office: ưu tiên XPS (giữ chữ dạng vector, lệnh in nhỏ); in theo khoảng trang
/// hoặc tài liệu có cả trang dọc lẫn ngang thì dùng PDF như trước.
pub fn prepare(job: &Job, office: &mut crate::office::Office) -> Prepared {
    if !std::path::Path::new(&job.path).exists() {
        return Prepared::Failed("Không tìm thấy file".into());
    }
    let kind = kind_of(&job.path);
    match kind {
        Some(Kind::Xps) => Prepared::Xps(Converted { path: job.path.clone(), orient: Orient::Mixed }),
        Some(k) if is_office(kind) => {
            if job.pages.trim().is_empty() {
                if let Ok(c) = office.to_xps(&job.path, k) {
                    if !(c.orient == Orient::Mixed && job.orientation == Orientation::Auto) {
                        return Prepared::Xps(c);
                    }
                }
            }
            match office.to_pdf(&job.path, k) {
                Ok(p) => Prepared::Pdf(p),
                Err(e) => Prepared::Failed(e),
            }
        }
        _ => Prepared::Direct,
    }
}

/// In một file đã chuẩn bị. Trả về (số trang — 0 nếu không rõ, cảnh báo).
pub fn print_prepared(job: &Job, prep: Prepared, office: &mut crate::office::Office, cancel: &dyn Fn() -> bool) -> Result<(usize, Vec<String>), String> {
    match prep {
        Prepared::Failed(e) => Err(e),
        Prepared::Direct => {
            let src = open_source(job, office)?;
            print_source(job, src, cancel)
        }
        Prepared::Pdf(p) => print_source(job, Box::new(PdfSource::open(&p)?), cancel),
        Prepared::Xps(c) => match print_xps(job, &c, cancel) {
            Ok(r) => Ok(r),
            Err(e) if e == "Đã hủy" => Err(e),
            Err(e) => {
                let kind = kind_of(&job.path);
                if !is_office(kind) { return Err(e); }
                // Máy in/driver không nhận XPS: quay về cách in bằng ảnh trang
                let pdf = office.to_pdf(&job.path, kind.unwrap())?;
                print_source(job, Box::new(PdfSource::open(&pdf)?), cancel)
            }
        },
    }
}

/// In một file (chuẩn bị + in).
#[allow(dead_code)]
pub fn print_job(job: &Job, office: &mut crate::office::Office, cancel: &dyn Fn() -> bool) -> Result<(usize, Vec<String>), String> {
    let prep = prepare(job, office);
    print_prepared(job, prep, office, cancel)
}

/// Gửi file XPS thẳng tới hàng đợi in (XPS Print API) kèm PrintTicket lấy từ DEVMODE của file.
fn print_xps(job: &Job, c: &Converted, cancel: &dyn Fn() -> bool) -> Result<(usize, Vec<String>), String> {
    use windows::Win32::Foundation::{CloseHandle, WAIT_OBJECT_0};
    use windows::Win32::Storage::Xps::Printing::*;
    use windows::Win32::System::Threading::{CreateEventW, WaitForSingleObject};

    let mut warnings = Vec::new();
    let mut dm = build_devmode(job, &mut warnings)?;
    if job.orientation == Orientation::Auto {
        match c.orient {
            Orient::Landscape => set_orientation(&mut dm, true),
            Orient::Portrait => set_orientation(&mut dm, false),
            Orient::Mixed => {}
        }
    }
    let ticket = devmode_to_ticket(&job.printer, &dm)?;
    let data = std::fs::read(&c.path).map_err(|e| format!("Không đọc được file XPS: {e}"))?;

    unsafe {
        let done = CreateEventW(None, true, false, None).map_err(|e| e.message().to_string())?;
        let result = (|| -> Result<usize, String> {
            let (mut pj, mut ds, mut ts) = (None, None, None);
            StartXpsPrintJob(&h(&job.printer), &h(&job.file_name()), PCWSTR::null(), HANDLE::default(), done, &[], &mut pj, &mut ds, &mut ts)
                .map_err(|e| format!("Máy in không nhận lệnh in XPS: {}", e.message()))?;
            let (pj, ds, ts): (IXpsPrintJob, IXpsPrintJobStream, IXpsPrintJobStream) =
                (pj.ok_or("XPS")?, ds.ok_or("XPS")?, ts.ok_or("XPS")?);
            let write = |s: &IXpsPrintJobStream, bytes: &[u8]| -> Result<(), String> {
                for chunk in bytes.chunks(1 << 20) {
                    let mut n = 0u32;
                    s.Write(chunk.as_ptr() as *const _, chunk.len() as u32, Some(&mut n)).ok()
                        .map_err(|e| format!("Lỗi gửi dữ liệu in: {}", e.message()))?;
                }
                Ok(())
            };
            let r = write(&ts, &ticket).and_then(|_| ts.Close().map_err(|e| e.message().to_string()))
                .and_then(|_| write(&ds, &data))
                .and_then(|_| ds.Close().map_err(|e| e.message().to_string()));
            if let Err(e) = r { let _ = pj.Cancel(); return Err(e); }
            loop {
                if WaitForSingleObject(done, 200) == WAIT_OBJECT_0 { break; }
                if cancel() { let _ = pj.Cancel(); return Err("Đã hủy".into()); }
            }
            let mut st = XPS_JOB_STATUS::default();
            pj.GetJobStatus(&mut st).map_err(|e| e.message().to_string())?;
            if st.completion == XPS_JOB_FAILED {
                return Err(format!("Lỗi in XPS: {}", st.jobStatus.message()));
            }
            if st.completion == XPS_JOB_CANCELLED { return Err("Đã hủy".into()); }
            Ok(st.currentPageTotal.max(0) as usize)
        })();
        let _ = CloseHandle(done);
        result.map(|n| (n, warnings))
    }
}

/// DEVMODE -> PrintTicket (XML) bằng PrintTicket API của Windows.
fn devmode_to_ticket(printer: &str, dm: &DevMode) -> Result<Vec<u8>, String> {
    use windows::Win32::Graphics::Printing::PrintTicket::*;
    use windows::Win32::System::Com::StructuredStorage::CreateStreamOnHGlobal;
    use windows::Win32::System::Com::STREAM_SEEK_SET;
    unsafe {
        let prov = PTOpenProvider(&h(printer), 1).map_err(|e| format!("Không đọc được PrintTicket của máy in: {}", e.message()))?;
        let r = (|| -> windows::core::Result<Vec<u8>> {
            let stream = CreateStreamOnHGlobal(windows::Win32::Foundation::HGLOBAL::default(), true)?;
            PTConvertDevModeToPrintTicket(prov, dm.len as u32, dm.ptr() as *const DEVMODEA, kPTJobScope, &stream)?;
            stream.Seek(0, STREAM_SEEK_SET, None)?;
            let mut out = Vec::new();
            let mut buf = vec![0u8; 64 * 1024];
            loop {
                let mut n = 0u32;
                stream.Read(buf.as_mut_ptr() as *mut _, buf.len() as u32, Some(&mut n)).ok()?;
                if n == 0 { break; }
                out.extend_from_slice(&buf[..n as usize]);
            }
            Ok(out)
        })();
        let _ = PTCloseProvider(prov);
        r.map_err(|e| format!("Không tạo được PrintTicket: {}", e.message()))
    }
}

/// In các trang của một nguồn bằng GDI.
fn print_source(job: &Job, mut src: Box<dyn PageSource>, cancel: &dyn Fn() -> bool) -> Result<(usize, Vec<String>), String> {
    let mut warnings = Vec::new();
    let mut dm = build_devmode(job, &mut warnings)?;

    // Hướng trang đầu tiên (chế độ tự động) phải đặt trước khi tạo DC
    let is_text = kind_of(&job.path) == Some(Kind::Text);
    if job.orientation == Orientation::Auto {
        let first_land = if is_text { false } else {
            let (w, h) = src.size_in(0);
            w > h
        };
        set_orientation(&mut dm, first_land);
    }

    unsafe {
        let driver = h("WINSPOOL");
        let name = h(&job.printer);
        let mut hdc = CreateDCW(&driver, &name, PCWSTR::null(), Some(dm.ptr()));
        if hdc.is_invalid() { return Err("Không tạo được kết nối tới máy in".into()); }
        let result = (|| -> Result<usize, String> {
            let count = src.prepare(hdc)?;
            let pages = parse_pages(&job.pages, count)?;
            if pages.is_empty() { return Err("Khoảng trang không có trang nào".into()); }
            let doc_name = h(&job.file_name());
            let di = DOCINFOW {
                cbSize: std::mem::size_of::<DOCINFOW>() as i32,
                lpszDocName: PCWSTR(doc_name.as_ptr()),
                ..Default::default()
            };
            if StartDocW(hdc, &di) <= 0 { return Err("Máy in từ chối lệnh in".into()); }
            let gray = job.color == ColorMode::Gray;
            for &p in &pages {
                if cancel() { let _ = AbortDoc(hdc); return Err("Đã hủy".into()); }
                if job.orientation == Orientation::Auto && !is_text {
                    let (w, hh) = src.size_in(p);
                    let land = w > hh;
                    if land != is_landscape(&mut dm) {
                        set_orientation(&mut dm, land);
                        let r = ResetDCW(hdc, dm.ptr());
                        if !r.is_invalid() { hdc = r; }
                    }
                }
                if StartPage(hdc) <= 0 { let _ = AbortDoc(hdc); return Err("Lỗi khi bắt đầu trang".into()); }
                let dpi = (GetDeviceCaps(hdc, LOGPIXELSX), GetDeviceCaps(hdc, LOGPIXELSY));
                let area = (0, 0, GetDeviceCaps(hdc, HORZRES), GetDeviceCaps(hdc, VERTRES));
                if let Err(e) = src.draw(hdc, p, area, dpi, job.scale, gray) {
                    let _ = EndPage(hdc);
                    let _ = AbortDoc(hdc);
                    return Err(e);
                }
                if EndPage(hdc) <= 0 { let _ = AbortDoc(hdc); return Err("Lỗi khi gửi trang tới máy in".into()); }
            }
            EndDoc(hdc);
            Ok(pages.len())
        })();
        drop(src); // giải phóng font trước khi xoá DC
        let _ = DeleteDC(hdc);
        result.map(|n| (n, warnings))
    }
}

pub struct PreviewPage {
    pub bmp: crate::render::Bitmap,
    pub index: usize,
    pub total: usize,
    pub page_no: usize,
    pub info: String,
}

/// Dựng ảnh xem trước trang thứ `nth` (trong khoảng trang đã chọn), đúng khổ giấy và lề của máy in.
pub fn preview(job: &Job, office: &mut crate::office::Office, nth: usize, max_w: i32, max_h: i32) -> Result<PreviewPage, String> {
    let mut warnings = Vec::new();
    let mut dm = build_devmode(job, &mut warnings)?;
    let mut src = open_source(job, office)?;
    let is_text = kind_of(&job.path) == Some(Kind::Text);
    if job.orientation == Orientation::Auto {
        let land = if is_text { false } else { let (w, h) = src.size_in(0); w > h };
        set_orientation(&mut dm, land);
    }
    unsafe {
        let driver = h("WINSPOOL");
        let name = h(&job.printer);
        let ic = CreateICW(&driver, &name, PCWSTR::null(), Some(dm.ptr()));
        if ic.is_invalid() { return Err("Không đọc được thông tin máy in".into()); }
        let prep = src.prepare(ic).and_then(|count| {
            let pages = parse_pages(&job.pages, count)?;
            if pages.is_empty() { Err("Khoảng trang không có trang nào".to_string()) } else { Ok(pages) }
        });
        let pages = match prep { Ok(p) => p, Err(e) => { let _ = DeleteDC(ic); return Err(e); } };
        let nth = nth.min(pages.len() - 1);
        let p = pages[nth];
        if job.orientation == Orientation::Auto && !is_text {
            let (w, hh) = src.size_in(p);
            set_orientation(&mut dm, w > hh);
        }
        let ic2 = CreateICW(&driver, &name, PCWSTR::null(), Some(dm.ptr()));
        if ic2.is_invalid() { let _ = DeleteDC(ic); return Err("Không đọc được thông tin máy in".into()); }
        let cap = |c| GetDeviceCaps(ic2, c);
        let (pw, ph) = (cap(PHYSICALWIDTH).max(1), cap(PHYSICALHEIGHT).max(1));
        let (ox, oy) = (cap(PHYSICALOFFSETX), cap(PHYSICALOFFSETY));
        let (hr, vr) = (cap(HORZRES), cap(VERTRES));
        let dpi = (cap(LOGPIXELSX).max(1), cap(LOGPIXELSY).max(1));
        let k = (max_w as f32 / pw as f32).min(max_h as f32 / ph as f32);
        let (bw, bh) = (((pw as f32 * k) as i32).max(1), ((ph as f32 * k) as i32).max(1));

        let mem = CreateCompatibleDC(None);
        let mut bi = BITMAPINFO::default();
        bi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
        bi.bmiHeader.biWidth = bw;
        bi.bmiHeader.biHeight = -bh;
        bi.bmiHeader.biPlanes = 1;
        bi.bmiHeader.biBitCount = 32;
        bi.bmiHeader.biCompression = BI_RGB.0;
        let mut bits: *mut core::ffi::c_void = std::ptr::null_mut();
        let dib = match CreateDIBSection(mem, &bi, DIB_RGB_COLORS, &mut bits, None, 0) {
            Ok(d) => d,
            Err(_) => { let _ = DeleteDC(mem); let _ = DeleteDC(ic2); let _ = DeleteDC(ic); return Err("Không đủ bộ nhớ để xem trước".into()); }
        };
        let old = SelectObject(mem, dib);
        let white = CreateSolidBrush(windows::Win32::Foundation::COLORREF(0x00FFFFFF));
        FillRect(mem, &windows::Win32::Foundation::RECT { left: 0, top: 0, right: bw, bottom: bh }, white);
        let _ = DeleteObject(white);
        // Viền vùng in được (lề cứng của máy in)
        let gray = CreateSolidBrush(windows::Win32::Foundation::COLORREF(0x00DDDDDD));
        let r = windows::Win32::Foundation::RECT {
            left: (ox as f32 * k) as i32, top: (oy as f32 * k) as i32,
            right: ((ox + hr) as f32 * k) as i32, bottom: ((oy + vr) as f32 * k) as i32,
        };
        FrameRect(mem, &r, gray);
        let _ = DeleteObject(gray);

        SetGraphicsMode(mem, GM_ADVANCED);
        let xf = XFORM { eM11: k, eM12: 0.0, eM21: 0.0, eM22: k, eDx: ox as f32 * k, eDy: oy as f32 * k };
        let _ = SetWorldTransform(mem, &xf);
        src.set_render_dpi(dpi.0 as f32 * k * 1.5);
        let res = src.draw(mem, p, (0, 0, hr, vr), dpi, job.scale, job.color == ColorMode::Gray);
        let _ = ModifyWorldTransform(mem, None, MWT_IDENTITY);
        let _ = GdiFlush();

        let n = (bw * bh * 4) as usize;
        let mut data = std::slice::from_raw_parts(bits as *const u8, n).to_vec();
        for px in data.chunks_exact_mut(4) { px[3] = 255; }
        SelectObject(mem, old);
        let _ = DeleteObject(dib);
        let _ = DeleteDC(mem);
        drop(src);
        let _ = DeleteDC(ic2);
        let _ = DeleteDC(ic);
        res?;

        let landscape = is_landscape(&mut dm);
        let mm = |px: i32, d: i32| (px as f32 * 25.4 / d as f32).round() as i32;
        let mut info = format!("{} · Giấy {}×{} mm · {} · {}",
            job.printer, mm(pw, dpi.0), mm(ph, dpi.1),
            if landscape { "Ngang" } else { "Dọc" },
            match job.color { ColorMode::Gray => "Đen trắng", ColorMode::Color => "Màu", ColorMode::Default => "Màu theo máy in" });
        if !warnings.is_empty() { info += &format!("  ⚠ {}", warnings.join("; ")); }
        Ok(PreviewPage {
            bmp: crate::render::Bitmap { w: bw as u32, h: bh as u32, data },
            index: nth, total: pages.len(), page_no: p + 1, info,
        })
    }
}
