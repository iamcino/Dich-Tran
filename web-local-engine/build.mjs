import {spawnSync} from 'node:child_process';
import {copyFileSync,readFileSync,writeFileSync} from 'node:fs';
import {createHash} from 'node:crypto';
import {gzipSync} from 'node:zlib';
import {join,resolve} from 'node:path';
import {fileURLToPath} from 'node:url';
const here=fileURLToPath(new URL('./',import.meta.url)), root=resolve(here,'..');
const target=process.env.CARGO_TARGET_DIR?resolve(process.env.CARGO_TARGET_DIR):join(here,'target');
const head=spawnSync('git',['rev-parse','HEAD'],{cwd:root,encoding:'utf8'}).stdout?.trim()||'isolated-reference-18942d280a87ddd119919fc0651c69b4bd78ad4e';
const model=JSON.parse(readFileSync(join(root,'crates/engine/models/bundled.json'),'utf8')).id;
const variants={};
for(const [variant,name,flags] of [['simd','local-engine.wasm','-C target-feature=+simd128'],['scalar','local-engine-scalar.wasm','-C target-feature=-simd128']]){
 const result=spawnSync(process.env.CARGO||'cargo',['build','--locked','--target','wasm32-wasip1','--release','--lib'],{cwd:here,stdio:'inherit',env:{...process.env,RUSTUP_TOOLCHAIN:"1.95.0",CARGO_TARGET_DIR:target,CARGO_TARGET_WASM32_WASIP1_RUSTFLAGS:flags}});
 if(result.status!==0)process.exit(result.status||1);
 const src=join(target,'wasm32-wasip1','release','dt_web_local_engine.wasm'),bytes=readFileSync(src),sha256=createHash('sha256').update(bytes).digest('hex'),file=`local-engine-${variant}-${sha256}.wasm`;
 copyFileSync(src,join(here,'static',file));variants[variant]={file,bytes:bytes.length,gzip9_bytes:gzipSync(bytes,{level:9}).length,sha256};
}
writeFileSync(join(here,'static','manifest.json'),JSON.stringify({head,model,rust:'1.95.0',variants},null,2)+'\n');
