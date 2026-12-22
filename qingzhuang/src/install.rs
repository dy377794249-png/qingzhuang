use crate::model::{Item, Paths};
use crate::net;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::mpsc::Sender;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Phase {
    Downloading,
    WaitingElevation,
    Installing,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DoneKind {
    Install,
    Uninstall,
}

#[derive(Debug, Clone)]
#[allow(dead_code)]
pub enum Ev {
    Started(String),
    Progress {
        id: String,
        phase: Phase,
        got: u64,
        total: Option<u64>,
        note: String,
    },
    Done {
        id: String,
        ok: bool,
        message: String,
        kind: DoneKind,
    },
    Toast {
        text: String,
        ok: bool,
    },
    /// 精简组件：Appx 包列表扫描完成（PackageFamilyName）
    CompScanDone(Vec<String>),
    CompDone {
        id: String,
        ok: bool,
        message: String,
    },
    /// 远端清单拉取结果
    RemoteManifest(Result<String, String>),
}

/// 交给提权子进程（--worker）执行的最小任务
#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct Job {
    pub program: String,
    /// 旧格式：普通参数列表（兼容旧版残留的任务文件）
    #[serde(default)]
    pub args: Vec<String>,
    /// 已按各安装器要求拼好的完整参数字符串：worker 用 raw_arg 原样传给安装器，
    /// 不再经过 Rust 的"含空格就整体加引号"处理（那会破坏 NSIS `/D=` 等参数）
    #[serde(default)]
    pub raw_args: String,
    /// 启动安装器前需要（以管理员身份）确保存在的安装目录
    #[serde(default)]
    pub ensure_dir: String,
}

fn send(tx: &Sender<Ev>, ev: Ev) {
    let _ = tx.send(ev);
}

fn progress(tx: &Sender<Ev>, id: &str, phase: Phase, got: u64, total: Option<u64>, note: &str) {
    send(
        tx,
        Ev::Progress {
            id: id.to_string(),
            phase,
            got,
            total,
            note: note.to_string(),
        },
    );
}

// ---------------------------------------------------------------------------
// 提权子进程
// ---------------------------------------------------------------------------

/// 以管理员身份启动一个任务并等它结束；返回 worker 进程自身的退出码
pub fn launch_elevated_job(job_path: &Path) -> Result<i32, String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    // 自动化测试用：调用方已经具备管理员权限时直接拉起 worker，避免重复 UAC
    if std::env::var("QZ_TEST_DIRECT_WORKER").ok().as_deref() == Some("1") {
        let status = std::process::Command::new(&exe)
            .arg("--worker")
            .arg(job_path)
            .status()
            .map_err(|e| format!("启动测试 worker 失败：{e}"))?;
        return Ok(status.code().unwrap_or(-1));
    }
    let params = format!("--worker \"{}\"", job_path.to_string_lossy());
    // worker 本身是无窗口的 GUI 程序；这里用正常显示方式启动，
    // 以便没有静默参数的「交互式安装器」能正常把向导窗口弹出来
    shell_execute_wait(&exe.to_string_lossy(), &params, "runas", true)
}

/// 结果文件协议：纯数字 = 安装器退出码；`ERR:<原因>` = worker 阶段失败；其余/缺失 = 没有回传
fn parse_job_result(text: &str) -> Option<Result<i32, String>> {
    let t = text.trim();
    if t.is_empty() {
        return None;
    }
    if let Ok(code) = t.parse::<i32>() {
        return Some(Ok(code));
    }
    if let Some(msg) = t.strip_prefix("ERR:") {
        return Some(Err(msg.trim().to_string()));
    }
    None
}

/// --worker 入口：读 job、准备目录、跑安装器、把结果写入 <job>.result
pub fn run_worker(job_path: &str) {
    let result_path = format!("{job_path}.result");
    let outcome = (|| -> Result<i32, String> {
        let text =
            std::fs::read_to_string(job_path).map_err(|e| format!("读取任务文件失败: {e}"))?;
        let job: Job = serde_json::from_str(&text).map_err(|e| format!("解析任务文件失败: {e}"))?;
        if !job.ensure_dir.trim().is_empty() {
            std::fs::create_dir_all(&job.ensure_dir)
                .map_err(|e| format!("创建安装目录失败（{}）：{e}", job.ensure_dir))?;
        }
        let mut cmd = Command::new(&job.program);
        if !job.raw_args.is_empty() {
            #[cfg(windows)]
            {
                use std::os::windows::process::CommandExt;
                cmd.raw_arg(&job.raw_args);
            }
            #[cfg(not(windows))]
            {
                cmd.args(job.raw_args.split_whitespace());
            }
        } else {
            cmd.args(&job.args);
        }
        match cmd.status() {
            Ok(s) => Ok(s.code().unwrap_or(-1)),
            Err(e) => Err(format!("无法启动安装程序（{}）：{e}", job.program)),
        }
    })();
    let text = match outcome {
        Ok(code) => code.to_string(),
        Err(msg) => format!("ERR:{msg}"),
    };
    let _ = std::fs::write(&result_path, text);
}

/// 写一份 job 并提权执行，返回 worker 记录的退出码
pub fn run_elevated_job(paths: &Paths, tag: &str, job: &Job) -> Result<Option<i32>, String> {
    let job_path = paths.cache().join(format!("job-{tag}.json"));
    let result_path = PathBuf::from(format!("{}.result", job_path.display()));
    let _ = std::fs::remove_file(&result_path);
    std::fs::write(
        &job_path,
        serde_json::to_string(job).map_err(|e| e.to_string())?,
    )
    .map_err(|e| format!("写任务文件失败: {e}"))?;
    let r = launch_elevated_job(&job_path);
    let outcome = std::fs::read_to_string(&result_path)
        .ok()
        .and_then(|s| parse_job_result(&s));
    let _ = std::fs::remove_file(&job_path);
    let _ = std::fs::remove_file(&result_path);
    r?;
    match outcome {
        Some(Ok(code)) => Ok(Some(code)),
        Some(Err(e)) => Err(e),
        None => Ok(None),
    }
}

// ---------------------------------------------------------------------------
// 软件中心：下载 → 安装
// ---------------------------------------------------------------------------

pub fn install_queue(paths: Paths, items: Vec<Item>, dir_override: Option<String>, tx: Sender<Ev>) {
    std::thread::spawn(move || {
        paths.ensure();
        let mut ok_count = 0usize;
        let mut fail_count = 0usize;
        // 单个安装时用户可以临时指定目录；批量安装走每款软件的默认目录。
        // 路径先校验：不合法立刻报出具体原因，避免白白下载安装包。
        let mut target: Option<PathBuf> = None;
        let mut target_err: Option<String> = None;
        if let Some(d) = dir_override.as_deref() {
            if !d.trim().is_empty() {
                match crate::model::validate_install_dir(d) {
                    Ok(norm) => target = Some(PathBuf::from(norm)),
                    Err(e) => target_err = Some(e),
                }
            }
        }
        for it in items {
            if let Some(e) = &target_err {
                fail_count += 1;
                send(
                    &tx,
                    Ev::Done {
                        id: it.id.clone(),
                        ok: false,
                        message: e.clone(),
                        kind: DoneKind::Install,
                    },
                );
                continue;
            }
            send(&tx, Ev::Started(it.id.clone()));
            match install_one(&paths, &it, target.as_deref(), &tx) {
                Ok(msg) => {
                    ok_count += 1;
                    send(
                        &tx,
                        Ev::Done {
                            id: it.id.clone(),
                            ok: true,
                            message: msg,
                            kind: DoneKind::Install,
                        },
                    );
                }
                Err(e) => {
                    fail_count += 1;
                    send(
                        &tx,
                        Ev::Done {
                            id: it.id.clone(),
                            ok: false,
                            message: e,
                            kind: DoneKind::Install,
                        },
                    );
                }
            }
        }
        let msg = if fail_count == 0 {
            format!("全部完成，共安装 {ok_count} 个")
        } else {
            format!("完成：成功 {ok_count} 个，失败 {fail_count} 个（点击失败的软件查看错误代码）")
        };
        send(
            &tx,
            Ev::Toast {
                text: msg,
                ok: fail_count == 0,
            },
        );
    });
}

/// 这款软件的安装器是否支持「装到指定目录」
pub fn honors_dir(it: &Item) -> bool {
    match it.installer.as_str() {
        "portable" | "nsis" | "inno" | "msi" => true,
        "custom" => !it.dir_args.is_empty(),
        _ => !it.dir_args.is_empty(),
    }
}

/// Windows 命令行单个参数的转义（与 Rust 标准库规则一致）
fn quote_win_arg(arg: &str) -> String {
    if !arg.is_empty() && !arg.chars().any(|c| matches!(c, ' ' | '\t' | '"')) {
        return arg.to_string();
    }
    let mut out = String::from("\"");
    let mut backslashes = 0usize;
    for ch in arg.chars() {
        match ch {
            '\\' => backslashes += 1,
            '"' => {
                out.push_str(&"\\".repeat(backslashes * 2 + 1));
                out.push('"');
                backslashes = 0;
            }
            _ => {
                if backslashes > 0 {
                    out.push_str(&"\\".repeat(backslashes));
                    backslashes = 0;
                }
                out.push(ch);
            }
        }
    }
    if backslashes > 0 {
        out.push_str(&"\\".repeat(backslashes * 2));
    }
    out.push('"');
    out
}

/// 生成「把安装目录告诉安装器」的原始参数（不经过自动加引号）：
/// 清单里写了 dirArgs 模板就按模板（{dir} 替换成目录）；否则按 installer 类型自动给。
/// NSIS 的 `/D=` 必须原样放在最后且不能带引号；Inno / MSI 的目录参数需要自己带引号。
fn dir_args_raw(it: &Item, dir: &str) -> Vec<String> {
    if !it.dir_args.is_empty() {
        return it
            .dir_args
            .iter()
            .map(|a| a.replace("{dir}", dir))
            .collect();
    }
    match it.installer.as_str() {
        "nsis" => vec![format!("/D={dir}")],
        "inno" => vec![format!("/DIR=\"{dir}\"")],
        "msi" => vec![format!("INSTALLDIR=\"{dir}\"")],
        _ => Vec::new(),
    }
}

/// 拼出交给提权 worker 的完整任务：普通参数按 Windows 规则转义，
/// 目录参数原样拼在最后，worker 用 raw_arg 一次性传给安装器。
pub fn build_install_job(it: &Item, dest: &Path, dir: &Path) -> Job {
    let dir_text = dir.to_string_lossy().to_string();
    let mut raw_parts: Vec<String> = Vec::new();
    let program = if it.installer == "msi" {
        raw_parts.push("/i".to_string());
        raw_parts.push(quote_win_arg(&dest.to_string_lossy()));
        for a in &it.silent_args {
            raw_parts.push(quote_win_arg(a));
        }
        "msiexec.exe".to_string()
    } else {
        for a in &it.silent_args {
            raw_parts.push(quote_win_arg(a));
        }
        dest.to_string_lossy().to_string()
    };
    // 目录参数必须是最后一批（NSIS 规定 /D= 必须位于命令行最后）
    for a in dir_args_raw(it, &dir_text) {
        raw_parts.push(a);
    }
    Job {
        program,
        args: Vec::new(),
        raw_args: raw_parts.join(" "),
        ensure_dir: dir_text,
    }
}

fn verify_sha256(path: &Path, expected: &str) -> Result<(), String> {
    let want = expected.trim();
    if want.is_empty() {
        return Ok(());
    }
    let got = net::sha256_file(path)?;
    if got.eq_ignore_ascii_case(want) {
        Ok(())
    } else {
        Err(format!("SHA-256 校验失败（清单 {want}，实际 {got}）"))
    }
}

/// 删除一个缓存文件，并把缓存目录里因此变空的父目录收掉（不会碰缓存目录以外的文件）。
fn cleanup_cache_entry(paths: &Paths, file: &Path) {
    let cache = paths.cache();
    if !file.starts_with(&cache) {
        return;
    }
    let _ = std::fs::remove_file(file);
    let mut cur = file.parent().map(Path::to_path_buf);
    while let Some(dir) = cur {
        if dir == cache || !dir.starts_with(&cache) {
            break;
        }
        if std::fs::remove_dir(&dir).is_err() {
            break;
        }
        cur = dir.parent().map(Path::to_path_buf);
    }
}

fn install_one(
    paths: &Paths,
    it: &Item,
    target: Option<&Path>,
    tx: &Sender<Ev>,
) -> Result<String, String> {
    if it.url.is_empty() {
        return Err("清单里还没有这条的下载地址".into());
    }
    // 先确定并校验安装目录：路径不合法时在下载前就报错，省得白下载几十 MB
    let raw_dir = match target {
        Some(p) => p.to_string_lossy().to_string(),
        None => paths.app_dir(it).to_string_lossy().to_string(),
    };
    let dir = PathBuf::from(crate::model::validate_install_dir(&raw_dir)?);
    let file_name = crate::model::download_file_name(it);
    let dest = paths.cache_file_for(it, &file_name);

    let mut cached = dest.metadata().map(|m| m.len() > 1024).unwrap_or(false);
    if cached && verify_sha256(&dest, &it.sha256).is_err() {
        // 旧缓存和清单里的 SHA-256 对不上：删掉重新下载
        cleanup_cache_entry(paths, &dest);
        cached = false;
    }
    if !cached {
        let mut urls = vec![it.url.clone()];
        urls.extend(it.mirrors.iter().cloned());
        let mut last_err = String::from("没有可用地址");
        let mut success = false;
        for (i, url) in urls.iter().enumerate() {
            progress(
                tx,
                &it.id,
                Phase::Downloading,
                0,
                None,
                if i == 0 {
                    "正在连接"
                } else {
                    "换备用地址重试"
                },
            );
            let r = net::download(url, &dest, &it.homepage, |got, total| {
                progress(tx, &it.id, Phase::Downloading, got, total, "");
            });
            match r {
                Ok(_) => match verify_sha256(&dest, &it.sha256) {
                    Ok(()) => {
                        success = true;
                        break;
                    }
                    Err(e) => {
                        cleanup_cache_entry(paths, &dest);
                        last_err = e;
                    }
                },
                Err(e) => last_err = e,
            }
        }
        if !success {
            return Err(format!("下载失败：{last_err}"));
        }
    }

    if it.installer == "portable" {
        return install_portable(paths, it, &dest, &dir);
    }

    let job = build_install_job(it, &dest, &dir);
    let job_path = paths.cache().join(format!("job-{}.json", it.id));
    let result_path = PathBuf::from(format!("{}.result", job_path.display()));
    let _ = std::fs::remove_file(&result_path);
    std::fs::write(
        &job_path,
        serde_json::to_string(&job).map_err(|e| e.to_string())?,
    )
    .map_err(|e| format!("写任务文件失败: {e}"))?;

    progress(
        tx,
        &it.id,
        Phase::WaitingElevation,
        0,
        None,
        "等待管理员授权，弹窗请点「是」",
    );
    let launch = launch_elevated_job(&job_path);
    // chromium 安装器即使不传静默参数也会自己静默安装（例如猫眼），不要提示用户去找向导
    let interactive = it.silent_args.is_empty() && it.installer != "chromium";
    progress(
        tx,
        &it.id,
        Phase::Installing,
        0,
        None,
        if interactive {
            "正在安装：请在弹出的安装向导中完成"
        } else {
            "正在安装"
        },
    );
    let outcome = std::fs::read_to_string(&result_path)
        .ok()
        .and_then(|s| parse_job_result(&s));
    let _ = std::fs::remove_file(&job_path);
    let _ = std::fs::remove_file(&result_path);
    let worker_code = launch?;

    match outcome {
        Some(Ok(c)) if c == 0 || c == 3010 || c == 1641 => {
            cleanup_cache_entry(paths, &dest);
            Ok("安装完成".into())
        }
        Some(Ok(c)) => {
            // 安装器明确报错：保留缓存包，方便用户修正后直接重试；错误信息带退出码与十六进制
            Err(format!("安装器退出代码 {c}（0x{:08X}）", c as u32))
        }
        Some(Err(msg)) => Err(msg),
        None => Err(format!(
            "安装器没有回传结果（提权进程退出码 {worker_code}，可能被安全软件拦截或安装器被强制结束）"
        )),
    }
}

/// 自检用：直接走一遍绿色软件的落地 + 建桌面快捷方式流程
#[doc(hidden)]
pub fn selftest_install_portable(
    paths: &Paths,
    it: &Item,
    downloaded: &Path,
) -> Result<String, String> {
    let dir = paths.app_dir(it);
    install_portable(paths, it, downloaded, &dir)
}

/// 把已下载的绿色版 exe 放进目标文件夹并记录实际 exe 路径（不创建快捷方式，方便单元测试）。
fn place_portable_file(
    paths: &Paths,
    it: &Item,
    downloaded: &Path,
    dir: &Path,
) -> Result<PathBuf, String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("建目录失败: {e}"))?;
    let name = crate::model::expected_portable_exe_name(it);
    let target = dir.join(&name);
    // 只有当这个文件本来就是轻装装的同一款程序时才允许覆盖；否则拒绝覆盖用户已有文件
    if target.exists() {
        let ours = paths
            .portable_exe_for(it)
            .map(|p| p == target)
            .unwrap_or(false);
        if !ours {
            return Err(format!(
                "目标文件夹里已经有同名文件 {}，为避免覆盖请换一个安装位置",
                target.display()
            ));
        }
    }
    // 先复制到临时文件再替换，复制失败不会留下半截 exe
    let tmp = dir.join(format!(".{name}.downloading"));
    if let Err(e) = std::fs::copy(downloaded, &tmp) {
        let _ = std::fs::remove_file(&tmp);
        return Err(format!("复制失败: {e}"));
    }
    // Windows 上 rename 不能覆盖已存在的目标文件：先把旧版改名备份，成功后再删备份；
    // 新文件落位失败时把旧版恢复回去，避免升级失败把程序弄丢。
    let backup = dir.join(format!(".{name}.old"));
    if target.exists() {
        let _ = std::fs::remove_file(&backup);
        if let Err(e) = std::fs::rename(&target, &backup) {
            let _ = std::fs::remove_file(&tmp);
            return Err(format!("替换旧版程序文件失败: {e}"));
        }
    }
    if let Err(e) = std::fs::rename(&tmp, &target) {
        let _ = std::fs::remove_file(&tmp);
        if backup.exists() {
            let _ = std::fs::rename(&backup, &target);
        }
        return Err(format!("写入程序文件失败: {e}"));
    }
    let _ = std::fs::remove_file(&backup);
    cleanup_cache_entry(paths, downloaded);
    // 记住实际落地的是哪个 exe 文件（卸载时只删这个文件，不再递归删整个文件夹）
    paths.record_portable(&it.id, &target);
    Ok(target)
}

fn install_portable(
    paths: &Paths,
    it: &Item,
    downloaded: &Path,
    dir: &Path,
) -> Result<String, String> {
    let target = place_portable_file(paths, it, downloaded, dir)?;
    let message = match create_shortcut(&it.name, &target) {
        Ok(()) => "已放入安装目录，桌面快捷方式已创建".to_string(),
        Err(e) => format!("已放入安装目录，但桌面快捷方式创建失败：{e}"),
    };
    Ok(message)
}

// ---------------------------------------------------------------------------
// 卸载
// ---------------------------------------------------------------------------

pub fn uninstall_queue(paths: Paths, job: (String, Item, Option<String>), tx: Sender<Ev>) {
    std::thread::spawn(move || {
        let (id, item, uninstall_string) = job;
        let r = uninstall_one(&paths, &item, uninstall_string.as_deref());
        if r.is_ok() && item.installer != "portable" {
            // 不少卸载器是「拉起副本立刻返回」，稍等一会儿让注册表刷新
            std::thread::sleep(std::time::Duration::from_millis(1500));
        }
        match r {
            Ok(m) => send(
                &tx,
                Ev::Done {
                    id,
                    ok: true,
                    message: m,
                    kind: DoneKind::Uninstall,
                },
            ),
            Err(e) => send(
                &tx,
                Ev::Done {
                    id,
                    ok: false,
                    message: e,
                    kind: DoneKind::Uninstall,
                },
            ),
        }
    });
}

fn remove_portable_shortcut(it: &Item) {
    if let Some(desk) = Paths::desktop_dir() {
        let _ = std::fs::remove_file(desk.join(format!("{}.lnk", it.name)));
    }
}

/// 卸载绿色版：只删除安装记录指向的那一个 exe 文件，绝不递归删除整个文件夹。
/// 删除后如果所在文件夹正好变空，才顺手把空文件夹收掉；文件夹里还有别的文件就原样保留。
pub fn uninstall_portable(paths: &Paths, it: &Item) -> Result<String, String> {
    let Some(exe) = paths.portable_exe_for(it) else {
        paths.forget_portable(&it.id);
        remove_portable_shortcut(it);
        return Err("没有找到便携版程序文件；已清理安装记录和桌面快捷方式".into());
    };
    match std::fs::remove_file(&exe) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(format!("删除程序文件失败: {e}")),
    }
    if let Some(dir) = exe.parent() {
        let _ = std::fs::remove_dir(dir); // 只删空目录；非空会失败并保留
    }
    paths.forget_portable(&it.id);
    remove_portable_shortcut(it);
    Ok("已删除便携版程序文件".into())
}

fn uninstall_one(paths: &Paths, it: &Item, uninstall: Option<&str>) -> Result<String, String> {
    if it.installer == "portable" {
        return uninstall_portable(paths, it);
    }
    let us = uninstall.unwrap_or("").trim();
    if us.is_empty() {
        return Err("没有找到卸载命令，请到「设置 → 应用」里卸载".into());
    }
    let (exe, args) = split_command(us);
    let code = shell_execute_wait(&exe, &args, "runas", true)?;
    if code == 0 || code == 3010 || code == 1641 {
        Ok("已卸载".into())
    } else {
        Err(format!("卸载程序退出代码 {code}（0x{:08X}）", code as u32))
    }
}

/// 把注册表里的 UninstallString 拆成 (程序, 参数)
pub fn split_command(s: &str) -> (String, String) {
    let s = s.trim();
    if let Some(rest) = s.strip_prefix('"') {
        if let Some(i) = rest.find('"') {
            return (rest[..i].to_string(), rest[i + 1..].trim().to_string());
        }
    }
    let lower = s.to_lowercase();
    if let Some(i) = lower.find(".exe") {
        let cut = i + 4;
        return (s[..cut].to_string(), s[cut..].trim().to_string());
    }
    (s.to_string(), String::new())
}

// ---------------------------------------------------------------------------
// 系统交互
// ---------------------------------------------------------------------------

/// 用 ShellExecuteExW 启动程序并等它退出，返回退出码。
/// verb = "runas" 会弹 UAC；用户点「否」返回 Err。
pub fn shell_execute_wait(
    exe: &str,
    params: &str,
    verb: &str,
    show_window: bool,
) -> Result<i32, String> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading::{
        GetExitCodeProcess, WaitForSingleObject, INFINITE,
    };
    use windows_sys::Win32::UI::Shell::{
        ShellExecuteExW, SEE_MASK_FLAG_NO_UI, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{SW_HIDE, SW_SHOWNORMAL};

    let wide = |s: &str| -> Vec<u16> {
        std::ffi::OsStr::new(s)
            .encode_wide()
            .chain(std::iter::once(0))
            .collect()
    };
    let verb_w = wide(verb);
    let file_w = wide(exe);
    let params_w = wide(params);

    unsafe {
        // 后台线程里第一次调用 ShellExecuteEx 前初始化 COM（STA），失败可忽略
        let _ = windows_sys::Win32::System::Com::CoInitializeEx(
            std::ptr::null(),
            windows_sys::Win32::System::Com::COINIT_APARTMENTTHREADED as u32,
        );
        let mut sei: SHELLEXECUTEINFOW = std::mem::zeroed();
        sei.cbSize = std::mem::size_of::<SHELLEXECUTEINFOW>() as u32;
        sei.fMask = SEE_MASK_NOCLOSEPROCESS | SEE_MASK_FLAG_NO_UI;
        sei.lpVerb = verb_w.as_ptr();
        sei.lpFile = file_w.as_ptr();
        sei.lpParameters = if params.is_empty() {
            std::ptr::null()
        } else {
            params_w.as_ptr()
        };
        sei.nShow = if show_window { SW_SHOWNORMAL } else { SW_HIDE };
        if ShellExecuteExW(&mut sei) == 0 {
            let e = std::io::Error::last_os_error();
            return Err(match e.raw_os_error().unwrap_or(0) {
                1223 => "已取消管理员授权（错误代码 1223）".to_string(),
                c => format!("启动失败（错误代码 {c}）"),
            });
        }
        if sei.hProcess.is_null() {
            return Err("无法获取进程句柄".into());
        }
        WaitForSingleObject(sei.hProcess, INFINITE);
        let mut code: u32 = 0;
        GetExitCodeProcess(sei.hProcess, &mut code);
        CloseHandle(sei.hProcess);
        Ok(code as i32)
    }
}

/// 用系统默认浏览器打开网址（保留给后续扩展）
#[allow(dead_code)]
pub fn open_url(url: &str) {
    let _ = shell_execute_wait(url, "", "open", true);
}

fn hidden_command(program: &str) -> Command {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let mut c = Command::new(program);
    c.creation_flags(CREATE_NO_WINDOW);
    c
}

/// 跑一段 PowerShell 脚本，返回 (退出码, stdout, stderr)
pub fn powershell_status(script: &str) -> Result<(i32, String, String), String> {
    let out = hidden_command("powershell.exe")
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-ExecutionPolicy",
            "Bypass",
            "-Command",
            script,
        ])
        .output()
        .map_err(|e| format!("无法启动 PowerShell: {e}"))?;
    Ok((
        out.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&out.stdout).to_string(),
        String::from_utf8_lossy(&out.stderr).to_string(),
    ))
}

/// 跑一段 PowerShell 脚本，成功返回 stdout，失败返回 stderr
pub fn powershell(script: &str) -> Result<String, String> {
    let (code, out, err) = powershell_status(script)?;
    if code == 0 {
        Ok(out)
    } else {
        let err = err.trim().to_string();
        Err(if err.is_empty() {
            format!("PowerShell 退出码 {code}")
        } else {
            err
        })
    }
}

fn ps_quote(s: &str) -> String {
    s.replace('\'', "''")
}

/// 在桌面建快捷方式（目标 exe 路径）
pub fn create_shortcut(name: &str, target: &Path) -> Result<(), String> {
    let Some(desk) = Paths::desktop_dir() else {
        return Err("找不到桌面目录".into());
    };
    let lnk = desk.join(format!("{}.lnk", name));
    let workdir = target
        .parent()
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_default();
    let script = format!(
        "$s=(New-Object -ComObject WScript.Shell).CreateShortcut('{}');$s.TargetPath='{}';$s.WorkingDirectory='{}';$s.Save()",
        ps_quote(&lnk.to_string_lossy()),
        ps_quote(&target.to_string_lossy()),
        ps_quote(&workdir)
    );
    powershell(&script).map(|_| ())
}

/// 把单个文件的图标/启动方式打开其所在位置用不到；保留给后续扩展。
#[allow(dead_code)]
pub fn reveal_in_explorer(path: &Path) {
    let _ = Command::new("explorer.exe")
        .arg(format!("/select,{}", path.to_string_lossy()))
        .spawn();
}
/// 系统自带的「选择文件夹」对话框；点取消返回 None
#[cfg(windows)]
pub fn pick_folder(title: &str) -> Option<String> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::System::Com::{
        CoInitializeEx, CoTaskMemFree, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE,
    };
    use windows_sys::Win32::UI::Shell::{
        SHBrowseForFolderW, SHGetPathFromIDListW, BIF_EDITBOX, BIF_NEWDIALOGSTYLE,
        BIF_RETURNONLYFSDIRS, BROWSEINFOW,
    };
    let wide = |s: &str| -> Vec<u16> {
        std::ffi::OsStr::new(s)
            .encode_wide()
            .chain(std::iter::once(0))
            .collect()
    };
    unsafe {
        let _ = CoInitializeEx(
            std::ptr::null(),
            (COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) as u32,
        );
        let title_w = wide(title);
        let mut display = [0u16; 260];
        let mut bi: BROWSEINFOW = std::mem::zeroed();
        bi.hwndOwner = std::ptr::null_mut();
        bi.pidlRoot = std::ptr::null_mut();
        bi.pszDisplayName = display.as_mut_ptr();
        bi.lpszTitle = title_w.as_ptr();
        bi.ulFlags = BIF_RETURNONLYFSDIRS | BIF_NEWDIALOGSTYLE | BIF_EDITBOX;
        let pidl = SHBrowseForFolderW(&bi);
        if pidl.is_null() {
            return None;
        }
        let mut buf = [0u16; 260];
        let ok = SHGetPathFromIDListW(pidl, buf.as_mut_ptr());
        CoTaskMemFree(pidl as *const std::ffi::c_void);
        if ok == 0 {
            return None;
        }
        let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        Some(String::from_utf16_lossy(&buf[..len]))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Item;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_dir(tag: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let p =
            std::env::temp_dir().join(format!("qz-install-{tag}-{}-{nanos}", std::process::id()));
        std::fs::create_dir_all(&p).unwrap();
        p
    }

    fn paths_for(root: &Path) -> Paths {
        let cfg = root.join("cfg");
        let data = root.join("data");
        std::fs::create_dir_all(&cfg).unwrap();
        std::fs::create_dir_all(&data).unwrap();
        Paths {
            root: cfg,
            data_root: data,
        }
    }

    fn portable_item(name: &str) -> Item {
        let mut it = Item::default_sample();
        it.id = "copybox".into();
        it.name = name.into();
        it.installer = "portable".into();
        it.url = "https://example.com/CopyBox.exe".into();
        it.version = "5.0.0".into();
        it
    }

    fn fake_download(paths: &Paths, content: &[u8]) -> PathBuf {
        let p = paths.cache().join("dl").join("CopyBox.exe");
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(&p, content).unwrap();
        p
    }

    #[test]
    fn uninstall_portable_removes_only_own_exe_and_keeps_shared_folder() {
        let root = temp_dir("shared");
        let paths = paths_for(&root);
        let it = portable_item("QzTestPortableShared");
        let shared = root.join("D_Tools");
        std::fs::create_dir_all(&shared).unwrap();
        let exe = shared.join("CopyBox.exe");
        let sibling = shared.join("我的资料.txt");
        std::fs::write(&exe, b"MZ").unwrap();
        std::fs::write(&sibling, b"keep me").unwrap();
        paths.record_portable(&it.id, &exe);

        let msg = uninstall_portable(&paths, &it).unwrap();
        assert!(msg.contains("已删除"));
        assert!(!exe.exists(), "应删除绿色版自己的 exe");
        assert!(sibling.exists(), "不能删除用户同目录里的其他文件");
        assert!(shared.is_dir(), "非空文件夹必须保留");
        assert!(!paths.load_portable_map().contains_key(&it.id));
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn uninstall_portable_cleans_empty_app_folder() {
        let root = temp_dir("empty");
        let paths = paths_for(&root);
        let it = portable_item("QzTestPortableEmpty");
        let dir = root.join("CopyBox");
        std::fs::create_dir_all(&dir).unwrap();
        let exe = dir.join("CopyBox.exe");
        std::fs::write(&exe, b"MZ").unwrap();
        paths.record_portable(&it.id, &exe);

        uninstall_portable(&paths, &it).unwrap();
        assert!(!exe.exists());
        assert!(!dir.exists(), "变空的软件专属文件夹应顺手收掉");
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn portable_install_refuses_to_overwrite_unrelated_same_name_file() {
        let root = temp_dir("no-overwrite");
        let paths = paths_for(&root);
        let it = portable_item("QzTestPortableNoOverwrite");
        let shared = root.join("tools");
        std::fs::create_dir_all(&shared).unwrap();
        let existing = shared.join("CopyBox.exe");
        std::fs::write(&existing, b"user's own exe").unwrap();
        let downloaded = fake_download(&paths, b"MZ-new");

        let err = place_portable_file(&paths, &it, &downloaded, &shared).unwrap_err();
        assert!(err.contains("同名文件"), "err={err}");
        assert_eq!(std::fs::read(&existing).unwrap(), b"user's own exe");
        assert!(downloaded.exists(), "失败时不应该删掉下载缓存");
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn portable_reinstall_overwrites_its_own_previous_file() {
        let root = temp_dir("upgrade");
        let paths = paths_for(&root);
        let it = portable_item("QzTestPortableUpgrade");
        let dir = paths.app_dir(&it);
        let d1 = fake_download(&paths, b"v1");
        let target = place_portable_file(&paths, &it, &d1, &dir).unwrap();
        assert_eq!(std::fs::read(&target).unwrap(), b"v1");
        let d2 = fake_download(&paths, b"v2");
        let target2 = place_portable_file(&paths, &it, &d2, &dir).unwrap();
        assert_eq!(target, target2);
        assert_eq!(std::fs::read(&target2).unwrap(), b"v2");
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn verify_sha256_accepts_match_and_rejects_mismatch() {
        let root = temp_dir("sha");
        let p = root.join("sample.bin");
        std::fs::write(&p, b"abc").unwrap();
        let good = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
        assert!(verify_sha256(&p, "").is_ok());
        assert!(verify_sha256(&p, good).is_ok());
        assert!(verify_sha256(&p, &good.to_uppercase()).is_ok());
        assert!(verify_sha256(&p, &"0".repeat(64)).is_err());
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn cleanup_cache_entry_never_touches_files_outside_cache() {
        let root = temp_dir("cleanup");
        let paths = paths_for(&root);
        let inside = paths
            .cache()
            .join("copybox")
            .join("5.0.0-abcd")
            .join("CopyBox.exe");
        std::fs::create_dir_all(inside.parent().unwrap()).unwrap();
        std::fs::write(&inside, b"x").unwrap();
        cleanup_cache_entry(&paths, &inside);
        assert!(!inside.exists());
        assert!(!inside.parent().unwrap().exists(), "空缓存子目录应被清理");

        let outside = root.join("important.txt");
        std::fs::write(&outside, b"keep").unwrap();
        cleanup_cache_entry(&paths, &outside);
        assert!(outside.exists(), "缓存目录以外的文件绝不能删");
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn install_job_nsis_keeps_dash_d_unquoted_even_with_spaces() {
        let mut it = Item::default_sample();
        it.id = "huorong".into();
        it.installer = "nsis".into();
        it.silent_args = vec!["/S".into()];
        let job = build_install_job(
            &it,
            Path::new(r"D:\Program Files\Cache\huorong\setup.exe"),
            Path::new(r"D:\Program Files\火绒安全软件"),
        );
        assert_eq!(job.program, r"D:\Program Files\Cache\huorong\setup.exe");
        assert_eq!(job.raw_args, r#"/S /D=D:\Program Files\火绒安全软件"#);
        assert_eq!(job.ensure_dir, r"D:\Program Files\火绒安全软件");
    }

    #[test]
    fn install_job_inno_quotes_dir_and_keeps_silent_flags() {
        let mut it = Item::default_sample();
        it.installer = "inno".into();
        it.silent_args = vec!["/VERYSILENT".into(), "/SUPPRESSMSGBOXES".into()];
        let job = build_install_job(
            &it,
            Path::new(r"C:\dl\app.exe"),
            Path::new(r"D:\My Apps\工具"),
        );
        assert_eq!(
            job.raw_args,
            "/VERYSILENT /SUPPRESSMSGBOXES /DIR=\"D:\\My Apps\\工具\""
        );
    }

    #[test]
    fn install_job_msi_uses_msiexec_and_install_dir() {
        let mut it = Item::default_sample();
        it.installer = "msi".into();
        it.silent_args = vec!["/qn".into(), "/norestart".into()];
        let job = build_install_job(
            &it,
            Path::new(r"D:\Program Files\Cache\a.msi"),
            Path::new(r"D:\Program Files\App"),
        );
        assert_eq!(job.program, "msiexec.exe");
        assert_eq!(
            job.raw_args,
            r#"/i "D:\Program Files\Cache\a.msi" /qn /norestart INSTALLDIR="D:\Program Files\App""#
        );
    }

    #[test]
    fn install_job_interactive_has_no_silent_flags_but_keeps_dir() {
        let mut it = Item::default_sample();
        it.installer = "nsis".into();
        it.silent_args.clear();
        let job = build_install_job(&it, Path::new(r"C:\x.exe"), Path::new(r"D:\Apps\Foo"));
        assert_eq!(job.raw_args, r"/D=D:\Apps\Foo");
    }

    #[test]
    fn install_job_custom_dir_args_template() {
        let mut it = Item::default_sample();
        it.installer = "custom".into();
        it.silent_args = vec!["-silent".into()];
        it.dir_args = vec!["/DIR={dir}".into(), "-done".into()];
        let job = build_install_job(&it, Path::new(r"C:\x.exe"), Path::new(r"D:\My App"));
        assert_eq!(job.raw_args, "-silent /DIR=D:\\My App -done");
    }

    #[test]
    fn install_job_custom_without_dir_args_passes_silent_flags_only() {
        let mut it = Item::default_sample();
        it.id = "guoheview".into();
        it.installer = "custom".into();
        it.silent_args = vec!["/S".into()];
        let job = build_install_job(
            &it,
            Path::new(r"D:\Program Files\Cache\guoheview\GuoHeView_v3.6.0.141-安装包.exe"),
            Path::new(r"D:\Program Files\果核看图"),
        );
        assert_eq!(job.raw_args, "/S");
        assert_eq!(job.ensure_dir, r"D:\Program Files\果核看图");
    }

    #[test]
    fn parse_job_result_handles_code_and_worker_error() {
        assert_eq!(parse_job_result("0"), Some(Ok(0)));
        assert_eq!(parse_job_result(" 2 \n"), Some(Ok(2)));
        assert_eq!(
            parse_job_result("ERR:创建安装目录失败"),
            Some(Err("创建安装目录失败".into()))
        );
        assert_eq!(parse_job_result(""), None);
        assert_eq!(parse_job_result("garbage"), None);
    }

    #[test]
    fn quote_win_arg_matches_windows_rules() {
        assert_eq!(quote_win_arg("/S"), "/S");
        assert_eq!(quote_win_arg("D:\\My App"), "\"D:\\My App\"");
        assert_eq!(quote_win_arg(""), "\"\"");
        assert_eq!(quote_win_arg("a\"b"), "\"a\\\"b\"");
    }
}
