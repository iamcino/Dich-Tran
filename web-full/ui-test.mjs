// Production browser handlers against a real loopback native Host; DOM
// presentation only is shimmed in Node. No fake legal moves/state.
import assert from 'node:assert/strict';
import {readFileSync} from 'node:fs';
import {mkdtemp,rm} from 'node:fs/promises';
import {tmpdir} from 'node:os';
import {resolve,join} from 'node:path';
import {setTimeout as sleep} from 'node:timers/promises';
import {createGateway} from './gateway.mjs';
const root=await mkdtemp(join(tmpdir(),'dt-web-ui-'));
const g=await createGateway({exe:resolve(process.argv[2]||'target/debug/cino-host'),dataRoot:join(root,'db'),dist:resolve('web-full/dist')});
const nativeFetch=globalThis.fetch;let cookie;
globalThis.fetch=async(url,options)=>{
 if(url instanceof URL&&url.protocol==='file:')return new Response(readFileSync(url));
 const res=await nativeFetch(g.url+url,{...options,headers:{...options?.headers,origin:g.url,...(cookie?{cookie}:{})}});
 if(res.headers.has('set-cookie'))cookie=res.headers.get('set-cookie').split(';')[0];
 return res;
};
class Element{
 constructor(value=''){this.value=value;this.children=[];this.handlers={};this.classList={toggle(){}};this.disabled=false;this.textContent='';this.hidden=false}
 addEventListener(event,fn){this.handlers[event]=fn}
 dispatch(event,x={}){if(!this.disabled)this.handlers[event]?.(x)}
 replaceChildren(...children){this.children=children}
 append(child){this.children.push(child)}
 getBoundingClientRect(){return {width:390,height:420,left:0,top:0}}
 getContext(){return {putImageData(){}}}
 setAttribute(){}
 scrollIntoView(){}
}
const elements=new Map(),el=id=>elements.get(id)||elements.set(id,new Element()).get(id);
el("mode").value="machine";el("startType").value="normal";el("fen").value="";
globalThis.document={getElementById:el,createElement:()=>new Element(),documentElement:{dataset:{}}};
globalThis.localStorage={getItem:()=>null,setItem(){}};
globalThis.devicePixelRatio=1;globalThis.ImageData=class {};globalThis.ResizeObserver=class{observe(){}};globalThis.matchMedia=()=>({matches:false});globalThis.confirm=()=>true;
const intervals=new Set(),realInterval=setInterval;globalThis.setInterval=(fn,delay)=>{const id=realInterval(fn,delay);intervals.add(id);return id};
const wait=async(fn)=>{const deadline=Date.now()+45000;while(!fn()){assert.ok(Date.now()<deadline,'timeout '+el('status').textContent+' '+el('hint').textContent);await sleep(25)}};
const history=()=>el("history").children.filter(li=>li.value).map(li=>li.textContent);
const click=id=>el(id).dispatch('click');
const key=k=>el('board').dispatch('keydown',{key:k,preventDefault(){}});
let focus=85,flipped=false;
function at(sq){
 while(focus%9!==sq%9){const r=focus%9<sq%9;key(r!==flipped?'ArrowRight':'ArrowLeft');focus+=r?1:-1}
 while(Math.floor(focus/9)!==Math.floor(sq/9)){const d=Math.floor(focus/9)<Math.floor(sq/9);key(d!==flipped?'ArrowDown':'ArrowUp');focus+=d?9:-9}
 key("Enter")
}
async function start(mode,side='red',rule='0',control='none'){
 el('mode').value=mode;el('side').value=side;el('rule').value=rule;el('level').value='0';el('control').value=control;
 click('new');flipped=mode==='machine'&&side==='black';focus=flipped?4:85;
 await wait(()=>!el('new').disabled&&history().length===(flipped?1:0));
}
try{
 await import('./dist/full.js');
 assert.ok(el('loading').hidden);
 await start('local','red','0','600+5');assert.equal(el('redClock').textContent,'10:00');
 at(70);at(67);await wait(()=>history().length===1&&!el('new').disabled);
 assert.deepEqual(history(),['h2 → e2']);
 click('pause');await wait(()=>el('status').textContent==='Đã tạm dừng'&&!el('new').disabled);
 assert.ok(el('undo').disabled);click('pause');await wait(()=>el('status').textContent.startsWith('Xanh')&&!el('new').disabled);
 click('undo');await wait(()=>history().length===0&&!el('new').disabled);
 // Tournament forbids undo.
 await start('local','red','1');at(70);at(67);await wait(()=>history().length===1&&!el('new').disabled);assert.equal(el('undo').disabled,true);
 // Public Cờ úp true move.
 await start('covered');at(64);at(67);await wait(()=>history().length===1&&!el('new').disabled);assert.deepEqual(history(),['b2 → e2']);
 assert.equal(el('offer').disabled,true);
 await start('machine','black');assert.equal(el('undo').disabled,true);assert.ok(el('status').textContent.startsWith('Xanh'));
 click('refreshSaved');await wait(()=>el('savedList').children.length>=4&&!el('new').disabled);
 click('refreshProfile');await wait(()=>el('profileData').children.length===1&&!el('new').disabled);
 assert.match(el('profileData').children[0].textContent,/Đang làm quen/);
 console.log('PASS: full browser UI handlers, timed native match/pause/resume/undo, WXF gate, Cờ úp, actual machine opening, saved and profile');
}finally{for(const id of intervals)clearInterval(id);await g.close();await rm(root,{recursive:true,force:true})}
