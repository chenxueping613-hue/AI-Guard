@echo off
setlocal
set "GUARD_ROOT=%~dp0"
"%SystemRoot%\System32\WindowsPowerShell\v1.0\powershell.exe" -NoProfile -Command "$name=-join [char[]](0x63d0,0x9192,0x8bbe,0x7f6e); $file=[IO.Path]::Combine($env:GUARD_ROOT,$name+'.json'); if(!(Test-Path -LiteralPath $file)){exit 1}; & ($env:SystemRoot+'\System32\notepad.exe') $file"
