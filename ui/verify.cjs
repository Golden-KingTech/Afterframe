const {chromium}=require('playwright-core'),fs=require('fs')
;(async()=>{
 const browser=await chromium.launch({channel:'msedge'})
 try{
 const p=await browser.newPage({viewport:{width:1180,height:760}})
 p.on('pageerror',err=>{console.error(err);process.exitCode=1})
 await p.goto(require('url').pathToFileURL(__dirname+'/index.html').href)
 fs.mkdirSync('preview',{recursive:true})
 const shot=async name=>{await p.waitForTimeout(650);await p.screenshot({path:'preview/'+name+'.png'})}
 await shot('Studio')
 for(let page of ['Clips','Overlay','Highlights','Capture','Advanced','Keybinds']){await p.evaluate(n=>go(n),page);await shot(page)}
 await p.setViewportSize({width:900,height:610});await shot('Compact');await p.setViewportSize({width:1180,height:760})
 await p.click('#b0')
 for(const button of ['middle','right','left'])await p.mouse.down({button})
 for(const button of ['middle','right','left'])await p.mouse.up({button})
 if(!await p.evaluate(()=>listening===-1&&draft.keys[0]==='Ctrl+F10'))throw Error('duplicate chord')
 await p.click('#b2')
 for(const button of ['middle','right','left'])await p.mouse.down({button})
 for(const button of ['middle','right','left'])await p.mouse.up({button})
 if(!await p.evaluate(()=>listening===-1&&draft.keys[2]==='LMB+RMB+MMB'))throw Error('chord failed')
 await p.evaluate(()=>go('Clips'))
 await p.locator('#list .share').first().click()
 await p.waitForSelector('dialog[open]',{timeout:3000})
 await shot('Share')
 await p.keyboard.press('Escape')
 await p.evaluate(async()=>{
  let c=document.createElement('canvas');c.width=960;c.height=540
  let im=new Image;im.src=getComputedStyle(document.documentElement).getPropertyValue('--lens').trim().slice(4,-1).replaceAll('"','');await im.decode()
  const ctx=c.getContext('2d'),stream=c.captureStream(24),chunks=[],r=new MediaRecorder(stream)
  const blob=new Promise(resolve=>{r.ondataavailable=e=>chunks.push(e.data);r.onstop=()=>resolve(new Blob(chunks,{type:'video/webm'}))})
  r.start()
  for(let i=0;i<65;i++){ctx.drawImage(im,-80+i,-60,1110,640);await new Promise(ok=>setTimeout(ok,42))}
  r.stop();let f=await blob,arr=new Uint8Array(await f.arrayBuffer())
  let u=URL.createObjectURL(f)
  s.files[0].src=u;go('Clips');beginEdit(0)
 })
 await p.waitForFunction(()=>ready,null,{timeout:5000})
 await p.evaluate(()=>{aspect('1:1');trim('start',.3);trim('end',2.1);switchTool('Crop')})
 await shot('Editor')
 await p.click('#tabSize');await p.click('[data-budget="10"]');await shot('Size')
 await p.evaluate(()=>cut.close())
 }finally{await browser.close()}
})()
