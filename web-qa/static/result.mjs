// Presentation only. Full calls this only with an authoritative finished Host snapshot.
const reasons={
 checkmate:"Chiếu hết",no_moves:"Hết nước hợp lệ",timeout:"Hết giờ",resign:"Xin thua",
 repetition:"Lặp thế cờ",no_capture:"Đủ giới hạn không ăn quân",agreement:"Hai bên đồng ý hòa",
 perpetual_check:"Chiếu dai phạm luật",perpetual_chase:"Đuổi dai phạm luật",
 early_repetition:"Đỏ không đổi thế lặp sớm",no_winning_chance:"Hai bên hết khả năng thắng"
};
export function resultInfo(winner,reason,engineSide=null){
 if(!["red","black","draw"].includes(winner))return null;
 const detail=reasons[reason]||"Ván đã kết thúc";
 if(winner==="draw")return {title:"Hòa cờ",detail,tone:"draw",seal:"HÒA"};
 if(engineSide==="red"||engineSide==="black"){
  const win=winner!==engineSide;
  return {title:win?"Bạn thắng":"Bạn thua",detail,tone:win?"win":"loss",seal:win?"THẮNG":"THUA"};
 }
 return {title:winner==="red"?"Đỏ thắng":"Xanh thắng",detail,tone:winner,seal:"THẮNG"};
}
// Persist a clear result reason after the optional board seal is dismissed;
// do not reanimate on polls, reopen or review.
export function createResultSeal(get){
 let current=null,dismissed=null,visibleKey=null;
 const banner=get("resultBanner"),note=get("resultNote");
 function hide(){banner.hidden=true;banner.dataset.animate="false";visibleKey=null}
 function dismiss(){dismissed=current;hide();get("board").focus?.()}
 get("resultClose").addEventListener("click",dismiss);
 return {
  update(info,key,{show=true,animate=false}={}){
   if(!info){current=null;note.hidden=true;note.textContent="";hide();return}
   current=key;note.hidden=false;note.textContent=info.detail;
   if(!show||dismissed===key){hide();return}
   if(visibleKey===key&&!banner.hidden)return;
   get("resultSeal").textContent=info.seal;get("resultTitle").textContent=info.title;get("resultReason").textContent=info.detail;
   banner.dataset.tone=info.tone;banner.dataset.animate=String(animate);
   visibleKey=key;banner.hidden=false;
  }
 };
}
