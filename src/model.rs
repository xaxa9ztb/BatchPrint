use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize, Default)]
pub enum Orientation { #[default] Auto, Portrait, Landscape }
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize, Default)]
pub enum Duplex { #[default] Default, Simplex, LongEdge, ShortEdge }
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize, Default)]
pub enum ColorMode { #[default] Default, Color, Gray }
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize, Default)]
pub enum Scale { #[default] Fit, ShrinkOnly, Actual }
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize, Default)]
pub enum Paper { #[default] Default, A3, A4, A5, B4, B5, Letter, Legal }

pub const ORIENTATIONS: [(Orientation, &str); 3] =
    [(Orientation::Auto, "Tự động"), (Orientation::Portrait, "Dọc"), (Orientation::Landscape, "Ngang")];
pub const DUPLEXES: [(Duplex, &str); 4] = [
    (Duplex::Default, "Theo máy in"),
    (Duplex::Simplex, "Một mặt"),
    (Duplex::LongEdge, "2 mặt - lật cạnh dài"),
    (Duplex::ShortEdge, "2 mặt - lật cạnh ngắn"),
];
pub const COLORS: [(ColorMode, &str); 3] =
    [(ColorMode::Default, "Theo máy in"), (ColorMode::Color, "Màu"), (ColorMode::Gray, "Đen trắng")];
pub const SCALES: [(Scale, &str); 3] =
    [(Scale::Fit, "Vừa trang giấy"), (Scale::ShrinkOnly, "Chỉ thu nhỏ nếu quá khổ"), (Scale::Actual, "Kích thước thực")];
pub const PAPERS: [(Paper, &str); 8] = [
    (Paper::Default, "Theo máy in"), (Paper::A3, "A3"), (Paper::A4, "A4"), (Paper::A5, "A5"),
    (Paper::B4, "B4"), (Paper::B5, "B5"), (Paper::Letter, "Letter"), (Paper::Legal, "Legal"),
];

pub fn label<T: PartialEq + Copy>(table: &[(T, &'static str)], v: T) -> &'static str {
    table.iter().find(|(k, _)| *k == v).map(|(_, s)| *s).unwrap_or("")
}
pub fn index_of<T: PartialEq + Copy>(table: &[(T, &'static str)], v: T) -> usize {
    table.iter().position(|(k, _)| *k == v).unwrap_or(0)
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Job {
    pub path: String,
    pub printer: String,
    pub copies: u32,
    pub paper: Paper,
    pub orientation: Orientation,
    pub duplex: Duplex,
    pub color: ColorMode,
    pub scale: Scale,
    pub pages: String,
    /// DEVMODE lưu từ hộp thoại thuộc tính máy in
    #[serde(default)]
    pub devmode: Option<Vec<u8>>,
    #[serde(default)]
    pub devmode_printer: String,
    /// Tên profile in đang liên kết (đồng bộ khi profile thay đổi)
    #[serde(default)]
    pub profile: String,
    #[serde(skip)]
    pub status: String,
}

impl Job {
    pub fn new(path: String, printer: String) -> Self {
        Job {
            path, printer, copies: 1, paper: Paper::Default, orientation: Orientation::Auto,
            duplex: Duplex::Default, color: ColorMode::Default, scale: Scale::Fit, pages: String::new(),
            devmode: None, devmode_printer: String::new(), profile: String::new(), status: "Chờ in".into(),
        }
    }
    pub fn file_name(&self) -> String {
        Path::new(&self.path).file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default()
    }
    pub fn has_devmode(&self) -> bool {
        self.devmode.is_some() && self.devmode_printer == self.printer
    }
    pub fn copy_settings(&mut self, o: &Job) {
        self.printer = o.printer.clone();
        self.copies = o.copies;
        self.paper = o.paper;
        self.orientation = o.orientation;
        self.duplex = o.duplex;
        self.color = o.color;
        self.scale = o.scale;
        self.devmode = o.devmode.clone();
        self.devmode_printer = o.devmode_printer.clone();
        self.profile = o.profile.clone();
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind { Pdf, Image, Text, Word, Excel, PowerPoint, Xps }

pub fn kind_of(path: &str) -> Option<Kind> {
    let ext = Path::new(path).extension()?.to_string_lossy().to_lowercase();
    Some(match ext.as_str() {
        "pdf" => Kind::Pdf,
        "jpg" | "jpeg" | "png" | "bmp" | "gif" | "tif" | "tiff" => Kind::Image,
        "txt" | "log" | "csv" => Kind::Text,
        "doc" | "docx" | "docm" | "rtf" | "odt" => Kind::Word,
        "xls" | "xlsx" | "xlsm" | "xlsb" | "ods" => Kind::Excel,
        "ppt" | "pptx" | "odp" => Kind::PowerPoint,
        "xps" | "oxps" => Kind::Xps,
        _ => return None,
    })
}

pub fn kind_label(path: &str) -> &'static str {
    match kind_of(path) {
        Some(Kind::Pdf) => "PDF",
        Some(Kind::Image) => "Ảnh",
        Some(Kind::Text) => "Văn bản",
        Some(Kind::Word) => "Word",
        Some(Kind::Excel) => "Excel",
        Some(Kind::PowerPoint) => "PowerPoint",
        Some(Kind::Xps) => "XPS",
        None => "?",
    }
}

pub const OPEN_FILTER: &str = "Tất cả file hỗ trợ(*.pdf;*.jpg;*.jpeg;*.png;*.bmp;*.gif;*.tif;*.tiff;*.txt;*.log;*.csv;*.doc;*.docx;*.docm;*.rtf;*.odt;*.xls;*.xlsx;*.xlsm;*.xlsb;*.ods;*.ppt;*.pptx;*.odp;*.xps;*.oxps)|PDF(*.pdf)|Ảnh(*.jpg;*.jpeg;*.png;*.bmp;*.gif;*.tif;*.tiff)|Word(*.doc;*.docx;*.docm;*.rtf;*.odt)|Excel(*.xls;*.xlsx;*.xlsm;*.xlsb;*.ods)|PowerPoint(*.ppt;*.pptx;*.odp)|Văn bản(*.txt;*.log;*.csv)|Tất cả(*.*)";

/// Phân tích khoảng trang "1-3,5,8-" thành danh sách trang (bắt đầu từ 0). Rỗng = tất cả.
pub fn parse_pages(text: &str, count: usize) -> Result<Vec<usize>, String> {
    let t = text.trim();
    if t.is_empty() {
        return Ok((0..count).collect());
    }
    let mut out = Vec::new();
    for part in t.split(|c| c == ',' || c == ';' || c == ' ').filter(|s| !s.trim().is_empty()) {
        let part = part.trim();
        let num = |s: &str, d: usize| -> Result<usize, String> {
            let s = s.trim();
            if s.is_empty() { Ok(d) } else { s.parse::<usize>().map_err(|_| format!("Trang không hợp lệ: \"{part}\"")) }
        };
        let (mut a, mut b) = match part.find('-') {
            None => { let v = num(part, 0)?; (v, v) }
            Some(i) => (num(&part[..i], 1)?, num(&part[i + 1..], count.max(1))?),
        };
        if a > b { std::mem::swap(&mut a, &mut b); }
        for p in a.max(1)..=b.min(count) {
            out.push(p - 1);
        }
    }
    Ok(out)
}

pub fn pages_valid(text: &str) -> bool {
    parse_pages(text, 100_000).is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ranges() {
        assert_eq!(parse_pages("", 3).unwrap(), vec![0, 1, 2]);
        assert_eq!(parse_pages("1-2,5", 10).unwrap(), vec![0, 1, 4]);
        assert_eq!(parse_pages("8-", 10).unwrap(), vec![7, 8, 9]);
        assert_eq!(parse_pages("-2", 10).unwrap(), vec![0, 1]);
        assert!(parse_pages("a", 10).is_err());
    }
}
