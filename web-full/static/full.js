import {openEngine} from "./wasi.js";
import {BevyBoard,packProjection} from "./bevy-board.mjs";
import {LocalGame,canPlayLocal} from "./local-game.mjs";
import {SoundDesk} from "./audio.js";
import {createResultSeal,resultInfo} from "./result.mjs";
import {formatJournal,formatLocalJournal} from "./journal.mjs";
import {HostTransportError,NativeHostClient,projectSnapshot,coordinate} from "./client.mjs";
import {eligibleContribution,contributionPayload} from "./contribution.mjs";
import {contributionResult,declaredActors,withConsentV2} from "./consent.mjs";
const $=id=>document.getElementById(id),board=$("board"),wrap=$("boardWrap"),ctx=board.getContext("2d",{alpha:true,willReadFrequently:true});
const host=new NativeHostClient(),localGame=new LocalGame();
let latestLocal=null,localThinking=false,localInterrupted=false,hostConnectTask=null;
const isLocal=()=>match?.source==="local_device_unverified";
const nativeRequest=host.request.bind(host);
// Static shell and local games never open a server session; only explicit Host actions do.
async function ensureHost(){if(host.connected)return;hostConnectTask??=host.connect().then(c=>{publicIntake=c.public_intake===true;}).finally(()=>{hostConnectTask=null});await hostConnectTask;}
host.request=async value=>{if(String(value?.match_id||"").startsWith("local-"))throw Error("Không gửi ván trên thiết bị lên Host.");await ensureHost();return nativeRequest(value)};
// No local match identifier may ever enter the server transport from this client.
const nativePost=host.post.bind(host);host.post=async(path,payload)=>{if(path==="/api/host"&&String(payload?.match_id||"").startsWith("local-"))throw Error("Không gửi ván trên thiết bị lên Host.");return nativePost(path,payload)};
const resultSeal=createResultSeal($);let freshResultKey=null;
function setHint(text){$("hint").textContent=text;$("hint").hidden=!text}
const RULES=["casual-v1","wxf-2018","cxa-2020"],LEVELS=["easy","medium","hard","master"];
const labels={active:"Đến lượt",paused:"Đã tạm dừng",finished:"Ván đã kết thúc",red:"Đỏ",black:"Xanh",draw:"Hòa",casual:"Phổ thông",easy:"Dễ",medium:"Vừa",hard:"Khó",auto:"Thích nghi",master:"Kỳ Tiên",beginner:"Đang làm quen"};
let e,sound,match=null,covered=false,flipped=false,busy=false,ready=false,focus=85,pointer=null,profile=null,review=null,editing=null,screen="menu",attempt=null,catalog=[],catalogLimit=48,study=null,studyLine=null,studyPly=0;
let journalKey=null,lastFocusedScreen=null,publicIntake=false,initialised=false,connecting=false,notice=null,clockPollStarted=false,pollTask=null,pollFailures=0;
function showNotice(text,retry=false,expired=false){
 notice=text?{text,retry,expired}:null;
 $("connectionNotice").hidden=!notice;$("connectionStatus").textContent=text||"";
 $("connectionRetry").hidden=!notice?.retry;$("connectionRetry").disabled=connecting;
 $("connectionRetry").textContent=expired?"Tải lại trang":"Thử kết nối lại";
}
function connectionMessage(err){
 if(err.outdated)return err.message;
 if(!(err instanceof HostTransportError))return "Chưa mở được kỳ đài. Kiểm tra kết nối rồi thử lại.";
 if(err.status===401)return "Phiên khách đã hết hạn hoặc không còn khả dụng. Tải lại trang chỉ khi muốn mở phiên mới; ván lưu thuộc phiên cũ.";
 if(err.status===429)return "Kỳ đài nhận quá nhiều yêu cầu. Chờ một lát rồi thử kết nối lại.";
 if(["capacity_busy","session_capacity","host_busy"].includes(err.code))return "Kỳ đài đang bận, chưa thể nhận yêu cầu. Chờ một lát rồi thử kết nối lại.";
 return "Mất kết nối với kỳ đài. Thử kết nối lại để kiểm tra trạng thái ván; không tự gửi lại nước vừa đi.";
}
function connectionFailure(err){
 ready=!!(initialised&&(!match||isLocal()));pointer=null;
 showNotice(connectionMessage(err),!err.outdated,err instanceof HostTransportError&&err.status===401);
 $("menuStatus").textContent=err.outdated?"Trình duyệt quá cũ.":"Chưa kết nối được kỳ đài.";
}

const contributions=new Map();let contributionKey=null;
let prefs={side:"red",level:"0",rule:"0",control:"none",execution:"device",board:0,piece:0,day:false,renderer:"light",cueVolume:70,voiceVolume:70,voiceEnabled:true,musicEnabled:true,musicVolume:35};
try{prefs={...prefs,...JSON.parse(localStorage.getItem("dt-full-prefs")||"{}")}}catch{}
const save=()=>{try{localStorage.setItem("dt-full-prefs",JSON.stringify(prefs))}catch{}};
let bevyMotion=-1,boardGeoKey=null;
function boardMotion(ms){bevyMotion=ms;e.dt_motion_ms(ms)}
function paintMaterialSurface(canvas,w,h,compact,material){
 if(!e||typeof e.dt_material_frame!=="function")return false;
 const p=e.dt_material_frame(w,h,compact,material);if(!p)return false;
 if(canvas.width!==w)canvas.width=w;if(canvas.height!==h)canvas.height=h;
 // Exactly the legacy Canvas::rgba/putImageData boundary: this is a retained
 // DOM background canvas, NOT a second sRGB/premultiply decode into GPU.
 // No pieces, game state or identities are accepted by this export.
 // CPU-generated pixels stay in a CPU-backed canvas. Avoid a shared GPU
 // Canvas2D finalize fence when the optional WebGL/WebGPU surface is present.
 canvas.getContext("2d",{alpha:true,willReadFrequently:true}).putImageData(new ImageData(new Uint8ClampedArray(e.memory.buffer,p,w*h*4),w,h),0,0);
 return true;
}
const bevyBoard=new BevyBoard({wrap,board,paintMaterialSurface,status:$("rendererStatus"),onChange:()=>paintBoard(),onFailure:()=>{prefs.renderer="light";save();$("rendererChoice").value="light";}});
$("rendererBox").hidden=!bevyBoard.available;$("rendererStatus").hidden=!bevyBoard.available;
$("rendererChoice").value=prefs.renderer==="bevy"&&bevyBoard.available?"bevy":"light";
$("rendererChoice").addEventListener("change",()=>{prefs.renderer=$("rendererChoice").value==="bevy"?"bevy":"light";save();if(prefs.renderer==="light")bevyBoard.disable();else if(screen==="game")bevyBoard.request(true);paintBoard()});
const snap=()=>match?.snapshot;
const machine=()=>match?.engine;
const machineTurn=()=>snap()?.status==="active"&&machine()?.side===snap()?.turn;
// Match Host's rule: only distinct seats in a timed tournament game
// must keep their clock running. Local same-seat/untimed/Casual still pause.
const pauseBlocked=()=>snap()?.status==="active"&&!!match?.clock&&["wxf-2018","cxa-2020"].includes(snap().ruleset)&&match.setup.red!==match.setup.black;
const tournamentPauseNote="Luật thi đấu không cho tự tạm dừng. Hãy kết thúc ván trước khi về Menu chính hoặc mở ván khác.";
const statusText=()=>studyLine!==null?"Học lời giải · Chỉ xem":editing?"Bày bàn chấp · Chưa tạo ván":review!==null?"Xem lại · "+review+"/"+snap().ply+" nước":!snap()?"Chọn lối chơi":snap().status==="finished"?(snap().winner==="draw"?"Hòa cờ":labels[snap().winner]+" thắng"):snap().status==="paused"?"Đã tạm dừng":busy&&machineTurn()?"Máy đang nghĩ…":labels[snap().turn]+" đến lượt"+(snap().check?" · Chiếu tướng!":"");
function enable(id,allowed){$(id).disabled=!allowed}
function clock(ms){if(ms==null)return "—";const s=Math.ceil(Math.max(0,ms)/1000);return Math.floor(s/60)+":"+String(s%60).padStart(2,"0")}
function rulesUI(){
 const mode=$("mode").value,cov=mode==="covered",vsMachine=mode==="machine"||cov&&$("coveredOpponent").value==="machine";
 $("coveredOpponentField").hidden=!cov;$("machineChoices").hidden=!vsMachine;$("startField").hidden=cov;
 enable("side",vsMachine);enable("level",vsMachine);enable("rule",!cov);enable("startType",!cov);
 $("rule").hidden=cov;$("coveredRuleText").hidden=!cov;
 $("ruleHelp").href="./rules.html#"+(cov?"co-up-v1":RULES[Number($("rule").value)]||"casual-v1");
 $("levelNote").hidden=!vsMachine||$("level").value!=="3";
 $("fenLabel").hidden=cov||$("startType").value!=="fen";
 const eligible=canPlayLocal({mode,rule:$("rule").value,control:$("control").value,execution:$("execution").value,startType:$("startType").value,level:$("level").value,side:$("side").value});
 const ex=$("execution");if(!eligible){ex.value="host";ex.dataset.forced="true";}else if(ex.dataset.forced==="true"){ex.value=prefs.execution==="host"?"host":"device";delete ex.dataset.forced;}
 ex.querySelector('option[value="device"]').disabled=!eligible;ex.disabled=!eligible;$("executionField").hidden=!eligible;
 $("executionNote").textContent=eligible&&ex.value==="device"?"Trên thiết bị · Ván lưu trong trình duyệt, không xếp hạng.":"Trên máy chủ · Cần kết nối mạng, ván lưu riêng theo phiên.";
 $("advancedSummary").textContent=(cov?"Luật cờ úp":(["Phổ thông","WXF 2018","CXA 2020"][+$("rule").value]||"Phổ thông"))+(cov?"":" · "+({normal:"Khai cuộc chuẩn",piece_odds:"Chấp quân",move_odds:"Chấp nước",fen:"Thế tự chọn"}[$("startType").value]||"Khai cuộc chuẩn"));
 $("setupSummary").textContent=cov?"Cờ úp · "+(vsMachine?"Đấu máy":"Đấu tại chỗ"):vsMachine?"Đấu máy":"Đấu tại chỗ";
}
function paintBoard(){
 if(!e||!(screen==="game"||screen==="setup"&&editing)){bevyBoard.suspend();return;}
 const r=bevyBoard.layoutRect(),dpr=Math.min(devicePixelRatio||1,1.7),w=Math.max(160,Math.min(1440,Math.round(r.width*dpr))),h=Math.max(160,Math.min(1440,Math.round(r.height*dpr))),compact=r.width<420;
 if(board.width!==w||board.height!==h){board.width=w;board.height=h}
 e.dt_compact_touch(+compact);
 // Keep the existing Rust hit geometry even when RGB presentation is
 // delegated to Bevy; its checked camera matches this exact projection.
 const geoKey=[w,h,compact,flipped].join(":");
 const supported=screen==="game"&&!localThinking&&!editing&&review===null&&studyLine===null&&!!snap()&&prefs.renderer==="bevy"&&bevyBoard.available&&!bevyBoard.dead;
 if(supported&&!bevyBoard.desired)bevyBoard.request(true);
 const projection=supported?packProjection({e,snapshot:snap(),covered,w,h,compact,flipped,prefs,focus:document.activeElement===board?focus:-1,motion:bevyMotion}):null;
 const gpu=bevyBoard.sync(projection);
 if(gpu&&geoKey===boardGeoKey)return;
 const p=e.dt_render(w,h);if(!p)return;
 boardGeoKey=geoKey;ctx.putImageData(new ImageData(new Uint8ClampedArray(e.memory.buffer,p,w*h*4),w,h),0,0)
}
function syncMusicScene(){
 const scene=screen==="menu"||screen==="saved"||screen==="profile"?"lobby":screen==="puzzles"||attempt?"puzzle":covered?"co_up":"battle";
 sound?.music.setScene(scene);
}
function quickConfig(){
 const c={mode:"machine",side:prefs.side,level:prefs.level,rule:prefs.rule,control:prefs.control,startType:"normal"};
 c.execution=canPlayLocal(c)&&prefs.execution!=="host"?"device":"host";return c;
}
function quickDetail(c){
 const [base,increment]=c.control.split("+").map(Number);
 const time=c.control==="none"?"Không giờ":base/60+" phút + "+increment+" giây";
 return [labels[c.level==="auto"?"auto":LEVELS[+c.level]],labels[c.side],...(String(c.rule)!=="0"?[["Phổ thông","WXF 2018","CXA 2020"][+c.rule]]:[]),time,c.execution==="device"?"Thiết bị":"Máy chủ"].join(" · ");
}
function render(paint=true){
 if(!e)return;
 syncMusicScene();
 document.documentElement.dataset.dtScreen=screen;
 $("mainMenu").hidden=screen!=="menu";$("gameShell").hidden=screen==="menu";$("gameShell").dataset.screen=screen;$("gameShell").dataset.editing=String(!!editing);
 $("homeOpen").hidden=screen==="menu";enable("materialsOpen",!busy);$("audioOpen").hidden=screen!=="game";
 for(const id of ["menuQuick","menuMachine","menuLocal","menuCovered","menuPuzzles","menuSaved","menuProfile"])enable(id,ready&&!busy);
 // Only a verified, playable current snapshot earns the primary resume
 // action. A cold journal's phase does not certify a live rules position.
 const current=snap(),hasSaved=!!(current||latestLocal);
 const hasResume=!!(current&&!match?.local_read_only&&["active","paused"].includes(current.status)&&(!attempt||attempt.mode==="self_solve"&&attempt.phase==="active"));
 const detail=current?[(covered?"Cờ úp":attempt?"Cờ thế":machine()?"Đấu máy":"Đấu tại chỗ"),current.ply+" nước",isLocal()?"Thiết bị":"Máy chủ"].join(" · "):latestLocal?["Đấu máy",latestLocal.moves.length+" nước","Thiết bị"].join(" · "):"";
 $("menuContinue").hidden=!hasResume;enable("menuContinue",ready&&!busy&&hasResume);
 $("menuContinueTitle").textContent=attempt?"Tiếp tục giải thế":"Tiếp tục ván đang chơi";
 $("menuContinueDetail").textContent=detail;
 $("menuReview").hidden=!hasSaved||hasResume;enable("menuReview",ready&&!busy&&hasSaved&&!hasResume);
 $("menuReviewTitle").textContent=current?(attempt?"Xem lượt giải":match?.local_read_only?"Xem ván bản máy cũ":"Xem ván vừa chơi"):latestLocal?.phase==="resigned"?"Xem ván đã lưu":"Mở ván đã lưu";
 $("menuReviewDetail").textContent=detail;
 $("mainMenu").classList.toggle("has-resume",hasResume);
 $("menuQuick").classList.toggle("cino-piece-key",!hasResume);
 $("menuQuick").classList.toggle("cino-piece-off",hasResume);
 $("menuQuickTitle").textContent=hasResume?"Ván mới · Chơi nhanh":"Chơi nhanh";
 $("menuQuickDetail").textContent=quickDetail(quickConfig());
 enable("menuAudio",ready&&!busy);
 if(screen==="menu")$("menuStatus").textContent=ready?"":notice?"Chưa kết nối được kỳ đài.":"Đang mở kỳ đài…";
 if(paint)paintBoard();
 const s=snap(),active=s?.status==="active",paused=s?.status==="paused",inplay=active||paused;
 const resultLive=screen==="game"&&!editing&&review===null&&studyLine===null&&s?.status==="finished";
 const outcome=resultLive?resultInfo(s.winner,s.reason,attempt?null:machine()?.side):null;
 const resultKey=outcome?s.match_id+":"+s.rev:null;
 $("status").textContent=outcome?.title||statusText();
 $("localBadge").hidden=screen!=="game"||!isLocal();$("localBadge").textContent=match?.local_read_only?"Trên thiết bị · Bản máy cũ, chỉ xem và xuất":"Trên thiết bị · Không xếp hạng · Không gửi kỳ phổ";
 $("localEngineStop").hidden=!isLocal()||!localThinking;enable("localEngineStop",localThinking);
 $("localEngineRetry").hidden=!isLocal()||!localInterrupted||!machineTurn();enable("localEngineRetry",!busy&&localInterrupted&&machineTurn());
 resultSeal.update(outcome,resultKey,{show:!busy,animate:freshResultKey===resultKey});
 if(outcome&&!busy)freshResultKey=null;
 $("redClock").textContent=clock(match?.clock?.red_ms);$("blackClock").textContent=clock(match?.clock?.black_ms);
 $("redPlayer").classList.toggle("active",active&&s.turn==="red");$("blackPlayer").classList.toggle("active",active&&s.turn==="black");
 $("redName").textContent=machine()?.side==="red"?"Máy":machine()?"Bạn":"Người chơi";
 $("blackName").textContent=machine()?.side==="black"?"Máy":machine()?"Bạn":"Người chơi";
 $("redCaptured").textContent="Đỏ ăn: "+(editing?0:e.dt_capture_count(0));$("blackCaptured").textContent="Xanh ăn: "+(editing?0:e.dt_capture_count(1));
 $("plyLabel").textContent=(s?.ply||0)+" nước";
 let hint=!ready&&notice?.retry?"Tạm dừng thao tác, thử kết nối lại để đồng bộ ván.":studyLine!==null?"Biến học riêng. Không đổi nước đi, điểm hay đồng hồ của lượt giải.":editing==="piece_odds"?"Chạm trực tiếp quân của bên chấp để bỏ hoặc đặt lại.":editing==="move_odds"?"Chọn 2–3 nước Đỏ, khác quân, không bắt quân, không qua sông.":review!==null?"Chỉ xem lịch sử. Đồng hồ là thời gian ván thật.":!s?"Bắt đầu ván hoặc mở lại ván đã lưu.":paused?"Tiếp tục để chơi.":busy?(isLocal()?"Đang xử lý trên thiết bị…":"Đang xử lý trên Host…"):machineTurn()?"Máy đang tìm nước hợp lệ.":"";
 setHint(hint);
 const available=ready&&!busy;enable("homeOpen",available);
 const reviewable=!!s&&s.status==="finished"&&!covered&&!attempt&&!isLocal();
 renderContribution(available);
 $("gameAnalysis").hidden=!reviewable;enable("gameReport",available&&reviewable);
 if(machine()){$("analysisSide").value=machine().side==="red"?"black":"red";enable("analysisSide",false)}else enable("analysisSide",available);

 const exportable=screen==="game"&&(s?.status==="finished"||isLocal()&&match?.local_read_only)&&!attempt&&review===null&&studyLine===null;
 $("exportJournal").hidden=!exportable;$("exportJournal").textContent=isLocal()&&match?.local_read_only&&s?.status!=="finished"?"Xuất kỳ phổ bản cũ":"Xuất kỳ phổ";$("undo").hidden=exportable;enable("exportJournal",available&&exportable);
 const gameplay=available&&!match?.local_read_only&&!editing&&review===null&&studyLine===null&&(!attempt||attempt.mode==="self_solve"&&attempt.phase==="active");
 $("actionRail").hidden=review!==null||studyLine!==null;
 $("reviewRail").hidden=review===null||studyLine!==null;
 $("studyControls").hidden=studyLine===null;enable("studyBack",available&&studyLine!==null&&studyPly>0);enable("studyNext",available&&studyLine!==null&&studyPly<study.view.lines[studyLine].moves.length);enable("studyClose",available&&studyLine!==null);
 for(const id of ["new","refreshSaved","refreshProfile"])enable(id,available&&studyLine===null);
 if(editing){
  const count=e.dt_setup_count();$("oddsSummary").textContent=(editing==="piece_odds"?"Đã bỏ "+count+" quân":"Đã chọn "+count+" nước (2–3)");
  enable("new",available&&(editing==="piece_odds"?count>0:count>=2));
 }
 enable("flip",ready);enable("undo",gameplay&&active&&!covered&&!machineTurn()&&match.setup.allow_undo&&s.ply>(machine()?.side==="red"?1:0));
 enable("pause",gameplay&&inplay&&!pauseBlocked());$("pause").textContent=paused?"Tiếp tục":"Tạm dừng";
 $("pauseRestriction").hidden=!pauseBlocked();
 enable("offer",gameplay&&active&&!attempt&&!covered&&!match?.draw_offer&&!machineTurn()&&!isLocal());$("offer").hidden=isLocal();
 enable("resign",gameplay&&active&&!attempt&&!machineTurn());
 enable("requestHint",gameplay&&active&&!covered&&!machineTurn());
 const offer=!attempt&&!!match?.draw_offer;for(const id of ["accept","decline"]){$(id).hidden=!offer;enable(id,gameplay&&active&&!machineTurn())}
 if(offer&&review===null&&!editing)setHint(labels[match.draw_offer.offered_by]+" đề nghị hòa.");
 $("reviewPosition").textContent=review===null?"Ván thật":"Nước "+review+" / "+s.ply;
 enable("reviewOpen",available&&studyLine===null&&!editing&&!!s&&s.ply>0&&!machineTurn());
 enable("reviewBack",available&&studyLine===null&&!editing&&!!s&&(review??s.ply)>0&&!machineTurn());
 enable("reviewForward",available&&studyLine===null&&review!==null&&review<s.ply);
 enable("reviewLive",available&&studyLine===null&&review!==null);
 $("puzzleActions").hidden=!attempt;
 if(attempt){
  $("attemptStatus").textContent=(catalog.find(p=>sameKey(p.key,attempt.puzzle))?.title||attempt.puzzle.puzzle_id)+" · "+(attempt.goal==="draw"?"Mục tiêu hòa":"Mục tiêu Đỏ thắng")+" · "+(attempt.solution_seen?"Đã xem lời giải":attempt.phase==="active"?"Đang tự giải":({submitted:"Đã nộp",finished:"Đã kết thúc",cancelled:"Đã bỏ"}[attempt.phase]||attempt.phase));
  enable("puzzleSubmit",available&&studyLine===null&&review===null&&attempt.mode==="self_solve"&&["active","finished"].includes(attempt.phase));
  enable("puzzleReveal",available&&studyLine===null&&review===null&&attempt.phase!=="cancelled");
  enable("puzzleRetry",available&&studyLine===null);enable("puzzleCancel",available&&studyLine===null&&review===null&&["active","submitted"].includes(attempt.phase));
  enable("puzzleReport",available&&studyLine===null&&attempt.mode==="self_solve"&&["submitted","finished"].includes(attempt.phase));
  $("puzzleSubmit").textContent=attempt.phase==="finished"?"Chấm điểm":"Nộp thế";
 }
 // Only the authenticated human capturer may see the identity of a dark
 // piece they already captured. The physical tray remains sealed. Never
 // show a machine capture, or events beyond the historical review point.
 const privatePieces=screen==="game"&&!editing&&covered&&machine()&&["red","black"].includes(s?.viewer)
  ?s.plies.slice(0,review??s.ply).flatMap((p,i)=>i%2===(s.viewer==="red"?0:1)&&p.captured?.was_dark&&p.captured.piece
   ?[["","Tướng","Sĩ","Tượng","Mã","Xe","Pháo","Tốt"][Math.abs(p.captured.piece)]]:[]):[];
 $("privateCaptures").hidden=!privatePieces.length;
 $("privateCaptures").textContent=privatePieces.length?"Quân úp bạn đã bắt (chỉ bạn thấy): "+privatePieces.join(", "):"";
 // Retain journal rows while selecting, resizing or changing materials;
 // only confirmed move history (including undo/reopen) invalidates them.
 const moves=s?.history||s?.plies?.map(x=>x.move)||[],tail=moves.slice(-60);
 const nextJournalKey=JSON.stringify([moves.length,tail]);
 if(journalKey!==nextJournalKey){
  journalKey=nextJournalKey;
  const history=$("history");history.replaceChildren();
  if(!moves.length){const li=document.createElement("li");li.textContent="Chưa có nước đi";history.append(li)}
  for(const [i,move] of tail.entries()){const li=document.createElement("li");li.value=Math.max(0,moves.length-60)+i+1;li.textContent=move.slice(0,2)+" → "+move.slice(2);history.append(li)}
 }
 // Focus moves only after a destination is ready, never on clock polls.
 if(available&&lastFocusedScreen!==screen){
  lastFocusedScreen=screen;
  const id={menu:"menuTitle",setup:"setupHeading",puzzles:"puzzlesHeading",saved:"savedHeading",profile:"profileHeading",game:"board"}[screen];
  if(id)$(id).focus?.();
 }

}
function contributorActors(){return declaredActors(machine()?"machine":"local",machine()?(machine().side==="red"?"black":"red"):null,$("contributionRedActor").value,$("contributionBlackActor").value)}
function renderContribution(available){
 const s=snap(),eligible=!isLocal()&&publicIntake&&screen==="game"&&!editing&&studyLine===null&&eligibleContribution(match,{covered,puzzle:!!attempt});
 $("contributionPanel").hidden=!eligible;
 if(!eligible)return;
 const key=s.match_id+":"+s.rev;
 if(contributionKey!==key){
  contributionKey=key;
  for(const id of ["contributionToggle","contributionRed","contributionBlack"])$(id).checked=false;
  $("contributionRedActor").value="";$("contributionBlackActor").value="";
 }
 const rec=contributions.get(key);
 $("contributionForm").hidden=!rec?.payload||rec?.done;
 $("contributionPrepare").hidden=!!rec?.payload||!!rec?.done;
 $("contributionPrepare").disabled=!available;
 $("contributionBoth").hidden=!!machine();
 $("contributionRedActorLabel").hidden=machine()?.side==="red";$("contributionBlackActorLabel").hidden=machine()?.side==="black";
 for(const id of ["contributionRedActor","contributionBlackActor"])$(id).disabled=!available||!!rec?.final;
 const actors=contributorActors();
 if(rec?.payload)$("contributionPreview").textContent=rec.final?JSON.stringify(rec.final,null,2):actors?JSON.stringify(withConsentV2(rec.payload,actors),null,2):"Chọn nguồn nước đi để xem đúng dữ liệu sẽ gửi.";
 $("contributionStatus").textContent=rec?.message||"";
 $("contributionSend").disabled=!available||!rec?.payload||!!rec?.done||!(rec?.final||contributorActors())||!$("contributionToggle").checked||(!machine()&&(!$("contributionRed").checked||!$("contributionBlack").checked));
 $("contributionDecline").disabled=!available;
}
for(const id of ["contributionToggle","contributionRed","contributionBlack","contributionRedActor","contributionBlackActor"])$(id).addEventListener("change",()=>renderContribution(ready&&!busy));
$("contributionPrepare").addEventListener("click",()=>void run(async()=>{
 if(isLocal()||!publicIntake||!eligibleContribution(match,{covered,puzzle:!!attempt}))return;
 const state=match, key=contributionKey;
 try{
  const events=await host.request({op:"history",match_id:state.snapshot.match_id});
  const build=await(await fetch("./build.json")).json();
  const payload=contributionPayload(state,events,build,{covered,puzzle:!!attempt});
  if(contributionKey!==key||snap()?.rev!==state.snapshot.rev)return;
  contributions.set(key,{payload,done:false});
 }catch{contributions.set(key,{message:"Chưa tạo được kỳ phổ hợp lệ. Không có dữ liệu gửi đi.",done:false})}
}));
$("contributionDecline").addEventListener("click",()=>{
 if(busy||!contributionKey)return;
 contributions.set(contributionKey,{done:true,message:"Không đóng góp ván này."});render();
});
$("contributionSend").addEventListener("click",()=>void run(async()=>{
 const key=contributionKey,rec=contributions.get(key);
 if(isLocal()||!publicIntake||!eligibleContribution(match,{covered,puzzle:!!attempt})||key!==snap().match_id+":"+snap().rev||!rec?.payload||rec.done||!(rec.final||contributorActors())||
  !$("contributionToggle").checked||(!machine()&&(!$("contributionRed").checked||!$("contributionBlack").checked)))return;
 rec.final??=withConsentV2(rec.payload,contributorActors());
 rec.receipt??=[...crypto.getRandomValues(new Uint8Array(16))].map(b=>b.toString(16).padStart(2,"0")).join("");
 try {
  // Cookie explicitly omitted: #39 receives only the previewed projection
  // and the voluntary receipt key, not the native Host guest token.
  const response=await fetch("/api/v1/submissions",{method:"POST",credentials:"omit",headers:{"Content-Type":"application/json","Idempotency-Key":rec.receipt},body:JSON.stringify(rec.final),signal:AbortSignal.timeout(15000)});
  const result=await contributionResult(response,rec.receipt);rec.done=result.done;rec.message=result.message;
 }catch{rec.message="Chưa xác nhận được kết quả gửi. Thử lại cùng mã nếu ván đã được lưu.";}
}));
function setMatch(next,cov=covered,before=null,clockOnly=false){
 if(isLocal()){localGame.invalidate();localInterrupted=false;}
 if(next?.source==="local_device_unverified")throw Error("Ván cục bộ không phải trả lời Host.");
 if(!next?.snapshot)throw new Error("Host chưa trả trạng thái ván");
 let viewer="public";
 if(cov){
  const side=next.engine?.side;
  if(next.engine&&!["red","black"].includes(side))throw new Error("Ghế máy Cờ úp không hợp lệ");
  viewer=side==="red"?"black":side==="black"?"red":"public";
  if(next.snapshot.viewer!==viewer||next.setup?.red!==(side==="red"?"cino-engine":"web-player")||next.setup?.black!==(side==="black"?"cino-engine":"web-player"))
   throw new Error("Host trả sai góc nhìn Cờ úp");
 }
 const old=snap(),s=next.snapshot;
 if(old&&old.match_id===s.match_id&&old.status!=="finished"&&s.status==="finished")freshResultKey=s.match_id+":"+s.rev;
 if(old&&old.match_id===s.match_id&&covered===cov&&cov&&old.viewer!==s.viewer)throw new Error("Host đổi góc nhìn giữa ván");
 const changed=!old||old.match_id!==s.match_id||cov!==covered||old.rev!==s.rev;
 if(!old||old.match_id!==s.match_id||cov!==covered){review=null;$("gameResult").replaceChildren();projectSnapshot(e,s,viewer);}
 else if(old.rev!==s.rev){
  if(s.rev<old.rev)throw new Error("Trạng thái Host cũ");
  projectSnapshot(e,s,viewer);
  if(review!==null){review=Math.min(review,s.ply);e.dt_remote_review(review);}
 }
 match=next;covered=cov;
 // After an acknowledged move the first paint is the origin pose, never
 // the final position followed by a visible jump back to the origin.
 if(changed)boardMotion(canAnimate(before,s)?0:-1);
 render(!clockOnly||changed);
}
function setLocalMatch(next,before=null){
 // WASM rules supplied the local projection; no server receipt is synthesized.
 if(next?.source!=="local_device_unverified"||next.verified_by_host!==false||!next.snapshot.match_id.startsWith("local-"))throw Error("Ván trên thiết bị không hợp lệ.");
 const old=snap(),s=next.snapshot;
 if(old?.match_id===s.match_id&&old.status!=="finished"&&s.status==="finished")freshResultKey=s.match_id+":"+s.rev;
 projectSnapshot(e,s);match=next;covered=false;review=null;latestLocal=localGame.record;
 boardMotion(canAnimate(before,s)?0:-1);render();
}
async function loadState(before=null,clockOnly=false){
 if(isLocal()){setLocalMatch(await localGame.load(snap().match_id),before);return;}
 if(attempt){const fresh=await host.request({op:"attempt",attempt_id:attempt.attempt_id});if(fresh.attempt_rev<attempt.attempt_rev)throw new Error("Lượt giải cũ");attempt=fresh;}
 if(snap())setMatch(await host.state(snap().match_id,covered),covered,before,clockOnly);
}
// A poll never owns the UI busy flag. The one outstanding read must finish
// before a player action uses Host, because the native worker is single-flight.
// Queue the action, not a second Host request; a late snapshot cannot overwrite
// a newer mutation or newly opened game.
function pollState(){
 if(isLocal()||pollTask||busy||!ready||document.hidden||snap()?.status!=="active"||!match.clock)return;
 pollTask=(async()=>{
  try{await loadState(null,true);pollFailures=0;}
  catch(err){
   // A transient idle poll does not steal selection or flash the hint.
   // Report a persistent outage, but let an already queued player action
   // determine its own result instead of discarding the user's tap.
   if(err instanceof HostTransportError&&err.retryable){
    pollFailures++;
    if(!busy&&(err.status===401||pollFailures>=3)){connectionFailure(err);render();}
   }else pollFailures=0;
  }
 })().finally(()=>{pollTask=null;});
}
const stateKey=()=>JSON.stringify([snap()?.match_id,snap()?.rev,attempt?.attempt_id,attempt?.attempt_rev]);
async function run(fn,{refresh=false,stable=refresh}={}){
 if(busy||!ready)return;
 const expected=stateKey(),pending=pollTask;
 showNotice(null);busy=true;render();
 try{
  if(pending)await pending;
  if(!ready)return;
  // A player action was chosen against the displayed board, not an unseen
  // revision that arrived while waiting. Never rebase a mutation silently.
  if(stable&&expected!==stateKey())throw new Error("Ván vừa thay đổi. Kiểm tra bàn cờ rồi thao tác lại.");
  await fn();pollFailures=0;
 }
 catch(err){
  if(err instanceof HostTransportError&&err.retryable)connectionFailure(err);
  else{
   if(refresh)try{await loadState()}catch(next){if(next instanceof HostTransportError&&next.retryable)connectionFailure(next);}
   if(ready)showNotice("Không thực hiện: "+String(err.message||err));
  }
 }finally{busy=false;render();}
}
function canAnimate(before,s=snap()){
 return !!before&&!!s&&s.ply===before.ply+1&&s.match_id===before.match_id&&review===null&&
  typeof requestAnimationFrame==="function"&&!document.hidden&&!matchMedia("(prefers-reduced-motion: reduce)").matches;
}
async function motion(before){
 if(!canAnimate(before)){boardMotion(-1);return;}
 const duration=e.dt_motion_duration();
 // setMatch has already prepared/painted the origin pose. Start the
 // visual clock on the first display callback, not during preparation.
 await new Promise(resolve=>{
  let start,done=false,raf;
  const finish=()=>{if(done)return;done=true;clearTimeout(timer);if(typeof cancelAnimationFrame==="function"&&raf!=null)cancelAnimationFrame(raf);resolve()};
  const timer=setTimeout(finish,duration+160);
  const frame=t=>{
   if(done)return;
   if(start===undefined){start=t;raf=requestAnimationFrame(frame);return;}
   const elapsed=t-start;
   if(elapsed>=duration||document.hidden){finish();return;}
   boardMotion(elapsed);paintBoard();raf=requestAnimationFrame(frame);
  };
  raf=requestAnimationFrame(frame);
 });
 boardMotion(-1);paintBoard();
}
function commitCue(before){
 const s=snap();if(!s||s.ply<=before.ply||s.match_id!==before.match_id)return;
 if(s.status==="finished"){
  const draw=!s.winner||s.winner==="draw",eng=machine()?.side;
  const won=!eng||s.winner!==eng;
  sound?.sfx(draw?10:attempt&&won?11:won?8:9);
  return;
 }
 if(covered&&s.plies?.at(-1)?.revealed&&!s.check){sound?.sfx(3);return;}
 sound?.committed({check:s.check,captured:e.dt_capture_count(0)+e.dt_capture_count(1)>before.captures,identity:s.match_id+":"+s.rev});
}
const previous=()=>({match_id:snap()?.match_id,ply:snap()?.ply,captures:e.dt_capture_count(0)+e.dt_capture_count(1)});
function requireReceipt(value){if(value?.error)throw new Error(value.error);if(value?.ok===false)throw new Error("Lệnh không được chấp nhận");}
async function playMachine(){
 if(!machineTurn())return;
 if(isLocal()){
  const before=previous();localThinking=true;localInterrupted=false;bevyBoard.suspend();render(false);paintBoard();let selected;
  try{selected=await localGame.search();}
  catch(err){localInterrupted=true;if(!localGame.cancelled)showNotice("Máy trên thiết bị chưa đi được. Chọn thử lại hoặc tạo ván Host mới; ván hiện tại vẫn giữ nguyên. "+err.message);return;}
  finally{localThinking=false;render(false);}
  if(localGame.cancelled||snap()?.match_id!==before.match_id)return;
  try{setLocalMatch(await localGame.move(selected,"machine"),before);await motion(before);commitCue(before);}catch(err){localInterrupted=true;throw err;}return;
 }
 const before=previous(),r=await host.request({op:covered?"co_up_engine_move":"engine_move",match_id:snap().match_id,...(covered?{expected_rev:snap().rev}:{})});if(!r.receipt)throw new Error("Máy chưa có nước được xác nhận");
 requireReceipt(r.receipt);await loadState(before);await motion(before);commitCue(before);
}
async function userMove(from,to){
 await run(async()=>{
  if(!snap()||snap().status!=="active"||machineTurn())return;
  const before=previous();
  if(isLocal()){setLocalMatch(await localGame.move(coordinate(from)+coordinate(to),"human"),before);await motion(before);commitCue(before);await playMachine();return;}
  const r=await host.command(snap(),"move",{move:coordinate(from)+coordinate(to)});
  requireReceipt(r);await loadState(before);await motion(before);commitCue(before);await playMachine();
 },{refresh:true});
}
function choose(index){
 if(!ready||screen!=="game"&&screen!=="setup")return;
 if(editing){if(index>=0&&!busy){const result=e.dt_setup_choose(index);if(result){sound?.cue(1);render()}}return;}
 if(index<0||busy||studyLine!==null||attempt&&(attempt.mode!=="self_solve"||attempt.phase!=="active")||review!==null||!snap()||snap().status!=="active"||machineTurn())return;
 const from=e.dt_selected(),result=e.dt_remote_choose(index);
 if(result===1){sound?.cue(1);paintBoard()}
 else if(result===2&&from>=0)void userMove(from,index)
}
function hit(event){const r=board.getBoundingClientRect();return e.dt_hit((event.clientX-r.left)*board.width/r.width,(event.clientY-r.top)*board.height/r.height)}
board.addEventListener("pointerdown",ev=>{sound?.unlock();if(!ready||busy||(!editing&&machineTurn()))return;pointer={id:ev.pointerId,from:hit(ev),x:ev.clientX,y:ev.clientY};board.setPointerCapture(ev.pointerId)});
board.addEventListener("pointercancel",()=>{pointer=null});
board.addEventListener("pointerup",ev=>{if(!pointer||pointer.id!==ev.pointerId)return;const p=pointer;pointer=null;const to=hit(ev);if(Math.hypot(ev.clientX-p.x,ev.clientY-p.y)>8&&p.from>=0&&to>=0&&to!==p.from){if(e.dt_selected()!==p.from)choose(p.from);if(e.dt_selected()===p.from)choose(to)}else choose(to)});
board.addEventListener("keydown",ev=>{
 sound?.unlock();if(!e)return;const ds={ArrowLeft:[-1,0],ArrowRight:[1,0],ArrowUp:[0,-1],ArrowDown:[0,1]};
 if(ds[ev.key]){ev.preventDefault();const [dx,dy]=ds[ev.key],m=flipped?-1:1;focus=Math.max(0,Math.min(9,Math.floor(focus/9)+dy*m))*9+Math.max(0,Math.min(8,focus%9+dx*m));e.dt_focus(focus);const v=e.dt_cell(focus),name=["","Tướng","Sĩ","Tượng","Mã","Xe","Pháo","Tốt","Quân úp"][Math.abs(v)];$("focusLabel").textContent=coordinate(focus)+(v?": "+(v>0?"Đỏ ":"Xanh ")+name:" trống");paintBoard();}
 else if(ev.key==="Enter"||ev.key===" "){ev.preventDefault();choose(focus)}
});
board.addEventListener("blur",()=>{if(e){e.dt_focus(-1);paintBoard()}});
function startSpec() {
 if(editing==="piece_odds"){const first=$("oddsFirst").value;return {kind:"piece_odds",giver:$("oddsGiver").value,remove:Array.from({length:e.dt_setup_count()},(_,i)=>coordinate(e.dt_setup_entry(i))),...(first&&first!=="giver"?{first}:{})};}
 if(editing==="move_odds")return {kind:"move_odds",moves:Array.from({length:e.dt_setup_count()},(_,i)=>{const m=e.dt_setup_entry(i);return coordinate(Math.floor(m/128))+coordinate(m%128)})};
}
function config(){return {start:startSpec(),mode:$("mode").value,coveredOpponent:$("coveredOpponent").value,side:$("side").value,level:$("level").value,rule:$("rule").value,control:$("control").value,execution:$("execution").value,startType:$("startType").value,fen:$("fen").value.trim()}}
function applySetup(p){for(const k of ["side","level","rule","control"])$(k).value=String(p[k]);$("execution").value=p.execution==="host"?"host":"device";rulesUI()}
// A guest may keep several saved matches, but only the displayed game
// should keep its clock running. Park first; never discard the old snapshot
// on a rejected or ambiguous create.
async function parkCurrentMatch(){
 if(snap()?.status!=="active")return;
 if(isLocal()){setLocalMatch(await localGame.command("pause"));return;}
 if(pauseBlocked())throw new Error(tournamentPauseNote);
 const r=await host.command(snap(),"pause");
 if(r?.error==="forbidden")throw new Error("Host không cho tạm dừng ván này. Hãy kết thúc ván trước khi chuyển.");
 requireReceipt(r);await loadState();
 if(snap()?.status==="active")throw new Error("Chưa tạm dừng được ván hiện tại.");
}
function installLocal(next){
 sound?.reset();attempt=null;clearStudy();screen="game";lastFocusedScreen=null;editing=null;e.dt_setup_clear();$("startType").value="normal";$("oddsPanel").hidden=true;flipped=next.engine.side==="red";focus=flipped?4:85;e.dt_flip(+flipped);match=null;localInterrupted=false;setLocalMatch(next);$("setupPanel").open=false;$("savedPanel").open=false;wrap.scrollIntoView?.({block:"center"});
}
async function openLocal(id){if(snap()?.match_id!==id)await parkCurrentMatch();const next=await localGame.load(id);installLocal(next);if(next.local_read_only){showNotice("Ván dùng bản máy cũ. Có thể xem và xuất kỳ phổ; để chơi với bản máy mới, tạo ván mới.");return;}if(snap().status==="paused")setLocalMatch(await localGame.command("resume"));await playMachine();}
async function newMatch(c){
 if(c.execution!=="host"&&canPlayLocal(c)){
  await parkCurrentMatch();const next=await localGame.newGame(c);installLocal(next);
  Object.assign(prefs,{side:c.side,level:c.level,rule:c.rule,control:c.control,execution:"device"});save();await playMachine();return;
 }
 if(c.execution!=="host"&&c.mode==="machine"&&canPlayLocal(c)===false)throw Error("Chọn Host rõ ràng cho cấu hình này.");
 let control;if(c.control!=="none"){const [base_s,increment_s]=c.control.split("+").map(Number);control={base_s,increment_s}}
 const id="web-"+crypto.randomUUID(),cov=c.mode==="covered",vsMachine=c.mode==="machine"||cov&&c.coveredOpponent==="machine",setup={ruleset:cov?"co-up-v1":RULES[+c.rule],...(control?{control}:{}),allow_undo:!cov&&c.rule==="0"};
 const level=c.level==="auto"?"auto":LEVELS[+c.level];
 let start=cov?undefined:c.start;if(c.startType==="fen"&&!cov){if(!c.fen)throw new Error("Nhập FEN");start={kind:"fen",fen:c.fen}}
 const engine=vsMachine?{side:c.side==="red"?"black":"red",level}:undefined;
 await parkCurrentMatch();
 const state=await host.request({op:cov?"create_co_up":"create",match_id:id,setup,...(engine?{engine}:{}),...(start?{start}:{})});
 if(!state.snapshot)throw new Error("Host chưa tạo ván");localGame.invalidate();localInterrupted=false;
 sound?.reset();attempt=null;clearStudy();screen="game";lastFocusedScreen=null;editing=null;e.dt_setup_clear();$("startType").value="normal";$("oddsPanel").hidden=true;flipped=engine?.side==="red";focus=flipped?4:85;e.dt_flip(+flipped);match=null;setMatch(state,cov);
 if(c.mode==="machine"){Object.assign(prefs,{side:c.side,level:c.level,rule:c.rule,control:c.control,execution:"host"});save()}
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
for(const id of ["mode","coveredOpponent","startType","side","level","rule","control","execution"])$(id).addEventListener("change",()=>{rulesUI();syncOdds()});
 $("oddsGiver").addEventListener("change",()=>syncOdds(true));
 $("oddsReset").addEventListener("click",()=>syncOdds(true));
$("flip").addEventListener("click",()=>{if(!e)return;flipped=!flipped;e.dt_flip(+flipped);render()});
function command(op,extra={}){
 if(review!==null||editing||studyLine!==null||attempt&&(attempt.mode!=="self_solve"||attempt.phase!=="active"))return;
 closeMatchForBoard();sound?.unlock();void run(async()=>{if(isLocal()){
  const next=await localGame.command(op);setLocalMatch(next);if(op==="undo")sound?.sfx(6);if(op==="resume")await playMachine();return;
 }const r=await host.command(snap(),op,extra);requireReceipt(r);await loadState();if(op==="undo")sound?.sfx(6);else if(op==="answer_draw"&&extra.accept&&snap()?.status==="finished")sound?.sfx(10);if(op==="resume")await playMachine()},{refresh:true});
}
$("pause").addEventListener("click",()=>command(snap()?.status==="paused"?"resume":"pause"));
$("undo").addEventListener("click",()=>command("undo"));
$("exportJournal").addEventListener("click",()=>{
 if(busy||!ready||attempt||review!==null||studyLine!==null)return;
 const text=isLocal()?formatLocalJournal(match):formatJournal(snap(),covered);
 if(!text)return;
 const url=URL.createObjectURL(new Blob([text],{type:"text/plain;charset=utf-8"}));
 const link=document.createElement("a");
 link.href=url;link.download="dich-tran-ky-pho.txt";
 document.body.append(link);link.click();link.remove();
 setTimeout(()=>URL.revokeObjectURL(url),1000);
});
$("offer").addEventListener("click",()=>command("offer_draw"));
$("accept").addEventListener("click",()=>command("answer_draw",{accept:true}));
$("decline").addEventListener("click",()=>command("answer_draw",{accept:false}));
$("resign").addEventListener("click",()=>{if(confirm("Anh/chị chắc chắn muốn xin thua ván này?"))command("resign")});
$("requestHint").addEventListener("click",async()=>{if(review!==null||editing||studyLine!==null||attempt&&(attempt.mode!=="self_solve"||attempt.phase!=="active"))return;closeMatchForBoard();let text;await run(async()=>{let reply;
 if(isLocal()){text=await localGame.search({hint:true});return;}
 if(attempt){
  const marked=await host.attemptCommand(attempt,{op:"hint",level:"move"});requireReceipt(marked.receipt);attempt=marked.attempt;
  reply=await host.request({op:"attempt_hint",attempt_id:attempt.attempt_id});
 }else reply=await host.request({op:"hint",match_id:snap().match_id,level:machine()?.level||"medium"});const best=reply.hint;text=best?.move||best?.pv?.[0]||null},{stable:true});if(text)setHint("Gợi ý: "+text)});
for(const id of ["boardMaterial","pieceMaterial"])$(id).addEventListener("change",()=>{prefs.board=+$("boardMaterial").value;prefs.piece=+$("pieceMaterial").value;save();e.dt_materials(prefs.board,prefs.piece);render()});
function theme(){document.documentElement.dataset.theme=prefs.day?"light":"dark";$("light").textContent=prefs.day?"Đèn · Ngày":"Đèn · Đêm";$("light").setAttribute("aria-pressed",String(prefs.day));e.dt_light(+prefs.day)}
$("light").addEventListener("click",()=>{if(!e)return;prefs.day=!prefs.day;save();theme();render()});
// The audio dialog uses the same modal/focus rules as Appearance and game info.
bindDialog("audioPanel",["audioOpen","menuAudio"],"audioClose",()=>sound?.unlock());
for(const [key,id,label] of [["cueVolume","cueVolume","cueLevel"],["voiceVolume","voiceVolume","voiceLevel"]])$(id).addEventListener("input",()=>{sound?.unlock();prefs[key]=+$(id).value;$(label).textContent=prefs[key]+"%";save()});
$("musicEnabled").addEventListener("change",()=>sound?.music.enable($("musicEnabled").checked));
$("musicVolume").addEventListener("input",()=>{prefs.musicVolume=+$("musicVolume").value;$("musicLevel").textContent=prefs.musicVolume+"%";save();sound?.music.volume()});
$("musicNext").addEventListener("click",()=>{sound?.music.unlock();sound?.music.next()});
$("voiceEnabled").addEventListener("change",()=>{sound?.unlock();prefs.voiceEnabled=$("voiceEnabled").checked;if(!prefs.voiceEnabled)sound?.reset();save()});
function makeButton(text,handler){const b=document.createElement("button");b.type="button";b.textContent=text;b.addEventListener("click",handler);return b}
async function showLocalSaved(){
 const saved=await localGame.list();latestLocal=saved[0]||null;
 $("savedList").replaceChildren(...saved.map(r=>{
  const row=document.createElement("div");row.className="pair";row.dataset.localId=r.id;
  const title="Trên thiết bị · "+(labels[r.level]||r.level)+" · "+r.moves.length+" nước";
  const remove=makeButton("Xóa",()=>{if(!confirm("Xóa riêng ván đã lưu này khỏi thiết bị? Không thể hoàn tác; nếu tab khác đang mở ván thì không thể tiếp tục."))return;void run(async()=>{await localGame.remove(r.id,r.rev);if(isLocal()&&snap()?.match_id===r.id){match=null;review=null;localInterrupted=false;}await showLocalSaved();});});remove.className="quiet-key";remove.setAttribute("aria-label","Xóa ván: "+title);
  row.append(makeButton(title,()=>void run(()=>openLocal(r.id))));row.append(remove);return row;
 }));
 if(!saved.length)$("savedList").textContent="Chưa có ván lưu trên thiết bị";
}
const refreshSaved=()=>void run(showLocalSaved);
const refreshHostSaved=()=>void run(async()=>{
 const all=await host.request({op:"list"}),co=await host.request({op:"list_co_up"}),puzzles=await host.request({op:"attempts"});
 const ids=new Set(puzzles.map(p=>p.match_id));const rows=all.filter(x=>!ids.has(x.match_id));
 $("savedList").replaceChildren(...[...rows.map(x=>[x,false]),...co.map(x=>[x,true])].map(([x,cov])=>makeButton((cov?"Cờ úp"+(x.engine?" · Đấu máy "+(labels[x.engine.level]||""):" · Tại chỗ"):x.setup.ruleset)+" · "+x.ply+" nước · "+(labels[x.status]||x.status),()=>void run(async()=>{if(snap()?.match_id!==x.match_id)await parkCurrentMatch();const next=await host.state(x.match_id,cov);localGame.invalidate();sound.reset();attempt=null;clearStudy();screen="game";lastFocusedScreen=null;editing=null;e.dt_setup_clear();$("startType").value="normal";$("oddsPanel").hidden=true;match=null;flipped=next.engine?.side==="red";focus=flipped?4:85;e.dt_flip(+flipped);setMatch(next,cov);$("savedPanel").open=false;await playMachine()}))));
 if(!rows.length&&!co.length)$("savedList").textContent="Chưa có ván lưu";
});$("refreshSaved").addEventListener("click",refreshSaved);$("refreshHostSaved").addEventListener("click",refreshHostSaved);
const para=text=>{const p=document.createElement("p");p.textContent=text;return p;};
const refreshProfile=()=>void run(async()=>{
 profile=await host.request({op:"profile"});const band=profile.estimate?.band,items=[para((labels[band]||"Đang làm quen")+" · "+profile.games_assessed+" ván đã chấm · "+profile.challenge_points+" điểm cờ thế")];
 if(profile.scored_moves>0)items.push(para("Chất lượng nước đi · "+profile.quality+" / 100 · "+profile.scored_moves+" nước đã chấm"),para("Cờ thế tự giải · "+profile.independent_puzzles));
 const facetLabels={opening:"Khai cuộc",middlegame:"Trung cuộc",endgame:"Tàn cuộc",tactics:"Chiến thuật",defence:"Phòng thủ"};
 for(const f of profile.facets||[])if(f.samples>0)items.push(para(facetLabels[f.facet]+" · "+(f.quality==null?"Chưa đủ dữ liệu":f.quality+"/100")+" · "+f.samples+" mẫu"));
 for(const t of (profile.trend||[]).slice(-7))items.push(para(new Date(t.utc_day*86400000).toLocaleDateString("vi-VN",{timeZone:"UTC"})+" · "+t.scored_moves+" nước · "+t.challenge_points+" điểm"));
 if(profile.recommendations?.length){if(!catalog.length)catalog=await host.request({op:"puzzles"});items.push(para("Thế cờ gợi ý"));for(const key of profile.recommendations){const p=catalog.find(p=>sameKey(p.key,key));if(p&&p.verification==="verified")items.push(makeButton(p.title+" · "+labels[p.difficulty],()=>void run(()=>startPuzzle(key))))}}
 $("profileData").replaceChildren(...items);
});$("refreshProfile").addEventListener("click",refreshProfile);
function openSetup(mode){
 if(!ready||busy)return;
 screen="setup";$("advancedSetup").open=false;$("mode").value=mode;$("startType").value="normal";
 if(mode==="covered"){$("coveredOpponent").value="local";$("level").value="0"}
 else if(mode==="machine")applySetup(prefs);$("setupPanel").open=true;rulesUI();syncOdds();render();
}
$("menuMachine").addEventListener("click",()=>openSetup("machine"));
$("menuLocal").addEventListener("click",()=>openSetup("local"));
$("menuCovered").addEventListener("click",()=>openSetup("covered"));
$("menuQuick").addEventListener("click",()=>start(quickConfig()));
$("localEngineStop").addEventListener("click",()=>{if(localThinking&&isLocal()){localGame.cancel();localInterrupted=true;}});
$("localEngineRetry").addEventListener("click",()=>void run(()=>playMachine()));
addEventListener("pagehide",()=>localGame.cancel());
function openCurrentOrSaved(){if(busy)return;if(!snap()&&latestLocal){void run(()=>openLocal(latestLocal.id));return;}if(!snap())return;if(isLocal()){void run(()=>openLocal(snap().match_id));return;}if(snap().status==="paused"&&(!attempt||attempt.phase==="active"&&attempt.mode==="self_solve")){
  void run(async()=>{const r=await host.command(snap(),"resume");requireReceipt(r);screen="game";await loadState();await playMachine();},{refresh:true});
 }else{screen="game";render();}
}
$("menuContinue").addEventListener("click",openCurrentOrSaved);
$("menuReview").addEventListener("click",openCurrentOrSaved);
function goHome(){
 if(!ready||busy||screen==="menu")return;
 void run(async()=>{
  if(screen==="game")await parkCurrentMatch();
  if(isLocal())localGame.cancel();
  editing=null;e.dt_setup_clear();clearStudy();review=null;e.dt_remote_review(-1);screen="menu";
 },{refresh:true});
}
$("homeOpen").addEventListener("click",goHome);
$("brandHome").addEventListener("click",event=>{event.preventDefault?.();goHome()});
// One native Appearance dialog for both menu and match. Settings do not
// change the current screen, legal selection, history or Host clock.
function bindDialog(id,openIds,closeId,beforeOpen=()=>{}){
 const panel=$(id);let opener;
 for(const openId of openIds){
  const key=$(openId);
  key.addEventListener("click",()=>{
   if(!e||panel.open)return;
   beforeOpen();opener=key;panel.showModal();key.setAttribute("aria-expanded","true");
  });
 }
 $(closeId).addEventListener("click",()=>panel.close());
 panel.addEventListener("close",()=>{
  opener?.setAttribute("aria-expanded","false");
  const boardFocus=panel.dataset.returnFocus==="board";
  delete panel.dataset.returnFocus;
  if(boardFocus)board.focus?.();
  else if(opener&&!opener.disabled&&!opener.hidden)opener.focus?.();
  else if(screen==="game")board.focus?.();
 });
}
bindDialog("toolsPanel",["materialsOpen"],"materialsClose");
bindDialog("matchPanel",["matchInfoOpen","reviewInfoOpen","studyInfoOpen"],"matchInfoClose");
function closeMatchForBoard(){
 const panel=$("matchPanel");
 if(panel.open){panel.dataset.returnFocus="board";panel.close();}
}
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
 localGame.invalidate();attempt=next;editing=null;clearStudy();review=null;covered=false;e.dt_setup_clear();sound.reset();
 $("puzzleResult").replaceChildren();$("studyResult").replaceChildren();
 screen="game";lastFocusedScreen=null;flipped=false;focus=85;e.dt_flip(0);match=null;
 setMatch(await host.state(next.state.match_id,false),false);
 $("gameActions").open=true;
 if(next.phase==="active"&&next.mode==="self_solve"&&snap().status==="active")await playMachine();
}
async function startPuzzle(key){
 await parkCurrentMatch();
 const next=await host.request({op:"start_attempt",start:{v:1,puzzle:key,profile_id:"web-player",request_id:crypto.randomUUID()}});
 await installAttempt(next);
}
function showReport(report){
 if(!report)return false;
 const source=report.job?.source?.attempt;
 if(!attempt||source?.attempt_id!==attempt.attempt_id||source.attempt_rev!==attempt.attempt_rev||source.state.rev!==attempt.state.rev||source.state.match_id!==attempt.state.match_id||!sameKey(source.puzzle,attempt.puzzle))throw new Error("Báo cáo khác lượt giải");
 const a=report.attempt_assessment,items=[];
 const heading=document.createElement("p");heading.textContent=report.status==="complete"?"Kết quả đánh giá":"Đánh giá chưa đầy đủ";items.push(heading);
 if(a){if(a.status==="solved_verified")sound?.sfx(11);const text=document.createElement("p");text.textContent=({solved_verified:"Đã giải đúng",not_solved:"Chưa đạt mục tiêu",provisional:"Chưa xác minh",cancelled:"Đã hủy"}[a.status]||a.status)+(a.points!=null?" · "+a.points+" / "+a.max_points+" điểm":"");items.push(text);
  const evidence={proven:"Đã chứng minh",observed_terminal:"Kết quả ván thực",estimated:"Ước lượng",unknown:"Chưa đủ chứng cứ"},comparison={matched:"Khớp đáp án",equivalent:"Tương đương",better:"Tốt hơn đáp án",different:"Khác đáp án",unproven:"Chưa chứng minh"};
  items.push(para((evidence[a.evidence]||"Chưa đủ chứng cứ")+" · "+(comparison[a.comparison]||"Chưa đối chiếu")),para("Bạn đi "+a.actual_solver_moves+" nước"+(a.optimal_solver_moves?" · Tối ưu đã chứng minh: "+a.optimal_solver_moves:"")),para(a.independent_eligible?"Đủ điều kiện tính điểm độc lập":"Không tính vào thành tích độc lập"));
 }
 const coverage=document.createElement("p");coverage.textContent="Đã đánh giá "+report.assessed_moves+" / "+report.eligible_moves+" nước";items.push(coverage);
 items.push(...moveReport(report));$("puzzleResult").replaceChildren(...items);return true;
}
function moveReport(report){
 const items=[];
 if(report.game_quality!=null)items.push(para("Chất lượng · "+report.game_quality+" / 100"));
 if(report.moves?.length){
  const list=document.createElement("ol");list.className="report-moves";
  const classes={best:"Tốt nhất",good:"Tốt",inaccuracy:"Chưa chính xác",mistake:"Sai lầm",blunder:"Sai lầm nặng",forced:"Bắt buộc",unclear:"Chưa đủ căn cứ"};
  for(const m of report.moves){const li=document.createElement("li");li.value=m.ply;li.textContent=m.played+" · "+(classes[m.class]||"Chưa đủ căn cứ")+(m.quality==null?"":(" · "+m.quality+"/100"));
   if(m.best?.pv?.length){const small=document.createElement("small");small.textContent="Biến engine: "+m.best.pv.join(" · ");li.append(small)}
   list.append(li);
  }items.push(list)
 }return items;
}
async function fetchGameReport(){
 const s=snap(),subject=$("analysisSide").value;if(isLocal()||!s||s.status!=="finished"||covered||attempt||machine()?.side===subject)return;
 const request={match_id:s.match_id,subject};
 let report=await host.request({op:"game_report",...request});
 if(!report){$("gameResult").textContent="Đang đánh giá bằng engine thật…";report=await host.request({op:"review_game",...request});}
 const source=report?.job?.source;
 if(!report||source?.kind!=="game"||source.subject!==subject||source.state.match_id!==s.match_id||source.state.rev!==s.rev)throw new Error("Báo cáo khác ván hoặc bên được chấm");
 $("gameResult").replaceChildren(para(report.status==="complete"?"Đã đánh giá":"Đánh giá chưa đầy đủ"),para("Đã chấm "+report.assessed_moves+" / "+report.eligible_moves+" nước"),...moveReport(report));
}
$("gameReport").addEventListener("click",()=>void run(fetchGameReport));
$("analysisSide").addEventListener("change",()=> $("gameResult").replaceChildren());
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
 if(action.op==="retry"){closeMatchForBoard();await installAttempt(result.attempt);return;}
 attempt=result.attempt;clearStudy();await loadState();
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
 void run(async()=>{if(attempt.mode!=="study")await puzzleOp({op:"reveal_solution"});const solution=await host.request({op:"study",attempt_id:attempt.attempt_id});
  const view=solution.view;if(!view||view.attempt_id!==attempt.attempt_id||view.attempt_rev!==attempt.attempt_rev||!sameKey(view.puzzle,attempt.puzzle))throw new Error("Lời giải không khớp lượt");
  study=solution;
  $("studyResult").replaceChildren(...view.lines.map((line,i)=>makeButton((i<solution.book_lines?"Biến trong sách":"Biến chứng minh")+" · "+line.moves.length+" nước · "+line.explanation,()=>studyAt(i,0))));
  studyAt(0,0);
 },{refresh:true});
});
function clearStudy(){
 study=null;studyLine=null;studyPly=0;e?.dt_study_clear();
 $("studyResult").replaceChildren();
}
function studyAt(line,ply){
 if(!study||!attempt||!Number.isInteger(line)||!Number.isInteger(ply)||ply<0||!study.view.lines[line]||attempt.mode!=="study")return;
 const data=new TextEncoder().encode(JSON.stringify({...study,attempt})),ptr=e.dt_remote_input(data.length);
 if(!ptr)throw new Error("Lời giải quá lớn");
 new Uint8Array(e.memory.buffer,ptr,data.length).set(data);
 const outcome=e.dt_study_step(line,ply);
 if(!outcome){setHint("Biến học không khớp luật");return;}
 closeMatchForBoard();if(studyLine!==line)lastFocusedScreen=null;studyLine=line;studyPly=ply;
 const total=study.view.lines[line].moves.length,kind=line<study.book_lines?"Biến sách":"Biến chứng minh";
 $("studyPosition").textContent=kind+" · "+ply+"/"+total+" nước"+(ply===total&&outcome>1?" · "+({2:"Đỏ thắng",3:"Xanh thắng",4:"Hòa"}[outcome]):"");
 render();
}
$("studyBack").addEventListener("click",()=>studyAt(studyLine,studyPly-1));
$("studyNext").addEventListener("click",()=>studyAt(studyLine,studyPly+1));
$("studyClose").addEventListener("click",()=>{clearStudy();render();$("matchInfoOpen").focus?.()});
function setReview(ply){
 if(busy||editing||studyLine!==null||!snap()||machineTurn())return;
 if(e.dt_remote_review(ply)!==1)return;
 closeMatchForBoard();review=ply<0?null:ply;render();board.focus?.();
}
$("reviewOpen").addEventListener("click",()=>setReview(Math.max(0,snap().ply-1)));
$("reviewBack").addEventListener("click",()=>setReview(Math.max(0,(review??snap().ply)-1)));
$("reviewForward").addEventListener("click",()=>setReview(Math.min(snap().ply,(review??snap().ply)+1)));
$("reviewLive").addEventListener("click",()=>setReview(-1));
// Resize is paint-only; do not rebuild the whole UI or journal.
new ResizeObserver(()=>paintBoard()).observe(wrap);
// DPR can change when moving a window between displays or changing zoom,
// even when the CSS layout box is unchanged. Re-arm the media query.
let dprQuery;
function watchDpr(){
 dprQuery?.removeEventListener?.('change',dprChanged);
 dprQuery=matchMedia(`(resolution: ${devicePixelRatio||1}dppx)`);
 dprQuery?.addEventListener?.('change',dprChanged,{once:true});
}
function dprChanged(){watchDpr();paintBoard();}
watchDpr();
let observedDpr=devicePixelRatio||1;
globalThis.addEventListener?.('resize',()=>{
 const dpr=devicePixelRatio||1;if(dpr!==observedDpr){observedDpr=dpr;dprChanged();}
});
async function initialise(){
 if(initialised)return;
 e=await openEngine();sound=new SoundDesk(e,prefs,save,$("voiceStatus"),$("musicStatus"));applySetup(prefs);$("boardMaterial").value=prefs.board;$("pieceMaterial").value=prefs.piece;e.dt_materials(prefs.board,prefs.piece);theme();
 $("cueVolume").value=prefs.cueVolume;$("cueLevel").textContent=prefs.cueVolume+"%";$("voiceVolume").value=prefs.voiceVolume;$("voiceLevel").textContent=prefs.voiceVolume+"%";$("voiceEnabled").checked=prefs.voiceEnabled;$("musicEnabled").checked=prefs.musicEnabled;$("musicVolume").value=String(prefs.musicVolume);$("musicLevel").textContent=prefs.musicVolume+"%";
 try{latestLocal=(await localGame.list())[0]||null;}catch{/* local persistence will fail closed if chosen */}
 initialised=true;
}
async function connectOrRecover(retryHost=false){
 if(connecting||busy||ready&&!retryHost)return;
 connecting=true;busy=true;showNotice(null);$("menuStatus").textContent="Đang mở kỳ đài…";render();
 const reconnect=retryHost&&host.connected;
 try{
  await initialise();
  if(reconnect){
   // Do not recreate a session or repeat a mutation on an ambiguous reply.
   // Probe the same guest, then project authoritative state before any new turn.
   await host.request({op:"capabilities"});
   await loadState();
   if(snap()?.status==="active"&&machineTurn())await playMachine();
  }else if(retryHost){
   await ensureHost();
  }
  ready=true;pollFailures=0;$("loading").hidden=true;
  if(reconnect)showNotice("Đã kết nối lại. Kiểm tra ván hiện tại hoặc Ván đã lưu trước khi thực hiện lại thao tác.");
  if(!clockPollStarted){
   clockPollStarted=true;
   // Poll authoritative clocks; never decrement a private local clock or infer legal moves.
   setInterval(pollState,1000);
  }
 }catch(err){connectionFailure(err);}
 finally{connecting=false;busy=false;$("connectionRetry").disabled=false;render();}
}
$("connectionRetry").addEventListener("click",()=>{
 if(notice?.expired){location.reload();return;}
 void connectOrRecover(true);
});
await connectOrRecover();
