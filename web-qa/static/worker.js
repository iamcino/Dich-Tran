import {openEngine} from "./wasi.js";
let ready;
self.onmessage=async ({data:m})=>{
  try {
    const e=await (ready ||= openEngine());
    e.dt_reset(m.rule);
    for(const move of m.moves)if(!e.dt_apply_move(move>>>7,move&127))throw new Error("Kỳ phổ không khớp");
    const move=e.dt_engine_move(m.level);
    self.postMessage({id:m.id,move,ply:e.dt_ply()});
  }catch(error){self.postMessage({id:m.id,error:String(error.message||error)});}
};
