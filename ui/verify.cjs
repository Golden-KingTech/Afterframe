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
 await p.locator('#list .item button:last-child').first().click()
 await p.waitForSelector('dialog[open]',{timeout:3000})
 await shot('Share')
 await p.keyboard.press('Escape')
 }finally{await browser.close()}
})()
