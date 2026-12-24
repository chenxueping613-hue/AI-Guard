param([switch]$CoreOnly, [string]$OutputDir)
if ($OutputDir) {
    if (!$CoreOnly) { throw "OutputDir requires CoreOnly" }
    $OutputDir = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($OutputDir)
    if (Test-Path -LiteralPath $OutputDir) { throw "Output directory already exists" }
}
$ErrorActionPreference = 'Stop'
Push-Location $PSScriptRoot
try {
    if ($CoreOnly) {
        cargo build --release --locked --no-default-features --bin ai-guard-core
        if ($LASTEXITCODE -ne 0) { throw 'Core build failed' }
        $target = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { 'target' }
        $release = Join-Path $target 'release'
        $exe = Join-Path $release 'ai-guard-core.exe'
        $digest = (Get-FileHash -LiteralPath $exe -Algorithm SHA256).Hash.ToLowerInvariant()
        $manifest = Join-Path $release 'SHA256SUMS.txt'
        Set-Content -LiteralPath $manifest -Value "$digest  ai-guard-core.exe" -Encoding ASCII
        if ((Get-Content -LiteralPath $manifest -Raw).Trim() -cne "$digest  ai-guard-core.exe") {
            throw 'Core checksum verification failed'
        }
        Write-Output (Resolve-Path -LiteralPath $manifest).Path
        if ($OutputDir) {
            $bundle = New-Item -ItemType Directory -Path $OutputDir
            Copy-Item -LiteralPath $exe,$manifest,"CORE.md","CORE.en.md","src/core/rules.example.json","src/core/提醒设置.json" -Destination $bundle.FullName
            Copy-Item -LiteralPath portable/monitor.cmd -Destination (Join-Path $OutputDir "AI Guard - 管理员监测.cmd")
            Copy-Item -LiteralPath portable/settings.cmd -Destination (Join-Path $OutputDir "修改提醒设置.cmd")
            Copy-Item -LiteralPath portable/model.cmd -Destination (Join-Path $OutputDir "AI Guard - 模型纯净度检测.cmd")
            if ((Get-FileHash -LiteralPath (Join-Path $OutputDir "ai-guard-core.exe")).Hash -ne $digest) { throw "Bundle mismatch" }
            Write-Output $bundle.FullName
        }
        return
    }
    cargo build --release --locked
    if ($LASTEXITCODE -ne 0) { throw 'Cargo build failed' }
    $release = Join-Path $PSScriptRoot 'target\release'
    # GNU Windows links the WebView2 loader dynamically.
    if ((rustc -vV | Out-String) -match 'host: x86_64-pc-windows-gnu') {
        $loaders = Get-ChildItem "$release\build\webview2-com-sys*\*\out\x64\WebView2Loader.dll",
                                 "$release\build\webview2-com-sys-*\out\x64\WebView2Loader.dll" -ErrorAction SilentlyContinue
        if (!$loaders) { throw 'Missing x64 WebView2 loader' }
        $loader = $loaders | Sort-Object LastWriteTime -Descending | Select-Object -First 1
        Copy-Item -LiteralPath $loader.FullName -Destination $release
    }
    foreach ($file in 'ai-guard-native.exe','guard_core.dll') {
        if (!(Test-Path -LiteralPath (Join-Path $release $file))) { throw "Missing $file" }
    }
    Write-Output (Join-Path $release 'ai-guard-native.exe')
} finally {
    Pop-Location
}
