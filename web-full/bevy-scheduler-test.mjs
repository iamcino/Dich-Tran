import assert from 'node:assert/strict';
const handlers={},events=[];
let clock=1000;
Object.defineProperty(globalThis,'performance',{value:{now:()=>clock},configurable:true});
globalThis.document={hidden:false,addEventListener:(e,f)=>{handlers[e]=f;}};
globalThis.requestAnimationFrame=fn=>{events.push(fn);return 1;};
globalThis.setTimeout=(fn,ms)=>({fn,ms});
globalThis.clearTimeout=()=>{};
const {BevyBoard,measuredPixelScale,surfacePlan,displayPixelPlan}=await import('./static/bevy-board.mjs');
globalThis.devicePixelRatio=1;
const datum=(moving=-1)=>{const d=new Int32Array(230);d[1]=390;d[2]=396;d[8]=-1;d[13]=moving;d[17]=1;return d;};
function make(settledOnly=true){
 const state={ack:0,ms:0,failed:0,sent:[],failures:[]};
 const board=new BevyBoard({wrap:{dataset:{}},board:{style:{}},status:{textContent:''},onFailure:r=>state.failures.push(r),onChange:()=>{}});
 board.desired=true;board.available=true;board.backend='webgl2';board.settledOnly=settledOnly;board.canvas={style:{},width:390,height:396};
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
{
 const entry=(w,h,pw,ph)=>({contentRect:{width:w,height:h},devicePixelContentBoxSize:[{inlineSize:pw,blockSize:ph}]});
 assert.equal(measuredPixelScale(entry(760,806,1292,1370),1.7),1.7);
 assert.equal(measuredPixelScale(entry(760,806,760,806),1.7),1);
 assert.equal(measuredPixelScale({contentRect:{width:760,height:806}},3),3);
 const cap=surfacePlan(1292,1370,{width:760,height:806},3);
 assert.equal(cap.width*3,1292);assert.equal(cap.height*3,1370);
 assert.equal(cap.width*cap.sx,760);assert.equal(cap.height*cap.sy,806);
 tests.push('device-pixel content measurement, emulated DPR and cap transform preserve CSS geometry');
}
{
 const {board:b,state:s,ack}=make();b.layer={style:{}};b.wrap.getBoundingClientRect=()=>({width:390,height:396});b.pixelScale=1;
 b.sync(datum());clock+=50;ack();assert(b.active);
 const next=datum();next[1]=663;next[2]=673;
 b.sync(next);assert(!b.active);assert.equal(s.sent.at(-1)[17],0);
 assert.deepEqual(s.sent.at(-1).slice(1,3),[663,673],'first inactive resize epoch must already hold new authoritative target');
 assert.equal(b.layer.style.width,'663px');
 clock+=310;b.watch();assert(!b.pending&&b.surfacePrep);assert.equal(s.sent.at(-1)[17],0);
 b.canvas.width=663;b.canvas.height=673;clock+=100;b.watch();assert.equal(b.pending.w,663);assert.equal(b.pending.limit,2000);
 clock+=900;ack();assert(b.active&&!b.surfaceNeedsAck);
 assert.equal(b.layer.style.height,'673px');
 tests.push('resize parks prior frame, bounded exact new backing before swap');
}
{
 const {board:b,state:s,ack}=make();b.sync(datum());b.canvas.width=200;clock+=40;ack();assert(b.dead&&!b.active&&s.failures.length===1);
 tests.push('mismatched physical canvas cannot display even with successful epoch ack');
}
{
 const {board:b,state:s,ack}=make();let changes=0;b.onChange=()=>{changes++;};
 b.sync(datum());clock+=50;ack();assert(b.active);const count=s.sent.length;
 globalThis.devicePixelRatio=2;clock+=1000;b.watch();
 assert(!b.active&&changes>0);assert.equal(s.sent.length,count);
 globalThis.devicePixelRatio=1;
 tests.push('idle heartbeat detects DPR-only changes without continuous submissions');
}
{
 const {board:b,state:s,ack}=make();b.layer={style:{}};b.wrap.getBoundingClientRect=()=>({width:390,height:396});b.pixelScale=1;
 b.sync(datum());clock+=20;ack();assert(b.active);
 b.canvas.width=389;clock+=1000;b.watch();assert(b.dead&&!b.active&&s.failures.length===1);
 tests.push('unexpected backing change after a valid settled epoch fails closed');
}
{
 const {board:b,state:s,ack}=make();b.sync(datum());clock+=20;ack();assert(b.active);
 const sel=datum();sel[8]=70;b.sync(sel);assert(!b.active);assert.equal(s.sent.at(-1)[17],0);
 const count=s.sent.length;clock+=500;b.sync(sel);b.watch();assert.equal(s.sent.length,count);
 b.sync(datum());clock+=160;b.watch();assert.equal(s.sent.length,count+1);ack();assert(b.active);
 tests.push('weak GPU parks throughout selection and resumes only settled unselected scene');
}
{
 const {board:b,state:s,ack}=make();let renders=0;
 b.background={style:{},width:390,height:396};
 b.paintMaterialSurface=(c,w,h,compact,material)=>{renders++;c.width=w;c.height=h;return material!==3;};
 b.sync(datum());clock+=30;ack();assert(b.active&&b.background.style.opacity==='1');assert.equal(renders,1);
 const next=datum();next[18]=1;b.sync(next);clock+=200;b.watch();clock+=30;ack();assert(b.active);assert.equal(renders,1);
 const material=next.slice();material[6]=1;b.sync(material);assert(!b.active&&b.background.style.opacity==='0');assert.equal(renders,1);
 clock+=200;b.watch();assert.equal(renders,2);clock+=30;ack();assert(b.active);
 const bad=material.slice();bad[6]=3;b.sync(bad);assert(!b.active&&!b.dead);clock+=200;b.watch();assert(b.dead&&!b.active&&s.failures.length===1);
 tests.push('pure material layer cached by geometry and appearance, never stale; absent export fails closed');
}
{
 const {board:b,state:s,ack}=make();let renders=0;b.background={style:{},width:390,height:396};b.layer={style:{}};b.wrap.getBoundingClientRect=()=>({width:390,height:396});b.pixelScale=1;
 b.paintMaterialSurface=(c,w,h)=>{renders++;clock+=1200;c.width=w;c.height=h;return true;};
 b.sync(datum());assert.equal(b.pending.sent,clock);clock+=30;ack();assert(b.active);
 const first=datum();first[1]=394;b.sync(first);
 const last=datum();last[1]=396;b.sync(last);assert.equal(renders,1);
 b.canvas.width=396;clock+=400;b.watch();assert.equal(renders,2);assert.equal(b.pending.sent,clock);clock+=30;ack();assert(b.active&&!b.dead);
 tests.push('source painter runs only latest due geometry; GPU deadline starts at real submit, never charges source bake');
}
{
 const {board:b,state:s,ack}=make();b.layer={style:{}};b.wrap.getBoundingClientRect=()=>({width:390,height:396});b.pixelScale=1;
 b.sync(datum());clock+=40;ack();assert(b.active);
 const x=datum();x[1]=663;b.sync(x);clock+=310;b.watch();assert(b.surfacePrep&&!b.pending&&!b.active);
 const from=s.sent.length-1,start=b.surfacePrep.start;
 for(let i=0;i<8;i++){clock+=250;b.watch();assert.equal(b.surfacePrep.start,start);assert(!b.pending&&!b.active&&!b.dead);}
 assert.equal(s.sent.length-from,9);assert(s.sent.slice(from).every(d=>d[17]===0));
 clock++;b.watch();assert(b.dead&&!b.active);const done=s.sent.length;clock+=30000;b.watch();assert.equal(s.sent.length,done);
 tests.push('unavailable physical resize backing has at most nine inactive wakes, unchanged deadline, then falls back');
}
{
 const {board:b,state:s,ack}=make();b.layer={style:{}};b.wrap.getBoundingClientRect=()=>({width:390,height:396});b.pixelScale=1;
 b.sync(datum());clock+=40;ack();assert(b.active);
 const x=datum();x[1]=663;b.sync(x);clock+=310;b.watch();
 const start=b.surfacePrep.start, sent=s.sent.length;
 assert(!b.pending&&!b.active);assert.equal(b.surfacePrep.wakes,1);
 clock+=250;b.watch();assert.equal(b.surfacePrep.wakes,2);assert.equal(s.sent.length,sent+1);
 clock+=250;b.watch();assert.equal(b.surfacePrep.wakes,3);assert.equal(s.sent.length,sent+2);
 assert(s.sent.slice(sent-1).every(d=>d[17]===0));assert.equal(b.surfacePrep.start,start);
 // The independent resize arrives after the first two wakes. Only a later
 // inactive wake can make exact backing available to the authorized frame.
 clock+=500;b.watch();assert.equal(b.surfacePrep.wakes,4);assert(!b.pending&&!b.active);
 b.canvas.width=663;clock+=25;b.watch();assert.equal(b.pending.w,663);assert.equal(b.pending.limit,2000);
 assert.equal(s.sent.at(-1)[17],1);clock+=40;ack();assert(b.active&&!b.dead);
 const final=s.sent.length;clock+=30000;b.watch();assert.equal(s.sent.length,final);
 tests.push('late Winit resize after two inactive wakes recovers within same bounded deadline, no idle or stale frame');
}
{
 const {board:b,state:s,ack}=make();b.layer={style:{}};b.wrap.getBoundingClientRect=()=>({width:390,height:396});b.pixelScale=1;
 b.sync(datum());clock+=40;ack();const x=datum();x[1]=663;b.sync(x);b.canvas.width=663;clock+=310;b.watch();assert.equal(b.pending.limit,2000);
 const latest=x.slice();latest[18]=1;b.sync(latest);clock+=100;ack();assert(!b.active&&b.surfaceNeedsAck);clock+=310;b.watch();assert.equal(b.pending.limit,2000);clock+=40;ack();assert(b.active&&!b.surfaceNeedsAck);tests.push('resize budget retained until matching visible latest epoch, never consumed by superseded frame');
}
{
 const {board:b,state:s,ack}=make();b.layer={style:{}};b.wrap.getBoundingClientRect=()=>({width:390,height:396});b.pixelScale=1;
 b.sync(datum());clock+=40;ack();assert(b.active);
 const sel=datum();sel[8]=70;b.sync(sel);assert(!b.active);assert.deepEqual(s.sent.at(-1).slice(1,3),[390,396]);
 const n=sel.slice();n[1]=663;n[2]=673;const from=s.sent.length;b.sync(n);
 assert.equal(s.sent.length,from+1);assert.equal(s.sent.at(-1)[17],0);assert.deepEqual(s.sent.at(-1).slice(1,3),[663,673]);
 assert(!b.pending&&!b.active);const parked=s.sent.length;clock+=30000;b.watch();assert.equal(s.sent.length,parked);
 tests.push('resize while selection is parked submits new inactive target once, no idle polling');
}
{
 for(const dpr of [1,1.25,1.7,2,3]){
  const r={x:65.296875,y:330.296875,width:760,height:805.59375};
  const p=displayPixelPlan(r,dpr);
  for(const axis of ['x','y']){
   const delta=p['d'+axis],physical=(r[axis]+delta)*dpr;
   assert(Math.abs(delta*dpr)<=.500001);
   assert(Math.abs(physical-Math.round(physical))<.000001);
  }
  // DPR cap is still governed by surfacePlan, never by display snap.
  const capped=surfacePlan(646,685,r,dpr);
  assert.equal(capped.w,646);assert.equal(capped.h,685);
 }
 const {board:b,state:s,ack}=make();globalThis.devicePixelRatio=1.7;
 const base={x:65,y:330.296875,width:390,height:396};
 b.wrap.style={transform:''};
 b.wrap.getBoundingClientRect=()=>{
  const m=b.wrap.style.transform.match(/translate\(([^p]+)px,([^p]+)px\)/);
  return {...base,x:base.x+(m?+m[1]:0),y:base.y+(m?+m[2]:0)};
 };
 b.layer={style:{}};b.pixelScale=1;
 b.sync(datum());clock+=30;ack();assert(b.active);assert(b.wrap.style.transform.startsWith('translate('));
 assert.deepEqual(b.layoutRect(),base);const count=s.sent.length,key=b.layout.key;
 base.x+=.13;base.y-=.08;clock+=1000;b.watch();
 assert.equal(s.sent.length,count);assert.equal(b.layout.key,key);assert.deepEqual(b.layoutRect(),base);
 const actual=b.wrap.getBoundingClientRect();
 assert(Math.abs(actual.x*1.7-Math.round(actual.x*1.7))<.000001);
 assert(Math.abs(actual.y*1.7-Math.round(actual.y*1.7))<.000001);
 b.suspend();assert.equal(b.wrap.style.transform,'');assert.equal(b.displaySnap,null);
 globalThis.devicePixelRatio=1;
 tests.push('active common board snaps to physical origin; layout/backing unchanged, no idle submits, inactive restores old raster');
}
console.log(JSON.stringify({tests,passed:tests.length},null,2));
