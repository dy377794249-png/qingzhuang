#!/usr/bin/env python3
# -*- coding: utf-8 -*-
"""
轻装 · 软件清单维护工具（qz.py）

仓库结构：apps/<id>.json 每个软件一个文件 → build 自动汇总成 manifest.json（轻装客户端只读它）。
只依赖 Python 3.8+ 标准库，Windows / macOS / Linux 都能跑。

常用命令：
  python scripts/qz.py build            校验 apps/*.json 并重新生成 manifest.json
  python scripts/qz.py build --check    只校验、不写入（manifest.json 过期会报错）
  python scripts/qz.py check --online   联网检查每个下载地址是否可用，可加 --report report.md
  python scripts/qz.py add "软件名" --id xx --url https://... --category 系统工具 --installer nsis --silent-arg /S
  python scripts/qz.py update xx --url https://... --version 1.2.3
  python scripts/qz.py remove xx        下架/删除一款软件（同时重建 manifest.json）
  python scripts/qz.py new xx           按模板生成 apps/xx.json 草稿
  python scripts/qz.py list             列出当前清单
"""
import argparse
import concurrent.futures
import datetime
import json
import os
import re
import sys
import time
import urllib.error
import urllib.request

# ---- 控制台编码：Windows 的 GBK 终端也不至于因为中文/符号报错 -------------------
for _s in (sys.stdout, sys.stderr):
    try:
        _s.reconfigure(encoding="utf-8", errors="replace")
    except Exception:
        pass

# ---- 规则常量（与 schema/app.schema.json、schema.md 保持一致）--------------------
CATEGORIES = ["沟通社交", "AI 工具", "系统工具", "办公学习", "游戏", "网络工具", "图像影音", "开发工具"]
INSTALLERS = ["nsis", "inno", "msi", "chromium", "custom", "portable"]
STATUSES = ["verified", "draft", "broken", "archived"]
ID_RE = re.compile(r"^[a-z0-9][a-z0-9-]{1,39}$")
NAME_MAX = 40
UA = "QingZhuang-Manifest-Checker/2.0 (+https://github.com/dy377794249-png/qingzhuang)"

FILE_KEYS = ["id", "name", "vendor", "category", "version", "size", "installer",
             "silentArgs", "dirArgs", "detect", "url", "sha256", "fileName", "mirrors", "homepage", "status", "note"]
ITEM_KEYS = FILE_KEYS


def repo_root(cli_root=None):
    if cli_root:
        return os.path.abspath(cli_root)
    return os.path.dirname(os.path.dirname(os.path.abspath(__file__)))


class Repo:
    def __init__(self, root):
        self.root = root
        self.apps = os.path.join(root, "apps")
        self.manifest = os.path.join(root, "manifest.json")
        self.embedded_manifest = os.path.join(root, "qingzhuang", "assets", "manifest.json")
        self.template = os.path.join(root, "templates", "app.template.json")


# ---- 校验 --------------------------------------------------------------------------
def validate_app(data, expect_id=None):
    errs = []
    if not isinstance(data, dict):
        return ["顶层必须是一个 JSON 对象"]

    unknown = [k for k in data if k not in FILE_KEYS]
    if unknown:
        errs.append("有规则外的字段: " + ", ".join(unknown))

    def need_str(key, required=True):
        v = data.get(key)
        if v is None:
            if required:
                errs.append(f"缺少必填字段 {key}")
            return ""
        if not isinstance(v, str):
            errs.append(f"{key} 必须是字符串")
            return ""
        if required and not v.strip():
            errs.append(f"{key} 不能为空")
        return v

    aid = need_str("id")
    if aid and not ID_RE.match(aid):
        errs.append("id 只能用小写字母、数字和短横线，2~40 位，且以字母或数字开头")
    if expect_id is not None and aid and aid != expect_id:
        errs.append(f"id（{aid}）必须和文件名（{expect_id}.json）一致")
    name = need_str("name")
    if len(name) > NAME_MAX:
        errs.append(f"name 不能超过 {NAME_MAX} 个字")
    need_str("vendor", required=False)

    cat = need_str("category")
    if cat and cat not in CATEGORIES:
        errs.append(f"category 必须是以下之一: {' / '.join(CATEGORIES)}")
    need_str("version", required=False)

    size = data.get("size")
    if size is not None and (isinstance(size, bool) or not isinstance(size, (int, float)) or size <= 0 or size > 100000):
        errs.append("size 必须是大于 0 的数字（单位 MB），可以留空")

    inst = need_str("installer")
    if inst and inst not in INSTALLERS:
        errs.append(f"installer 必须是以下之一: {' / '.join(INSTALLERS)}")

    for key in ("silentArgs", "dirArgs"):
        v = data.get(key)
        if v is not None:
            if not isinstance(v, list) or any(not isinstance(x, str) for x in v):
                errs.append(f"{key} 必须是字符串数组")
    if inst == "portable" and data.get("dirArgs"):
        errs.append("portable（绿色版）不需要 dirArgs，直接放进目标目录")
    if data.get("dirArgs") and not any("{dir}" in x for x in data.get("dirArgs")):
        errs.append("dirArgs 是自定义目录参数模板，至少要有一项包含 {dir} 占位符")

    det = data.get("detect")
    if det is not None:
        if not isinstance(det, dict):
            errs.append("detect 必须是对象 {keyName, displayName}")
        else:
            for k in det:
                if k not in ("keyName", "displayName"):
                    errs.append(f"detect 里有规则外的字段 {k}")
            for k in ("keyName", "displayName"):
                if k in det and not isinstance(det[k], str):
                    errs.append(f"detect.{k} 必须是字符串")

    url = need_str("url")
    if url and not re.match(r"^https?://", url):
        errs.append("url 必须以 http:// 或 https:// 开头")
    sha = need_str("sha256", required=False).strip()
    if sha and not re.fullmatch(r"[0-9a-fA-F]{64}", sha):
        errs.append("sha256 必须是 64 位十六进制（可留空；可用: python scripts/qz.py hash <url> 获取）")
    fname = need_str("fileName", required=False).strip()
    if fname:
        if any(ch in fname for ch in '\\/:*?"<>|'):
            errs.append('fileName 只能写文件名本身，不能带路径或 \\ / : * ? " < > | 字符')
        elif not fname.lower().endswith((".exe", ".msi", ".zip", ".msix", ".appx")):
            errs.append("fileName 需要带常见安装包扩展名（.exe / .msi / .zip / .msix / .appx）")
    mirrors = data.get("mirrors")
    if mirrors is not None:
        if not isinstance(mirrors, list) or any(not isinstance(x, str) for x in mirrors):
            errs.append("mirrors 必须是字符串数组")
        else:
            for m in mirrors:
                if not re.match(r"^https?://", m):
                    errs.append(f"mirrors 里的地址不是合法网址: {m}")

    need_str("homepage", required=False)
    status = need_str("status")
    if status and status not in STATUSES:
        errs.append(f"status 必须是以下之一: {' / '.join(STATUSES)}")
    need_str("note", required=False)
    return errs


def canonical_item(data):
    """补全默认值，按固定字段顺序输出（写进 manifest.json 的形态）"""
    det = data.get("detect") if isinstance(data.get("detect"), dict) else {}
    return {
        "id": data["id"],
        "name": data["name"],
        "vendor": data.get("vendor") or "",
        "category": data["category"],
        "version": data.get("version") or "",
        "size": data.get("size"),
        "installer": data["installer"],
        "silentArgs": list(data.get("silentArgs") or []),
        "dirArgs": list(data.get("dirArgs") or []),
        "detect": {"keyName": det.get("keyName") or "", "displayName": det.get("displayName") or ""},
        "url": data["url"],
        "sha256": (data.get("sha256") or "").strip().lower(),
        "fileName": (data.get("fileName") or "").strip(),
        "mirrors": list(data.get("mirrors") or []),
        "homepage": data.get("homepage") or "",
        "status": data["status"],
        "note": data.get("note") or "",
    }


def load_apps(repo):
    apps, errors = [], []
    if not os.path.isdir(repo.apps):
        return [], [f"找不到 apps 目录: {repo.apps}"]
    for fn in sorted(os.listdir(repo.apps)):
        if fn.startswith(".") or fn.lower() == "readme.md":
            continue
        path = os.path.join(repo.apps, fn)
        if not fn.endswith(".json"):
            errors.append(f"apps/{fn}: 这里只允许放 <id>.json 文件")
            continue
        try:
            with open(path, "r", encoding="utf-8") as f:
                data = json.load(f)
        except Exception as e:  # noqa: BLE001
            errors.append(f"apps/{fn}: JSON 语法错误: {e}")
            continue
        errs = validate_app(data, fn[:-5])
        errors += [f"apps/{fn}: {e}" for e in errs]
        if not errs:
            apps.append(canonical_item(data))
    return apps, errors


def sort_apps(items):
    order = {c: i for i, c in enumerate(CATEGORIES)}
    return sorted(items, key=lambda i: (order.get(i["category"], 99), i["name"].lower(), i["id"]))


def make_manifest(apps, updated):
    items = sort_apps(apps)
    return {
        "schema": 2,
        "updated": updated,
        "count": len(items),
        "verified": sum(1 for i in items if i["status"] == "verified"),
        "note": "由 scripts/qz.py build 根据 apps/*.json 自动生成，请勿手改",
        "items": items,
    }


def today():
    return datetime.date.today().isoformat()


def dump_json(obj, path):
    with open(path, "w", encoding="utf-8", newline="\n") as f:
        json.dump(obj, f, ensure_ascii=False, indent=2)
        f.write("\n")


# ---- 命令：build ---------------------------------------------------------------
def cmd_build(repo, args):
    apps, errors = load_apps(repo)
    if errors:
        print(f"✗ 规则校验没通过（{len(errors)} 处）:")
        for e in errors:
            print("  - " + e)
        return 1
    updated = today()
    old = None
    if os.path.exists(repo.manifest):
        try:
            with open(repo.manifest, "r", encoding="utf-8") as f:
                old = json.load(f)
        except Exception:  # noqa: BLE001
            old = None
    new = make_manifest(apps, updated)
    if old and old.get("items") == new["items"] and old.get("schema") == 2:
        # 内容没变就保留原来的更新日期，避免无意义的 diff
        new["updated"] = old.get("updated") or updated
        same = True
    else:
        same = False

    if args.check:
        if old is None:
            print("✗ manifest.json 不存在或读不了，请运行: python scripts/qz.py build")
            return 1
        if not same:
            old_items = {i.get("id"): i for i in (old.get("items") or [])}
            new_items = {i["id"]: i for i in new["items"]}
            added = sorted(set(new_items) - set(old_items))
            removed = sorted(set(old_items) - set(new_items))
            changed = sorted(k for k in set(new_items) & set(old_items) if new_items[k] != old_items[k])
            print("✗ manifest.json 和 apps/*.json 不一致，请运行: python scripts/qz.py build")
            if added:
                print("  新增: " + ", ".join(added))
            if removed:
                print("  移除: " + ", ".join(removed))
            if changed:
                print("  有变化: " + ", ".join(changed))
            return 1
        if os.path.exists(repo.embedded_manifest):
            try:
                with open(repo.embedded_manifest, "r", encoding="utf-8") as f:
                    emb = json.load(f)
            except Exception:  # noqa: BLE001
                emb = None
            if emb != new:
                print("✗ qingzhuang/assets/manifest.json（客户端内置兜底清单）和 manifest.json 不一致，请运行: python scripts/qz.py build")
                return 1
        print(f"✓ 规则校验通过，manifest.json 是最新的（共 {new['count']} 条，{new['verified']} 条已上架）")
        return 0

    dump_json(new, repo.manifest)
    print(f"✓ 已生成 manifest.json：共 {new['count']} 条，{new['verified']} 条已上架（verified），更新日期 {new['updated']}")
    if same:
        print("  （内容和之前一致）")
    if os.path.exists(repo.embedded_manifest):
        try:
            with open(repo.embedded_manifest, "r", encoding="utf-8") as f:
                emb = json.load(f)
        except Exception:  # noqa: BLE001
            emb = None
        if emb != new:
            dump_json(new, repo.embedded_manifest)
            print("  已同步 qingzhuang/assets/manifest.json（客户端内置兜底清单）")
    return 0


# ---- 命令：check（规则 + 联网链接检查）--------------------------------------------
def probe_url(url, timeout=20, referer=""):
    """返回 (是否可用, 说明)。先 HEAD，被拒就 GET 只取 1 字节；重定向自动跟随。"""
    last = "未知错误"
    for attempt in range(2):
        for method in ("HEAD", "GET"):
            headers = {"User-Agent": UA, "Accept": "*/*"}
            if referer:
                headers["Referer"] = referer  # 部分 CDN（如 OPPO 互联）校验来源页
            req = urllib.request.Request(url, method=method, headers=headers)
            if method == "GET":
                req.add_header("Range", "bytes=0-0")
            try:
                with urllib.request.urlopen(req, timeout=timeout) as r:
                    if 200 <= r.status < 400:
                        final = r.geturl()
                        note = "" if final == url else f"跳转到 {final}"
                        return True, note
                    last = f"HTTP {r.status}"
            except urllib.error.HTTPError as e:
                code = e.code
                if method == "HEAD" and code in (400, 403, 405, 501):
                    last = f"HTTP {code}"
                    continue
                if method == "GET" and code == 416:
                    return True, ""
                last = f"HTTP {code}"
            except Exception as e:  # noqa: BLE001
                last = f"{e.__class__.__name__}: {e}"
        if attempt == 0:
            time.sleep(1.0)
    return False, last


def check_one(item, timeout):
    """返回 (结论, 命中的地址, 说明)。结论: ok / mirror / fail / skip"""
    if item["status"] != "verified":
        return "skip", "", f"status={item['status']}，未上架不检查"
    ref = item.get("homepage") or ""
    ok, note = probe_url(item["url"], timeout, ref)
    if ok:
        return "ok", item["url"], note
    first_err = note
    for m in item["mirrors"]:
        ok2, note2 = probe_url(m, timeout, ref)
        if ok2:
            return "mirror", m, f"主地址失败（{first_err}），备用地址可用"
    return "fail", item["url"], first_err


def cmd_check(repo, args):
    apps, errors = load_apps(repo)
    if errors:
        print(f"✗ 规则校验没通过（{len(errors)} 处）:")
        for e in errors:
            print("  - " + e)
        return 1
    apps = sort_apps(apps)
    print(f"✓ 规则校验通过：{len(apps)} 条")
    if not args.online:
        print("  （加 --online 才会联网检查下载地址）")
        return 0

    started = time.time()
    results = {}
    with concurrent.futures.ThreadPoolExecutor(max_workers=min(8, max(1, len(apps)))) as ex:
        futs = {ex.submit(check_one, it, args.timeout): it for it in apps}
        for fut in concurrent.futures.as_completed(futs):
            it = futs[fut]
            try:
                results[it["id"]] = fut.result()
            except Exception as e:  # noqa: BLE001
                results[it["id"]] = ("fail", it["url"], str(e))

    n_ok = n_mirror = n_fail = n_skip = 0
    rows = []
    for it in apps:
        verdict, hit, note = results[it["id"]]
        if verdict == "ok":
            n_ok += 1
            mark = "正常"
            print(f"  [OK]   {it['name']}（{it['id']}）")
        elif verdict == "mirror":
            n_mirror += 1
            mark = "备用可用 ⚠"
            print(f"  [WARN] {it['name']}（{it['id']}）: {note}")
        elif verdict == "skip":
            n_skip += 1
            mark = "跳过"
        else:
            n_fail += 1
            mark = "失败 ✗"
            print(f"  [FAIL] {it['name']}（{it['id']}）: {note}\n         {hit}")
        rows.append((it, verdict, hit, note, mark))

    elapsed = time.time() - started
    print(f"\n结果：正常 {n_ok} · 备用可用 {n_mirror} · 失败 {n_fail} · 跳过 {n_skip}（用时 {elapsed:.1f}s）")

    if args.report:
        path = args.report if os.path.isabs(args.report) else os.path.join(repo.root, args.report)
        now = datetime.datetime.now().strftime("%Y-%m-%d %H:%M:%S")
        lines = [
            "# 轻装软件清单 · 链接检查报告",
            "",
            f"- 检查时间：{now}",
            f"- 检查结果：正常 {n_ok} · 备用可用 {n_mirror} · 失败 {n_fail} · 跳过 {n_skip}",
            "",
            "| 软件 | id | 版本 | 结论 | 说明 |",
            "| --- | --- | --- | --- | --- |",
        ]
        for it, _v, _hit, note, mark in rows:
            lines.append(f"| {it['name']} | `{it['id']}` | {it['version'] or '-'} | {mark} | {note.replace('|', '/')[:120]} |")
        lines.append("")
        with open(path, "w", encoding="utf-8", newline="\n") as f:
            f.write("\n".join(lines))
        print(f"报告已写入 {path}")

    if args.json:
        out = [{"id": it["id"], "name": it["name"], "verdict": v, "hit": h, "note": n} for it, v, h, n, _ in rows]
        print(json.dumps(out, ensure_ascii=False, indent=2))

    if n_fail and not args.no_fail:
        return 1
    return 0


# ---- 命令：add / update / remove / new / list --------------------------------------
def set_from_args(data, args, creating=False):
    """把命令行里给了值的选项写进条目的 dict"""
    simple = [("vendor", "vendor"), ("category", "category"), ("version", "version"), ("installer", "installer"),
              ("url", "url"), ("sha256", "sha256"), ("file_name", "fileName"), ("homepage", "homepage"),
              ("status", "status"), ("note", "note")]
    for attr, key in simple:
        v = getattr(args, attr, None)
        if v is not None:
            data[key] = v
    if getattr(args, "size", None) is not None:
        data["size"] = args.size
    if getattr(args, "silent_args", None) is not None:
        data["silentArgs"] = list(args.silent_args)
    if getattr(args, "dir_args", None) is not None:
        data["dirArgs"] = list(args.dir_args)
    if getattr(args, "mirrors", None) is not None:
        data["mirrors"] = [x for x in args.mirrors if x]
    if getattr(args, "key_name", None) is not None:
        data.setdefault("detect", {})["keyName"] = args.key_name
    if getattr(args, "display_name", None) is not None:
        data.setdefault("detect", {})["displayName"] = args.display_name
    if creating:
        data.setdefault("detect", {"keyName": "", "displayName": data.get("name", "")})
    return data


def file_form(item):
    """写出 apps/<id>.json 时的干净形态：空的可选字段不写，方便人读和手改"""
    out = {
        "id": item["id"],
        "name": item["name"],
        "vendor": item.get("vendor") or "",
        "category": item["category"],
        "version": item.get("version") or "",
    }
    if item.get("size") is not None:
        out["size"] = item["size"]
    out["installer"] = item["installer"]
    if item.get("silentArgs"):
        out["silentArgs"] = list(item["silentArgs"])
    if item.get("dirArgs"):
        out["dirArgs"] = list(item["dirArgs"])
    out["detect"] = {
        "keyName": (item.get("detect") or {}).get("keyName") or "",
        "displayName": (item.get("detect") or {}).get("displayName") or item["name"],
    }
    out["url"] = item["url"]
    if item.get("sha256"):
        out["sha256"] = item["sha256"]
    if item.get("fileName"):
        out["fileName"] = item["fileName"].strip()
    if item.get("mirrors"):
        out["mirrors"] = list(item["mirrors"])
    out["homepage"] = item.get("homepage") or ""
    out["status"] = item["status"]
    if item.get("note"):
        out["note"] = item["note"]
    return out


def add_common_args(p):
    p.add_argument("--vendor", help="厂商，比如 腾讯")
    p.add_argument("--category", help="分类：" + " / ".join(CATEGORIES))
    p.add_argument("--version", help="版本号（展示用，如 1.2.3 或 最新版）")
    p.add_argument("--size", type=float, help="安装包大小，单位 MB")
    p.add_argument("--installer", help="安装器类型：" + " / ".join(INSTALLERS))
    p.add_argument("--silent-arg", dest="silent_args", action="append", help="静默安装参数，可重复写多次，如 --silent-arg /S")
    p.add_argument("--dir-arg", dest="dir_args", action="append", help="自定义目录参数模板（{dir} 代表安装目录），可重复；不写会按 installer 类型自动生成")
    p.add_argument("--key-name", help="注册表卸载项键名（判断是否已安装）")
    p.add_argument("--display-name", help="注册表显示名关键字")
    p.add_argument("--mirror", dest="mirrors", action="append", help="备用下载地址，可重复写多次")
    p.add_argument("--url", help="官方下载直链（https:// 开头）")
    p.add_argument("--file-name", help="下载保存时使用的文件名（有些安装器会校验自身文件名，如 GuoHeView_v3.6.0.141-安装包.exe）")
    p.add_argument("--sha256", help="可选的安装包 SHA-256（64 位十六进制，可用 qz.py hash <url> 获取）")
    p.add_argument("--homepage", help="软件主页 / 下载页")
    p.add_argument("--status", help="状态：" + " / ".join(STATUSES) + "（默认 verified）")
    p.add_argument("--note", help="备注")


def cmd_add(repo, args):
    if not ID_RE.match(args.id):
        print("✗ id 只能用小写字母、数字和短横线，2~40 位，且以字母或数字开头")
        return 1
    path = os.path.join(repo.apps, args.id + ".json")
    if os.path.exists(path) and not args.force:
        print(f"✗ apps/{args.id}.json 已存在；要修改请用 update，或加 --force 覆盖")
        return 1
    data = {
        "id": args.id,
        "name": args.name,
        "vendor": "",
        "category": "系统工具",
        "version": "",
        "installer": "custom",
        "silentArgs": [],
        "dirArgs": [],
        "detect": {"keyName": "", "displayName": args.name},
        "url": "",
        "sha256": "",
        "fileName": "",
        "mirrors": [],
        "homepage": "",
        "status": "verified",
        "note": "",
    }
    set_from_args(data, args, creating=True)
    errs = validate_app(data, args.id)
    if errs:
        print("✗ 条目不符合规则:")
        for e in errs:
            print("  - " + e)
        return 1
    os.makedirs(repo.apps, exist_ok=True)
    dump_json(file_form(canonical_item(data)), path)
    print(f"✓ 已写入 apps/{args.id}.json")
    return cmd_build(repo, argparse.Namespace(check=False))


def cmd_update(repo, args):
    path = os.path.join(repo.apps, args.id + ".json")
    if not os.path.exists(path):
        print(f"✗ 找不到 apps/{args.id}.json；新增请用 add / new")
        return 1
    with open(path, "r", encoding="utf-8") as f:
        data = json.load(f)
    set_from_args(data, args, creating=False)
    if args.name is not None:
        data["name"] = args.name
    errs = validate_app(data, args.id)
    if errs:
        print("✗ 修改后不符合规则（文件没动）:")
        for e in errs:
            print("  - " + e)
        return 1
    dump_json(file_form(canonical_item(data)), path)
    print(f"✓ 已更新 apps/{args.id}.json")
    return cmd_build(repo, argparse.Namespace(check=False))


def cmd_remove(repo, args):
    path = os.path.join(repo.apps, args.id + ".json")
    if not os.path.exists(path):
        print(f"✗ 找不到 apps/{args.id}.json")
        return 1
    os.remove(path)
    print(f"✓ 已删除 apps/{args.id}.json")
    return cmd_build(repo, argparse.Namespace(check=False))


def cmd_new(repo, args):
    if not ID_RE.match(args.id):
        print("✗ id 只能用小写字母、数字和短横线，2~40 位，且以字母或数字开头")
        return 1
    path = os.path.join(repo.apps, args.id + ".json")
    if os.path.exists(path) and not args.force:
        print(f"✗ apps/{args.id}.json 已存在")
        return 1
    data = {}
    if os.path.exists(repo.template):
        with open(repo.template, "r", encoding="utf-8") as f:
            data = json.load(f)
    data.update({"id": args.id, "name": args.name or args.id, "status": "draft"})
    det = data.get("detect") if isinstance(data.get("detect"), dict) else {}
    det["displayName"] = det.get("displayName") or (args.name or args.id)
    data["detect"] = {"keyName": det.get("keyName") or "", "displayName": det.get("displayName")}
    os.makedirs(repo.apps, exist_ok=True)
    dump_json(file_form(canonical_item(data)), path)
    print(f"✓ 已生成草稿 apps/{args.id}.json（status=draft，不会出现在客户端）")
    print("  改完字段后运行: python scripts/qz.py build")
    return 0


def cmd_list(repo, args):
    apps, errors = load_apps(repo)
    if errors:
        for e in errors:
            print("  ! " + e)
    apps = sort_apps(apps)
    if args.json:
        print(json.dumps(apps, ensure_ascii=False, indent=2))
        return 1 if errors else 0
    if not apps:
        print("清单是空的")
        return 1 if errors else 0
    print(f"共 {len(apps)} 条：")
    for it in apps:
        mark = "●" if it["status"] == "verified" else "○"
        print(f"  {mark} {it['id']:<18} {it['name']:<16} {it['category']:<6} {it['version']:<12} {it['status']}")
    print("  ● = 已上架（verified）  ○ = 未上架")
    return 1 if errors else 0


def cmd_show(repo, args):
    path = os.path.join(repo.apps, args.id + ".json")
    if not os.path.exists(path):
        print(f"✗ 找不到 apps/{args.id}.json")
        return 1
    with open(path, "r", encoding="utf-8") as f:
        print(f.read().rstrip())
    return 0


def cmd_hash(repo, args):
    """下载一个地址并输出 SHA-256，方便填到 apps/<id>.json 的 sha256 字段。"""
    import hashlib

    req = urllib.request.Request(args.url, headers={"User-Agent": UA, "Accept": "*/*"})
    h = hashlib.sha256()
    got = 0
    try:
        with urllib.request.urlopen(req, timeout=args.timeout) as r:
            total = r.headers.get("Content-Length")
            total_n = int(total) if total and total.isdigit() else 0
            while True:
                chunk = r.read(1024 * 1024)
                if not chunk:
                    break
                h.update(chunk)
                got += len(chunk)
                if total_n and total_n > 0:
                    print(f"\r  下载中 {got * 100 // total_n}%", end="", file=sys.stderr, flush=True)
    except Exception as e:  # noqa: BLE001
        print(f"✗ 下载失败: {e}")
        return 1
    if total_n and got < total_n:
        print(f"\n✗ 下载不完整（{got}/{total_n} 字节）")
        return 1
    print(f"\r  SHA-256 ({got} 字节): {h.hexdigest()}")
    return 0


# ---- 入口 -------------------------------------------------------------------------
def main():
    parser = argparse.ArgumentParser(prog="qz.py", description="轻装软件清单维护工具：apps/*.json → manifest.json")
    parser.add_argument("--root", help="仓库根目录（默认是 scripts 的上一级目录）")
    sub = parser.add_subparsers(dest="cmd", required=True)

    p = sub.add_parser("build", help="校验 apps/*.json 并生成 manifest.json")
    p.add_argument("--check", action="store_true", help="只校验，不写入；manifest.json 过期会返回非零")
    p.set_defaults(func=cmd_build)

    p = sub.add_parser("check", help="规则校验；加 --online 联网检查下载地址")
    p.add_argument("--online", action="store_true", help="联网检查每个已上架软件的下载地址")
    p.add_argument("--timeout", type=int, default=20, help="单个地址超时秒数（默认 20）")
    p.add_argument("--report", nargs="?", const="report.md", help="把结果写成 Markdown 报告（默认 report.md，可指定路径）")
    p.add_argument("--json", action="store_true", help="同时输出 JSON 结果")
    p.add_argument("--no-fail", action="store_true", help="有失败也不返回非零（默认有失败返回 1，方便定时任务告警）")
    p.set_defaults(func=cmd_check)

    p = sub.add_parser("add", help="新增一款软件（apps/<id>.json）并重建清单")
    p.add_argument("name", help="软件名称，如 微信")
    p.add_argument("--id", required=True, help="唯一 id（小写字母/数字/短横线）")
    p.add_argument("--force", action="store_true", help="已存在时覆盖")
    add_common_args(p)
    p.set_defaults(func=cmd_add)

    p = sub.add_parser("update", help="修改已有软件（只改给了值的字段）并重建清单")
    p.add_argument("id", help="软件 id")
    p.add_argument("--name", help="软件名称")
    add_common_args(p)
    p.set_defaults(func=cmd_update)

    p = sub.add_parser("remove", help="删除一款软件（下架）并重建清单")
    p.add_argument("id", help="软件 id")
    p.set_defaults(func=cmd_remove)

    p = sub.add_parser("new", help="按模板生成一份草稿 apps/<id>.json（status=draft）")
    p.add_argument("id", help="软件 id")
    p.add_argument("--name", help="软件名称")
    p.add_argument("--force", action="store_true", help="已存在时覆盖")
    p.set_defaults(func=cmd_new)

    p = sub.add_parser("list", help="列出清单里的软件")
    p.add_argument("--json", action="store_true", help="输出 JSON")
    p.set_defaults(func=cmd_list)

    p = sub.add_parser("show", help="查看某款软件的 json")
    p.add_argument("id")
    p.set_defaults(func=cmd_show)

    p = sub.add_parser("hash", help="下载一个地址并输出安装包 SHA-256")
    p.add_argument("url", help="安装包下载直链")
    p.add_argument("--timeout", type=int, default=120, help="超时秒数（默认 120）")
    p.set_defaults(func=cmd_hash)

    args = parser.parse_args()
    repo = Repo(repo_root(args.root))
    try:
        return args.func(repo, args)
    except KeyboardInterrupt:
        print("\n已取消")
        return 130


if __name__ == "__main__":
    sys.exit(main())