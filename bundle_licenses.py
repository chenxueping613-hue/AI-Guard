"""Collect runtime notices from the build environment before compiling setup."""
from importlib.metadata import distribution
from pathlib import Path
import shutil
import sys

out = Path("dist/AI-Guard/licenses")
out.mkdir(parents=True, exist_ok=True)
shutil.copyfile(Path(sys.base_prefix) / "LICENSE.txt", out / "Python.txt")
for name in ("bottle cffi clr_loader packaging pillow proxy_tools psutil pycparser "
             "pyinstaller pystray pythonnet pywebview pywin32 six typing_extensions watchdog").split():
    dist = distribution(name)
    folder = out / name
    folder.mkdir(exist_ok=True)
    for entry in dist.files or ():
        if entry.name.lower().startswith(("license", "copying", "notice")) and ".." not in entry.parts:
            shutil.copyfile(entry.locate(), folder / "_".join(entry.parts))
    if not any(folder.iterdir()):
        (folder / "metadata.txt").write_text(dist.read_text("METADATA"), encoding="utf8")
