// Actual optional GPU surface proof on a high-DPR browser, never a DOM shim.
// A given renderer may fail closed on unsupported hardware; an active
// renderer must have the exact authoritative raster backing and input box.
import assert from 'node:assert/strict';
import {createRequire} from 'node:module';
import {mkdtemp,rm} from 'node:fs/promises';
import {tmpdir} from 'node:os';
import {resolve,join} from 'node:path';
import {createGateway} from './gateway.mjs';
const {chromium}=createRequire(import.meta.url)('playwright');
const chrome=process.env.CHROME;
if(!chrome)throw Error('Set CHROME; pass the real Host executable');
const dataRoot=await mkdtemp(join(tmpdir(),'dt-bevy-dpr-'));
const gate=await createGateway({exe:resolve(process.argv[2]),dataRoot,dist:resolve(process.env.DT_TEST_DIST||'dist'),maxWorkers:2,engineCores:1,publicIntake:false});
const browser=await chromium.launch({executablePath:chrome,args:['--no-sandbox','--enable-unsafe-swiftshader','--use-angle=swiftshader','--disable-gpu-sandbox']});
let page;
try{
 const ctx=await browser.newContext({viewport:{width:390,height:844},isMobile:true,hasTouch:true,deviceScaleFactor:3});
 await ctx.addInitScript(()=>{localStorage.setItem('dt-full-prefs',JSON.stringify({musicEnabled:false,voiceEnabled:false,cueVolume:0,execution:'device',side:'red',level:'0',rule:'0',control:'none'}));
  // Browser-test only: retain numeric geometry deliveries, no game data.
  window.__dtResizeTrace=[];const trace=x=>{const a=window.__dtResizeTrace;a.push(x);if(a.length>160)a.shift();};
  window.__dtResizeTracePush=trace;
  const NativeRO=window.ResizeObserver;let canvasObservers=0;
  window.ResizeObserver=class extends NativeRO{
   constructor(fn){let self;super((entries,obs)=>{const e=entries[0],box=e?.devicePixelContentBoxSize?.[0];
    if(self.__dtCanvasObserver)trace({t:Math.round(performance.now()),type:'observer',observer:self.__dtCanvasObserver,css:[e.contentRect.width,e.contentRect.height],pixels:box&&[box.inlineSize,box.blockSize]});
    fn(entries,obs);});self=this;}
   observe(target,opts){if(target.id==='dtBevyCanvas'&&!this.__dtCanvasObserver)this.__dtCanvasObserver=++canvasObservers;return super.observe(target,opts);}
  };
  window.__dtMaterialPaints=0;const put=CanvasRenderingContext2D.prototype.putImageData;
  CanvasRenderingContext2D.prototype.putImageData=function(...args){if(this.canvas.id==='dtBevyMaterial')window.__dtMaterialPaints++;return put.apply(this,args);};
 });
 // Internal real software GL proof, deliberately separate from production capability.
 // Route only this test context's module response; no shipped bypass or setting.
 await ctx.route('**/bevy-board.mjs',async route=>{
  const response=await route.fetch(),source=await response.text(),needle='const capability=await chooseBackend();';
  assert.equal(source.split(needle).length,2,'exact capability seam');
  const forced=`const capability=(()=>{const gl=document.createElement('canvas').getContext('webgl2');if(!gl)return {reason:'WebGL2 unavailable in internal QA'};gl.getExtension('WEBGL_lose_context')?.loseContext();return {backend:'webgl2',settledOnly:true};})();`;
  await route.fulfill({response,body:source.replace(needle,forced)});
 });
 const p=page=await ctx.newPage(),errors=[],net=[];p.on('pageerror',e=>errors.push(String(e)));p.on('request',r=>net.push(new URL(r.url()).pathname));
 await p.goto(gate.url);await p.waitForFunction(()=>!document.getElementById('menuQuick').disabled);await p.locator('#menuQuick').click();
 await p.waitForFunction(()=>document.getElementById('gameShell').dataset.screen==='game'&&document.getElementById('plyLabel').textContent==='0 nước'&&!document.getElementById('new').disabled);
 const available=await p.evaluate(()=>{const gl=document.createElement('canvas').getContext('webgl2');const ok=Boolean(gl);gl?.getExtension('WEBGL_lose_context')?.loseContext();return ok;});
 await p.locator('#materialsOpen').click();await p.locator('#rendererChoice').selectOption('bevy');await p.locator('#materialsClose').click();
 const ready=()=>p.waitForFunction(()=>document.getElementById('boardWrap').dataset.renderer?.startsWith('bevy-')||document.getElementById('rendererStatus').textContent.includes('Đã dùng renderer nhẹ.'),null,{timeout:60000});
 async function check(label){
  await ready();
  const state=await p.evaluate(()=>{const b=document.getElementById('board'),g=document.getElementById('dtBevyCanvas'),m=document.getElementById('dtBevyMaterial'),wrap=document.getElementById('boardWrap'),r=wrap.getBoundingClientRect(),gr=g?.getBoundingClientRect(),br=b.getBoundingClientRect(),d=Math.min(devicePixelRatio||1,1.7);return{dpr:devicePixelRatio,renderer:wrap.dataset.renderer,status:document.getElementById('rendererStatus').textContent,backing:[b.width,b.height],expected:[Math.max(160,Math.min(1440,Math.round(r.width*d))),Math.max(160,Math.min(1440,Math.round(r.height*d)))],gpu:g&&[g.width,g.height],material:m&&[m.width,m.height],materialOpacity:m&&getComputedStyle(m).opacity,materialPaints:window.__dtMaterialPaints,bounds:r.toJSON(),gpuBounds:gr?.toJSON(),inputBounds:br.toJSON()};});
  assert.deepEqual(state.backing,state.expected);
  if(state.renderer?.startsWith('bevy-')){
   for(const axis of ['x','y']){const px=state.bounds[axis]*state.dpr;assert(Math.abs(px-Math.round(px))<.01,'fractional GPU display '+axis);}
   assert.deepEqual(state.gpu,state.backing);assert.deepEqual(state.material,state.backing);assert.equal(state.materialOpacity,'1');assert(state.materialPaints>0);
   for(const k of ['left','top','width','height']){assert(Math.abs(state.gpuBounds[k]-state.bounds[k])<1.1,k+' GPU drift');assert(Math.abs(state.inputBounds[k]-state.bounds[k])<1.1,k+' input drift');}
  }else{
   // The controlled SwiftShader CI probe is intended to produce a real
   // active frame when WebGL2 exists. An unsupported machine is explicit.
   assert(!available,state.status);assert.match(state.status,/Đã dùng renderer nhẹ/);
  }
  console.log(label,JSON.stringify({renderer:state.renderer,backing:state.backing,gpu:state.gpu,material:state.material,materialPaints:state.materialPaints,status:state.status}));return state;
 }
 const first=await check('DPR3 cap');
 // Observe the actual app instance only in this Playwright page. The probe
 // neither submits scenes nor changes deadlines or resize event delivery.
 await p.evaluate(async()=>{
  const {BevyBoard}=await import('/bevy-board.mjs');
  const snapshot=(type,b,extra={})=>{
   const l=b.layout,prep=b.surfacePrep,c=b.canvas;
   window.__dtResizeTracePush({t:Math.round(performance.now()),type,dpr:devicePixelRatio,
    active:b.active,ready:b.readyOnce,needsAck:b.surfaceNeedsAck,
    layout:l&&[l.w,l.h,l.width,l.height,l.scale,l.corrections],
    board:[b.board.width,b.board.height],canvas:c&&[c.width,c.height],
    prep:prep&&[Math.round(prep.start),prep.wakes,Math.round(prep.lastWake)],
    epoch:b.count,queued:b.queued&&[b.queued.data[1],b.queued.data[2]],
    pending:b.pending&&[b.pending.epoch,b.pending.w,b.pending.h],
    pulse:b.api?.dt_bevy_pulse(),ack:b.api?.dt_bevy_presented(),ackMs:b.api?.dt_bevy_ack_ms(),
    rust:b.api?.dt_bevy_resize_diag?Array.from(b.api.dt_bevy_resize_diag()):null,...extra});
  };
  for(const name of ['applySurface','setSurfaceStyle','correctSurface','prepareBacking','fail']){
   const old=BevyBoard.prototype[name];BevyBoard.prototype[name]=function(...args){
    const before=this.layout?.key,wakes=this.surfacePrep?.wakes;
    if(name==='fail')snapshot(name,this,{reason:args[0]});
    const result=old.apply(this,args);
    if(name==='setSurfaceStyle'||(name==='applySurface'&&before!==this.layout?.key)||name==='correctSurface'||(name==='prepareBacking'&&wakes!==this.surfacePrep?.wakes))
     snapshot(name,this,{result});
    return result;
   };
  }
 });

 if(first.renderer?.startsWith('bevy-')){
  await p.waitForTimeout(1200);assert.equal(await p.evaluate(()=>window.__dtMaterialPaints),first.materialPaints,'retained background must not repaint at idle');
  await p.locator('#materialsOpen').click();await p.locator('#boardMaterial').selectOption('1');await p.locator('#materialsClose').click();
  const changed=await check('board material change');assert.equal(changed.materialPaints,first.materialPaints+1,'one current material invalidation');
 }
 const initial=await p.locator('#board').evaluate(b=>b.width);
 await p.setViewportSize({width:844,height:390});
 await p.waitForFunction(w=>document.getElementById('board').width!==w,initial);await check('landscape');
 await p.setViewportSize({width:390,height:844});await p.waitForFunction(w=>document.getElementById('board').width===w,initial);await check('portrait');
 assert(!net.some(n=>n.startsWith('/api/')));assert.equal(errors.length,0,JSON.stringify(errors));
 await ctx.close();
}catch(error){
 if(page){
  const diagnostic=await page.evaluate(()=>{const b=document.getElementById('board'),g=document.getElementById('dtBevyCanvas'),w=document.getElementById('boardWrap');return{trace:window.__dtResizeTrace,renderer:w?.dataset.renderer,status:document.getElementById('rendererStatus')?.textContent,board:b&&[b.width,b.height],canvas:g&&[g.width,g.height],inlineStyle:g?.style.cssText,wrap:w?.getBoundingClientRect().toJSON()};}).catch(e=>({diagnosticError:String(e)}));
  console.log('BEVY RESIZE DIAGNOSTIC',JSON.stringify({browser:browser.version(),...diagnostic}));
 }
 throw error;
}finally{await browser.close();await gate.close();await rm(dataRoot,{recursive:true,force:true});}
