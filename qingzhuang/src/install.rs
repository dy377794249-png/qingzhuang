use crate::model::{file_name_from_url, Item, Paths};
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

#[derive(Debug, Clone)]
#[allow(dead_code)]
pub enum Ev {
    Started(String),
    Progress { id: String, phase: Phase, got: u64, total: Option<u64>, note: String },
    Done { id: String, ok: bool, message: String },
    Toast(String),
    /// 精简组件：Appx 包列表扫描完成（PackageFamilyName）
    CompScanDone(Vec<String>),
    CompDone { id: String, ok: bool, message: String },
    /// 远端清单拉取结果
    RemoteManifest(Result<String, String>),
}

/// 交给提权子进程（--worker）执行的最小任务
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Job {
    pub program: String,
    pub args: Vec<String>,
}

fn send(tx: &Sender<Ev>, ev: Ev) {
    let _ = tx.send(ev);
}

fn progress(tx: &Sender<Ev>, id: &str, phase: Phase, got: u64, total: Option<u64>, note: &str) {
    send(tx, Ev::Progress { id: id.to_string(), phase, got, total, note: note.to_string() });
}

// ---------------------------------------------------------------------------
// 提权子进程
// ---------------------------------------------------------------------------

/// 以管理员身份启动一个任务并等它结束；退出码写入 <job>.result
pub fn launch_elevated_job(job_path: &Path) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let params = format!("--worker \"{}\"", job_path.to_string_lossy());
    // worker 本身是无窗口的 GUI 程序；这里用正常显示方式启动，
    // 以便没有静默参数的「交互式安装器」能正常把向导窗口弹出来
    shell_execute_wait(&exe.to_string_lossy(), &params, "runas", true).map(|_| ())
}

/// --worker 入口：读 job、跑进程、写结果文件
pub fn run_worker(job_path: &str) {
    let code = (|| -> i32 {
        let Ok(text) = std::fs::read_to_string(job_path) else { return -90 };
        let Ok(job) = serde_json::from_str::<Job>(&text) else { return -91 };
        match Command::new(&job.program).args(&job.args).status() {
            Ok(s) => s.code().unwrap_or(-1),
            Err(_) => -2,
        }
    })();
    let _ = std::fs::write(format!("{job_path}.result"), code.to_string());
}

/// 写一份 job 并提权执行，返回 worker 记录的退出码
pub fn run_elevated_job(paths: &Paths, tag: &str, job: &Job) -> Result<Option<i32>, String> {
    let job_path = paths.cache().join(format!("job-{tag}.json"));
    let result_path = PathBuf::from(format!("{}.result", job_path.display()));
    let _ = std::fs::remove_file(&result_path);
    std::fs::write(&job_path, serde_json::to_string(job).map_err(|e| e.to_string())?)
        .map_err(|e| format!("写任务文件失败: {e}"))?;
    let r = launch_elevated_job(&job_path);
    let code = std::fs::read_to_string(&result_path).ok().and_then(|s| s.trim().parse::<i32>().ok());
    let _ = std::fs::remove_file(&job_path);
    let _ = std::fs::remove_file(&result_path);
    r?;
    Ok(code)
}

// ---------------------------------------------------------------------------
// 软件中心：下载 → 安装
// ---------------------------------------------------------------------------

pub fn install_queue(paths: Paths, items: Vec<Item>, dir_override: Option<String>, tx: Sender<Ev>) {
    std::thread::spawn(move || {
        paths.ensure();
        let mut ok_count = 0usize;
        let mut fail_count = 0usize;
        // 单个安装时用户可以临时指定目录；批量安装走每款软件的默认目录
        let target: Option<PathBuf> = dir_override.and_then(|d| {
            let d = crate::model::normalize_windows_path(&d);
            if d.is_empty() {
                None
            } else {
                let p = PathBuf::from(d);
                let _ = std::fs::create_dir_all(&p);
                Some(p)
            }
        });
        for it in items {
            send(&tx, Ev::Started(it.id.clone()));
            match install_one(&paths, &it, target.as_deref(), &tx) {
                Ok(msg) => {
                    ok_count += 1;
                    send(&tx, Ev::Done { id: it.id.clone(), ok: true, message: msg });
                }
                Err(e) => {
                    fail_count += 1;
                    send(&tx, Ev::Done { id: it.id.clone(), ok: false, message: e });
                }
            }
        }
        let msg = if fail_count == 0 {
            format!("全部完成，共安装 {ok_count} 个")
        } else {
            format!("完成：成功 {ok_count} 个，失败 {fail_count} 个")
        };
        send(&tx, Ev::Toast(msg));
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

/// 生成「把安装目录告诉安装器」的参数：
/// 清单里写了 dirArgs 模板就按模板（{dir} 替换成目录）；否则按 installer 类型自动给
fn dir_args_for(it: &Item, dir: &Path) -> Vec<String> {
    let d = dir.to_string_lossy().to_string();
    if !it.dir_args.is_empty() {
        return it.dir_args.iter().map(|a| a.replace("{dir}", &d)).collect();
    }
    match it.installer.as_str() {
        "nsis" => vec![format!("/D={d}")],
        "inno" => vec![format!("/DIR=\"{d}\"")],
        "msi" => vec![format!("INSTALLDIR=\"{d}\"")],
        _ => Vec::new(),
    }
}

fn install_one(paths: &Paths, it: &Item, target: Option<&Path>, tx: &Sender<Ev>) -> Result<String, String> {
    if it.url.is_empty() {
        return Err("清单里还没有这条的下载地址".into());
    }
    let file_name = file_name_from_url(&it.url, &it.id);
    let dest = paths.cache().join(&file_name);

    let cached = dest.metadata().map(|m| m.len() > 1024).unwrap_or(false);
    if !cached {
        let mut urls = vec![it.url.clone()];
        urls.extend(it.mirrors.iter().cloned());
        let mut last_err = String::from("没有可用地址");
        let mut success = false;
        for (i, url) in urls.iter().enumerate() {
            progress(tx, &it.id, Phase::Downloading, 0, None, if i == 0 { "正在连接" } else { "换备用地址重试" });
            let r = net::download(url, &dest, &it.homepage, |got, total| {
                progress(tx, &it.id, Phase::Downloading, got, total, "");
            });
            match r {
                Ok(_) => {
                    success = true;
                    break;
                }
                Err(e) => last_err = e,
            }
        }
        if !success {
            return Err(format!("下载失败：{last_err}"));
        }
    }

    let dir = match target {
        Some(p) => p.to_path_buf(),
        None => paths.app_dir(it),
    };

    if it.installer == "portable" {
        return install_portable(paths, it, &dest, &dir);
    }

    let dir_args = dir_args_for(it, &dir);
    let (program, args) = match it.installer.as_str() {
        "msi" => {
            let mut v = vec!["/i".to_string(), dest.to_string_lossy().to_string()];
            v.extend(it.silent_args.iter().cloned());
            v.extend(dir_args);
            ("msiexec.exe".to_string(), v)
        }
        _ => {
            let mut v = it.silent_args.clone();
            v.extend(dir_args);
            (dest.to_string_lossy().to_string(), v)
        }
    };
    let job = Job { program, args };
    let job_path = paths.cache().join(format!("job-{}.json", it.id));
    let result_path = PathBuf::from(format!("{}.result", job_path.display()));
    let _ = std::fs::remove_file(&result_path);
    std::fs::write(&job_path, serde_json::to_string(&job).map_err(|e| e.to_string())?)
        .map_err(|e| format!("写任务文件失败: {e}"))?;

    progress(tx, &it.id, Phase::WaitingElevation, 0, None, "等待管理员授权，弹窗请点「是」");
    let launch = launch_elevated_job(&job_path);
    progress(tx, &it.id, Phase::Installing, 0, None, "正在安装");
    let code = std::fs::read_to_string(&result_path).ok().and_then(|s| s.trim().parse::<i32>().ok());
    let _ = std::fs::remove_file(&job_path);
    let _ = std::fs::remove_file(&result_path);
    launch?;

    match code {
        Some(c) if c == 0 || c == 3010 || c == 1641 => {
            let _ = std::fs::remove_file(&dest); // 装好了就不留着占空间
            Ok("安装完成".into())
        }
        Some(c) => Err(format!("安装器退出代码 {c}")),
        None => Err("安装器没有回传结果".into()),
    }
}

/// 自检用：直接走一遍绿色软件的落地 + 建桌面快捷方式流程
#[doc(hidden)]
pub fn selftest_install_portable(paths: &Paths, it: &Item, downloaded: &Path) -> Result<String, String> {
    let dir = paths.app_dir(it);
    install_portable(paths, it, downloaded, &dir)
}

fn install_portable(paths: &Paths, it: &Item, downloaded: &Path, dir: &Path) -> Result<String, String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("建目录失败: {e}"))?;
    // 目标文件名：优先沿用下载时的文件名；若它不像 exe（例如下载地址没有给出带后缀的文件名），用 URL 里的文件名兜底
    let mut name = downloaded.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
    if !name.to_ascii_lowercase().ends_with(".exe") {
        name = crate::model::file_name_from_url(&it.url, &format!("{}.exe", it.id));
    }
    let target = dir.join(&name);
    std::fs::copy(downloaded, &target).map_err(|e| format!("复制失败: {e}"))?;
    let _ = std::fs::remove_file(downloaded);
    // 记住实际落地位置，卸载时才能找到（用户可能把这款装到了别处）
    paths.record_portable(&it.id, dir);
    create_shortcut(&it.name, &target)?;
    Ok("已放入安装目录，桌面快捷方式已创建".into())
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
            Ok(m) => send(&tx, Ev::Done { id, ok: true, message: m }),
            Err(e) => send(&tx, Ev::Done { id, ok: false, message: e }),
        }
    });
}

fn uninstall_one(paths: &Paths, it: &Item, uninstall: Option<&str>) -> Result<String, String> {
    if it.installer == "portable" {
        let dir = paths.portable_dir_for(it);
        // 安全闸：只删软件自己的文件夹，绝不碰安装根目录、盘符根或空路径
        let safe = dir.exists()
            && dir != paths.data_root
            && dir != paths.root
            && dir.parent().map(|p| p != dir.as_path()).unwrap_or(false)
            && dir.components().count() > 1;
        if safe {
            std::fs::remove_dir_all(&dir).map_err(|e| format!("删除目录失败: {e}"))?;
        }
        if let Some(desk) = Paths::desktop_dir() {
            let _ = std::fs::remove_file(desk.join(format!("{}.lnk", it.name)));
        }
        paths.forget_portable(&it.id);
        return Ok("已删除便携目录".into());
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
        Err(format!("卸载程序退出代码 {code}"))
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
pub fn shell_execute_wait(exe: &str, params: &str, verb: &str, show_window: bool) -> Result<i32, String> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading::{GetExitCodeProcess, WaitForSingleObject, INFINITE};
    use windows_sys::Win32::UI::Shell::{ShellExecuteExW, SEE_MASK_FLAG_NO_UI, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW};
    use windows_sys::Win32::UI::WindowsAndMessaging::{SW_HIDE, SW_SHOWNORMAL};

    let wide = |s: &str| -> Vec<u16> { std::ffi::OsStr::new(s).encode_wide().chain(std::iter::once(0)).collect() };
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
        sei.lpParameters = if params.is_empty() { std::ptr::null() } else { params_w.as_ptr() };
        sei.nShow = if show_window { SW_SHOWNORMAL } else { SW_HIDE };
        if ShellExecuteExW(&mut sei) == 0 {
            let e = std::io::Error::last_os_error();
            return Err(match e.raw_os_error().unwrap_or(0) {
                1223 => "已取消管理员授权".to_string(),
                c => format!("启动失败（错误 {c}）"),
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
        .args(["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-Command", script])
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
        Err(if err.is_empty() { format!("PowerShell 退出码 {code}") } else { err })
    }
}

fn ps_quote(s: &str) -> String {
    s.replace('\'', "''")
}

/// 在桌面建快捷方式（目标 exe 路径）
pub fn create_shortcut(name: &str, target: &Path) -> Result<(), String> {
    let Some(desk) = Paths::desktop_dir() else { return Err("找不到桌面目录".into()) };
    let lnk = desk.join(format!("{}.lnk", name));
    let workdir = target.parent().map(|p| p.to_string_lossy().to_string()).unwrap_or_default();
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
    let _ = Command::new("explorer.exe").arg(format!("/select,{}", path.to_string_lossy())).spawn();
}
/// 系统自带的「选择文件夹」对话框；点取消返回 None
#[cfg(windows)]
pub fn pick_folder(title: &str) -> Option<String> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::System::Com::{
        CoInitializeEx, CoTaskMemFree, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE,
    };
    use windows_sys::Win32::UI::Shell::{
        BIF_EDITBOX, BIF_NEWDIALOGSTYLE, BIF_RETURNONLYFSDIRS, BROWSEINFOW, SHBrowseForFolderW,
        SHGetPathFromIDListW,
    };
    let wide = |s: &str| -> Vec<u16> { std::ffi::OsStr::new(s).encode_wide().chain(std::iter::once(0)).collect() };
    unsafe {
        let _ = CoInitializeEx(std::ptr::null(), (COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) as u32);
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
