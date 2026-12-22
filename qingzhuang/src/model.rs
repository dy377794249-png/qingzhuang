use serde::{Deserialize, Serialize};
#[allow(unused_imports)]
use std::collections::HashMap;
use std::path::PathBuf;

pub const APP_NAME: &str = "轻装";
pub const APP_TITLE: &str = "轻装 · 软件管家";
pub const VERSION: &str = "0.2.0";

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
    /// 可选：自定义「把安装目录传给安装器」的参数模板，用 {dir} 占位；留空则按 installer 类型自动生成
    #[serde(default)]
    pub dir_args: Vec<String>,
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
    /// 自检用：造一条最小的示例条目，验证默认目录拼接
    #[doc(hidden)]
    pub fn default_sample() -> Self {
        Self {
            id: "sample".into(),
            name: "示例 软件".into(),
            vendor: String::new(),
            category: String::new(),
            version: String::new(),
            size: None,
            installer: String::new(),
            silent_args: Vec::new(),
            dir_args: Vec::new(),
            detect: Detect::default(),
            url: String::new(),
            mirrors: Vec::new(),
            homepage: String::new(),
            status: String::new(),
            note: String::new(),
        }
    }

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
    #[serde(default = "default_manifest_url")]
    pub manifest_url: String,
    #[serde(default = "default_true")]
    pub use_remote: bool,
    #[serde(default = "default_install_dir")]
    pub install_dir: String,
}

fn default_true() -> bool {
    true
}

fn default_manifest_url() -> String {
    DEFAULT_MANIFEST_URL.to_string()
}

fn default_install_dir() -> String {
    DEFAULT_INSTALL_DIR.to_string()
}

/// 默认在线清单：用户自己的 GitHub 仓库。填仓库主页即可，客户端会自动展开成多路候选地址。
pub const DEFAULT_MANIFEST_URL: &str = "https://github.com/dy377794249-png/qingzhuang-manifest";

/// 默认安装位置：D 盘新建的文件夹，所有通过轻装安装的软件与下载缓存都放这里
pub const DEFAULT_INSTALL_DIR: &str = r"D:\QingZhuang";

impl Default for Config {
    fn default() -> Self {
        Self {
            manifest_url: DEFAULT_MANIFEST_URL.to_string(),
            use_remote: true,
            install_dir: DEFAULT_INSTALL_DIR.to_string(),
        }
    }
}

/// 配置与状态目录固定在 %LOCALAPPDATA%\QingZhuang；
/// 软件安装与下载缓存放 data_root（默认 D:\QingZhuang，可在设置里改，建不了就回退到 root\data）
#[derive(Clone)]
pub struct Paths {
    pub root: PathBuf,
    pub data_root: PathBuf,
}

impl Paths {
    pub fn new() -> Self {
        let base = std::env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or_else(std::env::temp_dir);
        Self { root: base.join("QingZhuang"), data_root: PathBuf::from(DEFAULT_INSTALL_DIR) }
    }

    /// 应用用户设置的安装位置；目录建不出来（盘符不存在 / 没权限）就回退到 %LOCALAPPDATA%\QingZhuang\data，返回是否用上了用户要的目录
    pub fn set_install_dir(&mut self, raw: &str) -> bool {
        let want = normalize_windows_path(raw);
        let dir = if want.is_empty() { PathBuf::from(DEFAULT_INSTALL_DIR) } else { PathBuf::from(&want) };
        if std::fs::create_dir_all(&dir).is_ok() && is_writable_dir(&dir) {
            self.data_root = dir;
            true
        } else {
            let fb = self.root.join("data");
            let _ = std::fs::create_dir_all(&fb);
            self.data_root = fb;
            false
        }
    }

    pub fn config_file(&self) -> PathBuf {
        self.root.join("config.json")
    }

    fn portable_map_file(&self) -> PathBuf {
        self.root.join("installed.json")
    }

    pub fn cache(&self) -> PathBuf {
        self.data_root.join("Cache")
    }

    /// 某款软件的默认安装目录：<安装根目录>\<软件名>
    pub fn app_dir(&self, it: &Item) -> PathBuf {
        let name = sanitize_dir_name(&it.name, &it.id);
        self.data_root.join(name)
    }

    /// 旧版本（0.1.x）绿色软件的落地目录，仅用于兼容识别/卸载
    pub fn legacy_portable_dir(&self, id: &str) -> PathBuf {
        self.root.join("apps").join(id)
    }

    pub fn load_portable_map(&self) -> HashMap<String, String> {
        std::fs::read_to_string(self.portable_map_file())
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    fn save_portable_map(&self, m: &HashMap<String, String>) {
        let _ = std::fs::create_dir_all(&self.root);
        if let Ok(s) = serde_json::to_string_pretty(m) {
            let _ = std::fs::write(self.portable_map_file(), s);
        }
    }

    pub fn record_portable(&self, id: &str, dir: &std::path::Path) {
        let mut m = self.load_portable_map();
        m.insert(id.to_string(), dir.to_string_lossy().to_string());
        self.save_portable_map(&m);
    }

    pub fn forget_portable(&self, id: &str) {
        let mut m = self.load_portable_map();
        if m.remove(id).is_some() {
            self.save_portable_map(&m);
        }
    }

    /// 绿色软件实际所在目录：装的时候记录的 → 当前默认位置 → 旧版本位置
    pub fn portable_dir_for(&self, it: &Item) -> PathBuf {
        if let Some(p) = self.load_portable_map().get(&it.id) {
            let pb = PathBuf::from(p);
            if pb.exists() {
                return pb;
            }
        }
        let def = self.app_dir(it);
        if def.exists() {
            return def;
        }
        let legacy = self.legacy_portable_dir(&it.id);
        if legacy.exists() {
            return legacy;
        }
        def
    }

    pub fn ensure(&self) {
        let _ = std::fs::create_dir_all(self.cache());
        let _ = std::fs::create_dir_all(&self.data_root);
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

/// 规范化用户填的安装路径：去首尾空白、展开环境变量、去掉末尾多余的反斜杠（保留盘符根 C:\）
pub fn normalize_windows_path(raw: &str) -> String {
    let expanded = expand_env(raw.trim());
    let trimmed = expanded.trim();
    let mut s = trimmed.replace('/', "\\");
    while s.len() > 3 && s.ends_with('\\') {
        s.pop();
    }
    if s.len() == 2 && s.ends_with(':') {
        s.push('\\');
    }
    s
}

/// 软件名 → 合法文件夹名：去掉 Windows 不允许的字符，空则用 fallback
pub fn sanitize_dir_name(name: &str, fallback: &str) -> String {
    let cleaned: String = name
        .chars()
        .filter(|c| !matches!(c, '\\' | '/' | ':' | '*' | '?' | '"' | '<' | '>' | '|') && !c.is_control())
        .collect();
    let cleaned = cleaned.trim().trim_end_matches('.').trim().to_string();
    if cleaned.is_empty() {
        fallback.to_string()
    } else if cleaned.chars().count() > 60 {
        cleaned.chars().take(60).collect()
    } else {
        cleaned
    }
}

/// 目录能不能写：建一个临时文件再删掉
pub fn is_writable_dir(dir: &std::path::Path) -> bool {
    let probe = dir.join(".qz_write_test");
    match std::fs::write(&probe, b"ok") {
        Ok(_) => {
            let _ = std::fs::remove_file(&probe);
            true
        }
        Err(_) => false,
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