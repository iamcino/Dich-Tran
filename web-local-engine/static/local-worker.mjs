// Lazy, disposable worker. No network request except the same-origin static WASM asset.
import {openEngine,supportsSimd} from './wasi.js';
// Production selection is solely by feature detection; query override is for reproducible QA.
const scalar=!supportsSimd()||new URL(import.meta.url).searchParams.get('scalar')==='1';
let ready;
async function load(){
 const manifestResponse=await fetch(new URL('./manifest.json',import.meta.url),{cache:'no-store'});
 if(!manifestResponse.ok)throw Error('Không tải được bản kê máy trên thiết bị');
 const m=await manifestResponse.json(),variant=scalar?'scalar':'simd',v=m.variants?.[variant];
 if(!v||!(/^[a-f0-9]{64}$/).test(v.sha256)||v.file!==`local-engine-${variant}-${v.sha256}.wasm`)throw Error('Bản kê máy không hợp lệ');
 return openEngine(new URL(v.file,import.meta.url),v.sha256);
}
async function run({id,request}) {
  try {
    let e = await (ready ||= load());
    self.postMessage({id,event:'started'});
    const bytes = new TextEncoder().encode(JSON.stringify(request));
    const p = e.dt_local_alloc(bytes.length);
    if(!p) throw Error('local engine request exceeds 64 KiB');
    new Uint8Array(e.memory.buffer,p,bytes.length).set(bytes);
    const out=e.dt_local_run(), n=e.dt_local_len();
    const value=JSON.parse(new TextDecoder().decode(new Uint8Array(e.memory.buffer,out,n)));
    self.postMessage({id,event:'result',value,memory_bytes:e.memory.buffer.byteLength});
  } catch(error) {
    ready=undefined;
    self.postMessage({id,event:'failed',error:String(error.message||error)});
  }
}
self.onmessage=({data})=>void run(data);
