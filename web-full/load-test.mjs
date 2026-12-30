// Small reproducible load/capacity exercise with real cino-host processes.
// It measures the local gateway only; production VPS sizing needs its own run.
import assert from 'node:assert/strict';
import {mkdtemp,rm} from 'node:fs/promises';
import {availableParallelism,tmpdir} from 'node:os';
import {resolve,join} from 'node:path';
import {performance} from 'node:perf_hooks';
import {createGateway} from './gateway.mjs';
const root=await mkdtemp(join(tmpdir(),'dt-web-load-'));
const exe=resolve(process.argv[2]||'target/debug/cino-host');
let g;
try{
 g=await createGateway({exe,dataRoot:join(root,'db'),dist:resolve('web-full/dist'),maxWorkers:4,maxSessions:8,idleMs:2000,timeoutMs:120000});
 const post=async(path,data,cookie)=>{
  const begin=performance.now();
  const res=await fetch(g.url+path,{method:'POST',headers:{'Content-Type':'application/json',origin:g.url,...(cookie?{cookie}:{})},body:JSON.stringify(data)});
  return {status:res.status,value:await res.json(),cookie:res.headers.get('set-cookie')?.split(';')[0],ms:performance.now()-begin};
 };
 const session=await Promise.all(Array.from({length:8},()=>post('/api/session',{})));
 assert.ok(session.every(x=>x.status===200));assert.equal(new Set(session.map(x=>x.cookie)).size,8);
 assert.equal((await post('/api/session',{})).status,503);
 const create={op:'create',match_id:'load-same-id',setup:{ruleset:'casual-v1'},engine:{side:'red',level:'easy'}};
 const wave=await Promise.all(session.map(x=>post('/api/host',create,x.cookie)));
 const admitted=session.filter((_,i)=>wave[i].status===200),queued=session.filter((_,i)=>wave[i].status===503);
 assert.equal(admitted.length,4);assert.equal(queued.length,4);
 assert.ok(wave.filter(x=>x.status===200).every(x=>x.value.snapshot?.ply===0));
 const moves=await Promise.all(admitted.map(x=>post('/api/host',{op:'engine_move',match_id:create.match_id},x.cookie)));
 assert.ok(moves.every(x=>x.status===200&&x.value.receipt&&!x.value.receipt.error));
 const latencies=[];
 await Promise.all(admitted.map(async x=>{for(let i=0;i<12;i++){const v=await post('/api/host',{op:'get_state',match_id:create.match_id},x.cookie);assert.equal(v.status,200);assert.equal(v.value.snapshot.ply,1);latencies.push(v.ms)}}));
 latencies.sort((a,b)=>a-b);
 const q=p=>+latencies[Math.min(latencies.length-1,Math.ceil(p*latencies.length)-1)].toFixed(1);
 console.log(JSON.stringify({guests:session.length,concurrentHosts:admitted.length,capacityRefusals:queued.length,engineMs:moves.map(x=>+x.ms.toFixed(1)),pollCount:latencies.length,p50ms:q(.5),p95ms:q(.95),maxMs:q(1)},null,2));
 await new Promise(ok=>setTimeout(ok,4500)); // two sweeper periods + close flush
 const second=await Promise.all(queued.map(x=>post('/api/host',create,x.cookie)));
 assert.ok(second.every(x=>x.status===200&&x.value.snapshot?.ply===0));
 // Distinct guest databases keep different states under the same match id.
 await new Promise(ok=>setTimeout(ok,4500));
 const resumed=await Promise.all(admitted.map(x=>post('/api/host',{op:'get_state',match_id:create.match_id},x.cookie)));
 assert.ok(resumed.every(x=>x.status===200&&x.value.snapshot.ply===1&&x.value.snapshot.status==='paused'));
 console.log('PASS: bounded eight guests/four real Hosts, fair rejection, idle re-admission and persistent isolated state');

 // Bốn ván Kỳ Tiên cùng nghĩ, mỗi ván nhiều nhân, thì mức khác vẫn phải trả lời.
 await g.close();
 g=await createGateway({exe,dataRoot:join(root,'cores'),dist:resolve('web-full/dist'),maxWorkers:5,timeoutMs:120000});
 const guests=await Promise.all(Array.from({length:5},()=>post('/api/session',{})));
 const think=async(x,level)=>{
  const made=await post('/api/host',{op:'create',match_id:'cores',setup:{ruleset:'casual-v1'},engine:{side:'black',level}},x.cookie);
  assert.equal(made.status,200);
  const moved=await post('/api/host',{v:1,op:'move',match_id:'cores',expected_rev:made.value.snapshot.rev,request_id:crypto.randomUUID(),move:'a1a2'},x.cookie);
  assert.ok(moved.status===200&&!moved.value.error&&!moved.value.failed);
  const answer=await post('/api/host',{op:'engine_move',match_id:'cores'},x.cookie);
  assert.ok(answer.status===200&&answer.value.receipt&&!answer.value.receipt.error);
  return Math.round(answer.ms);
 };
 const masters=guests.slice(0,4).map(x=>think(x,'master'));
 await new Promise(ok=>setTimeout(ok,1000));
 const mediumMs=await think(guests[4],'medium'),masterMs=await Promise.all(masters);
 console.log(JSON.stringify({cores:availableParallelism(),masterMs,mediumMs}));
 assert.ok(mediumMs<5000);assert.ok(masterMs.every(ms=>ms<12000));
 console.log('PASS: four Kỳ Tiên games at once keep to their time and leave other levels responsive');
}finally{if(g)await g.close();await rm(root,{recursive:true,force:true})}
