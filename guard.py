import csv
import sys
from metrics import Resources, ROOT
from desktop import Desktop, theme
import json
import shutil
import sqlite3
import subprocess
import time
import tkinter as tk
from collections import defaultdict, deque
from datetime import datetime
from pathlib import Path
from tkinter import filedialog, messagebox, ttk

import psutil
from access import Access
from timeline import Timeline
from radar import Radar
from cleaner import Cleaner
from evidence import Evidence
from discovery import Manager, TOOLS, identify

MB = 1_000_000
BRAIN = Path.home() / ".gemini/antigravity/brain"


def snapshot():
    result = {}
    for proc in psutil.process_iter():
        try:
            name = identify(proc,TOOLS)
            if not name:
                continue
            counters = proc.io_counters()
            result[proc.pid, proc.create_time()] = (name, counters.read_bytes, counters.write_bytes)
        except (psutil.Error, OSError):
            continue
    return result


def changes(before, after):
    for key, (name, read, write) in after.items():
        old = before.get(key, (name, read, write))
        yield key, name, max(0, read-old[1]), max(0, write-old[2])


def logs():
    result = {}
    for path in BRAIN.glob("*/.system_generated/tasks/task-*.log"):
        try:
            stat = path.stat()
            result[path] = (stat.st_mtime_ns, stat.st_size)
        except OSError:
            continue
    return result


def disks():
    command = "Get-PhysicalDisk | Select-Object DeviceId,FriendlyName,HealthStatus | ConvertTo-Json -Compress"
    flags = dict(capture_output=True, creationflags=subprocess.CREATE_NO_WINDOW, timeout=10)
    raw = subprocess.run(["powershell.exe", "-NoProfile", "-Command",
                          "[Console]::OutputEncoding=[Text.Encoding]::UTF8;" + command], **flags)
    items = json.loads(raw.stdout.decode("utf-8-sig"))
    lines = []
    for disk in items if isinstance(items, list) else [items]:
        written = "不可用"
        if shutil.which("smartctl"):
            data = subprocess.run(["smartctl", "-a", "-j", "/dev/pd" + disk["DeviceId"]], **flags)
            smart = json.loads(data.stdout or b"{}").get("nvme_smart_health_information_log", {})
            if "data_units_written" in smart:
                written = f"{smart['data_units_written'] * 512000 / 1e12:.3f} TB"
        lines.append(f"{disk['FriendlyName']}    健康状态 {disk['HealthStatus']}    NVMe 主机累计写入 {written}")
    return lines


class Guard:
    def __init__(self, root):
        self.root = root
        root.title("AI Guard    /    本机资源监测")
        theme(root)
        import ctypes
        root.update_idletasks()
        hwnd=ctypes.windll.user32.GetParent(root.winfo_id())
        ctypes.windll.dwmapi.DwmSetWindowAttribute(hwnd,20,ctypes.byref(ctypes.c_int(1)),4)
        nav = tk.Frame(root,bg="#101929",width=198)
        nav.pack(side="left",fill="y")
        nav.pack_propagate(False)
        tk.Label(nav,text="◈  AI Guard",bg="#101929",fg="#63DCFF",font=("Segoe UI",19,"bold"),pady=22).pack(fill="x")
        self.active = True
        self.evidence = Evidence(self)
        self.db = sqlite3.connect(ROOT / "history.db")
        self.db.execute("CREATE TABLE IF NOT EXISTS totals(day,tool,bytes INTEGER, PRIMARY KEY(day,tool))")
        self.db.execute("CREATE TABLE IF NOT EXISTS alerts(stamp,detail)")
        self.db.execute("CREATE TABLE IF NOT EXISTS usage(day,tool,seconds REAL,reads INTEGER,writes INTEGER,up INTEGER,down INTEGER,PRIMARY KEY(day,tool))")
        self.db.execute("CREATE TABLE IF NOT EXISTS drive_history(day,device,PRIMARY KEY(day,device))")
        self.health_history=self.db.execute("SELECT day,device FROM drive_history ORDER BY day DESC LIMIT 60").fetchall()
        self.pending = defaultdict(int)
        self.streak = defaultdict(int)
        self.paused = {}
        self.history = deque(maxlen=120)
        self.write_history = deque()
        self.previous = snapshot()
        self.net = psutil.net_io_counters()
        self.files = logs()
        self.last = self.flushed = time.monotonic()
        self.write_limit = tk.StringVar(value="100")
        self.upload_limit = tk.StringVar(value="10")
        self.auto = tk.BooleanVar()
        self.state = tk.StringVar(value="正在采样")
        self.header = tk.Frame(root,bg="#0A101C")
        self.header.pack(fill="x",padx=28,pady=(22,16))
        self.banner = tk.Label(self.header,bg="#0A101C",fg="#F0F6FF",font=("Microsoft YaHei UI",19,"bold"))
        self.banner.pack(side="left")
        self.live_status = tk.Label(self.header,bg="#123234",fg="#6DE6BB",padx=12,pady=5)
        self.live_status.pack(side="right")
        self.links = tk.Frame(root,bg="#0A101C")
        tabs = ttk.Notebook(root)
        tabs.pack(fill="both", expand=True, padx=28)
        self.io = self.table(tabs, "进程 I/O", ["工具", "PID", "读 MB/s", "写 MB/s", "工具今日写 MB", "工具本月写 MB"])
        self.connections = self.table(tabs, "网络连接", ["工具", "PID", "本地端口", "远端 IP", "远端端口"])
        self.logview = self.table(tabs, "任务日志", ["最近变动的文件", "大小 MB", "连续变动次数"])
        self.events = self.table(tabs, "报警记录", ["时间", "详情"])
        self.health = self.table(tabs, "硬盘健康", ["设备信息"])
        self.days = self.table(tabs, "历史统计", ["日期", "工具 / 整机网络", "累计 MB"])
        for row in self.db.execute("SELECT * FROM alerts ORDER BY rowid DESC LIMIT 100"):
            self.events.insert("", "end", values=row)
        ttk.Label(root, textvariable=self.state, padding=4).pack(fill="x", padx=26, pady=5)
        root.protocol("WM_DELETE_WINDOW", self.close)
        root.after(300, self.tick)
        from concurrent.futures import ThreadPoolExecutor
        self.worker = ThreadPoolExecutor(max_workers=1)
        self.disk_job = self.worker.submit(disks)
        self.radar = Radar()
        self.timeline = Timeline(tabs, on_clear=self.radar.clear)
        self.access = Access(self, tabs, ROOT / "rules.json", TOOLS)
        self.cleaner = Cleaner(tabs)
        self.manager = Manager(tabs)
        self.resources = Resources(self,tabs)
        for tab in tabs.tabs():
            tabs.tab(tab,text=tabs.tab(tab,"text").strip())
        self.desktop = Desktop(self,tabs,nav)
        self.health.insert("", "end", values=("正在读取设备状态…",))

    def table(self, tabs, title, columns):
        frame = ttk.Frame(tabs)
        tabs.add(frame, text="  " + title + "  ")
        view = ttk.Treeview(frame, columns=columns, show="headings")
        for col in columns:
            view.heading(col, text=col)
            view.column(col, width=120, anchor="w")
        if title in ("报警记录", "任务日志"):
            view.column(columns[1 if title == "报警记录" else 0], width=610)
        bar = ttk.Scrollbar(frame, command=view.yview)
        view.configure(yscrollcommand=bar.set)
        bar.pack(side="right", fill="y")
        view.pack(fill="both", expand=True)
        return view

    def confirm(self):
        if self.auto.get():
            self.auto.set(messagebox.askyesno("开启暂停", "进程 I/O 包含管道和网络，可能误报。暂停可能中断工作。仅暂停触发写入报警的已识别进程，正常运行时 15 秒后恢复。确认开启？"))

    def resume(self):
        for key, proc in list(self.paused.items()):
            try:
                if proc.is_running():
                    proc.resume()
                del self.paused[key]
            except psutil.NoSuchProcess:
                del self.paused[key]
            except psutil.Error:
                self.state.set(f"恢复失败，请检查 PID {proc.pid}")

    def alarm(self, key, active, detail, process=False):
        self.streak[key] = self.streak[key]+1 if active else 0
        if self.streak[key] != 3:
            return
        if process and self.auto.get() and key not in self.paused:
            try:
                proc = psutil.Process(key[0])
                if proc.create_time() == key[1] and proc.status() != psutil.STATUS_STOPPED:
                    proc.suspend()
                    self.paused[key] = proc
                    self.root.after(15000, self.resume)
                    detail += " · 已暂停"
            except psutil.Error:
                detail += " · 无法暂停"
        self.notify(detail)

    def notify(self, detail):
        record = (datetime.now().isoformat(timespec="seconds"), detail)
        self.db.execute("INSERT INTO alerts VALUES (?,?)", record)
        self.events.insert("", 0, values=record)
        for old in self.events.get_children()[2000:]:
            self.events.delete(old)
        if not hasattr(self, "popup") or not self.popup.winfo_exists():
            self.popup = tk.Toplevel(self.root)
            self.popup.title("AI Guard · 异常提醒")
            self.popup.attributes("-topmost", True)
            self.notice = ttk.Label(self.popup, padding=22, wraplength=520)
            self.notice.pack()
            ttk.Button(self.popup, text="关闭", command=self.popup.destroy).pack(pady=10)
        self.notice.configure(text=detail + "  详见报警记录")

    def flush(self):
        with self.db:
            self.db.executemany("INSERT INTO totals VALUES (?,?,?) ON CONFLICT(day,tool) DO UPDATE SET bytes=bytes+excluded.bytes",
                                [(d, n, b) for (d, n), b in self.pending.items() if b])
            self.db.execute("DELETE FROM totals WHERE day < date('now','localtime','-89 days')")
            self.db.execute("DELETE FROM alerts WHERE rowid <= (SELECT max(rowid)-2000 FROM alerts)")
            delta=self.evidence.daily
            self.db.executemany("""INSERT INTO usage VALUES(?,?,?,?,?,?,?)
                ON CONFLICT(day,tool) DO UPDATE SET seconds=seconds+excluded.seconds,
                reads=reads+excluded.reads,writes=writes+excluded.writes,
                up=CASE WHEN up IS NULL THEN excluded.up ELSE up+coalesce(excluded.up,0) END,
                down=CASE WHEN down IS NULL THEN excluded.down ELSE down+coalesce(excluded.down,0) END""",
                [(day,name,row["seconds"],row["read"],row["write"],row.get("up"),row.get("down"))
                 for (day,name),row in delta.items()])
            self.db.execute("DELETE FROM usage WHERE day < date('now','localtime','-89 days')")
        self.evidence.daily.clear()
        self.pending.clear()
        self.flushed = time.monotonic()

    def export(self):
        path = filedialog.asksaveasfilename(defaultextension=".csv", filetypes=[("CSV", "*.csv")])
        if path:
            self.flush()
            with open(path, "w", newline="", encoding="utf-8-sig") as stream:
                writer = csv.writer(stream)
                writer.writerow(["日期或时间", "工具或报警详情", "字节数"])
                writer.writerows(self.db.execute("SELECT * FROM totals ORDER BY day"))
                writer.writerows(self.db.execute("SELECT stamp,detail,NULL FROM alerts"))

    def tick(self):
        try:
            self.sample()
        except Exception as error:
            self.state.set(f"采样异常 · {error}")
        self.root.after(3000 if self.active else 15000, self.tick)

    def sample(self):
        now = time.monotonic()
        elapsed = max(now-self.last, .01)
        current = snapshot()
        net = psutil.net_io_counters()
        day = datetime.now().date().isoformat()
        rows = list(changes(self.previous, current))
        self.write_history.append((now,{key:amount for key,_,_,amount in rows if amount}))
        while self.write_history and self.write_history[0][0]<now-600:
            self.write_history.popleft()
        files = logs()
        changed_logs = [path for path,data in files.items() if path in self.files and
                        self.files[path]!=data and data[1]>=10*MB]
        sent = max(0, net.bytes_sent-self.net.bytes_sent)
        received = max(0, net.bytes_recv-self.net.bytes_recv)
        self.previous, self.last, self.net = current, now, net
        for _, name, _, amount in rows:
            self.pending[day, name] += amount
        self.pending[day, "整机上传"] += sent
        self.pending[day, "整机下载"] += received
        if now-self.flushed >= 60:
            self.flush()
        totals = defaultdict(int, {(d,n): b for d,n,b in self.db.execute("SELECT * FROM totals")})
        for key, value in self.pending.items():
            totals[key] += value
        for view in (self.io, self.connections, self.days, self.logview):
            view.delete(*view.get_children())
        for (d,n), b in sorted(totals.items(), reverse=True):
            self.days.insert("", "end", values=(d,n,f"{b/MB:.3f}"))
        valid = all(v.get().isascii() and v.get().isdigit() and 0 < len(v.get()) <= 7 and int(v.get()) > 0
                    for v in (self.write_limit, self.upload_limit))
        upload = sent/MB/elapsed
        download = received/MB/elapsed
        self.alarm("net", valid and upload >= int(self.upload_limit.get()), f"整机上传 {upload:.2f} MB/s")
        names = {}
        for key, name, read, written in sorted(rows, key=lambda r:r[3], reverse=True):
            rate = written/MB/elapsed
            names[key[0]] = name
            month = sum(b for (d,n),b in totals.items() if d[:7]==day[:7] and n==name)
            self.io.insert("", "end", values=(name,key[0],f"{read/MB/elapsed:.3f}",f"{rate:.3f}",
                                              f"{totals[day,name]/MB:.2f}",f"{month/MB:.2f}"))
            active = valid and rate >= int(self.write_limit.get())
            detail = f"{name} PID {key[0]} 写 I/O {rate:.2f} MB/s"
            if active and self.streak[key]==2:
                volume = sum(sample.get(key,0) for _,sample in self.write_history)
                detail += f" · 近 10 分钟已观察写 I/O {volume/1e9:.3f} GB"
                if changed_logs and name=="Antigravity":
                    detail += f" · 同期 {len(changed_logs)} 个大型任务日志变动，请核对后台任务"
            self.alarm(key,active,detail,name in ("Claude","Cursor","Antigravity","Codex","Trae","Trae CN"))
        status = "进程 I/O 含管道和网络 · 整机流量按网卡合计 · 仅统计运行期间"
        tcp_tools = []
        peers = []
        try:
            connections = psutil.net_connections("tcp")
            self.timeline.sample_network(connections)
            for conn in connections:
                if conn.pid in names and conn.status == "ESTABLISHED" and conn.raddr:
                    tcp_tools.append(names[conn.pid])
                    peers.append((names[conn.pid],conn.pid,conn.raddr.ip,conn.raddr.port))
                    self.connections.insert("", "end", values=(names[conn.pid],conn.pid,conn.laddr.port,conn.raddr.ip,conn.raddr.port))
        except (psutil.Error, OSError):
            peers = None
            connections=[]
            status += " · TCP 信息不可用"
        self.evidence.update(current,rows,elapsed,connections,totals,self.desktop.cfg.get("dailyGB",0))
        self.active = bool(rows) or bool(self.evidence.watch.observer)
        disk_rate = self.resources.update(rows,elapsed)
        self.manager.update(rows,elapsed,tcp_tools,self.access.live)
        for path, (stamp,size) in files.items():
            changed = stamp != self.files.get(path,(stamp,0))[0]
            self.alarm(path, changed and size >= 10*MB, f"大日志连续变动 {path} · {size/MB:.1f} MB")
            if changed:
                self.logview.insert("", "end", values=(str(path.relative_to(BRAIN)),f"{size/MB:.1f}",self.streak[path]))
        self.files = files
        for key in list(self.streak):
            if (isinstance(key,tuple) and key not in current) or (isinstance(key,Path) and key not in files):
                del self.streak[key]
        if self.disk_job and self.disk_job.done():
            self.health.delete(*self.health.get_children())
            try:
                for line in self.disk_job.result():
                    self.health.insert("", "end", values=(day+"    "+line,))
                    self.db.execute("INSERT OR IGNORE INTO drive_history VALUES(?,?)",(day,line))
                for old_date,old_line in self.health_history:
                    if old_date!=day:
                        self.health.insert("", "end", values=(old_date+"    "+old_line,))
                self.db.execute("DELETE FROM drive_history WHERE day < date('now','localtime','-89 days')")
                self.db.commit()
            except Exception as error:
                self.health.insert("", "end", values=(f"设备信息不可用 {error}",))
            self.disk_job = None
        write = sum(r[3] for r in rows)/MB/elapsed
        self.desktop.overview.record(write,upload,download,disk_rate)
        self.radar.record(time.time(), rows, elapsed, peers)
        rates=f"AI {write:.2f}   ↑ {upload:.2f}   ↓ {download:.2f} MB/s"
        if self.desktop.tray:
            self.desktop.tray.title=rates
        if hasattr(self,"mini"):
            self.mini.configure(text=rates)
        stamp = time.strftime("%H:%M:%S")
        caption = "Monitoring" if self.desktop.en else "监测中"
        self.live_status.configure(text=f"●   {caption}   {stamp}")
        if self.desktop.en:
            status = "Process I/O includes pipes and network. Host traffic sums network interfaces."
        self.state.set(status if valid else "阈值须为正整数，当前速度报警已停用")

    def close(self):
        self.resume()
        if not self.paused:
            self.evidence.watch.stop()
            self.flush()
            self.db.close()
            if self.desktop.tray:
                self.desktop.tray.stop()
            self.root.destroy()


if __name__ == "__main__":
    if "--collect" in sys.argv:
        from access import collect
        print(json.dumps(collect(*json.load(sys.stdin))))
        sys.exit(0)
    window = tk.Tk()
    Guard(window)
    window.mainloop()
