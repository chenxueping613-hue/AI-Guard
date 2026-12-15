"""Local resource counters and offline operation accounting."""
from collections import Counter, defaultdict
from concurrent.futures import ThreadPoolExecutor
import csv
import os
from pathlib import Path
import re
import sys
import time
from tkinter import ttk, filedialog, messagebox
import psutil
import win32pdh as pdh

from discovery import TOOLS
from cleaner import measure

ROOT = Path(sys.executable if getattr(sys, "frozen", False) else __file__).resolve().parent


def gpu():
    query = pdh.OpenQuery()
    try:
        usage = pdh.AddCounter(query, r"\GPU Engine(*)\Utilization Percentage")
        video = pdh.AddCounter(query, r"\GPU Process Memory(*)\Dedicated Usage")
        pdh.CollectQueryData(query)
        time.sleep(1)
        pdh.CollectQueryData(query)
        counters = defaultdict(float)
        memory = Counter()
        for name, value in pdh.GetFormattedCounterArray(usage, pdh.PDH_FMT_DOUBLE).items():
            if name.startswith("pid_"):
                pid = int(name.split("_")[1])
                counters[pid] = max(counters[pid], value)
        for name, value in pdh.GetFormattedCounterArray(video, pdh.PDH_FMT_DOUBLE).items():
            if name.startswith("pid_"):
                memory[int(name.split("_")[1])] += value
        return dict(counters), dict(memory)
    finally:
        pdh.CloseQuery(query)


def sizes():
    home = Path.home()
    roaming = Path(os.environ["APPDATA"])
    folders = [
        ("Codex", "Sessions", Path(os.environ.get("CODEX_HOME",home/".codex"))/"sessions"),
        ("Claude", "Sessions", home/".claude/projects"),
        ("Gemini CLI", "Temp", home/".gemini/tmp"),
        ("Antigravity", "Artifacts", home/".gemini/antigravity/brain"),
        ("Ollama", "Models", Path(os.environ.get("OLLAMA_MODELS",home/".ollama/models"))),
        ("LM Studio", "Models", home/".lmstudio/models")]
    for name in ("Cursor","Trae","Trae CN","Antigravity","Kiro","Claude","Gemini"):
        folders.append((name,"Logs",roaming/name/"logs"))
    result = []
    for name,kind,path in folders:
        if not path.is_absolute() or not path.is_dir():
            continue
        try:
            size, count, *_ = measure(path)
            result.append((name,kind,count,f"{size/1e6:.2f}",str(path)))
        except (ValueError,OSError):
            result.append((name,kind,"—","—",str(path)))
    from cleaner import scan
    for path,(name,data,_) in scan(False,[])[0].items():
        result.append((name,"Cache",data[1],f"{data[0]/1e6:.2f}",str(path)))
    return result


def account(path):
    totals = defaultdict(Counter)
    skipped = 0
    with open(path,"rb") as source:
        encoding = "utf-16" if source.read(2) in (b"\xff\xfe",b"\xfe\xff") else "utf-8-sig"
    with open(path,encoding=encoding,newline="") as source:
        rows = csv.DictReader(source)
        if not {"Process Name","Operation","Result","Detail","Path"}.issubset(rows.fieldnames or []):
            raise ValueError("Missing Procmon columns: Process Name, Operation, Result, Detail, Path")
        for row in rows:
            tool = TOOLS.get(Path(row["Process Name"] or "").stem.lower())
            op = row["Operation"]
            if not tool or op not in ("TCP Send","TCP Receive","UDP Send","UDP Receive","WriteFile","ReadFile"):
                continue
            if row["Result"] not in ("SUCCESS","") or (op.endswith("File") and not re.match(r"^[A-Za-z]:[\\/]",row["Path"] or "")):
                continue
            amount = re.search(r"\bLength:\s*([0-9]+(?:,[0-9]{3})*)",row["Detail"] or "")
            if not amount:
                skipped += 1
                continue
            totals[tool][op.split()[-1]] += int(amount[1].replace(",",""))
            totals[tool]["events"] += 1
    return totals,skipped


class Resources:
    def __init__(self,guard,tabs):
        self.guard = guard
        self.pool = ThreadPoolExecutor(max_workers=2)
        self.job = None
        self.next_gpu = 0
        self.gpu_data = ({},{})
        self.cpu = {}
        self.start = time.monotonic()
        self.disk = psutil.disk_io_counters()
        self.view = guard.table(tabs,"资源排行",["工具","PID","CPU %","RAM MB","GPU %","VRAM MB","运行 min"])
        self.space = guard.table(tabs,"空间分析",["工具","类别","文件数","MB","路径"])
        self.space.column("路径",width=440)
        self.add_bar(self.space,"分析数据目录",self.scan,"只读统计 · 缓存清理请前往缓存页")
        self.volume = guard.table(tabs,"流量核算",["工具","事件数","文件读 B","文件写 B","上传 B","下载 B"])
        self.note = self.add_bar(self.volume,"导入 Procmon CSV",self.load,"按已捕获的文件与 TCP / UDP 事件汇总")
        self.usage = guard.table(tabs,"资源历史",["工具","观测 min","平均 CPU %","峰值 RAM MB","峰值 GPU %","峰值 VRAM MB"])
        self.session = {}
        self.order = 2
        for idx, col in enumerate(self.view["columns"]):
            self.view.heading(col,command=lambda i=idx:setattr(self,"order",i))

    def add_bar(self,view,label,action,text):
        bar = ttk.Frame(view.master,padding=6)
        bar.pack(side="top",fill="x",before=view.master.winfo_children()[-2])
        ttk.Button(bar,text=label,command=action).pack(side="left")
        note = ttk.Label(bar,text=text)
        note.pack(side="left",padx=10)
        return note

    def wait(self,job,done):
        if not job.done():
            self.guard.root.after(200,self.wait,job,done)
            return
        try:
            done(job.result())
        except Exception as error:
            messagebox.showerror("AI Guard",str(error))

    def scan(self):
        def display(rows):
            self.space.delete(*self.space.get_children())
            for row in rows:
                self.space.insert("","end",values=row)
        self.wait(self.pool.submit(sizes),display)

    def load(self):
        def display(result):
            totals,skipped = result
            self.volume.delete(*self.volume.get_children())
            for tool,c in totals.items():
                self.volume.insert("","end",values=(tool,c["events"],c["ReadFile"],c["WriteFile"],c["Send"],c["Receive"]))
            self.note.configure(text=f"{len(totals)} tools   /   {skipped} missing lengths")
        path = filedialog.askopenfilename(filetypes=[("CSV","*.csv")])
        if path:
            self.wait(self.pool.submit(account,path),display)

    def update(self,rows,elapsed):
        now = time.monotonic()
        if self.job and self.job.done():
            try:
                self.gpu_data = self.job.result()
            except Exception:
                self.gpu_data = ({},{})
            self.job = None
        if not self.job and now>=self.next_gpu:
            self.job = self.pool.submit(gpu)
            self.next_gpu = now + (10 if rows else 45)
        usage,memory = self.gpu_data
        current = {}
        results = []
        groups = defaultdict(list)
        owned = [(psutil.Process(), "AI Guard")]
        owned.extend((p,"AI Guard") for p in owned[0][0].children())
        targets = [(key,name) for key,name,_,_ in rows]
        for proc,name in owned:
            try:
                targets.append(((proc.pid,proc.create_time()),name))
            except psutil.Error:
                continue
        for key,name in targets:
            pid,born = key
            try:
                proc = psutil.Process(pid)
                if proc.create_time()!=born:
                    continue
                times = proc.cpu_times()
                ram = proc.memory_info().rss/1e6
            except psutil.Error:
                continue
            current[key] = times.user+times.system
            load = max(0,current[key]-self.cpu.get(key,current[key]))*100/elapsed/(os.cpu_count() or 1)
            values = (name,pid,round(load,2),round(ram,1),round(usage[pid],2) if pid in usage else "—",
                      round(memory[pid]/1e6,1) if pid in memory else "—",round((time.time()-born)/60,1))
            results.append(values)
            groups[name].append(values)
        self.cpu = current
        self.view.delete(*self.view.get_children())
        for row in sorted(results,key=lambda r:-1 if r[self.order]=="—" else r[self.order],reverse=True):
            self.view.insert("","end",values=row)
        for name,values in groups.items():
            stats = self.session.setdefault(name,[0,0,0,-1,-1])
            stats[0] += elapsed
            stats[1] += sum(r[2] for r in values)*elapsed
            stats[2] = max(stats[2],sum(r[3] for r in values))
            for idx,aggregate in ((4,max),(5,sum)):
                samples = [r[idx] for r in values if r[idx]!="—"]
                if samples:
                    stats[idx-1] = max(stats[idx-1],aggregate(samples))
        self.usage.delete(*self.usage.get_children())
        for name,(seconds,load,ram,peak,video) in self.session.items():
            self.usage.insert("","end",values=(name,round(seconds/60,1),round(load/seconds,2),round(ram,1),
                                              peak if peak>=0 else "—",round(video,1) if video>=0 else "—"))
        disk = psutil.disk_io_counters()
        rate = None
        if disk and self.disk:
            delta = max(0,disk.write_bytes-self.disk.write_bytes)
            reads = max(0,disk.read_bytes-self.disk.read_bytes)
            rate = delta/elapsed/1e6
            self.disk_read = reads/elapsed/1e6
        self.disk = disk
        return rate
