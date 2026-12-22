# 轻装 · QingZhuang

> 装机管家 —— 一个 3.8 MB 的 Windows 单文件小工具：**软件中心**（在线拉官方原版安装包 + 静默参数一键装，可自选安装位置）+ **精简组件**（微软官方渠道一键恢复被精简的系统应用 / 可选功能）+ **在线软件仓库**（GitHub 维护、可随时更换，清单规则 v2，附带维护 CLI 与 AI SKILL）。

用 Rust 写成（eframe / egui 自绘界面 + ureq + Windows 原生 API），不打包任何第三方安装包，只存官网 / GitHub Releases 的下载直链。

**客户端源码、软件清单、维护工具、AI 接管手册、自动检查都已经合并在这一个仓库里**（原 `qingzhuang-manifest` 仓库已合并并归档）。

![软件中心](截图/01-软件中心.png)

## v0.2.6 新增（21 款软件实装回归修复）

- **21 款软件逐款实装验证**：新增隐藏自测入口 `--test-install <report.json> <id> [dir]`，走与界面完全相同的下载 / 参数拼装 / 提权 worker 流程；实测 19 款安装成功（其中 CC-Switch、酷呆桌面、Nola Translator、Steam、ZCode 为全新安装，雷神加速器通过官方界面完成安装）。
- **CC-Switch 已装识别修复**：MSI 实际注册的显示名是 `CC Switch`（无连字符），清单 `detect.displayName` 同步修正，装完立即显示「已安装」。
- **WeGame 改为交互安装**：/S 会让内层 WeGameMiniLoader 停在隐藏窗口不下载，改为 `silentArgs: []` 弹出安装界面（勾选协议后点「立即安装」）。
- **自检不再破坏真实记录**：`--selftest` 的绿色版测试改用缓存目录内的隔离 Paths，并备份/还原桌面快捷方式，不再清空 `installed.json` 里用户的 CopyBox 记录。
- WPS Office 在部分环境安装器约 30 秒后无提示退出 -1（不弹窗也不安装，签名校验正常），属安装器自身行为，清单备注已说明。

## v0.2.5 新增（下载提速 · 猫眼修复 · 分类修正 · UI 人机功效优化）

- **并行下载加速**：下载引擎重构——服务器支持 Range 时按最多 12 个连接分段并发下载（>2MB 自动启用；8MB 以下 2 连接、32MB 以下 6 连接），各线程写各自区间、完成后 rename；不支持 Range 自动回退单连接，任一分段失败自动重试并回退单连接。实测猫眼浏览器 164MB 安装包：单连接约 1.0 MB/s → 多连接约 4 MB/s+（受宽带/代理上限影响）。
- **猫眼浏览器修复**：新版安装器改为 CatsxpSoftware Update（Omaha 分支），传旧 Chromium 参数（`--system-level --do-not-launch-chrome`）会报 `0x80040C01`；清单改为 `silentArgs: []`（不传参数即可静默安装，装完自动打开浏览器）。
- **分类修正**：WorkBuddy、DSH NEXT、ZCode、CC-Switch 归为「AI 工具」。
- **按 Apple Design Skill 优化 UI**：正文/次要文本对比度全部 ≥ 4.5:1（次要文字 `#798096→#5C6375`、占位 `#A8AEC0→#666D82`、强调蓝 `#4F6BFF→#3D55D9`，绿/红/琥珀同步加深）；小字号抬到 11/12px；按钮点击目标统一 ≥ 58×30；卸载加入确认弹窗；支持 Esc 逐层关闭浮层、Ctrl+F 聚焦搜索、安装确认框 Enter 开始安装。

## v0.2.4 新增（果核看图等校验文件名的安装器修复）

- **清单新增 `fileName` 字段**：指定下载保存时使用的文件名（只能写文件名本身，需带扩展名）。有些安装器会校验自身文件名，改名就立即返回退出码 1（例如果核看图：必须按原文件名 `GuoHeView_v3.6.0.141-安装包.exe` 保存才能运行）。
- **果核看图清单修正**：安装器禁用静默安装（`/S` 会空跑并退出 0 而不安装），改为 `silentArgs` 留空走官方安装向导（向导内可自行选择安装目录，默认 `C:\Program Files\GuoheView`），`installer` 设为 `custom` 不传它不认的 `/D`。
- **交互安装提示更准确**：`silentArgs` 为空的软件在安装确认框里提示会弹出官方向导、可在向导中选择安装位置。
- 清单工具 `qz.py` 支持 `--file-name`，`schema.md` / `schema/app.schema.json` / 模板同步补充字段说明。

## v0.2.3 新增（安装失败可见 + 任意安装目录修复）

- **任意安装目录**：修复 NSIS `/D=`、Inno `/DIR=`、MSI `INSTALLDIR=` 参数在含空格 / 中文路径下被二次加引号导致安装失败的问题；目录参数改为按安装器规则原样拼接（worker 用 `raw_arg` 原样传给安装器），并在下载前校验路径（空路径、非法字符、盘符不存在、目标是文件都会直接给出具体原因）。
- **安装失败显示错误代码**：安装器非零退出显示 `安装器退出代码 N（0xXXXXXXXX）`；worker 阶段失败（目录创建失败、无法启动安装程序）显示具体原因；UAC 取消显示错误代码 1223；提权进程没有回传结果时显示提权进程退出码。
- **失败详情不再一闪而过**：失败后提示条常驻不消失（点击查看详情），软件卡片显示红色「安装失败 · 原因」和「详情」按钮；详情弹窗完整换行显示错误代码，支持「复制错误信息」与「重试安装」。
- **火绒个人版**：清单改为不传静默参数（官方 5.0.11.0 之后不再支持 `/S`），以官方安装向导完成安装，`/D` 预设安装目录。
- **失败保留安装包**：安装器报错不再删除已下载的安装包，修正问题后重试可直接复用缓存。

## v0.2.2 新增（安全与可靠性加固）

- **绿色版卸载防误删**：`installed.json` 改为记录实际落地的 exe 文件路径；卸载只删除这个程序文件和桌面快捷方式，文件夹里还有别的文件就保留；重装不会覆盖目标文件夹里的同名无关文件。
- **下载校验与缓存隔离**：清单支持可选 `sha256`（`qz.py hash <url>` 可生成），下载完成自动校验；缓存按 `<id>/<版本+地址指纹>/<原文件名>` 隔离，清单换版本/换地址不会复用旧包；安装器报错会清理坏包；设置页新增「清理下载缓存」。
- **同步更可靠**：空清单可正常同步；GitHub 仓库主页同时尝试 `main` / `master` 默认分支；代理/CDN 返回的 200 错误页不会顶掉有效清单。
- **文档与许可证**：修正 `SKILL.md`、`使用说明.md` 中错误的“右上角齿轮设置”为真实的「左侧栏最下面 → 设置」；补 MIT `LICENSE`；版本号统一由 `Cargo.toml` 提供。
- **自动测试**：GitHub Actions 新增 Windows Rust 检查（`cargo fmt --check` / `cargo test` / `cargo clippy` / `cargo build --release`），Python 清单工具也增加单元测试。

## v0.2.1 新增（单仓库）

- **两个仓库合并为一个**：清单相关的 `apps/*.json`、根目录 `manifest.json`、`scripts/qz.py`、`schema.md`、`SKILL.md`、`templates/`、`schema/`、`.github/workflows/check.yml` 全部搬进本仓库根目录，和客户端源码 `qingzhuang/` 放在一起；加软件、改链接、发客户端都只在这一个仓库里完成。
- **客户端默认清单地址跟随合并**：`DEFAULT_MANIFEST_URL` 改为 `https://github.com/dy377794249-png/qingzhuang`，新电脑第一次打开就直接从本仓库拉清单。
- **内置兜底清单自动同步**：`python scripts/qz.py build` 和 GitHub Actions 在生成根目录 `manifest.json` 时会同步更新 `qingzhuang/assets/manifest.json`（编译进 EXE 的离线兜底），不再需要人工维护两份。
- **SKILL.md 补全“别人拿这一个仓库搭自己的软件商店”的完整用法**：Fork → 启用 Actions → 改 `apps/` → 换仓库地址即可用；想改默认地址 / 名字 / 图标再改一行源码重新编译。详见 [`SKILL.md`](SKILL.md) 任务 5。

## v0.2.0 新增

- **可选安装位置**：默认装到 `D:\QingZhuang`（每款软件一个子文件夹，下载缓存也在里面）；设置里可全局改，每次点「安装」还会弹出确认框可单独改这一款的位置。NSIS / Inno / MSI / 绿色版会自动拼对应的目录参数，清单里也可用 `dirArgs` 自定义；绿色软件实际落地位置会被记录，卸载时能准确定位。
- **软件仓库可更换、完全以仓库为准同步**：不再与内置清单做并集合并——仓库里删掉 / 下架的软件会从软件中心消失，新增的会出现，下载地址与版本完全跟随仓库。jsDelivr 等 CDN 缓存旧的清单只作兜底，优先使用 api.github.com / raw / gh-proxy 的新鲜清单。
- **清单规则 v2**：每款软件一个 `apps/<id>.json`，`manifest.json` 自动生成；新增 `schema.md`、`schema/app.schema.json`、`templates/app.template.json`、`scripts/qz.py`（build / check --online / add / update / remove / new / list / show）、`SKILL.md`（交给任意 AI Agent 即可接管维护）、`.github/workflows/check.yml`（每日自动校验、自动重建清单与验链）。

## 功能

### 软件中心
- 默认从本仓库拉取清单（21 款：微信、豆包、豆包输入法、WPS Office、火绒、雷神加速器、Steam、WeGame、猫眼浏览器、ego lite、Ghost Downloader、果核看图、OPPO 互联、Snow Shot、WorkBuddy、DSH NEXT、ZCode、Nola Translator、CC-Switch、酷呆桌面、CopyBox 等），点击才下载。
- 支持搜索（名称 / 厂商 / 分类 / id）、分类筛选、多选批量安装、已装版本号识别、一键卸载。
- 单个「安装」会先弹出安装确认框：显示这一款的安装目录，可「更改位置…」「恢复默认位置」，确认后才开始；批量「一键安装」按默认目录走。
- 安装链路：下载到 `<安装根目录>\Cache\<id>\<版本指纹>\` → `runas` 拉起提权 worker（弹一次 UAC）→ 官方安装包 + 静默参数 + 目录参数 → 成功后清理安装包并刷新已安装状态。
- 绿色软件（如 CopyBox）直接放到 `<安装根目录>\CopyBox\` 并创建桌面快捷方式，记录实际 exe 文件路径到 `%LOCALAPPDATA%\QingZhuang\installed.json`；卸载只删除这个 exe，不递归删除文件夹。
- 安装包走 Windows 原生 TLS（schannel），自动识别系统代理；下载先写 `.part` 再改名、校验大小；清单填写了 `sha256` 时还会校验 SHA-256，缓存按版本/地址隔离并可一键清理。

### 精简组件
- 26 项：19 个微软商店应用 / 解码扩展（Appx）、4 个 Windows 可选功能（WSL、.NET 3.5、Hyper-V、虚拟机平台）、3 个修复工具（SFC、DISM、重置商店缓存）。
- 启动自动 `Get-AppxPackage` 扫描，已装显示绿色「已安装」，被精简的显示「一键恢复」。
- Appx 恢复三级回落，全部微软官方通道：当前进程 `Add-AppxPackage -RegisterByFamilyName` → 提权从 `C:\Program Files\WindowsApps` 找 `AppxManifest.xml` 注册 → `winget --source msstore` 兜底。
- 可选功能用系统自带 `dism /online /enable-feature`；修复工具用系统自带 `sfc` / `dism`。

![精简组件](截图/02-精简组件.png)

### 在线软件仓库（规则 v2，同仓库根目录）
- 仓库：<https://github.com/dy377794249-png/qingzhuang>。客户端默认已内置该地址，新电脑装上即用；「设置 → 清单仓库」可填任意 GitHub 仓库 / raw 地址并点「保存并拉取」。
- 仓库结构：`apps/<id>.json`（每款软件一个文件，20 行左右）→ `python scripts/qz.py build` → 生成根目录 `manifest.json`（并同步到 `qingzhuang/assets/manifest.json`），客户端只读 `manifest.json`。
- 规则要点（完整见 [`schema.md`](schema.md)）：`id` 全小写且与文件名一致；分类固定 8 类；`installer` 六选一（`nsis` / `inno` / `msi` / `chromium` / `custom` / `portable`）；`silentArgs` 静默参数；`dirArgs` 可选自定义目录模板（`{dir}` 占位）；`sha256` 可选安装包校验和；`detect.keyName` / `displayName` 匹配注册表卸载项；`status` 为 `verified` 才显示。机器可读规则见 [`schema/app.schema.json`](schema/app.schema.json)。
- 维护工具 [`scripts/qz.py`](scripts/qz.py)（Python 标准库，无第三方依赖）：`build`、`check --online`、`add`、`update`、`remove`、`new`、`list`、`show`、`hash`；[`SKILL.md`](SKILL.md) 写清所有规则与步骤，换任何 AI Agent 都能接管。
- 拉取策略：把仓库主页 / blob / raw 链接展开成 6 条候选（仓库主页同时尝试 `main` 和 `master`，共 12 条）并发请求；api / raw / gh-proxy 等新鲜源谁先成功立刻用，jsDelivr 等 CDN 缓存源只做兜底（最多等 1.8 秒新鲜源）；返回内容必须能解析为 schema 2 清单才生效，全部失败静默回落内置清单。
- 以后加软件、改版本号、换下载源，只改 `apps/*.json`（或 `qz.py add/update`）并 push，客户端下次启动自动生效，**不用重新打包 EXE**。

![设置](截图/03-设置.png)

![安装确认](截图/04-安装确认.png)

## 清单维护速查

```bash
# 1. 加软件（自动校验并生成 manifest.json）
python scripts/qz.py add "微信" --id wechat --category 沟通社交 --installer nsis \
  --silent-arg /S --url https://dldir1.qq.com/weixin/Windows/WeChatSetup.exe \
  --key-name Weixin --display-name 微信 --version 4.2.1 --size 270 \
  --homepage https://pc.weixin.qq.com/ --note "官方固定包名"

# 2. 联网确认下载地址可用
python scripts/qz.py check --online --report report.md

# 3. 提交推送，客户端下次启动就同步了
git add -A && git commit -m "add: 微信" && git push
```

不想用命令行？直接复制 `templates/app.template.json` 成 `apps/<id>.json` 改内容，然后跑 `python scripts/qz.py build`。
在 GitHub 网页上直接改 `apps/*.json` 也可以：Actions 会自动重建 `manifest.json` 并同步兜底清单。

| 命令 | 作用 |
| --- | --- |
| `build` | 校验 `apps/*.json`，重新生成 `manifest.json` 并同步 `qingzhuang/assets/manifest.json` |
| `build --check` | 只校验不写入；清单过期或兜底副本不一致会报错（CI 用） |
| `check --online [--report report.md]` | 联网检查每个已上架软件的下载地址，可写 Markdown 报告；有失败返回退出码 1 |
| `add "名称" --id xx ...` | 新增软件并重建清单 |
| `update xx --url ... --version ...` | 修改已有软件（只改给了值的字段）并重建清单 |
| `remove xx` | 删除（下架）并重建清单 |
| `new xx` | 按模板生成草稿 `apps/xx.json`（`status=draft`） |
| `list` / `show xx` | 查看清单 / 查看某条 JSON |

**自动化**：`.github/workflows/check.yml` 每次改动 `apps/` 等清单路径、以及每天北京时间 06:00 自动跑规则校验 + 重建清单 + 联网验链，报告写入运行摘要并上传为附件；网页改了 `apps/*.json` 忘了 `build` 会自动重建并提交。GitHub runner 在海外，个别国内 CDN 偶尔超时，所以 CI 用 `--no-fail` 只记录不标红；本机跑 `check --online` 仍是失败返回退出码 1（可配 Windows 任务计划定时跑）。

**换个 AI Agent 接管**：把 [`SKILL.md`](SKILL.md) 交给它即可，里面写清了规则、命令、每种任务的步骤和“别人复制整套软件商店”的做法。如果对方完全不懂电脑，SKILL 的「任务 0」是给 AI 照着念的傻瓜带练流程：从注册 GitHub、Fork、启用自动任务到在「轻装」里填自己的仓库地址，一步一点哪里都写好了。

**别人想拿这个仓库搭自己的软件商店**：见 [`SKILL.md`](SKILL.md) 任务 5 —— Fork 本仓库 → 启用 Actions → 按规则改 `apps/*.json` + `build` → 在轻装「设置 → 清单仓库」填 `https://github.com/<你>/<仓库名>` → 保存并拉取；想改默认地址 / 名字 / 图标再改 `qingzhuang/src/model.rs` 等重新编译。

## 快速开始

- 直接运行 `轻装.exe`（Windows 10 / 11 x64，免安装；配置与记录在 `%LOCALAPPDATA%\QingZhuang`，软件与缓存在 `D:\QingZhuang`，都可在设置里改）。
- 安装、卸载、启用可选功能、恢复组件都会弹一次 UAC，需要点「是」。
- 本仓库源码不包含编译产物；EXE 请在本地 `cargo build --release` 生成，或从 [Releases v0.2.6](https://github.com/dy377794249-png/qingzhuang/releases/tag/v0.2.6) 下载 `QingZhuang.exe`（3,961,856 字节，SHA-256 `7e7beb695034e8ccfa6e710d1f72cd89373a362610afffd13c964d0be9aa0e50`）。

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
qingzhuang/                    # 单仓库根目录
├─ apps/<id>.json              # 软件清单：每款软件一个文件（平时只改这里）
├─ manifest.json               # 自动生成的汇总索引（客户端只读它，不要手改）
├─ scripts/qz.py               # 清单维护工具：校验 / 生成 / 联网检查 / 增删改
├─ schema.md                   # 清单规则全文
├─ schema/app.schema.json      # 机器可读 JSON Schema
├─ templates/app.template.json # 新增软件模板
├─ SKILL.md                    # 任意 AI Agent 接管手册
├─ report.md                   # 最近一次链接检查报告
├─ .github/workflows/check.yml # 自动校验 + 重建清单 + 每日验链
├─ qingzhuang/                 # 客户端 Rust 工程（约 3200 行，7 个模块）
│  ├─ src/
│  │  ├─ main.rs               # 入口 + 隐藏的 --worker / --selftest / --screenshot
│  │  ├─ model.rs              # 数据结构（Item / Manifest / Config / Paths）、默认清单地址、安装目录与便携版记录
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
- **加软件**：改 `apps/<id>.json`（`qz.py add` / 手动 / 网页均可）并 `build`，不改客户端代码、不用发新版。
- **加组件 / 修复工具**：改 `qingzhuang/assets/components.json`（`kind`: `appx / feature / tool`），不改代码。
- **加功能页**：`ui.rs` 的 `Tab` 枚举加一项 + 侧栏加导航 + `draw_main` 加分支；后台任务沿用 `Ev` 事件枚举 + 独立线程，不阻塞界面。

## 已验证（真机 Windows 11 x64）

- 21 条直链全部 `verified`；`qz.py check --online` 在 Windows 11 与 Linux 上均 21/21 通过。
- 默认安装目录 `D:\QingZhuang` 自动创建；CopyBox 绿色版实测落到 `D:\QingZhuang\CopyBox\CopyBox.exe`，记录写入 `installed.json`，桌面快捷方式创建并清理成功；16 款本机已装软件注册表识别正确。
- v2 远端清单拉取（`api.github.com` 约 1.1 s，优先于 CDN 缓存源），软件中心 21 款按新分类顺序展示。
- 组件扫描 89 个 Appx 包族，26 项状态（已安装 14 / 可恢复 5 / 可选功能与修复工具 7）正确。
- v0.2.1：合并后的单仓库 `qz.py build --check` 通过；客户端默认地址指向本仓库，自检确认远端清单通过 `api.github.com` 拉到。
- v0.2.2：`python scripts/test_qz.py` 8 项通过；GitHub Actions 的 Windows Rust 作业全部通过——`cargo fmt --check`、20 项单元测试（便携版只删自身 exe / 保留共享目录兄弟文件 / 拒绝覆盖同名无关文件 / 升级替换、SHA-256 校验、缓存隔离与清理、空清单解析、GitHub `main`/`master` 与 jsDelivr 候选等）、`cargo clippy --all-targets -- -D warnings`、`cargo build --release`；Linux 交叉 `cargo check --all-targets` 同样通过，构建产物 3.8 MB 并在 Actions 产物中提供下载。

## 已知边界
- UAC 授权无法绕过；个别国产安装器即使带静默参数仍可能弹出自身界面。
- `chromium`（猫眼、ego lite）和未写 `dirArgs` 的 `custom` 安装器不认自定义目录，会装到它自己的默认位置（安装确认框会提示）；MSI 的 `INSTALLDIR` 多数生效，个别包可能忽略。
- 电脑没有 D 盘或目录不可写时，安装根目录自动回退到 `%LOCALAPPDATA%\QingZhuang\data` 并在设置里提示。
- 软件出新版后（如豆包 / 火绒安装包文件名带版本号），需更新清单对应 `url` 与 `version`；GitHub 项目推荐 `releases/latest/download/<文件名>` 永久直链。
- Appx 恢复第三级 `winget --source msstore` 需本机有 winget 且能访问微软商店；前两级不依赖联网。

## 许可证

本项目采用 MIT 许可证，详见 [`LICENSE`](LICENSE)。Fork、修改、再分发时保留原版权与许可声明即可。

## 版本
- v0.2.6：新增 `--test-install` 自动化实装入口并完成 21 款清单实装回归；修正 CC-Switch 已装识别（`CC Switch`）；WeGame 改为交互安装（`/S` 会挂起）；`--selftest` 改为隔离测试、不再清空 CopyBox 安装记录。
- v0.2.5：并行分段下载引擎（最多 12 连接，Range 回退单连接）；猫眼浏览器清单改为无参数静默安装（修复 0x80040C01）；WorkBuddy/DSH NEXT/ZCode/CC-Switch 归为 AI 工具；按 Apple HIG 提升对比度、字号、控件尺寸，卸载确认弹窗，Esc/Ctrl+F/Enter 键盘可达性。
- v0.2.4：清单新增 `fileName` 字段（指定下载保存的文件名，修复校验自身文件名的安装器）；果核看图改为官方安装向导安装（其安装器不支持静默安装，`/S` 空跑退出 0）；交互安装提示更准确；`qz.py` 支持 `--file-name`。
- v0.2.3：任意安装目录修复（NSIS `/D=`、Inno `/DIR=`、MSI `INSTALLDIR=` 原样传参 + 目录预校验）；安装失败显示错误代码（退出码 / 十六进制 / worker 原因 / UAC 1223），失败提示常驻、卡片红色标记、详情弹窗可复制可重试；火绒个人版改为交互向导安装；失败保留安装包缓存。
- v0.2.2：绿色版卸载防误删（只删实际 exe）；下载支持可选 `sha256` 校验 + 缓存按版本隔离 + 失败清理坏包 + 设置页「清理下载缓存」；空清单同步与 `main`/`master` 默认分支兼容；修正小白文档设置入口；补 MIT LICENSE；统一版本号来源；新增 Rust 与 Python 自动测试。
- v0.2.1：客户端与清单合并为单仓库 `qingzhuang`；客户端默认清单地址改为本仓库；`qz.py build` 与 Actions 自动同步 `qingzhuang/assets/manifest.json`；`SKILL.md` 补充“拿一个仓库搭自己的软件商店”的完整步骤。
- v0.2.0：可选安装位置（默认 `D:\QingZhuang` + 设置全局 + 单软件确认弹窗 + 目录参数适配 + 便携版路径记录）；软件仓库可更换且全量同步（新鲜源优先）；清单规则 v2 + 自动生成索引 + `qz.py` CLI + `SKILL.md` + Actions 定时校验。
- v0.1.1：默认接入在线清单仓库，6 路候选并发拉取，设置界面文案优化。
- v0.1.0：首个可用版本（软件中心 21 款 + 精简组件 26 项 + 设置）。