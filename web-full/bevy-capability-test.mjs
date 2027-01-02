// Test the actual worker module with controlled browser API doubles. No
// production switch/override; actual software browser test is separate.
import assert from 'node:assert/strict';
let id=0;
async function trial({info,requestError=false,glName,glUnavailable=false,hiddenExt=false,noOffscreen=false},expected,calls){
 let report=null,created=0,closed=0,requested=0;
 const nav={gpu:{requestAdapter:async()=>{requested++;if(requestError)throw Error('adapter failed');return info===undefined?null:{info};}}};
 Object.defineProperty(globalThis,'navigator',{value:nav,configurable:true});
 globalThis.OffscreenCanvas=noOffscreen?undefined:class{constructor(w,h){assert.equal(w,1);assert.equal(h,1);created++;}getContext(kind,opts){assert.equal(kind,'webgl2');assert.equal(opts.failIfMajorPerformanceCaveat,true);if(glUnavailable)return null;return{getExtension:n=>n==='WEBGL_lose_context'?{loseContext:()=>closed++}:hiddenExt?null:{UNMASKED_RENDERER_WEBGL:1},getParameter:()=>glName};}};
 globalThis.postMessage=r=>{assert.equal(report,null);report=r;};
 await import(`./static/bevy-capability-worker.mjs?qa=${++id}`);
 assert.deepEqual(report,expected);assert.deepEqual({requested,created,closed},calls);
}
await trial({info:{vendor:'AMD',architecture:'rdna3',isFallbackAdapter:false}}, {backend:'webgpu'},{requested:1,created:0,closed:0});
await trial({info:{vendor:'NVIDIA',isFallbackAdapter:true},glName:'NVIDIA RTX 4060'}, {software:true},{requested:1,created:0,closed:0});
await trial({info:{description:'SwiftShader',isFallbackAdapter:false}}, {software:true},{requested:1,created:0,closed:0});
await trial({info:{vendor:'unknown',isFallbackAdapter:false},glName:'ANGLE (Intel Iris Xe)'}, {backend:'webgl2'},{requested:1,created:1,closed:1});
await trial({requestError:true,glName:'ANGLE (Apple M3)'}, {backend:'webgl2'},{requested:1,created:1,closed:1});
await trial({glName:'Microsoft Basic Render Driver'}, {software:true},{requested:1,created:1,closed:1});
await trial({glName:'UNKNOWN'}, {},{requested:1,created:1,closed:1});
await trial({hiddenExt:true}, {},{requested:1,created:1,closed:1});
await trial({glUnavailable:true}, {},{requested:1,created:1,closed:0});
await trial({noOffscreen:true}, {},{requested:1,created:0,closed:0});
console.log('10 actual capability-worker module decisions PASS (controlled API doubles, not hardware)');
