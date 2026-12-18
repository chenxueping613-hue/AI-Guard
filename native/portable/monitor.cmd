@echo off
setlocal
set "GUARD_ROOT=%~dp0"
set "GUARD_CHECK="
if /i "%~1"=="check" set "GUARD_CHECK=1"
"%SystemRoot%\System32\WindowsPowerShell\v1.0\powershell.exe" -NoLogo -NoProfile -Command "$ErrorActionPreference='Stop'; $root=$env:GUARD_ROOT; $exe=[IO.Path]::Combine($root,'ai-guard-core.exe'); $opts='--caps 5 128 --enable-tcp --rules rules.example.json --system-downloads'; if($env:GUARD_CHECK){$opts+=' --recheck'}; $p=Start-Process -FilePath $exe -WorkingDirectory $root -Verb RunAs -ArgumentList $opts -PassThru -Wait; $n=$p.ExitCode; if($env:GUARD_CHECK -and $n -ge 16384){Write-Output ('flags={0} total={1} measured={2}' -f (($n -shr 28) -band 3),(($n -shr 14) -band 16383),($n -band 16383)); exit (($n -shr 28) -band 1)}; exit $n"
if errorlevel 1 (
 echo AI Guard startup or monitoring failed. Check the settings and UAC permission.
 if not defined GUARD_CHECK pause
 exit /b 1
)
