// Common Host transport used by the full browser client.
// All commands go to native Host. Receipts/errors remain protocol values.
export class HostTransportError extends Error {
 constructor(status,code){super(code||'gateway '+status);this.name='HostTransportError';this.status=status;this.code=code;}
 get retryable(){return this.status===0||this.status===401||this.status===429||this.status>=500||this.status===409&&this.code==='host_busy';}
}
export class NativeHostClient {
 constructor(fetcher=globalThis.fetch.bind(globalThis)){this.fetcher=fetcher;this.connected=false;}
 async post(path,payload){
  let res,value;
  try{res=await this.fetcher(path,{method:'POST',headers:{'Content-Type':'application/json'},credentials:'same-origin',body:JSON.stringify(payload),signal:AbortSignal.timeout(path==='/api/session'?15000:135000)});}
  catch{throw new HostTransportError(0,'connection_unavailable');}
  try{value=await res.json();}catch{throw new HostTransportError(res.ok?502:res.status,'invalid_gateway_reply');}
  if(!res.ok||value?.gateway_error)throw new HostTransportError(res.ok?502:res.status,value.gateway_error);
  if(value?.failed)throw new Error(value.failed);
  return value;
 }
 async connect(){const result=await this.post('/api/session',{});if(result.host!=='native')throw new Error('Host chưa sẵn sàng');this.connected=true;return result;}
 async request(value){if(!this.connected)throw new Error('Chưa có phiên Host');return this.post('/api/host',value);}
 state(id,covered=false){return this.request({op:covered?'view':'get_state',match_id:id});}
 command(snapshot,op,extra={}){return this.request({v:1,op,match_id:snapshot.match_id,expected_rev:snapshot.rev,request_id:crypto.randomUUID(),...extra});}
 attemptCommand(attempt,action){return this.request({op:'command_attempt',command:{v:1,attempt_id:attempt.attempt_id,expected_attempt_rev:attempt.attempt_rev,expected_match_rev:attempt.state.rev,request_id:crypto.randomUUID(),action}});}
}
// The gateway authenticates the viewer. This is a second check before
// data enters the renderer, not a client-side authorization boundary.
export function projectSnapshot(engine,snapshot,viewer='public'){
 const data=new TextEncoder().encode(JSON.stringify(snapshot));const ptr=engine.dt_remote_input(data.length);
 if(!ptr)throw new Error('Snapshot quá lớn');
 new Uint8Array(engine.memory.buffer,ptr,data.length).set(data);
 const viewCode={public:0,red:1,black:2}[viewer];
 if(viewCode===undefined||engine.dt_remote_commit_viewer(viewCode)!==1)throw new Error('Snapshot không đúng giao ước hoặc góc nhìn');
}
export function coordinate(n){return String.fromCharCode(97+n%9)+(9-Math.floor(n/9));}
