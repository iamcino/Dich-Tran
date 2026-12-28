// Minimal agent-compatible client for the public TEST gateway. It never
// sends a game to training unless the operator explicitly supplies consent.
// Node >=24. Run one isolated guest/session per agent test.
import {randomUUID,randomBytes} from 'node:crypto';
import {setTimeout as sleep} from 'node:timers/promises';
import {contributionPayload} from './contribution.mjs';
import {declaredActors,withConsentV2,contributionResult} from '../web-qa/static/consent.mjs';
const args=process.argv.slice(2);
const target=args.find(x=>!x.startsWith('--'));
if(!target){console.error('node web-full/agent-play.mjs https://your-test-host [--both] [--contribute --consent] [--consent-both]');process.exit(2);}
const origin=new URL(target).origin;
if(!origin.startsWith('https://')&&!/^http:\/\/127\.0\.0\.1:\d+$/.test(origin))throw Error('Use HTTPS or private loopback test');
const both=args.includes('--both'),send=args.includes('--contribute');
if(send&&(!args.includes('--consent')||both&&!args.includes('--consent-both')))throw Error('Contribution requires explicit operator consent (both seats for --both)');
let cookie='',session;
async function post(path,data,{donation=false,key}={}){
 await sleep(350); // bounded default request pace; obey public capacity errors
 const res=await fetch(origin+path,{method:'POST',headers:{'Content-Type':'application/json',Origin:origin,...(!donation&&cookie?{Cookie:cookie}:{}),...(key?{'Idempotency-Key':key}:{})},credentials:'omit',body:JSON.stringify(data),signal:AbortSignal.timeout(120000)});
 if(donation)return res;
 if(res.headers.has('set-cookie'))cookie=res.headers.get('set-cookie').split(';')[0];
 const value=await res.json();
 if(!res.ok||value?.gateway_error||value?.failed)throw Error(JSON.stringify(value));
 return value;
}
session=await post('/api/session',{});
if(session.host!=='native')throw Error('Need Full Web Host API');
const id='agent-'+randomUUID(),engine=both?undefined:{side:'black',level:'easy'};
let state=await post('/api/host',{op:'create',match_id:id,setup:{ruleset:'casual-v1',allow_undo:false},...(engine?{engine}:{})});
// Replace this sample baseline policy with your agent's actual legal-move
// selection. Server remains authoritative; never invent legal moves.
function chooseMove(legal){return legal[Math.floor(Math.random()*legal.length)];}
while(state.snapshot.status==='active'&&state.snapshot.ply<512){
 const s=state.snapshot;
 if(engine?.side===s.turn){
  const result=await post('/api/host',{op:'engine_move',match_id:id});
  if(result.receipt?.error)throw Error(result.receipt.error);
 }else{
  const move=chooseMove(s.legal);if(!move)throw Error('No legal move in active snapshot');
  const receipt=await post('/api/host',{v:1,op:'move',match_id:id,expected_rev:s.rev,request_id:randomUUID(),move});
  if(receipt.error)throw Error(receipt.error);
 }
 state=await post('/api/host',{op:'get_state',match_id:id});
 console.log('ply',state.snapshot.ply,'status',state.snapshot.status);
}
console.log('Result:',state.snapshot.status,state.snapshot.winner??'none');
if(send){
 if(!session.public_intake)throw Error('Test operator has not enabled contribution');
 const events=await post('/api/host',{op:'history',match_id:id});
 const build=await(await fetch(origin+'/build.json')).json();
 const actors=declaredActors(both?'local':'machine',both?null:'red','agent','agent');
 const payload=withConsentV2(contributionPayload(state,events,build,{covered:false,puzzle:false}),actors);
 console.log('Explicitly consented payload:',JSON.stringify(payload));
 const receiptKey=randomBytes(16).toString('hex');
 const result=await contributionResult(await post('/api/v1/submissions',payload,{donation:true,key:receiptKey}),receiptKey);
 console.log(result.message);
 if(!result.done)process.exitCode=1;
}
