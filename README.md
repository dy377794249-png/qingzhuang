# 轻装 · QingZhuang

> 装机管家 —— 一个 3.8 MB 的 Windows 单文件小工具：**软件中心**（在线拉官方原版安装包 + 静默参数一键装）+ **精简组件**（微软官方渠道一键恢复被精简的系统应用 / 可选功能）+ **在线清单**（GitHub 仓库维护，启动自动同步）。

用 Rust 写成（eframe / egui 自绘界面 + ureq + Windows 原生 API），不打包任何第三方安装包，只存官网 / GitHub Releases 的下载直链。

![软件中心](截图/01-软件中心.png)

## 功能

### 软件中心
- 内置 21 款常用软件的官方原版直链（微信、豆包、WPS、火绒、Steam、WeGame、猫眼浏览器、ego lite、Ghost Downloader、果核看图、OPPO 互联、Snow Shot、WorkBuddy、DSH NEXT、CopyBox、酷呆桌面等），点击才下载。
- 支持搜索（名称 / 厂商 / 分类 / id）、分类筛选、多选批量安装、已装版本号识别、一键卸载。
- 安装链路：下载到 `%LOCALAPPDATA%\QingZhuang\cache` → `runas` 拉起提权 worker（弹一次 UAC）→ 官方安装包 + 静默参数 → 成功后清理安装包并刷新已安装状态。
- 绿色软件（如 CopyBox）自动落到 `%LOCALAPPDATA%\QingZhuang\apps\<id>\` 并创建桌面快捷方式。
- 安装包下载走 Windows 原生 TLS（schannel），自动识别系统代理；下载先写 `.part` 再改名，支持大小校验。

### 精简组件
- 26 项：19 个微软商店应用 / 解码扩展（Appx）、4 个 Windows 可选功能（WSL、.NET 3.5、Hyper-V、虚拟机平台）、3 个修复工具（SFC、DISM、重置商店缓存）。
- 启动自动 `Get-AppxPackage` 扫描，已装显示绿色「已安装」，被精简的显示「一键恢复」。
- Appx 恢复三级回落，全部微软官方通道：当前进程 `Add-AppxPackage -RegisterByFamilyName` → 提权从 `C:\Program Files\WindowsApps` 找 `AppxManifest.xml` 注册 → `winget --source msstore` 兜底。
- 可选功能用系统自带 `dism /online /enable-feature`；修复工具用系统自带 `sfc` / `dism`。

![精简组件](截图/02-精简组件.png)

### 在线清单（GitHub 仓库维护）
- 清单仓库：[dy377794249-png/qingzhuang-manifest](https://github.com/dy377794249-png/qingzhuang-manifest)。客户端默认已内置该地址，新电脑装上即用，无需配置。
- 启动时把仓库主页 / blob / raw 链接自动展开成 6 条候选并发竞速：`api.github.com` raw 接口、`raw.githubusercontent.com`、`fastly.jsdelivr.net`、`gcore.jsdelivr.net`、`cdn.jsdelivr.net`、`gh-proxy.com`，谁先成功用谁；全部失败静默回落内置清单。
- 合并规则：内置为底，远端按 `id` 覆盖同名条目 / 追加新条目；`status` 非 `verified` 的条目不显示。
- 以后加软件、改版本号，只改清单仓库里的 `manifest.json` 并 push，客户端下次启动自动生效，**不用重新打包 EXE**。

![设置](截图/03-设置.png)

## 快速开始

- 直接运行 `轻装.exe`（Windows 10 / 11 x64，免安装、不写系统目录，数据都在 `%LOCALAPPDATA%\QingZhuang`）。
- 安装、卸载、启用可选功能、恢复组件都会弹一次 UAC，需要点「是」。
- 本仓库源码不包含编译产物；EXE 请在本地 `cargo build --release` 生成，或从 Releases 获取。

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
├─ qingzhuang/                 # Rust 工程（约 2600 行，7 个模块）
│  ├─ src/
│  │  ├─ main.rs               # 入口 + 隐藏的 --worker / --selftest / --screenshot
│  │  ├─ model.rs              # 数据结构（Item / Manifest / Config / Paths）
│  │  ├─ detect.rs             # 注册表 Uninstall 扫描 → 已安装识别
│  │  ├─ net.rs                # HTTPS 客户端：系统代理、schannel，清单候选地址展开
│  │  ├─ install.rs            # 下载 → 提权 worker → 静默安装 / 绿色落地 / 卸载
│  │  ├─ comps.rs              # Appx 扫描与恢复、DISM 可选功能、修复工具
│  │  └─ ui.rs                 # egui 界面：软件中心 / 精简组件 / 设置 / Toast
│  ├─ assets/                  # 内置清单 manifest.json、组件定义 components.json、图标
│  ├─ Cargo.toml
│  └─ build.rs
├─ 截图/                        # 界面截图
├─ 使用说明.md                  # 离线版使用与维护说明
└─ README.md
```

### 扩展方式
- **加软件**：改清单仓库 `manifest.json`（`installer` 支持 `nsis / inno / msi / custom / portable`），不改代码。
- **加组件 / 修复工具**：改 `qingzhuang/assets/components.json`（`kind`: `appx / feature / tool`），不改代码。
- **加功能页**：`ui.rs` 的 `Tab` 枚举加一项 + 侧栏加导航 + `draw_main` 加分支；后台任务沿用 `Ev` 事件枚举 + 独立线程，不阻塞界面。

## 已验证（真机 Windows 11 x64）
- 21 条直链全部 `verified`；16 款本机已装软件注册表识别正确。
- CopyBox 实测 HTTPS 下载 4.2 MB，PE 头校验通过，绿色落地 + 桌面快捷方式创建并清理成功。
- 组件扫描 89 个 Appx 包族，26 项状态（已安装 14 / 可恢复 5 / 可选功能与修复工具 7）正确。
- 在线清单拉取/合并：无配置文件启动即命中远端清单（`api.github.com` 约 1.2 s），21 条可用。

## 已知边界
- UAC 授权无法绕过；个别国产安装器即使带静默参数仍可能弹出自身界面。
- 软件出新版后（如豆包安装包文件名带版本号），需在清单仓库更新对应 `url` 与 `version`。
- Appx 恢复第三级 `winget --source msstore` 需本机有 winget 且能访问微软商店；前两级不依赖联网。

## 版本
- v0.1.1：默认接入在线清单仓库，6 路候选并发拉取，设置界面文案优化。
- v0.1.0：首个可用版本（软件中心 21 款 + 精简组件 26 项 + 设置）。