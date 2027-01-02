import assert from 'node:assert/strict';
import {mkdtemp,rm,readFile} from 'node:fs/promises';
import {WASI} from 'node:wasi';
import {tmpdir} from 'node:os';
import {join,resolve} from 'node:path';
import {createGateway} from './gateway.mjs';
import {Sessions} from './sessions.mjs';
const exe=resolve(process.argv[2]||'target/debug/cino-host');
const root=await mkdtemp(join(tmpdir(),'dt-web-full-'));
let g;
try{
 g=await createGateway({exe,dataRoot:join(root,'data'),dist:resolve('web-full/dist'),maxWorkers:2,idleMs:60000});
 async function post(path,body,cookie,origin=g.url) {
  const response=await fetch(g.url+path,{method:'POST',headers:{'content-type':'application/json',origin,...(cookie?{cookie}:{})},body:JSON.stringify(body)});
  return {status:response.status,cookie:response.headers.get('set-cookie')?.split(';')[0],value:await response.json()};
 }
 async function host(cmd,cookie){const r=await post('/api/host',cmd,cookie);assert.equal(r.status,200,JSON.stringify(r));return r.value;}
 assert.equal((await post('/api/host',{op:'list'})).status,401);
 assert.equal((await post('/api/session',{},null,'https://untrusted.example')).status,403);
 const a=await post('/api/session',{}),b=await post('/api/session',{});
 assert.notEqual(a.cookie,b.cookie);assert.equal(a.status,200);
 const wasi=new WASI({version:"preview1",args:[],env:{},preopens:{}});
 const wasm=await WebAssembly.instantiate(await readFile("web-full/dist/engine.wasm"),wasi.getImportObject());wasi.initialize(wasm.instance);const e=wasm.instance.exports;
 const show=(snapshot,viewer=0)=>{const bytes=new TextEncoder().encode(JSON.stringify(snapshot)),ptr=e.dt_remote_input(bytes.length);assert.ok(ptr);new Uint8Array(e.memory.buffer,ptr,bytes.length).set(bytes);return viewer?e.dt_remote_commit_viewer(viewer):e.dt_remote_commit()};
 let match=await host({op:'create',match_id:'W1',setup:{red:'attacker',black:'someone-else',ruleset:'casual-v1',allow_undo:true,control:{base_s:300,increment_s:3}}},a.cookie);
 assert.equal(match.setup.red,'web-player');assert.equal(match.setup.black,'web-player');assert.equal(match.snapshot.ply,0);assert.ok(match.clock);
 assert.equal(show(match.snapshot),1);assert.equal(e.dt_remote_rev(),0n);assert.equal(e.dt_remote_choose(70),1);assert.equal(e.dt_remote_choose(67),2);assert.equal(e.dt_ply(),0);assert.equal(e.dt_apply_move(70,67),0);assert.equal(e.dt_engine_move,undefined,'Full has no local engine export');assert.ok(e.dt_render(390,440)>0);
 const foreign=await host({op:'get_state',match_id:'W1'},b.cookie);assert.ok(foreign.failed);
 assert.deepEqual(await host({op:'list'},b.cookie),[]);
 const mv={v:1,op:'move',match_id:'W1',expected_rev:0,request_id:'1',move:'h2e2'};
 const receipt=await host(mv,a.cookie);
 assert.ok(!receipt.error&&!receipt.failed,JSON.stringify(receipt));
 const duplicate=await host(mv,a.cookie);assert.deepEqual(duplicate,receipt);
 const stale=await host({...mv,request_id:'2',move:'a3a4'},a.cookie);assert.equal(stale.error,'stale_rev');
 match=await host({op:'get_state',match_id:'W1'},a.cookie);
 assert.equal(match.snapshot.ply,1);assert.deepEqual(match.snapshot.history,['h2e2']);
 assert.equal(show(match.snapshot),1);assert.equal(e.dt_remote_rev(),1n);assert.equal(e.dt_ply(),1);assert.equal(e.dt_cell(67),6);assert.equal(e.dt_undo(),0);
 // Real engine seat and actual engine reply: no browser-generated legal moves.
 const vs=await host({op:'create',match_id:'M1',setup:{ruleset:'casual-v1'},engine:{side:'red',level:'easy'}},a.cookie);
 assert.equal(vs.engine.side,'red');assert.equal(vs.setup.red,'cino-engine');
 const best=await host({op:'engine_move',match_id:'M1'},a.cookie);
 assert.ok(best.receipt&&!best.failed,JSON.stringify(best));
 const bundled=JSON.parse(await readFile(new URL('../crates/engine/models/bundled.json',import.meta.url),'utf8')).id;
 assert.notEqual(bundled,'baseline');
 assert.equal(best.best.model,bundled,'fresh Web Host must select the shipped model');
 assert.equal((await host({op:'get_state',match_id:'M1'},a.cookie)).snapshot.ply,1);
 // All five current ordinary-game choices must use exactly the shipped
 // network, including full-strength Kỳ Tiên. Do not infer this from labels.
 for(const level of ['medium','hard','auto','master']){
  const id='model-'+level;
  const start=await host({op:'create',match_id:id,setup:{ruleset:'casual-v1'},engine:{side:'red',level}},a.cookie);
  assert.equal(start.engine.level,level);
  const result=await host({op:'engine_move',match_id:id},a.cookie);
  assert.ok(result.receipt&&!result.failed,JSON.stringify(result));
  assert.equal(result.best.model,bundled,level);
  assert.equal((await host({op:'get_state',match_id:id},a.cookie)).snapshot.ply,1);
 }
 // Cờ úp public projection only: malicious private-view request is normalized.
 const co=await host({op:'create_co_up',match_id:'CU1',setup:{ruleset:'co-up-v1'}},a.cookie);
 assert.ok(co.snapshot,JSON.stringify(co));
 const cv=await host({op:'view',match_id:'CU1',viewer:'red'},a.cookie);
 assert.equal(cv.snapshot.viewer,'public');assert.equal(cv.snapshot.board.filter(x=>Math.abs(x)===8).length,30);
 assert.equal(show(cv.snapshot),1);assert.equal(e.dt_cell(0),-8);assert.ok(e.dt_render(390,440)>0);assert.equal(show({...cv.snapshot,viewer:'red'}),0);assert.equal(e.dt_cell(0),-8);
 const flip=await host({v:1,op:'move',match_id:'CU1',expected_rev:0,request_id:'cu1',move:'b2e2'},a.cookie);
 assert.ok(!flip.error&&!flip.failed,JSON.stringify(flip));
 const after=await host({op:'view',match_id:'CU1',viewer:'black'},a.cookie);
 assert.equal(after.snapshot.viewer,'public');assert.equal(after.snapshot.board.filter(x=>Math.abs(x)===8).length,29);
 assert.equal(show(after.snapshot),1);assert.equal(e.dt_ply(),1);assert.ok(e.dt_render(390,440)>0);
 const face=e.dt_cell(67);assert.notEqual(Math.abs(face),8);assert.notEqual(face,0);
 assert.equal(e.dt_remote_review(0),1);assert.equal(e.dt_cell(64),8);assert.equal(e.dt_cell(67),0);assert.equal(e.dt_remote_choose(0),0);
 assert.equal(e.dt_remote_rev(),BigInt(after.snapshot.rev));assert.equal(e.dt_ply(),1);
 assert.equal(e.dt_remote_review(-1),1);assert.equal(e.dt_cell(67),face);
 // Editor's board and selection cannot become a live revision.
 assert.equal(e.dt_setup_begin(1,0),1);assert.equal(e.dt_setup_choose(81),2);assert.equal(e.dt_cell(81),0);
 assert.equal(e.dt_setup_choose(85),0);assert.equal(e.dt_setup_choose(81),2);assert.equal(e.dt_setup_count(),0);e.dt_setup_clear();
 assert.equal(e.dt_cell(67),face);assert.equal(e.dt_remote_rev(),BigInt(after.snapshot.rev));

 // Real Cờ úp machine jobs for all levels, both colors. The authorized
 // single-seat view is chosen by Host; explicit viewer overrides are public.
 const cuMachine=[];
 assert.ok((await host({op:'co_up_engine_move',match_id:'CU1',expected_rev:after.snapshot.rev},a.cookie)).failed);
 for(const [side,level] of ['red','black'].flatMap(side=>['easy','medium','hard'].map(level=>[side,level])).concat([['red','auto'],['black','master']])){
  const id='CU-'+side+'-'+level,opponent=side==='red'?'black':'red',viewCode=side==='red'?1:2;
  let state=await host({op:'create_co_up',match_id:id,setup:{red:'spoof',black:'cino-engine',ruleset:'co-up-v1',control:{base_s:300,increment_s:3}},engine:{side:opponent,level}},a.cookie);
  assert.deepEqual(state.engine,{side:opponent,level});assert.equal(state.snapshot.viewer,side);
  assert.equal(state.setup[side],'web-player');assert.equal(state.setup[opponent],'cino-engine');
  assert.equal(state.snapshot.board.filter(x=>Math.abs(x)===8).length,30);
  assert.equal(show(state.snapshot),0,'public WASM entry must reject a private view');
  assert.equal(show(state.snapshot,viewCode===1?2:1),0,'wrong view rejected');
  assert.equal(show(state.snapshot,viewCode),1);
  assert.ok((await host({op:'view',match_id:id},b.cookie)).failed);
  assert.ok((await host({op:'engine_move',match_id:id},a.cookie)).failed);
  if(side==='red'){
   assert.ok((await host({op:'co_up_engine_move',match_id:id,expected_rev:state.snapshot.rev},a.cookie)).failed);
   // Opening cannon can capture the opposite covered horse over its cannon.
   const move='b2b9';assert.ok(state.snapshot.legal.includes(move));
   const command={v:1,op:'move',match_id:id,expected_rev:state.snapshot.rev,request_id:'first-'+id,move};
   const receipt=await host(command,a.cookie);assert.ok(!receipt.error&&!receipt.failed,JSON.stringify(receipt));
   assert.deepEqual(await host(command,a.cookie),receipt);
   state=await host({op:'view',match_id:id},a.cookie);
   const capture=state.snapshot.plies[0].captured;assert.ok(capture.was_dark&&capture.piece<0);
   const pub=await host({op:'view',match_id:id,viewer:opponent},a.cookie);
   assert.equal(pub.snapshot.viewer,'public');assert.equal(pub.snapshot.plies[0].captured.piece,undefined);
   const history=await host({op:'view_history',match_id:id,viewer:opponent},a.cookie);
   assert.equal(history.viewer,'public');assert.equal(history.plies[0].captured.piece,undefined);
   const ownHistory=await host({op:'view_history',match_id:id},a.cookie);
   assert.equal(ownHistory.viewer,side);assert.equal(ownHistory.plies[0].captured.piece,capture.piece);
   assert.ok((await host({op:'co_up_engine_move',match_id:id,expected_rev:0},a.cookie)).failed);
  }
  assert.equal(state.snapshot.turn,opponent);
  const wrong=await host({v:1,op:'move',match_id:id,expected_rev:state.snapshot.rev,request_id:'wrong-seat-'+id,move:state.snapshot.legal[0]},a.cookie);
  assert.equal(wrong.error,'wrong_turn');
  const prior=state.snapshot,ret=await host({op:'co_up_engine_move',match_id:id,expected_rev:prior.rev},a.cookie);
  assert.deepEqual(Object.keys(ret),['receipt'],'no private engine job/PV/event returned');
  assert.ok(ret.receipt&&!ret.receipt.error,JSON.stringify(ret));assert.ok(!JSON.stringify(ret).includes('captured'));
  state=await host({op:'view',match_id:id},a.cookie);
  assert.equal(state.snapshot.ply,prior.ply+1);assert.equal(state.snapshot.rev,prior.rev+1);
  assert.equal(state.snapshot.viewer,side);assert.ok(prior.legal.includes(state.snapshot.plies.at(-1).move));
  assert.ok((await host({op:'co_up_engine_move',match_id:id,expected_rev:prior.rev},a.cookie)).failed);
  assert.ok((await host({op:'co_up_engine_move',match_id:id,expected_rev:state.snapshot.rev},a.cookie)).failed);
  for(const [i,p] of state.snapshot.plies.entries())if(p.captured?.was_dark&&i%2===(opponent==='red'?0:1))assert.equal(p.captured.piece,undefined);
  assert.equal(show(state.snapshot,viewCode),1);assert.equal(e.dt_ply(),state.snapshot.ply);
  assert.ok(e.dt_render(390,440)>0);assert.equal(e.dt_remote_review(0),1);assert.equal(e.dt_cell(64),8);assert.equal(e.dt_remote_review(-1),1);
  cuMachine.push({id,side,level,snapshot:state.snapshot});
 }
 const machineList=await host({op:'list_co_up'},a.cookie);
 for(const saved of cuMachine)assert.deepEqual(machineList.find(x=>x.match_id===saved.id).engine,{side:saved.side==='red'?'black':'red',level:saved.level});
 console.log('PASS: eight Cờ úp machine games, real legal moves, viewer/receipt isolation, stale/opponent rejection, private capture and public WASM gate');
 assert.equal((await post('/api/host',{op:'subscribe',match_id:'W1'},a.cookie)).status,400);
 const puzzles=await host({op:'puzzles'},a.cookie);
 assert.ok(puzzles.length>=1321);console.log('Catalog from real Host:',puzzles.length);
 // The actual printed one-move excerpt has no terminal outcome. The study
 // board is separate, validated against the explicit attempt and cannot move.
 const book=puzzles.find(p=>p.key.puzzle_id==='thu-binh-bai-chien');assert.ok(book);
 assert.equal(book.title,'Thu binh bãi chiến (Thu quân, ngừng trận)');
 assert.equal(puzzles.find(p=>p.key.puzzle_id==='thich-tinh-31').title,'Binh quý chuyết tốc (Quý tốc chiến hơn cầu toàn)');
 const attempt=await host({op:'start_attempt',start:{v:1,puzzle:book.key,profile_id:'ignored',request_id:'study-start'}},a.cookie);
 assert.ok((await host({op:'study',attempt_id:attempt.attempt_id},a.cookie)).failed);
 const reveal=await host({op:'command_attempt',command:{v:1,attempt_id:attempt.attempt_id,expected_attempt_rev:attempt.attempt_rev,expected_match_rev:attempt.state.rev,request_id:'reveal',action:{op:'reveal_solution'}}},a.cookie);
 const study=await host({op:'study',attempt_id:attempt.attempt_id},a.cookie);
 assert.equal(study.book_lines,1);assert.equal(study.view.lines[0].moves.length,1);
 assert.equal(show(reveal.attempt.state),1);const rev=e.dt_remote_rev(),snapshot=await host({op:'attempt',attempt_id:attempt.attempt_id},a.cookie);
 function studyStep(payload,ply){const bytes=new TextEncoder().encode(JSON.stringify(payload)),ptr=e.dt_remote_input(bytes.length);assert.ok(ptr);new Uint8Array(e.memory.buffer,ptr,bytes.length).set(bytes);return e.dt_study_step(0,ply)}
 const payload={...study,attempt:reveal.attempt};
 assert.equal(studyStep({...payload,view:{...study.view,attempt_rev:study.view.attempt_rev+1}},0),0);
 assert.equal(studyStep(payload,0),1);
 const index=coord=>(9-Number(coord[1]))*9+coord.charCodeAt(0)-97;
 const m=study.view.lines[0].moves[0],from=index(m.slice(0,2)),to=index(m.slice(2)),moving=e.dt_cell(from);
 assert.notEqual(moving,0);assert.equal(studyStep(payload,1),1);assert.equal(e.dt_cell(from),0);assert.equal(e.dt_cell(to),moving);
 assert.equal(e.dt_remote_choose(to),0);assert.equal(e.dt_remote_review(0),0);assert.equal(e.dt_remote_rev(),rev);
 assert.ok(e.dt_render(390,440)>0);assert.deepEqual(await host({op:'attempt',attempt_id:attempt.attempt_id},a.cookie),snapshot);
 e.dt_study_clear();assert.equal(e.dt_cell(from),reveal.attempt.state.board[from]);
 const capabilities=await host({op:'capabilities'},a.cookie);assert.ok(!capabilities.failed);
 const profile=await host({op:'profile'},a.cookie);assert.ok(!profile.failed);
 // Server restart, same browser cookie => isolated real database persists.
 await g.close();g=await createGateway({exe,dataRoot:join(root,'data'),dist:resolve('web-full/dist'),maxWorkers:2});
 const restored=await host({op:'get_state',match_id:'W1'},a.cookie);
 assert.equal(restored.snapshot.ply,1);
 assert.equal(restored.snapshot.status,'paused');
 assert.deepEqual(await host({op:'list'},b.cookie),[]);
 for(const saved of cuMachine){const loaded=await host({op:'view',match_id:saved.id},a.cookie);assert.equal(loaded.snapshot.viewer,saved.side);assert.equal(loaded.snapshot.ply,saved.snapshot.ply);assert.deepEqual(loaded.snapshot.plies,saved.snapshot.plies);assert.deepEqual(loaded.snapshot.board,saved.snapshot.board);assert.equal(loaded.engine.level,saved.level);}
 console.log('PASS: actual native Host transport, two isolated sessions, clock/revision/idempotency, engine, Cờ úp public, catalog, profile and persisted restart');
}finally{if(g)await g.close();await rm(root,{recursive:true,force:true});}

// Capacity and retention exercise in separate disposable roots, never public data.
const expiryRoot=await mkdtemp(join(tmpdir(),'dt-web-expiry-'));
let expiry;
try{
 const path=join(expiryRoot,'db'),opts={exe,dataRoot:path,dist:resolve('web-full/dist'),maxWorkers:1,maxSessions:1,maxStoredSessions:1,sessionTtlMs:300,purgeExpired:true,idleMs:100,maxNewSessionsPerMinute:10};
 expiry=await createGateway(opts);
 const post=async(path,data,cookie)=>{const res=await fetch(expiry.url+path,{method:'POST',headers:{'content-type':'application/json',origin:expiry.url,...(cookie?{cookie}:{})},body:JSON.stringify(data)});return {status:res.status,cookie:res.headers.get('set-cookie')?.split(';')[0],body:await res.json()};};
 const a=await post('/api/session',{});assert.equal(a.status,200);
 assert.equal((await post('/api/session',{})).status,503);
 assert.equal((await post('/api/host',{op:'create',match_id:'keep-while-live',setup:{ruleset:'casual-v1'}},a.cookie)).status,200);
 // Valid activity refreshes the server lease; restart preserves cookie and data.
 assert.equal((await post('/api/host',{op:'list'},a.cookie)).status,200);
 await new Promise(ok=>setTimeout(ok,650));
 assert.equal((await post('/api/host',{op:'list'},a.cookie)).status,401);
 const b=await post('/api/session',{});assert.equal(b.status,200);assert.notEqual(a.cookie,b.cookie);
 const fresh=await post('/api/host',{op:'list'},b.cookie);assert.deepEqual(fresh.body,[]);
 await expiry.close();expiry=null;
 // No automatic purge default: stored session count remains bounded and explicit.
 expiry=await createGateway({...opts,dataRoot:join(expiryRoot,'retain'),purgeExpired:false,maxRequestsPerMinute:2});
 const c=await post('/api/session',{});assert.equal(c.status,200);
 assert.equal((await post('/api/host',{op:'list'},c.cookie)).status,200);
 assert.equal((await post('/api/host',{op:'list'},c.cookie)).status,429);
 await new Promise(ok=>setTimeout(ok,650));assert.equal((await post('/api/host',{op:'list'},c.cookie)).status,401);
 assert.equal((await post('/api/session',{})).status,503); // retained storage cap
 console.log('PASS: expiry denies old cookies, approved purge frees bounded capacity, retain default never automatically deletes, request quota');
}finally{if(expiry)await expiry.close();await rm(expiryRoot,{recursive:true,force:true})}

// Direct registry lifetime test: a live lease represents the in-flight request,
// regardless of how quickly a particular native engine finishes on the runner.
const registryRoot=await mkdtemp(join(tmpdir(),'dt-web-registry-'));
try{
 const registry=new Sessions(registryRoot,{ttlMs:100,maxSessions:1,maxStoredSessions:1,purgeExpired:true,maxRequestsPerMinute:10,maxNewSessionsPerMinute:10},{has:()=>false,closeIdle:async()=>{}});
 const active=await registry.acquire(null,true);
 await new Promise(ok=>setTimeout(ok,150));
 await assert.rejects(registry.acquire(null,true),e=>e.status===503);
 await active.release();await new Promise(ok=>setTimeout(ok,150));
 const next=await registry.acquire(null,true);assert.notEqual(next.id,active.id);await next.release();
 console.log('PASS: an expired-looking but in-flight lease is never recycled');
}finally{await rm(registryRoot,{recursive:true,force:true})}
