import assert from "node:assert/strict";
import {readFileSync} from "node:fs";
import {WASI} from "node:wasi";
import {createHash} from "node:crypto";
const wasi=new WASI({version:"preview1",args:[],env:{},preopens:{}});
const bytes=readFileSync(new URL("./dist/engine.wasm",import.meta.url));
const manifest=JSON.parse(readFileSync(new URL("./dist/build.json",import.meta.url),"utf8"));
assert.equal(manifest.wasm_sha256,createHash("sha256").update(bytes).digest("hex"));
assert.equal(manifest.wasm_bytes,bytes.length);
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
e.dt_reset(1);assert.equal(e.dt_ply(),0);assert.equal(e.dt_status(),0);
console.log("PASS: luật thực, nước máy hợp lệ, kỳ phổ/đi lại, 16 tổ hợp renderer");
