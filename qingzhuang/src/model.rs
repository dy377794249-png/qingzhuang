use serde::{Deserialize, Serialize};
#[allow(unused_imports)]
use std::collections::HashMap;
use std::path::PathBuf;

pub const APP_NAME: &str = "轻装";
pub const APP_TITLE: &str = "轻装 · 软件管家";
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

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

/// 只接受 schema 2 的远端清单；空清单也是合法的（用于把仓库里软件全部下架后同步为空）。
/// 校验 schema 可避免把任意返回 `{}` 的地址误当成"空软件仓库"。
pub fn parse_remote_manifest(text: &str) -> Result<Manifest, String> {
    let m: Manifest = serde_json::from_str(text).map_err(|e| format!("清单不是合法 JSON: {e}"))?;
    if m.schema != 2 {
        return Err(format!("不支持的清单版本 schema={}（需要 2）", m.schema));
    }
    Ok(m)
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
    /// 可选：主安装包的 SHA-256（64 位十六进制）；填写后客户端下载完会校验
    #[serde(default)]
    pub sha256: String,
    /// 可选：下载保存时使用的文件名（有些安装器会校验自身文件名）；留空则按下载地址推导
    #[serde(default)]
    pub file_name: String,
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
            sha256: String::new(),
            file_name: String::new(),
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
pub const DEFAULT_MANIFEST_URL: &str = "https://github.com/dy377794249-png/qingzhuang";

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
        Self {
            root: base.join("QingZhuang"),
            data_root: PathBuf::from(DEFAULT_INSTALL_DIR),
        }
    }

    /// 应用用户设置的安装位置；目录建不出来（盘符不存在 / 没权限）就回退到 %LOCALAPPDATA%\QingZhuang\data，返回是否用上了用户要的目录
    pub fn set_install_dir(&mut self, raw: &str) -> bool {
        let want = normalize_windows_path(raw);
        let dir = if want.is_empty() {
            PathBuf::from(DEFAULT_INSTALL_DIR)
        } else {
            PathBuf::from(&want)
        };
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

    /// 某款软件本次清单条目的缓存目录：`Cache\<id>\<版本>-<URL与校验和指纹>`。
    /// 清单换了版本或下载地址就会落到新目录，不会复用旧安装包。
    pub fn cache_entry_dir(&self, it: &Item) -> PathBuf {
        self.cache()
            .join(sanitize_dir_name(&it.id, "app"))
            .join(cache_key(it))
    }

    /// 安装包下载目标：缓存目录保持原始文件名（绿色版落地时还要沿用这个文件名）。
    pub fn cache_file_for(&self, it: &Item, file_name: &str) -> PathBuf {
        self.cache_entry_dir(it).join(file_name)
    }

    /// 清空下载缓存目录，并重新创建空目录。
    pub fn clear_cache(&self) -> Result<(), String> {
        let cache = self.cache();
        if cache.exists() {
            std::fs::remove_dir_all(&cache).map_err(|e| format!("清理下载缓存失败: {e}"))?;
        }
        std::fs::create_dir_all(&cache).map_err(|e| format!("重建下载缓存目录失败: {e}"))?;
        Ok(())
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

    /// 记录绿色版实际落地的 exe 文件路径（老版本记录的是文件夹，读取时兼容）。
    pub fn record_portable(&self, id: &str, exe: &std::path::Path) {
        let mut m = self.load_portable_map();
        m.insert(id.to_string(), exe.to_string_lossy().to_string());
        self.save_portable_map(&m);
    }

    pub fn forget_portable(&self, id: &str) {
        let mut m = self.load_portable_map();
        if m.remove(id).is_some() {
            self.save_portable_map(&m);
        }
    }

    /// 绿色软件实际所在的 exe 文件：安装记录里的文件 → 安装记录里旧版文件夹 → 默认目录 → 旧版目录。
    /// 旧版记录是文件夹时，只认文件名完全匹配或目录里只有一个 exe 的情况，避免误认别的程序。
    pub fn portable_exe_for(&self, it: &Item) -> Option<PathBuf> {
        let expected = expected_portable_exe_name(it);
        if let Some(p) = self.load_portable_map().get(&it.id) {
            let pb = PathBuf::from(p);
            if pb.is_file() {
                return Some(pb);
            }
            if pb.is_dir() {
                if let Some(exe) = find_exe_in_dir(&pb, &expected) {
                    return Some(exe);
                }
            }
        }
        let def = self.app_dir(it);
        if let Some(exe) = find_exe_in_dir(&def, &expected) {
            return Some(exe);
        }
        let legacy = self.legacy_portable_dir(&it.id);
        if let Some(exe) = find_exe_in_dir(&legacy, &expected) {
            return Some(exe);
        }
        None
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
            if let Ok(k) = RegKey::predef(HKEY_CURRENT_USER).open_subkey(
                r"Software\Microsoft\Windows\CurrentVersion\Explorer\User Shell Folders",
            ) {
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

/// 缓存目录用的短键：版本号（只保留安全字符）+ URL/SHA-256 的 FNV-1a 指纹。
pub fn cache_key(it: &Item) -> String {
    let mut ver = String::new();
    for c in it.version.chars() {
        if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_') {
            ver.push(c);
        }
    }
    if ver.is_empty() {
        ver.push_str("v0");
    }
    if ver.len() > 24 {
        ver.truncate(24);
    }
    let mut h: u64 = 0xcbf29ce484222325;
    for b in it.url.bytes().chain(it.sha256.bytes()) {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    format!("{ver}-{:08x}", (h ^ (h >> 32)) as u32)
}

/// 绿色版落地后应使用的 exe 文件名：优先用清单指定的 fileName，否则沿用下载地址里的文件名，
/// 不像 exe 就用 <id>.exe。
pub fn expected_portable_exe_name(it: &Item) -> String {
    let mut name = download_file_name(it);
    if !name.to_ascii_lowercase().ends_with(".exe") {
        name = format!("{}.exe", it.id);
    }
    name
}

/// 清洗清单里的 fileName：只保留文件名部分，去掉路径分隔符、控制字符和 Windows 非法字符，
/// 防止通过清单字段把文件写到缓存目录以外。结果为空时回退 fallback。
pub fn safe_file_name(raw: &str, fallback: &str) -> String {
    let base = raw.rsplit(['\\', '/']).next().unwrap_or("");
    let clean: String = base
        .chars()
        .filter(|c| !c.is_control() && !matches!(c, '<' | '>' | ':' | '"' | '|' | '?' | '*'))
        .collect();
    let clean = clean.trim().trim_end_matches('.').trim();
    if clean.is_empty() || clean == "." || clean == ".." {
        fallback.to_string()
    } else {
        clean.to_string()
    }
}

/// 下载保存时用的文件名：清单写了 fileName 就用它（清洗后），否则按 URL 推导
pub fn download_file_name(it: &Item) -> String {
    let raw = it.file_name.trim();
    if raw.is_empty() {
        file_name_from_url(&it.url, &it.id)
    } else {
        safe_file_name(raw, &format!("{}.exe", it.id))
    }
}

/// 在一个目录里找绿色版 exe：优先精确匹配期望文件名，否则只有目录里恰好一个 exe 时才返回。
pub fn find_exe_in_dir(dir: &std::path::Path, preferred: &str) -> Option<PathBuf> {
    if !dir.is_dir() {
        return None;
    }
    if !preferred.is_empty() {
        let p = dir.join(preferred);
        if p.is_file() {
            return Some(p);
        }
    }
    let mut exes: Vec<PathBuf> = std::fs::read_dir(dir)
        .ok()?
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.is_file()
                && p.extension()
                    .map(|x| x.eq_ignore_ascii_case("exe"))
                    .unwrap_or(false)
        })
        .collect();
    if exes.len() == 1 {
        exes.pop()
    } else {
        None
    }
}

/// 规范化用户填的安装路径：去首尾空白与成对引号、展开环境变量、统一斜杠、
/// 去掉末尾多余的反斜杠（保留盘符根 C:\）
pub fn normalize_windows_path(raw: &str) -> String {
    let expanded = expand_env(raw.trim());
    let trimmed = expanded.trim().trim_matches('"').trim();
    let mut s = trimmed.replace('/', "\\");
    while s.len() > 3 && s.ends_with('\\') {
        s.pop();
    }
    if s.len() == 2 && s.ends_with(':') {
        s.push('\\');
    }
    s
}

/// 校验用户指定的安装目录能否作为安装位置，返回规范化后的路径或具体的错误原因。
/// 只做语法与盘符层面的检查；目录的实际创建权限由提权后的安装器（以管理员身份）负责。
pub fn validate_install_dir(raw: &str) -> Result<String, String> {
    let norm = normalize_windows_path(raw);
    if norm.is_empty() {
        return Err("安装目录不能为空".into());
    }
    if let Some(c) = norm
        .chars()
        .find(|c| c.is_control() || matches!(c, '<' | '>' | '"' | '|' | '?' | '*'))
    {
        return Err(format!("路径包含非法字符 {c:?}：{norm}"));
    }
    let chars: Vec<char> = norm.chars().collect();
    let drive = chars.len() >= 2 && chars[0].is_ascii_alphabetic() && chars[1] == ':';
    let unc = norm.starts_with(r"\\");
    if !drive && !unc {
        return Err(format!(
            "请填写完整路径（如 D:\\Apps\\MyApp），当前是：{norm}"
        ));
    }
    if norm
        .chars()
        .enumerate()
        .any(|(i, c)| c == ':' && !(drive && i == 1))
    {
        return Err(format!("路径中不能出现多余的冒号：{norm}"));
    }
    if drive {
        let letter = chars[0].to_ascii_uppercase();
        let root = format!("{letter}:\\");
        if !std::path::Path::new(&root).exists() {
            return Err(format!("盘符 {letter}: 不存在，请换一个路径"));
        }
    }
    if std::path::Path::new(&norm).is_file() {
        return Err(format!("这个路径是一个文件，不能作为安装目录：{norm}"));
    }
    Ok(norm)
}

/// 软件名 → 合法文件夹名：去掉 Windows 不允许的字符，空则用 fallback
pub fn sanitize_dir_name(name: &str, fallback: &str) -> String {
    let cleaned: String = name
        .chars()
        .filter(|c| {
            !matches!(c, '\\' | '/' | ':' | '*' | '?' | '"' | '<' | '>' | '|') && !c.is_control()
        })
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
        l.ends_with(".exe")
            || l.ends_with(".msi")
            || l.ends_with(".zip")
            || l.ends_with(".msix")
            || l.ends_with(".appx")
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_dir(tag: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let p = std::env::temp_dir().join(format!("qz-model-{tag}-{}-{nanos}", std::process::id()));
        std::fs::create_dir_all(&p).unwrap();
        p
    }

    fn paths_for(root: &std::path::Path) -> Paths {
        let cfg = root.join("cfg");
        let data = root.join("data");
        std::fs::create_dir_all(&cfg).unwrap();
        std::fs::create_dir_all(&data).unwrap();
        Paths {
            root: cfg,
            data_root: data,
        }
    }

    fn item_with(id: &str, url: &str, version: &str) -> Item {
        let mut it = Item::default_sample();
        it.id = id.into();
        it.name = id.into();
        it.url = url.into();
        it.version = version.into();
        it
    }

    #[test]
    fn parse_remote_manifest_accepts_empty_schema2() {
        let m = parse_remote_manifest(r#"{"schema":2,"updated":"2026-12-22","items":[]}"#).unwrap();
        assert_eq!(m.schema, 2);
        assert!(m.items.is_empty());
    }

    #[test]
    fn parse_remote_manifest_rejects_wrong_schema_or_garbage() {
        assert!(parse_remote_manifest("{}").is_err());
        assert!(parse_remote_manifest(r#"{"schema":1,"items":[]}"#).is_err());
        assert!(parse_remote_manifest("not json").is_err());
    }

    #[test]
    fn parse_remote_manifest_reads_sha256_and_sha_field_is_optional() {
        let txt = r#"{"schema":2,"items":[{"id":"copybox","name":"CopyBox","category":"系统工具","installer":"portable","url":"https://example.com/CopyBox.exe","status":"verified","sha256":"ABCDEF"}]}"#;
        let m = parse_remote_manifest(txt).unwrap();
        assert_eq!(m.items[0].sha256, "ABCDEF");
        let txt2 = r#"{"schema":2,"items":[{"id":"copybox","name":"CopyBox","category":"系统工具","installer":"portable","url":"https://example.com/CopyBox.exe","status":"verified"}]}"#;
        assert_eq!(parse_remote_manifest(txt2).unwrap().items[0].sha256, "");
    }

    #[test]
    fn cache_key_changes_with_version_url_and_sha() {
        let a = item_with("copybox", "https://example.com/CopyBox.exe", "1.0.0");
        let mut b = a.clone();
        b.version = "1.0.1".into();
        let mut c = a.clone();
        c.url = "https://example.com/CopyBox-2.exe".into();
        let mut d = a.clone();
        d.sha256 = "a".repeat(64);
        assert_ne!(cache_key(&a), cache_key(&b));
        assert_ne!(cache_key(&a), cache_key(&c));
        assert_ne!(cache_key(&a), cache_key(&d));
        assert!(cache_key(&a).starts_with("1.0.0-"));
    }

    #[test]
    fn cache_file_stays_inside_cache_even_with_weird_id() {
        let root = temp_dir("cache");
        let paths = paths_for(&root);
        let it = item_with("../evil\\id", "https://example.com/Setup.exe", "1.0");
        let dest = paths.cache_file_for(&it, "Setup.exe");
        assert!(dest.starts_with(paths.cache()));
        assert_eq!(dest.file_name().unwrap(), "Setup.exe");
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn clear_cache_empties_cache_and_recreates_dir() {
        let root = temp_dir("clear");
        let paths = paths_for(&root);
        let f = paths.cache().join("a").join("b.bin");
        std::fs::create_dir_all(f.parent().unwrap()).unwrap();
        std::fs::write(&f, b"data").unwrap();
        paths.clear_cache().unwrap();
        assert!(paths.cache().is_dir());
        assert!(!f.exists());
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn portable_exe_recorded_as_file_is_found() {
        let root = temp_dir("portable-file");
        let paths = paths_for(&root);
        let shared = root.join("tools");
        std::fs::create_dir_all(&shared).unwrap();
        let exe = shared.join("CopyBox.exe");
        std::fs::write(&exe, b"MZ").unwrap();
        let it = item_with("copybox", "https://example.com/CopyBox.exe", "5.0.0");
        paths.record_portable(&it.id, &exe);
        assert_eq!(paths.portable_exe_for(&it), Some(exe));
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn legacy_directory_record_finds_matching_or_single_exe_only() {
        let root = temp_dir("portable-legacy");
        let paths = paths_for(&root);
        let it = item_with("copybox", "https://example.com/CopyBox.exe", "5.0.0");
        let dir = root.join("legacy-tools");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("Other.exe"), b"MZ").unwrap();
        std::fs::write(dir.join("CopyBox.exe"), b"MZ").unwrap();
        // 旧版记录的是文件夹，目录里有两个 exe，但能精确找到期望文件名
        paths.record_portable(&it.id, &dir);
        assert_eq!(paths.portable_exe_for(&it), Some(dir.join("CopyBox.exe")));

        // 如果目录里只有别的 exe（不匹配期望文件名且不止一个就不猜；只有一个时按单文件目录兼容）
        let dir2 = root.join("only-one");
        std::fs::create_dir_all(&dir2).unwrap();
        std::fs::write(dir2.join("Other.exe"), b"MZ").unwrap();
        let mut it2 = it.clone();
        it2.id = "copybox2".into();
        paths.record_portable(&it2.id, &dir2);
        assert_eq!(paths.portable_exe_for(&it2), Some(dir2.join("Other.exe")));
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn normalize_windows_path_handles_slashes_and_trailing() {
        assert_eq!(normalize_windows_path(r"  D:\Apps\Foo\  "), r"D:\Apps\Foo");
        assert_eq!(normalize_windows_path("D:/Apps/Foo"), r"D:\Apps\Foo");
        assert_eq!(normalize_windows_path("D:"), r"D:\");
        assert_eq!(normalize_windows_path(r"D:\"), r"D:\");
        assert_eq!(
            normalize_windows_path("  \"D:\\Program Files\\My App\\\"  "),
            r"D:\Program Files\My App"
        );
    }

    #[test]
    fn validate_install_dir_accepts_space_and_chinese_paths() {
        assert_eq!(
            validate_install_dir("  \"C:\\Program Files\\Qing Zhuang\\轻装\"  ").unwrap(),
            r"C:\Program Files\Qing Zhuang\轻装"
        );
        assert_eq!(
            validate_install_dir("C:/Program Files/App/").unwrap(),
            r"C:\Program Files\App"
        );
        assert_eq!(validate_install_dir(r"C:\").unwrap(), r"C:\");
    }

    #[test]
    fn validate_install_dir_rejects_bad_input() {
        assert!(validate_install_dir("").is_err());
        assert!(validate_install_dir("   ").is_err());
        assert!(validate_install_dir(r"relative\path").is_err());
        assert!(validate_install_dir(r"C:\bad<dir>").is_err());
        assert!(validate_install_dir(r"C:\has:colon").is_err());
        if let Some(root) = ('D'..='Z')
            .map(|c| format!("{c}:\\"))
            .find(|root| !std::path::Path::new(root).exists())
        {
            assert!(validate_install_dir(&format!("{root}Apps")).is_err());
        }
    }

    #[test]
    fn file_name_from_url_extracts_clean_name() {
        assert_eq!(
            file_name_from_url("https://x.com/a/CopyBox.exe?x=1", "copybox"),
            "CopyBox.exe"
        );
        assert_eq!(
            file_name_from_url("https://x.com/download/123", "copybox"),
            "copybox.exe"
        );
        assert_eq!(
            file_name_from_url("https://x.com/My%20App.exe", "myapp"),
            "My20App.exe"
        );
    }

    #[test]
    fn download_file_name_prefers_manifest_file_name() {
        let mut it = item_with("guoheview", "https://x.com/api/download", "3.6.0");
        it.file_name = "GuoHeView_v3.6.0.141-安装包.exe".into();
        assert_eq!(download_file_name(&it), "GuoHeView_v3.6.0.141-安装包.exe");
        it.file_name = r"..\..\evil\Installer.exe".into();
        assert_eq!(download_file_name(&it), "Installer.exe");
        it.file_name = "   ".into();
        assert_eq!(download_file_name(&it), "guoheview.exe");
    }

    #[test]
    fn safe_file_name_keeps_original_name_and_blocks_paths() {
        assert_eq!(
            safe_file_name("GuoHeView_v3.6.0.141-安装包.exe", "fb"),
            "GuoHeView_v3.6.0.141-安装包.exe"
        );
        assert_eq!(safe_file_name(r"C:\x\a.exe", "fb"), "a.exe");
        assert_eq!(safe_file_name("a/b:c.exe", "fb"), "bc.exe");
        assert_eq!(safe_file_name("..", "fb"), "fb");
        assert_eq!(safe_file_name("", "fb"), "fb");
    }
}
