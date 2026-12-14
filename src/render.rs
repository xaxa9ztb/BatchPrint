//! Nguồn trang: PDF (Windows.Data.Pdf), ảnh (WIC), văn bản.

use windows::core::{HSTRING, PCWSTR};
use windows::Win32::Foundation::GENERIC_READ;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Graphics::Imaging::*;
use windows::Win32::System::Com::*;

/// Ảnh BGRA 32-bit, hàng từ trên xuống.
pub struct Bitmap {
    pub w: u32,
    pub h: u32,
    pub data: Vec<u8>,
}

impl Bitmap {
    /// Mã hoá thành file BMP 32-bit (hàng từ dưới lên).
    pub fn to_bmp_file(&self) -> Vec<u8> {
        let row = (self.w * 4) as usize;
        let size = 54 + row * self.h as usize;
        let mut out = Vec::with_capacity(size);
        out.extend_from_slice(b"BM");
        out.extend_from_slice(&(size as u32).to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes());
        out.extend_from_slice(&54u32.to_le_bytes());
        out.extend_from_slice(&40u32.to_le_bytes());
        out.extend_from_slice(&(self.w as i32).to_le_bytes());
        out.extend_from_slice(&(self.h as i32).to_le_bytes());
        out.extend_from_slice(&1u16.to_le_bytes());
        out.extend_from_slice(&32u16.to_le_bytes());
        out.extend_from_slice(&[0u8; 24]);
        for y in (0..self.h as usize).rev() {
            out.extend_from_slice(&self.data[y * row..(y + 1) * row]);
        }
        out
    }
    pub fn to_gray(&mut self) {
        for px in self.data.chunks_exact_mut(4) {
            let y = (px[2] as u32 * 299 + px[1] as u32 * 587 + px[0] as u32 * 114) / 1000;
            px[0] = y as u8; px[1] = y as u8; px[2] = y as u8;
        }
    }
    /// Trộn kênh alpha lên nền trắng (ảnh PNG trong suốt).
    pub fn flatten_alpha(&mut self) {
        for px in self.data.chunks_exact_mut(4) {
            let a = px[3] as u32;
            if a < 255 {
                for c in 0..3 {
                    px[c] = ((px[c] as u32 * a + 255 * (255 - a)) / 255) as u8;
                }
                px[3] = 255;
            }
        }
    }
    pub fn rotate(&self, quarter_turns_cw: u32) -> Bitmap {
        let q = quarter_turns_cw % 4;
        if q == 0 {
            return Bitmap { w: self.w, h: self.h, data: self.data.clone() };
        }
        let (w, h) = (self.w as usize, self.h as usize);
        let (nw, nh) = if q % 2 == 1 { (h, w) } else { (w, h) };
        let mut out = vec![0u8; nw * nh * 4];
        for y in 0..h {
            for x in 0..w {
                let (nx, ny) = match q {
                    1 => (h - 1 - y, x),
                    2 => (w - 1 - x, h - 1 - y),
                    _ => (y, w - 1 - x),
                };
                let s = (y * w + x) * 4;
                let d = (ny * nw + nx) * 4;
                out[d..d + 4].copy_from_slice(&self.data[s..s + 4]);
            }
        }
        Bitmap { w: nw as u32, h: nh as u32, data: out }
    }

    /// Vẽ ảnh vào DC máy in trong hình chữ nhật đích (đơn vị điểm ảnh thiết bị).
    /// Gửi ảnh ở dạng gọn nhất: 8-bit xám nếu ảnh không có màu, ngược lại 24-bit
    /// (ít hơn 4 lần / 25% so với 32-bit) để lệnh in nhỏ và đẩy qua mạng nhanh hơn.
    pub unsafe fn blit(&self, hdc: HDC, x: i32, y: i32, w: i32, h: i32) {
        let gray = self.data.chunks_exact(4).all(|p| p[0] == p[1] && p[1] == p[2]);
        let bpp: usize = if gray { 1 } else { 3 };
        let stride = (self.w as usize * bpp + 3) & !3;
        let mut packed = vec![0u8; stride * self.h as usize];
        for (row, dst) in self.data.chunks_exact(self.w as usize * 4).zip(packed.chunks_exact_mut(stride)) {
            if gray {
                for (p, d) in row.chunks_exact(4).zip(dst.iter_mut()) { *d = p[0]; }
            } else {
                for (p, d) in row.chunks_exact(4).zip(dst.chunks_exact_mut(3)) { d.copy_from_slice(&p[..3]); }
            }
        }
        // BITMAPINFO kèm bảng màu 256 mức xám
        let mut info = vec![0u32; (std::mem::size_of::<BITMAPINFOHEADER>() + 256 * 4) / 4];
        let bi = &mut *(info.as_mut_ptr() as *mut BITMAPINFO);
        bi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
        bi.bmiHeader.biWidth = self.w as i32;
        bi.bmiHeader.biHeight = -(self.h as i32);
        bi.bmiHeader.biPlanes = 1;
        bi.bmiHeader.biBitCount = (bpp * 8) as u16;
        bi.bmiHeader.biCompression = BI_RGB.0;
        if gray {
            bi.bmiHeader.biClrUsed = 256;
            let pal = &mut info[std::mem::size_of::<BITMAPINFOHEADER>() / 4..];
            for (i, c) in pal.iter_mut().enumerate() { let i = i as u32; *c = i << 16 | i << 8 | i; }
        }
        SetStretchBltMode(hdc, HALFTONE);
        let _ = SetBrushOrgEx(hdc, 0, 0, None);
        StretchDIBits(
            hdc, x, y, w, h, 0, 0, self.w as i32, self.h as i32,
            Some(packed.as_ptr() as *const _), info.as_ptr() as *const BITMAPINFO, DIB_RGB_COLORS, SRCCOPY,
        );
    }
}

/// Đọc file BMP (do bộ mã hoá BMP của Windows tạo ra) thành Bitmap.
fn decode_bmp(buf: &[u8]) -> Result<Bitmap, String> {
    let rd32 = |o: usize| i32::from_le_bytes([buf[o], buf[o + 1], buf[o + 2], buf[o + 3]]);
    if buf.len() < 54 || &buf[0..2] != b"BM" {
        return Err("Dữ liệu ảnh trang PDF không hợp lệ".into());
    }
    let off = rd32(10) as usize;
    let w = rd32(18);
    let h = rd32(22);
    let bpp = u16::from_le_bytes([buf[28], buf[29]]) as usize;
    let (aw, ah) = (w.unsigned_abs() as usize, h.unsigned_abs() as usize);
    let stride = (aw * bpp / 8 + 3) & !3;
    if bpp != 32 && bpp != 24 {
        return Err(format!("Định dạng BMP {bpp}-bit chưa hỗ trợ"));
    }
    if buf.len() < off + stride * ah {
        return Err("Dữ liệu ảnh trang PDF bị thiếu".into());
    }
    let mut data = vec![255u8; aw * ah * 4];
    for row in 0..ah {
        let src_row = if h > 0 { ah - 1 - row } else { row };
        let s = &buf[off + src_row * stride..];
        for x in 0..aw {
            let d = (row * aw + x) * 4;
            let p = x * bpp / 8;
            data[d] = s[p];
            data[d + 1] = s[p + 1];
            data[d + 2] = s[p + 2];
            data[d + 3] = 255;
        }
    }
    Ok(Bitmap { w: aw as u32, h: ah as u32, data })
}

pub trait PageSource {
    /// Chuẩn bị (văn bản cần DC để chia trang). Trả về số trang.
    fn prepare(&mut self, hdc: HDC) -> Result<usize, String>;
    /// Kích thước trang gốc (inch), dùng để chọn hướng tự động và in kích thước thực.
    fn size_in(&mut self, index: usize) -> (f32, f32);
    /// Vẽ trang vào vùng in `area` (x, y, w, h điểm ảnh thiết bị), `dpi` của máy in.
    fn draw(&mut self, hdc: HDC, index: usize, area: (i32, i32, i32, i32), dpi: (i32, i32), scale: crate::model::Scale, gray: bool) -> Result<(), String>;
    /// Độ phân giải dựng ảnh (chỉ PDF dùng), giảm khi xem trước cho nhanh.
    fn set_render_dpi(&mut self, _dpi: f32) {}
}

/// Tính vị trí đặt nội dung theo chế độ co giãn.
pub fn place(content_in: (f32, f32), area: (i32, i32, i32, i32), dpi: (i32, i32), scale: crate::model::Scale) -> (i32, i32, i32, i32) {
    use crate::model::Scale;
    let cw = content_in.0 * dpi.0 as f32;
    let ch = content_in.1 * dpi.1 as f32;
    if cw <= 0.0 || ch <= 0.0 {
        return area;
    }
    let fit = (area.2 as f32 / cw).min(area.3 as f32 / ch);
    let s = match scale {
        Scale::Fit => fit,
        Scale::ShrinkOnly => fit.min(1.0),
        Scale::Actual => 1.0,
    };
    let (w, h) = (cw * s, ch * s);
    (area.0 + ((area.2 as f32 - w) / 2.0) as i32, area.1 + ((area.3 as f32 - h) / 2.0) as i32, w as i32, h as i32)
}

// ------------------------------------------------------------------ PDF

pub struct PdfSource {
    doc: windows::Data::Pdf::PdfDocument,
    pub render_dpi: f32,
}

fn werr(e: windows::core::Error) -> String {
    let m = e.message().to_string();
    if m.trim().is_empty() { format!("mã lỗi 0x{:08X}", e.code().0) } else { m.trim().to_string() }
}

impl PdfSource {
    pub fn open(path: &str) -> Result<Self, String> {
        use windows::Data::Pdf::PdfDocument;
        use windows::Storage::StorageFile;
        let full = std::fs::canonicalize(path).map_err(|e| e.to_string())?;
        let mut p = full.to_string_lossy().into_owned();
        if let Some(s) = p.strip_prefix(r"\\?\UNC\") { p = format!(r"\\{s}"); }
        else if let Some(s) = p.strip_prefix(r"\\?\") { p = s.to_string(); }
        let file = StorageFile::GetFileFromPathAsync(&HSTRING::from(p.as_str()))
            .and_then(|op| op.get())
            .map_err(|e| format!("Không mở được file: {}", werr(e)))?;
        let doc = PdfDocument::LoadFromFileAsync(&file).and_then(|op| op.get()).map_err(|e| {
            if e.code().0 as u32 == 0x8007052B { "File PDF có mật khẩu, không mở được.".to_string() }
            else { format!("Không đọc được PDF: {}", werr(e)) }
        })?;
        Ok(PdfSource { doc, render_dpi: 300.0 })
    }

    fn render(&self, index: usize, w: u32, h: u32) -> Result<Bitmap, String> {
        use windows::Data::Pdf::PdfPageRenderOptions;
        use windows::Graphics::Imaging::BitmapEncoder;
        use windows::Storage::Streams::{DataReader, InMemoryRandomAccessStream};
        let r = (|| -> windows::core::Result<Vec<u8>> {
            let page = self.doc.GetPage(index as u32)?;
            let opts = PdfPageRenderOptions::new()?;
            opts.SetDestinationWidth(w)?;
            opts.SetDestinationHeight(h)?;
            opts.SetBitmapEncoderId(BitmapEncoder::BmpEncoderId()?)?;
            let stream = InMemoryRandomAccessStream::new()?;
            page.RenderWithOptionsToStreamAsync(&stream, &opts)?.get()?;
            let size = stream.Size()? as u32;
            let input = stream.GetInputStreamAt(0)?;
            let reader = DataReader::CreateDataReader(&input)?;
            reader.LoadAsync(size)?.get()?;
            let mut buf = vec![0u8; size as usize];
            reader.ReadBytes(&mut buf)?;
            Ok(buf)
        })();
        let buf = r.map_err(|e| format!("Lỗi dựng trang PDF: {}", werr(e)))?;
        decode_bmp(&buf)
    }
}

impl PageSource for PdfSource {
    fn set_render_dpi(&mut self, dpi: f32) { self.render_dpi = dpi.max(30.0); }
    fn prepare(&mut self, _hdc: HDC) -> Result<usize, String> {
        Ok(self.doc.PageCount().map_err(werr)? as usize)
    }
    fn size_in(&mut self, index: usize) -> (f32, f32) {
        self.doc.GetPage(index as u32).and_then(|p| p.Size())
            .map(|s| (s.Width / 96.0, s.Height / 96.0))
            .unwrap_or((8.27, 11.69))
    }
    fn draw(&mut self, hdc: HDC, index: usize, area: (i32, i32, i32, i32), dpi: (i32, i32), scale: crate::model::Scale, gray: bool) -> Result<(), String> {
        let size = self.size_in(index);
        let dest = place(size, area, dpi, scale);
        let k = (self.render_dpi / dpi.0 as f32).min(1.0);
        let mut w = ((dest.2 as f32 * k) as u32).max(1);
        let mut h = ((dest.3 as f32 * k) as u32).max(1);
        let max_side = 7000u32;
        if w > max_side || h > max_side {
            let f = max_side as f32 / w.max(h) as f32;
            w = (w as f32 * f) as u32;
            h = (h as f32 * f) as u32;
        }
        let mut bmp = self.render(index, w, h)?;
        if gray { bmp.to_gray(); }
        unsafe { bmp.blit(hdc, dest.0, dest.1, dest.2, dest.3) };
        Ok(())
    }
}

// ------------------------------------------------------------------ Ảnh (WIC)

pub struct ImageSource {
    frames: Vec<(Bitmap, f32, f32)>, // ảnh, dpi x, dpi y
}

impl ImageSource {
    pub fn open(path: &str) -> Result<Self, String> {
        unsafe { Self::open_wic(path) }.map_err(|e| format!("Không đọc được ảnh: {}", werr(e)))
    }

    unsafe fn open_wic(path: &str) -> windows::core::Result<Self> {
        let factory: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
        let decoder = factory.CreateDecoderFromFilename(
            &HSTRING::from(path), None, GENERIC_READ, WICDecodeMetadataCacheOnDemand)?;
        let count = decoder.GetFrameCount()?;
        let mut frames = Vec::new();
        for i in 0..count {
            let frame = decoder.GetFrame(i)?;
            let conv = factory.CreateFormatConverter()?;
            conv.Initialize(&frame, &GUID_WICPixelFormat32bppBGRA, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeCustom)?;
            let (mut w, mut h) = (0u32, 0u32);
            conv.GetSize(&mut w, &mut h)?;
            let mut data = vec![0u8; (w as usize) * (h as usize) * 4];
            conv.CopyPixels(std::ptr::null(), w * 4, &mut data)?;
            let (mut dx, mut dy) = (96.0f64, 96.0f64);
            let _ = frame.GetResolution(&mut dx, &mut dy);
            let mut bmp = Bitmap { w, h, data };
            bmp.flatten_alpha();
            let (mut dx, mut dy) = (if dx > 1.0 { dx as f32 } else { 96.0 }, if dy > 1.0 { dy as f32 } else { 96.0 });
            // Xoay ảnh theo EXIF (ảnh chụp điện thoại)
            let turns = exif_turns(&frame);
            if turns != 0 {
                bmp = bmp.rotate(turns);
                if turns % 2 == 1 { std::mem::swap(&mut dx, &mut dy); }
            }
            frames.push((bmp, dx, dy));
        }
        Ok(ImageSource { frames })
    }
}

unsafe fn exif_turns(frame: &IWICBitmapFrameDecode) -> u32 {
    let Ok(reader) = frame.GetMetadataQueryReader() else { return 0 };
    for q in ["/app1/ifd/{ushort=274}", "/ifd/{ushort=274}"] {
        let mut pv = windows::core::PROPVARIANT::default();
        let name = HSTRING::from(q);
        if reader.GetMetadataByName(PCWSTR(name.as_ptr()), &mut pv).is_ok() {
            if let Ok(v) = u16::try_from(&pv) {
                return match v { 3 => 2, 6 => 1, 8 => 3, _ => 0 };
            }
        }
    }
    0
}

impl PageSource for ImageSource {
    fn prepare(&mut self, _hdc: HDC) -> Result<usize, String> { Ok(self.frames.len()) }
    fn size_in(&mut self, index: usize) -> (f32, f32) {
        let (b, dx, dy) = &self.frames[index];
        (b.w as f32 / dx, b.h as f32 / dy)
    }
    fn draw(&mut self, hdc: HDC, index: usize, area: (i32, i32, i32, i32), dpi: (i32, i32), scale: crate::model::Scale, gray: bool) -> Result<(), String> {
        let size = self.size_in(index);
        let dest = place(size, area, dpi, scale);
        let (b, _, _) = &mut self.frames[index];
        if gray {
            let mut g = Bitmap { w: b.w, h: b.h, data: b.data.clone() };
            g.to_gray();
            unsafe { g.blit(hdc, dest.0, dest.1, dest.2, dest.3) };
        } else {
            unsafe { b.blit(hdc, dest.0, dest.1, dest.2, dest.3) };
        }
        Ok(())
    }
}

// ------------------------------------------------------------------ Văn bản

pub struct TextSource {
    lines: Vec<String>,
    pages: Vec<(usize, usize)>, // [đầu, cuối) theo dòng đã ngắt
    wrapped: Vec<String>,
    font: HFONT,
    line_h: i32,
}

impl TextSource {
    pub fn open(path: &str) -> Result<Self, String> {
        let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
        let text = decode_text(&bytes);
        let lines = text.replace("\r\n", "\n").replace('\t', "    ").split('\n').map(|s| s.to_string()).collect();
        Ok(TextSource { lines, pages: vec![], wrapped: vec![], font: HFONT::default(), line_h: 0 })
    }
}

fn decode_text(bytes: &[u8]) -> String {
    if bytes.len() >= 2 && bytes[0] == 0xFF && bytes[1] == 0xFE {
        let u: Vec<u16> = bytes[2..].chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
        return String::from_utf16_lossy(&u);
    }
    let b = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes);
    match std::str::from_utf8(b) {
        Ok(s) => s.to_string(),
        Err(_) => unsafe {
            // Windows-1258 (tiếng Việt)
            use windows::Win32::Globalization::{MultiByteToWideChar, MULTI_BYTE_TO_WIDE_CHAR_FLAGS};
            let n = MultiByteToWideChar(1258, MULTI_BYTE_TO_WIDE_CHAR_FLAGS(0), b, None);
            let mut w = vec![0u16; n.max(0) as usize];
            MultiByteToWideChar(1258, MULTI_BYTE_TO_WIDE_CHAR_FLAGS(0), b, Some(&mut w));
            String::from_utf16_lossy(&w)
        },
    }
}

fn wide(s: &str) -> Vec<u16> { s.encode_utf16().collect() }

impl PageSource for TextSource {
    fn prepare(&mut self, hdc: HDC) -> Result<usize, String> {
        unsafe {
            let dpi_y = GetDeviceCaps(hdc, LOGPIXELSY);
            let dpi_x = GetDeviceCaps(hdc, LOGPIXELSX);
            let face = HSTRING::from("Consolas");
            self.font = CreateFontW(-(10 * dpi_y / 72), 0, 0, 0, 400, 0, 0, 0, DEFAULT_CHARSET.0 as u32, 0, 0, 0, 0, PCWSTR(face.as_ptr()));
            let old = SelectObject(hdc, self.font);
            let mut tm = TEXTMETRICW::default();
            let _ = GetTextMetricsW(hdc, &mut tm);
            self.line_h = tm.tmHeight + tm.tmExternalLeading;
            let margin_x = dpi_x * 4 / 10;
            let margin_y = dpi_y * 4 / 10;
            let width = GetDeviceCaps(hdc, HORZRES) - 2 * margin_x;
            let height = GetDeviceCaps(hdc, VERTRES) - 2 * margin_y;
            let lines_per_page = (height / self.line_h.max(1)).max(1) as usize;
            self.wrapped.clear();
            for line in &self.lines {
                let w: Vec<u16> = wide(line);
                if w.is_empty() { self.wrapped.push(String::new()); continue; }
                let mut start = 0usize;
                while start < w.len() {
                    let mut fit = 0i32;
                    let mut sz = windows::Win32::Foundation::SIZE::default();
                    let rest = &w[start..];
                    let _ = GetTextExtentExPointW(hdc, PCWSTR(rest.as_ptr()), rest.len() as i32, width, Some(&mut fit), None, &mut sz);
                    let mut take = (fit.max(1) as usize).min(w.len() - start);
                    // ngắt ở khoảng trắng nếu có thể
                    if start + take < w.len() {
                        if let Some(sp) = w[start..start + take].iter().rposition(|&c| c == b' ' as u16) {
                            if sp > 0 { take = sp + 1; }
                        }
                    }
                    self.wrapped.push(String::from_utf16_lossy(&w[start..start + take]));
                    start += take;
                }
            }
            SelectObject(hdc, old);
            self.pages.clear();
            let mut i = 0;
            while i < self.wrapped.len() {
                let e = (i + lines_per_page).min(self.wrapped.len());
                self.pages.push((i, e));
                i = e;
            }
            if self.pages.is_empty() { self.pages.push((0, 0)); }
            Ok(self.pages.len())
        }
    }
    fn size_in(&mut self, _index: usize) -> (f32, f32) { (8.27, 11.69) }
    fn draw(&mut self, hdc: HDC, index: usize, area: (i32, i32, i32, i32), dpi: (i32, i32), _s: crate::model::Scale, _g: bool) -> Result<(), String> {
        unsafe {
            let old = SelectObject(hdc, self.font);
            SetBkMode(hdc, TRANSPARENT);
            SetTextColor(hdc, windows::Win32::Foundation::COLORREF(0));
            let (a, b) = self.pages[index];
            let x = area.0 + dpi.0 * 4 / 10;
            let mut y = area.1 + dpi.1 * 4 / 10;
            for line in &self.wrapped[a..b] {
                let w = wide(line.trim_end());
                let _ = TextOutW(hdc, x, y, &w);
                y += self.line_h;
            }
            SelectObject(hdc, old);
        }
        Ok(())
    }
}

impl Drop for TextSource {
    fn drop(&mut self) {
        if !self.font.is_invalid() {
            unsafe { let _ = DeleteObject(self.font); }
        }
    }
}
