"""Interactive tools shared by the local WebView and monitoring engine."""

from concurrent.futures import ThreadPoolExecutor
from datetime import datetime
import csv
import subprocess
import shutil
import win32api
import ctypes
import os
from pathlib import Path
import time
from tkinter import filedialog, messagebox, simpledialog

import psutil
from cleaner import recycle
from discovery import TOOLS
from evidence import traces
from metrics import ROOT
from vault import (
    Vault,
    digest,
    duplicates,
    fingerprint,
    read_checked,
    target,
    inventory,
)

PAGES = {
    "用量趋势": (
        "周期",
        "工具",
        "运行 min",
        "读 I/O MB",
        "写 I/O MB",
        "TCP 上传 MB",
        "TCP 下载 MB",
    ),
    "软件版本": ("工具", "PID", "版本", "关联服务", "程序路径"),
    "进程树": ("工具", "进程", "PID", "父 PID", "状态", "程序路径"),
    "连接流量": (
        "工具",
        "连接",
        "启用计数",
        "连续样本",
        "上传 MB/s",
        "下载 MB/s",
        "累计上传 B",
        "累计下载 B",
    ),
    "文件溯源": ("时间", "工具", "PID", "操作", "字节", "路径", "证据"),
    "风险分析": ("时间", "工具", "PID", "事件", "目标", "依据"),
    "项目恢复": ("恢复点", "时间", "来源", "文件", "跳过", "占用 MB", "项目目录"),
    "文件差异": ("状态", "项目相对路径", "原 SHA256", "当前 SHA256"),
    "重复文件": ("组", "大小 MB", "路径", "SHA256"),
    "用量报告": (
        "工具",
        "运行 min",
        "平均 CPU %",
        "峰值 RAM MB",
        "读 I/O MB",
        "写 I/O MB",
        "TCP 上行 MB",
        "TCP 下行 MB",
    ),
}
ACTIONS = {
    "用量趋势": ["按日", "按周", "按月", "导出列表"],
    "软件版本": ["检查可用更新", "导出列表"],
    "进程树": ["选择程序启动", "打开程序目录", "暂停 15 秒", "恢复进程", "请求关闭"],
    "连接流量": ["启用 TCP 统计"],
    "文件溯源": ["选择项目并保护", "停止监听", "导入事件 CSV", "导出列表"],
    "风险分析": ["每日写入预算", "导出列表"],
    "项目恢复": [
        "选择项目并保护",
        "新增恢复点",
        "比较恢复点",
        "备份额度",
        "回收旧点",
        "清理过期点",
    ],
    "文件差异": ["预览差异", "恢复选中文件", "恢复全部可恢复项"],
    "重复文件": ["扫描项目副本", "回收选中副本"],
    "用量报告": ["导出列表", "导入用量账单"],
}


def proc_target(pid, born):
    proc = psutil.Process(pid)
    if proc.create_time() != born or not proc.is_running():
        raise ValueError("原进程已退出，请刷新")
    return proc


def invoice(path):
    from decimal import Decimal

    totals = {}
    with open(path, encoding="utf-8-sig", newline="") as f:
        reader = csv.DictReader(f)
        if not {"date", "tool", "tokens", "cost", "currency"}.issubset(
            reader.fieldnames or []
        ):
            raise ValueError("需要 date,tool,tokens,cost,currency 五列")
        for row in reader:
            day = datetime.strptime(row["date"], "%Y-%m-%d")
            key = (day.date().isoformat(), row["tool"], row["currency"])
            tokens = int(row["tokens"])
            cost = Decimal(row["cost"])
            if not cost.is_finite() or tokens < 0:
                raise ValueError("无效费用或 token 数")
            count, amount = totals.get(key, (0, Decimal(0)))
            totals[key] = (count + tokens, amount + cost)
    return [
        [*key, count, str(amount)] for key, (count, amount) in sorted(totals.items())
    ]


class Operations:
    def __init__(self, shell):
        self.shell = shell
        self.g = shell.g
        self.ev = self.g.evidence
        self.vault = Vault(ROOT / "restore-points")
        self.pool = ThreadPoolExecutor(max_workers=1)
        self.project = None
        self.busy = False
        self.limit = self.g.desktop.cfg.get("vaultMB", 1024)
        self.notice = ""
        self.changes = []
        self.copies = {}
        self.ledger = []
        self.versions = {}
        self.period = "按日"
        self.last_page = None
        self.selection = None
        self.diff = ""
        self.points = self.vault.points()
        self.cache = {}
        self.auto_time = time.monotonic()

    def start(self, job, finish):
        if self.busy:
            return
        self.busy = True
        self.notice = "处理中…"
        future = self.pool.submit(job)

        def poll():
            if not future.done():
                self.g.root.after(200, poll)
                return
            self.busy = False
            try:
                self.notice = ""
                finish(future.result())
            except Exception as exc:
                self.notice = str(exc)
                self.points = self.vault.points()
            self.shell.pending = True

        poll()

    def point_added(self, key):
        self.points = self.vault.points()
        self.notice = "已创建恢复点 " + key[:8]

    def protect(self, root, baseline):
        self.baseline = baseline
        self.ev.watch.start(root)
        self.project = root
        self.auto_time = time.monotonic()
        self.notice = "监听中 · " + str(root)

    def auto(self):
        if (
            not self.busy
            and self.project
            and self.ev.watch.observer
            and time.monotonic() - self.auto_time > 900
        ):
            self.auto_time = time.monotonic()

            def checkpoint():
                latest = inventory(self.project)[0]
                if latest != self.baseline:
                    return self.vault.create(self.project, "定时", self.limit), latest

            def finish(result):
                if result:
                    key, self.baseline = result
                    self.point_added(key)

            self.start(checkpoint, finish)

    def selected(self, page):
        if self.last_page != page or not self.selection:
            raise ValueError("请先单击选中一行")
        return self.selection

    def table(self, page):
        if self.last_page != page:
            self.last_page = page
            self.selection = None
            self.diff = ""
        rows = []
        note = ""
        if page == "用量趋势":
            period = {
                "按日": "day",
                "按周": "date(day,'-6 days','weekday 1')",
                "按月": "substr(day,1,7)",
            }[self.period]
            sql = f"""SELECT {period},tool,round(sum(seconds)/60,1),round(sum(reads)/1e6,2),
                round(sum(writes)/1e6,2),round(sum(up)/1e6,4),round(sum(down)/1e6,4)
                FROM usage GROUP BY 1,2 ORDER BY 1 DESC,5 DESC"""
            rows = [
                [str(i), *["—" if v is None else v for v in row]]
                for i, row in enumerate(self.g.db.execute(sql))
            ]
            note = self.period + " · 周从星期一开始 · 最近 90 天 · 每分钟写入一次"
        elif page == "软件版本":
            if (
                time.monotonic() - getattr(self, "version_time", 0) > 30
                or not self.versions
            ):
                self.version_time = time.monotonic()
                services = {}
                for service in psutil.win_service_iter():
                    try:
                        pid = service.pid()
                        if pid in self.ev.nodes:
                            services[pid] = service.name()
                    except (psutil.Error, OSError):
                        continue
                self.versions = {}
                for pid, (name, _, _, born, depth) in self.ev.nodes.items():
                    if depth and pid not in services:
                        continue
                    try:
                        exe = proc_target(pid, born).exe()
                        if exe in self.versions and pid not in services:
                            continue
                        version = "—"
                        try:
                            info = win32api.GetFileVersionInfo(exe, chr(92))
                            high, low = info["FileVersionMS"], info["FileVersionLS"]
                            version = (
                                f"{high >> 16}.{high & 65535}.{low >> 16}.{low & 65535}"
                            )
                        except Exception:
                            pass
                        self.versions[exe] = [
                            exe,
                            name,
                            pid,
                            version,
                            services.get(pid, "—"),
                            exe,
                        ]
                    except (psutil.Error, OSError, ValueError):
                        continue
            rows = list(self.versions.values())
            note = "运行中工具的文件版本 · 更新检查使用 WinGet 官方源的可升级列表"
        elif page == "进程树":
            note = "按最近的已识别父进程归组。子进程可能由用户在集成终端自行启动。"
            self.cache = {
                key: path
                for key, path in self.cache.items()
                if int(key.split("@")[0]) in self.ev.nodes
            }
            children = {}
            for pid, (_, _, parent, _, _) in self.ev.nodes.items():
                children.setdefault(parent, []).append(pid)
            seen = set()

            def visit(pid, depth):
                if pid in seen:
                    return
                seen.add(pid)
                name, exe, parent, born, _ = self.ev.nodes[pid]
                key = str(pid) + "@" + str(born)
                try:
                    proc = proc_target(pid, born)
                    if key not in self.cache:
                        self.cache[key] = proc.exe()
                    path = self.cache[key]
                    state = proc.status()
                except psutil.Error:
                    path = "—"
                    state = "不可访问"
                except ValueError:
                    return
                rows.append([key, name, "└─" * depth + exe, pid, parent, state, path])
                for child in children.get(pid, []):
                    visit(child, depth + 1)

            for pid, (_, _, parent, _, _) in self.ev.nodes.items():
                if parent not in self.ev.nodes:
                    visit(pid, 0)
        elif page == "连接流量":
            note = "IPv4 TCP · 只计算连续两次可读的连接。横线代表缺数据。短连接与 UDP 可导入流量核算。"
            rows = [[r[0], *r] for r in self.ev.rates]
            if self.ev.rates and not any(row[2] for row in self.ev.rates):
                note += " 当前无可用字节计数。"
            if self.ev.enable_tcp:
                note += " 已请求对监测连接开启计数。"
        elif page in ("文件溯源", "风险分析"):
            source = self.ev.files if page == "文件溯源" else self.ev.risks
            rows = [[str(i), *r] for i, r in enumerate(source)]
            if page == "文件溯源":
                note = (
                    (
                        "当前监听 " + str(self.project)
                        if self.ev.watch.observer
                        else "未开启项目监听"
                    )
                    + " · 目录通知不能确定进程 · "
                    + (self.g.timeline.reader.problem or "4663 取决于系统审计策略")
                )
                if self.ev.watch.dropped:
                    note += f" · 队列溢出 {self.ev.watch.dropped} 条"
            else:
                note = f"单工具每日写 I/O 预算 {self.g.desktop.cfg.get('dailyGB', 0)} GB（0 关闭） · 并发事件仅用于排查，无法证明文件外传"
        elif page == "项目恢复":
            note = f"备份上限 {self.limit} MiB · 每个文件上限 64 MiB · 仅备份内容 · 开启保护后每 15 分钟有变化时保存"
            rows = [
                [
                    key,
                    key[:8],
                    datetime.fromtimestamp(stamp).strftime("%m-%d %H:%M:%S"),
                    kind,
                    count,
                    skip,
                    round(size / 1e6, 2),
                    root,
                ]
                for key, root, stamp, kind, skip, count, size in self.points
            ]
        elif page == "文件差异":
            note = "从项目恢复选择恢复点后比较。新增文件保留。恢复前将备份当前项目。"
            rows = [
                [str(i), kind, path, (old or "—")[:12], (now or "—")[:12]]
                for i, (path, kind, now, old) in enumerate(self.changes)
            ]
        elif page == "重复文件":
            note = "按大小和 SHA256 验证 · 每次仅回收一份 · 同内容文件也可能被独立引用"
            for group, (sha, paths) in enumerate(self.copies.items(), 1):
                for path in paths:
                    item = self.copy_root / path
                    if item.is_file():
                        rows.append(
                            [
                                path,
                                group,
                                round(item.stat().st_size / 1e6, 4),
                                path,
                                sha,
                            ]
                        )
        elif page == "用量报告":
            note = "本次运行 · 时间代表观察到进程的时长。账单另行导入 date,tool,tokens,cost,currency。"
            for name, (seconds, load, ram, _, _) in self.g.resources.session.items():
                counts = self.ev.totals[name]
                rows.append(
                    [
                        name,
                        name,
                        round(seconds / 60, 2),
                        round(load / seconds, 2),
                        round(ram, 1),
                        *[
                            round(counts[k] / 1e6, 4) if k in counts else "—"
                            for k in ("read", "write", "up", "down")
                        ],
                    ]
                )
        if self.selection not in {r[0] for r in rows}:
            self.selection = None
        return dict(
            head=PAGES[page],
            rows=rows,
            actions=ACTIONS[page],
            extra=True,
            selected=self.selection,
            note=note + "   " + self.notice,
            preview=self.diff,
            ledger=self.ledger if page == "用量报告" else [],
        )

    def perform(self, page, action):
        if self.busy or action not in ACTIONS[page]:
            return
        self.notice = ""
        if page == "用量趋势" and action.startswith("按"):
            self.period = action
            self.g.flush()
            return
        if action == "检查可用更新":

            def updates():
                winget = shutil.which("winget.exe")
                if not winget:
                    raise ValueError("未安装 WinGet")
                result = subprocess.run(
                    [
                        winget,
                        "upgrade",
                        "--source",
                        "winget",
                        "--disable-interactivity",
                    ],
                    capture_output=True,
                    timeout=60,
                    creationflags=subprocess.CREATE_NO_WINDOW,
                )
                lines = (
                    (result.stdout + result.stderr)
                    .decode("utf8", errors="replace")
                    .splitlines()
                )
                if result.returncode:
                    raise ValueError("WinGet 查询失败 · " + " ".join(lines[-3:]))
                names = {name.lower() for name in self.g.manager.sources}
                return "\n".join(
                    line for line in lines if any(n in line.lower() for n in names)
                )

            def done(value):
                self.diff = (
                    value
                    or "没有找到匹配的更新记录。未被 WinGet 收录的应用需单独检查。"
                )

            self.start(updates, done)
            return
        if action == "导出列表":
            file = filedialog.asksaveasfilename(defaultextension=".csv")
            if file:
                data = self.table(page)
                with open(file, "w", encoding="utf-8-sig", newline="") as f:
                    writer = csv.writer(f)
                    writer.writerow(data["head"])
                    for row in data["rows"]:
                        writer.writerow(
                            [
                                "'" + s
                                if isinstance(s, str)
                                and s.startswith(("=", "+", "-", "@"))
                                else s
                                for s in row[1:]
                            ]
                        )
                    if data["ledger"]:
                        writer.writerow(["date", "tool", "currency", "tokens", "cost"])
                        writer.writerows(data["ledger"])
            return
        if page == "进程树":
            return self.control(action)
        if action == "启用 TCP 统计":
            if not ctypes.windll.shell32.IsUserAnAdmin():
                self.notice = "当前权限不足，需要管理员权限才能开启 Windows TCP 统计。"
            elif messagebox.askyesno(
                "TCP",
                "在本次运行中为监测到的 IPv4 TCP 连接请求启用字节计数？计数持续至连接关闭。",
            ):
                self.ev.enable_tcp = True
            return
        if action in ("每日写入预算", "备份额度"):
            config = self.g.desktop.cfg
            budget = action == "每日写入预算"
            key = "dailyGB" if budget else "vaultMB"
            amount = simpledialog.askinteger(
                action,
                "每工具每日 GB，0 关闭" if budget else "恢复点总容量 MiB",
                minvalue=0 if budget else 1,
                maxvalue=1000000,
                initialvalue=config.get(key, 0 if budget else self.limit),
            )
            if amount is not None:
                config[key] = amount
                if budget:
                    self.ev.daily_seen.clear()
                else:
                    self.limit = amount
                self.g.desktop.save()
            return
        if action == "停止监听":
            self.ev.watch.stop()
            self.project = None
        elif action in ("导入用量账单", "导入事件 CSV"):
            path = filedialog.askopenfilename(filetypes=[("CSV", "*.csv")])
            if path and action == "导入用量账单":
                self.start(
                    lambda: invoice(path), lambda rows: setattr(self, "ledger", rows)
                )
            elif path:

                def imported(result):
                    files, risks = result
                    self.ev.files.extendleft(reversed(files))
                    self.ev.risks.extendleft(reversed(risks))
                    self.notice = f"已导入 {len(files)} 条操作、{len(risks)} 条风险线索"

                self.start(lambda: traces(path, self.g.access.rules), imported)
        elif action in ("选择项目并保护", "新增恢复点", "扫描项目副本"):
            folder = filedialog.askdirectory()
            if not folder:
                return
            root = self.vault.validate(folder)
            if action == "扫描项目副本":

                def found(result):
                    self.copy_root = root
                    self.copies, skipped = result
                    self.notice = f"{len(self.copies)} 组 · 跳过 {skipped} 项"

                self.start(lambda: duplicates(root), found)
                return
            if not messagebox.askyesno(
                "本地备份",
                f"{root}\n备份包含未跟踪文件及可能的私密配置。备份存放在 {self.vault.folder}。继续？",
                default="no",
            ):
                return

            def initial():
                baseline = inventory(root)[0]
                return self.vault.create(root, limit_mb=self.limit), baseline

            def created(result):
                key, baseline = result
                self.point_added(key)
                if action == "选择项目并保护":
                    self.protect(root, baseline)

            self.start(initial, created)
        elif action == "回收选中副本":
            relative = self.selected(page)
            sha = next(key for key, paths in self.copies.items() if relative in paths)
            path = target(self.copy_root, relative)
            if messagebox.askyesno("确认回收", str(path), default="no"):

                def matches(file):
                    return (
                        file.exists()
                        and digest(read_checked(file, fingerprint(file))) == sha
                    )

                others = [
                    target(self.copy_root, name)
                    for name in self.copies[sha]
                    if name != relative
                ]
                if not matches(path) or not any(matches(other) for other in others):
                    raise ValueError("内容变化或只剩一份，请重新扫描")
                recycle(path)
                self.copies[sha].remove(relative)
                self.selection = None
        elif action == "清理过期点":
            days = simpledialog.askinteger(
                "备份保留期限",
                "保留最近多少天？每个项目的最新恢复点始终保留。",
                initialvalue=30,
                minvalue=1,
            )
            if days is None:
                return
            keep = set()
            expired = []
            for point, base, stamp, *_ in self.vault.points():
                if base in keep and stamp < time.time() - days * 86400:
                    expired.append(point)
                keep.add(base)
            if not expired:
                self.notice = "没有符合条件的过期恢复点"
            elif messagebox.askyesno(
                "确认清理",
                f"将 {len(expired)} 个超过 {days} 天的恢复点移入回收站？",
                default="no",
            ):
                try:
                    for point in expired:
                        recycle(self.vault.folder / point)
                finally:
                    self.points = self.vault.points()
        elif action == "回收旧点":
            name = self.selected(page)
            if messagebox.askyesno("移入回收站", name, default="no"):
                recycle(self.vault.folder / name)
                self.points = self.vault.points()
        elif action == "比较恢复点":
            key = self.selected(page)

            def compared(result):
                self.point = key
                self.base, self.changes = result
                self.shell.page = "文件差异"
                self.notice = f"{self.base} · {len(self.changes)} 项"

            self.start(lambda: self.vault.compare(key), compared)
        elif action == "预览差异":
            self.diff = self.vault.preview(
                self.point, self.base, self.changes[int(self.selected(page))]
            )
        elif action.startswith("恢复"):
            items = (
                [self.changes[int(self.selected(page))]]
                if action == "恢复选中文件"
                else [r for r in self.changes if r[3]]
            )
            if not items or not items[0][3]:
                raise ValueError("没有可恢复的修改或删除项")
            if messagebox.askyesno(
                "覆盖当前内容",
                f"{self.base}\n将恢复 {len(items)} 个文件，先创建回退点。继续？",
                default="no",
            ):

                def restored(key):
                    self.point_added(key)
                    self.changes = []
                    self.diff = ""
                    self.shell.page = "项目恢复"
                    self.notice = f"已恢复 {len(items)} 项 · 回退点 {key[:8]}"

                self.start(
                    lambda: self.vault.restore(
                        self.point, self.base, items, self.limit
                    ),
                    restored,
                )

    def control(self, action):
        if action == "选择程序启动":
            exe = filedialog.askopenfilename(filetypes=[("Application", "*.exe")])
            if (
                exe
                and Path(exe).suffix.lower() == ".exe"
                and messagebox.askyesno("启动程序", exe, default="no")
            ):
                os.startfile(exe)
            return
        pid, born = self.selected("进程树").split("@")
        key = int(pid), float(born)
        proc = proc_target(*key)
        if action == "打开程序目录":
            os.startfile(str(Path(proc.exe()).parent))
            return
        if action == "恢复进程":
            if key not in self.g.paused:
                raise ValueError("仅恢复由本程序暂停的进程")
            proc.resume()
            del self.g.paused[key]
            return
        if (
            proc.pid in [os.getpid(), *[p.pid for p in psutil.Process().parents()]]
            or Path(proc.name()).stem.lower() not in TOOLS
        ):
            raise ValueError("受保护的宿主或间接子进程，仅支持查看")
        if not messagebox.askyesno(
            action, f"{proc.name()} · PID {pid}\n{proc.exe()}", default="no"
        ):
            return
        proc = proc_target(*key)
        if action == "暂停 15 秒" and proc.status() != psutil.STATUS_STOPPED:
            proc.suspend()
            self.g.paused[key] = proc
            self.g.root.after(15000, self.g.resume)
        elif action == "请求关闭":
            import win32gui, win32process, win32con

            windows = []

            def visit(hwnd, _):
                if (
                    win32gui.IsWindowVisible(hwnd)
                    and win32process.GetWindowThreadProcessId(hwnd)[1] == proc.pid
                ):
                    windows.append(hwnd)

            win32gui.EnumWindows(visit, None)
            if not windows:
                raise ValueError("没有可关闭的主窗口")
            for hwnd in windows:
                win32gui.PostMessage(hwnd, win32con.WM_CLOSE, 0, 0)

    def mini(self):
        import tkinter as tk

        if hasattr(self.g, "mini"):
            self.g.mini.master.destroy()
            del self.g.mini
            return
        window = tk.Toplevel(self.g.root)
        window.title("AI Guard · MB/s")
        window.attributes("-topmost", True)
        window.resizable(False, False)
        window.protocol("WM_DELETE_WINDOW", self.mini)
        self.g.mini = tk.Label(
            window,
            text="AI Guard · 等待采样",
            bg="#101110",
            fg="#c1ff37",
            padx=18,
            pady=12,
            font=("Consolas", 11),
        )
        self.g.mini.pack()

    def export_config(self):
        import json

        file = filedialog.asksaveasfilename(
            defaultextension=".json", filetypes=[("JSON", "*.json")]
        )
        if file:
            config = dict(
                self.g.desktop.cfg,
                write=self.g.write_limit.get(),
                up=self.g.upload_limit.get(),
            )
            Path(file).write_text(
                json.dumps(
                    {"preferences": config, "folders": self.g.access.rules},
                    ensure_ascii=False,
                    indent=2,
                ),
                encoding="utf8",
            )
            self.notice = "已导出监测设置和目录规则"

    def import_config(self):
        import json

        file = filedialog.askopenfilename(filetypes=[("JSON", "*.json")])
        if not file:
            return
        raw = json.loads(Path(file).read_text(encoding="utf-8-sig"))
        cfg = raw["preferences"]
        rules = raw["folders"]
        if not isinstance(rules, dict) or set(rules) != {"allowed", "sensitive"}:
            raise ValueError("目录规则无效")
        for names in rules.values():
            if not isinstance(names, list) or not all(
                isinstance(s, str) and Path(s).is_absolute() for s in names
            ):
                raise ValueError("需要绝对目录路径")
        if (
            not isinstance(cfg, dict)
            or not {"write", "up"}.issubset(cfg)
            or cfg.get("language", "zh") not in ("zh", "en")
        ):
            raise ValueError("语言设置无效")
        for field, low in (("write", 1), ("up", 1), ("dailyGB", 0), ("vaultMB", 1)):
            if field in cfg:
                value = str(cfg[field])
                if (
                    not value.isascii()
                    or not value.isdigit()
                    or not low <= int(value) <= 9999999
                ):
                    raise ValueError("配置数值无效")
                cfg[field] = int(value)
        if not messagebox.askyesno(
            "导入监测配置",
            f"将替换报警设置和目录规则。允许 {len(rules['allowed'])} 项，敏感 {len(rules['sensitive'])} 项。",
            default="no",
        ):
            return
        self.g.write_limit.set(str(cfg["write"]))
        self.g.upload_limit.set(str(cfg["up"]))
        self.limit = cfg.get("vaultMB", 1024)
        self.g.desktop.cfg = {"dailyGB": cfg.get("dailyGB", 0), "vaultMB": self.limit}
        self.g.desktop.language.current(int(cfg.get("language") == "en"))
        self.g.access.rules = rules
        self.g.access.save()
        self.g.desktop.save()
        self.notice = "配置已导入，重新打开设置查看更新"
