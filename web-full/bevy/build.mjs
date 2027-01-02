import {spawnSync,execFileSync} from 'node:child_process';
import {stageLicenses} from './licenses.mjs';
import {rmSync,mkdirSync,readFileSync,writeFileSync,statSync} from 'node:fs';
import {dirname,join,resolve} from 'node:path';
import {fileURLToPath} from 'node:url';
import {createHash} from 'node:crypto';
import {gzipSync} from 'node:zlib';
const here=dirname(fileURLToPath(import.meta.url)),root=resolve(here,'../..'),dist=join(here,'dist');
const hash=x=>createHash('sha256').update(x).digest('hex');
const cargo=process.env.DT_BEVY_CARGO||'cargo',toolchain=process.env.DT_BEVY_TOOLCHAIN||'1.101.0',bindgen=process.env.DT_BEVY_BINDGEN||'wasm-bindgen';
if(toolchain!=='1.101.0')throw Error('Bevy compiler must be Rust 1.101.0');
const rustc=process.env.DT_BEVY_RUSTC||'rustc',rustPrefix=process.env.DT_BEVY_RUSTC?[]:[`+${toolchain}`];
const rustVersion=execFileSync(rustc,[...rustPrefix,'--version'],{encoding:'utf8'}).trim();
if(!rustVersion.startsWith('rustc 1.101.0 '))throw Error('Bevy compiler version mismatch');
const rustSysroot=execFileSync(rustc,[...rustPrefix,'--print','sysroot'],{encoding:'utf8'}).trim();
const profile=process.env.DT_BEVY_PROFILE==='dev'?'dev':'release';
const targetDir=resolve(process.env.DT_BEVY_TARGET_DIR||join(here,'target'));
function run(cmd,args,env=process.env){const r=spawnSync(cmd,args,{cwd:here,env,stdio:'inherit'});if(r.status!==0)throw Error(cmd+' failed');}
const bg=execFileSync(bindgen,['--version'],{encoding:'utf8'}).trim();if(bg!=='wasm-bindgen 0.2.131')throw Error('Bevy requires wasm-bindgen CLI 0.2.131');
const head=execFileSync('git',['rev-parse','HEAD'],{cwd:root,encoding:'utf8'}).trim();
rmSync(dist,{recursive:true,force:true});mkdirSync(dist,{recursive:true});
const variants={};
for(const kind of ['webgpu','webgl2']){
 const args=[...(process.env.DT_BEVY_CARGO?[]:[`+${toolchain}`]),'build','--locked','--target','wasm32-unknown-unknown','--no-default-features','--features',kind,...(profile==='release'?['--release']:[])];
 run(cargo,args,{...process.env,CARGO_TARGET_DIR:targetDir});
 const rawPath=join(targetDir,'wasm32-unknown-unknown',profile==='dev'?'debug':'release','dt-bevy-board.wasm'),name='bevy-'+kind;
 run(bindgen,['--target','web','--remove-name-section','--remove-producers-section','--out-dir',dist,'--out-name',name,rawPath]);
 const raw=readFileSync(join(dist,name+'_bg.wasm')),gz=gzipSync(raw,{level:9}),rawSha256=hash(raw),wasm=name+'-'+rawSha256+'.wasm.gz',js=name+'.js';
 writeFileSync(join(dist,wasm),gz);rmSync(join(dist,name+'_bg.wasm'));for(const suffix of ['.d.ts','_bg.wasm.d.ts'])rmSync(join(dist,name+suffix),{force:true});
 variants[kind]={wasm,js,rawSha256,gzipSha256:hash(gz),jsSha256:hash(readFileSync(join(dist,js))),rawBytes:raw.length,gzipBytes:gz.length};
 if(raw.length>64*1024*1024||gz.length>16*1024*1024)throw Error('Bevy exceeds mobile opt-in payload cap; keep renderer light.');
}
const licenses=stageLicenses({cargo,prefix:process.env.DT_BEVY_CARGO?[]:[`+${toolchain}`],rustSysroot,here,dist,env:process.env});
writeFileSync(join(dist,'manifest.json'),JSON.stringify({licenses,schema:'dt-bevy-render-v1',head,bevy:'0.20.1',wgpu:'30.0.2',rust:toolchain,bindgen:'0.2.131',profile,optional:true,default:'canvas',variants},null,2)+'\n');
console.log('Bevy optional only:',variants);
