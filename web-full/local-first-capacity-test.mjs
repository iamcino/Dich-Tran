import {createGateway} from './gateway.mjs';
import {createRequire} from 'node:module';
import {mkdtemp,rm,readdir,readFile} from 'node:fs/promises';
import {tmpdir} from 'node:os';import {join,resolve} from 'node:path';import assert from 'node:assert/strict';
const {chromium}=createRequire(import.meta.url)('playwright');const exe=resolve(process.argv[2]),chrome=process.env.CHROME;if(!chrome)throw Error('set CHROME and pass real Host executable');
const work=await mkdtemp(join(tmpdir(),'dt-local-capacity-')),dataRoot=join(work,'db');
const g=await createGateway({exe,dataRoot,dist:resolve('dist'),maxWorkers:4,engineCores:1,idleMs:300000,publicIntake:false});
const browser=await chromium.launch({executablePath:chrome,headless:true,args:['--no-sandbox','--disable-gpu']});
const post=(path,json,cookie)=>fetch(g.url+path,{method:'POST',headers:{origin:g.url,'content-type':'application/json',...(cookie?{cookie}:{})},body:JSON.stringify(json)});
let results={occupied:[],apiRequests:[]};
try{
 for(let i=0;i<4;i++){let s=await post('/api/session',{});assert.equal(s.status,200);const cookie=s.headers.get('set-cookie').split(';')[0];const r=await post('/api/host',{op:'capabilities'},cookie);assert.equal(r.status,200);results.occupied.push(r.status);}
 const blocked=await post('/api/session',{}),cookie=blocked.headers.get('set-cookie').split(';')[0];const full=await post('/api/host',{op:'capabilities'},cookie);assert.equal(full.status,503);assert.equal((await full.json()).gateway_error,'capacity_busy');results.fifthHostRequest=503;
 const before=(await readdir(dataRoot)).sort();
 const ctx=await browser.newContext({viewport:{width:390,height:844},isMobile:true,hasTouch:true});await ctx.addInitScript(()=>localStorage.setItem('dt-full-prefs',JSON.stringify({musicEnabled:false,cueVolume:0,voiceEnabled:false})));
 const p=await ctx.newPage();p.on('request',r=>{if(r.url().includes('/api/'))results.apiRequests.push(r.method()+' '+new URL(r.url()).pathname)});const errors=[];p.on('pageerror',e=>errors.push(e.message));
 const wait=async pred=>{const end=Date.now()+30000;while(!await pred()){if(Date.now()>end)throw Error('timeout waiting browser state');await new Promise(r=>setTimeout(r,100));}};
 const menu=()=>p.locator('#menuQuick').isEnabled(),inGame=async()=>await p.locator('#gameShell').getAttribute('data-screen')==='game'&&await p.locator('#new').isEnabled(),two=async()=>await p.locator('#plyLabel').textContent()==='2 nước'&&await p.locator('#new').isEnabled();
 await p.goto(g.url);await wait(menu);await p.locator('#menuQuick').click();await wait(inGame);
 const keypress=(keys)=>p.evaluate(keys=>{const b=document.getElementById('board');for(const key of keys)b.dispatchEvent(new KeyboardEvent('keydown',{key,bubbles:true,cancelable:true}))},keys);
 await keypress(['ArrowRight','ArrowRight','ArrowRight','ArrowUp','ArrowUp','Enter']); // 85 -> 70
 await keypress(Array(7).fill('ArrowUp').concat('Enter')); // 70 -> 7 h2h9 capture
 await wait(two);assert.equal(await p.locator('#redCaptured').textContent(),'Đỏ ăn: 1');assert.equal(results.apiRequests.length,0);assert.deepEqual((await readdir(dataRoot)).sort(),before);results.localFifth={played:2,api:0,newSessionDirectories:0};
 await p.reload();await wait(async()=>await p.locator('#menuReview').isVisible()&&await p.locator('#menuReview').isEnabled());assert(await p.locator('#menuContinue').isHidden());assert.equal(await p.locator('#menuReviewTitle').textContent(),'Mở ván đã lưu');await p.locator('#menuReview').click();await wait(two);assert.equal(await p.locator('#redCaptured').textContent(),'Đỏ ăn: 1');assert.equal(results.apiRequests.length,0);assert.deepEqual((await readdir(dataRoot)).sort(),before);results.reload={ply:2,api:0};
 await p.locator('#brandHome').click();await p.locator('#menuMachine').click();await p.locator('#control').selectOption('300+3');assert.equal(await p.locator('#execution').inputValue(),'host');await p.locator('#new').click();await wait(()=>p.locator('#connectionNotice').isVisible());assert.deepEqual(results.apiRequests,['POST /api/session','POST /api/host']);assert((await p.locator('#connectionStatus').textContent()).includes('bận'));results.explicitHostMode='503 shown, no silent local fallback';
 assert.equal(errors.length,0);const manifest=JSON.parse(await readFile(resolve('dist/local-engine/manifest.json'),'utf8'));const header=await fetch(g.url+'/local-engine/'+manifest.variants.simd.file,{method:'HEAD'});assert.equal(header.headers.get('cache-control'),'public, max-age=31536000, immutable');results.cache=header.headers.get('cache-control');console.log(JSON.stringify(results,null,2));
}finally{await browser.close();await g.close();await rm(work,{recursive:true,force:true});}
