"""Bounded, in-memory snapshots assembled from the existing desktop collectors."""
from collections import deque
from access import classify


def add_example(examples, item):
    # Prefer two distinct PIDs without collecting arbitrary amounts of detail.
    if len(examples) < 2:
        examples.append(item)
    elif examples[0][2] == examples[1][2] != item[2]:
        examples[1] = item


class Radar:
    def __init__(self):
        self.history = deque(maxlen=60)
        self.files = None

    def observe_files(self, rows, rules, observed, errors, stamp):
        # The handle collector runs on a different clock from process sampling.
        # Classify once per completed scan and retain at most two examples per group.
        groups = {"file": [], "review": []}
        flagged = 0
        for tool, exe, pid, _, path in rows:
            label = classify(path, rules)
            review = label in ("敏感目录", "范围外")
            flagged += review
            examples = groups["review" if review else "file"]
            add_example(examples, [label, tool, pid, path])
        self.files = dict(stamp=stamp, observed=observed, errors=errors,
                          allowed=bool(rules["allowed"]), count=None if errors and not observed else len(rows),
                          flagged=None if errors and not observed else flagged,
                          items=groups["review"] + groups["file"])

    def record(self, stamp, rows, elapsed, peers):
        files = self.files
        if files and not 0 <= stamp - files["stamp"] <= 35:
            files = None
        writes = sorted(((amount, tool, key[0]) for key, tool, _, amount in rows if amount),
                        reverse=True)
        scale = elapsed * 1_000_000
        rates = [["write", tool, pid, amount / scale] for amount, tool, pid in writes[:2]]
        endpoints = []
        for tool, pid, ip, port in peers or ():
            address = f"[{ip}]:{port}" if ":" in ip else f"{ip}:{port}"
            add_example(endpoints, ["tcp", tool, pid, address])
        self.history.append(dict(
            stamp=stamp, processes=len(rows), files=files,
            write=sum(item[0] for item in writes) / scale,
            tcp=None if peers is None else len(peers),
            items=rates + endpoints))

    def clear(self):
        self.history.clear()
        self.files = None
