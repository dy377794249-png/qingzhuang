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
                            return Some(if p.contains("://") {
                                p
                            } else {
                                format!("http://{p}")
                            });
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
    let accept = if url.starts_with("https://api.github.com/") {
        "application/vnd.github.raw+json"
    } else {
        "*/*"
    };
    match a.get(url).set("Accept", accept).call() {
        Ok(r) => r.into_string().map_err(|e| format!("读取失败: {e}")),
        Err(e) => Err(format!("{e}")),
    }
}

/// 一条候选清单地址；cached=true 表示 jsDelivr 这类可能拿到旧缓存的 CDN 源。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Candidate {
    pub url: String,
    pub cached: bool,
}

impl Candidate {
    fn fresh(url: String) -> Self {
        Self { url, cached: false }
    }
    fn cached(url: String) -> Self {
        Self { url, cached: true }
    }
}

/// 识别 GitHub 地址，拆成 (owner, repo, branch, path)。
/// branch 为 None 表示用户只给了仓库主页，不知道默认分支是 main 还是 master。
/// 支持：仓库主页、blob 链接、raw.githubusercontent.com 链接。
fn parse_github(url: &str) -> Option<(String, String, Option<String>, String)> {
    let u = url.trim().trim_end_matches('/');
    let rest = u
        .strip_prefix("https://")
        .or_else(|| u.strip_prefix("http://"))
        .unwrap_or(u);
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
        let path = if path.is_empty() {
            "manifest.json".to_string()
        } else {
            path.to_string()
        };
        return Some((owner, repo, Some(branch), path));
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
            return Some((owner, repo, Some(branch), path));
        }
        // 仓库主页：默认分支可能是 main 或 master，两个都放进候选
        return Some((owner, repo, None, "manifest.json".to_string()));
    }
    None
}

fn github_candidates(owner: &str, repo: &str, branch: &str, path: &str) -> Vec<Candidate> {
    let raw = format!("https://raw.githubusercontent.com/{owner}/{repo}/{branch}/{path}");
    vec![
        Candidate::fresh(format!(
            "https://api.github.com/repos/{owner}/{repo}/contents/{path}?ref={branch}"
        )),
        Candidate::fresh(raw.clone()),
        Candidate::cached(format!(
            "https://fastly.jsdelivr.net/gh/{owner}/{repo}@{branch}/{path}"
        )),
        Candidate::cached(format!(
            "https://gcore.jsdelivr.net/gh/{owner}/{repo}@{branch}/{path}"
        )),
        Candidate::cached(format!(
            "https://cdn.jsdelivr.net/gh/{owner}/{repo}@{branch}/{path}"
        )),
        Candidate::fresh(format!("https://gh-proxy.com/{raw}")),
    ]
}

/// 把用户填的地址展开成一组候选拉取地址。
/// 实测国内直连：raw.githubusercontent.com / cdn.jsdelivr.net 会被重置，
/// api.github.com、fastly/gcore.jsdelivr.net、gh-proxy 一般能通；所以多路并发、谁先成功用谁。
/// 非 GitHub 的普通地址（自建服务器 / 本地调试）原样返回。
pub fn manifest_candidates(input: &str) -> Vec<Candidate> {
    let s = input.trim();
    if s.is_empty() {
        return Vec::new();
    }
    match parse_github(s) {
        Some((owner, repo, Some(branch), path)) => github_candidates(&owner, &repo, &branch, &path),
        Some((owner, repo, None, path)) => {
            // 仓库主页：并发尝试 main 和 master，兼容用不同默认分支的仓库
            let mut v = github_candidates(&owner, &repo, "main", &path);
            v.extend(github_candidates(&owner, &repo, "master", &path));
            let mut seen = std::collections::HashSet::new();
            v.retain(|c| seen.insert(c.url.clone()));
            v
        }
        None => vec![Candidate::fresh(s.to_string())],
    }
}

/// 并发下载连接数（大文件时使用）
const RANGE_THREADS: usize = 12;
/// 小于这个大小就不折腾分段了
const RANGE_MIN_SIZE: u64 = 2 * 1024 * 1024;

/// 解析 `Content-Range: bytes 0-0/164332080` 里的总大小
fn parse_content_range_total(v: &str) -> Option<u64> {
    let total = v.rsplit('/').next()?.trim();
    total.parse::<u64>().ok()
}

/// 把文件按总大小切成若干段（每段长度相近），返回 (start, end) 闭区间列表
fn plan_ranges(total: u64, max_threads: usize) -> Vec<(u64, u64)> {
    if total == 0 || max_threads == 0 {
        return Vec::new();
    }
    let threads = if total >= 32 * 1024 * 1024 {
        max_threads
    } else if total >= 8 * 1024 * 1024 {
        max_threads.min(6)
    } else {
        2
    };
    let chunk = total.div_ceil(threads as u64).max(1);
    let mut out = Vec::new();
    let mut start = 0u64;
    while start < total {
        let end = (start + chunk - 1).min(total - 1);
        out.push((start, end));
        start = end + 1;
    }
    out
}

#[cfg(windows)]
fn write_at(file: &File, buf: &[u8], off: u64) -> std::io::Result<usize> {
    use std::os::windows::fs::FileExt;
    file.seek_write(buf, off)
}

#[cfg(unix)]
fn write_at(file: &File, buf: &[u8], off: u64) -> std::io::Result<usize> {
    use std::os::unix::fs::FileExt;
    file.write_at(buf, off)
}

/// 在指定偏移写入全部字节（并发分段下载时各线程写各自的区间）
fn write_all_at(file: &File, mut buf: &[u8], mut off: u64) -> std::io::Result<()> {
    while !buf.is_empty() {
        let n = write_at(file, buf, off)?;
        if n == 0 {
            return Err(std::io::Error::new(
                std::io::ErrorKind::WriteZero,
                "write zero bytes",
            ));
        }
        buf = &buf[n..];
        off += n as u64;
    }
    Ok(())
}

/// 探测服务器是否支持 Range，支持时返回文件总大小
fn probe_range(url: &str, referer: &str) -> Result<Option<u64>, String> {
    let a = agent(url, 30);
    let mut req = a.get(url).set("Accept", "*/*").set("Range", "bytes=0-0");
    if !referer.is_empty() {
        req = req.set("Referer", referer);
    }
    match req.call() {
        Ok(resp) => {
            if resp.status() != 206 {
                return Ok(None);
            }
            let total = resp
                .header("Content-Range")
                .and_then(parse_content_range_total);
            drop(resp);
            Ok(total)
        }
        Err(_) => Ok(None),
    }
}

/// 下载到 dest，边下边回调 (已下载字节, 总字节)。先写 .part 再改名，避免半截文件被当真。
/// 大文件且服务器支持 Range 时自动多连接并发分段下载；否则回退单连接。
pub fn download(
    url: &str,
    dest: &Path,
    referer: &str,
    mut on_progress: impl FnMut(u64, Option<u64>),
) -> Result<u64, String> {
    if let Some(parent) = dest.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("建目录失败: {e}"))?;
    }
    // 先探测是否支持 Range（顺便拿到文件总大小）
    let ranged_total = match probe_range(url, referer) {
        Ok(Some(total)) if total >= RANGE_MIN_SIZE => Some(total),
        _ => None,
    };
    if let Some(total) = ranged_total {
        match download_ranged(url, dest, referer, total, &mut on_progress) {
            Ok(n) => return Ok(n),
            Err(e) => {
                // 分段下载失败：清理半成品，回退单连接再试一次
                let _ = std::fs::remove_file(dest.with_extension("part"));
                return match download_single(url, dest, referer, &mut on_progress) {
                    Ok(n) => Ok(n),
                    Err(e2) => Err(format!("分段失败：{e}；单连接重试也失败：{e2}")),
                };
            }
        }
    }
    download_single(url, dest, referer, &mut on_progress)
}

/// 单连接下载（流式写 .part）
fn download_single(
    url: &str,
    dest: &Path,
    referer: &str,
    on_progress: &mut dyn FnMut(u64, Option<u64>),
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

    let part = dest.with_extension("part");
    let result = (|| -> Result<u64, String> {
        let mut file = File::create(&part).map_err(|e| format!("建文件失败: {e}"))?;
        let mut reader = resp.into_reader();
        let mut buf = vec![0u8; 256 * 1024];
        let mut got: u64 = 0;
        let mut last_report: u64 = 0;
        loop {
            let n = reader
                .read(&mut buf)
                .map_err(|e| format!("下载中断: {e}"))?;
            if n == 0 {
                break;
            }
            file.write_all(&buf[..n])
                .map_err(|e| format!("写文件失败: {e}"))?;
            got += n as u64;
            // 每 256KB 左右上报一次，避免 UI 事件刷屏
            if got - last_report >= 256 * 1024 {
                last_report = got;
                on_progress(got, total);
            }
        }
        file.flush().map_err(|e| format!("写文件失败: {e}"))?;
        drop(file);
        on_progress(got, total);
        if let Some(t) = total {
            if got < t {
                return Err(format!("下载不完整（{got}/{t} 字节）"));
            }
        }
        std::fs::rename(&part, dest).map_err(|e| format!("重命名失败: {e}"))?;
        Ok(got)
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&part);
    }
    result
}

/// 多连接并发分段下载（服务器已确认支持 Range）
fn download_ranged(
    url: &str,
    dest: &Path,
    referer: &str,
    total: u64,
    on_progress: &mut dyn FnMut(u64, Option<u64>),
) -> Result<u64, String> {
    use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
    use std::sync::{mpsc, Arc};

    let part = dest.with_extension("part");
    let ranges = plan_ranges(total, RANGE_THREADS);
    if ranges.is_empty() {
        return Err("文件大小无效".into());
    }
    {
        let f = File::create(&part).map_err(|e| format!("建文件失败: {e}"))?;
        f.set_len(total)
            .map_err(|e| format!("预分配文件失败: {e}"))?;
    }
    let got = Arc::new(AtomicU64::new(0));
    let cancel = Arc::new(AtomicBool::new(false));
    let (tx, rx) = mpsc::channel::<Result<(), String>>();
    let pending = ranges.len();
    for (start, end) in ranges {
        let tx = tx.clone();
        let got = Arc::clone(&got);
        let cancel = Arc::clone(&cancel);
        let url = url.to_string();
        let referer = referer.to_string();
        let part = part.clone();
        std::thread::spawn(move || {
            let mut last_err = String::from("未知错误");
            for attempt in 0..3u32 {
                if cancel.load(Ordering::Relaxed) {
                    let _ = tx.send(Err("已取消".into()));
                    return;
                }
                let a = agent(&url, 120);
                let mut req = a
                    .get(&url)
                    .set("Accept", "*/*")
                    .set("Range", &format!("bytes={start}-{end}"));
                if !referer.is_empty() {
                    req = req.set("Referer", &referer);
                }
                let r = (|| -> Result<(), String> {
                    let resp = req.call().map_err(|e| format!("{e}"))?;
                    if resp.status() != 206 {
                        return Err(format!("分段请求返回 HTTP {}", resp.status()));
                    }
                    let file = std::fs::OpenOptions::new()
                        .write(true)
                        .open(&part)
                        .map_err(|e| format!("打开临时文件失败: {e}"))?;
                    let mut reader = resp.into_reader();
                    let mut buf = vec![0u8; 256 * 1024];
                    let mut off = start;
                    loop {
                        if cancel.load(Ordering::Relaxed) {
                            return Err("已取消".into());
                        }
                        let n = reader
                            .read(&mut buf)
                            .map_err(|e| format!("下载中断: {e}"))?;
                        if n == 0 {
                            break;
                        }
                        write_all_at(&file, &buf[..n], off)
                            .map_err(|e| format!("写文件失败: {e}"))?;
                        off += n as u64;
                        got.fetch_add(n as u64, Ordering::Relaxed);
                    }
                    if off != end + 1 {
                        return Err(format!(
                            "分段不完整（{}/{} 字节）",
                            off - start,
                            end - start + 1
                        ));
                    }
                    Ok(())
                })();
                match r {
                    Ok(()) => {
                        let _ = tx.send(Ok(()));
                        return;
                    }
                    Err(e) => {
                        last_err = e;
                        if attempt < 2 {
                            std::thread::sleep(Duration::from_millis(400));
                        }
                    }
                }
            }
            cancel.store(true, Ordering::Relaxed);
            let _ = tx.send(Err(last_err));
        });
    }
    drop(tx);
    let mut done = 0usize;
    let mut first_err: Option<String> = None;
    while done < pending {
        match rx.recv_timeout(Duration::from_millis(120)) {
            Ok(Ok(())) => done += 1,
            Ok(Err(e)) => {
                if first_err.is_none() {
                    first_err = Some(e);
                }
                done += 1;
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        }
        on_progress(got.load(Ordering::Relaxed).min(total), Some(total));
    }
    if let Some(e) = first_err {
        let _ = std::fs::remove_file(&part);
        return Err(format!("分段下载失败：{e}"));
    }
    let written = got.load(Ordering::Relaxed);
    if written < total {
        let _ = std::fs::remove_file(&part);
        return Err(format!("下载不完整（{written}/{total} 字节）"));
    }
    on_progress(total, Some(total));
    std::fs::rename(&part, dest).map_err(|e| format!("重命名失败: {e}"))?;
    Ok(total)
}

/// 计算文件的 SHA-256（小写十六进制），用于清单里填写了 sha256 时的完整性校验。
pub fn sha256_file(path: &Path) -> Result<String, String> {
    use sha2::{Digest, Sha256};
    let mut f = File::open(path).map_err(|e| format!("打开文件失败: {e}"))?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 128 * 1024];
    loop {
        let n = f.read(&mut buf).map_err(|e| format!("读取文件失败: {e}"))?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(format!("{:x}", hasher.finalize()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn sha256_file_matches_known_vector() {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let p = std::env::temp_dir().join(format!("qz-sha-{}-{nanos}.bin", std::process::id()));
        std::fs::write(&p, b"abc").unwrap();
        let got = sha256_file(&p).unwrap();
        let _ = std::fs::remove_file(&p);
        assert_eq!(
            got,
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn repo_home_expands_to_both_main_and_master() {
        let c = manifest_candidates("https://github.com/alice/my-store");
        assert_eq!(c.len(), 12);
        assert!(c.iter().any(|x| x.url.contains("ref=main") && !x.cached));
        assert!(c.iter().any(|x| x.url.contains("ref=master") && !x.cached));
        assert!(c.iter().any(|x| x
            .url
            .contains("raw.githubusercontent.com/alice/my-store/main/manifest.json")
            && !x.cached));
        assert!(c.iter().any(|x| x
            .url
            .contains("raw.githubusercontent.com/alice/my-store/master/manifest.json")
            && !x.cached));
        assert_eq!(c.iter().filter(|x| x.cached).count(), 6);
    }

    #[test]
    fn blob_and_raw_links_keep_explicit_branch() {
        let c =
            manifest_candidates("https://github.com/alice/my-store/blob/dev/data/manifest.json");
        assert_eq!(c.len(), 6);
        let has_dev = |u: &str| u.contains("/dev/") || u.contains("@dev/") || u.contains("ref=dev");
        assert!(c.iter().all(|x| has_dev(&x.url)));
        assert!(!c.iter().any(|x| x.url.contains("/main/")
            || x.url.contains("@main/")
            || x.url.contains("/master/")
            || x.url.contains("@master/")));
        let r = manifest_candidates(
            "https://raw.githubusercontent.com/alice/my-store/main/manifest.json",
        );
        assert_eq!(r.len(), 6);
        let has_main =
            |u: &str| u.contains("/main/") || u.contains("@main/") || u.contains("ref=main");
        assert!(r.iter().all(|x| has_main(&x.url)));
    }

    #[test]
    fn plain_url_is_returned_as_is() {
        let c = manifest_candidates("https://example.com/my/manifest.json");
        assert_eq!(
            c,
            vec![Candidate {
                url: "https://example.com/my/manifest.json".into(),
                cached: false
            }]
        );
        assert!(manifest_candidates("   ").is_empty());
    }

    #[test]
    fn content_range_total_parses() {
        assert_eq!(
            parse_content_range_total("bytes 0-0/164332080"),
            Some(164332080)
        );
        assert_eq!(parse_content_range_total("bytes 0-0/*"), None);
        assert_eq!(parse_content_range_total("garbage"), None);
    }

    #[test]
    fn plan_ranges_covers_whole_file_without_gaps() {
        for total in [2u64 << 20, 8 << 20, 33 << 20, 164_332_080] {
            let ranges = plan_ranges(total, 12);
            assert!(!ranges.is_empty());
            assert_eq!(ranges[0].0, 0);
            assert_eq!(ranges.last().unwrap().1, total - 1);
            for w in ranges.windows(2) {
                assert_eq!(w[0].1 + 1, w[1].0, "段之间不能有空隙");
            }
        }
        assert!(plan_ranges(0, 12).is_empty());
    }
}
