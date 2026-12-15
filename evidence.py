"""Per-connection counters, project notifications and recorded I/O evidence."""

from collections import defaultdict, deque, Counter
import csv
import ctypes as ct
from datetime import datetime
import ipaddress
import os
from pathlib import Path
import re
import socket
import time

import psutil
from watchdog.events import FileSystemEventHandler
from watchdog.observers import Observer
from access import classify
from discovery import TOOLS
from vault import SKIP


class TcpData(ct.Structure):
    _fields_ = [
        (name, ct.c_uint64)
        for name in (
            "sent",
            "segments_out",
            "received",
            "segments_in",
            "out",
            "incoming",
        )
    ]
    _fields_ += [
        (name, ct.c_uint32) for name in ("errors", "reason", "una", "next", "maximum")
    ]
    _fields_ += [
        ("acked", ct.c_uint64),
        ("rcv_next", ct.c_uint32),
        ("rcv_total", ct.c_uint64),
    ]


def tcp_data(connection, enable=False):
    if connection.family != socket.AF_INET:
        return None
    local, remote = connection.laddr, connection.raddr

    def address(ip):
        return int.from_bytes(socket.inet_aton(ip), "little")

    row = (ct.c_uint32 * 5)(
        5,
        address(local.ip),
        socket.htons(local.port),
        address(remote.ip),
        socket.htons(remote.port),
    )
    enabled = ct.c_ubyte()
    stats = TcpData()
    status = ct.windll.iphlpapi.GetPerTcpConnectionEStats(
        ct.byref(row),
        1,
        ct.byref(enabled),
        0,
        1,
        None,
        0,
        0,
        ct.byref(stats),
        0,
        ct.sizeof(stats),
    )
    if enable and not enabled.value:
        enabled.value = 1
        ct.windll.iphlpapi.SetPerTcpConnectionEStats(
            ct.byref(row), 1, ct.byref(enabled), 0, 1, 0, 0
        )
        return None
    if status or not enabled.value:
        return None
    return stats.sent, stats.received


def family(roots):
    """Assign each descendant to its nearest matched ancestor, excluding this monitor."""
    entries = {}
    for proc in psutil.process_iter():
        try:
            entries[proc.pid] = (proc.ppid(), proc.create_time(), proc.name())
        except psutil.Error:
            continue
    found = {}
    for pid, (parent, born, exe) in entries.items():
        chain = []
        node = pid
        while node in entries and node not in chain and node != os.getpid():
            ppid, stamp, _ = entries[node]
            if (node, stamp) in roots:
                found[pid] = (roots[node, stamp][0], exe, parent, born, len(chain))
                break
            if ppid in entries and entries[ppid][1] > stamp:
                break
            chain.append(node)
            node = ppid
    return found


class Watcher(FileSystemEventHandler):
    def __init__(self):
        self.events = deque(maxlen=4000)
        self.observer = None
        self.root = None
        self.dropped = 0

    def start(self, root):
        self.stop()
        self.root = root
        observer = Observer()
        observer.schedule(self, str(root), recursive=True)
        observer.start()
        self.observer = observer

    def stop(self):
        if self.observer:
            self.observer.stop()
            self.observer.join(timeout=3)
            self.observer = None
        self.events.clear()

    def on_any_event(self, event):
        if event.is_directory or event.event_type not in (
            "created",
            "deleted",
            "modified",
            "moved",
        ):
            return
        path = Path(event.dest_path or event.src_path)
        if not path.is_relative_to(self.root) or SKIP.intersection(
            s.lower() for s in path.relative_to(self.root).parts
        ):
            return
        if len(self.events) == self.events.maxlen:
            self.dropped += 1
        self.events.append((time.time(), event.event_type, str(path), event.src_path))


def traces(path, rules):
    with open(path, "rb") as stream:
        encoding = (
            "utf-16" if stream.read(2) in (b"\xff\xfe", b"\xfe\xff") else "utf-8-sig"
        )
    operations = {
        "WriteFile": "写入",
        "ReadFile": "读取",
        "SetDispositionInformationFile": "标记删除",
        "SetRenameInformationFile": "重命名",
        "QueryDirectory": "目录枚举",
        "CreateFile": "打开或创建",
    }
    results = deque(maxlen=4000)
    recent = {}
    risks = deque(maxlen=500)
    by_file = Counter()
    with open(path, encoding=encoding, newline="") as stream:
        rows = csv.DictReader(stream)
        if not {
            "Time of Day",
            "Process Name",
            "PID",
            "Operation",
            "Result",
            "Path",
            "Detail",
        }.issubset(rows.fieldnames or []):
            raise ValueError(
                "需要 Procmon 默认英文 CSV，含 Time of Day、PID、Operation、Detail 等列"
            )
        for row in rows:
            name = TOOLS.get(Path(row["Process Name"] or "").stem.lower())
            if not name or row["Result"] not in ("SUCCESS", ""):
                continue
            pid = row["PID"]
            key = name, pid
            op = row["Operation"]
            stamp = row["Time of Day"]
            file = row["Path"]
            detail = row["Detail"] or ""
            match = re.search(r"Length:\s*([0-9]+(?:,[0-9]{3})*)", detail)
            amount = int(match[1].replace(",", "")) if match else None
            clock = re.search(r"(\d{1,2}):(\d\d):(\d\d)", stamp)
            sec = (
                sum(int(v) * unit for v, unit in zip(clock.groups(), (3600, 60, 1)))
                if clock
                else None
            )
            if op in ("TCP Send", "UDP Send") and key in recent and sec is not None:
                then, source = recent[key]
                if 0 <= sec - then <= 30 and amount:
                    risks.appendleft(
                        (
                            stamp,
                            name,
                            pid,
                            "敏感读取后发送",
                            source,
                            f"{amount} B · {file}",
                        )
                    )
                continue
            if op not in operations:
                continue
            if op == "SetDispositionInformationFile" and "Delete: False" in detail:
                continue
            label = operations[op]
            if op == "CreateFile" and "OpenResult: Created" in detail:
                label = "新建"
            if (
                op == "ReadFile"
                and classify(file, rules) == "敏感目录"
                and sec is not None
            ):
                recent[key] = sec, file
            if op == "WriteFile":
                by_file[key, file] += 1
                if by_file[key, file] == 100:
                    risks.appendleft(
                        (stamp, name, pid, "累计 100 次写入", file, "Procmon 记录")
                    )
            results.appendleft(
                (
                    stamp,
                    name,
                    pid,
                    label,
                    amount if amount is not None else "—",
                    file,
                    "Procmon",
                )
            )
    return results, risks


class Evidence:
    def __init__(self, g):
        self.g = g
        self.watch = Watcher()
        self.files = deque(maxlen=4000)
        self.risks = deque(maxlen=500)
        self.enable_tcp = False
        self.net = {}
        self.rates = []
        self.nodes = {}
        self.peers = set()
        self.ready = False
        self.writes = defaultdict(deque)
        self.alerted = {}
        self.totals = defaultdict(Counter)
        self.daily = defaultdict(Counter)
        self.baselines = defaultdict(lambda: deque(maxlen=100))
        self.day = None
        self.daily_seen = set()

    def risk(self, name, pid, event, path, reason, notify=False):
        self.risks.appendleft(
            (time.strftime("%H:%M:%S"), name, pid, event, path, reason)
        )
        if notify:
            self.g.notify(f"{name} · {event} · {reason}")

    def consume(self):
        labels = {
            "created": "新建",
            "deleted": "删除",
            "modified": "修改",
            "moved": "移动",
        }
        now = time.time()
        for _ in range(min(len(self.watch.events), 1000)):
            stamp, op, path, src = self.watch.events.popleft()
            label = labels[op]
            if op == "modified":
                clock = self.writes[path]
                clock.append(stamp)
                while clock and stamp - clock[0] > 30:
                    clock.popleft()
                if len(clock) >= 30 and stamp - self.alerted.get(path, 0) > 60:
                    self.alerted[path] = stamp
                    self.risk(
                        "项目",
                        "—",
                        "频繁修改",
                        path,
                        "30 秒内至少 30 条文件变更通知",
                        True,
                    )
            source = src + " → " + path if op == "moved" else path
            self.files.appendleft(
                (
                    time.strftime("%H:%M:%S", time.localtime(stamp)),
                    "未归属",
                    "—",
                    label,
                    "—",
                    source,
                    "目录通知",
                )
            )
        for path in list(self.writes):
            if self.writes[path][-1] < now - 60:
                del self.writes[path]
                self.alerted.pop(path, None)

    def update(self, current, rows, elapsed, connections, totals, budget):
        self.nodes = family(current)
        self.consume()
        day = datetime.now().date().isoformat()
        if day != self.day:
            self.daily_seen.clear()
            self.day = day
        previous = self.net
        self.net = {}
        coverage = defaultdict(Counter)
        for conn in connections:
            if (
                conn.pid not in self.nodes
                or not conn.raddr
                or conn.status != "ESTABLISHED"
            ):
                continue
            name, _, _, born, _ = self.nodes[conn.pid]
            peer = (name, conn.raddr.ip)
            if peer not in self.peers:
                self.peers.add(peer)
                if self.ready and ipaddress.ip_address(peer[1].split("%")[0]).is_global:
                    self.risk(name, conn.pid, "新公网地址", peer[1], "本次会话首次观测")
            stats = coverage[name]
            stats["count"] += 1
            sample = tcp_data(conn, self.enable_tcp)
            if sample is None:
                continue
            stats["available"] += 1
            key = (conn.pid, born, conn.laddr, conn.raddr)
            self.net[key] = sample
            if key not in previous:
                continue
            stats["measured"] += 1
            for index, k in enumerate(("up", "down")):
                delta = max(0, sample[index] - previous[key][index])
                stats[k] += delta
                self.totals[name][k] += delta
                self.daily[day, name][k] += delta
        self.ready = True
        self.rates = []
        for name, stats in coverage.items():
            rate = [
                round(stats[k] / elapsed / 1e6, 5) if stats["measured"] else "—"
                for k in ("up", "down")
            ]
            cumulative = [self.totals[name].get(k, "—") for k in ("up", "down")]
            self.rates.append(
                (
                    name,
                    stats["count"],
                    stats["available"],
                    stats["measured"],
                    *rate,
                    *cumulative,
                )
            )
        writes = Counter()
        for key, name, read, amount in rows:
            writes[name] += amount
            self.daily[day, name]["read"] += read
            self.daily[day, name]["write"] += amount
            self.totals[name]["read"] += read
            self.totals[name]["write"] += amount
        for name, amount in writes.items():
            self.daily[day, name]["seconds"] += elapsed
            history = self.baselines[name]
            speed = amount / elapsed / 1e6
            if (
                len(history) >= 20
                and speed > max(10, 8 * sorted(history)[len(history) // 2])
                and time.time() - self.alerted.get(name, 0) > 300
            ):
                self.alerted[name] = time.time()
                self.risk(
                    name,
                    "—",
                    "写入速率异常",
                    "进程 I/O",
                    f"{speed:.1f} MB/s · 超过近期中位数 8 倍",
                    True,
                )
            history.append(speed)
            if (
                budget
                and totals[day, name] >= budget * 1e9
                and name not in self.daily_seen
            ):
                self.daily_seen.add(name)
                self.risk(name, "—", "达到日预算", "进程写 I/O", f"{budget:g} GB", True)
