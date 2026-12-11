//! Cài đặt và profile in, lưu trong BatchPrint.json cạnh file exe (portable).
//! Nếu thư mục exe không ghi được thì lưu vào %APPDATA%\BatchPrint.

use crate::model::Job;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Profile {
    pub name: String,
    pub settings: Job,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Settings {
    #[serde(default = "yes")]
    pub check_update_on_start: bool,
    /// Chỉ cần khi repo GitHub để riêng tư (token chỉ đọc)
    #[serde(default)]
    pub github_token: String,
    #[serde(default)]
    pub profiles: Vec<Profile>,
}

fn yes() -> bool { true }

impl Default for Settings {
    fn default() -> Self {
        Settings { check_update_on_start: true, github_token: String::new(), profiles: Vec::new() }
    }
}

fn portable_path() -> Option<PathBuf> {
    std::env::current_exe().ok().map(|e| e.with_file_name("BatchPrint.json"))
}

fn appdata_path() -> Option<PathBuf> {
    std::env::var_os("APPDATA").map(|a| PathBuf::from(a).join("BatchPrint").join("BatchPrint.json"))
}

impl Settings {
    pub fn load() -> Settings {
        for p in [portable_path(), appdata_path()].into_iter().flatten() {
            if let Ok(s) = std::fs::read_to_string(&p) {
                if let Ok(v) = serde_json::from_str::<Settings>(&s) { return v; }
            }
        }
        Settings::default()
    }

    pub fn save(&self) -> Result<(), String> {
        let json = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        if let Some(p) = portable_path() {
            if std::fs::write(&p, &json).is_ok() { return Ok(()); }
        }
        let p = appdata_path().ok_or("Không tìm thấy thư mục lưu cài đặt")?;
        if let Some(d) = p.parent() { let _ = std::fs::create_dir_all(d); }
        std::fs::write(&p, &json).map_err(|e| format!("Không lưu được cài đặt: {e}"))
    }

    pub fn find(&self, name: &str) -> Option<&Profile> {
        self.profiles.iter().find(|p| p.name.eq_ignore_ascii_case(name))
    }
}
