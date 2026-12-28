import assert from 'node:assert/strict';
import {mkdtemp,rm,readFile} from 'node:fs/promises';
import {WASI} from 'node:wasi';
import {tmpdir} from 'node:os';
import {join,resolve} from 'node:path';
import {createGateway} from './gateway.mjs';
const exe=resolve(process.argv[2]||'target/debug/cino-host');
const root=await mkdtemp(join(tmpdir(),'dt-web-full-'));
let g;
try{
 g=await createGateway({exe,dataRoot:join(root,'data'),dist:resolve('web-qa/dist'),maxWorkers:2,idleMs:60000});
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
 const wasm=await WebAssembly.instantiate(await readFile("web-qa/dist/engine.wasm"),wasi.getImportObject());wasi.initialize(wasm.instance);const e=wasm.instance.exports;
 const show=snapshot=>{const bytes=new TextEncoder().encode(JSON.stringify(snapshot)),ptr=e.dt_remote_input(bytes.length);assert.ok(ptr);new Uint8Array(e.memory.buffer,ptr,bytes.length).set(bytes);return e.dt_remote_commit()};
 let match=await host({op:'create',match_id:'W1',setup:{red:'attacker',black:'someone-else',ruleset:'casual-v1',allow_undo:true,control:{base_s:300,increment_s:3}}},a.cookie);
 assert.equal(match.setup.red,'web-player');assert.equal(match.setup.black,'web-player');assert.equal(match.snapshot.ply,0);assert.ok(match.clock);
 assert.equal(show(match.snapshot),1);assert.equal(e.dt_remote_rev(),0n);assert.equal(e.dt_remote_choose(70),1);assert.equal(e.dt_remote_choose(67),2);assert.equal(e.dt_ply(),0);assert.equal(e.dt_apply_move(70,67),0);assert.equal(e.dt_engine_move(0),65535);assert.ok(e.dt_render(390,440)>0);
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
 assert.equal((await host({op:'get_state',match_id:'M1'},a.cookie)).snapshot.ply,1);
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
 assert.equal((await post('/api/host',{op:'subscribe',match_id:'W1'},a.cookie)).status,400);
 const puzzles=await host({op:'puzzles'},a.cookie);
 assert.ok(puzzles.length>=1273);console.log('Catalog from real Host:',puzzles.length);
 const capabilities=await host({op:'capabilities'},a.cookie);assert.ok(!capabilities.failed);
 const profile=await host({op:'profile'},a.cookie);assert.ok(!profile.failed);
 // Server restart, same browser cookie => isolated real database persists.
 await g.close();g=await createGateway({exe,dataRoot:join(root,'data'),dist:resolve('web-qa/dist'),maxWorkers:2});
 const restored=await host({op:'get_state',match_id:'W1'},a.cookie);
 assert.equal(restored.snapshot.ply,1);
 assert.equal(restored.snapshot.status,'paused');
 assert.deepEqual(await host({op:'list'},b.cookie),[]);
 console.log('PASS: actual native Host transport, two isolated sessions, clock/revision/idempotency, engine, Cờ úp public, catalog, profile and persisted restart');
}finally{if(g)await g.close();await rm(root,{recursive:true,force:true});}
