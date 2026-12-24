#Requires -Version 7.0
# Runs the executable. Use only with a trusted ZIP built from this checkout.
param(
    [Parameter(Mandatory)][string]$ZipPath,
    [Parameter(Mandatory)][string]$ExtractTo
)
$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = [Text.UTF8Encoding]::new($false)
if (Test-Path -LiteralPath $ExtractTo) { throw 'Extraction requires a new directory' }
Expand-Archive -LiteralPath $ZipPath -DestinationPath $ExtractTo
$root = (Resolve-Path -LiteralPath $ExtractTo).Path
$entries = @(Get-ChildItem -LiteralPath $root -Force)
if ($entries.Count -eq 1 -and $entries[0].PSIsContainer) { $root = $entries[0].FullName }

# Compare the launchers without starting UAC or Notepad.
$files = @{
    'CORE.md' = 'CORE.md'
    'CORE.en.md' = 'CORE.en.md'
    'AI Guard - 管理员监测.cmd' = 'portable/monitor.cmd'
    '修改提醒设置.cmd' = 'portable/settings.cmd'
    'AI Guard - 模型纯净度检测.cmd' = 'portable/model.cmd'
    'rules.example.json' = 'src/core/rules.example.json'
    '提醒设置.json' = 'src/core/提醒设置.json'
}
foreach ($name in $files.Keys) {
    $source = Get-Content -Raw -Encoding utf8 -LiteralPath (Join-Path $PSScriptRoot $files[$name])
    $actual = Get-Content -Raw -Encoding utf8 -LiteralPath (Join-Path $root $name)
    if (!$actual -or ($actual -creplace '\r\n', "`n") -cne ($source -creplace '\r\n', "`n")) {
        throw "Missing content or package mismatch in $name"
    }
    if ($name.EndsWith('.json')) { $actual | ConvertFrom-Json | Out-Null }
}
$exe = Join-Path $root 'ai-guard-core.exe'
$digest = (Get-FileHash -LiteralPath $exe -Algorithm SHA256).Hash
$manifest = Get-Content -Raw -LiteralPath (Join-Path $root 'SHA256SUMS.txt')
if (!$manifest -or $manifest.Trim() -ne "$digest  ai-guard-core.exe") { throw 'Core checksum mismatch' }

# Keep sampled process paths and connection details out of CI logs.
$helpText = & $exe --help 2>$null | Out-String
if ($LASTEXITCODE -ne 0 -or !$helpText.Contains('--once') -or !$helpText.Contains('--check-project') -or !$helpText.Contains('health')) { throw 'Core --help failed' }
$version = Select-String -LiteralPath (Join-Path $PSScriptRoot 'Cargo.toml') -Pattern '^version\s*=\s*"([^"]+)"' |
    Select-Object -First 1
if (!$version) { throw 'Could not determine the local Core version' }
$versionLine = & $exe --version
if ($LASTEXITCODE -ne 0 -or $versionLine -ne "AI Guard Core $($version.Matches[0].Groups[1].Value)") {
    throw 'Core --version mismatch'
}
$sample = & $exe --once --only-exe GuardPackageSmokeTest.exe --rules (Join-Path $root 'rules.example.json') 2>$null | Out-String
if ($LASTEXITCODE -ne 0 -or !$sample.Contains("AI Guard Core $($version.Matches[0].Groups[1].Value) ")) {
    throw 'Core --once failed or packaged version mismatch'
}
if (($sample -split "\[监测体检\]").Count -lt 3) { throw 'Core did not report both monitoring samples' }
# Exercise the JSON bridge without opening any local accounts or session directories.
$report = Join-Path $root ("fixture-" + [guid]::NewGuid().ToString('N') + ".json")
try {
    Set-Content -LiteralPath $report -Encoding utf8 -Value '{"target":{"provider":"mock","model":"fixture","api_key":"SENTINEL"},"verdict":"HEALTHY","telemetry":{"total_calls":1,"success_calls":1,"returned_models":{"fixture-mini":1}}}'
    $model = & $exe --model-check $report | Out-String
    if ($LASTEXITCODE -or !$model.Contains('fixture-mini') -or $model.Contains('SENTINEL')) { throw 'Model report check failed' }
    $demo = & $exe --model-check demo | Out-String
    if ($LASTEXITCODE -or !$demo.Contains('8/8') -or !$demo.Contains('3/3')) { throw 'Offline model regression failed' }
} finally {
    if (Test-Path -LiteralPath $report) { Remove-Item -LiteralPath $report }
}
# A directory snapshot can show new names without identifying a source.
# Start the real EXE, wait for the baseline, then extract 30 local files.
$scratch = Join-Path (Split-Path -Parent $root) ("check-" + [guid]::NewGuid().ToString('N'))
$null = New-Item -ItemType Directory -Path $scratch
$folder = New-Item -ItemType Directory -Path (Join-Path $scratch 'Sample directory')
$control = Join-Path $folder.FullName 'existing.txt'
Set-Content -LiteralPath $control -Value 'before'
$payload = Join-Path $scratch 'payload.zip'
$zip = [IO.Compression.ZipFile]::Open($payload,[IO.Compression.ZipArchiveMode]::Create)
try {
    1..30 | ForEach-Object {
        $entry = $zip.CreateEntry("item-$_.txt")
        $stream = $entry.Open()
        try { $stream.WriteByte(65) } finally { $stream.Dispose() }
    }
} finally { $zip.Dispose() }
$start = [Diagnostics.ProcessStartInfo]::new($exe)
$start.UseShellExecute = $false
$start.CreateNoWindow = $true
$start.WorkingDirectory = $scratch
$start.RedirectStandardOutput = $true
$start.RedirectStandardError = $true
$start.RedirectStandardInput = $true
$start.StandardOutputEncoding = [Text.Encoding]::UTF8
foreach ($item in @('--once','--only-exe','GuardPackageSmokeTest.exe','--watch-downloads',$folder.FullName)) {
    $start.ArgumentList.Add($item)
}
$verified = $false
$proc = [Diagnostics.Process]::Start($start)
try {
    $errors = $proc.StandardError.ReadToEndAsync()
    $first = $proc.StandardOutput.ReadLineAsync()
    if (!$first.Wait(15000) -or $first.Result -notlike 'AI Guard Core *') {
        throw 'Core directory watcher did not establish its baseline'
    }
    $output = $proc.StandardOutput.ReadToEndAsync()
    Set-Content -LiteralPath $control -Value 'after'
    [IO.Compression.ZipFile]::ExtractToDirectory($payload,$folder.FullName)
    if (!$proc.WaitForExit(20000) -or $proc.ExitCode -ne 0) { throw 'Directory watcher did not finish' }
    $result = $output.Result
    if (!$result.Contains('60 秒内新增 30 个不同文件名 · 来源程序未知') -or
        $result.Contains('疑似批量下载') -or $result.Contains('批量写入 · PID') -or
        $result.Contains('大量接收') -or ($result -split '\[提醒\]').Count -ne 2) {
        throw 'Unexpected attribution or count for local ZIP extraction'
    }
    $verified = $true
    Write-Output 'Directory check passed. 30 new names, one existing name, no process attribution.'
} finally {
    if (!$proc.HasExited) { $proc.Kill(); $proc.WaitForExit() }
    $proc.Dispose()
    # Keep failed fixtures for debugging. On success remove only this run's known files.
    if ($verified) {
        1..30 | ForEach-Object { Remove-Item -LiteralPath (Join-Path $folder.FullName "item-$_.txt") }
        Remove-Item -LiteralPath $control, $payload
        [IO.Directory]::Delete($folder.FullName, $false)
        [IO.Directory]::Delete($scratch, $false)
    }
}
Write-Output "Core package verified. EXE SHA256 $digest"
Write-Output "ZIP SHA256 $((Get-FileHash -LiteralPath $ZipPath -Algorithm SHA256).Hash)"
