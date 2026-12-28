// Common Host transport used by the full browser client.
// All commands go to native Host. Receipts/errors remain protocol values.
export class NativeHostClient {
 constructor(fetcher=globalThis.fetch.bind(globalThis)){this.fetcher=fetcher;this.connected=false;}
 async post(path,payload){
  const res=await this.fetcher(path,{method:'POST',headers:{'Content-Type':'application/json'},credentials:'same-origin',body:JSON.stringify(payload)});
  const value=await res.json();
  if(!res.ok||value?.gateway_error)throw new Error(value.gateway_error||'gateway '+res.status);
  if(value?.failed)throw new Error(value.failed);
  return value;
 }
 async connect(){const result=await this.post('/api/session',{});if(result.host!=='native')throw new Error('Host chưa sẵn sàng');this.connected=true;return result;}
 async request(value){if(!this.connected)throw new Error('Chưa có phiên Host');return this.post('/api/host',value);}
 state(id,covered=false){return this.request({op:covered?'view':'get_state',match_id:id,...(covered?{viewer:'public'}:{})});}
 command(snapshot,op,extra={}){return this.request({v:1,op,match_id:snapshot.match_id,expected_rev:snapshot.rev,request_id:crypto.randomUUID(),...extra});}
 attemptCommand(attempt,action){return this.request({op:'command_attempt',command:{v:1,attempt_id:attempt.attempt_id,expected_attempt_rev:attempt.attempt_rev,expected_match_rev:attempt.state.rev,request_id:crypto.randomUUID(),action}});}
}
export function projectSnapshot(engine,snapshot){
 const data=new TextEncoder().encode(JSON.stringify(snapshot));const ptr=engine.dt_remote_input(data.length);
 if(!ptr)throw new Error('Snapshot quá lớn');
 new Uint8Array(engine.memory.buffer,ptr,data.length).set(data);
 if(engine.dt_remote_commit()!==1)throw new Error('Snapshot không đúng giao ước');
}
export function coordinate(n){return String.fromCharCode(97+n%9)+(9-Math.floor(n/9));}
