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
// Capability probe is isolated from the playable main thread. Cache only
// the coarse result in this page; no persisted adapter name or telemetry.
export {rendererClass} from './bevy-capability.mjs';
let capabilityPromise=null;
async function chooseBackend(){
 if(!globalThis.crypto?.subtle||!globalThis.DecompressionStream)return {reason:'Trình duyệt thiếu tính năng dựng GPU an toàn.'};
 if(!capabilityPromise)capabilityPromise=new Promise(resolve=>{
  let worker,timer,done=false;
  const finish=result=>{if(done)return;done=true;clearTimeout(timer);worker?.terminate();resolve(result);};
  const unknown={reason:'Chưa xác nhận được GPU phần cứng thích hợp để bật Bevy.'};
  try{
   worker=new Worker(new URL('./bevy-capability-worker.mjs',import.meta.url),{type:'module'});
   worker.onmessage=e=>{const r=e.data;if(r?.backend==='webgpu'||r?.backend==='webgl2')finish({backend:r.backend,settledOnly:!(navigator.deviceMemory>=6)});else finish(r?.software===true?{reason:'GPU đang chạy bằng phần mềm, không bật Bevy để tránh giật.'}:unknown);};
   worker.onerror=()=>finish(unknown);
   // This only bounds an optional capability inquiry, not render deadlines.
   timer=setTimeout(()=>finish(unknown),5000);
  }catch{finish(unknown);}
 });
 return capabilityPromise;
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
const FIRST_MS=30000, RESIZE_PREP_MS=2000, RESIZE_MS=2000, SETTLED_MS=500, MOTION_MS=100, QUIET_MS=150;
// Quality preparation is independent of the authoritative frame deadline.
// Rust bounds its cache work; this extra guard also stops bridge polling if
// a renderer never leaves pending. The approved raster remains playable.
const QUALITY_WAIT_MS=8000;
// Winit observes the device-pixel content box, not a CSS transform. On
// real DPR displays this normally matches devicePixelRatio; Chromium
// emulation can report a CSS-pixel box even with a high devicePixelRatio.
// Measure the actual box used by Winit, then size an out-of-flow surface.
function boxPixels(entry){
 const b=entry?.devicePixelContentBoxSize?.[0];return b&&b.inlineSize>0&&b.blockSize>0?[b.inlineSize,b.blockSize]:null;
}
export function measuredPixelScale(entry,dpr=1){
 const p=boxPixels(entry),r=entry?.contentRect;
 if(!p||!r||r.width<=0||r.height<=0)return dpr;
 if(Math.abs(p[0]-r.width*dpr)<=1.5&&Math.abs(p[1]-r.height*dpr)<=1.5)return dpr;
 if(Math.abs(p[0]-r.width)<=1.5&&Math.abs(p[1]-r.height)<=1.5)return 1;
 return Math.max(.25,Math.min(8,p[0]/r.width));
}
export function surfacePlan(w,h,rect,scale){
 const width=w/scale,height=h/scale;
 return {w,h,width,height,sx:rect.width/width,sy:rect.height/height};
}
// Snap the common displayed board origin, not the render target or layout.
// Fractional device-pixel placement mixes the already-antialiased opaque
// Han strokes with pale porcelain again in the browser compositor.
export function displayPixelPlan(rect,dpr=1){
 if(!Number.isFinite(dpr)||dpr<=0||!Number.isFinite(rect?.x)||!Number.isFinite(rect?.y)||!(rect.width>0&&rect.height>0))return null;
 const dx=Math.round(rect.x*dpr)/dpr-rect.x,dy=Math.round(rect.y*dpr)/dpr-rect.y;
 return {dx,dy};
}
export function rendererApiCompatible(api){
 try{
  const v=api?.dt_bevy_material_layer_version?.();
  return typeof api?.dt_bevy_ack_ms==='function'&&(v===1||v===2&&typeof api.dt_bevy_cache_state==='function');
 }catch{return false;}
}
export class BevyBoard{
 constructor({wrap,board,status,onChange,onFailure,paintMaterialSurface}){
  this.wrap=wrap;this.board=board;this.paintMaterialSurface=paintMaterialSurface;this.background=null;this.materialKey='';this.status=status;this.onChange=onChange;this.onFailure=onFailure;
  this.available=BEVY_AVAILABLE;this.desired=false;this.active=false;this.api=null;this.loading=null;this.dead=false;
  this.count=0;this.pending=null;this.qualityWait=null;this.queued=null;this.lastData=null;this.lastKey='';this.lastSignature='';this.timer=null;
  this.canvas=null;this.layer=null;this.lastDpr=globalThis.devicePixelRatio||1;this.pixelScale=null;this.layout=null;this.surfaceNeedsAck=false;this.surfacePrep=null;this.wrapObserver=null;this.surfaceObserver=null;this.backend='';this.settledOnly=true;this.readyOnce=false;this.motion=null;this.displaySnap=null;
  document.addEventListener('visibilitychange',()=>{if(document.hidden)this.suspend();else if(this.desired&&!this.dead){this.suspend();this.onChange?.();}});
 }
 // Keep layout/backing calculations in the original un-translated box.
 // The transparent GPU canvas, original material canvas, and input canvas
 // share the same small display offset; pointer hit testing uses real rect.
 layoutRect(){
  const r=this.wrap.getBoundingClientRect(),p=this.displaySnap;
  if(!p)return r;
  const stable=(actual,base)=>Math.abs(actual-base)<.002?base:actual;
  return {x:stable(r.x-p.dx,p.base.x),y:stable(r.y-p.dy,p.base.y),width:stable(r.width,p.base.width),height:stable(r.height,p.base.height)};
 }
 alignDisplay(){
  if(!this.active||!this.wrap.style||!this.wrap.getBoundingClientRect)return;
  const base=this.layoutRect(),p=displayPixelPlan(base,globalThis.devicePixelRatio||1);
  if(!p)return;
  const old=this.displaySnap;
  if(old&&Math.abs(old.dx-p.dx)<.001&&Math.abs(old.dy-p.dy)<.001)return;
  if(!old&&Math.abs(p.dx)<.001&&Math.abs(p.dy)<.001)return;
  const saved=old?.saved??this.wrap.style.transform;
  this.displaySnap={...p,base,saved};
  this.wrap.style.transform=`translate(${p.dx}px,${p.dy}px)`;
 }
 resetDisplayAlignment(){
  if(!this.displaySnap)return;
  this.wrap.style.transform=this.displaySnap.saved;
  this.displaySnap=null;
 }
 message(text){if(this.status)this.status.textContent=text;}
 setActive(v){
  v=!!v;if(this.active===v)return;this.active=v;
  if(v)this.alignDisplay();else this.resetDisplayAlignment();
  if(this.canvas)this.canvas.style.opacity=v?'1':'0';
  if(this.background)this.background.style.opacity=v?'1':'0';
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
  this.wrapObserver?.disconnect();this.surfaceObserver?.disconnect();
  this.message(reason+' Đã dùng renderer nhẹ.');this.onFailure?.(reason);
 }
 suspend(resizeData=null){
  const hadScene=!!resizeData||!!this.pending||!!this.qualityWait||!!this.queued||this.active||!!this.lastSignature;
  this.stopTimer();this.pending=null;this.qualityWait=null;this.queued=null;this.surfacePrep=null;this.lastKey='';this.lastSignature='';this.motion=null;this.setActive(false);
  if(hadScene&&this.api&&(resizeData||this.lastData)){const data=(resizeData||this.lastData).slice();data[0]=++this.count;data[17]=0;if(resizeData)this.lastData=data.slice();this.api.dt_bevy_submit(data);}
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
  const capability=await chooseBackend();if(!capability.backend)throw Error(capability.reason);const {backend,settledOnly}=capability;this.settledOnly=settledOnly;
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
  // The surface content size is independent of its on-screen CSS size.
  // A transform on the out-of-flow layer cannot change input/hit geometry.
  this.layer=document.createElement('div');this.layer.setAttribute('aria-hidden','true');
  Object.assign(this.layer.style,{position:'absolute',left:'0',top:'0',width:'100%',height:'100%',transformOrigin:'0 0',pointerEvents:'none'});
  Object.assign(this.canvas.style,{position:'absolute',inset:'0',width:'100%',height:'100%',pointerEvents:'none',opacity:'0',display:'block'});
  this.background=document.createElement('canvas');this.background.id='dtBevyMaterial';this.background.setAttribute('aria-hidden','true');
  Object.assign(this.background.style,{position:'absolute',inset:'0',width:'100%',height:'100%',pointerEvents:'none',opacity:'0',display:'block'});
  this.layer.append(this.canvas);this.board.after(this.background,this.layer);this.wrap.dataset.renderer='canvas';
  const observe=(observer,node)=>{try{observer.observe(node,{box:'device-pixel-content-box'});}catch{observer.observe(node);}};
  this.wrapObserver=new ResizeObserver(entries=>{
   const scale=measuredPixelScale(entries[0],devicePixelRatio||1);
   if(Math.abs(scale-(this.pixelScale??0))>.001){this.pixelScale=scale;if(this.desired&&this.api&&!this.dead)this.onChange?.();}
  });
  this.surfaceObserver=new ResizeObserver(entries=>this.correctSurface(entries[0]));
  observe(this.wrapObserver,this.wrap);observe(this.surfaceObserver,this.canvas);
  const api=await import('./bevy/'+m.js);await api.default({module_or_path:raw});
  addEventListener('error',ev=>{if(this.desired&&ev.error instanceof WebAssembly.RuntimeError&&String(ev.error.stack).includes('/bevy/'))this.fail('GPU gặp lỗi dựng hình.');});
  if(!rendererApiCompatible(api))throw Error('Bộ dựng GPU không đúng giao ước lớp vật liệu.');this.api=api;
  if(!this.desired){this.suspend();return;}
  this.schedule(0);
  this.message('GPU đã tải, đang kiểm tra khung hình và tọa độ bàn cờ.');
  this.onChange?.();
 }
 applySurface(data){
  if(!this.layer)return;
  const rect=this.layoutRect(),scale=this.pixelScale??(devicePixelRatio||1);
  if(rect.width<=0||rect.height<=0)return;
  const key=[data[1],data[2],rect.width,rect.height,scale].join(':');
  if(this.layout?.key===key)return;
  // A previous epoch at another resolution can never swap in.
  // Send the new authoritative geometry in the first inactive epoch.
  // Winit may not deliver its resize callback until after this wake.
  if(this.active||this.pending||this.qualityWait||this.queued||this.lastSignature||(this.readyOnce&&this.layout))this.suspend(data);
  this.layout={...surfacePlan(data[1],data[2],rect,scale),key,rect,scale,corrections:0};
  this.surfaceNeedsAck=true;this.setSurfaceStyle();
 }
 setSurfaceStyle(){
  const p=this.layout;if(!p||!this.layer)return;
  Object.assign(this.layer.style,{width:p.width+'px',height:p.height+'px',transform:`scale(${p.rect.width/p.width},${p.rect.height/p.height})`});
 }
 correctSurface(entry){
  const p=this.layout;if(!p||!this.desired||this.dead)return;
  // Ignore the observer delivery for the earlier CSS content size.
  if(Math.abs(entry.contentRect.width-p.width)>1.1||Math.abs(entry.contentRect.height-p.height)>1.1)return;
  const actual=boxPixels(entry)??[Math.round(entry.contentRect.width*p.scale),Math.round(entry.contentRect.height*p.scale)];
  const dx=p.w-actual[0],dy=p.h-actual[1];if(dx===0&&dy===0)return;
  if(p.corrections>=4)return; // bounded; the render acknowledgement deadline fails closed
  p.corrections++;
  requestAnimationFrame(()=>{
   if(this.layout!==p||!this.desired||this.dead)return;
   if(this.active||this.qualityWait){this.suspend();this.surfaceNeedsAck=true;}
   const observed=measuredPixelScale(entry,globalThis.devicePixelRatio||1);
   if(Math.abs(observed-p.scale)>.005){
    this.pixelScale=observed;p.scale=observed;p.width=p.w/observed;p.height=p.h/observed;
   }else{
    p.width=Math.max(1,p.width+dx/p.scale);p.height=Math.max(1,p.height+dy/p.scale);
   }
   this.setSurfaceStyle();
   this.onChange?.();
  });
 }
 gpuBackingMatches(w,h){return this.canvas?.width===w&&this.canvas?.height===h;}
 backingMatches(w,h){return this.gpuBackingMatches(w,h)&&(!this.background||(this.background.width===w&&this.background.height===h));}
 prepareBacking(data,now){
  // Initial activation already has a 30-second startup gate. Later resizes
  // must separate Winit surface configuration from active render cleanup.
  if(!this.readyOnce||!this.surfaceNeedsAck||this.gpuBackingMatches(data[1],data[2])){this.surfacePrep=null;return true;}
  const key=this.layout?.key||[data[1],data[2]].join(':');
  let p=this.surfacePrep;
  if(!p||p.key!==key){p={key,start:now,wakes:0,lastWake:0};this.surfacePrep=p;}
  if(now-p.start>RESIZE_PREP_MS){this.fail('GPU không cấp được surface đúng độ phân giải.');return false;}
  // Inactive epochs wake Winit to apply the new dimensions, but do not
  // render or count as presented frames. The independent Winit resize
  // callback can arrive after several wakes; continue at most every 250ms
  // within the original preparation deadline, never while settled.
  if(!p.wakes||now-p.lastWake>=250){
   const probe=data.slice();probe[0]=++this.count;probe[17]=0;this.lastData=probe.slice();p.wakes++;p.lastWake=now;
   if(!this.api.dt_bevy_submit(probe)){this.fail('GPU từ chối cấp lại surface.');return false;}
  }
  return false;
 }
 prepareMaterial(data){
  if(!this.background)return true; // scheduler fixture, real load always creates the layer
  const key=[data[1],data[2],data[3],data[6]].join(':');
  if(key===this.materialKey)return true;
  this.setActive(false);
  try{if(!this.paintMaterialSurface?.(this.background,data[1],data[2],data[3],data[6]))throw Error('material export');}
  catch{this.fail('Không tạo được lớp vật liệu gốc.');return false;}
  this.materialKey=key;return true;
 }
 showGpu(){
  this.setActive(true);
  this.message(this.settledOnly?'Bevy 2.5D · WebGL2 thích ứng, chuyển động dùng bản nhẹ.':`Bevy 2.5D · ${this.backend==='webgpu'?'WebGPU':'WebGL2'} thử nghiệm.`);
 }
 cacheState(epoch){
  try{const state=this.api.dt_bevy_cache_state(epoch);return Number.isInteger(state)&&state>=0&&state<=3?state:3;}
  catch{return 3;}
 }
 qualityFallback(){
  this.qualityWait=null;this.setActive(false);
  this.message('Vật liệu GPU chưa sẵn sàng. Đang dùng bản nhẹ.');
 }
 presentQuality(p,now){
  // Only a settled, unselected porcelain projection uses this optional
  // contract. Old renderer artifacts continue the original ack path.
  if(!p.qualityEligible||typeof this.api.dt_bevy_cache_state!=='function'){this.showGpu();return;}
  const state=this.cacheState(p.epoch);
  if(state===0||state===2){this.showGpu();return;}
  if(state===3){this.qualityFallback();return;}
  // Ordinary scene ack already passed all original deadlines and checks.
  // Wait for exact matching cleanup without a new scene submit, and never
  // expose the intermediate GPU surface while its quality cache is pending.
  this.qualityWait={epoch:p.epoch,signature:p.signature,w:p.w,h:p.h,materialKey:p.materialKey,layoutKey:this.layout?.key,dpr:this.lastDpr,start:now};
  this.setActive(false);
  this.message('Bevy 2.5D · Đang dựng vật liệu, bản nhẹ vẫn dùng được.');
 }
 observeQuality(now){
  const q=this.qualityWait;if(!q)return true;
  if(!this.desired||this.dead||document.hidden||q.epoch!==this.count||q.signature!==this.lastSignature||this.queued||this.pending||q.layoutKey!==this.layout?.key||q.dpr!==(globalThis.devicePixelRatio||1)){
   this.qualityWait=null;return true;
  }
  // Surface and authorization cannot change between ack and presentation.
  if(!this.backingMatches(q.w,q.h)||q.materialKey!==this.materialKey){this.fail('GPU không khớp độ phân giải bàn cờ.');return false;}
  if(this.api.dt_bevy_presented()!==q.epoch||now-q.start>=QUALITY_WAIT_MS){this.qualityFallback();return true;}
  const state=this.cacheState(q.epoch);
  if(state===1)return true;
  this.qualityWait=null;
  // Once pending, only explicit matching-ready may present. A return to
  // not-required, unknown state or aborted cache stays on the approved raster.
  if(state===2)this.showGpu();else this.qualityFallback();
  return true;
 }
 observe(now=performance.now(),incomingSignature=this.lastSignature){
  if(this.api?.dt_bevy_failed()){this.fail('GPU gặp lỗi thiết bị.');return false;}
  const p=this.pending;if(!p)return this.observeQuality(now);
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
   const current=p.signature===this.lastSignature&&!this.queued&&(!p.qualityEligible||typeof this.api.dt_bevy_cache_state!=='function'||p.signature===incomingSignature);
   const recentMotion=p.moving&&p.key===this.lastKey&&now-ms<=66;
   if(current||recentMotion){
    if(!this.backingMatches(p.w,p.h)||p.materialKey!==this.materialKey){this.fail('GPU không khớp độ phân giải bàn cờ.');return false;}
    this.surfaceNeedsAck=false;this.surfacePrep=null;this.presentQuality(p,now);
   }
   return true;
  }
  if(now-p.sent>p.limit){this.fail(p.moving?'GPU quá chậm khi quân đang chuyển động.':'GPU không xác nhận được khung hình đúng tọa độ.');return false;}
  return true;
 }
 dispatch(now=performance.now()){
  if(this.pending||!this.queued||now<this.queued.when)return;
  const q=this.queued;const data=q.data;
  if(!this.prepareBacking(data,now))return;
  this.queued=null;this.qualityWait=null;
  // Bake only the latest due material geometry, not superseded resize
  // snapshots. The synchronous source painter is not GPU cleanup time.
  if(!this.prepareMaterial(data))return;
  if(document.hidden){this.suspend();return;}
  const sent=performance.now();data[0]=++this.count;this.lastData=data.slice();
  const sizing=this.surfaceNeedsAck;
  this.pending={epoch:data[0],signature:q.signature,key:q.key,moving:q.moving,qualityEligible:data[17]===1&&data[7]===0&&!q.moving&&data[8]<0,w:data[1],h:data[2],materialKey:this.materialKey,sent,limit:this.readyOnce?(q.moving?MOTION_MS:sizing?RESIZE_MS:SETTLED_MS):FIRST_MS};
  if(!this.api.dt_bevy_submit(data)){this.fail('GPU từ chối dữ liệu hình chiếu.');}
 }
 sync(data){
  if(!this.desired||!this.api||this.dead||!data||document.hidden){if(this.active||this.pending||this.qualityWait||this.queued||this.lastSignature)this.suspend();return false;}
  const dpr=globalThis.devicePixelRatio||1,qualityDprChanged=!!this.qualityWait&&dpr!==this.lastDpr;
  this.lastDpr=dpr;
  this.applySurface(data);
  // ResizeObserver may call sync before the idle DPR heartbeat, while a
  // capped surface retains exactly the same dimensions. Park the old epoch
  // once if applySurface has not already done so, then authorize anew.
  if(qualityDprChanged&&this.qualityWait)this.suspend(data);
  if(this.active)this.alignDisplay();
  if(this.active&&!this.backingMatches(data[1],data[2])){this.fail('GPU thay đổi độ phân giải ngoài giao ước.');return false;}
  const signature=Array.from(data.subarray(1)).join(',');
  // Invalidate quality before observing: an incoming newer projection may
  // supersede the old scene in the very same synchronous callback.
  if(this.qualityWait&&signature!==this.qualityWait.signature)this.qualityWait=null;
  const now=performance.now();if(!this.observe(now,signature))return false;
  const moving=data[13]>=0;
  // A weak GPU must not compete with the target tap after selecting a
  // piece. Keep the entire select/drag/move/search interaction on raster;
  // only the settled unselected position gets a new GPU epoch.
  if((this.settledOnly&&(moving||data[8]>=0))||(this.surfaceNeedsAck&&moving)){
   if(this.active||this.pending||this.qualityWait||this.queued||this.lastSignature)this.suspend();return false;
  }
  const key=sceneKey(data);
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
  const quiet=data[1]*data[2]>350000?300:QUIET_MS;
  const when=now+(this.readyOnce&&this.settledOnly&&!moving?quiet:0);
  this.queued={data:data.slice(),signature,key,moving,when};
  this.dispatch(now);this.schedule(this.pending||this.qualityWait||this.surfacePrep?25:Math.max(0,when-now));return this.active;
 }
 watch(){
  if(!this.api||this.dead||!this.desired||document.hidden)return;
  const dpr=globalThis.devicePixelRatio||1;
  if(dpr!==this.lastDpr){
   // Some browser/emulation DPR-only changes dispatch neither a resize
   // nor a resolution media event. Reuse the existing idle heartbeat,
   // never a new render loop, to invalidate the old pixel budget.
   this.lastDpr=dpr;if(this.qualityWait)this.suspend();else this.setActive(false);
   if(this.wrapObserver){this.wrapObserver.unobserve(this.wrap);try{this.wrapObserver.observe(this.wrap,{box:'device-pixel-content-box'});}catch{this.wrapObserver.observe(this.wrap);}}
   this.onChange?.();this.schedule(25);return;
  }
  if(this.active)this.alignDisplay();
  if(this.active&&this.layout&&!this.backingMatches(this.layout.w,this.layout.h)){this.fail('GPU thay đổi độ phân giải ngoài giao ước.');return;}
  const now=performance.now();if(!this.observe(now))return;
  this.dispatch(now);if(this.dead)return;
  // Idle heartbeat checks device failure only; no scene submit or redraw.
  this.schedule(this.pending||this.qualityWait||this.surfacePrep?25:this.queued?Math.max(0,this.queued.when-now):1000);
 }
}
