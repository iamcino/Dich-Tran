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
 if(navigator.gpu){try{const a=await navigator.gpu.requestAdapter({powerPreference:'low-power'});if(a&&!a.info?.isFallbackAdapter)return 'webgpu';}catch{}}
 try{const c=document.createElement('canvas'),gl=c.getContext('webgl2',{alpha:true,powerPreference:'low-power'});if(gl){gl.getExtension('WEBGL_lose_context')?.loseContext();return 'webgl2';}}catch{}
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
export class BevyBoard{
 constructor({wrap,board,status,onChange,onFailure}){
  this.wrap=wrap;this.board=board;this.status=status;this.onChange=onChange;this.onFailure=onFailure;
  this.available=BEVY_AVAILABLE;this.desired=false;this.active=false;this.api=null;this.loading=null;this.dead=false;
  this.count=0;this.pending=null;this.lastData=null;this.lastKey='';this.minEpoch=0;this.timer=null;
  this.canvas=null;this.backend='';this.sceneStarted=0;this.lastPulse=0;this.pulseAt=0;this.activeSince=0;this.rateAt=0;this.ratePulse=0;this.slowWindows=0;
 }
 message(text){if(this.status)this.status.textContent=text;}
 setActive(v){
  v=!!v;if(this.active===v)return;this.active=v;
  if(this.canvas)this.canvas.style.opacity=v?'1':'0';
  this.board.style.opacity=v?'0':'';
  this.wrap.dataset.renderer=v?`bevy-${this.backend}`:'canvas';
  if(v){this.activeSince=performance.now();this.rateAt=this.activeSince;this.ratePulse=this.api.dt_bevy_pulse();this.slowWindows=0;}
  requestAnimationFrame(()=>this.onChange?.());
 }
 disable(reason){this.desired=false;this.suspend();if(this.timer){clearInterval(this.timer);this.timer=null;}this.message(reason||'Renderer nhẹ đang hoạt động.');}
 fail(reason){
  this.dead=!!this.api;this.desired=false;this.suspend();if(this.timer){clearInterval(this.timer);this.timer=null;}
  this.message(reason+' Đã dùng renderer nhẹ.');this.onFailure?.(reason);
 }
 suspend(){
  const hadScene=!!this.pending||this.active;this.pending=null;this.lastKey='';this.lastSignature='';this.setActive(false);
  if(hadScene&&this.api&&this.lastData){const data=this.lastData.slice();data[0]=++this.count;data[17]=0;this.api.dt_bevy_submit(data);}
 }
 request(enabled){
  this.desired=!!enabled&&this.available;if(!this.desired){this.suspend();this.message('Renderer nhẹ đang hoạt động.');return;}
  if(this.dead){this.fail('GPU đã dừng ở phiên này; tải lại trang để thử lại.');return;}
  this.message('GPU thử nghiệm · đang chọn bộ dựng, bàn cờ nhẹ vẫn dùng bình thường.');
  if(this.api){if(!this.timer)this.timer=setInterval(()=>this.watch(),200);this.onChange?.();return;}
  if(this.loading)return;
  this.loading=this.load().catch(err=>this.fail(err?.message||'Bộ dựng GPU không khởi động.')).finally(()=>{this.loading=null;});
 }
 async load(){
  const backend=await chooseBackend();if(!backend)throw Error('Trình duyệt không có GPU tương thích.');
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
  this.api=api;this.lastPulse=api.dt_bevy_pulse();this.pulseAt=performance.now();
  if(!this.desired){this.suspend();return;}
  this.timer=setInterval(()=>this.watch(),200);
  this.message('GPU đã tải, đang kiểm tra khung hình và tọa độ bàn cờ.');
  this.onChange?.();
 }
 sync(data){
  if(!this.desired||!this.api||this.dead||!data){if(this.active||this.pending)this.suspend();return false;}
  const key=sceneKey(data);const signature=Array.from(data.subarray(1)).join(',');
  if(signature===this.lastSignature&&this.pending)return this.active;
  if(key!==this.lastKey){this.lastKey=key;this.minEpoch=this.count+1;this.sceneStarted=performance.now();this.setActive(false);}
  data[0]=++this.count;this.lastData=data.slice();this.lastSignature=signature;this.pending=data[0];
  if(!this.api.dt_bevy_submit(data)){this.fail('GPU từ chối dữ liệu hình chiếu.');return false;}
  return this.active;
 }
 watch(){
  if(!this.api||this.dead)return;
  const now=performance.now(),pulse=this.api.dt_bevy_pulse();
  if(this.api.dt_bevy_failed()){this.fail('GPU gặp lỗi thiết bị.');return;}
  if(pulse!==this.lastPulse){this.lastPulse=pulse;this.pulseAt=now;}
  if(!this.desired||!this.pending||document.hidden)return;
  if(this.api.dt_bevy_presented()>=this.minEpoch){
   if(!this.active){this.setActive(true);this.message(`Bevy 2.5D · ${this.backend==='webgpu'?'WebGPU':'WebGL2'} thử nghiệm.`);}
  }else if(now-this.sceneStarted>30000){this.fail('GPU không xác nhận được khung hình đúng tọa độ.');return;}
  if(this.active&&now-this.pulseAt>6000){this.fail('GPU không phản hồi.');return;}
  // A software/weak adapter can render correctly yet be unplayably slow.
  // Do not keep it on by default or hold gameplay behind shader compilation.
  if(this.active&&now-this.activeSince>5000&&now-this.rateAt>=5000){
   const fps=(pulse-this.ratePulse)*1000/(now-this.rateAt);this.ratePulse=pulse;this.rateAt=now;
   this.slowWindows=fps<30?this.slowWindows+1:0;
   if(this.slowWindows>=2){this.fail('GPU quá chậm cho chế độ thử nghiệm.');}
  }
 }
}
