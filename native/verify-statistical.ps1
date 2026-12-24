#Requires -Version 7.3
# Run as a standard user. Exercises only loopback fixtures and isolated history.
param([Parameter(Mandatory)][string]$PackageDir,[Parameter(Mandatory)][string]$ScratchParent)
$ErrorActionPreference='Stop'
$exe=(Resolve-Path -LiteralPath (Join-Path $PackageDir 'ai-guard-core.exe')).ProviderPath
$dir=New-Item -ItemType Directory -Path (Join-Path $ScratchParent 'qa20')
$hist=Join-Path $dir.FullName 'AI-Guard-ModelChecks'
$listener=[Net.Sockets.TcpListener]::new([Net.IPAddress]::Loopback,0)
function Test-StatRun([string]$mode,[string]$case,[int]$count,[string]$verdict,[string[]]$paths=@()){
 $info=[Diagnostics.ProcessStartInfo]::new($exe,"--model-check $mode")
 $info.UseShellExecute=$false
 $info.CreateNoWindow=$true
 $info.RedirectStandardInput=$true
 $info.RedirectStandardError=$true
 $info.RedirectStandardOutput=$true
 $info.StandardInputEncoding=[Text.UTF8Encoding]::new($false)
 $info.StandardOutputEncoding=[Text.Encoding]::UTF8
 $info.Environment['LOCALAPPDATA']=$dir.FullName
 $info.Environment['USERPROFILE']=$dir.FullName
 $info.Environment['PATH']="$env:SystemRoot\System32;$env:SystemRoot"
 $model=if($case -eq 'alt'){'different'}else{'fixture'}
 $effort=if($mode -eq 'swap'){'high'}else{''}
 $p=[Diagnostics.Process]::Start($info)
 try{
 $out=$p.StandardOutput.ReadToEndAsync()
 $err=$p.StandardError.ReadToEndAsync()
 if($mode -ne 'swap'){$p.StandardInput.WriteLine($(if($paths.Count){'2'}else{'1'}))}
 foreach($item in (@('chat',"http://127.0.0.1:$($listener.LocalEndpoint.Port)/v1",$model,'',$effort,'n')+$paths)){$p.StandardInput.WriteLine($item)}
 $p.StandardInput.WriteLine($(if($count){'RUN'}else{'NO'}))
 $p.StandardInput.Close()
 for($i=0;$i -lt $count;$i++){
 $until=[DateTime]::UtcNow.AddSeconds(6)
 while(!$listener.Pending()){if($p.HasExited -or [DateTime]::UtcNow -gt $until){throw "missing $mode $case $i"};[Threading.Thread]::Sleep(1)}
 $conn=$listener.AcceptTcpClient()
 try{
 $conn.ReceiveTimeout=5000
 $st=$conn.GetStream()
 $header=''
 while(!$header.EndsWith("`r`n`r`n")){
 $b=$st.ReadByte()
 if($b -lt 0 -or $header.Length -gt 16384){throw 'header'}
 $header+=[char]$b
 }
 if($header -notmatch '^POST /v1/chat/completions ' -or $header -match 'Authorization:' -or $header -notmatch 'Content-Length: (\d+)'){throw 'unexpected route'}
 $bytes=[byte[]]::new([int]$Matches[1])
 $st.ReadExactly($bytes,0,$bytes.Length)
 $request=[Text.Encoding]::UTF8.GetString($bytes)|ConvertFrom-Json
 if($request.model -ne $model){throw 'wrong model'}
 $q=$request.messages[0].content
 if($mode -eq 'swap'){
 if($i%2 -eq 0){$last=$q;$setting=$request.reasoning_effort}
 elseif($q -cne $last -or @($setting,$request.reasoning_effort|Sort-Object) -join ',' -ne 'high,low'){throw 'effort pair'}
 $answer='999999'
 }elseif($mode -eq 'kbf'){
 if($case -eq 'enroll'){$answer=if($i -lt 80){1800+[math]::Floor($i/2)}else{1800+$i-80}}
 elseif($case -eq 'same'){$answer=1800+$i}
 else{$answer=1950+$i}
 }else{
 $answer=if($case -eq 'alt' -or ($case -eq 'mixed' -and $i -ge 150)){'B'}else{'A'}
 }
 $reply=@{model=$model;unused='FIXTURE_PRIVATE';choices=@(@{message=@{content=[string]$answer};finish_reason='stop'})}|ConvertTo-Json -Depth 6 -Compress
 $data=[Text.Encoding]::UTF8.GetBytes($reply)
 $head=[Text.Encoding]::ASCII.GetBytes("HTTP/1.1 200 OK`r`nContent-Type: application/json`r`nContent-Length: $($data.Length)`r`nConnection: close`r`n`r`n")
 $st.Write($head);$st.Write($data)
 }finally{$conn.Dispose()}
 }
 if(!$p.WaitForExit(5000) -or $p.ExitCode -ne 0 -or $listener.Pending()){throw "execution $mode $case"}
 if(!$count){
 if(!$out.Result.Contains('已取消') -or (Test-Path -LiteralPath $hist)){throw 'cancel'}
 return
 }
 $file=Get-ChildItem -LiteralPath $hist -Filter 'run-*.json'|Sort-Object Name|Select-Object -Last 1
 $raw=Get-Content -LiteralPath $file.FullName -Raw
 $v=$raw|ConvertFrom-Json
 if($v.verdict -ne $verdict -or $v.telemetry.success_calls -ne $count -or $raw.Contains('FIXTURE_PRIVATE') -or $raw.Contains('127.0.0.1') -or !$out.Result.Contains($mode.ToUpperInvariant())){throw "result $mode $case $($v.verdict)"}
 if($case -eq 'mixed' -and $v.audit.fit_pct -ne 40){throw 'mixture'}
 Write-Host "PASS $mode $case $count $verdict"
 return $file.FullName
 }finally{if(!$p.HasExited){$p.Kill()};$p.Dispose()}
}
try{
 $listener.Start()
 foreach($mode in 'kbf','dfa','swap'){Test-StatRun $mode cancel 0 none}
 $k=Test-StatRun kbf enroll 120 REFERENCE
 $null=Test-StatRun kbf same 40 NO_SIGNAL @($k)
 $null=Test-StatRun kbf change 40 DIFFERENT @($k)
 $d=Test-StatRun dfa enroll 250 REFERENCE
 $b=Test-StatRun dfa alt 250 REFERENCE
 $null=Test-StatRun dfa mixed 250 DIFFERENT @($d,$b)
 $null=Test-StatRun swap ties 48 INCONCLUSIVE
 if(@(Get-ChildItem -LiteralPath $hist -File).Count -ne 7){throw 'report count'}
 Write-Host 'PASS 998 loopback requests, 7 reports, 3 cancellations'
}finally{$listener.Stop()}
