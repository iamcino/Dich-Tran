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
const g=await createGateway({exe:resolve(process.argv[2]||'target/debug/cino-host'),dataRoot:join(root,'db'),dist:resolve('web-full/dist'),publicIntake:true});
const nativeFetch=globalThis.fetch;let cookie,stateDelay=0;const donations=[];
globalThis.fetch=async(url,options)=>{
 if(url==='/api/v1/submissions'){assert.equal(options.credentials,'omit');donations.push(JSON.parse(options.body));return new Response(JSON.stringify({status:'accepted'}),{status:201});}
 if(stateDelay&&typeof options?.body==='string'&&options.body.includes('"get_state"'))await sleep(stateDelay);
 if(url==='./build.json')return nativeFetch(g.url+'/build.json');
 if(url instanceof URL&&url.protocol==='file:')return new Response(readFileSync(url));
 const res=await nativeFetch(g.url+url,{...options,headers:{...options?.headers,origin:g.url,...(cookie?{cookie}:{})}});
 if(res.headers.has('set-cookie'))cookie=res.headers.get('set-cookie').split(';')[0];
 return res;
};
class Element{
 constructor(value=''){this.value=value;this.children=[];this.handlers={};this.classList={toggle(){}};this.disabled=false;this.textContent='';this.hidden=false;this.dataset={}}
 addEventListener(event,fn){this.handlers[event]=fn}
 dispatch(event,x={}){if(!this.disabled)this.handlers[event]?.(x)}
 replaceChildren(...children){this.children=children}
 append(child){this.children.push(child)}
 getBoundingClientRect(){return {width:390,height:420,left:0,top:0}}
 getContext(){return {putImageData(){}}}
 setAttribute(){}
 scrollIntoView(){}
 focus(){globalThis.document.activeElement=this}
}
const elements=new Map(),el=id=>elements.get(id)||elements.set(id,new Element()).get(id);
el("mode").value="machine";el("startType").value="normal";el("fen").value="";el("puzzleSearch").value="";el("puzzleDifficulty").value="";el("oddsGiver").value="red";el("oddsFirst").value="giver";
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
 assert.equal(el('mainMenu').hidden,false);assert.equal(el('gameShell').hidden,true);assert.equal(document.activeElement,el('menuTitle'));
 click('menuLocal');assert.equal(el('gameShell').dataset.screen,'setup');assert.equal(el('mode').value,'local');assert.equal(document.activeElement,el('setupHeading'));
 await start('local','red','0','600+5');assert.equal(el('redClock').textContent,'10:00');assert.equal(document.activeElement,el('board'));
 // Regression: a slow clock poll must not block board input or flicker the
 // hint (mobile taps were swallowed while poll held the busy flag).
 stateDelay=800;await sleep(1100);
 assert.ok(!el('hint').textContent.includes('Đang xử lý trên Host'),el('hint').textContent);
 at(70);assert.match(el('hint').textContent,/Chạm ô đích/);
 stateDelay=0;
 at(67);await wait(()=>history().length===1&&!el('new').disabled);
 assert.deepEqual(history(),['h2 → e2']);
 click('reviewBack');assert.match(el('status').textContent,/Xem lại · 0/);assert.equal(el('undo').disabled,true);
 at(70);at(66);assert.deepEqual(history(),['h2 → e2']);click('reviewForward');assert.match(el('status').textContent,/Xem lại · 1/);
 click('reviewLive');assert.ok(el('status').textContent.startsWith('Xanh'));
 click('pause');await wait(()=>el('status').textContent==='Đã tạm dừng'&&!el('new').disabled);
 assert.ok(el('undo').disabled);click('pause');await wait(()=>el('status').textContent.startsWith('Xanh')&&!el('new').disabled);
 click('undo');await wait(()=>history().length===0&&!el('new').disabled);
 // Tournament forbids undo.
 await start('local','red','1');at(70);at(67);await wait(()=>history().length===1&&!el('new').disabled);assert.equal(el('undo').disabled,true);
 // Public Cờ úp true move.
 await start('covered');at(64);at(67);await wait(()=>history().length===1&&!el('new').disabled);assert.deepEqual(history(),['b2 → e2']);
 assert.equal(el('offer').disabled,true);click('reviewBack');assert.match(el('status').textContent,/Xem lại · 0/);click('reviewLive');
 // Board-local odds editor never sends a move until an independently validated create.
 el('mode').value='local';el('startType').value='piece_odds';el('startType').dispatch('change');assert.equal(el('new').disabled,true);
 at(81);assert.match(el('oddsSummary').textContent,/1 quân/);at(81);assert.equal(el('new').disabled,true);at(81);
 click('new');await wait(()=>history().length===0&&!el('new').disabled);
 focus=85;let data=await (await fetch('/api/host',{method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify({op:'list'})})).json();
 let odds=data.find(x=>x.setup.initial_board?.[81]===0);assert.ok(odds,JSON.stringify(data));
 el('startType').value='move_odds';el('startType').dispatch('change');
 at(70);at(67);assert.equal(el('new').disabled,true);at(82);at(65);assert.match(el('oddsSummary').textContent,/2 nước/);
 click('new');await wait(()=>history().length===0&&!el('new').disabled&&el('status').textContent.startsWith('Xanh'));
 data=await (await fetch('/api/host',{method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify({op:'list'})})).json();
 assert.ok(data.some(x=>x.setup.initial_board?.[70]===0&&x.setup.initial_board?.[67]!==0&&x.setup.initial_board?.[82]===0));

 await start('machine','black');assert.equal(el('undo').disabled,true);assert.ok(el('status').textContent.startsWith('Xanh'));
 click('refreshSaved');await wait(()=>el('savedList').children.length>=4&&!el('new').disabled);
 click('refreshProfile');await wait(()=>el('profileData').children.length>=1&&!el('new').disabled);
 assert.match(el('profileData').children[0].textContent,/Đang làm quen/);
 // Menu returns to a separate destination, pauses the active game first.
 click('homeOpen');await wait(()=>!el('mainMenu').hidden);
 click('menuPuzzles');await wait(()=>el('puzzleList').children.length>0&&!el('menuPuzzles').disabled);
 assert.match(el('puzzleCount').textContent,/1273/);assert.equal(document.activeElement,el('puzzlesHeading'));
 el('puzzleDifficulty').value='easy';el('puzzleDifficulty').dispatch('change');assert.ok(el('puzzleList').children.length>0);
 const first=el('puzzleList').children[0];first.dispatch('click');await wait(()=>el('gameShell').dataset.screen==='game'&&!el('new').disabled);
 assert.equal(el('puzzleActions').hidden,false);assert.equal(document.activeElement,el('board'));
 click('homeOpen');await wait(()=>!el('mainMenu').hidden);assert.equal(el('menuContinue').textContent,'Tiếp tục giải thế');assert.equal(document.activeElement,el('menuTitle'));
 click('menuContinue');await wait(()=>el('gameShell').dataset.screen==='game'&&!el('new').disabled);assert.equal(document.activeElement,el('board'));
 assert.match(el('attemptStatus').textContent,/Mục tiêu/);assert.equal(el('undo').disabled,true);
 // Reveal is explicit, actual Host reply, and the action is sticky.
 click('puzzleReveal');await wait(()=>el('studyResult').children.length>0&&!el('studyNext').disabled);
 assert.match(el('attemptStatus').textContent,/Đã xem lời giải/);
 assert.equal(el('studyControls').hidden,false);assert.match(el('studyPosition').textContent,/0\//);
 const get=async payload=>await(await fetch('/api/host',{method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify(payload)})).json();
 const attempts=await get({op:'attempts'}),entry=attempts.at(-1),id=entry.attempt_id;
 const beforeStudy=await get({op:'attempt',attempt_id:id});
 click('studyNext');assert.match(el('studyPosition').textContent,/1\//);
 at(70);at(67);assert.deepEqual(await get({op:'attempt',attempt_id:id}),beforeStudy);
 click('studyBack');assert.match(el('studyPosition').textContent,/0\//);
 click('studyClose');assert.equal(el('studyControls').hidden,true);assert.equal(document.activeElement,el('puzzleReveal'));assert.equal(el('studyResult').children.length,0);
 click('puzzleRetry');await wait(()=>el('studyResult').children.length===0&&!el('new').disabled);
 assert.match(el('attemptStatus').textContent,/Đã xem lời giải/);
 // A printed excerpt is not a terminal result. Exercise a known one-move book line.
 click('homeOpen');await wait(()=>!el('mainMenu').hidden);click('menuPuzzles');
 await wait(()=>el('puzzleList').children.length>0&&!el('menuPuzzles').disabled);
 el('puzzleDifficulty').value='';el('puzzleSearch').value='Thu binh bãi chiến';el('puzzleSearch').dispatch('input');
 const excerpt=el('puzzleList').children.find(x=>x.textContent.includes('Thu binh bãi chiến'));assert.ok(excerpt);excerpt.dispatch('click');
 await wait(()=>el('gameShell').dataset.screen==='game'&&!el('new').disabled);click('puzzleReveal');
 await wait(()=>!el('studyControls').hidden);click('studyNext');
 assert.equal(el('studyPosition').textContent,'Biến sách · 1/1 nước');click('studyClose');
 // Early submit in a fresh self-solve attempt cannot earn a verified success.
 click('homeOpen');await wait(()=>!el('mainMenu').hidden);click('menuPuzzles');
 await wait(()=>el('puzzleList').children.length>0&&!el('menuPuzzles').disabled);
 el('puzzleSearch').value='Hồng Môn toái đẩu';el('puzzleSearch').dispatch('input');
 const hong=el('puzzleList').children.find(x=>x.textContent.includes('Hồng Môn toái đẩu'));assert.ok(hong);hong.dispatch('click');
 await wait(()=>el('gameShell').dataset.screen==='game'&&!el('new').disabled);
 click('puzzleSubmit');await wait(()=>el('puzzleResult').children.length>=3&&!el('new').disabled);
 assert.ok(!el('puzzleResult').children.some(x=>x.textContent.includes('Đã giải đúng')));
 assert.ok(el('puzzleResult').children.some(x=>x.textContent.includes('Không tính vào thành tích độc lập')));
 // Official finished game report, not generated by the browser.
 click('homeOpen');await wait(()=>!el('mainMenu').hidden);click('menuLocal');
 await start('local');at(70);at(67);await wait(()=>history().length===1&&!el('new').disabled);
 click('resign');await wait(()=>!el('gameAnalysis').hidden&&!el('gameReport').disabled);
 el('analysisSide').value='red';click('gameReport');await wait(()=>el('gameResult').children.length>=2&&!el('gameReport').disabled);
 assert.ok(el('gameResult').children.some(x=>x.textContent.includes('Đã chấm')));
 assert.equal(el('contributionPanel').hidden,true); // resign does not replay as terminal
 // Real terminal natural repetition. Consent UI must require both actor
 // declarations and both seats; only outbound transport is shimmed here.
 await start('local');
 const square=coord=>(9-Number(coord[1]))*9+coord.charCodeAt(0)-97;
 const repetition=['b0c2','b9c7','c2b0','c7b9','b0c2','b9c7','c2b0','c7b9'];
 for(const [i,m] of repetition.entries()){at(square(m.slice(0,2)));at(square(m.slice(2)));await wait(()=>history().length===i+1&&!el('new').disabled);}
 assert.equal(el('status').textContent,'Hòa cờ');assert.equal(el('contributionPanel').hidden,false);assert.equal(donations.length,0);
 click('contributionPrepare');await wait(()=>!el('contributionForm').hidden&&!el('new').disabled);
 assert.equal(el('contributionSend').disabled,true);click('contributionSend');assert.equal(donations.length,0);
 el('contributionRedActor').value='agent';el('contributionRedActor').dispatch('change');
 el('contributionBlackActor').value='assisted';el('contributionBlackActor').dispatch('change');
 el('contributionToggle').checked=true;el('contributionToggle').dispatch('change');
 el('contributionRed').checked=true;el('contributionRed').dispatch('change');assert.equal(el('contributionSend').disabled,true);
 el('contributionBlack').checked=true;el('contributionBlack').dispatch('change');assert.equal(el('contributionSend').disabled,false);
 click('contributionSend');await wait(()=>el('contributionForm').hidden);
 assert.equal(donations.length,1);assert.deepEqual(donations[0].moves,repetition);assert.deepEqual(donations[0].actors,{red:'agent',black:'assisted'});assert.equal(donations[0].consent,true);
 assert.ok(el('contributionStatus').textContent.includes('Mã biên nhận'));



 console.log('PASS: explicit main menu, real puzzle catalog/reveal/retry, full browser UI handlers, read-only review and direct handicap, timed native match/pause/resume/undo, WXF gate, Cờ úp, actual machine opening, saved and profile');
}finally{for(const id of intervals)clearInterval(id);await g.close();await rm(root,{recursive:true,force:true})}
