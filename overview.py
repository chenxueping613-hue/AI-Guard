"""Responsive overview drawn from live samples only."""
import time
import math
import tkinter as tk
from collections import deque
from functools import lru_cache
from PIL import Image, ImageDraw, ImageFont, ImageTk

BG = "#0A101C"
SURFACE = "#111C2D"
EDGE = "#26374D"
INK = "#F0F6FF"
SUB = "#99ABC3"
ACCENT = "#63DCFF"
COLORS = [ACCENT,"#A79AFF","#FFB276","#59E7BF"]
PALE = ["#183C52","#2B2B4B","#3D2F29","#173C39"]
S = 2


@lru_cache(maxsize=60)
def font(size,bold=False,icon=False):
    name = "SegoeIcons.ttf" if icon else ("msyhbd.ttc" if bold else "msyh.ttc")
    return ImageFont.truetype(name,size*S)


def coords(*values):
    return tuple(round(x*S) for x in values)


class Overview(tk.Canvas):
    def __init__(self,parent,desktop):
        super().__init__(parent,bg=BG,highlightthickness=0)
        self.desktop = desktop
        self.en = desktop.en
        self.samples = deque(maxlen=120)
        self.index = 0
        self.tools = []
        self.bind("<Configure>",self.resize)
        self.bind("<Button-1>",self.click)
        self.bind("<Motion>",lambda e:self.configure(cursor="hand2" if self.target(e.x,e.y) is not None else ""))
        self.pending = None

    def resize(self,event):
        if self.pending:
            self.after_cancel(self.pending)
        self.pending = self.after(90,self.paint)

    def target(self,x,y):
        w,h = self.winfo_width(),self.winfo_height()
        if y < 92:
            return min(3,int(x*4/w))
        if y > self.split(h)+10:
            return 4
        return None

    def split(self,h):
        return int(h*.63)

    def click(self,event):
        target = self.target(event.x,event.y)
        if target==4:
            self.desktop.select("工具中心")
        elif target is not None:
            self.index = target
            self.paint()

    def record(self,write,upload,download,disk):
        self.samples.append((time.time(),(write,disk,upload,download)))
        self.tools = sorted([(n,v) for n,v in self.desktop.g.manager.stats.items() if v[0]],
                            key=lambda item:item[1][2],reverse=True)
        if self.winfo_ismapped():
            self.paint()

    def text(self,x,y,value,size=14,color=INK,bold=False,anchor="lm",icon=False):
        self.pen.text(coords(x,y),str(value),font=font(size,bold,icon),fill=color,anchor=anchor)

    def box(self,x,y,w,h,r=15,fill=SURFACE,edge=None):
        self.pen.rounded_rectangle(coords(x,y,x+w,y+h),r*S,fill,outline=edge,width=S)

    def paint(self):
        self.pending = None
        w,h = self.winfo_width(),self.winfo_height()
        if w<600 or h<400 or not self.winfo_ismapped():
            return
        image = Image.new("RGB",(w*S,h*S),BG)
        self.pen = ImageDraw.Draw(image)
        labels = ["AI write I/O","Disk write","Upload","Download"] if self.en else ["AI 进程写入","整机磁盘写入","整机上传","整机下载"]
        color = COLORS[self.index]
        split = self.split(h)
        self.box(0,0,w-1,split,18,SURFACE,EDGE)
        for i,label in enumerate(labels):
            x = w*i/4
            if i==self.index:
                self.box(x+8,8,w/4-16,79,12,PALE[i])
            self.pen.ellipse(coords(x+24,25,x+31,32),COLORS[i])
            self.text(x+40,28,label,14,INK if self.index==i else SUB)
            value = self.samples[-1][1][i] if self.samples else None
            shown = "—" if value is None else f"{value:,.2f}"
            self.text(x+23,61,shown,24,INK,True)
            self.text(x+w/4-25,64,"MB/s",12,SUB,anchor="rm")
        self.pen.line(coords(16,96,w-16,96),EDGE,2)
        values = [(stamp,v[self.index]) for stamp,v in self.samples if v[self.index] is not None]
        peak = max((value for _,value in values),default=0)
        current = values[-1][1] if values else None
        ratio = (current or 0)/(peak or 1)
        cx,cy = w*.183,(split+96)/2+5
        radius = min(w*.138,(split-100)*.422)
        for i in range(91):
            angle = math.radians(126+i*3.2)
            dx,dy = math.cos(angle),math.sin(angle)
            start = radius-(16 if i%5==0 else 10)
            self.pen.line(coords(cx+dx*start,cy+dy*start,cx+dx*radius,cy+dy*radius),
                          color if i<=90*ratio and ratio else "#374B65",S*2)
        r = radius-24
        self.pen.arc(coords(cx-r,cy-r,cx+r,cy+r),126,414,"#334659",2)
        if ratio:
            self.pen.arc(coords(cx-r,cy-r,cx+r,cy+r),126,126+288*ratio,color,4)
        self.text(cx,cy-36,labels[self.index],14,SUB,anchor="mm")
        number = "—" if current is None else f"{current:.2f}"
        self.text(cx,cy+2,number,min(40,int((radius-24)*2/max(3,len(number)*.61))),INK,True,"mm")
        self.text(cx,cy+39,"MB/s",13,color,True,"mm")
        self.text(cx,cy+radius*.81,("Peak  " if self.en else "窗口峰值  ")+f"{peak:.2f}",13,SUB,anchor="mm")
        left,right = w*.403,w-34
        top,bottom = 169,split-49
        self.text(left-38,130,"Live activity" if self.en else "实时趋势",16,INK,True)
        if values:
            duration=values[-1][0]-values[0][0]
            self.text(right,131,f"{duration:.0f} s    /    {len(values)} samples" if self.en else f"近 {duration:.0f} 秒   ·   {len(values)} 次采样",13,SUB,anchor="rm")
        limit = max(peak*1.2,.01)
        for j in range(5):
            y=bottom-(bottom-top)*j/4
            self.text(left-12,y,f"{limit*j/4:.3g}",11,SUB,anchor="rm")
            self.pen.line(coords(left,y,right,y),EDGE,2)
        if values:
            points=[(left+(right-left)*(stamp-values[0][0])/max(.01,duration),bottom-(bottom-top)*value/limit) for stamp,value in values]
            if len(points)>1:
                from PIL import ImageChops, ImageFilter
                polygon=[coords(x,y) for x,y in points]
                mask=Image.new("L",image.size)
                ImageDraw.Draw(mask).polygon(polygon+[coords(right,bottom),coords(left,bottom)],fill=255)
                ramp=Image.new("L",(1,image.height))
                for y in range(top*S,bottom*S):
                    ramp.putpixel((0,y),int(110*(bottom-y/S)/(bottom-top)))
                image.paste(color,(0,0,*image.size),ImageChops.multiply(mask,ramp.resize(image.size)))
                glow=Image.new("L",image.size)
                ImageDraw.Draw(glow).line(polygon,fill=95,width=10)
                image.paste(color,(0,0,*image.size),glow.filter(ImageFilter.GaussianBlur(9)))
                self.pen.line(polygon,fill=color,width=4,joint="curve")
            x,y=points[-1]
            self.pen.ellipse(coords(x-6,y-6,x+6,y+6),color)
            self.pen.ellipse(coords(x-3,y-3,x+3,y+3),INK)
            ticks=min(5,len(points))
            for j in range(ticks):
                f=j/max(1,ticks-1)
                self.text(left+(right-left)*f,bottom+22,time.strftime("%H:%M:%S",time.localtime(values[0][0]+duration*f)),11,SUB,anchor="mm")
        y=split+19
        self.box(0,y,w-1,h-y-1,16,SURFACE,EDGE)
        self.text(24,y+30,"Running apps" if self.en else "活跃工具",17,INK,True)
        self.text(w-24,y+30,"All tools   ›" if self.en else "查看全部   ›",14,ACCENT,anchor="rm")
        positions = [24,w*.32,w*.49,w*.66,w*.81,w-26]
        columns = ["Application","Processes","Read MB/s","Write MB/s","TCP","Open files"] if self.en else ["工具名称","进程","读取 MB/s","写入 MB/s","TCP 连接","打开文件"]
        for i,label in enumerate(columns):
            self.text(positions[i],y+69,label,13,SUB,anchor="rm" if i else "lm")
        self.pen.line(coords(24,y+88,w-24,y+88),EDGE,2)
        if not self.tools:
            self.text(w/2,y+124,"No running tools" if self.en else "暂未发现正在运行的工具",14,SUB,anchor="mm")
        for j,(name,stats) in enumerate(self.tools):
            row = y+118+j*53
            if row+18>h:
                break
            self.box(23,row-16,32,32,10,PALE[j%4])
            self.text(39,row,{"Codex":"‹›","ChatGPT":"G"}.get(name,name[0].upper()),16,COLORS[j%4],True,"mm")
            self.text(67,row,name[:18],14,INK,True)
            data=[stats[0],f"{stats[1]:.3f}",f"{stats[2]:.3f}",stats[3],sum(r[0]==name for r in self.desktop.g.access.live) if self.desktop.g.access.live else "—"]
            for i,value in enumerate(data,1):
                self.text(positions[i],row,value,15,ACCENT if i==3 else INK,anchor="rm")
        self.photo=ImageTk.PhotoImage(image.resize((w,h),Image.Resampling.LANCZOS))
        self.delete("all")
        self.create_image(0,0,image=self.photo,anchor="nw")

