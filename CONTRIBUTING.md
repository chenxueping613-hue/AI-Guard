# Contributing · 参与开发

Use [Issues](https://github.com/chenxueping613-hue/AI-Guard/issues) for reproducible bugs and tool coverage requests. Include the AI Guard version, Windows build, tool version, expected and observed results. Use fictitious paths and sample data. See [security reporting](SECURITY.md) for sensitive issues.

欢迎提交可复现的问题和工具适配需求。请附程序、系统与工具版本，注明预期和实际结果。请替换真实路径和数据，安全问题走私密渠道。

On Windows x64 with Python 3.12 and Tk, activate a fresh virtual environment. From the repository root run

~~~powershell
python -m pip install -r requirements.txt
python -m unittest discover -s tests -v
python shell_ui.py
~~~

For installer builds, install Inno Setup 6, put ISCC.exe on PATH or set the ISCC environment variable to its absolute path, then run

~~~powershell
python -m pip install pyinstaller==6.22.3
./build.ps1
~~~

Open a focused PR with test results. For UI changes include screenshots with synthetic data. Test cleanup and restore changes only inside disposable projects.

每个 PR 聚焦一个改动并附测试结果。界面截图使用模拟数据。清理和恢复功能请在临时项目中验证。
