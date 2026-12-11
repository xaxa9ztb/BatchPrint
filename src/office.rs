//! Chuyển Word/Excel/PowerPoint sang PDF: dùng Microsoft Office (qua PowerShell + COM),
//! nếu không có thì dùng LibreOffice (bản cài hoặc bản portable đặt cạnh file exe).

use crate::model::Kind;
use std::collections::HashMap;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

pub fn temp_dir() -> PathBuf {
    std::env::temp_dir().join("BatchPrint")
}

pub fn cleanup() {
    let _ = std::fs::remove_dir_all(temp_dir());
}

#[derive(Default)]
pub struct Office {
    cache: HashMap<String, String>,
}

fn unique(ext: &str) -> PathBuf {
    use std::time::{SystemTime, UNIX_EPOCH};
    let n = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    temp_dir().join(format!("{n:x}{ext}"))
}

impl Office {
    pub fn to_pdf(&mut self, path: &str, kind: Kind) -> Result<String, String> {
        let stamp = std::fs::metadata(path).and_then(|m| m.modified()).map(|t| format!("{t:?}")).unwrap_or_default();
        let key = format!("{path}|{stamp}");
        if let Some(p) = self.cache.get(&key) {
            if Path::new(p).exists() { return Ok(p.clone()); }
        }
        std::fs::create_dir_all(temp_dir()).map_err(|e| e.to_string())?;
        let full = std::fs::canonicalize(path).map(|p| {
            let s = p.to_string_lossy().into_owned();
            if let Some(r) = s.strip_prefix(r"\\?\UNC\") { format!(r"\\{r}") }
            else { s.strip_prefix(r"\\?\").unwrap_or(&s).to_string() }
        }).unwrap_or_else(|_| path.to_string());

        let out = unique(".pdf");
        let ms = ms_office(&full, &out, kind);
        let result = match ms {
            Ok(()) if out.exists() => Ok(out.to_string_lossy().into_owned()),
            other => {
                let ms_err = other.err();
                match find_libreoffice() {
                    Some(lo) => libreoffice(&lo, &full),
                    None => Err(match ms_err {
                        Some(e) => format!("Lỗi Microsoft Office: {e}"),
                        None => "Cần Microsoft Office hoặc LibreOffice để in file này".into(),
                    }),
                }
            }
        };
        if let Ok(p) = &result { self.cache.insert(key, p.clone()); }
        result
    }
}

fn ms_office(input: &str, out: &Path, kind: Kind) -> Result<(), String> {
    let body = match kind {
        Kind::Word => "$a=New-Object -ComObject Word.Application; $a.Visible=$false; $a.DisplayAlerts=0; \
            try { $d=$a.Documents.Open($env:BP_IN,$false,$true,$false); $d.ExportAsFixedFormat($env:BP_OUT,17); $d.Close($false) } \
            finally { $a.Quit() }",
        Kind::Excel => "$a=New-Object -ComObject Excel.Application; $a.Visible=$false; $a.DisplayAlerts=$false; \
            try { $b=$a.Workbooks.Open($env:BP_IN,0,$true); $b.ExportAsFixedFormat(0,$env:BP_OUT); $b.Close($false) } \
            finally { $a.Quit() }",
        Kind::PowerPoint => "$a=New-Object -ComObject PowerPoint.Application; \
            try { $p=$a.Presentations.Open($env:BP_IN,-1,0,0); $p.SaveAs($env:BP_OUT,32); $p.Close() } \
            finally { $a.Quit() }",
        _ => return Err("không phải file Office".into()),
    };
    let script = format!("$ErrorActionPreference='Stop'; [Console]::OutputEncoding=[Text.Encoding]::UTF8; {body}");
    let o = Command::new("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-Command", &script])
        .env("BP_IN", input)
        .env("BP_OUT", out)
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|e| e.to_string())?;
    if o.status.success() && out.exists() {
        Ok(())
    } else {
        let err = String::from_utf8_lossy(&o.stderr);
        let line = err.lines().find(|l| !l.trim().is_empty()).unwrap_or("không rõ lỗi").trim().to_string();
        Err(line)
    }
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
