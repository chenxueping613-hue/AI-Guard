"""Read-only file visibility and review of Process Monitor CSV exports."""
import csv
import json
import os
import time
import sys
import subprocess
from collections import deque
from datetime import datetime
from pathlib import Path
from tkinter import filedialog, messagebox, ttk

import psutil
from discovery import identify


def normalized(path):
    return os.path.normcase(os.path.abspath(os.path.normpath(path)))


def inside(path, folder):
    return path == folder or path.startswith(folder.rstrip(os.sep) + os.sep)


def classify(path, rules):
    value = normalized(path)
    if any(inside(value, normalized(folder)) for folder in rules["sensitive"]):
        return "敏感目录"
    if rules["allowed"] and not any(inside(value, normalized(folder)) for folder in rules["allowed"]):
        return "范围外"
    return "范围内" if rules["allowed"] else "未设范围"


SKIPPED = set()


def opened(tools, reader):
    command = [sys.executable, "--collect"] if getattr(sys,"frozen",False) else [sys.executable, "-B", str(Path(__file__).resolve())]
    worker = subprocess.run(command,
                            input=json.dumps([tools,list(SKIPPED),os.getpid()]), capture_output=True, text=True,
                            encoding="utf-8", creationflags=subprocess.CREATE_NO_WINDOW, timeout=60)
    if worker.returncode:
        if worker.returncode == 3221225477 and worker.stderr.strip().split("\n")[-1].isdigit():
            SKIPPED.add(int(worker.stderr.strip().split("\n")[-1]))
        raise RuntimeError(f"文件抽样子进程退出 {worker.returncode}，下轮重试")
    rows, observed, errors, times = json.loads(worker.stdout)
    return set(map(tuple,rows)), observed, errors, {int(k):v for k,v in times.items()}, reader.read(tools)


def collect(tools, skipped, guard_pid):
    times = {}
    processes = {}
    labels = {}
    for proc in psutil.process_iter(["pid", "ppid", "name"]):
        info = proc.info
        processes[proc.pid] = (proc, info["ppid"], info["name"] or "")
        try:
            labels[proc.pid] = identify(proc,tools)
        except (psutil.Error,OSError):
            continue
    records = set()
    errors = 0
    observed = 0
    for pid, (proc, _, exe) in processes.items():
        parent = pid
        visited = set()
        while parent in processes and parent not in visited:
            visited.add(parent)
            if parent in (os.getpid(),guard_pid):
                break
            tool = labels.get(parent)
            _, parent, name = processes[parent]
            if not tool:
                continue
            if pid in skipped:
                errors += 1
                break
            try:
                # Avoid native open_files crashes seen on large ChatGPT handle tables.
                if exe.lower() == "chatgpt.exe" and proc.num_handles() >= 1500:
                    errors += 1
                    break
                sys.stderr.write(f"{pid}\n")
                sys.stderr.flush()
                files = proc.open_files()
                times[pid] = (time.time(), proc.create_time())
                observed += 1
                for f in files:
                    records.add((tool, exe, str(pid), "打开中", f.path))
            except psutil.NoSuchProcess:
                pass
            except (OSError, psutil.Error):
                errors += 1
            break
    return list(records), observed, errors, times


if __name__ == "__main__":
    print(json.dumps(collect(*json.load(sys.stdin))))


def procmon(path, tools):
    with open(path, "rb") as stream:
        prefix = stream.read(3)
    encoding = "utf-16" if prefix.startswith((b"\xff\xfe", b"\xfe\xff")) else "utf-8-sig"
    with open(path, encoding=encoding, newline="") as stream:
        rows = csv.DictReader(stream)
        if not {"Process Name","PID","Operation","Path","Result"}.issubset(rows.fieldnames or []):
            raise ValueError("需要 Process Monitor 英文列名，请导出 UTF-8 或 UTF-16 CSV")
        for row in rows:
            exe = row["Process Name"] or ""
            tool = tools.get(Path(exe).stem.lower())
            op = row["Operation"]
            if tool and row["Result"] == "SUCCESS" and op in ("ReadFile","QueryDirectory") and row["Path"]:
                yield tool, exe, row["PID"], op, row["Path"]


class Access:
    def __init__(self, guard, tabs, path, tools):
        self.guard = guard
        self.path = path
        self.tools = tools
        self.pending = None
        self.previous = set()
        self.live = []
        self.recent = deque(maxlen=300)
        self.last_rows = set()
        self.outside = {}
        self.warned = set()
        self.rules = {"allowed": [], "sensitive": [str(Path.home()/folder) for folder in (".ssh",".aws",".azure",".kube",".gnupg")]}
        if path.exists():
            self.rules = json.loads(path.read_text(encoding="utf-8-sig"))
        frame = ttk.Frame(tabs)
        tabs.add(frame, text="  文件访问  ")
        bar = ttk.Frame(frame)
        bar.pack(fill="x")
        for label, action in [("添加允许目录",lambda:self.add("allowed")),("添加敏感目录",lambda:self.add("sensitive")),
                              ("查看规则",self.show),("移除目录",self.remove),("近期命中",self.history),("导入 Procmon CSV",self.load),("返回实时",self.render)]:
            ttk.Button(bar,text=label,command=action).pack(side="left",padx=2,pady=4)
        self.info = ttk.Label(frame,text="准备抽样 · 打开文件不能证明读取内容或枚举目录")
        self.info.pack(anchor="w")
        columns = ("规则","工具","进程","PID","证据","路径")
        self.tree = ttk.Treeview(frame, columns=columns, show="headings")
        for col,width in zip(columns,[85,110,145,70,125,670]):
            self.tree.heading(col,text=col)
            self.tree.column(col,width=width,stretch=False)
        self.tree.tag_configure("敏感目录",foreground="#FF868D")
        self.tree.tag_configure("范围外",foreground="#FFBA70")
        for orient,side,fill,callback in [("horizontal","bottom","x",self.tree.xview),("vertical","right","y",self.tree.yview)]:
            scroll = ttk.Scrollbar(frame,orient=orient,command=callback)
            scroll.pack(side=side,fill=fill)
            self.tree.configure(**{fill+"scrollcommand":scroll.set})
        self.tree.pack(fill="both",expand=True)
        self.imported = False
        self.summary = "等待实时抽样"
        guard.root.after(500,self.poll)

    def save(self):
        temp = self.path.with_suffix(".tmp")
        temp.write_text(json.dumps(self.rules,ensure_ascii=False,indent=2),encoding="utf-8")
        temp.replace(self.path)
        self.previous.clear()
        self.outside.clear()
        self.warned.clear()
        self.last_rows.clear()
        self.render()

    def add(self, kind):
        folder = filedialog.askdirectory()
        if folder and normalized(folder) not in map(normalized,self.rules[kind]):
            self.rules[kind].append(os.path.normpath(folder))
            self.save()

    def remove(self):
        folder = filedialog.askdirectory()
        if folder:
            for key in self.rules:
                self.rules[key] = [f for f in self.rules[key] if normalized(f) != normalized(folder)]
            self.save()

    def show(self):
        messagebox.showinfo("目录规则","敏感目录优先，空允许列表表示不判断范围。\n\n允许目录\n" +
                            "\n".join(self.rules["allowed"]) + "\n\n敏感目录\n" + "\n".join(self.rules["sensitive"]))

    def history(self):
        self.render(self.recent)
        self.info.configure(text="本次运行最近 300 项敏感或范围外句柄 · 时间为发现时间 · 按当前规则重新标色")

    def load(self):
        path = filedialog.askopenfilename(filetypes=[("Procmon CSV","*.csv")])
        if not path:
            return
        try:
            rows = list(procmon(path,self.tools))
        except (ValueError,OSError,csv.Error) as error:
            messagebox.showerror("导入失败",str(error))
            return
        self.render(rows)
        self.info.configure(text=f"导入 {len(rows)} 条成功事件 · QueryDirectory 枚举目录 · ReadFile 读取文件 · 只匹配已知进程名")

    def render(self, rows=None):
        self.imported = rows is not None
        if rows is None:
            rows = self.live
            self.info.configure(text=self.summary)
        self.tree.delete(*self.tree.get_children())
        ranked = [(classify(row[-1],self.rules),*row) for row in rows]
        for row in sorted(ranked,key=lambda item:{"敏感目录":0,"范围外":1}.get(item[0],2)):
            self.tree.insert("","end",values=row,tags=(row[0],))

    def check_batch(self, rows, now):
        for key, seen in list(self.outside.items()):
            fresh = {p:t for p,t in seen.items() if now-t <= 30}
            if not fresh:
                del self.outside[key]
            else:
                self.outside[key] = fresh
            if len(fresh) < 20:
                self.warned.discard(key)
        for tool, exe, pid, _, path in rows:
            if classify(path,self.rules) == "范围外":
                self.outside.setdefault((tool,exe,pid),{})[normalized(path)] = now
        for key, paths in self.outside.items():
            if len(paths) >= 20 and key not in self.warned:
                self.warned.add(key)
                tool, exe, pid = key
                self.guard.notify(f"{tool} {exe} PID {pid} · 30 秒内新发现 {len(paths)} 个范围外文件句柄，请核对近期命中")

    def poll(self):
        try:
            if self.pending is None:
                self.pending = self.guard.worker.submit(opened,self.tools,self.guard.timeline.reader)
            elif self.pending.done():
                job, self.pending = self.pending, None
                rows, seen, errors, times, events = job.result()
                timeline = self.guard.timeline
                for tool, exe, pid, _, path in rows - self.last_rows:
                    when, started = times[int(pid)]
                    timeline.add(when, tool, exe, pid, path, "句柄抽样", self.rules, started)
                hits = 0
                audit_rows = set()
                for when, tool, exe, pid, path, operation in events:
                    self.guard.evidence.files.appendleft((time.strftime("%H:%M:%S",time.localtime(when)),tool,pid,operation,"—",path,"4663"))
                    started = times.get(pid, (None,None))[1]
                    timeline.add(when, tool, exe, pid, path, "4663 "+operation, self.rules, started)
                    hits += int(classify(path,self.rules) == "敏感目录")
                    audit_rows.add((tool,exe,str(pid),"4663",path))
                if hits:
                    self.guard.notify(f"Windows 4663 发现 {hits} 次敏感路径访问 · 见审计时间线")
                timeline.refresh()
                if self.last_rows:
                    self.check_batch((rows - self.last_rows) | audit_rows,time.monotonic())
                elif audit_rows:
                    self.check_batch(audit_rows,time.monotonic())
                sensitive = {row for row in rows if classify(row[-1],self.rules)=="敏感目录"}
                fresh = sensitive - self.previous
                stamp = datetime.now().strftime("%H:%M:%S")
                for tool, exe, pid, _, path in list(fresh)[:20]:
                    self.guard.evidence.risk(tool,pid,"敏感文件打开",path,"句柄抽样")
                for tool, exe, pid, _, path in sorted(rows - self.last_rows, key=lambda row: row in sensitive):
                    if classify(path,self.rules) in ("范围外","敏感目录"):
                        self.recent.appendleft((tool,exe,pid,stamp,path))
                self.last_rows = rows
                if fresh:
                    tool, exe, pid, _, _ = next(iter(fresh))
                    self.guard.notify(f"敏感目录新增 {len(fresh)} 个打开文件 · {tool} {exe} PID {pid} · 见文件访问")
                self.previous = sensitive
                self.live = sorted(rows)
                self.guard.radar.observe_files(self.live, self.rules, seen, errors, time.time())
                self.summary = f"抽样 {seen} 个进程 · 无法访问 {errors} 个 · 敏感 {len(sensitive)} 项 · 打开中仅表示存在文件句柄"
                if not self.rules["allowed"]:
                    self.summary += " · 请添加允许目录"
                if not self.imported:
                    self.render()
        except Exception as error:
            self.guard.radar.files = None
            self.info.configure(text=f"抽样失败 {error}")
        self.guard.root.after(4500 if self.guard.active else 25000,self.poll)

