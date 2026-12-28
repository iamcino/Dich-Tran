import {openEngine} from "./wasi.js";
import {SoundDesk} from "./audio.js";
import {NativeHostClient,projectSnapshot,coordinate} from "./client.mjs";
const $=id=>document.getElementById(id),board=$("board"),wrap=$("boardWrap"),ctx=board.getContext("2d",{alpha:true});
const host=new NativeHostClient();
const RULES=["casual-v1","wxf-2018","cxa-2020"],LEVELS=["easy","medium","hard"];
const labels={active:"Đến lượt",paused:"Đã tạm dừng",finished:"Ván đã kết thúc",red:"Đỏ",black:"Xanh",draw:"Hòa",casual:"Phổ thông",easy:"Dễ",medium:"Vừa",hard:"Khó",beginner:"Đang làm quen"};
let e,sound,match=null,covered=false,flipped=false,busy=false,ready=false,focus=85,pointer=null,profile=null,review=null,editing=null,screen="menu",attempt=null,catalog=[],catalogLimit=48,study=null;
let prefs={side:"red",level:"1",rule:"0",control:"600+5",board:0,piece:0,day:false,cueVolume:70,voiceVolume:70,voiceEnabled:true};
try{prefs={...prefs,...JSON.parse(localStorage.getItem("dt-full-prefs")||"{}")}}catch{}
const save=()=>{try{localStorage.setItem("dt-full-prefs",JSON.stringify(prefs))}catch{}};
const snap=()=>match?.snapshot;
const machine=()=>match?.engine;
const machineTurn=()=>snap()?.status==="active"&&machine()?.side===snap()?.turn;
const statusText=()=>editing?"Bày bàn chấp · Chưa tạo ván":review!==null?"Xem lại · "+review+"/"+snap().ply+" nước":!snap()?"Chọn lối chơi":snap().status==="finished"?(snap().winner==="draw"?"Hòa cờ":labels[snap().winner]+" thắng"):snap().status==="paused"?"Đã tạm dừng":busy&&machineTurn()?"Máy đang nghĩ…":labels[snap().turn]+" đến lượt"+(snap().check?" · Chiếu tướng!":"");
function enable(id,allowed){$(id).disabled=!allowed}
function clock(ms){if(ms==null)return "—";const s=Math.ceil(Math.max(0,ms)/1000);return Math.floor(s/60)+":"+String(s%60).padStart(2,"0")}
function rulesUI(){
 const mode=$("mode").value;enable("side",mode==="machine");enable("level",mode==="machine");enable("rule",mode!=="covered");enable("startType",mode!=="covered");
 $("fenLabel").hidden=mode==="covered"||$("startType").value!=="fen";
 $("setupSummary").textContent=mode==="machine"?"Đấu máy":mode==="covered"?"Cờ úp":"Đấu tại chỗ";
}
function paintBoard(){
 if(!e||!(screen==="game"||screen==="setup"&&editing))return;
 const r=wrap.getBoundingClientRect(),dpr=Math.min(devicePixelRatio||1,1.7),w=Math.max(160,Math.min(1440,Math.round(r.width*dpr))),h=Math.max(160,Math.min(1440,Math.round(r.height*dpr)));
 if(board.width!==w||board.height!==h){board.width=w;board.height=h}
 e.dt_compact_touch(+(r.width<420));const p=e.dt_render(w,h);if(!p)return;
 ctx.putImageData(new ImageData(new Uint8ClampedArray(e.memory.buffer.slice(p,p+w*h*4)),w,h),0,0)
}
function render(){
 if(!e)return;
 $("mainMenu").hidden=screen!=="menu";$("gameShell").hidden=screen==="menu";$("gameShell").dataset.screen=screen;$("gameShell").dataset.editing=String(!!editing);
 $("homeOpen").hidden=screen==="menu";$("materialsOpen").hidden=screen!=="game";$("audioOpen").hidden=screen!=="game";
 for(const id of ["menuQuick","menuMachine","menuLocal","menuCovered","menuPuzzles","menuSaved","menuProfile"])enable(id,ready&&!busy);
 $("menuContinue").hidden=!snap();enable("menuContinue",ready&&!busy&&!!snap());
 $("menuContinue").textContent=snap()?.status==="finished"?"Xem ván vừa chơi":"Tiếp tục ván đang chơi";
 if(screen==="menu")$("menuStatus").textContent=ready?"":"Đang mở kỳ đài…";
 paintBoard();
 const s=snap(),active=s?.status==="active",paused=s?.status==="paused",inplay=active||paused;
 $("status").textContent=statusText();$("redClock").textContent=clock(match?.clock?.red_ms);$("blackClock").textContent=clock(match?.clock?.black_ms);
 $("redPlayer").classList.toggle("active",active&&s.turn==="red");$("blackPlayer").classList.toggle("active",active&&s.turn==="black");
 $("redName").textContent=machine()?.side==="red"?"Máy":machine()?"Bạn":"Người chơi";
 $("blackName").textContent=machine()?.side==="black"?"Máy":machine()?"Bạn":"Người chơi";
 $("redCaptured").textContent="Đỏ bắt · "+(editing?0:e.dt_capture_count(0));$("blackCaptured").textContent="Xanh bắt · "+(editing?0:e.dt_capture_count(1));
 $("plyLabel").textContent=(s?.ply||0)+" nước";
 let hint=editing==="piece_odds"?"Chạm trực tiếp quân của bên chấp để bỏ hoặc đặt lại.":editing==="move_odds"?"Chọn 2–3 nước Đỏ, khác quân, không bắt quân, không qua sông.":review!==null?"Chỉ xem lịch sử. Đồng hồ là thời gian ván thật.":!s?"Bắt đầu ván hoặc mở lại ván đã lưu.":paused?"Tiếp tục để chơi.":busy?"Đang xử lý trên Host…":machineTurn()?"Máy đang tìm nước hợp lệ.":e.dt_selected()>=0?"Chạm ô đích hoặc chọn quân khác.":"Chạm quân rồi chạm ô muốn tới.";
 $("hint").textContent=hint;
 const available=ready&&!busy;
 const gameplay=available&&!editing&&review===null;
 for(const id of ["new","quick","refreshSaved","refreshProfile"])enable(id,available);
 if(editing){
  const count=e.dt_setup_count();$("oddsSummary").textContent=(editing==="piece_odds"?"Đã bỏ "+count+" quân":"Đã chọn "+count+" nước (2–3)");
  enable("new",available&&(editing==="piece_odds"?count>0:count>=2));
 }
 enable("flip",ready);enable("undo",gameplay&&active&&!covered&&!machineTurn()&&match.setup.allow_undo&&s.ply>(machine()?.side==="red"?1:0));
 enable("pause",gameplay&&inplay);$("pause").textContent=paused?"Tiếp tục":"Tạm dừng";
 enable("offer",gameplay&&active&&!attempt&&!covered&&!match?.draw_offer&&!machineTurn());
 enable("resign",gameplay&&active&&!attempt&&!machineTurn());
 enable("requestHint",gameplay&&active&&!covered&&!machineTurn());
 const offer=!attempt&&!!match?.draw_offer;for(const id of ["accept","decline"]){$(id).hidden=!offer;enable(id,gameplay&&active&&!machineTurn())}
 if(offer&&review===null&&!editing)$("hint").textContent=labels[match.draw_offer.offered_by]+" đề nghị hòa.";
 $("reviewPosition").textContent=review===null?"Ván thật":"Nước "+review+" / "+s.ply;
 enable("reviewBack",available&&!editing&&!!s&&(review??s.ply)>0&&!machineTurn());
 enable("reviewForward",available&&review!==null&&review<s.ply);
 enable("reviewLive",available&&review!==null);
 $("puzzleActions").hidden=!attempt;
 if(attempt){
  $("attemptStatus").textContent=(catalog.find(p=>sameKey(p.key,attempt.puzzle))?.title||attempt.puzzle.puzzle_id)+" · "+(attempt.goal==="draw"?"Mục tiêu hòa":"Mục tiêu Đỏ thắng")+" · "+(attempt.solution_seen?"Đã xem lời giải":attempt.phase==="active"?"Đang tự giải":({submitted:"Đã nộp",finished:"Đã kết thúc",cancelled:"Đã bỏ"}[attempt.phase]||attempt.phase));
  enable("puzzleSubmit",gameplay&&attempt.mode==="self_solve"&&["active","finished"].includes(attempt.phase));
  enable("puzzleReveal",gameplay&&attempt.phase!=="cancelled");
  enable("puzzleRetry",available);enable("puzzleCancel",gameplay&&["active","submitted"].includes(attempt.phase));
  enable("puzzleReport",available&&attempt.mode==="self_solve"&&["submitted","finished"].includes(attempt.phase));
  $("puzzleSubmit").textContent=attempt.phase==="finished"?"Chấm điểm":"Nộp thế";
 }
 const history=$("history");history.replaceChildren();
 const moves=s?.history||s?.plies?.map(x=>x.move)||[];
 if(!moves.length){const li=document.createElement("li");li.textContent="Chưa có nước đi";history.append(li)}
 for(const [i,move] of moves.slice(-60).entries()){const li=document.createElement("li");li.value=Math.max(0,moves.length-60)+i+1;li.textContent=move.slice(0,2)+" → "+move.slice(2);history.append(li)}
}
function setMatch(next,cov=covered){
 if(!next?.snapshot)throw new Error("Host chưa trả trạng thái ván");
 const old=snap(),s=next.snapshot;
 if(!old||old.match_id!==s.match_id||cov!==covered){review=null;projectSnapshot(e,s);}
 else if(old.rev!==s.rev){
  if(s.rev<old.rev)throw new Error("Trạng thái Host cũ");
  projectSnapshot(e,s);
  if(review!==null){review=Math.min(review,s.ply);e.dt_remote_review(review);}
 }
 match=next;covered=cov;render();
}
async function loadState(){
 if(attempt){const fresh=await host.request({op:"attempt",attempt_id:attempt.attempt_id});if(fresh.attempt_rev<attempt.attempt_rev)throw new Error("Lượt giải cũ");attempt=fresh;}
 if(snap())setMatch(await host.state(snap().match_id,covered),covered);
}
async function run(fn,{refresh=false}={}){
 if(busy||!ready)return;
 busy=true;render();
 let error=null;try{await fn()}catch(err){error=String(err.message||err);if(refresh)try{await loadState()}catch{}}
 finally{busy=false;render();if(error){$("hint").textContent="Không thực hiện: "+error;$("menuStatus").textContent="Không thực hiện: "+error;}}
}
async function motion(before){
 const s=snap();if(!s||s.ply!==before.ply+1||s.match_id!==before.match_id||review!==null)return;
 if(typeof requestAnimationFrame!=="function"||document.hidden||matchMedia("(prefers-reduced-motion: reduce)").matches)return;
 const duration=e.dt_motion_duration();
 await new Promise(resolve=>{
  let start,done=false,raf;
  const finish=()=>{if(done)return;done=true;clearTimeout(timer);if(typeof cancelAnimationFrame==="function"&&raf!=null)cancelAnimationFrame(raf);resolve()};
  const timer=setTimeout(finish,duration+120);const frame=t=>{if(done)return;start??=t;const elapsed=t-start;e.dt_motion_ms(Math.min(elapsed,duration));paintBoard();if(elapsed<duration&&!document.hidden)raf=requestAnimationFrame(frame);else finish()};raf=requestAnimationFrame(frame);
 });
 e.dt_motion_ms(-1);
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
 requireReceipt(r.receipt);await loadState();await motion(before);commitCue(before);
}
async function userMove(from,to){
 await run(async()=>{
  if(!snap()||snap().status!=="active"||machineTurn())return;
  const before=previous(),r=await host.command(snap(),"move",{move:coordinate(from)+coordinate(to)});
  requireReceipt(r);await loadState();await motion(before);commitCue(before);await playMachine();
 },{refresh:true});
}
function choose(index){
 if(screen!=="game"&&screen!=="setup")return;
 if(editing){if(index>=0&&!busy){const result=e.dt_setup_choose(index);if(result){sound?.cue(1);render()}}return;}
 if(index<0||busy||review!==null||!snap()||snap().status!=="active"||machineTurn())return;
 const from=e.dt_selected(),result=e.dt_remote_choose(index);
 if(result===1){sound?.cue(1);render()}
 else if(result===2&&from>=0)void userMove(from,index)
}
function hit(event){const r=board.getBoundingClientRect();return e.dt_hit((event.clientX-r.left)*board.width/r.width,(event.clientY-r.top)*board.height/r.height)}
board.addEventListener("pointerdown",ev=>{sound?.unlock();if(!ready||busy||(!editing&&machineTurn()))return;pointer={id:ev.pointerId,from:hit(ev),x:ev.clientX,y:ev.clientY};board.setPointerCapture(ev.pointerId)});
board.addEventListener("pointercancel",()=>{pointer=null});
board.addEventListener("pointerup",ev=>{if(!pointer||pointer.id!==ev.pointerId)return;const p=pointer;pointer=null;const to=hit(ev);if(Math.hypot(ev.clientX-p.x,ev.clientY-p.y)>8&&p.from>=0&&to>=0&&to!==p.from){if(e.dt_selected()!==p.from)choose(p.from);if(e.dt_selected()===p.from)choose(to)}else choose(to)});
board.addEventListener("keydown",ev=>{
 sound?.unlock();if(!e)return;const ds={ArrowLeft:[-1,0],ArrowRight:[1,0],ArrowUp:[0,-1],ArrowDown:[0,1]};
 if(ds[ev.key]){ev.preventDefault();const [dx,dy]=ds[ev.key],m=flipped?-1:1;focus=Math.max(0,Math.min(9,Math.floor(focus/9)+dy*m))*9+Math.max(0,Math.min(8,focus%9+dx*m));e.dt_focus(focus);$("focusLabel").textContent=coordinate(focus);render();}
 else if(ev.key==="Enter"||ev.key===" "){ev.preventDefault();choose(focus)}
});
board.addEventListener("blur",()=>{if(e){e.dt_focus(-1);render()}});
function startSpec() {
 if(editing==="piece_odds"){const first=$("oddsFirst").value;return {kind:"piece_odds",giver:$("oddsGiver").value,remove:Array.from({length:e.dt_setup_count()},(_,i)=>coordinate(e.dt_setup_entry(i))),...(first&&first!=="giver"?{first}:{})};}
 if(editing==="move_odds")return {kind:"move_odds",moves:Array.from({length:e.dt_setup_count()},(_,i)=>{const m=e.dt_setup_entry(i);return coordinate(Math.floor(m/128))+coordinate(m%128)})};
}
function config(){return {start:startSpec(),mode:$("mode").value,side:$("side").value,level:$("level").value,rule:$("rule").value,control:$("control").value,startType:$("startType").value,fen:$("fen").value.trim()}}
function applySetup(p){for(const k of ["side","level","rule","control"])$(k).value=String(p[k]);rulesUI()}
async function newMatch(c){
 let control;if(c.control!=="none"){const [base_s,increment_s]=c.control.split("+").map(Number);control={base_s,increment_s}}
 const id="web-"+crypto.randomUUID(),cov=c.mode==="covered",setup={ruleset:cov?"co-up-v1":RULES[+c.rule],...(control?{control}:{}),allow_undo:!cov&&c.rule==="0"};
 let level=LEVELS[+c.level];if(c.mode==="machine"&&c.level==="auto"){profile=await host.request({op:"profile"});const band=profile.estimate?.band;level=LEVELS.includes(band)?band:"easy"}
 let start=c.start;if(c.startType==="fen"&&!cov){if(!c.fen)throw new Error("Nhập FEN");start={kind:"fen",fen:c.fen}}
 let engine=c.mode==="machine"?{side:c.side==="red"?"black":"red",level}:undefined;
 const state=await host.request({op:cov?"create_co_up":"create",match_id:id,setup,...(engine?{engine}:{}),...(start?{start}:{})});
 if(!state.snapshot)throw new Error("Host chưa tạo ván");
 sound?.reset();attempt=null;study=null;screen="game";editing=null;e.dt_setup_clear();$("startType").value="normal";$("oddsPanel").hidden=true;flipped=engine?.side==="red";focus=flipped?4:85;e.dt_flip(+flipped);match=null;setMatch(state,cov);
 if(c.mode==="machine"){Object.assign(prefs,{side:c.side,level:c.level,rule:c.rule,control:c.control});save()}
 $("setupPanel").open=false;wrap.scrollIntoView?.({block:"center"});await playMachine();
}
function start(c){sound?.unlock();void run(()=>newMatch(c))}
function syncOdds(reset=false){
 if(!e||busy)return;
 const type=$("startType").value,kind=$("mode").value!=="covered"&&["piece_odds","move_odds"].includes(type)?type:null;
 $("oddsPanel").hidden=!kind;$("giverLabel").hidden=kind!=="piece_odds";$("firstLabel").hidden=kind!=="piece_odds";
 if(kind===editing&&!reset)return;
 editing=kind;
 if(kind){review=null;e.dt_remote_review(-1);e.dt_setup_begin(kind==="piece_odds"?1:2,$("oddsGiver").value==="black"?1:0);}
 else e.dt_setup_clear();
 render();
}
$("new").addEventListener("click",()=>start(config()));
$("quick").addEventListener("click",()=>{ $("mode").value="machine";applySetup(prefs);start({mode:"machine",side:prefs.side,level:prefs.level,rule:prefs.rule,control:prefs.control,startType:"normal"})});
for(const id of ["mode","startType","side","level","rule","control"])$(id).addEventListener("change",()=>{rulesUI();syncOdds()});
 $("oddsGiver").addEventListener("change",()=>syncOdds(true));
 $("oddsReset").addEventListener("click",()=>syncOdds(true));
$("flip").addEventListener("click",()=>{if(!e)return;flipped=!flipped;e.dt_flip(+flipped);render()});
function command(op,extra={}){
 if(review!==null||editing)return;
 sound?.unlock();void run(async()=>{const r=await host.command(snap(),op,extra);requireReceipt(r);await loadState();if(op==="resume")await playMachine()},{refresh:true});
}
$("pause").addEventListener("click",()=>command(snap()?.status==="paused"?"resume":"pause"));
$("undo").addEventListener("click",()=>command("undo"));
$("offer").addEventListener("click",()=>command("offer_draw"));
$("accept").addEventListener("click",()=>command("answer_draw",{accept:true}));
$("decline").addEventListener("click",()=>command("answer_draw",{accept:false}));
$("resign").addEventListener("click",()=>{if(confirm("Anh/chị chắc chắn muốn xin thua ván này?"))command("resign")});
$("requestHint").addEventListener("click",async()=>{if(review!==null||editing)return;let text;await run(async()=>{let reply;
 if(attempt){
  const marked=await host.attemptCommand(attempt,{op:"hint",level:"move"});requireReceipt(marked.receipt);attempt=marked.attempt;
  reply=await host.request({op:"attempt_hint",attempt_id:attempt.attempt_id});
 }else reply=await host.request({op:"hint",match_id:snap().match_id,level:machine()?.level||"medium"});const best=reply.hint;text=best?.move||best?.pv?.[0]||null});if(text)$("hint").textContent="Gợi ý: "+text});
for(const id of ["boardMaterial","pieceMaterial"])$(id).addEventListener("change",()=>{prefs.board=+$("boardMaterial").value;prefs.piece=+$("pieceMaterial").value;save();e.dt_materials(prefs.board,prefs.piece);render()});
function theme(){document.documentElement.dataset.theme=prefs.day?"light":"dark";$("light").textContent=prefs.day?"Đèn · Ngày":"Đèn · Đêm";$("light").setAttribute("aria-pressed",String(prefs.day));e.dt_light(+prefs.day)}
$("light").addEventListener("click",()=>{prefs.day=!prefs.day;save();theme();render()});
$("audioOpen").addEventListener("click",()=>{sound?.unlock();$("audioPanel").open=!$("audioPanel").open;$("audioOpen").setAttribute("aria-expanded",String($("audioPanel").open));if($("audioPanel").open)$("audioPanel").scrollIntoView({block:"nearest"})});
for(const [key,id,label] of [["cueVolume","cueVolume","cueLevel"],["voiceVolume","voiceVolume","voiceLevel"]])$(id).addEventListener("input",()=>{sound?.unlock();prefs[key]=+$(id).value;$(label).textContent=prefs[key]+"%";save()});
$("voiceEnabled").addEventListener("change",()=>{sound?.unlock();prefs.voiceEnabled=$("voiceEnabled").checked;if(!prefs.voiceEnabled)sound?.reset();save()});
function makeButton(text,handler){const b=document.createElement("button");b.type="button";b.textContent=text;b.addEventListener("click",handler);return b}
const refreshSaved=()=>void run(async()=>{
 const all=await host.request({op:"list"}),co=await host.request({op:"list_co_up"}),puzzles=await host.request({op:"attempts"});
 const ids=new Set(puzzles.map(p=>p.match_id));const rows=all.filter(x=>!ids.has(x.match_id));
 $("savedList").replaceChildren(...[...rows.map(x=>[x,false]),...co.map(x=>[x,true])].map(([x,cov])=>makeButton((cov?"Cờ úp":x.setup.ruleset)+" · "+x.ply+" nước · "+(labels[x.status]||x.status),()=>void run(async()=>{const next=await host.state(x.match_id,cov);sound.reset();attempt=null;study=null;screen="game";editing=null;e.dt_setup_clear();$("startType").value="normal";$("oddsPanel").hidden=true;match=null;flipped=next.engine?.side==="red";focus=flipped?4:85;e.dt_flip(+flipped);setMatch(next,cov);$("savedPanel").open=false;await playMachine()}))));
 if(!rows.length&&!co.length)$("savedList").textContent="Chưa có ván lưu";
});$("refreshSaved").addEventListener("click",refreshSaved);
const refreshProfile=()=>void run(async()=>{profile=await host.request({op:"profile"});const band=profile.estimate?.band;const p=document.createElement("p");p.textContent=(labels[band]||"Đang làm quen")+" · "+(profile.games_assessed||0)+" ván đã chấm · "+(profile.challenge_points||0)+" điểm giải thế";$("profileData").replaceChildren(p);if(profile.quality!=null){const q=document.createElement("p");q.textContent="Chất lượng nước đi · "+profile.quality+" / 100";$("profileData").append(q)}});$("refreshProfile").addEventListener("click",refreshProfile);
function openSetup(mode){
 if(!ready||busy)return;
 screen="setup";$("mode").value=mode;$("startType").value="normal";$("setupPanel").open=true;rulesUI();syncOdds();render();
}
$("menuMachine").addEventListener("click",()=>openSetup("machine"));
$("menuLocal").addEventListener("click",()=>openSetup("local"));
$("menuCovered").addEventListener("click",()=>openSetup("covered"));
$("menuQuick").addEventListener("click",()=>start({mode:"machine",side:prefs.side,level:prefs.level,rule:prefs.rule,control:prefs.control,startType:"normal"}));
$("menuContinue").addEventListener("click",()=>{if(busy||!snap())return;if(snap().status==="paused"&&(!attempt||attempt.phase==="active"&&attempt.mode==="self_solve")){
  void run(async()=>{const r=await host.command(snap(),"resume");requireReceipt(r);screen="game";await loadState();await playMachine();},{refresh:true});
 }else{screen="game";render();}
});
$("homeOpen").addEventListener("click",()=>void run(async()=>{
 if(screen==="game"&&snap()?.status==="active"){
  const r=await host.command(snap(),"pause");requireReceipt(r);await loadState();
 }
 editing=null;e.dt_setup_clear();review=null;e.dt_remote_review(-1);screen="menu";
},{refresh:true}));
$("materialsOpen").addEventListener("click",()=>{$("toolsPanel").open=!$("toolsPanel").open;if($("toolsPanel").open)$("toolsPanel").scrollIntoView({block:"nearest"});});
$("menuSaved").addEventListener("click",()=>{screen="saved";$("savedPanel").open=true;render();refreshSaved();});
$("menuProfile").addEventListener("click",()=>{screen="profile";$("profilePanel").open=true;render();refreshProfile();});
function sameKey(a,b){return a?.puzzle_id===b?.puzzle_id&&a?.catalog_version===b?.catalog_version;}
function renderCatalog(){
 const search=$("puzzleSearch").value.toLocaleLowerCase("vi").trim(),difficulty=$("puzzleDifficulty").value;
 const items=catalog.filter(p=>(!difficulty||p.difficulty===difficulty)&&(!search||(p.title+" "+p.provenance.source_ref).toLocaleLowerCase("vi").includes(search)));
 $("puzzleCount").textContent=items.length+" thế cờ";
 $("puzzleList").replaceChildren(...items.slice(0,catalogLimit).map(p=>{
  const button=makeButton(p.title+" · "+(labels[p.difficulty]||p.difficulty)+" · "+(p.goal==="draw"?"Hòa":"Đỏ thắng"),()=>void run(()=>startPuzzle(p.key)));
  button.disabled=p.verification!=="verified";return button;
 }));
 $("morePuzzles").hidden=items.length<=catalogLimit;
}
async function refreshCatalog(){
 catalog=await host.request({op:"puzzles"});catalogLimit=48;renderCatalog();
 const saved=await host.request({op:"attempts"});$("attemptList").replaceChildren(...saved.map(p=>makeButton((catalog.find(x=>sameKey(x.key,p.puzzle))?.title||p.puzzle.puzzle_id)+" · "+({active:"Đang giải",finished:"Kết thúc",submitted:"Đã nộp",cancelled:"Đã bỏ"}[p.phase]||p.phase),()=>void run(async()=>{await installAttempt(await host.request({op:"attempt",attempt_id:p.attempt_id}));}))));
 if(!saved.length)$("attemptList").textContent="Chưa có lượt giải lưu";
}
$("menuPuzzles").addEventListener("click",()=>{screen="puzzles";$("puzzlesPanel").open=true;render();void run(refreshCatalog);});
for(const id of ["puzzleSearch","puzzleDifficulty"])$(id).addEventListener(id==="puzzleSearch"?"input":"change",()=>{catalogLimit=48;renderCatalog()});
$("morePuzzles").addEventListener("click",()=>{catalogLimit+=48;renderCatalog();});
async function installAttempt(next){
 if(!next?.attempt_id||!next?.state)throw new Error("Host chưa có lượt giải");
 attempt=next;editing=null;study=null;review=null;covered=false;e.dt_setup_clear();sound.reset();
 $("puzzleResult").replaceChildren();$("studyResult").replaceChildren();
 screen="game";flipped=false;focus=85;e.dt_flip(0);match=null;
 setMatch(await host.state(next.state.match_id,false),false);
 $("gameActions").open=true;
 if(next.phase==="active"&&next.mode==="self_solve"&&snap().status==="active")await playMachine();
}
async function startPuzzle(key){
 const next=await host.request({op:"start_attempt",start:{v:1,puzzle:key,profile_id:"web-player",request_id:crypto.randomUUID()}});
 await installAttempt(next);
}
function showReport(report){
 if(!report)return false;
 const source=report.job?.source?.attempt;
 if(!attempt||source?.attempt_id!==attempt.attempt_id||source.attempt_rev!==attempt.attempt_rev||source.state.rev!==attempt.state.rev||!sameKey(source.puzzle,attempt.puzzle))throw new Error("Báo cáo khác lượt giải");
 const a=report.attempt_assessment,items=[];
 const heading=document.createElement("p");heading.textContent=report.status==="complete"?"Kết quả đánh giá":"Đánh giá chưa đầy đủ";items.push(heading);
 if(a){const text=document.createElement("p");text.textContent=({solved_verified:"Đã giải đúng",not_solved:"Chưa đạt mục tiêu",provisional:"Chưa xác minh",cancelled:"Đã hủy"}[a.status]||a.status)+(a.points!=null?" · "+a.points+" / "+a.max_points+" điểm":"");items.push(text);}
 const coverage=document.createElement("p");coverage.textContent="Đã đánh giá "+report.assessed_moves+" / "+report.eligible_moves+" nước";items.push(coverage);
 $("puzzleResult").replaceChildren(...items);return true;
}
async function fetchReport(){
 if(!attempt)return;
 const current=await host.request({op:"attempt_report",attempt_id:attempt.attempt_id});
 if(current&&showReport(current))return;
 $("puzzleResult").textContent="Đang chấm bằng engine thật…";
 const report=await host.request({op:"assess",attempt_id:attempt.attempt_id});
 if(!showReport(report))$("puzzleResult").textContent="Chưa có kết quả đánh giá.";
}
async function puzzleOp(action){
 if(!attempt)return;
 const result=await host.attemptCommand(attempt,action);requireReceipt(result.receipt);
 if(action.op==="retry"){await installAttempt(result.attempt);return;}
 attempt=result.attempt;await loadState();study=null;
 $("puzzleResult").replaceChildren();$("studyResult").replaceChildren();
}
$("puzzleSubmit").addEventListener("click",()=>{if(!attempt||attempt.mode!=="self_solve")return;
 if(attempt.phase==="active"&&!confirm("Nộp lượt giải hiện tại? Ván sẽ dừng để đánh giá."))return;
 void run(async()=>{if(attempt.phase==="active")await puzzleOp({op:"submit"});await fetchReport();},{refresh:true});
});
$("puzzleReport").addEventListener("click",()=>void run(fetchReport));
$("puzzleRetry").addEventListener("click",()=>{if(confirm("Tạo lượt giải mới của thế này?"))void run(()=>puzzleOp({op:"retry"}),{refresh:true});});
$("puzzleCancel").addEventListener("click",()=>{if(confirm("Bỏ lượt giải hiện tại?"))void run(()=>puzzleOp({op:"cancel"}),{refresh:true});});
$("puzzleReveal").addEventListener("click",()=>{if(!attempt||!confirm("Xem lời giải sẽ được ghi nhận vĩnh viễn cho thế này, không còn là giải độc lập. Tiếp tục?"))return;
 void run(async()=>{await puzzleOp({op:"reveal_solution"});const solution=await host.request({op:"study",attempt_id:attempt.attempt_id});
  const view=solution.view;if(!view||view.attempt_id!==attempt.attempt_id||view.attempt_rev!==attempt.attempt_rev||!sameKey(view.puzzle,attempt.puzzle))throw new Error("Lời giải không khớp lượt");
  study=solution;
  $("studyResult").replaceChildren(...view.lines.map((line,i)=>{const p=document.createElement("p");p.textContent=(i<solution.book_lines?"Biến trong sách":"Biến chứng minh")+" · "+line.moves.join(" – ")+" · "+line.explanation;return p;}));
 },{refresh:true});
});
function setReview(ply){
 if(busy||editing||!snap()||machineTurn())return;
 if(e.dt_remote_review(ply)!==1)return;
 review=ply<0?null:ply;render();
}
$("reviewBack").addEventListener("click",()=>setReview(Math.max(0,(review??snap().ply)-1)));
$("reviewForward").addEventListener("click",()=>setReview(Math.min(snap().ply,(review??snap().ply)+1)));
$("reviewLive").addEventListener("click",()=>setReview(-1));
new ResizeObserver(render).observe(wrap);
try{
 e=await openEngine();sound=new SoundDesk(e,prefs,save,$("voiceStatus"));applySetup(prefs);$("boardMaterial").value=prefs.board;$("pieceMaterial").value=prefs.piece;e.dt_materials(prefs.board,prefs.piece);theme();
 $("cueVolume").value=prefs.cueVolume;$("cueLevel").textContent=prefs.cueVolume+"%";$("voiceVolume").value=prefs.voiceVolume;$("voiceLevel").textContent=prefs.voiceVolume+"%";$("voiceEnabled").checked=prefs.voiceEnabled;
 await host.connect();ready=true;$("loading").hidden=true;$("toolsPanel").open=false;$("audioPanel").open=false;$("journalPanel").open=false;render();
 if(matchMedia("(max-width:900px)").matches)$("journalPanel").open=false;
 // Poll authoritative clocks; never decrement a private local clock or infer legal moves.
 setInterval(()=>{if(ready&&!busy&&snap()?.status==="active"&&match.clock)void run(loadState)},1000);
}catch(err){$("status").textContent="Không kết nối được Host";$("hint").textContent=String(err.message||err);}
