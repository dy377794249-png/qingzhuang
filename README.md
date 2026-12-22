# 轻装 · QingZhuang

> 装机管家 —— 一个 3.8 MB 的 Windows 单文件小工具：**软件中心**（在线拉官方原版安装包 + 静默参数一键装，可自选安装位置）+ **精简组件**（微软官方渠道一键恢复被精简的系统应用 / 可选功能）+ **在线软件仓库**（GitHub 维护、可随时更换，清单规则 v2，附带维护 CLI 与 AI SKILL）。

用 Rust 写成（eframe / egui 自绘界面 + ureq + Windows 原生 API），不打包任何第三方安装包，只存官网 / GitHub Releases 的下载直链。

![软件中心](截图/01-软件中心.png)

## v0.2.0 新增

- **可选安装位置**：默认装到 `D:\QingZhuang`（每款软件一个子文件夹，下载缓存也在里面）；设置里可全局改，每次点「安装」还会弹出确认框可单独改这一款的位置。NSIS / Inno / MSI / 绿色版会自动拼对应的目录参数，清单里也可用 `dirArgs` 自定义；绿色软件实际落地位置会被记录，卸载时能准确定位。
- **软件仓库可更换、完全以仓库为准同步**：不再与内置清单做并集合并——仓库里删掉 / 下架的软件会从软件中心消失，新增的会出现，下载地址与版本完全跟随仓库。jsDelivr 等 CDN 缓存旧的清单只作兜底，优先使用 api.github.com / raw / gh-proxy 的新鲜清单。
- **清单规则 v2（[qingzhuang-manifest](https://github.com/dy377794249-png/qingzhuang-manifest)）**：每款软件一个 `apps/<id>.json`，`manifest.json` 自动生成；新增 `schema.md`、`schema/app.schema.json`、`templates/app.template.json`、`scripts/qz.py`（build / check --online / add / update / remove / new / list / show）、`SKILL.md`（交给任意 AI Agent 即可接管维护）、`.github/workflows/check.yml`（每日自动校验、自动重建清单与验链）。

## 功能

### 软件中心
- 默认从在线软件仓库拉取清单（21 款：微信、豆包、豆包输入法、WPS Office、火绒、雷神加速器、Steam、WeGame、猫眼浏览器、ego lite、Ghost Downloader、果核看图、OPPO 互联、Snow Shot、WorkBuddy、DSH NEXT、ZCode、Nola Translator、CC-Switch、酷呆桌面、CopyBox 等），点击才下载。
- 支持搜索（名称 / 厂商 / 分类 / id）、分类筛选、多选批量安装、已装版本号识别、一键卸载。
- 单个「安装」会先弹出安装确认框：显示这一款的安装目录，可「更改位置…」「恢复默认位置」，确认后才开始；批量「一键安装」按默认目录走。
- 安装链路：下载到 `<安装根目录>\Cache` → `runas` 拉起提权 worker（弹一次 UAC）→ 官方安装包 + 静默参数 + 目录参数 → 成功后清理安装包并刷新已安装状态。
- 绿色软件（如 CopyBox）直接放到 `<安装根目录>\CopyBox\` 并创建桌面快捷方式，实际路径写入 `%LOCALAPPDATA%\QingZhuang\installed.json`。
- 安装包下载走 Windows 原生 TLS（schannel），自动识别系统代理；下载先写 `.part` 再改名，支持大小校验。

### 精简组件
- 26 项：19 个微软商店应用 / 解码扩展（Appx）、4 个 Windows 可选功能（WSL、.NET 3.5、Hyper-V、虚拟机平台）、3 个修复工具（SFC、DISM、重置商店缓存）。
- 启动自动 `Get-AppxPackage` 扫描，已装显示绿色「已安装」，被精简的显示「一键恢复」。
- Appx 恢复三级回落，全部微软官方通道：当前进程 `Add-AppxPackage -RegisterByFamilyName` → 提权从 `C:\Program Files\WindowsApps` 找 `AppxManifest.xml` 注册 → `winget --source msstore` 兜底。
- 可选功能用系统自带 `dism /online /enable-feature`；修复工具用系统自带 `sfc` / `dism`。

![精简组件](截图/02-精简组件.png)

### 在线软件仓库（规则 v2）
- 清单仓库：[dy377794249-png/qingzhuang-manifest](https://github.com/dy377794249-png/qingzhuang-manifest)。客户端默认已内置该地址，新电脑装上即用；「设置 → 清单仓库」可填任意 GitHub 仓库 / raw 地址并点「保存并拉取」。
- 仓库结构：`apps/<id>.json`（每款软件一个文件，20 行左右）→ `python scripts/qz.py build` → 生成根目录 `manifest.json`，客户端只读 `manifest.json`。
- 规则要点（完整见仓库 `schema.md`）：`id` 全小写且与文件名一致；分类固定 8 类；`installer` 六选一（`nsis` / `inno` / `msi` / `chromium` / `custom` / `portable`）；`silentArgs` 静默参数；`dirArgs` 可选自定义目录模板（`{dir}` 占位）；`detect.keyName` / `displayName` 匹配注册表卸载项；`status` 为 `verified` 才显示。
- 维护工具 `scripts/qz.py`（Python 标准库，无第三方依赖）：`build`、`check --online`、`add`、`update`、`remove`、`new`、`list`、`show`；`SKILL.md` 写清所有规则与步骤，换任何 AI Agent 都能接管；Actions 每天北京时间 06:00 自动校验 + 验链并上传报告，网页改完 `apps/*.json` 会自动重建并提交 `manifest.json`。
- 拉取策略：把仓库主页 / blob / raw 链接展开成 6 条候选并发请求；api / raw / gh-proxy 等新鲜源谁先成功立刻用，jsDelivr 等 CDN 缓存源只做兜底（最多等 1.8 秒新鲜源）；全部失败静默回落内置清单。
- 以后加软件、改版本号、换下载源，只改清单仓库（或 `qz.py add/update`）并 push，客户端下次启动自动生效，**不用重新打包 EXE**。
- 别人想建自己的软件库：Fork 仓库 → 改 `apps/*.json` → `build` 提交 → 在「设置」填自己的仓库地址即可。

![设置](截图/03-设置.png)

![安装确认](截图/04-安装确认.png)

## 快速开始

- 直接运行 `轻装.exe`（Windows 10 / 11 x64，免安装；配置与记录在 `%LOCALAPPDATA%\QingZhuang`，软件与缓存在 `D:\QingZhuang`，都可在设置里改）。
- 安装、卸载、启用可选功能、恢复组件都会弹一次 UAC，需要点「是」。
- 本仓库源码不包含编译产物；EXE 请在本地 `cargo build --release` 生成，或从 Releases 获取（最新 `v0.2.0` 附件 `QingZhuang.exe`）。

## 构建

```bash
# 方式一：Windows 本机（需 Rust stable + MSVC 或 GNU 工具链）
cargo build --release --manifest-path qingzhuang/Cargo.toml

# 方式二：Linux 交叉编译 Windows x64（需 rustup target add x86_64-pc-windows-gnu 与 mingw-w64）
cd qingzhuang
cargo build --release
# 产物：target/x86_64-pc-windows-gnu/release/qingzhuang.exe
```

主要依赖：`eframe 0.29`（egui）、`ureq 2`（`native-tls`）、`serde / serde_json`、`winreg 0.52`、`windows-sys 0.59`，构建期 `winresource` 嵌入图标。

## 目录结构

```
轻装/
├─ qingzhuang/                 # Rust 工程（约 2700 行，7 个模块）
│  ├─ src/
│  │  ├─ main.rs               # 入口 + 隐藏的 --worker / --selftest / --screenshot
│  │  ├─ model.rs              # 数据结构（Item / Manifest / Config / Paths）、安装目录与便携版记录
│  │  ├─ detect.rs             # 注册表 Uninstall 扫描 → 已安装识别（含绿色软件）
│  │  ├─ net.rs                # HTTPS 客户端：系统代理、schannel，清单候选地址展开
│  │  ├─ install.rs            # 下载 → 提权 worker → 静默安装（含目录参数）/ 绿色落地 / 卸载
│  │  ├─ comps.rs              # Appx 扫描与恢复、DISM 可选功能、修复工具
│  │  └─ ui.rs                 # egui 界面：软件中心 / 精简组件 / 安装确认弹窗 / 设置 / Toast
│  ├─ assets/                  # 内置兜底清单 manifest.json（schema 2）、组件定义、图标
│  ├─ Cargo.toml
│  └─ build.rs
├─ 截图/                        # 界面截图（4 张）
├─ 使用说明.md                  # 使用与维护说明
└─ README.md
```

### 扩展方式
- **加软件**：改清单仓库 `apps/<id>.json`（`qz.py add` / 手动 / 网页均可），不改代码。
- **加组件 / 修复工具**：改 `qingzhuang/assets/components.json`（`kind`: `appx / feature / tool`），不改代码。
- **加功能页**：`ui.rs` 的 `Tab` 枚举加一项 + 侧栏加导航 + `draw_main` 加分支；后台任务沿用 `Ev` 事件枚举 + 独立线程，不阻塞界面。

## 已验证（真机 Windows 11 x64）

- 21 条直链全部 `verified`；`qz.py check --online` 在 Windows 11 与 Linux 上均 21/21 通过。
- 默认安装目录 `D:\QingZhuang` 自动创建；CopyBox 绿色版实测落到 `D:\QingZhuang\CopyBox\CopyBox.exe`，记录写入 `installed.json`，桌面快捷方式创建并清理成功；16 款本机已装软件注册表识别正确。
- v2 远端清单拉取（`api.github.com` 约 1.1 s，优先于 CDN 缓存源），软件中心 21 款按新分类顺序展示。
- 组件扫描 89 个 Appx 包族，26 项状态（已安装 14 / 可恢复 5 / 可选功能与修复工具 7）正确。

## 已知边界
- UAC 授权无法绕过；个别国产安装器即使带静默参数仍可能弹出自身界面。
- `chromium`（猫眼、ego lite）和未写 `dirArgs` 的 `custom` 安装器不认自定义目录，会装到它自己的默认位置（安装确认框会提示）；MSI 的 `INSTALLDIR` 多数生效，个别包可能忽略。
- 电脑没有 D 盘或目录不可写时，安装根目录自动回退到 `%LOCALAPPDATA%\QingZhuang\data` 并在设置里提示。
- 软件出新版后（如豆包 / 火绒安装包文件名带版本号），需更新清单对应 `url` 与 `version`；GitHub 项目推荐 `releases/latest/download/<文件名>` 永久直链。
- Appx 恢复第三级 `winget --source msstore` 需本机有 winget 且能访问微软商店；前两级不依赖联网。

## 版本
- v0.2.0：可选安装位置（默认 `D:\QingZhuang` + 设置全局 + 单软件确认弹窗 + 目录参数适配 + 便携版路径记录）；软件仓库可更换且全量同步（新鲜源优先）；清单规则 v2 + 自动生成索引 + `qz.py` CLI + `SKILL.md` + Actions 定时校验。
- v0.1.1：默认接入在线清单仓库，6 路候选并发拉取，设置界面文案优化。
- v0.1.0：首个可用版本（软件中心 21 款 + 精简组件 26 项 + 设置）。