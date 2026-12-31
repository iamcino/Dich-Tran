import {BEVY_AVAILABLE} from './bevy-config.mjs';
const LIMIT_RAW=64*1024*1024,LIMIT_GZ=16*1024*1024;
const HEX=/^[a-f0-9]{64}$/;
const HEADER=18,PACK_LEN=HEADER+90+90+32;
const initial=()=>{const a=Array(90).fill(0),back=[5,4,3,2,1,2,3,4,5];for(const [side,r0,r1,r2] of [[-1,0,2,3],[1,9,7,6]]){back.forEach((v,f)=>a[r0*9+f]=side*v);for(const f of [1,7])a[r1*9+f]=side*6;for(const f of [0,2,4,6,8])a[r2*9+f]=side*7;}return a;};
const square=s=>typeof s==='string'&&/^[a-i][0-9]$/.test(s)?(9-Number(s[1]))*9+s.charCodeAt(0)-97:-1;
const coordinate=n=>String.fromCharCode(97+n%9)+(9-Math.floor(n/9));
const publicPiece=x=>Number.isInteger(x)&&x>=-8&&x<=8;
// Only the already validated projection and authorized public journal enter
// this optional renderer. In particular dark captures are always +/-8,
// even when the resolved human viewer is permitted to see a private face.
export function packProjection({e,snapshot:s,covered,w,h,compact,flipped,prefs,focus,motion,epoch=1,active=true}){
 if(!e||!s||!Array.isArray(s.board)||s.board.length!==90||!Array.isArray(s.legal))return null;
 const cells=Array.from({length:90},(_,i)=>e.dt_cell(i));
 if(cells.some((x,i)=>!publicPiece(x)||x!==s.board[i]))return null;
 const trays=[[],[]];
 if(covered){
  if(!Array.isArray(s.plies))return null;
  for(let i=0;i<s.plies.length;i++){const cap=s.plies[i].captured;if(cap){
   const hidden=i%2===0?-8:8;
   const face=cap.was_dark?hidden:cap.piece;
   if(!publicPiece(face)||face===0)return null;
   trays[i%2].push(face);
  }}
 }else{
  if(!Array.isArray(s.history))return null;
  const a=Array.isArray(s.initial_board)?s.initial_board.slice():initial();
  if(a.length!==90||a.some(x=>!publicPiece(x)||Math.abs(x)>7))return null;
  for(const m of s.history){const f=square(m.slice(0,2)),t=square(m.slice(2));if(f<0||t<0||f===t||!a[f])return null;
   if(a[t])trays[a[f]<0?1:0].push(a[t]);a[t]=a[f];a[f]=0;}
  if(a.some((v,i)=>v!==cells[i]))return null;
 }
 if(trays.some((x,i)=>x.length>16||x.length!==e.dt_capture_count(i)||x.some(v=>i===0?v>=0:v<=0)))return null;
 const sel=e.dt_selected(),legal=new Uint8Array(90);
 if(sel>=0&&sel<90){const f=coordinate(sel);for(const m of s.legal){if(typeof m==='string'&&m.slice(0,2)===f){const t=square(m.slice(2));if(t>=0)legal[t]=cells[t]?2:1;}}}
 let from=-1,to=-1;if(s.ply>0){const m=e.dt_history_at(s.ply-1);if(m!==0xffff){from=m>>7;to=m&127;if(from>=90||to>=90){from=-1;to=-1;}}}
 const checked=s.check?cells.indexOf(s.turn==='red'?1:-1):-1;
 const data=new Int32Array(PACK_LEN);
 data.set([epoch,w,h,+compact,+flipped,+!!prefs.day,+prefs.board,+prefs.piece,sel,focus,checked,from,to,motion<0?-1:Math.min(1000,Math.max(0,Math.round(motion))),+!!(covered&&s.plies?.at(-1)?.revealed),trays[0].length,trays[1].length,+active]);
 data.set(cells,HEADER);data.set(legal,HEADER+90);data.set(trays[0],HEADER+180);data.set(trays[1],HEADER+196);
 return data;
}
export function sceneKey(data){return data?Array.from(data.subarray(1)).map((v,i)=>i===12?-1:v).join(','):'';}
async function digest(buffer){return Array.from(new Uint8Array(await crypto.subtle.digest('SHA-256',buffer)),b=>b.toString(16).padStart(2,'0')).join('');}
async function chooseBackend(){
 if(!globalThis.crypto?.subtle||!globalThis.DecompressionStream)return null;
 if(navigator.gpu){try{const a=await navigator.gpu.requestAdapter({powerPreference:'low-power'});if(a&&!a.info?.isFallbackAdapter)return {backend:'webgpu',settledOnly:false};}catch{}}
 try{
  const c=document.createElement('canvas'),gl=c.getContext('webgl2',{alpha:true,powerPreference:'low-power'});
  if(gl){
   // Local-only capability hint; never retained, transported or used as
   // identity. Unknown/weak GL uses raster motion and GPU settled tableaux.
   const ext=gl.getExtension('WEBGL_debug_renderer_info');
   const hardware=ext&&!/swiftshader|llvmpipe|lavapipe|software|softpipe/i.test(String(gl.getParameter(ext.UNMASKED_RENDERER_WEBGL)));
   const settledOnly=!hardware||!(navigator.deviceMemory>=6);
   gl.getExtension('WEBGL_lose_context')?.loseContext();return {backend:'webgl2',settledOnly};
  }
 }catch{}
 return null;
}
function artifact(manifest,backend){
 const m=manifest?.variants?.[backend];
 if(manifest?.schema!=='dt-bevy-render-v1'||!m||!HEX.test(m.rawSha256)||!HEX.test(m.gzipSha256)||!HEX.test(m.jsSha256)||
  m.wasm!==`bevy-${backend}-${m.rawSha256}.wasm.gz`||m.js!==`bevy-${backend}.js`||
  !Number.isSafeInteger(m.rawBytes)||m.rawBytes<=0||m.rawBytes>LIMIT_RAW||
  !Number.isSafeInteger(m.gzipBytes)||m.gzipBytes<=0||m.gzipBytes>LIMIT_GZ)throw Error('Thiếu gói renderer GPU tương thích.');
 return m;
}
// Deadline is acknowledgement of an aligned render epoch after pipeline
// cleanup, not a compositor-presented FPS counter. Settled no-work is valid.
const FIRST_MS=30000, SETTLED_MS=500, MOTION_MS=100, QUIET_MS=150;
export class BevyBoard{
 constructor({wrap,board,status,onChange,onFailure}){
  this.wrap=wrap;this.board=board;this.status=status;this.onChange=onChange;this.onFailure=onFailure;
  this.available=BEVY_AVAILABLE;this.desired=false;this.active=false;this.api=null;this.loading=null;this.dead=false;
  this.count=0;this.pending=null;this.queued=null;this.lastData=null;this.lastKey='';this.lastSignature='';this.timer=null;
  this.canvas=null;this.backend='';this.settledOnly=true;this.readyOnce=false;this.motion=null;
  document.addEventListener('visibilitychange',()=>{if(document.hidden)this.suspend();else if(this.desired&&!this.dead){this.suspend();this.onChange?.();}});
 }
 message(text){if(this.status)this.status.textContent=text;}
 setActive(v){
  v=!!v;if(this.active===v)return;this.active=v;
  if(this.canvas)this.canvas.style.opacity=v?'1':'0';
  this.board.style.opacity=v?'0':'';
  this.wrap.dataset.renderer=v?`bevy-${this.backend}`:'canvas';
  requestAnimationFrame(()=>this.onChange?.());
 }
 stopTimer(){if(this.timer!==null){clearTimeout(this.timer);this.timer=null;}}
 schedule(ms=40){
  if(!this.desired||!this.api||this.dead||document.hidden)return;
  this.stopTimer();this.timer=setTimeout(()=>{this.timer=null;this.watch();},ms);
 }
 disable(reason){this.desired=false;this.suspend();this.message(reason||'Renderer nhẹ đang hoạt động.');}
 fail(reason){
  this.dead=!!this.api;this.desired=false;this.suspend();
  this.message(reason+' Đã dùng renderer nhẹ.');this.onFailure?.(reason);
 }
 suspend(){
  const hadScene=!!this.pending||!!this.queued||this.active||!!this.lastSignature;
  this.stopTimer();this.pending=null;this.queued=null;this.lastKey='';this.lastSignature='';this.motion=null;this.setActive(false);
  if(hadScene&&this.api&&this.lastData){const data=this.lastData.slice();data[0]=++this.count;data[17]=0;this.api.dt_bevy_submit(data);}
 }
 request(enabled){
  this.desired=!!enabled&&this.available;if(!this.desired){this.suspend();this.message('Renderer nhẹ đang hoạt động.');return;}
  if(this.dead){this.fail('GPU đã dừng ở phiên này; tải lại trang để thử lại.');return;}
  this.message('GPU thử nghiệm · đang chọn bộ dựng, bàn cờ nhẹ vẫn dùng bình thường.');
  if(this.api){this.schedule(0);this.onChange?.();return;}
  if(this.loading)return;
  this.loading=this.load().catch(err=>this.fail(err?.message||'Bộ dựng GPU không khởi động.')).finally(()=>{this.loading=null;});
 }
 async load(){
  const capability=await chooseBackend();if(!capability)throw Error('Trình duyệt không có GPU tương thích.');const {backend,settledOnly}=capability;this.settledOnly=settledOnly;
  const res=await fetch('./bevy/manifest.json',{cache:'no-cache',signal:AbortSignal.timeout(10000)});
  if(!res.ok)throw Error('Chưa có gói Bevy trong bản này.');
  const m=artifact(await res.json(),backend);this.backend=backend;
  if(!this.desired)return;
  this.message(`Đang tải GPU ${backend==='webgpu'?'WebGPU':'WebGL2'} (${(m.gzipBytes/1e6).toFixed(1)} MB). Bàn cờ hiện tại vẫn chơi được.`);
  const wr=await fetch('./bevy/'+m.wasm,{cache:'force-cache',signal:AbortSignal.timeout(90000)});
  if(!wr.ok)throw Error('Không tải được bộ dựng GPU.');
  const compression=await wr.arrayBuffer();
  if(compression.byteLength!==m.gzipBytes||await digest(compression)!==m.gzipSha256)throw Error('Gói GPU không khớp mã kiểm.');
  const raw=await new Response(new Blob([compression]).stream().pipeThrough(new DecompressionStream('gzip'))).arrayBuffer();
  if(raw.byteLength!==m.rawBytes||await digest(raw)!==m.rawSha256)throw Error('Dung lượng hoặc mã kiểm WASM không đúng.');
  if(!this.desired)return;
  this.canvas=document.createElement('canvas');this.canvas.id='dtBevyCanvas';this.canvas.setAttribute('aria-hidden','true');
  Object.assign(this.canvas.style,{position:'absolute',inset:'0',width:'100%',height:'100%',pointerEvents:'none',opacity:'0',display:'block'});
  // Insert directly after the input canvas, beneath existing result/notice overlays.
  this.board.after(this.canvas);this.wrap.dataset.renderer='canvas';
  const api=await import('./bevy/'+m.js);await api.default({module_or_path:raw});
  addEventListener('error',ev=>{if(this.desired&&ev.error instanceof WebAssembly.RuntimeError&&String(ev.error.stack).includes('/bevy/'))this.fail('GPU gặp lỗi dựng hình.');});
  if(typeof api.dt_bevy_ack_ms!=='function')throw Error('Bộ dựng GPU không đúng giao ước dựng theo yêu cầu.');this.api=api;
  if(!this.desired){this.suspend();return;}
  this.schedule(0);
  this.message('GPU đã tải, đang kiểm tra khung hình và tọa độ bàn cờ.');
  this.onChange?.();
 }
 observe(now=performance.now()){
  if(this.api?.dt_bevy_failed()){this.fail('GPU gặp lỗi thiết bị.');return false;}
  const p=this.pending;if(!p)return true;
  const ack=this.api.dt_bevy_presented();
  if(ack>=p.epoch){
   // Rust timestamps the actual new-epoch render cleanup, not the polling
   // callback. Bound to this document timeline; fail closed on invalid ack.
   const ms=this.api.dt_bevy_ack_ms();
   if(ack!==p.epoch||!Number.isFinite(ms)||ms<p.sent-2||ms>now+2){this.fail('GPU xác nhận khung hình không đúng yêu cầu.');return false;}
   const lag=Math.max(0,ms-p.sent);
   if(lag>p.limit){this.fail(p.moving?'GPU quá chậm khi quân đang chuyển động.':'GPU quá chậm khi dựng thế mới.');return false;}
   this.pending=null;this.readyOnce=true;
   if(p.moving&&this.motion){this.motion.acks++;this.motion.lastAck=ms;}
   const current=p.signature===this.lastSignature&&!this.queued;
   const recentMotion=p.moving&&p.key===this.lastKey&&now-ms<=66;
   if(current||recentMotion){
    this.setActive(true);
    this.message(this.settledOnly?'Bevy 2.5D · WebGL2 thích ứng, chuyển động dùng bản nhẹ.':`Bevy 2.5D · ${this.backend==='webgpu'?'WebGPU':'WebGL2'} thử nghiệm.`);
   }
   return true;
  }
  if(now-p.sent>p.limit){this.fail(p.moving?'GPU quá chậm khi quân đang chuyển động.':'GPU không xác nhận được khung hình đúng tọa độ.');return false;}
  return true;
 }
 dispatch(now=performance.now()){
  if(this.pending||!this.queued||now<this.queued.when)return;
  const q=this.queued;this.queued=null;const data=q.data;data[0]=++this.count;this.lastData=data.slice();
  this.pending={epoch:data[0],signature:q.signature,key:q.key,moving:q.moving,sent:now,limit:this.readyOnce?(q.moving?MOTION_MS:SETTLED_MS):FIRST_MS};
  if(!this.api.dt_bevy_submit(data)){this.fail('GPU từ chối dữ liệu hình chiếu.');}
 }
 sync(data){
  if(!this.desired||!this.api||this.dead||!data||document.hidden){if(this.active||this.pending||this.queued||this.lastSignature)this.suspend();return false;}
  const now=performance.now();if(!this.observe(now))return false;
  const moving=data[13]>=0;
  if(this.settledOnly&&moving){if(this.active||this.pending||this.queued||this.lastSignature)this.suspend();return false;}
  const key=sceneKey(data), signature=Array.from(data.subarray(1)).join(',');
  if(signature===this.lastSignature){this.dispatch(now);return this.active;}
  // Any changed authorized board/selection/settings must show immediately
  // from the correct lightweight projection. Only a matching ack may swap.
  if(key!==this.lastKey||!moving){this.setActive(false);}
  if(moving&&!this.motion)this.motion={start:now,requested:0,acks:0,lastAck:0};
  if(moving)this.motion.requested++;
  if(!moving&&this.motion){
   const m=this.motion;this.motion=null;
   // Distinct acknowledged motion epochs, never idle cleanup pulses.
   // Short motions still require actual 30/s cadence when >100ms.
   const elapsed=now-m.start;
   if(elapsed>100&&m.acks<Math.max(2,Math.floor(elapsed*30/1000)-1)){
    this.fail('GPU không đủ nhịp khi quân đang chuyển động.');return false;
   }
  }
  this.lastKey=key;this.lastSignature=signature;
  const when=now+(this.readyOnce&&this.settledOnly&&!moving?QUIET_MS:0);
  this.queued={data:data.slice(),signature,key,moving,when};
  this.dispatch(now);this.schedule(this.pending?25:Math.max(0,when-now));return this.active;
 }
 watch(){
  if(!this.api||this.dead||!this.desired||document.hidden)return;
  const now=performance.now();if(!this.observe(now))return;
  this.dispatch(now);if(this.dead)return;
  // Idle heartbeat checks device failure only; no scene submit or redraw.
  this.schedule(this.pending?25:this.queued?Math.max(0,this.queued.when-now):1000);
 }
}
