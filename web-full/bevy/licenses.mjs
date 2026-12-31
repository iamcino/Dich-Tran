// Collect only the normal, target-filtered runtime dependency closure.
// Do not include developer paths, credentials or arbitrary files from Cargo home.
import {execFileSync} from 'node:child_process';
import {mkdirSync,readFileSync,writeFileSync,readdirSync,existsSync,statSync} from 'node:fs';
import {join,resolve,dirname,basename,relative,sep} from 'node:path';
import {createHash} from 'node:crypto';
const hash=b=>createHash('sha256').update(b).digest('hex');
const safe=/^[a-zA-Z0-9_.+-]+$/;
const isNotice=name=>/^(license|licence|copying|notice|copyright|unlicense)([._-]|$)/i.test(name);
function bytes(file,max=512*1024){const b=readFileSync(file);if(b.length<20||b.length>max)throw Error('Invalid upstream notice size: '+basename(file));return b;}
function writeNotice(out,relative,b){if(relative.split('/').some(x=>!safe.test(x)||x==='..'))throw Error('Invalid notice filename');const dst=join(out,relative);mkdirSync(dirname(dst),{recursive:true});writeFileSync(dst,b);return {path:relative,sha256:hash(b),bytes:b.length};}
export function stageLicenses({cargo,prefix,rustSysroot,here,dist,env=process.env}){
 const selected=new Map();
 for(const feature of ['webgpu','webgl2']){
  const m=JSON.parse(execFileSync(cargo,[...prefix,'metadata','--locked','--format-version','1','--filter-platform','wasm32-unknown-unknown','--no-default-features','--features',feature],{cwd:here,env,maxBuffer:32*1024*1024,encoding:'utf8'}));
  const packages=new Map(m.packages.map(p=>[p.id,p])),nodes=new Map(m.resolve.nodes.map(n=>[n.id,n])),seen=new Set();
  function visit(id){if(seen.has(id))return;seen.add(id);
   for(const d of nodes.get(id).deps){const p=packages.get(d.pkg);
    if(p.targets.every(t=>t.kind.every(k=>k==='proc-macro'||k==='custom-build')))continue;
    if(d.dep_kinds.some(k=>k.kind===null))visit(d.pkg);
   }}
  visit(m.resolve.root);
  for(const id of seen){const p=packages.get(id);if(p.source)selected.set(id,p);}
 }
 const out=join(dist,'third-party');mkdirSync(out,{recursive:true});
 const font=writeNotice(out,'OFL-Han-Kai.txt',bytes(join(here,'assets/OFL-Han-Kai.txt')));
 const rust=writeNotice(out,'Rust-COPYRIGHT-library.html',bytes(join(rustSysroot,'share/doc/rust/COPYRIGHT-library.html'),4*1024*1024));
 const packages=[];
 for(const p of [...selected.values()].sort((a,b)=>(a.name+'@'+a.version).localeCompare(b.name+'@'+b.version,'en'))){
  if(!safe.test(p.name)||!safe.test(p.version)||(!p.license&&!p.license_file))throw Error('Unreviewed package license metadata');
  const name=p.name+'-'+p.version,src=dirname(p.manifest_path),found=new Map();
  for(const file of readdirSync(src,{withFileTypes:true}))if(file.isFile()&&isNotice(file.name))found.set(file.name,join(src,file.name));
  if(p.license_file){const file=resolve(src,p.license_file);if(relative(src,file).split(sep).includes('..')||!existsSync(file)||!statSync(file).isFile())throw Error('Missing declared license: '+name);found.set(basename(file),file);}
  let upstream=null;
  if(!found.size){
   const extra=join(here,'licenses-upstream',name),vcs=JSON.parse(readFileSync(join(src,'.cargo_vcs_info.json'),'utf8'));
   upstream=JSON.parse(readFileSync(join(extra,'SOURCE.json'),'utf8'));
   if(upstream.commit!==vcs.git.sha1||upstream.package!==name||upstream.repository!==p.repository||upstream.declared_license!==p.license)throw Error('Upstream license provenance mismatch: '+name);
   for(const entry of upstream.files){if(!safe.test(entry.file)||!isNotice(entry.file))throw Error('Unsafe archived notice');const file=join(extra,entry.file);if(hash(bytes(file))!==entry.sha256)throw Error('Archived notice hash mismatch: '+name);found.set(entry.file,file);}
  }
  if(!found.size)throw Error('No license text for '+name);
  const files=[...found.entries()].sort().map(([f,path])=>writeNotice(out,name+'/'+f,bytes(path)));
  packages.push({name:p.name,version:p.version,license:p.license||null,repository:p.repository||null,source:p.source,upstream,files});
 }
 const index=Buffer.from(JSON.stringify({schema:'dt-bevy-license-v1',closure:'normal wasm32-unknown-unknown runtime dependency union',font,rust,packages},null,2)+'\n');
 writeFileSync(join(out,'INDEX.json'),index);
 return {index:'third-party/INDEX.json',sha256:hash(index),runtimePackages:packages.length};
}
