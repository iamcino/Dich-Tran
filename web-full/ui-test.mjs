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
const nativeFetch=globalThis.fetch;let cookie,sessionRequests=0,createRequests=0,moveRequests=0,pauseRequests=0,resignRequests=0,refuseCreate=true,loseMoveReply=true,expireSession=false,holdNextState=false,holdBeforeState=false,heldState=false,releaseState,stateRequests=0,coEngineRequests=0,loseCoEngineReply=false;const donations=[],creates=[],coCreates=[];
globalThis.fetch=async(url,options)=>{
 if(url==='/api/v1/submissions'){assert.equal(options.credentials,'omit');donations.push(JSON.parse(options.body));return new Response(JSON.stringify({status:'accepted'}),{status:201});}
 // Test HTTP proxy refusal and gateway refusal before accepting the real session.
 if(url==='/api/session'){
  sessionRequests++;
  if(sessionRequests===1)return new Response('<html>busy</html>',{status:429,headers:{'Content-Type':'text/html'}});
  if(sessionRequests===2)return new Response(JSON.stringify({gateway_error:'session_capacity'}),{status:503});
 }
 const command=url==='/api/host'?JSON.parse(options.body):null;
 if(command?.op==='create'){createRequests++;creates.push(command);if(refuseCreate){refuseCreate=false;return new Response(JSON.stringify({gateway_error:'capacity_busy'}),{status:503})}}
 if(command?.op==='create_co_up')coCreates.push(command);
 if(command?.op==='co_up_engine_move')coEngineRequests++;
 if(command?.op==='move')moveRequests++;if(command?.op==='pause')pauseRequests++;if(command?.op==='resign')resignRequests++;
 if(command?.op==='get_state'){
  stateRequests++;
  if(holdBeforeState){holdBeforeState=false;heldState=true;await new Promise(resolve=>releaseState=resolve);heldState=false;}
 }
 if(expireSession&&command)return new Response(JSON.stringify({gateway_error:'session_required'}),{status:401});
 if(url==='./build.json')return nativeFetch(g.url+'/build.json');
 if(url instanceof URL&&url.protocol==='file:')return new Response(readFileSync(url));
 const res=await nativeFetch(g.url+url,{...options,headers:{...options?.headers,origin:g.url,...(cookie?{cookie}:{})}});
 if(res.headers.has('set-cookie'))cookie=res.headers.get('set-cookie').split(';')[0];
 // Hold a real *completed* response, not just delay before sending. This
 // reproduces delayed network delivery on a single-flight native Host.
 if(command?.op==='get_state'&&holdNextState){holdNextState=false;heldState=true;await new Promise(resolve=>releaseState=resolve);heldState=false;}
 // Let Host actually commit, then lose the transport receipt. Never resend it.
 if(command?.op==='move'&&loseMoveReply){loseMoveReply=false;assert.equal(res.status,200);const receipt=await res.json();assert.ok(!receipt.error&&!receipt.failed);throw new TypeError('simulated loss after commit');}
 if(command?.op==='co_up_engine_move'&&loseCoEngineReply){loseCoEngineReply=false;assert.equal(res.status,200);const x=await res.json();assert.ok(x.receipt?.ok);throw new TypeError('simulated loss after machine commit');}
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
 querySelector(){return {disabled:false}}
 scrollIntoView(){}
 focus(){globalThis.document.activeElement=this}
}
const elements=new Map(),el=id=>elements.get(id)||elements.set(id,new Element()).get(id);
el("mode").value="machine";el("coveredOpponent").value="local";el("startType").value="normal";el("fen").value="";el("puzzleSearch").value="";el("puzzleDifficulty").value="";el("oddsGiver").value="red";el("oddsFirst").value="giver";el("pauseRestriction").hidden=true;
globalThis.addEventListener=()=>{};
// Document is an event target, including the visibility lifecycle used by
// the optional retained renderer. Dispatch actual events when changing the
// shim's hidden state instead of silently bypassing registered handlers.
globalThis.document=Object.assign(new EventTarget(),{
 getElementById:el,createElement:()=>new Element(),documentElement:{dataset:{}},hidden:false
});
const storage=new Map();
globalThis.localStorage={getItem:k=>storage.get(k)??null,setItem:(k,v)=>storage.set(k,String(v))};
const savedMachine=()=>{const {side,level,rule,control}=JSON.parse(storage.get('dt-full-prefs')||'{}');return {side,level,rule,control}};
globalThis.devicePixelRatio=1;globalThis.ImageData=class {};globalThis.ResizeObserver=class{observe(){}};globalThis.matchMedia=()=>({matches:false});globalThis.confirm=()=>true;
// Observe the real WASM render and pose calls without mocking match data.
const {instantiate,validate}=WebAssembly;let motionTrace=null,outdated=true;
WebAssembly.validate=(...args)=>!outdated&&validate(...args);
WebAssembly.instantiate=async(...args)=>{
 if(outdated)throw new WebAssembly.CompileError('invalid opcode 0xfd');
 const result=await instantiate(...args),e=result.instance.exports;let pose=-1;
 const exports={...e,dt_motion_ms(ms){pose=ms;return e.dt_motion_ms(ms)},dt_render(w,h){
  if(motionTrace)motionTrace.push({ply:e.dt_ply(),pose});return e.dt_render(w,h);
 }};
 return {...result,instance:{exports}};
};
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
async function start(mode,side='red',rule='0',control='none',opponent='local',level='0'){
 el('mode').value=mode;el('execution').value='host';el('coveredOpponent').value=opponent;el('side').value=side;el('rule').value=rule;el('level').value=level;el('control').value=control;
 click('new');flipped=(mode==='machine'||mode==='covered'&&opponent==='machine')&&side==='black';focus=flipped?4:85;
 await wait(()=>!el('new').disabled&&history().length===(flipped?1:0));
}
try{
 await import('./dist/full.js');
 assert.equal(storage.has('dt-full-prefs'),false,'initial render must not save preferences');
 // Trình duyệt không có SIMD chỉ thấy câu nhắc cập nhật, không có nút thử lại và chưa gọi máy chủ.
 assert.match(el('connectionStatus').textContent,/quá cũ/);assert.equal(el('connectionRetry').hidden,true);assert.equal(sessionRequests,0);
 outdated=false;click('connectionRetry');await wait(()=>!el('connectionRetry').disabled&&sessionRequests===1);
 assert.equal(el('mainMenu').hidden,false);assert.equal(el('connectionNotice').hidden,false);assert.equal(el('menuQuick').disabled,false,'renderer ready even when Host unavailable');
 assert.match(el('connectionStatus').textContent,/quá nhiều yêu cầu/);assert.equal(el('connectionRetry').hidden,false);
 click('connectionRetry');await wait(()=>/đang bận/.test(el('connectionStatus').textContent)&&!el('connectionRetry').disabled);assert.equal(el('menuQuick').disabled,false);
 click('connectionRetry');await wait(()=>sessionRequests===3&&el('connectionNotice').hidden&&!el('connectionRetry').disabled);assert.equal(el('menuQuick').disabled,false);
 // Guest session exists, but the first explicit Host worker request can still be refused.
 click('menuMachine');el('execution').value='host';el('control').value='600+5';click('new');await wait(()=>/đang bận/.test(el('connectionStatus').textContent)&&!el('new').disabled);
 assert.equal(createRequests,1);assert.equal(creates.at(-1).engine.level,'easy');assert.equal(storage.has('dt-full-prefs'),false);
 click('connectionRetry');await wait(()=>!el('connectionRetry').disabled&&/Đã kết nối lại/.test(el('connectionStatus').textContent));
 assert.equal(sessionRequests,3);assert.equal(createRequests,1);click('brandHome');await wait(()=>!el('mainMenu').hidden&&!el('menuQuick').disabled);
 assert.ok(el('loading').hidden);
 assert.equal(el('mainMenu').hidden,false);assert.equal(el('gameShell').hidden,true);assert.equal(document.activeElement,el('menuTitle'));
 click('menuLocal');assert.equal(el('gameShell').dataset.screen,'setup');assert.equal(el('mode').value,'local');assert.equal(document.activeElement,el('setupHeading'));
 // The rule help opens a static local page without changing game state.
 for(const [value,anchor] of [['0','casual-v1'],['1','wxf-2018'],['2','cxa-2020']]){
  el('rule').value=value;el('rule').dispatch('change');assert.equal(el('ruleHelp').href,'./rules.html#'+anchor);
 }
 el('rule').value='0';el('rule').dispatch('change');
 const markup=await (await nativeFetch(g.url+'/')).text();assert.ok(!markup.includes('id="quick"')&&markup.includes('id="menuQuick"')&&markup.includes('id="brandHome"'));
 const guide=await nativeFetch(g.url+'/rules.html');assert.equal(guide.status,200);
 const guideText=await guide.text();for(const id of ['basic','casual-v1','wxf-2018','cxa-2020','co-up-v1'])assert.ok(guideText.includes('id="'+id+'"'));
 await start('local','red','0','600+5');assert.equal(el('redCaptured').textContent,'Đỏ ăn: 0');assert.equal(el('blackCaptured').textContent,'Xanh ăn: 0');assert.equal(el('redClock').textContent,'10:00');assert.equal(document.activeElement,el('board'));
 // A hidden tab should not poll a running clock.
 document.hidden=true;document.dispatchEvent(new Event('visibilitychange'));
 const beforeHidden=stateRequests;await sleep(1200);assert.equal(stateRequests,beforeHidden);
 document.hidden=false;document.dispatchEvent(new Event('visibilitychange'));
 // Selection and target are accepted during a poll; the queued mutation
 // must not reach Host until that poll response has been applied.
 holdNextState=true;await wait(()=>heldState);
 assert.ok(!el('hint').textContent.includes('Đang xử lý trên Host'));
 at(70);assert.equal(el('hint').hidden,true);assert.equal(el('hint').textContent,'');
 at(67);await sleep(100);assert.equal(moveRequests,0);assert.ok(el('new').disabled);
 releaseState();await wait(()=>/Mất kết nối/.test(el('connectionStatus').textContent));
 assert.ok(el('new').disabled);assert.equal(history().length,0);assert.equal(moveRequests,1);
 click('connectionRetry');await wait(()=>history().length===1&&!el('new').disabled);
 assert.equal(moveRequests,1);assert.equal(sessionRequests,3);
 assert.deepEqual(history(),['h2 → e2']);
 click('reviewBack');assert.match(el('status').textContent,/Xem lại · 0/);assert.equal(el('undo').disabled,true);
 at(70);at(66);assert.deepEqual(history(),['h2 → e2']);click('reviewForward');assert.match(el('status').textContent,/Xem lại · 1/);
 click('reviewLive');assert.ok(el('status').textContent.startsWith('Xanh'));
 click('pause');await wait(()=>el('status').textContent==='Đã tạm dừng'&&!el('new').disabled);
 assert.ok(el('undo').disabled);click('pause');await wait(()=>el('status').textContent.startsWith('Xanh')&&!el('new').disabled);
 click('undo');await wait(()=>history().length===0&&!el('new').disabled);
 // A second caller may change the authoritative revision. A queued move
 // chosen on the older position must not be silently rebased to that revision.
 const raw=async payload=>await(await nativeFetch(g.url+'/api/host',{method:'POST',headers:{'Content-Type':'application/json',origin:g.url,cookie},body:JSON.stringify(payload)})).json();
 holdBeforeState=true;await wait(()=>heldState);
 const rows=await raw({op:'list'}),oldId=rows.find(x=>x.ply===0&&x.status==='active').match_id;
 const external=await raw({op:'get_state',match_id:oldId}),beforeMove=moveRequests;
 at(70);at(67);await sleep(100);assert.equal(moveRequests,beforeMove);
 const externalReceipt=await raw({v:1,op:'move',match_id:oldId,expected_rev:external.snapshot.rev,request_id:crypto.randomUUID(),move:'a3a4'});
 assert.ok(!externalReceipt.error&&!externalReceipt.failed);releaseState();
 await wait(()=>/Ván vừa thay đổi/.test(el('connectionStatus').textContent)&&!el('new').disabled);
 assert.deepEqual(history(),['a3 → a4']);assert.equal(moveRequests,beforeMove);
 // PR 40 regression: delayed old poll must not overwrite a new match.
 holdNextState=true;await wait(()=>heldState);
 const createsBefore=createRequests;click('brandHome');await sleep(100);
 assert.equal(createRequests,createsBefore);assert.equal(el('blackName').textContent,'Người chơi');
 releaseState();await wait(()=>!el('mainMenu').hidden&&!el('menuQuick').disabled);
 click('menuMachine');await start('machine','red','0','600+5');await wait(()=>el('blackName').textContent==='Máy'&&!el('new').disabled);
 assert.equal(createRequests,createsBefore+1);
 const firstQuick=await raw({op:'get_state',match_id:creates.at(-1).match_id});
 assert.equal(firstQuick.engine.side,'black');assert.equal(firstQuick.engine.level,'easy');
 assert.deepEqual(savedMachine(),{side:'red',level:'0',rule:'0',control:'600+5'});
 const parked=await raw({op:'get_state',match_id:oldId});
 assert.equal(parked.snapshot.status,'paused');assert.equal(parked.snapshot.ply,1);
 await sleep(1100);assert.equal(el('blackName').textContent,'Máy');
 const stillParked=await raw({op:'get_state',match_id:oldId});
 assert.equal(stillParked.snapshot.status,'paused');
 assert.equal(stillParked.clock.black_ms,parked.clock.black_ms);assert.equal(stillParked.clock.red_ms,parked.clock.red_ms);
 // Refusing a replacement must preserve the current match, already paused.
 click('brandHome');await wait(()=>!el('mainMenu').hidden&&!el('menuQuick').disabled);
 refuseCreate=true;click('menuQuick');await wait(()=>/đang bận/.test(el('connectionStatus').textContent));
 click('connectionRetry');await wait(()=>!el('menuQuick').disabled);
 assert.equal(el('menuContinue').hidden,false);assert.equal(el('status').textContent,'Đã tạm dừng');assert.equal(el('blackName').textContent,'Máy');
 // Tournament forbids undo.
 await start('local','red','1','300+3');
 assert.equal(el('pause').disabled,false);assert.equal(el('pauseRestriction').hidden,true);click('pause');await wait(()=>el('status').textContent==='Đã tạm dừng'&&!el('new').disabled);
 click('pause');await wait(()=>el('status').textContent.startsWith('Đỏ')&&!el('new').disabled);
 at(70);at(67);await wait(()=>history().length===1&&!el('new').disabled);assert.equal(el('undo').disabled,true);
 // Public Cờ úp true move.
 await start('covered');at(64);at(67);await wait(()=>history().length===1&&!el('new').disabled);assert.deepEqual(history(),['b2 → e2']);
 assert.equal(el('offer').disabled,true);click('reviewBack');assert.match(el('status').textContent,/Xem lại · 0/);click('reviewLive');
 // Cờ úp setup shows real opponent selector and disables unsupported Auto.
 const regularPrefs=savedMachine();
 click('homeOpen');await wait(()=>!el('mainMenu').hidden);click('menuCovered');
 assert.equal(el('coveredOpponentField').hidden,false);assert.equal(el('ruleHelp').href,'./rules.html#co-up-v1');assert.equal(el('coveredRuleText').hidden,false);assert.equal(el('rule').hidden,true);assert.equal(el('coveredOpponent').value,'local');assert.equal(el('side').disabled,true);
 el('coveredOpponent').value='machine';el('coveredOpponent').dispatch('change');
 assert.equal(el('side').disabled,false);assert.equal(el('level').disabled,false);for(const id of ['autoLevel','masterLevel'])assert.notEqual(el(id).disabled,true);
 assert.equal(el('rule').disabled,true);assert.equal(el('startType').disabled,true);
 await start('covered','red','0','none','machine');assert.equal(el('redName').textContent,'Bạn');assert.equal(el('blackName').textContent,'Máy');
 assert.equal(el('requestHint').disabled,true);assert.equal(el('undo').disabled,true);assert.equal(el('offer').disabled,true);
 assert.deepEqual(coCreates.at(-1).engine,{side:'black',level:'easy'});assert.deepEqual(savedMachine(),regularPrefs);
 assert.equal(el('privateCaptures').hidden,true);assert.equal(el('contributionPanel').hidden,true);
 // Capture a covered piece as the human, then lose the actual machine receipt.
 const coBefore=coEngineRequests;loseCoEngineReply=true;at(64);at(1);
 await wait(()=>/Mất kết nối/.test(el('connectionStatus').textContent));
 assert.equal(coEngineRequests,coBefore+1);assert.equal(history().length,1);assert.equal(el('privateCaptures').hidden,false);
 assert.match(el('privateCaptures').textContent,/chỉ bạn thấy/);
 click('connectionRetry');await wait(()=>history().length===2&&!el('new').disabled);
 assert.equal(coEngineRequests,coBefore+1,'must not repeat a committed machine move');
 click('reviewBack');click('reviewBack');assert.equal(el('privateCaptures').hidden,true);click('reviewLive');assert.equal(el('privateCaptures').hidden,false);
 const cuRed=await raw({op:'view',match_id:coCreates.at(-1).match_id});assert.equal(cuRed.snapshot.viewer,'red');
 const capture=cuRed.snapshot.plies[0].captured;assert.ok(capture.was_dark&&capture.piece<0);
 // Choosing the other side gives the machine its real opening turn, with
 // flipped human orientation. Local/public and machine prefs remain separate.
 click('homeOpen');await wait(()=>!el('mainMenu').hidden);click('menuCovered');
 el('coveredOpponent').value='machine';el('coveredOpponent').dispatch('change');await start('covered','black','0','300+3','machine');
 assert.equal(el('redName').textContent,'Máy');assert.equal(el('blackName').textContent,'Bạn');assert.equal(el('status').textContent.startsWith('Xanh'),true);
 assert.equal(el('privateCaptures').hidden,true);assert.deepEqual(savedMachine(),regularPrefs);
 const currentCu=coCreates.at(-1).match_id;
 click('homeOpen');await wait(()=>!el('mainMenu').hidden);click('menuSaved');await wait(()=>!el('new').disabled);click('refreshHostSaved');await wait(()=>el('savedList').children.some(x=>x.textContent.includes('Cờ úp · Đấu máy')));
 // Saved rows have distinct labels; reopening the current match must retain
 // its machine side and filtered view without a new creation.
 const row=el('savedList').children.find(x=>x.textContent.includes('Cờ úp · Đấu máy')&&x.textContent.includes('1 nước'));
 assert.ok(row);row.dispatch('click');await wait(()=>el('gameShell').dataset.screen==='game'&&!el('new').disabled);
 assert.equal(el('redName').textContent,'Máy');assert.equal(el('blackName').textContent,'Bạn');
 const reopened=await raw({op:'view',match_id:currentCu});assert.equal(reopened.snapshot.viewer,'black');
 assert.equal(reopened.snapshot.status,'paused');click('pause');await wait(()=>el('status').textContent.startsWith('Xanh')&&!el('new').disabled);
 // Switching to local board must clear the prior authorized capture note.
 await start('covered');assert.equal(el('privateCaptures').hidden,true);assert.equal(el('redName').textContent,'Người chơi');
 console.log('PASS: Cờ úp machine UI, both colors, lost receipt recovery, private captures, review, saved/reopen, separate Quick Play preferences');

 // Board-local odds editor never sends a move until an independently validated create.
 el('mode').value='local';el('mode').dispatch('change');el('startType').value='piece_odds';el('startType').dispatch('change');assert.equal(el('new').disabled,true);
 at(81);assert.match(el('oddsSummary').textContent,/1 quân/);at(81);assert.equal(el('new').disabled,true);at(81);
 click('new');await wait(()=>history().length===0&&!el('new').disabled);
 focus=85;let data=await (await fetch('/api/host',{method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify({op:'list'})})).json();
 let odds=data.find(x=>x.setup.initial_board?.[81]===0);assert.ok(odds,JSON.stringify(data));
 el('startType').value='move_odds';el('startType').dispatch('change');
 at(70);at(67);assert.equal(el('new').disabled,true);at(82);at(65);assert.match(el('oddsSummary').textContent,/2 nước/);
 click('new');await wait(()=>history().length===0&&!el('new').disabled&&el('status').textContent.startsWith('Xanh'));
 data=await (await fetch('/api/host',{method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify({op:'list'})})).json();
 assert.ok(data.some(x=>x.setup.initial_board?.[70]===0&&x.setup.initial_board?.[67]!==0&&x.setup.initial_board?.[82]===0));

 // Successful explicit machine setup is the Quick Play preference, even
 // after a local game or a refused different machine create.
 el('mode').value='machine';el('side').value='black';el('rule').value='1';el('level').value='1';el('control').value='300+3';
 click('new');flipped=true;focus=4;
 await wait(()=>!el('new').disabled&&history().length===1&&el('status').textContent.startsWith('Xanh'));
 assert.equal(el('undo').disabled,true);
 const lastConfig={side:'black',level:'1',rule:'1',control:'300+3'};
 assert.deepEqual(savedMachine(),lastConfig);
 const successful=await raw({op:'get_state',match_id:creates.at(-1).match_id});
 assert.equal(successful.engine.level,'medium');assert.equal(successful.engine.side,'red');assert.equal(successful.snapshot.ruleset,'wxf-2018');
 async function assertTournamentLock(current){
  assert.equal(el('pause').disabled,true);assert.equal(el('pauseRestriction').hidden,false);
  const pauses=pauseRequests,created=createRequests,resigns=resignRequests;
  click('pause');click('homeOpen');await wait(()=>/Luật thi đấu không cho tự tạm dừng/.test(el('connectionStatus').textContent)&&!el('new').disabled);
  assert.equal(el('gameShell').dataset.screen,'game');assert.ok(el('mainMenu').hidden);
  click('brandHome');await wait(()=>/Luật thi đấu không cho tự tạm dừng/.test(el('connectionStatus').textContent)&&!el('new').disabled);
  assert.ok(el('mainMenu').hidden);
  assert.equal(pauseRequests,pauses);assert.equal(createRequests,created);assert.equal(resignRequests,resigns);
  globalThis.confirm=()=>false;click('resign');globalThis.confirm=()=>true;
  assert.equal(resignRequests,resigns);
  await sleep(1100);
  const same=await raw({op:'get_state',match_id:current.snapshot.match_id});
  assert.equal(same.snapshot.status,'active');assert.equal(same.snapshot.rev,current.snapshot.rev);assert.equal(same.snapshot.ply,current.snapshot.ply);
  const running=current.snapshot.turn==='red'?'red_ms':'black_ms';
  assert.ok(same.clock[running]<current.clock[running]);assert.equal(el('resign').disabled,false);
 }
 await assertTournamentLock(successful);
 // Timed WXF against a separate engine identity may not be paused.
 // End explicitly before starting a local game; no silent forfeiture.
 click('resign');await wait(()=>!el('gameAnalysis').hidden&&!el('new').disabled);
 await start('local');assert.deepEqual(savedMachine(),lastConfig);
 el('mode').value='machine';el('side').value='red';el('rule').value='0';el('level').value='2';el('control').value='none';refuseCreate=true;
 click('new');await wait(()=>/đang bận/.test(el('connectionStatus').textContent));
 click('connectionRetry');await wait(()=>!el('new').disabled);assert.deepEqual(savedMachine(),lastConfig);
 click('brandHome');await wait(()=>!el('mainMenu').hidden&&!el('menuQuick').disabled);
 click('menuQuick');flipped=true;focus=4;
 await wait(()=>!el('new').disabled&&history().length===1&&el('status').textContent.startsWith('Xanh'));
 const remembered=await raw({op:'get_state',match_id:creates.at(-1).match_id});
 assert.equal(remembered.engine.level,'medium');assert.equal(remembered.engine.side,'red');assert.equal(remembered.snapshot.ruleset,'wxf-2018');assert.deepEqual(creates.at(-1).setup.control,{base_s:300,increment_s:3});
 assert.deepEqual(savedMachine(),lastConfig);
 click('resign');await wait(()=>!el('gameAnalysis').hidden&&!el('new').disabled);
 click('refreshHostSaved');await wait(()=>el('savedList').children.length>=4&&!el('new').disabled);
 click('refreshProfile');await wait(()=>el('profileData').children.length>=1&&!el('new').disabled);
 assert.match(el('profileData').children[0].textContent,/Đang làm quen/);
 // Menu returns to a separate destination, pauses the active game first.
 click('homeOpen');await wait(()=>!el('mainMenu').hidden);
 assert.equal(el('menuContinue').hidden,true);assert.equal(el('menuReview').hidden,false);assert.equal(el('menuReviewTitle').textContent,'Xem ván vừa chơi');assert.equal(el('menuQuickTitle').textContent,'Chơi nhanh');
 click('menuPuzzles');await wait(()=>el('puzzleList').children.length>0&&!el('menuPuzzles').disabled);
 const nativeCatalog=await raw({op:'puzzles'});
 assert.ok(nativeCatalog.length>=1321,'Engine catalog shall include the new verified puzzles');
 assert.equal(el('puzzleCount').textContent,nativeCatalog.length+' thế cờ');assert.equal(document.activeElement,el('puzzlesHeading'));
 el('puzzleDifficulty').value='easy';el('puzzleDifficulty').dispatch('change');assert.ok(el('puzzleList').children.length>0);
 const first=el('puzzleList').children[0];first.dispatch('click');await wait(()=>el('gameShell').dataset.screen==='game'&&!el('new').disabled);
 assert.equal(el('puzzleActions').hidden,false);assert.equal(document.activeElement,el('board'));
 click('homeOpen');await wait(()=>!el('mainMenu').hidden);assert.equal(el('menuContinueTitle').textContent,'Tiếp tục giải thế');assert.equal(el('menuContinue').hidden,false);assert.equal(el('menuReview').hidden,true);assert.equal(document.activeElement,el('menuTitle'));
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
 click('studyClose');assert.equal(el('studyControls').hidden,true);assert.equal(document.activeElement,el('matchInfoOpen'));assert.equal(el('studyResult').children.length,0);
 click('homeOpen');await wait(()=>!el('mainMenu').hidden);assert.equal(el('menuContinue').hidden,true);assert.equal(el('menuReview').hidden,false);assert.equal(el('menuReviewTitle').textContent,'Xem lượt giải');assert.equal(el('menuQuickTitle').textContent,'Chơi nhanh');
 click('menuReview');await wait(()=>el('gameShell').dataset.screen==='game'&&!el('new').disabled);
 click('puzzleRetry');await wait(()=>el('studyResult').children.length===0&&!el('new').disabled);
 assert.match(el('attemptStatus').textContent,/Đã xem lời giải/);
 // A printed excerpt is not a terminal result. Exercise a known one-move book line.
 click('homeOpen');await wait(()=>!el('mainMenu').hidden);assert.equal(el('menuContinue').hidden,false);assert.equal(el('menuReview').hidden,true);click('menuPuzzles');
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
 assert.equal(el('status').textContent,'Hòa cờ');assert.equal(el('resultBanner').hidden,false);assert.equal(el('resultTitle').textContent,'Hòa cờ');assert.equal(el('resultReason').textContent,'Lặp thế cờ');assert.equal(el('resultBanner').dataset.tone,'draw');assert.equal(el('contributionPanel').hidden,false);assert.equal(donations.length,0);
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
 // A genuinely expired session requires an explicit reload; don't silently
 // issue a new guest cookie, hide the old match, or submit another action.
 expireSession=true;click('refreshProfile');
 await wait(()=>/Phiên khách đã hết hạn/.test(el('connectionStatus').textContent));
 assert.equal(el('connectionRetry').textContent,'Tải lại trang');
 assert.equal(history().length,8);assert.equal(sessionRequests,3);assert.equal(intervals.size,1);
 // Reload the production module as a new document with the same storage.
 // No preferences are injected manually, and the new Quick action creates a
 // genuine native Host game with the saved setup.
 for(const id of intervals)clearInterval(id);intervals.clear();elements.clear();expireSession=false;
 el("mode").value="machine";el("coveredOpponent").value="local";el("startType").value="normal";el("fen").value="";el("puzzleSearch").value="";el("puzzleDifficulty").value="";el("oddsGiver").value="red";el("oddsFirst").value="giver";el("pauseRestriction").hidden=true;
 await import('./dist/full.js?reload');
 await wait(()=>!el('menuQuick').disabled);
 click('menuQuick');await wait(()=>!el('new').disabled&&history().length===1&&el('status').textContent.startsWith('Xanh'));
 const afterReload=await raw({op:'get_state',match_id:creates.at(-1).match_id});
 assert.equal(afterReload.engine.level,'medium');assert.equal(afterReload.engine.side,'red');assert.equal(afterReload.snapshot.ruleset,'wxf-2018');
 assert.deepEqual(creates.at(-1).setup.control,{base_s:300,increment_s:3});assert.deepEqual(savedMachine(),lastConfig);
 console.log('PASS: first-run Quick Easy, last successful machine configuration survives local/failed create and reload');
 // CXA same lock, and two machine-game exceptions. UI never creates an
 // implicit resignation or sends a forbidden pause.
 click('resign');await wait(()=>!el('gameAnalysis').hidden&&!el('new').disabled);
 await start('machine','red','2','300+3');
 const cxa=await raw({op:'get_state',match_id:creates.at(-1).match_id});
 assert.equal(cxa.snapshot.ruleset,'cxa-2020');await assertTournamentLock(cxa);
 click('resign');await wait(()=>!el('gameAnalysis').hidden&&!el('new').disabled);
 for(const [rule,control] of [['0','300+3'],['1','none']]){
  if(!el('mainMenu').hidden)click('menuMachine');
  await start('machine','red',rule,control);assert.equal(el('pause').disabled,false);assert.equal(el('pauseRestriction').hidden,true);
  click('pause');await wait(()=>el('status').textContent==='Đã tạm dừng'&&!el('new').disabled);
  click('pause');await wait(()=>el('status').textContent.startsWith('Đỏ')&&!el('new').disabled);
  click('homeOpen');await wait(()=>!el('mainMenu').hidden);
  assert.equal((await raw({op:'get_state',match_id:creates.at(-1).match_id})).snapshot.status,'paused');
 }
 console.log('PASS: WXF/CXA timed machine lock, clock continues, no forbidden pause/navigation mutation; local/Casual/untimed exceptions');



 // Drive display callbacks explicitly while exercising production handlers
 // and the real Host. The newly committed ply must first be painted at its
 // origin, never at the final destination and then jumped backwards.
 await start('local','red','0','600+5');
 motionTrace=[];const startPoll=stateRequests;
 await wait(()=>stateRequests>startPoll);
 await sleep(100);assert.equal(motionTrace.length,0,'clock-only poll repainted the board');
 let frameId=0;const frames=new Map();
 globalThis.requestAnimationFrame=fn=>{const id=++frameId;frames.set(id,fn);return id};
 globalThis.cancelAnimationFrame=id=>frames.delete(id);
 const step=t=>{const pending=[...frames.values()];frames.clear();assert.equal(pending.length,1);pending[0](t)};
 at(70);motionTrace=[];const n=moveRequests;at(67);
 await wait(()=>frames.size===1);
 const committedPaints=motionTrace.filter(f=>f.ply===1);
 assert.deepEqual(committedPaints.map(f=>f.pose),[0],'final-pose flash before origin');
 step(1000);step(1016);step(1100);step(1400);
 await wait(()=>!el('new').disabled&&history().length===1);
 assert.equal(moveRequests,n+1);
 assert.equal(motionTrace.filter(f=>f.ply===1).at(-1).pose,-1);
 assert.ok(motionTrace.some(f=>f.ply===1&&f.pose===16));
 assert.equal(frames.size,0);
 delete globalThis.requestAnimationFrame;delete globalThis.cancelAnimationFrame;motionTrace=null;
 console.log('PASS: real committed move starts at origin, display-clock motion, settled end; clock-only polls do not repaint');
 // Actual terminal result is from Host, not a guessed check or player color.
 const mateFen='4k4/R8/1R7/9/9/9/7p1/9/9/3K5 w - - 0 1';
 el('startType').value='fen';el('fen').value=mateFen;
 await start('machine','red','0','none');
 assert.equal(el('hint').hidden,true);assert.equal(el('resultBanner').hidden,true);
 at(19);assert.equal(el('hint').hidden,true);at(1);
 await wait(()=>!el('resultBanner').hidden&&!el('new').disabled);
 let mate=await raw({op:'get_state',match_id:creates.at(-1).match_id});
 assert.equal(mate.snapshot.status,'finished');assert.equal(mate.snapshot.reason,'checkmate');assert.equal(mate.snapshot.winner,'red');
 assert.equal(el('resultTitle').textContent,'Bạn thắng');assert.equal(el('resultReason').textContent,'Chiếu hết');
 assert.equal(el('resultBanner').dataset.tone,'win');assert.equal(el('resultBanner').dataset.animate,'true');
 click('resultClose');assert.equal(el('resultBanner').hidden,true);assert.equal(el('resultNote').textContent,'Chiếu hết');assert.equal(el('status').textContent,'Bạn thắng');
 click('reviewBack');assert.equal(el('resultBanner').hidden,true);click('reviewLive');assert.equal(el('resultBanner').hidden,true);
 el('startType').value='fen';el('fen').value=mateFen;
 // Máy nương tay có thể bỏ lỡ chiếu bí, nên dùng Kỳ Tiên để chắc chắn thua.
 await start('machine','black','0','none','local','3');
 await wait(()=>!el('resultBanner').hidden&&!el('new').disabled);
 mate=await raw({op:'get_state',match_id:creates.at(-1).match_id});
 assert.equal(mate.snapshot.status,'finished');assert.equal(mate.snapshot.reason,'checkmate');assert.equal(mate.snapshot.winner,'red');
 assert.equal(el('resultTitle').textContent,'Bạn thua');assert.equal(el('resultReason').textContent,'Chiếu hết');assert.equal(el('resultBanner').dataset.tone,'loss');
 console.log('PASS: actual Host mate-in-one win and loss, draw result, reason, dismiss/review and no tap reminder');
 console.log('PASS: saved clock parking and refused replacement, hidden-tab polling, nonblocking queued poll, stale action rejection, old-poll/new-game ordering, 429/503 recovery, authoritative lost-receipt recovery without reissue, explicit main menu, real puzzle catalog/reveal/retry, full browser UI handlers, read-only review and direct handicap, timed native match/pause/resume/undo, WXF gate, Cờ úp, actual machine opening, saved and profile');
}finally{WebAssembly.instantiate=instantiate;releaseState?.();for(const id of intervals)clearInterval(id);await g.close();await rm(root,{recursive:true,force:true})}
