---
name: qingzhuang
description: 维护「轻装（QingZhuang）」单仓库（客户端 + 软件清单，仓库名 qingzhuang）。当需要给轻装增加软件、修改下载地址/版本/静默参数/安装目录参数、下架软件、检查链接、定时更新清单，或把整套软件商店复制成自己的时使用本技能。即使对方完全不懂电脑，也能照本文件「任务 0」手把手教他从零搭好自己的软件商店。只要拿到本文件，任何 AI Agent 都能按规则接管这个仓库。
---

# 轻装 · 单仓库 AI Agent 操作手册

你正在维护「轻装（QingZhuang）」Windows 软件安装器的仓库。
**客户端源码、发布文件、在线软件清单、维护工具、自动检查全部在这一个仓库里**（仓库名 `qingzhuang`，默认分支 `main`）：

- `apps/<id>.json` 每个软件一个文件；`scripts/qz.py build` 把它们汇总成仓库根目录的 `manifest.json`；轻装客户端只读根目录的 `manifest.json`。
- `qingzhuang/` 是客户端 Rust 源码（eframe/egui）。**平时加软件、改链接不需要动它。**
- 客户端默认的清单地址就是本仓库：`https://github.com/dy377794249-png/qingzhuang`。

**核心原则：只改 `apps/*.json`（或 `templates/`、文档），永远不要手改根目录的 `manifest.json`——它必须由 `scripts/qz.py build` 生成。**

规则全文见 `schema.md`，机器可读 Schema 见 `schema/app.schema.json`。

---

## 开始之前（给 AI Agent 的硬规定）

如果向你求助的人说自己**不懂电脑 / 不会操作 / 只想有一套自己的软件商店**，或者把本文件丢给你但没有说明要干什么：

1. **先看「任务 0」，照里面的傻瓜流程带他做。** 不要先给他讲仓库结构、命令行、Git、JSON 这些词。
2. **不要甩命令让他自己敲**：不要让他 `git clone`、装 Python、装 Rust、改配置、编辑 JSON——这些要么你替他做，要么绕开。
3. **能用你的电脑/浏览器/终端工具替他做的，就直接替他做**；你操作不了他的电脑时，一次只让他做一个动作，告诉他点屏幕上哪个按钮，等他回你“好了”再给下一步。
4. **英文按钮都翻译成中文意思**（例如 `Fork` = 点这个按钮复制一份到自己账号），不要只丢英文。
5. **不要向他索要密码、邮箱验证码、GitHub 令牌**；需要登录/收验证码时，让他自己在官方页面完成，你只告诉他点哪里。
6. 他说“看不懂 / 不会 / 卡住了”时，不要责备，换更细的点击步骤，或直接提出替他远程操作。
7. 他不需要一开始就改代码、改名字、改图标；**先让他有一套能用的（Fork + 填地址），以后想改再按「任务 5」进阶。**

---

## 任务 0：对方完全不懂电脑——带他从零搭好自己的软件商店（傻瓜流程）

目标：让一个**只会聊天、只会点鼠标**的人，在 10 分钟内拥有自己的软件商店，能打开「轻装」看到自己账号下的软件清单。不需要他懂原理。

### 0.1 先用一句话问清三件事（最多问 3 个，别一次问一堆）

1. 「你现在用的是 Windows 电脑（Win10 / Win11）吗？」——「轻装」只能在 Windows 电脑上用。
2. 「你有 GitHub 账号吗？」——如果他问“GitHub 是啥 / 不知道 / 没有”，就当作没有，走第 0.2 步注册；并告诉他“GitHub 就是一个放文件的网站，免费注册，相当于你的网上储物柜”。
3. 「你想在软件商店里放哪些软件？」——如果他说不知道/随便，就先用仓库现有的 21 款软件，以后随时能改；不用等他列清单。

另外顺口确认：他电脑上有没有已经下载好的 `轻装.exe`？没有的话第 4 步带他下载；有的话直接用。

### 0.2 标准带练流程（按顺序做，做完一步再下一步）

> 你能用浏览器或电脑操作工具替他做时，直接替他点；不能时，把下面每一小步拆成一条消息发给他，让他照着点。

**第 1 步：准备 GitHub 账号（已有账号就跳到第 2 步）**

告诉他：
1. 打开网址 `https://github.com/signup`（让他直接在浏览器地址栏输入，或你帮他打开）。
2. 页面上的三个框依次填：邮箱（他自己的常用邮箱）、密码（自己设一个记住）、用户名 Username（**用英文小写字母 + 数字**，比如 `xiaoming-2026`，不要用中文和空格）。
3. 点绿色按钮 **Create account**（创建账号）。
4. 按页面提示完成验证（拼图/点图/选图片）；如果往邮箱发了验证码，让他去邮箱里找 GitHub 发来的数字填进去。
5. 注册成功后如果回到登录页，点 **Sign in**（登录），输入邮箱和密码登录。
6. 确认成功的标志：网页右上角出现他刚注册的头像或用户名。

> 提醒他：不要把密码或验证码发给你；他只需要告诉你“登录好了”。

**第 2 步：把这个仓库复制一份到他自己账号下（Fork）**

告诉他：
1. 在同一个浏览器打开 `https://github.com/dy377794249-png/qingzhuang`。
2. 看页面右上方，找到 **Fork** 按钮（有的页面显示成一个分叉图标 + “Fork”），点它。
3. 会跳到 “Create a new fork”（创建副本）页面，名字不用改，直接点页面下方绿色按钮 **Create fork**（创建副本）。
4. 等几秒钟，页面自动跳转后，看浏览器地址栏应该变成 `https://github.com/他的用户名/qingzhuang`。
5. 确认成功的标志：页面左上角标题是 `他的用户名 / qingzhuang`，并且标题下面有一行小字 “forked from …”（说明是从原仓库复制来的）。

> 如果他之前点过 Fork、已经有自己的 qingzhuang 仓库，就不用再 Fork，直接去第 3 步。

**第 3 步：打开自动处理功能（Actions）**

告诉他：
1. 在自己仓库页面的上方一排标签里，找到并点击 **Actions**（自动任务）。
2. 如果页面中间出现绿色按钮 **I understand my workflows, go ahead and enable them**（我明白，启用自动任务），点它；如果出现的是列表，就点列表里叫 **check** 的那一项，再点右侧的 **Enable workflow**（启用）。
3. 看到列表里有 `check` 这一项就够了，可以不管它，点回页面上方的 **Code**（代码）标签回到文件列表。

> 这一步是可选的保险：就算没点，仓库也能用；点了之后以后改软件清单会自动帮他更新。

**第 4 步：打开「轻装.exe」**

如果他电脑上没有 `轻装.exe`：
1. 打开 `https://github.com/dy377794249-png/qingzhuang/releases/latest`。
2. 找到最新版本下面的 **Assets**（附件），点下载 **QingZhuang.exe**。
3. 下载完在“下载”文件夹里双击它。
4. 如果 Windows 弹出蓝色提示 “Windows 已保护你的电脑”，让他点 **更多信息**（More info），再点 **仍要运行**（Run anyway）。

如果他电脑上已经有 `轻装.exe`，直接双击打开即可。

**第 5 步：把软件商店地址换成他自己的仓库**

告诉他（把 `<他的用户名>` 换成第 1 步注册的名字，你可以直接帮他拼好这一整行发给他复制）：
1. 在「轻装」窗口**左侧栏最下面**点 **设置**（不是右上角，界面上没有齿轮图标）。
2. 找到最上面 **清单仓库** 下面的长输入框。
3. 把框里原来的字全部删掉，输入（或粘贴）这一行：
   `https://github.com/<他的用户名>/qingzhuang`
4. 点蓝色按钮 **保存并拉取**。
5. 等 1～3 秒，输入框下面会出现一行小字，类似 **“远端清单已生效（共 21 条）”**；下面的软件卡片也显示了软件。
6. 点设置窗口右上角的关闭按钮，回到软件中心。

**到这里就成功了。** 他已经有了一套属于自己的软件商店地址；以后想换软件、加软件，全部交给你处理就行。

### 0.3 怎么判断真的成功（Agent 自查）

- 他的仓库：浏览器打开 `https://github.com/<他的用户名>/qingzhuang` 能看到 `apps` 文件夹和 `manifest.json`。
- 客户端：设置 → 清单仓库里显示的是 `https://github.com/<他的用户名>/qingzhuang`，下面提示远端清单已生效。
- Actions（如果启用了）：页面里 `check` 最近一次运行是绿色对勾。刚 Fork 时可能还没有记录，可以手动点一次 `Run workflow` 或等下次改动。

### 0.4 之后想改自己的软件清单（不要教小白命令，直接替他做）

如果他有软件想增加/删除/改下载地址：

- **你有终端/文件工具时**：直接按「任务 1 / 任务 2 / 任务 3」处理他 Fork 后的仓库（改 `apps/*.json`，跑 `python scripts/qz.py build` 和 `check --online`，提交推送）。改完让他在「轻装」设置里点一下 **保存并拉取** 就生效。
- **你只能聊天、操作不了他的电脑和仓库时**：让他在 GitHub 网页上点，一次只给一小步（按钮均给英文 + 中文意思）：
  - **删除不要的软件**：打开自己仓库 → 点 `apps` 文件夹 → 点开不要的那个文件 → 右上角垃圾桶图标（Delete）→ 页面下方绿色按钮 **Commit changes**（保存修改）→ 再点弹窗里的绿色按钮 **Commit changes**。
  - **修改软件版本/下载地址**：打开 `apps` → 点开对应文件 → 右上角铅笔图标（Edit）→ 只改要改的那一行 → 绿色按钮 **Commit changes** → 再点一次 **Commit changes**。
  - **新增一款软件**：在 `apps` 文件夹里点 **Add file**（添加文件）→ **Create new file**（新建文件）→ 文件名框输入 `<id>.json`（英文小写，如 `wechat.json`）→ 把下面这段模板内容粘贴进去并修改 → 绿色按钮 **Commit changes** → 再点一次 **Commit changes**。字段含义见下方「任务 1」表格，由你帮他填。

    ```json
    {
      "id": "wechat",
      "name": "微信",
      "vendor": "腾讯",
      "category": "沟通社交",
      "version": "1.0.0",
      "size": 50,
      "installer": "nsis",
      "silentArgs": ["/S"],
      "dirArgs": [],
      "detect": { "keyName": "Weixin", "displayName": "微信" },
      "url": "https://example.com/Setup.exe",
      "mirrors": [],
      "homepage": "https://example.com/",
      "status": "verified",
      "note": ""
    }
    ```

  - **改完等 1～2 分钟**：点仓库上方的 **Actions**，看到最新一条 `check` 变成绿色对勾再让他在「轻装」里点 **保存并拉取**；如果看到黄色圆点就再等一会儿。
- **不要让小白直接改根目录 `manifest.json`**，也不要让他手工算长链接；让他把官网或 GitHub 项目链接发给你，你来查下载地址和静默参数。

### 0.5 小白常见卡点速查（Agent 照着回答）

| 他说的话 | 你怎么处理 |
| --- | --- |
| “GitHub 是全英文看不懂” | 把页面按钮翻成中文告诉他：Sign up 注册 / Sign in 登录 / Fork 右上角分叉按钮（复制） / Create fork 创建副本 / Actions 自动任务 / Commit changes 保存 / Add file 添加文件 / Create new file 新建文件 / Releases 发布下载页。 |
| “GitHub 打不开 / 很慢” | 先让他刷新或换个浏览器；不行就用手机热点网络试试，或你直接用自己的网络环境替他完成仓库操作后再让他登录查看。 |
| “Fork 按钮找不到” | 打开的是 `https://github.com/dy377794249-png/qingzhuang` 吗？在页面上方偏右、Star 按钮旁边、放大镜搜索框同一排；手机网页版在顶部靠右。你也可以直接把直链发给他：`https://github.com/dy377794249-png/qingzhuang/fork`。 |
| “保存并拉取后还是原来的/没变化” | 检查输入框是不是他自己的 `<用户名>/qingzhuang`；等 10 秒再点一次「保存并拉取」；如果 Actions 里 check 是红叉，让你来看 `report.md` 或日志。 |
| “弹窗说 Windows 已保护你的电脑” | 点 **更多信息** → **仍要运行**，这是第一次运行网上新下载的程序时 Windows 的正常提醒。 |
| “安装软件时弹出一堆窗口/要管理员权限” | 这是 Windows 的权限确认，点 **是**；个别国产安装器不是真静默，会弹出自己的界面，按提示点下一步即可。 |
| “我想换个软件名/换个图标/让 EXE 默认就是我的仓库” | 告诉他这属于进阶，先不用管；如果确实要做，你按本文件「任务 5」的进阶做法替他改代码重新编译。 |
| “我能不能不注册 GitHub” | 可以先用原仓库的 `轻装.exe` 直接装软件（能正常用），但那不叫“自己的软件商店”；想有自己的仓库才需要 GitHub 免费账号。 |

---

## 仓库结构（单仓库）

```
qingzhuang/                         ← 仓库根目录
├─ apps/<id>.json                   ← 软件清单：每款软件一个文件（平时只改这里）
├─ manifest.json                    ← 【自动生成】清单汇总，客户端只读它，不要手改
├─ scripts/qz.py                    ← 维护工具：build / check / add / update / remove / new / list / show
├─ schema.md                        ← 清单规则全文
├─ schema/app.schema.json           ← 机器可读规则（编辑器可自动提示）
├─ templates/app.template.json      ← 新增软件模板
├─ SKILL.md                         ← 本文件：任意 AI Agent 接管手册
├─ report.md                        ← 最近一次链接检查报告
├─ .github/workflows/check.yml      ← 自动校验 + 自动重建清单 + 每日验链
├─ qingzhuang/                      ← 客户端 Rust 源码（Cargo 工程）
│  ├─ src/model.rs                  ← DEFAULT_MANIFEST_URL（默认清单地址）、DEFAULT_INSTALL_DIR、VERSION
│  ├─ src/net.rs / install.rs / detect.rs / comps.rs / ui.rs / main.rs
│  └─ assets/manifest.json          ← 编译进 EXE 的离线兜底清单（由自动流程与根 manifest.json 同步，不用手改）
├─ 截图/                            ← 界面截图
├─ 轻装.exe                          ← 发布版可执行文件（不入仓库，走 Release）
├─ 使用说明.md / README.md
```

## 环境（给有终端工具的 Agent 看的）

- 需要 Python 3.8+（Windows 一般是 `python`，macOS/Linux 可能是 `python3`；下文统一写 `python`）。
- 在仓库根目录执行命令；也可以在任何目录用 `python scripts/qz.py --root <仓库路径> ...`。
- 不需要安装任何第三方包（只用标准库）。
- 如果对方是小白，**不要把这些命令发给他**，由你执行。

## 常用命令速查

```bash
python scripts/qz.py list                         # 看当前清单
python scripts/qz.py show <id>                    # 看某款软件的 json
python scripts/qz.py build                        # 校验 + 生成 manifest.json（必须跑）
python scripts/qz.py build --check                # 只校验；清单过期返回非零
python scripts/qz.py check --online --report report.md   # 联网检查所有下载链接
python scripts/qz.py new <id> --name "软件名"      # 按模板建草稿（status=draft）
python scripts/qz.py add "软件名" --id <id> --category <分类> --installer <类型> \
    [--silent-arg /S] [--url https://...] [--version 1.0] [--vendor 厂商] \
    [--key-name 键名] [--display-name 显示名] [--size 50] [--homepage https://...] \
    [--mirror https://...] [--note 备注] [--status verified]
python scripts/qz.py update <id> [同样的可选字段，只改给了值的]   # 改链接/版本/参数/状态…
python scripts/qz.py remove <id>                  # 删除（下架）并重建清单
```

`add` / `update` 成功后会自动跑 `build`。`check --online` 有失败时返回退出码 1（适合定时任务告警）。

## 任务 1：新增一款软件

先向用户/资料确认这几项（缺的可以合理推断，但 url 和 installer 必须核实）：

| 要确定的事 | 怎么确定 |
| --- | --- |
| `id` | 小写英文/数字/短横线，如 `wechat`、`dsh-next`；别和已有 id 重复（`qz.py list` 查） |
| `category` | 只能 8 选 1：`沟通社交`、`AI 工具`、`系统工具`、`办公学习`、`游戏`、`网络工具`、`图像影音`、`开发工具` |
| `url` | 官方原版安装包直链（`https://` 开头）。去官网下载页 / GitHub Releases 找。**不要**用网盘页、第三方下载站。GitHub 项目优先 `https://github.com/<owner>/<repo>/releases/latest/download/<文件名>`（文件名固定时）；文件名带版本号就用具体版本直链 |
| `installer` | 见下表判断 |
| `silentArgs` | 见下表；不确定就查官方文档 / 安装包 `/？` / 网上常见参数，并注明来源 |
| `detect` | 装过该软件的话查注册表（下方 PowerShell）；查不到就先填 `displayName` 关键字 |
| `version` / `size` / `homepage` / `vendor` / `note` | 尽量填，展示用 |

**installer 判断表**

| 类型 | 怎么认 | silentArgs 常用值 |
| --- | --- | --- |
| `nsis` | 安装包属性/字符串里有 Nullsoft、`/S` 静默 | `["/S"]` |
| `inno` | 有 `unins000.exe`、Inno Setup 字样 | `["/VERYSILENT","/SUPPRESSMSGBOXES","/NORESTART","/SP-"]` |
| `msi` | 后缀 `.msi` | `["/qn","/norestart"]` |
| `chromium` | Chromium 内核浏览器（猫眼、ego lite） | 传统 Chromium 安装器用 `["--system-level","--do-not-launch-chrome"]`；若安装器是 Omaha 分支（如猫眼新版 CatsxpSoftware Update，传旧参数会报 `0x80040C01`），则留空 `[]`，不传参数即可静默安装 |
| `custom` | 厂商自己写的安装器（豆包 `--command=quiet_install`、WPS `-S`、酷呆 `-silent -auto_install`） | 按实际填 |
| `portable` | 单文件绿色 exe，不需要安装 | 不用填 |

**指定安装目录**：客户端对 `nsis` 自动加 `/D=<目录>`（放最后）、`inno` 自动加 `/DIR="<目录>"`、`msi` 自动加 `INSTALLDIR="<目录>"`、`portable` 直接放进目录；`chromium` 和 `custom` 默认不传目录参数——只有确认它支持时才写 `"dirArgs": ["参数1", "/D={dir}"]`（`{dir}` 是安装目录占位符）。

**查已安装信息（注册表）**

```powershell
Get-ItemProperty HKLM:\Software\Microsoft\Windows\CurrentVersion\Uninstall\*,
  HKLM:\Software\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall\*,
  HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\* |
  Where-Object { $_.DisplayName -like "*关键字*" } |
  Select-Object PSChildName, DisplayName, DisplayVersion, UninstallString
```

`PSChildName` → `--key-name`，`DisplayName` 挑稳定关键字 → `--display-name`。

**步骤**

1. `python scripts/qz.py add "名称" --id xxx --category 分类 --installer 类型 --silent-arg /S --url https://... --version ... --key-name ... --display-name ... --homepage ...`
   （或者先 `new` 再手改 `apps/xxx.json`。）
2. `python scripts/qz.py build` —— 确认校验通过。
3. `python scripts/qz.py check --online` —— 确认新地址正常（其他地址的偶发失败如与本次无关可说明）。
4. 如果用户要求提交/推送：`git add -A && git commit -m "add: xxx" && git push`。

## 任务 2：更新已有软件（换链接、升级版本、改参数）

```bash
python scripts/qz.py update <id> --url https://新地址 --version 新版本号
python scripts/qz.py build
python scripts/qz.py check --online
git add -A && git commit -m "update: <id>" && git push
```

只改给了值的字段，其余保持不动。改完务必 `build`（自动校验规则）并提交 `manifest.json`。

## 任务 3：下架 / 删除

- 临时下架：`python scripts/qz.py update <id> --status archived`（或 `broken`），`build` 后提交。客户端同步后不再显示。
- 彻底删除：`python scripts/qz.py remove <id>`，`build` 后提交。客户端同步后消失。

## 任务 4：定时检查 / 定期更新

**方式 A：GitHub Actions（推荐，零维护）**
`.github/workflows/check.yml` 已配置：
- 每次 push 改到 `apps/`、`scripts/` 等清单相关路径时：跑 `build`（校验 + 重建 manifest.json 并同步到 `qingzhuang/assets/manifest.json`），若有变化自动提交。
- 每天定时（UTC 22:00 = 北京时间 06:00）：跑同样的构建与 `check --online --timeout 15 --report report.md --no-fail`，报告写入运行摘要并作为附件上传。
- GitHub 托管 runner 在海外，个别国内 CDN（如 `dldir1.qq.com`）偶尔会超时，所以 CI 里加了 `--no-fail` 不让运行标红；看到报告里的失败项，以本机 `check --online` 复核为准（本机默认有失败会返回退出码 1，适合定时任务告警）。

**方式 B：Windows 任务计划**
用户想在自己电脑上定时检查时（PowerShell，管理员可选）：

```powershell
$repo = "D:\你的路径\qingzhuang"
schtasks /Create /F /SC DAILY /ST 09:00 /TN "轻装清单检查" /TR "cmd /c cd /d $repo && python scripts\qz.py check --online --report report.md"
```

**方式 C：任意 AI Agent + 定时任务**——把本文件（SKILL.md）交给它，按上面的命令执行即可。

## 任务 5：别人拿这一个仓库搭自己的软件商店

**能。整套东西（客户端源码 + 软件清单 + 维护工具 + 自动检查）已经合并成一个仓库，复制这一份就行。**
**如果对方是电脑小白，不要让他看这一节，直接照「任务 0」手把手带他做。**

**最省事的做法（只换清单，不用改代码、不用重新编译）：**

1. 在 GitHub 上打开 `https://github.com/dy377794249-png/qingzhuang`，点 **Fork**（复制到自己账号下），得到一个 `<你的账号>/qingzhuang` 仓库；如果不想用 Fork，也可以下载压缩包后新建一个仓库上传（但自动检查需要放在 GitHub 仓库里才有）。
2. 进入自己仓库的 **Actions** 页面，如果提示工作流未启用，点一下启用。
3. 在 `apps/` 里删掉/改写不要的软件，按本手册任务 1 的规则加入自己的软件（可以用 `qz.py`，也可以把本文件交给任意 AI 让它改）。
4. 本地改完运行 `python scripts/qz.py build` 提交推送；如果直接在 GitHub 网页改 `apps/*.json`，Actions 会自动重建 `manifest.json` 并提交。
5. 打开「轻装.exe」→ 左侧栏最下面「设置」→「清单仓库」填自己的仓库主页地址 `https://github.com/<你的账号>/<仓库名>` → 点「保存并拉取」。客户端会自动读取根目录的 `manifest.json`，软件中心整体变成自己的清单。
6. 把自己仓库地址告诉使用者，让他们在设置里也填这个地址即可。

**想让下载到的 EXE 默认就是自己的清单（可选的进阶做法）：**

1. 在 GitHub 上 Fork 后修改 `qingzhuang/src/model.rs` 里的：
   - `DEFAULT_MANIFEST_URL` → 改成自己的仓库地址 `https://github.com/<你的账号>/<仓库名>`（不换默认地址也能用，只是首次打开后要手动在设置里换一次仓库）。
   - 想改软件名/图标/版本号：改 `qingzhuang/assets/icon.ico`、界面文案（`ui.rs` / `main.rs`），版本号只改 `qingzhuang/Cargo.toml` 的 `version`（窗口显示和 EXE 文件属性都会自动跟着变）。
2. 重新编译（需要 Rust 环境）：

   ```bash
   cd qingzhuang
   cargo build --release
   # Windows 上产物：target/release/qingzhuang.exe
   ```

   也可以直接用 GitHub Releases 里官方发布的 `QingZhuang.exe`，不改代码，只换设置里的仓库地址。
3. 如果改了源码，可以自己建一个 GitHub Release 把新 EXE 发出去。
4. 别人长期的仓库如果两个月没人动，GitHub 会自动暂停每日定时检查，去 Actions 页面点一下启用即可。

> 说明：这个仓库采用 MIT 许可证，软件清单规则（`schema.md`）和 `qz.py` 校验是通用的，别的 AI Agent 拿到本文件后按上面步骤操作即可；对外再分发时保留原 MIT 许可证与版权声明即可。

## 客户端源码（一般维护清单不用动）

- 源码在 `qingzhuang/`，Rust + eframe/egui，模块：`main.rs`（入口 / `--worker` / `--selftest` / `--screenshot`）、`model.rs`（配置与默认地址）、`net.rs`（HTTPS + 清单多路拉取）、`install.rs`（下载、提权静默安装、绿色软件落地、卸载）、`detect.rs`（注册表识别已安装）、`comps.rs`（微软组件恢复）、`ui.rs`（界面）。
- 改完源码构建：`cd qingzhuang && cargo build --release`（Windows 本机或 Linux 交叉编译见仓库 README）。
- 一般新增/更新软件只需要改 `apps/*.json`，**不需要重新编译 EXE**，客户端下次启动会自动同步。

## 常见错误

| 报错 | 原因 / 解决 |
| --- | --- |
| `id 必须和文件名一致` | 改文件名或改 `id`，保持一致 |
| `category 必须是以下之一` | 只能用 8 个固定分类，检查拼写（`AI 工具` 中间有空格） |
| `有规则外的字段` | 字段名拼错了或写了不允许的字段，对照 `schema.md` |
| `dirArgs ... 至少有一项包含 {dir}` | 自定义目录模板里要写 `{dir}`；不需要就整个删掉 |
| `manifest.json 和 apps/*.json 不一致` | 忘了 `build`，运行 `python scripts/qz.py build` |
| `check --online` 某个 FAIL | 地址失效：换官方新直链，或改用 GitHub `latest/download` 永久直链，再 `update` |

## 硬性约束

- 不手改根目录 `manifest.json`，也不手改 `qingzhuang/assets/manifest.json`（它是自动同步的兜底副本）。
- 不改已有 `id`（客户端靠 id 识别已安装软件和便携版路径）。
- 不把 `status` 非 `verified` 的条目当成正式上架；草稿用 `draft`。
- 下载地址只用官方原版直链；发现第三方打包/捆绑站要换成官方源。
- 改动提交前至少跑过：`python scripts/qz.py build`；动过 `url`/`mirrors` 再跑 `python scripts/qz.py check --online`。