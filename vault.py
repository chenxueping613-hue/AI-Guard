"""Local project checkpoints. No changes to Git state."""

import difflib
import hashlib
import os
from pathlib import Path
import sqlite3
import stat
import tempfile
import time
from contextlib import closing
from uuid import uuid4

SKIP = {
    ".git",
    ".svn",
    ".hg",
    "node_modules",
    ".venv",
    "venv",
    "__pycache__",
    ".pytest_cache",
    ".mypy_cache",
    ".ruff_cache",
}
MAX_FILE = 64 * 1024**2
MAX_FILES = 20000


def safe(path):
    if path.is_symlink() or (
        path.exists()
        and path.lstat().st_file_attributes & stat.FILE_ATTRIBUTE_REPARSE_POINT
    ):
        raise ValueError(f"链接或重解析点 · {path}")


def target(root, relative):
    path = root / relative
    if (
        not path.is_relative_to(root)
        or ".." in Path(relative).parts
        or Path(relative).is_absolute()
        or ":" in relative
    ):
        raise ValueError("备份路径无效")
    for item in (path, *path.parents):
        safe(item)
        if item == root:
            break
    if not path.resolve().is_relative_to(root) or path == root:
        raise ValueError("项目路径已变化")
    return path


def fingerprint(path):
    if not path.exists():
        return None
    safe(path)
    info = path.stat()
    if not stat.S_ISREG(info.st_mode) or info.st_nlink != 1:
        raise ValueError(f"跳过特殊文件 · {path}")
    return info.st_size, info.st_mtime_ns, info.st_ino


def inventory(root):
    files = {}
    skipped = 0

    def fail(error):
        raise error

    for base, dirs, names in os.walk(root, onerror=fail):
        for name in dirs.copy():
            path = Path(base) / name
            if (
                name.lower() in SKIP
                or path.lstat().st_file_attributes & stat.FILE_ATTRIBUTE_REPARSE_POINT
            ):
                dirs.remove(name)
                skipped += 1
        for name in names:
            path = Path(base) / name
            try:
                info = fingerprint(path)
            except ValueError:
                skipped += 1
                continue
            if not info or info[0] > MAX_FILE:
                skipped += 1
                continue
            files[str(path.relative_to(root))] = info
            if len(files) > MAX_FILES:
                raise ValueError("超过 20,000 个文件，请选择更小的目录")
    return files, skipped


def read_checked(path, info):
    if info is None or fingerprint(path) != info or info[0] > MAX_FILE:
        raise ValueError(f"文件已改变，请重新比较 · {path}")
    with path.open("rb") as f:
        data = f.read(MAX_FILE + 1)
    if len(data) != info[0] or fingerprint(path) != info:
        raise ValueError(f"读取时发生变化 · {path}")
    return data


def digest(data):
    return hashlib.sha256(data).hexdigest()


class Vault:
    def __init__(self, folder):
        self.folder = Path(folder).resolve()

    def validate(self, root):
        root = Path(root).resolve(strict=True)
        if (
            not root.is_dir()
            or root == Path(root.anchor)
            or root == Path.home()
            or self.folder.is_relative_to(root)
            or root.is_relative_to(self.folder)
        ):
            raise ValueError("请选择独立项目目录，避开磁盘根、用户根和备份库")
        return root

    def points(self):
        rows = []
        for path in self.folder.glob("*.db"):
            if len(path.stem) != 32 or not all(
                c in "0123456789abcdef" for c in path.stem
            ):
                continue
            try:
                safe(path)
                with closing(sqlite3.connect(path)) as db:
                    row = db.execute(
                        "SELECT root,stamp,kind,skipped FROM project"
                    ).fetchone()
                    count = db.execute("SELECT count(*) FROM files").fetchone()[0]
                    if row is None:
                        continue
            except (sqlite3.Error, ValueError, OSError):
                continue
            rows.append((path.name, *row, count, path.stat().st_size))
        return sorted(rows, key=lambda row: row[2], reverse=True)

    def create(self, root, kind="手动", limit_mb=1024):
        root = self.validate(root)
        files, skipped = inventory(root)
        self.folder.mkdir(exist_ok=True, parents=True)
        safe(self.folder)
        budget = int(limit_mb) * 1024**2 - sum(
            p.stat().st_size for p in self.folder.glob("*.db")
        )
        if sum(item[0] for item in files.values()) > budget:
            raise ValueError("备份空间额度不足，请调整额度或清理旧恢复点")
        name = uuid4().hex
        tmp = self.folder / (name + ".partial")
        final = tmp.with_suffix(".db")
        try:
            with closing(sqlite3.connect(tmp)) as db, db:
                db.execute("CREATE TABLE project(root,stamp,kind,skipped)")
                db.execute(
                    "INSERT INTO project VALUES(?,?,?,?)",
                    (str(root), time.time(), kind, skipped),
                )
                db.execute(
                    "CREATE TABLE files(path TEXT PRIMARY KEY,sha TEXT,body BLOB)"
                )
                for relative, info in files.items():
                    body = read_checked(target(root, relative), info)
                    db.execute(
                        "INSERT INTO files VALUES(?,?,?)",
                        (relative, digest(body), body),
                    )
                if inventory(root)[0] != files:
                    raise ValueError("创建期间项目发生变化，请在写入停止后重试")
            if tmp.stat().st_size > budget:
                raise ValueError("恢复点超出备份额度")
            tmp.rename(final)
            return final.name
        finally:
            tmp.unlink(missing_ok=True)

    def open_point(self, point):
        path = self.folder / point
        if path.parent != self.folder or not path.is_file():
            raise ValueError("恢复点不可用")
        safe(path)
        return sqlite3.connect(path.as_uri() + "?mode=ro", uri=True)

    def compare(self, point):
        with closing(self.open_point(point)) as db:
            root = self.validate(db.execute("SELECT root FROM project").fetchone()[0])
            files, _ = inventory(root)
            results = []
            for relative, sha in db.execute("SELECT path,sha FROM files"):
                path = target(root, relative)
                info = files.pop(relative, None)
                if info is None:
                    if path.exists():
                        raise ValueError(f"文件类型或大小变化，无法安全恢复 · {path}")
                    results.append((relative, "已删除", None, sha))
                else:
                    current = digest(read_checked(path, info))
                    if current != sha:
                        results.append((relative, "已修改", current, sha))
            for relative, info in files.items():
                results.append(
                    (
                        relative,
                        "新增 · 保留",
                        digest(read_checked(target(root, relative), info)),
                        None,
                    )
                )
            return root, results

    def preview(self, point, root, item):
        name, kind, _, _ = item
        with closing(self.open_point(point)) as db:
            row = db.execute("SELECT body FROM files WHERE path=?", (name,)).fetchone()
        path = target(root, name)
        old = row[0] if row else b""
        new = read_checked(path, fingerprint(path)) if path.exists() else b""
        if max(len(new), len(old)) > 200000 or b"\0" in old + new:
            return f"{kind}  {len(old)} → {len(new)} bytes"
        a, b = [
            data.decode("utf-8", errors="replace").splitlines() for data in (old, new)
        ]
        return "\n".join(difflib.unified_diff(a, b, "恢复点", "当前", lineterm=""))[
            :16000
        ]

    def restore(self, point, root, items, limit_mb):
        root = self.validate(root)
        if not items or any(not row[3] for row in items):
            raise ValueError("仅支持恢复修改或删除的文件")
        backup = self.create(root, "恢复前", limit_mb)
        done = 0
        try:
            with closing(self.open_point(point)) as db:
                if str(root) != db.execute("SELECT root FROM project").fetchone()[0]:
                    raise ValueError("项目不匹配")
                for name, _, current, sha in items:
                    path = target(root, name)
                    body = db.execute(
                        "SELECT body FROM files WHERE path=?", (name,)
                    ).fetchone()[0]
                    if digest(body) != sha:
                        raise ValueError("备份校验失败")
                    path.parent.mkdir(parents=True, exist_ok=True)
                    with tempfile.NamedTemporaryFile(
                        dir=path.parent, delete=False
                    ) as temp:
                        temp.write(body)
                    tmp = Path(temp.name)
                    try:
                        path = target(root, name)
                        info = fingerprint(path)
                        if (
                            digest(read_checked(path, info)) if info else None
                        ) != current:
                            raise ValueError(f"比较后已有新改动 · {name}")
                        if current is None:
                            tmp.rename(path)
                        else:
                            tmp.replace(path)
                        done += 1
                    finally:
                        tmp.unlink(missing_ok=True)
        except Exception as error:
            raise ValueError(
                f"已恢复 {done} 项，操作中止。回退点 {backup[:8]} · {error}"
            ) from error
        return backup


def duplicates(root):
    files, skipped = inventory(root)
    sizes = {}
    for name, info in files.items():
        if info[0]:
            sizes.setdefault(info[0], []).append((name, info))
    groups = {}
    for entries in sizes.values():
        if len(entries) < 2:
            continue
        for name, info in entries:
            content = read_checked(target(root, name), info)
            groups.setdefault(digest(content), []).append(name)
    return {key: names for key, names in groups.items() if len(names) > 1}, skipped
