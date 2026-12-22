use serde::{Deserialize, Serialize};
#[allow(unused_imports)]
use std::collections::HashMap;
use std::path::PathBuf;

pub const APP_NAME: &str = "轻装";
pub const APP_TITLE: &str = "轻装 · 软件管家";
pub const VERSION: &str = "0.1.1";

pub const BUILTIN_MANIFEST: &str = include_str!("../assets/manifest.json");
pub const BUILTIN_COMPONENTS: &str = include_str!("../assets/components.json");

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct Manifest {
    #[serde(default)]
    pub schema: u32,
    #[serde(default)]
    pub updated: String,
    #[serde(default)]
    pub items: Vec<Item>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Item {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub vendor: String,
    #[serde(default)]
    pub category: String,
    #[serde(default)]
    pub version: String,
    #[serde(default)]
    pub size: Option<f64>,
    #[serde(default)]
    pub installer: String,
    #[serde(default)]
    pub silent_args: Vec<String>,
    #[serde(default)]
    pub detect: Detect,
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub mirrors: Vec<String>,
    #[serde(default)]
    pub homepage: String,
    #[serde(default)]
    pub status: String,
    #[serde(default)]
    pub note: String,
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Detect {
    #[serde(default)]
    pub key_name: String,
    #[serde(default)]
    pub display_name: String,
}

impl Item {
    pub fn is_verified(&self) -> bool {
        self.status == "verified" && !self.url.is_empty()
    }

    /// 安装器族的中文标签（保留给后续扩展）
    #[allow(dead_code)]
    pub fn installer_label(&self) -> &'static str {
        match self.installer.as_str() {
            "nsis" => "NSIS",
            "inno" => "Inno Setup",
            "msi" => "MSI",
            "chromium" => "Chromium",
            "custom" => "官方安装器",
            "portable" => "绿色版",
            _ => "安装向导",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Config {
    #[serde(default)]
    pub manifest_url: String,
    #[serde(default = "default_true")]
    pub use_remote: bool,
}

fn default_true() -> bool {
    true
}

/// 默认在线清单：用户自己的 GitHub 仓库。填仓库主页即可，客户端会自动展开成多路候选地址。
pub const DEFAULT_MANIFEST_URL: &str = "https://github.com/dy377794249-png/qingzhuang-manifest";

impl Default for Config {
    fn default() -> Self {
        Self { manifest_url: DEFAULT_MANIFEST_URL.to_string(), use_remote: true }
    }
}

/// 所有可写路径都收在 %LOCALAPPDATA%\QingZhuang 下，卸载即干净
#[derive(Clone)]
pub struct Paths {
    pub root: PathBuf,
}

impl Paths {
    pub fn new() -> Self {
        let base = std::env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or_else(std::env::temp_dir);
        Self { root: base.join("QingZhuang") }
    }

    pub fn config_file(&self) -> PathBuf {
        self.root.join("config.json")
    }

    pub fn cache(&self) -> PathBuf {
        self.root.join("cache")
    }

    pub fn apps(&self) -> PathBuf {
        self.root.join("apps")
    }

    /// 绿色软件落地的目录：%LOCALAPPDATA%\QingZhuang\apps\<id>\
    pub fn portable_dir(&self, id: &str) -> PathBuf {
        self.apps().join(id)
    }

    pub fn ensure(&self) {
        let _ = std::fs::create_dir_all(self.cache());
        let _ = std::fs::create_dir_all(self.apps());
    }

    pub fn load_config(&self) -> Config {
        std::fs::read_to_string(self.config_file())
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    pub fn save_config(&self, cfg: &Config) {
        let _ = std::fs::create_dir_all(&self.root);
        if let Ok(s) = serde_json::to_string_pretty(cfg) {
            let _ = std::fs::write(self.config_file(), s);
        }
    }

    /// 当前用户桌面。优先读注册表里的 User Shell Folders（能跟 OneDrive 重定向走）
    pub fn desktop_dir() -> Option<PathBuf> {
        #[cfg(windows)]
        {
            use winreg::enums::HKEY_CURRENT_USER;
            use winreg::RegKey;
            if let Ok(k) = RegKey::predef(HKEY_CURRENT_USER)
                .open_subkey(r"Software\Microsoft\Windows\CurrentVersion\Explorer\User Shell Folders")
            {
                if let Ok(v) = k.get_value::<String, _>("Desktop") {
                    let expanded = expand_env(&v);
                    if !expanded.is_empty() {
                        return Some(PathBuf::from(expanded));
                    }
                }
            }
        }
        let home = std::env::var_os("USERPROFILE").map(PathBuf::from)?;
        Some(home.join("Desktop"))
    }
}

/// 展开 %VAR% 形式的环境变量
pub fn expand_env(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let bytes = s.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            if let Some(rel) = s[i + 1..].find('%') {
                let name = &s[i + 1..i + 1 + rel];
                if let Ok(v) = std::env::var(name) {
                    out.push_str(&v);
                    i = i + rel + 2;
                    continue;
                }
            }
        }
        let ch = s[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

/// 从下载 URL 里取文件名，去掉 query。取不到就用 fallback。
pub fn file_name_from_url(url: &str, fallback: &str) -> String {
    let no_q = url.split('?').next().unwrap_or(url);
    let last = no_q.trim_end_matches('/').rsplit('/').next().unwrap_or("");
    let clean: String = last
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_' | '+' | ' '))
        .collect();
    let ext_ok = {
        let l = clean.to_ascii_lowercase();
        l.ends_with(".exe") || l.ends_with(".msi") || l.ends_with(".zip") || l.ends_with(".msix") || l.ends_with(".appx")
    };
    if !clean.is_empty() && ext_ok && clean.len() < 120 {
        clean
    } else {
        format!("{fallback}.exe")
    }
}

/// 把「已安装」信息按清单 id 归好
#[derive(Debug, Clone, Default)]
#[allow(dead_code)]
pub struct InstalledInfo {
    pub key: String,
    pub name: String,
    pub version: String,
    pub uninstall: String,
    pub location: String,
    pub publisher: String,
}

#[allow(dead_code)]
pub type InstalledMap = HashMap<String, InstalledInfo>;