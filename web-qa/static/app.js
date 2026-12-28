import {openEngine} from "./wasi.js";
const $=id=>document.getElementById(id), canvas=$("board"), wrap=$("boardWrap"), ctx=canvas.getContext("2d",{alpha:false});
let e, worker, generation=0, pending=false, flipped=false, focusSq=85, ptr=null;
let game={mode:"machine",side:"red",level:1,rule:0}, config={...game};
let undoCount=0, consentDecided=false, consentPayload=null;
let prefs={side:"red",level:1,rule:0,board:0,piece:0};
try{prefs={...prefs,...JSON.parse(localStorage.getItem("dt-web-qa-preferences")||"{}")};}catch{}
function savePrefs(){try{localStorage.setItem("dt-web-qa-preferences",JSON.stringify(prefs));}catch{}}
const coord=n=>String.fromCharCode(97+n%9)+(9-Math.floor(n/9));
function configFromUI(){return {mode:$("mode").value,side:$("side").value,level:+$("level").value,rule:+$("rule").value};}
function updateSetup(){
  config=configFromUI();const machine=config.mode==="machine";$("side").disabled=!machine;$("level").disabled=!machine;
}
function applyPrefs(){ $("side").value=prefs.side;$("level").value=String(prefs.level);$("rule").value=String(prefs.rule);$("boardMaterial").value=String(prefs.board);$("pieceMaterial").value=String(prefs.piece);updateSetup(); }
function machineTurn(){return game.mode==="machine" && e.dt_status()<2 && e.dt_turn()!==(game.side==="black"?1:0);}
// The machine-only Red opening is not a human move to undo.
function canUndo(){return !!e&&!pending&&game.rule===0&&e.dt_ply()>(game.mode==="machine"&&game.side==="black"?1:0);}
function stopWorker(){ generation++; if(worker)worker.terminate();worker=null;pending=false;}
function render(){
  if(!e)return;
  const rect=wrap.getBoundingClientRect(), dpr=Math.min(devicePixelRatio||1,1.7), w=Math.max(160,Math.min(1440,Math.round(rect.width*dpr))),h=Math.max(160,Math.min(1440,Math.round(rect.height*dpr)));
  if(canvas.width!==w||canvas.height!==h){canvas.width=w;canvas.height=h;}
  const p=e.dt_render(w,h);if(!p)return;
  const bytes=new Uint8ClampedArray(e.memory.buffer,p,w*h*4);
  ctx.putImageData(new ImageData(new Uint8ClampedArray(bytes),w,h),0,0);
  const turn=e.dt_turn(),status=e.dt_status(),ply=e.dt_ply(),captR=e.dt_capture_count(0),captB=e.dt_capture_count(1);
  $("redCaptured").textContent="Đỏ bắt · "+captR;$("blackCaptured").textContent="Xanh bắt · "+captB;
  $("redPlayer").classList.toggle("active",turn===0&&status<2);$("blackPlayer").classList.toggle("active",turn===1&&status<2);
  $("redName").textContent=game.mode==="local"?"Người chơi":game.side==="red"?"Bạn":"Máy";
  $("blackName").textContent=game.mode==="local"?"Người chơi":game.side==="black"?"Bạn":"Máy";
  $("status").textContent=status>=2?["","","Đỏ thắng","Xanh thắng","Hòa cờ"][status]:pending?"Máy đang nghĩ…":(turn===0?"Đỏ":"Xanh")+" đến lượt"+(status===1?" · Bị chiếu":"");
  $("hint").textContent=status>=2?"Bắt đầu ván mới để chơi tiếp.":pending?"Máy đang tìm nước hợp lệ.":e.dt_selected()>=0?"Chạm ô đích hoặc chọn quân khác.":"Chạm quân rồi chạm ô muốn tới.";
  $("undo").disabled=!canUndo();
  maybeConsent(status);
  const list=$("history");list.replaceChildren();
  if(ply===0){const li=document.createElement("li");li.textContent="Chưa có nước đi";list.append(li);}else{
    for(let n=Math.max(0,ply-16);n<ply;n++){const m=e.dt_history_at(n);const li=document.createElement("li");li.value=n+1;li.textContent=coord(m>>>7)+" → "+coord(m&127);list.append(li);}
  }
}
// Consent đóng góp kỳ phổ: chỉ sau ván kết thúc hợp lệ, công tắc tắt mặc
// định riêng từng ván, từ chối không nhắc lại trong ván, không gửi nền.
async function buildPayload(){
  const build=await (await fetch("./build.json")).json();
  const status=e.dt_status(), ply=e.dt_ply();
  return {
    schema:"dt-public-game-v1",
    consent_version:"2026-12-v1",
    client_build:{head:build.head,wasm_sha256:build.wasm_sha256},
    ruleset:["casual-v1","wxf-2018","cxa-2020"][game.rule],
    rules_edition:e.dt_terms_edition(),
    pace:"standard",
    start:"standard",
    mode:game.mode,
    human_side:game.mode==="machine"?game.side:null,
    machine_level:game.mode==="machine"?["easy","medium","hard"][game.level]:null,
    undo_count:undoCount,
    moves:Array.from({length:ply},(_,n)=>{const m=e.dt_history_at(n);return coord(m>>>7)+coord(m&127);}),
    result:{winner:["","","red","black","draw"][status]}
  };
}
function consentReady(){
  if(!$("consentToggle").checked)return false;
  return game.mode!=="local"||($("consentRed").checked&&$("consentBlack").checked);
}
function refreshConsent(){$("consentSend").disabled=!consentReady()||!consentPayload;}
async function maybeConsent(status){
  if(status<2||consentDecided||!$("consent").hidden)return;
  consentPayload=await buildPayload();
  if(consentDecided||e.dt_status()<2)return;
  $("consentPreview").textContent=JSON.stringify(consentPayload,null,2);
  $("consentBoth").hidden=game.mode!=="local";
  $("consent").hidden=false;
  refreshConsent();
}
function resetConsent(){
  undoCount=0;consentDecided=false;consentPayload=null;
  $("consent").hidden=true;$("consentToggle").checked=false;
  $("consentRed").checked=false;$("consentBlack").checked=false;
  $("consentStatus").textContent="";$("consentSend").disabled=false;
}
for(const id of ["consentToggle","consentRed","consentBlack"])$(id).addEventListener("change",refreshConsent);
$("consentDecline").addEventListener("click",()=>{
  consentDecided=true;$("consent").hidden=true;
});
$("consentSend").addEventListener("click",async()=>{
  if(!consentReady()||!consentPayload)return;
  $("consentSend").disabled=true;
  const key=[...crypto.getRandomValues(new Uint8Array(16))].map(b=>b.toString(16).padStart(2,"0")).join("");
  try{
    const res=await fetch("/api/v1/submissions",{method:"POST",headers:{"Content-Type":"application/json","Idempotency-Key":key},body:JSON.stringify(consentPayload)});
    if(res.ok){
      consentDecided=true;
      $("consentStatus").textContent="Đã gửi kỳ phổ. Mã biên nhận của bạn (chỉ hiện một lần, giữ để xóa khi muốn): "+key;
    }else{
      $("consentStatus").textContent="Chưa gửi được kỳ phổ. Bạn vẫn chơi bình thường.";
      refreshConsent();
    }
  }catch{
    $("consentStatus").textContent="Chưa gửi được kỳ phổ. Bạn vẫn chơi bình thường.";
    refreshConsent();
  }
});
function requestMachine(){
  if(!machineTurn()||pending)return;
  pending=true;const id=++generation,ply=e.dt_ply(),moves=Array.from({length:ply},(_,n)=>e.dt_history_at(n));
  worker ||= new Worker(new URL("./worker.js",import.meta.url),{type:"module"});
  worker.onmessage=({data:m})=>{
    if(m.id!==generation||m.id!==id)return;
    pending=false;
    if(m.error||m.ply!==e.dt_ply()||!machineTurn()||m.move===65535||!e.dt_apply_move(m.move>>>7,m.move&127)){
      render();$("status").textContent="Máy chưa đi được";$("hint").textContent=m.error?"Lỗi engine trong trình duyệt. Thử bắt đầu ván mới.":"Không có nước máy được xác nhận.";return;
    }
    render();
  };
  worker.onerror=()=>{if(id!==generation)return;pending=false;render();$("status").textContent="Máy chưa đi được";};
  worker.postMessage({id,moves,rule:game.rule,level:game.level});
  render();
}
function start(next){stopWorker();game={...next};resetConsent();flipped=game.mode==="machine"&&game.side==="black";focusSq=flipped?4:85;
  e.dt_reset(game.rule);e.dt_flip(+flipped);e.dt_focus(-1);
  if(game.mode==="machine"){prefs={...prefs,side:game.side,level:game.level,rule:game.rule};savePrefs();}
  render();requestMachine();
}
function choose(sq){if(sq<0||pending||machineTurn()||e.dt_status()>=2)return;const result=e.dt_choose(sq);render();if(result===2)requestMachine();}
function hit(event){const r=canvas.getBoundingClientRect();return e.dt_hit((event.clientX-r.left)*canvas.width/r.width,(event.clientY-r.top)*canvas.height/r.height);}
function sayFocus(){const n=["","Tướng","Sĩ","Tượng","Mã","Xe","Pháo","Tốt"],v=e.dt_cell(focusSq);$("focusLabel").textContent=coord(focusSq)+(v?": "+(v>0?"Đỏ ":"Xanh ")+n[Math.abs(v)]:" trống");}
canvas.addEventListener("pointerdown",event=>{if(!e||pending||machineTurn())return;ptr={x:event.clientX,y:event.clientY,sq:hit(event),id:event.pointerId};canvas.setPointerCapture(event.pointerId);});
canvas.addEventListener("pointercancel",()=>{ptr=null;});
canvas.addEventListener("pointerup",event=>{if(!ptr||ptr.id!==event.pointerId)return;const from=ptr;ptr=null;const to=hit(event);if(Math.hypot(event.clientX-from.x,event.clientY-from.y)>10&&from.sq>=0&&to>=0&&from.sq!==to){
  if(e.dt_selected()!==from.sq)choose(from.sq);if(e.dt_selected()===from.sq)choose(to);
}else if(to>=0)choose(to);});
canvas.addEventListener("keydown",event=>{if(!e)return;const deltas={ArrowLeft:[-1,0],ArrowRight:[1,0],ArrowUp:[0,-1],ArrowDown:[0,1]};
  if(deltas[event.key]){event.preventDefault();const [dx,dy]=deltas[event.key],mul=flipped?-1:1;const col=Math.max(0,Math.min(8,focusSq%9+dx*mul)),row=Math.max(0,Math.min(9,Math.floor(focusSq/9)+dy*mul));focusSq=row*9+col;e.dt_focus(focusSq);sayFocus();render();}
  else if(event.key==="Enter"||event.key===" "){event.preventDefault();choose(focusSq);}
});
canvas.addEventListener("blur",()=>{if(e){e.dt_focus(-1);render();}});
for(const id of ["mode","side","level","rule"])$(id).addEventListener("change",updateSetup);
$("new").addEventListener("click",()=>start(configFromUI()));
$("quick").addEventListener("click",()=>{$("mode").value="machine";applyPrefs();start({mode:"machine",side:prefs.side,rule:prefs.rule,level:prefs.level});});
$("flip").addEventListener("click",()=>{flipped=!flipped;e.dt_flip(+flipped);render();});
$("undo").addEventListener("click",()=>{if(!canUndo())return;stopWorker();if(e.dt_undo())undoCount++;if(game.mode==="machine"&&machineTurn()&&e.dt_ply()>0&&e.dt_undo())undoCount++;render();});
for(const id of ["boardMaterial","pieceMaterial"])$(id).addEventListener("change",()=>{prefs.board=+$("boardMaterial").value;prefs.piece=+$("pieceMaterial").value;savePrefs();e.dt_materials(prefs.board,prefs.piece);render();});
new ResizeObserver(()=>render()).observe(wrap);
for(const id of ["new","quick","undo","flip","boardMaterial","pieceMaterial"])$(id).disabled=true;
try{
  e=await openEngine();applyPrefs();e.dt_materials(prefs.board,prefs.piece);$("loading").hidden=true;
  for(const id of ["new","quick","flip","boardMaterial","pieceMaterial"])$(id).disabled=false;
  start(configFromUI());
}catch(error){$("loading").textContent="Không mở được bản web";$("status").textContent="Lỗi tải WebAssembly";$("hint").textContent=String(error.message||error);}
