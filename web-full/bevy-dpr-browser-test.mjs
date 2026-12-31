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
try{
 const ctx=await browser.newContext({viewport:{width:390,height:844},isMobile:true,hasTouch:true,deviceScaleFactor:3});
 await ctx.addInitScript(()=>{localStorage.setItem('dt-full-prefs',JSON.stringify({musicEnabled:false,voiceEnabled:false,cueVolume:0,execution:'device',side:'red',level:'0',rule:'0',control:'none'}));
  window.__dtMaterialPaints=0;const put=CanvasRenderingContext2D.prototype.putImageData;
  CanvasRenderingContext2D.prototype.putImageData=function(...args){if(this.canvas.id==='dtBevyMaterial')window.__dtMaterialPaints++;return put.apply(this,args);};
 });
 const p=await ctx.newPage(),errors=[],net=[];p.on('pageerror',e=>errors.push(String(e)));p.on('request',r=>net.push(new URL(r.url()).pathname));
 await p.goto(gate.url);await p.waitForFunction(()=>!document.getElementById('menuQuick').disabled);await p.locator('#menuQuick').click();
 await p.waitForFunction(()=>document.getElementById('gameShell').dataset.screen==='game'&&document.getElementById('plyLabel').textContent==='0 nước'&&!document.getElementById('new').disabled);
 const available=await p.evaluate(()=>{const gl=document.createElement('canvas').getContext('webgl2');const ok=Boolean(gl);gl?.getExtension('WEBGL_lose_context')?.loseContext();return ok;});
 await p.locator('#materialsOpen').click();await p.locator('#rendererChoice').selectOption('bevy');await p.locator('#materialsClose').click();
 const ready=()=>p.waitForFunction(()=>document.getElementById('boardWrap').dataset.renderer?.startsWith('bevy-')||document.getElementById('rendererStatus').textContent.includes('Đã dùng renderer nhẹ.'),null,{timeout:60000});
 async function check(label){
  await ready();
  const state=await p.evaluate(()=>{const b=document.getElementById('board'),g=document.getElementById('dtBevyCanvas'),m=document.getElementById('dtBevyMaterial'),wrap=document.getElementById('boardWrap'),r=wrap.getBoundingClientRect(),gr=g?.getBoundingClientRect(),br=b.getBoundingClientRect(),d=Math.min(devicePixelRatio||1,1.7);return{renderer:wrap.dataset.renderer,status:document.getElementById('rendererStatus').textContent,backing:[b.width,b.height],expected:[Math.max(160,Math.min(1440,Math.round(r.width*d))),Math.max(160,Math.min(1440,Math.round(r.height*d)))],gpu:g&&[g.width,g.height],material:m&&[m.width,m.height],materialOpacity:m&&getComputedStyle(m).opacity,materialPaints:window.__dtMaterialPaints,bounds:r.toJSON(),gpuBounds:gr?.toJSON(),inputBounds:br.toJSON()};});
  assert.deepEqual(state.backing,state.expected);
  if(state.renderer?.startsWith('bevy-')){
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
}finally{await browser.close();await gate.close();await rm(dataRoot,{recursive:true,force:true});}
