import assert from "node:assert/strict";
import {readFileSync} from "node:fs";
import {WASI} from "node:wasi";
import {createHash} from "node:crypto";
const wasi=new WASI({version:"preview1",args:[],env:{},preopens:{}});
const bytes=readFileSync(new URL("./dist/engine.wasm",import.meta.url));
const manifest=JSON.parse(readFileSync(new URL("./dist/build.json",import.meta.url),"utf8"));
assert.equal(manifest.wasm_sha256,createHash("sha256").update(bytes).digest("hex"));
assert.equal(manifest.wasm_bytes,bytes.length);
assert.equal(manifest.kind,"local-search");
const module=new WebAssembly.Module(bytes);
const instance=new WebAssembly.Instance(module,wasi.getImportObject());
wasi.initialize(instance);
const e=instance.exports;
e.dt_reset(0);
assert.equal(e.dt_ply(),0);assert.equal(e.dt_turn(),0);
assert.equal(e.dt_apply_move(0,1),0);assert.equal(e.dt_ply(),0);
assert.equal(e.dt_apply_move(70,67),1);assert.equal(e.dt_history_at(0),70*128+67);assert.equal(e.dt_turn(),1);
const reply=e.dt_engine_move(0);assert.notEqual(reply,65535);
assert.equal(e.dt_apply_move(reply>>>7,reply&127),1);assert.equal(e.dt_ply(),2);assert.equal(e.dt_turn(),0);
assert.equal(e.dt_undo(),1);assert.equal(e.dt_ply(),1);
for(let board=0;board<4;board++)for(let piece=0;piece<4;piece++){
 e.dt_materials(board,piece);const p=e.dt_render(380,420);assert.ok(p>0);assert.ok(e.memory.buffer.byteLength>=p+380*420*4);
}
// Exercise all three real search paths: original Medium and learned Hard
// must both return a legal move without mutating the browser position.
for(const level of [1,2]){
 e.dt_reset(0);assert.equal(e.dt_apply_move(70,67),1);
 const candidate=e.dt_engine_move(level);assert.notEqual(candidate,65535);
 assert.equal(e.dt_ply(),1);
 assert.equal(e.dt_apply_move(candidate>>>7,candidate&127),1);assert.equal(e.dt_ply(),2);
}
e.dt_reset(1);assert.equal(e.dt_ply(),0);assert.equal(e.dt_status(),0);
console.log("PASS: luật thực, nước máy hợp lệ, kỳ phổ/đi lại, 16 tổ hợp renderer");
e.dt_reset(0);
e.dt_compact_touch(1);
assert.equal(e.dt_apply_move(70,67),1);
const duration=e.dt_motion_duration();
assert.ok(duration>0 && duration<1000);
const hash=()=>{const p=e.dt_render(320,400);return createHash("sha256").update(new Uint8Array(e.memory.buffer,p,320*400*4)).digest("hex");};
e.dt_motion_ms(0);const lift=hash();
e.dt_motion_ms(duration*.5);const travel=hash();
e.dt_motion_ms(-1);const rest=hash();
assert.notEqual(lift,travel);assert.notEqual(travel,rest);
assert.equal(e.dt_ply(),1);assert.equal(e.dt_history_at(0),70*128+67);
assert.equal(e.dt_turn(),1);
for(let k=1;k<=4;k++){
  const p=e.dt_cue_render(k,0,0), n=e.dt_cue_bytes();
  assert.ok(p>0&&n>44);
  assert.equal(new TextDecoder().decode(new Uint8Array(e.memory.buffer,p,4)),"RIFF");
}
console.log("PASS: compact touch, physical move interpolation, shared PCM, immutable history");
// Trình duyệt không có SIMD phải thấy một câu dễ hiểu thay vì lỗi biên dịch.
{
 const {openEngine}=await import("./static/wasi.js");
 const {fetch:load}=globalThis,{instantiate,validate}=WebAssembly;
 globalThis.fetch=async()=>({ok:true,arrayBuffer:async()=>bytes});
 try{
  WebAssembly.instantiate=async()=>{throw new WebAssembly.CompileError("invalid opcode 0xfd");};
  await assert.rejects(openEngine("x"),error=>error instanceof WebAssembly.CompileError);
  WebAssembly.validate=()=>false;
  await assert.rejects(openEngine("x"),error=>error.outdated&&error.message.includes("quá cũ"));
 }finally{globalThis.fetch=load;Object.assign(WebAssembly,{instantiate,validate});}
}
