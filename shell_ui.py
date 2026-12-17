"""Desktop shell. The renderer receives local snapshots over private pipes."""
import json
from pathlib import Path
import queue
import subprocess
import sys
import threading
import time


def render():
    import webview
    folder = Path(__file__).resolve().parent
    html = (folder/"panel.html").read_text(encoding="utf8")
    html = html.replace("/*STYLE*/",(folder/"panel.css").read_text(encoding="utf8") + (folder/"radar.css").read_text(encoding="utf8"))
    html = html.replace("/*CODE*/",(folder/"panel.js").read_text(encoding="utf8") + (folder/"radar.js").read_text(encoding="utf8"))

    from base64 import b64encode
    assets = folder/"assets"
    for face in ("italic","normal"):
        font = assets / f"barlow-condensed-latin-700-{face}.woff2"
        html = html.replace("FONT_"+face,b64encode(font.read_bytes()).decode("ascii"))
    html = html.replace("/*VENDOR*/",(assets/"visuals.js").read_text(encoding="utf8"))

    def command(action, arg=None):
        if action == "minimize":
            window.minimize()
        elif action == "close":
            window.destroy()
        elif action == "maximize":
            if window.width >= webview.screens[0].width-16:
                window.restore()
            else:
                window.maximize()
        else:
            print(json.dumps([action,arg]),flush=True)

    def listen():
        window.events.loaded.wait()
        for message in sys.stdin:
            if message.strip() == "show":
                window.show()
            elif message.strip() == "hide":
                window.hide()
            else:
                window.evaluate_js("window.refresh("+message.strip()+")")
        window.destroy()

    window=webview.create_window("AI Guard",html=html,width=1380,height=900,min_size=(1050,710),
                                 background_color="#101110",frameless=True,easy_drag=False,shadow=True)
    window.expose(command)
    threading.Thread(target=listen,daemon=True).start()
    webview.start(gui="edgechromium",private_mode=True)


class Shell:
    def __init__(self,g):
        self.g=g
        g.shell=self
        self.page="总览"
        self.inbox=queue.Queue()
        self.pending=False
        self.hidden=False
        cmd = [sys.executable] if getattr(sys, "frozen", False) else [sys.executable, "-B", __file__]
        self.child=subprocess.Popen(cmd + ["--render"],stdin=subprocess.PIPE,
                                    stdout=subprocess.PIPE,text=True,encoding="ascii",
                                    creationflags=subprocess.CREATE_NO_WINDOW)
        threading.Thread(target=self.receive,daemon=True).start()
        from operations import Operations,PAGES
        self.extras=PAGES
        self.ops=Operations(self)
        self.controls={}
        self.tables={}
        from tkinter import ttk
        def visit(page,widget):
            if isinstance(widget,ttk.Treeview):
                self.tables[page]=widget
            if isinstance(widget,ttk.Button):
                self.controls[page,str(widget.cget("text"))]=widget
            for child in widget.winfo_children():
                visit(page,child)
        for name,frame in g.desktop.pages.items():
            visit(name,frame)
        g.root.after(100,self.poll)

    def receive(self):
        for line in self.child.stdout:
            try:
                self.inbox.put(json.loads(line))
            except ValueError:
                continue

    def send(self,data):
        self.child.stdin.write(data+"\n")
        self.child.stdin.flush()

    def act(self,action,arg):
        g=self.g
        if action=="page" and (arg in g.desktop.pages or arg in self.extras or arg=="活动雷达"):
            if self.page!=arg:
                self.ops.selection=None
                self.ops.notice=""
            self.page=arg
        elif action=="select" and self.page in self.extras:
            if arg in {row[0] for row in self.ops.table(self.page)["rows"]}:
                self.ops.selection=arg
                self.ops.diff=""
        elif action=="button" and self.page in self.extras:
            self.ops.perform(self.page,arg)
        elif action=="button" and (self.page,arg) in self.controls:
            self.controls[self.page,arg].invoke()
        elif action=="rule" and self.page=="隐私保护":
            path=list(g.desktop.presets.values())[int(arg)]
            sensitive=g.access.rules["sensitive"]
            if path in sensitive:
                sensitive.remove(path)
            else:
                sensitive.append(path)
            g.access.save()
        elif action=="check" and self.page=="缓存清理":
            c=g.cleaner
            if not c.running and arg in c.tree.get_children():
                path=c.paths[int(arg)]
                if not c.items[path][2]:
                    c.selected.symmetric_difference_update({path})
                    c.tree.set(arg,"选择","☑" if path in c.selected else "☐")
                    c.update()
        elif action=="filter":
            g.timeline.filter.set(arg)
            g.timeline.redraw()
        elif action=="save":
            if all(str(v).isdigit() and 0<int(v)<10000000 for v in arg[:2]):
                g.write_limit.set(str(arg[0]))
                g.upload_limit.set(str(arg[1]))
                g.desktop.language.current(int(arg[2]))
                g.desktop.save()
        elif action=="auto":
            g.auto.set(not g.auto.get())
            g.confirm()
        elif action=="boot":
            g.desktop.boot.set(not g.desktop.boot.get())
            g.desktop.autostart()
        elif action=="configOut":
            self.ops.export_config()
        elif action=="configIn":
            self.ops.import_config()
        elif action=="mini":
            self.ops.mini()
        elif action=="tray":
            g.desktop.hide()
            self.hidden=True
            self.send("hide")
        elif action=="details" and self.page=="工具中心":
            from discovery import TOOLS
            from tkinter import messagebox
            messagebox.showinfo(arg,", ".join(exe for exe,label in TOOLS.items() if label==arg))
        self.pending=True

    def payload(self):
        g=self.g
        snapshots=list(g.desktop.overview.samples)
        data=dict(page=self.page,history=snapshots,stats=dict(g.manager.stats),files=len(g.access.live),
                  timeline=list(g.timeline.records)[:6],discovered=len(g.manager.view.get_children()),
                  alerts=len(g.events.get_children()),status=g.state.get(),audit=g.access.summary,
                  started=self.started,en=g.desktop.en,paused=len(g.paused),diskRead=getattr(g.resources,"disk_read",None))
        if self.page=="活动雷达":
            data["radar"] = list(g.radar.history)
        if self.page in self.extras:
            data.update(self.ops.table(self.page))
        if self.page in self.tables:
            table=self.tables[self.page]
            data["head"]=[table.heading(col,"text") for col in table["columns"]]
            data["rows"]=[[key,*table.item(key,"values")] for key in table.get_children()]
            data["actions"]=[action for page,action in self.controls if page==self.page]
            labels={"文件访问":g.access.info,"缓存清理":g.cleaner.info,"工具中心":g.manager.info,
                    "审计时间线":g.timeline.info,"流量核算":g.resources.note}
            data["note"]=str(labels[self.page].cget("text")) if self.page in labels else ""
        if self.page=="隐私保护":
            data["rules"]=[[n,p,p in g.access.rules["sensitive"]] for n,p in g.desktop.presets.items()]
        if self.page=="设置":
            data["configNote"]=self.ops.notice
            data["settings"]=[g.write_limit.get(),g.upload_limit.get(),g.auto.get(),g.desktop.boot.get()]
        return data

    def poll(self):
        g=self.g
        if self.child.poll() is not None:
            if self.child.returncode:
                g.root.deiconify()
            else:
                g.close()
            return
        try:
            if not hasattr(self,"started"):
                self.started=time.time()
                self.last=0
            while not self.inbox.empty():
                try:
                    self.act(*self.inbox.get())
                except Exception as error:
                    self.ops.notice=str(error)
                    self.pending=True
            self.ops.auto()
            if self.hidden and g.root.state()=="normal":
                g.root.withdraw()
                self.hidden=False
                self.send("show")
            if not self.hidden and (self.pending or time.monotonic()-self.last>=2):
                self.pending=False
                self.last=time.monotonic()
                try:
                    self.send(json.dumps(self.payload()))
                except (OSError,ValueError,RuntimeError) as error:
                    self.ops.notice=str(error)
                    self.g.state.set(str(error))
        finally:
            g.root.after(160,self.poll)


if __name__=="__main__":
    if "--collect" in sys.argv:
        from access import collect
        print(json.dumps(collect(*json.load(sys.stdin))))
    elif "--render" in sys.argv:
        render()
    else:
        import guard
        root=guard.tk.Tk()
        root.withdraw()
        engine=guard.Guard(root)
        shell=Shell(engine)
        root.mainloop()

