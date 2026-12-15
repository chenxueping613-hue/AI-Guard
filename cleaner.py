"""Preview known rebuildable cache directories before recycling."""
import os
import time
import stat
from pathlib import Path
from concurrent.futures import ThreadPoolExecutor
from tkinter import filedialog, messagebox, ttk
import psutil

AI = ("Antigravity", "Claude", "Codex", "Cursor", "Trae", "Trae CN", "ChatGPT",
      "Kiro", "Gemini", "Windsurf", "LM Studio", "Cherry Studio", "OpenCode")
CACHE = ("Cache", "Code Cache", "GPUCache", "DawnGraphiteCache", "DawnWebGPUCache",
         "GrShaderCache", "ShaderCache", "GPUPersistentCache")
BUILD = {"__pycache__", ".pytest_cache", ".ruff_cache", ".mypy_cache", ".parcel-cache"}
SKIP = {".git", ".svn", ".venv", "venv", ".codex", ".claude", ".gemini", "node_modules"}


def linked(path):
    return bool(path.lstat().st_file_attributes & stat.FILE_ATTRIBUTE_REPARSE_POINT)


def measure(path):
    if any(linked(p) for p in (path, *path.parents)) or not path.is_dir():
        raise ValueError("跳过链接")
    size = count = 0
    newest = path.stat().st_mtime_ns
    stack = [path]
    while stack:
        for item in stack.pop().iterdir():
            info = item.lstat()
            newest=max(newest,info.st_mtime_ns)
            if info.st_file_attributes & stat.FILE_ATTRIBUTE_REPARSE_POINT:
                raise ValueError("含链接")
            if stat.S_ISDIR(info.st_mode):
                stack.append(item)
            elif stat.S_ISREG(info.st_mode):
                size += info.st_size
                count += 1
    info = path.lstat()
    return size, count, info.st_ino, info.st_mtime_ns,newest


def candidates(all_apps, projects):
    roaming = Path(os.environ["APPDATA"])
    local = Path(os.environ["LOCALAPPDATA"])
    folders = {name:name for name in AI}
    folders.update({"千问办公":"QwenWorkCN","DeepSeek Harness":"@deepseek-ai/dsh-desktop",
                    "GitHub Copilot":"copilot-kit"})
    for name, folder in folders.items():
        for cache in CACHE:
            yield name, roaming/folder/cache
    for root in projects:
        for base, dirs, _ in os.walk(root):
            parent = Path(base)
            keep = []
            for name in dirs:
                path = parent/name
                try:
                    if linked(path):
                        continue
                except OSError:
                    continue
                if name in BUILD:
                    yield "项目构建", path
                elif name not in SKIP:
                    keep.append(name)
            dirs[:] = keep
    if all_apps:
        for name in ("Code","Discord","Slack","Notion","Obsidian","Teams","Spotify"):
            for cache in CACHE:
                yield name, roaming/name/cache
        for name, folder in (("chrome","Google/Chrome"),("msedge","Microsoft/Edge"),
                             ("brave","BraveSoftware/Brave-Browser")):
            root = local/folder/"User Data"
            for profile in [root/"Default", *root.glob("Profile *")]:
                for cache in CACHE:
                    yield name, profile/cache
        for profile in (local/"Mozilla/Firefox/Profiles").glob("*"):
            yield "firefox", profile/"cache2"
        for name, folder in (("pip","pip/Cache/http-v2"),("npm","npm-cache/_cacache"),
                             ("uv","uv/cache/simple-v15")):
            yield name, local/folder


def busy(tool):
    names = {Path(p.info["name"]).stem.lower() for p in psutil.process_iter(["name"]) if p.info["name"]}
    if tool == "项目构建":
        return False
    aliases = {"pip":{"python","pip3"}, "npm":{"node"}, "teams":{"ms-teams"},
               "千问办公":{"launcher","qwenworkcn","qwenwork"}, "github copilot":{"github"},
               "deepseek harness":{"dsh-desktop"}, "codex":{"chatgpt","codex-code-mode-host"},
               "trae":{"trae cn"}, "trae cn":{"trae"}}
    key = tool.lower()
    return bool(names & ({key} | aliases.get(key,set())))


def scan(all_apps, projects):
    results = {}
    skipped = 0
    for name, path in candidates(all_apps,projects):
        try:
            if path in results or not path.is_dir():
                continue
            data = measure(path)
            if data[1]:
                results[path] = (name,data,busy(name))
        except (ValueError,OSError):
            skipped += 1
    return results, skipped


def recycle(path):
    import pythoncom
    from win32com.shell import shell
    operation = pythoncom.CoCreateInstance(shell.CLSID_FileOperation, None,
                                          pythoncom.CLSCTX_INPROC_SERVER, shell.IID_IFileOperation)
    operation.SetOperationFlags(0x00080000 | 0x0040 | 0x00400000)
    item = shell.SHCreateItemFromParsingName(str(path), None, shell.IID_IShellItem)
    operation.DeleteItem(item)
    operation.PerformOperations()
    if operation.GetAnyOperationsAborted() or path.exists():
        raise OSError("操作取消或缓存已重建")


def clean(selected):
    import pythoncom
    pythoncom.CoInitialize()
    errors = []
    done = 0
    try:
        for path,(tool,data,_) in selected.items():
            try:
                if measure(path) != data or busy(tool):
                    raise ValueError("内容已变化或应用正在运行")
                recycle(path)
                done += 1
            except Exception as error:
                errors.append(f"{path} · {error}")
    finally:
        pythoncom.CoUninitialize()
    return done,errors


class Cleaner:
    def __init__(self,tabs):
        self.frame = ttk.Frame(tabs,padding=8)
        tabs.insert(0,self.frame,text=" 缓存清理 ")
        self.worker = ThreadPoolExecutor(max_workers=1)
        self.projects = set()
        self.items = {}
        self.selected = set()
        self.running = False
        self.extended = False
        bar = ttk.Frame(self.frame)
        bar.pack(fill="x")
        for label, action in [("扫描 AI 工作缓存",lambda:self.start(False)),("扫描全部缓存",lambda:self.start(True)),
                              ("添加项目",self.project),("清空项目列表",self.reset),("全选可清理项",self.select),
                              ("仅选 30 天未变动",self.aged),("取消勾选",self.clear),("移入回收站",self.remove)]:
            ttk.Button(bar,text=label,command=action).pack(side="left",padx=2)
        self.info = ttk.Label(self.frame,text="请选择扫描范围。全部缓存包含 AI、指定项目、常见应用、浏览器和开发工具。")
        self.info.pack(anchor="w",pady=8)
        self.detail = ttk.Label(self.frame,text="单击行勾选。项目缓存可能由人工或 AI 构建产生，请先停止项目构建。",wraplength=860)
        self.detail.pack(side="bottom",anchor="w",pady=6)
        columns = ("选择","来源","缓存","文件数","MB","状态","目录","未变动天数")
        self.tree = ttk.Treeview(self.frame,columns=columns,show="headings")
        for col,width in zip(columns,[56,112,150,70,86,90,570,112]):
            self.tree.heading(col,text=col)
            self.tree.column(col,width=width,stretch=False)
        for axis,side,fill in [("horizontal","bottom","x"),("vertical","right","y")]:
            scroll = ttk.Scrollbar(self.frame,orient=axis,command=getattr(self.tree,fill+"view"))
            scroll.pack(side=side,fill=fill)
            self.tree.configure(**{fill+"scrollcommand":scroll.set})
        self.tree.pack(fill="both",expand=True)
        self.tree.bind("<ButtonRelease-1>",self.toggle)

    def project(self):
        if self.running:
            return
        folder = filedialog.askdirectory()
        if folder:
            path = Path(folder)
            if path == Path(path.anchor) or path == Path.home() or linked(path):
                messagebox.showinfo("项目目录","请选择具体项目文件夹，跳过磁盘根目录、用户根目录和链接。")
                return
            self.projects.add(path)
            self.start(self.extended)

    def reset(self):
        if not self.running:
            self.projects.clear()
            self.start(self.extended)

    def wait(self,job,callback):
        if not job.done():
            self.frame.after(150,self.wait,job,callback)
            return
        self.running = False
        try:
            callback(job.result())
        except Exception as error:
            self.info.configure(text=f"操作失败 · {error}")

    def start(self,extended):
        if self.running:
            return
        self.extended = extended
        self.running = True
        self.selected.clear()
        self.tree.delete(*self.tree.get_children())
        self.info.configure(text="正在统计文件大小…")
        self.wait(self.worker.submit(scan,extended,self.projects),self.display)

    def display(self,result):
        self.items,self.skipped = result
        self.paths = sorted(self.items,key=lambda p:self.items[p][1][0],reverse=True)
        for i,path in enumerate(self.paths):
            name,data,locked = self.items[path]
            self.tree.insert("","end",iid=str(i),values=("—" if locked else "☐",name,path.name,data[1],
                             f"{data[0]/1e6:.2f}","运行中" if locked else "可选",str(path),max(0,int((time.time()-data[4]/1e9)/86400))))
        self.update()

    def update(self):
        total = sum(data[0] for _,data,_ in self.items.values())
        amount = sum(self.items[p][1][0] for p in self.selected)
        mode = "全部" if self.extended else "AI 工作"
        self.info.configure(text=f"{mode}缓存 · 项目 {len(self.projects)} 个 · 共 {total/1e6:.2f} MB · 勾选 {len(self.selected)} 项 {amount/1e6:.2f} MB · 跳过异常目录 {self.skipped}")

    def toggle(self,event):
        row = self.tree.identify_row(event.y)
        if self.running or not row:
            return
        path = self.paths[int(row)]
        self.detail.configure(text=str(path))
        if not self.items[path][2]:
            self.selected.symmetric_difference_update({path})
            self.tree.set(row,"选择","☑" if path in self.selected else "☐")
            self.update()

    def select(self,enabled=True):
        if self.running or not self.items:
            return
        self.selected.clear()
        for i,path in enumerate(self.paths):
            if not self.items[path][2]:
                if enabled:
                    self.selected.add(path)
                self.tree.set(str(i),"选择","☑" if enabled else "☐")
        self.update()

    def aged(self):
        if self.running or not self.items:
            return
        self.select(False)
        for i,path in enumerate(self.paths):
            _,info,locked=self.items[path]
            if not locked and time.time()-info[4]/1e9>=30*86400:
                self.selected.add(path)
                self.tree.set(str(i),"选择","☑")
        self.update()

    def clear(self):
        self.select(False)

    def remove(self):
        if self.running or not self.selected:
            return
        if not messagebox.askyesno("确认清理",self.info.cget("text")+"\n将勾选目录移入回收站？请先停止相关项目构建。",default="no"):
            return
        self.running = True
        self.info.configure(text="正在复核目录并移入回收站…")
        self.wait(self.worker.submit(clean,{p:self.items[p] for p in self.selected}),self.finished)

    def finished(self,result):
        done,errors = result
        messagebox.showinfo("操作结果",f"移入回收站 {done} 项，跳过或失败 {len(errors)} 项。\n"+"\n".join(errors[:5]))
        self.start(self.extended)
