import assert from 'node:assert/strict';
import {readFileSync,existsSync} from 'node:fs';
import {createHash} from 'node:crypto';
import {gzipSync} from 'node:zlib';
import {WASI} from 'node:wasi';
const hash=bytes=>createHash("sha256").update(bytes).digest("hex");
function open(base,kind){
 const wasm=readFileSync(base+"/engine.wasm"),stamp=JSON.parse(readFileSync(base+"/build.json","utf8"));
 assert.equal(stamp.kind,kind);assert.equal(stamp.wasm_sha256,hash(wasm));assert.equal(stamp.wasm_bytes,wasm.length);
 const wasi=new WASI({version:"preview1",args:[],env:{},preopens:{}});
 const module=new WebAssembly.Module(wasm),instance=new WebAssembly.Instance(module,wasi.getImportObject());wasi.initialize(instance);
 return {wasm,stamp,e:instance.exports};
}
const qa=open("web-qa/dist","local-search"),full=open("web-full/dist","host-projection");
assert.equal(full.stamp.head,qa.stamp.head);assert.equal(full.stamp.simd,qa.stamp.simd);
assert.notEqual(full.stamp.wasm_sha256,qa.stamp.wasm_sha256);
assert.equal(typeof qa.e.dt_engine_move,"function");assert.equal(full.e.dt_engine_move,undefined);
assert.deepEqual(Object.keys(qa.e).filter(k=>k!=="dt_engine_move").sort(),Object.keys(full.e).sort());
assert.ok(full.wasm.length<qa.wasm.length*.7,"projection should exclude bundled NNUE");
assert.ok(!existsSync("web-full/dist/app.js")&&!existsSync("web-full/dist/worker.js"));
for(const e of [qa.e,full.e]){e.dt_reset(0);assert.equal(e.dt_apply_move(70,67),1);e.dt_compact_touch(1)}
let count=0;
for(let b=0;b<4;b++)for(let p=0;p<4;p++)for(const light of [0,1]){
 const frames=[];
 for(const e of [qa.e,full.e]){
  e.dt_materials(b,p);e.dt_light(light);const duration=e.dt_motion_duration();
  for(const time of [0,duration/2,-1]){
   e.dt_motion_ms(time);const ptr=e.dt_render(320,390);
   assert.ok(ptr);frames.push(hash(new Uint8Array(e.memory.buffer,ptr,320*390*4)));
  }
 }
 assert.deepEqual(frames.slice(0,3),frames.slice(3));count+=3;
}
for(const k of [0,1,2,3]){
 const bytes=[qa.e,full.e].map(e=>{const p=e.dt_cue_render(k,0,0);return hash(new Uint8Array(e.memory.buffer,p,e.dt_cue_bytes()))});
 assert.equal(bytes[0],bytes[1]);
}
console.log(JSON.stringify({qaBytes:qa.wasm.length,fullBytes:full.wasm.length,qaGzip:gzipSync(qa.wasm).length,fullGzip:gzipSync(full.wasm).length,identicalFrames:count}));
console.log("PASS distinct build stamps, no Full search entrypoint, identical visual/material/audio output");
