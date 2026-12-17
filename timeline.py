"""Local, bounded file and TCP observation timeline."""
from collections import defaultdict, deque
import csv
from datetime import datetime
import os
import time
from tkinter import filedialog, ttk
from xml.etree import ElementTree


from access import classify


def parse_event(xml, tools):
    event = ElementTree.fromstring(xml)
    fields = {node.get("Name"): node.text for node in event.findall(".//{*}Data")}
    mask=int(fields.get("AccessMask") or "0",0)
    action=" / ".join(label for bit,label in ((1,"读取或列目录"),(2,"写入或添加文件"),(4,"追加或建目录"),(65536,"删除权限使用")) if mask & bit)
    if fields.get("ObjectType") != "File" or not action:
        return
    name = os.path.basename(fields.get("ProcessName") or "")
    tool = tools.get(os.path.splitext(name)[0].lower())
    path = fields.get("ObjectName")
    if not tool or not path:
        return
    stamp = event.find("./{*}System/{*}TimeCreated").get("SystemTime")
    when = datetime.fromisoformat(stamp.replace("Z", "+00:00")).timestamp()
    pid = int(fields["ProcessId"], 0)
    return when, tool, name, pid, path, action


class SecurityReader:
    def __init__(self):
        self.start = time.time()
        self.last_id = 0
        self.problem = ""

    def read(self, tools):
        if self.problem:
            return []
        try:
            import win32evtlog as evt
            query = "*[System[EventID=4663 and TimeCreated[timediff(@SystemTime) <= 60000]]]"
            handle = evt.EvtQuery("Security", evt.EvtQueryChannelPath | evt.EvtQueryReverseDirection, query)
            result = []
            newest = self.last_id
            for _ in range(10):
                batch = evt.EvtNext(handle, 50, 1000)
                if not batch:
                    break
                for item in batch:
                    xml = evt.EvtRender(item, evt.EvtRenderEventXml)
                    number = int(ElementTree.fromstring(xml).findtext("./{*}System/{*}EventRecordID"))
                    if number <= self.last_id:
                        self.last_id = newest
                        return result[::-1]
                    newest = max(number, newest)
                    record = parse_event(xml, tools)
                    if record and record[0] >= self.start:
                        result.append(record)
            else:
                self.problem = "4663 事件过密，已停止读取，请重启"
            self.last_id = newest
            return result[::-1]
        except Exception as error:
            code = getattr(error, "winerror", None)
            self.problem = "4663 无读取权限" if code == 5 else f"4663 不可用 ({type(error).__name__})"
            return []


class Timeline:
    def __init__(self, tabs, on_clear=None):
        self.on_clear = on_clear
        self.records = deque(maxlen=1500)
        self.network = deque(maxlen=12)
        self.reader = SecurityReader()
        frame = ttk.Frame(tabs)
        tabs.add(frame, text="  审计时间线  ")
        bar = ttk.Frame(frame)
        bar.pack(fill="x")
        self.info = ttk.Label(bar, text="等待文件与 TCP 采样")
        self.info.pack(side="left")
        ttk.Button(bar, text="导出当前列表", command=self.export).pack(side="right")
        ttk.Button(bar, text="清空", command=self.clear).pack(side="right")
        self.filter = ttk.Combobox(bar, state="readonly", values=["全部","敏感目录","范围外","4663","关联 TCP"],width=11)
        self.filter.current(0)
        self.filter.pack(side="right")
        self.filter.bind("<<ComboboxSelected>>",lambda event:self.redraw())
        self.cols = ["观测时间","规则","工具 / 进程","PID","依据","TCP 采样时间","远端 TCP","文件路径"]
        self.view = ttk.Treeview(frame, columns=self.cols, show="headings")
        for col,width in zip(self.cols,[150,80,200,65,120,115,300,700]):
            self.view.heading(col,text=col)
            self.view.column(col,width=width,stretch=False)
        for axis,side,fill in [("horizontal","bottom","x"),("vertical","right","y")]:
            scroll = ttk.Scrollbar(frame,orient=axis,command=getattr(self.view,fill+"view"))
            scroll.pack(side=side,fill=fill)
            self.view.configure(**{fill+"scrollcommand":scroll.set})
        self.view.pack(fill="both",expand=True)
        self.view.tag_configure("敏感目录",foreground="#FF868D")
        self.view.tag_configure("范围外",foreground="#FFBA70")
        self.view.bind("<<TreeviewSelect>>",self.details)
        self.detail = ttk.Label(frame,wraplength=880,text="选择一行查看完整路径。相邻 TCP 连接只能说明同时在线。")
        self.detail.pack(fill="x")

    def details(self,event):
        selected = self.view.selection()
        if selected:
            self.detail.configure(text="   /   ".join(map(str,self.view.item(selected[0],"values"))))

    def sample_network(self, connections):
        peers = defaultdict(set)
        for c in connections:
            if c.pid and c.status == "ESTABLISHED" and c.raddr:
                peers[c.pid].add(f"[{c.raddr.ip}]:{c.raddr.port}")
        self.network.append((time.time(), peers))

    def add(self, when, tool, exe, pid, path, source, rules, started):
        nearby = [(stamp, peers) for stamp,peers in self.network
                  if started and started <= min(stamp,when) and abs(stamp-when)<=5]
        sample, remote = "—", "无有效采样"
        if nearby:
            stamp, peers = min(nearby,key=lambda pair:abs(pair[0]-when))
            sample = datetime.fromtimestamp(stamp).strftime("%H:%M:%S.%f")[:-3]
            remote = ", ".join(sorted(peers.get(int(pid),()))) or "未观察到连接"
        row = (datetime.fromtimestamp(when).strftime("%m-%d %H:%M:%S.%f")[:-3],
               classify(path,rules), f"{tool} / {exe}",str(pid),source,sample,remote,path)
        self.records.appendleft(row)
        if self.matches(row):
            self.view.insert("",0,values=row,tags=(row[1],))

    def matches(self,row):
        choice = self.filter.get()
        return (choice == "全部" or choice == row[1] or
                choice == "4663" and row[4].startswith("4663") or
                choice == "关联 TCP" and row[6].startswith("["))

    def refresh(self):
        if len(self.records)==self.records.maxlen:
            self.redraw()
        self.info.configure(text=f"{len(self.records)} 条 · {self.reader.problem or '4663 查询可用，覆盖取决于系统审计策略'} · 同进程 ±5 秒")

    def redraw(self):
        self.view.delete(*self.view.get_children())
        for row in self.records:
            if self.matches(row):
                self.view.insert("","end",values=row,tags=(row[1],))

    def clear(self):
        self.records.clear()
        if self.on_clear:
            self.on_clear()
        self.detail.configure(text="")
        self.redraw()
        self.refresh()

    def export(self):
        path = filedialog.asksaveasfilename(defaultextension=".csv", filetypes=[("CSV","*.csv")])
        if path:
            with open(path,"w",encoding="utf-8-sig",newline="") as stream:
                writer = csv.writer(stream)
                writer.writerow(self.cols)
                writer.writerows(row for row in self.records if self.matches(row))
