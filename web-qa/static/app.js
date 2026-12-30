import {openEngine} from "./wasi.js";
import {SoundDesk} from "./audio.js";
import {createResultSeal,resultInfo} from "./result.mjs";
import {contributionResult,declaredActors,withConsentV2} from "./consent.mjs";
const $=id=>document.getElementById(id), canvas=$("board"), wrap=$("boardWrap"), ctx=canvas.getContext("2d",{alpha:true});
const resultSeal=createResultSeal($);let lastTerminal=null;
function setHint(text){$("hint").textContent=text;$("hint").hidden=!text}
let e, soundDesk, motion=null, motionGeneration=0, matchSerial=0, worker, generation=0, pending=false, flipped=false, focusSq=85, ptr=null;
let game={mode:"machine",side:"red",level:1,rule:0}, config={...game};
let undoCount=0, consentDecided=false, consentPayload=null, consentPending=false, consentSending=false, consentKey=null,consentFinal=null;
let prefs={side:"red",level:1,rule:0,board:0,piece:0,cueVolume:70,voiceVolume:70,voiceEnabled:true,musicEnabled:true,musicVolume:35,day:false};
try{prefs={...prefs,...JSON.parse(localStorage.getItem("dt-web-qa-preferences")||"{}")};}catch{}
function savePrefs(){try{localStorage.setItem("dt-web-qa-preferences",JSON.stringify(prefs));}catch{}}
const coord=n=>String.fromCharCode(97+n%9)+(9-Math.floor(n/9));
function configFromUI(){return {mode:$("mode").value,side:$("side").value,level:+$("level").value,rule:+$("rule").value};}
function updateSetup(){
  config=configFromUI();$("ruleHelp").href="./rules.html#"+(["casual-v1","wxf-2018","cxa-2020"][config.rule]||"casual-v1");const machine=config.mode==="machine";$("side").disabled=!machine;$("level").disabled=!machine;
  $("setupSummary").textContent=(machine?"Đấu máy":"Đấu tại chỗ")+" · "+["Phổ thông","WXF 2018","CXA 2020"][config.rule];
}
function materialSummary(){ $("materialSummary").textContent=["Gỗ mật","Sơn mài","Giấy mực","Khảm trai"][prefs.board]+" · "+["Sứ","Gỗ khắc","Ngọc","Đồng"][prefs.piece];}
function applySoundControls(){
  $("cueVolume").value=String(prefs.cueVolume);$("cueLevel").textContent=prefs.cueVolume+"%";
  $("voiceVolume").value=String(prefs.voiceVolume);$("voiceLevel").textContent=prefs.voiceVolume+"%";$("voiceEnabled").checked=!!prefs.voiceEnabled;$("musicEnabled").checked=!!prefs.musicEnabled;$("musicVolume").value=String(prefs.musicVolume);$("musicLevel").textContent=prefs.musicVolume+"%";
}
function theme(){document.documentElement?.setAttribute("data-theme",prefs.day?"light":"dark");
  $("light").textContent=prefs.day?"Đèn · Ngày":"Đèn · Đêm";$("light").setAttribute?.("aria-pressed",String(!!prefs.day));e?.dt_light?.(+prefs.day);}
function closeSetup(){if(typeof matchMedia!=="undefined"&&matchMedia("(max-width:900px)").matches){$("setupPanel").open=false;wrap.scrollIntoView?.({block:"center",behavior:"instant"});}}
function committed(priorCapture){
  const captures=e.dt_capture_count(0)+e.dt_capture_count(1),st=e.dt_status();
  if(st>=2){const draw=st===4;const won=game.mode!=="machine"||(st===2&&game.side==="red")||(st===3&&game.side==="black");soundDesk?.sfx(draw?10:won?8:9);return;}
  soundDesk?.committed({check:!!(e.dt_is_check?.()??st===1),captured:captures>priorCapture,identity:matchSerial+":"+e.dt_ply()});
}
function clearMotion(){motionGeneration++;motion?.cancel?.();motion=null;e?.dt_motion_ms?.(-1);}
function presentMove(priorCapture,done){
  // The board has already committed a legal move. Animation is presentation
  // only; no extra request or clock mutation. It ends immediately in reduced motion.
  if(typeof requestAnimationFrame==="undefined"||typeof matchMedia==="undefined"||document.hidden||matchMedia("(prefers-reduced-motion: reduce)").matches||!e.dt_motion_duration){
    committed(priorCapture);render();done?.();return;
  }
  const id=++motionGeneration,duration=e.dt_motion_duration();let started,timer,raf;
  const cancel=()=>{clearTimeout(timer);if(typeof cancelAnimationFrame==="function"&&raf!=null)cancelAnimationFrame(raf)};
  const finish=()=>{
    if(id!==motionGeneration||motion?.id!==id)return;
    cancel();motion=null;e.dt_motion_ms(-1);committed(priorCapture);render();done?.();
  };
  motion={id,cancel};soundDesk?.cue(1);e.dt_motion_ms(0);render();
  const tick=now=>{
    if(id!==motionGeneration||motion?.id!==id)return;
    if(started===undefined){started=now;raf=requestAnimationFrame(tick);return;}
    const elapsed=now-started;
    if(elapsed>=duration||document.hidden){finish();return;}
    e.dt_motion_ms(Math.max(0,elapsed));paintBoard();raf=requestAnimationFrame(tick);
  };
  timer=setTimeout(finish,duration+160);raf=requestAnimationFrame(tick);
}

function applyPrefs(){ $("side").value=prefs.side;$("level").value=String(prefs.level);$("rule").value=String(prefs.rule);$("boardMaterial").value=String(prefs.board);$("pieceMaterial").value=String(prefs.piece);updateSetup();materialSummary();applySoundControls();theme(); }
function machineTurn(){return game.mode==="machine" && e.dt_status()<2 && e.dt_turn()!==(game.side==="black"?1:0);}
// The machine-only Red opening is not a human move to undo.
function canUndo(){return !!e&&e.dt_status()<2&&!pending&&!motion&&game.rule===0&&e.dt_ply()>(game.mode==="machine"&&game.side==="black"?1:0);}
function stopWorker(){ generation++; if(worker)worker.terminate();worker=null;pending=false;}
function paintBoard(){
  if(!e)return;
  const rect=wrap.getBoundingClientRect(), dpr=Math.min(devicePixelRatio||1,1.7), w=Math.max(160,Math.min(1440,Math.round(rect.width*dpr))),h=Math.max(160,Math.min(1440,Math.round(rect.height*dpr)));
  if(canvas.width!==w||canvas.height!==h){canvas.width=w;canvas.height=h;}
  e.dt_compact_touch?.(+(rect.width<420));
  const p=e.dt_render(w,h);if(!p)return;
  const bytes=new Uint8ClampedArray(e.memory.buffer,p,w*h*4);
  ctx.putImageData(new ImageData(bytes,w,h),0,0);
}
function render(){
  if(!e)return;paintBoard();
  const turn=e.dt_turn(),status=e.dt_status(),ply=e.dt_ply(),captR=e.dt_capture_count(0),captB=e.dt_capture_count(1);
  $("redCaptured").textContent="Đỏ ăn: "+captR;$("blackCaptured").textContent="Xanh ăn: "+captB;
  $("redPlayer").classList.toggle("active",turn===0&&status<2);$("blackPlayer").classList.toggle("active",turn===1&&status<2);
  $("redName").textContent=game.mode==="local"?"Người chơi":game.side==="red"?"Bạn":"Máy";
  $("blackName").textContent=game.mode==="local"?"Người chơi":game.side==="black"?"Bạn":"Máy";
  $("status").textContent=status>=2?["","","Đỏ thắng","Xanh thắng","Hòa cờ"][status]:pending?"Máy đang nghĩ…":(turn===0?"Đỏ":"Xanh")+" đến lượt"+(status===1?" · Bị chiếu":"");
  const outcome=status>=2?resultInfo(["","","red","black","draw"][status],null,game.mode==="machine"?(game.side==="red"?"black":"red"):null):null;
  const key=outcome?matchSerial+":"+status:null;
  if(outcome)$("status").textContent=outcome.title;
  resultSeal.update(outcome,key,{show:!motion,animate:key!==lastTerminal});
  if(outcome&&!motion)lastTerminal=key;
  setHint(pending?"Máy đang tìm nước hợp lệ.":"");
  $("undo").disabled=!canUndo();
  maybeConsent(status);
  $("plyLabel").textContent=ply+" nước";
  $("quick").classList.toggle("cino-piece-key",!$("setupPanel").open&&(ply===0||status>=2));
  $("quick").classList.toggle("cino-piece-off",$("setupPanel").open||!(ply===0||status>=2));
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
function actorChoice(){return declaredActors(game.mode,game.mode==="machine"?game.side:null,$("consentRedActor").value,$("consentBlackActor").value);}
function consentReady(){
  if(consentDecided||consentSending||!$("consentToggle").checked||!(consentFinal||actorChoice()))return false;
  return game.mode!=="local"||($("consentRed").checked&&$("consentBlack").checked);
}
function refreshConsent(){
 $("consentSend").disabled=!consentReady()||!consentPayload;$("consentDecline").disabled=consentSending||consentDecided;$("new").disabled=consentSending;$("quick").disabled=consentSending;
 $("consentRedActorLabel").hidden=game.mode==="machine"&&game.side!=="red";$("consentBlackActorLabel").hidden=game.mode==="machine"&&game.side!=="black";
 for(const id of ["consentRedActor","consentBlackActor"])$(id).disabled=consentSending||!!consentFinal||consentDecided;
 const actors=actorChoice();
 $("consentPreview").textContent=consentFinal?JSON.stringify(consentFinal,null,2):consentPayload&&actors?JSON.stringify(withConsentV2(consentPayload,actors),null,2):"Chọn nguồn nước đi để xem đúng dữ liệu sẽ gửi.";
}
async function maybeConsent(status){
  if(status<2||consentDecided||!$("consent").hidden)return;
  if(consentPending)return;
  const serial=matchSerial;
  consentPending=true;
  let payload;
  try{payload=await buildPayload()}catch{if(serial===matchSerial)consentPending=false;return;}
  if(serial!==matchSerial)return;
  consentPending=false;
  if(consentDecided||e.dt_status()<2)return;
  consentPayload=payload;
  $("consentPreview").textContent=JSON.stringify(consentPayload,null,2);
  $("consentBoth").hidden=game.mode!=="local";
  $("consent").hidden=false;
  refreshConsent();
}
function resetConsent(){
  undoCount=0;consentDecided=false;consentPayload=null;consentPending=false;consentSending=false;consentKey=null;consentFinal=null;
  $("consent").hidden=true;$("consentToggle").checked=false;
  $("consentRed").checked=false;$("consentBlack").checked=false;$("consentRedActor").value="";$("consentBlackActor").value="";
  $("consentStatus").textContent="";$("consentSend").disabled=true;
}
for(const id of ["consentToggle","consentRed","consentBlack","consentRedActor","consentBlackActor"])$(id).addEventListener("change",refreshConsent);
$("consentDecline").addEventListener("click",()=>{
  if(consentSending)return;consentDecided=true;$("consent").hidden=true;
});
$("consentSend").addEventListener("click",async()=>{
  if(!consentReady()||!consentPayload)return;
  consentFinal??=withConsentV2(consentPayload,actorChoice());consentSending=true;refreshConsent();
  const serial=matchSerial;
  const key=consentKey??=[...crypto.getRandomValues(new Uint8Array(16))].map(b=>b.toString(16).padStart(2,"0")).join("");
  try{
    const res=await fetch("/api/v1/submissions",{method:"POST",credentials:"omit",headers:{"Content-Type":"application/json","Idempotency-Key":key},body:JSON.stringify(consentFinal),signal:AbortSignal.timeout(15000)});
    const result=await contributionResult(res,key);
    if(serial!==matchSerial)return;
    consentSending=false;consentDecided=result.done;
    $("consentStatus").textContent=result.message;
    refreshConsent();
  }catch{
    if(serial!==matchSerial)return;
    consentSending=false;$("consentStatus").textContent="Chưa xác nhận được kết quả gửi. Thử lại bằng cùng mã để nhận biên nhận nếu ván đã được lưu.";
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
    const priorCapture=e.dt_capture_count(0)+e.dt_capture_count(1);
    if(m.error||m.ply!==e.dt_ply()||!machineTurn()||m.move===65535||!e.dt_apply_move(m.move>>>7,m.move&127)){
      render();$("status").textContent="Máy chưa đi được";setHint(m.error?"Lỗi engine trong trình duyệt. Thử bắt đầu ván mới.":"Không có nước máy được xác nhận.");return;
    }
    presentMove(priorCapture);
  };
  worker.onerror=()=>{if(id!==generation)return;pending=false;render();$("status").textContent="Máy chưa đi được";};
  worker.postMessage({id,moves,rule:game.rule,level:game.level});
  render();
}
function start(next){if(consentSending)return;clearMotion();stopWorker();matchSerial++;soundDesk?.reset();game={...next};resetConsent();flipped=game.mode==="machine"&&game.side==="black";focusSq=flipped?4:85;
  e.dt_reset(game.rule);e.dt_flip(+flipped);e.dt_focus(-1);
  if(game.mode==="machine"){Object.assign(prefs,{side:game.side,level:game.level,rule:game.rule});savePrefs();}
  render();requestMachine();
}
function choose(sq){if(sq<0||pending||motion||machineTurn()||e.dt_status()>=2)return;
  const priorCapture=e.dt_capture_count(0)+e.dt_capture_count(1);const result=e.dt_choose(sq);
  if(result===1)soundDesk?.cue(1);if(result===2){presentMove(priorCapture,requestMachine);}else render();}
function hit(event){const r=canvas.getBoundingClientRect();return e.dt_hit((event.clientX-r.left)*canvas.width/r.width,(event.clientY-r.top)*canvas.height/r.height);}
function sayFocus(){const n=["","Tướng","Sĩ","Tượng","Mã","Xe","Pháo","Tốt"],v=e.dt_cell(focusSq);$("focusLabel").textContent=coord(focusSq)+(v?": "+(v>0?"Đỏ ":"Xanh ")+n[Math.abs(v)]:" trống");}
canvas.addEventListener("pointerdown",event=>{soundDesk?.unlock();if(!e||pending||motion||machineTurn())return;ptr={x:event.clientX,y:event.clientY,sq:hit(event),id:event.pointerId};canvas.setPointerCapture(event.pointerId);});
canvas.addEventListener("pointercancel",()=>{ptr=null;});
canvas.addEventListener("pointerup",event=>{if(!ptr||ptr.id!==event.pointerId)return;const from=ptr;ptr=null;const to=hit(event);if(Math.hypot(event.clientX-from.x,event.clientY-from.y)>10&&from.sq>=0&&to>=0&&from.sq!==to){
  if(e.dt_selected()!==from.sq)choose(from.sq);if(e.dt_selected()===from.sq)choose(to);
}else if(to>=0)choose(to);});
canvas.addEventListener("keydown",event=>{soundDesk?.unlock();if(!e)return;const deltas={ArrowLeft:[-1,0],ArrowRight:[1,0],ArrowUp:[0,-1],ArrowDown:[0,1]};
  if(deltas[event.key]){event.preventDefault();const [dx,dy]=deltas[event.key],mul=flipped?-1:1;const col=Math.max(0,Math.min(8,focusSq%9+dx*mul)),row=Math.max(0,Math.min(9,Math.floor(focusSq/9)+dy*mul));focusSq=row*9+col;e.dt_focus(focusSq);sayFocus();render();}
  else if(event.key==="Enter"||event.key===" "){event.preventDefault();choose(focusSq);}
});
canvas.addEventListener("blur",()=>{if(e){e.dt_focus(-1);render();}});
for(const id of ["mode","side","level","rule"])$(id).addEventListener("change",updateSetup);
$("new").addEventListener("click",()=>{soundDesk?.unlock();start(configFromUI());closeSetup();render();});
$("quick").addEventListener("click",()=>{soundDesk?.unlock();$("mode").value="machine";applyPrefs();start({mode:"machine",side:prefs.side,rule:prefs.rule,level:prefs.level});closeSetup();render();});
$("flip").addEventListener("click",()=>{flipped=!flipped;e.dt_flip(+flipped);render();});
$("undo").addEventListener("click",()=>{if(!canUndo())return;stopWorker();if(e.dt_undo())undoCount++;if(game.mode==="machine"&&machineTurn()&&e.dt_ply()>0&&e.dt_undo())undoCount++;render();});
for(const id of ["boardMaterial","pieceMaterial"])$(id).addEventListener("change",()=>{prefs.board=+$("boardMaterial").value;prefs.piece=+$("pieceMaterial").value;savePrefs();e.dt_materials(prefs.board,prefs.piece);materialSummary();render();});
$("light").addEventListener("click",()=>{prefs.day=!prefs.day;savePrefs();theme();render();});
$("audioOpen").addEventListener("click",()=>{soundDesk?.unlock();$("audioPanel").open=!$("audioPanel").open;$("audioOpen").setAttribute?.("aria-expanded",String($("audioPanel").open));if($("audioPanel").open)$("audioPanel").scrollIntoView?.({block:"nearest"});});
$("audioPanel").addEventListener("toggle",()=>$("audioOpen").setAttribute?.("aria-expanded",String($("audioPanel").open)));
$("setupPanel").addEventListener("toggle",render);
for(const [key,id,label] of [["cueVolume","cueVolume","cueLevel"],["voiceVolume","voiceVolume","voiceLevel"]])$(id).addEventListener("input",()=>{soundDesk?.unlock();prefs[key]=+$(id).value;$(label).textContent=prefs[key]+"%";savePrefs();});
$("musicEnabled").addEventListener("change",()=>soundDesk?.music.enable($("musicEnabled").checked));
$("musicVolume").addEventListener("input",()=>{prefs.musicVolume=+$("musicVolume").value;$("musicLevel").textContent=prefs.musicVolume+"%";savePrefs();soundDesk?.music.volume()});
$("musicNext").addEventListener("click",()=>{soundDesk?.music.unlock();soundDesk?.music.next()});
$("voiceEnabled").addEventListener("change",()=>{soundDesk?.unlock();prefs.voiceEnabled=$("voiceEnabled").checked;if(!prefs.voiceEnabled)soundDesk?.reset();savePrefs();});
if(typeof matchMedia!=="undefined"&&matchMedia("(max-width:900px)").matches)for(const id of ["setupPanel","toolsPanel","journalPanel"])$(id).open=false;
new ResizeObserver(()=>render()).observe(wrap);
for(const id of ["new","quick","undo","flip","boardMaterial","pieceMaterial"])$(id).disabled=true;
try{
  e=await openEngine();soundDesk=new SoundDesk(e,prefs,savePrefs,$("voiceStatus"),$("musicStatus"));applyPrefs();e.dt_materials(prefs.board,prefs.piece);$("loading").hidden=true;
  for(const id of ["new","quick","flip","boardMaterial","pieceMaterial"])$(id).disabled=false;
  start(configFromUI());
}catch(error){$("loading").textContent=error.outdated?error.message:"Không mở được bản web";$("status").textContent="Lỗi tải WebAssembly";setHint(String(error.message||error));}
