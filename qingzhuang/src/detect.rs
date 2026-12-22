use crate::model::{Detect, InstalledInfo, Item, Paths};
use winreg::enums::*;
use winreg::RegKey;

const UNINSTALL_KEYS: [(isize, &str); 3] = [
    (HKEY_LOCAL_MACHINE, r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall"),
    (HKEY_LOCAL_MACHINE, r"SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall"),
    (HKEY_CURRENT_USER, r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall"),
];

/// 扫三处卸载键，返回本机所有已装软件
pub fn scan_installed() -> Vec<InstalledInfo> {
    let mut out = Vec::new();
    for (root, sub) in UNINSTALL_KEYS {
        let Ok(key) = RegKey::predef(root).open_subkey(sub) else { continue };
        for name in key.enum_keys().flatten() {
            let Ok(child) = key.open_subkey(&name) else { continue };
            let get = |n: &str| child.get_value::<String, _>(n).unwrap_or_default();
            let display = get("DisplayName");
            if display.trim().is_empty() {
                continue;
            }
            out.push(InstalledInfo {
                key: name,
                name: display,
                version: get("DisplayVersion"),
                uninstall: get("UninstallString"),
                location: get("InstallLocation"),
                publisher: get("Publisher"),
            });
        }
    }
    out
}

/// 检测顺序：先精确匹配子键名（keyName），再按 DisplayName 模糊匹配
pub fn find_match<'a>(apps: &'a [InstalledInfo], d: &Detect) -> Option<&'a InstalledInfo> {
    let key = d.key_name.trim();
    if !key.is_empty() {
        if let Some(a) = apps.iter().find(|a| a.key.eq_ignore_ascii_case(key)) {
            return Some(a);
        }
        // MSI 的注册表子键是大写 ProductCode，大小写不敏感已覆盖；这里再兜一次花括号形态
        if let Some(a) = apps.iter().find(|a| a.key.eq_ignore_ascii_case(&format!("{{{key}}}"))) {
            return Some(a);
        }
    }
    let dn = d.display_name.trim().to_lowercase();
    if dn.is_empty() {
        return None;
    }
    apps.iter().find(|a| {
        let n = a.name.to_lowercase();
        n.contains(&dn) || (!a.key.is_empty() && a.key.to_lowercase() == dn)
    })
}

/// 绿色软件（portable）不走注册表，看落地目录里的 exe 在不在
pub fn portable_installed(paths: &Paths, item: &Item) -> Option<std::path::PathBuf> {
    let dir = paths.portable_dir_for(item);
    let entries = std::fs::read_dir(&dir).ok()?;
    for e in entries.flatten() {
        let p = e.path();
        if p.extension().map(|x| x.eq_ignore_ascii_case("exe")).unwrap_or(false) {
            return Some(p);
        }
    }
    None
}

/// 把清单里每条软件的已装状态算出来：Some(InstalledInfo) 表示已装
pub fn resolve_installed(apps: &[InstalledInfo], paths: &Paths, items: &[Item]) -> Vec<(String, InstalledInfo)> {
    let mut out = Vec::new();
    for it in items {
        if it.installer == "portable" {
            if let Some(exe) = portable_installed(paths, it) {
                out.push((
                    it.id.clone(),
                    InstalledInfo {
                        key: String::new(),
                        name: it.name.clone(),
                        version: it.version.clone(),
                        uninstall: String::new(),
                        location: exe.display().to_string(),
                        publisher: it.vendor.clone(),
                    },
                ));
            }
            continue;
        }
        if let Some(a) = find_match(apps, &it.detect) {
            out.push((it.id.clone(), a.clone()));
        }
    }
    out
}