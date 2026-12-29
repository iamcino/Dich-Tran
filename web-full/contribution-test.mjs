// Real Host terminal fixture + real telemetry validator, isolated local DBs.
// No network contributions to any public domain.
import assert from 'node:assert/strict';
import {mkdtemp,rm,readFile} from 'node:fs/promises';
import {tmpdir} from 'node:os';
import {join,resolve} from 'node:path';
import {createServer} from 'node:net';
import {spawn} from 'node:child_process';
import {once} from 'node:events';
import {createGateway} from './gateway.mjs';
import {eligibleContribution,contributionPayload} from './contribution.mjs';
import {declaredActors,withConsentV2,contributionResult} from '../web-qa/static/consent.mjs';
const root=await mkdtemp(join(tmpdir(),'dt-full-intake-'));
let g,child;
try{
 g=await createGateway({exe:resolve(process.argv[2]||'target/debug/cino-host'),dataRoot:join(root,'guest'),dist:resolve('web-full/dist'),publicIntake:true});
 let cookie;
 const post=async(path,body)=>{const r=await fetch(g.url+path,{method:'POST',headers:{Origin:g.url,'Content-Type':'application/json',...(cookie?{Cookie:cookie}:{})},body:JSON.stringify(body)});if(r.headers.has('set-cookie'))cookie=r.headers.get('set-cookie').split(';')[0];assert.equal(r.status,200);const v=await r.json();assert.ok(!v.failed&&!v.gateway_error);return v};
 assert.equal((await post('/api/session',{})).public_intake,true);
 const id='real-test';let state=await post('/api/host',{op:'create',match_id:id,setup:{ruleset:'casual-v1',allow_undo:true}});
 let seq=0;
 const command=async(op,extra={})=>{const r=await post('/api/host',{v:1,op,match_id:id,expected_rev:state.snapshot.rev,request_id:'t'+(++seq),...extra});assert.ok(!r.error,JSON.stringify(r));state=await post('/api/host',{op:'get_state',match_id:id})};
 await command('move',{move:'b0c2'});await command('undo');
 const moves=['b0c2','b9c7','c2b0','c7b9','b0c2','b9c7','c2b0','c7b9'];
 assert.equal(eligibleContribution(state),false);
 for(const move of moves)await command('move',{move});
 assert.equal(state.snapshot.status,'finished');assert.equal(state.snapshot.winner,'draw');assert.ok(eligibleContribution(state));
 assert.equal(eligibleContribution(state,{covered:true}),false);assert.equal(eligibleContribution(state,{puzzle:true}),false);
 assert.equal(eligibleContribution({...state,snapshot:{...state.snapshot,reason:'resign'}}),false);
 assert.equal(eligibleContribution({...state,setup:{...state.setup,initial_board:state.snapshot.board}}),false);
 // This client must not offer a donation the current validator cannot accept.
 for(const level of ['easy','medium','hard','auto','master','unknown']){
  const modeled={...state,engine:{side:'red',level}};
  const allowed=['easy','medium','hard'].includes(level);
  assert.equal(eligibleContribution(modeled),allowed,level);
 }
 const events=await post('/api/host',{op:'history',match_id:id}),build=JSON.parse(await readFile('web-full/dist/build.json','utf8'));
 const projection=contributionPayload(state,events,build);assert.deepEqual(projection.moves,moves);assert.equal(projection.undo_count,1);
 assert.throws(()=>contributionPayload(state,events.slice(1),build));
 const actors=declaredActors('local',null,'agent','assisted');assert.deepEqual(actors,{red:'agent',black:'assisted'});
 assert.equal(declaredActors('local',null,'native_engine','human'),null);
 const payload=withConsentV2(projection,actors);assert.ok(!JSON.stringify(payload).includes(id));assert.equal(payload.consent,true);
 for(const key of ['profile','clock','board','match_id','cookie','by','at_ms'])assert.ok(!Object.hasOwn(payload,key));
 const probe=createServer();probe.listen(0,'127.0.0.1');await once(probe,'listening');const port=probe.address().port;await new Promise(ok=>probe.close(ok));
 child=spawn(resolve(process.argv[3]||'deploy/web-public/target/debug/dt-web-public'),['serve'],{env:{...process.env,DT_PUBLIC_BIND:'127.0.0.1:'+port,DT_PUBLIC_DB:join(root,'intake.sqlite'),DT_PUBLIC_ORIGIN:g.url,DT_PUBLIC_BUILDS:build.head+','+build.wasm_sha256+','+state.rules.rule_edition},stdio:['ignore','ignore','pipe']});
 let logs='';child.stderr.setEncoding('utf8');child.stderr.on('data',x=>logs+=x);const deadline=Date.now()+10000;
 while(!logs.includes('event=listening')){assert.ok(Date.now()<deadline,logs);await new Promise(ok=>setTimeout(ok,25))}
 const send=async(key)=>{const r=await fetch('http://127.0.0.1:'+port+'/api/v1/submissions',{method:'POST',headers:{Origin:g.url,'Content-Type':'application/json','Idempotency-Key':key},body:JSON.stringify(payload)});return {status:r.status,...await contributionResult(r,key)}};
 const key='1'.repeat(32),other='2'.repeat(32);const a=await send(key);assert.equal(a.status,201);assert.equal(a.receipt,key);
 const retry=await send(key);assert.equal(retry.status,200);assert.equal(retry.receipt,key);
 const dup=await send(other);assert.equal(dup.status,200);assert.equal(dup.receipt,null);
 console.log('PASS: real Host natural terminal + undo, projection excludes private fields, declared agent provenance, actual v2 validator, retry and duplicate receipt');
}finally{if(child){const exit=once(child,'exit');child.kill();await exit;}if(g)await g.close();await rm(root,{recursive:true,force:true})}
