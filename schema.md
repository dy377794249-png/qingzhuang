# 轻装软件清单规则（Schema v2）

> 这份规则管两件事：**apps/ 里的每个软件文件怎么写**，以及 **manifest.json 是怎么从它们自动生成的**。
> 客户端（轻装）只读仓库根目录的 `manifest.json`；`manifest.json` 是自动生成的索引，不要手改。

## 1. 仓库结构

```
qingzhuang/（仓库根目录）
├─ apps/                    ← 每个软件一个文件，文件名 = <id>.json（你平时只改这里）
│   ├─ wechat.json
│   ├─ copybox.json
│   └─ ...
├─ templates/
│   └─ app.template.json    ← 新增软件的空白模板
├─ schema/
│   └─ app.schema.json      ← 机器可读的 JSON Schema（编辑器可自动提示）
├─ scripts/
│   └─ qz.py                ← 校验 / 生成 / 联网检查 / 增删改 的小工具
├─ manifest.json            ← 【自动生成】apps/*.json 的汇总索引，客户端只读它
├─ schema.md                ← 本文档
├─ SKILL.md                 ← 给 AI Agent 的操作手册（换个 Agent 把这个文件交给它就行）
└─ .github/workflows/check.yml  ← 每天自动校验 + 检查链接
```

## 2. 新增 / 修改软件的流程

**方式 A：用命令行（推荐，自动校验）**

```bash
# 新增
python scripts/qz.py add "微信" --id wechat --category 沟通社交 --installer nsis \
    --silent-arg /S --url https://dldir1.qq.com/weixin/Windows/WeChatSetup.exe \
    --key-name Weixin --display-name 微信 --version 4.2.1 --size 270 \
    --homepage https://pc.weixin.qq.com/ --note "官方固定包名"

# 更新（只改给了值的字段）
python scripts/qz.py update wechat --url https://... --version 4.2.2

# 下架 / 删除
python scripts/qz.py remove wechat

# 校验 + 重建 manifest.json
python scripts/qz.py build

# 联网检查所有下载地址还活着（可写报告）
python scripts/qz.py check --online --report report.md

# 看一眼当前清单
python scripts/qz.py list
```

**方式 B：手动编辑**

1. 把 `templates/app.template.json` 复制成 `apps/<id>.json` 改内容（或直接改已有文件）。
2. 运行 `python scripts/qz.py build`，它会校验并重新生成 `manifest.json`。
3. 提交并推送 `apps/` 与 `manifest.json`。客户端下次启动（或在设置里点「保存并拉取」）就同步了。

**方式 C：在 GitHub 网页上改**

直接在网页编辑 `apps/<id>.json` 提交即可。仓库自带的 GitHub Actions 会自动跑 `build` 并提交 `manifest.json`，同时检查链接。

## 3. 文件命名与 id 规则

- 文件必须是 `apps/<id>.json`，全小写。
- `id` 只能用 **小写字母、数字、短横线 `-`**，2~40 位，以字母或数字开头，例如 `wechat`、`dsh-next`、`copybox`。
- `id` 必须与文件名一致：`apps/copybox.json` → `"id": "copybox"`。
- `id` 一经发布不要改（客户端靠它判断「已安装」和记录绿色软件位置）。

## 4. 字段说明

| 字段 | 必填 | 类型 | 说明 |
| --- | --- | --- | --- |
| `id` | 是 | 字符串 | 唯一标识，规则见上 |
| `name` | 是 | 字符串 | 客户端显示的名称，≤40 字；也是默认安装子文件夹的名字 |
| `vendor` | 否 | 字符串 | 厂商 / 作者 |
| `category` | 是 | 字符串 | **固定 8 选 1**：`沟通社交`、`AI 工具`、`系统工具`、`办公学习`、`游戏`、`网络工具`、`图像影音`、`开发工具` |
| `version` | 否 | 字符串 | 展示用版本号，如 `4.2.1` 或 `最新版` |
| `size` | 否 | 数字 | 安装包大约多少 MB（只用于展示，不填也行） |
| `installer` | 是 | 字符串 | `nsis` / `inno` / `msi` / `chromium` / `custom` / `portable` 之一 |
| `silentArgs` | 否 | 字符串数组 | 静默安装参数，原样传给安装器。`portable` 不需要 |
| `dirArgs` | 否 | 字符串数组 | 自定义目录参数模板，`{dir}` 代表安装目录；不写就按 `installer` 自动生成（见第 5 节） |
| `detect.keyName` | 否 | 字符串 | 注册表卸载项**键名**，精确匹配（含 `{GUID}` 的也可以写全） |
| `detect.displayName` | 否 | 字符串 | 注册表卸载项**显示名**关键字，包含匹配 |
| `url` | 是 | 字符串 | 官方原版安装包直链，`https://` 开头 |
| `sha256` | 否 | 字符串 | 可选的安装包 SHA-256（64 位十六进制）；填写后客户端下载完自动校验，可用 `python scripts/qz.py hash <url>` 获取；留空或删掉表示不校验 |
| `fileName` | 否 | 字符串 | 可选。下载保存时使用的文件名（只写文件名本身，带 `.exe`/`.msi` 等扩展名）。有些安装器会校验自身文件名，改名就返回退出码 1（如 `GuoHeView_v3.6.0.141-安装包.exe`）；留空则按下载地址推导 |
| `mirrors` | 否 | 字符串数组 | 备用下载地址，主地址失败时客户端依次重试 |
| `homepage` | 否 | 字符串 | 软件主页 / 下载页 |
| `status` | 是 | 字符串 | `verified`（上架显示）/ `draft`（草稿）/ `broken`（失效暂不显示）/ `archived`（已下架） |
| `note` | 否 | 字符串 | 备注 |

> 不允许写规则以外的字段（防止拼错字段名）。

## 5. installer 类型与参数怎么填

客户端安装时会把 `silentArgs` 接在安装包后面；**指定安装目录**的参数则按 `installer` 自动拼在最后。

> `silentArgs` 可以留空：留空时不会传任何静默参数，安装器会弹出官方安装向导（适合不支持静默安装的软件，例如火绒个人版 6.x）。此时目录参数依然会传给安装器作为预设安装位置。

> `chromium` 类型（猫眼等）留空表示按安装器默认方式静默安装（不传参数）。

> 有些安装器会校验自身文件名（例如果核看图：改名后立即返回退出码 1），同时忽略 `/D=` 固定装到自己的目录——这类软件请用 `fileName` 指定原文件名，并把 `installer` 设为 `custom`（不传自动生成的目录参数）。

| installer | 适合的软件 | silentArgs 示例 | 自动加的目录参数 | 目录是否生效 |
| --- | --- | --- | --- | --- |
| `nsis` | 大多数国产软件、Electron 打包的安装器 | `["/S"]` | `/D=<目录>`（NSIS 规定必须放最后） | 生效 |
| `inno` | Inno Setup 安装器（常见于开源工具） | `["/VERYSILENT","/SUPPRESSMSGBOXES","/NORESTART","/SP-"]` | `/DIR="<目录>"` | 生效 |
| `msi` | 微软 MSI 包 | `["/qn","/norestart"]`（客户端会自动补 `/i <文件>`） | `INSTALLDIR="<目录>"` | 多数生效 |
| `chromium` | 猫眼浏览器、ego lite 这类 Chromium 内核浏览器 | `["--system-level","--do-not-launch-chrome"]` | 不传 | 不生效（装它自己的位置） |
| `custom` | 静默参数比较特殊的官方安装器 | 按官方文档填，如 `["-S"]`、`["--command=quiet_install"]`、`["-silent","-auto_install"]` | 不传；除非写了 `dirArgs` | 除非写了 `dirArgs` |
| `portable` | 绿色单文件 exe | 不需要 | 不需要：客户端直接把 exe 放进目标文件夹并建桌面快捷方式 | 生效（卸载只删这个 exe，不删文件夹里的其他文件） |

**自定义目录参数 `dirArgs`**（只在 `custom`/`chromium` 确实支持指定目录时才写）：

```json
"dirArgs": ["/S", "/D={dir}"]
```

客户端会把 `{dir}` 替换成用户选的目录（逐项替换，不改顺序），并**原样拼接到命令行末尾**（不会再自动加引号）。需要引号的安装器请自己在模板里写引号，例如 `"/DIR=\"{dir}\""`；NSIS 的 `/D={dir}` 按官方规定不能加引号。至少要有一项包含 `{dir}`，且 `portable` 不允许写 `dirArgs`。

**常见例子**

```json
// NSIS
{ "installer": "nsis", "silentArgs": ["/S"] }

// Inno Setup
{ "installer": "inno", "silentArgs": ["/VERYSILENT", "/SUPPRESSMSGBOXES", "/NORESTART", "/SP-"] }

// MSI
{ "installer": "msi", "silentArgs": ["/qn", "/norestart"] }

// 绿色版
{ "installer": "portable" }

// 特殊参数
{ "installer": "custom", "silentArgs": ["--command=quiet_install"] }
```

## 6. detect：怎么判断「已安装」

客户端会扫描注册表这三个位置的卸载项：

```
HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\*
HKLM\SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall\*
HKCU\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\*
```

先拿 `detect.keyName` 和卸载项键名比对（精确匹配，带 `{GUID}` 也行；`keyName` 可以带外层 `{...}`），没命中再拿 `detect.displayName` 做「显示名包含关键字」匹配。两个都留空就只能靠绿色版目录判断。

**怎么查这两项**：装一遍该软件，在 PowerShell 里跑：

```powershell
Get-ItemProperty HKLM:\Software\Microsoft\Windows\CurrentVersion\Uninstall\*,
  HKLM:\Software\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall\*,
  HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\* |
  Where-Object { $_.DisplayName -like "*关键字*" } |
  Select-Object PSChildName, DisplayName, DisplayVersion, UninstallString
```

`PSChildName` 就是键名 → `keyName`；`DisplayName` 里挑一个稳定的词 → `displayName`。
`portable`（绿色版）不用填 `detect`，客户端用安装记录和默认文件夹判断。

## 7. url / mirrors：下载地址规则

1. **必须是官方原版安装包的直链**（`https://` 开头），不要网盘中转页、不要第三方下载站的“高速下载器”。
2. 链接要尽量**长期稳定**：
   - 官网有固定包名的用官网直链（如微信、豆包、WPS、火绒）。
   - GitHub 开源项目用 `releases/latest/download/<文件名>` 永久直链：
     `https://github.com/<owner>/<repo>/releases/latest/download/<asset>`
     这样软件发新版时**不用改清单**也会自动下到最新版（前提是作者发布的文件名固定）。如果作者文件名里带版本号，就写具体版本的直链，发版后更新 `url` 和 `version`。
   - 非常见域名优先填 `mirrors`（比如 GitHub 加速镜像、官网备用 CDN）。
3. `mirrors` 只在主地址失败时才会尝试，不会并发抢速。
4. 改完链接后跑 `python scripts/qz.py check --online`，确认每个地址返回 200。

## 8. status 与上下架

| 值 | 含义 | 客户端是否显示 |
| --- | --- | --- |
| `verified` | 已核实可用，正式上架 | 显示 |
| `draft` | 草稿，还没弄好 | 不显示 |
| `broken` | 链接暂时失效 | 不显示 |
| `archived` | 已下架（保留记录） | 不显示 |

- **临时下架**：把 `status` 改成 `archived` 或 `broken`，重新 `build`。
- **彻底删除**：`python scripts/qz.py remove <id>`（或直接删 `apps/<id>.json`），重新 `build`。
- 客户端每次拉取都是**以仓库为唯一来源整体同步**：仓库里没有的软件会从软件中心消失，新增的会出现，下载地址和版本完全跟随仓库。

## 9. manifest.json（自动生成，勿手改）

```json
{
  "schema": 2,
  "updated": "2026-12-22",
  "count": 21,
  "verified": 21,
  "note": "由 scripts/qz.py build 根据 apps/*.json 自动生成，请勿手改",
  "items": [ /* 所有 apps/*.json 补全默认值后的数组，按分类固定顺序 + 名称排序 */ ]
}
```

- `build` 时如果条目内容没变，会保留原来的 `updated` 日期，避免无意义提交。
- `build --check` 只校验不写入；`apps/` 改了却忘记重新 `build` 时会报错并列出差异。
- 客户端兼容性：客户端只认 `schema`、`updated`、`items`；`dirArgs` 是 v0.2.0 新增、`sha256` 是 v0.2.2 新增的可选字段，旧版客户端会忽略不认识的字段。空清单（`items: []`）也是合法清单，客户端会同步为空。

## 10. 提交前检查清单

- [ ] 文件名 = `<id>.json`，`id` 与文件名一致
- [ ] `category` 是 8 个固定分类之一
- [ ] `url` 是官方原版直链，`check --online` 通过
- [ ] 如填写了 `sha256`，确认地址更新后同步更新（可用 `python scripts/qz.py hash <url>` 获取）
- [ ] `installer` / `silentArgs` 正确，`dirArgs` 只在需要时写且含 `{dir}`
- [ ] 运行 `python scripts/qz.py build` 并一起提交 `manifest.json`