// Dedicated local-device engine client. It returns analysis, never Host receipts or authoritative scores.
export function executionFor({mode,serverOptIn=false}={}) {
  if (mode === 'offline_machine' || mode === 'practice_puzzle') return serverOptIn?'server':'local';
  if (mode === 'offline_two_players') return 'local_rules_only';
  if (['online','agent','covered','ranked','official_puzzle','profile_auto','sync_match'].includes(mode)) return 'host';
  throw Error('unknown game mode');
}
export class StaleResult extends Error { constructor(){super('local analysis belongs to an older position');this.name='StaleResult';} }
export class LocalEngineClient {
  constructor({url=new URL('./local-worker.mjs',import.meta.url),isCurrent=()=>false,onStarted=()=>{},expectedModel='net-34a1d368dc21845b',watchdogMs=20000,forceScalar=false}={}) {
    this.url=new URL(url,import.meta.url);if(forceScalar)this.url.searchParams.set('scalar','1');this.isCurrent=isCurrent;this.onStarted=onStarted;this.expectedModel=expectedModel;this.watchdogMs=watchdogMs;this.worker=null;this.generation=0;this.pending=null;
  }
  ask(request,positionToken) {
    if(this.pending)return Promise.reject(Error('local engine busy'));
    // One request per Worker. Caller must provide a route-specific immutable revision token.
    const id=++this.generation;
    const wanted=structuredClone(request), token=structuredClone(positionToken);
    if(!token||typeof token.matchId!=='string'||!Number.isSafeInteger(token.rev)||(wanted.op==='search'&&!wanted.expected_fen)||['search','verify'].includes(wanted.op)===false) return Promise.reject(Error('invalid local position token/request'));
    this.worker ||=new Worker(this.url,{type:'module'});
    return new Promise((resolve,reject)=>{
      const finish=(error,result)=>{if(this.pending?.id!==id)return;clearTimeout(this.pending.timer);this.pending=null;error?reject(error):resolve(result);};
      const fail=(error)=>{this.worker?.terminate();this.worker=null;finish(error);};
      const timer=setTimeout(()=>fail(Error('local engine timeout; server can be selected explicitly')),this.watchdogMs);
      this.pending={id,timer,reject};
      this.worker.onerror=()=>fail(Error('local engine unavailable; server can be selected explicitly'));
      this.worker.onmessage=({data:m})=>{
        if(m?.id!==id||id!==this.generation||this.pending?.id!==id)return;
        if(!this.isCurrent(token)){fail(new StaleResult());return;}
        if(m.event==='started'){this.onStarted(id);return;}
        if(m.event==='failed'){fail(Error(m.error));return;}
        if(m.event!=='result')return;
        const a=m.value;
        if(!a||a.verified_by_host!==false||a.source!=='local_device_unverified'){fail(Error('invalid local response authority'));return;}
        if(a.error){finish(Error(a.error));return;}
        if(a.model!==this.expectedModel||a.state?.ply!==wanted.expected_ply||(wanted.expected_fen!=null&&a.state?.fen!==wanted.expected_fen)||!Array.isArray(a.state.legal)||(a.best_move&&!a.state.legal.includes(a.best_move))){fail(Error('wrong local model, position or best move'));return;}
        finish(null,{...a,memory_bytes:m.memory_bytes});
      };
      this.worker.postMessage({id,request:wanted});
    });
  }
  cancel(reason='local analysis cancelled') {
    this.generation++;const pending=this.pending;this.pending=null;
    this.worker?.terminate();this.worker=null;
    if(pending){clearTimeout(pending.timer);pending.reject(Error(reason));}
  }
}
