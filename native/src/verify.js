(()=>{
 const command=window.pywebview.api.command;
 const pages=groups.flatMap(g=>g[4]), draw=window.refresh;
 let i=0;
 window.addEventListener("error",()=>command("failed"));
 window.refresh=d=>{
   if(d.page!==pages[i])return;
   try {
     for(const en of [false,true])for(const theme of ["dark","light"]){
       draw({...d,en,theme});
       if(d.page==='设置' && (!document.getElementById('guardState')?.textContent || !document.getElementById('volumeLimit') || !document.querySelector('[data-action=protect]') || d.protection.mode!=='observe'))throw Error();
       if(String(d.status).includes("采样异常"))throw Error();
       if(!document.querySelector("h1")?.innerText || current!==pages[i])throw Error();
     }
     if(++i===pages.length)command(i===32?"verified":"failed");
     else command("page",pages[i]);
   } catch(e){command("failed");}
 };
})();
