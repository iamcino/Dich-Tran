// Optional research test: actual Chromium/Host, local Playwright only.
// Usage: node web-full/layout-pilot.mjs <Host> <Chrome> <baseline root> <evidence dir>
import assert from 'node:assert/strict';
import {createRequire} from 'node:module';
import {createGateway} from './gateway.mjs';
import {mkdtemp,rm,mkdir,writeFile,readFile} from 'node:fs/promises';
import {tmpdir} from 'node:os';
import {join,resolve} from 'node:path';
const {chromium}=createRequire(import.meta.url)('playwright');
const [host,exe,baseArg,outArg]=process.argv.slice(2);
if(!host||!exe||!baseArg||!outArg)throw Error('Host Chrome baseline evidence');
const paths={baseline:join(resolve(baseArg),'web-full/dist'),candidate:resolve('web-full/dist')};
const out=resolve(outArg);await mkdir(out,{recursive:true});
const root=await mkdtemp(join(tmpdir(),'dt-layout-pilot-'));
const gates={};let browser;
const report={layout:{},interaction:{},cold:{},checks:[]};
const p95=a=>[...a].sort((x,y)=>x-y)[Math.ceil(a.length*.95)-1];
const median=a=>[...a].sort((x,y)=>x-y)[Math.floor(a.length/2)];
const near=(a,b)=>['x','y','width','height'].every(k=>Math.abs(a[k]-b[k])<1.1);
const inside=(r,w,h)=>r.x>=-.5&&r.y>=-.5&&r.right<=w+.5&&r.bottom<=h+.5;
const ready=page=>page.waitForFunction(()=>!document.getElementById('menuLocal').disabled,{},{timeout:60000});
const settled=page=>page.waitForFunction(()=>!document.getElementById('new').disabled,{},{timeout:60000});
const ply=async(page,n)=>{await page.waitForFunction(n=>document.getElementById('plyLabel').textContent===n+' nước',n,{timeout:60000});await settled(page)};
const metrics=page=>page.evaluate(()=>{
 const box=id=>{const r=document.getElementById(id).getBoundingClientRect();return r.toJSON()};
 return {w:innerWidth,h:innerHeight,pageHeight:document.documentElement.scrollHeight,bodyHeight:document.body.scrollHeight,scrollY:scrollY,width:document.documentElement.scrollWidth,
   board:box('boardWrap'),red:box('redClock'),black:box('blackClock'),undo:box('undo'),flip:box('flip'),
   info:document.getElementById('matchInfoOpen')?box('matchInfoOpen'):null,
   canvas:{w:document.querySelector('canvas').width,h:document.querySelector('canvas').height}};
});
async function at(page,from,to){
 const keys=[];
 while(from%9!==to%9){const right=from%9<to%9;keys.push(right?'ArrowRight':'ArrowLeft');from+=right?1:-1}
 while(Math.floor(from/9)!==Math.floor(to/9)){const down=Math.floor(from/9)<Math.floor(to/9);keys.push(down?'ArrowDown':'ArrowUp');from+=down?9:-9}
 keys.push('Enter');
 await page.locator('#board').focus();
 for(const key of keys)await page.keyboard.press(key);
 return to;
}
async function start(page,covered=false){
 await page.locator(covered?'#menuCovered':'#menuLocal').click();await page.waitForFunction(()=>document.getElementById('gameShell').dataset.screen==='setup');
 if(covered)await page.locator('#coveredOpponent').selectOption('local');
 await page.locator('#control').selectOption('600+5');
 await page.locator('#new').click();
 await page.waitForFunction(()=>document.getElementById('gameShell').dataset.screen==='game');
 await ply(page,0);
}
try{
 for(const [tag,dist] of Object.entries(paths))gates[tag]=await createGateway({exe:resolve(host),dataRoot:join(root,tag),dist,publicIntake:false});
 browser=await chromium.launch({executablePath:resolve(exe),headless:true,args:['--no-sandbox','--disable-gpu','--disable-background-networking']});
 for(const tag of ['baseline','candidate']){
  const context=await browser.newContext({viewport:{width:390,height:844},deviceScaleFactor:1,acceptDownloads:true});
  const page=await context.newPage();page.on('dialog',d=>d.accept());
  const errors=[];page.on('pageerror',e=>errors.push(e.message));
  const startMs=Date.now();await page.goto(gates[tag].url,{waitUntil:'domcontentloaded'});await ready(page);
  report.cold[tag]={readyMs:Date.now()-startMs,resource:await page.evaluate(()=>performance.getEntriesByType('resource').filter(x=>x.name.endsWith('/engine.wasm')).map(x=>({duration:x.duration,transfer:x.transferSize,encoded:x.encodedBodySize,decoded:x.decodedBodySize})))};
  assert.equal(errors.length,0,errors.join('\n'));
  if(tag==='candidate'){
   await page.locator('#materialsOpen').click();assert.equal(await page.locator('#toolsPanel').evaluate(x=>x.open),true);assert.equal(await page.locator('#mainMenu').isVisible(),true);
   await page.keyboard.press('Escape');await page.waitForFunction(()=>!document.getElementById('toolsPanel').open);assert.equal(await page.evaluate(()=>document.activeElement.id),'materialsOpen');
  }
  await start(page);assert.match(await page.locator('#redClock').innerText(),/^[0-9]+:[0-9]{2}$/);
  // Measure actual frame callbacks during one confirmed move on the same board.
  await page.evaluate(()=>{window.dtFrames=[];window.dtStop=false;function tick(t){window.dtFrames.push(t);if(!window.dtStop)requestAnimationFrame(tick)}requestAnimationFrame(tick)});
  let focus=85;focus=await at(page,focus,70);focus=await at(page,focus,67);await ply(page,1);
  const intervals=await page.evaluate(()=>{window.dtStop=true;return window.dtFrames.slice(1).map((t,i)=>t-window.dtFrames[i])});
  focus=await at(page,focus,19);focus=await at(page,focus,22);await ply(page,2);
  const interaction=await page.evaluate(async()=>{
   const board=document.getElementById('board'),journal=document.getElementById('history'),row=journal.firstElementChild;
   let added=0,removed=0;const observer=new MutationObserver(rs=>{for(const r of rs){added+=r.addedNodes.length;removed+=r.removedNodes.length}});
   observer.observe(journal,{childList:true});const samples=[];
   for(let i=0;i<24;i++){
    const start=performance.now();
    board.dispatchEvent(new KeyboardEvent('keydown',{key:i%2?'ArrowLeft':'ArrowRight',bubbles:true,cancelable:true}));
    samples.push(performance.now()-start);
   }
   await Promise.resolve();observer.disconnect();return {samples,added,removed,retained:row===journal.firstElementChild};
  });
  report.interaction[tag]={handlerMedian:median(interaction.samples),handlerP95:p95(interaction.samples),journalAdded:interaction.added,journalRemoved:interaction.removed,retained:interaction.retained,frameIntervals:intervals.length,frameP95:p95(intervals),canvas:(await metrics(page)).canvas};
  assert.equal(errors.length,0,errors.join('\n'));report.layout[tag]=[];
  for(const [width,height] of [[320,640],[390,844],[844,900],[1280,720],[844,390],[960,540]]){
   await page.setViewportSize({width,height});await page.waitForTimeout(100);
   const before=await metrics(page);report.layout[tag].push(before);
   await page.screenshot({path:join(out,tag+'-'+width+'x'+height+'.png')});
   if(tag==='candidate'){
    assert.ok(inside(before.board,width,height),JSON.stringify(before));
    assert.ok(inside(before.red,width,height)&&inside(before.black,width,height)&&inside(before.info,width,height),JSON.stringify(before));
    assert.ok(before.pageHeight<=height+1&&before.bodyHeight<=height+1&&before.width<=width+1,JSON.stringify(before));
    assert.ok(before.board.width>=160&&before.board.height>=160,'board usable '+JSON.stringify(before));
    assert.equal(await page.locator('#exportJournal').isVisible(),false);
    await page.locator('#materialsOpen').click();
    const dialog=await page.locator('#toolsPanel').boundingBox();assert.ok(dialog&&dialog.y>=0&&dialog.y+dialog.height<=height+1);
    assert.ok(near(before.board,(await metrics(page)).board));
    await page.locator('#boardMaterial').selectOption('1');await page.locator('#pieceMaterial').selectOption('2');
    const whileOpen=await metrics(page);assert.ok(near(before.board,whileOpen.board));assert.equal(await page.locator('#plyLabel').textContent(),'2 nước');
    if(width===390||height===390)await page.screenshot({path:join(out,'appearance-'+width+'x'+height+'.png')});
    await page.keyboard.press('Escape');await page.waitForFunction(()=>!document.getElementById('toolsPanel').open);
    assert.equal(await page.evaluate(()=>document.activeElement.id),'materialsOpen');
    assert.ok(near(before.board,(await metrics(page)).board));
    await page.locator('#matchInfoOpen').click();
    assert.equal(await page.locator('#journalPanel').evaluate(x=>x.open),false);
    await page.locator('#journalPanel summary').click();
    assert.equal(await page.locator('#history li').count(),2);
    assert.ok(near(before.board,(await metrics(page)).board));
    const alignment=await page.locator('#journalPanel summary').evaluate(x=>{const a=x.querySelector('span').getBoundingClientRect(),b=x.querySelector('small').getBoundingClientRect();return Math.abs((a.top+a.bottom-b.top-b.bottom)/2)});
    assert.ok(alignment<2,'journal alignment '+alignment);await page.locator('#journalPanel summary').click();
    if(width===390||height===390)await page.screenshot({path:join(out,'info-'+width+'x'+height+'.png')});
    await page.locator('#matchInfoClose').click();assert.ok(near(before.board,(await metrics(page)).board));
    await page.locator('#audioOpen').click();assert.ok(near(before.board,(await metrics(page)).board));
    assert.ok(await page.locator('#audioPanel').evaluate(x=>x.open&&x.scrollHeight>=x.clientHeight));
    await page.keyboard.press('Escape');await page.waitForFunction(()=>!document.getElementById('audioPanel').open);
   }
  }
  if(tag==='candidate'){
   await page.setViewportSize({width:390,height:844});
   await page.locator('#matchInfoOpen').click();await page.locator('#journalPanel summary').click();
   await page.locator('#reviewOpen').click();await page.waitForFunction(()=>!document.getElementById('matchPanel').open&&!document.getElementById('reviewRail').hidden);
   assert.match(await page.locator('#reviewPosition').textContent(),/1 \/ 2/);
   await page.locator('#reviewBack').click();assert.match(await page.locator('#reviewPosition').textContent(),/0 \/ 2/);
   await page.locator('#reviewLive').click();assert.equal(await page.locator('#actionRail').isVisible(),true);
   await page.locator('#undo').click();await ply(page,1);
   await page.locator('#brandHome').click();await ready(page);await page.locator('#menuSaved').click();
   await page.locator('#savedList button').first().click();await ply(page,1);
   if((await page.locator('#status').textContent()).includes('tạm dừng')){await page.locator('#matchInfoOpen').click();await page.locator('#pause').click();await settled(page);}
   await page.locator('#matchInfoOpen').click();await page.locator('#resign').click();
   await page.waitForFunction(()=>!document.getElementById('exportJournal').hidden);assert.equal(await page.locator('#undo').isVisible(),false);
   const downloadPromise=page.waitForEvent('download');await page.locator('#exportJournal').click();const download=await downloadPromise;
   await download.saveAs(join(out,'ordinary-export.txt'));assert.match(await readFile(join(out,'ordinary-export.txt'),'utf8'),/1\. h2e2/);
   await page.locator('#brandHome').click();await ready(page);await start(page,true);
   focus=85;focus=await at(page,focus,64);focus=await at(page,focus,67);await ply(page,1);
   assert.equal(await page.locator('#exportJournal').isVisible(),false);
   await page.screenshot({path:join(out,'candidate-covered-390.png')});
   // Real local Cờ úp resignation; export is public coordinate-only.
   await page.locator('#matchInfoOpen').click();await page.locator('#resign').click();
   await page.waitForFunction(()=>!document.getElementById('exportJournal').hidden);const privateDownload=page.waitForEvent('download');await page.locator('#exportJournal').click();
   await (await privateDownload).saveAs(join(out,'covered-export.txt'));const covText=await readFile(join(out,'covered-export.txt'),'utf8');assert.match(covText,/1\. b2e2/);assert.doesNotMatch(covText,/captured|revealed|unseen|viewer|match_id/);
   report.checks.push('real Host timed match, moves, review/live, undo, saved/reopen, finish/export, Cờ úp reveal/export; dialogs independent; six viewports');
  }
  assert.equal(errors.length,0,errors.join('\n'));
  await context.close();
 }
 await writeFile(join(out,'layout-benchmark.json'),JSON.stringify(report,null,2)+'\n');
 console.log(JSON.stringify(report,null,2));
}finally{
 if(browser)await browser.close();
 for(const g of Object.values(gates))await g.close();
 await rm(root,{recursive:true,force:true});
}
