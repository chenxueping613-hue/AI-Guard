// Live adaptation of demos/activity-radar. No simulated events enter this view.
const radarView = (() => {
  const root = $('radar');
  const colors = ['#baff3b','#e4e8df','#ffb84d','#78a7ff'];
  const metric = row => [row.files?.count, row.write, row.files?.flagged, row.tcp];
  const rate = n => n>0 && n<.001 ? '<0.001' : Number(n.toFixed(3)).toString();
  const format = (n,i) => n==null ? '—' : i===1 ? rate(n) : String(n);
  const category = kind => kind==='write'?1:kind==='tcp'?3:['范围外','敏感目录'].includes(kind)?2:0;
  let frames=[], held=null, selected=0, english, replay;
  const names = () => [lang('文件句柄','File handles'),lang('进程写入','Write I/O'),
                       lang('目录命中','Path flags'),lang('已连接 TCP','TCP sessions')];
  function dial(){
    const rings=[48,88,138,188,238,250].map(r=>`<circle cx="300" cy="300" r="${r}"/>`).join('');
    const ticks=Array.from({length:120},(_,i)=>`<path transform="rotate(${i*3} 300 300)" d="M300 50v${i%5?4:12}" opacity="${i%5?.5:1}"/>`).join('');
    const sectors=[[300,110,300,39],[139,388,100,484],[455,214,508,134],[465,393,503,484]];
    return `<svg viewBox="0 0 600 600" aria-hidden="true">
      <defs>
        <radialGradient id="sphereGradient" cx=".32" cy=".24" r=".78">
          <stop stop-color="#efffc9"/><stop offset=".08" stop-color="#d4ff82"/>
          <stop offset=".28" stop-color="#80a83a"/><stop offset=".58" stop-color="#26331d"/>
          <stop offset=".82" stop-color="#10150e"/><stop offset="1" stop-color="#050705"/>
        </radialGradient>
        <linearGradient id="radarBeam"><stop stop-color="#baff3b" stop-opacity=".24"/><stop offset="1" stop-color="#baff3b" stop-opacity="0"/></linearGradient>
      </defs>
      <g stroke="#424b3b" fill="none">${rings}${ticks}
        <path opacity=".45" d="M50 300H550M300 50V550M83 175L517 425M83 425L517 175"/>
      </g>
      <g class="r-sweep"><path fill="url(#radarBeam)" d="M300 300L300 50A250 250 0 0 1 500 150Z"/>
        <path stroke="#baff3b" d="M300 300V50"/></g>
      ${sectors.map(([x,y,lx,ly],i)=>`<g style="color:${colors[i]}">
        <g id="r-node${i}" stroke="currentColor" fill="none">
          <path stroke-dasharray="5 8" stroke-width="2" d="M300 300L${x} ${y}"/>
          <circle cx="${x}" cy="${y}" r="19" opacity=".65"/>
          ${i===2?`<rect x="${x-8}" y="${y-8}" width="16" height="16" fill="currentColor" transform="rotate(45 ${x} ${y})"/>`:`<circle cx="${x}" cy="${y}" r="7" fill="currentColor"/>`}
        </g>
        <text x="${lx}" y="${ly}" fill="currentColor">${names()[i]}</text></g>`).join('')}
      <circle cx="300" cy="300" r="61" fill="url(#sphereGradient)" stroke="#baff3b"/>
      <text id="r-count" x="300" y="310" fill="white"></text>
      <text x="300" y="333" fill="#e4e8df" style="font-size:15px">${lang('进程','Processes')}</text>
    </svg>`;
  }
  function setup(){
    english=en;
    root.innerHTML=`<div id="r-metrics">${names().map((label,i)=>`
      <button title="${lang('查看当前列表','Open current list')}" data-page="${['文件访问','进程 I/O','审计时间线','网络连接'][i]}" style="--accent:${colors[i]}">
        <span>${label} ↗</span><strong></strong>${i===1?'<small> MB/s</small>':''}
        <svg viewBox="0 0 100 24" aria-hidden="true"><path/></svg>
      </button>`).join('')}</div>
      <div id="r-body"><section id="r-dial"><div class="kicker">ACTIVITY RADAR</div>${dial()}
        <small id="r-scan"></small></section>
        <section id="r-side"><div class="line"><h2>${lang('采样摘录','Highlights')}</h2><small id="r-at"></small></div>
          <small class="r-explain">${lang('每类至多两条 · 点击顶部指标查看当前列表','Up to two per category · Open a metric for current data')}</small><div id="r-events"></div><div id="r-detail"></div></section></div>
      <section id="r-controls"><button id="r-hold"></button><button id="r-play" title="${lang('每秒一帧，按采样顺序回放','One sample per second')}">${lang('回放','Replay')}</button>
        <small id="r-start"></small><input type="range" min="0" step="1" id="r-range" aria-label="${lang('回看采样','Review samples')}">
        <small id="r-end"></small><button id="r-live">${lang('返回实时','Go live')}</button></section>`;
    $('r-hold').onclick=()=>{pause();draw()};
    $('r-live').onclick=()=>{live();draw()};
    $('r-range').oninput=e=>{pause();held.index=+e.target.value;selected=0;draw()};
    $('r-play').onclick=()=>{
      pause();
      if(held.index===held.rows.length-1)held.index=0;
      selected=0;
      replay=setInterval(()=>{
        if(++held.index>=held.rows.length-1) stop();
        draw();
      },1000);
      draw();
    };
    $('r-events').onclick=e=>{
      const btn=e.target.closest('[data-sample]');
      if(btn){pause();selected=+btn.dataset.sample;draw()}
    };
  }
  function stop(){clearInterval(replay);replay=null}
  function pause(){stop();held??={rows:frames,index:frames.length-1}}
  function live(){stop();held=null;selected=0}
  function draw(){
    const rows=held?.rows||frames;
    const index=held?.index??rows.length-1;
    const sample=rows[index]||{processes:null,items:[]};
    const files=sample.files;
    const values=metric(sample);
    const stale=!sample.stamp||Date.now()/1000-sample.stamp>25;
    root.classList.toggle('still',!!held||stale||!sample.processes);
    root.classList.toggle('r-held',!!held);
    const clock=row=>row?timeOnly(row.stamp):'—';
    $('r-at').textContent=(replay?lang('回放','Replay'):held?lang('已暂停','Held'):stale?lang('等待采样','Waiting'):lang('实时','Live'))+'  '+clock(rows[index]);
    $('r-count').textContent=sample.processes??'—';
    $('r-scan').textContent=files?lang('文件抽样 ','Files ')+timeOnly(files.stamp)+'  ·  '+files.observed+lang(' 个进程',' processes')+
      (files.errors?'  ·  '+files.errors+lang(' 个不可用',' unavailable'):'')+
      (files.allowed?'':lang('  ·  未设允许目录','  ·  No allowed folder')):lang('文件抽样等待中或不可用','File sample pending or unavailable');
    const history=rows.slice(0,index+1).map(metric);
    document.querySelectorAll('#r-metrics button').forEach((button,i)=>{
      button.querySelector('strong').textContent=format(values[i],i);
      $('r-node'+i).style.opacity=values[i]>0?'1':'.1';
      const peak=Math.max(.000001,...history.map(v=>v[i]||0));
      let d='',move=true;
      history.forEach((v,k)=>{
        if(v[i]==null){move=true;return}
        d+=(move?'M':'L')+(k*100/Math.max(1,index))+' '+(22-20*v[i]/peak);
        move=false;
      });
      button.querySelector('path').setAttribute('d',d);
    });
    const items=[...(files?.items||[]),...sample.items];
    const kindName=key=>({
      '范围内':lang('允许目录','Allowed'), '范围外':lang('范围外','Outside scope'),
      '敏感目录':lang('敏感目录','Sensitive'), '未设范围':lang('未设范围','No scope'),
      write:lang('进程写入','Write I/O'),tcp:'TCP'
    })[key];
    const info=([key,,,value])=>key==='write'?rate(value)+' MB/s':value;
    const list=$('r-events');
    list.innerHTML=items.map(([kind,tool,pid],i)=>`<button data-sample="${i}" aria-pressed="${i===selected}" style="--accent:${colors[category(kind)]}">
      <b>${escapeText(tool)}</b><small>PID ${escapeText(pid)}</small><span>${kindName(kind)}</span>
      <small class="r-extra">${escapeText(category(kind)===1 ? info(items[i]) : info(items[i]).split(/[\\/]/).at(-1))}</small></button>`).join('')||
      `<p>${lang('暂无可展示的活动','No activity observed')}</p>`;
    const item=items[selected];
    $('r-detail').innerHTML=item?`<small>${kindName(item[0])} · ${escapeText(item[1])} · PID ${escapeText(item[2])}</small>
      <div>${escapeText(info(item))}</div>`:'';
    const hint= item?.[0]==='write'?lang('写 I/O 包含管道和网络，不等于磁盘写入。','Write I/O includes pipes and network traffic.'):
      lang('句柄和 TCP 连接不能证明文件已上传。','An open handle and a connection do not establish an upload.');
    $('r-detail').insertAdjacentHTML('beforeend',`<small>${hint}</small>`);
    $('r-start').textContent=clock(rows[0]);
    $('r-end').textContent=clock(rows.at(-1));
    $('r-hold').textContent=lang('暂停','Pause');
    $('r-hold').disabled=!rows.length||!!held&&!replay;
    $('r-live').disabled=!held;
    $('r-play').disabled=rows.length<2;
    const slider=$('r-range');
    slider.disabled=rows.length<2;
    slider.max=Math.max(0,rows.length-1);
    slider.value=Math.max(0,index);
    slider.setAttribute('aria-valuetext',clock(rows[index]));
  }
  return {
    get english(){return english},
    update(rows,changed){
      frames=rows||[];
      if(changed)setup();
      if(changed||!frames.length)live();
      if(!held)draw();
    },
    leave(){live();frames=[];root.replaceChildren()}
  };
})();
