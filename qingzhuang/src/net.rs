use std::fs::File;
use std::io::{Read, Write};
use std::path::Path;
use std::time::Duration;

pub const UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/140.0.0.0 Safari/537.36";

/// 读取系统（当前用户）的代理设置：设置 → 网络和 Internet → 代理，或 Clash / v2ray 等开启「系统代理」后
/// 会写进注册表 Internet Settings。命中就带上，避免 GitHub 下载不走代理。
fn system_proxy() -> Option<String> {
    #[cfg(windows)]
    {
        use winreg::enums::HKEY_CURRENT_USER;
        use winreg::RegKey;
        if let Ok(k) = RegKey::predef(HKEY_CURRENT_USER)
            .open_subkey(r"Software\Microsoft\Windows\CurrentVersion\Internet Settings")
        {
            let enabled = k.get_value::<u32, _>("ProxyEnable").unwrap_or(0) != 0;
            if enabled {
                if let Ok(server) = k.get_value::<String, _>("ProxyServer") {
                    let s = server.trim();
                    if !s.is_empty() {
                        // 形式一："127.0.0.1:7890"；形式二："http=127.0.0.1:7890;https=127.0.0.1:7890"
                        let pick = if s.contains('=') {
                            let find = |key: &str| {
                                s.split(';').find_map(|part| {
                                    let (k, v) = part.split_once('=')?;
                                    if k.trim().eq_ignore_ascii_case(key) && !v.trim().is_empty() {
                                        Some(v.trim().to_string())
                                    } else {
                                        None
                                    }
                                })
                            };
                            find("https").or_else(|| find("http"))
                        } else {
                            Some(s.to_string())
                        };
                        if let Some(p) = pick {
                            return Some(if p.contains("://") { p } else { format!("http://{p}") });
                        }
                    }
                }
            }
        }
    }
    None
}

fn is_local_url(url: &str) -> bool {
    let lower = url.to_ascii_lowercase();
    lower.contains("://127.0.0.1") || lower.contains("://localhost") || lower.contains("://[::1]")
}

fn agent(url: &str, read_timeout: u64) -> ureq::Agent {
    let mut b = ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(12))
        .timeout_read(Duration::from_secs(read_timeout))
        .user_agent(UA);
    // HTTPS 走 Windows 原生 TLS（schannel，系统证书库）
    if let Ok(c) = ureq::native_tls::TlsConnector::new() {
        b = b.tls_connector(std::sync::Arc::new(c));
    }
    if !is_local_url(url) {
        if let Some(p) = system_proxy() {
            if let Ok(px) = ureq::Proxy::new(&p) {
                b = b.proxy(px);
            }
        }
    }
    b.build()
}

/// 拉文本（清单）。api.github.com 自动带 raw 媒体类型，拿到的是文件原文而不是 base64 JSON。
pub fn get_text(url: &str) -> Result<String, String> {
    let a = agent(url, 12);
    let accept = if url.starts_with("https://api.github.com/") { "application/vnd.github.raw+json" } else { "*/*" };
    match a.get(url).set("Accept", accept).call() {
        Ok(r) => r.into_string().map_err(|e| format!("读取失败: {e}")),
        Err(e) => Err(format!("{e}")),
    }
}

/// 识别 GitHub 地址，拆成 (owner, repo, branch, path)。
/// 支持：仓库主页、blob 链接、raw.githubusercontent.com 链接。
fn parse_github(url: &str) -> Option<(String, String, String, String)> {
    let u = url.trim().trim_end_matches('/');
    let rest = u.strip_prefix("https://").or_else(|| u.strip_prefix("http://")).unwrap_or(u);
    let rest = rest.strip_prefix("www.").unwrap_or(rest);
    if let Some(r) = rest.strip_prefix("raw.githubusercontent.com/") {
        let mut it = r.splitn(4, '/');
        let owner = it.next()?.to_string();
        let repo = it.next()?.to_string();
        let branch = it.next()?.to_string();
        if owner.is_empty() || repo.is_empty() || branch.is_empty() {
            return None;
        }
        let path = it.next().unwrap_or("manifest.json");
        let path = if path.is_empty() { "manifest.json".to_string() } else { path.to_string() };
        return Some((owner, repo, branch, path));
    }
    if let Some(r) = rest.strip_prefix("github.com/") {
        let parts: Vec<&str> = r.split('/').filter(|x| !x.is_empty()).collect();
        if parts.len() < 2 {
            return None;
        }
        let owner = parts[0].to_string();
        let repo = parts[1].trim_end_matches(".git").to_string();
        if parts.len() >= 5 && (parts[2] == "blob" || parts[2] == "raw") {
            let branch = parts[3].to_string();
            let path = parts[4..].join("/");
            return Some((owner, repo, branch, path));
        }
        // 仓库主页：默认 main 分支的 manifest.json
        return Some((owner, repo, "main".to_string(), "manifest.json".to_string()));
    }
    None
}

/// 把用户填的地址展开成一组候选拉取地址。
/// 实测国内直连：raw.githubusercontent.com / cdn.jsdelivr.net 会被重置，
/// api.github.com、fastly/gcore.jsdelivr.net、gh-proxy 一般能通；所以多路并发、谁先成功用谁。
/// 非 GitHub 的普通地址（自建服务器 / 本地调试）原样返回。
pub fn manifest_candidates(input: &str) -> Vec<String> {
    let s = input.trim();
    if s.is_empty() {
        return Vec::new();
    }
    match parse_github(s) {
        Some((owner, repo, branch, path)) => {
            let raw = format!("https://raw.githubusercontent.com/{owner}/{repo}/{branch}/{path}");
            let mut v = vec![
                format!("https://api.github.com/repos/{owner}/{repo}/contents/{path}?ref={branch}"),
                raw.clone(),
                format!("https://fastly.jsdelivr.net/gh/{owner}/{repo}@{branch}/{path}"),
                format!("https://gcore.jsdelivr.net/gh/{owner}/{repo}@{branch}/{path}"),
                format!("https://cdn.jsdelivr.net/gh/{owner}/{repo}@{branch}/{path}"),
                format!("https://gh-proxy.com/{raw}"),
            ];
            v.dedup();
            v
        }
        None => vec![s.to_string()],
    }
}

/// 下载到 dest，边下边回调 (已下载字节, 总字节)。先写 .part 再改名，避免半截文件被当真。
pub fn download(
    url: &str,
    dest: &Path,
    referer: &str,
    mut on_progress: impl FnMut(u64, Option<u64>),
) -> Result<u64, String> {
    let a = agent(url, 120);
    let mut req = a.get(url).set("Accept", "*/*");
    if !referer.is_empty() {
        req = req.set("Referer", referer);
    }
    let resp = req.call().map_err(|e| format!("{e}"))?;
    let total = resp
        .header("Content-Length")
        .and_then(|s| s.trim().parse::<u64>().ok());

    if let Some(parent) = dest.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("建目录失败: {e}"))?;
    }
    let part = dest.with_extension("part");
    let mut file = File::create(&part).map_err(|e| format!("建文件失败: {e}"))?;
    let mut reader = resp.into_reader();
    let mut buf = vec![0u8; 128 * 1024];
    let mut got: u64 = 0;
    let mut last_report: u64 = 0;
    loop {
        let n = reader.read(&mut buf).map_err(|e| format!("下载中断: {e}"))?;
        if n == 0 {
            break;
        }
        file.write_all(&buf[..n]).map_err(|e| format!("写文件失败: {e}"))?;
        got += n as u64;
        // 每 256KB 或 100ms 左右上报一次，避免 UI 事件刷屏
        if got - last_report >= 256 * 1024 {
            last_report = got;
            on_progress(got, total);
        }
    }
    file.flush().ok();
    drop(file);
    on_progress(got, total);
    if let Some(t) = total {
        if got < t {
            let _ = std::fs::remove_file(&part);
            return Err(format!("下载不完整（{got}/{t} 字节）"));
        }
    }
    std::fs::rename(&part, dest).map_err(|e| format!("重命名失败: {e}"))?;
    Ok(got)
}