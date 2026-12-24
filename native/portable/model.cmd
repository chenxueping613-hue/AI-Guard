@echo off
setlocal
"%~dp0ai-guard-core.exe" --model-check
if errorlevel 1 pause
