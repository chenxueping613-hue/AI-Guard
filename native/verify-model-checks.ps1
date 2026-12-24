#Requires -Version 7.3
# Run from an ordinary user account with a trusted Core package.
param([Parameter(Mandatory)][string]$PackageDir, [Parameter(Mandatory)][string]$ScratchParent, [switch]$Monitor)
$ErrorActionPreference='Stop'
$pkg=(Resolve-Path -LiteralPath $PackageDir).ProviderPath
$root=(Resolve-Path -LiteralPath $ScratchParent).ProviderPath
$names=@('PATH','USERPROFILE','LOCALAPPDATA','CODEX_HOME','MODELGUARD_HOME','OPENAI_BASE_URL','ANTHROPIC_BASE_URL','GOOGLE_GEMINI_BASE_URL','OPENAI_MODEL','ANTHROPIC_MODEL','GEMINI_MODEL')
$old=@{}
foreach($name in $names){$old[$name]=[Environment]::GetEnvironmentVariable($name)}
Push-Location
try{
$qa=Join-Path $root 'qa19'
if(Test-Path -LiteralPath $qa){throw "Use fresh qa folder"}
$solo=New-Item -ItemType Directory -Path "$qa\solo"
$exe="$solo\ai-guard-core.exe"
Copy-Item -LiteralPath "$pkg\ai-guard-core.exe" -Destination $exe
Set-Location -LiteralPath $solo
$env:LOCALAPPDATA=$qa
$env:USERPROFILE=$qa
$env:CODEX_HOME="$qa\.codex"
$env:MODELGUARD_HOME=$null
$env:PATH="$env:SystemRoot\System32;$env:SystemRoot"
if(Get-Command -Name python,pythonw,ModelGuard -ErrorAction SilentlyContinue){throw 'PATH'}
$hist="$qa\AI-Guard-ModelChecks"
function Require-Result($pass,$testName){if(!$pass){throw "Failed $testName"};Write-Output "PASS $testName"}
Require-Result ((& $exe --model-check demo|Out-String).Contains("8/8")) 'EXE only, 8 offline cases'
Require-Result ((& $exe --model-check latest|Out-String).Contains('暂无本机报告')) "empty history"
Require-Result (('0'|& $exe --model-check |Out-String).Contains("MODEL CHECK")) 'menu'
$cancel=@("quick","chat","http://127.0.0.1:1/v1","test","","","","","NO")|& $exe --model-check run | Out-String
Require-Result ($cancel.Contains("已取消") -and !(Test-Path -LiteralPath $hist)) 'cancel before send'
$codex=New-Item -ItemType Directory -Path "$qa\.codex\sessions"
$claude=New-Item -ItemType Directory -Path "$qa\.claude\projects"
Set-Content -LiteralPath "$env:CODEX_HOME\config.toml" -Value @('model="fixture-19"','[model_providers.test]','base_url="https://demo.test/hidden-route"')
Set-Content -LiteralPath "$qa\.claude\settings.json" -Value '{"env":{"ANTHROPIC_MODEL":"test19","ANTHROPIC_BASE_URL":"https://example.test/v1","ANTHROPIC_API_KEY":"HIDE_FIXTURE"}}'
$env:OPENAI_BASE_URL=$null
$env:ANTHROPIC_BASE_URL=$null
$env:GOOGLE_GEMINI_BASE_URL=$null
$env:OPENAI_MODEL=$null
$env:ANTHROPIC_MODEL=$null
$env:GEMINI_MODEL=$null
$hints=& $exe --model-check profiles|Out-String
Require-Result ($hints.Contains('fixture-19') -and $hints.Contains('test19') -and $hints.Contains('https://demo.test') -and !$hints.Contains('HIDE_FIXTURE') -and !$hints.Contains('hidden-route')) 'fixture profiles and endpoint redaction'
$codexLine='{"payload":{"type":"token_count","info":{"last_token_usage":{"reasoning_output_tokens":516}}},"secret":"HIDE_FIXTURE"}'
@('{"type":"turn_context","payload":{"model":"test-1","effort":"high"}}')+(@($codexLine)*12)|Set-Content -Encoding utf8 -LiteralPath "$codex\sample.jsonl"
1..10|ForEach-Object {@{message=@{role='assistant';model='claude-fixture';id="m$_";stop_reason=if($_ -le 2){'max_tokens'}else{'end_turn'};content='HIDE_FIXTURE'}}|ConvertTo-Json -Compress}|Set-Content -LiteralPath "$claude\test.jsonl"
$c= & $exe --model-check codex|Out-String
$d= & $exe --model-check claude|Out-String
Require-Result ($c.Contains("边界值集中 12/12") -and !$c.Contains("HIDE_FIXTURE")) 'Codex 12/12'
Require-Result ($d.Contains('核查输出上限') -and !$d.Contains("HIDE_FIXTURE")) 'Claude 2/10'
$answer='One Battle After Another Michael B Jordan, MacBook Neo, Péter Magyar, Antonelli'
$listener=[Net.Sockets.TcpListener]::new([Net.IPAddress]::Loopback,0)
$listener.Start()
$ep="http://127.0.0.1:$($listener.LocalEndpoint.Port)/v1"
$info=[Diagnostics.ProcessStartInfo]::new($exe,'--model-check ab')
$info.UseShellExecute=$false
$info.RedirectStandardOutput=$true
$info.RedirectStandardError=$true
$info.RedirectStandardInput=$true
$info.CreateNoWindow=$true
$info.StandardOutputEncoding=[Text.Encoding]::UTF8
$pr=[Diagnostics.Process]::Start($info)
try{
  $out=$pr.StandardOutput.ReadToEndAsync()
  $err=$pr.StandardError.ReadToEndAsync()
  $plan=@('chat',$ep,'fixture','','','n')
  foreach($item in (@('cutoff')+$plan+$plan+@('RUN'))){$pr.StandardInput.WriteLine($item)}
  $pr.StandardInput.Close()
  $numbers=(1..150|ForEach-Object {1+(($_*$_*53+$_*17)%355)}) -join ','
  $requests=@()
  foreach($ix in 0..13){
    $stop=[DateTime]::UtcNow.AddSeconds(9)
    while(!$listener.Pending()){if($pr.HasExited -or [DateTime]::UtcNow -gt $stop){throw "timeout request $ix"};Start-Sleep -Milliseconds 12}
    $conn=$listener.AcceptTcpClient()
    try{
      $conn.ReceiveTimeout=3000
      $st=$conn.GetStream()
      $header=''
      while(!$header.EndsWith("`r`n`r`n")){$b=$st.ReadByte();if($b -lt 0 -or $header.Length -gt 16384){throw 'invalid header'};$header+=[char]$b}
      if($header -notmatch 'POST /v1/chat/completions ' -or $header -match 'Authorization:' -or $header -notmatch 'Content-Length: (\d+)'){throw 'route'}
      $bytes=[byte[]]::new([int]$Matches[1])
      $st.ReadExactly($bytes,0,$bytes.Length)
      $requests+=[Text.Encoding]::UTF8.GetString($bytes)
      if($ix -ge 7 -and $requests[$ix] -cne $requests[$ix-7]){throw 'unequal A/B'}
      $text=switch($ix%7){0{"$answer HIDE_FIXTURE"} 6{$numbers} default{'OK'}}
      $resp=@{model=if($ix -lt 7){'fixture'}else{'fixture-mini'};choices=@(@{message=@{content=$text};finish_reason='stop'});usage=@{prompt_tokens=10+($ix%7);completion_tokens=20}}|ConvertTo-Json -Depth 7 -Compress
      $data=[Text.Encoding]::UTF8.GetBytes($resp)
      $head=[Text.Encoding]::ASCII.GetBytes("HTTP/1.1 200 OK`r`nContent-Type: application/json`r`nContent-Length: $($data.Length)`r`nConnection: close`r`n`r`n")
      $st.Write($head,0,$head.Length);$st.Write($data,0,$data.Length)
    }finally{$conn.Dispose()}
  }
  if(!$pr.WaitForExit(6000) -or $pr.ExitCode -ne 0){throw 'process failure'}
  Require-Result ($out.Result.Contains('请求与返回型号不同') -and !$out.Result.Contains('HIDE_FIXTURE')) '14 requests with matching A/B prompts + model mismatch'
}finally{$listener.Stop();if(!$pr.HasExited){$pr.Kill()};$pr.Dispose()}
$reports=@(Get-ChildItem -LiteralPath $hist -Filter '*.json'|Sort-Object Name)
$first=Get-Content -LiteralPath $reports[0] -Raw|ConvertFrom-Json
$last=Get-Content -LiteralPath $reports[1] -Raw|ConvertFrom-Json
Require-Result ($reports.Count -eq 2 -and $first.seed -eq $last.seed -and $first.verdict -eq 'HEALTHY' -and $last.verdict -eq 'MODEL_MISMATCH_OR_SWAPPED') 'shared seed and expected verdicts'
$comparison=& $exe --model-check compare $reports[0].FullName $reports[1].FullName|Out-String
Require-Result ($comparison.Contains('综合分差') -and $comparison.Contains("KS 0.00")) 'report comparison'
$md=@('1','md')|& $exe --model-check history|Out-String
Require-Result ($md.Contains('已保存') -and @(Get-ChildItem -LiteralPath $hist -Filter '*.md').Count -eq 1) 'Markdown export'
$manual=@("M","$answer HIDE_FIXTURE","q","0")|& $exe --model-check 2>$null |Out-String
Require-Result ($manual.Contains('手动评测') -and $manual.Contains('检测未完成')) 'partial manual submission'
Require-Result (!(Get-ChildItem -LiteralPath $hist -File |Select-String -Pattern 'HIDE_FIXTURE|Péter|MacBook Neo') -and @(Get-ChildItem -LiteralPath $solo -Force).Count -eq 1) "no raw replies or sidecar dependency"

if($Monitor){
$qa=Join-Path $root 'qa19'
$env:LOCALAPPDATA=$qa
$env:USERPROFILE=$qa
$env:PATH="$env:SystemRoot\System32;$env:SystemRoot"
$exe="$qa\solo\ai-guard-core.exe"
$hist="$qa\AI-Guard-ModelChecks"
$rr=@(Get-ChildItem -LiteralPath $hist -Filter 'run-*.json'|Sort-Object Name)
$info=[Diagnostics.ProcessStartInfo]::new($exe,'--quiet --only-exe Fixture19Uninstalled.exe')
$info.UseShellExecute=$false
$info.RedirectStandardOutput=$true
$info.RedirectStandardError=$true
$info.RedirectStandardInput=$true
$info.StandardOutputEncoding=[Text.Encoding]::UTF8
$info.CreateNoWindow=$true
$proc=[Diagnostics.Process]::Start($info)
try{
  $stdout=$proc.StandardOutput.ReadToEndAsync()
  $stderr=$proc.StandardError.ReadToEndAsync()
  $proc.StandardInput.WriteLine('model on')
  Start-Sleep -Seconds 2
  $n=[DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds()*1000000
  Copy-Item -LiteralPath $rr[0].FullName -Destination "$hist\run-$n.json"
  $n++
  Copy-Item -LiteralPath $rr[1].FullName -Destination "$hist\run-$n.json"
  Start-Sleep -Seconds 15
  $proc.StandardInput.WriteLine('model off')
  Start-Sleep -Milliseconds 500
  $proc.StandardInput.WriteLine('quit')
  if(!$proc.WaitForExit(5000)){throw 'monitor timeout'}
  $stdout.Result -split "`n"|Select-String '订阅 模型|订阅已关闭|提醒\]|模型检测 ·'
  if(([regex]::Matches($stdout.Result,'\[提醒\] 模型检测 · 模型复核')).Count -ne 1 -or !$stdout.Result.Contains("订阅已关闭") -or $proc.ExitCode -ne 0){throw 'monitor'}
}finally{if(!$proc.HasExited){$proc.Kill()};$proc.Dispose()}
Write-Output 'PASS exactly one alert for two reports, subscription disabled'
}
} finally {
    Pop-Location
    foreach($name in $names){[Environment]::SetEnvironmentVariable($name,$old[$name])}
}
