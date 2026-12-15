@echo off
cd /d "%~dp0"
if exist ".venv\Scripts\python.exe" (
  ".venv\Scripts\python.exe" -B shell_ui.py
) else (
  python -B shell_ui.py
)
if errorlevel 1 pause
