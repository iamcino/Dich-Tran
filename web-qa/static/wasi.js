// Minimal imports used by the compiled Rust wasi reactor; no filesystem or network capabilities.
export async function openEngine(url = new URL("./engine.wasm", import.meta.url)) {
  let exp;
  const view = () => new DataView(exp.memory.buffer);
  const imports = { wasi_snapshot_preview1: {
    random_get(ptr,n) {
      const a = new Uint8Array(exp.memory.buffer,ptr,n);
      for(let i=0;i<n;i+=65536) crypto.getRandomValues(a.subarray(i, Math.min(i+65536,n)));
      return 0;
    },
    environ_sizes_get(count,size) { view().setUint32(count,0,true); view().setUint32(size,0,true);return 0; },
    environ_get() { return 0; },
    clock_time_get(id,_precision,out) {
      const now = id === 0 ? Date.now() : performance.now();
      view().setBigUint64(out,BigInt(Math.floor(now*1000))*1000n,true);
      return 0;
    },
    fd_write(fd,iovs,count,written) {
      const v=view();let total=0, text="";
      for(let i=0;i<count;i++){const p=v.getUint32(iovs+i*8,true),n=v.getUint32(iovs+i*8+4,true);
        text+=new TextDecoder().decode(new Uint8Array(exp.memory.buffer,p,n));total+=n;}
      v.setUint32(written,total,true);
      if(text.trim()) (fd===2?console.error:console.log)(text.trim());
      return 0;
    },
    proc_exit(code) { throw new Error("Rust WASI exited: "+code); }
  }};
  const response=await fetch(url);
  if(!response.ok) throw new Error("Không tải được bộ máy Rust ("+response.status+")");
  const result=await WebAssembly.instantiate(await response.arrayBuffer(),imports);
  exp=result.instance.exports;
  if(exp._initialize)exp._initialize();
  return exp;
}
