#![cfg_attr(windows, windows_subsystem = "windows")]

mod comps;
mod detect;
mod install;
mod model;
mod net;
mod ui;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    // 提权子进程入口：只跑一个安装任务，不创建窗口
    if args.len() >= 3 && args[1] == "--worker" {
        install::run_worker(&args[2]);
        return;
    }
    // 隐藏的自检入口：把清单/检测/网络下载的结果写成文本报告
    if args.len() >= 3 && args[1] == "--selftest" {
        run_selftest(&args[2]);
        return;
    }
    // 隐藏的下载测速入口：--bench-download <url> <dest>（验证并行下载引擎）
    if args.len() >= 4 && args[1] == "--bench-download" {
        let t = std::time::Instant::now();
        match net::download(&args[2], std::path::Path::new(&args[3]), "", |_, _| {}) {
            Ok(n) => println!(
                "ok {n} bytes in {:.2}s ({:.2} MB/s)",
                t.elapsed().as_secs_f64(),
                n as f64 / 1048576.0 / t.elapsed().as_secs_f64().max(0.001)
            ),
            Err(e) => eprintln!("failed: {e}"),
        }
        return;
    }
    // 隐藏的实装自测入口：--test-install <report.json> <id> [dir]
    // 走与界面完全相同的 install_queue 流程，把进度和最终结果写入报告文件。
    if args.len() >= 4 && args[1] == "--test-install" {
        test_install(&args[2], &args[3], args.get(4).cloned());
        return;
    }
    ui::run();
}

fn test_install(report: &str, id: &str, dir: Option<String>) {
    use std::sync::mpsc;
    use std::time::{Duration, Instant};
    let write_report = |v: serde_json::Value| {
        let _ = std::fs::write(report, serde_json::to_string(&v).unwrap_or_default());
    };
    let Ok(m) = serde_json::from_str::<model::Manifest>(model::BUILTIN_MANIFEST) else {
        write_report(serde_json::json!({"ok": false, "message": "内置清单解析失败"}));
        return;
    };
    let Some(it) = m.items.into_iter().find(|i| i.id == id) else {
        write_report(serde_json::json!({"ok": false, "message": format!("清单里没有 {id}")}));
        return;
    };
    let paths = model::Paths::new();
    paths.ensure();
    let (tx, rx) = mpsc::channel();
    let start = Instant::now();
    install::install_queue(paths, vec![it], dir, tx);
    let mut notes: Vec<String> = Vec::new();
    let mut result: Option<(bool, String)> = None;
    while result.is_none() {
        match rx.recv_timeout(Duration::from_secs(3600)) {
            Ok(install::Ev::Progress {
                phase,
                got,
                total,
                note,
                ..
            }) => {
                if !note.is_empty() || notes.is_empty() {
                    let line = format!(
                        "{:?} {note} ({} / {})",
                        phase,
                        got,
                        total.map(|t| t.to_string()).unwrap_or_default()
                    );
                    if notes.len() < 60 {
                        notes.push(line);
                    }
                }
            }
            Ok(install::Ev::Done { ok, message, .. }) => {
                result = Some((ok, message));
            }
            Ok(_) => {}
            Err(_) => break,
        }
    }
    let (ok, message, stage) = match result {
        Some((ok, message)) => (ok, message, "done"),
        None => (false, "等待安装结果超时或通道中断".to_string(), "timeout"),
    };
    write_report(serde_json::json!({
        "id": id,
        "ok": ok,
        "message": message,
        "stage": stage,
        "elapsed_sec": (start.elapsed().as_secs_f64() * 10.0).round() / 10.0,
        "notes": notes,
    }));
}

fn run_selftest(report: &str) {
    use std::fmt::Write as _;
    use std::time::Instant;
    let mut out = String::new();
    let mut paths = model::Paths::new();
    paths.ensure();
    let _ = writeln!(out, "== QingZhuang {} selftest ==", model::VERSION);
    let _ = writeln!(out, "root: {}", paths.root.display());
    let _ = writeln!(
        out,
        "default install dir ok: {} -> {}",
        paths.set_install_dir(model::DEFAULT_INSTALL_DIR),
        paths.data_root.display()
    );
    let _ = writeln!(
        out,
        "app dir sample: {}",
        paths.app_dir(&model::Item::default_sample()).display()
    );

    match serde_json::from_str::<model::Manifest>(model::BUILTIN_MANIFEST) {
        Ok(m) => {
            let ok = m.items.iter().filter(|i| i.is_verified()).count();
            let _ = writeln!(
                out,
                "manifest: {} items, {} verified, updated {}",
                m.items.len(),
                ok,
                m.updated
            );
            let apps = detect::scan_installed();
            let _ = writeln!(out, "registry apps scanned: {}", apps.len());
            let inst = detect::resolve_installed(&apps, &paths, &m.items);
            let _ = writeln!(out, "matched installed: {}", inst.len());
            for (id, _) in &inst {
                let _ = writeln!(out, "  installed: {id}");
            }
            if let Some(it) = m.items.iter().find(|i| i.id == "copybox") {
                let dest = paths.cache().join("CopyBox.exe");
                let _ = std::fs::remove_file(&dest);
                let t = Instant::now();
                let r = net::download(&it.url, &dest, &it.homepage, |_, _| {});
                match r {
                    Ok(n) => {
                        let _ = writeln!(
                            out,
                            "download ok: copybox {} bytes in {:?}, is_pe={}",
                            n,
                            t.elapsed(),
                            std::fs::read(&dest)
                                .map(|b| b.starts_with(b"MZ"))
                                .unwrap_or(false)
                        );
                        // 顺带验证：绿色软件落地目录 + 建桌面快捷方式，然后把痕迹清掉。
                        // 用隔离的临时 Paths（状态和落地目录都在缓存里），绝不触碰用户真实
                        // 安装目录和 installed.json 记录；桌面快捷方式若原本存在则备份、事后还原。
                        let mut tp = model::Paths::new();
                        tp.root = paths.cache().join("selftest-state");
                        tp.data_root = paths.cache().join("selftest-apps");
                        let lnk =
                            model::Paths::desktop_dir().map(|d| d.join(format!("{}.lnk", it.name)));
                        let lnk_before = lnk.as_ref().and_then(|p| std::fs::read(p).ok());
                        match install::selftest_install_portable(&tp, it, &dest) {
                            Ok(m) => {
                                let app_dir = tp.app_dir(it);
                                let target = app_dir.join(model::expected_portable_exe_name(it));
                                let ok_copy = target.exists();
                                let ok_lnk = lnk.as_ref().map(|p| p.exists()).unwrap_or(false);
                                let recorded = tp
                                    .load_portable_map()
                                    .get("copybox")
                                    .cloned()
                                    .unwrap_or_default();
                                let ok_rec =
                                    recorded.eq_ignore_ascii_case(&target.to_string_lossy());
                                let _ = writeln!(out, "portable test ok: {m}; dir={}; exe={}; exe_in_dir={ok_copy}; desktop_lnk={ok_lnk}; recorded_exe={ok_rec}", app_dir.display(), target.display());
                                let _ = std::fs::remove_file(&dest);
                                let _ = std::fs::remove_dir_all(&tp.data_root);
                                let _ = std::fs::remove_dir_all(&tp.root);
                                if let Some(l) = lnk {
                                    let _ = match lnk_before {
                                        Some(bytes) => std::fs::write(&l, bytes),
                                        None => std::fs::remove_file(&l),
                                    };
                                }
                            }
                            Err(e) => {
                                let _ = writeln!(out, "portable test FAILED: {e}");
                                let _ = std::fs::remove_file(&dest);
                            }
                        }
                    }
                    Err(e) => {
                        let _ = writeln!(out, "download FAILED: {e}");
                    }
                }
            }
        }
        Err(e) => {
            let _ = writeln!(out, "manifest parse error: {e}");
        }
    }
    let _ = writeln!(
        out,
        "manifest candidates(default): {}",
        net::manifest_candidates(model::DEFAULT_MANIFEST_URL).len()
    );
    let t2 = Instant::now();
    match net::get_text(
        "https://api.github.com/repos/dy377794249-png/qingzhuang/contents/manifest.json",
    ) {
        Ok(t) => {
            let _ = writeln!(
                out,
                "remote manifest via api ok: {} bytes in {:?}",
                t.len(),
                t2.elapsed()
            );
        }
        Err(e) => {
            let _ = writeln!(out, "remote manifest via api FAILED: {e}");
        }
    }
    let comps = comps::parse(model::BUILTIN_COMPONENTS);
    let _ = writeln!(out, "components: {}", comps.len());
    match install::powershell_status("$x=@(Get-AppxPackage -ErrorAction SilentlyContinue | ForEach-Object { $_.PackageFamilyName }); ConvertTo-Json -InputObject $x -Compress") {
        Ok((code, so, se)) => {
            let n = serde_json::from_str::<serde_json::Value>(so.trim()).ok().map(|v| match v { serde_json::Value::Array(a) => a.len(), _ => 1 }).unwrap_or(0);
            let _ = writeln!(out, "appx scan: exit={code}, families={n}, stderr={}", se.trim().chars().take(80).collect::<String>());
        }
        Err(e) => {
            let _ = writeln!(out, "appx scan failed: {e}");
        }
    }
    let _ = writeln!(out, "== done ==");
    let _ = std::fs::write(report, out);
}
