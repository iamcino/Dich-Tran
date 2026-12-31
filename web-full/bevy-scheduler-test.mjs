import assert from 'node:assert/strict';
const handlers={},events=[];
let clock=1000;
Object.defineProperty(globalThis,'performance',{value:{now:()=>clock},configurable:true});
globalThis.document={hidden:false,addEventListener:(e,f)=>{handlers[e]=f;}};
globalThis.requestAnimationFrame=fn=>{events.push(fn);return 1;};
globalThis.setTimeout=(fn,ms)=>({fn,ms});
globalThis.clearTimeout=()=>{};
const {BevyBoard}=await import('./static/bevy-board.mjs');
const datum=(moving=-1)=>{const d=new Int32Array(230);d[1]=390;d[2]=396;d[13]=moving;d[17]=1;return d;};
function make(settledOnly=true){
 const state={ack:0,ms:0,failed:0,sent:[],failures:[]};
 const board=new BevyBoard({wrap:{dataset:{}},board:{style:{}},status:{textContent:''},onFailure:r=>state.failures.push(r),onChange:()=>{}});
 board.desired=true;board.available=true;board.backend='webgl2';board.settledOnly=settledOnly;board.canvas={style:{}};
 board.api={dt_bevy_submit:d=>{state.sent.push(Array.from(d));return true;},dt_bevy_presented:()=>state.ack,dt_bevy_ack_ms:()=>state.ms,dt_bevy_failed:()=>state.failed,dt_bevy_pulse:()=>0};
 return {board,state,ack:(ms=clock)=>{state.ack=board.pending.epoch;state.ms=ms;board.watch();}};
}
const tests=[];
{
 const {board:b,state:s,ack}=make();b.sync(datum());clock+=50;ack();
 assert(b.active);assert.equal(s.sent.length,1);
 // No idle redraw, regardless of elapsed time.
 clock+=30000;b.watch();assert(b.active);assert.equal(s.sent.length,1);assert.equal(s.failures.length,0);
 tests.push('settled frame retained; idle heartbeat sends no render request');
 // Change authorized position, old GPU cannot remain visible.
 const next=datum();next[18]=5;
 b.sync(next);assert(!b.active);assert.equal(s.sent.length,1);clock+=160;b.watch();assert.equal(s.sent.length,2);
 // Superseding projection waits for exact outstanding ack, no stale swap.
 const later=next.slice();later[19]=7;b.sync(later);assert(!b.active);clock+=20;ack();assert(!b.active);clock+=200;b.watch();assert.equal(s.sent.length,3);clock+=30;ack();assert(b.active);
 tests.push('coalesced authorized changes: no stale GPU swap, exact latest ack');
 // Low tier motion uses existing raster path and inactive epoch only.
 b.sync(datum(100));assert(!b.active);assert.equal(s.sent.at(-1)[17],0);const count=s.sent.length;
 for(let i=0;i<5;i++){clock+=17;b.sync(datum(i*20));}assert.equal(s.sent.length,count);
 tests.push('weak GL never submits motion frames; raster remains visible');
}
{
 const {board:b,state:s,ack}=make();b.sync(datum());clock+=50;ack();
 const next=datum();next[18]=1;b.sync(next);clock+=160;b.watch();clock+=501;b.watch();
 assert(b.dead&&!b.active);assert(s.failures.length===1);tests.push('hung post-ready epoch fails closed within deadline');
}
{
 const {board:b,state:s,ack}=make(false);b.sync(datum());clock+=40;ack();
 b.sync(datum(10));clock+=101;ack();assert(b.dead&&!b.active);tests.push('slow active animation ack fails closed; idle exempt only');
}
{
 const {board:b,state:s,ack}=make();b.sync(datum());clock+=30;ack();document.hidden=true;handlers.visibilitychange();
 assert(!b.active);assert.equal(s.sent.at(-1)[17],0);document.hidden=false;handlers.visibilitychange();
 b.sync(datum());clock+=200;b.watch();assert(b.pending);clock+=30;ack();assert(b.active);
 tests.push('visibility reset requires new exact ack, parked prior scene');
}
{
 const {board:b,state:s}=make();b.sync(datum());clock+=10;s.ack=b.pending.epoch+1;s.ms=clock;b.watch();assert(b.dead&&!b.active);tests.push('future/unmatched acknowledgement fails closed');
}
console.log(JSON.stringify({tests,passed:tests.length},null,2));
