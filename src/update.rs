//! Kiểm tra và cài bản cập nhật từ GitHub Releases (dùng WinHTTP có sẵn của Windows).

use serde::Deserialize;
use std::ffi::c_void;
use windows::core::{HSTRING, PCWSTR};
use windows::Win32::Networking::WinHttp::*;

pub const REPO: &str = "xaxa9ztb/BatchPrint";
pub const CURRENT: &str = env!("CARGO_PKG_VERSION");

#[derive(Deserialize, Clone, Debug)]
pub struct Asset {
    pub name: String,
    pub url: String,
    pub browser_download_url: String,
}

#[derive(Deserialize, Clone, Debug)]
pub struct Release {
    pub tag_name: String,
    #[serde(default)]
    pub body: Option<String>,
    #[serde(default)]
    #[allow(dead_code)]
    pub html_url: String,
    #[serde(default)]
    pub assets: Vec<Asset>,
}

impl Release {
    pub fn version(&self) -> String {
        self.tag_name.trim_start_matches(['v', 'V']).to_string()
    }
    pub fn exe_asset(&self) -> Option<&Asset> {
        self.assets.iter().find(|a| a.name.eq_ignore_ascii_case("BatchPrint.exe"))
            .or_else(|| self.assets.iter().find(|a| a.name.to_lowercase().ends_with(".exe")))
    }
}

fn parse_ver(s: &str) -> Vec<u32> {
    s.trim_start_matches(['v', 'V']).split(['.', '-']).take(3).map(|p| p.parse().unwrap_or(0)).collect()
}

pub fn is_newer(remote: &str, current: &str) -> bool {
    parse_ver(remote) > parse_ver(current)
}

struct Handle(*mut c_void);
impl Drop for Handle {
    fn drop(&mut self) {
        if !self.0.is_null() { unsafe { let _ = WinHttpCloseHandle(self.0); } }
    }
}

fn wz(s: &str) -> HSTRING { HSTRING::from(s) }

/// GET qua HTTPS. Trả về (mã trạng thái, nội dung).
pub fn http_get(url: &str, headers: &[(&str, &str)]) -> Result<(u32, Vec<u8>), String> {
    let rest = url.strip_prefix("https://").ok_or("Chỉ hỗ trợ https")?;
    let (host, path) = match rest.find('/') { Some(i) => (&rest[..i], &rest[i..]), None => (rest, "/") };
    unsafe {
        let agent = wz(&format!("BatchPrint/{CURRENT}"));
        let session = Handle(WinHttpOpen(&agent, WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, PCWSTR::null(), PCWSTR::null(), 0));
        if session.0.is_null() { return Err("Không khởi tạo được kết nối mạng".into()); }
        let _ = WinHttpSetTimeouts(session.0, 15000, 15000, 30000, 60000);
        let conn = Handle(WinHttpConnect(session.0, &wz(host), 443, 0));
        if conn.0.is_null() { return Err(format!("Không kết nối được {host}")); }
        let req = Handle(WinHttpOpenRequest(conn.0, &wz("GET"), &wz(path), PCWSTR::null(), PCWSTR::null(), std::ptr::null(), WINHTTP_FLAG_SECURE));
        if req.0.is_null() { return Err("Không tạo được yêu cầu mạng".into()); }
        let mut hdr = String::new();
        for (k, v) in headers { hdr.push_str(&format!("{k}: {v}\r\n")); }
        let hdr_w: Vec<u16> = hdr.encode_utf16().collect();
        WinHttpSendRequest(req.0, if hdr_w.is_empty() { None } else { Some(&hdr_w) }, None, 0, 0, 0)
            .map_err(|_| "Không có kết nối Internet hoặc bị chặn".to_string())?;
        WinHttpReceiveResponse(req.0, std::ptr::null_mut()).map_err(|_| "Máy chủ không phản hồi".to_string())?;
        let mut status: u32 = 0;
        let mut len = 4u32;
        let mut idx = 0u32;
        let _ = WinHttpQueryHeaders(req.0, WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER, PCWSTR::null(),
            Some(&mut status as *mut u32 as *mut c_void), &mut len, &mut idx);
        let mut body = Vec::new();
        loop {
            let mut avail = 0u32;
            if WinHttpQueryDataAvailable(req.0, &mut avail).is_err() { return Err("Lỗi khi tải dữ liệu".into()); }
            if avail == 0 { break; }
            let start = body.len();
            body.resize(start + avail as usize, 0);
            let mut read = 0u32;
            if WinHttpReadData(req.0, body[start..].as_mut_ptr() as *mut c_void, avail, &mut read).is_err() {
                return Err("Lỗi khi tải dữ liệu".into());
            }
            body.truncate(start + read as usize);
            if read == 0 { break; }
        }
        Ok((status, body))
    }
}

pub fn latest(token: &str) -> Result<Release, String> {
    let url = format!("https://api.github.com/repos/{REPO}/releases/latest");
    let auth = format!("Bearer {token}");
    let mut h = vec![("Accept", "application/vnd.github+json")];
    if !token.is_empty() { h.push(("Authorization", auth.as_str())); }
    let (status, body) = http_get(&url, &h)?;
    match status {
        200 => serde_json::from_slice(&body).map_err(|e| format!("Dữ liệu phiên bản không hợp lệ: {e}")),
        404 => Err("Không đọc được trang phát hành (repo đang để riêng tư hoặc chưa có bản phát hành). \
                    Nếu repo riêng tư, hãy điền github_token trong file BatchPrint.json cạnh file exe.".into()),
        403 | 429 => Err("GitHub tạm thời giới hạn số lần kiểm tra, hãy thử lại sau.".into()),
        s => Err(format!("GitHub trả về mã lỗi {s}")),
    }
}

/// Tải exe mới về cạnh exe hiện tại. Trả về đường dẫn file tạm.
pub fn download(asset: &Asset, token: &str) -> Result<std::path::PathBuf, String> {
    let auth = format!("Bearer {token}");
    let (status, body) = if token.is_empty() {
        http_get(&asset.browser_download_url, &[])?
    } else {
        http_get(&asset.url, &[("Accept", "application/octet-stream"), ("Authorization", auth.as_str())])?
    };
    if status != 200 { return Err(format!("Tải bản cập nhật thất bại (mã {status})")); }
    if body.len() < 100_000 || &body[0..2] != b"MZ" { return Err("File tải về không phải chương trình hợp lệ".into()); }
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let new = exe.with_file_name("BatchPrint.new.exe");
    std::fs::write(&new, &body).map_err(|e| format!("Không ghi được file (thư mục chỉ đọc?): {e}"))?;
    Ok(new)
}

/// Thay exe đang chạy bằng bản mới rồi khởi động lại.
pub fn apply(new: &std::path::Path) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let old = exe.with_file_name("BatchPrint.old.exe");
    let _ = std::fs::remove_file(&old);
    std::fs::rename(&exe, &old).map_err(|e| format!("Không thay được file exe: {e}"))?;
    if let Err(e) = std::fs::rename(new, &exe) {
        let _ = std::fs::rename(&old, &exe);
        return Err(format!("Không thay được file exe: {e}"));
    }
    std::process::Command::new(&exe).spawn().map_err(|e| format!("Không khởi động lại được: {e}"))?;
    Ok(())
}

/// Xoá file cũ còn lại sau lần cập nhật trước.
pub fn cleanup_old() {
    if let Ok(exe) = std::env::current_exe() {
        let _ = std::fs::remove_file(exe.with_file_name("BatchPrint.old.exe"));
        let _ = std::fs::remove_file(exe.with_file_name("BatchPrint.new.exe"));
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn versions() {
        assert!(super::is_newer("v2.1.0", "2.0.0"));
        assert!(super::is_newer("2.0.10", "2.0.9"));
        assert!(!super::is_newer("v2.0.0", "2.0.0"));
        assert!(!super::is_newer("1.9.9", "2.0.0"));
    }
}
