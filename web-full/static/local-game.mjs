// Local-only ordinary games. This is NOT the Host wire protocol or a receipt authority.
import {LocalEngineClient} from './local-engine/local-client.mjs';
const SCHEMA=1,SOURCE='local_device_unverified',DB='dich-tran-offline-v1',MAX_GAMES=64,MAX_PLY=2048;
const levels=['easy','medium','hard','master'], movePattern=/^[a-i][0-9][a-i][0-9]$/;
const clone=structuredClone;
export const canPlayLocal=c=>c?.mode==='machine'&&String(c.rule)==='0'&&c.control==='none'&&c.startType==='normal'&&!c.start&&['0','1','2','3'].includes(String(c.level))&&['red','black'].includes(c.side);
const opposite=side=>side==='red'?'black':'red';
const fail=msg=>{throw Error(msg)};
function validateRecord(r){
 if(!r||r.schema!==SCHEMA||r.source!==SOURCE||r.verified_by_host!==false||!/^local-[0-9a-f-]{36}$/.test(r.id)||!Number.isSafeInteger(r.rev)||r.rev<0||!Array.isArray(r.moves)||r.moves.length>MAX_PLY||r.rev<r.moves.length||!r.moves.every(x=>typeof x==='string'&&movePattern.test(x))||!['red','black'].includes(r.human)||!levels.includes(r.level)||typeof r.model!=='string'||!r.model.startsWith('net-')||typeof r.fen!=='string'||r.fen.length>128||!['active','paused','resigned'].includes(r.phase)||!Number.isSafeInteger(r.updated)||r.updated<0||r.rules_edition!==2)fail('Ván lưu trên thiết bị hỏng hoặc khác phiên bản.');
 return r;
}
class Store {
 constructor(){this.db=null;}
 async open(){
  if(this.db)return this.db;
  this.db=await new Promise((resolve,reject)=>{const req=indexedDB.open(DB,1);req.onupgradeneeded=()=>req.result.createObjectStore('games',{keyPath:'id'});req.onsuccess=()=>resolve(req.result);req.onerror=()=>reject(Error('Không mở được kho ván trên thiết bị.'));req.onblocked=()=>reject(Error('Kho ván đang được tab khác nâng cấp.'));});
  this.db.onversionchange=()=>{this.db.close();this.db=null;};return this.db;
 }
 async list(){const db=await this.open();return new Promise((resolve,reject)=>{const t=db.transaction('games'),req=t.objectStore('games').getAll();req.onsuccess=()=>resolve(req.result.flatMap(r=>{try{return [validateRecord(r)]}catch{return []}}).sort((a,b)=>b.updated-a.updated));req.onerror=()=>reject(Error('Không đọc được kho ván trên thiết bị.'));});}
 async get(id){const db=await this.open();return new Promise((resolve,reject)=>{const req=db.transaction('games').objectStore('games').get(id);req.onsuccess=()=>{try{resolve(validateRecord(req.result))}catch(error){reject(error)}};req.onerror=()=>reject(Error('Không đọc được ván trên thiết bị.'));});}
 async remove(id,expected){
  const db=await this.open();return new Promise((resolve,reject)=>{
   const t=db.transaction('games','readwrite'),s=t.objectStore('games');let problem=null;
   const abort=msg=>{problem=Error(msg);t.abort();};
   t.onabort=()=>reject(problem||t.error||Error('Không xóa được ván trên thiết bị.'));t.onerror=()=>{};t.oncomplete=()=>resolve();
   const get=s.get(id);get.onsuccess=()=>{let old;try{old=validateRecord(get.result)}catch{return abort('Ván không còn hợp lệ hoặc đã được xóa.')}if(old.rev!==expected)return abort('Ván đã thay đổi ở tab khác. Mở lại trước khi xóa.');s.delete(id);};
  });
 }
 async put(r,expected){
  validateRecord(r);const db=await this.open();return new Promise((resolve,reject)=>{
   const t=db.transaction('games','readwrite'),s=t.objectStore('games');let problem=null;
   const abort=msg=>{problem=Error(msg);t.abort();};
   t.onabort=()=>reject(problem||t.error||Error('Không lưu được ván trên thiết bị.'));t.onerror=()=>{};t.oncomplete=()=>resolve();
   const get=s.get(r.id);get.onsuccess=()=>{
    const old=get.result;
    if(expected===null){if(old)return abort('Trùng mã ván địa phương.');const n=s.count();n.onsuccess=()=>{if(n.result>=MAX_GAMES)return abort('Đã đủ 64 ván trên thiết bị. Mở Ván đã lưu và xóa riêng ván không cần; không tự xóa ván.');s.add(clone(r));};}
    else{try{validateRecord(old)}catch{return abort('Ván địa phương không còn hợp lệ.')}if(old.rev!==expected||r.rev!==expected+1)return abort('Ván đã thay đổi ở tab khác. Mở lại trước khi đi tiếp.');s.put(clone(r));}
   };
  });
 }
}
function safeState(a,record){
 const s=a?.state;
 if(!s||s.ply!==record.moves.length||typeof s.fen!=='string'||!['red','black'].includes(s.turn)||typeof s.check!=='boolean'||!Array.isArray(s.board)||s.board.length!==90||!s.board.every(x=>Number.isInteger(x)&&x>=-7&&x<=7)||!Array.isArray(s.legal)||!s.legal.every(x=>movePattern.test(x))||a.source!==SOURCE||a.verified_by_host!==false||a.model!==record.model)fail('Trạng thái Rust cục bộ không khớp.');
 if(s.outcome&&(!['red','black','draw'].includes(s.outcome.winner)||typeof s.outcome.reason!=='string'||s.legal.length))fail('Kết quả Rust cục bộ không hợp lệ.');
 return clone(s);
}
export class LocalGame {
 constructor(){this.store=new Store;this.record=null;this.state=null;this.worker=null;this.manifest=null;this.token=null;this.serial=0;this.cancelled=false;this.oldModel=false;}
 async list(){return this.store.list();}
 async remove(id,rev){await this.store.remove(id,rev);if(this.record?.id===id)this.invalidate();}
 async prepare(){
  if(this.worker)return;
  const manifest=await (this.manifest??=(await (await fetch(new URL('./local-engine/manifest.json',import.meta.url))).json()));
  if(!manifest?.model?.startsWith('net-')||!manifest.variants?.simd?.sha256)fail('Bản máy trên thiết bị không hợp lệ.');
  this.worker=new LocalEngineClient({expectedModel:manifest.model,isCurrent:t=>this.token?.matchId===t.matchId&&this.token?.rev===t.rev&&this.token?.serial===t.serial});
 }
 cancel(){this.serial++;this.token=null;this.cancelled=true;this.worker?.cancel();}
 invalidate(){this.cancel();this.record=null;this.state=null;this.oldModel=false;}
 async verify(record,expect=null,replayOnly=false){
  const serial=++this.serial;this.cancelled=false;this.token={matchId:record.id,rev:record.rev,serial};await this.prepare();
  if(this.token?.serial!==serial)fail('Đã dừng thao tác cục bộ.');
  if(!replayOnly&&record.model!==this.manifest.model)fail('Ván dùng bản máy cũ. Không tự chuyển sang model khác.');
  const a=await this.worker.ask({op:'verify',start_fen:null,moves:record.moves,ruleset:'casual-v1',pace:'standard',rules_edition:record.rules_edition,expected_fen:expect,expected_ply:record.moves.length},this.token);
  if(this.token?.serial!==serial)fail('Ván cục bộ đã đổi.');
  return safeState(a,{...record,model:this.manifest.model});
 }
 async newGame(c){
  if(!canPlayLocal(c))fail('Thiết bị chỉ hỗ trợ đấu máy Phổ thông, không giờ, khai cuộc chuẩn và mức cố định.');
  this.cancel();await this.prepare();const r={schema:SCHEMA,source:SOURCE,verified_by_host:false,id:'local-'+crypto.randomUUID(),rev:0,moves:[],human:c.side,level:levels[+c.level],model:this.manifest.model,phase:'active',rules_edition:2,fen:'',updated:Date.now()};
  const s=await this.verify(r);r.fen=s.fen;await this.store.put(r,null);this.record=r;this.state=s;this.oldModel=false;return this.view();
 }
 async load(id){this.cancel();const r=await this.store.get(id),s=await this.verify(r,r.fen,true);if(s.outcome&&r.phase==='resigned')fail('Ván xin thua có kết quả luật không khớp.');this.record=r;this.state=s;this.oldModel=r.model!==this.manifest.model;return this.view();}
 view(){const r=this.record,s=this.state;if(!r||!s)return null;
  const terminal=s.outcome||(r.phase==='resigned'?{winner:opposite(r.human),reason:'resign'}:null),status=terminal?'finished':this.oldModel?'paused':r.phase;
  // Presentation snapshot shape ONLY. Never send this to NativeHostClient, intake or official scoring.
  return {source:SOURCE,verified_by_host:false,local_read_only:this.oldModel,engine:{side:opposite(r.human),level:r.level,model:r.model},setup:{ruleset:'casual-v1',allow_undo:true},clock:null,draw_offer:null,
   snapshot:{v:1,match_id:r.id,rev:r.rev,ply:r.moves.length,status,turn:s.turn,board:s.board,history:r.moves,legal:status==='active'?s.legal:[],check:s.check,ruleset:'casual-v1',...(terminal?{winner:terminal.winner,reason:terminal.reason}:{})}};
 }
 active(){if(!this.record||this.view().snapshot.status!=='active')fail('Ván cục bộ không còn đang chơi.');}
 async commit(next){if(this.oldModel)fail("Ván dùng bản máy cũ chỉ xem và xuất, không đổi model.");const old=this.record;if(!old||next.id!==old.id||next.rev!==old.rev+1)fail('Phiên local cũ.');const s=await this.verify(next);next.fen=s.fen;next.updated=Date.now();await this.store.put(next,old.rev);this.record=next;this.state=s;return this.view();}
 async move(m,actor){this.active();const r=this.record,s=this.state;if((actor==='human'?r.human:opposite(r.human))!==s.turn||!s.legal.includes(m)||r.moves.length>=MAX_PLY)fail('Nước cục bộ không hợp lệ.');return this.commit({...clone(r),rev:r.rev+1,moves:[...r.moves,m]});}
 async search({hint=false}={}){
  this.active();const r=this.record,s=this.state;if((hint?r.human:opposite(r.human))!==s.turn)fail('Không đúng lượt tìm trên thiết bị.');
  const serial=++this.serial;this.cancelled=false;this.token={matchId:r.id,rev:r.rev,serial};await this.prepare();if(this.token?.serial!==serial)fail('Đã dừng máy.');
  const a=await this.worker.ask({op:'search',start_fen:null,moves:r.moves,ruleset:'casual-v1',pace:'standard',rules_edition:2,expected_fen:r.fen,expected_ply:r.moves.length,level:r.level},this.token);
  if(this.token?.serial!==serial||this.record?.rev!==r.rev||!s.legal.includes(a.best_move))fail('Nước máy cũ hoặc sai.');return a.best_move;
 }
 async command(op){if(this.oldModel)fail("Ván dùng bản máy cũ chỉ xem và xuất.");const r=this.record,s=this.state;if(!r||!s)fail('Chưa có ván trên thiết bị.');const v=this.view().snapshot;
  if(op==='pause'&&v.status==='active')return this.commit({...clone(r),rev:r.rev+1,phase:'paused'});
  if(op==='resume'&&v.status==='paused')return this.commit({...clone(r),rev:r.rev+1,phase:'active'});
  if(op==='resign'&&v.status==='active'&&s.turn===r.human)return this.commit({...clone(r),rev:r.rev+1,phase:'resigned'});
  if(op==='undo'&&v.status==='active'&&s.turn===r.human&&r.moves.length>(r.human==='black'?1:0))return this.commit({...clone(r),rev:r.rev+1,moves:r.moves.slice(0,-2)});
  fail('Thao tác này không hỗ trợ cho ván trên thiết bị.');
 }
 export(){if(!this.record||this.view().snapshot.status!=='finished'&&!this.oldModel)fail('Chỉ xuất ván đã kết thúc hoặc bản máy cũ chỉ xem.');return {schema:'dt-local-game-v1',source:SOURCE,verified_by_host:false,record:clone(this.record),outcome:this.view().snapshot.status==='finished'?{winner:this.view().snapshot.winner,reason:this.view().snapshot.reason}:null};}
}
