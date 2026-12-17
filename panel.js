const $ = id=>document.getElementById(id);
const escapeText = value=>String(value??'').replaceAll('&','&amp;').replaceAll('<','&lt;').replaceAll('>','&gt;').replaceAll('"','&quot;');
const groups=[
 ['总览','监测总览','Overview','e80f',['总览']],
 ['活动雷达','活动雷达','Activity Radar','e898',['活动雷达']],
 ['工具中心','工具中心','Applications','e71d',['工具中心','进程树','软件版本']],
 ['资源排行','资源监控','Performance','e9d9',['资源排行','进程 I/O','硬盘健康','资源历史','历史统计','用量报告','用量趋势']],
 ['网络连接','网络活动','Network','e774',['网络连接','连接流量','流量核算']],
 ['审计时间线','访问审计','Audit','e8a5',['审计时间线','文件访问','文件溯源','任务日志']],
 ['隐私保护','隐私保护','Privacy','e72e',['隐私保护','风险分析']],
 ['空间分析','存储管理','Storage','e8b7',['空间分析','缓存清理','重复文件']],
 ['项目恢复','项目保护','Recovery','e8a5',['项目恢复','文件差异']],
 ['报警记录','报警记录','Alerts','ea8f',['报警记录']],
 ['设置','设置','Settings','e713',['设置']]
];
const translations={'用量趋势':'Trends','软件版本':'Versions','工具中心':'Applications','进程树':'Processes','隐私保护':'Privacy','连接流量':'Live TCP','风险分析':'Findings','文件溯源':'File evidence','重复文件':'Duplicates','项目恢复':'Checkpoints','文件差异':'Changes','用量报告':'Usage','资源排行':'Resources','进程 I/O':'Process I/O','硬盘健康':'Disk health','资源历史':'Session','历史统计':'Daily totals','网络连接':'Connections','流量核算':'Traffic report','审计时间线':'Timeline','文件访问':'File access','任务日志':'Task logs','空间分析':'Storage','缓存清理':'Cleanup'};
const actionNames={'选择程序启动':'Launch program','打开程序目录':'Open folder','暂停 15 秒':'Pause 15s','恢复进程':'Resume','请求关闭':'Close window','启用 TCP 统计':'Enable TCP counters','选择项目并保护':'Protect folder','停止监听':'Stop watching','导入事件 CSV':'Import events','导出列表':'Export','每日写入预算':'Daily budget','新增恢复点':'Snapshot','比较恢复点':'Compare','备份额度':'Quota','回收旧点':'Recycle snapshot','清理过期点':'Prune snapshots','预览差异':'Preview diff','恢复选中文件':'Restore selected','恢复全部可恢复项':'Restore changes','扫描项目副本':'Find duplicates','回收选中副本':'Recycle copy','导入用量账单':'Load bill','按日':'Daily','按周':'Weekly','按月':'Monthly','检查可用更新':'Check updates'};
const tones=['#c1ff37','#e1e5dc','#c1ff37','#d6ddd3'];
const icon=code=>window.vector(code);
const send=(action,arg=null)=>window.pywebview.api.command(action,arg);
const navBtn=(page,text,style='')=>'<button class="'+style+'" data-page="'+page+'">'+text+'</button>';
const action=(code,label,arg='')=>'<button class="action" data-action="'+code+'" data-value="'+escapeText(arg)+'">'+escapeText(label)+'</button>';
let data, current, en=false, order=-1, ascending=false, lastArt='', lastPoints='';
const lang=(zh,eng)=>en?eng:zh;
const timeOnly=stamp=>new Date(stamp*1000).toTimeString().slice(0,8);
function canvasContext(canvas){
 const scale=Math.min(2,devicePixelRatio*1.5);
 const {width,height}=canvas.getBoundingClientRect();
 canvas.width=width*scale; canvas.height=height*scale;
 const ctx=canvas.getContext('2d');ctx.scale(scale,scale);return [ctx,width,height];
}
function energyField(warning){
 const [ctx,w,h]=canvasContext($('art'));
 const size=h/270;
 const ink=warning?'#ffa34b':'#c2ff32';
 const glow=ctx.createRadialGradient(w*.77,h*.64,0,w*.77,h*.64,w*.43);
 glow.addColorStop(0,ink+'25');glow.addColorStop(1,ink+'00');
 ctx.fillStyle=glow;ctx.fillRect(0,0,w,h);
 ctx.save();
 for(let i=0;i<w;i+=16)for(let j=0;j<h;j+=16){
    if(i<w*.37)continue;
    ctx.fillStyle='rgba(210,242,183,'+(.06+.1*(i/w))+')';ctx.fillRect(i,j,1,1);
 }
 const x0=w*.31;
 const length=w-x0;
 function curve(u,v){
   const a=Math.exp(-Math.pow((u-.37-.27*v)/.17,2));
   const b=Math.exp(-Math.pow((u-.88-.19*v)/.19,2));
   const c=Math.sin(u*9.2+v*4.3);
   return h*(.63+.53*v-.57*a-.35*b+c*.12);
 }
 const paths=[];
 for(let row=0;row<105;row++){
   const v=row/104;
   const path=new Path2D();
   for(let i=0;i<=260;i++){
     const u=i/260;
     path.lineTo(x0+length*u,curve(u,v));
   }
   paths.push(path);
 }
 const tint=ctx.createLinearGradient(x0,0,w,0);
 tint.addColorStop(0,ink+'00');tint.addColorStop(.2,ink+'50');tint.addColorStop(.43,ink);
 tint.addColorStop(.64,'#f0ffd5');tint.addColorStop(.86,ink);tint.addColorStop(1,ink+'78');
 for(let i=0;i<paths.length;i++){
   const weight=Math.pow(Math.cos(i*.046),4);
   ctx.globalAlpha=.16+weight*.59;
   ctx.strokeStyle=tint;ctx.lineWidth=(.56+weight*.54)*size;
   if(i%21===0){ctx.shadowColor=ink;ctx.shadowBlur=10;ctx.lineWidth=1.8;}
   ctx.stroke(paths[i]);ctx.shadowBlur=0;
 }
 for(let i=0;i<2000;i++){
    const u=(Math.sin(i*78.33)*456.34)%1;
    const v=(i*0.618)%1;
    if(u<.2)continue;
    const p=curve(u,v)+(Math.sin(i*7.73)*56)*(1-v);
    ctx.globalAlpha=.18+v*.57;ctx.fillStyle=ink;
    ctx.fillRect(x0+length*u,p,1.35,1.35);
 }
 ctx.restore();
}
const charts=new Map();
function spark(node,values,color){
 let chart=charts.get(node);
 if(!chart){
   chart=graphInit(node,null,{renderer:'canvas'});
   charts.set(node,chart);
 }
 chart.resize({silent:true});
 chart.setOption({
   animation:false,grid:{top:6,bottom:2,left:0,right:0},
   xAxis:{type:'category',show:false,boundaryGap:false,data:values.map(v=>timeOnly(v[0]))},
   yAxis:{type:'value',show:false,min:0},
   tooltip:{trigger:'axis',confine:true,appendToBody:true,backgroundColor:'#202222',textStyle:{color:'#fff',fontSize:12},borderColor:'#4e504f',
      formatter:points=>points[0].name+'   '+points[0].value.toFixed(3)+' MB/s'},
   series:[{type:'line',data:values.map(v=>v[1]),smooth:.24,showSymbol:values.length===1,symbolSize:5,
     itemStyle:{color},lineStyle:{color,width:2},areaStyle:{color:{type:'linear',x:0,y:0,x2:0,y2:1,colorStops:[{offset:0,color:color+'58'},{offset:1,color:color+'00'}]}}}]
 });
}
function overview(){
 const tools=Object.entries(data.stats).filter(([,v])=>v[0]).sort((a,b)=>b[1][2]-a[1][2]);
 const latest=data.history.at(-1);
 const stale=!latest||Date.now()/1000-latest[0]>25;
 const warning=stale||data.paused>0;
 const key=[warning,innerWidth,innerHeight].join();
 if(lastArt!==key){energyField(warning);lastArt=key}
 const counts=[[tools.length,lang('活跃工具','Active apps')],[tools.reduce((a,t)=>a+t[1][0],0),lang('监测进程','Processes')],[tools.reduce((a,t)=>a+t[1][3],0),lang('网络连接','Connections')],[data.alerts,lang('报警记录','Alert log')]];
 const headline=stale?lang('等待采样','Awaiting data'):data.paused?lang('进程已暂停','Process paused'):lang('实时监测中','Monitoring active');
 $('signal').innerHTML='<div class="kicker">LIVE TELEMETRY</div><h2>'+headline+'</h2><p>'+lang('本机已发现 '+data.discovered+' 项工具及命令入口',data.discovered+' local tools and command entries')+'</p><div id="counts">'+counts.map(([n,l])=>'<div class="count"><b>'+n+'</b><small>'+l+'</small></div>').join('')+'</div>';
 const cardKey=[latest?.[0],innerWidth,innerHeight].join();
 if(lastPoints!==cardKey){
   const names=en?['AI write I/O','Disk writes','Host upload','Host download']:['AI 进程写入','整机磁盘写入','整机上传','整机下载'];
   const codes=['e9d9','e8b7','e898','e896'];
   const pages=['进程 I/O','硬盘健康','网络连接','网络连接'];
   if(!$('cards').children.length){
     $('cards').innerHTML=names.map((name,i)=>'<article class="tile" style="--tone:'+tones[i]+'"><button data-page="'+pages[i]+'" class="line">'+name+icon(codes[i])+'</button><div><strong></strong><small>MB/s</small></div><div class="spark"></div></article>').join('');
   }
   document.querySelectorAll('.tile').forEach((tile,i)=>{
     const value=latest?.[1][i];
     tile.querySelector('strong').textContent=value==null?'—':value.toFixed(2);
     spark(tile.querySelector('.spark'),data.history.slice(-60).filter(p=>p[1][i]!=null).map(p=>[p[0],p[1][i]]),tones[i]);
   });
   lastPoints=cardKey;
 }
 function head(title,page){return '<div class="head"><h2>'+title+'</h2>'+navBtn(page,lang('查看全部  ›','View all  ›'),'link')+'</div>'}
 const names=en?['App','Processes','Write MB/s','TCP','Files']:['工具名称','进程数','写入 MB/s','连接数','打开文件'];
 $('apps').innerHTML=head(lang('活跃工具','Active apps'),'工具中心')+'<table><thead><tr>'+names.map(n=>'<th>'+n+'</th>').join('')+'</tr></thead><tbody>'+tools.slice(0,5).map(([name,v],i)=>'<tr><td><div class="app"><i style="--tone:'+(name==='Codex'?tones[0]:tones[1])+'">'+icon(name==='Codex'?'e943':name==='ChatGPT'?'e7fc':'e8f1')+'</i>'+escapeText(name)+'</div></td><td>'+v[0]+'</td><td>'+v[2].toFixed(3)+'</td><td>'+v[3]+'</td><td>'+(data.files?v[4]:'—')+'</td></tr>').join('')+'</tbody></table>'+(tools.length?'':'<div class="empty">'+lang('暂无活跃工具','No active tools')+'</div>');
 const events=new Map();
 for(const row of data.timeline){
   const key=row[2]+' '+row[3];
   if(!events.has(key)) events.set(key,row);
 }
 $('feed').innerHTML=head(lang('访问动态','File activity'),'审计时间线')+([...events.values()].slice(0,3).map(row=>'<div class="event"><i style="--tone:'+(row[1]==='敏感目录'?'#ff9e64':'#baff3b')+'">'+icon('e8a5')+'</i><div><b>'+escapeText(row[7].split(/[\\/]/).pop())+'</b><small>'+escapeText(row[2].split(' / ')[0])+' · '+escapeText(row[4])+'</small></div><small>'+escapeText(row[0].slice(6,14))+'</small></div>').join('')||'<div class="empty">'+escapeText(data.audit)+'</div>');
}
function toggle(action,key,name,on,sub=''){
 return '<button class="rule" data-action="'+action+'" data-value="'+key+'" role="switch" aria-checked="'+on+'"><div>'+escapeText(name)+'<small>'+escapeText(sub)+'</small></div><i class="switch '+(on?'on':'')+'"></i></button>';
}
function details(changed){
 if(data.rules){
   $('details').innerHTML='<section class="rules">'+data.rules.map(([n,p,v],i)=>toggle('rule',i,n,v,p)).join('')+'</section><p id="note">'+lang('监测命中时提醒。可在文件访问页配置其他目录。','Alerts only. Configure other directories in File access.')+'</p>';
   return;
 }
 if(data.settings){
   const [write,up,auto,boot]=data.settings;
   if(changed){
     $('details').innerHTML='<section style="padding:24px"><h2>'+lang('报警阈值','Alert thresholds')+'</h2><div class="toolbar"><label>'+lang('进程写入','Process writes')+' MB/s<input id="write" type="number" min="1" max="9999999" value="'+escapeText(write)+'"></label><label>'+lang('整机上传','Host upload')+' MB/s<input id="up" type="number" min="1" max="9999999" value="'+escapeText(up)+'"></label><label>Language<select id="language"><option>简体中文</option><option>English</option></select></label></div>'+action('save',lang('保存设置','Save'))+'<div id="flags"></div><div class="toolbar">'+action('button',lang('立即恢复','Resume'),lang('立即恢复','Resume'))+action('button',lang('导出 CSV','Export CSV'),lang('导出 CSV','Export CSV'))+action('tray',lang('隐藏到托盘','Minimize to tray'))+action('mini',lang('切换悬浮窗','Mini monitor'))+action('configOut',lang('导出配置','Export settings'))+action('configIn',lang('导入配置','Import settings'))+'</div><p id="configNote"></p></section>';
     $('language').selectedIndex=Number(en);
   }
   $('configNote').textContent=data.configNote;
   $('flags').innerHTML=toggle('auto','',lang('连续三次超限后暂停写入进程 15 秒','Pause after three write alerts'),auto)+toggle('boot','',lang('登录时启动','Launch at login'),boot);
   return;
 }
 if(!data.rows)return;
 if(changed){
   const filter=current==='审计时间线'?'<select id="filter">'+['全部','敏感目录','范围外','4663','关联 TCP'].map(s=>'<option>'+s+'</option>').join('')+'</select>':'';
   $('details').innerHTML='<div class="toolbar">'+data.actions.map(s=>action('button',en?(actionNames[s]||s):s,s)).join('')+filter+'<input id="search" placeholder="'+lang('筛选当前列表','Filter results')+'"></div><div id="note"></div><section class="scroll"><table><thead></thead><tbody></tbody></table></section>';
   $('search').oninput=drawRows;
   if($('filter'))$('filter').onchange=e=>send('filter',e.target.value);
 }
 $('note').textContent=data.note;
 if(current==='空间分析'&&data.rows.length){
   let map=$('spaceMap');
   if(!map){map=document.createElement('div');map.id='spaceMap';$('note').after(map)}
   const sizes=new Map();
   for(const [,tool,kind,count,mb] of data.rows){
      if(Number(mb)>0)sizes.set(tool,(sizes.get(tool)||0)+Number(mb));
   }
   map.innerHTML=[...sizes].sort((a,b)=>b[1]-a[1]).map(([name,mb],i)=>{
      const label=escapeText(name)+'  '+mb.toFixed(1)+' MB';
      return '<span title="'+label+'" style="flex:'+mb+';background:color-mix(in srgb,var(--cyan) '+(85-i%5*12)+'%,#30342e)">'+label+'</span>';
   }).join('');
 }
 let report=$('report');
 if(!report){
   report=document.createElement('div');report.id='report';$('details').append(report);
 }
 if(data.preview)report.innerHTML='<pre>'+escapeText(data.preview)+'</pre>';
 else if(data.ledger?.length)report.innerHTML='<table><tr><th>日期</th><th>工具</th><th>币种</th><th>Token</th><th>费用</th></tr>'+data.ledger.map(row=>'<tr>'+row.map(s=>'<td>'+escapeText(s)+'</td>').join('')+'</tr>').join('')+'</table>';
 else report.replaceChildren();
 if(changed||!window.getSelection().toString())drawRows();
}
function drawRows(){
 const term=$('search').value.toLowerCase();
 const rows=data.rows.filter(row=>row.join(' ').toLowerCase().includes(term));
 if(order>=0)rows.sort((a,b)=>String(a[order+1]).localeCompare(String(b[order+1]),undefined,{numeric:true})*(ascending?1:-1));
 document.querySelector('#details thead').innerHTML='<tr>'+data.head.map((s,i)=>'<th data-sort="'+i+'">'+escapeText(s)+(order===i?(ascending?' ↑':' ↓'):'')+'</th>').join('')+'</tr>';
 const act=data.extra?'select':current==='缓存清理'?'check':current==='工具中心'?'details':'';
 document.querySelector('#details tbody').innerHTML=rows.map(([key,...vals])=>'<tr class="'+(data.extra&&key===data.selected?'picked':'')+'" '+(act?'style="cursor:pointer" data-action="'+act+'" data-value="'+escapeText(key)+'"':'')+'>'+vals.map(value=>'<td>'+escapeText(value)+'</td>').join('')+'</tr>').join('')||'<tr><td class="empty" colspan="'+data.head.length+'">'+lang('暂无记录','No records')+'</td></tr>';
}
window.refresh=payload=>{
 data=payload;
 en=data.en;
 const changed=current!==data.page || (current==='活动雷达' && radarView.english!==en);
 if(changed){
   current=data.page;order=-1;lastPoints='';lastArt='';
   const group=groups.find(row=>row[4].includes(current));
   const link=row=>navBtn(row[0],(row[0]==='活动雷达'?'<svg width="18" height="18" viewBox="0 0 20 20" fill="none" stroke="currentColor" stroke-width="1.5"><circle cx="10" cy="10" r="8"/><circle cx="10" cy="10" r="4"/><path d="M10 10L17 3"/></svg>':icon(row[3]))+row[en?2:1],row===group?'active':'');
   document.querySelector('nav').innerHTML=groups.slice(0,-1).map((row,i)=>(i===0?'<div class="group">'+lang('工作台','WORKSPACE')+'</div>':i===5?'<div class="group">'+lang('安全管理','SECURITY')+'</div>':'')+link(row)).join('');
   $('foot').innerHTML=link(groups.at(-1));
   $('title').innerHTML='<h1>'+group[en?2:1]+'</h1><div class="line"><span id="live" class="live"></span><span class="clock"></span><button data-page="报警记录" aria-label="Alerts">'+icon('ea8f')+'</button></div>';
   $('sub').innerHTML=group[4].length>1?group[4].map(p=>navBtn(p,en?translations[p]:p,p===current?'chosen':'')).join(''):'';
   $('home').style.display=current==='总览'?'grid':'none';
   $('details').hidden=current==='总览'||current==='活动雷达';
   $('radar').hidden=current!=='活动雷达';
   if(current!=='活动雷达')radarView.leave();
   document.querySelector('main').scrollTop=0;
 }
 const stamp=data.history.at(-1)?.[0];
 const live=stamp&&Date.now()/1000-stamp<25;
 $('live').innerHTML='<span class="dot"></span>'+(live?lang('采集中','Live'):lang('等待采样','Waiting'));
 $('live').style.color=live?'var(--green)':'#ffc16e';
 document.querySelector('.clock').textContent=stamp?timeOnly(stamp):'—';
 if(current==='活动雷达')radarView.update(data.radar,changed);
 else if(current==='总览')overview();else details(changed);
}
document.addEventListener('click',e=>{
 const btn=e.target.closest('[data-page],[data-action],[data-sort]');
 if(!btn)return;
 const {page,action,value,sort}=btn.dataset;
 if(page)return send('page',page);
 if(sort!=null){ascending=order===Number(sort)?!ascending:false;order=Number(sort);drawRows();return}
 if(action==='save'){
   if(!$('write').reportValidity()||!$('up').reportValidity())return;
   return send('save',[$('write').value,$('up').value,$('language').selectedIndex]);
 }
 send(action,value);
});
let timer;
window.onresize=()=>{clearTimeout(timer);timer=setTimeout(()=>{if(current==='总览')overview()},120)};

