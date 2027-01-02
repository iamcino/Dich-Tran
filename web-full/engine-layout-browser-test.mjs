import {createRequire} from 'node:module';
import {createServer} from 'node:http';
import {readFile} from 'node:fs/promises';
import {resolve,extname} from 'node:path';
import {fileURLToPath} from 'node:url';
import assert from 'node:assert/strict';
const {chromium}=createRequire(import.meta.url)('playwright');
const dist=resolve(process.env.DT_TEST_DIST||fileURLToPath(new URL('./dist',import.meta.url)));
const mime={'.html':'text/html','.js':'text/javascript','.mjs':'text/javascript','.css':'text/css','.wasm':'application/wasm','.json':'application/json','.png':'image/png','.jpg':'image/jpeg','.webp':'image/webp','.ttf':'font/ttf','.mp3':'audio/mpeg','.wav':'audio/wav'};
const api=[];
const server=createServer(async(req,res)=>{
 const path=new URL(req.url,'http://127.0.0.1').pathname;
 if(path.startsWith('/api/')){api.push(path);res.writeHead(503);return res.end();}
 const requested=resolve(dist,'.'+(path==='/'?'/index.html':path));
 if(!requested.startsWith(dist+'/')){res.writeHead(403);return res.end();}
 try{const b=await readFile(requested);res.writeHead(200,{'Content-Type':mime[extname(requested)]||'application/octet-stream','Content-Length':b.length});res.end(b)}catch{res.writeHead(404);res.end()}
});
await new Promise(r=>server.listen(0,'127.0.0.1',r));
const origin='http://127.0.0.1:'+server.address().port;
const entry=await fetch(origin);assert.equal(entry.status,200);assert.match(entry.headers.get('content-type'),/^text\/html/);
const browser=await chromium.launch({executablePath:process.env.CHROME||'/usr/bin/chromium',headless:true,args:['--no-sandbox','--disable-gpu']});
const evidence=[];const failures=[];
try{
 for(const viewport of [{width:390,height:844},{width:320,height:568},{width:844,height:390},{width:1280,height:800}]){
  const ctx=await browser.newContext({viewport,isMobile:viewport.width<900,hasTouch:viewport.width<900,deviceScaleFactor:1});
  await ctx.addInitScript(()=>localStorage.setItem('dt-full-prefs',JSON.stringify({musicEnabled:false,cueVolume:0,voiceEnabled:false})));
  const p=await ctx.newPage();p.setDefaultTimeout(30000);
  const errors=[];p.on('pageerror',e=>errors.push(e.message));
  await p.goto(origin);
  await p.locator('#menuMachine').click();
  await p.locator('#side').selectOption('red');await p.locator('#level').selectOption('3');await p.locator('#control').selectOption('none');
  await p.locator('#new').click();
  await p.waitForFunction(()=>document.querySelector('#gameShell').dataset.screen==='game'&&!document.querySelector('#new').disabled);
  await p.evaluate(()=>document.fonts.ready);
  const geometry=()=>p.evaluate(()=>Object.fromEntries(['boardWrap','redPlayer','blackPlayer','redCaptured','blackCaptured','undo','flip','matchInfoOpen'].map(id=>{const r=document.getElementById(id).getBoundingClientRect();return [id,[r.x,r.y,r.width,r.height]]})));
  const before=await geometry();
  // Real legal cannon capture on the real local WASM rules/Worker path.
  await p.evaluate(()=>{const board=document.querySelector('#board');for(const key of ['ArrowRight','ArrowRight','ArrowRight','ArrowUp','ArrowUp','Enter','ArrowUp','ArrowUp','ArrowUp','ArrowUp','ArrowUp','ArrowUp','ArrowUp','Enter'])board.dispatchEvent(new KeyboardEvent('keydown',{key,bubbles:true,cancelable:true}));});
  await p.locator('#localEngineStop').waitFor({state:'visible'});const thinking=await geometry();
  assert((await p.locator('#localEngineStop').boundingBox()).height>=44);
  await p.locator('#localEngineStop').click();
  await p.locator('#localEngineRetry').waitFor({state:'visible'});const stopped=await geometry();
  assert((await p.locator('#localEngineRetry').boundingBox()).height>=44);
  await p.locator('#localEngineRetry').click();
  await p.waitForFunction(()=>document.querySelector('#plyLabel').textContent==='2 nước'&&!document.querySelector('#new').disabled,{},{timeout:60000});
  const after=await geometry();
  let worst=0;for(const state of [thinking,stopped,after])for(const id of Object.keys(before))for(let i=0;i<4;i++)worst=Math.max(worst,Math.abs(before[id][i]-state[id][i]));
  const row={viewport,before:before.boardWrap,thinking:thinking.boardWrap,stopped:stopped.boardWrap,after:after.boardWrap,maxControlOrBoardDelta:worst,errors};
  evidence.push(row);console.log(JSON.stringify(row));
  if(worst>0.5||errors.length)failures.push(row);
  await ctx.close();
 }
 assert.deepEqual(api,[]);
 assert.deepEqual(failures,[],'turn state must not move the board, player cards, trays or main buttons');
}finally{await browser.close();server.close();}
