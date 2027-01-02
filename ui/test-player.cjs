// Instrument an isolated CI checkout for a debug-only run. The release uses the untouched UI.
const fs=require('fs')
const code=String.raw`
;(async()=>{
 const wait=async (fn,label)=>{
   for(let i=0;i<320;i++){if(fn())return;await new Promise(r=>setTimeout(r,100))}
   const v=$('player')
   throw Error([label,v.readyState,v.networkState,v.currentSrc,v.error?.message,s.files.length,$('toast').textContent].join(' | '))
 }
 try{
   await wait(()=>s.files.length>0,'fixture missing')
   if(s.files.length===2){
     if(s.on||s.config.seconds!==900||!s.updater.auto||hud.corner!==4||!hud.full)throw Error('state lost')
     await new Promise(r=>setTimeout(r,1500))
     post('autoUpdate',0,true)
     await wait(()=>s.updater.phase==='queued','second update queued')
     post('probe',0,'PASS thumbnail playback seek trash restore and restart')
     return
   }
   finish()
   for(const n of [180,300,60,900]){
     document.querySelector('[data-duration="'+n+'"]').click()
     await wait(()=>s.target===n&&s.config.seconds===n,'duration '+n)
   }
   go('Clips')
   await wait(()=>document.querySelector('.thumb canvas')&&!document.querySelector('.thumb video').hasAttribute('src'),'thumbnail')
   document.querySelector('.thumb').click()
   const v=$('player')
   await wait(()=>v.readyState>=2,'player')
   v.pause();v.currentTime=7
   await wait(()=>!v.seeking&&v.currentTime>=6.95,'seek')
   $('remove').click()
   await wait(()=>s.files.length===1&&s.files[0].trash,'trash')
   category='Trash';clips()
   document.querySelector('#list .move').click()
   await wait(()=>s.files.length===1&&!s.files[0].trash,'restore')
   beginEdit(0)
   await wait(()=>ready,'editor')
   aspect('1:1');trim('start',2);trim('end',6);change('edge',480);change('mb',1);change('mbps',4);change('volume',50);change('fadeIn',1);change('fadeOut',1)
   exportEdit()
   await wait(()=>s.files.length===2||s.exportError||s.error,'export')
   if(s.exportError||s.error)throw Error(s.exportError||s.error)
   let result=s.files.find(f=>f.name.startsWith('Edit '))
   if(!result||result.bytes>1000000)throw Error('size cap')
   cut.close();category='All';go('Clips');preview(s.files.indexOf(result))
   await wait(()=>v.readyState>=2,'edited playback')
   if(Math.abs(v.duration-4)>.18||v.videoWidth!==480||v.videoHeight!==480)throw Error('trim or crop failed')
   $('theater').close()
   go('Overlay');hudMode(2);hud.corner=4;document.querySelector('.toolbar .primary').click()
   $('hudPower').click()
   await wait(()=>s.hudOn,'native overlay')
   $('hudPower').click()
   await wait(()=>!s.hudOn,'hide native overlay')
   go('Advanced')
   $('checkUpdate').click()
   await wait(()=>$('installUpdate')&&!$('installUpdate').disabled,'release available')
   $('autoUpdate').click()
   await wait(()=>s.updater.auto&&s.updater.phase==='queued','background verification')
   if(!$('installUpdate').textContent.includes('Restart now'))throw Error('queued update action')
   $('installUpdate').click()
   await wait(()=>s.updater.phase==='error'||s.error,'waiting for restart '+s.updater.phase)
   throw Error(s.updater.error||s.error)
 }catch(e){post('probe',0,'FAIL '+e.message)}
})()
`
const file='ui/index.html',rust='src/studio.rs'
if(process.env.GITHUB_ACTIONS!=='true')throw Error('CI only')
fs.copyFileSync(file,file+'.original');fs.copyFileSync(rust,rust+'.original')
fs.writeFileSync(file,fs.readFileSync(file,'utf8').replace('</script>',code+'</script>'))
fs.writeFileSync(rust,fs.readFileSync(rust,'utf8').replace(' "painted"=>',' "probe"=>{log(v["data"].as_str().unwrap());command(WINDOW.get(),QUIT);},\n "painted"=>'))
// Only the debug smoke build substitutes its own binary for a new version.
// Exercise check, IPC, verification, replacement, re-launch and backup removal.
const updateFile='src/update.rs'
fs.copyFileSync(updateFile,updateFile+'.original')
fs.writeFileSync(updateFile,fs.readFileSync(updateFile,'utf8').replace('    use std::process::Stdio;',`
    if cfg!(debug_assertions) {
        let bytes=std::fs::read(std::env::current_exe().unwrap()).unwrap();
        if address==LATEST {
            return Ok(serde_json::json!({"tag_name":"v9.9.9","body":"- Local upgrade test","assets":[{"name":FILE,"size":bytes.len(),"digest":format!("sha256:{}",sha256(&bytes))}]}).to_string().into_bytes());
        }
        progress(bytes.len());
        return Ok(bytes);
    }
    use std::process::Stdio;`))
