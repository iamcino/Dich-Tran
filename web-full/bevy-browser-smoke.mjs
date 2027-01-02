import {createRequire} from 'node:module';import assert from 'node:assert/strict';import {mkdir,mkdtemp,rm,writeFile} from 'node:fs/promises';import {tmpdir} from 'node:os';import {resolve} from 'node:path';import {createGateway} from './gateway.mjs';
const req=createRequire(import.meta.url);const {chromium}=req('playwright');
const host=process.argv[2],dest=process.argv[3];if(!host||!dest)throw Error('node web-full/bevy-browser-smoke.mjs <cino-host> <evidence-dir>');const out=resolve(dest);const dataRoot=await mkdtemp(tmpdir()+'/dt-bevy-smoke-');await mkdir(out,{recursive:true});
const gate=await createGateway({exe:resolve(host),dataRoot,dist:new URL('./dist/',import.meta.url).pathname,engineCores:1,publicIntake:false,maxWorkers:3,maxSessions:12});
const b=await chromium.launch({executablePath:process.env.CHROME,args:['--no-sandbox','--enable-unsafe-swiftshader','--use-angle=swiftshader','--disable-gpu-sandbox']});
const result={browser:b.version(),backend:'real WebGL2 SwiftShader software; not hardware certification',tests:[],errors:[],console:[]};
const pass=t=>{result.tests.push(t);console.log('PASS',t)};
const wait=(p,x,arg=null,t=45000)=>p.waitForFunction(x,arg,{timeout:t});
const ready=p=>wait(p,()=>!document.getElementById("new").disabled&&document.getElementById("gameShell").dataset.screen==="game");
const ply=(p,n)=>wait(p,n=>document.getElementById("plyLabel").textContent===n+" nước"&&!document.getElementById("new").disabled,n);
const active=p=>wait(p,()=>document.getElementById("boardWrap").dataset.renderer?.startsWith("bevy-"),null,60000);
async function context(name){const ctx=await b.newContext({viewport:{width:390,height:844},isMobile:true,hasTouch:true,deviceScaleFactor:1});await ctx.addInitScript(()=>localStorage.setItem('dt-full-prefs',JSON.stringify({musicEnabled:false,cueVolume:0,voiceEnabled:false})));
 const p=await ctx.newPage();p.setDefaultTimeout(25000);const net=[];p.on('request',r=>net.push([r.method(),new URL(r.url()).pathname]));p.on('pageerror',e=>result.errors.push({name,msg:String(e)}));p.on('console',m=>{if(m.type()==='error'||m.text().includes('DT_BEVY'))result.console.push({name,type:m.type(),text:m.text()});});p.on('dialog',d=>d.accept());return {ctx,p,net};}
async function opt(p){
 await p.locator('#materialsOpen').click();assert(await p.locator('#rendererBox').isVisible());
 await p.locator('#rendererChoice').selectOption('bevy');await p.locator('#materialsClose').click();await active(p);
}
async function tapSquare(p,index,flipped=false){
 const point=await p.evaluate(({i,flipped})=>{
   const board=document.getElementById('board'),r=board.getBoundingClientRect(),w=board.width,h=board.height,s=Math.min(1.5,Math.max(.5,w/760)),margin=10*s,aw=w-2*margin,ah=h-60*s-3*margin,touch=r.width<420,vertical=touch?.91:.79,pitch=Math.min(aw/10.4,ah/(touch?10.55:9.35)),origin=margin+ah/2-pitch*(9*vertical+.65)/2,j=flipped?89-i:i,row=Math.floor(j/9),col=j%9,scale=touch?.91+(row+.67)*.009:.76+(row+.67)*.025,x=w/2+(col-4)*pitch*scale,y=origin+row*pitch*vertical;
   return {x:r.left+x*r.width/w,y:r.top+y*r.height/h};
 },{i:index,flipped});
 await p.touchscreen.tap(point.x,point.y);
}
async function pixel(p,name){
 const canvas=p.locator('#dtBevyCanvas');const frame=await canvas.screenshot({path:resolve(out,name+'-canvas.png'),timeout:60000});
 const diversity=await p.evaluate(async b64=>{const bytes=Uint8Array.from(atob(b64),c=>c.charCodeAt(0)),bitmap=await createImageBitmap(new Blob([bytes],{type:"image/png"})),c=document.createElement("canvas");c.width=bitmap.width;c.height=bitmap.height;const ctx=c.getContext("2d");ctx.drawImage(bitmap,0,0);const data=ctx.getImageData(0,0,c.width,c.height).data,colors=new Set();for(let i=0;i<data.length;i+=16)colors.add([data[i],data[i+1],data[i+2]].join(","));bitmap.close();return colors.size;},frame.toString("base64"));
 assert(diversity>100,'blank Bevy canvas '+diversity);await p.screenshot({path:resolve(out,name+'.png'),timeout:60000});return diversity;
}
try{
 // Actual native Host game, normal authorized snapshots and pointer hit path.
 const h=await context('host');let p=h.p;
 await p.goto(gate.url);await wait(p,()=>!document.getElementById("menuLocal").disabled);
 assert(!h.net.some(x=>x[1].includes('/bevy/')||x[1].startsWith('/api/')));pass('Menu loads no Bevy WASM and no Host session');
 await p.locator('#menuLocal').click();await p.locator('#new').click();await ready(p);await ply(p,0);
 assert(h.net.some(x=>x[1]==='/api/session'));await opt(p);
 result.hostColors=await pixel(p,'host-start-390');pass('Real Host game renders actual public 32-piece Bevy board on 390px');
 // Re-select renderer if a very slow CPU software adapter crossed fallback
 // during the screenshot; the normal renderer is always usable.
 if(!(await p.locator('#boardWrap').getAttribute('data-renderer')).startsWith('bevy-'))throw Error('Bevy fallback before hit test: '+await p.locator('#rendererStatus').textContent());
 await tapSquare(p,70);await active(p);await tapSquare(p,7);await ply(p,1);
 assert.equal(await p.locator('#redCaptured').textContent(),'Đỏ ăn: 1');await active(p);pass('Actual touch on Bevy-projected h2→h9 uses existing dt_hit/Host and capture tray');
 result.captureColors=await pixel(p,'host-capture-390');const gpu=h.net.filter(x=>x[1].endsWith('.wasm.gz'));assert.equal(new Set(gpu.map(x=>x[1])).size,1);pass('Downloads exactly one GPU variant only after explicit choice');
 await p.locator('#materialsOpen').click();await p.locator('#rendererChoice').selectOption('light');await p.locator('#materialsClose').click();await wait(p,()=>document.getElementById("boardWrap").dataset.renderer==="canvas");await ply(p,1);assert.equal(await p.locator('#redCaptured').textContent(),'Đỏ ăn: 1');pass('Switch light renderer preserves Host position and capture count');await h.ctx.close();
 // Local player must use the same rendered projection and never request /api.
 const l=await context('local');p=l.p;await p.goto(gate.url);await wait(p,()=>!document.getElementById("menuQuick").disabled);await p.locator('#menuQuick').click();await ready(p);await ply(p,0);assert(await p.locator('#localBadge').isVisible());await opt(p);
 await tapSquare(p,70);await active(p);await tapSquare(p,7);await ply(p,2);assert.equal(await p.locator('#redCaptured').textContent(),'Đỏ ăn: 1');assert(!l.net.some(x=>x[1].startsWith('/api/')));pass('Actual local-first Rust game touch capture + machine reply while Bevy selected; zero API');
 await l.ctx.close();
 // Covered game public-only projection: validate renderer module can accept
 // neutral hidden discs in the live Host state, no secret bag passed.
 const u=await context('covered');p=u.p;await p.goto(gate.url);await wait(p,()=>!document.getElementById("menuCovered").disabled);await p.locator('#menuCovered').click();await p.locator('#new').click();await ready(p);await ply(p,0);await opt(p);result.coveredColors=await pixel(p,'covered-public-390');pass('Native Host Cờ úp public starting projection renders neutral hidden faces');
 await p.locator('#materialsOpen').click();await p.locator('#rendererChoice').selectOption('light');await p.locator('#materialsClose').click();await ply(p,0);await u.ctx.close();
 assert.equal(result.errors.length,0,JSON.stringify(result.errors));pass('No browser pageerror.');
}catch(e){result.failure=String(e);console.error(e);process.exitCode=1;}finally{await writeFile(resolve(out,'result.json'),JSON.stringify(result,null,2));await b.close();await gate.close();await rm(dataRoot,{recursive:true,force:true});}
