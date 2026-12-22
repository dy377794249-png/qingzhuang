use crate::comps::{self, CompItem};
use crate::detect;
use crate::install::{self, DoneKind, Ev, Phase};
use crate::model::{
    normalize_windows_path, Config, InstalledInfo, Item, Manifest, Paths, APP_NAME, APP_TITLE,
    BUILTIN_COMPONENTS, BUILTIN_MANIFEST, DEFAULT_INSTALL_DIR, VERSION,
};
use crate::net;
use eframe::egui;
use egui::{
    Align2, Color32, FontFamily, FontId, Rect, Response, RichText, Rounding, Sense, Stroke, Ui,
    Vec2,
};
use std::collections::{HashMap, HashSet};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::{Duration, Instant};

// ---------------------------------------------------------------------------
// 配色（浅色主区 + 深色侧栏 + 靛蓝强调）
// ---------------------------------------------------------------------------
const C_BG: Color32 = Color32::from_rgb(0xF3, 0xF4, 0xF8);
const C_SIDEBAR: Color32 = Color32::from_rgb(0x17, 0x1A, 0x26);
const C_SIDEBAR_HOVER: Color32 = Color32::from_rgb(0x24, 0x29, 0x3C);
const C_ACCENT: Color32 = Color32::from_rgb(0x3D, 0x55, 0xD9);
const C_ACCENT_HOVER: Color32 = Color32::from_rgb(0x34, 0x48, 0xBC);
const C_ACCENT_SOFT: Color32 = Color32::from_rgb(0xE9, 0xED, 0xFF);
const C_CARD: Color32 = Color32::WHITE;
const C_BORDER: Color32 = Color32::from_rgb(0xE3, 0xE6, 0xEE);
const C_BORDER_HOVER: Color32 = Color32::from_rgb(0xB9, 0xC3, 0xEA);
const C_TEXT: Color32 = Color32::from_rgb(0x1B, 0x1F, 0x2E);
const C_MUTED: Color32 = Color32::from_rgb(0x5C, 0x63, 0x75);
const C_FAINT: Color32 = Color32::from_rgb(0x66, 0x6D, 0x82);
const C_GREEN: Color32 = Color32::from_rgb(0x0E, 0x7A, 0x3A);
const C_GREEN_SOFT: Color32 = Color32::from_rgb(0xE6, 0xF6, 0xEC);
const C_RED: Color32 = Color32::from_rgb(0xB3, 0x26, 0x1E);
const C_RED_SOFT: Color32 = Color32::from_rgb(0xFD, 0xEC, 0xEC);
const C_AMBER: Color32 = Color32::from_rgb(0x9A, 0x4A, 0x0A);
const C_AMBER_SOFT: Color32 = Color32::from_rgb(0xFE, 0xF3, 0xC7);
const C_SIDEBAR_TEXT: Color32 = Color32::from_rgb(0xB6, 0xBC, 0xD0);
const C_SIDEBAR_SUB: Color32 = Color32::from_rgb(0x8A, 0x92, 0xAC);

#[inline]
fn sw(w: f32, c: Color32) -> Stroke {
    Stroke::new(w, c)
}

fn bold_family() -> FontFamily {
    FontFamily::Name("bold".into())
}

fn bold_font(size: f32) -> FontId {
    FontId::new(size, bold_family())
}

fn regular(size: f32) -> FontId {
    FontId::proportional(size)
}

fn icon_color(id: &str) -> Color32 {
    const PALETTE: [Color32; 10] = [
        Color32::from_rgb(0x4F, 0x6B, 0xFF),
        Color32::from_rgb(0x0E, 0xA5, 0xA5),
        Color32::from_rgb(0xE0, 0x7A, 0x1E),
        Color32::from_rgb(0x8B, 0x5C, 0xF6),
        Color32::from_rgb(0x16, 0x9C, 0x4A),
        Color32::from_rgb(0xD9, 0x4A, 0x6B),
        Color32::from_rgb(0x2C, 0x7B, 0xD6),
        Color32::from_rgb(0xB4, 0x53, 0x09),
        Color32::from_rgb(0x5B, 0x62, 0x76),
        Color32::from_rgb(0x0F, 0x8A, 0x7E),
    ];
    let sum: u32 = id
        .bytes()
        .fold(7u32, |a, b| a.wrapping_mul(31).wrapping_add(b as u32));
    PALETTE[(sum as usize) % PALETTE.len()]
}

// ---------------------------------------------------------------------------
// 图标（程序内生成，不依赖外部资源）
// ---------------------------------------------------------------------------
fn make_icon() -> egui::IconData {
    let n = 64u32;
    let mut rgba = vec![0u8; (n * n * 4) as usize];
    let accent: [u8; 3] = [0x3D, 0x55, 0xD9];
    for y in 0..n {
        for x in 0..n {
            let fx = x as f32 + 0.5;
            let fy = y as f32 + 0.5;
            // 圆角方形
            let half = 30.0;
            let r = 13.0;
            let dx = (fx - 32.0).abs() - (half - r);
            let dy = (fy - 32.0).abs() - (half - r);
            let inside = if dx > 0.0 && dy > 0.0 {
                dx * dx + dy * dy <= r * r
            } else {
                dx <= 0.0 && dy <= 0.0 || (dx.max(0.0).powi(2) + dy.max(0.0).powi(2) <= r * r)
            };
            if !inside {
                continue;
            }
            let mut c = accent;
            // 白色下载箭头：竖条 + 箭头
            let shaft = (28.0..36.0).contains(&fx) && (14.0..36.0).contains(&fy);
            let head = (34.0..49.0).contains(&fy) && (fx - 32.0).abs() <= (49.0 - fy) * 0.68;
            if shaft || head {
                c = [255, 255, 255];
            }
            let i = ((y * n + x) * 4) as usize;
            rgba[i] = c[0];
            rgba[i + 1] = c[1];
            rgba[i + 2] = c[2];
            rgba[i + 3] = 255;
        }
    }
    egui::IconData {
        rgba,
        width: n,
        height: n,
    }
}

// ---------------------------------------------------------------------------
// 入口
// ---------------------------------------------------------------------------
pub fn run() {
    // 可选命令行参数（隐藏的调试/自检用途）：
    //   --screenshot <a.bmp>   渲染就绪后把界面写成 BMP 并退出
    //   --tab comps|settings   以指定页面启动
    //   --shot-prompt <id>     以指定软件的「安装确认弹窗」状态启动（仅配合截图做界面回归）
    //   --shot-failure <id>    以指定软件的「安装失败详情弹窗」状态启动（仅配合截图做界面回归）
    let mut shot: Option<String> = None;
    let mut shot_prompt: Option<String> = None;
    let mut shot_failure: Option<String> = None;
    let mut shot_confirm: Option<String> = None;
    let mut start_tab = Tab::Apps;
    let mut start_settings = false;
    let args: Vec<String> = std::env::args().collect();
    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--screenshot" if i + 1 < args.len() => {
                shot = Some(args[i + 1].clone());
                i += 1;
            }
            "--tab" if i + 1 < args.len() => {
                match args[i + 1].as_str() {
                    "comps" => start_tab = Tab::Comps,
                    "settings" => start_settings = true,
                    _ => {}
                }
                i += 1;
            }
            "--shot-prompt" if i + 1 < args.len() => {
                shot_prompt = Some(args[i + 1].clone());
                i += 1;
            }
            "--shot-failure" if i + 1 < args.len() => {
                shot_failure = Some(args[i + 1].clone());
                i += 1;
            }
            "--shot-confirm" if i + 1 < args.len() => {
                shot_confirm = Some(args[i + 1].clone());
                i += 1;
            }
            _ => {}
        }
        i += 1;
    }
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1200.0, 780.0])
            .with_min_inner_size([1000.0, 660.0])
            .with_title(APP_TITLE)
            .with_icon(make_icon()),
        centered: true,
        ..Default::default()
    };
    let _ = eframe::run_native(
        "qingzhuang",
        options,
        Box::new(move |cc| {
            Ok(Box::new(App::new(
                cc,
                start_tab,
                start_settings,
                shot.clone(),
                shot_prompt.clone(),
                shot_failure.clone(),
                shot_confirm.clone(),
            )))
        }),
    );
}

/// 把截图写成 24 位 BMP（无需额外图像库）
fn write_bmp(path: &str, img: &egui::ColorImage) -> std::io::Result<()> {
    let (w, h) = (img.size[0], img.size[1]);
    let row = (w * 3 + 3) & !3;
    let size = 54 + row * h;
    let mut out = Vec::with_capacity(size);
    out.extend_from_slice(b"BM");
    out.extend_from_slice(&(size as u32).to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&54u32.to_le_bytes());
    out.extend_from_slice(&40u32.to_le_bytes());
    out.extend_from_slice(&(w as i32).to_le_bytes());
    out.extend_from_slice(&(h as i32).to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&24u16.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&((row * h) as u32).to_le_bytes());
    out.extend_from_slice(&2835i32.to_le_bytes());
    out.extend_from_slice(&2835i32.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    let mut line = vec![0u8; row];
    for y in (0..h).rev() {
        for x in 0..w {
            let p = img.pixels[y * w + x];
            line[x * 3] = p.b();
            line[x * 3 + 1] = p.g();
            line[x * 3 + 2] = p.r();
        }
        out.extend_from_slice(&line);
    }
    std::fs::write(path, out)
}

// ---------------------------------------------------------------------------
// 状态
// ---------------------------------------------------------------------------
#[derive(Clone, Copy, PartialEq)]
enum Tab {
    Apps,
    Comps,
}

struct TaskUi {
    phase: Phase,
    got: u64,
    total: Option<u64>,
    note: String,
}

#[derive(Clone)]
struct Toast {
    text: String,
    ok: bool,
    born: Instant,
    /// 失败提示：常驻直到用户点击（不自动消失）
    sticky: bool,
    /// sticky 提示点击后要打开的失败详情对应的软件 id
    failure_id: Option<String>,
}

/// 一次安装失败的详情：错误代码和原因都在 message 里，卡片与弹窗都会完整显示
#[derive(Clone)]
struct FailureUi {
    message: String,
}

#[derive(Clone)]
struct InstallPrompt {
    item: Item,
    dir: String,
}

struct Shot {
    path: String,
    born: Instant,
    requested: bool,
}

pub struct App {
    paths: Paths,
    cfg: Config,
    items: Vec<Item>,
    builtin_items: Vec<Item>,
    manifest_origin: String,
    apps: Vec<InstalledInfo>,
    installed: HashMap<String, InstalledInfo>,
    tab: Tab,
    search: String,
    category: String,
    selected: HashSet<String>,
    tasks: HashMap<String, TaskUi>,
    /// 最近一次安装失败的原因/错误代码，显示在卡片和失败详情弹窗里
    failures: HashMap<String, FailureUi>,
    /// 正在查看的失败详情对应的软件 id
    failure_view: Option<String>,
    /// 等待确认卸载的软件 id（破坏性操作先确认）
    confirm_uninstall: Option<String>,
    tx: Sender<Ev>,
    rx: Receiver<Ev>,
    toast: Option<Toast>,
    settings_open: bool,
    url_edit: String,
    install_dir_edit: String,
    dir_status: String,
    install_prompt: Option<InstallPrompt>,
    remote_status: String,
    remote_loading: bool,
    // 精简组件
    comp_items: Vec<CompItem>,
    comp_families: HashSet<String>,
    comp_scanned: bool,
    comp_busy: HashSet<String>,
    comp_cat: String,
    comp_scanning: bool,
    shot: Option<Shot>,
    pending_rescan: Option<Instant>,
}

impl App {
    fn new(
        cc: &eframe::CreationContext<'_>,
        start_tab: Tab,
        start_settings: bool,
        shot: Option<String>,
        shot_prompt: Option<String>,
        shot_failure: Option<String>,
        shot_confirm: Option<String>,
    ) -> Self {
        setup_fonts(&cc.egui_ctx);
        let mut style = (*cc.egui_ctx.style()).clone();
        style.visuals = egui::Visuals::light();
        style.visuals.panel_fill = C_BG;
        style.visuals.window_fill = C_CARD;
        style.visuals.override_text_color = Some(C_TEXT);
        style.spacing.item_spacing = Vec2::new(8.0, 8.0);
        style.spacing.scroll = egui::style::ScrollStyle::thin();
        cc.egui_ctx.set_style(style);

        let mut paths = Paths::new();
        let cfg = paths.load_config();
        let applied = paths.set_install_dir(&cfg.install_dir);
        paths.ensure();
        let dir_status = if applied {
            String::new()
        } else {
            format!(
                "设置的位置建不出来（盘符不存在或没权限），已临时改用 {}",
                paths.data_root.display()
            )
        };

        let builtin: Manifest = serde_json::from_str(BUILTIN_MANIFEST).unwrap_or(Manifest {
            schema: 1,
            updated: String::new(),
            items: Vec::new(),
        });
        let builtin_items = builtin.items.clone();

        let (tx, rx) = channel::<Ev>();
        let comp_items = comps::parse(BUILTIN_COMPONENTS);

        let mut app = Self {
            paths,
            cfg: cfg.clone(),
            items: builtin.items,
            builtin_items,
            manifest_origin: format!("内置清单 · {}", builtin.updated),
            apps: Vec::new(),
            installed: HashMap::new(),
            tab: start_tab,
            search: String::new(),
            category: "全部".into(),
            selected: HashSet::new(),
            tasks: HashMap::new(),
            failures: HashMap::new(),
            failure_view: None,
            confirm_uninstall: None,
            tx,
            rx,
            toast: None,
            settings_open: start_settings,
            url_edit: cfg.manifest_url.clone(),
            install_dir_edit: cfg.install_dir.clone(),
            dir_status,
            install_prompt: None,
            remote_status: String::new(),
            remote_loading: false,
            comp_items,
            comp_families: HashSet::new(),
            comp_scanned: false,
            comp_busy: HashSet::new(),
            comp_cat: "全部".into(),
            comp_scanning: false,
            shot: shot.map(|path| Shot {
                path,
                born: Instant::now(),
                requested: false,
            }),
            pending_rescan: None,
        };
        if let Some(id) = shot_prompt {
            if let Some(it) = app.items.iter().find(|i| i.id == id).cloned() {
                let dir = app.paths.app_dir(&it).to_string_lossy().to_string();
                app.install_prompt = Some(InstallPrompt { item: it, dir });
            }
        }
        if let Some(id) = shot_failure {
            if app.items.iter().any(|i| i.id == id) {
                app.failures.insert(
                    id.clone(),
                    FailureUi {
                        message: "安装器退出代码 2（0x00000002）".into(),
                    },
                );
                app.failure_view = Some(id);
            }
        }
        if let Some(id) = shot_confirm {
            if app.items.iter().any(|i| i.id == id) {
                app.confirm_uninstall = Some(id);
            }
        }
        app.rescan();
        app.start_comp_scan();
        if app.cfg.use_remote && !app.cfg.manifest_url.trim().is_empty() {
            app.fetch_remote();
        }
        app
    }

    fn set_items(&mut self, items: Vec<Item>) {
        self.items = items.into_iter().filter(|i| i.is_verified()).collect();
        let valid: HashSet<String> = self.items.iter().map(|i| i.id.clone()).collect();
        self.selected.retain(|id| valid.contains(id));
        if self.category != "全部" && !self.items.iter().any(|i| i.category == self.category) {
            self.category = "全部".into();
        }
        self.rescan();
    }

    fn rescan(&mut self) {
        self.apps = detect::scan_installed();
        self.installed = detect::resolve_installed(&self.apps, &self.paths, &self.items)
            .into_iter()
            .collect();
    }

    fn start_comp_scan(&mut self) {
        self.comp_scanning = true;
        comps::spawn_scan(self.tx.clone());
    }

    fn fetch_remote(&mut self) {
        let url = self.cfg.manifest_url.trim().to_string();
        if url.is_empty() {
            return;
        }
        self.remote_loading = true;
        self.remote_status = "正在拉取远端清单…".into();
        let tx = self.tx.clone();
        let cands = net::manifest_candidates(&url);
        std::thread::spawn(move || {
            // 候选地址各开一个线程并发拉：
            //   - 新鲜源（api.github.com / raw.githubusercontent.com / gh-proxy 回源）谁先成功立刻用；
            //   - jsDelivr 这类 CDN 可能缓存旧清单，先到先存着当兜底，再等最多 1.8 秒看新鲜源有没有回来。
            let (done_tx, done_rx) = channel::<(bool, Result<String, String>)>();
            let n = cands.len();
            for cand in cands {
                let t = done_tx.clone();
                std::thread::spawn(move || {
                    // 只有能解析成 schema 2 清单的返回才算成功，避免代理/CDN 的 200 错误页抢先生效
                    let r = match net::get_text(&cand.url) {
                        Ok(text) => match crate::model::parse_remote_manifest(&text) {
                            Ok(_) => Ok(text),
                            Err(e) => Err(format!("返回内容不是有效清单: {e}")),
                        },
                        Err(e) => Err(e),
                    };
                    let _ = t.send((cand.cached, r));
                });
            }
            drop(done_tx);
            let mut mirror: Option<String> = None;
            let mut deadline: Option<Instant> = None;
            let mut last = String::from("没有可用的候选地址");
            let mut got = 0usize;
            while got < n {
                let wait = match deadline {
                    Some(d) => d.saturating_duration_since(Instant::now()),
                    None => Duration::from_secs(12),
                };
                if wait.is_zero() {
                    break;
                }
                match done_rx.recv_timeout(wait) {
                    Ok((cached, r)) => {
                        got += 1;
                        match r {
                            Ok(t) if !cached => {
                                let _ = tx.send(Ev::RemoteManifest(Ok(t)));
                                return;
                            }
                            Ok(t) => {
                                if mirror.is_none() {
                                    mirror = Some(t);
                                    deadline = Some(Instant::now() + Duration::from_millis(1800));
                                }
                            }
                            Err(e) => last = e,
                        }
                    }
                    Err(_) => break, // 等新鲜源超时 / 全部通道关闭
                }
            }
            match mirror {
                Some(t) => {
                    let _ = tx.send(Ev::RemoteManifest(Ok(t)));
                }
                None => {
                    let _ = tx.send(Ev::RemoteManifest(Err(last)));
                }
            }
        });
    }

    fn apply_remote(&mut self, text: &str) {
        match crate::model::parse_remote_manifest(text) {
            Ok(remote) => {
                // 远端仓库是唯一来源：仓库里删掉/下架的应用会同步消失（包括全部下架变成空清单），
                // 新增的会出现，地址与版本完全跟随仓库
                let total = remote.items.len();
                let n = remote.items.iter().filter(|i| i.is_verified()).count();
                let dropped = total - n;
                self.manifest_origin = format!(
                    "远端清单 · {}",
                    if remote.updated.is_empty() {
                        "已同步"
                    } else {
                        &remote.updated
                    }
                );
                self.set_items(remote.items);
                self.remote_status = if dropped > 0 {
                    format!("远端清单已生效（{n} 条可用，{dropped} 条未通过校验已忽略）")
                } else {
                    format!("远端清单已生效（共 {n} 条）")
                };
                self.toast("软件清单已与仓库同步", true);
            }
            Err(e) => {
                self.remote_status = format!(
                    "远端返回的清单格式不对（{}），继续使用当前清单",
                    short_err(&e)
                );
                self.toast("远端清单解析失败，沿用当前清单", false);
            }
        }
        self.remote_loading = false;
    }

    fn toast(&mut self, text: impl Into<String>, ok: bool) {
        self.toast = Some(Toast {
            text: text.into(),
            ok,
            born: Instant::now(),
            sticky: false,
            failure_id: None,
        });
    }

    /// 失败提示：不自动消失，点击提示可查看失败详情或关闭
    fn toast_sticky(&mut self, text: impl Into<String>, failure_id: Option<String>) {
        self.toast = Some(Toast {
            text: text.into(),
            ok: false,
            born: Instant::now(),
            sticky: true,
            failure_id,
        });
    }

    // ---- 安装 / 卸载 -------------------------------------------------------

    fn start_install(&mut self, items: Vec<Item>, dir_override: Option<String>) {
        if items.is_empty() {
            return;
        }
        for it in &items {
            self.failures.remove(&it.id);
            self.tasks.insert(
                it.id.clone(),
                TaskUi {
                    phase: Phase::Downloading,
                    got: 0,
                    total: it.size.map(|m| (m * 1048576.0) as u64),
                    note: "准备中".into(),
                },
            );
        }
        let ids: HashSet<String> = items.iter().map(|i| i.id.clone()).collect();
        self.selected.retain(|id| !ids.contains(id));
        install::install_queue(self.paths.clone(), items, dir_override, self.tx.clone());
    }

    fn start_uninstall(&mut self, it: &Item) {
        let Some(info) = self.installed.get(&it.id).cloned() else {
            return;
        };
        self.tasks.insert(
            it.id.clone(),
            TaskUi {
                phase: Phase::WaitingElevation,
                got: 0,
                total: None,
                note: "正在卸载…".into(),
            },
        );
        install::uninstall_queue(
            self.paths.clone(),
            (
                it.id.clone(),
                it.clone(),
                Some(info.uninstall).filter(|s| !s.is_empty()),
            ),
            self.tx.clone(),
        );
    }

    fn start_comp(&mut self, it: &CompItem) {
        self.comp_busy.insert(it.id.clone());
        comps::spawn_restore(self.paths.clone(), it.clone(), self.tx.clone());
    }

    fn drain_events(&mut self, ctx: &egui::Context) {
        while let Ok(ev) = self.rx.try_recv() {
            match ev {
                Ev::Started(_) => {}
                Ev::Progress {
                    id,
                    phase,
                    got,
                    total,
                    note,
                } => {
                    if let Some(t) = self.tasks.get_mut(&id) {
                        t.phase = phase;
                        t.got = got;
                        t.total = total;
                        if !note.is_empty() {
                            t.note = note;
                        }
                    }
                }
                Ev::Done {
                    id,
                    ok,
                    message,
                    kind,
                } => {
                    let name = self
                        .items
                        .iter()
                        .find(|i| i.id == id)
                        .map(|i| i.name.clone())
                        .unwrap_or_else(|| id.clone());
                    self.tasks.remove(&id);
                    self.rescan();
                    if ok {
                        self.failures.remove(&id);
                        // 有些安装器拉起子进程后立刻返回，稍后再扫一次注册表
                        self.pending_rescan = Some(Instant::now() + Duration::from_secs(6));
                        self.toast(format!("{name}：{message}"), true);
                    } else if kind == DoneKind::Install {
                        // 安装失败：记录错误详情并在卡片上标记；提示条常驻，等待用户点击查看
                        self.failures.insert(
                            id.clone(),
                            FailureUi {
                                message: message.clone(),
                            },
                        );
                        self.toast_sticky(format!("{name}：{message}"), Some(id.clone()));
                    } else {
                        // 卸载失败不覆盖安装失败记录
                        self.toast_sticky(format!("{name}：{message}"), None);
                    }
                }
                Ev::Toast { text, ok } => {
                    if ok {
                        self.toast(text, true);
                    } else {
                        self.toast_sticky(text, None);
                    }
                }
                Ev::RemoteManifest(res) => match res {
                    Ok(text) => self.apply_remote(&text),
                    Err(e) => {
                        self.remote_loading = false;
                        self.remote_status = format!("拉取失败：{}", short_err(&e));
                    }
                },
                Ev::CompScanDone(fams) => {
                    self.comp_scanning = false;
                    self.comp_families = fams.into_iter().map(|s| s.to_lowercase()).collect();
                    self.comp_scanned = true;
                }
                Ev::CompDone { id, ok, message } => {
                    self.comp_busy.remove(&id);
                    let name = self
                        .comp_items
                        .iter()
                        .find(|c| c.id == id)
                        .map(|c| c.name.clone())
                        .unwrap_or_else(|| id.clone());
                    self.toast(format!("{name}：{message}"), ok);
                    self.start_comp_scan();
                }
            }
        }
        if !self.tasks.is_empty()
            || self.remote_loading
            || self.comp_scanning
            || !self.comp_busy.is_empty()
        {
            ctx.request_repaint_after(Duration::from_millis(90));
        }
    }

    // ---- 过滤 -------------------------------------------------------------

    fn categories(&self) -> Vec<String> {
        let mut out = vec!["全部".to_string()];
        for it in &self.items {
            if !it.category.is_empty() && !out.contains(&it.category) {
                out.push(it.category.clone());
            }
        }
        out
    }

    fn filtered(&self) -> Vec<Item> {
        let q = self.search.trim().to_lowercase();
        self.items
            .iter()
            .filter(|it| self.category == "全部" || it.category == self.category)
            .filter(|it| {
                q.is_empty()
                    || it.name.to_lowercase().contains(&q)
                    || it.vendor.to_lowercase().contains(&q)
                    || it.category.to_lowercase().contains(&q)
                    || it.id.to_lowercase().contains(&q)
            })
            .cloned()
            .collect()
    }

    fn comp_filtered(&self) -> Vec<CompItem> {
        self.comp_items
            .iter()
            .filter(|c| self.comp_cat == "全部" || c.category == self.comp_cat)
            .cloned()
            .collect()
    }

    fn comp_categories(&self) -> Vec<String> {
        let mut out = vec!["全部".to_string()];
        for c in &self.comp_items {
            if !c.category.is_empty() && !out.contains(&c.category) {
                out.push(c.category.clone());
            }
        }
        out
    }

    fn comp_installed(&self, c: &CompItem) -> Option<bool> {
        match c.kind.as_str() {
            "appx" => Some(self.comp_families.contains(&c.family.to_lowercase())),
            _ => None,
        }
    }
}

fn short_err(e: &str) -> String {
    let e = e.trim();
    if e.chars().count() > 48 {
        format!("{}…", e.chars().take(48).collect::<String>())
    } else {
        e.to_string()
    }
}

fn setup_fonts(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    let regular_candidates = [
        r"C:\Windows\Fonts\msyh.ttc",
        r"C:\Windows\Fonts\msyh.ttf",
        r"C:\Windows\Fonts\Deng.ttf",
        r"C:\Windows\Fonts\simhei.ttf",
        r"C:\Windows\Fonts\simsun.ttc",
    ];
    let bold_candidates = [
        r"C:\Windows\Fonts\msyhbd.ttc",
        r"C:\Windows\Fonts\msyhbd.ttf",
        r"C:\Windows\Fonts\Dengb.ttf",
        r"C:\Windows\Fonts\simhei.ttf",
    ];
    if let Some(bytes) = regular_candidates
        .iter()
        .find_map(|p| std::fs::read(p).ok())
    {
        let mut data = egui::FontData::from_owned(bytes);
        data.index = 0; // TTC 取第 0 个字面（微软雅黑 / 等线）
        fonts.font_data.insert("cjk".into(), data);
        fonts
            .families
            .entry(FontFamily::Proportional)
            .or_default()
            .insert(0, "cjk".into());
        fonts
            .families
            .entry(FontFamily::Monospace)
            .or_default()
            .push("cjk".into());
    }
    if let Some(bytes) = bold_candidates.iter().find_map(|p| std::fs::read(p).ok()) {
        let mut data = egui::FontData::from_owned(bytes);
        data.index = 0;
        fonts.font_data.insert("cjk_bold".into(), data);
        let fam = bold_family();
        fonts
            .families
            .insert(fam.clone(), vec!["cjk_bold".into(), "cjk".into()]);
    } else {
        // 没有独立粗体文件时，粗体族退回常规字体，保证不出现缺字方块
        let fam = bold_family();
        let mut list = Vec::new();
        if fonts.font_data.contains_key("cjk") {
            list.push("cjk".into());
        } else {
            list.push("Ubuntu-Light".into());
        }
        fonts.families.insert(fam, list);
    }
    ctx.set_fonts(fonts);
}

// ---------------------------------------------------------------------------
// 通用绘制小工具
// ---------------------------------------------------------------------------
fn fit_text(painter: &egui::Painter, text: &str, font: FontId, max_w: f32) -> String {
    let w = painter
        .layout_no_wrap(text.to_string(), font.clone(), Color32::WHITE)
        .size()
        .x;
    if w <= max_w || max_w <= 8.0 {
        return text.to_string();
    }
    let mut s = text.to_string();
    while s.chars().count() > 1 {
        s.pop();
        let t = format!("{s}…");
        if painter
            .layout_no_wrap(t.clone(), font.clone(), Color32::WHITE)
            .size()
            .x
            <= max_w
        {
            return t;
        }
    }
    "…".into()
}

fn fmt_mb(v: f64) -> String {
    if v >= 1024.0 {
        format!("{:.1} GB", v / 1024.0)
    } else if v >= 100.0 {
        format!("{:.0} MB", v)
    } else {
        format!("{:.1} MB", v)
    }
}

fn fmt_bytes(b: u64) -> String {
    fmt_mb(b as f64 / 1048576.0)
}

/// 先画底、再画字的小按钮；返回是否被点击
#[allow(clippy::too_many_arguments)]
fn paint_button(
    ui: &Ui,
    rect: Rect,
    label: &str,
    fill: Color32,
    hover: Color32,
    fg: Color32,
    font: FontId,
    id: impl std::hash::Hash,
) -> Response {
    let resp = ui.interact(rect, ui.id().with(id), Sense::click());
    let p = ui.painter();
    let fill_now = if resp.hovered() { hover } else { fill };
    p.rect_filled(rect, Rounding::same(8.0), fill_now);
    p.text(rect.center(), Align2::CENTER_CENTER, label, font, fg);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

fn chip(ui: &mut Ui, label: &str, active: bool) -> Response {
    let font = if active {
        bold_font(12.5)
    } else {
        regular(12.5)
    };
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_string(), font.clone(), Color32::WHITE);
    let w = galley.size().x + 26.0;
    let (rect, _) = ui.allocate_exact_size(Vec2::new(w, 30.0), Sense::hover());
    let resp = ui.interact(rect, ui.id().with(("chip", label)), Sense::click());
    let p = ui.painter();
    let (fill, fg) = if active {
        (C_ACCENT, Color32::WHITE)
    } else if resp.hovered() {
        (Color32::WHITE, C_ACCENT)
    } else {
        (C_CARD, C_TEXT)
    };
    if active {
        p.rect_filled(rect, Rounding::same(15.0), fill);
    } else {
        p.rect(
            rect,
            Rounding::same(15.0),
            fill,
            sw(
                1.0,
                if resp.hovered() {
                    C_BORDER_HOVER
                } else {
                    C_BORDER
                },
            ),
        );
    }
    p.text(rect.center(), Align2::CENTER_CENTER, label, font, fg);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

// ---------------------------------------------------------------------------
// eframe App
// ---------------------------------------------------------------------------
impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.drain_events(ctx);
        // 键盘可达性：Esc 逐层关闭当前浮层，Ctrl+F 聚焦搜索框
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            if self.failure_view.is_some() {
                self.failure_view = None;
            } else if self.confirm_uninstall.is_some() {
                self.confirm_uninstall = None;
            } else if self.install_prompt.is_some() {
                self.install_prompt = None;
            } else if self.settings_open {
                self.settings_open = false;
            } else if self.toast.as_ref().map(|t| t.sticky).unwrap_or(false) {
                self.toast = None;
            }
        }
        if ctx.input(|i| i.modifiers.command && i.key_pressed(egui::Key::F))
            && self.tab == Tab::Apps
        {
            ctx.memory_mut(|m| m.request_focus(egui::Id::new("qz-search")));
        }
        self.draw_sidebar(ctx);
        self.draw_main(ctx);
        self.draw_toast(ctx);
        self.draw_failure_dialog(ctx);
        self.draw_confirm_uninstall(ctx);
        self.draw_install_prompt(ctx);
        self.draw_settings(ctx);
        self.handle_shot(ctx);
        if let Some(t) = self.pending_rescan {
            if Instant::now() >= t {
                self.pending_rescan = None;
                self.rescan();
                ctx.request_repaint();
            } else {
                ctx.request_repaint_after(Duration::from_millis(500));
            }
        }
        // 普通 toast 到点自动消失；失败提示（sticky）常驻，等用户点击查看或关闭
        if let Some(t) = &self.toast {
            if !t.sticky && t.born.elapsed() > Duration::from_secs(4) {
                self.toast = None;
            } else if !t.sticky {
                ctx.request_repaint_after(Duration::from_millis(250));
            }
        }
    }
}

impl App {
    /// 自检模式：等首次扫描完成后抓一张界面截图并退出
    fn handle_shot(&mut self, ctx: &egui::Context) {
        if self.shot.is_none() {
            return;
        }
        let scanned = self.comp_scanned;
        let s = self.shot.as_mut().unwrap();
        if s.born.elapsed() < Duration::from_millis(1600)
            || (!scanned && s.born.elapsed() < Duration::from_secs(10))
        {
            ctx.request_repaint_after(Duration::from_millis(150));
            return;
        }
        if !s.requested {
            s.requested = true;
            ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot);
            ctx.request_repaint();
            return;
        }
        let mut got: Option<std::sync::Arc<egui::ColorImage>> = None;
        ctx.input(|i| {
            for ev in &i.events {
                if let egui::Event::Screenshot { image, .. } = ev {
                    got = Some(image.clone());
                }
            }
        });
        if let Some(img) = got {
            let _ = write_bmp(&s.path, &img);
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        } else {
            ctx.request_repaint_after(Duration::from_millis(120));
        }
    }

    // ---- 侧栏 -------------------------------------------------------------
    fn draw_sidebar(&mut self, ctx: &egui::Context) {
        egui::SidePanel::left("nav")
            .resizable(false)
            .exact_width(216.0)
            .frame(egui::Frame::none().fill(C_SIDEBAR))
            .show(ctx, |ui| {
                ui.add_space(22.0);
                ui.horizontal(|ui| {
                    ui.add_space(20.0);
                    // logo
                    let (rect, _) = ui.allocate_exact_size(Vec2::new(40.0, 40.0), Sense::hover());
                    let p = ui.painter();
                    p.rect_filled(rect, Rounding::same(11.0), C_ACCENT);
                    // 白色下载箭头
                    let c = rect.center();
                    p.line_segment(
                        [c + Vec2::new(0.0, -9.0), c + Vec2::new(0.0, 3.0)],
                        sw(3.2, Color32::WHITE),
                    );
                    p.line_segment(
                        [c + Vec2::new(-6.5, -2.0), c + Vec2::new(0.0, 4.5)],
                        sw(3.2, Color32::WHITE),
                    );
                    p.line_segment(
                        [c + Vec2::new(6.5, -2.0), c + Vec2::new(0.0, 4.5)],
                        sw(3.2, Color32::WHITE),
                    );
                    p.line_segment(
                        [c + Vec2::new(-8.0, 9.5), c + Vec2::new(8.0, 9.5)],
                        sw(2.6, Color32::WHITE),
                    );
                    ui.add_space(6.0);
                    ui.vertical(|ui| {
                        ui.add_space(1.0);
                        ui.label(
                            RichText::new(APP_NAME)
                                .font(bold_font(21.0))
                                .color(Color32::WHITE),
                        );
                        ui.label(
                            RichText::new("装 机 管 家")
                                .font(regular(11.0))
                                .color(C_SIDEBAR_SUB),
                        );
                    });
                });
                ui.add_space(26.0);

                // 导航
                let navs = [
                    (Tab::Apps, "软件中心", "在线下载 · 静默安装", "软"),
                    (Tab::Comps, "精简组件", "官方组件 · 一键恢复", "简"),
                ];
                for (tab, title, sub, glyph) in navs {
                    let active = self.tab == tab;
                    ui.horizontal(|ui| {
                        ui.add_space(14.0);
                        let (rect, _) =
                            ui.allocate_exact_size(Vec2::new(188.0, 54.0), Sense::hover());
                        let resp = ui.interact(rect, ui.id().with(("nav", title)), Sense::click());
                        let p = ui.painter();
                        if active {
                            p.rect_filled(rect, Rounding::same(12.0), C_ACCENT);
                        } else if resp.hovered() {
                            p.rect_filled(rect, Rounding::same(12.0), C_SIDEBAR_HOVER);
                        }
                        let icon_rect = Rect::from_min_size(
                            rect.min + Vec2::new(10.0, 11.0),
                            Vec2::new(30.0, 30.0),
                        );
                        let icon_bg = if active {
                            Color32::from_rgba_unmultiplied(255, 255, 255, 42)
                        } else {
                            C_SIDEBAR_HOVER
                        };
                        p.rect_filled(icon_rect, Rounding::same(9.0), icon_bg);
                        p.text(
                            icon_rect.center(),
                            Align2::CENTER_CENTER,
                            glyph,
                            bold_font(13.5),
                            if active {
                                Color32::WHITE
                            } else {
                                C_SIDEBAR_TEXT
                            },
                        );
                        p.text(
                            rect.min + Vec2::new(50.0, 11.0),
                            Align2::LEFT_TOP,
                            title,
                            bold_font(14.5),
                            if active {
                                Color32::WHITE
                            } else {
                                Color32::from_rgb(0xDD, 0xE1, 0xEF)
                            },
                        );
                        p.text(
                            rect.min + Vec2::new(50.0, 32.0),
                            Align2::LEFT_TOP,
                            sub,
                            regular(11.0),
                            if active {
                                Color32::from_rgb(0xDC, 0xE2, 0xFF)
                            } else {
                                C_SIDEBAR_SUB
                            },
                        );
                        if resp.clicked() {
                            self.tab = tab;
                        }
                        resp.on_hover_cursor(egui::CursorIcon::PointingHand);
                    });
                    ui.add_space(6.0);
                }

                // 底部
                ui.with_layout(egui::Layout::bottom_up(egui::Align::Min), |ui| {
                    ui.add_space(16.0);
                    ui.horizontal(|ui| {
                        ui.add_space(20.0);
                        ui.label(
                            RichText::new(format!("v{VERSION} · {APP_NAME}"))
                                .size(11.0)
                                .color(C_SIDEBAR_SUB),
                        );
                    });
                    ui.add_space(8.0);
                    // 设置按钮
                    ui.horizontal(|ui| {
                        ui.add_space(14.0);
                        let (rect, _) =
                            ui.allocate_exact_size(Vec2::new(188.0, 40.0), Sense::hover());
                        let resp = ui.interact(rect, ui.id().with("nav-settings"), Sense::click());
                        let p = ui.painter();
                        if resp.hovered() {
                            p.rect_filled(rect, Rounding::same(10.0), C_SIDEBAR_HOVER);
                        }
                        p.text(
                            rect.min + Vec2::new(14.0, 12.0),
                            Align2::LEFT_TOP,
                            "设置",
                            regular(13.0),
                            C_SIDEBAR_TEXT,
                        );
                        p.text(
                            rect.max - Vec2::new(16.0, 12.5),
                            Align2::RIGHT_TOP,
                            "清单源 · 缓存",
                            regular(11.0),
                            C_SIDEBAR_SUB,
                        );
                        if resp.clicked() {
                            self.url_edit = self.cfg.manifest_url.clone();
                            self.remote_status.clear();
                            self.settings_open = true;
                        }
                        resp.on_hover_cursor(egui::CursorIcon::PointingHand);
                    });
                    ui.add_space(10.0);
                    ui.horizontal(|ui| {
                        ui.add_space(20.0);
                        ui.label(
                            RichText::new(format!("清单：{}", self.manifest_origin))
                                .size(11.0)
                                .color(C_SIDEBAR_SUB),
                        );
                    });
                    ui.add_space(4.0);
                });
            });
    }

    // ---- 主区 -------------------------------------------------------------
    fn draw_main(&mut self, ctx: &egui::Context) {
        egui::CentralPanel::default()
            .frame(egui::Frame::none().fill(C_BG))
            .show(ctx, |ui| match self.tab {
                Tab::Apps => self.draw_apps(ui),
                Tab::Comps => self.draw_comps(ui),
            });
    }

    fn draw_apps(&mut self, ui: &mut Ui) {
        ui.add_space(24.0);
        let installed_count = self
            .items
            .iter()
            .filter(|i| self.installed.contains_key(&i.id))
            .count();
        let total = self.items.len();

        // 标题块
        let row_top = ui.cursor().min.y;
        ui.horizontal(|ui| {
            ui.add_space(28.0);
            ui.vertical(|ui| {
                ui.label(RichText::new("软件中心").font(bold_font(25.0)).color(C_TEXT));
                ui.add_space(2.0);
                ui.label(RichText::new(format!("在线下载官方原版安装包并静默安装 · 共 {total} 款 · 已安装 {installed_count} 款")).font(regular(12.5)).color(C_MUTED));
            });
        });

        // 搜索框（显式坐标，避免 RTL 布局带来的伸缩/顺序问题）
        let s_rect = Rect::from_min_size(
            egui::pos2(ui.max_rect().right() - 28.0 - 250.0, row_top + 12.0),
            Vec2::new(250.0, 38.0),
        );
        let hovered = ui.rect_contains_pointer(s_rect);
        ui.painter().rect(
            s_rect,
            Rounding::same(10.0),
            C_CARD,
            sw(1.0, if hovered { C_BORDER_HOVER } else { C_BORDER }),
        );
        let inner = s_rect.shrink2(Vec2::new(13.0, 8.0));
        ui.scope_builder(
            egui::UiBuilder::new()
                .max_rect(inner)
                .layout(egui::Layout::left_to_right(egui::Align::Center)),
            |ui| {
                let (r, _) = ui.allocate_exact_size(Vec2::new(14.0, 14.0), Sense::hover());
                let c = r.center() + Vec2::new(-1.5, -1.5);
                let p = ui.painter();
                p.circle_stroke(c, 4.0, sw(1.5, C_FAINT));
                p.line_segment(
                    [c + Vec2::new(2.8, 2.8), c + Vec2::new(5.6, 5.6)],
                    sw(1.6, C_FAINT),
                );
                ui.add_space(4.0);
                ui.add(
                    egui::TextEdit::singleline(&mut self.search)
                        .id(egui::Id::new("qz-search"))
                        .frame(false)
                        .hint_text(
                            RichText::new("搜软件 / 厂商（Ctrl+F）")
                                .color(C_FAINT)
                                .size(13.0),
                        )
                        .font(FontId::proportional(13.0))
                        .desired_width(inner.width() - 40.0),
                );
            },
        );

        ui.add_space(14.0);

        // 分类
        let cats = self.categories();
        ui.horizontal_wrapped(|ui| {
            ui.add_space(28.0);
            ui.spacing_mut().item_spacing = Vec2::new(8.0, 6.0);
            for c in &cats {
                if chip(ui, c, self.category == *c).clicked() {
                    self.category = c.clone();
                }
            }
        });

        ui.add_space(12.0);

        let list = self.filtered();
        let has_bar = !self.selected.is_empty();
        let bar_h = if has_bar { 62.0 } else { 0.0 };
        let scroll_h = (ui.available_height() - bar_h - 12.0).max(120.0);

        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .max_height(scroll_h)
            .show(ui, |ui| {
                if list.is_empty() {
                    ui.add_space(70.0);
                    ui.vertical_centered(|ui| {
                        ui.label(
                            RichText::new("没有符合条件的软件")
                                .font(bold_font(16.0))
                                .color(C_MUTED),
                        );
                        ui.add_space(4.0);
                        ui.label(
                            RichText::new("换个关键词，或切回「全部」分类看看")
                                .size(12.0)
                                .color(C_FAINT),
                        );
                    });
                    ui.add_space(40.0);
                    return;
                }
                let avail = (ui.available_width() - 56.0).max(300.0);
                let gap = 16.0f32;
                let min_w = 268.0f32;
                let cols = (((avail + gap) / (min_w + gap)).floor() as usize).clamp(1, 6);
                let card_w =
                    ((avail - gap * (cols as f32 - 1.0)) / cols as f32).clamp(240.0, 420.0);
                let card_h = 132.0f32;

                ui.add_space(2.0);
                for row in list.chunks(cols) {
                    ui.horizontal(|ui| {
                        ui.add_space(28.0);
                        ui.spacing_mut().item_spacing.x = gap;
                        for it in row {
                            self.app_card(ui, it, card_w, card_h);
                        }
                    });
                    ui.add_space(gap - 8.0);
                }
                ui.add_space(14.0);
            });

        if has_bar {
            ui.add_space(4.0);
            self.batch_bar(ui);
        }
    }

    fn app_card(&mut self, ui: &mut Ui, it: &Item, w: f32, h: f32) {
        let (rect, card_resp) = ui.allocate_exact_size(Vec2::new(w, h), Sense::click());
        let selected = self.selected.contains(&it.id);
        let hovered = card_resp.hovered();
        let task = self
            .tasks
            .get(&it.id)
            .map(|t| (t.phase, t.got, t.total, t.note.clone()));
        let installed = self.installed.get(&it.id).cloned();
        let failed = self.failures.get(&it.id).cloned();

        let p = ui.painter_at(rect);
        let stroke = if selected {
            sw(1.6, C_ACCENT)
        } else if hovered {
            sw(1.0, C_BORDER_HOVER)
        } else {
            sw(1.0, C_BORDER)
        };
        p.rect(rect, Rounding::same(14.0), C_CARD, stroke);

        // 图标块
        let icon_rect =
            Rect::from_min_size(rect.min + Vec2::new(16.0, 16.0), Vec2::new(46.0, 46.0));
        p.rect_filled(icon_rect, Rounding::same(12.0), icon_color(&it.id));
        let glyph: String = it.name.chars().next().unwrap_or('?').to_string();
        p.text(
            icon_rect.center(),
            Align2::CENTER_CENTER,
            glyph,
            bold_font(20.0),
            Color32::WHITE,
        );

        // 名称 / 厂商版本
        let text_x = rect.min.x + 74.0;
        let max_text_w = rect.right() - text_x - 18.0;
        let name = fit_text(&p, &it.name, bold_font(15.0), max_text_w);
        p.text(
            egui::pos2(text_x, rect.min.y + 17.0),
            Align2::LEFT_TOP,
            name,
            bold_font(15.0),
            C_TEXT,
        );
        let sub = if it.vendor.is_empty() {
            format!("v{}", it.version)
        } else {
            format!("{} · v{}", it.vendor, it.version)
        };
        let sub = fit_text(&p, &sub, regular(12.0), max_text_w);
        p.text(
            egui::pos2(text_x, rect.min.y + 41.0),
            Align2::LEFT_TOP,
            sub,
            regular(12.0),
            C_MUTED,
        );

        // 左下状态
        let bottom_y = rect.max.y - 22.0;
        let mut btn_rect: Option<Rect> = None;
        if let Some((phase, got, total, note)) = &task {
            let (phase, got, total, note) = (*phase, *got, *total, note.as_str());
            // 进度条
            let bar = Rect::from_min_size(
                egui::pos2(rect.min.x + 16.0, bottom_y),
                Vec2::new(rect.width() - 32.0, 6.0),
            );
            p.rect_filled(
                bar,
                Rounding::same(3.0),
                Color32::from_rgb(0xEC, 0xEE, 0xF6),
            );
            let frac = match phase {
                Phase::Downloading => match total {
                    Some(tot) if tot > 0 => (got as f32 / tot as f32).clamp(0.0, 1.0),
                    _ => 0.0,
                },
                _ => 1.0,
            };
            if frac > 0.0 {
                let fw = (bar.width() * frac).max(6.0);
                let fill_rect = Rect::from_min_size(bar.min, Vec2::new(fw, bar.height()));
                p.rect_filled(fill_rect, Rounding::same(3.0), C_ACCENT);
            }
            let label = match phase {
                Phase::Downloading => {
                    if let Some(tot) = total {
                        if tot > 0 {
                            format!(
                                "下载中 {}% · {} / {}",
                                (frac * 100.0) as i32,
                                fmt_bytes(got),
                                fmt_bytes(tot)
                            )
                        } else {
                            format!("下载中 · {}", fmt_bytes(got))
                        }
                    } else if got > 0 {
                        format!("下载中 · {}", fmt_bytes(got))
                    } else if note.is_empty() {
                        "下载中…".to_string()
                    } else {
                        note.to_string()
                    }
                }
                Phase::WaitingElevation => note.to_string(),
                Phase::Installing => note.to_string(),
            };
            let label = fit_text(&p, &label, regular(11.0), rect.width() - 32.0);
            p.text(
                egui::pos2(rect.min.x + 16.0, bottom_y - 18.0),
                Align2::LEFT_TOP,
                label,
                regular(11.0),
                C_ACCENT,
            );
        } else if let Some(ins) = &installed {
            p.circle_filled(egui::pos2(rect.min.x + 21.0, bottom_y + 1.0), 3.5, C_GREEN);
            let ver = if ins.version.trim().is_empty() {
                String::new()
            } else {
                format!(" · v{}", ins.version.trim())
            };
            let txt = fit_text(
                &p,
                &format!("已安装{ver}"),
                regular(12.0),
                rect.width() - 124.0,
            );
            p.text(
                egui::pos2(rect.min.x + 30.0, bottom_y - 7.0),
                Align2::LEFT_TOP,
                txt,
                regular(12.0),
                C_GREEN,
            );
            // 卸载
            let b = Rect::from_min_size(
                egui::pos2(rect.max.x - 74.0, bottom_y - 14.0),
                Vec2::new(58.0, 30.0),
            );
            let resp = paint_button(
                ui,
                b,
                "卸载",
                Color32::from_rgb(0xF6, 0xF7, 0xFA),
                C_RED_SOFT,
                C_MUTED,
                regular(12.0),
                ("un", &it.id),
            );
            if resp.hovered() {
                p.text(
                    b.center(),
                    Align2::CENTER_CENTER,
                    "卸载",
                    regular(12.0),
                    C_RED,
                );
            }
            if resp.clicked() {
                self.confirm_uninstall = Some(it.id.clone());
            }
            btn_rect = Some(b);
        } else if let Some(f) = &failed {
            // 安装失败：红点 + 错误摘要 + 详情按钮（点击卡片或详情都能打开完整错误代码）
            p.circle_filled(egui::pos2(rect.min.x + 21.0, bottom_y + 1.0), 3.5, C_RED);
            let short = if f.message.chars().count() > 26 {
                format!("{}…", f.message.chars().take(26).collect::<String>())
            } else {
                f.message.clone()
            };
            let txt = fit_text(
                &p,
                &format!("安装失败 · {short}"),
                regular(12.0),
                rect.width() - 122.0,
            );
            p.text(
                egui::pos2(rect.min.x + 30.0, bottom_y - 7.0),
                Align2::LEFT_TOP,
                txt,
                regular(12.0),
                C_RED,
            );
            let b = Rect::from_min_size(
                egui::pos2(rect.max.x - 74.0, bottom_y - 14.0),
                Vec2::new(58.0, 30.0),
            );
            let resp = paint_button(
                ui,
                b,
                "详情",
                C_RED_SOFT,
                Color32::from_rgb(0xF8, 0xD7, 0xD7),
                C_RED,
                regular(12.0),
                ("fail-view", &it.id),
            );
            if resp.clicked() {
                self.failure_view = Some(it.id.clone());
            }
            btn_rect = Some(b);
        } else {
            let meta = match it.size {
                Some(s) => format!("未安装 · {}", fmt_mb(s)),
                None => "未安装".to_string(),
            };
            let txt = fit_text(&p, &meta, regular(12.0), rect.width() - 120.0);
            p.text(
                egui::pos2(rect.min.x + 16.0, bottom_y - 7.0),
                Align2::LEFT_TOP,
                txt,
                regular(12.0),
                C_MUTED,
            );
            // 安装
            let b = Rect::from_min_size(
                egui::pos2(rect.max.x - 74.0, bottom_y - 15.0),
                Vec2::new(58.0, 30.0),
            );
            let resp = paint_button(
                ui,
                b,
                "安装",
                C_ACCENT_SOFT,
                C_ACCENT,
                C_ACCENT,
                bold_font(12.0),
                ("in", &it.id),
            );
            if resp.hovered() {
                p.text(
                    b.center(),
                    Align2::CENTER_CENTER,
                    "安装",
                    bold_font(12.0),
                    Color32::WHITE,
                );
            }
            if resp.clicked() {
                self.install_prompt = Some(InstallPrompt {
                    item: it.clone(),
                    dir: self.paths.app_dir(it).to_string_lossy().to_string(),
                });
            }
            btn_rect = Some(b);
        }

        // 勾选角标（右上角）
        let chk = Rect::from_center_size(
            egui::pos2(rect.max.x - 25.0, rect.min.y + 25.0),
            Vec2::new(22.0, 22.0),
        );
        if selected {
            p.rect_filled(chk, Rounding::same(6.0), C_ACCENT);
            p.line_segment(
                [
                    chk.left_center() + Vec2::new(4.0, 0.5),
                    chk.center() + Vec2::new(-1.0, 5.0),
                ],
                sw(2.0, Color32::WHITE),
            );
            p.line_segment(
                [
                    chk.center() + Vec2::new(-1.0, 5.0),
                    chk.right_center() + Vec2::new(-4.0, -4.5),
                ],
                sw(2.0, Color32::WHITE),
            );
        } else if hovered || task.is_some() || installed.is_some() || true {
            p.rect(
                chk,
                Rounding::same(6.0),
                C_CARD,
                sw(1.2, if hovered { C_BORDER_HOVER } else { C_BORDER }),
            );
        }

        // 卡片点击 = 勾选/取消（点在按钮上的那次点击 egui 只给最上层按钮）
        let on_btn = btn_rect
            .map(|b| ui.rect_contains_pointer(b))
            .unwrap_or(false);
        if card_resp.clicked() && !on_btn && task.is_none() {
            if failed.is_some() {
                // 安装失败的卡片：点击直接查看失败详情
                self.failure_view = Some(it.id.clone());
            } else if selected {
                self.selected.remove(&it.id);
            } else {
                self.selected.insert(it.id.clone());
            }
        }
        if card_resp.hovered() && !on_btn && task.is_none() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
    }

    fn batch_bar(&mut self, ui: &mut Ui) {
        let picked: Vec<Item> = self
            .items
            .iter()
            .filter(|i| self.selected.contains(&i.id))
            .cloned()
            .collect();
        let total_size: f64 = picked.iter().filter_map(|i| i.size).sum();
        ui.horizontal(|ui| {
            ui.add_space(28.0);
            let w = (ui.available_width() - 28.0).max(300.0);
            let (rect, _) = ui.allocate_exact_size(Vec2::new(w, 54.0), Sense::hover());
            let p = ui.painter();
            p.rect_filled(rect, Rounding::same(14.0), C_SIDEBAR);
            p.text(
                rect.left_center() + Vec2::new(22.0, 0.0),
                Align2::LEFT_CENTER,
                format!("已选 {} 款 · 合计约 {}", picked.len(), fmt_mb(total_size)),
                bold_font(14.0),
                Color32::WHITE,
            );
            // 清空
            let clear_rect = Rect::from_center_size(
                egui::pos2(rect.right() - 190.0, rect.center().y),
                Vec2::new(64.0, 32.0),
            );
            let clear_resp = paint_button(
                ui,
                clear_rect,
                "清空",
                C_SIDEBAR_HOVER,
                Color32::from_rgb(0x32, 0x38, 0x50),
                C_SIDEBAR_TEXT,
                regular(12.5),
                "batch-clear",
            );
            if clear_resp.clicked() {
                self.selected.clear();
            }
            // 一键安装
            let go_rect = Rect::from_center_size(
                egui::pos2(rect.right() - 88.0, rect.center().y),
                Vec2::new(116.0, 34.0),
            );
            let go_resp = paint_button(
                ui,
                go_rect,
                "一键安装",
                C_ACCENT,
                C_ACCENT_HOVER,
                Color32::WHITE,
                bold_font(13.0),
                "batch-go",
            );
            if go_resp.clicked() && !picked.is_empty() {
                self.start_install(picked, None);
            }
        });
    }

    // ---- 精简组件 ---------------------------------------------------------
    fn draw_comps(&mut self, ui: &mut Ui) {
        ui.add_space(24.0);
        let items = self.comp_items.clone();
        let installed_n = items
            .iter()
            .filter(|c| self.comp_installed(c) == Some(true))
            .count();
        let missing_n = items
            .iter()
            .filter(|c| self.comp_installed(c) == Some(false))
            .count();
        let tool_n = items.iter().filter(|c| c.kind != "appx").count();

        let row_top = ui.cursor().min.y;
        let btn_rect = Rect::from_min_size(
            egui::pos2(ui.max_rect().right() - 28.0 - 84.0, row_top + 12.0),
            Vec2::new(84.0, 32.0),
        );
        ui.horizontal(|ui| {
            ui.add_space(28.0);
            ui.vertical(|ui| {
                ui.label(
                    RichText::new("精简组件")
                        .font(bold_font(25.0))
                        .color(C_TEXT),
                );
                ui.add_space(2.0);
                ui.label(
                    RichText::new("微软官方渠道恢复被精简的系统应用、解码扩展与修复工具")
                        .font(regular(12.5))
                        .color(C_MUTED),
                );
            });
        });
        let label = if self.comp_scanning {
            "扫描中…"
        } else {
            "重新扫描"
        };
        let resp = paint_button(
            ui,
            btn_rect,
            label,
            C_CARD,
            C_ACCENT_SOFT,
            C_TEXT,
            regular(12.5),
            "comp-rescan",
        );
        if resp.clicked() && !self.comp_scanning {
            self.start_comp_scan();
        }

        ui.add_space(14.0);
        // 统计条
        ui.horizontal(|ui| {
            ui.add_space(28.0);
            self.stat_pill(
                ui,
                &format!("已安装 {}", installed_n),
                C_GREEN_SOFT,
                C_GREEN,
            );
            self.stat_pill(
                ui,
                &format!("可恢复 {}", missing_n),
                C_ACCENT_SOFT,
                C_ACCENT,
            );
            self.stat_pill(
                ui,
                &format!("可选功能与修复工具 {}", tool_n),
                C_AMBER_SOFT,
                C_AMBER,
            );
        });
        ui.add_space(12.0);

        let cats = self.comp_categories();
        ui.horizontal_wrapped(|ui| {
            ui.add_space(28.0);
            ui.spacing_mut().item_spacing = Vec2::new(8.0, 6.0);
            for c in &cats {
                if chip(ui, c, self.comp_cat == *c).clicked() {
                    self.comp_cat = c.clone();
                }
            }
        });
        ui.add_space(12.0);

        let list = self.comp_filtered();
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let avail = (ui.available_width() - 56.0).max(300.0);
                let gap = 16.0f32;
                let min_w = 360.0f32;
                let cols = (((avail + gap) / (min_w + gap)).floor() as usize).clamp(1, 4);
                let card_w =
                    ((avail - gap * (cols as f32 - 1.0)) / cols as f32).clamp(300.0, 620.0);
                let card_h = 102.0f32;
                for row in list.chunks(cols) {
                    ui.horizontal(|ui| {
                        ui.add_space(28.0);
                        ui.spacing_mut().item_spacing.x = gap;
                        for c in row {
                            self.comp_card(ui, c, card_w, card_h);
                        }
                    });
                    ui.add_space(gap - 8.0);
                }
                ui.add_space(16.0);
            });
    }

    fn stat_pill(&self, ui: &mut Ui, text: &str, bg: Color32, fg: Color32) {
        let galley = ui
            .painter()
            .layout_no_wrap(text.to_string(), bold_font(12.5), fg);
        let (rect, _) =
            ui.allocate_exact_size(Vec2::new(galley.size().x + 28.0, 30.0), Sense::hover());
        let p = ui.painter();
        p.rect_filled(rect, Rounding::same(15.0), bg);
        p.text(
            rect.center(),
            Align2::CENTER_CENTER,
            text,
            bold_font(12.5),
            fg,
        );
    }

    fn comp_card(&mut self, ui: &mut Ui, c: &CompItem, w: f32, h: f32) {
        let (rect, _) = ui.allocate_exact_size(Vec2::new(w, h), Sense::hover());
        let hovered = ui.rect_contains_pointer(rect);
        let busy = self.comp_busy.contains(&c.id);
        let installed = self.comp_installed(c);
        let p = ui.painter_at(rect);

        p.rect(
            rect,
            Rounding::same(14.0),
            C_CARD,
            sw(1.0, if hovered { C_BORDER_HOVER } else { C_BORDER }),
        );

        let icon_rect =
            Rect::from_min_size(rect.min + Vec2::new(16.0, 16.0), Vec2::new(42.0, 42.0));
        p.rect_filled(icon_rect, Rounding::same(11.0), icon_color(&c.id));
        let glyph: String = c.name.chars().next().unwrap_or('?').to_string();
        p.text(
            icon_rect.center(),
            Align2::CENTER_CENTER,
            glyph,
            bold_font(18.0),
            Color32::WHITE,
        );

        let text_x = rect.min.x + 70.0;
        let right_reserved = 104.0;
        let max_text_w = (rect.right() - text_x - right_reserved).max(80.0);
        let name = fit_text(&p, &c.name, bold_font(14.5), max_text_w);
        p.text(
            egui::pos2(text_x, rect.min.y + 16.0),
            Align2::LEFT_TOP,
            name,
            bold_font(14.5),
            C_TEXT,
        );
        let desc = fit_text(&p, &c.desc, regular(12.0), max_text_w);
        p.text(
            egui::pos2(text_x, rect.min.y + 40.0),
            Align2::LEFT_TOP,
            desc,
            regular(12.0),
            C_MUTED,
        );
        // 分类小字
        p.text(
            egui::pos2(text_x, rect.min.y + 62.0),
            Align2::LEFT_TOP,
            &c.category,
            regular(11.0),
            C_FAINT,
        );

        // 右侧：状态 + 按钮
        let (badge_text, badge_fg, badge_bg) = match (c.kind.as_str(), installed) {
            ("appx", Some(true)) => ("已安装", C_GREEN, C_GREEN_SOFT),
            ("appx", Some(false)) => ("未安装", C_AMBER, C_AMBER_SOFT),
            ("appx", None) => ("检测中", C_MUTED, Color32::from_rgb(0xF0, 0xF1, 0xF5)),
            ("feature", _) => ("可选功能", C_ACCENT, C_ACCENT_SOFT),
            _ => ("修复工具", C_AMBER, C_AMBER_SOFT),
        };
        let badge_w = ui
            .painter()
            .layout_no_wrap(badge_text.to_string(), regular(11.0), badge_fg)
            .size()
            .x
            + 16.0;
        let badge_rect = Rect::from_min_size(
            egui::pos2(rect.right() - badge_w - 14.0, rect.min.y + 14.0),
            Vec2::new(badge_w, 22.0),
        );
        p.rect_filled(badge_rect, Rounding::same(11.0), badge_bg);
        p.text(
            badge_rect.center(),
            Align2::CENTER_CENTER,
            badge_text,
            regular(11.0),
            badge_fg,
        );

        // 按钮
        let (label, fill, hover_fill, fg) = if busy {
            (
                "处理中…",
                Color32::from_rgb(0xEE, 0xF0, 0xF6),
                Color32::from_rgb(0xEE, 0xF0, 0xF6),
                C_MUTED,
            )
        } else {
            match c.kind.as_str() {
                "appx" => {
                    if installed == Some(true) {
                        (
                            "已安装",
                            Color32::from_rgb(0xF4, 0xF5, 0xF9),
                            Color32::from_rgb(0xF4, 0xF5, 0xF9),
                            C_FAINT,
                        )
                    } else {
                        ("一键恢复", C_ACCENT, C_ACCENT_HOVER, Color32::WHITE)
                    }
                }
                "feature" => ("启用", C_ACCENT_SOFT, C_ACCENT, C_ACCENT),
                _ => ("执行", C_AMBER_SOFT, C_AMBER, C_AMBER),
            }
        };
        let btn_rect = Rect::from_min_size(
            egui::pos2(rect.right() - 86.0, rect.max.y - 40.0),
            Vec2::new(72.0, 28.0),
        );
        let enabled = !busy && !(c.kind == "appx" && installed == Some(true));
        let resp = ui.interact(btn_rect, ui.id().with(("comp-btn", &c.id)), Sense::click());
        let bf = if resp.hovered() && enabled {
            hover_fill
        } else {
            fill
        };
        let p = ui.painter();
        p.rect_filled(btn_rect, Rounding::same(8.0), bf);
        p.text(
            btn_rect.center(),
            Align2::CENTER_CENTER,
            label,
            bold_font(12.0),
            if resp.hovered() && enabled {
                Color32::WHITE
            } else {
                fg
            },
        );
        if enabled {
            let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
            if resp.clicked() {
                self.start_comp(c);
            }
        }
    }

    // ---- Toast ------------------------------------------------------------
    fn draw_toast(&mut self, ctx: &egui::Context) {
        let Some(t) = self.toast.clone() else { return };
        let fade = if !t.sticky && t.born.elapsed() > Duration::from_millis(3600) {
            0.55
        } else {
            1.0
        };
        let bg = if t.ok {
            Color32::from_rgb(0x1D, 0x23, 0x36)
        } else {
            Color32::from_rgb(0x7F, 0x1D, 0x1D)
        };
        let mut clicked = false;
        egui::Area::new(egui::Id::new("toast"))
            .order(egui::Order::Foreground)
            .anchor(Align2::CENTER_BOTTOM, [0.0, -26.0])
            .interactable(true)
            .show(ctx, |ui| {
                ui.set_max_width(680.0);
                egui::Frame::none()
                    .fill(bg.gamma_multiply(fade))
                    .rounding(Rounding::same(12.0))
                    .inner_margin(egui::Margin::symmetric(18.0, 10.0))
                    .show(ui, |ui| {
                        // 完整换行显示，绝不截断错误信息 / 错误代码
                        let resp = ui.add(
                            egui::Label::new(
                                RichText::new(&t.text)
                                    .font(regular(13.0))
                                    .color(Color32::WHITE),
                            )
                            .wrap()
                            .sense(egui::Sense::click()),
                        );
                        if t.sticky {
                            ui.label(
                                RichText::new(if t.failure_id.is_some() {
                                    "点击查看详情"
                                } else {
                                    "点击关闭"
                                })
                                .font(regular(11.0))
                                .color(Color32::from_rgb(0xE6, 0xC9, 0xC9)),
                            );
                        }
                        if resp.clicked() {
                            clicked = true;
                        }
                    });
            });
        if clicked {
            if let Some(id) = t.failure_id {
                self.failure_view = Some(id);
            }
            self.toast = None;
        }
    }

    // ---- 卸载确认弹窗（破坏性操作先确认，不直接执行） -------------------------
    fn draw_confirm_uninstall(&mut self, ctx: &egui::Context) {
        let Some(id) = self.confirm_uninstall.clone() else {
            return;
        };
        let Some(it) = self.items.iter().find(|i| i.id == id).cloned() else {
            self.confirm_uninstall = None;
            return;
        };
        let mut open = true;
        let mut do_confirm = false;
        let mut do_cancel = false;
        egui::Window::new(format!("卸载 · {}", it.name))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
            .default_width(420.0)
            .frame(
                egui::Frame::none()
                    .fill(C_CARD)
                    .rounding(Rounding::same(16.0))
                    .inner_margin(egui::Margin::same(22.0))
                    .stroke(sw(1.0, C_BORDER)),
            )
            .show(ctx, |ui| {
                ui.set_width(380.0);
                ui.label(
                    RichText::new("要卸载这个软件吗？")
                        .font(bold_font(15.0))
                        .color(C_TEXT),
                );
                ui.add_space(4.0);
                ui.add(
                    egui::Label::new(
                        RichText::new(
                            "将调用官方卸载程序，通常无法撤销；软件的个人数据可能一并删除。",
                        )
                        .font(regular(12.0))
                        .color(C_MUTED),
                    )
                    .wrap(),
                );
                ui.add_space(14.0);
                ui.allocate_ui_with_layout(
                    Vec2::new(ui.available_width(), 32.0),
                    egui::Layout::right_to_left(egui::Align::Center),
                    |ui| {
                        if pill(
                            ui,
                            "取消",
                            Color32::from_rgb(0xF1, 0xF2, 0xF6),
                            Color32::from_rgb(0xE4, 0xE6, 0xEE),
                            C_TEXT,
                        )
                        .clicked()
                        {
                            do_cancel = true;
                        }
                        if pill(
                            ui,
                            "卸载",
                            C_RED,
                            Color32::from_rgb(0x96, 0x1F, 0x18),
                            Color32::WHITE,
                        )
                        .clicked()
                        {
                            do_confirm = true;
                        }
                    },
                );
            });
        if do_confirm {
            self.confirm_uninstall = None;
            self.start_uninstall(&it);
        } else if do_cancel || !open {
            self.confirm_uninstall = None;
        }
    }

    // ---- 安装失败详情弹窗（显示错误代码，可复制 / 重试） --------------------
    fn draw_failure_dialog(&mut self, ctx: &egui::Context) {
        let Some(id) = self.failure_view.clone() else {
            return;
        };
        let Some(f) = self.failures.get(&id).cloned() else {
            self.failure_view = None;
            return;
        };
        let name = self
            .items
            .iter()
            .find(|i| i.id == id)
            .map(|i| i.name.clone())
            .unwrap_or_else(|| id.clone());
        let mut open = true;
        let mut do_copy = false;
        let mut do_close = false;
        let mut do_retry = false;
        egui::Window::new(format!("安装失败 · {name}"))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
            .default_width(480.0)
            .frame(
                egui::Frame::none()
                    .fill(C_CARD)
                    .rounding(Rounding::same(16.0))
                    .inner_margin(egui::Margin::same(22.0))
                    .stroke(sw(1.0, C_BORDER)),
            )
            .show(ctx, |ui| {
                ui.set_width(440.0);
                ui.label(
                    RichText::new("错误详情（含错误代码）")
                        .font(bold_font(14.0))
                        .color(C_TEXT),
                );
                ui.add_space(4.0);
                egui::Frame::none()
                    .fill(C_RED_SOFT)
                    .rounding(Rounding::same(10.0))
                    .stroke(sw(1.0, Color32::from_rgb(0xF3, 0xC7, 0xC7)))
                    .inner_margin(egui::Margin::symmetric(14.0, 12.0))
                    .show(ui, |ui| {
                        ui.add(
                            egui::Label::new(
                                RichText::new(&f.message)
                                    .font(regular(13.5))
                                    .color(C_RED),
                            )
                            .wrap(),
                        );
                    });
                ui.add_space(10.0);
                ui.add(
                    egui::Label::new(
                        RichText::new("常见原因：该软件不支持静默安装参数、安装目录不可写、UAC 被取消，或被安全软件拦截。")
                            .font(regular(12.0))
                            .color(C_MUTED),
                    )
                    .wrap(),
                );
                ui.add_space(12.0);
                ui.allocate_ui_with_layout(
                    Vec2::new(ui.available_width(), 32.0),
                    egui::Layout::right_to_left(egui::Align::Center),
                    |ui| {
                        if pill(
                            ui,
                            "关闭",
                            Color32::from_rgb(0xF1, 0xF2, 0xF6),
                            Color32::from_rgb(0xE4, 0xE6, 0xEE),
                            C_TEXT,
                        )
                        .clicked()
                        {
                            do_close = true;
                        }
                        if pill(
                            ui,
                            "复制错误信息",
                            C_ACCENT_SOFT,
                            Color32::from_rgb(0xD9, 0xDF, 0xFF),
                            C_ACCENT,
                        )
                        .clicked()
                        {
                            do_copy = true;
                        }
                        if pill(ui, "重试安装", C_ACCENT, C_ACCENT_HOVER, Color32::WHITE).clicked() {
                            do_retry = true;
                        }
                    },
                );
            });
        if do_copy {
            ctx.copy_text(format!("{name} 安装失败：{}", f.message));
            self.toast("错误信息已复制到剪贴板", true);
        }
        if do_retry {
            if let Some(it) = self.items.iter().find(|i| i.id == id).cloned() {
                self.failure_view = None;
                self.toast = None;
                self.install_prompt = Some(InstallPrompt {
                    item: it.clone(),
                    dir: self.paths.app_dir(&it).to_string_lossy().to_string(),
                });
            } else {
                self.failure_view = None;
            }
        }
        if do_close || !open {
            self.failure_view = None;
        }
    }

    // ---- 单个安装前的确认弹窗：可改这一款的安装位置 ------------------------
    fn draw_install_prompt(&mut self, ctx: &egui::Context) {
        let Some(mut p) = self.install_prompt.clone() else {
            return;
        };
        let mut open = true;
        let mut do_start = false;
        let mut do_cancel = false;
        let mut do_pick = false;
        let mut do_default = false;

        egui::Window::new(format!("安装 · {}", p.item.name))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
            .default_width(480.0)
            .frame(egui::Frame::none().fill(C_CARD).rounding(Rounding::same(16.0)).inner_margin(egui::Margin::same(22.0)).stroke(sw(1.0, C_BORDER)))
            .show(ctx, |ui| {
                ui.set_width(440.0);
                ui.label(RichText::new("安装位置").font(bold_font(14.0)).color(C_TEXT));
                ui.add_space(2.0);
                ui.label(RichText::new("绿色版会直接放进这个文件夹，官方安装包会尽量装到这里。").font(regular(12.0)).color(C_MUTED));
                ui.add_space(8.0);
                egui::Frame::none()
                    .fill(Color32::from_rgb(0xF7, 0xF8, 0xFB))
                    .rounding(Rounding::same(10.0))
                    .stroke(sw(1.0, C_BORDER))
                    .inner_margin(egui::Margin::symmetric(12.0, 9.0))
                    .show(ui, |ui| {
                        ui.add(
                            egui::TextEdit::singleline(&mut p.dir)
                                .frame(false)
                                .hint_text(RichText::new(DEFAULT_INSTALL_DIR).color(C_FAINT).size(12.5))
                                .font(FontId::proportional(12.5))
                                .desired_width(f32::INFINITY),
                        );
                    });
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    if pill(ui, "更改位置…", C_ACCENT_SOFT, Color32::from_rgb(0xD9, 0xDF, 0xFF), C_ACCENT).clicked() {
                        do_pick = true;
                    }
                    if pill(ui, "恢复默认位置", Color32::from_rgb(0xF1, 0xF2, 0xF6), Color32::from_rgb(0xE4, 0xE6, 0xEE), C_TEXT).clicked() {
                        do_default = true;
                    }
                });
                // 实时校验目录：不合法就在弹窗里直接说明原因
                if !p.dir.trim().is_empty() {
                    if let Err(e) = crate::model::validate_install_dir(&p.dir) {
                        ui.add_space(8.0);
                        ui.add(
                            egui::Label::new(
                                RichText::new(format!("目录不可用：{e}"))
                                    .font(regular(12.0))
                                    .color(C_RED),
                            )
                            .wrap(),
                        );
                    }
                }
                if p.item.silent_args.is_empty()
                    && p.item.installer != "portable"
                    && p.item.installer != "chromium"
                {
                    ui.add_space(8.0);
                    ui.add(
                        egui::Label::new(
                            RichText::new("提示：这款软件不支持静默安装，会弹出官方安装向导；请在向导里完成安装，并可在向导中选择安装位置。")
                                .font(regular(12.0))
                                .color(C_MUTED),
                        )
                        .wrap(),
                    );
                } else if !install::honors_dir(&p.item) || p.item.installer == "msi" {
                    ui.add_space(8.0);
                    let tip = if !install::honors_dir(&p.item) {
                        "提示：这款软件的官方安装器不认自定义目录，仍会装到它自己的默认位置。"
                    } else {
                        "提示：MSI 安装包会尽量按这个目录安装，个别软件可能忽略。"
                    };
                    ui.label(RichText::new(tip).font(regular(12.0)).color(C_AMBER));
                } else if p.item.installer == "portable" {
                    ui.add_space(8.0);
                    ui.label(RichText::new("提示：绿色版会直接放进这个文件夹；卸载时只删除程序文件，不会删除文件夹里的其他内容。").font(regular(12.0)).color(C_MUTED));
                }
                ui.add_space(12.0);
                // 固定 32 高，避免 with_layout 在自动高度的窗口里把剩余高度全撑开
                ui.allocate_ui_with_layout(
                    Vec2::new(ui.available_width(), 32.0),
                    egui::Layout::right_to_left(egui::Align::Center),
                    |ui| {
                        if pill(ui, "开始安装", C_ACCENT, C_ACCENT_HOVER, Color32::WHITE).clicked() {
                            do_start = true;
                        }
                        if pill(ui, "取消", Color32::from_rgb(0xF1, 0xF2, 0xF6), Color32::from_rgb(0xE4, 0xE6, 0xEE), C_TEXT).clicked() {
                            do_cancel = true;
                        }
                    },
                );
            });

        if open && !do_start && !do_cancel && ctx.input(|i| i.key_pressed(egui::Key::Enter)) {
            do_start = true;
        }
        if do_pick {
            if let Some(d) = install::pick_folder("选择安装位置") {
                p.dir = normalize_windows_path(&d);
            }
        }
        if do_default {
            p.dir = self.paths.app_dir(&p.item).to_string_lossy().to_string();
        }
        if do_start {
            match crate::model::validate_install_dir(&p.dir) {
                Ok(d) => {
                    self.install_prompt = None;
                    self.start_install(vec![p.item.clone()], Some(d));
                    return;
                }
                Err(e) => {
                    self.toast_sticky(format!("安装目录不可用：{e}"), None);
                }
            }
        }
        if do_cancel || !open {
            self.install_prompt = None;
            return;
        }
        if self.install_prompt.is_some() {
            self.install_prompt = Some(p);
        }
    }

    // ---- 设置窗口 ---------------------------------------------------------
    fn draw_settings(&mut self, ctx: &egui::Context) {
        if !self.settings_open {
            return;
        }
        let mut open = self.settings_open;
        let mut do_save_fetch = false;
        let mut do_save_only = false;
        let mut do_reset = false;
        let mut do_open_cache = false;
        let mut do_clear_cache = false;
        let mut do_pick_dir = false;
        let mut do_save_dir = false;
        let mut do_reset_dir = false;

        egui::Window::new("设置")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
            .default_width(560.0)
            .frame(egui::Frame::none().fill(C_CARD).rounding(Rounding::same(16.0)).inner_margin(egui::Margin::same(22.0)).stroke(sw(1.0, C_BORDER)))
            .show(ctx, |ui| {
                ui.set_width(520.0);
                ui.label(RichText::new("清单仓库").font(bold_font(15.0)).color(C_TEXT));
                ui.add_space(2.0);
                ui.label(RichText::new("填 GitHub 仓库或 raw 地址，启动时自动拉取；软件列表、下载地址和版本完全跟随仓库同步。").font(regular(12.0)).color(C_MUTED));
                ui.add_space(8.0);
                egui::Frame::none()
                    .fill(Color32::from_rgb(0xF7, 0xF8, 0xFB))
                    .rounding(Rounding::same(10.0))
                    .stroke(sw(1.0, C_BORDER))
                    .inner_margin(egui::Margin::symmetric(12.0, 9.0))
                    .show(ui, |ui| {
                        ui.add(
                            egui::TextEdit::singleline(&mut self.url_edit)
                                .frame(false)
                                .hint_text(RichText::new("https://github.com/<你>/<仓库名>").color(C_FAINT).size(12.5))
                                .font(FontId::proportional(12.5))
                                .desired_width(f32::INFINITY),
                        );
                    });
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    if pill(ui, "保存并拉取", C_ACCENT, C_ACCENT_HOVER, Color32::WHITE).clicked() {
                        do_save_fetch = true;
                    }
                    if pill(ui, "仅保存", C_ACCENT_SOFT, Color32::from_rgb(0xD9, 0xDF, 0xFF), C_ACCENT).clicked() {
                        do_save_only = true;
                    }
                    if pill(ui, "恢复内置清单", Color32::from_rgb(0xF1, 0xF2, 0xF6), Color32::from_rgb(0xE4, 0xE6, 0xEE), C_TEXT).clicked() {
                        do_reset = true;
                    }
                });
                ui.add_space(6.0);
                if !self.remote_status.is_empty() {
                    ui.label(RichText::new(&self.remote_status).font(regular(12.0)).color(C_MUTED));
                }
                ui.add_space(14.0);
                ui.separator();
                ui.add_space(10.0);

                ui.label(RichText::new("安装位置").font(bold_font(15.0)).color(C_TEXT));
                ui.add_space(2.0);
                ui.label(RichText::new("以后安装的软件都放到这个文件夹（每款软件一个子文件夹），下载缓存也放在里面。").font(regular(12.0)).color(C_MUTED));
                ui.add_space(8.0);
                egui::Frame::none()
                    .fill(Color32::from_rgb(0xF7, 0xF8, 0xFB))
                    .rounding(Rounding::same(10.0))
                    .stroke(sw(1.0, C_BORDER))
                    .inner_margin(egui::Margin::symmetric(12.0, 9.0))
                    .show(ui, |ui| {
                        ui.add(
                            egui::TextEdit::singleline(&mut self.install_dir_edit)
                                .frame(false)
                                .hint_text(RichText::new(DEFAULT_INSTALL_DIR).color(C_FAINT).size(12.5))
                                .font(FontId::proportional(12.5))
                                .desired_width(f32::INFINITY),
                        );
                    });
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    if pill(ui, "保存位置", C_ACCENT, C_ACCENT_HOVER, Color32::WHITE).clicked() {
                        do_save_dir = true;
                    }
                    if pill(ui, "浏览…", C_ACCENT_SOFT, Color32::from_rgb(0xD9, 0xDF, 0xFF), C_ACCENT).clicked() {
                        do_pick_dir = true;
                    }
                    if pill(ui, "恢复默认位置", Color32::from_rgb(0xF1, 0xF2, 0xF6), Color32::from_rgb(0xE4, 0xE6, 0xEE), C_TEXT).clicked() {
                        do_reset_dir = true;
                    }
                });
                ui.add_space(6.0);
                if !self.dir_status.is_empty() {
                    ui.label(RichText::new(&self.dir_status).font(regular(12.0)).color(C_MUTED));
                }
                ui.add_space(14.0);
                ui.separator();
                ui.add_space(10.0);

                ui.label(RichText::new("存储位置").font(bold_font(15.0)).color(C_TEXT));
                ui.add_space(4.0);
                ui.label(RichText::new(format!("安装根目录：{}", self.paths.data_root.display())).font(regular(12.0)).color(C_MUTED));
                ui.label(RichText::new(format!("下载缓存：{}", self.paths.cache().display())).font(regular(12.0)).color(C_MUTED));
                ui.label(RichText::new(format!("配置与记录：{}", self.paths.root.display())).font(regular(12.0)).color(C_MUTED));
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if pill(ui, "打开数据目录", Color32::from_rgb(0xF1, 0xF2, 0xF6), Color32::from_rgb(0xE4, 0xE6, 0xEE), C_TEXT).clicked() {
                        do_open_cache = true;
                    }
                    if pill(ui, "清理下载缓存", Color32::from_rgb(0xF1, 0xF2, 0xF6), Color32::from_rgb(0xE4, 0xE6, 0xEE), C_TEXT).clicked() {
                        do_clear_cache = true;
                    }
                });

                ui.add_space(16.0);
                ui.separator();
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    ui.label(RichText::new(format!("{APP_NAME} v{VERSION}")).font(bold_font(13.5)).color(C_TEXT));
                    ui.label(RichText::new("· Rust + egui · 官方原版安装包在线静默安装 · 微软官方组件恢复").font(regular(12.0)).color(C_MUTED));
                });
            });

        if do_pick_dir {
            if let Some(d) = install::pick_folder("选择默认安装位置") {
                self.install_dir_edit = normalize_windows_path(&d);
            }
        }
        if do_reset_dir {
            self.install_dir_edit = DEFAULT_INSTALL_DIR.to_string();
            do_save_dir = true;
        }
        if do_save_dir {
            let raw = self.install_dir_edit.trim().to_string();
            let norm = normalize_windows_path(if raw.is_empty() {
                DEFAULT_INSTALL_DIR
            } else {
                &raw
            });
            let applied = self.paths.set_install_dir(&norm);
            self.paths.ensure();
            // 没建成（盘符不存在/没权限）时不改写用户填的路径，只提示当前临时生效的位置
            if applied {
                self.cfg.install_dir = norm.clone();
                self.install_dir_edit = norm;
                self.dir_status = format!(
                    "已保存，后续安装都会放到 {}",
                    self.paths.data_root.display()
                );
            } else {
                self.cfg.install_dir = norm.clone();
                self.dir_status = format!(
                    "这个位置建不出来（盘符不存在或没权限），已临时改用 {}",
                    self.paths.data_root.display()
                );
            }
            self.paths.save_config(&self.cfg);
            self.rescan();
            self.toast(
                if applied {
                    "安装位置已更新"
                } else {
                    "该位置不可用，已临时改用备用目录"
                },
                applied,
            );
        }
        if do_save_fetch || do_save_only {
            self.cfg.manifest_url = self.url_edit.trim().to_string();
            self.cfg.use_remote = !self.cfg.manifest_url.is_empty();
            self.paths.save_config(&self.cfg);
            if do_save_fetch {
                if self.cfg.manifest_url.is_empty() {
                    self.remote_status = "地址是空的，填一个再拉取".into();
                } else {
                    self.fetch_remote();
                }
            } else {
                self.remote_status = "已保存".into();
            }
        }
        if do_reset {
            self.cfg.manifest_url.clear();
            self.cfg.use_remote = false;
            self.url_edit.clear();
            self.paths.save_config(&self.cfg);
            self.set_items(self.builtin_items.clone());
            self.manifest_origin = "内置清单".into();
            self.remote_status = "已切回内置清单".into();
        }
        if do_open_cache {
            let dir = self.paths.data_root.clone();
            let _ = std::fs::create_dir_all(&dir);
            let _ = std::process::Command::new("explorer.exe").arg(dir).spawn();
        }
        if do_clear_cache {
            if !self.tasks.is_empty() {
                self.toast("有安装任务进行中，暂时不能清理下载缓存", false);
            } else {
                match self.paths.clear_cache() {
                    Ok(()) => self.toast("下载缓存已清理", true),
                    Err(e) => self.toast(e, false),
                }
            }
        }
        self.settings_open = open;
    }
}

fn pill(ui: &mut Ui, label: &str, fill: Color32, hover: Color32, fg: Color32) -> Response {
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_string(), regular(12.5), fg);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(galley.size().x + 30.0, 32.0), Sense::hover());
    let resp = ui.interact(rect, ui.id().with(("pill", label)), Sense::click());
    let p = ui.painter();
    p.rect_filled(
        rect,
        Rounding::same(9.0),
        if resp.hovered() { hover } else { fill },
    );
    p.text(
        rect.center(),
        Align2::CENTER_CENTER,
        label,
        regular(12.5),
        fg,
    );
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}
