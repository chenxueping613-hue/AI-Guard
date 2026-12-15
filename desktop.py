import json
import os
from pathlib import Path
import queue
import subprocess
import sys
import tkinter as tk
from tkinter import ttk, messagebox
import winreg
import pystray
from PIL import Image,ImageDraw

from metrics import ROOT
from overview import Overview, BG, INK, SUB, ACCENT, EDGE, SURFACE

CONFIG = ROOT/"preferences.json"
RUN = r"Software\Microsoft\Windows\CurrentVersion\Run"
PAGES = {"工具中心":"Overview","资源排行":"Resources","进程 I/O":"Process I/O","硬盘健康":"Disk health",
         "网络连接":"Network","流量核算":"Traffic report","任务日志":"Task logs","文件访问":"File access",
         "审计时间线":"Timeline","隐私保护":"Privacy","空间分析":"Storage","缓存清理":"Cache cleanup",
         "报警记录":"Alerts","资源历史":"Session stats","历史统计":"Daily totals","设置":"Settings"}
WORDS = dict(PAGES)
WORDS.update(dict(zip("工具 进程数 发现依据 缓存 打开文件 状态 目录 时间 详情 工具名称 运行中 文件数 路径 事件数 类别 进程 规则 证据 选择 来源 日期".split(),
    ["Tool","Processes","Source","Cache","Open files","Status","Directory","Time","Details","Tool","Running","Files","Path","Events","Type","Process","Rule","Evidence","Select","Origin","Date"])))
WORDS.update({"重新发现":"Refresh","添加工具":"Add tool","从 GitHub 更新":"GitHub rules","导入 JSON":"Import JSON",
 "添加允许目录":"Allow folder","添加敏感目录":"Flag folder","查看规则":"Rules","移除目录":"Remove","近期命中":"Recent",
 "导入 Procmon CSV":"Import Procmon CSV","返回实时":"Live","分析数据目录":"Scan data folders","导出当前列表":"Export view",
 "扫描 AI 工作缓存":"Scan AI","扫描全部缓存":"Scan all","添加项目":"Add project","清空项目列表":"Reset projects",
 "全选可清理项":"Select all","取消勾选":"Clear","移入回收站":"Recycle","清空":"Clear","单进程写入":"Process writes",
 "整机上传":"Host upload","立即恢复":"Resume","导出 CSV":"Export CSV","设备信息":"Device",
 "工具今日写 MB":"Today MB","工具本月写 MB":"Month MB","读 MB/s":"Read MB/s","写 MB/s":"Write MB/s",
 "缓存 MB":"Cache MB","本地端口":"Local port","远端 IP":"Remote IP","远端端口":"Remote port",
 "运行 min":"Uptime min","文件读 B":"File read B","文件写 B":"File write B","上传 B":"Upload B","下载 B":"Download B",
 "观测 min":"Minutes","平均 CPU %":"Mean CPU %","峰值 RAM MB":"Peak RAM MB","峰值 GPU %":"Peak GPU %","峰值 VRAM MB":"Peak VRAM MB",
 "观测时间":"Observed","工具 / 进程":"Tool / Process","依据":"Evidence","TCP 采样时间":"TCP time","远端 TCP":"Remote TCP","文件路径":"Path",
 "工具 / 整机网络":"Tool / Network","累计 MB":"Total MB","大小 MB":"Size MB","连续变动次数":"Changes","最近变动的文件":"Recent file",
 "超写入阈值暂停进程 15 秒":"Pause for 15s","MB/s · 连续 3 次报警":"MB/s · 3 samples"})


def read_config():
    try:
        return json.loads(CONFIG.read_text(encoding="utf-8"))
    except (OSError,ValueError):
        return {}


def theme(root):
    root.geometry("1260x820")
    root.minsize(1100,690)
    root.configure(bg="#0A101C")
    root.option_add("*Font","{Microsoft YaHei UI} 9")
    style = ttk.Style()
    style.theme_use("clam")
    style.configure(".",font=("Microsoft YaHei UI",9),background="#0A101C",foreground="#DFE9F7")
    style.configure("Treeview",rowheight=41,background="#101929",fieldbackground="#101929",borderwidth=0)
    style.configure("Treeview.Heading",background="#1A283C",padding=10,borderwidth=0)
    style.map("Treeview",background=[("selected","#22445C")],foreground=[("selected","#98EBFF")])
    style.configure("TButton",lightcolor="#2A3C55",darkcolor="#2A3C55",background="#1A2A41",bordercolor="#30425B",padding=6)
    style.map("TButton",background=[("active","#223950")])
    style.layout("TNotebook.Tab",[])
    style.configure("TNotebook",borderwidth=0,background=BG,lightcolor=BG,darkcolor=BG,bordercolor=BG)
    style.layout("TNotebook",[("Notebook.client",{"sticky":"nswe","border":0})])
    style.configure("TEntry",fieldbackground=SURFACE,insertcolor=INK,bordercolor=EDGE)
    style.configure("TCombobox",fieldbackground=SURFACE,arrowcolor=INK)
    style.map("TCombobox",fieldbackground=[("readonly",SURFACE)])
    style.configure("Treeview",bordercolor=EDGE,lightcolor=EDGE,darkcolor=EDGE)
    style.map("Treeview.Heading",background=[("active","#223950")])
    style.configure("TScrollbar",lightcolor=EDGE,darkcolor=EDGE,bordercolor=BG,background="#2C405B",troughcolor=BG,arrowcolor=SUB,borderwidth=0)
    style.map("TCheckbutton",background=[("active","#19384C")])
    style.configure("TCheckbutton",indicatorbackground=SUB,indicatorforeground=BG)
    root.option_add("*TCombobox*Listbox.background",SURFACE)
    root.option_add("*TCombobox*Listbox.foreground",INK)


class Desktop:
    def __init__(self,g,tabs,nav):
        self.g = g
        self.tabs = tabs
        self.events = queue.Queue()
        self.cfg = read_config()
        self.en = self.cfg.get("language")=="en"
        self.tray = None
        self.g.write_limit.set(self.cfg.get("write","100"))
        self.g.upload_limit.set(self.cfg.get("up","10"))
        self.pages = {tabs.tab(t,"text"):tabs.nametowidget(t) for t in tabs.tabs()}
        for name in ("隐私保护","设置"):
            frame = ttk.Frame(tabs,padding=18)
            tabs.add(frame,text=name)
            self.pages[name] = frame
        self.privacy()
        self.preferences()
        self.align_tables(g.root)
        self.buttons = {}
        self.overview = Overview(tabs,self)
        tabs.add(self.overview,text="总览")
        self.pages["总览"]=self.overview
        self.groups = [
            ("总览","Overview","\ue80f",["总览"]),
            ("工具中心","Applications","\ue71d",["工具中心"]),
            ("资源监控","Performance","\ue9d9",["资源排行","进程 I/O","硬盘健康","资源历史","历史统计"]),
            ("网络活动","Network","\ue774",["网络连接","流量核算"]),
            ("访问审计","Audit","\ue8a5",["审计时间线","文件访问","任务日志"]),
            ("隐私保护","Privacy","\ue72e",["隐私保护"]),
            ("存储管理","Storage","\ue8b7",["空间分析","缓存清理"]),
            ("报警记录","Alerts","\uea8f",["报警记录"]),
            ("设置","Settings","\ue713",["设置"])]
        for i,(name,english,icon,children) in enumerate(self.groups):
            if i in (0,4,8):
                section = (["MONITOR","MANAGE","SYSTEM"] if self.en else ["监测","管理","系统"])[(0,4,8).index(i)]
                tk.Label(nav,text=section,bg="#101929",fg="#8395B2",anchor="w",padx=26,font=("Microsoft YaHei UI",9)).pack(fill="x",pady=(16,6))
            line=tk.Frame(nav,bg="#101929",cursor="hand2")
            line.pack(fill="x",padx=13,pady=2)
            glyph=tk.Label(line,text=icon,font=("Segoe Fluent Icons",13),padx=12,pady=10)
            glyph.pack(side="left")
            label=tk.Label(line,text=english if self.en else name,font=("Microsoft YaHei UI",11),anchor="w")
            label.pack(side="left",fill="both",expand=True)
            self.buttons[name]=line
            for widget in (line,glyph,label):
                widget.bind("<Button-1>",lambda event,n=children[0]:self.select(n))
                widget.bind("<Enter>",lambda event,n=name:self.highlight(n,True))
                widget.bind("<Leave>",lambda event,n=name:self.highlight(n,False))
        self.select("总览")
        if self.en:
            self.translate(g.root)
        g.root.after(500,self.poll)

    def highlight(self,name,hover):
        chosen = self.selected==name
        color = "#19384C" if chosen else "#17273B" if hover else "#101929"
        row = self.buttons[name]
        row.configure(bg=color)
        for widget in row.winfo_children():
            widget.configure(bg=color,fg=ACCENT if chosen else INK if hover else SUB)

    def select(self,name):
        if name=="隐私保护":
            for child in self.pages[name].winfo_children():
                child.destroy()
            self.privacy()
        self.tabs.select(self.pages[name])
        group,english,_,children = next(row for row in self.groups if name in row[3])
        self.selected=group
        self.g.banner.configure(text=english if self.en else ("监测总览" if group=="总览" else group))
        for key in self.buttons:
            self.highlight(key,False)
        links=self.g.links
        for child in links.winfo_children():
            child.destroy()
        links.pack_forget()
        if len(children)>1:
            links.pack(fill="x",before=self.tabs,padx=28,pady=(0,15))
            for page in children:
                active=page==name
                btn=tk.Label(links,text=PAGES[page] if self.en else page,padx=16,pady=7,cursor="hand2",
                             bg="#1B4158" if active else "#101929",fg=ACCENT if active else SUB)
                btn.pack(side="left",padx=(0,6))
                btn.bind("<Button-1>",lambda e,n=page:self.select(n))
        if name=="总览":
            self.g.root.after_idle(self.overview.paint)

    def align_tables(self,widget):
        if isinstance(widget,ttk.Treeview):
            for column in widget["columns"]:
                align = "w" if column in ("工具","发现依据","目录","路径","设备信息","详情","文件路径","工具 / 进程","最近变动的文件","工具 / 整机网络") else "center"
                widget.heading(column,anchor=align)
                widget.column(column,anchor=align)
        for child in widget.winfo_children():
            self.align_tables(child)

    def translate(self,widget):
        if isinstance(widget,ttk.Treeview):
            for col in widget["columns"]:
                widget.heading(col,text=WORDS.get(col,col))
        elif isinstance(widget,(ttk.Button,ttk.Label,ttk.Checkbutton)):
            text = str(widget.cget("text")).strip()
            if text in WORDS:
                widget.configure(text=WORDS[text])
        for child in widget.winfo_children():
            self.translate(child)

    def privacy(self):
        pane = self.pages["隐私保护"]
        home = Path.home()
        local = Path(os.environ["LOCALAPPDATA"])
        paths = {"Chrome":local/"Google/Chrome/User Data","Microsoft Edge":local/"Microsoft/Edge/User Data",
                 "WeChat":home/"Documents/WeChat Files","Weixin":home/"Documents/xwechat_files",
                 "QQ":home/"Documents/Tencent Files","SSH":home/".ssh","AWS":home/".aws",
                 "Azure":home/".azure","Desktop":home/"Desktop","Pictures":home/"Pictures",
                 "Videos":home/"Videos","Documents":home/"Documents"}
        ttk.Label(pane,text="Sensitive folders" if self.en else "敏感目录提醒",font=("Microsoft YaHei UI",15,"bold")).pack(anchor="w")
        ttk.Label(pane,text="Alerts only. Choose other paths under File access." if self.en else "命中时提醒。自定义或重定向的目录可在文件访问页添加。").pack(anchor="w",pady=8)
        self.presets={name:str(path) for name,path in paths.items()}
        grid=tk.Frame(pane,bg=BG)
        grid.pack(fill="both",expand=True,pady=8)
        grid.columnconfigure((0,1),weight=1,uniform="tiles")
        for index,(title,path) in enumerate(paths.items()):
            tile=tk.Frame(grid,bg=SURFACE,padx=16,pady=10)
            tile.grid(row=index//2,column=index%2,sticky="ew",padx=4,pady=4)
            control=tk.Canvas(tile,width=40,height=22,bg=SURFACE,highlightthickness=0,cursor="hand2",takefocus=True)
            control.pack(side="right")
            tk.Label(tile,text=title,bg=SURFACE,fg=INK,font=("Segoe UI",11,"bold")).pack(anchor="w")
            tk.Label(tile,text=str(path).replace(str(home),"~"),bg=SURFACE,fg=SUB,font=("Segoe UI",9)).pack(anchor="w")
            def draw(c=control,p=str(path)):
                enabled=p in self.g.access.rules["sensitive"]
                c.delete("all")
                c.create_line(11,11,29,11,width=20,fill=ACCENT if enabled else "#3D5069",capstyle="round")
                cx=29 if enabled else 11
                c.create_oval(cx-7,4,cx+7,18,outline="",fill=BG if enabled else INK)
            def toggle(event,p=str(path),redraw=draw):
                rules=self.g.access.rules["sensitive"]
                if p in rules:
                    rules.remove(p)
                else:
                    rules.append(p)
                self.g.access.save()
                redraw()
            control.bind("<Button-1>",toggle)
            control.bind("<space>",toggle)
            draw()

    def preferences(self):
        pane = self.pages["设置"]
        ttk.Label(pane,text="AI Guard   /   Windows",font=("Segoe UI",17,"bold")).pack(anchor="w",pady=10)
        settings = ttk.Frame(pane,padding=(0,12))
        settings.pack(fill="x")
        for label,var in [("单进程写入",self.g.write_limit),("整机上传",self.g.upload_limit)]:
            ttk.Label(settings,text=label).pack(side="left",padx=5)
            ttk.Entry(settings,textvariable=var,width=8).pack(side="left")
        ttk.Label(settings,text=" MB/s · 连续 3 次报警").pack(side="left")
        ttk.Checkbutton(pane,text="超写入阈值暂停进程 15 秒",variable=self.g.auto,command=self.g.confirm).pack(anchor="w",pady=6)
        ttk.Button(pane,text="立即恢复",command=self.g.resume).pack(anchor="w",pady=6)
        ttk.Button(pane,text="导出 CSV",command=self.g.export).pack(anchor="w",pady=8)
        self.language = ttk.Combobox(pane,values=["简体中文","English"],state="readonly")
        self.language.current(int(self.en))
        self.language.pack(anchor="w")
        self.boot = tk.BooleanVar()
        try:
            with winreg.OpenKey(winreg.HKEY_CURRENT_USER,RUN) as key:
                self.boot.set(bool(winreg.QueryValueEx(key,"AIGuardDesktop")[0]))
        except OSError:
            pass
        ttk.Checkbutton(pane,text="Launch at login" if self.en else "登录 Windows 时启动",variable=self.boot,command=self.autostart).pack(anchor="w",pady=14)
        ttk.Button(pane,text="Save thresholds and language (restart)" if self.en else "保存报警阈值与语言（语言重启后生效）",command=self.save).pack(anchor="w")
        ttk.Button(pane,text="Minimize to tray" if self.en else "隐藏到系统托盘",command=self.hide).pack(anchor="w",pady=15)
        ttk.Label(pane,text="90 days of totals · 2,000 alerts" if self.en else "保留最近 90 天累计统计及 2,000 条报警。自动暂停每次启动默认关闭。").pack(anchor="w")

    def save(self):
        config = dict(self.cfg,language="en" if self.language.current() else "zh",write=self.g.write_limit.get(),up=self.g.upload_limit.get())
        tmp = CONFIG.with_suffix(".tmp")
        tmp.write_text(json.dumps(config),encoding="utf-8")
        tmp.replace(CONFIG)
        messagebox.showinfo("AI Guard","Saved" if self.en else "已保存")

    def autostart(self):
        command = [sys.executable] if getattr(sys,"frozen",False) else [str(Path(sys.executable).with_name("pythonw.exe")),str(ROOT/"shell_ui.py")]
        try:
            with winreg.CreateKey(winreg.HKEY_CURRENT_USER,RUN) as key:
                if self.boot.get():
                    winreg.SetValueEx(key,"AIGuardDesktop",0,winreg.REG_SZ,subprocess.list2cmdline(command))
                else:
                    winreg.DeleteValue(key,"AIGuardDesktop")
        except OSError as exc:
            self.boot.set(not self.boot.get())
            messagebox.showerror("AI Guard",str(exc))

    def hide(self):
        if not self.tray:
            image = Image.new("RGB",(64,64),"#132a43")
            ImageDraw.Draw(image).polygon([(32,6),(55,15),(49,45),(32,58),(15,45),(9,15)],fill="#4be6c6")
            menu = pystray.Menu(pystray.MenuItem("Open AI Guard",lambda:self.events.put("open"),default=True),
                                pystray.MenuItem("Exit",lambda:self.events.put("exit")))
            self.tray = pystray.Icon("AI Guard",image,"AI Guard",menu)
            self.tray.run_detached()
        self.g.root.withdraw()

    def poll(self):
        if not self.events.empty():
            if self.events.get()=="exit":
                self.g.close()
                return
            if getattr(self.g,"shell",None) and self.g.shell.hidden:
                self.g.shell.hidden=False
                self.g.shell.send("show")
            else:
                self.g.root.deiconify()
            self.g.root.lift()
        self.g.root.after(500,self.poll)

