import {resultInfo} from "./result.mjs";
const terms={"casual-v1":"Phổ thông","wxf-2018":"WXF 2018","cxa-2020":"CXA 2020","co-up-v1":"Cờ úp"};
// Public coordinate journal, not PGN or a restore file. Cờ úp deliberately
// omits all reveal/capture/seat data, even when authorized to render them.
export function formatJournal(snapshot,covered=false){
 if(snapshot?.status!=="finished"||!Object.hasOwn(terms,snapshot.ruleset)||
    covered!==(snapshot.ruleset==="co-up-v1"))return null;
 const result=resultInfo(snapshot.winner,snapshot.reason);
 if(!result)return null;
 const moves=covered?snapshot.plies?.map(p=>p.move):snapshot.history;
 if(!Array.isArray(moves)||moves.length!==snapshot.ply||
    moves.some(m=>typeof m!=="string"||!(/^[a-i][0-9][a-i][0-9]$/).test(m)))return null;
 const lines=["DỊCH TRẬN · KỲ PHỔ",
   "Luật: "+terms[snapshot.ruleset],
   "Kết quả: "+result.title+" ("+result.detail+")",
   "Số nước: "+moves.length];
 if(covered)lines.push("Cờ úp: chỉ xuất tọa độ đã xác nhận, không xuất danh tính quân úp.");
 else if(snapshot.initial_board){
   const b=snapshot.initial_board,t=snapshot.initial_turn;
   if(!Array.isArray(b)||b.length!==90||b.some(x=>!Number.isInteger(x)||Math.abs(x)>7)||!["red","black"].includes(t))return null;
   let fen=[];
   for(let rank=0;rank<10;rank++){
     let row="",empty=0;
     for(const piece of b.slice(rank*9,rank*9+9)){
       if(!piece){empty++;continue;}if(empty){row+=empty;empty=0;}
       const c=" kabnrcp"[Math.abs(piece)];row+=piece>0?c.toUpperCase():c;
     }
     if(empty)row+=empty;fen.push(row);
   }
   lines.push("Thế bắt đầu (FEN): "+fen.join("/")+" "+(t==="red"?"w":"b")+" - - 0 1");
 }
 else lines.push("Thế bắt đầu: khai cuộc chuẩn.");
 lines.push("Tọa độ nước đi, theo thứ tự (không phải PGN hay tệp khôi phục ván):",...moves.map((m,i)=>(i+1)+". "+m));
 return lines.join("\n")+"\n";
}
