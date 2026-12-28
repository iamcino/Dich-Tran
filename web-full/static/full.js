import {openEngine} from "./wasi.js";
import {SoundDesk} from "./audio.js";
import {NativeHostClient,projectSnapshot,coordinate} from "./client.mjs";
const $=id=>document.getElementById(id),board=$("board"),wrap=$("boardWrap"),ctx=board.getContext("2d",{alpha:true});
const host=new NativeHostClient();
const RULES=["casual-v1","wxf-2018","cxa-2020"],LEVELS=["easy","medium","hard"];
const labels={active:"Đến lượt",paused:"Đã tạm dừng",finished:"Ván đã kết thúc",red:"Đỏ",black:"Xanh",draw:"Hòa",casual:"Phổ thông",easy:"Dễ",medium:"Vừa",hard:"Khó",beginner:"Đang làm quen"};
let e,sound,match=null,covered=false,flipped=false,busy=false,ready=false,focus=85,pointer=null,profile=null;
let prefs={side:"red",level:"1",rule:"0",control:"600+5",board:0,piece:0,day:false,cueVolume:70,voiceVolume:70,voiceEnabled:false};
try{prefs={...prefs,...JSON.parse(localStorage.getItem("dt-full-prefs")||"{}")}}catch{}
const save=()=>{try{localStorage.setItem("dt-full-prefs",JSON.stringify(prefs))}catch{}};
const snap=()=>match?.snapshot;
const machine=()=>match?.engine;
const machineTurn=()=>snap()?.status==="active"&&machine()?.side===snap()?.turn;
const statusText=()=>!snap()?"Chọn lối chơi":snap().status==="finished"?(snap().winner==="draw"?"Hòa cờ":labels[snap().winner]+" thắng"):snap().status==="paused"?"Đã tạm dừng":busy&&machineTurn()?"Máy đang nghĩ…":labels[snap().turn]+" đến lượt"+(snap().check?" · Chiếu tướng!":"");
function enable(id,allowed){$(id).disabled=!allowed}
function clock(ms){if(ms==null)return "—";const s=Math.ceil(Math.max(0,ms)/1000);return Math.floor(s/60)+":"+String(s%60).padStart(2,"0")}
function rulesUI(){
 const mode=$("mode").value;enable("side",mode==="machine");enable("level",mode==="machine");enable("rule",mode!=="covered");enable("startType",mode!=="covered");
 $("fenLabel").hidden=mode==="covered"||$("startType").value!=="fen";
 $("setupSummary").textContent=mode==="machine"?"Đấu máy":mode==="covered"?"Cờ úp":"Hai người";
}
function paintBoard(){
 if(!e)return;
 const r=wrap.getBoundingClientRect(),dpr=Math.min(devicePixelRatio||1,1.7),w=Math.max(160,Math.min(1440,Math.round(r.width*dpr))),h=Math.max(160,Math.min(1440,Math.round(r.height*dpr)));
 if(board.width!==w||board.height!==h){board.width=w;board.height=h}
 e.dt_compact_touch(+(r.width<420));const p=e.dt_render(w,h);if(!p)return;
 ctx.putImageData(new ImageData(new Uint8ClampedArray(e.memory.buffer.slice(p,p+w*h*4)),w,h),0,0)
}
function render(){
 if(!e)return;paintBoard();
 const s=snap(),active=s?.status==="active",paused=s?.status==="paused",inplay=active||paused;
 $("status").textContent=statusText();$("redClock").textContent=clock(match?.clock?.red_ms);$("blackClock").textContent=clock(match?.clock?.black_ms);
 $("redPlayer").classList.toggle("active",active&&s.turn==="red");$("blackPlayer").classList.toggle("active",active&&s.turn==="black");
 $("redName").textContent=machine()?.side==="red"?"Máy":machine()?"Bạn":"Người chơi";
 $("blackName").textContent=machine()?.side==="black"?"Máy":machine()?"Bạn":"Người chơi";
 $("redCaptured").textContent="Đỏ bắt · "+e.dt_capture_count(0);$("blackCaptured").textContent="Xanh bắt · "+e.dt_capture_count(1);
 $("plyLabel").textContent=(s?.ply||0)+" nước";
 let hint=!s?"Bắt đầu ván hoặc mở lại ván đã lưu.":paused?"Tiếp tục để chơi.":busy?"Đang xử lý trên Host…":machineTurn()?"Máy đang tìm nước hợp lệ.":e.dt_selected()>=0?"Chạm ô đích hoặc chọn quân khác.":"Chạm quân rồi chạm ô muốn tới.";
 $("hint").textContent=hint;
 const available=ready&&!busy;
 for(const id of ["new","quick","refreshSaved","refreshProfile"])enable(id,available);
 enable("flip",ready);enable("undo",available&&active&&!covered&&!machineTurn()&&match.setup.allow_undo&&s.ply>(machine()?.side==="red"?1:0));
 enable("pause",available&&inplay);$("pause").textContent=paused?"Tiếp tục":"Tạm dừng";
 enable("offer",available&&active&&!covered&&!match?.draw_offer&&!machineTurn());
 enable("resign",available&&active&&!machineTurn());
 enable("requestHint",available&&active&&!covered&&!machineTurn());
 const offer=!!match?.draw_offer;for(const id of ["accept","decline"]){$(id).hidden=!offer;enable(id,available&&active&&!machineTurn())}
 if(offer)$("hint").textContent=labels[match.draw_offer.offered_by]+" đề nghị hòa.";
 const history=$("history");history.replaceChildren();
 const moves=s?.history||s?.plies?.map(x=>x.move)||[];
 if(!moves.length){const li=document.createElement("li");li.textContent="Chưa có nước đi";history.append(li)}
 for(const [i,move] of moves.slice(-60).entries()){const li=document.createElement("li");li.value=Math.max(0,moves.length-60)+i+1;li.textContent=move.slice(0,2)+" → "+move.slice(2);history.append(li)}
}
function setMatch(next,cov=covered){
 if(!next?.snapshot)throw new Error("Host chưa trả trạng thái ván");
 const old=snap(),s=next.snapshot;
 if(!old||old.match_id!==s.match_id||old.rev!==s.rev||cov!==covered)projectSnapshot(e,s);
 match=next;covered=cov;render();
}
async function loadState(){if(snap())setMatch(await host.state(snap().match_id,covered),covered)}
async function run(fn,{refresh=false}={}){
 if(busy||!ready)return;
 busy=true;render();
 let error=null;try{await fn()}catch(err){error=String(err.message||err);if(refresh)try{await loadState()}catch{}}
 finally{busy=false;render();if(error)$("hint").textContent="Không thực hiện: "+error}
}
function commitCue(before){
 const s=snap();if(!s||s.ply<=before.ply||s.match_id!==before.match_id)return;
 sound?.committed({check:s.check,captured:e.dt_capture_count(0)+e.dt_capture_count(1)>before.captures,identity:s.match_id+":"+s.rev});
}
const previous=()=>({match_id:snap()?.match_id,ply:snap()?.ply,captures:e.dt_capture_count(0)+e.dt_capture_count(1)});
function requireReceipt(value){if(value?.error)throw new Error(value.error);if(value?.ok===false)throw new Error("Lệnh không được chấp nhận");}
async function playMachine(){
 if(!machineTurn())return;
 const before=previous(),r=await host.request({op:"engine_move",match_id:snap().match_id});if(!r.receipt)throw new Error("Máy chưa có nước được xác nhận");
 requireReceipt(r.receipt);await loadState();commitCue(before);
}
async function userMove(from,to){
 await run(async()=>{
  if(!snap()||snap().status!=="active"||machineTurn())return;
  const before=previous(),r=await host.command(snap(),"move",{move:coordinate(from)+coordinate(to)});
  requireReceipt(r);await loadState();commitCue(before);await playMachine();
 },{refresh:true});
}
function choose(index){
 if(index<0||busy||!snap()||snap().status!=="active"||machineTurn())return;
 const from=e.dt_selected(),result=e.dt_remote_choose(index);
 if(result===1){sound?.cue(1);render()}
 else if(result===2&&from>=0)void userMove(from,index)
}
function hit(event){const r=board.getBoundingClientRect();return e.dt_hit((event.clientX-r.left)*board.width/r.width,(event.clientY-r.top)*board.height/r.height)}
board.addEventListener("pointerdown",ev=>{sound?.unlock();if(!ready||busy||machineTurn())return;pointer={id:ev.pointerId,from:hit(ev),x:ev.clientX,y:ev.clientY};board.setPointerCapture(ev.pointerId)});
board.addEventListener("pointercancel",()=>{pointer=null});
board.addEventListener("pointerup",ev=>{if(!pointer||pointer.id!==ev.pointerId)return;const p=pointer;pointer=null;const to=hit(ev);if(Math.hypot(ev.clientX-p.x,ev.clientY-p.y)>8&&p.from>=0&&to>=0&&to!==p.from){if(e.dt_selected()!==p.from)choose(p.from);if(e.dt_selected()===p.from)choose(to)}else choose(to)});
board.addEventListener("keydown",ev=>{
 sound?.unlock();if(!e)return;const ds={ArrowLeft:[-1,0],ArrowRight:[1,0],ArrowUp:[0,-1],ArrowDown:[0,1]};
 if(ds[ev.key]){ev.preventDefault();const [dx,dy]=ds[ev.key],m=flipped?-1:1;focus=Math.max(0,Math.min(9,Math.floor(focus/9)+dy*m))*9+Math.max(0,Math.min(8,focus%9+dx*m));e.dt_focus(focus);$("focusLabel").textContent=coordinate(focus);render();}
 else if(ev.key==="Enter"||ev.key===" "){ev.preventDefault();choose(focus)}
});
board.addEventListener("blur",()=>{if(e){e.dt_focus(-1);render()}});
function config(){return {mode:$("mode").value,side:$("side").value,level:$("level").value,rule:$("rule").value,control:$("control").value,startType:$("startType").value,fen:$("fen").value.trim()}}
function applySetup(p){for(const k of ["side","level","rule","control"])$(k).value=String(p[k]);rulesUI()}
async function newMatch(c){
 let control;if(c.control!=="none"){const [base_s,increment_s]=c.control.split("+").map(Number);control={base_s,increment_s}}
 const id="web-"+crypto.randomUUID(),cov=c.mode==="covered",setup={ruleset:cov?"co-up-v1":RULES[+c.rule],...(control?{control}:{}),allow_undo:!cov&&c.rule==="0"};
 let level=LEVELS[+c.level];if(c.mode==="machine"&&c.level==="auto"){profile=await host.request({op:"profile"});const band=profile.estimate?.band;level=LEVELS.includes(band)?band:"easy"}
 let start;if(c.startType==="fen"&&!cov){if(!c.fen)throw new Error("Nhập FEN");start={kind:"fen",fen:c.fen}}
 let engine=c.mode==="machine"?{side:c.side==="red"?"black":"red",level}:undefined;
 const state=await host.request({op:cov?"create_co_up":"create",match_id:id,setup,...(engine?{engine}:{}),...(start?{start}:{})});
 if(!state.snapshot)throw new Error("Host chưa tạo ván");
 sound?.reset();flipped=engine?.side==="red";focus=flipped?4:85;e.dt_flip(+flipped);match=null;setMatch(state,cov);
 if(c.mode==="machine"){Object.assign(prefs,{side:c.side,level:c.level,rule:c.rule,control:c.control});save()}
 $("setupPanel").open=false;wrap.scrollIntoView?.({block:"center"});await playMachine();
}
function start(c){sound?.unlock();void run(()=>newMatch(c))}
$("new").addEventListener("click",()=>start(config()));
$("quick").addEventListener("click",()=>{ $("mode").value="machine";applySetup(prefs);start({mode:"machine",side:prefs.side,level:prefs.level,rule:prefs.rule,control:prefs.control,startType:"normal"})});
for(const id of ["mode","startType","side","level","rule","control"])$(id).addEventListener("change",rulesUI);
$("flip").addEventListener("click",()=>{if(!e)return;flipped=!flipped;e.dt_flip(+flipped);render()});
function command(op,extra={}){
 sound?.unlock();void run(async()=>{const r=await host.command(snap(),op,extra);requireReceipt(r);await loadState();if(op==="resume")await playMachine()},{refresh:true});
}
$("pause").addEventListener("click",()=>command(snap()?.status==="paused"?"resume":"pause"));
$("undo").addEventListener("click",()=>command("undo"));
$("offer").addEventListener("click",()=>command("offer_draw"));
$("accept").addEventListener("click",()=>command("answer_draw",{accept:true}));
$("decline").addEventListener("click",()=>command("answer_draw",{accept:false}));
$("resign").addEventListener("click",()=>{if(confirm("Anh/chị chắc chắn muốn xin thua ván này?"))command("resign")});
$("requestHint").addEventListener("click",async()=>{let text;await run(async()=>{const reply=await host.request({op:"hint",match_id:snap().match_id,level:machine()?.level||"medium"});const best=reply.hint;text=best?.move||best?.pv?.[0]||null});if(text)$("hint").textContent="Gợi ý: "+text});
for(const id of ["boardMaterial","pieceMaterial"])$(id).addEventListener("change",()=>{prefs.board=+$("boardMaterial").value;prefs.piece=+$("pieceMaterial").value;save();e.dt_materials(prefs.board,prefs.piece);render()});
function theme(){document.documentElement.dataset.theme=prefs.day?"light":"dark";$("light").textContent=prefs.day?"Đèn · Ngày":"Đèn · Đêm";$("light").setAttribute("aria-pressed",String(prefs.day));e.dt_light(+prefs.day)}
$("light").addEventListener("click",()=>{prefs.day=!prefs.day;save();theme();render()});
$("audioOpen").addEventListener("click",()=>{sound?.unlock();$("audioPanel").open=!$("audioPanel").open;$("audioOpen").setAttribute("aria-expanded",String($("audioPanel").open));if($("audioPanel").open)$("audioPanel").scrollIntoView({block:"nearest"})});
for(const [key,id,label] of [["cueVolume","cueVolume","cueLevel"],["voiceVolume","voiceVolume","voiceLevel"]])$(id).addEventListener("input",()=>{sound?.unlock();prefs[key]=+$(id).value;$(label).textContent=prefs[key]+"%";save()});
$("voiceEnabled").addEventListener("change",()=>{sound?.unlock();prefs.voiceEnabled=$("voiceEnabled").checked;if(!prefs.voiceEnabled)sound?.reset();save()});
function makeButton(text,handler){const b=document.createElement("button");b.type="button";b.textContent=text;b.addEventListener("click",handler);return b}
$("refreshSaved").addEventListener("click",()=>void run(async()=>{
 const rows=await host.request({op:"list"}),co=await host.request({op:"list_co_up"});
 $("savedList").replaceChildren(...[...rows.map(x=>[x,false]),...co.map(x=>[x,true])].map(([x,cov])=>makeButton((cov?"Cờ úp":x.setup.ruleset)+" · "+x.ply+" nước · "+(labels[x.status]||x.status),()=>void run(async()=>{const next=await host.state(x.match_id,cov);sound.reset();match=null;flipped=next.engine?.side==="red";focus=flipped?4:85;e.dt_flip(+flipped);setMatch(next,cov);$("savedPanel").open=false;await playMachine()}))));
 if(!rows.length&&!co.length)$("savedList").textContent="Chưa có ván lưu";
}));
$("refreshProfile").addEventListener("click",()=>void run(async()=>{profile=await host.request({op:"profile"});const band=profile.estimate?.band;const p=document.createElement("p");p.textContent=(labels[band]||"Đang làm quen")+" · "+(profile.games_assessed||0)+" ván đã chấm · "+(profile.challenge_points||0)+" điểm giải thế";$("profileData").replaceChildren(p)}));
new ResizeObserver(render).observe(wrap);
try{
 e=await openEngine();sound=new SoundDesk(e,prefs,save,$("voiceStatus"));applySetup(prefs);$("boardMaterial").value=prefs.board;$("pieceMaterial").value=prefs.piece;e.dt_materials(prefs.board,prefs.piece);theme();
 $("cueVolume").value=prefs.cueVolume;$("cueLevel").textContent=prefs.cueVolume+"%";$("voiceVolume").value=prefs.voiceVolume;$("voiceLevel").textContent=prefs.voiceVolume+"%";$("voiceEnabled").checked=prefs.voiceEnabled;
 await host.connect();ready=true;$("loading").hidden=true;render();
 if(matchMedia("(max-width:900px)").matches)for(const id of ["setupPanel","toolsPanel","journalPanel"])$(id).open=false;
 // Poll authoritative clocks; never decrement a private local clock or infer legal moves.
 setInterval(()=>{if(ready&&!busy&&snap()?.status==="active"&&match.clock)void run(loadState)},1000);
}catch(err){$("status").textContent="Không kết nối được Host";$("hint").textContent=String(err.message||err);}
