//! Chuyển Word/Excel/PowerPoint sang XPS (để in dạng vector) hoặc PDF (xem trước, in theo khoảng trang).
//!
//! Dùng Microsoft Office qua MỘT tiến trình PowerShell + COM chạy suốt đợt in: Word/Excel/PowerPoint
//! chỉ khởi động một lần rồi dùng lại cho mọi file (trước đây mỗi file phải mở PowerShell và Office mới).
//! Nếu không có Office thì dùng LibreOffice (chỉ ra PDF).

use crate::model::Kind;
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

pub fn temp_dir() -> PathBuf {
    std::env::temp_dir().join("BatchPrint")
}

pub fn cleanup() {
    let _ = std::fs::remove_dir_all(temp_dir());
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Format { Pdf, Xps }

/// Hướng trang của tài liệu Office (để in XPS đúng chiều khi chọn hướng "Tự động").
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Orient { Portrait, Landscape, Mixed }

#[derive(Clone, Debug)]
pub struct Converted {
    pub path: String,
    pub orient: Orient,
}

#[derive(Default)]
pub struct Office {
    cache: HashMap<(String, Format), Converted>,
    session: Option<Session>,
    /// Office không dùng được (lỗi khởi động) — lần sau đi thẳng sang LibreOffice
    ms_failed: bool,
}

fn unique(ext: &str) -> PathBuf {
    use std::sync::atomic::{AtomicU32, Ordering};
    use std::time::{SystemTime, UNIX_EPOCH};
    static SEQ: AtomicU32 = AtomicU32::new(0);
    let n = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    let s = SEQ.fetch_add(1, Ordering::Relaxed);
    temp_dir().join(format!("{n:x}-{s}{ext}"))
}

fn full_path(path: &str) -> String {
    std::fs::canonicalize(path).map(|p| {
        let s = p.to_string_lossy().into_owned();
        if let Some(r) = s.strip_prefix(r"\\?\UNC\") { format!(r"\\{r}") }
        else { s.strip_prefix(r"\\?\").unwrap_or(&s).to_string() }
    }).unwrap_or_else(|_| path.to_string())
}

impl Office {
    pub fn to_pdf(&mut self, path: &str, kind: Kind) -> Result<String, String> {
        self.convert(path, kind, Format::Pdf).map(|c| c.path)
    }

    /// XPS chỉ tạo được bằng Microsoft Office. Lỗi => người gọi tự quay về đường PDF.
    pub fn to_xps(&mut self, path: &str, kind: Kind) -> Result<Converted, String> {
        self.convert(path, kind, Format::Xps)
    }

    fn convert(&mut self, path: &str, kind: Kind, fmt: Format) -> Result<Converted, String> {
        let stamp = std::fs::metadata(path).and_then(|m| m.modified()).map(|t| format!("{t:?}")).unwrap_or_default();
        let key = (format!("{path}|{stamp}"), fmt);
        if let Some(c) = self.cache.get(&key) {
            if Path::new(&c.path).exists() { return Ok(c.clone()); }
        }
        std::fs::create_dir_all(temp_dir()).map_err(|e| e.to_string())?;
        let full = full_path(path);
        let out = unique(if fmt == Format::Pdf { ".pdf" } else { ".xps" });

        let ms = if self.ms_failed { Err(None) } else { self.ms_office(&full, &out, kind, fmt) };
        let result = match ms {
            Ok(orient) if out.exists() => Ok(Converted { path: out.to_string_lossy().into_owned(), orient }),
            other => {
                let ms_err = match other { Err(e) => e, Ok(_) => None };
                if fmt == Format::Xps {
                    Err(ms_err.unwrap_or_else(|| "Không có Microsoft Office".into()))
                } else {
                    match find_libreoffice() {
                        Some(lo) => libreoffice(&lo, &full).map(|p| Converted { path: p, orient: Orient::Mixed }),
                        None => Err(match ms_err {
                            Some(e) => format!("Lỗi Microsoft Office: {e}"),
                            None => "Cần Microsoft Office hoặc LibreOffice để in file này".into(),
                        }),
                    }
                }
            }
        };
        if let Ok(c) = &result { self.cache.insert(key, c.clone()); }
        result
    }

    /// Err(None): không có Office; Err(Some(msg)): Office báo lỗi với file này.
    fn ms_office(&mut self, input: &str, out: &Path, kind: Kind, fmt: Format) -> Result<Orient, Option<String>> {
        let app = match kind { Kind::Word => "W", Kind::Excel => "X", Kind::PowerPoint => "P", _ => return Err(Some("không phải file Office".into())) };
        let f = if fmt == Format::Pdf { "pdf" } else { "xps" };
        for attempt in 0..2 {
            if self.session.is_none() {
                match Session::start() {
                    Ok(s) => self.session = Some(s),
                    Err(e) => { self.ms_failed = true; return Err(Some(e)); }
                }
            }
            let s = self.session.as_mut().unwrap();
            match s.request(&[app, f, input, &out.to_string_lossy()]) {
                Ok(reply) => {
                    if let Some(rest) = reply.strip_prefix("OK") {
                        return Ok(match rest.trim() { "L" => Orient::Landscape, "M" => Orient::Mixed, _ => Orient::Portrait });
                    }
                    let msg = reply.strip_prefix("ERR ").map(decode).unwrap_or(reply);
                    if msg.contains("NOAPP") {
                        return Err(None);
                    }
                    return Err(Some(msg));
                }
                Err(e) => {
                    // Tiến trình PowerShell/Office bị tắt giữa chừng: khởi động lại một lần
                    self.session = None;
                    if attempt == 1 { return Err(Some(e)); }
                }
            }
        }
        Err(None)
    }
}

fn encode(s: &str) -> String { b64(s.as_bytes()) }
fn decode(s: &str) -> String { String::from_utf8_lossy(&unb64(s.trim())).into_owned() }

const B64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
fn b64(data: &[u8]) -> String {
    let mut out = String::with_capacity((data.len() + 2) / 3 * 4);
    for c in data.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        for i in 0..4 {
            if i <= c.len() { out.push(B64[(n >> (18 - 6 * i) & 63) as usize] as char); } else { out.push('='); }
        }
    }
    out
}
fn unb64(s: &str) -> Vec<u8> {
    let mut out = Vec::new();
    let (mut acc, mut bits) = (0u32, 0);
    for ch in s.bytes() {
        let v = match B64.iter().position(|&b| b == ch) { Some(v) => v as u32, None => continue };
        acc = acc << 6 | v;
        bits += 6;
        if bits >= 8 { bits -= 8; out.push((acc >> bits) as u8); }
    }
    out
}

/// Script PowerShell chạy suốt phiên: đọc từng dòng lệnh (các trường base64 cách nhau bằng tab),
/// trả lời "OK <P|L|M>" hoặc "ERR <base64 thông báo>". Ứng dụng Office được giữ lại giữa các file.
const SCRIPT: &str = r#"
$ErrorActionPreference = 'Stop'
function D($s) { [Text.Encoding]::UTF8.GetString([Convert]::FromBase64String($s)) }
function E($s) { [Convert]::ToBase64String([Text.Encoding]::UTF8.GetBytes([string]$s)) }
$apps = @{}
function App($k) {
  $a = $apps[$k]
  if ($a) { try { $null = $a.Name; return $a } catch { $apps.Remove($k) } }
  $prog = @{ W = 'Word.Application'; X = 'Excel.Application'; P = 'PowerPoint.Application' }[$k]
  try { $a = New-Object -ComObject $prog } catch { throw "NOAPP $prog" }
  if ($k -eq 'W') { $a.Visible = $false; $a.DisplayAlerts = 0 }
  if ($k -eq 'X') { $a.Visible = $false; $a.DisplayAlerts = $false }
  $apps[$k] = $a
  return $a
}
function Orient($list) {
  $l = @($list | Where-Object { $_ }).Count; $p = @($list | Where-Object { -not $_ }).Count
  if ($l -and $p) { 'M' } elseif ($l) { 'L' } else { 'P' }
}
try {
  while ($true) {
    $line = [Console]::In.ReadLine()
    if ($line -eq $null -or $line -eq 'QUIT') { break }
    try {
      $f = $line.Split("`t")
      $k = D $f[0]; $fmt = D $f[1]; $in = D $f[2]; $out = D $f[3]
      $o = 'P'
      if ($k -eq 'T') {
        [IO.File]::WriteAllText($out, $in)
      } elseif ($k -eq 'W') {
        $a = App 'W'
        $d = $a.Documents.Open($in, $false, $true, $false)
        try {
          $o = Orient @($d.Sections | ForEach-Object { $_.PageSetup.Orientation -eq 1 })
          $d.ExportAsFixedFormat($out, $(if ($fmt -eq 'xps') { 18 } else { 17 }))
        } finally { $d.Close($false) }
      } elseif ($k -eq 'X') {
        $a = App 'X'
        $b = $a.Workbooks.Open($in, 0, $true)
        try {
          try { $o = Orient @($b.Worksheets | ForEach-Object { $_.PageSetup.Orientation -eq 2 }) } catch { $o = 'M' }
          $b.ExportAsFixedFormat($(if ($fmt -eq 'xps') { 1 } else { 0 }), $out)
        } finally { $b.Close($false) }
      } elseif ($k -eq 'P') {
        $a = App 'P'
        $p = $a.Presentations.Open($in, -1, 0, 0)
        try {
          $o = $(if ($p.PageSetup.SlideWidth -gt $p.PageSetup.SlideHeight) { 'L' } else { 'P' })
          $p.SaveAs($out, $(if ($fmt -eq 'xps') { 33 } else { 32 }))
        } finally { $p.Close() }
      }
      [Console]::Out.WriteLine("OK $o")
    } catch {
      [Console]::Out.WriteLine('ERR ' + (E $_.Exception.Message))
    }
    [Console]::Out.Flush()
  }
} finally {
  foreach ($a in $apps.Values) { try { $a.Quit() } catch {} }
}
"#;

struct Session {
    child: Child,
    stdin: ChildStdin,
    stdout: BufReader<ChildStdout>,
}

impl Session {
    fn start() -> Result<Session, String> {
        let utf16: Vec<u8> = SCRIPT.encode_utf16().flat_map(|u| u.to_le_bytes()).collect();
        let mut child = Command::new("powershell.exe")
            .args(["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-EncodedCommand", &b64(&utf16)])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()
            .map_err(|e| format!("Không chạy được PowerShell: {e}"))?;
        let stdin = child.stdin.take().ok_or("PowerShell không có stdin")?;
        let stdout = BufReader::new(child.stdout.take().ok_or("PowerShell không có stdout")?);
        Ok(Session { child, stdin, stdout })
    }

    fn request(&mut self, fields: &[&str]) -> Result<String, String> {
        let line = fields.iter().map(|f| encode(f)).collect::<Vec<_>>().join("\t");
        self.stdin.write_all(format!("{line}\r\n").as_bytes())
            .and_then(|_| self.stdin.flush())
            .map_err(|e| format!("Mất kết nối với Office: {e}"))?;
        let mut reply = String::new();
        loop {
            reply.clear();
            let n = self.stdout.read_line(&mut reply).map_err(|e| format!("Mất kết nối với Office: {e}"))?;
            if n == 0 { return Err("Office bị tắt giữa chừng".into()); }
            let r = reply.trim();
            if r.starts_with("OK") || r.starts_with("ERR") { return Ok(r.to_string()); }
        }
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        let _ = self.stdin.write_all(b"QUIT\r\n");
        let _ = self.stdin.flush();
        // Chờ PowerShell đóng Office (tối đa ~15 giây) rồi mới buộc tắt
        for _ in 0..150 {
            if let Ok(Some(_)) = self.child.try_wait() { return; }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        let _ = self.child.kill();
    }
}

/// Tự kiểm tra kênh PowerShell (không cần Office): ghi nội dung tiếng Việt ra file qua phiên.
pub fn self_test(out: &Path) -> Result<(), String> {
    let mut s = Session::start()?;
    let text = "Kiểm tra phiên PowerShell — tiếng Việt có dấu";
    for i in 0..3 {
        let r = s.request(&["T", "pdf", text, &out.to_string_lossy()])?;
        if !r.starts_with("OK") { return Err(format!("lần {i}: {r}")); }
    }
    let got = std::fs::read_to_string(out).map_err(|e| e.to_string())?;
    if got != text { return Err(format!("nội dung sai: {got}")); }
    Ok(())
}

pub fn find_libreoffice() -> Option<PathBuf> {
    let mut c: Vec<PathBuf> = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            c.push(dir.join(r"LibreOfficePortable\App\libreoffice\program\soffice.exe"));
            c.push(dir.join(r"LibreOffice\program\soffice.exe"));
        }
    }
    for var in ["ProgramFiles", "ProgramFiles(x86)", "ProgramW6432"] {
        if let Ok(pf) = std::env::var(var) {
            c.push(Path::new(&pf).join(r"LibreOffice\program\soffice.exe"));
        }
    }
    c.into_iter().find(|p| p.exists())
}

fn libreoffice(soffice: &Path, input: &str) -> Result<String, String> {
    let out_dir = unique("");
    std::fs::create_dir_all(&out_dir).map_err(|e| e.to_string())?;
    let profile = temp_dir().join("lo-profile");
    let profile_url = format!("file:///{}", profile.to_string_lossy().replace('\\', "/"));
    let status = Command::new(soffice)
        .arg(format!("-env:UserInstallation={profile_url}"))
        .args(["--headless", "--norestore", "--convert-to", "pdf", "--outdir"])
        .arg(&out_dir)
        .arg(input)
        .creation_flags(CREATE_NO_WINDOW)
        .status()
        .map_err(|e| format!("Không chạy được LibreOffice: {e}"))?;
    let _ = status;
    std::fs::read_dir(&out_dir).ok()
        .and_then(|rd| rd.filter_map(|e| e.ok()).map(|e| e.path())
            .find(|p| p.extension().map(|x| x.eq_ignore_ascii_case("pdf")).unwrap_or(false)))
        .map(|p| p.to_string_lossy().into_owned())
        .ok_or_else(|| "LibreOffice không chuyển được file sang PDF".into())
}

#[cfg(test)]
mod tests {
    #[test]
    fn base64() {
        for s in ["", "a", "ab", "abc", "Tiếng Việt\tC:\\a b\\c.docx"] {
            assert_eq!(super::decode(&super::encode(s)), s);
        }
        assert_eq!(super::b64(b"Man"), "TWFu");
        assert_eq!(super::b64(b"Ma"), "TWE=");
    }
}
