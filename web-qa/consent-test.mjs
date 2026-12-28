// Real HTTP server + temporary SQLite + a legal terminal repetition fixture.
// The exact presentation helper imported by app.js must not mint a receipt
// for a duplicate game, HTML response, error, or unknown status.
import assert from 'node:assert/strict';
import {createServer} from 'node:net';
import {spawn} from 'node:child_process';
import {mkdtemp,rm} from 'node:fs/promises';
import {tmpdir} from 'node:os';
import {resolve,join} from 'node:path';
import {once} from 'node:events';
import {contributionResult} from './static/consent.mjs';

const tmp=await mkdtemp(join(tmpdir(),'dt-consent-'));
const probe=createServer();probe.listen(0,'127.0.0.1');await once(probe,'listening');
const port=probe.address().port;await new Promise(ok=>probe.close(ok));
const origin='https://qa.invalid',head='0123456789abcdef0123456789abcdef01234567',wasm='a'.repeat(64);
const exe=resolve(process.argv[2]||'deploy/web-public/target/release/dt-web-public');
const child=spawn(exe,['serve'],{env:{...process.env,DT_PUBLIC_BIND:'127.0.0.1:'+port,DT_PUBLIC_DB:join(tmp,'qa.sqlite'),DT_PUBLIC_ORIGIN:origin,DT_PUBLIC_BUILDS:head+','+wasm+',2'},stdio:['ignore','ignore','pipe']});
let logs='';child.stderr.setEncoding('utf8');child.stderr.on('data',part=>logs+=part);
const exited=once(child,'exit');
try{
 const deadline=Date.now()+10000;
 while(!logs.includes('event=listening')){assert.ok(Date.now()<deadline,logs);await new Promise(ok=>setTimeout(ok,25))}
 const moves=['b0c2','b9c7','c2b0','c7b9','b0c2','b9c7','c2b0','c7b9'];
 const payload={schema:'dt-public-game-v1',consent_version:'2026-12-v1',client_build:{head,wasm_sha256:wasm},ruleset:'casual-v1',rules_edition:2,pace:'standard',start:'standard',mode:'local',human_side:null,machine_level:null,undo_count:0,moves,result:{winner:'draw'}};
 const k1='1'.repeat(32),k2='2'.repeat(32);
 const send=async key=>{const res=await fetch('http://127.0.0.1:'+port+'/api/v1/submissions',{method:'POST',headers:{origin,'Content-Type':'application/json','Idempotency-Key':key},body:JSON.stringify(payload)});return {code:res.status,...await contributionResult(res,key)}};
 const a=await send(k1);assert.equal(a.code,201);assert.equal(a.receipt,k1);assert.ok(a.message.includes(k1));
 const retry=await send(k1);assert.equal(retry.code,200);assert.equal(retry.receipt,k1);
 const dup=await send(k2);assert.equal(dup.code,200);assert.equal(dup.done,true);assert.equal(dup.receipt,null);assert.ok(!dup.message.includes(k2));assert.ok(!dup.message.includes('biên nhận'));
 for(const response of [new Response('<html>',{status:200}),new Response('{"status":"unexpected"}',{status:200}),new Response('{"status":"accepted"}',{status:409})]){
   const result=await contributionResult(response,k2);assert.equal(result.done,false);assert.equal(result.receipt,null);
 }
 console.log('PASS: actual replay-validated contribution, same-key retry receipt, duplicate fresh key never shown, malformed response fails closed');
}finally{child.kill();await exited;await rm(tmp,{recursive:true,force:true})}
