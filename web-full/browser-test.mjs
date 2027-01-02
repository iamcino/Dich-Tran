import { createGateway } from './gateway.mjs';
import { spawn } from 'node:child_process';
import { mkdtemp,readFile,rm,writeFile,mkdir } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join,resolve } from 'node:path';
import assert from 'node:assert/strict';
import { setTimeout as sleep } from 'node:timers/promises';
// Optional real Chromium smoke, no npm/browser library dependency.
const chrome=process.argv[3]||process.env.CHROME_BIN;
if(!chrome)throw Error('Usage: node web-full/browser-test.mjs <real Host binary> <Chrome/Edge executable>');
const shots=process.env.DT_QA_SCREENSHOTS?resolve(process.env.DT_QA_SCREENSHOTS):null;
if(shots)await mkdir(shots,{recursive:true});
const temp=await mkdtemp(join(tmpdir(),'dt-browser-layout-'));
const g=await createGateway({exe:resolve(process.argv[2]||'target/release/cino-host'),dataRoot:join(temp,'db'),dist:resolve('web-full/dist'),publicIntake:false});
const cp=spawn(chrome,['--headless=new','--disable-gpu',...(process.env.DT_QA_CHROME_NO_SANDBOX==='1'?['--no-sandbox']:[]),'--no-first-run','--disable-background-networking','--remote-debugging-port=0','--user-data-dir='+join(temp,'chrome'),'about:blank'],{windowsHide:true,stdio:'ignore'});
let ws;
try {
 let port;for(let i=0;i<150;i++){try{port=(await readFile(join(temp,'chrome','DevToolsActivePort'),'utf8')).split(/\r?\n/)[0];break}catch{await sleep(100)}}
 assert.ok(port,'Chrome DevTools port');
 const root='http://127.0.0.1:'+port;
 const tabs=async()=>await(await fetch(root+'/json/list')).json();
 const page=(await tabs()).find(t=>t.type==='page');
 ws=new WebSocket(page.webSocketDebuggerUrl);await new Promise((ok,fail)=>{ws.addEventListener('open',ok,{once:true});ws.addEventListener('error',fail,{once:true})});
 let seq=0;const calls=new Map();
 ws.addEventListener('message',({data})=>{const x=JSON.parse(data);if(x.id&&calls.has(x.id)){const {ok,fail}=calls.get(x.id);calls.delete(x.id);x.error?fail(x.error):ok(x.result)}});
 const send=(method,params={})=>new Promise((ok,fail)=>{const id=++seq;calls.set(id,{ok,fail});ws.send(JSON.stringify({id,method,params}))});
 const ev=async expression=>{const r=await send('Runtime.evaluate',{expression,returnByValue:true,awaitPromise:true,userGesture:true});if(r.exceptionDetails)throw Error(JSON.stringify(r.exceptionDetails));return r.result.value};
 const wait=async(expr)=>{const until=Date.now()+45000;while(!await ev(expr)){assert.ok(Date.now()<until,expr);await sleep(100)}};
 const size=async width=>{await send('Emulation.setDeviceMetricsOverride',{width,height:850,deviceScaleFactor:1,mobile:true,screenWidth:width,screenHeight:850});await sleep(150)};
 const shot=async file=>{if(!shots)return;const r=await send('Page.captureScreenshot',{format:'png',fromSurface:true});await writeFile(join(shots,file),Buffer.from(r.data,'base64'))};
 await send('Page.enable');await size(390);await send('Page.navigate',{url:g.url});await wait("!!document.getElementById('menuLocal')&&!document.getElementById('menuLocal').disabled");
 await ev("document.getElementById('menuLocal').click()");
 await wait("document.getElementById('gameShell').dataset.screen==='setup'");
 for(const [val,hash] of [['0','casual-v1'],['1','wxf-2018'],['2','cxa-2020']]){
  assert.equal(await ev(`(()=>{const r=document.getElementById('rule');r.value='${val}';r.dispatchEvent(new Event('change'));return document.getElementById('ruleHelp').hash})()`),'#'+hash);
 }
 const info=await ev("(()=>{const a=document.getElementById('ruleHelp');const r=a.getBoundingClientRect();return {w:r.width,h:r.height,target:a.target}})()");
 assert.ok(info.w>=44&&info.h>=44&&info.target==='_blank');await shot('preview-rule-setup.png');
 await ev("document.getElementById('ruleHelp').click()");
 let guide;for(let i=0;i<50;i++){guide=(await tabs()).find(t=>t.url.includes('/rules.html#cxa-2020'));if(guide)break;await sleep(100)}
 assert.ok(guide,'actual info-link opens a new tab at CXA');
 console.log('PASS actual info link target',guide.url.replace(g.url,''));
 // Keep original tab, choose ordinary no-clock session, make two real Host moves.
 await ev("(()=>{const r=document.getElementById('rule');r.value='0';r.dispatchEvent(new Event('change'));document.getElementById('control').value='none';document.getElementById('new').click()})()");
 await wait("document.getElementById('gameShell').dataset.screen==='game'&&document.getElementById('plyLabel').textContent==='0 nước'&&!document.getElementById('new').disabled");
 let focus=85;
 async function at(sq){
  const keys=[];while(focus%9!==sq%9){const right=focus%9<sq%9;keys.push(right?'ArrowRight':'ArrowLeft');focus+=right?1:-1}
  while(Math.floor(focus/9)!==Math.floor(sq/9)){const down=Math.floor(focus/9)<Math.floor(sq/9);keys.push(down?'ArrowDown':'ArrowUp');focus+=down?9:-9}
  keys.push('Enter');
  await ev(`(()=>{const board=document.getElementById('board');for(const key of ${JSON.stringify(keys)})board.dispatchEvent(new KeyboardEvent('keydown',{key,bubbles:true,cancelable:true}))})()`);
 }
 await at(70);await at(67);await wait("document.getElementById('plyLabel').textContent==='1 nước'&&!document.getElementById('new').disabled");
 await at(19);await at(22);await wait("document.getElementById('plyLabel').textContent==='2 nước'&&!document.getElementById('new').disabled");
 await ev("document.getElementById('matchInfoOpen').click();document.getElementById('journalPanel').open=true");
 for(const width of [320,390,844,1280]){
  await size(width);
  const measured=await ev(`(()=>{const s=document.querySelector('#journalPanel>summary'),a=s.querySelector('span').getBoundingClientRect(),b=s.querySelector('small').getBoundingClientRect(),z=s.getBoundingClientRect();return {label:a.toJSON(),number:b.toJSON(),summary:z.toJSON(),scroll:document.documentElement.scrollWidth,viewport:innerWidth,count:s.querySelector('small').textContent,quick:!!document.getElementById('quick'),red:document.getElementById('redCaptured').textContent,black:document.getElementById('blackCaptured').textContent}})()`);
  assert.equal(measured.count,'2 nước');assert.ok(Math.abs((measured.label.top+measured.label.bottom)/2-(measured.number.top+measured.number.bottom)/2)<2,JSON.stringify(measured));assert.ok(measured.number.right<=measured.summary.right&&measured.number.left>=measured.label.right);assert.ok(measured.scroll<=width+1,JSON.stringify(measured));assert.equal(measured.quick,false);assert.equal(measured.red,'Đỏ ăn: 0');assert.equal(measured.black,'Xanh ăn: 0');console.log('PASS layout',width,'px / count center delta',Math.abs((measured.label.top+measured.label.bottom-measured.number.top-measured.number.bottom)/2).toFixed(2));
  if(width===390){await ev("document.getElementById('journalPanel').scrollIntoView({block:'center'})");await shot('preview-journal.png');}
 }
 await ev("document.getElementById('matchInfoClose').click()");
 await ev("document.getElementById('brandHome').click()");
 await wait("!document.getElementById('mainMenu').hidden&&!document.getElementById('menuQuick').disabled");assert.equal(await ev("document.getElementById('menuContinue').hidden"),false);
 console.log('PASS logo returns to menu with saved game and no Quick Play in game');
 // Mate-in-one with the actual Host: human as Đỏ wins, human as Xanh loses.
 const mateFen='4k4/R8/1R7/9/9/9/7p1/9/9/3K5 w - - 0 1';
 // Máy nương tay có thể bỏ lỡ chiếu bí, nên máy cầm Đỏ thì dùng Kỳ Tiên.
 async function mateSetup(side){
  await ev("document.getElementById('menuMachine').click()");
  await wait("document.getElementById('gameShell').dataset.screen==='setup'");
  await ev(`(()=>{const $=id=>document.getElementById(id);$('side').value='${side}';$('rule').value='0';$('level').value='${side==='black'?3:0}';$('control').value='none';$('startType').value='fen';$('startType').dispatchEvent(new Event('change'));$('fen').value=${JSON.stringify(mateFen)};$('new').click()})()`);
 }
 await size(390);await mateSetup('red');focus=85;
 await wait("document.getElementById('gameShell').dataset.screen==='game'&&document.getElementById('plyLabel').textContent==='0 nước'&&!document.getElementById('new').disabled");
 assert.equal(await ev("document.getElementById('hint').hidden"),true);
 await at(19);assert.equal(await ev("document.getElementById('hint').hidden"),true);await at(1);
 await wait("!document.getElementById('resultBanner').hidden&&document.getElementById('resultTitle').textContent==='Bạn thắng'");
 assert.equal(await ev("document.getElementById('resultReason').textContent"),'Chiếu hết');
 assert.equal(await ev("document.getElementById('resultBanner').dataset.tone"),'win');
 for(const width of [320,390,844]){
  await size(width);
  const box=await ev("(()=>{const b=document.getElementById('resultBanner').getBoundingClientRect(),w=document.getElementById('boardWrap').getBoundingClientRect();return {b:b.toJSON(),w:w.toJSON(),animation:getComputedStyle(document.getElementById('resultBanner')).animationName}})()");
  assert.ok(box.b.left>=box.w.left&&box.b.right<=box.w.right&&box.b.top>=box.w.top&&box.b.bottom<=box.w.bottom);
  assert.equal(box.animation,'result-stamp');
 }
 await size(390);await ev("document.getElementById('boardWrap').scrollIntoView({block:'center'})");await shot('preview-win.png');
 await send('Emulation.setEmulatedMedia',{features:[{name:'prefers-reduced-motion',value:'reduce'}]});
 assert.equal(await ev("getComputedStyle(document.getElementById('resultBanner')).animationName"),'none');
 await send('Emulation.setEmulatedMedia',{features:[]});
 await ev("document.getElementById('resultClose').click()");
 assert.equal(await ev("document.getElementById('resultBanner').hidden&&document.getElementById('resultNote').textContent==='Chiếu hết'"),true);
 await ev("document.getElementById('brandHome').click()");
 await wait("!document.getElementById('mainMenu').hidden&&!document.getElementById('menuQuick').disabled");
 await mateSetup('black');
 await wait("!document.getElementById('resultBanner').hidden&&document.getElementById('resultTitle').textContent==='Bạn thua'");
 assert.equal(await ev("document.getElementById('resultReason').textContent"),'Chiếu hết');
 assert.equal(await ev("document.getElementById('resultBanner').dataset.tone"),'loss');
 await ev("document.getElementById('boardWrap').scrollIntoView({block:'center'})");await sleep(400);await shot('preview-loss.png');
 console.log('PASS actual mate-in-one both perspectives, clear reason, no tap reminder, reduced motion and dismiss');

 // Navigate same controlled tab to the guide and run width/layout checks.
 await send('Page.navigate',{url:g.url+'/rules.html#cxa-2020'});await wait("document.querySelector('#cxa-2020')!==null");
 for(const width of [320,390,844]){await size(width);const r=await ev("({scroll:document.documentElement.scrollWidth,viewport:innerWidth,sections:document.querySelectorAll('.rules-guide section').length})");assert.ok(r.scroll<=width+1);assert.equal(r.sections,5);console.log('PASS rule guide',width);}
 await size(390);await ev("document.getElementById('cxa-2020').scrollIntoView()");await shot('preview-rules.png');
} finally {
 try{ws?.close()}catch{}
 cp.kill();await new Promise(ok=>{if(cp.exitCode!==null)ok();else cp.once('exit',ok)});
 await g.close();await rm(temp,{recursive:true,force:true,maxRetries:5,retryDelay:200}).catch(e=>console.error('temp cleanup',e.code,temp));
}
