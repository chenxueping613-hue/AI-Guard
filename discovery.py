"""Windows AI tool discovery. Rule imports are data only."""
from collections import Counter, defaultdict
from concurrent.futures import ThreadPoolExecutor
import json
from pathlib import Path
import re
import shutil
import sys
import subprocess
from tkinter import ttk, simpledialog, messagebox, filedialog
import urllib.request
import winreg


BUILTIN = {
    "ChatGPT":["chatgpt"], "Codex":["codex","codex-code-mode-host","codex-computer-use-swift","codex-windows-sandbox-service"],
    "Claude":["claude"], "Antigravity":["antigravity"], "Cursor":["cursor"],
    "Trae":["trae"], "Trae CN":["trae cn","traecn"], "Kiro":["kiro"], "Kiro CLI":["kiro-cli"],
    "Gemini":["gemini"], "Gemini CLI":["gemini-cli"], "DeepSeek Harness":["deepseek harness","dsh-desktop"],
    "千问办公":["qwenworkcn","qwenwork"], "GitHub Copilot":["github copilot"],
    "GitHub Copilot CLI":["copilot"], "Ollama":["ollama","ollama app"], "Windsurf":["windsurf"],
    "LM Studio":["lm studio"], "Cherry Studio":["cherry studio"], "OpenCode":["opencode"],
    "Qwen CLI":["qwen"], "Aider":["aider"], "语言服务（归属待核）":["language_server_windows_x64"]
}
COMMANDS = {"Codex":"codex","Gemini CLI":"gemini","Claude":"claude","Kiro CLI":"kiro-cli",
            "GitHub Copilot CLI":"copilot","Ollama":"ollama","OpenCode":"opencode","Aider":"aider","Qwen CLI":"qwen"}
RULE_FILE = Path(sys.executable if getattr(sys,"frozen",False) else __file__).resolve().with_name("custom-tools.json")
TOOLS = {exe:name for name,aliases in BUILTIN.items() for exe in aliases}
CUSTOM = {}
HOSTS = {"python","pythonw","node","powershell","pwsh","cmd","java","explorer","svchost","launcher","github"}
PACKAGES = {"OpenAI.Codex":"ChatGPT","Claude":"Claude","OpenAI.ChatGPT-Desktop":"ChatGPT"}


def validate(data):
    if not isinstance(data,dict) or not 1 <= len(data) <= 200:
        raise ValueError("请提供 1 到 200 条工具规则")
    result = {}
    used = {exe for aliases in BUILTIN.values() for exe in aliases} | HOSTS
    names = {name.casefold() for name in BUILTIN}
    for name,exe in data.items():
        if not isinstance(name,str) or not re.fullmatch(r"[\w][\w .+-]{0,59}",name) or name.casefold() in names:
            raise ValueError("重复或无效的工具名称")
        if not isinstance(exe,str) or not re.fullmatch(r"[\w][\w .+-]{0,90}",exe):
            raise ValueError("只允许单个进程文件名")
        exe = exe.lower().removesuffix(".exe")
        if exe in used:
            raise ValueError(f"进程已收录或属于通用宿主 · {exe}")
        result[name] = exe
        names.add(name.casefold())
        used.add(exe)
    return result


def register(data):
    CUSTOM.update(data)
    TOOLS.update({exe:name for name,exe in data.items()})


LOAD_ERROR = ""
if RULE_FILE.exists():
    try:
        register(validate(json.loads(RULE_FILE.read_text(encoding="utf-8"))))
    except (ValueError,OSError) as exc:
        LOAD_ERROR = str(exc)


def identify(proc, tools):
    stem = Path(proc.name()).stem.lower()
    if stem in tools:
        return tools[stem]
    if stem in ("github","launcher"):
        parent = Path(proc.exe()).parent.name.lower()
        return {("github","github copilot"):"GitHub Copilot",("launcher","qwenworkcn"):"千问办公"}.get((stem,parent))
    if stem in ("node","python","pythonw"):
        args = proc.cmdline()[1:4]
        for arg in args:
            script = arg.replace(chr(92),"/").lower()
            if script.startswith("-"):
                continue
            for marker,tool in (("/@google/gemini-cli/","Gemini CLI"),("/@anthropic-ai/claude-code/","Claude"),
                                ("/@openai/codex/","Codex"),("/@github/copilot/","GitHub Copilot CLI"),
                                ("/@qwen-code/qwen-code/","Qwen CLI"),("/aider/","Aider")):
                if marker in script:
                    return tool
            break


def registry():
    subkey = r"Software\Microsoft\Windows\CurrentVersion\Uninstall"
    for hive in (winreg.HKEY_LOCAL_MACHINE,winreg.HKEY_CURRENT_USER):
        for view in (winreg.KEY_WOW64_32KEY,winreg.KEY_WOW64_64KEY):
            try:
                with winreg.OpenKey(hive,subkey,0,winreg.KEY_READ | view) as root:
                    for index in range(winreg.QueryInfoKey(root)[0]):
                        try:
                            with winreg.OpenKey(root,winreg.EnumKey(root,index)) as key:
                                yield winreg.QueryValueEx(key,"DisplayName")[0]
                        except OSError:
                            continue
            except OSError:
                continue


def discover():
    from cleaner import scan
    sources = defaultdict(set)
    names = {name.casefold():name for name in (*BUILTIN,*CUSTOM)}
    for title in registry():
        name = re.sub(r"\s+(?:\(User\)|v?\d+\.\d+[\w.-]*)$","",title,flags=re.I).casefold()
        if name in names:
            sources[names[name]].add("注册表")
    warning = LOAD_ERROR
    try:
        script = "[Console]::OutputEncoding=[Text.Encoding]::UTF8; Get-AppxPackage | Select-Object -ExpandProperty Name"
        result = subprocess.run(["powershell.exe","-NoProfile","-Command",script],capture_output=True,
                                timeout=20,creationflags=subprocess.CREATE_NO_WINDOW,check=True)
        for package in result.stdout.decode("utf-8-sig").splitlines():
            if package in PACKAGES:
                sources[PACKAGES[package]].add("商店包")
    except (subprocess.SubprocessError,OSError,UnicodeError):
        warning = "商店包查询失败"
    for name,cmd in {**COMMANDS,**CUSTOM}.items():
        if any(shutil.which(cmd+suffix) for suffix in (".exe",".cmd",".ps1",".bat")):
            sources[name].add("PATH")
    for name in CUSTOM:
        sources[name].add("自定义")
    caches = Counter()
    for tool,data,_ in scan(False,[])[0].values():
        caches[tool] += data[0]
    return sources,caches,warning


def fetch(url):
    if not re.fullmatch(r"https://raw\.githubusercontent\.com/[\w.-]+/[\w.-]+/[\w./-]+\.json",url):
        raise ValueError("请输入 GitHub 原始 JSON 文件的 HTTPS 地址")
    with urllib.request.urlopen(url,timeout=12) as response:
        if not response.geturl().startswith("https://raw.githubusercontent.com/"):
            raise ValueError("下载地址已变化")
        raw = response.read(65537)
    if len(raw)>65536:
        raise ValueError("规则文件超过 64 KB")
    return json.loads(raw.decode("utf-8-sig"))


class Manager:
    def __init__(self,tabs):
        self.frame = ttk.Frame(tabs,padding=8)
        tabs.insert(0,self.frame,text="工具中心")
        tabs.select(self.frame)
        self.worker = ThreadPoolExecutor(max_workers=1)
        self.sources = {}
        self.caches = {}
        self.stats = {}
        self.warning = ""
        self.loading = False
        bar = ttk.Frame(self.frame)
        bar.pack(fill="x")
        for label,action in [("重新发现",self.refresh),("添加工具",self.add),("导入 JSON",self.load),("从 GitHub 更新",self.github)]:
            ttk.Button(bar,text=label,command=action).pack(side="left",padx=3)
        self.info = ttk.Label(self.frame)
        self.info.pack(anchor="w",pady=8)
        cols = ("工具","发现依据","进程数","读 MB/s","写 MB/s","TCP","缓存 MB","打开文件")
        self.view = ttk.Treeview(self.frame,columns=cols,show="headings")
        for col,width in zip(cols,[160,185,75,85,85,60,95,85]):
            self.view.heading(col,text=col)
            self.view.column(col,width=width)
        ttk.Label(self.frame,text="缓存为已识别目录的扫描值。打开文件含子进程抽样。双击工具查看规则与识别依据。").pack(side="bottom",anchor="w")
        scroll = ttk.Scrollbar(self.frame,command=self.view.yview)
        scroll.pack(side="right",fill="y")
        self.view.configure(yscrollcommand=scroll.set)
        self.view.pack(fill="both",expand=True)
        self.view.bind("<Double-1>",self.details)
        self.refresh()

    def details(self,event):
        name = self.view.identify_row(event.y)
        if name:
            aliases = ", ".join(exe for exe,label in TOOLS.items() if label==name)
            messagebox.showinfo(name,f"进程规则  {aliases}\n发现依据  {self.view.set(name,'发现依据')}")

    def wait(self,job,callback):
        if not job.done():
            self.frame.after(150,self.wait,job,callback)
            return
        self.loading = False
        try:
            callback(job.result())
        except Exception as exc:
            self.warning = str(exc)
            self.render()
            messagebox.showerror("工具发现",str(exc))

    def refresh(self):
        if not self.loading:
            self.loading = True
            self.info.configure(text="正在读取安装信息、命令入口和缓存大小…")
            self.wait(self.worker.submit(discover),self.loaded)

    def loaded(self,data):
        self.sources,self.caches,self.warning = data
        self.render()

    def update(self,rows,elapsed,tcp,files):
        stats = defaultdict(lambda:[0,0,0,0,0])
        for key,name,read,write in rows:
            stats[name][0]+=1
            stats[name][1]+=read/elapsed/1e6
            stats[name][2]+=write/elapsed/1e6
        for name in tcp:
            stats[name][3]+=1
        for row in files:
            stats[row[0]][4]+=1
        self.stats = stats
        self.render()

    def render(self):
        names = set(self.sources)|set(self.caches)|set(self.stats)
        for old in self.view.get_children():
            if old not in names:
                self.view.delete(old)
        for name in sorted(names):
            count,read,write,tcp,files = self.stats.get(name,[0]*5)
            evidence = sorted(self.sources.get(name,[]))
            if count:
                evidence.append("运行中")
            if not evidence:
                evidence.append("仅缓存" if not files else "文件抽样")
            size = f"{self.caches[name]/1e6:.2f}" if name in self.caches else "—"
            values = (name," · ".join(evidence),count,f"{read:.3f}",f"{write:.3f}",tcp,size,files)
            if self.view.exists(name):
                self.view.item(name,values=values)
            else:
                self.view.insert("","end",iid=name,values=values)
        if not self.loading:
            self.info.configure(text=f"发现或配置 {len(names)} 项   ·   运行中 {sum(v[0]>0 for v in self.stats.values())} 项   {self.warning}")

    def add(self):
        path = filedialog.askopenfilename(filetypes=[("Windows 应用","*.exe")])
        if path:
            name = simpledialog.askstring("添加工具","显示名称",initialvalue=Path(path).stem)
            if name:
                self.preview({name:Path(path).name})

    def load(self):
        path = filedialog.askopenfilename(filetypes=[("JSON","*.json")])
        if path:
            try:
                self.preview(json.loads(Path(path).read_text(encoding="utf-8-sig")))
            except (ValueError,OSError) as exc:
                messagebox.showerror("导入失败",str(exc))

    def github(self):
        if self.loading:
            return
        url = simpledialog.askstring("GitHub 规则库","输入 raw.githubusercontent.com 上的 JSON 文件地址")
        if url:
            self.loading = True
            self.info.configure(text="正在下载规则…")
            self.wait(self.worker.submit(fetch,url),self.preview)

    def preview(self,data):
        self.render()
        try:
            checked = validate(data)
            new = {k:v for k,v in checked.items() if CUSTOM.get(k)!=v}
            merged = validate({**CUSTOM,**new})
        except ValueError as exc:
            messagebox.showerror("规则无效",str(exc))
            return
        if not new:
            messagebox.showinfo("规则","当前已包含这些规则")
            return
        lines = [f"{k}   →   {v}.exe" for k,v in new.items()]
        for start in range(0,len(lines),15):
            if not messagebox.askyesno("确认全部页面后保存","\n".join(lines[start:start+15]),default="no"):
                return
        temporary = RULE_FILE.with_suffix(".tmp")
        temporary.write_text(json.dumps(merged,ensure_ascii=False,indent=2),encoding="utf-8")
        temporary.replace(RULE_FILE)
        for key in CUSTOM.values():
            TOOLS.pop(key,None)
        register(merged)
        self.refresh()
