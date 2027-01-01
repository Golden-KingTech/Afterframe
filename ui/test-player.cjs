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
   await wait(()=>s.files.length===1,'fixture missing')
   finish();go('Clips')
   await wait(()=>document.querySelector('.thumb video')?.readyState>=2,'thumbnail')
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
   post('export',s.files[0].key,{start:2,end:6,x:210,y:0,w:540,h:540,width:480,height:480,volume:50,fadeIn:1,fadeOut:1,mb:1,mbps:4,fps:30})
   await wait(()=>s.files.length===2||s.exportError||s.error,'export')
   if(s.exportError||s.error)throw Error(s.exportError||s.error)
   let result=s.files.find(f=>f.name.startsWith('Edit '))
   if(!result||result.bytes>1000000)throw Error('size cap')
   category='All';go('Clips');preview(s.files.indexOf(result))
   await wait(()=>v.readyState>=2,'edited playback')
   if(Math.abs(v.duration-4)>.18||v.videoWidth!==480||v.videoHeight!==480)throw Error('trim or crop failed')
   $('theater').close()
   go('Overlay');document.querySelector('.toolbar .primary').click()
   post('probe',0,'PASS thumbnail playback seek trash restore')
 }catch(e){post('probe',0,'FAIL '+e.message)}
})()
`
const file='ui/index.html',rust='src/studio.rs'
if(process.env.GITHUB_ACTIONS!=='true')throw Error('CI only')
fs.copyFileSync(file,file+'.original');fs.copyFileSync(rust,rust+'.original')
fs.writeFileSync(file,fs.readFileSync(file,'utf8').replace('</script>',code+'</script>'))
fs.writeFileSync(rust,fs.readFileSync(rust,'utf8').replace(' "painted"=>',' "probe"=>{log(v["data"].as_str().unwrap());command(WINDOW.get(),QUIT);},\n "painted"=>'))
